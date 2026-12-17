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
    /// An external adb command failed or could not be executed.
    Adb {
        /// Exit code reported by adb, when the process exited normally.
        code: Option<i32>,
        /// Diagnostic text from adb or from the transport layer.
        msg: String,
    },
    /// A Win32 display configuration or topology operation failed.
    Display(String),
    /// A virtual display driver lifecycle, mode-table or PnP operation failed.
    Vdd(String),
    /// An operation exceeded its deadline and the child process was stopped.
    Timeout {
        /// Short name of the operation that timed out.
        what: &'static str,
        /// Deadline in milliseconds.
        ms: u64,
    },
    /// An operation was cancelled by the caller.
    Cancelled,
    /// A feature or input is not supported by this build.
    Unsupported(String),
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

    /// Build an adb failure error.
    pub fn adb(code: Option<i32>, msg: impl Into<String>) -> Self {
        Self::Adb {
            code,
            msg: msg.into(),
        }
    }

    /// Build a display configuration failure error.
    pub fn display(message: impl Into<String>) -> Self {
        Self::Display(message.into())
    }

    /// Build a virtual display driver failure error.
    pub fn vdd(message: impl Into<String>) -> Self {
        Self::Vdd(message.into())
    }

    /// Build a timeout error for an operation with a millisecond budget.
    pub fn timeout(what: &'static str, ms: u64) -> Self {
        Self::Timeout { what, ms }
    }

    /// Build a cancellation error.
    pub fn cancelled() -> Self {
        Self::Cancelled
    }

    /// Build an unsupported-feature error.
    pub fn unsupported(what: impl Into<String>) -> Self {
        Self::Unsupported(what.into())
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
            Self::Adb { code, msg } => match code {
                Some(code) => write!(f, "adb failed (code {code}): {msg}"),
                None => write!(f, "adb failed: {msg}"),
            },
            Self::Display(message) => write!(f, "display: {message}"),
            Self::Vdd(message) => write!(f, "vdd: {message}"),
            Self::Timeout { what, ms } => {
                write!(f, "adb timed out after {ms} ms: {what}")
            }
            Self::Cancelled => write!(f, "operation cancelled"),
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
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
            | Self::Adb { .. }
            | Self::Display(_)
            | Self::Vdd(_)
            | Self::Timeout { .. }
            | Self::Cancelled
            | Self::Unsupported(_)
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

    #[test]
    fn adb_timeout_cancel_and_unsupported_display() {
        assert_eq!(
            DxError::adb(Some(1), "device offline").to_string(),
            "adb failed (code 1): device offline"
        );
        assert_eq!(
            DxError::adb(None, "program missing").to_string(),
            "adb failed: program missing"
        );
        assert_eq!(
            DxError::timeout("devices", 25_000).to_string(),
            "adb timed out after 25000 ms: devices"
        );
        assert_eq!(DxError::cancelled().to_string(), "operation cancelled");
        assert_eq!(
            DxError::unsupported("zip64").to_string(),
            "unsupported: zip64"
        );
        assert!(std::error::Error::source(&DxError::cancelled()).is_none());
    }
}
