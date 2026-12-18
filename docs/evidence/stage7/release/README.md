# 阶段 7 发布事实（release/）— 占位，待 v3.0.0-beta.8 发布后回填

- 记录时间：2026-12-19 05:26 (+08:00)（此时 `dist/` 仅有 `notes-3.0.0-beta.8.release.md`，发布尚未发生）
- 目标版本：`v3.0.0-beta.8`（prerelease；`latest` 应保持 `v2.4.9`）
- 本目录当前仅本 README；发布完成后由 lead / stage7-release 回填下列 JSON 与核对记录，并更新 `EVIDENCE-INDEX.md` §发布事实。

## 待回填清单（禁止编造，发布后按实际值填写）

| 项 | 字段 | 当前状态 |
|---|---|---|
| 发布提交 | `tag` / `release_commit`（完整 40 位 SHA） | 待回填 |
| tag / release URL | GitHub release URL、发布时间、prerelease 标志、`latest` 对比 | 待回填 |
| 资产 | `dx-app-3.0.0-beta.8.exe` 大小/SHA-256 | 待回填 |
| 资产 | `DroidExtend-Setup-3.0.0-beta.8.exe` 大小/SHA-256 | 待回填 |
| 资产 | `DroidExtend-3.0.0-beta.8.apk` 大小/SHA-256 | 待回填 |
| 资产 | 中英验收报告（`Stage7-AcceptanceReport-zh.md` / `-en.md`）大小/SHA-256 | 待回填 |
| 资产 | 证据 zip（`Stage7-Evidence-and-Rust-GUI.zip` 等实际名称）大小/SHA-256 | 待回填 |
| `auto_release` 记录 | `dist/auto-release-3.0.0-beta.8.json`（记录/复制到 `release/auto-release-3.0.0-beta.8.json`） | 待回填 |
| 构建事实 | `release/build-facts.json`（built_at、files、debug_dx_app{size,sha256,mtime}、version 输出、Cargo.lock、release_sha256） | 待回填 |
| CI | `Rust CI` run id / conclusion / URL，归档 `release/github-actions-rust-ci-<sha7>.json` | 待回填 |
| 冻结 debug 候选 | `dx-app.exe` 8,319,488 B，mtime 2026-12-19 04:57:29，SHA-256 `86F667134504E79D0258CB495F0594A70B176E6A0558F6160C1C4300E4BBB56C`（冻结事实，已核对） | 已知 |

## 回填方法（参考阶段 6）
- 发布完成后查询 GitHub API 获取 release/tag/资产清单与 SHA-256，写入 `release/auto-release-3.0.0-beta.8.json` 及 `release/build-facts.json`；
- 轮询 `rust.yml`（按发布提交 SHA）写入 `release/github-actions-rust-ci-<sha7>.json`；
- 发布后独立核对写入 `release/post-release-verification.md`（若 verifier 提供）；
- 最后重新生成 `docs/evidence/stage7/EVIDENCE-INDEX.md` 并更新本 README 状态表。
