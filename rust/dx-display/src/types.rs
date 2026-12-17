//! Shared value types for display control, VDD lifecycle, repair and self-healing.
//!
//! Every public report type can be rendered as JSON with its `to_json` helper so
//! the `dx-app display` CLI and the stage reports share one field vocabulary.
//! The JSON field names follow the Python host (`win_display.py` / `vdd.py`)
//! where a field already existed, so existing diagnostics remain comparable.

use dx_core::serde_json::{json, Value};

/// One monitor subdevice enumerated under a display adapter.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MonitorInfo {
    /// GDI monitor device name (`\\?\DISPLAY#...`).
    pub name: String,
    /// Monitor description reported by Windows.
    pub desc: String,
    /// Monitor device identifier (hardware id / device path); carries `MTT1337` for MttVDD.
    pub id: String,
}

impl MonitorInfo {
    /// Render as a JSON object with `name`, `desc` and `id`.
    pub fn to_json(&self) -> Value {
        json!({ "name": self.name, "desc": self.desc, "id": self.id })
    }
}

/// A display adapter known to Windows, whether or not it is currently attached.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AdapterInfo {
    /// GDI device name such as `\\.\DISPLAY1`.
    pub name: String,
    /// Adapter description shown by Windows.
    pub desc: String,
    /// `DISPLAY_DEVICE_*` state flags.
    pub flags: u32,
    /// Adapter device identifier (hardware id or PnP path).
    pub id: String,
    /// True when the adapter is attached to the desktop.
    pub attached: bool,
    /// True when the adapter owns the primary desktop.
    pub primary: bool,
    /// Monitor subdevices enumerated under this adapter.
    pub modes: Vec<MonitorInfo>,
}

impl AdapterInfo {
    /// Render as a JSON object with the adapter and monitor fields.
    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "desc": self.desc,
            "flags": self.flags,
            "id": self.id,
            "attached": self.attached,
            "primary": self.primary,
            "modes": self.modes.iter().map(MonitorInfo::to_json).collect::<Vec<_>>(),
        })
    }
}

/// A width/height/refresh-rate triple reported by a display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DisplayMode {
    /// Horizontal pixels.
    pub width: u32,
    /// Vertical pixels.
    pub height: u32,
    /// Refresh rate in Hz (0 when unknown).
    pub hz: u32,
}

impl DisplayMode {
    /// Construct a mode triple.
    #[must_use]
    pub fn new(width: u32, height: u32, hz: u32) -> Self {
        Self { width, height, hz }
    }

    /// Render as `[width, height, hz]`, the shape used by Python diagnostics.
    pub fn to_json(&self) -> Value {
        json!([self.width, self.height, self.hz])
    }
}

/// The mode a display currently runs, including its desktop position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CurrentMode {
    /// Horizontal pixels.
    pub width: u32,
    /// Vertical pixels.
    pub height: u32,
    /// Refresh rate in Hz.
    pub hz: u32,
    /// Desktop origin X.
    pub x: i32,
    /// Desktop origin Y.
    pub y: i32,
    /// Bits per pixel.
    pub bpp: u32,
}

impl CurrentMode {
    /// Render as a JSON object.
    pub fn to_json(&self) -> Value {
        json!({
            "width": self.width,
            "height": self.height,
            "hz": self.hz,
            "x": self.x,
            "y": self.y,
            "bpp": self.bpp,
        })
    }
}

/// A display rectangle in physical desktop coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DesktopRect {
    /// Left edge.
    pub left: i32,
    /// Top edge.
    pub top: i32,
    /// Right edge (exclusive).
    pub right: i32,
    /// Bottom edge (exclusive).
    pub bottom: i32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Refresh rate in Hz.
    pub hz: u32,
}

impl DesktopRect {
    /// Render as a JSON object with left/top/right/bottom/width/height/hz.
    pub fn to_json(&self) -> Value {
        json!({
            "left": self.left,
            "top": self.top,
            "right": self.right,
            "bottom": self.bottom,
            "width": self.width,
            "height": self.height,
            "hz": self.hz,
        })
    }
}

/// A live monitor together with the adapter and monitor identity behind it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MonitorRow {
    /// GDI display name (`\\.\DISPLAYn`).
    pub name: String,
    /// Adapter description.
    pub desc: String,
    /// Adapter device identifier.
    pub id: String,
    /// True for the primary desktop display.
    pub primary: bool,
    /// First monitor description under the adapter.
    pub monitor: String,
    /// Current desktop rectangle.
    pub rect: DesktopRect,
}

impl MonitorRow {
    /// Render as a JSON object with the rect fields flattened at the top level
    /// (matching the Python `live_monitors()` dictionaries).
    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "desc": self.desc,
            "id": self.id,
            "primary": self.primary,
            "monitor": self.monitor,
            "left": self.rect.left,
            "top": self.rect.top,
            "right": self.rect.right,
            "bottom": self.rect.bottom,
            "width": self.rect.width,
            "height": self.rect.height,
            "hz": self.rect.hz,
        })
    }
}

/// Bounding rectangle of every live monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Bounds {
    /// Minimum left edge.
    pub left: i32,
    /// Minimum top edge.
    pub top: i32,
    /// Maximum right edge.
    pub right: i32,
    /// Maximum bottom edge.
    pub bottom: i32,
}

impl Bounds {
    /// Render as a JSON object.
    pub fn to_json(&self) -> Value {
        json!({ "left": self.left, "top": self.top, "right": self.right, "bottom": self.bottom })
    }
}

/// One CCD path (active or inactive) with its resolved names and mode.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PathRow {
    /// Index in the CCD path array.
    pub idx: usize,
    /// True when the path drives an active source.
    pub active: bool,
    /// GDI source device name (`\\.\DISPLAYn`), empty when unavailable.
    pub source: String,
    /// Friendly target name or device path, empty when unavailable.
    pub target: String,
    /// Output technology name (for example `INDIRECT_WIRED`).
    pub tech: String,
    /// True when the target is available.
    pub available: bool,
    /// Source mode size when the path resolves to a source mode.
    pub size: Option<(u32, u32)>,
    /// Target refresh rate when the path resolves to a target mode.
    pub hz: Option<f64>,
    /// Adapter LUID formatted as `HIGH:LOW`.
    pub adapter_id: String,
}

impl PathRow {
    /// Render as a JSON object.
    pub fn to_json(&self) -> Value {
        json!({
            "idx": self.idx,
            "active": self.active,
            "source": self.source,
            "target": self.target,
            "tech": self.tech,
            "available": self.available,
            "size": self.size.map(|(w, h)| json!([w, h])),
            "hz": self.hz,
            "adapter": self.adapter_id,
        })
    }
}

/// Request to attach (switch on) or detach (switch off) a display.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AttachRequest {
    /// GDI display name (`\\.\DISPLAYn`) to operate on.
    pub device: String,
    /// True to switch the display on, false to switch it off.
    pub enable: bool,
    /// Optional preferred mode when enabling.
    pub prefer: Option<DisplayMode>,
}

/// Result of attaching a display.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AttachedDisplay {
    /// GDI display name that ended up on the desktop.
    pub device: String,
    /// Desktop rectangle read back after the attach, when available.
    pub rect: Option<DesktopRect>,
}

/// An adapter that looks like another product's virtual display.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ForeignAdapter {
    /// GDI display name.
    pub name: String,
    /// Adapter description.
    pub desc: String,
}

impl ForeignAdapter {
    /// Render as a JSON object.
    pub fn to_json(&self) -> Value {
        json!({ "name": self.name, "desc": self.desc })
    }
}

/// One PnP display device node enumerated through SetupAPI/Configuration Manager.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PnpNode {
    /// PnP instance id such as `ROOT\DISPLAY\0001` (never hard-coded).
    pub id: String,
    /// Device status text (`OK`, `Error`, ...).
    pub status: String,
    /// Friendly name (`Virtual Display Driver`).
    pub name: String,
    /// Hardware ids reported for this node; ownership is decided from these.
    pub hardware_ids: Vec<String>,
    /// True when `CM_Get_DevNode_Status` reports `DN_STARTED`.
    pub started: bool,
    /// `CM_Get_DevNode_Status` problem code (22 = disabled, 0 = none).
    pub problem: u32,
}

impl PnpNode {
    /// Render as a JSON object; `hardware_ids` is included for diagnostics.
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "status": self.status,
            "name": self.name,
            "hardware_ids": self.hardware_ids,
            "started": self.started,
            "problem": self.problem,
        })
    }
}

/// Lifecycle state of the virtual display driver installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VddState {
    /// No installed driver, no staged files.
    Missing,
    /// Driver sources are staged under `tools/vdd`, but no files/settings yet.
    Download,
    /// Driver files and settings XML exist, but no PnP node.
    Staged,
    /// The PnP device node exists (enabled or disabled), but no adapter.
    Node,
    /// Our adapter is enumerated and usable.
    Ready,
}

impl VddState {
    /// Lowercase machine-readable state name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Download => "download",
            Self::Staged => "staged",
            Self::Node => "node",
            Self::Ready => "ready",
        }
    }
}

/// Snapshot of the virtual display driver installation and runtime state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VddStatus {
    /// True when the current process is elevated.
    pub admin: bool,
    /// Lifecycle state.
    pub state: VddState,
    /// Our PnP device nodes (matched by hardware id, never by instance number).
    pub node: Vec<PnpNode>,
    /// True when the first node is started, false when disabled, None when unknown.
    pub enabled: Option<bool>,
    /// Our display adapter, when enumerated.
    pub adapter: Option<AdapterInfo>,
    /// True when `C:\VirtualDisplayDriver\vdd_settings.xml` exists.
    pub files: bool,
    /// Look-alike adapters that were ignored while our adapter is absent.
    pub foreign: Vec<ForeignAdapter>,
}

impl VddStatus {
    /// True when the driver is ready (adapter present).
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.state == VddState::Ready
    }

    /// Render as a JSON object.
    pub fn to_json(&self) -> Value {
        json!({
            "admin": self.admin,
            "state": self.state.as_str(),
            "node": self.node.iter().map(PnpNode::to_json).collect::<Vec<_>>(),
            "enabled": self.enabled,
            "adapter": self.adapter.as_ref().map(AdapterInfo::to_json),
            "files": self.files,
            "foreign": self.foreign.iter().map(ForeignAdapter::to_json).collect::<Vec<_>>(),
        })
    }
}

/// Result of an install, uninstall or enable/disable operation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VddOperation {
    /// True when the operation succeeded and the expected state was observed.
    pub ok: bool,
    /// Script/process exit code when one was available.
    pub code: Option<i32>,
    /// User-facing message (empty on success unless the operation explains itself).
    pub message: String,
    /// Captured script log text.
    pub log: String,
    /// Status snapshot read after the operation.
    pub status: Option<VddStatus>,
}

impl VddOperation {
    /// Render as a JSON object.
    pub fn to_json(&self) -> Value {
        json!({
            "ok": self.ok,
            "code": self.code,
            "message": self.message,
            "log": self.log,
            "status": self.status.as_ref().map(VddStatus::to_json),
        })
    }
}

/// Kind of repair invoked through `--fix-display` or the repair entry points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepairMode {
    /// Normal repair (`--fix-display`): release the display and disable the node.
    Full,
    /// Shutdown fast path: same essential steps, bounded by a two-second budget.
    Fast,
}

/// Outcome of releasing the virtual display and optionally disabling its node.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReleaseResult {
    /// True when every step that applied succeeded.
    pub ok: bool,
    /// Human-readable notes in the order they were produced.
    pub notes: Vec<String>,
    /// Display names detached from the desktop.
    pub detached: Vec<String>,
    /// True when an MttVDD node was disabled.
    pub node_disabled: bool,
}

impl ReleaseResult {
    /// Render as a JSON object.
    pub fn to_json(&self) -> Value {
        json!({
            "ok": self.ok,
            "notes": self.notes,
            "detached": self.detached,
            "node_disabled": self.node_disabled,
        })
    }
}

/// Outcome of the lightweight `--fix-display` entry point.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FixDisplayResult {
    /// Process exit code (0 repaired, 1 failed or another copy is running).
    pub code: u8,
    /// True when another DroidExtend window was found and nothing was touched.
    pub running: bool,
    /// Details of the release steps.
    pub release: ReleaseResult,
    /// Message shown to the user (also printed when `--no-box` / `DX_NO_BOX` is set).
    pub message: String,
}

/// Report from startup self-heal of a previous unclean exit, or from the
/// shutdown (power-off) clean-up.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SelfHealReport {
    /// True when a `.dx-running` marker existed before this run.
    pub dirty: bool,
    /// True when the driver was enabled without an adapter and a node restart
    /// was attempted.
    pub node_restart_attempted: bool,
    /// True when a device node was restarted because the adapter was missing.
    pub node_restarted: bool,
    /// Display release outcome when the marker existed.
    pub release: Option<ReleaseResult>,
    /// Human-readable log lines produced during the heal.
    pub notes: Vec<String>,
    /// Startup self-heal only: `Some(true)` when the run marker was written,
    /// `Some(false)` when writing it failed, `None` for power-off.
    pub marker_written: Option<bool>,
    /// Power-off only: `Some(true)` when the run marker was removed (or did not
    /// exist), `Some(false)` when removal failed, `None` when release failed
    /// and the marker was deliberately kept for the next start.
    pub marker_removed: Option<bool>,
    /// Overall success: the marker was handled and, when dirty, the leftovers
    /// were cleaned up with the driver node no longer enabled.
    pub ok: bool,
}

impl SelfHealReport {
    /// Render as a JSON object.
    pub fn to_json(&self) -> Value {
        json!({
            "dirty": self.dirty,
            "node_restart_attempted": self.node_restart_attempted,
            "node_restarted": self.node_restarted,
            "release": self.release.as_ref().map(ReleaseResult::to_json),
            "notes": self.notes,
            "marker_written": self.marker_written,
            "marker_removed": self.marker_removed,
            "ok": self.ok,
        })
    }
}

/// One entry of `display scan` output.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScanRow {
    /// Adapter info.
    pub adapter: AdapterInfo,
    /// True when the adapter matches the shared ownership predicate.
    pub ours: bool,
    /// True when the adapter looks like another product's virtual display.
    pub foreign: bool,
    /// Current mode when attached.
    pub current: Option<CurrentMode>,
}

impl ScanRow {
    /// Render as a JSON object.
    pub fn to_json(&self) -> Value {
        json!({
            "name": self.adapter.name,
            "desc": self.adapter.desc,
            "id": self.adapter.id,
            "attached": self.adapter.attached,
            "primary": self.adapter.primary,
            "ours": self.ours,
            "foreign": self.foreign,
            "monitor": self.adapter.modes.first().map(|m| m.desc.clone()).unwrap_or_default(),
            "current": self.current.as_ref().map(CurrentMode::to_json),
        })
    }
}

/// A requested placement of the extension screen relative to the primary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Position {
    /// Right of the primary (default).
    Right,
    /// Left of the primary.
    Left,
    /// Above the primary.
    Above,
    /// Below the primary.
    Below,
    /// Absolute desktop coordinates.
    Custom(i32, i32),
}

impl Position {
    /// Parse `right`, `left`, `above`, `below` or `X,Y`.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "right" => Some(Self::Right),
            "left" => Some(Self::Left),
            "above" => Some(Self::Above),
            "below" => Some(Self::Below),
            other => {
                let (x, y) = other.split_once(',')?;
                Some(Self::Custom(x.trim().parse().ok()?, y.trim().parse().ok()?))
            }
        }
    }
}

/// Request to bring the extension display up at a size and position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyRequest {
    /// Wanted width in pixels.
    pub width: u32,
    /// Wanted height in pixels.
    pub height: u32,
    /// Wanted refresh rate in Hz.
    pub hz: u32,
    /// Placement relative to the primary monitor.
    pub position: Position,
    /// Gap in pixels between primary and the extension screen.
    pub gap: i32,
}

/// Result of resolving and applying a mode to a display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveOutcome {
    /// Effective width.
    pub width: u32,
    /// Effective height.
    pub height: u32,
    /// Effective refresh rate.
    pub hz: u32,
    /// User-facing note when the request had to be adjusted; None when exact.
    pub note: Option<String>,
    /// True when Windows is expected to accept the mode as-is.
    pub usable: bool,
    /// Some(true): appended to the XML and a driver restart is needed;
    /// Some(false): already in the XML but not yet read by the driver;
    /// None: not written (or not applicable).
    pub added: Option<bool>,
}

/// Effective placement a retarget call asked Windows for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestedPlacement {
    /// Effective width after mode resolution.
    pub width: u32,
    /// Effective height after mode resolution.
    pub height: u32,
    /// Effective refresh rate after mode resolution.
    pub hz: u32,
    /// Requested desktop x coordinate.
    pub left: i32,
    /// Requested desktop y coordinate.
    pub top: i32,
}

impl RequestedPlacement {
    /// Render as a JSON object.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "width": self.width,
            "height": self.height,
            "hz": self.hz,
            "left": self.left,
            "top": self.top,
        })
    }
}

/// Outcome of a retarget request against a running session.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RetargetResult {
    /// True when the display actually changed (mode/refresh/position differ from
    /// the state observed before the call).
    pub changed: bool,
    /// True when the request was already in effect.
    pub unchanged: bool,
    /// True when the effective requested size, refresh rate and position are all
    /// in effect.
    pub applied: bool,
    /// True when Windows kept the effective mode but placed the display somewhere
    /// other than the requested coordinates (for example snapping an overlapping
    /// custom position next to the primary monitor).
    pub position_adjusted: bool,
    /// Effective request (resolved mode plus computed position), when one was made.
    pub requested: Option<RequestedPlacement>,
    /// Rect observed after the operation, when available.
    pub rect: Option<DesktopRect>,
    /// Notes for the log and the report.
    pub notes: Vec<String>,
}

impl RetargetResult {
    /// Render as a JSON object, keeping the original fields
    /// (`changed`/`unchanged`/`rect`/`notes`) and adding the verification fields.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "changed": self.changed,
            "unchanged": self.unchanged,
            "applied": self.applied,
            "position_adjusted": self.position_adjusted,
            "requested": self.requested.map(|r| r.to_json()),
            "rect": self.rect.map(|rect| rect.to_json()),
            "notes": self.notes,
        })
    }
}

/// Extension-screen activation outcome, including retries and driver restarts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExtendResult {
    /// GDI display name that ended up on the desktop (may differ after a restart).
    pub device: String,
    /// Final desktop rectangle.
    pub rect: Option<DesktopRect>,
    /// Effective mode applied.
    pub mode: Option<DisplayMode>,
    /// True when the device node was restarted while retrying.
    pub node_restarted: bool,
    /// Task log lines in order.
    pub notes: Vec<String>,
}

impl ExtendResult {
    /// Render as a JSON object.
    pub fn to_json(&self) -> Value {
        json!({
            "device": self.device,
            "rect": self.rect.as_ref().map(DesktopRect::to_json),
            "mode": self.mode.map(|m| m.to_json()),
            "node_restarted": self.node_restarted,
            "notes": self.notes,
        })
    }
}

/// Target selected for mirror mode (the physical monitor to capture).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MirrorTarget {
    /// Live monitor selected.
    pub monitor: Option<MonitorRow>,
    /// Note explaining the selection (or why none was available).
    pub note: Option<String>,
}

impl MirrorTarget {
    /// Render as a JSON object.
    pub fn to_json(&self) -> Value {
        json!({
            "monitor": self.monitor.as_ref().map(MonitorRow::to_json),
            "note": self.note,
        })
    }
}

/// Target selected for mirror mode is available through [`crate::policy::select_mirror_target`].
pub const STAGE4_TYPES_VERSION: u32 = 1;
