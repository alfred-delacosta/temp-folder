use crate::settings::DeleteMode;
use std::fs;
use std::path::Path;

pub trait Deleter: Send + Sync {
    fn delete(&self, path: &Path, mode: DeleteMode) -> Result<(), String>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct OsDeleter;

impl Deleter for OsDeleter {
    fn delete(&self, path: &Path, mode: DeleteMode) -> Result<(), String> {
        match mode {
            DeleteMode::Permanent => remove_path(path),
            DeleteMode::Trash => trash_path(path),
        }
    }
}

pub fn remove_path(path: &Path) -> Result<(), String> {
    if path.is_dir() {
        fs::remove_dir_all(path).map_err(|err| err.to_string())
    } else {
        fs::remove_file(path).map_err(|err| err.to_string())
    }
}

fn trash_path(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        windows_trash(path)
    }
    #[cfg(not(windows))]
    {
        linux_trash(path)
    }
}

#[cfg(windows)]
fn windows_trash(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW,
        SHFileOperationW,
    };
    use windows::core::PCWSTR;

    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    wide.push(0);

    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(wide.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16,
        ..Default::default()
    };

    let result = unsafe { SHFileOperationW(&mut operation) };
    if result != 0 || operation.fAnyOperationsAborted.as_bool() {
        return Err(format!(
            "could not move {} to the Recycle Bin",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
fn linux_trash(path: &Path) -> Result<(), String> {
    use std::env;
    use std::fs::File;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    let home = env::var("HOME").map_err(|_| "HOME is not set".to_string())?;
    let trash_root = Path::new(&home).join(".local/share/Trash");
    let files_dir = trash_root.join("files");
    let info_dir = trash_root.join("info");
    fs::create_dir_all(&files_dir).map_err(|err| err.to_string())?;
    fs::create_dir_all(&info_dir).map_err(|err| err.to_string())?;

    let original_name = path
        .file_name()
        .ok_or_else(|| "file has no name".to_string())?
        .to_string_lossy()
        .into_owned();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs())
        .unwrap_or(0);
    let mut trash_name = original_name.clone();
    let mut index = 1;
    while files_dir.join(&trash_name).exists() {
        trash_name = format!("{original_name}.{stamp}.{index}");
        index += 1;
    }

    let destination = files_dir.join(&trash_name);
    if fs::rename(path, &destination).is_err() {
        if path.is_dir() {
            return Err("could not move folder to trash across filesystems".into());
        }
        fs::copy(path, &destination).map_err(|err| err.to_string())?;
        fs::remove_file(path).map_err(|err| err.to_string())?;
    }

    let deletion_date = time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let info = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        path.display(),
        deletion_date
    );
    let mut info_file = File::create(info_dir.join(format!("{trash_name}.trashinfo")))
        .map_err(|err| err.to_string())?;
    info_file
        .write_all(info.as_bytes())
        .map_err(|err| err.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::fs;

    struct RecordingDeleter;

    impl Deleter for RecordingDeleter {
        fn delete(&self, path: &Path, mode: DeleteMode) -> Result<(), String> {
            match mode {
                DeleteMode::Permanent => remove_path(path),
                DeleteMode::Trash => remove_path(path),
            }
        }
    }

    #[test]
    fn permanent_delete_removes_the_file() {
        let dir = env::temp_dir().join(format!("temp-folder-delete-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("gone.txt");
        fs::write(&file, b"bye").unwrap();
        RecordingDeleter
            .delete(&file, DeleteMode::Permanent)
            .unwrap();
        assert!(!file.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
