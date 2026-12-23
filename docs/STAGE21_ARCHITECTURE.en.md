# Stage 1: Target Architecture and Boundary Definition

> Basis: "DroidExtend dual-process split and interface design stage task (revision v2)" §3, the stage 0 audit [STAGE20_DUAL_PROCESS_AUDIT.en.md](STAGE20_DUAL_PROCESS_AUDIT.en.md) (main @ ddffe22, ADR D1–D10 frozen). Chinese version: [STAGE21_ARCHITECTURE.md](STAGE21_ARCHITECTURE.md).
> This document is the implementation baseline for stages 2–8; deviations from v2 are recorded in §5 (D3 refinement) and §11 (risks).

## 1. Goal and scope

- Split the current single-process `DroidExtend.exe` into a **UI process** (`DroidExtend.exe`, Tao + Wry/WebView2 + the existing frontend) and an **Engine process** (`DroidExtend.Engine.exe`, device/display/capture/encode/transport/input/session/settings/update/diagnostics) that talk only through `dx-engine-protocol` (strongly typed messages) + `dx-ipc` (Windows Named Pipes).
- Video frames and touch data never cross IPC; the UI receives only state and metrics (about 10 Hz).
- Keep every existing user feature, Bridge command name and parameters, the settings schema, the notification helper, single instance, the autostart command, the update and install flow, and the `DroidExtend.exe` CLI entry semantics.
- No business code changes in stage 1.

## 2. Target architecture diagram

```text
┌──────────────────────────── DroidExtend.exe (UI process, admin, D2 option B) ────────────────────────┐
│  Frontend pages (HTML/JS, dx-shell/assets; window.pywebview.api mapped to the Bridge by shim.js)      │
│      │ Bridge commands (30 acts / 33 set fields; names and return shapes unchanged)                  │
│      ▼                                                                                               │
│  dx-shell: Tao window/messages, Wry/WebView2, custom title bar, tray, notifications (balloon),       │
│            single instance, close state machine                                                      │
│  dx-app::cli::gui: UI state, forms, logs, page text, Engine connection state; no direct crate calls  │
│  dx-app::win: startup self-elevation (elevate_early), Explorer-token notification helper,            │
│               message_box, shell_open                                                                │
│  dx-app::cli::notify: hidden notify subcommand (notification-helper entry)                           │
│  Local duties: testNotify, open_url/open_dir, doc, saveLog, answer overlay, privacy/acceptTerms text, │
│                quit                                                                                  │
└───────────────┬───────────────────────────────────────────────────────────▲──────────────────────────┘
                │ dx-ipc client (Named Pipe \\.\pipe\DroidExtend.Engine.<user SID>)         │
                │ frames: u32 LE length + JSON; handshake/request/response/event,        │
                │ request_id correlation, monotonic seq                                  │
┌───────────────▼───────────────────────────────────────────────────────────┴──────────────────────────┐
│ DroidExtend.Engine.exe (Engine process, inherits the UI token, one per user session, D2/D5)          │
│ dx-engine entry: load config + logs (process name/PID) → instance mutex → init services → IPC server  │
│   Application Services                                                                               │
│     DeviceService(dx-device + adb)      DisplayService(dx-display + VDD/PNP)                         │
│     ProjectionService(dx-session + dx-media + dx-input)                                              │
│     SettingsService(dx-core settings, sole settings.json writer)                                     │
│     UpdateService(dx-update + announcements)   EngineStatusService(modules/tasks/diagnostics/rev)    │
│   IPC handlers / bounded task table (cancel, timeout) / event publisher                              │
│   Engine-side CLI (device/proto/session/display/media/input/help/--help/--version/--fix-display…)     │
└───────┬──────────────────────────────────────────────────────────────────────────────────────────────┘
        │ child processes and system resources (owned by Engine only)
        ├─ DroidCapture.exe (tools/native, capture + encode) → stdout pipe ──┐
        ├─ FFmpeg (software encode/fallback, dx-media/src/ffmpeg.rs) → pipe ──┤→ adb reverse → phone (no IPC)
        ├─ adb (dx-device) → device/port forwarding/APK install, etc.
        ├─ VDD / PNP / PowerShell repair scripts (dx-display, dx-update, dx-device)
        ├─ Installer DroidExtend-Setup-*.exe (started detached by Engine during updates; both processes exit, D6)
        └─ Files: settings.json (single writer), announcement cache/state, Engine log, update downloads
```

## 3. Process responsibility table

| Area | UI process (DroidExtend.exe) | Engine process (DroidExtend.Engine.exe) | Basis |
| --- | --- | --- | --- |
| Window / WebView2 / frontend | Tao lifecycle, Wry, custom title bar, page routing, Bridge, shim.js | — | v2 §3 A/B |
| Tray, notifications | tray icon, balloons, Explorer-token helper, `notify` subcommand, announcement dialog/red dot/one-click read, update prompts | emits announcement/update/task events, keeps notification dedupe state | preserve 3.3.1/3.3.2 behavior |
| Single instance | `Local\DroidExtend.SingleInstance` (+`DX_INSTANCE_SUFFIX`), activate existing window | `Local\DroidExtend.Engine[.<suffix>]` mutex + pipe-name identity | D2/D5 |
| Privilege | one startup UAC self-elevation (`elevate_early`); starts Engine with the same token | never runs `runas` itself; pipe ACL current user + PID/SID verification | D2 option B |
| Autostart | manages the `DroidExtend.exe gui --minimized --stream` scheduled task (unchanged) | — | v2 §10, D2 |
| Device / ADB | displays device DTOs only | DeviceService: discovery, connections, APK install, USB driver, diagnostics, linkspeed | v2 §3 B |
| Virtual display | displays state and position/resolution options | DisplayService: attach/detach, VDD on/off, orphan cleanup, self-heal/repair, `--fix-display` | v2 §3 B |
| Capture/encode/transport/session | displays session state and metrics | ProjectionService: session, DroidCapture/FFmpeg children, adb reverse, input injection | audit §6 |
| Input control | displays toggles only | ProjectionService/dx-input: touch reverse control, mouse-drawing options | v2 §3 B |
| Settings | reads snapshots, collects user changes and submits them over IPC; keeps display-only pure types | SettingsService: sole reader/writer of `settings.json`, validation, migration, reset, change events | D4 |
| Updates/announcements | display + confirm overlays + check/install calls; local `testNotify`; announcement read/dialog UI | UpdateService: check, download, verify, install coordination (stop session → launch installer → exit); announcement fetch/cache/visibility/read state | D6 |
| Logs | its own log (`DroidExtend.log`) + reads Engine log/diagnostic DTOs; `saveLog` | its own log (`DroidExtend.Engine.log`, with PID/start time/version) + in-memory ring buffer | v2 §4/§7 |
| CLI | only `gui` (implicit/default) and `notify` run locally; every other argv is forwarded transparently to the Engine exe (see §5) | hosts the business CLI subcommands and `--help/--version/--fix-display` etc. | D3 refinement |
| Lifecycle | start/connect/reconnect/exit coordination; shows Engine state (Stopped/Starting/Connected/Disconnected/Restarting/Incompatible) | Ready/Shutdown state machine, task cancellation, grace period (D5), cleanup after crashes | v2 §9 |

## 4. Crate ownership and dependency direction

| Crate | Owner | Dependencies (target) | Notes |
| --- | --- | --- | --- |
| `dx-core` | Engine foundation (UI uses pure types only) | serde, serde_json | UI may use only `VERSION`/`STAGE`/`i18n`/`NotifyKind`/`clock`; `settings`/`log`/`paths` belong to Engine (confirm each reference in stage 5) |
| `dx-protocol` | Engine | dx-core | device wire protocol; untouched, no UI↔Engine messages added (D1) |
| `dx-device` `dx-display` `dx-media` `dx-input` `dx-session` `dx-update` | Engine | existing deps | stay modular; linked by Engine only |
| `dx-engine-protocol` (new) | shared protocol layer | serde, serde_json | envelope/requests/responses/events/errors/dto/version/capabilities; no business logic, no UI/window deps |
| `dx-ipc` (new) | shared transport layer | dx-engine-protocol, hand-written Win32 FFI (std) | Named Pipe client/server, framing, pending, events, limits; no business rules |
| `dx-engine` (new) | Engine | business crates, dx-engine-protocol, dx-ipc | service layer + IPC server + Engine CLI + daemon entry (bin target `dx-engine`, packaged as `DroidExtend.Engine.exe`, see §11) |
| `dx-shell` | UI | dx-core (pure types), dx-engine-protocol, dx-ipc client; tao, wry | drops dx-session, dx-update and dx-core's business parts |
| `dx-app` | UI | dx-shell, dx-core (pure types), dx-engine-protocol, dx-ipc client | after stage 5 it no longer depends on dx-session/dx-update/dx-device/dx-display/dx-media/dx-input/dx-protocol |
| `xtask` | build/release | dx-core (version) | adds UI/Engine/full builds and two-exe version literal verification |

```text
                 ┌────────────────────────────────────────────┐
                 │ dx-engine-protocol (serde + serde_json)    │
                 └──────────────┬─────────────────┬───────────┘
                                │                 │
                         ┌──────▼─────┐    ┌──────▼──────┐
        dx-ipc client ◄──┤   dx-ipc   ├───►│ dx-ipc srv  │
        (UI)             └──────▲─────┘    └──────▲──────┘
                               │                 │
   ┌───────────────────────────┴──┐   ┌──────────┴──────────────────────────────┐
   │ dx-app → dx-shell            │   │ dx-engine                               │
   │  (Tao/Wry/WebView2/tray/IPC) │   │  Services + IPC handlers + CLI          │
   └──────────────────────────────┘   └───┬────────┬────────┬────────┬──────────┘
                                          │        │        │        │
                              dx-device, dx-display, dx-media, dx-input,
                              dx-session, dx-update, dx-protocol → dx-core
```

Dependency rules (verified in stage 5/10 with `cargo tree` and an xtask check):

1. The normal dependency tree of `dx-app` and `dx-shell` must not contain `dx-session`, `dx-update`, `dx-device`, `dx-display`, `dx-media`, `dx-input`, `dx-protocol` or `dx-engine`.
2. The `dx-engine` tree must not contain `dx-shell`, `tao`, `wry` or `webview2`.
3. `dx-engine-protocol` depends on no business crate, window library or IPC implementation; `dx-ipc` depends on no business crate.
4. New dependencies are limited to std + the existing hand-written Win32 FFI; no tokio/async-std or the windows crate family without review.

## 5. CLI ownership: D3 refinement (frozen in stage 1)

Current state: `dx-app/src/cli.rs` runs not only `gui` and `notify` but also `device`, `proto`, `session`, `display`, `media`, `input`, `--fix-display` and the no-argument stage-1 startup (`--json`, …) in-process, linking dx-device/dx-display/dx-media/dx-input/dx-session/dx-update/dx-protocol directly. That conflicts with two v2 §3 requirements: (1) `dx-app` belongs to UI and may depend only on `dx-engine-protocol + dx-ipc client`; (2) D3 requires `DroidExtend.exe` to keep every CLI subcommand working.

Resolution (satisfies both):

- Move the business CLI modules (`device.rs`, `display.rs`, `input.rs`, `media.rs`, `proto.rs`, `session.rs`, plus the stage-1 startup/`--json`/`--fix-display` dispatch in `cli.rs`) from `dx-app` to `dx-engine` (Engine-side CLI); `DroidExtend.Engine.exe` runs those subcommands directly (Engine may link business crates).
- `DroidExtend.exe` keeps locally only: implicit GUI / `gui` subcommand and the hidden `notify` subcommand. For `--fix-display` it first applies the existing elevation decision at the UI entry (`--json`/`--no-box` still do not prompt) and then forwards.
- Every other argv (`device ...`, `proto ...`, `session ...`, `display ...`, `media ...`, `input ...`, `help ...`, `--help`, `--version`, `--json`, `--fix-display`, unknown subcommands, …) is transparently forwarded by the UI to the Engine executable in the same directory: same arguments, inherited stdio, wait for exit, propagate the exit code; stdout/stderr stay identical (the usage text keeps the `dx-app` wording for compatibility with existing tests and docs).
- Engine executable lookup: `DX_ENGINE_EXE` environment variable (tests/dev) → sibling `DroidExtend.Engine.exe` → sibling `dx-engine.exe` (dev build). If none is found, print a clear stderr error and return a non-zero exit code.
- Test migration: `stage3_cli.rs`, `stage4_cli.rs`, `stage5_gap03_cli.rs` move to `dx-engine/tests` (BIN becomes the Engine build artifact); the CLI parts of `stage7_cli.rs` likewise; `dx-app/tests` gains forwarding tests (argument classification, env override, exit code/output passthrough).
- Rollback: done in stage 4 as two commits (service extraction then CLI move); reverting the CLI-move commit restores the old in-process CLI (temporarily accepting dx-app linking business crates).

## 6. Key data and resource ownership

| Resource | Owner | Notes |
| --- | --- | --- |
| `%LOCALAPPDATA%\DroidExtend\settings.json` | Engine (SettingsService, sole writer) | UI fetches a snapshot at startup; `set`/`save_settings`/`resetSettings` go over IPC; Engine publishes a new snapshot/event after saving; UI never writes the file |
| Announcement cache and read state, auto-check timer | Engine (UpdateService) | fetch, visibility, read/dismiss, dedupe state; snapshot carries the `announcements` DTO; the frontend renders red dot/dialog/one-click read/Windows notification text from events and snapshots |
| Update check results, downloads, installer handshake | Engine | installer started detached by Engine; UI only shows progress/errors and confirms; `upd`/`ask` state comes from Engine snapshots, UI confirmations are sent back as requests |
| Logs | each process | UI: `DroidExtend.log`; Engine: `DroidExtend.Engine.log`; lines carry process name/PID; UI diagnostics may read the Engine log DTO |
| Child processes (DroidCapture/FFmpeg/adb/PowerShell/installer) | Engine | created and reaped by Engine only; UI holds no handles; cleanup by name happens inside Engine |
| VDD/PNP drivers, adb reverse ports, input injection | Engine | start/stop/cleanup handled by Engine services; UI only sends requests |
| Tray icon, notifications, window, WebView2 | UI | never enter the Engine dependency tree |
| Scheduled task | managed by UI | command stays `DroidExtend.exe gui --minimized --stream`; Engine never registers tasks |
| Single-instance objects and pipe name | UI: `Local\DroidExtend.SingleInstance`; Engine: `Local\DroidExtend.Engine` + `\\.\pipe\DroidExtend.Engine.<SID>` | `DX_INSTANCE_SUFFIX` applies to both objects and the pipe name (parallel previews/tests) |

## 7. Protocol boundary (input for stages 2/3)

- Envelope: `protocol_version` (1.0), `request_id` (unique per connection), `kind` (Request/Response/Event), `payload`; optional `task_id`, `seq`, `timestamp`.
- Request groups (by service): `engine.hello` (version + capability negotiation), `engine.status`, `engine.shutdown`, `settings.get/update/reset`, `device.list/refresh/diagnose/install_apk/usb_driver`, `display.attach/detach/vdd_on/vdd_off/install/uninstall/cleanup_orphans/fix`, `session.start/stop/state`, `update.check/install/announcements.check/read`, `diagnostic.linkspeed/cursor_check`, `logs.get`.
- Responses: `Ok` (with DTO) or `Err` (stable error code `InvalidArgument/NotFound/Busy/Permission/Resource/Ipc/Internal/VersionIncompatible/Cancelled/Timeout` + structured context, never leaking paths/credentials); long operations return `task_id` and progress/final state via events; writes carry an idempotency key or dedupe by `task_id`; cancel via an explicit `Cancel` request.
- Events (monotonic `seq` per connection): `engine.state`, `task.state/progress`, `device.changed`, `display.changed`, `session.state`, `metrics` (coalescable, latest value), `update.state`, `announcements.changed`, `log.appended` (bounded ring/coalesced), `ask.changed`. State changes and task terminal states must not be lost; after a disconnect the UI recovers with a `rev`-tagged snapshot; a `seq` gap or stale `rev` triggers a fresh snapshot.
- Ownership of the 30 Bridge acts (stage 5 mapping table; names and returns unchanged):

| Bridge act | Owner | Engine request / notes |
| --- | --- | --- |
| `set`, `save_settings`, `resetSettings` | Engine | `settings.update` / `settings.reset`; UI keeps validating field names against `SET_FIELD_NAMES` |
| `start`, `stop`, `autoStream` | Engine | `session.start` / `session.stop` / settings + auto-stream flow |
| `installDriver`, `uninstallDriver`, `vddOff`, `cleanupOrphans` | Engine | `display.*` |
| `installUsbDriver`, `installApk`, `diagnose`, `linkspeed` | Engine | `device.*` / `diagnostic.linkspeed` |
| `cursorCheck` | Engine | `diagnostic.cursor_check` (the `Ctx` logic in tools.rs moves into a service) |
| `checkUpdate`, `installUpdate` | Engine | `update.check` / `update.install` |
| `checkAnnouncements`, `readAnnouncement` | Engine | `update.announcements.check` / `read` |
| `privacy`, `acceptTerms` | Engine | `settings.update` (`privacy_accepted`) |
| `answer` | Engine (confirm in stage 4) | currently the GUI question queue; if a question originates from an Engine task (update/driver confirmation), it becomes a `task.answer` request; pure UI confirmations stay local |
| `log`, `saveLog` | UI (+Engine log DTO) | local log buffer; Engine log arrives via snapshot/events |
| `open_url`, `open_dir`, `openDir` | UI | local `shell_open`; `open_url` keeps the `URL_ALLOW_PREFIXES` check; directories owned by Engine are provided in the snapshot |
| `doc` | UI | local static text (about/manual/changelog, etc.) |
| `testNotify` | UI | local notification helper call (independent of Engine) |
| `quit` | UI | local close flow: ask Engine to stop safely (D5), wait for exit, then exit UI |

- The device protocol `dx-protocol` is unchanged; `dx-engine-protocol` only describes UI↔Engine.
- Stage 2 refined the dotted illustrative request/response/event names in §7 to flat `snake_case` (e.g. `settings_get`, `task_update`); the wire names, fields and error codes are frozen in [ENGINE_PROTOCOL.en.md](ENGINE_PROTOCOL.en.md).
- Stage 3 delivered the transport layer `rust/dx-ipc` (Named Pipes, framing, pending table, event queue, timeouts/cancellation, peer verification, reconnect); see [STAGE23_IPC.en.md](STAGE23_IPC.en.md) for details and the security boundary.

## 8. Data flow

```text
capture/encode (Engine child DroidCapture.exe or FFmpeg) --stdout pipe--> dx-session (Engine)
      --adb reverse TCP--> phone MediaCodec decode/display        (frames never cross IPC or the UI)
phone touch --> adb reverse --> dx-input (Engine) --> Windows input injection (SendInput etc.)
UI <== dx-ipc (requests/responses/events: state, metrics ~10 Hz, tasks, logs) ==> Engine
```

- Stage 6 default conclusion (D7): no shared memory, D3D sharing or preview channel; stage 6 only produces the evaluation report and IPC metric data.

## 9. Lifecycle overview (details and tests in stage 7)

```text
UI start → single-instance check/activation → elevation (one UAC in release) → discover/start Engine (same token)
   → Engine: load config/logs → Engine mutex → init services → IPC server Ready
   → UI connects (backoff retry) → hello (protocol version + capabilities) → snapshot(rev) → subscribe → UI ready
Engine crash: pipe disconnect + process exit detected by UI → reject new requests, show disconnected/restarting
   → auto restart (bounded backoff) → reconnect + snapshot
UI exit: no session → Engine stops safely immediately; session active → 30 s grace period (D5) waiting for reconnect,
   then safe stop (stop session → release virtual display → clean adb reverse → clear marker)
UI restart: find an existing Engine (mutex/pipe) → connect, take over, pull a snapshot
Logoff/shutdown: UI handles WM_QUERYENDSESSION/WM_ENDSESSION → asks Engine to stop within budget; Engine also watches
   pipe disconnect/session end
```

- No Job Object `KILL_ON_JOB_CLOSE`; the UI never force-terminates Engine.
- Engine rejects new tasks while shutting down; running tasks are cancelled, awaited or safely stopped; task tables and event queues are bounded.

## 10. Code layout preview (stages 2–5)

```text
rust/
  dx-engine-protocol/src/{lib.rs, envelope.rs, requests.rs, responses.rs, events.rs, errors.rs, dto.rs, version.rs, capabilities.rs}
  dx-ipc/src/{lib.rs, framing.rs, transport.rs, server.rs, client.rs, pending.rs, events.rs, connection.rs, limits.rs}
  dx-engine/src/{lib.rs, main.rs, services/{mod.rs, device.rs, display.rs, projection.rs, settings.rs, update.rs, status.rs}, ipc/{mod.rs, handlers.rs, tasks.rs}, cli/{mod.rs, device.rs, display.rs, input.rs, media.rs, proto.rs, session.rs, startup.rs, fix_display.rs}}
  dx-app/src/{lib.rs, main.rs, cli.rs (gui/notify/forwarding), cli/{gui.rs, notify.rs, tools.rs…}, win.rs}
  dx-shell/src/{… existing files, bridge.rs adapted to the IPC client …}
```

## 11. Risks and implementation conventions

1. **Extracting `gui.rs` is the largest effort**: move the §4 audit list (`apply_display`, `build_session`, `spawn_session_monitor`, `stop_blocking`, `task_*`, `shutdown`, announcement methods, …) into Services in batches; first make them in-process services (behavior unchanged, tests green, separate commit), then switch to IPC (D10).
2. **CLI move risk**: 6 CLI modules and 3 test files move to `dx-engine`; `stage7_cli.rs` mixes `BIN` and in-process calls, so it must be split. Forwarding logic and the move are separate commits and revertible.
3. **Engine executable name**: the Cargo target name (crate name) cannot contain dots, so the bin target is `dx-engine`; `xtask build engine` copies it to `dist/DroidExtend.Engine.exe`; the installer installs `DroidExtend.Engine.exe`; UI lookup order `DX_ENGINE_EXE` → sibling `DroidExtend.Engine.exe` → sibling `dx-engine.exe`.
4. **Update/install with two processes** (D6): `tools/installer/DroidExtend.iss` `CloseApplications`/`AppMutex` must cover both processes; before the installer runs, Engine stops the session and exits, the installer closes any remaining UI/Engine; on failure keep the old exes.
5. **e2e regression baseline**: no automated "163-item e2e suite" was found in the repository during the audit (`tests/` holds fixtures only; `docs/evidence/` is historical evidence). Regression is based on `cargo test --offline --workspace` (39 suites / 1508 passed), `cargo xtask check`, `tools/bench/bench.ps1`, the three manual scenarios and the manual checklist for announcements/updates/drivers; the stage 5 report records this fact honestly and never invents 163-item results.
6. **Privilege model (D2 option B) has limited security gain**: both processes are admin; pipe ACL current user + PID/SID verification must be implemented and tested; the pipe name carries the user SID against cross-user access.
7. **No async runtime**: `dx-ipc` uses std threads + channels/mutex/Condvar (reader thread, writer thread, event dispatch); no unbounded queues, no blocking waits on the UI thread.
8. **Instance/test isolation**: `DX_INSTANCE_SUFFIX` keeps serving parallel instances; the benchmark script's `--no-elevate` launch path still works after the split (Engine is started by the same UI and inherits the non-elevated token).

## 12. Phased migration plan (commit points and rollback)

| Stage | Deliverable | Commit point (expected message) | Rollback |
| --- | --- | --- | --- |
| 0 ✅ | Audit, ADR, benchmark script/data | `docs(stage20): …` (ddffe22) | docs/data are independent |
| 1 | This document (zh+en) | `docs(stage21): 目标架构与边界定义` | docs only |
| 2 | `rust/dx-engine-protocol` + tests | `feat(protocol): dx-engine-protocol` | delete the crate; nothing references it yet |
| 3 | `rust/dx-ipc` + real-pipe tests | `feat(ipc): dx-ipc 传输层` | delete the crate; nothing references it yet |
| 4 | (a) extract `gui.rs` orchestration into in-process Services (behavior unchanged, tests green) (b) new `dx-engine` (Services + IPC server + bin, CLI moved) (c) UI switches to the IPC client and drops direct business calls | three separate commits | (c) revert to (b), UI can still use in-process Services if needed; (b) revert to (a) |
| 5 | Bridge adaptation, event adaptation, connection-state UI, reconnect snapshot, regression | `feat(ui): Bridge 走 IPC` | revert the commit to return to in-process services |
| 6 | Video/high-frequency channel conclusion report (zh+en) + 10 Hz IPC metrics data | `docs(stage26): 视频与高频通道结论` | docs only |
| 7 | Lifecycle state machine, crash recovery, kill-UI/kill-Engine/two-UI/UI-restart tests | `feat(lifecycle): …` | per commit |
| 8 | xtask `build ui|engine|all`, two-exe version literals, `set-version`/`verify-version`, two-process installer, update/rollback flow | `feat(build): 双进程构建与发布` | per commit; installer can revert to the old UI-only close script |
| 9 | Re-measure with `tools/bench/bench.ps1` + comparison report (zh+en) | `docs(stage29): 资源与性能复测` | docs/data only |
| 10 | Final acceptance and delivery report (zh+en) | `docs(stage210): 最终验收与交付报告` | docs only |

Per-stage completion: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --offline --workspace`, `cargo xtask check` (plus `cargo tree` dependency-rule checks from stage 4), push `main` and `rust-rewrite`.
