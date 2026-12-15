# DroidExtend Stage 1 Acceptance Report (Rust Workspace and Application Skeleton)

> Date: 2026-12-15 | Workspace version: `3.0.0-beta.2` (`3.0.0-beta.1` during Stage 1 implementation; bumped for the post-acceptance prerelease backup) | Branch: `rust-rewrite` (base `3636bb4`) | Stage tag: `stage1-workspace-skeleton` (pushed) | Status: **Stage 1 accepted (2026-12-15); prerelease backup [v3.0.0-beta.2](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.2) uploaded; Stage 2 in progress; release pipeline not replaced, 2.4.9 remains the stable release**.
> Chinese original: [阶段1-工作区与应用骨架.md](阶段1-工作区与应用骨架.md) (Chinese). Related documents: [Rust migration audit](RUST_AUDIT.en.md), [ADR](ADR.en.md), [configuration freeze](STAGE0_CONFIG_FREEZE.en.md), [Stage 0 acceptance report](STAGE0_ACCEPTANCE.en.md), [Stage 1 verifier report](evidence/stage1/verifier-report.md).
> Evidence: `docs/evidence/stage1/`; real-run scratch directory: `D:/probe_test/stage1_real/` (not committed); this stage publishes a prerelease backup v3.0.0-beta.2 (section 2.7), not a new stable release.

## 1. Conclusion

### 1.1 Overall verdict

- **PASS (accepted by the user on 2026-12-15, m52619)**. Every Stage 1 scope item and DoD in audit section 9.1 is met: `dx-core` implements settings schema v1 (with legacy migration, corruption quarantine, backup, and concurrent-save serialization), paths and old-data migration, logging, clock, errors, version, i18n, and notification types; `dx-app` is upgraded from a placeholder banner to a minimal program demonstrating load/migrate/save/log/version; `rust-toolchain.toml` pins the toolchain and Rust CI matches local commands; the release pipeline is untouched.
- **Test results**: Rust workspace **237 passed / 0 failed / 0 ignored** (23 test suites): `dx-core` unit 131, public API contract 48 (added by the verifier), `dx-app` 18, `xtask` 16, and 3 each in the eight later crates. `cargo fmt --check`, `cargo clippy --all-targets -D warnings`, `cargo xtask check` (23 suites / 237 passed), and `cargo build -p dx-app --release` all pass. Python full suite: **207 tests OK** (194 existing + 13 new Rust/Python interop tests).
- **Independent verification**: verifier `stage1-verifier` (task-14) verdict **PASS**, with no High/Medium/blocking defects; it produced 48 contract tests, 13 interop tests, and the English [verifier report](evidence/stage1/verifier-report.md). One low interoperability observation (OBS-1, old Python `pointer_default` read-back), one info note (OBS-2), one deferred item (GAP-1, settings-page hint), and three environment-limited unverified items are recorded in section 4.
- **Old version unaffected**: hashes of the installed `D:/DroidExtend/DroidExtend.exe` and its `settings.json` are unchanged; old 2.4.9 was launched under an isolated data directory up to the first-run terms dialog (`v2.4.9`); the pre-existing Python suite still passes; the Stage 1 body (`3636bb4..d96fb39`) did not change `host/`, `tools/release.py`, `android/`, or `.github/workflows/ci.yml`; the prerelease backup `v3.0.0-beta.2` is uploaded (section 2.7), and `releases/latest` remains 2.4.9.
- **Acceptance and next steps**: the user accepted Stage 1 on 2026-12-15 (accepting section 4 deviations, UTC logging, and handling OBS-1/OBS-2 at cutover); Stage 2 (`dx-device`, section 5) has started. Stage 1 commits and tags are pushed and GitHub Actions Rust CI passed (section 6.3).

### 1.2 Audit section 9.1 Stage 1 scope and DoD mapping

| Requirement | Deliverable | Status | Evidence |
| --- | --- | --- | --- |
| 10 crate shells + xtask skeleton | 11 members retained; `dx-core`/`dx-app` implemented for Stage 1; the other eight `dx-*` crates stay zero-dependency shells | Done | `rust/Cargo.toml`, crate `lib.rs` files; 237 tests |
| `dx-core` settings, paths, logging, clock, errors, version unit tests | All eight modules implemented; 131 `dx-core` unit tests | Done | Sections 2.2-2.4, 3.1; `rust/dx-core/src/` |
| Minimal executable | `dx-app` CLI (`--version/--help/--json/--save/--data-dir/--config/--legacy-settings/--migrate-*/--no-migrate/--log/--no-log`) | Done | Section 2.5; `dx-app-version.txt`, `dx-app-help.txt`, real-run JSON |
| CI `cargo fmt --check` / `clippy -D warnings` / `test` | `.github/workflows/rust.yml` pins `1.100.1` and runs fmt/clippy/test, `dx-app` smoke, and `xtask version/check` | Done (local all pass; remote Rust CI passed on 0d7c79b) | Section 2.6, 3.7, 6.3; `github-actions-rust-ci-0d7c79b.json` |
| Do not replace release | Stage 1 body did not change `tools/release.py`, `host/`, `android/`, or `.github/workflows/ci.yml`; `xtask` is not wired into release; the post-acceptance prerelease only bumps version identifiers (section 2.7) | Done | Section 6.3; `git diff 3636bb4 d96fb39` only touches Rust/tests/docs |
| Existing settings fixture round-trips identically | All 44 frozen keys retained plus schema v1 `schema_version`/`theme`/`auto_extra`; `tests/fixtures/settings-2.4.9.json` loads and saves with all 44 values equal | Done | Section 3.2, 3.3; contract and interop tests |
| Corrupt/migration/concurrent-save tests | Corruption quarantine + `.bak` restore/reject, old-layout migration, legacy settings migration, in-process concurrent save serialization | Done | Section 3.1-3.4; `settings.rs` 36 tests, `paths.rs` 35 tests, 48 contract, 13 interop |
| Minimal program compiles and prints real test/CLI output | Debug/release builds; real `--version`/`--help`/`--json` output; real config migration and old-directory migration exercises | Done | Section 3.4, 6 |
| Old version unaffected | Installed hashes unchanged, old 2.4.9 launches, old Python suite passes; only prerelease backup `v3.0.0-beta.2` was created (`latest` remains 2.4.9) | Done | Section 3.5, 2.7 |

### 1.3 Deliverables

| Category | Deliverable | Notes |
| --- | --- | --- |
| Settings and migration | `rust/dx-core/src/settings.rs` | Schema v1, 47 known keys, strict/legacy parsing, ranges and enums, unknown-key preservation, higher-schema read-only, corruption quarantine, `.bak`, atomic save with in-process lock |
| Paths and old data | `rust/dx-core/src/paths.rs` | `PathResolver`, data-dir usability and `DROIDEXTEND_HOME`, old `data_dir.txt` migration, old TEMP cleanup, legacy settings migration, boot-log candidates |
| Foundations | `rust/dx-core/src/{log,clock,error,version,i18n,notify,lib}.rs` | 2 MiB rotating log, UTC clock, error type, SemVer, language resolution, seven notification kinds |
| Minimal program | `rust/dx-app/src/{cli,lib,main}.rs` | CLI parsing, JSON report, default startup order, exit codes 0/1/2 |
| Toolchain and automation | `rust/rust-toolchain.toml`, `rust/Cargo.lock`, `rust/xtask/src/main.rs`, `.github/workflows/rust.yml` | Pinned `1.100.1` + rustfmt/clippy; `xtask version/check` updated to Stage 1; CI matches local |
| Tests | `rust/dx-core/tests/stage1_contract.rs` (48), `tests/test_rust_settings_interop.py` (13), per-module unit tests | Written by the independent verifier |
| Documentation | This report and its Chinese mirror; `docs/ADR.md`/`ADR.en.md`, `rust/README.md`/`README.en.md`, root README, `开发日志.md`/`CHANGELOG.en.md` section 57 | Bilingual pairs |
| Evidence | `docs/evidence/stage1/` | Real-run JSON/logs, old 2.4.9 launch screenshot, verifier report, gate summary, prerelease smoke/asset/CI records |

### 1.4 Explicitly out of scope

- No capture, encoding, transport, decoding, touch, virtual display, updater, or WebView2 UI; those remain in the old Python 2.4.9 implementation and migrate in Stages 2-8.
- No replacement of `tools/release.py`, `android/build.py`, or the installer; `xtask` still only has `version` and `check`.
- Python implementation is not deleted; install directory `D:/DroidExtend` is not modified.
- The settings-page migration/corruption hint (GAP-1) arrives with the Stage 7 UI; Stage 1 provides startup logs and the CLI report only.

## 2. Architecture and implementation

### 2.1 Workspace, toolchain, and dependencies

- **Toolchain**: `rust/rust-toolchain.toml` pins `channel = "1.100.1"`, `profile = "minimal"`, `components = ["rustfmt", "clippy"]`; locally verified `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`, target `x86_64-pc-windows-msvc`. `rust-version = "1.74"` remains only a minimum declaration.
- **Dependencies**: `dx-core` adds `serde = 1` (derive) and `serde_json = 1`; the other ten members keep zero external dependencies; `dx-app` reuses `dx_core::serde_json` and adds none. `Cargo.lock` is committed (3733 bytes) and pins serde 1.0.230 / serde_json 1.0.157 and transitive crates. No Tokio or async runtime; std threads and mutexes only (ADR-001).
- **Lints**: workspace lints apply: `unsafe_code = "deny"`, `unused_must_use = "deny"`, `missing_docs = "warn"`, `rust_2018_idioms = "warn"`, `unreachable_pub = "warn"`, `clippy::all = "warn"`; full `clippy -D warnings` passes for `dx-core` and `dx-app`.
- **Version and stage**: during Stage 1 implementation and acceptance, `dx_core::VERSION = "3.0.0-beta.1"`, `STAGE = 1`, `STAGE_NAME = "workspace-and-skeleton"`; the post-acceptance prerelease backup bumps the workspace and `dx-app` version to `3.0.0-beta.2` (`STAGE`/`STAGE_NAME` unchanged, section 2.7); `xtask version` verifies `Cargo.toml` against `dx_core::VERSION`.

### 2.2 `dx-core` settings schema v1

**Keys and defaults**: **47** known keys = the 44 frozen legacy keys (19 `KEYS` + 25 `EXTRA`) + `schema_version` (=1) + `theme` (default `auto`) + `auto_extra` (default empty string). The four session-only keys (`spatial_aq`, `gop`, `monitor`, `auto_launch`) are not part of the schema, but if present in a file they are preserved like unknown keys. Missing keys take frozen defaults; legacy `pointer_default` and other defaults match 2.4.9.

**Validation rules** (invalid value -> default + issue, never silent; messages carry the key name):

| Field class | Rule |
| --- | --- |
| Strict v1 types | Booleans accept only JSON `true`/`false`; integers only JSON integers (no floats or strings); strings only JSON strings; type mismatch -> default + `type_fallback` |
| Legacy (no `schema_version` or `0`) tolerance | Booleans accept bool, `0/1`, `"true"/"false"/"1"/"0"` (trim+lowercase); integers accept integers, finite integral floats, numeric strings; strings only string; anything else -> default + issue |
| Integer ranges | `width`/`height` 160..=16384; `hz`/`fps` 1..=1000; `bitrate_mbps` 1..=1000; `quality` 0..=51; `auto_stream_wait` 0..=86400; `pos_x`/`pos_y` -32768..=32767; out of range -> default + `range_fallback` |
| Enums | `rate_control` vbr/cbr; `backend` auto/native/ffmpeg/ddagrab/gdigrab; `position` right/left/above/below/custom; `mode` extend/mirror; `vdd_off_mode` deep/desk (legacy alias `desktop`->`desk`); `close_action` ask/tray/quit; `language` auto/zh/en; `theme` auto/light/dark; trim+lowercase match |
| Non-empty strings | `encoder` and `preset` are trimmed and must be non-empty; other strings are kept verbatim |
| `pointer_default` migration | Legacy file without `schema_version` and with `pointer_default != true` forces `draw_mouse=true` and `pointer_default=true`, emitting `pointer_default_migrated`; v1 files are not forced, so explicit `draw_mouse=false` is kept |

**Unknown keys and higher versions**: unknown keys (including nested objects/arrays) go into `Settings::extra`, are written back verbatim on save, and each emits `unknown_key_preserved`; known keys are never duplicated into `extra`. When `schema_version > 1`, known keys are read, unknown keys retained, `read_only=true`, and `higher_schema_read_only` is emitted; `save()` returns a `ReadOnly` error and never touches the file. Malformed `schema_version` shapes (non-integer, negative, values other than 1/0) are treated as corruption.

**Corruption and backup**: when the main file fails to parse or is not an object, it is copied to `settings.json.corrupt-<unix_ms>` (incrementing the suffix on same-millisecond collisions; the original is not deleted), then `settings.json.bak` is tried: valid object -> `source=backup`, `corrupt_quarantined` + `backup_restored`; invalid `.bak` -> defaults, `source=corrupt_fallback`, `corrupt_quarantined` + `backup_rejected`, leaving the bad `.bak` untouched. Before a save, the old bytes are written atomically to `.bak` only if the current main file is a valid JSON object; a corrupt main file is never backed up over a good `.bak`.

**Save**: canonical JSON (UTF-8 without BOM, LF, two-space indent, sorted keys, non-ASCII verbatim, no trailing newline, matching old Python `save()` with `ensure_ascii=False, indent=2, sort_keys=True`) + same-directory temp file + `fsync` + atomic rename; an in-process `Mutex` keyed by absolute path serializes concurrent saves, with no temp files left behind. Concurrency tests cover multithreaded writes to the same path.

**Interoperability**: old Python `host/settings.py` reads Rust schema v1 files (44 frozen values equal), with the `pointer_default` read-back difference in section 4.1; old Python saves drop `schema_version`/`theme`/`auto_extra`/unknown keys (frozen legacy behavior, section 4.2).

### 2.3 Paths and old-data migration

- `PathResolver::from_process(root)` reads `DROIDEXTEND_HOME` (must already exist and be writable, else root), `USERPROFILE`/`HOME`, `LOCALAPPDATA`, and `TEMP`/`TMP`; `data_dir()` is cached. Unusable environment directories are **not created**; only explicit `--data-dir` creates its directory.
- Data-directory precedence matches 2.4.9: usable `DROIDEXTEND_HOME` > root (the exe directory), preserving `settings.json`, `DroidExtend.log`, and `.de-write-test` probe semantics.
- **Old data-directory pointer migration**: reads `%LOCALAPPDATA%/DroidExtend/data_dir.txt` (or `~/DroidExtend/data_dir.txt` when `LOCALAPPDATA` is absent), copies `settings.json`, `DroidExtend.log`, `vdd_off.log`, `vdd_install.log` into the new data directory (existing targets are skipped, never overwritten); the pointer is **removed only when every step succeeds with no errors**; failures keep the pointer and record `failed`/`pointer_error` (fixing old Python deleting the pointer unconditionally in `finally`).
- **Old TEMP cleanup**: deletes only `droidextend_update` and `droidextend_vdd_elevate.ps1`, `droidextend_vdd_restart.ps1`, `droidextend_vdd_toggle.ps1` under `TEMP`; unrelated files are untouched.
- **Legacy settings migration**: `migrate_legacy_settings` copies `~/.droidextend/settings.json` into the data directory (only when the target is absent; the old file is kept); it is separate from the four-file old-data-dir migration and reported separately.
- **Boot-log candidates**: `<root>/logs/boot.log` and fallback `TEMP/DroidExtend-boot.log` for the future `dx-app` startup log.

### 2.4 Logging, clock, errors, version, i18n, and notifications

- **Logging** (`log.rs`): `Level` (error/warn/info/debug/trace), `LogOptions` (2 MiB max, one `.1` rotation that deletes the old `.1` before renaming), `Logger::open(path, prefix, options)`; thread-safe (`Mutex`, poison recovery), best-effort (write failures never panic), level-filtered, `.line()` unfiltered; each start writes `=== YYYY-MM-DD HH:MM:SS <prefix> ===`; line format is `HH:MM:SS [LEVEL] text`; timestamps use **UTC** (unlike old Python local time; section 4.5).
- **Clock** (`clock.rs`): `Clock` trait (`now_unix_ms`/`now_monotonic_ms`), `SystemClock`, `FixedClock`; `UtcDateTime` and `format_utc`/`format_log_timestamp`/`format_log_time`; covers epoch, leap years, and 2100 non-leap boundaries.
- **Errors** (`error.rs`): `DxError::{Io, Json, InvalidInput, UnsupportedSchema, ReadOnly, Other}` with context and `source()`, stable readable `Display`; `ReadOnly` carries path and versions.
- **Version** (`version.rs`): SemVer plus pre-release parsing, ordering, `Display`, `FromStr`, and `current()`; `3.0.0-beta.1` ordering and `is_prerelease` tested.
- **i18n** (`i18n.rs`): `Language::{Auto,Zh,En}`, `SystemLanguage`, and `resolve` matching old `host/i18n.py` (LANGID low 10 bits `0x09` -> English, else Chinese; `auto` follows the system; unknown falls back to Chinese).
- **Notifications** (`notify.rs`): seven `NotifyKind` values (stream/manual/fail/driver/update/apk/misc) with `setting_key`/`parse`/`from_setting_key` mapping, aligned with the old `NOTIFY_KINDS`.

### 2.5 `dx-app` minimal program and CLI

`dx-app` is no longer just a banner: it demonstrates load/migrate/save settings + logging + report output within Stage 1 scope. Arguments:

| Argument | Behavior |
| --- | --- |
| `--version`, `-V` | Prints `DroidExtend 3.0.0-beta.1 (stage 1: workspace-and-skeleton)`; with `--json` emits the stage summary |
| `--help`, `-h` | Usage, arguments, and exit codes |
| `--json` | Machine-readable report on stdout; on error `ok:false` + `error`, with human text on stderr |
| `--data-dir DIR` / `--config PATH` / `--legacy-settings PATH` | Explicit paths; `--data-dir` creates its directory; implicit migrations are skipped in explicit mode unless `--migrate-*` is given |
| `--migrate-legacy` / `--migrate-old-data` / `--no-migrate` | Select migrations; `--no-migrate` with `--migrate-*` is a usage error |
| `--save` | Saves loaded settings (creates `.bak` and schema v1 file) |
| `--log PATH` / `--no-log` | Override log path or disable disk logging |
| Default startup (no path arguments) | Old data-dir migration (pointer removed only on success) -> old TEMP cleanup -> legacy settings migration (`~/.droidextend`) -> load -> log -> auto-save schema v1 defaults when settings are missing; migrations/cleanup run before opening the log and are logged afterwards, so an old log cannot be skipped as already existing and then lost |

Exit codes: `0` success, `1` runtime error (e.g. data directory is a regular file, `--save` on a read-only schema), `2` usage error (unknown argument, missing value, positional argument); the target is untouched on error. UTC log lines from `docs/evidence/stage1/real-migrate.log`:

```text
=== 2026-12-15 14:37:01 dx-app ===
14:37:01 [INFO] DroidExtend 3.0.0-beta.1 (stage 1: workspace-and-skeleton)
14:37:01 [INFO] data dir: D:\probe_test\stage1_real\data
14:37:01 [INFO] legacy migration: legacy=D:\probe_test\stage1_real\user-settings-2.4.9.json target=D:\probe_test\stage1_real\data\settings.json migrated=true skipped=None issues=1
14:37:01 [INFO] settings loaded: path=D:\probe_test\stage1_real\data\settings.json source=file schema=1 read_only=false issues=0
14:37:01 [INFO] settings saved: path=D:\probe_test\stage1_real\data\settings.json backup=Some("D:\\probe_test\\stage1_real\\data\\settings.json.bak") bytes=1076
```

### 2.6 `xtask` and CI

- `xtask` updated to Stage 1: `version` prints stage 1 and `workspace-and-skeleton`; `check` parses test suites and summarizes; it still depends only on `dx-core`.
- `.github/workflows/rust.yml`: `windows-latest`, `dtolnay/rust-toolchain@master` with `toolchain: 1.100.1` and `components: rustfmt, clippy`; runs `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --all-targets` (no `--offline`; a clean runner needs serde from the network), `dx-app --version/--help` smoke, and `cargo run -p xtask -- version`/`check`. The existing `ci.yml` is untouched; `rust-toolchain.toml` lives under `rust/`, matching the CI working-directory `rust`.

### 2.7 Prerelease backup 3.0.0-beta.2 (cloud backup)

After Stage 1 acceptance, per the user's request (m52619) the stage is published as a **pre-release** as a cloud backup of Stage 1 artifacts and reports. It **does not replace the release pipeline**; runtime behavior is identical to 2.4.9 (version identifiers only), and it contains no Stage 2 implementation.

- **Version identifiers**: `host/version.py` (`APP_VERSION=3.0.0-beta.2`, `APP_DATE=2026-12-15`), `tools/installer/DroidExtend.iss` (`AppVer`), `android/AndroidManifest.xml` (versionCode 67 / versionName `3.0.0-beta.2`), the `rust/Cargo.toml` workspace version, the current version in `rust/dx-core/src/version.rs`, and the version assertion in `rust/dx-core/tests/stage1_contract.rs` were unified to `3.0.0-beta.2`; `Cargo.lock` changed only in version strings and stays 3733 bytes. Built on 2026-12-15 23:10-23:11 (UTC+8); Rust 237 tests were rerun after the bump and pass.
- **Artifacts** (`dist/`):

| Artifact | Size | SHA256 |
| --- | --- | --- |
| `DroidExtend-Setup-3.0.0-beta.2.exe` | 41538116 B | `C7096A9A931B62A32737234CF55CF3F7671BD08E76225E81644D9755549C89FC` |
| `DroidExtend.apk` (vc67) | 153891 B | `D56E2C4B5A86E36C2E96D363ECE0D0B03A16A5A35F51381A4D5751F8F6D9750F` |
| `DroidExtend.exe` (embedded in installer) | 6256705 B | `4218A20E3943A7B0FC539AB8C7681A92F036856B083AF9CBEE75636B17E48278` |
| `dx-app-3.0.0-beta.2.exe` | 512512 B | `2B4A958016BC20F5C158CEA3F668E538BB880E5F9F88101DCF18B5C0A3E012BE` |

- **Smoke**: isolated copy `D:/probe_test/v300b2` (fresh home + new APK) launched elevated; title bar and first log line show `v3.0.0-beta.2`, the APK is recognized, and the UI reaches ready; screenshot `release-3.0.0-beta.2-smoke.png`. `dx-app --version` prints `DroidExtend 3.0.0-beta.2 (stage 1: workspace-and-skeleton)` (`release-3.0.0-beta.2-dx-app-version.txt`).
- **CI and push**: version commit `0d7c79b` pushed to `rust-rewrite`; GitHub Actions `Rust CI` run [49573075000](https://github.com/Blank2007/DroidExtend/actions/runs/49573075000) on `0d7c79b` is **success** (10 steps: checkout, pinned toolchain, fmt, clippy, test, `dx-app` smoke, `xtask version/check`); tag `stage1-workspace-skeleton` points to `d96fb39` and is pushed. Evidence: `github-actions-rust-ci-0d7c79b.json`, `release-3.0.0-beta.2-assets.json`.
- **Release assets**: `DroidExtend-Setup-3.0.0-beta.2.exe`, `DroidExtend.apk`, `dx-app-3.0.0-beta.2.exe`, `Stage1-AcceptanceReport-zh.md`, `Stage1-AcceptanceReport-en.md`, `Stage1-Evidence-and-Rust-Skeleton.zip`; the release is `prerelease=true` and `releases/latest` remains `v2.4.9`; the body and full checksum table are generated by `tools/release.py`, see [v3.0.0-beta.2 prerelease](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.2).

## 3. Verification results

### 3.1 Rust automated tests and build

| Check | Command (in `rust/`) | Result |
| --- | --- | --- |
| Format | `cargo fmt --all -- --check` | Pass (exit 0) |
| Lint | `cargo clippy --workspace --all-targets --offline -- -D warnings` | Pass (exit 0) |
| All tests | `cargo test --workspace --all-targets --offline` | **237 passed, 0 failed, 0 ignored** (23 suites) |
| xtask summary | `cargo run -p xtask --offline -- check` | **23 suites; 237 passed; 0 failed; 0 ignored; PASS** |
| Build | `cargo build -p dx-app --offline` / `--release --offline` | Pass; Stage 1 implementation build `dx-app.exe` 512512 B, SHA256 `E75250C881C2F1BE1CC1605A9E6D4480657A917E5DC905DB813E7E2597A05A0F`; rebuilt for prerelease 512512 B, SHA256 `2B4A958016BC20F5C158CEA3F668E538BB880E5F9F88101DCF18B5C0A3E012BE` (section 2.7) |

Test distribution: `dx-core` unit 131 (settings 36, paths 35, log 10, version 11, i18n 14, notify 10, error 5, clock 6, lib 4); `stage1_contract` 48; `dx-app` 18; `xtask` 16; `dx-device/display/input/media/protocol/session/shell/update` 3 each (24). Total 237.

### 3.2 Public API contract tests (independent verifier)

`rust/dx-core/tests/stage1_contract.rs` (2505 lines, 48 tests) calls `dx-core` public APIs directly and covers: stage/version and known-key tables; defaults covering all 47 keys and frozen values; canonical JSON; fixture legacy load, migration, and save; strict v1 bool/int/ranges/enums; legacy scalar tolerance; `pointer_default` matrix; `schema_version` shape errors; higher-version read-only; unknown-key preservation; missing file not created; corruption fallback and `.bak` restore/reject; read-only and bad-schema save refusal; pre-save backup and atomic write; concurrent save serialization; path resolution/environment overrides/data-dir usability/pointer and boot-log candidates/old data migration/old TEMP cleanup. All 48 pass.

### 3.3 Old Python interoperability tests

`tests/test_rust_settings_interop.py` (826 lines, 13 tests, stdlib only; skips when `dx-app.exe` is absent) runs black-box subprocess checks:

- A legacy fixture migrated by Rust to schema v1 is read back by old `host/settings.py` with all 44 frozen values equal; a 44-key file saved by old Python is upgraded by Rust and read back by old Python (`python -> rust -> python`).
- Unknown keys (nested list/unicode/null, `spatial_aq`, `gop`, `monitor`, `auto_launch`) plus `theme`/`auto_extra` survive save; no synthetic `extra` member is created.
- Corrupt main quarantine (exact bytes), valid `.bak` restore, invalid `.bak` rejection, higher `schema_version=99` read-only with `--save` exit 1 and unchanged bytes/no `.bak`/no temp files.
- `--save` writes `.bak` (matching pre-save bytes) and a canonical v1 file with no `.settings-*.tmp` leftovers; exit codes 0/1/2; usage errors leave the target untouched.
- Default startup (isolated environment) migrates the old pointer, cleans only known old TEMP items, keeps unrelated files, migrates the old log, and shows it in the log; sentinel files are unchanged before and after.

Measured: `python -B -m unittest discover -s tests -t .` -> **207 tests OK** (194 existing + 13 new); with `dx-app.exe` masked, all 13 interop tests skip (not fail), verifying the CI fallback without a Rust build.

**Real config-copy check** (`D:/probe_test/stage1_real/`, run by elevated Python): a copy of the 2.4.9 real settings with controlled changes (2560x1700, 120 Hz/120 fps, position left, backend native, etc.) migrated with `--legacy-settings` and saved with `--save`: 47 known keys, `schema_version=1`, `saved.bytes_written=1076`, `.bak` created (`real-run-migrate.json`, `real-migrate.log`). Old Python `host/settings.py` then loaded the Rust-written file: **frozen_count=44, legacy_key_count=44, mismatch={}, missing=[], schema_version=1, theme_in_target=true**; old Python then saved a 44-key file that Rust loaded again with all values preserved (`real-old-python-check.json`, `real-run-from-python.json`).

### 3.4 Real-scenario exercises (`--data-dir` explicit mode, isolated directories)

| Scenario | Result | Evidence |
| --- | --- | --- |
| Legacy migration + save | rc=0, 47 keys, `.bak` + 1076-byte main file, `source=file` | `real-run-migrate.json` |
| Old Python save -> Rust load/save | rc=0, all 44 keys + 3 v1 keys, `.bak` | `real-run-from-python.json` |
| Corrupt main + valid `.bak` | rc=0, `source=backup`, `corrupt_quarantined`+`backup_restored`, main and `.bak` not overwritten, `settings.json.corrupt-1797345582285` created | `real-cases.json` |
| Corrupt main + corrupt `.bak` | rc=0, `source=corrupt_fallback`, `corrupt_quarantined`+`backup_rejected`, bad `.bak` kept | `real-cases.json` |
| Higher schema `schema_version=2` load | rc=0, `read_only=true`, unknown keys and width=1600 retained, `higher_schema_read_only`+`unknown_key_preserved` | `real-cases.json` |
| Higher-schema file `--save` | rc=1, `ok=false`, error contains `newer than supported version 1`, main file unchanged | `real-cases.json` |
| Unknown-key preservation | rc=0, nested `future_key` array, `spatial_aq=true`, 47 known keys | `real-cases.json` |
| Old data-dir migration success | rc=0, copied `settings.json`/`DroidExtend.log`, missing items skipped, `failed=[]`, pointer removed, old log migrated then appended | `real-cases.json`, `case_olddata/` |
| Old data-dir migration failure (source is a directory) | rc=0, `failed` contains `DroidExtend.log: source is not a regular file`, **pointer kept** | `real-cases.json`, `case_olddata_fail/` |

All cases ran in separate directories under `D:/probe_test/stage1_real/`; the real user profile was never touched.

### 3.5 Old 2.4.9 and the old suite are unaffected

- Installed `D:/DroidExtend/DroidExtend.exe` SHA256 is still `69A1AF1C6EF1017ED4A6EB1321E4376D4A66D79FC4E008044CA5D5A809549CF1`; installed `settings.json` SHA256 is still `DB279F42F72D52F5D940E34A316D6DA2E0CE9BCB6DEADEAA3EE7558D21A95A8E` (untouched in this stage).
- Old 2.4.9 launched with isolated `DROIDEXTEND_HOME=D:/probe_test/stage1_real/old-home`: window [646,361,1268,818], title/log show `v2.4.9`, reached the first-run Privacy Policy and Terms dialog, then was force-stopped (installed data untouched, main UI not entered); screenshot `old-2.4.9-smoke.png`. Stage 0 already covered 2.4.9 streaming/titlebar/close end to end.
- Old Python full suite passes (207 tests, including the original 194); the Stage 1 body (`3636bb4..d96fb39`) has no diff in `host/`, `tools/release.py`, `android/`, or `.github/workflows/ci.yml`; the post-acceptance prerelease backup only bumps version identifiers (section 2.7) with no behavior change; only prerelease `v3.0.0-beta.2` was created and `releases/latest` remains v2.4.9.

### 3.6 Independent verifier verdict

The verifier's `docs/evidence/stage1/verifier-report.md` gives **PASS**:

- 48 contract tests + 13 interop tests all pass; ADR-005 clause-by-clause is in its section 4 and ADR-012 in section 5.
- **OBS-1 (Low, interoperability note)**: old Python `load()` forces `draw_mouse=true`, `pointer_default=true` in memory for any existing file whose `pointer_default` is falsy; Rust default v1 writes `pointer_default=false` (the correct frozen default), so old Python reports true in memory while Rust reads false; `draw_mouse` stays true. Not a Stage 1 Rust defect; handle at cutover (section 4.1).
- **OBS-2 (Info)**: after `--legacy-settings` migration the target is clean v1, so top-level `issues` is empty and `legacy_migrated` appears only under `legacy_migration.issues`; UI consumers must read both arrays (the section 2.5 report structure notes this).
- **GAP-1 (Deferred)**: settings-page migration/corruption hint belongs to a later UI stage per ADR-005.
- **UNVERIFIED-1/2/3**: verifier environment lacked git (`Cargo.lock` tracking and unchanged `release.py` are cross-checked by section 6.3 git diff); GitHub Actions was not run remotely (local equivalents pass; confirm after push); the failure-path disk log line for corrupt/read-only settings was not asserted separately (CLI stderr/JSON/issues are asserted).
- No High/Medium/blocking defects found.

### 3.7 Gate summary

| Gate | Command | Result |
| --- | --- | --- |
| Docs format (docs) | `python D:/probe_test/doc_check_docs.py` | 18 docs files, 0 issues |
| Docs format (repository) | `python tools/tmp/doc_tidy_test.py` | 113 files, 0 issues |
| Rust | fmt / clippy / test / xtask check | All pass (section 3.1) |
| Python | `python -B -m unittest discover -s tests -t .` | 207 tests OK |
| Stage 1 body left release scripts unchanged | `git diff 3636bb4 d96fb39 -- tools/release.py host android .github/workflows/ci.yml` | Empty (`d96fb39` is the Stage 1 implementation commit) |
| Prerelease bumps version identifiers only | `git diff d96fb39 0d7c79b --stat` | 8 files (version numbers + smoke screenshot) |
| Remote Rust CI | GitHub Actions run 49573075000 (`0d7c79b`) | success (10 steps) |
| Old install unchanged | exe/settings SHA256 comparison | Match (section 3.5) |

### 3.8 Environment limitations

- In this session's DSH sandbox, executables inside the workspace fail to write outside it with `Access denied (os error 5)`; therefore `cargo test` points `TEMP`/`TMP` at `rust/target/test-tmp`, and interop tests copy `dx-app.exe` into a `%TEMP%` directory. This is a test-environment limitation, not product behavior: the real scenario copied to `D:/probe_test/stage1_real/dx-app.exe` and created its data directory, settings, and logs normally.
- `cargo --offline` uses the locally cached serde/serde_json; CI does not pass `--offline`.

## 4. Deviations, limitations, and unverified items

### 4.1 OBS-1: old Python `pointer_default` read-back difference

Old `host/settings.py` forces `draw_mouse=true`, `pointer_default=true` whenever it loads an existing file whose `pointer_default` is falsy. Rust v1 allows explicit `pointer_default=false` (and defaults to false), so: old Python reading a Rust default v1 file reports `pointer_default=true` in memory (`draw_mouse` remains true); if a Rust file has `draw_mouse=false` and `pointer_default=false`, old Python flips `draw_mouse` to true. **Impact**: only when downgrading so old 2.4.9 reads a Rust v1 file; Rust read-back is unaffected and remains false. **Disposition**: Stage 1 does not modify old Python (frozen); document it in Stage 7/9 cutover and downgrade notes; it disappears when Python is removed in Stage 10. **Accepted by the user (2026-12-15, m52619)**: handle at cutover.

### 4.2 Old Python save drops v1 extension keys

Old `host/settings.py:save()` writes only the 44 frozen keys; it omits `schema_version`, `theme`, `auto_extra`, and unknown keys. If a user loads a Rust v1 file in old 2.4.9 and saves: `theme` goes back to default `auto` (as in old behavior), unknown keys are lost, and `schema_version` disappears (Rust next treats it as legacy and keeps the 44 values). This is Stage 0 frozen old behavior and is not changed in Stage 1; avoid saving Rust settings with the old version before cutover (rollback in section 5).

### 4.3 No cross-process concurrency lock

Save serialization is an in-process per-path `Mutex`, not a cross-process file lock; `dx-app` and old Python or multiple instances writing the same file concurrently can still lose updates (atomic rename prevents file corruption). The product is single-instance, so normally there is one writer; after single-instance and UI land in Stages 7/9, add a file lock or mtime check before write. Recorded as a known limitation.

### 4.4 Settings-page migration/corruption hint not implemented (GAP-1)

ADR-005 asks for migration/corruption results in both startup logs and the settings page; Stage 1 provides the log and CLI JSON report, while the settings-page hint arrives with the Stage 7 UI.

### 4.5 Log timestamps use UTC

New logs use UTC (`HH:MM:SS` and `=== YYYY-MM-DD HH:MM:SS ===`), while old Python used local time. This avoids local-time/DST issues without a timezone dependency; on this +08:00 host, log times are 8 hours behind local (e.g. `real-migrate.log` 14:37 UTC = 22:37 local). **Deviation**: existing log analysis scripts must account for the time-base change; the Stage 7 UI/log export can render local time. **Accepted by the user (2026-12-15, m52619)**: UTC stays.

### 4.6 Failure-path disk log not asserted separately (UNVERIFIED-3)

CLI stderr, JSON `error`, and issue codes are asserted for corruption/read-only; whether a disk log line is also written on those failure paths was not asserted separately. Deferred to the UI/reporting stage.

### 4.7 Remote CI verified (formerly UNVERIFIED-2, closed)

After the Stage 1 commits were pushed, GitHub Actions `Rust CI` succeeded on `0d7c79b` (run [49573075000](https://github.com/Blank2007/DroidExtend/actions/runs/49573075000), 10 steps including fmt/clippy/test, `dx-app` smoke and `xtask`); evidence `github-actions-rust-ci-0d7c79b.json`. Local equivalents passed earlier and remote is now confirmed.

### 4.8 Old-version maintenance list

Follows the Stage 0 accepted approach: section 6 must-fix items map to Rust stage acceptance items; no separate old-version maintenance branch. Stage 1 does not modify old Python.

### 4.9 Other unverified items and limits

- Tested only on Windows 11 x64 + MSVC + Rust 1.100.1; Win10, ARM, and 32-bit are untested (out of Stage 1 scope).
- Real install directory/installer upgrade, downgrade, and uninstall retention (Stages 9/10) are not implemented.
- No randomized fuzzing or property testing; key boundaries are covered by table-driven unit tests and 48 contract tests.
- The real config-copy exercise used a controlled modified copy, not fuzzing; the installed original settings were never read or written.
- Old 2.4.9 only smoke-launched to the terms page; full UI/streaming regression is in the Stage 0 baseline record.

## 5. Rollback and next steps

- **Rollback**: the Stage 1 body only adds/modifies `rust/`, `tests/`, `docs/`, and the root README; `git reset --hard 3636bb4` (or rebasing on `stage0-baseline`) returns to Stage 0; to revert only the prerelease version identifiers, reinstall [v2.4.9](https://github.com/Blank2007/DroidExtend/releases/tag/v2.4.9) or roll back to `d96fb39`. The old 2.4.9 installation is unaffected. For generated data: `settings.json.bak` is the previous valid config in the same directory; quarantined files remain as `settings.json.corrupt-<unix_ms>`; old `~/.droidextend` files are kept during migration.
- **Next (started)**: Stage 2 `dx-device` (ADB wrapper, device discovery, orientation/physical size, reverse, APK version/install, USB diagnostics), verified on the real device before Stage 3.
- **Follow-ups**: Stage 7 settings-page hints and theme; Stage 9 release-pipeline integration; Stage 10 remove Python; handle OBS-1/OBS-2 and local-time rendering at cutover.

## 6. Evidence and reproduction

### 6.1 Evidence directory (`docs/evidence/stage1/`)

| File | Content |
| --- | --- |
| `verifier-report.md` | Independent verifier English report (commands, results, ADR-005/012 clause checks, issue list) |
| `real-run-migrate.json` / `real-migrate.log` | Real config-copy migration: 47 keys, `.bak`, log |
| `real-run-from-python.json` | 44-key file saved by old Python -> Rust migrate/save |
| `real-old-python-check.json` | Old Python reads Rust v1: 44/44 no difference, `schema_version=1`, `theme` present |
| `real-cases.json` | Real results for corruption/backup/higher schema/unknown keys/old-dir migration success and failure |
| `dx-app-version.txt`, `dx-app-help.txt` | Actual minimal-program output |
| `dx-app-default-run.json`, `dx-app-default-save.json` | Explicit data-dir first run and `--save` defaults (1031 bytes) |
| `old-2.4.9-smoke.png` | Old 2.4.9 launch screenshot under an isolated directory (`v2.4.9` and terms dialog) |
| `release-3.0.0-beta.2-smoke.png` | Prerelease 3.0.0-beta.2 isolated-copy smoke screenshot (title/log show the new version, APK recognized) |
| `release-3.0.0-beta.2-dx-app-version.txt` | Prerelease `dx-app --version` output |
| `release-3.0.0-beta.2-assets.json` | Prerelease artifact sizes/SHA256, APK version, smoke and CI index |
| `github-actions-rust-ci-0d7c79b.json` | Remote Rust CI run 49573075000 result and steps (success) |
| `gates-2026-12-15.txt` | Local gate summary for this stage (Rust/Python/docs/hashes) |

Raw run directory (not committed): `D:/probe_test/stage1_real/` (with `data/`, `case_*/`, `old-home/`); `D:/probe_test/stage1_real/dx-app.exe` has the same hash as the Stage 1 implementation build (`E752...5A0F`); the prerelease build is `dx-app-3.0.0-beta.2.exe` (`2B4A...12BE`, section 2.7).

### 6.2 Reproduction commands

```powershell
<# Rust workspace (in rust/) #>
$env:PATH = 'C:/Users/15530/.cargo/bin;' + $env:PATH
$env:TEMP = 'D:/dsh projects/droid-extend/rust/target/test-tmp'
$env:TMP = $env:TEMP
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo test --workspace --all-targets --offline
cargo run -p xtask --offline -- check
cargo build -p dx-app --release --offline

<# Python full suite including interop (repository root) #>
C:/Python314/python.exe -B -m unittest discover -s tests -t .

<# Real scenario (copy exe outside the workspace) #>
Copy-Item rust/target/release/dx-app.exe D:/probe_test/stage1_real/dx-app.exe -Force
D:/probe_test/stage1_real/dx-app.exe --data-dir D:/probe_test/stage1_real/data --legacy-settings D:/probe_test/stage1_real/user-settings-2.4.9.json --save --json
```

### 6.3 Commit, tag, and untouched scope

- Base: branch `rust-rewrite`, `3636bb4` (3.0.0-beta.1 Stage 0 cloud backup); `stage0-baseline` -> `73e6c41`, `v3.0.0-beta.1` -> `3636bb4`.
- Stage 1 implementation: commit `d96fb39` (`阶段 1：Rust 工作区与应用骨架（stage1-workspace-skeleton）`), annotated tag `stage1-workspace-skeleton` -> `d96fb39`; both are pushed to the remote.
- Prerelease backup: version commit `0d7c79b` (`版本 3.0.0-beta.2：阶段 1 预发布备份（版本标识）`) is pushed; the release commit and annotated tag `v3.0.0-beta.2` point to `git log v3.0.0-beta.2 -1` (including this report and release-notes updates); `rust-rewrite` and the tag are pushed, GitHub Actions Rust CI run 49573075000 is **success**, the release is a prerelease (6 assets), and `releases/latest` remains v2.4.9.
- Changed scope: the Stage 1 implementation commit (`3636bb4..d96fb39`) touches only `rust/`, `tests/`, `docs/`, `README.md`/`README.en.md`, `开发日志.md`/`CHANGELOG.en.md`, with no changes to `tools/release.py`, `host/`, `android/`, or `.github/workflows/ci.yml`; the prerelease commit only bumps version identifiers (`host/version.py`, `DroidExtend.iss`, `AndroidManifest.xml`, `rust/Cargo.toml`, `Cargo.lock`, `version.rs`, version assertions) and adds the smoke screenshot (section 2.7).

### 6.4 Environment

| Item | Value |
| --- | --- |
| Host / OS | `DESKTOP-C8BFGFF`; Windows 11 10.0.26100; AMD64; 32 logical cores; timezone +08:00 |
| Rust | rustc 1.100.1 (20ddd0171 2026-11-25); cargo 1.100.1 (3acc79c0c 2026-11-05); stable-x86_64-pc-windows-msvc; pinned by `rust-toolchain.toml` |
| Dependencies | serde 1.0.230, serde_json 1.0.157 (`Cargo.lock` pinned); other crates zero external dependencies |
| Python (old) | 3.14.7; `host/settings.py` and `host/paths.py` unchanged |
| Installed version | `D:/DroidExtend/DroidExtend.exe` (2.4.9, SHA256 `69A1...49CF1`) unchanged |
| Test copy | `D:/probe_test/stage1_real/`; `rust/target/test-tmp/` as temp directory |

## 7. Audit and ADR mapping

| Basis | Requirement | Result |
| --- | --- | --- |
| Audit section 9.1 Stage 1 | 10 crate shells + xtask; `dx-core` config/paths/logging/clock/errors/version unit tests; minimal program; CI; no release replacement | All done (section 1.2) |
| ADR-005 | Schema v1, 44 frozen keys, restored `theme`/`auto_extra`, strict parsing, unknown-key preservation, higher-schema read-only, corruption quarantine, `.bak`, atomic save, old data/settings migration, verification matrix | Implemented and tested; UI hint deferred to Stage 7; OBS-1/OBS-2 recorded (section 4) |
| ADR-012 | Pinned toolchain, `Cargo.lock`, `rust-toolchain.toml`, CI fmt/clippy/test/minimal smoke, no release replacement | Done; remote Rust CI run 49573075000 success (section 6.3) |
| AGENTS.md | New docs bilingual, UI Chinese, English references to Chinese filenames marked (Chinese) | This report is paired; no UI change |

## 8. Acceptance outcome and next steps

1. Stage 1 was accepted by the user (2026-12-15, m52619): section 4 deviations/limits accepted; UTC logging accepted (section 4.5); OBS-1/OBS-2 handled at the Stage 7/9 cutover (sections 4.1, 3.6).
2. Branch `rust-rewrite` and tag `stage1-workspace-skeleton` (`d96fb39`) are pushed; GitHub Actions Rust CI succeeded on `0d7c79b` (sections 6.3, 4.7).
3. [v3.0.0-beta.2](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.2) was uploaded as a prerelease (6 assets; behavior identical to 2.4.9, no Stage 2 implementation; `latest` remains v2.4.9, section 2.7).
4. Stage 2 (`dx-device`) has started; after Stage 2 is implemented and verified on the real device, it will be reported and Stage 3 begins only after acceptance. Cutover still needs OBS-1/OBS-2, local-time rendering, and settings-page migration/corruption hints.

---

*This report corresponds to the Chinese original `阶段1-工作区与应用骨架.md` (Chinese); the verifier report is `evidence/stage1/verifier-report.md`.*
