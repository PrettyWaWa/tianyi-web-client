//! 路由集成测试：用 mock 驱动 + 临时会话目录构造 Router，经 tower oneshot 走完整 HTTP 链路
use super::*;
use crate::config::AppConfig;
use crate::driver::cloud189::Cloud189Driver;
use crate::driver::mock::MockDriver;
use crate::session::SessionStore;
use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use base64::Engine as _;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tower::ServiceExt;

struct Fixture {
    app: Router,
    dir: PathBuf,
}

impl Fixture {
    /// driver 固定为 mock，避免测试触网；认证路由仍用真实 Cloud189Driver 验证流程缺失等本地校验
    fn new(driver: &str) -> Self {
        Self::new_on(driver, 8090)
    }

    /// 指定配置端口的测试夹具，用于验证后端地址来自配置而非前端硬编码
    fn new_on(driver: &str, port: u16) -> Self {
        Self::build(driver, port, "auto")
    }

    /// 指定容量展示口径（auto / merged / split），用于验证融合/未融合账户兼容
    fn with_capacity_mode(driver: &str, capacity_mode: &str) -> Self {
        Self::build(driver, 8090, capacity_mode)
    }

    fn build(driver: &str, port: u16, capacity_mode: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("tianyi-api-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let session_path = dir.join("session.json");
        let device_path = dir.join("device.json");
        let music_path = dir.join("music-server.json");
        let store = Arc::new(RwLock::new(SessionStore::new(
            session_path.to_str().unwrap(),
        )));
        let c189 = Arc::new(Cloud189Driver::with_device_path(
            store.clone(),
            device_path.to_str().unwrap(),
        ));
        let state = AppState {
            cfg: Arc::new(AppConfig {
                port,
                driver: driver.into(),
                capacity_mode: capacity_mode.into(),
                ..AppConfig::default()
            }),
            store,
            mock: Arc::new(MockDriver::new()),
            c189: c189.clone(),
            auth: c189,
            uploads: Arc::new(UploadRegistry::new()),
            music: Arc::new(crate::music::MusicServer::new(music_path.to_str().unwrap())),
        };
        Self {
            app: build_app(state),
            dir,
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn send(app: &Router, req: Request<Body>) -> (StatusCode, header::HeaderMap, Vec<u8>) {
    let res = app.clone().oneshot(req).await.expect("路由调用失败");
    let status = res.status();
    let headers = res.headers().clone();
    let body = res
        .into_body()
        .collect()
        .await
        .expect("读取响应体失败")
        .to_bytes()
        .to_vec();
    (status, headers, body)
}

fn req_get(uri: &str) -> Request<Body> {
    Request::builder().uri(uri).body(Body::empty()).unwrap()
}

fn req_post_json(uri: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap()
}

fn body_json(body: &[u8]) -> Value {
    serde_json::from_slice(body)
        .unwrap_or_else(|e| panic!("响应不是 JSON: {e}; body={}", String::from_utf8_lossy(body)))
}

fn error_code(body: &[u8]) -> String {
    body_json(body)["error"]["code"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

// ---------- 文件接口 ----------

#[tokio::test]
async fn list_files_returns_mock_tree() {
    let f = Fixture::new("mock");

    let (status, headers, body) = send(&f.app, req_get("/api/files")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .starts_with("application/json"));
    let v = body_json(&body);
    let arr = v.as_array().unwrap();
    assert_eq!(arr.len(), 8);
    assert!(arr[..4].iter().all(|e| e["is_dir"] == true));
    assert!(arr[4..].iter().all(|e| e["is_dir"] == false));
    assert!(arr.iter().all(|e| e["parent_id"] == "-11"));
    assert!(arr[0]["id"].is_string());

    let (status, _, body) = send(&f.app, req_get("/api/files?parent_id=101")).await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&body);
    let arr = v.as_array().unwrap();
    assert_eq!(arr.len(), 3);
    assert!(arr
        .iter()
        .all(|e| e["parent_id"] == "101" && e["is_dir"] == false));
    assert_eq!(arr[0]["ext"], "jpg");

    let (status, _, body) = send(&f.app, req_get("/api/files?parent_id=999")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body_json(&body), json!([]));
}

#[tokio::test]
async fn family_scope_lists_and_downloads_mock_family_tree() {
    let f = Fixture::new("mock");

    // 根目录无需传 parent_id：家庭云根 folderId 为空串
    let (status, _, body) = send(&f.app, req_get("/api/files?scope=family")).await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&body);
    let arr = v.as_array().unwrap();
    assert_eq!(arr.len(), 4);
    assert!(arr[..2].iter().all(|e| e["is_dir"] == true));
    assert!(arr.iter().all(|e| e["parent_id"] == ""));
    // 18 位家庭云 ID 以字符串返回，避免前端精度丢失
    assert!(arr
        .iter()
        .all(|e| e["id"].is_string() && e["id"].as_str().unwrap().len() >= 18));

    let (status, _, body) = send(
        &f.app,
        req_get("/api/files?scope=family&parent_id=923821198100228632"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let arr = body_json(&body);
    let arr = arr.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["parent_id"], "923821198100228632");
    assert_eq!(arr[0]["ext"], "jpg");

    let (status, _, body) = send(
        &f.app,
        req_get("/api/files/download/family/923861196645725783"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let url = body_json(&body)["url"].as_str().unwrap().to_string();
    assert!(url.contains("/family/file/923861196645725783"));
}

#[tokio::test]
async fn invalid_query_and_path_params_return_json_errors() {
    let f = Fixture::new("mock");

    let (status, _, body) = send(&f.app, req_get("/api/files?parent_id=oops")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(&body), "INVALID_INPUT");

    let (status, _, body) = send(&f.app, req_get("/api/files?scope=bogus")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(&body), "INVALID_INPUT");

    let (status, _, body) =
        send(&f.app, req_get("/api/files/download/personal/not-a-number")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(&body), "INVALID_INPUT");
    assert!(body_json(&body)["error"]["message"]
        .as_str()
        .unwrap()
        .contains("路径参数"));

    // 非法 scope 由路径反序列化直接拒绝
    let (status, _, body) = send(&f.app, req_get("/api/files/download/bogus/201")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(&body), "INVALID_INPUT");
}

#[tokio::test]
async fn download_url_returns_mock_link() {
    let f = Fixture::new("mock");
    let (status, _, body) = send(&f.app, req_get("/api/files/download/personal/201")).await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&body);
    assert!(v["url"].as_str().unwrap().contains("/personal/file/201"));
}

#[tokio::test]
async fn capacity_returns_mock_summary() {
    let f = Fixture::new("mock");
    let (status, _, body) = send(&f.app, req_get("/api/capacity")).await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&body);
    let total = v["total"].as_i64().unwrap();
    let used = v["used"].as_i64().unwrap();
    let free = v["free"].as_i64().unwrap();
    assert_eq!(total, 2 * 1024 * 1024 * 1024 * 1024);
    // 示例树内所有文件体积之和，与列表数据保持自洽
    assert_eq!(used, 9_055_134_644);
    assert_eq!(used + free, total);
    assert_eq!(v["merged"], true);
    assert!(!v["updated_at"].as_str().unwrap().is_empty());
}

#[tokio::test]
async fn capacity_mode_split_overrides_merged_flag() {
    let f = Fixture::with_capacity_mode("mock", "split");
    let (status, _, body) = send(&f.app, req_get("/api/capacity")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body_json(&body)["merged"], false);

    let f = Fixture::with_capacity_mode("mock", "merged");
    let (status, _, body) = send(&f.app, req_get("/api/capacity")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body_json(&body)["merged"], true);
}

#[tokio::test]
async fn capacity_requires_login_without_mock() {
    let f = Fixture::new("auto");
    let (status, _, body) = send(&f.app, req_get("/api/capacity")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error_code(&body), "AUTH_REQUIRED");
}

// ---------- 认证接口 ----------

#[tokio::test]
async fn auth_status_before_login_uses_mock() {
    let f = Fixture::new("mock");
    let (status, _, body) = send(&f.app, req_get("/api/auth/status")).await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&body);
    assert_eq!(v["logged_in"], false);
    assert_eq!(v["driver"], "mock");
    assert!(v["message"].as_str().unwrap().contains("Mock"));
    assert_eq!(v["driver_name"], "Mock 示例驱动");
    assert_eq!(v["driver_transport"], "内置示例数据（无需登录）");
    assert_eq!(v["login_storage"], "无需登录态（不落盘）");
    assert_eq!(v["backend_url"], "http://127.0.0.1:8090");
}

#[tokio::test]
async fn auto_driver_requires_login_instead_of_mock_data() {
    let f = Fixture::new("auto");
    let (status, _, body) = send(&f.app, req_get("/api/auth/status")).await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&body);
    assert_eq!(v["logged_in"], false);
    assert_eq!(v["driver"], "cloud189");
    assert_eq!(v["driver_name"], "天翼云盘 189CloudPC");
    assert!(v["message"].as_str().unwrap().contains("未登录"));

    // 未登录时不回退示例数据，直接 401
    let (status, _, body) = send(&f.app, req_get("/api/files")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error_code(&body), "AUTH_REQUIRED");

    let (status, _, body) = send(&f.app, req_get("/api/files/download/personal/201")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error_code(&body), "AUTH_REQUIRED");

    // 家庭云同样要求登录
    let (status, _, body) = send(&f.app, req_get("/api/files?scope=family")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error_code(&body), "AUTH_REQUIRED");
}

#[tokio::test]
async fn auth_status_cloud189_reports_driver_metadata_and_configured_port() {
    let f = Fixture::new_on("cloud189", 9123);
    let (status, _, body) = send(&f.app, req_get("/api/auth/status")).await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&body);
    assert_eq!(v["logged_in"], false);
    assert_eq!(v["driver"], "cloud189");
    assert_eq!(v["driver_name"], "天翼云盘 189CloudPC");
    assert_eq!(v["driver_transport"], "189CloudPC（sessionKey 签名）");
    assert_eq!(v["login_storage"], "data/session.json（本机）");
    assert_eq!(v["backend_url"], "http://127.0.0.1:9123");
    assert!(v["message"].as_str().unwrap().contains("未登录"));
}

#[tokio::test]
async fn password_login_validates_input_without_network() {
    let f = Fixture::new("mock");
    let (status, _, body) = send(
        &f.app,
        req_post_json("/api/auth/password", r#"{"username":"","password":""}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(&body), "INVALID_INPUT");
    assert!(body_json(&body)["error"]["message"]
        .as_str()
        .unwrap()
        .contains("不能为空"));
}

#[tokio::test]
async fn malformed_json_returns_json_error() {
    let f = Fixture::new("mock");

    let (status, _, body) = send(&f.app, req_post_json("/api/auth/password", "{bad")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(&body), "INVALID_INPUT");

    let (status, _, body) = send(&f.app, req_post_json("/api/auth/sms", "")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(&body), "INVALID_INPUT");
}

#[tokio::test]
async fn unknown_login_flow_returns_409() {
    let f = Fixture::new("mock");

    let (status, _, body) = send(&f.app, req_get("/api/auth/qr/poll/not-exist")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error_code(&body), "LOGIN_FLOW_MISSING");

    let (status, _, body) = send(
        &f.app,
        req_post_json("/api/auth/sms", r#"{"login_id":"nope","code":"123456"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error_code(&body), "LOGIN_FLOW_MISSING");

    let (status, _, body) = send(
        &f.app,
        req_post_json(
            "/api/auth/password/captcha",
            r#"{"login_id":"nope","validate_code":"1234"}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error_code(&body), "LOGIN_FLOW_MISSING");
}

#[tokio::test]
async fn sms_missing_login_id_is_invalid_input() {
    let f = Fixture::new("mock");
    let (status, _, body) = send(
        &f.app,
        req_post_json("/api/auth/sms", r#"{"login_id":"","code":"123456"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(&body), "INVALID_INPUT");
}

#[tokio::test]
async fn logout_succeeds_without_session() {
    let f = Fixture::new("mock");
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/logout")
        .body(Body::empty())
        .unwrap();
    let (status, _, body) = send(&f.app, req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body_json(&body), json!({ "ok": true }));
}

// ---------- 上传会话接口（M2）----------

const MD5_OK: &str = "FE89F5ACA7BA70935B54A7E78C6BE8B8";

#[tokio::test]
async fn upload_session_creates_session_for_new_file() {
    let f = Fixture::new("mock");

    let body = json!({
        "parent_id": "-11",
        "file_name": "新文件.txt",
        "file_size": 3900,
        "md5": MD5_OK.to_lowercase()
    })
    .to_string();
    let (status, _, body) = send(&f.app, req_post_json("/api/upload/session", &body)).await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&body);
    assert_eq!(v["status"], "uploading");
    assert_eq!(v["scope"], "personal");
    assert_eq!(v["file_name"], "新文件.txt");
    assert_eq!(v["file_size"], 3900);
    // 小文件同样使用 10 MiB 分片、共 1 片
    assert_eq!(v["slice_size"], 10 * 1024 * 1024);
    assert_eq!(v["slice_count"], 1);
    assert_eq!(v["expires_in"], 7200);
    assert!(v["session_id"].as_str().is_some_and(|s| !s.is_empty()));
    assert!(v["upload_file_id"]
        .as_str()
        .is_some_and(|s| s.starts_with("mock-upload-")));
    assert!(v.get("file").is_none());
}

#[tokio::test]
async fn upload_session_rapid_done_when_same_file_exists() {
    let f = Fixture::new("mock");

    // 目标目录已有同名同大小文件：mock 视为云端已有相同数据，秒传直接完成
    let body = json!({
        "parent_id": "-11",
        "file_name": "项目需求说明书 v3.1.pdf",
        "file_size": 2_483_712u64,
        "md5": MD5_OK
    })
    .to_string();
    let (status, _, body) = send(&f.app, req_post_json("/api/upload/session", &body)).await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&body);
    assert_eq!(v["status"], "done");
    assert!(v.get("session_id").is_none());
    assert!(v.get("expires_in").is_none());
    assert_eq!(v["file"]["id"], "201");
    assert_eq!(v["file"]["name"], "项目需求说明书 v3.1.pdf");
    assert_eq!(v["file"]["is_dir"], false);
    assert_eq!(v["file"]["size"], 2_483_712);
}

#[tokio::test]
async fn upload_session_supports_family_scope_and_multipart() {
    let f = Fixture::new("mock");

    // 家庭云根目录为空串；约 7.7 GiB 的文件按 10 MiB 切片共 786 片
    let body = json!({
        "scope": "family",
        "parent_id": "",
        "file_name": "家庭视频.mp4",
        "file_size": 8_241_254_400i64,
        "md5": MD5_OK,
        "slice_md5": "0123456789ABCDEF0123456789ABCDEF"
    })
    .to_string();
    let (status, _, body) = send(&f.app, req_post_json("/api/upload/session", &body)).await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&body);
    assert_eq!(v["status"], "uploading");
    assert_eq!(v["scope"], "family");
    assert_eq!(v["slice_size"], 10 * 1024 * 1024);
    assert_eq!(v["slice_count"], 786);
}

#[tokio::test]
async fn upload_session_rejects_invalid_input() {
    let f = Fixture::new("mock");
    let cases: Vec<(Value, &str)> = vec![
        (
            json!({"parent_id": "-11", "file_name": "", "file_size": 10, "md5": MD5_OK}),
            "不能为空",
        ),
        (
            json!({"parent_id": "-11", "file_name": "a/b.txt", "file_size": 10, "md5": MD5_OK}),
            "不能包含",
        ),
        (
            json!({"parent_id": "-11", "file_name": "a.txt", "file_size": 0, "md5": MD5_OK}),
            "大于 0",
        ),
        (
            json!({"parent_id": "-11", "file_name": "a.txt", "file_size": 10, "md5": "xyz"}),
            "32 位十六进制",
        ),
        (
            json!({"parent_id": "-11", "file_name": "a.txt", "file_size": 10, "md5": MD5_OK, "slice_md5": "123"}),
            "32 位十六进制",
        ),
        // 超过单个分片但未给分片摘要
        (
            json!({"parent_id": "-11", "file_name": "big.bin", "file_size": 11 * 1024 * 1024i64, "md5": MD5_OK}),
            "slice_md5",
        ),
        // 个人云目录 ID 必须为整数
        (
            json!({"parent_id": "abc", "file_name": "a.txt", "file_size": 10, "md5": MD5_OK}),
            "必须为整数",
        ),
    ];
    for (payload, needle) in cases {
        let (status, _, body) = send(
            &f.app,
            req_post_json("/api/upload/session", &payload.to_string()),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{payload}");
        assert_eq!(error_code(&body), "INVALID_INPUT", "{payload}");
        let msg = body_json(&body)["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        assert!(msg.contains(needle), "{payload} -> {msg}");
    }

    // 空请求体 / 缺少必填字段
    let (status, _, body) = send(&f.app, req_post_json("/api/upload/session", "")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(&body), "INVALID_INPUT");
    let (status, _, _) = send(
        &f.app,
        req_post_json(
            "/api/upload/session",
            &json!({"parent_id": "-11", "file_name": "a.txt"}).to_string(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 目标目录不存在（mock 校验）
    let (status, _, body) = send(
        &f.app,
        req_post_json(
            "/api/upload/session",
            &json!({"parent_id": "999999", "file_name": "a.txt", "file_size": 10, "md5": MD5_OK})
                .to_string(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body_json(&body)["error"]["message"]
        .as_str()
        .unwrap()
        .contains("目标目录不存在"));
}

// ---------- 上传分片地址与中转兜底（M2） ----------

fn b64_md5(hex32: &str) -> String {
    let bytes: Vec<u8> = (0..16)
        .map(|i| u8::from_str_radix(&hex32[i * 2..i * 2 + 2], 16).unwrap())
        .collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// query 里的 Base64 需转义（+ / = 不能被表单式解码破坏）
fn enc(s: &str) -> String {
    s.replace('+', "%2B")
        .replace('/', "%2F")
        .replace('=', "%3D")
}

fn req_put(uri: &str, body: Vec<u8>) -> Request<Body> {
    Request::builder()
        .method(Method::PUT)
        .uri(uri)
        .body(Body::from(body))
        .unwrap()
}

async fn new_upload_session(f: &Fixture, payload: Value) -> Value {
    let (status, _, body) = send(
        &f.app,
        req_post_json("/api/upload/session", &payload.to_string()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    body_json(&body)
}

#[tokio::test]
async fn upload_part_urls_returns_direct_targets_and_validates() {
    let f = Fixture::new("mock");
    // 15 MiB → 2 片
    let session = new_upload_session(
        &f,
        json!({
            "parent_id": "-11", "file_name": "两片.bin", "file_size": 15 * 1024 * 1024i64,
            "md5": "a".repeat(32), "slice_md5": "b".repeat(32)
        }),
    )
    .await;
    let sid = session["session_id"].as_str().unwrap().to_string();
    let uri = format!("/api/upload/session/{sid}/part-urls");

    let body = json!({"parts": [
        {"part_number": 2, "md5_base64": b64_md5(&"2".repeat(32))},
        {"part_number": 1, "md5_base64": b64_md5(&"1".repeat(32))}
    ]});
    let (status, _, resp) = send(&f.app, req_post_json(&uri, &body.to_string())).await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&resp);
    let parts = v["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 2);
    // 返回按分片号升序
    assert_eq!(parts[0]["part_number"], 1);
    assert_eq!(parts[1]["part_number"], 2);
    assert!(parts[0]["url"]
        .as_str()
        .unwrap()
        .starts_with("https://mock-upload.local/personal/mock-upload-"));
    assert!(parts[0]["url"].as_str().unwrap().ends_with("/part/1"));
    assert_eq!(
        parts[0]["headers"]["Content-Type"],
        "application/octet-stream"
    );

    // 空列表 / 超出分片数 / 重复分片 / 非法 md5 / 超过单次上限
    let bad_cases: Vec<(Value, u16, &str)> = vec![
        (json!({"parts": []}), 400, "请指定"),
        (
            json!({"parts": [{"part_number": 3, "md5_base64": b64_md5(&"1".repeat(32))}]}),
            400,
            "超出范围",
        ),
        (
            json!({"parts": [
                {"part_number": 1, "md5_base64": b64_md5(&"1".repeat(32))},
                {"part_number": 1, "md5_base64": b64_md5(&"1".repeat(32))}
            ]}),
            400,
            "重复",
        ),
        (
            json!({"parts": [{"part_number": 1, "md5_base64": "not-base64"}]}),
            400,
            "Base64",
        ),
        (
            json!({"parts": [{"part_number": 1, "md5_base64": "AAAA"}]}),
            400,
            "16 字节",
        ),
    ];
    for (payload, code, needle) in bad_cases {
        let (status, _, resp) = send(&f.app, req_post_json(&uri, &payload.to_string())).await;
        assert_eq!(status, StatusCode::from_u16(code).unwrap(), "{payload}");
        assert!(body_json(&resp)["error"]["message"]
            .as_str()
            .unwrap()
            .contains(needle));
    }

    // 单次最多 50 个分片地址（超出上限先于分片号校验被拒）
    let many: Vec<Value> = (1..=51)
        .map(|n| json!({"part_number": n, "md5_base64": b64_md5(&"1".repeat(32))}))
        .collect();
    let (status, _, resp) = send(
        &f.app,
        req_post_json(&uri, &json!({"parts": many}).to_string()),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body_json(&resp)["error"]["message"]
        .as_str()
        .unwrap()
        .contains("最多"));

    // 不存在的会话 → 404
    let (status, _, resp) = send(
        &f.app,
        req_post_json(
            "/api/upload/session/no-such/part-urls",
            &json!({"parts": [{"part_number": 1, "md5_base64": b64_md5(&"1".repeat(32))}]})
                .to_string(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error_code(&resp), "UPLOAD_SESSION_NOT_FOUND");
}

#[tokio::test]
async fn upload_part_proxy_accepts_matching_chunk_and_validates() {
    let f = Fixture::new("mock");
    let session = new_upload_session(
        &f,
        json!({"parent_id": "-11", "file_name": "小.txt", "file_size": 100, "md5": "c".repeat(32)}),
    )
    .await;
    let sid = session["session_id"].as_str().unwrap().to_string();
    let b64 = b64_md5(&"c".repeat(32));

    // 正确大小 → 中转成功
    let uri = format!("/api/upload/session/{sid}/part/1?md5={}", enc(&b64));
    let (status, _, resp) = send(&f.app, req_put(&uri, vec![7u8; 100])).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&resp));
    let v = body_json(&resp);
    assert_eq!(v["ok"], true);
    assert_eq!(v["part_number"], 1);
    assert_eq!(v["bytes"], 100);

    // 分片大小不符
    let (status, _, resp) = send(&f.app, req_put(&uri, vec![7u8; 99])).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body_json(&resp)["error"]["message"]
        .as_str()
        .unwrap()
        .contains("应为 100 字节"));

    // 缺少 / 非法 md5
    let (status, _, _) = send(
        &f.app,
        req_put(&format!("/api/upload/session/{sid}/part/1"), vec![7u8; 100]),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, resp) = send(
        &f.app,
        req_put(
            &format!("/api/upload/session/{sid}/part/1?md5=xyz"),
            vec![7u8; 100],
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body_json(&resp)["error"]["message"]
        .as_str()
        .unwrap()
        .contains("Base64"));

    // 分片号越界 / 非数字 / 会话不存在
    let (status, _, resp) = send(
        &f.app,
        req_put(
            &format!("/api/upload/session/{sid}/part/2?md5={}", enc(&b64)),
            vec![7u8; 100],
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body_json(&resp)["error"]["message"]
        .as_str()
        .unwrap()
        .contains("超出范围"));
    let (status, _, _) = send(
        &f.app,
        req_put(
            &format!("/api/upload/session/{sid}/part/abc?md5={}", enc(&b64)),
            vec![7u8; 100],
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, resp) = send(
        &f.app,
        req_put(
            &format!("/api/upload/session/none/part/1?md5={}", enc(&b64)),
            vec![7u8; 100],
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error_code(&resp), "UPLOAD_SESSION_NOT_FOUND");

    // 多片会话的最后一个分片按实际剩余字节校验（15 MiB → 第 2 片 5 MiB）
    let big = new_upload_session(
        &f,
        json!({
            "parent_id": "-11", "file_name": "两片.bin", "file_size": 15 * 1024 * 1024i64,
            "md5": "a".repeat(32), "slice_md5": "b".repeat(32)
        }),
    )
    .await;
    let big_id = big["session_id"].as_str().unwrap();
    let (status, _, resp) = send(
        &f.app,
        req_put(
            &format!(
                "/api/upload/session/{big_id}/part/2?md5={}",
                enc(&b64_md5(&"b".repeat(32)))
            ),
            vec![1u8; 10],
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body_json(&resp)["error"]["message"]
        .as_str()
        .unwrap()
        .contains("应为 5242880 字节"));
}

#[tokio::test]
async fn upload_commit_creates_file_and_clears_session() {
    let f = Fixture::new("mock");
    let session = new_upload_session(
        &f,
        json!({"parent_id": "-11", "file_name": "提交测试.txt", "file_size": 100, "md5": "c".repeat(32)}),
    )
    .await;
    let sid = session["session_id"].as_str().unwrap().to_string();

    let (status, _, body) = send(
        &f.app,
        req_post_json(&format!("/api/upload/session/{sid}/commit"), ""),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let file = body_json(&body);
    assert_eq!(file["name"], "提交测试.txt");
    assert_eq!(file["size"], 100);
    assert_eq!(file["is_dir"], false);
    assert_eq!(file["parent_id"], "-11");
    assert_eq!(file["ext"], "txt");
    assert!(file["id"].as_str().unwrap().parse::<i64>().is_ok());

    // 新文件已出现在列表
    let (_, _, list) = send(&f.app, req_get("/api/files")).await;
    let arr = body_json(&list);
    assert!(arr
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["id"] == file["id"] && e["name"] == "提交测试.txt"));

    // 会话已清除：重复提交 / 再取分片地址都返回 404
    let (status, _, resp) = send(
        &f.app,
        req_post_json(&format!("/api/upload/session/{sid}/commit"), ""),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error_code(&resp), "UPLOAD_SESSION_NOT_FOUND");
    let (status, _, resp) = send(
        &f.app,
        req_post_json(
            &format!("/api/upload/session/{sid}/part-urls"),
            &json!({"parts": [{"part_number": 1, "md5_base64": b64_md5(&"c".repeat(32))}]})
                .to_string(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error_code(&resp), "UPLOAD_SESSION_NOT_FOUND");

    // 未知会话提交 → 404
    let (status, _, resp) =
        send(&f.app, req_post_json("/api/upload/session/none/commit", "")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error_code(&resp), "UPLOAD_SESSION_NOT_FOUND");
}

#[tokio::test]
async fn upload_commit_renames_same_name_unless_overwrite() {
    let f = Fixture::new("mock");

    // 目标目录已有同名文件「架构评审会议纪要.docx」；用不同大小避免 mock 秒传命中
    let payload = json!({
        "parent_id": "-11", "file_name": "架构评审会议纪要.docx",
        "file_size": 500, "md5": "d".repeat(32)
    });
    let s1 = new_upload_session(&f, payload).await;
    let sid1 = s1["session_id"].as_str().unwrap().to_string();
    let (status, _, body) = send(
        &f.app,
        req_post_json(&format!("/api/upload/session/{sid1}/commit"), ""),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let renamed = body_json(&body);
    let renamed_name = renamed["name"].as_str().unwrap().to_string();
    // 与上游一致：不覆盖时自动改名「原名(YYYYMMDDHHMMSS).ext」，原文件保留
    assert!(
        renamed_name.starts_with("架构评审会议纪要("),
        "{renamed_name}"
    );
    assert!(renamed_name.ends_with(").docx"), "{renamed_name}");
    let stamp = &renamed_name["架构评审会议纪要(".len()..renamed_name.len() - ").docx".len()];
    assert_eq!(stamp.len(), 14, "{renamed_name}");
    assert!(stamp.chars().all(|c| c.is_ascii_digit()), "{renamed_name}");
    assert_eq!(renamed["ext"], "docx");
    assert_eq!(renamed["size"], 500);

    // 开启覆盖：提交成功并替换同名旧文件
    let s2 = new_upload_session(
        &f,
        json!({
            "parent_id": "-11", "file_name": "架构评审会议纪要.docx",
            "file_size": 500, "md5": "d".repeat(32), "overwrite": true
        }),
    )
    .await;
    let sid2 = s2["session_id"].as_str().unwrap().to_string();
    let (status, _, body) = send(
        &f.app,
        req_post_json(&format!("/api/upload/session/{sid2}/commit"), ""),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let file = body_json(&body);
    assert_eq!(file["name"], "架构评审会议纪要.docx");
    assert_eq!(file["size"], 500);

    let (_, _, list) = send(&f.app, req_get("/api/files")).await;
    let arr = body_json(&list);
    let same: Vec<&Value> = arr
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["name"] == "架构评审会议纪要.docx")
        .collect();
    assert_eq!(same.len(), 1);
    assert_eq!(same[0]["id"], file["id"]);
    assert_eq!(same[0]["size"], 500);
    // 自动改名的文件仍在列表中
    assert!(arr
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["id"] == renamed["id"] && e["name"] == renamed_name));
}

// ---------- 未知路由与静态托管 ----------

#[tokio::test]
async fn unknown_api_and_wrong_method() {
    let f = Fixture::new("mock");

    let (status, _, body) = send(&f.app, req_get("/api/not-exist")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error_code(&body), "NOT_FOUND");

    let (status, _, _) = send(&f.app, req_get("/api/auth/logout")).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn static_assets_and_spa_fallback() {
    let f = Fixture::new("mock");

    // 带扩展名的缺失资源必须 404，不能回退成 index.html
    let (status, _, _) = send(&f.app, req_get("/assets/not-found-xyz.js")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let built = FrontendAssets::get("index.html").is_some();
    for uri in ["/", "/files/123"] {
        let (status, headers, body) = send(&f.app, req_get(uri)).await;
        if built {
            assert_eq!(status, StatusCode::OK, "{uri} 应返回首页");
            assert!(headers[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with("text/html"));
            assert!(!body.is_empty());
        } else {
            // 未执行 frontend build 时无产物可托管
            assert_eq!(status, StatusCode::NOT_FOUND);
        }
    }
}

// ---------- 文件操作接口 ----------

#[tokio::test]
async fn file_operations_mkdir_rename_copy_move_delete() {
    let f = Fixture::new("mock");

    // 新建文件夹
    let req = req_post_json(
        "/api/files/mkdir",
        &json!({"scope": "personal", "parent_id": "-11", "name": "新建文件夹"}).to_string(),
    );
    let (status, _, body) = send(&f.app, req).await;
    assert_eq!(status, StatusCode::OK);
    let folder = body_json(&body);
    let id = folder["id"].as_str().unwrap().to_string();
    assert_eq!(folder["name"], "新建文件夹");
    assert_eq!(folder["is_dir"], true);
    assert_eq!(folder["parent_id"], "-11");

    // 重命名
    let req = req_post_json(
        "/api/files/rename",
        &json!({"scope": "personal", "id": id, "is_dir": true, "name": "改名后"}).to_string(),
    );
    let (status, _, body) = send(&f.app, req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body_json(&body)["name"], "改名后");

    // 复制到「照片」（101）
    let req = req_post_json(
        "/api/files/transfer",
        &json!({
            "scope": "personal", "action": "copy",
            "items": [{"id": id, "name": "改名后", "is_dir": true}],
            "target_id": "101", "target_name": "照片"
        })
        .to_string(),
    );
    let (status, _, body) = send(&f.app, req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body_json(&body)["ok"], true);
    let (_, _, body) = send(&f.app, req_get("/api/files?parent_id=101")).await;
    let children = body_json(&body);
    assert_eq!(children.as_array().unwrap().len(), 4);
    let copy_id = children
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "改名后")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(copy_id, id, "复制应生成新 ID");

    // 移动原文件夹到「视频」（102）
    let req = req_post_json(
        "/api/files/transfer",
        &json!({
            "scope": "personal", "action": "move",
            "items": [{"id": id, "name": "改名后", "is_dir": true}],
            "target_id": "102", "target_name": "视频"
        })
        .to_string(),
    );
    let (status, _, _) = send(&f.app, req).await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, body) = send(&f.app, req_get("/api/files?parent_id=102")).await;
    assert!(body_json(&body)
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["id"] == id));

    // 删除原文件夹与副本
    let req = req_post_json(
        "/api/files/delete",
        &json!({
            "scope": "personal",
            "items": [
                {"id": id, "name": "改名后", "is_dir": true},
                {"id": copy_id, "name": "改名后", "is_dir": true}
            ]
        })
        .to_string(),
    );
    let (status, _, body) = send(&f.app, req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body_json(&body)["ok"], true);
    let (_, _, body) = send(&f.app, req_get("/api/files?parent_id=101")).await;
    assert_eq!(body_json(&body).as_array().unwrap().len(), 3);
    let (_, _, body) = send(&f.app, req_get("/api/files?parent_id=102")).await;
    assert_eq!(body_json(&body).as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn delete_folder_removes_descendants_in_mock() {
    let f = Fixture::new("mock");
    let req = req_post_json(
        "/api/files/delete",
        &json!({
            "scope": "personal",
            "items": [{"id": "101", "name": "照片", "is_dir": true}]
        })
        .to_string(),
    );
    let (status, _, _) = send(&f.app, req).await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, body) = send(&f.app, req_get("/api/files?parent_id=-11")).await;
    let arr = body_json(&body);
    assert_eq!(arr.as_array().unwrap().len(), 7, "照片目录应从根目录消失");
    // 子项一并删除
    let (_, _, body) = send(&f.app, req_get("/api/files?parent_id=101")).await;
    assert_eq!(body_json(&body), json!([]));
}

#[tokio::test]
async fn family_scope_file_operations() {
    let f = Fixture::new("mock");
    let req = req_post_json(
        "/api/files/mkdir",
        &json!({"scope": "family", "parent_id": "", "name": "家庭新目录"}).to_string(),
    );
    let (status, _, body) = send(&f.app, req).await;
    assert_eq!(status, StatusCode::OK);
    let folder = body_json(&body);
    assert_eq!(folder["parent_id"], "");
    let id = folder["id"].as_str().unwrap().to_string();

    let req = req_post_json(
        "/api/files/rename",
        &json!({"scope": "family", "id": id, "is_dir": true, "name": "家庭目录改名"}).to_string(),
    );
    let (status, _, body) = send(&f.app, req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body_json(&body)["name"], "家庭目录改名");

    let req = req_post_json(
        "/api/files/delete",
        &json!({
            "scope": "family",
            "items": [{"id": id, "name": "家庭目录改名", "is_dir": true}]
        })
        .to_string(),
    );
    let (status, _, _) = send(&f.app, req).await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, body) = send(&f.app, req_get("/api/files?scope=family")).await;
    assert_eq!(body_json(&body).as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn file_operation_validation_errors() {
    let f = Fixture::new("mock");

    // 空名称
    let req = req_post_json(
        "/api/files/mkdir",
        &json!({"scope": "personal", "parent_id": "-11", "name": "   "}).to_string(),
    );
    let (status, _, body) = send(&f.app, req).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(&body), "INVALID_INPUT");

    // 名称含路径分隔符
    let req = req_post_json(
        "/api/files/mkdir",
        &json!({"scope": "personal", "parent_id": "-11", "name": "a/b"}).to_string(),
    );
    let (status, _, _) = send(&f.app, req).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 个人云目录 ID 非整数
    let req = req_post_json(
        "/api/files/mkdir",
        &json!({"scope": "personal", "parent_id": "oops", "name": "x"}).to_string(),
    );
    let (status, _, _) = send(&f.app, req).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 删除空列表
    let req = req_post_json(
        "/api/files/delete",
        &json!({"scope": "personal", "items": []}).to_string(),
    );
    let (status, _, _) = send(&f.app, req).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 移动到自身
    let req = req_post_json(
        "/api/files/transfer",
        &json!({
            "scope": "personal", "action": "move",
            "items": [{"id": "101", "name": "照片", "is_dir": true}],
            "target_id": "101", "target_name": "照片"
        })
        .to_string(),
    );
    let (status, _, body) = send(&f.app, req).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body_json(&body)["error"]["message"]
        .as_str()
        .unwrap()
        .contains("自身"));

    // 未登录时操作接口同样 401
    let f2 = Fixture::new("auto");
    let req = req_post_json(
        "/api/files/mkdir",
        &json!({"scope": "personal", "parent_id": "-11", "name": "x"}).to_string(),
    );
    let (status, _, body) = send(&f2.app, req).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error_code(&body), "AUTH_REQUIRED");
}
