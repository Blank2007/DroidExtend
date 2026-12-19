# Stage 12 installer hotfix probe (lead-run, 2026-12-19 21:19–21:20)

Goal: independently exercise the 3.0.2 installer hotfix logic in a low-privilege, isolated probe (no UAC, no changes to `D:\DroidExtend`), and reproduce the original 2.4.9 failure.

- `old.iss` / `old-setup.exe`: same `[Setup]`/`[Files]` as the probe, **without** the hotfix code (stock Inno Setup 6.7.3 validation).
- `probe.iss` / `probe-setup.exe`: includes `hotfix.inc`, extracted verbatim from `tools/installer/DroidExtend.iss` L327–400 (`NormalizeInstallDir`, `IsUsableInstallDir`, `PreviousInstallDir`, `InitializeWizard`), with the AppId replaced by `{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE}` and `PrivilegesRequired=lowest`.
- `matrix.iss` / `matrix-setup.exe`: calls `IsUsableInstallDir` on 19 paths and logs the verdicts (`logs/matrix.log`).
- `run_probe.ps1`: runs the 6 cases; raw setup logs are in `logs/`; structured results in `results.json`.

## Results (all 6 cases as expected)

| Case | /DIR= | exit | Installed to | Note |
|---|---|---|---|---|
| matrix | `...\out\matrix-target` | 0 | `...\out\matrix-target` | 19/19 `IsUsableInstallDir` verdicts match Inno rules |
| old_rootdir | `D:\` | **1** | — | reproduces the user's 2.4.9 failure: `You must enter a full path with drive letter` |
| probe_rootdir_prev | `D:\` | **0** | `D:\probe_test\stage12-probe\prev-install` | `Ignoring unusable /DIR value "D:\"; installing to "…\prev-install" instead.` |
| probe_rootdir_default | `D:\` | **0** | `%LOCALAPPDATA%\Programs\DroidExtendProbe12` | no registry key → fallback to default; log line present; cleaned up afterwards |
| probe_valid_dir | `...\explicit` | 0 | `...\explicit` | valid `/DIR=` untouched (no `Ignoring` line) |
| old_valid_dir | `...\old-valid` | 0 | `...\old-valid` | control: stock Inno accepts a normal `/DIR` |

The real 3.0.2 Setup was also run against the real 2.4.9 install in `D:\DroidExtend` with `/DIR=D:\` and UAC — see `../upgrade-final/` (exit 0, 6.12 s, log line `Ignoring unusable /DIR value "D:\"; installing to "D:\DroidExtend" instead.`).
