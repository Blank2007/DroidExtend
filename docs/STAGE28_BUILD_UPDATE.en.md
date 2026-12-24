# Stage 8: Independent Builds, Versions and Updates

> Basis: *DroidExtend Dual-Process Split and Interface Design Stage Tasks (Revision v2)* §10 (Stage 8); architecture baseline [STAGE21_ARCHITECTURE.md](STAGE21_ARCHITECTURE.md) (decisions D2, D6); protocol baseline [ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md); preceding stages [STAGE23_IPC.md](STAGE23_IPC.md), [STAGE24_ENGINE.md](STAGE24_ENGINE.md), [STAGE25_UI_BRIDGE.md](STAGE25_UI_BRIDGE.md), [STAGE27_LIFECYCLE.md](STAGE27_LIFECYCLE.md). Chinese version: [STAGE28_BUILD_UPDATE.md](STAGE28_BUILD_UPDATE.md).

## 0. Summary

- **Independent builds**: `cargo xtask build` accepts `apk`, `ui`, `engine`, `installer` and `all` (`exe` stays as an alias for `ui`). `ui` builds only `dx-app` (no device/display/session crates on the Engine side), `engine` builds only `dx-engine`; the artifacts are `dist/dx-app-<version>.exe` (installed as `DroidExtend.exe`) and `dist/dx-engine-<version>.exe` (installed as `DroidExtend.Engine.exe`). `all` runs APK → UI → Engine → installer.
- **Build commit visible**: new `rust/dx-core/build.rs` injects `dx_core::BUILD_COMMIT` in the order `DX_BUILD_COMMIT` → `git rev-parse --short=12 HEAD` → `unknown`; `xtask build` passes the current commit explicitly when it invokes cargo (so it works even when `git` is not on PATH, as long as `GIT_EXE` is usable). Both executables' `--version` now print **application version + protocol version + build commit**:
  `DroidExtend 3.3.2 (protocol 1.0, commit 6acad74f665a, stage 7: gui-app-integration)` (`dx-engine --engine --version` prints `DroidExtend Engine 3.3.2 (…)` in the same shape); `--json` yields `version / protocol / commit / stage / stage_name / stage_summary`. The UI answers `--version` / `-V` locally, without needing the Engine executable; every other argument is still forwarded to the Engine verbatim.
- **Version checks extended**: `cargo xtask verify-version` grows from 27 to **38** literals and adds `check_protocol_versions`: anchored on `PROTOCOL_MAJOR / PROTOCOL_MINOR / SUPPORTED_MIN_MINOR / SUPPORTED_MAX_MINOR` in `dx-engine-protocol/src/version.rs`, it checks the assertions in `dx-engine-protocol/src/lib.rs`, the wire assertion in `envelope.rs`, and the backticked constants in `docs/ENGINE_PROTOCOL.md` / `.en.md`; any drift or missing constant fails `verify-version`.
- **Installer and uninstaller**: `tools/installer/DroidExtend.iss` installs both executables; both `PrepareToInstall` and `[UninstallRun]` run `taskkill /F /IM DroidExtend.Engine.exe /T` so a running Engine never holds files.
- **Update script and rollback**: the `apply_update.ps1` rendered by `dx-update` backs up both `DroidExtend.exe` and `DroidExtend.Engine.exe` into `<log dir>/rollback` first. Only exit code 0 cleans the backup and restarts the new build; any non-zero code restores both executables (`restored ... / rollback complete`), **does not start the new build**, and keeps the failed installer for diagnosis.
- **Verification**: `cargo xtask verify-version` → PASS (3.3.2, versionCode 86, 38 literals); `cargo xtask check` → **PASS (53 suites; 1673 passed; 0 failed; 6 ignored)**; `cargo xtask build ui`, `build engine` and `build all` all exit 0 (`dist/DroidExtend-Setup-3.3.2.exe` is 28,888,067 B and contains both exes); `cargo xtask release --dry-run` works (zero side effects; asset list has `dist/DroidExtend-Setup-<version>.exe` and `dist/DroidExtend.apk`).
- **Not released**: the app version stays 3.3.2; no new release was cut in this stage, and no real install/upgrade/rollback drill was run (it needs administrator rights and desktop UAC; both success and failure paths are covered by script-level e2e tests, see §7).

## 1. Scope and Boundaries (task v2 §10)

Task points:

- Builds: independent UI build, independent Engine build, full build (command naming as xtask already uses, e.g. `build ui / build engine / build all`); artifact names `DroidExtend.exe`, `DroidExtend.Engine.exe`; APK flow unchanged.
- Versions: `set-version` covers both executables' version literals and protocol version constants; `verify-version` extended; both executables' `--version` output includes application version + protocol version + build commit.
- Handshake and compatibility check at startup; incompatible peers get a clear error and update guidance.
- Updates and installation (D6): stop the Engine safely before updating; the installer closes both processes; updating the UI handles file locks and restarts; rollback on failure; `dx-update` belongs to the Engine.
- Autostart tasks and existing arguments stay unchanged (or are adjusted per D2 and recorded); existing deployment/repair mechanisms for ADB, FFmpeg, VDD stay; ordinary users never have to start the Engine manually; no unnecessary runtime dependency is added.
- Deliverables: independent build commands, full build command, version compatibility policy, update and rollback flow, installer verification results.
- Acceptance: independent builds succeed; the complete installer installs and starts both processes; upgrade/rollback drill passes; `cargo xtask release --dry-run` works.

This stage changes **no** wire protocol numbers or frame format, no `hello` handshake semantics, no frontend command contract (Bridge parameters/return shapes unchanged), no application version or `versionCode`, and no APK build step. `dx-update` still runs inside the Engine process (D6); the UI only forwards update commands and shows state.

## 2. Build Commands

### 2.1 Targets and artifacts (`rust/xtask/src/build.rs`)

| Target | Action | Artifact |
| --- | --- | --- |
| `apk` | native Android flow (JVM tests, aapt2, javac, D8, zipalign, apksigner) | `dist/DroidExtend.apk` |
| `ui` (alias `exe`) | `cargo build -p dx-app --release --offline` | `dist/dx-app-<version>.exe` (installed as `DroidExtend.exe`) |
| `engine` | `cargo build -p dx-engine --release --offline` | `dist/dx-engine-<version>.exe` (installed as `DroidExtend.Engine.exe`) |
| `installer` | Inno Setup 6 compiles `tools/installer/DroidExtend.iss` | `dist/DroidExtend-Setup-<version>.exe` |
| `all` | `apk → ui → engine → installer` | all of the above |

- Input lists: `UI_INPUTS` (8 entries: xtask/build.rs, Cargo.toml, Cargo.lock, dx-app, dx-shell, dx-core, dx-engine-protocol, icon); `ENGINE_INPUTS` (14 entries: xtask/build.rs, Cargo.toml, Cargo.lock, dx-engine, dx-engine-protocol, dx-ipc, dx-core, dx-protocol, dx-device, dx-display, dx-media, dx-input, dx-session, dx-update). `installer` inputs now include `dist/dx-engine-<version>.exe`. `--dry-run` (text or `--json`) lists program availability, arguments and input existence without writing any file.
- Usage (from `rust/`): `cargo xtask build ui`, `cargo xtask build engine`, `cargo xtask build all`; `cargo xtask build exe` remains an alias; error messages now list `apk, ui, engine, installer or all`.
- Measured (2026-12-24, this host, `GIT_EXE` pointing to git outside the repo): `build ui` 10.2 s → `dist/dx-app-3.3.2.exe` (3,077,632 B); `build engine` 10.5 s → `dist/dx-engine-3.3.2.exe` (6,121,472 B); `build all` 29.5 s → `dist/DroidExtend-Setup-3.3.2.exe` (28,888,067 B, sha256 `2dd680911b621a6c88c31918daf2a2dcd179bdd5fe990625add830baabb89112`; input list contains both exes); APK 162,083 B.

### 2.2 Installer contents (`tools/installer/DroidExtend.iss`)

- `[Files]` installs `dist/dx-engine-{#AppVer}.exe` as `{app}\DroidExtend.Engine.exe` next to `dx-app` → `DroidExtend.exe`; other files (APK, tools, assets) are unchanged.
- `PrepareToInstall` and `[UninstallRun]` both run `taskkill /F /IM DroidExtend.Engine.exe /T`, so upgrades, repairs and uninstalls are not blocked by a running Engine. APK, ADB, FFmpeg and VDD deployment/repair logic is untouched.

## 3. Versions and Build Commit

### 3.1 Application and protocol version

- The application version remains sourced only from `[workspace.package] version` in `rust/Cargo.toml`; `cargo xtask set-version <version>` syncs both executables' literals and the Android `versionCode`/`versionName`; the APK flow is unchanged.
- The protocol version lives in `rust/dx-engine-protocol/src/version.rs` (`PROTOCOL_MAJOR`, `PROTOCOL_MINOR`, `SUPPORTED_MIN_MINOR`, `SUPPORTED_MAX_MINOR`; currently 1.0 with support window 1.0–1.0) and is decoupled from the application version (D9).
- `dx-engine/src/lib.rs`'s `PROTOCOL_VERSION` now references the `dx_engine_protocol` constants rather than duplicating literals; `version_suffix()` builds `protocol X.Y, commit <commit>, stage N: <name>`.

### 3.2 Build commit (`rust/dx-core/build.rs`)

- Resolution order: `DX_BUILD_COMMIT` (set by `cargo xtask build` to the first 12 hex digits of HEAD) → `git rev-parse --short=12 HEAD` run in the crate directory → `unknown` (e.g. a source archive build or no git). The script fails silently and never breaks a build.
- `watch_git_head` registers `.git/HEAD` (and the ref it points at) with `rerun-if-changed`, so switching commits/branches updates the stamp without `cargo clean`.
- Exposed as `dx_core::BUILD_COMMIT`; the unit test `build_commit_is_hex_or_unknown` constrains its format.

### 3.3 `--version` output

| Executable | Arguments | Output |
| --- | --- | --- |
| `DroidExtend.exe` (`dx-app`) | `--version` / `-V` | `DroidExtend <app version> (protocol <major>.<minor>, commit <commit>, stage 7: gui-app-integration)` |
| `DroidExtend.exe` | `--version --json` | JSON with `ok / version / protocol / commit / stage / stage_name / stage_summary` |
| `DroidExtend.exe` | any other arguments (`--help`, subcommands, `--fix-display`) | as in Stage 5: `notify` and `--fix-display` handled locally, everything else forwarded verbatim to the Engine |
| `DroidExtend.Engine.exe` (`dx-engine`) | `--version` (CLI path, same wording as `dx-app`) | `DroidExtend <app version> (protocol <major>.<minor>, commit <commit>, stage 7: gui-app-integration)` |
| `DroidExtend.Engine.exe` | `--engine --version` (Engine entry) | `DroidExtend Engine <app version> (protocol <major>.<minor>, commit <commit>, stage 7: gui-app-integration)` |
| `DroidExtend.Engine.exe` | `--version --json` | JSON of the same shape |

`--version` is answered by `dx-app` locally, so it works even when the Engine executable is missing from the same directory (test `version_works_without_the_engine_and_names_protocol_and_commit`). Only a bare `--version` / `-V` (optionally with `--json`) is local; extra unknown tokens (`device --version`, `--version extra`) still forward to the Engine.

## 4. Startup Handshake and Compatibility

- The Stage 2/4 `hello → hello_ack` negotiation is kept: the Engine checks `protocol_major` and `min_minor <= PROTOCOL_MINOR <= max_minor`; an incompatible peer gets `version_incompatible` and a closed connection; the UI enters `EngineState::Incompatible`, shows update guidance and retries every 3 s (see [STAGE27_LIFECYCLE.md](STAGE27_LIFECYCLE.md) §2.2, or the English edition).
- The new protocol consistency check in `verify-version` keeps the `dx-engine-protocol` constants, assertions, support window and protocol docs from drifting when versions change:
  - `rust/dx-engine-protocol/src/version.rs`: `PROTOCOL_MAJOR`, `PROTOCOL_MINOR`, `SUPPORTED_MIN_MINOR`, `SUPPORTED_MAX_MINOR`;
  - `rust/dx-engine-protocol/src/lib.rs`: `assert_eq!(PROTOCOL_VERSION, ProtocolVersion::new(<major>, <minor>));`;
  - `rust/dx-engine-protocol/src/envelope.rs`: `assert_eq!(raw["protocol_version"], "<major>.<minor>");`;
  - the four backticked constants in `docs/ENGINE_PROTOCOL.md` and `.en.md` (`PROTOCOL_VERSION`/`PROTOCOL_MAJOR`/`PROTOCOL_MINOR`, `SupportWindow{major: M, min_minor: a, max_minor: b}`).
- Application and protocol versions need not match: an app release without a protocol change leaves `SUPPORT_WINDOW` as is.

## 5. Update and Rollback Flow (`rust/dx-update`)

### 5.1 The rendered `apply_update.ps1`

1. Logs `started; waiting for the running app to exit` and waits for the old UI PID.
2. Logs `app is gone; running the installer` and runs the installer with `-Wait` (`/SILENT /NORESTART /DIR=<install dir>`), then `installer exit code <N>`.
3. Before installing, backs up: `current executables backed up` (`DroidExtend.exe` and `DroidExtend.Engine.exe` into `<log dir>/rollback/`; missing ones are skipped).
4. Exit code 0: `starting the new build` (starts the new version) → deletes backup and installer → `installer removed` → `done`.
5. Non-zero exit code: `installer did not succeed; rolling back` → restores both executables (`restored DroidExtend.exe` / `restored DroidExtend.Engine.exe`, or `no backup ...`) → `rollback complete` → cleans the backup directory → `done`; **never starts the new build** and keeps the failed installer for diagnosis.
6. Template placeholders and tests stay in sync: `render_ps_script_checks_exit_code_before_restart` asserts the restart command only appears in the success branch.

### 5.2 Ownership of the update chain (D6)

- Download, verification and applying updates all run inside the Engine process (`UpdateService` in `dx-engine`); the UI only forwards `update_check / update_download / update_apply / update_cancel / update_state` over IPC and displays state.
- Safely stopping the Engine before updating: the UI sends `ui_shutdown` / `engine_shutdown` after `update apply` so the Engine drains and exits; the update script waits for the old UI PID and runs the installer; `PrepareToInstall` kills any leftover Engine.
- Autostart tasks and ADB/FFmpeg/VDD deployment/repair logic stay as they were; ordinary users never start the Engine manually (the UI spawns it according to D2).

## 6. Failure Paths

| Failure | Behaviour |
| --- | --- |
| Installer returns non-zero | Restore both old executables, do not restart, keep installer and log |
| Installer missing (bad path) | Non-zero `installer exit code` / missing executable → rollback branch |
| Engine executable missing | The installer ships both executables; when missing, the Engine CLI reports a `DX_ENGINE_EXE` error (Stage 5 behaviour) |
| Old UI vs new Engine protocol mismatch | `hello` returns `version_incompatible`; the UI shows incompatibility and update guidance |
| Old Engine still running after update | `PrepareToInstall` kills `DroidExtend.Engine.exe`; `[UninstallRun]` does the same on uninstall |

## 7. Tests and Verification

### 7.1 New/adjusted tests

- `xtask`: `protocol_version_drift_is_reported`, `missing_protocol_constants_are_reported`; `version_fixture` gains the `dx-engine-protocol` files and the literal count rises from 27 to 38; `release.rs`'s `make_fixture` copies the 5 support files; build target/input tests cover `ui`/`engine`/the `exe` alias.
- `dx-update`: new e2e `failed_installer_rolls_back_and_does_not_restart` (`fail-installer.flag` makes `mock_update` write a broken `DroidExtend.exe`, delete `DroidExtend.Engine.exe` and exit 3; asserts both files are restored, no new build started, backup cleaned, installer kept). `run_installer_waits_for_pid_runs_installer_with_args_restarts_and_cleans_up` keeps covering the success path (backup, restart marker, self-deleting script).
- `dx-app`: `version_is_handled_locally`, `version_output_names_version_protocol_and_commit`, `version_works_without_the_engine_and_names_protocol_and_commit`; `missing_engine_reports_a_clean_error` now uses the forwarded `device list`.
- `dx-engine`: `tests/stage3_cli.rs` and `tests/stage4_cli.rs` assert the new version fields; `dx-engine/src/cli/mod.rs` version line also carries protocol and commit.
- Environment adaptation: the two installer e2e tests in `dx-update` use `%LOCALAPPDATA%\Temp` as their temp root when the default `TMP`/`TEMP` lies inside the repository (as `xtask check` sets it to `target/xtask-tmp`). On some Windows hosts, launching executables from a monitored source tree via PowerShell `Start-Process` can stall for tens of seconds, which made the 40 s/15 s deadlines flaky (already noted in the Stage 7 log); with a root outside the tree they finish in about 4 s.

### 7.2 Gate results (2026-12-24)

- `cargo fmt --all` (run).
- `cargo clippy --offline --workspace --all-targets`: no warnings.
- `cargo xtask verify-version`: PASS (3.3.2, versionCode 86, 38 literals).
- `cargo xtask check`: **PASS (53 suites; 1673 passed; 0 failed; 6 ignored)**.
- `cargo xtask build ui` / `build engine` / `build all`: exit 0; `build all` produced `dist/DroidExtend-Setup-3.3.2.exe` (28,888,067 B, containing `dx-app-3.3.2.exe` and `dx-engine-3.3.2.exe`).
- `cargo xtask release --dry-run`: prints the plan (version 3.3.2, tag `v3.3.2`, assets `dist/DroidExtend-Setup-3.3.2.exe` and `dist/DroidExtend.apk`) without writing, committing or pushing.
- Both executables' `--version` were checked to contain the app version, protocol 1.0, the 12-digit commit and the stage name; `dx-app --version --json` prints JSON.

### 7.3 Manual items not run in this stage

- A real visual install/upgrade/rollback drill needs administrator rights and desktop UAC and was not run in this session; the success and failure script paths are covered by the `dx-update` e2e tests (real PowerShell, real `Start-Process`, real mock exe). The manual post-install steps that start both processes are noted in `开发日志.md` §92 and are to be done together with the Stage 9 resource/performance verification.

## 8. Changed files

- Build and versions: `rust/xtask/src/{build.rs,autorel.rs,main.rs,release.rs}`, `rust/dx-core/build.rs` (new), `rust/dx-core/src/lib.rs`, `rust/dx-app/Cargo.toml`, `rust/dx-app/src/cli/mod.rs`, `rust/dx-engine/src/{lib.rs,main.rs,cli/mod.rs}`.
- Update and installer: `rust/dx-update/src/install.rs`, `rust/dx-update/tests/fixtures/mock_update.rs`, `tools/installer/DroidExtend.iss`.
- Tests/formatting: `rust/dx-app/tests/launcher.rs`, `rust/dx-engine/tests/{pipe.rs,stage3_cli.rs,stage4_cli.rs}`, `rust/dx-core/src/{job.rs,session.rs}` (`cargo fmt` only).
- Docs: this file and its Chinese edition, the progress sentence in `README.md` / `README.en.md`, `开发日志.md` §92, `CHANGELOG.en.md` §92.

## 9. Remaining Work

- Stages 9 (resource usage and performance verification) and 10 have not started.
- The real desktop install/upgrade/rollback drill and the manual "close both processes and restart" check are deferred to the Stage 9 resource verification and will be recorded there.
- The app version stays 3.3.2; this stage's changes are only committed to `main`, not released.
