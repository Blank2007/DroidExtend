//! Device discovery: `adb devices -l` parsing, probing/selection and phone info.
//!
//! Replicates the legacy `host/adb.py` and `host/session.py` rules while fixing
//! the old unconditional first-line skip: daemon banners and adb chatter are
//! filtered explicitly and unknown device states normalize to `?`.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::time::Duration;

use dx_core::DxError;

pub use dx_core::i18n::Language;

use crate::adb::{Adb, AdbConfig};
use crate::messages::{
    self, adb_no_answer, cancelled, no_device_on_cable, no_usable_device, phone_not_authorized,
    serial_not_found, serial_wrong_state, wrong_device_state, DeviceFailure, LocalizedMessage,
};
use crate::transport::CancelToken;

/// Timeout of `adb devices -l`.
const DEVICES_TIMEOUT: Duration = Duration::from_secs(25);
/// Timeout of `adb shell getprop`.
const GETPROP_TIMEOUT: Duration = Duration::from_secs(25);

/// Known states reported by `adb devices -l` (frozen list from the legacy host).
pub const DEVICE_STATES: [&str; 13] = [
    "device",
    "offline",
    "unauthorized",
    "bootloader",
    "recovery",
    "sideload",
    "connecting",
    "authorizing",
    "unknown",
    "no",
    "host",
    "rescue",
    "fastboot",
];

/// One row parsed from `adb devices -l`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// Device serial (or `host:port` for wireless devices).
    pub serial: String,
    /// Normalized state; unknown states become `"?"`.
    pub state: String,
    /// The original line, without its line terminator and without trimming.
    pub raw: String,
    /// Remaining `key:value` tokens from `devices -l` (duplicates keep the last value).
    pub fields: BTreeMap<String, String>,
}

impl Device {
    /// Human-readable label: `"<model|serial>  [<state>]  <serial>"`.
    ///
    /// Both separator gaps are exactly two spaces, matching the legacy format.
    #[must_use]
    pub fn label(&self) -> String {
        let model = self
            .fields
            .get("model")
            .map(String::as_str)
            .filter(|value| !value.is_empty())
            .unwrap_or(self.serial.as_str());
        format!("{model}  [{}]  {}", self.state, self.serial)
    }
}

/// Result of parsing complete `adb devices -l` output.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceListing {
    /// Parsed device rows in output order.
    pub devices: Vec<Device>,
    /// The original output text, kept for diagnostics and evidence.
    pub raw: String,
}

impl DeviceListing {
    /// Iterator over devices whose state is exactly `"device"`.
    pub fn ready(&self) -> impl Iterator<Item = &Device> {
        self.devices
            .iter()
            .filter(|device| device.state == "device")
    }
}

/// Parse `adb devices -l` output.
///
/// Empty lines, daemon banners (`* ...`), the `List of devices attached` header,
/// and `adb server ...` / `adb: ...` chatter are skipped. Unknown device states
/// become `"?"`. Lines are split on LF, CRLF and bare CR.
#[must_use]
pub fn parse_devices(text: &str) -> DeviceListing {
    let mut devices = Vec::new();
    for line in split_output_lines(text) {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('*')
            || trimmed == "List of devices attached"
            || trimmed.starts_with("adb server")
            || trimmed.starts_with("adb:")
        {
            continue;
        }
        let mut tokens = trimmed.split_whitespace();
        let Some(serial) = tokens.next() else {
            continue;
        };
        let Some(state_token) = tokens.next() else {
            continue;
        };
        let state = if DEVICE_STATES.contains(&state_token) {
            state_token.to_string()
        } else {
            "?".to_string()
        };
        let mut fields = BTreeMap::new();
        for token in tokens {
            if let Some((key, value)) = token.split_once(':') {
                fields.insert(key.to_string(), value.to_string());
            }
        }
        devices.push(Device {
            serial: serial.to_string(),
            state,
            raw: line.to_string(),
            fields,
        });
    }
    DeviceListing {
        devices,
        raw: text.to_string(),
    }
}

/// Result of probing for a ready device without side effects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeOutcome {
    /// At least one device is ready; the first ready device was chosen.
    Ready {
        /// The selected device.
        device: Device,
        /// Every parsed row in output order.
        devices: Vec<Device>,
    },
    /// No device rows were reported.
    NoDevice {
        /// Raw output of `adb devices -l`.
        raw: String,
    },
    /// No device is ready and at least one is waiting for authorization.
    Unauthorized {
        /// Every parsed row in output order.
        devices: Vec<Device>,
    },
    /// No device is ready and none is unauthorized.
    WrongState {
        /// Every parsed row in output order.
        devices: Vec<Device>,
    },
    /// adb could not be run or returned a non-zero exit code.
    AdbFailed {
        /// Rendered [`DxError`] detail.
        detail: String,
    },
    /// The operation was cancelled.
    Cancelled,
}

/// Outcome of [`probe_device`] plus the raw `adb devices -l` output.
#[derive(Debug, Clone)]
pub struct ProbeResult {
    /// Classified outcome.
    pub outcome: ProbeOutcome,
    /// Raw output text (`adb devices -l` output, or empty when adb failed).
    pub raw_output: String,
}

impl ProbeResult {
    /// The selected ready device, if the probe succeeded.
    #[must_use]
    pub fn device(&self) -> Option<&Device> {
        match &self.outcome {
            ProbeOutcome::Ready { device, .. } => Some(device),
            _ => None,
        }
    }

    /// Localized user-facing message for a non-ready outcome.
    ///
    /// Returns `None` when a ready device was found. The message is bilingual;
    /// call [`LocalizedMessage::text`] with `lang` to render it.
    #[must_use]
    pub fn user_message(&self, _lang: Language) -> Option<LocalizedMessage> {
        match &self.outcome {
            ProbeOutcome::Ready { .. } => None,
            ProbeOutcome::NoDevice { .. } => Some(no_device_on_cable()),
            ProbeOutcome::Unauthorized { .. } => Some(phone_not_authorized()),
            ProbeOutcome::WrongState { devices } => {
                Some(wrong_device_state(&format_states(devices)))
            }
            ProbeOutcome::AdbFailed { detail } => Some(adb_no_answer(detail)),
            ProbeOutcome::Cancelled => Some(cancelled()),
        }
    }
}

/// Probe for a ready device using an existing [`Adb`] facade.
///
/// Never modifies device or reverse state. Cancellation is reported as
/// [`ProbeOutcome::Cancelled`]; adb failures as [`ProbeOutcome::AdbFailed`].
#[must_use]
pub fn probe_device(adb: &Adb, cancel: &CancelToken) -> ProbeResult {
    if cancel.is_cancelled() {
        return cancelled_probe();
    }
    match adb.devices(cancel) {
        Ok(listing) => classify_listing(listing),
        Err(error) => {
            if matches!(error, DxError::Cancelled) || cancel.is_cancelled() {
                cancelled_probe()
            } else {
                ProbeResult {
                    outcome: ProbeOutcome::AdbFailed {
                        detail: error.to_string(),
                    },
                    raw_output: String::new(),
                }
            }
        }
    }
}

/// Resolve adb from `config` and probe for a ready device.
///
/// Missing adb (or any [`Adb::new`] failure) becomes
/// [`ProbeOutcome::AdbFailed`]. A pre-cancelled token returns
/// [`ProbeOutcome::Cancelled`] without touching the filesystem.
#[must_use]
pub fn probe_with_config(config: &AdbConfig, cancel: &CancelToken) -> ProbeResult {
    if cancel.is_cancelled() {
        return cancelled_probe();
    }
    match Adb::new(config.clone()) {
        Ok(adb) => probe_device(&adb, cancel),
        Err(error) => {
            if matches!(error, DxError::Cancelled) || cancel.is_cancelled() {
                cancelled_probe()
            } else {
                ProbeResult {
                    outcome: ProbeOutcome::AdbFailed {
                        detail: error.to_string(),
                    },
                    raw_output: String::new(),
                }
            }
        }
    }
}

/// Why [`select_device`] could not pick a device.
#[derive(Debug, Clone)]
pub enum SelectFailure {
    /// No pinned device was requested and no ready device exists.
    Listed(Box<DeviceListing>),
    /// The pinned serial is not present in the listing.
    PinnedMissing {
        /// The serial that was requested.
        serial: String,
        /// Every parsed row in output order.
        devices: Vec<Device>,
    },
    /// The pinned serial exists but is not in the `device` state.
    PinnedWrongState {
        /// The matching row with its non-ready state.
        device: Device,
        /// Every parsed row in output order.
        devices: Vec<Device>,
    },
    /// The operation was cancelled.
    Cancelled,
}

/// Select a device from a listing, optionally pinned to an exact serial.
///
/// With a non-empty `pinned` serial only `serial == pinned && state == "device"`
/// matches; there is never a fallback to the first ready device. `None` or an
/// empty string applies the legacy rule: pick the first ready device, otherwise
/// return [`SelectFailure::Listed`].
pub fn select_device<'a>(
    listing: &'a DeviceListing,
    pinned: Option<&str>,
) -> Result<&'a Device, SelectFailure> {
    match pinned {
        Some(serial) if !serial.is_empty() => {
            if let Some(device) = listing
                .devices
                .iter()
                .find(|device| device.serial == serial && device.state == "device")
            {
                Ok(device)
            } else if let Some(device) = listing
                .devices
                .iter()
                .find(|device| device.serial == serial)
            {
                Err(SelectFailure::PinnedWrongState {
                    device: device.clone(),
                    devices: listing.devices.clone(),
                })
            } else {
                Err(SelectFailure::PinnedMissing {
                    serial: serial.to_string(),
                    devices: listing.devices.clone(),
                })
            }
        }
        _ => listing
            .ready()
            .next()
            .ok_or_else(|| SelectFailure::Listed(Box::new(listing.clone()))),
    }
}

/// Find a ready device, returning a localized [`DeviceFailure`] otherwise.
///
/// Uses the frozen legacy message `没有可用的安卓设备（adb devices: <states>）`
/// with `无` when no device rows exist (the English copy also uses `无`).
pub fn find_device(adb: &Adb, cancel: &CancelToken) -> Result<Device, DeviceFailure> {
    if cancel.is_cancelled() {
        return Err(DeviceFailure::with_source(
            cancelled(),
            DxError::cancelled(),
        ));
    }
    let listing = adb.devices(cancel).map_err(device_failure_from_adb_error)?;
    select_device(&listing, None)
        .cloned()
        .map_err(select_failure_to_device_failure)
}

/// Find a ready device with the exact pinned `serial`.
///
/// An empty serial is rejected as [`DxError::InvalidInput`] before adb runs.
/// A pinned device never falls back to another device.
pub fn find_device_pinned(
    adb: &Adb,
    serial: &str,
    cancel: &CancelToken,
) -> Result<Device, DeviceFailure> {
    if serial.is_empty() {
        return Err(DeviceFailure::with_source(
            serial_not_found(serial),
            DxError::invalid("device serial must not be empty"),
        ));
    }
    if cancel.is_cancelled() {
        return Err(DeviceFailure::with_source(
            cancelled(),
            DxError::cancelled(),
        ));
    }
    let listing = adb.devices(cancel).map_err(device_failure_from_adb_error)?;
    select_device(&listing, Some(serial))
        .cloned()
        .map_err(select_failure_to_device_failure)
}

/// Selected getprop fields describing the phone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PhoneInfo {
    /// `ro.product.manufacturer`.
    pub manufacturer: String,
    /// `ro.product.model`.
    pub model: String,
    /// `ro.product.brand`.
    pub brand: String,
    /// `ro.build.version.release`.
    pub android_release: String,
    /// `ro.build.version.sdk`.
    pub sdk: String,
    /// `ro.build.version.harmonyos`.
    pub harmonyos: String,
    /// `ro.build.version.emui`.
    pub emui: String,
    /// `hw_sc.build.platform.version`.
    pub hw_sc: String,
}

/// Parse the eight selected properties out of `getprop` output.
///
/// Mirrors the legacy `re.match(r"\[(.+?)\]\s*:\s*\[(.*?)\]", line.strip())`
/// rule: only lines beginning with `[key]: [value]` are considered, only the
/// eight fields of [`PhoneInfo`] are kept, empty values are ignored, and later
/// duplicates overwrite earlier ones.
#[must_use]
pub fn parse_getprop(text: &str) -> PhoneInfo {
    let mut info = PhoneInfo::default();
    for line in split_output_lines(text) {
        let Some((key, value)) = parse_prop_line(line) else {
            continue;
        };
        if value.is_empty() {
            continue;
        }
        if let Some(slot) = info_field_mut(&mut info, key) {
            *slot = value.to_string();
        }
    }
    info
}

/// Whether the phone is a Huawei/Honor/HarmonyOS device.
///
/// Checks manufacturer, brand, harmonyos and hw_sc (never the model), matching
/// the legacy lowercase substring test against `huawei`, `honor` and `harmony`.
#[must_use]
pub fn is_huawei(info: &PhoneInfo) -> bool {
    let blob = format!(
        "{} {} {} {}",
        info.manufacturer, info.brand, info.harmonyos, info.hw_sc
    )
    .to_lowercase();
    const VENDORS: [&str; 3] = ["huawei", "honor", "harmony"];
    VENDORS.iter().any(|vendor| blob.contains(vendor))
}

/// Compose the diagnostic phone line (`<name> · <os> (API <sdk>)`).
///
/// An all-empty [`PhoneInfo`] falls back to `serial`. The OS priority is
/// HarmonyOS (from `harmonyos` or `hw_sc`, prefixed with `HarmonyOS ` unless it
/// already starts with `harmony`), then `EMUI <emui>`, then `Android <release or ?>`.
#[must_use]
pub fn describe_phone(info: &PhoneInfo, serial: &str) -> String {
    if info == &PhoneInfo::default() {
        return serial.to_string();
    }
    let mut name = String::new();
    for part in [&info.manufacturer, &info.model] {
        if !part.is_empty() {
            if !name.is_empty() {
                name.push(' ');
            }
            name.push_str(part);
        }
    }
    if name.is_empty() {
        name.push_str(serial);
    }
    let os_bit = if !info.harmonyos.is_empty() || !info.hw_sc.is_empty() {
        let raw = if !info.harmonyos.is_empty() {
            info.harmonyos.as_str()
        } else {
            info.hw_sc.as_str()
        };
        if raw.to_lowercase().starts_with("harmony") {
            raw.to_string()
        } else {
            format!("HarmonyOS {raw}")
        }
    } else if !info.emui.is_empty() {
        format!("EMUI {}", info.emui)
    } else if info.android_release.is_empty() {
        "Android ?".to_string()
    } else {
        format!("Android {}", info.android_release)
    };
    let api = if info.sdk.is_empty() {
        String::new()
    } else {
        format!(" (API {})", info.sdk)
    };
    format!("{name} · {os_bit}{api}")
}

/// The five-line Huawei troubleshooting hint block (delegates to the frozen copy).
#[must_use]
pub fn huawei_hints(lang: Language) -> [String; 5] {
    messages::huawei_hints(lang)
}

impl Adb {
    /// Run `adb devices -l` (25s timeout) and parse the listing.
    ///
    /// A non-zero exit code becomes [`DxError::Adb`] carrying the raw output;
    /// successful output keeps the original text in [`DeviceListing::raw`].
    pub fn devices(&self, cancel: &CancelToken) -> dx_core::Result<DeviceListing> {
        if cancel.is_cancelled() {
            return Err(DxError::cancelled());
        }
        let output = self.run_raw(
            vec![OsString::from("devices"), OsString::from("-l")],
            DEVICES_TIMEOUT,
            cancel,
        )?;
        if output.code != Some(0) {
            return Err(DxError::adb(output.code, output.text));
        }
        Ok(parse_devices(&output.text))
    }

    /// Run `adb -s <serial> shell getprop` (25s timeout) and parse [`PhoneInfo`].
    ///
    /// Any transport, cancellation or invalid-serial failure yields the default
    /// (empty) [`PhoneInfo`]; the exit code is ignored when parsing output.
    #[must_use]
    pub fn phone_info(&self, serial: &str, cancel: &CancelToken) -> PhoneInfo {
        if cancel.is_cancelled() {
            return PhoneInfo::default();
        }
        match self.shell_one(serial, "getprop", GETPROP_TIMEOUT, cancel) {
            Ok(output) => parse_getprop(&output.text),
            Err(_) => PhoneInfo::default(),
        }
    }
}

fn cancelled_probe() -> ProbeResult {
    ProbeResult {
        outcome: ProbeOutcome::Cancelled,
        raw_output: String::new(),
    }
}

fn classify_listing(listing: DeviceListing) -> ProbeResult {
    let raw_output = listing.raw.clone();
    let devices = listing.devices;
    if let Some(device) = devices.iter().find(|device| device.state == "device") {
        return ProbeResult {
            outcome: ProbeOutcome::Ready {
                device: device.clone(),
                devices,
            },
            raw_output,
        };
    }
    if devices.is_empty() {
        return ProbeResult {
            outcome: ProbeOutcome::NoDevice {
                raw: raw_output.clone(),
            },
            raw_output,
        };
    }
    if devices.iter().any(|device| device.state == "unauthorized") {
        return ProbeResult {
            outcome: ProbeOutcome::Unauthorized { devices },
            raw_output,
        };
    }
    ProbeResult {
        outcome: ProbeOutcome::WrongState { devices },
        raw_output,
    }
}

fn device_failure_from_adb_error(error: DxError) -> DeviceFailure {
    if matches!(error, DxError::Cancelled) {
        DeviceFailure::with_source(cancelled(), error)
    } else {
        DeviceFailure::with_source(no_usable_device("无"), error)
    }
}

fn select_failure_to_device_failure(failure: SelectFailure) -> DeviceFailure {
    match failure {
        SelectFailure::Listed(listing) => {
            DeviceFailure::new(no_usable_device(&states_or_wu(&listing.devices)))
        }
        SelectFailure::PinnedMissing { serial, .. } => {
            DeviceFailure::new(serial_not_found(&serial))
        }
        SelectFailure::PinnedWrongState { device, .. } => {
            DeviceFailure::new(serial_wrong_state(&device.serial, &device.state))
        }
        SelectFailure::Cancelled => DeviceFailure::new(cancelled()),
    }
}

fn format_states(devices: &[Device]) -> String {
    devices
        .iter()
        .map(|device| format!("{}={}", device.serial, device.state))
        .collect::<Vec<_>>()
        .join(", ")
}

fn states_or_wu(devices: &[Device]) -> String {
    let states = format_states(devices);
    if states.is_empty() {
        "无".to_string()
    } else {
        states
    }
}

fn parse_prop_line(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix('[')?;
    let mut search_from = 0;
    while let Some(offset) = rest[search_from..].find(']') {
        let close = search_from + offset;
        if close > 0 {
            let after_close = &rest[close + 1..];
            if let Some(after_colon) = after_close.trim_start().strip_prefix(':') {
                if let Some(after_open) = after_colon.trim_start().strip_prefix('[') {
                    if let Some(end) = after_open.find(']') {
                        return Some((&rest[..close], &after_open[..end]));
                    }
                }
            }
        }
        search_from = close + 1;
    }
    None
}

fn info_field_mut<'a>(info: &'a mut PhoneInfo, key: &str) -> Option<&'a mut String> {
    match key {
        "ro.product.manufacturer" => Some(&mut info.manufacturer),
        "ro.product.model" => Some(&mut info.model),
        "ro.product.brand" => Some(&mut info.brand),
        "ro.build.version.release" => Some(&mut info.android_release),
        "ro.build.version.sdk" => Some(&mut info.sdk),
        "ro.build.version.harmonyos" => Some(&mut info.harmonyos),
        "ro.build.version.emui" => Some(&mut info.emui),
        "hw_sc.build.platform.version" => Some(&mut info.hw_sc),
        _ => None,
    }
}

fn split_output_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let bytes = text.as_bytes();
    let mut start = 0;
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\n' => {
                lines.push(&text[start..index]);
                index += 1;
                start = index;
            }
            b'\r' => {
                lines.push(&text[start..index]);
                index += 1;
                if index < bytes.len() && bytes[index] == b'\n' {
                    index += 1;
                }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::Arc;

    use crate::transport::{FakeReply, FakeTransport};

    const SERIAL: &str = "SER123";

    fn output(code: i32, text: &str) -> FakeReply {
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
            AdbConfig::from_root(PathBuf::from("root")),
        );
        (adb, transport)
    }

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    fn missing_adb_config() -> AdbConfig {
        AdbConfig {
            adb_path: None,
            root: PathBuf::from("D:/probe_test/__dx_no_such_root__"),
            path_env: Some(OsString::from("Z:/__dx_no_such_path__")),
            temp_dir: None,
            capture_dir: None,
            default_timeout: crate::DEFAULT_TIMEOUT,
        }
    }

    #[test]
    fn parse_devices_empty_and_banner_only() {
        let listing = parse_devices("");
        assert!(listing.devices.is_empty());
        assert_eq!(listing.raw, "");
        let banner = "* daemon not running; starting now at tcp:5037\n* daemon started successfully\nList of devices attached\n\n";
        let listing = parse_devices(banner);
        assert!(listing.devices.is_empty());
        assert_eq!(listing.raw, banner);
    }

    #[test]
    fn parse_devices_skips_daemon_and_adb_chatter() {
        let text = "* daemon not running; starting now at tcp:5037\n* daemon started successfully\nList of devices attached\nadb server version (41) doesn't match this client (40); killing...\nadb: cannot connect to daemon\n\nSER1\tdevice\n";
        let listing = parse_devices(text);
        assert_eq!(listing.devices.len(), 1);
        assert_eq!(listing.devices[0].serial, "SER1");
        assert_eq!(listing.devices[0].state, "device");
        assert_eq!(listing.devices[0].raw, "SER1\tdevice");
        assert_eq!(listing.raw, text);
    }

    #[test]
    fn parse_devices_standard_rows_and_states() {
        let text = "List of devices attached\r\nSER1\tdevice\r\n192.168.1.5:5555\toffline\r\nemulator-5554\tunauthorized\r\nSER2 weirdstate\r\n";
        let listing = parse_devices(text);
        assert_eq!(listing.devices.len(), 4);
        assert_eq!(listing.devices[0].serial, "SER1");
        assert_eq!(listing.devices[0].state, "device");
        assert_eq!(listing.devices[1].serial, "192.168.1.5:5555");
        assert_eq!(listing.devices[1].state, "offline");
        assert_eq!(listing.devices[2].serial, "emulator-5554");
        assert_eq!(listing.devices[2].state, "unauthorized");
        assert_eq!(listing.devices[3].serial, "SER2");
        assert_eq!(listing.devices[3].state, "?");
        assert_eq!(listing.devices[3].raw, "SER2 weirdstate");
        assert_eq!(listing.ready().count(), 1);
    }

    #[test]
    fn parse_devices_fields_and_duplicates() {
        let text = "SER1\tdevice usb:1-1 product:x model:My device:y model:Second\n";
        let listing = parse_devices(text);
        let device = &listing.devices[0];
        assert_eq!(device.fields.get("usb").map(String::as_str), Some("1-1"));
        assert_eq!(device.fields.get("product").map(String::as_str), Some("x"));
        assert_eq!(device.fields.get("device").map(String::as_str), Some("y"));
        assert_eq!(
            device.fields.get("model").map(String::as_str),
            Some("Second")
        );
        assert_eq!(device.label(), "Second  [device]  SER1");
    }

    #[test]
    fn parse_devices_label_falls_back_to_serial_and_keeps_spacing() {
        let text = "  SER1\t  device   usb:1-1\nNO_MODEL\toffline\n";
        let listing = parse_devices(text);
        assert_eq!(listing.devices[0].label(), "SER1  [device]  SER1");
        assert_eq!(listing.devices[1].label(), "NO_MODEL  [offline]  NO_MODEL");
        assert_eq!(listing.devices[0].raw, "  SER1\t  device   usb:1-1");
    }

    #[test]
    fn parse_devices_handles_crlf_and_bare_cr() {
        let text = "List of devices attached\rSER1\tdevice\rSER2\toffline\r";
        let listing = parse_devices(text);
        assert_eq!(listing.devices.len(), 2);
        assert_eq!(listing.devices[0].serial, "SER1");
        assert_eq!(listing.devices[1].serial, "SER2");
        assert_eq!(listing.devices[0].raw, "SER1\tdevice");
    }

    #[test]
    fn probe_ready_picks_first_and_keeps_raw() {
        let text =
            "List of devices attached\nSER1\toffline\nSER2\tdevice model:Pixel\nSER3\tdevice\n";
        let (adb, transport) = fake_adb(vec![output(0, text)]);
        let token = CancelToken::new();
        let result = probe_device(&adb, &token);
        assert_eq!(result.raw_output, text);
        assert_eq!(result.device().map(|d| d.serial.as_str()), Some("SER2"));
        match &result.outcome {
            ProbeOutcome::Ready { device, devices } => {
                assert_eq!(device.serial, "SER2");
                assert_eq!(devices.len(), 3);
            }
            other => panic!("expected Ready, got {other:?}"),
        }
        assert!(result.user_message(Language::Zh).is_none());
        assert!(result.user_message(Language::En).is_none());
        assert_eq!(transport.call_args(), vec![args(&["devices", "-l"])]);
        assert_eq!(transport.calls()[0].timeout, Duration::from_secs(25));
    }

    #[test]
    fn probe_no_device_reports_raw_and_message() {
        let text = "List of devices attached\n";
        let (adb, _) = fake_adb(vec![output(0, text)]);
        let token = CancelToken::new();
        let result = probe_device(&adb, &token);
        match &result.outcome {
            ProbeOutcome::NoDevice { raw } => assert_eq!(raw, text),
            other => panic!("expected NoDevice, got {other:?}"),
        }
        assert!(result.device().is_none());
        let message = result.user_message(Language::Zh).expect("message");
        assert_eq!(
            message.text(Language::Zh),
            "数据线上没有设备（也可能 USB 调试没打开）"
        );
        assert_eq!(message.text(Language::Auto), message.text(Language::Zh));
        assert_eq!(
            result
                .user_message(Language::En)
                .expect("en")
                .text(Language::En),
            "there is no device on the cable (or USB debugging is off)"
        );
    }

    #[test]
    fn probe_unauthorized_takes_priority_over_wrong_state() {
        let text =
            "List of devices attached\nSER1\toffline\nSER2\tunauthorized\nSER3\tbootloader\n";
        let (adb, _) = fake_adb(vec![output(0, text)]);
        let token = CancelToken::new();
        let result = probe_device(&adb, &token);
        match &result.outcome {
            ProbeOutcome::Unauthorized { devices } => assert_eq!(devices.len(), 3),
            other => panic!("expected Unauthorized, got {other:?}"),
        }
        let message = result.user_message(Language::Zh).expect("message");
        assert_eq!(
            message.text(Language::Zh),
            "手机还没授权这台电脑，在手机上点「允许」"
        );
    }

    #[test]
    fn probe_wrong_state_joins_states_in_order() {
        let text = "List of devices attached\nSER1\toffline\nSER2\tbootloader\nSER3\tweird\n";
        let (adb, _) = fake_adb(vec![output(0, text)]);
        let token = CancelToken::new();
        let result = probe_device(&adb, &token);
        match &result.outcome {
            ProbeOutcome::WrongState { devices } => assert_eq!(devices.len(), 3),
            other => panic!("expected WrongState, got {other:?}"),
        }
        let message = result.user_message(Language::Zh).expect("message");
        assert_eq!(
            message.text(Language::Zh),
            "设备状态不对：SER1=offline, SER2=bootloader, SER3=?"
        );
    }

    #[test]
    fn probe_adb_failure_reports_detail() {
        let (adb, transport) = fake_adb(vec![FakeReply::Io("spawn failed".into())]);
        let token = CancelToken::new();
        let result = probe_device(&adb, &token);
        match &result.outcome {
            ProbeOutcome::AdbFailed { detail } => {
                assert!(detail.contains("spawn failed"), "detail: {detail}");
            }
            other => panic!("expected AdbFailed, got {other:?}"),
        }
        assert_eq!(result.raw_output, "");
        assert!(result.device().is_none());
        let message = result.user_message(Language::Zh).expect("message");
        assert!(message.text(Language::Zh).starts_with("adb 没有应答："));
        assert_eq!(transport.calls().len(), 1);

        let (adb, _) = fake_adb(vec![output(1, "adb: cannot connect to daemon")]);
        let result = probe_device(&adb, &token);
        match &result.outcome {
            ProbeOutcome::AdbFailed { detail } => {
                assert!(
                    detail.contains("cannot connect to daemon"),
                    "detail: {detail}"
                );
            }
            other => panic!("expected AdbFailed, got {other:?}"),
        }
    }

    #[test]
    fn probe_cancellation_is_reported_without_commands() {
        let token = CancelToken::new();
        token.cancel();
        let (adb, transport) = fake_adb(vec![output(0, "SER1\tdevice")]);
        let result = probe_device(&adb, &token);
        assert_eq!(result.outcome, ProbeOutcome::Cancelled);
        assert!(transport.calls().is_empty());
        let message = result.user_message(Language::Zh).expect("message");
        assert_eq!(message.text(Language::Zh), cancelled().text(Language::Zh));

        let (adb, transport) = fake_adb(vec![FakeReply::Cancelled]);
        let token = CancelToken::new();
        let result = probe_device(&adb, &token);
        assert_eq!(result.outcome, ProbeOutcome::Cancelled);
        assert_eq!(transport.calls().len(), 1);
    }

    #[test]
    fn probe_with_config_missing_adb_becomes_adb_failed() {
        let config = missing_adb_config();
        let token = CancelToken::new();
        let result = probe_with_config(&config, &token);
        match &result.outcome {
            ProbeOutcome::AdbFailed { detail } => {
                assert!(detail.contains("adb not found"), "detail: {detail}");
            }
            other => panic!("expected AdbFailed, got {other:?}"),
        }
        assert_eq!(result.raw_output, "");

        let token = CancelToken::new();
        token.cancel();
        let result = probe_with_config(&config, &token);
        assert_eq!(result.outcome, ProbeOutcome::Cancelled);
    }

    #[test]
    fn select_device_pinned_matches_exact_ready_serial() {
        let listing =
            parse_devices("List of devices attached\nSER1\tdevice\nSER2\toffline\nSER3\tdevice\n");
        assert_eq!(
            select_device(&listing, None).expect("default").serial,
            "SER1"
        );
        assert_eq!(
            select_device(&listing, Some("SER3"))
                .expect("pinned")
                .serial,
            "SER3"
        );
        assert_eq!(
            select_device(&listing, Some(""))
                .expect("empty pinned")
                .serial,
            "SER1"
        );
    }

    #[test]
    fn select_device_pinned_never_falls_back() {
        let listing = parse_devices("List of devices attached\nSER1\toffline\nSER2\tdevice\n");
        match select_device(&listing, Some("MISSING")) {
            Err(SelectFailure::PinnedMissing { serial, devices }) => {
                assert_eq!(serial, "MISSING");
                assert_eq!(devices.len(), 2);
            }
            other => panic!("expected PinnedMissing, got {other:?}"),
        }
        match select_device(&listing, Some("SER1")) {
            Err(SelectFailure::PinnedWrongState { device, devices }) => {
                assert_eq!(device.serial, "SER1");
                assert_eq!(device.state, "offline");
                assert_eq!(devices.len(), 2);
            }
            other => panic!("expected PinnedWrongState, got {other:?}"),
        }
    }

    #[test]
    fn select_device_unpinned_lists_when_nothing_ready() {
        let listing =
            parse_devices("List of devices attached\nSER1\toffline\nSER2\tunauthorized\n");
        match select_device(&listing, None) {
            Err(SelectFailure::Listed(inner)) => {
                assert_eq!(inner.devices.len(), 2);
                assert_eq!(inner.raw, listing.raw);
            }
            other => panic!("expected Listed, got {other:?}"),
        }
        match select_device(&listing, Some("")) {
            Err(SelectFailure::Listed(_)) => {}
            other => panic!("expected Listed, got {other:?}"),
        }
    }

    #[test]
    fn find_device_returns_first_ready() {
        let text = "List of devices attached\nSER1\tdevice\nSER2\tdevice\n";
        let (adb, transport) = fake_adb(vec![output(0, text)]);
        let token = CancelToken::new();
        let device = find_device(&adb, &token).expect("device");
        assert_eq!(device.serial, "SER1");
        assert_eq!(transport.call_args(), vec![args(&["devices", "-l"])]);
        assert_eq!(transport.calls()[0].timeout, Duration::from_secs(25));
    }

    #[test]
    fn find_device_no_ready_uses_frozen_message() {
        let text = "List of devices attached\nS1\toffline\nS2\tunauthorized\n";
        let (adb, _) = fake_adb(vec![output(0, text)]);
        let token = CancelToken::new();
        let failure = find_device(&adb, &token).expect_err("no ready device");
        assert_eq!(
            failure.text(Language::Zh),
            "没有可用的安卓设备（adb devices: S1=offline, S2=unauthorized）"
        );
        assert_eq!(
            failure.text(Language::En),
            "No usable Android device (adb devices: S1=offline, S2=unauthorized)"
        );

        let (adb, _) = fake_adb(vec![output(0, "List of devices attached\n")]);
        let failure = find_device(&adb, &token).expect_err("empty");
        assert_eq!(
            failure.text(Language::Zh),
            "没有可用的安卓设备（adb devices: 无）"
        );
        assert!(failure.text(Language::En).contains("无"));
    }

    #[test]
    fn find_device_adb_error_keeps_source_in_diagnostic() {
        let (adb, _) = fake_adb(vec![FakeReply::Adb("device offline".into())]);
        let token = CancelToken::new();
        let failure = find_device(&adb, &token).expect_err("adb error");
        assert_eq!(
            failure.text(Language::Zh),
            "没有可用的安卓设备（adb devices: 无）"
        );
        assert!(failure.diagnostic().contains("device offline"));
    }

    #[test]
    fn find_device_cancellation() {
        let token = CancelToken::new();
        token.cancel();
        let (adb, transport) = fake_adb(vec![output(0, "SER1\tdevice")]);
        let failure = find_device(&adb, &token).expect_err("pre-cancel");
        assert_eq!(failure.text(Language::Zh), cancelled().text(Language::Zh));
        assert!(transport.calls().is_empty());

        let (adb, transport) = fake_adb(vec![FakeReply::Cancelled]);
        let token = CancelToken::new();
        let failure = find_device(&adb, &token).expect_err("reply cancel");
        assert_eq!(failure.text(Language::Zh), cancelled().text(Language::Zh));
        assert_eq!(transport.calls().len(), 1);
    }

    #[test]
    fn find_device_pinned_hit_missing_and_wrong_state() {
        let text = "List of devices attached\nSER1\tdevice\nSER2\tdevice\n";
        let (adb, _) = fake_adb(vec![output(0, text)]);
        let token = CancelToken::new();
        let device = find_device_pinned(&adb, "SER2", &token).expect("pinned hit");
        assert_eq!(device.serial, "SER2");

        let (adb, _) = fake_adb(vec![output(0, text)]);
        let failure = find_device_pinned(&adb, "SER9", &token).expect_err("missing");
        assert_eq!(
            failure.text(Language::Zh),
            serial_not_found("SER9").text(Language::Zh)
        );
        assert!(failure.text(Language::Zh).contains("SER9"));

        let (adb, _) = fake_adb(vec![output(0, "SER1\toffline\n")]);
        let failure = find_device_pinned(&adb, "SER1", &token).expect_err("wrong state");
        assert_eq!(
            failure.text(Language::Zh),
            serial_wrong_state("SER1", "offline").text(Language::Zh)
        );
        assert!(failure.text(Language::Zh).contains("SER1"));
        assert!(failure.text(Language::Zh).contains("offline"));
    }

    #[test]
    fn find_device_pinned_rejects_empty_serial_before_adb() {
        let (adb, transport) = fake_adb(Vec::new());
        let token = CancelToken::new();
        let failure = find_device_pinned(&adb, "", &token).expect_err("empty serial");
        assert!(transport.calls().is_empty());
        assert!(failure.diagnostic().contains("invalid input"));
    }

    #[test]
    fn find_device_pinned_handles_adb_error_and_cancel() {
        let (adb, _) = fake_adb(vec![FakeReply::Io("spawn failed".into())]);
        let token = CancelToken::new();
        let failure = find_device_pinned(&adb, "SER1", &token).expect_err("io");
        assert_eq!(
            failure.text(Language::Zh),
            "没有可用的安卓设备（adb devices: 无）"
        );
        assert!(failure.diagnostic().contains("spawn failed"));

        let token = CancelToken::new();
        token.cancel();
        let (adb, transport) = fake_adb(Vec::new());
        let failure = find_device_pinned(&adb, "SER1", &token).expect_err("cancel");
        assert_eq!(failure.text(Language::Zh), cancelled().text(Language::Zh));
        assert!(transport.calls().is_empty());
    }

    #[test]
    fn devices_command_parses_and_keeps_raw() {
        let text = "List of devices attached\nSER1\tdevice model:Pixel\n";
        let (adb, transport) = fake_adb(vec![output(0, text)]);
        let token = CancelToken::new();
        let listing = adb.devices(&token).expect("devices");
        assert_eq!(listing.raw, text);
        assert_eq!(listing.devices.len(), 1);
        assert_eq!(listing.devices[0].label(), "Pixel  [device]  SER1");
        assert_eq!(transport.call_args(), vec![args(&["devices", "-l"])]);
        assert_eq!(transport.calls()[0].timeout, Duration::from_secs(25));
    }

    #[test]
    fn devices_nonzero_exit_is_adb_error() {
        let (adb, _) = fake_adb(vec![output(2, "adb: daemon failed\n")]);
        let token = CancelToken::new();
        let error = adb.devices(&token).expect_err("nonzero");
        match error {
            DxError::Adb { code, msg } => {
                assert_eq!(code, Some(2));
                assert_eq!(msg, "adb: daemon failed\n");
            }
            other => panic!("expected Adb error, got {other:?}"),
        }
    }

    #[test]
    fn devices_cancellation_does_not_run_commands() {
        let token = CancelToken::new();
        token.cancel();
        let (adb, transport) = fake_adb(vec![output(0, "SER1\tdevice")]);
        assert!(matches!(
            adb.devices(&token).expect_err("cancel"),
            DxError::Cancelled
        ));
        assert!(transport.calls().is_empty());

        let (adb, _) = fake_adb(vec![FakeReply::Cancelled]);
        let token = CancelToken::new();
        assert!(matches!(
            adb.devices(&token).expect_err("reply cancel"),
            DxError::Cancelled
        ));
    }

    #[test]
    fn parse_getprop_reads_all_eight_fields() {
        let text = "[ro.product.manufacturer]: [HUAWEI]\n[ro.product.model]: [MatePad Pro]\n[ro.product.brand]: [HUAWEI]\n[ro.build.version.release]: [12]\n[ro.build.version.sdk]: [31]\n[ro.build.version.harmonyos]: [4.0.0]\n[ro.build.version.emui]: [12.0.0]\n[hw_sc.build.platform.version]: [4.2.0]\n";
        let info = parse_getprop(text);
        assert_eq!(
            info,
            PhoneInfo {
                manufacturer: "HUAWEI".into(),
                model: "MatePad Pro".into(),
                brand: "HUAWEI".into(),
                android_release: "12".into(),
                sdk: "31".into(),
                harmonyos: "4.0.0".into(),
                emui: "12.0.0".into(),
                hw_sc: "4.2.0".into(),
            }
        );
    }

    #[test]
    fn parse_getprop_filters_noise_empty_and_duplicates() {
        let text = "  [ro.product.model] : [Pixel 8]  \r\n[unknown.key]: [x]\r\n[ro.product.brand]: []\r\nnot a prop\r\n[ro.build.version.sdk]: [34]\r\n[ro.product.model]: [Second]\r\n[ro.build.version.release]: [unterminated\r\n";
        let info = parse_getprop(text);
        assert_eq!(info.model, "Second");
        assert_eq!(info.brand, "");
        assert_eq!(info.sdk, "34");
        assert_eq!(info.android_release, "");
        assert_eq!(info.manufacturer, "");
    }

    #[test]
    fn parse_getprop_stops_value_at_first_closing_bracket() {
        let info = parse_getprop("[ro.product.model]: [A]B]\n");
        assert_eq!(info.model, "A");
        let info = parse_getprop("[ro.product.model]: [Value with spaces] trailing\n");
        assert_eq!(info.model, "Value with spaces");
    }

    #[test]
    fn is_huawei_checks_vendor_fields_but_not_model() {
        let mut info = PhoneInfo::default();
        assert!(!is_huawei(&info));
        info.manufacturer = "HUAWEI".into();
        assert!(is_huawei(&info));
        info.manufacturer.clear();
        info.brand = "HONOR".into();
        assert!(is_huawei(&info));
        info.brand.clear();
        info.harmonyos = "HarmonyOS 4.0".into();
        assert!(is_huawei(&info));
        info.harmonyos.clear();
        info.hw_sc = "4.2.0".into();
        assert!(!is_huawei(&info));
        info.hw_sc = "HarmonyOS".into();
        assert!(is_huawei(&info));
        let mut xiaomi = PhoneInfo {
            manufacturer: "Xiaomi".into(),
            model: "Huawei MatePad".into(),
            ..PhoneInfo::default()
        };
        assert!(!is_huawei(&xiaomi));
        xiaomi.brand = "honor".into();
        assert!(is_huawei(&xiaomi));
    }

    #[test]
    fn describe_phone_uses_legacy_format_and_priority() {
        let empty = PhoneInfo::default();
        assert_eq!(describe_phone(&empty, SERIAL), SERIAL);
        assert_eq!(describe_phone(&empty, ""), "");

        let huawei = PhoneInfo {
            manufacturer: "HUAWEI".into(),
            model: "MatePad Pro".into(),
            harmonyos: "4.0.0".into(),
            sdk: "12".into(),
            ..PhoneInfo::default()
        };
        assert_eq!(
            describe_phone(&huawei, SERIAL),
            "HUAWEI MatePad Pro · HarmonyOS 4.0.0 (API 12)"
        );

        let already_prefixed = PhoneInfo {
            harmonyos: "HarmonyOS 4.0".into(),
            ..huawei.clone()
        };
        assert_eq!(
            describe_phone(&already_prefixed, SERIAL),
            "HUAWEI MatePad Pro · HarmonyOS 4.0 (API 12)"
        );

        let hw_sc = PhoneInfo {
            harmonyos: String::new(),
            hw_sc: "4.2.0".into(),
            ..huawei.clone()
        };
        assert_eq!(
            describe_phone(&hw_sc, SERIAL),
            "HUAWEI MatePad Pro · HarmonyOS 4.2.0 (API 12)"
        );

        let emui = PhoneInfo {
            manufacturer: "HUAWEI".into(),
            model: "P30".into(),
            emui: "12.0.0".into(),
            ..PhoneInfo::default()
        };
        assert_eq!(describe_phone(&emui, SERIAL), "HUAWEI P30 · EMUI 12.0.0");

        let android = PhoneInfo {
            manufacturer: "Xiaomi".into(),
            model: "24091RPADC".into(),
            android_release: "16".into(),
            sdk: "36".into(),
            ..PhoneInfo::default()
        };
        assert_eq!(
            describe_phone(&android, SERIAL),
            "Xiaomi 24091RPADC · Android 16 (API 36)"
        );

        let unknown_release = PhoneInfo {
            manufacturer: "Xiaomi".into(),
            model: "24091RPADC".into(),
            ..PhoneInfo::default()
        };
        assert_eq!(
            describe_phone(&unknown_release, SERIAL),
            "Xiaomi 24091RPADC · Android ?"
        );

        let model_only = PhoneInfo {
            model: "Pixel 8".into(),
            ..PhoneInfo::default()
        };
        assert_eq!(describe_phone(&model_only, SERIAL), "Pixel 8 · Android ?");

        let brand_only = PhoneInfo {
            brand: "HUAWEI".into(),
            ..PhoneInfo::default()
        };
        assert_eq!(describe_phone(&brand_only, SERIAL), "SER123 · Android ?");
    }

    #[test]
    fn huawei_hints_delegate_to_frozen_messages() {
        let zh = huawei_hints(Language::Zh);
        let en = huawei_hints(Language::En);
        assert_eq!(zh, messages::huawei_hints(Language::Zh));
        assert_eq!(en, messages::huawei_hints(Language::En));
        assert_eq!(zh.len(), 5);
        assert!(zh[4].contains("https://github.com/Blank2007/DroidExtend/blob/main/docs/HUAWEI.md"));
        assert!(zh[2].contains("8710"));
        assert!(en[2].contains("8710"));
    }

    #[test]
    fn phone_info_runs_getprop_with_exact_command() {
        let text = "[ro.product.manufacturer]: [Xiaomi]\n[ro.product.model]: [24091RPADC]\n";
        let (adb, transport) = fake_adb(vec![output(0, text)]);
        let token = CancelToken::new();
        let info = adb.phone_info(SERIAL, &token);
        assert_eq!(info.manufacturer, "Xiaomi");
        assert_eq!(info.model, "24091RPADC");
        assert_eq!(
            transport.call_args(),
            vec![args(&["-s", SERIAL, "shell", "getprop"])]
        );
        assert_eq!(transport.calls()[0].timeout, Duration::from_secs(25));
    }

    #[test]
    fn phone_info_parses_nonzero_exit_and_defaults_on_errors() {
        let token = CancelToken::new();
        let (adb, _) = fake_adb(vec![output(1, "[ro.product.model]: [X]\n")]);
        assert_eq!(adb.phone_info(SERIAL, &token).model, "X");

        let (adb, transport) = fake_adb(vec![FakeReply::Io("spawn failed".into())]);
        assert_eq!(adb.phone_info(SERIAL, &token), PhoneInfo::default());
        assert_eq!(transport.calls().len(), 1);

        let (adb, transport) = fake_adb(Vec::new());
        assert_eq!(adb.phone_info("", &token), PhoneInfo::default());
        assert!(transport.calls().is_empty());

        let token = CancelToken::new();
        token.cancel();
        let (adb, transport) = fake_adb(vec![output(0, "[ro.product.model]: [X]\n")]);
        assert_eq!(adb.phone_info(SERIAL, &token), PhoneInfo::default());
        assert!(transport.calls().is_empty());

        let (adb, _) = fake_adb(vec![FakeReply::Cancelled]);
        let token = CancelToken::new();
        assert_eq!(adb.phone_info(SERIAL, &token), PhoneInfo::default());
    }
}
