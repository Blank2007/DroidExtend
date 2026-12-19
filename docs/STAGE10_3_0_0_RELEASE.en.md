# Stage 10 Acceptance Report — 3.0.0 Release (Rust GUI as the Default Host)

> - **Task**: Stage 10 / ADR-009 — make the Rust GUI (`dx-app gui`, WebView2) the default desktop host for the **3.0.0** stable release and remove the Python runtime and legacy build chain from the product.
> - **Tree**: main tree `D:\dsh projects\droid-extend`, branch `rust-rewrite`, HEAD `26d8cf6` (`Merge branch 'stage10-release' into rust-rewrite`; feature commit `d35fb54`, 2026-12-19 06:33:45). The 3.0.0 version bump and documentation backfill are **21 tracked modified files** (`git diff --stat`: 21 files changed, 567 insertions(+), 467 deletions(-), observed 07:24) plus **3 untracked paths** (`docs/evidence/stage10/`, the Chinese report, this English report), uncommitted. Version `3.0.0`; Android client `versionCode 76`.
> - **Date**: 2026-12-19. Author: stage6-doc-en. Companion: `docs/阶段10-3.0.0正式版与Python移除.md` (Chinese, facts base).
> - **Reference documents**: `tools/tmp/stage10-recon/plan.md` (reconnaissance, 05:54–06:08), `docs/STAGE9_BUILD_AND_UPGRADE.en.md` (report style), `docs/evidence/stage7/gui/report.json` (Stage 7 real-window regression baseline), `docs/ADR.md` ADR-009.
> - **Status**: final report — **post-release backfilled final text** (release facts backfilled 2026-12-19 07:52 after `v3.0.0` was published at 07:48:42 +08; earlier facts backfilled 07:27–07:32; final archive rebuilt 2026-12-19 07:45 (after the notes 5/5→7/7 fix and with `SUMMARY.md`/`INVENTORY.txt`); exact file count/size/SHA-256 of `EVIDENCE-INDEX.md` and `Stage10-Evidence-and-Release.zip` are in the release checksum table and `EVIDENCE-INDEX.md`). **Published `dist/` copies and the ZIP are release-time snapshots; this `docs/` file is the post-release backfilled final text.** Every number below was read from logs, files, GitHub API responses or the verifier report; release facts in §7.5 come from GitHub API queries and `tools/release.py` output after publication (the published copies of this report and of the ZIP keep the pre-release text: English report 77,542 B / SHA-256 `C258C763…52E92`). The backfill record is in §14; this report contains no raw placeholder markers.

## 1. Goals and scope

### 1.1 Stage goal

- Ship **DroidExtend 3.0.0** as a Windows host whose default desktop entry point is the **Rust GUI host** (`dx-app` built with tao + wry/WebView2), replacing the Python/pywebview `DroidExtend.exe` that every previous release shipped.
- Remove the Python runtime (`DroidExtend.exe` PyInstaller one-dir with `_internal/`) and the legacy Python build chain from the installed product and from the tracked tree, so the shipped host has **no Python dependency**.
- Keep the old **2.4.9** installer, old branches and old tags available for rollback; the 3.0.0 installer is the first stable release that installs the Rust host under the name `DroidExtend.exe`.

### 1.2 In scope for Stage 10

1. Switch the default host to the Rust GUI: `dx-app gui` entry, installer packaging, shortcuts, uninstall/run entries, autostart, launcher batch file, and implicit GUI detection when the binary is named `DroidExtend.exe`.
2. Installer and upgrade path: package `dist/dx-app-<ver>.exe` as `DestName: DroidExtend.exe`, remove `_internal`, add `gui` parameters, replace the old uninstall undo log on upgrade (`UninstallLogMode=overwrite`), delete legacy `_internal`/`_runtime` via `[InstallDelete]`, keep a defensive `settings.json` backup/restore, clear legacy autostart entries, keep user data by default on uninstall.
3. Move the web frontend assets from `host/webui/web` to `rust/dx-shell/web` (compile-time embedded by `assets.rs`) so `host/` can be reduced to `host/version.py` only.
4. Release/build chain: `release.py build_exe()` builds the Rust GUI with `cargo build -p dx-app --release --offline` and stages `dist/dx-app-<ver>.exe`; `auto_release.verify_products()` checks the installer, APK and the Rust exe.
5. Remove the Python runtime and legacy chain: `host/**` except `host/version.py`, root `DroidExtend.exe`/`_internal`, `tools/pybuild/**`, `tools/bench/**`, 40 legacy `tools/*.py`, 12 legacy-host Python tests, CI Python steps; update `xtask` inputs/`check_versions` (25 version literals), `tests/rust.yml`, third-party notices, launcher `.bat`.
6. Re-run the real-window regression (`s10-dev`) and a no-phone GUI-only smoke plus a 40-minute GUI stability window on the 3.0.0 release build (the real-device mirror smoke is blocked: the tablet is `RUNNING_LOCKED`); independent verification; publish 3.0.0.

### 1.3 Out of scope / unchanged

- GUI feature set: the five acts `checkUpdate`, `installUpdate`, `linkspeed`, `cursorCheck`, `installUsbDriver` remain unimplemented in the Rust host (`gui.rs:2513–2517` return `ActReply::Unimplemented`; the frontend displays 「当前宿主不支持这项功能…」 rather than failing silently).
- Remaining Python tooling is a recorded **GAP** (§4.2): `host/version.py` (version source), `tools/release.py` and `tools/auto_release.py` (release chain), `android/build.py` and `android/make_icon.py` (APK build), plus residual PowerShell/BAT/C#/SDK assets under `tools/`.
- Virtual display (VDD) install/uninstall, UAC-elevated install/upgrade/uninstall runs, two-finger touch, post-lock-screen unlock tap, `dx-update`/receipt flow, live CI runner, Rust crate licence audit — see §10 UNVERIFIED.

### 1.4 Deliverables

| Area | Where |
| --- | --- |
| S10 branch and merge | `stage10` commit `d35fb54`, merged into main tree at `26d8cf6` |
| Default host / entry | `rust/dx-app/src/cli.rs` (`run_os`, implicit GUI branch), `rust/dx-app/src/cli/gui.rs` (`implicit_gui_tokens_os`, `autostart_command`, `autostart_needs_rewrite`) |
| Installer | `tools/installer/DroidExtend.iss` |
| Web assets | `rust/dx-shell/web/{index.html,app.js,style.css,assets/*}`, `rust/dx-shell/src/assets.rs` |
| Build/release chain | `tools/release.py`, `tools/auto_release.py`, `rust/xtask/src/main.rs`, `.github/workflows/rust.yml`, `.github/workflows/ci.yml` |
| Launcher / notices | `启动 DroidExtend.bat`, `第三方组件许可.txt`, `README.md`, `README.en.md`, `CHANGELOG.en.md`, `NOTICE` |
| Evidence | `docs/evidence/stage10/` (see §8) |

### 1.5 Stage 10 DoD checklist

| Goal / exit condition (ADR-009 Stage 10, lead brief) | Status | Evidence / note |
| --- | --- | --- |
| Rust GUI becomes the default host: `dx-app gui` is the official entry, `DroidExtend.exe` with no args or GUI-only options implies `gui` | Done (code) | `implicit_gui_tokens_os` dispatch in `cli.rs`; `gui.rs` `implicit_gui_only_for_installed_exe_name_and_gui_options` and 3 more unit tests (§2, §6.2) |
| Installer, shortcuts, autostart and upgrade path use `DroidExtend.exe gui` | Done (code + installer built) | `DroidExtend.iss` `[Files]`/`[Icons]`/`[Run]`/`[Code]`; `sync_autostart` rewrites legacy entries (§2.2, §3); installer `DroidExtend-Setup-3.0.0.exe` 28,161,677 B (§7.3) |
| Frontend assets ship with the Rust host, byte-identical | Done | 5 `R100` renames `host/webui/web/*` → `rust/dx-shell/web/*`; `assets.rs` paths updated (§4.3) |
| Python runtime and legacy build chain removed from the product | Done (runtime) / Partial (tooling) | `d35fb54` 121 files, +308/−48,649; retained list in §4.2 |
| Build/release scripts adapted to the Rust exe | Done (code) | `release.py` `build_exe` builds `dx-app --release`; `auto_release.py` `verify_products` checks `dx-app-<ver>.exe` (§4.2) |
| Version bump to `3.0.0` / `versionCode 76`, version literals consistent | Done (uncommitted) | 20 uncommitted files (§7.4); `xtask verify-version` PASS 25 literals (§6.1) |
| Full gates (fmt / clippy / cargo test / xtask / Python tests) | Done | fmt/clippy/cargo test/xtask-check/verify-version/Python tests all exit 0; 1,265 Rust tests, 44 Python tests (§6.1) |
| Build real APK / EXE / installer and record hashes | Done (local) | Assets built and hashed (§7.3): `dx-app-3.0.0.exe` 4,880,896 B `C384A023…DB77`; `DroidExtend-Setup-3.0.0.exe` 28,161,677 B `E659456F…8C5F` (rebuilt 07:13:43 after the MAJOR-1 fix); `DroidExtend.apk` 162,083 B `40AE4E42…FC1D`; all uploaded in the `v3.0.0` release and API-verified (§7.5) |
| Real-device smoke and 40-minute stability | No-phone GUI-only smoke **PASS 38/38** + 40-minute GUI stability **PASS**; real-device mirror BLOCKED | Smoke (38/38 after reclassifying the two Phase-B checks as the expected old-APK update modal, §7.1) and 40-minute GUI stability 06:55:52→07:35:56 (80 samples, 7/7 light interactions, RSS mean 24.76 MB / peak 25.05 MB, no crash, §7.2) on the release exe with isolated `--data-dir`; tablet `d1de99c4` is `RUNNING_LOCKED`, so real-device streaming is UNVERIFIED-2 |
| Real 2.4.9 upgrade / uninstall / settings-preservation drill | **UNVERIFIED** (synthetic fixture PASS) | Upgrade undo-log mechanism verified with the low-privilege fixture `docs/evidence/stage10/upgrade-fixture/` (§3.2); real UAC upgrade not executed (U1) |
| Independent verifier review | **PASS (limited boundary)** | `docs/evidence/stage10/verifier-report.md` (independent verifier `stage10-verifier`, 06:40–07:38; report 40,470 B / 197 lines / `2327DEAD…63AB`): PASS in the local / no-phone GUI-only / synthetic-fixture boundary; BLOCKER 0, no open MAJOR; MAJOR-1 closed (Inno 6.7.3 source + fixture + rebuilt installer hash); MINOR-1 open — `sync_autostart` global side effect, known limitation; MINOR-2 closed after the 07:38 index rebuild; MINOR-3 document reconciliation passed (§5.5, §9, §11.2) |
| 3.0.0 publication (tag / Release / 6 assets / CI) | Done (release published; CI red on locale-dependent tests) | Published 2026-12-19 07:48:42 +08 by `tools/release.py`: release commit `68d2fa0` (`68d2fa0091d90679fc5ad2219fe6647dec982390`), annotated tag `v3.0.0` (tag object `0cb4aa4b…` → `68d2fa0`), Release id 488608897 at https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0 (`prerelease=false`, `draft=false`, published 2026-12-18T23:48:17Z), `latest` = `v3.0.0` (`v2.4.9` retained, not latest), 6 assets with API size/digest matching local SHA-256; CI `Rust CI` run 50413151114 on `68d2fa0` completed with **`conclusion=failure`** — 3 locale-dependent `stage7_cli` tests assumed a Chinese default UI on the English hosted runner (§7.5, §11.3 F8) |

## 2. Default host and entry strategy

### 2.1 Two entry paths after 3.0.0

- **Installed binary**: the installer stages `dist/dx-app-3.0.0.exe` as `{app}\DroidExtend.exe` and all installer-created launches pass `gui` explicitly: Start-menu and desktop shortcuts (`Parameters: "gui"`), the `[Run]` post-install launch (`Parameters: "gui"`), and the autostart task/registry command.
- **Implicit GUI**: if the process executable is named `DroidExtend.exe` (case-insensitive) and the command line carries nothing but GUI options or is empty, `dx-app` behaves as `DroidExtend.exe gui ...` (`implicit_gui_tokens_os`, `cli.rs:790`, `gui.rs:2933–2950`). This covers double-clicking the exe in the install folder or a stale shortcut created without parameters.
- **Explicit `dx-app` name**: a binary named `dx-app.exe` (as staged under `dist/`) keeps the old stage-1 startup path when called without arguments; tests and CLI users are unaffected because the test binaries are not named `DroidExtend.exe`.
- **Options that keep GUI** with implicit or explicit entry: empty arguments, `--minimized`, `--stream`, `--data-dir=<DIR>` (unit tests at `gui.rs:3141–3179` cover empty, flags, `--minimized --stream`, `--data-dir=...`).
- **Options that do not trigger implicit GUI**: `gui` (already explicit), `--fix-display` (has its own top-level scan before the implicit check), `--help`, `--version`, a bare `--data-dir` without value (usage error). These continue to follow their original paths.

### 2.2 Autostart command and legacy rewrite

- `autostart_command(exe, key)` now always includes `gui`: `"{exe}" gui` when no extra flags, `"{exe}" gui {key}` otherwise (`gui.rs:1501–1507`).
- `sync_autostart()` (`gui.rs:788–820`) schedules `schtasks` with the new command and only skips writing when `auto_extra` matches **and** the existing entry already contains `gui` (`autostart_needs_rewrite`, `gui.rs:1519–1544`).
- Legacy entries left by 2.4.9/beta installs — the scheduled task `DroidExtend` and the HKCU `Run` value `DroidExtend` without `gui` — are detected by querying `schtasks /Query /TN DroidExtend /FO LIST /V` and `reg query HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v DroidExtend`, and rewritten on the first sync.
- `autostart_output_has_gui()` scans the console output ASCII-case-insensitively for ` gui` so Chinese OEM code pages do not break the check (`gui.rs:1512–1514`); unit tests cover both command formats and the old task/registry text (`gui.rs:3114–3132`).
- The installer `[Code]` also removes legacy autostart entries on upgrade (see §3.2).

### 2.3 Why this entry design

- Before Stage 10 the installed `DroidExtend.exe` was the Python host; after 3.0.0 the same filename is the Rust binary. Any launcher that kept calling it without arguments would silently hit the stage-1 startup path (log only, no window). Passing `gui` everywhere **and** treating `DroidExtend.exe` with GUI options as implicit GUI closes both the fresh-install and the in-place-upgrade paths (old shortcuts, HKCU Run, scheduled task).
- The implicit rule is deliberately keyed to the **filename** `DroidExtend.exe`, not to a renamed `dx-app.exe`, so the existing stage-1 CLI contract tests (which run test binaries with other names) are unchanged.

## 3. Installer, upgrade and data preservation

### 3.1 Installer packaging changes (`tools/installer/DroidExtend.iss`)

| Item | Before (beta.x / 2.4.9) | After (3.0.0) |
| --- | --- | --- |
| `#define AppVer` | `3.0.0-beta.x` | `3.0.0` (`iss:35`) |
| Host binary source | `DroidExtend.exe` (PyInstaller) + `_internal\*` | `Source: "{#P}\dist\dx-app-{#AppVer}.exe"; DestDir: "{app}"; DestName: "DroidExtend.exe"` (`iss:164`) |
| `_internal` tree | packed | removed — no `_internal` row; `[InstallDelete]` deletes legacy `{app}\_internal` and `{app}\_runtime` on upgrade (`iss:213–225`) |
| Uninstall undo log on upgrade | old 2.4.9 undo log appended → later uninstall would run 2.4.9 `[UninstallDelete]` | `UninstallLogMode=overwrite` (`iss:71`) discards the old undo log; only this version's uninstall policy runs |
| Shortcuts | `{group}` and `{autodesktop}` without parameters | `Parameters: "gui"` on both Start-menu entries and the desktop shortcut (`iss:200–208`) |
| `[Run]` post-install | plain exe | `Parameters: "gui"` for cn and en descriptions (`iss:211–212`) |
| Data on uninstall | historic releases deleted `{app}\*` | user data kept by default (`[UninstallDelete]`, `iss:243–255`); `/DELETEUSERDATA` deletes it (`RemoveUserDataFiles`, `iss:365–423`) |
| Virtual display driver | — | never uninstalled by the app uninstaller (already documented in `cn.ConfirmUninstall`/`en.ConfirmUninstall`, `iss:125,153`) |

- The file list keeps the sidecars the Rust host expects next to the exe: `tools\ffmpeg\bin\ffmpeg.exe`, `tools\native\DroidCapture.exe`, `tools\platform-tools\{adb.exe,AdbWinApi.dll,AdbWinUsbApi.dll}`, `tools\vdd_install.ps1`, `tools\vdd_install_cmd.bat`, `tools\vdd_signer.cer`, `tools\vdd_uninstall.ps1`, `tools\vdd\**`, `dist\DroidExtend.apk`, `assets\donate\*`, `DroidExtend.ico`, `README.md`, `第三方组件许可.txt`, `LICENSE` (`iss:162–198` region).
- No Python runtime, no `_internal` directory and no WebView2 loader DLL are installed; WebView2 Runtime is a system prerequisite (Windows 11 ships it).

### 3.2 Upgrade, settings preservation and legacy autostart cleanup

- **Upgrade semantics (verifier MAJOR-1, fixed)**: Inno Setup does **not** run the old uninstaller during an in-place upgrade; by default it appends the old uninstaller's undo log (`unins000.dat`) to its own, so a later uninstall of 3.0.0 would execute 2.4.9's `[UninstallDelete]` entries (`{app}\*`, `{app}\settings.json`, `%LOCALAPPDATA%\DroidExtend`) and wipe user data. `DroidExtend.iss:71` now sets `UninstallLogMode=overwrite` so the old log is replaced (same `unins000` file, no orphan log) and only this version's uninstall policy runs; `[InstallDelete]` (`iss:213–225`) removes the legacy `{app}\_internal` Python runtime and `{app}\_runtime` cache during upgrade. The `PrepareToInstall` comment (`iss:321–325`) now describes this real mechanism.
- **Settings backup/restore (defensive only)** (`[Code]`, `iss:315–332`, `iss:349–351`): before files are copied the installer copies `{app}\settings.json` to `{tmp}\DroidExtend-settings-backup.json` (`SettingsBackupAvailable := CopyFile(...)`, `iss:329–330`) and restores it after installation only if the new file went missing (`if SettingsBackupAvailable and (not FileExists(SettingsPath)) then CopyFile(...)`, `iss:350–351`). It is a fallback, not the primary preservation mechanism — settings survive because `{app}\settings.json` is not overwritten and the undo log is replaced.
- **Process shutdown**: the installer `[Code]` terminates a running `DroidExtend.exe` tree before copying files (carried over from Stage 9).
- **Legacy autostart entries**: upgrade removes the pre-3.0 task/registry entries that lack `gui`; the running GUI's `sync_autostart` re-creates a correct entry with `gui` when the user has autostart enabled (§2.2).
- **Data location**: the Rust host resolves its default data directory to the application directory (or `%DROIDEXTEND_HOME%` when set and writable), matching where legacy installs kept `settings.json` next to the exe; legacy data migration remains available through the existing `dx-core` paths/migration logic and the `--migrate-old-data` CLI option.
- **Uninstall**: default keeps `settings.json`, logs, update cache and VDD (`[UninstallDelete]`, `iss:243–255`); `/DELETEUSERDATA` removes `settings.json`, `settings.json.bak`, `settings.json.corrupt-*`, logs, caches and leftover files except `github.token` (`RemoveUserDataFiles`, `iss:365–423`).
- **Upgrade fixture evidence** (`docs/evidence/stage10/upgrade-fixture/`): a low-privilege (`PrivilegesRequired=lowest`, no UAC) synthetic fixture using the same AppId for `old.iss` (installs `DroidExtend.exe` + `_internal\python314.dll`; `[UninstallDelete]` lists `{app}\settings.json` and `{app}\*`), `new.iss` (`UninstallLogMode=overwrite` + `[InstallDelete] {app}\_internal`) and `ctrl.iss` (same without `overwrite`), driven by `run_fixture.py`; `install1.log`, `install2.log`, `uninstall.log` archived. Result: with `overwrite`, upgrade removes `_internal`, keeps `settings.json`, and uninstall keeps `settings.json`, `DroidExtend.log` and `data_dir.txt` while removing `DroidExtend.exe`; the no-overwrite control appends the old undo log and its uninstall deletes `settings.json`. Real elevated install/upgrade remains UNVERIFIED (U1).

### 3.3 What is verified vs unverified for install/upgrade

- **Verified statically / by staging / synthetic fixture**: installer script review; staging-directory layout; old `settings.json` migration tests; the low-privilege upgrade fixture above (overwrite keeps settings and removes `_internal`; control loses settings); no-Python inventory and process checks (§4, §6).
- **UNVERIFIED (needs UAC / real elevation)**: a real interactive install of `DroidExtend-Setup-3.0.0.exe`, in-place upgrade from 2.4.9 or beta.8/beta.10, uninstall with and without `/DELETEUSERDATA`, and preservation of `settings.json` through a real 2.4.9 → 3.0.0 upgrade. The build session ran at Medium integrity (Administrators deny-only), so `PrivilegesRequired=admin` setup could not be executed automatically. These remain UNVERIFIED-1 in §10.

## 4. Python runtime removal and residual GAP

### 4.1 Removed

| Path | Content removed |
| --- | --- |
| `host/**` (except `host/version.py`) | 37 files: 30 top-level `host/*.py` modules (GUI loop, settings, tray, update, WebUI bridge) and 7 `host/webui/*.py` modules |
| `host/webui/web/**` | moved to `rust/dx-shell/web/` (not deleted — see §4.3) |
| root `DroidExtend.exe`, `_internal/**` | PyInstaller one-dir runtime; no longer produced, packed or released |
| `tools/pybuild/**` | `DroidExtend.spec` and PyInstaller build helper |
| `tools/bench/**` | 15 Python benchmark scripts |
| 40 legacy `tools/*.py` | build, licence, icon, probe, e2e and provision scripts (incl. `edit_license.py`, `make_icon.py`; `release.py`/`auto_release.py` retained) |
| 12 legacy-host Python tests | Python unit tests that imported `host.*` |
| `.github/workflows/ci.yml` Python steps | `setup-python`, `compileall`, `unittest` (3 steps, −15 lines); Android job and version job retained |
| **Total** | **104 files deleted** in `d35fb54` (`121 files changed, 308 insertions(+), 48649 deletions(-)`, plus 5 `R100` renames of frontend assets) |

- After removal the tracked Python footprint is limited to the residual GAP in §4.2. In the working tree the only `*.py` files outside `rust/target`, `tools/sdk`, `tools/tmp` and `__pycache__` are: `host/version.py`, `tools/release.py`, `tools/auto_release.py`, `android/build.py`, `android/make_icon.py`, and the three remaining Python test modules plus `tests/__init__.py` (`tests/test_release_notes.py` 3,708 B, `tests/test_stage9_packaging.py` 6,146 B, `tests/test_vdd_install_cmd.py` 31,070 B).
- The installed product contains **no Python interpreter and no Python files**; the only Python usage is on the maintainer side for building/releasing and version pins.

### 4.2 Residual Python GAP (recorded, not hidden)

| File | Role | Why kept |
| --- | --- | --- |
| `host/version.py` (1,956 B) | single version source read by the release scripts and `xtask` pins | removing it requires repointing `release.py`, `auto_release.py` and `xtask` version checks to `rust/Cargo.toml`; deferred to a follow-up |
| `tools/release.py` (22,619 B) | stable release: version write, build, commit/tag/push, GitHub release upload, verification | the only working stable-release chain for 3.0.0; a Rust-native upload is Stage 9 GAP |
| `tools/auto_release.py` (19,248 B) | beta bump/gates/verify chain and `verify_products` preflight | used for beta releases and by the 3.0.0 release preflight |
| `android/build.py` (12,238 B) | APK build (aapt2/javac/d8/zipalign/apksigner) | only APK build implementation; `xtask build apk` wraps it |
| `android/make_icon.py` (7,251 B) | icon generation | developer tool, not shipped |
| `tools/*.ps1`, `*.bat`, `*.cs`, `tools/sdk/**`, `tools/ffmpeg/**`, `tools/platform-tools/**`, `tools/vdd/**`, `tools/native/**` | VDD install scripts, SDK, frozen sidecars | explicitly retained by ADR-009 (driver scripts, frozen sidecars, adb) |

- GAP statement: ADR-009's original target that `xtask` natively replaces `release.py`/`android/build.py`/`provision2.py` is **not fully met** in 3.0.0. `xtask` supports `version`, `verify-version`, `hash`, `build-info`, `build <apk|exe|installer|all> [--dry-run]`, `release --dry-run`, `check`; the GitHub upload, version bump and provisioning remain Python or manual. This is recorded as a Stage 10 GAP to carry into a later stage.
- The release scripts were updated for the new layout: `release.py build_exe()` runs `cargo build -p dx-app --release --offline`, copies `target/release/dx-app.exe` to `dist/dx-app-<ver>.exe` (`release.py:349–374`); `auto_release.verify_products()` requires `DroidExtend-Setup-<ver>.exe`, `DroidExtend.apk` and `dx-app-<ver>.exe` (`auto_release.py:264–277`); the gates in `auto_release.py` build the release `dx-app` (`auto_release.py:313–314`).

### 4.3 Web asset relocation

- The `dx-shell` frontend was moved from `host/webui/web/` to `rust/dx-shell/web/` with **identical bytes**: `index.html` 5,364 B, `app.js` 52,607 B, `style.css` 18,684 B, `assets/donate-alipay.png` 156,466 B, `assets/donate-wechat.png` 105,062 B.
- `rust/dx-shell/src/assets.rs` embeds them at compile time with `include_str!("../web/index.html")`, `include_str!("../web/app.js")`, `include_str!("../web/style.css")`, `include_bytes!("../web/assets/donate-wechat.png")`, `include_bytes!("../web/assets/donate-alipay.png")`; `SHIM_JS` stays `include_str!("shim.js")`.
- Because the assets are compiled into the binary, the release exe needs no `web/` directory or `_internal` at runtime.

### 4.4 Version, notices and tooling updates

- Version 3.0.0 with AndroidManifest `versionCode 76`: `xtask verify-version` / `check_versions` was updated for the new layout and now covers **25 version-pinned literals** (`rust/xtask/src/main.rs`); `tests/rust.yml` triggers and steps were synchronized (includes `host/version.py`, `android/AndroidManifest.xml`, `tools/installer/DroidExtend.iss`, `gui.rs`, `assets.rs`, `tests/test_stage9_packaging.py`, `tools/toolchain.lock.json`; runs `xtask version`, `verify-version`, `hash Cargo.toml --json`, `build-info --json rust/Cargo.toml`, build/release dry-runs and `xtask check`).
- Third-party notices (`第三方组件许可.txt`) are cleaned to **8 sections, 249 lines, 14,074 B**: 1 Virtual Display Driver, 2 nefcon, 3 FFmpeg, 4 Android SDK Platform-Tools (adb), 5 R8/D8, 6 Microsoft Edge WebView2 (retains the wry/webview2-com license text), 7 Inno Setup, 8 Not used. The old Python, Tcl/Tk, pywebview, pythonnet and PyInstaller sections and bodies are fully removed (0 occurrences); Rust crates are still not listed individually (U6, R5); `NOTICE`, `README.md`, `README.en.md`, `CHANGELOG.en.md` updated for the Rust host and the 3.0.0 install.
- Launcher `启动 DroidExtend.bat` (251 B) now runs `start "" "%~dp0DroidExtend.exe" gui` and prints `DroidExtend.exe not found in this folder. Run the installer first.` (exit 1) when the binary is absent; it no longer hints `python tools\release.py --build`. `构建手机端 APK.bat` still calls `python android\build.py` and the VDD scripts are retained.
- `tests/test_stage9_packaging.py` changed one line (the `rust.yml` paths assertion now expects `gui.rs`); `rust/xtask/src/main.rs` drops the version-literal checks for the two deleted Python interop tests (28 → 25 literals) and marks `extract_device_interop` `#[allow(dead_code)]`.

## 5. ADR-009 Stage 10 exit criteria and ADR mapping

### 5.1 Exit criteria (ADR-009 L288)

| # | Exit criterion | Status | Basis / evidence |
| --- | --- | --- | --- |
| 1 | Feature matrix complete (Rust GUI covers the legacy host's capabilities) | **PARTIAL** | Five acts (`checkUpdate`, `installUpdate`, `linkspeed`, `cursorCheck`, `installUsbDriver`) remain `ActReply::Unimplemented` (`gui.rs:2513–2517`, §1.3, §5.2); core features (connection, mirror, touch, display, media, settings, tray, autostart) delivered in Stages 6–9; no separate per-item functional matrix document was produced in Stage 10; the gap is limited to the five acts below, while connection, mirror, touch, display, media, settings, tray and autostart were delivered and accepted in Stages 6–9 |
| 2 | Performance not worse than the Stage 0 frozen thresholds | **Not separately measured** | No new Stage 0 threshold comparison (resource use / latency / start-up) was run in Stage 10; Stage 5/6 benchmark evidence is inherited, and the 40-minute stability run sampled only RSS (mean 24.76 MB, peak 25.05 MB) and CPU (average 0.79%); recorded as a verification boundary (§10, §11.2) |
| 3 | 40-minute stability | **PASS** (no-phone GUI) | 40-minute GUI stability 06:55:52→07:35:56 (`--duration 2400 --interval 30`): 80 samples, 7/7 light interactions ok, RSS mean 24.76 MB / peak 25.05 MB, no crash, window alive 80/80 (§7.2). Scope: GUI idle + light interactions, not real-device streaming (UNVERIFIED-2, GAP-3) |
| 4 | Old-version upgrade and rollback drill | Mechanism verified by fixture; real UAC **UNVERIFIED** | MAJOR-1 fix verified with the Inno Setup 6.7.3 fixture (upgrade+uninstall keeps settings/logs/data_dir and removes `_internal`; control loses them); real UAC 2.4.9→3.0.0 upgrade/rollback not run in a VM (U1, U9); 2.4.9 installer and tag retained (§12.2) |
| 5 | No Python dependency check | **PARTIAL** | Runtime PASS (installer contains no `_internal`/`host`; `d35fb54` deletes 104 files); build/release tooling still Python (§4.2, U7) |
| 6 | User acceptance | Accepted | Lead/user acceptance confirmed on the final evidence set (lead decision 07:25–07:30); known limitation MINOR-1 (`sync_autostart` global side effect) is accepted for this release and recorded in the release notes (§11.2, §12.1) |

### 5.2 ADR mapping (verified against `docs/ADR.md`)

| ADR / audit item | Location (`docs/ADR.md`) | Stage 10 correspondence |
| --- | --- | --- |
| ADR-009 final Python removal and retention list | L276–L301 (accepted) | Main subject of the stage: default host switch, Python runtime removal, retention list and rollback, Stage 10 exit criteria (§5.1) |
| ADR-002 keep frontend and host bridge | L21 / from L69 | `host/webui/web` → `rust/dx-shell/web` byte-identical move; `assets.rs` include paths; WebUI bridge protocol unchanged (§4.3) |
| ADR-005 configuration schema | from L152 | Schema unchanged; `settings.json` preserved on upgrade (§3.2) |
| ADR-007 close / recovery semantics | from L211 | Real-window regression: `WM_CLOSE` graceful exit 0, log `shutdown requested: Quit` / `收尾完成，退出` (§7.1); tray autostart path carries `gui` (§2.2) |
| ADR-008 update signature / receipt | from L244 | Update chain not implemented (`dx-update` scaffold; `checkUpdate`/`installUpdate` return `Unimplemented`) → U4 |
| ADR-010 title bar / frozen frontend assets | asset include comment cites frozen SHA | Five frontend files moved as `R100` with unchanged bytes; `assets.rs` comment confirms they match the frozen SHA (§4.3) |
| ADR-012 Rust toolchain / CI | workflows and `toolchain.lock.json` | `ci.yml` Python steps removed; `rust.yml` paths and Stage 9 steps retained; live-runner execution not run and tracked as U5 |
| ADR-013 prerelease / update semantics | — | `beta.10` → `v3.0.0` stable; `latest` moves from `v2.4.9` to `v3.0.0` (§7.3) |
| Audit report §10.7 report structure; Stage 10 report mapping | `docs/Rust迁移深度审计报告.md` | Section mapping in §13 |

- Five GUI acts remain unimplemented and are documented rather than claimed: `linkspeed`, `cursorCheck`, `installUsbDriver`, `checkUpdate`, `installUpdate` (`gui.rs:2513–2517`).
- Stage 10 closure therefore reads **PASS with recorded GAP/UNVERIFIED items**, not a claim of every ADR-009 bullet being complete.

## 6. Tests and gates

### 6.1 Gate set (3.0.0 tree)

| Gate | Result (from `docs/evidence/stage10/gates/`) |
| --- | --- |
| `cargo fmt --all --check` (TEMP=TMP=workspace `rust\target\tmp\verify`, offline) | **exit 0**; `fmt.txt` is empty (0 B); `exitcodes.txt` records `fmt=0` |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | **exit 0**; `clippy.txt` 72 B: `Finished dev profile [unoptimized + debuginfo] target(s) in 0.29s`, no warnings |
| `cargo test --workspace --offline` | **exit 0**; `cargo-test.txt` 87,282 B: 29 `test result:` sections, **1,265 passed; 0 failed; 0 ignored** (10 doc-test suites run 0 tests) |
| `cargo run -q -p xtask --offline -- check` | **exit 0**; `xtask-check.txt` 91,501 B, summary: `Result: PASS - 37 suites; 1265 passed; 0 failed; 0 ignored` (37 = 27 unit/integration targets + 10 doc-test suites) |
| `cargo xtask verify-version` (3.0.0, versionCode 76) | **exit 0**; `verify-version.txt` 65 B: `version check: PASS (3.0.0, versionCode 76, 25 literals checked)` |
| Python tests retained: `tests.test_release_notes`, `tests.test_stage9_packaging`, `tests.test_vdd_install_cmd` | **exit 0**; `python-tests.txt` 6,515 B: `Ran 44 tests in 11.934s` / `OK` |
| Android JVM suites (`InputQueueTest`, `TouchAuthTest`, `TouchMathTest`) via `android/build.py` | **Passed inside the build** — `python android/build.py` runs the three pure-JVM suites as step `[0/7]` before packaging (`android/build.py:96–116, 147–152`); the 3.0.0 APK build of 06:40:41 completed, so all three ran; their console output is not archived as a separate log under `docs/evidence/stage10/gates/` |
| `s10-dev` real-window regression | **Observed PASS** — window in 0.15 s, embedded frontend rendered (`DroidExtend v3.0.0` main window, `s10_main.png` 61,043 B, 1322×988), `WM_CLOSE` graceful exit 0 with `shutdown requested: Quit` / `收尾完成，退出`; the script's trailing `RESULT FAIL` is a heuristic false positive (requires a `snapshot` log line; OBS-1); re-verified on the release exe by the GUI-only smoke 38/38 (§7.1) |
| Live GitHub Actions run on the 3.0.0 commit | UNVERIFIED-5 (local gates run; CI workflow updated but hosted runner not observed) |

`gates/exitcodes.txt` (74 B): `fmt=0`, `clippy=0`, `cargo-test=0`, `xtask-check=0`, `verify-version=0`, `python-tests=0`.

Per-suite Rust counts (from the `xtask check` summary; all `ok`, 0 failed, 0 ignored):

| Crate / suite | Passed | Crate / suite | Passed |
| --- | ---: | --- | ---: |
| `dx-app` lib | 114 | `dx-app` main | 0 |
| `dx-app` `stage3_cli` | 9 | `dx-app` `stage4_cli` | 10 |
| `dx-app` `stage5_gap03_cli` | 15 | `dx-app` `stage7_cli` | 23 |
| `dx-core` lib | 132 | `dx-core` `stage1_contract` | 48 |
| `dx-device` lib | 252 | `dx-device` `stage2_contract` | 74 |
| `dx-display` lib | 66 | `dx-input` lib / `loopback` | 35 / 16 |
| `dx-media` lib | 115 | `dx-protocol` lib | 3 |
| `dx-protocol` `stage3_contract` | 53 | `dx-protocol` `vectors_clock` | 18 |
| `dx-protocol` `vectors_touch` | 20 | `dx-protocol` `vectors_uplink` | 8 |
| `dx-protocol` `vectors_video` | 9 | `dx-session` lib | 80 |
| `dx-session` `server_loopback` | 17 | `dx-session` `session_behavior` | 6 |
| `dx-session` `stage3_contract` | 59 | `dx-shell` lib | 45 |
| `dx-update` lib | 3 | `xtask` main | 35 |
| 10 doc-test suites | 0 each | **Total (37 suites)** | **1,265** |

### 6.2 What the changed tests cover

- **Implicit GUI** (`cli/gui.rs` unit tests): `DroidExtend.exe` with empty args, `--minimized --stream`, `--data-dir=D:\d` → implicit `gui ...`; `gui`, `--fix-display`, `--help`, `--version`, bare `--data-dir` → not implicit.
- **Autostart**: `autostart_command` produces `gui` with and without extra flags; `autostart_output_has_gui` / `autostart_needs_rewrite` detect old task/registry text and the new `gui` command.
- **Installer script**: `tests/test_stage9_packaging.py` (and the Stage 9 packaging tests updated for 3.0.0) assert the ISS/xtask version literals and install inputs.
- **Web assets**: `dx-shell` asset tests assert embedded content and size (`assets.rs`); the moved files keep identical bytes.
- **Release chain**: `tests/test_release_notes.py` checks release note formatting; `test_vdd_install_cmd.py` covers the VDD fallback scripts.
- **Full workspace**: all Rust contract tests from Stages 1–9 run unchanged in `cargo test --workspace --offline` and `xtask check`.

## 7. Real-device smoke and 40-minute stability

> **Scope note (important)**: the Android test tablet `d1de99c4` was in `RUNNING_LOCKED` (direct-boot locked; `com.droidextend` could not start) throughout Stage 10, so neither the real-device mirror smoke nor a 40-minute real-device streaming run could be executed on 3.0.0. What was executed is a **no-phone GUI-only** real-window smoke and a **40-minute GUI stability run** of the release `dx-app-3.0.0.exe` with an isolated `--data-dir`. This is **not** a real-device mirror pass; real-device streaming on 3.0.0 is UNVERIFIED-2 (§10).

### 7.1 Real-window regression, GUI-only smoke and device status

- **s10-dev real-window regression** (`D:\probe_test\stage10-smoke\`; release exe from the s10-dev tree built as `beta.9`, 4,880,896 B, byte-isomorphic to 3.0.0 apart from the version string): window appears in 0.15 s, window rect `(320, 320, 1642, 1308)` / client 1322×988, embedded frontend renders the DroidExtend v3.0.0 main window (screenshot `D:\probe_test\stage10-smoke\s10_main.png`, 61,043 B, 1322×988), `WM_CLOSE` triggers graceful exit 0 with log lines `shutdown requested: Quit` and `收尾完成，退出`; startup logs `dx-shell stage 7 starting`, `window created hwnd=0x1f0572 dark=true dwm20=0 dwm19=0`, `webview built`, `tray icon ready`. The script's trailing `RESULT FAIL` is a false positive from a missing `snapshot` log heuristic (OBS-1).
- **GUI-only smoke on the 3.0.0 release exe** (`docs/evidence/stage10/smoke/`; source `D:\probe_test\stage10-e2e\evidence\smoke\report.md`, 06:52:00–06:53:58, revised 07:24:05 and finalized with the post-stability `final_recheck` after 07:35:56): staged copy `D:\probe_test\stage10\stage\DroidExtend.exe` = `dist/dx-app-3.0.0.exe` (SHA-256 `C384A023…DB77`, 4,880,896 B), run with isolated `--data-dir`. **Result: PASS 38/38.** Captured checks: `--version` → `DroidExtend 3.0.0 (stage 7: gui-app-integration)`, exe hash matches release, window in 0.15 s, `DroidExtend v3.0.0 启动` / `webview built` / `tray icon ready` / `window created hwnd=0xcd0be0 dark=true dwm20=0 dwm19=0`, no 2.4.9 log line, tray touch toggle state `True→False→True`, quit exit 0 in 0.2 s with no leftover process, `--minimized` launch to tray (2.15 s, visible False, hwnd 1771374), explicit `gui` window (hwnd 17369888), no-args entry opens the window (hwnd 5835690 in 0.19 s); 16 screenshots `01_main_window.png` … `16_noargs_main.png`; `smoke.json` 33,712 B initially (`raw_checks` preserves the original 38 checks); `smoke.original.json` preserves the original 36/38 result.
- **Scenario B and the 36/38 → 38/38 reclassification (OBS-4)**: the original report (`smoke.original.json`) was 36/38 because the two Phase-B checks `B_error_shown_in_log` and `B_chinese_error` expected a direct no-device error prompt after clicking 开始投屏. In fact the tablet was online over adb (`RUNNING_LOCKED`) and carried old APK vc72 (`3.0.0-beta.7`) against bundled vc76 (`3.0.0`), so the application showed an explicit Chinese confirmation modal (`手机端 App 需要更新 — 手机上是 72，程序里带的是 3.0.0。更新会先卸载旧版本再重装，手机上的偏好设置不会丢。`, buttons 这次不更新 / 更新; log `手机端 App 是旧的（72），程序里带的是 3.0.0`), stayed alive and responsive, and quit exit 0; 更新 was intentionally never clicked. Per the lead decision (06:57 / 07:23) the two checks were reclassified as `B_expected_update_modal_logged` and `B_expected_update_modal_chinese` (both PASS); `raw_checks` keeps the original two `false`/N/A entries, the check count remains 38, and `smoke.original.json` keeps the original result. After stability ends, `final_recheck.py` (clean instance, data dir `staging/data-final`, same exe, clicks 这次不更新 at (924,553), then Settings → 关于 → 关于本程序) appends its result to `smoke.json`.
- **Second smoke attempt** `smoke_b2` (06:57:47–06:58:07): launching a second GUI while the 40-minute stability instance was running returned no window in 20.13 s (`RuntimeError: no window`) — the single-instance mutex `Local\DroidExtend.SingleInstance` working as designed (not a product defect; OBS-4).
- **Device status / real-device mirror**: tablet `d1de99c4` rebooted into `RUNNING_LOCKED` (`com.droidextend` is not direct-boot-aware; `am start` reports the activity does not exist) and carries old APK `3.0.0-beta.7` (versionCode 72), not the 3.0.0 vc76 build; real-device mirror streaming and 40-minute real-device streaming are **BLOCKED / UNVERIFIED-2** (U8). Stage 7/8 real-device evidence is historical reference only.

### 7.2 40-minute GUI stability window

| Item | Result |
| --- | --- |
| Script and window | `gui_stability.py --duration 2400 --interval 30`, no-phone alternative; release `DroidExtend.exe` (staged `dx-app-3.0.0.exe`, SHA-256 `C384A023…DB77`), PID 18516, `--data-dir D:\probe_test\stage10-e2e\staging\data-stability`; started 06:55:52, planned end 07:35:52; window appeared in 0.15 s |
| Sampling | every 30 s: process alive, window alive, `WM_NULL` response (`SendMessageTimeoutW` 2 s), RSS / CPU / threads / handles, log `[ERR]` count; every 300 s one of 4 light interactions (`settings_open_close`, `move_window`, `minimize_restore`, `about_open_close`) plus non-blank screenshot check |
| Pass conditions (script) | actual duration ≥ planned − 5 s; samples ≥ 80; no crash/ERROR; `window_alive_rate=1.0`; `unresponsive=0`; all interactions ok (≥ 7); all screenshots non-blank; graceful exit 0 (not force-killed); no leftover process; no `[ERR]` in log; RSS peak < 512 MB; |RSS growth| < 150 MB |
| Observations at 07:19:23 | `elapsed_s=1410`, `samples=48`, `last_rss_mb=24.95`, `last_cpu_pct=0.68`, `alive=true`, `window_alive=true`; interactions #1–#4 all ok (e.g. 07:15:53 #4 `about_open_close`, screenshots `i04_about_settings.png` 60,218 B / `i04_main_after.png` 54,647 B, stddev 23.69/23.41 non-blank) |
| Final summary and conclusion | **PASS** — ran 06:55:52→07:35:56 (actual 2,403.6 s vs planned 2,400 s): **80 samples**; `window_alive` 80/80 (rate 1.0), responsive 80/80, unresponsive 0, crashes 0; **7/7 light interactions PASS** (#1 `settings_open_close` 300 s, #2 `move_window` 600 s, #3 `minimize_restore` 900 s, #4 `about_open_close` 1200 s, #5 `settings_open_close` 1500 s, #6 `move_window` 1800 s, #7 `minimize_restore` 2100 s); 8/8 screenshots non-blank; RSS 24.17 → 24.98 MB (mean 24.76, peak 25.05, delta +0.81 MB); CPU average 0.79% (18.73 s total); threads 15→10, handles 329→324; no `[ERR]` lines; graceful `WM_CLOSE` exit code 0 in 0.2 s, no leftover process; final numbers in `STABILITY.md` and `stability.json` (archived at `docs/evidence/stage10/stability/`, source `D:\probe_test\stage10-e2e\evidence\stability\`) |
| Real-device streaming stability | **UNVERIFIED-2** (tablet `RUNNING_LOCKED`; GUI idle + light interactions is not equivalent to real-device streaming stability, GAP-3) |

### 7.3 Local 3.0.0 build artifacts (disk observation; installer rebuilt 07:13:43)

The lead built these after the version bump; the installer was rebuilt at 07:13:43 after the MAJOR-1 upgrade fix (§3.2). All three were uploaded in the `v3.0.0` release and API-verified on 2026-12-19 07:49–07:51 (§7.5):

| Artifact | Size (B) | mtime | SHA-256 |
| --- | ---: | --- | --- |
| `dist/DroidExtend-Setup-3.0.0.exe` | 28,161,677 | 07:13:43 | `E659456FA46AEDCFD649254C9F85F7B88AAE2AEA03E53C4F3B12A14712EA8C5F` |
| `dist/dx-app-3.0.0.exe` | 4,880,896 | 06:40:50 | `c384a02360055bb53185f2006e58be9f91fe3c71fc7a5a59c652c92ca322db77` |
| `dist/DroidExtend.apk` | 162,083 | 06:40:41 | `40ae4e42fb5c86485bf5b3efd3705542fb9a148d32227145e096800f8938fc1d` |
| `dist/DroidExtend.apk.idsig` | 5,638 | 06:40:41 | APK v4 signature sidecar, not released separately |

- `dist/dx-app-3.0.0.exe --version` prints `DroidExtend 3.0.0 (stage 7: gui-app-integration)`.
- Installer size comparison: `DroidExtend-Setup-3.0.0-beta.10.exe` 41,548,413 B vs `DroidExtend-Setup-3.0.0.exe` 28,161,677 B — **13,386,736 B smaller (−32.2%)**, directly attributable to removing `_internal`/the Python runtime and `host/*.py`. (Two earlier builds, 28,159,894 B / `cdb4c4ea…` before the MAJOR-1 fix and 28,161,668 B / `b4a43e2f…` before the final license cleanup, are superseded; the hash above is the current file.)
- Old `dist/DroidExtend-Setup-2.4.9.exe` (41,521,304 B, 2026-11-30) is retained for rollback.
- Release notes `dist/notes-3.0.0.release.md` (18,995 B, 107 lines, 07:41:36, SHA-256 `A0B6ED73…570CC1`, no placeholders) exist in `dist/`; a `notes-3.0.0.md` file is not separately placed. `tools/installer/DroidExtend.iss` is 24,452 B (07:13:03, SHA-256 `019e730f0eda6ea703e0e8fc78599c356868f14bf61f6f109cf95447bf0dfde3`).
- Build chain and hashes: `python -B android\build.py` → `dist/DroidExtend.apk` 162,083 B `40AE4E42…FC1D` (vc76/3.0.0); `cargo build -p dx-app --release --offline` → `target/release/dx-app.exe` copied to `dist/dx-app-3.0.0.exe` 4,880,896 B `C384A023…DB77` (identical bytes to `rust/target/release/dx-app.exe`); Inno Setup 6.7.3 `ISCC.exe tools\installer\DroidExtend.iss` → `dist\DroidExtend-Setup-3.0.0.exe` 28,161,677 B `E659456F…8C5F` (rebuilt 07:13:43 after the MAJOR-1 fix). No separate build-log directory is archived (the evidence root holds `gates/`, `smoke/`, `stability/`, `upgrade-fixture/`, `scripts/`, `verifier-report.md`, `release/` and `EVIDENCE-INDEX.md`); asset hashes were independently re-computed by the verifier (§9) and matched the GitHub API digests of the 6 uploaded release assets (§7.5).

### 7.4 Version bump (uncommitted, 21 tracked files + 3 untracked) and previous beta

`git diff --stat` at 07:24: `21 files changed, 567 insertions(+), 467 deletions(-)`, plus 3 untracked paths (`docs/evidence/stage10/`, the Chinese report and this English report). `d35fb54`'s 121-file change is already in merge `26d8cf6`, so it is not part of this diff.

| File | Change |
| --- | --- |
| `host/version.py` | `APP_VERSION "3.0.0"`, `APP_DATE "2026-12-19"` (single version source) |
| `android/AndroidManifest.xml` | `versionCode 76`, `versionName 3.0.0` |
| `rust/Cargo.toml`, `rust/Cargo.lock` | workspace version `3.0.0`; 11 member crates and `xtask` in lockstep |
| `rust/dx-core/src/version.rs` | unit test now expects `3.0.0`, not a prerelease |
| `rust/dx-core/tests/stage1_contract.rs` | `VERSION = "3.0.0"`, `STAGE = 7`, `STAGE_NAME = "gui-app-integration"` |
| `rust/dx-device/src/apk/tests.rs`, `rust/dx-device/tests/stage2_contract.rs` | version/versionCode assertions now `3.0.0` / `76` |
| `tools/installer/DroidExtend.iss` | `AppVer "3.0.0"` |
| `tools/release.py`, `启动 DroidExtend.bat` | comment-only update; batch file drops the `python tools\release.py --build` hint |
| `README.md`, `README.en.md`, `CHANGELOG.en.md`, `docs/ADR.md`, `docs/ADR.en.md`, `docs/STAGE9_BUILD_AND_UPGRADE.en.md`, `docs/evidence/stage9/release/README.md`, `docs/阶段9-构建与升级链.md`, `开发日志.md` | 3.0.0 / Stage 10 status, beta.10 release-fact backfill and cross-references |

- Previous prerelease: `v3.0.0-beta.10` (last beta; `DroidExtend-Setup-3.0.0-beta.10.exe` 41,548,413 B, 06:17:03; `dist/auto-release-3.0.0-beta.10.json` 1,319 B, 06:28:51 records commit, tag and asset hashes). Before the 3.0.0 publication, GitHub `latest` was still `v2.4.9`; after the 07:48:42 publication it is `v3.0.0` (API `/releases/latest` at 07:49: `tag_name v3.0.0`, id 488608897, `prerelease=false`), while `v2.4.9` remains downloadable (not the default recommendation).

### 7.5 Release facts (published 2026-12-19 07:48:42 +08; GitHub API verified 07:49–07:51)

| Release fact | Value (source: live GitHub API queries 07:49–07:51 and `tools/release.py` output) |
| --- | --- |
| Release commit on `rust-rewrite` | `68d2fa0091d90679fc5ad2219fe6647dec982390` (short `68d2fa0`), title `DroidExtend 3.0.0 — 阶段 10 正式版：默认 Rust GUI、移除 Python 运行时`, commit date 2026-12-18T23:48:06Z (= 2026-12-19 07:48:06 +08) |
| Tag / tag push | Annotated tag `v3.0.0`, tag object `0cb4aa4bceb672f770c5a8b590fe07188cc61fba` → commit `68d2fa0`, tagger date 2026-12-18T23:48:12Z (= 07:48:12 +08) |
| GitHub Release URL | https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0 — release id 488608897, title `DroidExtend 3.0.0`, `prerelease=false`, `draft=false`, `published_at` 2026-12-18T23:48:17Z (= 2026-12-19 07:48:17 +08); publication by `tools/release.py` completed 07:48:42 +08 |
| Release title / notes file (zh/en) | Release body is `dist/notes-3.0.0.release.md` (18,995 B, 107 lines, 07:41:36, SHA-256 `A0B6ED7377F7967C7ED1101A1A12AFFB2BDFB1FFA629D49E098BBAE072570CC1`, 0 placeholders) with the `release.py`-appended Chinese `### 校验` table at the end listing the 6 assets (size + lowercase SHA-256, checked against the API digests); the notes file is not uploaded as a separate asset |
| 6 release assets (API `size` and `sha256` digest match local SHA-256 one-to-one) | Asset table below |
| `latest` pointer after publication | `v3.0.0` — GitHub API `/releases/latest` at 07:49: `tag_name v3.0.0`, id 488608897, `prerelease=false`; `v2.4.9` is no longer `latest` but remains downloadable for rollback |
| CI (`Rust CI` / `ci.yml`) on the release commit | Run 50413151114, head_sha `68d2fa0`, event `push`, run 14, created 2026-12-18T23:48:12Z, https://github.com/Blank2007/DroidExtend/actions/runs/50413151114 — completed 2026-12-18T23:51:25Z with **`conclusion=failure`**: job `Rust baseline (fmt, clippy, test, xtask)` (id 155544395564) passed steps `fmt` and `clippy` (`success`), failed step `Build and run tests`, and the remaining 5 steps (`Minimal dx-app binary smoke`, `xtask version, consistency check and hash`, `Stage 9 packaging static tests (Python)`, `xtask build/release dry-run plans`, `xtask check`) were `skipped`. Failing tests: `dx-app --test stage7_cli` 20 passed / 3 failed — `doc_and_privacy_serve_embedded_assets` (`dx-app/tests/stage7_cli.rs:966`), `doc_bodies_report_the_running_version_and_date` (`stage7_cli.rs:1001`), `stop_when_idle_is_a_noop_and_quit_flag` (`stage7_cli.rs:1261`). Diagnosis from the CI log: the fresh hosted runner behaves as an English-locale default UI, while these tests assume a fresh data dir starts in Chinese (`manual` title came out `DroidExtend manual   v3.0.0` instead of containing 使用说明; English and default privacy bodies were identical; the Chinese log `当前没有在投屏` was localized). Local gates on the zh-CN machine passed (1,265 tests, §6.1); this is a locale-dependent test assumption on a hosted runner, not a product or asset defect. No source change was made after publication; recorded as CI finding / follow-up F8 (§11.3) |
| Official publication record | `docs/evidence/stage10/release/README.md` and `release-record.md` (post-release backfill in `docs/` only; not in the 07:45 ZIP) |

| Release asset (GitHub API `name`) | Size (B) | SHA-256 (local, equal to API `sha256` digest) |
| --- | ---: | --- |
| `DroidExtend-Setup-3.0.0.exe` | 28,161,677 | `E659456FA46AEDCFD649254C9F85F7B88AAE2AEA03E53C4F3B12A14712EA8C5F` |
| `DroidExtend.apk` | 162,083 | `40AE4E42FB5C86485BF5B3EFD3705542FB9A148D32227145E096800F8938FC1D` |
| `dx-app-3.0.0.exe` | 4,880,896 | `C384A02360055BB53185F2006E58BE9F91FE3C71FC7A5A59C652C92CA322DB77` |
| `Stage10-AcceptanceReport-zh.md` | 77,081 | `BE56753D25E119B226EC4E2B64B7F5AF6525710C5164832423607722C1608010` |
| `Stage10-AcceptanceReport-en.md` | 77,542 | `C258C76351630A9AFA79CBA13AFBF45A0467077C8B86472FB7CF2D6AAD052E92` |
| `Stage10-Evidence-and-Release.zip` | 2,694,235 | `BC26A2055534E44304FB554BA637131FCF2780E1DE71EAA83B7F8E46F5B4A138` |

- 3.0.0 is a **stable** release (`prerelease=false`), unlike beta releases it does not carry the three-line beta warning; `tools/release.py` drove commit, tag, push, GitHub Release creation and asset upload, then verified the result through the API.
- **Snapshot caveat**: the published `dist/` report copies and `Stage10-Evidence-and-Release.zip` are release-time snapshots (the ZIP and asset copies keep the pre-release report text, 77,542 B / `C258C763…52E92` for this English report); this `docs/` file is the post-release backfilled final text and is not itself re-uploaded. Backfilling the docs produced no new CI run (`rust.yml` `paths` do not include README/docs/日志).
## 8. Evidence

### 8.1 Evidence tree

The unified evidence root is `docs/evidence/stage10/`. The final archive was rebuilt 2026-12-19 07:45 (after the notes 5/5→7/7 fix and with `SUMMARY.md`/`INVENTORY.txt`); exact file count/size/SHA-256 of `EVIDENCE-INDEX.md` and `Stage10-Evidence-and-Release.zip` are in the release checksum table and `EVIDENCE-INDEX.md`. **Published `dist/` copies and the ZIP are release-time snapshots; this `docs/` file is the post-release backfilled final text.** The post-release backfill (2026-12-19 07:54) updated `release/README.md` and added `release/release-record.md` in `docs/` only; `EVIDENCE-INDEX.md` and the ZIP were not rebuilt. Final contents:

| Path | Contents | Status |
| --- | --- | --- |
| `docs/evidence/stage10/gates/` | 3.0.0 frozen-tree fmt (empty), clippy, cargo test, xtask check / verify-version, Python test logs and `exitcodes.txt` (no `summary.txt`; counts are in `xtask-check.txt`) | **Archived** (06:52–06:53) |
| `docs/evidence/stage10/upgrade-fixture/` | MAJOR-1 upgrade fixture: `old.iss`, `new.iss`, `ctrl.iss`, `run_fixture.py`, `fixture-output.txt`, `RESULT.md`, `with_overwrite/` and `without_overwrite/` logs | **Archived** (07:15) |
| `docs/evidence/stage10/scripts/` | `build_stage10_archive.py` (builds `dist/Stage10-Evidence-and-Release.zip` + `MANIFEST.sha256`), `gen_index.py` | **Archived** |
| `docs/evidence/stage10/smoke/` | No-phone GUI smoke: `report.md`, `smoke.json`, `smoke.original.json`, 16 screenshots, scenario logs, `recheck_notes.md`, `run.log`/`run.out`, plus `SUMMARY.md`/`INVENTORY.txt` added in the final archive rebuild 07:45 (source `D:\probe_test\stage10-e2e\evidence\smoke\`) | **Archived** (final rebuild 07:45; 38/38 PASS incl. `final_recheck`) |
| `docs/evidence/stage10/smoke_b2/` | Single-instance retest of scenario B (`b2_result.json`, `run.log`; blocked by the stability instance holding the single-instance mutex, OBS-4) | **Archived** (07:38) |
| `docs/evidence/stage10/stability/` | 40-minute GUI stability: `STABILITY.md`, `stability.json`, `stability.csv`, `stability-samples.jsonl`, `run.log`, `screens/` screenshots (source `D:\probe_test\stage10-e2e\evidence\stability\`) | **Archived** (07:38; PASS — 80 samples, 7/7 interactions) |
| `docs/evidence/stage10/release/` | `README.md` (pre-release facts and flow, status updated post-release) and `release-record.md` (post-release facts: commit/tag/Release URL, 6 API-verified assets, latest, CI run result and log diagnosis); the ZIP's `release/` entry is the release-time snapshot | **Backfilled** (post-release docs only, 2026-12-19 07:54) |
| `docs/evidence/stage10/verifier-report.md` | Independent verifier report (`stage10-verifier`; scope limited to this report and `tools/tmp/stage10-verify/**`) | **Archived** (final 07:39:07: 40,470 B, 197 lines, SHA-256 `2327DEADB6173BC2C01E1F8590C84E0653FC5FB26FACA8C75ABAE0042EEB63AB`) |
| `docs/evidence/stage10/EVIDENCE-INDEX.md` | Evidence index (file sizes, per-file SHA-256, linked conclusion and reconciliation notes) | **Rebuilt** in the final archive 2026-12-19 07:45 (replaces the 06:53 skeleton; exact file count/size/SHA-256 in the release checksum table and `EVIDENCE-INDEX.md`; closes MINOR-2) |
| `docs/evidence/stage10/build/` | Build logs not archived separately (artifact sizes/hashes and VersionInfo in §7.3 and verifier re-hash) | Not applicable (§7.3 is authoritative) |

- Archive package: `dist/Stage10-Evidence-and-Release.zip` built by `docs/evidence/stage10/scripts/build_stage10_archive.py` with `MANIFEST.sha256` listing each payload SHA-256, size and path. Final archive rebuilt 2026-12-19 07:45 (after the notes 5/5→7/7 fix and with `SUMMARY.md`/`INVENTORY.txt`); exact file count/size/SHA-256 of `EVIDENCE-INDEX.md` and `Stage10-Evidence-and-Release.zip` are in the release checksum table and `EVIDENCE-INDEX.md`. The published ZIP asset is 2,694,235 B / SHA-256 `BC26A2055534E44304FB554BA637131FCF2780E1DE71EAA83B7F8E46F5B4A138` (§7.5); it is a release-time snapshot and is not rebuilt after the docs backfill.
- Additional upstream references kept: `tools/tmp/stage10-recon/plan.md` (Stage 10 reconnaissance/plan, untracked temporary file) and `docs/evidence/stage9/`.
- The verifier's independent re-runs live in `tools/tmp/stage10-verify/` (`gates-*.log`, `gates-summary.txt`), separate from the lead's `docs/evidence/stage10/gates/` logs.

### 8.2 Reproduction commands

```powershell
$env:TEMP = $env:TMP = 'D:\dsh projects\droid-extend\rust\target\tmp'
cd 'D:\dsh projects\droid-extend\rust'
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo test --workspace --offline
cargo run -q -p xtask --offline -- verify-version
cargo run -q -p xtask --offline -- check
cd 'D:\dsh projects\droid-extend'
python -B -m unittest tests.test_release_notes tests.test_stage9_packaging tests.test_vdd_install_cmd
```

- Build chain (used by the release): `python -B android\build.py` builds the APK (it also runs the three JVM suites as step [0/7]); `cargo build -p dx-app --release --offline` produces `dx-app-3.0.0.exe` byte-identical to `rust/target/release/dx-app.exe`; Inno Setup 6.7.3 `ISCC.exe tools\installer\DroidExtend.iss` produces `dist\DroidExtend-Setup-3.0.0.exe` (07:13:43, 28,161,677 B `E659456F…8C5F`). Build logs were not archived in a separate directory; artifact sizes and SHA-256 were re-computed independently by the verifier (§9).
- Upgrade fixture reproduction (no UAC; low-privilege Inno Setup fixture): `python -B docs\evidence\stage10\upgrade-fixture\run_fixture.py` compiles `old.iss` / `new.iss` / `ctrl.iss` with `%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe` and drives install → upgrade → uninstall in `D:\probe_test\stage10-fixture\run`; expected output `EXPECTED: with_overwrite keeps settings + removes _internal; without_overwrite loses settings -> OK`.
- Installer/upgrade commands that require UAC were not executed in this session (UNVERIFIED-1).

## 9. Independent verification

- **Report**: `docs/evidence/stage10/verifier-report.md` — independent verifier `stage10-verifier`, verification window 2026-12-19 06:40–07:38; subject: HEAD `26d8cf6` + uncommitted 3.0.0 bump and docs; write scope limited to the verifier report and `tools/tmp/stage10-verify/**`; no source/script/installer/artifact edits. Final file: 40,470 B, 197 lines, SHA-256 `2327DEADB6173BC2C01E1F8590C84E0653FC5FB26FACA8C75ABAE0042EEB63AB` (mtime 07:39:07).
- **Verdict**: **PASS (limited boundary: locally verifiable + no-phone GUI-only + synthetic upgrade fixture)**; **BLOCKER 0; open MAJOR 0**.
- **Independent gate re-run** (all exit 0; logs `tools/tmp/stage10-verify/gates-*.log`): fmt 0 B; clippy 1,229 B (PowerShell progress noise only; ends with `Finished dev profile ...`); cargo test 29 `test result:` lines, **1265 passed / 0 failed / 0 ignored**; `xtask check` 37 suites / 1265 passed; `xtask verify-version` PASS (3.0.0, versionCode 76, 25 literals); Python unittest `Ran 44 tests in 12.474s OK`. Consistent with the lead's archived logs (§6.1).
- **Independent artifact re-hash**: `dx-app-3.0.0.exe` 4,880,896 B `C384A023…DB77` (byte-identical to `rust/target/release/dx-app.exe`); `DroidExtend.apk` 162,083 B `40AE4E42…FC1D`; `DroidExtend-Setup-3.0.0.exe` 28,161,677 B `E659456F…8C5F` (rebuilt 07:13:43); `tools/installer/DroidExtend.iss` 24,452 B `019E730F…DFDE3`; `dist/notes-3.0.0.release.md` 18,995 B / 107 lines `A0B6ED73…570CC1`.
- **MAJOR-1 (closed)**: Inno in-place upgrade does not run the old uninstaller; the default append keeps the old 2.4.9 `[UninstallDelete]` entries, so a later uninstall would delete user data, and `_internal` residue remained. Fixed with `UninstallLogMode=overwrite` (`iss:71`) and `[InstallDelete]` `_internal`/`_runtime` (`iss:213–225`); closed after three-way verification: Inno 6.7.3 source mechanism (`Setup.Install.pas:2637-2649`, `Setup.UninstallLog.pas:1260-1261`, `Compiler.SetupCompiler.pas:3452-3458`), the archived fixture (`with_overwrite` keeps data and removes `_internal`; `without_overwrite` control reproduces the data loss), and the rebuilt installer hash. Real elevated 2.4.9 → 3.0.0 in-place upgrade remains UNVERIFIED-1 (§10).
- **MINOR**: **MINOR-1 (open, not fixed this stage — known limitation)**: `rust/dx-app/src/cli/gui.rs:788-869` `sync_autostart()` runs on every GUI start (`run_gui_cli_real :2895`, settings change `:1265-1266`) and syncs the global autostart to the current configuration; with `autostart=false` (default / new `--data-dir` / portable copy / corrupt-config fallback) it unconditionally runs `schtasks /Delete /F /TN DroidExtend` and `reg delete HKCU\...\Run /v DroidExtend /f`, which can remove the autostart entry of an installed copy on the same machine; conversely, `want=true` after a successful `schtasks /Create` does not clear a possibly stale HKCU Run value (§11.1 R9). **MINOR-2 (closed)**: the 06:53 `EVIDENCE-INDEX.md` recorded sizes/hashes that did not match disk and lacked smoke/stability/release/verifier entries; after the final archive rebuild (2026-12-19 07:45, with `SUMMARY.md`/`INVENTORY.txt`) per-file SHA-256 matches disk; closed per the lead after archive completion. **MINOR-3 (reconciled)**: Chinese/English reports, release notes, index and archive facts were reconciled by the lead and the verifier (the 5/5 → 7/7 stability number was corrected in both reports and notes before distribution).
- **OBS / GAP**: OBS-1 `STAGE` is still 7; OBS-2 retained Python dev/build scripts (no Python in the runtime or installer payload); OBS-3 `auto_release.py` automates beta only and was not executed this time; OBS-4 the original `smoke_b2` failure was caused by the stability instance holding the single-instance lock (not a product defect), and the scenario-B Chinese update modal was reclassified; OBS-5 `gates/clippy.txt` 72 B holds stderr only; OBS-6 gitignored leftovers in the repo root (old `DroidExtend.exe` 6,256,706 B, `_internal/`, `tools/pybuild/`); OBS-7 `_runtime` cleanup was not separately demonstrated in the fixture (same `[InstallDelete]` entry as `_internal`). GAP-1 `sync_autostart` has no automated test; GAP-2 the real installer upgrade chain has no automated regression; GAP-3 the no-phone e2e does not cover mirror/streaming.
- **UNVERIFIED**: UNVERIFIED-1 real UAC 2.4.9 → 3.0.0 in-place upgrade/uninstall/`/DELETEUSERDATA`/settings restore/legacy autostart cleanup; UNVERIFIED-2 3.0.0 real-device `d1de99c4` (`RUNNING_LOCKED`) mirror streaming and 40-minute real-device streaming stability; UNVERIFIED-3 real GitHub release and client update check (to be confirmed after publication).
- Verification boundary: read-only, no code or evidence edits, no release actions; if the tree or artifacts change after the frozen hashes, the verdict must be re-established.

## 10. UNVERIFIED items (U1–U9, matching the Chinese report)

| # | Unverified item | Reason | Existing evidence | How to verify later |
| --- | --- | --- | --- | --- |
| U1 | Real UAC install, in-place upgrade 2.4.9 → 3.0.0, uninstall with/without `/DELETEUSERDATA`, runtime settings backup/restore and legacy autostart cleanup | Needs an elevated interactive session and an isolated VM; sandbox cannot elevate UAC | ISS static checks, `UninstallLogMode=overwrite` + `[InstallDelete]` mechanism, low-privilege upgrade fixture `docs/evidence/stage10/upgrade-fixture/` (overwrite keeps settings and removes `_internal`; control loses settings); `test_stage9_packaging` | Two-snapshot VM (clean and with 2.4.9 installed): install/upgrade/uninstall as administrator and check settings, autostart, data directories |
| U2 | Two-finger touch gesture on a real device | Inherited from Stage 6 (Stage 6 report UNVERIFIED) | Stage 6 loopback and real-device single-finger/scroll/long-press evidence | Real-device two-finger zoom/scroll recording and comparison |
| U3 | First tap after unlocking a secure lock screen | Not covered on a real device | None | Real-device lock → unlock → tap regression |
| U4 | `dx-update` update chain (check/download/signature verify/receipt/cancel/rollback) | `dx-update` remains a scaffold; GUI `checkUpdate`/`installUpdate` return `Unimplemented` | None | Implement in a later stage and wire into the GUI; manual installer is the current update path |
| U5 | Full CI on a real GitHub Actions runner (builds/hashes/dry-runs) | CI not run locally; the informational dry-run in `rust.yml` lacks gitignored inputs on a clean runner | Static checks only since Stage 9 | Observe and archive Actions logs after push |
| U6 | Third-party notices do not list Rust crates item by item (dependency list, licence texts, compliance confirmation) | The file is cleaned of Python/Tcl-Tk/pywebview/pythonnet/PyInstaller content, but individual Rust crates are not enumerated; the WebView2 section keeps wry/webview2-com | `第三方组件许可.txt` final: 8 sections, 249 lines, 14,074 B | Generate a `cargo metadata` licence list and review item by item |
| U7 | Build/release chain on a clean machine without Python (`release.py`/`auto_release.py`/`android/build.py` still Python) and `构建手机端 APK.bat` | Tooling still depends on Python (part of the ADR-009 partial completion) | §4.2 list | Replace build scripts with `xtask` or state the Python build-machine requirement explicitly |
| U8 | Installing the real 3.0.0 APK on an Android device and running the full Stage 8 client regression (auth, touch, disconnect/reconnect) | The 3.0.0 APK is built but the tablet `d1de99c4` is `RUNNING_LOCKED` (installed APK is old vc72); real-device mirror smoke BLOCKED | `dist/DroidExtend.apk` 162,083 B; Stage 8 real-device evidence | Install vc76 on an unlocked device and run the Stage 8 client regression |
| U9 | 2.4.9 and 3.0.0 coexistence / cross-install (behaviour of old `host/` and `_internal` leftovers on a user machine) | No real upgrade drill performed | Upgrade fixture verifies `[InstallDelete]` removes `_internal` and the uninstall log is overwritten; ISS `[InstallDelete]` also removes `_runtime`; real coexistence untested | Exercise together with U1; check whether old directories affect start-up/uninstall |

- Additional boundaries carried from earlier stages: performance parity was not separately measured in Stage 10 (Stage 5/6 benchmark evidence inherited; only lightweight RSS/CPU sampling during stability), and the extend/VDD runtime path is not exercised in the 40-minute window (MttVDD state Error, no UAC in the session; mirror path only).

## 11. Risks and rollback

### 11.1 Risks

| # | Risk | Impact | Mitigation / current state |
| --- | --- | --- | --- |
| R1 | Five GUI acts unimplemented (`checkUpdate`, `installUpdate`, `linkspeed`, `cursorCheck`, `installUsbDriver`) | Users clicking them see only 「当前宿主不支持这项功能」 | Release notes and README state it; updates via manual installer; rollback to 2.4.9; restore in a later stage (§11.3) |
| R2 | Upgrade preservation depends on `UninstallLogMode=overwrite` + `[InstallDelete]` (fixed under MAJOR-1); the `{tmp}` backup/restore is defensive only and a real elevated upgrade was never run (U1) | Settings could be lost if the overwrite semantics failed in an unusual environment | Settings live at `{app}\settings.json` (not overwritten); undo log replaced by `UninstallLogMode=overwrite` (`iss:71`); low-privilege fixture proves overwrite keeps settings and control loses them; exercise with U1 in a VM |
| R3 | Legacy autostart entries without `gui` depend on `schtasks`/`reg query` output for rewrite detection | Detection could fail under some locale/permission conditions; old command still works (`DroidExtend.exe` with no args implies `gui`) | `implicit_gui` fallback + `sync_autostart` rewrites on every start; `autostart_output_has_gui` unit-tested |
| R4 | Build/release still Python; `构建手机端 APK.bat` unusable on a machine without Python | Affects builders only, not end users | Release notes state build-machine dependency; replace with `xtask` later (§11.3) |
| R5 | Third-party notices do not list Rust crates item by item | Compliance material incomplete | U6; release notes may state the Rust dependency list is pending |
| R6 | Old 2.4.9 leftovers (`host/`, `_internal`, old `DroidExtend.exe`) on user machines | Old files could occupy disk; launching a stale old exe directly would run the Python host | On upgrade `[InstallDelete]` removes `{app}\_internal` and `{app}\_runtime` and the new exe overwrites `DroidExtend.exe`; old top-level `host/` left by custom layouts is not in the stock 2.4.9 install layout; uninstall keeps data but removes installed files; check with U1/U9 |
| R7 | Gitignored dev-machine leftovers (root `DroidExtend.exe`, `_internal`, `tools/pybuild`) accidentally packed or used | Could create the false impression that Python is still shipped | `xtask build installer --dry-run`/ISS `[Files]` only reference `dist\dx-app-{#AppVer}.exe`; clean leftovers before release |
| R8 | `STAGE` remains 7 (`gui-app-integration`); `--version` shows `stage 7` | Stage identifier was not renamed for Stage 10 (existing convention: Stage 10 adds no new `dx-core` stage number) | Recorded as an observation; `xtask verify-version` checks 25 literals consistently; changing to stage 10 would be a separate change |
| R9 | `sync_autostart()` (verifier MINOR-1) syncs the global autostart to the current configuration on every GUI start | Starting an isolated `--data-dir` or portable copy with autostart disabled (default) can delete the autostart entry of an installed copy on the same machine; a stale HKCU Run value may remain when `want=true` succeeds via `schtasks` | Not fixed in Stage 10 (release window), documented as a known limitation in the release notes and §9; follow-up fix and automated test tracked as GAP-1 / §11.3 F1–F7 |

### 11.2 Observations (OBS, non-blocking)

| # | Observation | Note |
| --- | --- | --- |
| OBS-1 | `STAGE` constant still 7 (`gui-app-integration`); `--version` prints `stage 7` | Existing convention; see R8; release notes do not expose the stage number |
| OBS-2 | Retained Python development/build scripts (`release.py`, `auto_release.py`, `android/build.py`, `make_icon.py`, `host/version.py`) | Not part of the runtime or installer payload; ADR-009 partial completion (§4.2, U7) |
| OBS-3 | `tools/auto_release.py` automates beta releases only; the helper path was not executed for 3.0.0 | Release driven by `tools/release.py`; live CI still U5/UNVERIFIED-3 |
| OBS-4 | `smoke_b2` launch failed in its first attempt; scenario-B two checks reclassified | `smoke_b2` ran while the stability instance held the single-instance mutex (`Local\DroidExtend.SingleInstance`), not a product defect; scenario B logged the expected Chinese update modal for the old vc72 client, so the two checks became `B_expected_update_modal_logged`/`B_expected_update_modal_chinese` (both PASS, raw_checks keep the original two false; `smoke.original.json` preserved) |
| OBS-5 | `docs/evidence/stage10/gates/clippy.txt` is 72 B | Contains stderr progress noise only; exit code 0 recorded in `exitcodes.txt` |
| OBS-6 | Gitignored old leftovers in the repo root (old `DroidExtend.exe` 6,256,706 B, `_internal/`, `tools/pybuild/`) | Not in `d35fb54`, not packed by the installer; clean before release |
| OBS-7 | `_runtime` cleanup not separately demonstrated in the upgrade fixture | Uses the same `[InstallDelete]` entry as `_internal` (`iss:225`) |
| OBS-8 | Real-window regression script `smoke_s10.py` prints `RESULT FAIL` | Window appeared in 0.15 s, screenshot complete, `exit_code 0`, graceful shutdown logs present; failure only because the script expects a `snapshot` log line that the log does not contain (false positive) |
| GAP-1 | `sync_autostart` behaviour has no automated test | Covered only by code review and MINOR-1 analysis; add tests with the follow-up fix |
| GAP-2 | Real installer upgrade chain has no automated regression | Low-privilege fixture covers the Inno mechanism; elevated 2.4.9 → 3.0.0 flow remains manual (U1) |
| GAP-3 | No-phone e2e does not cover mirror/streaming | Device `d1de99c4` was `RUNNING_LOCKED`; real mirror smoke and 40-minute streaming remain UNVERIFIED-2 |

### 11.3 Leftover items and follow-up (F1–F8)

| # | Leftover item | Note / proposed milestone |
| --- | --- | --- |
| F1 | Five GUI acts: `checkUpdate`, `installUpdate`, `linkspeed`, `cursorCheck`, `installUsbDriver` | Implement together with `dx-update` (scaffold since Stage 9) and wire into `dx-app gui`; meanwhile use CLI / batch / manual installer |
| F2 | `dx-update` update chain (check/download/signature verify/receipt/cancel/rollback) | Listed as a future milestone since Stage 9; GUI update actions stay `Unimplemented` until then |
| F3 | Python residue in build/release tooling (`release.py`, `auto_release.py`, `android/build.py`, `make_icon.py`, `host/version.py`) | Replace gradually with `xtask` subcommands (Stage 9 provides `verify-version`/`hash`/`build-info`/`build`/`release --dry-run`); completes the remaining ADR-009 part |
| F4 | Stage 6 `GAP-1` (`release_input` has no GUI caller) plus two-finger touch and post-unlock tap verification | Close with the GUI touch integration stage; listed as U2/U3 |
| F5 | Rust crates third-party licence list | Generate a `cargo metadata`/`cargo deny` licence report and update `第三方组件许可.txt` (U6) |
| F6 | Real UAC install/upgrade/uninstall drill and 2.4.9 coexistence cleanup | Two-snapshot VM (U1, U9); add screenshots and logs as evidence |
| F7 | Removing Python from `构建手机端 APK.bat` | Switch to `xtask` or a PowerShell wrapper for the `android/build.py` logic (or state the Python build-machine requirement) |
| F8 | CI run 50413151114 (`Rust CI` on release commit `68d2fa0`) ended `failure`: 3 `stage7_cli` tests assume a Chinese default UI on the English hosted runner (`dx-app/tests/stage7_cli.rs:966`, `:1001`, `:1261`) | Make the three assertions locale-independent (explicit `language` selection or accept localized strings) and re-run CI; the released assets are hash-verified and local gates passed, so this does not block 3.0.0 usage — fix in the next commit |


## 12. Acceptance conclusion

- **Acceptance conclusion: PASS (limited boundary)**. Within the boundary of "locally verifiable + no-phone GUI-only + synthetic upgrade fixture", Stage 10 meets its goal: default host switched to the Rust GUI (`dx-app gui` / `DroidExtend.exe` implies `gui`), Python runtime and legacy build chain removed from the product (`d35fb54` deletes 104 files; installer 41,548,413 B → 28,161,677 B), installer/autostart/shortcuts/frontend assets and build scripts synchronized, version bumped to `3.0.0` / `versionCode 76` (uncommitted); local gates all green (cargo test 1265 passed / 0 failed, `xtask check` 37 suites / 1265 passed, `verify-version` PASS 25 literals, Python 44 tests OK); the independent verifier re-ran consistently and returned **PASS (limited boundary)** with **no open BLOCKER/MAJOR**; MAJOR-1 (uninstall after upgrade wiping user data + `_internal` residue) fixed and closed via Inno 6.7.3 mechanism + fixture + rebuilt installer hash; licence file cleaned to 8 sections / 249 lines / 14,074 B; no-phone GUI smoke 38/38 PASS and 40-minute GUI stability PASS (80 samples, 7/7 interactions, RSS mean 24.76 MB / peak 25.05 MB, no crash); evidence archive, index and `Stage10-Evidence-and-Release.zip` generated.
- **Known limitations and open items**: verifier **MINOR-1 open** (`sync_autostart` global autostart side effect, not fixed this stage — §9, §11.1 R9); **MINOR-2 closed** (index rebuild); MINOR-3 reconciled. Structural boundaries: **five GUI acts unimplemented** (check/install update, speed test, cursor check, USB driver install) and **build/release tooling still Python (ADR-009 partially complete)**. **UNVERIFIED**: real UAC 2.4.9 → 3.0.0 upgrade/uninstall/`/DELETEUSERDATA` (UNVERIFIED-1/U1), 3.0.0 real-device mirror streaming and 40-minute real-device streaming (UNVERIFIED-2/U8, device `RUNNING_LOCKED`), real GitHub release and update check (UNVERIFIED-3), two-finger touch and post-unlock tap (U2/U3), etc. (§10).
- **Post-release backfill (completed 2026-12-19 07:52)**: `v3.0.0` was published at 07:48:42 +08 by `tools/release.py` — release commit `68d2fa0091d90679fc5ad2219fe6647dec982390`, annotated tag `v3.0.0` (`0cb4aa4b…`), Release id 488608897 at https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0 (`prerelease=false`), 6 assets whose API size/digest match local SHA-256, `latest` = `v3.0.0` with `v2.4.9` retained, and CI run 50413151114 completed `failure` due to 3 locale-dependent `stage7_cli` tests on the English runner (F8; local gates passed, assets hash-verified) (§7.5). **Published `dist/` copies and the ZIP are release-time snapshots; this `docs/` file is the post-release backfilled final text.**
- **Follow-up**: Stage 10 leftovers in §11.3 (F1–F7); release-note points in §12.1; rollback paths in §12.2.

### 12.1 Release-note points for 3.0.0

1. **3.0.0 stable**: default host switched to the Rust GUI (`dx-app gui`, WebView2); after installation `DroidExtend.exe` is the Rust program; Python runtime and legacy build chain removed; installer shrinks from ~41.5 MB to ~28.2 MB (41,548,413 B → 28,161,677 B).
2. Upgrade: in-place install removes the old 2.4.9 `_internal`/`_runtime` and discards the old uninstall undo log via `UninstallLogMode=overwrite`, so uninstalling 3.0.0 no longer wipes `settings.json` or other user data (`settings.json` additionally has a defensive backup/restore); shortcuts/autostart are rewritten with `gui`; other user data is kept by default, only `/DELETEUSERDATA` deletes user data and never `github.token`.
3. Android client `versionCode 76` / `versionName 3.0.0` (APK 162,083 B, SHA-256 `40AE4E42…FC1D`), compatible with the Stage 8 auth protocol.
4. Known limitations: check-update, install-update, speed test, cursor check and USB driver installation are unavailable in the GUI (show 「当前宿主不支持这项功能」); the `dx-update` update chain is not implemented — update by running the installer manually; starting the GUI with an isolated `--data-dir`/portable copy (and autostart off) may sync-clear the global autostart entry of the installed copy (verifier MINOR-1, to be fixed); two-finger touch and post-unlock tap are not verified on a real device; real UAC upgrade and real-device streaming are not re-verified; third-party notices are cleaned of old Python entries (8 sections / 249 lines) but still do not list Rust crates individually.
5. Rollback: `v2.4.9` installer and Release are retained; reinstall directly to roll back; VDD driver and mode table are kept.
6. Post-release backfill: §7.5 commit/tag/URL/asset hashes/CI are backfilled into the docs version after publication.

### 12.2 Rollback paths (summary)

- **User-level**: `dist/DroidExtend-Setup-2.4.9.exe` (41,521,304 B, 2026-11-30) and the `v2.4.9` GitHub Release are retained; 2.4.9 and 3.0.0 share the same AppId and default install directory, so reinstalling 2.4.9 is a direct rollback; old branches and tags are kept (ADR-009 retention list).
- **Rollback impact**: after rolling back, autostart/shortcuts are rewritten by the old installer; `{app}\settings.json` is the same data file and 3.0.0 did not change the configuration schema (ADR-005), so settings remain readable; VDD driver and mode table are not uninstalled.
- **Within 3.0.0**: the Rust GUI entry is `dx-app gui`, and every CLI subcommand is retained (`device`/`proto`/`session`/`display`/`media`/`input`/`--fix-display`); if the GUI fails to start, diagnose via CLI or `启动 DroidExtend.bat`; earlier `beta.*` exes and installers remain archived in `dist/`.
- **Release revocation**: if a blocking defect appears after publication, point GitHub Release `latest` back to `v2.4.9` and withdraw the 3.0.0 assets (`latest` = `v3.0.0` and `v2.4.9` retained were confirmed via the API at 07:49, §7.5).
- **Code-level**: before publication the changes sit in `d35fb54` / merge `26d8cf6`; reverting the merge restores the beta.10 tree. After publication a revert commit restores the Python host tree; `dist/*` artifacts stay available for re-upload.

## 13. Audit §10.7 report template mapping

| Audit §10.7 template item | Location in this report |
| --- | --- |
| Conclusion and scope / DoD mapping | §1.1–§1.3, §1.5, §12 |
| Stage goal and current state, gap (Python removal and residue) | §2.1–§2.3, §4.1–§4.2, §5.1 |
| Architecture and implementation (default host, entry, installer, build chain) | §2, §3, §4 |
| Tests and verification results (gates, real window, real device, stability, verifier) | §6, §7, §9 |
| Backfill record and fact sources | §14 |
| Deviations, observations, UNVERIFIED | §10, §11.1–§11.2 |
| Boundary, risks and rollback | §3.3, §11.1, §12.2 |
| Release and version facts (post-release backfill, 2026-12-19 07:52) | §7.3–§7.5, §8.1, §14 |
| Follow-up stage items | §11.3 |
| Evidence, reproduction and integrity | §8 |
| Audit and ADR mapping | §5 |
| Acceptance conclusion | §12 |

## 14. Backfill record (placeholders cleared)

All lead-fact and verifier-fact placeholders present in the draft (42 marker occurrences at 07:27) were cleared at 07:32. The remaining "pending publication — to be backfilled after release" fields were backfilled on 2026-12-19 07:52 from the GitHub API (release, assets, latest, CI) and the `tools/release.py` run record; this report contains no raw placeholder markers.

| Fact class | Final source |
| --- | --- |
| Gates (fmt / clippy / cargo test / xtask / Python) | `docs/evidence/stage10/gates/*` (`cargo-test.txt`, `xtask-check.txt`, `verify-version.txt`, `python-tests.txt`, `exitcodes.txt`) and the verifier's independent logs `tools/tmp/stage10-verify/gates-*.log` |
| Build artifacts and hashes | §7.3 (disk observation) and `verifier-report.md` (independent re-hash, §9); release notes `dist/notes-3.0.0.release.md` 18,995 B / 107 lines / `A0B6ED73…570CC1` |
| MAJOR-1 fixture | `docs/evidence/stage10/upgrade-fixture/` (`RESULT.md`, `fixture-output.txt`, logs of both scenarios) |
| No-phone GUI smoke and 40-minute stability | `docs/evidence/stage10/smoke/`, `docs/evidence/stage10/stability/` (source `D:\probe_test\stage10-e2e\evidence\`) |
| Independent verification | `docs/evidence/stage10/verifier-report.md` (§9) |
| Evidence index and archive | `docs/evidence/stage10/EVIDENCE-INDEX.md`, `docs/evidence/stage10/scripts/build_stage10_archive.py`, `dist/Stage10-Evidence-and-Release.zip`: final archive rebuilt 2026-12-19 07:45 (after the notes 5/5→7/7 fix and with `SUMMARY.md`/`INVENTORY.txt`); exact file count/size/SHA-256 of `EVIDENCE-INDEX.md` and `Stage10-Evidence-and-Release.zip` are in the release checksum table and `EVIDENCE-INDEX.md` (§8.1) |
| Independent verifier report | `docs/evidence/stage10/verifier-report.md` (40,470 B / 197 lines / `2327DEAD…63AB`, 07:39:07) |
| Release and CI | GitHub API (07:49–07:51): Release id 488608897 / tag `v3.0.0` / commit `68d2fa0` / 6 assets API-verified / `latest` = `v3.0.0` / CI run 50413151114 completed `failure` (3 locale-dependent `stage7_cli` tests, F8); publication record in `docs/evidence/stage10/release/release-record.md` (§7.5) |
| Published snapshots | `dist/Stage10-AcceptanceReport-en.md` 77,542 B `C258C76351630A9AFA79CBA13AFBF45A0467077C8B86472FB7CF2D6AAD052E92` (release-time copy, unchanged); `dist/Stage10-Evidence-and-Release.zip` 2,694,235 B `BC26A2055534E44304FB554BA637131FCF2780E1DE71EAA83B7F8E46F5B4A138` (published asset, not rebuilt) |

Release facts (release commit, tag, Release URL, uploaded asset sizes/hashes, CI run) were backfilled after publication on 2026-12-19 07:52 from live GitHub API responses and `tools/release.py` output. Published `dist/` copies and the ZIP are release-time snapshots; this `docs/` file is the post-release backfilled final text. The Chinese companion report is `docs/阶段10-3.0.0正式版与Python移除.md`.

## Stage 11 follow-up note (2026-12-19)

> This note was appended after stage 11 (3.0.1) completed. It does not alter the historical stage 10 results or published facts above.

- **F3 / F7 and OBS-10 (Python build/release tooling residue)**: stage 11 moved build, version bump, release and auto-release fully into Rust `xtask` (`cargo xtask build apk|exe|installer|all`, `set-version`, `bump`, `release`, `auto-release`) and deleted `host/version.py`, `tools/release.py`, `tools/auto_release.py`, `android/build.py`, `android/make_icon.py` and all Python tests; `构建手机端 APK.bat` now calls `xtask build apk`; the single version source is `[workspace.package] version` in `rust/Cargo.toml`. Python development-tool residue is closed (no Python in runtime or installer payload was already achieved in stage 10).
- **F8 (Rust CI failure after 3.0.0)**: the 3 failing `stage7_cli` tests were fixed in commit `9b92e4f` (tests tolerate `DX_SYSTEM_LANG=en`); `Rust CI` run `50436720304` succeeded on `9b92e4f`.
- **Runtime defect fixes (found by the stage 11 full real-device test)**: (1) mirror-mode cropping/zooming: `gui.rs` used `settings.width/height` (1920x1080) for mirror sessions, so the mirrored 2560x1600 display was captured only as its top-left 1920x1080; the fix captures/handshakes/maps touch at the mirrored display's native resolution (log `镜像模式：按被镜像显示器原始分辨率 2560x1600 输出，平板自适应显示`), and a real phone screenshot at 3200x2136 shows the complete 2560x1600 desktop (green-window bbox error 0/-1 px) with accurate touch mapping. (2) Settings-page checkbox desync: `pump()` in `dx-shell/web/app.js` returned early while `pumpInFlight`, so `renderNav` repainted from a stale snapshot; it is now a Promise with a `pumpAgain` loop ensuring at least one fresh snapshot after a set before repainting, real-device mirror60 47/47. Full real-device rounds (`real11_full.py`, `docs/evidence/stage11/real-full/`): mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22 (each phase also passed when run separately).
- **MINOR-1 (`sync_autostart` global autostart side effect)**: fixed in stage 11 — autostart entries are handled by `Owned` / `Foreign` ownership and an `AutostartSyncReason` (`Startup` / `UserAutostartOn` / `UserAutostartOff` / `SettingChanged`) state machine; an isolated/portable copy with `autostart=false` keeps another copy's entry and logs it, and only an explicit user enable writes the current exe; 7 new autostart unit tests. Real-device `real11_full.py --phase minor1` 22/22 PASS: non-elevated `schtasks /Create /SC ONLOGON /RL HIGHEST` returns `Access is denied`, so an explicit enable falls back to writing the current exe into `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` and logs `已设置开机自动启动：…`, and an explicit disable deletes it; foreign entries are kept and logged. See the ADR-005 stage 11 record in `docs/ADR.md` and the stage 11 report.
- **Boundaries still open**: real UAC install/upgrade/uninstall drills (non-elevated autostart now falls back to HKCU Run; real elevation/uninstall remains unverified), the `dx-update` update chain and install receipt, the 5 unimplemented acts (checkUpdate / installUpdate / linkspeed / cursorCheck / installUsbDriver), a third-party license inventory for Rust crates, and stage 6 multi-finger/lock-screen/SendInput boundaries; after closing and reopening the touch channel the first tap from the Android client only triggers a reconnect (same behavior in the 3.0.0 APK, not a 3.0.1 regression, recorded as a known limitation), following the unverified lists in §6 above and the stage 11 report.
- **Further reading**: stage 11 reports `docs/阶段11-构建发版迁移与3.0.1.md` and `docs/STAGE11_NATIVE_TOOLCHAIN_AND_3_0_1.en.md`; dev log `开发日志.md` / `CHANGELOG.en.md` §76–§77; release notes `dist/notes-3.0.1.release.md`.
---

*End of Stage 10 English report.*
