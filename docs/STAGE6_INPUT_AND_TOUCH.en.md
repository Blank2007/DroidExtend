> **Date**: 2026-12-19
> **Baseline version and commit**: `v3.0.0-beta.6` (Stage 5 release); baseline HEAD `16943ff` (`16943ffea2a7da98182475d05e0c19c2ff7839c6`, branch `rust-rewrite`, Stage 6 changes uncommitted)
> **Prerelease**: `v3.0.0-beta.7` (**published** as a prerelease; API verification passed at 2026-12-19 03:50:46 +08:00; `dx-core` `STAGE=6`, `STAGE_NAME="input-touch"`; release commit `ed2ea3f`, tag `v3.0.0-beta.7`; release facts in §5.3)
> **Branch and implementation**: `rust-rewrite`; Stage 6 implementation = 10 modified files + 8 untracked items ([`gates/git_status_branch.txt`](evidence/stage6/gates/git_status_branch.txt), [`gates/git_diff_stat.txt`](evidence/stage6/gates/git_diff_stat.txt)), landed in release commit `ed2ea3f`; post-release wrap-up commit A `a45d1f1` (two test-only fixes + release-fact backfill; `Rust CI` run `50379988809` **success**) and commit B (successful CI archive, `release/post-release-verification.md`, `EVIDENCE-INDEX.md` and this final backfill) — see §5.3
> **Acceptance status**: **PASS (Stage 6 frozen boundary)** — independent verifier `stage6-verifier` (task-51) report [verifier-report.md](evidence/stage6/verifier-report.md) (62,641 B, SHA-256 `e1d92d40f764616589cb80406dc9932a9e0e970ab2fda7b57b81ff0610d45e5c`) returns PASS, no open BLOCKER/MAJOR; 2 MINOR + 8 OBS + 1 GAP + 5 UNVERIFIED (§4)
> **Chinese version**: [阶段6-输入与触摸.md](阶段6-输入与触摸.md) (backfilled repository copy: 50,278 B, SHA-256 `888e9ef1cd8a62ee433ca9e3a807266d75376f3cd033170e8544409bd166be88`; uploaded copy at release: 44,891 B, SHA-256 `8fadf439625c04f5217019f16d5eeb13a92bf6027ac0680a078cd7ed29a2aea8`; if the two differ, the Chinese version and repository evidence prevail)
> **Related documents**: [阶段5-采集与媒体编排.md](阶段5-采集与媒体编排.md) / [STAGE5_MEDIA_CAPTURE.en.md](STAGE5_MEDIA_CAPTURE.en.md), [Rust迁移深度审计报告.md](Rust迁移深度审计报告.md), [ADR.md](ADR.md) / [ADR.en.md](ADR.en.md), [功能兼容冻结矩阵.md](功能兼容冻结矩阵.md), [协议冻结清单.md](协议冻结清单.md), [stage6-contract.md](../tools/tmp/stage6-contract.md)
> **Evidence**: `docs/evidence/stage6/` (`verifier-report.md`, `audit/`, `e2e/`, `gates/`, `probes/`, `evidence-stats.json`, `EVIDENCE-INDEX.md`, and `release/` with release verification, CI and post-release independent verification); see §6.1

# DroidExtend Stage 6 Acceptance Report: Input and Touch Port

## 1. Verdict

### 1.1 Overall verdict

- **Verdict: PASS** (final candidate, frozen boundary §4). Debug `dx-app.exe` SHA-256 `D9875156FA8F3A642EA14B33D56E880BF4E82F8DF8B5822E7869E63D916C9FB3`, 5,221,888 B, mtime 2026-12-19 02:36:16; `--version` `DroidExtend 3.0.0-beta.6 (stage 6: input-touch)`, `--version --json` `ok=true, stage=6, stage_name=input-touch, version=3.0.0-beta.6`; hash unchanged at 02:43/02:44/02:52 ([`audit/final_checks.txt`](evidence/stage6/audit/final_checks.txt)).
- **Deliverables**: new `dx-input` crate (27184 listener, 9-byte `<BHHI>`, AUTH=7 compat auth + rate limit, Win32/Null/Record injection, gestures/double-click/wheel/watchdog, single active + takeover, H5 fixes, mapping/follow); `dx-session` integration (`set_touch`/`release_input`, toggle, logs/events/summary, stop-before-stats); `dx-app` `input` subcommands + `session run --touch*` (incl. `--touch-auth`/`--touch-secret`); tests/oracle/harness (§1.3).
- **Security/protocol (ADR-011, Stage 6)**: AUTH=7 challenge-response (HMAC-SHA256 truncated to 16 B, constant-time, pure Rust); `AuthMode::{Off,Compat,Strict}` default `Compat` — old 2.4.9 APKs pass, legacy log once; `Strict` rejects + rate-limits (5 failures/10 s → 10 s cooldown); 9-byte format and actions 1..6 unchanged (ADR-004 compatible extension).
- **Issue closure**: **no open BLOCKER/MAJOR**; historical BLOCKER **B-1** closed at 02:39:24 by changing only the test assertion to `6`/`input-touch` (exe not rebuilt; 02:43 rerun all green, §4.1). Remaining: 2 MINOR, 8 OBS, GAP-1, 5 UNVERIFIED (§4).
- **Gates/tests** (02:43:02–02:43:47, [`gates/summary.txt`](evidence/stage6/gates/summary.txt)): fmt 839 ms, clippy 314 ms, test 21,813 ms (36 sections, **1,174 passed / 0 failed / 0 ignored**), xtask 21,554 ms, all exit 0; `test_touch_stage6.py` **27 OK** (25.582 s); `old_reference.py` **45/45** (OBS-4); loopback **8/8**; probes `probe_input.py` **140/140**, `probe_session.py` **80/80** (§3.2–§3.4).
- **Real device** (harness on the same host; verifier reviewed files and recomputed, did not replay the phone — UNVERIFIED-1): `loopback_check` 8/8, `run1-record` 12/12, `run2-win32` 13/13, `run3-strict` 12/12, `run4-toggle` 15/15, `run5-disconnect` 14/14; every `report.json` has `dx_app_info.sha256` = `exec_sha256` = final candidate, `script_sha` = `5326758f…d66c` (§3.5).
- **Boundary/publication**: covers only dx-input, dx-session touch integration, dx-app input CLI and old-APK compat; host GUI/tray unchanged (Stage 7), Android Java unchanged (Stage 8), old `host/touch.py` not replaced. Verified object = frozen exe + source/script hashes; any rebuild/change needs re-verification (§4.5). `v3.0.0-beta.7` (prerelease, on Stage 5 `v3.0.0-beta.6`) was published as release commit `ed2ea3f` / tag `v3.0.0-beta.7` with 6 verified assets; CI failure on `ed2ea3f` and its test-only fix-forward are recorded in §5.3.

### 1.2 DoD comparison
| Audit / contract requirement | Delivery and status |
| --- | --- |
| Audit §9.1 Stage 6: TouchServer/injection/gestures/double-click/watchdog; single active; runtime switch, typed NOTICE, tray release; DPI/physical desktop/multi-monitor/clipping; keep 9B; hardening own ADR | Implemented (5 modules + `loopback.rs` + session/CLI integration, ADR-011 AUTH=7); tray release → Stage 7 (GAP-1); no separate security-review doc |
| Audit DoD: loopback unit tests + real-device manual tests; runtime switch/tray/disconnect release; coordinates match old version; security review | Met: 35 unit + 16 loopback tests, run1–5, probes 140/140 + 80/80, 600-point old oracle; exceptions: no real-device multi-touch (UNVERIFIED-3), tray = GAP-1, review not written |
| Contract §1: 127.0.0.1:27184, `<BHHI>`, actions 1..6 unchanged; AUTH=7 challenge/4 responses/HMAC/constant-time/rate limit/Compat legacy | Met (`auth.rs`/`server.rs`); vectors match independent Python HMAC; auth/rate-limit/legacy probes pass |
| Contract §2: public API + lifecycle (`new/start/port/set_rect/set_device/release/stop/stats/active_client`, `Send`) | Met item by item; `Send+Sync` assertions; `stop` idempotent, releases held press, immediate rebinding |
| Contract §3: 11 required tests (auth/Compat/Strict/rate limit/takeover/old EOF/multi-touch/double-click/long-press/scroll/watchdog/NOTICE/stop/release/chunking/mapping/record) | Met: 35 unit + 16 loopback + 27 Python + probes (ephemeral port/Record/Null/`desktop_override`) |
| Contract §5: CLI + lead additions `--touch-auth`/`--touch-secret`; output/exit codes | Met: `cli/input.rs` 1,008 lines, `cli/session.rs`, help/validation; two wording/key differences (OBS-3) |
| Contract §6: offline tests green; fmt/clippy `-D warnings`; unsafe only `win32.rs`; no new external crates; public items documented; exact log/wire bytes; tests touch no desktop/phone/VDD | Met: four gates green; 19 unsafe statements in `win32.rs`, 0 elsewhere; `dx-input/Cargo.toml` unchanged, `Cargo.lock` only +dx-app→dx-input; 25 log literals OK |
| Old 2.4.9 APK compat + rollback: GUI unchanged, old Python kept, Compat default, Strict rejects/rate-limits | Met: `host/` untouched; old APK via loopback/probes/run3; three `--auth` modes; rollback §5.1; UNVERIFIED-5 |

### 1.3 Deliverables

| Category | Deliverable | Notes |
| --- | --- | --- |
| New crate | `rust/dx-input/`: `lib.rs` 102 lines, `types.rs`, `auth.rs`, `server.rs` 1,108 lines, `injector.rs` 1,122 lines, `win32.rs` 441 lines, `tests/loopback.rs` 16 tests | Only `dx-protocol` + `dx-core`; no new external crate; `Cargo.toml` unchanged |
| Protocol reuse | `dx-protocol::touch`: `INPUT_PORT=27184`, `ScreenRect`, `screen_point`/`abs_coords`/`touch_to_abs`, `SCROLL_ACCUM_THRESHOLD=40`, `WHEEL_DELTA=120` | Stage 3 constants reused; wire format unchanged |
| Session/CLI | `session.rs` (~+278 lines); new `cli/input.rs` 1,008 lines; `cli/session.rs` +711; `cli.rs` 26 changed | Lifecycle, `set_touch`/`release_input`, 5 `input` subcommands, `session run --touch*` |
| Version/tests | `dx-core/src/lib.rs` (`STAGE=6`, `STAGE_NAME="input-touch"`, `STAGE_SUMMARY`); `stage1_contract.rs` fix (B-1); `dx-app/Cargo.toml`, `Cargo.lock` (+dx-input); `test_touch_stage6.py` 27 tests | dx-session behavior/contract tests +1 line each |
| Scaffolding | `stage6-contract.md` 162 lines; `old_reference.py` 30,068 B (45 checks); `e2e_touch.py` 74,670 B (`5326758f…d66c`) | Old oracle; real-device/loopback harness |
| Evidence/docs | `docs/evidence/stage6/` (§6.1); `docs/阶段6-输入与触摸.md`; `docs/STAGE6_INPUT_AND_TOUCH.en.md` (this) | No code/evidence/ADR/log changes; originals untouched |

### 1.4 Not included in this stage

- Stage 7 host GUI/tray/WebView2 integration: `host/webui/` and pywebview path unchanged; `release_input` has no GUI/tray caller (GAP-1).
- Stage 8 Android client handshake: no Java changed under `android/`; the `v3.0.0-beta.7` APK is still the old client, allowed as legacy under default `Compat`. Future handshake only in contract §1 (read 9 bytes ~300 ms; if `action==7 && x==0xA001` send the proof before touch, else proceed as old host).
- Stage 9 minimal elevated-helper evaluation: out of scope; 27184 is mitigated by auth + rate limit; bridge/CSP hardening is Stages 7/8 (ADR-011 L333).
- No replacement of old `host/touch.py`; real-device evidence not rerun/modified (MINOR-1 recorded only); the stage implementation/verification evidence itself contains no commit/push/tag/upload/CI; publication and wrap-up are handled by `tools/auto_release.py` and the fix-forward commits (§5.3).

## 2. Architecture and implementation

### 2.1 Module overview
| Module | File | Responsibility |
| --- | --- | --- |
| Entry / types | [`lib.rs`](../rust/dx-input/src/lib.rs), [`types.rs`](../rust/dx-input/src/types.rs) | re-exports, `CRATE_NAME`/`VERSION`/`version()`, 4 tests; `TouchConfig`, `AuthMode`, `InjectMode`, `NoticeKind`/`PhoneNotice`, `LogSink`/`NoticeHook`, `TouchServerStats` |
| Server / auth | [`server.rs`](../rust/dx-input/src/server.rs), [`auth.rs`](../rust/dx-input/src/auth.rs) | listener, threads, `touch-worker` owning `!Send` `TouchProcessor`, commands, auth/takeover/rate limit/stop/stats; SHA-256/HMAC, `proof`, codec, constant-time |
| Injector / Win32 | [`injector.rs`](../rust/dx-input/src/injector.rs), [`win32.rs`](../rust/dx-input/src/win32.rs) | `MouseInjector`, `CoreInjector`, Win32/Null/Record, mapping/follow, frozen detection; only `#![allow(unsafe_code)]` module (19 statements: DPI, rects, `SendInput`, `GetCursorPos`, `GetDoubleClickTime`, `BCryptGenRandom`) |
| Session / CLI | [`session.rs`](../rust/dx-session/src/session.rs), [`cli/input.rs`](../rust/dx-app/src/cli/input.rs), [`cli/session.rs`](../rust/dx-app/src/cli/session.rs), [`cli.rs`](../rust/dx-app/src/cli.rs) | config (`:102-145`), `set_touch`/`release_input` (`:568-598`), supervisor (`:869-886`), `start/stop_touch_server`, `touch_snapshot` (`:1535-1636`); `input serve/map/desktop/auth-vector/help`; `session run --touch*` |
| Tests | [`test_touch_stage6.py`](../tests/test_touch_stage6.py), [`loopback.rs`](../rust/dx-input/tests/loopback.rs), `stage6-touch/{old_reference.py,e2e_touch.py}` | 27 Python + 16 loopback tests, oracle, harness |

### 2.2 dx-input implementation

- **Public API (contract §2)**: exports `ScreenRect`, `INPUT_PORT`, modules `auth/types/server/injector/win32`, `AuthMode`, `AUTH_*` (`ACTION=7`, `CHALLENGE_X=0xA001`, `RESPONSE_X_BASE=0xA101`, `VERSION=1`), `NoticeKind/PhoneNotice/TouchConfig/InjectMode/LogSink/NoticeHook/TouchServerStats`, `TouchServer`, `MouseInjector/InjectRecord/recording_injector/null_injector`. `TouchConfig` defaults: `port=27184` (0 ephemeral), `rect/device=None`, `auth=Compat`, `auth_secret=None` (32 random bytes), `inject=Win32`, no-op `log/on_notice`, `double_click_ms=None` (system value clamped 100..=1000, default 500), `watchdog_interval=2 s`, `stuck_after=30 s`, `sync_ttl=1 s`, `desktop_override=None`, `auth_window/cooldown=10 s`, `auth_fail_threshold=5`. `TouchServerStats` keys: `events/clients/notices/received/merged/double_clicks/rejected_auth/legacy_clients/authenticated_clients/active_client/auth_mode`.
- **Threading model**: `TouchProcessor` is not `Send` (`NoticeHook` = `Box<dyn FnMut(u16,&str)>`); per `server.rs:1-24` one `touch-worker` owns processor, injector and all connection/auth state. Accept/reader/watchdog threads send `Command` over `mpsc`; queries use per-command `sync_channel` (`REPLY_TIMEOUT=2 s`). `start()` (`:894-970`) binds `127.0.0.1:port` non-blocking, takes the actual port, spawns `touch-worker`, `touch-accept` (5 ms poll), `touch-watchdog` (50 ms), then logs `触摸通道监听 127.0.0.1:{port}` (listening); failure reclaims threads.
- **Single active connection, takeover, H5 fixes**: `ActiveConn{id,addr,shutdown,auth,pending}` owned by the worker alone. Takeover: `release("新连接接管")` (takeover), reset old processor/press state (drop half-buffered record), `shutdown(Both)` old socket, log `触摸通道已断开` (disconnected), then `触摸通道已连接: {addr}` (connected). Ownership by `conn_id`: EOF/error on an old connection never releases the new active one (H5 bug); only active-connection disconnect runs `release("手机断开")` (phone disconnected). One reader thread per connection (1.0 s timeout, `RECV_SIZE=4096`) feeds its processor via `Chunk{conn_id,data}` (monotonic `now_ms`); `processor.logs()` → `config.log`, notices via `on_notice`. Watchdog: `held_for()>stuck_after` every `watchdog_interval` → `release("手机长时间没有动作")` (phone idle).
- **Stop** (`:1004-1039`): idempotent; sets stop, joins accept (≤2 s), sends `Stop` and stores the final snapshot in `last_stats`, joins readers/watchdog, `Exit`, joins worker; closes listener + connections, releases a held press (`触摸服务已停止` — touch service stopped); `Drop` calls `stop()`; closed/timed-out channel falls back to `last_stats`.
- **Authentication state machine**: `AuthPhase{NotRequired,Pending{expected,received,buffer},Authenticated,Legacy}`; `ConnAuth::new`: `Off→NotRequired`, `Some→Pending`, `None→Legacy`. With `auth!=Off`, accept sends a challenge immediately (9 B: `action=7,x=0xA001,y=1,z=nonce u32 LE`, random per connection). `handle_auth_record` (`:614-643`) parses `(index,_x,z)`; only `index==received` writes `buffer[index*4..+4]` and increments `received`. After 4 records `constant_time_eq` compares; in `Strict`, out-of-order, missing, malformed or pre-auth non-AUTH records fail: log `触摸认证失败: {addr}` (auth failed), `rejected_auth+=1`, close, no injection. Responses `action=7,x=0xA101+i,y=1,z=proof[i]`, `proof=HMAC-SHA256(secret, b"DroidExtend touch auth v1"||nonce_le)[0..16]`. `Compat` passes a pre-auth non-AUTH record as legacy: `legacy_clients+=1` + log `旧版手机客户端（未认证）已连接: {addr}（兼容模式放行）` (legacy client allowed) once; `Off` ignores AUTH. Rate limit: ≥5 failures in sliding 10 s → 10 s cooldown; new connections during cooldown close immediately (no challenge/log, still counted in `clients`/`rejected_auth`); entering cooldown logs `触摸认证失败次数过多，暂停接受连接 10 秒` (too many failures; pause 10 s) once.
- **Auth vector** (secret `00..1f`, nonce `0x11223344`): message `44726f6964457874656e6420746f756368206175746820763144332211`; HMAC `f1025801822045d2e282f36783648e02b996c33ae82e92ef8d58d3dacc8d234f`; proof `f1025801822045d2e282f36783648e02`; challenge `0701a0010044332211`; responses `0701a10100f1025801`, `0702a10100822045d2`, `0703a10100e282f367`, `0704a1010083648e02`. SHA-256 empty `e3b0c442…b855`, `abc` `ba7816bf…15ad`, RFC 4231 case 1 HMAC `b0344c61…cff7` cross-checked in unit tests and Python.
- **Injection and mapping**: `MouseInjector: Send` (`set_rect/set_device/down/move_to/up/right_click/scroll/release/held_for`); `null_injector`, `recording_injector -> (Box<dyn MouseInjector>, Arc<Mutex<Vec<InjectRecord>>>)`; `InjectRecord{flags,dx,dy,data}` (same JSON keys); Record mode truncates the file at creation, one flushed JSONL line per record. Mapping: `screen_x = rect.left + nx/65535*max(rect.width-1,1)` (same y, f64; `rect` = configured rect or virtual desktop); `tick = round((screen-desk.origin)*65535/max(desk.size-1,1))` clamped `0..=65535`; `desk` = physical desktop (fallback virtual desktop or `desktop_override`). `sync_if_due` refreshes rects under `sync_ttl`; on change logs `触摸坐标已跟随显示器移动到 {left},{top} {width}x{height}` (followed display). `set_rect` sets `last_checked=now`; `set_device` clears it to force refresh.
- **Gestures and events**: `down` = move_to + `held=true` + `down_at=now` + `LEFTDOWN(0x0002)`; `move_to` refreshes `down_at` while held, sends `MOVE(0xC001)` + absolute tick; Win32: `SendInput` 0 → `rejected+=1`, first time logs `系统拒绝了触摸注入（SendInput 返回 0）：…` (rejected), reset on success; `GetCursorPos`: deviation >2 px → `frozen+=1`, 8 consecutive → reset and, while held, log `触摸被系统吞掉了（SendInput 说成功，光标不动）：…` (swallowed (success, cursor frozen)) + `release("输入被系统吞掉，可能卡在拖动状态")` (input swallowed, stuck drag). Record/Null skip both checks. `up` = move_to + clear accumulators + `LEFTUP(0x0004)`; `right_click` = move_to + `RIGHTDOWN(0x0008)` + 20 ms + `RIGHTUP(0x0010)`; `scroll(dx,dy)` ignored while held and `held<stuck_after`, while `held>=stuck_after` runs `release("按住超过 {:.0} 秒没有动作")` (held >{:.0} s idle); `wheel_acc+=dy, hwheel_acc+=dx`; `|wheel_acc|>=40` sends `WHEEL(0x0800, data=120*sign)` keeping remainder, then `HWHEEL(0x1000)` (vertical first); `release(why)` clears accumulators, false if not held, else clears + `LEFTUP` + `触摸手势已被重置（{why}）` (gesture reset; empty = `连接结束`) and returns true.
- **Win32 backend**: only `unsafe` module (19 statements; 0 elsewhere); `SetProcessDpiAwarenessContext(-4)` once (fallback `SetProcessDPIAware`); `physical_desktop` = union of `EnumDisplayMonitors` `rcMonitor`; `device_rect` via `EnumDisplaySettingsW(ENUM_CURRENT_SETTINGS)`; `INPUT` 40 B x64 / 28 B x86, `MOUSEINPUT` 32/24 B, compile-time asserted; `random_bytes` via `BCryptGenRandom` (fallback time/pid).
- **Log literals** (each once, no dx-input prefix; 25 contract literals scanned OK): `触摸通道监听 127.0.0.1:{port}` (listening), `触摸通道已连接: {addr}` (connected), `触摸通道已断开` (disconnected), `触摸认证失败: {addr}` (auth failed), `触摸认证失败次数过多，暂停接受连接 10 秒` (too many failures; pause 10 s), `旧版手机客户端（未认证）已连接: {addr}（兼容模式放行）` (legacy client allowed), `触摸手势已被重置（{why}）` (gesture reset), `系统拒绝了触摸注入（SendInput 返回 0）：…` (rejected), `触摸被系统吞掉了（SendInput 说成功，光标不动）：…` (swallowed), `触摸坐标已跟随显示器移动到 {left},{top} {width}x{height}` (followed display). Session: `触摸控制已开启（点按/拖动/双指滚动/双指轻点=右键）` (touch control on: tap/drag/two-finger scroll/two-finger tap=right click), `触摸控制已关闭（画面照旧，手机上的触摸不再控制电脑）` (off: picture stays, phone touches no longer control the PC), `触摸通道已停止` (stopped), `触摸通道启动失败: {err}` (start failed). `{why}`: `新连接接管`, `手机长时间没有动作`, `触摸服务已停止`, `手机断开`, `控制窗口已关闭`, `输入被系统吞掉，可能卡在拖动状态`, `按住超过 30 秒没有动作`, `连接结束` (takeover / phone idle / service stopped / phone disconnected / control window closed / input swallowed, stuck drag / held >30 s idle / connection ended).

### 2.3 dx-session touch integration

- **Config**: `SessionConfig` adds `touch: bool` (default false), `touch_port` (27184), `touch_rect`, `touch_device`, `touch_auth` (default `Compat`), `touch_secret: Option<Vec<u8>>`, `touch_inject` (default `Win32`); `touch_config()` (`:1535-1551`) builds `TouchConfig`, `on_notice` sends `Command::PhoneNotice` via `command_sender`.
- **Handle/supervisor**: `SessionHandle::set_touch(&self, enabled) -> Result<bool>` (`:568-581`), `release_input(&self) -> Result<bool>` (`:585-598`, `Command::ReleaseInput`); supervisor (`:869-878`): `SetTouch→set_touch_enabled`, `ReleaseInput→release_touch("控制窗口已关闭")` (control window closed), `PhoneNotice→push_event(SessionEventKind::PhoneNotice{code,kind,message})`. State: `touch: Option<TouchServer>`, `touch_running`, `touch_ever_enabled` (ever enabled; kept across stop for the final snapshot), `touch_port`, `last_touch_stats`; reset on start (`:940-946`).
- **Start/stop**: `start_session` (`:1039-1043`) calls `start_touch_server()` (`:1553-1566`) when `config.touch`: success writes back actual port, sets `touch_running=true`, `touch_ever_enabled=true`, `last_touch_stats=default`, `touch=Some(server)`, logs `触摸控制已开启（…）`; **failure only logs `触摸通道启动失败: {err}`, session not failed** (`s6`: `ok=true` rc 0, `touch.enabled=false, port=0`, no `touch_changed`/record). Run loop `:1176-1179` syncs `set_rect`/`set_device`. `stop_touch_server(log_disabled)` (`:1568-1581`): `server.stop()`, `touch_running=false`, log `触摸通道已停止`, then `last_touch_stats=server.stats()` (**stop before stats** → `active_client=null`); `log_disabled` logs `触摸控制已关闭（…）`. `stop_session` (`:1067-1087`) calls `stop_touch_server(false)` after `Stopping`, then stops capture.
- **Toggle/snapshot**: `set_touch_enabled` (`:1583-1606`): enabling while running returns true; success emits `TouchChanged{enabled:true}` and returns true, failure logs and returns false; disabling while not running returns false, else `stop_touch_server(true)` + `TouchChanged{enabled:false}` returns false. `release_touch(why)` (`:1608-1613`) calls `server.release(why)` only while running. `touch_snapshot()` (`:1615-1636`): `enabled=touch_ever_enabled`, `active=touch_running`, rest from live stats or `last_touch_stats`.

### 2.4 dx-app CLI

- **`input` subcommands** (`cli/input.rs`): `serve` (`--port` 27184/0 ephemeral, `--rect`, `--desktop`, `--device`, `--auth off|compat|strict`, `--secret` 32 B = 64 hex, `--inject win32|null|record`, `--record` required iff record, `--double-click-ms`, `--watchdog-ms` 2000, `--stuck-after` 30, `--sync-ttl-ms` 1000, `--auth-window-ms`/`--auth-cooldown-ms` 10000, `--auth-fail-threshold` 5, `--json`, `--help`); `map` (`--nx --ny` required, `--rect/--desktop/--device`); `desktop`; `auth-vector` (default secret `00..1f`, nonce `0x11223344`, any non-empty hex); `help`.
- **Output/exit codes**: logs and listening line go line by line to stderr, flushed; `--json` stdout = final summary only: `serve` `ok,command,port,duration_ms,auth,inject,rect,desktop,stats,notices` (stats after `stop()`); `map` `ok,command,map,nx,ny,x,y,screen_x,screen_y,dx,dy,desktop,rect`; `desktop` `ok,command,physical,virtual`; `auth-vector` `ok,command,secret_hex,nonce,nonce_hex,message_hex,hmac_hex,proof_hex,challenge_hex,response_hex`. Exit codes: 0 ok / 1 runtime error (bind, record file, JSON `ok:false`) / 2 usage error (Chinese `error`/`user_message`; `--json` error `{ok:false,error,user_message}`, OBS-3).
- **`session run --touch*`** (`cli/session.rs`): `--touch on|off` (default off), `--touch-port` (27184/0), `--touch-rect`, `--touch-device`, `--touch-auth off|compat|strict` (default compat), `--touch-secret HEX` (32 B), `--touch-toggle-at SEC` (one `set_touch`, logs `touch toggle at {:.3}s: touch {on|off}` / `… failed: {err}`), `--touch-inject win32|null|record` (default win32), `--touch-record FILE` (record iff file). Summary `touch` keys: `enabled` (ever), `active`, `port`, `auth`, `active_client`, `events`, `clients`, `notices`, `received`, `merged`, `double_clicks`, `rejected_auth`, `legacy_clients`, `authenticated_clients`; human summary adds `touch: …` when enabled; toggle emits `touch_changed` (`detail="enabled={enabled}"`).
- **Compat/rollback**: 9-byte format and actions 1..6 unchanged; default `Compat` passes old APKs, legacy log once; `Strict` opt-in; `Off` = old behaviour; old `host/touch.py`, `host/session.py`, `host/webui/*` unchanged. Stage 7 integration points: `set_touch`, `release_input`, `touch_snapshot`, `PhoneNotice` event.

## 3. Verification results

### 3.1 Final candidate

| Item | Value |
| --- | --- |
| debug `dx-app.exe` SHA-256 | `D9875156FA8F3A642EA14B33D56E880BF4E82F8DF8B5822E7869E63D916C9FB3` (lowercase `d9875156…c9fb3`); identical at the 02:43/02:44/02:52 re-checks |
| Size / mtime | 5,221,888 B / 2026-12-19 02:36:16 ([`gates/exe.txt`](evidence/stage6/gates/exe.txt)) |
| Version output | `DroidExtend 3.0.0-beta.6 (stage 6: input-touch)`; `--version --json`: `ok=true, stage=6, stage_name=input-touch, version=3.0.0-beta.6` |
| Source HEAD / status | `16943ffea2a7da98182475d05e0c19c2ff7839c6` (`rust-rewrite`); 10 modified + 8 untracked; `dx-input/Cargo.toml` unchanged, `Cargo.lock` only +dx-app→dx-input |
| Real-device script | `e2e_touch.py` SHA-256 `5326758f776b63da347a92b384189d6df9b9b9fc3b0fa14310ae83105e25d66c` (74,670 B, 02:29:59), matching `script_sha` in every report |

Candidate evolution (verifier §2.1): `8E2BDA92…` (5,213,696 B, 01:24:40) → `7AE2F941…` (01:43:51, 5,221,376 B) → `EB5350A4…` (02:24:53) → **`D9875156…` (02:36:16, final frozen candidate)**; `win32.rs` once carried a temporary `DX_INPUT_DEBUG` probe, fully restored at 02:03 with no residue.

### 3.2 Gates and Rust tests

| Gate (02:43:02–02:43:47) | Exit code | Duration | Result |
| --- | --- | --- | --- |
| `cargo fmt --all --check` | 0 | 839 ms | no diff |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | 0 | 314 ms | no warnings |
| `cargo test --workspace --offline` | 0 | 21,813 ms | 36 `test result` sections: **1,174 passed / 0 failed / 0 ignored** |
| `cargo xtask check` | 0 | 21,554 ms | passed |

Per-crate test counts (`gates/test_summary_lines.txt`, `test.log`): dx-app lib 107 / main 0 / stage3_cli 9 / stage4_cli 10 / stage5_gap03_cli 15 (141); dx-core lib 132 / stage1_contract 48 (180); dx-device lib 252 / stage2_contract 74 (326); dx-display lib 66; **dx-input lib 35 / loopback 16 (51)**; dx-media lib 115; dx-protocol lib 3 / stage3_contract 53 / vectors_clock 18 / vectors_touch 20 / vectors_uplink 8 / vectors_video 9 (111); dx-session lib 80 / server_loopback 17 / session_behavior 6 / stage3_contract 59 (162); dx-shell lib 3; dx-update lib 3; xtask main 16; doctests 0 in all 10 crates. Total 1,174 passed, 0 failed, 0 ignored.

### 3.3 Independent probes (verifier-written, independent of repository tests)

- **`probe_input.py` 140/140 (20 scenarios)**: CLI/static (`static_cli`, `map_and_desktop`, `auth_vector_cli`, `source_literals`), record/null injection (`s1*`), NOTICE 1/2/3/99 → `screen_off/screen_on/app_gone/other`, not in record (`s2`), double-click snapping (`s3`), Strict handshake/wrong proof/old client/out-of-order (`s4–s6`), rate limit + recovery (`s7–s8`), Compat legacy log once (`s9`), takeover/old EOF (`s10`), watchdog once (`s11`), `stop()` (`s12`), scroll `WHEEL(0x0800)`/`HWHEEL(0x1000)` ±120, right click 20 ms (`s13`), bind failure/runtime errors exit 1/`ok:false` (`s14`), `--secret` rejects 1 B/63/66 hex, accepts 64 hex (`s15`). Independent Python HMAC matches vector; nonce varies; `authenticated_clients` +1 after 4×9 B; failure increments `rejected_auth`, logs `触摸认证失败: 127.0.0.1:<port>`, closes, injects nothing; 6th connect in cooldown closes immediately (`rejected_auth=6, clients=6`); reset < disconnected < connected; A EOF leaves B intact; exit codes 0/2; 25 log literals OK.
- **`probe_session.py` 80/80 (8 scenarios)**: default off (`s1`): `enabled=false, active=false, port=0, auth=compat`, counts 0, `active_client=null`, no touch log/event; on+record+port 0 (`s2`): listen → `触摸控制已开启（…）` → connected → disconnected → `触摸通道已停止`, record `[MOVE, LEFTDOWN, MOVE, LEFTUP]`, port refuses after exit; toggle 0.9 s off (`s3`): `touch toggle at 0.900s: touch off`, `触摸控制已关闭（…）`, LEFTUP + `触摸手势已被重置（触摸服务已停止）`, `TouchChanged{enabled:false}`, snapshot `enabled=true` `active=false`; toggle 0.8 s on (`s4`): `touch toggle at 0.800s: touch on`, `TouchChanged{enabled:true}`; strict (`s5`): old client rejected, `rejected_auth>0`, `legacy=0`, authenticated client injects; bind failure (`s6`) as §2.3; 9 usage-error classes rc=2 (`s7`); `logs` = stderr; events `state_changed/capture_started/stopping/stopped/touch_changed` (`s8`).
- **Mapping/vectors**: 5 rect/desktop combos (incl. negative `[-1920,0,1920,1080]`, `[-2560,-180,2560,1440]`) + 60-point CLI sweep agree; 600 points banker rounding vs `old_reference.map_point` no deviation (≤1 tick); `input desktop` physical/virtual both 2560x1600; `map --device DISPLAY1` ok, unknown device falls back to virtual desktop.

### 3.4 Repository Python tests

| Suite | Command | Result |
| --- | --- | --- |
| Stage 6 tests | `DX_APP_EXE=… python -B -m unittest tests.test_touch_stage6` | **27 tests OK** (25.582 s; one non-failing `ResourceWarning`, OBS-7) |
| Old oracle baseline | `python -B tools/tmp/stage6-touch/old_reference.py` | **45 passed / 0 failed** (OBS-4: the brief had 40/40, an older count) |
| Loopback E2E | `python -B tools/tmp/stage6-touch/e2e_touch.py --loopback-only --dx-app …` | 8/8 checks, `ok=true`, `record_count=12, oracle_count=12` |

### 3.5 Real-device evidence, run by run

Environment: Windows; physical/virtual desktops both 2560x1600 at (0,0), single monitor; phone = old client (v2.4.9 APK reference). Every run `report.json` `ok=true`, checks ok; `dx_app_info.sha256 == exec_sha256 == d9875156…`, `script_sha == 5326758f…`. Verifier review: line counts, recomputed `expected_screen/tick`, `session_summary.json.logs` = `session_stdout.txt` (41/37/54/57/42 lines).

| run | Mode / content | checks | Key facts (`report.json`, `record.jsonl`, `events.jsonl`, `session_summary.json`) |
| --- | --- | --- | --- |
| `loopback_check` | no phone: Rust `--inject record` against old oracle loopback | 8/8 | `record_count=12, oracle_count=12`; no injection, no phone (`loopback_report.json`) |
| `run1-record` | `record`; real-phone adb gestures, no Win32 injection | 12/12 | record 61 lines (MOVE 49, LEFTDOWN 5, LEFTUP 5, RIGHTDOWN 1, RIGHTUP 1); events=0; 4 sequences match; snapshot `clients=2, events=49, received=49, legacy=1, double_clicks=1, active=false`; legacy log once + listen/enable/connect/disconnect/stop; rc=0; elapsed 16,036 ms, frames 1,672 |
| `run2-win32` | `win32`; real-phone gestures into tkinter window; byte-identical copy at `%LOCALAPPDATA%\Temp\stage6-touch\dx-app.exe` (`temp_copy=true`; workspace exe blocked) | 13/13 | tkinter press=6, release=6, motion=42 (+1 enter, 55); tap 749,449; double 623,399 (release gap 102.3 ms); drag 539,349→960,549 (41 motions); long-press left 876,499 then right click (~20.5 ms); `cursor_moved_by_injection` (2557,1303)→(876,499), within 3 px of (875.75,499.49); snapshot as run1; legacy once; rc=0 |
| `run3-strict` | `strict`; old client rapid taps, `record` | 12/12 | record=0, events=0; `auth=strict, clients=7, rejected_auth=6, authenticated=0, legacy=0`; logs exactly 5 × `触摸认证失败: …` + 1 × `触摸认证失败次数过多，暂停接受连接 10 秒`; 7th connection in cooldown gets no challenge/log; rapid taps=22; rc=0 |
| `run4-toggle` | `record`; `--touch-toggle-at 12.0` on→off | 15/15 | pre-toggle tap → `[MOVE(0xC001), LEFTDOWN(2), MOVE(0xC001), LEFTUP(4)]`; after toggle no records; events=0; logs `touch toggle at 12.000s: touch off`, disconnected, stopped, `触摸控制已关闭（画面照旧，手机上的触摸不再控制电脑）`; `touch_changed` `at_ms=12056, enabled=false, seq=8`; snapshot `clients=2, events=2, received=2, legacy=1, active=false`; rc=0 |
| `run5-disconnect` | `record`; motionevent DOWN then force-stop (host EOF release) | 14/14 | record 64 lines: first 61 (4 gestures) + `#61 MOVE(19195,18423)`, `#62 LEFTDOWN`, `#63 LEFTUP` (no device UP before final LEFTUP); log `触摸手势已被重置（手机断开）` once, `触摸通道已断开`; force-stop delay 154.5 ms; touch events=50, `active_client=null`; rc=0 |

Re-check: run1/run2 each have one unauthenticated probe connection (`clients=2`, no failure log) and one legacy log; run5 drag `#51` MOVE `(24593,22519)` exceeds the 4-tick endpoint box by 10 ticks (~0.39 px, adb jitter), `#52` returns to `(24583,22511)` before LEFTUP → full-sequence match fails; run5 report checks only hold release (MINOR-1); run2 cursor check verifies only reaching the last gesture point ±3 px (OBS-5). `failed_attempts/run2-win32-0231/` archives a run2 failure on superseded `EB5350A4…` caused by concurrent physical mouse movement (not formal evidence); with the cursor idle the final candidate passed run2 13/13.

### 3.6 Environment limitations and handling

- An exe inside the workspace is silently blocked by the system from Win32 injection and from writing `%LOCALAPPDATA%\Temp` (sandbox fact, not a defect): run2 used a byte-identical Temp copy (`temp_copy=true`, SHA `d9875156…`); cargo gates/Python tests set `TEMP`/`TMP` to `rust\target\tmp` (verifier: `rust\target\tmp\verify`) and use `--offline`. Toolchain rustc/cargo 1.100.1, Python 3.14.7; git at `D:\dsh projects\.tools\git\cmd\git.exe` (verifier notes `D:\probe_test\git\cmd\git.exe`).
- The verifier was read-only: record/null/loopback/CLI queries only, no real injection, no display/VDD/phone changes, no commit/push.

## 4. Deviations, observations and unverified items

### 4.1 Historical BLOCKER and MAJOR

- **B-1 (historical BLOCKER, closed)**: after the final candidate was built (02:36:16), `dx-core/tests/stage1_contract.rs:200-205` still asserted `dx_core::STAGE == 5`, so the 02:38 rerun failed `cargo test`/`xtask` (`47 passed, 1 failed`, `left: 6, right: 5`). At 02:39:24 the lead changed only the assertion to `6`/`input-touch`; **exe not rebuilt**; 02:43 all gates green, 02:39 probes passed. Test file now SHA-256 `46e44ddc…cb66`.
- **Open BLOCKER: 0; open MAJOR: 0** (verifier §1, §7).

### 4.2 MINOR

| ID | Content and impact | Handling |
| --- | --- | --- |
| MINOR-1 | 4-tick box tolerance on run5 first 61 lines: drag `#51` (adb jitter) exceeds endpoint box by 10 ticks (~0.39 px); `#52` returns to exact endpoint before LEFTUP; run5 report checks only hold release, no full-sequence match | Does not affect the conclusion; **no rerun, no evidence edits**; future tolerance ≥12 ticks or endpoint exception |
| MINOR-2 | `input serve --double-click-ms` override not clamped as help says: `cli/input.rs:423-429` accepts `1..=u32::MAX`, `server.rs:843-845` clamps 100..=1000 only on the system-default branch; `--double-click-ms 1` gives exit 0 `ok=true` | Low risk; optionally `clamp(100,1000)` or reword help before release; source change needs re-verification |

### 4.3 Observations (OBS)

| ID | Observation |
| --- | --- |
| OBS-1 | `touch.enabled` = "ever enabled": after toggle off `enabled=true, active=false` (`session.rs:1615-1625`); explain in Stage 7/user docs |
| OBS-2 | Startup logs `触摸通道监听 …` before `触摸控制已开启…`; start emits no `TouchChanged` |
| OBS-3 | Usage-error `--json` = `{ok:false,error,user_message}` (no `command`); `input --help` omits hidden compat options; `auth-vector` accepts any non-empty hex, `serve`/`session --secret` enforce 32 B |
| OBS-4 | `old_reference.py` reports 45 passed (brief said 40/40, an older count) |
| OBS-5 | run2 cursor check only verifies injection moves the cursor to the last gesture point ±3 px (2557,1303 → 876,499), not restoration; wording "injection moves the cursor" |
| OBS-6 | `report.json` `logs` is always an empty dict; real logs in `session_summary.json.logs` and `session_stdout.txt`; `events.jsonl` coords are screen coords |
| OBS-7 | `test_touch_stage6.py` logs one non-failing `ResourceWarning`; 27 tests pass |
| OBS-8 | `e2e/extra-loopback-024452/` = extra loopback rerun (8/8); `failed_attempts/run2-win32-0231/` = failed rerun on old candidate, not formal evidence |

### 4.4 GAP and UNVERIFIED

| ID | Content | Plan |
| --- | --- | --- |
| GAP-1 | `release_input` exists (`session.rs:585-598, 874-877`, `server.release("控制窗口已关闭")`) but no Rust GUI/tray caller or CLI e2e trigger; old `host/app.py` uses old impl | Wire in Stage 7; add e2e/integration test |
| UNVERIFIED-1 | run1–run5 executed by harness on the same host; verifier did not replay (did loopback 8/8, gates, repo tests, probes, file review) | Evidence chain = frozen hashes + review |
| UNVERIFIED-2 | Win32 error branches not triggered for real (`SendInput` returns 0; success but cursor frozen 8×); source review only (`injector.rs:31-36, 256, 271-272`) + literal checks | Real test with elevated window or stuck drag |
| UNVERIFIED-3 | Multi-touch covered by loopback/unit tests only (`adb shell input` has no multi-touch; run1–5 none) | Real-device manual tests in Stage 7/8 |
| UNVERIFIED-4 | Display-move/hot-plug follow log not triggered at runtime (`injector.rs` fake-device unit tests; host is single 2560x1600) | Multi-monitor/DPI real-device tests |
| UNVERIFIED-5 | Old 2.4.9 APK compat rests on loopback/probe simulating an old client (sends DOWN directly) and run3 logs; no independent APK version check or new-client install | Compat-matrix evidence; Stage 8 new client |

### 4.5 Verification boundary

This acceptance covers only the Stage 6 frozen boundary and frozen objects (exe `d9875156…`; source/script hashes re-checked 02:52 in `audit/final_checks.txt`). **Rebuilding the exe or changing any Stage 6 source/script requires rerunning gates, tests and independent probes; this verdict does not carry over.** Docs/release-metadata-only changes do not affect the code verdict.

## 5. Rollback and next steps

### 5.1 Rollback

- **Functional**: `--auth off` disables authentication back to the old behaviour; `session run` defaults to `--touch off`, so not enabling it behaves exactly like Stage 5; `--auth compat` keeps old APK compatibility.
- **Path**: old Python `host/touch.py`, `host/session.py`, `host/webui/*` and `host/app.py` are unchanged, so switching back is complete; `dx-input` is a new directory, so reverting means deleting it and reverting the 10 modified places in dx-session/dx-app/dx-core (all uncommitted), returning the repository to `16943ff`.
- **Release**: `v3.0.0-beta.7` is a prerelease that does not replace `latest` (still old 2.4.9); users are unaffected.

### 5.2 Next steps

- **Stage 7**: dx-shell GUI/WebView2 + tray integration consuming `set_touch`, `release_input`, `touch_snapshot` and `PhoneNotice`, closing GAP-1 (ADR-002/007/010); optionally fix MINOR-2; MINOR-1 needs no evidence change.
- **Stage 8**: Android client minimal auth handshake (after connecting, read 9 bytes within ~300 ms; if `action==7 && x==0xA001`, send 4 proof records before touch, otherwise proceed as an old client against an old host), shipped with a new APK.
- **`v3.0.0-beta.7` release**: the release body must start with three lines `⚠️极度不建议更新该beta版` ("updating to this beta is strongly discouraged"; enforced by `release.py --prerelease`), previewing touch authentication/rate limiting/runtime switching and old APK compatibility.

### 5.3 Release facts and version mechanism

Target version `3.0.0-beta.7` (prerelease), based on Stage 5 `v3.0.0-beta.6`; `dx-core` `STAGE=6`, `STAGE_NAME="input-touch"`; old `2.4.9` stays `latest`, old Python path not replaced. `tools/auto_release.py`: `release.set_version` updates `host/version.py`, `tools/installer/DroidExtend.iss`, `android/AndroidManifest.xml` (versionCode 72 / versionName 3.0.0-beta.7), `rust/Cargo.toml` + `Cargo.lock`, `dx-core` version and `STAGE`, and syncs version-pinning tests (`dx-core/tests/stage1_contract.rs`, `dx-device/tests/stage2_contract.rs`, `dx-device/src/apk/tests.rs`, `tests/test_rust_settings_interop.py`, `tests/test_rust_device_interop.py`); then gates, release `dx-app`, three product builds, Python suite; then `tools/release.py --prerelease` alone commits/pushes/tags/GitHub-releases/uploads assets; a final API check verifies prerelease flag, three warning lines, asset sizes/SHA-256 and `latest != tag`.

**Release facts (API verification passed at 2026-12-19 03:50:46 +08:00):**

- Release commit `ed2ea3f314dbbb98aafdecfbf13263257826ce6e` (branch `rust-rewrite`, parent `16943ff`); annotated tag `v3.0.0-beta.7` -> `ed2ea3f`; release URL [v3.0.0-beta.7](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.7); `prerelease=true`, body starts with the three `⚠️极度不建议更新该beta版` lines, `latest` stays [v2.4.9](https://github.com/Blank2007/DroidExtend/releases/tag/v2.4.9); verification summary `docs/evidence/stage6/release/auto-release-3.0.0-beta.7.json` (1,315 B).
- Publication-run gates and builds: `fmt --check`, `clippy -D warnings`, `cargo test --workspace --all-targets` (36 groups, 1,174 passed), `xtask check`, release `dx-app` build and the APK / Setup / exe product builds all passed; full Python suite **345 tests OK** (110.174 s).
- Assets (API size and SHA-256 verified; independent audit in `release/post-release-verification.md`):

| Asset | Size (B) | SHA-256 |
| --- | --- | --- |
| `DroidExtend-Setup-3.0.0-beta.7.exe` | 41,529,373 | `fb501d9508a47559061c97a7c35f72fc907b3b018671fc62ecd1b704cb27a80d` |
| `DroidExtend.apk` (versionCode 72) | 153,891 | `7152853c80d400d5c81c8014cec7d14222cf449682cf36efe8ee935f5c823074` |
| `dx-app-3.0.0-beta.7.exe` | 3,251,712 | `e2ad969f2467649c3f11e8df44a94f4cd102b2b81eb69f42263404cd3097d6e3` |
| `Stage6-AcceptanceReport-zh.md` (uploaded) | 44,891 | `8fadf439625c04f5217019f16d5eeb13a92bf6027ac0680a078cd7ed29a2aea8` |
| `Stage6-AcceptanceReport-en.md` (uploaded) | 47,543 | `30dce366b0a6f51c55b5af18645299838bb61c572223ba24de2995fa1d72efed` |
| `Stage6-Evidence-and-Rust-Input.zip` | 3,691,230 | `548ab83822bfba7bfdcf95597bb589fc6b2fb7e1eb4f340247ad6811027f8fed` |

- **CI and fix-forward**: `Rust CI` run `50375507171` on release commit `ed2ea3f` was **failure** — `fmt`/`clippy` passed; the only failure was `dx-input`'s `injector::tests::null_injector_logs_release_and_recording_injector_records`: the test constructed the injector without an explicit `rect`, so mapping read the real virtual desktop (2560x1600 dev machine yields 65535; GitHub runner 1024x768 yields 34936). This is a **test-only environment dependency**, not a product defect; smoke/xtask were skipped. Fix-forward: the tag and published assets are untouched; wrap-up commit A `a45d1f1027b0a6f874c70d1f049ccb3c6402ca62` (parent `ed2ea3f`, 10 files +174/-40) contains only two test-only fixes (`injector.rs` test adds `set_rect(Some(desktop))`; `dx-session/tests/stage3_contract.rs` folds the second-connection count assertion into `wait_until` to remove a timing race) plus release-fact/evidence backfill. A is pushed and `Rust CI` run `50379988809` on A is **success** (job `155429725376`, all 10 steps green; `cargo test` and `xtask check` each 1,174 passed = 2,348 passed / 0 failed / 0 ignored); the failed run on the release commit is archived as `release/github-actions-rust-ci-ed2ea3f.json` and A's successful run as `release/github-actions-rust-ci-a45d1f1.json`. The independent post-release audit `release/post-release-verification.md` (27,043 B, SHA-256 `c5a166daeb739fcb180269c8b2c314dcb6d7f18e9b9f1917753da4149d2365b6`) concludes **PASS** (including the fix-forward handling; no open BLOCKER/MAJOR; 44/44 release-metadata and 6-asset checks passed). Commit B lands `EVIDENCE-INDEX.md`, `post-release-verification.md`, A's CI archive and this final report backfill. The uploaded reports keep the publication-time `[[RELEASE_FACTS]]` placeholder (as in Stage 5; repository copies are backfilled without altering uploaded assets).

## 6. Evidence, reproduction and integrity

### 6.1 Evidence index and status

Planned: `docs/evidence/stage6/{e2e/{loopback_check,run1-record,run2-win32,run3-strict,run4-toggle,run5-disconnect},probes/,gates/,release/,verifier-report.md,EVIDENCE-INDEX.md}`. Present before release: 170 files / 7,290,159 B — `verifier-report.md` (62,641 B, 319 lines, `e1d92d40…d45e5c`), `audit/` (`final_checks.txt`, `evidence_final_*`, audit scripts), `gates/` (`summary.txt`, `test.log`, `git_*`, `py_*.log`, `run_gates.ps1`), `probes/` (`probe_input.py`, `probe_session.py`, `out/`), `e2e/` (six formal dirs, `extra-loopback-024452/`, `failed_attempts/run2-win32-0231/`), `evidence-stats.json`; `tools/tmp/stage6-verify/` = working copy. After release, `release/` archives 5 files (`build-facts.json`, `auto-release-3.0.0-beta.7.json`, `github-actions-rust-ci-ed2ea3f.json`, `github-actions-rust-ci-a45d1f1.json`, `post-release-verification.md`). `EVIDENCE-INDEX.md` (36,372 B, SHA-256 `1f4aeb3c548ce28ba111c7a51dce18c86b1a129184f1ecf44c300ad602c81238`) is the full post-release manifest: **176 files / 7,352,257 B** (170 pre-release files + `evidence-stats.json` + 5 `release/` files); `evidence-stats.json` stays the publication-time snapshot (170 files / 7,290,159 B, excluding itself, `release/` and the index — see index §6). The uploaded zip (3,691,230 B, `548ab838…`) is the pre-release snapshot and excludes `release/` and the index. Backfilling this report does not alter evidence originals.

### 6.2 Reproduction commands

```powershell
$env:TEMP = $env:TMP = 'D:\dsh projects\droid-extend\rust\target\tmp'
Set-Location 'D:\dsh projects\droid-extend\rust'
cargo fmt --all --check
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo test --workspace --offline
cargo xtask check
Set-Location ..
$env:DX_APP_EXE = '<absolute path>\dx-app.exe'
python -B -m unittest tests.test_touch_stage6
python -B tools/tmp/stage6-touch/old_reference.py
python -B tools/tmp/stage6-touch/e2e_touch.py --loopback-only --dx-app $env:DX_APP_EXE
# Real device (authorized environment only; not executed by this acceptance):
# python -B tools/tmp/stage6-touch/e2e_touch.py --confirm-device --inject record --dx-app $env:DX_APP_EXE
# python -B tools/tmp/stage6-touch/e2e_touch.py --confirm-device --inject win32 --dx-app $env:DX_APP_EXE
```

### 6.3 Frozen hashes and repository integrity

- **Candidate and evidence chain**: `dx-app.exe` `D9875156FA8F3A642EA14B33D56E880BF4E82F8DF8B5822E7869E63D916C9FB3` (5,221,888 B); verifier report `e1d92d40f764616589cb80406dc9932a9e0e970ab2fda7b57b81ff0610d45e5c` (62,641 B, 319 lines); `e2e_touch.py` `5326758f…d66c`; `test_touch_stage6.py` `581ae7c6…4f3e`; `old_reference.py` `b5949b31…e71a`.
- **Source**: `rust/dx-input/src/` lib.rs `87dea29f…4883`, types.rs `d7f74a58…bcd7`, auth.rs `a452ab10…5dfd`, server.rs `f714b48f…9882`, injector.rs `74b17bac…8a5f`, win32.rs `0db5fd5a…160e`, `tests/loopback.rs` `1a9d93fd…8b21`, `Cargo.toml` `41b88f4a…dc88` (unchanged); `session.rs` `055890a3…b3ff`, `cli/input.rs` `026875be…c2da`, `cli/session.rs` `869a4522…553f`, `cli.rs` `86e00564…3737`, `dx-app/Cargo.toml` `2d28c1d0…964c`, `Cargo.lock` `18efdf3b…5c8f`, `dx-core/src/lib.rs` `05ccfbb8…eb59`, `stage1_contract.rs` `46e44ddc…cb66`; full values in `audit/final_checks.txt`.
- **Verifier report history**: before the `v3.0.0-beta.7` version bump the independent verifier report was 47,280 B (SHA-256 `23cce19c42dfd07fa75e69a9e7c0668cd196e777c6f3d0ff4d69ce742832bf77`); after the bump it appended §12 "Release version bump audit (3.0.0-beta.7)" and is now 62,641 B / 319 lines (SHA-256 `e1d92d40f764616589cb80406dc9932a9e0e970ab2fda7b57b81ff0610d45e5c`); the Stage 6 verdict is unchanged.
- **Implementation base**: HEAD `16943ff`; release commit `ed2ea3f` (all Stage 6 code, docs and evidence; `git diff --stat` vs 16943ff = 10 modified files plus new files); release build `dx-app-3.0.0-beta.7.exe` `e2ad969f…d6e3` (3,251,712 B, `--version` `DroidExtend 3.0.0-beta.7 (stage 6: input-touch)`); `verifier-report.md` stays 62,641 B / `e1d92d40…d45e5c`; no new external dependency; the frozen candidate exe was not rebuilt. Post-release wrap-up: commit A `a45d1f1…` (two test-only fixes + release-fact backfill) and commit B (`EVIDENCE-INDEX.md`, `post-release-verification.md`, A's CI archive and this final backfill) — see §5.3.
- **Repository after release**: on `rust-rewrite`, release commit `ed2ea3f` followed by wrap-up commits A (`a45d1f1`) and B; tag `v3.0.0-beta.7` is not moved; pre-release originals under `docs/evidence/stage6/` are unmodified (`release/` is added post-release); the verifier stayed read-only on pre-release evidence.

## 7. Audit and ADR mapping

| Source | Requirement | Implementation / mapping |
| --- | --- | --- |
| Audit §9.1 Stage 6 (`:660`) | TouchServer/injection/gestures/double-click/watchdog; single active; runtime switch, typed NOTICE, tray release; DPI/physical desktop/multi-monitor/clipping; keep 9B; security hardening own ADR | Implemented; tray release → Stage 7 (GAP-1); hardening per ADR-011 |
| Audit H5/H6 (`:61-62`) | Multi-connection/lockless injection/tray not releasing/NOTICE mismatch; UIPI boundary | Single active + `conn_id` ownership + explicit `Mutex`; auth/rate-limit mitigation; UIPI logs (UNVERIFIED-2) |
| ADR-011 (`L30`, `L322-347`; decisions `L330-332`) | 27184 compatible auth; old APK still connects and is notified, never silently disconnected; takeover releases first; EOF releases only own connection; failures rejected/rate-limited/logged; follow ADR-004, keep 9B format | `AuthMode Off/Compat/Strict`; Compat legacy once; Strict reject + rate limit; `AUTH=7` leaves actions 1..6 |
| ADR-011 (`L333-334`, `L345-347`) | Bridge hardening in Stage 7/8; minimal elevated helper Stage 9; verification/rollback | `release_input`/`PhoneNotice` reserved for Stage 7; Stage 9 out of scope; rollback §5.1 |
| ADR-007 (`L26`, `L219`) | Stop order releases touch keys and stops touch service | `stop_session` stops touch before capture; `release("控制窗口已关闭")` ready (GAP-1); `stop()` releases with `触摸服务已停止` (touch service stopped) |
| ADR-002 (`L21`, `L69-90`), ADR-010 (`L29`, `L295-320`) | Keep HTML/CSS/JS frontend, WebView2 host bridge; hybrid title bar → Stage 7 | Host GUI/WebView2/title bar unchanged; `set_touch`/`release_input` = Stage 7 integration points |

## 8. Acceptance conclusion

1. **Stage 6 acceptance verdict: PASS** (limited to the Stage 6 frozen boundary) — independent verifier report (SHA-256 `e1d92d40…d45e5c`) gives PASS, no open BLOCKER/MAJOR.
2. **Frozen object**: debug `dx-app.exe` SHA-256 `D9875156FA8F3A642EA14B33D56E880BF4E82F8DF8B5822E7869E63D916C9FB3`, 5,221,888 B, mtime `2026-12-19 02:36:16`, `--version` `DroidExtend 3.0.0-beta.6 (stage 6: input-touch)`; HEAD `16943ff`, changes uncommitted.
3. **Evidence**: fmt/clippy/test/xtask all exit 0, 1,174 passed; 27 Python tests OK; old_reference 45/45; loopback 8/8; probes 140/140 and 80/80; run1–run5 and loopback_check all `ok=true`, hashes match.
4. **Remaining**: 2 MINOR (non-blocking), 8 OBS, GAP-1 (Stage 7), 5 UNVERIFIED; release facts are backfilled in §5.3/§6.1 (`v3.0.0-beta.7`, release commit `ed2ea3f`, 6 assets verified); CI on `ed2ea3f` failed on a test-only environment dependency; after fix-forward, `Rust CI` run `50379988809` on commit A `a45d1f1` is **success**, the independent audit `release/post-release-verification.md` concludes PASS, and the complete manifest is `EVIDENCE-INDEX.md` (176 files / 7,352,257 B).
5. **Follow-up**: per user m64164/m64180, continue through the remaining stages: Stage 7 wires GUI/tray to close GAP-1; Stage 8 completes the Android handshake and compat matrix; Stage 9 distribution/update/helper; Stage 10 wrap-up and Python removal.

## 9. Audit §10.7 report template mapping

| Template item | Location |
| --- | --- |
| Conclusion (PASS/FAIL/INCONCLUSIVE + evidence) | §1.1, §8 |
| Environment | §3.5 (first paragraph), §3.6 |
| Test matrix and configuration | §3.2–§3.5, §2.2 auth vector |
| Result tables (per-item / summary) | §3.2 gates, §3.3 probes, §3.4 Python, §3.5 real device |
| Deviations and unverified items | §4.1–§4.5 |
| Raw data and hashes | §6.1, §6.3 |
| Reproduction steps | §6.2 |
| Rollback and next steps | §5.1–§5.3 |

— End of report —
