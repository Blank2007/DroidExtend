//! Independent stage-2 contract verification tests (owned by the stage-2 verifier).
//!
//! Written from `D:/probe_test/stage2_contract.md` with the old Python host
//! (`host/adb.py`, `host/session.py`, `host/webui/core.py`, `host/apkver.py`) as
//! the behavioral oracle. Only the frozen public API is used.

#![allow(clippy::too_many_lines)]

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use dx_core::i18n::Language;
use dx_core::DxError;
use dx_device::adb::{Adb, AdbConfig};
use dx_device::apk::{
    decide_apk_action, install_apk, install_hint as apk_install_hint, parse_installed_version,
    prepare_apk, read_apk_version, try_read_apk_version, uninstall_app, ApkDecision, ApkOutcome,
    ApkPolicy, ApkVersion, PromptOutcome, UpdateOffer, UpdatePrompt,
};
use dx_device::devices::{
    describe_phone, find_device, find_device_pinned, is_huawei, parse_devices, parse_getprop,
    probe_device, select_device, PhoneInfo, ProbeOutcome, SelectFailure,
};
use dx_device::diagnose::{
    android_problem_devices, diagnose_with, parse_hdc_processes, parse_port_listeners,
    parse_problem_devices, port_listeners_script, port_status_line,
    usb_mode_hint as diag_usb_mode_hint, DiagnosticLevel, DiagnosticLine, DiagnosticReport,
    HDC_PROCESSES_SCRIPT, PROBLEM_DEVICES_SCRIPT,
};
use dx_device::messages::{
    adb_no_answer, apk_file_missing, apk_install_failed, apk_installing_missing,
    apk_installing_missing_version, apk_older, apk_prompt_failed, apk_reinstalling,
    apk_skip_unknown_version, apk_up_to_date, apk_update_declined, cancelled, hdc_conflict,
    huawei_hints, install_hint_message, install_result, no_device_on_cable, no_usable_device,
    phone_not_authorized, prepare_cancelled, reverse_attempt, reverse_failed,
    reverse_transport_failed, serial_not_found, serial_wrong_state, usb_mode_hint,
    wrong_device_state, CollectingSink, DeviceEvent, DeviceFailure, EventSink, InstallHintKind,
    LocalizedMessage,
};
use dx_device::powershell::{
    FakeScriptRunner, PowerShellRunner, ScriptRunner, DEFAULT_SCRIPT_TIMEOUT, PROBE_SCRIPT,
    PROBE_TIMEOUT,
};
use dx_device::prepare::{prepare_device, PrepareOptions};
use dx_device::process::ProcessTransport;
use dx_device::reverse::{
    ensure_reverse, remove_own_reverse, ReverseMapping, DEFAULT_REVERSE_MAPPINGS,
};
use dx_device::screen::{
    parse_physical_size, parse_screen_portrait_cur, parse_surface_orientation, screen_portrait_from,
};
use dx_device::transport::{
    AdbCommand, AdbOutput, AdbTransport, CancelToken, FakeReply, FakeTransport,
};
use dx_device::{DEFAULT_COMPONENT, DEFAULT_PACKAGE, HDC_PORT, HOST_PORT, INPUT_PORT};

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

static NEXT_TEMP: AtomicU32 = AtomicU32::new(0);

/// Self-cleaning temporary directory under the system temp dir.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("dx-stage2-{}-{}-{}", std::process::id(), tag, n));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&path, bytes).expect("write temp file");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn test_config() -> AdbConfig {
    AdbConfig {
        adb_path: Some(PathBuf::from("C:/dx-verify/adb.exe")),
        root: PathBuf::from("C:/dx-verify"),
        path_env: None,
        temp_dir: None,
        capture_dir: None,
        default_timeout: Duration::from_secs(20),
    }
}

fn test_adb_path() -> PathBuf {
    PathBuf::from("C:/dx-verify/adb.exe")
}

fn fake_adb(replies: Vec<FakeReply>) -> (Adb, FakeTransport) {
    let fake = FakeTransport::new(replies);
    let adb = Adb::with_transport(Arc::new(fake.clone()), test_adb_path(), test_config());
    (adb, fake)
}

fn out(code: Option<i32>, text: &str) -> FakeReply {
    FakeReply::Output {
        code,
        text: text.to_string(),
    }
}

fn ok(text: &str) -> FakeReply {
    out(Some(0), text)
}

fn args_of(fake: &FakeTransport) -> Vec<Vec<String>> {
    fake.call_args()
}

fn expect_args(args: &[String], expected: &[&str]) {
    let expected: Vec<String> = expected.iter().map(|s| (*s).to_string()).collect();
    assert_eq!(args, expected.as_slice());
}

fn expect_os_args(args: &[OsString], expected: &[&str]) {
    let actual: Vec<String> = args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    expect_args(&actual, expected);
}

fn hex(text: &str) -> Vec<u8> {
    let digits: String = text.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    assert!(digits.len() % 2 == 0, "odd hex length");
    (0..digits.len() / 2)
        .map(|i| u8::from_str_radix(&digits[2 * i..2 * i + 2], 16).expect("hex pair"))
        .collect()
}

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.hex"));
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    hex(&text)
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn push_u16(buf: &mut Vec<u8>, value: u16) {
    buf.extend_from_slice(&value.to_le_bytes());
}
fn push_u32(buf: &mut Vec<u8>, value: u32) {
    buf.extend_from_slice(&value.to_le_bytes());
}
fn push_u64(buf: &mut Vec<u8>, value: u64) {
    buf.extend_from_slice(&value.to_le_bytes());
}

#[derive(Clone)]
struct ZEntry {
    name: String,
    flags: u16,
    method: u16,
    crc: u32,
    comp_size: u32,
    uncomp_size: u32,
    payload: Vec<u8>,
    local_sig: u32,
    local_flags: Option<u16>,
    local_crc: Option<u32>,
    local_comp_size: Option<u32>,
    local_uncomp_size: Option<u32>,
    local_name: Option<String>,
}

fn zbase(name: &str) -> ZEntry {
    ZEntry {
        name: name.to_string(),
        flags: 0,
        method: 0,
        crc: 0,
        comp_size: 0,
        uncomp_size: 0,
        payload: Vec::new(),
        local_sig: 0x0403_4b50,
        local_flags: None,
        local_crc: None,
        local_comp_size: None,
        local_uncomp_size: None,
        local_name: None,
    }
}

fn zstored(name: &str, data: &[u8]) -> ZEntry {
    ZEntry {
        name: name.to_string(),
        flags: 0,
        method: 0,
        crc: crc32(data),
        comp_size: data.len() as u32,
        uncomp_size: data.len() as u32,
        payload: data.to_vec(),
        ..zbase(name)
    }
}

fn zdeflated(name: &str, payload: &[u8], uncompressed_len: u32, crc: u32) -> ZEntry {
    ZEntry {
        name: name.to_string(),
        flags: 0,
        method: 8,
        crc,
        comp_size: payload.len() as u32,
        uncomp_size: uncompressed_len,
        payload: payload.to_vec(),
        ..zbase(name)
    }
}

#[derive(Default)]
struct ZipOptions {
    comment: Vec<u8>,
    zip64_locator: bool,
    eocd_total_entries: Option<u16>,
}

fn build_zip(entries: &[ZEntry]) -> Vec<u8> {
    build_zip_opts(entries, &ZipOptions::default())
}

fn build_zip_opts(entries: &[ZEntry], opts: &ZipOptions) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for entry in entries {
        let offset = out.len() as u32;
        let name_bytes = entry.name.as_bytes();
        let local_name = entry.local_name.as_deref().unwrap_or(&entry.name);
        let local_name_bytes = local_name.as_bytes();
        let data_descriptor = entry.flags & 0x0008 != 0;
        push_u32(&mut out, entry.local_sig);
        push_u16(&mut out, 20);
        push_u16(&mut out, entry.local_flags.unwrap_or(entry.flags));
        push_u16(&mut out, entry.method);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        let lcrc = entry
            .local_crc
            .unwrap_or(if data_descriptor { 0 } else { entry.crc });
        let lcomp =
            entry
                .local_comp_size
                .unwrap_or(if data_descriptor { 0 } else { entry.comp_size });
        let luncomp = entry.local_uncomp_size.unwrap_or(if data_descriptor {
            0
        } else {
            entry.uncomp_size
        });
        push_u32(&mut out, lcrc);
        push_u32(&mut out, lcomp);
        push_u32(&mut out, luncomp);
        push_u16(&mut out, local_name_bytes.len() as u16);
        push_u16(&mut out, 0);
        out.extend_from_slice(local_name_bytes);
        out.extend_from_slice(&entry.payload);

        push_u32(&mut central, 0x0201_4b50);
        push_u16(&mut central, 20);
        push_u16(&mut central, 20);
        push_u16(&mut central, entry.flags);
        push_u16(&mut central, entry.method);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, entry.crc);
        push_u32(&mut central, entry.comp_size);
        push_u32(&mut central, entry.uncomp_size);
        push_u16(&mut central, name_bytes.len() as u16);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, 0);
        push_u32(&mut central, offset);
        central.extend_from_slice(name_bytes);
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    if opts.zip64_locator {
        push_u32(&mut out, 0x0706_4b50);
        push_u32(&mut out, 0);
        push_u64(&mut out, 0);
        push_u32(&mut out, 1);
    }
    push_u32(&mut out, 0x0605_4b50);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    let count = opts.eocd_total_entries.unwrap_or(entries.len() as u16);
    push_u16(&mut out, count);
    push_u16(&mut out, count);
    push_u32(&mut out, cd_size);
    push_u32(&mut out, cd_offset);
    push_u16(&mut out, opts.comment.len() as u16);
    out.extend_from_slice(&opts.comment);
    out
}

/// Build a raw DEFLATE stream made only of stored blocks (no compression).
fn stored_deflate(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if data.is_empty() {
        out.push(0x01);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0xFFFF);
        return out;
    }
    let mut chunks = data.chunks(65_535).peekable();
    while let Some(chunk) = chunks.next() {
        out.push(if chunks.peek().is_none() { 0x01 } else { 0x00 });
        let len = chunk.len() as u16;
        push_u16(&mut out, len);
        push_u16(&mut out, !len);
        out.extend_from_slice(chunk);
    }
    out
}

fn manifest_zip(manifest: &[u8]) -> Vec<u8> {
    build_zip(&[zstored("AndroidManifest.xml", manifest)])
}

struct FakePrompt {
    outcome: PromptOutcome,
    offers: Vec<UpdateOffer>,
}

impl FakePrompt {
    fn new(outcome: PromptOutcome) -> Self {
        Self {
            outcome,
            offers: Vec::new(),
        }
    }
}

impl UpdatePrompt for FakePrompt {
    fn confirm(&mut self, offer: &UpdateOffer) -> PromptOutcome {
        self.offers.push(offer.clone());
        self.outcome
    }
}

fn assert_msg(msg: &LocalizedMessage, zh: &str, en: &str) {
    assert_eq!(msg.zh, zh, "zh text");
    assert_eq!(msg.en, en, "en text");
    assert_eq!(msg.text(Language::Zh), zh);
    assert_eq!(msg.text(Language::En), en);
    assert_eq!(msg.text(Language::Auto), zh);
}

// ---------------------------------------------------------------------------
// B. Frozen messages and device events (old host/adb.py, host/session.py)
// ---------------------------------------------------------------------------

#[test]
fn frozen_failure_messages_match_old_python() {
    assert_msg(
        &adb_no_answer("no such file"),
        "adb 没有应答：no such file",
        "adb did not answer: no such file",
    );
    assert_msg(
        &no_device_on_cable(),
        "数据线上没有设备（也可能 USB 调试没打开）",
        "there is no device on the cable (or USB debugging is off)",
    );
    assert_msg(
        &phone_not_authorized(),
        "手机还没授权这台电脑，在手机上点「允许」",
        "the phone has not authorised this PC yet -- tap Allow on the phone",
    );
    assert_msg(
        &wrong_device_state("ABC:unauthorized"),
        "设备状态不对：ABC:unauthorized",
        "the device is in the wrong state: ABC:unauthorized",
    );
    assert_msg(
        &no_usable_device("ABC=unauthorized"),
        "没有可用的安卓设备（adb devices: ABC=unauthorized）",
        "No usable Android device (adb devices: ABC=unauthorized)",
    );
    assert_msg(
        &no_usable_device(""),
        "没有可用的安卓设备（adb devices: 无）",
        "No usable Android device (adb devices: 无)",
    );
    assert_msg(
        &serial_not_found("R58M"),
        "找不到序列号为 R58M 的设备（检查数据线和 USB 调试）",
        "No device with serial R58M was found (check the cable and USB debugging)",
    );
    assert_msg(
        &serial_wrong_state("R58M", "offline"),
        "设备 R58M 状态不对：offline",
        "The device R58M is in the wrong state: offline",
    );
    assert_msg(&cancelled(), "操作已取消", "Operation cancelled");
    assert_msg(&prepare_cancelled(), "准备已取消", "Preparation cancelled");
    assert_msg(
        &apk_install_failed("boom"),
        "APK 安装失败：boom",
        "APK install failed: boom",
    );
    assert_msg(
        &reverse_transport_failed("pipe closed"),
        "adb 转发失败：pipe closed",
        "adb reverse failed: pipe closed",
    );
}

#[test]
fn frozen_apk_and_reverse_messages_match_old_python() {
    assert_msg(
        &reverse_attempt(27183, 27183, Some(0)),
        "adb reverse tcp:27183 -> tcp:27183  (rc=0)",
        "adb reverse tcp:27183 -> tcp:27183  (rc=0)",
    );
    assert_msg(
        &reverse_attempt(27184, 27184, None),
        "adb reverse tcp:27184 -> tcp:27184  (rc=None)",
        "adb reverse tcp:27184 -> tcp:27184  (rc=None)",
    );
    assert_msg(
        &reverse_failed("  cannot bind\n", false),
        "  reverse 失败: cannot bind",
        "  reverse 失败: cannot bind",
    );
    assert_msg(
        &reverse_failed("port busy", true),
        "  触摸通道 reverse 失败: port busy",
        "  触摸通道 reverse 失败: port busy",
    );
    assert_msg(
        &apk_file_missing(),
        "找不到随程序附带的 APK（DroidExtend.apk），这次不改手机端",
        "No DroidExtend.apk next to the program; leaving the phone alone",
    );
    assert_msg(
        &apk_installing_missing("DroidExtend.apk", "3.0.0"),
        "手机上没有 App，正在安装 DroidExtend.apk（3.0.0）…",
        "The app is not on the phone; installing DroidExtend.apk (3.0.0)...",
    );
    assert_msg(
        &apk_installing_missing_version("3.0.0"),
        "手机上没有 App，正在安装 3.0.0…",
        "The app is not on the phone; installing 3.0.0...",
    );
    assert_msg(
        &apk_reinstalling("3.0.0"),
        "按设置重新安装 APK（3.0.0）…",
        "Reinstalling the APK as configured (3.0.0)...",
    );
    assert_msg(
        &apk_skip_unknown_version(),
        "APK 已安装：跳过安装（查不到手机上的版本号，勾“每次重新安装 APK”可强制重装）",
        "APK installed: skipping (could not read the phone's version; tick Reinstall to force it)",
    );
    assert_msg(
        &apk_up_to_date("3.0.0", 67, "3.0.0"),
        "APK 已是最新（手机 3.0.0 / versionCode 67，这里 3.0.0）",
        "APK up to date (phone 3.0.0 / versionCode 67, here 3.0.0)",
    );
    assert_msg(
        &apk_older("1.5.1", 9, "3.0.0", 67),
        "手机上的 App 是旧的：手机 1.5.1（versionCode 9），这里是 3.0.0（67）",
        "The phone's app is older: 1.5.1 (versionCode 9) on the phone, 3.0.0 (67) here",
    );
    assert_msg(
        &apk_prompt_failed("dialog died"),
        "  询问安装时出错: dialog died",
        "  Asking about the update failed: dialog died",
    );
    assert_msg(
        &apk_update_declined(),
        "  这次不更新（新旧的界面与协议可能对不上，出问题先更新手机端）",
        "  Not updating this time (old and new can disagree; update the phone app first if anything looks odd)",
    );
    assert_msg(
        &install_result(true, "Success"),
        "  安装成功: Success",
        "  Install ok: Success",
    );
    assert_msg(
        &install_result(false, "Failure [INSTALL_FAILED_ALREADY_EXISTS]"),
        "  安装失败: Failure [INSTALL_FAILED_ALREADY_EXISTS]",
        "  Install failed: Failure [INSTALL_FAILED_ALREADY_EXISTS]",
    );
}

#[test]
fn messages_resolve_auto_to_chinese_and_plain_is_neutral() {
    let msg = LocalizedMessage::new("中", "EN");
    assert_eq!(msg.text(Language::Auto), "中");
    assert_eq!(msg.text(Language::Zh), "中");
    assert_eq!(msg.text(Language::En), "EN");
    let plain = LocalizedMessage::plain("x");
    assert_eq!(plain.zh, "x");
    assert_eq!(plain.en, "x");
    assert!(LocalizedMessage::plain("").is_empty());
    assert!(!plain.is_empty());
    let plain = LocalizedMessage::plain("x");
    assert_eq!(plain.text(Language::Auto), "x");
}

#[test]
fn failure_keeps_user_prose_separate_from_diagnostics() {
    let failure = DeviceFailure::new(no_device_on_cable());
    assert_eq!(
        failure.text(Language::Zh),
        "数据线上没有设备（也可能 USB 调试没打开）"
    );
    let diagnostic = failure.diagnostic();
    assert!(
        diagnostic.contains("device operation failed"),
        "{diagnostic}"
    );
    assert!(
        !diagnostic.contains("数据线上没有设备"),
        "diagnostic must not contain user prose: {diagnostic}"
    );

    let failure = DeviceFailure::with_detail(no_device_on_cable(), "raw details");
    let diagnostic = failure.diagnostic();
    assert!(diagnostic.contains("raw details"), "{diagnostic}");

    let failure = DeviceFailure::with_source(apk_install_failed("x"), DxError::other("inner"));
    let diagnostic = failure.diagnostic();
    assert!(diagnostic.contains("inner"), "{diagnostic}");
    assert!(!diagnostic.contains("APK 安装失败"), "{diagnostic}");
    let display = format!("{failure}");
    assert!(display.contains("device operation failed"), "{display}");
    assert!(display.contains("inner"), "{display}");
    let as_err: DxError = failure.into();
    assert!(as_err.to_string().contains("inner"), "{as_err}");
}

#[test]
fn install_hint_priority_and_case_insensitivity() {
    let kinds = InstallHintKind::ORDERED;
    assert_eq!(kinds[0], InstallHintKind::VerificationFailure);
    assert_eq!(kinds[1], InstallHintKind::UserRestricted);
    assert_eq!(kinds[2], InstallHintKind::InsufficientStorage);
    assert_eq!(
        InstallHintKind::from_output("failure [install_failed_verification_failure]"),
        Some(InstallHintKind::VerificationFailure)
    );
    assert_eq!(
        InstallHintKind::from_output("INSTALL_FAILED_USER_RESTRICTED"),
        Some(InstallHintKind::UserRestricted)
    );
    assert_eq!(
        InstallHintKind::from_output("INSTALL_FAILED_INSUFFICIENT_STORAGE"),
        Some(InstallHintKind::InsufficientStorage)
    );
    assert_eq!(
        InstallHintKind::from_output("Failure [INSTALL_FAILED_ALREADY_EXISTS]"),
        None
    );
    // Priority follows old host/adb.py order, not the order in the text.
    let both = "INSTALL_FAILED_INSUFFICIENT_STORAGE ... INSTALL_FAILED_VERIFICATION_FAILURE";
    assert_eq!(
        InstallHintKind::from_output(both),
        Some(InstallHintKind::VerificationFailure)
    );
    let zhtext = "华为/鸿蒙的「纯净模式」拦下了安装：到 设置 → 系统和更新 → 纯净模式 里关掉（或允许本次安装），再试一次。";
    let entext = "Huawei/HarmonyOS 'Pure mode' blocked the install.  Turn it off under Settings -> System and updates -> Pure mode (or allow this one install) and try again.";
    let msg = install_hint_message(InstallHintKind::VerificationFailure, Language::Zh).unwrap();
    assert_msg(&msg, zhtext, entext);
    let msg = install_hint_message(InstallHintKind::UserRestricted, Language::En).unwrap();
    assert_msg(
        &msg,
        "手机上的安装限制（纯净模式 / 家长控制 / 应用锁）拦下了安装，先解除限制再试。",
        "An install restriction on the phone (Pure mode, parental controls, app lock) blocked it -- lift the restriction and try again.",
    );
    let msg = install_hint_message(InstallHintKind::InsufficientStorage, Language::Zh).unwrap();
    assert_msg(
        &msg,
        "手机存储空间不够，清出几百 MB 再试。",
        "The phone is out of storage -- free a few hundred MB and try again.",
    );
    let hint = apk_install_hint(
        "Failure [install_failed_verification_failure]",
        Language::En,
    )
    .unwrap();
    assert_eq!(hint.en, entext);
    assert!(apk_install_hint("Success", Language::En).is_none());
}

#[test]
fn huawei_hints_are_identical_in_messages_and_devices() {
    let zh = [
        "华为设备请先确认三件事：",
        "  1. 开发者选项里打开「仅充电时允许 ADB 调试」；插线后通知栏把 USB 用途改成「传输文件」，停在「仅充电」时 adb 看不到手机。",
        "  2. 关掉 hdc：DevEco Studio、华为电脑管家、HiSuite 都会启动 hdc，它和 adb 共用 8710 端口，会把设备抢走。",
        "  3. 手机端 App 装不上时，检查「设置 → 系统和更新 → 纯净模式」，它会拦截应用市场以外来源的安装包。",
        "  详细排查：https://github.com/Blank2007/DroidExtend/blob/main/docs/HUAWEI.md",
    ];
    let en = [
        "Huawei devices: three things to check first:",
        "  1. In Developer options turn on 'Allow ADB debugging in charge only mode'; then set USB preferences to 'File transfer', because adb cannot see a phone that stayed in charge-only mode.",
        "  2. Get hdc out of the way: DevEco Studio, Huawei PC Manager and HiSuite all start hdc, which shares port 8710 with adb and takes the device away.",
        "  3. If the phone-side app will not install, check Settings -> System and updates -> Pure mode: it blocks APKs from outside AppGallery.",
        "  Full checklist: https://github.com/Blank2007/DroidExtend/blob/main/docs/HUAWEI.md",
    ];
    assert_eq!(huawei_hints(Language::Zh), zh);
    assert_eq!(huawei_hints(Language::En), en);
    assert_eq!(huawei_hints(Language::Auto), zh);
    assert_eq!(dx_device::devices::huawei_hints(Language::Zh), zh);
    assert_eq!(dx_device::devices::huawei_hints(Language::En), en);
}

#[test]
fn usb_mode_hint_matches_old_adb_py() {
    assert!(usb_mode_hint(1, &[]).is_empty());
    assert!(usb_mode_hint(2, &[("Error".into(), "USB".into(), "x".into())]).is_empty());

    let none = usb_mode_hint(0, &[]);
    assert_msg(
        &none,
        "没有检测到手机。最常见的原因是手机插上后停在「仅充电」模式：下拉通知栏，把「USB 用途」改成「传输文件 / MTP」，adb 才能看到它。",
        r#"No phone detected.  The usual reason is that the phone is still in "Charge only" mode: pull down the notification shade and change "USB preferences" to "File transfer / MTP" so adb can see it."#,
    );

    let problems = vec![
        (
            "Error".to_string(),
            "USB".to_string(),
            "Android Composite".to_string(),
        ),
        (
            "Unknown".to_string(),
            "Other".to_string(),
            "USB 设备".to_string(),
        ),
        (
            "Error".to_string(),
            "USB".to_string(),
            "ADB Interface".to_string(),
        ),
        ("Error".to_string(), "USB".to_string(), "Fourth".to_string()),
    ];
    let hint = usb_mode_hint(0, &problems);
    assert_msg(
        &hint,
        "设备管理器里有 4 个无法识别的设备，看着像这台手机：Android Composite、USB 设备、ADB Interface。多半是缺 USB 驱动。",
        "Device Manager lists 4 unrecognised devices that look like this phone: Android Composite、USB 设备、ADB Interface.  Most likely the USB driver is missing.",
    );
}

#[test]
fn hdc_conflict_matches_old_adb_py() {
    assert!(hdc_conflict(&[], "").is_empty());
    let with_procs = hdc_conflict(&["hdc (1)".into(), "hdb (2)".into()], "hdc (1)");
    let who = "hdc (1)、hdb (2)";
    assert_msg(
        &with_procs,
        &format!("检测到华为的 hdc（{who}），并且端口 8710 被占：hdc 会把设备从 adb 手里抢走，插着线也看不到手机。先退出 DevEco Studio / 华为电脑管家 / HiSuite，结束 hdc 进程，再重新插拔数据线。"),
        &format!("Huawei's hdc bridge is running ({who}) and port 8710 is taken: hdc takes the device away from adb, so a plugged-in phone stays invisible.  Quit DevEco Studio / Huawei PC Manager / HiSuite, end the hdc process, then unplug and replug the cable."),
    );
    let holder = hdc_conflict(&[], "hdc.exe (33)");
    assert!(holder.zh.contains("hdc.exe (33)"), "{}", holder.zh);
    assert!(holder.en.contains("hdc.exe (33)"), "{}", holder.en);
}

#[test]
fn device_event_render_matches_frozen_wording() {
    let cases: Vec<(DeviceEvent, &str, &str)> = vec![
        (
            DeviceEvent::ReverseAttempt { remote: 27183, local: 27183, rc: Some(0), touch: false },
            "adb reverse tcp:27183 -> tcp:27183  (rc=0)",
            "adb reverse tcp:27183 -> tcp:27183  (rc=0)",
        ),
        (
            DeviceEvent::ReverseAttempt { remote: 27184, local: 27184, rc: None, touch: true },
            "adb reverse tcp:27184 -> tcp:27184  (rc=None)",
            "adb reverse tcp:27184 -> tcp:27184  (rc=None)",
        ),
        (
            DeviceEvent::ReverseFailed { remote: 27183, output: " oops \n".into(), touch: false },
            "  reverse 失败: oops",
            "  reverse 失败: oops",
        ),
        (
            DeviceEvent::ReverseFailed { remote: 27184, output: "oops".into(), touch: true },
            "  触摸通道 reverse 失败: oops",
            "  触摸通道 reverse 失败: oops",
        ),
        (
            DeviceEvent::ApkFileMissing,
            "找不到随程序附带的 APK（DroidExtend.apk），这次不改手机端",
            "No DroidExtend.apk next to the program; leaving the phone alone",
        ),
        (
            DeviceEvent::ApkReinstalling { version: "3.0.0".into() },
            "按设置重新安装 APK（3.0.0）…",
            "Reinstalling the APK as configured (3.0.0)...",
        ),
        (
            DeviceEvent::ApkSkipUnknownVersion,
            "APK 已安装：跳过安装（查不到手机上的版本号，勾“每次重新安装 APK”可强制重装）",
            "APK installed: skipping (could not read the phone's version; tick Reinstall to force it)",
        ),
        (
            DeviceEvent::ApkUpToDate { installed_code: 67, installed_name: None, local_name: Some("3.0.0".into()) },
            "APK 已是最新（手机 ? / versionCode 67，这里 3.0.0）",
            "APK up to date (phone ? / versionCode 67, here 3.0.0)",
        ),
        (
            DeviceEvent::ApkOlder { installed_code: 9, installed_name: Some("1.5.1".into()), local_code: 67, local_name: None },
            "手机上的 App 是旧的：手机 1.5.1（versionCode 9），这里是 ?（67）",
            "The phone's app is older: 1.5.1 (versionCode 9) on the phone, ? (67) here",
        ),
        (
            DeviceEvent::ApkPromptFailed { detail: "gone".into() },
            "  询问安装时出错: gone",
            "  Asking about the update failed: gone",
        ),
        (
            DeviceEvent::ApkUpdateDeclined,
            "  这次不更新（新旧的界面与协议可能对不上，出问题先更新手机端）",
            "  Not updating this time (old and new can disagree; update the phone app first if anything looks odd)",
        ),
        (
            DeviceEvent::InstallResult { ok: true, last_line: "Success".into() },
            "  安装成功: Success",
            "  Install ok: Success",
        ),
        (
            DeviceEvent::InstallResult { ok: false, last_line: "Failure".into() },
            "  安装失败: Failure",
            "  Install failed: Failure",
        ),
        (
            DeviceEvent::AppForceStop { code: Some(0) },
            "已停止手机端 App (rc=0)",
            "已停止手机端 App (rc=0)",
        ),
        (
            DeviceEvent::AppLaunched { code: Some(0), output: "Starting: Intent".into() },
            "已启动手机端 App (rc=0)",
            "已启动手机端 App (rc=0)",
        ),
        (
            DeviceEvent::AppLaunched { code: None, output: String::new() },
            "已启动手机端 App (rc=None)",
            "已启动手机端 App (rc=None)",
        ),
        (
            DeviceEvent::Info("任意".into()),
            "任意",
            "任意",
        ),
    ];
    for (event, zh, en) in cases {
        let rendered = event.render(Language::Zh);
        assert_eq!(rendered.zh, zh, "zh for {event:?}");
        assert_eq!(rendered.text(Language::Auto), zh, "auto for {event:?}");
        assert_eq!(rendered.text(Language::Zh), zh, "text zh for {event:?}");
        let rendered_en = event.render(Language::En);
        assert_eq!(rendered_en.text(Language::En), en, "en for {event:?}");
        assert_eq!(rendered_en.text(Language::Zh), zh, "zh for {event:?}");
    }
    // ApkInstalling renders the reinstall / install wording.
    let reinstall = DeviceEvent::ApkInstalling {
        version: "3.0.0".into(),
        reinstall: true,
    };
    let msg = reinstall.render(Language::Zh);
    assert_eq!(msg.zh, apk_reinstalling("3.0.0").zh);
    let install = DeviceEvent::ApkInstalling {
        version: "3.0.0".into(),
        reinstall: false,
    };
    let msg = install.render(Language::En);
    assert_eq!(msg.en, apk_installing_missing_version("3.0.0").en);
    // InstallHint carries its own frozen message.
    let hint = DeviceEvent::InstallHint {
        message: install_hint_message(InstallHintKind::InsufficientStorage, Language::Zh).unwrap(),
    };
    assert_eq!(
        hint.render(Language::Zh).zh,
        "手机存储空间不够，清出几百 MB 再试。"
    );
}

#[test]
fn collecting_sink_preserves_order_and_can_take() {
    let sink = CollectingSink::new();
    sink.event(&DeviceEvent::Info("a".into()));
    sink.event(&DeviceEvent::AppLaunched {
        code: Some(0),
        output: String::new(),
    });
    assert_eq!(sink.events().len(), 2);
    assert!(matches!(sink.events()[0], DeviceEvent::Info(ref s) if s == "a"));
    let taken = sink.take();
    assert_eq!(taken.len(), 2);
    assert!(sink.events().is_empty());
    sink.event(&DeviceEvent::ApkFileMissing);
    sink.clear();
    assert!(sink.events().is_empty());
    let _noop = dx_device::messages::NoopSink;
    _noop.event(&DeviceEvent::ApkFileMissing);
}

// ---------------------------------------------------------------------------
// C. Device listing, probe, select, find, getprop, describe
// ---------------------------------------------------------------------------

#[test]
fn parse_devices_filters_banners_and_parses_fields() {
    let text = concat!(
        "* daemon not running; starting now at tcp:5037\r\n",
        "* daemon started successfully\r\n",
        "adb server version (41) doesn't match this client (39); killing...\r\n",
        "List of devices attached\r\n",
        "\r\n",
        "R58M123  device usb:1-1 product:foo model:SM_G9910 device:bar transport_id:4\r\n",
        "emulator-5554\toffline\r\n",
        "  192.168.1.5:5555   unauthorized  model:Weird  model:Second \r\n",
        "XYZ  weird-state key:value key:override\n",
        "NOSPACE\n",
        "adb: device 'a' not found\n",
    );
    let listing = parse_devices(text);
    assert_eq!(listing.raw, text);
    assert_eq!(listing.devices.len(), 4);

    let first = &listing.devices[0];
    assert_eq!(first.serial, "R58M123");
    assert_eq!(first.state, "device");
    assert_eq!(
        first.raw,
        "R58M123  device usb:1-1 product:foo model:SM_G9910 device:bar transport_id:4"
    );
    assert_eq!(first.fields.get("usb").map(String::as_str), Some("1-1"));
    assert_eq!(first.fields.get("product").map(String::as_str), Some("foo"));
    assert_eq!(
        first.fields.get("model").map(String::as_str),
        Some("SM_G9910")
    );
    assert_eq!(first.label(), "SM_G9910  [device]  R58M123");

    let second = &listing.devices[1];
    assert_eq!(second.serial, "emulator-5554");
    assert_eq!(second.state, "offline");
    assert_eq!(second.label(), "emulator-5554  [offline]  emulator-5554");

    let third = &listing.devices[2];
    assert_eq!(third.serial, "192.168.1.5:5555");
    assert_eq!(third.state, "unauthorized");
    assert_eq!(
        third.fields.get("model").map(String::as_str),
        Some("Second")
    );
    assert_eq!(third.label(), "Second  [unauthorized]  192.168.1.5:5555");
    assert_eq!(
        third.raw,
        "  192.168.1.5:5555   unauthorized  model:Weird  model:Second "
    );

    let fourth = &listing.devices[3];
    assert_eq!(fourth.serial, "XYZ");
    assert_eq!(fourth.state, "?");
    assert_eq!(
        fourth.fields.get("key").map(String::as_str),
        Some("override")
    );
    assert_eq!(fourth.label(), "XYZ  [?]  XYZ");

    let ready: Vec<&str> = listing.ready().map(|d| d.serial.as_str()).collect();
    assert_eq!(ready, vec!["R58M123"]);
}

#[test]
fn parse_devices_accepts_all_known_states_and_bare_cr() {
    let states = [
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
    assert_eq!(states.len(), 13);
    let text = states
        .iter()
        .enumerate()
        .map(|(i, state)| format!("S{i} {state}"))
        .collect::<Vec<_>>()
        .join("\r");
    let listing = parse_devices(&text);
    assert_eq!(listing.devices.len(), states.len());
    for (i, state) in states.iter().enumerate() {
        assert_eq!(listing.devices[i].state, *state);
        assert_eq!(listing.devices[i].serial, format!("S{i}"));
    }
    assert!(parse_devices("List of devices attached\n\n")
        .devices
        .is_empty());
    assert!(parse_devices("").devices.is_empty());
}

#[test]
fn parse_devices_does_not_treat_colonless_tokens_as_fields() {
    let listing = parse_devices("S1 device model:phone no-colon foo:bar:baz\n");
    let device = &listing.devices[0];
    assert_eq!(device.fields.len(), 2);
    assert_eq!(
        device.fields.get("model").map(String::as_str),
        Some("phone")
    );
    assert_eq!(
        device.fields.get("foo").map(String::as_str),
        Some("bar:baz")
    );
}

#[test]
fn probe_device_classifies_outcomes_like_old_session_py() {
    let cancel = CancelToken::new();

    // Ready wins even when an earlier row is unauthorized.
    let (adb, _fake) = fake_adb(vec![ok(concat!(
        "List of devices attached\n",
        "A unauthorized\n",
        "B device model:Pixel\n",
        "C device model:Second\n",
    ))]);
    let result = probe_device(&adb, &cancel);
    assert!(result.user_message(Language::Zh).is_none());
    let device = result.device().expect("ready device");
    assert_eq!(device.serial, "B");
    assert_eq!(device.label(), "Pixel  [device]  B");
    assert!(result.raw_output.starts_with("List of devices attached"));
    match &result.outcome {
        ProbeOutcome::Ready { device, devices } => {
            assert_eq!(device.serial, "B");
            assert_eq!(devices.len(), 3);
        }
        other => panic!("unexpected: {other:?}"),
    }

    // No rows at all.
    let (adb, _fake) = fake_adb(vec![ok("List of devices attached\n\n")]);
    let result = probe_device(&adb, &cancel);
    assert!(matches!(result.outcome, ProbeOutcome::NoDevice { .. }));
    let msg = result.user_message(Language::Zh).unwrap();
    assert_eq!(msg.zh, "数据线上没有设备（也可能 USB 调试没打开）");
    assert_eq!(result.raw_output, "List of devices attached\n\n");

    // Unauthorized takes priority over other wrong states.
    let (adb, _fake) = fake_adb(vec![ok(concat!(
        "List of devices attached\n",
        "A offline\n",
        "B unauthorized\n",
    ))]);
    let result = probe_device(&adb, &cancel);
    assert!(matches!(result.outcome, ProbeOutcome::Unauthorized { .. }));
    assert_eq!(
        result.user_message(Language::Zh).unwrap().zh,
        "手机还没授权这台电脑，在手机上点「允许」"
    );

    // Wrong state renders the joined "serial=state" list.
    let (adb, _fake) = fake_adb(vec![ok(concat!(
        "List of devices attached\n",
        "A offline\n",
        "B recovery\n",
    ))]);
    let result = probe_device(&adb, &cancel);
    assert!(matches!(result.outcome, ProbeOutcome::WrongState { .. }));
    assert_eq!(
        result.user_message(Language::Zh).unwrap().zh,
        "设备状态不对：A=offline, B=recovery"
    );
    assert_eq!(
        result.user_message(Language::En).unwrap().en,
        "the device is in the wrong state: A=offline, B=recovery"
    );
}

#[test]
fn probe_device_handles_adb_failure_and_cancel() {
    let cancel = CancelToken::new();
    let (adb, _fake) = fake_adb(vec![out(Some(1), "adb server died")]);
    let result = probe_device(&adb, &cancel);
    match &result.outcome {
        ProbeOutcome::AdbFailed { detail } => {
            assert!(detail.contains("adb server died"), "{detail}");
        }
        other => panic!("unexpected: {other:?}"),
    }
    assert_eq!(result.raw_output, "");
    let msg = result.user_message(Language::Zh).unwrap();
    assert!(msg.zh.starts_with("adb 没有应答："), "{}", msg.zh);

    // Pre-cancelled token never invokes the transport.
    let (adb, fake) = fake_adb(vec![]);
    let cancel = CancelToken::new();
    cancel.cancel();
    let result = probe_device(&adb, &cancel);
    assert_eq!(result.outcome, ProbeOutcome::Cancelled);
    assert!(fake.calls().is_empty());
    assert_eq!(result.user_message(Language::Zh).unwrap().zh, "操作已取消");

    // Fake transport cancellation becomes Cancelled, not AdbFailed.
    let (adb, _fake) = fake_adb(vec![FakeReply::Cancelled]);
    let cancel = CancelToken::new();
    let result = probe_device(&adb, &cancel);
    assert_eq!(result.outcome, ProbeOutcome::Cancelled);
}

#[test]
fn select_device_follows_legacy_and_pinned_rules() {
    let listing = parse_devices(concat!(
        "A offline\n",
        "B device model:First\n",
        "C device model:Second\n",
    ));
    let unpinned = select_device(&listing, None).expect("first ready");
    assert_eq!(unpinned.serial, "B");
    let empty = select_device(&listing, Some("")).expect("empty pins nothing");
    assert_eq!(empty.serial, "B");
    let pinned = select_device(&listing, Some("C")).expect("exact serial");
    assert_eq!(pinned.serial, "C");
    match select_device(&listing, Some("A")) {
        Err(SelectFailure::PinnedWrongState { device, devices }) => {
            assert_eq!(device.serial, "A");
            assert_eq!(device.state, "offline");
            assert_eq!(devices.len(), 3);
        }
        other => panic!("expected PinnedWrongState, got {other:?}"),
    }
    match select_device(&listing, Some("NOPE")) {
        Err(SelectFailure::PinnedMissing { serial, devices }) => {
            assert_eq!(serial, "NOPE");
            assert_eq!(devices.len(), 3);
        }
        other => panic!("expected PinnedMissing, got {other:?}"),
    }
    let none_ready = parse_devices("A offline\nB unauthorized\n");
    match select_device(&none_ready, None) {
        Err(SelectFailure::Listed(listing)) => assert_eq!(listing.devices.len(), 2),
        other => panic!("expected Listed, got {other:?}"),
    }
    // A pinned ready serial matches even if another device comes first.
    let listing = parse_devices("A device\nB device\n");
    let pinned = select_device(&listing, Some("B")).unwrap();
    assert_eq!(pinned.serial, "B");
    // Case sensitivity of the serial.
    assert!(select_device(&listing, Some("b")).is_err());
}

#[test]
fn find_device_and_pinned_failures_match_old_session_py() {
    let cancel = CancelToken::new();
    let (adb, _fake) = fake_adb(vec![ok("A offline\nB unauthorized\n")]);
    let err = find_device(&adb, &cancel).unwrap_err();
    assert_eq!(
        err.text(Language::Zh),
        "没有可用的安卓设备（adb devices: A=offline, B=unauthorized）"
    );
    assert_eq!(
        err.text(Language::En),
        "No usable Android device (adb devices: A=offline, B=unauthorized)"
    );

    let (adb, _fake) = fake_adb(vec![ok("A offline\n")]);
    let err = find_device_pinned(&adb, "B", &cancel).unwrap_err();
    assert_eq!(
        err.text(Language::Zh),
        "找不到序列号为 B 的设备（检查数据线和 USB 调试）"
    );
    let (adb, _fake) = fake_adb(vec![ok("A offline\n")]);
    let err = find_device_pinned(&adb, "A", &cancel).unwrap_err();
    assert_eq!(err.text(Language::Zh), "设备 A 状态不对：offline");

    // Pinned serial that is ready is returned even if it is not the first row.
    let (adb, _fake) = fake_adb(vec![ok("A device\nB device\n")]);
    let device = find_device_pinned(&adb, "B", &cancel).unwrap();
    assert_eq!(device.serial, "B");

    // Empty serial is rejected before adb runs.
    let (adb, fake) = fake_adb(vec![ok("A device\n")]);
    let err = find_device_pinned(&adb, "", &cancel).unwrap_err();
    assert_eq!(
        err.text(Language::Zh),
        "找不到序列号为  的设备（检查数据线和 USB 调试）"
    );
    assert!(fake.calls().is_empty());

    // adb failure produces the empty-states message.
    let (adb, _fake) = fake_adb(vec![FakeReply::Io("spawn failed".into())]);
    let err = find_device(&adb, &cancel).unwrap_err();
    assert_eq!(
        err.text(Language::Zh),
        "没有可用的安卓设备（adb devices: 无）"
    );
}

#[test]
fn getprop_parsing_matches_old_regex_subset() {
    let text = concat!(
        "[ro.product.manufacturer]: [HUAWEI]\n",
        "[ro.product.model]: [ALN-AL00]\n",
        "[ro.product.brand]: [HONOR]\n",
        "[ro.build.version.release]: [12]\n",
        "[ro.build.version.sdk]: [31]\n",
        "[ro.build.version.harmonyos]: [HarmonyOS]\n",
        "[ro.build.version.emui]: []\n",
        "[hw_sc.build.platform.version]: [4.2.0]\n",
        "[ro.product.manufacturer]: [Honor]\n",
        "[ro.unrelated]: [ignored]\n",
        "garbage line\n",
        "  [ro.product.model]: [ALN-AL10]  \n",
        "[ro.build.version.release]: [12] trailing\n",
    );
    let info = parse_getprop(text);
    assert_eq!(info.manufacturer, "Honor");
    assert_eq!(info.model, "ALN-AL10");
    assert_eq!(info.brand, "HONOR");
    assert_eq!(info.android_release, "12");
    assert_eq!(info.sdk, "31");
    assert_eq!(info.harmonyos, "HarmonyOS");
    assert_eq!(info.emui, "");
    assert_eq!(info.hw_sc, "4.2.0");
    assert!(is_huawei(&info));

    // Empty value must not overwrite a previous value.
    let info = parse_getprop("[ro.product.model]: [M1]\n[ro.product.model]: []\n");
    assert_eq!(info.model, "M1");
}

#[test]
fn is_huawei_only_checks_vendor_fields() {
    let info = PhoneInfo {
        model: "HUAWEI Mate 60".into(),
        ..Default::default()
    };
    assert!(!is_huawei(&info), "model alone is not checked");
    let info = PhoneInfo {
        model: "HUAWEI Mate 60".into(),
        brand: "Honor".into(),
        ..Default::default()
    };
    assert!(is_huawei(&info));
    let info = PhoneInfo {
        harmonyos: "HarmonyOS 2.0".into(),
        ..Default::default()
    };
    assert!(is_huawei(&info));
    let info = PhoneInfo {
        harmonyos: "2.0".into(),
        ..Default::default()
    };
    assert!(!is_huawei(&info), "the vendor substring is what counts");
    let info = PhoneInfo {
        hw_sc: "HarmonyOS 4".into(),
        ..Default::default()
    };
    assert!(is_huawei(&info));
    let info = PhoneInfo {
        manufacturer: "Xiaomi".into(),
        brand: "Redmi".into(),
        ..Default::default()
    };
    assert!(!is_huawei(&info));
}

#[test]
fn describe_phone_matches_old_adb_py() {
    // Empty info -> serial.
    assert_eq!(describe_phone(&PhoneInfo::default(), "SER1"), "SER1");

    let info = PhoneInfo {
        manufacturer: "HUAWEI".into(),
        model: "ALN-AL00".into(),
        harmonyos: "4.2.0".into(),
        sdk: "12".into(),
        ..Default::default()
    };
    assert_eq!(
        describe_phone(&info, "S"),
        "HUAWEI ALN-AL00 · HarmonyOS 4.2.0 (API 12)"
    );

    let info = PhoneInfo {
        manufacturer: "HUAWEI".into(),
        hw_sc: "HarmonyOS 4.0".into(),
        ..Default::default()
    };
    assert_eq!(describe_phone(&info, "S"), "HUAWEI · HarmonyOS 4.0");

    let info = PhoneInfo {
        manufacturer: "HUAWEI".into(),
        hw_sc: "4.0.0".into(),
        ..Default::default()
    };
    assert_eq!(describe_phone(&info, "S"), "HUAWEI · HarmonyOS 4.0.0");

    let info = PhoneInfo {
        manufacturer: "HUAWEI".into(),
        emui: "12.0.0".into(),
        sdk: "31".into(),
        ..Default::default()
    };
    assert_eq!(describe_phone(&info, "S"), "HUAWEI · EMUI 12.0.0 (API 31)");

    // HarmonyOS wins over EMUI.
    let info = PhoneInfo {
        manufacturer: "HUAWEI".into(),
        harmonyos: "3.0".into(),
        emui: "12.0.0".into(),
        ..Default::default()
    };
    assert_eq!(describe_phone(&info, "S"), "HUAWEI · HarmonyOS 3.0");

    let info = PhoneInfo {
        manufacturer: "Google".into(),
        model: "Pixel 7".into(),
        android_release: "13".into(),
        sdk: "33".into(),
        ..Default::default()
    };
    assert_eq!(
        describe_phone(&info, "S"),
        "Google Pixel 7 · Android 13 (API 33)"
    );

    // Missing release -> Android ?
    let info = PhoneInfo {
        model: "OnlyModel".into(),
        ..Default::default()
    };
    assert_eq!(describe_phone(&info, "S"), "OnlyModel · Android ?");

    // Only manufacturer empty -> model alone, no extra space.
    let info = PhoneInfo {
        model: "M".into(),
        android_release: "14".into(),
        ..Default::default()
    };
    assert_eq!(describe_phone(&info, "S"), "M · Android 14");
}

#[test]
fn adb_devices_and_phone_info_use_expected_argv() {
    let cancel = CancelToken::new();
    let (adb, fake) = fake_adb(vec![
        ok("List of devices attached\nSER device model:Pixel\n"),
        ok("[ro.product.manufacturer]: [Google]\n[ro.product.model]: [Pixel]\n[ro.build.version.release]: [14]\n"),
    ]);
    let listing = adb.devices(&cancel).unwrap();
    assert_eq!(listing.devices.len(), 1);
    let info = adb.phone_info("SER", &cancel);
    assert_eq!(info.manufacturer, "Google");
    assert_eq!(info.model, "Pixel");
    let calls: Vec<AdbCommand> = fake.calls();
    assert_eq!(calls.len(), 2);
    expect_os_args(&calls[0].args, &["devices", "-l"]);
    assert_eq!(calls[0].timeout, Duration::from_secs(25));
    expect_os_args(&calls[1].args, &["-s", "SER", "shell", "getprop"]);
    assert_eq!(calls[1].timeout, Duration::from_secs(25));
    assert_eq!(calls[0].program, test_adb_path());

    // Non-zero exit code becomes DxError::Adb for devices.
    let (adb, _fake) = fake_adb(vec![out(Some(1), "error: no devices")]);
    let err = adb.devices(&cancel).unwrap_err();
    assert!(matches!(err, DxError::Adb { code: Some(1), .. }), "{err:?}");

    // phone_info swallows transport errors and returns the default.
    let (adb, _fake) = fake_adb(vec![FakeReply::Io("boom".into())]);
    assert_eq!(adb.phone_info("SER", &cancel), PhoneInfo::default());

    // phone_info ignores the exit code and still parses stdout text.
    let (adb, _fake) = fake_adb(vec![out(Some(1), "[ro.product.model]: [StillParsed]\n")]);
    assert_eq!(adb.phone_info("SER", &cancel).model, "StillParsed");
}

// ---------------------------------------------------------------------------
// D. Screen size and orientation
// ---------------------------------------------------------------------------

#[test]
fn parse_physical_size_matches_old_regex_priority() {
    assert_eq!(
        parse_physical_size("Physical size: 1080x2400\n"),
        Some((1080, 2400))
    );
    assert_eq!(
        parse_physical_size("Override size: 720x1600\n"),
        Some((720, 1600))
    );
    assert_eq!(parse_physical_size("1080x2400\n"), Some((1080, 2400)));
    assert_eq!(
        parse_physical_size("Physical size: 1080x2400\nOverride size: 720x1600\n"),
        Some((1080, 2400))
    );
    assert_eq!(
        parse_physical_size("Override size: 720x1600\nPhysical size: 1080x2400\n"),
        Some((1080, 2400))
    );
    assert_eq!(
        parse_physical_size("Physical size: 100x200\nPhysical size: 300x400\n"),
        Some((100, 200))
    );
    // The labelled form wins over an earlier bare pair.
    assert_eq!(
        parse_physical_size("junk 640x480\nPhysical size: 1080x2400\n"),
        Some((1080, 2400))
    );
    // Old regex: a matched but zero dimension returns None without fallthrough.
    assert_eq!(
        parse_physical_size("Physical size: 0x2400\nOverride size: 720x1600\n"),
        None
    );
    assert_eq!(parse_physical_size("Physical size: 1080x0\n"), None);
    assert_eq!(parse_physical_size(""), None);
    assert_eq!(parse_physical_size("no size here\n"), None);
    // Whitespace variants accepted by the old regex.
    assert_eq!(
        parse_physical_size("  Physical size:   1080 x 2400  \r\n"),
        Some((1080, 2400))
    );
    assert_eq!(
        parse_physical_size("Physical size:\t1080x2400"),
        Some((1080, 2400))
    );
    // A malformed Physical size line with no numbers lets Override size match.
    assert_eq!(
        parse_physical_size("Physical size: unknown\nOverride size: 720x1600\n"),
        Some((720, 1600))
    );
}

#[test]
fn parse_screen_portrait_cur_matches_old_regex() {
    assert_eq!(parse_screen_portrait_cur("cur=1080x2400\n"), Some(true));
    assert_eq!(parse_screen_portrait_cur("cur=2400x1080\n"), Some(false));
    assert_eq!(parse_screen_portrait_cur("cur=1000x1000\n"), None);
    assert_eq!(
        parse_screen_portrait_cur("init=1080x2400 cur=2400x1080\n"),
        Some(false)
    );
    assert_eq!(
        parse_screen_portrait_cur("cur=100x200 cur=300x400\n"),
        Some(true)
    );
    assert_eq!(parse_screen_portrait_cur("init=1080x2400\n"), None);
    assert_eq!(parse_screen_portrait_cur(""), None);
    assert_eq!(parse_screen_portrait_cur("cur=nonsense\n"), None);
}

#[test]
fn parse_surface_orientation_reads_first_decimal() {
    assert_eq!(
        parse_surface_orientation("  SurfaceOrientation: 0\n"),
        Some(0)
    );
    assert_eq!(
        parse_surface_orientation("SurfaceOrientation: 1\n"),
        Some(1)
    );
    assert_eq!(
        parse_surface_orientation("SurfaceOrientation: 2\n"),
        Some(2)
    );
    assert_eq!(
        parse_surface_orientation("SurfaceOrientation: 3\n"),
        Some(3)
    );
    assert_eq!(
        parse_surface_orientation("SurfaceOrientation: 42\n"),
        Some(42)
    );
    assert_eq!(parse_surface_orientation("SurfaceOrientation:nope\n"), None);
    assert_eq!(parse_surface_orientation("nothing\n"), None);
    assert_eq!(parse_surface_orientation(""), None);
}

#[test]
fn screen_portrait_from_covers_all_combinations() {
    let portrait = Some((1080, 2400));
    let landscape = Some((2400, 1080));
    assert_eq!(screen_portrait_from(portrait, Some(0)), Some(true));
    assert_eq!(screen_portrait_from(portrait, Some(1)), Some(false));
    assert_eq!(screen_portrait_from(portrait, Some(2)), Some(true));
    assert_eq!(screen_portrait_from(portrait, Some(3)), Some(false));
    assert_eq!(screen_portrait_from(landscape, Some(0)), Some(false));
    assert_eq!(screen_portrait_from(landscape, Some(1)), Some(true));
    assert_eq!(screen_portrait_from(landscape, Some(2)), Some(false));
    assert_eq!(screen_portrait_from(landscape, Some(3)), Some(true));
    assert_eq!(screen_portrait_from(Some((1000, 1000)), Some(0)), None);
    assert_eq!(screen_portrait_from(None, Some(0)), None);
    assert_eq!(screen_portrait_from(portrait, None), None);
}

#[test]
fn screen_adb_commands_use_legacy_grep_strings_and_timeouts() {
    let cancel = CancelToken::new();
    let (adb, fake) = fake_adb(vec![
        ok("Physical size: 1080x2400\n"),
        ok("Physical size: 1080x2400\n"),
        ok("  cur=2400x1080\n"),
    ]);
    let info = adb.display_info("SER", &cancel).unwrap();
    assert_eq!(info, "Physical size: 1080x2400");
    assert_eq!(
        adb.physical_size("SER", &cancel).unwrap(),
        Some((1080, 2400))
    );
    assert_eq!(adb.screen_portrait("SER", &cancel).unwrap(), Some(false));
    let calls = args_of(&fake);
    assert_eq!(calls.len(), 3);
    expect_args(&calls[0], &["-s", "SER", "shell", "wm size"]);
    expect_args(&calls[1], &["-s", "SER", "shell", "wm size"]);
    expect_args(
        &calls[2],
        &[
            "-s",
            "SER",
            "shell",
            "dumpsys window displays | grep -m2 -E 'init=|cur='",
        ],
    );
    let cmds = fake.calls();
    for cmd in &cmds {
        assert_eq!(cmd.timeout, Duration::from_secs(20));
    }
}

#[test]
fn screen_portrait_falls_back_to_orientation_times_physical_size() {
    let cancel = CancelToken::new();
    let (adb, fake) = fake_adb(vec![
        out(Some(1), "no cur here\n"),
        ok("  SurfaceOrientation: 1\n"),
        ok("Physical size: 1080x2400\n"),
    ]);
    assert_eq!(adb.screen_portrait("SER", &cancel).unwrap(), Some(false));
    let calls = args_of(&fake);
    assert_eq!(calls.len(), 3);
    expect_args(
        &calls[0],
        &[
            "-s",
            "SER",
            "shell",
            "dumpsys window displays | grep -m2 -E 'init=|cur='",
        ],
    );
    expect_args(
        &calls[1],
        &[
            "-s",
            "SER",
            "shell",
            "dumpsys input | grep -m1 SurfaceOrientation",
        ],
    );
    expect_args(&calls[2], &["-s", "SER", "shell", "wm size"]);

    // cur= on a square screen does not return true; it must continue.
    let cancel = CancelToken::new();
    let (adb, fake) = fake_adb(vec![
        ok("cur=1000x1000\n"),
        ok("SurfaceOrientation: 2\n"),
        ok("Physical size: 1080x2400\n"),
    ]);
    assert_eq!(adb.screen_portrait("SER", &cancel).unwrap(), Some(true));
    assert_eq!(args_of(&fake).len(), 3);

    // Square physical size yields None.
    let cancel = CancelToken::new();
    let (adb, _fake) = fake_adb(vec![
        out(Some(1), ""),
        ok("SurfaceOrientation: 0\n"),
        ok("Physical size: 1000x1000\n"),
    ]);
    assert_eq!(adb.screen_portrait("SER", &cancel).unwrap(), None);

    // Missing orientation yields None after the second call.
    let cancel = CancelToken::new();
    let (adb, fake) = fake_adb(vec![out(Some(1), ""), ok("SurfaceOrientation: unknown\n")]);
    assert_eq!(adb.screen_portrait("SER", &cancel).unwrap(), None);
    assert_eq!(args_of(&fake).len(), 2);

    // Non-zero rc on the orientation probe yields None.
    let cancel = CancelToken::new();
    let (adb, fake) = fake_adb(vec![
        out(Some(1), ""),
        out(Some(1), "SurfaceOrientation: 1\n"),
    ]);
    assert_eq!(adb.screen_portrait("SER", &cancel).unwrap(), None);
    assert_eq!(args_of(&fake).len(), 2);
}

#[test]
fn screen_probes_degrade_to_none_but_cancel_propagates() {
    // First probe transport failure is swallowed -> fallback runs.
    let cancel = CancelToken::new();
    let (adb, fake) = fake_adb(vec![
        FakeReply::Io("spawn failed".into()),
        ok("SurfaceOrientation: 1\n"),
        ok("Physical size: 1080x2400\n"),
    ]);
    assert_eq!(adb.screen_portrait("SER", &cancel).unwrap(), Some(false));
    assert_eq!(args_of(&fake).len(), 3);

    // Second probe transport failure -> None.
    let cancel = CancelToken::new();
    let (adb, _fake) = fake_adb(vec![out(Some(1), ""), FakeReply::Io("spawn failed".into())]);
    assert_eq!(adb.screen_portrait("SER", &cancel).unwrap(), None);

    // physical_size transport failure inside the fallback -> None.
    let cancel = CancelToken::new();
    let (adb, _fake) = fake_adb(vec![
        out(Some(1), ""),
        ok("SurfaceOrientation: 0\n"),
        FakeReply::Io("spawn failed".into()),
    ]);
    assert_eq!(adb.screen_portrait("SER", &cancel).unwrap(), None);

    // Cancellation is never degraded to None.
    let cancel = CancelToken::new();
    let (adb, _fake) = fake_adb(vec![FakeReply::Cancelled]);
    assert!(matches!(
        adb.screen_portrait("SER", &cancel),
        Err(DxError::Cancelled)
    ));
    let cancel = CancelToken::new();
    let (adb, _fake) = fake_adb(vec![out(Some(1), ""), FakeReply::Cancelled]);
    assert!(matches!(
        adb.screen_portrait("SER", &cancel),
        Err(DxError::Cancelled)
    ));
    let cancel = CancelToken::new();
    let (adb, _fake) = fake_adb(vec![
        out(Some(1), ""),
        ok("SurfaceOrientation: 0\n"),
        FakeReply::Cancelled,
    ]);
    assert!(matches!(
        adb.screen_portrait("SER", &cancel),
        Err(DxError::Cancelled)
    ));

    // Pre-cancelled token never calls the transport.
    let cancel = CancelToken::new();
    cancel.cancel();
    let (adb, fake) = fake_adb(vec![]);
    assert!(matches!(
        adb.screen_portrait("SER", &cancel),
        Err(DxError::Cancelled)
    ));
    assert!(fake.calls().is_empty());

    // physical_size: rc!=0 -> Ok(None); transport error propagates.
    let cancel = CancelToken::new();
    let (adb, _fake) = fake_adb(vec![out(Some(1), "Physical size: 1080x2400\n")]);
    assert_eq!(adb.physical_size("SER", &cancel).unwrap(), None);
    let (adb, _fake) = fake_adb(vec![FakeReply::Io("boom".into())]);
    assert!(adb.physical_size("SER", &cancel).is_err());
}

// ===========================================================================
// Part E: APK ZIP/AXML reader, install decisions and preparation flows
// ===========================================================================

fn assert_other_prefix(err: &DxError, prefix: &str) {
    match err {
        DxError::Other(msg) => assert!(
            msg.starts_with(prefix),
            "expected Other starting with {prefix:?}, got {msg:?}"
        ),
        other => panic!("expected DxError::Other({prefix:?}...), got {other:?}"),
    }
}

fn assert_unsupported_contains(err: &DxError, needle: &str) {
    match err {
        DxError::Unsupported(msg) => assert!(
            msg.contains(needle),
            "expected Unsupported containing {needle:?}, got {msg:?}"
        ),
        other => panic!("expected DxError::Unsupported({needle:?}), got {other:?}"),
    }
}

fn assert_other_contains(err: &DxError, prefix: &str, needle: &str) {
    assert_other_prefix(err, prefix);
    if let DxError::Other(msg) = err {
        assert!(msg.contains(needle), "expected {needle:?} in {msg:?}");
    }
}

fn assert_zip_corrupt(err: &DxError, needle: &str) {
    assert_other_contains(err, "APK zip: ", needle);
}

fn assert_too_large(err: &DxError, needle: &str) {
    assert_other_contains(err, "APK too large: ", needle);
}

struct AxAttr {
    name: &'static str,
    raw: i32,
    dtype: u8,
    dvalue: u32,
}

fn ax_attr(name: &'static str, raw: i32, dtype: u8, dvalue: u32) -> AxAttr {
    AxAttr {
        name,
        raw,
        dtype,
        dvalue,
    }
}

fn ax_u8len(buf: &mut Vec<u8>, len: usize) {
    if len < 0x80 {
        buf.push(len as u8);
    } else {
        buf.push(0x80 | ((len >> 8) as u8));
        buf.push((len & 0xFF) as u8);
    }
}

/// Independently build a UTF-8 binary XML document with the requested tags.
fn build_axml_chunks(strings: &[&str], tags: &[(&str, &[AxAttr])]) -> Vec<u8> {
    let index_of = |name: &str| -> u32 {
        strings
            .iter()
            .position(|s| *s == name)
            .unwrap_or_else(|| panic!("string {name:?} missing")) as u32
    };
    let mut pool_data = Vec::new();
    let mut offsets = Vec::new();
    for s in strings {
        offsets.push(pool_data.len() as u32);
        ax_u8len(&mut pool_data, s.chars().count());
        ax_u8len(&mut pool_data, s.len());
        pool_data.extend_from_slice(s.as_bytes());
        pool_data.push(0);
    }
    let strings_start = 28 + 4 * strings.len();
    let pool_size = strings_start + pool_data.len();
    let mut out = Vec::new();
    push_u16(&mut out, 0x0003);
    push_u16(&mut out, 8);
    push_u32(&mut out, 0);
    push_u16(&mut out, 0x0001);
    push_u16(&mut out, 28);
    push_u32(&mut out, pool_size as u32);
    push_u32(&mut out, strings.len() as u32);
    push_u32(&mut out, 0);
    push_u32(&mut out, 1 << 8);
    push_u32(&mut out, strings_start as u32);
    push_u32(&mut out, 0);
    for offset in &offsets {
        push_u32(&mut out, *offset);
    }
    out.extend_from_slice(&pool_data);
    for (tag, attrs) in tags {
        let mut body = Vec::new();
        push_u32(&mut body, 0xFFFF_FFFF);
        push_u32(&mut body, index_of(tag));
        push_u16(&mut body, 20);
        push_u16(&mut body, 20);
        push_u16(&mut body, attrs.len() as u16);
        push_u16(&mut body, 0);
        push_u16(&mut body, 0);
        push_u16(&mut body, 0);
        for attr in attrs.iter() {
            push_u32(&mut body, 0xFFFF_FFFF);
            push_u32(&mut body, index_of(attr.name));
            body.extend_from_slice(&attr.raw.to_le_bytes());
            push_u16(&mut body, 8);
            body.push(0);
            body.push(attr.dtype);
            push_u32(&mut body, attr.dvalue);
        }
        push_u16(&mut out, 0x0102);
        push_u16(&mut out, 16);
        push_u32(&mut out, (16 + body.len()) as u32);
        push_u32(&mut out, 1);
        push_u32(&mut out, 0xFFFF_FFFF);
        out.extend_from_slice(&body);
    }
    let total = out.len() as u32;
    out[4..8].copy_from_slice(&total.to_le_bytes());
    out
}

fn build_axml(strings: &[&str], attrs: &[AxAttr]) -> Vec<u8> {
    build_axml_chunks(strings, &[("manifest", attrs)])
}

/// Manifest with `versionCode` and a `versionName` string.
fn version_manifest(code: u32, name: &str) -> Vec<u8> {
    let strings = ["manifest", "versionCode", "versionName", name];
    build_axml(
        &strings,
        &[
            ax_attr("versionCode", -1, 0x10, code),
            ax_attr("versionName", 3, 0x03, 3),
        ],
    )
}

fn patch_u16(buf: &mut [u8], offset: usize, value: u16) {
    buf[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn patch_u32(buf: &mut [u8], offset: usize, value: u32) {
    buf[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn eocd_offset(zip: &[u8]) -> usize {
    zip.windows(4)
        .rposition(|window| window == [0x50, 0x4b, 0x05, 0x06])
        .expect("EOCD signature")
}

fn cd_offset(zip: &[u8]) -> usize {
    let eocd = eocd_offset(zip);
    u32::from_le_bytes(zip[eocd + 16..eocd + 20].try_into().expect("cd offset")) as usize
}

fn find_chunk(data: &[u8], kind: u16) -> usize {
    let mut position = 8usize;
    loop {
        assert!(position + 16 <= data.len(), "chunk 0x{kind:04x} not found");
        let chunk_type = u16::from_le_bytes(data[position..position + 2].try_into().unwrap());
        let chunk_size =
            u32::from_le_bytes(data[position + 4..position + 8].try_into().unwrap()) as usize;
        if chunk_type == kind {
            return position;
        }
        assert!(chunk_size >= 8);
        position += chunk_size;
    }
}

#[test]
fn apk_reads_manifest_from_fixtures_and_zip_variants() {
    let dir = TempDir::new("apk-fixtures");
    let cases: [(&str, Option<u32>, Option<&str>); 5] = [
        ("axml_utf8", Some(42), Some("1.2.3")),
        ("axml_utf16", Some(16), Some("2.0")),
        ("axml_noname", Some(77), None),
        ("axml_skip", Some(9), Some("9.9")),
        ("axml_weird", None, Some("1.2.3")),
    ];
    for (name, code, version_name) in cases {
        let manifest = fixture(name);
        let apk = dir.write(&format!("{name}.apk"), &manifest_zip(&manifest));
        let got = read_apk_version(&apk);
        assert_eq!(got.code, code, "{name} versionCode");
        assert_eq!(got.name.as_deref(), version_name, "{name} versionName");
        assert_eq!(
            try_read_apk_version(&apk).expect("try read"),
            got,
            "{name} try"
        );
    }
    let apk = dir.write("axml_long.apk", &manifest_zip(&fixture("axml_long")));
    let long = read_apk_version(&apk);
    assert_eq!(long.code, Some(5));
    assert_eq!(long.name, Some("x".repeat(200)));

    // Raw DEFLATE payload fixture (compressed form of axml_utf8).
    let deflated = build_zip(&[zdeflated(
        "AndroidManifest.xml",
        &fixture("deflate_utf8"),
        171,
        0xb5b6_c9ec,
    )]);
    let apk = dir.write("deflate.apk", &deflated);
    let got = read_apk_version(&apk);
    assert_eq!(
        got,
        ApkVersion {
            code: Some(42),
            name: Some("1.2.3".to_string()),
        }
    );

    // Round-trip a stored-block DEFLATE stream of a custom manifest.
    let manifest = version_manifest(123, "9.9");
    let payload = stored_deflate(&manifest);
    let zip = build_zip(&[zdeflated(
        "AndroidManifest.xml",
        &payload,
        manifest.len() as u32,
        crc32(&manifest),
    )]);
    let apk = dir.write("stored-deflate.apk", &zip);
    let got = read_apk_version(&apk);
    assert_eq!(got.code, Some(123));
    assert_eq!(got.name.as_deref(), Some("9.9"));
}

#[test]
fn apk_axml_builder_handles_adversarial_attributes() {
    let dir = TempDir::new("apk-axml-custom");
    let read_axml = |name: &str, data: &[u8]| -> Result<ApkVersion, DxError> {
        let apk = dir.write(name, &manifest_zip(data));
        try_read_apk_version(&apk)
    };
    let strings = ["manifest", "versionCode", "versionName", "1.2.3"];
    let dup = read_axml(
        "dup.apk",
        &build_axml(
            &strings,
            &[
                ax_attr("versionCode", -1, 0x10, 5),
                ax_attr("versionCode", -1, 0x11, 6),
                ax_attr("versionName", 3, 0x03, 3),
                ax_attr("versionName", 3, 0x10, 3),
            ],
        ),
    )
    .expect("dup attrs");
    assert_eq!(dup.code, Some(6));
    assert_eq!(dup.name.as_deref(), Some("1.2.3"));

    let wrong_dtype = read_axml(
        "wrong-dtype.apk",
        &build_axml(
            &strings,
            &[
                ax_attr("versionCode", -1, 0x10, 5),
                ax_attr("versionCode", -1, 0x03, 9),
            ],
        ),
    )
    .expect("wrong dtype");
    assert_eq!(wrong_dtype.code, None);

    let keep_name = read_axml(
        "keep-name.apk",
        &build_axml(
            &strings,
            &[
                ax_attr("versionName", 3, 0x03, 3),
                ax_attr("versionName", -1, 0x10, 0),
            ],
        ),
    )
    .expect("keep name");
    assert_eq!(keep_name.code, None);
    assert_eq!(keep_name.name.as_deref(), Some("1.2.3"));

    let via_data = read_axml(
        "via-data.apk",
        &build_axml(
            &strings,
            &[
                ax_attr("versionCode", -1, 0x10, 0),
                ax_attr("versionName", -1, 0x03, 3),
            ],
        ),
    )
    .expect("data value name");
    assert_eq!(via_data.code, Some(0));
    assert_eq!(via_data.name.as_deref(), Some("1.2.3"));

    let bad_raw = read_axml(
        "bad-raw.apk",
        &build_axml(&strings, &[ax_attr("versionName", 999, 0x03, 3)]),
    )
    .expect("raw out of range");
    assert_eq!(bad_raw.name, None);

    let bad_data = read_axml(
        "bad-data.apk",
        &build_axml(&strings, &[ax_attr("versionName", -1, 0x03, 999)]),
    )
    .expect("string index out of range");
    assert_eq!(bad_data.name, None);

    let skipped = read_axml(
        "skip-tag.apk",
        &build_axml_chunks(
            &strings,
            &[
                ("versionName", &[ax_attr("versionCode", -1, 0x10, 99)]),
                ("manifest", &[ax_attr("versionCode", -1, 0x10, 7)]),
            ],
        ),
    )
    .expect("skip non-manifest");
    assert_eq!(skipped.code, Some(7));
    assert_eq!(skipped.name, None);

    let no_attrs = read_axml("no-attrs.apk", &build_axml(&strings, &[])).expect("no attrs");
    assert_eq!(no_attrs, ApkVersion::default());

    let missing_tag = read_axml(
        "no-manifest.apk",
        &build_axml_chunks(&strings, &[("versionName", &[])]),
    )
    .unwrap_err();
    assert_other_contains(
        &missing_tag,
        "APK manifest: ",
        "<manifest> start tag not found",
    );

    let short = read_axml("short.apk", &[0x03, 0x00, 0x08, 0x00]).unwrap_err();
    assert_other_contains(
        &short,
        "APK manifest: ",
        "binary XML is too short to contain a header",
    );

    let mut past_end = version_manifest(42, "1.2.3");
    let tag = find_chunk(&past_end, 0x0102);
    patch_u32(&mut past_end, tag + 4, 10_000);
    let err = read_axml("past-end.apk", &past_end).unwrap_err();
    assert_other_contains(
        &err,
        "APK manifest: ",
        "extends past the end of the manifest",
    );

    let mut tiny_chunk = version_manifest(42, "1.2.3");
    let tag = find_chunk(&tiny_chunk, 0x0102);
    patch_u32(&mut tiny_chunk, tag + 4, 4);
    let err = read_axml("tiny-chunk.apk", &tiny_chunk).unwrap_err();
    assert_other_contains(&err, "APK manifest: ", "<manifest> start tag not found");

    let mut bad_attr = version_manifest(42, "1.2.3");
    let tag = find_chunk(&bad_attr, 0x0102);
    patch_u16(&mut bad_attr, tag + 28, 50);
    let err = read_axml("bad-attr.apk", &bad_attr).unwrap_err();
    assert_other_contains(
        &err,
        "APK manifest: ",
        "attribute 2 of <manifest> extends past the end of the manifest",
    );

    let mut bad_pool = Vec::new();
    push_u16(&mut bad_pool, 0x0003);
    push_u16(&mut bad_pool, 8);
    push_u32(&mut bad_pool, 36);
    push_u16(&mut bad_pool, 0x0001);
    push_u16(&mut bad_pool, 28);
    push_u32(&mut bad_pool, 28);
    push_u32(&mut bad_pool, 100);
    push_u32(&mut bad_pool, 0);
    push_u32(&mut bad_pool, 1 << 8);
    push_u32(&mut bad_pool, 28);
    push_u32(&mut bad_pool, 0);
    let err = read_axml("bad-pool.apk", &bad_pool).unwrap_err();
    assert_other_contains(&err, "APK manifest: ", "string pool offset table");
}

#[test]
fn apk_zip_reader_accepts_valid_and_rejects_adversarial_archives() {
    let dir = TempDir::new("apk-zip");
    let manifest = version_manifest(42, "1.2.3");
    let ok_archive = manifest_zip(&manifest);

    // Comment containing a decoy EOCD signature: the real EOCD is still found.
    let decoy_comment = b"PK\x05\x06 decoy comment".to_vec();
    let with_comment = build_zip_opts(
        &[zstored("AndroidManifest.xml", &manifest)],
        &ZipOptions {
            comment: decoy_comment,
            ..ZipOptions::default()
        },
    );
    let apk = dir.write("comment.apk", &with_comment);
    assert_eq!(read_apk_version(&apk).code, Some(42));

    // Data-descriptor entry: sizes come from the central directory.
    let mut dd_entry = zstored("AndroidManifest.xml", &manifest);
    dd_entry.flags = 0x0008;
    let apk = dir.write("data-descriptor.apk", &build_zip(&[dd_entry]));
    assert_eq!(read_apk_version(&apk).name.as_deref(), Some("1.2.3"));

    // Other entries plus a duplicate manifest: the last central directory entry wins.
    let other_manifest = version_manifest(7, "0.1");
    let dup = build_zip(&[
        zstored("res/raw/readme.txt", b"hello"),
        zstored("AndroidManifest.xml", &other_manifest),
        zstored("AndroidManifest.xml", &manifest),
    ]);
    let apk = dir.write("dup.apk", &dup);
    let got = read_apk_version(&apk);
    assert_eq!(got.code, Some(42));
    assert_eq!(got.name.as_deref(), Some("1.2.3"));

    let expect_err = |name: &str, bytes: &[u8]| -> DxError {
        let apk = dir.write(name, bytes);
        let err = try_read_apk_version(&apk).unwrap_err();
        assert_eq!(
            read_apk_version(&apk),
            ApkVersion::default(),
            "{name}: read_apk_version must swallow errors"
        );
        err
    };

    // ZIP64 locator before the EOCD.
    let zip64 = build_zip_opts(
        &[zstored("AndroidManifest.xml", &manifest)],
        &ZipOptions {
            zip64_locator: true,
            ..ZipOptions::default()
        },
    );
    assert_unsupported_contains(&expect_err("zip64.apk", &zip64), "APK zip64");

    // Sentinel values in the EOCD also indicate ZIP64.
    let mut sentinel = ok_archive.clone();
    let eocd = eocd_offset(&sentinel);
    patch_u16(&mut sentinel, eocd + 10, 0xFFFF);
    assert_unsupported_contains(&expect_err("sentinel.apk", &sentinel), "APK zip64");

    // Multi-disk markers.
    let mut multi_disk = ok_archive.clone();
    let eocd = eocd_offset(&multi_disk);
    patch_u16(&mut multi_disk, eocd + 4, 1);
    assert_unsupported_contains(
        &expect_err("multi-disk.apk", &multi_disk),
        "APK multi-disk zip",
    );
    let mut split_count = ok_archive.clone();
    let eocd = eocd_offset(&split_count);
    patch_u16(&mut split_count, eocd + 8, 0);
    assert_unsupported_contains(
        &expect_err("split-count.apk", &split_count),
        "APK multi-disk zip",
    );

    // Zero entries.
    let empty_zip = build_zip(&[]);
    assert_zip_corrupt(
        &expect_err("empty.apk", &empty_zip),
        "ZIP archive contains no entries",
    );

    // More than 4096 entries (claimed by the EOCD; the check runs before the walk).
    let mut too_many = ok_archive.clone();
    let eocd = eocd_offset(&too_many);
    patch_u16(&mut too_many, eocd + 8, 4097);
    patch_u16(&mut too_many, eocd + 10, 4097);
    assert_too_large(
        &expect_err("too-many.apk", &too_many),
        "ZIP has 4097 entries (limit 4096)",
    );

    // Central directory larger than 8 MiB.
    let mut huge_cd = ok_archive.clone();
    let eocd = eocd_offset(&huge_cd);
    patch_u32(&mut huge_cd, eocd + 12, 8 * 1024 * 1024 + 1);
    assert_too_large(
        &expect_err("huge-cd.apk", &huge_cd),
        "ZIP central directory is 8388609 bytes (limit 8388608)",
    );

    // Central directory extending past the end of the file.
    let mut cd_oob = ok_archive.clone();
    let eocd = eocd_offset(&cd_oob);
    patch_u32(&mut cd_oob, eocd + 16, 0x0010_0000);
    assert_zip_corrupt(
        &expect_err("cd-oob.apk", &cd_oob),
        "extends past the end of the file",
    );

    // Missing and case-mismatched manifest names.
    let no_manifest = build_zip(&[zstored("classes.dex", b"dex")]);
    assert_zip_corrupt(
        &expect_err("no-manifest.apk", &no_manifest),
        "missing AndroidManifest.xml in ZIP archive",
    );
    let lower = build_zip(&[zstored("androidmanifest.xml", &manifest)]);
    assert_zip_corrupt(
        &expect_err("lower.apk", &lower),
        "missing AndroidManifest.xml in ZIP archive",
    );

    // Encryption flags (central directory and local header).
    let mut encrypted = zstored("AndroidManifest.xml", &manifest);
    encrypted.flags = 0x0001;
    assert_unsupported_contains(
        &expect_err("enc.apk", &build_zip(&[encrypted])),
        "APK encrypted entry",
    );
    let mut strong_enc = zstored("AndroidManifest.xml", &manifest);
    strong_enc.flags = 0x0040;
    assert_unsupported_contains(
        &expect_err("strong-enc.apk", &build_zip(&[strong_enc])),
        "APK encrypted entry",
    );
    let mut local_enc = zstored("AndroidManifest.xml", &manifest);
    local_enc.local_flags = Some(0x0001);
    assert_unsupported_contains(
        &expect_err("local-enc.apk", &build_zip(&[local_enc])),
        "APK encrypted entry",
    );

    // Unsupported compression method.
    let mut method9 = zstored("AndroidManifest.xml", &manifest);
    method9.method = 9;
    assert_unsupported_contains(
        &expect_err("method9.apk", &build_zip(&[method9])),
        "APK compression method 9",
    );

    // Entry-level ZIP64 / multi-disk markers in the central directory.
    let mut entry64 = ok_archive.clone();
    let cd = cd_offset(&entry64);
    patch_u32(&mut entry64, cd + 20, u32::MAX);
    assert_unsupported_contains(&expect_err("entry64.apk", &entry64), "APK zip64");
    let mut disk_start = ok_archive.clone();
    let cd = cd_offset(&disk_start);
    patch_u16(&mut disk_start, cd + 34, 1);
    assert_unsupported_contains(
        &expect_err("disk-start.apk", &disk_start),
        "APK multi-disk zip",
    );

    // Stored entry whose central sizes disagree.
    let mut bad_stored = ok_archive.clone();
    let cd = cd_offset(&bad_stored);
    patch_u32(&mut bad_stored, cd + 20, manifest.len() as u32 + 1);
    assert_zip_corrupt(
        &expect_err("bad-stored.apk", &bad_stored),
        "stored entry has compressed size",
    );

    // Declared sizes past the safety limits.
    let mut comp_limit = ok_archive.clone();
    let cd = cd_offset(&comp_limit);
    patch_u32(&mut comp_limit, cd + 20, 4 * 1024 * 1024 + 1);
    patch_u32(&mut comp_limit, cd + 24, 4 * 1024 * 1024 + 1);
    assert_too_large(
        &expect_err("comp-limit.apk", &comp_limit),
        "compressed size 4194305 bytes exceeds the 4194304 byte limit",
    );
    let mut uncomp_limit = ok_archive.clone();
    let cd = cd_offset(&uncomp_limit);
    patch_u32(&mut uncomp_limit, cd + 24, 8 * 1024 * 1024 + 1);
    assert_too_large(
        &expect_err("uncomp-limit.apk", &uncomp_limit),
        "uncompressed size 8388609 bytes exceeds the 8388608 byte limit",
    );

    // Local header problems.
    let mut bad_sig = zstored("AndroidManifest.xml", &manifest);
    bad_sig.local_sig = 0xDEAD_BEEF;
    assert_zip_corrupt(
        &expect_err("bad-sig.apk", &build_zip(&[bad_sig])),
        "bad local file header signature",
    );
    let mut local_method = ok_archive.clone();
    patch_u16(&mut local_method, 8, 8);
    assert_zip_corrupt(
        &expect_err("local-method.apk", &local_method),
        "local header method 8 differs from central directory method 0",
    );
    let mut local_oob = ok_archive.clone();
    let cd = cd_offset(&local_oob);
    patch_u32(&mut local_oob, cd + 42, 0x00FF_FFFF);
    assert_zip_corrupt(
        &expect_err("local-oob.apk", &local_oob),
        "local file header is out of bounds",
    );
    let mut data_oob = ok_archive.clone();
    let cd = cd_offset(&data_oob);
    patch_u32(&mut data_oob, cd + 20, manifest.len() as u32 + 1000);
    patch_u32(&mut data_oob, cd + 24, manifest.len() as u32 + 1000);
    assert_zip_corrupt(
        &expect_err("data-oob.apk", &data_oob),
        "AndroidManifest.xml data (offset 49",
    );

    // DEFLATE safety: bombs, garbage, declared-size mismatch and CRC mismatch.
    let bomb = build_zip(&[zdeflated(
        "AndroidManifest.xml",
        &fixture("deflate_bomb"),
        9_437_194,
        0,
    )]);
    assert_too_large(
        &expect_err("bomb.apk", &bomb),
        "AndroidManifest.xml uncompressed size 9437194 bytes exceeds the 8388608 byte limit",
    );
    let garbage = build_zip(&[zdeflated(
        "AndroidManifest.xml",
        &[0xFF, 0xFF, 0xFF, 0xFF],
        171,
        0,
    )]);
    assert_zip_corrupt(&expect_err("garbage.apk", &garbage), "AndroidManifest.xml:");
    let payload = stored_deflate(&manifest);
    let wrong_len = build_zip(&[zdeflated(
        "AndroidManifest.xml",
        &payload,
        manifest.len() as u32 - 1,
        crc32(&manifest),
    )]);
    assert_zip_corrupt(&expect_err("wrong-len.apk", &wrong_len), "inflates to");
    let wrong_crc = build_zip(&[zdeflated(
        "AndroidManifest.xml",
        &payload,
        manifest.len() as u32,
        crc32(&manifest) ^ 1,
    )]);
    assert_zip_corrupt(&expect_err("wrong-crc.apk", &wrong_crc), "CRC mismatch");

    // Truncated archives and missing files.
    assert_zip_corrupt(
        &expect_err("short.apk", &[0u8; 10]),
        "end of central directory not found (file is too short)",
    );
    assert_zip_corrupt(
        &expect_err("zeros.apk", &[0u8; 64]),
        "end of central directory not found",
    );
    let missing = dir.path().join("does-not-exist.apk");
    assert!(matches!(
        try_read_apk_version(&missing),
        Err(DxError::Io { .. })
    ));
    assert_eq!(read_apk_version(&missing), ApkVersion::default());
    assert!(try_read_apk_version(dir.path()).is_err());
    assert_eq!(read_apk_version(dir.path()), ApkVersion::default());
}

#[test]
fn apk_parse_installed_version_matches_legacy_regexes() {
    let text = "Packages:\n  Package [com.droidextend] (abc):\n    versionCode=67 minSdk=24\n    versionName=3.0.0-beta.2\n";
    let parsed = parse_installed_version(text);
    assert_eq!(parsed.code, Some(67));
    assert_eq!(parsed.name.as_deref(), Some("3.0.0-beta.2"));
    assert_eq!(parsed.label(), "3.0.0-beta.2");

    let first_wins =
        parse_installed_version("versionCode=1 versionName=1.0 versionCode=999 versionName=2.0");
    assert_eq!(first_wins.code, Some(1));
    assert_eq!(first_wins.name.as_deref(), Some("1.0"));

    let empty = parse_installed_version("");
    assert_eq!(empty, ApkVersion::default());
    assert_eq!(empty.label(), "?");

    let blank_values = parse_installed_version("versionCode= versionName=  ");
    assert_eq!(blank_values, ApkVersion::default());

    let skip_blank = parse_installed_version("versionCode=  nope versionCode=12 versionName=1.2");
    assert_eq!(skip_blank.code, Some(12));
    assert_eq!(skip_blank.name.as_deref(), Some("1.2"));

    let overflow = parse_installed_version("versionCode=4294967296 versionName=1.0");
    assert_eq!(overflow.code, None);
    assert_eq!(overflow.name.as_deref(), Some("1.0"));

    let max = parse_installed_version("versionCode=4294967295");
    assert_eq!(max.code, Some(u32::MAX));

    let stops = parse_installed_version("versionName=abc\tdef");
    assert_eq!(stops.name.as_deref(), Some("abc"));

    let zero = parse_installed_version("versionCode=0");
    assert_eq!(zero.code, Some(0));

    // Empty names parse as None; a hand-built empty name still labels as "?".
    assert_eq!(
        parse_installed_version("versionName="),
        ApkVersion::default()
    );
    assert_eq!(
        ApkVersion {
            code: Some(1),
            name: Some(String::new()),
        }
        .label(),
        "?"
    );
    assert_eq!(
        ApkVersion {
            code: None,
            name: Some("1.0".into()),
        }
        .label(),
        "1.0"
    );
}

fn prep_policy(apk: &Path, reinstall: bool) -> ApkPolicy {
    ApkPolicy {
        package: DEFAULT_PACKAGE.to_string(),
        apk_path: Some(apk.to_path_buf()),
        reinstall,
        approve_on_timeout: false,
    }
}

fn fake_adb_in_root(root: &Path, replies: Vec<FakeReply>) -> (Adb, FakeTransport) {
    let fake = FakeTransport::new(replies);
    let mut config = test_config();
    config.root = root.to_path_buf();
    let exe = config.adb_path.clone().unwrap_or_else(test_adb_path);
    let adb = Adb::with_transport(Arc::new(fake.clone()), exe, config);
    (adb, fake)
}

fn version(code: Option<u32>, name: Option<&str>) -> ApkVersion {
    ApkVersion {
        code,
        name: name.map(str::to_string),
    }
}

#[test]
fn apk_install_hint_kinds_order_and_exact_messages() {
    assert_eq!(
        InstallHintKind::ORDERED,
        [
            InstallHintKind::VerificationFailure,
            InstallHintKind::UserRestricted,
            InstallHintKind::InsufficientStorage,
        ]
    );
    assert_eq!(
        InstallHintKind::VerificationFailure.marker(),
        "INSTALL_FAILED_VERIFICATION_FAILURE"
    );
    assert_eq!(
        InstallHintKind::UserRestricted.marker(),
        "INSTALL_FAILED_USER_RESTRICTED"
    );
    assert_eq!(
        InstallHintKind::InsufficientStorage.marker(),
        "INSTALL_FAILED_INSUFFICIENT_STORAGE"
    );
    assert_eq!(
        InstallHintKind::from_output("failure [install_failed_user_restricted] x"),
        Some(InstallHintKind::UserRestricted)
    );
    assert_eq!(InstallHintKind::from_output("Success"), None);

    let verification_zh = "华为/鸿蒙的「纯净模式」拦下了安装：到 设置 → 系统和更新 → 纯净模式 里关掉（或允许本次安装），再试一次。";
    let verification_en = "Huawei/HarmonyOS 'Pure mode' blocked the install.  Turn it off under Settings -> System and updates -> Pure mode (or allow this one install) and try again.";
    let restricted_zh =
        "手机上的安装限制（纯净模式 / 家长控制 / 应用锁）拦下了安装，先解除限制再试。";
    let restricted_en = "An install restriction on the phone (Pure mode, parental controls, app lock) blocked it -- lift the restriction and try again.";
    let storage_zh = "手机存储空间不够，清出几百 MB 再试。";
    let storage_en = "The phone is out of storage -- free a few hundred MB and try again.";

    let mut msg = install_hint_message(InstallHintKind::VerificationFailure, Language::Zh)
        .expect("verification message");
    assert_msg(&msg, verification_zh, verification_en);
    assert_eq!(
        msg.text(Language::En),
        verification_en,
        "message language selection"
    );
    msg = install_hint_message(InstallHintKind::UserRestricted, Language::En)
        .expect("restricted message");
    assert_msg(&msg, restricted_zh, restricted_en);
    msg = install_hint_message(InstallHintKind::InsufficientStorage, Language::Auto)
        .expect("storage message");
    assert_msg(&msg, storage_zh, storage_en);

    // Output containing several markers picks the first in ORDERED (legacy order).
    let both = apk_install_hint(
        "INSTALL_FAILED_INSUFFICIENT_STORAGE INSTALL_FAILED_VERIFICATION_FAILURE",
        Language::Zh,
    )
    .expect("verification wins over storage");
    assert_msg(&both, verification_zh, verification_en);
    let two = apk_install_hint(
        "INSTALL_FAILED_INSUFFICIENT_STORAGE INSTALL_FAILED_USER_RESTRICTED",
        Language::En,
    )
    .expect("user restricted wins over storage");
    assert_msg(&two, restricted_zh, restricted_en);
    let only_storage = apk_install_hint("x install_failed_insufficient_storage y", Language::Zh)
        .expect("case-insensitive storage");
    assert_msg(&only_storage, storage_zh, storage_en);
    assert!(apk_install_hint("Failure [INSTALL_FAILED_OTHER]", Language::Zh).is_none());
    assert!(apk_install_hint("Success", Language::En).is_none());
}

#[test]
fn apk_decide_table_matches_legacy_priority() {
    let local = version(Some(42), Some("4.2"));
    let installed = version(Some(41), Some("4.1"));

    // Missing APK beats everything, even a forced reinstall.
    assert_eq!(
        decide_apk_action(false, &local, Some(&installed), true),
        ApkDecision::NoApkFile
    );
    assert_eq!(
        decide_apk_action(false, &version(None, None), None, false),
        ApkDecision::NoApkFile
    );

    // Not installed: install missing (label comes from local name, else "?").
    assert_eq!(
        decide_apk_action(true, &local, None, false),
        ApkDecision::InstallMissing {
            version_label: "4.2".to_string()
        }
    );
    assert_eq!(
        decide_apk_action(true, &version(None, None), None, true),
        ApkDecision::InstallMissing {
            version_label: "?".to_string()
        }
    );

    // Reinstall beats unknown/up-to-date/older checks when installed.
    assert_eq!(
        decide_apk_action(true, &local, Some(&installed), true),
        ApkDecision::Reinstall {
            version_label: "4.2".to_string()
        }
    );
    assert_eq!(
        decide_apk_action(true, &version(None, None), Some(&installed), true),
        ApkDecision::Reinstall {
            version_label: "?".to_string()
        }
    );

    // Unknown version: either side missing a code, or zero codes.
    let unknown_local = decide_apk_action(true, &version(None, Some("x")), Some(&installed), false);
    assert_eq!(
        unknown_local,
        ApkDecision::UnknownVersion {
            installed: installed.clone(),
            local_code: None,
            installed_code: Some(41),
        }
    );
    let unknown_installed = decide_apk_action(true, &local, Some(&version(None, None)), false);
    assert_eq!(
        unknown_installed,
        ApkDecision::UnknownVersion {
            installed: ApkVersion::default(),
            local_code: Some(42),
            installed_code: None,
        }
    );
    let local_zero = decide_apk_action(true, &version(Some(0), None), Some(&installed), false);
    assert_eq!(
        local_zero,
        ApkDecision::UnknownVersion {
            installed: installed.clone(),
            local_code: Some(0),
            installed_code: Some(41),
        }
    );
    let installed_zero = decide_apk_action(true, &local, Some(&version(Some(0), None)), false);
    assert_eq!(
        installed_zero,
        ApkDecision::UnknownVersion {
            installed: version(Some(0), None),
            local_code: Some(42),
            installed_code: Some(0),
        }
    );

    // Equal or newer installed codes are up to date.
    let equal = decide_apk_action(true, &local, Some(&local), false);
    assert_eq!(
        equal,
        ApkDecision::UpToDate {
            installed_code: 42,
            installed_name: Some("4.2".to_string()),
            local_name: Some("4.2".to_string()),
        }
    );
    let newer = decide_apk_action(true, &local, Some(&version(Some(50), None)), false);
    assert_eq!(
        newer,
        ApkDecision::UpToDate {
            installed_code: 50,
            installed_name: None,
            local_name: Some("4.2".to_string()),
        }
    );

    // Local newer than installed: ask the user.
    let older = decide_apk_action(true, &local, Some(&installed), false);
    assert_eq!(
        older,
        ApkDecision::OlderOnPhone {
            installed_code: 41,
            installed_name: Some("4.1".to_string()),
            local_code: 42,
            local_name: Some("4.2".to_string()),
        }
    );
}

#[test]
fn apk_prepare_install_missing_and_no_apk_flows() {
    let dir = TempDir::new("apk-prep-basic");
    let apk = dir.write("app.apk", &manifest_zip(&version_manifest(42, "1.2.3")));
    let apk_text = apk.to_string_lossy().into_owned();

    // Missing file: no adb call at all, report keeps everything None.
    let missing = dir.path().join("nope.apk");
    let (adb, fake) = fake_adb(Vec::new());
    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let sink = CollectingSink::new();
    let token = CancelToken::new();
    let report = prepare_apk(
        &adb,
        "SER",
        &prep_policy(&missing, false),
        &mut prompt,
        &sink,
        &token,
    )
    .expect("missing apk is not an error");
    assert_eq!(report.outcome, ApkOutcome::NoApkFile);
    assert_eq!(report.local, None);
    assert_eq!(report.installed, None);
    assert_eq!(report.apk_path, None);
    assert_eq!(sink.events(), vec![DeviceEvent::ApkFileMissing]);
    assert!(fake.call_args().is_empty(), "missing APK must not call adb");
    assert!(prompt.offers.is_empty());

    // No apk_path configured and nothing in the root: same behavior.
    let empty_root = TempDir::new("apk-prep-empty-root");
    let (adb, fake) = fake_adb_in_root(empty_root.path(), Vec::new());
    let policy = ApkPolicy::default();
    assert_eq!(policy.package, DEFAULT_PACKAGE);
    assert_eq!(policy.apk_path, None);
    assert!(!policy.reinstall);
    assert!(!policy.approve_on_timeout);
    let sink = CollectingSink::new();
    let report =
        prepare_apk(&adb, "SER", &policy, &mut prompt, &sink, &token).expect("no bundled apk");
    assert_eq!(report.outcome, ApkOutcome::NoApkFile);
    assert_eq!(report.apk_path, None);
    assert!(fake.call_args().is_empty());
    assert_eq!(sink.events(), vec![DeviceEvent::ApkFileMissing]);

    // Not installed: ApkInstallingMissing -> install -> Installed(reinstall=false).
    let (adb, fake) = fake_adb(vec![ok(""), ok("Performing Streamed Install\nSuccess\n")]);
    let sink = CollectingSink::new();
    let report = prepare_apk(
        &adb,
        "SER",
        &prep_policy(&apk, false),
        &mut prompt,
        &sink,
        &token,
    )
    .expect("install missing");
    assert_eq!(
        report.outcome,
        ApkOutcome::Installed {
            version: ApkVersion {
                code: Some(42),
                name: Some("1.2.3".to_string()),
            },
            reinstall: false,
        }
    );
    assert_eq!(report.local, Some(version(Some(42), Some("1.2.3"))));
    assert_eq!(report.installed, None);
    assert_eq!(report.apk_path.as_deref(), Some(apk.as_path()));
    assert_eq!(
        sink.events(),
        vec![
            DeviceEvent::ApkInstallingMissing {
                version: "1.2.3".to_string(),
            },
            DeviceEvent::InstallResult {
                ok: true,
                last_line: "Success".to_string(),
            },
        ]
    );
    assert!(prompt.offers.is_empty());
    let calls = args_of(&fake);
    assert_eq!(calls.len(), 2);
    expect_args(
        &calls[0],
        &["-s", "SER", "shell", "pm", "path", DEFAULT_PACKAGE],
    );
    expect_args(&calls[1], &["-s", "SER", "install", &apk_text]);
}

#[test]
fn apk_prepare_reinstall_unknown_and_up_to_date_flows() {
    let dir = TempDir::new("apk-prep-states");
    let apk = dir.write("app.apk", &manifest_zip(&version_manifest(42, "4.2")));
    let apk_text = apk.to_string_lossy().into_owned();
    let installed_42 = ok("    versionCode=42\n    versionName=4.2\n");
    let installed_41 = ok("    versionCode=41\n    versionName=4.1\n");
    let installed_pkg = ok("package:/data/app/com.droidextend-1/base.apk\n");
    let token = CancelToken::new();

    // Forced reinstall: ApkReinstalling + install -r; installed_version still queried.
    let (adb, fake) = fake_adb(vec![
        installed_pkg.clone(),
        installed_41.clone(),
        ok("Success\n"),
    ]);
    let mut prompt = FakePrompt::new(PromptOutcome::No);
    let sink = CollectingSink::new();
    let report = prepare_apk(
        &adb,
        "SER",
        &prep_policy(&apk, true),
        &mut prompt,
        &sink,
        &token,
    )
    .expect("reinstall");
    assert_eq!(
        report.outcome,
        ApkOutcome::Installed {
            version: version(Some(42), Some("4.2")),
            reinstall: true,
        }
    );
    assert_eq!(report.installed, Some(version(Some(41), Some("4.1"))));
    assert_eq!(
        sink.events(),
        vec![
            DeviceEvent::ApkReinstalling {
                version: "4.2".to_string(),
            },
            DeviceEvent::InstallResult {
                ok: true,
                last_line: "Success".to_string(),
            },
        ]
    );
    let calls = args_of(&fake);
    assert_eq!(calls.len(), 3);
    expect_args(
        &calls[1],
        &["-s", "SER", "shell", "dumpsys", "package", DEFAULT_PACKAGE],
    );
    expect_args(&calls[2], &["-s", "SER", "install", "-r", &apk_text]);
    assert!(prompt.offers.is_empty());

    // Unknown installed version: skip, no install call and no prompt.
    let (adb, fake) = fake_adb(vec![
        installed_pkg.clone(),
        ok("    versionCode=0\n    versionName=?\n"),
    ]);
    let sink = CollectingSink::new();
    let report = prepare_apk(
        &adb,
        "SER",
        &prep_policy(&apk, false),
        &mut prompt,
        &sink,
        &token,
    )
    .expect("skip unknown");
    assert_eq!(report.outcome, ApkOutcome::SkippedUnknownVersion);
    assert_eq!(report.installed, Some(version(Some(0), Some("?"))));
    assert_eq!(sink.events(), vec![DeviceEvent::ApkSkipUnknownVersion]);
    assert_eq!(args_of(&fake).len(), 2);

    // Up to date: ApkUpToDate with local/installed names.
    let (adb, fake) = fake_adb(vec![installed_pkg.clone(), installed_42.clone()]);
    let sink = CollectingSink::new();
    let report = prepare_apk(
        &adb,
        "SER",
        &prep_policy(&apk, false),
        &mut prompt,
        &sink,
        &token,
    )
    .expect("up to date");
    assert_eq!(report.outcome, ApkOutcome::UpToDate { installed_code: 42 });
    assert_eq!(
        sink.events(),
        vec![DeviceEvent::ApkUpToDate {
            installed_code: 42,
            installed_name: Some("4.2".to_string()),
            local_name: Some("4.2".to_string()),
        }]
    );
    assert_eq!(args_of(&fake).len(), 2);

    // Missing version name on the phone is formatted as "?" in the event.
    let (adb, _fake) = fake_adb(vec![installed_pkg, ok("versionCode=42\n")]);
    let sink = CollectingSink::new();
    let report = prepare_apk(
        &adb,
        "SER",
        &prep_policy(&apk, false),
        &mut prompt,
        &sink,
        &token,
    )
    .expect("up to date anonymous");
    assert_eq!(report.outcome, ApkOutcome::UpToDate { installed_code: 42 });
    assert_eq!(
        sink.events(),
        vec![DeviceEvent::ApkUpToDate {
            installed_code: 42,
            installed_name: None,
            local_name: Some("4.2".to_string()),
        }]
    );
}

#[test]
fn apk_prepare_older_on_phone_prompt_outcomes() {
    let dir = TempDir::new("apk-prep-older");
    let apk = dir.write("app.apk", &manifest_zip(&version_manifest(43, "4.3")));
    let apk_text = apk.to_string_lossy().into_owned();
    let installed = version(Some(42), Some("4.2"));
    let offer = UpdateOffer {
        installed_code: 42,
        installed_name: Some("4.2".to_string()),
        local_code: 43,
        local_name: Some("4.3".to_string()),
    };
    let older_event = DeviceEvent::ApkOlder {
        installed_code: 42,
        installed_name: Some("4.2".to_string()),
        local_code: 43,
        local_name: Some("4.3".to_string()),
    };
    let replies = || {
        vec![
            ok("package:/data/app/base.apk\n"),
            ok("versionCode=42\nversionName=4.2\n"),
            ok("Success\n"),
        ]
    };
    let token = CancelToken::new();

    // Prompt answer Yes: install without -r.
    let (adb, fake) = fake_adb(replies());
    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let sink = CollectingSink::new();
    let report = prepare_apk(
        &adb,
        "SER",
        &prep_policy(&apk, false),
        &mut prompt,
        &sink,
        &token,
    )
    .expect("yes");
    assert_eq!(
        report.outcome,
        ApkOutcome::Installed {
            version: version(Some(43), Some("4.3")),
            reinstall: false,
        }
    );
    assert_eq!(prompt.offers, vec![offer.clone()]);
    assert_eq!(
        sink.events(),
        vec![
            older_event.clone(),
            DeviceEvent::ApkInstalling {
                version: "4.3".to_string(),
                reinstall: false,
            },
            DeviceEvent::InstallResult {
                ok: true,
                last_line: "Success".to_string(),
            },
        ]
    );
    let calls = args_of(&fake);
    assert_eq!(calls.len(), 3);
    expect_args(&calls[2], &["-s", "SER", "install", &apk_text]);

    // Prompt answer No: decline, no install call.
    let (adb, fake) = fake_adb(replies());
    let mut prompt = FakePrompt::new(PromptOutcome::No);
    let sink = CollectingSink::new();
    let report = prepare_apk(
        &adb,
        "SER",
        &prep_policy(&apk, false),
        &mut prompt,
        &sink,
        &token,
    )
    .expect("no");
    assert_eq!(report.outcome, ApkOutcome::UpdateDeclined);
    assert_eq!(report.installed, Some(installed.clone()));
    assert_eq!(
        sink.events(),
        vec![older_event.clone(), DeviceEvent::ApkUpdateDeclined]
    );
    assert_eq!(args_of(&fake).len(), 2);
    assert_eq!(prompt.offers, vec![offer.clone()]);

    // Timed out with approve_on_timeout=false: declined.
    let (adb, _fake) = fake_adb(replies());
    let mut prompt = FakePrompt::new(PromptOutcome::TimedOut);
    let sink = CollectingSink::new();
    let report = prepare_apk(
        &adb,
        "SER",
        &prep_policy(&apk, false),
        &mut prompt,
        &sink,
        &token,
    )
    .expect("timed out");
    assert_eq!(report.outcome, ApkOutcome::UpdateDeclined);
    assert_eq!(
        sink.events(),
        vec![older_event.clone(), DeviceEvent::ApkUpdateDeclined]
    );

    // Timed out with approve_on_timeout=true: installs.
    let (adb, _fake) = fake_adb(replies());
    let mut prompt = FakePrompt::new(PromptOutcome::TimedOut);
    let sink = CollectingSink::new();
    let mut policy = prep_policy(&apk, false);
    policy.approve_on_timeout = true;
    let report =
        prepare_apk(&adb, "SER", &policy, &mut prompt, &sink, &token).expect("timed out approved");
    assert_eq!(
        report.outcome,
        ApkOutcome::Installed {
            version: version(Some(43), Some("4.3")),
            reinstall: false,
        }
    );
    assert_eq!(
        sink.events(),
        vec![
            older_event.clone(),
            DeviceEvent::ApkInstalling {
                version: "4.3".to_string(),
                reinstall: false,
            },
            DeviceEvent::InstallResult {
                ok: true,
                last_line: "Success".to_string(),
            },
        ]
    );

    // Prompt unavailable: PromptFailed, no install call.
    let (adb, fake) = fake_adb(replies());
    let mut prompt = FakePrompt::new(PromptOutcome::Unavailable);
    let sink = CollectingSink::new();
    let report = prepare_apk(
        &adb,
        "SER",
        &prep_policy(&apk, false),
        &mut prompt,
        &sink,
        &token,
    )
    .expect("prompt unavailable");
    assert_eq!(report.outcome, ApkOutcome::PromptFailed);
    assert_eq!(report.local, Some(version(Some(43), Some("4.3"))));
    assert_eq!(report.installed, Some(installed));
    assert_eq!(report.apk_path.as_deref(), Some(apk.as_path()));
    assert_eq!(
        sink.events(),
        vec![
            older_event,
            DeviceEvent::ApkPromptFailed {
                detail: "prompt unavailable".to_string(),
            },
        ]
    );
    assert_eq!(args_of(&fake).len(), 2);
}

#[test]
fn apk_install_apk_fallback_and_failure_reporting() {
    let dir = TempDir::new("apk-install");
    let apk = dir.write("app.apk", &manifest_zip(&version_manifest(42, "1.2.3")));
    let apk_text = apk.to_string_lossy().into_owned();
    let token = CancelToken::new();

    // UPDATE_INCOMPATIBLE triggers uninstall + one retry with -r.
    let (adb, fake) = fake_adb(vec![
        out(Some(1), "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]"),
        ok("Success\n"),
        ok("Success\n"),
    ]);
    let sink = CollectingSink::new();
    let result = install_apk(&adb, "SER", &apk, DEFAULT_PACKAGE, true, &token, &sink)
        .expect("fallback install");
    assert!(result.ok);
    assert!(result.used_incompatible_fallback);
    assert_eq!(result.code, Some(0));
    assert_eq!(result.output, "Success\n");
    assert_eq!(
        sink.events(),
        vec![DeviceEvent::InstallResult {
            ok: true,
            last_line: "Success".to_string(),
        }]
    );
    let calls = args_of(&fake);
    assert_eq!(calls.len(), 3);
    expect_args(&calls[0], &["-s", "SER", "install", "-r", &apk_text]);
    expect_args(&calls[1], &["-s", "SER", "uninstall", DEFAULT_PACKAGE]);
    expect_args(&calls[2], &["-s", "SER", "install", "-r", &apk_text]);
    let commands = fake.calls();
    assert_eq!(commands[0].timeout, Duration::from_secs(180));
    assert_eq!(commands[1].timeout, Duration::from_secs(90));
    assert_eq!(commands[2].timeout, Duration::from_secs(180));
    assert!(
        !commands[0].args.iter().any(|a| a == "shell"),
        "install must not go through host shell"
    );

    // Custom package is uninstalled on fallback.
    let (adb, fake) = fake_adb(vec![
        out(Some(1), "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]"),
        ok("Success"),
        out(Some(1), "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]"),
    ]);
    let sink = CollectingSink::new();
    let err = install_apk(&adb, "SER", &apk, "com.custom", false, &token, &sink)
        .expect_err("fallback retry failure is a DeviceFailure");
    assert_eq!(
        err.user,
        apk_install_failed("Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]")
    );
    assert_eq!(
        err.detail.as_deref(),
        Some("Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]")
    );
    assert_eq!(
        sink.events(),
        vec![DeviceEvent::InstallResult {
            ok: false,
            last_line: "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]".to_string(),
        }]
    );
    let calls = args_of(&fake);
    assert_eq!(calls.len(), 3);
    expect_args(&calls[1], &["-s", "SER", "uninstall", "com.custom"]);
    expect_args(&calls[2], &["-s", "SER", "install", &apk_text]);

    // Non-fallback failure without a known hint: apk_install_failed(output).
    let (adb, _fake) = fake_adb(vec![out(Some(1), "Failure [INSTALL_FAILED_OTHER]")]);
    let sink = CollectingSink::new();
    let err = install_apk(&adb, "SER", &apk, DEFAULT_PACKAGE, false, &token, &sink).unwrap_err();
    assert_eq!(
        err.user,
        apk_install_failed("Failure [INSTALL_FAILED_OTHER]")
    );
    assert_eq!(
        err.detail.as_deref(),
        Some("Failure [INSTALL_FAILED_OTHER]")
    );
    assert!(err.source.is_none());
    assert_eq!(
        err.diagnostic(),
        "device operation failed (detail: Failure [INSTALL_FAILED_OTHER])"
    );
    assert_eq!(
        sink.events(),
        vec![DeviceEvent::InstallResult {
            ok: false,
            last_line: "Failure [INSTALL_FAILED_OTHER]".to_string(),
        }]
    );

    // Failure with a known hint: localized hint user message + InstallHint event.
    let (adb, _fake) = fake_adb(vec![out(
        Some(1),
        "Performing Streamed Install\nFailure [INSTALL_FAILED_INSUFFICIENT_STORAGE]\n",
    )]);
    let sink = CollectingSink::new();
    let err = install_apk(&adb, "SER", &apk, DEFAULT_PACKAGE, false, &token, &sink).unwrap_err();
    let storage = install_hint_message(InstallHintKind::InsufficientStorage, Language::Zh)
        .expect("storage hint");
    assert_eq!(
        err.user,
        LocalizedMessage::new(
            format!("APK 安装失败：{}", storage.zh),
            format!("APK install failed: {}", storage.en),
        )
    );
    assert_eq!(
        err.detail.as_deref(),
        Some("Performing Streamed Install\nFailure [INSTALL_FAILED_INSUFFICIENT_STORAGE]")
    );
    assert_eq!(
        sink.events(),
        vec![
            DeviceEvent::InstallResult {
                ok: false,
                last_line: "Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE]".to_string(),
            },
            DeviceEvent::InstallHint { message: storage },
        ]
    );

    // Empty output failure: empty last line, empty reason, no detail.
    let (adb, _fake) = fake_adb(vec![out(Some(1), "")]);
    let sink = CollectingSink::new();
    let err = install_apk(&adb, "SER", &apk, DEFAULT_PACKAGE, false, &token, &sink).unwrap_err();
    assert_eq!(err.user, apk_install_failed(""));
    assert_eq!(err.detail, None);
    assert_eq!(err.diagnostic(), "device operation failed");
    assert_eq!(
        sink.events(),
        vec![DeviceEvent::InstallResult {
            ok: false,
            last_line: String::new(),
        }]
    );

    // Transport failures: cancelled vs. adb errors.
    let (adb, _fake) = fake_adb(vec![FakeReply::Adb("pipe broken".to_string())]);
    let sink = CollectingSink::new();
    let err = install_apk(&adb, "SER", &apk, DEFAULT_PACKAGE, false, &token, &sink).unwrap_err();
    assert_eq!(err.user, adb_no_answer("adb failed: pipe broken"));
    assert!(matches!(
        &err.source,
        Some(DxError::Adb { code: None, msg }) if msg == "pipe broken"
    ));
    assert_eq!(
        err.diagnostic(),
        "device operation failed: adb failed: pipe broken"
    );
    assert!(sink.events().is_empty());

    let (adb, _fake) = fake_adb(vec![FakeReply::Cancelled]);
    let sink = CollectingSink::new();
    let err = install_apk(&adb, "SER", &apk, DEFAULT_PACKAGE, false, &token, &sink).unwrap_err();
    assert_eq!(err.user, cancelled());
    assert!(matches!(err.source, Some(DxError::Cancelled)));
    assert!(sink.events().is_empty());

    // Fallback uninstall transport failure and retry transport failure.
    let (adb, _fake) = fake_adb(vec![
        out(Some(1), "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]"),
        FakeReply::Adb("uninstall broken".to_string()),
    ]);
    let err = install_apk(&adb, "SER", &apk, DEFAULT_PACKAGE, false, &token, &sink).unwrap_err();
    assert_eq!(err.user, adb_no_answer("adb failed: uninstall broken"));
    let (adb, _fake) = fake_adb(vec![
        out(Some(1), "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]"),
        ok("Success"),
        FakeReply::Timeout,
    ]);
    let err = install_apk(&adb, "SER", &apk, DEFAULT_PACKAGE, false, &token, &sink).unwrap_err();
    assert_eq!(
        err.user,
        adb_no_answer("adb timed out after 180000 ms: adb")
    );

    // Success classification requires exit code 0 AND the word Success.
    for (reply, expected) in [
        (out(None, "Success"), false),
        (out(Some(0), "success"), false),
        (out(Some(1), "Success"), false),
        (out(Some(0), "Post-install: Success"), true),
    ] {
        let (adb, _fake) = fake_adb(vec![reply]);
        let result = adb
            .install("SER", &apk, false, &token)
            .expect("low-level install classifies without raising");
        assert_eq!(result.ok, expected);
        assert!(!result.used_incompatible_fallback);
    }
}

#[test]
fn apk_adb_low_level_install_uninstall_and_queries() {
    let dir = TempDir::new("apk-adb-direct");
    let apk = dir.write("app.apk", &manifest_zip(&version_manifest(42, "1.2.3")));
    let apk_text = apk.to_string_lossy().into_owned();
    let token = CancelToken::new();

    // Adb::install always uninstalls DEFAULT_PACKAGE on fallback and sets -r when asked.
    let (adb, fake) = fake_adb(vec![
        out(Some(1), "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]"),
        ok("Success"),
        ok("Success"),
    ]);
    let result = adb
        .install("SER", &apk, true, &token)
        .expect("adb install fallback");
    assert!(result.ok && result.used_incompatible_fallback);
    let calls = args_of(&fake);
    expect_args(&calls[0], &["-s", "SER", "install", "-r", &apk_text]);
    expect_args(&calls[1], &["-s", "SER", "uninstall", DEFAULT_PACKAGE]);
    expect_args(&calls[2], &["-s", "SER", "install", "-r", &apk_text]);

    // Adb::uninstall returns (ok, output) and uses the 90s timeout.
    let (adb, fake) = fake_adb(vec![out(Some(0), "Success\n")]);
    assert_eq!(
        adb.uninstall("SER", "com.x", &token).expect("uninstall ok"),
        (true, "Success\n".to_string())
    );
    expect_args(&args_of(&fake)[0], &["-s", "SER", "uninstall", "com.x"]);
    assert_eq!(fake.calls()[0].timeout, Duration::from_secs(90));
    let (adb, _fake) = fake_adb(vec![out(Some(1), "Failure")]);
    assert_eq!(
        adb.uninstall("SER", "com.x", &token)
            .expect("uninstall fail"),
        (false, "Failure".to_string())
    );

    // Adb::is_installed checks the output marker and ignores the exit code.
    let (adb, fake) = fake_adb(vec![out(Some(1), "package:/data/app/x/base.apk\n")]);
    assert!(adb
        .is_installed("SER", "com.x", &token)
        .expect("is_installed"));
    expect_args(
        &args_of(&fake)[0],
        &["-s", "SER", "shell", "pm", "path", "com.x"],
    );
    assert_eq!(fake.calls()[0].timeout, Duration::from_secs(20));
    let (adb, _fake) = fake_adb(vec![out(Some(0), "")]);
    assert!(!adb
        .is_installed("SER", "com.x", &token)
        .expect("not installed"));

    // Adb::installed_version: rc != 0 -> default; otherwise parse dumpsys.
    let (adb, _fake) = fake_adb(vec![out(Some(1), "versionCode=7 versionName=7.0")]);
    assert_eq!(
        adb.installed_version("SER", "com.x", &token)
            .expect("installed_version rc"),
        ApkVersion::default()
    );
    let (adb, fake) = fake_adb(vec![ok("    versionCode=5\n    versionName=5.0\n")]);
    assert_eq!(
        adb.installed_version("SER", "com.x", &token)
            .expect("installed_version ok"),
        ApkVersion {
            code: Some(5),
            name: Some("5.0".to_string()),
        }
    );
    expect_args(
        &args_of(&fake)[0],
        &["-s", "SER", "shell", "dumpsys", "package", "com.x"],
    );
    assert_eq!(fake.calls()[0].timeout, Duration::from_secs(30));

    // uninstall_app is a thin delegation.
    let (adb, fake) = fake_adb(vec![ok("Success")]);
    assert_eq!(
        uninstall_app(&adb, "SER", "com.x", &token).expect("uninstall_app"),
        (true, "Success".to_string())
    );
    expect_args(&args_of(&fake)[0], &["-s", "SER", "uninstall", "com.x"]);
}

#[test]
fn apk_prepare_query_failures_and_default_lookup() {
    let dir = TempDir::new("apk-prep-errors");
    let apk = dir.write("app.apk", &manifest_zip(&version_manifest(42, "1.2.3")));
    let policy = prep_policy(&apk, false);
    let mut prompt = FakePrompt::new(PromptOutcome::No);
    let sink = CollectingSink::new();
    let token = CancelToken::new();

    // Transport error during pm path.
    let (adb, _fake) = fake_adb(vec![FakeReply::Adb("device offline".to_string())]);
    let err = prepare_apk(&adb, "SER", &policy, &mut prompt, &sink, &token).unwrap_err();
    assert_eq!(err.user, adb_no_answer("adb failed: device offline"));
    assert!(matches!(&err.source, Some(DxError::Adb { .. })));
    assert_eq!(
        err.diagnostic(),
        "device operation failed: adb failed: device offline"
    );
    assert!(sink.events().is_empty());

    // Cancelled transport during pm path.
    let (adb, _fake) = fake_adb(vec![FakeReply::Cancelled]);
    let err = prepare_apk(&adb, "SER", &policy, &mut prompt, &sink, &token).unwrap_err();
    assert_eq!(err.user, prepare_cancelled());
    assert!(matches!(err.source, Some(DxError::Cancelled)));
    assert!(sink.events().is_empty());

    // Transport error during installed_version.
    let (adb, _fake) = fake_adb(vec![
        ok("package:/data/app/base.apk"),
        FakeReply::Adb("dumpsys failed".to_string()),
    ]);
    let err = prepare_apk(&adb, "SER", &policy, &mut prompt, &sink, &token).unwrap_err();
    assert_eq!(err.user, adb_no_answer("adb failed: dumpsys failed"));
    assert!(matches!(&err.source, Some(DxError::Adb { .. })));

    // Cancelled during installed_version.
    let (adb, _fake) = fake_adb(vec![ok("package:/data/app/base.apk"), FakeReply::Cancelled]);
    let err = prepare_apk(&adb, "SER", &policy, &mut prompt, &sink, &token).unwrap_err();
    assert_eq!(err.user, prepare_cancelled());

    // Pre-cancelled token: FakeTransport sees the call and returns Cancelled without consuming.
    let cancelled_token = CancelToken::new();
    cancelled_token.cancel();
    let (adb, fake) = fake_adb(vec![ok("package:/data/app/base.apk")]);
    let err = prepare_apk(&adb, "SER", &policy, &mut prompt, &sink, &cancelled_token).unwrap_err();
    assert_eq!(err.user, prepare_cancelled());
    assert!(matches!(err.source, Some(DxError::Cancelled)));
    assert_eq!(fake.remaining(), 1);

    // Default lookup: <root>/dist/DroidExtend.apk wins over <root>/DroidExtend.apk.
    let root = TempDir::new("apk-prep-lookup");
    let dist_apk = root.write(
        "dist/DroidExtend.apk",
        &manifest_zip(&version_manifest(5, "5.0")),
    );
    root.write(
        "DroidExtend.apk",
        &manifest_zip(&version_manifest(6, "6.0")),
    );
    let default_policy = ApkPolicy::default();
    let (adb, fake) = fake_adb_in_root(root.path(), vec![ok(""), ok("Success\n")]);
    let sink = CollectingSink::new();
    let report =
        prepare_apk(&adb, "SER", &default_policy, &mut prompt, &sink, &token).expect("dist lookup");
    assert_eq!(report.apk_path.as_deref(), Some(dist_apk.as_path()));
    assert_eq!(
        report.outcome,
        ApkOutcome::Installed {
            version: version(Some(5), Some("5.0")),
            reinstall: false,
        }
    );
    let calls = args_of(&fake);
    assert_eq!(calls[1].len(), 4, "install argv: {:?}", calls[1]);
    expect_args(&calls[1][..3], &["-s", "SER", "install"]);
    assert_eq!(
        Path::new(&calls[1][3]),
        dist_apk.as_path(),
        "install apk path"
    );

    // No dist/ copy: falls back to <root>/DroidExtend.apk.
    fs::remove_file(&dist_apk).expect("remove dist apk");
    let fallback_apk = root.path().join("DroidExtend.apk");
    let (adb, _fake) = fake_adb_in_root(root.path(), vec![ok(""), ok("Success\n")]);
    let sink = CollectingSink::new();
    let report =
        prepare_apk(&adb, "SER", &default_policy, &mut prompt, &sink, &token).expect("root lookup");
    assert_eq!(report.apk_path.as_deref(), Some(fallback_apk.as_path()));
    assert_eq!(
        report.outcome,
        ApkOutcome::Installed {
            version: version(Some(6), Some("6.0")),
            reinstall: false,
        }
    );

    // Bundled dist oracle versions (from host/apkver.py on the same files).
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let main_apk = repo.join("dist/DroidExtend.apk");
    if main_apk.is_file() {
        let got = read_apk_version(&main_apk);
        assert_eq!(got.code, Some(92), "dist/DroidExtend.apk versionCode");
        assert_eq!(
            got.name.as_deref(),
            Some("3.5.0-beta.4"),
            "dist/DroidExtend.apk versionName"
        );
    }
    let unsigned_apk = repo.join("dist/DroidExtend-unsigned.apk");
    if unsigned_apk.is_file() {
        let got = read_apk_version(&unsigned_apk);
        assert_eq!(
            got.code,
            Some(9),
            "dist/DroidExtend-unsigned.apk versionCode"
        );
        assert_eq!(
            got.name.as_deref(),
            Some("1.5.1"),
            "dist/DroidExtend-unsigned.apk versionName"
        );
    }
}

// ===========================================================================
// Part F: adb reverse mappings and the full prepare pipeline
// ===========================================================================

#[test]
fn reverse_defaults_and_happy_path_order() {
    assert_eq!(
        DEFAULT_REVERSE_MAPPINGS,
        [
            ReverseMapping {
                remote: HOST_PORT,
                local: HOST_PORT,
            },
            ReverseMapping {
                remote: INPUT_PORT,
                local: INPUT_PORT,
            },
        ]
    );
    let token = CancelToken::new();
    let sink = CollectingSink::new();
    let (adb, fake) = fake_adb(vec![ok(""), ok(""), ok(""), ok("")]);
    let report =
        ensure_reverse(&adb, "SER", &DEFAULT_REVERSE_MAPPINGS, &sink, &token).expect("reverse ok");
    assert_eq!(report.attempts.len(), 2);
    assert_eq!(report.attempts[0].mapping, DEFAULT_REVERSE_MAPPINGS[0]);
    assert_eq!(report.attempts[0].remove_code, Some(0));
    assert_eq!(report.attempts[0].add_code, Some(0));
    assert_eq!(report.attempts[0].output, "");
    assert_eq!(report.attempts[1].mapping, DEFAULT_REVERSE_MAPPINGS[1]);
    assert_eq!(report.attempts[1].remove_code, Some(0));
    assert_eq!(report.attempts[1].add_code, Some(0));
    assert!(report.all_ok());
    assert_eq!(
        sink.events(),
        vec![
            DeviceEvent::ReverseAttempt {
                remote: 27183,
                local: 27183,
                rc: Some(0),
                touch: false,
            },
            DeviceEvent::ReverseAttempt {
                remote: 27184,
                local: 27184,
                rc: Some(0),
                touch: true,
            },
        ]
    );
    let calls = args_of(&fake);
    assert_eq!(calls.len(), 4);
    expect_args(
        &calls[0],
        &["-s", "SER", "reverse", "--remove", "tcp:27183"],
    );
    expect_args(
        &calls[1],
        &["-s", "SER", "reverse", "tcp:27183", "tcp:27183"],
    );
    expect_args(
        &calls[2],
        &["-s", "SER", "reverse", "--remove", "tcp:27184"],
    );
    expect_args(
        &calls[3],
        &["-s", "SER", "reverse", "tcp:27184", "tcp:27184"],
    );
    for call in &calls {
        assert!(
            !call.iter().any(|arg| arg == "--remove-all"),
            "--remove-all must never be invoked: {call:?}"
        );
        assert!(!call.iter().any(|arg| arg == "kill-server"));
    }
    let commands = fake.calls();
    assert_eq!(commands[0].timeout, Duration::from_secs(15));
    assert_eq!(commands[1].timeout, Duration::from_secs(20));
    assert_eq!(commands[2].timeout, Duration::from_secs(15));
    assert_eq!(commands[3].timeout, Duration::from_secs(20));
    // The reverse mapping never goes through a host shell.
    assert!(!calls[0].iter().any(|arg| arg == "shell"));
}

#[test]
fn reverse_ensure_continues_after_failure_and_custom_mappings() {
    let token = CancelToken::new();
    let sink = CollectingSink::new();
    let (adb, _fake) = fake_adb(vec![
        out(Some(1), "not found"),
        out(Some(1), "cannot bind tcp:27183\n"),
        out(Some(1), ""),
        out(Some(0), "27184"),
    ]);
    let report = ensure_reverse(&adb, "SER", &DEFAULT_REVERSE_MAPPINGS, &sink, &token)
        .expect("failure continues");
    assert_eq!(report.attempts.len(), 2);
    assert_eq!(report.attempts[0].remove_code, Some(1));
    assert_eq!(report.attempts[0].add_code, Some(1));
    assert_eq!(report.attempts[0].output, "cannot bind tcp:27183\n");
    assert_eq!(report.attempts[1].remove_code, Some(1));
    assert_eq!(report.attempts[1].add_code, Some(0));
    assert_eq!(report.attempts[1].output, "27184");
    assert!(!report.all_ok());
    assert_eq!(
        sink.events(),
        vec![
            DeviceEvent::ReverseAttempt {
                remote: 27183,
                local: 27183,
                rc: Some(1),
                touch: false,
            },
            DeviceEvent::ReverseFailed {
                remote: 27183,
                output: "cannot bind tcp:27183\n".to_string(),
                touch: false,
            },
            DeviceEvent::ReverseAttempt {
                remote: 27184,
                local: 27184,
                rc: Some(0),
                touch: true,
            },
        ]
    );

    // Custom ports: touch is true for remote 27184 or for the second mapping
    // when its remote is not 27183 (legacy host-then-touch order).
    let custom = [
        ReverseMapping {
            remote: 30000,
            local: 30001,
        },
        ReverseMapping {
            remote: 30002,
            local: 30003,
        },
    ];
    let sink = CollectingSink::new();
    let (adb, fake) = fake_adb(vec![ok(""), ok(""), ok(""), ok("")]);
    let report = ensure_reverse(&adb, "SER", &custom, &sink, &token).expect("custom");
    assert!(report.all_ok());
    assert_eq!(report.attempts[0].mapping, custom[0]);
    assert_eq!(report.attempts[1].mapping, custom[1]);
    assert_eq!(
        sink.events(),
        vec![
            DeviceEvent::ReverseAttempt {
                remote: 30000,
                local: 30001,
                rc: Some(0),
                touch: false,
            },
            DeviceEvent::ReverseAttempt {
                remote: 30002,
                local: 30003,
                rc: Some(0),
                touch: true,
            },
        ]
    );
    let calls = args_of(&fake);
    expect_args(
        &calls[0],
        &["-s", "SER", "reverse", "--remove", "tcp:30000"],
    );
    expect_args(
        &calls[1],
        &["-s", "SER", "reverse", "tcp:30000", "tcp:30001"],
    );
    expect_args(
        &calls[2],
        &["-s", "SER", "reverse", "--remove", "tcp:30002"],
    );
    expect_args(
        &calls[3],
        &["-s", "SER", "reverse", "tcp:30002", "tcp:30003"],
    );

    // A second mapping on the default host port is not the touch channel.
    let odd = [
        ReverseMapping {
            remote: 30000,
            local: 30001,
        },
        ReverseMapping {
            remote: HOST_PORT,
            local: HOST_PORT,
        },
    ];
    let sink = CollectingSink::new();
    let (adb, _fake) = fake_adb(vec![ok(""), ok(""), ok(""), ok("")]);
    ensure_reverse(&adb, "SER", &odd, &sink, &token).expect("odd mappings");
    assert_eq!(
        sink.events(),
        vec![
            DeviceEvent::ReverseAttempt {
                remote: 30000,
                local: 30001,
                rc: Some(0),
                touch: false,
            },
            DeviceEvent::ReverseAttempt {
                remote: 27183,
                local: 27183,
                rc: Some(0),
                touch: false,
            },
        ]
    );

    // Empty mapping list: trivially ok, no calls, no events.
    let sink = CollectingSink::new();
    let (adb, fake) = fake_adb(Vec::new());
    let report = ensure_reverse(&adb, "SER", &[], &sink, &token).expect("empty mappings");
    assert!(report.attempts.is_empty());
    assert!(report.all_ok());
    assert!(fake.call_args().is_empty());
    assert!(sink.events().is_empty());
}

#[test]
fn reverse_transport_errors_cancel_validation_and_remove_own() {
    let token = CancelToken::new();

    // Transport error during --remove: event + error, no attempt.
    let sink = CollectingSink::new();
    let (adb, _fake) = fake_adb(vec![FakeReply::Adb("pipe broken".to_string())]);
    let err = ensure_reverse(&adb, "SER", &DEFAULT_REVERSE_MAPPINGS, &sink, &token).unwrap_err();
    assert!(matches!(&err, DxError::Adb { code: None, msg } if msg == "pipe broken"));
    assert_eq!(
        sink.events(),
        vec![DeviceEvent::ReverseTransportError {
            message: "adb failed: pipe broken".to_string(),
        }]
    );

    // Transport error during the add call.
    let sink = CollectingSink::new();
    let (adb, _fake) = fake_adb(vec![ok(""), FakeReply::Timeout]);
    let err = ensure_reverse(&adb, "SER", &DEFAULT_REVERSE_MAPPINGS, &sink, &token).unwrap_err();
    assert!(matches!(&err, DxError::Timeout { .. }));
    assert_eq!(
        sink.events(),
        vec![DeviceEvent::ReverseTransportError {
            message: "adb timed out after 20000 ms: adb".to_string(),
        }]
    );

    // Cancellation stays silent and returns DxError::Cancelled.
    let sink = CollectingSink::new();
    let (adb, _fake) = fake_adb(vec![FakeReply::Cancelled]);
    let err = ensure_reverse(&adb, "SER", &DEFAULT_REVERSE_MAPPINGS, &sink, &token).unwrap_err();
    assert!(matches!(err, DxError::Cancelled));
    assert!(sink.events().is_empty());

    // Pre-cancelled token: no calls at all.
    let pre = CancelToken::new();
    pre.cancel();
    let sink = CollectingSink::new();
    let (adb, fake) = fake_adb(Vec::new());
    let err = ensure_reverse(&adb, "SER", &DEFAULT_REVERSE_MAPPINGS, &sink, &pre).unwrap_err();
    assert!(matches!(err, DxError::Cancelled));
    assert!(fake.call_args().is_empty());
    assert!(sink.events().is_empty());

    // Blank serial is rejected before any adb call.
    let sink = CollectingSink::new();
    let (adb, fake) = fake_adb(Vec::new());
    let err = ensure_reverse(&adb, "  ", &DEFAULT_REVERSE_MAPPINGS, &sink, &token).unwrap_err();
    assert!(matches!(&err, DxError::InvalidInput(m) if m == "serial must not be empty"));
    assert!(fake.call_args().is_empty());

    // remove_own_reverse: exactly the two own ports, rc ignored, no events.
    let sink = CollectingSink::new();
    let (adb, fake) = fake_adb(vec![
        out(Some(0), ""),
        out(Some(1), "error: no such remote"),
    ]);
    remove_own_reverse(&adb, "SER", &sink, &token).expect("remove own");
    let calls = args_of(&fake);
    assert_eq!(calls.len(), 2);
    expect_args(
        &calls[0],
        &["-s", "SER", "reverse", "--remove", "tcp:27183"],
    );
    expect_args(
        &calls[1],
        &["-s", "SER", "reverse", "--remove", "tcp:27184"],
    );
    assert!(sink.events().is_empty());
    for call in &fake.calls() {
        assert_eq!(call.timeout, Duration::from_secs(15));
    }
    let calls = args_of(&fake);
    for call in &calls {
        assert!(!call.iter().any(|a| a == "--remove-all"));
    }

    // remove_own_reverse transport failure emits the error event and returns Err.
    let sink = CollectingSink::new();
    let (adb, _fake) = fake_adb(vec![FakeReply::Adb("gone".to_string())]);
    let err = remove_own_reverse(&adb, "SER", &sink, &token).unwrap_err();
    assert!(matches!(&err, DxError::Adb { .. }));
    assert_eq!(
        sink.events(),
        vec![DeviceEvent::ReverseTransportError {
            message: "adb failed: gone".to_string(),
        }]
    );

    // remove_own_reverse cancellation and validation.
    let sink = CollectingSink::new();
    let (adb, fake) = fake_adb(Vec::new());
    assert!(matches!(
        remove_own_reverse(&adb, "SER", &sink, &pre).unwrap_err(),
        DxError::Cancelled
    ));
    assert!(fake.call_args().is_empty());
    assert!(matches!(
        remove_own_reverse(&adb, "", &sink, &token).unwrap_err(),
        DxError::InvalidInput(_)
    ));
}

#[derive(Clone)]
struct TimedTransport {
    state: Arc<std::sync::Mutex<TimedState>>,
}

struct TimedState {
    replies: Vec<(Option<i32>, String)>,
    calls: Vec<(Vec<String>, Instant)>,
}

impl TimedTransport {
    fn new(replies: Vec<(Option<i32>, &str)>) -> Self {
        Self {
            state: Arc::new(std::sync::Mutex::new(TimedState {
                replies: replies
                    .into_iter()
                    .map(|(code, text)| (code, text.to_string()))
                    .collect(),
                calls: Vec::new(),
            })),
        }
    }

    fn calls(&self) -> Vec<(Vec<String>, Instant)> {
        let state = self.state.lock().expect("timed transport lock");
        state.calls.clone()
    }

    fn next_reply(&self, _cmd: &AdbCommand) -> (Option<i32>, String) {
        let mut state = self.state.lock().expect("timed transport lock");
        if state.replies.is_empty() {
            (Some(0), String::new())
        } else {
            state.replies.remove(0)
        }
    }
}

impl AdbTransport for TimedTransport {
    fn run(&self, cmd: &AdbCommand, cancel: &CancelToken) -> Result<AdbOutput, DxError> {
        if cancel.is_cancelled() {
            return Err(DxError::cancelled());
        }
        let args: Vec<String> = cmd
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        {
            let mut state = self.state.lock().expect("timed transport lock");
            state.calls.push((args, Instant::now()));
        }
        let (code, text) = self.next_reply(cmd);
        Ok(AdbOutput { code, text })
    }
}

#[test]
fn prepare_full_flow_order_events_and_launch() {
    let dir = TempDir::new("prepare-full");
    let apk = dir.write("app.apk", &manifest_zip(&version_manifest(43, "4.3")));
    let apk_text = apk.to_string_lossy().into_owned();
    let token = CancelToken::new();
    let sink = CollectingSink::new();
    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let start_output = "Starting: Intent { cmp=com.droidextend/.MainActivity }\n";
    let (adb, fake) = fake_adb(vec![
        ok(""),
        ok(""),
        ok(""),
        ok(""),
        ok("package:/data/app/com.droidextend-1/base.apk\n"),
        ok("    versionCode=42\n    versionName=4.2\n"),
        ok("Performing Streamed Install\nSuccess\n"),
        ok("force-stopped"),
        ok(start_output),
    ]);
    let options = PrepareOptions {
        apk: Some(apk.clone()),
        ..PrepareOptions::default()
    };
    assert_eq!(options.host_port, 27183);
    assert_eq!(options.touch_port, 27184);
    assert!(!options.reinstall);
    assert!(options.auto_launch);
    assert_eq!(options.package, DEFAULT_PACKAGE);
    assert_eq!(options.component, DEFAULT_COMPONENT);
    assert!(!options.approve_on_timeout);
    let outcome =
        prepare_device(&adb, "SER", &options, &mut prompt, &sink, &token).expect("prepare full");
    assert_eq!(outcome.serial, "SER");
    assert_eq!(outcome.reverse.attempts.len(), 2);
    assert!(outcome.reverse.all_ok());
    assert_eq!(
        outcome.apk.outcome,
        ApkOutcome::Installed {
            version: ApkVersion {
                code: Some(43),
                name: Some("4.3".to_string()),
            },
            reinstall: false,
        }
    );
    assert_eq!(outcome.apk.local, Some(version(Some(43), Some("4.3"))));
    assert_eq!(outcome.apk.installed, Some(version(Some(42), Some("4.2"))));
    assert_eq!(outcome.apk.apk_path.as_deref(), Some(apk.as_path()));
    let launch = outcome.launch.expect("launch report");
    assert_eq!(launch.force_stop_code, Some(0));
    assert_eq!(launch.start_code, Some(0));
    assert_eq!(launch.start_output, start_output);
    assert!(launch.launched);
    assert_eq!(prompt.offers.len(), 1);
    assert_eq!(
        sink.events(),
        vec![
            DeviceEvent::ReverseAttempt {
                remote: 27183,
                local: 27183,
                rc: Some(0),
                touch: false,
            },
            DeviceEvent::ReverseAttempt {
                remote: 27184,
                local: 27184,
                rc: Some(0),
                touch: true,
            },
            DeviceEvent::ApkOlder {
                installed_code: 42,
                installed_name: Some("4.2".to_string()),
                local_code: 43,
                local_name: Some("4.3".to_string()),
            },
            DeviceEvent::ApkInstalling {
                version: "4.3".to_string(),
                reinstall: false,
            },
            DeviceEvent::InstallResult {
                ok: true,
                last_line: "Success".to_string(),
            },
            DeviceEvent::AppForceStop { code: Some(0) },
            DeviceEvent::AppLaunched {
                code: Some(0),
                output: start_output.to_string(),
            },
        ]
    );
    let calls = args_of(&fake);
    assert_eq!(calls.len(), 9);
    expect_args(
        &calls[4],
        &["-s", "SER", "shell", "pm", "path", DEFAULT_PACKAGE],
    );
    expect_args(
        &calls[5],
        &["-s", "SER", "shell", "dumpsys", "package", DEFAULT_PACKAGE],
    );
    expect_args(&calls[6], &["-s", "SER", "install", &apk_text]);
    expect_args(
        &calls[7],
        &["-s", "SER", "shell", "am", "force-stop", DEFAULT_PACKAGE],
    );
    expect_args(
        &calls[8],
        &[
            "-s",
            "SER",
            "shell",
            "am",
            "start",
            "-n",
            DEFAULT_COMPONENT,
            "--es",
            "dd_link",
            "usb",
        ],
    );
    let commands = fake.calls();
    assert_eq!(commands[7].timeout, Duration::from_secs(20));
    assert_eq!(commands[8].timeout, Duration::from_secs(25));
}

#[test]
fn prepare_launch_delay_cancel_and_disable() {
    // Missing APK means no APK adb calls: reverse (4) + force-stop + start.
    let root = TempDir::new("prepare-delay");
    let transport = TimedTransport::new(vec![
        (Some(0), ""),
        (Some(0), ""),
        (Some(0), ""),
        (Some(0), ""),
        (Some(0), ""),
        (Some(0), "Starting: Intent\n"),
    ]);
    let adb = Adb::with_transport(Arc::new(transport.clone()), test_adb_path(), {
        let mut config = test_config();
        config.root = root.path().to_path_buf();
        config
    });
    let token = CancelToken::new();
    let sink = CollectingSink::new();
    let mut prompt = FakePrompt::new(PromptOutcome::No);
    let options = PrepareOptions::default();
    let outcome = prepare_device(&adb, "SER", &options, &mut prompt, &sink, &token)
        .expect("prepare launch delay");
    let calls = transport.calls();
    assert_eq!(calls.len(), 6);
    assert_eq!(
        calls[4].0,
        vec!["-s", "SER", "shell", "am", "force-stop", DEFAULT_PACKAGE]
    );
    assert_eq!(
        calls[5].0,
        vec![
            "-s",
            "SER",
            "shell",
            "am",
            "start",
            "-n",
            DEFAULT_COMPONENT,
            "--es",
            "dd_link",
            "usb"
        ]
    );
    let delay = calls[5].1.saturating_duration_since(calls[4].1);
    assert!(
        delay >= Duration::from_millis(280),
        "force-stop/start delay was {delay:?}, expected >= 300ms"
    );
    assert_eq!(outcome.apk.outcome, ApkOutcome::NoApkFile);
    let launch = outcome.launch.expect("launch report");
    assert_eq!(launch.start_output, "Starting: Intent\n");
    assert!(launch.launched);
    assert_eq!(
        sink.events(),
        vec![
            DeviceEvent::ReverseAttempt {
                remote: 27183,
                local: 27183,
                rc: Some(0),
                touch: false,
            },
            DeviceEvent::ReverseAttempt {
                remote: 27184,
                local: 27184,
                rc: Some(0),
                touch: true,
            },
            DeviceEvent::ApkFileMissing,
            DeviceEvent::AppForceStop { code: Some(0) },
            DeviceEvent::AppLaunched {
                code: Some(0),
                output: "Starting: Intent\n".to_string(),
            },
        ]
    );

    // Cancellation during the 300ms launch delay stops before `am start`.
    let root = TempDir::new("prepare-delay-cancel");
    let transport = TimedTransport::new(vec![
        (Some(0), ""),
        (Some(0), ""),
        (Some(0), ""),
        (Some(0), ""),
        (Some(0), ""),
        (Some(0), "Starting: Intent\n"),
    ]);
    let adb = Adb::with_transport(Arc::new(transport.clone()), test_adb_path(), {
        let mut config = test_config();
        config.root = root.path().to_path_buf();
        config
    });
    let token = CancelToken::new();
    let canceller = token.clone();
    let handle = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        canceller.cancel();
    });
    let sink = CollectingSink::new();
    let started = Instant::now();
    let err = prepare_device(&adb, "SER", &options, &mut prompt, &sink, &token)
        .expect_err("cancel during delay");
    let elapsed = started.elapsed();
    handle.join().expect("cancel thread");
    assert_eq!(err.user, prepare_cancelled());
    assert!(matches!(err.source, Some(DxError::Cancelled)));
    assert!(
        elapsed >= Duration::from_millis(80),
        "cancel fired too early: {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_millis(295),
        "cancel should interrupt the 300ms delay, took {elapsed:?}"
    );
    let calls = transport.calls();
    assert_eq!(calls.len(), 5, "am start must not run after cancellation");
    assert_eq!(
        sink.events(),
        vec![
            DeviceEvent::ReverseAttempt {
                remote: 27183,
                local: 27183,
                rc: Some(0),
                touch: false,
            },
            DeviceEvent::ReverseAttempt {
                remote: 27184,
                local: 27184,
                rc: Some(0),
                touch: true,
            },
            DeviceEvent::ApkFileMissing,
            DeviceEvent::AppForceStop { code: Some(0) },
        ]
    );

    // auto_launch=false skips force-stop and start entirely.
    let dir = TempDir::new("prepare-nolaunch");
    let token = CancelToken::new();
    let sink = CollectingSink::new();
    let mut prompt = FakePrompt::new(PromptOutcome::No);
    let (adb, fake) = fake_adb(vec![ok(""), ok(""), ok(""), ok("")]);
    let options = PrepareOptions {
        auto_launch: false,
        apk: Some(dir.path().join("missing.apk")),
        ..PrepareOptions::default()
    };
    let outcome =
        prepare_device(&adb, "SER", &options, &mut prompt, &sink, &token).expect("no launch");
    assert!(outcome.launch.is_none());
    assert_eq!(outcome.apk.outcome, ApkOutcome::NoApkFile);
    assert_eq!(args_of(&fake).len(), 4);
    assert_eq!(
        sink.events(),
        vec![
            DeviceEvent::ReverseAttempt {
                remote: 27183,
                local: 27183,
                rc: Some(0),
                touch: false,
            },
            DeviceEvent::ReverseAttempt {
                remote: 27184,
                local: 27184,
                rc: Some(0),
                touch: true,
            },
            DeviceEvent::ApkFileMissing,
        ]
    );
}

#[test]
fn prepare_failures_cancel_validation_and_launch_exit_codes() {
    let dir = TempDir::new("prepare-errors");
    let token = CancelToken::new();

    // Install failure stops the pipeline before the launch step.
    let apk = dir.write("app.apk", &manifest_zip(&version_manifest(7, "0.7")));
    let (adb, fake) = fake_adb(vec![
        ok(""),
        ok(""),
        ok(""),
        ok(""),
        ok(""),
        out(Some(1), "Failure [INSTALL_FAILED_OTHER]"),
    ]);
    let sink = CollectingSink::new();
    let mut prompt = FakePrompt::new(PromptOutcome::No);
    let options = PrepareOptions {
        apk: Some(apk),
        ..PrepareOptions::default()
    };
    let err = prepare_device(&adb, "SER", &options, &mut prompt, &sink, &token)
        .expect_err("install failure");
    assert_eq!(
        err.user,
        apk_install_failed("Failure [INSTALL_FAILED_OTHER]")
    );
    assert_eq!(
        sink.events(),
        vec![
            DeviceEvent::ReverseAttempt {
                remote: 27183,
                local: 27183,
                rc: Some(0),
                touch: false,
            },
            DeviceEvent::ReverseAttempt {
                remote: 27184,
                local: 27184,
                rc: Some(0),
                touch: true,
            },
            DeviceEvent::ApkInstallingMissing {
                version: "0.7".to_string(),
            },
            DeviceEvent::InstallResult {
                ok: false,
                last_line: "Failure [INSTALL_FAILED_OTHER]".to_string(),
            },
        ]
    );
    assert_eq!(
        args_of(&fake).len(),
        6,
        "launch must not run after an install failure"
    );

    // Reverse transport failure: reverse_transport_failed user message + source.
    let (adb, _fake) = fake_adb(vec![FakeReply::Adb("pipe broken".to_string())]);
    let sink = CollectingSink::new();
    let err = prepare_device(
        &adb,
        "SER",
        &PrepareOptions::default(),
        &mut prompt,
        &sink,
        &token,
    )
    .expect_err("reverse transport failure");
    assert_eq!(
        err.user,
        reverse_transport_failed("adb failed: pipe broken")
    );
    assert!(matches!(&err.source, Some(DxError::Adb { .. })));
    assert_eq!(
        sink.events(),
        vec![DeviceEvent::ReverseTransportError {
            message: "adb failed: pipe broken".to_string(),
        }]
    );

    // Launch transport failure (force-stop): adb_no_answer user message.
    let root = TempDir::new("prepare-launch-err");
    let (adb, _fake) = fake_adb_in_root(
        root.path(),
        vec![
            ok(""),
            ok(""),
            ok(""),
            ok(""),
            FakeReply::Adb("force-stop broke".to_string()),
        ],
    );
    let sink = CollectingSink::new();
    let mut prompt = FakePrompt::new(PromptOutcome::No);
    let err = prepare_device(
        &adb,
        "SER",
        &PrepareOptions::default(),
        &mut prompt,
        &sink,
        &token,
    )
    .expect_err("force-stop transport failure");
    assert_eq!(err.user, adb_no_answer("adb failed: force-stop broke"));
    assert!(matches!(&err.source, Some(DxError::Adb { .. })));

    // Launch transport failure (am start).
    let (adb, _fake) = fake_adb_in_root(
        root.path(),
        vec![
            ok(""),
            ok(""),
            ok(""),
            ok(""),
            ok(""),
            FakeReply::Adb("start broke".to_string()),
        ],
    );
    let sink = CollectingSink::new();
    let err = prepare_device(
        &adb,
        "SER",
        &PrepareOptions::default(),
        &mut prompt,
        &sink,
        &token,
    )
    .expect_err("start transport failure");
    assert_eq!(err.user, adb_no_answer("adb failed: start broke"));

    // Non-zero force-stop and start exit codes are not errors.
    let (adb, _fake) = fake_adb_in_root(
        root.path(),
        vec![
            ok(""),
            ok(""),
            ok(""),
            ok(""),
            out(Some(1), "error: no such process"),
            out(Some(1), "Error: Activity not started"),
        ],
    );
    let sink = CollectingSink::new();
    let outcome = prepare_device(
        &adb,
        "SER",
        &PrepareOptions::default(),
        &mut prompt,
        &sink,
        &token,
    )
    .expect("launch exit codes are logged only");
    let launch = outcome.launch.expect("launch report");
    assert_eq!(launch.force_stop_code, Some(1));
    assert_eq!(launch.start_code, Some(1));
    assert_eq!(launch.start_output, "Error: Activity not started");
    assert!(!launch.launched);
    assert_eq!(
        sink.events(),
        vec![
            DeviceEvent::ReverseAttempt {
                remote: 27183,
                local: 27183,
                rc: Some(0),
                touch: false,
            },
            DeviceEvent::ReverseAttempt {
                remote: 27184,
                local: 27184,
                rc: Some(0),
                touch: true,
            },
            DeviceEvent::ApkFileMissing,
            DeviceEvent::AppForceStop { code: Some(1) },
            DeviceEvent::AppLaunched {
                code: Some(1),
                output: "Error: Activity not started".to_string(),
            },
        ]
    );

    // Declined APK update still launches the phone app.
    let root = TempDir::new("prepare-declined-launch");
    let local_apk = root.write(
        "dist/DroidExtend.apk",
        &manifest_zip(&version_manifest(43, "4.3")),
    );
    let (adb, fake) = fake_adb_in_root(
        root.path(),
        vec![
            ok(""),
            ok(""),
            ok(""),
            ok(""),
            ok("package:/data/app/base.apk"),
            ok("versionCode=42\nversionName=4.2\n"),
            ok(""),
            ok("Starting: Intent\n"),
        ],
    );
    let sink = CollectingSink::new();
    let mut prompt = FakePrompt::new(PromptOutcome::No);
    let outcome = prepare_device(
        &adb,
        "SER",
        &PrepareOptions::default(),
        &mut prompt,
        &sink,
        &token,
    )
    .expect("declined still launches");
    assert_eq!(outcome.apk.apk_path.as_deref(), Some(local_apk.as_path()));
    assert_eq!(outcome.apk.outcome, ApkOutcome::UpdateDeclined);
    let launch = outcome.launch.expect("launch report");
    assert!(launch.launched);
    assert_eq!(args_of(&fake).len(), 8);

    // Cancelled token before starting: no adb calls.
    let pre = CancelToken::new();
    pre.cancel();
    let sink = CollectingSink::new();
    let (adb, fake) = fake_adb(Vec::new());
    let err = prepare_device(
        &adb,
        "SER",
        &PrepareOptions::default(),
        &mut prompt,
        &sink,
        &pre,
    )
    .expect_err("pre-cancelled");
    assert_eq!(err.user, prepare_cancelled());
    assert!(matches!(err.source, Some(DxError::Cancelled)));
    assert!(fake.call_args().is_empty());
    assert!(sink.events().is_empty());

    // Blank serial: localized user message and InvalidInput source, no calls.
    let sink = CollectingSink::new();
    let (adb, fake) = fake_adb(Vec::new());
    let err = prepare_device(
        &adb,
        "   ",
        &PrepareOptions::default(),
        &mut prompt,
        &sink,
        &token,
    )
    .expect_err("blank serial");
    assert_msg(
        &err.user,
        "没有指定设备序列号",
        "no device serial specified",
    );
    assert!(
        matches!(&err.source, Some(DxError::InvalidInput(m)) if m == "serial must not be empty")
    );
    assert!(fake.call_args().is_empty());
}

// ---------------------------------------------------------------------------
// Part G: connection diagnostics (parsers, legacy line order, cancellation)
// ---------------------------------------------------------------------------

fn info(text: &str) -> DiagnosticLine {
    DiagnosticLine {
        level: DiagnosticLevel::Info,
        text: text.to_string(),
    }
}

fn error_line(text: &str) -> DiagnosticLine {
    DiagnosticLine {
        level: DiagnosticLevel::Error,
        text: text.to_string(),
    }
}

struct CancelOnScript {
    at: usize,
    token: CancelToken,
    calls: Mutex<Vec<String>>,
}

impl CancelOnScript {
    fn new(at: usize) -> (Self, CancelToken) {
        let token = CancelToken::new();
        let runner = Self {
            at,
            token: token.clone(),
            calls: Mutex::new(Vec::new()),
        };
        (runner, token)
    }
}

impl ScriptRunner for CancelOnScript {
    fn run_script(
        &self,
        script: &str,
        _timeout: Duration,
        _cancel: &CancelToken,
    ) -> dx_core::Result<String> {
        let mut calls = self.calls.lock().expect("lock calls");
        calls.push(script.to_string());
        if calls.len() == self.at {
            self.token.cancel();
            return Err(DxError::cancelled());
        }
        Ok(String::new())
    }
}

struct CancelledErrorRunner {
    calls: Mutex<usize>,
}

impl ScriptRunner for CancelledErrorRunner {
    fn run_script(
        &self,
        _script: &str,
        _timeout: Duration,
        _cancel: &CancelToken,
    ) -> dx_core::Result<String> {
        let mut calls = self.calls.lock().expect("lock calls");
        *calls += 1;
        Err(DxError::cancelled())
    }
}

fn missing_adb_config(root: &Path) -> AdbConfig {
    AdbConfig {
        adb_path: None,
        root: root.to_path_buf(),
        path_env: Some(OsString::new()),
        temp_dir: None,
        capture_dir: None,
        default_timeout: Duration::from_secs(20),
    }
}

fn missing_adb_error_line(root: &Path) -> DiagnosticLine {
    error_line(&format!(
        "  adb 不可用：adb failed: adb not found (checked tools/platform-tools/adb.exe, PATH, tools/sdk/platform-tools/adb.exe under {})",
        root.display()
    ))
}

const CHARGE_ONLY_HINT: &str = "没有检测到手机。最常见的原因是手机插上后停在「仅充电」模式：下拉通知栏，把「USB 用途」改成「传输文件 / MTP」，adb 才能看到它。";

const HDC_CONFLICT_PREFIX: &str = "检测到华为的 hdc（";
const HDC_CONFLICT_SUFFIX: &str = "），并且端口 8710 被占：hdc 会把设备从 adb 手里抢走，插着线也看不到手机。先退出 DevEco Studio / 华为电脑管家 / HiSuite，结束 hdc 进程，再重新插拔数据线。";

fn hdc_conflict_text(who: &str) -> String {
    format!("{HDC_CONFLICT_PREFIX}{who}{HDC_CONFLICT_SUFFIX}")
}

#[test]
fn diag_parse_port_listeners_table() {
    let text = concat!(
        "27183|1234|adb\r\n",
        "27184|55|\r\n",
        "\n",
        "abc|1|x\n",
        "27183|1\n",
        "27183|1|x|y\n",
        "27183 |9|trimmed-name\n",
        "70000|1|overflow\n",
        "0|7|zero\r",
        "27183|2|later\n",
        " 27184 | 66 | spaced 名 \n",
        "27185|88|终端.exe\n",
    );
    let map = parse_port_listeners(text);
    assert_eq!(map.get(&0).map(String::as_str), Some("zero (pid 7)"));
    assert_eq!(map.get(&27183).map(String::as_str), Some("later (pid 2)"));
    assert_eq!(map.get(&27184).map(String::as_str), Some("? (pid 55)"));
    assert_eq!(
        map.get(&27185).map(String::as_str),
        Some("终端.exe (pid 88)")
    );
    assert_eq!(map.len(), 4, "unexpected ports: {map:?}");
    assert!(parse_port_listeners("").is_empty());
    assert!(parse_port_listeners("27183|1|a").contains_key(&27183));
}

#[test]
fn diag_parse_hdc_processes_table() {
    let text = "hdc|111\nhdb|22\r\nbad\n|x\nx|1|2\n hdc | 9 \n";
    assert_eq!(
        parse_hdc_processes(text),
        vec!["hdc (pid 111)", "hdb (pid 22)", "hdc  (pid  9)"]
    );
    assert!(parse_hdc_processes("").is_empty());
}

#[test]
fn diag_parse_problem_devices_and_android_filter() {
    let text = concat!(
        "Error|Android|Android Composite ADB Interface\r\n",
        "OK|Net|Realtek PCIe GbE Family Controller\n",
        "Error|USB|USB Composite Device\n",
        "Error|HID|HID Phone\n",
        "Error|Unknown|未知设备\n",
        "Error|USB|Portable_phone\n",
        "Error|USB|MyPhone\n",
        "Error||MissingClass\n",
        "Error|A|B|C\n",
        "|X|EmptyStatus\n",
        "Error|USB|USB phone\n",
        "Error|USB|Unknown Device\n",
        "Error|USB|手机phone设备\n",
    );
    let rows = parse_problem_devices(text);
    assert_eq!(rows.len(), 11, "rows: {rows:?}");
    assert_eq!(
        rows[7],
        (
            "Error".to_string(),
            String::new(),
            "MissingClass".to_string()
        )
    );
    let matched = android_problem_devices(text);
    let names: Vec<&str> = matched.iter().map(|row| row.2.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "Android Composite ADB Interface",
            "USB Composite Device",
            "HID Phone",
            "未知设备",
            "USB phone",
            "Unknown Device",
        ]
    );
    assert_eq!(matched[0].0, "Error");
    assert_eq!(matched[0].1, "Android");
    assert!(android_problem_devices("OK|USB|Realtek USB GbE\n").is_empty());
}

#[test]
fn diag_script_constants_and_port_query() {
    assert!(PROBLEM_DEVICES_SCRIPT.contains("Get-PnpDevice -PresentOnly"));
    assert!(PROBLEM_DEVICES_SCRIPT.contains("$_.Status -ne 'OK'"));
    assert!(PROBLEM_DEVICES_SCRIPT.contains("$($_.FriendlyName)"));
    assert!(HDC_PROCESSES_SCRIPT.contains("Get-Process"));
    assert!(HDC_PROCESSES_SCRIPT.contains("^(hdc|hdb)"));
    assert!(HDC_PROCESSES_SCRIPT.contains("$($_.ProcessName)|$($_.Id)"));
    let both = port_listeners_script(&[HOST_PORT, INPUT_PORT]);
    assert!(both.starts_with("Get-NetTCPConnection -State Listen"));
    assert!(both.contains("@(27183,27184) -contains $_.LocalPort"));
    assert!(both.contains("\"$($_.LocalPort)|$($_.OwningProcess)|$n\""));
    let hdc = port_listeners_script(&[HDC_PORT]);
    assert!(hdc.contains("@(8710) -contains $_.LocalPort"));
    assert_eq!(diag_usb_mode_hint(1, &[]).text(Language::Zh), "");
    assert_eq!(diag_usb_mode_hint(1, &[]), usb_mode_hint(1, &[]));
}

#[test]
fn diag_port_status_line_three_states() {
    assert_eq!(
        port_status_line(HOST_PORT, None),
        info("  端口 27183：空闲")
    );
    assert_eq!(
        port_status_line(HOST_PORT, Some("adb.exe (pid 1234)")),
        info("  端口 27183：adb.exe (pid 1234)（adb 的转发，正常）")
    );
    assert_eq!(
        port_status_line(INPUT_PORT, Some("ADB (pid 1)")),
        info("  端口 27184：ADB (pid 1)（adb 的转发，正常）")
    );
    assert_eq!(
        port_status_line(INPUT_PORT, Some("hdc.exe (pid 9)")),
        error_line("  端口 27184 被 hdc.exe (pid 9) 占用，投屏起不来，先关掉它")
    );
    assert_eq!(
        port_status_line(27183, Some("")),
        error_line("  端口 27183 被  占用，投屏起不来，先关掉它")
    );
}

#[test]
fn diag_report_render_and_json() {
    let report = DiagnosticReport {
        lines: vec![
            info("—— 连接诊断 ——"),
            error_line("  bad"),
            info("  端口 27183：空闲"),
        ],
    };
    assert_eq!(report.render(), "—— 连接诊断 ——\n  bad\n  端口 27183：空闲");
    let json = report.to_json();
    let lines = json["lines"].as_array().expect("lines array");
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["level"], "info");
    assert_eq!(lines[0]["text"], "—— 连接诊断 ——");
    assert_eq!(lines[1]["level"], "error");
    assert_eq!(lines[1]["text"], "  bad");
    assert_eq!(lines[2]["level"], "info");
    let empty = DiagnosticReport::default();
    assert_eq!(empty.render(), "");
    assert_eq!(empty.to_json()["lines"].as_array().map(Vec::len), Some(0));
}

#[test]
fn diag_with_missing_adb_matches_legacy_line_order() {
    let root = TempDir::new("diag-missing");
    let config = missing_adb_config(root.path());
    let runner = FakeScriptRunner::new(vec![String::new(); 4]);
    let report = diagnose_with(
        &config,
        &runner,
        &[HOST_PORT, INPUT_PORT],
        &CancelToken::new(),
    );
    let expected = vec![
        info("—— 连接诊断 ——"),
        missing_adb_error_line(root.path()),
        error_line("  没有检测到手机"),
        info(&format!("  {CHARGE_ONLY_HINT}")),
        info("  端口 27183：空闲"),
        info("  端口 27184：空闲"),
        info("—— 诊断结束 ——"),
    ];
    assert_eq!(report.lines, expected);
    assert_eq!(
        runner.calls(),
        vec![
            PROBLEM_DEVICES_SCRIPT.to_string(),
            HDC_PROCESSES_SCRIPT.to_string(),
            port_listeners_script(&[HDC_PORT]),
            port_listeners_script(&[HOST_PORT, INPUT_PORT]),
        ]
    );
    let rendered: Vec<&str> = expected.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(report.render(), rendered.join("\n"));
}

#[test]
fn diag_with_missing_adb_reports_problems_hdc_and_busy_ports() {
    let root = TempDir::new("diag-problems");
    let config = missing_adb_config(root.path());
    let runner = FakeScriptRunner::new(vec![
        concat!(
            "Error|Android|Android Composite ADB Interface\r\n",
            "OK|Net|Realtek PCIe GbE Family Controller\r\n",
            "Error|USB|USB Composite Device\r\n",
            "Error|HID|HID Phone\r\n",
            "Error|Unknown|未知设备\r\n",
        )
        .to_string(),
        "hdc|1234\r\nhdb|5678\r\n".to_string(),
        "8710|4321|other\r\n".to_string(),
        "27183|111|adb\r\n27184|222|scrcpy\r\n".to_string(),
    ]);
    let report = diagnose_with(
        &config,
        &runner,
        &[HOST_PORT, INPUT_PORT],
        &CancelToken::new(),
    );
    let hint = "设备管理器里有 4 个无法识别的设备，看着像这台手机：Android Composite ADB Interface、USB Composite Device、HID Phone。多半是缺 USB 驱动。";
    let expected = vec![
        info("—— 连接诊断 ——"),
        missing_adb_error_line(root.path()),
        error_line("  没有检测到手机"),
        info(&format!("  {hint}")),
        info("  设备管理器：Android Composite ADB Interface（Error）"),
        info("  设备管理器：USB Composite Device（Error）"),
        info("  设备管理器：HID Phone（Error）"),
        info("  设备管理器：未知设备（Error）"),
        error_line(&format!(
            "  {}",
            hdc_conflict_text("hdc (pid 1234)、hdb (pid 5678)")
        )),
        info("  端口 27183：adb (pid 111)（adb 的转发，正常）"),
        error_line("  端口 27184 被 scrcpy (pid 222) 占用，投屏起不来，先关掉它"),
        info("—— 诊断结束 ——"),
    ];
    assert_eq!(report.lines, expected);
    assert_eq!(runner.calls().len(), 4);
}

#[test]
fn diag_with_port_holder_only_conflict() {
    let root = TempDir::new("diag-holder");
    let config = missing_adb_config(root.path());
    let runner = FakeScriptRunner::new(vec![
        String::new(),
        String::new(),
        "8710|77|hdc\r\n".to_string(),
        String::new(),
    ]);
    let report = diagnose_with(
        &config,
        &runner,
        &[HOST_PORT, INPUT_PORT],
        &CancelToken::new(),
    );
    let expected = vec![
        info("—— 连接诊断 ——"),
        missing_adb_error_line(root.path()),
        error_line("  没有检测到手机"),
        info(&format!("  {CHARGE_ONLY_HINT}")),
        error_line(&format!("  {}", hdc_conflict_text("hdc (pid 77)"))),
        info("  端口 27183：空闲"),
        info("  端口 27184：空闲"),
        info("—— 诊断结束 ——"),
    ];
    assert_eq!(report.lines, expected);
}

#[test]
fn diag_cancel_before_start_returns_empty_report() {
    let root = TempDir::new("diag-pre-cancel");
    let config = missing_adb_config(root.path());
    let runner = FakeScriptRunner::new(vec!["should not be used".to_string()]);
    let token = CancelToken::new();
    token.cancel();
    let report = diagnose_with(&config, &runner, &[HOST_PORT, INPUT_PORT], &token);
    assert!(report.lines.is_empty(), "lines: {:?}", report.lines);
    assert!(runner.calls().is_empty());
}

#[test]
fn diag_cancel_during_scripts_returns_partial_report() {
    let root = TempDir::new("diag-script-cancel");
    let config = missing_adb_config(root.path());
    let (runner, token) = CancelOnScript::new(2);
    let report = diagnose_with(&config, &runner, &[HOST_PORT, INPUT_PORT], &token);
    assert!(token.is_cancelled());
    let expected = vec![
        info("—— 连接诊断 ——"),
        missing_adb_error_line(root.path()),
        error_line("  没有检测到手机"),
        info(&format!("  {CHARGE_ONLY_HINT}")),
    ];
    assert_eq!(report.lines, expected);
    assert!(!report.render().contains("诊断结束"));
    assert_eq!(runner.calls.lock().expect("calls").len(), 2);

    let (runner_first, token_first) = CancelOnScript::new(1);
    let partial = diagnose_with(
        &config,
        &runner_first,
        &[HOST_PORT, INPUT_PORT],
        &token_first,
    );
    assert_eq!(
        partial.lines,
        vec![
            info("—— 连接诊断 ——"),
            missing_adb_error_line(root.path()),
            error_line("  没有检测到手机"),
        ]
    );
}

#[test]
fn diag_runner_cancelled_error_returns_partial_report() {
    let root = TempDir::new("diag-runner-err");
    let config = missing_adb_config(root.path());
    let runner = CancelledErrorRunner {
        calls: Mutex::new(0),
    };
    let token = CancelToken::new();
    let report = diagnose_with(&config, &runner, &[HOST_PORT, INPUT_PORT], &token);
    assert!(
        !token.is_cancelled(),
        "the token itself was never cancelled"
    );
    assert_eq!(
        report.lines,
        vec![
            info("—— 连接诊断 ——"),
            missing_adb_error_line(root.path()),
            error_line("  没有检测到手机"),
        ]
    );
    assert_eq!(*runner.calls.lock().expect("calls"), 1);
}

// ---------------------------------------------------------------------------
// Part G2: fake adb (C# fixture compiled with csc) + real ProcessTransport
// ---------------------------------------------------------------------------

const FAKE_ADB_CS: &str = include_str!("fixtures/fake_adb.cs");

fn native_path(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\")
}

fn build_fake_adb() -> Option<PathBuf> {
    let csc = PathBuf::from(r"C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe");
    if !csc.is_file() {
        return None;
    }
    let dir = std::env::temp_dir().join(format!("dx-stage2-fake-adb-build-{}", std::process::id()));
    fs::create_dir_all(&dir).ok()?;
    let src = dir.join("fake_adb.cs");
    let exe = dir.join("fake-adb.exe");
    fs::write(&src, FAKE_ADB_CS).ok()?;
    let output = std::process::Command::new(&csc)
        .arg("/nologo")
        .arg(format!("/out:{}", native_path(&exe)))
        .arg(native_path(&src))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .output()
        .ok()?;
    if !output.status.success() || !exe.is_file() {
        eprintln!(
            "fake adb compile failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        return None;
    }
    Some(exe)
}

fn fake_adb_exe() -> Option<PathBuf> {
    static EXE: OnceLock<Option<PathBuf>> = OnceLock::new();
    EXE.get_or_init(build_fake_adb).clone()
}

struct FakeAdbDir {
    dir: TempDir,
}

impl FakeAdbDir {
    fn new(rules: &str) -> Option<Self> {
        let exe = fake_adb_exe()?;
        let dir = TempDir::new("fakeadb");
        fs::copy(&exe, dir.path().join("fake-adb.exe")).expect("copy fake adb exe");
        dir.write("fake-adb.rules", rules.as_bytes());
        Some(Self { dir })
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn exe(&self) -> PathBuf {
        self.dir.path().join("fake-adb.exe")
    }

    fn tmp_dir(&self) -> PathBuf {
        let tmp = self.dir.path().join("tmp");
        fs::create_dir_all(&tmp).expect("create fake adb temp env dir");
        tmp
    }

    fn config(&self) -> AdbConfig {
        AdbConfig {
            adb_path: Some(self.exe()),
            root: self.dir.path().to_path_buf(),
            path_env: Some(OsString::new()),
            temp_dir: Some(self.tmp_dir()),
            capture_dir: None,
            default_timeout: Duration::from_secs(20),
        }
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.dir.path().join("fake-adb.calls"))
            .unwrap_or_default()
            .lines()
            .map(|line| line.trim_end_matches('\r').to_string())
            .filter(|line| !line.is_empty())
            .collect()
    }

    fn dx_adb_capture_leftovers(&self) -> Vec<String> {
        fs::read_dir(self.tmp_dir())
            .expect("read tmp dir")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("dx-adb-"))
            .collect()
    }
}

#[test]
fn diag_full_with_fake_adb_process_transport() {
    let Some(fake) = FakeAdbDir::new(concat!(
        "#MATCH version\n",
        "#OUT\n",
        "Android Debug Bridge version 1.0.41\n",
        "Version 35.0.2-12147458\n",
        "#MATCH devices -l\n",
        "#OUT\n",
        "List of devices attached\n",
        "R58M12345              device product:beyond1lte model:SM_G973N device:beyond1lte transport_id:1\n",
        "EMU1                   unauthorized usb:1-1 transport_id:2\n",
        "#MATCH -s R58M12345 shell getprop\n",
        "#OUT\n",
        "[ro.product.manufacturer]: [samsung]\n",
        "[ro.product.model]: [SM-G973N]\n",
        "[ro.build.version.release]: [10]\n",
        "[ro.build.version.sdk]: [29]\n",
    )) else {
        eprintln!("skip: csc.exe unavailable, fake adb not built");
        return;
    };
    let runner = FakeScriptRunner::new(vec![
        String::new(),
        String::new(),
        "27183|4242|adb\r\n27184|4242|adb\r\n".to_string(),
    ]);
    let report = diagnose_with(
        &fake.config(),
        &runner,
        &[HOST_PORT, INPUT_PORT],
        &CancelToken::new(),
    );
    let expected = vec![
        info("—— 连接诊断 ——"),
        info("  adb 1.0.41"),
        info("  手机：SM_G973N  [device]  R58M12345"),
        info("  手机：EMU1  [unauthorized]  EMU1"),
        info("    samsung SM-G973N · Android 10 (API 29)"),
        info("  端口 27183：adb (pid 4242)（adb 的转发，正常）"),
        info("  端口 27184：adb (pid 4242)（adb 的转发，正常）"),
        info("—— 诊断结束 ——"),
    ];
    assert_eq!(report.lines, expected);
    assert_eq!(
        fake.calls(),
        vec!["version", "devices -l", "-s R58M12345 shell getprop"]
    );
    assert_eq!(
        runner.calls(),
        vec![
            HDC_PROCESSES_SCRIPT.to_string(),
            port_listeners_script(&[HDC_PORT]),
            port_listeners_script(&[HOST_PORT, INPUT_PORT]),
        ]
    );
    assert!(
        fake.dx_adb_capture_leftovers().is_empty(),
        "capture files leaked: {:?}",
        fake.dx_adb_capture_leftovers()
    );
}

#[test]
fn diag_empty_devices_with_fake_adb_reports_raw_pnp_and_busy_port() {
    let Some(fake) = FakeAdbDir::new(concat!(
        "#MATCH version\n",
        "#OUT\n",
        "Android Debug Bridge version 1.0.41\n",
        "#MATCH devices -l\n",
        "#OUT\n",
        "List of devices attached\n",
        "* daemon not running; starting now at tcp:5037\n",
        "* daemon started successfully\n",
    )) else {
        eprintln!("skip: csc.exe unavailable, fake adb not built");
        return;
    };
    let runner = FakeScriptRunner::new(vec![
        "Error|Android|Android ADB Interface\r\n".to_string(),
        String::new(),
        String::new(),
        "27184|333|scrcpy\r\n".to_string(),
    ]);
    let report = diagnose_with(
        &fake.config(),
        &runner,
        &[HOST_PORT, INPUT_PORT],
        &CancelToken::new(),
    );
    let hint = "设备管理器里有 1 个无法识别的设备，看着像这台手机：Android ADB Interface。多半是缺 USB 驱动。";
    let expected = vec![
        info("—— 连接诊断 ——"),
        info("  adb 1.0.41"),
        error_line("  没有检测到手机"),
        info("    * daemon not running; starting now at tcp:5037"),
        info("    * daemon started successfully"),
        info(&format!("  {hint}")),
        info("  设备管理器：Android ADB Interface（Error）"),
        info("  端口 27183：空闲"),
        error_line("  端口 27184 被 scrcpy (pid 333) 占用，投屏起不来，先关掉它"),
        info("—— 诊断结束 ——"),
    ];
    assert_eq!(report.lines, expected);
    assert_eq!(runner.calls().len(), 4);
    assert_eq!(fake.calls(), vec!["version", "devices -l"]);
}

#[test]
fn diag_fake_adb_devices_error_reports_adb_unavailable() {
    let Some(fake) = FakeAdbDir::new(concat!(
        "#MATCH version\n",
        "#OUT\n",
        "Android Debug Bridge version 1.0.41\n",
        "#MATCH devices -l\n",
        "#CODE 1\n",
        "#OUT\n",
        "error: protocol fault (couldn't read status)\n",
    )) else {
        eprintln!("skip: csc.exe unavailable, fake adb not built");
        return;
    };
    let runner = FakeScriptRunner::new(vec![String::new(); 4]);
    let report = diagnose_with(
        &fake.config(),
        &runner,
        &[HOST_PORT, INPUT_PORT],
        &CancelToken::new(),
    );
    let expected = vec![
        info("—— 连接诊断 ——"),
        info("  adb 1.0.41"),
        error_line(
            "  adb 不可用：adb failed (code 1): error: protocol fault (couldn't read status)\r\n",
        ),
        error_line("  没有检测到手机"),
        info(&format!("  {CHARGE_ONLY_HINT}")),
        info("  端口 27183：空闲"),
        info("  端口 27184：空闲"),
        info("—— 诊断结束 ——"),
    ];
    assert_eq!(report.lines, expected);
}

#[test]
fn diag_cancel_during_fake_adb_version_returns_partial_report() {
    let Some(fake) = FakeAdbDir::new(concat!(
        "#MATCH version\n",
        "#SLEEP 10000\n",
        "#OUT\n",
        "late\n",
        "#MATCH *\n",
        "#OUT\n",
        "late\n",
    )) else {
        eprintln!("skip: csc.exe unavailable, fake adb not built");
        return;
    };
    let config = fake.config();
    let token = CancelToken::new();
    let runner = Arc::new(FakeScriptRunner::new(vec![String::new(); 4]));
    let runner_thread = Arc::clone(&runner);
    let token_thread = token.clone();
    let handle = std::thread::spawn(move || {
        let report = diagnose_with(
            &config,
            runner_thread.as_ref(),
            &[HOST_PORT, INPUT_PORT],
            &token_thread,
        );
        let elapsed = Instant::now();
        (report, elapsed)
    });
    let cancel_at = Instant::now();
    std::thread::sleep(Duration::from_millis(250));
    token.cancel();
    let cancel_issued = Instant::now();
    let (report, _) = handle.join().expect("join diagnose thread");
    let cancel_to_join = cancel_issued.elapsed();
    assert!(
        cancel_to_join < Duration::from_secs(3),
        "cancel took {cancel_to_join:?} (since start {:?})",
        cancel_at.elapsed()
    );
    assert_eq!(report.lines, vec![info("—— 连接诊断 ——")]);
    assert_eq!(fake.calls(), vec!["version"]);
    assert!(
        runner.calls().is_empty(),
        "scripts must not run after cancel"
    );
    assert!(
        fake.dx_adb_capture_leftovers().is_empty(),
        "capture files leaked: {:?}",
        fake.dx_adb_capture_leftovers()
    );
}

// ---------------------------------------------------------------------------
// Part G3: PowerShell runner constants, fake runner and optional real probes
// ---------------------------------------------------------------------------

fn list_dx_ps_temp_files() -> std::collections::BTreeSet<String> {
    let dir = std::env::temp_dir();
    let prefix = format!("dx-ps-{}-", std::process::id());
    let mut names = std::collections::BTreeSet::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(&prefix) {
                names.insert(name);
            }
        }
    }
    names
}

#[test]
fn powershell_constants_and_fake_runner_behavior() {
    assert_eq!(PROBE_SCRIPT, "$PSVersionTable.PSVersion.Major");
    assert_eq!(PROBE_TIMEOUT, Duration::from_secs(12));
    assert_eq!(DEFAULT_SCRIPT_TIMEOUT, Duration::from_secs(30));

    let runner = FakeScriptRunner::default();
    let token = CancelToken::new();
    assert_eq!(
        runner
            .run_script("empty-queue", Duration::from_secs(1), &token)
            .expect("default reply"),
        ""
    );
    runner.push("first");
    runner.push(String::from("second"));
    assert_eq!(
        runner
            .run_script("s1", Duration::from_secs(1), &token)
            .expect("reply 1"),
        "first"
    );
    assert_eq!(
        runner
            .run_script("s2", Duration::from_secs(1), &token)
            .expect("reply 2"),
        "second"
    );
    assert_eq!(
        runner
            .run_script("s3", Duration::from_secs(1), &token)
            .expect("reply 3"),
        ""
    );
    assert_eq!(runner.calls(), vec!["empty-queue", "s1", "s2", "s3"]);

    let cancelled = CancelToken::new();
    cancelled.cancel();
    let blocked = runner.run_script("Blocked", Duration::from_secs(1), &cancelled);
    assert!(
        matches!(blocked, Err(DxError::Cancelled)),
        "got {blocked:?}"
    );
    assert_eq!(
        runner.calls().len(),
        4,
        "cancelled call must not be recorded"
    );
}

static POWERSHELL_TEMP_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn powershell_real_runner_probe_and_script() {
    let _guard = POWERSHELL_TEMP_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let ps = PowerShellRunner::from_env();
    if ps.path().is_none() {
        eprintln!("skip: no PowerShell candidate available");
        return;
    }
    let token = CancelToken::new();

    let cancelled = CancelToken::new();
    cancelled.cancel();
    let blocked = ps.run_script("Write-Output 'never'", Duration::from_secs(5), &cancelled);
    assert!(
        matches!(blocked, Err(DxError::Cancelled)),
        "got {blocked:?}"
    );

    let before = list_dx_ps_temp_files();
    let script = "Write-Output 'stage2-ok'; [Console]::Error.WriteLine('stage2-err')";
    let out = ps
        .run_script(script, DEFAULT_SCRIPT_TIMEOUT, &token)
        .expect("script runs");
    let lower = out.to_lowercase();
    assert!(lower.contains("stage2-ok"), "stdout missing: {out:?}");
    assert!(lower.contains("stage2-err"), "stderr not merged: {out:?}");
    let after = list_dx_ps_temp_files();
    let leaked: Vec<String> = after.difference(&before).cloned().collect();
    assert!(leaked.is_empty(), "leaked dx-ps temp files: {leaked:?}");

    let runner2 = PowerShellRunner::new();
    assert_eq!(runner2.path().is_some(), ps.path().is_some());
}

#[test]
fn powershell_real_timeout_and_cancel_kill_the_child() {
    let _guard = POWERSHELL_TEMP_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let runner = PowerShellRunner::new();
    if runner.path().is_none() {
        eprintln!("skip: no PowerShell candidate available");
        return;
    }
    let before = list_dx_ps_temp_files();
    let token = CancelToken::new();
    let start = Instant::now();
    let out = runner
        .run_script(
            "Start-Sleep -Seconds 20; Write-Output 'late'",
            Duration::from_millis(400),
            &token,
        )
        .expect("timeout returns empty output");
    let elapsed = start.elapsed();
    assert_eq!(out, "");
    assert!(
        elapsed < Duration::from_secs(10),
        "timeout took {elapsed:?}"
    );

    let cancel = CancelToken::new();
    let cancel_thread = cancel.clone();
    let runner_thread = runner.clone();
    let start2 = Instant::now();
    let handle = std::thread::spawn(move || {
        runner_thread.run_script(
            "Start-Sleep -Seconds 20; Write-Output 'late'",
            Duration::from_secs(60),
            &cancel_thread,
        )
    });
    std::thread::sleep(Duration::from_millis(300));
    cancel.cancel();
    let result = handle.join().expect("join cancel thread");
    let elapsed2 = start2.elapsed();
    assert!(matches!(result, Err(DxError::Cancelled)), "got {result:?}");
    assert!(
        elapsed2 < Duration::from_secs(8),
        "cancel took {elapsed2:?}"
    );
    let after = list_dx_ps_temp_files();
    let leaked: Vec<String> = after.difference(&before).cloned().collect();
    assert!(leaked.is_empty(), "leaked dx-ps temp files: {leaked:?}");
}

// ---------------------------------------------------------------------------
// Part H: ProcessTransport (real child process: capture, timeout, cancel, cleanup)
// ---------------------------------------------------------------------------

fn process_alive(pid: u32) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let filter = format!("PID eq {pid}");
        let output = std::process::Command::new("tasklist")
            .args(["/FI", filter.as_str(), "/NH", "/FO", "CSV"])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(0x0800_0000)
            .output()
            .expect("run tasklist");
        let text = String::from_utf8_lossy(&output.stdout);
        let target = pid.to_string();
        text.lines().any(|line| {
            let mut fields = line.split(',');
            let _name = fields.next();
            fields
                .next()
                .map(|field| field.trim().trim_matches('"') == target)
                .unwrap_or(false)
        })
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        false
    }
}

fn wait_for_process_exit(pid: u32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if !process_alive(pid) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn wait_for_child_pid(fake: &FakeAdbDir) -> u32 {
    let pid_file = fake.root().join("fake-adb.childpid");
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Ok(text) = fs::read_to_string(&pid_file) {
            if let Ok(pid) = text.trim().parse::<u32>() {
                return pid;
            }
        }
        if Instant::now() >= deadline {
            panic!("fake adb never wrote {}", pid_file.display());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn dx_adb_direct_temp_entries() -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(entries) = fs::read_dir(std::env::temp_dir()) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("dx-adb-") {
                names.push(name);
            }
        }
    }
    names
}

#[test]
fn process_transport_captures_stdout_stderr_and_exit_code() {
    let dir = TempDir::new("proc-ok");
    let cmd = AdbCommand {
        program: PathBuf::from("cmd.exe"),
        args: vec![
            OsString::from("/C"),
            OsString::from("echo out-line& echo err-line 1>&2& exit /b 7"),
        ],
        timeout: Duration::from_secs(15),
        temp_dir: Some(dir.path().to_path_buf()),
    };
    let out = ProcessTransport::new()
        .run(&cmd, &CancelToken::new())
        .expect("cmd.exe runs");
    assert_eq!(out.code, Some(7));
    assert!(
        out.text.contains("out-line"),
        "stdout missing: {:?}",
        out.text
    );
    assert!(
        out.text.contains("err-line"),
        "stderr missing: {:?}",
        out.text
    );
    let leftovers: Vec<String> = fs::read_dir(dir.path())
        .expect("read dir")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("dx-adb-"))
        .collect();
    assert!(leftovers.is_empty(), "capture files leaked: {leftovers:?}");
}

#[test]
fn process_transport_sets_tmp_and_temp_to_the_work_dir() {
    let Some(fake) = FakeAdbDir::new("") else {
        eprintln!("skip: csc.exe unavailable, fake adb not built");
        return;
    };
    let work = fake.tmp_dir();
    let cmd = AdbCommand {
        program: fake.exe(),
        args: vec![OsString::from("print-env")],
        timeout: Duration::from_secs(15),
        temp_dir: Some(work.clone()),
    };
    let out = ProcessTransport::new()
        .run(&cmd, &CancelToken::new())
        .expect("print-env runs");
    assert_eq!(out.code, Some(0));
    let expected_tmp = format!("TMP={}", work.display());
    let expected_temp = format!("TEMP={}", work.display());
    assert!(
        out.text.contains(&expected_tmp),
        "missing {expected_tmp:?} in {:?}",
        out.text
    );
    assert!(
        out.text.contains(&expected_temp),
        "missing {expected_temp:?} in {:?}",
        out.text
    );
    assert_eq!(fake.calls(), vec!["print-env"]);
    assert!(
        fake.dx_adb_capture_leftovers().is_empty(),
        "capture files leaked: {:?}",
        fake.dx_adb_capture_leftovers()
    );
}

#[test]
fn process_transport_missing_program_reports_spawn_error_and_cleans_capture() {
    let dir = TempDir::new("proc-missing");
    let missing = dir.path().join("no-such-program.exe");
    let cmd = AdbCommand {
        program: missing,
        args: Vec::new(),
        timeout: Duration::from_secs(5),
        temp_dir: Some(dir.path().to_path_buf()),
    };
    let result = ProcessTransport::new().run(&cmd, &CancelToken::new());
    match result {
        Err(DxError::Io { context, .. }) => {
            assert!(context.contains("cannot spawn"), "context: {context}");
        }
        other => panic!("expected spawn io error, got {other:?}"),
    }
    let leftovers: Vec<String> = fs::read_dir(dir.path())
        .expect("read dir")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("dx-adb-"))
        .collect();
    assert!(leftovers.is_empty(), "capture files leaked: {leftovers:?}");
}

#[test]
fn process_transport_pre_cancelled_token_does_not_spawn_or_create_files() {
    let Some(fake) = FakeAdbDir::new(concat!("#MATCH *\n", "#OUT\n", "run\n")) else {
        eprintln!("skip: csc.exe unavailable, fake adb not built");
        return;
    };
    let cmd = AdbCommand {
        program: fake.exe(),
        args: vec![OsString::from("version")],
        timeout: Duration::from_secs(5),
        temp_dir: Some(fake.tmp_dir()),
    };
    let token = CancelToken::new();
    token.cancel();
    let result = ProcessTransport::new().run(&cmd, &token);
    assert!(matches!(result, Err(DxError::Cancelled)), "got {result:?}");
    assert!(
        fake.calls().is_empty(),
        "child must not run: {:?}",
        fake.calls()
    );
    assert!(
        !fake.root().join("fake-adb.pid").exists(),
        "child process was spawned"
    );
    assert!(
        fake.dx_adb_capture_leftovers().is_empty(),
        "capture files leaked: {:?}",
        fake.dx_adb_capture_leftovers()
    );
}

#[test]
fn process_transport_timeout_kills_process_tree_and_cleans_capture() {
    let Some(fake) = FakeAdbDir::new(concat!(
        "#MATCH version\n",
        "#SPAWN ping -n 60 127.0.0.1\n",
        "#SLEEP 30000\n",
        "#OUT\n",
        "late\n",
    )) else {
        eprintln!("skip: csc.exe unavailable, fake adb not built");
        return;
    };
    let cmd = AdbCommand {
        program: fake.exe(),
        args: vec![OsString::from("version")],
        timeout: Duration::from_millis(700),
        temp_dir: Some(fake.tmp_dir()),
    };
    let start = Instant::now();
    let result = ProcessTransport::new().run(&cmd, &CancelToken::new());
    let elapsed = start.elapsed();
    match result {
        Err(DxError::Timeout { what, ms }) => {
            assert_eq!(what, "adb");
            assert_eq!(ms, 700);
        }
        other => panic!("expected timeout error, got {other:?}"),
    }
    assert!(
        elapsed >= Duration::from_millis(650),
        "returned too early: {elapsed:?}"
    );
    assert!(elapsed < Duration::from_secs(8), "timeout took {elapsed:?}");
    let child_pid = wait_for_child_pid(&fake);
    assert!(
        wait_for_process_exit(child_pid, Duration::from_secs(3)),
        "spawned child {child_pid} survived the timeout"
    );
    assert_eq!(fake.calls(), vec!["version"]);
    assert!(
        fake.dx_adb_capture_leftovers().is_empty(),
        "capture files leaked: {:?}",
        fake.dx_adb_capture_leftovers()
    );
}

#[test]
fn process_transport_cancel_kills_process_tree_and_cleans_capture() {
    let Some(fake) = FakeAdbDir::new(concat!(
        "#MATCH version\n",
        "#SPAWN ping -n 60 127.0.0.1\n",
        "#SLEEP 30000\n",
        "#OUT\n",
        "late\n",
    )) else {
        eprintln!("skip: csc.exe unavailable, fake adb not built");
        return;
    };
    let cmd = AdbCommand {
        program: fake.exe(),
        args: vec![OsString::from("version")],
        timeout: Duration::from_secs(60),
        temp_dir: Some(fake.tmp_dir()),
    };
    let token = CancelToken::new();
    let token_thread = token.clone();
    let handle = std::thread::spawn(move || ProcessTransport::new().run(&cmd, &token_thread));
    std::thread::sleep(Duration::from_millis(400));
    let cancel_issued = Instant::now();
    token.cancel();
    let result = handle.join().expect("join transport thread");
    let cancel_elapsed = cancel_issued.elapsed();
    assert!(matches!(result, Err(DxError::Cancelled)), "got {result:?}");
    assert!(
        cancel_elapsed < Duration::from_secs(4),
        "cancel took {cancel_elapsed:?}"
    );
    let child_pid = wait_for_child_pid(&fake);
    assert!(
        wait_for_process_exit(child_pid, Duration::from_secs(3)),
        "spawned child {child_pid} survived the cancel"
    );
    assert_eq!(fake.calls(), vec!["version"]);
    assert!(
        fake.dx_adb_capture_leftovers().is_empty(),
        "capture files leaked: {:?}",
        fake.dx_adb_capture_leftovers()
    );
}

#[test]
fn process_transport_truncates_output_beyond_16_mib() {
    const MARKER: &str = "\n[output truncated at 16 MiB]\n";
    let Some(fake) = FakeAdbDir::new(concat!("#MATCH version\n", "#FILL 17000000\n", "#OUT\n",))
    else {
        eprintln!("skip: csc.exe unavailable, fake adb not built");
        return;
    };
    let cmd = AdbCommand {
        program: fake.exe(),
        args: vec![OsString::from("version")],
        timeout: Duration::from_secs(30),
        temp_dir: Some(fake.tmp_dir()),
    };
    let out = ProcessTransport::new()
        .run(&cmd, &CancelToken::new())
        .expect("big output runs");
    assert_eq!(out.code, Some(0));
    assert!(
        out.text.starts_with("abcdefghijklmnopqrstuvwxyz"),
        "head: {:?}",
        &out.text[..26.min(out.text.len())]
    );
    assert!(out.text.ends_with(MARKER), "truncation marker missing");
    assert_eq!(out.text.len(), 16 * 1024 * 1024 + MARKER.len());
    assert!(
        fake.dx_adb_capture_leftovers().is_empty(),
        "capture files leaked: {:?}",
        fake.dx_adb_capture_leftovers()
    );
}

#[test]
fn process_transport_small_output_not_truncated_and_lossy_utf8() {
    let Some(fake) = FakeAdbDir::new(concat!(
        "#MATCH small\n",
        "#BYTES 41 42 C3 28 43\n",
        "#OUT\n",
        "tail-line\n",
    )) else {
        eprintln!("skip: csc.exe unavailable, fake adb not built");
        return;
    };
    let cmd = AdbCommand {
        program: fake.exe(),
        args: vec![OsString::from("small")],
        timeout: Duration::from_secs(15),
        temp_dir: Some(fake.tmp_dir()),
    };
    let out = ProcessTransport::new()
        .run(&cmd, &CancelToken::new())
        .expect("small output runs");
    assert_eq!(out.code, Some(0));
    assert_eq!(out.text, "AB\u{FFFD}(Ctail-line\r\n");
    assert!(!out.text.contains("truncated"));
}

#[test]
fn process_transport_falls_back_when_temp_dir_is_unusable() {
    let dir = TempDir::new("proc-fallback");
    let blocker = dir.path().join("not-a-directory");
    fs::write(&blocker, b"file").expect("write blocker");
    let cmd = AdbCommand {
        program: PathBuf::from("cmd.exe"),
        args: vec![OsString::from("/C"), OsString::from("echo fallback-ok")],
        timeout: Duration::from_secs(15),
        temp_dir: Some(blocker),
    };
    let before = dx_adb_direct_temp_entries();
    let out = ProcessTransport::new()
        .run(&cmd, &CancelToken::new())
        .expect("fallback to system temp");
    assert_eq!(out.code, Some(0));
    assert!(out.text.contains("fallback-ok"), "text: {:?}", out.text);
    let after = dx_adb_direct_temp_entries();
    let leaked: Vec<String> = after
        .into_iter()
        .filter(|name| !before.contains(name))
        .collect();
    assert!(leaked.is_empty(), "system temp capture leaked: {leaked:?}");
}
