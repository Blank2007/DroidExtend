<p align="center">
  <a href="assets/intro-en.svg"><img src="assets/intro-en@2x.png" alt="DroidExtend — turn your Android phone into a real second display for Windows over a single USB cable" width="100%"></a>
</p>

<p align="center">
  <a href="README.md">简体中文</a> · <b>English</b>
</p>

<p align="center">
  <a href="https://github.com/Blank2007/DroidExtend/actions/workflows/ci.yml"><img src="https://github.com/Blank2007/DroidExtend/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MITNC--1.1-red.svg" alt="License: MITNC-1.1"></a>
  <img src="https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0078D6.svg" alt="Platform: Windows 10 / 11">
  <img src="https://img.shields.io/badge/Platform-Android%205.0%2B-3DDC84.svg" alt="Platform: Android 5.0+">
  <a href="https://github.com/Blank2007/DroidExtend/releases/latest"><img src="https://img.shields.io/github/v/release/Blank2007/DroidExtend" alt="latest release"></a>
</p>

# DroidExtend

Turn an Android phone into a second display for Windows over a single USB cable. The default mode is **extended display** (an extra screen you can drag windows onto and use with the mouse); **mirror** mode (the phone shows the PC desktop) is also supported.

## Requirements

Windows 10 / 11 (x64); Android 5.0 or later.

## Download and install

Download `DroidExtend-Setup-3.5.0.exe` from [Releases](https://github.com/Blank2007/DroidExtend/releases/latest) and run it. It installs to `%LOCALAPPDATA%\Programs\DroidExtend` by default and reuses the previous install location when an older version is found.

## Usage

1. On the phone enable "Developer options → USB debugging", connect it with a USB cable and allow this computer to debug it.
2. Open DroidExtend and click "Yes" on the UAC prompt at startup. On first use, open `≡ → 设置 → 设备` (Settings → Devices) and click **安装 / 修复驱动** (Install / repair) to install the virtual display driver.
3. Under `≡ → 设置 → 画面` (Settings → Picture) choose the display mode (extended / mirror), resolution and frame rate, then click **▶ 开始投屏** (Start casting). The Android app is installed automatically.
4. Click **■ 停止** (Stop) to end casting.

The full manual is in the app under `≡ → 使用说明` (Manual).

## Wireless connection (Wi‑Fi)

When the phone and the PC are on the same LAN (or a PC hotspot / Tailscale), you can cast without a USB cable:

1. Open DroidExtend on the phone (while casting, or tap the gear in the top-right corner to open the "投屏设置" cast panel). On the PC home page switch "有线 / 无线" (USB / Wireless) to "无线" (Wireless) and wait for the phone to show up in the device drop-down. If broadcast does not get through (AP isolation, Tailscale, …), enter the PC address shown on the PC (for example `192.168.1.5:27185`) under "手动添加电脑地址" (Add a PC address manually) in the phone panel.
2. Click "配对" (Pair) on the PC device row: the phone pops up a pairing window showing a 6-digit pairing code (valid for 120 seconds). Enter that code on the PC to finish pairing. Pairing is initiated by the PC — nothing needs to be typed on the phone.
3. After pairing the PC asks whether to trust this device: "信任并记住" (Trust and remember) lets you click "连接" (Connect) directly from now on; "不信任并忘记" (Don't trust and forget) removes the device; "稍后再说" (Later) keeps the pairing, but the next connection needs pairing again. Clicking "连接" (Connect) or "开始投屏" (Start casting) makes the PC listen and send a connect request to the phone, which connects automatically.
4. Wireless connections are initiated by the PC. If the connection type the PC asks for (wireless, or USB when starting over USB) differs from the one selected on the phone, the phone first shows a confirmation card where you choose "切换" (Switch) or "保持当前" (Keep current) — the selected type is never changed silently. The phone's cast panel can disconnect / forget paired PCs and add a PC address manually; the PC device drop-down offers the same connect / disconnect / forget actions. Switching between USB and wireless does not close the panel.
5. When the wireless connection drops temporarily, the PC keeps the display and waits 30 seconds for a reconnect (showing the remaining seconds), while the phone shows a "连接断开了" (Connection lost) card with "重新连接" (Reconnect) and "断开" (Disconnect) buttons and retries automatically. Reconnecting within 30 seconds resumes casting; only the timeout or "停止" (Stop) ends the session and removes the virtual display.

The default ports are 27183 (video), 27184 (touch) and 27185 (discovery); they can be changed under `≡ → 设置 → 设备 → 高级：监听端口` (Settings → Devices → Advanced: listening ports) and take effect the next time casting starts or the engine restarts. The installer adds a firewall rule for `DroidExtend.Engine.exe`, and diagnostics check whether the three ports are in use. Extended-display mode needs DroidExtend to run as administrator (switching the virtual display device requires it); use mirror mode otherwise.

On the phone, "投屏设置 › 更多设置 › → 关于 → 检查更新" (Cast panel → More settings → About → Check for updates) shows and downloads new versions, with the download progress shown inline in the right-hand pane (the system install confirmation then takes over). Both the phone and the PC check for a new version at startup and after every connection by default; when a newer version exists they ask first and let you decide whether to update. On the phone the check can be turned off under "设置 → 关于 → 自动检查更新" (Settings → About → Check for updates automatically).

## Announcements

The app fetches announcements from [announcements.json](announcements.json) on the `main` branch: new items pop up automatically after start and leave a red dot on the Announcements button on the home screen. Only clicking the Announcements button marks them read and clears the red dot; the automatic popup does not. A Windows system notification is sent as well. Announcement checks can be toggled in `≡ → 设置 → 关于 → 公告` (Settings → About → Announcements); the announcement Windows notification can be toggled in `≡ → 设置 → 通知` (Settings → Notifications), next to a "Windows notification settings" button for checking the system settings. To publish an announcement, edit that file and push to `main` — no release is needed.

## Build from source

Rust 1.100.1 is required (see `rust/rust-toolchain.toml`). From the `rust/` directory:

```powershell
cargo xtask build all      # build the APK, exe and installer into dist/
cargo xtask check          # run all tests
```

See [rust/README.en.md](rust/README.en.md) for development notes.

Progress on the dual-process split (Engine process and service layer, UI process and Bridge rework, video and high-frequency channel conclusion, process lifecycle and stability, independent builds and updates, resource usage and performance re-measurement, final acceptance and delivery report) is in [docs/STAGE24_ENGINE.en.md](docs/STAGE24_ENGINE.en.md), [docs/STAGE25_UI_BRIDGE.en.md](docs/STAGE25_UI_BRIDGE.en.md), [docs/STAGE26_VIDEO_CHANNEL.en.md](docs/STAGE26_VIDEO_CHANNEL.en.md), [docs/STAGE27_LIFECYCLE.en.md](docs/STAGE27_LIFECYCLE.en.md), [docs/STAGE28_BUILD_UPDATE.en.md](docs/STAGE28_BUILD_UPDATE.en.md), [docs/STAGE29_PERFORMANCE.en.md](docs/STAGE29_PERFORMANCE.en.md), [docs/STAGE210_FINAL_ACCEPTANCE.en.md](docs/STAGE210_FINAL_ACCEPTANCE.en.md) and [docs/ENGINE_PROTOCOL.en.md](docs/ENGINE_PROTOCOL.en.md).

## Credits and references

Thanks to these third-party components (full licences and copyright notices are in [第三方组件许可.txt](第三方组件许可.txt); the app also opens it from `≡ → 设置 → 关于 → 第三方组件许可`):

| Component | Purpose | License | Source |
| --- | --- | --- | --- |
| **Virtual Display Driver (VDD)** | Virtual display driver | MIT | [VirtualDrivers/Virtual-Display-Driver](https://github.com/VirtualDrivers/Virtual-Display-Driver) |
| **nefcon** | Silent install / uninstall of drivers | MIT | [nefarius/nefcon](https://github.com/nefarius/nefcon) |
| **FFmpeg** | Capture and encoding fallback path | GPL-3.0 | [ffmpeg.org](https://ffmpeg.org/) |
| **NVIDIA Video Codec SDK** | NVENC headers and zero-copy interface | NVIDIA SDK License | [developer.nvidia.com/video-codec-sdk](https://developer.nvidia.com/video-codec-sdk) |
| **Android SDK Platform-Tools (adb)** | Installing the APK and setting up adb tunnels | Apache-2.0 | [developer.android.com](https://developer.android.com/tools/releases/platform-tools) |
| **Microsoft Edge WebView2** | UI rendering | Free redistributable component | [learn.microsoft.com](https://learn.microsoft.com/microsoft-edge/webview2/) |
| **Rust · tao · wry · serde · miniz_oxide** | Host program and dependencies | MIT / Apache-2.0 / Zlib | [rust-lang.org](https://www.rust-lang.org/) · [tao](https://github.com/tauri-apps/tao) · [wry](https://github.com/tauri-apps/wry) · [crates.io](https://crates.io/) |
| **R8 / D8** | Compiling dex when building the APK | BSD-3-Clause | [r8.googlesource.com/r8](https://r8.googlesource.com/r8) |
| **Inno Setup** | Generating the installer | Inno Setup License | [jrsoftware.org](https://jrsoftware.org/isinfo.php) |

Implementations we learned from (approach and pitfalls only; no code copied):

- [Microsoft Learn · Desktop Duplication API](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nn-dxgi1_2-idxgioutputduplication)
- [DirectX-Graphics-Samples · DesktopDuplication](https://github.com/microsoft/DirectX-Graphics-Samples)
- [OBS Studio · win-capture](https://github.com/obsproject/obs-studio/tree/master/plugins/win-capture)
- [Sunshine](https://github.com/LizardByte/Sunshine)
- [FFmpeg · ddagrab](https://ffmpeg.org/ffmpeg-filters.html#ddagrab)
- [NVIDIA Video Codec SDK samples](https://github.com/NVIDIA/video-codec-sdk)

Development notes: [CHANGELOG.en.md](CHANGELOG.en.md) (Chinese original: [开发日志.md](开发日志.md)); design decisions, protocol / compatibility freezes and per-stage acceptance reports are in [docs/](docs/).

## Links

- Repository: <https://github.com/Blank2007/DroidExtend>
- Issues: <https://github.com/Blank2007/DroidExtend/issues>
- License: [LICENSE](LICENSE)

Author [@Blank2007](https://github.com/Blank2007) (Void_Blank); written by an AI coding agent (DeepSeek Harness).
