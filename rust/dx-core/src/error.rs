//! Error and result types shared by `dx-core` and the later crates.
//!
//! Errors carry a short context string so callers can report which operation
//! failed without losing the underlying I/O or JSON error as a source.

use std::fmt;
use std::path::PathBuf;

/// Result alias used across the DroidExtend Rust crates.
pub type Result<T> = std::result::Result<T, DxError>;

/// Error type for `dx-core`.
#[derive(Debug)]
pub enum DxError {
    /// A filesystem operation failed.
    Io {
        /// What the code was trying to do.
        context: String,
        /// Underlying operating-system error.
        source: std::io::Error,
    },
    /// A JSON document could not be parsed or serialized.
    Json {
        /// What the code was trying to do.
        context: String,
        /// Underlying JSON error.
        source: serde_json::Error,
    },
    /// A caller supplied an invalid argument or inconsistent value.
    InvalidInput(String),
    /// A settings document declares a schema version newer than supported.
    UnsupportedSchema {
        /// Version found in the document.
        found: u64,
        /// Highest version supported by this build.
        supported: u32,
    },
    /// A document with a newer schema was opened read-only and cannot be saved.
    ReadOnly {
        /// Path of the read-only document.
        path: PathBuf,
        /// Version found in the document.
        found: u64,
        /// Highest version supported by this build.
        supported: u32,
    },
    /// Any other domain error with a human-readable message.
    Other(String),
}

impl DxError {
    /// Build an I/O error with context.
    pub fn io(context: impl Into<String>, source: std::io::Error) -> Self {
        Self::Io {
            context: context.into(),
            source,
        }
    }

    /// Build a JSON error with context.
    pub fn json(context: impl Into<String>, source: serde_json::Error) -> Self {
        Self::Json {
            context: context.into(),
            source,
        }
    }

    /// Build an invalid-input error.
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::InvalidInput(message.into())
    }

    /// Build a generic domain error.
    pub fn other(message: impl Into<String>) -> Self {
        Self::Other(message.into())
    }
}

impl fmt::Display for DxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { context, source } => write!(f, "{context}: {source}"),
            Self::Json { context, source } => write!(f, "{context}: {source}"),
            Self::InvalidInput(message) => write!(f, "invalid input: {message}"),
            Self::UnsupportedSchema { found, supported } => write!(
                f,
                "unsupported settings schema version {found} (supported up to {supported})"
            ),
            Self::ReadOnly {
                path,
                found,
                supported,
            } => write!(
                f,
                "{} uses settings schema version {found}, newer than supported version {supported}; it is opened read-only and will not be overwritten",
                path.display()
            ),
            Self::Other(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for DxError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Json { source, .. } => Some(source),
            Self::InvalidInput(_)
            | Self::UnsupportedSchema { .. }
            | Self::ReadOnly { .. }
            | Self::Other(_) => None,
        }
    }
}

impl From<std::io::Error> for DxError {
    fn from(source: std::io::Error) -> Self {
        Self::io("I/O operation failed", source)
    }
}

impl From<serde_json::Error> for DxError {
    fn from(source: serde_json::Error) -> Self {
        Self::json("JSON operation failed", source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_error_keeps_context_and_source() {
        let err = DxError::io(
            "cannot read settings",
            std::io::Error::new(std::io::ErrorKind::NotFound, "missing"),
        );
        assert_eq!(err.to_string(), "cannot read settings: missing");
        assert!(std::error::Error::source(&err).is_some());
    }

    #[test]
    fn json_error_keeps_context() {
        let source = serde_json::from_str::<serde_json::Value>("{").expect_err("invalid json");
        let err = DxError::json("cannot parse settings", source);
        assert!(err.to_string().starts_with("cannot parse settings:"));
        assert!(std::error::Error::source(&err).is_some());
    }

    #[test]
    fn read_only_error_names_path_and_versions() {
        let err = DxError::ReadOnly {
            path: PathBuf::from(r"C:\data\settings.json"),
            found: 2,
            supported: 1,
        };
        let text = err.to_string();
        assert!(text.contains("schema version 2"));
        assert!(text.contains("supported version 1"));
        assert!(text.contains("read-only"));
        assert!(std::error::Error::source(&err).is_none());
    }

    #[test]
    fn invalid_and_other_are_displayed() {
        assert_eq!(
            DxError::invalid("schema_version must be 1").to_string(),
            "invalid input: schema_version must be 1"
        );
        assert_eq!(DxError::other("boom").to_string(), "boom");
    }

    #[test]
    fn conversions_wrap_io_and_json_errors() {
        let io: DxError = std::io::Error::other("disk").into();
        assert!(matches!(io, DxError::Io { .. }));
        let json: DxError = serde_json::from_str::<serde_json::Value>("]")
            .expect_err("invalid json")
            .into();
        assert!(matches!(json, DxError::Json { .. }));
    }
}
