//! Device preparation pipeline: reverse ports, APK check/install and launch.
//!
//! [`prepare_device`] ties the stage-2 building blocks together in the order the
//! host needs before streaming can start:
//!
//! 1. validate the serial and configure the two owned `adb reverse` mappings
//!    (host and touch input);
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
use crate::reverse::{ensure_reverse, ReverseMapping, ReverseReport};
use crate::transport::CancelToken;
use crate::{DEFAULT_COMPONENT, DEFAULT_PACKAGE, HOST_PORT, INPUT_PORT};

/// Pause between force-stopping and starting the phone app.
const LAUNCH_DELAY: Duration = Duration::from_millis(300);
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
    /// Result of the two owned reverse mappings.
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

    let mappings = [
        ReverseMapping {
            remote: options.host_port,
            local: options.host_port,
        },
        ReverseMapping {
            remote: options.touch_port,
            local: options.touch_port,
        },
    ];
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

        let start = adb
            .start_app(serial, &options.component, cancel)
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
