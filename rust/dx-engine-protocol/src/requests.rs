//! Requests sent from the UI to the Engine.
//!
//! Every request has a stable wire name (`method`) and its own typed parameter
//! struct. Write requests may carry an optional `idempotency_key` in the
//! envelope so a retried request is not applied twice.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::capabilities::Capabilities;
use crate::dto::{CancelTarget, ClientInfo, SettingsValues};
use crate::envelope::TaskId;

/// Handshake parameters. Must be the first request on a connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloRequest {
    /// Identity of the connecting UI process.
    pub client: ClientInfo,
    /// Features the UI supports; negotiated against the Engine's set.
    pub capabilities: Capabilities,
    /// Protocol version the UI speaks.
    pub protocol_version: ClientProtocolVersion,
}

/// Protocol version block inside [`HelloRequest`].
///
/// A plain `major`/`minor` pair instead of a string keeps the handshake
/// tolerant of malformed peers: both fields are numbers and are validated
/// after decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ClientProtocolVersion {
    /// Major version of the protocol the UI speaks.
    pub major: u16,
    /// Minor version of the protocol the UI speaks.
    pub minor: u16,
}

impl From<ClientProtocolVersion> for crate::version::ProtocolVersion {
    fn from(value: ClientProtocolVersion) -> Self {
        Self::new(value.major, value.minor)
    }
}

impl From<crate::version::ProtocolVersion> for ClientProtocolVersion {
    fn from(value: crate::version::ProtocolVersion) -> Self {
        Self {
            major: value.major,
            minor: value.minor,
        }
    }
}

/// Why the Engine is asked to shut down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShutdownReason {
    /// The last UI connection closed.
    ClientExit,
    /// The user chose Quit.
    UserQuit,
    /// The in-app update is about to replace the binaries.
    Update,
    /// The Engine was asked to end the projection session.
    SessionEnd,
    /// Windows is ending the session.
    SystemEnd,
    /// Reason reported by a newer UI that this build does not know.
    #[serde(other)]
    Unknown,
}

/// Cancel an in-flight request or a background task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CancelRequest {
    /// What to cancel.
    pub target: CancelTarget,
}

/// Apply a set of settings changes atomically.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsUpdateRequest {
    /// Partial settings document; only the keys present are changed.
    pub changes: SettingsValues,
}

/// Run device diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceDiagnoseRequest {
    /// Target device serial; `None` = the classic default device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
}

/// Install the phone-side APK on a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInstallApkRequest {
    /// Target device serial; `None` = the classic default device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    /// Reinstall even when the same version is already present.
    #[serde(default)]
    pub force: bool,
}

/// Attach a virtual display with the requested mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayAttachRequest {
    /// Mode width in pixels.
    pub width: u32,
    /// Mode height in pixels.
    pub height: u32,
    /// Refresh rate in Hz.
    pub refresh_hz: u32,
}

/// Detach the virtual display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayDetachRequest {
    /// Display identifier to detach; `None` = the active one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_id: Option<String>,
}

/// Start the projection session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionStartRequest {
    /// Target device serial; `None` = the selected/default device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    /// Restart the session when it is already streaming.
    #[serde(default)]
    pub restart: bool,
}

/// Install an available update (starts the installer handoff).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateInstallRequest {
    /// Version to install; `None` = the latest available release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// Mark announcement items as read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnouncementsReadRequest {
    /// Announcement ids to mark as read. Unknown ids are ignored.
    #[serde(default)]
    pub ids: Vec<String>,
}

/// Answer an ask prompt raised by a waiting task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskAnswerRequest {
    /// Task waiting for the answer.
    pub task_id: TaskId,
    /// Prompt identifier from the `AskPrompt`.
    pub prompt_id: String,
    /// Chosen option value.
    pub choice: String,
}

/// Byte-for-byte accurate USB link speed measurement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticLinkspeedRequest {
    /// Target device serial; `None` = the classic default device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
}

/// Fetch a page of Engine log lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogsGetRequest {
    /// Maximum number of lines to return.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Return lines strictly older than this Unix timestamp in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_ms: Option<u64>,
}

/// Compatibility bridge: fetch UI log lines newer than `since`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UiLogsRequest {
    /// Last sequence number already known to the UI (`0` = from the start).
    #[serde(default)]
    pub since: u64,
}

/// Compatibility bridge: invoke one UI bridge act by its legacy name.
///
/// The act names and payload the page uses (`set`, `start`, `open_url`, ...)
/// are the same as the pre-split in-process bridge; they are forwarded typed
/// through the Engine so validation and state stay in one place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiActRequest {
    /// Legacy bridge act name.
    pub name: String,
    /// Legacy bridge act payload (JSON object, may be absent).
    #[serde(default)]
    pub payload: Value,
}

/// Compatibility bridge: a window-shell event forwarded to the Engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiEventRequest {
    /// Shell event name: `hidden_to_tray`, `shown`, `theme_changed`, `max_changed`.
    pub event: String,
    /// Event payload (JSON object, may be absent).
    #[serde(default)]
    pub payload: Value,
}

/// Window geometry saved by the UI while the window is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGeometry {
    /// Outer window position on the virtual screen, X.
    pub x: i32,
    /// Outer window position on the virtual screen, Y.
    pub y: i32,
    /// Outer window width in logical pixels.
    pub width: u32,
    /// Outer window height in logical pixels.
    pub height: u32,
    /// Whether the window is maximized.
    pub maximized: bool,
}

/// Compatibility bridge: geometry update from the UI host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGeometryRequest {
    /// Latest window geometry.
    pub geometry: UiGeometry,
}

/// Why the UI asked the Engine to run the application shutdown flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiShutdownReason {
    /// The user quit the application.
    Quit,
    /// The machine is powering off.
    PowerOff,
}

/// Compatibility bridge: run the application shutdown flow inside the Engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiShutdownRequest {
    /// Shutdown reason.
    pub reason: UiShutdownReason,
}

/// Every request the UI may send to the Engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "snake_case")]
pub enum Request {
    /// Protocol handshake; must be first.
    Hello(HelloRequest),
    /// Fetch a fresh state snapshot.
    Snapshot,
    /// Fetch the Engine status.
    EngineStatus,
    /// Ask the Engine to stop. The Engine drains tasks, acknowledges, then exits.
    EngineShutdown(ShutdownRequest),
    /// Cancel an in-flight request or background task.
    Cancel(CancelRequest),
    /// Read the full settings document.
    SettingsGet,
    /// Apply settings changes atomically.
    SettingsUpdate(SettingsUpdateRequest),
    /// Reset settings to defaults.
    SettingsReset,
    /// List devices.
    DeviceList,
    /// Refresh the device list from ADB.
    DeviceRefresh,
    /// Run full device diagnostics.
    DeviceDiagnose(DeviceDiagnoseRequest),
    /// Install the phone-side APK.
    DeviceInstallApk(DeviceInstallApkRequest),
    /// Install the USB virtual display driver.
    DeviceInstallUsbDriver,
    /// Attach a virtual display.
    DisplayAttach(DisplayAttachRequest),
    /// Detach a virtual display.
    DisplayDetach(DisplayDetachRequest),
    /// Ask the driver to re-enable the virtual display.
    DisplayVddOn,
    /// Ask the driver to disable the virtual display.
    DisplayVddOff,
    /// Install the virtual display driver bundle from the Engine's assets.
    DisplayInstall,
    /// Uninstall the virtual display driver.
    DisplayUninstall,
    /// Clean up orphan virtual displays left by earlier runs.
    DisplayCleanupOrphans,
    /// Repair the virtual display configuration.
    DisplayFix,
    /// Start the projection session.
    SessionStart(SessionStartRequest),
    /// Stop the projection session.
    SessionStop,
    /// Read the current session state.
    SessionState,
    /// Check GitHub Releases for a newer version.
    UpdateCheck,
    /// Install an available update.
    UpdateInstall(UpdateInstallRequest),
    /// Check the GitHub repository announcements.
    AnnouncementsCheck,
    /// Mark announcement items as read.
    AnnouncementsRead(AnnouncementsReadRequest),
    /// Answer an ask prompt raised by a waiting task.
    TaskAnswer(TaskAnswerRequest),
    /// Measure the USB link speed.
    DiagnosticLinkspeed(DiagnosticLinkspeedRequest),
    /// Run the cursor check diagnostic.
    DiagnosticCursorCheck,
    /// Fetch a page of Engine log lines.
    LogsGet(LogsGetRequest),
    /// Compatibility bridge: fetch the UI state snapshot.
    UiSnapshot,
    /// Compatibility bridge: fetch UI log lines newer than `since`.
    UiLogs(UiLogsRequest),
    /// Compatibility bridge: invoke a UI bridge act.
    UiAct(UiActRequest),
    /// Compatibility bridge: forward a window-shell event.
    UiEvent(UiEventRequest),
    /// Compatibility bridge: save the window geometry.
    UiGeometry(UiGeometryRequest),
    /// Compatibility bridge: initial UI host data (theme, close action, geometry).
    UiBoot,
    /// Compatibility bridge: run the application shutdown flow.
    UiShutdown(UiShutdownRequest),
}

impl Request {
    /// Stable wire name of the request (the `method` tag value).
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Hello(_) => "hello",
            Self::Snapshot => "snapshot",
            Self::EngineStatus => "engine_status",
            Self::EngineShutdown(_) => "engine_shutdown",
            Self::Cancel(_) => "cancel",
            Self::SettingsGet => "settings_get",
            Self::SettingsUpdate(_) => "settings_update",
            Self::SettingsReset => "settings_reset",
            Self::DeviceList => "device_list",
            Self::DeviceRefresh => "device_refresh",
            Self::DeviceDiagnose(_) => "device_diagnose",
            Self::DeviceInstallApk(_) => "device_install_apk",
            Self::DeviceInstallUsbDriver => "device_install_usb_driver",
            Self::DisplayAttach(_) => "display_attach",
            Self::DisplayDetach(_) => "display_detach",
            Self::DisplayVddOn => "display_vdd_on",
            Self::DisplayVddOff => "display_vdd_off",
            Self::DisplayInstall => "display_install",
            Self::DisplayUninstall => "display_uninstall",
            Self::DisplayCleanupOrphans => "display_cleanup_orphans",
            Self::DisplayFix => "display_fix",
            Self::SessionStart(_) => "session_start",
            Self::SessionStop => "session_stop",
            Self::SessionState => "session_state",
            Self::UpdateCheck => "update_check",
            Self::UpdateInstall(_) => "update_install",
            Self::AnnouncementsCheck => "announcements_check",
            Self::AnnouncementsRead(_) => "announcements_read",
            Self::TaskAnswer(_) => "task_answer",
            Self::DiagnosticLinkspeed(_) => "diagnostic_linkspeed",
            Self::DiagnosticCursorCheck => "diagnostic_cursor_check",
            Self::LogsGet(_) => "logs_get",
            Self::UiSnapshot => "ui_snapshot",
            Self::UiLogs(_) => "ui_logs",
            Self::UiAct(_) => "ui_act",
            Self::UiEvent(_) => "ui_event",
            Self::UiGeometry(_) => "ui_geometry",
            Self::UiBoot => "ui_boot",
            Self::UiShutdown(_) => "ui_shutdown",
        }
    }

    /// Whether the request mutates state and therefore benefits from an
    /// idempotency key when retried.
    #[must_use]
    pub const fn is_write(&self) -> bool {
        !matches!(
            self,
            Self::Hello(_)
                | Self::Snapshot
                | Self::EngineStatus
                | Self::SettingsGet
                | Self::DeviceList
                | Self::SessionState
                | Self::AnnouncementsCheck
                | Self::LogsGet(_)
                | Self::DiagnosticLinkspeed(_)
                | Self::UiSnapshot
                | Self::UiLogs(_)
                | Self::UiBoot
        )
    }

    /// First byte of the connection: `hello` may be sent once and must be the
    /// first request; every other request requires a completed handshake.
    #[must_use]
    pub const fn is_handshake(&self) -> bool {
        matches!(self, Self::Hello(_))
    }
}

/// Shutdown request parameters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShutdownRequest {
    /// Why shutdown was requested.
    pub reason: ShutdownReason,
    /// Time the Engine may spend draining running tasks before exiting, in ms.
    #[serde(default)]
    pub grace_ms: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handshake() -> Request {
        Request::Hello(HelloRequest {
            client: ClientInfo {
                name: "DroidExtend".to_string(),
                version: "3.3.2".to_string(),
                pid: 7,
            },
            capabilities: Capabilities::all(),
            protocol_version: ClientProtocolVersion { major: 1, minor: 0 },
        })
    }

    #[test]
    fn handshake_round_trip() {
        let req = handshake();
        let json = serde_json::to_string(&req).expect("serialize");
        assert!(json.starts_with(r#"{"method":"hello","params":"#));
        let back: Request = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, req);
    }

    #[test]
    fn every_request_has_a_unique_wire_name() {
        let requests = [
            handshake(),
            Request::Snapshot,
            Request::EngineStatus,
            Request::EngineShutdown(ShutdownRequest {
                reason: ShutdownReason::UserQuit,
                grace_ms: 1000,
            }),
            Request::Cancel(CancelRequest {
                target: CancelTarget::Task("t".to_string()),
            }),
            Request::SettingsGet,
            Request::SettingsUpdate(SettingsUpdateRequest {
                changes: serde_json::Map::new(),
            }),
            Request::SettingsReset,
            Request::DeviceList,
            Request::DeviceRefresh,
            Request::DeviceDiagnose(DeviceDiagnoseRequest { serial: None }),
            Request::DeviceInstallApk(DeviceInstallApkRequest {
                serial: None,
                force: false,
            }),
            Request::DeviceInstallUsbDriver,
            Request::DisplayAttach(DisplayAttachRequest {
                width: 1920,
                height: 1080,
                refresh_hz: 60,
            }),
            Request::DisplayDetach(DisplayDetachRequest { display_id: None }),
            Request::DisplayVddOn,
            Request::DisplayVddOff,
            Request::DisplayInstall,
            Request::DisplayUninstall,
            Request::DisplayCleanupOrphans,
            Request::DisplayFix,
            Request::SessionStart(SessionStartRequest {
                serial: None,
                restart: false,
            }),
            Request::SessionStop,
            Request::SessionState,
            Request::UpdateCheck,
            Request::UpdateInstall(UpdateInstallRequest { version: None }),
            Request::AnnouncementsCheck,
            Request::AnnouncementsRead(AnnouncementsReadRequest { ids: vec![] }),
            Request::TaskAnswer(TaskAnswerRequest {
                task_id: "t".to_string(),
                prompt_id: "p".to_string(),
                choice: "c".to_string(),
            }),
            Request::DiagnosticLinkspeed(DiagnosticLinkspeedRequest { serial: None }),
            Request::DiagnosticCursorCheck,
            Request::LogsGet(LogsGetRequest {
                limit: None,
                before_ms: None,
            }),
            Request::UiSnapshot,
            Request::UiLogs(UiLogsRequest { since: 3 }),
            Request::UiAct(UiActRequest {
                name: "start".to_string(),
                payload: serde_json::json!({"serial": null}),
            }),
            Request::UiEvent(UiEventRequest {
                event: "hidden_to_tray".to_string(),
                payload: Value::Null,
            }),
            Request::UiGeometry(UiGeometryRequest {
                geometry: UiGeometry {
                    x: 10,
                    y: 20,
                    width: 1280,
                    height: 800,
                    maximized: false,
                },
            }),
            Request::UiBoot,
            Request::UiShutdown(UiShutdownRequest {
                reason: UiShutdownReason::Quit,
            }),
        ];
        let mut names = std::collections::BTreeSet::new();
        for request in &requests {
            let json = serde_json::to_value(request).expect("serialize");
            let tag = json["method"].as_str().expect("method tag");
            assert_eq!(tag, request.name());
            assert_eq!(request.name().to_ascii_lowercase(), request.name());
            assert!(names.insert(tag.to_string()), "duplicate name {tag}");
            let back: Request = serde_json::from_value(json).expect("deserialize");
            assert_eq!(&back, request);
        }
        assert_eq!(requests.len(), 39);
        assert_eq!(names.len(), requests.len());
    }

    #[test]
    fn write_classification_is_conservative() {
        assert!(!Request::Snapshot.is_write());
        assert!(!Request::EngineStatus.is_write());
        assert!(!Request::SettingsGet.is_write());
        assert!(!Request::DeviceList.is_write());
        assert!(!Request::SessionState.is_write());
        assert!(!Request::AnnouncementsCheck.is_write());
        assert!(!Request::LogsGet(LogsGetRequest {
            limit: None,
            before_ms: None,
        })
        .is_write());
        assert!(Request::SettingsUpdate(SettingsUpdateRequest {
            changes: serde_json::Map::new(),
        })
        .is_write());
        assert!(Request::SettingsReset.is_write());
        assert!(Request::SessionStart(SessionStartRequest {
            serial: None,
            restart: false,
        })
        .is_write());
        assert!(Request::SessionStop.is_write());
        assert!(Request::EngineShutdown(ShutdownRequest {
            reason: ShutdownReason::UserQuit,
            grace_ms: 0,
        })
        .is_write());
        assert!(Request::AnnouncementsRead(AnnouncementsReadRequest { ids: vec![] }).is_write());
        assert!(Request::TaskAnswer(TaskAnswerRequest {
            task_id: "t".to_string(),
            prompt_id: "p".to_string(),
            choice: "c".to_string(),
        })
        .is_write());
        assert!(Request::UpdateInstall(UpdateInstallRequest { version: None }).is_write());
        assert!(Request::DeviceInstallApk(DeviceInstallApkRequest {
            serial: None,
            force: false,
        })
        .is_write());
        assert!(Request::DisplayAttach(DisplayAttachRequest {
            width: 1,
            height: 1,
            refresh_hz: 60,
        })
        .is_write());
        assert!(Request::DisplayDetach(DisplayDetachRequest { display_id: None }).is_write());
        assert!(Request::DiagnosticCursorCheck.is_write());
        assert!(!Request::UiSnapshot.is_write());
        assert!(!Request::UiLogs(UiLogsRequest { since: 0 }).is_write());
        assert!(!Request::UiBoot.is_write());
        assert!(Request::UiAct(UiActRequest {
            name: "set".to_string(),
            payload: Value::Null,
        })
        .is_write());
        assert!(Request::UiGeometry(UiGeometryRequest {
            geometry: UiGeometry {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
                maximized: false,
            },
        })
        .is_write());
        assert!(Request::UiShutdown(UiShutdownRequest {
            reason: UiShutdownReason::PowerOff,
        })
        .is_write());
        assert!(handshake().is_handshake());
        assert!(!handshake().is_write());
        assert!(!Request::Snapshot.is_handshake());
    }

    #[test]
    fn unknown_method_is_rejected() {
        let result: Result<Request, _> =
            serde_json::from_str(r#"{"method":"not_a_method","params":{}}"#);
        assert!(result.is_err(), "unknown method must not deserialize");
    }

    #[test]
    fn no_param_requests_accept_missing_params() {
        let req: Request = serde_json::from_str(r#"{"method":"snapshot"}"#).expect("unit");
        assert_eq!(req, Request::Snapshot);
        let req: Request =
            serde_json::from_str(r#"{"method":"settings_update","params":{"changes":{"a":1}}}"#)
                .expect("params");
        assert_eq!(
            req,
            Request::SettingsUpdate(SettingsUpdateRequest {
                changes: serde_json::json!({"a":1})
                    .as_object()
                    .expect("object")
                    .clone(),
            })
        );
    }
}
