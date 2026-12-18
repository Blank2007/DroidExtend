//! Annex-B access-unit splitting for H.264 and HEVC.
//!
//! This is a Rust port of the Python splitter in host/capture.py
//! (split_access_units): start codes are located by scanning for 00 00 01,
//! NAL units are classified from their headers, and a new access unit starts
//! whenever a VCL NAL with the "first slice" bit set is seen. Non-VCL NALs
//! (SPS, PPS, SEI, AUD, ...) that appear before it are kept with the picture
//! they belong to. The trailing, incomplete part of the input is returned as
//! the remainder and must be fed back with the next chunk.

use crate::types::Codec;

/// Largest incomplete remainder kept between reads (16 MiB, matching the old
/// Python cap).
pub const MAX_BUFFER_BYTES: usize = 16 * 1024 * 1024;

/// How many bytes of the tail are kept when the remainder exceeds
/// MAX_BUFFER_BYTES (1 MiB, matching the old Python cap).
pub const KEEP_TAIL_BYTES: usize = 1024 * 1024;

/// One complete access unit cut out of the Annex-B byte stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawUnit {
    /// Annex-B bytes of the access unit, starting at its first start code.
    pub data: Vec<u8>,
    /// True when the first VCL NAL unit of the access unit is an IDR/IRAP picture.
    pub keyframe: bool,
}

/// Returns the index of every Annex-B start code prefix in buf.
///
/// A three-byte prefix (00 00 01) is reported at its first zero. A four-byte
/// prefix (00 00 00 01) is reported at its leading zero_byte, so the bytes
/// after the code always begin with the NAL header. A run of zeros reports
/// a single prefix.
#[must_use]
pub fn start_codes(buf: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 2 < buf.len() {
        if buf[i] == 0 && buf[i + 1] == 0 && buf[i + 2] == 1 {
            let pos = if i > 0 && buf[i - 1] == 0 { i - 1 } else { i };
            out.push(pos);
            i += 3;
        } else {
            i += 1;
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NalInfo {
    vcl: bool,
    key: bool,
    first: bool,
}

/// Locates the NAL header byte that follows the start code at `pos`.
///
/// `start_codes` reports the leading zero of a four-byte start code, so the
/// header sits either three (00 00 01 xx) or four (00 00 00 01 xx) bytes
/// after `pos`.
fn nal_header_pos(buf: &[u8], pos: usize) -> Option<usize> {
    let p = if buf.get(pos + 2) == Some(&1) {
        pos + 3
    } else if buf.get(pos + 3) == Some(&1) {
        pos + 4
    } else {
        return None;
    };
    if p < buf.len() {
        Some(p)
    } else {
        None
    }
}

/// Classifies the NAL unit whose start code begins at `pos`.
///
/// Returns None when the bytes needed to decide (the NAL header, and for VCL
/// units the first slice-header byte) have not arrived yet.
fn nal_info(buf: &[u8], pos: usize, codec: Codec) -> Option<NalInfo> {
    let p = nal_header_pos(buf, pos)?;
    match codec {
        Codec::H264 => {
            let nal_type = buf[p] & 0x1F;
            let vcl = (1..=5).contains(&nal_type);
            if vcl && p + 1 >= buf.len() {
                return None;
            }
            let key = nal_type == 5;
            let first = vcl && (buf[p + 1] & 0x80) != 0;
            Some(NalInfo { vcl, key, first })
        }
        Codec::Hevc => {
            let nal_type = (buf[p] >> 1) & 0x3F;
            let vcl = nal_type <= 31;
            if vcl && p + 2 >= buf.len() {
                return None;
            }
            let key = (16..=21).contains(&nal_type);
            let first = vcl && (buf[p + 2] & 0x80) != 0;
            Some(NalInfo { vcl, key, first })
        }
    }
}

/// Splits buf into complete access units and returns them together with the
/// remainder that must be prepended to the next chunk.
///
/// A unit is only emitted once the next picture (a VCL NAL with its
/// first-slice flag set) or a following non-VCL NAL has been seen. When the
/// buffer ends in the middle of a picture, or before enough bytes of the last
/// start code have arrived to classify it, the whole in-progress unit is kept
/// as the remainder.
#[must_use]
pub fn split_access_units(buf: &[u8], codec: Codec) -> (Vec<RawUnit>, Vec<u8>) {
    let starts = start_codes(buf);
    if starts.len() < 2 {
        return (Vec::new(), buf.to_vec());
    }
    let mut units = Vec::new();
    let mut cur_start: Option<usize> = None;
    let mut cur_key = false;
    let mut pending: Option<usize> = None;

    for &pos in &starts[..starts.len() - 1] {
        let Some(info) = nal_info(buf, pos, codec) else {
            continue;
        };
        if info.vcl && info.first {
            if let Some(from) = cur_start {
                units.push(RawUnit {
                    data: buf[from..pos].to_vec(),
                    keyframe: cur_key,
                });
            }
            cur_start = Some(pending.take().unwrap_or(pos));
            cur_key = info.key;
        } else if cur_start.is_none() && pending.is_none() {
            pending = Some(pos);
        }
    }

    let tail = *starts
        .last()
        .expect("start_codes returned at least two positions");
    if let Some(from) = cur_start {
        // The last start code only proves a boundary when it opens a new
        // picture (a first-slice VCL) or a non-VCL unit. A continuation slice,
        // or a header that is still arriving, means the current picture may
        // continue past `tail`: keep the whole in-progress access unit.
        let boundary =
            matches!(nal_info(buf, tail, codec), Some(info) if !(info.vcl && !info.first));
        if boundary {
            units.push(RawUnit {
                data: buf[from..tail].to_vec(),
                keyframe: cur_key,
            });
            return (units, buf[tail..].to_vec());
        }
        (units, buf[from..].to_vec())
    } else {
        (units, buf[pending.unwrap_or(0)..].to_vec())
    }
}
/// Streaming Annex-B splitter: push raw chunks, receive complete access units.
#[derive(Clone, Debug)]
pub struct AnnexBSplitter {
    codec: Codec,
    buf: Vec<u8>,
}

impl AnnexBSplitter {
    /// Creates a splitter for the given codec.
    #[must_use]
    pub fn new(codec: Codec) -> Self {
        Self {
            codec,
            buf: Vec::new(),
        }
    }

    /// The codec this splitter was created for.
    #[must_use]
    pub fn codec(&self) -> Codec {
        self.codec
    }

    /// Number of buffered bytes that do not yet form a complete access unit.
    #[must_use]
    pub fn buffered(&self) -> usize {
        self.buf.len()
    }

    /// True when some bytes are buffered awaiting the next access unit.
    #[must_use]
    pub fn has_pending(&self) -> bool {
        !self.buf.is_empty()
    }

    /// Drops any buffered partial data.
    pub fn clear(&mut self) {
        self.buf.clear();
    }

    /// Appends a chunk and returns every access unit that became complete.
    ///
    /// The internal remainder is trimmed to the last KEEP_TAIL_BYTES bytes once
    /// it grows beyond MAX_BUFFER_BYTES, so a stream that never produces a
    /// boundary cannot exhaust memory.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<RawUnit> {
        if chunk.is_empty() {
            return Vec::new();
        }
        self.buf.extend_from_slice(chunk);
        let (units, remainder) = split_access_units(&self.buf, self.codec);
        self.buf = remainder;
        if self.buf.len() > MAX_BUFFER_BYTES {
            let drop = self.buf.len() - KEEP_TAIL_BYTES;
            self.buf.drain(..drop);
        }
        units
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sc4(nal: &[u8]) -> Vec<u8> {
        let mut v = vec![0, 0, 0, 1];
        v.extend_from_slice(nal);
        v
    }

    fn sc3(nal: &[u8]) -> Vec<u8> {
        let mut v = vec![0, 0, 1];
        v.extend_from_slice(nal);
        v
    }

    fn cat(parts: &[&[u8]]) -> Vec<u8> {
        let mut v = Vec::new();
        for p in parts {
            v.extend_from_slice(p);
        }
        v
    }

    // H.264 fixtures: SPS 0x67, PPS 0x68, IDR slice 0x65 (first bit set),
    // non-IDR slice 0x41 (first bit set), continuation slice 0x41 with the
    // first bit cleared.
    fn h264_sps() -> Vec<u8> {
        sc4(&[0x67, 0x42, 0x00, 0x1e, 0xab])
    }
    fn h264_pps() -> Vec<u8> {
        sc4(&[0x68, 0xce, 0x3c, 0x80])
    }
    fn h264_idr() -> Vec<u8> {
        sc4(&[0x65, 0x88, 0x84, 0x21])
    }
    fn h264_p() -> Vec<u8> {
        sc4(&[0x41, 0x9a, 0x22, 0x11])
    }
    fn h264_p_cont() -> Vec<u8> {
        sc4(&[0x41, 0x1a, 0x33, 0x44])
    }

    fn hevc_vps() -> Vec<u8> {
        sc4(&[0x40, 0x01, 0x0c])
    }
    fn hevc_sps() -> Vec<u8> {
        sc4(&[0x42, 0x01, 0x01, 0x60])
    }
    fn hevc_pps() -> Vec<u8> {
        sc4(&[0x44, 0x01, 0xc1, 0x72])
    }
    fn hevc_idr() -> Vec<u8> {
        // nal_unit_type 19 (IDR_W_RADL): (19 << 1) = 0x26.
        sc4(&[0x26, 0x01, 0xaf, 0x08])
    }
    fn hevc_p() -> Vec<u8> {
        // nal_unit_type 1 (TRAIL_R): (1 << 1) = 0x02.
        sc4(&[0x02, 0x01, 0xd0, 0x09])
    }
    fn hevc_p_cont() -> Vec<u8> {
        sc4(&[0x02, 0x01, 0x40, 0x0a])
    }

    #[test]
    fn start_codes_scans_three_and_four_byte_prefixes() {
        let buf = [0, 0, 0, 1, 0x65, 0, 0, 1, 0x41, 0, 0, 0, 0, 1, 0x09];
        assert_eq!(start_codes(&buf), vec![0, 5, 10]);
        assert!(start_codes(&[0, 0, 0, 0]).is_empty());
        assert!(start_codes(&[]).is_empty());
    }

    #[test]
    fn short_buffer_is_all_remainder() {
        for buf in [vec![], vec![0u8, 0, 1], [0, 0, 0, 1, 0x65, 1, 2].to_vec()] {
            let (units, rem) = split_access_units(&buf, Codec::H264);
            assert!(units.is_empty());
            assert_eq!(rem, buf);
        }
    }

    #[test]
    fn h264_first_au_groups_sps_pps_and_idr() {
        let mut buf = cat(&[&h264_sps(), &h264_pps(), &h264_idr(), &h264_p(), &h264_p()]);
        let (units, rem) = split_access_units(&buf, Codec::H264);
        assert_eq!(units.len(), 2);
        assert!(units[0].keyframe);
        assert!(!units[1].keyframe);
        let expected_first = cat(&[&h264_sps(), &h264_pps(), &h264_idr()]);
        assert_eq!(units[0].data, expected_first);
        assert_eq!(units[1].data, h264_p());
        assert_eq!(rem, h264_p());
        // Calling again cannot make a unit out of a single start code.
        let (more, rem2) = split_access_units(&rem, Codec::H264);
        assert!(more.is_empty());
        assert_eq!(rem2, rem);
        buf.clear();
    }

    #[test]
    fn h264_multi_slice_picture_stays_in_one_au() {
        let mut buf = cat(&[
            &h264_sps(),
            &h264_idr(),
            &h264_p(),
            &h264_p_cont(),
            &h264_p(),
        ]);
        let (units, rem) = split_access_units(&buf, Codec::H264);
        // unit0: SPS + IDR; unit1: P + continuation slice (not a new picture).
        assert_eq!(units.len(), 2);
        assert!(units[0].keyframe);
        assert!(!units[1].keyframe);
        assert_eq!(units[1].data, cat(&[&h264_p(), &h264_p_cont()]));
        assert_eq!(rem, h264_p());
        buf.clear();
    }

    #[test]
    fn h264_three_byte_start_codes_are_supported() {
        let buf = cat(&[
            &sc3(&[0x65, 0x88, 0x01]),
            &sc3(&[0x41, 0x9a, 0x02]),
            &sc3(&[0x41, 0x9a, 0x03]),
        ]);
        let (units, rem) = split_access_units(&buf, Codec::H264);
        assert_eq!(units.len(), 2);
        assert!(units[0].keyframe);
        assert_eq!(units[1].data, sc3(&[0x41, 0x9a, 0x02]));
        assert_eq!(rem, sc3(&[0x41, 0x9a, 0x03]));
    }

    #[test]
    fn h264_leading_sei_joins_the_following_idr() {
        let sei = sc4(&[0x06, 0x05, 0x01]);
        let buf = cat(&[&sei, &h264_idr(), &h264_p(), &h264_p()]);
        let (units, _rem) = split_access_units(&buf, Codec::H264);
        assert_eq!(units.len(), 2);
        assert_eq!(units[0].data, cat(&[&sei, &h264_idr()]));
        assert!(units[0].keyframe);
    }

    #[test]
    fn h264_aud_before_sps_is_part_of_the_au() {
        let aud = sc4(&[0x09, 0xf0]);
        let buf = cat(&[&aud, &h264_sps(), &h264_idr(), &h264_p(), &h264_p()]);
        let (units, _) = split_access_units(&buf, Codec::H264);
        assert_eq!(units.len(), 2);
        assert_eq!(units[0].data, cat(&[&aud, &h264_sps(), &h264_idr()]));
        assert!(units[0].keyframe);
    }

    #[test]
    fn hevc_first_au_groups_vps_sps_pps_with_irap() {
        let buf = cat(&[
            &hevc_vps(),
            &hevc_sps(),
            &hevc_pps(),
            &hevc_idr(),
            &hevc_p(),
            &hevc_p(),
        ]);
        let (units, rem) = split_access_units(&buf, Codec::Hevc);
        assert_eq!(units.len(), 2);
        assert!(units[0].keyframe);
        assert_eq!(
            units[0].data,
            cat(&[&hevc_vps(), &hevc_sps(), &hevc_pps(), &hevc_idr()])
        );
        assert!(!units[1].keyframe);
        assert_eq!(units[1].data, hevc_p());
        assert_eq!(rem, hevc_p());
    }

    #[test]
    fn hevc_multi_slice_picture_stays_in_one_au() {
        let buf = cat(&[
            &hevc_vps(),
            &hevc_idr(),
            &hevc_p(),
            &hevc_p_cont(),
            &hevc_p(),
        ]);
        let (units, _) = split_access_units(&buf, Codec::Hevc);
        assert_eq!(units.len(), 2);
        assert!(units[0].keyframe);
        assert_eq!(units[1].data, cat(&[&hevc_p(), &hevc_p_cont()]));
        assert!(!units[1].keyframe);
    }

    #[test]
    fn hevc_irap_types_16_to_21_are_keyframes() {
        for nal_type in 16u8..=21 {
            let hdr = [nal_type << 1, 0x01, 0x80, 0x00];
            let buf = cat(&[&sc4(&hdr), &hevc_p(), &hevc_p()]);
            let (units, _) = split_access_units(&buf, Codec::Hevc);
            assert_eq!(units.len(), 2);
            assert!(units[0].keyframe, "type {nal_type} must be a keyframe");
        }
        for nal_type in [0u8, 1, 9, 15, 22] {
            let hdr = [nal_type << 1, 0x01, 0x80, 0x00];
            let buf = cat(&[&sc4(&hdr), &hevc_p(), &hevc_p()]);
            let (units, _) = split_access_units(&buf, Codec::Hevc);
            assert!(!units[0].keyframe, "type {nal_type} must not be a keyframe");
        }
    }

    #[test]
    fn wrong_codec_interpretation_does_not_panic() {
        let buf = cat(&[&hevc_vps(), &hevc_idr(), &hevc_p(), &hevc_p()]);
        let (units, _) = split_access_units(&buf, Codec::H264);
        assert!(units.len() <= 2);
    }

    #[test]
    fn splitter_is_equivalent_to_one_shot_split() {
        let whole = cat(&[
            &h264_sps(),
            &h264_pps(),
            &h264_idr(),
            &h264_p(),
            &h264_p_cont(),
            &h264_p(),
            &h264_p(),
            &h264_p(),
        ]);
        let (expected, expected_rem) = split_access_units(&whole, Codec::H264);
        let mut splitter = AnnexBSplitter::new(Codec::H264);
        let mut got = Vec::new();
        for chunk in whole.chunks(3) {
            got.extend(splitter.push(chunk));
        }
        assert_eq!(got, expected);
        assert_eq!(splitter.buffered(), expected_rem.len());
        assert!(splitter.has_pending());
    }

    #[test]
    fn splitter_accepts_whole_streams_in_one_push() {
        let whole = cat(&[
            &hevc_vps(),
            &hevc_sps(),
            &hevc_pps(),
            &hevc_idr(),
            &hevc_p(),
            &hevc_p(),
        ]);
        let mut splitter = AnnexBSplitter::new(Codec::Hevc);
        let units = splitter.push(&whole);
        assert_eq!(units.len(), 2);
        assert!(units[0].keyframe);
        assert_eq!(splitter.buffered(), hevc_p().len());
        assert!(splitter.has_pending());
        let tail = splitter.push(&hevc_p());
        assert_eq!(tail.len(), 1);
        assert!(!tail[0].keyframe);
        splitter.clear();
        assert!(!splitter.has_pending());
        assert_eq!(splitter.buffered(), 0);
        assert_eq!(splitter.codec(), Codec::Hevc);
    }

    #[test]
    fn splitter_is_chunk_size_independent_for_multi_slice_pictures() {
        let whole = cat(&[
            &h264_sps(),
            &h264_pps(),
            &h264_idr(),
            &h264_p(),
            &h264_p_cont(),
            &h264_p(),
            &h264_p(),
            &h264_p(),
        ]);
        let (expected, expected_rem) = split_access_units(&whole, Codec::H264);
        for step in 1..=9 {
            let mut splitter = AnnexBSplitter::new(Codec::H264);
            let mut got = Vec::new();
            for chunk in whole.chunks(step) {
                got.extend(splitter.push(chunk));
            }
            assert_eq!(got, expected, "chunk size {step}");
            assert_eq!(
                splitter.buffered(),
                expected_rem.len(),
                "remainder at chunk size {step}"
            );
        }
    }

    #[test]
    fn incomplete_last_start_code_is_not_treated_as_a_boundary() {
        let whole = cat(&[&h264_sps(), &h264_idr(), &h264_p()]);
        let p_start = whole.len() - h264_p().len();
        // Complete four-byte start code of the last picture, but its NAL
        // header has not arrived yet: it cannot be classified, so the
        // whole picture is held back instead of being cut at the code.
        let mut splitter = AnnexBSplitter::new(Codec::H264);
        assert!(splitter.push(&whole[..p_start + 4]).is_empty());
        assert_eq!(splitter.buffered(), p_start + 4);
        let got = splitter.push(&whole[p_start + 4..]);
        assert_eq!(got.len(), 1);
        assert!(got[0].keyframe);
        assert_eq!(got[0].data, cat(&[&h264_sps(), &h264_idr()]));
        assert_eq!(splitter.buffered(), h264_p().len());
        let (units, rem) = split_access_units(&whole[..p_start + 4], Codec::H264);
        assert!(units.is_empty());
        assert_eq!(rem.len(), p_start + 4);
        let (units, rem) = split_access_units(&whole, Codec::H264);
        assert_eq!(units.len(), 1);
        assert_eq!(rem, h264_p());
    }

    #[test]
    fn splitter_empty_push_is_a_noop() {
        let mut splitter = AnnexBSplitter::new(Codec::H264);
        assert!(splitter.push(&[]).is_empty());
        assert_eq!(splitter.buffered(), 0);
    }

    #[test]
    fn oversized_remainder_is_trimmed_to_the_tail_window() {
        let mut splitter = AnnexBSplitter::new(Codec::H264);
        let mut blob = vec![0u8, 0, 0, 1, 0x65];
        blob.resize(MAX_BUFFER_BYTES + 250_000, 0xab);
        let units = splitter.push(&blob);
        assert!(units.is_empty());
        assert_eq!(splitter.buffered(), KEEP_TAIL_BYTES);
        assert!(splitter.buffered() <= MAX_BUFFER_BYTES);
        // Trimming keeps the tail bytes.
        let tail = splitter.push(&[]);
        assert!(tail.is_empty());
        assert_eq!(splitter.buffered(), KEEP_TAIL_BYTES);
    }

    #[test]
    fn just_below_the_cap_is_not_trimmed() {
        let mut splitter = AnnexBSplitter::new(Codec::H264);
        let mut blob = vec![0u8, 0, 0, 1, 0x65];
        blob.resize(MAX_BUFFER_BYTES, 0xab);
        let units = splitter.push(&blob);
        assert!(units.is_empty());
        assert_eq!(splitter.buffered(), MAX_BUFFER_BYTES);
    }
}
