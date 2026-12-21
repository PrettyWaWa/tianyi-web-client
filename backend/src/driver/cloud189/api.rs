//! 文件 API：目录分页、下载直链与 HMAC 签名请求
//!
//! 个人云与家庭云的文件接口相互独立：
//! - 个人云：`/listFiles.action`、`/getFileDownloadUrl.action`，用 sessionKey/sessionSecret 签名，
//!   根目录 folderId 为 `-11`；
//! - 家庭云：`/family/file/listFiles.action`、`/family/file/getFileDownloadUrl.action`，
//!   必须用家庭云会话 familySessionKey/familySessionSecret 签名，根目录 folderId 为空串，
//!   且需要 familyId（由 `/family/manage/getFamilyList.action` 获取）。
//!
//! 存储融合只合并容量统计，不合并文件目录，因此两者始终分别访问。
use super::super::{
    CapacityInfo, CapacityScope, DriverError, DriverResult, FileDriver, FileEntry, FileOpItem,
    FileScope, TransferAction, UploadCommitRequest, UploadInit, UploadInitRequest, UploadPartSpec,
    UploadPartUrl,
};
use super::types::{
    BatchTaskResp, BatchTaskStateResp, CapacityInfoResp, CloudCapacityInfo, DownloadUrlResp,
    FamilyFileListAo, FamilyInfoItem, FamilyListFilesResp, FamilyListResp, FileListAo,
    FolderOpResp, ListFilesResp, SessionResp, UploadCommitResp, UploadInitResp, UploadUrlsResp,
};
use super::util::{self, client_suffix, http_date, sign_get, sign_post, sign_request_with_params};
use super::{
    parse_json, Cloud189Driver, API_URL, APP_ID, UPLOAD_PART_TIMEOUT, UPLOAD_URL, WEB_URL,
};
use crate::session::CloudSession;
use async_trait::async_trait;
use bytes::Bytes;
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::time::Duration;
use tracing::{debug, info, warn};
use uuid::Uuid;

/// 目录分页累积器。
///
/// 189 接口每页都可能重复回传完整 `folderList`，因此不能简单累加长度判断末页：
/// 这里按 id 去重，并以「本页产生新条目」+「本页原始条目数达到 pageSize」决定是否继续翻页。
/// 个人云与家庭云的条目统一用字符串 ID（家庭云 ID 为 18 位数字字符串）。
pub(super) struct ListAccumulator {
    parent_id: String,
    by_id: HashMap<String, FileEntry>,
}

impl ListAccumulator {
    pub(super) fn new(parent_id: impl Into<String>) -> Self {
        Self {
            parent_id: parent_id.into(),
            by_id: HashMap::new(),
        }
    }

    fn push(&mut self, entry: FileEntry) -> bool {
        self.by_id.insert(entry.id.clone(), entry).is_none()
    }

    /// 合并个人云一页；返回 true 表示应继续翻下一页
    pub(super) fn apply(&mut self, page: &FileListAo, page_size: usize) -> bool {
        let raw_count = page.folder_list.len() + page.file_list.len();
        let mut new_count = 0usize;

        for d in &page.folder_list {
            let Some(id) = d.id else { continue };
            let entry = FileEntry {
                id: id.to_string(),
                parent_id: self.parent_id.clone(),
                name: d.name.clone(),
                is_dir: true,
                size: 0,
                modified: d.last_op_time.clone(),
                ext: String::new(),
            };
            if self.push(entry) {
                new_count += 1;
            }
        }
        for f in &page.file_list {
            let Some(id) = f.id else { continue };
            let entry = FileEntry {
                id: id.to_string(),
                parent_id: self.parent_id.clone(),
                name: f.name.clone(),
                is_dir: false,
                size: f.size,
                modified: f.last_op_time.clone(),
                ext: util::extension_of(&f.name),
            };
            if self.push(entry) {
                new_count += 1;
            }
        }

        raw_count != 0 && new_count != 0 && raw_count >= page_size
    }

    /// 合并家庭云一页；返回 true 表示应继续翻下一页
    pub(super) fn apply_family(&mut self, page: &FamilyFileListAo, page_size: usize) -> bool {
        let raw_count = page.folder_list.len() + page.file_list.len();
        let mut new_count = 0usize;

        for d in &page.folder_list {
            if d.id.is_empty() {
                continue;
            }
            let entry = FileEntry {
                id: d.id.clone(),
                parent_id: self.parent_id.clone(),
                name: d.name.clone(),
                is_dir: true,
                size: 0,
                modified: d.last_op_time.clone(),
                ext: String::new(),
            };
            if self.push(entry) {
                new_count += 1;
            }
        }
        for f in &page.file_list {
            if f.id.is_empty() {
                continue;
            }
            let entry = FileEntry {
                id: f.id.clone(),
                parent_id: self.parent_id.clone(),
                name: f.name.clone(),
                is_dir: false,
                size: f.size,
                modified: f.last_op_time.clone(),
                ext: util::extension_of(&f.name),
            };
            if self.push(entry) {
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

/// 从家庭列表中选择当前账号对应的家庭云 ID（校准自 OpenList getFamilyID）：
/// 备注名与登录名互相包含的优先，否则取第一个有效家庭。
pub(super) fn pick_family_id(infos: &[FamilyInfoItem], login_name: &str) -> Option<String> {
    let items: Vec<&FamilyInfoItem> = infos.iter().filter(|i| !i.family_id.is_empty()).collect();
    let matched = items.iter().find(|i| {
        !login_name.is_empty()
            && !i.remark_name.is_empty()
            && (i.remark_name.contains(login_name) || login_name.contains(&i.remark_name))
    });
    matched
        .or_else(|| items.first())
        .map(|i| i.family_id.clone())
}

/// 上游以 HTTP 200 返回的会话失效提示
fn is_session_invalid(text: &str) -> bool {
    text.contains("userSessionBO is null") || text.contains("InvalidSessionKey")
}

/// 校验状态码并反序列化签名接口响应
fn parse_signed_response<T: DeserializeOwned>(
    path: &str,
    scope: FileScope,
    status: reqwest::StatusCode,
    text: &str,
) -> DriverResult<T> {
    if !status.is_success() {
        warn!(path, %scope, status = status.as_u16(), "上游接口返回非成功状态");
        return Err(DriverError::Upstream(format!(
            "上游接口 {path} 返回 HTTP {}",
            status.as_u16()
        )));
    }
    serde_json::from_str(text).map_err(|e| {
        warn!(path, %scope, error = %e, "上游接口响应解析失败");
        DriverError::Upstream(format!("上游接口 {path} 响应解析失败: {e}"))
    })
}

/// 上传接口响应统一带 `code`/`msg`（成功为 `code == "SUCCESS"`）
trait UploadResult {
    fn code_msg(&self) -> (&str, &str);
}

impl UploadResult for UploadInitResp {
    fn code_msg(&self) -> (&str, &str) {
        (&self.code, &self.msg)
    }
}

impl UploadResult for UploadCommitResp {
    fn code_msg(&self) -> (&str, &str) {
        (&self.code, &self.msg)
    }
}

impl UploadResult for UploadUrlsResp {
    fn code_msg(&self) -> (&str, &str) {
        (&self.code, &self.msg)
    }
}

/// 从上游 XML 错误体取简单标签内容（如 `<Code>AccessDenied</Code>`）
fn xml_tag(text: &str, tag: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let Some(start) = text.find(&open) else {
        return String::new();
    };
    let rest = &text[start + open.len()..];
    let Some(end) = rest.find(&close) else {
        return String::new();
    };
    rest[..end].trim().to_string()
}

/// 上传提交响应里的 `createDate`（形如 `Dec 21, 2026, 8:57:32 PM`）转成列表用的
/// `YYYY-MM-DD HH:MM:SS`；解析失败时原样保留，避免丢失上游信息
pub(super) fn normalize_create_date(raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    chrono::NaiveDateTime::parse_from_str(raw, "%b %d, %Y, %I:%M:%S %p")
        .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|_| raw.to_string())
}

/// 校验上游操作响应的 res_code（空串或 "0" 为成功）
pub(super) fn check_op_resp(res_code: &str, res_message: &str, what: &str) -> DriverResult<()> {
    if res_code.is_empty() || res_code == "0" {
        return Ok(());
    }
    if res_code == "FileAlreadyExists" {
        return Err(DriverError::InvalidInput(
            "同名文件已存在，请更换名称".into(),
        ));
    }
    let msg = if res_message.is_empty() {
        res_code
    } else {
        res_message
    };
    Err(DriverError::Upstream(format!("{what}失败：{msg}")))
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
        // 刷新响应若带回家庭云凭证也一并更新，避免家庭云继续用旧签名
        if !json.family_session_key.is_empty() {
            cur.family_session_key = json.family_session_key;
        }
        if !json.family_session_secret.is_empty() {
            cur.family_session_secret = json.family_session_secret;
        }
        cur.updated_at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        self.save_session(cur).await?;
        info!("云盘会话刷新成功");
        Ok(())
    }

    /// 按文件域取会话凭证：家庭云必须使用家庭云会话，凭证缺失时提示重新登录
    fn scope_credentials(&self, scope: FileScope) -> DriverResult<(CloudSession, String, String)> {
        let sess = self.current().ok_or(DriverError::AuthRequired)?;
        let (key, secret) = match scope {
            FileScope::Personal => (sess.session_key.clone(), sess.session_secret.clone()),
            FileScope::Family => {
                if sess.family_session_key.is_empty() || sess.family_session_secret.is_empty() {
                    warn!("当前会话缺少家庭云凭证");
                    return Err(DriverError::SessionExpired(
                        "当前登录会话缺少家庭云凭证，请重新登录".into(),
                    ));
                }
                (
                    sess.family_session_key.clone(),
                    sess.family_session_secret.clone(),
                )
            }
        };
        Ok((sess, key, secret))
    }

    /// 带 HMAC-SHA1 签名的 GET 请求（校准自 OpenList request()）
    ///
    /// 家庭云接口必须使用家庭云会话凭证签名；凭证缺失时提示重新登录。
    async fn signed_get<T: DeserializeOwned>(
        &self,
        scope: FileScope,
        path: &str,
        query: Vec<(String, String)>,
    ) -> DriverResult<T> {
        let url = format!("{API_URL}{path}");
        for _ in 0..2 {
            let (_sess, key, secret) = self.scope_credentials(scope)?;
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
                .header("SessionKey", &key)
                .header("X-Request-ID", Uuid::new_v4().to_string())
                .header("Signature", sign_get(&key, &secret, &url, &date))
                .send()
                .await?;
            let status = res.status();
            let text = res.text().await?;
            if is_session_invalid(&text) {
                info!(path, %scope, "上游提示会话失效，刷新后重试一次");
                self.refresh_session().await?;
                continue;
            }
            return parse_signed_response(path, scope, status, &text);
        }
        Err(DriverError::SessionExpired(
            "会话刷新后仍无效，请重新登录".into(),
        ))
    }

    /// 带 HMAC-SHA1 签名的 POST 请求：查询参数 + 可选表单体（批量任务用表单）
    async fn signed_post<T: DeserializeOwned>(
        &self,
        scope: FileScope,
        path: &str,
        query: Vec<(String, String)>,
        form: Vec<(String, String)>,
    ) -> DriverResult<T> {
        let url = format!("{API_URL}{path}");
        for _ in 0..2 {
            let (_sess, key, secret) = self.scope_credentials(scope)?;
            let date = http_date();
            let mut q = client_suffix();
            q.extend(query.clone());
            let mut req = self
                .client
                .post(&url)
                .query(&q)
                .header("Accept", "application/json;charset=UTF-8")
                .header("Referer", WEB_URL)
                .header("Date", &date)
                .header("SessionKey", &key)
                .header("X-Request-ID", Uuid::new_v4().to_string())
                .header("Signature", sign_post(&key, &secret, &url, &date));
            if !form.is_empty() {
                req = req.form(&form);
            }
            let res = req.send().await?;
            let status = res.status();
            let text = res.text().await?;
            if is_session_invalid(&text) {
                info!(path, %scope, "上游提示会话失效，刷新后重试一次");
                self.refresh_session().await?;
                continue;
            }
            return parse_signed_response(path, scope, status, &text);
        }
        Err(DriverError::SessionExpired(
            "会话刷新后仍无效，请重新登录".into(),
        ))
    }

    /// 上传接口 GET 请求（校准自 OpenList 189pc request/EncryptParams）：
    /// 业务参数按 key 排序拼成 `k=v&k=v` → AES-128-ECB（密钥为会话 secret 前 16 字节）
    /// → 密文 hex 放进 `params` 查询参数，并用带 `&params=` 的签名串做 HMAC-SHA1。
    async fn upload_get<T: DeserializeOwned + UploadResult>(
        &self,
        scope: FileScope,
        path: &str,
        mut params: Vec<(String, String)>,
    ) -> DriverResult<T> {
        let url = format!("{UPLOAD_URL}{path}");
        for _ in 0..2 {
            let (_sess, key, secret) = self.scope_credentials(scope)?;
            params.sort_by(|a, b| a.0.cmp(&b.0));
            let plain = params
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("&");
            let enc = util::aes_ecb_pkcs7_hex(&plain, &secret)?;
            let date = http_date();
            let mut q = client_suffix();
            q.push(("params".into(), enc.clone()));
            let res = self
                .client
                .get(&url)
                .query(&q)
                .header("Accept", "application/json;charset=UTF-8")
                .header("Referer", WEB_URL)
                .header("Date", &date)
                .header("SessionKey", &key)
                .header("X-Request-ID", Uuid::new_v4().to_string())
                .header(
                    "Signature",
                    sign_request_with_params(&key, &secret, "GET", &url, &date, &enc),
                )
                .send()
                .await?;
            let status = res.status();
            let text = res.text().await?;
            if is_session_invalid(&text) {
                info!(path, %scope, "上传接口提示会话失效，刷新后重试一次");
                self.refresh_session().await?;
                continue;
            }
            if !status.is_success() {
                warn!(path, %scope, status = status.as_u16(), "上传接口返回非成功状态");
                // 错误响应同样是 JSON（如 {"code":"InvalidSignature","msg":"..."}）
                let detail = serde_json::from_str::<serde_json::Value>(&text)
                    .ok()
                    .and_then(|v| {
                        let code = v.get("code").and_then(|c| c.as_str()).unwrap_or("");
                        let msg = v.get("msg").and_then(|c| c.as_str()).unwrap_or("");
                        let d = if msg.is_empty() { code } else { msg };
                        (!d.is_empty()).then(|| d.to_string())
                    })
                    .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
                return Err(DriverError::Upstream(format!(
                    "上传接口 {path} 失败：{detail}"
                )));
            }
            let parsed: T = parse_signed_response(path, scope, status, &text)?;
            let (code, msg) = parsed.code_msg();
            if code != "SUCCESS" {
                warn!(path, %scope, code, upstream_msg = msg, "上传接口返回业务错误");
                let detail = if msg.is_empty() { code } else { msg };
                return Err(DriverError::Upstream(format!(
                    "上传接口 {path} 失败：{detail}"
                )));
            }
            return Ok(parsed);
        }
        Err(DriverError::SessionExpired(
            "会话刷新后仍无效，请重新登录".into(),
        ))
    }

    /// 上传接口的域前缀与家庭云 ID（个人云用 `/person`，家庭云用 `/family` + familyId）
    async fn upload_scope(&self, scope: FileScope) -> DriverResult<(&'static str, Option<String>)> {
        match scope {
            FileScope::Personal => Ok(("/person", None)),
            FileScope::Family => Ok(("/family", Some(self.family_id().await?))),
        }
    }

    /// 上传会话初始化：initMultiUpload → checkTransSecond 秒传探测；
    /// 命中秒传时直接 commitMultiUploadFile 并返回新文件条目。
    async fn upload_init_impl(&self, req: &UploadInitRequest) -> DriverResult<UploadInit> {
        let (prefix, family_id) = self.upload_scope(req.scope).await?;
        let mut params = vec![
            ("parentFolderId".to_string(), req.parent_id.clone()),
            ("fileName".to_string(), util::urlencode(&req.file_name)),
            ("fileSize".to_string(), req.file_size.to_string()),
            ("sliceSize".to_string(), req.slice_size.to_string()),
            ("fileMd5".to_string(), req.md5.clone()),
            ("sliceMd5".to_string(), req.slice_md5.clone()),
            ("lazyCheck".to_string(), "1".to_string()),
        ];
        if let Some(fam) = &family_id {
            params.push(("familyId".into(), fam.clone()));
        }
        let init: UploadInitResp = self
            .upload_get(req.scope, &format!("{prefix}/initMultiUpload"), params)
            .await?;
        let upload_file_id = init.data.upload_file_id;
        if upload_file_id.is_empty() {
            warn!(%req.scope, "上传初始化未返回 uploadFileId");
            return Err(DriverError::Upstream(
                "上传初始化失败：未返回 uploadFileId".into(),
            ));
        }
        let mut exists = init.data.file_data_exists == 1;
        if !exists {
            let mut check = vec![
                ("fileMd5".into(), req.md5.clone()),
                ("sliceMd5".into(), req.slice_md5.clone()),
                ("uploadFileId".into(), upload_file_id.clone()),
            ];
            if let Some(fam) = &family_id {
                check.push(("familyId".into(), fam.clone()));
            }
            let resp: UploadInitResp = self
                .upload_get(req.scope, &format!("{prefix}/checkTransSecond"), check)
                .await?;
            exists = resp.data.file_data_exists == 1;
        }
        if !exists {
            debug!(%req.scope, upload_file_id, "上传会话已创建，等待分片上传");
            return Ok(UploadInit {
                upload_file_id,
                file: None,
            });
        }
        // 秒传命中：云端已有相同文件数据，直接提交生成目录项
        let commit_req = UploadCommitRequest {
            scope: req.scope,
            parent_id: req.parent_id.clone(),
            file_name: req.file_name.clone(),
            file_size: req.file_size,
            md5: req.md5.clone(),
            slice_md5: req.slice_md5.clone(),
            overwrite: req.overwrite,
            upload_file_id: upload_file_id.clone(),
        };
        let file = self.upload_commit_impl(&commit_req).await?;
        info!(%req.scope, upload_file_id, file_id = %file.id, "秒传命中，已直接提交");
        Ok(UploadInit {
            upload_file_id,
            file: Some(file),
        })
    }

    /// 获取分片上传地址：getMultiUploadUrls（uploadFileId + partInfo=`n-base64(md5),...`）
    ///
    /// 返回的地址为上游预签名 URL，附带必须原样携带的请求头（含浏览器无法设置的 `Date`，
    /// 因此浏览器直传通常会失败，需要回退到 `upload_part_put_impl` 由后端中转）。
    async fn upload_part_urls_impl(
        &self,
        scope: FileScope,
        upload_file_id: &str,
        parts: &[UploadPartSpec],
    ) -> DriverResult<Vec<UploadPartUrl>> {
        let (prefix, family_id) = self.upload_scope(scope).await?;
        let part_info = parts
            .iter()
            .map(|p| format!("{}-{}", p.part_number, p.md5_base64))
            .collect::<Vec<_>>()
            .join(",");
        let mut params = vec![
            ("uploadFileId".to_string(), upload_file_id.to_string()),
            ("partInfo".to_string(), part_info),
        ];
        if let Some(fam) = &family_id {
            params.push(("familyId".into(), fam.clone()));
        }
        let resp: UploadUrlsResp = self
            .upload_get(scope, &format!("{prefix}/getMultiUploadUrls"), params)
            .await?;
        let mut out = Vec::with_capacity(parts.len());
        for p in parts {
            let key = format!("partNumber_{}", p.part_number);
            let Some(item) = resp.upload_urls.get(&key) else {
                warn!(%scope, part = p.part_number, "上游未返回该分片的上传地址");
                return Err(DriverError::Upstream(format!(
                    "获取第 {} 个分片的上传地址失败",
                    p.part_number
                )));
            };
            if item.request_url.is_empty() {
                warn!(%scope, part = p.part_number, "上游返回的分片上传地址为空");
                return Err(DriverError::Upstream(format!(
                    "第 {} 个分片的上传地址为空",
                    p.part_number
                )));
            }
            out.push(UploadPartUrl {
                part_number: p.part_number,
                url: item.request_url.clone(),
                headers: util::parse_part_headers(&item.request_header),
            });
        }
        out.sort_by_key(|p| p.part_number);
        debug!(%scope, count = out.len(), "分片上传地址获取完成");
        Ok(out)
    }

    /// 后端中转上传单个分片：取预签名地址后把数据原样 PUT 给上游。
    /// 浏览器无法设置 `Date` 等禁止请求头，直传失败时由这里兜底。
    async fn upload_part_put_impl(
        &self,
        scope: FileScope,
        upload_file_id: &str,
        part: &UploadPartSpec,
        data: Bytes,
    ) -> DriverResult<()> {
        let urls = self
            .upload_part_urls_impl(scope, upload_file_id, std::slice::from_ref(part))
            .await?;
        let target = urls
            .into_iter()
            .next()
            .ok_or_else(|| DriverError::Upstream("未取到分片上传地址".into()))?;
        // 预签名地址的签名已包含全部必需请求头，这里原样携带（不加 clientSuffix 等额外参数）
        // 分片体积大、对象存储带宽有限，单独放宽超时（默认 15 秒只适合普通 API）
        let mut req = self
            .client
            .put(&target.url)
            .timeout(UPLOAD_PART_TIMEOUT)
            .body(data);
        for (k, v) in &target.headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let res = req.send().await?;
        let status = res.status();
        let text = res.text().await?;
        if !status.is_success() {
            warn!(
                %scope,
                part = part.part_number,
                status = status.as_u16(),
                "分片上传被上游拒绝"
            );
            let code = xml_tag(&text, "Code");
            let msg = xml_tag(&text, "Message");
            let detail = match (code.is_empty(), msg.is_empty()) {
                (false, false) => format!("{code}：{msg}"),
                (false, true) => code,
                (true, false) => msg,
                (true, true) => format!("HTTP {}", status.as_u16()),
            };
            return Err(DriverError::Upstream(format!(
                "上传第 {} 个分片失败：{detail}",
                part.part_number
            )));
        }
        debug!(%scope, part = part.part_number, status = status.as_u16(), "分片中转上传成功");
        Ok(())
    }

    /// 提交上传：commitMultiUploadFile → 新文件条目（时间格式统一为列表口径）
    async fn upload_commit_impl(&self, req: &UploadCommitRequest) -> DriverResult<FileEntry> {
        let (prefix, family_id) = self.upload_scope(req.scope).await?;
        let mut params = vec![
            ("uploadFileId".to_string(), req.upload_file_id.clone()),
            ("fileMd5".to_string(), req.md5.clone()),
            ("sliceMd5".to_string(), req.slice_md5.clone()),
            ("lazyCheck".to_string(), "1".to_string()),
            ("isLog".to_string(), "0".to_string()),
            (
                "opertype".to_string(),
                if req.overwrite { "3" } else { "1" }.to_string(),
            ),
        ];
        if let Some(fam) = &family_id {
            params.push(("familyId".into(), fam.clone()));
        }
        let resp: UploadCommitResp = self
            .upload_get(
                req.scope,
                &format!("{prefix}/commitMultiUploadFile"),
                params,
            )
            .await?;
        let f = resp.file;
        if f.user_file_id.is_empty() {
            warn!(%req.scope, "提交上传未返回文件 ID");
            return Err(DriverError::Upstream("提交上传失败：未返回文件 ID".into()));
        }
        let name = if f.file_name.is_empty() {
            req.file_name.clone()
        } else {
            f.file_name
        };
        Ok(FileEntry {
            id: f.user_file_id,
            parent_id: req.parent_id.clone(),
            ext: util::extension_of(&name),
            name,
            is_dir: false,
            size: if f.file_size > 0 {
                f.file_size
            } else {
                req.file_size
            },
            modified: normalize_create_date(&f.create_date),
        })
    }

    /// 解析并缓存当前账号的家庭云 ID；未开通家庭云时报可读错误
    async fn family_id(&self) -> DriverResult<String> {
        let sess = self.current().ok_or(DriverError::AuthRequired)?;
        if let Some((name, id)) = self.family_id.lock().unwrap().clone() {
            if name == sess.login_name {
                return Ok(id);
            }
        }
        let resp: FamilyListResp = self
            .signed_get(
                FileScope::Family,
                "/family/manage/getFamilyList.action",
                vec![],
            )
            .await?;
        let Some(id) = pick_family_id(&resp.family_info_resp, &sess.login_name) else {
            warn!("账号下没有可用家庭云");
            return Err(DriverError::InvalidInput("当前账号未开通家庭云".into()));
        };
        *self.family_id.lock().unwrap() = Some((sess.login_name.clone(), id.clone()));
        info!(family_id = %id, "家庭云 ID 解析完成");
        Ok(id)
    }

    /// 家庭云下载直链：/family/file/getFileDownloadUrl.action?fileId&familyId
    async fn family_download_url(&self, file_id: &str) -> DriverResult<String> {
        let family_id = self.family_id().await?;
        let resp: DownloadUrlResp = self
            .signed_get(
                FileScope::Family,
                "/family/file/getFileDownloadUrl.action",
                vec![
                    ("fileId".into(), file_id.to_string()),
                    ("familyId".into(), family_id),
                ],
            )
            .await?;
        self.follow_download_url(file_id, &resp.file_download_url)
            .await
    }

    /// 上游直链反转义 + 跟随一次 302 得到真实 CDN 地址
    async fn follow_download_url(&self, file_id: &str, raw: &str) -> DriverResult<String> {
        if raw.is_empty() {
            warn!(file_id, "上游未返回下载直链");
            return Err(DriverError::Upstream("未取到下载地址".into()));
        }
        let mut url = util::normalize_download_url(raw);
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

    /// 新建文件夹：个人云 POST /createFolder.action；家庭云 POST /family/file/createFolder.action
    async fn create_folder(
        &self,
        scope: FileScope,
        parent_id: &str,
        name: &str,
    ) -> DriverResult<FileEntry> {
        let name = name.trim();
        let mut q = vec![
            ("folderName".to_string(), name.to_string()),
            ("relativePath".to_string(), String::new()),
        ];
        let path = match scope {
            FileScope::Personal => {
                q.push(("parentFolderId".into(), parent_id.to_string()));
                "/createFolder.action"
            }
            FileScope::Family => {
                q.push(("familyId".into(), self.family_id().await?));
                q.push(("parentId".into(), parent_id.to_string()));
                "/family/file/createFolder.action"
            }
        };
        let resp: FolderOpResp = self.signed_post(scope, path, q, vec![]).await?;
        check_op_resp(&resp.res_code, &resp.res_message, "新建文件夹")?;
        if resp.id.is_empty() {
            warn!(%scope, parent_id, "上游新建文件夹未返回目录 ID");
            return Err(DriverError::Upstream(
                "新建文件夹失败：未返回目录 ID".into(),
            ));
        }
        info!(%scope, parent_id, folder_id = %resp.id, "新建文件夹成功");
        Ok(FileEntry {
            id: resp.id,
            parent_id: parent_id.to_string(),
            name: if resp.name.is_empty() {
                name.to_string()
            } else {
                resp.name
            },
            is_dir: true,
            size: 0,
            modified: resp.last_op_time,
            ext: String::new(),
        })
    }

    /// 重命名：个人云用 POST，家庭云用 GET（校准自 OpenList Rename）
    async fn rename_entry(
        &self,
        scope: FileScope,
        id: &str,
        is_dir: bool,
        new_name: &str,
    ) -> DriverResult<FileEntry> {
        let new_name = new_name.trim();
        let mut q: Vec<(String, String)> = Vec::new();
        let path = match (scope, is_dir) {
            (FileScope::Personal, true) => {
                q.push(("folderId".into(), id.to_string()));
                q.push(("destFolderName".into(), new_name.to_string()));
                "/renameFolder.action"
            }
            (FileScope::Personal, false) => {
                q.push(("fileId".into(), id.to_string()));
                q.push(("destFileName".into(), new_name.to_string()));
                "/renameFile.action"
            }
            (FileScope::Family, true) => {
                q.push(("familyId".into(), self.family_id().await?));
                q.push(("folderId".into(), id.to_string()));
                q.push(("destFolderName".into(), new_name.to_string()));
                "/family/file/renameFolder.action"
            }
            (FileScope::Family, false) => {
                q.push(("familyId".into(), self.family_id().await?));
                q.push(("fileId".into(), id.to_string()));
                q.push(("destFileName".into(), new_name.to_string()));
                "/family/file/renameFile.action"
            }
        };
        let resp: FolderOpResp = match scope {
            FileScope::Personal => self.signed_post(scope, path, q, vec![]).await?,
            FileScope::Family => self.signed_get(scope, path, q).await?,
        };
        check_op_resp(&resp.res_code, &resp.res_message, "重命名")?;
        info!(%scope, id, new_name, "重命名成功");
        Ok(FileEntry {
            id: if resp.id.is_empty() {
                id.to_string()
            } else {
                resp.id
            },
            parent_id: resp.parent_id,
            name: if resp.name.is_empty() {
                new_name.to_string()
            } else {
                resp.name
            },
            is_dir,
            size: resp.size,
            modified: resp.last_op_time,
            ext: if is_dir {
                String::new()
            } else {
                util::extension_of(new_name)
            },
        })
    }

    /// 创建并等待批量任务（删除 / 移动 / 复制）
    async fn run_batch_task(
        &self,
        scope: FileScope,
        task_type: &str,
        items: &[FileOpItem],
        target_folder: Option<&str>,
        target_name: Option<&str>,
    ) -> DriverResult<()> {
        let infos: Vec<serde_json::Value> = items
            .iter()
            .map(|i| {
                serde_json::json!({
                    "fileId": i.id,
                    "fileName": i.name,
                    "isFolder": if i.is_dir { 1 } else { 0 },
                })
            })
            .collect();
        let task_infos = serde_json::to_string(&infos)
            .map_err(|e| DriverError::Internal(format!("序列化任务失败：{e}")))?;
        let mut form = vec![
            ("type".to_string(), task_type.to_string()),
            ("taskInfos".to_string(), task_infos),
        ];
        if let Some(t) = target_folder {
            form.push(("targetFolderId".into(), t.to_string()));
        }
        if let Some(n) = target_name {
            form.push(("targetFileName".into(), n.to_string()));
        }
        if scope == FileScope::Family {
            form.push(("familyId".into(), self.family_id().await?));
        }
        let resp: BatchTaskResp = self
            .signed_post(scope, "/batch/createBatchTask.action", vec![], form)
            .await?;
        check_op_resp(&resp.res_code, &resp.res_message, "创建批量任务")?;
        if resp.task_id.is_empty() {
            warn!(%scope, task_type, "上游未返回批量任务 ID");
            return Err(DriverError::Upstream("操作失败：上游未返回任务 ID".into()));
        }
        info!(
            %scope,
            task_type,
            task_id = %resp.task_id,
            count = items.len(),
            "批量任务已创建"
        );
        self.wait_batch_task(task_type, &resp.task_id).await
    }

    /// 轮询批量任务直到完成（校准自 OpenList WaitBatchTask，状态检查用个人云会话签名）
    async fn wait_batch_task(&self, task_type: &str, task_id: &str) -> DriverResult<()> {
        for attempt in 0..50 {
            let resp: BatchTaskStateResp = self
                .signed_post(
                    FileScope::Personal,
                    "/batch/checkBatchTask.action",
                    vec![],
                    vec![
                        ("type".into(), task_type.to_string()),
                        ("taskId".into(), task_id.to_string()),
                    ],
                )
                .await?;
            match resp.task_status {
                2 => {
                    warn!(task_type, task_id, "批量任务存在同名冲突");
                    return Err(DriverError::InvalidInput(
                        "目标位置存在同名文件，请先重命名或删除".into(),
                    ));
                }
                4 => {
                    if resp.failed_count > 0 {
                        warn!(
                            task_type,
                            task_id,
                            failed = resp.failed_count,
                            "批量任务未全部成功"
                        );
                        return Err(DriverError::Upstream(format!(
                            "操作未全部完成：{} 项失败",
                            resp.failed_count
                        )));
                    }
                    info!(task_type, task_id, attempts = attempt + 1, "批量任务完成");
                    return Ok(());
                }
                _ => tokio::time::sleep(Duration::from_millis(300)).await,
            }
        }
        warn!(task_type, task_id, "批量任务等待超时，稍后刷新查看结果");
        Ok(())
    }
}

#[async_trait]
impl FileDriver for Cloud189Driver {
    /// 文件列表：个人云 `GET /listFiles.action`；家庭云 `GET /family/file/listFiles.action`
    /// （分页 1000，按 id 去重，目录排前）
    async fn list(&self, scope: FileScope, parent_id: &str) -> DriverResult<Vec<FileEntry>> {
        const PAGE_SIZE: i64 = 1000;
        const MAX_PAGES: i64 = 200;

        let mut acc = ListAccumulator::new(parent_id);
        let mut pages = 0usize;
        match scope {
            FileScope::Personal => {
                for page in 1..=MAX_PAGES {
                    let resp: ListFilesResp = self
                        .signed_get(
                            FileScope::Personal,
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
            }
            FileScope::Family => {
                let family_id = self.family_id().await?;
                for page in 1..=MAX_PAGES {
                    let resp: FamilyListFilesResp = self
                        .signed_get(
                            FileScope::Family,
                            "/family/file/listFiles.action",
                            vec![
                                ("folderId".into(), parent_id.to_string()),
                                ("familyId".into(), family_id.clone()),
                                ("fileType".into(), "0".into()),
                                ("mediaAttr".into(), "0".into()),
                                ("iconOption".into(), "5".into()),
                                ("pageNum".into(), page.to_string()),
                                ("pageSize".into(), PAGE_SIZE.to_string()),
                            ],
                        )
                        .await?;
                    pages += 1;
                    if !acc.apply_family(&resp.file_list_ao, PAGE_SIZE as usize) {
                        break;
                    }
                }
            }
        }
        let entries = acc.finish();
        info!(
            %scope,
            parent_id,
            pages,
            count = entries.len(),
            "云盘目录列表获取完成"
        );
        Ok(entries)
    }

    /// 下载直链：
    /// - 个人云：`GET /getFileDownloadUrl.action?fileId&dt=3&flag=1`
    /// - 家庭云：`GET /family/file/getFileDownloadUrl.action?fileId&familyId`
    /// 返回的 fileDownloadUrl 再跟随一次 302 得到真实 CDN 地址
    async fn download_url(&self, scope: FileScope, file_id: &str) -> DriverResult<String> {
        match scope {
            FileScope::Personal => {
                let resp: DownloadUrlResp = self
                    .signed_get(
                        FileScope::Personal,
                        "/getFileDownloadUrl.action",
                        vec![
                            ("fileId".into(), file_id.to_string()),
                            ("dt".into(), "3".into()),
                            ("flag".into(), "1".into()),
                        ],
                    )
                    .await?;
                self.follow_download_url(file_id, &resp.file_download_url)
                    .await
            }
            FileScope::Family => self.family_download_url(file_id).await,
        }
    }

    /// 新建文件夹
    async fn mkdir(
        &self,
        scope: FileScope,
        parent_id: &str,
        name: &str,
    ) -> DriverResult<FileEntry> {
        self.create_folder(scope, parent_id, name).await
    }

    /// 重命名文件/文件夹
    async fn rename(
        &self,
        scope: FileScope,
        id: &str,
        is_dir: bool,
        new_name: &str,
    ) -> DriverResult<FileEntry> {
        self.rename_entry(scope, id, is_dir, new_name).await
    }

    /// 删除（移入回收站）：POST /batch/createBatchTask.action type=DELETE
    async fn delete(&self, scope: FileScope, items: &[FileOpItem]) -> DriverResult<()> {
        if items.is_empty() {
            return Ok(());
        }
        self.run_batch_task(scope, "DELETE", items, None, None)
            .await
    }

    /// 移动 / 复制：POST /batch/createBatchTask.action type=MOVE|COPY
    async fn transfer(
        &self,
        scope: FileScope,
        action: TransferAction,
        items: &[FileOpItem],
        target_id: &str,
        target_name: &str,
    ) -> DriverResult<()> {
        if items.is_empty() {
            return Ok(());
        }
        let task_type = match action {
            TransferAction::Move => "MOVE",
            TransferAction::Copy => "COPY",
        };
        self.run_batch_task(scope, task_type, items, Some(target_id), Some(target_name))
            .await
    }

    /// 初始化上传会话（含秒传探测）
    async fn upload_init(&self, req: &UploadInitRequest) -> DriverResult<UploadInit> {
        self.upload_init_impl(req).await
    }

    /// 获取分片上传地址
    async fn upload_part_urls(
        &self,
        scope: FileScope,
        upload_file_id: &str,
        parts: &[UploadPartSpec],
    ) -> DriverResult<Vec<UploadPartUrl>> {
        self.upload_part_urls_impl(scope, upload_file_id, parts)
            .await
    }

    /// 后端中转上传单个分片
    async fn upload_part_put(
        &self,
        scope: FileScope,
        upload_file_id: &str,
        part: &UploadPartSpec,
        data: Bytes,
    ) -> DriverResult<()> {
        self.upload_part_put_impl(scope, upload_file_id, part, data)
            .await
    }

    /// 提交上传
    async fn upload_commit(&self, req: &UploadCommitRequest) -> DriverResult<FileEntry> {
        self.upload_commit_impl(req).await
    }

    /// 容量统计：GET /portal/getUserSizeInfo.action
    /// 账号总容量 = 个人云（cloudCapacityInfo）+ 家庭云（familyCapacityInfo）
    async fn capacity(&self) -> DriverResult<CapacityInfo> {
        let resp: CapacityInfoResp = self
            .signed_get(
                FileScope::Personal,
                "/portal/getUserSizeInfo.action",
                vec![],
            )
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
