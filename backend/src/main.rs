mod config;
mod driver;
mod error;
mod music;
mod session;
mod upload;

#[cfg(test)]
mod music_tests;
#[cfg(test)]
mod tests;

use axum::body::{Body, Bytes};
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, MatchedPath, Path, Query, Request, State};
use axum::http::{header, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use base64::Engine as _;
use config::AppConfig;
use driver::cloud189::Cloud189Driver;
use driver::mock::MockDriver;
use driver::{
    upload_slice_count, upload_slice_size, AuthProvider, AuthStatus, CapacityInfo, FileDriver,
    FileEntry, FileOpItem, FileScope, LoginStep, QrLogin, QrPoll, TransferAction,
    UploadCommitRequest, UploadInitRequest, UploadPartSpec,
};
use error::ApiError;
use music::MusicServer;
use rust_embed::RustEmbed;
use session::SessionStore;
use std::sync::{Arc, RwLock};
use std::time::Instant;
use tracing::{debug, error, info, warn};
use tracing_subscriber::EnvFilter;
use upload::{UploadRegistry, UploadSession, SESSION_TTL};
use uuid::Uuid;

/// 数据文件路径：启动装配与状态接口展示共用，避免提示与实际不一致
const SESSION_PATH: &str = "data/session.json";
/// 音乐服务器设置与索引落盘路径（0600）
const MUSIC_SERVER_PATH: &str = "data/music-server.json";

/// 前端构建产物（`frontend/dist`）内嵌进二进制；debug 构建下运行时直接读磁盘
#[derive(RustEmbed)]
#[folder = "../frontend/dist/"]
struct FrontendAssets;

#[derive(Clone)]
struct AppState {
    cfg: Arc<AppConfig>,
    store: Arc<RwLock<SessionStore>>,
    mock: Arc<dyn FileDriver>,
    c189: Arc<dyn FileDriver>,
    auth: Arc<dyn AuthProvider>,
    uploads: Arc<UploadRegistry>,
    music: Arc<MusicServer>,
}

impl AppState {
    /// auto / cloud189：始终使用天翼云盘真实驱动（未登录时返回 401，由前端停在登录页）；
    /// 仅显式配置 mock 时才使用内置示例数据（测试与显式调试用）
    fn use_cloud189(&self) -> bool {
        self.cfg.driver != "mock"
    }

    fn active(&self) -> Arc<dyn FileDriver> {
        if self.use_cloud189() {
            self.c189.clone()
        } else {
            self.mock.clone()
        }
    }
}

/// 初始化日志：默认 info，可用 RUST_LOG 覆盖（如 RUST_LOG=debug 查看请求与轮询细节）
fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .try_init();
}

#[tokio::main]
async fn main() {
    init_tracing();

    let cfg = match AppConfig::load_or_create("data/config.json") {
        Ok(cfg) => Arc::new(cfg),
        Err(e) => {
            // 配置错误必须显式失败，避免带着错误的端口/驱动静默运行
            error!(error = %format!("{e:#}"), "启动失败：配置加载出错");
            std::process::exit(1);
        }
    };
    let store = Arc::new(RwLock::new(SessionStore::new(SESSION_PATH)));
    let logged_in = store.read().unwrap().session.is_some();
    info!(
        config_version = cfg.version,
        port = cfg.port,
        driver = %cfg.driver,
        logged_in,
        "配置与本机会话已加载"
    );

    let c189 = Arc::new(Cloud189Driver::new(store.clone()));
    let state = AppState {
        cfg: cfg.clone(),
        store,
        mock: Arc::new(MockDriver::new()),
        c189: c189.clone(),
        auth: c189,
        uploads: Arc::new(UploadRegistry::new()),
        music: Arc::new(MusicServer::new(MUSIC_SERVER_PATH)),
    };

    // 音乐服务器已启用时，启动即执行一次初始扫描
    if state.music.settings().enabled {
        info!("音乐服务器已启用，启动时执行初始扫描");
        state.music.scan(state.active());
    }

    let port = cfg.port;
    let host = cfg.host.trim().parse::<std::net::IpAddr>();
    let host = match host {
        Ok(ip) => ip,
        Err(e) => {
            error!(host = %cfg.host, error = %e, "启动失败：配置的监听地址不是合法 IP");
            std::process::exit(1);
        }
    };
    let app = build_app(state);

    // 默认仅监听回环地址；显式配置非回环地址时提醒局域网暴露风险
    let is_loopback = host.is_loopback();
    let listener = match tokio::net::TcpListener::bind((host, port)).await {
        Ok(l) => l,
        Err(e) => {
            error!(host = %cfg.host, port, error = %e, "监听端口失败");
            std::process::exit(1);
        }
    };
    if !is_loopback {
        warn!(
            host = %cfg.host,
            port,
            "服务监听在非回环地址，局域网内设备均可访问（含登录态与 Emby 音乐接口）"
        );
    }
    info!(
        url = %format!("http://{}:{port}", cfg.host),
        "tianyi-web-client 已启动（API + Emby 音乐服务器 + 前端静态资源）"
    );
    if let Err(e) = axum::serve(listener, app).await {
        error!(error = %e, "服务异常退出");
        std::process::exit(1);
    }
}

/// 访问日志：API 成功请求记 debug，4xx 记 warn，5xx 记 error；静态资源仅 debug
async fn log_requests(req: Request, next: Next) -> Response {
    let method = req.method().clone();
    // 优先用路由模板（避免把 login_id 等动态路径参数写进日志）
    let path = req
        .extensions()
        .get::<MatchedPath>()
        .map(|p| p.as_str().to_owned())
        .unwrap_or_else(|| req.uri().path().to_owned());
    let started = Instant::now();
    let res = next.run(req).await;
    let status = res.status();
    let latency_ms = started.elapsed().as_millis() as u64;

    if status.is_server_error() {
        error!(%method, %path, status = status.as_u16(), latency_ms, "请求处理失败");
    } else if status.is_client_error() && path.starts_with("/api/") {
        warn!(%method, %path, status = status.as_u16(), latency_ms, "请求被拒绝");
    } else {
        debug!(%method, %path, status = status.as_u16(), latency_ms, "请求完成");
    }
    res
}

/// 装配全部路由与同源前端托管（独立函数便于集成测试直接构造 Router）
fn build_app(state: AppState) -> Router {
    Router::new()
        .route("/api/auth/status", get(auth_status))
        .route("/api/auth/qr/generate", post(qr_generate))
        .route("/api/auth/qr/poll/{login_id}", get(qr_poll))
        .route("/api/auth/password", post(password_login))
        .route("/api/auth/password/captcha", post(captcha_submit))
        .route("/api/auth/sms", post(sms_submit))
        .route("/api/auth/logout", post(logout))
        .route("/api/files", get(list_files))
        .route("/api/files/download/{scope}/{id}", get(download_url))
        // 兼容旧版前端/书签：未带 scope 的直链固定按个人云解析
        .route(
            "/api/files/download/{id}",
            get(download_url_personal_legacy),
        )
        .route("/api/files/mkdir", post(create_folder))
        .route("/api/files/rename", post(rename_entry))
        .route("/api/files/delete", post(delete_entries))
        .route("/api/files/transfer", post(transfer_entries))
        .route("/api/capacity", get(capacity))
        .route("/api/upload/session", post(upload_session))
        .route("/api/upload/session/{id}/part-urls", post(upload_part_urls))
        .route(
            "/api/upload/session/{id}/part/{part}",
            put(upload_part_proxy).layer(DefaultBodyLimit::max(MAX_PART_BODY_BYTES)),
        )
        .route("/api/upload/session/{id}/commit", post(upload_commit))
        // ---------- Emby 兼容音乐服务器 ----------
        .route("/emby/System/Info/Public", get(music::system_info_public))
        .route("/emby/System/Ping", get(music::system_ping))
        .route(
            "/emby/Users/AuthenticateByName",
            post(music::authenticate_by_name),
        )
        .route("/emby/Users/{user_id}/Views", get(music::user_views))
        .route("/emby/Users/{user_id}/Items", get(music::user_items))
        .route("/emby/Artists", get(music::emby_artists))
        .route("/emby/AlbumArtists", get(music::emby_album_artists))
        .route("/emby/MusicGenres", get(music::emby_music_genres))
        .route("/emby/Items/{id}", get(music::item_detail))
        .route("/emby/Items/{id}/PlaybackInfo", post(music::playback_info))
        .route("/emby/Audio/{id}/universal", get(music::audio_universal))
        .route("/emby/Audio/{id}/stream", get(music::audio_stream))
        .route("/emby/Audio/{id}/original", get(music::audio_original))
        .route("/emby/Items/{id}/Download", get(music::item_download))
        .route("/emby/Items/{id}/File", get(music::item_file))
        .route("/emby/Items/{id}/Images/Primary", get(music::item_image))
        .route(
            "/emby/Items/{id}/Images/Primary/{tag}",
            get(music::item_image),
        )
        // ---------- 音乐服务器管理 ----------
        .route(
            "/api/music/settings",
            get(music::music_settings_get).put(music::music_settings_put),
        )
        .route("/api/music/rescan", post(music::music_rescan))
        .route("/api/music/status", get(music::music_status))
        .route("/api/music/library", get(music::music_library))
        .with_state(state)
        .fallback(static_handler)
        .layer(middleware::from_fn(log_requests))
}

// ---------- 认证 ----------

/// `/api/auth/status` 响应：认证态 + 后端下发的驱动与运行信息（前端不再硬编码）
#[derive(serde::Serialize)]
struct StatusResponse {
    #[serde(flatten)]
    auth: AuthStatus,
    driver_name: &'static str,
    driver_transport: &'static str,
    login_storage: String,
    backend_url: String,
}

async fn auth_status(State(st): State<AppState>) -> Json<StatusResponse> {
    let mut status = st.auth.auth_status().await;
    let cloud = st.use_cloud189();
    status.driver = if cloud {
        "cloud189".into()
    } else {
        "mock".into()
    };
    if !status.logged_in && !cloud {
        status.message = "未登录，当前展示内置示例数据（Mock 驱动）。请到设置页完成登录。".into();
    }
    let (driver_name, driver_transport, login_storage) = if cloud {
        (
            "天翼云盘 189CloudPC",
            "189CloudPC（sessionKey 签名）",
            format!("{SESSION_PATH}（本机）"),
        )
    } else {
        (
            "Mock 示例驱动",
            "内置示例数据（无需登录）",
            "无需登录态（不落盘）".to_string(),
        )
    };
    Json(StatusResponse {
        auth: status,
        driver_name,
        driver_transport,
        login_storage,
        backend_url: format!("http://{}:{}", st.cfg.host, st.cfg.port),
    })
}

async fn qr_generate(State(st): State<AppState>) -> Result<Json<QrLogin>, ApiError> {
    Ok(Json(st.auth.qr_generate().await?))
}

async fn qr_poll(
    State(st): State<AppState>,
    Path(login_id): Path<String>,
) -> Result<Json<QrPoll>, ApiError> {
    if login_id.trim().is_empty() {
        return Err(ApiError::invalid_input("缺少 login_id"));
    }
    Ok(Json(st.auth.qr_poll(&login_id).await?))
}

#[derive(serde::Deserialize)]
struct PasswordLoginReq {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
}

async fn password_login(
    State(st): State<AppState>,
    payload: Result<Json<PasswordLoginReq>, JsonRejection>,
) -> Result<Json<LoginStep>, ApiError> {
    let Json(body) = payload
        .map_err(|e| ApiError::invalid_input(format!("请求体格式错误：{}", e.body_text())))?;
    Ok(Json(
        st.auth
            .password_login(&body.username, &body.password)
            .await?,
    ))
}

#[derive(serde::Deserialize)]
struct CaptchaReq {
    #[serde(default)]
    login_id: String,
    #[serde(default)]
    validate_code: String,
}

async fn captcha_submit(
    State(st): State<AppState>,
    payload: Result<Json<CaptchaReq>, JsonRejection>,
) -> Result<Json<LoginStep>, ApiError> {
    let Json(body) = payload
        .map_err(|e| ApiError::invalid_input(format!("请求体格式错误：{}", e.body_text())))?;
    Ok(Json(
        st.auth
            .submit_captcha(&body.login_id, &body.validate_code)
            .await?,
    ))
}

#[derive(serde::Deserialize)]
struct SmsReq {
    #[serde(default)]
    login_id: String,
    #[serde(default)]
    code: String,
}

async fn sms_submit(
    State(st): State<AppState>,
    payload: Result<Json<SmsReq>, JsonRejection>,
) -> Result<Json<LoginStep>, ApiError> {
    let Json(body) = payload
        .map_err(|e| ApiError::invalid_input(format!("请求体格式错误：{}", e.body_text())))?;
    Ok(Json(st.auth.sms_submit(&body.login_id, &body.code).await?))
}

async fn logout(State(st): State<AppState>) -> Result<Json<serde_json::Value>, ApiError> {
    session::clear_session(&st.store)
        .await
        .map_err(ApiError::internal)?;
    info!("已退出登录并清除本机会话");
    Ok(Json(serde_json::json!({ "ok": true })))
}

// ---------- 文件 ----------

#[derive(serde::Deserialize)]
struct ListQuery {
    /// 文件域：personal（默认）/ family
    #[serde(default)]
    scope: Option<FileScope>,
    #[serde(default)]
    parent_id: Option<String>,
}

/// 个人云根目录 folderId 为 `-11`，家庭云根目录为空串
fn root_id(scope: FileScope) -> &'static str {
    match scope {
        FileScope::Personal => "-11",
        FileScope::Family => "",
    }
}

async fn list_files(
    State(st): State<AppState>,
    query: Result<Query<ListQuery>, QueryRejection>,
) -> Result<Json<Vec<FileEntry>>, ApiError> {
    let Query(q) =
        query.map_err(|e| ApiError::invalid_input(format!("查询参数错误：{}", e.body_text())))?;
    let scope = q.scope.unwrap_or_default();
    let parent_id = q.parent_id.unwrap_or_else(|| root_id(scope).to_string());
    // 个人云 ID 恒为整数；家庭云目录 ID 为字符串（根目录为空串），不做整数限制
    if scope == FileScope::Personal && parent_id.trim().parse::<i64>().is_err() {
        return Err(ApiError::invalid_input(
            "查询参数错误：个人云 parent_id 必须为整数",
        ));
    }
    debug!(%scope, parent_id, "查询文件列表");
    Ok(Json(st.active().list(scope, &parent_id).await?))
}

async fn download_url(
    State(st): State<AppState>,
    path: Result<Path<(FileScope, String)>, PathRejection>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Path((scope, file_id)) =
        path.map_err(|e| ApiError::invalid_input(format!("路径参数错误：{}", e.body_text())))?;
    resolve_download(&st, scope, &file_id).await
}

/// 旧路由 `/api/files/download/{id}`：固定为个人云
async fn download_url_personal_legacy(
    State(st): State<AppState>,
    path: Result<Path<String>, PathRejection>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Path(file_id) =
        path.map_err(|e| ApiError::invalid_input(format!("路径参数错误：{}", e.body_text())))?;
    resolve_download(&st, FileScope::Personal, &file_id).await
}

async fn resolve_download(
    st: &AppState,
    scope: FileScope,
    file_id: &str,
) -> Result<Json<serde_json::Value>, ApiError> {
    if file_id.trim().is_empty() {
        return Err(ApiError::invalid_input("路径参数错误：文件 ID 不能为空"));
    }
    if scope == FileScope::Personal && file_id.trim().parse::<i64>().is_err() {
        return Err(ApiError::invalid_input(
            "路径参数错误：个人云文件 ID 必须为整数",
        ));
    }
    let driver = if st.use_cloud189() {
        "cloud189"
    } else {
        "mock"
    };
    let url = st.active().download_url(scope, file_id).await?;
    info!(%scope, file_id, driver, "获取下载直链成功");
    Ok(Json(serde_json::json!({ "url": url })))
}

// ---------- 文件操作（新建 / 重命名 / 删除 / 移动 / 复制）----------

fn validate_entry_name(raw: &str, what: &str) -> Result<String, ApiError> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(ApiError::invalid_input(format!("{what}不能为空")));
    }
    if name.chars().count() > 255 {
        return Err(ApiError::invalid_input(format!(
            "{what}过长（最多 255 个字符）"
        )));
    }
    if name == "." || name == ".." || name.contains(['/', '\\']) {
        return Err(ApiError::invalid_input(format!(
            "{what}不能包含 / 或 \\，也不能是 . 或 .."
        )));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(ApiError::invalid_input(format!("{what}不能包含控制字符")));
    }
    Ok(name.to_string())
}

fn validate_dir_id(scope: FileScope, id: &str, what: &str) -> Result<(), ApiError> {
    if scope == FileScope::Personal && id.trim().parse::<i64>().is_err() {
        return Err(ApiError::invalid_input(format!("个人云{what}必须为整数")));
    }
    Ok(())
}

fn validate_items(items: &[FileOpItem]) -> Result<(), ApiError> {
    if items.is_empty() {
        return Err(ApiError::invalid_input("请选择要操作的文件或文件夹"));
    }
    if items.len() > 100 {
        return Err(ApiError::invalid_input("单次最多操作 100 项"));
    }
    if items
        .iter()
        .any(|i| i.id.trim().is_empty() || i.name.trim().is_empty())
    {
        return Err(ApiError::invalid_input("条目缺少 ID 或名称"));
    }
    Ok(())
}

#[derive(serde::Deserialize)]
struct MkdirReq {
    #[serde(default)]
    scope: FileScope,
    parent_id: String,
    name: String,
}

async fn create_folder(
    State(st): State<AppState>,
    payload: Result<Json<MkdirReq>, JsonRejection>,
) -> Result<Json<FileEntry>, ApiError> {
    let Json(body) = payload
        .map_err(|e| ApiError::invalid_input(format!("请求体格式错误：{}", e.body_text())))?;
    validate_dir_id(body.scope, &body.parent_id, "目录 ID")?;
    let name = validate_entry_name(&body.name, "文件夹名称")?;
    let entry = st
        .active()
        .mkdir(body.scope, &body.parent_id, &name)
        .await?;
    info!(
        scope = %body.scope,
        parent_id = body.parent_id,
        folder_id = %entry.id,
        "新建文件夹完成"
    );
    Ok(Json(entry))
}

#[derive(serde::Deserialize)]
struct RenameReq {
    #[serde(default)]
    scope: FileScope,
    id: String,
    is_dir: bool,
    name: String,
}

async fn rename_entry(
    State(st): State<AppState>,
    payload: Result<Json<RenameReq>, JsonRejection>,
) -> Result<Json<FileEntry>, ApiError> {
    let Json(body) = payload
        .map_err(|e| ApiError::invalid_input(format!("请求体格式错误：{}", e.body_text())))?;
    validate_dir_id(body.scope, &body.id, "文件 ID")?;
    let name = validate_entry_name(&body.name, "新名称")?;
    let entry = st
        .active()
        .rename(body.scope, &body.id, body.is_dir, &name)
        .await?;
    info!(scope = %body.scope, id = body.id, new_name = %name, "重命名完成");
    Ok(Json(entry))
}

#[derive(serde::Deserialize)]
struct DeleteReq {
    #[serde(default)]
    scope: FileScope,
    items: Vec<FileOpItem>,
}

async fn delete_entries(
    State(st): State<AppState>,
    payload: Result<Json<DeleteReq>, JsonRejection>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Json(body) = payload
        .map_err(|e| ApiError::invalid_input(format!("请求体格式错误：{}", e.body_text())))?;
    validate_items(&body.items)?;
    st.active().delete(body.scope, &body.items).await?;
    info!(scope = %body.scope, count = body.items.len(), "删除完成");
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(serde::Deserialize)]
struct TransferReq {
    #[serde(default)]
    scope: FileScope,
    action: TransferAction,
    items: Vec<FileOpItem>,
    target_id: String,
    #[serde(default)]
    target_name: String,
}

async fn transfer_entries(
    State(st): State<AppState>,
    payload: Result<Json<TransferReq>, JsonRejection>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Json(body) = payload
        .map_err(|e| ApiError::invalid_input(format!("请求体格式错误：{}", e.body_text())))?;
    validate_items(&body.items)?;
    validate_dir_id(body.scope, &body.target_id, "目标目录 ID")?;
    if body.items.iter().any(|i| i.id == body.target_id) {
        return Err(ApiError::invalid_input(
            "不能将文件夹移动到自身内部，请选择其他目录",
        ));
    }
    let target_name = body.target_name.trim();
    let label = match body.action {
        TransferAction::Move => "移动",
        TransferAction::Copy => "复制",
    };
    st.active()
        .transfer(
            body.scope,
            body.action,
            &body.items,
            &body.target_id,
            target_name,
        )
        .await?;
    info!(
        scope = %body.scope,
        action = label,
        count = body.items.len(),
        target_id = body.target_id,
        "{label}完成"
    );
    Ok(Json(serde_json::json!({ "ok": true })))
}

// ---------- 容量 ----------

async fn capacity(State(st): State<AppState>) -> Result<Json<CapacityInfo>, ApiError> {
    let mut info = st.active().capacity().await?;
    // 配置可强制覆盖自动判定，兼容「存储融合 / 未融合」两类账户
    match st.cfg.capacity_mode.as_str() {
        "merged" => info.merged = true,
        "split" => info.merged = false,
        _ => {}
    }
    debug!(
        total = info.total,
        used = info.used,
        merged = info.merged,
        "容量统计获取成功"
    );
    Ok(Json(info))
}

// ---------- 上传（M2：创建会话 + 秒传探测） ----------

#[derive(serde::Deserialize)]
struct UploadSessionReq {
    #[serde(default)]
    scope: FileScope,
    /// 目标目录 ID（个人云根 `-11`，家庭云根为空串）
    parent_id: String,
    file_name: String,
    file_size: i64,
    /// 整个文件的 MD5（32 位 hex，大小写不敏感）
    #[serde(default)]
    md5: String,
    /// 分片摘要：文件超过单个分片时必填（各分片 MD5 以 `\n` 连接的 MD5）；
    /// 不超过单个分片时可省略，默认等于 `md5`
    #[serde(default)]
    slice_md5: String,
    /// 同名文件是否覆盖，默认 false
    #[serde(default)]
    overwrite: bool,
}

#[derive(serde::Serialize)]
struct UploadSessionResp {
    /// uploading：会话已创建，等待上传分片；done：秒传命中，文件已创建
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    upload_file_id: Option<String>,
    scope: FileScope,
    file_name: String,
    file_size: i64,
    slice_size: i64,
    slice_count: u32,
    /// 会话有效期（秒），仅 uploading 时返回
    #[serde(skip_serializing_if = "Option::is_none")]
    expires_in: Option<u64>,
    /// 秒传命中时返回的新文件条目
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<FileEntry>,
}

fn normalize_md5(raw: &str, what: &str) -> Result<String, ApiError> {
    let v = raw.trim();
    if v.len() != 32 || !v.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(ApiError::invalid_input(format!(
            "{what} 必须为 32 位十六进制字符串"
        )));
    }
    Ok(v.to_ascii_uppercase())
}

async fn upload_session(
    State(st): State<AppState>,
    payload: Result<Json<UploadSessionReq>, JsonRejection>,
) -> Result<Json<UploadSessionResp>, ApiError> {
    let Json(body) = payload
        .map_err(|e| ApiError::invalid_input(format!("请求体格式错误：{}", e.body_text())))?;
    let scope = body.scope;
    validate_dir_id(scope, &body.parent_id, "目标目录 ID")?;
    let file_name = validate_entry_name(&body.file_name, "文件名")?;
    if body.file_size <= 0 {
        return Err(ApiError::invalid_input(
            "文件大小必须大于 0（天翼云盘不支持上传空文件）",
        ));
    }
    let md5 = normalize_md5(&body.md5, "文件 MD5")?;
    let slice_size = upload_slice_size(body.file_size);
    let slice_count = upload_slice_count(body.file_size, slice_size);
    let slice_md5 = if body.slice_md5.trim().is_empty() {
        if slice_count > 1 {
            return Err(ApiError::invalid_input(format!(
                "文件超过单个分片（{} MiB），需提供分片摘要 slice_md5",
                slice_size / (1024 * 1024)
            )));
        }
        md5.clone()
    } else {
        normalize_md5(&body.slice_md5, "分片摘要 slice_md5")?
    };

    let init_req = UploadInitRequest {
        scope,
        parent_id: body.parent_id.clone(),
        file_name: file_name.clone(),
        file_size: body.file_size,
        md5: md5.clone(),
        slice_md5: slice_md5.clone(),
        slice_size,
        overwrite: body.overwrite,
    };
    let init = st.active().upload_init(&init_req).await?;

    // 秒传命中：上游已直接提交完成，无需保留会话
    if let Some(file) = init.file {
        info!(%scope, file_size = body.file_size, file_id = %file.id, "秒传完成");
        return Ok(Json(UploadSessionResp {
            status: "done",
            session_id: None,
            upload_file_id: None,
            scope,
            file_name,
            file_size: body.file_size,
            slice_size,
            slice_count,
            expires_in: None,
            file: Some(file),
        }));
    }

    let session_id = Uuid::new_v4().to_string();
    st.uploads.insert(UploadSession {
        id: session_id.clone(),
        scope,
        parent_id: body.parent_id,
        file_name: file_name.clone(),
        file_size: body.file_size,
        slice_size,
        slice_count,
        upload_file_id: init.upload_file_id.clone(),
        md5,
        slice_md5,
        overwrite: body.overwrite,
        created_at: Instant::now(),
    });
    info!(
        %scope,
        file_size = body.file_size,
        slice_size,
        slice_count,
        session_id,
        "上传会话已创建"
    );
    Ok(Json(UploadSessionResp {
        status: "uploading",
        session_id: Some(session_id),
        upload_file_id: Some(init.upload_file_id),
        scope,
        file_name,
        file_size: body.file_size,
        slice_size,
        slice_count,
        expires_in: Some(SESSION_TTL.as_secs()),
        file: None,
    }))
}

// ---------- 上传（M2：分片地址 + 中转兜底）----------

/// 分片中转上传单次请求体上限：覆盖 50 MiB 分片并留余量（超大文件的分片会继续放大）
const MAX_PART_BODY_BYTES: usize = 256 * 1024 * 1024;
/// 单次最多申请的分片地址数量（分片信息过多会被上游拒绝）
const MAX_PART_URLS_PER_REQ: usize = 50;

#[derive(serde::Deserialize)]
struct PartSpecReq {
    parts: Vec<UploadPartSpec>,
}

#[derive(serde::Deserialize)]
struct PartProxyQuery {
    /// 分片字节 MD5 的 Base64（与取地址时一致，上游据此校验分片内容）
    #[serde(default)]
    md5: String,
}

/// 校验分片 MD5 为 16 字节的 Base64，返回去空白后的原串
fn validate_md5_base64(raw: &str, what: &str) -> Result<String, ApiError> {
    let v = raw.trim();
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(v)
        .map_err(|_| ApiError::invalid_input(format!("{what}必须为 Base64 编码的分片 MD5")))?;
    if decoded.len() != 16 {
        return Err(ApiError::invalid_input(format!(
            "{what}长度不正确（应为 16 字节 MD5 的 Base64）"
        )));
    }
    Ok(v.to_string())
}

fn upload_session_or_err(st: &AppState, id: &str) -> Result<UploadSession, ApiError> {
    st.uploads.get(id).ok_or_else(|| {
        ApiError::new(
            StatusCode::NOT_FOUND,
            "UPLOAD_SESSION_NOT_FOUND",
            "上传会话不存在或已过期，请重新创建上传会话",
        )
    })
}

fn validate_part_number(session: &UploadSession, part: u32) -> Result<(), ApiError> {
    if part == 0 || part > session.slice_count {
        return Err(ApiError::invalid_input(format!(
            "分片号超出范围（应为 1–{}）",
            session.slice_count
        )));
    }
    Ok(())
}

/// 第 `part` 个分片（1 起）的字节数：最后一个分片可能小于 slice_size
fn expected_part_len(session: &UploadSession, part: u32) -> i64 {
    if part < session.slice_count {
        session.slice_size
    } else {
        session.file_size - session.slice_size * i64::from(session.slice_count - 1)
    }
}

/// POST /api/upload/session/{id}/part-urls
/// 返回分片的预签名直传地址与必需请求头（浏览器直传优先；失败时调用中转接口兜底）
async fn upload_part_urls(
    State(st): State<AppState>,
    Path(id): Path<String>,
    payload: Result<Json<PartSpecReq>, JsonRejection>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Json(body) = payload
        .map_err(|e| ApiError::invalid_input(format!("请求体格式错误：{}", e.body_text())))?;
    let session = upload_session_or_err(&st, &id)?;
    if body.parts.is_empty() {
        return Err(ApiError::invalid_input("请指定要申请上传地址的分片"));
    }
    if body.parts.len() > MAX_PART_URLS_PER_REQ {
        return Err(ApiError::invalid_input(format!(
            "单次最多申请 {MAX_PART_URLS_PER_REQ} 个分片的上传地址"
        )));
    }
    let mut seen = std::collections::HashSet::new();
    let mut specs = Vec::with_capacity(body.parts.len());
    for p in &body.parts {
        validate_part_number(&session, p.part_number)?;
        if !seen.insert(p.part_number) {
            return Err(ApiError::invalid_input(format!(
                "分片号 {} 重复",
                p.part_number
            )));
        }
        let md5 = validate_md5_base64(&p.md5_base64, "分片 MD5")?;
        specs.push(UploadPartSpec {
            part_number: p.part_number,
            md5_base64: md5,
        });
    }
    let mut urls = st
        .active()
        .upload_part_urls(session.scope, &session.upload_file_id, &specs)
        .await?;
    // 统一按分片号升序返回，前端可按下标直接对应分片
    urls.sort_by_key(|p| p.part_number);
    debug!(session_id = %session.id, count = urls.len(), "分片上传地址已返回");
    Ok(Json(serde_json::json!({ "parts": urls })))
}

/// PUT /api/upload/session/{id}/part/{part}?md5=<base64>
/// 后端中转上传分片：请求体为分片原始字节（浏览器直传被 CORS/禁止请求头拦截时兜底）
async fn upload_part_proxy(
    State(st): State<AppState>,
    path: Result<Path<(String, u32)>, PathRejection>,
    query: Result<Query<PartProxyQuery>, QueryRejection>,
    body: Bytes,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Path((id, part)) =
        path.map_err(|e| ApiError::invalid_input(format!("路径参数格式错误：{}", e.body_text())))?;
    let Query(q) = query
        .map_err(|e| ApiError::invalid_input(format!("查询参数格式错误：{}", e.body_text())))?;
    let session = upload_session_or_err(&st, &id)?;
    validate_part_number(&session, part)?;
    let md5 = validate_md5_base64(&q.md5, "分片 MD5")?;
    let expected = expected_part_len(&session, part);
    if body.len() as i64 != expected {
        return Err(ApiError::invalid_input(format!(
            "分片大小不符：第 {part} 个分片应为 {expected} 字节，实际 {} 字节",
            body.len()
        )));
    }
    st.active()
        .upload_part_put(
            session.scope,
            &session.upload_file_id,
            &UploadPartSpec {
                part_number: part,
                md5_base64: md5,
            },
            body,
        )
        .await?;
    info!(session_id = %session.id, part, bytes = expected, "分片中转上传完成");
    Ok(Json(serde_json::json!({
        "ok": true, "part_number": part, "bytes": expected
    })))
}

/// POST /api/upload/session/{id}/commit
/// 提交上传：上游生成文件条目；成功后立即清除会话（不可重复提交）
async fn upload_commit(
    State(st): State<AppState>,
    path: Result<Path<String>, PathRejection>,
) -> Result<Json<FileEntry>, ApiError> {
    let Path(id) =
        path.map_err(|e| ApiError::invalid_input(format!("路径参数格式错误：{}", e.body_text())))?;
    let session = upload_session_or_err(&st, &id)?;
    let req = UploadCommitRequest {
        scope: session.scope,
        parent_id: session.parent_id.clone(),
        file_name: session.file_name.clone(),
        file_size: session.file_size,
        md5: session.md5.clone(),
        slice_md5: session.slice_md5.clone(),
        overwrite: session.overwrite,
        upload_file_id: session.upload_file_id.clone(),
    };
    let file = st.active().upload_commit(&req).await?;
    // 提交成功后会话即失效：清除后重复提交返回 404
    st.uploads.remove(&id);
    info!(
        %session.scope,
        session_id = %id,
        file_id = %file.id,
        size = file.size,
        "上传提交成功"
    );
    Ok(Json(file))
}

// ---------- 前端静态资源 ----------

async fn static_handler(method: Method, uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path == "api" || path.starts_with("api/") || path == "emby" || path.starts_with("emby/") {
        // API 前缀不回退 SPA，未匹配路由统一 JSON 404
        return ApiError::not_found().into_response();
    }
    if method != Method::GET && method != Method::HEAD {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let path = if path.is_empty() { "index.html" } else { path };
    match FrontendAssets::get(path) {
        Some(content) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            Response::builder()
                .header(header::CONTENT_TYPE, mime.as_ref())
                .body(Body::from(content.data.into_owned()))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        None => {
            // 带扩展名的缺失资源直接 404；其余路径回退到 index.html（SPA）
            if path.rsplit('/').next().is_some_and(|s| s.contains('.')) {
                return StatusCode::NOT_FOUND.into_response();
            }
            match FrontendAssets::get("index.html") {
                Some(index) => Response::builder()
                    .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
                    .body(Body::from(index.data.into_owned()))
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
                None => (
                    StatusCode::NOT_FOUND,
                    "前端产物未构建：请在 frontend 目录执行 npm run build",
                )
                    .into_response(),
            }
        }
    }
}
