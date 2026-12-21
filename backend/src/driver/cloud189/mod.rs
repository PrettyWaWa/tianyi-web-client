//! 天翼云盘（189CloudPC）驱动 —— 已按 OpenList 驱动源码校准
//!
//! 模块划分：
//! - `types`：上游响应强类型结构体与登录流程状态
//! - `util`：客户端构建、签名、参数提取、URL 规范化等纯函数
//! - `auth`：`AuthProvider` 实现（扫码 / 密码 / 图形验证码 / 短信二次校验）
//! - `api`：`FileDriver` 实现（目录分页、直链）与签名请求
//!
//! 流程：unifyLoginForPC.action 取 lt/reqId → appConf.do 取 paramId
//!       → getUUID.do 取 uuid（二维码内容 = uuid）
//!       → 轮询 qrcodeLoginState.do（0 成功 / -106 待扫 / -11002 已扫 / -11001 过期）
//!       → getSessionForPC.action 换会话（sessionKey/sessionSecret/accessToken）
//! 后续 API 调用：clientSuffix 参数 + HMAC-SHA1 签名头（Date/SessionKey/X-Request-ID/Signature）

mod api;
mod auth;
mod types;
mod util;

#[cfg(test)]
mod tests;

use super::{DriverError, DriverResult};
use crate::session::{persist_session, CloudSession, DeviceStore, SessionStore};
use reqwest::redirect::Policy;
use reqwest::Client;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::task;
use tracing::{debug, info, warn};
use types::{
    AppConfResp, EncryptConfResp, LoginFlows, PasswordLoginCtx, PwdEntry, QrEntry, QrParams,
    SessionResp,
};
use uuid::Uuid;

// ---- 常量（校准自 OpenList drivers/189pc）----
const APP_ID: &str = "9317140619";
const CLIENT_TYPE: &str = "10020";
const QR_CLIENT_TYPE: &str = "1";
const VERSION: &str = "7.2.4.0";
const WEB_URL: &str = "https://cloud.189.cn";
const AUTH_URL: &str = "https://open.e.189.cn";
const API_URL: &str = "https://api.cloud.189.cn";
/// 上传接口独立域名：参数加密 + 签名后以 `params` 查询参数传给上游
const UPLOAD_URL: &str = "https://upload.cloud.189.cn";
const RETURN_URL: &str = "https://m.cloud.189.cn/zhuanti/2020/loginErrorPc/index.html";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/120.0.0.0 Safari/537.36";

// 上游请求超时与登录流程 TTL
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
/// 分片 PUT 到对象存储的超时：单分片可达 10–50 MiB，不能沿用普通接口的 15 秒
const UPLOAD_PART_TIMEOUT: Duration = Duration::from_secs(300);
const FLOW_TTL: Duration = Duration::from_secs(600);

/// 读取上游响应为强类型 JSON；非 2xx 或无法解析时统一归为上游错误
pub(super) async fn parse_json<T: serde::de::DeserializeOwned>(
    res: reqwest::Response,
    what: &str,
) -> DriverResult<T> {
    let status = res.status();
    let text = res.text().await?;
    if !status.is_success() {
        let snippet: String = text.trim().chars().take(120).collect();
        let msg = if snippet.is_empty() {
            format!("{what} 返回 HTTP {}", status.as_u16())
        } else {
            format!("{what} 返回 HTTP {}: {snippet}", status.as_u16())
        };
        warn!(what, status = status.as_u16(), "上游接口返回非成功状态");
        return Err(DriverError::Upstream(msg));
    }
    serde_json::from_str(&text).map_err(|e| {
        warn!(what, error = %e, "上游响应解析失败");
        DriverError::Upstream(format!("{what} 响应解析失败: {e}"))
    })
}

pub struct Cloud189Driver {
    client: Client,
    client_no_redirect: Client,
    store: Arc<RwLock<SessionStore>>,
    device: Arc<Mutex<DeviceStore>>,
    flows: Mutex<LoginFlows>,
    /// 家庭云 ID 缓存：(login_name, family_id)，登录账号变化时失效
    family_id: Mutex<Option<(String, String)>>,
}

impl Cloud189Driver {
    pub fn new(store: Arc<RwLock<SessionStore>>) -> Self {
        Self::with_device_path(store, "data/device.json")
    }

    /// 允许指定设备状态文件路径（测试使用，避免碰到真实 data/ 目录）
    pub fn with_device_path(store: Arc<RwLock<SessionStore>>, device_path: &str) -> Self {
        Self {
            client: util::build_client(None),
            client_no_redirect: util::build_client(Some(Policy::none())),
            store,
            device: Arc::new(Mutex::new(DeviceStore::new(device_path))),
            flows: Mutex::new(LoginFlows::default()),
            family_id: Mutex::new(None),
        }
    }

    pub(super) fn current(&self) -> Option<CloudSession> {
        self.store.read().unwrap().session.clone()
    }

    async fn save_session(&self, s: CloudSession) -> DriverResult<()> {
        let kind = s.kind.clone();
        let account_changed = self
            .current()
            .map(|old| old.login_name != s.login_name)
            .unwrap_or(false);
        if account_changed {
            *self.family_id.lock().unwrap() = None;
        }
        persist_session(&self.store, s)
            .await
            .map_err(|e| DriverError::Internal(e.to_string()))?;
        debug!(%kind, "云盘会话已保存");
        Ok(())
    }

    /// 设备指纹读写放到阻塞线程池，避免在 async 上下文做文件 IO
    async fn user_finger(&self) -> String {
        let device = self.device.clone();
        task::spawn_blocking(move || device.lock().unwrap().user_finger())
            .await
            .unwrap_or_default()
    }

    /// 从响应 Set-Cookie 中保存 DEVICEID（复用可跳过设备二次校验）
    async fn save_device_id_from(&self, res: &reqwest::Response) {
        let mut found: Option<String> = None;
        for v in res.headers().get_all(reqwest::header::SET_COOKIE) {
            if let Ok(s) = v.to_str() {
                if let Some(rest) = s.strip_prefix("DEVICEID=") {
                    let val = rest.split(';').next().unwrap_or("").to_string();
                    if !val.is_empty() {
                        found = Some(val);
                    }
                }
            }
        }
        let Some(val) = found else { return };
        let device = self.device.clone();
        let _ = task::spawn_blocking(move || {
            let mut d = device.lock().unwrap();
            if d.state.device_id != val {
                d.state.device_id = val;
                let state = d.state.clone();
                let _ = d.save(state);
            }
        })
        .await;
    }

    /// 带 DEVICEID 的 logbox 登录请求
    async fn login_post(
        &self,
        url: &str,
        form: &[(&str, &str)],
        lt: &str,
        req_id: &str,
        referer: &str,
    ) -> DriverResult<reqwest::Response> {
        let device_id = self.device.lock().unwrap().state.device_id.clone();
        let mut req = self
            .client
            .post(url)
            .headers(util::parse_headers(
                self.login_headers(lt, req_id, referer).await,
            ))
            .header("Accept", "application/json;charset=UTF-8")
            .form(form);
        if !device_id.is_empty() {
            req = req.header("Cookie", &format!("DEVICEID={device_id}"));
        }
        Ok(req.send().await?)
    }

    /// logbox 公共请求头：REQID / lt / user-finger / Referer
    async fn login_headers(&self, lt: &str, req_id: &str, referer: &str) -> Vec<(String, String)> {
        let finger = self.user_finger().await;
        vec![
            ("REQID".into(), req_id.into()),
            ("lt".into(), lt.into()),
            ("user-finger".into(), finger),
            ("Referer".into(), referer.into()),
        ]
    }

    /// 初始化密码登录上下文：登录参数 + RSA 公钥 + 加密后的账号密码
    async fn init_password_ctx(
        &self,
        username: &str,
        password: &str,
    ) -> DriverResult<PasswordLoginCtx> {
        let (lt, req_id, param_id, referer) = self.init_base_params().await?;
        // RSA 公钥与加密前缀
        let res = self
            .client
            .post(format!("{AUTH_URL}/api/logbox/config/encryptConf.do"))
            .form(&[("appId", APP_ID)])
            .send()
            .await?;
        let json: EncryptConfResp = parse_json(res, "encryptConf").await?;
        let pub_key = json.data.pub_key;
        let pre = json.data.pre;
        if pub_key.is_empty() {
            return Err(DriverError::Upstream("未取到 RSA 公钥".into()));
        }
        let pem = format!("-----BEGIN PUBLIC KEY-----\n{pub_key}\n-----END PUBLIC KEY-----");
        let rsa_username = format!("{pre}{}", util::rsa_encrypt_hex(&pem, username)?);
        let rsa_password = format!("{pre}{}", util::rsa_encrypt_hex(&pem, password)?);
        // captchaToken 只在老登录页内嵌；新页面留空，仅风控触发验证码时才需要
        Ok(PasswordLoginCtx {
            lt,
            req_id,
            param_id,
            referer,
            pre,
            pub_key_pem: pem,
            rsa_username,
            rsa_password,
            captcha_token: String::new(),
            mobile: String::new(),
        })
    }

    /// 第一步：初始化登录基础参数（lt / reqId / paramId / referer）
    async fn init_base_params(&self) -> DriverResult<(String, String, String, String)> {
        let ts = util::timestamp_ms().to_string();
        let res = self
            .client
            .get(format!("{WEB_URL}/api/portal/unifyLoginForPC.action"))
            .query(&[
                ("appId", APP_ID),
                ("clientType", CLIENT_TYPE),
                ("returnURL", RETURN_URL),
                ("timeStamp", ts.as_str()),
            ])
            .send()
            .await?;

        let final_url = res.url().clone();
        let q: HashMap<String, String> = final_url.query_pairs().into_owned().collect();
        let (mut lt, mut req_id) = (
            q.get("lt").cloned().unwrap_or_default(),
            q.get("reqId").cloned().unwrap_or_default(),
        );
        let mut referer = final_url.to_string();
        let body = res.text().await?;

        // 兼容老登录页：参数写在页内变量里
        if lt.is_empty() || req_id.is_empty() {
            lt = util::extract_param(&body, "lt").unwrap_or_default();
            req_id = util::extract_param(&body, "reqId").unwrap_or_default();
            let encrypt_url = util::extract_param(&body, "encryptUrl");
            referer = format!(
                "{AUTH_URL}/api/logbox/separate/web/index.html?appId={}&lt={}&reqId={}",
                util::urlencode(APP_ID),
                util::urlencode(&lt),
                util::urlencode(&req_id)
            );
            if let Some(eu) = encrypt_url {
                referer += &format!("&encryptUrl={}", util::urlencode(&eu));
            }
        }
        if lt.is_empty() || req_id.is_empty() {
            return Err(DriverError::Upstream(
                "登录页参数缺失：未取到 lt/reqId".into(),
            ));
        }

        // paramId：跳转地址上没有时，再问一次 appConf.do
        let mut param_id = q.get("paramId").cloned().unwrap_or_default();
        if param_id.is_empty() {
            let headers = self.login_headers(&lt, &req_id, &referer).await;
            let res = self
                .client
                .post(format!("{AUTH_URL}/api/logbox/oauth2/appConf.do"))
                .headers(util::parse_headers(headers))
                .header("Referer", &referer)
                .form(&[("version", "2.0"), ("appKey", APP_ID)])
                .send()
                .await?;
            let json: AppConfResp = parse_json(res, "appConf.do").await?;
            param_id = json.data.param_id;
            if param_id.is_empty() {
                return Err(DriverError::Upstream(format!(
                    "未取到 paramId: {}",
                    json.msg
                )));
            }
        }
        Ok((lt, req_id, param_id, referer))
    }

    /// 用扫码/密码成功后的 redirectURL 换取会话
    async fn get_session_by_redirect(
        &self,
        kind: &str,
        redirect_url: &str,
    ) -> DriverResult<CloudSession> {
        let mut query = util::client_suffix();
        query.push(("returnType".into(), "JSON".into()));
        query.push(("redirectURL".into(), redirect_url.into()));
        let res = self
            .client
            .post(format!("{API_URL}/getSessionForPC.action"))
            .query(&query)
            .header("X-Request-ID", Uuid::new_v4().to_string())
            .send()
            .await?;
        let json: SessionResp = parse_json(res, "getSessionForPC").await?;
        if json.res_code != 0 {
            warn!(
                kind,
                res_code = json.res_code,
                upstream_msg = %json.res_message,
                "换取云盘会话失败"
            );
            return Err(DriverError::Upstream(format!(
                "换取会话失败: {}",
                json.res_message
            )));
        }
        info!(kind, "云盘会话换取成功");
        Ok(CloudSession {
            kind: kind.into(),
            login_name: json.login_name,
            session_key: json.session_key,
            session_secret: json.session_secret,
            family_session_key: json.family_session_key,
            family_session_secret: json.family_session_secret,
            access_token: json.access_token,
            refresh_token: json.refresh_token,
            updated_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        })
    }

    // ---- 登录流程表（按 login_id 隔离，带 TTL）----

    fn insert_qr_flow(&self, login_id: String, params: QrParams) {
        let mut flows = self.flows.lock().unwrap();
        flows.prune();
        flows.qr.insert(
            login_id,
            QrEntry {
                params,
                created_at: Instant::now(),
            },
        );
    }

    fn qr_params(&self, login_id: &str) -> Option<QrParams> {
        let mut flows = self.flows.lock().unwrap();
        flows.prune();
        flows.qr.get(login_id).map(|e| e.params.clone())
    }

    fn drop_qr_flow(&self, login_id: &str) {
        self.flows.lock().unwrap().qr.remove(login_id);
    }

    fn insert_pwd_flow(&self, login_id: String, ctx: PasswordLoginCtx) {
        let mut flows = self.flows.lock().unwrap();
        flows.prune();
        flows.pwd.insert(
            login_id,
            PwdEntry {
                ctx,
                created_at: Instant::now(),
            },
        );
    }

    fn pwd_ctx(&self, login_id: &str) -> DriverResult<PasswordLoginCtx> {
        let mut flows = self.flows.lock().unwrap();
        flows.prune();
        flows
            .pwd
            .get(login_id)
            .map(|e| e.ctx.clone())
            .ok_or_else(|| DriverError::LoginFlowMissing("登录会话已失效，请重新登录".into()))
    }

    fn update_pwd_ctx(&self, login_id: &str, ctx: PasswordLoginCtx) {
        let mut flows = self.flows.lock().unwrap();
        if let Some(entry) = flows.pwd.get_mut(login_id) {
            entry.ctx = ctx;
        }
    }

    fn drop_pwd_flow(&self, login_id: &str) {
        self.flows.lock().unwrap().pwd.remove(login_id);
    }
}
