# Stage 11 Evidence Index — DroidExtend 3.0.1

阶段 11（原生工具链与 3.0.1）验收证据索引。由 `docs/evidence/stage11/scripts/build_stage11_archive.ps1` 生成。

## 摘要

| 项 | 值 |
|---|---|
| 生成时间 | 2026-12-19 17:48 |
| 归档载荷文件数 | 217（另有 SUMMARY.md、EVIDENCE-INDEX.md、INVENTORY.txt 与 MANIFEST.sha256） |
| 归档载荷总字节 | 23,810,329 |
| 仓库 HEAD | `9b92e4f`（分支 `rust-rewrite`；阶段 11 改动未提交，发布后以 release commit 为准） |
| 目标版本 | 3.0.1（稳定小版本；versionCode 77；24 处版本字面量） |
| 独立验证 | `verifier-report.md`（17:34 最终定稿，40,706 B，230 行，SHA-256 `8AEEAB04…399A`，PASS（本地可验证范围，带边界），BLOCKER 0 / MAJOR 0） |
| 发布事实 | 发布前快照；发布后回填 docs 报告 §5.2 与 `release/release-record.md` |

## 分组统计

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

## build: 产物/APK 对比/构建日志

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage11/build/all-build.log` | 14,710 | `cb87658624b9a1f81608530b9cb0c3a2fa8c2f652f8051db8bea3db424b706b4` |
| `docs/evidence/stage11/build/apk-compare.txt` | 2,042 | `3dd55c802ee3b50b1a735388722e915d419e51ac93f11ebb31dcf4db9d9a9030` |
| `docs/evidence/stage11/build/artifact-check.txt` | 2,923 | `4eb67832226044d8234585ad65d12dfcc8a2e6de0e6fcd9d6e19502fd1bbb43d` |
| `docs/evidence/stage11/build/build-all-final.log` | 15,022 | `8ffe4956ddc983d2c60f9a6f7f71c81c100a890b1351206859d6e9a1e8a1a587` |
| `docs/evidence/stage11/build/dry-apk-rust.log` | 3,092 | `2e4eeb62ab85de33044a7063ed331ece85f2b31fde0a7dd528f00ad0eff32757` |
| `docs/evidence/stage11/build/dry-exe-root.log` | 2,072 | `a2fac3aa31e6cd4bd0f7e971720750f1775920829ade9f96ebed72aadb4e1133` |
| `docs/evidence/stage11/build/dry-installer-json.log` | 4,040 | `c301b6574f959bf72bd3f184170493961a064b5f84212f14b6c5505ff398ba43` |
| `docs/evidence/stage11/build/exe-build.log` | 9,500 | `2f3508e869618b9d2ea93c5e933cb4c31630ccaa4462501d8dae920a0f987557` |
| `docs/evidence/stage11/build/installer-build.log` | 2,666 | `446de3b5fcad362e24ba9e1d0cdef4dc4a9070ef64541b070f89087a24cf74d1` |
| `docs/evidence/stage11/build/ks-missing-dry.log` | 2,848 | `6f094efa1edce7163c5b64075352530c51962c70f301472325b23d94598426a1` |
| `docs/evidence/stage11/build/ks-missing-real.log` | 3,390 | `5d6e5687aa8580a7326d796815f41acebd3a3ab7cca552f2e33d9fdf205c42f2` |

## e2e: 3.0.1 真窗冒烟

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage11/e2e/logs/smoke-happy.log` | 341 | `804c98c9d609bf4733eb53879eafcbfff69ba2a4aabc70bfd5415a35aa8f0605` |
| `docs/evidence/stage11/e2e/logs/smoke-run.log` | 3,009 | `1daaac5e7e155080aa8290e94a91372165f225b25c30c564bb598cf84186035a` |
| `docs/evidence/stage11/e2e/logs/smoke-start.log` | 1,855 | `f793a0efbf56f0a728bceaea606cfe4c5d08b74ef4ccfbc90c9582027371ff9b` |
| `docs/evidence/stage11/e2e/probe/01_main.png` | 51,045 | `f84672841e805cd63bfc1cae17c422786359b6286119a4edd71c8b73e87b721b` |
| `docs/evidence/stage11/e2e/probe/02_gear_click.png` | 41,184 | `cb476e49259e6e861eb6cca3b83e5f786d76ebedd3a3b1fb98dd20f29b6d953f` |
| `docs/evidence/stage11/e2e/probe/03_boot_page.png` | 39,954 | `6803bf7672c8bdc15531e39c2ae4f8abe70f3e6da14afe335431b9252bb9c37c` |
| `docs/evidence/stage11/e2e/probe/04_about_settings.png` | 60,250 | `56f587078f8e92af1ce65fcbc62d548fe5496eee66a16c1faf0a6e652c9149ab` |
| `docs/evidence/stage11/e2e/probe/05_about_modal.png` | 84,228 | `4eb607fbb849e1ce990f920845e713a129534c14c0318bbaf2a2de2c02affc2f` |
| `docs/evidence/stage11/e2e/probe/06_after_outside_click.png` | 60,252 | `a688d76fa34f5a02176b89a20aad6ab23b95e26ed70c99b22c4b4edd31c122f7` |
| `docs/evidence/stage11/e2e/probe/07_manual_page.png` | 41,536 | `907b4e01bfbb3cc7e998111b3c525f27025b7caa171919b6a7dde145d27dda72` |
| `docs/evidence/stage11/e2e/probe/08_manual_modal.png` | 54,941 | `db86d70437af7980fe33c50e76818fac98d5a5a1b99a9c198c7062fee2accfe9` |
| `docs/evidence/stage11/e2e/probe/probe.json` | 4,102 | `7ec93c6ea8dabc04ab78a4dc02169d59dac0967ab5aae565c2349b37103efa7e` |
| `docs/evidence/stage11/e2e/probe/probe.log` | 722 | `09bedb881faaa5f812d1f66c5990b5788cacd05ac5ee1d5de38d1dc907ae11f3` |
| `docs/evidence/stage11/e2e/probe/start_modal.png` | 89,741 | `fd2b5eca592f6d2e9207d1358554bca43d5eef3f225f1a993ab911dd172fe8a9` |
| `docs/evidence/stage11/e2e/probe/start_probe.log` | 773 | `a022baefc38720337c6aa3f9b54eb9d910176486e5dcae1e7941ec4740332667` |
| `docs/evidence/stage11/e2e/probe/start_probe_after_quit.log` | 857 | `0b9f6689a09029bd488e88b4d385a477e66f8e5e32cf498c8a45313eab56fc7c` |
| `docs/evidence/stage11/e2e/registry_after.json` | 2,737 | `e229108816b9bb2a3ad9e5f382ff879b688b52e4ded7e0d784e2b89b850e7075` |
| `docs/evidence/stage11/e2e/registry_before.json` | 2,737 | `fd10fc317f2488d3bcb6c5b5f4d8b9d5b6e2cc66083933aebe7a5182204634bf` |
| `docs/evidence/stage11/e2e/registry_test.json` | 14,561 | `477019d33b4c6e35bbbda3d63c04fa55ceb3e3b1ea4c21f2840e3b39fd0efb20` |
| `docs/evidence/stage11/e2e/screenshots/01_main.png` | 51,741 | `3642f9a32da3a518bada9d4a1927e1b59db5212a44c21400c921d22f02e02f3a` |
| `docs/evidence/stage11/e2e/screenshots/02_settings.png` | 41,216 | `702a128c68c7f7bcfd5d345906d03812d2b5dda7fefb23a903801f66c4da3dcc` |
| `docs/evidence/stage11/e2e/screenshots/03_boot_page.png` | 39,954 | `6803bf7672c8bdc15531e39c2ae4f8abe70f3e6da14afe335431b9252bb9c37c` |
| `docs/evidence/stage11/e2e/screenshots/04_about_settings.png` | 60,250 | `56f587078f8e92af1ce65fcbc62d548fe5496eee66a16c1faf0a6e652c9149ab` |
| `docs/evidence/stage11/e2e/screenshots/05_about_modal.png` | 84,228 | `4eb607fbb849e1ce990f920845e713a129534c14c0318bbaf2a2de2c02affc2f` |
| `docs/evidence/stage11/e2e/screenshots/06_about_modal_closed.png` | 60,252 | `a688d76fa34f5a02176b89a20aad6ab23b95e26ed70c99b22c4b4edd31c122f7` |
| `docs/evidence/stage11/e2e/screenshots/07_manual_settings.png` | 41,536 | `907b4e01bfbb3cc7e998111b3c525f27025b7caa171919b6a7dde145d27dda72` |
| `docs/evidence/stage11/e2e/screenshots/08_manual_modal.png` | 54,941 | `db86d70437af7980fe33c50e76818fac98d5a5a1b99a9c198c7062fee2accfe9` |
| `docs/evidence/stage11/e2e/screenshots/09_manual_modal_closed.png` | 41,536 | `907b4e01bfbb3cc7e998111b3c525f27025b7caa171919b6a7dde145d27dda72` |
| `docs/evidence/stage11/e2e/screenshots/10_update_modal.png` | 92,929 | `aed6965de7ff74cb1954c089ae0d7fed34cd794e7c6ccb811433990ac2cf092b` |
| `docs/evidence/stage11/e2e/screenshots/11_after_decline.png` | 112,003 | `ca789f8db372a0dd8ee865f00344c8ebcac39d6a126e765565fb48ab7390ca98` |
| `docs/evidence/stage11/e2e/smoke.json` | 13,628 | `805edddcf40820404fe881e71d736e692b4df66c5caf02fc9b02a7fff018a177` |

## evidence 顶层: 索引/摘要/独立验证报告

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage11/verifier-report.md` | 40,706 | `8aeeab040f12ad0ec7f83458996b61ef3876c7798638f73852fb2eeb909e399a` |

## gates: 门禁日志（16:45–16:46 最终）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage11/gates/build-all-final.log` | 15,022 | `8ffe4956ddc983d2c60f9a6f7f71c81c100a890b1351206859d6e9a1e8a1a587` |
| `docs/evidence/stage11/gates/cargo-test.txt` | 95,241 | `0c683f3894e8791629fa819347f9fa08a3e7231c8c7f986c2cb1e59c288b1881` |
| `docs/evidence/stage11/gates/clippy.txt` | 216 | `167003f91a77e05dfeaba2992a0c14c588902262f956d6aa8a6855e87b1daa66` |
| `docs/evidence/stage11/gates/exitcodes.txt` | 212 | `927de4b6dd2a5ffba837c0733f45004a2cf6e2c76a84f8c8f8bdf7ee647c09ba` |
| `docs/evidence/stage11/gates/fmt.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `docs/evidence/stage11/gates/run_gates.cmd` | 1,117 | `0fbb2c05fed46e73693afe8fb06916ecedffa8b9d500aa5fab96732b3e55bfe4` |
| `docs/evidence/stage11/gates/run_gates.py` | 1,140 | `0afef488e6c201372dda3e35646b6b597dc8bbbc1079d181e9df3fe9e0cf1f23` |
| `docs/evidence/stage11/gates/verify-version.txt` | 65 | `77551fe5bd47a36f57d955dcb5b905c94f5a30a8c60098d0b3baae13cefaacf1` |
| `docs/evidence/stage11/gates/xtask-check.txt` | 99,476 | `4265c7b5a4992adec4be655c8b56d7210ecd3dec207300198bd6d42de9f8957f` |

## minor1: MINOR-1 真实注册表证据

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage11/minor1/b_01_after_startup.png` | 58,140 | `acf99fdcd5db2a11611116977b4638a1d8f933b12b629447ee72db39a71b8fec` |
| `docs/evidence/stage11/minor1/b_02_boot_page.png` | 58,140 | `acf99fdcd5db2a11611116977b4638a1d8f933b12b629447ee72db39a71b8fec` |
| `docs/evidence/stage11/minor1/c_01_boot_before_toggle.png` | 58,533 | `1fc093946d858c96f44bb6ceb7121a8d39d346eac2522edc6db22f4af088714d` |
| `docs/evidence/stage11/minor1/c_02_after_enable.png` | 58,633 | `9baedeb7779422de9a0c91202973ff5193677d10c9ea13e1eddc9351d3bcd7ee` |
| `docs/evidence/stage11/minor1/c_03_after_disable.png` | 58,633 | `9baedeb7779422de9a0c91202973ff5193677d10c9ea13e1eddc9351d3bcd7ee` |
| `docs/evidence/stage11/minor1/registry_after.json` | 2,737 | `e229108816b9bb2a3ad9e5f382ff879b688b52e4ded7e0d784e2b89b850e7075` |
| `docs/evidence/stage11/minor1/registry_b_gui.log` | 501 | `3e4938336dc654ef71e9997c6cbb37dd03b6e08d6c7e5cf03f83034d23f25e3c` |
| `docs/evidence/stage11/minor1/registry_before.json` | 2,737 | `fd10fc317f2488d3bcb6c5b5f4d8b9d5b6e2cc66083933aebe7a5182204634bf` |
| `docs/evidence/stage11/minor1/registry_c_gui.log` | 502 | `ad9dd374071ca5c11ef80a40476f8e29b1fcee5517a500df18613be62d2832e5` |
| `docs/evidence/stage11/minor1/registry_run.log` | 2,478 | `6a58a86f2f7a12bb6c4d0260ea6805540ce35b5b017305fcc69a2c68fd91336d` |
| `docs/evidence/stage11/minor1/registry_test.json` | 14,561 | `477019d33b4c6e35bbbda3d63c04fa55ceb3e3b1ea4c21f2840e3b39fd0efb20` |

## real-device/real-device: 首轮真机回归（13:34）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage11/real-device/real-device/logs/host-before-stop.log` | 2,385 | `1dea4db6c0e78e9a25239052823da87731999b1541bb93324bb1a6c64d739b56` |
| `docs/evidence/stage11/real-device/real-device/logs/host-full.log` | 2,804 | `ec7c99c342a58304c3ee7e8ed89e6cc3cd9946d471ec644486023b3b8e40932d` |
| `docs/evidence/stage11/real-device/real-device/logs/real-run.log` | 1,621 | `689dd21cd8d5d6ede3bc1e06c2f0ee9a2dcf6207d9d3ba26a3866cbf866d48e6` |
| `docs/evidence/stage11/real-device/real-device/real-device.json` | 5,763 | `017ed780187999b781fd31c0dadac7a47f8fdc60dacdee54060b4c6bac65bf49` |
| `docs/evidence/stage11/real-device/real-device/safe-events.jsonl.ready` | 17 | `26143b83291e2ff223a4cd61bfa396648f7109a00636a75c9352b67298719395` |
| `docs/evidence/stage11/real-device/real-device/screenshots/01_main.png` | 52,511 | `1f132c301ed392106c1eb7b0b32c4adcf77d4956ac277e2debaa205605b4592f` |
| `docs/evidence/stage11/real-device/real-device/screenshots/02_streaming.png` | 127,364 | `fd45488c6cc0658ecc2040506336b58679704ff74f139492d694bf04926c9768` |
| `docs/evidence/stage11/real-device/real-device/screenshots/03_streaming_late.png` | 128,705 | `2e9552be857694d1af508e824d4e0160226ef0860abe65cf719f6ab06e6d772e` |
| `docs/evidence/stage11/real-device/real-device/screenshots/04_after_touch.png` | 131,690 | `4684010acdee302659116505c3153d794333c5a58801001766a86c91d1d4edc5` |
| `docs/evidence/stage11/real-device/real-device/screenshots/05_after_stop.png` | 124,494 | `2ae7023f76d8990f0e969d3ac1adfbdc3a1c250d622eb202ddb8c2029e865b21` |

## real-device/real-full: 真机多轮完整回归（6 阶段 163/163，summary.json、round-all-final.log）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage11/real-device/real-full/all-run.log` | 48,526 | `a7e311cf90d72a5f17e8990c906ef4c5288b7827693edb52c0bd456f7d9ee9a0` |
| `docs/evidence/stage11/real-device/real-full/auto/auto.json` | 5,080 | `2db4acea5ef4572892a996239a0bf11a318364a79eefcd664f69c3f73fcfad34` |
| `docs/evidence/stage11/real-device/real-full/auto/auto_01_main.png` | 101,610 | `74c5fa2cf27df788000f0c7695de8e8054eb7c6d993305959d0dd7cee546c44b` |
| `docs/evidence/stage11/real-device/real-full/auto/auto_desktop.png` | 438,209 | `f5f00c0bfe8e3cfbe1e57ab372df8967fbe3946ecb605b31275fd2334a7f9a01` |
| `docs/evidence/stage11/real-device/real-full/auto/auto_phone.png` | 1,618,967 | `599d47ca70764e491398d30e34d0e603f45ce752b3291709dc7edd7a188d184c` |
| `docs/evidence/stage11/real-device/real-full/auto/auto_window.png` | 131,838 | `f7c19cd8a75c02e53e5972696b4e263fc355d6c65c7fa950a383bdfa4a474545` |
| `docs/evidence/stage11/real-device/real-full/minor1/m1_01_settings.png` | 41,183 | `32cc8b475c9bc3c6b7c81abca21fb528e72485d19c4e9a71bd7116122afad696` |
| `docs/evidence/stage11/real-device/real-full/minor1/m1_02_boot.png` | 39,938 | `e6dd535ea275b1b780d85fc9e46e89ef11b947a9af4c865f6ee721ded036680d` |
| `docs/evidence/stage11/real-device/real-full/minor1/m1_03_boot_on.png` | 40,218 | `94d92e4750188614ea58625debf56be1172ba9ef46ca582c8cbb10206f8fe471` |
| `docs/evidence/stage11/real-device/real-full/minor1/m1_04_boot_off.png` | 39,951 | `5d1b976bd11ded4abfc9eb4d34956c69580de0edd02dc606f2bc9b7bdf45d9fd` |
| `docs/evidence/stage11/real-device/real-full/minor1/minor1.json` | 3,574 | `f71ba49cc355ebeafba2ae8d33174d856c6ed448b1b6480bec2fb41ee543834b` |
| `docs/evidence/stage11/real-device/real-full/mirror120/mirror120.json` | 6,792 | `c543d505090ad616e1e20315600a889572a339b5f41e0d871b20f940c596c6c9` |
| `docs/evidence/stage11/real-device/real-full/mirror120/mirror120_after_stop.png` | 129,881 | `799ff1f92ee8fbf0f22ebe2cb61e10b4e7bcf14016968362077d6ebc37dbd383` |
| `docs/evidence/stage11/real-device/real-full/mirror120/mirror120_desktop.png` | 436,820 | `7a019f170751c8a9b82a53f9303ecc8a275920ca72458544a5878b28ef546a8e` |
| `docs/evidence/stage11/real-device/real-full/mirror120/mirror120_main.png` | 53,746 | `0884f02fe9e923bf417d3fd67736547063e802b90d710ce69d36864a5646c866` |
| `docs/evidence/stage11/real-device/real-full/mirror120/mirror120_phone.png` | 1,660,680 | `bde699c3ea5f1e0e6fef8ed928ed9f01f1e95fda5d8f7ddc7ebd3f420f94fb4f` |
| `docs/evidence/stage11/real-device/real-full/mirror120/mirror120_phone_restart.png` | 1,630,613 | `f4abf33b13feb41f97e17209358f39a0d81379249208b790abde19e3af6e6604` |
| `docs/evidence/stage11/real-device/real-full/mirror120/mirror120_window.png` | 133,871 | `f5a39ca09d3ca37a4c4e83c422e87b7a3aa6eed46c4a5de16510f8316f9dae48` |
| `docs/evidence/stage11/real-device/real-full/mirror30/mirror30.json` | 5,549 | `b781acf6ab35a534a97514261a2f6378bc16460eec07a0f625df68811754a0db` |
| `docs/evidence/stage11/real-device/real-full/mirror30/mirror30_after_stop.png` | 128,584 | `5a3657036b3b6b5374ae4fce144f1603f26bef78c4d414b329801ba642e916a9` |
| `docs/evidence/stage11/real-device/real-full/mirror30/mirror30_desktop.png` | 448,461 | `a433f51582ca5546334ccaabc8dd717f1057aabea4d5c9212f21b9381e277c05` |
| `docs/evidence/stage11/real-device/real-full/mirror30/mirror30_main.png` | 53,945 | `1fbf6d4d1860b394a8e4cc215927a621434a2a8997689f7e07912c18ba317d2c` |
| `docs/evidence/stage11/real-device/real-full/mirror30/mirror30_phone.png` | 1,616,242 | `bb24a27e50f4780dccf0c28364979ba626d50a7de40abf8c44f45c36aab0cf64` |
| `docs/evidence/stage11/real-device/real-full/mirror30/mirror30_phone_restart.png` | 1,598,510 | `62ffef17f4b35b3a1641cbfe4adfb3190451d6116b4e7933711cf5d61c50d374` |
| `docs/evidence/stage11/real-device/real-full/mirror30/mirror30_window.png` | 132,340 | `3a72ca06bb9de1c9550ef60086798725ed3204f3de655e1a2f32fde9260e5c82` |
| `docs/evidence/stage11/real-device/real-full/mirror60/mirror60.json` | 14,627 | `67fd4470acc6f0fcade07ec5e9bd88a271584524ddc4447c0d9fc8ac7380fe39` |
| `docs/evidence/stage11/real-device/real-full/mirror60/mirror60_after_stop.png` | 135,585 | `ad453171151b4f5fcd5d2b4c877c4d6c4f0106896d510bb7a968de4032cb3018` |
| `docs/evidence/stage11/real-device/real-full/mirror60/mirror60_desktop.png` | 446,166 | `0c8006b09d9ac87eb77a26bc13dfe6a7d23a2360db31bd25042d62776d263e30` |
| `docs/evidence/stage11/real-device/real-full/mirror60/mirror60_main.png` | 54,188 | `711ad40eb6bed62e95d490fedb976ddae41583f24fe338b7246832c5e662307b` |
| `docs/evidence/stage11/real-device/real-full/mirror60/mirror60_phone.png` | 1,646,548 | `62911331acb138cabbada885c60780863a29807212ef4d835ac660fabd0c67a0` |
| `docs/evidence/stage11/real-device/real-full/mirror60/mirror60_phone_restart.png` | 1,647,387 | `b324d69de2c01f12e257e799815b7006f28b02c8d6fef51000247d6da8205612` |
| `docs/evidence/stage11/real-device/real-full/mirror60/mirror60_window.png` | 132,274 | `e9250fa4624a5b53917c62431fac410e37924d28c52c24b31d9314fdcfbc63df` |
| `docs/evidence/stage11/real-device/real-full/mirror60/run.log` | 14,302 | `909eba9706fafdb2cd082007b736dbe89e8deec39f913a0b0367b4c6796414a3` |
| `docs/evidence/stage11/real-device/real-full/mirror60/toggle_01_settings.png` | 41,184 | `cb476e49259e6e861eb6cca3b83e5f786d76ebedd3a3b1fb98dd20f29b6d953f` |
| `docs/evidence/stage11/real-device/real-full/mirror60/toggle_02_device.png` | 57,251 | `67683bb1fda4d09ffb0576c3e2d0aae05b46959f0842d42660a173848e8485b1` |
| `docs/evidence/stage11/real-device/real-full/mirror60/toggle_03_device_off.png` | 57,012 | `5ac358533d6d3859fd9fadc35ef0f5011994578228fb34b538627c6723e52fdb` |
| `docs/evidence/stage11/real-device/real-full/mirror60/toggle_04_device_on.png` | 57,251 | `67683bb1fda4d09ffb0576c3e2d0aae05b46959f0842d42660a173848e8485b1` |
| `docs/evidence/stage11/real-device/real-full/mirror60/toggle_05_main.png` | 135,400 | `4ba9dbf937336c797ad85701c79fcdd69a033af3b172e0392f9fabbfafa21ba2` |
| `docs/evidence/stage11/real-device/real-full/rerun-1.log` | 24,292 | `0f1c6bccddf1296910e083c9602f33c6771b7188d6a3b27155c9b5ab2dee03a7` |
| `docs/evidence/stage11/real-device/real-full/rerun-2.log` | 21,164 | `f8b60a5c7b9ba8750eb52bb12a8f8678b8883f21a4b5e5f1cc4ed253425d427e` |
| `docs/evidence/stage11/real-device/real-full/rerun-3.log` | 13,770 | `4f3fe793d4afb3e3b5046c930a6046a0f3f9a279fd27d992e41444e2e7e6945f` |
| `docs/evidence/stage11/real-device/real-full/rerun-4.log` | 14,302 | `c51d0af9d0f99e6d0da4aa58990e2fd866483e3b715cf4662a215ea9ae4bae98` |
| `docs/evidence/stage11/real-device/real-full/round-all-final.log` | 50,676 | `0de03eafa543e43712cdede59f268d52ca832a4fdd1f834abe50964f26ad568c` |
| `docs/evidence/stage11/real-device/real-full/summary.json` | 7,792 | `9d2013623d452e33a40f60f4f12a5b57cf294e318add22633700561273d7bceb` |
| `docs/evidence/stage11/real-device/real-full/ui/ui.json` | 6,813 | `04d951a92dbec68726669780ca8c49d63c9589d9e506f43059faac279db5f8e5` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_01_main.png` | 53,987 | `c4067fe833a707ac95e0982e7267c43f147a2bf7bd9f5dfade5d0f7c673a3b30` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_02_settings.png` | 41,183 | `32cc8b475c9bc3c6b7c81abca21fb528e72485d19c4e9a71bd7116122afad696` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_03_picture.png` | 38,794 | `87091857bc5eee335d703f683c35ff5185e1106e1c91c34a2e08614150039d63` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_04_about.png` | 60,257 | `492f5215b86ec4f1cd53ece65e0e2032eb6a8c17c58d91a7fd3393e99e96732e` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_04_boot.png` | 39,959 | `a71977bc43383845e7b0a27d8a3f260e6e42ce9607745c4d2984b4527e46bc61` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_04_codec.png` | 35,515 | `ee5fb76d9d06bd6f174b598cad69700957fbb0bb52875098a10989155bef03e3` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_04_device.png` | 58,128 | `c3ce6de0a273c2986703fdac52a99f4b0612ae82f04f07251f81f9dce0d3fea5` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_04_look.png` | 25,172 | `609d7eacec701c376b4294dcce35be756f56d7444a25f2dcc63115b0e187cec2` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_04_manual.png` | 41,520 | `c9dcb16ae5528ecdcaf8cdbd9e1914d63debabccbcdd1c3f312867b1cae14c53` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_04_notify.png` | 39,881 | `bf55042508a73a7790eca8a91e2f32fd76bf881b3d680f20ff31a8b2bab47d5e` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_05_about_modal.png` | 84,210 | `c81f8edab5ce968410b1b342e44811be1ea2fae3294bf04e449fa4f67df94cb7` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_06_after_about_modal.png` | 60,252 | `a688d76fa34f5a02176b89a20aad6ab23b95e26ed70c99b22c4b4edd31c122f7` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_07_manual_modal.png` | 54,940 | `da4c74af8e260a6745e912de0ab16fbf2bddd9ac0b18707199de35c4769162e2` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_08_notify.png` | 39,991 | `7836e6c5209d1ca10bec604f2ea741adbd586154f3d412ccfc8d06f2b688d5f9` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_09_boot.png` | 39,957 | `ca57b8edda354e9a49d5924646737eb08ece8b9656595921f92d3bac784e57ab` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_10_main_after.png` | 55,811 | `942c13fb3b5fb5c77757971a1dba85e3e34b2d66921d5d6d077c03d40ccd8ee8` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_11_ask_close.png` | 68,531 | `4dcb7542c1e2ea3f9ba65ea33f07d332ce0a4f37db325a125519c3ac9b9be0c3` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_12_after_cancel.png` | 55,811 | `942c13fb3b5fb5c77757971a1dba85e3e34b2d66921d5d6d077c03d40ccd8ee8` |
| `docs/evidence/stage11/real-device/real-full/ui/ui_13_ask_close2.png` | 68,531 | `4dcb7542c1e2ea3f9ba65ea33f07d332ce0a4f37db325a125519c3ac9b9be0c3` |

## real-device/real-mirror-fix: mirror 分辨率缺陷修复排查

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage11/real-device/real-mirror-fix/logs/host-before-stop.log` | 2,496 | `43c4f3d463b1b71e54f8d1f0132f38f73c3b79659fadb2afb6f029412c38f5f3` |
| `docs/evidence/stage11/real-device/real-mirror-fix/logs/host-full.log` | 2,914 | `62d67c4ca714b0fe209c6932b2796bf01f4558b48b63e77ff6346c836564db59` |
| `docs/evidence/stage11/real-device/real-mirror-fix/logs/real-run.log` | 3,029 | `6c7319e6ba0dc1e68d1bd648b519f0ec1e78e7711bfc0ae79b37bd2b31ab4277` |
| `docs/evidence/stage11/real-device/real-mirror-fix/real-mirror-fix.json` | 8,924 | `0e0205c78be20563f0376bfa78dd2bba4e94fdab34bd38b47a3424ac74aa63ef` |
| `docs/evidence/stage11/real-device/real-mirror-fix/safe-clicks.jsonl` | 192 | `623fd749157df157e2a7fb075583eb054af9ed96d492801257f4165cfb826e3f` |
| `docs/evidence/stage11/real-device/real-mirror-fix/safe-clicks.jsonl.ready` | 17 | `26143b83291e2ff223a4cd61bfa396648f7109a00636a75c9352b67298719395` |
| `docs/evidence/stage11/real-device/real-mirror-fix/screenshots/01_main.png` | 49,989 | `35cc683d90000e28a3af60ba0cec114bff1c386b3f8951fbc2966fd73dafe1a0` |
| `docs/evidence/stage11/real-device/real-mirror-fix/screenshots/02_streaming.png` | 124,416 | `0cf923126e04f589bd37661d2aa4ff370d3fbb7376e316296e00dff7955b023c` |
| `docs/evidence/stage11/real-device/real-mirror-fix/screenshots/03_after_touch.png` | 128,815 | `d4a4058f1645c7f255259c3a928bf21e61c5a994b7985f58e85530238efb49ab` |
| `docs/evidence/stage11/real-device/real-mirror-fix/screenshots/04_after_stop.png` | 123,402 | `e3f5fdf69458cd9eca2c8032aadf2fbea567f32df48b3f30d3928563640768e9` |
| `docs/evidence/stage11/real-device/real-mirror-fix/screenshots/desktop_streaming.png` | 439,045 | `7ae87c33135702d4e07c60557ce74a3fb5b3f842605729a5fb3ad5c608c7ea55` |
| `docs/evidence/stage11/real-device/real-mirror-fix/screenshots/phone_streaming.png` | 1,642,333 | `0acd1d7201f6e3131f59f209cdd1b49a5da9e31207f522c05be4d5a3f96957ca` |

## real-device/stability: 40 分钟 GUI 稳定性

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage11/real-device/stability/DroidExtend.log` | 342 | `7deae0249accb921e190e0e3736b4fe85a668361ee6b276013ba4787f06baadb` |
| `docs/evidence/stage11/real-device/stability/run.log` | 3,040 | `e66b0e67201114f4472be0f8df7427a7cedce1ef1527335ab0d6324315648e0e` |
| `docs/evidence/stage11/real-device/stability/run.out` | 6,374 | `4e579571778cc23b24b056edbf340a86928b02d9fea36a61a7d2a603ebf1886d` |
| `docs/evidence/stage11/real-device/stability/screens/i01_settings_open.png` | 41,204 | `34144ff794573cfd6b7bb5ac5a35294356dbc54bce2c718bbece590539731682` |
| `docs/evidence/stage11/real-device/stability/screens/i03_restored.png` | 55,186 | `fefcad93e294ca5472fbd2dc83c4627b39bd5dab332a263b52ec59acf703484b` |
| `docs/evidence/stage11/real-device/stability/screens/i04_about_settings.png` | 60,259 | `46423ed6e54a59131ba37a230c58a80926a599ce74e91b7ca2d9aab54df7c08c` |
| `docs/evidence/stage11/real-device/stability/screens/i04_main_after.png` | 55,186 | `fefcad93e294ca5472fbd2dc83c4627b39bd5dab332a263b52ec59acf703484b` |
| `docs/evidence/stage11/real-device/stability/screens/i05_settings_open.png` | 62,882 | `abd6cf4fc754ad1d28d97e5d9a606a68dd52338a6aaf284c154982d0ab2cd216` |
| `docs/evidence/stage11/real-device/stability/screens/i07_restored.png` | 55,186 | `fefcad93e294ca5472fbd2dc83c4627b39bd5dab332a263b52ec59acf703484b` |
| `docs/evidence/stage11/real-device/stability/screens/t_end.png` | 52,879 | `bc5a90e49afd9a66e695469bdb47e43dc000b9a84469138c8c5b1797da3de189` |
| `docs/evidence/stage11/real-device/stability/screens/t000_start.png` | 52,903 | `e789c089089e1da979ffaf482392f442dbde7a891bbcbeb398acff3fed095c2f` |
| `docs/evidence/stage11/real-device/stability/stability.csv` | 9,603 | `38d1625b8721086a84989e30a74955cf5641a582f504615924be848cb3d75cd4` |
| `docs/evidence/stage11/real-device/stability/stability.json` | 59,588 | `c7e8abfe9ac9382f5565c07acb6976df8754139dd5c8e9496e3364dae163a55d` |
| `docs/evidence/stage11/real-device/stability/STABILITY.md` | 3,753 | `fe9d58da8d924237c60f8a3393832ca1a0c14b9d2ad5fe8a5421af2725161585` |
| `docs/evidence/stage11/real-device/stability/stability-samples.jsonl` | 36,453 | `e8aca764f9cccdcfcee1c95a8c957bcaf7b339f87895c3cf3022cc82ebd69ba3` |
| `docs/evidence/stage11/real-device/stability/stability-status.json` | 1,026 | `138f2de2064ecf3b7bafa9ca507ff8bbd75e39ed7c3dca1c8562ce9eb42dac9b` |

## real-device/touch-probe: 触摸关闭/重开排查

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage11/real-device/touch-probe/p1_tap0.log` | 280 | `99b81d6329f7efe297333224dd09dbe288a53900ca612e3d000e03d12b383995` |
| `docs/evidence/stage11/real-device/touch-probe/p2_tap1.log` | 470 | `dbae897361accbf6696a8fcb51c580ffd750e48924971fcbeaf635711339f003` |
| `docs/evidence/stage11/real-device/touch-probe/p3_tap2.log` | 662 | `75cbf69a7ef88ec0abb19ccaaae6d0f99ad21b476c5eda1b01a8b5ed51955b9c` |
| `docs/evidence/stage11/real-device/touch-probe/p4_tap_after_settings.log` | 953 | `64846b7a753e5b5d5de5523dbceae52a6b4176edb699676b69e87fa4e5c6b27e` |
| `docs/evidence/stage11/real-device/touch-probe/p5_tap_after_settings2.log` | 1,361 | `ba73c8aef9b482cdd2c4033bc6a0491cfdf5a63648078babd92b3f3ac44d33ce` |
| `docs/evidence/stage11/real-device/touch-probe/q1_settings.png` | 41,184 | `cb476e49259e6e861eb6cca3b83e5f786d76ebedd3a3b1fb98dd20f29b6d953f` |
| `docs/evidence/stage11/real-device/touch-probe/q2_device.png` | 57,251 | `67683bb1fda4d09ffb0576c3e2d0aae05b46959f0842d42660a173848e8485b1` |
| `docs/evidence/stage11/real-device/touch-probe/q3_after_taps.png` | 57,251 | `67683bb1fda4d09ffb0576c3e2d0aae05b46959f0842d42660a173848e8485b1` |
| `docs/evidence/stage11/real-device/touch-probe/run.log` | 16,762 | `cbf85947f8f1a541aa0d076334e215884ce4769ceb02d9cdc4eb554ea006a8cc` |

## real-device/ui-probe: 设置页/复选框排查截图

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage11/real-device/ui-probe/01_before.png` | 53,576 | `1947c095a5ba742552ff840a133b583bb472d44c71d5d627dfc7aac233400a0f` |
| `docs/evidence/stage11/real-device/ui-probe/02_after_gear.png` | 41,184 | `cb476e49259e6e861eb6cca3b83e5f786d76ebedd3a3b1fb98dd20f29b6d953f` |
| `docs/evidence/stage11/real-device/ui-probe/03_after_gear2.png` | 55,849 | `16213c2145d3a09fc512827a8ba3d1c7927f50ac9fa0c718864fd9a867b2a106` |
| `docs/evidence/stage11/real-device/ui-probe/04_settings.png` | 41,216 | `702a128c68c7f7bcfd5d345906d03812d2b5dda7fefb23a903801f66c4da3dcc` |
| `docs/evidence/stage11/real-device/ui-probe/05_boot.png` | 39,938 | `e6dd535ea275b1b780d85fc9e46e89ef11b947a9af4c865f6ee721ded036680d` |
| `docs/evidence/stage11/real-device/ui-probe/10_main.png` | 53,762 | `01c890c245e8ab2fb744f5065ddaebad4f9a595733df6bfb31c3f5c48b247483` |
| `docs/evidence/stage11/real-device/ui-probe/11_settings_picture.png` | 41,184 | `cb476e49259e6e861eb6cca3b83e5f786d76ebedd3a3b1fb98dd20f29b6d953f` |
| `docs/evidence/stage11/real-device/ui-probe/12_settings_codec.png` | 35,512 | `d6509e9ad3bbde0e49e7ebbc84db30fc7b04123b4eb918b6c82fef392f48d75f` |
| `docs/evidence/stage11/real-device/ui-probe/13_settings_device.png` | 58,123 | `287d7230abe2f11a9bf3afa562d8fe2d3ac2417ddc16d5f47cde45a8737f3bec` |
| `docs/evidence/stage11/real-device/ui-probe/14_settings_notify.png` | 38,373 | `7ee83eb03a8bb6febc42a18e34c8cd826d7f85d4998986f96f8c7a10fb059032` |
| `docs/evidence/stage11/real-device/ui-probe/15_settings_look.png` | 25,173 | `07c997f00f8959807f0bbfb71091a380aa43dbfdd3c51693814e87ea018ef400` |
| `docs/evidence/stage11/real-device/ui-probe/16_settings_manual.png` | 41,520 | `5f54982d7bf85171455a1d48b504dc02d72a848b93d899dd55348628592840c3` |
| `docs/evidence/stage11/real-device/ui-probe/17_settings_about.png` | 60,252 | `a4c252dd1e0cdae92b108a8b35cc0f96b5ce153ce7e7017a1cc2c9cc2934c91c` |
| `docs/evidence/stage11/real-device/ui-probe/18_settings_boot.png` | 39,954 | `6803bf7672c8bdc15531e39c2ae4f8abe70f3e6da14afe335431b9252bb9c37c` |

## release: 发布记录（发布后回填 release-record.md）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage11/release/README.md` | 5,178 | `458e04e377f1b79a41d148259dbf1dcbf62df317a908dfd1c7e2e1e0f9cfbe5d` |

## scripts: 门禁与归档脚本

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage11/scripts/build_stage11_archive.ps1` | 15,157 | `2a2c783b0d73413a70956010a644f5aa89f4c60f08fd98a3f62b2de8f02bc700` |
| `docs/evidence/stage11/scripts/run_gates.ps1` | 1,612 | `a01b589996773a4dc8828c2ce8d79eab7f94423398911e8c98af427be61328da` |

## 报告: 中文/英文验收报告

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/ADR.en.md` | 132,089 | `c656c1d4a693ca3cc399e37d51570d5dc36364f6e5593cd665d36ed1242ee271` |
| `docs/ADR.md` | 118,209 | `0e0616884f2f74cc8d700f4d96a3f2ceea667ae07397c6ae114c90a7973ce04c` |
| `docs/STAGE11_NATIVE_TOOLCHAIN_AND_3_0_1.en.md` | 110,527 | `de561974002b8dc853c60140771d702603b29025ee6e7494eec11d6afcb830c0` |
| `docs/阶段11-构建发版迁移与3.0.1.md` | 88,636 | `c58e1851ab86e299f15dc6d8db1243467f4af35a09befa05a6320527db6b8392` |

## 冻结源文件: xtask/gui/app.js/Cargo/ISS/CI/文档

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `.github/workflows/ci.yml` | 12,069 | `5bc4b17bef1112e1a7fbffb249ab5b27134762522ff0deb6aacf3957a16a5e7e` |
| `.github/workflows/rust.yml` | 2,885 | `76f16deed1ee6bd4c55e55609aa59d0986687ae18228018a742544d680249895` |
| `AGENTS.md` | 9,855 | `aa2069af2f1831b53de4b2f9080cde9223e60235822e17b3a18fb1657eb5ae64` |
| `android/AndroidManifest.xml` | 2,374 | `e9dda4b0ebf4bf57e94978269c3c328580beff13c39433b2f796a1a788a30844` |
| `README.en.md` | 94,527 | `1af3b87db08d22fcb85a3e2b60ce3faa61fba6021e9af05087b28dbb2e313d9f` |
| `README.md` | 82,464 | `e821f22a63c6ea3b5b61a6fbea646907a83cf14045b9ffae4acfe4aaef5ef633` |
| `rust/Cargo.lock` | 66,568 | `6c0be0c5b96bcf2c527ad157998575ab209372f6dab64afe40c0ad80fd0e7573` |
| `rust/Cargo.toml` | 2,946 | `d816aa6350cd084d67abd35f3484558160d3e2482c290344648deef4f7075b20` |
| `rust/dx-app/src/cli/gui.rs` | 137,104 | `cf0c21525e5f491a0c8dd1241b25364c9b8e909395415a7341720c2347027f40` |
| `rust/dx-shell/web/app.js` | 53,184 | `9ba5da26dcb3d294cbbea78302a8b028dd076b11eef557429acdc0e0796bc9e3` |
| `rust/xtask/Cargo.toml` | 445 | `07a311df82aff2f800b7ab15a4e04fedd6895427f7f21e9cfa7c3d588ff0630c` |
| `rust/xtask/src/autorel.rs` | 58,262 | `4a0db179a86c3d1212dfa74d23ae0ea84ebf31d91f626449d466cc6f227c292e` |
| `rust/xtask/src/build.rs` | 74,690 | `302b9e4797cc5c221d0ac5ac0f8bbe0f5dbfed5214bda3474344f17ec4e32d3c` |
| `rust/xtask/src/main.rs` | 66,308 | `1aefa94d4e238c5a9175fdab8d2b31a3a6a5b4495bd21d26ffff282e12ad70f2` |
| `rust/xtask/src/release.rs` | 111,960 | `75bc82634cb0fabaf46a43ff8a5aa0b10564b79c552beb21579a1cc15d0cb90a` |
| `rust/xtask/tests/stage9_packaging.rs` | 24,234 | `43bf5fd3d016a649bad374b4907c0f6c29290b5ce97a2b487528a268e7117fa5` |
| `rust/xtask/tests/vdd_install_cmd.rs` | 39,708 | `e86b502799d4c2a7b1cb7b41a9ec88688391cc3206265cfd1c107e434b052751` |
| `tools/installer/DroidExtend.iss` | 24,452 | `e5220ebbbad22b5cab4699435465ce3c25f1e85123e0bde07c504d02dc993f84` |
| `tools/toolchain.lock.json` | 1,855 | `3a94b88769f7cd6841b4666ce7ffb8d39a02aeb56ff15e562194db69e5298b15` |
| `第三方组件许可.txt` | 13,916 | `b6b5046a2356e67714a905007d106e086835d849ac326baac2ecec3eec83e731` |
| `构建手机端 APK.bat` | 446 | `8a386bec26eedc34c05f14409a3e1e1d7c75bd18baf070ae73b31c5c5c39ef42` |

## 发布说明: notes-3.0.1.release.md

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `dist/notes-3.0.1.release.md` | 32,413 | `1f9ed244275080015eb7f08816f65e3df7df45750ed599af9435ee07a173fd9e` |

## 对账与说明

- 门禁：`gates/exitcodes.txt` 记录 fmt/clippy/cargo-test/xtask-check/verify-version 五项 exit=0；日志为 UTF-8，2026-12-19 16:45–16:46 最终运行（fmt 0 B、clippy 216 B、cargo-test 95,241 B / 31 段 1,367 passed、xtask-check 99,476 B / 39 suites 1,367 passed、verify-version 65 B / 24 literals）。
- 产物：`build/artifact-check.txt` 记录最终 16:44 产物（Setup 28,167,575 B `813D3ED0…8F41`、dx-app 4,889,600 B `EC40D388…19D`、APK 157,987 B `16E12E67…D969`、idsig 5,638 B `A4418C57…ABF8`、notes 32,413 B `1F9ED244…FD9E`）；旧 3.0.0 行保留作对照。
- APK：`build/apk-compare.txt` 证明 3.0.1 与 3.0.0 `classes.dex` 字节一致（116,872 B `b88c16f6…`）、28 条目、体积差 4,096 B；验证员副本重建同 SHA-256。
- e2e：`e2e/smoke.json` pass=true（10+8 项检查全 true，11 张 1322×988 非空白截图）；`minor1/registry_test.json` phase B 保留外来项通过；phase C 自动化未点中 UI 开关（GAP-1）已由真机 `real-full/` 的 `minor1` 22/22（显式 UI 开/关、非提权回退 `HKCU\Run`）关闭。
- 真机：`real-device/real-full/`（64 文件，16,085,542 B，`summary.json` 6 阶段 163/163、`round-all-final.log`、8 张手机截图）；排查证据 `real-device/real-mirror-fix/`（12）、`touch-probe/`（9）、`ui-probe/`（14）、`real-device/`（10）、`stability/`（40 分钟 GUI 稳定性 PASS 最终结果，16 文件 555,864 B，16:44:40–17:24:44）。
- 归档包：`dist/Stage11-Evidence-and-Release.zip`（固定时间戳 1980-01-01T00:00:00Z、.NET ZipArchive CompressionLevel Optimal / DEFLATE、MANIFEST.sha256 逐行 `<sha256>  <size:>10>  <rel>`）。发布前快照；发布后只回填 docs 与 `release/`，不重写该 ZIP。
- 索引文件本身也在归档包内；MANIFEST 涵盖除 MANIFEST 外的全部条目（含 SUMMARY.md、EVIDENCE-INDEX.md、INVENTORY.txt）。
