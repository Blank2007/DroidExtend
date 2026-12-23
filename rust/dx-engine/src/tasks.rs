//! Task table: bounded registry of long-running Engine tasks.
//!
//! Long operations (projection start/stop, update download, announcements
//! check, device install, ...) run on worker threads and are tracked as tasks
//! with a stable `task_id` (`t-<n>`). The table keeps the most recent
//! [`TASK_RETENTION`] records (terminal ones are evicted first), publishes
//! `Event::TaskUpdate` on every state change and supports cooperative
//! cancellation through an atomic flag that the work closure polls.
//!
//! Tasks may wait for user input and receive an answer through
//! [`TaskHandle::offer_answer`], which is how Engine asks reach the UI.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use dx_engine_protocol::dto::{CancelOutcome, TaskPhase, TaskProgress, TaskState};
use dx_engine_protocol::error::ProtocolError;
use dx_engine_protocol::{Event, TaskUpdateEvent};

use crate::events::EventHub;

/// Number of task records kept in the table.
pub const TASK_RETENTION: usize = 32;

struct AnswerSlot {
    answer: Mutex<Option<String>>,
    cv: Condvar,
}

struct TaskRecord {
    state: Mutex<TaskState>,
    cancel: AtomicBool,
    finished: Mutex<bool>,
    answer: AnswerSlot,
}

/// Handle to one spawned task. Cloning shares the task record.
#[derive(Clone)]
pub struct TaskHandle {
    inner: Arc<TaskRecord>,
    events: Arc<EventHub>,
    rev: Arc<AtomicU64>,
}

impl TaskHandle {
    /// Stable task id (`t-1`, `t-2`, ...).
    #[must_use]
    pub fn id(&self) -> String {
        self.state().task_id
    }

    /// Current task state snapshot.
    #[must_use]
    pub fn state(&self) -> TaskState {
        self.inner
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// True after a cooperative cancel was requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.inner.cancel.load(Ordering::SeqCst)
    }

    /// True when the task reached a terminal phase.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.inner
            .finished
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .to_owned()
    }

    /// Publishes a progress update (`TaskProgress` coalescing event).
    pub fn progress(&self, current: u64, total: Option<u64>, message: Option<&str>) {
        {
            let mut state = self.inner.state.lock().unwrap_or_else(|p| p.into_inner());
            if state.phase.is_terminal() {
                return;
            }
            if state.phase == TaskPhase::Queued {
                state.phase = TaskPhase::Running;
            }
            state.progress = Some(TaskProgress {
                current,
                total,
                message: message.map(str::to_string),
            });
            state.updated_at_ms = dx_core::clock::now_unix_ms();
        }
        self.publish();
    }

    /// Changes the phase (for example `WaitingForInput` while an ask prompt is
    /// open). Terminal phases are ignored here; use [`TaskHandle::complete`].
    pub fn set_phase(&self, phase: TaskPhase) {
        if phase.is_terminal() {
            return;
        }
        let changed = {
            let mut state = self.inner.state.lock().unwrap_or_else(|p| p.into_inner());
            if state.phase.is_terminal() || state.phase == phase {
                false
            } else {
                state.phase = phase;
                state.updated_at_ms = dx_core::clock::now_unix_ms();
                true
            }
        };
        if changed {
            self.publish();
        }
    }

    /// Finishes the task once; later calls are ignored. `Cancelled` and
    /// `Timeout` errors map to their own phases, everything else to `Failed`.
    pub fn complete(&self, result: Result<(), ProtocolError>) {
        {
            let mut finished = self
                .inner
                .finished
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            if *finished {
                return;
            }
            *finished = true;
        }
        let (phase, error) = match result {
            Ok(()) => (TaskPhase::Succeeded, None),
            Err(err) => {
                let phase = match err.code {
                    dx_engine_protocol::ErrorCode::Cancelled => TaskPhase::Cancelled,
                    dx_engine_protocol::ErrorCode::Timeout => TaskPhase::TimedOut,
                    _ => TaskPhase::Failed,
                };
                (phase, Some(err))
            }
        };
        {
            let mut state = self.inner.state.lock().unwrap_or_else(|p| p.into_inner());
            state.phase = phase;
            state.error = error;
            state.updated_at_ms = dx_core::clock::now_unix_ms();
        }
        self.publish();
        self.inner.answer.cv.notify_all();
    }

    /// Delivers an answer to the prompt this task is waiting on. Returns
    /// `false` when an answer was already delivered.
    pub fn offer_answer(&self, choice: String) -> bool {
        let mut slot = self
            .inner
            .answer
            .answer
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if slot.is_some() {
            return false;
        }
        *slot = Some(choice);
        drop(slot);
        self.inner.answer.cv.notify_all();
        true
    }

    /// Waits for an answer (or cancellation / task completion / timeout).
    #[must_use]
    pub fn wait_answer(&self, timeout: Duration) -> Option<String> {
        let deadline = Instant::now() + timeout;
        let mut slot = self
            .inner
            .answer
            .answer
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        loop {
            if let Some(value) = slot.take() {
                return Some(value);
            }
            if self.is_cancelled() || self.is_finished() {
                return None;
            }
            let now = Instant::now();
            if now >= deadline {
                return None;
            }
            let wait = (deadline - now).min(Duration::from_millis(200));
            slot = self
                .inner
                .answer
                .cv
                .wait_timeout(slot, wait)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        }
    }

    fn publish(&self) {
        self.rev.fetch_add(1, Ordering::SeqCst);
        let task = self.state();
        self.events
            .publish(Event::TaskUpdate(TaskUpdateEvent { task }));
    }
}

/// Bounded task table shared by the engine.
pub struct TaskTable {
    tasks: Mutex<VecDeque<Arc<TaskRecord>>>,
    events: Arc<EventHub>,
    rev: Arc<AtomicU64>,
    next: AtomicU64,
}

impl TaskTable {
    /// Creates an empty table that publishes to `events` and bumps `rev` on
    /// every change.
    #[must_use]
    pub fn new(events: Arc<EventHub>, rev: Arc<AtomicU64>) -> Arc<Self> {
        Arc::new(Self {
            tasks: Mutex::new(VecDeque::new()),
            events,
            rev,
            next: AtomicU64::new(0),
        })
    }

    /// Number of tasks that are not terminal yet.
    #[must_use]
    pub fn active_count(&self) -> u32 {
        let tasks = self.tasks.lock().unwrap_or_else(|p| p.into_inner());
        let mut count: u32 = 0;
        for record in tasks.iter() {
            let state = record.state.lock().unwrap_or_else(|p| p.into_inner());
            if !state.phase.is_terminal() {
                count = count.saturating_add(1);
            }
        }
        count
    }

    /// Looks up one task state by id.
    #[must_use]
    pub fn get(&self, task_id: &str) -> Option<TaskState> {
        self.record(task_id).map(|record| {
            record
                .state
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone()
        })
    }

    /// Looks up the handle of live tasks (used by `TaskAnswer` validation).
    #[must_use]
    pub fn handle(&self, task_id: &str) -> Option<TaskHandle> {
        self.record(task_id).map(|inner| TaskHandle {
            inner,
            events: Arc::clone(&self.events),
            rev: Arc::clone(&self.rev),
        })
    }

    fn record(&self, task_id: &str) -> Option<Arc<TaskRecord>> {
        let tasks = self.tasks.lock().unwrap_or_else(|p| p.into_inner());
        tasks.iter().find_map(|record| {
            let state = record.state.lock().unwrap_or_else(|p| p.into_inner());
            if state.task_id == task_id {
                Some(Arc::clone(record))
            } else {
                None
            }
        })
    }

    /// Requests cooperative cancellation of one task.
    #[must_use]
    pub fn cancel(&self, task_id: &str) -> CancelOutcome {
        let Some(record) = self.record(task_id) else {
            return CancelOutcome::NotFound;
        };
        {
            let state = record.state.lock().unwrap_or_else(|p| p.into_inner());
            if state.phase.is_terminal() {
                return CancelOutcome::AlreadyCompleted;
            }
        }
        record.cancel.store(true, Ordering::SeqCst);
        record.answer.cv.notify_all();
        CancelOutcome::Cancelled
    }

    /// Requests cancellation of every live task (engine shutdown).
    pub fn cancel_all(&self) {
        let tasks = self.tasks.lock().unwrap_or_else(|p| p.into_inner());
        for record in tasks.iter() {
            record.cancel.store(true, Ordering::SeqCst);
            record.answer.cv.notify_all();
        }
    }

    /// Spawns a task on a worker thread. `work` receives the task handle and
    /// runs the long operation; its result determines the terminal phase.
    pub fn spawn<F>(self: &Arc<Self>, kind: &str, work: F) -> TaskHandle
    where
        F: FnOnce(TaskHandle) -> Result<(), ProtocolError> + Send + 'static,
    {
        let number = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let task_id = format!("t-{number}");
        let now = dx_core::clock::now_unix_ms();
        let record = Arc::new(TaskRecord {
            state: Mutex::new(TaskState {
                task_id: task_id.clone(),
                kind: kind.to_string(),
                phase: TaskPhase::Queued,
                progress: None,
                error: None,
                started_at_ms: now,
                updated_at_ms: now,
            }),
            cancel: AtomicBool::new(false),
            finished: Mutex::new(false),
            answer: AnswerSlot {
                answer: Mutex::new(None),
                cv: Condvar::new(),
            },
        });
        {
            let mut tasks = self.tasks.lock().unwrap_or_else(|p| p.into_inner());
            tasks.push_back(Arc::clone(&record));
            while tasks.len() > TASK_RETENTION {
                let position = tasks.iter().position(|candidate| {
                    candidate
                        .state
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .phase
                        .is_terminal()
                });
                match position {
                    Some(index) => {
                        tasks.remove(index);
                    }
                    None => break,
                }
            }
        }
        let handle = TaskHandle {
            inner: Arc::clone(&record),
            events: Arc::clone(&self.events),
            rev: Arc::clone(&self.rev),
        };
        handle.publish();
        let thread_handle = handle.clone();
        let spawn_result = std::thread::Builder::new()
            .name(format!("dx-engine-{task_id}"))
            .spawn(move || {
                thread_handle.set_phase(TaskPhase::Running);
                let result = work(thread_handle.clone());
                thread_handle.complete(result);
            });
        if let Err(err) = spawn_result {
            handle.complete(Err(ProtocolError::internal(format!(
                "failed to spawn task thread: {err}"
            ))));
        }
        handle
    }

    /// Requests cancel on every live task and waits up to `timeout` for the
    /// count to reach zero. Returns `true` when all tasks finished.
    #[must_use]
    pub fn drain(&self, timeout: Duration) -> bool {
        self.cancel_all();
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if self.active_count() == 0 {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        self.active_count() == 0
    }
}
