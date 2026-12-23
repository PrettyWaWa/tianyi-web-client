//! 仿 Emby API 的音乐服务器：把天翼云盘里的音频目录暴露给 Emby 音乐客户端。
//!
//! - 设置与媒体库索引落盘到 `data/music-server.json`（0600）
//! - 扫描：递归列出库根目录，按「歌手/专辑/曲名」目录结构推断元数据
//! - 音频流：`/emby/Audio/{id}/universal` 等接口 302 重定向到云盘直链
//! - 管理接口：`/api/music/settings|rescan|status`

use crate::driver::{DriverError, FileDriver, FileScope};
use crate::error::ApiError;
use crate::{session, AppState};
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};
use tracing::{error, info, warn};
use uuid::Uuid;

/// 扫描防护：目录递归最大深度（相对库根的目录层级）
const MAX_SCAN_DEPTH: usize = 6;
/// 扫描防护：最多收集的音频文件数
const MAX_SCAN_FILES: usize = 10_000;

/// 视为音频文件的扩展名（小写比较）
const AUDIO_EXTS: [&str; 12] = [
    "mp3", "flac", "m4a", "aac", "wav", "ogg", "opus", "wma", "ape", "dsf", "aiff", "alac",
];

/// Emby 兼容层的固定服务 ID / 用户 ID
const SERVER_ID: &str = "tianyi-music";
const USER_ID: &str = "emby-user";
/// 音乐库视图 ID（客户端以 ParentId=musiclib 请求全部集合）
const LIBRARY_VIEW_ID: &str = "musiclib";

/// 1x1 占位封面 PNG（Content-Type image/png），条目均返回此图
const PLACEHOLDER_PNG_B64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";

// ---------- 设置持久化 ----------

/// 音乐服务器设置（0600 落盘；password 为明文本地存储）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MusicSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_username")]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub scope: FileScope,
    #[serde(default)]
    pub folder_id: String,
    #[serde(default)]
    pub folder_name: String,
}

fn default_username() -> String {
    "emby".into()
}

impl Default for MusicSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            username: default_username(),
            password: String::new(),
            scope: FileScope::Personal,
            folder_id: String::new(),
            folder_name: String::new(),
        }
    }
}

impl MusicSettings {
    /// 库根目录 ID：空串表示对应域的根目录
    fn root_id(&self) -> String {
        let trimmed = self.folder_id.trim();
        if trimmed.is_empty() {
            match self.scope {
                FileScope::Personal => "-11".to_string(),
                FileScope::Family => String::new(),
            }
        } else {
            trimmed.to_string()
        }
    }

    /// 展示用目录名：根目录补「个人云根目录 / 家庭云根目录」，非根目录缺省回退到目录 ID
    fn display_folder_name(&self) -> String {
        let name = self.folder_name.trim();
        if !name.is_empty() {
            return name.to_string();
        }
        if self.folder_id.trim().is_empty() {
            match self.scope {
                FileScope::Personal => "个人云根目录".into(),
                FileScope::Family => "家庭云根目录".into(),
            }
        } else {
            self.folder_id.trim().to_string()
        }
    }
}

// ---------- 媒体库数据模型 ----------

#[derive(Debug, Clone)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub track_number: u32,
    pub album_id: String,
    pub album: String,
    pub artist_id: String,
    pub artist: String,
    pub file_id: String,
    pub scope: FileScope,
    pub size: i64,
    pub ext: String,
    /// 相对库根的路径（含文件名），用于稳定 ID 与排查（落盘索引展示用）
    #[allow(dead_code)]
    pub rel_path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Album {
    pub id: String,
    pub name: String,
    pub artist_id: String,
    pub artist: String,
    pub track_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub album_count: usize,
    pub track_count: usize,
}

#[derive(Debug, Clone, Default)]
struct LibraryState {
    /// idle / scanning / ready / error
    status: String,
    error: Option<String>,
    scanned_at: Option<String>,
    tracks: Vec<Track>,
    albums: Vec<Album>,
    artists: Vec<Artist>,
}

#[derive(Serialize)]
pub struct Counts {
    pub artists: usize,
    pub albums: usize,
    pub tracks: usize,
}

impl LibraryState {
    fn counts(&self) -> Counts {
        Counts {
            artists: self.artists.len(),
            albums: self.albums.len(),
            tracks: self.tracks.len(),
        }
    }
}

// ---------- MusicServer ----------

pub struct MusicServer {
    path: String,
    settings: RwLock<MusicSettings>,
    state: RwLock<LibraryState>,
    /// 内存 Emby token 集合（重启后客户端会自动重新 AuthenticateByName）
    tokens: RwLock<HashSet<String>>,
}

impl MusicServer {
    /// 从磁盘加载设置（损坏/缺失时回退默认值，下次保存时覆盖）
    pub fn new(path: &str) -> Self {
        let settings = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self {
            path: path.into(),
            settings: RwLock::new(settings),
            state: RwLock::new(LibraryState::default()),
            tokens: RwLock::new(HashSet::new()),
        }
    }

    pub fn settings(&self) -> MusicSettings {
        self.settings.read().unwrap().clone()
    }

    /// 保存设置（0600 落盘）
    pub fn save_settings(&self, s: MusicSettings) -> Result<(), String> {
        let body = serde_json::to_string_pretty(&s).map_err(|e| e.to_string())?;
        session::write_private(&self.path, &body)
            .map_err(|e| format!("写入 {} 失败：{e}", self.path))?;
        *self.settings.write().unwrap() = s;
        Ok(())
    }

    pub fn status_snapshot(&self) -> (String, Option<String>, Option<String>, Counts) {
        let st = self.state.read().unwrap();
        (
            st.status.clone(),
            st.error.clone(),
            st.scanned_at.clone(),
            st.counts(),
        )
    }

    /// 触发后台扫描：已在 scanning 时幂等返回 false
    pub fn scan(self: &Arc<Self>, driver: Arc<dyn FileDriver>) -> bool {
        {
            let st = self.state.read().unwrap();
            if st.status == "scanning" {
                return false;
            }
        }
        self.mark_scanning();
        let this = self.clone();
        tokio::spawn(async move {
            this.run_scan(driver).await;
        });
        true
    }

    fn mark_scanning(&self) {
        let mut st = self.state.write().unwrap();
        st.status = "scanning".into();
        st.error = None;
    }

    /// 同步执行一次扫描（管理接口的后台任务与测试共用）
    pub(crate) async fn run_scan(&self, driver: Arc<dyn FileDriver>) {
        let settings = self.settings();
        let scope = settings.scope;
        let root = settings.root_id();
        self.mark_scanning();
        info!(%scope, root = %root, "音乐库扫描开始");
        match Self::walk_library(&driver, scope, &root).await {
            Ok((tracks, albums, artists)) => {
                let counts = (artists.len(), albums.len(), tracks.len());
                let mut st = self.state.write().unwrap();
                st.status = "ready".into();
                st.error = None;
                st.scanned_at = Some(now_local());
                st.tracks = tracks;
                st.albums = albums;
                st.artists = artists;
                info!(
                    artists = counts.0,
                    albums = counts.1,
                    tracks = counts.2,
                    "音乐库扫描完成"
                );
            }
            Err(msg) => {
                let mut st = self.state.write().unwrap();
                st.status = "error".into();
                st.error = Some(msg.clone());
                error!(message = %msg, "音乐库扫描失败");
            }
        }
    }

    /// 递归遍历库根目录，产出曲目/专辑/歌手索引
    async fn walk_library(
        driver: &Arc<dyn FileDriver>,
        scope: FileScope,
        root: &str,
    ) -> Result<(Vec<Track>, Vec<Album>, Vec<Artist>), String> {
        struct WalkDir {
            id: String,
            comps: Vec<String>,
            depth: usize,
        }

        let mut tracks: Vec<Track> = Vec::new();
        let mut albums: HashMap<String, Album> = HashMap::new();
        let mut artists: HashMap<String, Artist> = HashMap::new();
        let mut dirs = vec![WalkDir {
            id: root.to_string(),
            comps: Vec::new(),
            depth: 0,
        }];

        while let Some(d) = dirs.pop() {
            let entries = match driver.list(scope, &d.id).await {
                Ok(entries) => entries,
                // 登录态问题必须整体失败，让用户重新登录后重扫
                Err(e @ (DriverError::AuthRequired | DriverError::SessionExpired(_))) => {
                    return Err(format!("扫描音乐库失败：{e}"))
                }
                Err(e) => {
                    warn!(dir_id = %d.id, error = %e, "扫描音乐库：跳过无法列出的目录");
                    continue;
                }
            };
            for e in entries {
                if e.is_dir {
                    if d.depth < MAX_SCAN_DEPTH {
                        let mut comps = d.comps.clone();
                        comps.push(e.name);
                        dirs.push(WalkDir {
                            id: e.id,
                            comps,
                            depth: d.depth + 1,
                        });
                    }
                    continue;
                }
                let ext = e.ext.to_lowercase();
                if !AUDIO_EXTS.contains(&ext.as_str()) {
                    continue;
                }
                if tracks.len() >= MAX_SCAN_FILES {
                    warn!(
                        limit = MAX_SCAN_FILES,
                        "音乐库文件数已达上限，其余文件被忽略"
                    );
                    return Ok(finish_library(tracks, albums, artists));
                }
                let mut comps = d.comps.clone();
                comps.push(e.name.clone());
                let n = comps.len();
                let rel_path = comps.join("/");
                let artist_name = if n >= 2 {
                    comps[0].clone()
                } else {
                    "未知歌手".to_string()
                };
                let album_name = if n >= 3 {
                    comps[1].clone()
                } else {
                    "未知专辑".to_string()
                };
                // 专辑稳定 ID：n>=3 用「歌手目录/专辑目录」，否则用其父目录路径
                //（保证不同歌手下的「未知专辑」不互相合并）
                let album_key = if n >= 3 {
                    format!("{}/{}", comps[0], comps[1])
                } else {
                    comps[..n - 1].join("/")
                };
                let artist_id = stable_id("a", &artist_name);
                let album_id = stable_id("al", &album_key);
                let (title, track_number) = split_track_number(
                    e.name
                        .rsplit_once('.')
                        .map(|(stem, _)| stem.to_string())
                        .unwrap_or_else(|| e.name.clone()),
                );
                artists
                    .entry(artist_name.clone())
                    .and_modify(|a| a.track_count += 1)
                    .or_insert(Artist {
                        id: artist_id.clone(),
                        name: artist_name.clone(),
                        album_count: 0,
                        track_count: 1,
                    });
                albums
                    .entry(album_key.clone())
                    .and_modify(|a| a.track_count += 1)
                    .or_insert_with(|| Album {
                        id: album_id.clone(),
                        name: album_name.clone(),
                        artist_id: artist_id.clone(),
                        artist: artist_name.clone(),
                        track_count: 1,
                    });
                tracks.push(Track {
                    id: stable_id("t", &rel_path),
                    title,
                    track_number,
                    album_id,
                    album: album_name,
                    artist_id,
                    artist: artist_name,
                    file_id: e.id,
                    scope,
                    size: e.size,
                    ext,
                    rel_path,
                });
            }
        }
        Ok(finish_library(tracks, albums, artists))
    }
}

/// 归并统计专辑/歌手数量并按名称排序（曲目按 track_number 再 title）
fn finish_library(
    mut tracks: Vec<Track>,
    albums: HashMap<String, Album>,
    artists: HashMap<String, Artist>,
) -> (Vec<Track>, Vec<Album>, Vec<Artist>) {
    tracks.sort_by(|a, b| {
        a.track_number
            .cmp(&b.track_number)
            .then(a.title.cmp(&b.title))
    });
    let mut album_list: Vec<Album> = albums.into_values().collect();
    album_list.sort_by(|a, b| a.name.cmp(&b.name));
    let mut artist_list: Vec<Artist> = artists.into_values().collect();
    for album in &album_list {
        if let Some(a) = artist_list.iter_mut().find(|x| x.id == album.artist_id) {
            a.album_count += 1;
        }
    }
    artist_list.sort_by(|a, b| a.name.cmp(&b.name));
    (tracks, album_list, artist_list)
}

/// FNV-1a 64 位哈希（不引入额外依赖），返回 16 位 hex 的稳定 ID
fn fnv1a64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn stable_id(prefix: &str, key: &str) -> String {
    format!("{prefix}{:016x}", fnv1a64(key))
}

/// 剥离文件名开头的曲目号（`^\d+[\s._-]+`），返回 (标题, 曲目号)
fn split_track_number(stem: String) -> (String, u32) {
    let bytes = stem.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 {
        return (stem, 0);
    }
    let mut j = i;
    if j < bytes.len() && matches!(bytes[j], b' ' | b'.' | b'_' | b'-') {
        while j < bytes.len() && matches!(bytes[j], b' ' | b'.' | b'_' | b'-') {
            j += 1;
        }
        // 纯数字标题（如 "1989"）不是曲目号前缀，保留原样
        if j < bytes.len() {
            let number: u32 = stem[..i].parse().unwrap_or(0);
            return (stem[j..].to_string(), number);
        }
    }
    (stem, 0)
}

fn now_local() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

// ---------- Emby 鉴权 ----------

/// 从请求头 / 查询参数中提取 Emby token（优先级：请求头 → Authorization → 查询参数）
fn extract_token(headers: &HeaderMap, query: &HashMap<String, String>) -> Option<String> {
    for key in ["x-emby-token", "x-mediabrowser-token"] {
        if let Some(v) = headers.get(key).and_then(|v| v.to_str().ok()) {
            let v = v.trim();
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    // MediaBrowser 风格：Authorization: MediaBrowser Client="...", Token="xxx"
    if let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(pos) = auth.find("Token=") {
            let mut rest = auth[pos + "Token=".len()..].trim().to_string();
            if let Some(comma) = rest.find(',') {
                rest.truncate(comma);
            }
            let rest = rest.trim().trim_matches('"').trim();
            if !rest.is_empty() {
                return Some(rest.to_string());
            }
        }
    }
    for key in ["api_key", "X-Emby-Token"] {
        if let Some(v) = query.get(key) {
            let v = v.trim();
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// Emby 接口统一鉴权：失败时返回 401 响应
fn require_token(
    st: &MusicServer,
    headers: &HeaderMap,
    query: &HashMap<String, String>,
) -> Result<(), Response> {
    let ok = extract_token(headers, query)
        .map(|t| st.tokens.read().unwrap().contains(&t))
        .unwrap_or(false);
    if ok {
        Ok(())
    } else {
        Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "Emby 鉴权失败：缺少或无效的访问令牌",
        )
        .into_response())
    }
}

// ---------- Emby 兼容接口 ----------

pub(crate) async fn system_info_public() -> Json<Value> {
    Json(json!({
        "Id": SERVER_ID,
        "ServerName": "天翼云盘音乐",
        "Version": "1.0.0",
        "ProductName": "Tianyi Music Server",
        "OperatingSystem": std::env::consts::OS,
        "HasUpdateAvailable": false,
    }))
}

pub(crate) async fn system_ping() -> &'static str {
    "Emby Server"
}

#[derive(Deserialize, Default)]
pub(crate) struct AuthByNameReq {
    #[serde(default, alias = "username", alias = "Username")]
    username: String,
    #[serde(default, alias = "password", alias = "Pw")]
    pw: String,
}

pub(crate) async fn authenticate_by_name(
    State(st): State<AppState>,
    payload: Result<Json<AuthByNameReq>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, ApiError> {
    let Json(body) = payload
        .map_err(|e| ApiError::invalid_input(format!("请求体格式错误：{}", e.body_text())))?;
    let settings = st.music.settings();
    if !settings.enabled {
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "音乐服务器未启用",
        ));
    }
    if body.username != settings.username || body.pw != settings.password {
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "用户名或密码错误",
        ));
    }
    let token = Uuid::new_v4().simple().to_string();
    st.music.tokens.write().unwrap().insert(token.clone());
    info!(username = %settings.username, "Emby 客户端登录成功");
    Ok(Json(json!({
        "User": {
            "Id": USER_ID,
            "Name": settings.username,
            "PrimaryImageTag": "",
        },
        "AccessToken": token,
        "ServerId": SERVER_ID,
    })))
}

fn artist_json(a: &Artist) -> Value {
    json!({
        "Id": a.id,
        "Name": a.name,
        "ServerId": SERVER_ID,
        "Type": "MusicArtist",
        "ChildCount": a.album_count,
        "ImageTags": { "Primary": "" },
    })
}

fn album_json(al: &Album) -> Value {
    json!({
        "Id": al.id,
        "Name": al.name,
        "ServerId": SERVER_ID,
        "Type": "MusicAlbum",
        "AlbumArtist": al.artist,
        "Artists": [al.artist],
        "ParentId": al.artist_id,
        "ChildCount": al.track_count,
        "ImageTags": { "Primary": "" },
    })
}

fn track_json(t: &Track) -> Value {
    json!({
        "Id": t.id,
        "Name": t.title,
        "ServerId": SERVER_ID,
        "Type": "Audio",
        "Album": t.album,
        "AlbumArtist": t.artist,
        "Artists": [t.artist],
        "Artist": t.artist,
        "ParentId": t.album_id,
        "TrackNumber": t.track_number,
        "Container": t.ext,
        "Size": t.size,
        "MediaType": "Audio",
        "ImageTags": { "Primary": "" },
    })
}

/// 条目统一视图：供过滤 / 排序 / 序列化复用
#[derive(Clone, Copy)]
enum Entry<'a> {
    Artist(&'a Artist),
    Album(&'a Album),
    Track(&'a Track),
}

impl<'a> Entry<'a> {
    fn id(&self) -> &str {
        match self {
            Entry::Artist(a) => &a.id,
            Entry::Album(al) => &al.id,
            Entry::Track(t) => &t.id,
        }
    }

    fn name(&self) -> &str {
        match self {
            Entry::Artist(a) => &a.name,
            Entry::Album(al) => &al.name,
            Entry::Track(t) => &t.title,
        }
    }

    fn album(&self) -> &str {
        match self {
            Entry::Track(t) => &t.album,
            _ => "",
        }
    }

    fn artist(&self) -> &str {
        match self {
            Entry::Artist(a) => &a.name,
            Entry::Album(al) => &al.artist,
            Entry::Track(t) => &t.artist,
        }
    }

    fn to_json(self) -> Value {
        match self {
            Entry::Artist(a) => artist_json(a),
            Entry::Album(al) => album_json(al),
            Entry::Track(t) => track_json(t),
        }
    }
}

/// 解析 IncludeItemTypes（逗号分隔），未指定时为空
fn parse_include_types(q: &HashMap<String, String>) -> Vec<String> {
    q.get("IncludeItemTypes")
        .map(|s| {
            s.split(',')
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn types_contain(types: &[String], want: &str) -> bool {
    types.iter().any(|t| t.eq_ignore_ascii_case(want))
}

/// 查询参数通用的过滤 + 排序 + 分页，返回 (页内条目, 总数, startIndex)
fn apply_query(
    mut entries: Vec<Entry<'_>>,
    q: &HashMap<String, String>,
) -> (Vec<Value>, usize, usize) {
    // Ids 精确过滤
    if let Some(ids) = q.get("Ids").map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let wanted: HashSet<&str> = ids.split(',').map(|s| s.trim()).collect();
        entries.retain(|e| wanted.contains(e.id()));
    }
    // SearchTerm：对 name / album / artist 不区分大小写做子串匹配
    if let Some(term) = q
        .get("SearchTerm")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        let term = term.to_lowercase();
        entries.retain(|e| {
            e.name().to_lowercase().contains(&term)
                || e.album().to_lowercase().contains(&term)
                || e.artist().to_lowercase().contains(&term)
        });
    }
    let total = entries.len();
    // 排序：SortName/Name → 名称；Album → 专辑名；其余（如 DateCreated）保持索引序
    let sort_by = q
        .get("SortBy")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    match sort_by.as_str() {
        "Name" | "SortName" => entries.sort_by(|a, b| a.name().cmp(b.name())),
        "Album" | "AlbumArtist" => entries.sort_by(|a, b| a.album().cmp(b.album())),
        _ => {}
    }
    if q.get("SortOrder")
        .map(|s| s.eq_ignore_ascii_case("descending"))
        .unwrap_or(false)
    {
        entries.reverse();
    }
    // 分页
    let start = q
        .get("StartIndex")
        .and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(0);
    let limit = q
        .get("Limit")
        .and_then(|s| s.trim().parse::<usize>().ok())
        .filter(|l| *l > 0);
    let page: Vec<Value> = entries
        .into_iter()
        .skip(start)
        .take(limit.unwrap_or(usize::MAX))
        .map(|e| e.to_json())
        .collect();
    (page, total, start)
}

/// 按查询条件选取条目（Users/{uid}/Items、/emby/Artists 等共用）
fn select_entries<'a>(
    lib: &'a LibraryState,
    q: &HashMap<String, String>,
    forced_types: Option<&[String]>,
) -> Vec<Entry<'a>> {
    let types: Vec<String> = forced_types
        .map(|t| t.to_vec())
        .unwrap_or_else(|| parse_include_types(q));
    let parent = q
        .get("ParentId")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let mut entries: Vec<Entry<'a>> = Vec::new();
    if parent.is_empty() || parent == LIBRARY_VIEW_ID {
        // 库根：按集合类型选取；未指定类型时按 歌手 → 专辑 → 曲目 混合返回
        if types.is_empty() {
            entries.extend(lib.artists.iter().map(Entry::Artist));
            entries.extend(lib.albums.iter().map(Entry::Album));
            entries.extend(lib.tracks.iter().map(Entry::Track));
        } else {
            if types_contain(&types, "MusicArtist") {
                entries.extend(lib.artists.iter().map(Entry::Artist));
            }
            if types_contain(&types, "MusicAlbum") {
                entries.extend(lib.albums.iter().map(Entry::Album));
            }
            if types_contain(&types, "Audio") {
                entries.extend(lib.tracks.iter().map(Entry::Track));
            }
        }
    } else if let Some(artist) = lib.artists.iter().find(|a| a.id == parent) {
        if types_contain(&types, "Audio") {
            entries.extend(
                lib.tracks
                    .iter()
                    .filter(|t| t.artist_id == artist.id)
                    .map(Entry::Track),
            );
        } else if types.is_empty() || types_contain(&types, "MusicAlbum") {
            entries.extend(
                lib.albums
                    .iter()
                    .filter(|al| al.artist_id == artist.id)
                    .map(Entry::Album),
            );
        }
    } else if let Some(album) = lib.albums.iter().find(|al| al.id == parent) {
        if !types_contain(&types, "MusicArtist") {
            entries.extend(
                lib.tracks
                    .iter()
                    .filter(|t| t.album_id == album.id)
                    .map(Entry::Track),
            );
        }
    }
    entries
}

/// 构造 Emby 分页响应
fn items_response(entries: Vec<Entry<'_>>, q: &HashMap<String, String>) -> Json<Value> {
    let (items, total, start) = apply_query(entries, q);
    Json(json!({
        "Items": items,
        "TotalRecordCount": total,
        "StartIndex": start,
    }))
}

/// Users/{uid}/Items 与 /emby/Artists、/emby/AlbumArtists 共用处理
async fn emby_items(
    st: &AppState,
    headers: &HeaderMap,
    query: &HashMap<String, String>,
    forced_types: Option<&[String]>,
) -> Result<Json<Value>, Response> {
    require_token(&st.music, headers, query)?;
    let lib = st.music.state.read().unwrap().clone();
    let entries = select_entries(&lib, query, forced_types);
    Ok(items_response(entries, query))
}

pub(crate) async fn user_items(
    State(st): State<AppState>,
    Path(_user_id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Json<Value>, Response> {
    emby_items(&st, &headers, &q, None).await
}

pub(crate) async fn user_views(
    State(st): State<AppState>,
    Path(_user_id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Json<Value>, Response> {
    require_token(&st.music, &headers, &q)?;
    let counts = st.music.state.read().unwrap().counts();
    Ok(Json(json!({
        "Items": [{
            "Id": LIBRARY_VIEW_ID,
            "Name": "音乐",
            "ServerId": SERVER_ID,
            "Type": "CollectionFolder",
            "CollectionType": "music",
            "ChildCount": counts.tracks,
            "ImageTags": { "Primary": "" },
        }],
        "TotalRecordCount": 1,
        "StartIndex": 0,
    })))
}

pub(crate) async fn emby_artists(
    State(st): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Json<Value>, Response> {
    emby_items(&st, &headers, &q, Some(&["MusicArtist".to_string()])).await
}

pub(crate) async fn emby_album_artists(
    State(st): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Json<Value>, Response> {
    emby_items(&st, &headers, &q, Some(&["MusicArtist".to_string()])).await
}

pub(crate) async fn emby_music_genres(
    State(st): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Json<Value>, Response> {
    require_token(&st.music, &headers, &q)?;
    Ok(Json(json!({
        "Items": [],
        "TotalRecordCount": 0,
        "StartIndex": 0,
    })))
}

pub(crate) async fn item_detail(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Json<Value>, Response> {
    require_token(&st.music, &headers, &q)?;
    let lib = st.music.state.read().unwrap();
    let entry = lib
        .artists
        .iter()
        .find(|a| a.id == id)
        .map(Entry::Artist)
        .or_else(|| lib.albums.iter().find(|a| a.id == id).map(Entry::Album))
        .or_else(|| lib.tracks.iter().find(|t| t.id == id).map(Entry::Track));
    match entry {
        Some(e) => Ok(Json(e.to_json())),
        None => Err(ApiError::not_found().into_response()),
    }
}

pub(crate) async fn playback_info(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
    _body: axum::body::Bytes,
) -> Result<Json<Value>, Response> {
    require_token(&st.music, &headers, &q)?;
    let lib = st.music.state.read().unwrap();
    let sources = match lib.tracks.iter().find(|t| t.id == id) {
        Some(t) => vec![json!({
            "Id": t.id,
            "Path": "",
            "Protocol": "Http",
            "Container": t.ext,
            "Size": t.size,
            "SupportsDirectPlay": true,
            "SupportsDirectStream": true,
            "SupportsTranscoding": false,
            "DirectStreamUrl": "",
        })],
        None => vec![],
    };
    Ok(Json(json!({
        "MediaSources": sources,
    })))
}

/// 302 重定向到云盘直链（找不到曲目 404，直链失败沿用驱动错误映射）
async fn audio_redirect(
    st: &AppState,
    id: &str,
    headers: &HeaderMap,
    q: &HashMap<String, String>,
) -> Result<Response, Response> {
    require_token(&st.music, headers, q)?;
    let track = st
        .music
        .state
        .read()
        .unwrap()
        .tracks
        .iter()
        .find(|t| t.id == id)
        .cloned();
    let Some(track) = track else {
        return Err(ApiError::not_found().into_response());
    };
    match st.active().download_url(track.scope, &track.file_id).await {
        Ok(url) => Ok(redirect_found(&url)),
        Err(e) => Err(ApiError::from(e).into_response()),
    }
}

/// Location 头只允许可见 ASCII：对非 ASCII / 控制字符做百分号编码（云盘直链通常为纯 ASCII）
fn location_header_value(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for &b in url.as_bytes() {
        match b {
            b'!' | b'#' | b'$' | b'&' | b'\'' | b'(' | b')' | b'*' | b'+' | b',' | b'/' | b':'
            | b';' | b'=' | b'?' | b'@' | b'[' | b']' | b'%' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            _ if b.is_ascii_graphic() => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn redirect_found(url: &str) -> Response {
    Response::builder()
        .status(StatusCode::FOUND)
        .header(header::LOCATION, location_header_value(url))
        .body(Body::empty())
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn placeholder_png() -> Vec<u8> {
    base64::engine::general_purpose::STANDARD
        .decode(PLACEHOLDER_PNG_B64)
        .expect("内嵌占位 PNG 必须是合法 Base64")
}

pub(crate) async fn audio_universal(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, Response> {
    audio_redirect(&st, &id, &headers, &q).await
}

pub(crate) async fn audio_stream(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, Response> {
    audio_redirect(&st, &id, &headers, &q).await
}

pub(crate) async fn audio_original(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, Response> {
    audio_redirect(&st, &id, &headers, &q).await
}

pub(crate) async fn item_download(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, Response> {
    audio_redirect(&st, &id, &headers, &q).await
}

pub(crate) async fn item_file(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, Response> {
    audio_redirect(&st, &id, &headers, &q).await
}

/// 占位封面：统一返回内嵌 1x1 PNG（免鉴权，简化实现）
pub(crate) async fn item_image() -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "image/png")],
        placeholder_png(),
    )
        .into_response()
}

// ---------- /api/music/* 管理接口 ----------

/// GET/PUT 设置与状态接口共用的响应结构
#[derive(Serialize)]
pub(crate) struct MusicSettingsView {
    enabled: bool,
    username: String,
    has_password: bool,
    scope: String,
    folder_id: String,
    folder_name: String,
    listen_host: String,
    port: u16,
    status: String,
    error: Option<String>,
    scanned_at: Option<String>,
    counts: Counts,
    driver: &'static str,
}

fn settings_view(st: &AppState) -> MusicSettingsView {
    let settings = st.music.settings();
    let folder_name = settings.display_folder_name();
    let (status, error, scanned_at, counts) = st.music.status_snapshot();
    MusicSettingsView {
        enabled: settings.enabled,
        username: settings.username,
        has_password: !settings.password.is_empty(),
        scope: settings.scope.as_str().to_string(),
        folder_id: settings.folder_id,
        folder_name,
        listen_host: st.cfg.host.clone(),
        port: st.cfg.port,
        status,
        error,
        scanned_at,
        counts,
        driver: if st.use_cloud189() {
            "cloud189"
        } else {
            "mock"
        },
    }
}

pub(crate) async fn music_settings_get(
    State(st): State<AppState>,
) -> Result<Json<MusicSettingsView>, ApiError> {
    Ok(Json(settings_view(&st)))
}

#[derive(Deserialize)]
pub(crate) struct MusicSettingsReq {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    scope: FileScope,
    #[serde(default)]
    folder_id: String,
    #[serde(default)]
    folder_name: String,
}

pub(crate) async fn music_settings_put(
    State(st): State<AppState>,
    payload: Result<Json<MusicSettingsReq>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<MusicSettingsView>, ApiError> {
    let Json(body) = payload
        .map_err(|e| ApiError::invalid_input(format!("请求体格式错误：{}", e.body_text())))?;
    let username = body.username.trim().to_string();
    if username.is_empty() {
        return Err(ApiError::invalid_input("用户名不能为空"));
    }
    if username.chars().count() > 64 {
        return Err(ApiError::invalid_input("用户名过长（最多 64 个字符）"));
    }
    // 密码不 trim：保留首尾空格等合法字符
    let password = body.password;
    if password.chars().count() > 128 {
        return Err(ApiError::invalid_input("密码过长（最多 128 个字符）"));
    }
    let old = st.music.settings();
    let new_settings = MusicSettings {
        enabled: body.enabled,
        username,
        // 留空保持旧密码不变
        password: if password.is_empty() {
            old.password.clone()
        } else {
            password
        },
        scope: body.scope,
        folder_id: body.folder_id.trim().to_string(),
        folder_name: body.folder_name.trim().to_string(),
    };
    let root_changed =
        new_settings.scope != old.scope || new_settings.folder_id.trim() != old.folder_id.trim();
    let (new_scope, new_folder_id) = (new_settings.scope, new_settings.folder_id.clone());
    st.music
        .save_settings(new_settings)
        .map_err(ApiError::internal)?;
    // 启用且库根变化时自动重扫一次
    let scan_triggered = if body.enabled && root_changed {
        st.music.scan(st.active());
        true
    } else {
        false
    };
    info!(
        enabled = body.enabled,
        scope = %new_scope,
        folder_id = %new_folder_id,
        rescan = scan_triggered,
        "音乐服务器设置已更新"
    );
    Ok(Json(settings_view(&st)))
}

pub(crate) async fn music_rescan(State(st): State<AppState>) -> Result<Json<Value>, ApiError> {
    if !st.music.settings().enabled {
        return Err(ApiError::invalid_input("音乐服务器未启用"));
    }
    st.music.scan(st.active());
    Ok(Json(json!({ "ok": true })))
}

#[derive(Serialize)]
pub(crate) struct MusicStatusView {
    status: String,
    error: Option<String>,
    scanned_at: Option<String>,
    counts: Counts,
}

pub(crate) async fn music_status(
    State(st): State<AppState>,
) -> Result<Json<MusicStatusView>, ApiError> {
    let (status, error, scanned_at, counts) = st.music.status_snapshot();
    Ok(Json(MusicStatusView {
        status,
        error,
        scanned_at,
        counts,
    }))
}

// ---------- /api/music/library 曲库只读视图 ----------

/// GET /api/music/library 响应：全量曲库（免鉴权，供前端播放器拉取扫描结果）
#[derive(Serialize)]
pub(crate) struct MusicLibraryView {
    enabled: bool,
    status: String,
    error: Option<String>,
    scanned_at: Option<String>,
    scope: String,
    folder_id: String,
    folder_name: String,
    counts: Counts,
    artists: Vec<Artist>,
    albums: Vec<Album>,
    tracks: Vec<LibraryTrackView>,
}

/// 对外曲目视图：与内部 Track 对齐，但剔除 rel_path 并按约定字段序列化
#[derive(Serialize)]
pub(crate) struct LibraryTrackView {
    id: String,
    title: String,
    track_number: u32,
    album: String,
    album_id: String,
    artist: String,
    artist_id: String,
    file_id: String,
    scope: FileScope,
    size: i64,
    ext: String,
}

impl From<&Track> for LibraryTrackView {
    fn from(t: &Track) -> Self {
        Self {
            id: t.id.clone(),
            title: t.title.clone(),
            track_number: t.track_number,
            album: t.album.clone(),
            album_id: t.album_id.clone(),
            artist: t.artist.clone(),
            artist_id: t.artist_id.clone(),
            file_id: t.file_id.clone(),
            scope: t.scope,
            size: t.size,
            ext: t.ext.clone(),
        }
    }
}

/// 全量返回曲库；status 非 ready 时条目数组为空但状态字段照实返回
pub(crate) async fn music_library(State(st): State<AppState>) -> Json<MusicLibraryView> {
    let settings = st.music.settings();
    let lib = st.music.state.read().unwrap();
    let ready = lib.status == "ready";
    // 初始态（空串）对外统一展示为 idle
    let status = if lib.status.is_empty() {
        "idle".to_string()
    } else {
        lib.status.clone()
    };
    Json(MusicLibraryView {
        enabled: settings.enabled,
        status,
        error: lib.error.clone(),
        scanned_at: lib.scanned_at.clone(),
        scope: settings.scope.as_str().to_string(),
        folder_id: settings.folder_id.clone(),
        folder_name: settings.display_folder_name(),
        counts: lib.counts(),
        artists: if ready {
            lib.artists.clone()
        } else {
            Vec::new()
        },
        albums: if ready {
            lib.albums.clone()
        } else {
            Vec::new()
        },
        tracks: if ready {
            lib.tracks.iter().map(LibraryTrackView::from).collect()
        } else {
            Vec::new()
        },
    })
}

// ---------- 单元测试 ----------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_ids_are_hex_and_stable() {
        let a = stable_id("t", "音乐/周杰伦/范特西/01 夜曲.flac");
        let b = stable_id("t", "音乐/周杰伦/范特西/01 夜曲.flac");
        assert_eq!(a, b);
        assert!(a.starts_with('t'));
        assert_eq!(a.len(), 17);
        assert!(a[1..].chars().all(|c| c.is_ascii_hexdigit()));
        // 不同输入不同 ID
        assert_ne!(stable_id("t", "a.flac"), stable_id("t", "b.flac"));
    }

    #[test]
    fn track_number_prefixes_are_stripped() {
        assert_eq!(
            split_track_number("01 夜曲".into()),
            ("夜曲".to_string(), 1)
        );
        assert_eq!(
            split_track_number("12-Night".into()),
            ("Night".to_string(), 12)
        );
        assert_eq!(split_track_number("3_quiet".into()), ("quiet".into(), 3));
        // 纯数字标题不是曲目号前缀
        assert_eq!(split_track_number("1989".into()), ("1989".into(), 0));
        assert_eq!(split_track_number("夜曲".into()), ("夜曲".into(), 0));
    }

    #[test]
    fn default_settings_root_and_display_name() {
        let s = MusicSettings::default();
        assert_eq!(s.root_id(), "-11");
        assert_eq!(s.display_folder_name(), "个人云根目录");
        let s = MusicSettings {
            scope: FileScope::Family,
            ..Default::default()
        };
        assert_eq!(s.root_id(), "");
        assert_eq!(s.display_folder_name(), "家庭云根目录");
    }

    #[test]
    fn extract_token_reads_all_sources() {
        let mut headers = HeaderMap::new();
        let query: HashMap<String, String> = HashMap::new();
        assert_eq!(extract_token(&headers, &query), None);

        headers.insert("x-emby-token", "abc".parse().unwrap());
        assert_eq!(extract_token(&headers, &query).as_deref(), Some("abc"));

        let mut headers = HeaderMap::new();
        headers.insert(
            header::AUTHORIZATION,
            r#"MediaBrowser Client="Symfonium", Device="phone", Token="tok123""#
                .parse()
                .unwrap(),
        );
        assert_eq!(extract_token(&headers, &query).as_deref(), Some("tok123"));

        let mut headers = HeaderMap::new();
        headers.insert(
            header::AUTHORIZATION,
            r#"MediaBrowser Token=rawtok, Client="x""#.parse().unwrap(),
        );
        assert_eq!(extract_token(&headers, &query).as_deref(), Some("rawtok"));

        let mut query = HashMap::new();
        query.insert("api_key".to_string(), "qkey".to_string());
        // 查询参数与 Authorization 头同时存在：头里的 token 优先
        assert_eq!(extract_token(&headers, &query).as_deref(), Some("rawtok"));
        // 无请求头时回退到查询参数 api_key
        let query_only: HashMap<String, String> = [("api_key".to_string(), "qkey".to_string())]
            .into_iter()
            .collect();
        let empty_headers = HeaderMap::new();
        assert_eq!(
            extract_token(&empty_headers, &query_only).as_deref(),
            Some("qkey")
        );
    }

    #[test]
    fn location_header_value_encodes_non_ascii() {
        assert_eq!(
            location_header_value("https://a/b?f=1&x=%20"),
            "https://a/b?f=1&x=%20"
        );
        let encoded = location_header_value("https://mock/x（示例）");
        assert!(encoded.starts_with("https://mock/x%"));
        assert!(encoded.is_ascii());
        // 空格与制表符也会被编码，保证 HeaderValue 合法
        assert_eq!(location_header_value("a b"), "a%20b");
    }
}
