//! Stable error codes, structured diagnostic context and version conflicts.
//!
//! The error code is the contract: the UI maps codes to localized copy and
//! never parses [`ProtocolError::message`]. Messages are short English
//! diagnostics for logs and tests; they, and every context field, must never
//! contain credentials, tokens or user-specific absolute paths.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::envelope::TaskId;
use crate::version::ProtocolVersion;

/// Stable machine-readable error code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// Malformed request or parameter value.
    InvalidArgument,
    /// The referenced device, display, task, announcement or log entry does not exist.
    NotFound,
    /// The Engine is busy (another operation is running, settings are locked, ...).
    Busy,
    /// The operating system or the Engine denied the operation.
    Permission,
    /// A required OS resource (driver, pipe, file, device resource) is missing or exhausted.
    Resource,
    /// Transport-level failure: disconnect, framing or serialization error.
    Ipc,
    /// Unexpected internal failure of the Engine.
    Internal,
    /// The peer protocol version is not supported; see [`ErrorContext::version`].
    VersionIncompatible,
    /// The operation was cancelled before it completed.
    Cancelled,
    /// The operation did not finish within the deadline.
    Timeout,
    /// Code sent by a newer peer that this build does not know.
    #[serde(other)]
    Unknown,
}

impl ErrorCode {
    /// Wire name of the code (matches its serde representation).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidArgument => "invalid_argument",
            Self::NotFound => "not_found",
            Self::Busy => "busy",
            Self::Permission => "permission",
            Self::Resource => "resource",
            Self::Ipc => "ipc",
            Self::Internal => "internal",
            Self::VersionIncompatible => "version_incompatible",
            Self::Cancelled => "cancelled",
            Self::Timeout => "timeout",
            Self::Unknown => "unknown",
        }
    }

    /// Whether a retry without changing anything can reasonably succeed.
    #[must_use]
    pub const fn is_retryable(self) -> bool {
        matches!(
            self,
            Self::Busy | Self::Resource | Self::Ipc | Self::Timeout
        )
    }
}

/// Upgrade guidance accompanying a [`VersionConflict`].
///
/// The UI localizes this value; the protocol never carries finished sentences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpgradeGuidance {
    /// The other side speaks a newer minor protocol: this application needs an update.
    UpgradeApplication,
    /// The other side speaks an older protocol than supported: the peer needs an update.
    UpgradePeer,
    /// The peers have different major protocol versions and must be shipped together.
    IncompatibleBuilds,
}

impl fmt::Display for UpgradeGuidance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UpgradeApplication => "upgrade the application to a newer build",
            Self::UpgradePeer => "update the peer process to a matching build",
            Self::IncompatibleBuilds => "install matching UI and Engine builds",
        })
    }
}

/// Structured description of an incompatible protocol handshake.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionConflict {
    /// Protocol version supported by the side reporting the error.
    pub local: ProtocolVersion,
    /// Protocol version announced by the other side.
    pub peer: ProtocolVersion,
    /// What has to be upgraded to reconnect.
    pub guidance: UpgradeGuidance,
}

impl fmt::Display for VersionConflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "protocol version {} is incompatible with {} ({})",
            self.peer, self.local, self.guidance
        )
    }
}

/// Structured, non-sensitive diagnostic context of a [`ProtocolError`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ErrorContext {
    /// Request/method name that failed, e.g. `session_start`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<String>,
    /// Parameter name that was rejected, e.g. `mode`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// Task the error belongs to, when it originated from a background task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Whether the caller may retry the same request unchanged.
    #[serde(default)]
    pub retryable: bool,
    /// Suggested delay before retrying, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_after_ms: Option<u64>,
    /// Present when `code == VersionIncompatible`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<VersionConflict>,
}

/// Protocol-level error: a stable [`ErrorCode`] plus non-localized diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolError {
    /// Stable error code; the UI branches on this value only.
    pub code: ErrorCode,
    /// Short English diagnostic for logs/tests; not a user-facing string.
    pub message: String,
    /// Optional structured context (boxed to keep the error value small).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<Box<ErrorContext>>,
}

impl ProtocolError {
    /// Creates an error with a diagnostic message and no context.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            context: None,
        }
    }

    /// Attaches structured context.
    #[must_use]
    pub fn with_context(mut self, context: ErrorContext) -> Self {
        self.context = Some(Box::new(context));
        self
    }

    /// `invalid_argument` error.
    pub fn invalid_argument(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidArgument, message)
    }

    /// `not_found` error.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    /// `busy` error.
    pub fn busy(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Busy, message)
    }

    /// `permission` error.
    pub fn permission(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Permission, message)
    }

    /// `resource` error.
    pub fn resource(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Resource, message)
    }

    /// `ipc` error.
    pub fn ipc(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Ipc, message)
    }

    /// `internal` error.
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }

    /// `cancelled` error.
    pub fn cancelled(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Cancelled, message)
    }

    /// `timeout` error.
    pub fn timeout(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Timeout, message)
    }

    /// `version_incompatible` error carrying the conflict and its guidance.
    #[must_use]
    pub fn version_incompatible(conflict: VersionConflict) -> Self {
        let message = conflict.to_string();
        Self::new(ErrorCode::VersionIncompatible, message).with_context(ErrorContext {
            retryable: false,
            operation: Some("hello".to_string()),
            version: Some(conflict),
            ..ErrorContext::default()
        })
    }

    /// Whether retrying the same request can reasonably succeed.
    #[must_use]
    pub fn is_retryable(&self) -> bool {
        self.context
            .as_ref()
            .is_some_and(|context| context.retryable)
            || self.code.is_retryable()
    }
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.message)?;
        if let Some(context) = &self.context {
            if let Some(operation) = &context.operation {
                write!(f, " (operation: {operation})")?;
            }
            if let Some(field) = &context.field {
                write!(f, " (field: {field})")?;
            }
            if let Some(task_id) = &context.task_id {
                write!(f, " (task: {task_id})")?;
            }
            if let Some(retry_after_ms) = context.retry_after_ms {
                write!(f, " (retry after {retry_after_ms} ms)")?;
            }
        }
        Ok(())
    }
}

impl std::error::Error for ProtocolError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::UpgradeGuidance::UpgradeApplication;

    #[test]
    fn wire_names_match_serde() {
        let codes = [
            (ErrorCode::InvalidArgument, "invalid_argument"),
            (ErrorCode::NotFound, "not_found"),
            (ErrorCode::Busy, "busy"),
            (ErrorCode::Permission, "permission"),
            (ErrorCode::Resource, "resource"),
            (ErrorCode::Ipc, "ipc"),
            (ErrorCode::Internal, "internal"),
            (ErrorCode::VersionIncompatible, "version_incompatible"),
            (ErrorCode::Cancelled, "cancelled"),
            (ErrorCode::Timeout, "timeout"),
            (ErrorCode::Unknown, "unknown"),
        ];
        for (code, name) in codes {
            assert_eq!(code.as_str(), name);
            let json = serde_json::to_string(&code).expect("serialize");
            assert_eq!(json, format!("\"{name}\""));
            let back: ErrorCode = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(back, code);
        }
    }

    #[test]
    fn unknown_error_code_degrades_to_unknown() {
        let code: ErrorCode = serde_json::from_str("\"quota_exceeded\"").expect("degrades");
        assert_eq!(code, ErrorCode::Unknown);
        let error: ProtocolError =
            serde_json::from_str(r#"{"code":"quota_exceeded","message":"from a newer engine"}"#)
                .expect("degrades");
        assert_eq!(error.code, ErrorCode::Unknown);
        assert_eq!(error.message, "from a newer engine");
        assert!(error.context.is_none());
    }

    #[test]
    fn retryable_classification() {
        for code in [
            ErrorCode::Busy,
            ErrorCode::Resource,
            ErrorCode::Ipc,
            ErrorCode::Timeout,
        ] {
            assert!(code.is_retryable(), "{code:?}");
        }
        for code in [
            ErrorCode::InvalidArgument,
            ErrorCode::NotFound,
            ErrorCode::Permission,
            ErrorCode::Internal,
            ErrorCode::VersionIncompatible,
            ErrorCode::Cancelled,
            ErrorCode::Unknown,
        ] {
            assert!(!code.is_retryable(), "{code:?}");
        }
        let hinted = ProtocolError::not_found("gone").with_context(ErrorContext {
            retryable: true,
            retry_after_ms: Some(250),
            ..ErrorContext::default()
        });
        assert!(hinted.is_retryable());
        assert!(!ProtocolError::not_found("gone").is_retryable());
    }

    #[test]
    fn display_and_round_trip() {
        let error = ProtocolError::busy("another session is active").with_context(ErrorContext {
            operation: Some("session_start".to_string()),
            field: Some("serial".to_string()),
            task_id: Some("task-7".to_string()),
            retryable: true,
            retry_after_ms: Some(1500),
            version: None,
        });
        let text = error.to_string();
        assert!(text.contains("busy: another session is active"));
        assert!(text.contains("operation: session_start"));
        assert!(text.contains("field: serial"));
        assert!(text.contains("task: task-7"));
        assert!(text.contains("retry after 1500 ms"));
        let json = serde_json::to_string(&error).expect("serialize");
        let back: ProtocolError = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, error);
        let bare = ProtocolError::timeout("no reply");
        assert_eq!(bare.to_string(), "timeout: no reply");
        let json = serde_json::to_string(&bare).expect("serialize");
        assert_eq!(json, r#"{"code":"timeout","message":"no reply"}"#);
    }

    #[test]
    fn version_incompatible_carries_conflict_and_guidance() {
        let conflict = VersionConflict {
            local: ProtocolVersion::new(1, 0),
            peer: ProtocolVersion::new(2, 0),
            guidance: UpgradeApplication,
        };
        let error = ProtocolError::version_incompatible(conflict.clone());
        assert_eq!(error.code, ErrorCode::VersionIncompatible);
        assert!(!error.is_retryable());
        let context = error.context.clone().expect("context");
        assert_eq!(context.operation.as_deref(), Some("hello"));
        assert_eq!(context.version, Some(conflict));
        let guidance: UpgradeGuidance =
            serde_json::from_str("\"upgrade_application\"").expect("guidance");
        assert_eq!(guidance, UpgradeApplication);
        assert!(guidance.to_string().contains("upgrade"));
        let decoded: ProtocolError =
            serde_json::from_str(&serde_json::to_string(&error).expect("serialize"))
                .expect("deserialize");
        assert_eq!(decoded.code, ErrorCode::VersionIncompatible);
        let guidances: Vec<String> = [
            UpgradeGuidance::UpgradeApplication,
            UpgradeGuidance::UpgradePeer,
            UpgradeGuidance::IncompatibleBuilds,
        ]
        .iter()
        .map(|g| serde_json::to_string(g).expect("serialize"))
        .collect();
        assert_eq!(
            guidances,
            [
                "\"upgrade_application\"",
                "\"upgrade_peer\"",
                "\"incompatible_builds\""
            ]
        );
    }
}
