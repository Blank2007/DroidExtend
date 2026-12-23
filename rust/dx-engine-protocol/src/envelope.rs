//! Wire envelope shared by requests, responses and events.
//!
//! Every frame is one JSON object:
//!
//! ```json
//! {
//!   "protocol_version": "1.0",
//!   "request_id": 7,
//!   "kind": "request",
//!   "task_id": null,
//!   "seq": null,
//!   "timestamp": 1798000000000,
//!   "idempotency_key": null,
//!   "payload": { "method": "snapshot", "params": null }
//! }
//! ```
//!
//! `request_id` is unique within one connection and non-zero; events use `0`.
//! `seq` is present on events only and is strictly increasing per connection.
//! `task_id` links a request/response/event to a background task when relevant.

use serde::{Deserialize, Serialize};

use crate::error::ProtocolError;
use crate::events::Event;
use crate::requests::Request;
use crate::responses::Response;
use crate::version::{check_peer_version, ProtocolVersion, PROTOCOL_VERSION};

/// Connection-unique identifier of a request; events carry `0`.
pub type RequestId = u64;

/// Identifier of a background task, e.g. `t-17`.
pub type TaskId = String;

/// `request_id` used by events.
pub const EVENT_REQUEST_ID: RequestId = 0;

/// Maximum length of `idempotency_key` in bytes.
pub const MAX_IDEMPOTENCY_KEY_LEN: usize = 128;

/// Maximum length of `task_id` in bytes.
pub const MAX_TASK_ID_LEN: usize = 64;

/// Kind of the payload carried by an [`Envelope`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    /// UI -> Engine request.
    Request,
    /// Engine -> UI response to a request.
    Response,
    /// Engine -> UI event.
    Event,
}

/// One decoded protocol message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Message {
    /// A request.
    Request(Request),
    /// A response.
    Response(Response),
    /// An event.
    Event(Event),
}

/// Single envelope of every frame on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    /// Protocol version of the sender.
    pub protocol_version: ProtocolVersion,
    /// Request id (non-zero for request/response, `0` for events).
    pub request_id: RequestId,
    /// Payload kind.
    pub kind: MessageKind,
    /// Related task id, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Per-connection monotonic event sequence (events only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
    /// Unix time in milliseconds when the frame was produced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<u64>,
    /// Optional idempotency key for write requests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
    /// Typed payload (`request` / `response` / `event` object).
    pub payload: serde_json::Value,
}

impl Envelope {
    /// Builds a request envelope carrying the local protocol version.
    pub fn request(request_id: RequestId, request: &Request) -> Result<Self, ProtocolError> {
        let payload = serde_json::to_value(request).map_err(|error| {
            ProtocolError::invalid_argument(format!("request payload: {error}"))
        })?;
        let envelope = Self {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            kind: MessageKind::Request,
            task_id: None,
            seq: None,
            timestamp: None,
            idempotency_key: None,
            payload,
        };
        envelope.validate()?;
        Ok(envelope)
    }

    /// Builds a response envelope carrying the local protocol version.
    pub fn response(request_id: RequestId, response: &Response) -> Result<Self, ProtocolError> {
        response.validate()?;
        let payload = serde_json::to_value(response).map_err(|error| {
            ProtocolError::invalid_argument(format!("response payload: {error}"))
        })?;
        let envelope = Self {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            kind: MessageKind::Response,
            task_id: None,
            seq: None,
            timestamp: None,
            idempotency_key: None,
            payload,
        };
        envelope.validate()?;
        Ok(envelope)
    }

    /// Builds an event envelope; `seq` must be non-zero and strictly increasing
    /// per connection.
    pub fn event(seq: u64, event: &Event) -> Result<Self, ProtocolError> {
        if seq == 0 {
            return Err(ProtocolError::invalid_argument(
                "event seq must be non-zero and strictly increasing per connection",
            ));
        }
        let payload = serde_json::to_value(event)
            .map_err(|error| ProtocolError::invalid_argument(format!("event payload: {error}")))?;
        let envelope = Self {
            protocol_version: PROTOCOL_VERSION,
            request_id: EVENT_REQUEST_ID,
            kind: MessageKind::Event,
            task_id: None,
            seq: Some(seq),
            timestamp: None,
            idempotency_key: None,
            payload,
        };
        envelope.validate()?;
        Ok(envelope)
    }

    /// Attaches a task id to this envelope.
    #[must_use]
    pub fn with_task(mut self, task_id: impl Into<TaskId>) -> Self {
        self.task_id = Some(task_id.into());
        self
    }

    /// Attaches an idempotency key to a write request envelope.
    pub fn with_idempotency_key(mut self, key: impl Into<String>) -> Result<Self, ProtocolError> {
        self.idempotency_key = Some(key.into());
        self.validate()?;
        Ok(self)
    }

    /// Attaches a timestamp (Unix milliseconds).
    #[must_use]
    pub fn with_timestamp(mut self, timestamp_ms: u64) -> Self {
        self.timestamp = Some(timestamp_ms);
        self
    }

    /// Checks structural invariants without decoding the payload.
    pub fn validate(&self) -> Result<(), ProtocolError> {
        if self.protocol_version.major == 0 {
            return Err(ProtocolError::invalid_argument(
                "protocol_version major must be non-zero",
            ));
        }
        match self.kind {
            MessageKind::Request | MessageKind::Response => {
                if self.request_id == 0 {
                    return Err(ProtocolError::invalid_argument(
                        "request_id must be non-zero for requests and responses",
                    ));
                }
                if self.seq.is_some() {
                    return Err(ProtocolError::invalid_argument(
                        "seq is only valid on events",
                    ));
                }
            }
            MessageKind::Event => {
                if self.request_id != EVENT_REQUEST_ID {
                    return Err(ProtocolError::invalid_argument(
                        "events must use request_id 0",
                    ));
                }
                if self.seq.is_none() {
                    return Err(ProtocolError::invalid_argument("events must carry seq"));
                }
            }
        }
        match &self.task_id {
            Some(task_id) if task_id.is_empty() || task_id.len() > MAX_TASK_ID_LEN => {
                return Err(ProtocolError::invalid_argument(format!(
                    "task_id must be 1..={MAX_TASK_ID_LEN} bytes"
                )));
            }
            _ => {}
        }
        match &self.idempotency_key {
            Some(key)
                if self.kind != MessageKind::Request
                    || key.is_empty()
                    || key.len() > MAX_IDEMPOTENCY_KEY_LEN =>
            {
                return Err(ProtocolError::invalid_argument(format!(
                    "idempotency_key is only valid on requests and must be 1..={MAX_IDEMPOTENCY_KEY_LEN} bytes"
                )));
            }
            _ => {}
        }
        Ok(())
    }

    /// Checks that the sender's protocol version is compatible with this build
    /// and returns the negotiated version.
    pub fn negotiate(&self) -> Result<ProtocolVersion, ProtocolError> {
        check_peer_version(self.protocol_version)
    }

    /// Decodes the payload according to `kind`.
    pub fn decode(&self) -> Result<Message, ProtocolError> {
        self.validate()?;
        match self.kind {
            MessageKind::Request => {
                let request: Request =
                    serde_json::from_value(self.payload.clone()).map_err(|error| {
                        ProtocolError::invalid_argument(format!("request payload: {error}"))
                    })?;
                Ok(Message::Request(request))
            }
            MessageKind::Response => {
                let response: Response =
                    serde_json::from_value(self.payload.clone()).map_err(|error| {
                        ProtocolError::invalid_argument(format!("response payload: {error}"))
                    })?;
                response.validate()?;
                Ok(Message::Response(response))
            }
            MessageKind::Event => {
                let event: Event =
                    serde_json::from_value(self.payload.clone()).map_err(|error| {
                        ProtocolError::invalid_argument(format!("event payload: {error}"))
                    })?;
                Ok(Message::Event(event))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capabilities::Capabilities;
    use crate::dto::{EngineInfo, EngineLifecycle, SessionStats};
    use crate::error::ErrorCode;
    use crate::events::MetricsEvent;
    use crate::requests::{HelloRequest, ShutdownReason, ShutdownRequest};
    use crate::responses::ResponseData;

    #[test]
    fn request_envelope_round_trip() {
        let request = Request::EngineShutdown(ShutdownRequest {
            reason: ShutdownReason::UserQuit,
            grace_ms: 1500,
        });
        let envelope = Envelope::request(5, &request)
            .expect("envelope")
            .with_idempotency_key("quit-1")
            .expect("key");
        envelope.validate().expect("valid");
        let json = serde_json::to_string(&envelope).expect("serialize");
        let back: Envelope = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, envelope);
        assert_eq!(back.decode().expect("decode"), Message::Request(request));
        assert_eq!(
            back.negotiate().expect("compatible"),
            ProtocolVersion::new(1, 0)
        );
        let raw: serde_json::Value = serde_json::from_str(&json).expect("json");
        assert_eq!(raw["kind"], "request");
        assert_eq!(raw["request_id"], 5);
        assert_eq!(raw["protocol_version"], "1.0");
        assert_eq!(raw["payload"]["method"], "engine_shutdown");
        assert_eq!(raw["payload"]["params"]["reason"], "user_quit");
        assert_eq!(raw["payload"]["params"]["grace_ms"], 1500);
    }

    #[test]
    fn response_envelope_round_trip() {
        let response = Response::ok(ResponseData::Done);
        let envelope = Envelope::response(9, &response).expect("envelope");
        let back: Envelope =
            serde_json::from_str(&serde_json::to_string(&envelope).expect("serialize"))
                .expect("deserialize");
        assert_eq!(back, envelope);
        assert_eq!(back.decode().expect("decode"), Message::Response(response));

        let error = Response::err(ProtocolError::not_found("no such task"));
        let envelope = Envelope::response(9, &error).expect("envelope");
        let decoded = envelope.decode().expect("decode");
        match decoded {
            Message::Response(response) => {
                assert_eq!(response.error.expect("error").code, ErrorCode::NotFound);
            }
            other => panic!("unexpected message {other:?}"),
        }
    }

    #[test]
    fn event_envelope_round_trip() {
        let event = Event::Metrics(MetricsEvent {
            session: SessionStats {
                fps: 59.9,
                ..SessionStats::default()
            },
            snapshot_rev: 4,
            timestamp_ms: 100,
        });
        let envelope = Envelope::event(1, &event).expect("envelope");
        assert_eq!(envelope.request_id, EVENT_REQUEST_ID);
        assert_eq!(envelope.seq, Some(1));
        let raw = serde_json::to_value(&envelope).expect("value");
        assert_eq!(raw["kind"], "event");
        assert_eq!(raw["request_id"], 0);
        assert_eq!(raw["seq"], 1);
        assert_eq!(raw["payload"]["event"], "metrics");
        let back: Envelope = serde_json::from_value(raw).expect("deserialize");
        assert_eq!(back, envelope);
        assert_eq!(back.decode().expect("decode"), Message::Event(event));
    }

    #[test]
    fn validate_rejects_structurally_invalid_envelopes() {
        let request = Request::Hello(HelloRequest {
            client: crate::dto::ClientInfo {
                name: "ui".to_string(),
                version: "3.3.2".to_string(),
                pid: 1,
            },
            capabilities: Capabilities::empty(),
            protocol_version: crate::requests::ClientProtocolVersion { major: 1, minor: 0 },
        });
        // Request id 0 is reserved for events.
        let mut envelope = Envelope::request(1, &request).expect("envelope");
        envelope.request_id = 0;
        assert_eq!(
            envelope.validate().map_err(|e| e.code),
            Err(ErrorCode::InvalidArgument)
        );
        // seq on a request is invalid.
        let mut envelope = Envelope::request(1, &request).expect("envelope");
        envelope.seq = Some(1);
        assert_eq!(
            envelope.validate().map_err(|e| e.code),
            Err(ErrorCode::InvalidArgument)
        );
        // Idempotency key on a non-request is invalid.
        let mut envelope = Envelope::response(1, &Response::ok(ResponseData::Done)).expect("env");
        envelope.idempotency_key = Some("k".to_string());
        assert_eq!(
            envelope.validate().map_err(|e| e.code),
            Err(ErrorCode::InvalidArgument)
        );
        // Empty/oversized key.
        let mut envelope = Envelope::request(1, &request).expect("envelope");
        envelope.idempotency_key = Some(String::new());
        assert!(envelope.validate().is_err());
        envelope.idempotency_key = Some("k".repeat(MAX_IDEMPOTENCY_KEY_LEN + 1));
        assert!(envelope.validate().is_err());
        // Event with request_id != 0.
        let event = Event::AskChanged(crate::dto::AskState::default());
        let mut envelope = Envelope::event(1, &event).expect("envelope");
        envelope.request_id = 4;
        assert_eq!(
            envelope.validate().map_err(|e| e.code),
            Err(ErrorCode::InvalidArgument)
        );
        // Event without seq.
        let mut envelope = Envelope::event(1, &event).expect("envelope");
        envelope.seq = None;
        assert_eq!(
            envelope.validate().map_err(|e| e.code),
            Err(ErrorCode::InvalidArgument)
        );
        // Event seq 0 is rejected at construction.
        assert_eq!(
            Envelope::event(0, &event).map_err(|e| e.code),
            Err(ErrorCode::InvalidArgument)
        );
        // Empty task id.
        let mut envelope = Envelope::request(1, &request).expect("envelope");
        envelope.task_id = Some(String::new());
        assert_eq!(
            envelope.validate().map_err(|e| e.code),
            Err(ErrorCode::InvalidArgument)
        );
        // Unknown request payload.
        let mut envelope = Envelope::request(1, &request).expect("envelope");
        envelope.task_id = None;
        envelope.payload = serde_json::json!({"method":"nope"});
        assert!(envelope.decode().is_err());
    }

    #[test]
    fn negotiate_reports_version_conflict() {
        let request = Request::Snapshot;
        let mut envelope = Envelope::request(1, &request).expect("envelope");
        envelope.protocol_version = ProtocolVersion::new(2, 0);
        let error = envelope.negotiate().expect_err("major mismatch");
        assert_eq!(error.code, ErrorCode::VersionIncompatible);
        let guidance = error
            .context
            .as_ref()
            .and_then(|context| context.version.as_ref())
            .map(|conflict| conflict.guidance);
        assert!(guidance.is_some());
    }

    #[test]
    fn decode_ignores_unknown_top_level_fields() {
        // A newer peer adds envelope fields; the older peer must ignore them.
        let request = Request::Snapshot;
        let mut envelope = Envelope::request(3, &request).expect("envelope");
        envelope.protocol_version = ProtocolVersion::new(1, 0);
        let mut raw = serde_json::to_value(&envelope).expect("value");
        raw["future"] = serde_json::json!({"x":1});
        raw["task_id"] = serde_json::json!("t-1");
        let back: Envelope = serde_json::from_value(raw).expect("ignores unknown");
        assert_eq!(back.task_id.as_deref(), Some("t-1"));
        assert_eq!(back.decode().expect("decode"), Message::Request(request));
        let _ = (
            EngineInfo {
                version: "3.3.2".to_string(),
                pid: 1,
                started_at_ms: 1,
            },
            EngineLifecycle::Ready,
        );
    }
}
