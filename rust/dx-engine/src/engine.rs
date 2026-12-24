//! The Engine object: composes the service layer and maps protocol requests
//! onto it.
//!
//! Stage 4 keeps the request surface complete: every request in the protocol
//! has a handler here. Flows that still live in the UI process answer with a
//! structured `resource` error (`not_migrated`); flows whose business crate
//! already lives behind a service return real data. No handler fabricates
//! results.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use dx_core::bridge::{
    dispatch_act, HostBackend, ShutdownReason, UiEvent as BridgeUiEvent, WindowGeometry,
};
use dx_core::log::{Level, LogOptions, Logger};
use dx_core::paths::PathResolver;
use dx_core::session::SessionEvent;
use dx_engine_protocol::version::check_peer_version;
use dx_engine_protocol::{
    AskState, CancelAck, CancelOutcome, CancelTarget, Capabilities, EngineLifecycle, HelloAck,
    LogsGetRequest, ProtocolError, ProtocolVersion, Request, Response, ResponseData,
    SettingsUpdateRequest, ShutdownRequest, Snapshot, TaskAccepted, UiBootReply, UiReply,
    UiShutdownReason, UiShutdownRequest, UpdateInstallRequest,
};
use serde_json::{json, Value};

use crate::app::GuiBackend;
use crate::events::EventHub;
use crate::logs::LogStore;
use crate::services::{
    not_migrated, AnnouncementService, Core, DeviceService, DisplayService, ProjectionService,
    SettingsService, UpdateService,
};
use crate::tasks::TaskTable;

/// Maximum time `engine_shutdown` waits for running tasks when `grace_ms` is
/// zero, and the cap for any requested grace period.
const MAX_SHUTDOWN_GRACE: Duration = Duration::from_secs(30);

/// Default grace period used when a shutdown request passes `grace_ms: 0`.
const DEFAULT_SHUTDOWN_GRACE: Duration = Duration::from_secs(3);

/// Grace period after the last UI connection closes while a projection session
/// is active (D5: quit immediately without a session, 30 s with one).
const UI_OFFLINE_GRACE: Duration = Duration::from_secs(30);

/// Delay before an idle-quit starts, giving a reconnecting UI a chance to
/// attach before the Engine stops.
const UI_OFFLINE_SETTLE: Duration = Duration::from_millis(400);

/// Grace period when Windows is ending the session (log-off / shutdown).
///
/// Windows only gives a process a few seconds after `WM_ENDSESSION` before it
/// is terminated, so the Engine stops an active projection, cancels whatever
/// is still running after this short drain window, and exits.
const POWER_OFF_SHUTDOWN_GRACE: Duration = Duration::from_millis(1200);

/// The Engine process core: services + request dispatch.
pub struct Engine {
    core: Arc<Core>,
    settings: Arc<SettingsService>,
    devices: Arc<DeviceService>,
    display: Arc<DisplayService>,
    projection: Arc<ProjectionService>,
    update: Arc<UpdateService>,
    announcements: Arc<AnnouncementService>,
    log_tail: Arc<LogStore>,
    app: Arc<Mutex<Option<GuiBackend>>>,
    ui_exe: Mutex<Option<PathBuf>>,
    ui_clients: AtomicUsize,
    ui_seen: AtomicBool,
    ui_offline_since: Mutex<Option<Instant>>,
    ui_quit_started: AtomicBool,
    exit_reason: Arc<Mutex<Option<String>>>,
}

impl Engine {
    /// Builds the Engine runtime for the given path resolver.
    #[must_use]
    pub fn new(resolver: PathResolver) -> Arc<Self> {
        let hub = EventHub::new();
        let rev = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let tasks = TaskTable::new(Arc::clone(&hub), Arc::clone(&rev));
        let logger = Logger::open(
            resolver.log_path(),
            &format!("engine pid={}", std::process::id()),
            LogOptions {
                min_level: Level::Info,
                console: false,
                local_time: true,
                show_level: true,
                ..LogOptions::default()
            },
        );
        let logs = LogStore::new(Arc::clone(&hub), Some(logger));
        let core = Core::new(resolver, hub, Arc::clone(&logs), tasks, rev);
        let settings = Arc::new(SettingsService::new(Arc::clone(&core)));
        let devices = Arc::new(DeviceService::new(Arc::clone(&core)));
        let display = Arc::new(DisplayService::new(Arc::clone(&core)));
        let projection = Arc::new(ProjectionService::new(Arc::clone(&core)));
        let update = Arc::new(UpdateService::new(Arc::clone(&core), Arc::clone(&settings)));
        let announcements = Arc::new(AnnouncementService::new(
            Arc::clone(&core),
            Arc::clone(&settings),
        ));
        Arc::new(Self {
            core,
            settings,
            devices,
            display,
            projection,
            update,
            announcements,
            log_tail: logs,
            app: Arc::new(Mutex::new(None)),
            ui_exe: Mutex::new(None),
            ui_clients: AtomicUsize::new(0),
            ui_seen: AtomicBool::new(false),
            ui_offline_since: Mutex::new(None),
            ui_quit_started: AtomicBool::new(false),
            exit_reason: Arc::new(Mutex::new(None)),
        })
    }

    /// Shared runtime.
    #[must_use]
    pub fn core(&self) -> &Arc<Core> {
        &self.core
    }

    /// Settings service.
    #[must_use]
    pub fn settings(&self) -> &Arc<SettingsService> {
        &self.settings
    }

    /// Device service.
    #[must_use]
    pub fn devices(&self) -> &Arc<DeviceService> {
        &self.devices
    }

    /// Virtual display service.
    #[must_use]
    pub fn display(&self) -> &Arc<DisplayService> {
        &self.display
    }

    /// Projection state service.
    #[must_use]
    pub fn projection(&self) -> &Arc<ProjectionService> {
        &self.projection
    }

    /// Update service.
    #[must_use]
    pub fn update(&self) -> &Arc<UpdateService> {
        &self.update
    }

    /// Announcement service.
    #[must_use]
    pub fn announcements(&self) -> &Arc<AnnouncementService> {
        &self.announcements
    }

    /// Marks the Engine ready and publishes the first `engine_state` event.
    pub fn mark_ready(&self) {
        self.core.set_lifecycle(EngineLifecycle::Ready);
        self.core.logs().info(&format!(
            "engine ready (version {}, pid {})",
            crate::VERSION,
            std::process::id()
        ));
    }

    /// Attaches the UI application layer once startup has resolved paths.
    ///
    /// The UI compatibility requests (`ui_snapshot`, `ui_act`, ...) are served
    /// by this backend, so `dx-engine` does not link the windowing stack.
    pub fn attach_app(&self, app: GuiBackend) {
        if let Ok(mut guard) = self.app.lock() {
            *guard = Some(app);
        }
    }

    /// Records the UI executable used for Explorer-token notifications.
    pub fn set_ui_exe(&self, path: PathBuf) {
        if let Ok(mut guard) = self.ui_exe.lock() {
            *guard = Some(path);
        }
    }

    /// UI executable to notify through; falls back to this executable.
    #[must_use]
    pub fn ui_exe(&self) -> PathBuf {
        if let Ok(guard) = self.ui_exe.lock() {
            if let Some(path) = guard.as_ref() {
                return path.clone();
            }
        }
        std::env::current_exe().unwrap_or_else(|_| PathBuf::from("DroidExtend.exe"))
    }

    /// Registers one more connected UI connection.
    pub fn ui_connected(&self) {
        self.ui_clients.fetch_add(1, Ordering::SeqCst);
        self.ui_seen.store(true, Ordering::SeqCst);
        if let Ok(mut guard) = self.ui_offline_since.lock() {
            *guard = None;
        }
    }

    /// Registers that a UI connection ended.
    ///
    /// The client count is only cleared when the last connection went away:
    /// a short-lived second connection (for example a diagnostic helper) must
    /// not zero the counter while the real UI is still attached, otherwise
    /// `tick()` would treat the Engine as having no UI and shut it down.
    pub fn ui_disconnected(&self) {
        let previous = self.ui_clients.fetch_sub(1, Ordering::SeqCst);
        if previous <= 1 {
            // Saturating: a stray disconnect without a matching connect must
            // not leave the counter at `usize::MAX`.
            self.ui_clients.store(0, Ordering::SeqCst);
            if let Ok(mut guard) = self.ui_offline_since.lock() {
                guard.get_or_insert_with(Instant::now);
            }
        }
    }

    /// Reason recorded when the shutdown drain started, if any.
    ///
    /// Logged at process exit and exported in diagnostics so an unexpected
    /// Engine exit can be told apart from an orderly one.
    #[must_use]
    pub fn exit_reason(&self) -> Option<String> {
        self.exit_reason.lock().ok().and_then(|guard| guard.clone())
    }

    /// Handles a Windows session/power message.
    ///
    /// `QueryEndSession` only logs; `EndSession` starts the orderly shutdown
    /// with the short log-off grace period; suspend/resume are logged so the
    /// log shows when the machine slept.
    pub fn handle_session_event(&self, event: SessionEvent) {
        match event {
            SessionEvent::QueryEndSession => {
                self.core
                    .logs()
                    .info("windows is querying whether the session can end");
            }
            SessionEvent::EndSession => {
                self.core
                    .logs()
                    .warn("windows session is ending; stopping the engine");
                self.begin_session_end();
            }
            SessionEvent::PowerSuspend => {
                self.core.logs().info("system is about to suspend");
            }
            SessionEvent::PowerResume => {
                self.core.logs().info("system resumed from suspend");
            }
        }
    }

    /// Starts watching Windows session/power messages on this process.
    ///
    /// The returned watcher thread creates its own hidden top-level window
    /// (`dx_core::session::SessionHook`) and stops once the Engine has
    /// requested shutdown (or the hook channel closes).
    pub fn spawn_session_watch(self: &Arc<Self>) -> Result<(), String> {
        let (hook, rx) = dx_core::session::SessionHook::spawn().map_err(|e| e.to_string())?;
        let engine = Arc::clone(self);
        thread::Builder::new()
            .name("dx-engine-session".into())
            .spawn(move || {
                let _hook = hook;
                loop {
                    if engine.core.shutdown_requested() {
                        break;
                    }
                    match rx.recv_timeout(Duration::from_millis(250)) {
                        Ok(event) => engine.handle_session_event(event),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
            .map(|_| ())
            .map_err(|e| format!("spawn session watcher thread: {e}"))
    }

    /// Periodic housekeeping: idle-quit after the last UI is gone (D5).
    pub fn tick(&self) {
        if self.core.shutdown_requested() || self.ui_quit_started.load(Ordering::SeqCst) {
            return;
        }
        let wants_quit = self.with_app(|app| app.wants_quit()).unwrap_or(false);
        if wants_quit {
            self.begin_ui_quit("ui backend requested quit");
            return;
        }
        if !self.ui_seen.load(Ordering::SeqCst) || self.ui_clients.load(Ordering::SeqCst) > 0 {
            return;
        }
        let elapsed = self
            .ui_offline_since
            .lock()
            .ok()
            .and_then(|guard| *guard)
            .map(|since| since.elapsed())
            .unwrap_or(Duration::ZERO);
        let active = self
            .with_app(|app| app.has_active_session())
            .unwrap_or(false);
        let limit = if active {
            UI_OFFLINE_GRACE
        } else {
            UI_OFFLINE_SETTLE
        };
        if elapsed >= limit {
            self.begin_ui_quit(if active {
                "last UI disconnected with an active session; grace elapsed"
            } else {
                "last UI disconnected; no active session"
            });
        }
    }

    fn with_app<R>(&self, f: impl FnOnce(&mut GuiBackend) -> R) -> Option<R> {
        let mut guard = self.app.lock().ok()?;
        guard.as_mut().map(f)
    }

    fn begin_ui_quit(&self, reason: &'static str) {
        if self.ui_quit_started.swap(true, Ordering::SeqCst) || self.core.shutdown_requested() {
            return;
        }
        self.core.logs().info(reason);
        let core = Arc::clone(&self.core);
        let app = Arc::clone(&self.app);
        let exit_reason = Arc::clone(&self.exit_reason);
        let _ = thread::Builder::new()
            .name("dx-engine-idle-quit".into())
            .spawn(move || {
                if let Ok(mut guard) = app.lock() {
                    if let Some(backend) = guard.as_mut() {
                        backend.shutdown(ShutdownReason::Quit);
                    }
                }
                begin_shutdown(
                    core,
                    exit_reason,
                    DEFAULT_SHUTDOWN_GRACE,
                    "idle shutdown: no UI attached",
                );
            });
    }

    /// Starts the orderly shutdown when Windows is ending the session.
    fn begin_session_end(&self) {
        if self.ui_quit_started.swap(true, Ordering::SeqCst) || self.core.shutdown_requested() {
            return;
        }
        let core = Arc::clone(&self.core);
        let app = Arc::clone(&self.app);
        let exit_reason = Arc::clone(&self.exit_reason);
        let _ = thread::Builder::new()
            .name("dx-engine-session-end".into())
            .spawn(move || {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if let Ok(mut guard) = app.lock() {
                        if let Some(backend) = guard.as_mut() {
                            backend.shutdown(ShutdownReason::PowerOff);
                        }
                    }
                }));
                begin_shutdown(
                    core,
                    exit_reason,
                    POWER_OFF_SHUTDOWN_GRACE,
                    "windows session ending",
                );
            });
    }

    /// Full state snapshot.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            rev: self.core.rev(),
            engine: self.core.status(),
            settings: self.settings.snapshot(),
            devices: self.devices.list(),
            display: self.display.state(),
            session: self.projection.state(),
            update: self.update.snapshot(),
            announcements: self.announcements.state(),
            ask: AskState {
                prompts: Vec::new(),
            },
        }
    }

    /// Handles one request and wraps the result into a response.
    ///
    /// `hello` is validated with `check_peer_version`; the server closes the
    /// connection after an incompatible handshake response.
    #[must_use]
    pub fn handle(&self, request: &Request) -> Response {
        match self.dispatch(request) {
            Ok(data) => Response::ok(data),
            Err(error) => Response::err(error),
        }
    }

    fn dispatch(&self, request: &Request) -> Result<ResponseData, ProtocolError> {
        match request {
            Request::Hello(hello) => {
                let peer: ProtocolVersion = hello.protocol_version.into();
                let negotiated = check_peer_version(peer)?;
                let capabilities = hello.capabilities.intersection(&Capabilities::all());
                Ok(ResponseData::Hello(Box::new(HelloAck {
                    engine: self.core.info(),
                    protocol: negotiated,
                    capabilities,
                    snapshot_rev: self.core.rev(),
                })))
            }
            Request::Snapshot => Ok(ResponseData::Snapshot(Box::new(self.snapshot()))),
            Request::EngineStatus => {
                // `session_running` reflects the live backend state: a projection
                // session, stream or other backend work in progress (the same
                // predicate the idle-quit watchdog uses).
                let mut status = self.core.status();
                status.session_running = self
                    .with_app(|app| app.has_active_session())
                    .unwrap_or(false);
                Ok(ResponseData::EngineStatus(Box::new(status)))
            }
            Request::EngineShutdown(shutdown) => self.shutdown(shutdown),
            Request::Cancel(cancel) => {
                let outcome = match &cancel.target {
                    CancelTarget::Task(task_id) => self.core.tasks().cancel(task_id),
                    // Requests are served synchronously per connection, so there
                    // is no other in-flight request to cancel on this side yet.
                    CancelTarget::Request(_) => CancelOutcome::NotFound,
                };
                Ok(ResponseData::Cancel(CancelAck { outcome }))
            }
            Request::SettingsGet => Ok(ResponseData::Settings(Box::new(self.settings.snapshot()))),
            Request::SettingsUpdate(SettingsUpdateRequest { changes }) => Ok(
                ResponseData::Settings(Box::new(self.settings.update(changes)?)),
            ),
            Request::SettingsReset => Ok(ResponseData::Settings(Box::new(self.settings.reset()?))),
            Request::DeviceList => Ok(ResponseData::DeviceList(Box::new(self.devices.list()))),
            Request::DeviceRefresh => {
                Ok(ResponseData::DeviceList(Box::new(self.devices.refresh()?)))
            }
            Request::DeviceDiagnose(_diagnose) => {
                let handle = self.devices.start_diagnose();
                Ok(ResponseData::TaskAccepted(TaskAccepted {
                    task_id: handle.id(),
                }))
            }
            Request::DeviceInstallApk(_) => {
                self.devices.install_apk()?;
                Ok(ResponseData::Done)
            }
            Request::DeviceInstallUsbDriver => {
                self.devices.install_usb_driver()?;
                Ok(ResponseData::Done)
            }
            Request::DisplayAttach(attach) => {
                let state = self.display.attach(
                    attach.width,
                    attach.height,
                    attach.refresh_hz,
                    &self.settings.current(),
                )?;
                Ok(ResponseData::Display(Box::new(state)))
            }
            Request::DisplayDetach(_) => {
                Ok(ResponseData::Display(Box::new(self.display.detach()?)))
            }
            Request::DisplayVddOn => Ok(ResponseData::Display(Box::new(
                self.display.set_vdd_enabled(true)?,
            ))),
            Request::DisplayVddOff => Ok(ResponseData::Display(Box::new(
                self.display.set_vdd_enabled(false)?,
            ))),
            Request::DisplayInstall => {
                let handle = self.display.start_install();
                Ok(ResponseData::TaskAccepted(TaskAccepted {
                    task_id: handle.id(),
                }))
            }
            Request::DisplayUninstall => {
                let handle = self.display.start_uninstall();
                Ok(ResponseData::TaskAccepted(TaskAccepted {
                    task_id: handle.id(),
                }))
            }
            Request::DisplayCleanupOrphans => {
                self.display.cleanup_orphans()?;
                Ok(ResponseData::Done)
            }
            Request::DisplayFix => {
                self.display.start_fix()?;
                Ok(ResponseData::Done)
            }
            Request::SessionStart(start) => {
                let state = self.projection.start(start.serial.clone(), start.restart)?;
                Ok(ResponseData::Session(Box::new(state)))
            }
            Request::SessionStop => {
                let state = self.projection.stop()?;
                Ok(ResponseData::Session(Box::new(state)))
            }
            Request::SessionState => Ok(ResponseData::Session(Box::new(self.projection.state()))),
            Request::UpdateCheck => Ok(ResponseData::Update(Box::new(self.update.check()))),
            Request::UpdateInstall(UpdateInstallRequest { version }) => {
                let handle = self.update.start_install(version.clone());
                Ok(ResponseData::TaskAccepted(TaskAccepted {
                    task_id: handle.id(),
                }))
            }
            Request::AnnouncementsCheck => Ok(ResponseData::Announcements(Box::new(
                self.announcements.check(),
            ))),
            Request::AnnouncementsRead(read) => Ok(ResponseData::Announcements(Box::new(
                self.announcements.read(&read.ids),
            ))),
            Request::TaskAnswer(answer) => {
                let handle = self
                    .core
                    .tasks()
                    .handle(&answer.task_id)
                    .ok_or_else(|| ProtocolError::not_found("task not found"))?;
                if handle.offer_answer(answer.choice.clone()) {
                    Ok(ResponseData::Done)
                } else {
                    Err(ProtocolError::not_found(
                        "task is not waiting for an answer",
                    ))
                }
            }
            Request::DiagnosticLinkspeed(_) => Err(not_migrated("diagnostic_linkspeed")),
            Request::DiagnosticCursorCheck => Err(not_migrated("diagnostic_cursor_check")),
            Request::LogsGet(LogsGetRequest { limit, before_ms }) => Ok(ResponseData::Logs(
                Box::new(self.log_tail.entries(*limit, *before_ms)),
            )),
            Request::UiSnapshot => {
                let mut value = self
                    .with_app(|app| app.snapshot())
                    .ok_or_else(|| ProtocolError::resource("ui backend is not attached"))?;
                if let Value::Object(map) = &mut value {
                    map.insert(
                        "engine".into(),
                        json!({ "state": "connected", "detail": "" }),
                    );
                }
                Ok(ResponseData::Ui(UiReply { value }))
            }
            Request::UiLogs(request) => {
                let value = self
                    .with_app(|app| app.logs(request.since))
                    .ok_or_else(|| ProtocolError::resource("ui backend is not attached"))?;
                Ok(ResponseData::Ui(UiReply { value }))
            }
            Request::UiAct(request) => self.ui_act(request),
            Request::UiEvent(request) => {
                let event = match request.event.as_str() {
                    "hidden_to_tray" => BridgeUiEvent::HiddenToTray,
                    "shown" => BridgeUiEvent::Shown,
                    "theme_changed" => BridgeUiEvent::ThemeChanged(
                        request
                            .payload
                            .get("dark")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                    ),
                    "max_changed" => BridgeUiEvent::MaxChanged(
                        request
                            .payload
                            .get("maximized")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                    ),
                    other => {
                        return Err(ProtocolError::invalid_argument(format!(
                            "unknown ui event: {other}"
                        )));
                    }
                };
                self.with_app(|app| app.ui_event(event))
                    .ok_or_else(|| ProtocolError::resource("ui backend is not attached"))?;
                Ok(ResponseData::Done)
            }
            Request::UiGeometry(request) => {
                let geometry = WindowGeometry {
                    x: request.geometry.x,
                    y: request.geometry.y,
                    width: request.geometry.width,
                    height: request.geometry.height,
                    maximized: request.geometry.maximized,
                };
                self.with_app(|app| app.save_geometry(geometry))
                    .ok_or_else(|| ProtocolError::resource("ui backend is not attached"))?;
                Ok(ResponseData::Done)
            }
            Request::UiBoot => {
                let reply = self
                    .with_app(|app| UiBootReply {
                        dark: app.appearance().dark,
                        close_action: app.close_action().as_str().to_owned(),
                        geometry: app.saved_geometry().map(|geometry| {
                            dx_engine_protocol::UiGeometry {
                                x: geometry.x,
                                y: geometry.y,
                                width: geometry.width,
                                height: geometry.height,
                                maximized: geometry.maximized,
                            }
                        }),
                        lang: app.lang_code().to_owned(),
                        version: crate::VERSION.to_owned(),
                        pid: std::process::id(),
                        started_at_ms: self.core.info().started_at_ms,
                    })
                    .ok_or_else(|| ProtocolError::resource("ui backend is not attached"))?;
                Ok(ResponseData::UiBoot(Box::new(reply)))
            }
            Request::UiShutdown(request) => self.ui_shutdown(request),
        }
    }

    fn ui_act(
        &self,
        request: &dx_engine_protocol::UiActRequest,
    ) -> Result<ResponseData, ProtocolError> {
        let mut guard = self
            .app
            .lock()
            .map_err(|_| ProtocolError::internal("ui backend lock poisoned"))?;
        let app = guard
            .as_mut()
            .ok_or_else(|| ProtocolError::resource("ui backend is not attached"))?;
        let outcome = dispatch_act(app, &request.name, &request.payload);
        let value = json!({
            "result": outcome.result,
            "theme_changed": outcome.theme_changed,
            "quit": outcome.quit,
            "dark": app.appearance().dark,
            "close_action": app.close_action().as_str(),
        });
        Ok(ResponseData::Ui(UiReply { value }))
    }

    fn ui_shutdown(&self, request: &UiShutdownRequest) -> Result<ResponseData, ProtocolError> {
        if self.core.shutdown_requested() {
            return Ok(ResponseData::Done);
        }
        let reason = match request.reason {
            UiShutdownReason::Quit => ShutdownReason::Quit,
            UiShutdownReason::PowerOff => ShutdownReason::PowerOff,
        };
        self.core.logs().info(&format!(
            "ui requested application shutdown ({:?})",
            request.reason
        ));
        self.ui_quit_started.store(true, Ordering::SeqCst);
        let grace = if request.reason == UiShutdownReason::PowerOff {
            POWER_OFF_SHUTDOWN_GRACE
        } else {
            DEFAULT_SHUTDOWN_GRACE
        };
        let core = Arc::clone(&self.core);
        let app = Arc::clone(&self.app);
        let exit_reason = Arc::clone(&self.exit_reason);
        let _ = thread::Builder::new()
            .name("dx-engine-ui-shutdown".into())
            .spawn(move || {
                thread::sleep(Duration::from_millis(120));
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if let Ok(mut guard) = app.lock() {
                        if let Some(backend) = guard.as_mut() {
                            backend.shutdown(reason);
                        }
                    }
                }));
                begin_shutdown(core, exit_reason, grace, "ui shutdown completed");
            });
        Ok(ResponseData::Done)
    }

    /// Reports a shutdown as soon as possible, then drains in the background.
    fn shutdown(&self, shutdown: &ShutdownRequest) -> Result<ResponseData, ProtocolError> {
        if self.core.shutdown_requested() {
            return Ok(ResponseData::Done);
        }
        let requested = if shutdown.grace_ms == 0 {
            DEFAULT_SHUTDOWN_GRACE
        } else {
            Duration::from_millis(u64::from(shutdown.grace_ms))
        };
        let grace = requested.min(MAX_SHUTDOWN_GRACE);
        let text = format!("shutdown requested by UI ({:?})", shutdown.reason);
        self.ui_quit_started.store(true, Ordering::SeqCst);
        begin_shutdown(
            Arc::clone(&self.core),
            Arc::clone(&self.exit_reason),
            grace,
            &text,
        );
        Ok(ResponseData::Done)
    }
}

/// Starts the shutdown drain on a background thread.
fn begin_shutdown(
    core: Arc<Core>,
    exit_reason: Arc<Mutex<Option<String>>>,
    grace: Duration,
    reason: &str,
) {
    if core.shutdown_requested() {
        return;
    }
    if let Ok(mut guard) = exit_reason.lock() {
        guard.get_or_insert_with(|| reason.to_owned());
    }
    core.set_lifecycle(EngineLifecycle::Draining);
    core.logs().info(reason);
    let tasks = Arc::clone(core.tasks());
    let logs = Arc::clone(core.logs());
    let _ = thread::Builder::new()
        .name("dx-engine-drain".into())
        .spawn(move || {
            let drained = tasks.drain(grace);
            if !drained {
                logs.warn("shutdown grace elapsed; cancelling remaining tasks");
                tasks.cancel_all();
                let _ = tasks.drain(Duration::from_secs(2));
            }
            core.set_lifecycle(EngineLifecycle::Stopping);
            thread::sleep(Duration::from_millis(60));
            core.set_lifecycle(EngineLifecycle::Stopped);
            logs.info("engine stopped");
            thread::sleep(Duration::from_millis(60));
            core.request_shutdown();
        });
}
