//! 上游接口响应（强类型）与登录流程状态
use serde::{Deserialize, Deserializer};
use std::collections::HashMap;
use std::time::Instant;

// ---- 宽松反序列化：天翼接口部分字段可能是数字或字符串 ----

fn default_neg_one() -> i64 {
    -1
}

fn default_qr_status() -> i64 {
    -999
}

fn de_i64<'de, D>(d: D) -> Result<i64, D::Error>
where
    D: Deserializer<'de>,
{
    let v = serde_json::Value::deserialize(d)?;
    Ok(match v {
        serde_json::Value::Number(n) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f as i64))
            .unwrap_or(0),
        serde_json::Value::String(s) => s.trim().parse().unwrap_or(0),
        _ => 0,
    })
}

fn de_string<'de, D>(d: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let v = serde_json::Value::deserialize(d)?;
    Ok(match v {
        serde_json::Value::String(s) => s,
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        _ => String::new(),
    })
}

/// 字段为 null / 缺失时使用默认值，而不是报错
fn de_null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

fn de_opt_i64<'de, D>(d: D) -> Result<Option<i64>, D::Error>
where
    D: Deserializer<'de>,
{
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())))
}

// ---- 登录相关响应 ----

#[derive(Debug, Default, Deserialize)]
pub(super) struct AppConfResp {
    #[serde(default, deserialize_with = "de_string")]
    pub msg: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub data: AppConfData,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct AppConfData {
    #[serde(default, rename = "paramId", deserialize_with = "de_string")]
    pub param_id: String,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct EncryptConfResp {
    #[serde(default, deserialize_with = "de_null_default")]
    pub data: EncryptConfData,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct EncryptConfData {
    #[serde(default, rename = "pubKey", deserialize_with = "de_string")]
    pub pub_key: String,
    #[serde(default, deserialize_with = "de_string")]
    pub pre: String,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct QrUuidResp {
    #[serde(default, deserialize_with = "de_string")]
    pub uuid: String,
    #[serde(
        default,
        rename = "encryuuid",
        alias = "encryUuid",
        deserialize_with = "de_string"
    )]
    pub encry_uuid: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct QrStateResp {
    #[serde(default = "default_qr_status", deserialize_with = "de_i64")]
    pub status: i64,
    #[serde(default, deserialize_with = "de_string")]
    pub msg: String,
    #[serde(default, rename = "redirectUrl", deserialize_with = "de_string")]
    pub redirect_url: String,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct SessionResp {
    #[serde(default = "default_neg_one", deserialize_with = "de_i64")]
    pub res_code: i64,
    #[serde(default, rename = "res_message", deserialize_with = "de_string")]
    pub res_message: String,
    #[serde(default, rename = "loginName", deserialize_with = "de_string")]
    pub login_name: String,
    #[serde(default, rename = "sessionKey", deserialize_with = "de_string")]
    pub session_key: String,
    #[serde(default, rename = "sessionSecret", deserialize_with = "de_string")]
    pub session_secret: String,
    #[serde(default, rename = "familySessionKey", deserialize_with = "de_string")]
    pub family_session_key: String,
    #[serde(
        default,
        rename = "familySessionSecret",
        deserialize_with = "de_string"
    )]
    pub family_session_secret: String,
    #[serde(default, rename = "accessToken", deserialize_with = "de_string")]
    pub access_token: String,
    #[serde(default, rename = "refreshToken", deserialize_with = "de_string")]
    pub refresh_token: String,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct LoginSubmitResp {
    #[serde(default = "default_neg_one", deserialize_with = "de_i64")]
    pub result: i64,
    #[serde(default, rename = "toUrl", deserialize_with = "de_string")]
    pub to_url: String,
    #[serde(default, deserialize_with = "de_string")]
    pub msg: String,
    #[serde(default, deserialize_with = "de_string")]
    pub mobile: String,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct SmsSendResp {
    #[serde(default = "default_neg_one", deserialize_with = "de_i64")]
    pub result: i64,
    #[serde(default, deserialize_with = "de_string")]
    pub msg: String,
}

// ---- 文件相关响应 ----

#[derive(Debug, Default, Deserialize)]
pub(super) struct ListFilesResp {
    #[serde(default, rename = "fileListAO", deserialize_with = "de_null_default")]
    pub file_list_ao: FileListAo,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct FileListAo {
    #[serde(default, rename = "folderList", deserialize_with = "de_null_default")]
    pub folder_list: Vec<FolderItem>,
    #[serde(default, rename = "fileList", deserialize_with = "de_null_default")]
    pub file_list: Vec<FileItem>,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct FolderItem {
    #[serde(default, deserialize_with = "de_opt_i64")]
    pub id: Option<i64>,
    #[serde(default, deserialize_with = "de_string")]
    pub name: String,
    #[serde(default, rename = "lastOpTime", deserialize_with = "de_string")]
    pub last_op_time: String,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct FileItem {
    #[serde(default, deserialize_with = "de_opt_i64")]
    pub id: Option<i64>,
    #[serde(default, deserialize_with = "de_string")]
    pub name: String,
    #[serde(default, deserialize_with = "de_i64")]
    pub size: i64,
    #[serde(default, rename = "lastOpTime", deserialize_with = "de_string")]
    pub last_op_time: String,
}

// ---- 家庭云响应（路径 /family/*，使用家庭云独立会话签名）----

/// 家庭列表：GET /family/manage/getFamilyList.action
#[derive(Debug, Default, Deserialize)]
pub(super) struct FamilyListResp {
    #[serde(
        default,
        rename = "familyInfoResp",
        deserialize_with = "de_null_default"
    )]
    pub family_info_resp: Vec<FamilyInfoItem>,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct FamilyInfoItem {
    /// familyId 上游可能返回数字或字符串
    #[serde(default, rename = "familyId", deserialize_with = "de_string")]
    pub family_id: String,
    #[serde(default, rename = "remarkName", deserialize_with = "de_string")]
    pub remark_name: String,
}

/// 家庭云文件列表：GET /family/file/listFiles.action
#[derive(Debug, Default, Deserialize)]
pub(super) struct FamilyListFilesResp {
    #[serde(default, rename = "fileListAO", deserialize_with = "de_null_default")]
    pub file_list_ao: FamilyFileListAo,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct FamilyFileListAo {
    #[serde(default, rename = "folderList", deserialize_with = "de_null_default")]
    pub folder_list: Vec<FamilyFolderItem>,
    #[serde(default, rename = "fileList", deserialize_with = "de_null_default")]
    pub file_list: Vec<FamilyFileItem>,
}

/// 家庭云目录项：ID 是 18 位数字字符串（可能以数字或字符串形式返回）
#[derive(Debug, Default, Deserialize)]
pub(super) struct FamilyFolderItem {
    #[serde(default, deserialize_with = "de_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_string")]
    pub name: String,
    #[serde(default, rename = "lastOpTime", deserialize_with = "de_string")]
    pub last_op_time: String,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct FamilyFileItem {
    #[serde(default, deserialize_with = "de_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_string")]
    pub name: String,
    #[serde(default, deserialize_with = "de_i64")]
    pub size: i64,
    #[serde(default, rename = "lastOpTime", deserialize_with = "de_string")]
    pub last_op_time: String,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct CapacityInfoResp {
    #[serde(default = "default_neg_one", deserialize_with = "de_i64")]
    pub res_code: i64,
    #[serde(default, rename = "res_message", deserialize_with = "de_string")]
    pub res_message: String,
    #[serde(
        default,
        rename = "cloudCapacityInfo",
        deserialize_with = "de_null_default"
    )]
    pub cloud_capacity_info: CloudCapacityInfo,
    #[serde(
        default,
        rename = "familyCapacityInfo",
        deserialize_with = "de_null_default"
    )]
    pub family_capacity_info: CloudCapacityInfo,
    /// 上游给出的账号总容量（个人云 + 家庭云合计）
    #[serde(default, rename = "totalSize", deserialize_with = "de_i64")]
    pub total_size: i64,
}

/// 个人云容量字段：部分账号返回数字、部分返回字符串，统一宽松解析
#[derive(Debug, Default, Deserialize)]
pub(super) struct CloudCapacityInfo {
    #[serde(default, rename = "totalSize", deserialize_with = "de_i64")]
    pub total_size: i64,
    #[serde(default, rename = "usedSize", deserialize_with = "de_i64")]
    pub used_size: i64,
    #[serde(default, rename = "freeSize", deserialize_with = "de_i64")]
    pub free_size: i64,
}

/// 新建目录 / 重命名响应（个人云与家庭云返回字段基本一致；
/// 个人云带 res_code，家庭云不带；res_code 可能是数字 0 或字符串如 "FileAlreadyExists"）
#[derive(Debug, Default, Deserialize)]
pub(super) struct FolderOpResp {
    #[serde(default, deserialize_with = "de_string")]
    pub res_code: String,
    #[serde(default, rename = "res_message", deserialize_with = "de_string")]
    pub res_message: String,
    #[serde(default, deserialize_with = "de_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_string")]
    pub name: String,
    #[serde(default, rename = "parentId", deserialize_with = "de_string")]
    pub parent_id: String,
    #[serde(default, rename = "lastOpTime", deserialize_with = "de_string")]
    pub last_op_time: String,
    #[serde(default, deserialize_with = "de_i64")]
    pub size: i64,
}

/// 批量任务创建：POST /batch/createBatchTask.action
#[derive(Debug, Default, Deserialize)]
pub(super) struct BatchTaskResp {
    #[serde(default, deserialize_with = "de_string")]
    pub res_code: String,
    #[serde(default, rename = "res_message", deserialize_with = "de_string")]
    pub res_message: String,
    #[serde(default, rename = "taskId", deserialize_with = "de_string")]
    pub task_id: String,
}

/// 批量任务状态：POST /batch/checkBatchTask.action
/// taskStatus：1 初始化 / 2 存在冲突 / 3 执行中 / 4 完成
#[derive(Debug, Default, Deserialize)]
pub(super) struct BatchTaskStateResp {
    #[serde(default, rename = "failedCount", deserialize_with = "de_i64")]
    pub failed_count: i64,
    #[serde(default, rename = "taskStatus", deserialize_with = "de_i64")]
    pub task_status: i64,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct DownloadUrlResp {
    #[serde(default, rename = "fileDownloadUrl", deserialize_with = "de_string")]
    pub file_download_url: String,
}

// ---- 上传接口（upload.cloud.189.cn）----

/// initMultiUpload / checkTransSecond 响应：`{"code":"SUCCESS","data":{...}}`
#[derive(Debug, Default, Deserialize)]
pub(super) struct UploadInitResp {
    #[serde(default, deserialize_with = "de_string")]
    pub code: String,
    #[serde(default, deserialize_with = "de_string")]
    pub msg: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub data: UploadInitData,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct UploadInitData {
    #[serde(default, rename = "uploadFileId", deserialize_with = "de_string")]
    pub upload_file_id: String,
    /// 1 表示云端已存在相同文件数据（秒传命中）
    #[serde(default, rename = "fileDataExists", deserialize_with = "de_i64")]
    pub file_data_exists: i64,
}

/// getMultiUploadUrls 响应：`{"code":"SUCCESS","uploadUrls":{"partNumber_1":{...}}}`
#[derive(Debug, Default, Deserialize)]
pub(super) struct UploadUrlsResp {
    #[serde(default, deserialize_with = "de_string")]
    pub code: String,
    #[serde(default, deserialize_with = "de_string")]
    pub msg: String,
    #[serde(default, rename = "uploadUrls", deserialize_with = "de_null_default")]
    pub upload_urls: std::collections::BTreeMap<String, UploadUrlItem>,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct UploadUrlItem {
    #[serde(default, rename = "requestURL", deserialize_with = "de_string")]
    pub request_url: String,
    /// 明文 `k=v&k=v` 形式的必需请求头（见 util::parse_part_headers）
    #[serde(default, rename = "requestHeader", deserialize_with = "de_string")]
    pub request_header: String,
}

/// commitMultiUploadFile 响应：`{"code":"SUCCESS","file":{...}}`
#[derive(Debug, Default, Deserialize)]
pub(super) struct UploadCommitResp {
    #[serde(default, deserialize_with = "de_string")]
    pub code: String,
    #[serde(default, deserialize_with = "de_string")]
    pub msg: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub file: UploadedFile,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct UploadedFile {
    #[serde(default, rename = "userFileId", deserialize_with = "de_string")]
    pub user_file_id: String,
    #[serde(default, rename = "fileName", deserialize_with = "de_string")]
    pub file_name: String,
    #[serde(default, rename = "fileSize", deserialize_with = "de_i64")]
    pub file_size: i64,
    /// 形如 `Dec 21, 2026, 8:57:32 PM` 的创建时间
    #[serde(default, rename = "createDate", deserialize_with = "de_string")]
    pub create_date: String,
}

// ---- 登录流程状态（按 login_id 隔离，带 TTL）----

#[derive(Clone)]
pub(super) struct QrParams {
    pub uuid: String,
    pub encry_uuid: String,
    pub lt: String,
    pub req_id: String,
    pub param_id: String,
    pub referer: String,
}

/// 密码登录过程参数（跨验证码/短信步骤保留）
#[derive(Clone)]
pub(super) struct PasswordLoginCtx {
    pub lt: String,
    pub req_id: String,
    pub param_id: String,
    pub referer: String,
    pub pre: String,
    pub pub_key_pem: String,
    pub rsa_username: String,
    pub rsa_password: String,
    pub captcha_token: String,
    pub mobile: String,
}

pub(super) struct QrEntry {
    pub params: QrParams,
    pub created_at: Instant,
}

pub(super) struct PwdEntry {
    pub ctx: PasswordLoginCtx,
    pub created_at: Instant,
}

/// 按 login_id 隔离的登录流程表（带 TTL，避免多标签页互相覆盖）
#[derive(Default)]
pub(super) struct LoginFlows {
    pub qr: HashMap<String, QrEntry>,
    pub pwd: HashMap<String, PwdEntry>,
}

impl LoginFlows {
    pub fn prune(&mut self) {
        let now = Instant::now();
        self.qr
            .retain(|_, e| now.duration_since(e.created_at) < super::FLOW_TTL);
        self.pwd
            .retain(|_, e| now.duration_since(e.created_at) < super::FLOW_TTL);
    }
}
