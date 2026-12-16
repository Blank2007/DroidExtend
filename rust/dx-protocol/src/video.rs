//! DXS3/DXS2 handshake header codec.
//!
//! Wire layout (little-endian):
//!
//! ```text
//! offset  size  field
//! 0       4     magic        ASCII "DXS3" or "DXS2"
//! 4       4     width        u32
//! 8       4     height       u32
//! 12      4     fps          u32
//! 16      8     host_now_us  u64
//! 24      1     note_len     u8 (DXS3 only, 0..=255)
//! 25      n     note         UTF-8 bytes (DXS3 only, n = note_len)
//! ```
//!
//! `DXS2` ends at offset 24 and has no note (empty note, H.264). A `DXS3`
//! note is encoded from UTF-8 and then byte-truncated to [`NOTE_MAX`] bytes;
//! truncation may split a multi-byte code point, and decoding uses UTF-8
//! replacement (U+FFFD) exactly like the phone's `new String(bytes, UTF_8)`
//! and the Python reference. The handshake magic check mirrors the 2.4.9 phone:
//! only `DXS3` and `DXS2` are accepted, anything else is
//! [`ProtocolError::BadHandshake`] whose `detail` is the four raw bytes
//! decoded as latin-1 (`DXS1`, `DXS4`, `dxs3`, `DXS0`, ...).
//!
//! The codec rule for the quality note is case-sensitive: a note containing
//! `HEVC` or `x265` selects HEVC, everything else (including `DXS2` with its
//! empty note) selects H.264.

use std::fmt;

use crate::error::{ProtocolError, ProtocolResult};
use crate::{HEADER_SIZE, MAGIC_DXS2, MAGIC_DXS3, NOTE_MAX};

/// Handshake magic accepted by the phone: `DXS3` (with note) or `DXS2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderMagic {
    /// `DXS3`: fixed 24-byte header plus a 1-byte note length and note bytes.
    Dxs3,
    /// `DXS2`: 24-byte header without a note (legacy host compatibility).
    Dxs2,
}

impl HeaderMagic {
    /// Returns the four wire bytes of the magic.
    #[must_use]
    pub fn as_bytes(&self) -> &'static [u8; 4] {
        match self {
            Self::Dxs3 => MAGIC_DXS3,
            Self::Dxs2 => MAGIC_DXS2,
        }
    }

    /// Parses four wire bytes into a magic, or `None` if neither `DXS3` nor
    /// `DXS2`.
    #[must_use]
    pub fn from_bytes(bytes: &[u8; 4]) -> Option<Self> {
        if bytes == MAGIC_DXS3 {
            Some(Self::Dxs3)
        } else if bytes == MAGIC_DXS2 {
            Some(Self::Dxs2)
        } else {
            None
        }
    }
}

impl fmt::Display for HeaderMagic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dxs3 => f.write_str("DXS3"),
            Self::Dxs2 => f.write_str("DXS2"),
        }
    }
}

/// Video codec selected by the handshake note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    /// H.264 (the default, also used for `DXS2`).
    H264,
    /// HEVC/H.265, selected when the note contains `HEVC` or `x265`.
    Hevc,
}

impl Codec {
    /// Lower-case wire/report name (`"h264"` or `"hevc"`).
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::H264 => "h264",
            Self::Hevc => "hevc",
        }
    }

    /// Applies the frozen codec rule to a handshake note.
    ///
    /// The match is case-sensitive: `HEVC` (upper case) or `x265` selects
    /// [`Codec::Hevc`]; `hevc` or `X265` do not.
    #[must_use]
    pub fn from_note(note: &str) -> Self {
        if note.contains("HEVC") || note.contains("x265") {
            Self::Hevc
        } else {
            Self::H264
        }
    }
}

impl fmt::Display for Codec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Applies the frozen note-to-codec rule; see [`Codec::from_note`].
#[must_use]
pub fn codec_from_note(note: &str) -> Codec {
    Codec::from_note(note)
}

/// Decoded DXS3/DXS2 handshake header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoHeader {
    /// Magic (`DXS3` or `DXS2`).
    pub magic: HeaderMagic,
    /// Video width in pixels.
    pub width: u32,
    /// Video height in pixels.
    pub height: u32,
    /// Frame rate sent by the host.
    pub fps: u32,
    /// Host clock in microseconds at handshake time.
    pub host_now_us: u64,
    /// Quality note as given (not truncated); `DXS2` decodes to `""`.
    pub note: String,
}

impl VideoHeader {
    /// Builds a `DXS3` header carrying `note`.
    ///
    /// The note is stored verbatim; [`VideoHeader::encode`] UTF-8 encodes and
    /// byte-truncates it to [`NOTE_MAX`] bytes.
    #[must_use]
    pub fn new(width: u32, height: u32, fps: u32, host_now_us: u64, note: &str) -> Self {
        Self {
            magic: HeaderMagic::Dxs3,
            width,
            height,
            fps,
            host_now_us,
            note: note.to_string(),
        }
    }

    /// Builds a `DXS2` header (24 bytes, no note, H.264).
    #[must_use]
    pub fn dxs2(width: u32, height: u32, fps: u32, host_now_us: u64) -> Self {
        Self {
            magic: HeaderMagic::Dxs2,
            width,
            height,
            fps,
            host_now_us,
            note: String::new(),
        }
    }

    /// Encodes this header to wire bytes.
    ///
    /// For `DXS3` the note is UTF-8 encoded and truncated to at most
    /// [`NOTE_MAX`] bytes before the 1-byte length prefix; for `DXS2` the note
    /// is ignored and no note bytes are written.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let note_wire: &[u8] = match self.magic {
            HeaderMagic::Dxs3 => {
                let bytes = self.note.as_bytes();
                &bytes[..bytes.len().min(NOTE_MAX)]
            }
            HeaderMagic::Dxs2 => &[],
        };
        let mut out = Vec::with_capacity(HEADER_SIZE + 1 + note_wire.len());
        out.extend_from_slice(self.magic.as_bytes());
        out.extend_from_slice(&self.width.to_le_bytes());
        out.extend_from_slice(&self.height.to_le_bytes());
        out.extend_from_slice(&self.fps.to_le_bytes());
        out.extend_from_slice(&self.host_now_us.to_le_bytes());
        if self.magic == HeaderMagic::Dxs3 {
            // `note_wire.len() <= NOTE_MAX == 255`, so the cast is lossless.
            out.push(note_wire.len() as u8);
            out.extend_from_slice(note_wire);
        }
        out
    }

    /// Builds and encodes a `DXS3` header in one step.
    #[must_use]
    pub fn encode_header(
        width: u32,
        height: u32,
        fps: u32,
        host_now_us: u64,
        note: &str,
    ) -> Vec<u8> {
        Self::new(width, height, fps, host_now_us, note).encode()
    }

    /// Builds and encodes a `DXS2` header in one step.
    #[must_use]
    pub fn encode_header_dxs2(width: u32, height: u32, fps: u32, host_now_us: u64) -> Vec<u8> {
        Self::dxs2(width, height, fps, host_now_us).encode()
    }

    /// Decodes one handshake header from the start of `data`, returning the
    /// header and the number of bytes consumed.
    ///
    /// Extra bytes after the header are ignored here (they are the first frame
    /// header); use [`VideoHeader::decode`] to require an exact single header.
    ///
    /// Error mapping: empty input is [`ProtocolError::Eof`]; a short fixed
    /// field (magic, 24-byte header, missing `DXS3` note-length byte) is
    /// [`ProtocolError::Truncated`] (all display as `eof`); bad magic is
    /// [`ProtocolError::BadHandshake`]; a `DXS3` note shorter than its
    /// declared length is [`ProtocolError::EofException`] (Java `EOFException`).
    pub fn decode_prefix(data: &[u8]) -> ProtocolResult<(Self, usize)> {
        if data.is_empty() {
            return Err(ProtocolError::Eof);
        }
        if data.len() < 4 {
            return Err(ProtocolError::Truncated {
                needed: 4,
                got: data.len(),
            });
        }
        let magic_bytes = [data[0], data[1], data[2], data[3]];
        let Some(magic) = HeaderMagic::from_bytes(&magic_bytes) else {
            return Err(ProtocolError::BadHandshake {
                detail: latin1(&magic_bytes),
            });
        };
        if data.len() < HEADER_SIZE {
            return Err(ProtocolError::Truncated {
                needed: HEADER_SIZE,
                got: data.len(),
            });
        }
        let width = read_u32(data, 4);
        let height = read_u32(data, 8);
        let fps = read_u32(data, 12);
        let host_now_us = read_u64(data, 16);
        let (note, consumed) = match magic {
            HeaderMagic::Dxs2 => (String::new(), HEADER_SIZE),
            HeaderMagic::Dxs3 => {
                if data.len() == HEADER_SIZE {
                    return Err(ProtocolError::Truncated {
                        needed: HEADER_SIZE + 1,
                        got: HEADER_SIZE,
                    });
                }
                let note_len = usize::from(data[HEADER_SIZE]);
                let note_start = HEADER_SIZE + 1;
                let note_end = note_start + note_len;
                if data.len() < note_end {
                    return Err(ProtocolError::EofException);
                }
                let note = String::from_utf8_lossy(&data[note_start..note_end]).into_owned();
                (note, note_end)
            }
        };
        Ok((
            Self {
                magic,
                width,
                height,
                fps,
                host_now_us,
                note,
            },
            consumed,
        ))
    }

    /// Decodes exactly one handshake header; trailing bytes are rejected with
    /// [`ProtocolError::InvalidInput`].
    pub fn decode(data: &[u8]) -> ProtocolResult<Self> {
        let (header, consumed) = Self::decode_prefix(data)?;
        if consumed != data.len() {
            return Err(ProtocolError::InvalidInput(format!(
                "trailing bytes after handshake header: {} extra byte(s)",
                data.len() - consumed
            )));
        }
        Ok(header)
    }

    /// Codec selected by this header's note (`DXS2` has an empty note, so it
    /// always selects H.264).
    #[must_use]
    pub fn codec(&self) -> Codec {
        Codec::from_note(&self.note)
    }
}

/// Builds a `DXS3` header: UTF-8 note truncated to [`NOTE_MAX`] bytes.
#[must_use]
pub fn encode_header(width: u32, height: u32, fps: u32, host_now_us: u64, note: &str) -> Vec<u8> {
    VideoHeader::encode_header(width, height, fps, host_now_us, note)
}

/// Builds a `DXS2` header (24 bytes, no note).
#[must_use]
pub fn encode_header_dxs2(width: u32, height: u32, fps: u32, host_now_us: u64) -> Vec<u8> {
    VideoHeader::encode_header_dxs2(width, height, fps, host_now_us)
}

/// Decodes the four raw magic bytes as latin-1 for the `bad handshake` text.
fn latin1(bytes: &[u8; 4]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

fn read_u32(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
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
