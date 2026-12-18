# 阶段 5 证据索引（dx-media 采集编排、测量链与基准）

- 生成时间：2026-12-18 23:30:11 +0800（Asia/Shanghai）；本文件由 `tools/tmp/stage5-release/build_evidence_index.py` 生成，所有 SHA256 为生成时实测。
- 仓库：`D:\dsh projects\droid-extend`，分支 `rust-rewrite`，阶段4收尾 HEAD `2abebe8`；阶段5改动随 3.0.0-beta.6 发布提交。
- 文件数：182（不含本索引）；总大小：20,928,118 字节。
- 验收报告：[阶段5-采集与媒体编排.md](../../阶段5-采集与媒体编排.md) / [STAGE5_MEDIA_CAPTURE.en.md](../../STAGE5_MEDIA_CAPTURE.en.md)；独立验证报告：[verifier-report.md](verifier-report.md)。

## 1. 身份与结论

| 对象 | 大小 | SHA256 | 说明 |
|---|---:|---|---|
| debug `dx-app.exe`（wave2 最终功能源码） | 4,587,008 | `5F7894D4F672AE425D775CE5B083D0775D2CDE9740C718CD4F79F66B9612403D` | 含 H-07、MAJOR-1、H-08、累计统计修复；21:34 后唯一功能改动为 H-08（`cli/session.rs`） |
| debug `dx-app.exe`（wave1，bench 对象） | 4,587,008 | `64B6AF9724E5AE4D7D9392B4A0ED6B0438DA83DD40BF7717C03B499E0CE4133F` | 含 H-07/MAJOR-1；全部 58 个有效 bench 轮在此构建上采集（wave2 仅改 CLI 等待，不触及 bench 路径） |
| release `dx-app-3.0.0-beta.6.exe` | 2,819,072 | `51602A11D25ABA110C7EDECA78FD6121AF0936E938EB0E67F5D0EC8CE48BE127` | 从 wave2 源码重建（22:41:25）；release 探针见 `probes/release/` |
| `DroidExtend-Setup-3.0.0-beta.6.exe` | 41,528,546 | `6867C0AF818DCDA2489E3029BB861D6138C7F80F8CAE54AEE48219176C305BEA` | 安装包（Inno Setup） |
| `DroidExtend.apk` | 153,891 | `508E803DE400E87348E61757E64D8F9CB8716691B35FD6EAEFFFC0644D2DAAE2` | versionCode 71 / versionName 3.0.0-beta.6 |
| `DroidCapture.exe`（冻结 sidecar） | 221,696 | `4febc77854bd6406e453a1ae11e3c15b55119a834a7e3f4d3beca97ad4ba95db` | 阶段5未改动 |
| `ffmpeg.exe` | 81,114,624 | 见 `bench/env/environment.json` | 6.0-essentials |
| 独立验证报告 | 见文件清单 | `verifier-report.md` | 结论 PASS（阶段5边界内）；无未关闭 BLOCKER/MAJOR；3 MAJOR 已关闭（MAJOR-1、H-07、H-08） |

门禁（H-08 后，lead 22:38–22:40 运行；见 `gates-rust-final.txt` / `gates-python-final.txt`）：`cargo fmt --all --check` exit 0；`cargo clippy --workspace --all-targets --offline -- -D warnings` exit 0；`cargo test --workspace --all-targets --offline` 26 个 test-result 合计 **1114 passed / 0 failed / 0 ignored**；Python `unittest discover -s tests -p test_*.py` **318 tests OK**。验证员独立复跑 wave1 1113 passed + 318 OK、wave2 1114 passed + fmt/clippy exit 0。

## 2. 真机运行证据（lead 采集；验证员只读复算）

| 目录 | 目的 / 构建 | 关键结果 |
|---|---|---|
| `e2e/run4/` | 首次端到端成功（H-01 deferred reader、H-02 stop stats 修复后；旧构建 7098E0…） | 26 s、2406 帧、2405 send 全 ok、dropped 0、wire 4,403,992、手机 120 fps / shown 120 fps / p50 12–15 ms |
| `crash/run6/` | 崩溃恢复（**pre-fix 历史**：累计统计只算最后实例） | 2 实例 1270+2645=3915 帧；旧 summary/out 仅记 2645 帧 / 4,535,900 B（H-03 证据）；手机全程未断线 |
| `crash/run7/`、`crash/run8/` | 崩溃恢复（**pre-fix 历史**：H-07 关键帧 2 s 门控） | top keyframe_requests 3/1 vs client 22/2；手机停在 skipToNextKey 不渲染；trace/out 合计一致 |
| `keyframe-recovery/run9/` | H-07 修复后真机（30 s） | top=client=24 转发、事件 4 条（日志节流）、18 个关键帧（17 补发 IDR，突发合并）；手机 first frame rendered 正常；rc0 ok=true |
| `deviceloss/` | H-03 修复后设备丢失 + 模式切换（42 s，无客户端） | recoveries=2；3 实例 2363+314+834=3511 帧 / 7,352,168 B = summary/out 累计；t_stamp 严格不减；两次 access lost 自动恢复 |
| `fallback/media-auto/` | `media capture --backend auto` 回退（新构建） | native fail → ddagrab fail → gdigrab ok；152 帧 / 420,151 B；startup 3778 ms |
| `fallback/session-auto-pre-fix/` | `session run --capture auto`（**H-08 修复前**） | rc=1 ok=false；`session snapshot failed: adb timed out after 2000 ms`；elapsed 9,228 ms；frames 6；capture_started@9169 ms 后被 CLI 误杀 |
| `fallback/session-auto/` | `session run --capture auto`（H-08 修复后，26 s，真机） | rc0 ok=true；gdigrab 708 帧 / 627 send / wire 1,814,020；capture_started@3478 ms；手机 30 fps、13–14 ms；logcat 含 first frame rendered |
| `fallback/legacy-media-run/` | `media capture --backend auto`（**旧构建**历史参考） | 旧 fallback 证据保留，新构建结果见 `media-auto/` |

每个真机目录含 `out.json`、`rc.txt`、`err.txt`、`trace.jsonl`（部分含 `.gz`）、`logcat.txt`（连接真机时）；`trace-events.jsonl`（deviceloss/fallback）为事件摘录。`evidence-stats.json` 与 `logcat-key-lines.json` 为 22:10 左右对早期证据的统计/摘录快照（不含 fallback 新目录与 bench）。

## 3. 探针证据

- `probes/major1-session/`、`probes/major1-media/`、`probes/major1-summary.json`：验证员 MAJOR-1 探针（wave1 64B6AF，fake-root 全后端失败 → rc=1 ok=false，trace 仅 backend_start(ok:false)+summary(ok:false)）。
- `probes/release/`：**最终 release `51602A11…`** 的发布前探针（lead，22:44–22:45，非提权、fake-root）：`version-*`（ok:true stage 5 media-capture）；`major1-*`（rc=1 ok=false error「采集启动失败：所有采集后端都没能启动（native: …）」）；`auto-*`（rc=0 ok=true gdigrab，capture_started@8976 ms、123 帧、elapsed 12,058 ms）。

## 4. 门禁与独立验证

- `gates-rust-final.txt`：lead 最终 fmt / clippy / cargo test 原始日志（UTF-8 转码）；`gates-python-final.txt`：Python 318 tests。
- `verifier-report.md`（stage5-verifier-3）：独立验证报告（wave1/wave2 双身份、真机证据复算、bench 审计、H-01..H-08、M/O/G/U 清单与发布前条件关闭记录）。

## 5. 基准证据（`bench/`）

详见 `bench/README.md`（环境/身份、58 有效轮 + 1 invalid 轮、口径、结果摘要、限制、复现）。要点：`bench 运行 21:20–22:11；P2 old-session vs rust-session 5+5；A/A old/rust-session 各 6（halves + alternating）；P3 nd/dd/on 各 5+5、gd 3+3；全部有效轮在 wave1 64B6AF 上；P2 稳态（FPS、延迟、编码、GPU、CPU combined、RSS）在噪声内，startup/first_frame 改善；P3 除 nd 的 startup（Rust 保留 1200 ms 稳定窗）外无回归；A/A 全部 within noise。`
- `bench/reports/`：各分组报告（md+json）；`bench/compare/`：P2、nd/dd/gd/on 对照与 4 份 A/A 对照（md+json）；`bench/rounds/`：58 个有效轮 round.json；`bench/invalid/`：被替换的 invalid 轮；`bench/rounds-index.json`：59 轮索引；`bench/env/environment.json`（21:20 历史快照）与 `bench/env/environment-final.json`（22:43 刷新）。

## 6. 发布与收尾

- `release/build-facts.json`：最终产物大小/哈希/版本输出。
- 发布后归档：`release/auto-release-3.0.0-beta.6.json`、`release/github-actions-rust-ci-*.json`（若存在见文件清单）。

## 7. 完整文件清单（182 个，按路径排序）

| 路径 | 字节 | SHA256 |
|---|---:|---|
| `bench/compare/aa-old-session-alternating.json` | 124,786 | `f849c607c24afb8cbf96cc3cd2ac5816adbee558560801b0f49d4f6972761868` |
| `bench/compare/aa-old-session-alternating.md` | 6,647 | `d30dc9cad008e2cecf3858bcc1e46353b5a417d53f6a53984ecfbda1639f3406` |
| `bench/compare/aa-old-session-halves.json` | 124,112 | `e189e840b947db2b420a43800ff3d7fea39d7cddf1e5ed52c341232706f5ffad` |
| `bench/compare/aa-old-session-halves.md` | 6,629 | `844833e8478e7b562792515e0bb2e2ca407e10372cbdc32d72da7f6f5249737c` |
| `bench/compare/aa-rust-session-alternating.json` | 169,117 | `28a3aec123760f201b80a6d57a4e9d4fd4b62d59ad15b2484f5bbcbe3b02e9e1` |
| `bench/compare/aa-rust-session-alternating.md` | 8,623 | `7cfbee7023e78f178753f9d980ea253e07cf4f31b7b95ef8ec1b9d7eea172df7` |
| `bench/compare/aa-rust-session-halves.json` | 168,736 | `408d5d4626a5f67b180119ed8c475fba8a42317a404961f1ee197bcc2479fb55` |
| `bench/compare/aa-rust-session-halves.md` | 8,554 | `13a1936b4fa55c212d4f81aa06e6a7cc4973f20d59aaea533abc15e3a0f4302c` |
| `bench/compare/ab-p2-rust-session-vs-old-session.json` | 134,616 | `ad72c17456559004b4a1a0c86e70e104ba7db4cd8f7bbd3d6c57cbfe0933c580` |
| `bench/compare/ab-p2-rust-session-vs-old-session.md` | 7,870 | `82518180de609a48f66a7427bc0453e0f55a9461799b26360e4989566a3afdf5` |
| `bench/compare/ab-p3-rust-ddagrab-vs-old-ddagrab.json` | 66,439 | `03819013c68ded54fd1a41cc44d3b6a9eab1b49514868d8dd7855467306e61fb` |
| `bench/compare/ab-p3-rust-ddagrab-vs-old-ddagrab.md` | 4,217 | `17a8a8dd33b35752907912a887e7bcfdcbc31b57cf6c840c76d2b35245d1e5b8` |
| `bench/compare/ab-p3-rust-gdigrab-vs-old-gdigrab.json` | 64,235 | `9f55dd3f26dd78b1c19edc34d33ebb53985f9e9430ddc31e0946475840c2eedb` |
| `bench/compare/ab-p3-rust-gdigrab-vs-old-gdigrab.md` | 4,025 | `075759ed5c0c1f0b4690aa932fbb8cd4e64a88e9bc6ceace4369ee84928d9854` |
| `bench/compare/ab-p3-rust-native-vs-native-direct.json` | 114,914 | `ba0e87be3ccbf7b201db28df781a3e02029804e8cc501c965574ef93aa148217` |
| `bench/compare/ab-p3-rust-native-vs-native-direct.md` | 6,302 | `e1718b920df7c9168d0eb99b6e22cf6821cd225bafd9c2d4c3c56d88aa436eaa` |
| `bench/compare/ab-p3-rust-native-vs-old-native.json` | 90,111 | `2f882258927e572c56be82d30ac6d9c1b7bc95c8408f02cbf706ae02caa19ecf` |
| `bench/compare/ab-p3-rust-native-vs-old-native.md` | 5,654 | `77d4e0cb8605257493305bec44f134065c888a12f7b9142cc9ec0567c5fc4d98` |
| `bench/env/environment-final.json` | 13,646 | `999181a6915501202e9ba423a3e623830eb20862fbaa875fba63ed853b47736c` |
| `bench/env/environment.json` | 5,858 | `838da73e93d5b8e97ee83fd3b47531884cc0357b1a608903d43e3131f0945a01` |
| `bench/invalid/old-session-r03-aa.json` | 43,856 | `dfd6b29fe463ca9682431d054f81bf01064252f016253a503c0733d02ee06d79` |
| `bench/README.md` | 17,963 | `97cd612c572cff60f7c8ed0ce8698a2e66ec958640b5bf822b407054d4494b65` |
| `bench/reports/aa-report.json` | 643,919 | `e6de2341a35c33f88645f2f7555b7a15edc254e38b9ae68287b50f73973148b5` |
| `bench/reports/aa-report.md` | 26,311 | `ecb53cc87a1187e2378c425f113b7011695b32dce8cee5d4c7596f4fe16d317c` |
| `bench/reports/p2-report.json` | 618,517 | `89df18a72c1c3f3495944206ecbe13db7004b3578dcbf9a49d48c29b333bc2eb` |
| `bench/reports/p2-report.md` | 26,883 | `23f7a2d4df7943868042dbaa3485a39bcaad8bbdf6cc118856d459aac79b47ee` |
| `bench/reports/p3-dd-report.json` | 305,487 | `6a088e2e186762471a21a6d29108e67fd15d7b3fb1cf300f2ab3f96f32709949` |
| `bench/reports/p3-dd-report.md` | 14,449 | `430ea76af4429c42c096036c5a4d6577fd6789bf665997efc7a645d28f96ed08` |
| `bench/reports/p3-gd-report.json` | 275,373 | `a3e510789356c3c891fe7eba063f4d5a7dc1ac6de6347a9df260696063747016` |
| `bench/reports/p3-gd-report.md` | 13,947 | `abcd275fae8c92030163667443d2879f1d7d1451fcaaa4c9dd1e6f77d9e662c1` |
| `bench/reports/p3-nd-report.json` | 498,233 | `d3ade44843e13a69d038414bb9e7c8f4c6d839c495029f32cba91ac9f444fd7f` |
| `bench/reports/p3-nd-report.md` | 21,167 | `d8cc70f3bdb60c44adf33a70194ac36771c13082cbc29fe63685c04969897c16` |
| `bench/reports/p3-on-report.json` | 424,271 | `0331e2b922fe2af88846a665279bd21ea616ac82fcaf623299c07e009da62b30` |
| `bench/reports/p3-on-report.md` | 19,266 | `6cdd18814ef45096bb5948a497b71f638131d3e1739ebc5f9c632793e1bad9a1` |
| `bench/rounds/native-direct-r01-p3nd.json` | 32,475 | `f7528c6c878e1a50664cdb494e0214890c7530a16db59adf9339ddf7654e54d8` |
| `bench/rounds/native-direct-r02-p3nd.json` | 32,489 | `ddced9a8ebb434339ea246777dfa4a8c4f8f02109de149eebdf65f6b0c728042` |
| `bench/rounds/native-direct-r03-p3nd.json` | 32,485 | `7b8d22986bfe4b7a519dcba47c1d2c80e617990c8c3f6807e51f49d477be8e94` |
| `bench/rounds/native-direct-r04-p3nd.json` | 33,334 | `5f830c4bbd974a29979d3789cafffc3dfae6c85d42a972b2a5c84a6f214b34e3` |
| `bench/rounds/native-direct-r05-p3nd.json` | 32,518 | `277c0dc113fe042b606cf2f11c762134d867f774bb08a6b00721d37eaaedf642` |
| `bench/rounds/old-ddagrab-r01-p3dd.json` | 22,753 | `de40c1c06c539f5637fa968aea0fcde0677ed461a8745f247794060fcd3d5dd6` |
| `bench/rounds/old-ddagrab-r02-p3dd.json` | 22,771 | `bdfa669c1a1207053307b9cf8575583e1a1894fb87ea087f814c0ae9ce1dedda` |
| `bench/rounds/old-ddagrab-r03-p3dd.json` | 22,731 | `d165c4e2110ecf3731c2eeee5cf9b1ac479175a0967fc7632b9d00c27cbbc542` |
| `bench/rounds/old-ddagrab-r04-p3dd.json` | 22,713 | `2c16f0aa4dd6d4099c4efa44acc345bf1c004b6be33c535f8c4e060c9f21e504` |
| `bench/rounds/old-ddagrab-r05-p3dd.json` | 22,748 | `82189f00207313e02ead2f9209a59d8bdb3a6ef581d8d0abda8a78d76458adab` |
| `bench/rounds/old-gdigrab-r01-p3gd.json` | 22,765 | `cad0831a68f32d653bac819ac742926cf349fc525058e7951a36d0e602a69b58` |
| `bench/rounds/old-gdigrab-r02-p3gd.json` | 22,823 | `79895db9ee3406c75af8d8306dd48da29bf579b98c9d9fda28b55d333461b24a` |
| `bench/rounds/old-gdigrab-r03-p3gd.json` | 22,791 | `e0bccf68454e684084086018e1f846ab1b518015e0067576612dd09dd64a9826` |
| `bench/rounds/old-native-r01-p3on.json` | 27,413 | `49444385bc056198cb486af0ff66dc47e3a7ea73f5a53fee7421e53f4624f211` |
| `bench/rounds/old-native-r02-p3on.json` | 27,412 | `3f42160352b8487da488f62f0fa080899d89c3109dfaa0922c22dbe55c666236` |
| `bench/rounds/old-native-r03-p3on.json` | 27,385 | `88422d5443a84799b237a5a25704aeb334cd52e66ed15068994ed96f36c952fd` |
| `bench/rounds/old-native-r04-p3on.json` | 27,440 | `114226b38b310a918a2918742326fe04dd7d8925a54e3b856db4fd61f5454349` |
| `bench/rounds/old-native-r05-p3on.json` | 27,427 | `768b6186197efe3cc1541eb82e9acb699f9c756d904ab41f12e667565540378d` |
| `bench/rounds/old-session-r01-aa.json` | 43,923 | `948b0a1645489be252b43e2c6b3c1a94ec14eb5d4136e00b38b55df73b44bfb1` |
| `bench/rounds/old-session-r01-paired20.json` | 44,116 | `fefa58f2e3a68a79e729ee5a9b029eac1473b91f73f61c5d1918cd78174dfb57` |
| `bench/rounds/old-session-r02-aa.json` | 43,710 | `31833cea6c78f338cf91a0b867f77e5f2a7a03f4d0145e8a1c335f90a49cc8a9` |
| `bench/rounds/old-session-r02-paired20.json` | 43,383 | `6a98a1d41906f22b11c75c6412274135c4431e1454a5fa780304d83781bf7153` |
| `bench/rounds/old-session-r03-aa.json` | 44,338 | `c1f8403773a643e1a9e033167aa3861aef08b98db71fed4106f0cf297fe2392f` |
| `bench/rounds/old-session-r03-paired20.json` | 44,658 | `05f6979f7d361a3876a14c8b98a64d6707f9d6b33274cdf62dc98d91cbd22107` |
| `bench/rounds/old-session-r04-aa.json` | 44,285 | `60e4c25dee34041d8a87f7af7ebfe9a2b1cdf7235fc1ebefe54c3e329187bbea` |
| `bench/rounds/old-session-r04-paired20.json` | 43,712 | `f519ec546cfc135a2341c6015d0e5b5e22e1db80f0ef0a8ae6b52ea2f2e34313` |
| `bench/rounds/old-session-r05-aa.json` | 44,100 | `0c3aeb3ff4691e8dbda107cd2d322cf39b923713a30ce792fc36b58d34bd2443` |
| `bench/rounds/old-session-r05-paired20.json` | 44,172 | `34e8914c82a8ecf6da9d09e24592e876eab9c65dc6b46b332e57ff3037473fb1` |
| `bench/rounds/old-session-r06-aa.json` | 44,108 | `708e56dcd6a4e757dfde6b50959de8948d268a24adc835889454c0c9ad861232` |
| `bench/rounds/rust-ddagrab-r01-p3dd.json` | 25,540 | `2feb6c959b771d86d0c32d621c94c7336b3bd25eac7ed4299986cc676473d8b5` |
| `bench/rounds/rust-ddagrab-r02-p3dd.json` | 25,433 | `56d7c97b2a7907053f18c57ec3620c912d5209931d9ecd0654e11cc965e94621` |
| `bench/rounds/rust-ddagrab-r03-p3dd.json` | 25,544 | `f19a940d2d826c8aed6335bfcebb398097072cb274689e1a2dd6b17c3a63fc82` |
| `bench/rounds/rust-ddagrab-r04-p3dd.json` | 25,560 | `2c0a1b780ce81d828c55205c75da5c7cef1b28c7c93d70f4622dcc33168d1dcb` |
| `bench/rounds/rust-ddagrab-r05-p3dd.json` | 25,627 | `3cebf5dcd44f16f74f82ce2e03756e22ac53a0043616a9c904c11696fde29add` |
| `bench/rounds/rust-gdigrab-r01-p3gd.json` | 25,427 | `e80c5915c60425acf07f40ff40731df7735a600312ff1cac5c8bebcc73ac40e0` |
| `bench/rounds/rust-gdigrab-r02-p3gd.json` | 25,644 | `288db99dab801094a6f53a6a3d1f81be71c0cf114d27908a8168ed7bee632a1b` |
| `bench/rounds/rust-gdigrab-r03-p3gd.json` | 25,663 | `3e753059e63adfec594b9c82b46140466e5674f54b0d62f68981cedc782604e8` |
| `bench/rounds/rust-native-r01-p3nd.json` | 33,485 | `9a7d165eab6cebd2c75a76e21e0b25f5d18768d742719e71975da315181aec5d` |
| `bench/rounds/rust-native-r01-p3on.json` | 33,547 | `8f167354f14e473ad362d4ec5b4d6d62614c74aad824de88e538d562738ec854` |
| `bench/rounds/rust-native-r02-p3nd.json` | 33,534 | `3b0c684db094d21ae11be2833698dde847250da8a6ee7edbb78d48fc002f4910` |
| `bench/rounds/rust-native-r02-p3on.json` | 33,349 | `1da3f281c72ec45cf9a16cea4ec984607d80fbfc8168a711e90ccbc6bafa1ad4` |
| `bench/rounds/rust-native-r03-p3nd.json` | 33,602 | `0d0431ff4b81916be6e954216c5851fcb110c2ea8928f086c652a82f0bc15617` |
| `bench/rounds/rust-native-r03-p3on.json` | 33,459 | `4f2324b0331ecb2305a79f0adea418c55d24026dd0dc0d0d8481d9ffe1ffa817` |
| `bench/rounds/rust-native-r04-p3nd.json` | 33,539 | `4cd76bfc213b5757c98461a9954cb7e528a23918d96c876ff146ccab2e920786` |
| `bench/rounds/rust-native-r04-p3on.json` | 33,503 | `6dd30dda21f63bb1d57472816ebac8205db76fecee3c57c0f23b40362bcee36d` |
| `bench/rounds/rust-native-r05-p3nd.json` | 33,361 | `0569976426bc0b1392e19f1757431d180c8dc413ca162c28c56b50ad638d4e44` |
| `bench/rounds/rust-native-r05-p3on.json` | 33,406 | `464c5d2f1592d7b54428558bfaf1a16de716d9391a4d0de42b346f3268d24e1e` |
| `bench/rounds/rust-session-r01-aa.json` | 53,078 | `d61b542eb90e56532c23cbe29289e4e4792595ce2af68f623ae96cd72d82248b` |
| `bench/rounds/rust-session-r01-paired20.json` | 53,692 | `c0122fa5ebab283ee05e300df3d2e872b02f95d7bce7daa194caa99ab1415341` |
| `bench/rounds/rust-session-r02-aa.json` | 52,536 | `f3d5223f53f2b8303a3382df164f1692ffcedceb8d71ff7fc77c2e197148aea0` |
| `bench/rounds/rust-session-r02-paired20.json` | 53,577 | `edf03a68b69130ccec43e6c2aa70453bd04df6903f3301a2142a1e4323eb5caf` |
| `bench/rounds/rust-session-r03-aa.json` | 53,042 | `12e10b62d411da599b480130af13b421639d76436c9020e6e358ac8f8430e910` |
| `bench/rounds/rust-session-r03-paired20.json` | 53,578 | `2ac5d8ed055f1c47c4c1bd415022c32358a379985bbf33c2ceca99a5d8ff2008` |
| `bench/rounds/rust-session-r04-aa.json` | 52,541 | `879e6599d2a40bafc5e0287cdb0e083d0e159c5d6536a05c8c6f1171a4c8c32f` |
| `bench/rounds/rust-session-r04-paired20.json` | 53,771 | `9e1775914f3bf1a0602d98d82e994c9b37325661758a0bf55c1c7e55c04da1d1` |
| `bench/rounds/rust-session-r05-aa.json` | 53,651 | `c946203c2e6ad5ffe58f7cbab68b2138d3f35686cda947c10ec85644133f2370` |
| `bench/rounds/rust-session-r05-paired20.json` | 53,025 | `62773d67eeadee4a05aeeacffbbbf67029c6a979c2a25cfcb91f14803f62f6e6` |
| `bench/rounds/rust-session-r06-aa.json` | 53,769 | `e4dcde9d437cb0af3ee27b0fe6457fbbe686e196405d91d5274ac4e489384033` |
| `bench/rounds-index.json` | 40,148 | `f5833f0404a587a39373c584ed3cbd2dbb26cb456d8829286f6b47742701797f` |
| `crash/run6/err.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `crash/run6/logcat.txt` | 5,366 | `83e140ab4977da646e613ba5c51103196c315564cf8168fe84c31bbbcf019eb0` |
| `crash/run6/out.json` | 7,445 | `b921fde541659a2cded960ef3d4eeb61df3799c7c5c5c5e22efab27690073d79` |
| `crash/run6/rc.txt` | 3 | `13bf7b3039c63bf5a50491fa3cfd8eb4e699d1ba1436315aef9cbe5711530354` |
| `crash/run6/trace.jsonl` | 1,540,141 | `a1e47da97ca5c318ee72452a744aecf433455095ddd8852e8139831a2902b881` |
| `crash/run6/trace.jsonl.gz` | 190,475 | `c8c6c70f4c24de5375e2b8bb071afba074dede73dcf268528360f9798aa2351e` |
| `crash/run7/err.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `crash/run7/logcat.txt` | 1,225,349 | `7522293c5a3808660df1e487ea378fd6e83d76054b65d524fc414eb4416494bf` |
| `crash/run7/out.json` | 8,589 | `ee42aa685a0035244d2e9cf1f75a614ab9198067af3a8d96e0e4f1c2bc6dfe68` |
| `crash/run7/rc.txt` | 1 | `5feceb66ffc86f38d952786c6d696c79c2dbc239dd4e91b46729d73a27fb57e9` |
| `crash/run7/trace.jsonl` | 1,536,258 | `dbd9d91b309d3f12c4d24ef46fde64a2d7285ecdc0a9ed1ffd73a5fcfe9fc2bc` |
| `crash/run8/err.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `crash/run8/logcat.txt` | 2,621,978 | `99eb4df3a2d79be28d795a0d5c2c44bc47d9b5f0235e17863a226005d1e77fa0` |
| `crash/run8/out.json` | 8,170 | `dcade03b053c4705a18d94d2bd320aa1a93bd821bd6a91d6d788ff7f43bafb03` |
| `crash/run8/rc.txt` | 1 | `5feceb66ffc86f38d952786c6d696c79c2dbc239dd4e91b46729d73a27fb57e9` |
| `crash/run8/trace.jsonl` | 2,191,109 | `8e63e89a9c7265d55b4096319d151ab895f0bdf9898609167a3591aecbdb03d7` |
| `deviceloss/err.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `deviceloss/mode.log` | 884 | `42d7fc3ee243e552cb98ebc3cd51c434fd5eae2bd9cab791f4a751e4aaaaf740` |
| `deviceloss/out.json` | 7,972 | `820d2e3c60d363688d1f471b370cab878307c924e26b3d36413336d7bbf88453` |
| `deviceloss/rc.txt` | 2 | `9a271f2a916b0b6ee6cecb2426f0b3206ef074578be55d9bc94f6f3fe3ab86aa` |
| `deviceloss/trace-events.jsonl` | 803 | `dcad8ff043c3e947196b9eaf3ed59a5fcae25c2e9b3b8f89f5990012fb5c6bdd` |
| `deviceloss/trace.jsonl` | 899,354 | `87ae9cad09b80cccb3a70eb5df7b9efcec6b37a66dcc2c020f69d4fdf50dcc2d` |
| `deviceloss/trace.jsonl.gz` | 110,612 | `1f8594f46a89a60955df9059b49888b5f5633ae7e523e11e34ee899a77807b15` |
| `e2e/run4/err.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/run4/logcat.txt` | 3,480 | `7b2eeff29d3d582129ecd517cd71cf0a03ac03067e87575dffecaf91ac87cfdd` |
| `e2e/run4/out.json` | 5,596 | `9a70bca2a92f190df9c63ea5e7f4929e00f615644bbbf5496378f5cfb5f7841a` |
| `e2e/run4/rc.txt` | 3 | `13bf7b3039c63bf5a50491fa3cfd8eb4e699d1ba1436315aef9cbe5711530354` |
| `e2e/run4/trace.jsonl` | 945,679 | `3d0668089c80e4952a477da253f3ea83ec7c23f37daae0d1f332c46317619db0` |
| `e2e/run4/trace.jsonl.gz` | 117,333 | `eb12a90fb0a5cb17b36524e8d19e37536bc83df47ce4d96bd8cfa72599b08d23` |
| `evidence-stats.json` | 44,261 | `569e543f9143067201904afd9360ba4bdca921eceaee46507c79601e0996337b` |
| `fallback/legacy-media-run/err.txt` | 1,008 | `ebe1af0658a947df3528938e90df34c713662e048c636db4ee76fd94bb91f316` |
| `fallback/legacy-media-run/out.json` | 1,957 | `006a7eb6d005aa969f088f3c9c1649ad1d7b137121e848c4c03cf3630007f99a` |
| `fallback/legacy-media-run/rc.txt` | 2 | `9a271f2a916b0b6ee6cecb2426f0b3206ef074578be55d9bc94f6f3fe3ab86aa` |
| `fallback/legacy-media-run/trace-events.jsonl` | 708 | `8d61c0a14b45faf83619f4bc588b74ded000427c5b603eb827559dbde3bbac68` |
| `fallback/legacy-media-run/trace.jsonl` | 37,224 | `637faf31ce9c73b8134cabab2479f190eb96a681e80afb93d8b51c97baf0a3e0` |
| `fallback/legacy-media-run/trace.jsonl.gz` | 1,955 | `6e90a493b2c3ef4528e7e4d29b76ff642ab8acc25ff24094fa4acd0df960ebf7` |
| `fallback/media-auto/err.txt` | 524 | `6d7966f7fd37af86c554640beab90170999deea0478b781393e1b78e20c8d4e1` |
| `fallback/media-auto/out.json` | 1,808 | `d86abc99d7a2bc70f0196f320ae9a431a817d9d449a45d7ade15509e7a2291b2` |
| `fallback/media-auto/rc.txt` | 3 | `13bf7b3039c63bf5a50491fa3cfd8eb4e699d1ba1436315aef9cbe5711530354` |
| `fallback/media-auto/run.cmd` | 479 | `569eacc416e132339a659189a09ed78ba983ebc49709d12765cb7a5727b516cc` |
| `fallback/media-auto/trace.jsonl` | 36,932 | `2cc07675121805f83196d02c643f65a85098d744552d33e8d18b3c67b45cc4c9` |
| `fallback/session-auto/err.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `fallback/session-auto/logcat.txt` | 3,673 | `e1cc2b35a93db1a05051fe00e2fb04601e555b7e909e76fae89710c2d287c640` |
| `fallback/session-auto/out.json` | 6,401 | `315f9c457382900807893d09acfae2310a7367591160f094f0a45710e6ee0280` |
| `fallback/session-auto/rc.txt` | 3 | `13bf7b3039c63bf5a50491fa3cfd8eb4e699d1ba1436315aef9cbe5711530354` |
| `fallback/session-auto/run.cmd` | 690 | `183ef3f24fcb1bc552e5574fa4761701a2511fe734898ed819d36d438dc3f9b7` |
| `fallback/session-auto/trace.jsonl` | 253,933 | `a56d70ab2a139148d85a2c1e9db8f06649d29a7b9f10bc29af6fc48b907a16cd` |
| `fallback/session-auto-pre-fix/err.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `fallback/session-auto-pre-fix/out.json` | 4,417 | `beb491861facaaad8ef180fc71f9d95b5a3a56473d45c578bf916f593644bac5` |
| `fallback/session-auto-pre-fix/rc.txt` | 3 | `f1b2f662800122bed0ff255693df89c4487fbdcf453d3524a42d4ec20c3d9c04` |
| `fallback/session-auto-pre-fix/run.cmd` | 541 | `0940c3fe4f5e728909e32c068987f53209a347188086458137bac8887f594ad6` |
| `fallback/session-auto-pre-fix/trace.jsonl` | 2,359 | `582a5dcabc93eee9a7efc0c2af6ace3c60b3ec03dc968d684f99dc0899821f12` |
| `gates-python-final.txt` | 948 | `911897e85b42df63f40ac76192514dd89dffce4494daa0e8df2e0d112867d282` |
| `gates-rust-final.txt` | 80,117 | `de7d8721e2642e91002c1d9ec913e5bd455426c4aa7d5527a25a1e0abe46e964` |
| `keyframe-recovery/run9/err.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `keyframe-recovery/run9/logcat.txt` | 1,873,248 | `f1611c47a364dfda3751febb5353389a266515d85c4494013dd5b54ca505acc9` |
| `keyframe-recovery/run9/out.json` | 8,027 | `7f4275b5dc8ec7e853acb1c11c9f0903c1d334423f1f4a55e20a7120a5330d7e` |
| `keyframe-recovery/run9/rc.txt` | 1 | `5feceb66ffc86f38d952786c6d696c79c2dbc239dd4e91b46729d73a27fb57e9` |
| `keyframe-recovery/run9/trace.jsonl` | 715,647 | `d9bb1832a9e78b10f18408bcc4cc233c3e8095b62a6e8fc15e10b57cb423416e` |
| `logcat-key-lines.json` | 52,477 | `794e584768d6d1cdc1e70ec0ddea770938dfcaf4587f97a7c663fa2185928877` |
| `probes/major1-media/cmd.txt` | 308 | `6c419a47f43af380a98505145ce79ad69d7939b858faa84986fe13dfde3ed047` |
| `probes/major1-media/rc.txt` | 3 | `f1b2f662800122bed0ff255693df89c4487fbdcf453d3524a42d4ec20c3d9c04` |
| `probes/major1-media/stderr.txt` | 171 | `a499baa529384a51da148b5aeda8edd789b9e3b59afe3485ab1cb1eb56a98dec` |
| `probes/major1-media/stdout.json` | 826 | `fac85f09224a6ee9be90fe1be0916014a6fec0fb41eac1ca928db884cff33577` |
| `probes/major1-media/trace.jsonl` | 154 | `77f3bec22d7f098685a1468ce134b4933accbef6c60eab60e71bea8640019c11` |
| `probes/major1-session/cmd.txt` | 326 | `8a6bf51b2881e3e9fef502fb7f1345ccb4a548f03b720de4eba77de114d08ec8` |
| `probes/major1-session/rc.txt` | 3 | `f1b2f662800122bed0ff255693df89c4487fbdcf453d3524a42d4ec20c3d9c04` |
| `probes/major1-session/stderr.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `probes/major1-session/stdout.json` | 2,998 | `d4ba877fc97fb80418688462b28bf58d9467ae6046d9b74e227cb8f94923482a` |
| `probes/major1-session/trace.jsonl` | 278 | `1ec1624735f546503aa31dd34c41d4c8c5802e02cb56c4fec89df4e86e66701b` |
| `probes/major1-summary.json` | 1,331 | `cdf1f0d37879a1c7acd8e36f2a51ec53336b224ed293299533867c8aa7de383c` |
| `probes/release/auto-err.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `probes/release/auto-out.txt` | 3,628 | `4d7e08bc377263c100778d463fe2fa93fa8a7a5e40ea5affa9fbffaa9cd946c1` |
| `probes/release/auto-rc.txt` | 3 | `13bf7b3039c63bf5a50491fa3cfd8eb4e699d1ba1436315aef9cbe5711530354` |
| `probes/release/auto-run.cmd` | 384 | `99aec7c6957029b60ab6df53f4dee4e2f9d60116bfd44b2a6c974d96cab2f831` |
| `probes/release/auto-trace-auto.jsonl` | 30,374 | `c14595512646f70a09e5157b86cfc816ce4853964cad4641f95fc89466847f1a` |
| `probes/release/major1-err.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `probes/release/major1-out.txt` | 2,926 | `e21baae53d1a2b2386ff42172ddd85729cc1b71bc910363db6abd04924cf1055` |
| `probes/release/major1-rc.txt` | 3 | `f1b2f662800122bed0ff255693df89c4487fbdcf453d3524a42d4ec20c3d9c04` |
| `probes/release/major1-run.cmd` | 353 | `9598d72da46bd6fa7fb867521883feae75a5ad6ce7b5f2766a9168e88746f62e` |
| `probes/release/major1-trace-major1.jsonl` | 278 | `787c7c6ed364cad9460bd796b2b8e93257c7a56ae698260f23ee71be5ae651bc` |
| `probes/release/version-err.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `probes/release/version-out.txt` | 543 | `1edc755d1a0cd7cd7bcfcc32705d347558255818e0c3dfd88eb9dd3d8e5d9243` |
| `probes/release/version-rc.txt` | 3 | `13bf7b3039c63bf5a50491fa3cfd8eb4e699d1ba1436315aef9cbe5711530354` |
| `probes/release/version-run.cmd` | 166 | `e7131f231c407780c569510f25bed776228ea46c4ce9b695f51fcee02a126986` |
| `release/auto-release-3.0.0-beta.6.json` | 1,317 | `7d56ab0a0f7493e91a05593296af8b7445c5837b5877ef0d37d5bd414b4aadcf` |
| `release/build-facts.json` | 1,157 | `6d07167bed7832cce79151b85a63bacda3b0391bf659d50499382e42585f076b` |
| `release/github-actions-rust-ci-0754ab5.json` | 1,864 | `20c7f1e51a037806fc617af78b588d82363aa716e4a40b2d5f316c0d946b9c47` |
| `verifier-report.md` | 105,430 | `ec085e8d4b09dee962685c6f3d91d5b753a9aa09f742aa707758ef8ed277f21e` |
