//! High-level display backend: CCD/DEVMODE control, VDD lifecycle, extend and
//! retarget flows, shared by the \`display\` CLI and later session stages.
//!
//! The behaviour mirrors the Python host (\`win_display.py\` + \`session.py\`):
//! mode resolution with one driver restart when a size has to be added to the
//! mode table, activation retries around Windows' display-config lock, the
//! last-resort device-node restart, and position math relative to the primary
//! monitor.

use std::thread;
use std::time::Duration;

use dx_core::paths::PathResolver;
use dx_core::{DxError, Result};

use crate::ownership;
use crate::policy;
use crate::types::{
    ApplyRequest, AttachRequest, AttachedDisplay, Bounds, DesktopRect, DisplayMode, ExtendResult,
    MirrorTarget, MonitorRow, PathRow, Position, RequestedPlacement, ResolveOutcome,
    RetargetResult, ScanRow, VddOperation, VddState, VddStatus,
};
use crate::vdd::{Vdd, DEFAULT_SETTINGS_DIR};
use crate::win32;
use crate::xml;

/// Timeout used when waiting for the adapter after a driver restart.
pub const RELOAD_TIMEOUT: Duration = Duration::from_secs(25);
/// Timeout used when waiting for the adapter after a device-node restart.
pub const RESTART_TIMEOUT: Duration = Duration::from_secs(25);
/// Timeout used when waiting for the adapter after enabling the node.
pub const ENABLE_TIMEOUT: Duration = Duration::from_secs(25);
/// Timeout used when waiting for the adapter to disappear after disabling.
pub const DISABLE_TIMEOUT: Duration = Duration::from_secs(20);

/// One-line description of a VDD lifecycle state (Chinese UI copy, matching
/// \`vdd.summary_line\` in the Python host).
#[must_use]
pub fn summary_line(state: VddState) -> &'static str {
    match state {
        VddState::Missing => "未准备驱动文件",
        VddState::Download => "驱动文件就绪，尚未安装",
        VddState::Staged => "已复制到 C:\\VirtualDisplayDriver，等待安装设备",
        VddState::Node => "设备节点存在，但屏幕未激活",
        VddState::Ready => "虚拟显示器已就绪",
    }
}

/// Human-readable name for a \`ChangeDisplaySettingsExW\` return code.
#[must_use]
pub fn disp_change_name(rc: i32) -> String {
    let name = match rc {
        0 => "DISP_CHANGE_SUCCESSFUL",
        1 => "DISP_CHANGE_RESTART",
        -1 => "DISP_CHANGE_FAILED",
        -2 => "DISP_CHANGE_BADMODE",
        -3 => "DISP_CHANGE_NOTUPDATED",
        -4 => "DISP_CHANGE_BADFLAGS",
        -5 => "DISP_CHANGE_BADPARAM",
        -6 => "DISP_CHANGE_BADDUALVIEW",
        _ => return rc.to_string(),
    };
    format!("{name} ({rc})")
}

/// Choose the mode to request when enabling a display.
///
/// Callers can pass an explicit preference; otherwise the stored (registry)
/// mode is mapped onto the modes the driver actually advertises with
/// \`closest_mode\` (area first), never blindly reused.
#[must_use]
pub fn mode_for_attach(
    advertised: &[DisplayMode],
    stored: Option<DisplayMode>,
    prefer: Option<DisplayMode>,
) -> Option<DisplayMode> {
    if let Some(mode) = prefer {
        if advertised.is_empty() {
            return Some(mode);
        }
        return policy::closest_mode(advertised, mode.width, mode.height, mode.hz);
    }
    let base = stored?;
    if advertised.is_empty() {
        return Some(base);
    }
    policy::closest_mode(advertised, base.width, base.height, base.hz)
}

/// High-level display control facade.
#[derive(Debug, Clone)]
pub struct DisplayBackend {
    vdd: Vdd,
}

impl DisplayBackend {
    /// Build from a path resolver: program root, data directory and the
    /// default VDD settings directory.
    #[must_use]
    pub fn from_resolver(resolver: &PathResolver) -> Self {
        let _ = win32::set_dpi_aware();
        Self {
            vdd: Vdd::from_resolver(resolver),
        }
    }

    /// Wrap an existing VDD handle.
    #[must_use]
    pub fn new(vdd: Vdd) -> Self {
        let _ = win32::set_dpi_aware();
        Self { vdd }
    }

    /// Build with explicit root, data directory and settings directory.
    #[must_use]
    pub fn with_settings(
        root: &std::path::Path,
        data_dir: &std::path::Path,
        settings_dir: &std::path::Path,
    ) -> Self {
        let _ = win32::set_dpi_aware();
        Self {
            vdd: Vdd::with_settings(root, data_dir, settings_dir),
        }
    }

    /// Underlying VDD handle.
    #[must_use]
    pub fn vdd(&self) -> &Vdd {
        &self.vdd
    }

    /// Snapshot of driver state (adapter, owned nodes, look-alike adapters).
    #[must_use]
    pub fn status(&self) -> VddStatus {
        self.vdd.status()
    }

    /// Enumerate every display adapter with ownership flags.
    #[must_use]
    pub fn scan(&self) -> Vec<ScanRow> {
        let adapters = win32::enum_adapters();
        adapters
            .into_iter()
            .map(|adapter| {
                let ours = ownership::is_our_adapter(&adapter);
                let foreign = ownership::is_foreign_adapter(&adapter);
                let current = if adapter.attached {
                    win32::current_mode(&adapter.name)
                } else {
                    None
                };
                ScanRow {
                    adapter,
                    ours,
                    foreign,
                    current,
                }
            })
            .collect()
    }

    /// Live monitors on the desktop.
    #[must_use]
    pub fn monitors(&self) -> Vec<MonitorRow> {
        win32::live_monitors()
    }

    /// Bounding rectangle of the desktop.
    #[must_use]
    pub fn bounds(&self) -> Option<Bounds> {
        win32::desktop_bounds()
    }

    /// Active CCD paths.
    pub fn paths(&self) -> Result<Vec<PathRow>> {
        win32::ccd_paths(2).map_err(DxError::display)
    }

    /// Pick the mirror-mode capture target.
    #[must_use]
    pub fn mirror_target(&self, wanted: Option<&str>) -> MirrorTarget {
        let live = win32::live_monitors();
        let selected = policy::mirror_target(&live, wanted);
        let note = match &selected {
            None => Some("找不到任何活动的显示器".to_string()),
            Some(m) => match wanted {
                Some(w) if !m.name.eq_ignore_ascii_case(w) => Some(format!(
                    "找不到显示器 {w}，改用 {} ({})",
                    m.name,
                    if m.monitor.is_empty() {
                        &m.desc
                    } else {
                        &m.monitor
                    }
                )),
                _ => None,
            },
        };
        MirrorTarget {
            monitor: selected,
            note,
        }
    }

    /// Attach (enable) or detach (disable) a display through DEVMODE.
    pub fn attach(&self, req: &AttachRequest) -> Result<AttachedDisplay> {
        let device = req.device.trim();
        self.ensure_owned_device(device, "attach")?;
        let rc = self.attach_rc(device, req.enable, req.prefer)?;
        if !req.enable {
            let rect = win32::desktop_rect(device);
            return Ok(AttachedDisplay {
                device: device.to_string(),
                rect,
            });
        }
        thread::sleep(Duration::from_millis(300));
        if let Some(rect) = win32::desktop_rect(device) {
            let rect = Some(self.ensure_attach_mode(device, rect, req.prefer)?);
            return Ok(AttachedDisplay {
                device: device.to_string(),
                rect,
            });
        }
        // MttVDD answers DISP_CHANGE_FAILED (-1) for ChangeDisplaySettingsEx
        // on a detached indirect display (verified on real hardware, even
        // after the screen was attached before), so fall back to the Extend
        // topology like the Python `_put_on_desktop` does. This is safe here:
        // `ensure_owned_device` above already limited the target to our own
        // screen, and the Extend topology never detaches other displays.
        let topo_rc = win32::extend_topology();
        thread::sleep(Duration::from_millis(700));
        if let Some(rect) = win32::desktop_rect(device) {
            let rect = Some(self.ensure_attach_mode(device, rect, req.prefer)?);
            return Ok(AttachedDisplay {
                device: device.to_string(),
                rect,
            });
        }
        Err(DxError::display(format!(
            "激活显示器 {} 失败（ChangeDisplaySettingsEx rc={}，扩展拓扑 rc={}）",
            device,
            disp_change_name(rc),
            disp_change_name(topo_rc)
        )))
    }

    /// Low-level attach returning the raw \`ChangeDisplaySettingsExW\` code.
    pub fn attach_rc(
        &self,
        device: &str,
        enable: bool,
        prefer: Option<DisplayMode>,
    ) -> Result<i32> {
        self.ensure_owned_device(device, "attach")?;
        let mode = if enable {
            let advertised = win32::available_modes(device);
            let stored =
                win32::base_mode(device).map(|m| DisplayMode::new(m.width, m.height, m.hz));
            mode_for_attach(&advertised, stored, prefer)
        } else {
            None
        };
        win32::attach_device(device, enable, mode)
    }

    /// Make sure an enabled display really runs the requested mode.
    ///
    /// The Extend-topology fallback brings the screen up at whatever mode
    /// Windows stored for it, ignoring the DEVMODE we passed (verified on real
    /// hardware: asking for 1600x900@120 came back as 1920x1080@90). When a
    /// preference was given, map it onto the advertised modes exactly like
    /// `attach_rc` does and switch the screen to it. Without a preference the
    /// mode Windows picked is kept as-is.
    fn ensure_attach_mode(
        &self,
        device: &str,
        rect: DesktopRect,
        prefer: Option<DisplayMode>,
    ) -> Result<DesktopRect> {
        let Some(want) = prefer else {
            return Ok(rect);
        };
        let advertised = win32::available_modes(device);
        let stored = win32::base_mode(device).map(|m| DisplayMode::new(m.width, m.height, m.hz));
        let target = mode_for_attach(&advertised, stored, Some(want)).unwrap_or(want);
        if rect.width == target.width && rect.height == target.height && rect.hz == target.hz {
            return Ok(rect);
        }
        let mut noop = |_: &str| {};
        let rc = self.set_mode_retry(
            device,
            target.width,
            target.height,
            target.hz,
            rect.left,
            rect.top,
            4,
            &mut noop,
        );
        let after = win32::desktop_rect(device)
            .ok_or_else(|| DxError::display(format!("显示器 {device} 切换模式后从桌面上消失了")))?;
        if after.width != target.width || after.height != target.height || after.hz != target.hz {
            return Err(DxError::display(format!(
                "显示器 {device} 已放上桌面，但没能切到请求的 {}x{}@{}（ChangeDisplaySettingsEx rc={}，实际是 {}x{}@{}）",
                target.width,
                target.height,
                target.hz,
                disp_change_name(rc),
                after.width,
                after.height,
                after.hz
            )));
        }
        Ok(after)
    }

    /// Detach a display from the desktop through CCD.
    pub fn detach(&self, device: &str) -> Result<bool> {
        let name = device.trim();
        self.ensure_owned_device(name, "detach")?;
        win32::ccd_detach(name).map_err(DxError::display)
    }

    /// Refuse to touch anything that is not our own MttVDD display.
    ///
    /// ADR-006: every display mutation is scoped to MttVDD. Physical monitors
    /// and third-party virtual displays (GameViewer, MuMu, ...) are rejected
    /// before any Windows display API is called.
    fn ensure_owned_device(&self, device: &str, action: &str) -> Result<()> {
        let name = device.trim();
        if name.is_empty() {
            return Err(DxError::invalid(format!("{action} 需要一个显示器名称")));
        }
        let adapters = win32::enum_adapters();
        let live = win32::live_monitors();
        if ownership::is_owned_device(&adapters, &live, name) {
            return Ok(());
        }
        Err(DxError::display(format!(
            "拒绝操作 {name}：它不是本程序（MttVDD）的虚拟显示器（或不存在）。{action} 只允许操作本程序自己的虚拟屏，不会动物理屏或其他软件的虚拟屏。"
        )))
    }

    /// Switch the topology to Extend (never carries ALLOW_CHANGES/SAVE flags).
    #[must_use]
    pub fn extend_topology(&self) -> i32 {
        win32::extend_topology()
    }

    /// Validate the Extend topology without applying it.
    #[must_use]
    pub fn validate_extend_topology(&self) -> i32 {
        win32::validate_extend_topology()
    }

    /// Fit a wanted mode onto what the display actually offers.
    ///
    /// Returns an outcome with the effective mode, a user-facing note when the
    /// request had to be adjusted, whether Windows is expected to accept it,
    /// and whether the size was just written to the driver mode table.
    #[must_use]
    pub fn resolve_mode(&self, name: &str, width: u32, height: u32, hz: u32) -> ResolveOutcome {
        let modes = win32::available_modes(name);
        if modes.is_empty() {
            return ResolveOutcome {
                width,
                height,
                hz,
                note: None,
                usable: true,
                added: None,
            };
        }
        if modes
            .iter()
            .any(|m| m.width == width && m.height == height && m.hz == hz)
        {
            return ResolveOutcome {
                width,
                height,
                hz,
                note: None,
                usable: true,
                added: None,
            };
        }

        let mut rates: Vec<u32> = modes
            .iter()
            .filter(|m| m.width == width && m.height == height)
            .map(|m| m.hz)
            .collect();
        rates.sort_unstable();
        rates.dedup();
        if !rates.is_empty() {
            let want = if hz == 0 { 60 } else { hz };
            let best = *rates
                .iter()
                .min_by_key(|&&r| (r.abs_diff(want), std::cmp::Reverse(r)))
                .unwrap_or(&rates[0]);
            return ResolveOutcome {
                width,
                height,
                hz: best,
                note: Some(format!("{width}x{height} 没有 {hz} Hz，改用 {best} Hz")),
                usable: true,
                added: None,
            };
        }

        let mut sizes: Vec<(u32, u32)> = modes.iter().map(|m| (m.width, m.height)).collect();
        sizes.sort_unstable();
        sizes.dedup();
        let near = sizes
            .iter()
            .take(8)
            .map(|(w, h)| format!("{w}x{h}"))
            .collect::<Vec<_>>()
            .join("、");
        let added = xml::add_resolution(self.vdd.settings_path(), width, height, hz);
        match added {
            Some(true) => ResolveOutcome {
                width,
                height,
                hz,
                note: Some(format!(
                    "驱动模式表里原本没有 {width}x{height}，已经写进去了。现在这张表里有：{near}"
                )),
                usable: false,
                added: Some(true),
            },
            Some(false) => ResolveOutcome {
                width,
                height,
                hz,
                note: Some(format!(
                    "驱动还没读过 {width}x{height}（文件里已有，但它只在设备启动时读一次）。现在能用的：{near}"
                )),
                usable: false,
                added: Some(false),
            },
            None => ResolveOutcome {
                width,
                height,
                hz,
                note: Some(format!(
                    "驱动给不出 {width}x{height}（模式表里没有，也没能写进去）。现在能用的：{near}"
                )),
                usable: false,
                added: None,
            },
        }
    }

    /// Resolve a wanted mode, restarting the driver once when a size had to be
    /// added to the mode table.  Returns \`(name, width, height, hz, note)\`; the
    /// name changes when the restart hands the adapter a new display number.
    pub fn fit_size(
        &self,
        name: &str,
        width: u32,
        height: u32,
        hz: u32,
        log: &mut dyn FnMut(&str),
    ) -> (String, u32, u32, u32, Option<String>) {
        let out = self.resolve_mode(name, width, height, hz);
        if out.usable || out.added.is_none() {
            return (name.to_string(), out.width, out.height, out.hz, out.note);
        }

        log(&format!(
            "  重启一次驱动，让它读到刚写进模式表的 {width}x{height}（约 4–7 秒，不会弹窗）"
        ));
        let (ok, new_name) = self
            .vdd
            .reload_modes(Some((width, height)), RELOAD_TIMEOUT, log);
        let Some(new_name) = new_name.filter(|_| ok) else {
            log("  驱动没能重启成功，先用这张模式表里有的尺寸");
            let fb = policy::best_mode(&win32::available_modes(name), width, height, hz);
            return match fb {
                Some(fb) => (name.to_string(), fb.width, fb.height, fb.hz, out.note),
                None => (name.to_string(), out.width, out.height, out.hz, out.note),
            };
        };

        let out2 = self.resolve_mode(&new_name, width, height, hz);
        if out2.usable {
            return (new_name, out2.width, out2.height, out2.hz, out2.note);
        }
        log(&format!("  驱动重启后还是给不出 {width}x{height}"));
        let fb = policy::best_mode(&win32::available_modes(&new_name), width, height, hz);
        match fb {
            Some(fb) => (new_name, fb.width, fb.height, fb.hz, out2.note),
            None => (new_name, out2.width, out2.height, out2.hz, out2.note),
        }
    }

    /// Get the virtual screen onto the desktop and return its (possibly new)
    /// display name plus whether a device-node restart was needed.
    pub fn put_on_desktop(
        &self,
        name: &str,
        width: u32,
        height: u32,
        hz: u32,
        log: &mut dyn FnMut(&str),
    ) -> Result<(String, bool)> {
        let mut name = name.to_string();
        if self.put_rounds(&mut name, width, height, hz, 4, log) {
            return Ok((name, false));
        }

        log("  重试和扩展拓扑都没把它放上桌面，重启一次虚拟屏的设备节点再试");
        let op = self.vdd.restart_device(log);
        let fresh = if op.ok {
            self.vdd.wait_adapter(RESTART_TIMEOUT)
        } else {
            None
        };
        if let Some(adapter) = fresh {
            if !adapter.name.is_empty() {
                if adapter.name != name {
                    log(&format!("  显示号变了：{name} -> {}", adapter.name));
                }
                name = adapter.name;
                if self.put_rounds(&mut name, width, height, hz, 3, log) {
                    log("  重启驱动之后它上桌面了");
                    return Ok((name, true));
                }
            }
        }

        self.log_activation_trouble(&name, log);
        Err(DxError::display(format!(
            "虚拟显示器 {name} 无法激活：重试、扩展拓扑、重启驱动都试过了，Windows 仍然不肯把它放上桌面。\n\n在 ≡ → 设置 → 设备 里点「安装 / 修复驱动」重装一次，或者重启电脑后再点开始投屏。"
        )))
    }

    fn put_rounds(
        &self,
        name: &mut String,
        width: u32,
        height: u32,
        hz: u32,
        count: u32,
        log: &mut dyn FnMut(&str),
    ) -> bool {
        for attempt in 0..count {
            let live = self
                .vdd
                .adapter()
                .map(|a| a.name)
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| name.clone());
            if live != *name {
                log(&format!("  显示号变了：{name} -> {live}"));
                *name = live;
            }
            if win32::desktop_rect(name).is_some() {
                return true;
            }
            let rc = self
                .attach_rc(name, true, Some(DisplayMode::new(width, height, hz)))
                .unwrap_or(-1);
            let suffix = if attempt == 0 {
                String::new()
            } else {
                format!(" (重试 {attempt})")
            };
            log(&format!("  激活显示器 attach rc={rc}{suffix}"));
            thread::sleep(Duration::from_millis(500));
            if win32::desktop_rect(name).is_some() {
                return true;
            }
            let rc2 = win32::extend_topology();
            log(&format!("  attach 未生效，改用扩展拓扑 rc={rc2}"));
            thread::sleep(Duration::from_millis(700));
        }
        win32::desktop_rect(name).is_some()
    }

    /// Dump read-only diagnostics after activation failed.
    pub fn log_activation_trouble(&self, name: &str, log: &mut dyn FnMut(&str)) {
        let st = self.vdd.status();
        let adapter = st.adapter.clone();
        let monitors = adapter.as_ref().map(|a| a.modes.len()).unwrap_or(0);
        let modes = win32::available_modes(name).len();
        let paths = match win32::ccd_paths(2) {
            Ok(rows) => rows.len() as i64,
            Err(_) => -1,
        };
        let enabled = if st.enabled == Some(true) {
            "开着"
        } else {
            "关着"
        };
        let adapter_text = if adapter.is_some() {
            "在"
        } else {
            "不见了"
        };
        log(&format!(
            "  诊断：驱动状态 {}，设备节点{}，适配器{}，显示器 {} 个，可用模式 {} 个，桌面上 {} 条路径",
            st.state.as_str(),
            enabled,
            adapter_text,
            monitors,
            modes,
            paths
        ));
    }

    /// Change resolution/refresh/position through \`ChangeDisplaySettingsExW\`,
    /// retried around Windows' display-config lock.  Success is judged by the
    /// mode that actually took effect, not only by the return code.
    #[allow(clippy::too_many_arguments)]
    pub fn set_mode_retry(
        &self,
        name: &str,
        width: u32,
        height: u32,
        hz: u32,
        x: i32,
        y: i32,
        attempts: u32,
        log: &mut dyn FnMut(&str),
    ) -> i32 {
        if let Some(r0) = win32::desktop_rect(name) {
            if r0.width == width
                && r0.height == height
                && r0.hz == hz
                && r0.left == x
                && r0.top == y
            {
                log("  模式与位置都没变，跳过 ChangeDisplaySettingsEx");
                return 0;
            }
        }
        let mut rc = -1;
        for attempt in 0..attempts.max(1) {
            let suffix = if attempt == 0 {
                String::new()
            } else {
                format!(" (重试 {attempt})")
            };
            match win32::change_mode(name, width, height, hz, Some((x, y)), true) {
                Ok(code) => {
                    rc = code;
                    log(&format!(
                        "  ChangeDisplaySettingsEx -> {}{}",
                        disp_change_name(rc),
                        suffix
                    ));
                }
                Err(e) => {
                    rc = -1;
                    log(&format!(
                        "  ChangeDisplaySettingsEx -> OSError: {e}{suffix}"
                    ));
                }
            }
            if rc == -2 {
                return rc;
            }
            thread::sleep(Duration::from_millis(1000));
            if let Some(r) = win32::desktop_rect(name) {
                if r.width == width && r.height == height {
                    return rc;
                }
            }
            thread::sleep(Duration::from_millis(500));
        }
        rc
    }

    /// Bring the virtual display up at the requested size and position.
    pub fn extend(&self, req: &ApplyRequest, log: &mut dyn FnMut(&str)) -> Result<ExtendResult> {
        let mut notes: Vec<String> = Vec::new();
        let result = {
            let mut emit = |line: &str| {
                notes.push(line.to_string());
                log(line);
            };
            self.extend_inner(req, &mut emit)
        };
        match result {
            Ok(mut r) => {
                r.notes = notes;
                Ok(r)
            }
            Err(e) => Err(e),
        }
    }

    fn extend_inner(&self, req: &ApplyRequest, log: &mut dyn FnMut(&str)) -> Result<ExtendResult> {
        if req.width == 0 || req.height == 0 {
            return Err(DxError::invalid(format!(
                "分辨率无效：{}x{}",
                req.width, req.height
            )));
        }
        let ensure = self.vdd.ensure_on(log);
        let st = self.vdd.status();
        if st.state != VddState::Ready {
            self.log_foreign(&st.foreign, log);
            // Keep the reason the enable/install attempt failed (for example a
            // pnputil refusal and why the PowerShell fallback did not help).
            // Without it the user only sees "设备节点存在，但屏幕未激活" and has
            // no idea what actually went wrong.
            let mut msg = summary_line(st.state).to_string();
            let detail = ensure.message.trim();
            if !detail.is_empty() && !msg.contains(detail) {
                msg = format!("{msg}；{detail}");
            }
            return Err(DxError::vdd(msg));
        }
        let adapter = st
            .adapter
            .clone()
            .ok_or_else(|| DxError::vdd(summary_line(st.state).to_string()))?;
        let name = adapter.name.clone();
        log(&format!("虚拟显示器: {name} ({})", adapter.desc));

        let (name, width, height, hz, note) =
            self.fit_size(&name, req.width, req.height, req.hz, log);
        if let Some(note) = note {
            log(&format!("  {note}"));
        }

        let (name, node_restarted) = self.put_on_desktop(&name, width, height, hz, log)?;

        let mons = win32::live_monitors();
        let primary = policy::primary_monitor(&mons)
            .cloned()
            .ok_or_else(|| DxError::display("找不到主显示器"))?;
        let (x, y) = policy::position_for(&primary, width, height, req.position.clone(), req.gap);

        self.set_mode_retry(&name, width, height, hz, x, y, 4, log);

        let rect = win32::desktop_rect(&name)
            .ok_or_else(|| DxError::display("虚拟显示器设置后仍然不可用"))?;
        if rect.width != width || rect.height != height {
            log(&format!(
                "  实际模式 {}x{}@{}（请求 {}x{}@{}）",
                rect.width, rect.height, rect.hz, width, height, hz
            ));
        }
        log(&format!(
            "拓展屏就绪: {name} -> {}x{}@{} at ({},{})",
            rect.width, rect.height, rect.hz, rect.left, rect.top
        ));
        log(&format!(
            "  手机上是桌面 ({},{}) 往右 {} 像素那块屏；把窗口拖过去就看得见",
            rect.left, rect.top, rect.width
        ));
        Ok(ExtendResult {
            device: name,
            rect: Some(rect),
            mode: Some(DisplayMode::new(rect.width, rect.height, rect.hz)),
            node_restarted,
            notes: Vec::new(),
        })
    }

    fn log_foreign(&self, foreign: &[crate::types::ForeignAdapter], log: &mut dyn FnMut(&str)) {
        if foreign.is_empty() {
            return;
        }
        let labels = foreign
            .iter()
            .map(|x| {
                format!(
                    "{} ({})",
                    if x.desc.is_empty() { "?" } else { &x.desc },
                    if x.name.is_empty() { "?" } else { &x.name }
                )
            })
            .collect::<Vec<_>>()
            .join(" / ");
        log(&format!("  这台机器上还有别的虚拟显示适配器：{labels}"));
        log("  它们不是本程序的屏，已忽略。");
    }

    /// Apply a new size / refresh / position to an existing virtual display
    /// without restarting the driver (later stages restart capture on change).
    pub fn retarget(
        &self,
        device: &str,
        req: &ApplyRequest,
        log: &mut dyn FnMut(&str),
    ) -> Result<RetargetResult> {
        let mut notes: Vec<String> = Vec::new();
        let result = {
            let mut emit = |line: &str| {
                notes.push(line.to_string());
                log(line);
            };
            self.retarget_inner(device, req, &mut emit)
        };
        match result {
            Ok(mut r) => {
                r.notes = notes;
                Ok(r)
            }
            Err(e) => Err(e),
        }
    }

    fn retarget_inner(
        &self,
        device: &str,
        req: &ApplyRequest,
        log: &mut dyn FnMut(&str),
    ) -> Result<RetargetResult> {
        let name = device.trim();
        self.ensure_owned_device(name, "retarget")?;
        let mons = win32::live_monitors();
        let primary = policy::primary_monitor(&mons)
            .cloned()
            .ok_or_else(|| DxError::display("找不到主显示器"))?;

        let out = self.resolve_mode(name, req.width, req.height, req.hz);
        let (x, y) = policy::position_for(
            &primary,
            out.width,
            out.height,
            req.position.clone(),
            req.gap,
        );
        let requested = RequestedPlacement {
            width: out.width,
            height: out.height,
            hz: out.hz,
            left: x,
            top: y,
        };
        let before = win32::desktop_rect(name);
        if let Some(note) = &out.note {
            log(&format!("  {note}"));
        }
        if !out.usable {
            if out.added.is_some() {
                log("显示模式未更改：驱动还没读过这个尺寸。点「停止」再「开始投屏」，程序会自动重启一次驱动把它用上（约 4–7 秒）");
            } else {
                log("显示模式未更改");
            }
            return Ok(RetargetResult {
                changed: false,
                unchanged: false,
                applied: false,
                position_adjusted: false,
                requested: Some(requested),
                rect: before,
                notes: Vec::new(),
            });
        }

        if let Some(cur) = before {
            if cur.width == out.width
                && cur.height == out.height
                && cur.hz == out.hz
                && cur.left == x
                && cur.top == y
            {
                log("显示模式没变，无需切换");
                return Ok(RetargetResult {
                    changed: false,
                    unchanged: true,
                    applied: true,
                    position_adjusted: false,
                    requested: Some(requested),
                    rect: Some(cur),
                    notes: Vec::new(),
                });
            }
        }

        log(&format!(
            "切换虚拟屏到 {}x{}@{} 位置 ({},{})…",
            out.width, out.height, out.hz, x, y
        ));
        self.set_mode_retry(name, out.width, out.height, out.hz, x, y, 4, log);
        let got = win32::desktop_rect(name);
        if let Some(got) = got {
            log(&format!(
                "  现在实际是 {}x{}@{} at ({},{})",
                got.width, got.height, got.hz, got.left, got.top
            ));
        }
        let check = evaluate_retarget(before, got, &requested);
        if !check.mode_ok {
            if let Some(got) = got {
                log(&format!(
                    "切换没有完全生效：请求 {}x{}@{} at ({},{})，实际 {}x{}@{} at ({},{})",
                    requested.width,
                    requested.height,
                    requested.hz,
                    requested.left,
                    requested.top,
                    got.width,
                    got.height,
                    got.hz,
                    got.left,
                    got.top
                ));
            } else {
                log("切换没有生效，保持原来的显示模式（画面不重启）");
            }
            return Ok(RetargetResult {
                changed: false,
                unchanged: false,
                applied: false,
                position_adjusted: false,
                requested: Some(requested),
                rect: got,
                notes: Vec::new(),
            });
        }
        let position_adjusted = !check.position_ok;
        if position_adjusted {
            if let Some(got) = got {
                log(&format!(
                    "注意：Windows 把虚拟屏位置调整为 ({},{})（请求的是 ({},{})）；位置与请求不同，沿用 Windows 的实际位置。",
                    got.left, got.top, requested.left, requested.top
                ));
            }
        } else if !check.changed {
            log("显示模式和位置都没有变化");
        }
        Ok(RetargetResult {
            changed: check.changed,
            unchanged: false,
            applied: check.position_ok,
            position_adjusted,
            requested: Some(requested),
            rect: got,
            notes: Vec::new(),
        })
    }

    /// Make sure the driver is installed, enabled and enumerable.
    pub fn ensure_on(&self, log: &mut dyn FnMut(&str)) -> VddOperation {
        self.vdd.ensure_on(log)
    }

    /// Enable or disable the MttVDD device node with pnputil (needs admin).
    pub fn set_enabled(&self, on: bool, log: &mut dyn FnMut(&str)) -> VddOperation {
        self.vdd.set_enabled(on, log)
    }

    /// Toggle the device node with pnputil (bounded wait, needs admin).
    pub fn set_enabled_fast(
        &self,
        on: bool,
        wait: Duration,
        log: &mut dyn FnMut(&str),
    ) -> VddOperation {
        self.vdd.set_enabled_fast(on, wait, log)
    }

    /// Restart the MttVDD device node so the driver re-reads its mode table.
    pub fn restart_device(&self, log: &mut dyn FnMut(&str)) -> VddOperation {
        self.vdd.restart_device(log)
    }

    /// Restart the driver and wait for the adapter (and optional wanted size).
    pub fn reload_modes(
        &self,
        want: Option<(u32, u32)>,
        timeout: Duration,
        log: &mut dyn FnMut(&str),
    ) -> (bool, Option<String>) {
        self.vdd.reload_modes(want, timeout, log)
    }

    /// Install the driver through the bundled PowerShell/bat path.
    pub fn install(&self, log: &mut dyn FnMut(&str)) -> VddOperation {
        self.vdd.install(log)
    }

    /// Uninstall the driver (keeps C:\VirtualDisplayDriver and settings).
    pub fn uninstall(&self, log: &mut dyn FnMut(&str)) -> VddOperation {
        self.vdd.uninstall(log)
    }
}

/// Default settings directory used when the caller does not override it.
#[must_use]
pub fn default_settings_dir() -> &'static str {
    DEFAULT_SETTINGS_DIR
}

/// Build an \`ApplyRequest\` from plain CLI-style values (default 60 Hz, right, gap 0).
#[must_use]
pub fn apply_request(
    width: u32,
    height: u32,
    hz: Option<u32>,
    position: Option<Position>,
    gap: Option<i32>,
) -> ApplyRequest {
    ApplyRequest {
        width,
        height,
        hz: hz.unwrap_or(60),
        position: position.unwrap_or(Position::Right),
        gap: gap.unwrap_or(0),
    }
}

/// How the state observed after a retarget compares with the effective request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RetargetCheck {
    /// Actual size and refresh rate match the effective request.
    mode_ok: bool,
    /// Actual coordinates match the requested position.
    position_ok: bool,
    /// The desktop rect actually changed from the pre-call state.
    changed: bool,
}

fn evaluate_retarget(
    before: Option<DesktopRect>,
    got: Option<DesktopRect>,
    requested: &RequestedPlacement,
) -> RetargetCheck {
    let Some(got) = got else {
        return RetargetCheck {
            mode_ok: false,
            position_ok: false,
            changed: false,
        };
    };
    let mode_ok =
        got.width == requested.width && got.height == requested.height && got.hz == requested.hz;
    let position_ok = got.left == requested.left && got.top == requested.top;
    let changed = mode_ok && before != Some(got);
    RetargetCheck {
        mode_ok,
        position_ok,
        changed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_lines_match_python_host() {
        assert_eq!(summary_line(VddState::Missing), "未准备驱动文件");
        assert_eq!(summary_line(VddState::Download), "驱动文件就绪，尚未安装");
        assert_eq!(
            summary_line(VddState::Staged),
            "已复制到 C:\\VirtualDisplayDriver，等待安装设备"
        );
        assert_eq!(summary_line(VddState::Node), "设备节点存在，但屏幕未激活");
        assert_eq!(summary_line(VddState::Ready), "虚拟显示器已就绪");
    }

    #[test]
    fn disp_change_names_cover_known_codes() {
        assert_eq!(disp_change_name(0), "DISP_CHANGE_SUCCESSFUL (0)");
        assert_eq!(disp_change_name(-2), "DISP_CHANGE_BADMODE (-2)");
        assert_eq!(disp_change_name(-1), "DISP_CHANGE_FAILED (-1)");
        assert_eq!(disp_change_name(77), "77");
    }

    #[test]
    fn attach_mode_maps_preference_onto_advertised_modes() {
        let adv = vec![
            DisplayMode::new(1600, 2560, 60),
            DisplayMode::new(2560, 1600, 60),
            DisplayMode::new(1920, 1080, 120),
        ];
        let picked = mode_for_attach(&adv, None, Some(DisplayMode::new(1920, 1080, 60)));
        assert_eq!(picked, Some(DisplayMode::new(1920, 1080, 120)));
        let picked = mode_for_attach(&adv, Some(DisplayMode::new(2560, 1600, 60)), None);
        assert_eq!(picked, Some(DisplayMode::new(2560, 1600, 60)));
        assert_eq!(mode_for_attach(&[], None, None), None);
        assert_eq!(
            mode_for_attach(&[], None, Some(DisplayMode::new(800, 600, 60))),
            Some(DisplayMode::new(800, 600, 60))
        );
    }

    #[test]
    fn apply_request_defaults() {
        let req = apply_request(1920, 1080, None, None, None);
        assert_eq!(req.hz, 60);
        assert_eq!(req.position, Position::Right);
        assert_eq!(req.gap, 0);
        let req = apply_request(1920, 1080, Some(120), Position::parse("-10,20"), Some(8));
        assert_eq!(req.hz, 120);
        assert_eq!(req.position, Position::Custom(-10, 20));
        assert_eq!(req.gap, 8);
    }

    #[test]
    fn mirror_target_note_explains_fallback() {
        // Pure policy behaviour is tested in policy.rs; here we only check the
        // note helper shape through a direct backend construction without
        // touching the desktop (the environment has at least one monitor).
        let root = std::env::temp_dir().join("dx-display-mirror-test-root");
        let data = std::env::temp_dir().join("dx-display-mirror-test-data");
        let settings = std::env::temp_dir().join("dx-display-mirror-test-settings");
        let backend = DisplayBackend::with_settings(&root, &data, &settings);
        let target = backend.mirror_target(Some("\\\\.\\DISPLAY_DOES_NOT_EXIST"));
        assert!(
            target.monitor.is_some(),
            "test machine should have a monitor"
        );
        assert!(target.note.is_some());
    }

    #[test]
    fn retarget_checks_mode_refresh_and_position() {
        let req = RequestedPlacement {
            width: 1920,
            height: 1080,
            hz: 90,
            left: 2560,
            top: 0,
        };
        let before = DesktopRect {
            left: 0,
            top: 0,
            right: 1600,
            bottom: 900,
            width: 1600,
            height: 900,
            hz: 60,
        };
        let good = DesktopRect {
            left: 2560,
            top: 0,
            right: 4480,
            bottom: 1080,
            width: 1920,
            height: 1080,
            hz: 90,
        };
        let check = evaluate_retarget(Some(before), Some(good), &req);
        assert!(check.mode_ok && check.position_ok && check.changed);

        // Wrong refresh rate is a failed switch, not just a size check.
        let wrong_hz = DesktopRect { hz: 60, ..good };
        let check = evaluate_retarget(Some(before), Some(wrong_hz), &req);
        assert!(!check.mode_ok && !check.changed);

        // Windows snapped the position: mode applied, position differs.
        let snapped = DesktopRect {
            left: -1920,
            top: 50,
            right: 0,
            bottom: 1130,
            ..good
        };
        let check = evaluate_retarget(Some(before), Some(snapped), &req);
        assert!(check.mode_ok && !check.position_ok && check.changed);

        // Windows kept the pre-call rect: nothing changed.
        let check = evaluate_retarget(Some(good), Some(good), &req);
        assert!(check.mode_ok && check.position_ok && !check.changed);

        let check = evaluate_retarget(Some(before), None, &req);
        assert!(!check.mode_ok && !check.position_ok && !check.changed);
    }

    #[test]
    fn retarget_json_keeps_old_fields_and_adds_verification() {
        let result = RetargetResult {
            changed: true,
            unchanged: false,
            applied: false,
            position_adjusted: true,
            requested: Some(RequestedPlacement {
                width: 1920,
                height: 1080,
                hz: 60,
                left: 100,
                top: 50,
            }),
            rect: Some(DesktopRect {
                left: -1920,
                top: 50,
                right: 0,
                bottom: 1130,
                width: 1920,
                height: 1080,
                hz: 60,
            }),
            notes: Vec::new(),
        };
        let value = result.to_json();
        assert_eq!(value["changed"], true);
        assert_eq!(value["unchanged"], false);
        assert_eq!(value["applied"], false);
        assert_eq!(value["position_adjusted"], true);
        assert_eq!(value["requested"]["left"], 100);
        assert_eq!(value["requested"]["hz"], 60);
        assert_eq!(value["rect"]["left"], -1920);
        assert!(value["notes"].is_array());
    }
}
