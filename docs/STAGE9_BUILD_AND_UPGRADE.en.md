# Stage 9 Acceptance Report — Packaging, Installation, Upgrade and Uninstallation

> Repository: `D:\probe_test\droid-extend-s9` (worktree branch `stage9-packaging`, based on `d6e7d25`, Stage 6 close-out; **changes uncommitted**).
> Report author: `stage9-doc-en` (documentation only; no code, evidence, installer, registry, UAC, network or git state was modified while writing this report).
> Date: 2026-12-19 (Asia/Shanghai).
> Chinese version: `docs/阶段9-构建与升级链.md` (same directory); both language versions carry the same structure, facts and numbers.
> Primary source: `docs/evidence/stage9/report.md` (implementation report), `docs/evidence/stage9/*.txt` (raw command output captured by the implementation), `tools/tmp/stage9-recon/plan.md` (reconnaissance and staged plan), and the Stage 9 changes themselves in `rust/xtask/src/main.rs`, `tools/installer/DroidExtend.iss`, `android/build.py`, `.github/workflows/rust.yml`, `tools/toolchain.lock.json`, `tests/test_stage9_packaging.py`.
> Verifier status: independently verified twice by `stage6-verifier`. First pass: verdict **FAIL**, single MAJOR-1 (`build-info` resolved paths from `env::current_dir()`, so `version_code` was `null` when run from `rust/`) plus MINOR-1 documentation wording. MAJOR-1 was fixed (`build-info` now uses `repo_root()`; CLI cwd-level test `build_info_from_rust_workspace_cwd_uses_repo_root`; `docs/evidence/stage9/build-info.json` captured from `rust/`); MINOR-1 was corrected in this report and the Chinese report. Second pass on the fixed frozen object: verdict **PASS** within the local verifiable boundary, no open BLOCKER/MAJOR (`docs/evidence/stage9/verifier-report.md`, 24,123 B, SHA-256 `88c9be011bc57d9632e73d645d1c0db35596d44723e568f31f272721780e7bee`); open MINOR-2 (toolchain lock hashes not auto-enforced), MINOR-3 (citation figures) and OBS-7/8 are recorded in `docs/evidence/stage9/lead-addendum.md`.

## 1 Scope and verdict

### 1.1 Verdict summary

- **Stage 9 milestone verdict: PARTIAL PASS (implementation and static/dry-run evidence), within an explicit no-UAC local boundary.** The Rust `xtask` automation surface (version consistency, SHA-256 hashing, build manifest, build/release dry-run planners, `check` wiring), the installer data-retention / autostart policy, the Android keystore guard, the CI workflow update, the pinned toolchain lockfile and the static test suite are all implemented and passing locally.
- **No real build of APK / exe / installer, no real UAC install / upgrade / uninstall and no `dx-update` end-to-end flow was executed in this milestone.** Those items are explicitly listed as UNVERIFIED in §4 and are carried into the next Stage 9 milestone; nothing in this report should be read as evidence that they passed.
- **No regressions to existing packaging scripts were introduced**: `tools/release.py`, `tools/auto_release.py` and `tools/android/build.py` stay in place and remain the implementation of the real builds; `xtask` wraps and verifies them and never writes anything on `--dry-run`.
- **Independent compilation proof exists for the installer script**: Inno Setup 6.7.3 compiled the modified `DroidExtend.iss` in 17.438 s into `DroidExtend-Setup-3.0.0-beta.7.exe` (41,530,777 B) into a scratch output directory, with only the pre-existing `PrivilegesRequired=admin` vs `localappdata` warning.
- **No new external dependencies were added**: `xtask` remains zero-new-crate, offline-buildable Rust (35 tests inside `xtask`, including SHA-256 reference vectors and zero-side-effect snapshot tests).
- **Version facts**: the worktree is pinned at `3.0.0-beta.7` (`versionCode 72`, 28 literals checked PASS). Pre-release betas — including `beta.10`, which appears as a version-ordering fixture at `rust/dx-core/src/version.rs:304` and `rust/dx-core/tests/stage1_contract.rs:2341` — are pre-releases only and never replace the default host release, which remains the old **2.4.9** release.

### 1.2 Scope: minimal acceptance tier vs. full tier

The reconnaissance plan (`tools/tmp/stage9-recon/plan.md` §5) split Stage 9 into a minimal acceptance tier and a full tier. This milestone delivers a large part of the minimal tier and the first slice of the full tier (installer retention policy, keystore guard, CI wiring). The table below records the exact boundary.

| Area | Tier | Status in this milestone |
| --- | --- | --- |
| Reconnaissance and staged plan (`tools/tmp/stage9-recon/plan.md`) | Minimal | **Done** (100,904 B plan, read-only recon, M1) |
| `xtask verify-version` / `hash` / `build-info` / `build --dry-run` / `release --dry-run` / `check` wiring | Minimal | **Done**, tested, evidence captured |
| Toolchain lockfile `tools/toolchain.lock.json` | Minimal | **Done** (hashes of available redistributable artifacts recorded; enforcement in CI/evidence is still static) |
| Installer data retention, autostart cleanup, `/DELETEUSERDATA` | Full tier slice | **Code + static tests + ISCC compile PASS**; runtime path UNVERIFIED |
| `android/build.py` keystore guard (no auto-generated signing key) | Minimal/Full | **Done**, static test only (`py_compile` + guard test with missing keystore) |
| CI workflow update (`.github/workflows/rust.yml`) | Minimal | **Done in repository**, not executed on a GitHub runner |
| Real APK / exe / installer build | Minimal | **Not executed** in this worktree (no JDK/SDK/keystore/dist assets); UNVERIFIED |
| Real UAC install / upgrade over 2.4.9 / uninstall with and without `/DELETEUSERDATA` | Full | **Not executed** (requires interactive admin session); UNVERIFIED |
| `dx-update` end-to-end (signature, receipt, cancel, rollback) | Full | **Not started** (crate remains a scaffold); UNVERIFIED |
| Old 2.4.9 → new version upgrade rehearsal package | Minimal | Not delivered in this milestone (carried forward) |
| Removing / migrating legacy Python scripts | Full | **Not done** (intentionally retained as oracle; planned for Stage 10) |

### 1.3 DoD mapping

Mapped against audit §9.1 Stage 9 and plan §5.3:

| DoD item | This milestone | Evidence |
| --- | --- | --- |
| Rust `xtask` replaces `release.py` / `android/build.py` / `provision2.py` | Thin wrapper + gates + dry-run surface; real implementation still Python | `xtask-*.txt`, `xtask` 35 tests |
| Single version source | `host/version.py` remains the anchor; `verify-version` gates 28 literals; drift fails `check` | `xtask-verify-version.txt` |
| Pinned toolchain / dependency hashes | `tools/toolchain.lock.json` + `xtask hash` | `xtask-hash.txt`, lockfile |
| `xtask --dry-run` zero side effects | Snapshot tests for build and release dry-run | `tests::build_dry_run_has_zero_side_effects`, `tests::release_dry_run_has_zero_side_effects` |
| CI full chain | `rust.yml` now triggers on version sources, adds required version/hash step + informational dry-run step | `tests/test_stage9_packaging.py`, workflow file |
| Installer migration / uninstall / autostart | Default uninstall keeps user data, removes autostart, `/DELETEUSERDATA` opt-in, token protected | ISS `[UninstallDelete]`/`[Code]`, 6 ISS static tests, ISCC compile |
| Keystore safety | No auto `keytool -genkeypair`; actionable error on missing keystore | `tests/test_stage9_packaging.py` keystore tests |
| Signing / update receipt / cancel / rollback | Not in this milestone (`dx-update` scaffold) | UNVERIFIED §4 |
| Real UAC / install / upgrade / uninstall | Not executed | UNVERIFIED §4 |
| Old 2.4.9 upgrade rehearsal | Not executed | UNVERIFIED §4; host stays 2.4.9 |

### 1.4 Deliverables

| Deliverable | Path | Notes |
| --- | --- | --- |
| Rust automation (`xtask`) | `rust/xtask/src/main.rs` (modified, 2,666 lines; 35 tests) | New subcommands `verify-version`, `hash`, `build-info`, `build`, `release --dry-run`; `check` runs `verify-version` first |
| Installer policy | `tools/installer/DroidExtend.iss` (modified) | Retention by default, autostart cleanup in `[Code]`, `/DELETEUSERDATA`, bilingual confirmation text |
| Android builder guard | `android/build.py` (modified) | Removed auto key generation; explicit error pointing to `android/droidextend.keystore`, `DX_KEYSTORE`, `DX_KS_PASS`, `DX_KS_ALIAS`, `--debug` |
| CI workflow | `.github/workflows/rust.yml` (modified) | Version-source path triggers, required `xtask version / verify-version / hash --json` step, informational dry-run step |
| Toolchain lockfile | `tools/toolchain.lock.json` (new, 2,078 B) | Rust, Android build-tools, R8, Inno Setup, Python and artifact SHA-256 values |
| Static tests | `tests/test_stage9_packaging.py` (new, 151 lines, 15 tests) | ISS policy, keystore guard, xtask wiring, CI workflow |
| Evidence | `docs/evidence/stage9/` (16 files) | Raw outputs: version, verify-version, hash, build-info.json, check-full, build dry-run, release dry-run, tests, clippy, fmt, Python tests, ISCC compile, report, verifier-report, lead-addendum |

### 1.5 Explicitly out of scope in this milestone

- Executing real builds (`xtask build apk/exe/installer`, `release.py`, `auto_release.py`) and publishing anything.
- Any UAC-elevated action, registry write, scheduled-task change, driver or display change, or real installation / upgrade / uninstallation.
- Implementing `dx-update` (downloading, Ed25519/minisign verification, receipt JSON, cancel, rollback) — explicitly deferred.
- Replacing or deleting the legacy Python build/release scripts — Stage 10.
- Running `tools/release.py` or `tools/auto_release.py` — excluded by the milestone instructions.

## 2 Architecture and implementation

### 2.1 Repository baseline

- Worktree `D:\probe_test\droid-extend-s9`, branch `stage9-packaging`, base commit `d6e7d25` (Stage 6 close-out).
- Worktree is **uncommitted**; all Stage 9 changes exist only as working-tree modifications and new files.
- The worktree contains only a subset of generated inputs: `dist/` assets, the Android SDK under `tools/sdk`, the gitignored signing keystore and built binaries are absent. This fact is visible in the dry-run output (`[MISSING]` entries) and is the reason real builds were not run here.
- Scratch artifacts generated while capturing evidence live under `tools/tmp/stage9-impl/**` and are **not** part of the merge.

### 2.2 `xtask` (Rust, zero new crates)

`rust/xtask/src/main.rs` (2,666 lines) defines the Stage 9 automation surface. The usage text now reads `DroidExtend xtask (stage 9)` and documents these commands:

| Command | Behaviour |
| --- | --- |
| `version` | Prints workspace version (`3.0.0-beta.7`), stage (`6 (input-touch)`), a stage summary and the 11 workspace members |
| `verify-version` | Checks 28 version literals across the repository against `host/version.py`; exits non-zero on drift |
| `hash <path>... [--json]` | SHA-256 digests for files or directories; self-contained FIPS 180-4 implementation, no external crypto crate |
| `build-info [--out FILE] <path>...` | Always-JSON build manifest: version, stage, stage_name, version_code, git commit, file digests; paths and `--out` resolve against `repo_root()` (not the shell cwd), so it works from `rust/` |
| `build <apk\|exe\|installer\|all> [--dry-run] [--json]` | Plans (and, without `--dry-run`, invokes through a thin wrapper) the existing builders: `python android/build.py`, `release.build_exe()`, Inno Setup `ISCC.exe`; checks required input existence |
| `release --dry-run --notes FILE [--version X] [--prerelease]` | Prints the release plan only; a real release is rejected with a pointer to `tools/release.py` / `tools/auto_release.py` (`--dry-run` is the only supported mode in Stage 9) |
| `check` | Runs `verify-version` first (fails fast on drift), then `cargo test --workspace --offline --no-fail-fast`, echoes raw output and prints a per-suite summary |
| `help` | Shows the Stage 9 usage |

**`verify-version` coverage (28 literals).** According to the implementation report, the check spans: `host/version.py`, the installer `DroidExtend.iss`, `android/AndroidManifest.xml` (`versionName` and `versionCode`), `rust/Cargo.toml`, 11 workspace packages in `rust/Cargo.lock`, `dx-core` `version.rs` assertion and pre-release tag, `stage1_contract.rs` and `stage2_contract.rs`, `dx-device` APK tests, and the two Python interop tests (`tests/test_rust_settings_interop.py`, `tests/test_rust_device_interop.py`).

**`xtask` tests (35).** The suite is embedded in `main.rs`; selected test names captured in evidence: `hash_command_exit_codes`, `hash_directory_digests_files_recursively`, `build_dry_run_has_zero_side_effects`, `version_fixture_passes_all_literals`, `build_info_out_writes_json`, `version_drift_is_reported_per_file`, `version_drift_in_lock_and_contract_tests_is_reported`, `release_dry_run_has_zero_side_effects`. The full run prints `35 passed; 0 failed; 0 ignored`.

**Design constraints honoured**: offline build (`--offline`), zero new crates, no network, no git/gh invocation from `xtask`, dry-run planners write no files, and `check` fails fast on version drift before compiling tests.

### 2.3 Toolchain lockfile (`tools/toolchain.lock.json`)

New file (2,078 B, schema 1, `stage: 9`) pinning:

- **Rust**: toolchain `1.100.1`, host `x86_64-pc-windows-msvc`, components `rustfmt` and `clippy`, lockfile `rust/Cargo.lock`, `editable: false`.
- **Android**: build-tools `34.0.0`, platform `android-34`, `min_sdk 21`, `target_sdk 34`, R8 `9.5.23` (`tools/sdk/build-tools/r8-9.5.23.jar`, SHA-256 `748ab0ef66e85b54cec5ad83d168999db9e3dad8c8f63170e836eff195cbd09b`), plus `tools/sdk/build-tools/34.0.0/aapt2.exe` (`4c7300d84054aa5e970323166cd078c88cf653110e15a30fbe9f8fe55a6857c0`) and `tools/sdk/platforms/android-34/android.jar` (`cacbe3424c397500d0061159c61302dbfd83c7e2585474b99d3a3e4c71a7133f`).
- **Inno Setup**: version `6.7.3`, ISCC at `%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`, observed ISCC SHA-256 `0a8757031b33777e4c9cbffee40f11a5062b36d25cbe144c1db73b6102b80ad7` (informational only, since it is a per-user installation and not redistributed in-repo).
- **VDD archives**: `tools/vdd/nefcon.zip` (`a15557da24a9efca203158de3b43b0eaf982db231f0194031f1ed428bc13e669`), `tools/vdd/parsecvdd.zip` (`9792e4121d85ed3e4c40c2d8ba36ec8657e13227a8357d719d923e801238ccdd`), `tools/vdd/vdd25.zip` (`e24210692b442b39af763536330ce78b423f19342b7a7792c26de3944e418b3a`).
- **Python**: tested `3.14.7`, minimum `3.10`; note records that legacy builders (`tools/release.py`, `android/build.py`) remain Python thin wrappers invoked by `xtask build`, and Stage 10 removes them after the Rust port.

The lockfile note states that `xtask verify-version` checks version literals, while toolchain hashes are checked by the CI/evidence step as they land; full-hash enforcement in `xtask` is not yet wired (UNVERIFIED boundary, §4).

### 2.4 Installer policy (`tools/installer/DroidExtend.iss`)

Changes are additive and policy-focused (+152/-33 lines in the ISS).

- **`[UninstallDelete]`**: the old catch-all `{app}\*` is gone. What remains is only regenerable scratch: `{app}\_runtime`, `{app}\tmp`, `{app}\tools\tmp` (`Type: filesandordirs`). Settings, logs, diagnostics, cached updates, `cursor-profile.json`, `data_dir.txt` and saved data stay on disk on a default uninstall.
- **`[Code]` block (new)**:
  - `WantsDeleteUserData()` parses `/DELETEUSERDATA` or `/DELETEUSERDATA=<x>` (treated as true unless the value begins with `0`) from setup and uninstall command lines; `InitializeSetup` / `InitializeUninstall` store the decision.
  - `PrepareToInstall` terminates a running tray copy (`taskkill /F /IM DroidExtend.exe /T`) before `[Files]` on upgrade, because the close button only hides the window to the tray.
  - `RemoveAutostartEntries()` deletes the HKCU `Run` value `DroidExtend` and runs `schtasks /Delete /F /TN "DroidExtend"`; invoked on `usUninstall` in `CurUninstallStepChanged`.
  - `RemoveUserDataFiles()` runs only on `usPostUninstall` when `/DELETEUSERDATA` was requested: removes `{app}` data files (`settings.json`, `settings.json.bak`, `DroidExtend.log`, `vdd_install.log`, `vdd_off.log`, `data_dir.txt`, `cursor-profile.json`, `uninstall-cleanup.txt`), trees `updates`, `logs`, `diagnostics`, `_runtime`, `tmp`, wildcard `settings.json.corrupt-*`, then handles `%LOCALAPPDATA%\DroidExtend`; **if `github.token` exists there it deletes sibling files but never the token**, otherwise removes the directory. Finally it clears remaining `{app}` entries while skipping the uninstaller's own `unins*` files so no folder shell remains.
  - **Never touched**: `github.token`, `%USERPROFILE%\.config\droidextend`, `%DROIDEXTEND_HOME%`, `%USERPROFILE%\.droidextend`.
- **ConfirmUninstall text (cn/en)** updated to state that the virtual display driver is kept, that settings/logs/update cache are retained by default, and that `/DELETEUSERDATA` deletes user data.
- **`[UninstallRun]`** keeps the pre-existing `taskkill` and the `uninstall-cleanup.txt` per-line cleanup list (non-recursive `del /f /q`, no `/s`).

### 2.5 Android builder keystore guard (`android/build.py`)

- Removed the `keytool -genkeypair` automatic signing-key generation path.
- Resolution remains `KEYSTORE = DX_KEYSTORE or android/droidextend.keystore`, `KS_PASS = DX_KS_PASS or default`, with `DX_KS_ALIAS` supported; signature step uses `apksigner sign --ks ...`.
- If the keystore is missing the builder now exits with an actionable multi-line error naming the expected path, `DX_KEYSTORE` / `DX_KS_PASS` / `DX_KS_ALIAS`, the README/ADR-012 CI notes, and the `--debug` unsigned build option.
- Static verification only: guard tested via `tests/test_stage9_packaging.py` (`test_missing_keystore_fails_with_guidance`, `test_no_auto_generated_signing_key`) and `py_compile` OK; no real APK build was executed.

### 2.6 CI workflow (`.github/workflows/rust.yml`)

- Triggers now include version sources: `host/version.py`, `android/AndroidManifest.xml`, `tools/installer/DroidExtend.iss`, `tests/test_rust_settings_interop.py`, `tests/test_rust_device_interop.py`, `tests/test_stage9_packaging.py`, `tools/toolchain.lock.json` (on top of `rust/**` and the workflow file) for push and PR; `workflow_dispatch` retained.
- Baseline steps unchanged: pinned Rust `1.100.1` with rustfmt/clippy, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --all-targets`, `dx-app --version/--help` smoke, and final `xtask check` (renamed to `xtask check (version gates + full workspace tests)`, running only `cargo run -p xtask -- check` so the duplicate `version` invocation was removed; `version` is still printed by the preceding required step).
- New required step `xtask version, consistency check and hash (stage 9)`: `cargo run -p xtask -- version`, `verify-version`, `hash Cargo.toml --json`, plus `build-info --json rust/Cargo.toml` run from the `rust/` working directory as a regression guard for the MAJOR-1 cwd bug (must report a non-null `version_code`).
- New required step `Stage 9 packaging static tests (Python)` (`working-directory: .`): `python -m unittest tests.test_stage9_packaging -v`.
- New **informational** step (`continue-on-error: true`) running `build apk|exe|installer --dry-run` and `release --dry-run --notes ../dist/notes-3.0.0-beta.7.release.md`, because a clean runner legitimately lacks gitignored inputs.
- `.github/workflows/ci.yml` untouched.
- Workflow was validated statically by `tests/test_stage9_packaging.py` class `RustWorkflowStage9` (4 tests); it has not run on GitHub Actions (UNVERIFIED).

### 2.7 Static test suite (`tests/test_stage9_packaging.py`)

151 lines, 15 tests in 4 classes, all static (read files / invoke the guard in a controlled way):

- `IssUninstallPolicy` (6 tests): `test_code_handles_deleteuserdata_and_never_deletes_token`, `test_code_has_no_semicolon_comments_or_const_section`, `test_code_section_clears_autostart`, `test_confirm_uninstall_mentions_retention_and_flag`, `test_uninstall_delete_has_no_user_data_or_catch_all`, `test_uninstallrun_keeps_taskkill_and_cleanup_list`.
- `ApkKeystoreGuard` (2 tests): `test_missing_keystore_fails_with_guidance`, `test_no_auto_generated_signing_key`.
- `RustWorkflowStage9` (4 tests): `test_baseline_steps_still_present`, `test_dry_run_step_is_informational`, `test_paths_trigger_on_version_sources`, `test_verify_version_is_a_required_step`.
- `XtaskStage9Commands` (3 tests): `test_check_runs_version_consistency`, `test_sha256_is_self_contained`, `test_usage_documents_stage9_commands`.

### 2.8 Evidence set (`docs/evidence/stage9/`)

16 raw files: `report.md` (implementation report, 7,740 B), `verifier-report.md` (24,123 B, stage6-verifier independent re-verification, verdict PASS within the local verifiable boundary; open MINOR-2/3 and OBS-7/8 in `lead-addendum.md`), `lead-addendum.md` (lead reconciliation of MINOR-3/OBS-7/8 without editing the verifier's report), `build-info.json` (399 B, captured from `rust/` cwd, `version_code: 72`), `xtask-build-info.txt` (120 B), `xtask-check-full.txt` (177,682 B, full `xtask check`: 36 suites / 1193 passed), `xtask-version.txt` (656 B), `xtask-verify-version.txt` (86 B), `xtask-hash.txt` (336 B), `xtask-build-dry-run.txt` (3,214 B), `xtask-release-dry-run.txt` (1,286 B), `xtask-tests.txt` (5,240 B), `xtask-clippy.txt` (838 B), `xtask-fmt.txt` (0 B), `python-tests.txt` (5,162 B), `iscc-compile.txt` (772 B). They were captured by `tools/tmp/stage9-impl/capture_evidence.ps1` (scratch only; not for merge).

## 3 Verification results

All commands below were run locally in `D:\probe_test\droid-extend-s9`, offline and without UAC, as recorded in `docs/evidence/stage9/`.

### 3.1 `xtask` unit tests, clippy, fmt

| Check | Command | Result | Evidence |
| --- | --- | --- | --- |
| xtask tests | `cargo test -p xtask --offline` | exit 0; **35 passed, 0 failed, 0 ignored** in 0.04 s | `xtask-tests.txt` |
| xtask clippy | `cargo clippy -p xtask --all-targets --offline -- -D warnings` | exit 0 | `xtask-clippy.txt` |
| xtask fmt | `cargo fmt -p xtask -- --check` | exit 0 | `xtask-fmt.txt` |

### 3.2 Version commands

```text
$ cargo run -q --offline -p xtask -- version
DroidExtend workspace
  version : 3.0.0-beta.7
  stage   : 6 (input-touch)
  members : 11 (dx-core, dx-protocol, dx-media, dx-display, dx-device, dx-input, dx-session, dx-update, dx-shell, dx-app, xtask)

$ cargo run -q --offline -p xtask -- verify-version
version check: PASS (3.0.0-beta.7, versionCode 72, 28 literals checked)
```

Both exit 0 (`xtask-version.txt`, `xtask-verify-version.txt`).

### 3.3 Hash command

`cargo run -q --offline -p xtask -- hash rust/Cargo.toml tools/toolchain.lock.json --json` exits 0 and emits:

| File | Size (B) | SHA-256 |
| --- | --- | --- |
| `rust/Cargo.toml` | 2,922 | `34ae7f17c565ab03d9fca2adf9add5260476188c53bcdaca4b7116feecb335e9` |
| `tools/toolchain.lock.json` | 2,078 | `71aab33d4cc3e0e7b92eabdd34adbf7dcdcdd7e7ad64232fe1e7d4229307875d` |

### 3.4 Build dry-run (`xtask build <target> --dry-run`)

| Target | Exit | Inputs checked / missing | Notes |
| --- | --- | --- | --- |
| `apk` | 1 | 9 checked, **7 missing**: `android/droidextend.keystore`, `tools/sdk/build-tools/34.0.0/{aapt2.exe,zipalign.exe,apksigner.bat,d8.bat}`, `tools/sdk/build-tools/r8-9.5.23.jar`, `tools/sdk/platforms/android-34/android.jar` | Planner printed the existing builder delegation (`android/build.py` -> `dist/DroidExtend.apk`) and wrote no files |
| `exe` | 0 | 4 checked, 0 missing | Delegation plan shows `PyInstaller onedir build via tools/release.py -> DroidExtend.exe and _internal/` |
| `installer` | 1 | 23 checked, **9 missing**: `DroidExtend.exe`, `_internal`, `tools/ffmpeg/bin/ffmpeg.exe`, `tools/platform-tools/{adb.exe,AdbWinApi.dll,AdbWinUsbApi.dll}`, `tools/vdd/nefcon/x64/nefconw.exe`, `tools/vdd/vdd25/VirtualDisplayDriver`, `dist/DroidExtend.apk` | Planner printed `ISCC.exe tools/installer/DroidExtend.iss` and the output name pattern |

Every run printed `[dry-run] no files were written and no build command was executed`. Missing inputs are expected in this worktree: the signing keystore is gitignored and the SDK / dist assets were never provisioned here. (`xtask-build-dry-run.txt` also contains harmless PowerShell `NativeCommandError` formatting noise caused by capturing the expected non-zero exit codes through `Out-File`; the exit codes and outputs above are the intended results.)

### 3.5 Release dry-run

`xtask release --dry-run --notes dist\notes-3.0.0-beta.7.release.md --version 3.0.0-beta.8` exits 0:

```text
[dry-run] xtask release plan
  version        : 3.0.0-beta.8
  note           : host/version.py currently says 3.0.0-beta.7 (a bump is required before the real release)
  tag            : v3.0.0-beta.8
  prerelease     : true (beta/prerelease body: exactly three warning lines, see AGENTS.md)
  notes file     : dist/notes-3.0.0-beta.7.release.md [MISSING: ...]
  version check  : version check: PASS (3.0.0-beta.7, versionCode 72, 28 literals checked)
  artifacts      : dist/DroidExtend.apk [MISSING]; dist/DroidExtend-Setup-3.0.0-beta.8.exe [MISSING]
  delegate       : python tools/release.py --prerelease --dry-run --notes <file> (plan only; not executed)
[dry-run] no files were written; no git, gh or network commands were run
```

The planner correctly warns on the missing notes file and on version mismatch, and prints the pre-release reminder (exactly three warning lines per repository rules).

### 3.6 Python tests

`python -m unittest tests.test_stage9_packaging -v`: **Ran 15 tests in 0.005 s — OK** (exit 0). All 15 test names listed in §2.7 appear as `ok` in `python-tests.txt`.

### 3.7 Installer compilation (Inno Setup 6.7.3)

- The modified `DroidExtend.iss` was compiled with `#define P` redirected to the main tree and `OutputDir` to `tools/tmp/stage9-impl/iscc-out`, in a scratch check (`tools/tmp/stage9-impl/iscc-out`).
- Result: `Successful compile (17.438 sec)` -> `DroidExtend-Setup-3.0.0-beta.7.exe`, **41,530,777 B**. Exit 0.
- Only warning: the pre-existing `PrivilegesRequired` is `admin` while per-user areas (`localappdata`) are used by the script (`UsedUserAreasWarning`). No new compiler warnings or errors from the `[Code]` additions.

### 3.8 `xtask check` and CI

- The full `cargo xtask check` was run locally after the MAJOR-1 fix: `Result: PASS - 36 suites; 1193 passed; 0 failed; 0 ignored` (`xtask-check-full.txt`, exit 0).
- The GitHub Actions workflow was **not** executed on a runner; it is verified statically by four `RustWorkflowStage9` tests only (the workflow now also runs `build-info --json rust/Cargo.toml` from `rust/` and the Python static tests).

## 4 UNVERIFIED items and verification boundary

| ID | Item | Why not verified | Required follow-up |
| --- | --- | --- | --- |
| UNVERIFIED-1 | Real build of APK / EXE / installer in this worktree | No JDK / Android SDK / keystore / `dist` assets; `android/build.py` guard only static-tested + `py_compile` | Run `xtask build apk|exe|installer` on a provisioned machine and publish `build-info.json` + hash manifest |
| UNVERIFIED-2 | Real UAC install / upgrade over 2.4.9 / uninstall with and without `/DELETEUSERDATA`; runtime registry and scheduled-task behavior | Requires interactive admin session; prohibited by milestone constraints | Isolated admin VM run with before/after snapshots (settings, tasks, HKCU Run, driver, temp residue) |
| UNVERIFIED-3 | `/DELETEUSERDATA` runtime path (`FindFirst` wildcard for `settings.json.corrupt-*`, `%LOCALAPPDATA%\DroidExtend` token branch, leftover `unins*` exclusion) | Pascal code compiles, but no real uninstall executed | Same VM run; verify token survival and clean folder removal |
| UNVERIFIED-4 | Default uninstall retention behavior (directory may remain with user data by design, ADR-005 / ADR-013) and autostart removal (uninstall only; upgrade keeps autostart because the install directory is unchanged) | Not executed | VM run; confirm ConfirmUninstall text matches on-disk result and that HKCU Run / scheduled task DroidExtend are removed on uninstall but untouched on upgrade |
| UNVERIFIED-5 | Real update download / handoff / receipt / cancel / rollback in Rust | `dx-update` remains a scaffold (43-line placeholder); deferred to later Stage 9 milestone | Implement and test with local HTTP + signature fixtures; then GUI/CLI integration |
| UNVERIFIED-6 | CI workflow on GitHub runner (required version/hash + build-info step, Python static tests, informational dry-run step, path triggers) | No CI run performed | Push / PR run; inspect Actions log; confirm the `build-info --json` step from `rust/` reports `version_code`, the Python tests pass, and clean-runner `[MISSING]` dry-run entries do not fail the build |
| UNVERIFIED-7 | Full-hash enforcement of `tools/toolchain.lock.json` in `xtask` / CI | Lockfile records hashes; the enforcement is static/CI-evidence step only, not wired into `xtask verify-version` | Add a verification command or CI step that checks each listed artifact hash when present |
| UNVERIFIED-8 | `cargo xtask check` end-to-end on the whole workspace in this worktree | **Closed**: verified locally after the MAJOR-1 fix: exit 0, `Result: PASS - 36 suites; 1193 passed; 0 failed; 0 ignored` (`xtask-check-full.txt`); re-run by the independent verifier in the PASS report | — |
| UNVERIFIED-9 | Old 2.4.9 → new-version upgrade rehearsal and 2.4.9 installer SHA-256 validation | Not delivered in this milestone | Rehearsal script, checklist, evidence template, VM run |

**Verification boundary.** All results in §3 come from local, offline runs on the implementation worktree, captured by the implementer (with the MAJOR-1 fix applied after the first independent verification). Stage 9 was independently verified by `stage6-verifier`: first pass FAIL (single MAJOR-1 plus MINOR-1 wording); MAJOR-1 was fixed and the verifier re-ran on the fixed frozen object and returned **PASS** within the local verifiable boundary, with no open BLOCKER/MAJOR (`verifier-report.md`, 24,123 B; open MINOR-2/3 and OBS-7/8 in `lead-addendum.md`). No real build, installation or update flow has been exercised. Any later change to `xtask`, the installer script, `android/build.py`, the workflow, the lockfile or the tests invalidates the corresponding evidence item and requires re-verification.

## 5 Risks

| ID | Risk | Likelihood | Impact | Mitigation / status |
| --- | --- | --- | --- | --- |
| R-1 | `/DELETEUSERDATA` implementation compiled but untested at runtime; a bug could leave files behind or (worse) touch protected data | Medium | Medium | Code explicitly guards `github.token` and profile/home dirs; VM test required before advertising the flag; default uninstall is safe (retains data) |
| R-2 | Default uninstall leaves the `{app}` directory with user data | High (by design) | Low | Documented in ConfirmUninstall (cn/en) and ADR-005 / ADR-013; users wanting removal use `/DELETEUSERDATA` |
| R-3 | Dry-run planner reports `[MISSING]` on clean CI runners; if made required it would fail | Medium | Low | CI step marked `continue-on-error: true`, informational only; required step is version + hash only |
| R-4 | Legacy Python scripts remain authoritative for real builds; Rust wrapper could drift from their behaviour | Medium | Medium | Wrapper only plans/checks inputs in dry-run; real builds stay with existing scripts; delegation line printed in plan; Stage 10 port |
| R-5 | Toolchain lockfile hashes not enforced automatically; stale hashes could go unnoticed | Medium | Low/Medium | Evidence step and CI hash are static; enforcement listed as UNVERIFIED-7 |
| R-6 | Version literal drift when bumping (28 literals in many files) | Medium | Medium | `xtask verify-version` gates 28 literals and runs first in `xtask check`; CI required step; version-pinning tests kept in sync |
| R-7 | `android/build.py` guard changes build behaviour for contributors without `android/droidextend.keystore` | Low | Low | Error is actionable and names `--debug` for an unsigned build; README/ADR-012 CI instructions referenced |

## 6 Deviations and observations

| ID | Deviation / observation | Detail |
| --- | --- | --- |
| OBS-1 | Single version source is still `host/version.py`, not a new `version.json` | The plan proposed `version.json`; implementation instead keeps the existing anchor and adds `verify-version` over 28 literals (no drift), avoiding a migration of `auto_release.bump_versions` |
| OBS-2 | Legacy Python build/release scripts are retained unchanged in behaviour | `tools/release.py`, `tools/auto_release.py`, `android/build.py` remain the real implementation; `xtask` wraps/plans only. `release.py` / `auto_release.py` were not run |
| OBS-3 | `tools/toolchain.lock.json` lives at `tools/`, not `rust/` | Path `tools/toolchain.lock.json` (2,078 B); `xtask hash` evidence covers it alongside `rust/Cargo.toml` |
| OBS-4 | `evidence` dry-run files contain PowerShell `NativeCommandError` formatting text | Expected non-zero exits of `apk` / `installer` dry-runs were captured through PowerShell; exit codes and stdout content are correct |
| OBS-5 | `report.md` lists line delta for `main.rs` as `+1822/-?` | Exact +/- not recorded; file is 2,666 lines, 35 unit tests |
| OBS-6 | `stage: 6 (input-touch)` printed by `xtask version` | `dx-core` `STAGE` remains 6 at this milestone; the report's base is `d6e7d25` Stage 6 close-out. Version is `3.0.0-beta.7` with `versionCode 72` |
| OBS-7 | Pre-release backup context | Beta releases such as `beta.10` (present as a semver-ordering fixture at `rust/dx-core/src/version.rs:304` and `rust/dx-core/tests/stage1_contract.rs:2341`) are pre-releases only; the default host release remains the old `2.4.9`, which is never replaced by a beta. `release --dry-run` prints the three-line warning reminder for pre-release notes |
| OBS-8 | Stage 9 version in this worktree (`3.0.0-beta.7`) differs from later main-tree state | The worktree is based on `d6e7d25`; version literals and pinning tests are consistent within this worktree as verified by `verify-version`. Publication/version bump for a release is performed by `auto_release.py` outside this milestone |

## 7 Rollback and next steps

### 7.1 Rollback

- **Code-level**: all Stage 9 changes are uncommitted in a separate worktree (`D:\probe_test\droid-extend-s9`); discarding the worktree or reverting the modified files (`rust/xtask/src/main.rs`, `tools/installer/DroidExtend.iss`, `android/build.py`, `.github/workflows/rust.yml`) and deleting the new files (`tools/toolchain.lock.json`, `tests/test_stage9_packaging.py`, `docs/evidence/stage9/**`) restores the `d6e7d25` behaviour. No database, registry, installed binary, driver or display state was touched; no commit or release was made.
- **Installer-level**: because the installer was only compiled into `tools/tmp/stage9-impl/iscc-out`, there is no installed artifact to roll back. The old `DroidExtend.iss` catch-all is preserved in git history (`d6e7d25`).
- **Behavioural**: legacy Python scripts were not modified in behaviour, so reverting `android/build.py` and `rust.yml` alone returns the build/release pipeline to its pre-Stage-9 state. The old default host release remains 2.4.9; beta pre-releases are separate and do not affect 2.4.9 users.

### 7.2 Next steps

1. **Provisioned real builds**: on a machine with JDK, Android SDK, keystore and `dist` assets, run `xtask build apk`, `exe`, `installer` and archive `build-info.json` plus a hash manifest. Attach `build-info.json` evidence.
2. **Admin VM verification**: clean install, upgrade over 2.4.9 (wizard and `/SILENT`), uninstall default (retention, autostart removal) and uninstall with `/DELETEUSERDATA` (data removed, `github.token` preserved), reinstall; capture before/after snapshots of settings, HKCU Run, scheduled task `DroidExtend`, driver and temp residue.
3. **CI**: run the updated `rust.yml` on GitHub Actions; confirm required `verify-version` / `hash` step passes on a clean runner and the informational dry-run step tolerates `[MISSING]` inputs. Wire lockfile hash verification (UNVERIFIED-7).
4. **`dx-update`**: implement and test check/download/verify/apply, Ed25519/minisign verification, receipt JSON, cancel/rollback and allowlist; connect `dx-app update`; keep `update-receipt.json` schema from plan §8.1.
5. **Old 2.4.9 upgrade rehearsal**: add scripts/checklist and evidence template; validate the 2.4.9 installer SHA-256 against its release page.
6. **Stage 10**: migrate real build orchestration into Rust and retire legacy Python wrappers after the Rust port.
7. **Release**: any publication follows `tools/auto_release.py` / `tools/release.py` with pre-release rules (prerelease flag, three warning lines); old 2.4.9 stays the default latest; beta releases never replace it. Release facts (commit, tag, URL, asset sizes/SHA-256, CI) have not been produced for Stage 9 and must not be pre-filled.

## 8 Evidence, reproduction and integrity

### 8.1 Evidence index (`docs/evidence/stage9/`)

| File | Size (B) | Content |
| --- | --- | --- |
| `report.md` | 6,521 | Implementation report (deliverables, verification, files changed, UNVERIFIED, risks, next) |
| `xtask-version.txt` | 656 | `xtask version` output (exit 0) |
| `xtask-verify-version.txt` | 86 | `version check: PASS (3.0.0-beta.7, versionCode 72, 28 literals checked)` |
| `xtask-hash.txt` | 336 | JSON SHA-256 for `rust/Cargo.toml` and `tools/toolchain.lock.json` |
| `xtask-build-dry-run.txt` | 3,214 | `build apk` (exit 1, 7/9 missing), `exe` (exit 0, 4/4), `installer` (exit 1, 9/23 missing), zero files written |
| `xtask-release-dry-run.txt` | 1,286 | Release plan for `3.0.0-beta.8` against `3.0.0-beta.7`, pre-release reminder, missing notes warning |
| `xtask-tests.txt` | 5,240 | `35 passed; 0 failed; 0 ignored` |
| `build-info.json` | 399 | `version_code: 72`, files `rust/Cargo.toml` + `tools/toolchain.lock.json` (captured from `rust/` cwd) |
| `xtask-build-info.txt` | 120 | console output of the `build-info --out` run |
| `xtask-check-full.txt` | 177,682 | full `xtask check`: 36 suites, 1193 passed |
| `verifier-report.md` | 24,123 | stage6-verifier independent re-verification report (PASS within the local verifiable boundary; first-pass MAJOR-1 closed) |
| `xtask-clippy.txt` | 838 | exit 0 |
| `xtask-fmt.txt` | 0 | exit 0 |
| `python-tests.txt` | 5,162 | `Ran 15 tests in 0.005s — OK` |
| `iscc-compile.txt` | 772 | `Successful compile (17.438 sec)`, `DroidExtend-Setup-3.0.0-beta.7.exe 41530777` |

### 8.2 Reproduction commands

Run from the worktree root (`D:\probe_test\droid-extend-s9`), offline, no admin:

```powershell
# Rust xtask gates
cd rust
cargo test -p xtask --offline
cargo clippy -p xtask --all-targets --offline -- -D warnings
cargo fmt -p xtask -- --check
cargo run -q --offline -p xtask -- version
cargo run -q --offline -p xtask -- verify-version
cargo run -q --offline -p xtask -- hash rust/Cargo.toml tools/toolchain.lock.json --json
# zero-side-effect planners (exit 1 is expected only because inputs are absent here)
cargo run -q --offline -p xtask -- build apk --dry-run
cargo run -q --offline -p xtask -- build exe --dry-run
cargo run -q --offline -p xtask -- build installer --dry-run
# release plan only (notes file absent in this worktree)
cargo run -q --offline -p xtask -- release --dry-run --notes dist/notes-3.0.0-beta.7.release.md --version 3.0.0-beta.8
# static Python tests
cd ..
python -m unittest tests.test_stage9_packaging -v
# full workspace check (run locally after the MAJOR-1 fix: 36 suites, 1193 passed)
cd rust
cargo run -q --offline -p xtask -- check
```

Note: running `xtask build ...` without `--dry-run` or `release` without `--dry-run` is out of scope for this milestone and was not done; dry-run planners write nothing and invoke no git/gh/network commands.

### 8.3 Integrity and repository facts

- Worktree base: `d6e7d25` (Stage 6 close-out); changes uncommitted; no commit, tag, push, or release performed.
- Modified files (implementation report §3): `rust/xtask/src/main.rs`, `tools/installer/DroidExtend.iss`, `android/build.py`, `.github/workflows/rust.yml`.
- New files: `tools/toolchain.lock.json` (2,078 B, SHA-256 `71aab33d4cc3e0e7b92eabdd34adbf7dcdcdd7e7ad64232fe1e7d4229307875d`), `tests/test_stage9_packaging.py` (151 lines), `docs/evidence/stage9/**` (16 files).
- `rust/Cargo.toml` 2,922 B, SHA-256 `34ae7f17c565ab03d9fca2adf9add5260476188c53bcdaca4b7116feecb335e9`; workspace version `3.0.0-beta.7`.
- Scratch outputs under `tools/tmp/stage9-impl/**` and `tools/tmp/stage9-recon/**` are not deliverables and must not be merged as evidence.
- Evidence files are the original raw captures referenced by `report.md`; they were not modified by this report.
- Independent verifier: first pass FAIL (single MAJOR-1), fixed, second pass **PASS** on the fixed frozen object (`docs/evidence/stage9/verifier-report.md`, 24,123 B, SHA-256 `88c9be011bc57d9632e73d645d1c0db35596d44723e568f31f272721780e7bee`); open MINOR-2 (toolchain lock hashes not auto-enforced), MINOR-3 (citation figures), OBS-7 (document freshness) and OBS-8 (`git_commit: null` at capture time) are recorded in `docs/evidence/stage9/lead-addendum.md`; the verifier report itself was left unmodified.

### 8.4 Release facts (published 2026-12-19 06:28:51 +08:00)

- Release commit: `7d2bd0388c939c32e6f78ed1c98dcddc2c90422d` (short `7d2bd03`; title "DroidExtend 3.0.0-beta.10 — 阶段 9：构建与升级链（预发布）"); tag `v3.0.0-beta.10`; release URL <https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.10>; `prerelease=true`, `warning_lines=3`, `latest=v2.4.9`; API check time `2026-12-19T06:28:51+08:00`; metadata `dist/auto-release-3.0.0-beta.10.json`.
- Assets and SHA-256 (all six sizes and SHA-256s verified against the API):

| Asset | Size (B) | SHA-256 |
| --- | ---: | --- |
| `DroidExtend-Setup-3.0.0-beta.10.exe` | 41,548,413 | `f012243d0104015cdd0b872a370c27134d7bf9f3b395196a96c8159dbe46fe75` |
| `DroidExtend.apk` | 162,083 | `c481a0629d903febf05191ef053998e15efb89ae07cf6b2b014dfd1dadfdbcb2` |
| `dx-app-3.0.0-beta.10.exe` | 4,876,288 | `46c7bb7523e68df8aa24bb63705f092edb3faffcaa2891fe11b06479ab2e9956` |
| `Stage9-AcceptanceReport-zh.md` | 45,524 | `4bb7a2adf17baecfed5454a38e8f23b10ea122653a36fe7bd00af1288a2ef1c8` |
| `Stage9-AcceptanceReport-en.md` | 45,248 | `99dceb1dfe02fc1093c37a6bc1672766205f141b45849163db866962765ae791` |
| `Stage9-Evidence-and-Packaging.zip` | 1,016,702 | `5fdf692c061454ecc006cc50ff1fccd08e7cb94ec28e5fce4695fb34e0c9e9ba` |

- CI (`rust.yml`) run link: not included in these publication facts; no pass is claimed; it remains to be archived/checked after the CI run.
- Note: the published `Stage9-AcceptanceReport-zh.md` / `Stage9-AcceptanceReport-en.md` and zip are publication-time copies; this post-publication backfill updates only the `docs/` text and does not rewrite published copies or the original evidence files under `docs/evidence/stage9/`. The post-publication archive record is `docs/evidence/stage9/release/README.md`.

## 9 Traceability to audit and ADRs

| Reference | Requirement | Realisation in this milestone |
| --- | --- | --- |
| Audit §9.1 Stage 9 packaging / install / upgrade / uninstall | Rust `xtask` replaces Python release drivers; single version source; pinned toolchain; dry-run zero side effects; CI full chain; installer retention & autostart; old-2.4.9 upgrade; real UAC evidence | `xtask` gates + dry-run planners; `tools/toolchain.lock.json`; ISS retention/autostart/`/DELETEUSERDATA`; keystore guard; CI step; real build/UAC/upgrade/update items UNVERIFIED (§4) |
| ADR-005 / ADR-013 (uninstall retention policy) | Default uninstall preserves user settings/logs/cache and cleans autostart; `/DELETEUSERDATA` opt-in; never delete `github.token` | ISS `[UninstallDelete]` reduced to `_runtime`, `tmp`, `tools\tmp`; `[Code]` `RemoveAutostartEntries`, `/DELETEUSERDATA`, token/profile guards; ConfirmUninstall cn/en; static tests + ISCC compile |
| ADR-012 (Stage 9 build/hash extension) | `xtask` covers build/hash/version verification; keystore handling via env/secrets; workflow triggers on version sources | `xtask hash`, `verify-version`, `build-info`, `build --dry-run`; `android/build.py` guard names `DX_KEYSTORE`/`DX_KS_PASS`/`DX_KS_ALIAS` and ADR-012; `rust.yml` paths |
| ADR-008 / ADR-013 (signature, receipt, cancel, rollback) | Ed25519/minisign verification, structured receipt, cancel/retry/rollback, progress | Not implemented in this milestone (`dx-update` scaffold); recorded as UNVERIFIED-5 and next step 4 |
| ADR-011 (minimal elevated helper) | Evaluate helper vs retained admin model | Not changed in this milestone; no UAC/registry actions executed; recorded in plan as later full-tier item |
| AGENTS.md pre-release rules | Beta/pre-release body starts with exactly three warning lines; old 2.4.9 remains default | Encoded in `xtask release --dry-run` reminder and CI dry-run notes path; no release published; beta releases (including `beta.10` fixture) do not replace 2.4.9 |

## 10 Acceptance conclusion

1. **Stage 9 (this milestone) is accepted as PARTIAL PASS** within the stated no-UAC, local, evidence-captured boundary: the implementation tasks assigned for this milestone (xtask automation surface, toolchain lockfile, installer retention/autostart policy, Android keystore guard, CI update, static tests, evidence) are complete and their static/dry-run verification passes.
2. **Frozen verification object**: worktree `D:\probe_test\droid-extend-s9` at base `d6e7d25` with uncommitted Stage 9 changes; `rust/xtask/src/main.rs` 2,666 lines / 35 tests; `tools/installer/DroidExtend.iss` compiled with ISCC 6.7.3 (17.438 s, output 41,530,777 B); `tools/toolchain.lock.json` 2,078 B, SHA-256 `71aab33d4cc3e0e7b92eabdd34adbf7dcdcdd7e7ad64232fe1e7d4229307875d`; `rust/Cargo.toml` 2,922 B, SHA-256 `34ae7f17c565ab03d9fca2adf9add5260476188c53bcdaca4b7116feecb335e9`.
3. **Verified results**: `xtask` tests 35/35; clippy and fmt exit 0; `verify-version` PASS (28 literals, `3.0.0-beta.7`, `versionCode 72`); `hash` exit 0; `build --dry-run` zero writes with missing inputs reported as expected; `release --dry-run` exit 0 with warnings; Python static tests 15/15 OK; ISCC compile PASS.
4. **Open items before Stage 9 can be called complete**: real APK/exe/installer builds and hash manifest (UNVERIFIED-1); real UAC install/upgrade/uninstall and `/DELETEUSERDATA` behavior (UNVERIFIED-2..4); `dx-update` end-to-end (UNVERIFIED-5); CI runner run (UNVERIFIED-6); lockfile hash enforcement (UNVERIFIED-7); old-2.4.9 upgrade rehearsal (UNVERIFIED-9). Closed in this milestone: full `xtask check` (UNVERIFIED-8, locally verified and re-run by the verifier) and independent verifier review (PASS, local boundary; open MINOR-2/3 and OBS-7/8 in `lead-addendum.md`).
5. **Release state**: this milestone ships with the `v3.0.0-beta.10` pre-release; old **2.4.9** remains the default/latest host release; pre-release betas coexist as pre-releases only. **Published**: commit `7d2bd0388c939c32e6f78ed1c98dcddc2c90422d` (short `7d2bd03`), tag `v3.0.0-beta.10`, URL https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.10 , `prerelease=true`, `warning_lines=3`, `latest=v2.4.9`, checked 2026-12-19T06:28:51+08:00; six assets verified against the API (§8.4; the CI run conclusion is not included and is not claimed as passing).

— End of report —
