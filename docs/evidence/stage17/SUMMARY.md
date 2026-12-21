# Stage 17 Evidence — Summary

DroidExtend 3.3.0 (Stage 17): live metrics and capture GPU on the main window, capture GPU switching, touch-off stutter fix (dynamic tcp:27184 reverse + Android input queue clear), ddagrab + AMF / cross-adapter NVENC, Android 5-second auto-exit, NVIDIA Control Panel explanation, and MITNC-1.0 license.

- Repository: DroidExtend (`rust-rewrite`), baseline 3.2.2 (vc82) → target 3.3.0 (vc84), APP_DATE=2026-12-22
- Archive generated: 2026-12-21 19:32 UTC
- Payload files: 195 (22,322,922 bytes)
- Deterministic ZIP: `dist/Stage17-Evidence-and-Release.zip` (payload + `EVIDENCE-INDEX.md`, `SUMMARY.md`, `INVENTORY.txt`, `MANIFEST.sha256`)

## Final artifacts (release snapshot)

| Artifact | Size (bytes) | SHA-256 |
| --- | ---: | --- |
| `dist/dx-app-3.3.0.exe` | 5,668,352 | `219a782a61cefd238fcfc992d5925ee62ba1d0449a99051d190c428ffb71187b` |
| `dist/DroidExtend.apk` (vc84 / 3.3.0) | 162,083 | `d34c8763cf354c1fc1dfe9d6c14d6814167a7a502813ea79d31bb3c2ecf4907c` |
| `dist/DroidExtend-Setup-3.3.0.exe` | 28,378,688 | `430cbc9427981d62232c518b5b3a87ce21addfabb7c25cbd156e42bc54b4464a` |
| `dist/notes-3.3.0.release.md` (release-time) | 29,826 | `ba0e35521898fa7f1bc2a15a0d7ccf5be3add373b35be607d31a30ba0d80bd41` |
| `docs/STAGE17_ACCEPTANCE_REPORT.md` | 29,194 | `eab22738033003a20f7af803e5a84a331c520eb3832381829ff99c7dbc08f09f` |
| `docs/STAGE17_ACCEPTANCE_REPORT.en.md` | 31,359 | `187590a69b95e04ff424c66ffa86659807a0bdb705e4f19f23e43037a0fc76fb` |

## Verification at a glance

- User feedback: m76131 (four items: main-window metrics/capture GPU, capture GPU switching, touch-off ~1 s stutter, NVIDIA Control Panel) + m77937 (three follow-ups: AMD iGPU + AMF no picture, main-window capture GPU not following, Android auto-exit) + m79020 (license → MITNC-1.0).
- Gates (`gates/`): fmt exit 0, clippy exit 0, workspace tests 39 suites / 1492 passed / 0 failed / 4 ignored, `verify-version` PASS (3.3.0, versionCode 84, 24 literals), `DX_SYSTEM_LANG=en` `stage7_cli` 28 passed; re-run at 03:11 after the MITNC-1.0 change and passed (`gates/gates-license.log`).
- Real-device feature probe (`verify/`): `verify_330b.py` 46/46 PASS on exe `fcdebe87…` + APK vc83 — A automatic/NVIDIA native metrics + capture GPU + 0 behind; B explicit AMD skips native and renders via ddagrab; C UI dropdown persisted, touch toggle adds/removes 27184, keep-link keeps only 27183, no replay, 0 behind.
- Full mirror e2e (`e2e/`): 163/163 PASS on exe `fcdebe87…` + APK vc83 (mirror60 47, mirror30 24, mirror120 24, auto 26, ui 20, minor1 22).
- 17b real-device measurement (`quick17b/`): exe `C89D4D64…` + APK vc84, `capture_gpu=1|AMD Radeon(TM) 610M` + `encoder=hevc_amf` + mirror 60 → ddagrab captures 2560x1600@60, AMF encodes, first frame rendered, 521 frames dropped 0; main window shows capture GPU before/while streaming and live metrics (`采集 61 fps / 发送 6.4 Mbps / 手机 60 fps / 上屏 21 ms`).
- Android auto-exit (`autoexit/`): T1 5.41 s / 5.43 s from host stop to the phone app leaving the foreground; setting on by default, can be disabled, never fires if never connected.
- User confirmation: m78702 confirmed on device (「实测正常了 不要再测试了」); m78913 approved direct release; m79229 chose publish now.
- License: MITNC-1.0 (MIT + NO CLAUDE, SPDX `LicenseRef-MITNC-1.0`; source-available, not OSI open source; Anthropic, PBC and affiliates excluded); third-party licenses preserved; APK/exe/Setup rebuilt after the change.

## Boundaries (honest record)

- No independent verifier was dispatched; testing was stopped and the release published directly at the user request (m78702 / m78913).
- 40-minute GUI stability was not rerun (carries forward the stage 13 early-ended record; no PASS claim).
- 17b did not rerun full e2e or `verify_330b`; those passed on the pre-17b exe `fcdebe87…` + APK vc83.
- The final exe `219a782a…` / APK `d34c8763…` / Setup `430cbc94…` differ from the device-tested `C89D4D64…` + APK `e8254f4d…` only in finalized text, APP_DATE, two equivalent code spellings and the MITNC-1.0 license change; they were not re-tested on device.

## Contents by group

### 验收报告 (2 files, 60,553 bytes)

- `docs/STAGE17_ACCEPTANCE_REPORT.en.md`
- `docs/STAGE17_ACCEPTANCE_REPORT.md`

### 发布说明（notes） (1 files, 29,826 bytes)

- `dist/notes-3.3.0.release.md`

### 证据顶层 (1 files, 25,821 bytes)

- `docs/evidence/stage17/MANIFEST.sha256`

## Notes

- `release/PRE-RELEASE-NOTE.md` records the release-time snapshot; `release-record.md`, GitHub Release/CI API snapshots and CI logs are added after publication in `docs/evidence/stage17/release/` and are not part of the ZIP.
- `dist/` notes/reports and the ZIP are release-time snapshots and are not rewritten after release; docs copies are backfilled with §5.2 and release facts.
