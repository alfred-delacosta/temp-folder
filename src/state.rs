use crate::actions::{FileAction, resolve_action_path};
use crate::auth::password_required;
use crate::clock::Clock;
use crate::config::AppConfig;
use crate::deleter::Deleter;
use crate::index::{FileIndex, save_index};
use crate::opener::Opener;
#[cfg(test)]
use crate::opener::RecordingOpener;
use crate::paths::{PathError, normalize_relative, resolve_inside};
use crate::scan::list_relative_files;
use crate::settings::{DeleteMode, SavedSettings, effective_password};
use crate::sweeper::due_files;
use crate::timer::{expires_at, remaining_seconds};
use crate::upload::destination_name;
use base64::Engine;
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

/// Hard cap for file bytes returned through MCP `download_file`.
pub const MCP_DOWNLOAD_MAX_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Clone)]
pub struct AppState {
    pub config: AppConfig,
    pub temp_dir: Arc<Mutex<PathBuf>>,
    pub settings: Arc<Mutex<SavedSettings>>,
    pub index: Arc<Mutex<FileIndex>>,
    pub sessions: Arc<Mutex<HashSet<String>>>,
    pub events: broadcast::Sender<String>,
    pub deleter: Arc<dyn Deleter>,
    pub opener: Arc<dyn Opener>,
    pub clock: Arc<dyn Clock>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FileEntry {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub entered_at: i64,
    pub expires_at: Option<i64>,
    pub remaining_seconds: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ListedFiles {
    pub files: Vec<FileEntry>,
    pub timer_enabled: bool,
    pub delete_mode: DeleteMode,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ContentEncoding {
    Text,
    Base64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DownloadedFile {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub encoding: ContentEncoding,
    pub content: String,
    pub mime: String,
}

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum OpsError {
    #[error("{0}")]
    Message(String),
    #[error(transparent)]
    Path(#[from] PathError),
}

impl OpsError {
    pub fn message(text: impl Into<String>) -> Self {
        Self::Message(text.into())
    }
}

impl AppState {
    pub fn settings_path(&self) -> PathBuf {
        self.config.data_dir.join("settings.json")
    }

    pub fn index_path(&self) -> PathBuf {
        self.config.data_dir.join("index.json")
    }

    pub fn current_password(&self) -> Option<String> {
        let saved = self.settings.lock().expect("settings lock");
        effective_password(&self.config.password, &saved)
    }

    pub fn temp_dir(&self) -> PathBuf {
        self.temp_dir.lock().expect("temp dir lock").clone()
    }

    pub fn set_temp_dir(&self, path: PathBuf) -> Result<(), String> {
        fs::create_dir_all(&path).map_err(|err| err.to_string())?;
        *self.temp_dir.lock().expect("temp dir lock") = path;
        self.index.lock().expect("index lock").files.clear();
        self.rescan();
        Ok(())
    }

    pub fn persist_index(&self, index: &FileIndex) {
        if let Err(err) = save_index(&self.index_path(), index) {
            tracing::warn!("could not save index: {err}");
        }
    }

    pub fn publish(&self, kind: &str) {
        let _ = self.events.send(kind.to_string());
    }

    pub fn rescan(&self) {
        let now = self.clock.now_unix();
        let on_disk = list_relative_files(&self.temp_dir());
        let mut index = self.index.lock().expect("index lock");
        let before = index.clone();
        index.sync_with_disk(&on_disk, now);
        if *index != before {
            self.persist_index(&index);
            drop(index);
            self.publish("files");
        }
    }

    pub fn sweep(&self) {
        let now = self.clock.now_unix();
        let settings = self.settings.lock().expect("settings lock").clone();
        let due = {
            let index = self.index.lock().expect("index lock");
            due_files(&index, &settings, now)
        };
        if due.is_empty() {
            return;
        }
        for item in due {
            if let Ok(path) = resolve_action_path(&self.temp_dir(), &item.path, FileAction::Delete)
            {
                if path.exists()
                    && let Err(err) = self.deleter.delete(&path, item.mode)
                {
                    tracing::warn!("could not delete {}: {err}", item.path);
                    continue;
                }
                let mut index = self.index.lock().expect("index lock");
                index.forget(&item.path);
                self.persist_index(&index);
            }
        }
        self.publish("files");
    }

    pub fn list_file_entries(&self) -> ListedFiles {
        self.rescan();
        let settings = self.settings.lock().expect("settings lock").clone();
        let index = self.index.lock().expect("index lock").clone();
        let now = self.clock.now_unix();
        let mut files = Vec::new();
        for (path, entered_at) in index.files {
            let absolute = self
                .temp_dir()
                .join(path.replace('/', std::path::MAIN_SEPARATOR_STR));
            let size = fs::metadata(&absolute).map(|meta| meta.len()).unwrap_or(0);
            let name = path.rsplit('/').next().unwrap_or(&path).to_string();
            files.push(FileEntry {
                path: path.clone(),
                name,
                size,
                entered_at,
                expires_at: expires_at(entered_at, settings.timer_enabled, settings.timer_seconds),
                remaining_seconds: remaining_seconds(
                    entered_at,
                    settings.timer_enabled,
                    settings.timer_seconds,
                    now,
                ),
            });
        }
        ListedFiles {
            files,
            timer_enabled: settings.timer_enabled,
            delete_mode: settings.delete_mode,
        }
    }

    pub fn upload_bytes(
        &self,
        file_name: &str,
        bytes: &[u8],
        folder: Option<&str>,
    ) -> Result<String, OpsError> {
        let temp_dir = self.temp_dir();
        fs::create_dir_all(&temp_dir).map_err(|err| OpsError::message(err.to_string()))?;

        let parent = match folder.map(str::trim).filter(|value| !value.is_empty()) {
            Some(relative) => {
                let parent = resolve_inside(&temp_dir, relative)?;
                fs::create_dir_all(&parent).map_err(|err| OpsError::message(err.to_string()))?;
                parent
            }
            None => temp_dir.clone(),
        };

        let name = destination_name(&parent, file_name)
            .map_err(|err| OpsError::message(err.to_string()))?;
        let destination = parent.join(&name);
        fs::write(&destination, bytes).map_err(|err| OpsError::message(err.to_string()))?;

        let relative = match folder.map(str::trim).filter(|value| !value.is_empty()) {
            Some(relative) => {
                let folder_part = normalize_relative(relative)?;
                format!("{folder_part}/{name}")
            }
            None => normalize_relative(&name).unwrap_or(name),
        };

        let now = self.clock.now_unix();
        let mut index = self.index.lock().expect("index lock");
        index.record_sighting(&relative, now);
        self.persist_index(&index);
        drop(index);
        self.publish("files");
        Ok(relative)
    }

    pub fn download_bytes(&self, relative: &str) -> Result<DownloadedFile, OpsError> {
        let path = resolve_action_path(&self.temp_dir(), relative, FileAction::Download)?;
        if !path.is_file() {
            return Err(OpsError::message("file not found"));
        }
        let meta = fs::metadata(&path).map_err(|err| OpsError::message(err.to_string()))?;
        if meta.len() > MCP_DOWNLOAD_MAX_BYTES {
            return Err(OpsError::message(format!(
                "file is {} bytes; MCP download is limited to {} bytes",
                meta.len(),
                MCP_DOWNLOAD_MAX_BYTES
            )));
        }
        let bytes = fs::read(&path).map_err(|_| OpsError::message("file not found"))?;
        let name = path
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|| "download".into());
        let mime = mime_guess::from_path(&path)
            .first_or_octet_stream()
            .essence_str()
            .to_string();
        let (encoding, content) = encode_file_content(&bytes);
        let normalized = normalize_relative(relative).unwrap_or_else(|_| relative.to_string());
        Ok(DownloadedFile {
            path: normalized,
            name,
            size: bytes.len() as u64,
            encoding,
            content,
            mime,
        })
    }

    pub fn delete_relative(
        &self,
        relative: &str,
        mode: Option<DeleteMode>,
    ) -> Result<(), OpsError> {
        let path = resolve_action_path(&self.temp_dir(), relative, FileAction::Delete)?;
        if !path.is_file() {
            return Err(OpsError::message("file not found"));
        }
        let mode = mode.unwrap_or_else(|| self.settings.lock().expect("settings lock").delete_mode);
        self.deleter
            .delete(&path, mode)
            .map_err(OpsError::message)?;
        let mut index = self.index.lock().expect("index lock");
        if let Ok(normalized) = normalize_relative(relative) {
            index.forget(&normalized);
            self.persist_index(&index);
        }
        drop(index);
        self.publish("files");
        Ok(())
    }

    pub fn open_relative(&self, relative: &str) -> Result<(), OpsError> {
        let path = resolve_action_path(&self.temp_dir(), relative, FileAction::Open)?;
        if !path.is_file() {
            return Err(OpsError::message("file not found"));
        }
        self.opener.open_file(&path).map_err(OpsError::message)
    }

    pub fn reveal_relative(&self, relative: &str) -> Result<(), OpsError> {
        let path = resolve_action_path(&self.temp_dir(), relative, FileAction::Reveal)?;
        if !path.is_file() {
            return Err(OpsError::message("file not found"));
        }
        self.opener.reveal_file(&path).map_err(OpsError::message)
    }

    pub fn password_is_required(&self) -> bool {
        password_required(self.current_password().as_deref())
    }
}

pub fn encode_file_content(bytes: &[u8]) -> (ContentEncoding, String) {
    match std::str::from_utf8(bytes) {
        Ok(text) if !text.chars().any(|ch| ch == '\0') => (ContentEncoding::Text, text.to_string()),
        _ => (
            ContentEncoding::Base64,
            base64::engine::general_purpose::STANDARD.encode(bytes),
        ),
    }
}

pub fn decode_upload_content(content: &str, encoding: &str) -> Result<Vec<u8>, OpsError> {
    match encoding.trim().to_ascii_lowercase().as_str() {
        "text" | "" => Ok(content.as_bytes().to_vec()),
        "base64" => base64::engine::general_purpose::STANDARD
            .decode(content.trim())
            .map_err(|err| OpsError::message(format!("invalid base64 content: {err}"))),
        other => Err(OpsError::message(format!(
            "unsupported encoding '{other}'; use text or base64"
        ))),
    }
}

pub fn parse_delete_mode(value: Option<&str>) -> Result<Option<DeleteMode>, OpsError> {
    match value.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(None),
        Some(raw) => DeleteMode::parse(raw)
            .map(Some)
            .ok_or_else(|| OpsError::message("mode must be trash or permanent")),
    }
}

pub fn is_loopback_host(host: &str) -> bool {
    matches!(
        host.trim().to_ascii_lowercase().as_str(),
        "127.0.0.1" | "::1" | "localhost"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FixedClock;
    use crate::deleter::remove_path;
    use crate::index::FileIndex;
    use crate::settings::SavedSettings;
    use std::env;

    struct PermanentDeleter;

    impl Deleter for PermanentDeleter {
        fn delete(&self, path: &Path, _mode: DeleteMode) -> Result<(), String> {
            remove_path(path)
        }
    }

    fn test_state(temp_dir: PathBuf, data_dir: PathBuf, opener: Arc<dyn Opener>) -> AppState {
        fs::create_dir_all(&temp_dir).unwrap();
        fs::create_dir_all(&data_dir).unwrap();
        let (events, _) = broadcast::channel(8);
        AppState {
            config: AppConfig {
                host: "127.0.0.1".into(),
                port: 8787,
                temp_dir: temp_dir.clone(),
                data_dir,
                password: String::new(),
                mcp: crate::config::McpConfig::default(),
            },
            temp_dir: Arc::new(Mutex::new(temp_dir)),
            settings: Arc::new(Mutex::new(SavedSettings::default())),
            index: Arc::new(Mutex::new(FileIndex::default())),
            sessions: Arc::new(Mutex::new(HashSet::new())),
            events,
            deleter: Arc::new(PermanentDeleter),
            opener,
            clock: Arc::new(FixedClock { now: 1_000 }),
        }
    }

    fn scratch() -> (PathBuf, PathBuf) {
        let root = env::temp_dir().join(format!(
            "temp-folder-state-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let temp_dir = root.join("temp");
        let data_dir = root.join("data");
        (temp_dir, data_dir)
    }

    #[test]
    fn upload_list_download_and_delete_round_trip() {
        let (temp_dir, data_dir) = scratch();
        let state = test_state(
            temp_dir.clone(),
            data_dir,
            Arc::new(RecordingOpener::default()),
        );
        let saved = state
            .upload_bytes("notes.txt", b"hello agents", None)
            .unwrap();
        assert_eq!(saved, "notes.txt");

        let listed = state.list_file_entries();
        assert_eq!(listed.files.len(), 1);
        assert_eq!(listed.files[0].path, "notes.txt");
        assert_eq!(listed.files[0].size, 12);
        assert_eq!(listed.files[0].remaining_seconds, Some(86_400));

        let downloaded = state.download_bytes("notes.txt").unwrap();
        assert_eq!(downloaded.encoding, ContentEncoding::Text);
        assert_eq!(downloaded.content, "hello agents");

        state
            .delete_relative("notes.txt", Some(DeleteMode::Permanent))
            .unwrap();
        assert!(state.list_file_entries().files.is_empty());
        let _ = fs::remove_dir_all(temp_dir.parent().unwrap());
    }

    #[test]
    fn upload_can_target_a_safe_subfolder() {
        let (temp_dir, data_dir) = scratch();
        let state = test_state(
            temp_dir.clone(),
            data_dir,
            Arc::new(RecordingOpener::default()),
        );
        let saved = state
            .upload_bytes("shot.png", &[0x89, 0x50, 0x4E, 0x47], Some("inbox/raw"))
            .unwrap();
        assert_eq!(saved, "inbox/raw/shot.png");
        assert!(
            temp_dir
                .join("inbox")
                .join("raw")
                .join("shot.png")
                .is_file()
        );
        let _ = fs::remove_dir_all(temp_dir.parent().unwrap());
    }

    #[test]
    fn rejects_path_traversal_on_download_delete_open_and_reveal() {
        let (temp_dir, data_dir) = scratch();
        let state = test_state(
            temp_dir.clone(),
            data_dir,
            Arc::new(RecordingOpener::default()),
        );
        assert!(state.download_bytes("../secret.txt").is_err());
        assert!(state.delete_relative("../secret.txt", None).is_err());
        assert!(state.open_relative("../secret.txt").is_err());
        assert!(state.reveal_relative("/etc/passwd").is_err());
        assert!(
            state
                .upload_bytes("x.txt", b"x", Some("../outside"))
                .is_err()
        );
        let _ = fs::remove_dir_all(temp_dir.parent().unwrap());
    }

    #[test]
    fn download_rejects_files_over_the_size_cap() {
        let (temp_dir, data_dir) = scratch();
        let state = test_state(
            temp_dir.clone(),
            data_dir,
            Arc::new(RecordingOpener::default()),
        );
        let big = vec![0u8; (MCP_DOWNLOAD_MAX_BYTES as usize) + 1];
        state.upload_bytes("big.bin", &big, None).unwrap();
        let err = state.download_bytes("big.bin").unwrap_err();
        assert!(err.to_string().contains("limited"));
        let _ = fs::remove_dir_all(temp_dir.parent().unwrap());
    }

    #[test]
    fn open_and_reveal_use_the_opener() {
        let (temp_dir, data_dir) = scratch();
        let opener = Arc::new(RecordingOpener::default());
        let state = test_state(temp_dir.clone(), data_dir, opener.clone());
        state.upload_bytes("open-me.txt", b"hi", None).unwrap();
        state.open_relative("open-me.txt").unwrap();
        state.reveal_relative("open-me.txt").unwrap();
        assert_eq!(opener.opened.lock().unwrap().len(), 1);
        assert_eq!(opener.revealed.lock().unwrap().len(), 1);
        let _ = fs::remove_dir_all(temp_dir.parent().unwrap());
    }

    #[test]
    fn encode_text_and_binary() {
        let (encoding, content) = encode_file_content(b"plain");
        assert_eq!(encoding, ContentEncoding::Text);
        assert_eq!(content, "plain");
        let (encoding, content) = encode_file_content(&[0, 1, 2, 255]);
        assert_eq!(encoding, ContentEncoding::Base64);
        assert_eq!(
            decode_upload_content(&content, "base64").unwrap(),
            vec![0, 1, 2, 255]
        );
    }
}
