# 阶段9（构建与升级链）独立复验报告

- 验证角色：stage9-verifier-2（独立复验；只写本报告与 `D:\probe_test\stage9-verify\**` 临时产物，不修改实现/文档，不 commit）
- 验证对象：worktree `D:\probe_test\droid-extend-s9`（分支 `stage9-packaging`，HEAD `d6e7d25`，阶段9改动未提交：`git status --short` 显示 4 个修改文件 + 5 组未跟踪文件，`git diff --numstat` = rust.yml +38/-2、build.py +14/-10、main.rs +1839/-13、ISS +152/-33）
- 复验时间：2026-12-19 05:56–06:05 +08（首轮报告：同目录 `verifier-report.md` 上一版，结论 FAIL，仅 MAJOR-1；本报告为修复后复验并覆盖写回）
- 关键文件 SHA256：`rust/xtask/src/main.rs` 87,804 B / 2,666 行 `878ec9897f046c1d05207af040f7854bf9b52d8de389fbf6c080d1321f823418`；`tools/installer/DroidExtend.iss` 21,023 B / 376 行 `5c0a362333e9c3058bfa931fd1f318224dde825bacdba8b8e9d3289ef97b1d93`；`android/build.py` 10,874 B / 263 行 `da1cc21aaeb169e5df48bc84aad4198233bf3ec69e855d0bc7f0af07c6bc2e16`；`.github/workflows/rust.yml` 2,920 B / 87 行 `c72a2ab40c2286b019958ffa62afb590453dc74c9e02e098a160bfe8720872ae`；`tests/test_stage9_packaging.py` 6,155 B / 151 行 `f08501cdc33c5549248adeb5ba3d6647fc84e1ebc05c2f7a19bda3ce724f5911`；`tools/toolchain.lock.json` 2,078 B `71aab33d4cc3e0e7b92eabdd34adbf7dcdcdd7e7ad64232fe1e7d4229307875d`
- 独立日志与临时输出：`D:\probe_test\stage9-verify\logs\`（`rc.txt`、`fmt.log`、`clippy-xtask.log`、`test-xtask.log`、`unittest.log`、`xtask-check.log`、`build-info-rust-cwd*.log`）、`D:\probe_test\stage9-verify\build-info-rust-cwd.json`（111 B，无文件参数）与 `build-info-rust-cwd2.json`（245 B，带 `rust/Cargo.toml`）
- 验证边界：只读审查 + 本地离线门禁 + 命令行探针；未执行真实 APK/EXE/安装器构建、未运行 ISCC 重编译、未执行真实 UAC 安装/升级/卸载、未运行 GitHub Actions、未运行 auto_release/release.py、未修改真实设备/VDD/注册表。

## 结论：PASS（本地可验证范围，带边界）

- **无未关闭 BLOCKER / MAJOR。** 上一轮唯一阻断项 **MAJOR-1 已修复并独立复核关闭**：`xtask build-info` 改用 `repo_root()`，在 `rust/` cwd（CI 默认工作目录）实跑 `version_code=72`、`version=3.0.0-beta.7`，带 `rust/Cargo.toml` 时输出 `path=rust/Cargo.toml` 与正确 SHA256；CI 同款 `build-info --json rust/Cargo.toml` 亦 exit 0。
- **MINOR-1 已关闭**：安装器自启清理文档已统一为“仅卸载清理（usUninstall）；升级 PrepareToInstall 只 taskkill，不清自启”，中英报告互指文件名已补齐（CN:8 / EN:6），verifier 状态已事实化（首轮 FAIL/仅 MAJOR-1，修复已说明，复验待出）。
- 剩余 **MINOR-2**（原遗留：toolchain.lock 6 个产物哈希本地缺失且无自动校验）、**MINOR-3（新）**（文档数字偏差：EN 报告两处称 IssUninstallPolicy 8 tests 实为 6；report.md/CN/EN 的 ISS +185、rust.yml +27 与 git diff 不符）与若干 OBS/GAP/UNVERIFIED，均不影响本地门禁与 MAJOR-1 修复结论。
- 真实构建、真实 UAC 安装/升级/卸载（含 `/DELETEUSERDATA` 运行时行为）、CI runner 实跑、签名 APK 与 `dx-update` 端到端升级链仍为 **UNVERIFIED**；不得据此宣称发布级可用。

## 1. 独立门禁复跑（全部 exit 0）

工作目录 `D:\probe_test\droid-extend-s9\rust`（`cargo` 来自 `C:\Users\15530\.cargo\bin\cargo.exe`，`TEMP/TMP=D:\probe_test\stage9-verify\tmp`，全部 `--offline`）：

| 门禁 | 命令 | 结果 | 独立日志 |
|---|---|---|---|
| 格式 | `cargo fmt --all -- --check` | exit 0，无输出 | `logs/fmt.log`（0 B） |
| Clippy | `cargo clippy -p xtask --all-targets --offline -- -D warnings` | exit 0（日志仅有 PowerShell 对原生 stderr 进度的 NativeCommandError 噪声，无 rustc/clippy 警告） | `logs/clippy-xtask.log`（846 B） |
| xtask 单测 | `cargo test -p xtask --offline` | exit 0，**35 passed / 0 failed / 0 ignored**，含 `tests::build_info_from_rust_workspace_cwd_uses_repo_root ... ok` | `logs/test-xtask.log` |
| xtask check | `cargo run -q -p xtask --offline -- check` | exit 0；首行 `version check: PASS (3.0.0-beta.7, versionCode 72, 28 literals checked)`；末行 `Result: PASS - 36 suites; 1193 passed; 0 failed; 0 ignored` | `logs/xtask-check.log`（177,692 B） |
| 阶段9 Python 静态测试 | `python -m unittest tests.test_stage9_packaging -v`（仓库根） | exit 0，`Ran 15 tests ... OK`（0.005 s） | `logs/unittest.log` |
| build-info（rust/ cwd，无文件参数） | `cargo run -q -p xtask --offline -- build-info --out D:\probe_test\stage9-verify\build-info-rust-cwd.json` | exit 0；JSON 111 B：`version_code:72`、`stage:6`、`stage_name:"input-touch"`、`files:[]` | `logs/build-info-rust-cwd.log`、`build-info-rust-cwd.json` |
| build-info（rust/ cwd，带 `rust/Cargo.toml`） | `cargo run -q -p xtask --offline -- build-info --out D:\probe_test\stage9-verify\build-info-rust-cwd2.json rust/Cargo.toml` | exit 0；JSON 245 B：`version_code:72`，`files:[{path:"rust/Cargo.toml",size:2922,sha256:"34ae7f17…35e9"}]` | `logs/build-info-rust-cwd2.log`、`build-info-rust-cwd2.json` |
| build-info（CI 同款） | `cargo run -q -p xtask --offline -- build-info --json rust/Cargo.toml` | exit 0；stdout JSON 同版本/version_code 72/path=rust/Cargo.toml/sha `34ae7f17…` | 本轮终端输出（并与证据 `docs/evidence/stage9/build-info.json` 互校） |
| release dry-run（rust/ cwd） | `cargo run -q -p xtask --offline -- release --dry-run --notes ../dist/notes-3.0.0-beta.7.release.md` | exit 0；`version check: PASS`、notes `[MISSING: 系统找不到指定的路径]`（仅因 worktree 无 `dist/`），`[dry-run] no files were written` | 本轮终端输出 |

说明：`build-info` 的 `git_commit` 为 `null`，原因是本机 PATH 无 `git`（代码支持 `GIT_EXE` 环境变量，见 `main.rs:1342`），非功能缺陷；`python` 为系统 Python 3，测试为纯静态断言。

## 2. MAJOR-1 修复复核（已关闭）

- 修复代码：`rust/xtask/src/main.rs:1432-1444` `cmd_build_info` 改为 `match repo_root() { Ok(root) => run_build_info_args(&root, args), ... }`；`run_build_info_args`（`:1364-1430`）统一以 repo 根读取 `android/AndroidManifest.xml`（`manifest_version_code` :1359-1362）、调用 `git_commit(root)`（:1341-1357）、用 `resolve_target(root, raw)` 解析 `--out` 与文件参数（:1387、:1412）。
- 独立验证（真实子进程 CLI，rust/ cwd）：
  - 无文件参数：`{"version":"3.0.0-beta.7","stage":6,"stage_name":"input-touch","version_code":72,"git_commit":null,"files":[]}`（111 B，与修复前 `version_code:null` 对比已修复）。
  - 带 `rust/Cargo.toml`：`files:[{"path":"rust/Cargo.toml","name":"Cargo.toml","size":2922,"sha256":"34ae7f17c565ab03d9fca2adf9add5260476188c53bcdaca4b7116feecb335e9"}]`；与 `xtask hash` 及归档 `docs/evidence/stage9/xtask-hash.txt` 一致。
  - CI 同款 `build-info --json rust/Cargo.toml`：exit 0，输出同上（`rust.yml:69` 的 cwd 回归守卫有效）。
- 新测试 `build_info_from_rust_workspace_cwd_uses_repo_root`（`rust/xtask/src/main.rs:2625-2649`）：通过；但它是**进程内命令分发级**测试（`env::set_current_dir(workspace_root())` 后直接调用 `cmd_build_info(&[...])`，非独立二进制子进程），并会修改进程级 cwd（并行测试下存在潜在竞态）。因此不视为完全黑盒 CLI 级测试，记为 OBS-6（不阻断：本轮已用真实二进制 CLI 从 rust/ cwd 独立复核）。
- 证据补齐：`docs/evidence/stage9/build-info.json`（399 B，含 `version_code:72` 与两个文件摘要）与 `xtask-build-info.txt`（120 B，记录写文件路径）存在且字段正确；旧报告“证据目录无 build-info 输出”的问题已解决。

## 3. 文档 MINOR-1 修正复核（已关闭；残留数字问题见 MINOR-3）

- 自启语义：`docs/evidence/stage9/report.md:9` 明确写 **on uninstall only (usUninstall)**；upgrade only taskkill and does not clear autostart。中文报告 `docs/阶段9-构建与升级链.md:18`（仅卸载时清理自启）、`:33`/`:81`（升级不清理）、`:155`（`RemoveAutostartEntries()` 仅 `usUninstall`）一致；英文报告 `docs/STAGE9_BUILD_AND_UPGRADE.en.md` 相应章节（:122-130、:249）一致。
- 中英互指文件名：CN:8 写 `docs/STAGE9_BUILD_AND_UPGRADE.en.md`；EN:6 写 `docs/阶段9-构建与升级链.md`。
- verifier 状态事实化：CN:37/92/189/231 与 EN:8/160 均写首轮 `stage6-verifier` 结论 FAIL、仅 MAJOR-1（及 MINOR-1 文档表述）、修复已做、复验待出；未再声称首轮已 PASS。
- 残留/新发现：
  - **MINOR-3（新，文档数字）**：EN 报告两处写 `IssUninstallPolicy` **8 tests**（EN:50 “8 ISS static tests”、EN:153 “`IssUninstallPolicy` (8 tests)”），紧随其后枚举的却是 6 个测试名；实际 `tests/test_stage9_packaging.py` 为 6 项（CN:208 写 6 项正确，总计 15 项）。另 `report.md:33,35` 与 CN:34/44/46、EN:120 写 `ISS +185 行`、`rust.yml +27 行`，而 `git diff --numstat` 实际为 ISS **+152/-33**（376 行）、rust.yml **+38/-2**（87 行）；不影响功能，但文档数字应修正。
  - **OBS-7（文档时效）**：本复验报告写回后，旧报告的 21,062 B / 149 行与 “FAIL、复验报告尚未产出/pending” 等表述（CN:37/189/231/299/347、EN:8/160/253/317 及 `report.md:45`）将过期，需在合入前同步为本报告的新大小/新结论（本轮写作用域仅本报告，未改其他文档）。

## 4. 数字与证据核对

| 报告断言 | 独立核对 | 结果 |
|---|---|---|
| xtask **35 tests** | `cargo test -p xtask --offline` 输出 running 35 tests，35 passed；含新 cwd 测试 | 一致 |
| `rust/xtask/src/main.rs` **2,666 行** | 文件 87,804 B，LF 2,667 段（末尾换行），wc -l = 2,666 | 一致 |
| 证据 **15 文件** | `docs/evidence/stage9/` 实际 15 个文件（build-info.json、iscc-compile.txt、python-tests.txt、report.md、verifier-report.md、xtask-*.txt 共 10 个 xtask 产物） | 一致 |
| `rust.yml` **87 行** | 2,920 B，87 行（88 段）；含 fmt/clippy/test、dx-app smoke、xtask version/verify-version/hash/build-info、Python 静态测试、informational dry-run、`xtask check` | 一致 |
| `xtask check` **36 suites / 1193 passed** | 独立复跑 exit 0，`Result: PASS - 36 suites; 1193 passed; 0 failed; 0 ignored` | 一致 |
| `verify-version` PASS，28 literals | 独立复跑 `version check: PASS (3.0.0-beta.7, versionCode 72, 28 literals checked)` | 一致 |
| hash：Cargo.toml `34ae7f17…`；lock `71aab33d…` | 本轮 build-info/hash 结果与归档 `xtask-hash.txt` 一致 | 一致 |
| `build-info.json` 399 B | 实际 399 B，`version_code:72`、`stage:6`、两文件摘要（Cargo.toml、toolchain.lock.json）；`git_commit:null` 因无 git | 一致（见 OBS-8） |
| Python **15 tests** | `Ran 15 tests ... OK`；6+2+3+4 分组，CN 写 6 项 ISS 正确，EN 写 8 项错误 | 部分（MINOR-3） |
| `report.md` ISS +185 / rust.yml +27 | git diff --numstat：ISS +152/-33、rust.yml +38/-2 | **不符（MINOR-3）** |
| `report.md:22` build-info 命令 `--out ../../docs/evidence/stage9/build-info.json`（从 rust/ 运行） | 修复后 `--out` 相对路径按 `repo_root()` 解析；从 rust/ 应写 `docs/evidence/stage9/build-info.json`，`../../docs/...` 会落到仓库外。归档 `xtask-build-info.txt` 显示写入路径带双斜杠 `docs/evidence/stage9//build-info.json` | 命令记录不准确（OBS-7；证据文件本身内容正确） |
| ISCC 编译 PASS 17.438 s → 41,530,777 B | 仅审查归档 `iscc-compile.txt`（exit=0、仅既有 PrivilegesRequired=admin warning），本轮未独立重编译 | 一致（UNVERIFIED-2） |
| `docs/evidence/stage9/verifier-report.md` 21,062 B / FAIL | 本报告覆盖写回后大小/哈希/结论变化 | 见 OBS-7 |

## 5. 新增/修改点审查（未发现新缺陷）

### 5.1 `.github/workflows/rust.yml`（87 行）

- 触发 paths 扩为 push/PR 各 9 项：`rust/**`、workflow 自身、`host/version.py`、`android/AndroidManifest.xml`、`tools/installer/DroidExtend.iss`、`tests/test_rust_settings_interop.py`、`tests/test_rust_device_interop.py`、`tests/test_stage9_packaging.py`、`tools/toolchain.lock.json`；默认 `working-directory: rust`；`permissions: contents: read`。
- 必需步骤：fmt --all -- --check、clippy --workspace --all-targets -- -D warnings、test --workspace --all-targets、dx-app --version/--help、`xtask version` / `verify-version` / `hash Cargo.toml --json` / `build-info --json rust/Cargo.toml`（cwd 回归守卫，已实跑 exit 0）；Python 步骤 `working-directory: .` 跑 `python -m unittest tests.test_stage9_packaging -v`（对应脚本可导入、15 tests）。
- 信息性 dry-run 步骤 `continue-on-error: true`：build apk/exe/installer --dry-run 与 `release --dry-run --notes ../dist/notes-3.0.0-beta.7.release.md`。release 的 `cmd_release`（main.rs:1950-1960）以 `env::current_dir()` 为 base，`resolve_target(base, raw)` 把 rust/ + `../dist/...` 解析为 repo_root/dist（实跑 exit 0，notes 缺失仅因无 dist 目录），**不是**仓库父目录，无路径解析 bug。
- 末尾 `xtask check`：先 `check_versions` 再跑全套 workspace 测试，与前面 `cargo test` 步骤有重复耗时（OBS-4，非缺陷）；不校 `toolchain.lock.json` 产物哈希（MINOR-2 原样）。

### 5.2 `tools/installer/DroidExtend.iss`（376 行）与 `android/build.py`（263 行）

- `[UninstallDelete]` 仅保留可再生产物 `_runtime`、`tmp`、`tools\tmp`，已移除旧 `{app}\*` 兜底；`ConfirmUninstall` 中英双语提示默认保留用户数据与 `/DELETEUSERDATA`。
- `[Code]`：`RemoveAutostartEntries()`（HKCU Run `DroidExtend` + `schtasks /Delete /F /TN "DroidExtend"`）只在 `CurUninstallStepChanged` 的 `usUninstall` 调用；`PrepareToInstall` 只 `taskkill`，升级不清自启；`WantsDeleteUserData()` 识别 `/DELETEUSERDATA` 或 `=非0` 首字符；`RemoveUserDataFiles()` 仅在 `usPostUninstall` 且请求时执行；`%LOCALAPPDATA%\DroidExtend` 若存在 `github.token` 只删 `data_dir.txt`/`settings*.json`/`DroidExtend.log`，否则整目录删除；`%USERPROFILE%\.config\droidextend` 与 `%DROIDEXTEND_HOME%` 从不被删除；`%USERPROFILE%` 下路径未引用。旧 OBS-1（`{app}\*` 通配删除人工放入的 github.token）仍成立（官方两路径受保护）。
- `build.py`：删除 `keytool -genkeypair` 自动生成逻辑与 `keytool` 工具变量；新增 `DX_KEYSTORE`/`DX_KS_PASS`/`DX_KS_ALIAS` 环境变量覆盖（默认值不变）；缺 keystore 在 `[7/7] sign` 阶段 `SystemExit`，文案含原因、`INSTALL_FAILED_UPDATE_INCOMPATIBLE`、路径/环境变量与 `--debug` 指引；`--debug` 在签名前输出 unsigned APK，不触发守卫。旧 OBS-3（缺密钥检查晚于编译）仍在；本轮静态审查未发现新问题（未实际构建 APK）。

## 6. 问题清单（状态）

| 编号 | 级别 | 状态 | 描述与证据 |
|---|---|---|---|
| MAJOR-1 | MAJOR | **已关闭** | build-info 改 `repo_root()`；rust/ cwd 实跑 version_code=72、带文件参数路径/摘要正确、CI 同款 `--json rust/Cargo.toml` exit 0；证据 `build-info.json`/`xtask-build-info.txt` 已补齐。见 §2。 |
| MINOR-1 | MINOR | **已关闭** | 文档自启语义改“仅卸载”、中英互指文件名、verifier 状态事实化。见 §3。 |
| MINOR-2 | MINOR | 开放（遗留） | `tools/toolchain.lock.json` 的 6 个产物（R8 jar、aapt2.exe、android.jar、nefcon.zip、parsecvdd.zip、vdd25.zip）本地不存在，xtask/rust.yml 仍无自动哈希校验步骤（rust.yml 只 `xtask hash Cargo.toml --json`）；note 与实现不符。 |
| MINOR-3 | MINOR | 开放（新） | 文档数字偏差：EN 报告两处写 IssUninstallPolicy 8 tests（实际 6，总 15）；report.md/CN/EN 写 ISS +185、rust.yml +27 与 git diff（+152/-33、+38/-2）不符。见 §3、§4。 |
| OBS-1 | OBS | 开放 | `/DELETEUSERDATA` 末尾 `{app}\*` 通配可能删除用户手工放入 `{app}` 的 `github.token` 等文件（官方两处 token 路径受保护且 LocalDir 分支保留 token）；建议白名单或显式排除。 |
| OBS-2 | OBS | 开放 | `verify-version` 不校验 versionCode 单调性来源、interop stage 字段。 |
| OBS-3 | OBS | 开放 | `build.py` 缺 keystore 检查在 javac/d8 之后而非预检。 |
| OBS-4 | OBS | 开放（更新） | rust.yml 末尾 `xtask check` 重跑全套测试（与前面 cargo test 重复耗时）；dry-run 步骤为信息性；release dry-run 证据未含完整命令行。 |
| OBS-5 | OBS | **已关闭** | 旧报告指出的行数/测试数/check 状态已更新：2,666 行、35 tests、36 suites/1193 passed、15 证据、rust.yml 87 行均核对一致。 |
| OBS-6 | OBS | 开放（新） | 新测试 `build_info_from_rust_workspace_cwd_uses_repo_root` 为进程内 `cmd_build_info` 调用 + `env::set_current_dir(workspace_root())`，不是独立二进制子进程（未覆盖参数解析入口），且进程级 cwd 变更在并行测试下有潜在竞态；建议改为 spawn 编译产物做黑盒 CLI 测试。 |
| OBS-7 | OBS | 开放（新） | 文档时效/命令记录：复验后 CN/EN/report.md 中“复验报告尚未产出/pending”“verifier-report.md 21,062 B FAIL”等将过期，需同步；`report.md:22` 的 `--out ../../docs/evidence/stage9/build-info.json`（从 rust/）与 repo_root 解析语义不符，归档 `xtask-build-info.txt` 路径带双斜杠。 |
| OBS-8 | OBS | 开放（新） | 归档 `build-info.json` 与本机 CLI 输出的 `git_commit` 均为 null（构建环境 PATH 无 git；代码支持 `GIT_EXE`），证据缺少 commit 字段；非功能缺陷，建议运行时设置 `GIT_EXE` 记录基线 commit。 |
| GAP-1 | GAP | 开放 | 6 个工具链产物不在仓库/工作树，哈希不可本地复核（同 MINOR-2）。 |
| GAP-2 | GAP | 部分关闭 | 新增 Rust cwd 测试覆盖 build-info（但有 OBS-6 局限）；Python 静态测试仍未断言“升级不清自启”的代码语义、未校 lock 哈希与 token 通配删除。 |
| UNVERIFIED-1 | UNVERIFIED | 未验证 | 真实 UAC 安装/升级（2.4.9→当前）/静默安装/卸载默认保留与 `/DELETEUSERDATA` 运行时行为（文件/注册表/计划任务快照）；`PrivilegesRequired=admin` + per-user 目录实际体验。 |
| UNVERIFIED-2 | UNVERIFIED | 未验证 | ISCC 独立重编译（本轮仅审查归档 `iscc-compile.txt`：exit=0、17.438 s、41,530,777 B、仅既有 PrivilegesRequired warning）。 |
| UNVERIFIED-3 | UNVERIFIED | 未验证 | GitHub Actions 实际运行、签名 APK 构建（无 keystore/CI secrets）、`dx-update` 端到端升级链。 |

## 7. 范围与限制

- 只读复验；仅写本报告与 `D:\probe_test\stage9-verify\**` 临时产物；未 commit/push；未修改实现、其他文档、证据文件；未运行 auto_release/release.py；未改真实设备/VDD/注册表。
- `git` 不在 PATH，通过 `D:\dsh projects\.tools\git\cmd\git.exe` 完成只读 `status/diff --numstat/rev-parse`；未做提交历史/分支合并保真审查。
- 未重跑 xtask build/release 的 dry-run（除 rust/ cwd 的 release notes 路径探针），未重跑 ISCC，未跑真实 APK/EXE 构建；未验证运行时 UAC 行为。
- 结论仅适用于当前未提交 worktree 源码（文件哈希见头部）；本地可验证范围 PASS，不代表发布级验收完成。

---

## English Summary

Independent re-verification (role `stage9-verifier-2`) of stage 9 (build and upgrade chain) in worktree `D:\probe_test\droid-extend-s9` (branch `stage9-packaging`, HEAD `d6e7d25`, uncommitted stage 9 changes; git invoked via `D:\dsh projects\.tools\git\cmd\git.exe`). Only this report and `D:\probe_test\stage9-verify\**` were written; no commits, no implementation/doc edits.

**Verdict: PASS (local verifiable scope, bounded). No open BLOCKER/MAJOR.** The only prior blocker MAJOR-1 is fixed and independently confirmed; prior MINOR-1 is closed; remaining issues are MINOR-2 (toolchain.lock hashes unverified/artifacts absent), a new MINOR-3 (documentation numbers), OBS, GAP and UNVERIFIED items.

- **MAJOR-1 fixed/closed**: `cmd_build_info` now resolves `repo_root()` (`rust/xtask/src/main.rs:1432-1444`, helper `run_build_info_args` `:1364-1430`). Run from `rust/` cwd with the real binary: `build-info` → `version 3.0.0-beta.7`, `version_code: 72`, `stage 6`, `stage_name input-touch`; with `rust/Cargo.toml` → `files[0].path = rust/Cargo.toml`, sha256 `34ae7f17…35e9`; CI-form `build-info --json rust/Cargo.toml` exit 0. New test `build_info_from_rust_workspace_cwd_uses_repo_root` passes, but is in-process (`cmd_build_info` after `set_current_dir(workspace_root)`) rather than a spawned-binary black-box test and mutates process cwd (OBS-6). Evidence `docs/evidence/stage9/build-info.json` (399 B, version_code 72) and `xtask-build-info.txt` now exist; `git_commit` is null because git is not on PATH (OBS-8).
- **MINOR-1 closed**: autostart wording is now uninstall-only (`report.md:9`, CN report `:18/:33/:81/:155`, EN report equivalents); cross-language filenames present (CN:8 / EN:6); verifier status factual (first verification FAIL, MAJOR-1 only; fix described; re-verification pending at doc-writing time). Residual doc numbers: EN report says `IssUninstallPolicy` 8 tests twice (actually 6; total 15, CN says 6); report/CN/EN cite ISS `+185` and rust.yml `+27` while `git diff --numstat` is `+152/-33` and `+38/-2` (MINOR-3). Docs still say re-verification pending and quote the old 21,062 B FAIL report; they need a refresh after this report (OBS-7).
- **Independent gates (all exit 0, offline, TEMP/TMP under `D:\probe_test\stage9-verify\tmp`, logs in `D:\probe_test\stage9-verify\logs\`)**: `cargo fmt --all -- --check`; `cargo clippy -p xtask --all-targets --offline -- -D warnings`; `cargo test -p xtask --offline` (**35 passed / 0 failed / 0 ignored**); `cargo run -q -p xtask --offline -- check` (`version check: PASS (3.0.0-beta.7, versionCode 72, 28 literals checked)`, `Result: PASS - 36 suites; 1193 passed; 0 failed; 0 ignored`); `python -m unittest tests.test_stage9_packaging -v` (**15 tests OK**).
- **Numbers checked**: main.rs 2,666 lines / 87,804 B; xtask 35 tests; 15 evidence files; rust.yml 87 lines / 2,920 B; report/CN/EN test counts 15 (but EN 8-ISS-test error); build-info.json 399 B; toolchain.lock 2,078 B sha256 `71aab33d…`; Cargo.toml sha256 `34ae7f17…`. ISCC compile (17.438 s → 41,530,777 B) only verified from the archived log (not re-run, UNVERIFIED-2).
- **Code review**: new rust.yml steps work (`build-info --json rust/Cargo.toml` verified exit 0 from rust/; Python step uses `working-directory: .`; `release --dry-run --notes ../dist/...` from rust/ resolves against cwd to repo_root/dist because `cmd_release` uses `current_dir()` as base, no path bug); ISS uninstall policy (only `_runtime`/`tmp`/`tools\tmp` in `[UninstallDelete]`, uninstall-only autostart cleanup, `/DELETEUSERDATA` parsing, LocalDir `github.token` preservation, never touches `.config\droidextend`/`DROIDEXTEND_HOME`) and build.py keystore guard (keygen removed, `DX_KEYSTORE`/`DX_KS_PASS`/`DX_KS_ALIAS` overrides, late sign-stage error, `--debug` bypass) show no new regression; existing OBS remain (wildcard deletion could remove a user-placed github.token under `{app}`, late keystore check, rust.yml duplicate full test run, no lock-artifact hash gate).
- **Open**: MINOR-2 toolchain.lock artifact hashes unverified/no automated gate; MINOR-3 doc numbers; OBS-1..4, OBS-6..8; GAP-1/2; UNVERIFIED-1 real UAC install/upgrade/uninstall runtime behavior, UNVERIFIED-2 independent ISCC recompile, UNVERIFIED-3 GitHub Actions real run / signed APK / dx-update end-to-end.

Raw logs: `D:\probe_test\stage9-verify\logs\`; JSON outputs: `D:\probe_test\stage9-verify\build-info-rust-cwd.json`, `build-info-rust-cwd2.json`.
