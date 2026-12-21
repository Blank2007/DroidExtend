//! Reverse tunnel management for DroidExtend's own ports.
//!
//! Legacy `prepare_device` cleared every reverse tunnel with
//! `adb reverse --remove-all` (which also removed tunnels owned by other
//! tools, issue M12) and then created the video and touch tunnels. The
//! replacement [`ensure_reverse`] only removes the exact own remote ports it
//! is about to map before re-adding them, never calls `--remove-all`, and
//! keeps going when one `adb reverse` invocation exits non-zero while
//! surfacing transport failures and cancellation.

use dx_core::{DxError, Result};

use crate::adb::Adb;
use crate::messages::{DeviceEvent, EventSink};
use crate::transport::CancelToken;
use crate::{HOST_PORT, INPUT_PORT};

/// One `tcp:<remote>` (phone) -> `tcp:<local>` (host) reverse mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReverseMapping {
    /// Phone-side listening port.
    pub remote: u16,
    /// Host-side port that receives the forwarded traffic.
    pub local: u16,
}

/// The two frozen reverse mappings: video (`27183`) then touch (`27184`).
pub const DEFAULT_REVERSE_MAPPINGS: [ReverseMapping; 2] = [
    ReverseMapping {
        remote: HOST_PORT,
        local: HOST_PORT,
    },
    ReverseMapping {
        remote: INPUT_PORT,
        local: INPUT_PORT,
    },
];

/// Reverse mappings for one session: the video port always, and the touch
/// input port only while touch input is enabled.
///
/// The video mapping `host_port -> host_port` is always present. When `touch`
/// is `true` the touch mapping `touch_port -> touch_port` is appended, unless
/// `touch_port == host_port` (the single video mapping already covers it).
///
/// Keeping the touch tunnel closed while touch input is off avoids the phone's
/// InputClient connecting through a stale `adb reverse tcp:<touch_port>` to a
/// host port nobody listens on; each such connect/write stalls the USB
/// transport for about two seconds.
#[must_use]
pub fn session_reverse_mappings(
    host_port: u16,
    touch_port: u16,
    touch: bool,
) -> Vec<ReverseMapping> {
    let mut mappings = vec![ReverseMapping {
        remote: host_port,
        local: host_port,
    }];
    if touch && touch_port != host_port {
        mappings.push(ReverseMapping {
            remote: touch_port,
            local: touch_port,
        });
    }
    mappings
}

/// Outcome of one mapping attempt in [`ensure_reverse`].
#[derive(Debug, Clone)]
pub struct ReverseAttempt {
    /// The mapping that was attempted.
    pub mapping: ReverseMapping,
    /// Exit code of the preceding `reverse --remove` (ignored, kept for evidence).
    pub remove_code: Option<i32>,
    /// Exit code of the `reverse` add invocation; `None` when there was none.
    pub add_code: Option<i32>,
    /// Raw output of the `reverse` add invocation.
    pub output: String,
}

/// Result of [`ensure_reverse`]: one attempt per requested mapping.
#[derive(Debug, Clone, Default)]
pub struct ReverseReport {
    /// Attempts in mapping order.
    pub attempts: Vec<ReverseAttempt>,
}

impl ReverseReport {
    /// True when every attempted add exited with code `0` (empty report: true).
    #[must_use]
    pub fn all_ok(&self) -> bool {
        self.attempts
            .iter()
            .all(|attempt| attempt.add_code == Some(0))
    }
}

/// Ensure each mapping exists by removing only that own remote port first and
/// then adding the mapping again.
///
/// For every mapping in order: pre-check cancellation, run
/// `adb reverse --remove tcp:<remote>` (15 s, exit code and output ignored),
/// check cancellation again, then run `adb reverse tcp:<remote> tcp:<local>`
/// (20 s). Always emit [`DeviceEvent::ReverseAttempt`] for the add invocation;
/// when its exit code is not `0`, also emit [`DeviceEvent::ReverseFailed`] and
/// continue with the next mapping. A transport failure is never masked: it
/// emits [`DeviceEvent::ReverseTransportError`], except cancellation, and is
/// returned as `Err`. `--remove-all` is never invoked.
///
/// The touch channel flag on events is true for a mapping whose remote port is
/// [`INPUT_PORT`], and for a second mapping whose remote port is not
/// [`HOST_PORT`] (covering custom `--host-port` / `--touch-port` values while
/// preserving the legacy host-then-touch order).
pub fn ensure_reverse(
    adb: &Adb,
    serial: &str,
    mappings: &[ReverseMapping],
    sink: &dyn EventSink,
    cancel: &CancelToken,
) -> Result<ReverseReport> {
    validate_serial(serial)?;
    if cancel.is_cancelled() {
        return Err(DxError::cancelled());
    }
    let mut report = ReverseReport::default();
    for (index, mapping) in mappings.iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(DxError::cancelled());
        }
        let touch = mapping.remote == INPUT_PORT || (index == 1 && mapping.remote != HOST_PORT);
        let remove = match adb.reverse_remove(serial, mapping.remote, cancel) {
            Ok(output) => output,
            Err(err) => return Err(transport_failure(err, cancel, sink)),
        };
        if cancel.is_cancelled() {
            return Err(DxError::cancelled());
        }
        let add = match adb.reverse(serial, mapping.remote, mapping.local, cancel) {
            Ok(output) => output,
            Err(err) => return Err(transport_failure(err, cancel, sink)),
        };
        let add_code = add.code;
        let output = add.text;
        sink.event(&DeviceEvent::ReverseAttempt {
            remote: mapping.remote,
            local: mapping.local,
            rc: add_code,
            touch,
        });
        if add_code != Some(0) {
            sink.event(&DeviceEvent::ReverseFailed {
                remote: mapping.remote,
                output: output.clone(),
                touch,
            });
        }
        report.attempts.push(ReverseAttempt {
            mapping: mapping.clone(),
            remove_code: remove.code,
            add_code,
            output,
        });
    }
    Ok(report)
}

/// Remove DroidExtend's own reverse mappings (`27183` then `27184`).
///
/// Only `adb reverse --remove tcp:<port>` is used, one port at a time; exit
/// codes are ignored, transport failures are returned (and reported as
/// [`DeviceEvent::ReverseTransportError`] unless cancelled), and
/// `--remove-all` / `kill-server` are never invoked. Success emits no events.
pub fn remove_own_reverse(
    adb: &Adb,
    serial: &str,
    sink: &dyn EventSink,
    cancel: &CancelToken,
) -> Result<()> {
    validate_serial(serial)?;
    for mapping in DEFAULT_REVERSE_MAPPINGS {
        if cancel.is_cancelled() {
            return Err(DxError::cancelled());
        }
        if let Err(err) = adb.reverse_remove(serial, mapping.remote, cancel) {
            return Err(transport_failure(err, cancel, sink));
        }
    }
    Ok(())
}

fn validate_serial(serial: &str) -> Result<()> {
    if serial.trim().is_empty() {
        return Err(DxError::invalid("serial must not be empty"));
    }
    Ok(())
}

/// Keep transport failures visible: cancellation stays [`DxError::Cancelled`]
/// without an event, every other error is reported and returned unchanged.
fn transport_failure(err: DxError, cancel: &CancelToken, sink: &dyn EventSink) -> DxError {
    if matches!(err, DxError::Cancelled) || cancel.is_cancelled() {
        return DxError::cancelled();
    }
    sink.event(&DeviceEvent::ReverseTransportError {
        message: err.to_string(),
    });
    err
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adb::AdbConfig;
    use crate::messages::CollectingSink;
    use crate::transport::{FakeReply, FakeTransport};
    use dx_core::i18n::Language;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;

    fn fake_adb(replies: Vec<FakeReply>) -> (Adb, FakeTransport) {
        let fake = FakeTransport::new(replies);
        let adb = Adb::with_transport(
            Arc::new(fake.clone()),
            PathBuf::from("tools").join("adb.exe"),
            AdbConfig::from_root("dx-test-root"),
        );
        (adb, fake)
    }

    fn output(code: Option<i32>, text: &str) -> FakeReply {
        FakeReply::Output {
            code,
            text: text.to_string(),
        }
    }

    fn expected_default_args() -> Vec<Vec<String>> {
        vec![
            vec!["-s", "SER", "reverse", "--remove", "tcp:27183"],
            vec!["-s", "SER", "reverse", "tcp:27183", "tcp:27183"],
            vec!["-s", "SER", "reverse", "--remove", "tcp:27184"],
            vec!["-s", "SER", "reverse", "tcp:27184", "tcp:27184"],
        ]
        .into_iter()
        .map(|args| args.into_iter().map(str::to_string).collect())
        .collect()
    }

    fn assert_no_forbidden_commands(fake: &FakeTransport) {
        for args in fake.call_args() {
            assert!(
                !args.iter().any(|arg| arg == "--remove-all"),
                "remove-all must never be used: {args:?}"
            );
            assert!(
                !args.iter().any(|arg| arg == "kill-server"),
                "kill-server must never be used: {args:?}"
            );
        }
    }

    fn rendered(event: &DeviceEvent) -> String {
        event
            .render(Language::Auto)
            .text(Language::Auto)
            .to_string()
    }

    #[test]
    fn default_mappings_are_frozen_host_then_touch() {
        assert_eq!(
            DEFAULT_REVERSE_MAPPINGS,
            [
                ReverseMapping {
                    remote: HOST_PORT,
                    local: HOST_PORT
                },
                ReverseMapping {
                    remote: INPUT_PORT,
                    local: INPUT_PORT
                }
            ]
        );
        assert_eq!(HOST_PORT, 27183);
        assert_eq!(INPUT_PORT, 27184);
    }

    #[test]
    fn default_mappings_remove_only_own_ports_then_add() {
        let (adb, fake) = fake_adb(vec![
            output(Some(0), ""),
            output(Some(0), ""),
            output(Some(0), ""),
            output(Some(0), ""),
        ]);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let report = ensure_reverse(&adb, "SER", &DEFAULT_REVERSE_MAPPINGS, &sink, &cancel)
            .expect("ensure_reverse");
        assert_eq!(fake.call_args(), expected_default_args());
        let calls = fake.calls();
        assert_eq!(calls.len(), 4);
        assert_eq!(calls[0].timeout, Duration::from_secs(15));
        assert_eq!(calls[1].timeout, Duration::from_secs(20));
        assert_eq!(calls[2].timeout, Duration::from_secs(15));
        assert_eq!(calls[3].timeout, Duration::from_secs(20));
        assert_eq!(fake.remaining(), 0);
        assert_no_forbidden_commands(&fake);
        assert!(report.all_ok());
        assert_eq!(report.attempts.len(), 2);
        assert_eq!(report.attempts[0].remove_code, Some(0));
        assert_eq!(report.attempts[0].add_code, Some(0));
        assert_eq!(report.attempts[1].mapping.remote, 27184);
        assert_eq!(
            sink.events(),
            vec![
                DeviceEvent::ReverseAttempt {
                    remote: 27183,
                    local: 27183,
                    rc: Some(0),
                    touch: false,
                },
                DeviceEvent::ReverseAttempt {
                    remote: 27184,
                    local: 27184,
                    rc: Some(0),
                    touch: true,
                },
            ]
        );
    }

    #[test]
    fn host_failure_is_reported_but_does_not_stop_touch_mapping() {
        let (adb, fake) = fake_adb(vec![
            output(Some(0), ""),
            output(Some(1), "error: cannot bind listener\r\n"),
            output(Some(0), ""),
            output(Some(0), ""),
        ]);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let report = ensure_reverse(&adb, "SER", &DEFAULT_REVERSE_MAPPINGS, &sink, &cancel)
            .expect("non-zero add is not a transport error");
        assert_eq!(fake.call_args(), expected_default_args());
        assert!(!report.all_ok());
        assert_eq!(report.attempts[0].add_code, Some(1));
        assert_eq!(report.attempts[0].output, "error: cannot bind listener\r\n");
        assert_eq!(report.attempts[1].add_code, Some(0));
        let events = sink.events();
        assert_eq!(events.len(), 3);
        assert_eq!(
            rendered(&events[0]),
            "adb reverse tcp:27183 -> tcp:27183  (rc=1)"
        );
        assert_eq!(
            rendered(&events[1]),
            "  reverse 失败: error: cannot bind listener"
        );
        assert_eq!(
            rendered(&events[2]),
            "adb reverse tcp:27184 -> tcp:27184  (rc=0)"
        );
        assert_eq!(
            events[1],
            DeviceEvent::ReverseFailed {
                remote: 27183,
                output: "error: cannot bind listener\r\n".to_string(),
                touch: false,
            }
        );
    }

    #[test]
    fn touch_failure_uses_touch_prefix_and_reports_all_ok_false() {
        let (adb, fake) = fake_adb(vec![
            output(Some(0), ""),
            output(Some(0), ""),
            output(Some(0), ""),
            output(Some(1), "error: touch failed\n"),
        ]);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let report = ensure_reverse(&adb, "SER", &DEFAULT_REVERSE_MAPPINGS, &sink, &cancel)
            .expect("ensure_reverse");
        assert!(!report.all_ok());
        assert_eq!(report.attempts.len(), 2);
        let events = sink.events();
        assert_eq!(events.len(), 3);
        assert_eq!(
            rendered(&events[2]),
            "  触摸通道 reverse 失败: error: touch failed"
        );
        assert_eq!(
            events[2],
            DeviceEvent::ReverseFailed {
                remote: 27184,
                output: "error: touch failed\n".to_string(),
                touch: true,
            }
        );
        assert_eq!(fake.remaining(), 0);
    }

    #[test]
    fn nonzero_remove_code_is_ignored_and_kept_in_report() {
        let (adb, fake) = fake_adb(vec![
            output(Some(1), "error: no such reverse"),
            output(Some(0), ""),
            output(Some(1), "error: no such reverse"),
            output(Some(0), ""),
        ]);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let report = ensure_reverse(&adb, "SER", &DEFAULT_REVERSE_MAPPINGS, &sink, &cancel)
            .expect("remove rc is ignored");
        assert_eq!(fake.call_args(), expected_default_args());
        assert_eq!(report.attempts[0].remove_code, Some(1));
        assert_eq!(report.attempts[1].remove_code, Some(1));
        assert!(report.all_ok());
        assert_eq!(sink.events().len(), 2);
    }

    #[test]
    fn transport_error_on_remove_is_emitted_and_stops_the_loop() {
        let (adb, fake) = fake_adb(vec![FakeReply::Adb("boom".to_string())]);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let err = ensure_reverse(&adb, "SER", &DEFAULT_REVERSE_MAPPINGS, &sink, &cancel)
            .expect_err("transport error must propagate");
        assert_eq!(err.to_string(), "adb failed: boom");
        assert_eq!(fake.call_args().len(), 1);
        assert_eq!(
            sink.events(),
            vec![DeviceEvent::ReverseTransportError {
                message: "adb failed: boom".to_string(),
            }]
        );
    }

    #[test]
    fn transport_error_on_add_is_emitted_and_never_masked() {
        let (adb, fake) = fake_adb(vec![
            output(Some(0), ""),
            FakeReply::Io("spawn failed".to_string()),
        ]);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let err = ensure_reverse(&adb, "SER", &DEFAULT_REVERSE_MAPPINGS, &sink, &cancel)
            .expect_err("I/O error must propagate");
        assert!(
            err.to_string().contains("spawn failed"),
            "unexpected error text: {err}"
        );
        assert_eq!(fake.call_args().len(), 2);
        let events = sink.events();
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0],
            DeviceEvent::ReverseTransportError {
                message: err.to_string(),
            }
        );
        assert_eq!(
            rendered(&events[0]),
            format!("adb 转发失败：{err}"),
            "transport failures keep the legacy Chinese wording"
        );
    }

    #[test]
    fn timeout_on_add_counts_as_transport_error() {
        let (adb, fake) = fake_adb(vec![output(Some(0), ""), FakeReply::Timeout]);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let err = ensure_reverse(&adb, "SER", &DEFAULT_REVERSE_MAPPINGS, &sink, &cancel)
            .expect_err("timeout must propagate");
        assert!(err.to_string().contains("timed out"), "{err}");
        assert_eq!(fake.remaining(), 0);
        assert_eq!(sink.events().len(), 1);
    }

    #[test]
    fn empty_serial_is_invalid_input_before_any_call() {
        let (adb, fake) = fake_adb(Vec::new());
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let err = ensure_reverse(&adb, "  ", &DEFAULT_REVERSE_MAPPINGS, &sink, &cancel)
            .expect_err("empty serial must fail");
        assert!(matches!(err, DxError::InvalidInput(_)), "{err:?}");
        assert!(fake.calls().is_empty());
        assert!(sink.events().is_empty());
    }

    #[test]
    fn cancelled_token_stops_before_any_call() {
        let (adb, fake) = fake_adb(Vec::new());
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        cancel.cancel();
        let err = ensure_reverse(&adb, "SER", &DEFAULT_REVERSE_MAPPINGS, &sink, &cancel)
            .expect_err("cancelled token must fail");
        assert!(matches!(err, DxError::Cancelled));
        assert!(fake.calls().is_empty());
        assert!(sink.events().is_empty());
    }

    #[test]
    fn cancellation_from_transport_is_not_reported_as_transport_error() {
        let (adb, fake) = fake_adb(vec![output(Some(0), ""), FakeReply::Cancelled]);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let err = ensure_reverse(&adb, "SER", &DEFAULT_REVERSE_MAPPINGS, &sink, &cancel)
            .expect_err("cancellation must propagate");
        assert!(matches!(err, DxError::Cancelled));
        assert_eq!(fake.call_args().len(), 2);
        assert!(sink.events().is_empty());
    }

    #[test]
    fn cancellation_on_second_mapping_keeps_first_attempt_event_only() {
        let (adb, fake) = fake_adb(vec![
            output(Some(0), ""),
            output(Some(0), ""),
            output(Some(0), ""),
            FakeReply::Cancelled,
        ]);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let err = ensure_reverse(&adb, "SER", &DEFAULT_REVERSE_MAPPINGS, &sink, &cancel)
            .expect_err("cancellation must propagate");
        assert!(matches!(err, DxError::Cancelled));
        assert_eq!(fake.call_args().len(), 4);
        let events = sink.events();
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0],
            DeviceEvent::ReverseAttempt {
                remote: 27183,
                local: 27183,
                rc: Some(0),
                touch: false,
            }
        );
    }

    #[test]
    fn custom_mappings_keep_order_and_mark_second_as_touch() {
        let mappings = [
            ReverseMapping {
                remote: 28000,
                local: 28001,
            },
            ReverseMapping {
                remote: 28002,
                local: 28003,
            },
        ];
        let (adb, fake) = fake_adb(vec![
            output(Some(0), ""),
            output(Some(0), ""),
            output(Some(0), ""),
            output(Some(0), ""),
        ]);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let report =
            ensure_reverse(&adb, "SER", &mappings, &sink, &cancel).expect("custom mappings");
        let expected: Vec<Vec<String>> = vec![
            vec!["-s", "SER", "reverse", "--remove", "tcp:28000"],
            vec!["-s", "SER", "reverse", "tcp:28000", "tcp:28001"],
            vec!["-s", "SER", "reverse", "--remove", "tcp:28002"],
            vec!["-s", "SER", "reverse", "tcp:28002", "tcp:28003"],
        ]
        .into_iter()
        .map(|args| args.into_iter().map(str::to_string).collect())
        .collect();
        assert_eq!(fake.call_args(), expected);
        assert_eq!(report.attempts[0].mapping.local, 28001);
        assert_eq!(report.attempts[1].mapping.local, 28003);
        assert_eq!(
            sink.events(),
            vec![
                DeviceEvent::ReverseAttempt {
                    remote: 28000,
                    local: 28001,
                    rc: Some(0),
                    touch: false,
                },
                DeviceEvent::ReverseAttempt {
                    remote: 28002,
                    local: 28003,
                    rc: Some(0),
                    touch: true,
                },
            ]
        );
    }

    #[test]
    fn mapping_to_touch_input_port_is_touch_wherever_it_appears() {
        let mappings = [ReverseMapping {
            remote: INPUT_PORT,
            local: INPUT_PORT,
        }];
        let (adb, fake) = fake_adb(vec![output(Some(0), ""), output(Some(1), "nope")]);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let report =
            ensure_reverse(&adb, "SER", &mappings, &sink, &cancel).expect("single touch mapping");
        assert!(!report.all_ok());
        assert_eq!(
            sink.events()[1],
            DeviceEvent::ReverseFailed {
                remote: INPUT_PORT,
                output: "nope".to_string(),
                touch: true,
            }
        );
        assert_eq!(fake.remaining(), 0);
    }

    #[test]
    fn empty_mappings_produce_an_ok_empty_report() {
        let (adb, fake) = fake_adb(Vec::new());
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let report = ensure_reverse(&adb, "SER", &[], &sink, &cancel).expect("empty mappings");
        assert!(report.attempts.is_empty());
        assert!(report.all_ok());
        assert!(fake.calls().is_empty());
        assert!(sink.events().is_empty());
    }

    #[test]
    fn all_ok_requires_every_add_code_to_be_zero() {
        let mut report = ReverseReport::default();
        assert!(report.all_ok());
        report.attempts.push(ReverseAttempt {
            mapping: DEFAULT_REVERSE_MAPPINGS[0].clone(),
            remove_code: Some(0),
            add_code: Some(0),
            output: String::new(),
        });
        assert!(report.all_ok());
        report.attempts.push(ReverseAttempt {
            mapping: DEFAULT_REVERSE_MAPPINGS[1].clone(),
            remove_code: Some(0),
            add_code: None,
            output: String::new(),
        });
        assert!(!report.all_ok());
    }

    #[test]
    fn remove_own_reverse_only_removes_own_ports() {
        let (adb, fake) = fake_adb(vec![
            output(Some(0), ""),
            output(Some(1), "error: no such reverse"),
        ]);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        remove_own_reverse(&adb, "SER", &sink, &cancel).expect("remove own reverse");
        assert_eq!(
            fake.call_args(),
            vec![
                vec!["-s", "SER", "reverse", "--remove", "tcp:27183"],
                vec!["-s", "SER", "reverse", "--remove", "tcp:27184"],
            ]
            .into_iter()
            .map(|args| args.into_iter().map(str::to_string).collect())
            .collect::<Vec<Vec<String>>>()
        );
        let calls = fake.calls();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].timeout, Duration::from_secs(15));
        assert_eq!(calls[1].timeout, Duration::from_secs(15));
        assert_no_forbidden_commands(&fake);
        assert!(sink.events().is_empty());
    }

    #[test]
    fn remove_own_reverse_transport_error_emits_event_and_propagates() {
        let (adb, fake) = fake_adb(vec![
            output(Some(0), ""),
            FakeReply::Adb("gone".to_string()),
        ]);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let err = remove_own_reverse(&adb, "SER", &sink, &cancel)
            .expect_err("transport error must propagate");
        assert_eq!(err.to_string(), "adb failed: gone");
        assert_eq!(fake.call_args().len(), 2);
        assert_eq!(
            sink.events(),
            vec![DeviceEvent::ReverseTransportError {
                message: "adb failed: gone".to_string(),
            }]
        );
    }

    #[test]
    fn remove_own_reverse_cancellation_propagates_without_event() {
        let (adb, fake) = fake_adb(vec![FakeReply::Cancelled]);
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let err = remove_own_reverse(&adb, "SER", &sink, &cancel)
            .expect_err("cancellation must propagate");
        assert!(matches!(err, DxError::Cancelled));
        assert_eq!(fake.call_args().len(), 1);
        assert!(sink.events().is_empty());
    }

    #[test]
    fn remove_own_reverse_rejects_empty_serial() {
        let (adb, fake) = fake_adb(Vec::new());
        let sink = CollectingSink::new();
        let cancel = CancelToken::new();
        let err = remove_own_reverse(&adb, "", &sink, &cancel).expect_err("empty serial must fail");
        assert!(matches!(err, DxError::InvalidInput(_)), "{err:?}");
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn session_mappings_follow_touch_flag() {
        assert_eq!(
            session_reverse_mappings(HOST_PORT, INPUT_PORT, true),
            DEFAULT_REVERSE_MAPPINGS.to_vec()
        );
        assert_eq!(
            session_reverse_mappings(HOST_PORT, INPUT_PORT, false),
            vec![ReverseMapping {
                remote: HOST_PORT,
                local: HOST_PORT,
            }]
        );
        assert_eq!(
            session_reverse_mappings(28001, 28002, true),
            vec![
                ReverseMapping {
                    remote: 28001,
                    local: 28001,
                },
                ReverseMapping {
                    remote: 28002,
                    local: 28002,
                },
            ]
        );
        assert_eq!(
            session_reverse_mappings(28001, 28002, false),
            vec![ReverseMapping {
                remote: 28001,
                local: 28001,
            }]
        );
    }

    #[test]
    fn session_mappings_do_not_duplicate_equal_ports() {
        let only_host = vec![ReverseMapping {
            remote: HOST_PORT,
            local: HOST_PORT,
        }];
        assert_eq!(
            session_reverse_mappings(HOST_PORT, HOST_PORT, true),
            only_host
        );
        assert_eq!(
            session_reverse_mappings(HOST_PORT, HOST_PORT, false),
            only_host
        );
    }
}
