# DroidExtend Stage 5 Acceptance Report (Media Capture: dx-media Orchestration, Measurement Chain and Benchmarks)

> **Date:** 2026-12-18 (Asia/Shanghai) · **Baseline:** Stage 4 close HEAD `2abebe8`; Stage 5 working tree on `rust-rewrite` · **Stage prerelease:** v3.0.0-beta.6 · **Status:** Accepted within the verification boundary stated in this report; published: commit `0754ab5`, tag `v3.0.0-beta.6`; release facts in §10
>
> **Chinese original:** [阶段5-采集与媒体编排.md](阶段5-采集与媒体编排.md) (Chinese companion, written in parallel from the same evidence)
> **Related documents:** [Stage 5 contract](../tools/tmp/stage5-contract.md) · [Independent verifier report](evidence/stage5/verifier-report.md) · [Bench README](evidence/stage5/bench/README.md) · [ADR-003](ADR.en.md) · [Audit §9.1/§10.7](RUST_AUDIT.en.md) · [Protocol freeze](PROTOCOL_FREEZE.en.md) · [Stage 4 report](STAGE4_DISPLAY_CONTROL.en.md)
> **Evidence:** [docs/evidence/stage5/](evidence/stage5/) — 183 files / 20,956,688 bytes after publication (2026-12-18 23:30 count, including the 28,570 B index and the 3 archived files under `release/`); 182 files / 20,928,118 bytes excluding the index itself (before publication: 181 files / 20,953,258 bytes). File list with SHA-256: [EVIDENCE-INDEX.md](evidence/stage5/EVIDENCE-INDEX.md) (regenerated at 23:30; see §4.5/§10).

## 1. Conclusion

### 1.1 Overall verdict

- **Stage 5 is accepted within the stated verification boundary.** The independent verifier (task-45, `stage5-verifier-3`; verification window 2026-12-18 21:50–22:49 Asia/Shanghai, three review waves) concluded **PASS (limited boundary)**: no open BLOCKER and no open MAJOR; three MAJOR-class defects were found and closed during the stage (MAJOR-1 = H-04, H-07, H-08); the four MINOR items M1–M4 were closed at wave3; 13 OBS items (O1–O13; O1–O12 open documentation clarifications, O13 closed at wave3), 3 GAP items (G1–G3) and 3 UNVERIFIED items (U1–U3; U1 narrowed to reviewed-with-limits) are recorded in §4 and carried in [verifier-report.md](evidence/stage5/verifier-report.md).
- **Delivered scope.** `dx-media` capture orchestration (process lifecycle, argument assembly, Annex-B access-unit splitting, bounded queue with explicit backpressure, per-AU timestamps, IDR requests, native/ffmpeg fallback, structured native perf, trace), the per-frame send measurement chain in `dx-session`/`dx-app`, a paired benchmark against the legacy implementation with dedicated A/A noise controls, and closure of the Stage 4 leftovers MINOR-01, MINOR-02 and GAP-03. The wire protocol, the Android APK behaviour, the desktop UI and the C++ sidecar were not changed; ADR-003's decision gate keeps the frozen `DroidCapture.exe` sidecar and defers any Rust DDA/NVENC rewrite to a separate experiment and ADR.
- **Verified object.** Final functional source built as debug `dx-app.exe` wave2 SHA-256 `5F7894D4F672AE425D775CE5B083D0775D2CDE9740C718CD4F79F66B9612403D` (4,587,008 B, 22:26:56). Wave2 differs from wave1 `64B6AF97…E0CE4133F` only in `rust/dx-app/src/cli/session.rs` (H-08 CLI wait logic) and its test. The benchmark object is wave1 `64B6AF…` because H-08 does not touch the benchmark path (O12).
- **Gates.** `cargo fmt --all --check` exit 0; `cargo clippy --workspace --all-targets --offline -- -D warnings` exit 0; `cargo test --workspace --all-targets --offline` **1114 passed / 0 failed / 0 ignored** across 26 test results; Python `unittest discover -s tests -p 'test_*.py'` **318 tests OK**. Verifier independently re-ran wave1 (1113 passed + 318 OK) and wave2 (1114 passed, fmt/clippy exit 0); lead final gates (22:38–22:40) match. Logs: [gates-rust-final.txt](evidence/stage5/gates-rust-final.txt), [gates-python-final.txt](evidence/stage5/gates-python-final.txt).
- **Real-device results** (host 2560x1600@120 test target; Xiaomi Pad 24091RPADC, app 2.4.9 versionCode 65): run4 26 s end-to-end — 2406 captured AUs, 2405 sends all ok, 0 dropped, wire 4,403,992 B, fresh 0.9884, phone 120 fps; device-loss run 42 s — 3 backend instances 2363+314+834 = 3511 AUs, 7,352,168 B, cumulative stats equal the trace; H-07 fixed (run9: top-level = client = 24 keyframe requests, 4 throttled events, 18 keyframes visible, first frame rendered); H-08 fixed (`fallback/session-auto`: gdigrab 708 frames, 627 sends, phone 30 fps / 13–14 ms). All real-device evidence was collected by lead; the verifier recomputed every trace, `out.json`, `rc.txt` and logcat.
- **Benchmark** (58 valid rounds + 1 invalid excluded; all valid rounds on wave1 `64B6AF…`; raw round tree not committed): P2 old-session → rust-session — steady state (capture FPS, phone latency, encode, GPU, combined CPU, RSS) all within noise; startup/first frame improve by ≈0.67 s; dedicated A/A 12 rounds all within noise (rust 44/44 halves and alternating; old 32/32 each); P3 rust-native vs old-native no regression; rust-ddagrab startup ≈1.43 s faster with no regression; rust-gdigrab window-min FPS improved (n=3); native-direct vs rust-native steady state and encode within noise, only startup/first frame differ by ≈0.99 s because Rust keeps the 1200 ms startup stability window (the old Python host also waits 1.2 s).
- **ADR-003 decision gate: keep the frozen sidecar; do not invest in a Rust DDA/NVENC rewrite at this stage.** The evidence supports Rust orchestration and measurement (orchestration gains on startup/recovery; all three MAJOR defects were in the orchestration/session layer, none in the sidecar) and shows no steady-state benefit from replacing the sidecar; this conclusion is limited to the tested hardware and the absence of any Rust DDA/NVENC prototype data (U2).
- **Release artifacts** were rebuilt from wave2 source on 2026-12-18 22:41–22:42 (the earlier 16:01 build `933F673E…` predated the fixes and was replaced): release `dx-app-3.0.0-beta.6.exe` `51602A11…E48BE127` (2,819,072 B), `DroidExtend-Setup-3.0.0-beta.6.exe` `6867C0AF…C305BEA` (41,528,546 B), `DroidExtend.apk` `508E803D…D2DAAE2` (153,891 B, versionCode 71 / 3.0.0-beta.6). Lead ran fake-root release probes (version, MAJOR-1 failure, auto fallback); the verifier independently re-ran the release `--version --json` and MAJOR-1 probes at wave3 and read-only audited the others (U1 limited: release auto and the full test suite were not re-run on the release binary itself; the suite ran on the same source as debug wave2). Publication facts (commit, tag, URL, upload hashes, CI) are pending — see §10.
- **Verification boundary.** Real-device evidence was collected by lead and recomputed by the verifier; synthetic fake-root probes are not real-device passes; the verifier did not operate the phone (U3); ddagrab success through the `auto` selection path was never observed on the real device (G1 — ddagrab-against-ddagrab bench rounds ran only with pinned adapter/output index); the H-07 post-fix real-device evidence is a single run (G2); the benchmark ran on wave1 and its windows contain no keyframe requests (G3/O12); phone latency is measured up to `releaseOutputBuffer`, not true panel presentation; soak durations are 26–56 s, not 30+ minutes; real UAC install/uninstall is not tested (Stage 4 GAP-01/02 carry over); one phone model and one host configuration.

### 1.2 Audit §9.1 Stage 5 scope and DoD cross-reference

| Requirement (Audit §9.1, Stage 5) | Delivery | Status | Evidence |
|---|---|---|---|
| Desktop capture and video encoding: first do dx-media orchestration — process/arguments, backpressure, per-AU timestamps, structured native perf, IDR requests, degradation; keep DroidCapture.exe and ffmpeg as backends | `dx-media` crate: `annexb`, `types`, `native`, `ffmpeg`, `capture`, `perf`, `trace`, `lib` (219,987 B / 6,306 lines / 115 tests) + `examples/capture_smoke.rs`; integrated in `dx-session` and exposed through `dx-app` `media list` / `media capture` and `session run --capture` | Delivered | §2.1–§2.6; [rust/dx-media/src/](../rust/dx-media/src/); verifier report §5.1 (contract check, all items consistent) |
| Decision gate: whether to invest in Rust DDA/NVENC (separate ADR/benchmark); do not touch the encoder in passing | ADR-003 accepted: keep the frozen sidecar and ffmpeg; dx-media owns orchestration and measurement; no encoder changes; `DroidCapture.exe` SHA-256 `4febc778…` unchanged | Decided and implemented | §2.9, §3.7.5; [ADR.en.md](ADR.en.md); verifier report §4.5 |
| Fix the send/latency measurement chain | Per-AU `t_stamp_us` at the AU boundary; send observer with `t_send_us`, `send_us`, `payload_bytes`, `wire_bytes` (12 B frame header); structured `native_perf`; JSONL trace; cumulative session capture stats | Delivered | §2.3–§2.7; [rust/dx-session/src/](../rust/dx-session/src/) |
| Compare with the old version: capture FPS, fresh-content ratio, encode time, GPU usage, latency split; within A/A noise | 58 valid paired rounds: P2, dedicated A/A (12 rounds), P3 nd/dd/on/gd; reports and compare tables with paired bootstrap CI, MDE and Wilcoxon; A/A within noise | Delivered; limits stated | §3.7; [bench/README.md](evidence/stage5/bench/README.md); [bench/compare/](evidence/stage5/bench/compare/) |
| Native/ffmpeg fallback | Selection order and probing in `dx-media`; validated on the real device by `media capture --backend auto` and `session run --capture auto` and by three fake-root probes; ddagrab success via auto never observed on the real device (G1) | Delivered; one arm covered by unit tests and pinned bench only | §2.2, §3.6; §4.4 (G1) |
| Crash/device-loss recovery; cumulative statistics across backend instances | Recovery loop in `dx-session`; session capture stats folded across instances; verified on the real device (deviceloss: 3 instances, 3511 AUs; run6 pre-fix retained as history) | Delivered and verified | §3.4; [deviceloss/](evidence/stage5/deviceloss/); [crash/](evidence/stage5/crash/) |
| Per-frame timestamps sum correctly | `t_stamp_us` and `t_send_us` strictly non-decreasing; `wire_bytes = payload_bytes + 12` per successful send; trace totals equal `out.json` for run4, deviceloss, run9 and session-auto | Verified | §3.3–§3.6; verifier recomputation (`tools/tmp/stage5-verify-3/recompute_evidence.py`) |
| Keyframe requests forwarded per protocol freeze R11 | H-07 fixed: every DXK1 calls `request_idr`; only log line and `KeyframeRequested` event are throttled (2 s) | Fixed and verified | §3.5; run9; verifier report §5.2 |
| Outcome of the run must reflect capture failure (Stage 5 gap found as MAJOR-1/H-04) | `capture_session_failure` makes `--capture` exit 1 with `ok:false` when capture never started or was lost without recovery | Fixed and verified | §2.6, §4.1; fake-root probes §3.2 |
| Stage 4 leftovers: MINOR-01 bat PnP health criteria; MINOR-02 `main.rs` header comment; GAP-03 CLI contract tests | `tools/vdd_install_cmd.bat`; `rust/dx-app/src/main.rs`; `rust/dx-app/tests/stage5_gap03_cli.rs` (15 tests) + `tests/test_vdd_install_cmd.py` (20 tests) | Closed | §2.8; verifier report §5.3 |
| Gates: fmt, clippy, cargo test, Python suite | fmt exit 0; clippy `-D warnings` exit 0; 1114 passed / 0 failed / 0 ignored (26 test results); Python 318 tests OK | Passed | §3.1; [gates-rust-final.txt](evidence/stage5/gates-rust-final.txt), [gates-python-final.txt](evidence/stage5/gates-python-final.txt) |
| Rollback: dx-media can fall back to the old capture; C++ sidecar untouched | `--capture` and `--trace` are additive; default `session run` and `--replay` unchanged; sidecar and ffmpeg binaries untouched; legacy `host/` capture orchestrator retained and still runnable | Ready | §5.1; verifier report §5.1 |

### 1.3 Deliverables

| Category | Deliverable | Notes |
|---|---|---|
| Rust crate (new) | `rust/dx-media/` — 8 modules + `examples/capture_smoke.rs` | 219,987 B / 6,306 lines / 115 tests; depends only on `dx-core` |
| Rust integration | `rust/dx-session/` changes: `media_source.rs`, `capture.rs`, `trace.rs`, `server.rs`, `session.rs` | 80 lib tests + 17 `server_loopback` + 6 `session_behavior` + 59 `stage3_contract` |
| Clock | `rust/dx-core/src/clock.rs` — `monotonic_us()` | 132 lib tests in `dx-core` |
| CLI | `rust/dx-app/src/cli/media.rs` (`media list`, `media capture`), `rust/dx-app/src/cli/session.rs` (`session run --capture/--trace`, failure semantics, H-08 wait) | 95 lib tests + 9 `stage3_cli` + 10 `stage4_cli` + 15 `stage5_gap03_cli` |
| Benchmark harness | `tools/bench/stage5*.py` + `tools/bench/stage5-README{,.en}.md` (+ existing `env.py`, `scene.py`, `stats.py`) | 58 valid rounds; per-round JSON, reports and compares committed; raw round tree (59.28 MB) not committed |
| Stage 4 leftovers | `tools/vdd_install_cmd.bat`; `rust/dx-app/src/main.rs`; `rust/dx-app/tests/stage5_gap03_cli.rs`; `tests/test_vdd_install_cmd.py`; `tests/test_bench_stage5.py` | MINOR-01/02, GAP-03; new Python tests 20 + 38 (+ 68 pre-existing `test_bench_stats.py` unchanged) |
| Evidence | `docs/evidence/stage5/` (183 files, 20,956,688 B after publication; 182 files / 20,928,118 B excluding the index) | [EVIDENCE-INDEX.md](evidence/stage5/EVIDENCE-INDEX.md), [verifier-report.md](evidence/stage5/verifier-report.md), `bench/`, `e2e/`, `crash/`, `keyframe-recovery/`, `deviceloss/`, `fallback/`, `probes/`, `release/`, `gates-*-final.txt`, `evidence-stats.json`, `logcat-key-lines.json` |
| Version and release prep | Version bump to 3.0.0-beta.6; `STAGE = 5`, `STAGE_NAME = "media-capture"`; rebuilt dx-app, installer and APK | [release/build-facts.json](evidence/stage5/release/build-facts.json); publication facts in §10 |
| Documentation | This English report + Chinese companion [阶段5-采集与媒体编排.md](阶段5-采集与媒体编排.md) | Written from the same evidence |

### 1.4 Not included in this stage

- Any change to the wire protocol (`dx-protocol` frame format, authentication, capability handshake, `PROTOCOL_FREEZE.en.md`).
- Any Android application behaviour change: the 3.0.0-beta.6 APK is rebuilt only to carry `versionCode 71` / `versionName 3.0.0-beta.6`; the phone UI and streaming code are unchanged from 2.4.9.
- Desktop UI/WebView changes and installer logic changes other than the version bump.
- A Rust DDA capture implementation or a Rust NVENC encoder; ADR-003 keeps the C++ sidecar frozen.
- Stage 6/7 session workflow work (reconnect UX, multi-client, input, workflow state).
- Long-duration soak (>56 s), multiple phone models, multiple GPUs, real SurfaceFlinger/FrameTimeline presentation measurement, real UAC install/uninstall.

## 2. Architecture and implementation

### 2.1 Module breakdown and responsibilities

`dx-media` (new crate; depends only on `dx-core`):

| Module (size) | Tests | Responsibility |
|---|---:|---|
| `annexb.rs` (19,291 B / 572 lines) | 18 | Access-unit splitter with the same semantics as legacy `split_access_units`: H.264 SPS/PPS/SEI precede and join the next picture, new picture at `first_mb_in_slice == 0`, key frame at NAL type 5; HEVC picture start at `first_slice_segment_in_pic_flag == 1`, key frame types 16–21; 3/4-byte start codes, trailing start-code boundary, 16 MiB buffer trimmed to 1 MiB tail |
| `types.rs` (22,070 B / 674) | 10 | `MediaConfig` defaults and validation ranges, backend preference, capture statistics, error types |
| `native.rs` (24,588 B / 736) | 19 | `DroidCapture.exe --list` parsing and argument assembly (`--adapter --output --fps --width --height --mbps --cq --gop --preset --rc --pointer --codec`, plus `--verbose` when `native_verbose`, default true — O6), stderr line parsing (`frame`, `perf`, `idr on request`, `access lost`), IDR request via stdin `i` |
| `ffmpeg.rs` (47,366 B / 1,368) | 25 | ddagrab probing (never guesses output 0; ambiguous/failed probe records candidates and error, then falls through), gdigrab, argument construction aligned with `host/capture.py:1002-1170`, stream read loop; `request_idr` unsupported |
| `capture.rs` (81,565 B / 2,259) | 23 | Backend state machine: startup and stability window (`startup_wait_ms` 1200), deferred stdout reader (H-01), bounded queue (`queue_capacity` 6 with `Condvar`, producer blocks instead of dropping), `last_stats` (H-02), health surfacing (`dead()`, `access_lost()`, `stalled()`, `error_tail()`), stop/restart, `request_idr` (native running process only) |
| `perf.rs` (8,689 B / 232) | 10 | `NativeClockAligner` (offset = min(`t_stamp − t_out`), `t_enc_done_est = min(t_out + offset, t_stamp)`, `t_enc_start_est = done − enc_ms`) and native perf aggregation |
| `trace.rs` (13,200 B / 384) | 7 | JSONL trace writer (`v:1`, `kind`, non-finite floats as null) for `capture`, `native_perf`, `backend_start`, `backend_stop` |
| `lib.rs` (3,218 B / 81) | 3 | Public API and wiring |
| `examples/capture_smoke.rs` (22,220 B / 606) | 0 | Compile-checked smoke example |

Other crates and CLI:

| File (size) | Responsibility |
|---|---|
| `rust/dx-core/src/clock.rs` (10,995 B / 329) | `monotonic_us()` microsecond monotonic clock shared by capture timestamps and send times |
| `rust/dx-session/src/media_source.rs` (3,459 B / 124) | `CaptureSource` abstraction including `set_target_fps` |
| `rust/dx-session/src/capture.rs` (3,559 B / 95) | Session-side capture handle and state helpers |
| `rust/dx-session/src/trace.rs` (8,476 B / 268) | Session trace records: `session_start` (with µs `t_us`), `send`, `summary`; capture records come from `dx-media` |
| `rust/dx-session/src/server.rs` (38,338 B / 1,033) | Per-client send path; `server.rs:315-331` increments `inner.keyframe_requests` for every accepted DXK1 before the callback (`session.rs:818-823`); send observer producing `SendRecord`; wire bytes including `FRAME_HEADER_SIZE = 12` |
| `rust/dx-session/src/session.rs` (53,414 B / 1,464) | Capture orchestration in the session; cumulative capture stats across backend instances (`fold_capture_stats` at :958-966, `capture_totals` at :970-979); handshake µs timestamp; failure/recovery handling (`handle_capture_lost` :1200 → `attempt_recovery` :1149 → `finish_recovered` :1171); H-07 keyframe forwarding (:1124-1147) |
| `rust/dx-app/src/cli/media.rs` (63,599 B / 1,818) | `media list` and `media capture`: 24 value options, range checks, JSON output, trace, bilingual `user_message`, exit codes 0/1/2 |
| `rust/dx-app/src/cli/session.rs` (85,915 B / 2,306) | `session run --capture … --trace …`; `capture_session_failure` (:957-1002) for MAJOR-1/H-04; `wait_for_run_deadline` (:920-948, used at :1244-1246) for H-08 |
| `rust/dx-app/src/main.rs` (1,591 B / 38) | Top-of-file comment describing `run_os` and subcommand dispatch (MINOR-02) |
| `rust/dx-app/tests/stage5_gap03_cli.rs` (36,637 B / 1,010) | 15 CLI contract tests (GAP-03); see §4.5 regarding the verifier report's mis-stated count |

Tooling:

| File (size) | Responsibility |
|---|---|
| `tools/bench/stage5.py` (30,633 B / 502) | `env` / `run` / `compare` / `report` entry point |
| `tools/bench/stage5_runners.py` (108,631 B / 2,330) | Arm runners and per-round metric extraction; combined CPU/RSS at :461 |
| `tools/bench/stage5_compare.py` (24,775 B / 587) | Paired comparison: diff = median(A−B), bootstrap 95% CI (10,000, seed 0), MDE, Wilcoxon signed-rank, classification |
| `tools/bench/stage5_metrics.py` (24,042 B / 500) | Metric definitions and registered MDE floors (`:23-118`) |
| `tools/bench/stage5_monitor.py` (16,783 B / 409) | Process CPU/RSS and GPU sampling; combined totals (:210-215, :249-308) |
| `tools/bench/stage5_report.py` (15,706 B / 270) | Markdown/JSON group reports |
| `tools/bench/stage5_trace.py` (19,303 B / 481) | Trace/logcat parsing for rounds |
| `tools/bench/stage5_util.py` (3,819 B / 137) | Shared utilities |
| `tools/bench/stage5-README.md` / `.en.md` (24,237 B / 25,249 B) | Bench usage and design (bilingual) |
| `tools/vdd_install_cmd.bat` (21,223 B / 479) | MINOR-01: PnP health determination and honest registry fallback |
| `tests/test_vdd_install_cmd.py` (31,070 B / 745) | 20 tests |
| `tests/test_bench_stage5.py` (41,149 B / 819) | 38 tests |
| `tests/test_bench_stats.py` (87,657 B / 1,758) | 68 pre-existing tests (stats library unchanged) |

### 2.2 Capture orchestration and data flow

```
backend selection → start (probe, spawn) → 1200 ms stability window → deferred stdout reader
  → Annex-B bytes → access units → t_stamp_us per AU → bounded queue (cap 6) → session send
  → length-prefixed frame (12 B header + payload) → send observer (t_send_us, wire_bytes) → phone
```

1. **Backend selection.** `auto`: if the native probe succeeds, candidates are `[native, ddagrab, gdigrab]`; else if a hardware encoder candidate is available, `[ddagrab, gdigrab]`; else `[gdigrab, ddagrab]`. Explicit `native`: if native is unavailable, log `原生采集不可用（需要 NVIDIA 显卡 + H.264/HEVC），改用 ffmpeg` and use the hardware order. Explicit `ddagrab`: `[ddagrab]` only; explicit `gdigrab`: `[gdigrab]` only. When every candidate fails the error is `采集启动失败: …` with each backend's reason.
2. **Native backend.** `DroidCapture.exe --list` is parsed (lines `out adapter=… output=… gpu="…" device="…" pixel=WxH pos=X,Y rect=L,T,R,B attached=0|1`); arguments are assembled from `MediaConfig`; `native_verbose` (default true) adds `--verbose`; stdout is the Annex-B byte stream; stderr lines report frame/perf/IDR/access-loss events; writing `i` to stdin requests an IDR.
3. **ffmpeg backend.** `ddagrab` probing matches adapters/outputs by size and never defaults to output index 0; ambiguous or failed probes record their candidates and example error and fall through. `gdigrab` is the software fallback. ffmpeg cannot be asked for an IDR (`request_idr` returns false — O5).
4. **Startup window and deferred reader (H-01).** After a backend starts, the reader waits out `startup_wait_ms` (default 1200 ms) before consuming stdout frames, so the first AU delivered to the phone is fresh instead of a stale frame buffered at startup.
5. **AU boundary and timestamp.** Reader bytes are split by `annexb` into access units; at each AU boundary the reader stamps `t_stamp_us = dx_core::clock::monotonic_us()`.
6. **Queue and backpressure.** AUs enter a bounded queue of capacity `queue_capacity` (default 6) guarded by a `Condvar`; when full, the reader blocks. No frame is silently dropped.
7. **Send.** `dx-session` writes the existing length-prefixed frame (12-byte header + payload); the send observer records `payload_bytes`, `wire_bytes = payload_bytes + 12`, `send_us` and `t_send_us` after the whole frame is written. A failed write records `wire_bytes = 0` (O2).
8. **Health and IDR.** `dead()` (exited and not stopping), `access_lost()`, `stalled(limit)` and `error_tail()` feed session recovery; client DXK1 messages reach `handle_keyframe_request`, which calls `request_idr()` on every request.

### 2.3 Measurement chain and latency definitions

```
DroidCapture / ffmpeg                 dx-media reader             dx-session                   phone (app 2.4.9)
 encode frame ──t_out / enc_ms──▶  AU boundary: t_stamp_us  ─▶  queue (cap 6) ─▶ send ──▶  recv → decode → releaseOutputBuffer
 native perf line (≈5 s)           fresh / enc_ms aligned        t_send_us, send_us,          perf line (≈2 s): recv/shown fps,
 Annex-B on stdout                 by NativeClockAligner         payload_bytes, wire_bytes    latency_p50/p90/max, net/iq/codec/dec
```

| Field | Definition | Producer | Notes |
|---|---|---|---|
| `t_out_us` | Sidecar timestamp of the encoded output (native clock) | `DroidCapture --verbose` | Clock origin differs from the Rust monotonic clock |
| `enc_ms` | Per-frame encode duration reported by the sidecar | Native verbose frame line / native perf | Old-session has no per-AU value; its comparisons use native perf lines |
| `fresh` | Whether the captured frame contains fresh screen content | Native verbose frame line | Per-AU in Rust; ffmpeg arms have no fresh data |
| `t_stamp_us` | µs timestamp when the AU is read at an AU boundary | `dx-media` reader via `dx_core::clock::monotonic_us()` | Per-AU; non-zero origin; monotonic non-decreasing |
| `t_enc_done_est_us` | `min(t_out + offset, t_stamp_us)` where `offset = min(t_stamp_us − t_out_us)` | `NativeClockAligner` | Estimated, since `t_out` and Rust clock have different origins |
| `t_enc_start_est_us` | `t_enc_done_est_us − enc_ms` | `NativeClockAligner` | Upper bound on encode start relative to the stamp |
| `stamp_minus_enc_done_ms` | `t_stamp_us − t_enc_done_est_us` | Bench metric | Gap between estimated encode completion and the AU stamp |
| `enc_start_to_stamp_ms` | `t_stamp_us − t_enc_start_est_us` | Bench metric | ≈ `enc_ms` + `stamp_minus_enc_done` |
| `send_us` | Duration of the socket write for the frame | Send observer | Microseconds |
| `t_send_us` | Monotonic timestamp after the whole frame was written | Send observer | Monotonic non-decreasing |
| `stamp_to_send` | `t_send_us − t_stamp_us` | Evidence stats / trace | Includes queue wait and write |
| `payload_bytes` | Length of the sent AU payload | Send record | Failed send still records the attempted payload |
| `wire_bytes` | `payload_bytes + 12` per successful send (`FRAME_HEADER_SIZE = 12` in `dx-session/src/server.rs`) | Send record | Failed send: 0 (O2); earlier 4 B note corrected in H-05 |
| Phone `recv_fps` / `shown_fps` | Frames received / rendered per window | App `perf` logcat line (throttled ≈2 s) | Shown = `releaseOutputBuffer` rate |
| Phone `latency_p50/p90/max` | Host frame header stamp → `releaseOutputBuffer` | App `perf` logcat line | Legacy definition; excludes SurfaceFlinger composition, vsync and actual panel presentation |
| `net/iq/codec/dec` | Stage medians reported by the phone | App `perf` line | Same definition in old and new arms |

**Legacy vs new definitions:**

| Aspect | Legacy Python host (`old-session`) | Stage 5 Rust (`rust-session` / `rust-native`) |
|---|---|---|
| Capture timestamp | Stamped when the host reads encoded bytes from stdout; one timestamp per read chunk, so several AUs in one chunk share a timestamp | Stamped per AU at the AU boundary from `dx_core::clock::monotonic_us()` |
| Fresh content | Not measured per AU | Per-AU `fresh` aligned with native `t_out`; fresh ratio over the measurement window |
| Encode time | Native perf lines every ≈5 s only | Per-AU `enc_ms` aligned through `NativeClockAligner` plus native perf lines |
| Send measurement | None | `t_send_us`, `send_us`, `payload_bytes`, `wire_bytes` per frame |
| Wire accounting | None | 12 B frame header counted per sent frame |
| Phone latency | Host chunk timestamp → `releaseOutputBuffer` | Per-AU stamp → `releaseOutputBuffer` (same app-side metric; still not true present) |
| Startup | Python process + backend startup + `sleep(1.2)` before reading | Rust process + backend startup + 1200 ms stability window (`startup_wait_ms`), then deferred reader |
| Observability | Text logs | JSONL trace (`capture`, `native_perf`, `send`, `session_start`, `summary`, `backend_start/stop`), JSON CLI output, structured stats |

> **Note on the old latency definition.** The audit (§10.1) notes that the legacy figure is not a true capture-to-screen latency: capture/GPU conversion/NVENC encoding/pipeline wait/Surface composition/vsync/presentation are all outside it, and multiple AUs in one chunk share one timestamp. Stage 5 adds per-AU stamps, `t_send_us`, wire bytes and per-AU `fresh`/`enc_ms` to make the host-side chain measurable; the phone-side figure still ends at `releaseOutputBuffer` and is therefore labeled as such throughout.

### 2.4 Trace schema

JSONL, one object per line, `v: 1` and `kind`:

- `dx-media`: `backend_start`, `backend_stop` (backend, ok, reason/error, geometry/fps), `capture` (`seq`, `backend`, `keyframe`, `bytes`, `t_stamp_us`, `fresh`, `native_frame`, `native_t_out_us`, `enc_ms`, `native_t_enc_done_est_us`, `native_t_enc_start_est_us`), `native_perf` (native perf line fields and window counters).
- `dx-session` adds: `session_start` (`t_us` µs handshake, width, height, fps), `send` (`seq`, `t_stamp_us`, `payload_bytes`, `wire_bytes`, `t_send_us`, `send_us`, `ok`, `error`), `summary` (ok, elapsed_ms, capture/send totals, backend).
- Contract §3 fields were checked by the verifier against `rust/dx-media/src/trace.rs`; native fields (`fresh`, `native_frame`, `native_t_out_us`, `enc_ms`, `native_t_enc_done_est_us`) are non-null in real-device run4 and run9 traces.

### 2.5 Session integration, send observer and keyframe path

- **Cumulative capture statistics (H-03).** `fold_capture_stats` folds a stopped backend instance's counters into the session totals; the active instance is added live (`capture_totals`). The session summary and `out.json` therefore cover every backend instance (deviceloss: 2363 + 314 + 834 = 3511 AUs, 7,352,168 B).
- **Deferred reader (H-01) and `last_stats` (H-02).** The reader waits out the startup window; `MediaCapture` keeps `last_stats` after `stop()` so summary statistics remain available.
- **Send observer and wire bytes.** `server.rs` records every send attempt; successful sends add `payload_bytes` and `wire_bytes = payload_bytes + 12`; failed sends add `payload_bytes` only with `wire_bytes = 0` and the error string (run9 seq 535: `stalled`, 321 B, 0 wire, `send_us` 2,007,268).
- **Keyframe forwarding (H-07).** `server.rs:315-331` increments `client.keyframe_requests` for every accepted DXK1 and emits `Command::KeyframeRequested` without any 2 s gate; `handle_keyframe_request` (`session.rs:1124-1147`) calls `request_idr()` on every invocation; only the log line and the `KeyframeRequested` event are throttled by `keyframe_min_interval` = 2000 ms (`rust/dx-session/src/lib.rs:50`). Unit test: `session_keyframe_requests_are_all_forwarded_and_log_is_throttled` (`stage3_contract.rs:2930`, `session_behavior.rs:1245-1272`, `server_loopback.rs:515/553`).
- **Recovery.** `handle_capture_lost` stops the failed backend and retries through `attempt_recovery`; `finish_recovered` increments `recoveries` and, on a geometry change, drops the client for re-handshake.

### 2.6 CLI contract (media list / media capture / session run --capture)

| Command | Options / behaviour | Output / exit codes |
|---|---|---|
| `dx-app media list` | `--json`, `--root`, `--data-dir`; rejects capture-only options | JSON `{ok, command: "media list", count, outputs[], logs}`; exit 0 on success |
| `dx-app media capture` | `--width --height --fps (default 120) --duration (default 10) --backend {auto, native, ddagrab, gdigrab} --encoder --codec --quality --bitrate --gop --preset --rate-control --draw-mouse --rect --adapter --output --dda-adapter --dda-output-idx --trace --json --root --data-dir` | Success JSON: `backend, attempts, width, height, fps, frames, bytes, keyframes, duration_ms, fps_actual, fresh_ratio, enc_ms{count,mean,p50,p90,p99,max}, native_perf, last_native_perf, startup_ms, exit_code, trace_path, logs`; runtime failure exit 1 (`ok:false`, `error`, bilingual `user_message`); usage error exit 2 |
| `dx-app session run` | Existing options plus `--capture {auto, native, ddagrab, gdigrab}` (mutually exclusive with `--replay`) and `--gop --preset --codec --draw-mouse --rect --adapter --output --dda-adapter --dda-output-idx --trace` | Summary adds `trace_path, backend_used, wire_bytes, payload_bytes?, frames_sent, send_ms`, capture stats, `capture_attempts`, events (O8: no top-level `payload_bytes`; `bytes_sent` and `server.bytes` exist); runtime failure exit 1 `ok:false`; usage error exit 2 |

- **Validation.** `--width` 1..7680, `--height` 1..4320, `--fps` 1..480, `--quality` 1..51, `--bitrate` 1..1000, `--gop` non-negative, `--duration` finite and >0 (≤ 86400 for session), `--rect` W/H > 0, `--backend {auto,native,ddagrab,gdigrab}`, `--codec {h264,hevc}`, `--rate-control {vbr,cbr}`, `--draw-mouse {0,1}`. Usage errors produce JSON `{ok:false, error, user_message}` on stdout with empty stderr and exit 2 (verified by 6 fake-root usage probes).
- **Failure semantics (MAJOR-1 / H-04).** With `--capture`, `capture_session_failure` sets the summary `ok=false` and exit 1 when no `CaptureStarted`/`CaptureRecovered` event exists (all backends failed, or no backend started before the end), or when the last lifecycle state is `CaptureLost` without recovery. A session that never had a client but whose capture lifecycle succeeded stays `ok=true` (O1).
- **H-08 wait semantics.** `run_runtime` waits through `wait_for_run_deadline(handle, deadline, RUN_POLL)`: each iteration sleeps `min(remaining, 50 ms)` then calls `handle.snapshot()`; `Err(DxError::Timeout)` is ignored and the loop continues; `Ok(snapshot)` in `Failed` state, closed-channel errors and non-timeout errors fail immediately. An in-flight snapshot at the deadline can overshoot by up to ≈2 s (bounded; O11: observed elapsed 15,046 vs 15,000 ms, 26,059 vs 26,000 ms, pre-fix 9,228 ms).
- **Trace shape difference (O3).** `media capture` writes `backend_start` (and `capture`, `backend_stop` on success) but no `summary` line; session trace writes `summary` with `ok`. Success/failure for media is in stdout JSON.

### 2.7 Benchmark design

| Arm | Drives | Role / notes |
|---|---|---|
| `old-session` | Legacy Python host session + real phone app 2.4.9 | Baseline; legacy measurement definitions (no per-AU fresh/enc/send) |
| `rust-session` | `dx-app session run --capture native` | Candidate; full new chain |
| `native-direct` | Bare `DroidCapture --verbose` driven by the bench (no session/encoder probe/client handshake) | Lower bound for the native path; does not use `dx-app` |
| `old-native` | Legacy Python capture driving the same `DroidCapture` | Same-sidecar baseline |
| `rust-native` | Rust orchestration of the same `DroidCapture` | Same-sidecar candidate |
| `old-ddagrab` / `rust-ddagrab` | ffmpeg ddagrab, pinned `--dda-adapter 0 --dda-output-idx 0` | No per-AU fresh/enc (ffmpeg showinfo does not provide them) |
| `old-gdigrab` / `rust-gdigrab` | ffmpeg gdigrab software fallback | High CPU in both arms |

- **Rounds.** 58 valid formal rounds run serially 2026-12-18 21:20–22:11 (+08:00) on one phone: P2 5+5, A/A 6+6, P3 nd 5+5, P3 dd 5+5, P3 gd 3+3, P3 on 5+5. One round (`old-session-r03-aa`, `clock_fix` event inside the measurement window) was marked invalid, moved to `bench/invalid/` and re-run; the smoke round is excluded. All formal rounds containing `dx-app` ran the wave1 debug exe `64B6AF…` (recorded in `round.json.environment.files.dx_app.sha256`); the H-08 change at 22:26 only touches CLI waiting (O12/G3).
- **Windows.** P2 and A/A: 5 s warmup / 20 s measurement; P3: 3 s / 15 s. FPS, fresh ratio, per-AU encode time and AU gaps use the measurement window only.
- **Statistics.** Paired by `round_index` (A = new, B = old/baseline); the compare table's `diff` column is the **median of paired differences** (A−B), A/B columns are mean ± SD; 95% CI by paired percentile bootstrap (10,000 draws, seed 0); `MDE = max(2 × SD_diff, registered floor)` (`tools/bench/stage5_metrics.py:23-118`, e.g. latency p50 1 ms / p90 2 ms, native-perf enc p50 1 / p90 2 / max 3 ms, CPU 5 %, RSS 50 MB, startup/first_frame/stop 200 ms, dropped 1). A result is `beyond` (★ improvement or regression) only when the CI excludes 0 **and** |diff| > MDE; otherwise it is `within noise` (rows where CI excludes 0 but |diff| < MDE are shown explicitly); `insufficient` when an arm lacks the metric. Wilcoxon signed-rank is auxiliary: with paired n=5 the smallest two-sided p is 0.0625, with n=3 it is 0.25 — p < 0.05 is impossible by design.
- **A/A design.** Dedicated 12 rounds: 6 rust-session and 6 old-session; per arm two partitions — halves (r1–3 vs r4–6) and alternating (r1,3,5 vs r2,4,6) — reported as `compare/aa-{old,rust}-session-{halves,alternating}`.
- **Resources.** `cpu_total_mean_pct` / `rss_total_mean_mb` are **combined**: target processes (`DroidCapture.exe`, `ffmpeg.exe`, `dx-app.exe`) plus the bench Python process (`host_pid = os.getpid()`, `stage5_runners.py:461`), because `old-session` runs the legacy host in-process; both arms use the same accounting. GPU util/power/memory come from `nvidia-smi`.
- **Phone metrics.** `latency_*`, `shown_fps`, `recv_fps`, `net/iq/codec/dec` come from app `perf` logcat lines (throttled ≈2 s; when no perf line exists the last DXU1 `last_stats` snapshot is used, n=1). Latency is host frame stamp → `releaseOutputBuffer`, not true presentation.
- **Environment records.** `bench/env/environment-final.json` (13,646 B) is the refreshed snapshot: the 17 items were collected at 22:43:06 and `release_identity` was appended at 22:53:55 (debug `5f7894d4…`, release `51602a11…`, Setup `6867c0af…`, APK `508e803d…`, bench wave1 `64b6af…`, `built_at` 22:42:09; `repo.git.head` is null because git was not on PATH for `env.py`). `bench/env/environment.json` (21:20:45) is a historical smoke-stage snapshot recording the earlier build `e2e7df…`. Authoritative round identity is each `round.json`; `bench/README.md` §1/§5 states this. O13 was closed at wave3 after the `release_identity` append and README wording update.

### 2.8 Stage 4 leftovers

- **MINOR-01 — `tools/vdd_install_cmd.bat` PnP health criteria.** A device counts as healthy only when the owned node under `Root\MttVDD` has the whole-value `HardwareIds`, the `DN_STARTED` bit (0x8), no `DN_HAS_PROBLEM` bit (0x400) and `ProblemCode == 0`. When the registry path is used as a fallback, it only reads `ConfigFlags == 0` and honestly reports that `Started` is unavailable rather than claiming health from weaker evidence; `CALL` preserves `ERRORLEVEL`. Covered by `tests/test_vdd_install_cmd.py` (20 tests: owned started/disabled, devnode problem code, registry fallback owned+enabled, non-elevated exit 2, etc.). Verifier closed MINOR-01.
- **MINOR-02 — `rust/dx-app/src/main.rs:1-17`.** Top-of-file comment rewritten to describe `run_os`: handles `--fix-display` first, then dispatches `device/proto/session/media/display` subcommands and their help, listing the display subcommands. Verifier closed MINOR-02.
- **GAP-03 — CLI regression tests.** `rust/dx-app/tests/stage5_gap03_cli.rs` (15 tests in the final gate) covers the Stage 4 display-fix paths through the CLI: non-owned display gate rejection with zero changes, third-party lookalike rejection, human/English consistent rejection, `--hz 0` rejected as a usage error before reaching display operations, self-heal without data-dir rejected, `vdd install` in an empty fake-root reporting the missing script, failing before run without PowerShell, `uninstall` exit 3 when the script is missing / exit 1 without PowerShell, retarget JSON always carrying the verification field, XML full-table eviction of only the oldest auto row, and the Stage 5 CLI contract items (usage exit 2, JSON shape, ranges, mutual exclusion, failure exit 1). `tests/test_vdd_install_cmd.py` (20 tests) also belongs to this leftover. Verifier closed GAP-03.

### 2.9 Dependencies, ADR-003 decision gate and version bump

- **Dependency boundary.** `dx-media` depends only on `dx-core` (plus std/OS); it does not depend on `dx-session`, `dx-app` or `dx-protocol`. `dx-session` depends on `dx-media`; `dx-app` composes both. `dx-protocol` was not modified.
- **Frozen sidecars.** `tools/native/DroidCapture.exe` 221,696 B SHA-256 `4febc77854bd6406e453a1ae11e3c15b55119a834a7e3f4d3beca97ad4ba95db` — unchanged in Stage 5. `tools/ffmpeg/bin/ffmpeg.exe` 81,114,624 B (6.0-essentials) — unchanged.
- **ADR-003 decision gate (Accepted).** Keep the existing `DroidCapture.exe` as a frozen sidecar through Stage 10; Rust does not rewrite NVENC, and FFmpeg does not own D3D resources directly. Release builds record and verify the sidecar hash/version. `dx-media` owns lifecycle, argument assembly, Annex-B and length-prefixed reading, per-AU timestamps, bounded queue (≤6) with explicit backpressure, IDR requests, crash restart and ffmpeg fallback, and structured native perf. The `CaptureBackend` trait is the backend boundary. A Rust DDA/NVENC implementation is a separate post-Stage-5 experiment and would require a new ADR; the freeze could be revisited if headers, source and a reproducible build chain become available. Rationale: avoid merging GPU lifetime, encoder parameters and non-reproducible build risk into the migration; Rust orchestration delivers observability, backpressure and recovery; the ffmpeg fallback reduces device variance. Rejected alternatives: rewriting DDA/NVENC now (no compilable headers or build evidence; benefit indistinguishable from environment/encoder noise; hard rollback), rewriting FFmpeg/replacing the encoder (no benefit evidence; loses the mature fallback), keeping Python capture orchestration (conflicts with removing Python and leaves backpressure/timestamp problems), editing the sidecar day-to-day (irreproducible build). The Stage 5 benchmark evidence for this gate is summarized in §3.7.5.
- **Version bump.** Lead prepared 3.0.0-beta.6 before the release build: `host/version.py`, `DroidExtend.iss`, `AndroidManifest.xml` (`versionCode 71`, `versionName 3.0.0-beta.6`), `rust/Cargo.toml` + `Cargo.lock`, `version.rs`, stage1/stage2 contract tests, `apk/tests.rs`, `tests/test_rust_*`; `STAGE = 5`, `STAGE_NAME = "media-capture"`.
- **Release artifacts.** Rebuilt from the wave2 source on 2026-12-18 22:41–22:42; the earlier 16:01 release build `933F673EC55BD35EDD7359216A91C80FB3A3C030B48ACBC480D91FA746068336` (2,819,584 B) predated H-07/MAJOR-1/H-08 and was replaced. Full hashes are in §3.2 and [release/build-facts.json](evidence/stage5/release/build-facts.json).

## 3. Verification results

### 3.1 Full Rust gate (final source)

Commands (run 2026-12-18 22:38–22:40 +08:00 by lead via `tools/tmp/stage5-release/run_final_gates.ps1`; final gate debug exe SHA-256 `5F7894D4…`):

```powershell
cd rust
cargo fmt --all --check
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo test --workspace --all-targets --offline
cd ..
python -m unittest discover -s tests -p 'test_*.py'
```

- `cargo fmt --all --check`: exit 0, no output.
- `cargo clippy --workspace --all-targets --offline -- -D warnings`: exit 0 (the PowerShell log shows progress lines on stderr only; no diagnostics).
- `cargo test --workspace --all-targets --offline`: exit 0; 26 `test result: ok` lines; **1114 passed / 0 failed / 0 ignored**.
- `python -m unittest discover -s tests -p 'test_*.py'`: `Ran 318 tests in 86.603s` — **OK**.
- Logs: [gates-rust-final.txt](evidence/stage5/gates-rust-final.txt) (80,117 B) and [gates-python-final.txt](evidence/stage5/gates-python-final.txt) (948 B). The verifier independently re-ran the same four gates on wave1 (1113 passed / 318 OK) and the three cargo gates on wave2 (1114 passed, fmt/clippy exit 0).

| Test target | Count | Note |
|---|---:|---|
| `dx-app` lib | 95 | CLI and unit tests |
| `dx-app` src/main.rs | 0 | Binary entry point |
| `dx-app` tests/stage3_cli | 9 | Stage 3 CLI contract |
| `dx-app` tests/stage4_cli | 10 | Stage 4 CLI contract |
| `dx-app` tests/stage5_gap03_cli | 15 | Stage 4 GAP-03 CLI contract (new; see §4.5) |
| `dx-core` lib | 132 | Includes clock tests |
| `dx-core` tests/stage1_contract | 48 | Stage 1 contract |
| `dx-device` lib | 252 | |
| `dx-device` tests/stage2_contract | 74 | Stage 2 contract |
| `dx-display` lib | 66 | |
| `dx-input` lib | 3 | |
| `dx-media` lib | 115 | New crate |
| `dx-media` examples/capture_smoke | 0 | Compile-checked example |
| `dx-protocol` lib | 3 | |
| `dx-protocol` tests/stage3_contract | 53 | |
| `dx-protocol` tests/vectors_clock | 18 | |
| `dx-protocol` tests/vectors_touch | 20 | |
| `dx-protocol` tests/vectors_uplink | 8 | |
| `dx-protocol` tests/vectors_video | 9 | |
| `dx-session` lib | 80 | |
| `dx-session` tests/server_loopback | 17 | |
| `dx-session` tests/session_behavior | 6 | Includes keyframe-forwarding tests |
| `dx-session` tests/stage3_contract | 59 | Includes H-07 test |
| `dx-shell` lib | 3 | |
| `dx-update` lib | 3 | |
| `xtask` main | 16 | |
| **Total** | **1114** | 26 test results, 0 failed, 0 ignored |

Python additions in this stage: `tests/test_vdd_install_cmd.py` 20 tests, `tests/test_bench_stage5.py` 38 tests; the pre-existing `tests/test_bench_stats.py` 68 tests are unchanged. The Python suite total is 318 tests.

### 3.2 Independent verification: identity and probes

| Artifact | Size (B) | SHA-256 | Note |
|---|---:|---|---|
| debug `rust/target/debug/dx-app.exe` (wave2, final functional source) | 4,587,008 | `5F7894D4F672AE425D775CE5B083D0775D2CDE9740C718CD4F79F66B9612403D` | 22:26:56; final code object of the verifier |
| debug `rust/target/debug/dx-app.exe` (wave1, benchmark object) | 4,587,008 | `64B6AF9724E5AE4D7D9392B4A0ED6B0438DA83DD40BF7717C03B499E0CE4133F` | 21:34:03; includes H-07 and MAJOR-1; all 58 valid bench rounds |
| `rust/dx-app/src/cli/session.rs` (wave2) | 85,915 | `B82835C302687222D9764479B65FA8B2A49C8A5B1FEFAAAB27B3CB1C855088D0` | 2,306 lines, 22:26:53; the only source changed between wave1 and wave2 |
| release `dx-app-3.0.0-beta.6.exe` | 2,819,072 | `51602A11D25ABA110C7EDECA78FD6121AF0936E938EB0E67F5D0EC8CE48BE127` | 22:41:25, rebuilt from wave2 source |
| `DroidExtend-Setup-3.0.0-beta.6.exe` | 41,528,546 | `6867C0AF818DCDA2489E3029BB861D6138C7F80F8CAE54AEE48219176C305BEA` | 22:42:08 |
| `DroidExtend.apk` | 153,891 | `508E803DE400E87348E61757E64D8F9CB8716691B35FD6EAEFFFC0644D2DAAE2` | 22:41:30; versionCode 71 / versionName 3.0.0-beta.6 |
| `DroidCapture.exe` (frozen sidecar) | 221,696 | `4febc77854bd6406e453a1ae11e3c15b55119a834a7e3f4d3beca97ad4ba95db` | Unchanged |
| `ffmpeg.exe` | 81,114,624 | `e9fd5e71…` (see `bench/env/environment-final.json`) | 6.0-essentials, unchanged |
| Superseded release build (not certified) | 2,819,584 | `933F673EC55BD35EDD7359216A91C80FB3A3C030B48ACBC480D91FA746068336` | 16:01:48, predates H-07/MAJOR-1/H-08; replaced and kept as audit trail |

**Review waves.**

- **Wave 1** (frozen debug `64B6AF…`, 21:34:03; newest relevant source `dx-session/src/session.rs` mtime 21:31:52): 38-file identity snapshot; independent `cargo fmt`/`clippy`/`test` exit 0 with 1113 passed (the H-08 unit test did not exist yet) and Python 318 OK (110.549 s); 8 fake-root probes; recomputation of real-device run4, run6, run7, run8, run9, deviceloss and fallback evidence; audit of 60 `round.json` files and the bench reports.
- **Wave 2** (debug `5F7894D4…`, 22:26:56, after H-08): identity drift check `check_identity_drift.py` over 38 files — 36 same, 2 changed (debug exe and `cli/session.rs`); independent `cargo fmt`/`clippy`/`test` exit 0, **1114 passed** (+1 `snapshot_timeout_while_capture_is_starting_does_not_fail_the_run`); Python files unchanged since wave1 so the 318 OK result carries over; one new 15 s fake-root `session run --capture auto` probe and re-analysis of lead's H-08 evidence.
- **Wave 3** (22:45–22:49, read-only review): final release artifacts and `release/build-facts.json` (matches the tools copy; no `.rs` newer than 22:26:56; `cli/session.rs` hash equals wave2), release probes, final gate logs, revised bench reports/README and `environment-final.json` with appended `release_identity` (M1–M4 and O13 closed); the verifier independently re-ran two release probes (`dist/dx-app-3.0.0-beta.6.exe --version --json` and fake-root `session run --capture native` MAJOR-1 probe) and read-only recomputed lead's release `auto` probe.
- **Verifier overall verdict:** PASS within the Stage 5 verification boundary; final code object = wave2 source + debug `5F7894D4…`; final release identity = `51602A11…` / `6867C0AF…` / `508E803D…`; bench conclusions from `64B6AF…` apply to the final code (H-08 and H-07 do not touch bench paths; O12).

**Probes (fake-root synthetic; not real-device passes):**

| Probe | Build | Result |
|---|---|---|
| `session run --capture native` all backends fail | wave1 `64B6AF…` | exit 1; `ok:false`; error `采集启动失败：所有采集后端都没能启动（native: DroidCapture.exe --list 失败（退出码 1）: 没有 stderr 输出）`; `capture_attempts=[native ok:false]`; frames/bytes/sent/wire 0; elapsed 8,011 ms (requested 8,000); trace `backend_start(ok:false)` + `summary(ok:false)`; stdout 3,016 B; [`probes/major1-session/`](evidence/stage5/probes/major1-session/), [`probes/major1-summary.json`](evidence/stage5/probes/major1-summary.json) |
| `media capture --backend native` fail | wave1 `64B6AF…` | exit 1; `ok:false`; error `native: DroidCapture.exe --list 失败（退出码 1）: 没有 stderr 输出`; bilingual `user_message` with a single `采集启动失败` prefix (H-05); trace only `backend_start(ok:false)`, no `summary` line (O3); [`probes/major1-media/`](evidence/stage5/probes/major1-media/) |
| 6 usage probes (`--capture bogus`, `--replay` + `--capture`, `--bitrate 0`, missing `--width`, `--quality 60`, `--bogus`) | wave1 `64B6AF…` | all exit 2; stdout JSON `{ok:false, error, user_message}`; stderr empty |
| `session run --capture auto` fallback chain, 15 s | wave2 `5F7894D4…` | exit 0; `ok:true`; attempts: native fail → ddagrab fail (ambiguous 1280x720; candidate list) → gdigrab ok; `backend_used=gdigrab`; `capture_started@9256 ms`; 205 frames / 378,420 B, `capture_fps` 29.06; `frames_sent=0`; elapsed 15,046 ms (requested 15,000); stderr 0 B; trace `backend_start 3 / session_start 1 / capture 205 / backend_stop 1 / summary 1 (ok:true)` |
| Release `--version --json` | release `51602A11…` | exit 0; `ok:true`; stage 5; `stage_name` `media-capture`; version 3.0.0-beta.6 (lead and independently re-run by the verifier) |
| Release `session run --capture native` all backends fail | release `51602A11…` | exit 1; `ok:false`; same `采集启动失败…` error; attempts `[native ok:false]`; frames/bytes/wire 0; elapsed 8,013 ms (8,000 requested); trace `backend_start(ok:false)` + `summary(ok:false)` (lead; independently re-run by the verifier) |
| Release `session run --capture auto` | release `51602A11…` | exit 0; `ok:true`; gdigrab; 123 frames / 398,729 B, `capture_fps` 30.383; `capture_started@8976 ms`; elapsed 12,058 ms (requested 12,000); attempts native fail → ddagrab fail → gdigrab ok (lead; read-only audited by the verifier, not re-run by it — U1) |

Probe directories: lead wave1/wave2 probes under [`probes/`](evidence/stage5/probes/); release probes under [`probes/release/`](evidence/stage5/probes/release/). The fake root contains a 65,536 B fake `DroidCapture.exe` and the real `ffmpeg.exe`. The wave2 auto probe and release auto probe use the real ffmpeg for ddagrab probing and gdigrab desktop capture but no phone, no adb and no display-mode change. The verifier's official verdict table is reproduced in §3.8.

### 3.3 Real-device end-to-end run (run4)

26 s session on 2026-12-18, native backend 2560x1600@120, real phone app 2.4.9; build after the H-01/H-02 fixes (historical build: `out.json` records version 3.0.0-beta.5 / stage 4 because the beta.6 version bump and H-03/H-07/H-08 came later — see §4.5). Evidence: [`e2e/run4/`](evidence/stage5/e2e/run4/).

| Metric | Value |
|---|---|
| Session elapsed | 26,070 ms (requested 26,000); `recoveries` 0, `clients_total` 1 |
| Capture | native, 2560x1600@120; 2406 AUs / 4,376,163 B; `capture_fps` 120.53; `capture_mbps` 1.2516 |
| Fresh content | 2378 / 2406 = **0.9884** (28 non-fresh AUs) |
| Keyframes | 2 (seq 0 and 23) |
| Encode time `enc_ms` p50/p90/p99/max | 2.29 / 2.78 / 3.78 / 4.34 ms |
| AU interval (`au_gap`) p50/p90/p99/max | 8.334 / 9.232 / 9.988 / 28.75 ms (≈120 Hz) |
| Native perf lines | 4; first line fps 96.9, mbps 2.4, enc p50 2.26 / p90 2.73 / max 3.61, acq_gap 8.33 ms; last line fps 120, mbps 1.19, enc p50 2.33 / p90 2.69 / max 4.13, repeats_max 3 |
| Sends | 2405 all ok, 0 failed, 0 dropped, 0 slow |
| Payload / wire | 4,375,132 B / **4,403,992 B** = 4,375,132 + 2405 × 12 |
| `stamp_to_send` p50/p90/p99/max | 89 / 142 / 269 / 3,209 µs |
| `send_us` p50/p90/p99/max | 53 / 86 / 153.8 / 327 µs |
| Keyframe requests | top-level 1 = client 1 = events 1 |
| Phone | recv 120 fps, shown 120 fps; perf `latency` p50 12–15 / p90 14–19 / max 40–48 ms; last stats line `latency_ms` 11, recv 120, shown 120, kbps 1236; last line `采集 119 fps · 发送 1.4 Mbps · 手机 收 120 fps / 显示 119 fps · 12 ms` |
| Consistency | `t_stamp_us` and `t_send_us` monotonic non-decreasing; `wire − payload = 12` for every successful send; trace totals equal `out.json`; summary `ok:true` |

The first-frame issue found before H-01 (phone skipped the stale first frame and never displayed) is not present in run4; the ready evidence for first-frame rendering is also present in run9 and session-auto logcat (§3.5, §3.6).

### 3.4 Crash recovery, device loss and cumulative statistics

- **run6 — pre-fix history (H-03).** Two backend instances (1270 + 2645 = 3915 AUs, 7,952,650 B); the old summary/`out.json` reported only the last instance (2645 frames, 4,535,900 B); trace totals 3915 / 7,952,650; 3914 sends all ok; elapsed 40,068 ms; `t_stamp_us` monotonic. Kept as pre-fix evidence, not as current behaviour. [`crash/run6/`](evidence/stage5/crash/run6/).
- **deviceloss — post-fix (42 s, native, no client connected).** `recoveries` 2 (`capture_lost` 2 / `capture_recovered` 2); three backend instances; trace `capture` 3511 records, `native_perf` 5; keyframes 3 at seq 0, 2363, 2677; `fresh` true 3210 / false 301; `t_stamp_us` strictly non-decreasing; session summary and `out.json` capture stats now equal the trace totals; no client connected (`clients_total=0`, `frames_sent=0`, `ever_client=false`, `ok=true` — O1). [`deviceloss/out.json`](evidence/stage5/deviceloss/out.json), [`deviceloss/trace.jsonl`](evidence/stage5/deviceloss/trace.jsonl). Elapsed 42,066 ms; `capture_fps` 120.53.

| Backend instance | AUs | Bytes | Notes |
|---|---:|---:|---|
| 1 | 2,363 | 4,580,239 | keyframe at seq 0 |
| 2 | 314 | 1,040,658 | recovery 1; keyframe at seq 2363 |
| 3 | 834 | 1,731,271 | recovery 2; keyframe at seq 2677 |
| **Total (trace = summary = `out.json`)** | **3,511** | **7,352,168** | `recoveries` 2; no client sends |

### 3.5 Keyframe forwarding regression H-07 (Rust vs legacy, R11)

- **Requirement.** Protocol freeze R11 (and legacy `host/session.py:980-998`) requires every DXK1 keyframe request from the client to trigger `request_idr`; only the log message is throttled (2 s).
- **Defect.** The Rust handler gated `handle_keyframe_request` itself by 2 s and silently dropped DXK1 inside that window. App 2.4.9 does not retry a skipped request; after a reconnect or capture gap it stayed waiting for the next keyframe, so no frame was rendered (run7, run8).
- **Fix.** `server.rs:315-331` increments `client.keyframe_requests` for every accepted DXK1 and emits `KeyframeRequested` with no gate; `handle_keyframe_request` (`dx-session/src/session.rs:1124-1147`) calls `request_idr()` every time; only the log line and the `KeyframeRequested` event are throttled by `keyframe_min_interval` = 2000 ms (`dx-session/src/lib.rs:50`). Unit tests renamed/extended: `session_keyframe_requests_are_all_forwarded_and_log_is_throttled` (`stage3_contract.rs:2930`, `session_behavior.rs:1245-1272`, `server_loopback.rs:515/553`).

| Run (evidence) | Build | Captured AUs / bytes | Keyframes (seq) | Top-level requests | Client requests | `keyframe_requested` events | Phone outcome |
|---|---|---|---|---:|---:|---:|---|
| run7 pre-fix ([`crash/run7/`](evidence/stage5/crash/run7/)) | pre-fix H-07 | 4011 (1330+2681) / 21,344,539 B; sends 3688 | 5: 0, 375, 645, 916, 1330 (≈2.25 s apart) | 3 | 22 | 3 | No render; first frame rendered 3.957 s after decoder configured (21:12:30.552 vs 21:12:26.595) |
| run8 pre-fix ([`crash/run8/`](evidence/stage5/crash/run8/)) | pre-fix H-07 | 5685 (3495+2190) / 10,342,534 B; sends 5314 | 3: 0, 374, 3495 | 1 | 2 | 1 (per out.json events) | No render; first frame rendered 26.984 s after decoder configured (21:20:05.892 vs 21:19:38.908) |
| run9 post-fix ([`keyframe-recovery/run9/`](evidence/stage5/keyframe-recovery/run9/)) | wave1 `64B6AF…` | 2419 / 9,786,170 B; 697 ok + 1 failed send | 18: seq 0 + 17 supplemental IDRs (293, 323, …, 668, 2261, 2291, 2321; ≈30 frames ≈0.25 s) | 24 | 24 | 4 (2 s throttle) | First frame rendered on the second connection 565 ms after handshake, 84 ms after decoder configured; rc 0, `ok:true` |

- **run9 send anomaly.** One send failed: seq 535, payload 321 B, `wire_bytes` 0, error `stalled`, `send_us` 2,007,268, slow 1, dropped 1. Successful payload 6,506,080 B = `out.json.bytes_sent`; wire 6,514,444 B = 6,506,080 + 697 × 12; the trace payload sum including the failed AU is 6,506,401 B (O2). `recoveries` 0, `reconnects` 1, `clients_total` 2, elapsed 30,061 ms.
- **O4 — 24 forwarded requests vs 17 observable supplemental IDRs.** Burst requests are coalesced by the encoder (at most one IDR per frame); `top = client = 24` proves no request was dropped.
- **run9 logcat (O7).** First connection: handshake 21:35:54.072 → first AU arrived without SPS/PPS and triggered a keyframe request 2,039 ms later (21:35:56.115) → decoder configured 21:36:13.498 → 11 consecutive `behind` requests 21:36:13.526–13.678 → EOF 21:36:13.681. Second connection: handshake 21:36:14.419 → SPS/PPS present → decoder configured 21:36:14.900 → `behind` 430/207 ms → **first frame rendered 21:36:14.984** (565 ms after handshake, 84 ms after configured). The long gap in the raw logcat belongs to the first connection joining mid-GOP without SPS/PPS, not to the request path.
- **Relationship to the benchmark.** Bench measurement windows have `capture_keyframes=0` and no keyframe requests: the bench results are unaffected by H-07 and do not validate H-07 (G3/O12). H-07 evidence is code review + unit tests + run7/run8 (pre-fix) vs run9 (post-fix).

### 3.6 Auto fallback and H-08 (snapshot timeout)

**H-08 defect and fix.** With `--capture auto`, the native → ddagrab → gdigrab startup chain can take more than 2 s. The CLI polled `handle.snapshot()` with a 2 s timeout and treated `DxError::Timeout` as fatal, aborting the session itself. Fix (`cli/session.rs:920-948, 1244-1246`): `wait_for_run_deadline` ignores `DxError::Timeout` and retries until the run deadline (other errors and `Failed` still fail immediately; O11 bounds the overshoot). New unit test: `snapshot_timeout_while_capture_is_starting_does_not_fail_the_run` (fixture `SlowStartCapture` with a 2,400 ms start, deadline 3,600 ms).

| Run / directory | Build | Result |
|---|---|---|
| [`fallback/legacy-media-run/`](evidence/stage5/fallback/legacy-media-run/) | pre-fix legacy build (history) | `media capture --backend auto`: native fail → ddagrab fail (`无法唯一确定 1280x720 对应的 ddagrab 输出`; candidates 显卡0 RTX 5070 Laptop GPU #0=2560x1600, 显卡1 AMD Radeon 610M #0=2560x1600) → gdigrab ok; 153 frames / 491,371 B; 6 keyframes; fresh/native null |
| [`fallback/media-auto/`](evidence/stage5/fallback/media-auto/) | wave1 `64B6AF…` | `media capture --backend auto --root fake-root --width 1280 --height 720 --fps 30 --duration 4`: exit 0, `ok:true`; gdigrab; 152 frames / 420,151 B; 6 keyframes (0, 30, …, 150); startup 3,778.4 ms; elapsed 4,001.3 ms; trace has no summary (O3) |
| [`fallback/session-auto-pre-fix/`](evidence/stage5/fallback/session-auto-pre-fix/) | wave1 `64B6AF…` (22:20) | **H-08 pre-fix:** exit 1, `ok:false`, error `session snapshot failed: adb timed out after 2000 ms: session snapshot`; elapsed 9,228 ms (requested 24,000); `capture_started@9169 ms`; 6 frames / 60,864 B; events `client_connected@227` → `capture_started@9169` → `streaming->stopping@9169` → `stopped@9227`; trace `backend_start 3 / session_start 1 / capture 6 / keyframes 1 (seq 0) / backend_stop 1 / summary 1 (ok:false)` |
| [`fallback/session-auto/`](evidence/stage5/fallback/session-auto/) | wave2 `5F7894D4…` (22:29, real phone) | **H-08 post-fix:** exit 0, `ok:true`; gdigrab; `capture_started@3478 ms`; capture 708 frames / 2,040,865 B, `capture_fps` 30.383, keyframes 24 (0, 30, …, 690); sends 627 all ok; payload 1,806,496 B; wire 1,814,020 B = +627×12; dropped 0, slow 0; elapsed 26,059 ms (requested 26,000); `clients_total` 2, `reconnects` 1; trace `backend_start 3 / session_start 1 / capture 708 / send 627 / backend_stop 1 / summary 1` equals `out.json`; `fresh` null (ffmpeg). Phone logcat: handshake 22:29:05.597 → first AU without SPS/PPS requests keyframe 05.598 → `behind` 05.697 → decoder configured 06.521 → `behind` 601 ms 06.533 → **first frame rendered 06.548** (951 ms after handshake, 27 ms after configured); perf 30 fps received / shown, latency 13–14 ms; `client.keyframe_requests=4`, top-level `keyframe_requests=0` (O5: ffmpeg has no IDR request; relies on the 1 s periodic keyframe) |

- **Scenario differences.** The three `capture_started` timings (pre-fix 9,169 ms, post-fix 3,478 ms, verifier probe 9,256 ms, release probe 8,976 ms) are not a controlled comparison: the client handshake time differs (227 ms in `session-auto`), the no-client probe waits `capture_boot_wait` 6 s, and real desktop capture adds ~5.7 s. Only the exit code / `ok` semantics and trace consistency are compared.
- **H-08 vs H-07/bench.** H-08 changed only `cli/session.rs` waiting logic and its unit test; it does not touch capture, encoding, sending or trace format. The benchmark's `rust-session` arm uses `--capture native`, whose startup (~1.25 s) is below the 2 s snapshot timeout, so the bench does not exercise the H-08 branch; its conclusions apply to the final code (O12).

### 3.7 Benchmark results (P2, A/A, P3)

| Item | Value |
|---|---|
| Rounds | **58 valid formal rounds** — P2 5+5, A/A 6+6, P3 nd 5+5, P3 dd 5+5, P3 gd 3+3, P3 on 5+5; 1 invalid round (`old-session-r03-aa`, `clock_fix` invalid_events inside the measurement window) moved to `bench/invalid/` and re-run; the smoke round is excluded |
| Run window | 2026-12-18 21:20–22:11 (+08:00), serial on one phone |
| Tested build | debug `dx-app.exe` `64B6AF97…E0CE4133F`, 4,587,008 B, built 21:34:03 (wave1; includes H-07 and MAJOR-1); all Rust-arm rounds record this hash in `round.json.environment.files.dx_app.sha256` (41 round files) |
| Environment | [environment-final.json](evidence/stage5/bench/env/environment-final.json) (13,646 B: 17 items collected 22:43:06 + `release_identity` appended 22:53:55); the historical [environment.json](evidence/stage5/bench/env/environment.json) (21:20:45) records the earlier build `e2e7df…` and is superseded |
| Artifacts | [bench/reports/](evidence/stage5/bench/reports/) — 6 group reports (md+json); [bench/compare/](evidence/stage5/bench/compare/) — 5 A/B + 4 A/A comparisons (md+json); [bench/rounds/](evidence/stage5/bench/rounds/) — 58 `round.json`; [bench/rounds-index.json](evidence/stage5/bench/rounds-index.json); [bench/README.md](evidence/stage5/bench/README.md) (135 lines, bilingual) |
| Raw tree | 59.28 MB raw rounds with traces/logcat stay in `tools/tmp/stage5-bench-final/` on the author machine and are not committed; reports were generated by `_build_reports.ps1` (`stage5.py report --out <dir> --aa`, then `stage5.py compare` per pair) |

All 60 `round.json` files (58 valid + 1 invalid + 1 smoke context) record `display.changed = false`; the logical-bounds difference (2048x1280 vs physical 2560x1600) comes from the legacy Python process becoming DPI-aware and is not a display-mode change. `cpu_total_mean_pct` / `rss_total_mean_mb` are combined (targets + bench Python host process). Phone latency is the app `perf` line (host frame stamp → `releaseOutputBuffer`, throttled ≈2 s), not true panel presentation. Old arms lack per-AU `fresh`/`enc_ms`/`send` data, so those metrics show `insufficient` for old-only columns.

#### 3.7.1 A/A noise (dedicated 12 rounds, 6 per arm)

| A/A comparison | Partition | Metrics | Within noise | Beyond noise | Insufficient | Result |
|---|---|---:|---:|---:|---:|---|
| rust-session | halves (r1–3 vs r4–6) | 44 | 44 | 0 | 0 | A/A noise OK |
| rust-session | alternating (r1,3,5 vs r2,4,6) | 44 | 44 | 0 | 0 | A/A noise OK |
| old-session | halves (r1–3 vs r4–6) | 32 | 32 | 0 | 0 | A/A noise OK |
| old-session | alternating (r1,3,5 vs r2,4,6) | 32 | 32 | 0 | 0 | A/A noise OK |

Source: `bench/compare/aa-{rust,old}-session-{halves,alternating}.md` and [reports/aa-report.md](evidence/stage5/bench/reports/aa-report.md). The P2 report §3 embeds a legacy 4-round A/A partition (n=2 per side) whose `noise_ok` is False for both arms; it is superseded by this dedicated 12-round A/A and is now labeled as a sensitivity note (M1 closed at wave3; README §5). A/A partitions have paired n=3, so the smallest possible Wilcoxon p is 0.25 and MDE is dominated by the registered floors — “within noise” is not statistical equivalence (O10).

#### 3.7.2 P2 end-to-end (old-session → rust-session, n=5 each, all ok/valid)

| Metric | Baseline old-session | Candidate rust-session | diff A−B [95% CI] | MDE | Class |
|---|---|---|---|---:|---|
| capture_fps_overall | 120.00 ± 0 | 120.00 ± 0 | 0 [0, 0] | 0.5 | within noise |
| capture_fps_window_min | 119.80 ± 0.447 | 119.40 ± 0.894 | 0 [−2.000, 1.000] | 2.280 | within noise |
| capture_mbps_mean | 1.347 ± 0.167 | 1.372 ± 0.290 | 0.124 [−0.346, 0.336] | 0.569 | within noise |
| fresh_ratio | — | 0.9888 ± 0.0066 (rounds 0.9858–0.9933) | — | — | Rust only |
| au_gap_p50_ms | 8.322 ± 0.007 | 8.319 ± 0.016 | 0 [−0.028, 0.008] | 1.000 | within noise |
| au_gap_p90_ms | 9.058 ± 0.013 | 9.101 ± 0.034 | 0.032 [0.010, 0.090] | 2.000 | within noise (CI excludes 0, < MDE) |
| native_perf_enc_p50_ms_median | 2.362 ± 0.065 | 2.370 ± 0.057 | 0.04 [−0.08, 0.09] | 1.000 | within noise |
| latency_p50_ms | 14.000 ± 1.000 | 14.400 ± 0.894 | 1.000 [−2.000, 2.000] | 3.033 | within noise |
| latency_p90_ms | 18.200 ± 2.049 | 18.800 ± 1.643 | 2.000 [−2.000, 3.000] | 4.817 | within noise |
| latency_max_ms | 52.600 ± 3.912 | 53.400 ± 4.037 | −1.000 [−4.000, 9.000] | 9.839 | within noise |
| net_ms_median | 0.8 ± 0.837 | 1.000 ± 0 | 0 [−1.000, 1.000] | 1.673 | within noise |
| iq_ms_median | 2.000 ± 0 | 2.000 ± 0 | 0 [0, 0] | 1.000 | within noise |
| codec_ms_median | 10.000 ± 0 | 9.800 ± 0.447 | 0 [−1.000, 0] | 2.000 | within noise |
| dec_ms_median | 13.200 ± 0.447 | 12.800 ± 0.837 | −1.000 [−1.000, 1.000] | 1.789 | within noise |
| recv_fps_mean | 120.00 ± 0 | 120.00 ± 0 | 0 [0, 0] | 1.000 | within noise |
| shown_fps_mean | 120.00 ± 0 | 119.80 ± 0.447 | 0 [−1.000, 0] | 1.000 | within noise |
| startup_ms | 5384.7 ± 34.83 | 4769.3 ± 182.73 | −674.22 [−788.33, −342.54] | 334.25 | **improvement ★** |
| first_frame_ms | 5389.0 ± 34.94 | 4769.3 ± 182.73 | −678.83 [−792.12, −347.25] | 333.71 | **improvement ★** |
| stop_ms | 63.3 ± 24.849 | 48.0 ± 6.205 | −5.224 [−56.609, 5.689] | 200.00 | within noise |
| gpu_util_mean (%) | 15.292 ± 0.380 | 15.374 ± 0.437 | 0.051 [−0.769, 0.769] | 5.000 | within noise |
| gpu_mem_used_mean_mb | 1745.8 ± 7.314 | 1748.9 ± 15.712 | −0.051 [−9.769, 25.769] | 50.000 | within noise |
| cpu_total_mean_pct | 12.102 ± 1.244 | 16.544 ± 1.299 | 3.026 [2.477, 7.292] | 5.000 | within noise (CI excludes 0, < MDE) |
| rss_total_mean_mb | 95.144 ± 0.678 | 96.393 ± 0.236 | 1.372 [−0.036, 2.234] | 50.000 | within noise |
| clock_resync_count | 4.8 ± 3.271 | 8.6 ± 2.608 | 5.000 [−2.000, 8.000] | 7.797 | within noise |

Summary: 44 metrics — 30 within noise, 2 beyond noise (`startup_ms`, `first_frame_ms`; both improvements), 12 insufficient (old arm lacks per-AU metrics); **no regressions**. Additional means reported by the bench: GPU power 21.84 → 21.97 W; native perf `enc_p50` 2.362 → 2.370 ms, `enc_p90` 2.786 → 2.814 ms, `acq_gap_p50` 8.358 → 8.344 ms; dropped 0 → 0. Source: [compare/ab-p2-rust-session-vs-old-session.md](evidence/stage5/bench/compare/ab-p2-rust-session-vs-old-session.md), [reports/p2-report.md](evidence/stage5/bench/reports/p2-report.md).

#### 3.7.3 P3 native-direct → rust-native (n=5 each; isolates Rust orchestration)

| Metric | Baseline native-direct | Candidate rust-native | diff A−B [95% CI] | MDE | Class |
|---|---|---|---|---:|---|
| capture_fps_overall | 120.00 ± 0 | 120.01 ± 0.030 | 0 [0, 0.067] | 0.5 | within noise |
| capture_mbps_mean | 1.762 ± 0.564 | 1.860 ± 0.684 | −0.093 [−0.382, 1.201] | 1.290 | within noise |
| fresh_ratio | 0.9868 ± 0.0051 | 0.9888 ± 0.0066 | 0.0039 [−0.0144, 0.0083] | 0.020 | within noise |
| au_gap_p50_ms | 8.334 ± 0.012 | 8.332 ± 0.004 | 0 [−0.023, 0.010] | 1.000 | within noise |
| au_gap_p90_ms | 9.120 ± 0.077 | 9.091 ± 0.125 | −0.033 [−0.217, 0.236] | 2.000 | within noise |
| enc_ms_p50 | 2.254 ± 0.026 | 2.268 ± 0.033 | 0 [−0.01, 0.05] | 1.000 | within noise |
| enc_ms_p90 | 2.762 ± 0.036 | 2.742 ± 0.124 | −0.03 [−0.17, 0.19] | 2.000 | within noise |
| enc_ms_p99 | 3.546 ± 0.143 | 3.506 ± 0.371 | 0.09 [−0.50, 0.32] | 3.000 | within noise |
| enc_ms_max | 4.328 ± 0.170 | 4.020 ± 0.387 | −0.12 [−1.280, 0.11] | 3.000 | within noise |
| native_perf_enc_p50_ms_median | 2.246 ± 0.025 | 2.256 ± 0.031 | 0.01 [−0.04, 0.06] | 1.000 | within noise |
| stamp_minus_enc_done_p50_ms | 2.298 ± 0.304 | 4.003 ± 1.297 | 2.103 [0.398, 3.026] | 2.301 | within noise (CI excludes 0, < MDE) |
| enc_start_to_stamp_p50_ms | 4.630 ± 0.271 | 6.323 ± 1.292 | 2.104 [0.335, 3.045] | 2.365 | within noise (CI excludes 0, < MDE) |
| gpu_util_mean (%) | 16.131 ± 1.279 | 16.193 ± 1.767 | −0.172 [−0.207, 0.931] | 5.000 | within noise |
| cpu_total_mean_pct | 11.476 ± 2.765 | 14.130 ± 2.027 | 1.782 [−0.095, 7.602] | 6.336 | within noise |
| rss_total_mean_mb | 88.392 ± 1.932 | 95.874 ± 2.156 | 7.340 [3.056, 12.260] | 50.000 | within noise |
| startup_ms | 272.07 ± 15.2 | 1259.1 ± 6.5 | 985.56 [976.35, 999.28] | 200.00 | **regression ★** |
| first_frame_ms | 272.07 ± 15.2 | 1259.1 ± 6.5 | 985.56 [976.35, 999.28] | 200.00 | **regression ★** |

Summary: 29 metrics — 26 within noise, 2 beyond (`startup_ms`, `first_frame_ms`, regressions), 1 insufficient (`stop_ms`). `native-direct` performs no session/encoder probe/client handshake, so its 272 ms is a lower bound for the native path; the ≈0.99 s difference is orchestration/session startup cost, not capture or encoder cost. Rust keeps the default 1200 ms startup stability window (`startup_wait_ms`), and the legacy Python host also waits 1.2 s before starting its reader, which is why rust-native vs old-native shows no startup difference (see 3.7.4). Source: [compare/ab-p3-rust-native-vs-native-direct.md](evidence/stage5/bench/compare/ab-p3-rust-native-vs-native-direct.md).

#### 3.7.4 P3 rust-native vs old-native (same frozen sidecar, n=5 each)

| Metric | Baseline old-native | Candidate rust-native | diff A−B [95% CI] | MDE | Class |
|---|---|---|---|---:|---|
| capture_fps_overall | 120.00 ± 0 | 120.01 ± 0.030 | 0 [0, 0.067] | 0.5 | within noise |
| capture_mbps_mean | 1.240 ± 0.184 | 1.200 ± 0.131 | 0.043 [−0.348, 0.210] | 0.499 | within noise |
| au_gap_p50_ms | 8.334 ± 0.010 | 8.317 ± 0.009 | −0.015 [−0.040, 0.007] | 1.000 | within noise |
| au_gap_p90_ms | 9.177 ± 0.062 | 9.142 ± 0.074 | −0.072 [−0.168, 0.081] | 2.000 | within noise |
| native_perf_enc_p50_ms_median | 2.322 ± 0.011 | 2.366 ± 0.098 | 0.04 [−0.05, 0.18] | 1.000 | within noise |
| startup_ms | 1276.7 ± 15.5 | 1253.4 ± 5.6 | −32.00 [−46.47, 0.36] | 200.00 | within noise |
| first_frame_ms | 1280.8 ± 15.5 | 1253.4 ± 5.6 | −35.96 [−50.94, −3.44] | 200.00 | within noise (CI excludes 0, < MDE) |
| gpu_util_mean (%) | 14.814 ± 0.076 | 15.007 ± 0.308 | 0.069 [−0.172, 0.621] | 5.000 | within noise |
| cpu_total_mean_pct | 9.884 ± 2.232 | 14.120 ± 2.814 | 3.252 [2.005, 7.223] | 5.000 | within noise (CI excludes 0, < MDE) |
| rss_total_mean_mb | 86.617 ± 0.175 | 94.649 ± 0.203 | 8.055 [7.729, 8.274] | 50.000 | within noise (CI excludes 0, < MDE) |

Summary: 29 metrics — 20 within noise, 0 beyond noise, 9 insufficient (fresh, per-AU enc, etc. are Rust-only); **no regressions and no improvements**. GPU power 21.524 → 21.637 W (within noise); per-AU `fresh_ratio` is Rust-only. Source: [compare/ab-p3-rust-native-vs-old-native.md](evidence/stage5/bench/compare/ab-p3-rust-native-vs-old-native.md).

#### 3.7.5 P3 rust-ddagrab vs old-ddagrab (pinned `--dda-adapter 0 --dda-output-idx 0`, n=5 each)

| Metric | Baseline old-ddagrab | Candidate rust-ddagrab | diff A−B [95% CI] | MDE | Class |
|---|---|---|---|---:|---|
| capture_fps_overall | 120.01 ± 0.030 | 119.99 ± 0.056 | 0 [−0.133, 0.067] | 0.5 | within noise |
| capture_fps_window_min | 118.20 ± 0.447 | 118.40 ± 0.894 | 1.000 [−2.000, 1.000] | 2.608 | within noise |
| capture_mbps_mean | 3.964 ± 0.865 | 4.272 ± 1.106 | 0.034 [−1.688, 3.070] | 3.447 | within noise |
| au_gap_p50_ms | 3.854 ± 0.107 | 4.772 ± 1.429 | 0.222 [−0.117, 3.206] | 2.823 | within noise |
| au_gap_p90_ms | 15.619 ± 0.371 | 15.506 ± 0.256 | −0.009 [−0.512, 0.356] | 2.000 | within noise |
| startup_ms | 2627.8 ± 183.51 | 1203.1 ± 0.546 | −1428.0 [−1660.5, −1232.4] | 367.03 | **improvement ★** |
| first_frame_ms | 2628.2 ± 183.45 | 1203.1 ± 0.546 | −1428.5 [−1661.0, −1233.0] | 366.91 | **improvement ★** |
| gpu_util_mean (%) | 14.878 ± 0.248 | 14.869 ± 0.262 | −0.103 [−0.185, 0.345] | 5.000 | within noise |
| cpu_total_mean_pct | 11.514 ± 2.381 | 13.117 ± 2.584 | 1.938 [−1.413, 5.237] | 5.349 | within noise |
| rss_total_mean_mb | 152.55 ± 0.153 | 159.83 ± 0.303 | 7.182 [6.880, 7.965] | 50.000 | within noise |

Summary: 16 metrics — 13 within noise, 2 beyond (`startup_ms`, `first_frame_ms`; both improvements), 1 insufficient (`stop_ms`); **no regressions**. Neither arm has per-AU fresh/enc data (ffmpeg showinfo does not provide it). Source: [compare/ab-p3-rust-ddagrab-vs-old-ddagrab.md](evidence/stage5/bench/compare/ab-p3-rust-ddagrab-vs-old-ddagrab.md).

#### 3.7.6 P3 rust-gdigrab vs old-gdigrab (software fallback, n=3 each)

| Metric | Baseline old-gdigrab | Candidate rust-gdigrab | diff A−B [95% CI] | MDE | Class |
|---|---|---|---|---:|---|
| capture_fps_overall | 119.84 ± 0.648 | 121.04 ± 0.937 | 0.733 [0.067, 2.800] | 2.850 | within noise (CI excludes 0, < MDE) |
| capture_fps_window_min | 113.33 ± 2.082 | 117.00 ± 1.732 | 4.000 [2.000, 5.000] | 3.055 | **improvement ★** |
| capture_mbps_mean | 3.626 ± 0.106 | 3.695 ± 0.278 | −0.003 [−0.089, 0.298] | 0.406 | within noise |
| au_gap_p50_ms | 7.041 ± 0.310 | 7.054 ± 0.251 | 0.027 [−0.084, 0.096] | 1.000 | within noise |
| au_gap_p90_ms | 13.392 ± 0.636 | 12.772 ± 1.014 | −0.664 [−0.984, −0.211] | 2.000 | within noise (CI excludes 0, < MDE) |
| startup_ms | 1211.2 ± 0.248 | 1203.1 ± 0.208 | −8.39 [−8.41, −7.62] | 200.00 | within noise (CI excludes 0, < MDE) |
| first_frame_ms | 1211.8 ± 0.093 | 1203.1 ± 0.208 | −8.68 [−8.96, −8.42] | 200.00 | within noise (CI excludes 0, < MDE) |
| gpu_util_mean (%) | 17.690 ± 0.363 | 17.713 ± 0.385 | −0.069 [−0.069, 0.207] | 5.000 | within noise |
| cpu_total_mean_pct | 358.90 ± 14.589 | 367.69 ± 45.056 | −3.145 [−34.950, 64.467] | 101.54 | within noise |
| rss_total_mean_mb | 330.34 ± 6.492 | 339.38 ± 5.868 | 7.317 [6.606, 13.215] | 50.000 | within noise |

Summary: 16 metrics — 14 within noise, 1 beyond (`capture_fps_window_min`; improvement), 1 insufficient (`stop_ms`); **no regressions**. n=3 means the smallest possible Wilcoxon p is 0.25. CPU is ≈360–368% in both arms (software gdigrab is intrinsically CPU-heavy). Source: [compare/ab-p3-rust-gdigrab-vs-old-gdigrab.md](evidence/stage5/bench/compare/ab-p3-rust-gdigrab-vs-old-gdigrab.md).

#### 3.7.7 ADR-003 decision-gate evidence

- **Same frozen sidecar, Rust orchestration vs legacy orchestration:** rust-native vs old-native is within noise on every steady-state metric (FPS, bitrate, AU gaps, native-perf encode p50, GPU, combined CPU/RSS below MDE, zero clock resyncs in both). Rust orchestration introduces no steady-state cost within measurement resolution.
- **Where Rust orchestration adds value:** startup/recovery orchestration — P2 startup/first frame about 0.67 s faster (5384.7 → 4769.3 ms; 5389.0 → 4769.3 ms), ddagrab startup about 1.43 s faster (2627.8 → 1203.1 ms); the defects found in Stage 5 (H-01/H-02/H-03/H-07/H-08, MAJOR-1) were all in orchestration/session/CLI layers, not in the sidecar.
- **Lower bound and remaining orchestration headroom:** native-direct vs rust-native steady state and encode are within noise; the ≈0.99 s startup gap is the 1200 ms startup stability window (the old Python host also waits 1.2 s). The 272 ms bare-sidecar startup is a lower bound that Rust orchestration currently cannot reach — this is orchestration-layer optimization space, not a reason to replace the sidecar. Combined CPU is higher in rust arms by +3.03 pp (P2), +3.25 pp (neighbor on), +1.78 pp (nd), all below the 5 pp MDE; the `--verbose` default (O6) is a likely contributor and a candidate orchestration-side saving.
- **No evidence for a Rust DDA/NVENC rewrite:** native-direct and rust-native throughput (120 fps), encode p50 (2.25–2.37 ms) and GPU use (~15–16%, ~21.5–22 W) are already at the current configuration's floor; no prototype data exists for a Rust implementation (U2), and the conclusion covers only the tested hardware (RTX 5070 Laptop, 2560x1600@120 test target on a 2560x1600@300 host, Windows 11 26100). ADR-003 therefore keeps the frozen sidecar and ffmpeg, with `dx-media` owning orchestration and measurement; a Rust DDA/NVENC prototype requires a separate experiment and a new ADR.

### 3.8 Independent verifier verdicts

From [verifier-report.md](evidence/stage5/verifier-report.md) §7 (final, wave3):

| Judgement item | Verdict |
|---|---|
| Four gates (fmt/clippy/test/unittest) | **PASS** — wave1 1113 passed + 318 OK; wave2 1114 passed, fmt/clippy exit 0; Python files unchanged; lead final gates 1114 / 318 match |
| Frozen identity and source consistency | **PASS** — wave2 debug `5F7894D4…`; `cli/session.rs` `B82835C3…`; drift check 36 same / 2 changed; exe hashes stable before/after gates and probes |
| Final release identity (wave3 review) | **PASS (review)** — release `51602A11…`, Setup `6867C0AF…`, APK `508E803D…`; `release/build-facts.json` matches; no source newer than 22:26:56 |
| MAJOR-1 fix (all backends failing still reported success) | **PASS (synthetic fake-root probe)** — session and media exit 1, `ok:false`, attempts and trace summary consistent; 6 usage probes exit 2 |
| Cumulative capture statistics (crash/device loss) | **PASS (real-device evidence recomputation)** — deviceloss 2363+314+834=3511, 7,352,168 B equals summary/out; 2 recoveries |
| H-07 keyframe forwarding | **PASS (code + unit tests + run9)** — every DXK1 calls `request_idr`, only log/event 2 s throttled; run9 top = client = 24, events 4; run7/run8 pre-fix 3/1 vs 22/2; real-device boundary n=1 (G2) |
| H-08 (MAJOR found in wave2, fixed) | **PASS (code + unit test + synthetic probe + lead real-device evidence)** — pre-fix rc1/9,228 ms; post-fix wave2 1114 passed, verifier fake-root auto rc0/capture_started@9256 ms, lead session-auto 708 frames/627 sends/phone 30 fps; only wait logic changed |
| Real-device evidence consistency (run4, run7, run8, run9, deviceloss) | **PASS (recomputation)** — seq/stamps monotonic, wire−payload=12 for successful frames, capture/send totals equal summary/out, summary equals out.json |
| Auto fallback chain (native fail → ddagrab fail → gdigrab ok) | **PASS (limited: lead real-device n=1 + synthetic probes + release probe)** — session-auto/media-auto/legacy-media-run + wave2 probe + release auto probe; never guesses output 0; ddagrab success arm missing (G1); verifier did not operate the phone (U3) |
| Bench statistics and comparisons (P2/AA/P3) | **PASS (audit; M1/M2/M4 closed; O12/O13)** — 60 round.json audited (58 valid); dedicated A/A all OK; 58 valid rounds on wave1 `64B6AF…`; H-08 change does not touch bench paths |
| ADR-003 decision gate | **Supports keeping the sidecar and not investing in Rust DDA/NVENC in this stage (within current data; U2)** |
| Release build (release, wave3 review) | **PASS (limited, M3 closed)** — rebuilt from wave2 source; build-facts/source consistency; lead release probes version/major1/auto reviewed, verifier independently re-ran release `--version` and `major1`; release auto and full tests not independently re-run on the release binary (U1 limited) |

**Overall: PASS within the Stage 5 verification boundary** — final code object wave2 source + debug `5F7894D4…`; final release identity `51602A11…` / `6867C0AF…` / `508E803D…`; bench conclusions from `64B6AF…` apply to the final code. The verifier explicitly qualifies this as not an unconditional release of the whole `rust-rewrite` branch or of real-device behaviour: real-device evidence was collected by lead and recomputed by the verifier; synthetic probes are not real-device passes; bench data were produced by lead on the wave1 exe and audited by the verifier; release auto and full unit tests were covered by lead probes / same-source debug wave2, not re-run by the verifier on the release binary.

### 3.9 Environment, build info and evidence volume

- **Host:** Windows 11 10.0.26100 (AMD64, 32 logical CPUs); NVIDIA GeForce RTX 5070 Laptop GPU (driver 591.86, 8,151 MiB) + AMD Radeon 610M; main display 2560x1600@300; test target 2560x1600@120 extended virtual display (MttVDD).
- **Toolchains:** cargo/rustc 1.100.1; Python 3.14.7 (`C:\Python314\python.exe`); PowerShell (`pwsh`) for the gate script.
- **Phone:** Xiaomi Pad 24091RPADC (`d1de99c4`, 2136x3200, 120 Hz panel); app 2.4.9 (versionCode 65); `adb reverse tcp:27183/27184`; adb 8,273,560 B.
- **Frozen inputs:** `tools/native/DroidCapture.exe` 221,696 B, SHA-256 `4febc77854bd6406e453a1ae11e3c15b55119a834a7e3f4d3beca97ad4ba95db`; `tools/ffmpeg/bin/ffmpeg.exe` 81,114,624 B (6.0-essentials); both unchanged by Stage 5.
- **Test objects:** final debug `rust/target/debug/dx-app.exe` `5F7894D4…` 4,587,008 B (22:26:56); bench debug `64B6AF97…` 4,587,008 B (21:34:03); release `dx-app-3.0.0-beta.6.exe` `51602A11…` 2,819,072 B (22:41:25); Setup `6867C0AF…` 41,528,546 B; APK `508E803D…` 153,891 B.
- **Evidence volume:** `docs/evidence/stage5/` — 183 files / 20,956,688 B after publication (23:30 count, including the 28,570 B index and `release/` 3 files; before publication 181 files / 20,953,258 B); the index lists 182 files / 20,928,118 B excluding `EVIDENCE-INDEX.md` itself. Main components: `bench/rounds/` 58 files (2,092,461 B), `bench/reports/` 12 files (2,887,823 B), `bench/compare/` 18 files (1,115,587 B), `bench/invalid/` 1 file (43,856 B), `keyframe-recovery/run9/logcat.txt` 1,873,248 B, `crash/run6/trace.jsonl` 1,540,141 B (+ `.gz`), `e2e/run4/trace.jsonl` 945,679 B (+ `.gz`), `deviceloss/trace.jsonl` 899,354 B (+ `.gz`), `verifier-report.md` (384 lines), `gates-rust-final.txt` 80,117 B, `gates-python-final.txt` 948 B, `probes/release/` 14 files (38,661 B), `release/build-facts.json` 1,157 B.
- **Snapshot files:** `evidence-stats.json` (44,261 B) and `logcat-key-lines.json` (52,477 B) were generated around 22:10 from the then-available real-device evidence; they do not include the later fallback directories or the benchmark. The authoritative raw sources remain the per-run `trace.jsonl`, `out.json`, `rc.txt`, `err.txt` and `logcat.txt` files, and the verifier recomputed from those.

## 4. Deviations, observations and unverified boundaries

### 4.1 Issues found and closed within the stage (H-01..H-05, H-07, H-08)

| ID | Level | Found in | Defect / impact | Resolution and closure evidence |
|---|---|---|---|---|
| H-01 | Blocking (real device) | Real-device e2e run3 → run4 | The reader consumed frames during the startup stability window; the first frame reaching the phone was stale by 953 ms, and the phone skipped it and never displayed a frame | Deferred stdout reader in `rust/dx-media/src/capture.rs` (reader waits out `startup_wait_ms` before consuming); run4 first frame normal, fresh ratio 0.9884; dx-media unit tests |
| H-02 | Blocking (real device) | Real device before run4 | `MediaCapture::stop()` reset `stats()` to zero, so the session summary reported `frames=0` | `last_stats` retained after stop; run4 `out.json` summary totals (2406 captured / 2405 sent / 4,403,992 wire) equal the trace; verifier recompute |
| H-03 | Blocking (recovery) | Real-device crash recovery, run6 pre-fix | Cumulative session capture stats counted only the last backend instance: summary 2,645 frames / 4,535,900 B vs actual 3,915 / 7,952,650 B | `fold_capture_stats` / `capture_totals` in `rust/dx-session/src/session.rs:958-979`; deviceloss three instances 2363+314+834=3511 / 7,352,168 B equals trace; verifier real-device recomputation PASS |
| H-04 (verifier MAJOR-1) | MAJOR (verifier) | Verifier wave1 code review + fake-root probes | `session run --capture` exited 0 with `ok:true` even when every capture backend failed to start | `capture_session_failure` in `rust/dx-app/src/cli/session.rs:957-1002`; wave1 and release fake-root probes exit 1, `ok:false`, trace `summary.ok:false`; unit tests in `stage5_gap03_cli` |
| H-05 | Minor | Code review / evidence consistency | Startup failure `user_message`/log repeated the `采集启动失败` prefix; the wire header was described as 4 B while `FRAME_HEADER_SIZE = 12` | Single-prefix bilingual message (probe `major1-media`); wire accounting is 12 B per frame: run4 4,375,132 + 2405 × 12 = 4,403,992; verifier recompute |
| H-07 | MAJOR (real device) | Real-device crash recovery run7/run8 | Rust `handle_keyframe_request` silently dropped DXK1 inside a 2 s gate, whereas legacy `host/session.py:980-998` and protocol freeze R11 require forwarding every request and throttling only the log; the phone stayed in skip-to-next-key and never rendered (top-level 3/1 vs client 22/2) | Every DXK1 calls `request_idr()`; only log line and `KeyframeRequested` event are throttled by `keyframe_min_interval` = 2000 ms (`rust/dx-session/src/lib.rs:50`); unit test `session_keyframe_requests_are_all_forwarded_and_log_is_throttled`; run9 top = client = 24, 4 events, 18 keyframes, first frame rendered |
| H-08 | MAJOR (real device, found during wave2) | Real-device `session run --capture auto` (wave1) | CLI polled `handle.snapshot()` with a 2 s timeout and treated `DxError::Timeout` as fatal; when the native → ddagrab → gdigrab chain took >2 s the session aborted itself (pre-fix rc1, `ok:false`, elapsed 9,228 ms, `capture_started@9169 ms`, 6 frames) | `wait_for_run_deadline` retries on `DxError::Timeout` until the run deadline (`rust/dx-app/src/cli/session.rs:920-948, 1244-1246`); unit test `snapshot_timeout_while_capture_is_starting_does_not_fail_the_run`; post-fix `session-auto` rc0, gdigrab 708 frames / 627 sends, phone 30 fps 13–14 ms; wave2 fake-root probe and release probe `ok:true` |

No `H-06` was assigned; the number is intentionally unused. H-01, H-02, H-03 and H-05 were found and closed by lead before the verifier freeze; MAJOR-1/H-04, H-07 and H-08 were verified independently, with H-08 found during wave2 and closed in wave2/wave3.

### 4.2 MINOR items (independent verifier; M1–M4 closed at wave3)

| ID | Original finding | Resolution and status |
|---|---|---|
| M1 | `bench/reports/p2-report.md` §3 embedded a legacy 4-round A/A partition (n=2 per side) whose `noise_ok` is False (old-session `latency_p90`; rust-session `capture_fps_window_min`, `capture_mbps_mean`), which could be mistaken for a failed A/A | P2 report §3 now carries an Authoritative A/A note pointing to the dedicated 12-round (6+6) A/A where all four comparisons are within noise; README §5 has the same statement; verifier re-reviewed content and closed M1 |
| M2 | Historical `bench/env/environment.json` (21:20:45) records the earlier build `e2e7df…` and release `933f67…` | README §1/§5 and the six reports §5 mark the old snapshot as historical and name the 41 `round.json` files (`64b6af…`) as the bench identity; `environment-final.json` (22:43:06, 17 items; 13,646 B after `release_identity` was appended at 22:53:55) added; verifier closed M2, and O13 was closed at wave3 |
| M3 | The release `dx-app.exe` `933F673E…` (2,819,584 B, 16:01:48) predated H-07/MAJOR-1/H-08 and was uncertified | Rebuilt from wave2 source 22:41–22:42: release `51602A11…` 2,819,072 B, Setup `6867C0AF…` 41,528,546 B, APK `508E803D…` 153,891 B; build-facts/source consistency verified; lead release probes version/major1/auto; verifier independently re-ran release `--version` and `major1` and audited `auto`; closed with U1 (limited: release auto and full tests not independently re-run on the release binary) |
| M4 | Six bench reports §5 lacked limitations: combined CPU/RSS accounting, phone latency not true presentation, diff = paired-difference median, display DPI virtualization, environment snapshot | All six reports §5 now include the five LIMITATION items; README §5 synced and p2 §3 note added; verifier re-reviewed and closed M4 |

### 4.3 Observations (verifier O1–O13; behavioural notes and wording items, not defects)

| ID | Observation | Assessment / follow-up |
|---|---|---|
| O1 | deviceloss had no client (`ever_client=false`, `frames_sent=0`) yet `ok:true` | `capture_session_failure` only fails on never-started, all-backends-failed, or final `CaptureLost` without recovery; a recovered capture lifecycle is success even with no client. Contract wording should state the boundary between capture-lifecycle success and client traffic |
| O2 | A failed send records `payload_bytes` but `wire_bytes=0` | run9 seq 535: 321 B payload, 0 wire, error `stalled`, `send_us` 2,007,268; `summary.wire_bytes` counts successful frames only (697 × 12 + 6,506,080 = 6,514,444); the trace payload sum 6,506,401 includes the failed AU; contract §4.3 should note this |
| O3 | `media capture` trace has no `summary` record | Failure path writes only `backend_start(ok:false)`; success path writes `backend_start`, `capture`, `backend_stop`; session trace has `summary`. Contract does not require a media summary; document the difference |
| O4 | H-07: 24 forwarded requests vs 17 observable supplemental IDRs | Burst requests are coalesced by the encoder (at most one IDR per frame); observable IDRs at seq 293…668, 2261, 2291, 2321; log/event `keyframe_requested` only 4 (2 s throttle); top = client = 24 proves no request was dropped |
| O5 | ffmpeg backends: `request_idr` always returns false | Only a running native process can receive stdin `i`; `fallback/session-auto` (gdigrab): `client.keyframe_requests=4`, top-level 0, no `KeyframeRequested` event; the phone relies on the 1 s periodic keyframe (every 30 frames at 30 fps). Consistent with the contract |
| O6 | Rust native appends `--verbose` by default (`native_verbose=true`; `rust/dx-media/src/native.rs:365-366`), legacy host does not | DroidCapture CPU higher per round (P3/on r01 8.63% vs 5.69%; P2 r01 10.31% vs 6.42%); total CPU differences P2 +3.03 pp / on +3.25 pp / nd +1.78 pp (CI excludes 0 but all < MDE 5 pp); a verbose-off comparison remains a follow-up |
| O7 | run9 logcat first frame spans two connections | First connection: handshake 21:35:54.072, 11 `behind` requests 21:36:13.526–13.678, EOF 21:36:13.681; second connection: handshake 21:36:14.419, decoder configured 21:36:14.900, first frame rendered 21:36:14.984 (565 ms after handshake, 84 ms after configured). The gap belongs to the first connection joining mid-GOP without SPS/PPS; the H-07 conclusion is unaffected |
| O8 | `session` `out.json` has no top-level `payload_bytes` | Contract §4.3 mentions it; actual output has `bytes_sent` and `server.bytes`; align documentation or output |
| O9 | P3 nd `stop_ms` insufficient | `native-direct` has no stop event; no conclusion drawn |
| O10 | Dedicated A/A paired n=3 per partition (low power; minimum p=0.25); P2/P3 pairs n=5 (minimum p=0.0625) | The 6-round-per-arm A/A meets the contract's n≥5–10; p < 0.05 is impossible by design, so beyond/within decisions use CI+MDE; consider 10 rounds per arm for a stronger A/A bound |
| O11 | H-08 wait semantics boundary | `wait_for_run_deadline` sleeps `min(remaining, 50 ms)` then calls snapshot; `Timeout` ignored; `Failed`, closed channel and non-timeout errors fail immediately; an in-flight snapshot at the deadline can overshoot by up to ≈2 s; observed elapsed 15,046 vs 15,000 ms, 26,059 vs 26,000 ms, pre-fix 9,228 ms; suggest noting in contract |
| O12 | Bench evidence identity is wave1 `64B6AF…` | 58 valid rounds ran on wave1; wave2 differs only in `cli/session.rs` waiting logic and its test; the bench `rust-session` arm (`--capture native`, startup ≈1.25 s < 2 s) never triggers the H-08 branch, and bench windows contain no keyframe requests (H-07 untouched); conclusions apply to final code, strictly measured on wave1 |
| O13 | `bench/env/environment-final.json` (22:43:06, 17 items) lacks hashes for dx-app beta.6 `51602A11…`, Setup `6867C0AF…`, debug `5F7894D4…`, and `repo.git.head` is null (git not on PATH); README/reports describe it as a refreshed snapshot with final wave2/rebuilt release, which is slightly overstated | **Closed (wave3):** `release_identity` appended to `environment-final.json` at 22:53:55 (13,646 B; note explains the append after the 22:43:06 body and the null `git.head`; debug/release/Setup/APK/bench-wave1 hashes and `built_at` 22:42:09); bench README §5 wording updated; verifier re-checked and closed O13. M2 and bench conclusions unaffected |

### 4.4 Test gaps and unverified boundaries

| ID | Type | Description / impact |
|---|---|---|
| G1 | GAP (open) | ddagrab success through the `auto` selection path was never observed on the real device: at 1280x720 the host has two 2560x1600 candidates (RTX 5070 #0, Radeon 610M #0) and probing fails as ambiguous; ddagrab success is covered only by unit tests and by the pinned P3 dd bench arm (`--dda-adapter 0 --dda-output-idx 0`). The fallback chain native fail → ddagrab fail → gdigrab ok is covered by lead real-device evidence (`session-auto` wave2, `media-auto` wave1, `legacy-media-run` old build), the release auto probe and the verifier wave2 fake-root probe; all real-device fallback evidence is lead-collected (n=1) and recomputed by the verifier (U3) |
| G2 | GAP (open) | Post-H-07 real-device evidence is a single run (`run9`, n=1, wave1 `64B6AF…`), collected by lead; the verifier only recomputed trace and logcat. Recommend one more independent keyframe-recovery run on the rebuilt release (confirm top = client and observable re-sent IDRs) |
| G3 | GAP (open, explained) | The bench windows have `capture_keyframes=0` and no keyframe-request injection, so the bench numbers neither depend on nor validate H-07; H-07 evidence is code review + unit tests + run7/run8 (pre-fix) vs run9 (post-fix); the bench ran on wave1 (O12) but applies to final code |
| U1 | UNVERIFIED (limited review) | Release `51602A11…` is covered by lead fake-root probes (version/major1/auto) and by the verifier's independent re-run of `--version --json` and `major1` (rc1, `ok:false`, `summary.ok:false`) plus build-facts/source consistency review; release `auto` and the full test suite were not independently re-run on the release binary itself (the suite passed on the same source as debug wave2) |
| U2 | UNVERIFIED | No Rust DDA/NVENC prototype or data exists; ADR-003's conclusion is that current evidence does not support investing at this stage, not that a rewrite can never have benefit |
| U3 | UNVERIFIED | The verifier did not operate the phone; Auto fallback conclusions rest on lead real-device evidence (n=1), the wave2 fake-root auto probe and unit tests; the ddagrab success arm is also unverified (G1) |

Additional boundaries: real UAC installation/uninstallation is not tested (Stage 4 GAP-01/02 carry over); true SurfaceFlinger/FrameTimeline presentation is not measured (phone latency ends at `releaseOutputBuffer`); soak runs are 26–56 s, not 30+ minutes; one phone model (Xiaomi Pad 24091RPADC) and one host/GPU configuration; the verifier's wave2 auto probe and all release probes are synthetic fake-root probes and are not real-device passes.

### 4.5 Evidence corrections, supersession and wording

- **Verifier test-count clerical error (corrected at wave3).** Early versions of `docs/evidence/stage5/verifier-report.md` §1.2 and §5.3 described `rust/dx-app/tests/stage5_gap03_cli.rs` as having 53 tests; the verifier corrected them to 15 tests (final gate log: `stage5_gap03_cli ... 15 passed`; dx-app total 129 = lib 95 + stage3_cli 9 + stage4_cli 10 + stage5_gap03_cli 15; 53 is the `dx-protocol` `tests/stage3_contract` count). Conclusions are unaffected.
- **Environment snapshot.** `bench/env/environment.json` (21:20:45) is a historical smoke-stage snapshot (build `e2e7df…`, release `933f67…`); the authoritative bench identity is the 41 `round.json` files with `64b6af…`, and `environment-final.json` (22:43:06 body, 13,646 B after the 22:53:55 `release_identity` append) is the refreshed snapshot. O13 was closed at wave3; the `release_identity` field carries debug/release/Setup/APK/bench-wave1 hashes and notes `repo.git.head = null`.
- **P2 embedded A/A.** The legacy 4-round partition in `p2-report.md` §3 (n=2) is superseded by the dedicated 12-round A/A (all four comparisons within noise); the P2 report now carries an authoritative-A/A note (M1 closed).
- **Bench report revisions.** At wave3 the six group reports §5 gained five limitation items, the P2 report gained the authoritative A/A note, README §5 was synchronized and `environment-final.json` was added; the verifier re-reviewed and closed M1/M2/M4. Raw `round.json` files and compare JSON were not changed.
- **Benchmark vs final code.** All 58 valid rounds ran on wave1 `64B6AF…`; the final functional code is wave2 `5F7894D4…`, differing only in the H-08 CLI wait and its test (O12/G3).
- **Pre-fix evidence is history.** `crash/run6` (H-03 pre-fix), `crash/run7` and `crash/run8` (H-07 pre-fix), `fallback/legacy-media-run` (old build) and `fallback/session-auto-pre-fix` (wave1, H-08 pre-fix) are retained as pre-fix evidence; they are not current behaviour. `keyframe-recovery/run9` is H-07 post-fix (wave1); `fallback/media-auto` is wave1; `fallback/session-auto` is wave2.
- **run4 metadata.** `e2e/run4/out.json` records `version: 3.0.0-beta.5` and `stage: 4` because the build at that time reported those metadata values (before the beta.6 bump and Stage 5 metadata); run7/run8 and later evidence record 3.0.0-beta.6 / stage 5. This is historical metadata, not a version inconsistency in the final build.
- **run9 logcat timeline (O7).** The logcat spans two connections; the correct first-frame timing is the second connection's (565 ms after handshake, 84 ms after decoder configured), not a gap measured across EOF and reconnect.
- **H-06.** Not assigned; the sequence jumps from H-05 to H-07.
- **Release probes.** Lead executed version/major1/auto on the rebuilt release `51602A11…`; the verifier independently re-ran release `--version --json` and `major1` at wave3 and read-only audited `auto` (U1 limited).

## 5. Rollback and next steps

### 5.1 Rollback

Aligned with the audit §9.3 generic rollback rules:

1. **Branch/tag.** All Stage 5 work is on branch `rust-rewrite` on top of Stage 4 close HEAD `2abebe8`; the documentation and verification agents made no commits. Lead commits and tags v3.0.0-beta.6. Reverting the Stage 5 commit returns to the Stage 4 display-control state; the legacy 2.4.9 release remains the pre-rewrite baseline.
2. **Old implementation retained before Stage 10.** `host/` — including the legacy capture orchestration `host/capture.py` and `host/session.py` — and the legacy entry point remain present and runnable. `session run` without `--capture`/`--trace` and `--replay` are unchanged, so legacy workflows do not depend on `dx-media`.
3. **Configuration and data reversible.** No wire protocol, configuration schema or user data format changed; no migration was introduced; traces are additive and opt-in (`--trace`); removing `--capture`/`--trace` restores the legacy path.
4. **Protocol not broken.** `dx-protocol` is untouched; the 3.0.0-beta.6 APK differs from 2.4.9 only in version metadata; old and new hosts and APKs remain compatible and no silent disconnect was introduced.
5. **Update/installation rollback.** Installer and APK keep normal replacement semantics; the previous installer/exe/APK (2.4.9 and beta.5) can be reinstalled; `.dx-running` handling is unchanged.
6. **Capture fallback.** `dx-media` can fall back to ffmpeg (ddagrab/gdigrab) at runtime, and the legacy Python capture path remains available in `host/` for a code-level rollback. The C++ sidecar was not modified (`DroidCapture.exe` SHA-256 `4febc778…`), so reverting the code cannot leave a mismatched sidecar; if the sidecar hash/version check fails, startup is refused with a clear error (ADR-003).
7. **Acceptance gate.** Stage 5 is accepted on the recorded measured results (gates 1114 passed + 318 OK, real-device recomputation, bench); the GAP/UNVERIFIED items in §4.4 are carried forward truthfully rather than hidden.

### 5.2 Next steps

1. **Back-fill release facts** in §10 after publication (commit, tag, URL, uploaded asset hashes, CI result, auto_release result) and confirm the published hashes equal §3.2. If anything is rebuilt after `51602A11…` / `6867C0AF…` / `508E803D…`, it needs separate verification (verifier §7).
2. **O13 (closed):** release `51602A11…`, Setup `6867C0AF…`, debug `5F7894D4…` and bench-wave1 `64B6AF…` hashes were appended to `bench/env/environment-final.json` as `release_identity` (with `repo.git.head = null` explained) and the README wording was updated; verifier closed O13 at wave3.
3. **G1:** obtain a real-device ddagrab success arm through the `auto` path (e.g. a resolution matching a single output, or explicit `--backend ddagrab` with pinned adapter/output index) and archive the evidence.
4. **O6:** run a controlled `--verbose`-off comparison (or document why the default stays) to quantify the combined-CPU difference (+3.03 / +3.25 / +1.78 pp, all below MDE 5 pp).
5. **G2:** optionally capture one more independent post-fix keyframe-recovery run on the rebuilt release and confirm top = client with observable re-sent IDRs.
6. **Wording fixes:** O1 (no-client `ok:true` semantics), O2 (failed send `wire_bytes=0`), O3 (media trace has no `summary`), O5 (ffmpeg has no IDR request), O7 (run9 two-connection timeline), O8 (session `out.json` lacks top-level `payload_bytes`), O11 (H-08 wait semantics). The verifier report's `stage5_gap03_cli` count (53 → 15) was already corrected at wave3.
7. **O10:** consider extending A/A to 10 rounds per arm; p < 0.05 is impossible with paired n=5 or n=3.
8. **U2:** if a Rust DDA/NVENC prototype is pursued, run it as a separate post-Stage-5 experiment with a new ADR; current evidence does not support investing at this stage.
9. **Measurement/coverage follow-ups:** true SurfaceFlinger/FrameTimeline present measurement on a suitable device; >30 min soak; multi-phone and multi-GPU matrix; real UAC install/uninstall (Stage 4 GAP-01/02 carry over).

## 6. Evidence, reproduction and integrity

### 6.1 Evidence index

`docs/evidence/stage5/` holds 183 files / 20,956,688 bytes after publication (23:30 count including the 28,570 B index and the two newly archived files under `release/`; before publication 181 files / 20,953,258 bytes; excluding the index itself 182 files / 20,928,118 bytes). The index was regenerated at 23:30 (covering 182 files / 20,928,118 B) and every file with size and SHA-256 is listed in [EVIDENCE-INDEX.md](evidence/stage5/EVIDENCE-INDEX.md). Representative evidence:

| Category | Representative evidence | Content |
|---|---|---|
| Independent verification | [verifier-report.md](evidence/stage5/verifier-report.md), [EVIDENCE-INDEX.md](evidence/stage5/EVIDENCE-INDEX.md), [gates-rust-final.txt](evidence/stage5/gates-rust-final.txt), [gates-python-final.txt](evidence/stage5/gates-python-final.txt) | 384-line verification report (three waves; 105,430 B, SHA-256 `ec085e8d…`), evidence index, final gate logs (1114 passed; 318 OK) |
| Real-device end-to-end | [e2e/run4/](evidence/stage5/e2e/run4/) | 26 s run after H-01/H-02 fixes: trace, out.json, rc.txt, err.txt, logcat.txt, gz trace |
| Recovery and keyframes | [crash/run6/](evidence/stage5/crash/run6/), [crash/run7/](evidence/stage5/crash/run7/), [crash/run8/](evidence/stage5/crash/run8/), [keyframe-recovery/run9/](evidence/stage5/keyframe-recovery/run9/), [deviceloss/](evidence/stage5/deviceloss/) | Pre-fix history (run6 H-03, run7/run8 H-07), post-fix run9 (trace, out.json, logcat), deviceloss (3-instance trace, out.json, mode.log, events) |
| Auto fallback and H-08 | [fallback/legacy-media-run/](evidence/stage5/fallback/legacy-media-run/), [fallback/media-auto/](evidence/stage5/fallback/media-auto/), [fallback/session-auto-pre-fix/](evidence/stage5/fallback/session-auto-pre-fix/), [fallback/session-auto/](evidence/stage5/fallback/session-auto/) | Old-build reference, wave1 media auto, H-08 pre-fix failure, wave2 session auto with logcat |
| Probes | [probes/](evidence/stage5/probes/) (major1-session, major1-media, major1-summary.json), [probes/release/](evidence/stage5/probes/release/) | Synthetic fake-root probes: MAJOR-1, 6 usage probes, wave2 auto, release version/major1/auto |
| Release | [release/build-facts.json](evidence/stage5/release/build-facts.json), `probes/release/` | Final artifacts sizes/hashes/timestamps and version outputs; post-publication archives (`release/auto-release-3.0.0-beta.6.json`, `release/github-actions-rust-ci-*.json`) are recorded in §10 once published |
| Benchmark | [bench/README.md](evidence/stage5/bench/README.md), [bench/reports/](evidence/stage5/bench/reports/) (6 md+json), [bench/compare/](evidence/stage5/bench/compare/) (9 md+json), [bench/rounds/](evidence/stage5/bench/rounds/) (58 `round.json`), [bench/rounds-index.json](evidence/stage5/bench/rounds-index.json), [bench/invalid/](evidence/stage5/bench/invalid/) (1), [bench/env/](evidence/stage5/bench/env/) (2) | 58 valid rounds, per-group reports, paired comparisons, excluded invalid round, environment snapshots |
| Summary snapshots | [evidence-stats.json](evidence/stage5/evidence-stats.json), [logcat-key-lines.json](evidence/stage5/logcat-key-lines.json) | ≈22:10 snapshots of trace statistics and key logcat lines (not including the later fallback directories or bench) |
| Contract and reports | [stage5-contract.md](../tools/tmp/stage5-contract.md) (not committed), this report, [阶段5-采集与媒体编排.md](阶段5-采集与媒体编排.md) | Stage 5 contract and the English/Chinese reports written from the same evidence |

### 6.2 Reproduction commands

From the repository root `D:\dsh projects\droid-extend` (PowerShell):

```powershell
#1) Gates (write TEMP/TMP under the repository)
$env:TEMP = $env:TMP = 'D:\dsh projects\droid-extend\rust\target\tmp'
Set-Location 'D:\dsh projects\droid-extend\rust'
cargo fmt --all --check
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo test --workspace --all-targets --offline
Set-Location 'D:\dsh projects\droid-extend'
python -m unittest discover -s tests -p 'test_*.py'

#2) Independent verification scripts (in tools/tmp/stage5-verify-3/, not committed)
$out = 'D:\dsh projects\droid-extend\tools\tmp\stage5-verify-3'
& 'C:\Python314\python.exe' ($out + '\probe_major1.py')        # wave1 8 fake-root probes
& 'C:\Python314\python.exe' ($out + '\recompute_evidence.py')   # real-device trace/out.json recomputation
& 'C:\Python314\python.exe' ($out + '\bench_meta_audit.py')     # 60 round.json metadata audit
& 'C:\Python314\python.exe' ($out + '\wave3\verify_wave3.py')   # release artifacts / final gates / report revisions

#3) Synthetic fake-root CLI probe (no phone, no real capture; fake root = rust/target/tmp/stage5-e2e/fake-root)
.\rust\target\debug\dx-app.exe session run --capture native --width 1280 --height 720 --fps 30 --duration 8 --port 0 --root 'rust\target\tmp\stage5-e2e\fake-root' --trace 'trace.jsonl' --json --quiet --no-log

#4) Benchmark round (requires the test display, phone and the frozen debug exe; do not run on a frozen-evidence machine)
python tools/bench/stage5.py run --arm rust-session --round-index 1 --tag paired20 --out tools/tmp/stage5-bench-final/p2 --dx-app rust/target/debug/dx-app.exe --rect 0,0,2560,1600 --size 2560x1600 --fps 120 --duration 20 --warmup 5 --force-stop --no-session-launch --wake-after 1.5
```

Benchmark reports and comparisons are regenerated from the round tree by `_build_reports.ps1` (`stage5.py report --out <dir> --aa` for each group directory, then `stage5.py compare` for each pair). Do not run `stage5.py run` or `cargo build`/`release` merely to reproduce the evidence: they need the test display and phone and would overwrite the frozen debug exe.

### 6.3 Old version and repository integrity

- **Baseline and working tree.** Stage 4 close HEAD `2abebe8`; Stage 5 changes were committed and pushed as release commit `0754ab54f5d93973eae2650adfd86a6d7b34d84e` on branch `rust-rewrite`; the documentation and verification agents made no commits and changed no source code (writes were limited to `docs/STAGE5_MEDIA_CAPTURE.en.md`, `docs/阶段5-采集与媒体编排.md`, `docs/evidence/stage5/verifier-report.md`, `docs/evidence/stage5/EVIDENCE-INDEX.md`, evidence/bench files and `tools/tmp/` scripts outside git).
- **Old implementation kept.** `host/` Python host (including `host/capture.py` and `host/session.py`), legacy entry points, legacy APK sources and build tooling remain in the repository for rollback; no display driver, VDD XML or registry modification was made by Stage 5 (MINOR-01 changed only the `.bat` detection logic).
- **Sidecar and third-party integrity.** `DroidCapture.exe` SHA-256 `4febc77854bd6406e453a1ae11e3c15b55119a834a7e3f4d3beca97ad4ba95db` and `ffmpeg.exe` (6.0-essentials) are unchanged; the release bundles them unchanged.
- **Frozen evidence integrity.** `frozen-identity.txt`, `wave2/identity.txt` and `check_identity_drift.py` (36 same / 2 changed) pin the exe and 38 files; `gates-rust-final.txt` matches wave2 totals; the invalid bench round is preserved under `bench/invalid/`; the raw 59.28 MB bench tree is deliberately not committed and README says so.
- **Release artifact integrity.** Final release hashes are recorded in §3.2 and [release/build-facts.json](evidence/stage5/release/build-facts.json); the superseded 16:01 build `933F673E…` is retained only as audit history. Publication facts (commit/tag/URL/upload/CI) are recorded in §10 after publication.

## 7. Audit and ADR mapping

| Source | Requirement | Correspondence in this stage |
|---|---|---|
| Audit §9.1 Stage 5 — scope | dx-media orchestration first; keep DroidCapture.exe and ffmpeg as backends; decision gate via separate ADR/benchmark; fix the send/latency measurement chain | §2.1–§2.6, §2.9, §3.7.7; `dx-media` / `dx-session` / `dx-app`; ADR-003 accepted |
| Audit §9.1 Stage 5 — acceptance | Capture FPS / fresh-content ratio / encode time / GPU usage / latency split compared with the old version; native/ffmpeg fallback; crash/device-loss recovery; per-frame timestamps sum correctly; within A/A noise | §3.3–§3.7 (run4, deviceloss, fallback, P2/AA/P3), §3.7.1 A/A, §2.3 definitions |
| Audit §9.1 Stage 5 — risks | Do not touch the encoder in passing; GPU lifetime, DDA loss/device changes, NVENC parameters/drivers, non-reproducible native build | No change to the sidecar, encoder flags or build; §2.9; ADR-003 |
| Audit §9.1 Stage 5 — rollback | dx-media can fall back to old capture; C++ sidecar untouched | §5.1 items 3, 4, 6; sidecar hash unchanged |
| Audit §9.3 — generic rollback rules 1–6 | Branch/tag; old implementation retained until Stage 10; config/data reversible; protocol compatible; installation rollback; acceptance gate with measured results | §5.1 items 1–7; §3.1–§3.7; §4.4 |
| Audit §10.1 — old latency definition | Legacy latency is host read → `releaseOutputBuffer`, excluding capture/GPU/NVENC/pipeline wait/Surface composition/vsync/present; chunk-shared timestamps | §2.3 and its note; §3.7 limitations; O12 |
| Audit §10.5 — statistics | MDE, CI, paired tests, A/A noise, traceable raw samples | §2.7, §3.7, §3.7.1; `tools/bench/stage5_metrics.py` |
| Audit §10.7 — report template | Conclusion + MDE/effect/CI, environment, test matrix, results, latency split/tails, raw data, deviations/limits/unverified | §9 mapping table |
| Protocol freeze R11 | Forward every DXK1; throttle only the log | §3.5; H-07 fix; run9; unit test `session_keyframe_requests_are_all_forwarded_and_log_is_throttled` |
| ADR-003 | Decision gate on Rust DDA/NVENC; keep frozen sidecar; `CaptureBackend` boundary | §2.9, §3.7.7; Accepted; evidence summarized with U2 limitation |
| Stage 4 report and leftovers | Carry over MINOR-01/02, GAP-03; keep UAC install/uninstall unverified | §2.8; §4.4; verifier report §5.3 |
| AGENTS.md | New documents in English (Chinese companion kept); beta release warning lines on publication | Header blockquote, §10; lead publication step |

## 8. Acceptance conclusion

1. **Scope delivered.** Stage 5 delivered `dx-media` capture orchestration, the per-AU measurement chain in `dx-session`/`dx-app`, a paired benchmark with dedicated A/A controls, and closure of the Stage 4 leftovers MINOR-01/MINOR-02/GAP-03. Wire protocol, APK behaviour, UI and the C++ sidecar are unchanged; ADR-003 keeps the frozen sidecar and defers a Rust DDA/NVENC rewrite.
2. **Gates passed.** `cargo fmt` exit 0, `cargo clippy -D warnings` exit 0, `cargo test --workspace --all-targets --offline` 1114 passed / 0 failed / 0 ignored (26 test results), Python 318 tests OK; independently re-run by the verifier (wave1 1113, wave2 1114, Python 318 OK).
3. **Functional evidence on the real device.** run4: 2406 AUs, 2405 sends, wire 4,403,992 B, fresh 0.9884, phone 120 fps; deviceloss: 3511 AUs / 7,352,168 B across three instances with cumulative stats matching the trace; run9 (H-07): top = client = 24, 18 keyframes, first frame rendered; session-auto (H-08): gdigrab 708 frames / 627 sends, phone 30 fps at 13–14 ms. All traces, `out.json`, `rc.txt` and logcat were independently recomputed.
4. **Fallback.** The native → ddagrab → gdigrab chain was validated on the real device (lead, n=1) and by synthetic probes (including the rebuilt release), never guessing output index 0; ddagrab success through `auto` was not observed on the real device (G1; unit tests and pinned bench arm only).
5. **Benchmark.** P2 steady state within noise, startup/first frame improved by ≈0.67 s, dedicated A/A all within noise (rust 44/44 halves and alternating; old 32/32 each); P3 no regression except native-direct startup/first frame (Rust 1200 ms stability window, also present in legacy Python); ddagrab startup ≈1.43 s faster; gdigrab window-min FPS improved. The evidence supports ADR-003's decision to keep the sidecar (U2 limitation: no Rust DDA/NVENC prototype).
6. **Defects closed.** Three MAJOR-class defects (MAJOR-1/H-04, H-07, H-08) and the earlier H-01, H-02, H-03, H-05 items are closed with code, unit tests and evidence; the independent verifier returned PASS within the Stage 5 boundary with no open BLOCKER/MAJOR; M1–M4 and O13 are closed; O1–O12 (documentation clarifications), G1–G3 and U1–U3 are recorded in §4 and carried forward.
7. **Release.** Artifacts were rebuilt from wave2 source (release `51602A11…`, Setup `6867C0AF…`, APK `508E803D…`); lead fake-root probes pass; the verifier verified artifact/source identity and independently re-ran the release `--version` and `major1` probes (U1 limited). Publication facts are pending in §10.
8. **Residual boundary.** Real-device evidence is lead-collected and verifier-recomputed; synthetic probes are not real-device passes; phone latency is not true panel presentation; soak is ≤56 s; one phone and one host configuration; real UAC install/uninstall is untested; follow-ups are listed in §5.2.

## 9. Audit §10.7 report template mapping

| Template item (Audit §10.7) | Location in this report |
|---|---|
| Conclusion (PASS/FAIL/INCONCLUSIVE + MDE/effect size/CI) | §1.1 (verdict and boundaries), §3.7 (effect sizes, CIs, MDE classes), §3.8 (verifier verdicts), §8 |
| Environment (env.json, hashes, link, invalid rounds) | §3.9 (host, toolchains, phone, sidecars), §3.2 (identity hashes), §3.7 (tested build, environment-final, invalid round excluded, smoke excluded), §6.1 |
| Test matrix and actual effective cfg | §3.1 (26 test targets, 1114 tests; Python 318), §3.2 (probes), §2.7 (arms, windows, n per arm, pinning for ddagrab), §3.7 tables (n=5 or n=3) |
| Results table (P-native/R-host/P-ffmpeg/R-full; metric median [IQR]; pooled percentiles; difference [CI]) | §3.7.2 P2 (R-full vs legacy session), §3.7.3 P3 nd (bare sidecar lower bound vs R-host), §3.7.4 P3 on (R-host vs legacy host on the same sidecar), §3.7.5 P3 dd (ffmpeg ddagrab), §3.7.6 P3 gd (ffmpeg gdigrab). Format note: tables report per-arm mean ± SD over rounds, `diff` = median of paired differences (A−B) with 95% bootstrap CI, MDE, Wilcoxon p and HL estimate in the compare JSON; per-round percentile metrics (enc p50/p90/p99/max, AU gap p50/p90/p99/max, phone latency p50/p90/max) are in the group reports. IQR/pooled-percentile aggregation is not the reporting format of this stage's bench; all numbers trace to `round.json` and compare JSON |
| Latency split and tails/abnormal events | §2.3 (capture → t_stamp → queue → t_send → phone chain; legacy vs new definitions), §3.3 (run4 `stamp_to_send` p50 89 / p90 142 / p99 269 / max 3,209 µs; `send_us` p50 53 / p90 86 / p99 153.8 / max 327 µs; phone p50 12–15 / p90 14–19 / max 40–48 ms), §3.5 (run9 stalled send, slow/dropped 1), §3.7.2 (phone latency/net/iq/codec/dec splits), §4.3 (O2, O7, O11) |
| Raw data list/hashes | §6.1, §3.2, [EVIDENCE-INDEX.md](evidence/stage5/EVIDENCE-INDEX.md) (183 files / 20,956,688 B after publication; 182 listed in the index with sizes and SHA-256); bench raw tree not committed (README states) |
| Deviations / limits / unverified items | §4.1 (H issues), §4.2 (M items), §4.3 (O1–O13), §4.4 (G1–G3, U1–U3, other boundaries), §4.5 (corrections/supersession), §5.2 (next steps) |

All numbers in this report are traceable to the files listed in §6.1 and in [EVIDENCE-INDEX.md](evidence/stage5/EVIDENCE-INDEX.md); no value was fabricated.

## 10. Release facts (back-filled after publication)

> **Status: published.** The facts in this section were back-filled by lead after publication from `dist/auto-release-3.0.0-beta.6.json`, the GitHub API and the CI archive. The pre-publication block is kept for provenance; the table records what was actually published and API-verified.

**Recorded before publication** (verified by lead and the verifier's wave3 review): built 2026-12-18 22:41–22:42 (+08:00) from wave2 source; `dx-app-3.0.0-beta.6.exe` 2,819,072 B SHA-256 `51602A11D25ABA110C7EDECA78FD6121AF0936E938EB0E67F5D0EC8CE48BE127`; `DroidExtend-Setup-3.0.0-beta.6.exe` 41,528,546 B SHA-256 `6867C0AF818DCDA2489E3029BB861D6138C7F80F8CAE54AEE48219176C305BEA`; `DroidExtend.apk` 153,891 B SHA-256 `508E803DE400E87348E61757E64D8F9CB8716691B35FD6EAEFFFC0644D2DAAE2` (versionCode 71 / versionName 3.0.0-beta.6); `release/build-facts.json`; lead fake-root probes in `probes/release/` passed; verifier independently re-ran release `--version --json` and `major1` and read-only audited `auto` (U1 limited).

| Release fact | Value (verified) |
|---|---|
| Version | 3.0.0-beta.6 (prerelease) |
| Git commit (`git rev-parse HEAD`) | `0754ab54f5d93973eae2650adfd86a6d7b34d84e` ("3.0.0-beta.6 —— 阶段 5 云端备份（预发布）"; Stage 5 implementation, evidence, docs and the beta.6 version bump landed as this single release commit via `tools/release.py`; baseline Stage 4 close `2abebe8`). The post-release housekeeping commit only back-fills docs, changelogs, ADR and the evidence index. |
| Git tag | annotated tag `v3.0.0-beta.6` — tag object `ce0840dad1aacfd9ca6d1cbcf24fe30a71b5fd07`, peeled to `0754ab54f5d93973eae2650adfd86a6d7b34d84e` (created through the GitHub API by `tools/release.py`); `rust-rewrite` pushed `2abebe8..0754ab5` |
| GitHub release URL | https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.6 — release id `488089482`; `created_at` 2026-12-18T15:24:54Z, `published_at` 2026-12-18T15:24:59Z (23:24:54–59 +08); `prerelease=true`, `draft=false` |
| Published asset: `dx-app-3.0.0-beta.6.exe` (size / SHA-256) | 2,819,072 B / `51602a11d25aba110c7edeca78fd6121af0936e938eb0e67f5d0ec8ce48be127` (matches the pre-publication build) |
| Published asset: `DroidExtend-Setup-3.0.0-beta.6.exe` (size / SHA-256) | 41,528,546 B / `6867c0af818dcda2489e3029bb861d6138c7f80f8cae54aee48219176c305bea` (matches) |
| Published asset: `DroidExtend.apk` (size / SHA-256) | 153,891 B / `508e803de400e87348e61757e64d8f9cb8716691b35fd6eaefffc0644d2daae2` (matches; versionCode 71 / versionName 3.0.0-beta.6) |
| Published asset: `Stage5-AcceptanceReport-zh.md` (size / SHA-256) | 125,887 B / `48b9c0261c5c15211a9e9ecaf88115d2a2d6e9d5f6ba780f720901035567abfa` (pre-publication copy; the repository report now includes the back-filled §5.3 facts, so its bytes differ) |
| Published asset: `Stage5-AcceptanceReport-en.md` (size / SHA-256) | 121,947 B / `43d851467da58e2e8bc40a6b7c41a84f992f808570f5298c0bb0aa01dad76eb0` (pre-publication copy; this section is back-filled after publication, so repository bytes differ) |
| Published asset: `Stage5-Evidence-and-Rust-Media.zip` (size / SHA-256) | 5,881,563 B / `6c55da60b8caca3cf0e9626626dcebc0e3a1b25a8a4586024467cb60a44f1592` (333 entries; MANIFEST covers 332 files) |
| Release body beta warning (three identical warning lines) | Confirmed: body starts with three `⚠️极度不建议更新该beta版` lines (`warning_lines=3`); `latest=v2.4.9` |
| CI / auto_release result | `Rust CI` run `50326151361` on `head_sha=0754ab54…` (`event=push`, created 2026-12-18T15:24:53Z, updated 15:27:05Z): **success**; job `Rust baseline (fmt, clippy, test, xtask)` all steps success; https://github.com/Blank2007/DroidExtend/actions/runs/50326151361 ; archived `release/github-actions-rust-ci-0754ab5.json` (1,864 B, SHA-256 `20c7f1e51a03…`). `auto_release` summary `release/auto-release-3.0.0-beta.6.json` (1,317 B, SHA-256 `7d56ab0a0f74…`): `checked_at` 2026-12-18T23:26:46+08:00, `prerelease=true`, `warning_lines=3`, 6 assets, `latest=v2.4.9`, `target_commitish=0754ab54…`. |
| Post-publication verification (API checks) | `prerelease=true`, `draft=false`, three warning lines, all 6 assets `uploaded` with matching sizes/SHA-256, `releases/latest` still [v2.4.9](https://github.com/Blank2007/DroidExtend/releases/tag/v2.4.9), the release commit and the post-release documentation/housekeeping commits are pushed (the exact `rust-rewrite` tip at verification time: `e93af73`, release commit `0754ab5`; later pure-documentation wrap-up commits may advance it). `docs/evidence/stage5/release/` now holds 3 files (`build-facts.json` plus the two post-release archives); `EVIDENCE-INDEX.md` regenerated at 23:30 (28,570 B, 182 files / 20,928,118 B excluding itself); evidence tree after publication: 183 files / 20,956,688 B. |
| Verifier-certified hashes vs published assets | Binaries match: published `51602a11…` / `6867c0af…` / `508e803d…` equal §3.9, `release/build-facts.json`, and the verifier's independent release `--version` / `major1` probes. The verifier's final certified debug exe is wave2 `5f7894d4…` (22:26:56); bench and run4/deviceloss/run9 ran on wave1 `64b6af…` (O12). The two report assets are pre-publication copies (with placeholders); after this section is back-filled their repository SHA-256 differs from the uploaded assets — use this section and the repository evidence. |

*Report compiled by `stage5-reporter-en` from the repository evidence; it does not modify code, git state, the phone, the virtual display or any XML/registry state. All figures were cross-checked against the evidence files and the independent verifier report as of 2026-12-18 22:53 +08:00; §10 release facts were back-filled by lead on 2026-12-18 23:35 +08:00.*
