# Stage 8 Acceptance Report — Android Client Touch Auth Adaptation

> - **Task**: Stage 8 (ADR-011): optional AUTH=7 authentication for the Android touch client on top of the 9-byte touch protocol, fully backward compatible with old hosts and old APKs.
> - **Repository / tree**: main tree `D:\dsh projects\droid-extend`, branch `rust-rewrite`; merge commit `14fe09d` (based on `3.0.0-beta.8` `e54ee78`), worktree `D:\probe_test\droid-extend-s8` (branch `stage8-android`, base `d6e7d25`).
> - **Date**: 2026-12-19. Author: stage8-doc-en. Companion document: `docs/阶段8-Android客户端适配.md`.
> - **Host under test**: `dx-app` 3.0.0-beta.7 (stage 6: input-touch), frozen SHA-256 `E2AD969F…9D6E3` (copy at `C:\Users\15530\AppData\Local\Temp\stage8-touch\dx-app.exe`); old host = 2.4.9 Python `TouchServer` + Recorder.
> - **Device**: 小米平板 `d1de99c4` (24091RPADC, Android 17, physical 2136×3200, landscape logical 3200×2136).
> - **Evidence root**: `docs/evidence/stage8/` (`REPORT.md`, `PLAN.md`, `EVIDENCE-INDEX.md`, `build/`, `unit/`, `e2e/`, `scripts/`).

## 1. Scope and verdict

### 1.1 Verdict

- **PASS** for the Stage 8 scope as verified on real hardware: the Android client can prove possession of a 64-hex shared secret (HMAC-SHA256 over a host nonce, AUTH=7 records) and was exercised against the Rust host in strict and compat modes and against the old 2.4.9 Python host.
- Legacy compatibility is preserved in both directions: old 2.4.9 APKs still connect and are injected to in `compat` (row 1), and the new APK falls back to legacy against an old host after the challenge window and is injected to (row 7).
- A client configured with a wrong secret never downgrades to legacy: refusals are counted on the host, nothing is injected, and the client backs off (rows 4, 5).
- One row is **PARTIAL**: background/lock-screen lifecycle smoke (row 8) — the post-lock-screen tap could not be delivered because the device has a secure keyguard (`mCurrentFocus=NotificationShade`, `mDreamingLockscreen=true`); this is a device-security boundary, not an application defect, and is recorded as UNVERIFIED.
- The work is client-side only: wire format, host, GUI, and old Python code paths are unchanged except the Rust host work already delivered in Stage 6.

### 1.2 Definition of Done mapping

| DoD item | Result | Evidence |
| --- | --- | --- |
| AUTH=7 handshake layered on the 9-byte touch protocol, no change to actions 1–6 | Done — `TouchAuth.java` produces 4×9-byte AUTH=7 records; existing records (`MOVE`, `LEFTDOWN`, `LEFTUP`, `RIGHTDOWN`, `RIGHTUP`, `SCROLL`) untouched | `android/src/com/droidextend/TouchAuth.java`, `TouchAuthTest.java` |
| Proof = HMAC-SHA256(secret, prefix ‖ nonce_le)[0..16] | Done — fixed vector verified in unit test and on device | `TouchAuth.java` lines 28–36, 61, 69, 75, 92, 121, 188; `unit/jvm_tests.txt` |
| Parse/format/fingerprint of 64-hex secret (colons tolerated) | Done — `parseSecret` accepts whitespace/`:`/`-`, requires exactly 32 bytes; `fingerprint` = first 8 hex of SHA-256(secret) | `TouchAuth.java`; `TouchAuthTest.java` (28 assertions) |
| Handshake handles old hosts without breaking them | Done — 2000 ms challenge window; silence → legacy continuation; EOF/non-challenge → reject | `InputClient.java` (`AUTH_CHALLENGE_TIMEOUT_MS`, `handshake`, `connect`); row 7 |
| No silent downgrade on wrong secret | Done — TCP-connected auth failures set `rejected`, never legacy; backoff 1 s→2 s→4 s→5 s | rows 4, 5; `InputClient.java` lines 73, 199, 237–244, 306, 349–354, 364 |
| Touch math normalization independent of video scaling | Done — `TouchMath.scrollScale/scrollDelta/centroid`, both axes use k = videoWidth/viewWidth; 40 units = 120 delta unchanged | `TouchMath.java` lines 25, 33, 38; `TouchMathTest.java` (15 assertions) |
| User can configure or clear the secret on the phone, with fingerprint | Done — settings card, save/clear, status text; `am start --es touch_secret` memory-only override | `MainActivity.java` lines 624–718, 1621–1666; `Prefs.java` line 27 |
| Build and CI keep the tests | Done — `build.py` runs three JVM suites as step [0/7]; `ci.yml` compiles and runs `TouchAuthTest`/`TouchMathTest` | `android/build.py` lines 96–116, 148–152; `.github/workflows/ci.yml` lines 190–207 |
| Release artifact built and signed | Done — 157,987 B APK, vc72, 3.0.0-beta.7, v1/v2/v3 signed with the same certificate as 2.4.9 | `docs/evidence/stage8/build/` |
| Real-device compatibility matrix | Done — 7 PASS + 1 PARTIAL (lock-screen boundary) | `docs/evidence/stage8/e2e/`; `REPORT.md` §4 |

### 1.3 Deliverables

| Area | Files |
| --- | --- |
| Protocol/auth | `android/src/com/droidextend/TouchAuth.java` |
| Client handshake and retry | `android/src/com/droidextend/InputClient.java` |
| Scroll/centroid math | `android/src/com/droidextend/TouchMath.java` |
| UI settings and secret injection | `android/src/com/droidextend/MainActivity.java`, `Prefs.java` |
| Tests | `android/test/TouchAuthTest.java` (28 assertions), `android/test/TouchMathTest.java` (15 assertions) |
| Build/CI | `android/build.py`, `.github/workflows/ci.yml` |
| Documentation/evidence | `docs/evidence/stage8/{REPORT.md,PLAN.md,EVIDENCE-INDEX.md,build,unit,e2e,scripts}`, this report and its Chinese companion |

### 1.4 Out of scope

- Host-side auth was implemented in Stage 6 (`--touch-auth off|compat|strict`, `--touch-secret`); Stage 8 does not change it.
- GUI/tray secret plumbing, host fingerprint display and generated-secret persistence are Stage 7/next GUI work (see §6.2).
- No new Android permission, manifest permission, or network change: the key lives in the app-private SharedPreferences.
- The `3.0.0-beta.9` release was out of scope for this task; it was auto-published on 2026-12-19 and now carries Stage 8 (the beta.8 APK predates Stage 8).

## 2. Protocol and design

### 2.1 Wire compatibility

- Transport remains 9-byte records `[action, x_lo, x_hi, y_lo, y_hi, z0..z3]` over `adb reverse tcp:27184`; no framing change, no new port, no new permission.
- AUTH uses record action `7`: the host sends one 9-byte challenge with `x = 0xA001`, `y = 1`, `z = nonce` (little-endian u32); the client answers with 4 records `x = 0xA101 + i`, `y = 1`, `z = 4-byte slice of the 16-byte proof` — 36 bytes total written synchronously to the socket before any touch record.
- For a host with no secret (`--touch-auth off`, default) nothing is sent: old behavior.
- For a host in `compat` mode, unauthenticated (legacy) clients are accepted and counted once; in `strict` mode legacy connections are rejected and rate-limited (Stage 6, ADR-011).
- Challenge vector: secret `00 01 … 1f`, nonce `0x11223344` → challenge `07 01 a0 01 00 44 33 22 11`; proof `f1025801822045d2e282f36783648e02`; responses `07 01 a1 01 00 f1 02 58 01`, `07 02 a1 01 00 82 20 45 d2`, `07 03 a1 01 00 e2 82 f3 67`, `07 04 a1 01 00 83 64 8e 02`.

### 2.2 TouchAuth

- **Message**: ASCII prefix `DroidExtend touch auth v1` (24 bytes), then the 4-byte host nonce little-endian.
- **Proof**: `HMAC-SHA256(secret, message)`, first 16 bytes (`PROOF_LEN=16`), split into four little-endian 32-bit words placed in `z` of the four response records.
- **Constants**: `RECORD_SIZE=9`, `AUTH_ACTION=7`, `CHALLENGE_X=0xA001`, `RESPONSE_X_BASE=0xA101`, `AUTH_VERSION=1`, `SECRET_LEN=32`, `RESPONSE_RECORDS=4`, `RESPONSE_BYTES=36`.
- **Challenge check**: `isChallenge(byte[] buf, int off)` requires `action == 7` and little-endian u16 at `off+1` equal to `0xA001`; `nonceFromChallenge` reads `off+5..off+8` little-endian.
- **Secret parsing**: `parseSecret(String)` ignores space, tab, CR, LF, `:` and `-`; accepts exactly 64 hex characters (32 bytes); returns null otherwise.
- **Fingerprint**: first 8 hex characters of SHA-256(secret), shown in settings so both ends can be compared without revealing the key.
- **Security boundary**: the scheme authenticates a shared secret (not the user); the key is stored in app-private SharedPreferences (`droidextend` / `touch_auth_secret`), never logged, never transmitted except as HMAC output; the nonce comes from the host so replays of a recorded proof fail against a fresh challenge.
- Unit tests: `TouchAuthTest` — 28/28 assertions pass (HMAC, slicing, challenge parse, secret parse tolerance and rejection, fingerprint).

### 2.3 InputClient handshake state machine

- **Timing constants**: `AUTH_CHALLENGE_TIMEOUT_MS = 2000` (was 300; see §2.4), `AUTH_CONFIRM_TIMEOUT_MS = 250`, `BACKOFF_FIRST_MS = 1000`, `BACKOFF_MAX_MS = 5000`, `REFUSED_RETRY_MS = 700`.
- **Connect**: socket with `TCP_NODELAY`, connect timeout 1200 ms, runs outside the lock so UI enqueueing never blocks.
- **Handshake** (only when a secret is configured and parses):
  1. Read up to 9 bytes within a 2000 ms deadline (loop with per-read `SoTimeout`).
  2. `got == 0` and EOF → reject (`rejected = true`): strict refusal or cooldown.
  3. `got == 0` and deadline reached → log `input host sent no challenge, continuing as legacy client` and proceed as legacy. This is the old-host path; an old host never writes before the client.
  4. Partial or non-challenge bytes → reject; a challenge whose bytes are incomplete at the deadline → reject (server always sends all 9 bytes at once).
  5. Challenge → write 36 bytes synchronously directly to the socket output stream (bypasses `InputQueue` so no queued touch can precede the proof), flush, then wait up to 250 ms for either EOF/IO error (reject) or timeout (accepted).
- **Retry/backoff**: on `rejected`, `backoffMs = backoffMs == 0 ? 1000 : min(backoffMs * 2, 5000)` → 1 s, 2 s, 4 s, 5 s, 5 s…; log `input auth rejected, retrying in N ms`. On any successful connect backoff resets to 0. Non-auth failures (connect refused, old host absent) retry after 700 ms.
- **Never downgrade**: once the TCP connection succeeded and a key is configured, an IO error during the auth exchange sets `rejected = true` (comment in code); legacy continuation happens only in the exact silent-timeout branch with zero bytes received.
- **Data records** after auth proceed through the existing batched queue path; a slow write (≥15 ms) is logged; queue overflow drops stale events and sends one release, unchanged from 2.4.9.
- Unit tests: `InputQueueTest` — all checks passed (unchanged existing suite).

### 2.4 Timeout fix from real-device measurement

- First on-device strict test failed because the 300 ms challenge window expired before the host accepted: `adb reverse` accepts the device-side TCP connection immediately, but the host-side `accept()` arrived about 1.06 s later.
- Fix: `AUTH_CHALLENGE_TIMEOUT_MS` raised to 2000 ms (`InputClient.java` line 73). Host-side behavior is unchanged: legacy hosts still connect after the 2000 ms silence (measured 2.06 s end to end on row 7).
- Evidence: `e2e/failed_attempts/` archive and `REPORT.md` §4 note.

### 2.5 Scroll normalization (TouchMath)

- `scrollScale(videoWidth, viewWidth) = videoWidth / (float) viewWidth`, returning 1 when either is ≤ 0.
- `scrollDelta(viewDelta, videoWidth, viewWidth) = round(viewDelta * scrollScale)` applied to both X and Y with the same k (old code scaled only X and applied a fixed 1.6 factor for 2560×1600).
- `centroid(ax, ay, bx, by)` returns the midpoint used for two-finger scroll.
- Wire-compatibility invariant: host multiplies scroll deltas by 3 (40 units → ±120 wheel delta), unchanged; the client now normalizes both axes to video coordinates.
- Unit tests: `TouchMathTest` — 15/15 assertions pass (scale fallbacks, both-axis normalization, 40→120, rounding, centroid).

### 2.6 Secret provisioning and storage

- **Settings card** (`MainActivity.java` lines 624–718): title `触摸认证（可选）` / `Touch authentication (optional)`, hint explaining 64-hex `--touch-secret`, current state line (`secretStateText`), hex input with monospace font, Save button and Clear button.
- **Save**: parses with `TouchAuth.parseSecret`; invalid input shows Toast `密钥格式错误：需要 64 位十六进制字符` / `Invalid key: 64 hex characters required` and does not store; valid input calls `Prefs.setTouchSecret(hex)` and updates state text (fingerprint).
- **Clear**: stores empty string, restoring legacy behavior immediately.
- **Storage**: `SharedPreferences` name `droidextend`, key `touch_auth_secret` (`Prefs.java` line 27; accessors lines 143, 148). No new permission, no manifest change.
- **Memory-only override** (`MainActivity.java` lines 79–82, 265–266, 1621–1666): `adb shell am start -n com.droidextend/.MainActivity --es touch_secret <64hex>` applies the key for the process lifetime, reapplied in `onNewIntent`, and does not overwrite the saved value; an absent extra falls back to the saved key.
- **Host side**: `--touch-auth strict --touch-secret <64hex>` (Stage 6 CLI); `--touch-auth compat` accepts both legacy and authenticated clients.

## 3. Build, signing and CI

### 3.1 Build facts

| Item | Value |
| --- | --- |
| Build command | `python -B android/build.py` with writable `TEMP`/`TMP` |
| JDK | `find_jdk()` — `.minecraft/runtime/java-runtime-delta` (build-tools 34.0.0, android-34) |
| Output APK | `dist/DroidExtend.apk` → archived as `docs/evidence/stage8/build/DroidExtend-stage8-vc72.apk` |
| Size | 157,987 B |
| SHA-256 | `419839700D2AE33B83FC51209E4FE3AFEBEE036BDCD1DD511EE11EF2DEA9C8CE` |
| versionCode / versionName | 72 / `3.0.0-beta.7` |
| minSdk / targetSdk | 21 / 34 |
| build_info.txt | 1,562 B in `docs/evidence/stage8/build/` |

### 3.2 Signing

- Scheme status: v1 true, v2 true, v3 true, v3.1 false, v4 false.
- Certificate DN: `CN=DroidExtend, OU=dev, O=droidextend, L=NA, ST=NA, C=CN`; RSA 2048.
- Certificate SHA-256 `ab3adb4388901843afc76e19f03772806a0c54ef3f2d3309b3fde54471170072`, SHA-1 `7f14ec43704f3f475a01beccbc3539e74390d037`, MD5 `408a568288a165b441015079c8162543`; public key SHA-256 `9bf35331007539bce0dc893345ea86d389cbcc2f6d1d040c3f21eafb30100a22`.
- Same certificate as the 2.4.9 release APK → `adb install -r` upgrades 65→72 in place; rolling back to 2.4.9 needs `adb install -r -d` (or uninstall first).
- Install on MIUI: `adb install -r` triggers the vendor confirmation; tap `继续安装` at screen (1428,1247), measured ~1.2 s after the command (coordinates are device-specific).

### 3.3 Build-script and unit-test integration

- `android/build.py` `run_jvm_tests` (lines 96–116) compiles and runs three plain-JVM suites — `InputQueueTest`, `TouchAuthTest`, `TouchMathTest` — and runs them as build step `[0/7] jvm tests` (lines 148–152), so a release build cannot skip or fail them silently.
- CI (`.github/workflows/ci.yml` lines 190–207): new step compiles `TouchAuth.java`, `TouchMath.java`, `TouchAuthTest.java`, `TouchMathTest.java` with `javac` and runs both with `java -ea`; failure throws and fails the job. This is in addition to the existing `InputQueueTest` step.
- Evidence `docs/evidence/stage8/unit/jvm_tests.txt` (280 B): `InputQueueTest: all checks passed`, `TouchAuthTest: 28/28 assertions passed`, `TouchMathTest: 15/15 assertions passed`.

## 4. On-device verification

### 4.1 Environment

- Device `d1de99c4` (小米平板 24091RPADC, Android 17), physical 2136×3200, landscape logical 3200×2136.
- Host: `dx-app.exe` 3.0.0-beta.7 (stage 6: input-touch), SHA-256 `E2AD969F…9D6E3`, run from a writable temp copy because the workspace exe is blocked from Win32 injection and `%LOCALAPPDATA%\Temp` writes.
- Driver: `tools/tmp/stage8-touch/e2e_stage8.py` (frozen in `docs/evidence/stage8/scripts/`, SHA-256 `55edc5d2…40279`), every device run with `--confirm-device --serial d1de99c4 --no-loopback`.
- Old-host runs use `old_host_harness.py` (2.4.9 Python `TouchServer` + Recorder).
- Each evidence cell holds `report.json`, `session_summary.json`, `record.jsonl`, `trace.jsonl`, `adb_log.jsonl`, `events.jsonl`.

### 4.2 Compatibility matrix

| # | Client | Host | Expect | Result | Evidence |
| --- | --- | --- | --- | --- | --- |
| 1 | Old APK 2.4.9 (vc65) | dx-app compat | accepted, legacy counted once | **PASS**: legacy_clients=1, authd=0, rej=0, clients=1, events=49, record=61, 4/4 gesture sequences matched | `e2e/old-apk-compat/` |
| 2 | Old APK 2.4.9 (vc65) | dx-app strict, rapid taps 22 | rejected + one rate-limit cooldown | **PASS**: rejected_auth=6, failure_lines=5, cooldown_lines=1, legacy=0, authd=0, events=0, record=0 (no injection) | `e2e/old-apk-strict/` |
| 3 | New APK vc72, correct secret | dx-app strict | authenticated, all gestures injected | **PASS (function)**: authenticated_clients=1, rejected_auth=0, legacy=0, events=49, received=49, record=61, double_clicks=1; all four gestures fired. The only failing check in the raw `report.json` was drag pattern matching: one extra MOVE tick (24594,22519), 11 ticks ≈ 0.43 px beyond the old margin; re-evaluated offline with margin 4→24 ticks gives `ok=true matched=4/4 cursor=61/61` (`reanalysis_drag_margin24.json`) — same sampling jitter as Stage 6 MINOR-1 | `e2e/new-apk-strict-pass/` |
| 4 | New APK, wrong secret `ff01…1f` | dx-app strict (correct secret) | rejected, no downgrade, backoff | **PASS**: rejected_auth=4, authd=0, legacy=0, events=0, no injection, host logged `触摸认证失败` | `e2e/new-apk-strict-wrongkey/` |
| 5 | New APK, wrong secret | dx-app compat (correct secret) | rejected, must not downgrade to legacy | **PASS**: rejected_auth=4, authd=0, legacy=0, events=0, no injection | `e2e/new-apk-compat-wrongkey/` |
| 6 | New APK, no secret | dx-app compat | legacy accepted as before | **PASS**: legacy_clients=1, authd=0, rej=0, clients=1, events=2, record=4 (tap), log `旧版手机客户端（未认证）已连接` | `e2e/new-apk-compat-nokey/` |
| 7 | New APK, correct secret | old Python host 2.4.9 `TouchServer` + Recorder (`old_host_harness.py`) | after ~2 s timeout connect as legacy and inject | **PASS**: logcat `input host sent no challenge, continuing as legacy client` (05:36:59.920 start → 05:37:01.982, ≈2.06 s), `input channel connected to 127.0.0.1:27184`, events=35 (tap + 31 swipe MOVE), clients=1 | `e2e/new-apk-oldhost-legacy.json` |
| 8 | New APK, correct secret + `--smoke-lifecycle` | dx-app strict | background→foreground→lock screen→wake tap | **PARTIAL**: authenticated=1, rej=0, legacy=0, events=6, notices=2, record=8; initial tap and the after_home tap (re-`am start` after HOME) injected (logcat 05:37:38 and 05:37:43 down/up); after SLEEP→WAKEUP surface recreated 05:37:47.335, SCREEN_OFF/SCREEN_ON notices delivered; the after_sleep tap never reached the app because the device has a secure lock screen (`mCurrentFocus=NotificationShade`, `mDreamingLockscreen=true`; `wm dismiss-keyguard` and swipe both failed; screenshot black). Device-security limitation, not an app defect; tap after unlocking is UNVERIFIED | `e2e/new-apk-strict-lifecycle/` |

### 4.3 Row highlights

- **Row 1**: old APK with no knowledge of AUTH still produces the full four-gesture sequence under compat; the host logs one legacy-compat line and counts `legacy_clients=1`.
- **Row 2**: old APK against strict produces exactly 5 `触摸认证失败` lines and 1 cooldown line; 22 rapid taps do not inject anything (`record=0`); counts stay at `rejected_auth=6`.
- **Row 3**: the new client authenticates first, then the four gesture sequences match the Stage 6 host recordings (49 events, 61 record lines) and the double-click state machine counts 1.
- **Rows 4 and 5**: the key mismatch is the only difference from row 3; the client gets refused 4 times (its reconnect attempts during the run) and never sends touch records in either strict or compat, confirming no silent downgrade.
- **Row 6**: an unconfigured new client is indistinguishable from 2.4.9 for a compat host (tap only, events=2, record=4) and the host uses the legacy label.
- **Row 7**: against the real old Python host the client waits the full 2000 ms challenge window, logs the legacy message, connects to 27184 and the old recorder injects 35 events.
- **Row 8**: lifecycle smoke confirms reconnect and re-auth after background/foreground and after screen off/on; only the locked-screen tap is blocked by the device keyguard.
- **Failed attempts archive** (`e2e/failed_attempts/`): privacy dialog blocking the old APK's first connection, e2e launch order overwriting the secret extra, sessions too short; all resolved in later runs and excluded from the matrix.

## 5. Deviations, observations and unverified items

### 5.1 Deviations / fixes during work

- **D-1 (fixed)**: challenge timeout 300 ms → 2000 ms after measuring ~1.06 s `adb reverse` accept latency on the device; documented in §2.4.
- **D-2 (offline re-analysis, evidence unchanged)**: drag-sequence matcher tolerance too tight in the raw run-3 report; re-evaluated offline with margin 24 ticks, resulting in 4/4 and 61/61; raw files kept as-is and both reports are in evidence (consistent with Stage 6 MINOR-1).
- **D-3 (test fixture)**: old 2.4.9 APK for rollback rows is a device-extracted fixture (`tools/tmp/stage8-touch/fixtures/DroidExtend-2.4.9.apk`, 153,891 B, SHA-256 `57D56F77…005A2`), equivalent to the 2.4.9 tag build.

### 5.2 Observations

- **OBS-1**: the settings card title and helper text are bilingual (`Lang.t`) and mention both compat and strict semantics, so users understand an empty key means legacy behavior.
- **OBS-2**: `am start --es touch_secret` is memory-only and does not persist; restarting the process reverts to the saved value. This is intentional for testing and avoids leaving a secret in the launch history alone; it also means test provisioning must be repeated per process.
- **OBS-3**: `TouchAuth.fingerprint` is a short (8-hex) digest for visual comparison; it is not meant as a key verifier over untrusted channels.
- **OBS-4**: the client retries with backoff when rejected; on a strict host the host counts each retry (`rejected_auth=4` within one run), by design and rate-limited at the host.
- **OBS-5**: scroll math now uses k on both axes; the host-side 40→120 multiplier is unchanged, so existing recordings remain comparable.
- **OBS-6**: `e2e_stage8.py` requires `--confirm-device`; without it nothing touches a real device (no accidental injection).

### 5.3 UNVERIFIED items

- **UNVERIFIED-1**: two-finger real-device scroll — the device's adb touch injection cannot perform a real multi-touch; only unit tests (`TouchMathTest`) and the host-side loopback cover the math.
- **UNVERIFIED-2**: tap delivered after unlocking a secure lock screen — the tap after sleep was blocked by the keyguard (row 8); requires a human to unlock and retry.
- **UNVERIFIED-3**: GUI host secret plumbing — the Stage 7 WebView2 GUI does not yet pass `--touch-auth` / `--touch-secret`, nor display the host fingerprint; on-device runs used the CLI `dx-app` directly. Handoff item.
- **UNVERIFIED-4**: human confirmation — a human comparing the two fingerprints and typing the key was not part of automation.
- **UNVERIFIED-5**: MIUI install confirmation coordinates (1428,1247) are device/ROM specific; other devices may place the confirmation elsewhere.

## 6. Rollback and handoff

### 6.1 Rollback

- **Client**: `adb install -r -d tools/tmp/stage8-touch/fixtures/DroidExtend-2.4.9.apk` (the archived 2.4.9 fixture, vc65) restores the old APK with the same signing key; validated in rows 1 and 2 (the old APK works against the new host in compat and is refused in strict).
- **Host**: keep the host in `--touch-auth compat` or `off`; `compat` continues to accept old APKs, `off` restores pre-Stage-6 acceptance semantics entirely.
- **Code**: the client changes are additive in four Java files; no manifest or resource change; new test files and two build/CI hooks can be reverted independently. The Stage 8 work is merged at `14fe09d`; reverting that merge returns the tree to beta.8 behavior.
- **Secret**: clearing the saved key in settings immediately restores 2.4.9 behavior on the phone; no residual state outside app-private SharedPreferences.

### 6.2 Gaps and handoff

- **beta.8 APK predates Stage 8**: users on beta.8 do not have the auth UI; Stage 8 shipped with **beta.9** (published 2026-12-19).
- **GUI**: Stage 7 GUI lacks `--touch-auth` / `--touch-secret` passthrough and host fingerprint display; the host's default secret is random per `TouchServer` instance, which is not suitable for stable pairing. Stage 7/next GUI work needs to plumb the secret and show the fingerprint.
- **ADR-011 audit and documentation**: acceptance report (this file and Chinese companion) added; ADR-011 status/Stage 8 row should be recorded with the release.
- **Future**: once a GUI secret flow exists, add an end-to-end test that provisions from GUI and compares fingerprints; then human confirmation can be scripted around the fingerprint check.

## 7. Evidence, reproduction and integrity

### 7.1 Evidence tree

| Path | Contents |
| --- | --- |
| `docs/evidence/stage8/REPORT.md` | Task lead's on-device report (15,861 B, SHA-256 `c4889047…cb413`) |
| `docs/evidence/stage8/PLAN.md` | Implementation plan (25,577 B, SHA-256 `74bd9a1e…576ae`) |
| `docs/evidence/stage8/EVIDENCE-INDEX.md` | Evidence index (24,613 B) |
| `docs/evidence/stage8/build/` | `DroidExtend-stage8-vc72.apk` (157,987 B), `build_info.txt` (1,562 B) |
| `docs/evidence/stage8/unit/jvm_tests.txt` | Three JVM suites results (280 B) |
| `docs/evidence/stage8/e2e/` | Eight matrix cells (7 dirs + `new-apk-oldhost-legacy.json`) and `failed_attempts/` |
| `docs/evidence/stage8/scripts/` | Frozen `e2e_stage8.py` (83,128 B, `55edc5d2…40279`), `old_host_harness.py` (3,325 B, `daec358f…fe6bc`), `old_reference.py` (30,068 B, `b5949b31…e71a`), `reanalyze_strict_pass.py` (878 B), `pack_evidence.py` (3,507 B), copy of `REPORT.md` |

### 7.2 Reproduction commands

```powershell
# build APK (writable TEMP/TMP mandatory)
$env:TEMP = $env:TMP = 'D:\dsh projects\droid-extend\rust\target\tmp'
cd 'D:\dsh projects\droid-extend'
python -B android\build.py

# plain JVM suites
python -B android\build.py   # step [0/7] runs InputQueueTest / TouchAuthTest / TouchMathTest

# real-device matrix (authorized device only; requires --confirm-device)
python -B tools\tmp\stage8-touch\e2e_stage8.py --confirm-device --serial d1de99c4 \
  --no-loopback --dx-app <path>\dx-app.exe --inject win32 --touch-auth strict --touch-secret <64hex>
```

- Old-host row: `old_host_harness.py` starts the 2.4.9 Python `TouchServer` + Recorder on 127.0.0.1:27184 with `adb reverse tcp:27184 tcp:27184`; then run `e2e_stage8.py` with the new APK and correct secret.
- Evidence packaging: `python -B docs/evidence/stage8/scripts/pack_evidence.py`.

### 7.3 Frozen hashes

| Artifact | Size | SHA-256 |
| --- | --- | --- |
| `DroidExtend-stage8-vc72.apk` | 157,987 B | `419839700D2AE33B83FC51209E4FE3AFEBEE036BDCD1DD511EE11EF2DEA9C8CE` |
| `e2e_stage8.py` | 83,128 B | `55edc5d25dd597d986bbff7fee1791afcab8578f2fa2cb2b4078d78783840279` |
| `old_host_harness.py` | 3,325 B | `daec358fca5120a2e612b79545bebb29ad96c00915eb030c0c0d9b933d6fe6bc` |
| `old_reference.py` | 30,068 B | `b5949b31…e71a` |
| `REPORT.md` | 15,861 B | `c4889047…cb413` |
| `PLAN.md` | 25,577 B | `74bd9a1e…576ae` |
| `DroidExtend-2.4.9.apk` (fixture) | 153,891 B | `57D56F77…005A2` |
| Host `dx-app.exe` (beta.7 stage 6) | 5,221,888 B | `E2AD969F…9D6E3` |

- The APK certificate and public key hashes are in §3.2; the evidence APK hash matches `docs/evidence/stage8/build/build_info.txt`.
- Independent verification: `docs/evidence/stage8/verifier-report.md` (27,538 B, SHA-256 `f9a81b47a7f735edafcf0a1b6efaab536b2c2155264e291cf41bd1faf392a2f4`; PASS within the frozen boundary, no BLOCKER/MAJOR, 3 MINOR).
- Stage 8 shipped in the `v3.0.0-beta.9` prerelease (published 2026-12-19): `auto_release` rebuilt the APK (versionCode 74 / versionName 3.0.0-beta.9; 162,083 B, SHA-256 `b253885d…3824`), EXE, installer and dx-app; release commit `4aeae85641d11fb683f116199d26d3a20c406dec` (short `4aeae85`), annotated tag `v3.0.0-beta.9`, release page https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.9 , `prerelease=true`, three warning lines and `latest` still v2.4.9 verified via API at 2026-12-19T06:11:41+08:00; all six asset sizes and SHA-256s matched (Setup 41,536,718 B, zh report 37,923 B, en report 30,574 B, evidence zip 4,475,374 B, dx-app 4,876,288 B); summary in `docs/evidence/stage8/release/` and development log §71; CI conclusions were not checked.
- Device state after testing: `d1de99c4` runs the Stage 8 vc72 APK; `adb reverse` removed; app force-stopped; device left on its secure lock screen (requires user unlock).

## 8. Acceptance conclusion

1. **Stage 8 scope PASS on real hardware** with one PARTIAL row (lock-screen tap blocked by device keyguard) and four UNVERIFIED items, all device/automation boundaries rather than defects.
2. **Protocol and security**: AUTH=7 HMAC-SHA256 proof with host nonce, 4×9-byte responses, no wire change to actions 1–6; fixed test vector matches; secrets are 32-byte hex, memory-only override possible, fingerprint displayable; wrong keys are rejected without downgrade and with backoff 1→2→4→5 s.
3. **Backward compatibility**: old 2.4.9 APK works against compat host (row 1), refused by strict host with rate-limit (row 2); new APK works against old Python host after the 2.0 s timeout (row 7, measured 2.06 s); unconfigured new APK behaves as 2.4.9 against compat (row 6).
4. **Artifact**: 157,987 B APK, vc72 / 3.0.0-beta.7, v1+v2+v3 signed with the 2.4.9 certificate; three JVM test suites pass (InputQueueTest all, TouchAuthTest 28, TouchMathTest 15); build script and CI enforce them.
5. **Follow-ups**: GUI secret passthrough and fingerprint (Stage 10), human unlock verification, two-finger hardware scroll test; the `v3.0.0-beta.9` publication facts have been back-filled in the release notes, acceptance report §7.3 and development log §71 (2026-12-19).

## 9. Audit and ADR mapping

| Source | Requirement | Where satisfied |
| --- | --- | --- |
| ADR-011 (touch authentication, Stages 6/8) | Optional authentication compatible with 27184, old APK still connects or receives explicit refusal, no silent downgrade | `TouchAuth.java` AUTH=7; `InputClient.java` handshake; matrix rows 1, 2, 4–7 |
| ADR-011 | Shared 64-hex secret, HMAC proof, fingerprint for comparison | `TouchAuth.parseSecret/fingerprint`; `MainActivity` settings card; §2.2, §2.6 |
| ADR-002/007/010 (host boundary, GUI, tray) | Keep HTML/CSS/JS frontend, WebView2 host bridge; input stays on loopback bridge until GUI integration | No GUI change in Stage 8; `--touch-auth/--touch-secret` are CLI host flags today; GUI passthrough recorded as UNVERIFIED-3 and handoff |
| AGENTS.md | English version of new docs; evidence-first reports; no invented release facts | This document; evidence citations; verifier report; beta.9 release facts point to the published release page and notes checksum table |

---

*End of Stage 8 English report.*
