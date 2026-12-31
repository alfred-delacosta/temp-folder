use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    #[error("path is empty")]
    Empty,
    #[error("path must stay inside the temp folder")]
    Outside,
}

/// Normalize a relative path so it can be stored and compared consistently.
pub fn normalize_relative(input: &str) -> Result<String, PathError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(PathError::Empty);
    }

    let replaced = trimmed.replace('\\', "/");
    if replaced.starts_with('/') || has_windows_prefix(&replaced) {
        return Err(PathError::Outside);
    }

    let mut parts = Vec::new();
    for part in replaced.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains(':') || part.contains('\0') {
            return Err(PathError::Outside);
        }
        parts.push(part);
    }

    if parts.is_empty() {
        return Err(PathError::Empty);
    }

    Ok(parts.join("/"))
}

fn has_windows_prefix(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Join a normalized relative path onto the temp folder root.
pub fn resolve_inside(root: &Path, relative: &str) -> Result<PathBuf, PathError> {
    let normalized = normalize_relative(relative)?;
    let mut joined = root.to_path_buf();
    for part in normalized.split('/') {
        joined.push(part);
    }

    if !is_within_root(root, &joined) {
        return Err(PathError::Outside);
    }

    Ok(joined)
}

fn is_within_root(root: &Path, candidate: &Path) -> bool {
    let root_parts: Vec<_> = root.components().collect();
    let candidate_parts: Vec<_> = candidate.components().collect();
    if candidate_parts.len() < root_parts.len() {
        return false;
    }
    if candidate
        .components()
        .any(|part| matches!(part, Component::ParentDir))
    {
        return false;
    }
    candidate_parts
        .iter()
        .zip(root_parts.iter())
        .all(|(left, right)| left == right)
}

/// Convert an absolute file path under root into a stored relative path.
pub fn relative_from_root(root: &Path, absolute: &Path) -> Result<String, PathError> {
    let relative = absolute
        .strip_prefix(root)
        .map_err(|_| PathError::Outside)?;
    let rendered = relative
        .components()
        .filter_map(|part| match part {
            Component::Normal(value) => Some(value.to_string_lossy().into_owned()),
            Component::CurDir => None,
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/");
    normalize_relative(&rendered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn accepts_nested_relative_paths() {
        assert_eq!(
            normalize_relative("docs/notes.txt").unwrap(),
            "docs/notes.txt"
        );
        assert_eq!(
            normalize_relative("docs\\notes.txt").unwrap(),
            "docs/notes.txt"
        );
    }

    #[test]
    fn rejects_paths_that_escape_the_folder() {
        assert_eq!(normalize_relative(""), Err(PathError::Empty));
        assert_eq!(normalize_relative(".."), Err(PathError::Outside));
        assert_eq!(normalize_relative("../secret.txt"), Err(PathError::Outside));
        assert_eq!(
            normalize_relative("docs/../../secret.txt"),
            Err(PathError::Outside)
        );
        assert_eq!(normalize_relative("/etc/passwd"), Err(PathError::Outside));
        assert_eq!(
            normalize_relative("C:/Windows/notepad.exe"),
            Err(PathError::Outside)
        );
    }

    #[test]
    fn resolve_inside_joins_safe_paths() {
        let root = Path::new("C:\\temp-root");
        let resolved = resolve_inside(root, "inbox/file.txt").unwrap();
        assert!(resolved.ends_with("inbox\\file.txt") || resolved.ends_with("inbox/file.txt"));
        assert!(resolve_inside(root, "../outside.txt").is_err());
    }
}
