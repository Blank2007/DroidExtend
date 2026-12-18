# 阶段 9 发布记录（release/）— v3.0.0-beta.10 已发布并回填

- 状态：**已发布**（预发布 prerelease；`latest` 保持 `v2.4.9`）。发布事实核对时间：2026-12-19T06:28:51+08:00；本 README 回填时间：2026-12-19 06:32 (+08:00)。
- 目标版本：`v3.0.0-beta.10`；发布提交 `7d2bd0388c939c32e6f78ed1c98dcddc2c90422d`（短 `7d2bd03`，提交标题「DroidExtend 3.0.0-beta.10 — 阶段 9：构建与升级链（预发布）」）；tag `v3.0.0-beta.10`；Release URL <https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.10>；`prerelease=true`；`warning_lines=3`；`latest=v2.4.9`。
- 元数据来源：`dist/auto-release-3.0.0-beta.10.json`（1,319 B，主树 `dist/`；本次回填未将其复制到 `release/`，也未改归档 zip 内的发布前占位版 README）。
- 说明：本文件位于发布时归档的 `Stage9-Evidence-and-Packaging.zip` 内（zip 内为发布前占位版）；发布后回填只更新磁盘上的 `docs/` 正文与本文件，不改写已发布资产、zip 与 evidence 原始文件。如与 zip 内版本不同属预期。

## 发布资产表（已回填，大小与 SHA-256 均与 GitHub API 核对一致）

| 资产 | 生成方式 | 大小 (B) | SHA-256 | 状态 |
| --- | --- | ---: | --- | --- |
| `DroidExtend-Setup-3.0.0-beta.10.exe` | auto_release | 41,548,413 | `f012243d0104015cdd0b872a370c27134d7bf9f3b395196a96c8159dbe46fe75` | 已发布并核对 |
| `DroidExtend.apk` | auto_release | 162,083 | `c481a0629d903febf05191ef053998e15efb89ae07cf6b2b014dfd1dadfdbcb2` | 已发布并核对 |
| `dx-app-3.0.0-beta.10.exe` | auto_release | 4,876,288 | `46c7bb7523e68df8aa24bb63705f092edb3faffcaa2891fe11b06479ab2e9956` | 已发布并核对 |
| `Stage9-AcceptanceReport-zh.md` | 本步骤（复制 `docs/阶段9-构建与升级链.md` 发布时版本） | 45,524 | `4bb7a2adf17baecfed5454a38e8f23b10ea122653a36fe7bd00af1288a2ef1c8` | 已发布并核对（发布时副本） |
| `Stage9-AcceptanceReport-en.md` | 本步骤（复制 `docs/STAGE9_BUILD_AND_UPGRADE.en.md` 发布时版本） | 45,248 | `99dceb1dfe02fc1093c37a6bc1672766205f141b45849163db866962765ae791` | 已发布并核对（发布时副本） |
| `Stage9-Evidence-and-Packaging.zip` | 本步骤（`docs/evidence/stage9/scripts/build_stage9_archive.py`） | 1,016,702 | `5fdf692c061454ecc006cc50ff1fccd08e7cb94ec28e5fce4695fb34e0c9e9ba` | 已发布并核对（zip 内本 README 为占位版） |

## 发布事实（已回填）

| 项 | 值 |
| --- | --- |
| tag | `v3.0.0-beta.10` |
| release commit (`target_commitish`) | `7d2bd0388c939c32e6f78ed1c98dcddc2c90422d`（短 `7d2bd03`） |
| Release URL | <https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.10> |
| checked_at / prerelease / latest / warning_lines | `2026-12-19T06:28:51+08:00` / `true` / `v2.4.9` / `3` |
| `release/auto-release-3.0.0-beta.10.json` | 未复制到 `release/`；来源为 `dist/auto-release-3.0.0-beta.10.json`（1,319 B） |
| `release/build-facts.json` | 未产出（阶段 9 未执行真实构建/安装） |
| CI (`rust.yml`) run id / conclusion / URL | 发布事实未包含 CI 结论，未宣称通过；`release/github-actions-rust-ci-<sha7>.json` 未归档，待 CI 完成后归档核对 |
| 发布后独立核对 | `release/post-release-verification.md` 未产出；本 README 即发布事实回填记录 |

## 已生成的本步骤产物（06:18 快照，历史）

- `dist/Stage9-AcceptanceReport-zh.md` 与 `dist/Stage9-AcceptanceReport-en.md`：复制自 docs 报告发布时版本，SHA-256 与源一致（见 `EVIDENCE-INDEX.md` §1 与交付回报）。
- `dist/Stage9-Evidence-and-Packaging.zip`：包含 `docs/evidence/stage9/**`、中英报告、`rust/**`（排除 target/、__pycache__、tmp）、`tools/installer/**`、`tools/toolchain.lock.json`、`tools/release.py`、`tools/auto_release.py`、`android/build.py`、`tests/test_stage9_packaging.py`、`.github/workflows/{ci.yml,rust.yml}` 与 `MANIFEST.sha256`；不含 dx-app exe / 安装包 / APK。
- `docs/evidence/stage9/EVIDENCE-INDEX.md`：全部证据文件清单/哈希、verifier（24,123 B，PASS，`88c9be01…7bee`）、lead-addendum、归档包说明及归档后记录。

## 回填方法（参考阶段 6/7/8）
- 发布完成后读取 `dist/auto-release-3.0.0-beta.10.json`，据实填写上表（本次已按该文件与 lead 提供的发布事实回填）；
- CI 完成后轮询 `rust.yml`（按发布提交 SHA）写 `release/github-actions-rust-ci-7d2bd03.json` 并更新上表；
- 如 verifier 提供发布后核对则写 `release/post-release-verification.md`；
- 重跑 `python docs/evidence/stage9/scripts/build_stage9_archive.py` 更新索引、归档包（如需要）并核对 MANIFEST（本次未重跑，已发布 zip 保持原样）。
