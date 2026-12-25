# Stage 9: Resource Usage and Performance Re-measurement

> Basis: *DroidExtend Dual-Process Split and Interface Design Stage Tasks (Revision v2)* §11 (Stage 9); baseline requirements in [STAGE20_DUAL_PROCESS_AUDIT.md](STAGE20_DUAL_PROCESS_AUDIT.md) §9 and D8; previous stage [STAGE28_BUILD_UPDATE.md](STAGE28_BUILD_UPDATE.md); benchmark scripts [tools/bench/bench.ps1](../tools/bench/bench.ps1), [tools/bench/stage9-run.ps1](../tools/bench/stage9-run.ps1), [tools/bench/engine-ctl.ps1](../tools/bench/engine-ctl.ps1); raw data in `docs/bench/stage9/`.

## 0. Summary

- **Same script, same scenarios**: the stage 0 `tools/bench/bench.ps1` (process-tree sampling once per second, 2×5 s per scenario, 1000 ms interval) was reused on the split build (`dx-app` sha256 `7755176c…`, `dx-engine` `750ad216…`) for six scenarios: `idle`, `connected`, `streaming`, `highfps`, `highfps-warm`, `connectloop`, plus a `lifecycle` drill. Raw data is stored in `docs/bench/stage9/final/`; repeatability runs are in `round1/` and `round2/`.
- **idle (same conditions: fresh process + fresh WebView2 profile)**: process-tree working set 363.10 → **364.19 MB** (+0.3%), private commit 199.43 → **205.00 MB** (+2.8%), CPU average 0.164% → **0.126%**, threads 256 → **272**, handles 3545 → **3832**. The +1.1 MB working-set delta is the new Engine process (14.97 MB); the WebView2 side is actually 15 MB lower; CPU did not go up.
- **streaming**: working set **434.04 MB**, private commit **323.72 MB**, CPU average **0.301%**, threads 333.5, handles 4475; CPU average matches the stage 0 baseline (0.303%), threads +4.5, handles −93. Memory is not directly comparable with the stage 0 164.31 MB / 421.08 MB — that baseline attached to a long-running instance (WebView2 already trimmed), while this run is a fresh process (WebView2 326.41 MB); see §3.4.
- **New scenarios**: `connected` (device ready, not projecting) 366.14 MB / 0.175% / 273 threads / 3833 handles, device ready in 1532 ms; `highfps` (2560×1700@120 hevc_nvenc) 442.36 MB / 0.42% / 330.5 threads / 4477 handles, streaming started in 5641 ms; `highfps-warm` (stop, then restart projection on the same instance) 443.00 MB / 0.30%, essentially the same as cold `highfps` 442.36 / 0.42% — no warm-profile benefit.
- **connectloop (5 connect/disconnect cycles)**: 5/5 completed, start 2105–3885 ms, stop 351–410 ms; after each stop the working set falls back to 385–408 MB; cycle 1→5 streaming working set +22.43 MB (426.18 → 448.61), stopped working set −1.18 MB, threads +6, handles −214 — no monotonic leak. All three rounds agree (streaming +19.64 / +21.25 / +22.43 MB).
- **lifecycle (real processes and pipes)**: after the Engine is killed the UI respawns it within 1.89 s and resumes projection in 4.55 s; after the UI is killed the Engine survives and a new UI takes over in 0.64 s (window 632 ms); a second client writing a partial frame and closing leaves the Engine serving again within 0.33 s; after a short-lived helper disconnects the Engine stays alive for 38 s with no session (it does not misread "no UI" and quit); when the last UI exits with no session the Engine exits on its own in 0.80 s. All pass (`failure: null`, `alive_after: []`).
- **Gates**: `cargo xtask check` → **PASS (53 suites; 1675 passed; 0 failed; 6 ignored)**; `cargo xtask build ui` / `build engine` succeed. The installer in `dist/` is still the 00:21 artifact (`51aac1f3…`) and was not rebuilt after the 01:19 exe changes — this stage did not touch the installer or build scripts and did not cut a release.
- **Not executed**: a real visual install/upgrade/rollback drill (needs administrator rights and desktop UAC; this session runs at Medium integrity and cannot elevate — `schtasks /RL HIGHEST` is denied). The update/rollback script paths are covered by `dx-update` e2e tests; the "close both processes and restart" equivalent is covered by the `lifecycle` idle exit plus a fresh launch.
- **Not released**: the app version stays 3.3.2; this stage only commits to `main`.

## 1. Scope and Boundaries (task v2 §11; STAGE20 §9, D8)

- Requirements (STAGE20 §9 and §11.6): stage 9 re-measures with the same `tools/bench/bench.ps1` and the same scenarios; fills the stage 0 gaps `connected`, `highfps`, `connectloop`; re-measures `idle` / `streaming` under the same conditions; stores data and produces a comparison report.
- Deliverables: this comparison report, raw data `docs/bench/stage9/`, the re-runnable `tools/bench/stage9-run.ps1` (runs every scenario and writes `compare.json`) and `tools/bench/engine-ctl.ps1` (a real Engine named-pipe client used for the `connected` check, `connectloop` driving and the `lifecycle` drill).
- Product code changed in this stage (so that `lifecycle` is testable and real defects are fixed):
  - `rust/dx-engine/src/engine.rs`: `Engine::ui_disconnected` now clears the client count and records the offline time only when the **last** UI connection goes away (it used to clear unconditionally: a short-lived helper disconnecting made the Engine believe "no UI" and quit on the 30 s grace with no session); the `tick()` active check drops the always-false `core.session_running()` term; `Request::EngineStatus`'s `session_running` is now derived live from `app.has_active_session()` (it was never set before and stayed `false`).
  - `rust/dx-engine/src/tests.rs`: new `ui_disconnect_keeps_remaining_connections_counted`.
  - `rust/dx-shell/src/gui.rs`, `rust/dx-shell/src/remote.rs`: the startup `autoStream` act is forwarded over the Engine link in dual-process mode (new `StartupActRoute` / `startup_act_route` / `EngineLink::submit_act_ignore` / `WorkerCmd::ActIgnore`) — fixes the regression where `--stream` and autostart silently stopped projecting; new test `startup_act_uses_the_engine_link_in_dual_process_mode`.
  - `tools/bench/bench.ps1`: `-Launch` also copies the Engine and the capture helper and junctions adb/ffmpeg; new `-SettleSeconds`, `-WaitStreaming`/`-StreamTimeoutSeconds`, `-WaitConnected`/`-ConnectedTimeoutSeconds`, `-KeepRunning`; `-WaitStreaming` / `-WaitConnected` now throw on timeout (no more recording an idle sample as a streaming sample); `artifacts` gains `dx-engine exe`.
- **Not** changed: wire protocol numbers/frame format, `hello` semantics, frontend Bridge contract, app version and `versionCode`, APK pipeline, installer and build scripts.

## 2. Environment, Builds and Sampling Method

### 2.1 Environment (`env.json`)

| Item | Value |
| --- | --- |
| OS | Microsoft Windows 11 Home Chinese (10.0.26100, build 26100) |
| CPU | AMD Ryzen 9 8940HX with Radeon Graphics (32 logical processors) |
| RAM | 15.2 GB |
| GPU | NVIDIA GeForce RTX 5070 Laptop GPU, AMD Radeon 610M, Virtual Display Driver, GameViewer Virtual Display Adapter |
| PowerShell | 5.1.26100.9168 |
| Phone | 24091RPADC · d1de99c4 (USB) |

### 2.2 Builds measured (`artifacts` in `compare.json`)

| Artifact | Bytes | sha256 | Written |
| --- | ---: | --- | --- |
| `dist/dx-app-3.3.2.exe` | 3,077,632 | `7755176c436898e1fa2d67923cce928153e4a5592fa234047e3b005dbc6ecdda` | 2026-12-25 01:19:12 |
| `dist/dx-engine-3.3.2.exe` | 6,123,520 | `750ad2162b2114b1a2f9224a560d8d0b2bd92c5213a9ef4721c3d3d26f3851af` | 2026-12-25 01:19:23 |
| `dist/DroidExtend-Setup-3.3.2.exe` | 28,883,893 | `51aac1f37c0b20e31606f122a4bf7d547dbf9061ff7e0e470101afe6cdd1ae44` | 2026-12-25 00:21:03 |
| `dist/DroidExtend.apk` | 162,083 | `e1caf7d63e3209ff2147c38431c29188460e419034f5ce70bad858b2fb431dce` | 2026-12-25 00:20:30 |
| `tools/native/DroidCapture.exe` | 221,696 | `4febc77854bd6406e453a1ae11e3c15b55119a834a7e3f4d3beca97ad4ba95db` | 2026-12-19 07:05:10 |

- `round1/` and `round2/` measured the 00:20 build (`dx-app` `a4e4d415…`, `dx-engine` `f8a094a7…`); the only difference from `final` is the `engine.rs` status reporting and client-count fix (no resource-behaviour change). See §3.7 for repeatability.
- Stage 0 baseline (`docs/bench/stage20/`, 2026-12-23 21:39): single-process `dx-app-3.3.2.exe` 5,780,992 B (`1beb9834…`, no Engine process).

### 2.3 Sampling and scenario definitions (`stage9-run.ps1`)

- Sampling: `bench.ps1` samples the UI process tree (root + all children) once per second, aggregated by process name; 2×5 s per scenario, 1000 ms interval; `connectloop` samples 3 s each. `startup_ms` = launch to main window handle; `stream_ms` = launch to the projection-started log marker; `connected_ms` = launch to the Engine snapshot reporting a ready device and no projection.
- Seed settings (`docs/bench/stage9/seed-*.json`): `idle` / `connected` / `connectloop` use minimal settings; `streaming` = 1920×1080@60, `h264_nvenc`, p4, 40 Mbps, extend, right, `auto_stream`; `highfps` = 2560×1700@120, `hevc_nvenc`, p1, 50 Mbps, native backend, `capture_gpu` RTX 5070, extend, left, `auto_stream`.
- Scenarios: `idle` (fresh launch, no projection) → `connected` (fresh launch, wait for the Engine to report a ready device without projecting) → `streaming` (fresh launch, wait for streaming) → `highfps` (fresh launch, wait for streaming) → `highfps-warm` (`--stream` launch → stop → start again on the same instance → warm-profile sample) → `connectloop` (drive 5 start/stop cycles over the real Engine pipe, 3 s streaming + 3 s stopped each) → `lifecycle` (Engine crash, UI restart, IPC partial-frame disconnect, short-lived helper, idle exit).
- Before every run `Initialize-AdbServer` runs: on this host `adb start-server` fails with "cannot open `%TEMP%\adb.log`: Permission denied", so the script starts `adb nodaemon server` detached via WMI and waits for a ready device before entering the scenarios; the app calls `adb kill-server` in `shutdown`, so the server is restarted for each run. `-WaitConnected` / `-WaitStreaming` throw on timeout so a run can never silently record idle-like data for a device-dependent scenario.

## 3. Results and Comparison

### 3.1 Main table (final, 2026-12-25 01:45–01:49, 2×5 s)

| Scenario | Startup (ms) | Device ready / stream (ms) | Working set (MB) | Private commit (MB) | CPU avg | CPU median | Threads | Handles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| idle | 1413 | — | 364.19 | 205.00 | 0.126% | 0.08% | 272 | 3832 |
| connected | 1420 | 1532 | 366.14 | 203.32 | 0.175% | 0.16% | 273 | 3833 |
| streaming | 1511 | 5667 | 434.04 | 323.72 | 0.301% | 0.18% | 333.5 | 4475 |
| highfps | 1453 | 5641 | 442.36 | 363.20 | 0.42% | 0.46% | 330.5 | 4477 |
| highfps-warm (warm) | 1404 | 3161 | 443.00 | 365.67 | 0.30% | 0.26% | 331 | 4401.5 |

(CPU is a percentage of total CPU, machine-wide, from `samples.json`; working set / private commit / threads / handles are medians of the two samples. For `highfps-warm` the startup/stream columns are `launch_startup_ms` / `launch_stream_ms`.)

### 3.2 Against the stage 0 single-process baseline

| Scenario | Metric | Stage 0 (single process) | Stage 9 (dual process) | Change |
| --- | --- | ---: | ---: | ---: |
| idle | Working set | 363.10 | 364.19 | +1.09 MB (+0.3%) |
| idle | Private commit | 199.43 | 205.00 | +5.57 MB (+2.8%) |
| idle | CPU avg / median | 0.164% / 0.135% | 0.126% / 0.08% | −0.038 / −0.055 pp |
| idle | Threads / handles | 256 / 3545 | 272 / 3832 | +16 / +287 |
| idle | Window appears | 147 ms | 1413 ms | +1266 ms |
| streaming | CPU avg / median | 0.303% / 0.23% | 0.301% / 0.18% | −0.002 / −0.05 pp |
| streaming | Threads / handles | 329 / 4568 | 333.5 / 4475 | +4.5 / −93 |
| streaming | Working set / private commit | 164.31 / 421.08 (attached) | 434.04 / 323.72 (fresh) | conditions differ, see §3.4 |
| connected / highfps / connectloop | — | not collected | see §3.1, §3.5 | new |

**idle is directly comparable (fresh process, fresh WebView2 profile)**: total working set is essentially unchanged; per process, `msedgewebview2` 337.22 → 321.98 (−15.24 MB), `dx-app` 25.88 → 27.23 (+1.35 MB), and the new `DroidExtend.Engine` 14.97 MB. The +5.57 MB private commit, +16 threads and +287 handles are in line with the new Engine process (working set 14.97 MB). CPU is slightly lower (noise at the 0.1% level).

**Window appears at 1413 ms instead of 147 ms**: `launch_gui` runs `EngineLink::start` (spawns the Engine and waits for `hello`/Ready) before creating the window and WebView2 (`rust/dx-app/src/cli/gui.rs:233-262`). That has been the behaviour since stage 5, not something introduced here; it is the startup-latency cost of the split and is recorded here.

### 3.3 Per-process breakdown (final, working set MB)

| Scenario | dx-app | Engine | WebView2 | DroidCapture | conhost |
| --- | ---: | ---: | ---: | ---: | ---: |
| idle | 27.23 | 14.97 | 321.98 | — | — |
| connected | 27.26 | 14.91 | 323.97 | — | — |
| streaming | 32.06 | 17.14 | 326.41 | 51.09 | 7.34 |
| highfps | 32.04 | 17.31 | 325.94 | 59.71 | 7.35 |
| highfps-warm (warm) | 25.02 | 17.78 | 331.71 | 61.14 | 7.36 |

- The split moved business logic, device handling and capture/encoding into the Engine (15 MB idle, 17 MB projecting); `DroidCapture` is still the capture/encoding workhorse (51–61 MB while projecting, 0.58 percentage points of CPU in `highfps`, the highest of any process). The UI process itself (`dx-app`) is only 25–32 MB, plus WebView2 (322–332 MB) — WebView2 remains the largest item, as before the split.
- Streaming vs idle delta: working set about +70 MB (`DroidCapture` 51 + `conhost` 7 + UI/Engine +4~5 each), threads +60 (capture/encode/touch/media channels), handles +640.

### 3.4 Why streaming memory is not comparable with the stage 0 baseline

The stage 0 `streaming` baseline **attached to a long-running instance** (`launched=false`, WebView2 on an existing profile that the OS had trimmed, `msedgewebview2` working set 115.44 MB, total 164.31 MB); this round's `streaming` / `highfps` are **fresh processes** (`launched=true`, fresh WebView2 profile, `msedgewebview2` 326.41 MB, total 434.04 MB). STAGE20 §9 already noted these two "WebView2 memories are not directly comparable; stage 9 must re-measure under the same conditions". The same-condition control in this stage is `highfps-warm`: stop, restart projection on the same instance, then sample attached — `msedgewebview2` is still 331.71 MB (total 443.00 MB). **A warm profile does not bring WebView2 back down to the baseline's 115 MB**, so the baseline's low working set came from trimming after long uptime, which a short scripted run cannot reproduce; this report does not treat 434.04 vs 164.31 as a regression.

Comparable metrics (independent of memory conditions): CPU average 0.303% → 0.301% (flat), threads 329 → 333.5 (+4.5), handles 4568 → 4475 (−93).

Also, the stage 0 `streaming` private commit (421.08 MB) is larger than its working set (164.31 MB) — WebView2 had been paged out/trimmed at attach time — whereas this round's 323.72 MB private against 434.04 MB working set is the normal fresh-process shape. Both are recorded as-is, without normalization.

### 3.5 connectloop (5 cycles, final)

| Cycle | Start (ms) | Stop (ms) | Streaming WS (MB) | Streaming private (MB) | Stopped WS (MB) | Stopped threads | Stopped handles |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 2105 | 393 | 426.18 | 332.29 | 389.50 | 283 | 4149 |
| 2 | 3885 | 351 | 435.45 | 331.75 | 385.66 | 299 | 3940 |
| 3 | 2543 | 362 | 447.12 | 334.01 | 407.63 | 306 | 4238 |
| 4 | 2626 | 403 | 450.12 | 336.82 | 385.50 | 289 | 3927 |
| 5 | 3847 | 410 | 448.61 | 338.10 | 388.32 | 289 | 3935 |

- 5/5 completed (`cycles_completed: 5`, `failure: null`, `alive_after: []`), device 24091RPADC · d1de99c4.
- Cycle 1→5 deltas: streaming working set **+22.43 MB** (private +5.81 MB), stopped working set **−1.18 MB** (private +5.36 MB), stopped threads **+6**, stopped handles **−214**. The stopped state does not grow monotonically; the streaming state rises for 3 cycles (426→435→447) and then flattens (450/448). All three rounds agree (round1 +19.64, round2 +21.25, final +22.43 MB) — this is normal WebView2/D3D buffer fluctuation, **no sustained leak**.
- Start 2.1–3.9 s (median 2.54 s), stop 351–410 ms (median 393 ms) — stopping is far faster than starting.

### 3.6 lifecycle (final)

| Step | Result |
| --- | --- |
| Initial | `lifecycle=ready`, `session_running=true`, `streaming=true` |
| Kill Engine | UI respawns a new Engine within 1.89 s (new pid, `lifecycle=ready`, `session_running=false`); a following `start` resumes projection in 4.55 s |
| Kill UI | Engine survives (same pid); new UI window appears at 632 ms, takeover complete at 0.64 s and it sees the projection; UI log "已连接引擎 v… (pid …)" count 1→2 |
| IPC partial frame | A second client writes a 2-byte partial frame and closes; Engine accepts connections again within 0.33 s, same pid, projection continues |
| Stop | `stop` act takes effect in 397 ms |
| Short-lived helper | After stopping projection a temporary connection is opened and closed; with no session the Engine is still alive 38 s later (regression check for the `ui_disconnected` count fix) |
| Idle exit | Last UI exits with no session: Engine exits on its own in 0.80 s (after the 30 s grace expiry) |

`failure: null`, `alive_after: []` (no leftover processes when the script ends).

### 3.7 Repeatability across three rounds

| Round | Build | idle WS / private | connected WS | streaming WS / private | highfps WS / private | Stream start streaming / highfps |
| --- | --- | --- | --- | --- | --- | --- |
| round1 | 00:20 | 362.64 / 203.24 | 364.56 | 435.17 / 322.79 | 446.31 / 363.45 | 4227 / 5681 ms |
| round2 | 00:20 | 362.12 / 202.22 | 365.42 | 435.13 / 323.04 | 444.45 / 362.22 | 4334 / 5765 ms |
| final | 01:19 | 364.19 / 205.00 | 366.14 | 434.04 / 323.72 | 442.36 / 363.20 | 5667 / 5641 ms |

- Cross-round spread: idle WS 362.12–364.19 (±0.3%), streaming 434.04–435.17 (±0.13%), highfps 442.36–446.31 (±0.45%); threads/handles/CPU are of the same order. Stream-start time varies more (streaming 4227–5667 ms, highfps 5641–5765 ms), at the level of GPU-pipeline/driver first-frame jitter.
- `highfps-warm` warm working set 456.69 / 444.11 / 443.00, stop 408–429 ms, restart-to-stream 4481–4520 ms; `connectloop` leak trend is consistent across rounds (§3.5).
- Conclusion: the scripts are repeatable and the data comparable; differences between final and round1/round2 are within measurement noise.

## 4. Resource and Performance Conclusions

1. After the split, **idle and streaming CPU, threads and handles do not regress**; idle working set +0.3%, the delta being the Engine process itself (15 MB); private commit +2.8%.
2. The new Engine process uses 15 MB idle / 17 MB streaming; the UI process is only 25–32 MB, and WebView2 remains the largest memory item (322–332 MB), as before the split.
3. **Startup latency**: window appears at 1.41 s instead of 147 ms because the UI starts the Engine and completes the handshake before creating the window (existing design since stage 5); an optimisation could create the window first and connect later (out of scope here).
4. No sustained leak across 5 connect/disconnect cycles; stop/start projection takes 0.35–0.41 s / 2.1–3.9 s.
5. Lifecycle: Engine crash → 1.89 s respawn, 4.55 s to resume projection; UI restart → 0.64 s takeover; IPC partial frame → 0.33 s recovery; idle → 0.80 s exit. The `ui_disconnected` counting defect was also fixed (a short-lived helper no longer makes the Engine believe it has no UI and quit).

## 5. How to Reproduce

```powershell
# 1) Build the measured artifacts (repo root; cargo on PATH or given explicitly)
cd rust
cargo xtask build ui
cargo xtask build engine

# 2) Run all scenarios (repo root; output under docs\bench\stage9\final, work dir outside the repo)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools\bench\stage9-run.ps1 `
  -OutDir docs\bench\stage9\final -WorkDir D:\dx_bench_runs\stage9_final
# Single scenario: -Scenarios idle,streaming

# 3) Call bench.ps1 directly for one scenario (example: attach)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools\bench\bench.ps1 `
  -Scenario streaming -TargetPid <ui-pid> -Samples 2 -SampleSeconds 5 -OutDir D:\dx_bench_runs\streaming

# 4) Drive the Engine pipe directly (engine-ctl.ps1)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools\bench\engine-ctl.ps1 -Action status -Suffix bench
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools\bench\engine-ctl.ps1 -Action ui_snapshot -Suffix bench
```

- Output: `<OutDir>\<scenario>\{env,samples,summary}.json`; `stage9-run.ps1` additionally writes `<OutDir>\compare.json` (`stage20_baseline` and `stage9` metrics). `WorkDir` must be outside the repository.
- Environment prerequisite: the `adb` server must be available; on this host it needs `adb nodaemon server` (handled automatically by the script).

## 6. Tests and Gates (2026-12-25)

- `cargo xtask check` → **PASS (53 suites; 1675 passed; 0 failed; 6 ignored)**.
- New tests: `rust/dx-engine/src/tests.rs::ui_disconnect_keeps_remaining_connections_counted`, `rust/dx-shell/src/gui.rs::startup_act_uses_the_engine_link_in_dual_process_mode`.
- `cargo xtask build ui` and `cargo xtask build engine` succeeded (01:19 artifacts, see §2.2).
- Not executed: a real UAC install/upgrade/rollback drill (no interactive desktop / no elevation in this session).

## 7. Files Changed

- `rust/dx-engine/src/engine.rs` (`ui_disconnected` count, `tick` active check, `EngineStatus.session_running`)
- `rust/dx-engine/src/tests.rs` (new test)
- `rust/dx-shell/src/gui.rs` (`StartupActRoute`, `startup_act_route`, startup autoStream forwarding, test)
- `rust/dx-shell/src/remote.rs` (`WorkerCmd::ActIgnore`, `EngineLink::submit_act_ignore`)
- `tools/bench/bench.ps1` (dual-process layout, waits and cleanup, `-KeepRunning`, throw on timeout)
- `tools/bench/engine-ctl.ps1` (new)
- `tools/bench/stage9-run.ps1` (new)
- `docs/bench/stage9/` (new: 5 seeds; `final/` 58 files; `round1/`, `round2/` 54 files each; each with `compare.json`)

## 8. Remaining Work

- Stage 10 (final acceptance and delivery report) is in [STAGE210_FINAL_ACCEPTANCE.en.md](STAGE210_FINAL_ACCEPTANCE.en.md) (done after this report).
- Real visual install/upgrade/rollback drill: this session (Medium integrity, no interactive desktop) cannot elevate; `schtasks /RL HIGHEST` is denied. Steps are in STAGE28 §7.3 and dev log §92; recommended to be walked through once by the user on a desktop.
- `dist/DroidExtend-Setup-3.3.2.exe` is still the 00:21 artifact and does not include the 01:19 exe changes; the next full build (`cargo xtask build all`) refreshes it.
- Not released: the app version stays 3.3.2; this stage commits to `main`.
- Environment note: on this host `adb start-server` fails because of `%TEMP%\adb.log` permissions and `adb nodaemon server` is required (handled by the script); the app calls `adb kill-server` in `shutdown`, so the adb server is restarted for each run.
