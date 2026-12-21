mod config;
mod driver;
mod error;
mod session;

#[cfg(test)]
mod tests;

use axum::body::Body;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{MatchedPath, Path, Query, Request, State};
use axum::http::{header, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use config::AppConfig;
use driver::cloud189::Cloud189Driver;
use driver::mock::MockDriver;
use driver::{
    AuthProvider, AuthStatus, CapacityInfo, FileDriver, FileEntry, FileOpItem, FileScope,
    LoginStep, QrLogin, QrPoll, TransferAction,
};
use error::ApiError;
use rust_embed::RustEmbed;
use session::SessionStore;
use std::sync::{Arc, RwLock};
use std::time::Instant;
use tracing::{debug, error, info, warn};
use tracing_subscriber::EnvFilter;

/// 数据文件路径：启动装配与状态接口展示共用，避免提示与实际不一致
const SESSION_PATH: &str = "data/session.json";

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
    };

    let port = cfg.port;
    let app = build_app(state);

    // 仅监听回环地址：登录态可操作云盘，禁止暴露到局域网
    let listener = match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
        Ok(l) => l,
        Err(e) => {
            error!(port, error = %e, "监听端口失败");
            std::process::exit(1);
        }
    };
    info!(
        url = %format!("http://127.0.0.1:{port}"),
        "tianyi-web-client 已启动（API + 前端静态资源）"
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
        backend_url: format!("http://127.0.0.1:{}", st.cfg.port),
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

// ---------- 上传（M2 占位） ----------

async fn upload_session() -> Result<Json<serde_json::Value>, ApiError> {
    Err(ApiError::not_implemented(
        "直传上传将在 M2 实现：createUploadFile 会话 + 浏览器分片直传 + MD5 秒传",
    ))
}

// ---------- 前端静态资源 ----------

async fn static_handler(method: Method, uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path == "api" || path.starts_with("api/") {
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
