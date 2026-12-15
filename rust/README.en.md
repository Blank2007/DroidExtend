# DroidExtend Rust workspace (stage 1: workspace and application skeleton)

<p align="center"><a href="README.md">简体中文</a> · <b>English</b></p>

> **Stage 1: workspace and application skeleton.** `dx-core` now implements settings schema v1, old-data migration, paths, logging, clock, errors, version/i18n and notification types; `dx-app` is upgraded from a placeholder banner to a minimal executable (load/migrate/save/log/version report). The release flow is **not replaced** and Rust is **still not wired into** `tools/release.py`; Stage 1 was accepted on 2026-12-15 and published as the prerelease [v3.0.0-beta.2](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.2) for cloud backup (behavior identical to 2.4.9, no Stage 2 implementation); old 2.4.9 remains the stable release.

> Related: [Stage 1 acceptance report](../docs/STAGE1_WORKSPACE_SKELETON.en.md) (Chinese: [阶段1-工作区与应用骨架.md](../docs/阶段1-工作区与应用骨架.md)), [Stage 1 verifier report](../docs/evidence/stage1/verifier-report.md), [Stage 0 acceptance report](../docs/STAGE0_ACCEPTANCE.en.md), [Rust migration audit](../docs/RUST_AUDIT.en.md), [ADR](../docs/ADR.en.md), [Configuration freeze](../docs/STAGE0_CONFIG_FREEZE.en.md).

## Current status

- **Version**: the workspace version is `3.0.0-beta.2`; `host/version.py` is also `3.0.0-beta.2` (Stage 1 prerelease backup). Stage 1 implementation and acceptance used `3.0.0-beta.1`; after acceptance the version was bumped to `3.0.0-beta.2` per the user's request (identifiers only, behavior identical to 2.4.9); `2.4.9` remains the stable release.
- **Code state**: `dx-core` implements eight modules (`settings`, `paths`, `log`, `clock`, `error`, `version`, `i18n`, `notify`); `dx-app` provides a minimal CLI (`--version`/`--help`/`--json`/`--save`/`--data-dir`/`--config`/`--legacy-settings`/`--migrate-*`/`--no-migrate`/`--log`/`--no-log`); the other eight `dx-*` crates remain Stage 0 placeholder constants with three unit tests each.
- **Settings schema v1**: 47 known keys = the 44 frozen keys + `schema_version` (=1) + `theme` (default `auto`) + `auto_extra` (default `""`); unknown keys are preserved; a higher schema version is read-only and refuses to save; corrupt files are quarantined as `settings.json.corrupt-<unix_ms>` with `.bak` restore/reject; the old valid file is backed up before saving; canonical JSON (UTF-8 no BOM, LF, two-space indent, sorted keys, no trailing newline); in-process per-path lock + same-directory temp file fsync + atomic rename.
- **Old-data migration**: the `data_dir.txt` pointer is removed only when every copy/skip succeeds with no errors; failures keep the pointer; old TEMP cleanup touches only the four known items; `~/.droidextend/settings.json` migration keeps the old file and never overwrites an existing target.
- **Dependencies**: only `dx-core` uses `serde = 1` (derive) and `serde_json = 1`; all other members (including `dx-app` and `xtask`) have zero external dependencies; Tokio is not used (ADR-001). `Cargo.lock` is committed and pins dependency versions.
- **Toolchain**: `rust-toolchain.toml` pins `channel = "1.100.1"`, `profile = "minimal"`, `components = ["rustfmt", "clippy"]` (x86_64-pc-windows-msvc); `rust-version = "1.74"` is only a minimum declaration. CI and local runs use the same pinned toolchain.
- **Verification state** (2026-12-15, Windows, `cargo`/`rustc` 1.100.1): `cargo test --workspace --all-targets --offline` **237 passed / 0 failed / 0 ignored (23 suites)**; `cargo xtask check` **23 suites; 237 passed; 0 failed; PASS**; `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets --offline -- -D warnings` pass; the `dx-app` release build is 512512 bytes; the Stage 1 implementation build has SHA256 `E75250C881C2F1BE1CC1605A9E6D4480657A917E5DC905DB813E7E2597A05A0F`, and the prerelease (3.0.0-beta.2) build has SHA256 `2B4A958016BC20F5C158CEA3F668E538BB880E5F9F88101DCF18B5C0A3E012BE`. The Python full suite passes 207 tests (including 13 Rust/Python interop tests); old 2.4.9 launches and installed hashes are unchanged; GitHub Actions `Rust CI` passed on `0d7c79b` (run 49573075000). See the [Stage 1 acceptance report](../docs/STAGE1_WORKSPACE_SKELETON.en.md).
- **`Cargo.lock`**: not ignored by `.gitignore` (the workspace contains binary crates) and committed with this stage.
- **Documentation language**: following the bilingual rule in `../AGENTS.md`, docs in this directory are maintained as a pair: `README.md` (Chinese) and `README.en.md` (English).

## Directory responsibilities

Members and responsibilities follow section 7.2 of the audit report (`../docs/RUST_AUDIT.en.md:427-441` / `../docs/Rust迁移深度审计报告.md:425-439`); internal dependencies follow the DAG in section 7.3 (`../docs/RUST_AUDIT.en.md:443-471` / `../docs/Rust迁移深度审计报告.md:441-469`). In Stage 1 `dx-core` and `dx-app` implement the relevant scope below; the other runtime crates remain placeholder constants, and the "Responsibilities" column is the target scope (planned stage in parentheses).

| Member | Responsibilities (target for later stages) | In-workspace dependencies |
| --- | --- | --- |
| `dx-core` | Config schema, version and migration, paths and data directory, logging, clock, error types, version/i18n, notification types; keeps all 44 config keys (**implemented in Stage 1**) | none |
| `dx-protocol` | DXS3 video header, DXH1/DXP1/DXU1/DXL1/DXK1 payload formats, 9-byte touch records `<BHHI>`, clock-drift helpers and test vectors (stage 3) | `dx-core` |
| `dx-device` | ADB subprocess wrapper (timeout/cancel/kill), device discovery, orientation and physical size, reverse management, APK version/install/update confirmation, USB/HDC diagnostics; `AdbTransport` injectable (stage 2) | `dx-core` |
| `dx-display` | Win32 display control (CCD/DEVMODE/modes/topology/DPI), virtual display driver state/install/uninstall/start-stop/mode XML/reload/restart, repair, self-heal, `--fix-display` backend; MttVDD ownership detection, mode table ceiling 90, 2 s shutdown budget (stage 4) | `dx-core` |
| `dx-media` | `DroidCapture.exe` / `ffmpeg` subprocess management, arguments, Annex-B/length-prefixed reads, bounded queue <= 6 with backpressure, per-AU timestamps, IDR requests, crash restart/degrade, encoder probing/selection; future `CaptureBackend` trait; keeps the C++ sidecar and ffmpeg (stage 5) | `dx-core` |
| `dx-input` | Port 27184 listener, single active connection, 9-byte framing, MOVE folding, gesture/double-click state machine, `MouseInjector` trait + Win32 `SendInput`, DPI/physical-desktop mapping, watchdog/stuck-key release, typed NOTICE (stage 6) | `dx-protocol`, `dx-core` |
| `dx-session` | State machine Idle/Starting/Streaming/Stopping, StreamServer (accept/handshake/single writer/uplink/timeout/backpressure), pump, `_keep_link`, capture watchdog, display/device orchestration, clock/recovery, cancellation (stage 3) | `dx-protocol`, `dx-device`, `dx-display`, `dx-media`, `dx-input`, `dx-core` |
| `dx-update` | GitHub Releases queries, prerelease ordering, asset selection, SHA-256/size/MZ/allowlist verification, download cancellation/progress, signing (TBD), `apply_update` launch and result receipt, `update_dir` policy, old-version compatibility; keeps the `DroidExtend-Setup-*.exe` asset name and `/releases/latest` response compatibility; keeps the Inno installer; `--dry-run` has no side effects | `dx-core` |
| `dx-shell` | Win32 window/message loop, WebView2 environment and controller, embedded HTML frontend loading, pywebview compatibility shim or Rust IPC, title bar/DPI/theme, tray, single instance, close/exit/shutdown hooks, typed bridge commands, boot log, WebView2 detection, `--minimized`/`--stream` composed by app; keeps HTML/CSS/JS unchanged (stage 7) | `dx-core`, `dx-session`, `dx-update` |
| `dx-app` | Entry point and argument parsing (`--fix-display`, `--minimized`, `--stream`), startup order, composition root, lightweight `--fix-display` binary (no WebView2/CLR), logging/exception fallback; single-instance check before heavy initialization. **Stage 1 provides a minimal CLI (load/migrate/save/log/JSON report)** | `dx-core`, `dx-device`, `dx-display`, `dx-session`, `dx-shell`, `dx-update` |
| `xtask` | Workspace automation: `version` and `check` (updated to stage 1 semantics); later `build`/`release`/`provision` etc. (stage 9 replaces `tools/release.py`, `android/build.py` and `provision2.py`; keeps the PowerShell/bat driver scripts, Inno and the Android toolchain) | `dx-core` (version/stage constants only), external commands |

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

<# 5) Show xtask help #>
cargo xtask help

<# Checks also run in CI (.github/workflows/rust.yml) #>
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
```

The `cargo xtask` alias is defined in `.cargo/config.toml` (`[alias] xtask = "run --package xtask --"`) and only applies inside `rust/` and its subdirectories.

### `dx-app` minimal program

`dx-app` is the Stage 1 minimal executable demonstrating settings load/migrate/save + logging + report output; it does not stream or provide UI. Typical invocations:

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

### `xtask version`

Reads `[workspace.package].version` from `Cargo.toml` and compares it with `VERSION` compiled into `dx-core`; on mismatch it reports an error and exits with code 2 (running the command again triggers a rebuild). Expected output:

```text
DroidExtend workspace
  version : 3.0.0-beta.2
  stage   : 1 (workspace-and-skeleton)
  summary : Stage 1: workspace and application skeleton; dx-core implements schema v1 settings, legacy migration, paths, logging, clock, errors, version/i18n basics and notification types, with a minimal dx-app binary; the release pipeline is untouched.
  members : 11 (dx-core, dx-protocol, dx-media, dx-display, dx-device, dx-input, dx-session, dx-update, dx-shell, dx-app, xtask)
```

(Actual output measured on 2026-12-15 with `cargo` 1.100.1.)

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
- Test composition (237 total): `dx-core` unit 131 (settings 36, paths 35, log 10, version 11, i18n 14, notify 10, error 5, clock 6, lib 4), public API contract 48, `dx-app` 18, `xtask` 16, and 3 each in the eight shell crates (24). There are also 13 Rust/Python interop tests in `tests/test_rust_settings_interop.py` (skipped when `dx-app.exe` is absent).
- `xtask` has 16 unit tests of its own; `members_match_root_manifest` and `manifest_version_matches_dx_core` verify that the member list and version in `rust/Cargo.toml` match the constants in `xtask`.
- In restricted sandbox sessions, local `cargo test` needs `TEMP`/`TMP` pointed inside the workspace (e.g. `rust/target/test-tmp`); see acceptance report section 3.8.

## Relation to the release pipeline and CI

- **Not wired into the existing release pipeline**: `tools/release.py` still reads `APP_VERSION` from `host/version.py` (currently `3.0.0-beta.2`), syncs it into `tools/installer/DroidExtend.iss`, then builds the APK/exe/installer, commits and tags, creates the GitHub release and uploads assets. The Stage 1 body did not modify `tools/release.py`, `host/`, `android/` or `.github/workflows/ci.yml`; the post-acceptance prerelease backup only bumps version identifiers (`host/version.py`, `DroidExtend.iss`, `AndroidManifest.xml`, Rust version numbers) and reuses `tools/release.py`'s `--branch`/`--asset` to upload the prerelease and reports/evidence; Rust is still not wired into releases.
- **Rust CI matches the pinned toolchain**: `.github/workflows/rust.yml` runs on `push`/`pull_request` when `rust/**` or the workflow itself changes (`windows-latest`), using `dtolnay/rust-toolchain@master` + `toolchain: 1.100.1` + `rustfmt, clippy`, then `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --all-targets` (no `--offline`; a clean runner needs serde from the network), `dx-app --version/--help` smoke, and `cargo run -p xtask -- version/check`. The existing `../.github/workflows/ci.yml` is unchanged.
- **Staged plan** (audit report section 9.1): Stage 1 completes `dx-core` and minimal `dx-app`; stages 2-8 migrate in the order `dx-device` -> `dx-protocol`/`dx-session` -> `dx-display` -> `dx-media` -> `dx-input` -> `dx-shell` -> `dx-update`/`dx-app`; stage 9 has `xtask` replace `tools/release.py`, `android/build.py` and `provision2.py` (the old `release.py` is kept as a fallback); stage 10 removes the Python implementation.
- **Stage documents**: Stage 0 baseline/freeze documents and the Stage 1 report live under `../docs/`; this directory does not duplicate them and only references them.

## Stage 1 documents and evidence

- Acceptance report: [STAGE1_WORKSPACE_SKELETON.en.md](../docs/STAGE1_WORKSPACE_SKELETON.en.md) | [阶段1-工作区与应用骨架.md](../docs/阶段1-工作区与应用骨架.md) (Chinese) (accepted).
- Verifier report: [verifier-report.md](../docs/evidence/stage1/verifier-report.md) (independent contract/interop tests and ADR checks).
- Evidence directory: `../docs/evidence/stage1/` (real config migration, old-Python interop, nine real scenarios, old 2.4.9 launch smoke, gate summary).
- Stage tag: `stage1-workspace-skeleton` -> `d96fb39` (pushed), base `3636bb4`; prerelease backup: [v3.0.0-beta.2](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.2) (prerelease, behavior identical to 2.4.9, no Stage 2 implementation).

## License

Like the rest of the repository, this workspace is licensed under MIT (see `../LICENSE`).
