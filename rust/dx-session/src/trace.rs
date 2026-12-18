//! JSONL trace writer shared by `dx-media`, `dx-session` and the CLI.
//!
//! Every event is one JSON object per line. The writer is a single-writer
//! wrapper around a `File` (a mutex serialises capture, server observer and
//! supervisor threads); ordering between threads is therefore by lock
//! acquisition, and timestamps let consumers order events across kinds.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use dx_core::{DxError, Result};

use crate::server::SendRecord;

/// Thread-safe JSONL writer used for capture/session trace files.
#[derive(Debug)]
pub struct TraceWriter {
    path: PathBuf,
    file: Mutex<File>,
    lines: AtomicU64,
    last_error: Mutex<Option<String>>,
}

impl TraceWriter {
    /// Create (or truncate) a trace file at `path`, creating parent directories.
    pub fn create(path: &Path) -> Result<Arc<Self>> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|err| DxError::io("create trace directory", err))?;
            }
        }
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(path)
            .map_err(|err| DxError::io("open trace file", err))?;
        Ok(Arc::new(Self {
            path: path.to_path_buf(),
            file: Mutex::new(file),
            lines: AtomicU64::new(0),
            last_error: Mutex::new(None),
        }))
    }

    /// Trace file path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Append one already-serialised JSON line (a trailing newline is added).
    /// Write failures are recorded in `last_error` and never panic.
    pub fn write_line(&self, line: &str) {
        let mut file = self
            .file
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let result = file
            .write_all(line.as_bytes())
            .and_then(|()| file.write_all(b"\n"))
            .and_then(|()| file.flush());
        match result {
            Ok(()) => {
                self.lines.fetch_add(1, Ordering::Relaxed);
            }
            Err(err) => {
                let mut slot = self
                    .last_error
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                *slot = Some(format!("写入 trace 失败: {err}"));
            }
        }
    }

    /// Number of complete lines written so far.
    #[must_use]
    pub fn lines_written(&self) -> u64 {
        self.lines.load(Ordering::Relaxed)
    }

    /// Last write error, if any.
    #[must_use]
    pub fn last_error(&self) -> Option<String> {
        self.last_error
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }
}

/// Return `input` as a JSON string literal (including the surrounding quotes).
#[must_use]
pub fn json_string(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    out.push('"');
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Render a `send` trace event for one socket write attempt.
#[must_use]
pub fn send_line(record: &SendRecord) -> String {
    let mut line = format!(
        "{{\"v\":1,\"kind\":\"send\",\"seq\":{},\"t_stamp_us\":{},\"payload_bytes\":{},\"wire_bytes\":{},\"t_send_us\":{},\"send_us\":{},\"ok\":{}",
        record.seq,
        record.stamp_us,
        record.payload_bytes,
        record.wire_bytes,
        record.t_send_us,
        record.send_us,
        record.ok
    );
    if let Some(error) = &record.error {
        line.push_str(",\"error\":");
        line.push_str(&json_string(error));
    }
    line.push('}');
    line
}

/// Render a `session_start` trace event (written once after capture first starts).
#[must_use]
pub fn session_start_line(
    t_us: u64,
    backend: &str,
    width: u32,
    height: u32,
    fps: u32,
    note: Option<&str>,
) -> String {
    let mut line = format!(
        "{{\"v\":1,\"kind\":\"session_start\",\"t_us\":{},\"backend\":{},\"width\":{},\"height\":{},\"fps\":{}",
        t_us,
        json_string(backend),
        width,
        height,
        fps
    );
    if let Some(note) = note {
        if !note.is_empty() {
            line.push_str(",\"note\":");
            line.push_str(&json_string(note));
        }
    }
    line.push('}');
    line
}

/// Render a `summary` trace event. `fields` is a list of pre-rendered
/// `"key":value` JSON fragments (no leading comma).
#[must_use]
pub fn summary_line(ok: bool, fields: &[(&str, String)]) -> String {
    let mut line = format!("{{\"v\":1,\"kind\":\"summary\",\"ok\":{ok}");
    for (key, value) in fields {
        line.push(',');
        line.push_str(&json_string(key));
        line.push(':');
        line.push_str(value);
    }
    line.push('}');
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    static NEXT_ID: AtomicU64 = AtomicU64::new(1);

    fn temp_trace_path(name: &str) -> PathBuf {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let base =
            std::env::temp_dir().join(format!("dx-session-trace-{}-{id}", std::process::id()));
        let _ = std::fs::create_dir_all(&base);
        base.join(name)
    }

    #[test]
    fn json_string_escapes_control_and_quotes() {
        assert_eq!(json_string("plain"), "\"plain\"");
        assert_eq!(
            json_string("a\"b\\c\n\t\u{1}"),
            "\"a\\\"b\\\\c\\n\\t\\u0001\""
        );
    }

    #[test]
    fn trace_writer_appends_lines_and_reports_errors() {
        let path = temp_trace_path("trace.jsonl");
        let writer = TraceWriter::create(&path).expect("create trace");
        writer.write_line("{\"a\":1}");
        writer.write_line("{\"b\":2}");
        assert_eq!(writer.lines_written(), 2);
        assert!(writer.last_error().is_none());
        let text = std::fs::read_to_string(&path).expect("read trace");
        assert_eq!(text, "{\"a\":1}\n{\"b\":2}\n");
        let _ = std::fs::remove_dir_all(path.parent().expect("parent"));
    }

    #[test]
    fn send_line_contains_contract_fields() {
        let record = SendRecord {
            seq: 7,
            stamp_us: 1000,
            payload_bytes: 200,
            wire_bytes: 212,
            t_send_us: 1500,
            send_us: 40,
            ok: true,
            error: None,
        };
        let line = send_line(&record);
        assert!(line.starts_with("{\"v\":1,\"kind\":\"send\",\"seq\":7,"));
        assert!(line.contains("\"payload_bytes\":200"));
        assert!(line.contains("\"wire_bytes\":212"));
        assert!(line.contains("\"t_send_us\":1500"));
        assert!(line.contains("\"ok\":true"));
        assert!(!line.contains("error"));
        let failed = SendRecord {
            seq: 8,
            ok: false,
            wire_bytes: 0,
            error: Some("io: broken \"pipe\"".to_string()),
            ..record
        };
        let line = send_line(&failed);
        assert!(line.contains("\"ok\":false"));
        assert!(line.contains("\"error\":\"io: broken \\\"pipe\\\"\""));
    }

    #[test]
    fn session_start_and_summary_lines_are_valid_json_shapes() {
        let line = session_start_line(1234, "native", 2560, 1600, 120, Some("note \"x\""));
        assert!(line.starts_with("{\"v\":1,\"kind\":\"session_start\",\"t_us\":1234"));
        assert!(line.contains("\"note\":\"note \\\"x\\\"\""));
        let line = session_start_line(1234, "native", 2560, 1600, 120, None);
        assert!(!line.contains("note"));
        let line = summary_line(
            true,
            &[
                ("backend", json_string("native")),
                ("sent", "12".to_string()),
            ],
        );
        assert_eq!(
            line,
            "{\"v\":1,\"kind\":\"summary\",\"ok\":true,\"backend\":\"native\",\"sent\":12}"
        );
    }
}
