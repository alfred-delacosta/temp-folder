use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileIndex {
    pub files: BTreeMap<String, i64>,
}

impl FileIndex {
    pub fn record_sighting(&mut self, relative: &str, now: i64) -> bool {
        if self.files.contains_key(relative) {
            false
        } else {
            self.files.insert(relative.to_string(), now);
            true
        }
    }

    pub fn forget(&mut self, relative: &str) -> bool {
        self.files.remove(relative).is_some()
    }

    pub fn entered_at(&self, relative: &str) -> Option<i64> {
        self.files.get(relative).copied()
    }

    /// Record files currently on disk and drop index rows for files that are gone.
    pub fn sync_with_disk(&mut self, on_disk: &BTreeSet<String>, now: i64) {
        let known: Vec<String> = self.files.keys().cloned().collect();
        for path in known {
            if !on_disk.contains(&path) {
                self.files.remove(&path);
            }
        }
        for path in on_disk {
            self.record_sighting(path, now);
        }
    }
}

pub fn load_index(path: &Path) -> FileIndex {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => FileIndex::default(),
    }
}

pub fn save_index(path: &Path, index: &FileIndex) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let text = serde_json::to_string_pretty(index).map_err(|err| err.to_string())?;
    fs::write(path, text).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_sighting_stores_entered_at() {
        let mut index = FileIndex::default();
        assert!(index.record_sighting("a.txt", 50));
        assert_eq!(index.entered_at("a.txt"), Some(50));
    }

    #[test]
    fn rewrite_keeps_original_entered_at() {
        let mut index = FileIndex::default();
        index.record_sighting("a.txt", 50);
        assert!(!index.record_sighting("a.txt", 90));
        assert_eq!(index.entered_at("a.txt"), Some(50));
    }

    #[test]
    fn delete_then_readd_gets_a_new_entered_at() {
        let mut index = FileIndex::default();
        index.record_sighting("a.txt", 50);
        assert!(index.forget("a.txt"));
        index.record_sighting("a.txt", 120);
        assert_eq!(index.entered_at("a.txt"), Some(120));
    }

    #[test]
    fn scan_records_files_already_in_the_folder() {
        let mut index = FileIndex::default();
        let on_disk = BTreeSet::from(["old.txt".to_string(), "nested/new.txt".to_string()]);
        index.sync_with_disk(&on_disk, 77);
        assert_eq!(index.entered_at("old.txt"), Some(77));
        assert_eq!(index.entered_at("nested/new.txt"), Some(77));
    }

    #[test]
    fn scan_drops_files_that_left_the_folder() {
        let mut index = FileIndex::default();
        index.record_sighting("gone.txt", 10);
        index.record_sighting("kept.txt", 10);
        let on_disk = BTreeSet::from(["kept.txt".to_string()]);
        index.sync_with_disk(&on_disk, 20);
        assert_eq!(index.entered_at("gone.txt"), None);
        assert_eq!(index.entered_at("kept.txt"), Some(10));
    }
}
