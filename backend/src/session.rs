use anyhow::Result;
use std::sync::{Arc, RwLock};
use tokio::task;

/// 只允许当前用户读写的落盘（会话/设备凭据/音乐服务器设置等敏感文件）
/// Unix 上显式设 0600；Windows 上继承用户目录 ACL
pub(crate) fn write_private(path: &str, contents: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    file.write_all(contents.as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // 已存在的旧文件也收紧权限
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// 云盘会话：保存登录后拿到的 sessionKey / token
/// 字段对照 OpenList 189pc AppSessionResp
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CloudSession {
    /// "qr" | "password"
    pub kind: String,
    pub login_name: String,
    // 个人云
    pub session_key: String,
    pub session_secret: String,
    // 家庭云
    pub family_session_key: String,
    pub family_session_secret: String,
    // token
    pub access_token: String,
    pub refresh_token: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct DeviceState {
    /// 设备指纹，持久化以避免重复触发风控
    pub user_finger: String,
    /// 服务端下发的设备标识（DEVICEID cookie），复用可跳过二次校验
    pub device_id: String,
}

pub struct SessionStore {
    path: String,
    pub session: Option<CloudSession>,
}

impl SessionStore {
    pub fn new(path: &str) -> Self {
        let session = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok());
        Self {
            path: path.into(),
            session,
        }
    }

    pub fn save(&mut self, s: CloudSession) -> Result<()> {
        self.session = Some(s);
        if let Some(cur) = &self.session {
            write_private(&self.path, &serde_json::to_string_pretty(cur)?)?;
        }
        Ok(())
    }

    pub fn clear(&mut self) -> Result<()> {
        self.session = None;
        let _ = std::fs::remove_file(&self.path);
        Ok(())
    }
}

/// 在阻塞线程池中持久化会话，避免在 async handler 里直接做同步文件 IO
pub async fn persist_session(store: &Arc<RwLock<SessionStore>>, s: CloudSession) -> Result<()> {
    let store = store.clone();
    task::spawn_blocking(move || store.write().unwrap().save(s))
        .await
        .map_err(|e| anyhow::anyhow!("保存会话任务失败: {e}"))?
}

/// 在阻塞线程池中清除会话（退出登录）
pub async fn clear_session(store: &Arc<RwLock<SessionStore>>) -> Result<()> {
    let store = store.clone();
    task::spawn_blocking(move || store.write().unwrap().clear())
        .await
        .map_err(|e| anyhow::anyhow!("清除会话任务失败: {e}"))?
}

/// 设备状态（指纹 / DEVICEID），独立于会话持久化
pub struct DeviceStore {
    path: String,
    pub state: DeviceState,
}

impl DeviceStore {
    pub fn new(path: &str) -> Self {
        let state = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self {
            path: path.into(),
            state,
        }
    }

    pub fn save(&mut self, s: DeviceState) -> Result<()> {
        self.state = s;
        write_private(&self.path, &serde_json::to_string_pretty(&self.state)?)?;
        Ok(())
    }

    pub fn user_finger(&mut self) -> String {
        if self.state.user_finger.is_empty() {
            self.state.user_finger = format!(
                "{}",
                rand::Rng::gen_range(&mut rand::thread_rng(), 1e9 as u64..1e10 as u64)
            );
            let _ = self.save(self.state.clone());
        }
        self.state.user_finger.clone()
    }
}
