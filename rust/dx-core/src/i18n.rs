//! Language resolution shared by the host UI and the Rust rewrite.
//!
//! This module mirrors `host/i18n.py`: the stored `language` setting is one of
//! `"auto"`, `"zh"` or `"en"`; `"auto"` follows the Windows UI language, where
//! only the English primary language id (`0x09`, the low 10 bits of the
//! Windows LANGID) selects English and every other language selects Chinese.
//! The legacy Python `resolve()` only accepted the exact strings `zh` / `en`;
//! the Rust parser is intentionally a little more forgiving (`zh-CN`, `EN-us`,
//! surrounding whitespace and case are accepted) while keeping the same
//! fallback contract: an unrecognized value follows the system language.

/// Language preference stored in the `language` setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    /// Follow the operating system UI language (`"auto"`).
    Auto,
    /// Chinese (`"zh"`).
    Zh,
    /// English (`"en"`).
    En,
}

impl Language {
    /// Parse a stored language value.
    ///
    /// Leading and trailing whitespace is ignored and the remainder is
    /// compared ASCII-case-insensitively. Values starting with `"zh"` (for
    /// example `"zh"`, `" ZH "`, `"zh-CN"`) map to [`Language::Zh`]; values
    /// starting with `"en"` (for example `"en"`, `"EN-us"`) map to
    /// [`Language::En`]; `"auto"`, the empty string and any other value map to
    /// [`Language::Auto`].
    #[must_use]
    pub fn parse(value: &str) -> Language {
        let normalized = value.trim().to_ascii_lowercase();
        if normalized.starts_with("zh") {
            Language::Zh
        } else if normalized.starts_with("en") {
            Language::En
        } else {
            Language::Auto
        }
    }

    /// Canonical lowercase code: `"auto"`, `"zh"` or `"en"`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Language::Auto => "auto",
            Language::Zh => "zh",
            Language::En => "en",
        }
    }

    /// Resolve this preference against the system language.
    ///
    /// [`Language::Auto`] resolves to the concrete language matching `system`,
    /// while explicit [`Language::Zh`] and [`Language::En`] override it. The
    /// result is never [`Language::Auto`].
    #[must_use]
    pub fn resolve(self, system: SystemLanguage) -> Language {
        match self {
            Language::Auto => match system {
                SystemLanguage::Chinese => Language::Zh,
                SystemLanguage::English => Language::En,
            },
            explicit => explicit,
        }
    }
}

/// The set of system languages DroidExtend distinguishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SystemLanguage {
    /// Any UI language whose primary language id is not English.
    Chinese,
    /// Windows UI language whose primary language id is `0x09` (English).
    English,
}

impl SystemLanguage {
    /// Classify a Windows LANGID.
    ///
    /// Only the low 10 bits (`lang_id & 0x03FF`) carry the primary language
    /// id; `0x09` selects [`SystemLanguage::English`] and every other value
    /// selects [`SystemLanguage::Chinese`]. Examples: `0x0409` (en-US) and
    /// `0x0C09` (en-AU) are English, while `0x0804` (zh-CN) and `0x0407`
    /// (de-DE) are Chinese.
    #[must_use]
    pub fn from_lang_id(lang_id: u16) -> SystemLanguage {
        if (lang_id & 0x03FF) == 0x09 {
            SystemLanguage::English
        } else {
            SystemLanguage::Chinese
        }
    }

    /// Native name of the language: `"中文"` or `"English"`.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            SystemLanguage::Chinese => "中文",
            SystemLanguage::English => "English",
        }
    }
}

/// Normalize a stored `language` setting value.
///
/// This is the named entry point for settings code and behaves exactly like
/// [`Language::parse`]: it accepts `"auto"`, `"zh"`/`"zh-*"` and
/// `"en"`/`"en-*"`, trims surrounding whitespace and ignores ASCII case.
/// Unrecognized and empty values become [`Language::Auto`].
#[must_use]
pub fn normalize_setting(value: &str) -> Language {
    Language::parse(value)
}

/// Resolve a stored `language` setting against the system language.
///
/// The returned language is concrete and never [`Language::Auto`].
#[must_use]
pub fn resolve_language(setting: &str, system: SystemLanguage) -> Language {
    normalize_setting(setting).resolve(system)
}

/// Resolve a stored `language` setting to the concrete code `"zh"` or `"en"`.
#[must_use]
pub fn resolve_code(setting: &str, system: SystemLanguage) -> &'static str {
    resolve_language(setting, system).as_str()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_maps_auto_empty_and_unknown_to_auto() {
        for value in ["auto", "AUTO", " auto ", "", "   ", "fr", "de-DE", "system"] {
            assert_eq!(Language::parse(value), Language::Auto, "{value}");
        }
    }

    #[test]
    fn parse_recognizes_zh_variants() {
        for value in ["zh", " ZH ", "zh-CN", "zh_CN", "ZH-Hans", "zh-Hant-TW"] {
            assert_eq!(Language::parse(value), Language::Zh, "{value}");
        }
    }

    #[test]
    fn parse_recognizes_en_variants() {
        for value in ["en", "EN", "EN-us", " en-GB ", "english"] {
            assert_eq!(Language::parse(value), Language::En, "{value}");
        }
    }

    #[test]
    fn as_str_and_parse_round_trip() {
        for language in [Language::Auto, Language::Zh, Language::En] {
            assert_eq!(Language::parse(language.as_str()), language);
        }
        assert_eq!(Language::Auto.as_str(), "auto");
        assert_eq!(Language::Zh.as_str(), "zh");
        assert_eq!(Language::En.as_str(), "en");
    }

    #[test]
    fn auto_follows_the_system_language() {
        assert_eq!(
            Language::Auto.resolve(SystemLanguage::Chinese),
            Language::Zh
        );
        assert_eq!(
            Language::Auto.resolve(SystemLanguage::English),
            Language::En
        );
    }

    #[test]
    fn explicit_language_overrides_the_system() {
        assert_eq!(Language::Zh.resolve(SystemLanguage::English), Language::Zh);
        assert_eq!(Language::En.resolve(SystemLanguage::Chinese), Language::En);
        assert_eq!(Language::Zh.resolve(SystemLanguage::Chinese), Language::Zh);
        assert_eq!(Language::En.resolve(SystemLanguage::English), Language::En);
    }

    #[test]
    fn resolve_language_never_returns_auto() {
        for setting in ["auto", "", "unknown", " zh ", "zh-CN", "en-US", "EN"] {
            for system in [SystemLanguage::Chinese, SystemLanguage::English] {
                assert_ne!(resolve_language(setting, system), Language::Auto);
                assert_ne!(normalize_setting(setting).resolve(system), Language::Auto);
            }
        }
    }

    #[test]
    fn resolve_language_auto_and_unknown_follow_system() {
        for setting in ["auto", "", "  ", "fr"] {
            assert_eq!(
                resolve_language(setting, SystemLanguage::Chinese),
                Language::Zh
            );
            assert_eq!(
                resolve_language(setting, SystemLanguage::English),
                Language::En
            );
        }
    }

    #[test]
    fn resolve_language_explicit_zh_and_en_override_system() {
        assert_eq!(
            resolve_language("zh", SystemLanguage::English),
            Language::Zh
        );
        assert_eq!(
            resolve_language(" ZH ", SystemLanguage::English),
            Language::Zh
        );
        assert_eq!(
            resolve_language("zh-CN", SystemLanguage::English),
            Language::Zh
        );
        assert_eq!(
            resolve_language("en", SystemLanguage::Chinese),
            Language::En
        );
        assert_eq!(
            resolve_language("EN-us", SystemLanguage::Chinese),
            Language::En
        );
    }

    #[test]
    fn normalize_setting_matches_parse() {
        for value in ["auto", " ZH ", "zh-CN", "EN-us", "", "fr"] {
            assert_eq!(normalize_setting(value), Language::parse(value));
        }
    }

    #[test]
    fn resolve_code_returns_zh_or_en() {
        assert_eq!(resolve_code("auto", SystemLanguage::Chinese), "zh");
        assert_eq!(resolve_code("auto", SystemLanguage::English), "en");
        assert_eq!(resolve_code("zh", SystemLanguage::English), "zh");
        assert_eq!(resolve_code("en", SystemLanguage::Chinese), "en");
        assert_eq!(resolve_code("fr", SystemLanguage::English), "en");
        assert_eq!(resolve_code("zh-CN", SystemLanguage::English), "zh");
        assert_eq!(resolve_code("EN-us", SystemLanguage::Chinese), "en");
    }

    #[test]
    fn lang_id_classification_uses_primary_language_bits() {
        assert_eq!(
            SystemLanguage::from_lang_id(0x0409),
            SystemLanguage::English
        );
        assert_eq!(
            SystemLanguage::from_lang_id(0x0809),
            SystemLanguage::English
        );
        assert_eq!(
            SystemLanguage::from_lang_id(0x0C09),
            SystemLanguage::English
        );
        assert_eq!(
            SystemLanguage::from_lang_id(0x0009),
            SystemLanguage::English
        );
        assert_eq!(
            SystemLanguage::from_lang_id(0x0804),
            SystemLanguage::Chinese
        );
        assert_eq!(
            SystemLanguage::from_lang_id(0x0404),
            SystemLanguage::Chinese
        );
        assert_eq!(
            SystemLanguage::from_lang_id(0x0407),
            SystemLanguage::Chinese
        );
        assert_eq!(
            SystemLanguage::from_lang_id(0x0411),
            SystemLanguage::Chinese
        );
        assert_eq!(
            SystemLanguage::from_lang_id(0x0000),
            SystemLanguage::Chinese
        );
        // Bits above the 10-bit primary language id are ignored.
        assert_eq!(
            SystemLanguage::from_lang_id(0xFC09),
            SystemLanguage::English
        );
        assert_eq!(
            SystemLanguage::from_lang_id(0xFC04),
            SystemLanguage::Chinese
        );
    }

    #[test]
    fn system_language_labels_are_native_names() {
        assert_eq!(SystemLanguage::Chinese.label(), "中文");
        assert_eq!(SystemLanguage::English.label(), "English");
        assert_ne!(
            SystemLanguage::Chinese.label(),
            SystemLanguage::English.label()
        );
    }

    #[test]
    fn derives_debug_copy_eq_hash() {
        assert_eq!(format!("{:?}", Language::Auto), "Auto");
        assert_eq!(format!("{:?}", SystemLanguage::English), "English");
        let mut set = std::collections::HashSet::new();
        set.insert(Language::Zh);
        set.insert(Language::parse(" ZH "));
        assert_eq!(set.len(), 1);
    }
}
