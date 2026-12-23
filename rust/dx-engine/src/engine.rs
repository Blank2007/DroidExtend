//! The Engine object: composes the service layer and maps protocol requests
//! onto it.
//!
//! Stage 4 keeps the request surface complete: every request in the protocol
//! has a handler here. Flows that still live in the UI process answer with a
//! structured `resource` error (`not_migrated`); flows whose business crate
//! already lives behind a service return real data. No handler fabricates
//! results.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use dx_core::log::{Level, LogOptions, Logger};
use dx_core::paths::PathResolver;
use dx_engine_protocol::version::check_peer_version;
use dx_engine_protocol::{
    AskState, CancelAck, CancelOutcome, CancelTarget, Capabilities, EngineLifecycle, HelloAck,
    LogsGetRequest, ProtocolError, ProtocolVersion, Request, Response, ResponseData,
    SettingsUpdateRequest, ShutdownRequest, Snapshot, TaskAccepted, UpdateInstallRequest,
};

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
            Request::EngineStatus => Ok(ResponseData::EngineStatus(Box::new(self.core.status()))),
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
        }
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
        self.core.set_lifecycle(EngineLifecycle::Draining);
        self.core
            .logs()
            .info(&format!("shutdown requested by UI ({:?})", shutdown.reason));
        let core = Arc::clone(&self.core);
        let tasks = Arc::clone(self.core.tasks());
        let logs = Arc::clone(self.core.logs());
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
        Ok(ResponseData::Done)
    }
}
