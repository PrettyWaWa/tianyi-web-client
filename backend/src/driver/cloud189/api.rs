//! 文件 API：目录分页、下载直链与 HMAC 签名请求
use super::super::{CapacityInfo, CapacityScope, DriverError, DriverResult, FileDriver, FileEntry};
use super::types::{
    CapacityInfoResp, CloudCapacityInfo, DownloadUrlResp, FileListAo, ListFilesResp, SessionResp,
};
use super::util::{self, client_suffix, http_date, sign_get};
use super::{parse_json, Cloud189Driver, API_URL, APP_ID, WEB_URL};
use async_trait::async_trait;
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use tracing::{debug, info, warn};
use uuid::Uuid;

/// 目录分页累积器。
///
/// 189 接口每页都可能重复回传完整 `folderList`，因此不能简单累加长度判断末页：
/// 这里按 id 去重，并以「本页产生新条目」+「本页原始条目数达到 pageSize」决定是否继续翻页。
pub(super) struct ListAccumulator {
    parent_id: i64,
    by_id: HashMap<i64, FileEntry>,
}

impl ListAccumulator {
    pub(super) fn new(parent_id: i64) -> Self {
        Self {
            parent_id,
            by_id: HashMap::new(),
        }
    }

    /// 合并一页；返回 true 表示应继续翻下一页
    pub(super) fn apply(&mut self, page: &FileListAo, page_size: usize) -> bool {
        let raw_count = page.folder_list.len() + page.file_list.len();
        let mut new_count = 0usize;

        for d in &page.folder_list {
            let Some(id) = d.id else { continue };
            let entry = FileEntry {
                id,
                parent_id: self.parent_id,
                name: d.name.clone(),
                is_dir: true,
                size: 0,
                modified: d.last_op_time.clone(),
                ext: String::new(),
            };
            if self.by_id.insert(id, entry).is_none() {
                new_count += 1;
            }
        }
        for f in &page.file_list {
            let Some(id) = f.id else { continue };
            let entry = FileEntry {
                id,
                parent_id: self.parent_id,
                name: f.name.clone(),
                is_dir: false,
                size: f.size,
                modified: f.last_op_time.clone(),
                ext: util::extension_of(&f.name),
            };
            if self.by_id.insert(id, entry).is_none() {
                new_count += 1;
            }
        }

        raw_count != 0 && new_count != 0 && raw_count >= page_size
    }

    pub(super) fn finish(self) -> Vec<FileEntry> {
        let mut out: Vec<FileEntry> = self.by_id.into_values().collect();
        out.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| b.modified.cmp(&a.modified))
        });
        out
    }
}

impl Cloud189Driver {
    /// 会话过期时用 accessToken 刷新 sessionKey / sessionSecret
    async fn refresh_session(&self) -> DriverResult<()> {
        let sess = self.current().ok_or(DriverError::AuthRequired)?;
        info!("云盘会话已失效，尝试刷新会话");
        let mut query = client_suffix();
        query.push(("returnType".into(), "JSON".into()));
        query.push(("appId".into(), APP_ID.into()));
        query.push(("accessToken".into(), sess.access_token.clone()));
        let res = self
            .client
            .get(format!("{API_URL}/getSessionForPC.action"))
            .query(&query)
            .header("X-Request-ID", Uuid::new_v4().to_string())
            .send()
            .await?;
        let json: SessionResp = parse_json(res, "getSessionForPC(refresh)").await?;
        if json.res_code != 0 {
            warn!(
                res_code = json.res_code,
                upstream_msg = %json.res_message,
                "刷新云盘会话失败"
            );
            return Err(DriverError::SessionExpired(format!(
                "刷新会话失败: {}",
                json.res_message
            )));
        }
        let mut cur = sess;
        if !json.session_key.is_empty() {
            cur.session_key = json.session_key;
        }
        if !json.session_secret.is_empty() {
            cur.session_secret = json.session_secret;
        }
        cur.updated_at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        self.save_session(cur).await?;
        info!("云盘会话刷新成功");
        Ok(())
    }

    /// 带 HMAC-SHA1 签名的 GET 请求（校准自 OpenList request()）
    async fn signed_get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: Vec<(String, String)>,
    ) -> DriverResult<T> {
        let url = format!("{API_URL}{path}");
        for _ in 0..2 {
            let sess = self.current().ok_or(DriverError::AuthRequired)?;
            let date = http_date();
            let mut q = client_suffix();
            q.extend(query.clone());
            let res = self
                .client
                .get(&url)
                .query(&q)
                .header("Accept", "application/json;charset=UTF-8")
                .header("Referer", WEB_URL)
                .header("Date", &date)
                .header("SessionKey", &sess.session_key)
                .header("X-Request-ID", Uuid::new_v4().to_string())
                .header(
                    "Signature",
                    sign_get(&sess.session_key, &sess.session_secret, &url, &date),
                )
                .send()
                .await?;
            let status = res.status();
            let text = res.text().await?;
            // 会话失效自动刷新后重试一次（校准自 OpenList）
            if text.contains("userSessionBO is null") || text.contains("InvalidSessionKey") {
                info!(path, "上游提示会话失效，刷新后重试一次");
                self.refresh_session().await?;
                continue;
            }
            if !status.is_success() {
                warn!(path, status = status.as_u16(), "上游接口返回非成功状态");
                return Err(DriverError::Upstream(format!(
                    "上游接口 {path} 返回 HTTP {}",
                    status.as_u16()
                )));
            }
            return serde_json::from_str(&text).map_err(|e| {
                warn!(path, error = %e, "上游接口响应解析失败");
                DriverError::Upstream(format!("上游接口 {path} 响应解析失败: {e}"))
            });
        }
        Err(DriverError::SessionExpired(
            "会话刷新后仍无效，请重新登录".into(),
        ))
    }
}

#[async_trait]
impl FileDriver for Cloud189Driver {
    /// 文件列表：GET /listFiles.action（分页 1000，按 id 去重，目录排前）
    async fn list(&self, parent_id: i64) -> DriverResult<Vec<FileEntry>> {
        const PAGE_SIZE: i64 = 1000;
        const MAX_PAGES: i64 = 200;

        let mut acc = ListAccumulator::new(parent_id);
        let mut pages = 0usize;
        for page in 1..=MAX_PAGES {
            let resp: ListFilesResp = self
                .signed_get(
                    "/listFiles.action",
                    vec![
                        ("folderId".into(), parent_id.to_string()),
                        ("fileType".into(), "0".into()),
                        ("mediaAttr".into(), "0".into()),
                        ("iconOption".into(), "5".into()),
                        ("pageNum".into(), page.to_string()),
                        ("pageSize".into(), PAGE_SIZE.to_string()),
                        ("recursive".into(), "0".into()),
                        ("orderBy".into(), "lastOpTime".into()),
                        ("descending".into(), "true".into()),
                    ],
                )
                .await?;
            pages += 1;
            if !acc.apply(&resp.file_list_ao, PAGE_SIZE as usize) {
                break;
            }
        }
        let entries = acc.finish();
        info!(
            parent_id,
            pages,
            count = entries.len(),
            "云盘目录列表获取完成"
        );
        Ok(entries)
    }

    /// 下载直链：GET /getFileDownloadUrl.action?fileId&dt=3&flag=1
    /// 返回的 fileDownloadUrl 再跟随一次 302 得到真实 CDN 地址
    async fn download_url(&self, file_id: i64) -> DriverResult<String> {
        let resp: DownloadUrlResp = self
            .signed_get(
                "/getFileDownloadUrl.action",
                vec![
                    ("fileId".into(), file_id.to_string()),
                    ("dt".into(), "3".into()),
                    ("flag".into(), "1".into()),
                ],
            )
            .await?;
        if resp.file_download_url.is_empty() {
            warn!(file_id, "上游未返回下载直链");
            return Err(DriverError::Upstream("未取到下载地址".into()));
        }
        let mut url = util::normalize_download_url(&resp.file_download_url);
        // 跟随一次 302 获取真实 CDN 直链
        if let Ok(res) = self.client_no_redirect.get(&url).send().await {
            if res.status() == 302 || res.status() == 301 {
                if let Some(loc) = res.headers().get(reqwest::header::LOCATION) {
                    if let Ok(loc) = loc.to_str() {
                        url = loc.to_string();
                    }
                }
            } else {
                debug!(
                    file_id,
                    status = res.status().as_u16(),
                    "下载直链未发生跳转，沿用上游地址"
                );
            }
        }
        debug!(file_id, "上游下载直链解析完成");
        Ok(url)
    }

    /// 容量统计：GET /portal/getUserSizeInfo.action
    /// 账号总容量 = 个人云（cloudCapacityInfo）+ 家庭云（familyCapacityInfo）
    async fn capacity(&self) -> DriverResult<CapacityInfo> {
        let resp: CapacityInfoResp = self
            .signed_get("/portal/getUserSizeInfo.action", vec![])
            .await?;
        if resp.res_code != 0 {
            warn!(
                res_code = resp.res_code,
                upstream_msg = %resp.res_message,
                "获取云盘容量失败"
            );
            return Err(DriverError::Upstream(format!(
                "获取云盘容量失败: {}",
                resp.res_message
            )));
        }
        let info = combine_capacity(
            &resp,
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        );
        info!(
            total = info.total,
            used = info.used,
            free = info.free,
            personal = info.personal.is_some(),
            family = info.family.is_some(),
            "云盘容量信息获取完成"
        );
        Ok(info)
    }
}

/// 把上游响应折算为统一容量结构：合计取个人云与家庭云之和（与上游顶层 totalSize 一致）
pub(super) fn combine_capacity(resp: &CapacityInfoResp, updated_at: String) -> CapacityInfo {
    fn to_scope(c: &CloudCapacityInfo) -> Option<CapacityScope> {
        if c.total_size <= 0 && c.used_size <= 0 && c.free_size <= 0 {
            return None;
        }
        let total = c.total_size.max(0);
        let used = c.used_size.max(0);
        // 上游偶尔不返回 freeSize，按 total - used 补齐
        let free = if c.free_size > 0 {
            c.free_size.max(0)
        } else {
            (total - used).max(0)
        };
        Some(CapacityScope { total, used, free })
    }

    let personal = to_scope(&resp.cloud_capacity_info);
    let family = to_scope(&resp.family_capacity_info);
    let scopes: Vec<&CapacityScope> = [&personal, &family].into_iter().flatten().collect();
    if scopes.is_empty() {
        return CapacityInfo {
            total: resp.total_size.max(0),
            used: 0,
            free: 0,
            merged: true,
            updated_at,
            personal,
            family,
        };
    }
    let total: i64 = scopes.iter().map(|s| s.total).sum();
    let used: i64 = scopes.iter().map(|s| s.used).sum();
    let free: i64 = scopes.iter().map(|s| s.free).sum();
    // 存储融合判定：上游顶层 totalSize 为各容量域之和时，表示共用一个容量池；
    // 非融合账户顶层 totalSize 只等于个人云自身容量（各域独立）。
    // 判定不准时可用配置 capacity_mode=merged/split 强制指定。
    let merged = match (&personal, &family) {
        (Some(p), Some(f)) => {
            resp.total_size > 0 && resp.total_size == p.total.saturating_add(f.total)
        }
        _ => true,
    };
    CapacityInfo {
        total,
        used,
        free,
        merged,
        updated_at,
        personal,
        family,
    }
}
