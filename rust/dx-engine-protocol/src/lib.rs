//! Typed UI <-> Engine protocol for DroidExtend.
//!
//! This crate is the single source of truth for what crosses the named-pipe
//! boundary between the UI process and the Engine process:
//!
//! - [`envelope`]: one JSON envelope for requests, responses and events
//!   (`protocol_version`, `request_id`, `kind`, optional `task_id`, `seq`,
//!   `timestamp`, `idempotency_key`, typed `payload`).
//! - [`requests`]: every typed request the UI may send.
//! - [`responses`]: success payloads and structured failures.
//! - [`events`]: sequenced Engine events plus their delivery policy
//!   (never dropped / coalescable / droppable).
//! - [`dto`]: UI-facing data transfer objects; append-only and tolerant of
//!   unknown fields and enum values.
//! - [`error`]: stable error codes and upgrade guidance, separate from
//!   user-facing wording.
//! - [`version`]: `MAJOR.MINOR` protocol versioning and negotiation.
//! - [`capabilities`]: feature negotiation between UI and Engine.
//!
//! The crate deliberately depends only on `serde`/`serde_json` and never on
//! `dx-protocol`.
//!
//! # Message example
//!
//! ```
//! use dx_engine_protocol::{Envelope, Message, Request, Response, ResponseData};
//!
//! let envelope = Envelope::request(1, &Request::Snapshot).expect("encode");
//! let json = serde_json::to_string(&envelope).expect("serialize");
//! let back: Envelope = serde_json::from_str(&json).expect("parse");
//! assert_eq!(back.decode().expect("decode"), Message::Request(Request::Snapshot));
//!
//! let reply = Envelope::response(1, &Response::ok(ResponseData::Done)).expect("encode");
//! assert_eq!(reply.kind, dx_engine_protocol::MessageKind::Response);
//! ```

pub mod capabilities;
pub mod dto;
pub mod envelope;
pub mod error;
pub mod events;
pub mod requests;
pub mod responses;
pub mod version;

pub use capabilities::{Capabilities, Feature};
pub use dto::{
    AnnouncementItem, AnnouncementLevel, AnnouncementsState, AskOption, AskPrompt, AskState,
    CancelAck, CancelOutcome, CancelTarget, ClientInfo, DeviceList, DeviceState, DeviceSummary,
    DiagnosticEntry, DiagnosticReport, DiagnosticStatus, DisplayMode, DisplayState, EngineInfo,
    EngineLifecycle, EngineStatus, HelloAck, LogBatch, LogEntry, LogLevel, LogSource, LogsPage,
    SessionPhase, SessionState, SessionStats, SettingsSnapshot, SettingsValues, Snapshot,
    TaskAccepted, TaskPhase, TaskProgress, TaskState, UpdatePhase, UpdateProgress, UpdateState,
};
pub use envelope::{
    Envelope, Message, MessageKind, RequestId, TaskId, EVENT_REQUEST_ID, MAX_IDEMPOTENCY_KEY_LEN,
    MAX_TASK_ID_LEN,
};
pub use error::{ErrorCode, ErrorContext, ProtocolError, UpgradeGuidance, VersionConflict};
pub use events::{
    CoalesceKey, EngineStateEvent, Event, EventDelivery, MetricsEvent, TaskUpdateEvent, UiEvent,
};
pub use requests::{
    AnnouncementsReadRequest, CancelRequest, ClientProtocolVersion, DeviceDiagnoseRequest,
    DeviceInstallApkRequest, DiagnosticLinkspeedRequest, DisplayAttachRequest,
    DisplayDetachRequest, HelloRequest, LogsGetRequest, Request, SessionStartRequest,
    SettingsUpdateRequest, ShutdownReason, ShutdownRequest, TaskAnswerRequest, UiActRequest,
    UiEventRequest, UiGeometry, UiGeometryRequest, UiLogsRequest, UiShutdownReason,
    UiShutdownRequest, UpdateInstallRequest,
};
pub use responses::{Response, ResponseData, UiBootReply, UiReply};
pub use version::{
    ProtocolVersion, SupportWindow, VersionCompatibility, VersionParseError, PROTOCOL_MAJOR,
    PROTOCOL_MINOR, PROTOCOL_VERSION, SUPPORTED_MAX_MINOR, SUPPORTED_MIN_MINOR, SUPPORT_WINDOW,
};

/// Crate name used by workspace self-description checks.
pub const CRATE_NAME: &str = "dx-engine-protocol";

/// One-line responsibility of this crate.
pub const RESPONSIBILITY: &str = "Typed UI <-> Engine protocol: envelope, requests, responses, events, DTOs, error codes, version and capability negotiation";

/// Crate version, matching the workspace version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_self_description() {
        assert_eq!(CRATE_NAME, "dx-engine-protocol");
        assert!(!RESPONSIBILITY.trim().is_empty());
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn protocol_version_is_stable() {
        assert_eq!(PROTOCOL_MAJOR, 1);
        assert_eq!(PROTOCOL_MINOR, 0);
        assert_eq!(PROTOCOL_VERSION, ProtocolVersion::new(1, 0));
        assert_eq!(
            SUPPORT_WINDOW.negotiate(ProtocolVersion::new(1, 0)),
            Ok(PROTOCOL_VERSION)
        );
        assert_eq!(SUPPORT_WINDOW.min_minor, SUPPORTED_MIN_MINOR);
        assert_eq!(SUPPORT_WINDOW.max_minor, SUPPORTED_MAX_MINOR);
    }
}
