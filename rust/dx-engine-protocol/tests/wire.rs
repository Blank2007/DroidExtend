//! Wire-level integration tests for the UI <-> Engine protocol.
//!
//! These tests exercise the contract a real named-pipe transport relies on:
//! every request, response and event round-trips through the envelope,
//! unknown fields are ignored, unknown enum values degrade to `Unknown`,
//! version negotiation follows the documented matrix and incompatible peers
//! receive a structured `version_incompatible` error with upgrade guidance.

use dx_engine_protocol::{
    AnnouncementsReadRequest, AnnouncementsState, AskOption, AskPrompt, AskState, CancelAck,
    CancelOutcome, CancelRequest, CancelTarget, Capabilities, ClientInfo, ClientProtocolVersion,
    DeviceDiagnoseRequest, DeviceInstallApkRequest, DeviceList, DeviceState, DeviceSummary,
    DiagnosticEntry, DiagnosticLinkspeedRequest, DiagnosticReport, DiagnosticStatus,
    DisplayAttachRequest, DisplayDetachRequest, DisplayMode, DisplayState, EngineInfo,
    EngineLifecycle, EngineStateEvent, EngineStatus, Envelope, ErrorCode, Event, EventDelivery,
    Feature, HelloAck, HelloRequest, LogBatch, LogEntry, LogLevel, LogSource, LogsGetRequest,
    LogsPage, Message, MessageKind, MetricsEvent, ProtocolError, ProtocolVersion, Request,
    Response, ResponseData, SessionPhase, SessionStartRequest, SessionState, SessionStats,
    SettingsSnapshot, SettingsUpdateRequest, ShutdownReason, ShutdownRequest, SupportWindow,
    TaskAccepted, TaskAnswerRequest, TaskPhase, TaskProgress, TaskState, TaskUpdateEvent,
    UpdateInstallRequest, UpdatePhase, UpdateProgress, UpdateState, UpgradeGuidance,
    VersionCompatibility,
};

fn engine_info() -> EngineInfo {
    EngineInfo {
        version: "3.3.2".to_string(),
        pid: 4242,
        started_at_ms: 1_700_000_000_000,
    }
}

fn engine_status() -> EngineStatus {
    EngineStatus {
        lifecycle: EngineLifecycle::Ready,
        info: engine_info(),
        snapshot_rev: 7,
        capabilities: Capabilities::all(),
        active_tasks: 1,
        session_running: true,
    }
}

fn display_state() -> DisplayState {
    DisplayState {
        attached: true,
        display_id: Some("display-1".to_string()),
        mode: Some(DisplayMode {
            width: 1920,
            height: 1080,
            refresh_hz: 60,
            label: "1920x1080".to_string(),
        }),
        vdd_installed: Some(true),
        available_modes: vec![DisplayMode {
            width: 1280,
            height: 720,
            refresh_hz: 60,
            label: "1280x720".to_string(),
        }],
        updated_at_ms: 10,
    }
}

fn session_state() -> SessionState {
    SessionState {
        phase: SessionPhase::Streaming,
        running: true,
        device_serial: Some("SERIAL".to_string()),
        mode: Some(DisplayMode {
            width: 1920,
            height: 1080,
            refresh_hz: 60,
            label: "1920x1080".to_string(),
        }),
        encoder: Some("h264_nvenc".to_string()),
        stats: SessionStats {
            fps: 59.9,
            target_fps: 60,
            latency_ms: Some(11.5),
            bitrate_kbps: 18_000,
            frames_sent: 1000,
            dropped_frames: 2,
            last_frame_at_ms: Some(12345),
        },
        error: None,
        updated_at_ms: 11,
    }
}

fn update_state() -> UpdateState {
    UpdateState {
        phase: UpdatePhase::Available,
        current_version: "3.3.2".to_string(),
        latest_version: Some("3.3.2-pre".to_string()),
        notes: Some("## Notes".to_string()),
        release_url: Some("https://github.com/Blank2007/DroidExtend/releases".to_string()),
        progress: Some(UpdateProgress {
            downloaded: 10,
            total: Some(100),
        }),
        error: None,
        checked_at_ms: Some(12),
    }
}

fn announcements_state() -> AnnouncementsState {
    AnnouncementsState {
        enabled: true,
        items: vec![dx_engine_protocol::AnnouncementItem {
            id: "release-3.3.2".to_string(),
            level: dx_engine_protocol::AnnouncementLevel::Info,
            title: "标题".to_string(),
            title_en: Some("Title".to_string()),
            body: "正文".to_string(),
            body_en: Some("Body".to_string()),
            link: None,
            link_text: None,
            link_text_en: None,
            published_at: "2026-12-23".to_string(),
            pinned: false,
            read: false,
        }],
        unseen: 1,
        last_check_ms: Some(13),
        last_error: None,
        fetched_at_ms: Some(13),
    }
}

fn snapshot() -> dx_engine_protocol::Snapshot {
    dx_engine_protocol::Snapshot {
        rev: 7,
        engine: engine_status(),
        settings: SettingsSnapshot {
            revision: 4,
            values: serde_json::json!({"theme":"system","notify_master":true})
                .as_object()
                .expect("object")
                .clone(),
        },
        devices: DeviceList {
            devices: vec![DeviceSummary {
                serial: "SERIAL".to_string(),
                state: DeviceState::Connected,
                model: Some("Pixel".to_string()),
                android_version: Some("14".to_string()),
                screen_width: Some(1080),
                screen_height: Some(2400),
                selected: true,
            }],
            updated_at_ms: 14,
        },
        display: display_state(),
        session: session_state(),
        update: update_state(),
        announcements: announcements_state(),
        ask: AskState {
            prompts: vec![AskPrompt {
                prompt_id: "p-1".to_string(),
                kind: "update_install".to_string(),
                title: "安装更新".to_string(),
                body: "现在安装？".to_string(),
                options: vec![AskOption {
                    value: "install".to_string(),
                    label: "安装".to_string(),
                    primary: true,
                    destructive: false,
                }],
                default_choice: Some("install".to_string()),
            }],
        },
    }
}

fn all_requests() -> Vec<Request> {
    vec![
        Request::Hello(HelloRequest {
            client: ClientInfo {
                name: "DroidExtend".to_string(),
                version: "3.3.2".to_string(),
                pid: 7,
            },
            capabilities: Capabilities::all(),
            protocol_version: ClientProtocolVersion { major: 1, minor: 0 },
        }),
        Request::Snapshot,
        Request::EngineStatus,
        Request::EngineShutdown(ShutdownRequest {
            reason: ShutdownReason::ClientExit,
            grace_ms: 2000,
        }),
        Request::Cancel(CancelRequest {
            target: CancelTarget::Request(9),
        }),
        Request::Cancel(CancelRequest {
            target: CancelTarget::Task("t-1".to_string()),
        }),
        Request::SettingsGet,
        Request::SettingsUpdate(SettingsUpdateRequest {
            changes: serde_json::json!({"theme":"dark"})
                .as_object()
                .expect("object")
                .clone(),
        }),
        Request::SettingsReset,
        Request::DeviceList,
        Request::DeviceRefresh,
        Request::DeviceDiagnose(DeviceDiagnoseRequest {
            serial: Some("SERIAL".to_string()),
        }),
        Request::DeviceInstallApk(DeviceInstallApkRequest {
            serial: None,
            force: true,
        }),
        Request::DeviceInstallUsbDriver,
        Request::DisplayAttach(DisplayAttachRequest {
            width: 1920,
            height: 1080,
            refresh_hz: 60,
        }),
        Request::DisplayDetach(DisplayDetachRequest {
            display_id: Some("display-1".to_string()),
        }),
        Request::DisplayVddOn,
        Request::DisplayVddOff,
        Request::DisplayInstall,
        Request::DisplayUninstall,
        Request::DisplayCleanupOrphans,
        Request::DisplayFix,
        Request::SessionStart(SessionStartRequest {
            serial: Some("SERIAL".to_string()),
            restart: true,
        }),
        Request::SessionStop,
        Request::SessionState,
        Request::UpdateCheck,
        Request::UpdateInstall(UpdateInstallRequest {
            version: Some("3.3.2-pre".to_string()),
        }),
        Request::AnnouncementsCheck,
        Request::AnnouncementsRead(AnnouncementsReadRequest {
            ids: vec!["release-3.3.2".to_string()],
        }),
        Request::TaskAnswer(TaskAnswerRequest {
            task_id: "t-1".to_string(),
            prompt_id: "p-1".to_string(),
            choice: "install".to_string(),
        }),
        Request::DiagnosticLinkspeed(DiagnosticLinkspeedRequest {
            serial: Some("SERIAL".to_string()),
        }),
        Request::DiagnosticCursorCheck,
        Request::LogsGet(LogsGetRequest {
            limit: Some(100),
            before_ms: Some(99),
        }),
    ]
}

fn all_responses() -> Vec<Response> {
    let data = vec![
        ResponseData::Hello(Box::new(HelloAck {
            engine: engine_info(),
            protocol: ProtocolVersion::new(1, 0),
            capabilities: Capabilities::all(),
            snapshot_rev: 7,
        })),
        ResponseData::Snapshot(Box::new(snapshot())),
        ResponseData::EngineStatus(Box::new(engine_status())),
        ResponseData::Done,
        ResponseData::TaskAccepted(TaskAccepted {
            task_id: "t-1".to_string(),
        }),
        ResponseData::Cancel(CancelAck {
            outcome: CancelOutcome::AlreadyCompleted,
        }),
        ResponseData::Settings(Box::new(SettingsSnapshot {
            revision: 4,
            values: serde_json::Map::new(),
        })),
        ResponseData::DeviceList(Box::new(DeviceList {
            devices: vec![],
            updated_at_ms: 1,
        })),
        ResponseData::Display(Box::new(display_state())),
        ResponseData::Session(Box::new(session_state())),
        ResponseData::Update(Box::new(update_state())),
        ResponseData::Announcements(Box::new(announcements_state())),
        ResponseData::Task(Box::new(TaskState {
            task_id: "t-1".to_string(),
            kind: "session_start".to_string(),
            phase: TaskPhase::Running,
            progress: Some(TaskProgress {
                current: 1,
                total: Some(3),
                message: Some("starting".to_string()),
            }),
            error: None,
            started_at_ms: 1,
            updated_at_ms: 2,
        })),
        ResponseData::Logs(Box::new(LogsPage {
            entries: vec![LogEntry {
                timestamp_ms: 1,
                level: LogLevel::Info,
                source: LogSource::Engine,
                text: "line".to_string(),
            }],
            next_before_ms: Some(0),
        })),
        ResponseData::Diagnostic(Box::new(DiagnosticReport {
            kind: "device".to_string(),
            entries: vec![DiagnosticEntry {
                name: "usb".to_string(),
                status: DiagnosticStatus::Pass,
                summary: "ok".to_string(),
                detail: None,
            }],
            generated_at_ms: 3,
        })),
    ];
    let mut responses: Vec<Response> = data.into_iter().map(Response::ok).collect();
    responses.push(Response::err(
        ProtocolError::not_found("unknown task").with_context(dx_engine_protocol::ErrorContext {
            operation: Some("cancel".to_string()),
            retryable: false,
            ..dx_engine_protocol::ErrorContext::default()
        }),
    ));
    responses
}

fn all_events() -> Vec<Event> {
    vec![
        Event::EngineState(EngineStateEvent {
            lifecycle: EngineLifecycle::Ready,
            snapshot_rev: 7,
            active_tasks: 1,
        }),
        Event::TaskUpdate(TaskUpdateEvent {
            task: TaskState {
                task_id: "t-1".to_string(),
                kind: "session_start".to_string(),
                phase: TaskPhase::Succeeded,
                progress: None,
                error: None,
                started_at_ms: 1,
                updated_at_ms: 2,
            },
        }),
        Event::DeviceChanged(Box::new(DeviceList {
            devices: vec![],
            updated_at_ms: 1,
        })),
        Event::DisplayChanged(Box::new(display_state())),
        Event::SessionChanged(Box::new(session_state())),
        Event::Metrics(MetricsEvent {
            session: session_state().stats,
            snapshot_rev: 7,
            timestamp_ms: 100,
        }),
        Event::UpdateChanged(Box::new(update_state())),
        Event::AnnouncementsChanged(Box::new(announcements_state())),
        Event::Logs(LogBatch {
            entries: vec![],
            dropped: 2,
        }),
        Event::AskChanged(AskState::default()),
    ]
}

#[test]
fn every_request_round_trips_through_the_envelope() {
    let requests = all_requests();
    assert_eq!(requests.len(), 33);
    for (index, request) in requests.iter().enumerate() {
        let request_id = (index as u64) + 1;
        let envelope = Envelope::request(request_id, request).expect("encode request");
        envelope.validate().expect("valid envelope");
        assert_eq!(envelope.kind, MessageKind::Request);
        assert_eq!(envelope.protocol_version, ProtocolVersion::new(1, 0));
        let json = serde_json::to_string(&envelope).expect("serialize");
        let back: Envelope = serde_json::from_str(&json).expect("parse envelope");
        assert_eq!(&back, &envelope);
        assert_eq!(
            back.decode().expect("decode payload"),
            Message::Request(request.clone())
        );
        // The payload carries the documented method tag.
        assert_eq!(envelope.payload["method"].as_str(), Some(request.name()));
    }
    // Request ids are never 0, and each name is unique.
    let names: std::collections::BTreeSet<&str> = requests.iter().map(Request::name).collect();
    assert_eq!(names.len(), 32);
}

#[test]
fn every_response_round_trips_through_the_envelope() {
    let responses = all_responses();
    assert_eq!(responses.len(), 16);
    for (index, response) in responses.iter().enumerate() {
        let response = response.clone();
        let request_id = (index as u64) + 1;
        let envelope = Envelope::response(request_id, &response).expect("encode response");
        envelope.validate().expect("valid envelope");
        if response.is_ok() {
            assert!(envelope.payload.get("data").is_some());
            assert!(envelope.payload.get("error").is_none());
        } else {
            assert!(envelope.payload.get("error").is_some());
            assert!(envelope.payload.get("data").is_none());
        }
        let back: Envelope =
            serde_json::from_str(&serde_json::to_string(&envelope).expect("serialize"))
                .expect("parse envelope");
        assert_eq!(back.decode().expect("decode"), Message::Response(response));
    }
}

#[test]
fn every_event_round_trips_with_monotonic_seq() {
    let events = all_events();
    assert_eq!(events.len(), 10);
    let mut envelope_seq = Vec::new();
    for (index, event) in events.iter().enumerate() {
        let seq = (index as u64) + 1;
        let envelope = Envelope::event(seq, event).expect("encode event");
        assert_eq!(envelope.kind, MessageKind::Event);
        assert_eq!(envelope.request_id, 0);
        assert_eq!(envelope.seq, Some(seq));
        envelope.validate().expect("valid envelope");
        let back: Envelope =
            serde_json::from_str(&serde_json::to_string(&envelope).expect("serialize"))
                .expect("parse envelope");
        assert_eq!(
            back.decode().expect("decode"),
            Message::Event(event.clone())
        );
        assert_eq!(envelope.payload["event"].as_str(), Some(event.name()));
        envelope_seq.push(back.seq.expect("seq"));
    }
    assert!(envelope_seq.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn event_delivery_policies_are_stable() {
    let events = all_events();
    let state_events = [
        Event::EngineState(EngineStateEvent {
            lifecycle: EngineLifecycle::Ready,
            snapshot_rev: 1,
            active_tasks: 0,
        }),
        Event::DeviceChanged(Box::new(DeviceList {
            devices: vec![],
            updated_at_ms: 1,
        })),
        Event::DisplayChanged(Box::new(display_state())),
        Event::SessionChanged(Box::new(session_state())),
        Event::UpdateChanged(Box::new(update_state())),
        Event::AnnouncementsChanged(Box::new(announcements_state())),
        Event::AskChanged(AskState::default()),
    ];
    for event in &state_events {
        assert_eq!(
            event.delivery(),
            EventDelivery::MustDeliver,
            "{} must never be dropped",
            event.name()
        );
    }
    // Terminal task updates are must-deliver, running ones coalesce.
    for event in &events {
        match event {
            Event::TaskUpdate(update) => {
                if update.task.phase.is_terminal() {
                    assert_eq!(event.delivery(), EventDelivery::MustDeliver);
                } else {
                    assert!(matches!(
                        event.delivery(),
                        EventDelivery::Coalesce(dx_engine_protocol::CoalesceKey::TaskProgress)
                    ));
                }
            }
            Event::Metrics(_) => assert!(matches!(
                event.delivery(),
                EventDelivery::Coalesce(dx_engine_protocol::CoalesceKey::Metrics)
            )),
            Event::Logs(_) => assert!(matches!(
                event.delivery(),
                EventDelivery::Coalesce(dx_engine_protocol::CoalesceKey::Logs)
            )),
            _ => {}
        }
    }
}

#[test]
fn unknown_fields_are_ignored_end_to_end() {
    // A newer Engine sends a request envelope with extra fields and a request
    // with extra parameters; the older peer must still decode what it knows.
    let request = Request::SettingsUpdate(SettingsUpdateRequest {
        changes: serde_json::json!({"theme":"dark"})
            .as_object()
            .expect("object")
            .clone(),
    });
    let envelope = Envelope::request(3, &request).expect("encode");
    let mut raw = serde_json::to_value(&envelope).expect("value");
    raw["future_envelope_field"] = serde_json::json!({"a":1});
    raw["payload"]["params"]["future_param"] = serde_json::json!(true);
    let parsed: Envelope = serde_json::from_value(raw.clone()).expect("ignores extra fields");
    assert_eq!(parsed.decode().expect("decode"), Message::Request(request));
    assert!(serde_json::to_value(envelope)
        .expect("value")
        .get("future_envelope_field")
        .is_none());

    // A newer Engine sends DTOs with extra fields.
    let device: DeviceSummary = serde_json::from_str(
        r#"{"serial":"S","state":"connected","selected":false,"future":{"x":1}}"#,
    )
    .expect("ignores extra fields");
    assert_eq!(device.serial, "S");
    assert_eq!(device.state, DeviceState::Connected);

    let snapshot = serde_json::to_value(snapshot()).expect("value");
    let mut mutated = snapshot.clone();
    mutated["display"]["future"] = serde_json::json!(1);
    mutated["session"]["future"] = serde_json::json!(1);
    mutated["future"] = serde_json::json!(1);
    let parsed: dx_engine_protocol::Snapshot =
        serde_json::from_value(mutated).expect("snapshot ignores extra fields");
    assert_eq!(parsed.rev, 7);
}

#[test]
fn unknown_enum_values_degrade_to_unknown_end_to_end() {
    let event = serde_json::json!({
        "event": "metrics",
        "session": {"fps": 1.0, "target_fps": 60, "bitrate_kbps": 1, "frames_sent": 1, "dropped_frames": 0, "future": true},
        "snapshot_rev": 1,
        "timestamp_ms": 2
    });
    let parsed: Event = serde_json::from_value(event.clone()).expect("event");
    assert!(matches!(parsed, Event::Metrics(_)));
    let raw = serde_json::to_value(parsed).expect("value");
    assert_eq!(raw["event"], "metrics");

    let snapshot = serde_json::to_value(snapshot()).expect("value");
    let mut mutated = snapshot;
    mutated["engine"]["lifecycle"] = serde_json::json!("hibernating");
    mutated["session"]["phase"] = serde_json::json!("reconnecting");
    mutated["update"]["phase"] = serde_json::json!("verifying");
    mutated["devices"]["devices"][0]["state"] = serde_json::json!("recovery");
    mutated["announcements"]["items"][0]["level"] = serde_json::json!("critical");
    mutated["display"]["available_modes"][0]["future"] = serde_json::json!(1);
    let parsed: dx_engine_protocol::Snapshot = serde_json::from_value(mutated).expect("degrades");
    assert_eq!(parsed.engine.lifecycle, EngineLifecycle::Unknown);
    assert_eq!(parsed.session.phase, SessionPhase::Unknown);
    assert_eq!(parsed.update.phase, UpdatePhase::Unknown);
    assert_eq!(parsed.devices.devices[0].state, DeviceState::Unknown);
    assert_eq!(
        parsed.announcements.items[0].level,
        dx_engine_protocol::AnnouncementLevel::Unknown
    );
    assert!(parsed.display.available_modes[0].label == "1280x720");

    // Unknown error codes degrade, keeping the diagnostic message.
    let error: ProtocolError = serde_json::from_str(
        r#"{"code":"quota_exceeded","message":"from a newer engine","context":{"retryable":true}}"#,
    )
    .expect("degrades");
    assert_eq!(error.code, ErrorCode::Unknown);
    assert!(error.is_retryable());

    // Unknown capabilities in Hello are ignored during negotiation.
    let hello = serde_json::json!({
        "client": {"name":"DroidExtend","version":"3.3.2","pid":7},
        "capabilities": ["logs","settings","telepathy"],
        "protocol_version": {"major":1,"minor":0}
    });
    let request: Request =
        serde_json::from_value(serde_json::json!({"method":"hello","params":hello}))
            .expect("hello");
    match request {
        Request::Hello(hello) => {
            assert!(hello.capabilities.contains(Feature::Logs));
            assert!(hello.capabilities.contains(Feature::Settings));
            // Unknown features degrade to `Unknown` and never survive
            // negotiation (intersection with this build's capabilities).
            assert!(hello.capabilities.contains(Feature::Unknown));
            let negotiated = Capabilities::all().intersection(&hello.capabilities);
            assert_eq!(negotiated.len(), 2);
            assert!(!negotiated.contains(Feature::Unknown));
        }
        other => panic!("unexpected request {other:?}"),
    }
}

#[test]
fn version_negotiation_matrix() {
    // Default window: major 1, minors [0, 0].
    let local = ProtocolVersion::new(1, 0);
    let window = SupportWindow::new(1, 0, 0);
    for (peer, expected) in [
        (
            ProtocolVersion::new(1, 0),
            VersionCompatibility::Compatible {
                negotiated: ProtocolVersion::new(1, 0),
            },
        ),
        (ProtocolVersion::new(1, 1), VersionCompatibility::PeerTooNew),
        (
            ProtocolVersion::new(0, 9),
            VersionCompatibility::MajorMismatch,
        ),
        (
            ProtocolVersion::new(2, 0),
            VersionCompatibility::MajorMismatch,
        ),
    ] {
        assert_eq!(local.compatibility_with(peer), expected);
        assert_eq!(window.classify(peer), expected);
        if expected.is_compatible() {
            assert_eq!(
                window.negotiate(peer).expect("compatible"),
                ProtocolVersion::new(1, 0)
            );
        } else {
            let conflict = window.negotiate(peer).expect_err("incompatible");
            assert_eq!(conflict.local, local);
            assert_eq!(conflict.peer, peer);
            assert_eq!(
                conflict.guidance,
                match expected {
                    VersionCompatibility::PeerTooNew => UpgradeGuidance::UpgradeApplication,
                    VersionCompatibility::PeerTooOld => UpgradeGuidance::UpgradePeer,
                    _ => UpgradeGuidance::IncompatibleBuilds,
                }
            );
        }
    }

    // A wider window accepts several minors and negotiates the lower one.
    let wider = SupportWindow::new(1, 1, 3);
    for minor in 1..=3 {
        let peer = ProtocolVersion::new(1, minor);
        assert_eq!(
            wider.negotiate(peer).expect("compatible"),
            ProtocolVersion::new(1, minor)
        );
    }
    assert_eq!(
        wider.classify(ProtocolVersion::new(1, 0)),
        VersionCompatibility::PeerTooOld
    );
    assert_eq!(
        wider.classify(ProtocolVersion::new(1, 4)),
        VersionCompatibility::PeerTooNew
    );
    assert_eq!(
        wider.classify(ProtocolVersion::new(2, 2)),
        VersionCompatibility::MajorMismatch
    );
}

#[test]
fn incompatible_handshake_yields_structured_error_with_guidance() {
    let request = Request::Hello(HelloRequest {
        client: ClientInfo {
            name: "DroidExtend".to_string(),
            version: "9.0.0".to_string(),
            pid: 7,
        },
        capabilities: Capabilities::all(),
        protocol_version: ClientProtocolVersion { major: 2, minor: 0 },
    });
    let mut envelope = Envelope::request(1, &request).expect("encode");
    envelope.protocol_version = ProtocolVersion::new(2, 0);
    let error = envelope.negotiate().expect_err("major mismatch");
    assert_eq!(error.code, ErrorCode::VersionIncompatible);
    assert_eq!(
        error
            .context
            .as_ref()
            .expect("context")
            .operation
            .as_deref(),
        Some("hello")
    );
    let conflict = error
        .context
        .as_ref()
        .and_then(|context| context.version.as_ref())
        .expect("conflict");
    assert_eq!(conflict.guidance, UpgradeGuidance::IncompatibleBuilds);
    assert_eq!(conflict.local, ProtocolVersion::new(1, 0));
    assert_eq!(conflict.peer, ProtocolVersion::new(2, 0));

    // The Engine answers with a Response::err carrying the same structured error,
    // which the UI can map to localized copy without parsing `message`.
    let response = Response::err(error.clone());
    response.validate().expect("valid");
    let envelope = Envelope::response(1, &response).expect("encode response");
    let decoded = envelope.decode().expect("decode");
    match decoded {
        Message::Response(response) => {
            let error = response.error.expect("error");
            assert_eq!(error.code, ErrorCode::VersionIncompatible);
            assert_eq!(
                error
                    .context
                    .expect("ctx")
                    .version
                    .expect("conflict")
                    .guidance,
                UpgradeGuidance::IncompatibleBuilds
            );
        }
        other => panic!("unexpected message {other:?}"),
    }
}

#[test]
fn error_codes_cover_the_documented_set() {
    let cases = [
        (ErrorCode::InvalidArgument, "invalid_argument"),
        (ErrorCode::NotFound, "not_found"),
        (ErrorCode::Busy, "busy"),
        (ErrorCode::Permission, "permission"),
        (ErrorCode::Resource, "resource"),
        (ErrorCode::Ipc, "ipc"),
        (ErrorCode::Internal, "internal"),
        (ErrorCode::VersionIncompatible, "version_incompatible"),
        (ErrorCode::Cancelled, "cancelled"),
        (ErrorCode::Timeout, "timeout"),
    ];
    for (code, name) in cases {
        assert_eq!(code.as_str(), name);
        assert_eq!(
            serde_json::to_string(&code).expect("serialize"),
            format!("\"{name}\"")
        );
        let error = ProtocolError::new(code, "diagnostic");
        let envelope = Envelope::response(1, &Response::err(error)).expect("encode");
        assert_eq!(envelope.payload["error"]["code"], name);
    }
    // Unknown wire values degrade rather than fail decoding.
    let unknown: ErrorCode = serde_json::from_str("\"rate_limited\"").expect("degrades");
    assert_eq!(unknown, ErrorCode::Unknown);
}

#[test]
fn envelope_validation_errors_use_invalid_argument() {
    let request = Request::Snapshot;
    let mut envelope = Envelope::request(1, &request).expect("encode");
    envelope.request_id = 0;
    assert_eq!(
        envelope.validate().map_err(|error| error.code),
        Err(ErrorCode::InvalidArgument)
    );
    let event = Event::AskChanged(AskState::default());
    let mut envelope = Envelope::event(1, &event).expect("encode");
    envelope.request_id = 3;
    assert_eq!(
        envelope.validate().map_err(|error| error.code),
        Err(ErrorCode::InvalidArgument)
    );
    let mut envelope = Envelope::event(1, &event).expect("encode");
    envelope.seq = None;
    assert_eq!(
        envelope.validate().map_err(|error| error.code),
        Err(ErrorCode::InvalidArgument)
    );
    assert_eq!(
        Envelope::event(0, &event).map_err(|error| error.code),
        Err(ErrorCode::InvalidArgument)
    );
    let mut envelope = Envelope::request(1, &request).expect("encode");
    envelope.seq = Some(1);
    assert_eq!(
        envelope.validate().map_err(|error| error.code),
        Err(ErrorCode::InvalidArgument)
    );
    let mut envelope = Envelope::request(1, &request).expect("encode");
    envelope.idempotency_key = Some(String::new());
    assert_eq!(
        envelope.validate().map_err(|error| error.code),
        Err(ErrorCode::InvalidArgument)
    );
    let mut envelope = Envelope::request(1, &request).expect("encode");
    envelope.payload = serde_json::json!({"method":"no_such_method"});
    assert_eq!(
        envelope.decode().map_err(|error| error.code),
        Err(ErrorCode::InvalidArgument)
    );
}
