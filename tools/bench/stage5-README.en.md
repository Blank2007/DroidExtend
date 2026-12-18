# Stage 5 bench tools (stage5.py)

`tools/bench/stage5.py` is the benchmark runner, statistics/comparison and report tool for stage 5 of the DroidExtend Rust rewrite. Pure Python standard library; it does not modify `host/`, Rust code or any old behaviour, and reuses `tools/bench/stats.py` (unchanged) for parsing/statistics.

Chinese version: [stage5-README.md](stage5-README.md).

## Files

| File | Purpose |
| --- | --- |
| `stage5.py` | CLI: `env` / `run` / `compare` / `aa` / `report` (`--help` lists every flag; the module docstring has examples) |
| `stage5_runners.py` | per-arm runners, process/resource sampling glue, round.json assembly |
| `stage5_trace.py` | parsers for the dx-app JSONL trace, DroidCapture `--verbose` lines and adb logcat; window/percentile/per-AU statistics |
| `stage5_metrics.py` | aggregates one round's raw records into `metrics` + `headline`; `evaluate_validity` |
| `stage5_monitor.py` | CPU% (process CPU-time deltas), RSS (working set), GPU (nvidia-smi) sampling |
| `stage5_compare.py` | A/B and A/A comparisons: paired bootstrap CI, Wilcoxon, Hodges-Lehmann, MDE, verdicts |
| `stage5_report.py` | directory-level markdown + JSON summary |
| `stage5_util.py` | small helpers (atomic JSON write, sha256, rect/size parsing, ...) |
| `tests/test_bench_stage5.py` | 39 synthetic unit tests (no display, phone or dx-app needed) |

## Quick start (PowerShell, repo root)

```powershell
# 1) Environment record: writes <out>/environment.json (file SHA256, git, GPU/driver, display layout, Python; admin_service state is recorded only, never started)
python tools/bench/stage5.py env --repo . --out tools/tmp/stage5-bench/env --no-admin

# 2) One round (example: physical DISPLAY1, rect 0,0,2560,1600, warmup 2s + 8s measurement)
python tools/bench/stage5.py run --arm old-native --out tools/tmp/stage5-bench/smoke --round-index 1 --tag smoke `
    --rect 0,0,2560,1600 --size 2560x1600 --fps 120 --duration 8 --warmup 2
python tools/bench/stage5.py run --arm native-direct --out tools/tmp/stage5-bench/smoke --round-index 1 --tag smoke `
    --rect 0,0,2560,1600 --size 2560x1600 --fps 120 --duration 8 --warmup 2
python tools/bench/stage5.py run --arm rust-native --out tools/tmp/stage5-bench/smoke --round-index 1 --tag smoke `
    --rect 0,0,2560,1600 --size 2560x1600 --fps 120 --duration 8 --warmup 2 `
    --dx-app rust/target/debug/dx-app.exe

# 2b) rust-session on a real phone (only after the lead releases the phone; the app is not woken/started unless --wake-after/--launch is given)
python tools/bench/stage5.py run --arm rust-session --out rust/target/tmp/stage5-bench --round-index 1 --tag device `
    --rect 0,0,2560,1600 --size 2560x1600 --fps 120 --duration 20 --warmup 5 `
    --dx-app rust/target/debug/dx-app.exe --force-stop --no-session-launch `
    --wake-after 1.5 --device-package com.droidextend `
    --device-component com.droidextend/com.droidextend.MainActivity
# --duration is the 20 s measurement window; actual dx-app --duration = warmup 5 + duration 20 + slack 1 + session-init 6 = 32 s

# 3) A/B comparison (pairs rounds by index; A = candidate new build, B = old baseline)
python tools/bench/stage5.py compare --out tools/tmp/stage5-bench/smoke `
    --rounds tools/tmp/stage5-bench/smoke --a rust-native --b old-native --stem ab-native

# 4) A/A noise check (split one arm's rounds into two groups; halves or alternating)
python tools/bench/stage5.py aa --out tools/tmp/stage5-bench/aa-smoke --rounds tools/tmp/stage5-bench/aa-smoke --arm old-native --method halves

# 5) Directory summary: report.md + report.json
python tools/bench/stage5.py report --out tools/tmp/stage5-bench/smoke --aa
```

## Arms (`--arm`)

| arm | Implementation | Notes |
| --- | --- | --- |
| `old-native` / `old-ddagrab` / `old-gdigrab` | drives the old `host/capture.py` `Capture` directly (importlib, in-process; no GUI, no host file changes). A `RecordingCapture` subclass only takes over stderr draining to keep the full log | backend = native / ddagrab / gdigrab |
| `native-direct` | runs `tools/native/DroidCapture.exe --verbose` directly (same arguments as native) | per-frame stderr lines expose fresh / enc_ms / bytes / slot etc.; more per-AU metrics than the old Capture |
| `rust-native` / `rust-ddagrab` / `rust-gdigrab` | `dx-app media capture --backend native|ddagrab|gdigrab ... --trace FILE --json --root <repo>` | trace JSONL parsing; `--duration` is passed as warmup+duration+slack |
| `rust-session` | `dx-app session run --capture <backend> --ensure-reverse --launch ... --trace FILE --json --root <repo>` + `adb logcat -v threadtime DroidExtend:V *:S` | end-to-end with a phone; phone perf lines enter the window by python receive time |
| `old-session` | loads the old `host/session.py` `Session` + `StreamServer` in-process and temporarily substitutes `session_mod.Capture` with the `RecordingCapture` subclass (records `get_units` AUs and stderr only; no source changes). cfg sets `touch/match_phone/auto_launch/install_apk=False`, `s.adb=s.serial=None`; host display/VDD/force_stop paths are never used. The runner performs adb reverse, force-stop, wake/launch and logcat capture | real-device end-to-end old baseline (use `--force-stop --no-session-launch --wake-after 1.5`); no per-AU fresh/enc and no send events (those latency segments are null) |

Common flags: `--width/--height/--size`, `--fps`, `--duration` (measurement window), `--warmup`, `--rect X,Y,W,H`, `--encoder` (default h264_nvenc / hevc_nvenc), `--codec h264|hevc`, `--quality` (CQ 20), `--bitrate` (Mbps 20), `--rate-control vbr|cbr`, `--preset p1`, `--gop`, `--draw-mouse`, `--adapter/--output`, `--dda-adapter/--dda-output-idx`, `--dx-app`, `--native-exe`, `--ffmpeg`, `--adb/--serial`, `--monitor-interval 0.5`, `--proc-names DroidCapture.exe,ffmpeg.exe,dx-app.exe`, `--gpu-index`, `--nvidia-smi`, `--no-monitor`, `--no-gpu-monitor`, `--startup-timeout`, `--no-logcat`, `--no-logcat-clear`, `--logcat-drain 1.5`, `--dx-extra`, `--slack 1.0`, `--session-capture native`, `--session-init 6.0`, `--no-session-launch`, `--force-stop`, `--wake-after SECONDS`, `--device-package com.droidextend`, `--device-component com.droidextend/com.droidextend.MainActivity`, `--note`, `--overwrite`.

Note: `dx-app media capture` defaults its root to the exe directory (`rust/target/debug`); the runner appends `--root <repo>` automatically. Manual dx-app invocations need the same flag.

## Per-round output

`<out>/<arm>-rNN[-tag]/`:

- `round.json`: schema `droidextend.bench.stage5.round/1`; holds settings, config_hash, commands (argv), artifacts, an environment subset (dx-app sha256/size/mtime, GPU name, ...), clock_map, window, timing, metrics, headline, validity, warnings, summary (raw `--json` output of dx-app), `display` (before/after layout + physical mode), `device_actions` (rust-session), errors, status.
- `trace.jsonl` (for rust arms the raw dx-app trace; for old / native-direct arms an equivalent synthetic trace with `v:1` events).
- `stdout.txt` / `stderr.txt`; native-direct additionally writes `native_frames.jsonl` and `stderr_timed.jsonl`; old arms write `old-log.jsonl` + `stderr_timed.jsonl`; rust-session writes `logcat.txt`, `logcat_timed.jsonl`, `stderr_timed.jsonl`.
- `run` exit codes: 0 = ok, 2 = invalid/failed (round.json is still written).

## Measurement window and clocks

- Old arms and native-direct: Python `perf_counter_ns()//1000`, anchored at arrival of the first AU; window = first AU + warmup → + duration. Old-arm AU timestamps use host `clock.now_us()` (`time.monotonic()`, Windows millisecond granularity, one stamp per chunk) and are used only for AU ordering/gaps, never as precise time. Resource sampling windows use the Python clock.
- rust media arms: anchor = `t_stamp_us` of the first `capture` event in the trace (dx-app monotonic clock, relative to process clock init); window = anchor+warmup → +duration; resource sampling window = `t_launch(python) + w0..w1` (error ≈ process creation + clock init, ms to tens of ms).
- rust-session: same trace-first-capture anchor; phone perf/logcat lines enter the window by Python receive time `[t_launch+w0, t_launch+w1]`.
- `--duration`/`--warmup` describe the measurement window; actual dx-app runtime = warmup+duration+slack (`--slack`, default 1.0 s, so the window is covered by frames).
- **rust-session adds `--session-init` (default 6.0 s)**: dx-app session `elapsed_ms`/`--duration` counts from process start; run4 measured session_start at 5.97 s and the first capture at 5.9755 s, so `--duration 26` produced only 20.03 s of capture (a 5+20 window gave 1804 frames at 90.2 fps, an artificial slowdown). The runner passes `--duration = warmup+duration+slack+session-init` and records `session_init_allowance_s`, `warmup_plus_duration_plus_slack_s` in `metrics.capture_meta`.
- rust-session device actions: `adb -s <serial> am force-stop <pkg>` first (with `--force-stop`); with `--wake-after SECONDS` a background thread runs `input keyevent KEYCODE_WAKEUP` → `wm dismiss-keyguard` → `am start -n <component>` (off by default; `--no-session-launch` omits `--launch` but still passes `--ensure-reverse` and `--adb`; the wake thread is independent of that switch). Every action's argv/returncode/t_rel_ms is stored in `round.json.device_actions` and `commands`.
- rust-session logcat events that carry `t_recv_us` are reported twice: whole-session `events`/`clock` (includes startup transients) and in-window `events_window`/`clock_window`. `evaluate_validity` judges invalid events from the window; invalid events outside the window only produce the warning `startup_transient_events_outside_window:…` (plus `events_outside_measurement_window:N`). Negative phone perf values (-1 = N/A) are filtered per field and recorded in `phone.na_counts` + warning `phone_perf_na_fields:…`.
- old-session: `Session.start_stream(port=27183)` starts the old StreamServer; the old `_ensure_capture` starts Capture only after the phone hello arrives (measured about 5.4–5.5 s including the hello wait and the 1.2 s readiness wait in Capture.start). Window anchor = host `t_stamp_us` of the first AU returned by `get_units` + warmup; the monitor/logcat use the Python clock and are anchored at that AU's `t_poll_us` + warmup (host `clock.now_us` and `perf_counter_ns()//1000` share a base; measured difference −1 µs). The runner polls to the window end and then calls `s.stop(restore_display=False, vdd_off=False)`; it does not rely on dx-app or `--duration`. `startup_ms` = first Capture.start() return − t_launch, `first_frame_ms` = first AU − t_launch, `stop_ms` = exit_us − stop_call_us; native perf still comes from the old Capture stderr native-perf lines. Importing the old host modules switches the bench python process to DPI-aware, so the logical monitor moves from 2048x1280 to 2560x1600 while the physical mode and device set are unchanged → recorded as `display.dpi_virtualization_only=true` plus a warning, not a display change; a real device-set or physical-mode change is still invalid.

### Latency estimates (native-direct / rust-native)

- `t_stamp` = time Python (native-direct) reads the stdout chunk containing that AU; `native_t_out_us` comes from the `--verbose` line (native-direct) or from the trace field `native_t_out_us` (rust-native). **When the rust-native trace carries `native_t_enc_done_est_us` / `native_t_enc_start_est_us` (same relative domain as `t_stamp_us`), those are used directly**; `native_t_out_us` is absolute QPC, a different domain from relative `t_stamp_us`, so aligner_offsets only accepts pairs with |t_stamp−t_out| ≤ 60 s (others are ignored). For native-direct both are in the Python clock domain, so offset=min(t_stamp−t_out) is still used.
- `offset = min(t_stamp - native_t_out)` over the whole trace (native-direct); `t_enc_done_est = min(native_t_out + offset, t_stamp)`; `t_enc_start_est = t_enc_done_est - round(enc_ms*1000)`. If a trace event already carries `native_t_enc_done_est_us/native_t_enc_start_est_us`, those are used directly.
- `stamp_minus_enc_done` = t_stamp − t_enc_done_est; `enc_start_to_stamp` = t_stamp − t_enc_start_est; `enc_duration_est` = enc_ms; `send` metrics (`stamp_to_send_ms`, `send_call_ms`) exist only when the trace has `send` events.
- This is a **conservative lower-bound estimate**: the offset normalises the best-case stdout receive delay to zero, and it excludes socket send. Raw `t_stamp−native_t_out` min/p50/max live in `metrics.capture_meta.raw_stamp_minus_t_out_us`.
- rust-session additionally reports `send_to_release_est` = phone latency p50/p90 (median across in-window native perf windows) − `stamp_to_send` p50/p90; and `enc_start_to_release_lower_est` = phone latency + `enc_start_to_stamp`.

## Metrics (metrics / headline)

| Key | Meaning |
| --- | --- |
| `capture_*` | in-window AU count, whole-window FPS, 1 s binned FPS (`fps_windows`, mean/min/max), Mbps, keyframe count/ratio, `au_gap_*` (arrival gap p50/p90/p99/max/mean), `au_bytes_*`, `same_stamp_fraction`, `gap_span_fps` |
| `fresh_ratio`, `fresh_frames`, `fresh_total_pairs`, `repeat_frames`, `repeats_runs`, `repeats_max` | per-AU `fresh` flag (native-direct / rust-native only); null for the old Capture and ffmpeg arms |
| `enc_ms_p50/p90/p99/max/mean/count` | per-AU `enc_ms` (native-direct / rust-native only) |
| `native_perf_*`, `acq_gap_p50_ms`, `dropped(/max)`, `repeats_*` | DroidCapture native perf windows (one sample per second inside the window, `native_perf_windows`; median/max aggregate); cross-check native-direct's acq_gap against `au_gap_p50_ms` |
| `startup_ms`, `first_frame_ms`, `stop_ms`, `wall_ms`, `duration_ms`, `exit_code` | start → first AU, stop time (old arms: kill → reap), total wall, dx-app summary duration, exit code |
| latency segments `*_p50/p90/p99/max/mean_ms` | `stamp_minus_enc_done`, `enc_start_to_stamp`, `enc_duration_est`, `stamp_to_send`, `send_call`, `send_to_release_est`, `enc_start_to_release_lower` |
| `phone_*`, `recv_fps_mean/median`, `shown_fps_mean/median`, `latency_p50_ms`, `latency_p90_ms`, `latency_max_ms`, `net_ms_median`, `iq_ms_median`, `codec_ms_median`, `dec_ms_median`, `dropped_out`, `skipped` | phone perf lines (rust-session only; window-level samples inside the window; median/max across them) |
| `clock_resync_count`, `clock_fix_count` | logcat event counters (rust-session only) |
| `gpu_*` | nvidia-smi samples: util mean/p90/max, memory used mean/max, memory util, power mean/max, temp mean/max, graphics clock; no nvidia-smi → `gpu: null` + warning |
| `cpu_*`, `rss_*` | process CPU% (one core = 100, can exceed 100; `cpu_total_mean_pct` is the sum of target processes, per process `cpu_<key>_mean_pct`), RSS working set MB; `cpu_host_*` is the bench runner itself |

`metrics` also keeps the raw structure (`capture`, `fresh`, `enc`, `native`, `latency`, `sends`, `phone`, `resources`, `events`, `clock`, `capture_meta`); `headline` is a flat numeric table for comparisons/reports.

`validity`: hard reasons (`no_measured_frames`, `invalid_events:*`, session without phone perf, `trace_bad_lines`, run failure) → `valid=false`, status=invalid. Warnings: soft/warning events, no_gpu_samples, resource window fallback, number of FPS bins below 90% target, number of FPS bins above 110% target, native perf window fallback/missing, capture_meta.notes.

## compare / aa: statistics

- Pairing: `compare --a <armA> --b <armB>` (auto-picks two arms when omitted) pairs rounds by `round_index` (`--paired-by auto|index|order|none`); missing rounds / unequal counts produce a warning and use the available pairs. `aa` splits one arm's rounds into two groups by `halves` (first k vs last k) or `alternating` (odd vs even) and pairs them in order.
- Per metric: mean/SD/CV of both groups, difference A−B (median or mean, `--stat`), paired-difference SD, `mde_2sd = 2*SD_diff`, `mde_floor` (pre-registered floor), `mde = max(2*SD_diff, floor)`; paired percentile bootstrap 95% CI (`--n-boot` default 10000, seed 0); Wilcoxon signed-rank (exact for n≤12, normal approximation otherwise); Hodges-Lehmann paired shift; `within_noise = not (CI excludes 0 and |diff| > MDE)`; decision `regression/improvement/ci_excludes_zero_below_mde/inconclusive/insufficient_data`; plus `noise_verdict = within_noise|beyond_noise|insufficient_data|insufficient_replicates`.
- Floors (`stage5_metrics.MDE_FLOORS`, ms unless noted): latency p50 1.0, p90 2.0, max 3.0; net/iq/dec 1.0; codec 2.0; stamp_to_send p50 0.5; enc p50 1.0, p90 2.0, p99 3.0, native_perf_enc_p50_ms_median 1.0; acq_gap 1.0; au_gap p50 1.0/p90 2.0/p99 3.0/max 3.0; capture/phone/recv/shown FPS 0.5–1.0; fresh_ratio 0.02; GPU util 5%, memory 50 MB, power 5 W, temp 2 °C; CPU 5 percentage points; RSS 50 MB; startup/first_frame/stop/wall 200 ms; clock_resync / clock_fix 0 (any change counts as beyond noise); counts 1. Unlisted keys are inferred from the suffix (`_p50_ms`/`_median`→1, `_p90_ms`→2, `_p99_ms`/`_max_ms`→3, `_pct`→5, `_mb`→50, `_fps`→1, `_mbps`→2, else 0).
- Small samples: with n=1 SD is undefined → `mde=null`, `noise_verdict=insufficient_replicates`, `within_noise=null` (the CI degenerates; do not call it significant). Prefer ≥ 5–8 alternating rounds per arm.
- `compare`/`aa` write `<out>/<stem>.json` and `.md`; `report` writes `<out>/report.json` and `report.md` (per-arm aggregate, default A/B pairs, optional A/A).

## Smoke snapshot (2026-12-18, physical DISPLAY1, non-elevated; rect 0,0,2560,1600, 2560x1600@120, warmup 2 + 8 s)

Directories `tools/tmp/stage5-bench/smoke/` (`report.md`/`report.json`); `tools/tmp/stage5-bench/aa-smoke/` is an earlier 4-round old-native A/A run (from before round.json carried `display`). dx-app is pinned to `rust/target/debug/dx-app.exe` (sha256 `b969a4ffc97b35e773469cec9ae7b45b8557f13de0a5aa74ce0934cbdedb62979`, mtime 2026-12-18 03:06:51 +08; the earlier hash `55d5beac…94854` smoke was overwritten).

| arm | in-window frames | FPS | fresh_ratio | enc ms p50/p90/p99 (max) | au_gap p50/p90 ms | startup ms | CPU% | RSS MB | GPU util%/W/°C |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| old-native | 960 | 120.0 | — (not exposed by the old Capture) | — (native perf windows: enc_p50 median 2.29 / enc_p90 median 2.79) | 8.339 / 9.297 | 1270 | 3.08 | 58.86 | 15.25 / 21.71 / 52 |
| native-direct | 960 | 120.0 | 0.9865 (repeats_max 3) | 2.27 / 2.86 / 3.81 (4.05) | 8.324 / 9.299 | 234.5 | 5.40 | 58.72 | 15.44 / 22.02 / 53 |
| rust-native | 960 | 120.0 | 0.9719 (repeats_max 1) | 2.18 / 2.71 / 3.05 (3.62) | 8.334 / 9.165 | 1267 | 20.01 | 115.0 | 18.06 / 24.74 / 52 |
| rust-ddagrab (explicit `--dda-adapter 0 --dda-output-idx 0`) | 960 | 120.0 | — (ffmpeg arm, no fresh) | — (no per-AU enc_ms, no native perf) | 3.496 / 19.82 (bimodal bursts) | 1203 | 7.56 | 133.2 | 14.5 / 21.49 / 53 |
| rust-gdigrab | 995 | 124.4 (one 1 s bin above 110% → warning) | — | — | 7.209 / 11.41 | 1204 | 465.5 | 319.1 | 16.69 / 20.74 / 53 |

Single-round smoke only (validates scripts/metrics); not a performance conclusion: one round per arm → every compare row is insufficient_replicates. All rounds have `display.changed=false`.

**Display correction**: the 2048x1280 in `display_layout()` is the **DPI-virtualised size seen by the non-DPI-aware Python process** (GetSystemMetrics returns 2048x1280 at 125% scaling); the physical mode from `EnumDisplaySettings` was 2560x1600 @ 300 Hz, one monitor, bounds 0,0,2560,1600 all along — the primary display was never changed at 02:58. round.json now records `display.before/after` (a changed layout invalidates the round) plus `width/height` (virtualised) and `physical_width/physical_height`.

**rust-session offline replay (run4, `tools/tmp/stage5-bench/replay_run4.json`)**: not a live bench round (the lead's run4 material replayed by `replay_run4.py`; logcat line times are mapped from device timestamps onto the trace monotonic clock — approximation noted). warmup 2 + 8 s → 960 frames at 120.0 fps, fresh 0.9833, enc p50/p90/p99/max 2.21/2.81/3.48/4.01, native_perf enc_p50 median 2.26, dropped 0, stamp_to_send p50 0.087, stamp_minus_enc_done p50 5.024, enc_start_to_stamp p50 7.368, phone latency p50/p90/max 12/14/48 ms, net 0 / iq 2 / codec 10 / dec 14 ms, recv 120 / shown 120 fps, send_to_release_est p50 11.913, enc_start_to_release_lower p50 19.368; validity ok (no in-window invalid events; startup transients outside the window — one behind, one clock_fix_early — are warnings only). Only 2 of run4's 4 phone perf lines fall inside the window (logcat perf spacing is uneven: 2.0/6.0/6.0 s) → `phone_perf_windows=2` (so no `only_one_phone_perf_window` warning).

**run4 lesson**: dx-app session `elapsed_ms` starts at process launch and session_start was at 5.97 s → `--duration 26` captured only 20.03 s; hence `--session-init` (default 6.0 s). Also that trace's `native_t_out_us` is absolute QPC while `t_stamp_us`/`native_t_enc_done_est_us` are relative; the aligner accepts only pairs within 60 s and rust-native uses the trace's own enc_done/enc_start estimates.

## Known limitations / risks

1. **Old Capture has no per-frame fresh / enc_ms**: `old-*` only has native perf window values and python receive times → fresh_ratio null; its AU timestamps use host `monotonic()` with millisecond granularity. Only native-direct gets per-AU fresh/enc_ms.
2. **ffmpeg arms (rust-ddagrab / rust-gdigrab)**: with the current dx-app trace, `enc_ms`/`fresh`/`native_*` are all null and the summary has `fresh.unknown=N`, `fresh_ratio=null`, `enc_ms.count=0` → no fresh/enc percentiles; the bench states this in notes/validity.warnings. ddagrab arrival gaps are bimodal inside the window (~3.5 ms and ~19.5 ms); gdigrab actually delivers more than 120 fps in its first seconds (`fps_above_110pct_target_in_N_windows`). These are pipeline behaviours; the bench measures, it does not correct them.
3. **native-direct latency is a lower-bound estimate** (see above); `t_stamp` includes python read/scheduling jitter; `--verbose` lines and stdout AUs are paired FIFO; when counts differ a note is written and only the shorter length is paired.
4. **Live coverage of the session arms**: `rust-session` and `old-session` have each run live rounds (see the delivery summary and round.json files), but phone perf lines enter the window by python receive time (receive-delay level skew vs the phone clock); logcat perf lines are sparse (about one every 6 s, so only 2–4 may fall in the window) → `phone.windows<2` is a warning only. `--no-logcat` gives phone=null → invalid. Phone fields using -1 for N/A are filtered and recorded in `phone.na_counts`. If logcat has no DXU1 shown_fps the bench falls back to summary client stats (rust-session: `summary.client.last_stats`; old-session: `server.client_stats`; both are single snapshots, not a window mean, stated in notes/dxu1_source). old-session has no trace send events → `stamp_to_send_*`/`send_call_*`/`send_to_release_est_*`/`enc_start_to_release_lower_*` are null, and there is no per-AU `fresh`/`enc_ms`.
5. **Display state**: a non-DPI-aware process at 125% scaling gets 2048x1280 from GetSystemMetrics (virtualised) — the display was **not** changed; see `display.physical_width/height` (2560x1600@300Hz) for the physical mode. Each round records `display.before/after`; a real device-set or physical-mode change → `changed=true` and the round is invalid; when only the logical coordinates change because DPI awareness changed → `display.dpi_virtualization_only=true` + warning, not invalid (the first old-session pilot was misjudged invalid for this reason and the code was fixed). Do not run local capture while display/VDD/phone-mirroring state is being changed; for ddagrab pass explicit `--dda-adapter 0 --dda-output-idx 0`.
6. **Sampling**: GPU is polled through nvidia-smi (~0.5 s; the first call can take seconds → disabled only after 3 consecutive failures); CPU% is a process CPU-time delta (one core = 100) including children; RSS is the working set. No nvidia-smi → gpu=null + warning.
7. Resource sampling windows are aligned in python time (rust arms: `t_launch + trace t`, error = process start + clock init); samples outside the window are dropped, and if none are inside it falls back to all samples with a warning.
8. **MDE depends on SD**: with few rounds SD is unstable and MDE can look too small; `within_noise` is not an equivalence test; run A/A as a gate before each comparison.
9. `--overwrite` only deletes the direct child `<out>/<arm>-rNN[-tag]` (parent checked); it never touches other files under out.

## Tests

```powershell
python -m unittest tests.test_bench_stage5 tests.test_bench_stats
```

Current suite: 39 stage5 synthetic unit tests + 68 existing stats tests = 107 tests OK (~1.35 s). The synthetic unit tests need no display, dx-app, adb or nvidia-smi; `env --no-admin` only reads local machine state.

## Related documents

- `tools/tmp/stage5-contract.md` (stage 5 contract §4/§5)
- `docs/Rust迁移深度审计报告.md` §10.3–10.7 (statistics definitions)
- `docs/阶段0-性能基线与测试计划.md`, `docs/阶段0验收报告.md`
- `docs/阶段4-显示控制.md`
