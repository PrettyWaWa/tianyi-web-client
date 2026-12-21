//! 上传会话注册表（内存态，进程内有效）
//!
//! 会话创建成功后保存上游 `uploadFileId` 与文件元信息，供后续「取分片上传地址 /
//! 提交上传」阶段按 `session_id` 取回；超过 TTL 的会话在写入新会话时顺手清理。
use crate::driver::FileScope;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// 上传会话有效期：2 小时内未完成提交即视为过期
pub const SESSION_TTL: Duration = Duration::from_secs(2 * 60 * 60);

/// 新会话只写入注册表；其余字段在后续「取分片地址 / 提交上传」阶段读取
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct UploadSession {
    pub id: String,
    pub scope: FileScope,
    pub parent_id: String,
    pub file_name: String,
    pub file_size: i64,
    pub slice_size: i64,
    pub slice_count: u32,
    /// 上游上传会话 ID（取分片地址 / 提交都要带）
    pub upload_file_id: String,
    /// 整个文件 MD5（提交时回传，秒传与普通上传共用）
    pub md5: String,
    /// 分片摘要（提交时回传）
    pub slice_md5: String,
    /// 同名文件是否覆盖（提交时映射为 opertype 3 / 1）
    pub overwrite: bool,
    pub created_at: Instant,
}

#[derive(Default)]
pub struct UploadRegistry {
    sessions: Mutex<HashMap<String, UploadSession>>,
}

impl UploadRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, UploadSession>> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 写入新会话，同时清理已过期会话
    pub fn insert(&self, session: UploadSession) {
        let mut map = self.lock();
        map.retain(|_, s| s.created_at.elapsed() < SESSION_TTL);
        map.insert(session.id.clone(), session);
    }

    /// 取出会话快照（后续分片/提交接口使用）
    #[allow(dead_code)]
    pub fn get(&self, id: &str) -> Option<UploadSession> {
        let map = self.lock();
        map.get(id)
            .filter(|s| s.created_at.elapsed() < SESSION_TTL)
            .cloned()
    }

    /// 移除会话（提交完成或放弃上传时调用）
    #[allow(dead_code)]
    pub fn remove(&self, id: &str) -> Option<UploadSession> {
        self.lock().remove(id)
    }
}
