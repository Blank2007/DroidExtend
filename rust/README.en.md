# DroidExtend Rust workspace (v3.4.0)

<p align="center"><a href="README.md">简体中文</a> · <b>English</b></p>

The Windows host (`dx-app`), Android client and build/release tooling for DroidExtend, currently **3.4.0** (2026-12-25).

- Version source: `[workspace.package].version` in `Cargo.toml`; `dx-core::VERSION` is compiled from it and `cargo xtask verify-version` checks every other version literal.
- Toolchain: Rust 1.100.1 (`rust-toolchain.toml`, `x86_64-pc-windows-msvc`).
- License: MITNC-1.1 (MIT + No Capture, see `LICENSE` at the repository root).

## Members

| Member | Responsibility |
| --- | --- |
| `dx-core` | Settings schema, version, paths and logging, error types |
| `dx-protocol` | Video header and payload formats, touch records, clock drift |
| `dx-device` | ADB child processes, device discovery, APK version and install |
| `dx-display` | Win32 display control and the virtual display driver |
| `dx-media` | Native capture / ffmpeg child processes, encoder selection |
| `dx-input` | Touch listener and `SendInput` injection |
| `dx-session` | Session state machine and stream server |
| `dx-update` | In-app update (check, verify, download, install script) |
| `dx-lan` | Wireless LAN direct connection: UDP discovery, six-digit pairing, tokens and pairing store |
| `dx-engine-protocol` | Typed UI↔Engine protocol (envelope, requests/responses/events, DTOs, errors, version and capability negotiation) |
| `dx-ipc` | Windows Named Pipe transport for UI↔Engine (framing, request matching, event queues, timeouts, peer checks, reconnect) |
| `dx-engine` | Engine process entry (`DroidExtend.Engine.exe`), service layer and UI command dispatch |
| `dx-shell` | Native window (tao/wry + WebView2), tray, single instance |
| `dx-app` | Entry point, subcommands and GUI backend |
| `xtask` | Version, check, build and release entry point |

## Commands

Run from the `rust/` directory:

```powershell
cargo xtask version          # workspace version and members
cargo xtask check            # run all tests and summarise
cargo xtask verify-version   # verify version literals
cargo xtask build all        # build the APK, exe and installer into dist/
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
```

`cargo xtask` is an alias in `.cargo/config.toml` (`run --package xtask --`).

## Documentation

- Project overview: [root README](../README.en.md)
- Development rules: [AGENTS.md](../AGENTS.md)
- Acceptance reports and decisions: [docs/](../docs/)
