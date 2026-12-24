/// Empty or missing password means the app stays open.
pub fn password_required(password: Option<&str>) -> bool {
    password.map(|value| !value.is_empty()).unwrap_or(false)
}

pub fn password_matches(expected: Option<&str>, provided: &str) -> bool {
    match expected {
        None => true,
        Some(value) if value.is_empty() => true,
        Some(value) => value == provided,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_password_means_requests_are_allowed() {
        assert!(!password_required(None));
        assert!(!password_required(Some("")));
        assert!(password_matches(None, "anything"));
        assert!(password_matches(Some(""), "anything"));
    }

    #[test]
    fn set_password_requires_a_match() {
        assert!(password_required(Some("secret")));
        assert!(password_matches(Some("secret"), "secret"));
        assert!(!password_matches(Some("secret"), "wrong"));
        assert!(!password_matches(Some("secret"), ""));
    }
}
