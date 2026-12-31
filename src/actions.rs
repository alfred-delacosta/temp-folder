use crate::paths::{PathError, resolve_inside};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileAction {
    Delete,
    Open,
    Reveal,
    Download,
}

pub fn resolve_action_path(
    root: &Path,
    relative: &str,
    _action: FileAction,
) -> Result<PathBuf, PathError> {
    resolve_inside(root, relative)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn maps_safe_paths_for_every_action() {
        let root = Path::new("/managed");
        for action in [
            FileAction::Delete,
            FileAction::Open,
            FileAction::Reveal,
            FileAction::Download,
        ] {
            let resolved = resolve_action_path(root, "docs/a.txt", action).unwrap();
            assert!(resolved.ends_with("docs/a.txt") || resolved.ends_with("docs\\a.txt"));
        }
    }

    #[test]
    fn refuses_paths_outside_the_folder() {
        let root = Path::new("/managed");
        assert!(resolve_action_path(root, "../secret.txt", FileAction::Download).is_err());
        assert!(resolve_action_path(root, "/etc/passwd", FileAction::Open).is_err());
    }
}
