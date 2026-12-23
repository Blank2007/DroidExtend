//! Length-prefixed JSON framing: `u32` little-endian length + UTF-8 JSON envelope.
//!
//! The reader handles partial reads, interrupted syscalls, clean EOF at a frame
//! boundary, mid-frame EOF, zero-length frames and oversized length prefixes.
//! Only the declared prefix is trusted; a frame larger than `max_frame_bytes`
//! is rejected before its payload is read or allocated.

use std::io::{self, Read, Write};

use dx_engine_protocol::Envelope;

use crate::error::IpcError;

/// Size of the little-endian `u32` length prefix.
pub const LENGTH_PREFIX_BYTES: usize = 4;

/// Encodes one envelope as a length-prefixed frame.
///
/// Returns [`IpcError::FrameTooLarge`] when the serialized envelope exceeds
/// `max_frame_bytes`; nothing is written by this function.
pub fn encode_envelope(envelope: &Envelope, max_frame_bytes: usize) -> Result<Vec<u8>, IpcError> {
    let payload = serde_json::to_vec(envelope)
        .map_err(|error| IpcError::InvalidFrame(format!("serialize envelope: {error}")))?;
    if payload.len() > max_frame_bytes {
        return Err(IpcError::FrameTooLarge {
            len: payload.len(),
            max: max_frame_bytes,
        });
    }
    let mut frame = Vec::with_capacity(LENGTH_PREFIX_BYTES + payload.len());
    frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    frame.extend_from_slice(&payload);
    Ok(frame)
}

/// Writes one envelope as a complete frame, handling partial writes.
///
/// Returns the number of bytes written (prefix included). A failure while
/// writing leaves the stream unusable; the caller must close the connection.
pub fn write_envelope<W: Write>(
    writer: &mut W,
    envelope: &Envelope,
    max_frame_bytes: usize,
) -> Result<usize, IpcError> {
    let frame = encode_envelope(envelope, max_frame_bytes)?;
    writer
        .write_all(&frame)
        .map_err(|error| map_io("write frame", error))?;
    Ok(frame.len())
}

/// Maps an OS error to an IPC error, treating closed-pipe conditions as a
/// disconnect so callers can distinguish them from real I/O failures.
pub(crate) fn map_io(context: &'static str, error: io::Error) -> IpcError {
    if is_disconnect_error(&error) {
        return IpcError::Disconnected;
    }
    IpcError::Io {
        context,
        message: error.to_string(),
    }
}

/// Whether an OS error means the peer/handle is gone.
pub(crate) fn is_disconnect_error(error: &io::Error) -> bool {
    if let Some(code) = error.raw_os_error() {
        // ERROR_BROKEN_PIPE, ERROR_NO_DATA, ERROR_PIPE_NOT_CONNECTED,
        // ERROR_OPERATION_ABORTED, ERROR_INVALID_HANDLE.
        if matches!(code, 109 | 232 | 233 | 995 | 6) {
            return true;
        }
    }
    matches!(
        error.kind(),
        io::ErrorKind::BrokenPipe
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::UnexpectedEof
            | io::ErrorKind::NotConnected
            | io::ErrorKind::WriteZero
    )
}

/// Stateful reader decoding length-prefixed frames from a byte stream.
#[derive(Debug)]
pub struct FrameReader<R: Read> {
    reader: R,
    max_frame_bytes: usize,
    frames: u64,
    bytes: u64,
}

impl<R: Read> FrameReader<R> {
    /// Creates a reader accepting payloads up to `max_frame_bytes`.
    pub fn new(reader: R, max_frame_bytes: usize) -> Self {
        Self {
            reader,
            max_frame_bytes,
            frames: 0,
            bytes: 0,
        }
    }

    /// Reads the next envelope.
    ///
    /// - `Ok(None)`: clean EOF at a frame boundary (peer closed the pipe).
    /// - `Err(Disconnected)`: EOF in the middle of a frame.
    /// - `Err(FrameTooLarge { .. })`: the announced payload exceeds the limit;
    ///   the payload is not read and the connection must be closed.
    /// - `Err(InvalidFrame(..))` / `Err(Protocol(..))`: malformed frame.
    pub fn read_envelope(&mut self) -> Result<Option<Envelope>, IpcError> {
        let mut prefix = [0u8; LENGTH_PREFIX_BYTES];
        if !self.read_full(&mut prefix, "read frame prefix")? {
            return Ok(None);
        }
        let len = u32::from_le_bytes(prefix) as usize;
        if len == 0 {
            return Err(IpcError::InvalidFrame(
                "frame length prefix is zero".to_string(),
            ));
        }
        if len > self.max_frame_bytes {
            return Err(IpcError::FrameTooLarge {
                len,
                max: self.max_frame_bytes,
            });
        }
        let mut payload = vec![0u8; len];
        if !self.read_full(&mut payload, "read frame payload")? {
            return Err(IpcError::Disconnected);
        }
        let envelope: Envelope = serde_json::from_slice(&payload).map_err(|error| {
            IpcError::InvalidFrame(format!("frame is not a valid envelope: {error}"))
        })?;
        envelope.validate().map_err(IpcError::Protocol)?;
        self.frames += 1;
        self.bytes += (LENGTH_PREFIX_BYTES + len) as u64;
        Ok(Some(envelope))
    }

    /// Reads exactly `buf.len()` bytes; returns `Ok(false)` only when EOF
    /// occurs before the first byte of `buf`.
    fn read_full(&mut self, buf: &mut [u8], context: &'static str) -> Result<bool, IpcError> {
        let mut filled = 0;
        while filled < buf.len() {
            match self.reader.read(&mut buf[filled..]) {
                Ok(0) => {
                    if filled == 0 {
                        return Ok(false);
                    }
                    return Err(IpcError::Disconnected);
                }
                Ok(n) => filled += n,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(map_io(context, error)),
            }
        }
        Ok(true)
    }

    /// Number of complete frames read so far.
    #[must_use]
    pub fn frames_read(&self) -> u64 {
        self.frames
    }

    /// Total frame bytes (prefix included) read so far.
    #[must_use]
    pub fn bytes_read(&self) -> u64 {
        self.bytes
    }

    /// Returns the underlying reader.
    pub fn into_inner(self) -> R {
        self.reader
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dx_engine_protocol::{Envelope, MessageKind};
    use std::collections::VecDeque;
    use std::io::{self, Read, Write};

    fn sample_request() -> Envelope {
        Envelope::request(5, &dx_engine_protocol::Request::Snapshot).expect("envelope")
    }

    /// Reader that yields at most `chunk` bytes per call.
    struct ChunkReader {
        data: VecDeque<u8>,
        chunk: usize,
        interrupt_once: bool,
    }

    impl ChunkReader {
        fn new(data: Vec<u8>, chunk: usize) -> Self {
            Self {
                data: data.into(),
                chunk,
                interrupt_once: false,
            }
        }
    }

    impl Read for ChunkReader {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.interrupt_once {
                self.interrupt_once = false;
                return Err(io::Error::new(io::ErrorKind::Interrupted, "interrupted"));
            }
            let n = self.chunk.min(buf.len()).min(self.data.len());
            for slot in buf.iter_mut().take(n) {
                *slot = self.data.pop_front().expect("byte available");
            }
            Ok(n)
        }
    }

    /// Writer that accepts a single byte per call.
    struct DripWriter {
        out: Vec<u8>,
    }

    impl Write for DripWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if buf.is_empty() {
                return Ok(0);
            }
            self.out.push(buf[0]);
            Ok(1)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn round_trip_with_length_prefix() {
        let envelope = sample_request();
        let frame = encode_envelope(&envelope, 8 * 1024 * 1024).expect("encode");
        let announced = u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]) as usize;
        assert_eq!(announced, frame.len() - LENGTH_PREFIX_BYTES);
        let mut reader = FrameReader::new(&frame[..], 8 * 1024 * 1024);
        assert_eq!(
            reader.read_envelope().expect("read").as_ref(),
            Some(&envelope)
        );
        assert_eq!(reader.frames_read(), 1);
        assert_eq!(reader.bytes_read(), frame.len() as u64);
        assert!(reader.read_envelope().expect("clean eof").is_none());
    }

    #[test]
    fn partial_reads_and_interrupts_are_reassembled() {
        let first = sample_request();
        let second = Envelope::response(
            9,
            &dx_engine_protocol::Response::ok(dx_engine_protocol::ResponseData::Done),
        )
        .expect("response");
        let mut bytes = encode_envelope(&first, 4096).expect("encode first");
        bytes.extend(encode_envelope(&second, 4096).expect("encode second"));
        let mut reader = FrameReader::new(ChunkReader::new(bytes, 1), 4096);
        assert_eq!(
            reader.read_envelope().expect("first").as_ref(),
            Some(&first)
        );
        assert_eq!(
            reader.read_envelope().expect("second").as_ref(),
            Some(&second)
        );
        assert!(reader.read_envelope().expect("eof").is_none());
        assert_eq!(reader.frames_read(), 2);

        let frame = encode_envelope(&first, 4096).expect("encode");
        let mut chunked = ChunkReader::new(frame, 3);
        chunked.interrupt_once = true;
        let mut reader = FrameReader::new(chunked, 4096);
        assert_eq!(
            reader.read_envelope().expect("reassembled").as_ref(),
            Some(&first)
        );
    }

    #[test]
    fn partial_writes_are_retried_until_complete() {
        let envelope = sample_request();
        let expected = encode_envelope(&envelope, 4096).expect("encode");
        let mut writer = DripWriter { out: Vec::new() };
        let written = write_envelope(&mut writer, &envelope, 4096).expect("write");
        assert_eq!(written, expected.len());
        assert_eq!(writer.out, expected);
    }

    #[test]
    fn truncated_frame_and_bad_prefix_are_rejected() {
        let frame = encode_envelope(&sample_request(), 4096).expect("encode");
        // Cut two bytes off the payload: EOF mid-frame.
        let mut reader = FrameReader::new(&frame[..frame.len() - 2], 4096);
        assert!(matches!(
            reader.read_envelope(),
            Err(IpcError::Disconnected)
        ));
        // EOF inside the length prefix.
        let mut reader = FrameReader::new(&frame[..2], 4096);
        assert!(matches!(
            reader.read_envelope(),
            Err(IpcError::Disconnected)
        ));
        // Zero-length frame.
        let zero = 0u32.to_le_bytes();
        let mut reader = FrameReader::new(&zero[..], 4096);
        assert!(matches!(
            reader.read_envelope(),
            Err(IpcError::InvalidFrame(_))
        ));
        // Invalid JSON payload.
        let raw = b"not json";
        let mut bad = (raw.len() as u32).to_le_bytes().to_vec();
        bad.extend_from_slice(raw);
        let mut reader = FrameReader::new(&bad[..], 4096);
        assert!(matches!(
            reader.read_envelope(),
            Err(IpcError::InvalidFrame(_))
        ));
    }

    #[test]
    fn oversized_frame_is_rejected_before_payload_is_read() {
        // Prefix announces 1000 bytes, limit is 100, no payload follows.
        let prefix = 1000u32.to_le_bytes();
        let mut reader = FrameReader::new(&prefix[..], 100);
        assert!(matches!(
            reader.read_envelope(),
            Err(IpcError::FrameTooLarge {
                len: 1000,
                max: 100
            })
        ));
        // Encoding an oversized payload is refused too.
        let error = encode_envelope(&sample_request(), 4).expect_err("too large");
        assert!(matches!(error, IpcError::FrameTooLarge { max: 4, .. }));
    }

    #[test]
    fn invalid_envelope_is_a_protocol_error() {
        let mut envelope = sample_request();
        envelope.kind = MessageKind::Event;
        let frame = encode_envelope(&envelope, 4096).expect("encode");
        let mut reader = FrameReader::new(&frame[..], 4096);
        assert!(matches!(reader.read_envelope(), Err(IpcError::Protocol(_))));
    }
}
