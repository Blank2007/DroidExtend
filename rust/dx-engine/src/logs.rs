//! Engine log store: file log plus bounded in-memory ring for IPC.
//!
//! Every log line is written to the `DroidExtend.log` file through the
//! `dx-core` logger (same file and rotation as the UI) and recorded in a
//! bounded ring buffer. New lines are published as `Event::Logs` batches and
//! can be paged through `LogsGet`. The ring keeps the last
//! [`RING_CAPACITY`] entries so a UI that connects late can still read the
//! startup lines (for example whether the elevated window opened).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use dx_core::log::Logger;
use dx_engine_protocol::dto::{LogBatch, LogEntry, LogLevel, LogSource, LogsPage};
use dx_engine_protocol::Event;

use crate::events::EventHub;

/// Maximum number of log entries retained in memory.
pub const RING_CAPACITY: usize = 4000;

/// Maximum entries returned by one `LogsGet` request.
pub const PAGE_MAX: u32 = 500;

/// Thread-safe log store shared by the engine and its services.
pub struct LogStore {
    ring: Mutex<VecDeque<LogEntry>>,
    hub: Arc<EventHub>,
    logger: Mutex<Option<Logger>>,
    dropped: Mutex<u32>,
}

impl LogStore {
    /// Creates a store; `logger` receives the file lines (usually
    /// `<data_dir>/DroidExtend.log`). The hub receives live batches.
    #[must_use]
    pub fn new(hub: Arc<EventHub>, logger: Option<Logger>) -> Arc<Self> {
        Arc::new(Self {
            ring: Mutex::new(VecDeque::new()),
            hub,
            logger: Mutex::new(logger),
            dropped: Mutex::new(0),
        })
    }

    /// Records one entry, writes it to the file logger and publishes a batch.
    pub fn log(&self, level: LogLevel, source: LogSource, text: &str) {
        let timestamp_ms = dx_core::clock::now_unix_ms();
        let entry = LogEntry {
            timestamp_ms,
            level,
            source,
            text: text.to_string(),
        };
        {
            let mut ring = self.ring.lock().unwrap_or_else(|p| p.into_inner());
            if ring.len() >= RING_CAPACITY {
                ring.pop_front();
                let mut dropped = self.dropped.lock().unwrap_or_else(|p| p.into_inner());
                *dropped = dropped.saturating_add(1);
            }
            ring.push_back(entry.clone());
        }
        if let Some(logger) = self
            .logger
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
        {
            let line = format!("[engine] {text}");
            match level {
                LogLevel::Debug => logger.debug(&line),
                LogLevel::Info => logger.info(&line),
                LogLevel::Warn => logger.warn(&line),
                LogLevel::Error => logger.error(&line),
                LogLevel::Unknown => logger.info(&line),
            }
        }
        let dropped = {
            let mut count = self.dropped.lock().unwrap_or_else(|p| p.into_inner());
            let take = *count;
            *count = 0;
            take
        };
        self.hub.publish(Event::Logs(LogBatch {
            entries: vec![entry],
            dropped,
        }));
    }

    /// Info line from the Engine.
    pub fn info(&self, text: &str) {
        self.log(LogLevel::Info, LogSource::Engine, text);
    }

    /// Warning line from the Engine.
    pub fn warn(&self, text: &str) {
        self.log(LogLevel::Warn, LogSource::Engine, text);
    }

    /// Error line from the Engine.
    pub fn error(&self, text: &str) {
        self.log(LogLevel::Error, LogSource::Engine, text);
    }

    /// Debug line from the Engine.
    pub fn debug(&self, text: &str) {
        self.log(LogLevel::Debug, LogSource::Engine, text);
    }

    /// Pages older entries, newest last. `before_ms` restricts to entries
    /// strictly older than the given timestamp (pagination cursor).
    #[must_use]
    pub fn entries(&self, limit: Option<u32>, before_ms: Option<u64>) -> LogsPage {
        let limit = limit.unwrap_or(PAGE_MAX).clamp(1, PAGE_MAX) as usize;
        let ring = self.ring.lock().unwrap_or_else(|p| p.into_inner());
        let mut filtered: Vec<&LogEntry> = ring
            .iter()
            .filter(|entry| before_ms.map_or(true, |before| entry.timestamp_ms < before))
            .collect();
        let take = filtered.len().min(limit);
        let start = filtered.len() - take;
        let entries: Vec<LogEntry> = filtered.drain(start..).cloned().collect();
        let next_before_ms = if start > 0 {
            entries.first().map(|entry| entry.timestamp_ms)
        } else {
            None
        };
        LogsPage {
            entries,
            next_before_ms,
        }
    }

    /// Flushes and closes the file logger (shutdown).
    pub fn close(&self) {
        if let Some(logger) = self.logger.lock().unwrap_or_else(|p| p.into_inner()).take() {
            logger.flush();
            logger.close();
        }
    }

    /// Number of entries currently retained (tests and status).
    #[must_use]
    pub fn len(&self) -> usize {
        self.ring.lock().unwrap_or_else(|p| p.into_inner()).len()
    }

    /// True when nothing has been logged yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
