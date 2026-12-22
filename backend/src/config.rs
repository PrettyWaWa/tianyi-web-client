use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// 当前配置结构版本；结构发生不兼容变化时需要递增并补迁移逻辑
pub const CONFIG_VERSION: u32 = 1;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AppConfig {
    /// 配置结构版本；旧文件缺省按 1 处理
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default = "default_port")]
    pub port: u16,
    /// auto / cloud189：始终使用天翼云盘真实驱动；mock 仅用于测试或显式调试
    #[serde(default = "default_driver")]
    pub driver: String,
    /// 容量展示口径：auto（按上游数据自动判断是否存储融合）/ merged（强制按融合池）/ split（强制分项）
    #[serde(default = "default_capacity_mode")]
    pub capacity_mode: String,
    /// 服务监听地址（IPv4/IPv6 字面量）；默认仅回环，配置为 0.0.0.0 等地址会暴露到局域网
    #[serde(default = "default_host")]
    pub host: String,
}

fn default_version() -> u32 {
    CONFIG_VERSION
}
fn default_port() -> u16 {
    8090
}
fn default_driver() -> String {
    "auto".into()
}
fn default_capacity_mode() -> String {
    "auto".into()
}
fn default_host() -> String {
    "127.0.0.1".into()
}

impl Default for AppConfig {
    fn default() -> Self {
        AppConfig {
            version: default_version(),
            port: default_port(),
            driver: default_driver(),
            capacity_mode: default_capacity_mode(),
            host: default_host(),
        }
    }
}

impl AppConfig {
    /// 读取配置；文件不存在时创建默认配置（必要时创建父目录）。
    ///
    /// 文件存在但读取或解析失败时返回明确错误，绝不静默回退默认值，也不覆盖原文件。
    pub fn load_or_create(path: &str) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let cfg: AppConfig = serde_json::from_str(&text).map_err(|e| {
                    anyhow!(
                        "配置文件 {path} 解析失败：{e}；请修正 JSON 内容，或删除该文件以重新生成默认配置"
                    )
                })?;
                cfg.validate(path)?;
                Ok(cfg)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let cfg = AppConfig::default();
                if let Some(parent) = Path::new(path).parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent)
                            .with_context(|| format!("创建配置目录 {} 失败", parent.display()))?;
                    }
                }
                let body = serde_json::to_string_pretty(&cfg)
                    .with_context(|| format!("序列化默认配置 {path} 失败"))?;
                std::fs::write(path, body).with_context(|| format!("写入默认配置 {path} 失败"))?;
                Ok(cfg)
            }
            Err(e) => Err(anyhow!("读取配置文件 {path} 失败：{e}")),
        }
    }

    fn validate(&self, path: &str) -> Result<()> {
        if self.version != CONFIG_VERSION {
            bail!(
                "配置文件 {path} 中 version={} 不受支持（当前仅支持 {}）",
                self.version,
                CONFIG_VERSION
            );
        }
        if self.port == 0 {
            bail!("配置文件 {path} 中 port 不能为 0");
        }
        match self.driver.as_str() {
            "auto" | "mock" | "cloud189" => {}
            other => {
                bail!("配置文件 {path} 中 driver={other:?} 非法，可选值：auto、mock、cloud189")
            }
        }
        match self.capacity_mode.as_str() {
            "auto" | "merged" | "split" => Ok(()),
            other => bail!(
                "配置文件 {path} 中 capacity_mode={other:?} 非法，可选值：auto、merged、split"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            let dir =
                std::env::temp_dir().join(format!("tianyi-config-test-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn join(&self, name: &str) -> String {
            self.0.join(name).to_string_lossy().into_owned()
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn host_defaults_to_loopback_for_legacy_and_empty_configs() {
        // 旧配置无 host 字段、空对象反序列化，均回退默认回环地址
        let cfg: AppConfig = serde_json::from_str(r#"{"port": 9001}"#).unwrap();
        assert_eq!(cfg.host, "127.0.0.1");
        let cfg: AppConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(cfg.host, "127.0.0.1");
        let cfg = AppConfig::default();
        assert_eq!(cfg.host, "127.0.0.1");

        // 显式配置生效
        let cfg: AppConfig = serde_json::from_str(r#"{"port": 8090, "host": "0.0.0.0"}"#).unwrap();
        assert_eq!(cfg.host, "0.0.0.0");
    }

    #[test]
    fn missing_file_creates_parent_dir_and_default_config() {
        let dir = TempDir::new();
        let path = dir.join("nested/data/config.json");

        let cfg = AppConfig::load_or_create(&path).unwrap();
        assert_eq!(cfg.version, CONFIG_VERSION);
        assert_eq!(cfg.port, 8090);
        assert_eq!(cfg.driver, "auto");
        assert_eq!(cfg.capacity_mode, "auto");

        // 默认配置已落盘（含 version）且可再次读取
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(raw.contains("\"version\": 1"), "{raw}");
        assert!(raw.contains("\"capacity_mode\": \"auto\""), "{raw}");
        let saved: AppConfig = serde_json::from_str(&raw).unwrap();
        assert_eq!(saved.version, CONFIG_VERSION);
        assert_eq!(saved.port, 8090);
        assert_eq!(saved.driver, "auto");
        assert_eq!(saved.capacity_mode, "auto");
    }

    #[test]
    fn valid_config_is_loaded_without_overwriting() {
        let dir = TempDir::new();
        let path = dir.join("config.json");
        let original = "{\n  \"version\": 1,\n  \"port\": 9123,\n  \"driver\": \"mock\"\n}\n";
        std::fs::write(&path, original).unwrap();

        let cfg = AppConfig::load_or_create(&path).unwrap();
        assert_eq!(cfg.version, CONFIG_VERSION);
        assert_eq!(cfg.port, 9123);
        assert_eq!(cfg.driver, "mock");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    }

    #[test]
    fn legacy_config_without_version_defaults_to_current_version() {
        let dir = TempDir::new();
        let path = dir.join("config.json");
        let legacy = r#"{"port": 9001}"#;
        std::fs::write(&path, legacy).unwrap();

        let cfg = AppConfig::load_or_create(&path).unwrap();
        assert_eq!(cfg.version, CONFIG_VERSION);
        assert_eq!(cfg.port, 9001);
        assert_eq!(cfg.driver, "auto");
        assert_eq!(cfg.capacity_mode, "auto");
        // 加载过程不擅自重写旧文件
        assert_eq!(std::fs::read_to_string(&path).unwrap(), legacy);
    }

    #[test]
    fn unsupported_version_returns_error_and_keeps_file() {
        let dir = TempDir::new();
        let path = dir.join("config.json");
        for version in [0, CONFIG_VERSION + 1, 999] {
            let body = format!(r#"{{"version": {version}, "port": 8090, "driver": "mock"}}"#);
            std::fs::write(&path, &body).unwrap();

            let err = AppConfig::load_or_create(&path).unwrap_err().to_string();
            assert!(err.contains("version="), "{err}");
            assert!(err.contains("不受支持"), "{err}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), body);
        }
    }

    #[test]
    fn malformed_json_returns_error_and_keeps_file_intact() {
        let dir = TempDir::new();
        let path = dir.join("config.json");
        let broken = r#"{"port": 8090, "driver": "#;
        std::fs::write(&path, broken).unwrap();

        let err = AppConfig::load_or_create(&path).unwrap_err().to_string();
        assert!(err.contains("解析失败"), "{err}");
        assert!(err.contains("config.json"), "{err}");
        // 解析失败不得静默回退，也不得覆盖用户原文件
        assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
    }

    #[test]
    fn wrong_field_type_returns_error() {
        let dir = TempDir::new();
        let path = dir.join("config.json");
        std::fs::write(&path, r#"{"port": "8090", "driver": "mock"}"#).unwrap();

        let err = AppConfig::load_or_create(&path).unwrap_err().to_string();
        assert!(err.contains("解析失败"), "{err}");
    }

    #[test]
    fn invalid_values_return_error_without_overwrite() {
        let dir = TempDir::new();
        let path = dir.join("config.json");
        for body in [
            r#"{"version": 1, "port": 0, "driver": "mock"}"#,
            r#"{"version": 1, "port": 8090, "driver": "cloud99"}"#,
            r#"{"version": 1, "port": 8090, "driver": "mock", "capacity_mode": "fused"}"#,
        ] {
            std::fs::write(&path, body).unwrap();
            let err = AppConfig::load_or_create(&path).unwrap_err().to_string();
            assert!(err.contains("配置") && err.contains("config.json"), "{err}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), body);
        }
    }

    #[test]
    fn unreadable_path_returns_error_instead_of_creating_default() {
        let dir = TempDir::new();
        // 配置路径是目录而非文件：读取失败不应被当成“文件不存在”去覆盖
        let path = dir.join("as-dir");
        std::fs::create_dir_all(&path).unwrap();

        let err = AppConfig::load_or_create(&path).unwrap_err().to_string();
        assert!(err.contains("读取配置文件"), "{err}");
        assert!(Path::new(&path).is_dir());
    }

    #[test]
    fn path_below_regular_file_returns_error_without_silent_fallback() {
        let dir = TempDir::new();
        // blocker 是普通文件，不能在其下创建配置
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, "x").unwrap();
        let path = dir.join("blocker/config.json");

        let err = AppConfig::load_or_create(&path).unwrap_err().to_string();
        // Windows 读取时返回 NotFound，随后在创建目录时失败；Unix 读取直接返回 ENOTDIR。
        // 两种平台都必须显式失败、保留原文件，且不能静默回退默认值。
        assert!(err.contains("blocker"), "{err}");
        assert!(
            err.contains("创建配置目录") || err.contains("读取配置文件"),
            "{err}"
        );
        assert_eq!(std::fs::read_to_string(&blocker).unwrap(), "x");
        assert!(!Path::new(&path).exists());
    }
}
