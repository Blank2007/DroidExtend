//! Keep the adb reverse tunnels alive so "unplug the cable, plug it back" needs no button press.
//!
//! Port of `Session._keep_link` from `host/session.py`, plus the real
//! [`AdbLinkManager`] that asks adb for ready devices and re-creates the owned
//! reverse mappings (the video tunnel always, the touch tunnel only while
//! touch input is enabled). The timing logic lives in [`KeepLink`]; talking to adb
//! lives behind the [`LinkManager`] trait so tests never touch a device.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use dx_core::DxError;
use dx_device::adb::Adb;
use dx_device::messages::NoopSink;
use dx_device::reverse::{ensure_reverse, session_reverse_mappings, DEFAULT_REVERSE_MAPPINGS};
use dx_device::transport::CancelToken;

use crate::{LogSink, HOST_PORT, INPUT_PORT, LINK_FIRST_GRACE, LINK_RETRY, LINK_RETRY_BACK};

/// Delay after a client disconnect before the "phone went away" line is logged (old hard-coded 1.5 s).
pub const LINK_LOST_DELAY: Duration = Duration::from_millis(1500);
/// The legacy ports re-created by [`AdbLinkManager`] when no touch flag is attached: video then touch.
///
/// Kept for API compatibility; with a touch flag the repaired set follows the
/// flag (video always, touch only while enabled).
pub const REPAIRED_PORTS: [u16; 2] = [HOST_PORT, INPUT_PORT];
/// Log line emitted once per disconnect when a client had been connected before.
pub const LINK_LOST_TEXT: &str = "手机断开了，等它回来(插回数据线会自动恢复，不用重新点开始投屏)";
/// Log line emitted when a tunnel came back after a phone had been seen.
pub const LINK_BACK_TEXT: &str = "手机回来了，adb 转发已经重新建立，等它连上来…";
/// Log line emitted when a tunnel was missing before any phone ever connected.
pub const LINK_BACK_FIRST_TEXT: &str = "adb 转发不在了，重新建立了一下，继续等手机连上来";
/// Log line emitted when a client connects while the link was gone or just repaired.
pub const LINK_RECONNECTED_TEXT: &str = "手机重新连上了，画面继续";

/// One successfully re-created reverse tunnel set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRepair {
    /// Device serial whose reverse mappings were re-created.
    pub serial: String,
    /// Remote ports that were mapped again: the video port always, the touch port only while touch input is enabled.
    pub mappings: Vec<u16>,
}

/// Source of adb device state and reverse-tunnel repair.
pub trait LinkManager: Send + Sync {
    /// Try to re-create the reverse tunnels.
    ///
    /// `Ok(None)` means no ready device is attached right now (not an error);
    /// `Ok(Some(repair))` means the tunnels are in place again; `Err` is a
    /// real failure worth logging.
    fn repair(&self, now_ms: u64) -> dx_core::Result<Option<LinkRepair>>;
    /// Serial of the currently preferred ready device, when one is attached.
    fn current_serial(&self) -> Option<String>;
}

/// Keep-link timing and state machine (deterministic, no I/O of its own).
pub struct KeepLink {
    enabled: bool,
    log: LogSink,
    serial: Option<String>,
    ever_client: bool,
    link_back: bool,
    repairs: u64,
    attempts: u64,
    gone_at_ms: Option<u64>,
    said: bool,
    retry_at_ms: Option<u64>,
    first_grace: Duration,
    retry: Duration,
    retry_back: Duration,
    lost_delay: Duration,
}

impl KeepLink {
    /// Create a keep-link tracker with the standard timings
    /// (`LINK_FIRST_GRACE` 3 s, `LINK_RETRY` 2 s, `LINK_RETRY_BACK` 6 s, 1.5 s lost delay).
    #[must_use]
    pub fn new(enabled: bool, initial_serial: Option<String>, log: LogSink) -> Self {
        Self::with_timings(
            enabled,
            initial_serial,
            log,
            LINK_FIRST_GRACE,
            LINK_RETRY,
            LINK_RETRY_BACK,
        )
    }

    /// Create a keep-link tracker with explicit retry timings (used by the session config).
    ///
    /// The 1.5 s lost-notice delay is fixed like the legacy constant.
    #[must_use]
    pub fn with_timings(
        enabled: bool,
        initial_serial: Option<String>,
        log: LogSink,
        first_grace: Duration,
        retry: Duration,
        retry_back: Duration,
    ) -> Self {
        Self {
            enabled,
            log,
            serial: initial_serial.filter(|serial| !serial.is_empty()),
            ever_client: false,
            link_back: false,
            repairs: 0,
            attempts: 0,
            gone_at_ms: None,
            said: false,
            retry_at_ms: None,
            first_grace,
            retry,
            retry_back,
            lost_delay: LINK_LOST_DELAY,
        }
    }

    /// Whether keep-link is enabled at all.
    #[must_use]
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Last known device serial.
    #[must_use]
    pub fn serial(&self) -> Option<&str> {
        self.serial.as_deref()
    }

    /// Whether a phone has ever connected in this session.
    #[must_use]
    pub fn ever_client(&self) -> bool {
        self.ever_client
    }

    /// Whether the tunnels are currently known to be in place.
    #[must_use]
    pub fn link_back(&self) -> bool {
        self.link_back
    }

    /// Number of successful tunnel re-creations (`repair` returned `Ok(Some(_))`).
    #[must_use]
    pub fn repairs(&self) -> u64 {
        self.repairs
    }

    /// Number of times [`LinkManager::repair`] was invoked (successes, no-device and errors alike).
    #[must_use]
    pub fn attempts(&self) -> u64 {
        self.attempts
    }

    /// Record that a phone connected: clears the gone/link-back state and updates the serial.
    ///
    /// When the link had been gone or had just been repaired, logs
    /// [`LINK_RECONNECTED_TEXT`].
    pub fn on_client_connected(&mut self, serial: Option<&str>) {
        if self.gone_at_ms.is_some() || self.link_back {
            (self.log)(LINK_RECONNECTED_TEXT);
        }
        self.ever_client = true;
        self.gone_at_ms = None;
        self.said = false;
        self.retry_at_ms = None;
        self.link_back = false;
        if let Some(serial) = serial.filter(|serial| !serial.is_empty()) {
            self.serial = Some(serial.to_string());
        }
    }

    /// Advance the keep-link state machine.
    ///
    /// `connected` is the server's current connection flag. Exits with the
    /// tunnel being repaired whenever the link is down, the grace period has
    /// passed and the retry interval elapsed. Timings and log lines match the
    /// legacy `_keep_link`: first missing-link detection records `gone_at` and
    /// returns; after a previous client, 1.5 s after the disconnect the
    /// "phone went away" line is logged once; before the first client the
    /// first repair waits `first_grace`; retries happen every `retry`, or every
    /// `retry_back` once the tunnel is known to be back, while the phone is
    /// still away.
    pub fn tick(&mut self, now_ms: u64, connected: bool, manager: &dyn LinkManager) {
        if !self.enabled || connected {
            self.gone_at_ms = None;
            return;
        }
        let Some(gone_at) = self.gone_at_ms else {
            self.gone_at_ms = Some(now_ms);
            return;
        };
        let gone_for = now_ms.saturating_sub(gone_at);
        if self.ever_client && !self.said && gone_for >= duration_ms(self.lost_delay) {
            self.said = true;
            (self.log)(LINK_LOST_TEXT);
        }
        if !self.ever_client && gone_for < duration_ms(self.first_grace) {
            return;
        }
        let every = if self.link_back {
            self.retry_back
        } else {
            self.retry
        };
        if let Some(last) = self.retry_at_ms {
            if now_ms.saturating_sub(last) < duration_ms(every) {
                return;
            }
        }
        self.retry_at_ms = Some(now_ms);
        self.attempts += 1;
        match manager.repair(now_ms) {
            Ok(None) => {
                self.link_back = false;
            }
            Err(error) => {
                if !self.link_back {
                    (self.log)(&format!("  重新建立 adb 转发失败: {error}"));
                }
            }
            Ok(Some(repair)) => {
                if !repair.serial.is_empty() {
                    self.serial = Some(repair.serial);
                }
                self.repairs += 1;
                if !self.link_back {
                    if self.ever_client {
                        (self.log)(LINK_BACK_TEXT);
                    } else {
                        (self.log)(LINK_BACK_FIRST_TEXT);
                    }
                }
                self.link_back = true;
            }
        }
    }
}

/// Real [`LinkManager`] backed by adb: finds a ready device, then re-creates
/// the owned reverse tunnels with `ensure_reverse`.
pub struct AdbLinkManager {
    adb: Adb,
    preferred_serial: Option<String>,
    log: LogSink,
    touch: Option<Arc<AtomicBool>>,
}

impl AdbLinkManager {
    /// Create a manager around an adb facade.
    ///
    /// `preferred_serial` is used when that device is still in state
    /// `device`; otherwise the first ready device is taken. `log` receives
    /// rare diagnostics (device-listing failures from [`LinkManager::current_serial`]).
    #[must_use]
    pub fn new(adb: Adb, preferred_serial: Option<String>, log: LogSink) -> Self {
        Self {
            adb,
            preferred_serial: preferred_serial.filter(|serial| !serial.is_empty()),
            log,
            touch: None,
        }
    }

    /// Attach the shared touch-input flag so repairs follow the live touch state.
    ///
    /// With a flag attached, `repair` re-creates the video tunnel always and the
    /// touch tunnel only while the flag is `true`; while it is `false` a stale
    /// touch tunnel is removed first. Without a flag the legacy two tunnels are
    /// re-created unconditionally.
    #[must_use]
    pub fn with_touch_flag(mut self, flag: Arc<AtomicBool>) -> Self {
        self.touch = Some(flag);
        self
    }

    /// Pick the serial to repair: preferred device if ready, else the first ready device.
    fn pick_serial(&self) -> dx_core::Result<Option<String>> {
        let listing = self.adb.devices(&CancelToken::new())?;
        if let Some(preferred) = &self.preferred_serial {
            if listing
                .devices
                .iter()
                .any(|device| device.serial == *preferred && device.state == "device")
            {
                return Ok(Some(preferred.clone()));
            }
        }
        let serial = listing.ready().next().map(|device| device.serial.clone());
        Ok(serial)
    }
}

impl LinkManager for AdbLinkManager {
    fn repair(&self, _now_ms: u64) -> dx_core::Result<Option<LinkRepair>> {
        let Some(serial) = self.pick_serial()? else {
            return Ok(None);
        };
        let cancel = CancelToken::new();
        let mappings = match &self.touch {
            Some(flag) => {
                let touch = flag.load(Ordering::Relaxed);
                if !touch {
                    // Best-effort cleanup of a stale touch tunnel so the phone
                    // stops dialling a host port nobody listens on.
                    self.adb.reverse_remove(&serial, INPUT_PORT, &cancel)?;
                }
                session_reverse_mappings(HOST_PORT, INPUT_PORT, touch)
            }
            None => DEFAULT_REVERSE_MAPPINGS.to_vec(),
        };
        let report = ensure_reverse(&self.adb, &serial, &mappings, &NoopSink, &cancel)?;
        if !report.all_ok() {
            let detail = report
                .attempts
                .iter()
                .filter(|attempt| attempt.add_code != Some(0))
                .map(|attempt| {
                    let output = attempt.output.trim();
                    if output.is_empty() {
                        format!(
                            "tcp:{} (code {:?})",
                            attempt.mapping.remote, attempt.add_code
                        )
                    } else {
                        format!("tcp:{}: {output}", attempt.mapping.remote)
                    }
                })
                .collect::<Vec<_>>()
                .join("; ");
            return Err(DxError::other(format!("adb reverse 失败: {detail}")));
        }
        Ok(Some(LinkRepair {
            serial,
            mappings: mappings.iter().map(|mapping| mapping.remote).collect(),
        }))
    }

    fn current_serial(&self) -> Option<String> {
        match self.pick_serial() {
            Ok(serial) => serial,
            Err(error) => {
                (self.log)(&format!("读取 adb 设备列表失败: {error}"));
                None
            }
        }
    }
}

fn duration_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// Convenience constructor for a test sink that records every log line.
#[cfg(test)]
mod tests {
    use super::*;
    use dx_device::adb::AdbConfig;
    use dx_device::transport::{FakeReply, FakeTransport};
    use std::collections::VecDeque;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct FakeInner {
        replies: VecDeque<Result<Option<LinkRepair>, String>>,
        fallback: Option<Result<Option<LinkRepair>, String>>,
        calls: Vec<u64>,
        serial: Option<String>,
        fail_serial: bool,
    }

    struct FakeLinkManager {
        inner: Mutex<FakeInner>,
    }

    impl FakeLinkManager {
        fn new() -> Self {
            Self {
                inner: Mutex::new(FakeInner::default()),
            }
        }

        fn push(&self, reply: Result<Option<LinkRepair>, String>) {
            self.inner.lock().unwrap().replies.push_back(reply);
        }

        fn set_fallback(&self, reply: Result<Option<LinkRepair>, String>) {
            self.inner.lock().unwrap().fallback = Some(reply);
        }

        fn calls(&self) -> Vec<u64> {
            self.inner.lock().unwrap().calls.clone()
        }
    }

    impl LinkManager for FakeLinkManager {
        fn repair(&self, now_ms: u64) -> dx_core::Result<Option<LinkRepair>> {
            let mut inner = self.inner.lock().unwrap();
            inner.calls.push(now_ms);
            let reply = inner
                .replies
                .pop_front()
                .or_else(|| inner.fallback.clone())
                .unwrap_or(Ok(None));
            let serial = inner.serial.clone();
            drop(inner);
            let _ = serial;
            match reply {
                Ok(value) => Ok(value),
                Err(message) => Err(DxError::other(message)),
            }
        }

        fn current_serial(&self) -> Option<String> {
            let inner = self.inner.lock().unwrap();
            if inner.fail_serial {
                return None;
            }
            inner.serial.clone()
        }
    }

    fn repair(serial: &str) -> LinkRepair {
        LinkRepair {
            serial: serial.to_string(),
            mappings: REPAIRED_PORTS.to_vec(),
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

    fn output(text: &str) -> FakeReply {
        FakeReply::Output {
            code: Some(0),
            text: text.to_string(),
        }
    }

    fn device_list() -> FakeReply {
        output("List of devices attached\nSER1\tdevice model:Pixel\n")
    }

    fn noop_log() -> LogSink {
        Arc::new(|_: &str| {})
    }

    fn reverse_call(serial: &str, rest: &[&str]) -> Vec<String> {
        let mut call = vec!["-s".to_string(), serial.to_string(), "reverse".to_string()];
        call.extend(rest.iter().map(|value| (*value).to_string()));
        call
    }

    fn devices_call() -> Vec<String> {
        vec!["devices".to_string(), "-l".to_string()]
    }

    #[test]
    fn repair_without_touch_flag_keeps_legacy_two_mappings() {
        let (adb, fake) = fake_adb(vec![
            device_list(),
            output(""),
            output(""),
            output(""),
            output(""),
        ]);
        let manager = AdbLinkManager::new(adb, None, noop_log());
        let repaired = manager.repair(0).expect("repair").expect("serial");
        assert_eq!(repaired.serial, "SER1");
        assert_eq!(repaired.mappings, REPAIRED_PORTS.to_vec());
        assert_eq!(
            fake.call_args(),
            vec![
                devices_call(),
                reverse_call("SER1", &["--remove", "tcp:27183"]),
                reverse_call("SER1", &["tcp:27183", "tcp:27183"]),
                reverse_call("SER1", &["--remove", "tcp:27184"]),
                reverse_call("SER1", &["tcp:27184", "tcp:27184"]),
            ]
        );
        assert_eq!(fake.remaining(), 0);
    }

    #[test]
    fn repair_with_touch_disabled_rebuilds_only_video_and_removes_touch() {
        let (adb, fake) = fake_adb(vec![device_list(), output(""), output(""), output("")]);
        let flag = Arc::new(AtomicBool::new(false));
        let manager = AdbLinkManager::new(adb, None, noop_log()).with_touch_flag(Arc::clone(&flag));
        let repaired = manager.repair(0).expect("repair").expect("serial");
        assert_eq!(repaired.serial, "SER1");
        assert_eq!(repaired.mappings, vec![HOST_PORT]);
        assert_eq!(
            fake.call_args(),
            vec![
                devices_call(),
                reverse_call("SER1", &["--remove", "tcp:27184"]),
                reverse_call("SER1", &["--remove", "tcp:27183"]),
                reverse_call("SER1", &["tcp:27183", "tcp:27183"]),
            ]
        );
        assert_eq!(fake.remaining(), 0);
    }

    #[test]
    fn repair_with_touch_enabled_rebuilds_both_tunnels() {
        let (adb, fake) = fake_adb(vec![
            device_list(),
            output(""),
            output(""),
            output(""),
            output(""),
        ]);
        let flag = Arc::new(AtomicBool::new(true));
        let manager = AdbLinkManager::new(adb, None, noop_log()).with_touch_flag(flag);
        let repaired = manager.repair(0).expect("repair").expect("serial");
        assert_eq!(repaired.mappings, REPAIRED_PORTS.to_vec());
        assert_eq!(
            fake.call_args(),
            vec![
                devices_call(),
                reverse_call("SER1", &["--remove", "tcp:27183"]),
                reverse_call("SER1", &["tcp:27183", "tcp:27183"]),
                reverse_call("SER1", &["--remove", "tcp:27184"]),
                reverse_call("SER1", &["tcp:27184", "tcp:27184"]),
            ]
        );
        assert_eq!(fake.remaining(), 0);
    }

    fn setup(
        enabled: bool,
        serial: Option<&str>,
        grace_ms: u64,
        retry_ms: u64,
        retry_back_ms: u64,
    ) -> (KeepLink, Arc<Mutex<Vec<String>>>) {
        let lines: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let sink_lines = Arc::clone(&lines);
        let log: LogSink = Arc::new(move |line: &str| {
            sink_lines.lock().unwrap().push(line.to_string());
        });
        let link = KeepLink::with_timings(
            enabled,
            serial.map(str::to_string),
            log,
            Duration::from_millis(grace_ms),
            Duration::from_millis(retry_ms),
            Duration::from_millis(retry_back_ms),
        );
        (link, lines)
    }

    #[test]
    fn constants_match_legacy() {
        assert_eq!(LINK_FIRST_GRACE, Duration::from_millis(3000));
        assert_eq!(LINK_RETRY, Duration::from_millis(2000));
        assert_eq!(LINK_RETRY_BACK, Duration::from_millis(6000));
        assert_eq!(LINK_LOST_DELAY, Duration::from_millis(1500));
        assert_eq!(REPAIRED_PORTS, [27183, 27184]);
    }

    #[test]
    fn default_keep_link_uses_legacy_timings() {
        let lines: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let log: LogSink = Arc::new(|_: &str| {});
        let mut link = KeepLink::new(true, Some("SER123".to_string()), log);
        let manager = FakeLinkManager::new();
        manager.set_fallback(Ok(Some(repair("SER123"))));
        assert!(link.enabled());
        assert_eq!(link.serial(), Some("SER123"));
        assert!(!link.ever_client());
        assert!(!link.link_back());
        assert_eq!(link.repairs(), 0);
        assert_eq!(link.attempts(), 0);
        link.tick(1_000, false, &manager);
        link.tick(3_999, false, &manager);
        assert!(manager.calls().is_empty());
        link.tick(4_000, false, &manager);
        assert_eq!(manager.calls(), vec![4_000]);
        assert_eq!(link.attempts(), 1);
        assert_eq!(link.repairs(), 1);
        assert!(link.link_back());
        // While the phone is away the tunnel is re-checked every 6 s.
        link.tick(9_999, false, &manager);
        assert_eq!(manager.calls(), vec![4_000]);
        link.tick(10_000, false, &manager);
        assert_eq!(manager.calls(), vec![4_000, 10_000]);
        let _ = lines;
    }

    #[test]
    fn disabled_does_nothing_and_clears_gone() {
        let (mut link, lines) = setup(false, Some("S"), 100, 50, 100);
        let manager = FakeLinkManager::new();
        manager.set_fallback(Ok(Some(repair("S"))));
        for now in [0u64, 100, 200, 500, 1_000] {
            link.tick(now, false, &manager);
        }
        assert!(manager.calls().is_empty());
        assert!(lines.lock().unwrap().is_empty());
        assert_eq!(link.serial(), Some("S"));
        assert!(!link.link_back());
        assert_eq!(link.attempts(), 0);
    }

    #[test]
    fn connected_clears_gone_state() {
        let (mut link, lines) = setup(true, None, 100, 50, 100);
        let manager = FakeLinkManager::new();
        manager.set_fallback(Ok(Some(repair("S"))));
        link.tick(0, false, &manager);
        assert!(manager.calls().is_empty());
        // Connected: the gone timer is cleared without repairing.
        link.tick(50, true, &manager);
        link.tick(60, false, &manager);
        link.tick(159, false, &manager);
        assert!(manager.calls().is_empty(), "grace restarted at 60ms");
        link.tick(160, false, &manager);
        assert_eq!(manager.calls(), vec![160]);
        let _ = lines;
    }

    #[test]
    fn first_grace_then_repair_before_first_client() {
        let (mut link, lines) = setup(true, Some("OLD"), 100, 50, 100);
        let manager = FakeLinkManager::new();
        manager.push(Ok(None));
        manager.push(Ok(Some(repair("NEW"))));
        link.tick(1_000, false, &manager);
        assert!(manager.calls().is_empty());
        link.tick(1_099, false, &manager);
        assert!(manager.calls().is_empty());
        // 100ms after gone_at: repair attempted; no device yet.
        link.tick(1_100, false, &manager);
        assert_eq!(manager.calls(), vec![1_100]);
        assert_eq!(link.attempts(), 1);
        assert_eq!(link.repairs(), 0);
        assert!(!link.link_back());
        assert!(lines.lock().unwrap().is_empty());
        // Retry interval is `retry` (50ms) while the link is not back.
        link.tick(1_149, false, &manager);
        link.tick(1_150, false, &manager);
        assert_eq!(manager.calls(), vec![1_100, 1_150]);
        assert_eq!(link.attempts(), 2);
        assert_eq!(link.repairs(), 1);
        assert!(link.link_back());
        assert_eq!(link.serial(), Some("NEW"));
        assert_eq!(
            lines.lock().unwrap().clone(),
            vec![LINK_BACK_FIRST_TEXT.to_string()]
        );
    }

    #[test]
    fn link_back_retries_every_six_seconds_and_no_log_when_already_back() {
        let (mut link, lines) = setup(true, None, 100, 50, 100);
        let manager = FakeLinkManager::new();
        manager.push(Ok(Some(repair("S1"))));
        manager.push(Ok(Some(repair("S2"))));
        link.tick(0, false, &manager);
        link.tick(100, false, &manager);
        assert_eq!(manager.calls(), vec![100]);
        assert!(link.link_back());
        assert_eq!(link.serial(), Some("S1"));
        assert_eq!(lines.lock().unwrap().len(), 1);
        // back interval = retry_back (100ms here).
        link.tick(150, false, &manager);
        assert_eq!(manager.calls(), vec![100]);
        link.tick(200, false, &manager);
        assert_eq!(manager.calls(), vec![100, 200]);
        assert_eq!(link.serial(), Some("S2"));
        assert_eq!(link.repairs(), 2);
        assert_eq!(link.attempts(), 2);
        // Still only the first "link back" line.
        assert_eq!(lines.lock().unwrap().len(), 1);
    }

    #[test]
    fn success_after_no_device_logs_link_back_when_ever_client() {
        let (mut link, lines) = setup(true, None, 100, 50, 100);
        let manager = FakeLinkManager::new();
        link.on_client_connected(Some("S1"));
        assert!(link.ever_client());
        assert!(
            lines.lock().unwrap().is_empty(),
            "first connect logs nothing"
        );
        // Disconnect: gone_at is only recorded on the first tick.
        link.tick(1_000, false, &manager);
        assert!(manager.calls().is_empty());
        // With a previous client there is no first grace: retries start right away.
        link.tick(1_500, false, &manager);
        assert_eq!(manager.calls(), vec![1_500]);
        assert!(lines.lock().unwrap().is_empty(), "lost line waits 1.5 s");
        link.tick(2_499, false, &manager);
        assert_eq!(manager.calls(), vec![1_500, 2_499]);
        assert!(lines.lock().unwrap().is_empty());
        // Lost line after 1.5 s; no repair this tick (retry interval is 50ms).
        link.tick(2_500, false, &manager);
        assert_eq!(manager.calls(), vec![1_500, 2_499]);
        assert_eq!(
            lines.lock().unwrap().clone(),
            vec![LINK_LOST_TEXT.to_string()]
        );
        assert!(!link.link_back());
        assert_eq!(link.attempts(), 2);
        assert_eq!(link.repairs(), 0);
        // Next retry succeeds and logs the link-back line.
        manager.set_fallback(Ok(Some(repair("S1"))));
        link.tick(2_549, false, &manager);
        assert_eq!(manager.calls(), vec![1_500, 2_499, 2_549]);
        assert_eq!(
            lines.lock().unwrap().clone(),
            vec![LINK_LOST_TEXT.to_string(), LINK_BACK_TEXT.to_string()]
        );
        assert!(link.link_back());
        assert_eq!(link.serial(), Some("S1"));
        assert_eq!(link.repairs(), 1);
        // Once the link is back the retry interval becomes retry_back (100ms here).
        link.tick(2_600, false, &manager);
        assert_eq!(manager.calls().len(), 3);
        link.tick(2_649, false, &manager);
        assert_eq!(manager.calls().len(), 4);
        assert_eq!(link.repairs(), 2);
        assert_eq!(link.attempts(), 4);
        // Neither line repeats.
        assert_eq!(
            lines
                .lock()
                .unwrap()
                .iter()
                .filter(|l| *l == LINK_LOST_TEXT)
                .count(),
            1
        );
        assert_eq!(
            lines
                .lock()
                .unwrap()
                .iter()
                .filter(|l| *l == LINK_BACK_TEXT)
                .count(),
            1
        );
    }

    #[test]
    fn error_logs_only_while_not_link_back() {
        let (mut link, lines) = setup(true, None, 100, 50, 100);
        let manager = FakeLinkManager::new();
        link.on_client_connected(Some("S1"));
        link.tick(0, false, &manager);
        manager.push(Err("boom".to_string()));
        link.tick(1_500, false, &manager);
        assert_eq!(
            lines.lock().unwrap().clone(),
            vec![
                LINK_LOST_TEXT.to_string(),
                "  重新建立 adb 转发失败: boom".to_string()
            ]
        );
        assert_eq!(link.attempts(), 1);
        assert_eq!(link.repairs(), 0);
        assert!(!link.link_back());
        // Recovery succeeds; then a later error is not logged again.
        manager.push(Ok(Some(repair("S1"))));
        link.tick(1_550, false, &manager);
        assert!(link.link_back());
        manager.push(Err("quiet-now".to_string()));
        link.tick(1_650, false, &manager);
        assert_eq!(link.attempts(), 3);
        assert_eq!(link.repairs(), 1);
        assert!(link.link_back(), "an error does not clear link_back");
        assert_eq!(
            lines
                .lock()
                .unwrap()
                .iter()
                .filter(|l| l.contains("失败"))
                .count(),
            1
        );
    }

    #[test]
    fn on_client_connected_logs_after_gone_and_clears_state() {
        let (mut link, lines) = setup(true, Some("S1"), 100, 50, 100);
        let manager = FakeLinkManager::new();
        link.on_client_connected(Some("S1"));
        link.tick(0, false, &manager);
        // Gone state exists; a reconnect logs and clears.
        link.on_client_connected(Some("S2"));
        assert_eq!(link.serial(), Some("S2"));
        assert_eq!(
            lines.lock().unwrap().clone(),
            vec![LINK_RECONNECTED_TEXT.to_string()]
        );
        assert!(!link.link_back());
        // Next disconnect starts from a fresh gone timer.
        link.tick(100, false, &manager);
        assert!(manager.calls().is_empty());
        // With a previous client there is no first grace: the next tick repairs.
        link.tick(500, false, &manager);
        assert_eq!(manager.calls(), vec![500]);
        assert_eq!(link.serial(), Some("S2"));
    }

    #[test]
    fn on_client_connected_logs_after_link_back() {
        let (mut link, lines) = setup(true, None, 100, 50, 100);
        let manager = FakeLinkManager::new();
        manager.push(Ok(Some(repair("S9"))));
        link.on_client_connected(None);
        link.tick(0, false, &manager);
        link.tick(1_500, false, &manager);
        assert!(link.link_back());
        link.on_client_connected(None);
        assert!(!link.link_back());
        assert_eq!(
            link.serial(),
            Some("S9"),
            "serial kept when reconnect has none"
        );
        assert_eq!(
            lines.lock().unwrap().clone(),
            vec![
                LINK_LOST_TEXT.to_string(),
                LINK_BACK_TEXT.to_string(),
                LINK_RECONNECTED_TEXT.to_string(),
            ]
        );
    }

    #[test]
    fn serial_is_updated_only_when_non_empty() {
        let (mut link, _lines) = setup(true, Some("S1"), 100, 50, 100);
        let manager = FakeLinkManager::new();
        link.on_client_connected(Some(""));
        assert_eq!(link.serial(), Some("S1"));
        link.on_client_connected(Some("S2"));
        assert_eq!(link.serial(), Some("S2"));
        manager.set_fallback(Ok(Some(LinkRepair {
            serial: String::new(),
            mappings: vec![27183, 27184],
        })));
        link.tick(0, false, &manager);
        link.tick(1_500, false, &manager);
        assert_eq!(link.serial(), Some("S2"));
        assert_eq!(link.repairs(), 1);
    }

    #[test]
    fn error_after_no_device_does_not_log_when_link_back_stays_false() {
        // The legacy code logs an error only when the link is not marked back.
        let (mut link, lines) = setup(true, None, 100, 50, 100);
        let manager = FakeLinkManager::new();
        manager.push(Ok(None));
        manager.push(Err("first failure".to_string()));
        link.tick(0, false, &manager);
        link.tick(100, false, &manager);
        assert!(lines.lock().unwrap().is_empty());
        link.tick(150, false, &manager);
        assert_eq!(
            lines.lock().unwrap().clone(),
            vec!["  重新建立 adb 转发失败: first failure".to_string()]
        );
        assert_eq!(link.attempts(), 2);
    }
}
