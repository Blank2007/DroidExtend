//! Bundled APK handling: version reading, install decisions, updates and installs.
//!
//! This module is the Rust counterpart of the legacy `host/apkver.py` and the
//! APK parts of `host/adb.py` / `host/session.py` (`_prepare_apk`, `_install_apk`,
//! `install_hint`). It is split into four parts:
//!
//! * [`try_read_apk_version`] / [`read_apk_version`] read `versionCode` and
//!   `versionName` from the binary `AndroidManifest.xml` inside the APK (a ZIP
//!   archive) using the hand-written readers in the private `zip`, `axml` and
//!   `inflate` submodules. Reading never writes to disk and enforces hard size
//!   and entry limits (compressed entry <= 4 MiB, uncompressed entry <= 8 MiB,
//!   at most 4096 entries, CRC32 verified, ZIP64/encrypted/multi-disk archives
//!   rejected).
//! * [`parse_installed_version`] extracts the same fields from `dumpsys package`
//!   output, and [`decide_apk_action`] is the pure decision table.
//! * [`Adb::install`], [`Adb::uninstall`], [`Adb::is_installed`] and
//!   [`Adb::installed_version`] wrap the adb commands; [`install_apk`] adds the
//!   event reporting, install hints and the failure type; [`uninstall_app`]
//!   exposes package uninstall for the CLI.
//! * [`prepare_apk`] runs the full check/install/update-confirmation flow used by
//!   [`crate::prepare::prepare_device`].
//!
//! The update prompt is injected through [`UpdatePrompt`] so `dx-device` never
//! blocks on a UI: the caller (CLI or future WebView) decides how to ask and
//! returns an explicit [`PromptOutcome`].

mod axml;
mod inflate;
mod zip;

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use dx_core::DxError;

use crate::adb::Adb;
use crate::locator::locate_apk;
use crate::messages::{
    adb_no_answer, apk_install_failed, cancelled, prepare_cancelled, DeviceEvent, DeviceFailure,
    EventSink, Language, LocalizedMessage,
};
use crate::transport::{AdbOutput, CancelToken};
use crate::DEFAULT_PACKAGE;

/// Timeout of one `adb install` attempt (the fallback retry gets its own 180s).
const INSTALL_TIMEOUT: Duration = Duration::from_secs(180);
/// Timeout of `adb uninstall`.
const UNINSTALL_TIMEOUT: Duration = Duration::from_secs(90);
/// Timeout of `adb shell pm path <package>`.
const IS_INSTALLED_TIMEOUT: Duration = Duration::from_secs(20);
/// Timeout of `adb shell dumpsys package <package>`.
const INSTALLED_VERSION_TIMEOUT: Duration = Duration::from_secs(30);
/// Marker printed by `adb install` when the installed package cannot be updated
/// in place (signature or version downgrade mismatch).
const UPDATE_INCOMPATIBLE_MARKER: &str = "INSTALL_FAILED_UPDATE_INCOMPATIBLE";
/// Diagnostic detail attached to [`DeviceEvent::ApkPromptFailed`] when the
/// injected prompt could not ask the user.
const PROMPT_UNAVAILABLE_DETAIL: &str = "prompt unavailable";

/// Version of an APK, either read locally or parsed from the phone.
///
/// Both fields are independently optional: a manifest may omit one of the
/// attributes, and `dumpsys package` output may lack either line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApkVersion {
    /// `versionCode` attribute, when present and numeric.
    pub code: Option<u32>,
    /// `versionName` attribute, when present.
    pub name: Option<String>,
}

impl ApkVersion {
    /// Display label for log lines: the version name, or `?` when unknown.
    ///
    /// Mirrors the legacy `ver = name or "?"` expression.
    #[must_use]
    pub fn label(&self) -> &str {
        self.name
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or("?")
    }
}

/// Read `versionCode` and `versionName` from the APK at `path`.
///
/// This is the forgiving entry point used by the device flow: **any** error
/// (missing file, corrupt ZIP, malformed manifest, size limit, unsupported
/// feature) yields the default [`ApkVersion`] with both fields unknown, exactly
/// like the legacy Python reader.
#[must_use]
pub fn read_apk_version(path: &Path) -> ApkVersion {
    try_read_apk_version(path).unwrap_or_default()
}

/// Read `versionCode` and `versionName` from the APK at `path`, keeping errors.
///
/// The manifest is read from `AndroidManifest.xml` inside the ZIP archive and
/// parsed as binary Android XML; no temporary files are written.
///
/// # Errors
///
/// * [`DxError::Io`] when the file cannot be opened or read (a missing file
///   keeps [`std::io::ErrorKind::NotFound`] in the source error);
/// * [`DxError::Unsupported`] for ZIP64 archives, encrypted entries, multi-disk
///   archives or compression methods other than stored/DEFLATE;
/// * [`DxError::Other`] for corrupt ZIP structures/CRC mismatches
///   (`APK zip: ...`), oversized entries/archives (`APK too large: ...`) and
///   malformed binary XML (`APK manifest: ...`).
pub fn try_read_apk_version(path: &Path) -> dx_core::Result<ApkVersion> {
    let manifest = zip::read_manifest(path).map_err(map_zip_error)?;
    let (code, name) = axml::parse_manifest(&manifest)
        .map_err(|error| DxError::other(format!("APK manifest: {error}")))?;
    Ok(ApkVersion { code, name })
}

fn map_zip_error(error: zip::ZipError) -> DxError {
    match error {
        zip::ZipError::Io { context, source } => DxError::io(context, source),
        zip::ZipError::Corrupt(detail) => DxError::other(format!("APK zip: {detail}")),
        zip::ZipError::TooLarge(detail) => DxError::other(format!("APK too large: {detail}")),
        zip::ZipError::Unsupported(detail) => DxError::unsupported(detail),
    }
}

/// First run of ASCII digits directly following `marker`, as `u32`.
///
/// The first occurrence of `marker` followed by at least one digit decides the
/// result; a digit run that does not fit in `u32` yields `None`.
fn first_number_after(output: &str, marker: &str) -> Option<u32> {
    for (index, _) in output.match_indices(marker) {
        let rest = &output[index + marker.len()..];
        let digits_len = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits_len == 0 {
            continue;
        }
        return rest[..digits_len].parse::<u32>().ok();
    }
    None
}

/// First non-whitespace run directly following `marker`.
///
/// Occurrences where `marker` is followed by whitespace or the end of the text
/// are skipped, mirroring the legacy `versionName=([^\s]+)` regular expression.
fn first_word_after<'a>(output: &'a str, marker: &str) -> Option<&'a str> {
    for (index, _) in output.match_indices(marker) {
        let rest = &output[index + marker.len()..];
        match rest.chars().next() {
            Some(first) if !first.is_whitespace() => {}
            _ => continue,
        }
        let end = rest
            .char_indices()
            .find(|(_, ch)| ch.is_whitespace())
            .map_or(rest.len(), |(offset, _)| offset);
        return Some(&rest[..end]);
    }
    None
}

/// Parse `versionCode` and `versionName` out of `adb shell dumpsys package`.
///
/// The first occurrence of each pattern wins and the two fields are independent:
/// a missing (or unparsable) field yields `None` without affecting the other.
/// Matching replicates the legacy regular expressions `versionCode=(\d+)` and
/// `versionName=([^\s]+)`.
#[must_use]
pub fn parse_installed_version(output: &str) -> ApkVersion {
    ApkVersion {
        code: first_number_after(output, "versionCode="),
        name: first_word_after(output, "versionName=").map(str::to_owned),
    }
}

/// Map `adb install` output to a localized installation hint, when recognized.
///
/// Three ordered, case-insensitive patterns are recognized (first match wins):
/// Huawei/HarmonyOS Pure mode (`INSTALL_FAILED_VERIFICATION_FAILURE`), generic
/// install restrictions (`INSTALL_FAILED_USER_RESTRICTED`) and low storage
/// (`INSTALL_FAILED_INSUFFICIENT_STORAGE`). See
/// [`crate::messages::install_hint`] for the implementation and the frozen
/// wording.
#[must_use]
pub fn install_hint(output: &str, lang: Language) -> Option<LocalizedMessage> {
    crate::messages::install_hint(output, lang)
}

/// What [`prepare_apk`] should do for a given local APK and phone state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApkDecision {
    /// No local APK file exists; the phone is left untouched.
    NoApkFile,
    /// The package is not installed on the phone: install it.
    InstallMissing {
        /// Label of the local APK version (`?` when unknown).
        version_label: String,
    },
    /// A reinstall was requested (`reinstall_apk`): install again.
    Reinstall {
        /// Label of the local APK version (`?` when unknown).
        version_label: String,
    },
    /// Either side's `versionCode` is missing or zero: cannot compare.
    UnknownVersion {
        /// Version currently on the phone (may have unknown fields).
        installed: ApkVersion,
        /// `versionCode` of the local APK.
        local_code: Option<u32>,
        /// `versionCode` reported by the phone.
        installed_code: Option<u32>,
    },
    /// The phone already has the same or a newer `versionCode`.
    UpToDate {
        /// `versionCode` on the phone.
        installed_code: u32,
        /// `versionName` on the phone, when known.
        installed_name: Option<String>,
        /// `versionName` of the local APK, when known.
        local_name: Option<String>,
    },
    /// The phone's app is older than the local APK: ask before installing.
    OlderOnPhone {
        /// `versionCode` on the phone.
        installed_code: u32,
        /// `versionName` on the phone, when known.
        installed_name: Option<String>,
        /// `versionCode` of the local APK.
        local_code: u32,
        /// `versionName` of the local APK, when known.
        local_name: Option<String>,
    },
}

/// Decide what to do with the bundled APK (the pure legacy decision table).
///
/// Rules, in order:
///
/// 1. `!apk_present` -> [`ApkDecision::NoApkFile`].
/// 2. `installed == None` -> [`ApkDecision::InstallMissing`].
/// 3. `reinstall` -> [`ApkDecision::Reinstall`] (checked after the missing case).
/// 4. A missing or zero `versionCode` on either side ->
///    [`ApkDecision::UnknownVersion`] (the old `if not code or not had` falsy
///    semantics).
/// 5. `local.code <= installed.code` -> [`ApkDecision::UpToDate`] (`versionName`
///    is ignored).
/// 6. Otherwise -> [`ApkDecision::OlderOnPhone`].
#[must_use]
pub fn decide_apk_action(
    apk_present: bool,
    local: &ApkVersion,
    installed: Option<&ApkVersion>,
    reinstall: bool,
) -> ApkDecision {
    if !apk_present {
        return ApkDecision::NoApkFile;
    }
    let Some(installed) = installed else {
        return ApkDecision::InstallMissing {
            version_label: local.label().to_string(),
        };
    };
    if reinstall {
        return ApkDecision::Reinstall {
            version_label: local.label().to_string(),
        };
    }
    let (Some(local_code), Some(installed_code)) = (local.code, installed.code) else {
        return ApkDecision::UnknownVersion {
            installed: installed.clone(),
            local_code: local.code,
            installed_code: installed.code,
        };
    };
    if local_code == 0 || installed_code == 0 {
        return ApkDecision::UnknownVersion {
            installed: installed.clone(),
            local_code: local.code,
            installed_code: installed.code,
        };
    }
    if local_code <= installed_code {
        ApkDecision::UpToDate {
            installed_code,
            installed_name: installed.name.clone(),
            local_name: local.name.clone(),
        }
    } else {
        ApkDecision::OlderOnPhone {
            installed_code,
            installed_name: installed.name.clone(),
            local_code,
            local_name: local.name.clone(),
        }
    }
}

/// Settings and paths governing [`prepare_apk`].
#[derive(Debug, Clone)]
pub struct ApkPolicy {
    /// Android package name checked, installed and uninstalled.
    pub package: String,
    /// Explicit APK file; `None` resolves the bundled APK via
    /// [`crate::locator::locate_apk`] from the adb configuration root.
    pub apk_path: Option<PathBuf>,
    /// Force an install even when the phone already has the same/newer version.
    pub reinstall: bool,
    /// H8 policy: install when the update prompt returns
    /// [`PromptOutcome::TimedOut`]. `false` (the default) keeps the legacy
    /// behavior of not installing without an explicit yes.
    pub approve_on_timeout: bool,
}

impl Default for ApkPolicy {
    fn default() -> Self {
        Self {
            package: DEFAULT_PACKAGE.to_string(),
            apk_path: None,
            reinstall: false,
            approve_on_timeout: false,
        }
    }
}

/// Question shown when the phone's app is older than the local APK.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateOffer {
    /// `versionCode` on the phone.
    pub installed_code: u32,
    /// `versionName` on the phone, when known.
    pub installed_name: Option<String>,
    /// `versionCode` of the local APK.
    pub local_code: u32,
    /// `versionName` of the local APK, when known.
    pub local_name: Option<String>,
}

/// Answer of an [`UpdatePrompt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptOutcome {
    /// The user accepted the update.
    Yes,
    /// The user declined the update.
    No,
    /// Nobody answered in time; [`ApkPolicy::approve_on_timeout`] decides.
    TimedOut,
    /// The prompt could not ask at all (no UI / prompt error).
    Unavailable,
}

/// Decision callback for the "the phone's app is older" question.
///
/// Implementations must not block forever and should map timeouts to
/// [`PromptOutcome::TimedOut`]. Failures to ask (no console, UI error) map to
/// [`PromptOutcome::Unavailable`], which is reported as
/// [`crate::messages::DeviceEvent::ApkPromptFailed`] and skips the update.
pub trait UpdatePrompt {
    /// Ask whether to update the phone's app, given both versions.
    fn confirm(&mut self, offer: &UpdateOffer) -> PromptOutcome;
}

/// Result of an `adb install` invocation (including the retry attempt).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallResult {
    /// `true` only when the command exited `0` and its output contains
    /// `Success`.
    pub ok: bool,
    /// Exit code of the final `adb install` attempt, when available.
    pub code: Option<i32>,
    /// Combined stdout/stderr text of the final attempt.
    pub output: String,
    /// `true` when the install failed with `INSTALL_FAILED_UPDATE_INCOMPATIBLE`
    /// and succeeded (or failed again) after uninstalling and retrying once.
    pub used_incompatible_fallback: bool,
}

/// Final result of [`prepare_apk`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApkOutcome {
    /// No local APK file was found; nothing was installed and the phone was not
    /// touched.
    NoApkFile,
    /// The APK was installed (or reinstalled); see the flags.
    Installed {
        /// Version read from the installed local APK.
        version: ApkVersion,
        /// `true` when this was a forced reinstall.
        reinstall: bool,
    },
    /// The phone's version could not be compared; installation was skipped.
    SkippedUnknownVersion,
    /// The phone already has the same or a newer version.
    UpToDate {
        /// `versionCode` reported by the phone.
        installed_code: u32,
    },
    /// The user declined (or did not approve) the update.
    UpdateDeclined,
    /// The update prompt was unavailable, so the update was skipped.
    PromptFailed,
}

/// Report returned by [`prepare_apk`].
#[derive(Debug, Clone)]
pub struct ApkPrepReport {
    /// What the APK step decided/did.
    pub outcome: ApkOutcome,
    /// Version read from the local APK, if a file was present.
    pub local: Option<ApkVersion>,
    /// Version reported by the phone, if the package was installed.
    pub installed: Option<ApkVersion>,
    /// Path of the local APK that was used, if a file was present.
    pub apk_path: Option<PathBuf>,
}

fn install_args(apk: &Path, reinstall: bool) -> Vec<OsString> {
    let mut args = Vec::with_capacity(3);
    args.push(OsString::from("install"));
    if reinstall {
        args.push(OsString::from("-r"));
    }
    args.push(apk.as_os_str().to_os_string());
    args
}

fn classify_install(output: AdbOutput, used_incompatible_fallback: bool) -> InstallResult {
    let ok = output.code == Some(0) && output.text.contains("Success");
    InstallResult {
        ok,
        code: output.code,
        output: output.text,
        used_incompatible_fallback,
    }
}

fn last_line(text: &str) -> &str {
    text.trim().lines().next_back().unwrap_or("")
}

fn install_transport_failure(error: DxError) -> DeviceFailure {
    let user = if matches!(&error, DxError::Cancelled) {
        cancelled()
    } else {
        adb_no_answer(&error.to_string())
    };
    DeviceFailure::with_source(user, error)
}

fn prepare_query_failure(error: DxError) -> DeviceFailure {
    let user = if matches!(&error, DxError::Cancelled) {
        prepare_cancelled()
    } else {
        adb_no_answer(&error.to_string())
    };
    DeviceFailure::with_source(user, error)
}

impl Adb {
    /// Install `apk` with `adb install [-r] <apk>` (180s timeout).
    ///
    /// `ok` is true only when the exit code is `0` and the output contains
    /// `Success`. When the first attempt fails with
    /// `INSTALL_FAILED_UPDATE_INCOMPATIBLE`, the default package is uninstalled
    /// (its exit code is ignored) and the exact same command is retried once;
    /// the returned result then describes the retry and has
    /// `used_incompatible_fallback` set. The legacy script always uninstalled
    /// `com.droidextend`; use [`install_apk`] with a custom package to retry
    /// against that package instead.
    ///
    /// # Errors
    ///
    /// Transport-level failures (timeout, cancellation, process launch or I/O
    /// errors) from either `install` attempt or from the fallback `uninstall`
    /// are returned as [`DxError`]. Non-zero exit codes are not errors.
    pub fn install(
        &self,
        serial: &str,
        apk: &Path,
        reinstall: bool,
        cancel: &CancelToken,
    ) -> dx_core::Result<InstallResult> {
        self.install_for_package(serial, apk, DEFAULT_PACKAGE, reinstall, cancel)
    }

    fn install_for_package(
        &self,
        serial: &str,
        apk: &Path,
        package: &str,
        reinstall: bool,
        cancel: &CancelToken,
    ) -> dx_core::Result<InstallResult> {
        let args = install_args(apk, reinstall);
        let first = self.run(serial, args.clone(), INSTALL_TIMEOUT, cancel)?;
        let result = classify_install(first, false);
        if result.ok || !result.output.contains(UPDATE_INCOMPATIBLE_MARKER) {
            return Ok(result);
        }
        self.uninstall(serial, package, cancel)?;
        let retry = self.run(serial, args, INSTALL_TIMEOUT, cancel)?;
        Ok(classify_install(retry, true))
    }

    /// Uninstall `package` with `adb uninstall <package>` (90s timeout).
    ///
    /// Returns `(ok, output)` where `ok` is true only when the exit code is `0`
    /// and the output contains `Success`; the output text is returned either way
    /// for diagnostics.
    ///
    /// # Errors
    ///
    /// Transport-level failures (timeout, cancellation, I/O) are returned as
    /// [`DxError`]; non-zero exit codes are not errors.
    pub fn uninstall(
        &self,
        serial: &str,
        package: &str,
        cancel: &CancelToken,
    ) -> dx_core::Result<(bool, String)> {
        let output = self.run(
            serial,
            vec![OsString::from("uninstall"), OsString::from(package)],
            UNINSTALL_TIMEOUT,
            cancel,
        )?;
        let ok = output.code == Some(0) && output.text.contains("Success");
        Ok((ok, output.text))
    }

    /// Check whether `package` is installed: `adb shell pm path <package>` (20s).
    ///
    /// The exit code is ignored (like the legacy script); the answer is simply
    /// whether the output contains `package:`.
    ///
    /// # Errors
    ///
    /// Transport-level failures (timeout, cancellation, I/O) are returned as
    /// [`DxError`].
    pub fn is_installed(
        &self,
        serial: &str,
        package: &str,
        cancel: &CancelToken,
    ) -> dx_core::Result<bool> {
        let output = self.shell_args(
            serial,
            vec![
                OsString::from("pm"),
                OsString::from("path"),
                OsString::from(package),
            ],
            IS_INSTALLED_TIMEOUT,
            cancel,
        )?;
        Ok(output.text.contains("package:"))
    }

    /// Read the installed version: `adb shell dumpsys package <package>` (30s).
    ///
    /// A non-zero exit code yields the default (unknown) [`ApkVersion`], matching
    /// the legacy `(None, None)`; otherwise the output is parsed with
    /// [`parse_installed_version`].
    ///
    /// # Errors
    ///
    /// Transport-level failures (timeout, cancellation, I/O) are returned as
    /// [`DxError`].
    pub fn installed_version(
        &self,
        serial: &str,
        package: &str,
        cancel: &CancelToken,
    ) -> dx_core::Result<ApkVersion> {
        let output = self.shell_args(
            serial,
            vec![
                OsString::from("dumpsys"),
                OsString::from("package"),
                OsString::from(package),
            ],
            INSTALLED_VERSION_TIMEOUT,
            cancel,
        )?;
        if output.code != Some(0) {
            return Ok(ApkVersion::default());
        }
        Ok(parse_installed_version(&output.text))
    }
}

/// Install the APK with event reporting, install hints and failure mapping.
///
/// For [`DEFAULT_PACKAGE`] this is exactly [`Adb::install`]; for any other
/// package the same retry-after-uninstall fallback is applied using that
/// package.
///
/// Events are emitted in this order:
///
/// 1. [`DeviceEvent::InstallResult`] with `ok` and the last non-empty line of
///    the trimmed output;
/// 2. on failure, [`DeviceEvent::InstallHint`] when [`install_hint`] recognizes
///    the output.
///
/// A failed installation returns [`DeviceFailure`] whose user message is
/// `APK 安装失败：<hint>` (localized) when a hint matches and
/// `APK 安装失败：<trimmed output>` otherwise; a matching hint takes precedence
/// over raw output in the user message, while the raw output is kept as
/// `detail`. Transport-level failures are mapped to `cancelled` /
/// `adb_no_answer` with the underlying error as `source`.
///
/// # Errors
///
/// Returns [`DeviceFailure`] when the adb transport fails, the install is
/// cancelled, or `adb install` reports failure.
pub fn install_apk(
    adb: &Adb,
    serial: &str,
    apk: &Path,
    package: &str,
    reinstall: bool,
    cancel: &CancelToken,
    sink: &dyn EventSink,
) -> Result<InstallResult, DeviceFailure> {
    let result = adb
        .install_for_package(serial, apk, package, reinstall, cancel)
        .map_err(install_transport_failure)?;
    let ok = result.ok;
    let last = last_line(&result.output).to_string();
    sink.event(&DeviceEvent::InstallResult {
        ok,
        last_line: last,
    });
    if ok {
        return Ok(result);
    }
    let output = result.output;
    let hint = install_hint(&output, Language::Zh);
    if let Some(message) = &hint {
        sink.event(&DeviceEvent::InstallHint {
            message: message.clone(),
        });
    }
    let trimmed = output.trim();
    let user = match &hint {
        Some(message) => LocalizedMessage::new(
            format!("APK 安装失败：{}", message.zh),
            format!("APK install failed: {}", message.en),
        ),
        None => apk_install_failed(trimmed),
    };
    if trimmed.is_empty() {
        Err(DeviceFailure::new(user))
    } else {
        Err(DeviceFailure::with_detail(user, trimmed.to_string()))
    }
}

/// Uninstall `package` from the phone; see [`Adb::uninstall`].
///
/// # Errors
///
/// Transport-level failures from adb are returned as [`DxError`].
pub fn uninstall_app(
    adb: &Adb,
    serial: &str,
    package: &str,
    cancel: &CancelToken,
) -> dx_core::Result<(bool, String)> {
    adb.uninstall(serial, package, cancel)
}

fn resolve_apk_path(adb: &Adb, policy: &ApkPolicy) -> Option<PathBuf> {
    let path = match &policy.apk_path {
        Some(path) => path.clone(),
        None => locate_apk(&adb.config().root)?,
    };
    if path.is_file() {
        Some(path)
    } else {
        None
    }
}

/// Run the APK step of device preparation: check, maybe install or update.
///
/// Flow (mirroring the legacy `_prepare_apk`):
///
/// 1. Resolve the APK path (`policy.apk_path`, else
///    [`locate_apk`]`(root)`). If there is no regular file, emit
///    [`DeviceEvent::ApkFileMissing`] and return `NoApkFile` without touching
///    the phone (preparation continues and may still launch the app).
/// 2. Read the local version (forgiving) and query the phone:
///    [`Adb::is_installed`], then [`Adb::installed_version`] when installed.
/// 3. Apply [`decide_apk_action`] and act:
///    * `InstallMissing { version_label }`: emit
///      [`DeviceEvent::ApkInstallingMissing`], call [`install_apk`] with
///      `reinstall = false`, outcome `Installed { reinstall: false }`;
///    * `Reinstall { version_label }`: emit [`DeviceEvent::ApkReinstalling`],
///      call [`install_apk`] with `reinstall = true`, outcome
///      `Installed { reinstall: true }`;
///    * `UnknownVersion`: emit [`DeviceEvent::ApkSkipUnknownVersion`], outcome
///      `SkippedUnknownVersion`;
///    * `UpToDate`: emit [`DeviceEvent::ApkUpToDate`], outcome `UpToDate`;
///    * `OlderOnPhone`: emit [`DeviceEvent::ApkOlder`] first, then ask
///      `prompt.confirm(&offer)` - `Yes` installs (emitting
///      [`DeviceEvent::ApkInstalling`] before [`install_apk`]); `No` emits
///      [`DeviceEvent::ApkUpdateDeclined`] and returns `UpdateDeclined`;
///      `TimedOut` installs only when `policy.approve_on_timeout` is set and
///      otherwise declines; `Unavailable` emits
///      [`DeviceEvent::ApkPromptFailed`] and returns `PromptFailed`.
///
/// `NoApkFile`, `SkippedUnknownVersion`, `UpToDate`, `UpdateDeclined` and
/// `PromptFailed` are successful outcomes (the caller may continue).
///
/// # Errors
///
/// Returns [`DeviceFailure`] when the adb transport fails or is cancelled while
/// querying the phone (`adb_no_answer` / `prepare_cancelled`, with the error as
/// `source`), or when the installation itself fails (propagated from
/// [`install_apk`], which also emits its events).
pub fn prepare_apk(
    adb: &Adb,
    serial: &str,
    policy: &ApkPolicy,
    prompt: &mut dyn UpdatePrompt,
    sink: &dyn EventSink,
    cancel: &CancelToken,
) -> Result<ApkPrepReport, DeviceFailure> {
    let Some(apk_path) = resolve_apk_path(adb, policy) else {
        sink.event(&DeviceEvent::ApkFileMissing);
        return Ok(ApkPrepReport {
            outcome: ApkOutcome::NoApkFile,
            local: None,
            installed: None,
            apk_path: None,
        });
    };

    let local = read_apk_version(&apk_path);
    let installed = if adb
        .is_installed(serial, &policy.package, cancel)
        .map_err(prepare_query_failure)?
    {
        Some(
            adb.installed_version(serial, &policy.package, cancel)
                .map_err(prepare_query_failure)?,
        )
    } else {
        None
    };

    let decision = decide_apk_action(true, &local, installed.as_ref(), policy.reinstall);
    let outcome = match decision {
        ApkDecision::NoApkFile => ApkOutcome::NoApkFile,
        ApkDecision::InstallMissing { version_label } => {
            sink.event(&DeviceEvent::ApkInstallingMissing {
                version: version_label,
            });
            install_apk(adb, serial, &apk_path, &policy.package, false, cancel, sink)?;
            ApkOutcome::Installed {
                version: local.clone(),
                reinstall: false,
            }
        }
        ApkDecision::Reinstall { version_label } => {
            sink.event(&DeviceEvent::ApkReinstalling {
                version: version_label,
            });
            install_apk(adb, serial, &apk_path, &policy.package, true, cancel, sink)?;
            ApkOutcome::Installed {
                version: local.clone(),
                reinstall: true,
            }
        }
        ApkDecision::UnknownVersion { .. } => {
            sink.event(&DeviceEvent::ApkSkipUnknownVersion);
            ApkOutcome::SkippedUnknownVersion
        }
        ApkDecision::UpToDate {
            installed_code,
            installed_name,
            local_name,
        } => {
            sink.event(&DeviceEvent::ApkUpToDate {
                installed_code,
                installed_name,
                local_name,
            });
            ApkOutcome::UpToDate { installed_code }
        }
        ApkDecision::OlderOnPhone {
            installed_code,
            installed_name,
            local_code,
            local_name,
        } => {
            sink.event(&DeviceEvent::ApkOlder {
                installed_code,
                installed_name: installed_name.clone(),
                local_code,
                local_name: local_name.clone(),
            });
            let offer = UpdateOffer {
                installed_code,
                installed_name,
                local_code,
                local_name,
            };
            let approved = match prompt.confirm(&offer) {
                PromptOutcome::Yes => true,
                PromptOutcome::No => false,
                PromptOutcome::TimedOut => policy.approve_on_timeout,
                PromptOutcome::Unavailable => {
                    sink.event(&DeviceEvent::ApkPromptFailed {
                        detail: PROMPT_UNAVAILABLE_DETAIL.to_string(),
                    });
                    return Ok(ApkPrepReport {
                        outcome: ApkOutcome::PromptFailed,
                        local: Some(local),
                        installed,
                        apk_path: Some(apk_path),
                    });
                }
            };
            if approved {
                sink.event(&DeviceEvent::ApkInstalling {
                    version: local.label().to_string(),
                    reinstall: false,
                });
                install_apk(adb, serial, &apk_path, &policy.package, false, cancel, sink)?;
                ApkOutcome::Installed {
                    version: local.clone(),
                    reinstall: false,
                }
            } else {
                sink.event(&DeviceEvent::ApkUpdateDeclined);
                ApkOutcome::UpdateDeclined
            }
        }
    };
    Ok(ApkPrepReport {
        outcome,
        local: Some(local),
        installed,
        apk_path: Some(apk_path),
    })
}
