# Stage 10 release evidence — pre-release facts and flow (pending release)

本目录用于归档 `v3.0.0` 正式发布后产生的事实。截至 2026-12-19 07:33（报告定稿时）**`v3.0.0` 尚未发布**；下文“发布时已知事实”为发布前盘面核对值，“待发布后回填”各项由 `tools/release.py` / 发布流程生成后补入本文件与 `EVIDENCE-INDEX.md`，**不改写已上传的 ZIP 与发布时的报告副本**。

## 1. 发布时已知事实（2026-12-19 07:29–07:33 核对）

| 项 | 值 |
| --- | --- |
| 分支 / HEAD | `rust-rewrite` / `26d8cf6`（`Merge stage10-release`）；功能提交 `d35fb54`；3.0.0 版本 bump 与文档/证据在工作树未提交 |
| 版本 | `3.0.0`（`host/version.py`、`rust/Cargo.toml`、`AndroidManifest.xml` `versionCode 76` / `versionName 3.0.0`、`dx-core` version、`DroidExtend.iss` `AppVer`）；`cargo xtask verify-version` = `PASS (3.0.0, versionCode 76, 25 literals checked)` |
| `dist/dx-app-3.0.0.exe` | 4,880,896 B，SHA-256 `c384a02360055bb53185f2006e58be9f91fe3c71fc7a5a59c652c92ca322db77`，`--version` = `DroidExtend 3.0.0 (stage 7: gui-app-integration)` |
| `dist/DroidExtend-Setup-3.0.0.exe` | 28,161,677 B，SHA-256 `e659456fa46aedcfd649254c9f85f7b88aae2aea03e53c4f3b12a14712ea8c5f`，mtime 07:13:43（MAJOR-1 修复后重建） |
| `dist/DroidExtend.apk` | 162,083 B，SHA-256 `40ae4e42fb5c86485bf5b3efd3705542fb9a148d32227145e096800f8938fc1d`（versionCode 76 / 3.0.0） |
| `dist/notes-3.0.0.release.md` | 18,995 B，107 行，mtime 07:41:36，SHA-256 `a0b6ed7377f7967c7ed1101a1a12affb2bdfb1ffa629d49e098bbae072570cc1`（终稿，0 占位符；07:41 lead 将 5/5 修正为 80 samples/7/7 交互） |
| 验收报告副本 | `dist/Stage10-AcceptanceReport-zh.md`、`dist/Stage10-AcceptanceReport-en.md`（发布前定稿副本） |
| 证据归档 | `docs/evidence/stage10/`（`gates/`、`upgrade-fixture/`、`smoke/`、`stability/`、`verifier-report.md`、`release/`、`scripts/`、`EVIDENCE-INDEX.md`）；`dist/Stage10-Evidence-and-Release.zip` |
| 第三方组件许可 | `第三方组件许可.txt` 8 节 / 249 行 / 14,074 B |
| 验证结论 | 独立 verifier：PASS（限定边界），无未关闭 BLOCKER/MAJOR；MAJOR-1 关闭；MINOR-1 开放（已知限制）；UNVERIFIED-1/2/3 见验收报告 §6 |

## 2. 待发布后回填（由 release.py / 发布流程产生）

- 发布 commit（`rust-rewrite` 最终提交）与 tag `v3.0.0`
- GitHub Release URL、标题、Release 说明正文（`dist/notes-3.0.0.release.md` 内容，18,995 B / `a0b6ed7377f7967c7ed1101a1a12affb2bdfb1ffa629d49e098bbae072570cc1`）
- 资产校验表：6 项资产（Setup、dx-app、APK、notes、两份验收报告或 ZIP，以 `release.py` 实际上传为准）的逐项大小与 SHA-256
- latest 切换结果（`v3.0.0` 为 latest；`v2.4.9` 保留但不再 latest）
- GitHub Actions（`ci.yml`、`rust.yml`）运行链接与结果
- `auto_release.py` 实际执行输出 / `auto-release-3.0.0.json`（若产生）

## 3. 发布与回填流程

1. 发布前确认 `dist/` 资产与上表一致（`Get-FileHash -Algorithm SHA256`），两份验收报告副本为最终版。
2. 运行 `python tools/release.py`（按 lead 指定参数与 `--prerelease` 策略）创建 tag、GitHub Release 并上传资产；`release.py` 生成资产校验表/发布记录。
3. 发布后：将发布记录/资产校验表/CI 链接写入本目录（如 `release-record.md`），不要改写已上传的 ZIP 与 `dist/` 发布时报告副本。
4. 回填 `docs/阶段10-3.0.0正式版与Python移除.md` §8.3 与英文版对应章节（发布后回填项），并同步更新 `EVIDENCE-INDEX.md`（重新运行 `scripts/gen_index.py`）；如需新归档包，按新文件名另出，不覆盖已上传 ZIP。
