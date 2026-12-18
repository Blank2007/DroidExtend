# 阶段 9 发布记录（release/）— v3.0.0-beta.10 待发布，占位待回填

- 记录时间：2026-12-19 06:18 (+08:00)；状态：beta.10 尚未发布（`dist/auto-release-3.0.0-beta.10.json` 尚未出现）。
- 目标版本：`v3.0.0-beta.10`（预发布；`latest` 应保持 `v2.4.9`）；发布提交/标签由 `tools/release.py` + `auto_release` 生成（`~06:33` 启动，资产上传约 `06:38`）。
- 待发布后回填：tag/release commit/URL/checked_at/prerelease/latest、`auto-release-3.0.0-beta.10.json`、各资产大小与 SHA-256、CI run 与 `github-actions-rust-ci-<sha7>.json`、发布后独立核对。本文件位于归档 zip 内，发布后回填时以最新磁盘文件为准（如与 zip 内版本不同属预期）。

## 发布资产表（发布后回填）

| 资产 | 生成方式 | 大小 | SHA-256 | 状态 |
|---|---|---:|---|---|
| `DroidExtend-Setup-3.0.0-beta.10.exe` | auto_release | 待回填 | 待回填 | 待发布（`dist/` 构建中产物不作为最终事实） |
| `DroidExtend.apk` | auto_release | 待回填 | 待回填 | 待发布 |
| `dx-app-3.0.0-beta.10.exe` | auto_release | 待回填 | 待回填 | 待发布 |
| `Stage9-AcceptanceReport-zh.md` | 本步骤（复制 `docs/阶段9-构建与升级链.md`） | 45,524 | `4bb7a2adf17baecfed5454a38e8f23b10ea122653a36fe7bd00af1288a2ef1c8` | 已生成并核对（与源一致） |
| `Stage9-AcceptanceReport-en.md` | 本步骤（复制 `docs/STAGE9_BUILD_AND_UPGRADE.en.md`） | 45,248 | `99dceb1dfe02fc1093c37a6bc1672766205f141b45849163db866962765ae791` | 已生成并核对（与源一致） |
| `Stage9-Evidence-and-Packaging.zip` | 本步骤（`docs/evidence/stage9/scripts/build_stage9_archive.py`） | 见 `EVIDENCE-INDEX.md` §归档后记录 | 见 `EVIDENCE-INDEX.md` §归档后记录 | 已生成并核对（自引用：zip 内本 README 记录为占位） |
| 验收报告/zip 发布后副本（如有） | auto_release 上传 | 待回填 | 待回填 | 待发布 |

## 已生成的本步骤产物（06:18 快照）

- `dist/Stage9-AcceptanceReport-zh.md` 与 `dist/Stage9-AcceptanceReport-en.md`：复制自 docs 报告，SHA-256 与源一致（见 `EVIDENCE-INDEX.md` §1 与交付回报）。
- `dist/Stage9-Evidence-and-Packaging.zip`：包含 `docs/evidence/stage9/**`、中英报告、`rust/**`（排除 target/、__pycache__、tmp）、`tools/installer/**`、`tools/toolchain.lock.json`、`tools/release.py`、`tools/auto_release.py`、`android/build.py`、`tests/test_stage9_packaging.py`、`.github/workflows/{ci.yml,rust.yml}` 与 `MANIFEST.sha256`；不含 dx-app exe / 安装包 / APK。
- `docs/evidence/stage9/EVIDENCE-INDEX.md`：全部证据文件清单/哈希、verifier（24,123 B，PASS，`88c9be01…7bee`）、lead-addendum、归档包说明及归档后记录。

## 发布事实占位（禁止编造，发布后按实际值回填）

| 项 | 值 |
|---|---|
| tag | 待回填（`v3.0.0-beta.10`） |
| release commit (target_commitish) | 待回填（`[[RELEASE_COMMIT]]`） |
| Release URL | 待回填（`https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.10`） |
| checked_at / prerelease / latest / warning_lines | 待回填 |
| `release/auto-release-3.0.0-beta.10.json` | 待回填（发布后从 `dist/` 复制） |
| `release/build-facts.json` | 待回填（如产出） |
| CI (`rust.yml`) run id / conclusion / URL | 待回填（归档 `release/github-actions-rust-ci-<sha7>.json`） |
| 发布后独立核对 | 待回填（`release/post-release-verification.md`，如有） |

## 回填方法（参考阶段 6/7/8）
- 发布完成后读取 `dist/auto-release-3.0.0-beta.10.json`，复制到 `release/auto-release-3.0.0-beta.10.json` 并据实填写上表；
- 轮询 `rust.yml`（按发布提交 SHA）写 `release/github-actions-rust-ci-<sha7>.json`；
- 如 verifier 提供发布后核对则写 `release/post-release-verification.md`；
- 重跑 `python docs/evidence/stage9/scripts/build_stage9_archive.py` 更新索引、归档包（如需要）并核对 MANIFEST。
