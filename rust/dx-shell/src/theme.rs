//! Theme preference model shared with the settings layer.
//!
//! Pure logic: the settings value is one of `auto`, `light` or `dark`; the
//! effective dark flag is resolved from the preference and the OS setting.

use serde_json::Value;

/// Persisted appearance preference (`settings.theme`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePreference {
    /// Follow the operating system (`AppsUseLightTheme`).
    #[default]
    Auto,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

impl ThemePreference {
    /// Parses a settings value; unknown strings fall back to `Auto`.
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::Auto,
        }
    }

    /// Canonical settings string.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// Resolves the effective dark flag. `system_dark` is the OS preference.
    #[must_use]
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Self::Auto => system_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

/// Resolved appearance handed from the backend to the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Appearance {
    /// Whether the shell should paint dark chrome and add `body.light` off.
    pub dark: bool,
}

/// Interprets a settings JSON value as a theme preference.
#[must_use]
pub fn preference_from_value(value: Option<&Value>) -> ThemePreference {
    ThemePreference::parse(value.and_then(Value::as_str).unwrap_or("auto"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_known_values() {
        assert_eq!(ThemePreference::parse("auto"), ThemePreference::Auto);
        assert_eq!(ThemePreference::parse("Light"), ThemePreference::Light);
        assert_eq!(ThemePreference::parse(" dark "), ThemePreference::Dark);
        assert_eq!(ThemePreference::parse("nonsense"), ThemePreference::Auto);
        assert_eq!(ThemePreference::Auto.as_str(), "auto");
    }

    #[test]
    fn resolves_dark_flag() {
        assert!(ThemePreference::Auto.is_dark(true));
        assert!(!ThemePreference::Auto.is_dark(false));
        assert!(!ThemePreference::Light.is_dark(true));
        assert!(ThemePreference::Dark.is_dark(false));
    }

    #[test]
    fn value_helper_defaults_to_auto() {
        assert_eq!(preference_from_value(None), ThemePreference::Auto);
        let v = serde_json::json!("dark");
        assert_eq!(preference_from_value(Some(&v)), ThemePreference::Dark);
    }
}
