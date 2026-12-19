# Stage 12 Evidence Index — DroidExtend 3.0.2

阶段 12（修复 2.4.9 应用内更新 InvalidPath 与 3.0.2 热修）验收证据索引。由 `docs/evidence/stage12/scripts/build_stage12_archive.ps1` 生成。

## 摘要

| 项 | 值 |
|---|---|
| 生成时间 | 2026-12-19 |
| 归档载荷文件数 | 90（另有 SUMMARY.md、EVIDENCE-INDEX.md、INVENTORY.txt 与 MANIFEST.sha256） |
| 归档载荷总字节 | 3,178,059 |
| 仓库 HEAD | `893f2e9`（分支 `rust-rewrite`；阶段 12 改动未提交，发布后以 release commit 为准） |
| 目标版本 | 3.0.2（热修正式版；versionCode 78；24 处版本字面量） |
| 复核 | `verifier-report.md`（lead 复核，14,919 B，`26934d5c…`，PASS（带边界），BLOCKER 0 / MAJOR 0） |
| 发布事实 | 发布前快照；发布后回填 docs 报告 §5.2 与 `release/release-record.md` |

## 分组统计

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

## build: 产物哈希/APK 可复现/构建日志

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage12/build/apk-badging.txt` | 1,318 | `7e99acec43ff861839654fc1ac18a6bb15ae78cd769aee491a4f5b8e7244279b` |
| `docs/evidence/stage12/build/apk-repro-build.txt` | 5,397 | `88b25835c1ff08e8bd70617e4ac30d18877632506d7b6804a8e808b820dd8424` |
| `docs/evidence/stage12/build/apksigner.txt` | 996 | `d10b1210de3b6b6dda6e691974cbb256d72b5b296e8d00a6fa36b363b22070e2` |
| `docs/evidence/stage12/build/artifact-files.txt` | 151 | `0e884199490257f351b92aff3c6823fc046c8e132ee4f64597611b63fbe658d3` |
| `docs/evidence/stage12/build/artifact-hashes.txt` | 720 | `42706721a32bfdee7eafad96934175ddd9aea107b9e14ac105715b2d5185715c` |
| `docs/evidence/stage12/build/build-all-final.txt` | 14,784 | `e0175487d199c7e72af2df79a20b53494a83f3a71f79152427b7efa5c3bda5ba` |
| `docs/evidence/stage12/build/exe-version.txt` | 53 | `034193056ac8b9fdb8ac11eeca182ea159e97fa31bbaba6c423bbea9572f2d7d` |

## evidence 顶层: 索引/摘要/复核报告

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage12/verifier-report.md` | 14,919 | `26934d5c73a36b3e29a6a31df9e9345e493aae03ce714fe1ac8de42f37173a17` |

## gates: 门禁日志（20:26–20:28 首跑与 20:48 冻结后复跑）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage12/gates/build-all.txt` | 7,038 | `2cc724270f77a69184c0e72e4fc7710bdb1dbcf3a4205c67fec0fe838734b561` |
| `docs/evidence/stage12/gates/build-all-final.txt` | 14,784 | `e0175487d199c7e72af2df79a20b53494a83f3a71f79152427b7efa5c3bda5ba` |
| `docs/evidence/stage12/gates/cargo-test.txt` | 95,439 | `37b2692d25d975fb746458deae8a0ed6f5cc1d6587a7e0b9c25cd4ca532d0cc7` |
| `docs/evidence/stage12/gates/clippy.txt` | 72 | `d8e7be27693f18bdd0bb2bc7fac7ff672e29e0751c2e6f3e6d114e7550864c9f` |
| `docs/evidence/stage12/gates/en-locale-test.txt` | 95,439 | `62e4a19983b85cb708b83e1c84cc11b66f693356aee4344337a4dab5e7d46606` |
| `docs/evidence/stage12/gates/exitcodes.txt` | 410 | `a653f482de0b19c4f4c2d648ef63c1f7f5650daccd7af7c6830b3b8947488b6a` |
| `docs/evidence/stage12/gates/fmt.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `docs/evidence/stage12/gates/run_gates.py` | 1,738 | `f93b70efd0536182f5082bc9dd51d6560a08ff28ff2b90a0fa5693340c045c3e` |
| `docs/evidence/stage12/gates/run_gates_final.py` | 1,768 | `f98656823577562c249989007869b489d2adf535626bea502ceced2fd8127acd` |
| `docs/evidence/stage12/gates/verify-version.txt` | 65 | `0d5b0e8a85d389379693ac374854eb3dd0165eb40eef261854798833561d01ae` |
| `docs/evidence/stage12/gates/xtask-check.txt` | 99,818 | `e2ae5ed7e323c71c3ada1061304bf59773b290471b536116d64e8b092606b30d` |

## probe: 安装器 /DIR 盘符根低权限探针（6 场景 + 19 路径规则）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage12/probe/compile-matrix.log` | 3,652 | `449a91e054b8ac04aaef80c5d67ebceb78ba98828e65d97c9df69e709419f533` |
| `docs/evidence/stage12/probe/compile-old.log` | 3,594 | `2e147cf637753a8f8d572c79f61890afa95008d85e42d7e7e9bc8a1e16e34148` |
| `docs/evidence/stage12/probe/compile-probe.log` | 3,650 | `043f202e1d28a9d9a4c1925aec41cf97f9a62a55f100aca6517e382329409af1` |
| `docs/evidence/stage12/probe/dummy.txt` | 38 | `0012295aaf35e10fcae6a1ec33f071bce9f5ff9a8b1d076a1d901de2aa4fa682` |
| `docs/evidence/stage12/probe/hotfix.inc` | 2,456 | `337ba6d31119fbe6b742c9f3a8a1bbc45da046c307a50480f1b35502314dc9ab` |
| `docs/evidence/stage12/probe/logs/matrix.log` | 3,937 | `fcf88db873178379992c262cf4e8d82e9fc09845bc45948c271b2ea9d25adab4` |
| `docs/evidence/stage12/probe/logs/old-rootdir.log` | 1,662 | `d7fca2d219e6e3a42648ecea4cd96dac7d822dec182bb7ebf4061fb14159c4ea` |
| `docs/evidence/stage12/probe/logs/old-valid-dir.log` | 2,912 | `f6dadb97c5bf8336df66c4d396588cf78f946c009f2cab49e22ef31e13677308` |
| `docs/evidence/stage12/probe/logs/probe-rootdir-default.log` | 3,028 | `f7b1bf396c1aa7af2dfcca833709ec5635ff23a6afb700eec8d06aafc2fdfa0e` |
| `docs/evidence/stage12/probe/logs/probe-rootdir-prev.log` | 2,943 | `b6af15267c0dccd81eadcb0ba75754b74bfd07f559ba640ef8220f6d17788ceb` |
| `docs/evidence/stage12/probe/logs/probe-valid-dir.log` | 2,912 | `7d91ec8755ddd9238934639831923848662a658e47ec76a536b253505fcb1c0e` |
| `docs/evidence/stage12/probe/matrix.iss` | 4,368 | `ab6b6c0b4abf175bc9c1b27747d3e9e87cfcb0d3e0a58afd65528b2971c8336e` |
| `docs/evidence/stage12/probe/old.iss` | 507 | `b1fdd54da512466263f136643947fe898103be15eae1518b8fb0163bc43a07df` |
| `docs/evidence/stage12/probe/probe.iss` | 2,919 | `7b792eb24bd8e29db2dd103427974acea13903d52505cce7b1d3d65edeec1033` |
| `docs/evidence/stage12/probe/README.md` | 2,075 | `ae4f2e9bda178ce37e81f2bc2df4297d60038de5d264bb5e2855e340843d413b` |
| `docs/evidence/stage12/probe/results.json` | 3,663 | `c861c791dcd43b892e094fe07ffb44fcca660100834c1f42e527c3ddc0ae0a1d` |
| `docs/evidence/stage12/probe/run_probe.ps1` | 3,893 | `54cb39c0d908bc2eccdae6540cde91f5990355c4793cba614954552092a61e24` |

## release: 发布记录（发布后回填 release-record.md）

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage12/release/README.md` | 4,188 | `afdd36b6532b1b62363d40f690b1411750fed4f4656d97053d324d6b389da0b6` |

## scripts: 归档脚本

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage12/scripts/build_stage12_archive.ps1` | 13,797 | `0b4d59ae1f4467a196196221c5485de5105631b8be19964b0ca6da409d8fa75f` |

## upgrade: 19:58 早期构建真实 2.4.9→3.0.2 升级与冒烟

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage12/upgrade/before-dir.json` | 2,555 | `7a06c028be70fdf8826a5b885e894fdae3b01b9d78d4df88cba29a8f73793a1a` |
| `docs/evidence/stage12/upgrade/before-reg.json` | 251 | `100a43f078c817561072347be0216b6b5123a6976231181df29866bca7dc941e` |
| `docs/evidence/stage12/upgrade/before-settings.json` | 1,044 | `16885ef4b9a8a0903793268d05e8b6f673df3632e11c6a78b98638310393eb59` |
| `docs/evidence/stage12/upgrade/evidence/01_installed_main.png` | 53,471 | `ca25497a75f46ea3ee1700245778035a74a92a634c26b7756e53c13e23cfaee4` |
| `docs/evidence/stage12/upgrade/evidence/02_installed_settings.png` | 41,237 | `b277f440feb2e4adf4123e397de6c81f86eb36a1835ccc9b916efdd99ac6ccd0` |
| `docs/evidence/stage12/upgrade/evidence/03_installed_about.png` | 60,367 | `f5c153251b1bfd97b36ca5d5f91bbfd7f03b44d3d839c22a98143e0b26d0117f` |
| `docs/evidence/stage12/upgrade/evidence/installed-smoke.log` | 342 | `01448433a0baa02edc7dc3f209ecc5550418f7c092d97a0365504bf849a85b7d` |
| `docs/evidence/stage12/upgrade/evidence/post-upgrade-smoke.json` | 3,367 | `30571152c1098480be139db464f416612bea3c6c42b89b2fdb631062668cc9fc` |
| `docs/evidence/stage12/upgrade/post_upgrade_smoke.py` | 3,444 | `b47f0b3f626526b447205f90c57c3b3b9f096414de263eedfc7f7665824c6201` |
| `docs/evidence/stage12/upgrade/real-install.log` | 14,098 | `11bccd14018e020f34b769f9c454c23dffb85b75f847e70a9bc31409d4d8df2d` |
| `docs/evidence/stage12/upgrade/run-result.json` | 124 | `3a952c11230c513a50a79d227b870d02de74d0977c75715fefebd28c11ff6c04` |

## upgrade-final: 最终冻结 Setup 真实 2.4.9→3.0.2 升级与冒烟

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/evidence/stage12/upgrade-final/after.json` | 5,677 | `b945f63ed14c03bc8ea64c4c84c5cdd9bb272e7f7a8d72f72e2d59fc26d6d1ae` |
| `docs/evidence/stage12/upgrade-final/analyze_final.py` | 1,509 | `1834d3fad52d483fd31fd9d35b3f178ad4a01659156e1a0cf363ec5812f156a5` |
| `docs/evidence/stage12/upgrade-final/before.json` | 16,752 | `7cc1fcf7a3b911aebaa761e02ef04e0f8598088aaf65697cfdc19ef8ee26c553` |
| `docs/evidence/stage12/upgrade-final/DroidExtend.log` | 333 | `55fab88759ffaebb79cac7c9cb9859141623db5ff1d9029dca55e7e496acda93` |
| `docs/evidence/stage12/upgrade-final/evidence/01_installed_main.png` | 52,400 | `47098840889ba024b900c2cb2654da2633bd6bce395232232c920dedb1f0c1be` |
| `docs/evidence/stage12/upgrade-final/evidence/02_installed_settings.png` | 41,238 | `a07ccec58e4a83e5fd788dd11e80b1a3237c24fe7fd36ebd873a7b4ae8efe4b5` |
| `docs/evidence/stage12/upgrade-final/evidence/03_installed_about.png` | 60,386 | `de90a0385f2721014d0f059afa721be302b8995e27667856ca74de4a6f40b2fb` |
| `docs/evidence/stage12/upgrade-final/evidence/installed-smoke.log` | 342 | `a6985d7c9c718c7833ede93eaa35e452a4d44b90f40d589dc9cb640aa688ff50` |
| `docs/evidence/stage12/upgrade-final/evidence/post-upgrade-smoke.json` | 3,395 | `9bafa938bd968d7a8ce8557415cf67a4bedcf848e6263bf5ff7269cb282e6119` |
| `docs/evidence/stage12/upgrade-final/real-install-final.log` | 14,047 | `02cffc0e1fea317054ea7b67239cb1ed09df4fed06c1a6b7efec7ac1c47f133d` |
| `docs/evidence/stage12/upgrade-final/restore_249.py` | 722 | `af79cb76c7ee86473c9b94ef68633bc08ebf89e281ac9ca65bbcc940cc6d2e7a` |
| `docs/evidence/stage12/upgrade-final/run_final_upgrade.ps1` | 832 | `580ceaefc18107ebf61ff062ed3311fd5ace2734cdaa6468e77eb364893bff60` |
| `docs/evidence/stage12/upgrade-final/run-result-final.json` | 188 | `9471b446fbf9479d270670d33aff90d39367a235d2b7c435d87d4e0bd6b88144` |
| `docs/evidence/stage12/upgrade-final/settings.json` | 1,052 | `0da5d9218edbc1f6a18f4a284de49336d882dae018e177c6dabc4b4b7b610e9a` |
| `docs/evidence/stage12/upgrade-final/snapshot_final.py` | 1,351 | `0f9577491628cd13de98019102baeba6460a388883593c495108e7a81afffbb8` |
| `docs/evidence/stage12/upgrade-final/upgrade-analysis.json` | 2,128 | `b32f15046304319ad9671b8e6e078254298fe6a252fb630f3f1c9de366878a83` |

## 报告: 中文/英文验收报告

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `docs/ADR.en.md` | 142,532 | `b5bfe777fa5ee153ebe8d4ecd6bba73d491c325c3da49d2fe030cc95d4296c2b` |
| `docs/ADR.md` | 128,027 | `5777b123ab0e1e753d44cf002d53ac2013f90e7dac00d4ba3742506a254a227c` |
| `docs/STAGE12_FIX_2_4_9_IN_APP_UPDATE_AND_3_0_2.en.md` | 35,858 | `7a1779d53f52597564b4c68cb57120eb5af768c44bff640941866a2fba8c1415` |
| `docs/阶段12-修复2.4.9应用内更新失败与3.0.2.md` | 34,050 | `d15c968801dce92fca1c097a865e5d2d21b80ab31999fe23096213ac56cb77ea` |

## 冻结源文件: xtask/Cargo/ISS/CI/ADR/README/日志/许可

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `.github/workflows/ci.yml` | 12,069 | `5bc4b17bef1112e1a7fbffb249ab5b27134762522ff0deb6aacf3957a16a5e7e` |
| `.github/workflows/rust.yml` | 2,885 | `76f16deed1ee6bd4c55e55609aa59d0986687ae18228018a742544d680249895` |
| `AGENTS.md` | 9,855 | `aa2069af2f1831b53de4b2f9080cde9223e60235822e17b3a18fb1657eb5ae64` |
| `android/AndroidManifest.xml` | 2,374 | `8a66fa6b32ce1ccd3a3056232ac908ef285456c06d5c428dcfd72a65dc944f15` |
| `CHANGELOG.en.md` | 682,138 | `60bab1a1f9c77baa649be2788d67538dcde274da257f4c3a9b07495c59ad8713` |
| `README.en.md` | 97,410 | `3040dbf0dea3d0ad4ee133fdc93ed77c6deadceac4ee45920d170b3ed7e27e72` |
| `README.md` | 85,081 | `a67722d99e6e8561a88d70f513ac3876a74ba7074f4d6c74e67795a42731660a` |
| `rust/Cargo.lock` | 66,568 | `f69bfdf6770ec3f6792a8271d79d4d061682ea2ead2d6a2c641b2040f5a43b6b` |
| `rust/Cargo.toml` | 2,946 | `2cd4e1ec97050004a0df5ac06a0fd929f353cc65c1b4b5dfa04ee0fe2a1a4196` |
| `rust/xtask/Cargo.toml` | 445 | `07a311df82aff2f800b7ab15a4e04fedd6895427f7f21e9cfa7c3d588ff0630c` |
| `rust/xtask/src/autorel.rs` | 58,262 | `4a0db179a86c3d1212dfa74d23ae0ea84ebf31d91f626449d466cc6f227c292e` |
| `rust/xtask/src/build.rs` | 74,690 | `302b9e4797cc5c221d0ac5ac0f8bbe0f5dbfed5214bda3474344f17ec4e32d3c` |
| `rust/xtask/src/main.rs` | 66,308 | `1aefa94d4e238c5a9175fdab8d2b31a3a6a5b4495bd21d26ffff282e12ad70f2` |
| `rust/xtask/src/release.rs` | 113,599 | `14f4cacb922be6f98052d99e69029a6eb1cd343f02e3f560a6a151cfe202afa1` |
| `rust/xtask/tests/stage9_packaging.rs` | 27,325 | `a932f7424baeff69d222d40ef2f309e1c62d121e19b1b62327ebbae2968b910a` |
| `rust/xtask/tests/vdd_install_cmd.rs` | 39,708 | `e86b502799d4c2a7b1cb7b41a9ec88688391cc3206265cfd1c107e434b052751` |
| `tools/installer/DroidExtend.iss` | 27,800 | `5613e1ee4b6c02ba1311daec621982c03d52f287796a1606ab7f6c4993b0d751` |
| `tools/toolchain.lock.json` | 1,855 | `3a94b88769f7cd6841b4666ce7ffb8d39a02aeb56ff15e562194db69e5298b15` |
| `第三方组件许可.txt` | 13,916 | `b6b5046a2356e67714a905007d106e086835d849ac326baac2ecec3eec83e731` |
| `开发日志.md` | 623,646 | `c5359341e36013aa79ba48bdec16b3632d061b7701b4db8ab28dd5ca553d955f` |

## 发布说明: notes-3.0.2.release.md

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `dist/notes-3.0.2.release.md` | 24,957 | `823badd2abfb830bff02ca203bd40509f79860f9bcb45ced7f2419d241197a6b` |

## 对账与说明

- 门禁：`gates/exitcodes.txt` 6 项 exit=0（fmt/clippy/cargo-test/xtask-check/verify-version/en-locale-test）加冻结构建记录；20:26–20:28 首跑、20:48 冻结后复跑（build-all 不再重跑以保冻结 hash，见 20:37:17 `build/build-all-final.txt`）。
- 产物：`build/artifact-hashes.txt` 记录 Setup 28,164,666 B `6e5b974f…4943`、APK 157,987 B `e7f0adda…61f3`、dx-app 4,889,600 B `1e177f74…04a7`、notes 24,957 B `823badd2…197a6b`；`build/apk-repro-build.txt` 证明 clean copy 重建 APK 同 SHA；`build/apk-badging.txt`、`build/apksigner.txt`、`build/exe-version.txt` 为独立核对。
- 探针：`probe/README.md` + `results.json` + `logs/`（6 场景）；`probe/matrix.iss` 19/19 路径规则。
- 真实升级：`upgrade/`（19:58 早期构建）、`upgrade-final/`（20:40 最终冻结包；`run-result-final.json`、`real-install-final.log`、`before.json`/`after.json`/`upgrade-analysis.json`、`evidence/` 9/9 冒烟）。
- 归档包：`dist/Stage12-Evidence-and-Release.zip`（固定时间戳 1980-01-01T00:00:00Z、.NET ZipArchive CompressionLevel Optimal / DEFLATE、MANIFEST.sha256 逐行 `<sha256>  <size:>10>  <rel>`）。发布前快照；发布后只回填 docs 与 `release/`，不重写该 ZIP。
- 索引文件本身也在归档包内；MANIFEST 涵盖除 MANIFEST 外的全部条目（含 SUMMARY.md、EVIDENCE-INDEX.md、INVENTORY.txt）。
