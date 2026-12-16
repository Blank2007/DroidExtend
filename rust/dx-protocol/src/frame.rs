//! Video frame header and stream codec.
//!
//! After a [`VideoHeader`](crate::video::VideoHeader) the stream is an
//! unlimited sequence of frames. Each frame is a 12-byte little-endian header
//! `<IQ>` (payload length, host timestamp in microseconds) followed by exactly
//! `len` payload bytes (Annex-B access unit).
//!
//! The phone reads the 4 length bytes as a signed 32-bit integer and rejects
//! anything outside `1..=MAX_UNIT` with `bad frame length <n>` *before* reading
//! the 8 timestamp bytes; `0xFFFFFFFF` is therefore `-1` and `0x80000000` is
//! `-2147483648`. EOF at a frame boundary is `eof`; a missing timestamp is
//! `eof`; a missing payload is the Java `EOFException` (see
//! [`ProtocolError::EofException`]).
//!
//! The host send path validates `1 <= len <= MAX_UNIT`
//! ([`encode_frame`], [`validate_frame_length`]); [`encode_frame_header`] and
//! [`FrameHeader::encode`] pack any `u32` length unchanged so that bad-header
//! vectors can be reproduced byte for byte.
//!
//! Note on [`decode_stream`]: the contract comment once said an empty input
//! returns an empty vector, but the authoritative `ref_decode_stream` in
//! `tests/test_protocol_vectors.py` and the `empty-stream` bad-stream vector
//! both require `eof`. The implementation follows the vectors/reference: an
//! empty input, or a handshake followed by zero frames, returns
//! [`ProtocolError::Eof`] (`Display`: `eof`).

use crate::error::{ProtocolError, ProtocolResult};
use crate::video::VideoHeader;
use crate::{FRAME_HEADER_SIZE, MAX_UNIT};

/// Decoded frame header (`<IQ>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameHeader {
    /// Payload length in bytes (`1..=MAX_UNIT` on the wire).
    pub len: u32,
    /// Host timestamp in microseconds.
    pub stamp_us: u64,
}

impl FrameHeader {
    /// Builds a frame header; the length is not validated here (encoded as
    /// given, like the host' raw `put` format).
    #[must_use]
    pub fn new(len: u32, stamp_us: u64) -> Self {
        Self { len, stamp_us }
    }

    /// Encodes the header to its 12 wire bytes.
    #[must_use]
    pub fn encode(&self) -> [u8; FRAME_HEADER_SIZE] {
        encode_frame_header(self.len, self.stamp_us)
    }

    /// Decodes a frame header from the first 12 bytes of `bytes`.
    ///
    /// The 4 length bytes are read as a signed `i32` and validated first:
    /// `len <= 0` or `len > MAX_UNIT` returns
    /// [`ProtocolError::BadFrameLength`] without requiring the timestamp bytes.
    /// Otherwise 8 timestamp bytes are required; a short input is
    /// [`ProtocolError::Eof`] (empty) or [`ProtocolError::Truncated`] (both
    /// display as `eof`). Extra bytes after the 12-byte header are ignored.
    pub fn decode(bytes: &[u8]) -> ProtocolResult<Self> {
        if bytes.is_empty() {
            return Err(ProtocolError::Eof);
        }
        if bytes.len() < 4 {
            return Err(ProtocolError::Truncated {
                needed: 4,
                got: bytes.len(),
            });
        }
        let len_signed = i64::from(read_i32(bytes, 0));
        let len = validate_frame_length(len_signed)?;
        if bytes.len() < FRAME_HEADER_SIZE {
            return Err(ProtocolError::Truncated {
                needed: FRAME_HEADER_SIZE,
                got: bytes.len(),
            });
        }
        let stamp_us = read_u64(bytes, 4);
        Ok(Self { len, stamp_us })
    }
}

/// Validates a frame length as the phone reads it (signed `i32` widened to
/// `i64`): values outside `1..=MAX_UNIT` yield
/// [`ProtocolError::BadFrameLength`] carrying the signed value.
pub fn validate_frame_length(len: i64) -> ProtocolResult<u32> {
    let max_unit = i64::try_from(MAX_UNIT).unwrap_or(i64::MAX);
    if len <= 0 || len > max_unit {
        return Err(ProtocolError::BadFrameLength(len));
    }
    u32::try_from(len).map_err(|_| ProtocolError::BadFrameLength(len))
}

/// Encodes a frame header `<IQ>` without validating `len`.
#[must_use]
pub fn encode_frame_header(len: u32, stamp_us: u64) -> [u8; FRAME_HEADER_SIZE] {
    let mut out = [0_u8; FRAME_HEADER_SIZE];
    out[..4].copy_from_slice(&len.to_le_bytes());
    out[4..].copy_from_slice(&stamp_us.to_le_bytes());
    out
}

/// A decoded frame payload and its host timestamp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedFrame {
    /// Annex-B payload bytes (`len` bytes).
    pub payload: Vec<u8>,
    /// Host timestamp in microseconds.
    pub stamp_us: u64,
}

/// Encodes one frame: validates `1 <= payload.len() <= MAX_UNIT`, then writes
/// the 12-byte header and payload.
pub fn encode_frame(payload: &[u8], stamp_us: u64) -> ProtocolResult<Vec<u8>> {
    let len_i64 = i64::try_from(payload.len()).unwrap_or(i64::MAX);
    let len = validate_frame_length(len_i64)?;
    let mut out = Vec::with_capacity(FRAME_HEADER_SIZE + payload.len());
    out.extend_from_slice(&encode_frame_header(len, stamp_us));
    out.extend_from_slice(payload);
    Ok(out)
}

/// Decodes a complete handshake + frame stream, mirroring `ref_decode_stream`.
///
/// The input must start with a valid `DXS3`/`DXS2` handshake (see
/// [`VideoHeader::decode_prefix`]) followed by at least one frame; a header
/// with zero frames returns [`ProtocolError::Eof`], matching the phone's
/// `eof` when the first frame length cannot be read. Frame length, timestamp
/// and payload errors are classified exactly like the phone: signed length
/// validation before the timestamp, `eof` for a missing length/timestamp and
/// `EOFException` for a truncated payload.
pub fn decode_stream(data: &[u8]) -> ProtocolResult<Vec<DecodedFrame>> {
    let (_header, mut pos) = VideoHeader::decode_prefix(data)?;
    let mut frames = Vec::new();
    while pos < data.len() {
        if data.len() - pos < 4 {
            return Err(ProtocolError::Truncated {
                needed: pos + 4,
                got: data.len(),
            });
        }
        let len = validate_frame_length(i64::from(read_i32(data, pos)))?;
        pos += 4;
        if data.len() - pos < 8 {
            return Err(ProtocolError::Truncated {
                needed: pos + 8,
                got: data.len(),
            });
        }
        let stamp_us = read_u64(data, pos);
        pos += 8;
        let payload_len = len as usize;
        if data.len() - pos < payload_len {
            return Err(ProtocolError::EofException);
        }
        let payload = data[pos..pos + payload_len].to_vec();
        pos += payload_len;
        frames.push(DecodedFrame { payload, stamp_us });
    }
    if frames.is_empty() {
        return Err(ProtocolError::Eof);
    }
    Ok(frames)
}

fn read_i32(data: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ])
}

fn read_u64(data: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
        data[offset + 4],
        data[offset + 5],
        data[offset + 6],
        data[offset + 7],
    ])
}
