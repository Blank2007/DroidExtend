# DroidExtend Stage 12 Acceptance Report: Fixing the 2.4.9 In-App Update Failure and 3.0.2

> - Report date: 2026-12-19 (Asia/Shanghai)
> - Baseline: branch `rust-rewrite`, development HEAD `893f2e9c797b34887306ff91f9be4e9c63364cf0` (`893f2e9`, 2026-12-19 18:31:38 +0800, `docs: 对齐英文阶段11报告与验证员发布后附录`); Stage 12 changes are the uncommitted working tree (12 modified files, +252/−66, plus this report, the Chinese report, and new files under `docs/evidence/stage12/`; committed by `cargo xtask release` at publication as `de34e9aa68930fbea0579246f1c811a9a52967fa` (short `de34e9a`))
> - Target version: **3.0.2** (stable hotfix, not a prerelease; based on 3.0.1; older 2.4.9, 3.0.0 and 3.0.1 installers/branches/tags remain in `dist/` and on GitHub)
> - Status: **PASS (with boundaries)** — the 2.4.9 in-app update defect has been traced to its source root cause (2.4.2-beta2..2.4.9 `host/webui/core.py` computes the install directory as `D:\` when frozen and passes `/DIR=D:\`); the installer hotfix (`tools/installer/DroidExtend.iss` L315–400) tolerates an unusable `/DIR` value, adds 3 regression tests, and all gates pass (first run 20:26–20:28, post-freeze re-run 20:48: 31 suites **1,371 passed**, `xtask check` 39 suites 1,371 passed, `verify-version` PASS with 24 literals, English locale exit 0); **two real 2.4.9→3.0.2 upgrades succeeded** (19:58 early build 20.28 s; 20:40 final frozen package 6.12 s), and the installed-build smoke test passed **9/9**; the independent verifier agent could not run due to upstream 429 and this report and `verifier-report.md` state clearly that verification was a lead re-verification (§4.5); published as stable **v3.0.2** on 2026-12-19 21:52:35 +08 (release id `489128311`, 6 assets matching the GitHub API, `latest=v3.0.2`, `Rust CI` run `50495409668` success); release facts are in §5.2
> - Chinese version: [阶段12-修复2.4.9应用内更新失败与3.0.2.md](阶段12-修复2.4.9应用内更新失败与3.0.2.md)
> - Verification report: [verifier-report.md](evidence/stage12/verifier-report.md) (lead re-verification, not third-party independent verification)
> - Evidence index: [EVIDENCE-INDEX.md](evidence/stage12/EVIDENCE-INDEX.md)
> - Note: every figure in this report comes from on-disk files, logs, `verifier-report.md` (lead re-verification), or lead's GitHub API checks after publication (§5.2); published `dist/` snapshots are not rewritten after publication.

## 1 Verdict and Scope

### 1.1 Overall verdict

- **Verdict: PASS (with boundaries).** Stage 12 is a narrow hotfix for a blocking defect reported by the user: an installed 2.4.9 could not update in-app to 3.0.1; the installer showed the Inno Setup error box “您必须输入一个带驱动器盘符的完整路径，例如： C:\App 或UNC路径： \\server\share” and exited with code 1.
- **Root cause proven by five independent pieces of evidence**: v2.4.9 source (`host/webui/core.py` L15–16/L827–828 and `host/update.py`), disassembly of the PYZ extracted from the user's installed 2.4.9 exe (the `core` module calls `run_installer(..., install_dir=os.path.dirname(HOST))`), the old updater log on the user's machine (18:34:45 installer started → 18:35:03 `installer exit code 1`), Inno Setup 6.7.3 source (`ValidateCustomDirEdit` rejects drive roots; silent mode validates at the start of `Install`), and the user's screenshot.
- **The fix can only live in the new installer** (the old 2.4.9 exe cannot be modified): `tools/installer/DroidExtend.iss` validates `WizardForm.DirEdit.Text` in `InitializeWizard`, falls back to the previous install directory from the uninstall registry (if usable) or `{localappdata}\Programs\DroidExtend`, and logs `Ignoring unusable /DIR value "..."; installing to "..." instead.`; a valid `/DIR=` is left untouched.
- **Real evidence, not just tests**: at 2026-12-19 19:58:25 (early 3.0.2 build, 20.28 s) and 20:40:39–20:40:43 (final frozen package 28,164,666 B / `6e5b974f…`, 6.12 s), a real 2.4.9→3.0.2 upgrade was run twice with the same arguments the old updater uses (`/SILENT /NORESTART /DIR=D:\`, `-Verb RunAs`, UAC clicked by the user); both exited 0. After the upgrade `D:\DroidExtend\DroidExtend.exe` equals `dx-app-3.0.2.exe` (4,889,600 B / `1e177f74…`), `_internal` is removed, `settings.json` is preserved, the uninstall log is overwritten, the registry reports 3.0.2, and the installed-build smoke test is 9/9.
- **Low-privilege isolated probe** (`docs/evidence/stage12/probe/`): the stock installer without the hotfix reproduces exit 1 and the same error for `/DIR=D:\`; the probe with the hotfix falls back to the previous registry directory / default directory and exits 0; a valid `/DIR` is unaffected; 19/19 path-rule decisions match Inno.
- **Gates**: first run 20:26–20:28 and post-freeze re-run 20:48 all exit 0 (fmt, clippy, `build all`, `cargo test --workspace --all-targets` 31 segments **1,371 passed / 0 failed / 0 ignored**, `xtask check` 39 suites **1,371 passed**, `verify-version` PASS, English locale exit 0).
- **Artifacts**: `dist/DroidExtend-Setup-3.0.2.exe` 28,164,666 B / `6e5b974fd0c3ce98cac620ec41a9433dba7d354a8c3b522a34e7c98c1cc14943` (frozen 20:37:17, not rebuilt); `dist/dx-app-3.0.2.exe` 4,889,600 B / `1e177f74e205aff89d8c79dd6fa97f04a1d4012f18419542f91f182a11e804a7`; `dist/DroidExtend.apk` 157,987 B / `e7f0adda7ca33091568348f3150f5f0c6c353fe2c77c05ed5c65b20713c461f3` (vc78/3.0.2; independent clean-copy rebuild yields the same SHA).
- **Verification**: the independent verifier agent (stage5-verifier-3) could not run due to upstream quota 429; `verifier-report.md` was produced by lead as a second-pass review and explicitly states it is not third-party independent verification (§4.5, §6.3).
- **Release**: stable 3.0.2 (no beta warning) was published on **2026-12-19 21:52:35 +08** with 6 assets (Setup, APK, dx-app, Chinese report, English report, evidence ZIP) whose API sizes/digests match local hashes; `latest` now points to `v3.0.2` and `Rust CI` run `50495409668` succeeded; see §5.2.
- **Scope**: changes touch only the installer script, one xtask test fix, 3 new packaging regression tests, and version literals. Stage 12 does not change Rust product code (`dx-app`/`dx-shell`/`dx-core`/`dx-input`/`dx-session`/`dx-media` logic is unchanged). A 2.4.9 backup is kept at `D:\probe_test\backup-2.4.9`; old artifacts in `dist/` are not removed.

### 1.2 DoD mapping

| # | Stage 12 requirement | Result | Evidence |
|---|---|---|---|
| 1 | Prove root cause of the 2.4.9 in-app update failure | **Done** | v2.4.9 `host/webui/core.py` L15–16/L827–828, `host/update.py` L389–391/L429–430, PYZ disassembly of the installed exe, `apply_update.log` 18:34:45→18:35:03 exit 1, Inno 6.7.3 `ValidateCustomDirEdit`; §2.2 |
| 2 | New installer tolerates `/DIR=<drive root>`; valid values unaffected | **Done** | `DroidExtend.iss` L315–400: `NormalizeInstallDir`, `IsUsableInstallDir`, `PreviousInstallDir`, `InitializeWizard`; 6-scenario probe; §3.1, §4.4 |
| 3 | Regression tests for the installer hotfix | **Done (3)** | `rust/xtask/tests/stage9_packaging.rs` `mod iss_legacy_upgrade_dir` (24→27); §3.2 |
| 4 | Fix the test broken by the version bump | **Done** | `release.rs::tests::stale_pin_refs_detects_leftover_literals` now derives versions from the fixture; §3.3 |
| 5 | Bump to 3.0.2 (versionCode 78) and update all pinned literals | **Done** | 8-file bump; `verify-version` PASS (3.0.2, vc78, 24 literals); stale refs 0 pinned / 67 historical; §3.4 |
| 6 | All gates green, including English locale | **Done** | 20:26–20:28 and 20:48 re-run: 31 suites / 1,371 passed; xtask check 39 suites / 1,371; en-locale exit 0; §4.1 |
| 7 | Build and verify 3.0.2 artifacts | **Done** | APK `e7f0adda…` (vc78), exe `1e177f74…`, Setup `6e5b974f…`; JVM `InputQueueTest` passed, `TouchAuthTest` 28/28, `TouchMathTest` 15/15; §4.2 |
| 8 | Real 2.4.9→3.0.2 upgrade with the failing command `/DIR=D:\` | **Done (twice, including final frozen package)** | 19:58 exit 0 / 20.28 s; 20:40 final frozen package exit 0 / 6.12 s; log `Ignoring unusable /DIR value`, `Installation process succeeded.`; directory 153→35 files, `_internal` removed, registry 3.0.2, settings preserved; §4.3 |
| 9 | Post-upgrade smoke test of the installed build | **Done (9/9)** | `post-upgrade-smoke.json`: `--version` 3.0.2, window 0.2 s, About page 3.0.2, `WM_CLOSE` exit 0; §4.3 |
| 10 | Verification (originally by independent verifier) | **Done (lead re-verification; independent agent unavailable due to 429)** | `docs/evidence/stage12/verifier-report.md` (14,919 B / `26934d5c…`); §4.5 |
| 11 | Publish 3.0.2 (6 assets, stable) | **Done** | Published 2026-12-19 21:52:35 +08: release id `489128311`, tag `v3.0.2` (`de34e9a`), 6 assets matching the GitHub API, `latest=v3.0.2`, `Rust CI` run `50495409668` success; §5.2 |

### 1.3 Deliverables

| Deliverable | Status |
|---|---|
| `tools/installer/DroidExtend.iss` | Modified: AppVer 3.0.2 + 3.0.2 hotfix block (L315–400, +89 lines) |
| `rust/xtask/tests/stage9_packaging.rs` | Modified: new `mod iss_legacy_upgrade_dir` 3 tests (+84 lines), 27 passed |
| `rust/xtask/src/release.rs` | Modified: `stale_pin_refs_detects_leftover_literals` derives from fixture (test only, 31 lines) |
| Version files (8) | `rust/Cargo.toml`, `rust/Cargo.lock`, `tools/installer/DroidExtend.iss`, `android/AndroidManifest.xml`, `rust/dx-core/src/version.rs`, `rust/dx-core/tests/stage1_contract.rs`, `rust/dx-device/tests/stage2_contract.rs`, `rust/dx-device/src/apk/tests.rs` |
| `dist/DroidExtend-Setup-3.0.2.exe`, `dist/dx-app-3.0.2.exe`, `dist/DroidExtend.apk` | Final 3.0.2 artifacts (frozen hashes §7.3) |
| `docs/阶段12-修复2.4.9应用内更新失败与3.0.2.md`, `docs/STAGE12_FIX_2_4_9_IN_APP_UPDATE_AND_3_0_2.en.md` | Chinese/English acceptance reports (docs versions backfilled with the release facts in §5.2; `dist/Stage12-AcceptanceReport-{zh,en}.md` are publish-time snapshots) |
| `docs/evidence/stage12/` and `dist/Stage12-Evidence-and-Release.zip` | Evidence (gates, upgrade, upgrade-final, probe, build, release, scripts, verifier-report, index/summary/inventory) and publish-time snapshot ZIP |
| `dist/notes-3.0.2.release.md`; README.md / README.en.md / ADR.md / ADR.en.md / 开发日志.md / CHANGELOG.en.md | Release notes and documentation (3.0.2 sections, ADR-014, §78; release facts backfilled) |

### 1.4 Not included in this stage

- No changes to Rust product code: `dx-app`, `dx-shell`, `dx-core` logic, `dx-input`, `dx-session`, `dx-media` are unchanged; `dx-app-3.0.2.exe` differs from 3.0.1 only in version literals and link layout (functionally identical).
- No APK behavior change: the APK is rebuilt only for 3.0.2 / vc78 (`classes.dex` behavior unchanged).
- The old 2.4.9 exe, `host/update.py` and `host/webui/core.py` are not modified (old versions are frozen; the fix is in the new installer).
- The Rust 3.x GUI in-app update chain is not implemented: `checkUpdate` and `installUpdate` still return `E_UNIMPLEMENTED` (ADR-008 GAP); `linkspeed`, `cursorCheck`, `installUsbDriver` remain gaps.
- Not covered: real UAC uninstall/`/DELETEUSERDATA`, clean-VM fresh install, per-version upgrades from versions other than 2.4.9, the 2.4.9 in-app download step, multi-touch (§6.2).

## 2 Background, Root Cause and Evidence

### 2.1 User report and site

- User report (~18:35 on 2026-12-19): updating from 2.4.9 to 3.0.1 via the in-app updater showed the Inno Setup error box “您必须输入一个带驱动器盘符的完整路径，例如： C:\App 或UNC路径： \\server\share”; the install failed.
- Site: `D:\DroidExtend` held a 2.4.9 install (`DroidExtend.exe` 6,256,700 B, 2026-11-30 20:21:58, PyInstaller onedir, `_internal` contains `python314.dll`; uninstall key `{7C4E1A62-9D3B-4F58-9E21-5B7A0C3D6E14}_is1`: DisplayVersion 2.4.9, App Path `D:\DroidExtend`, Setup Version 6.7.3, Language cn).
- Tail of `D:\DroidExtend\updates\apply_update.log`: `18:34:42 started; waiting for the running app to exit` → `18:34:45 app is gone; running the installer` → `18:35:03 installer exit code 1` → `starting the new build` → `installer removed` → `done`. No installation occurred (`DroidExtend.exe` was still 2.4.9; `logs\boot.log` at 18:35:03 restarted 2.4.9).
- The last successful record in `updates\apply_update.log` before that was 15:20:27 (old Tk-version `host/app.py` path; `DroidExtend.log` mtime 11-27 15:20:27); the webui path (since 2.4.2-beta2) always had this defect.

### 2.2 Root-cause chain (five pieces of evidence)

1. **v2.4.9 source**: `host/webui/core.py` L15–16 `HERE = os.path.dirname(os.path.abspath(__file__)); HOST = os.path.dirname(HERE)`; L827–828 `upd.run_installer(res['path'], install_dir=(os.path.dirname(HOST) if getattr(sys,'frozen',False) else ''), ...)`.
2. **Frozen behavior of the installed 2.4.9 exe**: under PyInstaller 6 onedir, `sys._MEIPASS = D:\DroidExtend\_internal`, and the PYZ top-level module `core` has `__file__ = D:\DroidExtend\_internal\core.py` → `HERE = D:\DroidExtend\_internal`, `HOST = D:\DroidExtend`, `os.path.dirname(HOST) = D:\`. Extracting CArchive/PYZ from `D:\DroidExtend\DroidExtend.exe` and disassembling `core` confirmed the call `upd.run_installer(res['path'], install_dir=os.path.dirname(HOST), delete_installer=True, ...)`.
3. **Old updater**: `host/update.py` generates `apply_update.ps1` running `Start-Process -FilePath <installer> -ArgumentList @('/SILENT','/NORESTART','/DIR=D:\') -Wait -PassThru`; so the 3.0.1 installer received `/SILENT /NORESTART /DIR=D:\`.
4. **Inno Setup 6.7.3 behavior**: `Setup.MainFunc.pas` stores `/DIR=` in `InitDir`; `Setup.WizardForm.pas` writes `ExpandConstIfPrefixed(InitDir)` + `RemoveBackslashUnlessRoot(PathExpand(P))` into `DirEdit`; silent mode calls `WizardForm.ValidateDirEdit` at the start of `Install` (`Setup.MainForm.pas`); `ValidateCustomDirEdit` requires, for non-UNC and root-disallowed paths, length ≥4 and `X:\` form → `D:\` triggers `msgInvalidPath` (the error text in the screenshot) → install aborts with exit code 1. `InitializeWizard` runs after `TMainForm.Create` (`DirEdit` initialization) and before `Install` (`Setup.Start.pas:214-224`), which is the valid fix window.
5. **User's machine log and screenshot**: `apply_update.log` exit code 1 matches the error box in the screenshot.

**Conclusion**: the defect is not in 3.0.1's package contents; it lies in the invalid `/DIR=` passed by the old 2.4.9 updater and Inno Setup's strict validation. The old exe cannot be modified, so the new installer must tolerate it.

## 3 Implementation

### 3.1 Installer hotfix (`tools/installer/DroidExtend.iss` L315–400)

- `NormalizeInstallDir(Path)`: `Trim` → `/` to `\` → strip trailing backslashes (keeping `X:\`).
- `IsUsableInstallDir(Path)`: length ≤240; UNC must be `\\server\share` (`Pos('\', Copy(P,3,...)) > 0`); otherwise first char a letter, `P[2]=':'`, `P[3]='\'`, length ≥4 (so `D:\` is rejected); remaining characters must not contain `/ : * ? " < > |` or control characters.
- `PreviousInstallDir()`: reads `Inno Setup: App Path` from the uninstall key `Software\Microsoft\Windows\CurrentVersion\Uninstall\{7C4E1A62-9D3B-4F58-9E21-5B7A0C3D6E14}_is1` in `HKLM64`, `HKLM32`, `HKCU64`, `HKCU32` order, accepting it only when `IsUsableInstallDir` is true.
- `InitializeWizard()`: reads `WizardForm.DirEdit.Text`; if usable, `Exit`; otherwise uses `PreviousInstallDir()` or `ExpandConstant('{localappdata}\Programs\{#AppName}')`, logs `Log(Format('Ignoring unusable /DIR value "%s"; installing to "%s" instead.', ...))`, and writes `WizardForm.DirEdit.Text`.
- Other upgrade logic is inherited from 3.0.1: `UninstallLogMode=overwrite` (overwrites the old 2.4.9 uninstall log), `[InstallDelete]` clearing old `_internal`/`_runtime`, `PrepareToInstall` taskkill and defensive `settings.json` backup, and `CurStepChanged(ssPostInstall)` restore + old autostart cleanup.
- The header comment explains the 3.0.2 hotfix, affected versions 2.4.2-beta2..2.4.9, and why it must be done in `InitializeWizard`.

### 3.2 Regression tests (`rust/xtask/tests/stage9_packaging.rs`)

New `mod iss_legacy_upgrade_dir` (+84 lines, 3 tests):

- `test_initialize_wizard_recovers_unusable_legacy_dir`: asserts the ISS contains `InitializeWizard`, calls `IsUsableInstallDir`, falls back to `PreviousInstallDir`/default dir, logs `Ignoring unusable /DIR value ...`, and that the usable `DirEdit.Text` branch `Exit`s first (no rewrite);
- `test_dir_validation_matches_inno_install_rules`: builds 19 positive/negative paths from `IsUsableInstallDir` rules and asserts the script matches;
- `test_previous_install_dir_reads_uninstall_registry_key`: asserts `PreviousInstallDir` reads all four registry hives (HKLM64/HKLM32/HKCU64/HKCU32) and validates the value.

Measured: `cargo test -p xtask --offline --test stage9_packaging` → **27 passed / 0 failed** (24 old + 3 new). These are static script assertions, not installer executions; execution coverage comes from the §4.4 probe and the §4.3 real upgrades.

### 3.3 Fixing the xtask test broken by the bump (`rust/xtask/src/release.rs`)

- `stale_pin_refs_detects_leftover_literals` hardcoded `3.0.0`/`76`/`3.0.1`/`77`, while `make_fixture` copies files from the real repository (3.0.2/78 after the bump), so `set_version(fixture, "3.0.1")` only moved versionCode 78→79 and the test's string replacement did not apply.
- It now derives values from the fixture: `read_workspace_version`, `crate::manifest_version_code(root)`, `semver_parts`, `base_code+1`, `bump_version`; no hardcoded current repository version.

### 3.4 Version bump and literals

- `cargo xtask bump patch`: `3.0.1 → 3.0.2`, versionCode `77 → 78`; updated 8 files: `rust/Cargo.toml`, `rust/Cargo.lock` (11 members), `tools/installer/DroidExtend.iss` (`#define AppVer`), `android/AndroidManifest.xml` (versionName + versionCode), `rust/dx-core/src/version.rs` (`parse` and `pre` asserts), `rust/dx-core/tests/stage1_contract.rs`, `rust/dx-device/tests/stage2_contract.rs`, `rust/dx-device/src/apk/tests.rs` (two `ver` calls).
- `cargo xtask verify-version`: `version check: PASS (3.0.2, versionCode 78, 24 literals checked)`; `stale_pin_refs` scan: 0 pinned / 67 historical (historical references are informational only by design).

### 3.5 Build, freeze, and documentation snapshot

- `cargo run --offline -p xtask -- build all` built and froze the final three artifacts at 20:37:17 (see §4.2). Inno Setup output contains timestamps and is not byte-reproducible (rebuilds at 20:10 and 20:27 gave 28,162,908 B / `2534997e…` and `f35a3b02…`), so **the Setup is not rebuilt after freezing**.
- The `README.md` embedded in the frozen installer is the 20:34 repository snapshot (84,714 B / `fef7d648…`), whose Stage 12 section still contains the `RELEASE_FACTS` 占位标记 marker and mentions only the 19:58 first upgrade. Lead decided **not to rebuild the Setup** (freeze hash 6e5b974f… is authoritative for release); repository/docs README, logs and reports are backfilled with complete facts before/after release; the difference is recorded in notes and README known limitations.
- `README.md`/`README.en.md` Stage 12 sections and known limitations; `docs/ADR.md`/`ADR.en.md` add ADR-014 and the Stage 12 implementation record; `开发日志.md`/`CHANGELOG.en.md` add §78; Stage 11 Chinese/English reports get a Stage 12 footnote.

## 4 Verification Results

### 4.1 Gates

Main tree 3.0.2; first run 20:26–20:28 and post-freeze re-run 20:48 (`docs/evidence/stage12/gates/`, `exitcodes.txt`):

| Gate | Result | Log |
|---|---|---|
| `cargo fmt --all -- --check` | exit 0 | `fmt.txt` (0 B) |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | exit 0 | `clippy.txt` (72 B) |
| `cargo xtask build all` | exit 0 (frozen 20:37:17) | `build-all-final.txt` (14,784 B) |
| `cargo test --workspace --all-targets --offline` | exit 0; 31 segments / **1,371 passed / 0 failed / 0 ignored** | `cargo-test.txt` (95,439 B) |
| `cargo xtask check` | exit 0; `Result: PASS - 39 suites; 1371 passed; 0 failed; 0 ignored` | `xtask-check.txt` (99,818 B) |
| `cargo xtask verify-version` | exit 0; `version check: PASS (3.0.2, versionCode 78, 24 literals checked)` | `verify-version.txt` (65 B) |
| `DX_SYSTEM_LANG=en cargo test --workspace --all-targets --offline` | exit 0; 31 segments / 1,371 passed | `en-locale-test.txt` (95,439 B) |

xtask tests total: 87 unit + 27 `stage9_packaging` + 20 `vdd_install_cmd` = 134 (part of the 1,371). The 20:48 re-run did not re-run `build all` (to preserve the freeze hash); its exit code 0 is recorded in the 20:37 run log.

### 4.2 3.0.2 artifacts

| Artifact | Size | SHA256 (lowercase) | Note |
|---|---|---|---|
| `dist/DroidExtend-Setup-3.0.2.exe` | 28,164,666 B | `6e5b974fd0c3ce98cac620ec41a9433dba7d354a8c3b522a34e7c98c1cc14943` | Frozen 20:37:17; Inno Setup 6.7.3; hotfix included |
| `dist/dx-app-3.0.2.exe` | 4,889,600 B | `1e177f74e205aff89d8c79dd6fa97f04a1d4012f18419542f91f182a11e804a7` | `--version` = `DroidExtend 3.0.2 (stage 7: gui-app-integration)` |
| `dist/DroidExtend.apk` | 157,987 B | `e7f0adda7ca33091568348f3150f5f0c6c353fe2c77c05ed5c65b20713c461f3` | versionCode 78 / versionName 3.0.2 / minSdk 21 / targetSdk 34 |
| `dist/notes-3.0.2.release.md` | 24,957 B | `823badd2abfb830bff02ca203bd40509f79860f9bcb45ced7f2419d241197a6b` | Bilingual, 0 placeholders, no beta warning, no checksum heading |

- **APK details**: aapt2 badging confirms versionCode 78 / versionName 3.0.2; apksigner reports v1/v2/v3 true, v3.1/v4 false, 1 signer `CN=DroidExtend` (cert SHA-256 `ab3adb4388901843afc76e19f03772806a0c54ef3f2d3309b3fde54471170072`); JVM tests `InputQueueTest` passed, `TouchAuthTest` 28/28, `TouchMathTest` 15/15.
- **Independent clean-copy APK reproducibility**: in clean copy `D:\probe_test\stage12-repro` (copied excluding `.git`/`target`/`dist`/`docs/evidence`/`tools/tmp`, then copying `tools/sdk`), `cargo run --offline -p xtask -- build apk` (8.0 s) produced 157,987 B / `e7f0adda…c461f3`, identical to main tree; recorded in `build/apk-repro-build.txt`.
- **exe**: byte-identical to the file installed into `D:\DroidExtend\DroidExtend.exe` by the real upgrade (both `1e177f74…`).
- **Setup is not byte-reproducible**: the same `DroidExtend.iss` produced 28,162,910 / 28,162,908 / 28,162,908 / 28,164,666 B at 19:56/20:10/20:27/20:37 with different hashes (timestamps); the 20:37:17 frozen package is authoritative.

### 4.3 Real 2.4.9 → 3.0.2 upgrades (two) and post-upgrade smoke test

Prerequisite: `D:\DroidExtend` (2.4.9, 153 files / 133,002,122 B) was backed up in full to `D:\probe_test\backup-2.4.9`. The install was launched with the old updater's actual arguments: `Start-Process -FilePath <Setup> -ArgumentList @('/SILENT','/NORESTART','/DIR=D:\',('/LOG=...')) -Verb RunAs -PassThru -Wait` (`D:\probe_test\stage12-upgrade\run_final_upgrade.ps1`, PS5.1 UTF-8 BOM); the user clicked “Yes” on UAC.

| Item | First (19:58:25) | Final frozen package (20:40:39–20:40:43) |
|---|---|---|
| Setup | Early build 28,162,910 B / `d799ead9…` | **28,164,666 B / `6e5b974f…`** (frozen 20:37:17) |
| Before | 2.4.9 (backup) | Restored from backup with `robocopy /MIR` to 2.4.9 (153 files, exe `69a1af1c…`, `unins000.dat` 533,399 B `285067fc…`) |
| Exit code / duration | 0 / 20.28 s | 0 / 6.12 s |
| Evidence | `upgrade/` (`run-result.json`, `real-install.log`, `before-*`, `post_upgrade_smoke.py`, `evidence/`) | `upgrade-final/` (`run-result-final.json`, `real-install-final.log`, `before.json`, `after.json`, `upgrade-analysis.json`, `post_upgrade_smoke_final.py`, `evidence/`) |

Both install logs contain: `Setup command line: ... /SILENT /NORESTART /DIR=D:\ ...`, `Administrative install mode: Yes`, `Ignoring unusable /DIR value "D:\"; installing to "D:\DroidExtend" instead.`, `Will overwrite existing uninstall log: D:\DroidExtend\unins000.dat`, `Installation process succeeded.`, `Need to restart Windows? No`.

Measured after the final frozen-package upgrade: `D:\DroidExtend\DroidExtend.exe` 4,889,600 B / `1e177f74…e804a7` (= `dx-app-3.0.2.exe`); `--version` = `DroidExtend 3.0.2 (stage 7: gui-app-integration)`; directory 153→35 files, 133,002,122→103,590,462 B; `_internal` removed; `settings.json` content identical before/after (`settings_equal=true`); `unins000.dat` 533,399→17,961 B (old 2.4.9 uninstall log overwritten: new log has 0 `\*` wildcards, 0 `_internal`, 0 `cursor-profile.json`, 0 `logs`, 1 `LocalAppData`); registry `DisplayVersion=3.0.2`, `App Path=D:\DroidExtend`, `Language=cn`, `Setup Version=6.7.3`, `InstallDate=20261219`; Start Menu 3 shortcuts and public desktop shortcut preserved; no new files at `D:\` root; `updates\` contains only `apply_update.log`.

**Post-upgrade smoke test 9/9** (`post_upgrade_smoke_final.py`, using isolated `--data-dir D:\probe_test\stage12-upgrade\data-smoke`): `--version` 3.0.2; window 0.2 s; logs `DroidExtend v3.0.2 启动`, `webview built`, `tray icon ready`; main screenshot 52,400 B; Settings opened; About page shows `DroidExtend 3.0.2`; `WM_CLOSE` exit 0 / 0.2 s; no leftover processes; 3 screenshots non-blank.

### 4.4 Low-privilege isolated probe (`docs/evidence/stage12/probe/`)

Probes compiled with Inno Setup 6.7.3: `old.iss` (no hotfix, stock validation), `probe.iss` (hotfix code extracted verbatim from real ISS L327–400, `PrivilegesRequired=lowest`, AppId `{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE}`, installed under `D:\probe_test\stage12-probe\`), and `matrix.iss` (19-path rule table). Does not touch `D:\DroidExtend` and needs no UAC.

| Scenario | `/DIR=` | exit | Result |
|---|---|---|---|
| old_rootdir (no hotfix) | `D:\` | **1** | Log `You must enter a full path with drive letter` (reproduces the user's error) |
| probe_rootdir_prev (hotfix, previous registry path present) | `D:\` | **0** | Installed to `D:\probe_test\stage12-probe\prev-install`; `Ignoring unusable /DIR value "D:\"; installing to "D:\probe_test\stage12-probe\prev-install" instead.` |
| probe_rootdir_default (hotfix, no registry key) | `D:\` | **0** | Installed to `%LOCALAPPDATA%\Programs\DroidExtendProbe12`; same log line (directory then cleaned) |
| probe_valid_dir (hotfix) | `D:\probe_test\stage12-probe\explicit` | 0 | Installed to the explicit directory, no `Ignoring` line |
| old_valid_dir (control) | `D:\probe_test\stage12-probe\old-valid` | 0 | Stock Inno accepts a valid `/DIR` |
| matrix | — | 0 | 19/19 decisions match Inno rules (`D:\`/`D:`/`d:\`/`D:/`/`C:\`/relative/`C:relative`/bad chars/`C:\a:b`/empty → false; `D:\dir`, `D:\dir\`, `C:\Program Files\X`, `\\server\share`, `  D:\dir  ` → true) |

Evidence: `probe/README.md`, `results.json`, `logs/*.log`, `compile-*.log`, `run_probe.ps1`; results match the real upgrades in §4.3.

### 4.5 Verification report (`docs/evidence/stage12/verifier-report.md`)

- The originally planned independent verifier agent (stage5-verifier-3) failed repeatedly with upstream quota HTTP 429 between 20:41 and 21:29; the same cause took down the notes/doc agents, so the remaining documentation and verification were done by lead.
- `verifier-report.md` (14,919 B / 129 lines / SHA256 `26934d5c73a36b3e29a6a31df9e9345e493aae03ce714fe1ac8de42f37173a17`) explicitly states **it was executed by lead and is not third-party independent verification**; it lists objectively recomputable facts, items lead executed and re-checked itself, and items without independent re-check.
- Verdict: **PASS within locally verifiable scope (with boundaries)**; before publication BLOCKER 0 / MAJOR 0 / MINOR 2 (doc sync, fixed before publication) / OBS 4 / GAP 2 / UNVERIFIED 3.

## 5 Publishing 3.0.2

### 5.1 Release plan

- **Version**: `3.0.2` (stable, not a prerelease); versionCode 78; `STAGE` constant remains 7 / `gui-app-integration` (historical value).
- **6 assets**: `DroidExtend-Setup-3.0.2.exe` (default), `DroidExtend.apk` (default), `dx-app-3.0.2.exe`, `Stage12-AcceptanceReport-zh.md`, `Stage12-AcceptanceReport-en.md`, `Stage12-Evidence-and-Release.zip`.
- **Release command**: `cargo run --offline -p xtask -- release 3.0.2 --notes dist/notes-3.0.2.release.md --asset dist/dx-app-3.0.2.exe --asset dist/Stage12-AcceptanceReport-zh.md --asset dist/Stage12-AcceptanceReport-en.md --asset dist/Stage12-Evidence-and-Release.zip --branch rust-rewrite` (environment: `GIT_EXE=D:\probe_test\git\cmd\git.exe`, `DX_UPLOAD_PROXY=http://127.0.0.1:7897`); Setup/APK are default assets and must not be repeated via `--asset` (otherwise `资产文件名重复`); notes has no checksum section and `release` appends the Chinese “### 校验” table at the end.
- **Retained**: installers, branches and tags for 2.4.9, 3.0.0 and 3.0.1 remain.

### 5.2 Release facts (backfilled)

- **Release**: published as stable (not a prerelease, no beta warning) by `cargo xtask release` on 2026-12-19 21:52:35 +08: GitHub Release [`v3.0.2`](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.2), release id `489128311`, name `DroidExtend 3.0.2`, `prerelease=false`, `draft=false`, `published_at` `2026-12-19T13:52:35Z` = 2026-12-19 21:52:35 +08; after publication `/releases/latest` returns `v3.0.2` (`v2.4.9`, `v3.0.0` and `v3.0.1` are kept for rollback and are no longer `latest`).
- **Commit and tag**: release commit `de34e9aa68930fbea0579246f1c811a9a52967fa` (short `de34e9a`, title 「DroidExtend 3.0.2 — 阶段 12 hotfix：修复 2.4.9 应用内更新失败（`/DIR=D:\`）」; parent `893f2e9`), pushed to `rust-rewrite`; annotated tag `v3.0.2` (local tag object `dfa4e8a5ffbc5e66da0c88de5a6867dbf8f4e4fe` -> `de34e9a`; GitHub API tag object `5df2c3c187d1cf80152fecc9fda2d613c25bbdf9`, tagger `Void_Blank`, 2026-12-19T13:52:28Z -> `de34e9a`).
- **6 assets** (GitHub API size and sha256 digest match the local SHA-256 one by one): `DroidExtend-Setup-3.0.2.exe` 28,164,666 B / `6e5b974fd0c3ce98cac620ec41a9433dba7d354a8c3b522a34e7c98c1cc14943`; `DroidExtend.apk` 157,987 B / `e7f0adda7ca33091568348f3150f5f0c6c353fe2c77c05ed5c65b20713c461f3`; `dx-app-3.0.2.exe` 4,889,600 B / `1e177f74e205aff89d8c79dd6fa97f04a1d4012f18419542f91f182a11e804a7`; `Stage12-AcceptanceReport-zh.md` 34,050 B / `d15c968801dce92fca1c097a865e5d2d21b80ab31999fe23096213ac56cb77ea`; `Stage12-AcceptanceReport-en.md` 35,858 B / `7a1779d53f52597564b4c68cb57120eb5af768c44bff640941866a2fba8c1415`; `Stage12-Evidence-and-Release.zip` 1,309,913 B / `5b1d4686cfd5b7146055d97a475798f959ecedf21d7ea27126c2f19c3fb5266b`.
- **Release body**: 21,275 characters, with the Chinese 「### 校验」 table for the 6 assets appended automatically by `release`; each size and SHA-256 matches local and the GitHub API.
- **CI**: `Rust CI` run [`50495409668`](https://github.com/Blank2007/DroidExtend/actions/runs/50495409668) (2026-12-19 21:52:27–21:56:26 +08) **success** on release commit `de34e9a`.
- **Backfill scope**: this section, `docs/evidence/stage12/release/{README.md,release-record.md}`, `docs/evidence/stage12/verifier-report.md` §8, README / README.en, ADR-014, dev log §78.3 and CHANGELOG §78.3. Published `dist/` snapshots (`dist/Stage12-*`, the ZIP and `dist/notes-3.0.2.release.md`) are not rewritten; the pre-release ZIP and index remain snapshots.

## 6 Remaining Items and Boundaries

### 6.1 Stage 11 carry-over mapping

| Item | Stage 12 status |
|---|---|
| Stage 11 MINOR/GAP/UNVERIFIED | Stage 11 closed MINOR-1..6, GAP-1/3/4, UNVERIFIED-2; GAP-2 (real UAC upgrade/uninstall), GAP-5 (independent rebuild of final Setup/exe copy) and UNVERIFIED-3 carry over; Stage 12 closed the “real UAC upgrade” part via a real 2.4.9→3.0.2 upgrade, but did not exercise real uninstall or fresh install, and no independent verifier re-checked; the rest stays open |
| User report (2.4.9→3.0.1 update failure) | **Fixed and verified with the final frozen package** |
| `构建手机端 APK.bat`, xtask build/release chain | Carried over from Stage 11; Stage 12 used `cargo xtask bump`/`build all`/`release`; no change to xtask main flow |

### 6.2 Known limitations and observations

- **Inno Setup output is not byte-reproducible**: the release hash is for the final frozen package (`6e5b974f…`); a rebuilt package cannot be used to check it.
- **Real UAC coverage**: what was actually exercised is “installed 2.4.9 + user clicked UAC + `/SILENT /NORESTART /DIR=D:\` full upgrade”; the 2.4.9 GUI click-to-download/verify/receipt loop was not re-run; fresh install (no registry), real uninstall with `/DELETEUSERDATA`, 3.0.0/3.0.1→3.0.2 upgrades, and other installer languages were not exercised.
- **README snapshot inside frozen Setup**: the 20:34 `README.md` (84,714 B) still contains `RELEASE_FACTS` 占位标记 and mentions only the 19:58 first upgrade; repository/docs were backfilled, the Setup was not rebuilt.
- **Rust GUI in-app update chain still unimplemented**: `checkUpdate`/`installUpdate` remain `E_UNIMPLEMENTED`; `linkspeed`/`cursorCheck`/`installUsbDriver` etc. (5 entry points) remain gaps.
- **Carried-over boundaries**: complete Rust crates license list still missing; multi-touch and lock-screen/incoming-call interruption not tested on real device; Win32 `SendInput` failure branches covered only by source and unit tests; `STAGE` still 7; first tap after reopening the touch channel is consumed by reconnect.
- **Observations**: the new `stage9_packaging` tests are static script assertions and a rule table; execution coverage relies on the probe and real upgrades; `D:\DroidExtend` currently holds the 3.0.2 install, and a full 2.4.9 backup is at `D:\probe_test\backup-2.4.9`.

### 6.3 Verification boundary

- There was **no** third-party independent verification in this stage (independent verifier agent returned 429). Both `verifier-report.md` and this report state clearly that verification was lead re-verification; post-publication, a third party or the user is encouraged to re-check the installer and upgrade path in a clean desktop environment.
- The real upgrades were executed by lead with the user clicking UAC; raw logs/JSON/screenshots and the current state of `D:\DroidExtend` are recomputable.

## 7 Evidence and Reproduction

### 7.1 Evidence directories

- `docs/evidence/stage12/gates/`: `run_gates.py`, `run_gates_final.py`, `exitcodes.txt`, `fmt.txt`, `clippy.txt`, `cargo-test.txt`, `xtask-check.txt`, `verify-version.txt`, `en-locale-test.txt`, `build-all.txt`, `build-all-final.txt`.
- `docs/evidence/stage12/build/`: `artifact-hashes.txt`, `artifact-files.txt`, `apk-badging.txt`, `apk-repro-build.txt`, `apksigner.txt`, `exe-version.txt`, `build-all-final.txt`.
- `docs/evidence/stage12/probe/`: `README.md`, `results.json`, `old.iss`/`probe.iss`/`matrix.iss`, `hotfix.inc`, `run_probe.ps1`, `logs/`, `compile-*.log`.
- `docs/evidence/stage12/upgrade/`: logs, before/after snapshots and smoke evidence of the first (19:58) upgrade.
- `docs/evidence/stage12/upgrade-final/`: `run-result-final.json`, `real-install-final.log`, `before.json`, `after.json`, `upgrade-analysis.json`, `post_upgrade_smoke_final.py`, `evidence/` (3 screenshots, `post-upgrade-smoke.json`, `installed-smoke.log`), etc. for the final frozen-package (20:40) upgrade.
- `docs/evidence/stage12/verifier-report.md`, `docs/evidence/stage12/release/` (`README.md` plus the post-release `release-record.md`; the latter is not in the ZIP snapshot), `docs/evidence/stage12/scripts/`, `EVIDENCE-INDEX.md`, `INVENTORY.txt`, `SUMMARY.md`, `MANIFEST.sha256` (inside the archive; the index/inventory/ZIP are pre-release snapshots and are not rewritten).

### 7.2 Reproduction commands

```powershell
# 0) Working directory
Set-Location 'D:\dsh projects\droid-extend'

# 1) Version and tests
cargo run --offline -p xtask -- verify-version
Set-Location rust; cargo test -p xtask --offline --test stage9_packaging   # 27 passed
cargo test --workspace --all-targets --offline                            # 31 segments / 1371 passed
cargo run --offline -p xtask -- check                                     # PASS 39 suites / 1371 passed
Set-Location ..

# 2) Artifact hashes (do NOT rebuild Setup; it would change the freeze hash)
Get-FileHash -Algorithm SHA256 dist\DroidExtend-Setup-3.0.2.exe, dist\dx-app-3.0.2.exe, dist\DroidExtend.apk

# 3) Probe (under D:\probe_test\stage12-probe; low privilege, separate AppId)
powershell -NoProfile -ExecutionPolicy Bypass -File docs\evidence\stage12\probe\run_probe.ps1

# 4) Re-run the real upgrade (needs 2.4.9 installed + user clicks UAC; overwrites D:\DroidExtend)
#    First restore D:\DroidExtend (backup at D:\probe_test\backup-2.4.9), then:
#    powershell -NoProfile -ExecutionPolicy Bypass -File D:\probe_test\stage12-upgrade\run_final_upgrade.ps1
```

### 7.3 Frozen hashes

| File | Bytes | SHA256 |
|---|---|---|
| `dist/DroidExtend-Setup-3.0.2.exe` | 28,164,666 | `6e5b974fd0c3ce98cac620ec41a9433dba7d354a8c3b522a34e7c98c1cc14943` |
| `dist/dx-app-3.0.2.exe` | 4,889,600 | `1e177f74e205aff89d8c79dd6fa97f04a1d4012f18419542f91f182a11e804a7` |
| `dist/DroidExtend.apk` | 157,987 | `e7f0adda7ca33091568348f3150f5f0c6c353fe2c77c05ed5c65b20713c461f3` |
| `dist/notes-3.0.2.release.md` | 24,957 | `823badd2abfb830bff02ca203bd40509f79860f9bcb45ced7f2419d241197a6b` |
| `docs/evidence/stage12/verifier-report.md` (pre-publication) | 14,919 | `26934d5c73a36b3e29a6a31df9e9345e493aae03ce714fe1ac8de42f37173a17` |

Final hashes of release assets are governed by §5.2 and the release page checksum table; `dist/Stage12-AcceptanceReport-{zh,en}.md` and the ZIP are publish-time snapshots and not listed here.

## 8 Conclusion and Follow-up

- The blocking defect of Stage 12 (2.4.9→3.0.1 in-app update reporting InvalidPath) has a confirmed root cause; the hotfix is in place and verified by static tests, a 19-path rule table, a 6-scenario low-privilege probe, two real 2.4.9→3.0.2 upgrades (including the final frozen package), and a 9/9 post-upgrade smoke test; all gates are green.
- Boundaries: **no third-party independent verification** (agent 429); real uninstall/fresh install/2.4.9 GUI download loop not exercised; the README inside the frozen Setup is the 20:34 snapshot; the Rust 3.x in-app update chain remains a gap.
- Follow-up: 3.0.2 is published (release facts in §5.2; `latest=v3.0.2`, CI success); if the user needs it, re-check fresh install/uninstall/3.0.1→3.0.2 and a third-party review in a clean environment; `dx-update` chain, install receipts, and real uninstall drills remain for later stages.
