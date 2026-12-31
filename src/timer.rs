/// Remaining lifetime for a file, based on when it entered the folder.
pub fn remaining_seconds(
    entered_at: i64,
    timer_enabled: bool,
    timer_seconds: u64,
    now: i64,
) -> Option<i64> {
    if !timer_enabled {
        return None;
    }
    let expires_at = entered_at.saturating_add(timer_seconds as i64);
    Some(expires_at.saturating_sub(now))
}

pub fn expires_at(entered_at: i64, timer_enabled: bool, timer_seconds: u64) -> Option<i64> {
    if !timer_enabled {
        None
    } else {
        Some(entered_at.saturating_add(timer_seconds as i64))
    }
}

pub fn is_expired(entered_at: i64, timer_enabled: bool, timer_seconds: u64, now: i64) -> bool {
    match remaining_seconds(entered_at, timer_enabled, timer_seconds, now) {
        Some(remaining) => remaining <= 0,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remaining_time_uses_entered_at_plus_duration() {
        assert_eq!(remaining_seconds(1_000, true, 60, 1_010), Some(50));
    }

    #[test]
    fn changing_duration_recalculates_from_original_entered_at() {
        let entered_at = 1_000;
        assert_eq!(remaining_seconds(entered_at, true, 120, 1_030), Some(90));
        assert_eq!(remaining_seconds(entered_at, true, 20, 1_030), Some(-10));
    }

    #[test]
    fn timer_off_means_no_expiry() {
        assert_eq!(remaining_seconds(1_000, false, 60, 5_000), None);
        assert!(!is_expired(1_000, false, 60, 5_000));
        assert_eq!(expires_at(1_000, false, 60), None);
    }

    #[test]
    fn expired_when_remaining_time_is_zero_or_negative() {
        assert!(!is_expired(1_000, true, 60, 1_059));
        assert!(is_expired(1_000, true, 60, 1_060));
        assert!(is_expired(1_000, true, 60, 1_061));
    }
}
