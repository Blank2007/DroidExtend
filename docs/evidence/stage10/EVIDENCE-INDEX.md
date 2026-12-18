# 阶段 10 证据索引（DroidExtend 3.0.0 正式版与 Python 移除）

> 生成时间：2026-12-19 07:44:41 （由 `scripts/build_stage10_archive.py` 同目录的归档流程维护；本文件自身不列哈希）。
> 代码基线：主树 `D:\dsh projects\droid-extend`，分支 `rust-rewrite`，HEAD `26d8cf6`（阶段 10 功能提交 `d35fb54` 合并）；版本 bump（3.0.0 / versionCode 76）与文档回填在工作树未提交。
> 目录：`docs/evidence/stage10/`；归档：`dist/Stage10-Evidence-and-Release.zip`（用 `scripts/build_stage10_archive.py` 重跑，内含 `MANIFEST.sha256`）。
> 证据来源：lead 门禁（`gates/`）、e2e agent（`D:\probe_test\stage10-e2e\evidence\` → `smoke/`、`smoke_b2/`、`stability/`）、独立验证员（`verifier-report.md`）、发布回填（`release/README.md`）、本报告归档脚本（`scripts/`）。

## 1. 汇总

- 文件总数（不含本索引）：**95**；总大小：**2,838,776 B**。
- 分组统计：`gates` 7 个 / 185,509 B；`(root)` 3 个 / 51,963 B；`release` 1 个 / 3,788 B；`scripts` 2 个 / 18,498 B；`smoke` 31 个 / 1,111,648 B；`smoke_b2` 23 个 / 884,977 B；`stability` 16 个 / 555,365 B；`upgrade-fixture` 12 个 / 27,028 B。
- 门禁结果（摘自 `gates/`）：`exitcodes.txt` 六项全 0；`verify-version.txt` = `version check: PASS (3.0.0, versionCode 76, 25 literals checked)`；`xtask-check.txt` = `37 suites; 1265 passed; 0 failed; 0 ignored`；`python-tests.txt` = `Ran 44 tests ... OK`。
- 验收报告：`docs/阶段10-3.0.0正式版与Python移除.md`（中文）与 `docs/STAGE10_3_0_0_RELEASE.en.md`（英文）；发布说明：`dist/notes-3.0.0.release.md`。

## 2. 文件清单

| 路径（相对 `docs/evidence/stage10/`） | 大小 (B) | SHA-256 | 说明 |
| --- | ---: | --- | --- |
| `gates/cargo-test.txt` | 87,282 | `ab4bdc7f444f8aa570fb82653e1915a1b0ef42c13ebb9ce2b9c376e1f8dbb3eb` | cargo test --workspace --offline 全量输出 |
| `gates/clippy.txt` | 72 | `0b53209db424367e80c52cd8cde8b75e37af110438a0efde777104a1463956de` | cargo clippy --workspace --all-targets --offline -- -D warnings 输出（exit 0） |
| `gates/exitcodes.txt` | 74 | `ae9f3fc9fce35d0489cccca109069254ec2a83d53faa669cee30845c1e3d9723` | 各门禁 exit code 汇总（fmt/clippy/cargo-test/xtask-check/verify-version/python-tests 全 0） |
| `gates/fmt.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` | cargo fmt --all --check 输出（空文件；exitcodes.txt 记 fmt=0） |
| `gates/python-tests.txt` | 6,515 | `2c2928cf9484b05c9ee0d85e447e46e3205daf9cd0116d43c250843f12280f07` | python -B -m unittest 保留的 Python 静态/打包测试输出（Ran 44 tests OK） |
| `gates/verify-version.txt` | 65 | `7e12f724373762e65fb11a9441f0ec8fd9a0d3041f93efe8dd9e047486ce12df` | cargo xtask verify-version 输出：version check: PASS (3.0.0, versionCode 76, 25 literals checked) |
| `gates/xtask-check.txt` | 91,501 | `dce909e269bb9a240fcfaeadb597b49ba59ada4858d6655d17167151c9994d5f` | cargo xtask check（verify-version + 全量测试汇总）输出；37 suites / 1265 passed / 0 failed |
| `INVENTORY.txt` | 8,493 | `bb52521d8d078f731f2c9298d7709da4a2d951ce34ec2e9724e3ef8f699761f9` | 阶段 10 证据 |
| `release/README.md` | 3,788 | `3feb577e19f882e9b202f5a07f104be6914406fa360b909e37c2cc4595a7889f` | v3.0.0 发布前已知事实（分支/HEAD/版本/本地构建资产哈希/notes 终稿）与发布后回填流程；发布记录、tag、Release URL、资产校验表与 CI 链接待发布后在本目录回填（不改写已上传 ZIP 与报告副本） |
| `scripts/build_stage10_archive.py` | 6,538 | `031ea031b4e05439ae6421b83314f8d88d2a4d38a7d619f615473b42dbbf7a2e` | 可重跑归档脚本：生成 dist/Stage10-Evidence-and-Release.zip（固定时间戳、排序、MANIFEST.sha256），REQUIRED 含 upgrade-fixture |
| `scripts/gen_index.py` | 11,960 | `739700877cb3dc090600d564ede31af18dd49d25f177632cffc6d928ec70e499` | 证据工具脚本 |
| `smoke/01_main_window.png` | 51,634 | `c4824bc1b20977789bd32f946ce5aab70bffa194d4f5c1cfed24acbf8587636b` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/02_settings_view.png` | 41,166 | `2afcce51ade8f51835484c41907e0ab31298e226f2fb4b42c5e69ca740b47775` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/03_manual_settings.png` | 41,506 | `73ab371d313040dd4fa3b30d156d76cb57897fa03c80dd0f4914fb4b4b745871` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/04_manual_doc.png` | 55,039 | `ceead4b0de046631a145c3a7e714a8bcb9232cdcdb525dae4850c5930243c13e` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/05_about_settings.png` | 60,218 | `da4f6afa038accec74e8c456b8cb45f72b5311934fae35a90562f01af83106c8` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/06_about_doc.png` | 60,218 | `da4f6afa038accec74e8c456b8cb45f72b5311934fae35a90562f01af83106c8` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/07_device_settings_before.png` | 58,100 | `f4ddb1bf16a06fe85d658853ff82a99143066e3d4177d6d1f2fe6223959e842f` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/08_device_touch_off.png` | 57,852 | `79130efe8e8c3434f714cce0ab63a781ea7393cc2ec9f933b4b813bd21650e2c` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/09_device_touch_on.png` | 58,100 | `f4ddb1bf16a06fe85d658853ff82a99143066e3d4177d6d1f2fe6223959e842f` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/10_main_after_settings.png` | 53,921 | `a88e77be46899249e4b2e21f27ef2d5d99401cd57488cc772872648648a79a47` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/11_start_clicked.png` | 92,752 | `29781c90144cf22934e63af443ac70ac27ebcf0f4840a80f44b8f78123c9c69f` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/12_start_failure.png` | 92,752 | `29781c90144cf22934e63af443ac70ac27ebcf0f4840a80f44b8f78123c9c69f` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/13_settings_after_failure.png` | 92,752 | `29781c90144cf22934e63af443ac70ac27ebcf0f4840a80f44b8f78123c9c69f` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/14_minimized_window.png` | 56,921 | `7e017336e6efe043b04140ea9734000404a6a8a11668f7e24a3daa9ab106f37e` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/15_explicit_gui_main.png` | 51,294 | `74fe4e5182d269c6699cd60cbd5e4b5b9e9c446e6a0c05e30f88a6351e2b44df` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/16_noargs_main.png` | 79,675 | `1c6e181c3f00b227c34a81ad0dd0f1e4a89abf5924b422a300aba9961708fbfd` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/A_full.log` | 341 | `6fff9b6b115f5d175673c974379c6dbed30b3d72517516068dc58d6787867fd4` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/A_startup.log` | 257 | `602739a7d27f8494bcba315c12a3da1050ad1ff5532ef0d6f378defa93a8f9f4` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/B_failure.log` | 773 | `99cdb17af3d6e1d991bcf276c6ffaed345b0090f85f05ddbd229a08d79332783` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/B_full.log` | 857 | `84880c7376ac41ae02263693b736d5b22e55f585263139e4e931436a110c5427` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/C_full.log` | 384 | `1b20677cc91c3445c69b6c474f3df83ebcc7ba1daf97c71a755bc1ddeeb0bdd2` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/C_minimized.log` | 300 | `17bef1490f2b881d9c42cc1a9e0c89e9da0b4dbed69ad1488d0e85bb157bd40a` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/D_explicit_gui.log` | 258 | `a01d7f245cf79d5126d2a1b9382ebc5393b9786ec8e914d20c8c2d003547f685` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/E_full.log` | 381 | `92460d8f0376fb6ffaa095a6c09dc5de4f53352ddd79450dc7560f143fe82ee0` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/E_noargs.log` | 257 | `891a481af05211ffd4ae95b8512878df671e607eefb488477c0c555e3ce5b8b3` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/recheck_notes.md` | 2,320 | `798029c69777e93627a2a77d71f6dce5bf252c060f977559815c279c918694c5` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/report.md` | 9,360 | `7ce49b2f324d3fc179476e439a063e8e368cb1988918695fcb57c933a3e0c602` | e2e 冒烟报告（GUI-only，最终 38/38 PASS；含 B 项改判 N/A 与新增预期更新模态检查说明） |
| `smoke/run.log` | 4,564 | `4cd60b42cc995b55e6d6070b539e94b04229058c2951007c175f6b00ad55f77f` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/run.out` | 9,186 | `9e905ef72106adb7c3643e4023dc4952eb49c23231141fc4f5a01fa808f5d437` | e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt） |
| `smoke/smoke.json` | 44,798 | `6a75214025e97c0352098b1043ba48114829ba2df101adb909b2875e4228d03d` | e2e 冒烟最终结构化结果（38 checks） |
| `smoke/smoke.original.json` | 33,712 | `06c03359b6b210b2eecfaac9322450a90cd52e7da088c78f1a2297cb98c8e982` | e2e 冒烟原始结构化结果（36/38，保留原判） |
| `smoke_b2/b2_result.json` | 301 | `67cc7e44a8f627bcf22dfa2758ab9730eaaf28428f78db7cc2b9b96de1125ec3` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/final_00_main.png` | 49,854 | `5f03f63b6fb24e01a05b9b50e306bbeff3c9b52ce2a2d1a83e9914f20b89a1ca` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/final_01_about_settings.png` | 51,619 | `5cc883ff634ccd9ded36f831fa2586c3f7d8d2d514603f087851cdd592fbdfea` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/final_02_about_doc.png` | 51,619 | `5cc883ff634ccd9ded36f831fa2586c3f7d8d2d514603f087851cdd592fbdfea` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/final_03_after_close_about.png` | 51,619 | `5cc883ff634ccd9ded36f831fa2586c3f7d8d2d514603f087851cdd592fbdfea` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/final_04_main_again.png` | 51,619 | `5cc883ff634ccd9ded36f831fa2586c3f7d8d2d514603f087851cdd592fbdfea` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/final_05_update_modal.png` | 51,619 | `5cc883ff634ccd9ded36f831fa2586c3f7d8d2d514603f087851cdd592fbdfea` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/final_06_after_decline.png` | 51,619 | `5cc883ff634ccd9ded36f831fa2586c3f7d8d2d514603f087851cdd592fbdfea` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/final_07_after_decline_wait.png` | 51,619 | `5cc883ff634ccd9ded36f831fa2586c3f7d8d2d514603f087851cdd592fbdfea` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/final_08_settings_after.png` | 51,619 | `5cc883ff634ccd9ded36f831fa2586c3f7d8d2d514603f087851cdd592fbdfea` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/final_full.log` | 257 | `485633b9590a2b607e7497a151cdc36bd0b3c2b4d5d1db53aad4a9141dc77b8a` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/final_recheck.json` | 3,323 | `076a1b8e5a23ec28eeda12118293de3f1f1223dce1e2007e0bcc16d638e1f2ce` | smoke 场景 B 最终复核结构化结果（02 单实例诊断/更新模态与 about 等检查） |
| `smoke_b2/final_recheck.log` | 583 | `504a8b8651bf1ac04b27d70fab08190cb9be585c08a5b469c6bffe1ba72fbf57` | smoke 场景 B 最终复核日志 |
| `smoke_b2/run.log` | 86 | `028c9f72778483bd1475c9e3f99a03585e2e8ebd537222874d2c12ee51b23550` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/v2_00_main.png` | 52,160 | `ea732daa521c76302abc9521d3e298e1e369c649e3a83cdefb1fb5d8a64884f4` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/v2_01_about_settings.png` | 52,160 | `ea732daa521c76302abc9521d3e298e1e369c649e3a83cdefb1fb5d8a64884f4` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/v2_02_about_doc.png` | 52,160 | `ea732daa521c76302abc9521d3e298e1e369c649e3a83cdefb1fb5d8a64884f4` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/v2_03_about_settings_after_close.png` | 52,160 | `ea732daa521c76302abc9521d3e298e1e369c649e3a83cdefb1fb5d8a64884f4` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/v2_04_main_after_done.png` | 52,160 | `ea732daa521c76302abc9521d3e298e1e369c649e3a83cdefb1fb5d8a64884f4` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/v2_05_update_modal.png` | 52,160 | `ea732daa521c76302abc9521d3e298e1e369c649e3a83cdefb1fb5d8a64884f4` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/v2_06_after_decline.png` | 52,160 | `ea732daa521c76302abc9521d3e298e1e369c649e3a83cdefb1fb5d8a64884f4` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/v2_07_settings_after.png` | 52,160 | `ea732daa521c76302abc9521d3e298e1e369c649e3a83cdefb1fb5d8a64884f4` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `smoke_b2/v2_full.log` | 341 | `2430dc4e1dc1e24426bbbed17450fd71082e2e74769113a311a439525b65627a` | e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷） |
| `stability/DroidExtend.log` | 341 | `d36a99847ad9f820ed0c8e7e95a7eec5e4fa5c1b7d84934a18eaf052bc7b5636` | 40 分钟 GUI 稳定性证据（CSV/JSON/日志） |
| `stability/run.log` | 3,037 | `2e6ed61613de9e08ae1ecedbc8725c09716aef1ded77ccaae3de2f7245fb36e5` | 40 分钟 GUI 稳定性证据（CSV/JSON/日志） |
| `stability/run.out` | 6,368 | `065de4dc881db47a120fbd99e81b113890a4318aeaafc9738154f3ca941767de` | 40 分钟 GUI 稳定性证据（CSV/JSON/日志） |
| `stability/screens/i01_settings_open.png` | 41,166 | `2afcce51ade8f51835484c41907e0ab31298e226f2fb4b42c5e69ca740b47775` | 40 分钟 GUI 稳定性证据（CSV/JSON/日志） |
| `stability/screens/i03_restored.png` | 54,647 | `1c26acfabf8703595242d067cd8b71a80a30fb360450836b1e26d16555f850fd` | 40 分钟 GUI 稳定性证据（CSV/JSON/日志） |
| `stability/screens/i04_about_settings.png` | 60,218 | `18231144da97d40ffaa080c0c472786e6957fab5393412710bb8791152e5db2a` | 40 分钟 GUI 稳定性证据（CSV/JSON/日志） |
| `stability/screens/i04_main_after.png` | 54,647 | `1c26acfabf8703595242d067cd8b71a80a30fb360450836b1e26d16555f850fd` | 40 分钟 GUI 稳定性证据（CSV/JSON/日志） |
| `stability/screens/i05_settings_open.png` | 62,828 | `041f5c5cb638b41381cc0ffb381e8c8920eea2b37577ad1408056f45c92aacf0` | 40 分钟 GUI 稳定性证据（CSV/JSON/日志） |
| `stability/screens/i07_restored.png` | 54,647 | `1c26acfabf8703595242d067cd8b71a80a30fb360450836b1e26d16555f850fd` | 40 分钟 GUI 稳定性证据（CSV/JSON/日志） |
| `stability/screens/t000_start.png` | 52,357 | `50ecc859e132243a4b6343fe481919366f4744ef491081b72e570ffa1ba712a0` | 40 分钟 GUI 稳定性证据（CSV/JSON/日志） |
| `stability/screens/t_end.png` | 54,647 | `1c26acfabf8703595242d067cd8b71a80a30fb360450836b1e26d16555f850fd` | 40 分钟 GUI 稳定性证据（CSV/JSON/日志） |
| `stability/stability-samples.jsonl` | 36,417 | `c19bd33d0d7995aab3702f4eb94bbf23499e406381fda89b7e7f408ece702c50` | 40 分钟 GUI 稳定性逐样本 JSONL（约 80 samples） |
| `stability/stability-status.json` | 1,026 | `f0e48a6274665ba96a302b48928aff40e08ec66988ece9e0c81ec5c13e1089b6` | 40 分钟 GUI 稳定性证据（CSV/JSON/日志） |
| `stability/stability.csv` | 9,567 | `5f264102ea48025a59972d1f0b9eb1c6583b8091c0325f21ce1568279aeea56d` | 40 分钟 GUI 稳定性逐样本 CSV（UTF-8-SIG：时间、RSS、CPU、窗口存活等） |
| `stability/stability.json` | 59,561 | `c1b3230d2e1408c3d7ea5f416e6981fa7e1dd2b62ec0a302a3f1072dc8320e8b` | 40 分钟 GUI 稳定性结构化结果（最终汇总） |
| `stability/STABILITY.md` | 3,891 | `f8d3a094b01768a83cae76c2441adcffe751e188456d7b7dfd4f3e676000f8fb` | 40 分钟 GUI 稳定性报告（PASS：约 80 samples、5/5 轻交互、RSS 约 25 MB、无崩溃/窗口存活） |
| `SUMMARY.md` | 3,000 | `84a19450bc2e34e475daf8bb52a72dac05d1e3a2d605f668802c28185cec28f4` | 阶段 10 证据 |
| `upgrade-fixture/ctrl.iss` | 397 | `063bd9d2e256ce4ba82541368968baaeba76dfe7dac9f3ceb9deabab8f99a5a3` | fixture 对照组（同 new.iss 但无 overwrite，复现 MAJOR-1 误删） |
| `upgrade-fixture/fixture-output.txt` | 968 | `c409c680f5e38b64dafd78eed33bc1a2db7baee471198c2f5d1df84a53fabe1f` | fixture 实测输出：with_overwrite 保留 settings/日志/data_dir，without_overwrite 对照复现误删（EXPECTED -> OK） |
| `upgrade-fixture/new.iss` | 422 | `bf5e8a40f5916379d5a2c9fa42ca8246d4edf248538b69bf07c6a6c32d5aac98` | fixture 新版安装器（含 UninstallLogMode=overwrite + [InstallDelete] _internal，验证 MAJOR-1 修复） |
| `upgrade-fixture/old.iss` | 524 | `a9476a8ffe3cbe59716cf1b62fb63d5105fe6ae40114d7b5168ea02731ec9e0f` | fixture 旧版安装器（镜像 2.4.9：_internal + [UninstallDelete] settings.json/{app}/*） |
| `upgrade-fixture/RESULT.md` | 3,539 | `ec85238b35b4813ed08a4aefe52ee00fdc9c30c6752924073b6c1efd22846847` | MAJOR-1 修复验证结论：Inno 升级后卸载误删用户数据（UninstallLogMode=overwrite + [InstallDelete] _internal/_runtime） |
| `upgrade-fixture/run_fixture.py` | 3,415 | `babcfe7de1bf05819b31440d1571fdbf6e3e0eceb36839b75aa3f795db6ad831` | fixture 自动运行脚本（无需管理员权限，PrivilegesRequired=lowest） |
| `upgrade-fixture/with_overwrite/install1.log` | 3,177 | `6ed7374a6128aae7ce82a909c0a05f049884ccc6e2345aa38e201e5d8552fef0` | MAJOR-1 升级/卸载数据保留 fixture 证据（验证 verifier MAJOR-1 修复） |
| `upgrade-fixture/with_overwrite/install2.log` | 3,076 | `f1cb2a391a959e318e8e5b99e5dd1a5ab66c77d4a6795d5162461da39d8866c6` | MAJOR-1 升级/卸载数据保留 fixture 证据（验证 verifier MAJOR-1 修复） |
| `upgrade-fixture/with_overwrite/uninstall.log` | 2,113 | `2c5cc95134d507a5ff8c3aafd46dcd6005af67760b4b417ca599598d8984abf4` | MAJOR-1 升级/卸载数据保留 fixture 证据（验证 verifier MAJOR-1 修复） |
| `upgrade-fixture/without_overwrite/install1.log` | 3,204 | `47876d3ae5087d01c4e0cd235fcc281c8930ac2c486061869127cba9a7a144a5` | MAJOR-1 升级/卸载数据保留 fixture 证据（验证 verifier MAJOR-1 修复） |
| `upgrade-fixture/without_overwrite/install2.log` | 3,096 | `c4a846e834d8b556804c042f5bf639e0004fc635e3ed7fd4d5c3f1920b1acc6f` | MAJOR-1 升级/卸载数据保留 fixture 证据（验证 verifier MAJOR-1 修复） |
| `upgrade-fixture/without_overwrite/uninstall.log` | 3,097 | `8f2fedb0fe6b10bae4e687f2bab998962b5ee5a34240f9d0958fcd27240f92ef` | MAJOR-1 升级/卸载数据保留 fixture 证据（验证 verifier MAJOR-1 修复） |
| `verifier-report.md` | 40,470 | `2327deadb6173bc2c01e1f8590c84e0653fc5fb26faca8c75abae0042eeb63ab` | 独立验证员阶段 10 验证报告 |

## 3. 对账说明

- **未重跑真机 mirror 流式 / 真机镜像传输**：本次阶段 10 e2e 未重跑真机 mirror 流式（设备处于 `RUNNING_LOCKED` 状态，无法解锁与执行真机操作）；对应验证以阶段 7/8 既有真机证据与本次 GUI-only 冒烟/稳定性证据为准，已在验收报告 §6 UNVERIFIED 与 §5.4 标注（见 `smoke/report.md`、`stability/report.md` 与 `verifier-report.md` 的说明）。
- **GUI-only 冒烟 / 稳定性**：`smoke/` 与 `stability/` 来自 `D:\probe_test\stage10-e2e\evidence\`，覆盖 3.0.0 exe 的窗口创建、内嵌前端渲染、优雅退出与 40 分钟 GUI 稳定性；启动日志为 `DroidExtend v3.0.0`。
- **构建资产哈希引用**：最终安装器 `dist/DroidExtend-Setup-3.0.0.exe` 28,161,677 B（SHA-256 `e659456fa46aedcfd649254c9f85f7b88aae2aea03e53c4f3b12a14712ea8c5f`，07:13:43 重建，含 MAJOR-1 修复）；e2e 预检记录 `dist/dx-app-3.0.0.exe` 4,880,896 B（SHA-256 `c384a02360055bb53185f2006e58be9f91fe3c71fc7a5a59c652c92ca322db77`）与 `dist/DroidExtend.apk` 162,083 B（SHA-256 `40ae4e42fb5c86485bf5b3efd3705542fb9a148d32227145e096800f8938fc1d`）；apk/exe/安装器本体作为发布资产单独存放，不打入证据 zip。
- **MAJOR-1 修复验证（`upgrade-fixture/`）**：独立验证员 MAJOR-1 指出 Inno 升级默认 append 旧卸载日志导致升级后卸载误删用户数据；修复为 `UninstallLogMode=overwrite` + `[InstallDelete]` 清 `_internal`/`_runtime`。Inno 6.7.3 fixture 实测 `with_overwrite` 升级后卸载保留 settings/日志/data_dir 且升级时删除 `_internal`，`without_overwrite` 对照复现误删；真实 UAC 2.4.9→3.0.0 覆盖安装仍 UNVERIFIED（见报告 §4.1/§6 U1）。
- **第三方组件许可**：`第三方组件许可.txt` 已清理为 8 节 / 249 行 / 14,074 B（VDD、nefcon、FFmpeg、adb、R8/D8、WebView2、Inno Setup、没有用到的），旧 Python/Tcl-Tk/pywebview/pythonnet/PyInstaller 条目已全部删除；仍未逐条列出 Rust crates（U6）。
- **真机已装 APK 版本**：e2e 预检时设备上已装 APK 为 `versionCode=72` / `3.0.0-beta.7`（`preflight.json` 或 `smoke/` 记录）；3.0.0 的 `versionCode 76` APK 已构建但本次未在真机完成安装回归，列入验收报告 §6 UNVERIFIED（U8）。

## 4. 归档包（`dist/Stage10-Evidence-and-Release.zip`）

- 由 `scripts/build_stage10_archive.py` 生成，可重跑（固定时间戳 1980-01-01、条目排序、`MANIFEST.sha256` 记录每个条目的 SHA-256 与字节数）。
- 打包内容：`docs/evidence/stage10/**`（含本索引、门禁、MAJOR-1 升级 fixture、冒烟、稳定性、verifier、发布、脚本）、中英文验收报告、`dist/notes-3.0.0.release.md`、`rust/dx-shell/web/**`、关键改动源文件（`tools/installer/DroidExtend.iss`、`tools/release.py`、`tools/auto_release.py`、`rust/dx-app/src/cli.rs`、`rust/dx-app/src/cli/gui.rs`、`rust/dx-shell/src/assets.rs`、`rust/xtask/src/main.rs`、`.github/workflows/{ci,rust}.yml`、`host/version.py`、`android/AndroidManifest.xml`、`tools/toolchain.lock.json`）。
- **不含**：`target/`、`.git/`、`__pycache__/`、以及 `dist/` 下的 exe / apk / Setup 安装器（它们是 GitHub Release 单独发布资产）；zip 目标大小 < 10 MB。

## 5. 更新记录

- 2026-12-19 07:44:41 ：由 `scripts/gen_index.py`（与 `tools/tmp/stage10-evidence/gen_index.py` 一致）扫描磁盘重新生成定稿索引：覆盖 gates/、upgrade-fixture/、smoke/、stability/、release/README.md、verifier-report.md、scripts/；逐文件大小与 SHA-256 均取自磁盘当前值，修复 MINOR-2（06:53 骨架索引大小/哈希不一致且缺文件）。
