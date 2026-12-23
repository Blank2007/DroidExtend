//! Integration tests over real Windows Named Pipes (no mock transport).
//!
//! Every test uses its own pipe name (`\\.\pipe\DroidExtend.Test.<pid>.<n>`)
//! and its own in-process server/client pair, so the tests can run in
//! parallel and do not collide with a real Engine on the default pipe.

use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dx_engine_protocol::{
    CancelAck, CancelOutcome, CancelRequest, CancelTarget, EngineLifecycle, EngineStateEvent,
    Envelope, Event, Message, MessageKind, MetricsEvent, Request, Response, ResponseData,
    SessionStats,
};
use dx_ipc::{
    connect_named_pipe, encode_envelope, ClientConfig, Connection, FrameReader, InboundRequest,
    IpcClient, IpcError, IpcLimits, IpcServer, PipeStream, ServerConfig, Transport,
};

type Responder = Arc<dyn Fn(&InboundRequest) -> Reply + Send + Sync + 'static>;

/// What the test server does with one inbound request.
#[derive(Clone)]
enum Reply {
    Data(ResponseData),
    Twice(ResponseData),
    Delay(Duration, ResponseData),
    DropConnection,
}

fn unique_pipe(tag: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    format!(
        r"\\.\pipe\DroidExtend.Test.{}.{tag}.{serial}",
        std::process::id()
    )
}

fn test_limits() -> IpcLimits {
    IpcLimits {
        connect_timeout: Duration::from_millis(600),
        request_timeout: Duration::from_millis(1200),
        ..IpcLimits::default()
    }
}

fn wait_until(mut condition: impl FnMut() -> bool, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if condition() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn send_response(connection: &Connection, request_id: u64, data: &ResponseData) {
    let response = Response::ok(data.clone());
    let envelope = Envelope::response(request_id, &response).expect("response envelope");
    let _ = connection.send(&envelope);
}

fn handle_connection(connection: Arc<Connection>, stop: Arc<AtomicBool>, responder: Responder) {
    loop {
        if stop.load(Ordering::SeqCst) || connection.is_closed() {
            break;
        }
        let inbound = match connection.recv_request(Some(Duration::from_millis(50))) {
            Ok(Some(inbound)) => inbound,
            Ok(None) => continue,
            Err(_) => break,
        };
        let reply = if matches!(inbound.request, Request::Cancel(_)) {
            Reply::Data(ResponseData::Cancel(CancelAck {
                outcome: CancelOutcome::Cancelled,
            }))
        } else {
            responder(&inbound)
        };
        match reply {
            Reply::Data(data) => send_response(&connection, inbound.request_id, &data),
            Reply::Twice(data) => {
                send_response(&connection, inbound.request_id, &data);
                send_response(&connection, inbound.request_id, &data);
            }
            Reply::Delay(delay, data) => {
                thread::sleep(delay);
                send_response(&connection, inbound.request_id, &data);
            }
            Reply::DropConnection => break,
        }
    }
    connection.close();
}

struct TestServer {
    server: Arc<IpcServer>,
    stop: Arc<AtomicBool>,
    accepted: Arc<Mutex<Vec<Arc<Connection>>>>,
    accept_thread: Option<JoinHandle<()>>,
    workers: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

impl TestServer {
    fn start(
        pipe: &str,
        limits: IpcLimits,
        responder: impl Fn(&InboundRequest) -> Reply + Send + Sync + 'static,
    ) -> Self {
        let server = Arc::new(
            IpcServer::bind(ServerConfig::at(pipe).with_limits(limits)).expect("bind test server"),
        );
        let responder: Responder = Arc::new(responder);
        let stop = Arc::new(AtomicBool::new(false));
        let accepted: Arc<Mutex<Vec<Arc<Connection>>>> = Arc::new(Mutex::new(Vec::new()));
        let workers: Arc<Mutex<Vec<JoinHandle<()>>>> = Arc::new(Mutex::new(Vec::new()));
        let accept_thread = {
            let server = Arc::clone(&server);
            let stop = Arc::clone(&stop);
            let accepted = Arc::clone(&accepted);
            let workers = Arc::clone(&workers);
            thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    match server.accept(Some(Duration::from_millis(50))) {
                        Ok(Some(connection)) => {
                            accepted
                                .lock()
                                .unwrap_or_else(|p| p.into_inner())
                                .push(Arc::clone(&connection));
                            let responder = Arc::clone(&responder);
                            let stop = Arc::clone(&stop);
                            let handle = thread::spawn(move || {
                                handle_connection(connection, stop, responder);
                            });
                            workers
                                .lock()
                                .unwrap_or_else(|p| p.into_inner())
                                .push(handle);
                        }
                        Ok(None) => {}
                        Err(_) => break,
                    }
                }
            })
        };
        Self {
            server,
            stop,
            accepted,
            accept_thread: Some(accept_thread),
            workers,
        }
    }

    fn wait_connection(&self, timeout: Duration) -> Arc<Connection> {
        assert!(
            wait_until(
                || !self
                    .accepted
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .is_empty(),
                timeout
            ),
            "server did not accept a connection within {timeout:?}"
        );
        let accepted = self.accepted.lock().unwrap_or_else(|p| p.into_inner());
        accepted.last().cloned().expect("accepted connection")
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.server.shutdown();
        let connections: Vec<Arc<Connection>> = self
            .accepted
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .drain(..)
            .collect();
        for connection in connections {
            connection.close();
        }
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
        let workers: Vec<JoinHandle<()>> = self
            .workers
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .drain(..)
            .collect();
        for worker in workers {
            let _ = worker.join();
        }
    }
}

/// Adapter so `FrameReader` can read from a raw `PipeStream` in tests.
struct StreamReader(Arc<PipeStream>);

impl Read for StreamReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        Transport::read(self.0.as_ref(), buffer)
    }
}

fn state_event(seq: u64, revision: u64) -> Envelope {
    let event = Event::EngineState(EngineStateEvent {
        lifecycle: EngineLifecycle::Ready,
        snapshot_rev: revision,
        active_tasks: 0,
    });
    Envelope::event(seq, &event).expect("state event envelope")
}

fn metrics_event(seq: u64, timestamp_ms: u64) -> Envelope {
    let event = Event::Metrics(MetricsEvent {
        session: SessionStats::default(),
        snapshot_rev: 1,
        timestamp_ms,
    });
    Envelope::event(seq, &event).expect("metrics event envelope")
}

#[test]
fn snapshot_round_trip_and_peer_identity() {
    let pipe = unique_pipe("roundtrip");
    let _server = TestServer::start(&pipe, test_limits(), |_| Reply::Data(ResponseData::Done));
    let client = IpcClient::connect(ClientConfig::at(pipe.as_str()).with_limits(test_limits()))
        .expect("connect client");

    let response = client
        .call_timeout(Request::Snapshot, Duration::from_secs(2))
        .expect("snapshot call");
    assert!(matches!(response.into_result(), Ok(ResponseData::Done)));

    let peer = client.peer().expect("client sees the server peer");
    assert_eq!(peer.pid, std::process::id());
    assert!(peer.same_user);
    assert!(peer.is_same_user());
    assert!(peer.sid.starts_with("S-1-"), "unexpected SID {}", peer.sid);

    let connection = _server.wait_connection(Duration::from_secs(2));
    let server_peer = connection.peer().expect("server sees the client peer");
    assert_eq!(server_peer.pid, std::process::id());
    assert!(server_peer.same_user);

    let stats = client.stats();
    assert_eq!(stats.requests_sent, 1);
    assert_eq!(stats.responses_matched, 1);
    assert_eq!(stats.responses_unmatched, 0);
    assert_eq!(_server.server.stats().accepted, 1);
    assert!(wait_until(
        || _server.server.active_connections() == 1,
        Duration::from_secs(2)
    ));
}

#[test]
fn fragmented_frames_are_reassembled_and_answered() {
    let pipe = unique_pipe("fragmented");
    let server = TestServer::start(&pipe, test_limits(), |_| Reply::Data(ResponseData::Done));
    let stream = Arc::new(connect_named_pipe(&pipe, Duration::from_secs(2)).expect("raw connect"));
    let encoded = encode_envelope(
        &Envelope::request(42, &Request::Snapshot).expect("request envelope"),
        test_limits().max_frame_bytes,
    )
    .expect("encode");

    let mut offset = 0usize;
    let mut chunk = 3usize;
    while offset < encoded.len() {
        let end = (offset + chunk).min(encoded.len());
        Transport::write_all(stream.as_ref(), &encoded[offset..end]).expect("write fragment");
        offset = end;
        chunk = chunk % 7 + 1;
        thread::sleep(Duration::from_millis(1));
    }

    let mut reader = FrameReader::new(
        StreamReader(Arc::clone(&stream)),
        test_limits().max_frame_bytes,
    );
    let envelope = reader
        .read_envelope()
        .expect("read response")
        .expect("a response envelope");
    assert_eq!(envelope.kind, MessageKind::Response);
    assert_eq!(envelope.request_id, 42);
    match envelope.decode().expect("decode response") {
        Message::Response(response) => assert!(response.is_ok()),
        other => panic!("unexpected message: {other:?}"),
    }

    let connection = server.wait_connection(Duration::from_secs(2));
    assert!(wait_until(
        || connection.stats().requests_received == 1,
        Duration::from_secs(2)
    ));
    assert!(connection.stats().bytes_in > 0);
}

#[test]
fn concurrent_requests_are_matched_to_their_waiters() {
    let pipe = unique_pipe("multiplex");
    let server = TestServer::start(&pipe, test_limits(), |_| {
        thread::sleep(Duration::from_millis(5));
        Reply::Data(ResponseData::Done)
    });
    let client = Arc::new(
        IpcClient::connect(ClientConfig::at(pipe.as_str()).with_limits(test_limits()))
            .expect("connect"),
    );
    let mut threads = Vec::new();
    for _ in 0..8 {
        let client = Arc::clone(&client);
        threads.push(thread::spawn(move || {
            for _ in 0..4 {
                let response = client
                    .call_timeout(Request::Snapshot, Duration::from_secs(5))
                    .expect("concurrent call");
                assert!(matches!(response.into_result(), Ok(ResponseData::Done)));
            }
        }));
    }
    for handle in threads {
        handle.join().expect("join caller");
    }
    let stats = client.stats();
    assert_eq!(stats.requests_sent, 32);
    assert_eq!(stats.responses_matched, 32);
    assert_eq!(stats.responses_unmatched, 0);
    assert_eq!(stats.requests_timed_out, 0);

    let connection = server.wait_connection(Duration::from_secs(2));
    assert!(wait_until(
        || connection.stats().requests_received == 32,
        Duration::from_secs(2)
    ));
}

#[test]
fn timed_out_request_is_removed_and_late_response_is_unmatched() {
    let pipe = unique_pipe("timeout");
    let _server = TestServer::start(&pipe, test_limits(), |inbound| match inbound.request {
        Request::Snapshot => Reply::Delay(Duration::from_millis(350), ResponseData::Done),
        _ => Reply::Data(ResponseData::Done),
    });
    let client = IpcClient::connect(ClientConfig::at(pipe.as_str()).with_limits(test_limits()))
        .expect("connect");

    let error = client
        .call_timeout(Request::Snapshot, Duration::from_millis(100))
        .expect_err("snapshot must time out");
    match &error {
        IpcError::Timeout { after_ms, .. } => assert_eq!(*after_ms, 100),
        other => panic!("unexpected error: {other}"),
    }
    assert!(error.is_timeout());

    // The delayed response still arrives later; it must be counted as
    // unmatched and must not break the connection for the next request.
    let response = client
        .call_timeout(Request::EngineStatus, Duration::from_secs(3))
        .expect("next call after timeout");
    assert!(response.is_ok());
    assert!(wait_until(
        || client.stats().responses_unmatched == 1,
        Duration::from_secs(1)
    ));
    let stats = client.stats();
    assert_eq!(stats.requests_timed_out, 1);
    assert_eq!(stats.responses_matched, 1);
    assert_eq!(stats.requests_sent, 2);
}

#[test]
fn oversized_frame_disconnects_the_connection() {
    let pipe = unique_pipe("oversized");
    let mut limits = test_limits();
    limits.max_frame_bytes = 512;
    let server = TestServer::start(&pipe, limits, |_| Reply::Data(ResponseData::Done));
    let stream = connect_named_pipe(&pipe, Duration::from_secs(2)).expect("raw connect");
    let connection = server.wait_connection(Duration::from_secs(2));

    let mut bytes = Vec::new();
    bytes.extend_from_slice(&4096u32.to_le_bytes());
    bytes.extend_from_slice(&[0u8; 64]);
    Transport::write_all(&stream, &bytes).expect("write oversized header");

    assert!(
        wait_until(|| connection.is_closed(), Duration::from_secs(2)),
        "server must drop the connection after a too-large frame"
    );
    let last_error = connection.stats().last_error.expect("last_error recorded");
    assert!(
        last_error.contains("exceeds"),
        "unexpected last_error: {last_error}"
    );
    assert_eq!(connection.stats().frames_in, 0);
}

#[test]
fn events_are_coalesced_and_must_deliver_events_are_kept_in_order() {
    let pipe = unique_pipe("coalesce");
    let server = TestServer::start(&pipe, test_limits(), |_| Reply::Data(ResponseData::Done));
    let client = IpcClient::connect(ClientConfig::at(pipe.as_str()).with_limits(test_limits()))
        .expect("connect");
    assert!(client
        .call_timeout(Request::Snapshot, Duration::from_secs(2))
        .is_ok());
    let connection = server.wait_connection(Duration::from_secs(2));

    for (seq, timestamp_ms) in [(1u64, 1u64), (2, 2), (3, 3)] {
        connection
            .send(&metrics_event(seq, timestamp_ms))
            .expect("send metrics");
        thread::sleep(Duration::from_millis(40));
    }
    for seq in 4..=5 {
        connection
            .send(&state_event(seq, seq))
            .expect("send state event");
    }
    assert!(
        wait_until(
            || {
                let stats = client.stats();
                stats.events_enqueued == 5 && stats.events_coalesced == 2
            },
            Duration::from_secs(2)
        ),
        "expected 5 enqueued events with 2 coalesced, got {:?}",
        client.stats()
    );

    let first = client
        .next_event(Some(Duration::from_secs(2)))
        .expect("first event")
        .expect("first event frame");
    let second = client
        .next_event(Some(Duration::from_secs(2)))
        .expect("second event")
        .expect("second event frame");
    let third = client
        .next_event(Some(Duration::from_secs(2)))
        .expect("third event")
        .expect("third event frame");
    assert_eq!((first.seq, second.seq, third.seq), (3, 4, 5));
    match first.event {
        Event::Metrics(metrics) => assert_eq!(metrics.timestamp_ms, 3),
        other => panic!("first event must be the latest metrics, got {other:?}"),
    }
    assert!(matches!(second.event, Event::EngineState(_)));
    assert!(matches!(third.event, Event::EngineState(_)));
    assert!(client
        .next_event(Some(Duration::from_millis(80)))
        .expect("idle queue")
        .is_none());
    assert_eq!(client.stats().events_dropped, 0);
}

#[test]
fn must_deliver_events_apply_backpressure_instead_of_dropping() {
    let pipe = unique_pipe("backpressure");
    let mut limits = test_limits();
    limits.max_event_queue = 2;
    let server = TestServer::start(&pipe, limits, |_| Reply::Data(ResponseData::Done));
    let client =
        IpcClient::connect(ClientConfig::at(pipe.as_str()).with_limits(limits)).expect("connect");
    assert!(client
        .call_timeout(Request::Snapshot, Duration::from_secs(2))
        .is_ok());
    let connection = server.wait_connection(Duration::from_secs(2));

    for seq in 1..=4 {
        connection
            .send(&state_event(seq, seq))
            .expect("send state event");
    }
    assert!(
        wait_until(
            || client.stats().events_enqueued == 2,
            Duration::from_secs(2)
        ),
        "reader thread must fill the queue before blocking"
    );
    thread::sleep(Duration::from_millis(80));
    assert_eq!(client.stats().events_enqueued, 2);
    assert_eq!(client.stats().events_dropped, 0);
    assert!(client.connection().expect("connection").stats().bytes_in > 0);

    let mut seqs = Vec::new();
    for _ in 0..4 {
        let frame = client
            .next_event(Some(Duration::from_secs(2)))
            .expect("event")
            .expect("event frame");
        seqs.push(frame.seq);
    }
    assert_eq!(seqs, vec![1, 2, 3, 4]);
}

#[test]
fn max_connections_are_enforced_and_freed_when_a_connection_closes() {
    let pipe = unique_pipe("maxconn");
    let mut limits = test_limits();
    limits.max_connections = 1;
    limits.connect_timeout = Duration::from_millis(250);
    let server = TestServer::start(&pipe, limits, |_| Reply::Data(ResponseData::Done));
    let first = IpcClient::connect(ClientConfig::at(pipe.as_str()).with_limits(limits))
        .expect("first client connects");
    assert!(first
        .call_timeout(Request::Snapshot, Duration::from_secs(2))
        .is_ok());
    assert!(wait_until(
        || server.server.active_connections() == 1,
        Duration::from_secs(2)
    ));

    let error = IpcClient::connect(ClientConfig::at(pipe.as_str()).with_limits(limits))
        .expect_err("second client must not connect while the only slot is busy");
    assert!(error.is_timeout(), "unexpected error: {error}");

    first.close();
    assert!(wait_until(
        || server.server.active_connections() == 0,
        Duration::from_secs(3)
    ));
    let mut patient = limits;
    patient.connect_timeout = Duration::from_secs(2);
    let second = IpcClient::connect(ClientConfig::at(pipe.as_str()).with_limits(patient))
        .expect("second client connects after the first closed");
    assert!(second
        .call_timeout(Request::Snapshot, Duration::from_secs(2))
        .is_ok());
    assert_eq!(server.server.stats().accepted, 2);
}

#[test]
fn missing_server_times_out_and_busy_pipe_name_is_rejected() {
    let pipe = unique_pipe("missing");
    let mut limits = test_limits();
    limits.connect_timeout = Duration::from_millis(150);
    let started = Instant::now();
    let error = IpcClient::connect(ClientConfig::at(pipe.as_str()).with_limits(limits))
        .expect_err("connecting to a missing pipe must time out");
    assert!(error.is_timeout(), "unexpected error: {error}");
    assert!(started.elapsed() >= Duration::from_millis(120));

    let owned = unique_pipe("owned");
    let _server = TestServer::start(&owned, test_limits(), |_| Reply::Data(ResponseData::Done));
    let error = IpcServer::bind(ServerConfig::at(owned.as_str()).with_limits(test_limits()))
        .expect_err("binding an already owned pipe name must fail");
    assert!(
        matches!(error, IpcError::Pipe(_)),
        "unexpected error: {error}"
    );
}

#[test]
fn dropping_the_server_fails_pending_requests_and_client_reconnects() {
    let pipe = unique_pipe("reconnect");
    let server = TestServer::start(&pipe, test_limits(), |_| Reply::DropConnection);
    let mut client = IpcClient::connect(ClientConfig::at(pipe.as_str()).with_limits(test_limits()))
        .expect("connect");
    let error = client
        .call_timeout(Request::Snapshot, Duration::from_secs(3))
        .expect_err("server dropped the connection");
    assert!(error.is_disconnected(), "unexpected error: {error}");
    assert!(wait_until(
        || !client.is_connected(),
        Duration::from_secs(2)
    ));
    drop(server);

    let _restarted = TestServer::start(&pipe, test_limits(), |_| Reply::Data(ResponseData::Done));
    client
        .reconnect()
        .expect("reconnect to the restarted server");
    assert!(client.is_connected());
    let response = client
        .call_timeout(Request::Snapshot, Duration::from_secs(2))
        .expect("call after reconnect");
    assert!(response.is_ok());
    // Stats belong to the connection, so they restart with the new one.
    assert_eq!(client.stats().requests_sent, 1);
    assert_eq!(client.stats().responses_matched, 1);
    assert!(client.stats().last_error.is_none());
}

#[test]
fn duplicate_responses_are_ignored_and_do_not_break_the_connection() {
    let pipe = unique_pipe("duplicate");
    let _server = TestServer::start(&pipe, test_limits(), |_| Reply::Twice(ResponseData::Done));
    let client = IpcClient::connect(ClientConfig::at(pipe.as_str()).with_limits(test_limits()))
        .expect("connect");
    assert!(client
        .call_timeout(Request::Snapshot, Duration::from_secs(2))
        .is_ok());
    assert!(wait_until(
        || client.stats().responses_unmatched == 1,
        Duration::from_secs(1)
    ));
    assert!(client
        .call_timeout(Request::EngineStatus, Duration::from_secs(2))
        .is_ok());
    assert!(wait_until(
        || client.stats().responses_unmatched == 2,
        Duration::from_secs(1)
    ));
    assert_eq!(client.stats().responses_matched, 2);
    assert_eq!(client.stats().requests_sent, 2);
}

#[test]
fn cancel_request_returns_a_cancel_ack_and_idempotency_key_reaches_the_server() {
    let pipe = unique_pipe("cancelkey");
    let seen_keys: Arc<Mutex<Vec<Option<String>>>> = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&seen_keys);
    let server = TestServer::start(&pipe, test_limits(), move |inbound| {
        captured
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(inbound.idempotency_key.clone());
        Reply::Data(ResponseData::Done)
    });
    let client = IpcClient::connect(ClientConfig::at(pipe.as_str()).with_limits(test_limits()))
        .expect("connect");

    let data = client
        .call_with_key(Request::Snapshot, "idem-1", Duration::from_secs(2))
        .expect("call with key")
        .into_result()
        .expect("ok payload");
    assert!(matches!(data, ResponseData::Done));

    let data = client
        .call_with_key(Request::EngineStatus, "idem-2", Duration::from_secs(2))
        .expect("second call with key")
        .into_result()
        .expect("ok payload");
    assert!(matches!(data, ResponseData::Done));

    let cancel = Request::Cancel(CancelRequest {
        target: CancelTarget::Request(7),
    });
    let data = client.call_data(cancel).expect("cancel response");
    match data {
        ResponseData::Cancel(ack) => assert_eq!(ack.outcome, CancelOutcome::Cancelled),
        other => panic!("unexpected cancel payload: {other:?}"),
    }

    let keys = seen_keys.lock().unwrap_or_else(|p| p.into_inner()).clone();
    assert_eq!(
        keys,
        vec![Some("idem-1".to_string()), Some("idem-2".to_string())]
    );
    assert!(server
        .wait_connection(Duration::from_secs(2))
        .peer()
        .is_some());
}

#[test]
fn too_many_pending_requests_are_rejected_locally() {
    let pipe = unique_pipe("pending");
    let mut limits = test_limits();
    limits.max_pending_requests = 2;
    let _server = TestServer::start(&pipe, test_limits(), |_| {
        Reply::Delay(Duration::from_millis(300), ResponseData::Done)
    });
    let client = Arc::new(
        IpcClient::connect(ClientConfig::at(pipe.as_str()).with_limits(limits)).expect("connect"),
    );
    let mut threads = Vec::new();
    for _ in 0..2 {
        let client = Arc::clone(&client);
        threads.push(thread::spawn(move || {
            client.call_timeout(Request::Snapshot, Duration::from_secs(2))
        }));
    }
    // Give the two calls time to register their pending entries.
    assert!(wait_until(
        || client
            .connection()
            .expect("connection")
            .pending()
            .is_some_and(|p| p.len() == 2),
        Duration::from_secs(1)
    ));
    let error = client
        .call_timeout(Request::EngineStatus, Duration::from_millis(200))
        .expect_err("third in-flight request must be refused locally");
    assert!(
        matches!(error, IpcError::PendingFull { max: 2 }),
        "unexpected error: {error}"
    );
    for handle in threads {
        assert!(handle.join().expect("join").is_ok());
    }
}
