//! The `lan1` wireless protocol: KDF, proofs, token sealing and JSON datagrams.
//!
//! Every formula here follows the LAN protocol contract (`§3`–`§4`). All keys
//! and nonces are handled as raw bytes; only the wire format uses lowercase
//! hex. Pairing is initiated by the PC: `pair_begin` asks the phone to start,
//! the phone answers `pair_begin_ok` (carrying its nonce and a ttl) or
//! `pair_begin_fail`, and the `pair_request` / `pair_ok` / `pair_fail`
//! exchange follows. `announce` only advertises the phone and never carries
//! pairing state. Nothing in this module logs its inputs, because pairing
//! codes and tokens pass through it.
//!
//! Once a phone is paired, the PC can ask it to dial in with `connect_req`
//! (unicast to the announce endpoint, like `pair_begin`). It carries the PC
//! identity only and never any pairing state or token.

use dx_core::crypto::{hex_decode, hex_encode, hmac_sha256};
use dx_core::serde_json::{self, Map, Value};

/// Protocol tag carried in the `dx` field of every datagram.
pub const PROTOCOL_TAG: &str = "lan1";
/// Maximum accepted datagram size in bytes; longer datagrams are dropped.
pub const MAX_DATAGRAM: usize = 1024;
/// Length of a pairing nonce in bytes (32 hex characters on the wire).
pub const NONCE_LEN: usize = 16;
/// Length of a pairing token / SHA-256 output in bytes.
pub const TOKEN_LEN: usize = 32;

/// HMAC key of the first KDF step.
const KDF_ROOT_KEY: &[u8] = b"DroidExtend LAN pair v1";
/// HMAC data of the stretching loop.
const KDF_ITERATE: &[u8] = b"dx-lan1-kdf";
/// Number of stretching iterations applied to the root key.
const KDF_ITERATIONS: usize = 4096;
/// Domain label of the phone-bound `pair_request` proof.
const PROOF_REQUEST_LABEL: &[u8] = b"dx-lan1 proof|";
/// Domain label of the token keystream.
const KEYSTREAM_LABEL: &[u8] = b"dx-lan1 token|";
/// Domain label of the phone-bound `pair_ok` proof.
const PROOF_OK_LABEL: &[u8] = b"dx-lan1 ok|";
/// Domain label of the `forget_request` proof.
const FORGET_LABEL: &[u8] = b"dx-lan1 forget|";

/// First KDF step: `K0 = HMAC_SHA256("DroidExtend LAN pair v1", code | "|" | phone_nonce | pc_nonce)`.
///
/// `code` is the six-digit pairing code exactly as displayed (ASCII digits,
/// no separators); the two nonces are the raw 16-byte values.
#[must_use]
pub fn derive_root_key(
    code: &str,
    phone_nonce: &[u8; NONCE_LEN],
    pc_nonce: &[u8; NONCE_LEN],
) -> [u8; 32] {
    let code = code.as_bytes();
    let mut data = Vec::with_capacity(code.len() + 1 + NONCE_LEN * 2);
    data.extend_from_slice(code);
    data.push(b'|');
    data.extend_from_slice(phone_nonce);
    data.extend_from_slice(pc_nonce);
    hmac_sha256(KDF_ROOT_KEY, &data)
}

/// Stretching step: `K = HMAC_SHA256(K, "dx-lan1-kdf")` repeated 4096 times.
#[must_use]
pub fn stretch_key(root: &[u8; 32]) -> [u8; 32] {
    let mut key = *root;
    for _ in 0..KDF_ITERATIONS {
        key = hmac_sha256(&key, KDF_ITERATE);
    }
    key
}

/// Full contract KDF: [`derive_root_key`] followed by [`stretch_key`].
#[must_use]
pub fn derive_session_key(
    code: &str,
    phone_nonce: &[u8; NONCE_LEN],
    pc_nonce: &[u8; NONCE_LEN],
) -> [u8; 32] {
    stretch_key(&derive_root_key(code, phone_nonce, pc_nonce))
}

/// Proof sent by the PC in `pair_request`:
/// `HMAC_SHA256(K, "dx-lan1 proof|" | pc_id | "|" | hex_lower(pc_nonce))`.
#[must_use]
pub fn pair_request_proof(key: &[u8; 32], pc_id: &str, pc_nonce: &[u8; NONCE_LEN]) -> [u8; 32] {
    let mut data = Vec::with_capacity(PROOF_REQUEST_LABEL.len() + pc_id.len() + 1 + NONCE_LEN * 2);
    data.extend_from_slice(PROOF_REQUEST_LABEL);
    data.extend_from_slice(pc_id.as_bytes());
    data.push(b'|');
    data.extend_from_slice(hex_encode(pc_nonce).as_bytes());
    hmac_sha256(key, &data)
}

/// Token keystream: `HMAC_SHA256(K, "dx-lan1 token|" | hex_lower(pc_nonce) | "|" | hex_lower(phone_nonce))`.
#[must_use]
pub fn token_keystream(
    key: &[u8; 32],
    pc_nonce: &[u8; NONCE_LEN],
    phone_nonce: &[u8; NONCE_LEN],
) -> [u8; 32] {
    let mut data = Vec::with_capacity(KEYSTREAM_LABEL.len() + NONCE_LEN * 4 + 1);
    data.extend_from_slice(KEYSTREAM_LABEL);
    data.extend_from_slice(hex_encode(pc_nonce).as_bytes());
    data.push(b'|');
    data.extend_from_slice(hex_encode(phone_nonce).as_bytes());
    hmac_sha256(key, &data)
}

/// Seal (or unseal) the token: `sealed = token XOR keystream`.
///
/// The operation is its own inverse: the phone XORs the received `sealed`
/// value with the same keystream to recover the token.
#[must_use]
pub fn seal_token(token: &[u8; 32], keystream: &[u8; 32]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for index in 0..32 {
        out[index] = token[index] ^ keystream[index];
    }
    out
}

/// Unseal a token: identical to [`seal_token`] (XOR with the keystream).
#[must_use]
pub fn unseal_token(sealed: &[u8; 32], keystream: &[u8; 32]) -> [u8; 32] {
    seal_token(sealed, keystream)
}

/// Proof sent by the phone in `pair_ok`:
/// `HMAC_SHA256(K, "dx-lan1 ok|" | pc_id | "|" | hex_lower(pc_nonce) | "|" | hex_lower(phone_nonce))`.
///
/// The PC recomputes this value and compares it with the received proof in
/// constant time before it persists the token.
#[must_use]
pub fn pair_ok_proof(
    key: &[u8; 32],
    pc_id: &str,
    pc_nonce: &[u8; NONCE_LEN],
    phone_nonce: &[u8; NONCE_LEN],
) -> [u8; 32] {
    let mut data = Vec::with_capacity(PROOF_OK_LABEL.len() + pc_id.len() + 1 + NONCE_LEN * 4 + 1);
    data.extend_from_slice(PROOF_OK_LABEL);
    data.extend_from_slice(pc_id.as_bytes());
    data.push(b'|');
    data.extend_from_slice(hex_encode(pc_nonce).as_bytes());
    data.push(b'|');
    data.extend_from_slice(hex_encode(phone_nonce).as_bytes());
    hmac_sha256(key, &data)
}

/// Proof sent by the PC in `forget_request`:
/// `HMAC_SHA256(token, "dx-lan1 forget|" | hex_lower(nonce))`.
///
/// The HMAC message carries the 32-character lowercase hex form of the nonce
/// exactly as it appears in the datagram's `nonce` field.
#[must_use]
pub fn forget_proof(token: &[u8], nonce: &[u8; NONCE_LEN]) -> [u8; 32] {
    let mut data = Vec::with_capacity(FORGET_LABEL.len() + NONCE_LEN * 2);
    data.extend_from_slice(FORGET_LABEL);
    data.extend_from_slice(hex_encode(nonce).as_bytes());
    hmac_sha256(token, &data)
}

/// Parse a 32-character hex nonce into its 16 raw bytes.
pub(crate) fn parse_nonce_hex(text: &str) -> Option<[u8; NONCE_LEN]> {
    let bytes = hex_decode(text)?;
    let mut out = [0u8; NONCE_LEN];
    if bytes.len() != NONCE_LEN {
        return None;
    }
    out.copy_from_slice(&bytes);
    Some(out)
}

/// Decoded `announce` from a phone.
///
/// Pairing state is not part of `announce`: any legacy `pair` / `nonce`
/// fields are ignored by the parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Announce {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) version: String,
}

/// A datagram that passed framing and `dx`/`type` validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LanMessage {
    Announce(Announce),
    /// `connect_req`: the PC asks the phone to start connecting to it.
    ConnectReq(ConnectReq),
    /// `pair_begin_ok`: the phone accepted the PC's `pair_begin`.
    ///
    /// `ttl` is the phone's requested pairing-session lifetime in seconds;
    /// `None` when the field is absent or not an unsigned integer.
    PairBeginOk {
        id: String,
        nonce: String,
        ttl: Option<u64>,
    },
    /// `pair_begin_fail`: the phone refused to start pairing.
    PairBeginFail {
        id: String,
        reason: String,
    },
    PairOk {
        id: String,
        name: String,
        pc_nonce: String,
        phone_nonce: String,
        proof: String,
    },
    PairFail {
        id: String,
        pc_nonce: String,
        phone_nonce: String,
        reason: String,
    },
    /// A well-formed `lan1` message of a type this side does not handle
    /// (including `ack`, `pair_request`, `forget_request`, `forget_ok`).
    Other(String),
}

/// Decoded `connect_req` from a PC.
///
/// `pc_id` is the PC that wants the phone to connect. Newer senders put it in
/// `pc_id`; `id` is accepted as a fallback for older datagrams.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConnectReq {
    pub(crate) pc_id: String,
    pub(crate) name: String,
    pub(crate) version: String,
}

/// Trim surrounding whitespace and require a non-empty string up to `max` bytes.
fn text_field(object: &Map<String, Value>, key: &str, max: usize) -> Option<String> {
    let value = object.get(key)?.as_str()?.trim();
    if value.is_empty() || value.len() > max {
        return None;
    }
    Some(value.to_string())
}

/// Optional string field; missing or non-string values yield `None`.
fn optional_text(object: &Map<String, Value>, key: &str, max: usize) -> Option<String> {
    let value = object.get(key)?.as_str()?.trim();
    if value.len() > max {
        return None;
    }
    Some(value.to_string())
}

/// Validate the framing (non-empty, at most [`MAX_DATAGRAM`] bytes, UTF-8
/// JSON object, `dx == "lan1"`, string `type`) and decode the message.
///
/// Returns `None` for anything that must be dropped: empty datagrams,
/// oversized datagrams, invalid UTF-8 or JSON, wrong `dx` tag, missing or
/// non-string fields of a message this side acts on.
pub(crate) fn parse_datagram(data: &[u8]) -> Option<LanMessage> {
    if data.is_empty() || data.len() > MAX_DATAGRAM {
        return None;
    }
    let text = std::str::from_utf8(data).ok()?.trim();
    if text.is_empty() {
        return None;
    }
    let value: Value = serde_json::from_str(text).ok()?;
    let object = value.as_object()?;
    if object.get("dx")?.as_str()? != PROTOCOL_TAG {
        return None;
    }
    let kind = object.get("type")?.as_str()?;
    match kind {
        "announce" => {
            let id = text_field(object, "id", 128)?;
            let name = optional_text(object, "name", 512).unwrap_or_default();
            let version = optional_text(object, "ver", 64).unwrap_or_default();
            Some(LanMessage::Announce(Announce { id, name, version }))
        }
        "connect_req" => Some(LanMessage::ConnectReq(ConnectReq {
            pc_id: text_field(object, "pc_id", 128).or_else(|| text_field(object, "id", 128))?,
            name: optional_text(object, "name", 512).unwrap_or_default(),
            version: optional_text(object, "ver", 64).unwrap_or_default(),
        })),
        "pair_begin_ok" => Some(LanMessage::PairBeginOk {
            id: text_field(object, "id", 128)?,
            nonce: text_field(object, "nonce", 64)?,
            ttl: object.get("ttl").and_then(Value::as_u64),
        }),
        "pair_begin_fail" => Some(LanMessage::PairBeginFail {
            id: text_field(object, "id", 128)?,
            reason: optional_text(object, "reason", 64).unwrap_or_default(),
        }),
        "pair_ok" => Some(LanMessage::PairOk {
            id: text_field(object, "id", 128)?,
            name: optional_text(object, "name", 512).unwrap_or_default(),
            pc_nonce: text_field(object, "pc_nonce", 64)?,
            phone_nonce: text_field(object, "phone_nonce", 64)?,
            proof: text_field(object, "proof", 256)?,
        }),
        "pair_fail" => Some(LanMessage::PairFail {
            id: text_field(object, "id", 128)?,
            pc_nonce: text_field(object, "pc_nonce", 64)?,
            phone_nonce: text_field(object, "phone_nonce", 64)?,
            reason: optional_text(object, "reason", 64).unwrap_or_default(),
        }),
        other => Some(LanMessage::Other(other.to_string())),
    }
}

/// Build the `ack` that answers an `announce` on the source address.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_ack(
    pc_id: &str,
    pc_name: &str,
    version: &str,
    lan_port: u16,
    host_port: u16,
    touch_port: u16,
) -> String {
    let value = serde_json::json!({
        "dx": PROTOCOL_TAG,
        "type": "ack",
        "id": pc_id,
        "name": pc_name,
        "ver": version,
        "port": lan_port,
        "host_port": host_port,
        "touch_port": touch_port,
    });
    value.to_string()
}

/// Build a `pair_begin` datagram (PC → phone, unicast to the announce source).
///
/// The message only identifies the PC: `dx`, `type`, `id`, `name` and `ver`.
/// It carries no nonce and no code; the phone answers with `pair_begin_ok`
/// (its nonce and a ttl) or `pair_begin_fail`.
pub(crate) fn build_pair_begin(pc_id: &str, pc_name: &str, version: &str) -> String {
    let value = serde_json::json!({
        "dx": PROTOCOL_TAG,
        "type": "pair_begin",
        "id": pc_id,
        "name": pc_name,
        "ver": version,
    });
    value.to_string()
}

/// Build a `connect_req` datagram (PC → phone, unicast to the announce source).
///
/// The message only identifies the PC: `dx`, `type`, `id`, `pc_id`, `name`
/// and `ver`. `id` and `pc_id` carry the same value; `pc_id` is the primary
/// field. The phone is expected to answer by dialling the PC's video port
/// with its saved token; there is no UDP reply.
pub(crate) fn build_connect_req(pc_id: &str, pc_name: &str, version: &str) -> String {
    let value = serde_json::json!({
        "dx": PROTOCOL_TAG,
        "type": "connect_req",
        "id": pc_id,
        "pc_id": pc_id,
        "name": pc_name,
        "ver": version,
    });
    value.to_string()
}

/// Build a `pair_request` datagram.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_pair_request(
    pc_id: &str,
    pc_name: &str,
    version: &str,
    pc_nonce_hex: &str,
    phone_nonce_hex: &str,
    proof_hex: &str,
    sealed_hex: &str,
    lan_port: u16,
    host_port: u16,
    touch_port: u16,
) -> String {
    let value = serde_json::json!({
        "dx": PROTOCOL_TAG,
        "type": "pair_request",
        "id": pc_id,
        "name": pc_name,
        "ver": version,
        "pc_nonce": pc_nonce_hex,
        "phone_nonce": phone_nonce_hex,
        "proof": proof_hex,
        "sealed": sealed_hex,
        "port": lan_port,
        "host_port": host_port,
        "touch_port": touch_port,
    });
    value.to_string()
}

/// Build a `forget_request` datagram.
pub(crate) fn build_forget_request(pc_id: &str, nonce_hex: &str, proof_hex: &str) -> String {
    let value = serde_json::json!({
        "dx": PROTOCOL_TAG,
        "type": "forget_request",
        "id": pc_id,
        "nonce": nonce_hex,
        "proof": proof_hex,
    });
    value.to_string()
}
