# 阶段9证据索引 / Stage 9 Evidence Index

- 生成时间 / Generated: 2026-12-19 06:18:58 +08:00 by `scripts/build_stage9_archive.py`（可重跑；原子替换 .tmp）
- 仓库/分支/HEAD：`D:\dsh projects\droid-extend`；`rust-rewrite`；`8b7fbda`（2026-12-19 06:14:36 Merge branch stage9-packaging into rust-rewrite）
- 证据范围：`docs/evidence/stage9/`（本索引除外）共 **18 个文件 / 244,889 B**（原始证据 16 个 + 本步骤新增 `release/README.md`、`scripts/build_stage9_archive.py`、`EVIDENCE-INDEX.md`）。
- 结论摘要：独立复验 `verifier-report.md` — **24,123 B**，SHA-256 `88c9be011bc57d9632e73d645d1c0db35596d44723e568f31f272721780e7bee`，结论 **PASS（本地可验证范围，带边界；无未关闭 BLOCKER/MAJOR）**；`lead-addendum.md` — 5,054 B，SHA-256 `1cacb430eb0a8b0bc0faec0bc57638ee5195fc5a36c009c3312bc9c316049a1f`（对账 verifier MINOR/OBS，verifier 报告原文未改）。
- 阶段9主题：xtask 构建与升级链（verify-version / hash / build-info / build / release / check）、安装器数据保留策略与 /DELETEUSERDATA、android/build.py keystore 保护、tools/toolchain.lock.json、CI rust.yml 版本与打包校验。

## 1. 关联报告 / Acceptance reports

- `docs/阶段9-构建与升级链.md`（45,524 B，SHA-256 `4bb7a2adf17baecfed5454a38e8f23b10ea122653a36fe7bd00af1288a2ef1c8`）；dist 副本 `dist/Stage9-AcceptanceReport-zh.md`
- `docs/STAGE9_BUILD_AND_UPGRADE.en.md`（45,248 B，SHA-256 `99dceb1dfe02fc1093c37a6bc1672766205f141b45849163db866962765ae791`）；dist 副本 `dist/Stage9-AcceptanceReport-en.md`

## 2. 文件清单 / Files (all under docs/evidence/stage9/)

| 文件 / File | 字节 / Bytes | SHA-256 |
| --- | ---: | --- |
| [build-info.json](build-info.json) | 399 | `5eabc5f8e147a13dcfa161b59bf6e046ceecd65423f21c602f208d8efed4aa50` |
| [iscc-compile.txt](iscc-compile.txt) | 772 | `e0da9591b13efb9c9e36d1f9a6fec9a3c3e8b731c0f772bafcb94891a42dfe25` |
| [lead-addendum.md](lead-addendum.md) | 5,054 | `1cacb430eb0a8b0bc0faec0bc57638ee5195fc5a36c009c3312bc9c316049a1f` |
| [python-tests.txt](python-tests.txt) | 5,162 | `81dd60aa54ea734ab40371809b8777296232ac4a1da6b1c28b6bea0bf6298edf` |
| [release/README.md](release/README.md) | 4,032 | `f942b5aa51a75565321280c9ebf79da0c7e2f45f5d1d40200e7407151c18cac5` |
| [report.md](report.md) | 8,063 | `16e744ea6fc7610f0cc14d8df7bdd5b15aa4ca81795b1b154af301d9781ec34a` |
| [scripts/build_stage9_archive.py](scripts/build_stage9_archive.py) | 7,826 | `a8a017b46d591bf8e2e57bcb5fc6162b66583791df3bbcbad3195b925f68b5fe` |
| [verifier-report.md](verifier-report.md) | 24,123 | `88c9be011bc57d9632e73d645d1c0db35596d44723e568f31f272721780e7bee` |
| [xtask-build-dry-run.txt](xtask-build-dry-run.txt) | 3,214 | `a1531004699987f7d4df75b4894cc0d790a7ff53a623b0fdfdd3a32f88bfa772` |
| [xtask-build-info.txt](xtask-build-info.txt) | 120 | `7108420a2e48ac9a47708c2b7f235a061e8ed6bdc90f888cd3988da2077271b7` |
| [xtask-check-full.txt](xtask-check-full.txt) | 177,682 | `113437504487e316d3d6dd722cf47b4c080958bf35568c23be6978228ae6a88f` |
| [xtask-clippy.txt](xtask-clippy.txt) | 838 | `258d4faca1d299f94ce5825d28fb6ae7a0ef6cccb0d0abc36c3f3747841879ce` |
| [xtask-fmt.txt](xtask-fmt.txt) | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| [xtask-hash.txt](xtask-hash.txt) | 336 | `7114fe6eb458d3eab61bb2befb1869f907aaa531492d3dbcbcf7d68fde31dc7a` |
| [xtask-release-dry-run.txt](xtask-release-dry-run.txt) | 1,286 | `f864dc3f7b91373236e1e86b5b29047e10e5bcae04bb6d8ce763fce3d66ba999` |
| [xtask-tests.txt](xtask-tests.txt) | 5,240 | `b00080e1ce5d532b574d74383750b6b4d7baf308722fd072e9d9e2236a338f9b` |
| [xtask-verify-version.txt](xtask-verify-version.txt) | 86 | `31d6a68fbd78c5afaa1a7a43b6d07fa04aeb85d524a46556d040775a795b8a66` |
| [xtask-version.txt](xtask-version.txt) | 656 | `2571696177c8a314204ee15d4dd635872aac44fd86562e5a3d6dd788d53281d2` |

## 3. 归档包 / Evidence archive

- 归档文件名：`dist/Stage9-Evidence-and-Packaging.zip`（位于仓库 `dist/`）；不包含 dx-app exe / 安装包 / APK（作为独立发布资产由 auto_release 生成）。
- 打包范围：`docs/evidence/stage9/**` 全部（含本索引、verifier-report.md、lead-addendum.md、report.md、原始 16 文件、release/README.md、scripts/）；`docs/阶段9-构建与升级链.md` 与 `docs/STAGE9_BUILD_AND_UPGRADE.en.md`；`rust/**` 源码（排除 target/、__pycache__、tmp）；`tools/installer/**`；`tools/toolchain.lock.json`、`tools/release.py`、`tools/auto_release.py`、`android/build.py`；`tests/test_stage9_packaging.py`；`.github/workflows/ci.yml`、`.github/workflows/rust.yml`；根目录 `MANIFEST.sha256`（逐文件 SHA-256）。
- 打包后清单与校验：见 MANIFEST.sha256（除 MANIFEST 自身外全部条目）；zip 自身大小/SHA-256 为自引用，打包后追加在磁盘本文件末尾「归档后记录」（不改变 zip 内嵌索引的其余内容）。

## 归档后记录 / Post-build record

- 最终归档：`dist/Stage9-Evidence-and-Packaging.zip` — 1,016,702 B，SHA-256 `5fdf692c061454ecc006cc50ff1fccd08e7cb94ec28e5fce4695fb34e0c9e9ba`，177 个条目（176 个文件 + MANIFEST.sha256；MANIFEST 176 条、逐条回验 mismatch=0；testzip=None）。
- 说明：zip 内嵌的 EVIDENCE-INDEX.md 为打包前版本（不含本行）；磁盘本索引在打包后追加此行。
