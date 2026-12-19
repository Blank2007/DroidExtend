# Stage 12 发布记录（3.0.2）

> 本目录为阶段 12（修复 2.4.9 应用内更新 InvalidPath 与 3.0.2 热修）的发布计划与记录。发布前版本的 `README.md` 随证据 ZIP 打包（发布时快照）；`release-record.md` 为发布后新增（不在 ZIP 快照内）。发布后的发布事实回填到 `release-record.md`（docs 工作树）、本文件 §3、阶段 12 报告 §5.2、README、ADR-014、开发日志 §78 / CHANGELOG §78，**不重写已发布的 ZIP 与 `dist/` 快照**。

## 1 版本与资产（发布前冻结）

- 版本：`3.0.2`（热修正式版，非预发布）；versionCode 78 / versionName 3.0.2；`STAGE` 常量仍为 7 / `gui-app-integration`（历史值）。
- 发布分支：`rust-rewrite`；基线 HEAD `893f2e9`，发布提交 `de34e9a`（阶段 12 改动在工作树，发布时由 `cargo xtask release` 提交）。
- 发布命令：

```text
cargo run --offline -p xtask -- release 3.0.2 --notes dist/notes-3.0.2.release.md --asset dist/dx-app-3.0.2.exe --asset dist/Stage12-AcceptanceReport-zh.md --asset dist/Stage12-AcceptanceReport-en.md --asset dist/Stage12-Evidence-and-Release.zip --branch rust-rewrite
```

环境：`GIT_EXE=D:\probe_test\git\cmd\git.exe`、`DX_UPLOAD_PROXY=http://127.0.0.1:7897`（仅上传/API 需要）；Setup 与 APK 为默认资产，不可再经 `--asset` 传入。

6 个资产中 4 个有冻结哈希（Setup 含 Inno 构建时间戳，不可字节复现，以 20:37:17 冻结包为准；APK 可字节复现）：

| 资产 | 字节 | SHA-256 | 说明 |
|---|---|---|---|
| `DroidExtend-Setup-3.0.2.exe` | 28,164,666 | `6e5b974fd0c3ce98cac620ec41a9433dba7d354a8c3b522a34e7c98c1cc14943` | 冻结 20:37:17；真实升级验证所用包 |
| `DroidExtend.apk` | 157,987 | `e7f0adda7ca33091568348f3150f5f0c6c353fe2c77c05ed5c65b20713c461f3` | versionCode 78 / 3.0.2；clean copy 重建同 SHA |
| `dx-app-3.0.2.exe` | 4,889,600 | `1e177f74e205aff89d8c79dd6fa97f04a1d4012f18419542f91f182a11e804a7` | 免安装宿主；`--version` = 3.0.2 |
| `Stage12-AcceptanceReport-zh.md` | 34,050 | `d15c968801dce92fca1c097a865e5d2d21b80ab31999fe23096213ac56cb77ea` | 中文验收报告（发布时快照） |
| `Stage12-AcceptanceReport-en.md` | 35,858 | `7a1779d53f52597564b4c68cb57120eb5af768c44bff640941866a2fba8c1415` | 英文验收报告（发布时快照） |
| `Stage12-Evidence-and-Release.zip` | 1,309,913 | `5b1d4686cfd5b7146055d97a475798f959ecedf21d7ea27126c2f19c3fb5266b` | 证据归档（发布时快照；94 条目、MANIFEST 93 项） |

发布说明：`dist/notes-3.0.2.release.md`（121 行，24,957 B，SHA-256 `823badd2abfb830bff02ca203bd40509f79860f9bcb45ced7f2419d241197a6b`；中英双语、无 beta 警告、无校验表标题，由 `release` 在正文末尾追加中文「### 校验」表）。

## 2 发布前检查

- 门禁 20:26–20:28 首跑、20:48 冻结后复跑：fmt、clippy、cargo test（31 套件 / 1,371 passed）、`cargo xtask check`（39 suites / 1,371 passed）、`verify-version`（3.0.2 / vc78 / 24 字面量）、`DX_SYSTEM_LANG=en` 全量测试全部退出 0（`docs/evidence/stage12/gates/`）。
- 冻结产物（20:37:17 `cargo xtask build all`）：见上表；APK clean copy 重建同 SHA；独立 `aapt2`/`apksigner`/exe `--version` 核对见 `build/`。
- 真实升级两次：19:58 早期构建（20.28 s exit 0）与 20:40 最终冻结 Setup（6.12 s exit 0，用户点 UAC）；升级后 `D:\DroidExtend` 为 3.0.2、`_internal` 已删、`settings.json` 一致、`unins000.dat` 旧日志已覆盖、冒烟 9/9（`upgrade/`、`upgrade-final/`）。
- 探针 6 场景与 19/19 路径规则（`probe/`）。
- 复核：`docs/evidence/stage12/verifier-report.md`（lead 复核，非第三方独立；14,919 B / `26934d5c…`），BLOCKER 0 / MAJOR 0，边界见报告 §6。
- 证据 ZIP 由 `scripts/build_stage12_archive.ps1` 生成（确定性：条目排序、1980-01-01 固定时间戳、MANIFEST.sha256）。

## 3 发布事实（已于发布后回填）

- 2026-12-19 21:52:35 +08 `cargo xtask release` 发布成功：Release [`v3.0.2`](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.2)，release id `489128311`，`prerelease=false`、`draft=false`，`published_at` `2026-12-19T13:52:35Z`；`latest=v3.0.2`。
- 发布提交 `de34e9aa68930fbea0579246f1c811a9a52967fa`（`de34e9a`，父 `893f2e9`）；annotated tag `v3.0.2`（本地对象 `dfa4e8a5…`、API 对象 `5df2c3c1…`）→ `de34e9a`；远端 `rust-rewrite` = `de34e9a`。
- 6 资产 API size/sha256 digest 与上表本地值一一一致；发布正文 21,275 字符，含自动追加的 6 资产「### 校验」表。
- `Rust CI` run [`50495409668`](https://github.com/Blank2007/DroidExtend/actions/runs/50495409668)（21:52:27–21:56:26 +08）在 `de34e9a` 上 **success**。
- 完整记录见 `docs/evidence/stage12/release/release-record.md`（发布后新增，不在 ZIP 快照内）；已发布的 `dist/` 与 ZIP 不改写。
