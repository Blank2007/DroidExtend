//! Data transfer objects crossing the UI <-> Engine boundary.
//!
//! DTOs expose only what the UI actually displays or counts on; internal
//! structures, handles, pointers and implementation details never appear here.
//! Fields are append-only: unknown fields are ignored on deserialization and
//! new optional fields must carry `#[serde(default)]` so older peers keep
//! working. Enums degrade unknown values to an explicit `Unknown` variant.

use serde::{Deserialize, Serialize};

use crate::capabilities::Capabilities;
use crate::envelope::{RequestId, TaskId};
use crate::error::ProtocolError;
use crate::version::ProtocolVersion;

/// Identity of the running Engine process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineInfo {
    /// Engine build version (the workspace application version).
    pub version: String,
    /// Operating-system process id of the Engine.
    pub pid: u32,
    /// Unix time in milliseconds when the Engine started.
    pub started_at_ms: u64,
}

/// Lifecycle state of the Engine process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineLifecycle {
    /// Process is starting up, services are being initialised.
    Starting,
    /// Services are initialised and the IPC server accepts connections.
    Ready,
    /// Shutdown requested; new work is rejected while running tasks drain.
    Draining,
    /// Engine is stopping; the connection is about to close.
    Stopping,
    /// Engine has stopped (sent on the last event before disconnect, if possible).
    Stopped,
    /// State reported by a newer Engine that this build does not know.
    #[serde(other)]
    Unknown,
}

/// Lifecycle, identity and coarse status of the Engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineStatus {
    /// Current lifecycle state.
    pub lifecycle: EngineLifecycle,
    /// Process identity.
    pub info: EngineInfo,
    /// Revision of the state snapshot this status belongs to.
    pub snapshot_rev: u64,
    /// Features the Engine supports.
    pub capabilities: Capabilities,
    /// Number of non-terminal background tasks currently tracked.
    pub active_tasks: u32,
    /// Whether a projection session is running.
    pub session_running: bool,
}

/// Identity of the UI client during the handshake.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientInfo {
    /// Process name, e.g. `DroidExtend` or a test harness name.
    pub name: String,
    /// UI build version (the workspace application version).
    pub version: String,
    /// Operating-system process id of the UI.
    pub pid: u32,
}

/// Result of the handshake (`hello`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloAck {
    /// Engine identity.
    pub engine: EngineInfo,
    /// Negotiated protocol version (the lower minor of both peers).
    pub protocol: ProtocolVersion,
    /// Capabilities supported by both peers.
    pub capabilities: Capabilities,
    /// Revision of the snapshot the UI should fetch next.
    pub snapshot_rev: u64,
}

/// Connection state of one Android device, as shown by the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceState {
    /// Device is online and usable.
    Connected,
    /// Device is visible but offline or unauthorized.
    Offline,
    /// Device requires the USB debugging authorization on the phone.
    Unauthorized,
    /// Engine is connecting or preparing the device (e.g. installing the APK).
    Connecting,
    /// State reported by a newer Engine that this build does not know.
    #[serde(other)]
    Unknown,
}

/// Summary of one connected or known Android device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSummary {
    /// ADB serial of the device.
    pub serial: String,
    /// Connection state.
    pub state: DeviceState,
    /// Marketing model name, when the device reported it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Android release version, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub android_version: Option<String>,
    /// Physical screen width in pixels, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen_width: Option<u32>,
    /// Physical screen height in pixels, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen_height: Option<u32>,
    /// Whether the Engine currently targets this device.
    #[serde(default)]
    pub selected: bool,
}

/// Device list plus the time it was refreshed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceList {
    /// Currently known devices.
    #[serde(default)]
    pub devices: Vec<DeviceSummary>,
    /// Unix time in milliseconds of the last refresh.
    pub updated_at_ms: u64,
}

/// One display mode offered by the virtual display / settings UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayMode {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Refresh rate in Hz.
    pub refresh_hz: u32,
    /// Short label for the mode, e.g. `1920x1080`.
    pub label: String,
}

/// State of the virtual display managed by the Engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayState {
    /// Whether the virtual display is currently attached to the desktop.
    #[serde(default)]
    pub attached: bool,
    /// Identifier of the attached display, when attached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_id: Option<String>,
    /// Currently applied mode, when attached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<DisplayMode>,
    /// Whether the virtual display driver is installed (`None` = unknown).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vdd_installed: Option<bool>,
    /// Modes the user may select.
    #[serde(default)]
    pub available_modes: Vec<DisplayMode>,
    /// Unix time in milliseconds of the last change.
    pub updated_at_ms: u64,
}

/// Lifecycle phase of the projection session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionPhase {
    /// No session is running.
    Idle,
    /// Session is starting (virtual display, capture, encoder, transport).
    Starting,
    /// Frames are flowing to the phone.
    Streaming,
    /// Session is stopping and resources are being released.
    Stopping,
    /// The session stopped because of an error; see `SessionState::error`.
    Error,
    /// Phase reported by a newer Engine that this build does not know.
    #[serde(other)]
    Unknown,
}

/// Live metrics of the projection session (sent at most about 10 times a second).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SessionStats {
    /// Frames per second delivered to the phone.
    #[serde(default)]
    pub fps: f64,
    /// Requested frame rate.
    #[serde(default)]
    pub target_fps: u32,
    /// End-to-end latency estimate in milliseconds, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<f64>,
    /// Current video bitrate in kbit/s.
    #[serde(default)]
    pub bitrate_kbps: u64,
    /// Frames handed to the transport since session start.
    #[serde(default)]
    pub frames_sent: u64,
    /// Frames dropped since session start.
    #[serde(default)]
    pub dropped_frames: u64,
    /// Unix time in milliseconds of the last frame delivered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_frame_at_ms: Option<u64>,
}

/// State of the projection session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionState {
    /// Current lifecycle phase.
    pub phase: SessionPhase,
    /// Convenience flag: `phase == Streaming`.
    #[serde(default)]
    pub running: bool,
    /// Serial of the device being projected, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_serial: Option<String>,
    /// Mode used by the session, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<DisplayMode>,
    /// Encoder description (e.g. `h264_nvenc`), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoder: Option<String>,
    /// Latest metrics; all zero while idle.
    #[serde(default)]
    pub stats: SessionStats,
    /// Error that moved the session to `Error`, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ProtocolError>,
    /// Unix time in milliseconds of the last change.
    pub updated_at_ms: u64,
}

/// Settings key/value map. Keys and value types belong to the Engine's
/// settings schema; the protocol only transports the document.
pub type SettingsValues = serde_json::Map<String, serde_json::Value>;

/// Full settings document with its revision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsSnapshot {
    /// Monotonic revision; increases with every successful write/reset.
    pub revision: u64,
    /// Current settings values.
    #[serde(default)]
    pub values: SettingsValues,
}

/// Severity of an announcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnouncementLevel {
    /// Ordinary news.
    Info,
    /// Important notice.
    Important,
    /// Warning / action required.
    Warning,
    /// Level reported by a newer Engine that this build does not know.
    #[serde(other)]
    Unknown,
}

/// One visible announcement item. Both Chinese and English texts travel in the
/// same DTO; the UI picks the pair matching the current language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnouncementItem {
    /// Stable announcement id from `announcements.json`.
    pub id: String,
    /// Severity.
    pub level: AnnouncementLevel,
    /// Chinese title.
    pub title: String,
    /// English title, when the repository entry provides one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_en: Option<String>,
    /// Chinese body.
    pub body: String,
    /// English body, when provided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_en: Option<String>,
    /// Optional link URL (already validated by the Engine).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// Chinese link label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_text: Option<String>,
    /// English link label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_text_en: Option<String>,
    /// Publication date (`YYYY-MM-DD`) as written in the repository file.
    pub published_at: String,
    /// Whether the item is pinned to the top.
    #[serde(default)]
    pub pinned: bool,
    /// Whether the user has read this item.
    #[serde(default)]
    pub read: bool,
}

/// Announcement state owned by the Engine (cache, visibility, read state).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnouncementsState {
    /// Whether the user enabled announcement checks in the settings.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Visible items (not expired, matching the version range), pinned first.
    #[serde(default)]
    pub items: Vec<AnnouncementItem>,
    /// Number of unread visible items.
    #[serde(default)]
    pub unseen: u32,
    /// Unix time in milliseconds of the last check attempt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_check_ms: Option<u64>,
    /// Diagnostic of the last failed check; never contains secrets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    /// Unix time in milliseconds when the cache was last refreshed successfully.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetched_at_ms: Option<u64>,
}

fn default_true() -> bool {
    true
}

/// Lifecycle phase of the in-app update flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdatePhase {
    /// No update check has been started yet.
    Idle,
    /// Querying GitHub Releases.
    Checking,
    /// The installed version is current.
    UpToDate,
    /// A newer release is available.
    Available,
    /// Downloading the installer.
    Downloading,
    /// Download finished and verified; ready to install.
    ReadyToInstall,
    /// Installer has been handed off.
    Installing,
    /// Last update operation failed; see `UpdateState::error`.
    Error,
    /// Phase reported by a newer Engine that this build does not know.
    #[serde(other)]
    Unknown,
}

/// Download progress of an update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateProgress {
    /// Bytes downloaded so far.
    pub downloaded: u64,
    /// Total bytes, when the server reported a content length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
}

/// State of the update flow owned by the Engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateState {
    /// Current phase.
    pub phase: UpdatePhase,
    /// Version of the running application.
    pub current_version: String,
    /// Newest available version, when one is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_version: Option<String>,
    /// Release notes (Markdown) of the newest version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Human-facing release page URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_url: Option<String>,
    /// Download progress, when downloading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<UpdateProgress>,
    /// Error of the last failed operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ProtocolError>,
    /// Unix time in milliseconds of the last successful check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked_at_ms: Option<u64>,
}

/// Lifecycle phase of a background task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskPhase {
    /// Accepted and queued.
    Queued,
    /// Executing.
    Running,
    /// Blocked on an ask prompt (`task_answer` required).
    WaitingForInput,
    /// Finished successfully.
    Succeeded,
    /// Finished with an error.
    Failed,
    /// Cancelled on request.
    Cancelled,
    /// Exceeded its deadline.
    TimedOut,
    /// Phase reported by a newer Engine that this build does not know.
    #[serde(other)]
    Unknown,
}

impl TaskPhase {
    /// Whether this phase ends the task (terminal states are never lost).
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Succeeded | Self::Failed | Self::Cancelled | Self::TimedOut
        )
    }
}

/// Progress of a running background task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskProgress {
    /// Completed units.
    pub current: u64,
    /// Total units, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    /// Short non-localized stage hint, e.g. `downloading`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Snapshot of one background task.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskState {
    /// Task identifier; unique while the task is retained by the Engine.
    pub task_id: TaskId,
    /// Coarse task kind, e.g. `session_start`, `update_install`, `device_install_apk`.
    pub kind: String,
    /// Current phase.
    pub phase: TaskPhase,
    /// Progress, when the task reports it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<TaskProgress>,
    /// Error that moved the task to `Failed`/`TimedOut`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ProtocolError>,
    /// Unix time in milliseconds when the task was accepted.
    pub started_at_ms: u64,
    /// Unix time in milliseconds of the last change.
    pub updated_at_ms: u64,
}

/// Acknowledgement of a long-running request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskAccepted {
    /// Identifier used for `cancel` and tracked through `task_update` events.
    pub task_id: TaskId,
}

/// What a `cancel` request refers to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum CancelTarget {
    /// An in-flight request identified by its request id.
    Request(RequestId),
    /// A background task identified by its task id.
    Task(TaskId),
}

/// Outcome of a `cancel` request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CancelOutcome {
    /// Cancellation accepted; the request fails with `cancelled` or the task
    /// moves to `cancelled`.
    Cancelled,
    /// No such in-flight request/task.
    NotFound,
    /// The work had already finished; its result stays valid.
    AlreadyCompleted,
    /// Cancellation arrived too late; the work continues to completion.
    TooLateRunsToCompletion,
    /// Outcome reported by a newer Engine that this build does not know.
    #[serde(other)]
    Unknown,
}

/// Result of a `cancel` request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CancelAck {
    /// What happened to the cancellation.
    pub outcome: CancelOutcome,
}

/// Severity of a log entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    /// Verbose debug line.
    Debug,
    /// Informational line.
    Info,
    /// Warning.
    Warn,
    /// Error.
    Error,
    /// Level reported by a newer Engine that this build does not know.
    #[serde(other)]
    Unknown,
}

/// Which process produced a log entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogSource {
    /// The Engine process.
    Engine,
    /// The UI process.
    Ui,
    /// Source reported by a newer Engine that this build does not know.
    #[serde(other)]
    Unknown,
}

/// One log line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    /// Unix time in milliseconds.
    pub timestamp_ms: u64,
    /// Severity.
    pub level: LogLevel,
    /// Producing process.
    pub source: LogSource,
    /// UTF-8 log text.
    pub text: String,
}

/// A batch of log lines sent through a `logs` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogBatch {
    /// Entries in chronological order.
    #[serde(default)]
    pub entries: Vec<LogEntry>,
    /// Number of lines omitted from this batch because the ring buffer wrapped.
    #[serde(default)]
    pub dropped: u32,
}

/// A page of Engine log lines returned by `logs_get`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogsPage {
    /// Entries in chronological order.
    #[serde(default)]
    pub entries: Vec<LogEntry>,
    /// Pass as `before_ms` to fetch the previous page; `None` at the oldest line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_before_ms: Option<u64>,
}

/// Status of one diagnostic item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticStatus {
    /// Check passed.
    Pass,
    /// Check passed with a warning.
    Warn,
    /// Check failed.
    Fail,
    /// Check was not applicable or not executed.
    Skipped,
    /// Status reported by a newer Engine that this build does not know.
    #[serde(other)]
    Unknown,
}

/// One row of a diagnostic report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticEntry {
    /// Stable item name, e.g. `usb_link_speed`.
    pub name: String,
    /// Outcome.
    pub status: DiagnosticStatus,
    /// Short summary line.
    pub summary: String,
    /// Optional longer detail text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Result of a diagnostic request (device diagnose, link speed, cursor check).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticReport {
    /// Diagnostic kind, e.g. `device`, `linkspeed`, `cursor`.
    pub kind: String,
    /// Report rows.
    #[serde(default)]
    pub entries: Vec<DiagnosticEntry>,
    /// Unix time in milliseconds when the report was produced.
    pub generated_at_ms: u64,
}

/// One answer button of an [`AskPrompt`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskOption {
    /// Value sent back in `task_answer.choice`.
    pub value: String,
    /// Button label (already localized by the Engine).
    pub label: String,
    /// Whether this is the primary/default button.
    #[serde(default)]
    pub primary: bool,
    /// Whether the action is destructive and should be styled as such.
    #[serde(default)]
    pub destructive: bool,
}

/// A question the Engine asks the user while a task is waiting for input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskPrompt {
    /// Identifier referenced by `task_answer.prompt_id`.
    pub prompt_id: String,
    /// Ask kind, e.g. `update_install`, `driver_install`.
    pub kind: String,
    /// Dialog title (already localized by the Engine).
    pub title: String,
    /// Dialog body (already localized by the Engine).
    pub body: String,
    /// Available choices.
    #[serde(default)]
    pub options: Vec<AskOption>,
    /// Value of the default choice, when any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_choice: Option<String>,
}

/// Pending ask prompts shown by the UI as a modal overlay.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AskState {
    /// Pending prompts; the UI shows the first one.
    #[serde(default)]
    pub prompts: Vec<AskPrompt>,
}

/// Complete state snapshot used at handshake and after reconnect.
///
/// `rev` matches `engine.snapshot_rev`; a newer snapshot supersedes older
/// events, and an event with `snapshot_rev` greater than the local snapshot
/// tells the UI to fetch a fresh snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Monotonic snapshot revision.
    pub rev: u64,
    /// Engine status.
    pub engine: EngineStatus,
    /// Settings document.
    pub settings: SettingsSnapshot,
    /// Known devices.
    pub devices: DeviceList,
    /// Virtual display state.
    pub display: DisplayState,
    /// Projection session state.
    pub session: SessionState,
    /// Update flow state.
    pub update: UpdateState,
    /// Announcement state.
    pub announcements: AnnouncementsState,
    /// Pending ask prompts.
    pub ask: AskState,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capabilities::Feature;

    fn engine_info() -> EngineInfo {
        EngineInfo {
            version: "3.3.2".to_string(),
            pid: 4242,
            started_at_ms: 1_700_000_000_000,
        }
    }

    fn sample_announcement() -> AnnouncementItem {
        AnnouncementItem {
            id: "release-3.3.2".to_string(),
            level: AnnouncementLevel::Important,
            title: "重要公告".to_string(),
            title_en: Some("Important".to_string()),
            body: "正文".to_string(),
            body_en: Some("Body".to_string()),
            link: Some("https://github.com/Blank2007/DroidExtend/releases".to_string()),
            link_text: Some("查看".to_string()),
            link_text_en: Some("Open".to_string()),
            published_at: "2026-12-23".to_string(),
            pinned: true,
            read: false,
        }
    }

    #[test]
    fn engine_status_round_trip() {
        let status = EngineStatus {
            lifecycle: EngineLifecycle::Ready,
            info: engine_info(),
            snapshot_rev: 9,
            capabilities: Capabilities::all(),
            active_tasks: 2,
            session_running: true,
        };
        let json = serde_json::to_string(&status).expect("serialize");
        let back: EngineStatus = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, status);
        assert!(json.contains(r#""lifecycle":"ready""#));
    }

    #[test]
    fn unknown_enums_degrade_in_dtos() {
        let status: EngineStatus = serde_json::from_str(
            r#"{"lifecycle":"hibernating","info":{"version":"9.0.0","pid":1,"started_at_ms":2},"snapshot_rev":1,"capabilities":[],"active_tasks":0,"session_running":false}"#,
        )
        .expect("degrades");
        assert_eq!(status.lifecycle, EngineLifecycle::Unknown);
        let phase: TaskPhase = serde_json::from_str("\"paused\"").expect("degrades");
        assert_eq!(phase, TaskPhase::Unknown);
        let outcome: CancelOutcome = serde_json::from_str("\"deferred\"").expect("degrades");
        assert_eq!(outcome, CancelOutcome::Unknown);
        let level: AnnouncementLevel = serde_json::from_str("\"critical\"").expect("degrades");
        assert_eq!(level, AnnouncementLevel::Unknown);
        let log_level: LogLevel = serde_json::from_str("\"trace\"").expect("degrades");
        assert_eq!(log_level, LogLevel::Unknown);
        let source: LogSource = serde_json::from_str("\"plugin\"").expect("degrades");
        assert_eq!(source, LogSource::Unknown);
        let device_state: DeviceState = serde_json::from_str("\"recovery\"").expect("degrades");
        assert_eq!(device_state, DeviceState::Unknown);
        let diagnostic: DiagnosticStatus =
            serde_json::from_str("\"skipped_v2\"").expect("degrades");
        assert_eq!(diagnostic, DiagnosticStatus::Unknown);
        let update_phase: UpdatePhase = serde_json::from_str("\"verifying\"").expect("degrades");
        assert_eq!(update_phase, UpdatePhase::Unknown);
        let session_phase: SessionPhase =
            serde_json::from_str("\"reconnecting\"").expect("degrades");
        assert_eq!(session_phase, SessionPhase::Unknown);
    }

    #[test]
    fn unknown_fields_are_ignored_and_optionals_default() {
        // A future Engine adds fields to every DTO; the old UI must ignore them.
        let item: AnnouncementItem = serde_json::from_str(
            r#"{"id":"a1","level":"info","title":"标题","body":"正文","published_at":"2026-12-23","future_field":{"nested":[1,2,3]}}"#,
        )
        .expect("degrades");
        assert_eq!(item.id, "a1");
        assert!(!item.pinned);
        assert!(!item.read);
        assert!(item.title_en.is_none());
        assert!(item.link.is_none());

        let list: DeviceList = serde_json::from_str(r#"{"updated_at_ms":5}"#).expect("defaults");
        assert!(list.devices.is_empty());
        let batch: LogBatch = serde_json::from_str(r#"{"entries":[],"future":true}"#).expect("ok");
        assert_eq!(batch.dropped, 0);
        let state: AnnouncementsState = serde_json::from_str(r#"{"extra":1}"#).expect("defaults");
        assert!(state.enabled);
        assert!(state.items.is_empty());
        assert_eq!(state.unseen, 0);
    }

    #[test]
    fn session_and_task_dtos_round_trip() {
        let session = SessionState {
            phase: SessionPhase::Streaming,
            running: true,
            device_serial: Some("SERIAL".to_string()),
            mode: Some(DisplayMode {
                width: 1920,
                height: 1080,
                refresh_hz: 60,
                label: "1920x1080".to_string(),
            }),
            encoder: Some("h264_nvenc".to_string()),
            stats: SessionStats {
                fps: 59.8,
                target_fps: 60,
                latency_ms: Some(12.5),
                bitrate_kbps: 18_000,
                frames_sent: 100,
                dropped_frames: 1,
                last_frame_at_ms: Some(1234),
            },
            error: None,
            updated_at_ms: 2222,
        };
        let json = serde_json::to_string(&session).expect("serialize");
        let back: SessionState = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, session);
        assert_eq!(SessionPhase::Streaming, back.phase);
        assert!(back.running);

        let task = TaskState {
            task_id: "t-1".to_string(),
            kind: "update_install".to_string(),
            phase: TaskPhase::Succeeded,
            progress: Some(TaskProgress {
                current: 100,
                total: Some(100),
                message: Some("done".to_string()),
            }),
            error: None,
            started_at_ms: 1,
            updated_at_ms: 2,
        };
        let back: TaskState =
            serde_json::from_str(&serde_json::to_string(&task).expect("serialize"))
                .expect("deserialize");
        assert_eq!(back, task);
        assert!(TaskPhase::Succeeded.is_terminal());
        assert!(TaskPhase::Failed.is_terminal());
        assert!(TaskPhase::Cancelled.is_terminal());
        assert!(TaskPhase::TimedOut.is_terminal());
        assert!(!TaskPhase::Running.is_terminal());
        assert!(!TaskPhase::Queued.is_terminal());
        assert!(!TaskPhase::WaitingForInput.is_terminal());
        assert!(!TaskPhase::Unknown.is_terminal());
    }

    #[test]
    fn announcement_dto_round_trip() {
        let state = AnnouncementsState {
            enabled: true,
            items: vec![sample_announcement()],
            unseen: 1,
            last_check_ms: Some(10),
            last_error: None,
            fetched_at_ms: Some(9),
        };
        let json = serde_json::to_string(&state).expect("serialize");
        let back: AnnouncementsState = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, state);
        assert_eq!(back.items[0].title_en.as_deref(), Some("Important"));
    }

    #[test]
    fn snapshot_round_trip() {
        let snapshot = Snapshot {
            rev: 12,
            engine: EngineStatus {
                lifecycle: EngineLifecycle::Ready,
                info: engine_info(),
                snapshot_rev: 12,
                capabilities: Capabilities::all(),
                active_tasks: 0,
                session_running: false,
            },
            settings: SettingsSnapshot {
                revision: 3,
                values: serde_json::json!({"theme":"system","notify_master":true})
                    .as_object()
                    .expect("object")
                    .clone(),
            },
            devices: DeviceList {
                devices: vec![DeviceSummary {
                    serial: "SERIAL".to_string(),
                    state: DeviceState::Connected,
                    model: Some("Pixel".to_string()),
                    android_version: Some("14".to_string()),
                    screen_width: Some(1080),
                    screen_height: Some(2400),
                    selected: true,
                }],
                updated_at_ms: 20,
            },
            display: DisplayState {
                attached: true,
                display_id: Some("display-1".to_string()),
                mode: Some(DisplayMode {
                    width: 1920,
                    height: 1080,
                    refresh_hz: 60,
                    label: "1920x1080".to_string(),
                }),
                vdd_installed: Some(true),
                available_modes: vec![],
                updated_at_ms: 21,
            },
            session: SessionState {
                phase: SessionPhase::Idle,
                running: false,
                device_serial: None,
                mode: None,
                encoder: None,
                stats: SessionStats::default(),
                error: None,
                updated_at_ms: 22,
            },
            update: UpdateState {
                phase: UpdatePhase::UpToDate,
                current_version: "3.3.2".to_string(),
                latest_version: Some("3.3.2".to_string()),
                notes: None,
                release_url: None,
                progress: None,
                error: None,
                checked_at_ms: Some(23),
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
        };
        let json = serde_json::to_string(&snapshot).expect("serialize");
        let back: Snapshot = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, snapshot);
    }

    #[test]
    fn hello_and_diagnostics_round_trip() {
        let ack = HelloAck {
            engine: engine_info(),
            protocol: ProtocolVersion::new(1, 0),
            capabilities: Capabilities::new([Feature::Logs, Feature::Settings]),
            snapshot_rev: 4,
        };
        let back: HelloAck = serde_json::from_str(&serde_json::to_string(&ack).expect("serialize"))
            .expect("deserialize");
        assert_eq!(back, ack);

        let report = DiagnosticReport {
            kind: "linkspeed".to_string(),
            entries: vec![DiagnosticEntry {
                name: "usb_link_speed".to_string(),
                status: DiagnosticStatus::Warn,
                summary: "150 Mbps".to_string(),
                detail: None,
            }],
            generated_at_ms: 7,
        };
        let back: DiagnosticReport =
            serde_json::from_str(&serde_json::to_string(&report).expect("serialize"))
                .expect("deserialize");
        assert_eq!(back, report);

        let prompt = AskPrompt {
            prompt_id: "p-1".to_string(),
            kind: "update_install".to_string(),
            title: "安装更新".to_string(),
            body: "现在安装 3.3.3？".to_string(),
            options: vec![
                AskOption {
                    value: "install".to_string(),
                    label: "安装".to_string(),
                    primary: true,
                    destructive: false,
                },
                AskOption {
                    value: "later".to_string(),
                    label: "稍后".to_string(),
                    primary: false,
                    destructive: false,
                },
            ],
            default_choice: Some("later".to_string()),
        };
        let ask = AskState {
            prompts: vec![prompt],
        };
        let back: AskState = serde_json::from_str(&serde_json::to_string(&ask).expect("serialize"))
            .expect("deserialize");
        assert_eq!(back, ask);
    }

    #[test]
    fn cancel_and_log_dtos_round_trip() {
        let target = CancelTarget::Task("t-9".to_string());
        let back: CancelTarget =
            serde_json::from_str(&serde_json::to_string(&target).expect("serialize"))
                .expect("deserialize");
        assert_eq!(back, target);
        let json = serde_json::to_string(&CancelTarget::Request(5)).expect("serialize");
        assert_eq!(json, r#"{"kind":"request","id":5}"#);

        let batch = LogBatch {
            entries: vec![LogEntry {
                timestamp_ms: 1,
                level: LogLevel::Warn,
                source: LogSource::Engine,
                text: "line".to_string(),
            }],
            dropped: 3,
        };
        let back: LogBatch =
            serde_json::from_str(&serde_json::to_string(&batch).expect("serialize"))
                .expect("deserialize");
        assert_eq!(back, batch);
        let page = LogsPage {
            entries: batch.entries.clone(),
            next_before_ms: Some(0),
        };
        let back: LogsPage =
            serde_json::from_str(&serde_json::to_string(&page).expect("serialize"))
                .expect("deserialize");
        assert_eq!(back, page);
        let ack = CancelAck {
            outcome: CancelOutcome::AlreadyCompleted,
        };
        let back: CancelAck =
            serde_json::from_str(&serde_json::to_string(&ack).expect("serialize"))
                .expect("deserialize");
        assert_eq!(back, ack);
    }
}
