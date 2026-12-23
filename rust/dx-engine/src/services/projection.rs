//! Projection (streaming session) state service.
//!
//! The session orchestration still lives inside the UI process in this stage;
//! the Engine owns the state shape and the request boundary so the phase-5
//! migration only replaces the method bodies. Until then `start` and `stop`
//! fail with a stable `resource` error that tells the caller which flow has
//! not been migrated yet.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use dx_core::clock::now_unix_ms;
use dx_engine_protocol::{ProtocolError, SessionPhase, SessionState, SessionStats};

use super::{not_migrated, Core};

/// Session projection state served to the UI.
pub struct ProjectionService {
    core: Arc<Core>,
    state: Mutex<SessionState>,
}

fn idle_session() -> SessionState {
    SessionState {
        phase: SessionPhase::Idle,
        running: false,
        device_serial: None,
        mode: None,
        encoder: None,
        stats: SessionStats::default(),
        error: None,
        updated_at_ms: now_unix_ms(),
    }
}

impl ProjectionService {
    /// Creates the service with an idle session.
    #[must_use]
    pub fn new(core: Arc<Core>) -> Self {
        Self {
            core,
            state: Mutex::new(idle_session()),
        }
    }

    /// Current projection state.
    #[must_use]
    pub fn state(&self) -> SessionState {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    /// Starts a projection session (migrated in stage 5).
    pub fn start(
        &self,
        _serial: Option<String>,
        _restart: bool,
    ) -> Result<SessionState, ProtocolError> {
        Err(not_migrated("session_start"))
    }

    /// Stops the projection session (migrated in stage 5).
    pub fn stop(&self) -> Result<SessionState, ProtocolError> {
        Err(not_migrated("session_stop"))
    }

    /// Periodic hook: refreshes the `updated_at_ms` when idle so the snapshot
    /// does not look stale. Does not bump the revision.
    pub fn tick_heartbeat(&self) {
        let _ = self.core.session_running.load(Ordering::Relaxed);
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.phase == SessionPhase::Idle {
            guard.updated_at_ms = now_unix_ms();
        }
    }
}
