//! Deterministic replay capture source.
//!
//! [`ReplayCapture`] turns an Annex-B H.264/HEVC elementary stream into timed
//! [`AccessUnit`]s. It is used by the `dx-app session run --replay` command and
//! by the session behaviour tests, so the whole streaming stack can run
//! without a GPU, an encoder or a phone.
//!
//! # Access-unit splitting
//!
//! The stream is split into access units after start-code scanning:
//! * when the stream contains AUD NAL units (H.264 type 9, HEVC type 35), each
//!   AUD starts a new access unit once the current unit holds a picture;
//! * otherwise a new unit starts at parameter-set / SEI boundaries (H.264 types
//!   6/7/8, HEVC types 32/33/34/39/40) or at a keyframe, but only once the
//!   current unit holds a picture, so a leading SPS/PPS/IDR group stays together;
//! * bytes without any start code are replayed as one non-keyframe unit;
//! * an empty input yields no units and [`ReplayCapture::start`] fails.
//!
//! Keyframe units are those containing an H.264 IDR slice (type 5) or an HEVC
//! IDR slice (type 19 or 20). The codec is detected from the first decisive NAL
//! header byte (H.264 and HEVC share the Annex-B framing but not the header
//! layout). This heuristic is sufficient for standard encoder output; unusual
//! streams without AUDs and without parameter-set repeats are replayed as one
//! large unit.

use std::path::Path;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::capture::{CaptureSource, CaptureStarted, CaptureStats};
use crate::AccessUnit;

/// Configuration for [`ReplayCapture`].
#[derive(Debug, Clone)]
pub struct ReplayConfig {
    /// Output frame rate used to pace access units. Zero is treated as one.
    pub fps: u32,
    /// When true the file repeats forever; when false playback stalls at the end.
    pub loop_playback: bool,
    /// After this much time since `start()` no more frames are emitted and
    /// [`CaptureSource::stalled`] reports `true`.
    pub stall_after: Option<Duration>,
    /// After this much time since `start()` [`CaptureSource::dead`] reports `true`.
    pub die_after: Option<Duration>,
    /// Backend name reported in [`CaptureStarted::backend`].
    pub backend: String,
}

impl Default for ReplayConfig {
    fn default() -> Self {
        Self {
            fps: 60,
            loop_playback: true,
            stall_after: None,
            die_after: None,
            backend: "replay".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
struct RawUnit {
    data: Vec<u8>,
    keyframe: bool,
}

#[derive(Debug, Default)]
struct ReplayState {
    started_at: Option<Instant>,
    next_frame: u64,
    exhausted: bool,
    last_emit: Option<Instant>,
    frames: u64,
    bytes: u64,
}

/// A [`CaptureSource`] that replays an in-memory Annex-B stream at a fixed rate.
///
/// The source is safe to share across threads. `start` resets timing and
/// position; `stop` is idempotent and wakes any thread blocked in
/// [`CaptureSource::get_units`]. Cumulative `frames`/`bytes` counters reset on
/// `start` and are kept after `stop`.
///
/// Each [`CaptureSource::get_units`] call returns **at most one** access unit:
/// it waits up to the requested timeout for the next frame to become due. This
/// keeps playback paced at `fps` without multi-frame bursts, and makes the
/// returned vector deterministic (empty on timeout, stop, death, stall or
/// exhaustion). Frame timestamps are always non-zero.
pub struct ReplayCapture {
    units: Vec<RawUnit>,
    width: u32,
    height: u32,
    config: ReplayConfig,
    shared: Mutex<ReplayState>,
    wake: Condvar,
}

impl ReplayCapture {
    /// Build a replay source from a file on disk.
    ///
    /// Reads the whole file; splitting happens in memory. An empty file is
    /// accepted here and fails later in [`CaptureSource::start`].
    pub fn from_file(
        path: &Path,
        width: u32,
        height: u32,
        config: ReplayConfig,
    ) -> dx_core::Result<Self> {
        let bytes = std::fs::read(path)
            .map_err(|e| dx_core::DxError::io(format!("read replay file {}", path.display()), e))?;
        Ok(Self::from_bytes(&bytes, width, height, config))
    }

    /// Build a replay source from an in-memory Annex-B byte stream.
    pub fn from_bytes(bytes: &[u8], width: u32, height: u32, config: ReplayConfig) -> Self {
        Self {
            units: split_access_units(bytes),
            width,
            height,
            config,
            shared: Mutex::new(ReplayState::default()),
            wake: Condvar::new(),
        }
    }

    /// Number of access units parsed from the input.
    pub fn unit_count(&self) -> usize {
        self.units.len()
    }

    /// Whether any parsed access unit is a keyframe.
    pub fn has_keyframe(&self) -> bool {
        self.units.iter().any(|u| u.keyframe)
    }

    fn period_ns(&self) -> u64 {
        let fps = self.config.fps.max(1) as u64;
        1_000_000_000 / fps
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, ReplayState> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl CaptureSource for ReplayCapture {
    fn start(&self) -> dx_core::Result<CaptureStarted> {
        let mut st = self.lock_state();
        if self.units.is_empty() {
            st.started_at = None;
            drop(st);
            self.wake.notify_all();
            return Err(dx_core::DxError::invalid(
                "replay capture has no access units",
            ));
        }
        st.started_at = Some(Instant::now());
        st.next_frame = 0;
        st.exhausted = false;
        st.last_emit = None;
        st.frames = 0;
        st.bytes = 0;
        drop(st);
        self.wake.notify_all();
        Ok(CaptureStarted {
            backend: self.config.backend.clone(),
            width: self.width,
            height: self.height,
        })
    }

    fn get_units(&self, timeout: Duration) -> Vec<AccessUnit> {
        let deadline = Instant::now() + timeout;
        let mut out = Vec::new();
        let mut st = self.lock_state();
        while let Some(start) = st.started_at {
            let now = Instant::now();
            if out.is_empty() && now >= deadline {
                break;
            }
            let elapsed = now.saturating_duration_since(start);
            let dead = self.config.die_after.is_some_and(|d| elapsed >= d);
            let stalled = self.config.stall_after.is_some_and(|d| elapsed >= d);
            if dead || stalled || st.exhausted {
                if !out.is_empty() {
                    break;
                }
                let wait = deadline.saturating_duration_since(now);
                if wait.is_zero() {
                    break;
                }
                let (guard, _) = self
                    .wake
                    .wait_timeout(st, wait)
                    .unwrap_or_else(|e| e.into_inner());
                st = guard;
                continue;
            }
            let due = start + Duration::from_nanos(self.period_ns().saturating_mul(st.next_frame));
            if now >= due {
                let idx = (st.next_frame as usize) % self.units.len();
                let unit = &self.units[idx];
                // Monotonic milliseconds can legitimately be zero right after
                // process start; frame stamps must never be zero on the wire.
                let stamp_us = dx_core::clock::monotonic_ms().saturating_mul(1000).max(1);
                out.push(AccessUnit::new(unit.data.clone(), unit.keyframe, stamp_us));
                st.frames += 1;
                st.bytes += unit.data.len() as u64;
                st.next_frame += 1;
                st.last_emit = Some(Instant::now());
                if !self.config.loop_playback && st.next_frame as usize >= self.units.len() {
                    st.exhausted = true;
                }
                // One access unit per call: the caller (or supervisor pump)
                // loops to pull more, so due frames are never batched in a burst.
                break;
            }
            if !out.is_empty() {
                break;
            }
            let until = due.min(deadline);
            let wait = until.saturating_duration_since(now);
            if wait.is_zero() {
                continue;
            }
            let (guard, _) = self
                .wake
                .wait_timeout(st, wait)
                .unwrap_or_else(|e| e.into_inner());
            st = guard;
        }
        out
    }

    fn request_idr(&self) -> bool {
        false
    }

    fn dead(&self) -> bool {
        let st = self.lock_state();
        let Some(start) = st.started_at else {
            return true;
        };
        match self.config.die_after {
            Some(d) => start.elapsed() >= d,
            None => false,
        }
    }

    fn stalled(&self, limit: Duration) -> bool {
        let st = self.lock_state();
        let Some(start) = st.started_at else {
            return false;
        };
        let elapsed = start.elapsed();
        if self.config.die_after.is_some_and(|d| elapsed >= d) {
            return false;
        }
        if self.config.stall_after.is_some_and(|d| elapsed >= d) {
            return true;
        }
        let since = st.last_emit.map_or(elapsed, |t| t.elapsed());
        since > limit
    }

    fn stats(&self) -> CaptureStats {
        let st = self.lock_state();
        CaptureStats {
            frames: st.frames,
            bytes: st.bytes,
            dropped: 0,
        }
    }

    fn backend_used(&self) -> Option<String> {
        let st = self.lock_state();
        if st.started_at.is_some() {
            Some(self.config.backend.clone())
        } else {
            None
        }
    }

    fn stop(&self) {
        let mut st = self.lock_state();
        st.started_at = None;
        st.next_frame = 0;
        st.exhausted = false;
        st.last_emit = None;
        drop(st);
        self.wake.notify_all();
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct NalClass {
    aud: bool,
    vcl: bool,
    key: bool,
    boundary: bool,
}

#[derive(Debug, Clone, Copy)]
struct Nal {
    prefix_start: usize,
    nal_start: usize,
    end: usize,
}

fn find_start_codes(data: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 2 < data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            let prefix_start = if i > 0 && data[i - 1] == 0 { i - 1 } else { i };
            out.push((prefix_start, i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }
    out
}

fn detect_hevc(data: &[u8], nals: &[Nal]) -> bool {
    for n in nals.iter().take(24) {
        let Some(&b) = data.get(n.nal_start) else {
            continue;
        };
        if matches!(
            b,
            0x40 | 0x42
                | 0x44
                | 0x46
                | 0x26
                | 0x28
                | 0x2a
                | 0x4e
                | 0x50
                | 0x20
                | 0x22
                | 0x02
                | 0x00
                | 0x04
                | 0x08
                | 0x14
                | 0x16
                | 0x18
                | 0x1a
        ) {
            return true;
        }
        if matches!(
            b,
            0x67 | 0x68
                | 0x65
                | 0x09
                | 0x06
                | 0x41
                | 0x61
                | 0x01
                | 0x25
                | 0x27
                | 0x47
                | 0x45
                | 0x21
                | 0x05
                | 0x07
        ) {
            return false;
        }
    }
    false
}

fn classify_h264(b: u8) -> NalClass {
    let t = b & 0x1f;
    NalClass {
        aud: t == 9,
        vcl: (1..=5).contains(&t),
        key: t == 5,
        boundary: matches!(t, 6..=8),
    }
}

fn classify_hevc(b: u8) -> NalClass {
    let t = (b >> 1) & 0x3f;
    NalClass {
        aud: t == 35,
        vcl: t <= 31,
        key: matches!(t, 19 | 20),
        boundary: matches!(t, 32 | 33 | 34 | 39 | 40),
    }
}

fn push_unit(
    units: &mut Vec<RawUnit>,
    bytes: &[u8],
    nals: &[Nal],
    infos: &[NalClass],
    start: usize,
    end: usize,
) {
    if start >= end {
        return;
    }
    let from = nals[start].prefix_start;
    let to = nals[end - 1].end;
    let keyframe = infos[start..end].iter().any(|i| i.key);
    units.push(RawUnit {
        data: bytes[from..to].to_vec(),
        keyframe,
    });
}

fn split_access_units(bytes: &[u8]) -> Vec<RawUnit> {
    if bytes.is_empty() {
        return Vec::new();
    }
    let codes = find_start_codes(bytes);
    if codes.is_empty() {
        return vec![RawUnit {
            data: bytes.to_vec(),
            keyframe: false,
        }];
    }
    let nals: Vec<Nal> = (0..codes.len())
        .map(|k| Nal {
            prefix_start: codes[k].0,
            nal_start: codes[k].1,
            end: codes.get(k + 1).map_or(bytes.len(), |c| c.0),
        })
        .collect();
    let hevc = detect_hevc(bytes, &nals);
    let infos: Vec<NalClass> = nals
        .iter()
        .map(|n| match bytes.get(n.nal_start) {
            Some(&b) if hevc => classify_hevc(b),
            Some(&b) => classify_h264(b),
            None => NalClass::default(),
        })
        .collect();
    let has_aud = infos.iter().any(|i| i.aud);
    let mut units = Vec::new();
    let mut start_idx = 0usize;
    let mut cur_has_vcl = false;
    for (idx, info) in infos.iter().enumerate() {
        let is_new = if idx == start_idx {
            false
        } else if has_aud {
            info.aud && cur_has_vcl
        } else {
            cur_has_vcl && (info.boundary || info.key)
        };
        if is_new {
            push_unit(&mut units, bytes, &nals, &infos, start_idx, idx);
            start_idx = idx;
            cur_has_vcl = false;
        }
        if info.vcl {
            cur_has_vcl = true;
        }
    }
    if start_idx < nals.len() {
        push_unit(&mut units, bytes, &nals, &infos, start_idx, nals.len());
    }
    units
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn stream(nals: &[&[u8]]) -> Vec<u8> {
        let mut out = Vec::new();
        for nal in nals {
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(nal);
        }
        out
    }

    fn h264_nal(header: u8, payload: &[u8]) -> Vec<u8> {
        let mut v = vec![header];
        v.extend_from_slice(payload);
        v
    }

    #[test]
    fn splits_h264_on_aud() {
        let aud = h264_nal(0x09, &[0xf0]);
        let sps = h264_nal(0x67, &[0x42, 0x00, 0x1e]);
        let pps = h264_nal(0x68, &[0xce, 0x3c, 0x80]);
        let idr = h264_nal(0x65, &[0x88, 0x84, 0x01]);
        let p1 = h264_nal(0x41, &[0x9a, 0x21]);
        let p2 = h264_nal(0x41, &[0x9a, 0x22]);
        let bytes = stream(&[&aud, &sps, &pps, &idr, &aud, &p1, &aud, &p2]);
        let units = split_access_units(&bytes);
        assert_eq!(units.len(), 3);
        assert!(units[0].keyframe);
        assert!(!units[1].keyframe);
        assert!(!units[2].keyframe);
        let expected0 = stream(&[&aud, &sps, &pps, &idr]);
        assert_eq!(units[0].data, expected0);
        let expected1 = stream(&[&aud, &p1]);
        assert_eq!(units[1].data, expected1);
        let expected2 = stream(&[&aud, &p2]);
        assert_eq!(units[2].data, expected2);
    }

    #[test]
    fn splits_h264_on_parameter_sets_without_aud() {
        let sps = h264_nal(0x67, &[0x42]);
        let pps = h264_nal(0x68, &[0xce]);
        let idr = h264_nal(0x65, &[0x88]);
        let p1 = h264_nal(0x41, &[0x9a]);
        let p2 = h264_nal(0x41, &[0x9b]);
        let bytes = stream(&[&sps, &pps, &idr, &p1, &p2, &sps, &pps, &idr, &p1]);
        let units = split_access_units(&bytes);
        assert_eq!(units.len(), 2);
        assert!(units[0].keyframe);
        assert!(units[1].keyframe);
        assert_eq!(units[0].data, stream(&[&sps, &pps, &idr, &p1, &p2]));
        assert_eq!(units[1].data, stream(&[&sps, &pps, &idr, &p1]));
    }

    #[test]
    fn whole_file_is_one_unit_without_boundaries() {
        let idr = h264_nal(0x65, &[0x88]);
        let p1 = h264_nal(0x41, &[0x9a]);
        let bytes = stream(&[&idr, &p1]);
        let units = split_access_units(&bytes);
        assert_eq!(units.len(), 1);
        assert!(units[0].keyframe);
        assert_eq!(units[0].data, bytes);
    }

    #[test]
    fn bytes_without_start_code_are_one_non_keyframe_unit() {
        let units = split_access_units(b"not annex-b");
        assert_eq!(units.len(), 1);
        assert!(!units[0].keyframe);
        assert_eq!(units[0].data, b"not annex-b");
    }

    #[test]
    fn empty_input_has_no_units() {
        assert!(split_access_units(b"").is_empty());
    }

    #[test]
    fn splits_hevc_on_aud_and_detects_idr() {
        let aud = [0x46u8, 0x01, 0x50];
        let vps = [0x40u8, 0x01, 0x0c];
        let sps = [0x42u8, 0x01, 0x01];
        let pps = [0x44u8, 0x01, 0xc0];
        let idr = [0x26u8, 0x01, 0xaf];
        let trail = [0x02u8, 0x01, 0xd0];
        let bytes = stream(&[&aud, &vps, &sps, &pps, &idr, &aud, &trail]);
        let units = split_access_units(&bytes);
        assert_eq!(units.len(), 2);
        assert!(units[0].keyframe);
        assert!(!units[1].keyframe);
        assert_eq!(units[0].data, stream(&[&aud, &vps, &sps, &pps, &idr]));
        assert_eq!(units[1].data, stream(&[&aud, &trail]));
    }

    #[test]
    fn hevc_idr_n_lp_is_a_keyframe() {
        let aud = [0x46u8, 0x01, 0x50];
        let idr = [0x28u8, 0x01, 0xaf];
        let trail = [0x02u8, 0x01, 0xd0];
        let bytes = stream(&[&aud, &idr, &aud, &trail, &aud, &trail]);
        let units = split_access_units(&bytes);
        assert_eq!(units.len(), 3);
        assert!(units[0].keyframe);
        assert!(!units[1].keyframe);
        assert!(!units[2].keyframe);
    }

    #[test]
    fn supports_three_byte_start_codes() {
        let sps = [0x67u8, 0x42, 0x00];
        let idr = [0x65u8, 0x88, 0x84];
        let p = [0x41u8, 0x9a, 0x21];
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&[0, 0, 1]);
        bytes.extend_from_slice(&sps);
        bytes.extend_from_slice(&[0, 0, 1]);
        bytes.extend_from_slice(&idr);
        bytes.extend_from_slice(&[0, 0, 1]);
        bytes.extend_from_slice(&p);
        let units = split_access_units(&bytes);
        assert_eq!(units.len(), 1);
        assert!(units[0].keyframe);
        assert_eq!(units[0].data, bytes);
    }

    fn three_aud_h264() -> Vec<u8> {
        let aud = h264_nal(0x09, &[0xf0]);
        let sps = h264_nal(0x67, &[0x42]);
        let pps = h264_nal(0x68, &[0xce]);
        let idr = h264_nal(0x65, &[0x88]);
        let p1 = h264_nal(0x41, &[0x9a]);
        let p2 = h264_nal(0x41, &[0x9b]);
        stream(&[&aud, &sps, &pps, &idr, &aud, &p1, &aud, &p2])
    }

    #[test]
    fn start_resets_and_emits_frames_at_fps() {
        let cap = ReplayCapture::from_bytes(
            &three_aud_h264(),
            320,
            240,
            ReplayConfig {
                fps: 1000,
                ..ReplayConfig::default()
            },
        );
        assert_eq!(cap.unit_count(), 3);
        assert!(cap.has_keyframe());
        assert!(cap.dead());
        assert!(!cap.stalled(Duration::from_millis(1)));
        assert!(cap.backend_used().is_none());

        let started = cap.start().expect("start");
        assert_eq!(
            started,
            CaptureStarted {
                backend: "replay".to_string(),
                width: 320,
                height: 240,
            }
        );
        assert!(!cap.dead());
        assert_eq!(cap.backend_used().as_deref(), Some("replay"));
        let first = cap.get_units(Duration::from_millis(100));
        assert_eq!(first.len(), 1);
        assert!(first[0].keyframe);
        assert!(first[0].stamp_us > 0);
        assert_eq!(
            first[0].data,
            stream(&[
                &h264_nal(0x09, &[0xf0]),
                &h264_nal(0x67, &[0x42]),
                &h264_nal(0x68, &[0xce]),
                &h264_nal(0x65, &[0x88]),
            ])
        );
        let mut second = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(1);
        while second.is_empty() && Instant::now() < deadline {
            second = cap.get_units(Duration::from_millis(50));
        }
        assert_eq!(second.len(), 1);
        assert!(!second[0].keyframe);
        let stats = cap.stats();
        assert_eq!(stats.frames, 2);
        assert_eq!(stats.dropped, 0);
        assert!(stats.bytes > 0);

        let mut third = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(1);
        while third.is_empty() && Instant::now() < deadline {
            third = cap.get_units(Duration::from_millis(50));
        }
        assert_eq!(third.len(), 1);
        assert!(!third[0].keyframe);
        let mut fourth = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(1);
        while fourth.is_empty() && Instant::now() < deadline {
            fourth = cap.get_units(Duration::from_millis(50));
        }
        assert_eq!(fourth.len(), 1);
        assert!(fourth[0].keyframe);
        assert_eq!(cap.stats().frames, 4);

        cap.stop();
        assert!(cap.dead());
        assert!(!cap.stalled(Duration::from_millis(1)));
        assert_eq!(cap.stats().frames, 4);
        assert!(cap.get_units(Duration::from_millis(5)).is_empty());
        cap.stop();

        cap.start().expect("restart");
        assert_eq!(cap.stats().frames, 0);
        assert!(!cap.dead());
        assert_eq!(cap.get_units(Duration::from_millis(100)).len(), 1);
    }

    #[test]
    fn empty_capture_fails_start() {
        let cap = ReplayCapture::from_bytes(&[], 16, 16, ReplayConfig::default());
        let err = cap.start().expect_err("empty replay must fail");
        assert!(err.to_string().contains("no access units"), "{err}");
        assert!(cap.get_units(Duration::from_millis(5)).is_empty());
        assert!(cap.dead());
    }

    #[test]
    fn non_looping_replay_stalls_at_end() {
        let bytes = three_aud_h264();
        let cap = ReplayCapture::from_bytes(
            &bytes,
            16,
            16,
            ReplayConfig {
                fps: 1000,
                loop_playback: false,
                ..ReplayConfig::default()
            },
        );
        cap.start().expect("start");
        let mut got = 0;
        let deadline = Instant::now() + Duration::from_secs(2);
        while got < 3 && Instant::now() < deadline {
            got += cap.get_units(Duration::from_millis(50)).len();
        }
        assert_eq!(got, 3);
        assert!(cap.get_units(Duration::from_millis(30)).is_empty());
        std::thread::sleep(Duration::from_millis(10));
        assert!(cap.stalled(Duration::from_millis(1)));
        assert!(!cap.dead());
        cap.stop();
        cap.start().expect("restart after exhaustion");
        assert_eq!(cap.get_units(Duration::from_millis(100)).len(), 1);
    }

    #[test]
    fn stall_after_stops_output_and_reports_stalled() {
        let cap = ReplayCapture::from_bytes(
            &three_aud_h264(),
            16,
            16,
            ReplayConfig {
                fps: 500,
                stall_after: Some(Duration::from_millis(30)),
                ..ReplayConfig::default()
            },
        );
        cap.start().expect("start");
        std::thread::sleep(Duration::from_millis(60));
        assert!(cap.stalled(Duration::from_millis(10)));
        assert!(cap.get_units(Duration::from_millis(20)).is_empty());
        assert!(!cap.dead());
        let before = cap.stats().frames;
        assert!(cap.get_units(Duration::from_millis(10)).is_empty());
        assert_eq!(cap.stats().frames, before);
    }

    #[test]
    fn die_after_sets_dead() {
        let cap = ReplayCapture::from_bytes(
            &three_aud_h264(),
            16,
            16,
            ReplayConfig {
                fps: 500,
                die_after: Some(Duration::from_millis(20)),
                ..ReplayConfig::default()
            },
        );
        cap.start().expect("start");
        assert!(!cap.dead());
        std::thread::sleep(Duration::from_millis(50));
        assert!(cap.dead());
        assert!(!cap.stalled(Duration::from_millis(1)));
        assert!(cap.get_units(Duration::from_millis(10)).is_empty());
        cap.start().expect("restart");
        assert!(!cap.dead());
    }

    #[test]
    fn stop_wakes_blocked_get_units() {
        let bytes = three_aud_h264();
        let cap = std::sync::Arc::new(ReplayCapture::from_bytes(
            &bytes,
            16,
            16,
            ReplayConfig {
                fps: 1,
                ..ReplayConfig::default()
            },
        ));
        cap.start().expect("start");
        assert_eq!(cap.get_units(Duration::from_millis(50)).len(), 1);
        let waiter = Arc::clone(&cap);
        let handle = std::thread::spawn(move || {
            let t0 = Instant::now();
            let units = waiter.get_units(Duration::from_secs(5));
            (units.len(), t0.elapsed())
        });
        std::thread::sleep(Duration::from_millis(30));
        cap.stop();
        let (len, elapsed) = handle.join().expect("join");
        assert_eq!(len, 0);
        assert!(
            elapsed < Duration::from_secs(1),
            "stop was slow: {elapsed:?}"
        );
    }

    #[test]
    fn from_file_reads_stream_and_reports_missing_file() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("dx-session-replay-{}.h264", std::process::id()));
        std::fs::write(&path, three_aud_h264()).expect("write fixture");
        let cap =
            ReplayCapture::from_file(&path, 64, 48, ReplayConfig::default()).expect("from_file");
        let _ = std::fs::remove_file(&path);
        assert_eq!(cap.unit_count(), 3);
        assert!(cap.has_keyframe());
        let missing = ReplayCapture::from_file(&path, 64, 48, ReplayConfig::default());
        let err = missing.err().expect("missing file must fail");
        assert!(err.to_string().contains("read replay file"), "{err}");
    }

    #[test]
    fn capture_source_object_safe() {
        let cap = ReplayCapture::from_bytes(&three_aud_h264(), 16, 16, ReplayConfig::default());
        let _: Box<dyn CaptureSource> = Box::new(cap);
    }
}
