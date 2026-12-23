//! Application service layer of the Engine process (stage 4 of the split).
//!
//! Each service validates request parameters, orchestrates the existing
//! business crates (`dx-core`, `dx-device`, `dx-display`, `dx-update`, ...),
//! converts failures into [`ProtocolError`], keeps the state snapshot current
//! and publishes protocol events through the shared event hub.
//!
//! Services are synchronous. Work that can take noticeably long runs through
//! the task table (`crate::tasks`) and reports through `TaskUpdate` events.
//!
//! [`Core`] is the shared runtime every service holds: path resolver, event
//! hub, log store, task table, snapshot revision and Engine lifecycle.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use dx_core::clock::now_unix_ms;
use dx_core::paths::PathResolver;
use dx_engine_protocol::{
    Capabilities, EngineInfo, EngineLifecycle, EngineStateEvent, EngineStatus, Event, ProtocolError,
};

use crate::events::EventHub;
use crate::logs::LogStore;
use crate::tasks::TaskTable;

pub mod announcements;
pub mod devices;
pub mod display;
pub mod projection;
pub mod settings;
pub mod update;

pub use announcements::AnnouncementService;
pub use devices::DeviceService;
pub use display::DisplayService;
pub use projection::ProjectionService;
pub use settings::SettingsService;
pub use update::UpdateService;

/// Engine build version reported through `EngineInfo` and `HelloAck`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Error returned by operations that the Engine service layer does not own yet.
///
/// Stage 4 moves the service layer into the Engine process while the UI keeps
/// running its existing in-process orchestration; the operations listed in the
/// stage 4 report still belong to the UI flow until stage 5. Returning an
/// explicit structured error keeps the protocol honest: no fabricated results.
#[must_use]
pub fn not_migrated(operation: &str) -> ProtocolError {
    ProtocolError::resource(format!(
        "{operation} is not served by the Engine yet; the UI process still owns this flow"
    ))
}

/// Failure of a business crate call, mapped to a stable protocol code.
#[must_use]
pub fn map_error(
    code: dx_engine_protocol::ErrorCode,
    operation: &str,
    err: &dyn std::fmt::Display,
) -> ProtocolError {
    ProtocolError::new(code, format!("{operation}: {err}"))
}

/// Shared runtime handed to every service and to the IPC server.
pub struct Core {
    resolver: PathResolver,
    events: Arc<EventHub>,
    logs: Arc<LogStore>,
    tasks: Arc<TaskTable>,
    rev: Arc<AtomicU64>,
    started_at_ms: u64,
    pid: u32,
    lifecycle: Mutex<EngineLifecycle>,
    session_running: AtomicBool,
    stop_requested: AtomicBool,
    stop_signal: Mutex<bool>,
    stop_cond: Condvar,
}

impl Core {
    /// Creates the shared runtime. `rev` must be the same counter the task
    /// table was built with so task events and snapshot revisions stay ordered.
    #[must_use]
    pub fn new(
        resolver: PathResolver,
        events: Arc<EventHub>,
        logs: Arc<LogStore>,
        tasks: Arc<TaskTable>,
        rev: Arc<AtomicU64>,
    ) -> Arc<Self> {
        Arc::new(Self {
            resolver,
            events,
            logs,
            tasks,
            rev,
            started_at_ms: now_unix_ms(),
            pid: std::process::id(),
            lifecycle: Mutex::new(EngineLifecycle::Starting),
            session_running: AtomicBool::new(false),
            stop_requested: AtomicBool::new(false),
            stop_signal: Mutex::new(false),
            stop_cond: Condvar::new(),
        })
    }

    /// Path resolver used for data directory, settings and logs.
    #[must_use]
    pub fn resolver(&self) -> &PathResolver {
        &self.resolver
    }

    /// Resolved data directory (settings, caches and logs live here).
    #[must_use]
    pub fn data_dir(&self) -> PathBuf {
        self.resolver.data_dir()
    }

    /// Event hub every service publishes to.
    #[must_use]
    pub fn events(&self) -> &Arc<EventHub> {
        &self.events
    }

    /// Log store (ring buffer + file logger + log events).
    #[must_use]
    pub fn logs(&self) -> &Arc<LogStore> {
        &self.logs
    }

    /// Task table for background operations.
    #[must_use]
    pub fn tasks(&self) -> &Arc<TaskTable> {
        &self.tasks
    }

    /// Current snapshot revision.
    #[must_use]
    pub fn rev(&self) -> u64 {
        self.rev.load(Ordering::SeqCst)
    }

    /// Bumps the snapshot revision and returns the new value.
    pub fn bump_rev(&self) -> u64 {
        self.rev.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Publishes a domain event to every subscriber.
    pub fn publish(&self, event: Event) {
        self.events.publish(event);
    }

    /// Identity block reported in `HelloAck` and `EngineStatus`.
    #[must_use]
    pub fn info(&self) -> EngineInfo {
        EngineInfo {
            version: VERSION.to_string(),
            pid: self.pid,
            started_at_ms: self.started_at_ms,
        }
    }

    /// Current lifecycle state.
    #[must_use]
    pub fn lifecycle(&self) -> EngineLifecycle {
        *self.lifecycle.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Moves the Engine to a new lifecycle state, bumps the snapshot revision
    /// and broadcasts `engine_state`.
    pub fn set_lifecycle(&self, lifecycle: EngineLifecycle) -> u64 {
        {
            let mut guard = self.lifecycle.lock().unwrap_or_else(|p| p.into_inner());
            *guard = lifecycle;
        }
        let rev = self.bump_rev();
        self.publish(Event::EngineState(EngineStateEvent {
            lifecycle,
            snapshot_rev: rev,
            active_tasks: self.tasks.active_count(),
        }));
        rev
    }

    /// Tracks whether a projection session is running (used by `EngineStatus`).
    pub fn set_session_running(&self, running: bool) {
        self.session_running.store(running, Ordering::SeqCst);
    }

    /// Whether a projection session is currently running.
    #[must_use]
    pub fn session_running(&self) -> bool {
        self.session_running.load(Ordering::SeqCst)
    }

    /// Status block returned by `engine_status` and embedded in `Snapshot`.
    #[must_use]
    pub fn status(&self) -> EngineStatus {
        EngineStatus {
            lifecycle: self.lifecycle(),
            info: self.info(),
            snapshot_rev: self.rev(),
            capabilities: Capabilities::all(),
            active_tasks: self.tasks.active_count(),
            session_running: self.session_running(),
        }
    }

    /// Asks the Engine to shut down (idempotent). The server loop observes the
    /// flag and performs the draining sequence.
    pub fn request_shutdown(&self) {
        self.stop_requested.store(true, Ordering::SeqCst);
        {
            let mut guard = self.stop_signal.lock().unwrap_or_else(|p| p.into_inner());
            *guard = true;
        }
        self.stop_cond.notify_all();
    }

    /// True once a shutdown was requested.
    #[must_use]
    pub fn shutdown_requested(&self) -> bool {
        self.stop_requested.load(Ordering::SeqCst)
    }

    /// Waits until shutdown is requested or `timeout` elapses. Returns true
    /// when shutdown was requested.
    #[must_use]
    pub fn wait_shutdown(&self, timeout: Duration) -> bool {
        if self.stop_requested.load(Ordering::SeqCst) {
            return true;
        }
        let deadline = Instant::now() + timeout;
        let mut guard = self.stop_signal.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            if *guard {
                return true;
            }
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            let wait = (deadline - now).min(Duration::from_millis(100));
            guard = self
                .stop_cond
                .wait_timeout(guard, wait)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        }
    }
}
