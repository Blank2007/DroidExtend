# Wireless LAN Direct Connection (Option 2) — Phased Execution Plan

Status: confirmed with the user (m13633 / m13636). Stage 1 (UI prototype only) comes first; the backend changes wait until the user has reviewed the UI.
Relevant code: `rust/dx-device`, `rust/dx-engine`, `rust/dx-session`, `rust/dx-input`, `rust/dx-shell`, `android/`, `tools/installer`.

## 0. Background and goals

- Current state (3.4.0): casting depends on `adb reverse` — the phone app connects only to `127.0.0.1:27183` (video) and `127.0.0.1:27184` (touch), and those two tunnels are created by the PC side's `adb reverse`. Without "Wireless debugging" and without USB, the phone has no listening adbd and the PC can neither discover nor connect to it.
- Goal: when the phone and the PC are on the same LAN (or a PC hotspot, or Tailscale), the phone app connects to the PC directly for video and touch — **no Wireless debugging, no USB, no adb**.
- Pairing happens inside the device drop-down on the home page (click the device code in the status bar to open it).
- The APK is downloaded by the user from GitHub Releases; the Android app gains an update check with in-app download and install, and deletes the installer afterwards.
- Non-goals: adb wireless debugging (Option 1); per-window casting; skipping the Android system install confirmation (the user must tap it).

## 1. Overall architecture

```
Phone app (new "Wireless connection" page)         PC Engine
  shows a 6-digit pairing code + device name        device drop-down on home page
        |  UDP broadcast/discovery (default 27185) ---> discover nearby phones (5 s TTL cache)
        |  <--- pairing request (HMAC challenge-response) -- enter the 6-digit code in the drop-down
        |  saves token                                      saves paired device (wireless.json)
        |
        |  TCP video (default 27183, phone StreamClient connects to PC, token auth)
        |  TCP touch (default 27184, phone InputClient connects to PC, token auth)
        v
   Existing video/touch protocols stay unchanged; only the host moves from 127.0.0.1 to the PC LAN IP
```

| Component | Responsibility |
| --- | --- |
| Phone app (android/) | Wireless connection page (broadcast, pairing code, paired PCs, connect/disconnect/forget, manual IP); StreamClient/InputClient with configurable host/port and token; update check, download, install, installer cleanup |
| `dx-lan` (new crate, pure Rust, no third-party deps) | UDP discovery packet codec, pairing packet and HMAC verification, token generation and encrypted transport, LAN address selection |
| `dx-core` | Reuse/promote the existing SHA-256 / HMAC-SHA256 implementation (currently in `rust/dx-input/src/auth.rs`, zero dependencies); new settings keys |
| `dx-engine` | `services/wireless.rs` (discovery cache, pairing, connect/disconnect/forget, paired list); protocol requests/events/snapshot extensions; `ui_snapshot` injects the real device list; UI bridge actions |
| `dx-session` / `dx-input` | Configurable listen address (USB mode stays 127.0.0.1; wireless mode binds the LAN address); video hello token verification; touch `AuthMode::Strict` + pairing token |
| `dx-shell` + frontend | Wireless UI in the drop-down, "Advanced: listening ports" on Settings → Devices, remove preview data, forward new actions |
| `tools/installer` / `diagnose` | Firewall inbound rules (TCP video/touch, UDP discovery, private profile); diagnostics check the configured ports |

## 2. Discovery (UDP)

- Default UDP port 27185 (configurable, see §6). While the phone's "Wireless connection" page is open, the app sends an announce packet (JSON) to `255.255.255.255:<discovery port>` and the subnet broadcast address every 1.5 s, carrying the device name, app version, discovery port and whether it accepts pairing.
- The PC Engine listens on `0.0.0.0:<discovery port>`, records the source IP + packet and caches it for 5 s TTL; devices are deduplicated by source IP.
- Multiple NICs (Wi-Fi / Ethernet / virtual / Tailscale): the NIC of the received source IP wins; networks where broadcasts do not travel (Tailscale) enter the PC address on the phone's Wireless connection page (the PC drop-down shows the local address, copyable).
- No mDNS dependency (the Rust standard library `UdpSocket` is enough). If a router's client isolation blocks broadcasts, fall back to entering the PC address on the phone (the PC drop-down shows the local address) and suggest a hotspot or Tailscale.

## 3. Pairing

- The phone's "Wireless connection" page shows a 6-digit one-time pairing code (valid 120 s, invalid after 5 failures, refreshable) and a random nonce.
- The PC enters the code in the device drop-down; on submit it unicasts a `pair_request` to the phone: PC name, PC nonce, `proof = HMAC(K, ...)`, and a 32-byte token encrypted with a keystream derived from K. K is derived from the pairing code and both nonces via iterated HMAC.
- If the proof verifies, the phone saves `{pc_id, pc_name, token}` and answers `pair_ok`; otherwise it counts the attempt and answers `pair_fail` (without extra detail beyond wrong/expired).
- After `pair_ok` the PC saves `{device_id, name, ip, ports, token}` to `wireless.json` in its data directory (current user only, atomic write).
- Paired devices do not pair again; forgetting a device removes the token on both sides; the pairing code and token never go into logs.

## 4. Connection and authentication

- After pairing the phone connects to the PC: video TCP port (default 27183) and touch TCP port (default 27184); the PC binds its LAN address (0.0.0.0 or a chosen NIC) in wireless mode only.
- Video channel: an optional token field is added to the existing hello handshake (a backward-compatible addition in `dx-protocol`); touch channel: the existing TouchAuth HMAC (`android/src/com/droidextend/TouchAuth.java`, `rust/dx-input/src/auth.rs`) with the pairing token as secret and `AuthMode::Strict`.
- Unpaired devices or bad tokens are rejected and rate-limited; the PC identifies the paired phone by source IP + token.
- USB/wired mode is kept untouched: still 127.0.0.1 + adb reverse + the existing auth behaviour.
- In wireless mode "Start casting" on the PC starts the listeners and waits for the phone; the PC no longer runs `adb install` / starts the app.

## 5. PC-side interaction

- Home page device drop-down (wireless mode):
  - top: "Nearby wireless devices" + scan status + Refresh;
  - each row: icon, device name, IP, state tag (Unpaired / Paired / Online / Offline), action buttons (Pair / Connect / Disconnect, plus Forget for paired devices);
  - tapping Pair expands an inline 6-digit code input + Cancel / Pair + the hint "See the 6-digit code on the phone's DroidExtend → Wireless connection page";
  - inline red errors: wrong code / expired / no response;
  - bottom: shows this computer's own address (LAN/Tailscale IP + discovery port, copyable) for the phone's manual fallback when broadcast does not work; the PC never asks the user to type its own IP. Empty state reminds the user to use the same Wi-Fi and open DroidExtend → Wireless connection on the phone.
- Status-bar dot (green when the Engine link is connected, red otherwise), the Wired/Wireless switch and the device-code display stay as they are.

## 6. Custom ports (advanced option)

- Defaults unchanged: video 27183, touch 27184, discovery 27185.
- Settings → Devices gains an "Advanced: listening ports" section with three number inputs (video, touch, discovery) and "Restore defaults", collapsed under Advanced by default.
- `rust/dx-core/src/settings.rs` gains `host_port`, `touch_port`, `lan_port` (KNOWN_KEYS 51 → 54), range 1024–65535 and pairwise distinct; invalid values fall back to defaults with a notice.
- A change takes effect on the next casting session or Engine restart; every port user reads the config: `dx-session` video listener, `dx-input` touch listener, `dx-lan` discovery, USB `adb reverse` mappings (`dx-device`), `diagnose` port checks.
- The phone learns the PC's three ports from the discovery/pairing packets and needs no separate configuration; manual IP input takes `IP:discovery-port` (default 27185 when omitted).

## 7. Android side

- Wireless connection page: device name, 6-digit pairing code (countdown, refresh), paired PC list (connect / disconnect / forget), manual PC IP input, waiting-for-connection status.
- UDP broadcast and receiving pairing requests; on success save the PC config (id, name, IP, three ports, token).
- `StreamClient` / `InputClient`: configurable host and port; USB mode still 127.0.0.1; wireless mode uses the PC IP + token auth.
- Update check: request GitHub `releases/latest`, compare the tag with the local versionName; silent check at startup (at most once per 24 h) plus a manual "Check for updates". When a newer version exists: dialog → in-app APK download (HTTPS, into `cacheDir/updates/`, with progress) → size/SHA-256 verification (when the API provides a digest) → system install confirmation → the new version deletes the leftover installer at startup (**installer deleted after the update**).
- Installation: submit through a `PackageInstaller` session (the project is plain Java with no Gradle/AndroidX, so no FileProvider dependency); declare `REQUEST_INSTALL_PACKAGES` in the manifest and guide the user to allow "Install unknown apps"; the old process is killed by the system on install, so cleanup happens when the new version starts.
- First install: the app/docs point the user to GitHub Releases to download the latest APK.

## 8. Protocol extensions (`dx-engine-protocol`)

- New requests: `wireless_scan`, `wireless_pair {device_id, code}`, `wireless_connect {device_id}`, `wireless_disconnect {device_id}`, `wireless_forget {device_id}`.
- Event: `wireless_devices_changed` (or reuse `device_changed` with a link field).
- Snapshot `devices` gains optional fields: `link` (usb/lan), `paired`, `ip`, `ports`; `Feature::WirelessLan`.
- Protocol stays 1.0 + capability bits (older peers degrade unknown capabilities); add the requests to `docs/ENGINE_PROTOCOL.md`.
- The `devices` field in `ui_snapshot` keeps the shape the frontend already expects: `{id, name, meta, state, link, paired}`.
- UI bridge `ActName` gains: `SelectDevice`, `WirelessScan`, `WirelessPair`, `WirelessConnect`, `WirelessDisconnect`, `WirelessForget`.

## 9. Phased tasks (mirrors the task tree)

| Phase | Content |
| --- | --- |
| Phase 0 | Finalize the plan: this document (Chinese + English) and the task tree |
| Phase 1 (first, frontend only) | 1.1 Wireless structure, state tags and buttons in the drop-down; 1.2 inline pairing-code input with simulated verification; 1.3 build the preview, screenshot it, wait for user review |
| Phase 2 (PC backend) | 2.1 `dx-lan` discovery/pairing/token; 2.2 advanced port option (settings + Settings → Devices); 2.3 configurable listen addresses and authentication; 2.4 Engine wireless service and protocol extensions; 2.5 real device list wiring, remove preview data, `find_device_pinned`; 2.6 installer firewall rules and diagnostics port checks; 2.7 PC-side tests and USB regression |
| Phase 3 (Android) | 3.1 Wireless connection page; 3.2 UDP discovery and pairing handshake; 3.3 StreamClient/InputClient configurable host/port and token; 3.4 update check and in-app download; 3.5 PackageInstaller install and installer cleanup; 3.6 JVM tests and manifest permissions |
| Phase 4 (integration and device tests) | 4.1 Same Wi-Fi pair → cast → touch; 4.2 reconnect/disconnect/forget/multi-device/multi-NIC/hotspot/Tailscale; 4.3 no-adb environment and security tests; 4.4 advanced port option and USB regression; 4.5 gates and device-test report |
| Phase 5 (docs and release) | 5.1 Update ENGINE_PROTOCOL, manual/FAQ, README; 5.2 dev log/CHANGELOG, version and release notes; 5.3 Release 3.5.0 (pre-release) and check GitHub Release |

## 10. Acceptance criteria

- Same Wi-Fi: open DroidExtend → Wireless connection on the phone, the device appears in the PC drop-down, enter the 6-digit code, Connect, Start casting works and touch works — no USB, no Wireless debugging, no adb started.
- Reconnect after a drop needs no new pairing; forgetting a device requires pairing again; wrong codes are rejected and rate-limited.
- Multiple phones, multiple NICs, hotspot, Tailscale manual IP all work; client-isolated campus networks get a clear hint.
- Changing ports on Settings → Devices is used by the next session while USB mode still works; defaults unchanged.
- The Android update check finds a new version, downloads in-app and launches the installer; the installer is deleted after the update.
- Unpaired devices are rejected; logs contain no token or pairing code; `cargo fmt --all -- --check`, `cargo clippy --offline --workspace --all-targets -- -D warnings`, `cargo xtask check` all pass; USB mode regression passes.

## 11. Security model

- Listen on LAN interfaces only; never on the public interface; no UPnP port mapping.
- 6-digit pairing code: 120 s validity, invalid after 5 failures, refreshable; pairing uses HMAC challenge-response, the code never crosses the wire in clear text; the token travels encrypted with a key derived from the code.
- Connection auth: video hello token verification; touch TouchAuth (secret = token, `AuthMode::Strict`); failures rate-limited.
- Token storage: PC `wireless.json` in the current user's directory; phone SharedPreferences; never logged or put in URLs.
- No arbitrary command execution; new code in Rust (AGENTS rule); no third-party zip scripts/exe/old APK/MITNC-1.0 license bundled.

## 12. Risks and mitigations

| Risk | Mitigation |
| --- | --- |
| Router client isolation / blocked broadcasts | Enter the PC address on the phone's Wireless connection page (the PC drop-down shows the local address); suggest hotspot or Tailscale |
| Windows firewall | Installer inbound rules (TCP video/touch, UDP discovery, private profile) + first-run hint; diagnostics check |
| Phone battery optimisation kills the app | Foreground service + keep-awake (extend the existing KeepAlive mechanism) |
| Other LAN users connecting/sniffing | Time-limited pairing code + HMAC challenge-response + token auth + failure rate limit |
| Wrong NIC/IP selected | Use the broadcast source IP; manual IP fallback on the phone |
| Port in use / conflicts | Settings validation + diagnostics showing the occupying process; custom ports |
| GitHub unreachable / download fails | Update check fails silently; download failure is retryable and never blocks casting |
| System install permission denied | Guide to "Install unknown apps"; fall back to opening the GitHub Release in a browser |
| Android version differences | Plain Java + PackageInstaller (API 21+); JVM tests cover protocol, version comparison, parsing |

## 13. Confirmed decisions

- Wireless uses Option 2 (LAN direct), not adb wireless debugging.
- Pairing happens in the home-page device drop-down; the phone shows a 6-digit code and the PC enters it (recommended option).
- Ports: defaults unchanged; Settings → Devices gains an "Advanced: listening ports" custom option.
- Update check: in-app download and install; installer deleted after the update.
- UI first (Phase 1), backend after review; the user downloads the APK from GitHub.
- The PC never asks for its own IP: on the same LAN discovery supplies the address automatically; the PC drop-down only displays the local address (copyable) for the phone's cross-network fallback, and manual IP input lives solely on the phone's Wireless connection page.
- Everything else as recommended: UDP broadcast discovery (no new deps); default ports 27183/27184/27185; wireless "Start casting" starts listeners and waits for the phone; protocol stays 1.0 + capability bits.
