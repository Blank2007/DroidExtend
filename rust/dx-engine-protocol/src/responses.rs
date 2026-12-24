//! Responses sent from the Engine to the UI.
//!
//! Every response is either a success carrying typed [`ResponseData`] or a
//! failure carrying a structured [`ProtocolError`]; never both. Operations that
//! run longer than the request deadline are acknowledged with
//! [`ResponseData::TaskAccepted`] and reported through `task_update` events.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::dto::{
    AnnouncementsState, AskState, CancelAck, DeviceList, DiagnosticReport, DisplayState,
    EngineStatus, HelloAck, LogsPage, SessionState, SettingsSnapshot, Snapshot, TaskAccepted,
    TaskState, UpdateState,
};
use crate::error::ProtocolError;
use crate::requests::UiGeometry;

/// Compatibility bridge payload (opaque JSON shaped by the bridge contract).
///
/// `ui_snapshot` carries the snapshot object, `ui_logs` the log array and
/// `ui_act` the act outcome object `{result, theme_changed, quit, dark}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiReply {
    /// Bridge payload.
    pub value: Value,
}

/// Compatibility bridge: initial host data the UI needs before its first poll.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiBootReply {
    /// Whether the resolved appearance is dark.
    pub dark: bool,
    /// Close-button action (`ask`, `tray` or `quit`).
    pub close_action: String,
    /// Saved window geometry, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry: Option<UiGeometry>,
    /// UI language code (`zh` or `en`).
    pub lang: String,
    /// Engine/application version string.
    pub version: String,
    /// Engine process id.
    pub pid: u32,
    /// Unix epoch milliseconds when the Engine process started (diagnostics).
    #[serde(default)]
    pub started_at_ms: u64,
}

/// Payload of a successful response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ResponseData {
    /// Handshake result.
    Hello(Box<HelloAck>),
    /// Full state snapshot.
    Snapshot(Box<Snapshot>),
    /// Engine status.
    EngineStatus(Box<EngineStatus>),
    /// Generic success without payload (settings reset, session stop, etc.).
    Done,
    /// Long-running operation accepted.
    TaskAccepted(TaskAccepted),
    /// Cancel outcome.
    Cancel(CancelAck),
    /// Settings document.
    Settings(Box<SettingsSnapshot>),
    /// Device list.
    DeviceList(Box<DeviceList>),
    /// Virtual display state.
    Display(Box<DisplayState>),
    /// Projection session state.
    Session(Box<SessionState>),
    /// Update state.
    Update(Box<UpdateState>),
    /// Announcement state.
    Announcements(Box<AnnouncementsState>),
    /// Task state.
    Task(Box<TaskState>),
    /// Log page.
    Logs(Box<LogsPage>),
    /// Diagnostic report.
    Diagnostic(Box<DiagnosticReport>),
    /// Compatibility bridge payload.
    Ui(UiReply),
    /// Compatibility bridge host bootstrap data.
    UiBoot(Box<UiBootReply>),
}

impl ResponseData {
    /// Stable wire name (`type` tag value).
    #[must_use]
    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::Hello(_) => "hello",
            Self::Snapshot(_) => "snapshot",
            Self::EngineStatus(_) => "engine_status",
            Self::Done => "done",
            Self::TaskAccepted(_) => "task_accepted",
            Self::Cancel(_) => "cancel",
            Self::Settings(_) => "settings",
            Self::DeviceList(_) => "device_list",
            Self::Display(_) => "display",
            Self::Session(_) => "session",
            Self::Update(_) => "update",
            Self::Announcements(_) => "announcements",
            Self::Task(_) => "task",
            Self::Logs(_) => "logs",
            Self::Diagnostic(_) => "diagnostic",
            Self::Ui(_) => "ui",
            Self::UiBoot(_) => "ui_boot",
        }
    }
}

/// Result of a request: exactly one of `data` or `error` is present.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    /// Success payload.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<ResponseData>,
    /// Failure payload.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ProtocolError>,
}

impl Response {
    /// Success response.
    #[must_use]
    pub fn ok(data: ResponseData) -> Self {
        Self {
            data: Some(data),
            error: None,
        }
    }

    /// Failure response.
    #[must_use]
    pub fn err(error: ProtocolError) -> Self {
        Self {
            data: None,
            error: Some(error),
        }
    }

    /// Whether this is a success response.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        self.data.is_some() && self.error.is_none()
    }

    /// Checks the invariant that exactly one of `data`/`error` is present.
    pub fn validate(&self) -> Result<(), ProtocolError> {
        match (&self.data, &self.error) {
            (Some(_), None) | (None, Some(_)) => Ok(()),
            (Some(_), Some(_)) => Err(ProtocolError::invalid_argument(
                "response carries both data and error",
            )),
            (None, None) => Err(ProtocolError::invalid_argument(
                "response carries neither data nor error",
            )),
        }
    }

    /// Consumes the response, returning the success payload or the error.
    pub fn into_result(self) -> Result<ResponseData, ProtocolError> {
        let Response { data, error } = self;
        match (data, error) {
            (Some(data), None) => Ok(data),
            (None, Some(error)) => Err(error),
            (Some(_), Some(error)) => Err(error),
            (None, None) => Err(ProtocolError::invalid_argument(
                "response carries neither data nor error",
            )),
        }
    }
}

/// Type of the ask overlay carried by snapshots.
pub type SnapshotAsk = AskState;

/// Type of the device list carried by snapshots.
pub type SnapshotDevices = DeviceList;

/// Type of the task state carried by task updates.
pub type TaskStateResponse = TaskState;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capabilities::Capabilities;
    use crate::dto::{
        AnnouncementsState, AskState, DeviceList, DisplayState, EngineInfo, EngineLifecycle,
        EngineStatus, SessionPhase, SessionState, SessionStats, SettingsSnapshot, UpdatePhase,
        UpdateState,
    };
    use crate::error::ErrorCode;
    use crate::version::ProtocolVersion;

    fn empty_snapshot() -> Snapshot {
        Snapshot {
            rev: 1,
            engine: EngineStatus {
                lifecycle: EngineLifecycle::Ready,
                info: EngineInfo {
                    version: "3.3.2".to_string(),
                    pid: 1,
                    started_at_ms: 1,
                },
                snapshot_rev: 1,
                capabilities: Capabilities::all(),
                active_tasks: 0,
                session_running: false,
            },
            settings: SettingsSnapshot {
                revision: 0,
                values: serde_json::Map::new(),
            },
            devices: DeviceList {
                devices: vec![],
                updated_at_ms: 1,
            },
            display: DisplayState {
                attached: false,
                display_id: None,
                mode: None,
                vdd_installed: None,
                available_modes: vec![],
                updated_at_ms: 1,
            },
            session: SessionState {
                phase: SessionPhase::Idle,
                running: false,
                device_serial: None,
                mode: None,
                encoder: None,
                stats: SessionStats::default(),
                error: None,
                updated_at_ms: 1,
            },
            update: UpdateState {
                phase: UpdatePhase::Idle,
                current_version: "3.3.2".to_string(),
                latest_version: None,
                notes: None,
                release_url: None,
                progress: None,
                error: None,
                checked_at_ms: None,
            },
            announcements: AnnouncementsState {
                enabled: true,
                items: vec![],
                unseen: 0,
                last_check_ms: None,
                last_error: None,
                fetched_at_ms: None,
            },
            ask: AskState::default(),
        }
    }

    #[test]
    fn response_data_round_trip() {
        let values = vec![
            ResponseData::Hello(Box::new(HelloAck {
                engine: EngineInfo {
                    version: "3.3.2".to_string(),
                    pid: 1,
                    started_at_ms: 1,
                },
                protocol: ProtocolVersion::new(1, 0),
                capabilities: Capabilities::all(),
                snapshot_rev: 1,
            })),
            ResponseData::Snapshot(Box::new(empty_snapshot())),
            ResponseData::Done,
            ResponseData::TaskAccepted(TaskAccepted {
                task_id: "t-1".to_string(),
            }),
            ResponseData::Cancel(CancelAck {
                outcome: crate::dto::CancelOutcome::NotFound,
            }),
            ResponseData::Settings(Box::new(SettingsSnapshot {
                revision: 2,
                values: serde_json::json!({"theme":"dark"})
                    .as_object()
                    .expect("object")
                    .clone(),
            })),
            ResponseData::DeviceList(Box::new(DeviceList {
                devices: vec![],
                updated_at_ms: 1,
            })),
            ResponseData::Update(Box::new(UpdateState {
                phase: UpdatePhase::UpToDate,
                current_version: "3.3.2".to_string(),
                latest_version: Some("3.3.2".to_string()),
                notes: None,
                release_url: None,
                progress: None,
                error: None,
                checked_at_ms: None,
            })),
            ResponseData::Logs(Box::new(LogsPage {
                entries: vec![],
                next_before_ms: None,
            })),
        ];
        for data in values {
            let response = Response::ok(data);
            response.validate().expect("valid");
            let json = serde_json::to_string(&response).expect("serialize");
            let back: Response = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(back, response);
            let payload = serde_json::to_value(&response).expect("value");
            assert_eq!(
                payload["data"]["type"].as_str(),
                Some(response.data.as_ref().expect("data").type_name())
            );
        }
    }

    #[test]
    fn error_response_round_trip() {
        let response = Response::err(ProtocolError::not_found("unknown task"));
        assert!(!response.is_ok());
        response.validate().expect("valid");
        let json = serde_json::to_string(&response).expect("serialize");
        let back: Response = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, response);
        assert_eq!(
            back.error.as_ref().map(|e| e.code),
            Some(ErrorCode::NotFound)
        );
        assert_eq!(
            back.into_result(),
            Err(ProtocolError::not_found("unknown task"))
        );
    }

    #[test]
    fn invalid_responses_are_rejected_by_validate() {
        let neither = Response {
            data: None,
            error: None,
        };
        assert_eq!(
            neither.validate().map_err(|e| e.code),
            Err(ErrorCode::InvalidArgument)
        );
        let both = Response {
            data: Some(ResponseData::Done),
            error: Some(ProtocolError::internal("boom")),
        };
        assert_eq!(
            both.validate().map_err(|e| e.code),
            Err(ErrorCode::InvalidArgument)
        );
        assert!(Response {
            data: None,
            error: None,
        }
        .into_result()
        .is_err());
    }

    #[test]
    fn done_serializes_without_params() {
        let response = Response::ok(ResponseData::Done);
        let json = serde_json::to_value(&response).expect("value");
        assert_eq!(json["data"]["type"], "done");
        assert_eq!(
            serde_json::to_value(ResponseData::TaskAccepted(TaskAccepted {
                task_id: "t".to_string()
            }))
            .expect("value")["type"],
            "task_accepted"
        );
    }
}
