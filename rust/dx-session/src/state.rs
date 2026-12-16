//! Session state machine.
//!
//! [`SessionMachine`] is the single source of truth for the session lifecycle.
//! [`crate::session`] drives it and the snapshot exposes [`SessionState`].
//! Illegal transitions return [`dx_core::DxError::InvalidInput`]; a repeated
//! `Start` while a session is active is rejected with a message containing
//! `already`.

use std::fmt;

/// Lifecycle state of one streaming session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SessionState {
    /// No session has been started yet (initial state after `spawn`).
    #[default]
    Idle,
    /// `start()` is in progress (binding the server, preparing the pump).
    Starting,
    /// The server listens for a phone; no phone is connected.
    Listening,
    /// A phone is connected and frames are being streamed.
    Streaming,
    /// Capture died or stalled and the watchdog is restarting it.
    RecoveringCapture,
    /// `stop()` is shutting down the server, capture and pump.
    Stopping,
    /// The session stopped cleanly and may be started again.
    Stopped,
    /// The session failed to start or hit a fatal error.
    Failed,
}

impl SessionState {
    /// Lower-case identifier used in events, logs and CLI output.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Starting => "starting",
            Self::Listening => "listening",
            Self::Streaming => "streaming",
            Self::RecoveringCapture => "recovering_capture",
            Self::Stopping => "stopping",
            Self::Stopped => "stopped",
            Self::Failed => "failed",
        }
    }

    /// Whether the session is in a live state (`Listening`, `Streaming` or
    /// `RecoveringCapture`).
    #[must_use]
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Listening | Self::Streaming | Self::RecoveringCapture
        )
    }
}

impl fmt::Display for SessionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Inputs accepted by [`SessionMachine::transition`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionTrigger {
    /// A `start` command was accepted.
    Start,
    /// The server started and the session began listening.
    Started,
    /// Starting the server failed.
    StartFailed,
    /// The phone completed the handshake.
    ClientConnected,
    /// The phone connection dropped.
    ClientDisconnected,
    /// The watchdog detected a dead or stalled capture.
    CaptureLost,
    /// Capture started (initial start); `connected` reflects the phone link.
    CaptureStarted {
        /// Whether a phone is connected right now.
        connected: bool,
    },
    /// Capture was restarted after a loss; `connected` reflects the phone link.
    CaptureRecovered {
        /// Whether a phone is connected right now.
        connected: bool,
    },
    /// A capture restart attempt failed; the session keeps its current state.
    CaptureFailed,
    /// A `stop` command was accepted.
    Stop,
    /// The shutdown sequence finished.
    Stopped,
    /// An unrecoverable error occurred.
    Fatal,
}

impl fmt::Display for SessionTrigger {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Start => f.write_str("start"),
            Self::Started => f.write_str("started"),
            Self::StartFailed => f.write_str("start_failed"),
            Self::ClientConnected => f.write_str("client_connected"),
            Self::ClientDisconnected => f.write_str("client_disconnected"),
            Self::CaptureLost => f.write_str("capture_lost"),
            Self::CaptureStarted { connected } => {
                write!(f, "capture_started(connected={connected})")
            }
            Self::CaptureRecovered { connected } => {
                write!(f, "capture_recovered(connected={connected})")
            }
            Self::CaptureFailed => f.write_str("capture_failed"),
            Self::Stop => f.write_str("stop"),
            Self::Stopped => f.write_str("stopped"),
            Self::Fatal => f.write_str("fatal"),
        }
    }
}

/// Explicit session state machine.
#[derive(Debug, Clone)]
pub struct SessionMachine {
    state: SessionState,
}

impl Default for SessionMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionMachine {
    /// Create a machine in [`SessionState::Idle`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: SessionState::Idle,
        }
    }

    /// Current state.
    #[must_use]
    pub fn state(&self) -> SessionState {
        self.state
    }

    /// Apply `trigger`, updating the state on success.
    ///
    /// # Errors
    /// Returns [`dx_core::DxError::InvalidInput`] when the trigger is not legal
    /// in the current state. A `Start` while a session is already running is
    /// rejected with a message containing `already`.
    pub fn transition(&mut self, trigger: SessionTrigger) -> dx_core::Result<SessionState> {
        let next = self.next(trigger)?;
        self.state = next;
        Ok(next)
    }

    fn next(&self, trigger: SessionTrigger) -> dx_core::Result<SessionState> {
        use SessionState as S;
        use SessionTrigger as T;
        let state = self.state;
        match trigger {
            T::Start => match state {
                S::Idle | S::Stopped | S::Failed => Ok(S::Starting),
                S::Stopping => Err(dx_core::DxError::invalid(
                    "session is already stopping in state stopping",
                )),
                S::Starting | S::Listening | S::Streaming | S::RecoveringCapture => Err(
                    dx_core::DxError::invalid(format!("session already active in state {state}")),
                ),
            },
            T::Started => match state {
                S::Starting => Ok(S::Listening),
                _ => Err(invalid(trigger, state)),
            },
            T::StartFailed => match state {
                S::Starting => Ok(S::Failed),
                _ => Err(invalid(trigger, state)),
            },
            T::ClientConnected => match state {
                S::Listening | S::Streaming => Ok(S::Streaming),
                S::RecoveringCapture => Ok(S::RecoveringCapture),
                _ => Err(invalid(trigger, state)),
            },
            T::ClientDisconnected => match state {
                S::Streaming => Ok(S::Listening),
                S::Listening => Ok(S::Listening),
                S::RecoveringCapture => Ok(S::RecoveringCapture),
                _ => Err(invalid(trigger, state)),
            },
            T::CaptureLost => match state {
                S::Listening | S::Streaming | S::RecoveringCapture => Ok(S::RecoveringCapture),
                _ => Err(invalid(trigger, state)),
            },
            T::CaptureStarted { connected } | T::CaptureRecovered { connected } => match state {
                S::Listening | S::Streaming | S::RecoveringCapture => {
                    if connected {
                        Ok(S::Streaming)
                    } else {
                        Ok(S::Listening)
                    }
                }
                _ => Err(invalid(trigger, state)),
            },
            T::CaptureFailed => match state {
                S::Listening => Ok(S::Listening),
                S::Streaming => Ok(S::Streaming),
                S::RecoveringCapture => Ok(S::RecoveringCapture),
                _ => Err(invalid(trigger, state)),
            },
            T::Stop => match state {
                S::Listening | S::Streaming | S::RecoveringCapture => Ok(S::Stopping),
                _ => Err(invalid(trigger, state)),
            },
            T::Stopped => match state {
                S::Stopping => Ok(S::Stopped),
                _ => Err(invalid(trigger, state)),
            },
            T::Fatal => Ok(S::Failed),
        }
    }
}

fn invalid(trigger: SessionTrigger, state: SessionState) -> dx_core::DxError {
    dx_core::DxError::invalid(format!("invalid transition: {trigger} from {state}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine_in(state: SessionState) -> SessionMachine {
        SessionMachine { state }
    }

    #[test]
    fn as_str_matches_contract() {
        assert_eq!(SessionState::Idle.as_str(), "idle");
        assert_eq!(SessionState::Starting.as_str(), "starting");
        assert_eq!(SessionState::Listening.as_str(), "listening");
        assert_eq!(SessionState::Streaming.as_str(), "streaming");
        assert_eq!(
            SessionState::RecoveringCapture.as_str(),
            "recovering_capture"
        );
        assert_eq!(SessionState::Stopping.as_str(), "stopping");
        assert_eq!(SessionState::Stopped.as_str(), "stopped");
        assert_eq!(SessionState::Failed.as_str(), "failed");
        assert_eq!(SessionState::default(), SessionState::Idle);
        assert_eq!(SessionState::Streaming.to_string(), "streaming");
    }

    #[test]
    fn idle_can_start_and_illegal_events_are_rejected() {
        let mut m = SessionMachine::new();
        assert_eq!(m.state(), SessionState::Idle);
        for trigger in [
            SessionTrigger::Started,
            SessionTrigger::StartFailed,
            SessionTrigger::ClientConnected,
            SessionTrigger::ClientDisconnected,
            SessionTrigger::CaptureLost,
            SessionTrigger::CaptureStarted { connected: false },
            SessionTrigger::CaptureRecovered { connected: true },
            SessionTrigger::CaptureFailed,
            SessionTrigger::Stop,
            SessionTrigger::Stopped,
        ] {
            let before = m.state();
            let err = m.transition(trigger).expect_err("illegal from idle");
            assert!(
                matches!(err, dx_core::DxError::InvalidInput(_)),
                "{trigger}: {err}"
            );
            assert_eq!(m.state(), before);
        }
        assert_eq!(
            m.transition(SessionTrigger::Start).unwrap(),
            SessionState::Starting
        );
        assert_eq!(
            m.transition(SessionTrigger::Started).unwrap(),
            SessionState::Listening
        );
    }

    #[test]
    fn stopped_and_failed_can_start_again() {
        for state in [SessionState::Stopped, SessionState::Failed] {
            let mut m = machine_in(state);
            assert_eq!(
                m.transition(SessionTrigger::Start).unwrap(),
                SessionState::Starting
            );
        }
    }

    #[test]
    fn start_while_active_is_rejected_with_already_or_running() {
        for state in [
            SessionState::Starting,
            SessionState::Listening,
            SessionState::Streaming,
            SessionState::RecoveringCapture,
            SessionState::Stopping,
        ] {
            let mut m = machine_in(state);
            let err = m
                .transition(SessionTrigger::Start)
                .expect_err("repeat start");
            let text = err.to_string();
            assert!(
                matches!(err, dx_core::DxError::InvalidInput(_)),
                "{state}: {err}"
            );
            assert!(
                text.contains("already") || text.contains("running"),
                "state {state}: {text}"
            );
            assert_eq!(m.state(), state);
        }
    }

    #[test]
    fn start_failure_moves_to_failed() {
        let mut m = machine_in(SessionState::Starting);
        assert_eq!(
            m.transition(SessionTrigger::StartFailed).unwrap(),
            SessionState::Failed
        );
        assert_eq!(m.state(), SessionState::Failed);
    }

    #[test]
    fn listening_and_streaming_toggle_with_client() {
        let mut m = SessionMachine::new();
        m.transition(SessionTrigger::Start).unwrap();
        m.transition(SessionTrigger::Started).unwrap();
        assert_eq!(
            m.transition(SessionTrigger::ClientConnected).unwrap(),
            SessionState::Streaming
        );
        assert_eq!(
            m.transition(SessionTrigger::ClientConnected).unwrap(),
            SessionState::Streaming
        );
        assert_eq!(
            m.transition(SessionTrigger::ClientDisconnected).unwrap(),
            SessionState::Listening
        );
        assert_eq!(
            m.transition(SessionTrigger::ClientDisconnected).unwrap(),
            SessionState::Listening
        );
        assert_eq!(
            m.transition(SessionTrigger::ClientConnected).unwrap(),
            SessionState::Streaming
        );
    }

    #[test]
    fn capture_transitions_keep_client_state() {
        let mut m = machine_in(SessionState::Listening);
        assert_eq!(
            m.transition(SessionTrigger::CaptureLost).unwrap(),
            SessionState::RecoveringCapture
        );
        assert_eq!(
            m.transition(SessionTrigger::CaptureRecovered { connected: false })
                .unwrap(),
            SessionState::Listening
        );
        assert_eq!(
            m.transition(SessionTrigger::CaptureLost).unwrap(),
            SessionState::RecoveringCapture
        );
        assert_eq!(
            m.transition(SessionTrigger::CaptureRecovered { connected: true })
                .unwrap(),
            SessionState::Streaming
        );
        assert_eq!(
            m.transition(SessionTrigger::CaptureStarted { connected: true })
                .unwrap(),
            SessionState::Streaming
        );
        assert_eq!(
            m.transition(SessionTrigger::CaptureStarted { connected: false })
                .unwrap(),
            SessionState::Listening
        );
        assert_eq!(
            m.transition(SessionTrigger::CaptureFailed).unwrap(),
            SessionState::Listening
        );
        assert_eq!(
            m.transition(SessionTrigger::ClientConnected).unwrap(),
            SessionState::Streaming
        );
        assert_eq!(
            m.transition(SessionTrigger::CaptureFailed).unwrap(),
            SessionState::Streaming
        );
        assert_eq!(
            m.transition(SessionTrigger::CaptureLost).unwrap(),
            SessionState::RecoveringCapture
        );
        assert_eq!(
            m.transition(SessionTrigger::CaptureFailed).unwrap(),
            SessionState::RecoveringCapture
        );
        assert_eq!(
            m.transition(SessionTrigger::ClientDisconnected).unwrap(),
            SessionState::RecoveringCapture
        );
        assert_eq!(
            m.transition(SessionTrigger::ClientConnected).unwrap(),
            SessionState::RecoveringCapture
        );
    }

    #[test]
    fn stop_sequence_from_active_states() {
        for state in [
            SessionState::Listening,
            SessionState::Streaming,
            SessionState::RecoveringCapture,
        ] {
            let mut m = machine_in(state);
            assert_eq!(
                m.transition(SessionTrigger::Stop).unwrap(),
                SessionState::Stopping
            );
            assert_eq!(
                m.transition(SessionTrigger::Stopped).unwrap(),
                SessionState::Stopped
            );
            assert_eq!(
                m.transition(SessionTrigger::Start).unwrap(),
                SessionState::Starting
            );
        }
    }

    #[test]
    fn stop_from_idle_stopped_failed_is_illegal() {
        for state in [
            SessionState::Idle,
            SessionState::Stopped,
            SessionState::Failed,
            SessionState::Starting,
            SessionState::Stopping,
        ] {
            let mut m = machine_in(state);
            let err = m
                .transition(SessionTrigger::Stop)
                .expect_err("stop illegal");
            assert!(matches!(err, dx_core::DxError::InvalidInput(_)));
            assert!(err.to_string().contains("invalid transition"), "{err}");
            assert_eq!(m.state(), state);
        }
    }

    #[test]
    fn stopped_only_from_stopping() {
        for state in [
            SessionState::Idle,
            SessionState::Starting,
            SessionState::Listening,
            SessionState::Streaming,
            SessionState::RecoveringCapture,
            SessionState::Stopped,
            SessionState::Failed,
        ] {
            let mut m = machine_in(state);
            assert!(m.transition(SessionTrigger::Stopped).is_err(), "{state}");
        }
    }

    #[test]
    fn fatal_moves_any_state_to_failed() {
        for state in [
            SessionState::Idle,
            SessionState::Starting,
            SessionState::Listening,
            SessionState::Streaming,
            SessionState::RecoveringCapture,
            SessionState::Stopping,
            SessionState::Stopped,
            SessionState::Failed,
        ] {
            let mut m = machine_in(state);
            assert_eq!(
                m.transition(SessionTrigger::Fatal).unwrap(),
                SessionState::Failed
            );
        }
    }

    #[test]
    fn capture_events_illegal_before_start_and_after_stop() {
        for state in [
            SessionState::Idle,
            SessionState::Starting,
            SessionState::Stopping,
            SessionState::Stopped,
            SessionState::Failed,
        ] {
            for trigger in [
                SessionTrigger::CaptureLost,
                SessionTrigger::CaptureStarted { connected: true },
                SessionTrigger::CaptureRecovered { connected: false },
                SessionTrigger::CaptureFailed,
            ] {
                let mut m = machine_in(state);
                let err = m.transition(trigger).expect_err("capture event illegal");
                assert!(matches!(err, dx_core::DxError::InvalidInput(_)));
                assert!(err.to_string().contains("invalid transition"), "{err}");
            }
        }
    }

    #[test]
    fn active_states_only() {
        assert!(!SessionState::Idle.is_active());
        assert!(!SessionState::Starting.is_active());
        assert!(SessionState::Listening.is_active());
        assert!(SessionState::Streaming.is_active());
        assert!(SessionState::RecoveringCapture.is_active());
        assert!(!SessionState::Stopping.is_active());
        assert!(!SessionState::Stopped.is_active());
        assert!(!SessionState::Failed.is_active());
    }
}
