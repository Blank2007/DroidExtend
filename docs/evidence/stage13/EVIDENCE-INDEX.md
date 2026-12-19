# Stage 13 Evidence Index — DroidExtend 3.1.0

阶段 13（启动一次 UAC 自提权、去 PowerShell/cmd 窗口与日志两档）验收证据索引。由 `docs/evidence/stage13/scripts/build_stage13_archive.py` 生成。

## 摘要

| 项 | 值 |
|---|---|
| 生成时间 | 2026-12-20 |
| 归档载荷文件数 | 174（另有 SUMMARY.md、EVIDENCE-INDEX.md、INVENTORY.txt 与 MANIFEST.sha256） |
| 归档载荷总字节 | 24,885,584 |
| 目标版本 | 3.1.0（正式版；versionCode 79；24 处版本字面量） |
| 复核 | `verifier-report.md`（21,212 B，`3708b34b…`，带条件 PASS，BLOCKER 0） |
| 发布事实 | 发布前快照；发布后回填 docs 报告 §5.2、`release/release-record.md`、日志 §79.3 与 README |

## 分组统计

| 分组 | 文件数 | 字节 |
|---|---|---|
| build: 产物哈希/构建日志 | 5 | 14,331 |
| e2e: 全量真机测试（mirror 163/163 证据 61 文件） | 61 | 15,950,198 |
| gates: 门禁日志（fmt/clippy/tests/xtask-check/verify-version/en-locale） | 7 | 301,991 |
| probe/verbose: mirror 简洁/完整日志探针 28/28 | 12 | 424,583 |
| probe/native-verbose: native/NVENC 日志与无窗口审计 34/34 | 10 | 496,043 |
| release: 发布时快照（README 中英 + notes-3.1.0） | 3 | 122,489 |
| scripts: 探针/门禁/稳定性/归档脚本 | 13 | 167,228 |
| stability: GUI 稳定性（1260 s / 2400 s 提前结束） | 8 | 199,578 |
| uac-extend: 扩展屏 UAC 自提权真机 21/22 + 手动关窗 5/5 | 7 | 4,081,730 |
| evidence 顶层 | 1 | 21,212 |
| 报告: 中文/英文验收报告 | 2 | 77,348 |
| 发布说明: notes-3.1.0.release.md | 1 | 21,852 |
| 冻结源文件: 源码/配置/ADR/README/日志/许可 | 44 | 3,007,001 |

## build: 产物哈希/构建日志

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage13/build/ARTIFACTS.txt` | 2,165 | `18a841d1faa97032e7ce5a9cb03aac84d003b0a6d2e2354792a19cd40e38f371` |
| `docs/evidence/stage13/build/build-all-3.1.0.log` | 8,536 | `3beaaad1795d275da2ae8b06fdbddaebf076b36813f03faa02a49070f8e4bc34` |
| `docs/evidence/stage13/build/build-exe-1.log` | 563 | `0ace5644a57392183684014cbd980d57a8a5784d6c358b348b197b2858af0be0` |
| `docs/evidence/stage13/build/build_exe_2.log` | 1,610 | `21f87a072f842ddf8dba8ce5cd95e3774def8a2e36530f23b299407a05c82f49` |
| `docs/evidence/stage13/build/bump.log` | 1,457 | `2de79f76c1dc43779504ab57b114be95a520b2195c1b2e6223f1955f7db7cb48` |

## e2e: 全量真机测试（mirror 163/163 证据 61 文件）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage13/e2e/auto/auto.json` | 5,686 | `c67555deb8f50e583307efc5725e72845fe61aa011499e68cf3117397fcb2c01` |
| `docs/evidence/stage13/e2e/auto/auto_01_main.png` | 71,205 | `6cacf16f296170f9b3a71239a693436e758867d856962c7a426f40cba2e887a5` |
| `docs/evidence/stage13/e2e/auto/auto_desktop.png` | 405,939 | `ab138827061851dd8dd07adf32a41dc51d6da9acad0f0a33a3e2c444ccdf5e00` |
| `docs/evidence/stage13/e2e/auto/auto_phone.png` | 1,611,529 | `079ce83edc8b7031384ac2ed7b99ff5f7c1991e35875a08d628e587d48233864` |
| `docs/evidence/stage13/e2e/auto/auto_window.png` | 128,669 | `82d2796a6bd4c400defacfdbb85aeb36065fe6cdde6be68c5166722c44b2d58e` |
| `docs/evidence/stage13/e2e/minor1/m1_01_settings.png` | 41,186 | `1bf5d85b092582b2bea42a11f44f0ae0483d0f714893a9ca0fe33b6ef07b4286` |
| `docs/evidence/stage13/e2e/minor1/m1_02_boot.png` | 47,333 | `b90ea3ada91ac2e08dfbde7fe14dccb9051c7ec87a9d969da480c13b809e564f` |
| `docs/evidence/stage13/e2e/minor1/m1_03_boot_on.png` | 47,611 | `7fb68f106df2f2bd71da737335b433811a9f5f325fb8b3908c8dd57a212b38f6` |
| `docs/evidence/stage13/e2e/minor1/m1_04_boot_off.png` | 47,330 | `2c8cc157eb85b5084a0fa058ea0d00521c0496954958227d51bcbb4dd6b59aa0` |
| `docs/evidence/stage13/e2e/minor1/minor1.json` | 3,546 | `0db984babfbe2eb57a1c867b1ed408f346c23b45bdbc39f0defe0421c03c06ab` |
| `docs/evidence/stage13/e2e/mirror120/mirror120.json` | 6,416 | `a01907744350559cb32aa805589a100ed9af43216879a8095e0c87456966902e` |
| `docs/evidence/stage13/e2e/mirror120/mirror120_after_stop.png` | 126,919 | `e526e3f100614a069915b31b5f747ffbbcfe8cea3daac6931dd1213c4ebb50b1` |
| `docs/evidence/stage13/e2e/mirror120/mirror120_desktop.png` | 413,558 | `b3ea7fe73877f1389c9e8333015d7c6cc6bca9289559e5cccc4fb12cd38e0442` |
| `docs/evidence/stage13/e2e/mirror120/mirror120_main.png` | 38,026 | `cefa38c7e6cfa135667862d04bf2f8d391a58548ef64e563bf13137bcbe9f0ef` |
| `docs/evidence/stage13/e2e/mirror120/mirror120_phone.png` | 1,643,201 | `8d02939060b6ec9134d7d75ce3681cb4abc1ee079a5518888ee845b6c83d503e` |
| `docs/evidence/stage13/e2e/mirror120/mirror120_phone_restart.png` | 1,664,832 | `da26fedb28d56b7c56014e8b95404e6d02718861ef8a1e26325a687aa2089edb` |
| `docs/evidence/stage13/e2e/mirror120/mirror120_window.png` | 131,687 | `b7be2ec835e2a8ea71aefd607e130047d9aa206dc7fe5dfb0f1cc7772575cfd4` |
| `docs/evidence/stage13/e2e/mirror30/mirror30.json` | 5,551 | `67343ec3b6ea6aff4a9577b5010214832776ea7727199a19b4b40d8d90ac1b5e` |
| `docs/evidence/stage13/e2e/mirror30/mirror30_after_stop.png` | 125,011 | `db22251454304cad1bffbff4e395c18c614a78880e281d1b9dc83266667604e9` |
| `docs/evidence/stage13/e2e/mirror30/mirror30_desktop.png` | 425,220 | `911635a489dcc380098b12d7dc074dd789ff28219ec837f483f4483950562d5b` |
| `docs/evidence/stage13/e2e/mirror30/mirror30_main.png` | 37,973 | `ce3ac7f020bf7e252fe1a315adac9dabf6a1b3637a5624bae3f01ec0dd0e89c3` |
| `docs/evidence/stage13/e2e/mirror30/mirror30_phone.png` | 1,723,478 | `aca1e47fce0f25398983ec09f3af40e4b4c4e3222981eed23af982e24e3194e6` |
| `docs/evidence/stage13/e2e/mirror30/mirror30_phone_restart.png` | 1,731,088 | `21cc8baea6c98ab24e37635ec004fd6de2a67f0fbda05026ef4b9e3c1ac108c6` |
| `docs/evidence/stage13/e2e/mirror30/mirror30_window.png` | 130,897 | `87c1239e46ade01fe071d36e52f17b7f1f0a108b3d62b9daf3dd7df2e6a1744d` |
| `docs/evidence/stage13/e2e/mirror60/mirror60.json` | 14,194 | `8114898ac7da490b5054c5731bf7866c7db6c777fda881b8c8fb33b2a09fd4b2` |
| `docs/evidence/stage13/e2e/mirror60/mirror60_after_stop.png` | 133,209 | `7b3597cb2d4be28936c3658f9447a6018e8a72135f1e1184756059b04c712ec6` |
| `docs/evidence/stage13/e2e/mirror60/mirror60_desktop.png` | 404,979 | `c05df3982e7a1d260a923052bdb89f078ffd4e5eef67298d970b6b48c611a0bf` |
| `docs/evidence/stage13/e2e/mirror60/mirror60_main.png` | 37,970 | `136f5d0880447f917334eeedf3a30cd689bde16cbdb09ddbc832c572ebb04d78` |
| `docs/evidence/stage13/e2e/mirror60/mirror60_phone.png` | 1,605,362 | `9329810a8898887caf78b1f0f4fdb4a053eecd18d38262dd27b631612269528b` |
| `docs/evidence/stage13/e2e/mirror60/mirror60_phone_restart.png` | 1,639,897 | `3faa6a18f5553fe9917a1f8fa831b6f2c1122a4103a05dec8e8240ab82e9cc7a` |
| `docs/evidence/stage13/e2e/mirror60/mirror60_window.png` | 130,017 | `cd06a87e5365250be2c2d5e06bb5401e581c55c037c386a2fae61a433f14d687` |
| `docs/evidence/stage13/e2e/mirror60/toggle_01_settings.png` | 41,186 | `1bf5d85b092582b2bea42a11f44f0ae0483d0f714893a9ca0fe33b6ef07b4286` |
| `docs/evidence/stage13/e2e/mirror60/toggle_02_device.png` | 57,253 | `e7f7cbb92fe906d163bfb14f91b1fad0b8f0f819418a2379a5e802a7d12c57ea` |
| `docs/evidence/stage13/e2e/mirror60/toggle_03_device_off.png` | 57,013 | `d540d46a5edda9c50444e775bcaf7d924a3cfb6c22e457eeb02855e38d54bd7b` |
| `docs/evidence/stage13/e2e/mirror60/toggle_04_device_on.png` | 57,253 | `e7f7cbb92fe906d163bfb14f91b1fad0b8f0f819418a2379a5e802a7d12c57ea` |
| `docs/evidence/stage13/e2e/mirror60/toggle_05_main.png` | 133,054 | `95e81643cb45b953c779592d26355dd5210f22628c03f29b6b59dc70b8038ef8` |
| `docs/evidence/stage13/e2e/round-final-3.1.0-run1.log` | 50,632 | `9744c043840b681bdf229648286a9f72547b46bab1a9bdd93dbde064c4e0b56f` |
| `docs/evidence/stage13/e2e/round-final-3.1.0.log` | 50,632 | `9744c043840b681bdf229648286a9f72547b46bab1a9bdd93dbde064c4e0b56f` |
| `docs/evidence/stage13/e2e/round-mirror120-rerun.log` | 7,814 | `2273680672002077ed2d1edf48e4cc1ad942f0e267f39e1df834ba2bd078ec4f` |
| `docs/evidence/stage13/e2e/summary-run1-162of163.json` | 7,793 | `7e0fbd60fe981981a0400db1666c4cf5f0f85b61c7bb499f85c20a9541727227` |
| `docs/evidence/stage13/e2e/summary.json` | 1,445 | `5accc0091104ad2dd9ed08a84fe682655460958c1d3de824726bd6980d2cd2aa` |
| `docs/evidence/stage13/e2e/ui/ui.json` | 6,806 | `e22abc0d6aadd180fb08adf8b4308231355da0091f47ebfcc2661191ae44f87b` |
| `docs/evidence/stage13/e2e/ui/ui_01_main.png` | 38,181 | `dc81b8a6665ec323ce2739c38ccee30c5b011417f4080fb8906d88739e75c2e3` |
| `docs/evidence/stage13/e2e/ui/ui_02_settings.png` | 41,185 | `0872bedfe6ec07d906ba9b149c87421f6f887514e85dc8e7e9a06b7338e19827` |
| `docs/evidence/stage13/e2e/ui/ui_03_picture.png` | 38,797 | `34001c4f39ce60c8627dbf5169ef946d231aba9e98aec3e6e036a62b471635fc` |
| `docs/evidence/stage13/e2e/ui/ui_04_about.png` | 60,264 | `3d32c5bc2792157303b9e6ab97fbd3f0f3c089a7e855ed5a46f4e1e5838fc059` |
| `docs/evidence/stage13/e2e/ui/ui_04_boot.png` | 47,341 | `01561add55a6082580767290c74c448f15b9a96dfceff03227e183a58a3d8b78` |
| `docs/evidence/stage13/e2e/ui/ui_04_codec.png` | 35,518 | `595146d4a8d65b2b8ef4ff1a86cd492a75480ddf8a1f7b19accf7c5b6e42ad7a` |
| `docs/evidence/stage13/e2e/ui/ui_04_device.png` | 58,130 | `62b57ae508c09595342f72bfc8b8e59979027dd341064a79fb2aa59c3c8676e0` |
| `docs/evidence/stage13/e2e/ui/ui_04_look.png` | 25,179 | `aa9f87114a0ade60d9b711d9a75a14cfcea2e5e3cc19991966a49e400399e770` |
| `docs/evidence/stage13/e2e/ui/ui_04_manual.png` | 41,525 | `c9a0fa6eb6901cc0f041d1242af7a5cfd3f0a1b9c5ab7381935f1f2b0b80abba` |
| `docs/evidence/stage13/e2e/ui/ui_04_notify.png` | 39,873 | `e581ba279aad539d6672c7fc037b60efd593c548477daae0836b0c41a6f5c8f5` |
| `docs/evidence/stage13/e2e/ui/ui_05_about_modal.png` | 85,705 | `84eb086210edb3125edc744653255d66cd72811dcf87c07ac3aa75629141a173` |
| `docs/evidence/stage13/e2e/ui/ui_06_after_about_modal.png` | 60,258 | `3eea18f9208e51aac2febacd4e9c8ea90d4ce92dc92019bca7c86f9bca8f53df` |
| `docs/evidence/stage13/e2e/ui/ui_07_manual_modal.png` | 54,926 | `0f4cfddfc7bef207b7de43313ee7af3256046099565f02ce4f856f7d334d49ca` |
| `docs/evidence/stage13/e2e/ui/ui_08_notify.png` | 39,983 | `361e325a7f83e83103ec6d108ab490bd49427664c1b6c1eb312186f4ca3f9967` |
| `docs/evidence/stage13/e2e/ui/ui_09_boot.png` | 47,333 | `73d1dfd87b624b8266d8c7a2c7aa25de185b8a8ea88f3f9d6dcda2e40671873b` |
| `docs/evidence/stage13/e2e/ui/ui_10_main_after.png` | 39,701 | `d07167bde2d33cfca3b55e87357d5eecb61b2fddb1b637979a0765c2784419a4` |
| `docs/evidence/stage13/e2e/ui/ui_11_ask_close.png` | 53,099 | `8e4e7a58b1cf08bab4417c60b4c441cc7c68c22115b5095b4da4bf080a608978` |
| `docs/evidence/stage13/e2e/ui/ui_12_after_cancel.png` | 39,701 | `d07167bde2d33cfca3b55e87357d5eecb61b2fddb1b637979a0765c2784419a4` |
| `docs/evidence/stage13/e2e/ui/ui_13_ask_close2.png` | 53,099 | `8e4e7a58b1cf08bab4417c60b4c441cc7c68c22115b5095b4da4bf080a608978` |

## gates: 门禁日志（fmt/clippy/tests/xtask-check/verify-version/en-locale）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage13/gates/clippy.log` | 107 | `b32092f70237195859b608040d300cb437778422a2d324b38c11e9f9c693ced5` |
| `docs/evidence/stage13/gates/fmt.log` | 31 | `25f2e825c22678d95a2a46911d6015bac3f5c1238ae847e7d684d3560eace37b` |
| `docs/evidence/stage13/gates/summary.txt` | 341 | `b23aab4d0b012d05329b6ddec0c6dbdb74dfaa50fefc2916b666ceaa5f0582a4` |
| `docs/evidence/stage13/gates/tests-en.log` | 99,199 | `830e03530e7f830abcff623df7f3672141095097948d8a28aeb6432a04965492` |
| `docs/evidence/stage13/gates/tests.log` | 99,196 | `441fd33f3049445e58dee3d557ad7eca39dbf6347062a0a14a50ceee919427cc` |
| `docs/evidence/stage13/gates/verify-version.log` | 235 | `6cc8aed3e662aff6faf127d2c0157297f24dc1f7b6871ca8395dad6486b34c99` |
| `docs/evidence/stage13/gates/xtask-check.log` | 102,882 | `873c1be2411a07d5d883c86808902e928d0f8713de64ea146efab78e4dad9f7f` |

## probe/verbose: mirror 简洁/完整日志探针 28/28

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage13/probe/verbose/probe_verbose2.py` | 7,060 | `55e681553faf99076689dc5cc2e656103768104ae92323a1f2625bfcf284f914` |
| `docs/evidence/stage13/probe/verbose/probe_verbose2_run6.log` | 3,174 | `15364d291186cad40ba8937808fc91384482f9accbaec792a2d4c8012b768e2f` |
| `docs/evidence/stage13/probe/verbose/r1.log` | 2,401 | `70fd9bc627932811cec0c3d4b83c94c0cd7fe9c603c5ab948e4edb0495be295c` |
| `docs/evidence/stage13/probe/verbose/r1_01_main_simple.png` | 38,101 | `727261abb40beb141c6a610578954499af27eca5244ac9ac9cfad0f528537e7d` |
| `docs/evidence/stage13/probe/verbose/r1_02_boot_off.png` | 47,333 | `b90ea3ada91ac2e08dfbde7fe14dccb9051c7ec87a9d969da480c13b809e564f` |
| `docs/evidence/stage13/probe/verbose/r1_03_boot_on.png` | 47,581 | `b23a490299fb0d7d49ebf2b664d73a107ca9929558464e580a1c1a49d22eba0c` |
| `docs/evidence/stage13/probe/verbose/r1_04_streaming_verbose.png` | 131,186 | `42f7487c9a5bd09147b497addccddcf0847515245998c99bccd94a5eb61b8c16` |
| `docs/evidence/stage13/probe/verbose/r1_05_boot_before_off.png` | 47,581 | `b23a490299fb0d7d49ebf2b664d73a107ca9929558464e580a1c1a49d22eba0c` |
| `docs/evidence/stage13/probe/verbose/r1_06_boot_off_again.png` | 47,324 | `a9ac420257348feb532071320ec0b095662d9fb108df00e4aaaa81278c018012` |
| `docs/evidence/stage13/probe/verbose/r2.log` | 337 | `ae0a6615151de0e3a241213a8582de8042297647303e8260c080e72f5c076668` |
| `docs/evidence/stage13/probe/verbose/r2_01_verbose_startup.png` | 51,352 | `63f3b869df8d9cb0df4f223fe2dd3cd468676f24f9b26ad524dfe6fed2912e1e` |
| `docs/evidence/stage13/probe/verbose/verbose.json` | 1,153 | `74ace108265bb726656863d82d8bd4aee7cc033c51b95dc0a06ed40de395516f` |

## probe/native-verbose: native/NVENC 日志与无窗口审计 34/34

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage13/probe/native-verbose/native_verbose.json` | 1,729 | `46b734a90e988d00f433d6d168cd1a2394e6e4e4114814b143041203f52b2e78` |
| `docs/evidence/stage13/probe/native-verbose/probe_native_verbose.py` | 11,775 | `cbffc8d43602f98354b6712072a4541d90c2e8c509b233c217fec833a3ef5190` |
| `docs/evidence/stage13/probe/native-verbose/probe_native_verbose_run2.log` | 5,966 | `6f516d2354d8c495dc484bc6c9962b12348a27412d58d7769a172a0c6508eb9d` |
| `docs/evidence/stage13/probe/native-verbose/r1_01_main_simple.png` | 38,072 | `853eb838bdca92d58c5649fdcd3d3e659f9b790b43dd1f1468e52405cbde1215` |
| `docs/evidence/stage13/probe/native-verbose/r1_02_streaming_simple.png` | 131,488 | `6034f55cc979335a8c762eff66e61c36a77c9ece3579722edfead22280d280ff` |
| `docs/evidence/stage13/probe/native-verbose/r1_simple.log` | 2,205 | `e5ba02e1fffa47c14c0f999e8816298f5cf68f36fc6786c834213f7dbec0e394` |
| `docs/evidence/stage13/probe/native-verbose/r2_01_streaming_verbose.png` | 167,734 | `234bcd0247819edafa7fef5e326b04df1bd1d3ff1e3a5c8ce1b2824c92d592af` |
| `docs/evidence/stage13/probe/native-verbose/r2_verbose.log` | 3,782 | `cf573e4ba1006409bae9f98ef2ea5cdf37e0ebb53943c0305d9aa738c989c609` |
| `docs/evidence/stage13/probe/native-verbose/r3_01_streaming_gdigrab.png` | 131,223 | `41f57d8b946958866ecc320e75f0d8b8fd3d2e3c0339f0d4e162e93eaa03e708` |
| `docs/evidence/stage13/probe/native-verbose/r3_gdigrab.log` | 2,069 | `1fdee392ebb8e9baebecbc7b64f0a99bc7542f013599e7842bdd6408f3c00269` |

## release: 发布时快照（README 中英 + notes-3.1.0）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage13/release/README.en.md` | 99,831 | `3698262778f7bd0713cf638c93d48974f1235d4788be825061572079638d03ce` |
| `docs/evidence/stage13/release/README.md` | 806 | `a0da16ae070341efecc7949316b31e061b82b9388e02ee0cb65fefc657a4fee6` |
| `docs/evidence/stage13/release/notes-3.1.0.release.md` | 21,852 | `3f9a8ad858775c60b119b93ce5468d674ab4628c0df31555876993dda5be7935` |

## scripts: 探针/门禁/稳定性/归档脚本

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage13/scripts/build_stage13_archive.py` | 12,017 | `5d84a421ded0bd88b80912f43ce40dfe98746d06e99ae77d9b3fb53998a0c6f6` |
| `docs/evidence/stage13/scripts/common11.py` | 26,770 | `7f08c9441ea1efc5ed2f2cf9b2af01d14945ad609e0dd45b8d5b4007d9628744` |
| `docs/evidence/stage13/scripts/gui_stability13.py` | 20,996 | `d46eda6dfde2989984d74ad576d63691ad41673011718ab3dd5a79a21ab35fe8` |
| `docs/evidence/stage13/scripts/harness11.py` | 10,297 | `971de20b67a0492ece257cb21d56e23d49f43a27c64ee13f4ca8b541659165c8` |
| `docs/evidence/stage13/scripts/probe_native_verbose.py` | 11,775 | `cbffc8d43602f98354b6712072a4541d90c2e8c509b233c217fec833a3ef5190` |
| `docs/evidence/stage13/scripts/probe_toggle.py` | 3,887 | `a3d2c58f9c1a174fc468a6dff96dd825ef4606a42036f7dbf740ee5a0ba059e4` |
| `docs/evidence/stage13/scripts/probe_toggle_loop.py` | 4,533 | `f867886676384c6ee4fde95503f3cef469b9817b9830cee95f80187691039e60` |
| `docs/evidence/stage13/scripts/probe_uac_extend.py` | 24,673 | `ebd7c3ccf4de304200b0f250696aa135a7394b3fb180ef03b5ee5e2bc9932a8d` |
| `docs/evidence/stage13/scripts/probe_verbose2.py` | 7,060 | `55e681553faf99076689dc5cc2e656103768104ae92323a1f2625bfcf284f914` |
| `docs/evidence/stage13/scripts/real11_full.py` | 35,584 | `c85c74617e0b6305db83567b349b8789101dce53e285c0acb2c1cdda7faac00d` |
| `docs/evidence/stage13/scripts/run_gates.py` | 2,160 | `5fa08a2a9a5d51bd9d9ab449d242b48b6dc6812fad03d0e05d8089bd5baa30af` |
| `docs/evidence/stage13/scripts/safe_target11.py` | 1,412 | `92f0b917e79c35c81490373e695518f480fd61e58e5129a9307cc51545481a5e` |
| `docs/evidence/stage13/scripts/watch_close.py` | 6,064 | `c0e265679e6cf6dc235f585c8da2db773ea2f93822c5d6fc8553c7946d6cc350` |

## stability: GUI 稳定性（1260 s / 2400 s 提前结束）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage13/stability/screens/i01_settings_open.png` | 41,186 | `1bf5d85b092582b2bea42a11f44f0ae0483d0f714893a9ca0fe33b6ef07b4286` |
| `docs/evidence/stage13/stability/screens/i03_restored.png` | 38,092 | `5097a08930c02dbb581695bb2fee8d82a8c174d2337954d2844b9a133778a8e1` |
| `docs/evidence/stage13/stability/screens/i04_about_settings.png` | 38,085 | `73eec7b2556b3b24229d43f6bba2f2a01d13d3798134d9b01ef1fbd2139b9584` |
| `docs/evidence/stage13/stability/screens/i04_main_after.png` | 41,186 | `1bf5d85b092582b2bea42a11f44f0ae0483d0f714893a9ca0fe33b6ef07b4286` |
| `docs/evidence/stage13/stability/screens/t000_start.png` | 36,482 | `12f5273259ddf3954c332d2aff9b97486dfaa97f165a1bde2bdff072910078b3` |
| `docs/evidence/stage13/stability/stability-status-stopped.json` | 845 | `92484959efd54a2a20c59cc2581a46579b9c089c5dfda94b44ab199299b74e72` |
| `docs/evidence/stage13/stability/stability-status.json` | 840 | `18bed6100e9d5314142e451e1fa89be715b8c976e9500f8f21a44cdae421562f` |
| `docs/evidence/stage13/stability/stability40-console.log` | 2,862 | `66c1ac152727ee627853df2f0827d73070f5e31f7302c49c67b943c3aec7b7e1` |

## uac-extend: 扩展屏 UAC 自提权真机 21/22 + 手动关窗 5/5

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage13/uac-extend/NEEDS_USER_CLOSE.txt` | 37 | `66e0af5d71c11748fa3950c7555dc7c682e2709a4dbe6d7c056fd8cdd683237b` |
| `docs/evidence/stage13/uac-extend/close-result.json` | 2,271 | `995aa167be2b0548bd63bdb2d60ec1ac4c7f0e3c140632e0a3e4b70a614c45d2` |
| `docs/evidence/stage13/uac-extend/host-run.log` | 2,983 | `27ac06b4dd8a6adaa7b1cefb0746a697f68d855f442c1b1bea62361cdf54cb5b` |
| `docs/evidence/stage13/uac-extend/phone-logcat.txt` | 20,855 | `1a16232fa588ded58fafff049906e9cd8111771444262e2bd4160750e96170c3` |
| `docs/evidence/stage13/uac-extend/probe.log` | 11,477 | `abe44ada7a2142d1b177e5f0b07c1e6277d32390fe1a546833d0bff9211b44be` |
| `docs/evidence/stage13/uac-extend/result.json` | 19,068 | `92f8a6d40349b6bde63ce90f9de517f85e1b1e5cdb5b345ead5c2fa1c048bc5c` |
| `docs/evidence/stage13/uac-extend/uac-extend-phone.png` | 4,025,039 | `6467cd4b983d141657769210f07c2d996a4d84f9a2e68eb952d32af7a9ac73a5` |

## evidence 顶层

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage13/verifier-report.md` | 21,212 | `3708b34b0fc46e257c3fe1a531b6b498220416e632bbd5e7d2df9a994e25e0f3` |

## 报告: 中文/英文验收报告

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/STAGE13_UAC_ELEVATION_WINDOWLESS_LOGS.en.md` | 40,879 | `36a52b69946b6e0980f1c098469631bf6d21ee1db8916689fe6c1cc514f9f3fc` |
| `docs/阶段13-UAC自提权去窗口与日志两档.md` | 36,469 | `6c2a9ad501e20b3e072d219119e159ecf063e7f2b6a208b9a7ff88cabd48af3b` |

## 发布说明: notes-3.1.0.release.md

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `dist/notes-3.1.0.release.md` | 21,852 | `3f9a8ad858775c60b119b93ce5468d674ab4628c0df31555876993dda5be7935` |

## 冻结源文件: 源码/配置/ADR/README/日志/许可

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `.github/workflows/ci.yml` | 12,069 | `5bc4b17bef1112e1a7fbffb249ab5b27134762522ff0deb6aacf3957a16a5e7e` |
| `.github/workflows/rust.yml` | 2,885 | `76f16deed1ee6bd4c55e55609aa59d0986687ae18228018a742544d680249895` |
| `AGENTS.md` | 9,855 | `aa2069af2f1831b53de4b2f9080cde9223e60235822e17b3a18fb1657eb5ae64` |
| `CHANGELOG.en.md` | 691,938 | `03f79f20dac74d85a80471c0ca1e1bb194116d3593de7207118a1438eaf20184` |
| `README.en.md` | 99,831 | `3698262778f7bd0713cf638c93d48974f1235d4788be825061572079638d03ce` |
| `README.md` | 87,245 | `11743acdf6a803d4d9c95c482ce86a85e91dcea69db630c585e2ed7f47810a12` |
| `android/AndroidManifest.xml` | 2,374 | `cec6c38cd1342889bb7927a3933e73ba6c28a2019d41fc21836dc80eeccc4085` |
| `docs/ADR.en.md` | 148,471 | `65eca1d700a0b69f572e37f635eb51477a875a5e6f1bd4eb8f4d273c044f52ea` |
| `docs/ADR.md` | 133,308 | `3593353f16c38b2c10d5694e12c3300ee0d5a72a46c4b77d195f74cdfa349971` |
| `rust/Cargo.lock` | 66,568 | `437170cb1e4ed95ad3b169cd5fd3134c7239d3e400ee648ade462390eafdcf43` |
| `rust/Cargo.toml` | 2,946 | `185ec73381417e32fe09e3b4162d1daee2de01b7f0c1c8b3bcbec79a0fd8ba1a` |
| `rust/dx-app/Cargo.toml` | 652 | `2d28c1d05e8288401d7908ee3cf474aef9d7836942f1069cb044e5938e62964c` |
| `rust/dx-app/assets/about_en.txt` | 1,182 | `09886a8c011129c804ac240cf7b30ff941e5c0ea78cdff57639f20a61f468744` |
| `rust/dx-app/assets/about_zh.txt` | 1,225 | `30b9ad2487b81e46151a996c35a652976daa411e4f5ac26a23162ceccfa424ae` |
| `rust/dx-app/assets/changelog_en.txt` | 12,142 | `74990bfbf015a4e3c754ae9441d42629c2a1aa80d913eeaeb7e797c009b2ddda` |
| `rust/dx-app/assets/changelog_zh.txt` | 11,237 | `efe6d7efc6f49c13e003a51aa8bfc4944574e01f0fe5f095b312d6427542e73f` |
| `rust/dx-app/assets/manual_en.txt` | 25,175 | `5578a98db3de34900f31682af1a1ead078fd9d798638192fcd22b72bb9608604` |
| `rust/dx-app/assets/manual_zh.txt` | 22,942 | `a2d1252e11479ac3fbfc158a557c5e184e5a804f8623e98fbd171ed1322935f8` |
| `rust/dx-app/src/cli.rs` | 58,296 | `398339139f6dd3006429c1f8ccd14cce0ec3f98e964376d41b8ba0ed44b0ddce` |
| `rust/dx-app/src/cli/gui.rs` | 141,836 | `8d258b891c338631732bdf5974f8de00db64aaa24e908940dc8dee98e778a913` |
| `rust/dx-app/src/main.rs` | 1,924 | `d4ab2ac1ece886042b611b2cada76820a3f82dff9fbe6690d74a3b9cc6f02afb` |
| `rust/dx-app/src/win.rs` | 11,171 | `eafa7be75017fd256312247896e049db311ac704314d2fbfa4273ab3bb37b24c` |
| `rust/dx-core/src/clock.rs` | 15,190 | `38f184b7a0e4fcaabaee9e33e89434d7735293940ff7cf50220501d7d9ae7231` |
| `rust/dx-core/src/log.rs` | 36,346 | `8c7d936c877d36b7f058b2a989c1f87297c4ad509e28fa06bd944aa807f4e399` |
| `rust/dx-core/src/settings.rs` | 114,376 | `8f7d1c20bcc2d92a7458548312a968a1ff3645b5402e99209a0738d93eaef735` |
| `rust/dx-display/src/vdd.rs` | 46,586 | `f0fad190838db095c1ddb65660a0362e92535b0174f6c211d7d13aea612e5ba4` |
| `rust/dx-display/src/win32.rs` | 34,532 | `80db54d313458d2c34d48b77506f0e216d2e3828968c8f8eadf204f2249eb51f` |
| `rust/dx-session/src/watchdog.rs` | 13,857 | `4f546cc166658ed90cdef885738542b790abe7680dea0f99635497d5a3b7d335` |
| `rust/dx-shell/src/bridge.rs` | 32,476 | `1bcfd05f5ab74d5fd15e22440809226380bae660a56163460f4d4aa93113ac04` |
| `rust/dx-shell/src/gui.rs` | 29,334 | `8549db6b472f925765f12835a2bde7bb7794a41bd5af5c3d697e94cdcd39422d` |
| `rust/dx-shell/src/single.rs` | 5,708 | `8b38eb2813f55cfbb706bd4c06180cb97e2097a0a9fd26f15f330fd57af15bdc` |
| `rust/dx-shell/src/tray.rs` | 21,744 | `4ca4fecfdba514203836b295a95648ecaee599db02a7e35cdfb517f458e822a3` |
| `rust/dx-shell/web/app.js` | 53,561 | `dbefc2ea8b6f7ab2eda33b5e3dc893deb0dd934700d0ab229c85a66b2f814dab` |
| `rust/xtask/Cargo.toml` | 445 | `07a311df82aff2f800b7ab15a4e04fedd6895427f7f21e9cfa7c3d588ff0630c` |
| `rust/xtask/src/autorel.rs` | 58,262 | `4a0db179a86c3d1212dfa74d23ae0ea84ebf31d91f626449d466cc6f227c292e` |
| `rust/xtask/src/build.rs` | 74,690 | `302b9e4797cc5c221d0ac5ac0f8bbe0f5dbfed5214bda3474344f17ec4e32d3c` |
| `rust/xtask/src/main.rs` | 66,308 | `1aefa94d4e238c5a9175fdab8d2b31a3a6a5b4495bd21d26ffff282e12ad70f2` |
| `rust/xtask/src/release.rs` | 114,799 | `1392a6c1b4410f89fbe81986a8e4cc660e031eef0c3763a648e837362fce7948` |
| `rust/xtask/tests/stage9_packaging.rs` | 27,325 | `a932f7424baeff69d222d40ef2f309e1c62d121e19b1b62327ebbae2968b910a` |
| `rust/xtask/tests/vdd_install_cmd.rs` | 39,708 | `e86b502799d4c2a7b1cb7b41a9ec88688391cc3206265cfd1c107e434b052751` |
| `tools/installer/DroidExtend.iss` | 27,800 | `eeee4f3d9e0fec9c280a062776fcc7f7e95f55a52eba102cf85c7814a6970b89` |
| `tools/toolchain.lock.json` | 1,855 | `3a94b88769f7cd6841b4666ce7ffb8d39a02aeb56ff15e562194db69e5298b15` |
| `开发日志.md` | 632,911 | `8becf68c3460b98d9ab384b49146c748a5bbac5885b5c8bf59ce71867b571a7a` |
| `第三方组件许可.txt` | 13,916 | `b6b5046a2356e67714a905007d106e086835d849ac326baac2ecec3eec83e731` |
