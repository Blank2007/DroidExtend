//! Events pushed from the Engine to the UI.
//!
//! Events are sequenced per connection. Some are state transitions that must
//! arrive in order and never be dropped; others are high-frequency updates
//! whose older values may be coalesced. [`Event::delivery`] states which is
//! which so the transport layer can apply the right policy.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::dto::{
    AnnouncementsState, AskState, DeviceList, DisplayState, EngineLifecycle, LogBatch,
    SessionState, SessionStats, TaskState, UpdateState,
};

/// How an event must be delivered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventDelivery {
    /// State transition or terminal task event: never dropped, never coalesced.
    MustDeliver,
    /// Periodic value: only the newest value matters; older undelivered events
    /// of the same key may be replaced.
    Coalesce(CoalesceKey),
    /// Informational; may be dropped when the connection is congested.
    Droppable,
}

/// Coalescing class of an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoalesceKey {
    /// Live session metrics (about 10 Hz).
    Metrics,
    /// Progress of a running task; terminal task updates are `MustDeliver`.
    TaskProgress,
    /// Log line batches.
    Logs,
}

/// Coarse Engine status change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineStateEvent {
    /// New lifecycle state.
    pub lifecycle: EngineLifecycle,
    /// Snapshot revision after the change.
    pub snapshot_rev: u64,
    /// Number of non-terminal background tasks.
    pub active_tasks: u32,
}

/// Background task update.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskUpdateEvent {
    /// Full state of the task after the update.
    pub task: TaskState,
}

/// Live session metrics. Latest value wins; older values are coalescable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetricsEvent {
    /// Latest metrics.
    pub session: SessionStats,
    /// Snapshot revision these metrics belong to.
    pub snapshot_rev: u64,
    /// Unix time in milliseconds when the sample was taken.
    pub timestamp_ms: u64,
}

/// Compatibility bridge notice pushed to the UI host.
///
/// `kind` is `changed` (the page should refresh its snapshot) or
/// `wants_quit` (the UI should begin its close flow).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiEvent {
    /// Notice kind.
    pub kind: String,
    /// Optional payload attached to the notice.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub data: Value,
}

/// Every event the Engine may push to a UI connection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// Engine lifecycle change.
    EngineState(EngineStateEvent),
    /// Task state change.
    TaskUpdate(TaskUpdateEvent),
    /// Device list changed.
    DeviceChanged(Box<DeviceList>),
    /// Virtual display state changed.
    DisplayChanged(Box<DisplayState>),
    /// Projection session state changed (not metrics).
    SessionChanged(Box<SessionState>),
    /// Live session metrics.
    Metrics(MetricsEvent),
    /// Update flow state changed.
    UpdateChanged(Box<UpdateState>),
    /// Announcement state changed.
    AnnouncementsChanged(Box<AnnouncementsState>),
    /// Log lines.
    Logs(LogBatch),
    /// Pending ask prompts changed.
    AskChanged(AskState),
    /// Compatibility bridge notice for the UI host.
    Ui(UiEvent),
}

impl Event {
    /// Stable wire name (`event` tag value).
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::EngineState(_) => "engine_state",
            Self::TaskUpdate(_) => "task_update",
            Self::DeviceChanged(_) => "device_changed",
            Self::DisplayChanged(_) => "display_changed",
            Self::SessionChanged(_) => "session_changed",
            Self::Metrics(_) => "metrics",
            Self::UpdateChanged(_) => "update_changed",
            Self::AnnouncementsChanged(_) => "announcements_changed",
            Self::Logs(_) => "logs",
            Self::AskChanged(_) => "ask_changed",
            Self::Ui(_) => "ui",
        }
    }

    /// Delivery policy for this event.
    ///
    /// Terminal task updates are never coalesced or dropped; non-terminal task
    /// updates and logs may be coalesced.
    #[must_use]
    pub fn delivery(&self) -> EventDelivery {
        match self {
            Self::EngineState(_)
            | Self::DeviceChanged(_)
            | Self::DisplayChanged(_)
            | Self::SessionChanged(_)
            | Self::UpdateChanged(_)
            | Self::AnnouncementsChanged(_)
            | Self::AskChanged(_)
            | Self::Ui(_) => EventDelivery::MustDeliver,
            Self::TaskUpdate(update) if update.task.phase.is_terminal() => {
                EventDelivery::MustDeliver
            }
            Self::TaskUpdate(_) => EventDelivery::Coalesce(CoalesceKey::TaskProgress),
            Self::Metrics(_) => EventDelivery::Coalesce(CoalesceKey::Metrics),
            Self::Logs(_) => EventDelivery::Coalesce(CoalesceKey::Logs),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::{
        AnnouncementsState, AskOption, AskPrompt, AskState, DeviceList, DisplayState,
        EngineLifecycle, LogBatch, LogEntry, LogLevel, LogSource, SessionPhase, SessionState,
        SessionStats, TaskPhase, TaskState, UpdatePhase, UpdateState,
    };

    fn task(phase: TaskPhase) -> Event {
        Event::TaskUpdate(TaskUpdateEvent {
            task: TaskState {
                task_id: "t-1".to_string(),
                kind: "session_start".to_string(),
                phase,
                progress: None,
                error: None,
                started_at_ms: 1,
                updated_at_ms: 2,
            },
        })
    }

    #[test]
    fn events_round_trip() {
        let events = vec![
            Event::EngineState(EngineStateEvent {
                lifecycle: EngineLifecycle::Ready,
                snapshot_rev: 3,
                active_tasks: 1,
            }),
            task(TaskPhase::Running),
            Event::DeviceChanged(Box::new(DeviceList {
                devices: vec![],
                updated_at_ms: 4,
            })),
            Event::DisplayChanged(Box::new(DisplayState {
                attached: false,
                display_id: None,
                mode: None,
                vdd_installed: None,
                available_modes: vec![],
                updated_at_ms: 4,
            })),
            Event::SessionChanged(Box::new(SessionState {
                phase: SessionPhase::Idle,
                running: false,
                device_serial: None,
                mode: None,
                encoder: None,
                stats: SessionStats::default(),
                error: None,
                updated_at_ms: 4,
            })),
            Event::Metrics(MetricsEvent {
                session: SessionStats {
                    fps: 60.0,
                    ..SessionStats::default()
                },
                snapshot_rev: 4,
                timestamp_ms: 5,
            }),
            Event::UpdateChanged(Box::new(UpdateState {
                phase: UpdatePhase::Checking,
                current_version: "3.3.2".to_string(),
                latest_version: None,
                notes: None,
                release_url: None,
                progress: None,
                error: None,
                checked_at_ms: None,
            })),
            Event::AnnouncementsChanged(Box::new(AnnouncementsState {
                enabled: true,
                items: vec![],
                unseen: 0,
                last_check_ms: None,
                last_error: None,
                fetched_at_ms: None,
            })),
            Event::Logs(LogBatch {
                entries: vec![LogEntry {
                    timestamp_ms: 1,
                    level: LogLevel::Info,
                    source: LogSource::Engine,
                    text: "hello".to_string(),
                }],
                dropped: 0,
            }),
            Event::AskChanged(AskState {
                prompts: vec![AskPrompt {
                    prompt_id: "p".to_string(),
                    kind: "update_install".to_string(),
                    title: "t".to_string(),
                    body: "b".to_string(),
                    options: vec![AskOption {
                        value: "yes".to_string(),
                        label: "Yes".to_string(),
                        primary: true,
                        destructive: false,
                    }],
                    default_choice: None,
                }],
            }),
            Event::Ui(UiEvent {
                kind: "changed".to_string(),
                data: Value::Null,
            }),
        ];
        let mut names = std::collections::BTreeSet::new();
        for event in &events {
            let json = serde_json::to_value(event).expect("serialize");
            let tag = json["event"].as_str().expect("event tag");
            assert_eq!(tag, event.name());
            assert!(names.insert(tag.to_string()), "duplicate event {tag}");
            let back: Event = serde_json::from_value(json).expect("deserialize");
            assert_eq!(&back, event);
        }
        assert_eq!(names.len(), 11);
    }

    #[test]
    fn delivery_policy_separates_state_from_metrics() {
        assert_eq!(
            Event::EngineState(EngineStateEvent {
                lifecycle: EngineLifecycle::Ready,
                snapshot_rev: 1,
                active_tasks: 0,
            })
            .delivery(),
            EventDelivery::MustDeliver
        );
        assert_eq!(
            Event::AskChanged(AskState::default()).delivery(),
            EventDelivery::MustDeliver
        );
        assert_eq!(
            task(TaskPhase::Running).delivery(),
            EventDelivery::Coalesce(CoalesceKey::TaskProgress)
        );
        assert_eq!(
            task(TaskPhase::WaitingForInput).delivery(),
            EventDelivery::Coalesce(CoalesceKey::TaskProgress)
        );
        for terminal in [
            TaskPhase::Succeeded,
            TaskPhase::Failed,
            TaskPhase::Cancelled,
            TaskPhase::TimedOut,
        ] {
            assert_eq!(
                task(terminal).delivery(),
                EventDelivery::MustDeliver,
                "terminal phase {terminal:?} must never be coalesced or dropped"
            );
        }
        assert_eq!(
            Event::Metrics(MetricsEvent {
                session: SessionStats::default(),
                snapshot_rev: 1,
                timestamp_ms: 1,
            })
            .delivery(),
            EventDelivery::Coalesce(CoalesceKey::Metrics)
        );
        assert_eq!(
            Event::Logs(LogBatch {
                entries: vec![],
                dropped: 0,
            })
            .delivery(),
            EventDelivery::Coalesce(CoalesceKey::Logs)
        );
    }

    #[test]
    fn unknown_event_is_rejected() {
        let result: Result<Event, _> = serde_json::from_str(r#"{"event":"future_event"}"#);
        assert!(result.is_err());
    }
}
