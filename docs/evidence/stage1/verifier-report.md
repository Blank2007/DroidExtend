# Stage 1 Verification Report

- Stage: 1 (Rust workspace and application skeleton)
- Branch: rust-rewrite
- Verifier: stage1-verifier (task-14)
- Date: 2026-12-15
- Overall verdict: PASS. No blocking, high, or medium defects were found. One low-severity interoperability observation (OBS-1), one informational note (OBS-2), one deferred UI item (GAP-1), and two environment-limited unverified items are recorded in section 7.

## 1. Scope and method

The verifier wrote only the three deliverables assigned by task-14 and did not modify production code or create a git commit. Verification used the public API of `dx-core` through integration tests, the real compiled `dx-app.exe` through black-box subprocess tests, and the unchanged Python host modules `host/paths.py` and `host/settings.py` imported through the `host` and `host/webui` paths.

| Item | Value |
| --- | --- |
| Host OS | Windows, PowerShell 7 (pwsh) |
| Python | 3.14.7 |
| Rust | rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0c 2026-11-05) |
| Workspace version | 3.0.0-beta.1 |
| Toolchain pin | rust/rust-toolchain.toml: channel 1.100.1, profile minimal, components rustfmt and clippy |
| Dependency mode | cargo --offline against the pre-populated local cache |
| Git | Not installed or not on PATH in the verifier environment; VCS checks are listed as unverified |
| Temp isolation for cargo test | TEMP and TMP set to rust/target/test-tmp (already present) because temp writes outside the allowed path failed with OS error 5 |
| dx-app execution | The built exe was copied to a temp directory outside the workspace before each run; the workspace copy cannot write outside the workspace (OS error 5) |
| Real user data | Never touched; every interop test isolated DROIDEXTEND_HOME, USERPROFILE, HOME, LOCALAPPDATA, TEMP, and TMP under a temp tree with sentinel files checked before and after |

### Deliverables

| Path | Purpose | Size |
| --- | --- | --- |
| rust/dx-core/tests/stage1_contract.rs | Public-API contract tests for `dx-core` | 2505 lines, 48 tests |
| tests/test_rust_settings_interop.py | Black-box Rust/Python settings interoperability tests; stdlib only; skips when dx-app.exe is absent | 826 lines, 13 tests |
| docs/evidence/stage1/verifier-report.md | This report | - |

Note: `docs/evidence/stage1/` already contained other stage-1 evidence files created by other stage participants before this report; the verifier added only this report and did not edit those files.

## 2. Commands and test counts

| Step | Command | Working directory | Exit | Result |
| --- | --- | --- | --- | --- |
| Format | cargo fmt --all -- --check | rust | 0 | Clean |
| Lint | cargo clippy --workspace --all-targets --offline -- -D warnings | rust | 0 | Clean, finished dev profile |
| Rust tests | cargo test --workspace --all-targets --offline | rust | 0 | 237 passed, 0 failed, 0 ignored |
| Interop tests | python -B -m unittest tests.test_rust_settings_interop -v | repository root | 0 | 13 tests, OK |
| Full Python suite | python -B -m unittest discover -s tests -t . | repository root | 0 | 207 tests, OK |
| Skip fallback check | Python import with dx-app.exe masked from os.path.isfile | repository root | 0 | 13 tests discovered, 13 skipped, OK |
| Real dx-app smoke | Copied debug dx-app.exe in temp dir with --data-dir, --config, --legacy-settings, --json | temp directory | 0 | ok true, 47 known keys, schema_version 1 |

Rust test breakdown for the 237 passing tests: dx-app 18 unit tests, dx-core 131 unit tests, stage1_contract 48 integration tests, xtask 16 unit tests, and 3 unit tests in each of the eight skeleton crates dx-device, dx-display, dx-input, dx-media, dx-protocol, dx-session, dx-shell, and dx-update (24 total).

The full Python discovery run includes the 13 new interop tests plus the pre-existing suite. The interop suite returns `unittest.skipUnless` skips (not failures) when no dx-app executable can be found.

## 3. Requirement result summary

| Area | Status | Evidence |
| --- | --- | --- |
| Fixture loading and legacy migration | PASS | fixture load, migrate, backup, and known-key tests in stage1_contract.rs; interop legacy migration test |
| Schema v1 strict parsing, defaults, types, ranges, enums | PASS | 47 known keys including schema_version; v1 strict bool/int/enum/string tests; canonical JSON formatting tests |
| Legacy tolerance and one-time pointer_default migration | PASS | legacy scalar tolerance and invalid fallback tests; legacy pointer migration test; fixture migration preserves draw_mouse false and pointer_default true |
| Unknown keys preserved, including nested values and session-only keys | PASS | unknown_keys_are_preserved_verbatim; interop five unknown keys including future_key nested list and spatial_aq, gop, monitor, auto_launch; known keys not duplicated into extra |
| Corrupt main file quarantine and .bak restore | PASS | corrupt fallback, valid backup restore, invalid backup rejection tests; interop checks corrupt quarantine bytes and .bak preservation |
| Higher schema_version read-only | PASS | higher schema load read-only test; save refusal test; interop schema_version 99 leaves bytes unchanged and --save exits 1 |
| Atomic save, .bak creation, concurrent save | PASS | save creates backup, never backs up corrupt main, concurrent saves serialize; interop checks .bak equals pre-save bytes and no temp leftovers |
| Path resolver, old data migration, old TEMP cleanup, log rotation, version ordering, i18n, notify, error display | PASS | 35 path tests, logger rotation tests, 3.0.0-beta.1 ordering tests, language resolution tests, seven notify kinds, error display tests; interop default-startup migration and temp cleanup test |
| Old Python load/save interoperability and isolation | PASS | 13 interop tests: fixture migration, Python save then Rust save then Python read, unknown keys, canonical bytes, read-only, exit codes, sentinel guard tree unchanged |
| CLI usage and exit codes | PASS | --version, --help, --json, usage error exit 2, runtime error exit 1, read-only save exit 1, target unmodified on error |
| Build and CI baseline | PASS locally | fmt, clippy -D warnings, cargo test all targets, pinned toolchain, Cargo.lock present, workflow file present; remote CI run unverified |
| Settings-page hint for migration or corrupt result | DEFERRED | UI arrives in a later stage per ADR-005; only startup log and CLI report exist in stage 1 |

## 4. ADR-005 clause-by-clause check

Reference: docs/ADR.md:139-165 (ADR-005). Status values: PASS means verified locally, DEFERRED means explicitly assigned to a later stage, UNVERIFIED means not provable with available tooling.

| ADR-005 clause | Status | Evidence |
| --- | --- | --- |
| Schema v1 with schema_version and 47 known keys (44 frozen host keys plus restored theme and auto_extra) | PASS | rust/dx-core/src/settings.rs:55,110; frozen_key_tables_match_contract; defaults_cover_all_known_keys_and_frozen_values; interop asserts known_keys 47 and exactly the 47 canonical keys on disk |
| The 44 frozen keys keep their types, defaults, and valid ranges | PASS | v1_strict_booleans_and_integers; v1_enums_and_string_fields; legacy mode tests; interop fixture migration matches all 44 fixture values |
| theme and auto_extra are restored | PASS | defaults test asserts theme auto and auto_extra empty; interop save test asserts theme dark and auto_extra extra-marker survive both report and disk |
| Strict v1 validation of booleans, integers, ranges, and enums | PASS | v1 strict tests reject wrong types and out-of-range values; schema_version_shape_errors; malformed schema versions rejected on save |
| Legacy files tolerate old Python scalar shapes and apply the one-time pointer_default migration | PASS | legacy_mode_accepts_python_style_scalars; legacy_mode_falls_back_on_invalid_scalars; legacy_pointer_default_migration_rules; settings.rs:1138-1143; interop fixture yields draw_mouse false, pointer_default true |
| Unknown keys are preserved verbatim and written back | PASS | unknown_keys_are_preserved_verbatim; interop unknown keys future_key (nested list with int, float, unicode string, bool, null), spatial_aq, gop, monitor, and auto_launch survive save; no synthetic extra key is written |
| Known keys are not duplicated into the extra map | PASS | defaults and parse tests assert known keys stay typed fields; interop asserts the raw saved object has exactly 47 known keys plus declared unknowns and no extra member |
| Higher schema_version opens read-only and is never overwritten | PASS | higher_schema_versions_load_read_only; save_refuses_read_only_and_malformed_schema_versions; interop schema_version 99 reports read_only true, issues higher_schema_read_only and unknown_key_preserved, --save exits 1, stderr contains read-only, file bytes unchanged, no .bak, corrupt, or temp files created |
| Save is atomic using temp plus rename and creates .bak before replacing the target | PASS | save_creates_backup_and_atomic_file; interop checks .bak equals exact pre-save bytes and saved.backup_path points to settings.json.bak; no .settings temp leftovers |
| A corrupt main file is quarantined, reported, and never silently overwritten | PASS | corrupt_settings_without_backup_falls_back_to_defaults; corrupt_settings_restore_valid_backup_with_issues; corrupt_settings_reject_invalid_backup; interop asserts settings.json.corrupt-* created once with exact corrupt bytes, main and .bak untouched, issues corrupt_quarantined plus backup_restored or backup_rejected |
| A valid .bak restores; an invalid .bak falls back to defaults with explicit issues | PASS | corrupt restore and reject-invalid-backup tests; interop both cases including source backup and source corrupt_fallback |
| Migration failure keeps the original files and never overwrites silently | PASS | migrate_legacy_settings_rules; interop target-exists skip leaves target and legacy bytes unchanged; old data migration failure keeps pointer |
| Old data directory restore honors the ~/.droidextend data_dir.txt pointer, copies old data files, and removes the pointer on success | PASS | path_resolver_pointer_and_boot_log_candidates; migrate_old_data_dir_copies_files_and_removes_pointer; migrate_old_data_dir_never_overwrites_existing_target_files; interop default startup moves DroidExtend.log and vdd_off.log, reports missing source items, removes the pointer, and keeps source copies |
| Old TEMP cleanup removes only known leftovers | PASS | clean_old_temp_removes_only_known_items; interop removes droidextend_update and droidextend_vdd_elevate.ps1 while keeping unrelated.txt |
| Migration result is written to the startup log | PASS | log_options default and level parsing; logger header, filtered entries, and rotation tests; interop asserts the log contains the version line, legacy migration line, settings loaded line, dx-app header, and old log line |
| Migration or corruption failure is reported with an explicit log or user hint | PASS for CLI and report; UNVERIFIED for failure-path disk log | Interop checks explicit stderr, JSON error, and issue codes on read-only and runtime errors; failure-path disk log line was not separately asserted |
| Result is surfaced on the settings page | DEFERRED | No settings page exists in stage 1; ADR-005 schedules the UI hint for a later stage |
| Old Python host/settings.py can still read and write the schema v1 file | PASS with OBS-1 | Interop 13 tests; pointer_default nuance recorded as OBS-1 |

## 5. ADR-012 stage 1 baseline check

Reference: docs/ADR.md:330-356 (ADR-012).

| ADR-012 clause | Status | Evidence |
| --- | --- | --- |
| Use rustup with the x86_64-pc-windows-msvc target on windows-latest | PASS in configuration | .github/workflows/rust.yml job rust runs on windows-latest and uses dtolnay/rust-toolchain@master with toolchain 1.100.1; local rustc 1.100.1 MSVC build passes all tests |
| rust-toolchain.toml pins the version and rustfmt plus clippy components | PASS | rust/rust-toolchain.toml:4-7 declares channel 1.100.1, profile minimal, components rustfmt and clippy; note the file lives at the rust workspace root rather than the repository root, matching the CI working-directory rust |
| Cargo.lock is committed | PRESENT; VCS TRACKING UNVERIFIED | rust/Cargo.lock exists (3733 bytes); rust/.gitignore ignores only /target; git is unavailable so index tracking cannot be confirmed |
| CI runs fmt, clippy, and tests on Windows | WORKFLOW PRESENT; REMOTE RUN UNVERIFIED | .github/workflows/rust.yml runs cargo fmt --all -- --check, cargo clippy --workspace --all-targets -- -D warnings, cargo test --workspace --all-targets, dx-app --version and --help, and xtask version and check; the same commands were run locally and passed |
| Minimal program compiles with real unit test output | PASS | dx-app and workspace build; 237 tests pass including 48 stage1_contract tests, 18 dx-app tests, and 16 xtask tests |
| Release pipeline remains untouched | NOT VERIFIED by VCS diff | tools/release.py exists with mtime 2026-12-15 12:37, before the stage-1 Rust files (22:14 onward), and the verifier did not modify it; no git diff is available to prove branch history |
| Full release build is deferred to stage 9 | DEFERRED | Out of stage 1 scope |

## 6. Real dx-app output sample

Captured from a copied debug `dx-app.exe` run in a temp directory with isolated environment variables, `--data-dir`, `--config`, `--legacy-settings tests/fixtures/settings-2.4.9.json`, and `--json` (exit code 0). The settings object below is abbreviated to the focus keys; the full saved file contains all 47 known keys and is asserted byte-for-byte canonical by the interop tests.

```json
{
  "data_dir": "C:\\Users\\15530\\AppData\\Local\\Temp\\dx-verifier-sample\\data",
  "issues": [],
  "known_keys": 47,
  "legacy_migration": {
    "issues": [
      {
        "code": "legacy_migrated",
        "key": null,
        "message": "settings document without schema_version (or with version 0) was migrated to schema v1 in memory"
      }
    ],
    "legacy_path": "C:\\Users\\15530\\AppData\\Local\\Temp\\dx-verifier-sample\\legacy.json",
    "migrated": true,
    "skipped_reason": null,
    "target_path": "C:\\Users\\15530\\AppData\\Local\\Temp\\dx-verifier-sample\\data\\settings.json"
  },
  "log_error": null,
  "log_path": "C:\\Users\\15530\\AppData\\Local\\Temp\\dx-verifier-sample\\data\\DroidExtend.log",
  "log_written": true,
  "ok": true,
  "old_data_migration": null,
  "read_only": false,
  "saved": null,
  "schema_version": 1,
  "settings": {
    "auto_extra": "",
    "custom_res": "1",
    "draw_mouse": false,
    "height": 1200,
    "hz": 90,
    "pointer_default": true,
    "pos_x": -120,
    "pos_y": 45,
    "position": "custom",
    "schema_version": 1,
    "theme": "auto",
    "update_offered": "2.4.8+2.4.8",
    "width": 1920,
    "window": "1000x700+80+60"
  },
  "settings_path": "C:\\Users\\15530\\AppData\\Local\\Temp\\dx-verifier-sample\\data\\settings.json",
  "source": "file",
  "stage": 1,
  "stage_name": "workspace-and-skeleton",
  "temp_cleanup": null,
  "version": "3.0.0-beta.1"
}
```

Observed CLI contracts verified by the interop suite:

- `--version` prints `DroidExtend 3.0.0-beta.1 (stage 1: workspace-and-skeleton)`; `--version --json` emits the stage summary; `--help` and `-h` print usage including `--legacy-settings`.
- Unknown arguments, a positional argument, a missing option value, and an unknown option with `--save` exit 2 with empty stdout and stderr starting `dx-app: ` and containing `USAGE:`; the target file is untouched and no `.bak` is created.
- A runtime error (data directory path is a regular file) exits 1 with JSON `ok: false` and an error containing `cannot create data directory`; the target is untouched.
- `--save` on a schema_version 99 file exits 1 with stderr containing `read-only` and JSON `ok: false`; no `.bak`, `.corrupt-*`, or temp files are created.
- Canonical on-disk JSON matches the old Python host format: UTF-8 without BOM, LF line endings, two-space indent, sorted keys, `ensure_ascii=false`, and no trailing newline.
- Explicit `--data-dir`, `--config`, and `--legacy-settings` never touch the default user profile or old data pointers; default startup with an isolated environment migrates the pointer and cleans old TEMP items while leaving the guard tree unchanged.

## 7. Issues, gaps, and unverified items

| ID | Severity | Location | Finding | Reproduction and disposition |
| --- | --- | --- | --- | --- |
| OBS-1 | Low (interoperability note, not a Rust defect) | host/settings.py:186-188; rust/dx-core/src/settings.rs:304,1138-1143; tests/test_rust_settings_interop.py:726-817 | Old Python `settings.load()` re-applies its one-time pointer migration to any existing file whose `pointer_default` is falsy. After Rust default startup writes a v1 defaults file with `pointer_default: false`, old Python reports `pointer_default: true` in memory while Rust reads false; `draw_mouse` remains true. A legacy file without schema_version is migrated by Rust to draw_mouse true and pointer_default true as intended, and a v1 file with explicit draw_mouse false keeps it. | Start dx-app with an empty data directory (auto-save v1 defaults), then import host.settings with paths.set_data_dir pointing at that data directory: loaded pointer_default is True while the file says false. No stage-1 code change requested; frozen default must stay false. The cutover stage should account for this old Python quirk. |
| OBS-2 | Info | rust/dx-app/src/cli.rs; tests/test_rust_settings_interop.py:221-290 | After `--legacy-settings` migration the target is a clean schema v1 file, so the top-level `issues` array is empty and the `legacy_migrated` issue appears only under `legacy_migration.issues`. | Run dx-app with `--legacy-settings fixture --json`: `issues` is `[]` and `legacy_migration.issues` contains `legacy_migrated`. Consistent with the CLI model; UI consumers must read both arrays. |
| GAP-1 | Deferred | docs/ADR.md:139-165 | The settings-page hint for a migration or corruption result does not exist yet; stage 1 exposes the startup log and CLI report only. | ADR-005 assigns the settings-page hint to a later UI stage. Not a stage-1 defect. |
| UNVERIFIED-1 | Environment limitation | rust/Cargo.lock, tools/release.py | Git is not installed or on PATH, so Cargo.lock tracking and the absence of release pipeline changes in the branch history cannot be proven by diff. | Checked file existence, sizes, mtimes, and rust/.gitignore (only /target). The verifier wrote only the three allowed deliverables. Recheck with git in an environment that has it. |
| UNVERIFIED-2 | Environment limitation | .github/workflows/rust.yml | The GitHub Actions workflow was not executed on a remote runner; only local equivalents were run. | Local fmt, clippy -D warnings, cargo test --workspace --all-targets, and binary smoke all pass with the pinned 1.100.1 toolchain. Confirm on the next push to main or rust-rewrite. |
| UNVERIFIED-3 | Minor coverage gap | rust/dx-core/src/log.rs or startup failure paths | The failure-path disk log line for corrupt or unreadable settings was not separately asserted; explicit CLI stderr, JSON error, and issue codes are asserted. | Add a focused log assertion when the UI/reporting stage consumes those codes. |

No High, Medium, or blocking defects were found in the stage-1 Rust code or in the old Python interoperability surface.

## 8. Verified versus unverified scope

Verified locally:

- All 48 `dx-core` public-API contract tests, all 237 Rust workspace tests, all 13 Rust/Python interop tests, and the full 207-test Python discovery suite pass.
- Unchanged old Python `host/paths.py` and `host/settings.py` read a Rust-migrated v1 file, save a 44-key legacy file that Rust upgrades, and read the Rust-saved file back with all values equal.
- Unknown keys and session-only keys survive Rust load and save without duplication into an extra map; schema_version, theme, and auto_extra are written with the right values.
- Corrupt main quarantine, valid backup restore, invalid backup fallback, higher-version read-only behavior, backup creation before save, canonical atomic output, concurrent save serialization, and exit codes 0, 1, and 2.
- Path resolution and old data directory migration with pointer handling, old TEMP cleanup, log rotation and formatting, version comparison including 3.0.0-beta.1, i18n, notification categories, and error display texts.
- The interop skip fallback: when `dx-app.exe` is not discoverable, 13 tests are skipped without failure.

Not verified or deferred:

- Remote GitHub Actions execution and git-tracked file changes (UNVERIFIED-1 and UNVERIFIED-2).
- Failure-path startup log line for corrupt or read-only settings (UNVERIFIED-3).
- Settings-page UI hint (GAP-1, later stage) and the stage-9 full release build.
- Real user profile directories were intentionally never modified; isolation was enforced with sentinel files and isolated environment variables.
