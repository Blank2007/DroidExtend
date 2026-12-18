# 阶段 7 证据索引（Stage 7 — Rust 原生 GUI / dx-shell 与应用集成）

- 生成时间：2026-12-19 05:54 (+08:00)（beta.8 发布事实回填后重生成）；由 stage6-release（归档）生成
- 仓库/分支/HEAD：`D:\dsh projects\droid-extend`；分支 `rust-rewrite`；HEAD `14fe09d`（2026-12-19 05:51:52 Merge branch stage8-android into rust-rewrite）；beta.8 发布提交 `e54ee78a7276ac24752dff7ab61fde9c4ce737c4`（父提交）
- 证据范围：`docs/evidence/stage7/`（本索引文件除外）共 **97 个文件 / 5,284,938 B**；其中 `gui/` 86 文件 / 5,049,142 B、`implementation.md`、`verifier-report.md`、`gates/` 7 文件 / 186,536 B、`release/` 2 文件 / 4,019 B
- 说明：与 05:30 的 s7merge 版索引相比，本主树索引按主树实际文件重算：`gui/logs/`（2 个日志）与 `gui/scripts/settings.json` 共 3 个文件在 `.gitignore`（`logs/`、`settings.json`）中被忽略，未进入主树提交（仍存在于 `D:/probe_test/droid-extend-s7merge/docs/evidence/stage7/`）；详见 §5B。`release/` 已纳入 beta.8 发布事实与回填后的 `README.md`。


## 1. 关键身份与冻结哈希

| 项 | 值 |
|---|---|
| 阶段 7 冻结 debug 候选 | `D:\probe_test\stage7\dx-app-gui\dx-app.exe`（debug），**8,319,488 B**，mtime 2026-12-19 04:57:29 (+08)，SHA-256 `86F667134504E79D0258CB495F0594A70B176E6A0558F6160C1C4300E4BBB56C`（05:27 对探针目录文件复核一致；`rust/target/debug/dx-app.exe` 为合并后重建，哈希不同，不是冻结候选） |
| 构建 | `cargo build -p dx-app --offline`（`CARGO_TARGET_DIR=D:\probe_test\stage7\s7rs-target`），含 dx-shell 几何修复与 app-dev `doc_value` 修复 |
| `gui/report.json` | 12,675 B，SHA-256 `793139BD245C37165684EF9709EF494CB337F438CBB53EFFF7151DD2365F142C` |
| `gui/REPORT-ADDENDUM.md` | 6,115 B，SHA-256 `986231223ED66A3E00BE3FC1B7EF86ED121017224FFB7BE422845E8E6510CC53`（05:29 新增补录，见 §5A；不修改冻结证据） |
| `gui/logs/data4-DroidExtend.log` | 50,437 B，SHA-256 `424CEAD0676B115F23F63681D8C421D6F21BEE37F22B7D250F0A129502DAC548`（W4/W5/W6 原始日志未改动拷贝，覆盖 20:43–21:05） |
| `gui/logs/shell-smoke.log` | 537 B，SHA-256 `8837EE854C28C710C81465F3B5DDF368C6FB0AE919C72E69DC233140483AFA48`（S1 standalone shell_smoke 原始日志） |
| `implementation.md` | 23,918 B，SHA-256 `491988C7A1BCACC45264F87571F2112D4A1F818E1B23FB8475FCB32101928955` |
| `verifier-report.md` | 21,323 B，SHA-256 `3EE96F9E52C44604947B2351501BA73F934633A58901EE19B847F221080F54CD`；结论 **PASS（限阶段 7 冻结边界，合并工作树 stage7-merge）**；无 BLOCKER/MAJOR，MINOR-1..3、OBS-1..4、GAP-1、UNVERIFIED-1..2 |
| `gui/screenshots/` | 65 张 PNG，5,004,454 B（顶层 59 张 + `shell-smoke/` 6 张）；原冻结 53 张 + 05:29 补录 6 张（`t7n_manual_page.png`、`t7j_main.png`、`t7j_ask.png`、`t7i_*`）+ `shell-smoke/` 6 张 |
| `gui/scripts/` | 20 个文件，26,943 B（`common.py`、`settings.json`、`shell-*.py` 6 个、`t7*.py` 12 个） |
| `host/webui/web/index.html` | 5,364 B，SHA-256 `F157C69C0003D2B9001F0FD3D7ACC276EB9D4EACAE9F5B602D0588EDA311ECBB`（与 report.json web_assets 一致） |
| `host/webui/web/app.js` | 52,607 B，SHA-256 `AC58E7DCFBDCD8ED2F8AAF22E17464311B88826118A9ACED1EFC15B32092242F`（一致） |
| `host/webui/web/style.css` | 18,684 B，SHA-256 `2AFF52440A5CC480DB4986A3CE399639CF1852EF214D891C3BA3EFB366345601`（一致） |
| 关联外部文档（不属本目录清单） | `docs/阶段7-GUI与应用集成.md`（52,673 B，SHA-256 `AF7B6B6971B0A8291D52754817C4FA575D68175762506F9FB03FD218B201995C`）；`docs/STAGE7_GUI_APP_INTEGRATION.en.md`（46,193 B，SHA-256 `4AAC19284D95488D0B916973ABC9C09FF26E6CEA4294FCD5A263A06C3C03635`）；`dist/notes-3.0.0-beta.8.release.md`（25,569 B，SHA-256 `02C306B8E90E78A971268E3251135D1711A8B0EF0B9E455C01520BAABF2BB1F7`） |

注意：`report.json` 的 `frozen_artifacts.dx_shell_sources` 12 项哈希为 **s7rs 冻结源码（格式化前）** 的字节指纹；合并树 `stage7-merge` 经 rustfmt 后有 9 个 dx-shell 文件字节不同但 rustfmt 等价（verifier MINOR-1，见 `gui/REPORT-ADDENDUM.md` §1）。web 资产 5/5 一致。

## 2. 目录结构

```text
docs/evidence/stage7/
├── EVIDENCE-INDEX.md          # 本索引（不列入自身清单）
├── implementation.md          # dx-shell 实施记录（交付物/冻结 API/真窗验证/bug/UNVERIFIED/回滚）
├── verifier-report.md         # 独立验证报告（PASS 限冻结边界；MINOR-1..3 等）
├── gui/
│   ├── report.json            # stage7-recon 结构化报告（W1–W6/S1、B1–B8、限制、观察、回滚）
│   ├── REPORT-ADDENDUM.md     # 05:29 补录与对账（回应 MINOR-1/2、OBS-2/3；W4 成功日志行索引）
│   ├── screenshots/           # 65 张真窗截图（59 顶层 + shell-smoke/ 6）
│   ├── logs/                  # data4-DroidExtend.log、shell-smoke.log
│   └── scripts/               # 20 个探针/复现脚本与 settings.json
├── gates/                     # 05:24–05:25 独立复跑门禁输出（7 文件）
│   ├── summary.md, exitcodes.txt, fmt.txt, clippy.txt, cargo-test.txt, xtask-check.txt, webui-stage7.txt
└── release/                   # 发布事实（beta.8 已回填）
    ├── README.md              # beta.8 发布事实（tag/commit/6 资产 SHA/归档状态）
    └── auto-release-3.0.0-beta.8.json  # auto-release 原样记录（1,313 B）
```

## 3. 证据 → 验收报告章节映射（对应 docs/STAGE7_GUI_APP_INTEGRATION.en.md / 阶段7-GUI与应用集成.md）

| 验收章节 | 证据 | 说明 |
|---|---|---|
| §1 范围与 DoD / 结论 | `verifier-report.md` §6、验收报告 §1；`gui/report.json`；`gui/REPORT-ADDENDUM.md` | 独立 verifier 结论 PASS（限阶段 7 冻结边界）；DoD 对照见报告 §1.3 |
| §2 架构与交付物（dx-shell 模块、dx-app gui、前端资产） | `implementation.md` §1–2、§6；`gui/report.json` `frozen_artifacts`；本索引 §1 web 资产哈希 | 交付物清单、冻结 API、dx-app 对齐清单 |
| §3 公共 API 与桥接契约（ICP、28 act、5 个 Unimplemented、HostBackend、opt-in） | `implementation.md` §2；`gui/report.json`；`verifier-report.md` §3.3 | 桥接方法/act/SET 字段/HostBackend/边界 |
| §4 关闭 / 托盘 / 单实例 / 电源状态机 | `gui/report.json` W2/W5/S1；`gui/screenshots/`（`t1_askclose`、`t1_restored`、`t6_*`、`t7k_*`、`shell-smoke/`）；`gui/logs/`；`implementation.md` §2.5、§3 | askClose 取消/托盘/退出/记住/15s 超时、单实例恢复、session hook |
| §5 真窗与真机验证（W1–W6、S1、mirror 全链路、GAP-1 关闭） | `gui/report.json` `real_window_verification`；`gui/screenshots/` 65 张；`gui/logs/data4-DroidExtend.log`（W4/W5/W6）、`gui/logs/shell-smoke.log`（S1）；`gui/REPORT-ADDENDUM.md` §2–3；`gui/scripts/`；`implementation.md` §3、§8 | W1 首次启动/条款/设置 8 页/关于；W2 关闭流程；W3 设置持久化/主题；W4 真机 mirror 流式+触摸+通知（**早期 t7b/t7d 截图为 ffmpeg 路径失败中间态；成功以 data4 日志 L546–L571 与 t7j_* 为准**）；W5 几何/版本行回归；W6 干净退出；S1 shell_smoke；GAP-1 源码核对（OBS-3） |
| §6 测试与门禁 | `gates/summary.md` 及 `gates/*.txt`；`verifier-report.md` §2 | 本次独立复跑 fmt/clippy/cargo test（29 段 1,243 passed）/xtask check（37 suites 1,243 passed）/webui_stage7（63 OK）全部 exit 0；verifier 05:20 复跑结论一致 |
| §7 已修复缺陷 B1–B8 | `gui/report.json` `bugs_found_and_fixed`；`implementation.md` §4、§8.1；`gui/REPORT-ADDENDUM.md`；相关截图 | 缺陷、根因与回归证据（详见 report.json） |
| §8 偏差、限制、UNVERIFIED、OBS | `gui/report.json` `limitations_unverified`/`observations`；`implementation.md` §5；`verifier-report.md` §5；`gui/REPORT-ADDENDUM.md` §2、§4 | extend/VDD、真实关机、DWM 暗色标题栏、托盘鼠标菜单、多屏/DPI 等 UNVERIFIED；GAP-1/OBS-1 |
| §9 证据、复现与完整性 | 本索引；`implementation.md`；`gui/report.json`；`gui/REPORT-ADDENDUM.md`；`gates/summary.md` | 清单/哈希/复现命令；冻结候选哈希仅适用已验证产物，重建产生新哈希 |
| §10 回滚与后续阶段 / §10.3 发布事实 | `implementation.md` §7、§8.4；`release/README.md` | 回滚为追加式；beta.8 发布事实待发布后回填 |

## 4. 独立验证报告要点（[verifier-report.md](verifier-report.md)，05:24:34 落盘，SHA-256 `3EE96F9E52C44604947B2351501BA73F934633A58901EE19B847F221080F54CD`）

- 结论：**PASS（限阶段 7 冻结边界，合并工作树 `stage7-merge`，冻结 debug 候选 `86F66713…B56C`）**；无 BLOCKER/MAJOR。
- 合并保真：9 个差异文件全部位于 `rust/dx-shell`，为 rustfmt 格式化等价（s7rs fmt exit 1 → rustfmt 后与 s7merge 逐字节相同）；其余 17 文件一致；重叠文件仅追加 stage7 入口，stage6/beta.7 内容保留。
- 门禁：verifier 05:20:20–05:20:43 独立复跑 fmt/clippy/cargo test（29 段 1,243 passed / 0 failed / 0 ignored）/webui_stage7（63 tests OK）全 exit 0；本目录 gates/ 于 05:24:53–05:25:38 再次复跑结果一致。
- 遗留：MINOR-1（report.json dx_shell_sources 9/12 为 s7rs 格式化前字节指纹，与合并树不匹配但 rustfmt 等价）；MINOR-2（报告引用的 `t4_about.png`、`t7n_manual_page.png` 原归档缺失；W4 引用截图为失败中间态且原始日志未归档）；MINOR-3（文档行数口径陈旧）；OBS-1..4；GAP-1（原始真窗/真机日志、脚本未归档）；UNVERIFIED-1..2。
- 补录响应：`gui/REPORT-ADDENDUM.md`（05:29）已针对 MINOR-1/2 与 OBS-2/3 做对账与补录（见 §5A）；未改动 verifier 报告本身。

## 5. 门禁复跑（[gates/summary.md](gates/summary.md)，本次 05:24–05:25 实测）

| 门禁 | exit | 耗时 | 关键结果 |
|---|---|---|---|
| `cargo fmt --all -- --check` | 0 | 781 ms | 无输出（格式干净） |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | 0 | 416 ms | `Finished dev profile`，无 warning |
| `cargo test --workspace --all-targets --offline` | 0 | 21,232 ms | 29 段，1,243 passed / 0 failed / 0 ignored |
| `cargo run -q -p xtask --offline -- check` | 0 | 21,963 ms | 37 suites，1,243 passed / 0 failed / 0 ignored，`Result: PASS` |
| `python -m unittest tests.test_webui_stage7 -v` | 0 | 379 ms | Ran 63 tests，OK |

TEMP/TMP 指向 `rust\target\tmp`；原始输出见 `gates/{fmt,clippy,cargo-test,xtask-check,webui-stage7}.txt`，退出码见 `gates/exitcodes.txt`。

## 5A. 新增补录（2026-12-19 05:29，lead 整理）

- **目的**：不修改冻结证据（`gui/report.json`、原 53 张截图、`implementation.md`、`verifier-report.md`），补录原始日志/脚本/缺失截图，并对账引用差异；对应 verifier-report MINOR-1/MINOR-2/OBS-2/OBS-3（见 [verifier-report.md](verifier-report.md) §5）。
- **核心文件**：[REPORT-ADDENDUM.md](gui/REPORT-ADDENDUM.md) — 6,115 B，SHA-256 `986231223ED66A3E00BE3FC1B7EF86ED121017224FFB7BE422845E8E6510CC53`
  - §1 合并树与冻结指纹：report.json 的 dx_shell_sources 为合并前（s7rs）指纹，合并树仅 rustfmt 差异；证据行为/截图以冻结候选 exe 为准，源码/门禁以合并树为准。
  - §2 引用修正映射：`t4_about.png` → `t4_about_prog.png`；补录 `t7n_manual_page.png`；补录 `screenshots/shell-smoke/` 6 张 + `logs/shell-smoke.log` + `scripts/shell-*.py`；说明 `t6_cancel.png`/`t7m_changelog.png` 命名（OBS-1）。
  - §3 W4 真机流式证据：早期 `t7b_*`/`t7d_stream.png` 为 ffmpeg 路径失败中间态；成功证据为 `gui/logs/data4-DroidExtend.log`（50,437 B，SHA-256 `424CEAD0676B115F23F63681D8C421D6F21BEE37F22B7D250F0A129502DAC548`）L546/L550/L555–L557/L565/L571 等，与 `t7j_*` 截图；覆盖 W4/W5/W6 窗口 20:43–21:05。
- **新增日志**：`gui/logs/data4-DroidExtend.log`（50,437 B / `424CEAD0676B115F23F63681D8C421D6F21BEE37F22B7D250F0A129502DAC548`）、`gui/logs/shell-smoke.log`（537 B / `8837EE854C28C710C81465F3B5DDF368C6FB0AE919C72E69DC233140483AFA48`）。
- **新增脚本**：`gui/scripts/` 20 个文件（26,943 B；`common.py`、`settings.json`、`shell-*.py` ×6、`t7*.py` ×12），sha256 见 §8 清单。
- **新增截图**：顶层 +6（`t7n_manual_page.png`、`t7j_main.png`、`t7j_ask.png`、`t7i_*` ×3；原 53 → 59）与 `gui/screenshots/shell-smoke/` 6 张（共 65 张 / 5,004,454 B）；`t7b_start1/start2/after_update/streaming` 等仍为原冻结 53 张中文件。

## 6. 发布事实（`release/`）— v3.0.0-beta.8 已发布（2026-12-19 05:51:26 +08:00 记录）

- 已回填：`release/README.md`（2,706 B，SHA-256 `0F7E5A18790995540173B27172BB982E07002E8B91761165E02B9BBD31457798`）与 `release/auto-release-3.0.0-beta.8.json`（1,313 B，SHA-256 `67708d71e20c458847b5f8433deaafccf08e1d94218a1645872eb4e745779a2b`），后者为 `dist/auto-release-3.0.0-beta.8.json` 原样副本。
- tag `v3.0.0-beta.8`；发布提交 `e54ee78a7276ac24752dff7ab61fde9c4ce737c4`；URL https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.8；prerelease=`true`；latest=`v2.4.9`；warning_lines=3；checked_at `2026-12-19T05:51:26+08:00`。
- 资产 6 项：`DroidExtend-Setup-3.0.0-beta.8.exe` 41,532,312 B `874d9217a3385e2a5600f16bd948729045e253f0536a1bda3dfde28b013a66aa`；`DroidExtend.apk` 153,891 B `9c4968a87885b75f8090e6d28d79c581dae58abfdcf6932816b280ac99e129d1`；`Stage7-AcceptanceReport-zh.md` 52,673 B `af7b6b6971b0a8291d52754817c4fa575d68175762506f9fb03fd218b201995c`；`Stage7-AcceptanceReport-en.md` 46,193 B `54aac19284d95488d0b916973abc9c09ff26e6cea4294fcd5a263a06c3c03635`；`Stage7-Evidence-and-Rust-GUI.zip` 6,007,003 B `b00a14045719b910e95b28af915c2ed98aa3b856d7f6869b59a0f43fc34f1403`；`dx-app-3.0.0-beta.8.exe` 4,876,288 B `d18f5929ff378042e0cc2afa89fbfe4e81ac1318b7984874a36a4c84f7b2cf52`。
- 待回填：`release/build-facts.json`、`release/github-actions-rust-ci-<sha7>.json`、`release/post-release-verification.md`（本次未产出，不编造）。
- 发布后状态：主线已并入阶段 8（提交 `26f228d`，合并提交 `14fe09d`，05:51:52）；阶段 8 证据位于 `docs/evidence/stage8/`。

## 5B. 主树缺失的 3 个被忽略文件（对账说明）

- `gui/logs/data4-DroidExtend.log`（50,437 B，`424CEAD0…`）、`gui/logs/shell-smoke.log`（537 B，`8837EE85…`）、`gui/scripts/settings.json`（1,045 B，`DA99543E…`）被主树 `.gitignore`（`logs/` 第 51 行、`settings.json` 第 41 行）忽略，未包含在提交 `e54ee78` / 主树中，也不在 05:33 构建的 `Stage7-Evidence-and-Rust-GUI.zip` 中；它们仍存在于 `D:/probe_test/droid-extend-s7merge/docs/evidence/stage7/` 并记录于 s7merge 版（05:30）索引。本索引清单以主树实际文件为准（主树原 96 文件 + 新增 auto-release JSON 1 = 97 文件，其中 release/ 2 文件）。


## 7. 复现命令（PowerShell，离线）

```powershell
$env:TEMP = $env:TMP = 'D:\probe_test\droid-extend-s7merge\rust\target\tmp'
cd D:\probe_test\droid-extend-s7merge\rust
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo test --workspace --all-targets --offline
cargo run -q -p xtask --offline -- check
cd ..
python -m unittest tests.test_webui_stage7 -v
```

真窗/真机复现：使用冻结候选 `D:\probe_test\stage7\dx-app-gui\dx-app.exe` 与 `gui/scripts/` 中探针脚本（来源与用法见 `gui/REPORT-ADDENDUM.md`），日志见 `gui/logs/`；adb/手机/ffmpeg 等外部环境不随本目录分发。

## 8. 完整文件清单（97 文件，5,284,938 B；不含本索引）

| 路径（相对 `docs/evidence/stage7/`） | 字节 | SHA-256 |
|---|---:|---|
| `gates/cargo-test.txt` | 85,980 | `04137FB0FD801B78031A50EE65A5B917BF14B0347AD45224EA515497F024C87B` |
| `gates/clippy.txt` | 72 | `9A30D54C8B16D7E49510B182028079BCA120AEEBB7D662E88F8566E6196A49F6` |
| `gates/exitcodes.txt` | 94 | `EFF5BCE0C7E579F18A1399B73F3C332ECAF42EDCBA30B6A935540C797850BB58` |
| `gates/fmt.txt` | 0 | `E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855` |
| `gates/summary.md` | 2,577 | `E876A2EB4EE672E331D12B7650C82A21974007B135F118A69E1A4499E6924B85` |
| `gates/webui-stage7.txt` | 7,679 | `10081BF72FF24A50032D1ABE9BB56402EEB3855304C211F72A88BE6980CF63DD` |
| `gates/xtask-check.txt` | 90,134 | `8FE73C2CB89BBB6B841A4E7CFAFC692883FA8A824FE5AF8519BD4C973D8568B3` |
| `gui/REPORT-ADDENDUM.md` | 6,115 | `986231223ED66A3E00BE3FC1B7EF86ED121017224FFB7BE422845E8E6510CC53` |
| `gui/report.json` | 12,675 | `793139BD245C37165684EF9709EF494CB337F438CBB53EFFF7151DD2365F142C` |
| `gui/screenshots/app_askclose.png` | 95,345 | `24485E644DA4299D95381CCAF56AEEE67A3AFB5976FA83EF529CB36FCC8814B2` |
| `gui/screenshots/app_main.png` | 84,293 | `8A16DE68B662DB2BAA989DDEC37896134EADDFD2A5B193141C1A5350DD9FB9A2` |
| `gui/screenshots/app_terms.png` | 83,055 | `5DE4AC613F9B2B87B63CE5DEC6B30D122141611A7305303BAC052C5910F34A28` |
| `gui/screenshots/shell-smoke/ask_close_modal.png` | 106,099 | `E8CE8FD4C176C9ABA05348F39AD65BDFCAAA0226AEAEBBC121BF71362A5A3F55` |
| `gui/screenshots/shell-smoke/shell_window.png` | 102,518 | `AD0ED14C6F1DFD5938492FC32856A738EB2794B83D2475FD6721A537A0DF7390` |
| `gui/screenshots/shell-smoke/shell_window_after_click.png` | 99,286 | `1F7B9D5A357F76CF10ABF76D58BDA75D0ED5086748700853C9A2D5D58455DA0E` |
| `gui/screenshots/shell-smoke/theme_light.png` | 31,900 | `29B9CCE41481FCB55A9B0AC0FAFA5D7CDF2FA95237EFEB59AF883EABE4597BD4` |
| `gui/screenshots/shell-smoke/theme_look.png` | 31,739 | `80F13112FE68BA6ED55D5BBF7379E29EDA1E4A9049953C37E07EF987596AD744` |
| `gui/screenshots/shell-smoke/theme_settings.png` | 43,921 | `527FD2F808802001C7F175F6926C3C7BAF79A8705951721683AE0246A8C14B24` |
| `gui/screenshots/t1_askclose.png` | 95,913 | `892CD6DF4C5FFB07169DC6C498F183AC92D28E9D38DF11237EC861315D1BD4A4` |
| `gui/screenshots/t1_main.png` | 84,970 | `203A4D5FF315724406DBB60198E5FC446DDCDB1C03ABFF77B0AE5335D2D593A8` |
| `gui/screenshots/t1_restored.png` | 87,260 | `727C25B4C95AE1DC6B007FCB62756BF72150890D2E6B31BC5744C4354C330946` |
| `gui/screenshots/t1_terms.png` | 85,697 | `9C7A911F778C5DCEF9A25CEBCD29623B5FCF4F20EAECD430EF82A9DDBB9F96E1` |
| `gui/screenshots/t2_main.png` | 62,978 | `C508B3AFA490C89C9C6C4773942846289639E3EE4EE19D8D2ADEDBCE6FEADBA9` |
| `gui/screenshots/t2_settings.png` | 44,707 | `BCE5E28C99AC130737FE538BD121EE1132199462E18ABBB14F7FF120CB34F054` |
| `gui/screenshots/t2_terms.png` | 83,874 | `8BCDB7BBAAF50A8D541612A7B5698BA064FBEB4B9FA0CE245477E5341DD6A507` |
| `gui/screenshots/t3_about.png` | 54,572 | `603EB0A2C58898009CAB9847C1406C968BE3BBC91785C8DF6A746BD14AEC4771` |
| `gui/screenshots/t3_look.png` | 28,918 | `A6CCE7430BE887815252EC4F25F006C69636A27E3F49B996F84ED62C1CE71955` |
| `gui/screenshots/t3_page0_0.png` | 45,277 | `540846AE4D54AFC3FCA5F1901572211657731DB2B46ABA2428867F2516705C5E` |
| `gui/screenshots/t3_page1_1.png` | 39,955 | `9E011DECFAC3B120DB5796C7739574C5349F0ACBCA2668CF343A75F219EA2CF7` |
| `gui/screenshots/t3_page2_2.png` | 63,980 | `1D9CF85C88957B304734CFFC90ECB00E58CE62CC71168CDAF366F18E951A2B8C` |
| `gui/screenshots/t3_page3_3.png` | 46,055 | `A9A1F9A3B00AB5CBAC8D7FB0DA5F3FB7BB661E09B355DBA53028DFFD289B04C9` |
| `gui/screenshots/t3_page4_4.png` | 46,093 | `531E144B7E47FD8E1BC92D129943717C0F22DD59298103A4B794FF15F8CEBAE8` |
| `gui/screenshots/t3_page5_5.png` | 31,750 | `DE4AD6A2D8B7CD0631618E7A5569AD2BEAEC91417ECF071E0F174008A3EBFB97` |
| `gui/screenshots/t3_page6_6.png` | 44,582 | `CC0E209569021E9ACBB44A082B06A3D2DD37DAB0E8F49D0F8CD93C4EBFA1AE25` |
| `gui/screenshots/t3_page7_7.png` | 54,572 | `603EB0A2C58898009CAB9847C1406C968BE3BBC91785C8DF6A746BD14AEC4771` |
| `gui/screenshots/t4_about_prog.png` | 76,719 | `D2BA7B1165329438152555F22E0712298B9814B0FEBB71C79586B04DB1C779D1` |
| `gui/screenshots/t4_auto.png` | 32,118 | `C7BF5446AF4C926656B9AEE78F1E2708AC6C64D5EC7B1FBD803B49E29C67F109` |
| `gui/screenshots/t4_check_update.png` | 71,792 | `C5FCF3C559F81DB517BD3433A12E744F6909C2EC905EA8BCC208693C042BDE30` |
| `gui/screenshots/t4_dark.png` | 29,547 | `8410779F76D3D0DD7CE61DE5482385EE84BC203508B7AD2F05B8076427599D2B` |
| `gui/screenshots/t4_light.png` | 27,945 | `D35BC5BB33EE6DAF988898F0A7A0FC6D937759BE1406CF0D3675EE40922147DF` |
| `gui/screenshots/t5_about_bottom.png` | 60,051 | `3511B01F77C639327D0F29C3D33CCDBB5429DFE2F0E8640181771E389144D0E1` |
| `gui/screenshots/t5_manual.png` | 55,519 | `FB93552B78854D57D9E4DBB699F0FFC868E69CC3F30F879D39F01A8B6E4315C4` |
| `gui/screenshots/t5_privacy.png` | 68,174 | `6DC8BB32E61439A6739FCC5C96AD19B70B84C141EC765AF711BF2EC5FE30885D` |
| `gui/screenshots/t6_ask.png` | 76,440 | `D5B197112A4DFE9B4A8FF0083FBCED06CF3299DDA3DDF87A4461D229B90DC6F0` |
| `gui/screenshots/t6_ask2.png` | 56,637 | `875907DCC97CF8482DCFBC57393A5C82E0E52BEB8A135C6E7ED878FD6B4685E1` |
| `gui/screenshots/t6_cancel.png` | 65,374 | `9E5F62335A0DBDAA0E9850B9429F9AE378938015BD37DBC9AD41A0ABD70AA0F1` |
| `gui/screenshots/t6_restored.png` | 56,637 | `875907DCC97CF8482DCFBC57393A5C82E0E52BEB8A135C6E7ED878FD6B4685E1` |
| `gui/screenshots/t7b_after_update.png` | 127,118 | `8BD28480A2A2A4762B70379DAD20A40D2340F24757F06D32D92201DB8CD026D6` |
| `gui/screenshots/t7b_main.png` | 63,965 | `F7CC6CC1CA0E7CA433C3D1BCA674092084DF7ECE12D0C3F323A63225A0D3E95B` |
| `gui/screenshots/t7b_start1.png` | 111,315 | `3DEE32396A66210CC731859061CCA4DC38F72CF0D966D12CC66124396DAD94B2` |
| `gui/screenshots/t7b_start2.png` | 111,457 | `26C965E4A907CD54E17FD9274765B067D2004E9162C8EB1788BE06E873470E10` |
| `gui/screenshots/t7b_streaming.png` | 143,395 | `64973CBB19770128CB1DB11ECD4F8580C0B75FE2773F8F80CBE204B3C87C7784` |
| `gui/screenshots/t7d_stream.png` | 144,337 | `472E47AAC919A6FD472A00C8BA4BCFF9739307199663E7B2BD7BE36A42D06F99` |
| `gui/screenshots/t7f_main_after.png` | 137,670 | `8E85093E21379F5D6BD36180FC4E16520772DBE732C8BD2EA18171F9F53772A1` |
| `gui/screenshots/t7f_notify.png` | 48,467 | `0144A4FADF99EA7A72202CC1B46D9A4F8E8D63A53C587BBE39CF17AA4CC31921` |
| `gui/screenshots/t7g_ask_stream.png` | 147,008 | `4DD040561C09E20AB7BAC9DBDBA68F8B446D3D68EB2ACA9CA88AF0572295C0BF` |
| `gui/screenshots/t7g_restored_stream.png` | 138,049 | `940398DFB01F6DB7776D5131F90BBC5120D179FD3902E5B66FE8B0F02F5EF94B` |
| `gui/screenshots/t7h_ask_quit.png` | 147,004 | `CCB252A93D6EF05C26FA396C52E9E9135B6A19F7358BE07983153042C52B7577` |
| `gui/screenshots/t7h_stopped.png` | 138,002 | `8AD4ACF610F12D93BD0EB8267353A1DE575139F1093718BA4463C382E64ECD7E` |
| `gui/screenshots/t7i_ask_live.png` | 83,521 | `2CE92A92378AAC2082AF50246BF3D4A34B1A91C036898C38FF82DE94937A48A2` |
| `gui/screenshots/t7i_main.png` | 76,665 | `5FB35D6E6118F7EFB8914E4AD63178DB87C19B2A632D30DC069416F0A12D3989` |
| `gui/screenshots/t7i_stream_live.png` | 76,950 | `CFDD887B9DE5C0C9DF7A44224DB3988FF1C8D3D57E06FEBDA5AE8E9E3447AB11` |
| `gui/screenshots/t7j_ask.png` | 141,180 | `274086F9F12D0D0951288708D9703C8ACDE493301EADC828BEBBC03C19475BF7` |
| `gui/screenshots/t7j_main.png` | 81,369 | `38DC43817A4974372549A30CDB65DA750562DF3D3C37DC0805FC0458862A1096` |
| `gui/screenshots/t7j_stream.png` | 128,387 | `B059D95EDF2ACF5BBE667358F505BB325BA01EBC9CF26F8A90ED7458B8B5E10B` |
| `gui/screenshots/t7k_A_ask.png` | 74,165 | `B94095AF8AFBDA567D68D992893914C0BB1FD334C0A7C3AA62F4EC5F699405AB` |
| `gui/screenshots/t7k_A_main.png` | 60,569 | `980241F577DFBC5FB74F8EC631429F133E5D22A80109F67C2202876BBB77A1A0` |
| `gui/screenshots/t7k_B_ask.png` | 71,204 | `3F7A5195D17594F97191B1FE556314EF5EB0C33A339AC9191EA8DF0685961A41` |
| `gui/screenshots/t7k_B_main.png` | 58,273 | `07970AD0EA3932EA0E3CEBA0D4096FA2D3FE8D5E61D27FF6D2A9CCEAD6F40D6C` |
| `gui/screenshots/t7l_about_modal.png` | 88,318 | `6FDF68AF23F43909B41A4C179A27A06FF30A9FB91D212726B2608AC98B673DAE` |
| `gui/screenshots/t7m_changelog.png` | 86,893 | `6498805C156199CC76E208763E683486B2E1AF51E07B3D9D46CBB17C7215E6A6` |
| `gui/screenshots/t7n_manual_modal.png` | 57,818 | `3ABC8572268F39F3F011DC832B442255A04C261FB8C8AF925ED02F7A5A107165` |
| `gui/screenshots/t7n_manual_page.png` | 44,015 | `81A97686EDAA4E9C9A1473FC8BD6304205E8833E17E9D278D6420C7FCA651500` |
| `gui/screenshots/t7z_askclose.png` | 61,078 | `4F858B602F1E0D4CB77CB8BCB5B7B403044EA1F89A47D318FD7C1B66F8DE3146` |
| `gui/scripts/common.py` | 2,907 | `8BD151DD9AC5C0813B2FEFF4FFE6592ED49AB9D82F96ECC2A970023E9349021F` |
| `gui/scripts/shell-ask_flow.py` | 2,056 | `A14AA9BC73E2279C12618466A876FF3F163FD2008C081A828B56AA5DAEAE9C89` |
| `gui/scripts/shell-ask_flow2.py` | 2,513 | `3BFCE93396D053AA8470C941001E8DEC75D8F8E71FA1EAF27F4A89531524455A` |
| `gui/scripts/shell-session_hook.py` | 2,446 | `52A8BED45EA517473D431520B93A046BE7AB10B788668D4715F3903044A8DB6B` |
| `gui/scripts/shell-single_instance.py` | 1,606 | `502E54D31CFFC5BF9CA793C321351C3FF13A5764798A29502C556DA449D8EEFF` |
| `gui/scripts/shell-smoke.py` | 3,188 | `29F20FB1722BC916753C200E5EEA1AA948575CEE3DBB361BE810945981969CF5` |
| `gui/scripts/shell-theme_probe.py` | 2,016 | `D0D11E7D0CE8AE4FAA9588A68AAF78386F516F0A713AC9B29FF053B1D1346D67` |
| `gui/scripts/shell-theme_probe2.py` | 2,050 | `779B64F5687F9F0D3D5AB1E45B768F053C2BC9156866326CABAC562403AEDC06` |
| `gui/scripts/t7b_mirror.py` | 821 | `6C93F12505F636121FC509D96CE2B9D98F7C4F9F91ED086806DDBACA0F852F2C` |
| `gui/scripts/t7c_update_app.py` | 344 | `75EECEE562C49FD88F550EF939C498E7DA1FAAC6A0D466B391FE975B7D9D3762` |
| `gui/scripts/t7d_shot.py` | 260 | `950370A1C5FE6ABB463D8F904E652EBF342163803FBF2E5CCBFA450787DB1348` |
| `gui/scripts/t7f_set_testnotify.py` | 737 | `6D24143BCAC530B009B5A8DB2300226272C7B8518F28D0E0B7A2EE2B51DC8415` |
| `gui/scripts/t7g_tray_stream.py` | 961 | `698BE0E5F68AD688D019AD62CC8D4ECDEE3C8AC8BEF61424F54B4A2187018C03` |
| `gui/scripts/t7h_stop_quit.py` | 613 | `44E1503936E113E289168B8D53A8FB8CEDB1A1E9CF3B12255AFFFB357280A159` |
| `gui/scripts/t7j_live_quit.py` | 1,326 | `3BBEF73F3DE4ECB7ECF83C426CD1AEADC6DDA85D210DEC5F81698B9F1E1162B9` |
| `gui/scripts/t7k_geom.py` | 938 | `6B6C7240D935AD98AA70D6B7FEFBD2EFAD12C4883049F85BD4E7A877C8907FAF` |
| `gui/scripts/t7n_manual.py` | 311 | `14BB6918D75CFD8646AE52FAF6733A8D5DF9068B8119FEC2922266BA5FABB938` |
| `gui/scripts/t7n_manual2.py` | 289 | `D153215C64376C7EE2FFE3740FE36548CED8D621F69E2D748129193EC4147F92` |
| `gui/scripts/t7z_quit.py` | 516 | `00AA38D1208699F77CC2563098E134CE3FABE4D56E1DCD3B03E1ED65982B5855` |
| `implementation.md` | 23,918 | `491988C7A1BCACC45264F87571F2112D4A1F818E1B23FB8475FCB32101928955` |
| `release/README.md` | 2,706 | `0F7E5A18790995540173B27172BB982E07002E8B91761165E02B9BBD31457798` |
| `release/auto-release-3.0.0-beta.8.json` | 1,313 | `67708D71E20C458847B5F8433DEAAFCCF08E1D94218A1645872EB4E745779A2B` |
| `verifier-report.md` | 21,323 | `3EE96F9E52C44604947B2351501BA73F934633A58901EE19B847F221080F54CD` |
