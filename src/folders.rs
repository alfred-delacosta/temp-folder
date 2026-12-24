use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FolderEntry {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FolderListing {
    pub path: String,
    pub parent: Option<String>,
    pub entries: Vec<FolderEntry>,
}

pub fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub fn validate_folder(path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("folder path is empty".into());
    }
    if !path.is_absolute() {
        return Err("folder path must be absolute".into());
    }
    if path.exists() && !path.is_dir() {
        return Err("that path is not a folder".into());
    }
    Ok(path.to_path_buf())
}

pub fn parent_path(path: &Path) -> Option<PathBuf> {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(Path::to_path_buf)
}

pub fn list_roots() -> Vec<FolderEntry> {
    #[cfg(windows)]
    {
        (b'A'..=b'Z')
            .filter_map(|letter| {
                let path = PathBuf::from(format!("{}:\\", letter as char));
                path.exists().then(|| FolderEntry {
                    name: format!("{}:", letter as char),
                    path: display_path(&path),
                })
            })
            .collect()
    }
    #[cfg(not(windows))]
    {
        vec![FolderEntry {
            name: "/".into(),
            path: "/".into(),
        }]
    }
}

pub fn list_folder(path: Option<&Path>) -> Result<FolderListing, String> {
    let Some(path) = path else {
        return Ok(FolderListing {
            path: String::new(),
            parent: None,
            entries: list_roots(),
        });
    };

    let path = validate_folder(path)?;
    if !path.exists() {
        return Err("folder does not exist".into());
    }

    let mut entries = Vec::new();
    let reader = fs::read_dir(&path).map_err(|err| err.to_string())?;
    for entry in reader.filter_map(Result::ok) {
        let entry_path = entry.path();
        if !entry_path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        entries.push(FolderEntry {
            name,
            path: display_path(&entry_path),
        });
    }
    entries.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));

    Ok(FolderListing {
        path: display_path(&path),
        parent: parent_path(&path).map(|parent| display_path(&parent)),
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn rejects_relative_or_empty_folder_paths() {
        assert!(validate_folder(Path::new("")).is_err());
        assert!(validate_folder(Path::new("relative/folder")).is_err());
    }

    #[test]
    fn lists_child_folders_and_parent() {
        let root = env::temp_dir().join(format!("temp-folder-browse-{}", std::process::id()));
        let child = root.join("Inbox");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&child).unwrap();
        fs::write(root.join("note.txt"), b"skip").unwrap();

        let listing = list_folder(Some(&root)).unwrap();
        assert_eq!(listing.entries.len(), 1);
        assert_eq!(listing.entries[0].name, "Inbox");
        assert!(listing.parent.is_some());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn root_listing_has_at_least_one_entry() {
        let listing = list_folder(None).unwrap();
        assert!(!listing.entries.is_empty());
        assert!(listing.parent.is_none());
    }
}
