//! Raw DEFLATE decompression with a hard output limit.
//!
//! ZIP entries with compression method 8 carry raw DEFLATE data (no zlib or
//! gzip wrapper). This module wraps `miniz_oxide`'s bounded decoder so the ZIP
//! reader gets a small error enum with an explicit "too large" signal instead
//! of leaking decoder status codes.

use miniz_oxide::inflate::{decompress_to_vec_with_limit, TINFLStatus};

/// Failure modes of [`inflate_raw`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InflateError {
    /// The stream decompresses to more than the caller's limit.
    TooLarge,
    /// The stream is not valid raw DEFLATE data (including truncated input).
    Invalid(String),
}

impl std::fmt::Display for InflateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge => f.write_str("deflate stream exceeds the output limit"),
            Self::Invalid(detail) => write!(f, "invalid deflate stream: {detail}"),
        }
    }
}

/// Inflate a raw DEFLATE stream, refusing to produce more than `max_out` bytes.
///
/// `input` must not contain a zlib or gzip wrapper (ZIP method 8 uses raw
/// DEFLATE). Streams that expand past `max_out` fail with
/// [`InflateError::TooLarge`] as soon as the decoder needs more output than the
/// limit; malformed or truncated streams fail with [`InflateError::Invalid`].
pub(crate) fn inflate_raw(input: &[u8], max_out: usize) -> Result<Vec<u8>, InflateError> {
    decompress_to_vec_with_limit(input, max_out).map_err(|error| match error.status {
        TINFLStatus::HasMoreOutput => InflateError::TooLarge,
        status => InflateError::Invalid(format!("deflate decoder status {status:?}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use miniz_oxide::deflate::compress_to_vec;

    #[test]
    fn round_trips_raw_deflate_data() {
        let data = b"hello raw deflate hello raw deflate hello raw deflate";
        let compressed = compress_to_vec(data, 6);
        let inflated = inflate_raw(&compressed, 1024).expect("valid stream");
        assert_eq!(inflated, data);
    }

    #[test]
    fn empty_payload_round_trips() {
        let compressed = compress_to_vec(b"", 6);
        assert_eq!(
            inflate_raw(&compressed, 0).expect("empty stream"),
            Vec::<u8>::new()
        );
    }

    #[test]
    fn exact_limit_is_accepted_and_one_byte_less_is_too_large() {
        let data = vec![b'a'; 512];
        let compressed = compress_to_vec(&data, 6);
        assert_eq!(inflate_raw(&compressed, 512).expect("exact limit"), data);
        assert_eq!(inflate_raw(&compressed, 511), Err(InflateError::TooLarge));
        assert_eq!(inflate_raw(&compressed, 0), Err(InflateError::TooLarge));
    }

    #[test]
    fn bomb_hits_the_limit_early() {
        let data = vec![0u8; 1024 * 1024];
        let compressed = compress_to_vec(&data, 6);
        assert!(compressed.len() < 4096, "zeroes should compress tiny");
        assert_eq!(inflate_raw(&compressed, 4096), Err(InflateError::TooLarge));
    }

    #[test]
    fn garbage_and_truncated_streams_are_invalid() {
        assert!(matches!(
            inflate_raw(&[0xFF, 0xFF, 0xFF, 0xFF], 1024),
            Err(InflateError::Invalid(_))
        ));
        let compressed = compress_to_vec(b"some data to compress", 6);
        let truncated = &compressed[..compressed.len() - 3];
        assert!(matches!(
            inflate_raw(truncated, 1024),
            Err(InflateError::Invalid(_))
        ));
        assert!(matches!(
            inflate_raw(&[], 1024),
            Err(InflateError::Invalid(_))
        ));
    }

    #[test]
    fn error_display_mentions_the_problem() {
        assert!(InflateError::TooLarge.to_string().contains("limit"));
        let invalid = InflateError::Invalid("bad huffman".to_string());
        assert!(invalid.to_string().contains("bad huffman"));
    }
}
