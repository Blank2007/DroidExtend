//! Read-only connection diagnostics (`device diagnose`).
//!
//! The report line order, levels and text mirror the legacy Python
//! `host/webui/core.py:566-609` `_diagnose_work` implementation, with the
//! PowerShell queries running through [`ScriptRunner`] (read-only: no
//! `kill-server`, reverse, install or process termination is ever issued).
//! All diagnostic banner/label lines are hard-coded Chinese in both UI
//! languages, matching the legacy behaviour; the USB-mode hint and hdc
//! conflict warnings keep both translations from [`crate::messages`].

use std::collections::BTreeMap;

use dx_core::i18n::Language;
use dx_core::serde_json::{json, Value};
use dx_core::DxError;

use crate::adb::{Adb, AdbConfig};
use crate::devices::describe_phone;
use crate::messages::{self, LocalizedMessage};
use crate::powershell::{PowerShellRunner, ScriptRunner, DEFAULT_SCRIPT_TIMEOUT};
use crate::transport::CancelToken;
use crate::{HDC_PORT, HOST_PORT, INPUT_PORT};

/// UDP port of the wireless LAN discovery responder (`settings.lan_port` default).
pub const LAN_PORT: u16 = 27185;

/// Severity tag of one diagnostic line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticLevel {
    /// Informational line (rendered as `info` in JSON).
    Info,
    /// Problem line (rendered as `error` in JSON).
    Error,
}

/// One rendered line of the diagnostic report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticLine {
    /// Severity of the line.
    pub level: DiagnosticLevel,
    /// Line text without the trailing newline.
    pub text: String,
}

/// Result of [`diagnose_with`] / [`diagnose_ports_with`] / [`diagnose`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiagnosticReport {
    /// Lines in display order.
    pub lines: Vec<DiagnosticLine>,
}

impl DiagnosticReport {
    /// Join line texts with `\n` (no trailing newline; empty report is `""`).
    #[must_use]
    pub fn render(&self) -> String {
        self.lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// JSON shape `{"lines": [{"level": "info"|"error", "text": ...}]}`.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let lines: Vec<Value> = self
            .lines
            .iter()
            .map(|line| {
                let level = match line.level {
                    DiagnosticLevel::Info => "info",
                    DiagnosticLevel::Error => "error",
                };
                json!({
                    "level": level,
                    "text": line.text.as_str(),
                })
            })
            .collect();
        json!({ "lines": lines })
    }

    fn push_line(&mut self, level: DiagnosticLevel, text: impl Into<String>) {
        self.lines.push(DiagnosticLine {
            level,
            text: text.into(),
        });
    }
}

/// Legacy `Get-PnpDevice` query for non-OK devices (`host/adb.py:462-473`).
pub const PROBLEM_DEVICES_SCRIPT: &str = concat!(
    "Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue | ",
    "Where-Object { $_.Status -ne 'OK' } | ",
    "ForEach-Object { \"$($_.Status)|$($_.Class)|$($_.FriendlyName)\" }"
);

/// Legacy query for running `hdc` / `hdb` processes (`host/adb.py:318-328`).
pub const HDC_PROCESSES_SCRIPT: &str = concat!(
    "Get-Process -ErrorAction SilentlyContinue | ",
    "Where-Object { $_.ProcessName -match '^(hdc|hdb)' } | ",
    "ForEach-Object { \"$($_.ProcessName)|$($_.Id)\" }"
);

/// Build the legacy `Get-NetTCPConnection` listener query for `ports` (`host/adb.py:282-301`).
#[must_use]
pub fn port_listeners_script(ports: &[u16]) -> String {
    let list = ports
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!(
        concat!(
            "Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue | ",
            "Where-Object {{ @({list}) -contains $_.LocalPort }} | ",
            "ForEach-Object {{ $n = (Get-Process -Id $_.OwningProcess -ErrorAction SilentlyContinue).ProcessName; ",
            "\"$($_.LocalPort)|$($_.OwningProcess)|$n\" }}"
        ),
        list = list
    )
}

/// Build the `Get-NetUDPEndpoint` listener query for `ports`.
///
/// Rows use the same `port|pid|name` shape as [`port_listeners_script`], so
/// the output is parsed by [`parse_port_listeners`]. The query is read-only;
/// a missing cmdlet or access error yields empty output.
#[must_use]
pub fn udp_port_listeners_script(ports: &[u16]) -> String {
    let list = ports
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!(
        concat!(
            "Get-NetUDPEndpoint -ErrorAction SilentlyContinue | ",
            "Where-Object {{ @({list}) -contains $_.LocalPort }} | ",
            "ForEach-Object {{ $n = (Get-Process -Id $_.OwningProcess -ErrorAction SilentlyContinue).ProcessName; ",
            "\"$($_.LocalPort)|$($_.OwningProcess)|$n\" }}"
        ),
        list = list
    )
}

/// Split text into lines on LF, CRLF and bare CR (Python `str.splitlines`-like).
fn split_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let bytes = text.as_bytes();
    let mut start = 0;
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\r' => {
                lines.push(&text[start..index]);
                if index + 1 < bytes.len() && bytes[index + 1] == b'\n' {
                    index += 1;
                }
                index += 1;
                start = index;
            }
            b'\n' => {
                lines.push(&text[start..index]);
                index += 1;
                start = index;
            }
            _ => index += 1,
        }
    }
    if start < bytes.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// Parse `port|pid|name` lines into `port -> "name (pid N)"`.
///
/// Mirrors `host/adb.py:282-301`: lines are trimmed as a whole, split on every
/// `|`; only exactly three fields with a non-empty numeric first field are
/// kept, an empty process name becomes `?`, and later rows overwrite earlier
/// ones for the same port.
#[must_use]
pub fn parse_port_listeners(text: &str) -> BTreeMap<u16, String> {
    let mut found = BTreeMap::new();
    for line in split_lines(text) {
        let parts: Vec<&str> = line.trim().split('|').collect();
        if parts.len() != 3 {
            continue;
        }
        let port_text = parts[0];
        if port_text.is_empty() || !port_text.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }
        let Ok(port) = port_text.parse::<u16>() else {
            continue;
        };
        let name = if parts[2].is_empty() { "?" } else { parts[2] };
        found.insert(port, format!("{name} (pid {})", parts[1]));
    }
    found
}

/// Parse `name|pid` lines into `"name (pid P)"` (`host/adb.py:318-328`).
///
/// Only exactly two fields with a non-empty process name are kept; the pid
/// field is not validated.
#[must_use]
pub fn parse_hdc_processes(text: &str) -> Vec<String> {
    let mut processes = Vec::new();
    for line in split_lines(text) {
        let parts: Vec<&str> = line.trim().split('|').collect();
        if parts.len() != 2 || parts[0].is_empty() {
            continue;
        }
        processes.push(format!("{} (pid {})", parts[0], parts[1]));
    }
    processes
}

/// Parse `status|class|friendly_name` PnP rows (`host/adb.py:462-473`).
///
/// Exactly three fields with a non-empty status are kept; a friendly name
/// containing `|` makes the row unrecognised, matching the legacy `split`.
#[must_use]
pub fn parse_problem_devices(text: &str) -> Vec<(String, String, String)> {
    let mut devices = Vec::new();
    for line in split_lines(text) {
        let parts: Vec<&str> = line.trim().split('|').collect();
        if parts.len() != 3 || parts[0].is_empty() {
            continue;
        }
        devices.push((
            parts[0].to_string(),
            parts[1].to_string(),
            parts[2].to_string(),
        ));
    }
    devices
}

/// Filter [`parse_problem_devices`] rows whose friendly name looks like a phone.
///
/// Mirrors the legacy case-insensitive regex
/// `android|adb|\bphone\b|mtp|composite|便携设备|未知设备|unknown device`.
#[must_use]
pub fn android_problem_devices(text: &str) -> Vec<(String, String, String)> {
    parse_problem_devices(text)
        .into_iter()
        .filter(|(_, _, name)| name_matches_android_hint(name))
        .collect()
}

fn name_matches_android_hint(name: &str) -> bool {
    let lower = name.to_lowercase();
    const NEEDLES: [&str; 7] = [
        "android",
        "adb",
        "mtp",
        "composite",
        "便携设备",
        "未知设备",
        "unknown device",
    ];
    NEEDLES.iter().any(|needle| lower.contains(needle)) || contains_phone_word(&lower)
}

fn contains_phone_word(lower: &str) -> bool {
    let mut search_from = 0;
    while let Some(relative) = lower[search_from..].find("phone") {
        let start = search_from + relative;
        let end = start + "phone".len();
        let before = lower[..start].chars().next_back();
        let after = lower[end..].chars().next();
        if is_word_boundary(before) && is_word_boundary(after) {
            return true;
        }
        search_from = end;
    }
    false
}

fn is_word_boundary(ch: Option<char>) -> bool {
    match ch {
        None => true,
        Some(ch) => !(ch.is_alphanumeric() || ch == '_'),
    }
}

/// Render the host-port status line (`host/webui/core.py:600-608`).
///
/// `None` means no listener was found; a holder whose name contains `adb`
/// (case-insensitive) is a normal adb forward; anything else is an error.
#[must_use]
pub fn port_status_line(port: u16, who: Option<&str>) -> DiagnosticLine {
    match who {
        None => DiagnosticLine {
            level: DiagnosticLevel::Info,
            text: format!("  端口 {port}：空闲"),
        },
        Some(holder) if holder.to_lowercase().contains("adb") => DiagnosticLine {
            level: DiagnosticLevel::Info,
            text: format!("  端口 {port}：{holder}（adb 的转发，正常）"),
        },
        Some(holder) => DiagnosticLine {
            level: DiagnosticLevel::Error,
            text: format!("  端口 {port} 被 {holder} 占用，投屏起不来，先关掉它"),
        },
    }
}

/// Image names (lower-case, without `.exe`) of DroidExtend's own processes.
const OWN_PROCESS_NAMES: [&str; 4] = ["dx-engine", "droidextend.engine", "droidextend", "dx-app"];

/// Whether a holder string from [`parse_port_listeners`] (`"name (pid N)"`)
/// belongs to DroidExtend itself rather than to an unrelated program.
#[must_use]
pub fn is_own_listener(holder: &str) -> bool {
    let name = holder
        .rsplit_once(" (pid ")
        .map_or(holder, |(name, _)| name)
        .trim()
        .to_lowercase();
    OWN_PROCESS_NAMES.contains(&name.as_str())
}

/// Port line for a port held by DroidExtend itself: informational, not an error.
fn own_listener_line(port: u16, holder: &str) -> DiagnosticLine {
    DiagnosticLine {
        level: DiagnosticLevel::Info,
        text: format!("  端口 {port}：{holder}（本程序正在监听）"),
    }
}

/// Render the wireless-discovery UDP port status line.
///
/// `None` means no socket is bound (the engine binds only while wireless mode
/// is active); a DroidExtend process is the expected long-lived responder and
/// stays informational; any other program is an error because the discovery
/// responder may fail to bind.
#[must_use]
pub fn lan_port_status_line(port: u16, who: Option<&str>) -> DiagnosticLine {
    match who {
        None => DiagnosticLine {
            level: DiagnosticLevel::Info,
            text: format!("  端口 {port}（UDP 发现）：空闲"),
        },
        Some(holder) if is_own_listener(holder) => DiagnosticLine {
            level: DiagnosticLevel::Info,
            text: format!("  端口 {port}（UDP 发现）：{holder}（本程序正在监听）"),
        },
        Some(holder) => DiagnosticLine {
            level: DiagnosticLevel::Error,
            text: format!("  端口 {port}（UDP 发现）被 {holder} 占用，无线发现可能失败"),
        },
    }
}

/// USB-mode / missing-driver hint, re-exported from [`crate::messages`].
#[must_use]
pub fn usb_mode_hint(
    device_count: usize,
    problems: &[(String, String, String)],
) -> LocalizedMessage {
    messages::usb_mode_hint(device_count, problems)
}

fn is_cancelled_error(err: &DxError, cancel: &CancelToken) -> bool {
    cancel.is_cancelled() || matches!(err, DxError::Cancelled)
}

fn run_script_or_partial(
    runner: &dyn ScriptRunner,
    script: &str,
    cancel: &CancelToken,
) -> Option<String> {
    if cancel.is_cancelled() {
        return None;
    }
    match runner.run_script(script, DEFAULT_SCRIPT_TIMEOUT, cancel) {
        Ok(text) => {
            if cancel.is_cancelled() {
                None
            } else {
                Some(text)
            }
        }
        Err(err) if is_cancelled_error(&err, cancel) => None,
        Err(_) => Some(String::new()),
    }
}

fn collect_report(
    adb: Result<Adb, DxError>,
    runner: &dyn ScriptRunner,
    ports: &[u16],
    cancel: &CancelToken,
) -> DiagnosticReport {
    collect_report_ports(adb, runner, ports, &[], cancel)
}

/// Shared diagnostic walker. `ports` are TCP listeners (host input); `udp_ports`
/// are UDP discovery sockets appended after the TCP lines. An empty
/// `udp_ports` slice keeps the legacy TCP-only script sequence unchanged.
fn collect_report_ports(
    adb: Result<Adb, DxError>,
    runner: &dyn ScriptRunner,
    ports: &[u16],
    udp_ports: &[u16],
    cancel: &CancelToken,
) -> DiagnosticReport {
    let mut report = DiagnosticReport::default();
    if cancel.is_cancelled() {
        return report;
    }
    report.push_line(DiagnosticLevel::Info, "—— 连接诊断 ——");

    let mut devices = Vec::new();
    let mut raw_devices = String::new();

    match adb {
        Ok(adb) => {
            let version = adb.version(cancel);
            if cancel.is_cancelled() {
                return report;
            }
            report.push_line(DiagnosticLevel::Info, format!("  adb {version}"));
            match adb.devices(cancel) {
                Ok(listing) => {
                    if cancel.is_cancelled() {
                        return report;
                    }
                    raw_devices = listing.raw;
                    devices = listing.devices;
                    for device in &devices {
                        report.push_line(
                            DiagnosticLevel::Info,
                            format!("  手机：{}", device.label()),
                        );
                    }
                    for device in &devices {
                        if device.state != "device" {
                            continue;
                        }
                        if cancel.is_cancelled() {
                            return report;
                        }
                        let info = adb.phone_info(&device.serial, cancel);
                        if cancel.is_cancelled() {
                            return report;
                        }
                        report.push_line(
                            DiagnosticLevel::Info,
                            format!("    {}", describe_phone(&info, &device.serial)),
                        );
                    }
                }
                Err(err) => {
                    if is_cancelled_error(&err, cancel) {
                        return report;
                    }
                    report.push_line(DiagnosticLevel::Error, format!("  adb 不可用：{err}"));
                }
            }
        }
        Err(err) => {
            report.push_line(DiagnosticLevel::Error, format!("  adb 不可用：{err}"));
        }
    }

    if devices.is_empty() {
        if cancel.is_cancelled() {
            return report;
        }
        report.push_line(DiagnosticLevel::Error, "  没有检测到手机");
        for line in split_lines(&raw_devices).into_iter().skip(1) {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                report.push_line(DiagnosticLevel::Info, format!("    {trimmed}"));
            }
        }
        let Some(pnp_text) = run_script_or_partial(runner, PROBLEM_DEVICES_SCRIPT, cancel) else {
            return report;
        };
        let problems = android_problem_devices(&pnp_text);
        let hint = usb_mode_hint(0, &problems);
        let hint_text = hint.text(Language::Zh);
        if !hint_text.is_empty() {
            report.push_line(DiagnosticLevel::Info, format!("  {hint_text}"));
        }
        for (status, _class, name) in &problems {
            report.push_line(
                DiagnosticLevel::Info,
                format!("  设备管理器：{name}（{status}）"),
            );
        }
    }

    if cancel.is_cancelled() {
        return report;
    }
    let Some(hdc_text) = run_script_or_partial(runner, HDC_PROCESSES_SCRIPT, cancel) else {
        return report;
    };
    let processes = parse_hdc_processes(&hdc_text);
    let holder_script = port_listeners_script(&[HDC_PORT]);
    let Some(holder_text) = run_script_or_partial(runner, &holder_script, cancel) else {
        return report;
    };
    let holder = parse_port_listeners(&holder_text)
        .get(&HDC_PORT)
        .cloned()
        .unwrap_or_default();
    let who = if processes.is_empty() {
        holder
    } else {
        processes.join("、")
    };
    let conflict = messages::hdc_conflict(&processes, &who);
    let conflict_text = conflict.text(Language::Zh);
    if !conflict_text.is_empty() {
        report.push_line(DiagnosticLevel::Error, format!("  {conflict_text}"));
    }

    if cancel.is_cancelled() {
        return report;
    }
    let ports_script = port_listeners_script(ports);
    let Some(ports_text) = run_script_or_partial(runner, &ports_script, cancel) else {
        return report;
    };
    let busy = parse_port_listeners(&ports_text);
    for &port in ports {
        if cancel.is_cancelled() {
            return report;
        }
        let who = busy.get(&port).map(String::as_str);
        let line = match who {
            Some(holder) if is_own_listener(holder) => own_listener_line(port, holder),
            _ => port_status_line(port, who),
        };
        report.lines.push(line);
    }

    if cancel.is_cancelled() {
        return report;
    }
    if !udp_ports.is_empty() {
        let udp_script = udp_port_listeners_script(udp_ports);
        let Some(udp_text) = run_script_or_partial(runner, &udp_script, cancel) else {
            return report;
        };
        let udp_busy = parse_port_listeners(&udp_text);
        for &port in udp_ports {
            if cancel.is_cancelled() {
                return report;
            }
            report.lines.push(lan_port_status_line(
                port,
                udp_busy.get(&port).map(String::as_str),
            ));
        }
    }

    if cancel.is_cancelled() {
        return report;
    }
    report.push_line(DiagnosticLevel::Info, "—— 诊断结束 ——");
    report
}

/// Run the read-only connection diagnostic with an injected script runner.
///
/// `ports` lists the host ports whose listeners are reported in caller order.
/// A cancelled token yields an empty report when already cancelled before the
/// call; cancellation during the run stops immediately and returns the lines
/// collected so far without the closing banner. Failures other than
/// cancellation are treated as empty script output so the remaining read-only
/// checks still run.
#[must_use]
pub fn diagnose_with(
    adb_config: &AdbConfig,
    runner: &dyn ScriptRunner,
    ports: &[u16],
    cancel: &CancelToken,
) -> DiagnosticReport {
    collect_report(Adb::new(adb_config.clone()), runner, ports, cancel)
}

/// Run the read-only diagnostic with explicit TCP and UDP port lists.
///
/// `ports` are checked through `Get-NetTCPConnection -State Listen` and
/// `udp_ports` (the wireless LAN discovery port, `settings.lan_port`) through
/// `Get-NetUDPEndpoint`; lines follow caller order. A holder that belongs to
/// DroidExtend itself ([`is_own_listener`]) is reported as an informational
/// "this program is listening" line instead of an error. Cancellation
/// semantics match [`diagnose_with`].
#[must_use]
pub fn diagnose_ports_with(
    adb_config: &AdbConfig,
    runner: &dyn ScriptRunner,
    ports: &[u16],
    udp_ports: &[u16],
    cancel: &CancelToken,
) -> DiagnosticReport {
    collect_report_ports(
        Adb::new(adb_config.clone()),
        runner,
        ports,
        udp_ports,
        cancel,
    )
}

/// Run the read-only connection diagnostic with the environment's PowerShell.
///
/// Equivalent to [`diagnose_ports_with`] using [`PowerShellRunner::from_env`],
/// the two stage 2 host TCP ports ([`HOST_PORT`], [`INPUT_PORT`]) and the
/// default wireless LAN UDP discovery port ([`LAN_PORT`]).
#[must_use]
pub fn diagnose(adb_config: &AdbConfig, cancel: &CancelToken) -> DiagnosticReport {
    let runner = PowerShellRunner::from_env();
    diagnose_ports_with(
        adb_config,
        &runner,
        &[HOST_PORT, INPUT_PORT],
        &[LAN_PORT],
        cancel,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::powershell::FakeScriptRunner;
    use crate::transport::{FakeReply, FakeTransport};
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    fn info(text: &str) -> DiagnosticLine {
        DiagnosticLine {
            level: DiagnosticLevel::Info,
            text: text.to_string(),
        }
    }

    fn error(text: &str) -> DiagnosticLine {
        DiagnosticLine {
            level: DiagnosticLevel::Error,
            text: text.to_string(),
        }
    }

    fn reply(code: i32, text: &str) -> FakeReply {
        FakeReply::Output {
            code: Some(code),
            text: text.to_string(),
        }
    }

    fn fake_adb(replies: Vec<FakeReply>) -> (Adb, FakeTransport) {
        let transport = FakeTransport::new(replies);
        let adb = Adb::with_transport(
            Arc::new(transport.clone()),
            PathBuf::from("adb.exe"),
            AdbConfig::from_root("dx-diagnose-test-root"),
        );
        (adb, transport)
    }

    fn missing_adb_config() -> AdbConfig {
        let mut config = AdbConfig::from_root(
            std::env::temp_dir().join(format!("dx-diagnose-missing-root-{}", std::process::id())),
        );
        config.path_env = Some(OsString::new());
        config
    }

    const CHARGE_ONLY_ZH: &str = "没有检测到手机。最常见的原因是手机插上后停在「仅充电」模式：下拉通知栏，把「USB 用途」改成「传输文件 / MTP」，adb 才能看到它。";

    const HDC_CONFLICT_PREFIX: &str = "检测到华为的 hdc（";
    const HDC_CONFLICT_SUFFIX: &str = "），并且端口 8710 被占：hdc 会把设备从 adb 手里抢走，插着线也看不到手机。先退出 DevEco Studio / 华为电脑管家 / HiSuite，结束 hdc 进程，再重新插拔数据线。";

    #[test]
    fn diagnose_full_snapshot_without_devices() {
        let pnp = concat!(
            "Error|AndroidUsbDeviceClass|Android Composite ADB Interface\r\n",
            "Error|USB|USB Composite Device\r\n",
            "Error|Ports|便携设备 (COM3)\r\n",
            "Error|USB|Unknown Device\r\n",
            "Error|USB|Headphone\r\n",
        );
        let hdc_procs = "hdc|1111\r\nhdb.exe|2222\r\n";
        let ports_8710 = "8710|4321|hdc\r\n";
        let ports = "27183|5555|adb\r\n27184|6666|HDC.exe\r\n";
        let runner = FakeScriptRunner::new(vec![
            pnp.to_string(),
            hdc_procs.to_string(),
            ports_8710.to_string(),
            ports.to_string(),
        ]);
        let (adb, transport) = fake_adb(vec![
            reply(
                0,
                "Android Debug Bridge version 1.0.41\nVersion 35.0.2-12147458\n",
            ),
            reply(
                0,
                concat!(
                    "List of devices attached\r\n",
                    "* daemon not running; starting now at tcp:5037\r\n",
                    "* daemon started successfully\r\n",
                    "\r\n",
                ),
            ),
        ]);
        let cancel = CancelToken::new();
        let checked_ports = [HOST_PORT, INPUT_PORT];
        let report = collect_report(Ok(adb), &runner, &checked_ports, &cancel);
        let expected = vec![
            info("—— 连接诊断 ——"),
            info("  adb 1.0.41"),
            error("  没有检测到手机"),
            info("    * daemon not running; starting now at tcp:5037"),
            info("    * daemon started successfully"),
            info("  设备管理器里有 4 个无法识别的设备，看着像这台手机：Android Composite ADB Interface、USB Composite Device、便携设备 (COM3)。多半是缺 USB 驱动。"),
            info("  设备管理器：Android Composite ADB Interface（Error）"),
            info("  设备管理器：USB Composite Device（Error）"),
            info("  设备管理器：便携设备 (COM3)（Error）"),
            info("  设备管理器：Unknown Device（Error）"),
            error(&format!(
                "  {HDC_CONFLICT_PREFIX}hdc (pid 1111)、hdb.exe (pid 2222){HDC_CONFLICT_SUFFIX}"
            )),
            info("  端口 27183：adb (pid 5555)（adb 的转发，正常）"),
            error("  端口 27184 被 HDC.exe (pid 6666) 占用，投屏起不来，先关掉它"),
            info("—— 诊断结束 ——"),
        ];
        assert_eq!(report.lines, expected);
        let rendered = report.render();
        let expected_rendered = expected
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(rendered, expected_rendered);
        assert!(!rendered.ends_with('\n'));
        let expected_json = json!({
            "lines": expected
                .iter()
                .map(|line| json!({
                    "level": if line.level == DiagnosticLevel::Info { "info" } else { "error" },
                    "text": line.text.as_str(),
                }))
                .collect::<Vec<_>>()
        });
        assert_eq!(report.to_json(), expected_json);
        assert_eq!(
            runner.calls(),
            vec![
                PROBLEM_DEVICES_SCRIPT.to_string(),
                HDC_PROCESSES_SCRIPT.to_string(),
                port_listeners_script(&[HDC_PORT]),
                port_listeners_script(&checked_ports),
            ]
        );
        assert_eq!(
            transport.call_args(),
            vec![
                vec!["version".to_string()],
                vec!["devices".to_string(), "-l".to_string()],
            ]
        );
        for call in runner.calls() {
            for forbidden in [
                "kill-server",
                "reverse ",
                "install",
                "Start-Process",
                "Stop-Process",
                "Remove-Item",
                "pnputil",
                "devcon",
            ] {
                assert!(
                    !call.contains(forbidden),
                    "forbidden token {forbidden} found in script: {call}"
                );
            }
        }
    }

    #[test]
    fn diagnose_lists_devices_and_only_describes_ready_ones() {
        let devices = concat!(
            "List of devices attached\r\n",
            "HUAWEI_ALN  device product:ALN model:ALN-AL00 transport_id:1\r\n",
            "R58M  unauthorized transport_id:2\r\n",
            "emulator-5554 offline transport_id:3\r\n",
            "\r\n",
        );
        let getprop = concat!(
            "[ro.product.manufacturer]: [HUAWEI]\r\n",
            "[ro.product.model]: [ALN-AL00]\r\n",
            "[ro.build.version.release]: [12]\r\n",
            "[ro.build.version.sdk]: [31]\r\n",
            "[ro.build.version.emui]: [12.0.0]\r\n",
        );
        let (adb, transport) = fake_adb(vec![
            reply(0, "Android Debug Bridge version 1.0.41\n"),
            reply(0, devices),
            reply(0, getprop),
        ]);
        let runner = FakeScriptRunner::default();
        let cancel = CancelToken::new();
        let report = collect_report(Ok(adb), &runner, &[HOST_PORT, INPUT_PORT], &cancel);
        let expected = vec![
            info("—— 连接诊断 ——"),
            info("  adb 1.0.41"),
            info("  手机：ALN-AL00  [device]  HUAWEI_ALN"),
            info("  手机：R58M  [unauthorized]  R58M"),
            info("  手机：emulator-5554  [offline]  emulator-5554"),
            info("    HUAWEI ALN-AL00 · EMUI 12.0.0 (API 31)"),
            info("  端口 27183：空闲"),
            info("  端口 27184：空闲"),
            info("—— 诊断结束 ——"),
        ];
        assert_eq!(report.lines, expected);
        assert_eq!(
            runner.calls(),
            vec![
                HDC_PROCESSES_SCRIPT.to_string(),
                port_listeners_script(&[HDC_PORT]),
                port_listeners_script(&[HOST_PORT, INPUT_PORT]),
            ]
        );
        assert_eq!(
            transport.call_args(),
            vec![
                vec!["version".to_string()],
                vec!["devices".to_string(), "-l".to_string()],
                vec![
                    "-s".to_string(),
                    "HUAWEI_ALN".to_string(),
                    "shell".to_string(),
                    "getprop".to_string(),
                ],
            ]
        );
    }

    #[test]
    fn diagnose_adb_unavailable_reports_once_and_keeps_checking() {
        let (_adb, transport) = fake_adb(vec![]);
        let runner = FakeScriptRunner::default();
        let cancel = CancelToken::new();
        let err = DxError::adb(None, "adb not found (test)");
        let unavailable = format!("  adb 不可用：{err}");
        let report = collect_report(Err(err), &runner, &[HOST_PORT, INPUT_PORT], &cancel);
        let expected = vec![
            info("—— 连接诊断 ——"),
            error(&unavailable),
            error("  没有检测到手机"),
            info(&format!("  {CHARGE_ONLY_ZH}")),
            info("  端口 27183：空闲"),
            info("  端口 27184：空闲"),
            info("—— 诊断结束 ——"),
        ];
        assert_eq!(report.lines, expected);
        assert_eq!(
            report
                .lines
                .iter()
                .filter(|line| line.text.contains("adb 不可用"))
                .count(),
            1
        );
        assert!(transport.calls().is_empty());
        assert_eq!(runner.calls().len(), 4);
    }

    #[test]
    fn diagnose_devices_failure_reports_unavailable_after_version() {
        let (adb, transport) = fake_adb(vec![
            reply(0, "Android Debug Bridge version 1.0.41\n"),
            reply(1, "error: cannot connect to daemon"),
        ]);
        let runner = FakeScriptRunner::default();
        let cancel = CancelToken::new();
        let report = collect_report(Ok(adb), &runner, &[HOST_PORT, INPUT_PORT], &cancel);
        let expected = vec![
            info("—— 连接诊断 ——"),
            info("  adb 1.0.41"),
            error("  adb 不可用：adb failed (code 1): error: cannot connect to daemon"),
            error("  没有检测到手机"),
            info(&format!("  {CHARGE_ONLY_ZH}")),
            info("  端口 27183：空闲"),
            info("  端口 27184：空闲"),
            info("—— 诊断结束 ——"),
        ];
        assert_eq!(report.lines, expected);
        assert_eq!(transport.call_args().len(), 2);
        assert_eq!(runner.calls().len(), 4);
    }

    #[test]
    fn diagnose_with_missing_adb_uses_injected_runner() {
        let config = missing_adb_config();
        let runner = FakeScriptRunner::default();
        let cancel = CancelToken::new();
        let report = diagnose_with(&config, &runner, &[HOST_PORT, INPUT_PORT], &cancel);
        assert_eq!(report.lines.len(), 7);
        assert_eq!(report.lines[0], info("—— 连接诊断 ——"));
        assert_eq!(report.lines[1].level, DiagnosticLevel::Error);
        assert!(
            report.lines[1]
                .text
                .starts_with("  adb 不可用：adb failed: adb not found"),
            "unexpected unavailable line: {}",
            report.lines[1].text
        );
        assert_eq!(report.lines[2], error("  没有检测到手机"));
        assert_eq!(report.lines[3], info(&format!("  {CHARGE_ONLY_ZH}")));
        assert_eq!(report.lines[4], info("  端口 27183：空闲"));
        assert_eq!(report.lines[5], info("  端口 27184：空闲"));
        assert_eq!(report.lines[6], info("—— 诊断结束 ——"));
        let calls = runner.calls();
        assert_eq!(calls.len(), 4);
        assert_eq!(calls[0].as_str(), PROBLEM_DEVICES_SCRIPT);
        assert_eq!(calls[1].as_str(), HDC_PROCESSES_SCRIPT);
        assert_eq!(
            calls[2].as_str(),
            port_listeners_script(&[HDC_PORT]).as_str()
        );
        assert_eq!(
            calls[3].as_str(),
            port_listeners_script(&[HOST_PORT, INPUT_PORT]).as_str()
        );
    }

    #[test]
    fn diagnose_devices_cancelled_returns_partial_report() {
        let (adb, transport) = fake_adb(vec![
            reply(0, "Android Debug Bridge version 1.0.41\n"),
            FakeReply::Cancelled,
        ]);
        let runner = FakeScriptRunner::default();
        let cancel = CancelToken::new();
        let report = collect_report(Ok(adb), &runner, &[HOST_PORT, INPUT_PORT], &cancel);
        assert_eq!(
            report.lines,
            vec![info("—— 连接诊断 ——"), info("  adb 1.0.41")]
        );
        assert!(runner.calls().is_empty());
        assert_eq!(
            transport.call_args(),
            vec![
                vec!["version".to_string()],
                vec!["devices".to_string(), "-l".to_string()],
            ]
        );
    }

    #[test]
    fn diagnose_pre_cancelled_returns_empty_report_without_calls() {
        let (adb, transport) = fake_adb(vec![reply(0, "Android Debug Bridge version 1.0.41\n")]);
        let runner = FakeScriptRunner::default();
        let cancel = CancelToken::new();
        cancel.cancel();
        let report = collect_report(Ok(adb), &runner, &[HOST_PORT, INPUT_PORT], &cancel);
        assert_eq!(report, DiagnosticReport::default());
        assert_eq!(report.render(), "");
        assert_eq!(report.to_json(), json!({ "lines": [] }));
        assert!(transport.calls().is_empty());
        assert!(runner.calls().is_empty());
    }

    struct CancellingRunner {
        token: CancelToken,
        cancel_on: usize,
        calls: Mutex<Vec<String>>,
    }

    impl CancellingRunner {
        fn new(token: &CancelToken, cancel_on: usize) -> Self {
            Self {
                token: token.clone(),
                cancel_on,
                calls: Mutex::new(Vec::new()),
            }
        }

        fn call_count(&self) -> usize {
            self.calls.lock().unwrap_or_else(|p| p.into_inner()).len()
        }
    }

    impl ScriptRunner for CancellingRunner {
        fn run_script(
            &self,
            script: &str,
            _timeout: Duration,
            cancel: &CancelToken,
        ) -> dx_core::Result<String> {
            if cancel.is_cancelled() {
                return Err(DxError::cancelled());
            }
            let count = {
                let mut calls = self.calls.lock().unwrap_or_else(|p| p.into_inner());
                calls.push(script.to_string());
                calls.len()
            };
            if count == self.cancel_on {
                self.token.cancel();
            }
            Ok(String::new())
        }
    }

    fn no_device_adb() -> Adb {
        let (adb, _transport) = fake_adb(vec![
            reply(0, "Android Debug Bridge version 1.0.41\n"),
            reply(0, "List of devices attached\r\n"),
        ]);
        adb
    }

    #[test]
    fn diagnose_runner_cancel_on_first_script_returns_partial_report() {
        let cancel = CancelToken::new();
        let runner = CancellingRunner::new(&cancel, 1);
        let report = collect_report(
            Ok(no_device_adb()),
            &runner,
            &[HOST_PORT, INPUT_PORT],
            &cancel,
        );
        assert_eq!(
            report.lines,
            vec![
                info("—— 连接诊断 ——"),
                info("  adb 1.0.41"),
                error("  没有检测到手机"),
            ]
        );
        assert_eq!(runner.call_count(), 1);
    }

    #[test]
    fn diagnose_runner_cancel_during_port_query_returns_partial_report() {
        let cancel = CancelToken::new();
        let runner = CancellingRunner::new(&cancel, 3);
        let report = collect_report(
            Ok(no_device_adb()),
            &runner,
            &[HOST_PORT, INPUT_PORT],
            &cancel,
        );
        assert_eq!(
            report.lines,
            vec![
                info("—— 连接诊断 ——"),
                info("  adb 1.0.41"),
                error("  没有检测到手机"),
                info(&format!("  {CHARGE_ONLY_ZH}")),
            ]
        );
        assert_eq!(runner.call_count(), 3);
    }

    struct FlakyRunner {
        calls: Mutex<Vec<String>>,
    }

    impl ScriptRunner for FlakyRunner {
        fn run_script(
            &self,
            script: &str,
            _timeout: Duration,
            cancel: &CancelToken,
        ) -> dx_core::Result<String> {
            if cancel.is_cancelled() {
                return Err(DxError::cancelled());
            }
            self.calls
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(script.to_string());
            if script.contains("Get-PnpDevice") {
                Err(DxError::other("injected pnp failure"))
            } else if script.contains("ProcessName -match") {
                Ok("hdc|77\r\n".to_string())
            } else if script.contains("@(8710)") {
                Ok("8710|88|hdc\r\n".to_string())
            } else if script.contains("@(27183,27184)") {
                Ok("27183|99|ADB\r\n27184|100|other.exe\r\n".to_string())
            } else {
                Ok(String::new())
            }
        }
    }

    #[test]
    fn diagnose_continues_when_a_script_step_fails() {
        let runner = FlakyRunner {
            calls: Mutex::new(Vec::new()),
        };
        let cancel = CancelToken::new();
        let report = collect_report(
            Ok(no_device_adb()),
            &runner,
            &[HOST_PORT, INPUT_PORT],
            &cancel,
        );
        let expected = vec![
            info("—— 连接诊断 ——"),
            info("  adb 1.0.41"),
            error("  没有检测到手机"),
            info(&format!("  {CHARGE_ONLY_ZH}")),
            error(&format!(
                "  {HDC_CONFLICT_PREFIX}hdc (pid 77){HDC_CONFLICT_SUFFIX}"
            )),
            info("  端口 27183：ADB (pid 99)（adb 的转发，正常）"),
            error("  端口 27184 被 other.exe (pid 100) 占用，投屏起不来，先关掉它"),
            info("—— 诊断结束 ——"),
        ];
        assert_eq!(report.lines, expected);
        assert!(!report
            .lines
            .iter()
            .any(|line| line.text.contains("设备管理器")));
        assert_eq!(
            runner.calls.lock().unwrap_or_else(|p| p.into_inner()).len(),
            4
        );
    }

    #[test]
    fn hdc_conflict_uses_port_holder_when_no_processes() {
        let runner = FakeScriptRunner::new(vec![
            String::new(),
            String::new(),
            "8710|4242|HDC.exe\r\n".to_string(),
            String::new(),
        ]);
        let cancel = CancelToken::new();
        let report = collect_report(
            Ok(no_device_adb()),
            &runner,
            &[HOST_PORT, INPUT_PORT],
            &cancel,
        );
        let conflict = report
            .lines
            .iter()
            .find(|line| line.text.contains("检测到华为的 hdc"))
            .expect("hdc conflict line");
        assert_eq!(conflict.level, DiagnosticLevel::Error);
        assert_eq!(
            conflict.text,
            format!("  {HDC_CONFLICT_PREFIX}HDC.exe (pid 4242){HDC_CONFLICT_SUFFIX}")
        );
    }

    #[test]
    fn parse_port_listeners_handles_windows_output() {
        let text = concat!(
            "27183|4242|adb\r\n",
            "27184|5151|HDC.exe\r\n",
            "not-a-port|1|x\r\n",
            "27183|9999|duplicate\r\n",
            "27190|88|\r\n",
            "27191|77|a|b\r\n",
            " 27192 | 55 | spaced \r\n",
            "27193|12|a b\r\n",
            "99999|1|too-big\r\n",
            "|5|missing-port\r\n",
            "27194|99|trailing\n",
        );
        let mut expected = BTreeMap::new();
        expected.insert(27183, "duplicate (pid 9999)".to_string());
        expected.insert(27184, "HDC.exe (pid 5151)".to_string());
        expected.insert(27190, "? (pid 88)".to_string());
        expected.insert(27193, "a b (pid 12)".to_string());
        expected.insert(27194, "trailing (pid 99)".to_string());
        assert_eq!(parse_port_listeners(text), expected);
        assert!(parse_port_listeners("").is_empty());
    }

    #[test]
    fn parse_hdc_processes_handles_windows_output() {
        let text = concat!(
            "hdc|123\r\n",
            "hdb.exe|abc\r\n",
            "bad\r\n",
            "|x\r\n",
            "hdc|1|2\r\n",
            " hdc | 9 \r\n",
            "hdc|123\r\n",
        );
        assert_eq!(
            parse_hdc_processes(text),
            vec![
                "hdc (pid 123)".to_string(),
                "hdb.exe (pid abc)".to_string(),
                "hdc  (pid  9)".to_string(),
                "hdc (pid 123)".to_string(),
            ]
        );
    }

    #[test]
    fn parse_problem_devices_handles_windows_output() {
        let text = concat!(
            "Error|USB|Unknown Device\r\n",
            "Error|USB|Name|With|Pipes\r\n",
            "|USB|NoStatus\r\n",
            "Error|USB|\r\n",
            "OK|Class|Good Device\r\n",
            "Unknown|HIDClass|  Spaced Name  \r\n",
        );
        assert_eq!(
            parse_problem_devices(text),
            vec![
                (
                    "Error".to_string(),
                    "USB".to_string(),
                    "Unknown Device".to_string(),
                ),
                ("Error".to_string(), "USB".to_string(), String::new()),
                (
                    "OK".to_string(),
                    "Class".to_string(),
                    "Good Device".to_string(),
                ),
                (
                    "Unknown".to_string(),
                    "HIDClass".to_string(),
                    "  Spaced Name".to_string(),
                ),
            ]
        );
    }

    #[test]
    fn android_problem_devices_filters_by_friendly_name() {
        let text = concat!(
            "Error|AndroidUsbDeviceClass|Android Composite ADB Interface\r\n",
            "Error|USB|Headphone\r\n",
            "Error|USB|Unknown USB Device (Device Descriptor Request Failed)\r\n",
            "Error|USB|HUAWEI MTP Device\r\n",
            "Error|USB|USB Composite Device\r\n",
            "Error|Ports|便携设备 (COM3)\r\n",
            "Error|USB|未知设备\r\n",
            "Error|USB|unknown DEVICE\r\n",
            "Error|USB|Phone\r\n",
            "Error|USB|My Phone (COM3)\r\n",
            "Error|USB|-phone-\r\n",
            "Error|USB|Smartphone Case\r\n",
            "Error|USB|phone_case\r\n",
            "Error|USB|手机phone\r\n",
            "Error|USB|phone手机\r\n",
            "Error|USB|ADB Interface\r\n",
            "|USB|Android should be skipped for empty status\r\n",
        );
        let matched: Vec<String> = android_problem_devices(text)
            .into_iter()
            .map(|(_, _, name)| name)
            .collect();
        assert_eq!(
            matched,
            vec![
                "Android Composite ADB Interface".to_string(),
                "HUAWEI MTP Device".to_string(),
                "USB Composite Device".to_string(),
                "便携设备 (COM3)".to_string(),
                "未知设备".to_string(),
                "unknown DEVICE".to_string(),
                "Phone".to_string(),
                "My Phone (COM3)".to_string(),
                "-phone-".to_string(),
                "ADB Interface".to_string(),
            ]
        );
    }

    #[test]
    fn port_status_line_matches_legacy_lines() {
        assert_eq!(port_status_line(27183, None), info("  端口 27183：空闲"));
        assert_eq!(
            port_status_line(27183, Some("adb (pid 42)")),
            info("  端口 27183：adb (pid 42)（adb 的转发，正常）")
        );
        assert_eq!(
            port_status_line(27184, Some("ADB.EXE (pid 7)")),
            info("  端口 27184：ADB.EXE (pid 7)（adb 的转发，正常）")
        );
        assert_eq!(
            port_status_line(27184, Some("HDC.exe (pid 9)")),
            error("  端口 27184 被 HDC.exe (pid 9) 占用，投屏起不来，先关掉它")
        );
    }

    #[test]
    fn usb_mode_hint_delegates_to_messages() {
        let with_device = usb_mode_hint(1, &[]);
        assert_eq!(with_device.zh, "");
        assert_eq!(with_device.en, "");
        let no_device = usb_mode_hint(0, &[]);
        assert_eq!(no_device.zh, CHARGE_ONLY_ZH);
        assert_eq!(
            no_device.en,
            "No phone detected.  The usual reason is that the phone is still in \"Charge only\" mode: pull down the notification shade and change \"USB preferences\" to \"File transfer / MTP\" so adb can see it."
        );
        let row = |name: &str| ("Error".to_string(), "USB".to_string(), name.to_string());
        let problems = vec![
            row("Android Composite ADB Interface"),
            row("USB Composite Device"),
            row("便携设备 (COM3)"),
            row("Unknown Device"),
        ];
        let hint = usb_mode_hint(0, &problems);
        assert_eq!(
            hint.zh,
            "设备管理器里有 4 个无法识别的设备，看着像这台手机：Android Composite ADB Interface、USB Composite Device、便携设备 (COM3)。多半是缺 USB 驱动。"
        );
        assert_eq!(
            hint.en,
            "Device Manager lists 4 unrecognised devices that look like this phone: Android Composite ADB Interface、USB Composite Device、便携设备 (COM3).  Most likely the USB driver is missing."
        );
    }

    #[test]
    fn scripts_match_legacy_text_exactly() {
        assert_eq!(
            PROBLEM_DEVICES_SCRIPT,
            "Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue | Where-Object { $_.Status -ne 'OK' } | ForEach-Object { \"$($_.Status)|$($_.Class)|$($_.FriendlyName)\" }"
        );
        assert_eq!(
            HDC_PROCESSES_SCRIPT,
            "Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -match '^(hdc|hdb)' } | ForEach-Object { \"$($_.ProcessName)|$($_.Id)\" }"
        );
        assert_eq!(
            port_listeners_script(&[27183, 27184]),
            "Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue | Where-Object { @(27183,27184) -contains $_.LocalPort } | ForEach-Object { $n = (Get-Process -Id $_.OwningProcess -ErrorAction SilentlyContinue).ProcessName; \"$($_.LocalPort)|$($_.OwningProcess)|$n\" }"
        );
        assert_eq!(
            port_listeners_script(&[HDC_PORT]),
            "Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue | Where-Object { @(8710) -contains $_.LocalPort } | ForEach-Object { $n = (Get-Process -Id $_.OwningProcess -ErrorAction SilentlyContinue).ProcessName; \"$($_.LocalPort)|$($_.OwningProcess)|$n\" }"
        );
        assert_eq!(
            port_listeners_script(&[]),
            "Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue | Where-Object { @() -contains $_.LocalPort } | ForEach-Object { $n = (Get-Process -Id $_.OwningProcess -ErrorAction SilentlyContinue).ProcessName; \"$($_.LocalPort)|$($_.OwningProcess)|$n\" }"
        );
    }

    #[test]
    fn split_lines_matches_python_splitlines() {
        assert!(split_lines("").is_empty());
        assert_eq!(split_lines("a"), vec!["a"]);
        assert_eq!(split_lines("a\n"), vec!["a"]);
        assert_eq!(split_lines("a\r\n"), vec!["a"]);
        assert_eq!(split_lines("a\r\nb\rc\nd"), vec!["a", "b", "c", "d"]);
        assert_eq!(split_lines("a\n\nb"), vec!["a", "", "b"]);
        assert_eq!(split_lines("\r\n"), vec![""],);
    }

    #[test]
    fn report_render_and_json_shapes() {
        let empty = DiagnosticReport::default();
        assert_eq!(empty.render(), "");
        assert_eq!(empty.to_json(), json!({ "lines": [] }));
        let report = DiagnosticReport {
            lines: vec![
                DiagnosticLine {
                    level: DiagnosticLevel::Info,
                    text: "first".to_string(),
                },
                DiagnosticLine {
                    level: DiagnosticLevel::Error,
                    text: "second".to_string(),
                },
            ],
        };
        assert_eq!(report.render(), "first\nsecond");
        assert_eq!(
            report.to_json(),
            json!({
                "lines": [
                    { "level": "info", "text": "first" },
                    { "level": "error", "text": "second" },
                ]
            })
        );
        let level = DiagnosticLevel::Info;
        let copied = level;
        assert_eq!(level, copied);
        assert_ne!(DiagnosticLevel::Info, DiagnosticLevel::Error);
    }

    #[test]
    fn diagnose_entry_point_signature_is_read_only() {
        let entry: fn(&AdbConfig, &CancelToken) -> DiagnosticReport = diagnose;
        let _ = entry;
    }

    #[test]
    fn udp_port_listeners_script_matches_expected_text() {
        assert_eq!(LAN_PORT, 27185);
        assert_eq!([HOST_PORT, INPUT_PORT], [27183, 27184]);
        assert_eq!(
            udp_port_listeners_script(&[27185]),
            concat!(
                "Get-NetUDPEndpoint -ErrorAction SilentlyContinue | ",
                "Where-Object { @(27185) -contains $_.LocalPort } | ",
                "ForEach-Object { $n = (Get-Process -Id $_.OwningProcess -ErrorAction SilentlyContinue).ProcessName; ",
                "\"$($_.LocalPort)|$($_.OwningProcess)|$n\" }"
            )
        );
        assert_eq!(
            udp_port_listeners_script(&[27185, 31002]),
            udp_port_listeners_script(&[27185]).replace("@(27185)", "@(27185,31002)")
        );
    }

    #[test]
    fn lan_port_status_line_reports_free_own_and_foreign_holders() {
        assert_eq!(
            lan_port_status_line(27185, None),
            info("  端口 27185（UDP 发现）：空闲")
        );
        for own in [
            "dx-engine (pid 123)",
            "DroidExtend.Engine (pid 88)",
            "DroidExtend (pid 7)",
            "dx-app (pid 9)",
        ] {
            let line = lan_port_status_line(27185, Some(own));
            assert_eq!(line.level, DiagnosticLevel::Info, "{own}");
            assert_eq!(
                line.text,
                format!("  端口 27185（UDP 发现）：{own}（本程序正在监听）")
            );
        }
        assert_eq!(
            lan_port_status_line(27185, Some("vlc.exe (pid 42)")),
            error("  端口 27185（UDP 发现）被 vlc.exe (pid 42) 占用，无线发现可能失败")
        );
        assert_eq!(
            lan_port_status_line(31002, Some("? (pid 5)")),
            error("  端口 31002（UDP 发现）被 ? (pid 5) 占用，无线发现可能失败")
        );
        assert!(!is_own_listener("adbserver (pid 1)"));
        assert!(!is_own_listener("dx-engine-helper (pid 1)"));
        assert!(is_own_listener("dx-engine (pid 1)"));
    }

    #[test]
    fn diagnose_ports_with_checks_udp_after_tcp_and_accepts_own_listeners() {
        let config = missing_adb_config();
        let runner = FakeScriptRunner::new(vec![
            String::new(),
            String::new(),
            String::new(),
            "27183|4321|dx-engine\r\n27184|5555|adb\r\n".to_string(),
            "27185|4321|dx-engine\r\n".to_string(),
        ]);
        let cancel = CancelToken::new();
        let report = diagnose_ports_with(&config, &runner, &[27183, 27184], &[27185], &cancel);
        let texts: Vec<&str> = report.lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(
            &texts[4..],
            [
                "  端口 27183：dx-engine (pid 4321)（本程序正在监听）",
                "  端口 27184：adb (pid 5555)（adb 的转发，正常）",
                "  端口 27185（UDP 发现）：dx-engine (pid 4321)（本程序正在监听）",
                "—— 诊断结束 ——",
            ]
        );
        assert_eq!(report.lines[4].level, DiagnosticLevel::Info);
        assert_eq!(report.lines[5].level, DiagnosticLevel::Info);
        assert_eq!(report.lines[6].level, DiagnosticLevel::Info);
        // Our own listeners must never be reported as port conflicts; the only
        // error lines left come from the missing adb fixture.
        let port_errors: Vec<&str> = report
            .lines
            .iter()
            .filter(|line| line.level == DiagnosticLevel::Error && line.text.contains("端口"))
            .map(|line| line.text.as_str())
            .collect();
        assert!(
            port_errors.is_empty(),
            "unexpected port errors: {port_errors:?}"
        );
        let calls = runner.calls();
        assert_eq!(calls.len(), 5);
        assert_eq!(calls[3], port_listeners_script(&[27183, 27184]));
        assert_eq!(calls[4], udp_port_listeners_script(&[27185]));
    }

    #[test]
    fn diagnose_ports_with_flags_foreign_udp_holder_and_custom_ports() {
        let config = missing_adb_config();
        let runner = FakeScriptRunner::new(vec![
            String::new(),
            String::new(),
            String::new(),
            "31000|42|vlc.exe\r\n31001|43|adb.exe\r\n".to_string(),
            "31002|99|some-other.exe\r\n".to_string(),
        ]);
        let cancel = CancelToken::new();
        let report = diagnose_ports_with(&config, &runner, &[31000, 31001], &[31002], &cancel);
        assert_eq!(
            report.lines[4],
            error("  端口 31000 被 vlc.exe (pid 42) 占用，投屏起不来，先关掉它")
        );
        assert_eq!(
            report.lines[5],
            info("  端口 31001：adb.exe (pid 43)（adb 的转发，正常）")
        );
        assert_eq!(
            report.lines[6],
            error("  端口 31002（UDP 发现）被 some-other.exe (pid 99) 占用，无线发现可能失败")
        );
        assert_eq!(report.lines[7], info("—— 诊断结束 ——"));
        let calls = runner.calls();
        assert_eq!(calls.len(), 5);
        assert_eq!(calls[3], port_listeners_script(&[31000, 31001]));
        assert_eq!(calls[4], udp_port_listeners_script(&[31002]));
    }

    #[test]
    fn diagnose_with_remains_tcp_only_for_injected_callers() {
        let config = missing_adb_config();
        let legacy_runner = FakeScriptRunner::default();
        let explicit_runner = FakeScriptRunner::default();
        let cancel = CancelToken::new();
        let legacy = diagnose_with(&config, &legacy_runner, &[HOST_PORT, INPUT_PORT], &cancel);
        let explicit = diagnose_ports_with(
            &config,
            &explicit_runner,
            &[HOST_PORT, INPUT_PORT],
            &[],
            &cancel,
        );
        assert_eq!(legacy, explicit);
        assert_eq!(legacy.lines.len(), 7);
        assert!(legacy.lines.iter().all(|line| !line.text.contains("UDP")));
        assert_eq!(legacy_runner.calls().len(), 4);
        assert_eq!(explicit_runner.calls().len(), 4);
        assert!(explicit_runner
            .calls()
            .iter()
            .all(|call| !call.contains("Get-NetUDPEndpoint")));
    }
}
