//! Emby 兼容音乐服务器的集成测试：mock 驱动 + build_app + oneshot，走完整 HTTP 链路
use super::*;
use crate::config::AppConfig;
use crate::driver::cloud189::Cloud189Driver;
use crate::driver::mock::MockDriver;
use crate::session::SessionStore;
use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};

use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tower::ServiceExt;

struct MusicFixture {
    app: Router,
    state: AppState,
    dir: PathBuf,
}

impl MusicFixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("tianyi-music-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = Arc::new(RwLock::new(SessionStore::new(
            dir.join("session.json").to_str().unwrap(),
        )));
        let c189 = Arc::new(Cloud189Driver::new(store.clone()));
        let state = AppState {
            cfg: Arc::new(AppConfig {
                driver: "mock".into(),
                ..AppConfig::default()
            }),
            store,
            mock: Arc::new(MockDriver::new()),
            c189: c189.clone(),
            auth: c189,
            uploads: Arc::new(UploadRegistry::new()),
            music: Arc::new(crate::music::MusicServer::new(
                dir.join("music-server.json").to_str().unwrap(),
            )),
        };
        Self {
            app: build_app(state.clone()),
            state,
            dir,
        }
    }

    /// 同步等待扫描完成（避免依赖后台任务的时序）
    async fn scan_and_wait(&self) {
        self.state.music.run_scan(self.state.active()).await;
    }
}

impl Drop for MusicFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn send(app: &Router, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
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

fn req_json(method: Method, uri: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap()
}

fn body_json(body: &[u8]) -> Value {
    serde_json::from_slice(body)
        .unwrap_or_else(|e| panic!("响应不是 JSON: {e}; body={}", String::from_utf8_lossy(body)))
}

/// 启用音乐服务器并把库根设为 mock 的「音乐」目录（个人云 104）
async fn enable_library(f: &MusicFixture) {
    let (status, _, _) = send(
        &f.app,
        req_json(
            Method::PUT,
            "/api/music/settings",
            &json!({
                "enabled": true,
                "username": "emby",
                "password": "pw123",
                "scope": "personal",
                "folder_id": "104",
                "folder_name": "音乐",
            })
            .to_string(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    f.scan_and_wait().await;
}

// ---------- 认证 ----------

#[tokio::test]
async fn authenticate_by_name_flow() {
    let f = MusicFixture::new();

    // 未启用：401
    let (status, _, body) = send(
        &f.app,
        req_json(
            Method::POST,
            "/emby/Users/AuthenticateByName",
            &json!({"Username": "emby", "Pw": "pw123"}).to_string(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body:?}");

    enable_library(&f).await;

    // 错误密码：401
    let (status, _, _) = send(
        &f.app,
        req_json(
            Method::POST,
            "/emby/Users/AuthenticateByName",
            &json!({"Username": "emby", "Pw": "wrong"}).to_string(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // 正确密码：200 + AccessToken
    let (status, _, body) = send(
        &f.app,
        req_json(
            Method::POST,
            "/emby/Users/AuthenticateByName",
            &json!({"Username": "emby", "Pw": "pw123"}).to_string(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&body);
    assert_eq!(v["User"]["Name"], "emby");
    assert_eq!(v["ServerId"], "tianyi-music");
    let token = v["AccessToken"].as_str().unwrap().to_string();
    assert_eq!(token.len(), 32);

    // 拿 token 访问 Items：200
    let (status, _, _) = send(
        &f.app,
        req_get(&format!(
            "/emby/Users/emby-user/Items?IncludeItemTypes=Audio&api_key={token}"
        )),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // 无 token：401
    let (status, _, body) = send(
        &f.app,
        req_get("/emby/Users/x/Items?IncludeItemTypes=Audio"),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body:?}");
}

// ---------- 扫描与条目 ----------

#[tokio::test]
async fn scan_mock_music_folder_and_list_audio() {
    let f = MusicFixture::new();
    enable_library(&f).await;

    // 状态与计数
    let (status, _, body) = send(&f.app, req_get("/api/music/status")).await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&body);
    assert_eq!(v["status"], "ready");
    assert_eq!(v["counts"]["tracks"], 2);
    assert_eq!(v["counts"]["artists"], 1);
    assert_eq!(v["counts"]["albums"], 1);

    // 设置接口包含库信息
    let (status, _, body) = send(&f.app, req_get("/api/music/settings")).await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&body);
    assert_eq!(v["enabled"], true);
    assert_eq!(v["has_password"], true);
    assert_eq!(v["folder_name"], "音乐");
    assert_eq!(v["listen_host"], "127.0.0.1");

    // Audio 条目：平铺文件 → 「未知歌手」「未知专辑」，标题去扩展名
    let (status, _, _body) = send(
        &f.app,
        req_get("/emby/Users/emby-user/Items?IncludeItemTypes=Audio&api_key=test-no-token"),
    )
    .await;
    // 未带有效 token：401（此处先校验鉴权）
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let token = login(&f).await;
    let (status, _, body) = send(
        &f.app,
        req_get(&format!(
            "/emby/Users/emby-user/Items?IncludeItemTypes=Audio&api_key={token}"
        )),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&body);
    assert_eq!(v["TotalRecordCount"], 2);
    let items = v["Items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    let mut names: Vec<&str> = items.iter().map(|i| i["Name"].as_str().unwrap()).collect();
    names.sort_unstable();
    assert_eq!(names, vec!["flac_demo_24bit", "podcast_ep12"]);
    assert!(items.iter().all(|i| i["Type"] == "Audio"));
    assert!(items.iter().all(|i| i["Album"] == "未知专辑"));
    assert!(items.iter().all(|i| i["Artist"] == "未知歌手"));
    assert_eq!(items[0]["MediaType"], "Audio");

    // 未指定 IncludeItemTypes：混合返回 歌手 → 专辑 → 曲目
    let (status, _, body) = send(
        &f.app,
        req_get(&format!("/emby/Users/emby-user/Items?api_key={token}")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&body);
    assert_eq!(v["TotalRecordCount"], 4);
    let types: Vec<&str> = v["Items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["Type"].as_str().unwrap())
        .collect();
    assert_eq!(types, vec!["MusicArtist", "MusicAlbum", "Audio", "Audio"]);
}

async fn login(f: &MusicFixture) -> String {
    let (_, _, body) = send(
        &f.app,
        req_json(
            Method::POST,
            "/emby/Users/AuthenticateByName",
            &json!({"Username": "emby", "Pw": "pw123"}).to_string(),
        ),
    )
    .await;
    body_json(&body)["AccessToken"]
        .as_str()
        .unwrap()
        .to_string()
}

// ---------- 音频流与下载 ----------

#[tokio::test]
async fn audio_universal_and_download_redirect_302() {
    let f = MusicFixture::new();
    enable_library(&f).await;
    let token = login(&f).await;

    let (_status, _, body) = send(
        &f.app,
        req_get(&format!(
            "/emby/Users/emby-user/Items?IncludeItemTypes=Audio&api_key={token}"
        )),
    )
    .await;
    let items = body_json(&body)["Items"].as_array().unwrap().to_vec();
    let track_id = items[0]["Id"].as_str().unwrap().to_string();

    // universal：302 + Location 以 http 开头
    let (status, headers, _) = send(
        &f.app,
        req_get(&format!("/emby/Audio/{track_id}/universal?api_key={token}")),
    )
    .await;
    assert_eq!(status, StatusCode::FOUND);
    let location = headers[header::LOCATION].to_str().unwrap();
    assert!(location.starts_with("http"), "{location}");

    // stream / original：同样 302
    for path in ["/stream", "/original"] {
        let (status, headers, _) = send(
            &f.app,
            req_get(&format!("/emby/Audio/{track_id}{path}?api_key={token}")),
        )
        .await;
        assert_eq!(status, StatusCode::FOUND, "{path}");
        assert!(headers[header::LOCATION]
            .to_str()
            .unwrap()
            .starts_with("http"));
    }

    // Items/{id}/Download 与 /File：302
    for path in ["/Download", "/File"] {
        let (status, headers, _) = send(
            &f.app,
            req_get(&format!("/emby/Items/{track_id}{path}?api_key={token}")),
        )
        .await;
        assert_eq!(status, StatusCode::FOUND, "{path}");
        assert!(headers[header::LOCATION]
            .to_str()
            .unwrap()
            .starts_with("http"));
    }

    // 不存在的曲目：404；未鉴权：401
    let (status, _, _) = send(
        &f.app,
        req_get(&format!("/emby/Audio/nope/universal?api_key={token}")),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = send(
        &f.app,
        req_get(&format!("/emby/Audio/{track_id}/universal")),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

// ---------- Views / 详情 / PlaybackInfo / 封面 ----------

#[tokio::test]
async fn views_detail_playbackinfo_and_image() {
    let f = MusicFixture::new();
    enable_library(&f).await;
    let token = login(&f).await;

    // Views：1 个「音乐」集合
    let (status, _, body) = send(
        &f.app,
        req_get(&format!("/emby/Users/emby-user/Views?api_key={token}")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let v = body_json(&body);
    assert_eq!(v["TotalRecordCount"], 1);
    let view = &v["Items"][0];
    assert_eq!(view["Id"], "musiclib");
    assert_eq!(view["Name"], "音乐");
    assert_eq!(view["CollectionType"], "music");
    assert_eq!(view["ChildCount"], 2);

    // System/Info/Public 与 Ping 免鉴权
    let (status, _, body) = send(&f.app, req_get("/emby/System/Info/Public")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body_json(&body)["Id"], "tianyi-music");
    let (status, _, body) = send(&f.app, req_get("/emby/System/Ping")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(String::from_utf8_lossy(&body).trim(), "Emby Server");

    // 单条目详情：专辑；未知的 id 404
    let (_, _, body) = send(
        &f.app,
        req_get(&format!(
            "/emby/Users/emby-user/Items?IncludeItemTypes=MusicAlbum&api_key={token}"
        )),
    )
    .await;
    let album_id = body_json(&body)["Items"][0]["Id"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, _, body) = send(
        &f.app,
        req_get(&format!("/emby/Items/{album_id}?api_key={token}")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body_json(&body)["Type"], "MusicAlbum");
    let (status, _, _) = send(
        &f.app,
        req_get(&format!("/emby/Items/does-not-exist?api_key={token}")),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // PlaybackInfo：曲目返回 DirectPlay 直链支持
    let (status, _, body) = send(
        &f.app,
        req_json(
            Method::POST,
            &format!("/emby/Items/{album_id}/PlaybackInfo?api_key={token}"),
            "{}",
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body_json(&body)["MediaSources"].as_array().unwrap().len(),
        0
    );

    // 封面：200 + image/png
    let (status, headers, body) = send(
        &f.app,
        req_get(&format!("/emby/Items/{album_id}/Images/Primary")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .starts_with("image/png"));
    assert!(body.starts_with(&[0x89, b'P', b'N', b'G']));
}

// ---------- 未匹配的 /emby 路径不回退 SPA ----------

#[tokio::test]
async fn unknown_emby_path_returns_json_404() {
    let f = MusicFixture::new();
    let (status, _, body) = send(&f.app, req_get("/emby/Some/Unknown/Path")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body_json(&body)["error"]["code"].is_string());
}

// ---------- 重扫的幂等与未启用拦截 ----------

#[tokio::test]
async fn rescan_requires_enabled() {
    let f = MusicFixture::new();
    let (status, _, body) = send(&f.app, req_json(Method::POST, "/api/music/rescan", "{}")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body_json(&body)["error"]["message"]
        .as_str()
        .unwrap()
        .contains("未启用"));

    enable_library(&f).await;
    let (status, _, body) = send(&f.app, req_json(Method::POST, "/api/music/rescan", "{}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body_json(&body)["ok"], true);
}

#[tokio::test]
async fn settings_keep_password_when_blank_and_reject_empty_username() {
    let f = MusicFixture::new();
    enable_library(&f).await;

    // 留空密码：保持旧密码不变（AuthenticateByName 仍用旧密码成功）
    let (status, _, body) = send(
        &f.app,
        req_json(
            Method::PUT,
            "/api/music/settings",
            &json!({
                "enabled": true,
                "username": "emby",
                "password": "",
                "scope": "personal",
                "folder_id": "104",
            })
            .to_string(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body_json(&body)["has_password"], true);

    let (_, _, body) = send(
        &f.app,
        req_json(
            Method::POST,
            "/emby/Users/AuthenticateByName",
            &json!({"Username": "emby", "Pw": "pw123"}).to_string(),
        ),
    )
    .await;
    assert_eq!(body_json(&body)["User"]["Name"], "emby");
    // 空用户名：400
    let (status, _, _) = send(
        &f.app,
        req_json(
            Method::PUT,
            "/api/music/settings",
            &json!({"enabled": true, "username": " ", "scope": "personal", "folder_id": "104"})
                .to_string(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
