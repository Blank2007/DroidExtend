# Upgrade uninstall-log fixture (verifier MAJOR-1)

Date: 2026-12-19 07:12 +08. Tool: Inno Setup 6.7.3 (`%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`).

## What it proves

Inno Setup does **not** run the old uninstaller before installing an upgrade. By default (`UninstallLogMode=append`) the new installer appends its undo records to the existing `unins000.dat`, and the uninstaller executes the old records too. 2.4.9's log contains `{app}\*`, `{app}\settings.json` and `{localappdata}\DroidExtend` in `[UninstallDelete]`, so uninstalling after an upgrade would delete user data even without `/DELETEUSERDATA`.

`tools/installer/DroidExtend.iss` now sets `UninstallLogMode=overwrite` (the new installer replaces the old `unins000.dat` with its own records via `fdCreateAlways`; same filename, no orphan log) and adds `[InstallDelete]` for the legacy `{app}\_internal` (Python runtime) and `{app}\_runtime` (WebView2/CLR cache).

## Fixture setup

- Same `AppId` `{{11111111-2222-3333-4444-555555555555}}`, `PrivilegesRequired=lowest`, `CreateUninstallRegKey=no`, silent installs/uninstalls under `D:\probe_test\stage10-fixture\run\`.
- `old.iss` (v1): installs `DroidExtend.exe` and `_internal\python314.dll`; `[UninstallDelete]` = `{app}\settings.json` + `{app}\*` (mirrors 2.4.9's catch-all).
- `new.iss` (v2): `UninstallLogMode=overwrite` + `[InstallDelete]` `{app}\_internal`; installs only `DroidExtend.exe`.
- `ctrl.iss` (v2 control): identical to `new.iss` but **without** `UninstallLogMode=overwrite` (same AppId), to reproduce MAJOR-1.
- Each scenario: install v1 → create `settings.json`, `DroidExtend.log`, `data_dir.txt` → install v2 over same dir → run `unins000.exe` silently.

## Result (`fixture-output.txt`, 2026-12-19 07:12:46 +08)

| Check | with_overwrite (`new.iss`) | without_overwrite (`ctrl.iss`) |
|---|---|---|
| install2 log line | `Will overwrite existing uninstall log: ...unins000.dat` | `Will append to existing uninstall log: ...unins000.dat` |
| `_internal` before upgrade | True | True |
| `_internal` after upgrade | **False** (removed by `[InstallDelete]`) | False (control also has `[InstallDelete]`) |
| settings.json after upgrade | True | True |
| settings.json after uninstall | **True (kept)** | **False (deleted by old log)** |
| DroidExtend.log after uninstall | **True (kept)** | False (deleted) |
| data_dir.txt after uninstall | **True (kept)** | False (deleted) |
| DroidExtend.exe after uninstall | False (removed) | False (removed) |
| exit codes (v1 install, v2 install, uninstall) | 0, 0, 0 | 0, 0, 0 |

Verdict: **OK** — overwrite discards the old 2.4.9-style undo log and preserves user data; the no-overwrite control reproduces MAJOR-1. Logs are under `with_overwrite/` and `without_overwrite/`.

## Limits

- Mechanism proof uses a reduced fixture with `PrivilegesRequired=lowest`; the real `DroidExtend-Setup-3.0.0.exe` (admin/UAC) was not run over a real 2.4.9 installation in this session (see verifier report UNVERIFIED).
- Cleanup of legacy `{app}\_internal` / `{app}\_runtime` is verified for `_internal` in this fixture (the same `[InstallDelete]` directive covers both); real 2.4.9 install content was matched from `git show v2.4.9:tools/installer/DroidExtend.iss` `[Files]`/`[UninstallDelete]`.

## Artifacts

- `old.iss`, `new.iss`, `ctrl.iss`, `run_fixture.py`, `fixture-output.txt`
- `with_overwrite/{install1.log,install2.log,uninstall.log}`
- `without_overwrite/{install1.log,install2.log,uninstall.log}`
- Full working copy: `D:\probe_test\stage10-fixture`