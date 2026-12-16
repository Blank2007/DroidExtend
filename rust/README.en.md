# DroidExtend Rust workspace (stage 3: protocol and session management)

<p align="center"><a href="README.md">简体中文</a> · <b>English</b></p>

> **Stage 3: protocol and session management.** `dx-protocol` now covers all 438 frozen protocol vectors (DXS3/DXS2 handshake, frame header/stream, DXH1/DXP1/DXU1/DXL1/DXK1 uplink, touch records and input queue, phone clock/latency/stats models); `dx-session` implements the single-writer `StreamServer` (non-blocking, independent read/write deadlines, H4 send timeout and slow-client isolation), the explicit session state machine, `_keep_link` reverse re-establishment, capture watchdog and stats; `dx-app` adds the `proto` and `session` subcommands. Stage 3 is implemented and verified on the real device (2026-12-16), and per the user's instruction was auto-published on 2026-12-17 as prerelease [v3.0.0-beta.4](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.4) (behavior identical to 2.4.9, no later-stage implementation; `Rust CI` run `49840877062` success; awaiting acceptance); the report is [STAGE3_PROTOCOL_AND_SESSION.en.md](../docs/STAGE3_PROTOCOL_AND_SESSION.en.md). The release flow is **not replaced** and Rust is **still not wired into** `tools/release.py`; `tools/auto_release.py` orchestrates beta prereleases and enforces three beta warning lines at the top of the release body. Stage 2 was accepted on 2026-12-16 and published as [v3.0.0-beta.3](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.3); old 2.4.9 remains the stable release.

> Related: [Stage 3 acceptance report](../docs/STAGE3_PROTOCOL_AND_SESSION.en.md) (Chinese: [阶段3-协议与会话.md](../docs/阶段3-协议与会话.md)), [Stage 3 verifier report](../docs/evidence/stage3/verifier-report.md), [Stage 2 acceptance report](../docs/STAGE2_ADB_ANDROID_DEVICE_MANAGEMENT.en.md) (Chinese: [阶段2-ADB与Android设备管理.md](../docs/阶段2-ADB与Android设备管理.md)), [Stage 1 acceptance report](../docs/STAGE1_WORKSPACE_SKELETON.en.md), [Stage 0 acceptance report](../docs/STAGE0_ACCEPTANCE.en.md), [Rust migration audit](../docs/RUST_AUDIT.en.md), [ADR](../docs/ADR.en.md), [Protocol freeze](../docs/PROTOCOL_FREEZE.en.md), [Configuration freeze](../docs/STAGE0_CONFIG_FREEZE.en.md).

## Current status

- **Version**: the workspace and `host/version.py` are now `3.0.0-beta.4` (Stage 3 prerelease backup; the Stage 3 implementation baseline was `3.0.0-beta.3`). Beta.4 changes version identifiers only, with behavior identical to 2.4.9; `2.4.9` remains the stable release.
- **Code state**: `dx-core` implements eight modules (`settings`, `paths`, `log`, `clock`, `error`, `version`, `i18n`, `notify`); `dx-protocol` implements `error`/`video`/`frame`/`uplink`/`touch`/`clock` with all frozen vector tests; `dx-device` is implemented; `dx-session` implements `server`/`session`/`state`/`capture`/`replay`/`keep_link`/`watchdog`/`stats`/`note`; `dx-app` adds `proto` and `session` to `device`; the other five crates (`dx-media`, `dx-display`, `dx-input`, `dx-update`, `dx-shell`) remain Stage 0 placeholder constants with three unit tests each.
- **Settings schema v1**: 47 known keys = the 44 frozen keys + `schema_version` (=1) + `theme` (default `auto`) + `auto_extra` (default `""`); unknown keys are preserved; a higher schema version is read-only and refuses to save; corrupt files are quarantined as `settings.json.corrupt-<unix_ms>` with `.bak` restore/reject; the old valid file is backed up before saving; canonical JSON (UTF-8 no BOM, LF, two-space indent, sorted keys, no trailing newline); in-process per-path lock + same-directory temp file fsync + atomic rename.
- **Old-data migration**: the `data_dir.txt` pointer is removed only when every copy/skip succeeds with no errors; failures keep the pointer; old TEMP cleanup touches only the four known items; `~/.droidextend/settings.json` migration keeps the old file and never overwrites an existing target.
- **Dependencies**: `dx-core` uses `serde = 1` (derive) and `serde_json = 1`; `dx-device` uses `miniz_oxide = 0.8.9` (`default-features = false`, `features = ["with-alloc"]`; transitive `adler2` 2.0.1) for APK manifest DEFLATE; `dx-protocol`, `dx-session`, `dx-app` and `xtask` have zero external dependencies (`dx-protocol` depends only on `dx-core`); Stage 3 **adds no dependencies**. Tokio/crossbeam/parking_lot are not used; everything uses `std` threads, `sync_channel`, `Mutex`/`Condvar` and `TcpListener` (ADR-001). `Cargo.lock` is committed and pins dependency versions (4180 B after the Stage 3 bump).
- **Toolchain**: `rust-toolchain.toml` pins `channel = "1.100.1"`, `profile = "minimal"`, `components = ["rustfmt", "clippy"]` (x86_64-pc-windows-msvc); `rust-version = "1.74"` is only a minimum declaration. CI and local runs use the same pinned toolchain.
- **Verification state** (2026-12-16, Windows, `cargo`/`rustc` 1.100.1): `cargo test --workspace --all-targets --offline` **873 passed / 0 failed / 0 ignored (33 suites)**; `cargo xtask check` **33 suites; 873 passed; 0 failed; PASS**; `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets --offline -- -D warnings` pass; the Stage 3 testing `dx-app` release build was 1,719,808 bytes (SHA256 `0D4BC63CC60E827E5FD67582CC81385D15B26EFC26A61649DE82AF4E688D21B3`, used for real-device/fake-phone matrices), and the final `3.0.0-beta.4` release build is **1,716,224 bytes**, SHA256 `8BDA79DC5BF461BF2F89C6D99FBD0B2FC52C145731E569AFF1961DB30ADA8AF7`. The Python full suite passes **259 tests** (207 previous + 13 Stage 1 interop + 21 Stage 2 interop + 22 Stage 3 session interop + 9 release script tests). Real device (24091RPADC, d1de99c4, old 2.4.9 APK vc65): 34 s session — first connection 60/60 fps at 17 ms; after deleting reverse mappings and force-stopping the app, keep-link rebuilt reverse, the app reconnected and returned to 60/60 fps at 15 ms, with `dropped=0`; all 9 fake-phone scenarios pass; byte-exact handshake matches old Python; see [Stage 3 acceptance report](../docs/STAGE3_PROTOCOL_AND_SESSION.en.md) section 3. Stage 2 prerelease build (3.0.0-beta.3): `dx-app` 1,099,776 bytes SHA256 `BB06BED9…92D2B`, APK 153,891 bytes `5D332F45…D5E7`, Setup 41,523,762 bytes `6C9C7F68…466E`; old 2.4.9 launches and installed hashes are unchanged; Stage 1 GitHub Actions `Rust CI` passed on `0d7c79b` (run 49573075000), beta.3 remote CI results are under `docs/evidence/stage2/`, and beta.4 remote CI (run `49840877062` on `e327452`, success) is `docs/evidence/stage3/github-actions-rust-ci-e327452.json`.
- **`Cargo.lock`**: not ignored by `.gitignore` (the workspace contains binary crates) and committed with this stage.
- **Documentation language**: following the bilingual rule in `../AGENTS.md`, docs in this directory are maintained as a pair: `README.md` (Chinese) and `README.en.md` (English).

## Directory responsibilities

Members and responsibilities follow section 7.2 of the audit report (`../docs/RUST_AUDIT.en.md:427-441` / `../docs/Rust迁移深度审计报告.md:425-439`); internal dependencies follow the DAG in section 7.3 (`../docs/RUST_AUDIT.en.md:443-471` / `../docs/Rust迁移深度审计报告.md:441-469`). In Stage 3 `dx-core`, `dx-protocol`, `dx-device`, `dx-session` and `dx-app` implement the relevant scope below; the other runtime crates remain placeholder constants, and the "Responsibilities" column is the target scope (planned stage in parentheses).

| Member | Responsibilities (target for later stages) | In-workspace dependencies |
| --- | --- | --- |
| `dx-core` | Config schema, version and migration, paths and data directory, logging, clock, error types, version/i18n, notification types; keeps all 44 config keys (**implemented in Stage 1**) | none |
| `dx-protocol` | DXS3 video header, DXH1/DXP1/DXU1/DXL1/DXK1 payload formats, 9-byte touch records `<BHHI>`, clock-drift helpers and test vectors (**implemented in Stage 3**; covers all 438 frozen vectors; no injection or networking) | `dx-core` |
| `dx-device` | ADB subprocess wrapper (timeout/cancel/kill), device discovery, orientation and physical size, reverse management, APK version/install/update confirmation, USB/HDC diagnostics; `AdbTransport` injectable (**implemented in Stage 2**; owns only its own reverse ports, APK parsing safety limits, `miniz_oxide`) | `dx-core` |
| `dx-display` | Win32 display control (CCD/DEVMODE/modes/topology/DPI), virtual display driver state/install/uninstall/start-stop/mode XML/reload/restart, repair, self-heal, `--fix-display` backend; MttVDD ownership detection, mode table ceiling 90, 2 s shutdown budget (stage 4) | `dx-core` |
| `dx-media` | `DroidCapture.exe` / `ffmpeg` subprocess management, arguments, Annex-B/length-prefixed reads, bounded queue <= 6 with backpressure, per-AU timestamps, IDR requests, crash restart/degrade, encoder probing/selection; future `CaptureBackend` trait; keeps the C++ sidecar and ffmpeg (stage 5) | `dx-core` |
| `dx-input` | Port 27184 listener, single active connection, 9-byte framing, MOVE folding, gesture/double-click state machine, `MouseInjector` trait + Win32 `SendInput`, DPI/physical-desktop mapping, watchdog/stuck-key release, typed NOTICE (stage 6) | `dx-protocol`, `dx-core` |
| `dx-session` | State machine Idle/Starting/Streaming/Stopping, StreamServer (accept/handshake/single writer/uplink/timeout/backpressure), pump, `_keep_link`, capture watchdog, display/device orchestration, clock/recovery, cancellation (**Stage 3 implements the session scope**: StreamServer, state machine, keep-link, watchdog, replay source; display/device/real capture arrive in later stages) | `dx-protocol`, `dx-device`, `dx-display`, `dx-media`, `dx-input`, `dx-core` |
| `dx-update` | GitHub Releases queries, prerelease ordering, asset selection, SHA-256/size/MZ/allowlist verification, download cancellation/progress, signing (TBD), `apply_update` launch and result receipt, `update_dir` policy, old-version compatibility; keeps the `DroidExtend-Setup-*.exe` asset name and `/releases/latest` response compatibility; keeps the Inno installer; `--dry-run` has no side effects | `dx-core` |
| `dx-shell` | Win32 window/message loop, WebView2 environment and controller, embedded HTML frontend loading, pywebview compatibility shim or Rust IPC, title bar/DPI/theme, tray, single instance, close/exit/shutdown hooks, typed bridge commands, boot log, WebView2 detection, `--minimized`/`--stream` composed by app; keeps HTML/CSS/JS unchanged (stage 7) | `dx-core`, `dx-session`, `dx-update` |
| `dx-app` | Entry point and argument parsing (`--fix-display`, `--minimized`, `--stream`), startup order, composition root, lightweight `--fix-display` binary (no WebView2/CLR), logging/exception fallback; single-instance check before heavy initialization. **Stage 1 provides a minimal CLI; Stage 2 adds `device`; Stage 3 adds `proto` and `session` (replay session, JSON summary, exit codes/logging)** | `dx-core`, `dx-device`, `dx-display`, `dx-session`, `dx-shell`, `dx-update` |
| `xtask` | Workspace automation: `version` and `check` (updated to stage 3 semantics); later `build`/`release`/`provision` etc. (stage 9 replaces `tools/release.py`, `android/build.py` and `provision2.py`; keeps the PowerShell/bat driver scripts, Inno and the Android toolchain) | `dx-core` (version/stage constants only), external commands |

Dependency direction: `dx-app -> dx-shell -> dx-session -> {dx-protocol, dx-media, dx-device, dx-display, dx-input} -> dx-core`, with no cycles; `dx-display` does not depend on `dx-session`, `dx-media` does not depend on `dx-display`, and `dx-input` does not depend on `dx-media`. `xtask` depends only on `dx-core` to reuse the version and stage constants and links none of the runtime UI/capture crates.

Risk reminders for later stages (see the audit report for details): `dx-shell` carries WebView2 COM and the frontend compatibility layer, `dx-update` keeps the Inno installer and asset naming compatibility, and the `dx-app` single-instance check must run before heavy initialization.

## Commands

Run all commands from the `rust/` directory (Windows PowerShell examples):

```powershell
cd rust
<# 1) Workspace version, current stage, stage summary and member list #>
cargo xtask version
cargo run -p xtask -- version     # same as above, no alias required

<# 2) Run all tests and print a summary (invokes cargo test --workspace --offline --no-fail-fast) #>
cargo xtask check
cargo run -p xtask -- check

<# 3) Run tests directly (without xtask) #>
cargo test --workspace --all-targets --offline

<# 4) Minimal dx-app program #>
cargo run -p dx-app -- --version
cargo run -p dx-app -- --help

<# 4b) Stage 2: device subcommands (call adb; do not touch settings/log/data dirs) #>
cargo run -p dx-app -- device help
cargo run -p dx-app -- device devices --json
cargo run -p dx-app -- device probe --serial d1de99c4
cargo run -p dx-app -- device diagnose

<# 4c) Stage 3: protocol and replay session (replay touches no real capture/display) #>
cargo run -p dx-app -- proto help
cargo run -p dx-app -- proto header --width 1920 --height 1080 --fps 60 --note "NVENC VBR Q20 · 40Mbps" --stamp 1000000
cargo run -p dx-app -- session run --replay tests/fixtures/stage3/replay-320x180-2s.h264 --fps 60 --duration 8 --json

<# 5) Show xtask help #>
cargo xtask help

<# Checks also run in CI (.github/workflows/rust.yml) #>
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
```

The `cargo xtask` alias is defined in `.cargo/config.toml` (`[alias] xtask = "run --package xtask --"`) and only applies inside `rust/` and its subdirectories.

### `dx-app` minimal program, `device`, `proto` and `session` subcommands

In Stage 1 `dx-app` is the minimal executable for settings load/migrate/save + logging + report output; Stage 2 adds the `device` subcommand (ADB/device/APK/reverse/prepare/read-only diagnostics); Stage 3 adds `proto` (protocol encode/decode/parse) and `session` (replay session). It still does not provide streaming UI or real capture/injection, and does not touch settings/log/data directories on the device and protocol paths. Typical invocations:

```powershell
<# Version and help (no data access) #>
dx-app.exe --version
dx-app.exe --help

<# Explicit data directory: load only (no auto-save unless --save) #>
dx-app.exe --json --data-dir D:/tmp/dx-demo --save

<# Migrate a 44-key legacy settings file to schema v1 and save (creates .bak) #>
dx-app.exe --json --data-dir D:/tmp/dx-demo --legacy-settings old-settings.json --save

<# Default startup: old pointer migration -> old TEMP cleanup -> ~/.droidextend migration -> load -> log -> auto-save if missing #>
dx-app.exe --json --no-migrate
```

- Exit codes: `0` success; `1` runtime error (e.g. data directory is a regular file, `--save` on a read-only higher schema); `2` usage error. Targets are untouched on error.
- `--config PATH` selects the settings file; `--legacy-settings PATH` selects the legacy file to migrate; `--log PATH`/`--no-log` control logging; `--migrate-legacy`/`--migrate-old-data`/`--no-migrate` control implicit migrations (`--no-migrate` with `--migrate-*` is a usage error).
- Default log path: `--log` > `--data-dir/DroidExtend.log` > `DroidExtend.log` next to `--config` > resolver log path. Log timestamps use **UTC** (unlike old Python local time; see acceptance report section 4.5).
- In sandboxed sessions such as DSH, an executable inside the workspace cannot write outside it (`os error 5`); for real scenarios copy the release `dx-app.exe` outside the workspace (e.g. `D:/probe_test/stage1_real/`) before running.

#### `dx-app device` (Stage 2)

```powershell
<# Read-only matrix #>
dx-app.exe device adb-version --json
dx-app.exe device devices --json
dx-app.exe device probe --serial d1de99c4 --json
dx-app.exe device info --serial d1de99c4 --json
dx-app.exe device screen --serial d1de99c4 --json
dx-app.exe device reverse --list --json
dx-app.exe device apk-version --apk dist/DroidExtend.apk --json
dx-app.exe device apk-plan --serial d1de99c4 --no-reinstall --json
dx-app.exe device diagnose --json

<# Ensure own reverse ports (27183/27184) -> check/install APK -> launch app #>
dx-app.exe device prepare --serial d1de99c4 --no-reinstall --answer-update yes

<# Remove only own ports, leaving other programs' reverse mappings untouched #>
dx-app.exe device reverse --remove-own --serial d1de99c4 --json
```

- Subcommands, shared options and exit codes are listed in `docs/evidence/stage2/dx-app-device-help.txt` (same as `dx-app device --help`); exit codes: `0` success, `1` runtime/device error, `2` usage error; with `--json`, stdout contains JSON only.
- `reverse` adds/removes only its own ports `27183`/`27184` (no longer clearing all reverse mappings as old Python did); `prepare` runs reverse -> APK check/install (update prompt decided by `--answer-update`) -> optional launch; `diagnose` is read-only and never kills processes, installs drivers or changes settings.
- Real-device verification (24091RPADC, d1de99c4), 9/9 old-Python comparison, upgrade/restore and the R-1..R-17 matrix are in the [Stage 2 acceptance report](../docs/STAGE2_ADB_ANDROID_DEVICE_MANAGEMENT.en.md).
- The device path does not write settings/log/data directories; for real runs, copy the release exe outside the workspace as well.

#### `dx-app proto` (Stage 3)

Pure protocol subcommands: `header`, `parse-header`, `frame-header`, `parse-frame-header`, `encode-frame`, `decode-stream`, `stats`, `hello`, `touch`, `parse-touch`, `decode-scroll`, `help`. Used for byte-exact comparison against old Python protocol code; no networking, no adb, no settings access. With `--json`, stdout contains JSON only.

```powershell
dx-app.exe proto help
dx-app.exe proto header --width 1920 --height 1080 --fps 60 --note "NVENC VBR Q20 · 40Mbps" --stamp 9816042311 --json
dx-app.exe proto parse-header --hex 4458533300000780000004380000003c0000000000000000 --json
dx-app.exe proto stats --line "DXU1 120 120 24000 14" --json
```

#### `dx-app session` (Stage 3)

Starts a real loopback `StreamServer` session and replays an Annex-B file from a replay source (Stage 3 does not connect real capture/display/VDD; Stage 5 adds capture and Stage 7 adds UI/orchestration). Common options: `--replay FILE`, `--fps`, `--width`, `--height`, `--port`, `--duration`, `--loop/--no-loop`, `--stall-after`, `--die-after`, `--encoder`, `--rate-control`, `--quality`, `--bitrate`, `--note`, `--match-phone`, `--keep-link/--no-keep-link`, `--ensure-reverse`, `--launch`, `--serial`, `--adb`, `--root`, `--force-stop-on-exit`, `--keep-app`, `--log/--no-log`, `--quiet`, `--json`. Exit codes: `0` normal end, `1` runtime error, `2` usage error.

```powershell
dx-app.exe session help
dx-app.exe session run --replay tests/fixtures/stage3/replay-320x180-2s.h264 --fps 60 --duration 8 --json --no-log
dx-app.exe session run --replay tests/fixtures/stage3/replay-320x180-2s.h264 --fps 60 --duration 28 --json --quiet --keep-link --ensure-reverse --launch --keep-app --serial d1de99c4 --adb tools/platform-tools/adb.exe
```

- The `summary` of `session run --json` contains `frames_sent`/`bytes_sent`/`clients_total`/`reconnects`/`dropped`/`link`/`events`/`stop_ms`; `--no-log` disables all log output while `summary.logs` still records; `--quiet` only silences stderr and `--log` still writes the file.
- Real-device verification (24091RPADC with old 2.4.9 APK vc65), all nine fake-phone scenarios and byte-exact comparison against old Python are in the [Stage 3 acceptance report](../docs/STAGE3_PROTOCOL_AND_SESSION.en.md) section 3.

### `xtask version`

Reads `[workspace.package].version` from `Cargo.toml` and compares it with `VERSION` compiled into `dx-core`; on mismatch it reports an error and exits with code 2 (running the command again triggers a rebuild). Expected output:

```text
DroidExtend workspace
  version : 3.0.0-beta.4
  stage   : 3 (protocol-and-session)
  summary : Stage 3: protocol and session; dx-protocol ports the frozen DXS3/DXS2 handshake, frame headers, uplink parsing, phone clock, latency and touch/input models against all test vectors, and dx-session implements the single-writer stream server with independent read/write timeouts, the explicit session state machine, keep-link reconnection, capture watchdog and a dx-app session/proto CLI for verification; the release pipeline is untouched.
  members : 11 (dx-core, dx-protocol, dx-media, dx-display, dx-device, dx-input, dx-session, dx-update, dx-shell, dx-app, xtask)
```

(Actual output measured on 2026-12-16 with `cargo` 1.100.1.)

### `xtask check`

- Runs `cargo test --workspace --offline --no-fail-fast`: no network access, and the remaining test targets still run after a failure.
- Echoes cargo's raw stdout/stderr first, then prints a per-suite summary table (columns `suite` / `result` / `passed` / `failed` / `ignored`) plus a `TOTAL` row, and finally `Result: PASS` or `Result: FAILED` with details.
- Suite names are parsed from the `Running unittests <path> (target/debug/deps/<target>-<hash>.exe)` and `Doc-tests <crate>` lines on stderr (Windows path separators are normalized to `/`); results are parsed from `test result: ok/FAILED. N passed; M failed; K ignored; ...` lines on stdout. A suite line without a matching result is marked `NO RESULT` and fails the run.
- Exit codes: `0` = everything passed and cargo exited 0; when cargo itself fails, cargo's exit code is reused (test failures are usually `101`); `2` = usage error, missing `Cargo.toml` or failure to launch cargo; `1` when cargo exited 0 but some suite is missing a result.
- The child `cargo test` process gets `TMP`/`TEMP` pointing at the workspace-local `target/xtask-tmp` (created automatically under the ignored `target/` directory), so rustdoc's temporary directory for doc-tests does not depend on the user's shared temp directory.
- Known limitation: rows pair suite lines with result lines by order; under `--no-fail-fast`, a test target that fails to compile and therefore emits no `Running` line will not appear in the table and can only be seen in the raw cargo output and non-zero exit code. This will be refined in later stages.

### Test and lint conventions

- Workspace-wide lints (`[workspace.lints]`): `unsafe_code = "deny"`, `unused_must_use = "deny"`, `missing_docs = "warn"`, `rust_2018_idioms = "warn"`, `unreachable_pub = "warn"`, plus `clippy::all = "warn"`; every member inherits them via `[lints] workspace = true`.
- All crates currently set `publish = false`.
- Test composition (873 total): `dx-core` unit 132 (settings 36, paths 35, log 10, version 11, i18n 14, notify 10, error 5, clock 6, lib 5), Stage 1 public API contract 48, `dx-device` unit 252, Stage 2 contract 74, `dx-protocol` unit 3 + Stage 3 contract 53 + frozen vectors 55 (video 9, uplink 8, touch 20, clock 18), `dx-session` unit 75 + server_loopback 17 + session_behavior 6 + Stage 3 contract 59, `dx-app` 59 lib + 9 stage3_cli, `xtask` 16, and 3 each in the five remaining shell crates (15). There are also 13 Rust/Python interop tests in `tests/test_rust_settings_interop.py`, 21 in `tests/test_rust_device_interop.py`, and 22 in `tests/test_rust_session_interop.py` (skipped when `dx-app.exe` is absent), plus 9 release-notes/warning tests in `tests/test_release_notes.py`. The Python suite totals 259 tests.
- `xtask` has 16 unit tests of its own; `members_match_root_manifest` and `manifest_version_matches_dx_core` verify that the member list and version in `rust/Cargo.toml` match the constants in `xtask`.
- In restricted sandbox sessions, local `cargo test` needs `TEMP`/`TMP` pointed inside the workspace (e.g. `rust/target/test-tmp`); see acceptance report section 3.8.

## Relation to the release pipeline and CI

- **Not wired into the existing release pipeline**: `tools/release.py` still reads `APP_VERSION` from `host/version.py` (currently `3.0.0-beta.4`), syncs it into `tools/installer/DroidExtend.iss`, then builds the APK/exe/installer, commits and tags, creates the GitHub release and uploads assets. The Stage 1-3 bodies did not modify `tools/release.py`, `host/`, `android/` or `.github/workflows/ci.yml`; after Stage 2 acceptance, user m53737 required: `tools/release.py` now forces three `⚠️极度不建议更新该beta版` lines at the top of every beta body, and `tools/auto_release.py` orchestrates bump/gates/build/release/verify in one command (`--next` picks the next beta, `--dry-run` plans only); `tools/release.py` remains the only code that commits and publishes; in Stage 3, per user m54231, `auto_release` publishes beta.4 after completion; Rust is still not wired into releases.
- **Rust CI matches the pinned toolchain**: `.github/workflows/rust.yml` runs on `push`/`pull_request` when `rust/**` or the workflow itself changes (`windows-latest`), using `dtolnay/rust-toolchain@master` + `toolchain: 1.100.1` + `rustfmt, clippy`, then `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --all-targets` (no `--offline`; a clean runner needs serde from the network), `dx-app --version/--help` smoke, and `cargo run -p xtask -- version/check`. The existing `../.github/workflows/ci.yml` is unchanged.
- **Staged plan** (audit report section 9.1): Stage 1 completes `dx-core` and minimal `dx-app`; stages 2-8 migrate in the order `dx-device` -> `dx-protocol`/`dx-session` -> `dx-display` -> `dx-media` -> `dx-input` -> `dx-shell` -> `dx-update`/`dx-app`; stage 9 has `xtask` replace `tools/release.py`, `android/build.py` and `provision2.py` (the old `release.py` is kept as a fallback); stage 10 removes the Python implementation.
- **Stage documents**: Stage 0 baseline/freeze documents and the Stage 1, 2 and 3 reports live under `../docs/`; this directory does not duplicate them and only references them.

## Stage 1-3 documents and evidence

- **Stage 3**: acceptance report [STAGE3_PROTOCOL_AND_SESSION.en.md](../docs/STAGE3_PROTOCOL_AND_SESSION.en.md) | [阶段3-协议与会话.md](../docs/阶段3-协议与会话.md) (Chinese) (complete; auto-published 2026-12-17, awaiting acceptance; CI run `49840877062` success); verifier report [docs/evidence/stage3/verifier-report.md](../docs/evidence/stage3/verifier-report.md); evidence directory `../docs/evidence/stage3/` (438-vector comparison, nine fake-phone scenarios, 34 s real-device reconnect, old-Python handshake comparison, verifier report, build/gates, prerelease smoke); stage tag `stage3-protocol-session` -> `7526988` (pushed); prerelease backup [v3.0.0-beta.4](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.4) (prerelease, behavior identical to 2.4.9, no Stage 4+ implementation).
- **Stage 2**: acceptance report [STAGE2_ADB_ANDROID_DEVICE_MANAGEMENT.en.md](../docs/STAGE2_ADB_ANDROID_DEVICE_MANAGEMENT.en.md) | [阶段2-ADB与Android设备管理.md](../docs/阶段2-ADB与Android设备管理.md) (Chinese) (accepted 2026-12-16); verifier report [docs/evidence/stage2/verifier-report.md](../docs/evidence/stage2/verifier-report.md); evidence directory `../docs/evidence/stage2/` (real-device read-only/prepare/reverse/negative matrices, old-Python comparison, verifier report, build info, gates, prerelease smoke/verification); stage tag `stage2-device` -> `324bef9` (pushed); prerelease backup [v3.0.0-beta.3](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.3) (prerelease, behavior identical to 2.4.9, no Stage 3+ implementation).
- Acceptance report: [STAGE1_WORKSPACE_SKELETON.en.md](../docs/STAGE1_WORKSPACE_SKELETON.en.md) | [阶段1-工作区与应用骨架.md](../docs/阶段1-工作区与应用骨架.md) (Chinese) (accepted).
- Verifier report: [verifier-report.md](../docs/evidence/stage1/verifier-report.md) (independent contract/interop tests and ADR checks).
- Evidence directory: `../docs/evidence/stage1/` (real config migration, old-Python interop, nine real scenarios, old 2.4.9 launch smoke, gate summary).
- Stage tag: `stage1-workspace-skeleton` -> `d96fb39` (pushed), base `3636bb4`; prerelease backup: [v3.0.0-beta.2](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.2) (prerelease, behavior identical to 2.4.9, no Stage 2 implementation). Stage 2: `stage2-device` -> `324bef9` (pushed); prerelease backup [v3.0.0-beta.3](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.3).

## License

Like the rest of the repository, this workspace is licensed under MIT (see `../LICENSE`).
