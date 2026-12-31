use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Minimum accepted length for `MCP_TOKEN` when `MCP_AUTH=token`.
pub const MCP_TOKEN_MIN_LEN: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpAuthMode {
    Token,
    None,
}

impl McpAuthMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "token" => Some(Self::Token),
            "none" => Some(Self::None),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Token => "token",
            Self::None => "none",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpConfig {
    /// When false, the MCP listener is not started.
    /// Defaults to true so agents can connect after you set auth.
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub auth: McpAuthMode,
    pub token: String,
}

impl Default for McpConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            host: "127.0.0.1".into(),
            port: 8788,
            auth: McpAuthMode::Token,
            token: String::new(),
        }
    }
}

impl McpConfig {
    /// Validate token requirements when the MCP listener should start.
    pub fn validate_for_listen(&self) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }
        if self.auth == McpAuthMode::Token {
            let token = self.token.trim();
            if token.is_empty() {
                return Err(
                    "MCP_AUTH=token but MCP_TOKEN is empty; set a token of at least 16 characters or set MCP_AUTH=none"
                        .into(),
                );
            }
            if token.len() < MCP_TOKEN_MIN_LEN {
                return Err(format!(
                    "MCP_TOKEN must be at least {MCP_TOKEN_MIN_LEN} characters when MCP_AUTH=token"
                ));
            }
        }
        Ok(())
    }

    pub fn bearer_token(&self) -> Option<&str> {
        match self.auth {
            McpAuthMode::Token => Some(self.token.trim()),
            McpAuthMode::None => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub temp_dir: PathBuf,
    pub data_dir: PathBuf,
    pub password: String,
    pub mcp: McpConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 8787,
            temp_dir: PathBuf::from("./temp"),
            data_dir: PathBuf::from("./data"),
            password: String::new(),
            mcp: McpConfig::default(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("invalid port: {0}")]
    InvalidPort(String),
    #[error("invalid MCP_AUTH: {0} (use token or none)")]
    InvalidMcpAuth(String),
    #[error("invalid MCP_ENABLED: {0}")]
    InvalidBool(String),
    #[error("could not read config: {0}")]
    Io(String),
}

pub fn load_from_dir(dir: &Path) -> Result<AppConfig, ConfigError> {
    let settings_config = read_kv_file(&dir.join("settings.config"))?;
    let env_file = read_kv_file(&dir.join(".env"))?;
    let mut merged = settings_config;
    merged.extend(env_file);
    apply_map(&merged, dir)
}

fn read_kv_file(path: &Path) -> Result<HashMap<String, String>, ConfigError> {
    if !path.exists() {
        return Ok(HashMap::new());
    }
    let text = fs::read_to_string(path).map_err(|err| ConfigError::Io(err.to_string()))?;
    Ok(parse_kv(&text))
}

pub fn parse_kv(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_uppercase();
        let mut value = value.trim().to_string();
        if (value.starts_with('"') && value.ends_with('"') && value.len() >= 2)
            || (value.starts_with('\'') && value.ends_with('\'') && value.len() >= 2)
        {
            value = value[1..value.len() - 1].to_string();
        }
        map.insert(key, value);
    }
    map
}

fn apply_map(map: &HashMap<String, String>, base: &Path) -> Result<AppConfig, ConfigError> {
    let mut config = AppConfig::default();
    if let Some(host) = map.get("HOST")
        && !host.trim().is_empty()
    {
        config.host = host.trim().to_string();
    }
    if let Some(port) = map.get("PORT") {
        config.port = parse_port(port)?;
    }
    if let Some(temp_dir) = map.get("TEMP_DIR") {
        if !temp_dir.trim().is_empty() {
            config.temp_dir = resolve_path(base, temp_dir.trim());
        }
    } else {
        config.temp_dir = resolve_path(base, "./temp");
    }
    if let Some(data_dir) = map.get("DATA_DIR") {
        if !data_dir.trim().is_empty() {
            config.data_dir = resolve_path(base, data_dir.trim());
        }
    } else {
        config.data_dir = resolve_path(base, "./data");
    }
    if let Some(password) = map.get("PASSWORD") {
        config.password = password.clone();
    }

    if let Some(enabled) = map.get("MCP_ENABLED") {
        config.mcp.enabled = parse_bool(enabled)?;
    }
    if let Some(host) = map.get("MCP_HOST")
        && !host.trim().is_empty()
    {
        config.mcp.host = host.trim().to_string();
    }
    if let Some(port) = map.get("MCP_PORT") {
        config.mcp.port = parse_port(port)?;
    }
    if let Some(auth) = map.get("MCP_AUTH") {
        config.mcp.auth =
            McpAuthMode::parse(auth).ok_or_else(|| ConfigError::InvalidMcpAuth(auth.clone()))?;
    }
    if let Some(token) = map.get("MCP_TOKEN") {
        config.mcp.token = token.clone();
    }
    Ok(config)
}

pub fn parse_port(value: &str) -> Result<u16, ConfigError> {
    let parsed: u16 = value
        .trim()
        .parse()
        .map_err(|_| ConfigError::InvalidPort(value.to_string()))?;
    if parsed == 0 {
        return Err(ConfigError::InvalidPort(value.to_string()));
    }
    Ok(parsed)
}

pub fn parse_bool(value: &str) -> Result<bool, ConfigError> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(true),
        "0" | "false" | "no" | "off" => Ok(false),
        _ => Err(ConfigError::InvalidBool(value.to_string())),
    }
}

fn resolve_path(base: &Path, value: &str) -> PathBuf {
    let path = PathBuf::from(value);
    if path.is_absolute() {
        path
    } else {
        let joined = base.join(path);
        joined.components().collect()
    }
}

pub fn load() -> Result<AppConfig, ConfigError> {
    let dir = env::current_dir().map_err(|err| ConfigError::Io(err.to_string()))?;
    load_from_dir(&dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write_dir() -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "temp-folder-config-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_files_fall_back_to_defaults() {
        let dir = write_dir();
        let config = load_from_dir(&dir).unwrap();
        assert_eq!(config.host, "127.0.0.1");
        assert_eq!(config.port, 8787);
        assert_eq!(config.temp_dir, dir.join("./temp"));
        assert_eq!(config.data_dir, dir.join("./data"));
        assert!(config.password.is_empty());
        assert!(config.mcp.enabled);
        assert_eq!(config.mcp.host, "127.0.0.1");
        assert_eq!(config.mcp.port, 8788);
        assert_eq!(config.mcp.auth, McpAuthMode::Token);
        assert!(config.mcp.token.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn loads_settings_config_when_env_is_absent() {
        let dir = write_dir();
        fs::write(
            dir.join("settings.config"),
            "HOST=0.0.0.0\nPORT=9000\nTEMP_DIR=./inbox\nDATA_DIR=./store\nPASSWORD=abc\nMCP_ENABLED=false\nMCP_HOST=0.0.0.0\nMCP_PORT=9999\nMCP_AUTH=none\nMCP_TOKEN=unused\n",
        )
        .unwrap();
        let config = load_from_dir(&dir).unwrap();
        assert_eq!(config.host, "0.0.0.0");
        assert_eq!(config.port, 9000);
        assert_eq!(config.temp_dir, dir.join("./inbox"));
        assert_eq!(config.data_dir, dir.join("./store"));
        assert_eq!(config.password, "abc");
        assert!(!config.mcp.enabled);
        assert_eq!(config.mcp.host, "0.0.0.0");
        assert_eq!(config.mcp.port, 9999);
        assert_eq!(config.mcp.auth, McpAuthMode::None);
        assert_eq!(config.mcp.token, "unused");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn env_wins_when_both_files_set_the_same_key() {
        let dir = write_dir();
        fs::write(
            dir.join("settings.config"),
            "HOST=10.0.0.2\nPORT=9000\nMCP_PORT=1111\nMCP_AUTH=none\n",
        )
        .unwrap();
        fs::write(
            dir.join(".env"),
            "HOST=0.0.0.0\nPORT=8788\nMCP_PORT=2222\nMCP_AUTH=token\nMCP_TOKEN=sixteen-chars!!!\n",
        )
        .unwrap();
        let config = load_from_dir(&dir).unwrap();
        assert_eq!(config.host, "0.0.0.0");
        assert_eq!(config.port, 8788);
        assert_eq!(config.mcp.port, 2222);
        assert_eq!(config.mcp.auth, McpAuthMode::Token);
        assert_eq!(config.mcp.token, "sixteen-chars!!!");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn invalid_port_is_rejected() {
        assert!(parse_port("abc").is_err());
        assert!(parse_port("0").is_err());
        assert!(parse_port("70000").is_err());
        assert_eq!(parse_port("8787").unwrap(), 8787);
    }

    #[test]
    fn invalid_mcp_auth_is_rejected() {
        let dir = write_dir();
        fs::write(dir.join(".env"), "MCP_AUTH=basic\n").unwrap();
        assert!(load_from_dir(&dir).is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn token_auth_requires_a_long_enough_token_to_listen() {
        let mut mcp = McpConfig::default();
        assert!(mcp.validate_for_listen().is_err());
        mcp.token = "short".into();
        assert!(mcp.validate_for_listen().is_err());
        mcp.token = "sixteen-chars!!!".into();
        assert!(mcp.validate_for_listen().is_ok());
        mcp.auth = McpAuthMode::None;
        mcp.token.clear();
        assert!(mcp.validate_for_listen().is_ok());
        mcp.enabled = false;
        mcp.auth = McpAuthMode::Token;
        assert!(mcp.validate_for_listen().is_ok());
    }
}
