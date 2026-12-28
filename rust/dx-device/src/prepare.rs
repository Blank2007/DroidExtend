//! Device preparation pipeline: reverse ports, APK check/install and launch.
//!
//! [`prepare_device`] ties the stage-2 building blocks together in the order the
//! host needs before streaming can start:
//!
//! 1. validate the serial and configure the owned `adb reverse` mappings: the
//!    video port always, the touch-input port only while `touch_enabled`
//!    (when it is off, a stale touch tunnel is removed first);
//! 2. let [`crate::apk::prepare_apk`] decide whether the bundled APK must be
//!    installed (a missing APK or a declined update is not an error);
//! 3. optionally force-stop and start the phone app, with a short cancelable
//!    pause between the two commands.
//!
//! Progress is reported through the supplied [`EventSink`]; only real failures
//! (transport errors, a failed APK install or cancellation) are returned as
//! [`DeviceFailure`].

use std::path::PathBuf;
use std::time::{Duration, Instant};

use dx_core::DxError;

use crate::adb::Adb;
use crate::apk::{prepare_apk, ApkPolicy, ApkPrepReport, UpdatePrompt};
use crate::messages::{
    adb_no_answer, prepare_cancelled, reverse_transport_failed, DeviceEvent, DeviceFailure,
    EventSink, LocalizedMessage,
};
use crate::reverse::{ensure_reverse, session_reverse_mappings, ReverseReport};
use crate::transport::CancelToken;
use crate::{DEFAULT_COMPONENT, DEFAULT_PACKAGE, HOST_PORT, INPUT_PORT};

/// Pause between force-stopping and starting the phone app.
const LAUNCH_DELAY: Duration = Duration::from_millis(300);
/// Extra passed to `am start` (plus [`LINK_REQUEST_USB`]) so the phone knows
/// this launch is a USB connection request.
pub const LINK_REQUEST_EXTRA: &str = "dd_link";
/// Value of [`LINK_REQUEST_EXTRA`] for a USB launch.
pub const LINK_REQUEST_USB: &str = "usb";
/// Polling interval used while waiting out [`LAUNCH_DELAY`] so cancellation is
/// observed quickly.
const CANCEL_POLL: Duration = Duration::from_millis(15);

/// Options for [`prepare_device`].
#[derive(Debug, Clone)]
pub struct PrepareOptions {
    /// TCP port used for the video/session reverse mapping.
    pub host_port: u16,
    /// TCP port used for the touch-input reverse mapping.
    pub touch_port: u16,
    /// Whether the touch-input reverse mapping is maintained.
    ///
    /// Defaults to `true` to preserve the legacy two-tunnel behaviour. When
    /// `false` only the video mapping is created and any stale touch tunnel is
    /// removed before [`ensure_reverse`] runs.
    pub touch_enabled: bool,
    /// Reinstall the APK even when the installed version looks current.
    pub reinstall: bool,
    /// Force-stop and start the phone app after the APK step.
    pub auto_launch: bool,
    /// Android package name checked/installed on the phone.
    pub package: String,
    /// Component passed to `am start` (usually `pkg/.MainActivity`).
    pub component: String,
    /// Explicit APK path; `None` uses the bundled `DroidExtend.apk`.
    pub apk: Option<PathBuf>,
    /// Treat a timed-out update prompt as approval.
    pub approve_on_timeout: bool,
}

impl Default for PrepareOptions {
    fn default() -> Self {
        Self {
            host_port: HOST_PORT,
            touch_port: INPUT_PORT,
            touch_enabled: true,
            reinstall: false,
            auto_launch: true,
            package: DEFAULT_PACKAGE.to_string(),
            component: DEFAULT_COMPONENT.to_string(),
            apk: None,
            approve_on_timeout: false,
        }
    }
}

/// Result of the optional force-stop/start step.
#[derive(Debug, Clone)]
pub struct LaunchReport {
    /// Exit code of `am force-stop` (`None` when the command did not report one).
    pub force_stop_code: Option<i32>,
    /// Exit code of `am start` (`None` when the command did not report one).
    pub start_code: Option<i32>,
    /// Raw output of `am start`.
    pub start_output: String,
    /// Whether `am start` exited with code `Some(0)`.
    pub launched: bool,
}

/// Everything [`prepare_device`] did, in execution order.
#[derive(Debug, Clone)]
pub struct PrepareOutcome {
    /// Serial of the prepared device.
    pub serial: String,
    /// Result of the owned reverse mappings.
    pub reverse: ReverseReport,
    /// Result of the APK check/install step.
    pub apk: ApkPrepReport,
    /// Launch step result; `None` when `auto_launch` is disabled.
    pub launch: Option<LaunchReport>,
}

/// Which stage produced a transport failure (selects the user-facing message).
#[derive(Debug, Clone, Copy)]
enum TransportStage {
    Reverse,
    Launch,
}

fn cancelled_failure() -> DeviceFailure {
    DeviceFailure::with_source(prepare_cancelled(), DxError::cancelled())
}

fn transport_failure(stage: TransportStage, error: DxError) -> DeviceFailure {
    match error {
        DxError::Cancelled => cancelled_failure(),
        other => {
            let detail = other.to_string();
            let message = match stage {
                TransportStage::Reverse => reverse_transport_failed(&detail),
                TransportStage::Launch => adb_no_answer(&detail),
            };
            DeviceFailure::with_source(message, other)
        }
    }
}

/// Sleeps for `total` unless the cancel token fires first.
///
/// Returns `true` when the full delay elapsed and `false` when cancelled.
fn sleep_cancelable(total: Duration, cancel: &CancelToken) -> bool {
    let deadline = Instant::now() + total;
    loop {
        if cancel.is_cancelled() {
            return false;
        }
        let now = Instant::now();
        if now >= deadline {
            return true;
        }
        let remaining = deadline.saturating_duration_since(now);
        std::thread::sleep(remaining.min(CANCEL_POLL));
    }
}

/// Runs the full device preparation pipeline.
///
/// The caller is expected to have selected `serial` (for example through
/// [`crate::devices::find_device`]). The function never writes settings, logs
/// or data files; it only drives adb through `adb` and reports progress through
/// `sink`.
///
/// # Errors
///
/// Returns [`DeviceFailure`] when the serial is empty, `adb` fails at the
/// transport level during reverse setup or the launch commands, an APK install
/// fails, or `cancel` fires.
pub fn prepare_device(
    adb: &Adb,
    serial: &str,
    options: &PrepareOptions,
    prompt: &mut dyn UpdatePrompt,
    sink: &dyn EventSink,
    cancel: &CancelToken,
) -> Result<PrepareOutcome, DeviceFailure> {
    if serial.trim().is_empty() {
        return Err(DeviceFailure::with_source(
            LocalizedMessage::new("没有指定设备序列号", "no device serial specified"),
            DxError::invalid("serial must not be empty"),
        ));
    }
    if cancel.is_cancelled() {
        return Err(cancelled_failure());
    }

    if !options.touch_enabled {
        // Best-effort cleanup of a stale touch tunnel left by an earlier
        // session or by the legacy always-on behaviour: a non-zero exit code
        // (nothing to remove) is fine, but transport errors and cancellation
        // propagate exactly like `ensure_reverse` failures below.
        adb.reverse_remove(serial, options.touch_port, cancel)
            .map_err(|err| transport_failure(TransportStage::Reverse, err))?;
    }
    let mappings =
        session_reverse_mappings(options.host_port, options.touch_port, options.touch_enabled);
    let reverse = ensure_reverse(adb, serial, &mappings, sink, cancel)
        .map_err(|err| transport_failure(TransportStage::Reverse, err))?;

    if cancel.is_cancelled() {
        return Err(cancelled_failure());
    }

    let policy = ApkPolicy {
        package: options.package.clone(),
        apk_path: options.apk.clone(),
        reinstall: options.reinstall,
        approve_on_timeout: options.approve_on_timeout,
    };
    let apk = prepare_apk(adb, serial, &policy, prompt, sink, cancel)?;

    if cancel.is_cancelled() {
        return Err(cancelled_failure());
    }

    let launch = if options.auto_launch {
        let force_stop = adb
            .force_stop(serial, &options.package, cancel)
            .map_err(|err| transport_failure(TransportStage::Launch, err))?;
        let force_stop_code = force_stop.code;
        sink.event(&DeviceEvent::AppForceStop {
            code: force_stop_code,
        });

        if !sleep_cancelable(LAUNCH_DELAY, cancel) || cancel.is_cancelled() {
            return Err(cancelled_failure());
        }

        // USB 启动时带上 dd_link=usb：手机如果当前是无线模式，会弹卡片问用户
        // 是否切换到有线，而不是默默改掉所选连接方式。
        let start = adb
            .start_app_with_extras(
                serial,
                &options.component,
                &[(LINK_REQUEST_EXTRA, LINK_REQUEST_USB)],
                cancel,
            )
            .map_err(|err| transport_failure(TransportStage::Launch, err))?;
        let start_code = start.code;
        let start_output = start.text;
        let launched = start_code == Some(0);
        sink.event(&DeviceEvent::AppLaunched {
            code: start_code,
            output: start_output.clone(),
        });
        Some(LaunchReport {
            force_stop_code,
            start_code,
            start_output,
            launched,
        })
    } else {
        None
    };

    Ok(PrepareOutcome {
        serial: serial.to_string(),
        reverse,
        apk,
        launch,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adb::AdbConfig;
    use crate::apk::{ApkOutcome, PromptOutcome, UpdateOffer};
    use crate::messages::CollectingSink;
    use crate::transport::{FakeReply, FakeTransport};
    use dx_core::i18n::Language;
    use std::path::PathBuf;
    use std::sync::Arc;

    /// Prompt that never answers; these tests never reach the update question.
    struct UnavailablePrompt;

    impl UpdatePrompt for UnavailablePrompt {
        fn confirm(&mut self, _offer: &UpdateOffer) -> PromptOutcome {
            PromptOutcome::Unavailable
        }
    }

    fn fake_adb(replies: Vec<FakeReply>) -> (Adb, FakeTransport) {
        let fake = FakeTransport::new(replies);
        let adb = Adb::with_transport(
            Arc::new(fake.clone()),
            PathBuf::from("tools").join("adb.exe"),
            AdbConfig::from_root("dx-test-root"),
        );
        (adb, fake)
    }

    fn output(code: Option<i32>, text: &str) -> FakeReply {
        FakeReply::Output {
            code,
            text: text.to_string(),
        }
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    fn prepare_options(touch_enabled: bool) -> PrepareOptions {
        PrepareOptions {
            auto_launch: false,
            touch_enabled,
            ..PrepareOptions::default()
        }
    }

    #[test]
    fn default_options_keep_touch_mapping_enabled() {
        assert!(PrepareOptions::default().touch_enabled);
    }

    #[test]
    fn prepare_device_with_touch_disabled_only_maps_host_port() {
        let (adb, fake) = fake_adb(vec![
            output(Some(1), "error: no such reverse"),
            output(Some(0), ""),
            output(Some(0), ""),
        ]);
        let options = prepare_options(false);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let outcome = prepare_device(
            &adb,
            "SER",
            &options,
            &mut UnavailablePrompt,
            &sink,
            &cancel,
        )
        .expect("prepare_device");
        assert_eq!(
            fake.call_args(),
            vec![
                args(&["-s", "SER", "reverse", "--remove", "tcp:27184"]),
                args(&["-s", "SER", "reverse", "--remove", "tcp:27183"]),
                args(&["-s", "SER", "reverse", "tcp:27183", "tcp:27183"]),
            ]
        );
        assert_eq!(outcome.reverse.attempts.len(), 1);
        assert_eq!(outcome.reverse.attempts[0].mapping.remote, HOST_PORT);
        assert_eq!(outcome.reverse.attempts[0].mapping.local, HOST_PORT);
        assert!(outcome.reverse.all_ok());
        assert_eq!(outcome.apk.outcome, ApkOutcome::NoApkFile);
        assert!(outcome.launch.is_none());
        let attempts: Vec<DeviceEvent> = sink
            .events()
            .into_iter()
            .filter(|event| matches!(event, DeviceEvent::ReverseAttempt { .. }))
            .collect();
        assert_eq!(
            attempts,
            vec![DeviceEvent::ReverseAttempt {
                remote: HOST_PORT,
                local: HOST_PORT,
                rc: Some(0),
                touch: false,
            }]
        );
        assert_eq!(fake.remaining(), 0);
    }

    #[test]
    fn prepare_device_with_touch_enabled_maps_both_ports() {
        let (adb, fake) = fake_adb(vec![
            output(Some(0), ""),
            output(Some(0), ""),
            output(Some(0), ""),
            output(Some(0), ""),
        ]);
        let options = prepare_options(true);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let outcome = prepare_device(
            &adb,
            "SER",
            &options,
            &mut UnavailablePrompt,
            &sink,
            &cancel,
        )
        .expect("prepare_device");
        assert_eq!(
            fake.call_args(),
            vec![
                args(&["-s", "SER", "reverse", "--remove", "tcp:27183"]),
                args(&["-s", "SER", "reverse", "tcp:27183", "tcp:27183"]),
                args(&["-s", "SER", "reverse", "--remove", "tcp:27184"]),
                args(&["-s", "SER", "reverse", "tcp:27184", "tcp:27184"]),
            ]
        );
        assert_eq!(outcome.reverse.attempts.len(), 2);
        assert!(outcome.reverse.all_ok());
        assert_eq!(fake.remaining(), 0);
    }

    #[test]
    fn prepare_device_propagates_touch_cleanup_transport_failure() {
        let (adb, fake) = fake_adb(vec![FakeReply::Adb("boom".to_string())]);
        let options = prepare_options(false);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let failure = prepare_device(
            &adb,
            "SER",
            &options,
            &mut UnavailablePrompt,
            &sink,
            &cancel,
        )
        .expect_err("transport error must propagate");
        assert_eq!(
            failure.text(Language::Auto),
            "adb 转发失败：adb failed: boom"
        );
        let calls = fake.call_args();
        assert_eq!(calls.len(), 1);
        assert_eq!(
            calls[0],
            args(&["-s", "SER", "reverse", "--remove", "tcp:27184"])
        );
        assert!(sink.events().is_empty());
    }
}
