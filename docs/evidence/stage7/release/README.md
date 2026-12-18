# 阶段 7 发布事实（release/）— v3.0.0-beta.8 已发布并回填

- 回填时间：2026-12-19 05:54 (+08:00)
- 事实来源：`dist/auto-release-3.0.0-beta.8.json`（1,313 B，SHA-256 `67708d71e20c458847b5f8433deaafccf08e1d94218a1645872eb4e745779a2b`），已原样复制到本目录 `release/auto-release-3.0.0-beta.8.json`
- 目标/已发布版本：`v3.0.0-beta.8`（预发布；`latest` 保持 `v2.4.9`）

## 发布事实（回填）

| 项 | 值 |
|---|---|
| tag | `v3.0.0-beta.8` |
| 发布提交（target_commitish） | `e54ee78a7276ac24752dff7ab61fde9c4ce737c4`（3.0.0-beta.8 —— 阶段 7 GUI 与应用集成（预发布），2026-12-19 05:50:39 +08:00） |
| Release URL | https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.8 |
| checked_at | `2026-12-19T05:51:26+08:00` |
| prerelease | `true` |
| latest | `v2.4.9` |
| warning_lines | `3` |
| 发布后主线 HEAD | `14fe09d`（2026-12-19 05:51:52 Merge branch stage8-android into rust-rewrite） |

### 资产（6 项，大小与 SHA-256 来自 auto-release 记录）

| 资产名 | 字节 | SHA-256 |
|---|---:|---|
| `DroidExtend-Setup-3.0.0-beta.8.exe` | 41,532,312 | `874d9217a3385e2a5600f16bd948729045e253f0536a1bda3dfde28b013a66aa` |
| `DroidExtend.apk` | 153,891 | `9c4968a87885b75f8090e6d28d79c581dae58abfdcf6932816b280ac99e129d1` |
| `Stage7-AcceptanceReport-zh.md` | 52,673 | `af7b6b6971b0a8291d52754817c4fa575d68175762506f9fb03fd218b201995c` |
| `Stage7-AcceptanceReport-en.md` | 46,193 | `54aac19284d95488d0b916973abc9c09ff26e6cea4294fcd5a263a06c3c03635` |
| `Stage7-Evidence-and-Rust-GUI.zip` | 6,007,003 | `b00a14045719b910e95b28af915c2ed98aa3b856d7f6869b59a0f43fc34f1403` |
| `dx-app-3.0.0-beta.8.exe` | 4,876,288 | `d18f5929ff378042e0cc2afa89fbfe4e81ac1318b7984874a36a4c84f7b2cf52` |

说明：APK 资产名为 `DroidExtend.apk`（非带版本号文件名）。

## 归档状态

| 项 | 状态 |
|---|---|
| `release/auto-release-3.0.0-beta.8.json` | 已归档（1,313 B，SHA-256 `67708d71e20c458847b5f8433deaafccf08e1d94218a1645872eb4e745779a2b`） |
| `release/build-facts.json` | 待回填（本次未产出） |
| `release/github-actions-rust-ci-<sha7>.json` | 待回填（本次未归档） |
| `release/post-release-verification.md` | 待回填（如有） |
| 冻结 debug 候选 | `D:\probe_test\stage7\dx-app-gui\dx-app.exe`，8,319,488 B，mtime 2026-12-19 04:57:29 (+08)，SHA-256 `86F667134504E79D0258CB495F0594A70B176E6A0558F6160C1C4300E4BBB56C`（冻结事实，已核对） |

注：发布后主线并入阶段 8（Android 触摸认证与滚动归一化，提交 `26f228d`，经合并提交 `14fe09d`）；阶段 8 证据见 `docs/evidence/stage8/`，未随 beta.8 单独发版。
