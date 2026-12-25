# Wireless LAN direct connection (Plan 2): stages 2–4 acceptance report

2026-12-26. Executed per [WIRELESS_LAN_PLAN.en.md](WIRELESS_LAN_PLAN.en.md) ([中文](WIRELESS_LAN_PLAN.md)).

**Conclusion**: stage 1 (UI prototype, reviewed), stage 2 (PC backend), stage 3 (Android) and stage 4 (integration and real devices) are complete through p4-5; as the user decided, **stage 5 is not done** (no version bump, no release). The version stays 3.4.0.

## 1. Deliverables

### 1.1 New crate and protocol

| Item | Content |
| --- | --- |
| `rust/dx-lan/` | std + `dx-core` only: UDP discovery (default 27185), six-digit one-time pairing code (valid 120 s, locked after 5 wrong tries), HMAC-SHA256 challenge-response, a 32-byte random token, token delivery sealed with an XOR keystream, atomic `wireless.json` writes (corrupt file falls back to empty). Messages: `announce` / `ack` / `pair_request` / `pair_ok` / `pair_fail` / `forget_request` / `forget_ok`. |
| `rust/dx-core/src/crypto.rs` | `sha256`, `hmac_sha256`, `constant_time_eq`, `hex_encode`, `hex_decode`. |
| Ports | Video TCP 27183, touch TCP 27184, UDP discovery 27185; configurable in settings (1024–65535, distinct). |
| Video auth | After `DXH1 <hz>\n` a `DXA1 <64 lowercase hex>\n` line is required; missing / timeout / too long / mismatch are rejected and throttled (5 failures in 5 s from one IP pauses for 10 s). With `auth_token=None` behaviour is byte-for-byte the old one. |
| Touch auth | `AuthMode::Strict` + token challenge-response (`AUTH_ACTION=7`, nonce → four proof records). USB mode keeps 127.0.0.1 and its old behaviour. |

### 1.2 PC side

- **Settings**: `link` (`usb` / `wifi`) plus `host_port` / `touch_port` / `lan_port`, `KNOWN_KEYS` 51 → 55; Settings → Devices gains "Advanced: listening ports".
- **Engine**: `rust/dx-engine/src/wireless.rs` (`LanService` lifecycle, pair / forget, device JSON, error messages); the `app.rs` snapshot gains `link` / `selected` / `devices` / `wireless` and seven new `ui_act` actions: `selectLink`, `selectDevice`, `wirelessScan`, `wirelessPair`, `wirelessConnect`, `wirelessDisconnect`, `wirelessForget` (`ACT_NAMES` 30 → 37, `SET_FIELD_NAMES` 33 → 36); wireless sessions use `build_wireless_session` (listen on 0.0.0.0 + token auth, touch bound to 0.0.0.0).
- **Frontend** (`rust/dx-shell/web/app.js` + `style.css`): the fake device / wireless preview data is removed; the page consumes `snapshot.devices` / `link` / `wireless` and the seven new actions; device popover (nearby wireless devices, paired, pairing-code input, connect / disconnect / forget confirmation, local-address copy) and advanced port settings. websim: 136/136 passed.
- **Installer**: `DroidExtend LAN` inbound firewall rule (allowing `DroidExtend.Engine.exe`), deleted on uninstall; `rust/dx-device/src/diagnose.rs` gains a UDP 27185 occupancy check and diagnostic lines for the three ports (a listener owned by this app is not flagged), reading the ports from settings.
- **Tests**: dx-lan 25; dx-session / dx-input / dx-protocol 349 combined (including the new wireless auth / touch bind tests); dx-engine 163; dx-device 263; dx-core stage1_contract updated to 55 keys.

### 1.3 Android side

- **Wireless**: `LanClient` (UDP 27185 thread; announce every 1.5 s to 255.255.255.255 + each interface's directed broadcast + unicast fallback to paired PCs and PCs acked in the last 5 s + manual targets; pairing session; SharedPreferences persistence), `LanProtocol`, `WirelessActivity` (pairing-code card with countdown, nearby PCs, paired PCs, manual PC entry, UDP status line).
- **Connection**: `StreamClient` / `InputClient` take a configurable host / port / token (`DXA1` line, touch secret); the `wireless=true` path in `MainActivity` never touches adb / 127.0.0.1 and returns to WirelessActivity after disconnect / forget.
- **In-app update**: `AppUpdater`, `UpdateActivity`, `UpdateParser`, `UpdateInfo`, `UpdateResult`, `UpdateSemver`, `UpdateChecksum` (check for updates, download to `cacheDir/updates/`, SHA-256 verification, PackageInstaller session install, installer cleanup); `Detailed settings → About → Check for updates` opens this page.
- **UI refresh (1D)**: full screen (system bars hidden, no black bars); HUD drops the "capture / send" prefixes; detailed settings follow the PC style (grouped cards, label column, Material checkboxes / radios); enter / gear-panel / mode-switch / HUD-update animations; `Detailed settings → Wireless connection` reads live `LanClient` state (device name, pairing code, paired PCs) and its button opens the wireless page.
- **Tests**: `android/test/LanProtocolTest.java` (110 checks) is wired into `xtask build apk`'s `JVM_SUITES` and `.github/workflows/ci.yml`; `android/test/UpdateLogicTest.java` (121 checks) needs `org.json` and runs only by hand with a classpath.

## 2. Real-device acceptance (2026-12-26 04:31–04:55)

Environment: PC Ethernet 172.20.76.252 ↔ Xiaomi 24091RPADC (d1de99c4) Wi‑Fi 172.20.153.186, the same campus network. Preview instance in `D:\dx_bench_runs\ui_preview\run` (dx-app + dx-engine 3.4.0).

| Item | Result | Evidence / notes |
| --- | --- | --- |
| UDP discovery (broadcast) | No ack | Broadcast is unreachable in this /18 campus network; a known risk. |
| Discovery (manual address + unicast) | Pass | Adding `172.20.76.252:27185` under "Add PC manually" on the phone immediately shows DESKTOP-C8BFGFF / version 3.4.0; the address is remembered and polled by unicast after pairing. |
| Pairing | Pass | Phone shows a six-digit code → typed on the PC → log "无线配对成功，已保存这台手机的访问令牌。" with toast "已配对：24091RPADC"; the phone shows the green "已与「DESKTOP-C8BFGFF」配对成功". |
| Pairing race fix | Pass | `LanClient.handlePairRequest` does its state transition inside `synchronized (pairLock)`; the 1 s ticker can no longer see active=false with an empty outcome. |
| Connect / stream | Pass | PC starts casting → listens on 27183 / 27184 → phone connects → 2560×1600@60 NVENC VBR Q20 40 Mbps (mirror); `first frame rendered to the surface`; capture 60–61 fps / phone 60–61 fps / present 19–24 ms. |
| Ports | Pass | TCP 27183 and 27184 both Established (`172.20.76.252:27183↔172.20.153.186:45982`, `27184↔55552`). |
| Touch | Pass | `adb shell input tap 1600 1068` → PC cursor (976,350) → (448,91); `input swipe 900 800 1500 1200 400` → (964,718). |
| Disconnect | Pass | PC "断开" → logs "触摸通道已断开 / 触摸通道已停止 / native 采集已停止: 帧 10565, 字节 24899818, dropped 0 / 会话已停止 / 已停止：虚拟屏从桌面摘下，驱动保持就绪"; the phone returns to WirelessActivity showing "未连接" within about 1 s. |
| Forget | Pass | Confirming forget on the PC logs "已忘记这台无线设备，并删除了本机保存的访问令牌。" with toast "已忘记：24091RPADC", device becomes "未配对"; the phone leaves the stream, the paired list is cleared and the nearby PC shows "未配对". |
| Pairing survives reinstall | Pass | After `adb install -r` the pairing record remains; tapping "连接" on the phone then starting the stream on the PC reconnects and reaches `first frame rendered`. |
| Re-pairing | Pass | After forgetting, pairing with the new code 712 589 succeeded (04:50:02) and the next connection streamed again. |
| Live settings state | Pass | `Detailed settings → Wireless connection` shows 24091RPADC / pairing code 未开始 / paired PC DESKTOP-C8BFGFF; its button opens WirelessActivity. |
| In-app update UI | Partial | UpdateActivity shows the current version and the 3.4.0 release notes; on the phone network the download is cut by GitHub asset domains (`unexpected end of stream`, a network issue), so the full download → verify → install → cleanup chain was not exercised on a device; the failure message works and the app does not crash. |

## 3. Gates and artifacts

- Gates (2026-12-26): `cargo fmt --all -- --check` PASS; `cargo clippy --offline --workspace --all-targets -- -D warnings` PASS; `cargo xtask check` → **PASS (57 suites; 1736 passed; 0 failed; 6 ignored)**; `cargo xtask verify-version` PASS (3.4.0, versionCode 87, 39 literals); `cargo xtask build apk` / `build engine` / `build installer` exit 0; `cargo test -p xtask --offline` 89 + 27 + 20 passed.
- Artifacts:

| File | Size | SHA-256 |
| --- | --- | --- |
| `dist/DroidExtend.apk` | 236,249 B | `5c935b9c221fcb7202d6baf165c421675ec16486739f66215c3c30420ccee28a` |
| `dist/dx-app-3.4.0.exe` | 3,106,816 B | `39c04a38f7cdfa788aa205fbdf84c046928660c2e373387d3a88c60ad3610527` |
| `dist/dx-engine-3.4.0.exe` | 6,392,832 B | `a4a97af109612726a43d6c2b88cef8ac45bf377fa6b9fd512d041dd8ec11b9d0` |
| `dist/DroidExtend-Setup-3.4.0.exe` | 29,037,594 B | `5e5b4d32d9f7d909746b6f99f189bebc9e3d7da541382960508a55c0dfe26cc1` |

## 4. Known limits and uncovered areas

- **Same-subnet broadcast discovery**: only the "manual address + unicast fallback" path was verified on devices; pure broadcast discovery in a same /24 network was not measured (the phone does send to 255.255.255.255 and each interface's directed broadcast address).
- **Multiple devices / NICs / hotspots / Tailscale**: covered by unit tests and the manual-address path, not individually verified on devices.
- **In-app update download and install**: limited by the phone network cutting GitHub asset downloads; on devices only the update check and the failure message were verified. The download, verification, install and cleanup logic is covered by `UpdateLogicTest` (121 checks, manual JVM).
- **Extended mode**: switching the virtual display driver needs administrator rights; the preview engine was not elevated, so the real-device stream used mirror mode.
- **UpdateLogicTest is not in xtask**: it needs `org.json` (bundled in Android, not in the JVM), so it runs only by hand with a classpath.

## 5. Evidence locations

- PC screenshots: `D:\dx_bench_runs\ui_preview\lead_pc*.png` (device popover, pairing input, paired state, casting HUD, logs).
- Phone screenshots: `D:\dx_bench_runs\phone_ui\wl-*.png`, `lead_settings_wireless_live*.png`, `lead_wireless_via_settings.png`.
- Build / gate logs: `D:\dx_bench_runs\build_apk_final2.log`, `build_engine_final.log`, `build_installer_final.log`, `xtask_check_final2.log`, `verify_version_final.log`.
- Installer firewall / diagnostics evidence: `D:\dx_bench_runs\fw_test\`.
