//! Notification categories and their settings keys.
//!
//! The seven categories match the legacy `settings.EXTRA` whitelist in
//! `host/settings.py` (`notify_stream`, `notify_manual`, `notify_fail`,
//! `notify_driver`, `notify_update`, `notify_apk`, `notify_misc`) and the
//! `NOTIFY_KINDS` list used by the old Tk interface. The master switch
//! (`notify`) and actual toast delivery live elsewhere; this module only
//! provides the stable kind <-> string mapping.

/// One of the seven notification categories the host can emit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NotifyKind {
    /// The stream started by itself (auto-stream).
    Stream,
    /// The user pressed "开始投屏" (Start casting) manually.
    Manual,
    /// The stream failed or broke off.
    Fail,
    /// Virtual-display driver installed, turned on or removed.
    Driver,
    /// A newer version of the program exists.
    Update,
    /// The phone app is older than the APK shipped with the host.
    Apk,
    /// Everything else worth a notification.
    Misc,
}

impl NotifyKind {
    /// Every notification category, in the legacy settings order.
    pub const ALL: [NotifyKind; 7] = [
        NotifyKind::Stream,
        NotifyKind::Manual,
        NotifyKind::Fail,
        NotifyKind::Driver,
        NotifyKind::Update,
        NotifyKind::Apk,
        NotifyKind::Misc,
    ];

    /// Canonical lowercase kind name (`"stream"`, `"manual"`, ...).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            NotifyKind::Stream => "stream",
            NotifyKind::Manual => "manual",
            NotifyKind::Fail => "fail",
            NotifyKind::Driver => "driver",
            NotifyKind::Update => "update",
            NotifyKind::Apk => "apk",
            NotifyKind::Misc => "misc",
        }
    }

    /// Settings key that enables this category (matching legacy `settings.EXTRA`).
    #[must_use]
    pub fn setting_key(self) -> &'static str {
        match self {
            NotifyKind::Stream => "notify_stream",
            NotifyKind::Manual => "notify_manual",
            NotifyKind::Fail => "notify_fail",
            NotifyKind::Driver => "notify_driver",
            NotifyKind::Update => "notify_update",
            NotifyKind::Apk => "notify_apk",
            NotifyKind::Misc => "notify_misc",
        }
    }

    /// Parse a kind name.
    ///
    /// Surrounding whitespace is ignored and matching is ASCII
    /// case-insensitive. Unknown values return `None`.
    #[must_use]
    pub fn parse(value: &str) -> Option<NotifyKind> {
        let normalized = value.trim().to_ascii_lowercase();
        NotifyKind::ALL
            .iter()
            .copied()
            .find(|kind| kind.as_str() == normalized.as_str())
    }

    /// Map a `notify_*` settings key back to its category.
    ///
    /// Surrounding whitespace is ignored; matching is otherwise exact
    /// (lowercase), so unknown or differently-cased keys return `None`.
    #[must_use]
    pub fn from_setting_key(key: &str) -> Option<NotifyKind> {
        let trimmed = key.trim();
        NotifyKind::ALL
            .iter()
            .copied()
            .find(|kind| kind.setting_key() == trimmed)
    }
}

#[cfg(test)]
mod tests {
    use super::NotifyKind;
    use std::collections::HashSet;

    const EXPECTED_NAMES: [&str; 7] = [
        "stream", "manual", "fail", "driver", "update", "apk", "misc",
    ];
    const EXPECTED_KEYS: [&str; 7] = [
        "notify_stream",
        "notify_manual",
        "notify_fail",
        "notify_driver",
        "notify_update",
        "notify_apk",
        "notify_misc",
    ];

    #[test]
    fn all_lists_seven_categories_in_order() {
        assert_eq!(NotifyKind::ALL.len(), 7);
        assert_eq!(
            NotifyKind::ALL,
            [
                NotifyKind::Stream,
                NotifyKind::Manual,
                NotifyKind::Fail,
                NotifyKind::Driver,
                NotifyKind::Update,
                NotifyKind::Apk,
                NotifyKind::Misc,
            ]
        );
    }

    #[test]
    fn as_str_values_match_legacy_names() {
        for (kind, expected) in NotifyKind::ALL.iter().zip(EXPECTED_NAMES) {
            assert_eq!(kind.as_str(), expected);
        }
    }

    #[test]
    fn as_str_values_are_unique() {
        let mut names: Vec<&str> = NotifyKind::ALL.iter().map(|kind| kind.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 7);
    }

    #[test]
    fn parse_round_trips_every_kind_name() {
        for kind in NotifyKind::ALL {
            assert_eq!(NotifyKind::parse(kind.as_str()), Some(kind));
        }
    }

    #[test]
    fn setting_keys_match_legacy_settings_extra() {
        for (kind, expected) in NotifyKind::ALL.iter().zip(EXPECTED_KEYS) {
            assert_eq!(kind.setting_key(), expected);
        }
        let keys: Vec<&str> = NotifyKind::ALL
            .iter()
            .map(|kind| kind.setting_key())
            .collect();
        assert_eq!(
            keys,
            vec![
                "notify_stream",
                "notify_manual",
                "notify_fail",
                "notify_driver",
                "notify_update",
                "notify_apk",
                "notify_misc",
            ]
        );
    }

    #[test]
    fn from_setting_key_reverses_setting_key() {
        for kind in NotifyKind::ALL {
            assert_eq!(NotifyKind::from_setting_key(kind.setting_key()), Some(kind));
        }
    }

    #[test]
    fn unknown_names_and_keys_return_none() {
        for value in [
            "",
            "  ",
            "unknown",
            "notify_stream",
            "notifications",
            "stre",
        ] {
            assert_eq!(NotifyKind::parse(value), None, "{value}");
        }
        for key in [
            "",
            "  ",
            "stream",
            "notify",
            "notify_",
            "notify_all",
            "notify_unknown",
            "notify_streams",
        ] {
            assert_eq!(NotifyKind::from_setting_key(key), None, "{key}");
        }
    }

    #[test]
    fn parse_ignores_case_and_whitespace() {
        for value in [
            "STREAM",
            " Stream ",
            "\tManual\n",
            "FAIL",
            "Driver",
            "  UPDATE",
            "Apk ",
            "misc",
        ] {
            assert!(NotifyKind::parse(value).is_some(), "{value}");
        }
        assert_eq!(NotifyKind::parse("  STREAM  "), Some(NotifyKind::Stream));
        assert_eq!(NotifyKind::parse("Update"), Some(NotifyKind::Update));
    }

    #[test]
    fn from_setting_key_trims_whitespace_only() {
        assert_eq!(
            NotifyKind::from_setting_key("  notify_apk\n"),
            Some(NotifyKind::Apk)
        );
        assert_eq!(NotifyKind::from_setting_key("NOTIFY_APK"), None);
        assert_eq!(NotifyKind::from_setting_key("Notify_Apk"), None);
    }

    #[test]
    fn derives_debug_equality_and_hash() {
        assert_eq!(format!("{:?}", NotifyKind::Stream), "Stream");
        assert_eq!(format!("{:?}", NotifyKind::Misc), "Misc");
        let mut set = HashSet::new();
        set.insert(NotifyKind::Fail);
        set.insert(NotifyKind::parse("fail").expect("fail kind"));
        set.insert(NotifyKind::parse("FAIL").expect("fail kind"));
        assert_eq!(set.len(), 1);
        assert_eq!(NotifyKind::Stream, NotifyKind::parse("stream").unwrap());
        assert_ne!(NotifyKind::Stream, NotifyKind::Manual);
    }
}
