# Stage 14 Evidence Index — DroidExtend 3.2.0

阶段 14（补齐五个缺失功能：程序内更新、链路测速、光标绘制检测、USB 驱动安装）验收证据索引。由 `docs/evidence/stage14/scripts/build_stage14_archive.py` 生成。

## 摘要

| 项 | 值 |
|---|---|
| 生成时间 | 2026-12-20 |
| 归档载荷文件数 | 194（另有 SUMMARY.md、EVIDENCE-INDEX.md、INVENTORY.txt 与 MANIFEST.sha256） |
| 归档载荷总字节 | 21,079,692 |
| 目标版本 | 3.2.0（正式版；versionCode 80；24 处版本字面量） |
| 复核 | `verifier-report.md`（46,556 B，`28decc61…`，带条件 PASS，BLOCKER 0 / MAJOR 0，2026-12-20 16:50 第三稿） |
| 发布事实 | 发布前快照；发布后回填 docs 报告 §5.2、`release/release-record.md`、日志 §80.3 与 README |

## 分组统计

| 分组 | 文件数 | 字节 |
|---|---|---|
| build: 产物哈希/构建日志 | 17 | 28,962 |
| gates: 最终门禁日志（fmt/clippy/tests/verify-version/en-locale）与首轮 xtask-check 环境挂起记录 | 15 | 530,944 |
| probe/ui-actions: GUI 动作探针 19/19（最终 exe） | 14 | 614,306 |
| probe/linkspeed: 链路测速探针 8/8（最终 exe） | 6 | 119,931 |
| probe/update-network: WinHTTP IE 代理/网络实测日志 | 4 | 7,018 |
| update-chain: 真实更新链 3.0.9 测试构建 → 3.1.0（27/28，唯一 FAIL 为预期 N/A） | 15 | 331,180 |
| e2e: 全量真机镜像测试 163/163（最终 exe） | 59 | 15,872,056 |
| stability: 稳定性说明（本阶段未重跑 40 分钟） | 1 | 701 |
| release: 发布时快照（README 中英 + notes-3.2.0 + 快照说明） | 3 | 131,132 |
| scripts: 探针/门禁/更新链/归档脚本 | 11 | 115,706 |
| evidence 顶层 | 1 | 46,556 |
| 报告: 中文/英文验收报告 | 2 | 90,964 |
| 发布说明: notes-3.2.0.release.md | 1 | 22,712 |
| 冻结源文件: 源码/配置/ADR/README/日志/许可 | 45 | 3,167,524 |

## build: 产物哈希/构建日志

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage14/build/ARTIFACTS.txt` | 3,127 | `4a75d2c99bec326bebb080a0a84f6d49ae0474bebb3fa15cda07e2fabbab90c5` |
| `docs/evidence/stage14/build/build-apk-3.2.0.log` | 5,456 | `8cf8ea130b253e9ce2105783f181f2fa32399b0ee9cfa9efe50d5f087f2e500c` |
| `docs/evidence/stage14/build/build-exe-3.2.0.log` | 2,314 | `5fa09397a7615ae10fdb4d94c41639fd32c18803b73429b65ee009b01d03ecff` |
| `docs/evidence/stage14/build/build-exe-3.2.0b.log` | 1,241 | `449e8bfa4415f6bfcec4966f36411f104c303aa018a485b51c6875d5d014f595` |
| `docs/evidence/stage14/build/build-exe-after-fmt.log` | 1,399 | `dd2f8e990dd7b3391962b9dcddbe526e739a6272c84095440de90baf168cd351` |
| `docs/evidence/stage14/build/build-exe-determinism.log` | 1,176 | `912eb78eabb3925c6f27594d418fb5f17a98ceb7768dc6aa30a4e4479dada643` |
| `docs/evidence/stage14/build/build-exe-final.log` | 1,396 | `d3a82d365d114b9ea4f9372244570ef7ddbb369c74d0fd72f65c418f601c86bf` |
| `docs/evidence/stage14/build/build_exe_309.log` | 1,939 | `5002ef096f12c377647e72f5825de67a91f144fcd681e505238f15a707f20560` |
| `docs/evidence/stage14/build/build_exe_309_final.log` | 283 | `faebab82c0bbe5f59286b667d00147ed313cb7109fe545f45299b6bd5fd813d8` |
| `docs/evidence/stage14/build/build_exe_assets.log` | 1,247 | `173a19d3d81c6b5c7f67ff4bb0ba2d52fe558c3e06fcc904232b59dc648d9e60` |
| `docs/evidence/stage14/build/build_setup.log` | 1,851 | `b90ef2a0e19776adbd50b92c0f991cd10e70bc3d270735e645eab9c81df909ca` |
| `docs/evidence/stage14/build/bump-fix.log` | 495 | `88c2da4ae577ac4b7c5c5392df852b0b274176864f900b93c99803ce4d74d4d1` |
| `docs/evidence/stage14/build/bump.log` | 826 | `52c696f8b12791476de9b5fd165c5fc102802b6e7ce898ed4540554ea1208a45` |
| `docs/evidence/stage14/build/check-app.log` | 5,898 | `1e597354675ccfcfe0a02221a3b76201418bb4d44050290169a1be1c45434bf4` |
| `docs/evidence/stage14/build/live-download-ie.log` | 169 | `9ab508f7e9157924e73747a9f9597135544e2a8109b1e54af45a5f1ae5cd1fa3` |
| `docs/evidence/stage14/build/setup_hash.txt` | 76 | `1c1d7e6c4d4307a453b28454f9fba185c0eb41b0534dfcf431a0b1cc5ef1fd57` |
| `docs/evidence/stage14/build/verify-fix.log` | 69 | `c131c11eb8d55d4e0d815b31d0f1f1c58b7f9280c9cd9b85c7f8c860a265d3a3` |

## gates: 最终门禁日志（fmt/clippy/tests/verify-version/en-locale）与首轮 xtask-check 环境挂起记录

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage14/gates/clippy.log` | 107 | `ba80125c8fe2bfcc4c8cbfdf320e7bed814dbaf732d87d9c96738a37781c055d` |
| `docs/evidence/stage14/gates/first-round/clippy.log` | 938 | `9d82dd18c52f74d7c130d83fed453a68ab978eb583174f1ebdd653d9e07433ca` |
| `docs/evidence/stage14/gates/first-round/fmt.log` | 31 | `9a9a08d303c477a9f7f8d6f58f9b7f62646ad4b9f558160c37ebbc104cd8bd43` |
| `docs/evidence/stage14/gates/first-round/summary.txt` | 343 | `d53831533bccb112ea9f9d2e47cdb7a35a31a60f7188fc86bfa7f46518b5a73d` |
| `docs/evidence/stage14/gates/first-round/tests-en.log` | 104,446 | `61d48de1cc7a967e645583aa5a44cdf3d73edd15786c070b718c1718b5858041` |
| `docs/evidence/stage14/gates/first-round/tests.log` | 104,368 | `5e6364803aa5d7bea4fdc01f127aa7bc94756f500e7ba6045f5b2738940bb82d` |
| `docs/evidence/stage14/gates/first-round/verify-version.log` | 235 | `098f01563b65c4d23943255227e1994098434597bafc8a373b5243ae8d95207a` |
| `docs/evidence/stage14/gates/first-round/xtask-check.log` | 108,779 | `2539e5b4599fc5b601974f3a9b4c52b4e1e8569aac03ea34cc53ee9bb7f12942` |
| `docs/evidence/stage14/gates/fmt.log` | 31 | `11f06ab41358b3e6967a8f8e3f9ba1bcf3c38363822568224472f641d1fd7ac1` |
| `docs/evidence/stage14/gates/run.log` | 284 | `36bc2a7d255f5130e2303c756a52d88bb487a9c4700a9dd295681aa41a2d71df` |
| `docs/evidence/stage14/gates/summary.txt` | 283 | `c01e5683edf4f5fc40ebe460757f196ee888c498796e34273a581a4f47ad691d` |
| `docs/evidence/stage14/gates/tests-en-stage7.log` | 1,779 | `5bd969ffac19b364abd08f4c51f4deedcdc70c0b45a0bc30cba19f8f8f265f1b` |
| `docs/evidence/stage14/gates/tests-en.log` | 104,717 | `53895e02499cde2404d08afa1a06748b6c90e105e7e8b082873931f51cfba319` |
| `docs/evidence/stage14/gates/tests.log` | 104,368 | `97a8e2c752a25c21a3773f46c44a5c941c362c911cd0098f9d655236f92fc9ee` |
| `docs/evidence/stage14/gates/verify-version.log` | 235 | `47427a575be41aee091dd852b9596c91a987c75d1aa52018d0c7e95bfc3b70d6` |

## probe/ui-actions: GUI 动作探针 19/19（最终 exe）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage14/probe/ui-actions/probe-ui-final-run1.log` | 3,171 | `0b19b380545ecb3ebbd7579aa3a2bd383e272277ca535db20b5a18f122240f91` |
| `docs/evidence/stage14/probe/ui-actions/probe-ui-final.log` | 3,379 | `090a2d7faa03e153a3911cd43dae3bf4df40f379bd10322f3c172cff3cef3adb` |
| `docs/evidence/stage14/probe/ui-actions/probe_ui_actions_final.py` | 8,005 | `c201c1bf04f00de9ef7a4e0e075219019c0c506ccf15eb1f6765420be88c1648` |
| `docs/evidence/stage14/probe/ui-actions/ui-actions-final/01_main.png` | 39,636 | `f10159ae244112904ce22ff65959d2031c842633b42d72b057fd188be5621962` |
| `docs/evidence/stage14/probe/ui-actions/ui-actions-final/02_auto_checked.png` | 43,680 | `efb250b977784b17fcb55ffdf3ed0e2521ad6d8d33c9dda78c635fe62329a637` |
| `docs/evidence/stage14/probe/ui-actions/ui-actions-final/03_about.png` | 60,640 | `a28ce02a097a145736b49b3120b842fc6ff568e8dac7f0e287427ef938a76c58` |
| `docs/evidence/stage14/probe/ui-actions/ui-actions-final/04_manual_toast.png` | 67,279 | `f5404263c117571ac04d9fd57b58c01e7db57f421f141415f58878875753594e` |
| `docs/evidence/stage14/probe/ui-actions/ui-actions-final/05_device.png` | 62,192 | `4bac98db8bc4e774c6aef249fca0a8d3a483db0bbffd08eb4155ab691c1ba2ae` |
| `docs/evidence/stage14/probe/ui-actions/ui-actions-final/06_cursor_done.png` | 56,567 | `759ea782db659e285ed6d6f20491eeb660c62d28f3bf56d66ee59c409eb62f07` |
| `docs/evidence/stage14/probe/ui-actions/ui-actions-final/07_usb_driver.png` | 56,347 | `cfb8efcdcbc782311fb732b736c20bea958bb1392b63c5a68e486bf23cced809` |
| `docs/evidence/stage14/probe/ui-actions/ui-actions-final/08_linkspeed.png` | 57,280 | `2f1c242f3fe8aa7198457fffe100d50def0c3f4ce57f1abff59e74f8749283da` |
| `docs/evidence/stage14/probe/ui-actions/ui-actions-final/DroidExtend.log` | 1,188 | `99e8c664ba159d2e02dab5bda08ec25c2f33d6c160a4d6d35339679971c08fdd` |
| `docs/evidence/stage14/probe/ui-actions/ui-actions-final/cursor-report.zip` | 153,690 | `bc457db2ea030c06be81456445b52a3be43fe7ba73bb1dbfc18fe4645dfbd9dd` |
| `docs/evidence/stage14/probe/ui-actions/ui-actions-final/result.json` | 1,252 | `d6b7459667737e6dda7efbdbbcc55e75fa505c8dbf00119f1e3e79aee69b07da` |

## probe/linkspeed: 链路测速探针 8/8（最终 exe）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage14/probe/linkspeed/linkspeed-probe-final/DroidExtend.log` | 413 | `e278374bcb160a7c176d8d7cd4640cc856adfdfac926d089368a1aa3b6e1cf30` |
| `docs/evidence/stage14/probe/linkspeed/linkspeed-probe-final/after.png` | 57,280 | `2f1c242f3fe8aa7198457fffe100d50def0c3f4ce57f1abff59e74f8749283da` |
| `docs/evidence/stage14/probe/linkspeed/linkspeed-probe-final/device.png` | 57,278 | `43890a62c7536313edfcfa9e3b48e39d2974ec9a716c9646c4ac194a0d001d30` |
| `docs/evidence/stage14/probe/linkspeed/linkspeed-probe-final/result.json` | 572 | `0100d2ffbe0dea4a92cff4bd70e0495155d0f080eaa3c42de5ac991b54c5154d` |
| `docs/evidence/stage14/probe/linkspeed/probe-linkspeed-final.log` | 1,213 | `7a2b10522e484eb5445b726c8e1dfe320d44ad9722cc5dd64e7eabb1fdedee71` |
| `docs/evidence/stage14/probe/linkspeed/probe_linkspeed_final.py` | 3,175 | `9d1ec7af7fc293720fc26cd9922e74f71341d22a888977eaeac42740fbb30e6c` |

## probe/update-network: WinHTTP IE 代理/网络实测日志

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage14/probe/update-network/dx-update-live-dl-noproxy.log` | 815 | `818d836d5451914c44ce88f80a8b7862169fd7215345f6647b2bea6b5a66365a` |
| `docs/evidence/stage14/probe/update-network/dx-update-live-noproxy.log` | 915 | `80de006be37d6e1441123b1eda54ccf643a82f9f0ff19a6c8c68b146c2cf3150` |
| `docs/evidence/stage14/probe/update-network/dx-update-live.log` | 965 | `37fc3e55a5e00c8a7863c4b312391d32530b6f54b72cbb580f36991cd48c7f4e` |
| `docs/evidence/stage14/probe/update-network/dx-update-tests.log` | 4,323 | `c7d0793860e9d496fa495f113f2316c3e6390ff4f2c90f9f0920dc2a20818242` |

## update-chain: 真实更新链 3.0.9 测试构建 → 3.1.0（27/28，唯一 FAIL 为预期 N/A）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage14/update-chain/app-after/apply_update.log` | 217 | `aa3c5e57ecd9abe01f45ab8c9430265977aa8392c8d6e0726a3e2fc5c6205552` |
| `docs/evidence/stage14/update-chain/app-after/settings.json` | 1,130 | `c75f108e6315a7abe8a2c879ad2b82c96356a0fb4a9e90337f3bdac26182ad93` |
| `docs/evidence/stage14/update-chain/build_309.py` | 1,830 | `45f92fbedfbfbc9d70e355ebcd88c0db8eda396fda1209c1e3c65042e881f729` |
| `docs/evidence/stage14/update-chain/build_exe_309_final.log` | 283 | `faebab82c0bbe5f59286b667d00147ed313cb7109fe545f45299b6bd5fd813d8` |
| `docs/evidence/stage14/update-chain/probe.log` | 3,548 | `698ed1bfbcb4d663964123a9eb68cd44a0f0d30f949dbbb8749ae1392b949098` |
| `docs/evidence/stage14/update-chain/run/01-update-modal.png` | 113,501 | `4862fe71a01bba1551b8da990b3d3ab4096b90facd6cb262e1088a34b734833f` |
| `docs/evidence/stage14/update-chain/run/02-downloading.png` | 115,149 | `e24fad27864ba691b07868e5b0f11dbbbffe6a7c5067b5541d2bc57f802ca985` |
| `docs/evidence/stage14/update-chain/run/04-updated-window.png` | 39,499 | `879b25aa2e1dc6edde9c3e66a56d91c2fbe4d1c94d0eaa6e8545145cf7aecd4c` |
| `docs/evidence/stage14/update-chain/run/05-updated-main.png` | 39,499 | `879b25aa2e1dc6edde9c3e66a56d91c2fbe4d1c94d0eaa6e8545145cf7aecd4c` |
| `docs/evidence/stage14/update-chain/run/DroidExtend.log` | 807 | `8c01dcdd8aa36d82a633324dc67889641f9d77e0229ababad48a1497c38d1d59` |
| `docs/evidence/stage14/update-chain/run/apply_update.log` | 217 | `aa3c5e57ecd9abe01f45ab8c9430265977aa8392c8d6e0726a3e2fc5c6205552` |
| `docs/evidence/stage14/update-chain/run/result.json` | 1,741 | `31bed27d0799b50c7881204693f6e3c611134e7031c98836c74ad5f15156a911` |
| `docs/evidence/stage14/update-chain/run/settings.json` | 1,130 | `c75f108e6315a7abe8a2c879ad2b82c96356a0fb4a9e90337f3bdac26182ad93` |
| `docs/evidence/stage14/update-chain/run/stderr-309.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `docs/evidence/stage14/update-chain/update_chain_probe.py` | 12,629 | `990d18d1b0ddbab696dde7f91c843ee040783ccb8d950636d440dce30f4c0c9d` |

## e2e: 全量真机镜像测试 163/163（最终 exe）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage14/e2e/e2e-final-d8b829f3.log` | 25,221 | `552150ffdbf6fbbd3967084855ffc125dee32d2b6dd0ef462d45ac468c25cddd` |
| `docs/evidence/stage14/e2e/real-full/auto/auto.json` | 5,317 | `ef943f27dc0b578bd50a345128c5ce075930a0fa012f9ab742594a385593e2a0` |
| `docs/evidence/stage14/e2e/real-full/auto/auto_01_main.png` | 82,566 | `d96cd7b5d6c282d5c9015ac8655f7b9e174590d0cdb6687fb31cc9e9188b5083` |
| `docs/evidence/stage14/e2e/real-full/auto/auto_desktop.png` | 413,451 | `e4cf2475e6365a4c040e71854b7f57c7a40009436b44dfa8f22ab5dc4df88878` |
| `docs/evidence/stage14/e2e/real-full/auto/auto_phone.png` | 1,660,973 | `04fcef92e5f8bab7a74ee64f0c17149cb280d02b613677f0e00255f308fa9a5b` |
| `docs/evidence/stage14/e2e/real-full/auto/auto_window.png` | 128,699 | `9580076c4eaa052c675ddba1754424fbeaabf0be7b6824d4baffd999ce69db92` |
| `docs/evidence/stage14/e2e/real-full/minor1/m1_01_settings.png` | 41,242 | `f7c3ad210b21c698ec91883a730513bc5b36c153b2f42c118e3c33bea9c2eb73` |
| `docs/evidence/stage14/e2e/real-full/minor1/m1_02_boot.png` | 47,392 | `eaa5bda784d6bea9ee797c4f24ff6f397ebbe7a9e61ce8de084bccf3f671d6de` |
| `docs/evidence/stage14/e2e/real-full/minor1/m1_03_boot_on.png` | 47,668 | `9eb7a31f691466efffa2239faf0528ffe854a0245d1f5b57dc29ea0150667198` |
| `docs/evidence/stage14/e2e/real-full/minor1/m1_04_boot_off.png` | 47,388 | `163ad4f314efed14d568c890b9e1b7618c55a92cb26526aa63d34af51daf27fb` |
| `docs/evidence/stage14/e2e/real-full/minor1/minor1.json` | 3,546 | `38aafb9daa3185cee09b2e97013a1e982246218bc8b49ed3cb7a4c9ae5b5af5c` |
| `docs/evidence/stage14/e2e/real-full/mirror120/mirror120.json` | 6,803 | `3d7088ed1f828045daa6612983f32324f21d8e197ccd48c537a2b34724e1504b` |
| `docs/evidence/stage14/e2e/real-full/mirror120/mirror120_after_stop.png` | 127,845 | `0a52df20b2925d4eca3cbe9349f629e1c830b561fc0b84c12ae139152c45d15c` |
| `docs/evidence/stage14/e2e/real-full/mirror120/mirror120_desktop.png` | 418,641 | `f672b8d521376330bc62c0f69f1dcafe227ec658492da78c482d5de4bff7a11f` |
| `docs/evidence/stage14/e2e/real-full/mirror120/mirror120_main.png` | 39,456 | `68e9e6ab4afb9b4f8c9bf3363b78857e76471fdd5ea3340d4ff0f7b41aed22ed` |
| `docs/evidence/stage14/e2e/real-full/mirror120/mirror120_phone.png` | 1,668,564 | `a75d728c7d2ca1f5ca7cf4a2643052be398a8e1802515ecc781b315104a56df1` |
| `docs/evidence/stage14/e2e/real-full/mirror120/mirror120_phone_restart.png` | 1,638,443 | `2ddfd1f27072af32aa319690844e451a8e611d9dc0ffdba6b10d215047b51db2` |
| `docs/evidence/stage14/e2e/real-full/mirror120/mirror120_window.png` | 132,240 | `4b0453d6b02f0f13b7f52a2c065256397a57d22161d6aaa7ea8a02e6f9e76741` |
| `docs/evidence/stage14/e2e/real-full/mirror30/mirror30.json` | 5,549 | `a8adc1a1fea0fcb795832b4c6a14785ace2eb84138bd006da44dc4e3c891aeb4` |
| `docs/evidence/stage14/e2e/real-full/mirror30/mirror30_after_stop.png` | 124,276 | `4428279e4e91f918b973f2aabd678ad0ce3dc49558901a0360b728498d1c5d32` |
| `docs/evidence/stage14/e2e/real-full/mirror30/mirror30_desktop.png` | 414,915 | `bac0665bd155d538b0f3845f4b7b3efba9004fc33e2f3b22f95e4d009c13070b` |
| `docs/evidence/stage14/e2e/real-full/mirror30/mirror30_main.png` | 39,487 | `f34c4b9a15b0fe806e639b1303b368202f98a127ce7879d2191f03addc0d77e8` |
| `docs/evidence/stage14/e2e/real-full/mirror30/mirror30_phone.png` | 1,646,381 | `b0b14d3f4b202d0cf9e551d32c84549800801e62cce9d046888741956fc155d4` |
| `docs/evidence/stage14/e2e/real-full/mirror30/mirror30_phone_restart.png` | 1,660,030 | `7dbb52f8f088fe5276be38055fadc691b1ee8abf70bcc4b2023194005a48cd80` |
| `docs/evidence/stage14/e2e/real-full/mirror30/mirror30_window.png` | 127,932 | `13833c39e1d628e26b6ce43fe01203487fc879bd1a8043d78384d93040ca0d47` |
| `docs/evidence/stage14/e2e/real-full/mirror60/mirror60.json` | 14,171 | `df9977594abba4e42a4a84ec4f1855b7faaf0e496a47177f62fd46c4997a998c` |
| `docs/evidence/stage14/e2e/real-full/mirror60/mirror60_after_stop.png` | 131,111 | `92943b28c72005e7fce297b070ab0f2aba100416f2aac92332713e3ca2592eeb` |
| `docs/evidence/stage14/e2e/real-full/mirror60/mirror60_desktop.png` | 407,266 | `6e95a1387d3e68551d5e2712f8a90ef54e4eb7a8c31e9691900ad8725d373f54` |
| `docs/evidence/stage14/e2e/real-full/mirror60/mirror60_main.png` | 39,658 | `fd2b7b3f1b0b37e37e2df85b57b3fca6a8d1b4461e249f4043690273a9732e47` |
| `docs/evidence/stage14/e2e/real-full/mirror60/mirror60_phone.png` | 1,646,274 | `cb495384e104e117b8502e49f2b588d03cfd748a769dd9f42a9a13c4e37c1b92` |
| `docs/evidence/stage14/e2e/real-full/mirror60/mirror60_phone_restart.png` | 1,686,580 | `344ef3dafe4327eef7fae4949297611a12e6f75c17f179f764d18e0771b0ae60` |
| `docs/evidence/stage14/e2e/real-full/mirror60/mirror60_window.png` | 127,857 | `8475a6ef2bd1c8af6b83e65ec953c1b456efd9c5d80f5bc0ef1a423743c17b79` |
| `docs/evidence/stage14/e2e/real-full/mirror60/toggle_01_settings.png` | 41,242 | `f7c3ad210b21c698ec91883a730513bc5b36c153b2f42c118e3c33bea9c2eb73` |
| `docs/evidence/stage14/e2e/real-full/mirror60/toggle_02_device.png` | 57,312 | `03b25794e321b1c0f8250a515897e5329bfdc21980af5e48cbf700f65ea816ad` |
| `docs/evidence/stage14/e2e/real-full/mirror60/toggle_03_device_off.png` | 57,076 | `8e88df6604131aff960e19698916a025aa766f25e550190d705540975c86fafc` |
| `docs/evidence/stage14/e2e/real-full/mirror60/toggle_04_device_on.png` | 57,312 | `03b25794e321b1c0f8250a515897e5329bfdc21980af5e48cbf700f65ea816ad` |
| `docs/evidence/stage14/e2e/real-full/mirror60/toggle_05_main.png` | 130,948 | `7999a0e078b9efc47bdcbde4acd86358b135e8b13141ef09d68bfaea87bf5165` |
| `docs/evidence/stage14/e2e/real-full/summary.json` | 7,792 | `b02ce043fde8f054df9a7a927a14e86d6be6c7276038566f6fbb63ff8761cae5` |
| `docs/evidence/stage14/e2e/real-full/ui/ui.json` | 6,806 | `9aca502817fc802d8ae20eda5d5d85d6ae565bb23cba18518ac6871c660f9fd2` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_01_main.png` | 39,536 | `26a80850d5b82ba434b60803a1121968fe615e38df54eed047a8111d1251ab6b` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_02_settings.png` | 41,242 | `f7c3ad210b21c698ec91883a730513bc5b36c153b2f42c118e3c33bea9c2eb73` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_03_picture.png` | 38,851 | `6880c40b8b73c92f4ed62f41eb526edd991a6214d247e8da3e2b5ce4ba30055d` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_04_about.png` | 60,391 | `ee36f69629fc08556258ff72cebb8659229293fc33b48f044f39b5ad749a3452` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_04_boot.png` | 47,401 | `c074254aa3a85689efc2d56f17499d4b2947b5616a9cc61c247394f9ede046d5` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_04_codec.png` | 35,578 | `d3d644a021b485aac940627e85bd4ba8b32ecace4d951419ae9ea1d5351c208d` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_04_device.png` | 57,523 | `39f8e4490272df6bd723dddb5794341e9717a3523fbf6609dab7a698d9008ee1` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_04_look.png` | 25,244 | `71b6303a7f88531acc90ec495351da8ec835923b584b8399bc56631d340240c5` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_04_manual.png` | 41,582 | `77abd4ed73f75a4be5d7bd341340c9cfaee5fe32fef5572e9c4c5fa23a5bc05b` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_04_notify.png` | 39,930 | `47e06b9efb56f8a673c7f468cc3e55f38b729da7cd5a9b4eb0732b1b9edb8caf` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_05_about_modal.png` | 85,627 | `4d88a734f7c8a68e06762e38d330847555dd806da83fe06695640b3ca482507b` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_06_after_about_modal.png` | 60,361 | `76d3de063d8b452aab51804ceb45c8750798f93558d74f8d27ce31aa15256bc6` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_07_manual_modal.png` | 55,025 | `cde0f226f4dac6273169ef5e7d041d6d759d85b01386ef9e5832bd5e125cc15c` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_08_notify.png` | 40,039 | `9629dba9575bab90f59829dd58a8fe825466154ff2aa7a87a4899ef682e21b12` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_09_boot.png` | 47,393 | `3cf1aabf6cf6eb8640f87d417c95aa4e1e65364addaf5fca8aa4337153a5d507` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_10_main_after.png` | 40,775 | `f050522adce24696f627da9daca5a6f1f968f7fcc3f124c5d9ed0439b20c1f28` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_11_ask_close.png` | 54,371 | `2955487a620ed57d1f3c4e02dc483cc3a7257fb8c46bf1c7de6155d3c2f4362f` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_12_after_cancel.png` | 40,775 | `f050522adce24696f627da9daca5a6f1f968f7fcc3f124c5d9ed0439b20c1f28` |
| `docs/evidence/stage14/e2e/real-full/ui/ui_13_ask_close2.png` | 54,371 | `2955487a620ed57d1f3c4e02dc483cc3a7257fb8c46bf1c7de6155d3c2f4362f` |
| `docs/evidence/stage14/e2e/run_e2e_final.py` | 611 | `3e7361960c46ab486cd40dd1b5a383d96c864efd30f195776468fe5e4fadcd4c` |

## stability: 稳定性说明（本阶段未重跑 40 分钟）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage14/stability/README.md` | 701 | `00f3b66535eb379e9767b18d4ccbf0130595d1d2b0acc3da639bbac3f6ee89fc` |

## release: 发布时快照（README 中英 + notes-3.2.0 + 快照说明）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage14/release/README.en.md` | 107,738 | `6ff1f1a012b686b3e5a4da05c5029438ee6f5a84b00533c37d6796e0d033e513` |
| `docs/evidence/stage14/release/README.md` | 682 | `3da2cccebb2a48463af74de559c420de3352aa966580ef2ed36bb2eea940da2d` |
| `docs/evidence/stage14/release/notes-3.2.0.release.md` | 22,712 | `2486b811e985566705424717cbf1839e7ec5cc852f07678881018ad255a60b6d` |

## scripts: 探针/门禁/更新链/归档脚本

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage14/scripts/build_309.py` | 1,830 | `45f92fbedfbfbc9d70e355ebcd88c0db8eda396fda1209c1e3c65042e881f729` |
| `docs/evidence/stage14/scripts/build_stage14_archive.py` | 13,571 | `16f87a0c9cc6555d4aff7ccd896cf1b4091ccbd4ecb540a916b285a511efd064` |
| `docs/evidence/stage14/scripts/common11.py` | 26,770 | `7f08c9441ea1efc5ed2f2cf9b2af01d14945ad609e0dd45b8d5b4007d9628744` |
| `docs/evidence/stage14/scripts/harness11.py` | 10,297 | `971de20b67a0492ece257cb21d56e23d49f43a27c64ee13f4ca8b541659165c8` |
| `docs/evidence/stage14/scripts/probe_linkspeed_final.py` | 3,175 | `9d1ec7af7fc293720fc26cd9922e74f71341d22a888977eaeac42740fbb30e6c` |
| `docs/evidence/stage14/scripts/probe_ui_actions_final.py` | 8,005 | `c201c1bf04f00de9ef7a4e0e075219019c0c506ccf15eb1f6765420be88c1648` |
| `docs/evidence/stage14/scripts/real11_full.py` | 35,584 | `c85c74617e0b6305db83567b349b8789101dce53e285c0acb2c1cdda7faac00d` |
| `docs/evidence/stage14/scripts/run_e2e_final.py` | 611 | `3e7361960c46ab486cd40dd1b5a383d96c864efd30f195776468fe5e4fadcd4c` |
| `docs/evidence/stage14/scripts/run_gates_final.py` | 1,822 | `799e95e064fb7f5cde629ef55e0c5d5406ca3b4e5d514adba75c95e5f3d4618e` |
| `docs/evidence/stage14/scripts/safe_target11.py` | 1,412 | `92f0b917e79c35c81490373e695518f480fd61e58e5129a9307cc51545481a5e` |
| `docs/evidence/stage14/scripts/update_chain_probe.py` | 12,629 | `990d18d1b0ddbab696dde7f91c843ee040783ccb8d950636d440dce30f4c0c9d` |

## evidence 顶层

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage14/verifier-report.md` | 46,556 | `28decc6121f33ee0435a89a2cc82e734e356a883acbd6cdad131b54321ac13d7` |

## 报告: 中文/英文验收报告

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md` | 47,401 | `0003bd5bf07cd16d7902559d30b9714e06291b3bd1fb53f971b87dde98f0beb3` |
| `docs/阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md` | 43,563 | `767b9cf5313b669a99964959ab6c45b6db4df8183d0a195d9a6f92a2d2f4a13f` |

## 发布说明: notes-3.2.0.release.md

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `dist/notes-3.2.0.release.md` | 22,712 | `2486b811e985566705424717cbf1839e7ec5cc852f07678881018ad255a60b6d` |

## 冻结源文件: 源码/配置/ADR/README/日志/许可

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `.github/workflows/ci.yml` | 12,069 | `5bc4b17bef1112e1a7fbffb249ab5b27134762522ff0deb6aacf3957a16a5e7e` |
| `.github/workflows/rust.yml` | 2,885 | `76f16deed1ee6bd4c55e55609aa59d0986687ae18228018a742544d680249895` |
| `AGENTS.md` | 9,855 | `aa2069af2f1831b53de4b2f9080cde9223e60235822e17b3a18fb1657eb5ae64` |
| `CHANGELOG.en.md` | 702,848 | `1f2fe3b0bad20beb221a1f76bc58a2be26238158d210c822569015133c855d7e` |
| `README.en.md` | 107,738 | `6ff1f1a012b686b3e5a4da05c5029438ee6f5a84b00533c37d6796e0d033e513` |
| `README.md` | 94,800 | `4b151fb398647510c7c4a2bf05ca7b3177d5bf6404e5b4aa2ad8427f16d09f6c` |
| `android/AndroidManifest.xml` | 2,374 | `3e45ee14c4a917cadfc2f136746b8f1c9b4c041c6758a29bc5f67fe62bfb661b` |
| `docs/ADR.en.md` | 155,909 | `c6632810443fa44a65d26cc699f96ac19416fe83181aaa632858eb07dc79d3ee` |
| `docs/ADR.md` | 141,048 | `3c6169ffd36339c91fb46ed73902591605b4325ab12bd7b5a7d0eec0437a3179` |
| `rust/Cargo.lock` | 66,599 | `69baafb4c3614df8749c76bf3ba027f9874204135420d343dec6ab8c0384b1f6` |
| `rust/Cargo.toml` | 3,067 | `8ddf1a76e86b0cbbf6687c6003a3eb94095c44ad68d6eb18a76250168470cc72` |
| `rust/README.en.md` | 22,249 | `d7b228a30e076f55720d75f3053b7ac68a81f28c9d9a68f5b8bae802ff0cec7a` |
| `rust/README.md` | 20,821 | `ee52a5043b469a0fc87629ad7febb5fb8cfc26680dd558e6f2050ee74db252cf` |
| `rust/dx-app/Cargo.toml` | 652 | `2d28c1d05e8288401d7908ee3cf474aef9d7836942f1069cb044e5938e62964c` |
| `rust/dx-app/assets/about_en.txt` | 1,182 | `09886a8c011129c804ac240cf7b30ff941e5c0ea78cdff57639f20a61f468744` |
| `rust/dx-app/assets/about_zh.txt` | 1,225 | `30b9ad2487b81e46151a996c35a652976daa411e4f5ac26a23162ceccfa424ae` |
| `rust/dx-app/assets/changelog_en.txt` | 13,814 | `25249a9201477f54c39877960a01f7cec29b957ec3f10e3fc1962250d6feca05` |
| `rust/dx-app/assets/changelog_zh.txt` | 12,712 | `d77c3484933e5ec1862c25bab16bd18d69d8d666268efa2a6d588b0d6ae92db5` |
| `rust/dx-app/assets/manual_en.txt` | 25,485 | `5c9bd142579be0e19035cafc08508f6973e12a500e6c51e3154bd7c1188c9c79` |
| `rust/dx-app/assets/manual_zh.txt` | 23,226 | `694002e22118576052bea560330371eba9a01f1a50b72b91e14b0bfd362110ac` |
| `rust/dx-app/src/cli.rs` | 58,311 | `b9bab9798632a52b68afba3f2b776468275b3c347cf91000d56e07e7036362ba` |
| `rust/dx-app/src/cli/gui.rs` | 157,861 | `d7818f4577222df46317de8131c73dc5cdd14617303ddce4f09efa3dd0d73be5` |
| `rust/dx-app/src/cli/tools.rs` | 81,741 | `c01d94e25e8122087d4ee597faadd5f3a28aafdc295085aaca4c59977166fa03` |
| `rust/dx-app/src/main.rs` | 1,924 | `d4ab2ac1ece886042b611b2cada76820a3f82dff9fbe6690d74a3b9cc6f02afb` |
| `rust/dx-app/tests/stage7_cli.rs` | 51,482 | `9a7aef47ab8fc54bacb6469f49ba21b313a4cef3b6952df0560046000dfecc27` |
| `rust/dx-core/src/settings.rs` | 114,376 | `8f7d1c20bcc2d92a7458548312a968a1ff3645b5402e99209a0738d93eaef735` |
| `rust/dx-shell/src/bridge.rs` | 32,733 | `20f73e84b20f862f6d95b62ba3dcbe4d29587d90c0a39c52aa8c161b7f5475bd` |
| `rust/dx-shell/src/gui.rs` | 29,468 | `432d774dfeb0e6a195d4f2f8572ccf1df76cfd1027d1cbee506e84d0af24b8cc` |
| `rust/dx-shell/web/app.js` | 53,561 | `dbefc2ea8b6f7ab2eda33b5e3dc893deb0dd934700d0ab229c85a66b2f814dab` |
| `rust/dx-update/Cargo.toml` | 411 | `be5c7f2a23894ee0a9207a3063078afe90139fa3d5432fd171a832bbb9ac4899` |
| `rust/dx-update/src/http.rs` | 22,692 | `1a297417218eb7e40fd92f9501af805301f096aa8a78a628cbe77cae7abcbbe4` |
| `rust/dx-update/src/install.rs` | 22,253 | `fdbc0e98022985186c62b33ee6c9ca51942a2f479ae0fc47a7cd52f53ba40ab2` |
| `rust/dx-update/src/lib.rs` | 41,991 | `638c39f463771dc2223ae2546e447c414dbdea7e9b348e32abb57de0af60da07` |
| `rust/dx-update/src/tests.rs` | 49,123 | `2c4dc5dc9316829f3dc7ea49a18ae40b1f03b1a974cb01bbbc389fe0644b16c3` |
| `rust/dx-update/tests/fixtures/mock_update.rs` | 874 | `b798a1b1369637c1f5704142f046eb3f08859b94b24c8bbd1e3704cbdf09ed2f` |
| `rust/xtask/Cargo.toml` | 445 | `07a311df82aff2f800b7ab15a4e04fedd6895427f7f21e9cfa7c3d588ff0630c` |
| `rust/xtask/src/autorel.rs` | 58,262 | `4a0db179a86c3d1212dfa74d23ae0ea84ebf31d91f626449d466cc6f227c292e` |
| `rust/xtask/src/build.rs` | 74,690 | `302b9e4797cc5c221d0ac5ac0f8bbe0f5dbfed5214bda3474344f17ec4e32d3c` |
| `rust/xtask/src/main.rs` | 66,308 | `1aefa94d4e238c5a9175fdab8d2b31a3a6a5b4495bd21d26ffff282e12ad70f2` |
| `rust/xtask/src/release.rs` | 114,799 | `1392a6c1b4410f89fbe81986a8e4cc660e031eef0c3763a648e837362fce7948` |
| `rust/xtask/tests/stage9_packaging.rs` | 27,325 | `a932f7424baeff69d222d40ef2f309e1c62d121e19b1b62327ebbae2968b910a` |
| `tools/installer/DroidExtend.iss` | 27,800 | `a9f8ead06b071a4d277ba562c576f3708b63d40d199233252b1d36bc377fee61` |
| `tools/toolchain.lock.json` | 1,855 | `3a94b88769f7cd6841b4666ce7ffb8d39a02aeb56ff15e562194db69e5298b15` |
| `开发日志.md` | 642,765 | `0158a220670d41632af6dd64e4870aa812b67dad51ecfede85cc9c0133068911` |
| `第三方组件许可.txt` | 13,916 | `b6b5046a2356e67714a905007d106e086835d849ac326baac2ecec3eec83e731` |
