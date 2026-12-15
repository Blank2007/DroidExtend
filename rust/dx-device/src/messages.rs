//! User-facing messages, frozen legacy wording, and device events.
//!
//! Every user-visible string in the device layer is a [`LocalizedMessage`]
//! carrying both a Chinese and an English variant.  Hard-coded legacy Chinese
//! diagnostic lines stay identical in both language slots through
//! [`LocalizedMessage::plain`] (design decision D2-3).
//!
//! The helper functions reproduce the exact strings of the pre-rewrite host
//! (`host/adb.py`, `host/session.py`, `host/webui/core.py`); the golden tests
//! at the bottom of this file pin them so they cannot drift.

pub use dx_core::i18n::Language;

use std::fmt;
use std::sync::{Mutex, MutexGuard};

use dx_core::DxError;

/// A message that carries both its Chinese and its English wording.
///
/// [`Language::Auto`] resolves to Chinese in [`LocalizedMessage::text`], the
/// same default the legacy host used when no language was configured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalizedMessage {
    /// Chinese text.
    pub zh: String,
    /// English text.
    pub en: String,
}

impl LocalizedMessage {
    /// Build a bilingual message from its Chinese and English text.
    #[must_use]
    pub fn new(zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self {
            zh: zh.into(),
            en: en.into(),
        }
    }

    /// Return the text for `lang`; [`Language::Auto`] selects Chinese.
    #[must_use]
    pub fn text(&self, lang: Language) -> &str {
        match lang {
            Language::En => &self.en,
            Language::Zh | Language::Auto => &self.zh,
        }
    }

    /// Build a hard-coded legacy Chinese line (both language slots identical).
    ///
    /// Old diagnostics and reverse/keep-link logs were never translated; D2-3
    /// keeps them verbatim in English mode as well.
    #[must_use]
    pub fn plain(zh: &str) -> Self {
        Self {
            zh: zh.to_owned(),
            en: zh.to_owned(),
        }
    }

    /// True when both language slots are empty (`usb_mode_hint` uses this to mean
    /// "no hint").
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.zh.is_empty() && self.en.is_empty()
    }
}

/// A device-layer failure: user-facing text plus technical detail for logs.
///
/// The stage 2 contract sketch listed `Clone, PartialEq, Eq` on this type, but
/// [`dx_core::DxError`] wraps `std::io::Error` and `serde_json::Error` and only
/// implements `Debug`; this type therefore derives `Debug` only.
#[derive(Debug)]
pub struct DeviceFailure {
    /// The message shown to the user.
    pub user: LocalizedMessage,
    /// The underlying low-level error, when there is one.
    pub source: Option<DxError>,
    /// Extra diagnostic detail (command line, raw output, ...).
    pub detail: Option<String>,
}

impl DeviceFailure {
    /// Build a failure from user-facing text only.
    #[must_use]
    pub fn new(user: LocalizedMessage) -> Self {
        Self {
            user,
            source: None,
            detail: None,
        }
    }

    /// Build a failure whose diagnostic also carries the low-level `source`.
    #[must_use]
    pub fn with_source(user: LocalizedMessage, source: DxError) -> Self {
        Self {
            user,
            source: Some(source),
            detail: None,
        }
    }

    /// Build a failure whose diagnostic also carries `detail`.
    #[must_use]
    pub fn with_detail(user: LocalizedMessage, detail: impl Into<String>) -> Self {
        Self {
            user,
            source: None,
            detail: Some(detail.into()),
        }
    }

    /// Return the user-facing text for `lang`; [`Language::Auto`] selects Chinese.
    #[must_use]
    pub fn text(&self, lang: Language) -> &str {
        self.user.text(lang)
    }

    /// Build an English diagnostic from `source` and `detail`.
    ///
    /// The user-facing text in [`Self::user`] is never included, so the
    /// diagnostic stays free of localized prose.
    #[must_use]
    pub fn diagnostic(&self) -> String {
        let mut out = String::from("device operation failed");
        if let Some(source) = &self.source {
            out.push_str(": ");
            out.push_str(&source.to_string());
        }
        if let Some(detail) = &self.detail {
            if !detail.is_empty() {
                out.push_str(" (detail: ");
                out.push_str(detail);
                out.push(')');
            }
        }
        out
    }
}

impl fmt::Display for DeviceFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.diagnostic())
    }
}

impl std::error::Error for DeviceFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_ref()
            .map(|source| source as &(dyn std::error::Error + 'static))
    }
}

impl From<DeviceFailure> for DxError {
    fn from(failure: DeviceFailure) -> Self {
        let diagnostic = failure.diagnostic();
        match failure.source {
            Some(source) => source,
            None => DxError::other(diagnostic),
        }
    }
}

/// Something worth reporting while preparing or starting a device session.
///
/// The variants mirror the legacy session log lines; [`DeviceEvent::render`]
/// turns each one back into the exact frozen wording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceEvent {
    /// One `adb reverse tcp:<remote> tcp:<local>` invocation and its exit code.
    ReverseAttempt {
        /// Phone-side port.
        remote: u16,
        /// Host-side port.
        local: u16,
        /// Exit code of the adb process; `None` when there was none.
        rc: Option<i32>,
        /// True for the touch-input channel.
        touch: bool,
    },
    /// An `adb reverse` invocation that returned a non-zero exit code.
    ReverseFailed {
        /// Phone-side port that could not be mapped.
        remote: u16,
        /// Raw adb output; surrounding whitespace is trimmed when rendered.
        output: String,
        /// True for the touch-input channel.
        touch: bool,
    },
    /// Re-creating the adb reverse mapping failed at the transport level.
    ReverseTransportError {
        /// Underlying error text.
        message: String,
    },
    /// No DroidExtend.apk next to the program.
    ApkFileMissing,
    /// The phone has no app; installing the local version.
    ApkInstallingMissing {
        /// Local version label (or `?`).
        version: String,
    },
    /// Reinstalling the APK because the configuration asks for it.
    ApkReinstalling {
        /// Local version label (or `?`).
        version: String,
    },
    /// The app is installed but the phone's version could not be read.
    ApkSkipUnknownVersion,
    /// The phone already carries the same or a newer version.
    ApkUpToDate {
        /// versionCode installed on the phone.
        installed_code: u32,
        /// Version name installed on the phone (`None` renders as `?`).
        installed_name: Option<String>,
        /// Local version name (`None` renders as `?`).
        local_name: Option<String>,
    },
    /// The phone carries an older app; the user is asked before updating.
    ApkOlder {
        /// versionCode installed on the phone.
        installed_code: u32,
        /// Version name installed on the phone (`None` renders as `?`).
        installed_name: Option<String>,
        /// versionCode of the local APK.
        local_code: u32,
        /// Local version name (`None` renders as `?`).
        local_name: Option<String>,
    },
    /// Asking the user about the update failed.
    ApkPromptFailed {
        /// Error text from the prompt.
        detail: String,
    },
    /// The user declined the update (or it timed out without approval).
    ApkUpdateDeclined,
    /// Installing the app before launching it.
    ApkInstalling {
        /// Local version label (or `?`).
        version: String,
        /// True when the policy forces a reinstall.
        reinstall: bool,
    },
    /// `adb install` finished with the given result.
    InstallResult {
        /// Whether the install succeeded.
        ok: bool,
        /// Last non-empty line of the adb output (empty when there was none).
        last_line: String,
    },
    /// Plain-language hint for a known `adb install` failure cause.
    InstallHint {
        /// The frozen bilingual hint.
        message: LocalizedMessage,
    },
    /// The phone-side app was force-stopped before launching it.
    AppForceStop {
        /// Exit code of the stop command; `None` when there was none.
        code: Option<i32>,
    },
    /// The phone-side app was launched.
    AppLaunched {
        /// Exit code of the start command; `None` when there was none.
        code: Option<i32>,
        /// Raw start command output, kept for diagnostics; the legacy log line
        /// only names the exit code.
        output: String,
    },
    /// Any other hard-coded legacy Chinese log line.
    Info(String),
}

impl DeviceEvent {
    /// Render the event into the exact legacy log wording.
    #[must_use]
    pub fn render(&self, lang: Language) -> LocalizedMessage {
        let _ = lang;
        match self {
            Self::ReverseAttempt {
                remote,
                local,
                rc,
                touch: _,
            } => reverse_attempt(*remote, *local, *rc),
            Self::ReverseFailed {
                remote: _,
                output,
                touch,
            } => reverse_failed(output, *touch),
            Self::ReverseTransportError { message } => reverse_transport_failed(message),
            Self::ApkFileMissing => apk_file_missing(),
            Self::ApkInstallingMissing { version } => apk_installing_missing_version(version),
            Self::ApkReinstalling { version } => apk_reinstalling(version),
            Self::ApkSkipUnknownVersion => apk_skip_unknown_version(),
            Self::ApkUpToDate {
                installed_code,
                installed_name,
                local_name,
            } => apk_up_to_date(
                name_or_unknown(installed_name.as_deref()),
                *installed_code,
                name_or_unknown(local_name.as_deref()),
            ),
            Self::ApkOlder {
                installed_code,
                installed_name,
                local_code,
                local_name,
            } => apk_older(
                name_or_unknown(installed_name.as_deref()),
                *installed_code,
                name_or_unknown(local_name.as_deref()),
                *local_code,
            ),
            Self::ApkPromptFailed { detail } => apk_prompt_failed(detail),
            Self::ApkUpdateDeclined => apk_update_declined(),
            Self::ApkInstalling { version, reinstall } => {
                if *reinstall {
                    apk_reinstalling(version)
                } else {
                    apk_installing_missing_version(version)
                }
            }
            Self::InstallResult { ok, last_line } => install_result(*ok, last_line),
            Self::InstallHint { message } => message.clone(),
            Self::AppForceStop { code } => app_force_stop(*code),
            Self::AppLaunched { code, output: _ } => app_launched(*code),
            Self::Info(text) => LocalizedMessage::plain(text),
        }
    }
}

/// Sink that receives device events as they happen.
pub trait EventSink: Send + Sync {
    /// Report one event.
    fn event(&self, ev: &DeviceEvent);
}

/// Sink that discards every event.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NoopSink;

impl EventSink for NoopSink {
    fn event(&self, _ev: &DeviceEvent) {}
}

/// Thread-safe sink collecting events in memory for tests and reports.
#[derive(Debug, Default)]
pub struct CollectingSink {
    events: Mutex<Vec<DeviceEvent>>,
}

impl CollectingSink {
    /// Create an empty collecting sink.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Snapshot of the collected events in emission order.
    #[must_use]
    pub fn events(&self) -> Vec<DeviceEvent> {
        self.lock().clone()
    }

    /// Remove and return all collected events.
    #[must_use]
    pub fn take(&self) -> Vec<DeviceEvent> {
        let mut guard = self.lock();
        std::mem::take(&mut *guard)
    }

    /// Remove all collected events.
    pub fn clear(&self) {
        self.lock().clear();
    }

    fn lock(&self) -> MutexGuard<'_, Vec<DeviceEvent>> {
        self.events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl EventSink for CollectingSink {
    fn event(&self, ev: &DeviceEvent) {
        self.lock().push(ev.clone());
    }
}

// ---------------------------------------------------------------------------
// D3-01: device probing and adb failures
// ---------------------------------------------------------------------------

/// `adb` never answered within its timeout.
#[must_use]
pub fn adb_no_answer(detail: &str) -> LocalizedMessage {
    LocalizedMessage::new(
        format!("adb 没有应答：{detail}"),
        format!("adb did not answer: {detail}"),
    )
}

/// No phone on the cable (USB debugging may also be off).
#[must_use]
pub fn no_device_on_cable() -> LocalizedMessage {
    LocalizedMessage::new(
        "数据线上没有设备（也可能 USB 调试没打开）",
        "there is no device on the cable (or USB debugging is off)",
    )
}

/// The phone has not authorised this PC for USB debugging yet.
#[must_use]
pub fn phone_not_authorized() -> LocalizedMessage {
    LocalizedMessage::new(
        "手机还没授权这台电脑，在手机上点「允许」",
        "the phone has not authorised this PC yet -- tap Allow on the phone",
    )
}

/// The device is present but in the wrong state (`offline`, `unauthorized`, ...).
#[must_use]
pub fn wrong_device_state(states: &str) -> LocalizedMessage {
    LocalizedMessage::new(
        format!("设备状态不对：{states}"),
        format!("the device is in the wrong state: {states}"),
    )
}

/// No Android device is in a usable state; `states` is `adb devices` output.
///
/// An empty state list renders as `无` in both languages, matching the legacy
/// `states or "无"` fallback.
#[must_use]
pub fn no_usable_device(states: &str) -> LocalizedMessage {
    let trimmed = states.trim();
    let shown = if trimmed.is_empty() { "无" } else { trimmed };
    LocalizedMessage::new(
        format!("没有可用的安卓设备（adb devices: {shown}）"),
        format!("No usable Android device (adb devices: {shown})"),
    )
}

/// Legacy `find_device` log line naming the selected device.
#[must_use]
pub fn device_selected(label: &str) -> LocalizedMessage {
    LocalizedMessage::plain(&format!("设备: {label}"))
}

/// The explicitly requested serial was not found.
#[must_use]
pub fn serial_not_found(serial: &str) -> LocalizedMessage {
    LocalizedMessage::new(
        format!("找不到序列号为 {serial} 的设备（检查数据线和 USB 调试）"),
        format!("No device with serial {serial} was found (check the cable and USB debugging)"),
    )
}

/// The explicitly requested serial exists but is not in the `device` state.
#[must_use]
pub fn serial_wrong_state(serial: &str, state: &str) -> LocalizedMessage {
    LocalizedMessage::new(
        format!("设备 {serial} 状态不对：{state}"),
        format!("The device {serial} is in the wrong state: {state}"),
    )
}

/// The user cancelled the operation.
#[must_use]
pub fn cancelled() -> LocalizedMessage {
    LocalizedMessage::new("操作已取消", "Operation cancelled")
}

/// Preparation was cancelled before the device session started.
#[must_use]
pub fn prepare_cancelled() -> LocalizedMessage {
    LocalizedMessage::new("准备已取消", "Preparation cancelled")
}

// ---------------------------------------------------------------------------
// D3-02: adb reverse and keep-link log lines
// ---------------------------------------------------------------------------

/// Legacy exit-code rendering (`%s` of an `Option<i32>`; `None` prints `None`).
fn code_text(code: Option<i32>) -> String {
    match code {
        Some(code) => code.to_string(),
        None => "None".to_owned(),
    }
}

/// Legacy `ensure_reverse` log line for one `adb reverse` invocation.
#[must_use]
pub fn reverse_attempt(remote: u16, local: u16, rc: Option<i32>) -> LocalizedMessage {
    let rc_text = code_text(rc);
    LocalizedMessage::plain(&format!(
        "adb reverse tcp:{remote} -> tcp:{local}  (rc={rc_text})"
    ))
}

/// Legacy `ensure_reverse` failure line; `touch` selects the touch channel prefix.
#[must_use]
pub fn reverse_failed(output: &str, touch: bool) -> LocalizedMessage {
    let prefix = if touch {
        "  触摸通道 reverse 失败: "
    } else {
        "  reverse 失败: "
    };
    LocalizedMessage::plain(&format!("{prefix}{}", output.trim()))
}

/// Re-creating the adb reverse mapping failed at the transport level.
#[must_use]
pub fn reverse_transport_failed(detail: &str) -> LocalizedMessage {
    LocalizedMessage::new(
        format!("adb 转发失败：{detail}"),
        format!("adb reverse failed: {detail}"),
    )
}

/// Legacy keep-link line when re-creating the adb reverse mapping failed.
#[must_use]
pub fn keep_link_rebuild_failed(detail: &str) -> LocalizedMessage {
    LocalizedMessage::plain(&format!("  重新建立 adb 转发失败: {detail}"))
}

/// Legacy keep-link line after the phone came back and reverse was restored.
#[must_use]
pub fn keep_link_restored() -> LocalizedMessage {
    LocalizedMessage::plain("手机回来了，adb 转发已经重新建立，等它连上来…")
}

/// Legacy keep-link line after reverse was found missing and re-created.
#[must_use]
pub fn keep_link_rebuilt_waiting() -> LocalizedMessage {
    LocalizedMessage::plain("adb 转发不在了，重新建立了一下，继续等手机连上来")
}

/// Legacy keep-link line when the phone disconnected.
#[must_use]
pub fn keep_link_phone_gone() -> LocalizedMessage {
    LocalizedMessage::plain("手机断开了，等它回来(插回数据线会自动恢复，不用重新点开始投屏)")
}

// ---------------------------------------------------------------------------
// D9-10: bundled APK decision, install and hints
// ---------------------------------------------------------------------------

/// No bundled `DroidExtend.apk` was found next to the program.
#[must_use]
pub fn apk_file_missing() -> LocalizedMessage {
    LocalizedMessage::new(
        "找不到随程序附带的 APK（DroidExtend.apk），这次不改手机端",
        "No DroidExtend.apk next to the program; leaving the phone alone",
    )
}

/// The phone has no app; install the local APK (exact legacy two-argument line).
#[must_use]
pub fn apk_installing_missing(apk: &str, version: &str) -> LocalizedMessage {
    LocalizedMessage::new(
        format!("手机上没有 App，正在安装 {apk}（{version}）…"),
        format!("The app is not on the phone; installing {apk} ({version})..."),
    )
}

/// Version-only variant of [`apk_installing_missing`].
///
/// [`DeviceEvent::ApkInstallingMissing`] carries only the version label, not
/// the APK path, so the event renders the frozen prefix and ellipsis around
/// that label.
#[must_use]
pub fn apk_installing_missing_version(version: &str) -> LocalizedMessage {
    LocalizedMessage::new(
        format!("手机上没有 App，正在安装 {version}…"),
        format!("The app is not on the phone; installing {version}..."),
    )
}

/// Reinstalling the APK because the configuration asks for it.
#[must_use]
pub fn apk_reinstalling(version: &str) -> LocalizedMessage {
    LocalizedMessage::new(
        format!("按设置重新安装 APK（{version}）…"),
        format!("Reinstalling the APK as configured ({version})..."),
    )
}

/// The app is installed but the phone's version could not be read.
#[must_use]
pub fn apk_skip_unknown_version() -> LocalizedMessage {
    LocalizedMessage::new(
        "APK 已安装：跳过安装（查不到手机上的版本号，勾“每次重新安装 APK”可强制重装）",
        "APK installed: skipping (could not read the phone's version; tick Reinstall to force it)",
    )
}

/// The phone already carries the same or a newer version.
#[must_use]
pub fn apk_up_to_date(
    installed_name: &str,
    installed_code: u32,
    local_name: &str,
) -> LocalizedMessage {
    LocalizedMessage::new(
        format!("APK 已是最新（手机 {installed_name} / versionCode {installed_code}，这里 {local_name}）"),
        format!("APK up to date (phone {installed_name} / versionCode {installed_code}, here {local_name})"),
    )
}

/// The phone carries an older app; the user is asked before updating.
#[must_use]
pub fn apk_older(
    installed_name: &str,
    installed_code: u32,
    local_name: &str,
    local_code: u32,
) -> LocalizedMessage {
    LocalizedMessage::new(
        format!("手机上的 App 是旧的：手机 {installed_name}（versionCode {installed_code}），这里是 {local_name}（{local_code}）"),
        format!("The phone's app is older: {installed_name} (versionCode {installed_code}) on the phone, {local_name} ({local_code}) here"),
    )
}

/// Asking the user about the update failed.
#[must_use]
pub fn apk_prompt_failed(detail: &str) -> LocalizedMessage {
    LocalizedMessage::new(
        format!("  询问安装时出错: {detail}"),
        format!("  Asking about the update failed: {detail}"),
    )
}

/// The user declined the update (or the prompt timed out without approval).
#[must_use]
pub fn apk_update_declined() -> LocalizedMessage {
    LocalizedMessage::new(
        "  这次不更新（新旧的界面与协议可能对不上，出问题先更新手机端）",
        "  Not updating this time (old and new can disagree; update the phone app first if anything looks odd)",
    )
}

/// Result line of one `adb install` run.
#[must_use]
pub fn install_result(ok: bool, last_line: &str) -> LocalizedMessage {
    let (zh, en) = if ok {
        ("  安装成功: ", "  Install ok: ")
    } else {
        ("  安装失败: ", "  Install failed: ")
    };
    LocalizedMessage::new(format!("{zh}{last_line}"), format!("{en}{last_line}"))
}

/// The final failure shown when installing the APK failed.
#[must_use]
pub fn apk_install_failed(reason: &str) -> LocalizedMessage {
    LocalizedMessage::new(
        format!("APK 安装失败：{reason}"),
        format!("APK install failed: {reason}"),
    )
}

/// The three known `adb install` failure causes with plain-language hints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InstallHintKind {
    /// `INSTALL_FAILED_VERIFICATION_FAILURE` (Huawei/HarmonyOS Pure mode).
    VerificationFailure,
    /// `INSTALL_FAILED_USER_RESTRICTED` (install restrictions).
    UserRestricted,
    /// `INSTALL_FAILED_INSUFFICIENT_STORAGE`.
    InsufficientStorage,
}

impl InstallHintKind {
    /// The three kinds in legacy matching order.
    pub const ORDERED: [InstallHintKind; 3] = [
        InstallHintKind::VerificationFailure,
        InstallHintKind::UserRestricted,
        InstallHintKind::InsufficientStorage,
    ];

    /// The exact `adb install` output marker for this cause.
    #[must_use]
    pub fn marker(self) -> &'static str {
        match self {
            Self::VerificationFailure => "INSTALL_FAILED_VERIFICATION_FAILURE",
            Self::UserRestricted => "INSTALL_FAILED_USER_RESTRICTED",
            Self::InsufficientStorage => "INSTALL_FAILED_INSUFFICIENT_STORAGE",
        }
    }

    /// The first cause whose marker occurs in `output` (case-insensitive).
    #[must_use]
    pub fn from_output(output: &str) -> Option<Self> {
        let upper = output.to_ascii_uppercase();
        Self::ORDERED
            .into_iter()
            .find(|kind| upper.contains(kind.marker()))
    }
}

/// Frozen plain-language hint for a known `adb install` failure cause.
///
/// The returned message always carries both the Chinese and the English text;
/// `_lang` is kept for the frozen contract signature.
#[must_use]
pub fn install_hint_message(kind: InstallHintKind, _lang: Language) -> Option<LocalizedMessage> {
    let message = match kind {
        InstallHintKind::VerificationFailure => LocalizedMessage::new(
            "华为/鸿蒙的「纯净模式」拦下了安装：到 设置 → 系统和更新 → 纯净模式 里关掉（或允许本次安装），再试一次。",
            "Huawei/HarmonyOS 'Pure mode' blocked the install.  Turn it off under Settings -> System and updates -> Pure mode (or allow this one install) and try again.",
        ),
        InstallHintKind::UserRestricted => LocalizedMessage::new(
            "手机上的安装限制（纯净模式 / 家长控制 / 应用锁）拦下了安装，先解除限制再试。",
            "An install restriction on the phone (Pure mode, parental controls, app lock) blocked it -- lift the restriction and try again.",
        ),
        InstallHintKind::InsufficientStorage => LocalizedMessage::new(
            "手机存储空间不够，清出几百 MB 再试。",
            "The phone is out of storage -- free a few hundred MB and try again.",
        ),
    };
    Some(message)
}

/// The first matching frozen install hint for raw `adb install` output.
#[must_use]
pub fn install_hint(output: &str, lang: Language) -> Option<LocalizedMessage> {
    InstallHintKind::from_output(output).and_then(|kind| install_hint_message(kind, lang))
}

// ---------------------------------------------------------------------------
// Huawei and USB hints
// ---------------------------------------------------------------------------

/// The five-line Huawei checklist shown when a Huawei phone is involved.
#[must_use]
pub fn huawei_hints(lang: Language) -> [String; 5] {
    match lang {
        Language::En => [
            "Huawei devices: three things to check first:".to_owned(),
            "  1. In Developer options turn on 'Allow ADB debugging in charge only mode'; then set USB preferences to 'File transfer', because adb cannot see a phone that stayed in charge-only mode.".to_owned(),
            format!(
                "  2. Get hdc out of the way: DevEco Studio, Huawei PC Manager and HiSuite all start hdc, which shares port {} with adb and takes the device away.",
                crate::HDC_PORT
            ),
            "  3. If the phone-side app will not install, check Settings -> System and updates -> Pure mode: it blocks APKs from outside AppGallery.".to_owned(),
            format!("  Full checklist: {}", crate::HUAWEI_DOC_URL),
        ],
        Language::Zh | Language::Auto => [
            "华为设备请先确认三件事：".to_owned(),
            "  1. 开发者选项里打开「仅充电时允许 ADB 调试」；插线后通知栏把 USB 用途改成「传输文件」，停在「仅充电」时 adb 看不到手机。".to_owned(),
            format!(
                "  2. 关掉 hdc：DevEco Studio、华为电脑管家、HiSuite 都会启动 hdc，它和 adb 共用 {} 端口，会把设备抢走。",
                crate::HDC_PORT
            ),
            "  3. 手机端 App 装不上时，检查「设置 → 系统和更新 → 纯净模式」，它会拦截应用市场以外来源的安装包。".to_owned(),
            format!("  详细排查：{}", crate::HUAWEI_DOC_URL),
        ],
    }
}

/// Hint for an empty `adb devices` result: charge-only mode, or missing USB driver.
///
/// With at least one device there is nothing to say and both slots are empty.
/// `problems` rows are `(status, class, friendly_name)`; at most the first three
/// names are listed, joined with `、` in both languages.
#[must_use]
pub fn usb_mode_hint(
    device_count: usize,
    problems: &[(String, String, String)],
) -> LocalizedMessage {
    if device_count > 0 {
        return LocalizedMessage::new("", "");
    }
    if problems.is_empty() {
        return LocalizedMessage::new(
            "没有检测到手机。最常见的原因是手机插上后停在「仅充电」模式：下拉通知栏，把「USB 用途」改成「传输文件 / MTP」，adb 才能看到它。",
            r#"No phone detected.  The usual reason is that the phone is still in "Charge only" mode: pull down the notification shade and change "USB preferences" to "File transfer / MTP" so adb can see it."#,
        );
    }
    let count = problems.len();
    let names = problems
        .iter()
        .take(3)
        .map(|problem| problem.2.as_str())
        .collect::<Vec<_>>()
        .join("、");
    LocalizedMessage::new(
        format!("设备管理器里有 {count} 个无法识别的设备，看着像这台手机：{names}。多半是缺 USB 驱动。"),
        format!("Device Manager lists {count} unrecognised devices that look like this phone: {names}.  Most likely the USB driver is missing."),
    )
}

/// Warning when Huawei's hdc bridge is running or holds port 8710.
///
/// `processes` are running hdc process names; when non-empty they are joined
/// with `、` and take precedence over `who` (the port holder).  With neither
/// processes nor a holder there is no conflict and both slots are empty.
#[must_use]
pub fn hdc_conflict(processes: &[String], who: &str) -> LocalizedMessage {
    if processes.is_empty() && who.is_empty() {
        return LocalizedMessage::new("", "");
    }
    let who_text = if processes.is_empty() {
        who.to_owned()
    } else {
        processes.join("、")
    };
    let port = crate::HDC_PORT;
    LocalizedMessage::new(
        format!("检测到华为的 hdc（{who_text}），并且端口 {port} 被占：hdc 会把设备从 adb 手里抢走，插着线也看不到手机。先退出 DevEco Studio / 华为电脑管家 / HiSuite，结束 hdc 进程，再重新插拔数据线。"),
        format!("Huawei's hdc bridge is running ({who_text}) and port {port} is taken: hdc takes the device away from adb, so a plugged-in phone stays invisible.  Quit DevEco Studio / Huawei PC Manager / HiSuite, end the hdc process, then unplug and replug the cable."),
    )
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// Legacy `name or "?"` fallback for version names.
fn name_or_unknown(name: Option<&str>) -> &str {
    match name {
        Some(name) if !name.is_empty() => name,
        _ => "?",
    }
}

/// Legacy hard-coded `已启动手机端 App (rc=%s)` line.
fn app_launched(code: Option<i32>) -> LocalizedMessage {
    let rc_text = code_text(code);
    LocalizedMessage::plain(&format!("已启动手机端 App (rc={rc_text})"))
}

/// Hard-coded `已停止手机端 App (rc=%s)` line for [`DeviceEvent::AppForceStop`].
fn app_force_stop(code: Option<i32>) -> LocalizedMessage {
    let rc_text = code_text(code);
    LocalizedMessage::plain(&format!("已停止手机端 App (rc={rc_text})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_text(msg: &LocalizedMessage, zh: &str, en: &str) {
        assert_eq!(msg.zh.as_str(), zh);
        assert_eq!(msg.en.as_str(), en);
        assert_eq!(msg.text(Language::Zh), zh);
        assert_eq!(msg.text(Language::En), en);
        assert_eq!(msg.text(Language::Auto), zh);
    }

    fn assert_plain(msg: &LocalizedMessage, text: &str) {
        assert_text(msg, text, text);
    }

    fn hints_as_str(hints: &[String; 5]) -> [&str; 5] {
        [
            hints[0].as_str(),
            hints[1].as_str(),
            hints[2].as_str(),
            hints[3].as_str(),
            hints[4].as_str(),
        ]
    }

    fn problem(status: &str, class: &str, name: &str) -> (String, String, String) {
        (status.to_owned(), class.to_owned(), name.to_owned())
    }

    fn info_event(text: &str) -> DeviceEvent {
        DeviceEvent::Info(text.to_owned())
    }

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn localized_message_selects_language_and_plain_matches_both() {
        let msg = LocalizedMessage::new("你好", "hello");
        assert_eq!(msg.text(Language::Zh), "你好");
        assert_eq!(msg.text(Language::En), "hello");
        assert_eq!(msg.text(Language::Auto), "你好");
        assert_eq!(msg.clone(), msg);
        assert_ne!(
            LocalizedMessage::new("a", "b"),
            LocalizedMessage::new("a", "c")
        );

        let plain = LocalizedMessage::plain("硬编码中文");
        assert_eq!(plain.zh, "硬编码中文");
        assert_eq!(plain.en, "硬编码中文");
        assert_eq!(plain.text(Language::En), "硬编码中文");
        assert_eq!(plain.text(Language::Auto), "硬编码中文");
        assert!(!plain.is_empty());
        assert!(LocalizedMessage::new("", "").is_empty());
        assert!(!LocalizedMessage::new("zh", "").is_empty());
        assert!(!LocalizedMessage::new("", "en").is_empty());
    }

    #[test]
    fn device_failure_new_and_text() {
        let failure = DeviceFailure::new(no_device_on_cable());
        assert_eq!(
            failure.text(Language::Zh),
            "数据线上没有设备（也可能 USB 调试没打开）"
        );
        assert_eq!(
            failure.text(Language::En),
            "there is no device on the cable (or USB debugging is off)"
        );
        assert_eq!(
            failure.text(Language::Auto),
            "数据线上没有设备（也可能 USB 调试没打开）"
        );
        assert_eq!(failure.diagnostic(), "device operation failed");
        assert_eq!(failure.to_string(), "device operation failed");
        assert!(std::error::Error::source(&failure).is_none());
    }

    #[test]
    fn device_failure_separates_user_text_from_diagnostics() {
        let mut failure = DeviceFailure::with_source(
            LocalizedMessage::new("机密中文用户提示", "SECRET USER TEXT"),
            DxError::adb(Some(1), "raw boom"),
        );
        failure.detail = Some("stderr: permission denied".to_owned());
        let diagnostic = failure.diagnostic();
        assert!(diagnostic.contains("device operation failed"));
        assert!(diagnostic.contains("adb failed (code 1): raw boom"));
        assert!(diagnostic.contains("stderr: permission denied"));
        assert!(!diagnostic.contains("机密中文用户提示"));
        assert!(!diagnostic.contains("SECRET USER TEXT"));
        assert_eq!(failure.to_string(), diagnostic);
        let source = std::error::Error::source(&failure).expect("source is present");
        assert_eq!(source.to_string(), "adb failed (code 1): raw boom");
    }

    #[test]
    fn device_failure_constructors() {
        let with_detail = DeviceFailure::with_detail(phone_not_authorized(), "raw adb output");
        assert_eq!(
            with_detail.text(Language::En),
            "the phone has not authorised this PC yet -- tap Allow on the phone"
        );
        assert_eq!(
            with_detail.diagnostic(),
            "device operation failed (detail: raw adb output)"
        );
        assert!(std::error::Error::source(&with_detail).is_none());

        let with_source = DeviceFailure::with_source(cancelled(), DxError::other("inner"));
        assert_eq!(with_source.diagnostic(), "device operation failed: inner");

        let empty_detail = DeviceFailure::with_detail(cancelled(), "");
        assert_eq!(empty_detail.diagnostic(), "device operation failed");
    }

    #[test]
    fn device_failure_converts_into_dx_error() {
        let failure =
            DeviceFailure::with_source(no_device_on_cable(), DxError::adb(Some(2), "still here"));
        let error: DxError = failure.into();
        assert_eq!(error.to_string(), "adb failed (code 2): still here");

        let failure = DeviceFailure::with_detail(no_device_on_cable(), "extra detail");
        let error: DxError = failure.into();
        let text = error.to_string();
        assert!(text.contains("device operation failed"));
        assert!(text.contains("extra detail"));
        assert!(!text.contains("数据线上没有设备"));
        assert!(!text.contains("there is no device"));
    }

    #[test]
    fn frozen_adb_no_answer() {
        assert_text(
            &adb_no_answer("timed out after 20s"),
            "adb 没有应答：timed out after 20s",
            "adb did not answer: timed out after 20s",
        );
    }

    #[test]
    fn frozen_device_probe_messages() {
        assert_text(
            &no_device_on_cable(),
            "数据线上没有设备（也可能 USB 调试没打开）",
            "there is no device on the cable (or USB debugging is off)",
        );
        assert_text(
            &phone_not_authorized(),
            "手机还没授权这台电脑，在手机上点「允许」",
            "the phone has not authorised this PC yet -- tap Allow on the phone",
        );
        assert_text(
            &wrong_device_state("serial-a=offline serial-b=unauthorized"),
            "设备状态不对：serial-a=offline serial-b=unauthorized",
            "the device is in the wrong state: serial-a=offline serial-b=unauthorized",
        );
        assert_text(
            &no_usable_device("serial-a=offline"),
            "没有可用的安卓设备（adb devices: serial-a=offline）",
            "No usable Android device (adb devices: serial-a=offline)",
        );
        assert_text(
            &no_usable_device(""),
            "没有可用的安卓设备（adb devices: 无）",
            "No usable Android device (adb devices: 无)",
        );
        assert_text(
            &no_usable_device("   "),
            "没有可用的安卓设备（adb devices: 无）",
            "No usable Android device (adb devices: 无)",
        );
        assert_plain(
            &device_selected("Pixel 9 [device] abc"),
            "设备: Pixel 9 [device] abc",
        );
    }

    #[test]
    fn serial_and_cancel_helpers_are_bilingual() {
        assert_text(
            &serial_not_found("abc123"),
            "找不到序列号为 abc123 的设备（检查数据线和 USB 调试）",
            "No device with serial abc123 was found (check the cable and USB debugging)",
        );
        assert_text(
            &serial_wrong_state("abc123", "unauthorized"),
            "设备 abc123 状态不对：unauthorized",
            "The device abc123 is in the wrong state: unauthorized",
        );
        assert_text(&cancelled(), "操作已取消", "Operation cancelled");
        assert_text(&prepare_cancelled(), "准备已取消", "Preparation cancelled");
    }

    #[test]
    fn frozen_reverse_log_lines() {
        assert_plain(
            &reverse_attempt(27183, 27183, Some(0)),
            "adb reverse tcp:27183 -> tcp:27183  (rc=0)",
        );
        assert_plain(
            &reverse_attempt(27184, 27184, Some(0)),
            "adb reverse tcp:27184 -> tcp:27184  (rc=0)",
        );
        assert_plain(
            &reverse_attempt(27183, 27184, Some(1)),
            "adb reverse tcp:27183 -> tcp:27184  (rc=1)",
        );
        assert_plain(
            &reverse_attempt(27183, 27183, None),
            "adb reverse tcp:27183 -> tcp:27183  (rc=None)",
        );
        assert_plain(
            &reverse_failed("  cannot bind 3000\n", false),
            "  reverse 失败: cannot bind 3000",
        );
        assert_plain(
            &reverse_failed("  cannot bind 3001\n", true),
            "  触摸通道 reverse 失败: cannot bind 3001",
        );
        assert_plain(&reverse_failed("", false), "  reverse 失败: ");
    }

    #[test]
    fn reverse_transport_failed_is_bilingual() {
        assert_text(
            &reverse_transport_failed("adb server died"),
            "adb 转发失败：adb server died",
            "adb reverse failed: adb server died",
        );
    }

    #[test]
    fn frozen_keep_link_lines() {
        assert_plain(
            &keep_link_rebuild_failed("adb server died"),
            "  重新建立 adb 转发失败: adb server died",
        );
        assert_plain(
            &keep_link_restored(),
            "手机回来了，adb 转发已经重新建立，等它连上来…",
        );
        assert_plain(
            &keep_link_rebuilt_waiting(),
            "adb 转发不在了，重新建立了一下，继续等手机连上来",
        );
        assert_plain(
            &keep_link_phone_gone(),
            "手机断开了，等它回来(插回数据线会自动恢复，不用重新点开始投屏)",
        );
    }

    #[test]
    fn frozen_apk_decision_messages() {
        assert_text(
            &apk_file_missing(),
            "找不到随程序附带的 APK（DroidExtend.apk），这次不改手机端",
            "No DroidExtend.apk next to the program; leaving the phone alone",
        );
        assert_text(
            &apk_installing_missing("/opt/dx/DroidExtend.apk", "3.0.0-beta.2"),
            "手机上没有 App，正在安装 /opt/dx/DroidExtend.apk（3.0.0-beta.2）…",
            "The app is not on the phone; installing /opt/dx/DroidExtend.apk (3.0.0-beta.2)...",
        );
        assert_text(
            &apk_reinstalling("3.0.0-beta.2"),
            "按设置重新安装 APK（3.0.0-beta.2）…",
            "Reinstalling the APK as configured (3.0.0-beta.2)...",
        );
        assert_text(
            &apk_skip_unknown_version(),
            "APK 已安装：跳过安装（查不到手机上的版本号，勾“每次重新安装 APK”可强制重装）",
            "APK installed: skipping (could not read the phone's version; tick Reinstall to force it)",
        );
        assert_text(
            &apk_up_to_date("2.4.9", 66, "3.0.0-beta.2"),
            "APK 已是最新（手机 2.4.9 / versionCode 66，这里 3.0.0-beta.2）",
            "APK up to date (phone 2.4.9 / versionCode 66, here 3.0.0-beta.2)",
        );
        assert_text(
            &apk_older("2.4.9", 66, "3.0.0-beta.2", 67),
            "手机上的 App 是旧的：手机 2.4.9（versionCode 66），这里是 3.0.0-beta.2（67）",
            "The phone's app is older: 2.4.9 (versionCode 66) on the phone, 3.0.0-beta.2 (67) here",
        );
        assert_text(
            &apk_prompt_failed("dialog closed"),
            "  询问安装时出错: dialog closed",
            "  Asking about the update failed: dialog closed",
        );
        assert_text(
            &apk_update_declined(),
            "  这次不更新（新旧的界面与协议可能对不上，出问题先更新手机端）",
            "  Not updating this time (old and new can disagree; update the phone app first if anything looks odd)",
        );
        assert_text(
            &install_result(true, "Success"),
            "  安装成功: Success",
            "  Install ok: Success",
        );
        assert_text(
            &install_result(false, "Failure [INSTALL_FAILED_VERIFICATION_FAILURE]"),
            "  安装失败: Failure [INSTALL_FAILED_VERIFICATION_FAILURE]",
            "  Install failed: Failure [INSTALL_FAILED_VERIFICATION_FAILURE]",
        );
        assert_text(
            &apk_install_failed("Failure [INSTALL_FAILED_VERIFICATION_FAILURE]"),
            "APK 安装失败：Failure [INSTALL_FAILED_VERIFICATION_FAILURE]",
            "APK install failed: Failure [INSTALL_FAILED_VERIFICATION_FAILURE]",
        );
    }

    #[test]
    fn install_hints_are_frozen_bilingual_messages() {
        let verification = install_hint_message(InstallHintKind::VerificationFailure, Language::Zh)
            .expect("known kind has a hint");
        assert_text(
            &verification,
            "华为/鸿蒙的「纯净模式」拦下了安装：到 设置 → 系统和更新 → 纯净模式 里关掉（或允许本次安装），再试一次。",
            "Huawei/HarmonyOS 'Pure mode' blocked the install.  Turn it off under Settings -> System and updates -> Pure mode (or allow this one install) and try again.",
        );
        assert_eq!(
            install_hint_message(InstallHintKind::VerificationFailure, Language::En),
            Some(verification)
        );

        let restricted = install_hint_message(InstallHintKind::UserRestricted, Language::En)
            .expect("known kind has a hint");
        assert_text(
            &restricted,
            "手机上的安装限制（纯净模式 / 家长控制 / 应用锁）拦下了安装，先解除限制再试。",
            "An install restriction on the phone (Pure mode, parental controls, app lock) blocked it -- lift the restriction and try again.",
        );
        assert_eq!(
            install_hint_message(InstallHintKind::UserRestricted, Language::Zh),
            Some(restricted)
        );

        let storage = install_hint_message(InstallHintKind::InsufficientStorage, Language::Auto)
            .expect("known kind has a hint");
        assert_text(
            &storage,
            "手机存储空间不够，清出几百 MB 再试。",
            "The phone is out of storage -- free a few hundred MB and try again.",
        );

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
    }

    #[test]
    fn install_hint_matches_case_insensitively_in_legacy_order() {
        let user = install_hint("Failure [install_failed_user_restricted]", Language::Zh)
            .expect("user restriction hint");
        assert_eq!(
            user,
            install_hint_message(InstallHintKind::UserRestricted, Language::Zh)
                .expect("known kind has a hint")
        );

        let storage = install_hint(
            "  INSTALL_FAILED_INSUFFICIENT_STORAGE: no space",
            Language::En,
        )
        .expect("storage hint");
        assert_eq!(
            storage,
            install_hint_message(InstallHintKind::InsufficientStorage, Language::En)
                .expect("known kind has a hint")
        );

        let two = install_hint(
            "INSTALL_FAILED_INSUFFICIENT_STORAGE then INSTALL_FAILED_USER_RESTRICTED",
            Language::Zh,
        )
        .expect("restriction hint wins over storage");
        assert_eq!(
            two,
            install_hint_message(InstallHintKind::UserRestricted, Language::Zh)
                .expect("known kind has a hint")
        );

        let lower = install_hint(
            "install_failed_user_restricted install_failed_verification_failure",
            Language::En,
        )
        .expect("verification hint comes first");
        assert_eq!(
            lower,
            install_hint_message(InstallHintKind::VerificationFailure, Language::En)
                .expect("known kind has a hint")
        );

        assert!(install_hint("Success", Language::Zh).is_none());
        assert!(install_hint("", Language::En).is_none());
        assert!(install_hint("Failure [INSTALL_FAILED_OTHER]", Language::Zh).is_none());
    }

    #[test]
    fn huawei_hints_are_frozen_for_both_languages() {
        assert_eq!(
            hints_as_str(&huawei_hints(Language::Zh)),
            [
                "华为设备请先确认三件事：",
                "  1. 开发者选项里打开「仅充电时允许 ADB 调试」；插线后通知栏把 USB 用途改成「传输文件」，停在「仅充电」时 adb 看不到手机。",
                "  2. 关掉 hdc：DevEco Studio、华为电脑管家、HiSuite 都会启动 hdc，它和 adb 共用 8710 端口，会把设备抢走。",
                "  3. 手机端 App 装不上时，检查「设置 → 系统和更新 → 纯净模式」，它会拦截应用市场以外来源的安装包。",
                "  详细排查：https://github.com/Blank2007/DroidExtend/blob/main/docs/HUAWEI.md",
            ]
        );
        assert_eq!(
            hints_as_str(&huawei_hints(Language::En)),
            [
                "Huawei devices: three things to check first:",
                "  1. In Developer options turn on 'Allow ADB debugging in charge only mode'; then set USB preferences to 'File transfer', because adb cannot see a phone that stayed in charge-only mode.",
                "  2. Get hdc out of the way: DevEco Studio, Huawei PC Manager and HiSuite all start hdc, which shares port 8710 with adb and takes the device away.",
                "  3. If the phone-side app will not install, check Settings -> System and updates -> Pure mode: it blocks APKs from outside AppGallery.",
                "  Full checklist: https://github.com/Blank2007/DroidExtend/blob/main/docs/HUAWEI.md",
            ]
        );
        assert_eq!(huawei_hints(Language::Auto), huawei_hints(Language::Zh));
    }

    #[test]
    fn usb_mode_hint_covers_devices_problems_and_charge_only() {
        let problems = [
            problem("Error", "USB", "Unknown device A"),
            problem("Error", "USB", "Unknown USB composite device"),
            problem("Error", "AndroidUsbDeviceClass", "Android phone"),
            problem("Error", "USB", "Fourth device not listed"),
        ];
        let with_devices = usb_mode_hint(1, &problems);
        assert_eq!(with_devices, LocalizedMessage::new("", ""));
        assert!(with_devices.is_empty());
        assert!(usb_mode_hint(2, &[]).is_empty());

        assert_text(
            &usb_mode_hint(0, &[]),
            "没有检测到手机。最常见的原因是手机插上后停在「仅充电」模式：下拉通知栏，把「USB 用途」改成「传输文件 / MTP」，adb 才能看到它。",
            "No phone detected.  The usual reason is that the phone is still in \"Charge only\" mode: pull down the notification shade and change \"USB preferences\" to \"File transfer / MTP\" so adb can see it.",
        );

        assert_text(
            &usb_mode_hint(0, &problems),
            "设备管理器里有 4 个无法识别的设备，看着像这台手机：Unknown device A、Unknown USB composite device、Android phone。多半是缺 USB 驱动。",
            "Device Manager lists 4 unrecognised devices that look like this phone: Unknown device A、Unknown USB composite device、Android phone.  Most likely the USB driver is missing.",
        );

        let single = usb_mode_hint(0, &[problem("Error", "USB", "Unknown device")]);
        assert_text(
            &single,
            "设备管理器里有 1 个无法识别的设备，看着像这台手机：Unknown device。多半是缺 USB 驱动。",
            "Device Manager lists 1 unrecognised devices that look like this phone: Unknown device.  Most likely the USB driver is missing.",
        );
    }

    #[test]
    fn hdc_conflict_uses_processes_then_holder_and_is_bilingual() {
        assert_eq!(hdc_conflict(&[], ""), LocalizedMessage::new("", ""));

        let processes = ["hdc.exe (1001)".to_owned(), "hdc.exe (1002)".to_owned()];
        let from_processes = hdc_conflict(&processes, "ignored-holder");
        assert_text(
            &from_processes,
            "检测到华为的 hdc（hdc.exe (1001)、hdc.exe (1002)），并且端口 8710 被占：hdc 会把设备从 adb 手里抢走，插着线也看不到手机。先退出 DevEco Studio / 华为电脑管家 / HiSuite，结束 hdc 进程，再重新插拔数据线。",
            "Huawei's hdc bridge is running (hdc.exe (1001)、hdc.exe (1002)) and port 8710 is taken: hdc takes the device away from adb, so a plugged-in phone stays invisible.  Quit DevEco Studio / Huawei PC Manager / HiSuite, end the hdc process, then unplug and replug the cable.",
        );
        assert!(!from_processes.zh.contains("ignored-holder"));
        assert!(!from_processes.en.contains("ignored-holder"));

        assert_text(
            &hdc_conflict(&[], "hdc.exe (2002)"),
            "检测到华为的 hdc（hdc.exe (2002)），并且端口 8710 被占：hdc 会把设备从 adb 手里抢走，插着线也看不到手机。先退出 DevEco Studio / 华为电脑管家 / HiSuite，结束 hdc 进程，再重新插拔数据线。",
            "Huawei's hdc bridge is running (hdc.exe (2002)) and port 8710 is taken: hdc takes the device away from adb, so a plugged-in phone stays invisible.  Quit DevEco Studio / Huawei PC Manager / HiSuite, end the hdc process, then unplug and replug the cable.",
        );
    }

    #[test]
    fn device_event_render_reverse_variants() {
        let attempt = DeviceEvent::ReverseAttempt {
            remote: 27183,
            local: 27183,
            rc: Some(0),
            touch: false,
        };
        assert_plain(
            &attempt.render(Language::En),
            "adb reverse tcp:27183 -> tcp:27183  (rc=0)",
        );

        let touch_attempt = DeviceEvent::ReverseAttempt {
            remote: 27184,
            local: 27184,
            rc: Some(1),
            touch: true,
        };
        assert_plain(
            &touch_attempt.render(Language::Zh),
            "adb reverse tcp:27184 -> tcp:27184  (rc=1)",
        );

        let no_code = DeviceEvent::ReverseAttempt {
            remote: 27183,
            local: 27183,
            rc: None,
            touch: false,
        };
        assert_plain(
            &no_code.render(Language::Zh),
            "adb reverse tcp:27183 -> tcp:27183  (rc=None)",
        );

        let failed = DeviceEvent::ReverseFailed {
            remote: 27183,
            output: "  cannot bind 3000\n".to_owned(),
            touch: false,
        };
        assert_plain(
            &failed.render(Language::Zh),
            "  reverse 失败: cannot bind 3000",
        );

        let touch_failed = DeviceEvent::ReverseFailed {
            remote: 27184,
            output: " refused \n".to_owned(),
            touch: true,
        };
        assert_plain(
            &touch_failed.render(Language::Zh),
            "  触摸通道 reverse 失败: refused",
        );

        let transport = DeviceEvent::ReverseTransportError {
            message: "adb server died".to_owned(),
        };
        assert_text(
            &transport.render(Language::Zh),
            "adb 转发失败：adb server died",
            "adb reverse failed: adb server died",
        );
        assert_eq!(
            transport.render(Language::En),
            reverse_transport_failed("adb server died")
        );
    }

    #[test]
    fn device_event_render_apk_variants() {
        assert_text(
            &DeviceEvent::ApkFileMissing.render(Language::Zh),
            "找不到随程序附带的 APK（DroidExtend.apk），这次不改手机端",
            "No DroidExtend.apk next to the program; leaving the phone alone",
        );
        assert_text(
            &DeviceEvent::ApkInstallingMissing {
                version: "3.0.0-beta.2".to_owned(),
            }
            .render(Language::Zh),
            "手机上没有 App，正在安装 3.0.0-beta.2…",
            "The app is not on the phone; installing 3.0.0-beta.2...",
        );
        assert_text(
            &DeviceEvent::ApkReinstalling {
                version: "3.0.0-beta.2".to_owned(),
            }
            .render(Language::Zh),
            "按设置重新安装 APK（3.0.0-beta.2）…",
            "Reinstalling the APK as configured (3.0.0-beta.2)...",
        );
        assert_text(
            &DeviceEvent::ApkSkipUnknownVersion.render(Language::En),
            "APK 已安装：跳过安装（查不到手机上的版本号，勾“每次重新安装 APK”可强制重装）",
            "APK installed: skipping (could not read the phone's version; tick Reinstall to force it)",
        );
        assert_text(
            &DeviceEvent::ApkUpToDate {
                installed_code: 66,
                installed_name: Some("2.4.9".to_owned()),
                local_name: Some("3.0.0-beta.2".to_owned()),
            }
            .render(Language::Zh),
            "APK 已是最新（手机 2.4.9 / versionCode 66，这里 3.0.0-beta.2）",
            "APK up to date (phone 2.4.9 / versionCode 66, here 3.0.0-beta.2)",
        );
        let unknown_names = DeviceEvent::ApkUpToDate {
            installed_code: 0,
            installed_name: None,
            local_name: Some(String::new()),
        };
        assert_text(
            &unknown_names.render(Language::Zh),
            "APK 已是最新（手机 ? / versionCode 0，这里 ?）",
            "APK up to date (phone ? / versionCode 0, here ?)",
        );
        assert_text(
            &DeviceEvent::ApkOlder {
                installed_code: 66,
                installed_name: Some("2.4.9".to_owned()),
                local_code: 67,
                local_name: Some("3.0.0-beta.2".to_owned()),
            }
            .render(Language::En),
            "手机上的 App 是旧的：手机 2.4.9（versionCode 66），这里是 3.0.0-beta.2（67）",
            "The phone's app is older: 2.4.9 (versionCode 66) on the phone, 3.0.0-beta.2 (67) here",
        );
        let older_unknown = DeviceEvent::ApkOlder {
            installed_code: 1,
            installed_name: None,
            local_code: 2,
            local_name: None,
        };
        assert_text(
            &older_unknown.render(Language::Zh),
            "手机上的 App 是旧的：手机 ?（versionCode 1），这里是 ?（2）",
            "The phone's app is older: ? (versionCode 1) on the phone, ? (2) here",
        );
        assert_text(
            &DeviceEvent::ApkPromptFailed {
                detail: "timeout".to_owned(),
            }
            .render(Language::Zh),
            "  询问安装时出错: timeout",
            "  Asking about the update failed: timeout",
        );
        assert_text(
            &DeviceEvent::ApkUpdateDeclined.render(Language::Zh),
            "  这次不更新（新旧的界面与协议可能对不上，出问题先更新手机端）",
            "  Not updating this time (old and new can disagree; update the phone app first if anything looks odd)",
        );
        assert_text(
            &DeviceEvent::ApkInstalling {
                version: "3.0.0-beta.2".to_owned(),
                reinstall: true,
            }
            .render(Language::Zh),
            "按设置重新安装 APK（3.0.0-beta.2）…",
            "Reinstalling the APK as configured (3.0.0-beta.2)...",
        );
        assert_text(
            &DeviceEvent::ApkInstalling {
                version: "3.0.0-beta.2".to_owned(),
                reinstall: false,
            }
            .render(Language::Zh),
            "手机上没有 App，正在安装 3.0.0-beta.2…",
            "The app is not on the phone; installing 3.0.0-beta.2...",
        );
        assert_text(
            &DeviceEvent::InstallResult {
                ok: true,
                last_line: "Success".to_owned(),
            }
            .render(Language::Zh),
            "  安装成功: Success",
            "  Install ok: Success",
        );
        assert_text(
            &DeviceEvent::InstallResult {
                ok: false,
                last_line: "Failure [INSTALL_FAILED_VERIFICATION_FAILURE]".to_owned(),
            }
            .render(Language::En),
            "  安装失败: Failure [INSTALL_FAILED_VERIFICATION_FAILURE]",
            "  Install failed: Failure [INSTALL_FAILED_VERIFICATION_FAILURE]",
        );
        let hint = LocalizedMessage::new("提示", "hint");
        assert_eq!(
            DeviceEvent::InstallHint {
                message: hint.clone(),
            }
            .render(Language::Zh),
            hint
        );
        assert_eq!(
            DeviceEvent::InstallHint { message: hint }.render(Language::En),
            LocalizedMessage::new("提示", "hint")
        );
    }

    #[test]
    fn device_event_render_auto_matches_chinese() {
        let events = [
            DeviceEvent::ApkFileMissing,
            DeviceEvent::ApkUpToDate {
                installed_code: 3,
                installed_name: Some("1.0".to_owned()),
                local_name: None,
            },
            DeviceEvent::ApkUpdateDeclined,
            DeviceEvent::InstallHint {
                message: LocalizedMessage::new("中", "en"),
            },
            DeviceEvent::Info("旧日志".to_owned()),
        ];
        for event in &events {
            let auto = event.render(Language::Auto);
            let zh = event.render(Language::Zh);
            assert_eq!(auto, zh);
            assert_eq!(auto.text(Language::Auto), zh.text(Language::Zh));
        }
    }

    #[test]
    fn device_event_render_app_and_info() {
        assert_plain(
            &DeviceEvent::AppForceStop { code: Some(0) }.render(Language::Zh),
            "已停止手机端 App (rc=0)",
        );
        assert_plain(
            &DeviceEvent::AppForceStop { code: None }.render(Language::En),
            "已停止手机端 App (rc=None)",
        );
        assert_plain(
            &DeviceEvent::AppLaunched {
                code: Some(0),
                output: "ok".to_owned(),
            }
            .render(Language::Zh),
            "已启动手机端 App (rc=0)",
        );
        assert_plain(
            &DeviceEvent::AppLaunched {
                code: None,
                output: String::new(),
            }
            .render(Language::En),
            "已启动手机端 App (rc=None)",
        );
        assert_plain(
            &DeviceEvent::Info("自定义中文端口行".to_owned()).render(Language::En),
            "自定义中文端口行",
        );
    }

    #[test]
    fn sinks_discard_collect_take_and_clear() {
        assert_send_sync::<NoopSink>();
        assert_send_sync::<CollectingSink>();

        fn defaulted<T: Default>() -> T {
            T::default()
        }
        let noop = NoopSink;
        let noop_default: NoopSink = defaulted();
        let sink: &dyn EventSink = &noop;
        sink.event(&info_event("ignored"));
        let sink: &dyn EventSink = &noop_default;
        sink.event(&info_event("ignored too"));

        let collecting = CollectingSink::new();
        assert!(collecting.events().is_empty());
        let default_sink: CollectingSink = CollectingSink::default();
        assert!(default_sink.events().is_empty());

        let sink: &dyn EventSink = &collecting;
        sink.event(&info_event("first"));
        sink.event(&info_event("second"));
        assert_eq!(
            collecting.events(),
            vec![info_event("first"), info_event("second")]
        );
        assert_eq!(collecting.events().len(), 2);
        assert_eq!(
            collecting.take(),
            vec![info_event("first"), info_event("second")]
        );
        assert!(collecting.events().is_empty());
        collecting.event(&info_event("third"));
        collecting.clear();
        assert!(collecting.events().is_empty());

        let shared = std::sync::Arc::new(CollectingSink::new());
        let clone = std::sync::Arc::clone(&shared);
        let handle = std::thread::spawn(move || {
            clone.event(&info_event("from thread"));
        });
        handle.join().expect("collector thread");
        assert_eq!(shared.events(), vec![info_event("from thread")]);
    }
}
