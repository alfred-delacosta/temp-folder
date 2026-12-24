use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub temp_dir: PathBuf,
    pub data_dir: PathBuf,
    pub password: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 8787,
            temp_dir: PathBuf::from("./temp"),
            data_dir: PathBuf::from("./data"),
            password: String::new(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("invalid port: {0}")]
    InvalidPort(String),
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
    if let Some(host) = map.get("HOST") {
        if !host.trim().is_empty() {
            config.host = host.trim().to_string();
        }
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
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn loads_settings_config_when_env_is_absent() {
        let dir = write_dir();
        fs::write(
            dir.join("settings.config"),
            "HOST=0.0.0.0\nPORT=9000\nTEMP_DIR=./inbox\nDATA_DIR=./store\nPASSWORD=abc\n",
        )
        .unwrap();
        let config = load_from_dir(&dir).unwrap();
        assert_eq!(config.host, "0.0.0.0");
        assert_eq!(config.port, 9000);
        assert_eq!(config.temp_dir, dir.join("./inbox"));
        assert_eq!(config.data_dir, dir.join("./store"));
        assert_eq!(config.password, "abc");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn env_wins_when_both_files_set_the_same_key() {
        let dir = write_dir();
        fs::write(dir.join("settings.config"), "HOST=10.0.0.2\nPORT=9000\n").unwrap();
        fs::write(dir.join(".env"), "HOST=0.0.0.0\nPORT=8788\n").unwrap();
        let config = load_from_dir(&dir).unwrap();
        assert_eq!(config.host, "0.0.0.0");
        assert_eq!(config.port, 8788);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn invalid_port_is_rejected() {
        assert!(parse_port("abc").is_err());
        assert!(parse_port("0").is_err());
        assert!(parse_port("70000").is_err());
        assert_eq!(parse_port("8787").unwrap(), 8787);
    }
}
