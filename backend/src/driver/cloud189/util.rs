//! 纯函数与小工具：HTTP 客户端、签名、参数提取、URL 规范化
use super::super::{DriverError, DriverResult};
use super::{CONNECT_TIMEOUT, REQUEST_TIMEOUT, UA, VERSION};
use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockEncrypt, KeyInit};
use aes::Aes128;
use hmac::{Hmac, Mac};
use rand::Rng;
use rand_core::OsRng;
use reqwest::redirect::Policy;
use reqwest::Client;
use rsa::pkcs8::DecodePublicKey;
use rsa::{Pkcs1v15Encrypt, RsaPublicKey};
use sha1::Sha1;
use std::collections::BTreeMap;

pub(super) fn build_client(redirect_policy: Option<Policy>) -> Client {
    let mut builder = Client::builder()
        .user_agent(UA)
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT);
    builder = match redirect_policy {
        Some(p) => builder.redirect(p),
        None => builder.cookie_store(true),
    };
    builder.build().unwrap_or_else(|_| Client::new())
}

pub(super) fn timestamp_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub(super) fn http_date() -> String {
    chrono::Utc::now()
        .format("%a, %d %b %Y %H:%M:%S GMT")
        .to_string()
}

/// formatDate：登录页使用的日期格式
pub(super) fn login_date() -> String {
    chrono::Utc::now()
        .format("%Y-%m-%d%H:%M:%S%.3f")
        .to_string()
}

/// clientSuffix：所有 API 请求都要附加的查询参数
pub(super) fn client_suffix() -> Vec<(String, String)> {
    let mut r = rand::thread_rng();
    vec![
        ("clientType".into(), "TELEPC".into()),
        ("version".into(), VERSION.into()),
        ("channelId".into(), "web_cloud.189.cn".into()),
        (
            "rand".into(),
            format!(
                "{}_{}",
                r.gen_range(0..100000u64),
                r.gen_range(0..10000000000u64)
            ),
        ),
    ]
}

pub(super) fn hmac_sha1_hex_upper(secret: &str, data: &str) -> String {
    let mut mac =
        <Hmac<Sha1> as Mac>::new_from_slice(secret.as_bytes()).expect("HMAC 支持任意长度密钥");
    mac.update(data.as_bytes());
    hex::encode_upper(mac.finalize().into_bytes())
}

/// 签名串里的 RequestURI：只取 URL 的 path 部分
pub(super) fn url_path_of(full_url: &str) -> String {
    let rest = full_url
        .split_once("://")
        .map(|(_, r)| r)
        .unwrap_or(full_url);
    let after_host = rest.split_once('/').map(|(_, p)| p).unwrap_or("");
    let path = after_host.split(['?', '#']).next().unwrap_or("");
    format!("/{path}")
}

/// 请求签名：`SessionKey=..&Operate=GET|POST&RequestURI=..&Date=..` 的 HMAC-SHA1
pub(super) fn sign_request(
    session_key: &str,
    session_secret: &str,
    method: &str,
    url: &str,
    date: &str,
) -> String {
    let sig_data = format!(
        "SessionKey={session_key}&Operate={method}&RequestURI={}&Date={date}",
        url_path_of(url)
    );
    hmac_sha1_hex_upper(session_secret, &sig_data)
}

/// GET 请求签名
pub(super) fn sign_get(session_key: &str, session_secret: &str, url: &str, date: &str) -> String {
    sign_request(session_key, session_secret, "GET", url, date)
}

/// POST 请求签名
pub(super) fn sign_post(session_key: &str, session_secret: &str, url: &str, date: &str) -> String {
    sign_request(session_key, session_secret, "POST", url, date)
}

/// 带加密参数的上传接口签名：签名串末尾追加 `&params=<密文 hex>`
/// （校准自 OpenList 189pc SignatureHeader / request）
pub(super) fn sign_request_with_params(
    session_key: &str,
    session_secret: &str,
    method: &str,
    url: &str,
    date: &str,
    params_hex: &str,
) -> String {
    let mut sig_data = format!(
        "SessionKey={session_key}&Operate={method}&RequestURI={}&Date={date}",
        url_path_of(url)
    );
    if !params_hex.is_empty() {
        sig_data.push_str("&params=");
        sig_data.push_str(params_hex);
    }
    hmac_sha1_hex_upper(session_secret, &sig_data)
}

/// AES-128-ECB + PKCS#7 加密并输出大写 hex：上传接口（upload.cloud.189.cn）
/// 要求把所有业务参数按 key 排序拼成 `k=v&k=v` 后整体加密放进 `params` 查询参数。
pub(super) fn aes_ecb_pkcs7_hex(data: &str, key: &str) -> DriverResult<String> {
    let key_bytes = key.as_bytes();
    if key_bytes.len() < 16 {
        return Err(DriverError::Internal(
            "会话密钥长度不足，无法加密上传参数".into(),
        ));
    }
    let cipher = Aes128::new_from_slice(&key_bytes[..16])
        .map_err(|e| DriverError::Internal(format!("AES 密钥初始化失败: {e}")))?;
    let mut buf = data.as_bytes().to_vec();
    let pad = 16 - (buf.len() % 16);
    buf.resize(buf.len() + pad, pad as u8);
    let mut out = Vec::with_capacity(buf.len());
    for chunk in buf.as_chunks::<16>().0 {
        let mut block = GenericArray::clone_from_slice(chunk);
        cipher.encrypt_block(&mut block);
        out.extend_from_slice(&block);
    }
    Ok(hex::encode_upper(out))
}

/// 解析分片上传地址返回的 `requestHeader`（形如
/// `Content-Type=application/octet-stream&Authorization=AWS key:sig&Content-MD5=xx==&Date=...&x-amz-limit=rate=12800`）。
///
/// 上游返回的是明文而不是 URL 编码：值里可能含 `+`、`/`、`=`（Base64）与空格（Date），
/// 所以不能做 URL 解码（否则 `+` 会变成空格导致 Content-MD5 校验失败），只按 `&` 分段、首个 `=` 切分。
pub(super) fn parse_part_headers(raw: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for pair in raw.split('&') {
        let pair = pair.trim();
        if pair.is_empty() {
            continue;
        }
        if let Some((k, v)) = pair.split_once('=') {
            let k = k.trim();
            if !k.is_empty() {
                out.insert(k.to_string(), v.trim().to_string());
            }
        }
    }
    out
}

/// 从 HTML/文本中提取 `name = "value"` 形式的登录参数
pub(super) fn extract_param(body: &str, name: &str) -> Option<String> {
    // 匹配 `lt = "xxx"` / `paramId = "xxx"`（等号两侧允许空格）
    let needle = format!("{name} = \"");
    let idx = body.find(&needle)?;
    let start = idx + needle.len();
    let end = body[start..].find('"')? + start;
    Some(body[start..end].to_string())
}

/// 取扩展名（小写）；无扩展名返回空串，而不是把整个文件名当成扩展名
pub(super) fn extension_of(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, ext)| ext.to_lowercase())
        .unwrap_or_default()
}

/// 清理上游返回的下载地址：反转义 HTML 实体并把 http 升级为 https
pub(super) fn normalize_download_url(raw: &str) -> String {
    let url = raw.replace("&amp;", "&");
    match url.strip_prefix("http://") {
        Some(rest) => format!("https://{rest}"),
        None => url,
    }
}

pub(super) fn rsa_encrypt_hex(pem: &str, data: &str) -> DriverResult<String> {
    let key = RsaPublicKey::from_public_key_pem(pem)
        .map_err(|e| DriverError::Internal(format!("RSA 公钥解析失败: {e}")))?;
    let enc = key
        .encrypt(&mut OsRng, Pkcs1v15Encrypt, data.as_bytes())
        .map_err(|e| DriverError::Internal(format!("RSA 加密失败: {e}")))?;
    Ok(hex::encode_upper(enc))
}

pub(super) fn parse_headers(headers: Vec<(String, String)>) -> reqwest::header::HeaderMap {
    let mut map = reqwest::header::HeaderMap::new();
    for (k, v) in headers {
        if let (Ok(k), Ok(v)) = (
            reqwest::header::HeaderName::from_bytes(k.as_bytes()),
            reqwest::header::HeaderValue::from_str(&v),
        ) {
            map.insert(k, v);
        }
    }
    map
}

pub(super) fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
