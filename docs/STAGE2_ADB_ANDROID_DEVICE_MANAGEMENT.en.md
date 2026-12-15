# DroidExtend Stage 2 Acceptance Report (ADB and Android Device Management)

> Date: 2026-12-16 | Baseline version: `3.0.0-beta.2` (Stage 2 implementation baseline); prerelease backup: `v3.0.0-beta.3` (uploaded after acceptance) | Branch: `rust-rewrite` (base `1587d02`; Stage 2 implementation commit `324bef9`) | Stage tag: `stage2-device` (pushed) | Status: **Stage 2 accepted (2026-12-16); the prerelease backup [v3.0.0-beta.3](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.3) is uploaded; old 2.4.9 remains the stable release; not entering Stage 3**.
> Chinese original: [阶段2-ADB与Android设备管理.md](阶段2-ADB与Android设备管理.md) (Chinese). Related documents: [Rust migration audit](RUST_AUDIT.en.md), [ADR](ADR.en.md), [Protocol freeze](PROTOCOL_FREEZE.en.md), [Feature compatibility freeze matrix](COMPAT_MATRIX.en.md), [Stage 1 acceptance report](STAGE1_WORKSPACE_SKELETON.en.md), [Stage 2 verifier report](evidence/stage2/verifier-report.md).
> Evidence: `docs/evidence/stage2/`; real-run scratch directory: `D:/probe_test/stage2_real/` (not committed). The Stage 2 body only adds Rust code, tests, and docs/evidence; it does not replace the release pipeline and does not modify the old `host/` implementation; the post-acceptance prerelease backup is in §2.10.

## 1. Conclusion

### 1.1 Overall verdict

- **PASS (accepted by the user, 2026-12-16, m53737)**. Every Stage 2 scope item and DoD in audit §9.1 is implemented: `dx-device` implements the adb subprocess wrapper (timeout/cancel/kill/reap), device discovery with exact `--serial` pinning, orientation and physical-size parsing, reverse management (maintains only 27183/27184, never `--remove-all`), APK version reading (ZIP + binary AXML + DEFLATE) with install/reinstall/update confirmation, HDC/USB read-only diagnostics (PowerShell timeouts reaped), plus the new `dx-app device` demo/verification entry point; old `host/` is unchanged.
- **Rust tests**: `cargo test --workspace --all-targets --offline` **586 passed / 0 failed / 0 ignored** (24 test suites): `dx-core` 132 + Stage 1 contract 48, `dx-device` 252 + Stage 2 contract 74 (independent verifier), `dx-app` 43, `xtask` 16, 3 each in the 7 later skeleton crates (21). `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, and `cargo run -p xtask --offline -- check` (24 suites / 586 passed) all pass.
- **Python tests**: `python -B -m unittest discover -s tests -t .` **237 tests OK** (207 existing + 21 Stage 2 interop + 9 release-script tests; the interop module skips when `dx-app.exe` is absent). Stage 1 interop tests now read the version/stage from `dx-app --version` at runtime, avoiding false failures after a version bump.
- **Independent verification**: `stage2-verifier` (task-21) verdict **PASS**, with no implementation defects found; it delivered 74 Rust contract tests, 21 Python comparison tests (about 20 AXML, 11 devices, 15 dumpsys/decision, 9 getprop, 15 screen cases), fake adb fixtures, and the [verifier report](evidence/stage2/verifier-report.md). OBS-01..10, GAP-1..5, and the UNVERIFIED items are recorded in §4.
- **Real-device results**: on the Xiaomi tablet 24091RPADC (`d1de99c4`, Android 17 / SDK 37), the read-only matrix completed, old/new comparison was **9/9 identical item by item**, `prepare` old->new (2.4.9 vc65 -> 3.0.0-beta.2 vc67) installed and launched, `--answer-update no/timeout` returned immediately without installing, the third-party reverse tunnel was preserved, `adb kill-server` / `adb usb` restart recovery worked, port-occupancy diagnostics worked, and `probe --serial` stayed pinned without cross-talk; after testing the phone was restored to 2.4.9 vc65 with reverse 27183/27184, with no leftover host processes.
- **Old version unaffected**: the installed `D:/DroidExtend/DroidExtend.exe` hash is still `69A1AF1C…49CF1`; the Stage 2 implementation did not change `host/`, `android/`, `tools/release.py`, or `.github/workflows/ci.yml` (after acceptance only `tools/release.py` adds beta three-line warning enforcement, see §2.11); the old 2.4.9 installation was not written by Stage 2 scripts (`settings.json` only has `update_offered` updated externally to `3.0.0-beta.2（测试版）` (beta), see §3.7).
- **Acceptance and cloud backup**: the user accepted on 2026-12-16 and instructed publishing a prerelease, then completing the automatic release (m53737); the Stage 2 implementation commit `324bef9` and tag `stage2-device` are pushed; after acceptance the version was bumped to `3.0.0-beta.3` and the prerelease backup v3.0.0-beta.3 was published (6 assets; per the user's request the release body starts with a fixed 3 lines `⚠️极度不建议更新该beta版` (strongly not recommended to update to this beta), §2.10); `releases/latest` is still v2.4.9.
- **Automatic release**: per m53737, `tools/auto_release.py` was added for one-shot orchestration (commit/push/tag/prerelease/asset verification + beta three-line warning enforcement), with added tests; details in §2.11 and `开发日志.md` (Chinese) §60.

### 1.2 Audit §9.1 Stage 2 scope and DoD mapping

| Requirement | Deliverable | Status | Evidence |
| --- | --- | --- | --- |
| adb subprocess (timeout/cancel/kill/reap), fix M12, no leftovers | `process.rs` capture file + 20 ms polling + 16 MiB truncation + timeout/cancel `taskkill /F /T` + `kill` + ≤2 s bounded reap + Drop cleanup; `transport.rs`/`adb.rs` | Done | §2.3; `dx-device` unit tests, 9 contract ProcessTransport tests, real runner tests |
| Device discovery/selection with the same semantics as old; `--serial` does not cross-talk | `devices.rs` parse/select/pinned serial; `probe`/`find_device` | Done | §2.4, §3.3, §3.4; 11 oracle cases + real device |
| Orientation/size verbatim-identical to old | `screen.rs`: `wm size` Physical->Override->raw size; `cur=` first, `SurfaceOrientation` fallback | Done | §2.4, §3.3; 15 oracle cases + real device 2136×3200 |
| reverse maintains only its own ports, never clears third-party tunnels | `reverse.rs`: removes 27183/27184 then re-adds, never `--remove-all`; `remove_own_reverse` | Done | §2.4, §3.6; unit-test assertion of no `--remove-all` + real device keeps 27299 |
| APK version reading (including DEFLATE) and safety caps | `apk/`: ZIP central directory + AXML + `miniz_oxide` inflate; caps/CRC/reject zip64 | Done | §2.5, §3.3; dist APK and about 20 AXML comparisons |
| APK install/reinstall/update confirmation/unknown/missing APK/failure hints | `apk/mod.rs`: decision table, `UpdatePrompt`, `INSTALL_FAILED_UPDATE_INCOMPATIBLE` uninstall-and-retry once, `install_hint` | Done | §2.5, §3.4, §3.5; real device old->new and no/timeout |
| D12-01 read-only diagnostics, single-step failure does not abort, PowerShell timeout reapable | `diagnose.rs` + `powershell.rs`; line order/wording verbatim to old | Done | §2.6, §3.3, §3.4; old diagnose 7 lines verbatim-identical |
| `dx-app device` CLI demonstrable, exit codes/JSON stable, Stage 1 not broken | `dx-app/src/cli/device.rs` + `prepare.rs`; 11 subcommands; 0/1/2 exit codes | Done | §2.7; unit/interop/real-device tests |
| Plain-language error messages (frozen zh/en wording) | `messages.rs`: `LocalizedMessage`, `DeviceFailure`, `DeviceEvent`, frozen helpers | Done | §2.2, §3.2; golden tests and oracle |
| Real-device connect/disconnect/reconnect/APK old->new/incompatible/no leftovers/old-version comparison | Real-device R matrix (§3.4); R-13 marked UNVERIFIED without a sample | Done (R-13 unverified) | §3.4, §4.3; evidence directory |
| No unsafe/unexplained dependencies; fmt/clippy/test all pass; docs bilingual | Only new dependency is `miniz_oxide` (DEFLATE); fmt/clippy/test/xtask all pass; reports/log/README bilingual | Done | §3.8; `gates-2026-12-16.txt` |
| Rollback feasible; old `host/` and old version unaffected | `host/` unchanged; old Python 237 pass (including 9 release-script tests); old exe hash unchanged; phone restored to 2.4.9 | Done | §3.7, §5 |

### 1.3 Deliverables

| Category | Deliverable | Notes |
| --- | --- | --- |
| Device layer | `rust/dx-device/src/{lib,adb,locator,transport,process,devices,screen,reverse,prepare,messages,powershell,diagnose}.rs` | ADB wrapper, device/size/reverse, prepare, diagnostics, and frozen wording |
| APK | `rust/dx-device/src/apk/{mod,zip,axml,inflate}.rs` | ZIP/AXML/DEFLATE reading and install/update flow; includes safety caps |
| Demo entry | `rust/dx-app/src/cli/device.rs`, `rust/dx-app/src/cli.rs`, `rust/dx-app/src/main.rs` | `dx-app device` subcommands; Stage 1 invocation unchanged |
| Stage and dependencies | `rust/dx-core/src/{lib,error}.rs`, `rust/dx-device/Cargo.toml`, `rust/Cargo.lock`, `xtask`, `.github/workflows/rust.yml` | `STAGE=2`; `DxError` adds Adb/Timeout/Cancelled/Unsupported; adds `miniz_oxide`; CI reused (unchanged) |
| Tests | `rust/dx-device/tests/stage2_contract.rs` (74), `tests/test_rust_device_interop.py` (21), fixtures, 252 module unit tests | Contract/comparison tests written by the verifier; module unit tests by the implementer |
| Documentation | This report and its Chinese mirror; `ADR.md`/`ADR.en.md` Stage 2 implementation record; root README, `rust/README.md`/`README.en.md`; `开发日志.md` (Chinese)/`CHANGELOG.en.md` §59 and §60 (prerelease and automated release) | Bilingual pairs |
| Evidence | `docs/evidence/stage2/` | Real-device matrix, old-version reference/comparison, gates, verifier report, environment and build info; post-publication auto-release verification and CI evidence are added afterwards |

### 1.4 Explicitly out of scope

- `_keep_link` auto-reconnect, session state machine, `StreamServer`, protocol handshake/uplink, touch listening/injection, virtual display/VDD, capture/encoding, WebView2/UI, updater, packaging/signing/elevated driver installation, and linkspeed benchmarking are all out of Stage 2 (Stages 3-9; D2-2).
- Does not modify old Python `host/`, `android/`, `tools/release.py`, `.github/workflows/ci.yml`, or the install directory `D:/DroidExtend`; does not replace the old entry point. After acceptance, to satisfy the user's m53737 beta-warning requirement, only `tools/release.py` adds warning enforcement and a few helper functions, and `tools/auto_release.py` is added (§2.11).
- Does not implement the 300 s update prompt/modal dialog (Stage 7); `dx-device` provides only the pure-logic `UpdatePrompt` and `PromptOutcome`, and the CLI simulates it with `--answer-update`.
- Does not automatically uninstall/overwrite other user adb tunnels (operates only on 27183/27184); the R-13 differently signed sample is left to Stage 8/release testing.

## 2. Architecture and implementation

### 2.1 Version, stage, dependencies, and toolchain

- **Version/stage**: the Stage 2 implementation baseline is `3.0.0-beta.2` (D2-0: no bump during implementation); after user acceptance, per m53737, the version was bumped uniformly to `3.0.0-beta.3` and the prerelease backup was published (§2.10). `dx_core::STAGE = 2`, `STAGE_NAME = "device-management"`; after acceptance `dx-app --version` prints `DroidExtend 3.0.0-beta.3 (stage 2: device-management)`; `xtask` samples and skeleton crate notes are synced to stage 2.
- **Dependencies**: only `dx-device` adds `miniz_oxide = "0.8"` (`default-features = false`, `features = ["with-alloc"]`, locked to 0.8.9; transitive `adler2` 2.0.1) for APK manifest DEFLATE decompression; ZIP/CRC32/AXML are implemented in-house; other crate dependencies are unchanged (`dx-core` still only serde/serde_json; the other 9 members have zero external dependencies). No async runtime or new threading library is introduced (ADR-001).
- **Toolchain**: unchanged `rust/rust-toolchain.toml` pinning `1.100.1` (minimal + rustfmt/clippy), MSVC 2022, `Cargo.lock` committed (now 4164 B); local `cargo 1.100.1 (3acc79c0c 2026-11-05)`, `rustc 1.100.1 (20ddd0171 2026-11-25)`.
- **Build artifact**: `cargo build -p dx-app --release --offline` -> `rust/target/release/dx-app.exe` **1,099,776 B**, SHA256 `D21CABBBCDEF43E5F42F2BE00C10F42000F45B4DDBE356A8B565C4788D967305` (copied to `D:/probe_test/stage2_real/dx-app.exe` for the real-device matrix); artifacts and hashes rebuilt for beta.3 after acceptance are in §2.10.

### 2.2 `dx-device` modules

| File | Responsibility | Main tests |
| --- | --- | --- |
| `lib.rs` | Module re-exports, port/package/timeout/URL constants | Constants and exports |
| `messages.rs` | `LocalizedMessage` (zh/en), `DeviceFailure`, `DeviceEvent`, `EventSink`/`CollectingSink`, frozen wording and `install_hint`/`huawei_hints`/`usb_mode_hint`/`hdc_conflict` | Contract wording golden tests |
| `locator.rs` | `adb.exe` location (`tools/platform-tools` -> PATH -> `tools/sdk/platform-tools`), APK location, default temp directory | Unit tests |
| `transport.rs`/`process.rs`/`adb.rs` | Injectable `AdbTransport`; real subprocess capture file/timeout/cancel/reap; `Adb` command table and argv, `FakeTransport` | 34 tests (including real-process ProcessTransport) |
| `devices.rs`/`screen.rs` | `adb devices -l` parsing, `probe_device`/`find_device`/`select_device`, `getprop`/phone info, `wm size`/`dumpsys` orientation/size parsing, `describe_phone`/`huawei_hints` | 34 + 15 tests |
| `reverse.rs` | `ensure_reverse` (remove then create 27183/27184), `remove_own_reverse`, `--list` parsing, events | 3 tests + real device |
| `apk/` | ZIP central directory/entries/CRC, AXML string pool and attributes, inflate, `read_apk_version`, `decide_apk_action`, `prepare_apk`, `install_apk` | Most of the 252 + 12 contract + 21 comparison |
| `powershell.rs`/`diagnose.rs` | PowerShell probing and script execution (12 s/30 s, timeout/cancel reap); read-only diagnostics (adb version, devices, port occupancy, HDC, PnP, USB hint, Huawei hints) | 11 + 21 tests + 16 contract |
| `prepare.rs` | `prepare_device`: reverse -> APK policy/install -> force-stop -> 300 ms -> launch; cancellation and events | 3 contract tests + real device |

### 2.3 ADB subprocess and transport

- **No shell**: all adb calls use an `OsString` argument list and call `CreateProcessW` directly (`CREATE_NO_WINDOW`, `stdin = null`), never through `cmd.exe`; `TMP`/`TEMP` point to a dedicated working directory; stdout/stderr are captured together.
- **Avoid pipe deadlock (fixes M12)**: output goes to a unique temporary capture file (`dx-adb-{pid}-{id}-{nanos}.log`), polled every 20 ms; output over 16 MiB is truncated with an `[output truncated at 16 MiB]` marker; non-UTF-8 is lossily decoded; ANSI is not rewritten. On timeout/cancel: `taskkill /F /T /PID` + `child.kill()` + ≤2 s bounded reap, with `Drop` as fallback; the capture file is cleaned up on success, failure, and timeout alike. The old `run` issue (second `communicate()` has no timeout after timeout) and old `_powershell` timeout issue (does not kill the child) are eliminated in this layer.
- **Return semantics**: a non-zero exit code is returned as data in `AdbOutput{code,text}` (judged by the caller); transport failures/timeouts/cancellation map to `DxError::Io/Timeout/Cancelled`; `Adb::run(serial, …)` rejects an empty/whitespace serial; `run_raw` does not pass `-s`. Default timeout 20 s; `devices`/`getprop` 25 s, `wm size`/`dumpsys` 20 s, `adb version` 10 s (falls back to `?` on failure, does not fail).
- **Testability**: `AdbTransport` accepts an injected `FakeTransport` covering all commands and failure modes; real `ProcessTransport` uses system `cmd.exe` and `powershell` to test timeout/cancel/truncation/no leftovers.

### 2.4 Device discovery, orientation/size, and reverse

- **Device parsing**: skips `List of devices attached`, daemon start/stop banners, and `adb:` chatter lines; parses `serial state key:value …`, unknown state becomes `?`, later duplicate fields override earlier ones; label is `<model|serial>  [state]  <serial>` (two spaces); checks adb rc≠0 and reports `adb failed (code N)` / `adb 没有应答` (adb did not respond). Old code unconditionally skipped the first line and ignored rc, so during daemon startup it mistook `List of devices attached` for a device (fixed as OBS-01).
- **Selection and pinned serial**: the default still selects the first `state == "device"` (old semantics compatible); `--serial` uses pinned exact matching and when absent returns “找不到序列号为 … 的设备（检查数据线和 USB 调试）” (the device with serial … was not found; check the cable and USB debugging), **never falling back to another device**; `probe --serial` looks up the pinned device first and then probes; measured `deadbeef` rc1, `d1de99c4` rc0.
- **Orientation and size**: `wm size` takes `Physical size` -> `Override size` -> bare size in order; orientation prefers `cur=WxH` from `dumpsys window displays`, falling back to `SurfaceOrientation` from `dumpsys input` × natural orientation when unavailable; anomalies return `None` rather than guessing; `display_info` matches old output.
- **reverse**: `ensure_reverse` for each of 27183 (video) and 27184 (touch) first removes its own port with `--remove` and then runs `reverse tcp:p tcp:p`; `--remove-all` is never called (asserted in the implementation); `remove_own_reverse` removes only the two own mappings and emits no event on success; transport errors emit an event and return an error; direct adb reverse tunnels are unaffected.

### 2.5 APK reading, decision, and installation

- **Reading**: parses the ZIP central directory/local headers in-house (STORED and DEFLATE supported), `miniz_oxide` decompresses `AndroidManifest.xml`, and parses the binary AXML string pool and `versionCode`/`versionName` (UTF-8/UTF-16, typed/raw, out-of-bounds/bad dtype handled safely); any anomaly or limit violation yields unknown, never panics.
- **Safety caps**: compressed entry ≤4 MiB, decompressed ≤8 MiB, entries ≤4096, central directory ≤8 MiB, CRC verification, reject zip64/encryption/multi-disk/data-descriptor anomalies; invalid input always yields unknown. Old Python accepted a 9 MiB padded manifest; Rust rejects it (OBS-04, by-design difference).
- **Decision**: `decide_apk_action` replicates the old table: no APK -> `NoApkFile`; not installed -> `InstallMissing`; `reinstall` -> `Reinstall`; phone version unknown -> `UnknownVersion`; local vs phone versionCode comparison -> `UpToDate` or `OlderOnPhone` (versionCode first; a different name with the same code is still up to date; code 0 is treated as unknown).
- **Installation**: `adb install -r`; on `INSTALL_FAILED_UPDATE_INCOMPATIBLE`, runs `uninstall` and retries once, setting `used_incompatible_fallback = true` (clears app data; documented warning); failures are reported using the frozen `install_hint` (verification failed/user restricted/insufficient storage) or the raw output; `install_apk` emits `InstallResult`/`InstallHint` events; `prepare_apk` emits `ApkFileMissing`/`NoApkFile` when the APK is missing.
- **Update prompt**: `UpdatePrompt` + `PromptOutcome` (Yes/No/TimedOut/Unavailable); `approve_on_timeout` defaults to false (matching old actual behavior: timeout does not update); `OlderOnPhone` installs only on Yes; the old 300 s block and modal-dialog problem is not carried into `dx-device` (CLI `--answer-update timeout` returns immediately; Stage 7 UI implements the prompt).

### 2.6 Read-only diagnostics and PowerShell

- **PowerShell**: candidates `System32/WindowsPowerShell/v1.0/powershell.exe` -> `powershell.exe` -> `pwsh.exe` -> `pwsh`; 12 s probe, 30 s script, 16 MiB truncation, timeout/cancel `taskkill` + `kill` + bounded reap, temp file cleanup; without PowerShell it reports “不可用” (unavailable) instead of a false report.
- **Diagnostics (D12-01)**: read-only: adb version/availability -> device list -> `getprop`/phone description -> raw/USB mode hint when no device -> PnP abnormal devices -> HDC process and port 8710 -> occupiers of 27183/27184 (`netstat` PID parsing + process name); a failed step continues; output has a fixed 7 lines including header/footer (`—— 连接诊断 ——` (connection diagnostics) … `—— 诊断结束 ——` (diagnostics end), no leading spaces), verbatim-identical to old `core.py`; JSON is `{ok,lines:[{level,text}],rendered}`; when adb is missing each line explains why; never kills processes, installs drivers, or runs `kill-server`.
- **Hints**: `huawei_hints` (5 lines), `usb_mode_hint`, `hdc_conflict`, and `install_hint` are verbatim from old wording; Chinese is default; `--lang en` switches frozen messages, but hard-coded diagnostic lines remain Chinese (D2-3/OBS).

### 2.7 `dx-app device` CLI

- **Entry**: `dx-app device <subcommand> [flags]`; without `device`, Stage 1 config load/migrate/log behavior is unchanged. Subcommands: `adb-version`, `devices`, `probe`, `info`, `screen`, `reverse` (`--list`/`--remove-own`/default ensure), `apk-version`, `apk-plan`, `apk-install`, `prepare`, `diagnose`, `help`.
- **Shared flags**: `--adb`, `--root`, `--serial`, `--package` (default `com.droidextend`, component is `{package}/.MainActivity` when non-default), `--json`, `--lang zh|en`, `--help`; `prepare`: `--answer-update yes|no|timeout|unavailable`, `--approve-on-timeout`, `--no-launch`, `--no-reinstall`, `--apk`; `reverse`: `--list`/`--remove-own`.
- **Exit codes/channels**: 0 success, 1 runtime error, 2 usage error; with `--json`, stdout carries only sorted/2-space-indented/trailing-newline JSON and human errors go to stderr; successful human output goes to stdout. Diagnostics always exit rc0, and lines go to stdout even at Error level.
- **`prepare` defaults**: `auto_launch = true`, `reinstall = true` (replicates the old `install_apk` action; the library API `PrepareOptions::default` has `reinstall = false`; the CLI disables it with `--no-reinstall`); `--answer-update` defaults to `no` (old do-not-update-by-default behavior); `prepare` flow: ensure reverse -> APK policy/install -> `am force-stop` -> 300 ms (cancellable) -> `am start`; a launch failure is only logged and does not fail prepare.
- **Safety boundary**: the `device` path does not read or write `settings.json`/logs/data directory; does not change system settings; does not run `kill-server`; never uses `--remove-all`; operates only on the selected serial.

### 2.8 Key design decisions (D2-0..D2-6)

| ID | Decision | Rationale/impact |
| --- | --- | --- |
| D2-0 | `STAGE=2`, `STAGE_NAME=device-management`; workspace/host version stays `3.0.0-beta.2` for now, bumped to `3.0.0-beta.3` in the post-acceptance prerelease | Consistent with the published prerelease; follows the Stage 1 flow |
| D2-1 | APK DEFLATE uses `miniz_oxide` 0.8.9 (`with-alloc`, no default features) | Avoids the correctness risk of a hand-written inflate; small dependency, no unsafe, no C; used only by `dx-device`; ZIP/CRC/AXML remain hand-written for auditability |
| D2-2 | linkspeed is not included in Stage 2 | Needs real 27199 speed-test/session coordination; belongs to later stages (3/7); Stage 2 adds no network listener |
| D2-3 | Hard-coded Chinese diagnostic lines remain in English mode | Verbatim compatibility with the old version takes priority; unified localization is left to Stage 7; recorded as OBS in the report |
| D2-4 | `prepare` always checks/installs the APK, ignoring the old `install_apk` setting | Actual behavior of old `prepare_device`; compatibility kept; the setting-key semantics are re-evaluated in Stage 7 |
| D2-5 | For R-12/R-13 without a differently signed sample, cover with unit tests and mark the real device UNVERIFIED | No fabricated evidence; the real old 2.4.9 (vc65) -> new upgrade was tested and passed; different signatures are left to Stage 8/release testing |
| D2-6 | Tag `stage2-device`; report/evidence location and naming | Consistent with the Stage 0/1 conventions |

### 2.9 Safety and robustness fixes over old Python

- reverse no longer runs `remove-all`, only removes/creates 27183/27184; old `prepare_device` mistakenly deleted third-party 27299 (real-device R-8 verified it is kept).
- `devices` correctly skips the daemon banner and checks adb rc; old code treated `List of devices attached` as a device row and ignored rc.
- Subprocess timeout/cancel truly kills the process tree, reaps within bounds, and cleans up the capture file; old adb second `communicate()` had no timeout and old PowerShell did not kill on timeout.
- APK parsing adds size/entry/CRC/zip64 caps against zip bombs and corrupt input; errors yield unknown without panicking.
- New `--serial` exact pinning avoids multi-device cross-talk; a missing serial fails explicitly without fallback.
- Update prompt is separated from blocking: `PromptOutcome` is pure logic and the CLI returns immediately; the old UI 300 s block is not carried into the device layer.
- Diagnostics are read-only and a failed step does not abort; they never kill HDC, install drivers, or run `kill-server`.

### 2.10 Prerelease backup `3.0.0-beta.3` (2026-12-16)

- **Trigger**: after accepting Stage 2, the user instructed (m53737) to publish a prerelease as a cloud backup, then complete the automatic release; and every release body must start with three identical lines `⚠️极度不建议更新该beta版` (strongly not recommended to update to this beta).
- **Version bump**: `3.0.0-beta.2` -> `3.0.0-beta.3`, synced across `host/version.py` (`APP_DATE=2026-12-16`), `tools/installer/DroidExtend.iss`, `android/AndroidManifest.xml` (versionCode 67->68), `rust/Cargo.toml`/`rust/Cargo.lock`, and the current versions pinned in the Rust/Python tests.
- **Behavior**: same runtime behavior as 2.4.9 (only version identifiers changed); contains no Stage 3 code, does not replace the old entry point; the `D:/DroidExtend` installation is untouched.
- **Build (2026-12-16 01:33-01:34) and hashes**:

| Artifact | Size | SHA256 |
| --- | --- | --- |
| `dist/DroidExtend-Setup-3.0.0-beta.3.exe` | 41,523,762 B | `6C9C7F6844A36459F300F19628F940FCE5E92A632996033E61A0B202C60B466E` |
| `dist/DroidExtend.apk` (68 / 3.0.0-beta.3) | 153,891 B | `5D332F4572FE3A137DC28B3A97B0B3AC80BBB814E3D70EB1BD26B8ADCF39D5E7` |
| `DroidExtend.exe` | 6,256,705 B | `03F3CBBC4E69A9E76C3D8794AD9B15CB87693FAC9C543369838054968171D77F` |
| `dist/dx-app-3.0.0-beta.3.exe` (stage 2) | 1,099,776 B | `BB06BED9EAA3A32B5EF2FB6C2D6B007CF6FA051F422AEF355C8EAA0A00F92D2B` |

- **Smoke test**: the isolated copy at `D:/probe_test/v300b3` (never run exe/installers directly inside the workspace) was launched elevated; the title bar shows `v3.0.0-beta.3`, the first log line is `DroidExtend v3.0.0-beta.3 启动` (started), and it recognized `dist/DroidExtend.apk` and reported it is already the latest version; screenshot `docs/evidence/stage2/release-3.0.0-beta.3-smoke.png`; then it exited with no leftover processes.
- **Prerelease assets (6)**: Setup, `DroidExtend.apk`, `dx-app-3.0.0-beta.3.exe`, `Stage2-AcceptanceReport-zh.md`, `Stage2-AcceptanceReport-en.md`, `Stage2-Evidence-and-Rust-Device.zip`; release page `https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.3`, `prerelease=true`, three beta warning lines at the top of the body, the verification table appended automatically by `tools/release.py` at the end; `releases/latest` is still v2.4.9.
- **Tags**: `v3.0.0-beta.3` -> prerelease commit; `stage2-device` -> Stage 2 implementation commit `324bef9`; `stage1-workspace-skeleton` -> `d96fb39`; `stage0-baseline` -> `73e6c41` (all pushed to `rust-rewrite` / tags).

### 2.11 Automatic release: `tools/auto_release.py` and beta three-line warning enforcement

- **Release warning enforcement (`tools/release.py`)**: adds `BETA_WARNING = "⚠️极度不建议更新该beta版"` (strongly not recommended to update to this beta) and `BETA_WARNING_LINES = 3`; when `is_beta_release` (`--prerelease` or the version contains `beta`) is true, `normalize_release_notes` strips any existing warning/blank lines at the start of the body and then prepends exactly 3 lines, followed by deduplication/normalization; the commit subject (`commit_subject_from_notes`) automatically skips warning lines and takes the first heading; stable releases do not get the prefix. Adds `tests/test_release_notes.py` (9 tests).
- **One-shot automatic release (`tools/auto_release.py`)**: handles beta only; usage `python tools/auto_release.py [version|--next] --notes <merged zh/en notes> [--asset ...]`. Steps: bump the version (host/iss/Android/Rust workspace and Cargo.lock/current version numbers in Rust and Python tests) -> gates (`cargo fmt --check`, `clippy -D warnings`, `cargo test --workspace --all-targets`, `xtask check`, release `dx-app` build) -> build APK/exe/Setup -> run the full Python suite (including interop) using a `dx-app.exe` copied outside the workspace -> call `tools/release.py --prerelease` (the only entry point that performs commit/push/tag/release/upload) -> verify through the GitHub API the prerelease flag, the three-line warning at the top of the body, the 6 assets' sizes and SHA256 appearing in the verification table, and that `releases/latest` is not this tag -> write `dist/auto-release-<ver>.json` (can be specified with `--summary`).
- **Options/support**: `--dry-run` only lists the plan; `--no-build` reuses existing artifacts; `--skip-gates` is for troubleshooting only; stable releases still go directly through `tools/release.py`. This beta.3 was executed end to end by `auto_release.py` (evidence `docs/evidence/stage2/auto-release-3.0.0-beta.3.json`).
- **Tests**: `tests/test_release_notes.py` 9 tests cover the three-line constant, idempotency/folding/CRLF, no prefix for stable releases, and commit-subject skipping warnings; `auto_release.py` is verified by `--dry-run` and by this real release. `AGENTS.md` has been updated with the beta warning and automatic release notes.

## 3. Verification results

### 3.1 Rust automated tests

| Suite | Count | Notes |
| --- | --- | --- |
| `dx-core` unit | 132 | Stage 1 config/paths/logging/clock/version/i18n/notify/error (including Stage 2 error variants) |
| `dx-core` `stage1_contract` | 48 | Stage 1 contract regression |
| `dx-device` unit (lib) | 252 | messages, locator, transport/process/adb, devices/screen, apk (including 88 KB adversarial tests), reverse, powershell, diagnose, prepare |
| `dx-device` `stage2_contract` | 74 | Independent verifier contract (see §3.2) |
| `dx-app` unit | 43 | Stage 1 CLI + `device` parsing/dispatch/error codes/JSON |
| `xtask` | 16 | Member/version/stage validation and test summary |
| 7 skeleton crates | 21 | 3 each |
| **Total** | **586** | 24 suites, `xtask check` PASS |

### 3.2 Independent verifier verdict (`stage2-verifier`, task-21)

- **Verdict: PASS**; no implementation defects requiring fixes were found; all differences are by-design OBS or real-device UNVERIFIED items.
- Delivered: `rust/dx-device/tests/stage2_contract.rs` (74 tests, 192,034 B), `rust/dx-device/tests/fixtures/{fake_adb.cs,axml_*.hex,deflate_*.hex}`, `tests/test_rust_device_interop.py` (21 tests, 53,235 B), and the [verifier report](evidence/stage2/verifier-report.md).
- Coverage: messages golden, devices/probe/select/getprop, screen, APK ZIP/AXML/decision/install/`prepare_apk`, reverse (asserts no `--remove-all`), prepare event order/cancel/300 ms, 16 diagnose tests, powershell real runner, 9 ProcessTransport tests; 21 Python-side comparisons against old `apkver`/`adb`/`i18n` and reconstructed `session`/`core` output.
- The verifier did not run the real-device matrix, the R-13 sample, or the full old Python suite (covered by §3.4/§3.7 of this report).

### 3.3 Old Python comparison (`rust-vs-old-compare.json`, 9/9 MATCH)

| Check | Old Python | Rust | Result |
| --- | --- | --- | --- |
| adb version | 1.0.41 | 1.0.41 | Match |
| Device label | `24091RPADC  [device]  d1de99c4` | Same as left | Match |
| physical_size | [2136, 3200] | [2136, 3200] | Match |
| screen_portrait | false | false | Match |
| describe_phone | `Xiaomi 24091RPADC · Android 17 (API 37)` | Same as left | Match |
| Local APK version | (67, `3.0.0-beta.2`) | (67, `3.0.0-beta.2`) | Match |
| Initial reverse list | `UsbFfs tcp:27183 tcp:27183` + 27184 | Same as left | Match |
| `diagnose` render | 7 lines (header/footer with no leading spaces) | verbatim-identical | Match |
| Initially installed APK | (65, `2.4.9`) | (65, `2.4.9`) | Match |

Also: `apk-plan --no-reinstall` initially decides `older_on_phone` (phone 65/2.4.9, local 67/3.0.0-beta.2); `--lang en` diagnostics are still 7 Chinese lines (D2-3).

### 3.4 Real-device test matrix (R-1..R-17, `D:/probe_test/stage2_real/`)

Environment: Xiaomi tablet 24091RPADC (`d1de99c4`, Xiaomi, Android 17/SDK 37, panel 2136×3200), adb 1.0.41, Windows 11 10.0.26100 x64, `dx-app.exe` `D21CAB…7305`; at test time the phone had 2.4.9 (vc65) installed and the repository APK was 3.0.0-beta.2 (vc67). All commands were run and recorded through the elevated service (`admin_service` 127.0.0.1:47123).

| ID | Type | Actual operation | Result | Evidence |
| --- | --- | --- | --- | --- |
| R-1 | Read-only | No device/disconnect: within the `adb -s d1de99c4 usb` restart window `devices` n=0 and `probe` rc1; unauthorized/offline/no-device messages are covered by fake adb unit tests and the oracle; **USB debugging authorization was not actually revoked / cable was not physically unplugged** | PASS (partial) | `rust-r-extra-matrix.json`, `stage2_contract`, `test_rust_device_interop` |
| R-2 | Read-only | `adb-version`, `devices`, `probe`, `info`, `screen` | PASS | `rust-readonly-matrix.json`, §3.3 |
| R-3 | Read-only | `adb kill-server` (46 ms); then `devices` auto-started the daemon in 5.33 s and only parsed 1 device even with banners in raw; `probe` 287 ms ready; `reverse` 405 ms all_ok | PASS | `rust-r-extra-matrix.json` |
| R-4 | Read-only | `--serial d1de99c4` selected; `--serial deadbeef` rc1, plain-language message, no fallback; multi-device parsing/11 oracle cases; **no second real device was attached simultaneously** | PASS (partial) | §3.6, `stage2_contract`, `test_rust_device_interop` |
| R-5 | Read-only | Unauthorized/offline wording and priority are covered by fake adb unit tests/oracle; **authorization was not revoked on the real device** | UNVERIFIED (real device) | `stage2_contract`, `test_rust_device_interop` |
| R-6 | Read-only | `screen`: Physical 2136×3200, portrait=false, same as old; resolution not changed/phone not rotated | PASS (current orientation) | `rust-readonly-matrix.json`, §3.3 |
| R-7 | Read-only | Real adb 1.0.41 + JSON; a missing adb path falls back to `?`; error channels are covered by unit/CLI tests | PASS | `rust-readonly-matrix.json`, `stage2_contract` |
| R-8 | Read-only | Create third-party `tcp:27299` first -> `reverse` ensure -> list contains 27299/27183/27184 together; after removing 27299 only the two own entries remain | PASS | `rust-r-extra-matrix.json` |
| R-9 | Read-only | Local dist APK (67, 3.0.0-beta.2); missing file rc1; unsigned (9, 1.5.1) and corrupt ZIP are compared via oracle/unit tests | PASS | `rust-readonly-matrix.json`, `rust-reverse-negative-matrix.json`, `test_rust_device_interop` |
| R-10 | Read-only | Initially `older_on_phone`, after upgrade `up_to_date`, missing APK `no_apk_file`; not-installed/unknown version covered by fake unit tests | PASS | `rust-prepare-matrix.json`, `stage2_contract` |
| R-11 | Write | Installed 67 from 65 via `prepare`: `Success`, and subsequent `apk-plan` reports 67 up to date; the `apk-install` subcommand was not run separately | PASS (via prepare) | `rust-prepare-matrix.json` |
| R-12 | Write | Old 2.4.9 (vc65) -> `3.0.0-beta.2` (vc67): `yes` installed and launched (2.25 s); `no` 726 ms and `timeout` 767 ms both returned immediately, `update_declined`, phone still 65; no 300 s block | PASS | `rust-prepare-matrix.json`, `rust-r-extra-matrix.json` |
| R-13 | Write | Differently signed/same-package-name APK sample: no such sample in the repository; the `INSTALL_FAILED_UPDATE_INCOMPATIBLE` -> uninstall -> retry-once logic is covered by `stage2_contract` | UNVERIFIED (real-device sample) | §4.3; `stage2_contract` |
| R-14 | Read-only | `diagnose` 7 lines are verbatim-identical to old; with 0.0.0.0:27183 occupied, line 5 reports `被 python (pid …) 占用` (occupied by python (pid …)), returning to “空闲” (idle) after release; no-device/PnP/HDC lines are covered by fixtures/unit tests | PASS | `rust-readonly-matrix.json`, `rust-r-extra-matrix.json` |
| R-15 | Fault injection | Real `cmd.exe` and PowerShell timeout/cancel: process tree killed, ≤2 s reap, capture file cleaned up; timeout was not injected into real adb | PASS (test level) | `stage2_contract`, `verifier-report.md` |
| R-16 | Real device | `adb -s d1de99c4 usb` 47 ms; 2.5 s later devices n=0, probe rc1; then reverse recovered in 547 ms and dumpsys was available; later probe ready, transport_id 1->2; the device layer does not auto-retry; session retry is left to Stage 3 | PASS (device level) | `rust-r-extra-matrix.json` |
| R-17 | Compatibility/rollback | Python full suite 237 OK (including 9 release-script tests); old exe hash unchanged; the Stage 2 implementation did not change `host/`/`android/`/the release flow (after acceptance only beta warning/auto_release were added per m53737); phone restored to 2.4.9 vc65 | PASS | §3.7, §6.3 |

### 3.5 `prepare` full flow and phone restore

- **Old->new (first time)**: phone 2.4.9 vc65; `prepare --no-reinstall --answer-update yes --json` rc0, 2.25 s: reverse 27183/27184 both `rc=0`; `older_on_phone` -> prompt Yes -> `install` 67 `Success`; `force-stop` rc0; `am start` output `Starting: Intent { cmp=com.droidextend/.MainActivity }`, `launched=true`; event sequence matches old wording (`apk_older` -> `apk_installing` -> `install_result` -> `app_force_stop` -> `app_launched`).
- **Second prepare (default reinstall=true)**: 11.74 s rc0, reinstalled 67 and launched; `apk-plan --no-reinstall` decides `up_to_date` (67/67).
- **Phone restore**: `adb install -r -d` refused the downgrade (`INSTALL_FAILED_VERSION_DOWNGRADE`); then `adb uninstall com.droidextend` succeeded; while installing the installed-version 2.4.9 APK, MIUI showed the “USB 安装提示” (USB installation prompt) confirmation dialog (`INSTALL_FAILED_USER_RESTRICTED`), and after tapping “继续安装” (Continue installing) on the test device it returned `Success`; the final `dumpsys package` shows vc65/2.4.9 and reverse 27183/27184 is restored. **This uninstall/reinstall clears app data on the phone**; it was executed only on the test device and has been restored.

### 3.6 reverse isolation, negative cases, and fault injection

- **reverse isolation**: third-party 27299 is kept throughout ensure and remove-own; `reverse --remove-own` rc0, no events, list becomes empty; subsequent ensure recreates 27183/27184; `--list` outputs two `UsbFfs` lines matching old.
- **Pinned serial**: before the fix, `probe --serial deadbeef` ignored serial and returned `d1de99c4`; after the fix rc1, `error=device operation failed`, `user_message=找不到序列号为 deadbeef 的设备（检查数据线和 USB 调试）` (device with serial deadbeef not found; check the cable and USB debugging), `device=null`; `probe --serial d1de99c4` rc0 ready (new unit test `probe_honors_pinned_serial_and_never_falls_back`).
- **Port occupancy**: while `0.0.0.0:27183` is listening, the diagnostic line is `端口 27183 被 python (pid 39720) 占用，投屏程序请先关掉。` (port 27183 is occupied by python (pid 39720); close the casting program first), returning to “空闲” (idle) after release.
- **adb service/USB restart**: see R-3/R-16; the daemon banner is no longer parsed as a device; the brief offline period after a USB restart is reported truthfully by the device layer, and reverse can be recreated after recovery; the retry loop is left to Stage 3.
- **Negative CLI**: `apk-version` missing file rc1/JSON error/plain-language stderr; `apk-plan` missing APK rc0 `no_apk_file`; unknown subcommand rc2, JSON stdout, version/help with no side effects.

### 3.7 Old 2.4.9 and old tests unaffected

- Installed `D:/DroidExtend/DroidExtend.exe` SHA256 `69A1AF1C…49CF1` (6256700 B) is the same as Stage 0/1; Stage 2 did not start/modify the installed exe or install the new version to `D:/DroidExtend`.
- `D:/DroidExtend/settings.json` (1059 B, SHA256 `8181AA4F…7A7D`): compared with the Stage 1 backup, only `update_offered` changed from `2.4.2-beta2（测试版）` (beta) to `3.0.0-beta.2（测试版）` (beta) (written by the external update prompt on 2026-12-15 23:44:18, not by a Stage 2 script; not rolled back).
- `git diff 1587d02..324bef9` does not include `host/`, `android/`, `tools/release.py`, or `.github/workflows/ci.yml`; after acceptance only `tools/release.py` has beta warning enforcement appended, and `tools/auto_release.py` and `tests/test_release_notes.py` are added (§2.11), with old `host/` still unchanged. Python has 207 original tests + 21 Stage 2 interop + 9 release-script tests = **237 tests OK**; Stage 1 interop assertions now read the version/stage at runtime, without loosening tolerance semantics.
- After testing, the phone was restored to 2.4.9 vc65 with reverse 27183/27184; no host `DroidExtend` processes remained; the test-created 27299 was removed.

### 3.8 Gate summary (2026-12-16)

| Gate | Result | Evidence |
| --- | --- | --- |
| `cargo fmt --all -- --check` | rc0 | `gates-2026-12-16.txt` |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | rc0 | Same as above |
| `cargo test --workspace --all-targets --offline` | 24 suites, 586 passed / 0 failed | Same as above; `stage2_contract` 74, 252 unit tests, etc. |
| `cargo run -p xtask --offline -- check` | PASS, 24 suites / 586 passed | Same as above |
| `python -B -m py_compile …` | rc0 | `gates-python-2026-12-16.txt` |
| `python -B -m unittest discover -s tests -t .` (`DX_APP_EXE=…/dx-app.exe`) | 237 tests OK (80.7 s) | Same as above |
| Documentation gates | docs 20 files 0 issues; repository docs 116 files 0 issues | See §6.2; `doc_check_docs.py`/`tools/tmp/doc_tidy_test.py` |
| Prerelease build/smoke | beta.3 isolated copy `v300b3` launch smoke (title bar/log/APK/latest version) passed | §2.10; `release-3.0.0-beta.3-smoke.png` |
| Remote CI | Runs after the prerelease commit is pushed (results in §7 and `docs/evidence/stage2/github-actions-*.json`) | GitHub Actions `Rust CI` |

### 3.9 Environment and tooling notes (not product defects)

- This session runs in the DSH sandbox, where an exe inside the workspace writing outside it reports `os error 5`: Rust tests point `TEMP`/`TMP` at `rust/target/test-tmp`; the real-device matrix copies `dx-app.exe` to `D:/probe_test/stage2_real/` and runs it there.
- adb and PowerShell must be started through the elevated service (127.0.0.1:47123); a normal-privilege adb fails due to daemon/TEMP permissions. The entire real-device matrix ran through that service.
- When elevated Python used `subprocess.run(capture_output=True)` to start the adb daemon for the first time, the daemon inherited the pipe so `communicate()` did not return (a test-orchestration issue, not a dx-app defect); switching to file redirection + `Popen.wait(timeout)` worked. After the daemon has started, normal-privilege adb is unusable, so the elevated service is used uniformly.
- Real-device matrix timings (single run, including adb startup/system calls): `devices` 254 ms, `probe` 304 ms, `info` 367 ms, `screen` 643 ms, `reverse --list` 342 ms, `reverse --remove-own` 334 ms, `reverse ensure` 491 ms, `prepare` 2.25 s (install)/11.74 s (reinstall), `prepare no` 726 ms, `prepare timeout` 767 ms; no system-level performance/resource comparison was done (the device layer is dominated by adb calls and is not a Stage 2 goal).


## 4. Deviations, observations, and unverified items

### 4.1 OBS (observations, all non-blocking)

| ID | Item | Impact/disposition |
| --- | --- | --- |
| OBS-01 | `devices` parsing fixes: skips daemon banner/`List of devices attached`/`adb:` chatter lines; checks adb rc≠0; `raw` keeps original lines untrimmed; when `model:` is empty the label falls back to serial (old returned an empty name) | Normal output matches old; banner/rc cases are intentional fixes (old treated the header as a device and ignored rc); compared with 11 oracle cases |
| OBS-02 | New pinned `--serial` semantics: failure rc1, `device operation failed`, message “找不到序列号为 NOPE 的设备（检查数据线和 USB 调试）” (device with serial NOPE not found; check the cable and USB debugging) | Old had no pinned-serial capability; pinned no-fallback is verified on the real device/unit tests (§3.6) |
| OBS-03 | With a missing APK, `apk-plan` still queries the phone first (`pm path`) and then returns `no_apk_file`; `versionCode > u32::MAX` yields unknown | Decision result is the same, only call order/extreme values differ; does not affect the real device or old 2.4.9 |
| OBS-04 | APK safety caps: single-entry decompressed 8 MiB, compressed 4 MiB, central directory 8 MiB, entries 4096; old accepted a 9 MiB padded manifest, Rust rejects it as unknown | By-design safety difference; documented in §2.5; real APK is only ~154 KB |
| OBS-05 | `DeviceEvent::render(lang)` returns a `LocalizedMessage` containing both zh/en without filtering by lang; the caller picks the text | API signature is easy to misread; all output wording is correct; the Stage 7 UI selects text by lang when consuming events |
| OBS-06 | Diagnostic header/footer have no leading spaces: `—— 连接诊断 ——` … `—— 诊断结束 ——`; always rc0, lines go to stdout even at Error level | Verbatim-identical to old `core.py` actual output (the research draft indentation was not adopted) |
| OBS-07 | When running any `dx-app` command under an isolated `USERPROFILE/LOCALAPPDATA`, Windows automatically creates empty `profile/AppData`-type directories; `DROIDEXTEND_HOME` is empty and settings/log/data are not written | OS behavior; the `device` path itself does not write the data directory |
| OBS-08 | ProcessTransport: the capture file is deleted after success/failure/timeout/cancel; >16 MiB appends a truncation marker; timeout/cancel does `taskkill /F /T` + `kill` + ≤2 s reap; unwritable TMP falls back to system temp | Covered by 9 real-process tests; M12 fix |
| OBS-09 | CLI exit codes/channels: usage error rc2 (human stderr / JSON stdout with empty stderr); runtime rc1; JSON and human messages/diagnostics are split; when `apk-version` is missing, JSON still prints `APK file not found` to stderr; human success output is `<path>: <versionName> (versionCode N)` | Consistent with the contract; covered by the verifier and CLI unit tests |
| OBS-10 | Real PowerShell runner tests are serialized with a mutex (shared pid-prefix temp files) | Test-only race; does not affect the implementation |

### 4.2 GAP (inherited from Stage 2 research; out of this stage's scope)

- **GAP-1**: Not wired into session/casting/touch frames; device-level verification ≠ end-to-end reconnect (Stages 3/7).
- **GAP-2**: No UI update prompt dialog; the CLI simulates it with `--answer-update`; the 300 s/modal-dialog issue is left to Stage 7.
- **GAP-3**: Driver installation, Device Manager, and elevated operations are not in Stage 2; only read-only diagnostic info/constants are provided.
- **GAP-4**: linkspeed/automatic port speed limiting is not implemented (D2-2).
- **GAP-5**: Python interop does not re-cover CLI argv sequences for reverse/`prepare`/`apk-install`, diagnose CLI line order, or ProcessTransport timeout/cancel/leftovers; they are covered by fake/real-process tests in Rust `stage2_contract`.

### 4.3 UNVERIFIED (not fabricated; left for later)

| Item | Notes | Plan |
| --- | --- | --- |
| R-1 real device no device/unplug/unauthorized | Only measured `devices` n=0/probe rc1 within the `adb usb` restart window; USB debugging authorization was not actually revoked and the cable was not physically unplugged; unauthorized/offline wording is covered by fake adb/comparisons | To be added during Stage 3 session reconnect testing |
| R-4 multi-device | Single-device real run; multi-device parsing and pinned no-fallback are covered by 11 oracle/contract tests; no second real device was attached at the same time | To be added when multiple devices are available |
| R-5 unauthorized/offline on real device | Only fake adb/oracle; authorization was not revoked on the real device | To be added in Stage 3/acceptance |
| R-13 differently signed APK | The repository has no signed old-version/heterogeneous-signature sample; the `UPDATE_INCOMPATIBLE` -> uninstall -> retry logic is covered by `stage2_contract` | Prepare a sample for Stage 8/release signing tests |
| R-15 timeout injection into real adb | Timeout/cancel/reap are covered by real `cmd.exe`/PowerShell at test level; timeout was not injected into real adb | Acceptable; ProcessTransport is generic |
| PowerShell 5.1 Chinese code page | Local PowerShell real runner passes; not verified under Chinese code pages on other target machines | To be added on site in Stage 3/7 |
| Remote CI | Stage 2 not pushed, GitHub Actions not triggered; local pinned 1.100.1 all green; CI for Stage 1 commits already succeeded | Verify after acceptance push |

### 4.4 Handling of the old-version maintenance list

- Audit §8.2 item 6 requires "listing the items in §6 that must be fixed immediately as an old-version maintenance list or Rust stage acceptance items"; Stage 0 already confirmed with the user to handle them as "Rust stage acceptance items + old Python not fixed unless blocking".
- All old-version defects touched by Stage 2 are fixed/accepted on the Rust side only: M12 adb subprocess timeout/reap (`process.rs`), reverse deleting third-party tunnels (`reverse.rs`), daemon banner/rc (`devices.rs`), APK parsing caps (`apk/`), PowerShell timeout (`powershell.rs`). Old Python keeps 2.4.9 behavior unchanged.
- Old-version items still pending for Stages 7/9-10 (close prompt/theme persistence, blocking update prompt, UI migration hints, packaging/uninstall, signing, etc.) remain in the compatibility matrix and corresponding ADR entries and are not changed sneakily in Stage 2.

## 5. Rollback and next steps

### 5.1 Rollback

- The Stage 2 implementation (`324bef9`, tag `stage2-device`) only adds Rust code, tests, and docs/evidence; it does not change `host/` and does not replace the old entry point. The beta prerelease `v3.0.0-beta.3` is a cloud backup (behavior equivalent to 2.4.9, only version identifiers differ); rollback = delete the GitHub prerelease `v3.0.0-beta.3` and the remote tag (or revert `rust-rewrite` to the `stage1` commit `1587d02`/Stage 2 commit `324bef9`); the old 2.4.9 installation and `v3.0.0-beta.2` are unaffected.
- Device side: after testing the phone is restored to 2.4.9 vc65 with reverse 27183/27184; rolling back Stage 2 requires no phone changes. The old `D:/DroidExtend` is untouched (exe hash unchanged).
- If `dx-app device` performs unexpected writes: its code path does not write settings/log/data, does not `kill-server`, never uses `--remove-all`, and does not install drivers; the subcommand can be disabled to return to Stage 1 usage.
- The automatic release script only orchestrates the existing builds/gates/`release.py`; rolling it back does not affect old-version releases; stable releases still go through `tools/release.py` (without `--prerelease` and without the beta warning).

### 5.2 Next steps

1. Stage 2 has been accepted by the user (m53737); per instructions, the `3.0.0-beta.3` prerelease, 6-asset upload, local/remote tag, and `stage2-device` push were completed, along with the automatic release script and beta three-line warning enforcement (§2.10/§2.11).
2. After each later stage is accepted: use `tools/auto_release.py --next` (or a specified beta version) to do bump, gates, build, release, and verification in one shot; stable releases still go directly through `tools/release.py`.
3. Start Stage 3 (in audit §9.1 order; pending user instruction); the Stage 2 `Adb`/`devices`/`reverse`/`apk`/`diagnose` APIs and CLI form the base for the later session/connection layer; device retry/session state machine is integrated in Stage 3.

## 6. Evidence and reproduction

### 6.1 Evidence index (`docs/evidence/stage2/`)

| File | Contents |
| --- | --- |
| `verifier-report.md` | Independent verifier report (PASS; 74 Rust + 21 Python detail tables, OBS/GAP/UNVERIFIED) |
| `real-environment.json` | Environment snapshot: dx-app/APK/old-install hashes, device, phone final state |
| `build-info.json` | Toolchain, dependencies, Cargo.lock, artifacts/old install/phone state |
| `gates-2026-12-16.txt` | Rust fmt/clippy/test/xtask output |
| `gates-python-2026-12-16.txt` | Python py_compile + 237 tests (including 9 release-script tests) output |
| `dx-app-version.txt` / `dx-app-device-help.txt` | Verbatim `--version` and `device --help` output |
| `old-python-reference.json` / `old-python-diagnose.json` | Old Python comparison baseline (device/size/info/diagnostics/APK/phone install state) |
| `rust-readonly-matrix.json` | Real-device read-only matrix (11 subcommands, timings, JSON) |
| `rust-prepare-matrix.json` | Real-device `prepare` (yes/default reinstall/plan) |
| `rust-reverse-negative-matrix.json` | reverse isolation/remove-own/negative CLI (pinned, missing APK, missing args) |
| `rust-r-extra-matrix.json` | R-3 adb restart, R-8 third-party 27299, R-12 no/timeout, R-14 port occupancy, R-16 adb usb, probe fix |
| `rust-vs-old-compare.json` | 9/9 old/new comparison |
| `release-3.0.0-beta.3-smoke.png` | Launch smoke screenshot of the beta.3 isolated copy (title bar/log/APK/latest version) |
| `auto-release-3.0.0-beta.3.json` | Post-release verification summary from `tools/auto_release.py` (6 asset sizes/SHA256, three-line warning, latest) |
| `github-actions-rust-ci-*.json` | Remote `Rust CI` run results for the prerelease commit (recorded after release) |

### 6.2 Reproduction commands

```powershell
#1) Full Rust gates (cargo is in C:/Users/15530/.cargo/bin; TEMP points inside the repo)
$env:PATH = "C:/Users/15530/.cargo/bin;" + $env:PATH
$env:TEMP = "D:/dsh projects/droid-extend/rust/target/test-tmp"
$env:TMP = $env:TEMP
cd "D:/dsh projects/droid-extend/rust"
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo test --workspace --all-targets --offline
cargo run -p xtask --offline -- check
cargo build -p dx-app --release --offline
```

```powershell
#2) Full Python suite (including Stage 1/2 interop; the release binary may be copied outside the workspace and its path passed in)
cd "D:/dsh projects/droid-extend"
$env:DX_APP_EXE = "D:/probe_test/stage2_real/dx-app.exe"
C:/Python314/python.exe -B -m unittest discover -s tests -t .
```

```powershell
#3) Real-device matrix (requires the elevated service 127.0.0.1:47123; scripts in D:/probe_test/stage2_real/)
#run_readonly_matrix.py / run_prepare_matrix.py / run_reverse_negative.py / run_r_final.py / compare_stage2.py
```

- The real-device matrix scripts run `D:/probe_test/stage2_real/dx-app.exe` (SHA256 `D21CAB…7305`) as elevated via `admin_service`; UTF-8 JSON output lands in `D:/probe_test/stage2_real/` and is then copied into this directory. The prerelease beta.3 `dx-app` is `BB06BE…92D2B` (§2.10).
- Automatic release reproduction: `C:/Python314/python.exe -B tools/auto_release.py --next --notes dist/notes-<ver>.release.md --asset dist/Stage2-AcceptanceReport-zh.md --asset dist/Stage2-AcceptanceReport-en.md --asset dist/Stage2-Evidence-and-Rust-Device.zip` (requires `GIT_EXE` and a token; when direct upload fails, set `DX_UPLOAD_PROXY=http://127.0.0.1:7897`).
- The test phone is `d1de99c4` (24091RPADC); the tests used the old 2.4.9 already installed on the real device, then installed the repository `dist/DroidExtend.apk` (67/3.0.0-beta.2); at the end it was restored to 2.4.9 vc65 with reverse 27183/27184.
- Note: test scripts and the scratch run directory are outside the repository and not committed to git; evidence JSON/text is inside the repository and auditable.

### 6.3 Old version and repository integrity

- `D:/DroidExtend/DroidExtend.exe`: 6256700 B, SHA256 `69A1AF1C6EF1017ED4A6EB1321E4376D4A66D79FC4E008044CA5D5A809549CF1` (unchanged).
- `D:/DroidExtend/dist/DroidExtend.apk`: `57D56F77…05A2` (65/2.4.9, unchanged); repository `dist/DroidExtend.apk`: `5D332F45…D5E7` (68/3.0.0-beta.3; the Stage 2 implementation baseline was 67/3.0.0-beta.2, `D56E2C4B…750F`).
- `D:/DroidExtend/settings.json`: 1059 B, `8181AA4F…7A7D`; differs from the Stage 1 backup only in `update_offered` (written by the external update prompt, not by a Stage 2 script).
- The Stage 2 implementation (`324bef9`) did not change `host/`, `android/`, or `.github/workflows/ci.yml`; after acceptance only `tools/release.py` gains beta warning enforcement and `tools/auto_release.py`/`tests/test_release_notes.py` are added; `git diff 1587d02..324bef9` verifies the implementation scope.

## 7. ADR / audit mapping

| Document | Stage 2 mapping |
| --- | --- |
| ADR-001 (no async runtime/minimal dependencies) | `dx-device` uses only synchronous threads + subprocesses; adds `miniz_oxide` (no default features, `with-alloc`, no unsafe), rationale D2-1; Stage 2 implementation record appended |
| ADR-005 (config schema v1/migration/corruption quarantine) | Stage 2 does not change the config layer; the `device` path does not read or write settings/log/data; old-data migration is provided by Stage 1 |
| ADR-010 (title bar) | Stage 2 does not involve UI; handled in Stage 7 |
| ADR-012 (toolchain/CI baseline) | Keeps pinned 1.100.1 + `rust-toolchain.toml` + `Cargo.lock`; Stage 2 implementation record appended; actually executed by GitHub Actions `Rust CI` after the prerelease push (evidence `docs/evidence/stage2/github-actions-rust-ci-*.json`) |
| User m53737 / automatic release | Beta three-line warning enforcement (`tools/release.py` + `tests/test_release_notes.py`), `tools/auto_release.py` one-shot prerelease and API verification; see §2.10/§2.11 |
| Audit §9.1 Stage 2 | Scope/DoD mapping in §1.2; R matrix in §3.4; OBS/GAP/UNVERIFIED in §4; old/new differences in §2.9 |
| Audit §8.2 old-version maintenance items | See §4.4; Stage 2 fixes are all Rust-side acceptance items, old Python untouched |
| Protocol freeze / feature compatibility freeze matrix | Stage 2 did not change protocol/config/UI wording; `adb`/`apk`/`reverse`/`diagnose` behavior comparison in §2/§3 |

## 8. Acceptance conclusion and open items

### 8.1 Conclusion

- **Stage 2 PASS (accepted by the user, 2026-12-16, m53737)**: all scope/DoD items implemented, Rust 586 / Python 237 all green, independent verification PASS, real-device read-only/old-new comparison 9/9/`prepare` old->new/restore and fault matrix passed; no blocking defects found.
- **Prerelease and automatic release completed**: per m53737, `v3.0.0-beta.3` was published (6 assets, three lines `⚠️极度不建议更新该beta版` (strongly not recommended to update to this beta) at the top of the body, `prerelease=true`, `latest` still v2.4.9); `tools/auto_release.py` one-shot orchestration is in place and was tested on beta.3 (§2.10/§2.11).
- Residual risks: the R-13 differently signed sample, R-1/R-5 real-device unauthorized/unplug, multi-device, and PowerShell Chinese code pages on other machines are left to later stages (§4.3); by-design differences OBS-01..10 are recorded.
- The old 2.4.9 installation is untouched (exe/settings/APK hashes in §6.3); the Stage 2 implementation commit `324bef9` and tag `stage2-device` are pushed; the `stage1` prerelease `v3.0.0-beta.2` remains available.

### 8.2 Confirmed by the user and follow-up arrangements

1. Stage 2 accepted; per m53737, the `3.0.0-beta.3` prerelease, `rust-rewrite` and tag push, report/evidence/dx-app upload, and remote CI trigger were completed; after each later stage is accepted, use `auto_release.py` to publish a beta backup automatically.
2. The §4 by-design differences are accepted (reverse maintains only its own ports, devices banner/rc fix, APK 8 MiB cap, `--serial` pinning, Chinese diagnostic lines D2-3, `prepare` default reinstall); OBS-01..10 are on record.
3. The R-13 differently signed sample is to be added before Stage 8/release testing; R-1/R-5 real-device unauthorized/unplug are to be done together with the Stage 3 session layer.
4. The old-version maintenance list continues to be handled as "do not fix old Python; covered by Rust stage acceptance items".
5. The next stage (Stage 3) starts pending user instruction; do not enter it early.
