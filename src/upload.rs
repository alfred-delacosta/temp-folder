use crate::paths::{PathError, normalize_relative};
use std::path::Path;

pub fn sanitize_upload_name(original: &str) -> Result<String, PathError> {
    let file_name = original
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(original)
        .trim();
    if file_name.is_empty() || file_name == "." || file_name == ".." {
        return Err(PathError::Empty);
    }
    normalize_relative(file_name)
}

pub fn unique_name(existing: impl Fn(&str) -> bool, desired: &str) -> String {
    if !existing(desired) {
        return desired.to_string();
    }

    let (stem, ext) = split_name(desired);
    let mut index = 1;
    loop {
        let candidate = if ext.is_empty() {
            format!("{stem} ({index})")
        } else {
            format!("{stem} ({index}).{ext}")
        };
        if !existing(&candidate) {
            return candidate;
        }
        index += 1;
    }
}

fn split_name(name: &str) -> (&str, &str) {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => (stem, ext),
        _ => (name, ""),
    }
}

pub fn destination_name(folder: &Path, original: &str) -> Result<String, PathError> {
    let safe = sanitize_upload_name(original)?;
    Ok(unique_name(|name| folder.join(name).exists(), &safe))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn keeps_a_safe_original_name() {
        assert_eq!(sanitize_upload_name("report.pdf").unwrap(), "report.pdf");
        assert_eq!(
            sanitize_upload_name("C:\\Users\\me\\report.pdf").unwrap(),
            "report.pdf"
        );
    }

    #[test]
    fn rejects_empty_or_unsafe_names() {
        assert!(sanitize_upload_name("").is_err());
        assert!(sanitize_upload_name("..").is_err());
        assert!(sanitize_upload_name("../secret.txt").is_ok());
        assert_eq!(sanitize_upload_name("../secret.txt").unwrap(), "secret.txt");
    }

    #[test]
    fn chooses_a_non_colliding_name() {
        let taken = HashSet::from(["notes.txt".to_string(), "notes (1).txt".to_string()]);
        assert_eq!(
            unique_name(|name| taken.contains(name), "photo.png"),
            "photo.png"
        );
        assert_eq!(
            unique_name(|name| taken.contains(name), "notes.txt"),
            "notes (2).txt"
        );
    }
}
