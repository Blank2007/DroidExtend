# Stage 11 Evidence Summary — DroidExtend 3.0.1

生成：2026-12-19 17:48（DX_STAGE11_NOW）；仓库 HEAD `9b92e4f`（分支 rust-rewrite，阶段 11 改动未提交）；目标版本 3.0.1（稳定小版本，versionCode 77）。

归档载荷 217 个文件、23,810,329 字节（不含 MANIFEST 与生成时自计的 INVENTORY）；生成文件 SUMMARY.md/EVIDENCE-INDEX.md/INVENTORY.txt 一并入包。

| 分组 | 文件数 | 字节 |
|---|---|---|
| build: 产物/APK 对比/构建日志 | 11 | 62,305 |
| e2e: 3.0.1 真窗冒烟 | 31 | 1,249,039 |
| evidence 顶层: 索引/摘要/独立验证报告 | 1 | 40,706 |
| gates: 门禁日志（16:45–16:46 最终） | 9 | 212,489 |
| minor1: MINOR-1 真实注册表证据 | 11 | 315,595 |
| real-device/real-device: 首轮真机回归（13:34） | 10 | 577,354 |
| real-device/real-full: 真机多轮完整回归（6 阶段 163/163，summary.json、round-all-final.log） | 64 | 16,085,542 |
| real-device/real-mirror-fix: mirror 分辨率缺陷修复排查 | 12 | 2,525,572 |
| real-device/stability: 40 分钟 GUI 稳定性 | 16 | 555,864 |
| real-device/touch-probe: 触摸关闭/重开排查 | 9 | 176,174 |
| real-device/ui-probe: 设置页/复选框排查截图 | 14 | 625,616 |
| release: 发布记录（发布后回填 release-record.md） | 1 | 5,178 |
| scripts: 门禁与归档脚本 | 2 | 16,769 |
| 报告: 中文/英文验收报告 | 4 | 449,461 |
| 冻结源文件: xtask/gui/app.js/Cargo/ISS/CI/文档 | 21 | 880,252 |
| 发布说明: notes-3.0.1.release.md | 1 | 32,413 |

## 关键结论（2026-12-19 17:35 冻结）

- 最终门禁（16:45–16:46，`gates/exitcodes.txt` 5 项 exit=0）：fmt 0 B；clippy 216 B；cargo test 31 段 1,367 passed（95,241 B）；xtask check 39 suites 1,367 passed（99,476 B）；verify-version 65 B（3.0.1，vc77，24 处版本字面量）。
- 最终产物（16:44 `cargo xtask build all`，`build/artifact-check.txt`）：Setup 28,167,575 B `813D3ED0…8F41`；dx-app 4,889,600 B `EC40D388…E19D`；APK 157,987 B `16E12E67…D969`；idsig 5,638 B `A4418C57…ABF8`；notes 32,413 B `1F9ED244…FD9E`（17:27:55，134 行）。
- APK 与 3.0.0 `classes.dex` 字节一致；APK 副本重建同 SHA-256（验证员 13:23 副本证据）。
- 独立验证员 17:34 最终定稿 `verifier-report.md`（40,706 B，230 行，`8AEEAB04…399A`）：PASS（本地可验证范围，带边界），BLOCKER 0 / MAJOR 0；MINOR-1/2/3/4、GAP-1/3/4、UNVERIFIED-2 关闭；MINOR-5（发布前 docs/dist/索引/ZIP 刷新）由本次重建关闭；GAP-2、GAP-5、UNVERIFIED-1/3/4 开放（发布后回填）。验证员 14:14 独立门禁跑在最终 gui.rs（`CF0C2152…`），16:09 app.js 修复后的全门禁由 lead 16:45–16:46 复跑、验证员核对归档日志；未独立重建最终 Setup/最终 exe。
- 真机多轮完整回归 `real-device/real-full/`：6 阶段 163/163 通过（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22）。
- 40 分钟 GUI 稳定性 `real-device/stability/`（16 文件，555,864 B）：**PASS**——16:44:40 启动（16:44:41 窗口出现）、17:24:44 结束，2403.8 s；80/80 采样窗口存活/可响应，0 崩溃/无响应；RSS 26.44→27.19 MB（Δ +0.75 MB，峰 27.38，均 26.97）；CPU 均 0.86%（总 20.42 s）；交互 7/7，截图 8/8 非空白；`WM_CLOSE` exit 0 / 0.2 s、无残留、无运行时错误行；GAP-3 关闭。
- 发布：发布前快照；release commit/tag/URL、6 资产 SHA-256 与 CI 结论待发布后回填 docs 报告 §5.2 与 `release/release-record.md`。
