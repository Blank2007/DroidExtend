# Stage 12 Evidence Summary — DroidExtend 3.0.2

生成：2026-12-19（DX_STAGE12_NOW）；仓库 HEAD `893f2e9`（分支 rust-rewrite，阶段 12 改动未提交）；目标版本 3.0.2（热修正式版，versionCode 78）。

归档载荷 90 个文件、3,178,059 字节（不含 MANIFEST 与生成时自计的 INVENTORY）；生成文件 SUMMARY.md/EVIDENCE-INDEX.md/INVENTORY.txt 一并入包。

| 分组 | 文件数 | 字节 |
|---|---|---|
| build: 产物哈希/APK 可复现/构建日志 | 7 | 23,419 |
| evidence 顶层: 索引/摘要/复核报告 | 1 | 14,919 |
| gates: 门禁日志（20:26–20:28 首跑与 20:48 冻结后复跑） | 11 | 316,571 |
| probe: 安装器 /DIR 盘符根低权限探针（6 场景 + 19 路径规则） | 17 | 48,209 |
| release: 发布记录（发布后回填 release-record.md） | 1 | 4,188 |
| scripts: 归档脚本 | 1 | 13,797 |
| upgrade: 19:58 早期构建真实 2.4.9→3.0.2 升级与冒烟 | 11 | 180,300 |
| upgrade-final: 最终冻结 Setup 真实 2.4.9→3.0.2 升级与冒烟 | 16 | 202,352 |
| 报告: 中文/英文验收报告 | 4 | 340,467 |
| 冻结源文件: xtask/Cargo/ISS/CI/ADR/README/日志/许可 | 20 | 2,008,880 |
| 发布说明: notes-3.0.2.release.md | 1 | 24,957 |

## 关键结论（2026-12-19 20:48 冻结，发布前）

- 缺陷：2.4.9 应用内更新到 3.0.1 报 InvalidPath（`/DIR=D:\`；2.4.2-beta2 起 WebUI 版 `dirname(HOST)` 得盘符根）。修复：`tools/installer/DroidExtend.iss` `[Code] InitializeWizard` 容错并回退旧安装目录/默认目录（ADR-014）。
- 门禁（20:26–20:28 首跑、20:48 冻结后复跑，`gates/exitcodes.txt` 6 项 exit=0）：fmt 0 B；clippy 72 B；cargo test 31 套件 1,371 passed；xtask check 39 suites 1,371 passed；verify-version 65 B（3.0.2，vc78，24 字面量）；en-locale 通过。
- 冻结构建（20:37:17，`build/build-all-final.txt`）：`cargo xtask build all` → Setup 28,164,666 B `6e5b974f…4943`、APK 157,987 B `e7f0adda…61f3`（vc78/3.0.2，clean copy 重建同 SHA）、dx-app 4,889,600 B `1e177f74…04a7`（--version 3.0.2）。
- 探针（`probe/`，低权限独立 AppId）：旧 ISS `/VERYSILENT /DIR=D:\` exit 1（`You must enter a full path with drive letter`）；热修 `/DIR=D:\` 有旧注册表 → 旧路径 exit 0、无旧注册表 → 默认 per-user 目录 exit 0；合法 `/DIR=` 两种 ISS 均 exit 0；19/19 路径规则一致。
- 真实升级（`upgrade/`、`upgrade-final/`）：19:58 早期构建 20.28 s exit 0；20:40:39–20:40:43 最终冻结 Setup 6.12 s exit 0（用户点 UAC）——`Ignoring unusable /DIR value "D:\"; installing to "D:\DroidExtend" instead.`、`Installation process succeeded.`；`_internal` 删除、文件 153→35、settings.json 一致、`unins000.dat` 533,399→17,961 B；升级后冒烟 9/9 PASS。
- 复核：`verifier-report.md`（lead 复核，非第三方独立；14,919 B / `26934d5c…`）PASS（带边界），BLOCKER 0 / MAJOR 0；GAP 2（真实 UAC 由用户点击、冻结 Setup 内 README 为 20:34 快照）、UNVERIFIED 3。
- 发布：发布前快照；release commit/tag/URL、6 资产 SHA256 与 CI 结论发布后回填 docs 报告 §5.2、`release/release-record.md` 与开发日志 §78，不重写本 ZIP。
