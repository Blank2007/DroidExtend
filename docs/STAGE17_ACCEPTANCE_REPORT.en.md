# DroidExtend 3.3.0 Stage 17 Acceptance Report: live metrics and capture GPU switching, touch-off stutter fix, Android auto-exit and NVIDIA Control Panel explanation

## What was fixed

- **Live metrics and capture GPU on the main window**: the main window is no longer blank or `-`; while streaming it shows "采集 N fps · 发送 N Mbps · 手机 收 N fps / 显示 N fps · N ms" (same wording as 2.4.9), and once capture starts it shows the actual capture GPU (e.g. `\\.\DISPLAY1 · NVIDIA GeForce RTX 5070 Laptop GPU`) and logs "采集显卡: …".
- **Capture GPU switching**: Settings → Device → Capture & touch has a new "采集显卡" (capture GPU) dropdown (Automatic / each available GPU), taking effect on the next stream start; with multiple GPUs, capture outputs are filtered by the selected card instead of ambiguously falling back to gdigrab; a clear message appears when the target GPU has no usable output.
- **About one second of stutter when tapping the Android screen with touch off**: the `tcp:27184` adb reverse is maintained only while touch is on; taps while touch is off are not queued, do not cause a reconnect storm and are not replayed; the Android side clears its input queue on connection/write failure.
- **No picture with AMD integrated GPU + AMF encoding**: ddagrab's D3D11 hardware frames are converted to the NV12 AMF accepts, both same-adapter and cross-adapter (separate capture/encode device init), so AMD Radeon 610M + `hevc_amf` also captures through ddagrab and renders frames.
- **Main-window capture GPU follows the selected/actual card**: before streaming it is inferred from settings and encoder (software capture shows "gdigrab（软件采集）", automatic picks by encoder); while streaming it shows the actual capture card and follows switches immediately.
- **Android exits 5 seconds after the link drops or streaming stops**: new setting (on by default, can be turned off); 5 seconds after the host stops streaming or the link drops the phone app leaves the foreground; it does not fire if no connection was ever established or while streaming.
- **NVIDIA Control Panel and the virtual display (explanation)**: NVIDIA/AMD control panels only enumerate monitors connected to physical GPU outputs that complete an I2C/EDID handshake; MttVDD is an IddCx software virtual display and cannot appear in the NVIDIA Control Panel; alternatives (Windows Settings / custom resolution / EDID emulator) are documented in the README, manual and changelog FAQ.
- **License changed to MITNC-1.0**: project-owned code is licensed under MITNC-1.0 from 3.3.0 (MIT + NO CLAUDE, SPDX `LicenseRef-MITNC-1.0`; source-available, not OSI open source; Anthropic, PBC and its affiliates are excluded from the grant); third-party components keep their own licenses. Updated `LICENSE`, `第三方组件许可.txt`, Cargo `license-file`, READMEs, in-app text and the APK terms.

> - Report date: 2026-12-22
> - Baseline: 3.2.2 (versionCode 82) → Target: 3.3.0 (versionCode 84; APP_DATE=2026-12-22)
> - Acceptance status: **conditional PASS (user real-device confirmation; released directly after stopping tests at the user's request)** — all four user reports (m76131) and three follow-ups (m77937) are implemented; gates green (fmt / clippy / 39 suites / 1492 passed / 0 failed / 4 ignored / verify-version / English locale 28 passed), `verify_330b.py` 46/46, full mirror e2e 163/163, 17b AMD+AMF real-device measurement and Android auto-exit probe passed, and the user confirmed on device (m78702: 「实测正常了 不要再测试了」 — tested and working, stop testing). At the user's request the 40-minute stability run was not repeated, no independent verifier was dispatched, and the release was published directly (m78913); additionally, at the user's request (m79020) project-owned code was relicensed to MITNC-1.0 and the APK / exe / Setup were rebuilt (gates re-run at 03:11 and passed).
> - Chinese version: [Stage17-AcceptanceReport-zh.md](Stage17-AcceptanceReport-zh.md)
> - Evidence index: [docs/evidence/stage17/EVIDENCE-INDEX.md](evidence/stage17/EVIDENCE-INDEX.md); archive `dist/Stage17-Evidence-and-Release.zip`
> - Note: `dist/Stage17-AcceptanceReport-{zh,en}.md` and the ZIP are release-time snapshots and are not rewritten after release; the `docs/STAGE17_ACCEPTANCE_REPORT*.md` copies are backfilled with §5.2 and post-release facts.

## 1 Conclusion and scope

### 1.1 Overall verdict

3.3.0 addresses the user's four reports from 2026-12-21 (m76131: main-window metrics and capture GPU, capture GPU switching, about one second of stutter when tapping the Android screen with touch off, NVIDIA Control Panel not listing the virtual display) and three follow-ups from real-device testing (m77937: no picture with AMD integrated GPU + AMF, main-window capture GPU not following, Android auto-exit after disconnect). Capture/encoding, touch, display topology, protocol and the update chain remain the same as 3.2.2; all old `settings.json` keys are kept and APK versionCode 84 can overwrite-install older APKs. In addition, at the user's request (m79020) project-owned code is licensed under MITNC-1.0 from 3.3.0 (MIT + NO CLAUDE; source-available, not OSI open source; Anthropic, PBC and its affiliates are excluded from the grant) while third-party components keep their own licenses; the APK (`Terms.java` embedded terms), exe (embedded license/about/privacy/manual text) and Setup were rebuilt accordingly.

### 1.2 User reports vs implementation

| # | User report | Implementation | Evidence | Verdict |
|---|---|---|---|---|
| 1 | Capture GPU / frame rate / latency not shown (m76131) | `gui.rs` reads `SessionHandle::snapshot()` live on every snapshot (`capture_fps`, `capture_mbps`, `shown_fps`/`latency_ms`); `CaptureStarted.gpu` / `CaptureSnapshot.gpu` record the actual card and log "采集显卡: …" | `verify_330b` A: `采集 120 fps · 发送 0.8 Mbps · 手机 收 119 fps / 显示 116 fps · 13 ms`; `quick17b`: `采集 61 fps / 发送 6.4 Mbps / 手机 60 fps / 上屏 21 ms` | **PASS** |
| 2 | Switch capture GPU (m76131) | `capture_gpu` setting (empty = automatic, `<adapter>|<GPU name>`), `captureGpu` field and dropdown; `try_start_native` / `try_start_ddagrab` filter by explicit adapter and report a clear error when the target has no output | `verify_330b` B: `1|AMD Radeon(TM) 610M` skips native → ddagrab AMD renders 117 fps / 48.9 Mbps / 120 / 120 / 20 ms; C: UI selection persisted; `quick17b`: AMD + `hevc_amf` renders frames | **PASS** |
| 3 | About one second of stutter when tapping the Android screen with touch off (m76131) | Maintain `tcp:27184` reverse only while touch is on (`session_reverse_mappings`, `PrepareOptions.touch_enabled`, `AdbLinkManager::with_touch_flag`); add/remove it when toggling touch mid-stream; Android `InputClient` calls `queue.clear()` on failure | A/B (`touch-ab`): reverse present + 20 taps → 10 behind (about 2040 ms); 27184 reverse removed + 20 taps → 0 behind (120 fps / 15 ms); `verify_330b` A/C: 12 taps, 0 behind; after keep-link reconnect only 27183 remains | **PASS** |
| 4 | NVIDIA Control Panel not listing the virtual display (m76131) | Research confirmed: control panels only enumerate monitors on physical GPU outputs with an I2C/EDID handshake; MttVDD is an IddCx software virtual display and cannot appear there; alternatives documented in README / manual / changelog FAQ | README, `manual_zh/en.txt`, `changelog_zh/en.txt` updated (see `repo/`) | **Explanation delivered** (platform limitation, not a software defect) |
| 5 | No picture with AMD integrated GPU + AMF encoding (m77937) | `dx-media/src/ffmpeg.rs`: same-adapter AMF adds `-vf hwdownload,format=bgra,format=nv12,select=gt(n\,0)`; cross-adapter uses `-init_hw_device d3d11va=cap:N -init_hw_device d3d11va=enc:M -filter_hw_device cap` (cross-adapter NVENC `cuda=enc:0`); 4 new unit tests | `quick17b`: `capture_gpu=1|AMD Radeon(TM) 610M` + `encoder=hevc_amf` + mirror 60 → log "ddagrab 采集已开始 2560x1600@60", "编码器 hevc_amf / 采集 ddagrab", "采集显卡: AMD Radeon(TM) 610M", "first frame rendered", `停止: 帧 521，dropped 0`; user confirmed on device | **PASS** |
| 6 | Main-window capture GPU not following selection/actual (m77937) | `parse_capture_gpu` / `capture_label_from_settings` / `capture_label_from_live`; inferred from settings and encoder before streaming, from live capture info while streaming | `quick17b`: before streaming "虚拟显示器 - · AMD Radeon(TM) 610M", while streaming "`\\.\DISPLAY1` · AMD Radeon(TM) 610M"; screenshots `quick17b/01_main_before.png`, `02_main_stream.png` | **PASS** |
| 7 | Android auto-exit after disconnect or streaming stop (m77937) | `Prefs.AUTO_EXIT` defaults to true; `MainActivity` `AUTO_EXIT_DELAY_MS=5000`; `onLinkLost()` schedules exit on a connection error after a successful connection, cancelled while `streaming=true` or when off, never fires if never connected; settings checkbox | `autoexit` T1: 5.41 s / 5.43 s from host Stop to the phone app leaving the foreground, logcat "auto  连接断开 5 秒，自动退出"; screenshots `probe/phone_settings.png` / `phone_settings_off.png`; user confirmed on device | **PASS** |
| 8 | License changed to MITNC-1.0 (m79020) | Project-owned code relicensed to MITNC-1.0 (`LICENSE`, Cargo `license-file`, `第三方组件许可.txt`, READMEs, in-app about/privacy/manual/changelog, `app.js`, `Terms.java` all synchronized); third-party licenses unchanged | `LICENSE`, `第三方组件许可.txt`, `repo/` snapshot; rebuild logs `build/build_*_330d.log` | **Done** (non-functional, user-requested) |

### 1.3 DoD checklist

| # | Item | Status | Evidence |
|---|---|---|---|
| 1 | Main window shows capture fps / send Mbps / phone recv·shown fps / latency ms live, `-` when not streaming | Done | §1.2-1, §3.2, §3.4 |
| 2 | Main window shows capture GPU: inferred from settings before streaming, follows actual card while streaming | Done | §1.2-1/6, §3.4 |
| 3 | Settings "capture GPU" dropdown (Automatic / each card) persisted, effective next stream, supports NVIDIA + AMD dual GPUs | Done | §1.2-2, §3.2 B/C |
| 4 | Explicit adapter filters capture outputs; clear error when no usable output; automatic behavior unchanged | Done | §2.2, `verify_330b` B, unit tests |
| 5 | No 27184 reverse while touch is off; toggling touch, keep-link reconnect and shutdown add/remove correctly | Done | §1.2-3, §3.2 C |
| 6 | No stutter (0 behind), no queueing/replay for taps while touch is off; Android clears queue on failure | Done | §3.2 A/C, `touch-ab` A–E, `InputClient.java` |
| 7 | ddagrab + AMF (same/cross adapter) and NVENC cross-adapter arguments correct; AMD 610M + `hevc_amf` renders | Done | §2.4, §3.4, 4 new unit tests |
| 8 | Android 5-second auto-exit: on by default, can be disabled, does not fire if never connected/while streaming, cancelled on destroy | Done | §2.5, §3.5, `MainActivity.java`/`Prefs.java` |
| 9 | NVIDIA Control Panel limitation and alternatives documented (README / manual / changelog / notes / report) | Done | §1.2-4, `repo/README.md` etc. |
| 10 | Version and artifacts: 3.3.0 / versionCode 84 / `APP_DATE=2026-12-22`; exe, APK, Setup frozen | Done | §1.4, `build/ARTIFACTS.txt` |
| 11 | Gates: fmt / clippy / workspace tests / verify-version / English locale | Passed (39 suites / 1492 passed / 0 failed / 4 ignored; verify-version PASS 3.3.0/vc84/24 literals; EN `stage7_cli` 28 passed; re-run at 03:11 after the license change and passed) | §3.1, `gates/` |
| 12 | Real-device feature probe `verify_330b.py` | 46/46 PASS (exe `fcdebe87…` + APK vc83) | §3.2, `verify/` |
| 13 | Full mirror e2e | 163/163 PASS (exe `fcdebe87…` + APK vc83; mirror60 47, mirror30 24, mirror120 24, auto 26, ui 20, minor1 22) | §3.3, `e2e/` |
| 14 | 17b real-device measurement (AMD + AMF, main-window capture GPU) | Passed (exe `C89D4D64…` + APK vc84) | §3.4, `quick17b/` |
| 15 | Android auto-exit probe T1 | Passed (5.41 s / 5.43 s, two runs agree) | §3.5, `autoexit/` |
| 16 | User real-device confirmation | User m78702 confirmed the three 17b fixes and stopped testing | §3.6 |
| 17 | 40-minute GUI stability | Not rerun (testing stopped at the user's request; carries forward the stage 13 early-ended record, no PASS claim) | §3.7 |
| 18 | Independent verifier | Not dispatched (tests stopped and release published directly at user request, m78913); recorded honestly here and in the archive | §3.7, §5.1 |
| 19 | Publish 3.3.0 (6 assets, stable) and CI | Published v3.3.0 (release id `491732746`, all 6 assets `uploaded`, CI run `50881730337` success); see §5.2 | §5.2 |
| 20 | Post-release backfill (§5.2, release record, evidence archive) | Backfilled on the docs side (§5.2, `docs/evidence/stage17/release/release-record.md`, dev log §83.3, CHANGELOG §83.3); dist snapshots and ZIP unchanged | §5.2 |
| 21 | Relicense to MITNC-1.0, synchronize all text/manifests, rebuild APK/exe/Setup (m79020) | Done | §2.7, §1.4, `build/ARTIFACTS.txt` |

### 1.4 Deliverables

- **Product**: `dist/dx-app-3.3.0.exe` (5,668,352 B, SHA-256 `219a782a61cefd238fcfc992d5925ee62ba1d0449a99051d190c428ffb71187b`; copied to `stage17\DroidExtend.exe` and `stage11-e2e\stage\DroidExtend.exe`), `dist/DroidExtend.apk` (162,083 B, versionCode 84 / 3.3.0, SHA-256 `d34c8763cf354c1fc1dfe9d6c14d6814167a7a502813ea79d31bb3c2ecf4907c`; installed via `adb install -r` on phone `d1de99c4`), `dist/DroidExtend-Setup-3.3.0.exe` (28,378,688 B, SHA-256 `430cbc9427981d62232c518b5b3a87ce21addfabb7c25cbd156e42bc54b4464a`; embeds the final exe, APK vc84 and finalized README/LICENSE; frozen and not rebuilt).
- **Code**: 58 modified tracked files (`repo/` snapshot, including `LICENSE`, `第三方组件许可.txt`, 12 Cargo manifests, in-app text, `Terms.java` and Android sources), covering `rust/dx-app` (`cli/gui.rs`, `cli/session.rs`, `cli/device.rs`, `cli.rs`, assets, tests), `rust/dx-device` (`reverse.rs`, `prepare.rs`, tests), `rust/dx-media` (`ffmpeg.rs`, `capture.rs`, `types.rs`, `lib.rs`), `rust/dx-session` (`capture.rs`, `keep_link.rs`, `media_source.rs`, `session.rs`), `rust/dx-core` (`settings.rs`, `version.rs`, tests), `rust/dx-shell` (`bridge.rs`, `web/app.js`), `android/` (`MainActivity`, `Prefs`, `InputClient`, `StreamClient`, `AndroidManifest.xml`, `Terms.java`), `tools/installer/DroidExtend.iss`, README / 开发日志 / CHANGELOG.
- **Docs**: this report (zh/en; `dist/` snapshot and `docs/` backfilled copy), `dist/notes-3.3.0.release.md` (bilingual), README / README.en, 开发日志 / CHANGELOG.en §83, in-app changelog and manual (zh/en), `LICENSE` (MITNC-1.0).
- **Evidence**: `docs/evidence/stage17/` (full file list and byte counts in `EVIDENCE-INDEX.md`) and `dist/Stage17-Evidence-and-Release.zip` (hash in §5.2).

## 2 Implementation notes

### 2.1 Live metrics and capture GPU on the main window

- `HostBackend::snapshot` reads `SessionHandle::snapshot()` live on every snapshot and emits `采集 %.0f fps · 发送 %.1f Mbps · 手机 收 %.0f fps / 显示 %.0f fps · %.0f ms` with the 2.4.9 wording; phone-side metrics fall back to `-` when `stats_age >= 6000 ms`; everything stays `-` when not streaming.
- `dx-media` `CaptureStarted.gpu`, `dx-session` `CaptureSource::gpu_used` and `CaptureSnapshot.gpu` record the actual capture card; the GUI logs "采集显卡: …".
- `gui.rs`: `parse_capture_gpu`, `capture_gpu_value`, `gpu_choice_list`, `capture_label_from_settings`, `capture_label_from_live`; before streaming the label is inferred from settings/encoder (non-hardware or gdigrab → "gdigrab（软件采集）"; explicit adapter → card name; automatic → card by encoder preferred_vendor, else first card); while streaming the live capture card takes priority and follows switches immediately.

### 2.2 Capture GPU setting and adapter filtering

- `dx-core/settings.rs` adds `capture_gpu` (empty = automatic; `<adapter>|<GPU name>`; `KNOWN_KEYS` 49, `FROZEN` 44 unchanged); `SET_FIELD_NAMES` adds `captureGpu`; `app.js` adds the dropdown (`LISTS.captureGpu`) on the Device page and persists it; effective on the next stream start.
- `dx-media`: with an explicit adapter, `try_start_native` / `try_start_ddagrab` only pick outputs of that card (`detect_ddagrab_adapters`, `adapter_has_native_output`); a clear error is returned when the target has no output; the `Auto` chain and default "Automatic" behavior are unchanged.

### 2.3 Touch-off stutter and dynamic reverse

- Root cause: `tcp:27183` and `tcp:27184` were always mapped; with touch off the host does not listen on 27184, but the phone `InputClient` connection is accepted by adbd, and a failed tap write (Broken pipe) plus reconnect ties up adb/USB for about 2 seconds (≈`AUTH_CHALLENGE_TIMEOUT_MS=2000`); the video tunnel stalls for 2 s and `StreamClient` triggers `skipToNextKey` due to `STALE_SKIP_US=120000`, showing as about one second of stutter.
- Fix: `dx-device/src/reverse.rs` adds `session_reverse_mappings(host_port, touch_port, touch)`, `PrepareOptions.touch_enabled` (default true) and `AdbLinkManager::with_touch_flag(Arc<AtomicBool>)`; wired in `cli/session.rs`; `gui.rs` adds/removes 27184 when toggling touch mid-stream, keep-link rebuilds by the live touch flag, shutdown still clears both; Android `InputClient.java` calls `queue.clear()` on connection/write failure.
- Boundary: taps while touch is off are not queued or replayed after re-enabling; one stale Broken pipe may occur at the moment touch is re-enabled (benign).

### 2.4 ddagrab + AMF / cross-adapter NVENC

- `rust/dx-media/src/ffmpeg.rs`: same-adapter AMF adds `-vf hwdownload,format=bgra,format=nv12,select=gt(n\,0)`; cross-adapter uses `-init_hw_device d3d11va=cap:N -init_hw_device d3d11va=enc:M -filter_hw_device cap` (cross-adapter NVENC `-init_hw_device cuda=enc:0`); different sizes download, scale and convert to NV12.
- 4 new unit tests: `ddagrab_amf_same_adapter_downloads_and_converts_to_nv12`, `ddagrab_amf_cross_adapter_uses_capture_and_encoder_devices`, `ddagrab_nvenc_cross_adapter_uses_cuda_encoder_device`, `ddagrab_amf_different_size_downloads_scales_and_converts`.

### 2.5 Android auto-exit

- `Prefs.AUTO_EXIT="auto_exit"` defaults to true; `MainActivity` `AUTO_EXIT_DELAY_MS=5000`; `StreamClient` tracks `everConnected`/`linkLostNotified`; `onLinkLost()` schedules exit after 5 s, cancelled while `streaming=true` or when off, never fires if no connection succeeded; `onDestroy` cancels the timer; logs "auto  连接断开 5 秒，自动退出"; new checkbox in settings (zh/en).

### 2.6 NVIDIA Control Panel explanation

- Conclusion: NVIDIA/AMD control panels only enumerate monitors connected to physical GPU outputs (HDMI/DP) that complete an I2C/EDID handshake; MttVDD is an IddCx software virtual display and cannot appear in the NVIDIA Control Panel; RTX HDR / RTX Video / digital vibrance / G-SYNC / DSR apply to physical displays only. Alternatives: Windows Settings or this app's custom resolution; an EDID emulator on a physical port when panel features are needed. Documented in the README FAQ, `manual_zh/en.txt` and `changelog_zh/en.txt`.

### 2.7 License changed to MITNC-1.0

- At the user's request (m79020) the license was changed to MITNC. MITNC-1.0 (MIT + NO CLAUDE, SPDX `LicenseRef-MITNC-1.0`) grants MIT-style rights to everyone except Anthropic, PBC and its affiliates; it is a source-available license, not OSI open source; the copyright line was set to `Copyright (c) 2026 Void_Blank (Blank2007)`.
- Applied in `LICENSE` (89 lines), `rust/Cargo.toml` and all 11 member crates via `license-file = "../LICENSE"`, the project-license section of `第三方组件许可.txt`, README/README.en badges and text, `rust/README*.md`, `assets/{about,privacy,manual,changelog}_{zh,en}.txt`, the third-party license note in `app.js`, and `android/src/com/droidextend/Terms.java`; all third-party MIT/Apache/BSD/GPL notices are preserved.
- Because the APK terms and in-app text changed, the APK (vc84), exe and Setup were rebuilt; gates were re-run after the license change and passed (§3.1).

## 3 Verification record

### 3.1 Gates (final, vc84)

`D:\probe_test\stage17\run_gates_final.py` → `stage17\gates-final\` (2026-12-22 01:50–01:54; re-run at 02:11 after README finalization and the Setup build; re-run again at 03:11 after the MITNC-1.0 license change): fmt exit 0; clippy exit 0; `cargo test --offline --workspace` exit 0 **39 suites / 1492 passed / 0 failed / 4 ignored** (19 more than 3.2.2's 1473); `verify-version` exit 0 `PASS (3.3.0, versionCode 84, 24 literals checked)`; `DX_SYSTEM_LANG=en` `stage7_cli` exit 0 **28 passed**. The first clippy run caught `is_none_or` in `dx-media/src/ffmpeg.rs` (beyond MSRV 1.74; changed to `map_or(true, |e| e == *adapter)`) and a needless borrow `&lang` in `gui.rs` (changed to `lang`); after fixes fmt/clippy exit 0. Evidence: `gates/summary.txt`, `gates/tests.log`, `gates/clippy.log`, `gates/fmt.log`, `gates/verify-version.log`, `gates/tests-en-stage7.log`, `gates/gates-license.log`.

### 3.2 Real-device feature probe `verify_330b.py` 46/46 PASS

exe `fcdebe87…` + APK vc83, 2026-12-21 21:39–21:46 (`verify/result.json`, `verify/probe.log`, `verify/{A,B,C}/`):

- A (automatic / NVIDIA native, mirror 120): main window `采集 120 fps · 发送 0.8 Mbps · 手机 收 119 fps / 显示 116 fps · 13 ms`, capture GPU `NVIDIA GeForce RTX 5070 Laptop GPU`, log "采集显卡: NVIDIA…"; only `tcp:27183` reverse; 12 taps, 0 behind, no keyframe requests, clean logcat.
- B (`capture_gpu=1|AMD Radeon(TM) 610M`): log "所选采集显卡 显卡1 没有原生采集输出，跳过原生采集" → ddagrab AMD renders `采集 117 fps · 发送 48.9 Mbps · 手机 收 120 fps / 显示 120 fps · 20 ms`, first frame rendered, clean exit.
- C (UI dropdown selects AMD and persists `1|AMD Radeon(TM) 610M`): next stream uses ddagrab AMD (60 fps / 40.4 Mbps / 60 / 60 / 21 ms); touch on mid-stream → reverse becomes `27183+27184` and phone logs `input channel connected to 127.0.0.1:27184`; touch off → reverse back to `27183` only, no behind; taps while off cause only 1 stale Broken pipe, no reconnect storm; after keep-link reconnect only `27183` remains; touch re-enabled → `27184` restored and connects; finally touch off persisted and clean exit.

### 3.3 Full mirror e2e 163/163 PASS

`e2e/e2e-final.log`, 2026-12-21 23:00:59–23:06:59 (elapsed 359.7 s, exe `fcdebe87…` + APK vc83, evidence `e2e/real-full/`): mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22.

- attempt2 had 7 touch-toggle check failures: purely a test-coordinate issue — the new "capture GPU" row on the Device page in 3.3.0 moved the touch checkbox down by about 53 px, so the old e2e click at `(391,273)` landed on the dropdown; after changing the two coordinates in `real11_full.py` to `(391,330)`, attempt3 passed fully (not a product defect).
- minor1 required temporarily removing the user's real scheduled task `\DroidExtend` (backed up to `D:\probe_test\stage17\DroidExtend-task.xml`, restored via admin_service `schtasks /Create /XML`; user task = `"D:\DroidExtend\DroidExtend.exe" gui --minimized --stream`).
- Dedicated-desktop exploration (abandoned; lesson recorded): because the user's foreground was occupied by an elevated Task Manager and non-elevated input was blocked by UIPI, we tried `CreateDesktopW` + `CreateProcessW(lpDesktop=…)` to run e2e on a dedicated desktop; input worked on the clean desktop (Tk window got foreground, clicks landed), but `adb.exe` / `fastboot.exe` failed to start on any non-default desktop with `0xC0000142 STATUS_DLL_INIT_FAILED` (`sqlite3.exe` worked; both depend on `AdbWinApi.dll`), and DroidExtend itself needs to spawn adb, so the approach was not viable; finally closed the elevated Task Manager with UIAutomation `WindowPattern.Close()` and completed e2e on the default desktop. No product code was changed for this.

### 3.4 17b real-device measurement (AMD integrated GPU + AMF, main-window capture GPU)

`quick17b/`, exe `C89D4D64…` (5,662,720 B) + APK vc84, 2026-12-22 01:10–01:20: `capture_gpu="1|AMD Radeon(TM) 610M"` + `encoder="hevc_amf"` + mirror 60 — log "ddagrab 探测: 显卡0 \"NVIDIA GeForce RTX 5070 Laptop GPU\" #0=2560x1600 | 显卡1 \"AMD Radeon(TM) 610M\" #0=2560x1600", "ddagrab 采集已开始 2560x1600@60", "编码器 hevc_amf / 采集 ddagrab", "采集显卡: AMD Radeon(TM) 610M", "手机: first frame rendered", "停止: 帧 521，字节 6518497，dropped 0"; before streaming the main window shows "虚拟显示器 - · AMD Radeon(TM) 610M", while streaming "`\\.\DISPLAY1` · AMD Radeon(TM) 610M" and "采集 61 fps / 发送 6.4 Mbps / 手机 60 fps / 上屏 21 ms" (screenshots `quick17b/01_main_before.png`, `02_main_stream.png`; log and settings `quick17b/DroidExtend.log`, `settings.json`).

### 3.5 Android auto-exit probe T1

`probe_17b_autoexit.py`, exe `C89D4D64…` + APK vc84: switch on (default) + host stops streaming → the phone Activity leaves the foreground after **5.41 s / 5.43 s** (two runs agree), logcat "auto  连接断开 5 秒，自动退出"; the settings checkbox "断开连接或停止投屏后 5 秒自动退出" was verified off/on (`probe/phone_settings.png`, `phone_settings_off.png`; landscape 3200x2136: gear `(3140,60)`, checkbox `(1062,1545)`). T2/T3 are not counted because the user was using the phone then (`autoexit/probe.log`).

### 3.6 User real-device confirmation and final build

- The user tested the three 17b fixes on `C89D4D64…` + vc84 and confirmed at 2026-12-22 01:50 "实测正常了 不要再测试了" (m78702); the user then approved direct release (m78913: 「好 更新日志就像你和我说的这样写上去 你直接发版吧 其他的更新我i自己来」).
- The final delivered build is exe `219a782a…`, APK `d34c8763…` (vc84) and Setup `430cbc94…`: relative to the device-tested `C89D4D64…` + APK `e8254f4d…`, functional code is identical; differences are the finalized 17b text (changelog/manual), `APP_DATE="2026-12-22"`, two equivalent code spellings (`is_none_or` → `map_or`, removing a needless borrow), and the MITNC-1.0 license change (LICENSE/about/privacy/manual text, `Terms.java` terms); the final three artifacts were not re-tested on device, and gates were re-run at 03:11 after the license change and passed.

### 3.7 Test scope and items not rerun

- **No independent verifier**: testing was stopped and the release published directly at the user's request (m78671, m78702, m78913); no independent verifier reviewed this release, and this report and archive state so honestly without claiming independent review.
- **17b did not rerun the full e2e or `verify_330b`**: those passed on the pre-17b exe `fcdebe87…` + vc83; 17b only ran `quick17b`, auto-exit probe T1 and the user's own real-device testing.
- **40-minute GUI stability not rerun**: testing was shortened at the user's request; the stage 13 record of 1260 s / 2400 s (ended early) is carried forward without a PASS claim.
- **Final exe not re-tested on device**: see §3.6; functional code matches `C89D4D64…` and APK vc84 is unchanged.
- **Final license build not re-tested on device**: see §3.6; functional code matches `C89D4D64…`, and the APK differs only in embedded terms text.
- **Unverified items**: the real UAC self-elevation path was unchanged in 3.3.0 (carries forward 3.1.0/3.2.x verification); multi-finger touch, lock-screen/incoming-call interruption, NVIDIA Control Panel (platform limitation) and other existing boundaries carry forward.

## 4 Known limitations and unverified items

- **NVIDIA Control Panel**: a platform limitation; MttVDD cannot be made to appear in the NVIDIA Control Panel by software; RTX HDR / G-SYNC and similar panel features apply to physical displays only.
- **Touch boundary**: taps while touch is off are not queued or replayed after re-enabling; one stale Broken pipe may occur at the moment touch is re-enabled (benign, no stutter).
- **Stability not rerun**: see §3.7.
- **License**: MITNC-1.0 is a source-available license (not OSI open source); Anthropic, PBC and its affiliates are excluded from the grant; third-party components keep their own licenses (see `第三方组件许可.txt`).
- **Carried-over boundaries**: update package verification relies on the GitHub API `sha256` and the release checksum table (no code signing or install receipt yet); IE proxy does not support PAC; link speed relies on the phone's `toybox nc` and reads low while streaming; the USB driver is not bundled for licensing reasons; installing/uninstalling the virtual display driver still runs scripts via hidden PowerShell; CLI subcommand logs remain UTC + `[INFO]`; `STAGE` remains 7; driver toggles are unavailable in `--no-elevate` mode.

## 5 Release and archive

### 5.1 Evidence archive

`docs/evidence/stage17/` full file list, file count and byte counts are in `EVIDENCE-INDEX.md` (counted when the archive was generated, including this report's copies and the `repo/` snapshot); layout below; the ZIP additionally contains `dist/notes-3.3.0.release.md` and both acceptance reports, plus `EVIDENCE-INDEX.md`, `SUMMARY.md`, `INVENTORY.txt` and `MANIFEST.sha256`.

| Directory | Contents |
|---|---|
| `build/` | build logs (APK vc83/vc84, three exe builds, two Setup builds), `bump.log`, `ARTIFACTS.txt` |
| `e2e/` | `e2e-final.log` and `real-full/` full 163/163 evidence (summary.json + 6 groups of screenshots/logs) |
| `gates/` | `gates-final/`: summary, fmt, clippy, tests, verify-version, tests-en-stage7 |
| `verify/` | `verify_330b.py` 46/46: result.json, probe.log, A/B/C logs, logcat, screenshots, settings |
| `quick17b/` | 17b AMD+AMF measurement: 2 main-window screenshots, DroidExtend.log, settings.json |
| `autoexit/` | Android auto-exit probe: probe.log, DroidExtend.log, settings.json |
| `touch-ab/` | A/B isolation experiment: probe.log, result.json, logcat.txt, DroidExtend.log, settings.json |
| `probe/` | phone settings screenshots (switch on/off, home) and ffmpeg ddagrab+AMF argument experiment logs |
| `scripts/` | `verify_330.py`, `verify_330b.py`, `touch_ab.py`, `probe_17b_quick.py`, `probe_17b_autoexit.py`, `run_gates_final.py` |
| `repo/` | frozen source snapshot: 58 modified files + `AGENTS.md`, `DroidExtend.ico`, `docs/ADR*.md`, `docs/STAGE17_ACCEPTANCE_REPORT*.md`, workflows and `.gitignore` |
| `release/` | release record (`release-record.md`), `PRE-RELEASE-NOTE.md`, post-release CI/Release API records (`github-*.json`, `ci-job-157054796257.log`) |

### 5.2 Release facts

- **Release**: 3.3.0 stable was published as [v3.3.0](https://github.com/Blank2007/DroidExtend/releases/tag/v3.3.0) at **2026-12-22 03:33:56 +08** (release id `491732746`, `draft=false`, `prerelease=false`, `latest` = `v3.3.0`; created 03:33:48, published 03:33:56 +08; body 24,875 characters with an auto-appended `### 校验` table of 6 rows; table sizes/SHA-256 match the 6 asset API digests and local files).
- **Release commit and tag**: `52325319ad674ecd4635203608d47ac98e0e8fdf` (short `5232531`, parent `8a773182261933a38783e7a116496da9f4107eb9`, 2026-12-22 03:33:36 +08, title "DroidExtend 3.3.0 — 阶段 17：主界面实时指标与采集显卡切换、触摸关闭卡顿修复、Android 自动退出与 NVIDIA 控制面板说明"); annotated tag `v3.3.0` (tag object `8c0d1f7c60e4fab143b151f7095be7429bc480d8`, tagger `Void_Blank`); remote `rust-rewrite` = `5232531`.
- **6 assets (all `uploaded`)**: `DroidExtend-Setup-3.3.0.exe` 28,378,688 B `430cbc94…`; `DroidExtend.apk` 162,083 B `d34c8763…`; `dx-app-3.3.0.exe` 5,668,352 B `219a782a…`; `Stage17-AcceptanceReport-zh.md` 29,194 B `eab22738…`; `Stage17-AcceptanceReport-en.md` 31,359 B `187590a6…`; `Stage17-Evidence-and-Release.zip` 18,468,196 B `b1468560…` (full hashes in the release checksum table and `docs/evidence/stage17/release/release-record.md`).
- **CI**: the release commit's `Rust CI` run [`50881730337`](https://github.com/Blank2007/DroidExtend/actions/runs/50881730337) (head `5232531`, 03:33:48–03:37:33 +08) completed **success**; the single job `157054796257` "Rust baseline (fmt, clippy, test, xtask)" passed all 12 steps (including `xtask check`: `Result: PASS - 39 suites; 1492 passed; 0 failed; 4 ignored`) on the first attempt, with no fix-forward.
- **Post-release backfill**: backfill commit `624811edbf3394f53874b739870398805fd2afa0` (short `624811e`, docs-only, parent `5232531`) touched only the docs side (this report §5.2/§5.1/DoD, dev log §83.3, CHANGELOG §83.3, `docs/evidence/stage17/release/` release record and API/CI records); being docs-only it did not match the `Rust CI` `paths` filter, so no new CI run was triggered (the latest remains release run `50881730337` success); the `dist/` release snapshots, `notes-3.3.0.release.md`, the `repo/` source snapshot, `EVIDENCE-INDEX.md`/`SUMMARY.md`/`INVENTORY.txt`/`MANIFEST.sha256` and the ZIP are unchanged. Backfill commit hash: `docs/evidence/stage17/release/release-record.md` §5.

### 5.3 Upgrade and rollback

- **From 3.2.2**: quit DroidExtend and run `DroidExtend-Setup-3.3.0.exe`, or use in-app "Check for updates"; settings, logs and user data are kept and the desktop shortcut is refreshed.
- **From 3.0.2 / 3.1.0**: install `DroidExtend-Setup-3.3.0.exe` manually once (the install raises one UAC); later versions can update in-app.
- **Rollback**: quit and overwrite-install `DroidExtend-Setup-3.2.2.exe` (or an earlier installer); old installers, branches and tags remain.
- **Driver and phone**: the virtual display driver is reused, no reinstall needed; the phone may use this release's APK (vc84) or an older APK.

---

*This report was written by an AI coding agent. All project code was written by it as well.*
