use crate::index::FileIndex;
use crate::settings::{DeleteMode, SavedSettings};
use crate::timer::is_expired;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueFile {
    pub path: String,
    pub mode: DeleteMode,
}

pub fn due_files(index: &FileIndex, settings: &SavedSettings, now: i64) -> Vec<DueFile> {
    index
        .files
        .iter()
        .filter(|(_, entered_at)| {
            is_expired(
                **entered_at,
                settings.timer_enabled,
                settings.timer_seconds,
                now,
            )
        })
        .map(|(path, _)| DueFile {
            path: path.clone(),
            mode: settings.delete_mode,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SavedSettings;

    #[test]
    fn returns_only_expired_files_and_the_chosen_mode() {
        let mut index = FileIndex::default();
        index.record_sighting("old.txt", 10);
        index.record_sighting("fresh.txt", 90);
        let settings = SavedSettings {
            timer_enabled: true,
            timer_seconds: 50,
            delete_mode: DeleteMode::Permanent,
            ..SavedSettings::default()
        };
        let due = due_files(&index, &settings, 70);
        assert_eq!(
            due,
            vec![DueFile {
                path: "old.txt".into(),
                mode: DeleteMode::Permanent,
            }]
        );
    }

    #[test]
    fn timer_off_returns_no_files() {
        let mut index = FileIndex::default();
        index.record_sighting("old.txt", 10);
        let settings = SavedSettings {
            timer_enabled: false,
            timer_seconds: 1,
            delete_mode: DeleteMode::Trash,
            ..SavedSettings::default()
        };
        assert!(due_files(&index, &settings, 1_000).is_empty());
    }
}
