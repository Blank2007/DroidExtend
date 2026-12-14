# DroidExtend Stage 0 Performance Baseline and Test Plan (Stage 0 / 2.4.9)

> Stage 0 baseline document (2026-12-15). Chinese version: [阶段0-性能基线与测试计划.md](阶段0-性能基线与测试计划.md). This document defines only the P0 baseline runner method, fixed configuration, validity rules and S1 freeze rules, **with no real baseline results**. Real-device data is collected by the lead running the runner and written into the stage report; raw samples stay in the output directory. Related documents: [RUST_AUDIT.en.md](RUST_AUDIT.en.md) §10, [STAGE0_CONFIG_FREEZE.en.md](STAGE0_CONFIG_FREEZE.en.md), [PROTOCOL_FREEZE.en.md](PROTOCOL_FREEZE.en.md).

## 0. Purpose, Scope, and Principles

- Purpose: keep the 2.4.9 Python production code unchanged while building a reproducible, auditable P0 baseline collection process that produces legacy-basis latency, frame rate, link and environment data plus an A/A round-to-round noise floor, so the S1 baseline can be frozen before Rust A/B comparison.
- Tooling scope: new `tools/bench/run_p0.py` (P0 runner), `tools/bench/env.py` (environment snapshot), `tools/bench/scene.py` (test pattern and visibility verification), `tools/bench/stats.py` (parsing, statistics and validity helpers), `tools/bench/p0.py` (compatibility alias), `tests/test_bench_stats.py` (synthetic-data unit tests) and this plan; no changes to `host/`, `android/`, other `tools/` directories or production code.
- Principles: never fabricate data. Every number in `summary.json` must trace back to `round_XX/raw.jsonl`, `logcat_raw.txt` or a native raw line; missing metrics are written as `null` with the reason in `gaps`; this document contains no measured values; historical data is for direction only and is not an acceptance line.
- Stage boundaries: P0 = runner + environment/hash/link + legacy 2 s window and DXU1 data + A/A noise floor + 5 rounds x 20 s each for static and dynamic + native perf parsing + frozen legacy baseline; P1 = CPU/GPU/RSS at 1 Hz, true present latency (`host_to_present`), 40-minute long run, cold start/stop, touch timestamps, `fresh_ratio`; P2 = camera ground truth, PresentMon/ETW, phone power/thermal.

## 1. Preconditions and Environment Preparation

### 1.1 Virtual Display Driver (Must Be Installed and Enabled First)

- The VDD driver must be installed and enabled before any real-device P0 run. The runner never installs the driver; `Session.apply_display()` only attaches a display and raises `VddMissing` when the driver is not installed.
- Failure symptom: `run.log` shows `FATAL: VddMissing: 已复制到 C:\VirtualDisplayDriver，等待安装设备` (copied to C:\VirtualDisplayDriver, waiting for device installation), `summary.json` has `status=failed` and `rounds_done=0`, and no round data is produced. `env.json`'s `display.vdd` records driver state; `preflight.json`'s `vdd_declared_mode` only checks the declared mode table and does not prove the driver is usable.
- Fix: in an administrator terminal (or through `D:/probe_test/admin_service.py` with administrator privileges) call `host.vdd.install(elevate=False)`, then confirm `vdd.status()` is ready/enabled and the adapter appears (for example `DISPLAY32`). Example in §10.1.
- If `apply_display()` reports another VDD error or a missing mode, fix the driver/mode table before rerunning; do not modify the runner to bypass it.

### 1.2 Device, APK, and Privileges

- Device: by default `--model 24091RPADC` selects the single matching online physical device; explicitly passing `--serial d1de99c4` is recommended. `PinnedAdb` filters `adb devices` to that serial only and rejects every call carrying another `-s` (including `emulator-5554`); `emulator_allowed=false` is written to the summary; the emulator is never connected.
- APK: `--repo` points to the 2.4.9 copy (default `D:/probe_test/droid-extend`). Preflight compares the installed versionCode with the repo APK: an older phone app gets the repo APK installed; an equal version is not installed (`--reinstall-apk` forces it); a newer phone app blocks the run (uninstall it or pass `--allow-version-mismatch` explicitly, which records a warning).
- Privileges: attaching/detaching the virtual display and changing the display topology require administrator privileges. Two paths: run directly in an administrator terminal, or delegate from a normal shell to a running `admin_service` via `--admin-port 47123` / `--via-admin`.
- Single instance: only one runner may manipulate the display topology at a time. Before running, clear leftover runners, stale `admin_service` processes and orphaned scene windows; do not collect during RDP session switches, display-setting changes or concurrent games/heavy load.

### 1.3 Output Directory and Run Discipline

- `--out` must be outside the repository (`validate_output_dir` rejects paths inside it); the default is `<repo parent>/bench_runs/p0_<mode>_<timestamp>` (for example `D:/probe_test/bench_runs/...`). Pass an explicit, unique directory per run; do not reuse a non-empty directory, so files from different runs never mix.
- Data from failed or invalid rounds must be kept (including `round.json` reasons and raw logs); never delete or overwrite it before rerunning. Rerun into a new directory or new round numbering and explain it in the report.
- During collection keep the same power plan, background load and charging state; avoid other GPU/encoding workloads, screen recording or high-load copies.

## 2. Fixed Main Configuration and Configuration Hash

### 2.1 Main Configuration Table

The table lists the main configuration `MAIN_SESSION_CONFIG`. Effective values are also written to `config.json`, `env.json`'s `bench.config`, and `round.json`'s `capture_cfg` and `backend_used`.

| Parameter | Main value | Notes |
| --- | --- | --- |
| `mode` | `extend` | Extended desktop; virtual display to the right of the primary |
| `position` | `right` | Used with `pos_x=0` and `pos_y=0`; the actual rect is returned by `apply_display()` and recorded |
| `width` / `height` | `2560` / `1600` | Main baseline resolution; overridable for matrices |
| `hz` | `120` | Virtual display refresh rate |
| `fps` | `120` | Capture/encode target frame rate |
| `encoder` | `h264_nvenc` | NVIDIA hardware encoder |
| `rate_control` | `vbr` | VBR |
| `quality` | `20` | CQ 20 |
| `bitrate_mbps` | `40` | 40 Mbps bitrate cap; link must be >= 2x, i.e. >= 80 Mbps |
| `preset` | `p1` | NVENC P1 |
| `gop` | `0` | Native: infinite GOP + on-demand IDR; see §2.2 |
| `draw_mouse` | `false` | No mouse drawn in the video baseline |
| `touch` | `false` | Touch/pointer injection disabled |
| `backend` | `auto` | Native preferred, ffmpeg fallback; actual value in `backend_used` |
| `match_phone` | `false` | Do not force matching the phone panel |
| `auto_launch` | `false` | The runner controls force-stop/start so no automatic flow interferes |
| `install_apk` | `true` | Allow installing the repo APK |
| `reinstall_apk` | `false` | No forced reinstall by default; `--reinstall-apk` enables it |
| `spatial_aq` | `true` | Spatial AQ on; written to effective parameters |
| `pos_x` / `pos_y` / `monitor` | `0` / `0` / `""` | Position and monitor are resolved by `apply_display()` and the actual rect is recorded |

### 2.2 GOP, Backend, and Effective Parameters

- For the native backend, `gop=0` means an infinite GOP; IDR frames are requested on demand only through `Capture.request_idr()` (2.4.0 semantics). The ffmpeg fallback cannot use an infinite GOP and actually uses `gop=max(1,fps)` (1 s at 120 fps). Every round records `backends.configured/used/native_available/gop_config/gop_effective_note` and `backend_used`.
- A round whose `backend_used` is not native cannot serve as `P-native` main-baseline/S1 data (it may be reported as a `P-ffmpeg` observation) and must be labelled explicitly.
- Effective encoding parameters also include single-frame VBV = `bitrate/fps*4`, `zeroReorderDelay=1`, `enableLookahead=0`, `spatial_aq` and others; use the values actually recorded in `capture_cfg` and `config.json`, never UI form values or `DEFAULTS`.
- `config_sha256` is the SHA-256 of the canonical JSON (sorted keys, separators `,` and `:`, UTF-8) of the session configuration (the `MAIN_SESSION_CONFIG` dictionary after `--config-json` and geometry CLI overrides and validation). It does **not** include `scene` seed/tolerance, `sample_interval_s` or `notes`; scene parameters are recorded separately in `config.json`, `scene_ready.json` and `round.json`. Freezing S1 locks both `config_sha256` and the scene parameters (see §9).

### 2.3 Overrides and Configuration Hash

- Command-line `--width/--height/--hz/--fps` override the corresponding geometry and frame-rate fields and take precedence over `--config-json`; all other fields are overridden through `--config-json` (`--reinstall-apk` and `--notes` are merged too).
- `--config-json` accepts two layouts: flat (top-level session keys plus `scene`/`sample_interval_s`/`notes`), or nested `{"session": {...}, "scene": {...}, ...}`. Unknown session keys, unknown scene keys and unknown top-level keys all fail. Allowed `scene` keys: `seed`, `tolerance`, `require_monitor_exact`, `title`.
- Any change to a non-main setting (geometry, bitrate, quality, preset, scene seed/tolerance, etc.) produces a different experiment label; reports must record both `config_sha256` and the overrides, and must never merge it with the S1 main configuration.

## 3. Scene Definition and Visibility Verification

### 3.1 Static Scene (Still Pattern + 1 Hz Heartbeat)

- Static mode (`--mode static`, `scene.py` without `--anim`): the picture stays essentially still and contains colour bars, colour blocks, a grid, a five-digit counter, the `DROIDEXTEND STAGE-0 STATIC` text, a bottom palette, two 64x64 calibration patches at top-left and bottom-right (four 32x32 quadrants each), and a **1 Hz 8x8 heartbeat square**.
- Heartbeat square: 24 px up-left of the bottom-right calibration patch; at 2560x1600 its rect is `x=2472..2480, y=1512..1520` (bottom-right calibration patch is `2496..2560, 1536..1600`), so it never overlaps the patch. Palette `#ffffff`, `#ff5252`, `#40c4ff`, `#ffd740`; first colour change 250 ms after the window appears, then once every 1000 ms. The `heartbeat` field of `scene_ready.json` records geometry and palette.
- The static scene is not "zero updates": the heartbeat guarantees at least one new desktop frame per second on the virtual display so DXGI Desktop Duplication keeps producing fresh frames; everything else is still and used for the static latency/bitrate baseline. Any experiment that removes updates or changes heartbeat frequency/position must be labelled as a different scene and cannot enter S1.

### 3.2 Dynamic Scene

- Dynamic mode (`--mode dynamic`, `scene.py --anim`): on top of the static pattern, `root.after(16, ...)` redraws at about 60 fps: colour bars scroll and alternate colours, a white band moves vertically, a yellow marker block moves on an ellipse, the counter and timestamp update, and colour blocks change colour. It verifies that decoding/rendering keeps up and exercises high-motion bitrate. Dynamic and static are reported and frozen independently and do not substitute for each other.

### 3.3 Window, DPI, and Pixel Verification

- Scene window: Tk borderless (`overrideredirect(True)`), topmost (`-topmost`), with size and position exactly equal to the virtual display rect returned by `Session.apply_display()`; the window is really shown on the virtual display in both static and dynamic modes.
- DPI: both the runner (at import time) and the scene process (before creating the window) set per-monitor-v2 DPI awareness, so `GetWindowRect` and GDI sampling use physical pixels; `env.json`'s `display.dpi_aware` records the actual awareness mode. Otherwise a non-DPI-aware process virtualises virtual-display coordinates on a scaled primary desktop and `rect_ok` fails falsely.
- Readiness verification (`scene.verify_visible`): `FindWindowW` finds the titled window; checks `IsWindowVisible`; window rect exactly equals the expected rect; `WS_EX_TOPMOST`; the `MonitorFromWindow` monitor rect contains the window (with the default `require_monitor_exact=true` it must equal the virtual-display rect exactly); GDI `BitBlt` samples the centres of the 8 calibration quadrants and RGB must be within `tolerance` (default 48) of expected. Only when all pass is `scene_ready.json` written with `verified=true`; on timeout it is written with `verified=false` and the failed checks.
- The runner verifies the scene at measurement start and end (`scene_at_start`, `scene_at_end`); failure invalidates the round (`scene_not_visible_at_start/end`). During startup/verification transient mapping failures are retried up to 8 times (100 ms each); after that the window is restored to topmost and verified once more. `--no-monitor-exact` is for debugging only and must not be used for S1.

### 3.4 Known Edge Defect: Pure-Static Virtual Display Starves Native Capture

- Symptom: when the virtual display is completely still (no clock, cursor or other desktop update), native `DroidCapture` skips the first fresh frame at startup and never sets `have_content` (`DroidCapture.cpp:1461-1474`). No new DDA frame is then available to encode, stdout produces no bytes, host `capture.stalled(3.0)` declares capture stalled ("采集卡住" (capture stalled)) and restarts it repeatedly, so the phone never receives frames (`stream_not_ready`).
- Workaround: the static scene includes the 1 Hz 8x8 heartbeat above, so DDA delivers at least one fresh frame per second. After swallowing the first frame, native capture receives the second within about 2 s at the latest and starts encoding/repeating, below the 3 s stall threshold. The heartbeat changes only 8x8 pixels and never touches the calibration patches, so pixel verification and screenshot comparison are unaffected.
- Classification: this is a native-capture defect at the pure-static virtual-display edge (not a bench data problem). This stage does not modify production code; record it in the stage report `limitations/findings` and as a P1/follow-up native fix item (for example fixing first-frame skip and `have_content` semantics). Until it is fixed, any static baseline must use the heartbeat scene definition and say so in the report.
 - Trial-run background (not an S1 baseline conclusion; do not cite on its own): in rule-calibration device runs, static and dynamic legacy-basis distributions differed clearly: static `old_latency` about 34-37 ms, `dec_ms` about 22-26 ms, `codec_ms` about 16-17 ms and host bitrate about 0.76 Mbps; dynamic about 14-16 ms, `dec_ms` about 13-16 ms, `codec_ms` about 10 ms and 10-12 Mbps; host encoding was about 2.1-2.3 ms and `net_ms` 0-2 ms in both. The static scene has almost only the 1 Hz heartbeat and tiny repeated P frames, while the dynamic scene changes substantially every frame; `codec_ms` is the median from host encoded bytes to just before the phone's `releaseOutputBuffer`, not pure decode time. The root cause of the difference (frame content/bitrate, intra-window waiting, decode/render queueing, etc.) must be located in stage 5 on-device instrumentation; this plan draws no conclusion from it, and the stage report gives the formal S1 values and interpretation.

## 4. Single-Round Flow, Warmup, and Timing

- Run-level flow: `linkspeed before` (once, 6 s measurement) -> `apply_display()` creates the virtual display (2560x1600@120, right of primary) -> launch scene and wait until visible -> collect rounds -> stop scene, `Session.stop(restore_display=True)` releases VDD -> `linkspeed after` (once) -> write `summary.json`.
- Single-round steps in order:
  1. Unlock the phone: loop `KEYCODE_WAKEUP` + `wm dismiss-keyguard`, read `dumpsys window | grep isKeyguardShowing`, swipe when still locked; record `unlock`.
  2. `am force-stop` then start `com.droidextend/.MainActivity`; record `app_start`.
  3. `adb logcat -c` clears logs, then start `adb logcat -v epoch -s DroidExtend:V`; raw lines go to `round_XX/logcat_raw.txt` with epoch timestamps so they can be split by measurement window.
  4. Wait 1 s, call `Session.start_stream()` and wait up to `--start-timeout` (default 25 s) for readiness: server connected, capture object present, capture has received frames, at least one phone `perf` line; record `handshake`, `backend_used`, `stream_fps`.
  5. Warmup: `warmup_effective = ceil(warmup / sample_interval) * sample_interval`. The default 5 s aligns to the 2 s grid as 6 s. Warmup is excluded from latency/frame-rate aggregation.
  6. Measurement start aligns to the timestamp of the first phone 2 s `perf` window at or after warmup end (boundary wait limit +8 s). The phone logs a `perf` line only on every 5th 2 s report (about every 10 s; also when dropping), so a clean round may not see a new line within 8 s. On timeout the measurement start moves forward to the baseline snapshot time (about `warmup_end+8 s`) with a `perf_boundary_timeout` warning and `boundary_shift_s`, instead of back-dating the start to `warmup_end`. Default duration is 20 s; `measure_end = measure_start + duration`.
  7. Take a host window sample every 2 s (20 s yields 10 window samples; extra `DXU1` client reports are stored as `dxu1_only` samples): record `capture_fps`, `capture_fps_cumulative`, `host{fps,mbps}`, `client{stats,at_epoch}`, `capture{frames,bytes,dropped}`, `backend_used`, `stream_fps`. Samples follow the grid `measure_start + k x 2 s`; if polling or I/O blocks past a whole grid period, the missed grid points are skipped and one sample is taken at the real elapsed time (`sample_tick`) instead of firing a burst of catch-up samples at the same instant. `capture_fps` is the frame-count delta over the real `local_epoch` delta between adjacent samples, and the frame-counter baseline snapshot time is aligned with `prev_sample_ts`.
  8. Drain/take a final sample at the end, verify the scene at measurement end, stop the logcat collector, call `Session.stop(restore_display=False)` to stop only streaming and the app while keeping VDD and the scene window for the next round, write `round.json`, `raw.jsonl` and log copies, and compute metrics and validity.
- No extra sleep between rounds; each round force-stops/starts the app and clears/reopens logcat so events and statistics never leak across rounds. `apply_display()` runs once at the start and the same virtual display is reused across rounds; if the scene exits unexpectedly it is restored/restarted and a `scene_exited` anomaly is recorded (round invalid).
- Timing basis: latency is the legacy `old_latency` (host reads encoded bytes -> before the phone calls `releaseOutputBuffer`); it excludes capture, GPU conversion, NVENC, queueing, Surface composition/vsync and true present, and must never be described as "true present latency".

## 5. Fairness Constraints and Comparison Groups

Comparison groups (change one factor at a time; see audit §10.4):

| Group | Host layer | Capture/encode backend | APK | Purpose |
| --- | --- | --- | --- | --- |
| `P-native` | Current Python 2.4.9 | C++ `DroidCapture` (native) | Same APK | **Main control for the Rust host rewrite**; P0/S1 collection target |
| `R-host` | Rust host | Same C++ `DroidCapture` | Same APK | Isolate host orchestration/protocol/send gains |
| `P-ffmpeg` | Current Python | ffmpeg `ddagrab` | Same APK | Legacy pipeline/capture-encode control |
| `R-full` | Rust host | Rust capture/encode (if implemented) | Same APK | Validate capture gains separately; not mixed into R-host conclusions |
| `A/A` | Any fixed version repeated | Same | Same APK | Determine the noise floor |

- P0 runs only `P-native` with the static and dynamic main configurations; the A/A noise floor is computed from round-to-round dispersion of the same configuration (see §6.3), not a separate A/A replay arm. `P-ffmpeg`, `R-host` and `R-full` later reuse the same runner, configuration hash and aggregation script.
- Seven hard fairness constraints:
  1. Same machine, GPU, driver, OS build, power plan, VDD version and mode table, display topology; record `backend_used` every round.
  2. Same cable and USB port; link speed is measured once before and once after the run (current P0 runner; audit asks per round, P1 may make it per round). A link below 2x the bitrate cap (40 Mbps -> >= 80 Mbps) or a before/after change > 20% invalidates the round/batch and requires a rerun; a change > 10% requires review.
  3. Same phone, APK (versionCode + sha256), Android build, refresh rate, power-saving and thermal settings; clean background, uniform charging state and idle time between rounds.
  4. Same effective encoding parameters, scene, log level and build type (release, LTO, no debugger, fixed binary hash); UI defaults never replace actual values.
  5. Same measurement points and aggregation script; both A and B keep raw per-sample data; never mix the legacy logcat basis with the new present basis, or percentiles from different windows/versions.
  6. Balanced round order (ABBA/randomised) completed on the same day; establish the A/A noise floor first; change one factor at a time.
  7. Rerun invalid rounds instead of cherry-picking the best; keep all raw data including invalid rounds and their reasons.
- Reporting discipline: never report only the best value, never mix surviving 2.0.0/2.1.0 samples, never treat one throttling log line as a whole-round conclusion; every number must trace to raw samples.

## 6. Invalid-Round Rules and A/A Noise Floor

### 6.1 Automatic Runner Checks

- A valid round has `ok=true` and `invalid=false`; `ok` means no error and no invalid reasons. Invalid reasons are written as machine-readable strings to `round.json`'s `invalid_reasons` and summarised in `summary.json`'s `failure_reasons.invalid_reason_codes` and `rounds[].invalid_reasons`.
 - P0 rules distinguish hard events, soft events and baseline-tolerated items; `summary.validity_rules` (schema `droidextend.bench.p0.validity_rules/1`) records the complete rules, thresholds and `baseline_vs_acceptance` notes.
 - Automatic invalid reasons:

| Category | Reason string | Trigger |
| --- | --- | --- |
| Round failure | `round_failed`, `measurement_incomplete` | Round exception or incomplete measurement |
| Hard events | `event:<kind>=n` | Any `INVALID_EVENT_KINDS` inside the measurement window: `behind`, `clock_fix`, `clock_fix_early`, `no_surface`, `no_sps_pps`, `decoder_configure_failed` |
| Drop limit exceeded | `phone_dropped_out_gross=delta=...,drop_rate=...,frames=...,max_frames=60,max_rate=0.02` | Measurement-window `dropped_out` delta > 60 frames, or `drop_rate = delta / frames_in_windows` > 2% (`frames_in_windows` is the sum of `samples=` over measurement-window phone `perf` lines); either condition invalidates the round. When `frames` is missing only the 60-frame cap applies and `drop_rate/frames` are written as `na` |
| Skips/native drops | `phone_skipped_delta`, `native_dropped_delta`, `native_dropped_single_window` | `skipped` delta > 0, native `dropped` delta > 0, or native drops in a single window; these remain strictly invalid |
| Insufficient samples | `insufficient_phone_perf_windows=N<M`, `insufficient_capture_samples=N<M`, `insufficient_dxu1_reports=N<M` | Phone perf windows, host window samples or DXU1 reports below threshold; defaults `min_phone_windows=2`, `min_samples=5`, `min_dxu1_reports=5`, overridable with `--min-phone-windows/--min-samples/--min-dxu1-reports` |
| Session/capture anomaly | `anomaly:<code>` | `INVALID_ANOMALY_CODES`: `session_fatal`, `client_down`, `capture_missing`, `capture_dead`, `capture_stalled`, `capture_replaced`, `scene_exited`, `server_gone` |
| Scene not visible | `scene_not_visible_at_start`, `scene_not_visible_at_end` | `scene.verify_visible` fails at measurement start/end |

 - Soft events and baseline-tolerated items **do not** produce invalid reasons: `clock_resync` is a `SOFT_EVENT_KINDS` event (2.4.9 `StreamClient` actively resyncs and requests an IDR when the clock drift exceeds its threshold; device trial runs saw several per round) and is recorded in `headline.soft_events` and `baseline_tolerated.clock_resync`; `dropped_windows` (the number of windows flagged `(dropped decoded frames)`) and in-limit `dropped_out` are informational fields recorded as `dropped_out_rate`, `dropped_windows` and `baseline_tolerated`; `dropped_windows` alone never invalidates a round.
 - Notes: hard-event and drop counters are evaluated on the measurement window (`events_window`); anomalies (capture restart, scene exit, server disconnect) are collected over the whole round including startup and warmup, and any anomaly invalidates the round. `input_queue_full` is a warning event (`WARN_EVENT_KINDS`) recorded in `events`/`warnings`; it does not automatically invalidate, but if it persists or is frequent in the measurement window or comes with drops, analysis must mark the round invalid and rerun.
 - Baseline transparency: top-level `baseline_tolerated` in `summary.json` aggregates **all completed rounds** (valid and invalid): `clock_resync` count/per round/per minute, `dropped_out` delta/per round, `dropped_windows`, `drop_rate`, `frames_in_windows` and per-round details; `round.json` also carries that round's `baseline_tolerated`. `failure_reasons` does not list in-range tolerated items as failures; tolerances disclose 2.4.9's inherent behaviour honestly and do not change S1 reporting.
 - P0 tolerance is not relaxed Rust acceptance: Rust acceptance targets remain strict per audit §10.6: after warmup, `behind`, `clock_fix`, `clock_resync` and `skipping` must all be 0, and `dropped_out` must be <= the Python baseline and <= 0.5%. P0 `clock_resync` and low-rate `dropped_out` statistics are reported with S1 as the baseline values for Rust comparison; P0 tolerances must never replace acceptance thresholds.
- Invalid rounds are still fully written to `rounds[]` and to disk (reason, error trace, capture tail, logs) and are excluded from `aggregate` and `aa_noise_floor`.

### 6.2 Analysis-Side Checks and Reruns

The following are judged at analysis/report time (the runner records the data but does not reclassify beyond its automatic rules):

- Drops and soft events: if `dropped_out` or `clock_resync` stays below the automatic thresholds but is clearly above other rounds/environment baselines in the batch, or `clock_resync` appears together with `behind`/`clock_fix`, or `dropped_windows` persists, analysis must review and mark the round invalid/rerun; in-range `dropped_out` (<= 60 frames and <= 2%) and `clock_resync` alone do not invalidate, but their frequency and rate must be disclosed in the report.
- Link: before/after `linkspeed` below 80 Mbps, before/after difference > 20% (> 10% needs review), or `--skip-link` used for S1 collection;
- Environment: GPU thermal throttling, heavy background load, display mode/APK/runner/binary hash mismatch with records, missing or incomplete `env.json`, unexpected VDD state;
- Rounds: not completed on the same day, configuration hash/scene parameters changed, too few valid rounds;
- Events: `input_queue_full` persistent/frequent, or manual review finds abnormal logs.

Rerun rule: keep invalid rounds; with the same configuration, environment and run discipline, add rounds until each mode has >= 5 valid rounds; never cherry-pick the best rounds and never delete invalid rounds. If the environment changes (driver, cable, phone, APK, configuration), discard the whole batch and rerun; do not splice batches. Added rounds merged with existing valid rounds must share the same batch and environment; recompute and report `baseline_tolerated` in the S1 report.

### 6.3 A/A Noise Floor

- The P0 A/A noise floor is the round-to-round dispersion among valid P0 rounds of the same fixed main configuration (not a separate A/A replay arm; P1 may add dedicated A/A replays). `summary.json`'s `aa_noise_floor` records `source`, `method`, `n_valid_rounds`, `reliable` and per-metric results.
- `aa_noise_floor` uses valid rounds only; `baseline_tolerated` covers all completed rounds, and the two are reported separately. Rounds invalidated by `phone_dropped_out_gross`, hard events or anomalies must not enter A/A.
- Per-round headline metrics included in A/A (`AA_DEFAULT_METRICS`): `old_latency_p50_ms`, `old_latency_p90_ms`, `old_latency_max_ms`, `capture_fps_mean`, `client_recv_fps_mean`, `client_shown_fps_mean`, `host_mbps_mean`.
- Each metric is computed across valid rounds: `n`, `mean`, sample standard deviation `sd` (n-1), `cv`/`cv_pct`, `min`/`max`/`range`, percentiles, `mde = max(2 * SD, mde_floor)`, `mde_floor`, `mde_rule`, `sd_method`, `round_values`, `n_rounds`, `reliable`. Latency metrics use `mde_floor=1.0 ms` and other metrics `0.0`; `reliable` requires >= 3 valid rounds, and fewer than 3 records a `waiver_note` (indicative only).
- The P0 target is 5 valid rounds per mode; if fewer than 5 valid rounds exist or the MDE is clearly too large (for example latency MDE exceeds the effect of interest), collect more rounds until decidable before freezing S1, and report MDE, SD/CV and round count. Never delete rounds just to lower SD.

## 7. Metric Definitions, Percentiles, and Known Gaps

### 7.1 Legacy Basis and Split Metrics

| Metric | Definition and source | Status/gap |
| --- | --- | --- |
| `old_latency_p50_ms` | Run-level median (app percentile algorithm) of the `latency_p50` values from unique 2 s `DXU1` reports; without DXU1, falls back to the median of phone `perf` window `latency_p50_ms` values, with `p50_source` recorded | Available in P0; legacy basis |
| `old_latency_p90_ms` | App p50 (median) of `latency_p90_ms` across measurement-window `perf` lines | Available in P0; legacy basis |
| `old_latency_max_ms` | Maximum of `latency_max_ms` across `perf` lines | Available in P0; legacy basis |
| `old_latency_p99_ms` | No raw per-frame latency; cannot be computed | Always `null`; `gaps.old_latency_p99_ms` states P1 per-frame instrumentation is needed |
| `net_ms_median` / `iq_ms_median` / `dec_ms_median` / `codec_ms_median` | Medians of phone `perf` window split fields | Available; medians of window values are not strictly additive |
| `capture_fps_mean/min/p50/n`, `host_fps_mean`, `host_mbps_mean` | Host 2 s window capture frame rate and captured-byte bitrate | Available in P0 |
| `client_recv_fps_mean/min`, `client_shown_fps_mean/min`, `client_mbps_mean`, `client_reports` | From `DXU1` client reports, deduplicated by `at_epoch` | Available in P0; both `shown` and `recv` are recorded |
| `fresh_ratio` | Fraction of frames carrying genuinely fresh content | Always `null`; no per-frame fresh marker in P0, implemented in P1; see `gaps.fresh_ratio` |
| `true_present_p50_ms` | True present latency (`host_to_present`) | Always `null`; needs P1 SurfaceFlinger/FrameTimeline/camera calibration; see `gaps.true_present_p50_ms` |
| `dropped_out_rate` / `dropped_windows` / `frames_in_windows` | `drop_rate = dropped_out delta / frames_in_windows`; `frames_in_windows` is the sum of `samples=` over measurement-window phone `perf` lines; `dropped_windows` counts windows flagged `(dropped decoded frames)` | Available in P0; denominator convention in `phone_perf.drop_rate_denominator`, tolerance thresholds in §6.1 |
| `soft_events` / `invalid_events` / `hard_events` / `events_total` | Counts of soft events (`clock_resync`), invalid events, hard events and all events in the measurement window | Available in P0; `clock_resync` does not invalidate a round; see §6.1 |
| native perf | `DroidCapture` stderr 5 s window: fps, mbps, enc p50/p90/max, acq_gap, repeats, dropped | Runner snapshots the stderr tail periodically, deduplicates and writes `native_perf_all.jsonl`; its 5 s window differs from the phone 2 s window and is not mixed directly |

 - `codec_ms` is roughly one frame interval and `net_ms` depends on the link; the denominator of `dropped_out_rate` is the sum of `samples=` in the measurement window, not the window count or frame count; `dropped_out`, `skipped`, `hard_events` and `soft_events` all record absolute counts and deltas, and reports must give denominators and round-level summaries.

### 7.2 Percentile Algorithms and Cross-Checks

Three definitions coexist and the algorithm used must be stated:

- App basis (matches Android `VideoDecoder.percentileMs`): sorted array index `floor((n-1)*p/100 + 0.5)` (Java `Math.round` half-up); `summary` and `headline` `p50/p90/p99` use this basis.
- Nearest-rank basis: sorted array index `ceil(p/100 * n) - 1` (clamped; `p<=0` yields the minimum); `summarize` also emits `p50_nr/p90_nr/p99_nr` for cross-checking.
- Native C++ basis (`DroidCapture.cpp`): sorted array index `floor((n-1)*p/100)`; used only to understand native output and never mixed with the legacy basis.

Example (n=10, values 1..10): app p50=6, nearest-rank p50=5; app p90=9, nearest-rank p90=9; app p99=10, nearest-rank p99=10. Reports should give both bases or explain the difference so a one-sample p50 shift is not mistaken for a regression.

Per round and aggregation: each round first computes round-level p50/p90/max and means from windows/reports; `aggregate` summarises headline values across valid rounds only (`summarize` gives n/mean/sd/cv/min/max/range/p50/p90/p99 plus nearest-rank cross-checks and valid-round counts); every round's raw values stay in `rounds[]` so pooled percentiles and round-median [IQR] can be recomputed.

### 7.3 Aggregation Rules and Gaps

- `aggregate_valid_rounds` uses only `ok && !invalid` rounds; `n_total_rounds` records planned/completed rounds and `n_valid_rounds_with_value` records how many valid values a metric has.
- All missing values are explicitly `null` with the reason in `summary.gaps` and `round.json`; never fill them with 0, guesses or historical values.
- Reports must distinguish per-round values, valid-round aggregation (mean/median/range) and A/A MDE; label p99, `fresh_ratio`, `true_present`, CPU/GPU/RSS, cold start, 40-minute long run and P-ffmpeg/R-host results as "not collected/not verified", never substituting legacy or historical data.

## 8. Environment Recording and Data Directory Structure

### 8.1 env.json and config.json

- `env.json` (`droidextend.bench.env/1`) is collected read-only by `tools/bench/env.py`; the runner appends a `bench` block. Main fields:
  - Top level: `schema`, `collector_version`, `run_id`, `collected_at/epoch`, `repo{path, app_version, git}`, `os`, `permissions{is_admin, admin_service}`, `device{selection, devices, phone, linkspeed, serial, model}`, `display{monitors, bounds, dpi_aware, vdd, vdd_declared{sizes, rates, mode_count}, vdd_settings_path, errors}`, `apk`, `artifacts`, `cwd/out_dir`, `notes`, `warnings`.
- `bench`: `runner`, `runner_version`, `run_id`, `mode`, `config` (including actual `actual_display_rect`), `config_sha256`, `config_hash_rule`, `rounds_planned`, `duration_s`, `warmup_s`, `warmup_effective_s`, `sample_interval_s`, `scene`, `serial_pinned`, `emulator_allowed`, `pinned_adb`, `linkspeed_before/after`, `started_at/finished_at`, `status`, `rounds_done`, `rounds_valid`.
 - `config.json`: resolved main configuration (including CLI/`--config-json` overrides), `config_sha256`, scene parameters, sample interval, sample thresholds (`min_phone_windows`/`min_samples`/`min_dxu1_reports`), `validity_rules`, `notes` and hash rule; it proves the effective configuration and must not merely record UI defaults. `config_sha256` is computed only from the canonical JSON of `session_cfg`; sample thresholds and scene parameters are recorded separately.
- `env.json` is written once at run start and updated at run end with `linkspeed_after/finished_at/status/rounds`; `summary.json` records `env_sha256` pointing to the final `env.json` for tamper-evident checking.

### 8.2 Output Files and summary.json

Output directory (default `D:/probe_test/bench_runs/p0_<mode>_<timestamp>` or explicit `--out`) layout:

```
<out>/
  config.json
  env.json
  preflight.json          (preflight only)
  run.log
  scene.log
  scene_ready.json
  summary.json
  round_01/
    round.json
    raw.jsonl
    logcat_raw.txt
    events_all.jsonl
    phone_perf_all.jsonl
    native_perf_all.jsonl
    capture_stderr_tail.txt
  round_02/
    ...
```

 - `summary.json` (`droidextend.bench.p0.summary/1`) top-level fields: `schema`, `runner`, `runner_version`, `run_id`, `generated_at/epoch`, `status` (`completed/failed/partial`), `mode`, `repo`, `app_version`, `serial`, `model`, `device_selection`, `pinned_adb`, `emulator_allowed`, `config_sha256`, `config_file`, `env_file`, `env_sha256`, `rounds_planned`, `rounds_done`, `valid_rounds`, `invalid_rounds`, `duration_s`, `warmup_s`, `warmup_effective_s`, `sample_interval_s`, `min_phone_windows`, `min_samples`, `min_dxu1_reports`, `validity_rules`, `baseline_tolerated`, `scene`, `display{requested, rect, source, warnings}`, `top_error`, `warnings`, `linkspeed{before, after, mbps_samples, min_mbps, max_mbps, mean_mbps, unit_note}`, `failure_reasons{error_codes, invalid_reason_codes, failed_rounds}`, `rounds[]`, `aggregate`, `aa_noise_floor`, `gaps`, `artifacts`.
 - `rounds[]` keeps a summary of every round including invalid ones: `round`, `ok`, `invalid`, `invalid_reasons`, `error`, `warnings`, `duration_s/measure_span_s/warmup_s/warmup_effective_s/boundary_source`, `backend_used`, `stream_fps`, `handshake`, `unlock`, `scene`, sample/window/report/event counts (`samples/window_samples/phone_windows/native_windows/dxu1_reports/events_window`), `anomalies`, `baseline_tolerated`, `old_latency`, `headline`, `files`. The full per-round record lives in `round_XX/round.json`, which additionally contains `boundary_shift_s`, `capture_cfg`, `scene_at_start/end`, `app_start`, `ready`, `metrics`, `metrics_inputs`, `backends`, `capture_tail`, `capture_stats_final`, `stream_stats_final`, `ever_client`, etc.
 - `validity_rules` records hard/soft/invalid/warn event sets, drop policy (`max_drop_frames=60`, `max_drop_rate=0.02`, `drop_rate_denominator`), sample thresholds, `baseline_vs_acceptance` and failure-reason extraction rules; `baseline_tolerated` aggregates tolerated items over all completed rounds: `clock_resync` (total/per round/per minute), `dropped_out` (total/per round), `dropped_windows`, `frames_in_windows`, `drop_rate`, `measure_seconds_total`, `max_drop_frames`, `max_drop_rate` and per-round details, so the S1 report can disclose 2.4.9's inherent behaviour.
- `linkspeed`: `linkspeed.measure(adb, serial, seconds=6)` reports `mbps = confirmed_bytes*8/1048576/elapsed` (MiB-based, about 5% above decimal Mbps); `unit_note` records that convention and `verdict` gives the verdict text. The link is environment metadata only; the runner does not auto-invalidate rounds on link, and analysis applies §6.2.

### 8.3 Raw Data and Log Formats

- `raw.jsonl`: one sample per line. A window sample has `sample_kind="window"`, `elapsed_s`, `local_epoch/local_time`, `capture_fps`, `capture_fps_cumulative`, `host{fps,mbps}`, `client{stats,at_epoch}`, `capture{frames,bytes,dropped}`, `backend_used`, `stream_fps`. Client reports arriving outside a window are stored separately with `sample_kind="dxu1_only"` (with `client{stats,at_epoch}` and `elapsed_s=duration`), without fabricating host fields.
- `logcat_raw.txt`: raw lines from `adb logcat -v epoch -s DroidExtend:V`, keeping all `DroidExtend`-tagged phone logs (`VideoDecoder`, `StreamClient`, `AppLog`, etc.). `events_all.jsonl` and `phone_perf_all.jsonl` hold all parsed events/phone perf lines (with `raw` source text); `events_window` is the measurement-window subset only.
- Phone perf line fields (actual `StreamClient.java` format): `perf fps=... mbps=... latency_p50_ms=... latency_p90_ms=... latency_max_ms=... dropped_out=... skipped=... net_ms=... dec_ms=... iq_ms=... codec_ms=... samples=...`, optionally followed by `(dropped decoded frames)`. The `handshake` line is `handshake WxH@fps skew=<n>us note=...` (per 2.4.9 source; `stats.parse_event` accepts the `us` suffix).
- `native_perf_all.jsonl`: `DroidCapture` stderr 5 s window perf lines (`enc_ms`, `acq_gap`, `repeats`, `dropped` and other raw fields), snapshotted every second from the stderr tail and deduplicated by the runner; `capture_stderr_tail.txt` keeps the raw tail at round end.
- All raw files are UTF-8; `summary.json`, `config.json` and `env.json` use 2-space indentation and a trailing newline; logs and raw files append UTF-8 + LF. Data directories live outside the git repository; archiving records the file list and SHA-256 (report template requirement).

## 9. S1 Freeze Rules

### 9.1 Definition of S1

**S1** is the 2.4.9 Python baseline (`P-native`, with static and dynamic as separate groups) measured and frozen by this P0 runner under the fixed main configuration and specified environment. It includes valid per-round values, aggregate statistics, the A/A noise floor, environment/hash/link records and the gap list. S1 is the sole absolute anchor for later Rust acceptance thresholds; historical 2.4.0/2.1.1 data and P-ffmpeg are reference only and do not replace S1.

### 9.2 Freeze Gates

1. Configuration: main configuration and scene parameters (seed=185, tolerance=48, monitor-exact, 2 s sampling, 20 s x 5 rounds) are fixed; `config_sha256`, `env_sha256`, APK versionCode/versionName, repo git and binary hashes are complete and consistent.
2. Rounds: static and dynamic each have >= 5 valid rounds (20 s each, completed on the same day); invalid and failed rounds are kept with reasons; per-round raw files for valid rounds are complete. The P-native main baseline requires `backend_used=native`; ffmpeg fallback rounds belong to `P-ffmpeg` and do not enter S1. The 1080p60 compatibility matrix is a separate group using a 30 s measurement window (§10.4) and is not merged into the 20 s S1 main baseline.
3. Validity: no automatic invalid reasons (§6.1); no `behind`, `clock_fix`, `clock_fix_early`, `no_surface`, `no_sps_pps` or `decoder_configure_failed` hard events in the measurement window, `skipped=0` and native `dropped=0`; `dropped_out` delta <= 60 frames and `drop_rate` <= 2%; the scene is visible at start and end; warnings such as `input_queue_full` are reviewed and have no material impact. `clock_resync` and in-limit `dropped_out` are 2.4.9 baseline-tolerated items and are not required to be zero, but the stage report and S1 must give per-round and aggregate values from `baseline_tolerated` (including `clock_resync` per minute and `drop_rate`).
4. Link: both before and after runs measure >= 80 Mbps with a difference <= 10% (>10% review, >20% invalid); `--skip-link` was not used.
5. A/A: >= 3 valid rounds per mode (target 5) and `aa_noise_floor.reliable=true`; report SD/CV/MDE. If the MDE is too large to separate the effect of interest (audit suggests latency MDE around max(2xSD, 1 ms)), add rounds or improve the environment before freezing.
6. Environment: `env.json` is complete (phone/OS/GPU/VDD/display topology/DPI/background/cable link/APK/binary hashes), with no thermal throttling, heavy background load or other display changes; run logs are complete.

### 9.3 What Is Frozen and When to Retest

 - The stage report frozen with S1 must state: valid rounds per mode; per-round p50/p90/p99 (when available)/max/mean; cross-round aggregation (mean/median/range); A/A SD/CV/MDE; `baseline_tolerated` aggregate and per-round `clock_resync`/`dropped_out`/`dropped_windows`/`drop_rate`; before/after link values; `config_sha256`; `env_sha256`; APK/runner hashes; raw data directory and file list. Every number must trace to raw files.
- Only after freezing may the audit §10.6 absolute acceptance thresholds be rewritten from S1 and Rust A/B (`R-host`, etc.) begin; no Rust performance conclusion may be drawn before S1 is frozen.
- Invalidation conditions: any change to GPU, driver, OS, power plan, VDD version or mode table, display topology, phone, cable/USB port, APK, runner configuration hash or scene parameters; or environment anomalies/insufficient valid rounds/unreliable A/A; or a significant contradiction between S1 and a re-measurement. Then archive the old S1, re-measure and re-freeze; never silently modify, splice or cherry-pick S1 data.
- Reports must not show only the best round or delete invalid rounds; never merge S1 across configuration hashes; never describe S1's legacy-basis numbers as true present latency.

### 9.4 Metrics Not Covered by S1

`old_latency_p99_ms`, `fresh_ratio`, `true_present_p50_ms` (`host_to_present`), CPU/GPU/RSS/VRAM/temperature/power, 40-minute long run, cold start/stop, touch chain, and `P-ffmpeg`/`R-host`/`R-full` comparisons are outside P0/S1; the stage report explicitly marks them "not collected/not verified" and they are covered by P1/P2 or later stages.

## 10. Command Examples

> Commands may be run from the repository root (`D:/dsh projects/droid-extend`) or anywhere else; scripts use absolute paths. Every `--out` must be outside the repository and each run must use a new directory. Example output directories follow the lead's naming: `D:/probe_test/bench_runs/p0_static_2.4.9` and `p0_dynamic_2.4.9`.

### 10.1 Prerequisite: Install/Confirm VDD and Preflight

Install and confirm VDD once with administrator privileges in an administrator terminal or through `admin_service` (skip install and only check status if already installed):

```
python -B -c "import sys; sys.path.insert(0, 'D:/probe_test/droid-extend/host'); import vdd; print(vdd.install(elevate=False)); print(vdd.status())"
```

Read-only preflight (no administrator required; with `--admin-port 47123` it also checks whether the admin service is available and produces the full `next_command`):

```
python -B "D:/dsh projects/droid-extend/tools/bench/run_p0.py" --repo D:/probe_test/droid-extend --serial d1de99c4 --model 24091RPADC --mode static --rounds 5 --duration 20 --warmup 5 --out D:/probe_test/bench_runs/p0_preflight --preflight --admin-port 47123
```

Preflight is read-only and never delegates; it writes `preflight.json` and `env.json` (stored independently in the preflight directory). `preflight.ok=true` means hard checks passed; `ready_to_run` additionally requires administrator or admin-service availability. Exit code 0 means ok, 2 means hard errors. `vdd_declared_mode` only checks the mode table, not whether the driver is installed; VDD state comes from `env.json`'s `display.vdd`. A standalone read-only environment snapshot is also available:

```
python -B "D:/dsh projects/droid-extend/tools/bench/env.py" --repo D:/probe_test/droid-extend --serial d1de99c4 --out D:/probe_test/bench_runs/env_snapshot --admin-port 47123
```

### 10.2 Dry Run and Full Run (Administrator Session)

Plan check with no device/display side effects (`--dry-run`):

```
python -B "D:/dsh projects/droid-extend/tools/bench/run_p0.py" --repo D:/probe_test/droid-extend --serial d1de99c4 --mode static --rounds 5 --duration 20 --warmup 5 --out D:/probe_test/bench_runs/p0_static_2.4.9 --dry-run
```

Full static main baseline from an administrator (root/admin) terminal (VDD must be installed and enabled):

```
python -B "D:/dsh projects/droid-extend/tools/bench/run_p0.py" --repo D:/probe_test/droid-extend --serial d1de99c4 --model 24091RPADC --mode static --rounds 5 --duration 20 --warmup 5 --out D:/probe_test/bench_runs/p0_static_2.4.9
```

Dynamic main baseline:

```
python -B "D:/dsh projects/droid-extend/tools/bench/run_p0.py" --repo D:/probe_test/droid-extend --serial d1de99c4 --model 24091RPADC --mode dynamic --rounds 5 --duration 20 --warmup 5 --out D:/probe_test/bench_runs/p0_dynamic_2.4.9
```

A full run in an administrator terminal needs no `--admin-port`. A plain terminal run without `--admin-port/--via-admin/--allow-non-admin` exits 2 and prints hints for the three ways. `--allow-non-admin` is for debugging only; VDD attachment usually fails and it must not be used for S1.

### 10.3 Normal Session + admin_service

Start the persistent service with administrator privileges first (port 47123; if an old process holds the port, check `preflight`'s `admin.ready` and the ping result and clean it up):

```
python D:/probe_test/admin_service.py --port 47123
```

From a normal session add `--admin-port 47123` to both preflight and run (or use `--via-admin` for a full run; it defaults to 47123):

```
python -B "D:/dsh projects/droid-extend/tools/bench/run_p0.py" --repo D:/probe_test/droid-extend --serial d1de99c4 --model 24091RPADC --mode static --rounds 5 --duration 20 --warmup 5 --out D:/probe_test/bench_runs/p0_static_2.4.9 --admin-port 47123
```

A non-administrator process submits the child command to `admin_service` (which appends `--elevated-child` and waits); the child performs real collection in the administrator context, and the console prints the child command, child stdout/stderr and `delegated run finished rc=... artifacts in ...`. Default `--admin-timeout` is 1800 s; 5 x 20 s is estimated at about 342 s (formula printed by `--dry-run`), enough for startup/scene verification/cleanup. Increase `--admin-timeout` if the machine is slower or script failures need investigation. For dynamic runs just change `--mode` to `dynamic` and `--out` to `p0_dynamic_2.4.9`.

### 10.4 1080p60 Compatibility Matrix and --config-json

Resolution/refresh matrices are separate configurations, not the S1 main baseline; they require their own output directory and must record their `config_sha256`:

```
python -B "D:/dsh projects/droid-extend/tools/bench/run_p0.py" --repo D:/probe_test/droid-extend --serial d1de99c4 --mode static --width 1920 --height 1080 --hz 60 --fps 60 --rounds 5 --duration 30 --warmup 5 --out D:/probe_test/bench_runs/p0_static_1080p60_r30 --admin-port 47123 --notes "1080p60 deviation: duration=30s (perf line every ~10s; duration not in config_sha256)"
```

> **1080p60 duration deviation (20 s -> 30 s)**: the phone `StreamClient` logs `perf` only on every 5th 2 s report (about every 10 s; also when dropping), and the boundary line at the measurement start is excluded from the measurement window. A clean 60 fps round therefore usually has only 1 `perf` window in a 20 s measurement window, which cannot meet `min_phone_windows=2`. Static and dynamic 1080p60 runs therefore use `--duration 30` (normally 2-3 windows) and **do not relax** `min_phone_windows=2`. If a 30 s round still has only 1 window, rerun at 35 s; never lower the threshold to 1. `duration` is not a `session_cfg` key in `config_sha256`, so it must be stated explicitly in `--notes`, `config.json`, `summary.json` (`duration_s=30.0`) and the stage report. 1080p60 is a separate configuration and is never mixed with the 20 s S1 main baseline.

Other variables (bitrate, quality, preset, scene seed, etc.) are overridden through a JSON file outside the repository; unknown keys fail. For example `D:/probe_test/cfg_bitrate20.json`:

```json
{
  "session": {"bitrate_mbps": 20},
  "scene": {"seed": 185, "tolerance": 48.0},
  "sample_interval_s": 2.0,
  "notes": "experiment: bitrate 20"
}
```

Use it by adding `--config-json D:/probe_test/cfg_bitrate20.json` to the command; `--width/--height/--hz/--fps` still take precedence for geometry and frame rate, and `--notes` appends to notes. Every experimental configuration is named and reported separately and never merged with S1.

Sample-threshold overrides (`--min-phone-windows` default 2, `--min-samples` default 5, `--min-dxu1-reports` default 5) are only for experimental configurations with genuine boundary jitter or unusual durations and must be explained in `notes` and the report; the S1 main configuration keeps the defaults. Thresholds are written to `validity_rules` in `config.json`/`env.json`/`summary.json` and are not part of the `session_cfg` `config_sha256` calculation.

### 10.5 Tests and Documentation Check

Synthetic-data unit tests and the full test suite (run under `D:/dsh projects/droid-extend`):

```
python -B -m unittest tests.test_bench_stats -v
python -B -m unittest discover -s tests -t .
```

Documentation format check (checks all `docs/*.md` files; only this plan pair was added; report problems in other documents without editing them):

```
python -B D:/probe_test/doc_check_docs.py
```

Repository-root documentation format check:

```
python -B tools/tmp/doc_tidy_test.py
```

Re-evaluating existing runs under the new rules: existing `bench_runs/.../round_XX/round.json` files can be recomputed in memory for `invalid_reasons`, `baseline_tolerated` and `valid_rounds` (read-only; do not rewrite the old `summary.json` or old run directories). Old runs recorded under the old rules are reference only; S1 must be collected under the new rules or explicitly labelled as old-rule data.

## 11. Known Risks, Limitations, and Deliverables

- Known limitations and risks:
  - **VDD not installed/enabled**: `apply_display()` raises `VddMissing` and the whole run fails after 0 rounds; complete the install/enable in §1.1 and check `vdd.status()` first. `preflight` will not install or enable the driver for you.
  - **Pure-static virtual display starving native capture**: see §3.4. The static scene relies on the 1 Hz heartbeat; the native edge defect remains for a follow-up fix. If the heartbeat is removed or stops scheduling, expect 0 fps and repeated capture restarts (`capture_stalled`/`stream_not_ready`).
  - **Static vs dynamic legacy-basis gap**: in trials, static `old_latency`/`dec_ms`/`codec_ms` were clearly higher and bitrate clearly lower than dynamic (see §3.4 non-conclusive background); the two cannot substitute for or be mixed with each other, and S1 freezes them separately. `codec_ms` is not pure decode time, so the gap must not be attributed to the decoder alone; root cause is left to stage 5 on-device instrumentation.
  - **Boundary of P0 baseline tolerances**: `clock_resync` and `dropped_out` within 60 frames / 2% do not invalidate P0 rounds, but are fully recorded in `baseline_tolerated`; a round with abnormal `clock_resync` density, out-of-limit `dropped_out`, or accompanying hard events/anomalies is still invalid or reviewed by analysis. Rust acceptance still requires `clock_resync` = 0 and `dropped_out` <= Python baseline and <= 0.5%; P0 tolerances are never acceptance thresholds.
  - **Sample threshold and 2 phone windows**: the default `min_phone_windows=2` is set for the phone `perf` logging cadence (one line per 10 s plus `dropping` lines), so a 20 s window usually has only 2-4 windows (about 2-3 for a clean 120 fps round); representativeness is weaker than per-frame sampling, and reports must give actual window counts, `dxu1_reports`, `capture` sample counts and A/A dispersion. If window counts stay low or round-to-round spread is large, add rounds or investigate capture blocking. 1080p60 meets the threshold using a 30 s measurement window (§10.4); never lower the threshold.
  - **Boundary fallback and sample catch-up**: `perf_boundary_timeout` moves the measurement start to the baseline snapshot time (round wall time grows by about 8 s) and records `boundary_shift_s`; grid points missed by the sampling loop are skipped and only one sample is taken at the real elapsed time (`sample_tick`). The earlier trial run (`p0_dynamic_2.4.9_newrules` round_01) back-dated the start to `warmup_end` and fired 4 catch-up samples within about 0.2 s, producing `capture_fps_min=0.0` and `capture_fps_mean=106.69`; that directory is kept as evidence only and does not enter S1, and the affected rounds are rerun with the fixed runner. `capture_fps` is still a delta between adjacent samples; verify any single-sample anomaly against `capture_fps_cumulative` and the raw `raw.jsonl`.
  - **1080p60 30 s duration deviation**: clean 60 fps rounds have only 1 `perf` window in a 20 s measurement window, so static/dynamic 1080p60 use 30 s (separate configuration, separate directory and `config_sha256`). `duration` is not part of the `session_cfg` hash and must be marked in `notes`, `summary.json` (`duration_s=30.0`) and the report; never mix it with the 20 s S1 main baseline.
  - **Legacy basis is not present latency**: all `old_latency_*` values run from the host reading encoded bytes to just before the phone releases output; never mix them with true present or the new basis. p99, `fresh_ratio` and `true_present` are absent in P0 and marked in `gaps`.
  - **Link and A/A sampling density**: P0 measures the link only once before and once after the run (not per round); analysis invalidates/reruns on >20% change or <80 Mbps. A/A is between-round dispersion rather than a separate replay; fewer than 3 valid rounds is unreliable, and 5 rounds still give a coarse SD/MDE estimate, so add rounds when needed.
  - **Single machine/device serial**: results depend on the local GPU/driver/VDD/cable/phone state and cannot be compared across environments; changing any environment factor requires re-measuring S1.
  - **2 s window smoothing**: phone perf uses 2 s windows; `old_latency_p50` comes from the median of 2 s DXU1 p50 reports and window p50s, while p90/max come from window lines. Short spikes can be smoothed by the window; p99/per-frame needs P1.
  - **admin_service and display state**: stale admin_service processes, RDP session switches, display-setting changes or orphaned scene windows can disturb `apply_display()` and pixel verification. Before running, confirm `preflight` and `run.log` show `display ready`, `scene visible` and `linkspeed`; if a run fails during scene verification or capture startup, inspect `run.log` and `scene_ready.json` (`checks/error`) before rerunning over the scene.
  - **Log text encoding**: admin_service's `console.log` may show mojibake for Chinese (console encoding differences); trust `run.log` and `summary.json` inside the output directory and do not infer missing data from it.
  - **Version and data integrity**: the runner refuses when the installed phone app is newer (no automatic downgrade); batches with mismatched APK/environment hashes must not enter S1; keep all raw directories and invalid rounds; never cherry-pick rounds.
- Deliverables (P0 code and docs):
  - `tools/bench/run_p0.py`: P0 runner (preflight/plan/full collection/summary/admin delegation); `tools/bench/p0.py`: compatibility alias;
  - `tools/bench/env.py`, `tools/bench/scene.py`, `tools/bench/stats.py`: environment snapshot, scene + heartbeat/visibility verification, parsing and statistics;
  - `tests/test_bench_stats.py`: synthetic-data unit tests for percentiles, invalid-round filtering, A/A noise floor, summary schema, configuration and PinnedAdb guards;
  - the Chinese and English versions of this plan (`docs/阶段0-性能基线与测试计划.md`, `docs/STAGE0_BENCH_PLAN.en.md`);
  - real baseline results, the S1 freeze table and the report are written into the stage report by the lead after real-device runs; this plan pre-fills no measured numbers.
