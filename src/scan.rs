use crate::paths::relative_from_root;
use std::collections::BTreeSet;
use std::path::Path;
use walkdir::WalkDir;

pub fn list_relative_files(root: &Path) -> BTreeSet<String> {
    let mut files = BTreeSet::new();
    if !root.exists() {
        return files;
    }
    for entry in WalkDir::new(root).into_iter().filter_map(Result::ok) {
        if !entry.file_type().is_file() {
            continue;
        }
        if let Ok(relative) = relative_from_root(root, entry.path()) {
            files.insert(relative);
        }
    }
    files
}
