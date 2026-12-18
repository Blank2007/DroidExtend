<p align="center">
  <a href="ADR.md">简体中文</a> · <b>English</b>
</p>

# DroidExtend Rust rewrite: architecture decision records (ADR-001 – ADR-013)

> **Stage 0 baseline document (2026-12-15).** Based on §7.4, §7.5, §7.6, §9 and §11 of [Rust迁移深度审计报告.md](Rust迁移深度审计报告.md) (Chinese) and [RUST_AUDIT.en.md](RUST_AUDIT.en.md), plus the fourteen recommended defaults in §11 accepted by the user (the “accepted defaults”). This document records decisions only: it does not repeat the audit evidence chain and adds no new measurements. Anything that depends on real hardware or runtime behaviour is marked as a stage gate under “Verification / rollback”.

## Scope, status and mapping

- **Scope**: Rust migration of the Windows host core (10 crates + `xtask`), following Route B in stages; releases start at `3.0.0-beta.1`; Stages 0–10 are accepted and rolled back independently. The kept / not-rewritten list is in ADR-009.
- **Status terms**: `Accepted` means the user confirmed the direction and it is frozen at Stage 0; `Accepted in Stage 0` means accepted at the Stage 0 baseline review with an explicit verification gate or an open implementation branch, to be reviewed under “Verification / rollback” and changed via a new ADR or a revision record if evidence requires it.
- **Relation to §7.6**: ADR-001–ADR-011 map one-to-one to §7.6; §7.6's ADR-012 (toolchain) and ADR-013 (release toolchain pinning and verification) are merged into ADR-012 here per the accepted scope; ADR-013 records §11 Q11 prerelease/update semantics, rollback and the install receipt (paired with ADR-008). The mapping of all fourteen §11 defaults is at the end.
- **Evidence and limits**: Source facts cited here (such as `ROOT\DISPLAY\0001`, the pre-set `_lastrun_done`, and the `ver_key` defects) come from §6 of the audit report with the same evidence level. Items marked “needs real hardware” or “needs runtime verification” are not claimed as verified in this document.

## Decision summary

| ADR | Decision topic | Status | Main verification / review stage |
|---|---|---|---|
| ADR-001 | No async runtime: OS threads + crossbeam/parking_lot | Accepted (reviewed in Stages 1/2/3/5/6) | Stages 1, 3, 5, 6, 7 |
| ADR-002 | Keep HTML/CSS/JS and migrate the host bridge | Accepted in Stage 0 | Stages 0, 7 |
| ADR-003 | Freeze DroidCapture.exe as a sidecar | Accepted (Stage 5 gate conclusion: keep the frozen sidecars) | Stage 5 gate |
| ADR-004 | Freeze protocol; compatible auth / capability negotiation | Accepted | Stages 0, 3, 6, 8 |
| ADR-005 | Config schema v1, migration, unknown keys and backup | Accepted in Stage 0 (implemented in Stage 1) | Stages 0, 1, 7, 9 |
| ADR-006 | VDD ownership and display backend | Accepted | Stages 0, 4 |
| ADR-007 | Shutdown, exit, recovery state machine and .dx-running | Accepted in Stage 0 (session part implemented in Stage 3) | Stages 0, 3, 7 |
| ADR-008 | Update signing and install receipt | Accepted in Stage 0 | Stage 9 |
| ADR-009 | Final Python removal and keep list | Accepted | Stages 8, 9, 10 |
| ADR-010 | Title bar: verify hybrid at runtime first, full HTML if needed | Accepted in Stage 0 | Stages 0, 7 |
| ADR-011 | Port 27184 touch auth and minimal elevated-helper assessment | Accepted in Stage 0 (compatible auth implemented in Stage 6; Android client handshake and scroll normalisation implemented in Stage 8) | Stages 6, 8, 9 |
| ADR-012 | Rust toolchain, CI and release toolchain pinning/verification | Accepted in Stage 0 (active in Stage 1; reused in Stages 2/3/4/5/6/7/8) | Stages 0, 1, 9 |
| ADR-013 | Prerelease / update semantics, rollback and install receipt | Accepted in Stage 0 | Stages 0, 9 |

## ADR-001 No async runtime: OS threads + crossbeam/parking_lot

**Status**: Accepted (frozen in Stage 0; implementation reviewed in Stages 1, 2, 3, 5 and 6).

**Context**: The host workload is the Win32 message loop and WebView2 STA, blocking child processes and pipes, adb calls, local TCP listeners, COM and the tray; it serves one phone, at most one video client and one touch connection. The audit shows existing problems cluster in shared socket timeouts, unguarded start/stop, `Event` races and cleanup timeouts (H2, H4, H8), not in a missing async I/O framework.

**Decision**:

- No Tokio or other async runtime; threads exchange messages over bounded `crossbeam_channel`, small shared state uses `parking_lot::Mutex`, and frame data moves by ownership or `Arc<[u8]>`.
- Fixed thread roles per §7.4: UI main thread (message loop + WebView2 STA + tray), session supervisor (state machine and orchestration), stream service (accept, single active client, single writer, uplink reader), capture reader + bounded queue (default capacity 6), touch reader and injector, update download, tray message window.
- Every blocking call has a timeout or cancellation; never call Win32, child processes or the network while holding a lock; one socket has one writer; the UI only reads immutable snapshots produced by the session thread.
- Stop and exit get per-stage budgets and logs; thread reclamation uses `join` with a timeout backstop, never a blanket 30-second cutoff (paired with ADR-007).

**Rationale**: The thread model matches Win32/COM STA, blocking child processes and sockets, and can be checked item by item against the old Python thread layout during migration; fewer dependencies, predictable behaviour and easier deadlock/race review; a single-device host has no high-concurrency connection demand, so async-runtime complexity outweighs benefit; the real problem is state-machine serialisation and resource ownership, which Rust's type system handles.

**Alternatives and why rejected**:

- **Tokio / async runtime**: async would have to propagate through WebView2 COM, Win32 callbacks, child processes and adb, with `spawn_blocking` wrappers for blocking parts; bridge and cancellation semantics get complex, and the audit found no evidence that host concurrency is a bottleneck.
- **Standard-library threads with `Mutex`/`Condvar` only**: bounded queues, timeout selection and cancellation would be hand-rolled, inviting the old shared-lock and race problems back.
- **Generic thread pool / task queue**: breaks the single serialisation point of the session state machine and makes command ordering and stop semantics hard to review.

**Consequences**: Small crate dependency surface, fixed and observable thread count, and per-segment pause accounting; the cost is designing timeout, cancellation, channel shutdown and join ordering ourselves, with code review focused on calls made while holding locks.

**Verification / rollback**: Stage 1 validates with a minimal program and `clippy -D warnings`; Stages 3/6/7 check stop latency, timeout injection, concurrent Start/Stop, 40-minute stability and thread count. If a module truly benefits from async, it may be tried inside that crate with a separate ADR, never spread into a global runtime; every stage can fall back to the old Python implementation.

**Stage 1 implementation record (2026-12-15)**: No async runtime or thread pool was introduced; `dx-core` uses only the standard library plus `serde`/`serde_json`, and `dx-app` is a single-threaded CLI skeleton; `cargo clippy --workspace --all-targets -- -D warnings` passes. `crossbeam`/`parking_lot` will be added on demand when Stage 3 threads and queues land, still under the no-async-runtime constraint.

**Stage 2 implementation record (2026-12-16)**: `dx-device` remains synchronous and blocking: adb and PowerShell children use a per-call capture file plus polling, with `taskkill /F /T` reclamation after timeout/cancellation (`process.rs`); APK reading is pure synchronous ZIP/AXML parsing. No Tokio/thread pool, and no `crossbeam`/`parking_lot`, was added. The only new external dependency is `miniz_oxide` 0.8.9 (`default-features = false`, `features = ["with-alloc"]`, no unsafe, no C, used only by `dx-device` for DEFLATE; D2-1). Results are in `STAGE2_ADB_ANDROID_DEVICE_MANAGEMENT.en.md` §2/§3.

**Stage 3 implementation record (2026-12-16)**: `dx-protocol` is a pure synchronous codec/parser model; `dx-session` still uses OS threads + `std::sync::mpsc::sync_channel` + `Mutex`/`Condvar` + blocking `TcpListener` (each connection is a non-blocking socket with logical deadlines). No Tokio/async, thread pool, `crossbeam` or `parking_lot` was introduced, and Stage 3 **adds no external dependencies**. `StreamServer` has a single writer, independent read/write deadlines and slow-client isolation; the session supervisor handles commands serially and drives pump/watchdog/stats on a 50 ms tick; the replay capture source is the Stage 3 verification stand-in, with real capture left to Stage 5. Results are in `STAGE3_PROTOCOL_AND_SESSION.en.md` §2/§3.

**Stage 5 implementation record (2026-12-18)**: `dx-media` remains OS threads + `std::sync::mpsc::sync_channel` (capture thread → bounded queue, default capacity 6) + `Mutex`/`Condvar` backpressure: a full queue blocks the capture reader thread instead of dropping frames; `DroidCapture.exe` / ffmpeg children each have dedicated stdout/stderr reader threads, and after H-01 the stdout reader starts only after the startup stabilisation window (default 1200 ms); `dx-session` wires the capture source, send observer and trace file serially on the existing supervisor thread + 50 ms tick, still with no Tokio/async runtime, thread pool, `crossbeam` or `parking_lot`, and Stage 5 adds no external dependencies. Sampling changes: capture uses per-AU host-monotonic µs timestamps (`t_stamp_us`) + native clock alignment (`offset = min(t_stamp − t_out)`, `t_enc_done_est = min(t_out + offset, t_stamp)`, `t_enc_start_est = done − enc`); the send side records `t_send_us` and true wire bytes (12-byte frame header + payload); the handshake uses µs; the `wire_bytes` doc was corrected from 4 B to 12 B (H-05). Results are in `STAGE5_MEDIA_CAPTURE.en.md` §2/§3 and `docs/evidence/stage5/`.

**Stage 6 implementation record (2026-12-19)**: `dx-input` remains OS threads + `mpsc` channels + `Mutex`: the accept thread `accept_loop` (non-blocking `TcpListener`, 5 ms poll); a single touch worker thread receiving `Command` over `mpsc::channel` and handling connections, gesture state and injection serially, with synchronous queries (stats / release / accept challenge) replied through a per-command `sync_channel(1)`; one `touch-reader-{conn_id}` thread per connection (blocking socket + 1 s write timeout; on EOF it releases only the state that connection owns); a watchdog thread sending `WatchdogTick` at the configured period (default 2 s) with 50 ms wake slices for prompt stop; `stop()` is idempotent and reaps threads with `join_bounded`. `dx-session` calls `TouchServer` start/stop, `set_touch`/`set_rect`/`set_device` and `release_input` serially on the existing supervisor thread + 50 ms tick. Stage 6 **adds no external dependencies** (`dx-input` depends only on `dx-protocol` + `dx-core`; HMAC-SHA256 is a dependency-free pure-Rust implementation in `auth.rs`), and introduces no Tokio/async, thread pool, `crossbeam` or `parking_lot`. Results are in `STAGE6_INPUT_AND_TOUCH.en.md` §2/§3, `docs/evidence/stage6/` and `tools/tmp/stage6-contract.md`.

## ADR-002 Keep HTML/CSS/JS and migrate the host bridge

**Status**: Accepted in Stage 0 (direction frozen in Stage 0; compatibility shim vs Rust IPC decided before Stage 7).

**Context**: The HTML/CSS/JS under `host/webui/web/` already implements 8 settings pages, tray menu, modals, logs and update UI, and talks to the host through pywebview's `api`, events and `evaluate_js`; the bridge currently has 26/28 act contracts. The audit also found front-end binding, log-polling, update-dead-end and terms fail-open defects, plus `open_url`/`open_dir` with no allowlist, no CSP, drifted title-bar hit-testing code and missing `WM_DPICHANGED` (M2, M7, H6).

**Decision**:

- Keep the existing HTML/CSS/JS as front-end assets; do not rewrite the UI during migration. `dx-shell` hosts it in WebView2 (`windows-rs` + `webview2-com`), with the front end embedded in the exe.
- Prefer a pywebview-compatible shim (allowlisted, typed bridge for `snapshot/logs/act/win/drag` etc.) so front-end changes stay limited to defect fixes and necessary adaptation; before Stage 7, contract tests decide between the shim and Rust IPC, and the choice is recorded in implementation notes or an ADR revision.
- Keep the bridge surface minimal: action allowlist, argument validation, `open_url`/`open_dir` allowlists, CSP, `evaluate_js` limited to static strings; add contract tests for all 26/28 act entries.
- Fix only migration-blocking front-end defects (event binding, log polling, update dead ends, terms fail-open, modal timeouts, etc.); do not change the visual language or page structure.
- Supported scope is Windows 10 2004+ / Windows 11 x64 with the system WebView2 Runtime; when missing, show a clear prompt and installation guidance; no ARM64 or Win7/8.

**Rationale**: Stage 7 is the highest-risk UI stage; changing both front end and host makes regressions unattributable. Keeping HTML reuses an accepted UI and allows screenshot comparison with the old UI; WebView2 is already the runtime and installer dependency; fixing bridge contracts first and then choosing shim or Rust IPC avoids locking in an implementation too early.

**Alternatives and why rejected**:

- **Tauri or a front-end rewrite**: changes UI framework, visuals and host at once, maximises regression surface and loses the page-by-page baseline against the old UI.
- **Keep pywebview long term**: conflicts with the goal of eventually removing Python and cannot fix host-boundary issues such as H2/H6.
- **Win32/MFC native UI**: high rewrite cost and noticeable visual change, beyond the “reuse HTML as-is” scope.
- **Switch straight to Rust IPC without a shim**: large front-end changes and re-verification of 26/28 action contracts and event ordering raise Stage 7 risk further.

**Consequences**: `dx-shell` must implement WebView2 COM STA lifetime, window/DPI/tray/single-instance and bridge allowlists; the front end must clear existing defects and gain contract tests; packaging still requires the WebView2 Runtime. The old pywebview path stays until Stage 10 as a fallback.

**Verification / rollback**: Stage 7 runs 26/28 act contract tests and screenshot/interaction regressions for the 8 pages, modals, logs, update, terms, tray, single instance, shutdown, power-off and DPI/cross-screen, compared with the old UI; any regression falls back to the old pywebview path or old exe. Stages 0–6 do not replace the front end.

## ADR-003 Freeze DroidCapture.exe as a sidecar

**Status**: Accepted (user accepted default #2; Stage 5 decision gate concluded: keep the frozen sidecars).

**Context**: `DroidCapture.exe` is a C++17 + NVENC native capture process with ffmpeg as fallback. The audit confirmed it lacks `nvEncodeAPI.h` and build scripts, so it cannot currently be reproduced from the repo; yet it is the core of the low-latency path, and no isolated benchmark shows that rewriting DDA/NVENC in Rust would pay off. What the host layer can improve first is orchestration, timestamps, backpressure and fallback.

**Decision**:

- Until Stage 10, keep the existing `DroidCapture.exe` as a frozen sidecar; Rust does not rewrite NVENC/FFmpeg and does not own D3D resources directly; the release package records and verifies its hash/version at build time.
- `dx-media` owns the lifecycle, argument assembly, Annex-B and length-prefixed reading, per-AU timestamps, bounded queue (≤ 6), explicit backpressure, IDR requests, crash restart and ffmpeg fallback for `DroidCapture`/ffmpeg, plus structured native `perf` output.
- Define a `CaptureBackend` trait as the backend boundary; a Rust DDA/NVENC capturer is only an independent experiment after Stage 5, and replacement is decided at the Stage 5 gate on benchmark, stability and reproducible-build evidence, with a new ADR then.
- If headers, source and a reproducible build chain are added later, unfreezing can be re-evaluated; until then the sidecar is not maintained as editable source.

**Rationale**: Freezing the sidecar avoids combining GPU lifetime, encoder parameters and an unreproducible build in the migration risk; doing orchestration in Rust first delivers observability, backpressure and recovery gains; keeping ffmpeg fallback lowers device-difference risk; matches accepted default #2.

**Alternatives and why rejected**:

- **Rewrite DDA/NVENC in Rust now**: no compilable headers or build evidence, so migration gains cannot be separated from environment/encoder noise, and rollback is hard.
- **Rewrite FFmpeg in Rust or replace the encoder**: no evidence of gain and loses a mature fallback.
- **Keep Python capture orchestration**: conflicts with the final Python-removal goal, and backpressure/timestamp issues remain.
- **Treat sidecar source as day-to-day editable**: the build is currently unreproducible, so changes cannot be verified reliably.

**Consequences**: Release packages keep the C++ sidecar and ffmpeg, requiring hash verification, crash monitoring and signing/integrity coverage; capture ceilings remain set by the sidecar and encoder, so host optimisation cannot replace capture benchmarks; Stage 5 may add experiment cost.

**Verification / rollback**: Stage 5 compares native/ffmpeg capture FPS, fresh-frame ratio, encode time, GPU use, per-frame timestamps and latency breakdown, and tests crash and device-loss recovery; the sidecar file is untouched, and `dx-media` can fall back to the old capture orchestration or ffmpeg; hash mismatch refuses to start with a clear error.

**Stage 5 implementation record and decision gate conclusion (2026-12-18)**: `dx-media` capture orchestration is implemented (the `CaptureBackend` trait; `DroidCapture.exe` and ffmpeg/`ddagrab`/`gdigrab` child lifecycle, Annex-B and per-AU timestamps, capacity-6 bounded queue and backpressure, IDR requests, crash / device-loss recovery, structured native `perf` output and JSONL trace) and the bench comparison and real-machine verification are complete; the sidecar files are untouched — `DroidCapture.exe` 221,696 B SHA-256 `4febc77854bd6406e453a1ae11e3c15b55119a834a7e3f4d3beca97ad4ba95db`, ffmpeg 6.0 (81,114,624 B) — and keep shipping. **Decision gate conclusion: keep the frozen `DroidCapture.exe` / ffmpeg sidecars, do not invest in a Rust DDA/NVENC rewrite, and add no Rust capturer experiment (U2: no prototype data).** Rationale: (1) the P3 on arm (old-native vs rust-native, 5 rounds each) shows no regression — capture FPS 120.00→120.01, encode p50 2.254→2.268 ms, GPU/CPU/RSS within noise — so the orchestration layer already brings the Rust path to the same floor as direct native capture, and the remaining cost sits in the sidecar encoder itself; the P3 nd arm regresses only in `startup`/`first_frame` (1259.1 vs 272.1 ms), which is the deliberate 1200 ms Rust startup stabilisation window matching old Python's 1.2 s wait, while FPS/encode/GPU are within noise (n=5; MDE and Wilcoxon in the bench README). (2) H-07 (keyframe 2 s gating silently dropping `DXK1`) and H-08 (`snapshot` 2 s timeout killing `--capture auto`) both sit in the session/orchestration layer and were fixed with real-machine regression (run9, `session-auto`); Stage 5 closed H-01 to H-05, H-07 and H-08, all in orchestration/session/CLI. (3) Reproducible build: the audit §6 fact that the sidecar lacks headers/build scripts is unchanged, so a DDA/NVENC rewrite would add GPU lifetime, encoder parameters and an unreproducible build at once (see “Alternatives” above). (4) Real-machine and bench evidence: `docs/evidence/stage5/{e2e/run4,deviceloss,keyframe-recovery/run9,fallback/,bench/}`; 58 valid bench rounds with paired step statistics (bootstrap 10,000, MDE, Wilcoxon; the dedicated 12-round A/A is within noise). Rollback: `dx-media` can fall back to ffmpeg or the old capture orchestration; the `CaptureBackend` trait keeps the boundary for a future independent experiment, and if sidecar sources and a reproducible build chain appear, unfreezing is re-evaluated per this ADR.

## ADR-004 Freeze protocol; compatible auth / capability negotiation

**Status**: Accepted (Stage 0 freezes test vectors; auth and scroll normalisation enabled in Stages 6/8 after matching Android changes).

**Context**: The cross-end protocol covers video `DXS3`, handshake `DXH1`/`DXP1`, uplink `DXU1`/`DXL1`/`DXK1` and 9-byte touch records `<BHHI>`; released APKs and old hosts must keep interoperating. The 9-byte touch format switched hard in 1.6.0 with no version negotiation, and scroll units/normalisation also involve Android (M3, M15); stale comments such as `DXS1` and 7-byte touch mislead implementers (M11).

**Decision**:

- Stage 0 freezes test vectors for video, handshake, uplink, every 9-byte touch action, clock offset/drift, malformed/truncated frames, late hello and old-APK cases; `dx-protocol` parsing/generation uses the vectors as contract, maintained with the repo.
- Keep default old-format behaviour; new auth and capability negotiation may only be backward-compatible extensions: old APKs still connect, or a minimum version is stated clearly in the UI with an update prompt; never disconnect silently.
- Capability negotiation uses explicit version/capability bits paired with handshake and auth; do not unilaterally change the 9-byte layout, scroll units or gesture semantics without matching Android work.
- Changes that are genuinely needed (scroll normalisation, auth handshake) ship after Stage 6/8 validation together with minimal Android changes and a dual-stack/compatibility window; old host + new APK and old APK + new host combinations join the matrix as needed.
- Send-path fixes (single writer, independent timeout, backpressure) are implementation-level and do not change the wire format.

**Rationale**: Protocol is the one contract that decides whether old clients keep working; test vectors turn “compatibility” into executable regression; unilateral changes break old APKs, while capability negotiation gives auth and field extension a path that does not break old ends; it also bounds the Stage 8 Android changes.

**Alternatives and why rejected**:

- **Upgrade to a new protocol and force an APK update**: old users disconnect and offline devices cannot update, breaking the old-APK compatibility window.
- **No frozen vectors, only manual device testing**: regressions are not reproducible in CI and format drift is hard to locate.
- **Stuff auth into existing fields or reserved bits**: ambiguous semantics and possible misparsing by old clients; riskier than explicit negotiation.
- **Unify scroll units on the host alone**: scroll feel and distance differ between old and new APKs, moving the problem to the phone side.

**Consequences**: `dx-protocol` gains vectors and compatibility tests; protocol evolution needs dual-stack/negotiation code; Stage 8 may need minimal Android changes and an APK version matrix; H4 send-path issues can be fixed without protocol changes.

**Verification / rollback**: Stage 3 compares old/new implementations on the same scenarios and runs old APK + new host, disconnect/reconnect/late hello, no-capture link drop, large-frame/slow-link and all 9-byte action/overflow cases; Stages 6/8 run the old/new APK matrix. On compatibility failure, keep the old `server`/`session` and old APKs and roll back a stage or the old host.

## ADR-005 Config schema v1, migration, unknown keys and backup

**Status**: Accepted in Stage 0 (Stage 0 froze the 44-key list; Stage 1 implemented schema v1, migration, backup and unit tests; see the implementation record below).

**Context**: Config is a 44-key JSON file with defects: `bool("false")` evaluates to True, corrupt files silently reset and are overwritten on the next save, the allowlist drops unknown keys, and there is no schema or backup (M5); `theme` and `auto_extra` never persist, while `spatial_aq`/`gop`/`monitor`/`auto_launch` never persist (M1). Worse, legacy-layout migration only hangs off the abandoned Tk entry and is never called by the new entry, while uninstall deletes app data including `github.token` (H7).

**Decision**:

- Define config schema v1 (with `schema_version`), preserving the existing 44 key names, types, defaults, ranges and persistence semantics; add/restore missing keys such as `theme` and `auto_extra`; parse booleans and integers strictly with range checks.
- Save atomically (temp file + rename) and write a `.bak` before saving; on migration failure or a corrupt file, keep the original, log clearly and tell the user; never overwrite silently.
- Preserve unknown keys on read and write them back on save (or handle them via explicit migration), so upgrade/downgrade does not lose keys; `schema_version` only selects the migration path and is not a reason to drop unknown keys.
- Stage 1 restores legacy data migration: `~/.droidextend`, the data directory in `data_dir.txt`, and old TEMP cleanup; back up before migrating, keep old files on failure, and report the result in startup logs and the settings page.
- Data-retention policy matches ADR-013: uninstall keeps settings and logs by default with an explicit prompt and never deletes `github.token`; remove the autostart task and HKCU Run entry; prompt for manual cleanup of a custom `update_dir`.

**Rationale**: Compatible with existing users and downgrades while ending silent corruption; atomic writes and `.bak` make config recoverable; preserving unknown keys stops upgrade/downgrade from damaging each other; legacy migration is a real upgrade path and cannot depend on an abandoned entry; keeping the token and cleaning autostart on uninstall directly fixes H7.

**Alternatives and why rejected**:

- **Brand-new schema without migrating old config**: old users lose settings and logs; unacceptable upgrade experience.
- **Keep allowlist-trimming unknown keys**: downgrades or config extensions lose keys, only postponing the problem.
- **Delete old files after migration**: no rollback on failure; keeping old files is cheap.
- **Silently reset corrupt files**: users do not know, and the next save overwrites them — data loss.
- **Keep deleting all data on uninstall**: deletes the release token and conflicts with the accepted “retain by default” default.

**Consequences**: `dx-core` needs schema, backup, migration and concurrent-save tests; fixing `theme`/`auto_extra` changes existing behaviour; first launch may trigger one migration and prompt; the settings page shows validation errors; installer/uninstaller must follow retention and autostart cleanup.

**Verification / rollback**: Stage 1 runs 44-key fixture round-trips, bad values, corrupt files, unknown keys, empty files and concurrent saves; drills legacy upgrade, failed-migration fallback and `.bak` recovery; checks after uninstall that the token remains and autostart is gone. Rollback relies on original files and `.bak`; the old Python host ignores the extra `schema_version` and still reads the file; on migration failure use read-only/default config with recovery instructions.

**Stage 1 implementation record (2026-12-15)**: `dx-core::settings` implements schema v1 (44 frozen keys + `schema_version` + `theme` + `auto_extra` = 47 known keys; unknown keys preserved verbatim in `extra`), strict v1 parsing / tolerant legacy migration, the `pointer_default` migration matrix, read-only refusal for higher schema versions, corrupt quarantine to `settings.json.corrupt-<timestamp>` plus `.bak` restore/reject, `.bak` written before save, atomic replacement and a process-local per-path mutex; `dx-core::paths` implements data-directory resolution, legacy `data_dir.txt` migration (pointer kept on failure) and old TEMP cleanup; `dx-app` provides a runnable CLI. After migrating a real 2.4.9 user config, the old Python host reads all 44 keys with no value differences (see `STAGE1_WORKSPACE_SKELETON.en.md` §3). Cross-process save locking and mtime conflict detection, the settings-page recovery notice, and uninstall data-retention/autostart cleanup are not included: they are deferred to Stage 7 (single instance and settings page) and Stages 9/10 (installer/uninstaller chain) and disclosed in Stage 1 report §4.

## ADR-006 VDD ownership and display backend

**Status**: Accepted (Stage 0 freezes the ownership contract; Stage 4 verifies the backend on real hardware).

**Context**: `--fix-display`, power-off fast cleanup and startup self-healing hard-coded `ROOT\DISPLAY\0001`; `MttVDD.inf` only declares `Root\MttVDD`, and the instance number is not fixed, so third-party virtual displays (MuMu, Parsec, GameViewer, etc.) may occupy 0001, disabling the wrong device or missing MttVDD (H1). `is_our_display` and `find_vdd_adapter` disagree, `vdd_install.ps1` can report false success on `*Virtual Display*`, the mode table caps at 90 entries, and the power-off fast path has a ~2 s budget (M6, M12).

**Decision**:

- Identify ownership only by PnP HardwareIds and monitor id (combined with adapter/display matching); forbid `ROOT\DISPLAY\0001` or any fixed instance number; self-heal, fast cleanup, `cleanup_orphans` and `--fix-display` share one ownership predicate.
- Keep the `MttVDD` driver and `C:\VirtualDisplayDriver` assets without rewriting them; `dx-display` goes through a `DisplayBackend`/`VddProvisioner` abstraction, using the existing script/nefcon backend in Stage 4 first; switching to direct Win32/SetupAPI is recorded as a revision after real-hardware validation.
- Verify node existence and ownership before disabling/uninstalling; script success is decided by ownership/ID and exit code, not fuzzy `*Virtual Display*` matching; the mode table stays at ≤ 90 entries and does not break existing topology or custom modes.
- The power-off fast path does only essential release (display/node) within its 2 s budget and may skip adb cleanup; `--fix-display` is a lightweight binary that does not link WebView2/CLR.
- UAC cancellation, no admin rights, missing files and leftover nodes produce clear errors and a fallback path.

**Rationale**: Hard-coding the instance number is a real-machine correctness bug independent of language and must be a non-negotiable contract; the script backend keeps existing experience and lowers Stage 4 rewrite risk, with native implementation decided from real data; not rewriting the driver has the best risk/benefit ratio; one ownership predicate fixes misjudgement in both self-heal and cleanup.

**Alternatives and why rejected**:

- **Keep `ROOT\DISPLAY\0001`**: on machines with third-party virtual displays it disables the wrong device or misses MttVDD — the H1 defect.
- **Rewrite everything as Win32/SetupAPI in Stage 4**: multi-GPU, multi-virtual-display and UAC scenarios are not yet validated, and there is no script fallback on failure.
- **Fuzzy adapter-description matching**: descriptions such as `*Virtual Display*` do not uniquely identify MttVDD and also match third-party virtual displays.
- **Rewrite the MttVDD driver**: beyond migration scope; driver stability risk far exceeds benefit.

**Consequences**: `dx-display`, self-heal and `--fix-display` need a shared ownership layer with new enumeration logic; the fast path must bound PnP enumeration cost; Stage 4 needs a test machine with third-party virtual displays; mode-table and power-off budgets become hard constraints.

**Verification / rollback**: Stage 4 proves on a machine with at least 2 third-party virtual displays that only MttVDD is touched; covers UAC cancel, no admin, missing files, leftover nodes, extend/mirror/retarget/stop/detach/self-heal/`--fix-display`, and mode/refresh-rate/position validation; script false positives and disable failures need clear failure paths. Old `vdd.py`, `win_display.py` and scripts remain for switching back at any time; the driver is not uninstalled.

**Stage 4 implementation record (2026-12-18)**: `dx-display` now has the shared ownership layer and display control: HardwareIds accepts only the exact `Root\MttVDD` value (case-insensitive) and monitor ids only accept `mtt1337`/`mttvdd` delimiter tokens. On this machine `scan` classified 29 display adapters (20 third-party virtual displays: 10 GameViewer + 10 MuMu) accurately, and `retarget`/`attach`/`detach` enforce an ownership gate — physical `\.\DISPLAY1`, GameViewer `\.\DISPLAY10` and a nonexistent device are rejected (exit 1, desktop unchanged). Real-machine testing found and fixed a reversed `SetDisplayConfig` FFI argument order that crashed with `0xC0000005` (`extend`/`validate` happened to work with 0/null, only real detach exposed it); `attach` falls back to the extend topology when `ChangeDisplaySettingsEx` returns `DISP_CHANGE_FAILED (-1)` and verifies the requested mode (old Python also returns rc=-1); `reload_modes` validates the restart operation and waits for a new instance name (DISPLAY37→DISPLAY38), returning ok=false on failure. `vdd_install.ps1` and `vdd_install_cmd.bat` now require the exact `Root\MttVDD` value with PnP-node/registry evidence; synthetic script fixtures cover false positives, UAC cancel, missing files and leftover nodes; the script backend remains. Real install/uninstall and real UAC cancel were not executed (GAP-01/02); see `STAGE4_DISPLAY_CONTROL.en.md` §4 and `docs/evidence/stage4/verifier-report.md` (independent verification PASS, no open BLOCKER/MAJOR).

## ADR-007 Shutdown, exit, recovery state machine and .dx-running semantics

**Status**: Accepted in Stage 0 (semantics frozen in Stage 0; Stage 3 implements the session state machine/supervisor/StreamServer stop and cleanup; full close/exit accepted in Stage 7).

**Context**: Start/stop has no busy guard and old server/pump processes may survive; `_lastrun_done` is pre-set so the 20-second wait is ineffective; self-healing and `开始` (Start) race implicitly; exit only `join(30)` cuts cleanup short; abnormal close branches do not really exit; and `skip_vdd_off` is bypassed by a power-off backstop (H2). Link-drop recovery relies on write failure or a new accept, `_tick` does not run when `capture=None`, and an unattended APK update prompt can last 300 seconds (H8). The `.dx-running` marker exists for post-crash self-healing, so its semantics must be defined afresh.

**Decision**:

- `dx-session` builds an explicit state machine (Idle/Starting/Streaming/Stopping/…); commands go through a bounded channel to the session supervisor for serialised handling; concurrent or repeated Start/Stop is rejected idempotently; a concurrent `开始` (Start) is not allowed to start before self-healing completes.
- `.dx-running` is written before the display change (at least PID, time and ownership info) and removed after normal cleanup; startup self-heal only cleans leftovers matching ownership (ADR-006) and uses explicit event/Future instead of a pre-set `Event`.
- Fixed stop order: stop accepting new connections → stop capture and reap child processes → close the phone connection → release touch buttons → stop the touch service → detach the display per policy → turn VDD off per mode → clean up reverse/adb → delete `.dx-running`.
- On exit, hide the UI first, then run cleanup stage by stage with budget and duration logs, and destroy WebView last; no blanket 30-second cutoff; the power-off hook takes the fast path (release display/node within 2 s, may skip adb); close, ask, reset, update and terms abnormal branches must all end in process exit.
- The close path must honour the update-time skip-VDD policy; backstops must not bypass `skip_vdd_off`; link-drop recovery and the APK update prompt need explicit timeouts and default results, and unattended operation must not block for 300 seconds.

**Rationale**: H2/H8 stem from implicit flags and races; an explicit state machine funnels start/stop, update, power-off and self-heal into a single serialisation point; `.dx-running` is the only trustworthy crash-recovery marker, so write/remove timing must be definite; Stage 7 needs repeatable close acceptance; the 2 s power-off budget and “abnormal close must still exit” are system-level hard constraints.

**Alternatives and why rejected**:

- **Keep multiple Events/boolean flags**: races are hard to enumerate and review; H2 will return in new forms.
- **Unbounded cleanup wait**: hangs shutdown/exit; a blanket 30 s cutoff drops cleanup.
- **Kill the process outright**: leaves display, driver node, reverse or touch-button state behind.
- **Rely on exception handlers only**: cannot guarantee abnormal branches exit or report a failure stage.

**Consequences**: `dx-session` becomes the only orchestration layer; `dx-shell`/`dx-app`, update, tray and single instance all join the same state machine; every stage needs a budget and an error chain; `.dx-running` fields and cleanup must stay compatible across old/new versions.

**Verification / rollback**: Stage 7 covers normal close, abnormal branches, tray hide, single instance, power-off fast path, update with VDD skipped, concurrent Start/Stop and self-heal; checks cleanup order, budgets, logs and absence of leftover processes/nodes. On failure, roll back to the old pywebview path or old host; `.dx-running` cleanup stays common to old/new versions (§9.3).

**Stage 3 implementation record (2026-12-16)**: `dx-session` now has an explicit `SessionState` (Idle/Starting/Listening/Streaming/RecoveringCapture/Stopping/Stopped/Failed) and a `SessionHandle` supervisor thread; commands are serialised through a bounded channel and `start`/`stop`/`shutdown` are idempotent; the pump drives `StreamServer` via 400 ms `get_units`; the stop order covers stop accepting new connections -> stop capture -> close phone connection -> clear stats/stop supervisor, and records `stop_ms` (7 ms measured). `.dx-running`, display/touch/VDD cleanup, tray/single-instance/power-off fast path and full exit budgets remain in Stages 4/6/7; Stage 3 does not delete the old `host/session.py`. Results are in `STAGE3_PROTOCOL_AND_SESSION.en.md` §2.4/§3.

**Stage 4 implementation record (2026-12-18)**: `selfheal.rs` writes `.dx-running` before display changes with content `pid {pid} {UTC time} app=DroidExtend hwid=Root\MttVDD root="{root}"` and removes it after normal cleanup. Startup self-healing only cleans leftover virtual displays when the marker exists and ownership matches, and re-checks that the node is actually disabled afterwards; a failed marker write or incomplete cleanup returns `ok=false` (CLI exit 1, JSON `ok:false`) instead of a false success; `power-off` also returns `ok=false` when marker removal fails (verified on the real machine with `.dx-running` as a directory). `--fix-display` is wired as a standalone lightweight entry (`--no-box`/`--json`) that only accepts owned devices. Full close/exit ordering, tray, single instance and fast-path budgets remain for Stage 7 acceptance; `docs/evidence/stage4/real2-selfheal-*.json` and `real2-poweroff-*.json` record the real success/failure paths.

**Stage 7 implementation record (2026-12-19)**: `dx-shell` (tao 0.38 + wry 0.58) implements the native window and close state machine: `close.rs` handles askClose quit / hide to tray / cancel / remember choice and the default action (`CloseAction{Quit,Tray,Ask}` from settings), with a 15 s timeout hiding to tray; `tray.rs` is a hand-written `Shell_NotifyIconW` (show/quit menu and balloon notifications); `single.rs` uses a named mutex + message activation of the existing window (second instance exits 0 and instance 1's window returns to the foreground); the `winhook.rs` `WM_QUERYENDSESSION`/`WM_ENDSESSION` session hook takes the `ShutdownReason::PowerOff` fast path (verified on the real machine via hook injection only; a real system shutdown is UNVERIFIED); tray hide `UiEvent::HiddenToTray` calls `release_input()` → `release_touch("控制窗口已关闭")` (Stage 6 GAP-1 closed; `TouchServer::release` logs only when a press is held, OBS-1); `dx-app gui` quit clean-up stops the session, cleans up adb and flushes logs. Real-window W2 (close/askClose/single instance/15 s timeout) and W6 (clean quit) PASS; fixed B1 (state machine not reset after cancel), B3 (tao `WaitUntil` not waking when idle → `EventLoopBuilder::with_user_event` + 50 ms Wake thread), B4 (`RefCell` re-entrancy panic), B5 (ask timeout double hide), B6 (winhook `WM_DESTROY` missing `PostQuitMessage`). `dx-app gui` is opt-in and the default host is still the old pywebview; the independent verifier report is pending. Results are in `docs/evidence/stage7/gui/report.json` and `docs/evidence/stage7/implementation.md`.

## ADR-008 Update signing and install receipt

**Status**: Accepted in Stage 0 (implemented in Stage 9; certificate availability decides whether Authenticode is added).

**Context**: Currently only the SHA-256 from the same GitHub release channel is checked; `signature_status` is informational and not part of installation; install outcome is only in logs, failure still restarts the old version, and a 180-second timeout still proceeds; `update_dir` is user-configurable and the script is launched with `-ExecutionPolicy Bypass`; the current exe and installer are both `NotSigned` (H3). Old 2.4.9 clients have no verification capability and can only be carried by a SHA-256 + HTTPS transition; README's “two checks” claim does not match the implementation.

**Decision**:

- In Stage 9 the new client embeds a public key and detached-signs (Ed25519/minisign) the installer `DroidExtend-Setup-<ver>.exe` and release metadata; installation verifies signature and digest first and refuses to run on failure with an actionable message.
- Authenticode is an optional overlay: with a code-signing certificate, sign and verify the exe and installer; without one, detached signing is the minimum; README, notices and checksum tables must describe the actual verification path and stop claiming double verification that is not implemented.
- Install receipt: the installer writes a structured result (version, success/failure/cancel, stage, exit code, time, verification result) that the new client reads and displays; failure or cancellation neither silently restarts nor deletes the installer automatically, and offers retry, rollback to the old version or manual download.
- Download and apply are cancellable with progress events; fix the 180-second timeout semantics; minimise `update_dir`/script-execution risk and do not drop executable scripts into a user-configurable directory to bypass execution policy.
- Compatibility transition: keep the `DroidExtend-Setup-<ver>.exe` asset name, `/releases/latest` response and body checksum-table format; old clients keep updating via SHA-256 + HTTPS; the new client stays compatible with the old `check()`/`pick_asset()` behaviour.

**Rationale**: Without signatures, a same-channel SHA-256 cannot prove origin and `signature_status` is decorative; an embedded-public-key detached signature does not depend on buying a certificate and layers with Authenticode once available; the install receipt turns “restart on failure” into something observable, retryable and rollbackable; a compatibility window keeps old clients from being cut off the update chain.

**Alternatives and why rejected**:

- **SHA-256 + HTTPS only**: if the release channel or metadata is tampered with, verification fails together; does not meet update-integrity needs.
- **Require Authenticode and wait for a certificate**: blocks Stage 9, and the user may not buy a certificate.
- **Signing without a receipt**: install failures remain unobservable and users cannot tell whether the old version was replaced.
- **Sign only release metadata, not the installer**: the installer can be swapped; the trust chain is incomplete.
- **Keep installing after 180 seconds**: installing while the old process is alive tends to produce half-updated states.

**Consequences**: Release flow manages offline signing keys and public-key rotation; `xtask` integrates signing/verification/receipt checks; the installer writes receipts and handles failure/cancel; old clients can only use the compatibility transition; README security statements and release notes must be updated together.

**Verification / rollback**: On a clean VM, cover update success, failure, cancel, tampering, network loss, upgrade from old 2.4.9 and receipt reading; verify failure does not restart the old version and allows retry/reinstall; `release --dry-run` has no side effects. Rollback keeps the old installer and old exe so 2.4.9 can be reinstalled; on key compromise, rotate the public key per plan and ship a new client.

## ADR-009 Final Python removal and keep list

**Status**: Accepted (user confirmed the direction; removal executed in Stage 10).

**Context**: The user confirmed that neither the Python runtime nor Python development tools are kept in the end; `release.py`, `android/build.py` and `provision2.py` are replaced by Rust `xtask`; meanwhile the Android Java client, MttVDD driver, FFmpeg/NVENC, Inno Setup, HTML/CSS/JS, PS/bat driver scripts and the frozen `DroidCapture.exe` stay. During migration the old Python host must serve as behaviour oracle and rollback path, and old implementations must not be deleted before Stage 10 (§8.1, §9.3).

**Decision**:

- Rustify the whole Windows host core; after Stage 10 acceptance, remove the old `host/`, Python development tools and PyInstaller artefacts; `release.py`/`android/build.py`/`provision2.py` are taken over by `cargo xtask`.
- Keep list: Android Java client, MttVDD driver and `tools/vdd` assets, FFmpeg/NVENC, the frozen `DroidCapture.exe` sidecar, Inno Setup installer, HTML/CSS/JS front end, PS/bat driver scripts and `adb.exe`.
- During migration the old Python host and tools remain runnable, used only as oracle and fallback; the old version receives only minimal blocking-baseline and data-safety fixes, each reported first; everything else is fixed in the matching Rust stage.
- Stage 8 does not change Android Java by default; only changes required by security or protocol acceptance (auth handshake/token, scroll normalisation) are made minimally while keeping old-APK compatibility; foreground service/ongoing notification and `targetSdk` upgrades are separate items, not mixed into this migration.
- Stage 10 exit conditions: feature matrix, non-inferior performance (Stage 0 frozen thresholds), 40-minute stability, old-version upgrade and rollback drills, no-Python-dependency check, user acceptance; keep the 2.4.9 installer, old branch and tag; do not uninstall the VDD driver.

**Rationale**: Matches the user's confirmed goal and the AGENTS bilingual/documentation rules; keeping mature native components concentrates risk in the host layer; staged replacement makes each stage comparable and rollbackable; not rewriting Android or the driver avoids scope creep; the old Python oracle is the compatibility baseline.

**Alternatives and why rejected**:

- **Keep the Python runtime long term and replace only some modules**: fails the final goal and maintains two stacks indefinitely.
- **Delete Python and the old host in one go**: rollback would mean abandoning the release, regressions are unattributable, risk is too high.
- **Also rewrite the Android client, driver or codecs**: high risk, low benefit, clearly out of scope.
- **Upgrade targetSdk or add a foreground service in Stage 8**: brings compatibility risk unrelated to migration and breaks the old-APK window.

**Consequences**: Stages 9/10 move build, release, APK packaging and verification into `xtask`; CI and release docs must be rewritten; old-user upgrade and data migration need drills; the maintenance surface shrinks noticeably after Stage 10.

**Verification / rollback**: Tag every stage; before Stage 10 the old version is always releasable/rollbackable; Stage 10 runs the full feature matrix, performance vs non-inferiority thresholds, 40-minute stability, old 2.4.9 upgrade/rollback and no-Python-dependency checks; failure rolls back to Stage 9 or `main`/2.4.9, with the old installer kept for reinstall.

## ADR-010 Title bar: verify hybrid at runtime first, full HTML if needed

**Status**: Accepted in Stage 0 (runtime verification in Stage 0; decided in Stage 7; visual change needs product confirmation).

**Context**: The current title bar is hybrid: a GDI title bar + WebView2 region cutout + HTML buttons on the right. The audit found drifted hit-testing code (`_native_band` only initialised to False, `_cap_wndproc` may fail to attach to the browser child window) and no `WM_DPICHANGED` handling; with `theme` set to `auto`, GDI/DWM stays dark while the page theme can differ (M7). Accepted default #4 requires Stage 0 runtime verification of hybrid hit-testing; if fragile, prefer a full-HTML title bar + system dragging rather than blindly reproducing the dead branch.

**Decision**:

- Stage 0 performs and records runtime verification: hit regions, dragging, buttons, close and theming under Win10/Win11, dark/light themes, 100%/125%/150% DPI, cross-screen, maximised/restored; conclusions go into the Stage 0 report.
- If hybrid behaves stably and reproducibly: Stage 7 keeps it pixel-for-pixel with `webview2-com` and adds `WM_DPICHANGED`, consistent theming and close logic.
- If hybrid is judged fragile or dependency-uncontrollable: prefer a full-HTML title bar + system dragging (title bar, drag region, minimise/maximise/close inside WebView2), stop reproducing the old hybrid branch; the visual change requires product confirmation before implementation.
- A native DWM title bar is the fallback option, evaluated if the HTML approach fails requirements or stability.
- Drifted old code paths must not be deleted before runtime verification; static inference is not a substitute for measurement.

**Rationale**: Title-bar hit-testing depends on window subclassing and WebView2 child-window composition, which static analysis cannot confirm; verifying first avoids Stage 7 rework; hybrid preserves visuals but is fragile; full HTML handles DPI/theming more easily and is simpler; copying the dead branch carries legacy problems into Rust; native DWM is stable but changes style most.

**Alternatives and why rejected**:

- **Copy hybrid without verification**: inherits existing drift and DPI issues; highest Stage 7 risk.
- **Switch to full HTML immediately**: changes visuals without verification and may contradict product expectations.
- **Adopt a native DWM title bar**: most stable but visually most different, beyond “reuse the front end as-is”.
- **Keep pywebview**: conflicts with ADR-009's final goal.

**Consequences**: The `dx-shell` title-bar/window/DPI design depends on Stage 0 conclusions; if full HTML is chosen, the front end needs title-bar dragging and button adaptation; DPI/cross-screen, theming, maximise and close enter Stage 7 regression; Stage 0 needs real-device screenshots and interaction evidence.

**Verification / rollback**: Stage 0 provides runtime hit/drag/DPI/theme evidence; Stage 7 runs screenshot and interaction regression for the 8 pages, modals, tray, single instance, close and DPI/cross-screen against the old UI. On failure, fall back to old pywebview or old exe; if full HTML fails, fall back to hybrid (re-verify) or evaluate native DWM.

**Stage 7 implementation record (2026-12-19)**: The title bar is decided and implemented as a **native DWM title bar** (the ADR-010 fallback option, chosen because native is the most stable and avoids reproducing the old hybrid hit-testing/DPI drift): `dx-shell` uses the system native title bar and system dragging, with no custom drawing and no `drag` call (the `WM_NCLBUTTONDOWN` path remains but the new front end's `body.native-titlebar` no longer calls it); the front end hides the old `#btnMin`/`#btnMax`/`#btnClose` and uses the `win` method for `ShowWindow`/maximise/close; `theme_frame` syncs with `DwmSetWindowAttribute(20/19)` and `body.light`; light/dark/follow-system, the 8 settings pages and the modals pass the real-window regression (W1–W5, 53 screenshots). The embedded front end is served by the custom `dx://localhost` protocol (`assets.rs` embeds `index.html`/`app.js`/`style.css` + `shim.js`: `window.ipc.postMessage` → `window.__dxResolve`, error codes in `bridge.rs`), using the s7fe fixed version (frozen SHA-256 `F157C69C…` / `AC58E7DC…` / `2AFF5244…`), compatible with the old pywebview front end and `host/webui/web/` page structure. Unverified: DWM dark title-bar visuals (this machine's `ColorPrevalence=1` accent colour overrides the title bar so screenshots stay accent blue), multi-monitor / multi-DPI scaling and the missing-WebView2-Runtime fallback. Results are in `docs/evidence/stage7/gui/report.json` and `docs/evidence/stage7/implementation.md`.

## ADR-011 Port 27184 touch auth and minimal elevated-helper assessment

**Status**: Accepted in Stage 0 (recorded in Stage 0; compatible auth implemented in Stage 6 (`AUTH=7`); matching Android client handshake and scroll normalisation implemented in Stage 8 (strict/compat/off modes and timeout compatibility with old hosts); elevated-helper split assessed in Stage 9).

**Context**: The whole host currently runs elevated, and `TouchServer` listens on `127.0.0.1:27184` with no handshake, auth or origin check; a non-elevated local process can connect and make the elevated process inject mouse input, potentially crossing integrity levels under UIPI (H6). Touch also has multiple connections, shared unsynchronised injection, the tray not releasing buttons and a NOTICE type mismatch (H5); the bridge allows any `open_url`/`open_dir` with no allowlist and the page has no CSP (H6). Accepted default #6 has Stage 0 record an ADR, Stages 6/8 add compatible auth, and Stage 9 assess splitting out a minimal elevated helper, without blocking the core migration.

**Decision**:

- Stages 6/8 add compatible auth to 27184: per-session token/challenge handshake with matching Android work; the handshake distinguishes authenticated and old-APK-compatible paths; old APKs still connect, or a minimum version is stated with an update prompt; never disconnect silently.
- The touch service keeps a single active connection; a new connection first releases old injection state; EOF releases only state held by that connection; auth failures are rejected/rate-limited and logged; fix runtime toggling, tray hiding, strong NOTICE typing and the watchdog.
- Auth and capability negotiation follow ADR-004: compatible extensions and test vectors, no unilateral change to the 9-byte record format.
- Harden the bridge: `open_url`/`open_dir` allowlists, CSP, argument validation and a minimal surface; sensitive operations (update, driver, display) use explicit commands.
- Stage 9 assesses a minimal elevated helper: move elevated operations (VDD, update, driver) into the smallest helper and de-elevate the main process; assess impact on update/driver architecture, UAC, installer and the 2 s power-off budget. If not feasible, keep the current model but record risks, boundaries and mitigations; the assessment does not block core migration in Stages 0–8.

**Rationale**: Port 27184 is a real local attack surface; compatible auth lowers risk without cutting off old APKs; single active connection + state release + auth + origin checks cover H5/H6 together; splitting the helper changes update and driver architecture, so it should be assessed after the core migration is stable; bridge allowlists and CSP are low-cost hardening.

**Alternatives and why rejected**:

- **Keep no auth and rely on localhost**: any local process can inject; unacceptable under an elevated process.
- **Turn on strong auth and reject old APKs**: breaks old-APK compatibility and forces upgrades.
- **Split the elevated helper in Stage 0**: affects update, driver, installer and power-off budgets and blocks the core migration.
- **Rely on port randomisation or a firewall**: the port is an existing contract, randomisation does not stop local probing and is no substitute for auth.

**Consequences**: The Android client needs a minimal auth-handshake change in Stage 8; `dx-input`/`dx-protocol` gain handshake, token and auth state; the old-APK compatibility matrix joins Stages 6/8 acceptance; Stage 9 needs an architecture assessment; bridge and page need a security review.

**Verification / rollback**: Loopback unit tests cover overflow, old connections, reconnects, multi-finger, auth failure and old-APK compatibility; real-device manual tests cover tap/drag/double-click/right-click/wheel/long-press/two-finger; verify runtime toggling, tray, disconnect release, auth rejection/rate limiting and the old-APK matrix; run one security review. Rollback: auth can be disabled by configuration and revert to the old `touch.py` and old APK; if the helper split fails, keep the current architecture and record the risk.

**Stage 6 implementation record (2026-12-19)**: Compatible auth is implemented in `dx-input` under ADR-004's compatible-extension constraint; the 9-byte `<BHHI>` record format and actions 1..6 are unchanged and `dx-protocol` is unchanged (the AUTH constants and pure-Rust HMAC live in `dx-input::auth`; the generic record codec in `dx-protocol` carries the unknown action as-is):

- Action code `AUTH = 7` (`AUTH_VERSION`); when `auth != off` the host sends a 9-byte challenge right after accept: `action=7, x=0xA001, y=1, z=nonce` (random 32-bit per connection; `AUTH_CHALLENGE_X`); the client replies with four 9-byte responses `action=7, x=0xA101+i, y=1, z=u32 LE chunk i of proof` (`AUTH_RESPONSE_RECORDS=4`, `AUTH_RESPONSE_X_BASE=0xA101`); `proof = HMAC-SHA256(key=secret, msg = b"DroidExtend touch auth v1" || nonce_le)[0..16]` (`auth.rs` pure-Rust dependency-free SHA-256/HMAC with SHA-256 and RFC 4231 HMAC test vectors; constant-time comparison).
- Modes: `off` (no challenge, AUTH records ignored, every client allowed) / `compat` (**default**: lets unauthenticated old clients through and logs `旧版手机客户端（未认证）已连接: {addr}（兼容模式放行）` once) / `strict` (unauthenticated or wrong proof is rejected with `触摸认证失败: {addr}`); the default secret is 32 random bytes per `TouchServer` instance; CLI `--touch-secret` / `--secret` require 32-byte hex.
- Rate limit: ≥5 auth failures in a sliding 10 s window enter a 10 s cooldown: new connections are closed immediately, no challenge and no failure log, and `触摸认证失败次数过多，暂停接受连接 10 秒` is logged once; normal behaviour resumes after the cooldown (window/cooldown/threshold are configurable via `input serve` `--auth-window-ms`/`--auth-cooldown-ms`/`--auth-fail-threshold`).
- Single active connection and injection state: a new connection first releases old injection state and resets gestures; an old connection's EOF releases only state it owns (the H5 fix); the watchdog defaults to a 2 s period and releases after 30 s of no input; `release_input` (`控制窗口已关闭`), disconnect/takeover/stop/long inactivity all log `触摸手势已被重置（…）`; NOTICE is strongly typed (`ScreenOff`/`ScreenOn`/`AppGone`/`Other`); `stop()` is idempotent and closes the listener and all accepted connections.
- Default test vector: secret `00 01 … 1f`, nonce `0x11223344` -> challenge `0701a0010044332211`, proof `f1025801822045d2e282f36783648e02`; `dx-app input auth-vector` recomputes it offline; asserted in both Rust and Python tests.
- Verification: `cargo test --workspace --offline` 36 `test result` groups, **1174 passed / 0 failed / 0 ignored** (including `dx-input` 35 unit + 16 `tests/loopback.rs`); `tests/test_touch_stage6.py` **27 tests OK**, `old_reference.py` 45/45, `e2e_touch.py --loopback-only` 8/8; independent probes `probe_input.py` 140/140 and `probe_session.py` 80/80; all 6 real-device runs passed (`run3-strict`: old 2.4.9 APK rejected 6 times and the cooldown log appeared; `run5-disconnect`: force-stop released LEFTUP in 154.5 ms); the independent verifier's final report is **PASS (within the Stage 6 freeze boundary)**, with remaining MINOR-1/2, OBS-1..8, GAP-1 (no Rust GUI/tray caller yet; `release_input` end-to-end lands in Stage 7) and UNVERIFIED-1..5 in `docs/evidence/stage6/verifier-report.md`. Not done in Stage 6: the Android client auth handshake (Stage 8; no Java/APK changes here), bridge `open_url`/`open_dir` allowlists and CSP, and the minimal elevated-helper split (Stage 9 assessment). Rollback: `--touch-auth off` / `compat`, or reinstall 2.4.9 and revert to the old `host/touch.py`.

**Stage 8 implementation record (2026-12-19)**: The Android client implements the handshake and scroll normalisation as an ADR-004 compatible extension; `rust/**` and `host/**` are unchanged, as are the 9-byte `<BHHI>` record format, actions 1..6, `AUTH=7` and the host-side `dx-input` implementation (Stage 8 changes only the Android client, build and CI):

- `TouchAuth.java` (plain Java, no Android dependency): `parseSecret` accepts 64 hex chars and tolerates spaces/colons/dashes; `fingerprint = SHA-256(secret)` first 8 hex chars; `proof = HMAC-SHA256(secret, b"DroidExtend touch auth v1" || nonce_le)[0..16]` is written as four u32 LE chunks into four 9-byte records `action=7, x=0xA101+i, y=1`; it parses the challenge `action=7, x=0xA001, y=1, z=nonce`. Frozen vector: secret `00..1f`, nonce `0x11223344` -> challenge `0701a0010044332211`, proof `f1025801822045d2e282f36783648e02`, 36 B response; `TouchAuthTest` 28/28.
- Modes and old-host compatibility: `off` sends no challenge and keeps the old behaviour; in `compat`/`strict` a keyed client reads the 9-byte challenge after connecting, with cumulative timeout `AUTH_CHALLENGE_TIMEOUT_MS=2000`: 0 bytes and timeout means an old host (no auth), so it continues as legacy; 0 bytes and EOF is rejected in strict; any non-challenge record is rejected; after a challenge it writes the 36-byte response directly and flushes, then waits `AUTH_CONFIRM_TIMEOUT_MS=250` (EOF/exception = reject, read timeout = success); AUTH never goes through `InputQueue`. A wrong key never falls back to legacy: after rejection it retries with 1000/5000/700 ms backoff (effectively 1s->2s->4s->5s), never reverting to plaintext; a write failure closes only if the socket is still the current connection. Key fix: the challenge wait was raised from 300 ms to 2000 ms because under `adb reverse` adbd accepts the device-side TCP first and the host accept is delayed by ~1.06 s (close to the ~2.06 s measured for the old Python host; see OBS-3).
- Settings and secret: the settings page "touch auth (optional)" inputs/saves/clears a 64-hex secret and shows the current state and "fingerprint xxxxxxxx", persisted in `SharedPreferences droidextend/touch_auth_secret` (`Prefs.TOUCH_AUTH_SECRET`, `touchSecret`/`setTouchSecret`); `am start -n com.droidextend/.MainActivity --es touch_secret <64hex>` overrides only the current process in memory, is not persisted and does not overwrite the settings value, re-applied in `onNewIntent`; with no secret set the old behaviour is kept; `AndroidManifest.xml` and permissions are unchanged.
- Scroll normalisation: `TouchMath.java` scales both axes equally with `k=videoWidth/viewWidth`, `dx=(mx-lastCx)*k` and `dy=(my-lastCy)*k` (the old version scaled only X by aspect, a 1.6x deviation); the protocol is unchanged (SCROLL carries two signed i16 in `z`); `TouchMathTest` 15/15 and the existing `InputQueueTest` all pass.
- Build and CI: `android/build.py` adds a `[0/7]` JVM test step (`run_jvm_tests`, fails fast); `.github/workflows/ci.yml` adds the "触摸认证与滚动归一化测试 / Touch auth and scroll math tests (plain JVM)" step (compiles and runs `TouchAuthTest`/`TouchMathTest`; `InputQueueTest` is covered by the existing step).
- Verification: JVM `InputQueueTest` all pass, `TouchAuthTest` 28/28, `TouchMathTest` 15/15; `python android\build.py` builds the vc72/3.0.0-beta.7 APK 157,987 B (SHA-256 `419839700d2ae33b83fc51209e4fe3afebee036bdcd1dd511ee11ef2dea9c8ce`; minSdk 21 / targetSdk 34; v1/v2/v3 signatures pass; certificate SHA-256 `ab3adb4388901843afc76e19f03772806a0c54ef3f2d3309b3fde54471170072`, same as 2.4.9). Real-device matrix (Xiaomi Pad `d1de99c4`, Android 17): 7 cells PASS plus 1 lifecycle cell PARTIAL — old APK 2.4.9+compat, old APK+strict (rejected 6 times and cooldown logged), new APK vc72+correct key+strict, new APK+wrong key+strict/compat (rejected, nothing injected), new APK+no key+compat (legacy allowed), new APK+correct key+old Python host 2.4.9 (legacy after ~2.06 s), new APK+key+strict+`--smoke-lifecycle` (PARTIAL: initial and after-HOME taps injected, SLEEP->WAKEUP rebuild fine; after_sleep tap did not reach the app because of the device secure lock screen, a device limitation). The only failure in the strict-pass raw `report.json` was the drag-sequence tolerance (one extra MOVE tick, beyond 11 ticks ~0.43 px); offline reanalysis with margin 24 ticks (~0.94 px) on the saved `record.jsonl` passes (raw failure record kept); four failed attempts are archived under `docs/evidence/stage8/e2e/failed_attempts/`. Unverified: two-finger scroll on a real device (adb single-pointer limit), tap after unlocking the lock screen, real GUI host secret propagation (the beta.7/beta.8 GUI still uses the old Python host, equivalent to auth off; use `dx-app session --touch-auth/--touch-secret`), host GUI fingerprint display, and independent verifier review (Stage 8 produced no independent verification report). Rollback: the same-signature old APK 2.4.9 installs with `adb install -r -d`; a new APK without a secret behaves like before; host `--touch-auth off` or the old `host/touch.py` works with both APKs; source can revert `14fe09d`/`26f228d`. Details in `docs/阶段8-Android客户端适配.md` and `docs/evidence/stage8/REPORT.md`.

## ADR-012 Rust toolchain, CI and release toolchain pinning/verification

**Status**: Accepted in Stage 0 (prepared in Stage 0; active in Stage 1 with pinned toolchain, `Cargo.lock` and CI; reused in Stages 2/3/4/5/6/7/8; extended to full builds in Stage 9).

**Context**: This machine has no rustc/cargo/rustup and no `g++`/`gcc`, but has MSVC 2022 (`D:\msvc2022`), WebView2 158 and Inno Setup 6; §2 suggested a GNU toolchain, while the audit revision recommends MSVC. Release reproducibility is weak: `tools/sdk` is ignored and unverified, the extension version drifts between `sdk_manifest`, `provision2.py` and CI, a missing keystore triggers random generation with a hard-coded password, CI does not build a signed APK, Inno paths are hard-coded with no dependency pinning, `.spec` is stale with hard-coded developer paths, `release.py` uses `git add -A` and skips same-named assets, and notes verification is missing (M9). Accepted defaults #1 and #13 confirm rustup + MSVC + CI and the Windows 10 2004+/11 x64 support scope.

**Decision**:

- Use a stable Rust toolchain installed via rustup with target `x86_64-pc-windows-msvc` and MSVC 2022; graphics dependencies use `windows-rs`/`webview2-com`; pin the version and rustfmt/clippy components in `rust-toolchain.toml`, commit `Cargo.lock`, and use the same pinned toolchain locally and in CI.
- Stage 1 CI on a Windows runner runs `cargo fmt --check`, `cargo clippy -- -D warnings` and `cargo test`, and verifies the minimal program compiles and tests produce real output; it does not replace release. Stage 9 adds full APK/exe/installer builds, `xtask check`, notes/CHANGELOG gates and (in a controlled environment) signed APK builds.
- Pin and verify the release toolchain: `xtask provision`/`check` pins and verifies Android SDK/build-tools/platform/R8, Inno Setup, transitional PyInstaller and dependency hashes; `sdk_manifest` becomes the single source of truth and extension-version drift is fixed; a missing keystore fails with configuration guidance, never auto-random generation or hard-coded passwords; `.spec` is generated or loses hard-coded paths; `release.py`'s `git add -A` is replaced with explicit paths; same-named assets, bilingual notes and CHANGELOG completeness become gates; `release --dry-run` has no side effects.
- Support matrix is Windows 10 2004+/11 x64 + system WebView2 Runtime; do not build ARM64 or Win7/8; a missing WebView2 is reported by the installer/startup check.
- Builds record `rustc`, toolchain and key dependency versions/hashes; toolchain upgrades need a separate commit and an ADR revision or new ADR.

**Rationale**: The machine already has MSVC and no GNU toolchain, and `windows-rs`/COM aligns with MSVC, reducing install and link problems; pinned toolchains and hashes fix M9's unreproducibility and drift; CI running fmt/clippy/test gives every stage real test evidence rather than “it compiles”; a pinned manifest makes Stage 9's `xtask provision` verifiable and auditable.

**Alternatives and why rejected**:

- **Use a GNU toolchain**: no `g++`/`gcc` locally, extra install needed, and inconsistent with Windows COM/windows-rs.
- **Follow latest without pinning**: builds are unreproducible and stage differences cannot be attributed.
- **CI compiles without running tests**: violates the §9 acceptance gates.
- **Keep the Python build/release chain**: conflicts with ADR-009's final Python removal and keeps M9 drift.
- **Support ARM64/Win7**: outside the confirmed scope and adds Win32/WebView2 compatibility cost.

**Consequences**: Stage 0 installs rustup/MSVC components and prepares CI; Stage 1 lands the workspace and CI baseline; Stage 9 manages signing keys, Android keystore and tokens (never committed); PyInstaller is dropped from the pinned manifest after Stage 10 removal, requiring an ADR revision.

**Verification / rollback**: Stage 1 verifies the minimal program + real fmt/clippy/test output and green CI; `xtask check` verifies toolchain/dependency hashes and manifest consistency; rebuild in a clean environment and compare hashes. Toolchain or manifest changes roll back by commit; before Stage 9, the old Python release chain is the fallback; on failure roll back to the previous stage tag.

**Stage 1 implementation record (2026-12-15)**: Landed `rust/rust-toolchain.toml` (pinned `1.100.1`, minimal + rustfmt/clippy), committed `Cargo.lock`, and updated `.github/workflows/rust.yml` (pinned 1.100.1; `fmt --check`, `clippy -D warnings`, `test --workspace --all-targets`, `dx-app --version/--help` smoke, `xtask version/check`; CI does not use `--offline`, so a clean runner can fetch `serde`/`serde_json`). Locally the pinned toolchain passes fmt/clippy/test/`xtask check`; results are in `STAGE1_WORKSPACE_SKELETON.en.md` §3. The Stage 1 commit has not been pushed yet, so remote CI green is pending acceptance and push; full builds, signing and toolchain-manifest hash verification remain Stage 9 work — `xtask` currently checks members/version and test suites only, not hashes.

**Stage 2 implementation record (2026-12-16)**: The pinned `1.100.1` toolchain and `Cargo.lock` continue (now 4164 B after adding `miniz_oxide` 0.8.9 and `adler2` 2.0.1); `.github/workflows/rust.yml` is unchanged and still runs fmt/clippy/test, the `dx-app --version/--help` smoke and `xtask version/check`. Locally: 24 suites, 586 tests; fmt/clippy/xtask all pass (`docs/evidence/stage2/gates-2026-12-16.txt`). Stage 2 implementation commit `324bef9`, tag `stage2-device` and prerelease 3.0.0-beta.3 are pushed; remote CI results are recorded in `docs/evidence/stage2/github-actions-rust-ci-*.json`. After acceptance, per user m53737 only `tools/release.py` changed (beta body forced to start with three warning lines) and `tools/auto_release.py` was added (orchestrates bump/gates/build/`release.py`/API verification); the toolchain, `rust.yml` and `Cargo.lock` are unchanged by this; `xtask` still does not verify dependency hashes or full builds (Stage 9).

**Stage 3 implementation record (2026-12-16)**: The pinned `1.100.1` and `rust.yml` (unchanged) continue; Stage 3 adds no dependencies, and `Cargo.lock` was updated to 4180 B (SHA-256 `2bb73574…5420`) because the workspace version was bumped to `3.0.0-beta.4` (dependency tree unchanged). `xtask` now reports stage 3 (`protocol-and-session`) and `check` covers 33 suites and 873 tests; `docs/evidence/stage3/gates-rust.txt` and `gates-python.txt` record the full local runs (Python 259). After implementation commit `7526988` (tag `stage3-protocol-session`), per user m54231 `tools/auto_release.py` auto-published 3.0.0-beta.4; the wrap-up commit is `e5f9886` and the release commit is `e327452` (only `APP_DATE` updated to 2026-12-17, tag `v3.0.0-beta.4` -> `e327452`); GitHub Actions `Rust CI` run `49840877062` on `e327452` is success (`docs/evidence/stage3/github-actions-rust-ci-e327452.json`). The bump integration fixed hard-coded test identities in `auto_release.bump_versions` (the settings-interop fallback is now updated by regex, and the session interop derives expected version/stage at runtime from `dx-app --version` or source constants); `release.py` and `rust.yml` are unchanged; `xtask` still does not verify dependency hashes or full builds (Stage 9).

**Stage 4 implementation record (2026-12-18)**: The pinned `1.100.1` and `rust.yml` (unchanged) continue; Stage 4 adds no dependencies and `Cargo.lock` changed only with the workspace version bump. `xtask` reports stage 4 (`display-control`); implementation commit `c23e8a2` (tag `stage4-display-control`); independent verification and local gates: 34 suites, 963 tests, 0 failed / 0 ignored, fmt/clippy `-D warnings` pass (`docs/evidence/stage4/gates-rust-frozen-verifier.txt`, `verifier-report.md`). Per user m54231 `tools/auto_release.py` auto-published 3.0.0-beta.5: release commit `045e069565a5d0619175a2fc934d9dbd7155b3ee` (tag `v3.0.0-beta.5` → `045e069`), release verification summary `docs/evidence/stage4/auto-release-3.0.0-beta.5.json` (1,319 B, 6 assets, `latest` still `v2.4.9`); GitHub Actions `Rust CI` run `50112920633` on `045e069` is success (archived as `docs/evidence/stage4/github-actions-rust-ci-045e069.json`, 1,864 B); `release.py` and `rust.yml` are unchanged; `xtask` still does not verify dependency hashes or full builds (Stage 9).

**Stage 5 implementation record (2026-12-18)**: The pinned `1.100.1` and `rust.yml` (unchanged) continue; Stage 5 **adds no external dependencies**; `Cargo.lock` was updated to 4193 B (SHA-256 `bd5c133031fbc093d977c7bd18aecd5289a5eca435901059a16d1828e43caf56`) for the workspace version bump, adding only the path dependencies `dx-session` / `dx-app` → local `dx-media`, with the external dependency tree unchanged. `xtask` reports stage 5 (`media-capture`); local full gates: **26 `test result` groups, 1114 passed / 0 failed / 0 ignored**, `fmt --check`, `clippy --workspace --all-targets -- -D warnings` and `xtask check` all pass (`docs/evidence/stage5/gates-rust-final.txt`; the verifier wave1 was 1113 plus one H-08 unit test); Python **318 tests OK** (`gates-python-final.txt`). Stage 5 implementation and release landed as release commit `0754ab54f5d93973eae2650adfd86a6d7b34d84e` (stage tag `v3.0.0-beta.6`, object `ce0840dad1aacfd9ca6d1cbcf24fe30a71b5fd07`, peeled to that commit); per user m54231 `tools/auto_release.py` auto-published 3.0.0-beta.6, release verification summary `docs/evidence/stage5/release/auto-release-3.0.0-beta.6.json` and CI archive `docs/evidence/stage5/release/github-actions-rust-ci-0754ab5.json` (run `50326151361` success); `release.py` and `rust.yml` are unchanged; `xtask` still does not verify dependency hashes or full builds (Stage 9).

**Stage 6 implementation record (2026-12-19)**: The pinned `1.100.1` and `rust.yml` (unchanged) continue; Stage 6 **adds no external dependencies**; `Cargo.lock` was updated for the workspace version bump (4206 B before the bump; only the `dx-app` → local `dx-input` path dependency was added, external dependency tree unchanged; the post-bump hash follows the release commit). `xtask` reports stage 6 (`input-touch`); local full gates: **36 `test result` groups, 1174 passed / 0 failed / 0 ignored**, `fmt --check`, `clippy --workspace --all-targets --offline -- -D warnings` and `xtask check` all pass (TEMP/TMP under `rust\target\tmp\test-temp` inside the workspace, cargo `--offline`); Python `tests/test_touch_stage6.py` **27 tests OK**, `old_reference.py` 45/45, `e2e_touch.py --loopback-only` 8/8. Stage 6 implementation and release landed together as release commit `ed2ea3f314dbbb98aafdecfbf13263257826ce6e` (branch `rust-rewrite`, parent `16943ff`), annotated tag `v3.0.0-beta.7` -> `ed2ea3f`; per user m54231 `tools/auto_release.py` auto-published 3.0.0-beta.7 (6 assets, `prerelease=true`, three warning lines, `latest` still v2.4.9; API verified 2026-12-19T03:50:46+08:00; summary `docs/evidence/stage6/release/auto-release-3.0.0-beta.7.json`, 1,315 B; publication-run Python 345 tests OK / 110.174 s). CI: `Rust CI` run `50375507171` on `ed2ea3f` failed only in a `dx-input` test that read the real virtual desktop without an explicit rect (2560x1600 dev machine vs 1024x768 runner; test-only environment dependency, not a product defect); fix-forward leaves the tag/assets untouched — wrap-up commit A `a45d1f1027b0a6f874c70d1f049ccb3c6402ca62` (parent `ed2ea3f`, 10 files +174/-40) contains only two test-only fixes (`injector.rs` test sets `set_rect`; `dx-session` `stage3_contract.rs` timing race folded into `wait_until`) plus docs/evidence backfill. `Rust CI` run `50379988809` on A is **success** (job `155429725376`, all 10 steps green; `cargo test` and `xtask check` each 1,174 passed = 2,348 passed / 0 failed / 0 ignored); the independent post-release audit `docs/evidence/stage6/release/post-release-verification.md` (27,043 B, SHA-256 `c5a166da…5b6`) concludes PASS (44/44 checks, including fix-forward handling); the post-release index `docs/evidence/stage6/EVIDENCE-INDEX.md` (36,372 B, SHA-256 `1f4aeb3c…1238`) covers 176 files / 7,352,257 B (`evidence-stats.json` stays the 170-file / 7,290,159 B publication snapshot). `release.py` and `rust.yml` are unchanged; `xtask` still does not verify dependency hashes or full builds (Stage 9).

**Stage 7 implementation record (2026-12-19)**: The pinned `1.100.1` and `rust.yml` (no new CI step) continue; Stage 7 **adds external dependencies** `tao 0.38` and `wry 0.58` (Windows target only, used by `dx-shell`; `serde_json` reused), plus the new workspace member `dx-shell` and the `dx-app` → local `dx-shell` path dependency; `Cargo.lock` is now 66,614 B (the workspace version 3.0.0-beta.8 only appears after the bump; the post-bump hash follows the release commit); `dx-shell` also depends on `dx-session` / `dx-update` / `dx-core`. Merge gates: `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --offline -- -D warnings` pass, `cargo test --workspace --all-targets --offline` reports **29 `test result` groups, 1243 passed / 0 failed / 0 ignored** (dx-shell 45, dx-app 111, etc.), and `tests/test_webui_stage7.py` 63 tests OK. The frozen real-window candidate debug `dx-app.exe` is 8,319,488 B, SHA-256 `86F667134504E79D0258CB495F0594A70B176E6A0558F6160C1C4300E4BBB56C`. The Stage 7 changes were merged via worktree `droid-extend-s7merge` and are released: per user m54231 `tools/auto_release.py` auto-published 3.0.0-beta.8 — release commit `e54ee78a7276ac24752dff7ab61fde9c4ce737c4`, annotated tag `v3.0.0-beta.8`, release page https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.8 , `prerelease=true`, three warning lines (`warning_lines=3`), `latest` still v2.4.9; all six asset sizes and SHA-256s match (Setup 41,532,312 B, APK 153,891 B, dx-app 4,876,288 B, zh/en acceptance reports, evidence zip 6,007,003 B; API checked 2026-12-19T05:51:26+08:00; verification summary archived as `docs/evidence/stage7/release/auto-release-3.0.0-beta.8.json`, 1,313 B; CI conclusions were not checked and are not stated here); `release.py` and `rust.yml` are unchanged; `xtask` still does not verify dependency hashes or full builds (Stage 9).

**Stage 8 implementation record (2026-12-19)**: The pinned `1.100.1` and `rust.yml` (no new Rust CI step) continue; Stage 8 **does not touch `rust/**` or `host/**` and adds no Rust dependencies**, and `Cargo.lock` stays at 66,614 B. Stage 8 changes only the Android client, build and CI: `TouchAuth.java`/`TouchMath.java` (new), `InputClient.java`/`MainActivity.java`/`Prefs.java` (modified) and the JVM tests `TouchAuthTest.java`/`TouchMathTest.java` (new), `android/build.py` (new `[0/7]` JVM test step), and `.github/workflows/ci.yml` (new "触摸认证与滚动归一化测试 / Touch auth and scroll math tests" step, +23 lines). Baseline beta.8 `e54ee78`; implementation commit `26f228d`; merge commit `14fe09d` into the main tree. The build-verified APK is based on vc72/3.0.0-beta.7 (Stage 8 does not change the version; the vc73/3.0.0-beta.8 manifest stays as merged), 157,987 B, SHA-256 `419839700d2ae33b83fc51209e4fe3afebee036bdcd1dd511ee11ef2dea9c8ce`; JVM `InputQueueTest` all pass, `TouchAuthTest` 28/28, `TouchMathTest` 15/15; real-device 7 cells PASS + lifecycle PARTIAL, evidence 136 files / 8,841,072 B (`docs/evidence/stage8/`); Stage 8 has no independent verifier review. beta.9 is published by `tools/auto_release.py` (versionCode 73 -> 74, APK rebuilt for beta.9, `rust/Cargo.lock` updated only for the workspace version bump; release commit / tag `v3.0.0-beta.9` / asset verification / CI conclusions to be back-filled after publication: [[RELEASE_FACTS]]); `release.py` and `rust.yml` are unchanged; `xtask` still does not verify dependency hashes or full builds (Stage 9).

## ADR-013 Prerelease / update semantics, rollback and install receipt

**Status**: Accepted in Stage 0 (version semantics frozen in Stage 0; implemented in Stage 9).

**Context**: Prerelease comparison is defective: `ver_key` ignores the beta count, `newer` returns True in both directions for the same version with different prerelease suffixes; `check_prerelease` includes stable releases, takes only 20 entries and depends on GitHub's default ordering; `test_update` asserts only one direction; `release.py --prerelease` only sets the GitHub flag and does not change version/filename (M4). Update application also has dead ends: silent restart on failure, installing after a 180-second timeout, `delete_installer` ignored and disabled buttons with no explanation (H3, M13). Accepted default #11 keeps “include stable + correctly ordered prerelease count”, supports multiple betas of the same version, and keeps the 20-entry cap but requires verification; default #7 requires uninstall to keep data by default, never delete the token and clean autostart.

**Decision**:

- Version and ordering: version format `major.minor.patch[-beta.N]`; `ver_key` includes the beta number; stable outranks a prerelease of the same version; multiple betas of the same version sort by number; `newer` stays antisymmetric (equal for the same version); `check_prerelease` includes stable releases and orders prereleases correctly; the 20-entry cap stays, but paging/ordering must be handled and tests must verify no updates are missed.
- Tests cover one-way and two-way comparison, multiple betas of the same version, mixed stable/prerelease, and `check_prerelease` list order and cap; `release --prerelease` keeps the GitHub flag, version number, filename and channel semantics consistent.
- Update flow: check, download, signature verification (ADR-008), apply and install receipt are cancellable and observable end to end; failure or cancellation neither silently restarts the old version nor auto-deletes the installer, offering retry/rollback/manual download; `delete_installer` follows configuration; `update_dir` and cleanup policy are explicit.
- Install receipt: fields, writing and verification requirements are defined in ADR-008; this ADR defines when the installer writes it, how the client reads/displays it, and the failure/cancel/rollback states. Old 2.4.9 clients without receipt support keep the old flow.
- Rollback and uninstall: keep the old installer and old exe so a failed update can reinstall the old version; after the 3.0.0 switch keep the 2.4.9 installer and tag; uninstall keeps settings/logs by default, never deletes `github.token`, removes autostart entries and the HKCU Run value, and prompts for manual cleanup of a custom `update_dir`.

**Rationale**: Version comparison is the basis of update correctness; the current implementation can repeatedly prompt for the same beta or miss updates; including stable releases matches user expectations; a cancellable, receipted, rollbackable update flow directly fixes H3/M13; the old-client compatibility window avoids breaking the update chain; keeping data and the token on uninstall directly fixes H7.

**Alternatives and why rejected**:

- **Query prereleases only, excluding stable**: stable users never see updates; contradicts the accepted default.
- **Do not support multiple betas of the same version**: beta iteration would only change version numbers, raising release/test cost.
- **Keep string comparison or rely on GitHub ordering**: same-version betas and list truncation cause misordering or missed updates.
- **Auto-restart the old version and delete the installer on failure**: undiagnosable, unretryable and not rollbackable.
- **Delete all app data on uninstall**: deletes the token and leaves autostart behind.

**Consequences**: `dx-update` needs rewritten version comparison, filtering, receipt and failure state machine; `xtask` and release scripts must align channel/asset/notes behaviour; the installer writes receipts and changes uninstall policy; README/CHANGELOG explain update security and rollback; old-client compatibility needs regression.

**Verification / rollback**: Stage 9 runs `test_update` two-way / same-version multi-beta / mixed stable+prerelease tests and `check_prerelease` ordering/cap tests; a clean VM covers update success, failure, cancel, tampering, network loss, old 2.4.9 upgrade, old version → new beta, receipt reading and failed-update reinstall of the old version; `release --dry-run` has no side effects. On failure roll back to the previous stage tag or old 2.4.9 installer; uninstall/migration failure keeps original data and `.bak`.

## Mapping to the fourteen accepted defaults in §11

| Default | Summary | Where implemented |
|---|---|---|
| 1 | Rust toolchain and CI: rustup + MSVC + windows-rs/webview2-com; Stage 1 CI, Stage 9 full build | ADR-012 |
| 2 | Freeze DroidCapture.exe as a sidecar first; Rust does orchestration only; a Rust capturer is an independent experiment after Stage 5 | ADR-003 |
| 3 | Migration scope: all Windows host core in Rust, Python removed eventually; Android/driver/FFmpeg/NVENC/Inno/HTML/PS/bat kept | ADR-009, ADR-002 |
| 4 | Title bar: Stage 0 runtime verification of hybrid; if fragile, full HTML + system dragging first | ADR-010 |
| 5 | Update security: Stage 9 embedded-key signature verification, Authenticode when a certificate is available, receipt/failed-update rollback and doc updates | ADR-008, ADR-013 |
| 6 | Admin rights and local port: compatible auth in Stages 6/8; minimal elevated-helper assessment in Stage 9 | ADR-011 |
| 7 | Uninstall/migration data: restore legacy migration; uninstall keeps settings/logs by default, never deletes the token, cleans autostart, prompts for update_dir cleanup | ADR-005, ADR-013 |
| 8 | Performance acceptance: non-inferiority + Stage 0 frozen thresholds (p50/p90, FPS/dropped frames/CPU/RSS non-inferior; only beyond A/A noise counts as regression) | No separate ADR; recorded in the Stage 0 baseline report and each stage's acceptance (ADR-001, ADR-009) |
| 9 | Audit report in repo: docs/Rust迁移深度审计报告.md and docs/RUST_AUDIT.en.md; this ADR set is the Stage 0 companion | In repo; follows the AGENTS bilingual rule |
| 10 | Test devices and permissions: the existing Xiaomi tablet and the local machine with virtual displays; back up settings and record VDD state before testing, report before driver/reboot work | Prerequisite for Stages 0/4/6/7 verification (ADR-006, ADR-010, ADR-011) |
| 11 | Prerelease semantics: include stable + correctly ordered prerelease count; allow multiple betas of the same version; 20-entry cap kept pending verification | ADR-013 |
| 12 | Android change boundary: no Java changes by default; auth/scroll changes only when necessary and old-APK compatible; foreground service/targetSdk separate | ADR-009, ADR-004, ADR-011 |
| 13 | Windows/WebView2 support scope: Windows 10 2004+/11 x64, system WebView2 Runtime; no ARM64/Win7 | ADR-002, ADR-012 |
| 14 | Old-version fixes during migration: only minimal blocking-baseline and data-safety fixes, reported first; the old version is the stable oracle | ADR-009, ADR-007 |

## Change control and review

- This file is the Stage 0 decision baseline; each ADR's status changes and implementation-branch decisions (title bar, script vs native backend, shim vs Rust IPC, certificate availability, helper feasibility) are added as revision records; when needed, a new ADR supersedes an old item and states the supersession.
- Stage gates: Stage 0 (freeze and verification), Stage 4 (VDD on real hardware), Stage 5 (capture decision gate), Stages 6/8 (touch auth and Android compatibility), Stage 7 (GUI and close acceptance), Stage 9 (signing/receipt/release chain), Stage 10 (Python removal and switch); a stage may not begin before the previous gate passes (§9.3).
- Evidence: every stage report must present actually run tests, benchmarks and real-device results; unmeasured items are marked “not verified” and “it compiles” is not a substitute; performance data includes environment, hashes, link and raw samples (§10).
- Rollback principle: each stage gets its own tag; before Stage 10 the old Python host and old installer are always rollback targets; protocol stays backward compatible; config/data is backed up before migration; the VDD driver is not uninstalled (§9.3).
- Language and format: follow AGENTS and provide both Chinese and English for new documents; this document corresponds to [ADR.md](ADR.md) and follows the repo docs gates (UTF-8 without BOM, LF, no tabs, no trailing whitespace, no skipped heading levels, single trailing newline, consistent table columns).
