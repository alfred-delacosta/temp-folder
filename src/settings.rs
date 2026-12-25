use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_TIMER_SECONDS: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeleteMode {
    Trash,
    Permanent,
}

impl DeleteMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "trash" => Some(Self::Trash),
            "permanent" => Some(Self::Permanent),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSettings {
    pub timer_enabled: bool,
    pub timer_seconds: u64,
    pub delete_mode: DeleteMode,
    /// When present, this value overrides the config password until it is cleared.
    /// An empty string means the password was cleared.
    #[serde(default)]
    pub password_override: Option<String>,
    /// When present, this folder overrides `TEMP_DIR` from config.
    #[serde(default)]
    pub temp_dir: Option<String>,
}

impl Default for SavedSettings {
    fn default() -> Self {
        Self {
            timer_enabled: true,
            timer_seconds: DEFAULT_TIMER_SECONDS,
            delete_mode: DeleteMode::Trash,
            password_override: None,
            temp_dir: None,
        }
    }
}

impl SavedSettings {
    pub fn validate(&self) -> Result<(), String> {
        if self.timer_enabled && self.timer_seconds == 0 {
            return Err("timer duration must be greater than zero".into());
        }
        Ok(())
    }
}

pub fn load_saved(path: &Path) -> SavedSettings {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => SavedSettings::default(),
    }
}

pub fn save_saved(path: &Path, settings: &SavedSettings) -> Result<(), String> {
    settings.validate()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let text = serde_json::to_string_pretty(settings).map_err(|err| err.to_string())?;
    fs::write(path, text).map_err(|err| err.to_string())
}

pub fn effective_temp_dir(config_dir: &Path, saved: &SavedSettings) -> PathBuf {
    saved
        .temp_dir
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| config_dir.to_path_buf())
}

pub fn effective_password(config_password: &str, saved: &SavedSettings) -> Option<String> {
    match &saved.password_override {
        Some(value) if value.is_empty() => None,
        Some(value) => Some(value.clone()),
        None => {
            let trimmed = config_password.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn defaults_enable_a_one_day_trash_timer() {
        let settings = SavedSettings::default();
        assert!(settings.timer_enabled);
        assert_eq!(settings.timer_seconds, DEFAULT_TIMER_SECONDS);
        assert_eq!(settings.delete_mode, DeleteMode::Trash);
    }

    #[test]
    fn rejects_a_zero_length_enabled_timer() {
        let settings = SavedSettings {
            timer_enabled: true,
            timer_seconds: 0,
            ..SavedSettings::default()
        };
        assert!(settings.validate().is_err());
    }

    #[test]
    fn saved_password_overrides_config_until_cleared() {
        let mut saved = SavedSettings::default();
        assert_eq!(
            effective_password("from-config", &saved).as_deref(),
            Some("from-config")
        );

        saved.password_override = Some("from-settings".into());
        assert_eq!(
            effective_password("from-config", &saved).as_deref(),
            Some("from-settings")
        );

        saved.password_override = Some(String::new());
        assert_eq!(effective_password("from-config", &saved), None);
    }

    #[test]
    fn saved_temp_dir_overrides_config() {
        let mut saved = SavedSettings::default();
        let config_dir = Path::new("C:\\from-config");
        assert_eq!(effective_temp_dir(config_dir, &saved), config_dir);

        saved.temp_dir = Some("C:\\from-settings".into());
        assert_eq!(
            effective_temp_dir(config_dir, &saved),
            PathBuf::from("C:\\from-settings")
        );
    }

    #[test]
    fn empty_config_password_means_no_password() {
        let saved = SavedSettings::default();
        assert_eq!(effective_password("", &saved), None);
        assert_eq!(effective_password("   ", &saved), None);
    }

    #[test]
    fn round_trip_saved_settings() {
        let dir = env::temp_dir().join(format!("temp-folder-settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let settings = SavedSettings {
            timer_enabled: false,
            timer_seconds: 90,
            delete_mode: DeleteMode::Permanent,
            password_override: Some("secret".into()),
            temp_dir: Some("C:\\managed".into()),
        };
        save_saved(&path, &settings).unwrap();
        assert_eq!(load_saved(&path), settings);
        let _ = fs::remove_dir_all(&dir);
    }
}
