pub mod cloud189;
pub mod mock;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::fmt;

/// 文件域：个人云与家庭云是相互独立的文件空间（家庭云文件 ID 为字符串），
/// 存储融合只合并容量统计，不合并文件目录。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileScope {
    /// 个人云（根目录 folderId 为 `-11`）
    #[default]
    Personal,
    /// 家庭云（根目录 folderId 为空串）
    Family,
}

impl FileScope {
    pub fn as_str(self) -> &'static str {
        match self {
            FileScope::Personal => "personal",
            FileScope::Family => "family",
        }
    }
}

impl std::fmt::Display for FileScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 文件操作目标（删除 / 移动 / 复制共用）：上游批量任务需要 id、名称与是否目录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileOpItem {
    pub id: String,
    pub name: String,
    pub is_dir: bool,
}

/// 上传分片大小（校准自 OpenList CASSliceSize / 189 partSize）。
///
/// 上游要求 `sliceSize` 必须是固定的分片粒度，且不能等于文件大小
/// （小文件同样取 10 MiB，而不是 `min(fileSize, 10MiB)`）。
pub fn upload_slice_size(file_size: i64) -> i64 {
    const DEFAULT: i64 = 10 * 1024 * 1024;
    if file_size > DEFAULT * 2 * 999 {
        // 超大文件：保证分片数不超过约 1999，至少 5 倍粒度（50 MiB）
        let parts = ((file_size as f64 / 1999.0) / DEFAULT as f64).ceil();
        let multiplier = (parts as i64).max(5);
        multiplier * DEFAULT
    } else if file_size > DEFAULT * 999 {
        DEFAULT * 2
    } else {
        DEFAULT
    }
}

/// 分片数：文件不超过单个分片时只有 1 片，否则向上取整
pub fn upload_slice_count(file_size: i64, slice_size: i64) -> u32 {
    if file_size <= 0 || slice_size <= 0 {
        return 0;
    }
    if file_size <= slice_size {
        1
    } else {
        ((file_size + slice_size - 1) / slice_size) as u32
    }
}

/// 上传会话初始化入参（路由层完成校验与分片计算后传入驱动）
#[derive(Debug, Clone)]
pub struct UploadInitRequest {
    pub scope: FileScope,
    /// 目标目录 ID（个人云根 `-11`，家庭云根为空串）
    pub parent_id: String,
    pub file_name: String,
    pub file_size: i64,
    /// 整个文件的 MD5（32 位大写 hex）
    pub md5: String,
    /// 分片摘要：文件超过单个分片时为各分片 MD5 以 `\n` 连接的 MD5，否则等于 `md5`
    pub slice_md5: String,
    pub slice_size: i64,
    /// 同名文件是否覆盖（上游 opertype 3）还是保留（opertype 1）
    pub overwrite: bool,
}

/// 上传会话初始化结果
#[derive(Debug, Clone)]
pub struct UploadInit {
    /// 上游上传会话 ID：后续取分片地址 / 提交都要带
    pub upload_file_id: String,
    /// 秒传命中并已直接提交完成的新文件；未命中为 None
    pub file: Option<FileEntry>,
}

/// 提交上传入参：分片全部上传完成后（或秒传命中时）调用上游生成文件条目
#[derive(Debug, Clone)]
pub struct UploadCommitRequest {
    pub scope: FileScope,
    /// 目标目录 ID（个人云根 `-11`，家庭云根为空串）
    pub parent_id: String,
    pub file_name: String,
    pub file_size: i64,
    /// 整个文件 MD5（32 位大写 hex）
    pub md5: String,
    /// 分片摘要：多片时为各分片 MD5 以 `\n` 连接的 MD5，单片时等于 `md5`
    pub slice_md5: String,
    /// 同名文件是否覆盖（上游 opertype 3）还是保留（opertype 1）
    pub overwrite: bool,
    /// 上游上传会话 ID
    pub upload_file_id: String,
}

/// 单个分片的上传请求信息：分片号（从 1 开始）+ 分片字节 MD5 的 Base64
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadPartSpec {
    pub part_number: u32,
    /// 分片原始字节 MD5 的标准 Base64（16 字节，带 `=` 填充）
    pub md5_base64: String,
}

/// 单个分片的预签名上传地址与必须原样携带的请求头
#[derive(Debug, Clone, Serialize)]
pub struct UploadPartUrl {
    pub part_number: u32,
    pub url: String,
    /// 请求头名 → 值（有序 map，序列化为 JSON 对象）
    pub headers: std::collections::BTreeMap<String, String>,
}

/// 移动到 / 复制到
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransferAction {
    Move,
    Copy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEntry {
    /// 文件/目录 ID：家庭云为字符串型 ID，个人云也统一序列化为字符串
    pub id: String,
    pub parent_id: String,
    pub name: String,
    pub is_dir: bool,
    pub size: i64,
    pub modified: String,
    pub ext: String,
}

/// 单个容量域（个人云 / 家庭云）的统计，字节
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapacityScope {
    pub total: i64,
    pub used: i64,
    pub free: i64,
}

/// 云盘容量概况（字节）；`total/used/free` 为账号下各容量域的合计（个人云 + 家庭云）
/// `merged=true` 表示存储融合账户（各容量域共用一个池），`false` 表示各域独立
/// `updated_at` 为采集时刻的本地时间
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapacityInfo {
    pub total: i64,
    pub used: i64,
    pub free: i64,
    pub merged: bool,
    pub updated_at: String,
    /// 个人云明细（驱动不返回时省略）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub personal: Option<CapacityScope>,
    /// 家庭云明细（未开通/驱动不返回时省略）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub family: Option<CapacityScope>,
}

#[derive(Debug, Clone, Serialize)]
pub struct QrLogin {
    /// 展示给前端的二维码内容（通常是登录页 URL，前端转成二维码图）
    pub qr_url: String,
    /// 本次登录流程标识，后续轮询/提交验证码都带上它
    pub login_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct QrPoll {
    /// waiting / scanned / confirmed / expired / failed
    pub state: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthStatus {
    pub logged_in: bool,
    pub driver: String,
    pub message: String,
}

/// 密码/短信登录的分步结果：ok / need_captcha / need_sms / failed
#[derive(Debug, Clone, Serialize)]
pub struct LoginStep {
    pub state: String,
    pub message: String,
    pub mobile: String,
    pub captcha_image: String,
    /// 需要继续提交验证码/短信码时返回；完成或失败后为空
    pub login_id: String,
}

/// 驱动层错误：由路由层统一映射为带 code 的 HTTP 响应
#[derive(Debug, Clone)]
pub enum DriverError {
    /// 401：尚未登录
    AuthRequired,
    /// 401：会话失效且刷新失败，需要重新登录
    SessionExpired(String),
    /// 400：入参缺失或非法
    InvalidInput(String),
    /// 400：登录失败（账号密码错误、验证码错误等）
    LoginFailed(String),
    /// 409：登录流程不存在或已过期
    LoginFlowMissing(String),
    /// 502：上游返回异常或响应无法解析
    Upstream(String),
    /// 504：上游请求超时
    Timeout(String),
    /// 500：本地内部错误
    Internal(String),
}

impl fmt::Display for DriverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DriverError::AuthRequired => write!(f, "未登录或登录已过期，请重新登录"),
            DriverError::SessionExpired(m)
            | DriverError::InvalidInput(m)
            | DriverError::LoginFailed(m)
            | DriverError::LoginFlowMissing(m)
            | DriverError::Upstream(m)
            | DriverError::Timeout(m)
            | DriverError::Internal(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for DriverError {}

impl From<reqwest::Error> for DriverError {
    fn from(e: reqwest::Error) -> Self {
        if e.is_timeout() {
            DriverError::Timeout("上游请求超时，请稍后重试".into())
        } else if e.is_connect() {
            DriverError::Upstream("无法连接天翼云盘服务，请检查网络".into())
        } else if e.is_decode() {
            DriverError::Upstream(format!("上游响应解析失败: {e}"))
        } else {
            DriverError::Upstream(format!("上游请求失败: {e}"))
        }
    }
}

impl From<serde_json::Error> for DriverError {
    fn from(e: serde_json::Error) -> Self {
        DriverError::Upstream(format!("上游响应解析失败: {e}"))
    }
}

pub type DriverResult<T> = Result<T, DriverError>;

/// 文件操作抽象：换一个网盘只需实现这个 trait
#[async_trait]
pub trait FileDriver: Send + Sync {
    async fn list(&self, scope: FileScope, parent_id: &str) -> DriverResult<Vec<FileEntry>>;
    async fn download_url(&self, scope: FileScope, file_id: &str) -> DriverResult<String>;
    /// 新建文件夹
    async fn mkdir(&self, scope: FileScope, parent_id: &str, name: &str)
        -> DriverResult<FileEntry>;
    /// 重命名文件/文件夹
    async fn rename(
        &self,
        scope: FileScope,
        id: &str,
        is_dir: bool,
        new_name: &str,
    ) -> DriverResult<FileEntry>;
    /// 删除（移入回收站）
    async fn delete(&self, scope: FileScope, items: &[FileOpItem]) -> DriverResult<()>;
    /// 移动 / 复制到目标目录
    async fn transfer(
        &self,
        scope: FileScope,
        action: TransferAction,
        items: &[FileOpItem],
        target_id: &str,
        target_name: &str,
    ) -> DriverResult<()>;
    /// 账号容量统计（总容量/已用/可用）
    async fn capacity(&self) -> DriverResult<CapacityInfo>;
    /// 初始化上传会话（含秒传探测：命中时直接提交并返回文件）
    async fn upload_init(&self, req: &UploadInitRequest) -> DriverResult<UploadInit>;
    /// 获取分片上传地址（上游预签名 URL + 必需请求头），供浏览器直传或后端中转使用
    async fn upload_part_urls(
        &self,
        scope: FileScope,
        upload_file_id: &str,
        parts: &[UploadPartSpec],
    ) -> DriverResult<Vec<UploadPartUrl>>;
    /// 后端中转上传单个分片：取地址后把 data 原样 PUT 给上游（浏览器直传失败时的兜底）
    async fn upload_part_put(
        &self,
        scope: FileScope,
        upload_file_id: &str,
        part: &UploadPartSpec,
        data: bytes::Bytes,
    ) -> DriverResult<()>;
    /// 提交上传：上游生成文件条目并返回（秒传命中时由驱动内部调用同一实现）
    async fn upload_commit(&self, req: &UploadCommitRequest) -> DriverResult<FileEntry>;
}

/// 认证抽象：登录流程与文件能力解耦，仅真实网盘驱动需要实现
#[async_trait]
pub trait AuthProvider: Send + Sync {
    async fn auth_status(&self) -> AuthStatus;
    async fn qr_generate(&self) -> DriverResult<QrLogin>;
    async fn qr_poll(&self, login_id: &str) -> DriverResult<QrPoll>;
    /// 第一步：账号密码初始化登录（可能直接成功，也可能要求图形验证码/短信码）
    async fn password_login(&self, username: &str, password: &str) -> DriverResult<LoginStep>;
    /// 提交图形验证码（绑定 login_id）
    async fn submit_captcha(&self, login_id: &str, validate_code: &str) -> DriverResult<LoginStep>;
    /// 提交短信二次校验码（绑定 login_id）
    async fn sms_submit(&self, login_id: &str, code: &str) -> DriverResult<LoginStep>;
}
