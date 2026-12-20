# DroidExtend 阶段 15（v3.2.1）独立验证报告

> **状态：定稿 v1.0（2026-12-20 23:03，verifier）** —— 代码审查、独立复跑、证据核对、最终 Setup 冻结确认与最终 Setup 真机升级复测（17/17）均已完成。结论：**带条件 PASS**（BLOCKER 0、开放 MAJOR 0、MINOR 2、OBS 12、NIT 0）；剩余条件仅限发布后回填事项（GitHub release 事实、证据归档 ZIP/报告/notes 哈希、CI 结果、回填提交），由 lead 在发布后写入 `docs/evidence/stage15/release/release-record.md` 与 docs 阶段15 报告 §5.2，本报告不自引用这些值。
>
> 初稿留档：`D:\probe_test\stage15\verifier-draft.md`（v0.1，22:36）；本文件：`D:\probe_test\stage15\verifier-report.md`（定稿）；定稿副本：`docs/evidence/stage15/verifier-report.md`（由 lead 复制，两处内容一致）。

| 项 | 内容 |
| --- | --- |
| 日期 | 2026-12-20 |
| 仓库 / 分支 | `D:\dsh projects\droid-extend`，`rust-rewrite`，HEAD `3c1b6d0`（定稿时未提交改动：24 modified + 4 untracked） |
| 目标版本 | v3.2.1（versionCode 81） |
| 执行者 | stage15-verifier（独立验证子代理） |
| 权限与约束 | 只读审查 + 独立测试。不修改仓库源码与 lead 证据；不重建 exe/Setup；不跑全量 e2e 与安装器升级（由 lead 执行，避免冲突）；测试产物全部写入 `%TEMP%\dx-verifier*`；写范围仅本报告副本 |
| 用户反馈 | m74231（2026-12-20 20:39）：① 窗口和托盘图标丢失；② 安装程序安装目录疑似写死/出现不知名目录；③ 最小化到托盘后快捷方式无法再次打开 |
| 最终产物 | `dist/dx-app-3.2.1.exe` 5,522,944 B `8789a59d…`；`dist/DroidExtend-Setup-3.2.1.exe` 28,328,685 B `f89a373d…`（22:34 冻结，内嵌定稿 README）；`dist/DroidExtend.apk` 157,987 B `cc575668…`；`DroidExtend.ico` 27,428 B `1a257bec…` |
| 证据目录 | `docs/evidence/stage15/`：`build/`、`gates/`、`probe/`（含 act、tray、tray2）、`uac-activate/`、`upgrade/`、`e2e/`、`stability/`、`scripts/`、`release/`、`verifier-report.md`、`EVIDENCE-INDEX.md`、`SUMMARY.md`、`INVENTORY.txt`、`MANIFEST.sha256`；ZIP `dist/Stage15-Evidence-and-Release.zip` 于本报告定稿后生成 |
| 格式参照 | `docs/evidence/stage14/verifier-report.md` |

## 1. 范围与执行者声明

### 1.1 审阅对象

| 文件 | 规模 | 审查重点 |
| --- | --- | --- |
| `rust/dx-shell/src/icon.rs`（新增） | 303 行 | ICO 解析/尺寸选择、`CreateIconFromResourceEx`、`AppIcons::load/apply/Drop`、`TrayIcon::load/Drop`、回退路径、单测 |
| `rust/dx-app/build.rs`（新增） | 165 行 | 纯 Rust 生成 `.res`（7×RT_ICON + 1×RT_GROUP_ICON）、`cargo:rustc-link-arg-bin=dx-app` 作用域、缺失 ico 处理、非 Windows 处理 |
| `rust/dx-shell/src/gui.rs` | 改动 | `ShellUserEvent::Activate`、`show_window`（IsIconic→SW_RESTORE / 否则 SW_SHOW + SetForegroundWindow）、`run()` 单实例与事件监听线程、`AppIcons::apply(hwnd)`、事件循环处理 |
| `rust/dx-shell/src/single.rs` | 367 行 | 命名事件 `ActivateSignal`、`signal_existing*`、`activate_existing`（先事件后 FindWindow 回退）、`DX_INSTANCE_SUFFIX`、Drop/生命周期、单测 |
| `rust/dx-shell/src/tray.rs` | 改动 | 去掉 `LoadIconW(IDI_APPLICATION)`，改用 `TrayIcon::load()`；图标句柄生命周期（覆盖消息循环，WM_DESTROY 先 NIM_DELETE） |
| `rust/dx-shell/src/lib.rs` | 改动 | 导出 `icon` 模块 |
| `rust/dx-app/src/cli/gui.rs` | 改动 | `gui_launch_gate` 改用 `instance_name()`/`activate_existing`；`DX_TEST_AUTO_QUIT_MS` 钩子与默认行为 |
| `tools/installer/DroidExtend.iss` | 544 行，+30/−7 | `UsePreviousAppDir=yes`、`UsePreviousTasks=no`、`DisableDirPage=no`、`SelectDirReuse` 消息、`InitializeWizard`、`desktopicon` 去 `checkedonce`、`/DIR=` 兼容 |
| `rust/Cargo.toml`、`rust/Cargo.lock`、`rust/dx-core/src/version.rs`、`android/AndroidManifest.xml`、契约测试、`rust/dx-app/assets/changelog_*.txt` | 版本 bump | 3.2.1 / versionCode 81；`xtask verify-version` |
| `docs/阶段15-图标托盘激活与安装目录修复.md`、`docs/STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md` | 39,471 B / 42,638 B | 中英成对、结论与边界、发布回填状态 |

### 1.2 方法

1. 以 `git diff` 审查全部未提交改动（HEAD `3c1b6d0`），逐行阅读新增/修改函数并记录行号（见 §4 引用）。
2. `grep` 全仓确认 `DX_INSTANCE_SUFFIX` / `DX_TEST_AUTO_QUIT_MS` / `instance_name()` / `activate_event_name()` 的引用范围，核对默认行为。
3. 独立门禁：使用独立 `CARGO_TARGET_DIR=%TEMP%\dx-verifier-target`，复跑 fmt、clippy（dx-shell + dx-app 全部 target）、dx-shell 单测、dx-app 库单测、`xtask verify-version`；日志 `%TEMP%\dx-verifier\results.log`（见 §5）。
4. 独立安装器实验：在本机 Inno Setup 6.7.3 下构造同结构 `probe.iss`（`UsePreviousAppDir=yes` + `DisableDirPage=no` + `InitializeWizard` 设置 `SelectDirLabel.Caption` + 中英 `CustomMessages`），静默安装到临时目录后启动 GUI 向导，读取 `wizard.log` 与 UIA 树验证文案（见 §6.8）。
5. 证据交叉核对：`docs/evidence/stage15/` 与 `D:\probe_test\stage15\` 下 `act_elev\`/`uac-activate\`、`act\`/`probe\`、`tray2\`、`gates\`、`e2e-final.log`、`upgrade-pass1\`、`upgrade-pass2-provisional\`、`upgrade-final\`、`exe-icon-check.log` 等，逐项与冻结哈希、源码、文档对照；对探针目录中的 exe 重新计算 SHA256。
6. 占位符扫描：对阶段15 中英文档、README、CHANGELOG、ADR、开发日志、dist notes 统计 `{{...}}` 残留（见 §6.9）。
7. 不重建产物、不修改任何仓库文件（仅写本报告及其副本）。

## 2. 结论

**总体：带条件 PASS（定稿）。**

| 项 | 结论 |
| --- | --- |
| 用户反馈 ① 窗口/托盘图标丢失 | **PASS**（窗口 WM_SETICON 小/大图标与 ICO 16/32 帧像素一致；exe 含 RT_GROUP_ICON/RT_ICON 资源；托盘图标与窗口图标同源，溢出面板首格目视为 D 图标） |
| 用户反馈 ② 安装目录疑似写死/不知名目录 | **PASS（说明 + 策略修复）**（目录策略非写死：`UsePreviousAppDir=yes` 复用卸载注册表记录的上一次目录，`DefaultDirName` 仅作全新安装默认值，`/DIR=` 仍有效；最终 Setup 升级后 `InstallLocation` 保持 `D:\DroidExtend\` 且无新目录；用户所指“不知名目录”未确认，文档如实记录） |
| 用户反馈 ③ 最小化到托盘后快捷方式无法再次打开 | **PASS**（命名自动重置事件 + 主实例监听线程 + `show_window`；提权主实例 + 非提权第二实例 17/17；最终 exe 非提权探针 ALL_OK；第二实例 0.02s 退出、无 UAC、窗口恢复且位置不变） |
| 分级 | **BLOCKER 0；开放 MAJOR 0；MINOR 2；OBS 12；NIT 0** |
| 审查期间发现并关闭 | **MAJOR-1（已修复/已复核关闭）**：升级后桌面快捷方式仍无 `gui` 参数（pass1 16/17）→ 根因 `UsePreviousTasks=yes` 继承 3.2.0 的 `Deselected Tasks=desktopicon` → 加 `UsePreviousTasks=no` → 通过并复测 |
| 最终 Setup | `dist/DroidExtend-Setup-3.2.1.exe` 28,328,685 B，SHA256 `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32`（22:34:36 构建，内嵌 22:32 定稿 README）；verifier 22:36 复算一致 |
| 最终 Setup 真机升级 3.2.0→3.2.1 | **17/17 `all_ok=true`**（`upgrade-final/result.json`）：Setup `rc=0` 2.91s；exe `d8b829f3…` icon_count 0 → `8789a59d…` icon_count 1；桌面 lnk args `''` → `gui`；注册表 DisplayVersion 3.2.1；目录仍 `D:\DroidExtend`；3.2.1 启动 9.16s 干净退出；无新目录 |
| 独立复跑 | fmt exit 0；clippy exit 0（0 warning）；dx-shell 57 passed / 0 failed；dx-app --lib 149 passed / 0 failed；verify-version PASS（3.2.1, versionCode 81, 24 literals checked） |
| lead 最终门禁 | `gates/summary.txt`（22:11–22:12）：fmt/clippy/tests/verify-version/tests-en 全 exit 0；tests 与 tests-en 均 39 suites / 1465 passed / 0 failed / 4 ignored；verify-version `PASS (3.2.1, versionCode 81, 24 literals)` |
| e2e（最终 exe） | 163/163（22:12:53–22:19:04，371.3s；`summary.json` `exe_sha256` = `8789a59d…`） |
| 条件 | **仅剩发布后回填**：GitHub release 事实（tag/commit/时间/资产）、证据归档 ZIP 与报告/notes 哈希、CI 结果、回填提交——发布后写入 `docs/evidence/stage15/release/release-record.md` 与 docs 阶段15 报告 §5.2；`CHANGELOG.en.md`、`docs/ADR.md`、`docs/ADR.en.md`、`开发日志.md` 各 8 处发布事实占位随发布回填（§9） |

**结论表述**：三项用户反馈在代码、独立测试与 lead 提供的证据链上相互印证，未发现阻塞发布的开放缺陷；存在 2 项低影响 MINOR（`UsePreviousTasks=no` 的用户取消勾选副作用；`SelectDirReuse` 文案不随“浏览”改选而更新）与若干边界/OBS（§4）。最终 Setup 已冻结并完成真机升级复测（17/17）。在 §9 发布后回填完成前，本报告结论为**带条件 PASS**。

## 3. 逐项结论

### 3.1 图标（窗口 / 托盘 / exe 资源）— PASS

- **exe 资源**：`rust/dx-app/build.rs` 在构建期读取仓库根 `DroidExtend.ico`，生成 `OUT_DIR/app_icon.res`（7 个 `RT_ICON` 条目 id 1..7 + 1 个 `RT_GROUP_ICON` id 1，语言 0x0409，资源内存标志 0x1030），通过 `cargo:rustc-link-arg-bin=dx-app=<res>` 只链接进 dx-app 二进制；非 Windows 目标直接返回；ico 缺失时 `cargo:warning` 并返回（不 panic）。实测 `ExtractIconExW` 返回 `groups 1 extracted 2`，提取的 32px/16px 像素 SHA256 与 ICO 对应帧一致（§6）。
- **窗口图标**：`rust/dx-shell/src/gui.rs` 在窗口创建后执行 `let icons = AppIcons::load(); icons.apply(hwnd);`（L617-620），`apply` 发送 `WM_SETICON`（`ICON_SMALL=0` / `ICON_BIG=1`）；`AppIcons::load` 优先读 exe 同目录 `DroidExtend.ico`，否则用 `include_bytes!(\"../../../DroidExtend.ico\")` 内嵌字节；按 `GetSystemMetrics(SM_CXSMICON/SM_CXICON)` 选择最接近尺寸的 ICO 帧（`pick_entry` 按 `(width.abs_diff(target), width)` 取最小），`CreateIconFromResourceEx` 创建；`icons` 局部变量存活至 `run()` 结束，`Drop` 时 `DestroyIcon`（`small` 与 `big` 不同句柄才各销毁一次）。
- **探针实证（最终 exe 8789a59d）**：`probe/act/result.json` 中 `WM_GETICON` 返回 small `0x199d0c9f`、big `0x1f50050f`（非 0）；抓取的像素 RGBA SHA256：wm_small `4aa6e027…` = ICO 16 帧，wm_big `8834d345…` = ICO 32 帧；`window_icon_matches_ico_rgb/rgba` 为 true，`not_default` 为 true（系统默认小图标为 `0c0963d1…`）。
- **托盘图标**：`rust/dx-shell/src/tray.rs` 去掉 `LoadIconW(IDI_APPLICATION)`，改为在 NIM_ADD 之前 `let icon = crate::icon::TrayIcon::load(); nid.h_icon = icon.handle();`（L457-461）；`TrayIcon::load` 用 `SM_CXSMICON` 尺寸由同一 ICO 字节创建，失败才回退 `LoadIconW(0, IDI_APPLICATION)`（`owned=false`，Drop 不销毁共享图标）。`icon` 位于托盘线程闭包作用域、在 `GetMessageW` 循环之前，存活到线程结束；`WM_DESTROY` 中先 `Shell_NotifyIconW(NIM_DELETE)` 再 `PostQuitMessage`；NIM_ADD 失败路径先 `DestroyWindow` 再 return，icon 正常 drop。
- **最终 exe 托盘溢出复核**：`probe/tray2/result.json`（pid 33224，hidden true，exit 0），目录内 `app/DroidExtend.exe` SHA256 复核为 `8789a59d…`；目视 `probe/tray2/02-overflow-open.png` 与 `crop-overflow.png`（640×460）：溢出面板 15 个图标，首格为 DroidExtend 的 D 图标。
- **回退**：`parse_ico` 对垃圾/截断数据返回空列表（单测覆盖）；`icon_from_entry` 失败返回 0，`apply`/`load` 在句柄为 0 时不发送或回退，不 panic；单测 `icons_load_and_drop_without_panicking` 通过。
- **说明**：标题栏/任务栏桌面截图来自 21:43 构建 `4d6279d1`（C 证据）；最终 exe `8789a59d` 以探针像素比对 + `tray2` 溢出面板目视复核；文档 §4.3 与 §6.3 已如实区分。

### 3.2 托盘激活与单实例（UIPI）— PASS

- **主实例**：`gui.rs` `run()` L548-555 以 `SingleInstance::acquire(&single::instance_name())` 判定；`None` 时 `let _ = single::activate_existing(WINDOW_TITLE); return Ok(0);`。`cli/gui.rs` `gui_launch_gate` L3856-3909 在 `instance_running(&instance_name())` 为真时调用 `activate_existing(WINDOW_TITLE)` 并返回 `CliRun{code:0}`，位于提权逻辑之前，因此第二实例不会触发 UAC/提权。
- **命名事件**：`single.rs` L215-226 `ActivateSignal::create(name)` → `CreateEventW(null, manual_reset=0（自动重置）, initial_state=0, name)`；`gui.rs` L577-596 创建 `dx-shell-activate` 线程：`while signal.wait(u32::MAX) { if activate_proxy.send_event(ShellUserEvent::Activate).is_err() { break; } }`；`ActivateSignal::drop` `CloseHandle`。`create` 失败仅 `backend.shell_log("debug", &format!("activation event unavailable: {e}"))`，不阻塞启动。
- **显示**：事件循环 L737-752 将 `Event::UserEvent(ShellUserEvent::Activate)` 映射为 `activate`，在 `!s.exit_requested` 时调用 `show_window(&mut s)`（L327-340）：`IsIconic(hwnd)` 为真用 `ShowWindow(SW_RESTORE)`，否则 `SW_SHOW`，随后 `SetForegroundWindow(hwnd)`、`state.visible = true`、`ui_event(UiEvent::Shown)`、`log("debug", "window shown from tray")`。
- **第二实例信号**：`activate_existing(title)`（L292-297）先 `signal_existing_with_retry(&activate_event_name(), 5)`（`OpenEventW(EVENT_MODIFY_STATE)` → `AllowSetForegroundWindow(ASFW_ANY)` → `SetEvent` → `CloseHandle`，每次间隔 120ms），失败才回退 `activate_existing_with_retry(title, 10)`（`FindWindowW` + `ShowWindow`，既有路径）。
- **UIPI 场景（elevated 主实例 + 同用户非提权第二实例）**：`uac-activate/act_elev/result.json` 17/17 `ok=true`：主实例提权（pid 28864、hwnd 0xf00b36）隐藏到托盘后存活；第二实例 `rc=0`、`dt=0.019s`、`no_new_uac_prompt`；窗口重新激活且 `window_foreground = 0xf00b36`、`rect_preserved` `[128,128,1142,806]` 前后一致；`no_uac_at_all []`、`consent_total []`；主实例日志含 `window hidden to tray`、`window shown from tray` 与正常退出。
- **最终 exe 非提权复核**：`probe/act/result.json` ALL_OK：first pid 35156、hwnd 0x4304f4、rect `[256,256,1270,934]`；隐藏后 1.16s 存活；第二实例 pid 38200 `rc=0` `0.02s`；恢复后可见、rect 不变、首实例存活；首实例 `rc=0`（45.22s 自动退出钩子）；日志含 start/hidden/shown/clean_exit。
- **默认命名兼容**：未设置 `DX_INSTANCE_SUFFIX` 时 `instance_name()` 返回 `Local\DroidExtend.SingleInstance`（与 3.2.0 互斥名一致），`activate_event_name()` 返回 `Local\DroidExtend.Activate`。
- **边界**：事件 DACL 依赖同用户 SID（见 OBS-3）；`Local\` 仅当前会话；跨会话/多桌面/另一管理员账户提权场景未覆盖（§7）。

### 3.3 安装目录策略 — PASS（非写死）

- `tools/installer/DroidExtend.iss`：L46 `DefaultDirName={localappdata}\Programs\{#AppName}` 仅作为**全新安装**的默认值；L57-58 `DisableDirPage=no`（保留目录页与用户选择）与 `UsePreviousAppDir=yes`（升级默认复用 Inno 卸载注册表 `Inno Setup: App Path` 记录的上一次安装目录）；L81 `PrivilegesRequired=admin`；L103 `ShowLanguageDialog=auto`。
- `InitializeWizard`（L404-423）：`RequestedDir := WizardForm.DirEdit.Text`（此时已由 `UsePreviousAppDir` 填入上次目录或命令行 `/DIR=`）；若 `IsUsableInstallDir(RequestedDir)` 为真则仅在“复用目录 == `PreviousInstallDir()`”时设置提示文案并 `Exit`（不改 `DirEdit`）；否则回退 `PreviousInstallDir()`（依次查 HKLM64/HKLM32/HKCU64/HKCU32 的 `Software\Microsoft\Windows\CurrentVersion\Uninstall\{7C4E1A62-9D3B-4F58-9E21-5B7A0C3D6E14}_is1` 值 `Inno Setup: App Path`），仍为空则 `{localappdata}\Programs\{#AppName}`，并 `Log`。
- **`/DIR=` 仍有效**：`IsUsableInstallDir` 排除 UNC、超长、盘符根、非法字符；程序内更新 `rust/dx-update/src/install.rs` L106 仍 `args.push(format!("/DIR={install_dir}"))`；既有契约测试 `rust/xtask/tests/stage9_packaging.rs` L269-294（可用 `/DIR` 被尊重、不可用回退 previous）在本次未改且通过（lead 全量门禁 1465 passed）。
- **最终 Setup 升级实证（upgrade-final）**：`installed_in_previous_dir`、`install_location_unchanged`（`D:\DroidExtend\`）、`no_new_programs_dir`（`new_dirs_under_local_programs []`）、`setup_log_destdir` 均 true；`setup_log_tail` 显示 22:38:02 写入卸载注册表 `HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\{7C4E1A62-…}_is1` 并 `Installation process succeeded`；`d_root [D:\DroidExtend]`、`local_programs []`、`local_droid [C:\Users\15530\AppData\Local\DroidExtend]`（旧 2.4.x 遗留，非本次创建）。
- **未知目录**：全盘扫描（`scan_dirs.log`）未见 3.2.0 新建的未知目录；用户所指“不知名目录”未确认，文档 §6.2 如实列为待用户确认项。

### 3.4 安装器向导与桌面快捷方式 — PASS（MINOR-1/2 见 §4）

- **SelectDirReuse 消息**：`[CustomMessages]` L181-183 提供 `cn.SelectDirReuse` 与 `en.SelectDirReuse`，语言列表（`cn` ChineseSimplified.isl / `en` compiler:Default.isl）匹配；`{cm:SelectDirReuse}` 引用语法正确。
- **InitializeWizard 安全性**：只读 `WizardForm.DirEdit.Text`，仅在等于 `PreviousInstallDir()` 时改 `SelectDirLabel.Caption`；不写注册表、不强制目录、不覆盖 `/DIR`；`IsUsableInstallDir` 防止空/非法路径；`CompareText(NormalizeInstallDir(...), PrevDir)` 对大小写/尾斜杠容错。
- **独立实验（§6.8）**：Inno Setup 6.7.3 下同结构 `probe.iss` 的 GUI 向导实证：`InitializeWizard` 时 `DirEdit` 已是旧目录，设置 `SelectDirLabel.Caption` 未被 Inno 的 `CurPageChanged(wpSelectDir)` 覆盖，UIA 树确认文案显示。
- **桌面快捷方式**：`[Icons]` L252 `Name: "{autodesktop}\{#AppName}"; Filename: "{app}\DroidExtend.exe"; Parameters: "gui"; IconFilename: "{app}\DroidExtend.ico"; Tasks: desktopicon`；开始菜单主项 L244-245 亦带 `Parameters: "gui"`；`[Tasks]` L185-190 `desktopicon` 去掉 `Flags: checkedonce`。
- **MAJOR-1 发现与修复**：pass1（`upgrade-pass1/result.json`，22:22:20）16/17，唯一失败 `desktop_lnk_args_gui`（pre/post 公共桌面 lnk args 均 `''`）；根因：3.2.0 的 `desktopicon` 带 `checkedonce`，其卸载注册表 `Deselected Tasks` 含 `desktopicon`，Inno 默认 `UsePreviousTasks=yes` 在升级时继承该未勾选状态，导致桌面项不重写、旧快捷方式（无 `gui`）保留。修复：`[Setup]` L59-66 增加 `UsePreviousTasks=no`（含注释）并重建 Setup。
- **provisional 复核（17/17）**：`upgrade-pass2-provisional/result.json`（setup `3b535b6e…`，28,323,701 B，22:24 构建）17/17：pre 公共桌面 lnk args `''` → post args `gui`、target `D:\DroidExtend\DroidExtend.exe`、icon 存在、开始菜单主项 args `gui`。
- **最终 Setup 复核（17/17）**：`upgrade-final/result.json`（setup `f89a373d…`，28,328,685 B，22:34 冻结）`all_ok=true`，17/17 全 true（`pre_320_installed` … `version_output_321`）；`setup_seconds 2.91`；pre exe `d8b829f3…` 5,450,240 B icon_count 0 → post exe `8789a59d…` 5,522,944 B icon_count 1；桌面 lnk args `''` → `gui`；注册表 DisplayVersion 3.2.1；`InstallLocation` 仍 `D:\DroidExtend`；3.2.1 启动 9.16s 干净退出，`version_output` 为 `DroidExtend 3.2.1 (stage 7: gui-app-integration)`。
- **副作用**：MINOR-1（`UsePreviousTasks=no` 使曾主动取消勾选的用户升级时被重新勾选）；提示文案静态问题 MINOR-2。
- **其它安装器逻辑**：`git diff` 显示本阶段 iss 改动集中于上述区域（+30/−7 行）；`PrepareToInstall`（taskkill / settings 备份）、`CurStepChanged ssPostInstall`（恢复 settings / 移除自启动项）、`RemoveUserDataFiles` 等既有逻辑未改。

### 3.5 测试钩子与回归 — PASS

- **`DX_INSTANCE_SUFFIX`**：仅 `rust/dx-shell/src/single.rs` L24（常量）、L86、L95 读取；`suffixed()` 过滤 ASCII 字母数字/`-`/`_`，截断 32 字符，清洗后为空则用基名，否则 `{base}.{clean}`；未设置时与旧版互斥名/事件基名一致。仅当两侧进程设置相同后缀才会配对（文档 §6.2 已列）。
- **`DX_TEST_AUTO_QUIT_MS`**：仅 `rust/dx-app/src/cli/gui.rs` L712（常量）、L720、L786、L3674-3680 使用；`parse_auto_quit_ms` 对未设置/非数字/0 返回 `None` → `test_quit_at = None` → `wants_quit()` 仅检查 `quit_for_update`，默认行为不变。设置后到点返回 true → `begin_shutdown(Quit)` 走正常收尾（日志「收尾完成，退出。」），非强杀。
- 两者均不写入设置、不出现在用户面向 UI；文档 §6.2 已标明为测试钩子。
- **回归**：lead 最终门禁（`gates/summary.txt`，22:11–22:12）：fmt/clippy/tests/verify-version/tests-en 全部 exit 0；tests 与 tests-en 均 39 suites、1465 passed、0 failed、4 ignored；e2e `163/163`（22:12:53–22:19:04，exe `8789a59d`）。
- **首轮 tests-en 失败说明**：首轮 tests-en 唯一失败为既有竞态 `new_connection_replaces_old_and_resets_client_state`（握手日志计数未等待），已改为 `wait_until` 等待；仅测试代码改动，不影响 exe 字节（最终 exe SHA256 仍为 `8789a59d…`，e2e/探针/升级均基于该 exe）。
- **体积**：exe 5,450,240 B（3.2.0）→ 5,522,944 B（3.2.1），+72,704 B（+1.33%），来自内嵌 7 帧 ICO 与资源，预期内。

### 3.6 文档 — 通过（发布后回填项单列）

- `docs/阶段15-图标托盘激活与安装目录修复.md` 与 `docs/STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md` 中英同构，§1-§8 覆盖用户反馈、根因、实现、验证、发布计划、已知限制、证据边界、复现命令、冻结哈希；定稿时（23:02 扫描）阶段15 中英文档、`README.md`/`README.en.md`、`rust/README.md`/`rust/README.en.md`、`dist/notes-3.2.1.release.md` 的 `{{...}}` 占位符已全部回填清零。
- 文档 §6.2 已如实列出已知限制：未知目录待用户确认；3.0.2/3.1.0 不能程序内更新；升级仅 `D:\DroidExtend` 验证；托盘溢出取决于 Windows 设置；`Local\` 事件仅当前会话；`DX_INSTANCE_SUFFIX` 需两侧一致；ico 成为构建输入；AppIcons 优先 exe 同目录 ico；SelectDirReuse 仅在复用目录==PreviousInstallDir 时显示；升级桌面快捷方式默认勾选；`DX_TEST_AUTO_QUIT_MS` 仅测试；exe 体积 +72,704 B；并补充 MINOR-1（曾取消勾选桌面快捷方式的用户升级时会被重新勾选）。
- **发布后回填项**：`CHANGELOG.en.md`、`docs/ADR.md`、`docs/ADR.en.md`、`开发日志.md` 各余 8 处发布事实占位（release id/tag/commit/时间/CI/回填提交），由 lead 在发布完成后回填，写入 release/release-record.md 与 docs 阶段15 报告 §5.2；本报告不包含这些模板变量。

## 4. 代码审查发现

### BLOCKER

无。

### MAJOR

开放项：无。

#### MAJOR-1（已修复，已复核关闭）：升级后桌面快捷方式未刷新，仍缺 `gui` 参数

- **发现**：lead 升级探针 pass1（`upgrade-pass1/result.json`，22:22:20）16/17，唯一失败 `desktop_lnk_args_gui`：升级前后公共桌面快捷方式参数均为空。
- **根因**：`[Tasks] desktopicon` 在 3.2.0 带 `checkedonce`，旧安装的卸载注册表 `Deselected Tasks` 含 `desktopicon`；Inno 默认 `UsePreviousTasks=yes` 在升级时继承该未勾选状态 → 任务不勾选 → `[Icons]` 桌面项不重写，旧快捷方式（无 `gui` 参数）保留。仅去掉 `checkedonce` 不足以解决。
- **修复**：`tools/installer/DroidExtend.iss` L59-66 增加 `UsePreviousTasks=no`（附注释说明原因），重建 Setup。
- **复核**：provisional Setup 通过（`upgrade-pass2-provisional`，17/17）；最终 Setup（`f89a373d…`，28,328,685 B，22:34 冻结）真机升级 `upgrade-final` 17/17 全 true：pre 公共桌面 lnk args `''` → post args `gui`、target `D:\DroidExtend\DroidExtend.exe`、icon 存在、开始菜单主项 args `gui`。
- **建议**：保留 `UsePreviousTasks=no`；MINOR-1 副作用已写入文档 §6.2 与 README。

### MINOR

#### MINOR-1：`UsePreviousTasks=no` 的副作用——曾主动取消勾选桌面快捷方式的用户升级时会被重新勾选

- **位置**：`tools/installer/DroidExtend.iss` L59-66。
- **说明**：升级不再继承旧版任务勾选状态。3.2.0 及更早版本中主动取消勾选“创建桌面快捷方式”的用户，升级到 3.2.1 后该任务恢复默认勾选并重建桌面快捷方式；手动删除快捷方式的用户也会被重建。这是修复 MAJOR-1 的必要代价（Inno 无逐任务继承控制）。
- **影响**：低；仅影响曾主动取消勾选的用户，且只发生在升级时一次。lead 已在文档 §6.2 与 README 补充说明。
- **建议（后续）**：改用新任务名/版本化任务并迁移旧状态；或在安装脚本中仅当旧 `Deselected Tasks` 含 `desktopicon` 且旧快捷方式缺 `gui` 参数时重写快捷方式并保留旧状态。

#### MINOR-2：`SelectDirReuse` 提示为一次性静态设置，用户点“浏览”改选目录后文案不更新

- **位置**：`tools/installer/DroidExtend.iss` L404-423（`InitializeWizard`）。
- **说明**：`WizardForm.SelectDirLabel.Caption` 在向导初始化时设置后不再变化；若用户随后点“浏览”改选其它目录，页面仍显示“默认沿用上一次的安装位置……”。功能无影响（`DirEdit` 的值即实际安装目录，且文案本身提示“想装到别处请点浏览”），仅文案与当前选择不一致，可能造成轻微困惑。
- **处置**：记为 3.2.2 候选，不阻塞 3.2.1。**建议（后续）**：在 `CurPageChanged(wpSelectDir)` 或 `NextButtonClick(wpSelectDir)` 比较 `WizardForm.DirEdit.Text` 与 `PrevDir`，不相等时恢复默认说明文案；或监听 `DirEdit.OnChange`。

### OBS

#### OBS-1：真实 Setup 的目录页 `SelectDirReuse` 提示未经 GUI 实证
- 升级探针以 `/SILENT` 运行，不显示向导，因此该文案在由真实 `DroidExtend.iss` 构建的 Setup 上未被 GUI 截图证实。verifier 的 `probe.iss` 实验（同版本 Inno Setup 6.7.3、同一机制）已证明机制有效（§6.8）；`/SILENT` 升级实测 17/17（`upgrade-final`）。维持此证据边界说明，不阻塞。

#### OBS-2：`SingleInstance::acquire` 的 LastError 读取（既有代码，本阶段未改）
- **位置**：`rust/dx-shell/src/single.rs` L110-126（L120 `if last_error() == ERROR_ALREADY_EXISTS`）。
- **说明**：`CreateMutexW` 前未 `SetLastError(0)`。若调用线程残留的 last error 恰为 183，理论上会误判已有实例而返回 `Ok(None)` 并退出。`git diff` 确认该函数本次未改（自早期版本沿用）；实际 `CreateMutexW` 会设置 last error（新建为 0、已存在为 183），3.0–3.2.0 未观察到问题。
- **建议**：后续在调用前 `SetLastError(0)` 加固；非本阶段必须。

#### OBS-3：事件 DACL 与提权场景边界（UIPI）
- 提权主实例创建的 `Local\DroidExtend.Activate` 事件使用默认 DACL，允许同用户 SID 打开（`uac-activate/act_elev/result.json` 17/17 证实非提权第二实例 `OpenEventW(EVENT_MODIFY_STATE)` 成功、0.019s 退出、无 UAC、窗口恢复前景）。
- 若主实例以**另一个管理员账户**提权运行（over-the-shoulder UAC），事件 DACL 属该管理员账户，普通用户第二实例 `OpenEventW` 失败 → 回退 `FindWindowW`/`ShowWindow`，仍被 UIPI 拦截；该场景未修复也未测试。`Local\` 命名空间仅当前会话（文档 §6.2 已列会话边界）。
- **建议**：文档 §6.2 补充 over-the-shoulder 场景。

#### OBS-4：`AllowSetForegroundWindow(ASFW_ANY)` 的授权范围
- **位置**：`rust/dx-shell/src/single.rs` L253-270（`signal_existing`）。
- **说明**：第二实例在 `SetEvent` 前授予所有进程设置前台窗口的权限，随 `CloseHandle` 与第二实例退出（毫秒级）结束。更窄的做法是传主实例 PID，但第二实例无法可靠获得主实例 PID（需命名共享内存等额外机制）。探针显示 `window_foreground` 成功。风险低，记录。

#### OBS-5：窗口已可见时收到 Activate 仍走 `show_window`
- **位置**：`rust/dx-shell/src/gui.rs` L327-340、L737-752。
- **说明**：`show_window` 不检查当前可见性，窗口已可见时仍会 `ShowWindow(SW_SHOW)` + `SetForegroundWindow` + `ui_event(UiEvent::Shown)` + 日志 `window shown from tray`。行为无害（再次点击快捷方式将已有窗口提到前台符合预期），仅事件/日志语义略宽；`exit_requested` 时已跳过。

#### OBS-6：监听线程与句柄生命周期
- **位置**：`rust/dx-shell/src/gui.rs` L577-596；`rust/dx-shell/src/single.rs` L215-245。
- **说明**：`dx-shell-activate` 线程阻塞于 `WaitForSingleObject(u32::MAX)`；`send_event` 失败（事件循环结束）时 break 并 drop `ActivateSignal`（`CloseHandle`）；正常退出时进程结束由 OS 回收，线程未 join（daemon 语义）。每进程 1 个事件句柄 + 1 个互斥句柄，无泄漏。`ActivateSignal::create` 失败仅记 debug 日志并继续启动，第二实例回退 FindWindow 路径。`SingleInstance` 的 `Drop` 在 `run()` 返回时释放互斥句柄。

#### OBS-7：命名对象可被同用户进程预占
- `Local\DroidExtend.SingleInstance` 若被同用户低权限进程预先创建，主实例 `acquire` 返回 `None` 并退出（拒绝服务）；`Local\DroidExtend.Activate` 可被伪造以触发窗口显示。与既有互斥名同一信任模型（本机单用户桌面应用），不构成本阶段新风险。记录。

#### OBS-8：`icon.rs` 细节
- `parse_ico` 不校验图像负载合法性（由 `CreateIconFromResourceEx` 返回 0 兜底，不 panic）；`AppIcons::load` 若 small 成功而 big 失败，则只设置小图标（`apply` 仅在 `Some` 时发送 `WM_SETICON`）；`TrayIcon::load` 回退 `LoadIconW(0, IDI_APPLICATION)` 且 `owned=false`，Drop 不会销毁系统共享图标（正确）。
- `DroidExtend.ico` 现为硬构建输入：`include_bytes!("../../../DroidExtend.ico")` 在编译期读取（缺失则 dx-shell 编译失败）；`dx-app/build.rs` 缺失时仅 `cargo:warning` 返回。文档 §6.2 已列“ico 成为构建输入”。

#### OBS-9：安装器新行为缺少自动化断言
- **位置**：`rust/xtask/tests/stage9_packaging.rs` L269-294（仅覆盖 `InitializeWizard` 对可用/不可用 `/DIR` 的处理）。
- **说明**：`UsePreviousTasks=no`、`desktopicon` 去 `checkedonce`、`SelectDirReuse` 消息、`UsePreviousAppDir=yes` 均无单元/契约断言，仅由真实升级探针（provisional 与最终 Setup 的 17/17）验证。建议后续补 xtask 断言防回归（非阻塞）。

#### OBS-10：exe 体积增长
- 5,450,240 B（3.2.0）→ 5,522,944 B（3.2.1），+72,704 B（+1.33%），来自内嵌 7 帧 ICO 与资源；可接受。

#### OBS-11：文档占位符与证据目录状态（历史记录）
- 初稿时（22:31 扫描）：阶段15 zh/en 文档各 54 处、`dist/notes-3.2.1.release.md` 24 处、`README.md`/`README.en.md` 各 15 处、`rust/README.md`/`rust/README.en.md` 各 16 处、`CHANGELOG.en.md`/`docs/ADR.md`/`docs/ADR.en.md`/`开发日志.md` 各 12 处 `{{...}}` 未回填；`docs/evidence/stage15` 为空目录。定稿时（23:02 扫描）：阶段15 zh/en 文档、README（含 rust/）、dist notes 均已回填清零；`CHANGELOG.en.md`、`docs/ADR.md`、`docs/ADR.en.md`、`开发日志.md` 各余 8 处发布事实占位（release 事实/CI/回填提交），由 lead 发布后回填（§6.9、§9）；`docs/evidence/stage15` 已由 lead 组卷。

#### OBS-12：旧版 3.2.0 进程并存时的事件回退
- 若 3.2.0 旧进程仍持有互斥（正常升级流程 `PrepareToInstall` 会 `taskkill /F /IM DroidExtend.exe /T`，不会出现），3.2.1 第二实例 `OpenEventW` 失败（旧版无事件）→ 回退 `FindWindowW` 路径；若旧实例是提权实例则仍被 UIPI 拦截。仅在混合版本手动运行时出现。记录。

### NIT

无。

## 5. 独立复跑结果

执行时间 22:16:17–22:18:43；独立 `CARGO_TARGET_DIR=%TEMP%\dx-verifier-target`；脚本 `%TEMP%\dx-verifier\run-cargo.ps1`；日志 `%TEMP%\dx-verifier\results.log`。

| # | 命令 | 退出码 | 结果 | 备注 |
| --- | --- | --- | --- | --- |
| 1 | `cargo fmt --all -- --check` | 0 | 无格式差异 | |
| 2 | `cargo clippy --offline -p dx-shell -p dx-app --all-targets` | 0 | 0 warning | `Finished dev profile ... in 43.91s` |
| 3 | `cargo test --offline -p dx-shell` | 0 | 57 passed, 0 failed, 0 ignored | 0.10s；含 `icon::tests::*` 4 个、`single::tests::*` 6 个；doc-tests 0 |
| 4 | `cargo test --offline -p dx-app --lib` | 0 | 149 passed, 0 failed, 0 ignored | 7.03s |
| 5 | `cargo run --offline -q --manifest-path rust\Cargo.toml -p xtask -- verify-version` | 0 | `version check: PASS (3.2.1, versionCode 81, 24 literals checked)` | |

**时点核对**：本次复跑晚于除 `tools/installer/DroidExtend.iss` 外全部相关源文件的 mtime（`single.rs` 21:43:35、`gui.rs` 21:16:12、`tray.rs` 21:01:00、`icon.rs` 21:01:22、`lib.rs` 21:01:00、`dx-app/build.rs` 21:43:36、`cli/gui.rs` 21:17:59、`Cargo.toml`/`Cargo.lock`/`version.rs` 21:13:31、`changelog_*.txt` 21:50:09）；`DroidExtend.iss` 于 22:23:45 修改（新增 `UsePreviousTasks=no`），不属于 cargo 门禁范围，由 lead 在 22:24 重建 provisional Setup 并以 upgrade-pass2-provisional 17/17 验证，最终 Setup（22:34 冻结，`f89a373d…`）以 upgrade-final 17/17 验证。

**与 lead 最终门禁对照**：`gates/summary.txt`（22:11–22:12）：fmt exit 0；clippy exit 0；tests exit 0（suites=39 passed=1465 failed=0 ignored=4）；verify-version exit 0（`PASS (3.2.1, versionCode 81, 24 literals)`）；tests-en exit 0（suites=39 passed=1465 failed=0 ignored=4）。verifier 子集（dx-shell 57 + dx-app 149）包含于其中。首轮 tests-en 唯一失败为既有竞态 `new_connection_replaces_old_and_resets_client_state`（握手日志计数未等待），改为 `wait_until` 后通过；仅测试代码改动，exe 字节未变。

## 6. 对 lead 提供证据的核对

| 证据 | 核对结果 |
| --- | --- |
| `probe/exe-icon-check.log`（原始 `D:\probe_test\stage15\exe-icon-check.log`） | `groups 1 extracted 2`；`big_sha 8834d345c56c8371` = ICO 32 帧；`small_sha 4aa6e0272267f53b` = ICO 16 帧；`match True` |
| `uac-activate/act_elev/result.json`（22:00:41） | 17/17 `ok=true`：elevated 启动 pid 28864、窗口 hwnd `0xf00b36` 初始可见、`primary_is_elevated` true、隐藏后存活、第二实例 `rc=0` `dt=0.019s`、无新 UAC、窗口重新激活且 rect `[128,128,1142,806]` 不变、`window_foreground 0xf00b36`、`no_uac_at_all []`、`consent_total []`、日志含 hidden/shown/clean shutdown；日志尾部 21:59:20 v3.2.1 启动 → 22:00:40 退出 |
| `probe/act/result.json`（22:02:21，最终 exe） | 目录内 `app\DroidExtend.exe` 复核 SHA256 = `8789a59d…`（与 dist 一致）；ALL_OK：first pid 35156、hwnd `0x4304f4`、rect `[256,256,1270,934]`；`WM_GETICON` small `0x199d0c9f` / big `0x1f50050f`；wm_small RGBA `4aa6e027…` = ICO 16 帧、wm_big `8834d345…` = ICO 32 帧；`window_icon_matches_ico_rgb/rgba` true、`not_default` true（默认 `0c0963d1…`）；隐藏 1.16s 存活；第二实例 pid 38200 `rc=0` 0.02s；恢复后 rect 不变；首实例 `rc=0` 45.22s；日志含 start/hidden/shown/clean_exit |
| `probe/tray2/result.json`、`02-overflow-open.png`、`crop-overflow.png`、`app\DroidExtend.exe` | exe SHA256 = `8789a59d…`；pid 33224 hidden true exit 0；目视 `crop-overflow.png`（640×460）：托盘溢出面板 15 个图标，首格为 DroidExtend 的 D 图标（`tray\result.json` 旧构建 pid 37012 作对照） |
| `gates/summary.txt`（22:11–22:12） | fmt 0；clippy 0；tests exit 0 suites=39 passed=1465 failed=0 ignored=4；verify-version 0（`PASS (3.2.1, versionCode 81, 24 literals)`）；tests-en exit 0 suites=39 passed=1465 failed=0 ignored=4 |
| `e2e-final.log` / `e2e-run.log` / `docs/evidence/stage15/e2e/` | `e2e exit=0 elapsed=371.3s`（22:12:53–22:19:04）；解析：mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22，TOTAL 163/163，error=None，无 false check；`summary.json` `exe_sha256` = `8789a59d3da8eb8241907a6133ac83aa51660f146a91d310ee5b556520a3c407`；证据 `D:\probe_test\stage11-e2e\evidence\real-full` |
| `upgrade-pass1/result.json`（22:22:20） | 16/17，唯一失败 `desktop_lnk_args_gui`；setup_sha256 `426b1007…`（28,323,696 B）；pre/post 公共桌面 lnk args 均 `''`（→ MAJOR-1 发现证据） |
| `upgrade-pass2-provisional/result.json`（22:24:42–22:25:00） | 17/17 全 true；setup_sha256 `3b535b6e…`（28,323,701 B，22:24:18 构建）；pre exe `d8b829f3…` 5,450,240 B icon_count 0 → post exe `8789a59d…` 5,522,944 B icon_count 1；public lnk args `''` → `gui`；`InstallLocation` 仍 `D:\DroidExtend\`；无新目录 |
| `upgrade-final/result.json`（最终 Setup，22:37–22:38） | **17/17 `all_ok=true`**：`setup_size 28328685`、`setup_sha256 f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32`（原文同 frozen 哈希）、`setup_seconds 2.91`；17 项检查全 true（`pre_320_installed`、`pre_desktop_lnk_args_empty`、`setup_exit_zero`、`installed_exe_is_321`、`installed_in_previous_dir`、`registry_321`、`install_location_unchanged`、`desktop_lnk_args_gui`、`desktop_lnk_target`、`desktop_lnk_icon`、`installed_exe_has_icon`、`no_new_programs_dir`、`startmenu_main_gui`、`setup_log_destdir`、`launched_exe_reports_321`、`launched_exe_clean_exit`、`version_output_321`）；`new_dirs_under_local_programs` 为空；`setup_log_tail`：22:38:02 创建开始菜单 3 项与 `C:\Users\Public\Desktop\DroidExtend.lnk`、写 HKLM uninstall key、`Installation process succeeded`；`version_output` = `DroidExtend 3.2.1 (stage 7: gui-app-integration)`；3.2.1 启动 9.16s 干净退出 |
| Inno 独立实验 `%TEMP%\dx-verifier\innolabel` | 见 §6.8：`probe.iss` 编译成功；静默安装写 HKCU uninstall `Inno Setup: App Path`；GUI 向导 `wizard.log`：`InitializeWizard: RequestedDir="…\oldapp" PrevDir="…\oldapp"`、`CurPageChanged wpSelectDir: SelectDirLabel="ZH-REUSE-MARKER …"`；UIA 树确认文案显示、`DirEdit=oldapp`；卸载干净（HKCU key/目录/桌面快捷方式移除） |
| 阶段15 文档（zh/en）与 README/CHANGELOG/ADR/开发日志/notes | 中英同构、结构完整；定稿时阶段15 文档/README（含 rust/）/notes 占位符已清零；CHANGELOG.en.md、ADR（zh/en）、开发日志各余 8 处发布事实占位待发布后回填（§6.9） |

### 6.1 冻结哈希复核（verifier 实测）

| 产物 | 大小 | SHA256 | 核对 |
| --- | --- | --- | --- |
| `dist/dx-app-3.2.1.exe` | 5,522,944 B | `8789a59d3da8eb8241907a6133ac83aa51660f146a91d310ee5b556520a3c407` | 与 STAGE15_FACTS、`act`/`tray2`/`upgrade-final` 探针副本一致 |
| `dist/DroidExtend.apk` | 157,987 B | `cc5756684c433009cc57429a97f1c9072e6d594ce3646cefc7733d6b52ccc45d` | 与 STAGE15_FACTS 一致（versionCode 81） |
| `DroidExtend.ico` | 27,428 B | `1A257BEC557661FA70CE96C0D039767A032F9F1B11BC00A3690871A2E3891D8F` | 与 STAGE15_FACTS 一致（7 帧 16/24/32/48/64/128/256） |
| `dist/DroidExtend-Setup-3.2.1.exe`（最终，冻结） | 28,328,685 B | `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32` | 22:34:36 构建（内嵌 22:32 定稿 README）；verifier 22:36 复算一致；`upgrade-final` 17/17 使用该文件 |
| `dist/DroidExtend-Setup-3.2.1.exe`（provisional，已被替代） | 28,323,701 B | `3b535b6e3a3ca148d88980504c6c21ddac12ca5a31821bcae2d12fcd0a6ce9a1` | 22:24:18，`upgrade-pass2-provisional` 使用；仅作历史记录 |

说明：证据归档 ZIP `dist/Stage15-Evidence-and-Release.zip` 在本报告定稿后生成；其哈希、本报告与 notes 哈希、GitHub release 事实、CI 结果与回填提交由 lead 在发布后写入 `docs/evidence/stage15/release/release-record.md` 与 docs 阶段15 报告 §5.2，本报告不自引用。

### 6.8 独立 Inno 实验（SelectDirReuse 文案有效性）

- 环境：本机 Inno Setup 6.7.3（ISCC）；目录 `%TEMP%\dx-verifier\innolabel`；`probe.iss` 结构与 `DroidExtend.iss` 同构：`UsePreviousAppDir=yes`、`DisableDirPage=no`、`PrivilegesRequired=lowest`、`ShowLanguageDialog=no`、cn/en 语言、`cn/en.SelectDirReuse` 文案、`InitializeWizard` 比较 `WizardForm.DirEdit.Text` 与卸载注册表 `Inno Setup: App Path`，相等时设置 `WizardForm.SelectDirLabel.Caption`。
- 步骤：静默安装到 `…\oldapp`（exit 0，写 HKCU uninstall key、创建桌面快捷方式）→ 启动 GUI 向导 → 读取 `wizard.log` 与 UIA 树 → 关闭向导 → 卸载（exit 0，注册表/目录/快捷方式清理干净）。
- 结果：`wizard.log` 记录 `InitializeWizard: RequestedDir="…\oldapp" PrevDir="…\oldapp"` 与 `CurPageChanged wpSelectDir: SelectDirLabel="ZH-REUSE-MARKER 检测到已安装的旧版本，默认沿用上一次的安装位置（记录在 Windows 的应用和功能里，不是写死的路径）。想装到别处请点浏览。"`；UIA 树确认 SelectDir 页 `TNewStaticText` 显示该文案、`TNewPathEdit` 值为 `oldapp`。
- 结论：`InitializeWizard` 执行时 `DirEdit` 已含 previous dir（`UsePreviousAppDir` 生效），设置 `SelectDirLabel.Caption` 不会被 Inno 进入 `wpSelectDir` 页时覆盖，`{cm:SelectDirReuse}` 消息有效。

### 6.9 占位符扫描

| 文件 | 初稿时（22:31） | 定稿时（23:02） | 备注 |
| --- | --- | --- | --- |
| `docs/阶段15-图标托盘激活与安装目录修复.md` | 54 | 0 | 已回填 |
| `docs/STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md` | 54 | 0 | 已回填 |
| `dist/notes-3.2.1.release.md` | 24 | 0 | 已回填 |
| `README.md` / `README.en.md` | 15 / 15 | 0 / 0 | 已回填 |
| `rust/README.md` / `rust/README.en.md` | 16 / 16 | 0 / 0 | 已回填 |
| `CHANGELOG.en.md`、`docs/ADR.md`、`docs/ADR.en.md`、`开发日志.md` | 各 12 | 各 8 | 余 release id/tag/commit/时间/CI/回填提交等发布事实占位，发布后回填到 release/release-record.md 与 docs 阶段15 报告 §5.2（仓库无 `CHANGELOG.md`，仅 `CHANGELOG.en.md`） |

## 7. 证据边界与未覆盖项

1. **发布后回填事项**：3.2.1 于本报告定稿时尚未发布；证据归档 ZIP（`dist/Stage15-Evidence-and-Release.zip`）、报告/notes/ZIP 哈希、GitHub release 事实（tag/commit/时间/资产）、CI 结果、回填提交将由 lead 在发布后写入 `docs/evidence/stage15/release/release-record.md` 与 docs 阶段15 报告 §5.2；本报告不包含这些值。最终 Setup 已冻结（28,328,685 B，`f89a373d…`）并以 `upgrade-final` 17/17 验证。
2. **真实 Setup 的 GUI 向导未实证**：升级探针 `/SILENT` 不显示向导，`SelectDirReuse` 提示仅在 `probe.iss` 实验（§6.8）与代码审查层面验证；真实 `DroidExtend.iss` 构建的向导未截图（OBS-1，维持证据边界）。
3. **升级范围**：仅验证 `D:\DroidExtend` 上 3.2.0 → 3.2.1 的静默升级（经 admin_service 提权）；未覆盖全新安装、其它盘符/目录、卸载、回滚、非管理员用户、程序内更新路径（仅静态确认 `dx-update` 仍传 `/DIR=` 且 `InitializeWizard` 尊重可用 `/DIR`）。
4. **UIPI/会话范围**：覆盖 elevated 主实例 + 同用户非提权第二实例（`uac-activate/act_elev` 17/17）；未覆盖跨会话（`Local\` 命名空间）、多桌面、远程会话、另一管理员账户 over-the-shoulder 提权（OBS-3）。
5. **图标截图范围**：标题栏/任务栏桌面截图来自 21:43 构建 `4d6279d1`；最终 exe `8789a59d` 以探针像素比对（`WM_GETICON` RGBA 与 ICO 帧一致）与 `tray2` 溢出面板目视复核，未重拍最终 exe 的桌面截图。
6. **稳定性**：未重跑（用户 m73376 要求缩短测试时间；阶段13 为 1260s/2400s 提前结束）；文档 §4.7 如实记「未重跑」，不声明 PASS。证据目录 `stability/` 收录阶段13 既有证据作参考。
7. **平台矩阵**：仅当前 Windows 11 机器（含当前 DPI/主题）；未覆盖其它 Windows 版本、高对比度/多显示器组合下的图标表现。
8. **安装器新行为回归保护**：`UsePreviousTasks=no`、去 `checkedonce`、`SelectDirReuse` 无自动化断言（OBS-9）。
9. **文档与证据组卷**：定稿时阶段15 文档/README（含 rust/）/notes 占位符已清零；`CHANGELOG.en.md`、`docs/ADR.md`、`docs/ADR.en.md`、`开发日志.md` 各余 8 处发布事实占位待发布后回填（§6.9）。`docs/evidence/stage15/` 已由 lead 组卷（`build/`、`gates/`、`probe/`、`uac-activate/`、`upgrade/`、`e2e/`、`stability/`、`scripts/`、`release/`、索引文件与 MANIFEST）；ZIP 于本报告定稿后生成。
10. **发布事实**：release id/tag/commit/时间/资产清单与 CI 结果尚未产生，发布后回填，见 `docs/evidence/stage15/release/release-record.md` 与 docs 阶段15 报告 §5.2。

## 8. 建议

1. **发布后必做**：生成证据归档 ZIP（`dist/Stage15-Evidence-and-Release.zip`）并写入哈希；回填 GitHub release 事实（tag/commit/时间/资产）、CI 结果与回填提交到 `docs/evidence/stage15/release/release-record.md` 与 docs 阶段15 报告 §5.2；回填 `CHANGELOG.en.md`、`docs/ADR.md`、`docs/ADR.en.md`、`开发日志.md` 的 8 处发布事实占位；把本报告复制到 `docs/evidence/stage15/verifier-report.md`（保留 `verifier-draft.md`）。
2. **文档补充（建议，后续）**：在阶段15 文档 §6.2 补充 OBS-3（over-the-shoulder 提权边界）；§4.5 明确说明目录页提示未经真实向导实证（或补做一次带向导升级并截图）。
3. **后续（非阻塞）**：`SelectDirReuse` 文案随 `DirEdit` 变化恢复（MINOR-2，3.2.2 候选）；xtask 增加安装器配置断言（OBS-9）；`SingleInstance::acquire` 前 `SetLastError(0)`（OBS-2）。
4. **保留**：`UsePreviousTasks=no` 配置与注释；`Local\` 事件 + 回退 `FindWindowW` 的双路径设计（在 DACL 不可用时仍有机会，虽受 UIPI 限制）。

## 9. 定稿检查清单

- [x] 最终 `dist\DroidExtend-Setup-3.2.1.exe` 大小 / SHA256 已由 verifier 22:36 复算：28,328,685 B / `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32`（22:34:36，内嵌 22:32 定稿 README）
- [x] 最终 Setup 真机升级 3.2.0→3.2.1：`upgrade-final/result.json` 17/17 `all_ok=true`（Setup rc=0 2.91s；exe `d8b829f3` icon_count 0 → `8789a59d` icon_count 1；桌面 lnk args `''` → `gui`；注册表 3.2.1；目录仍 `D:\DroidExtend`；3.2.1 启动 9.16s 干净退出）
- [x] 历史证据归档：`upgrade-pass1`（16/17，MAJOR-1 发现）、`upgrade-pass2-provisional`（17/17，provisional Setup）已保留
- [x] `dist\dx-app-3.2.1.exe`（`8789a59d…`）、`dist/DroidExtend.apk`（`cc575668…`）、`DroidExtend.ico`（`1a257bec…`）未变化
- [x] 阶段15 zh/en 文档、README（含 `rust/README*.md`）、`dist/notes-3.2.1.release.md` 占位符清零（23:02 扫描 0 处）
- [x] 最终门禁与 e2e：gates 全 exit 0（39 suites / 1465 passed / 0 failed / 4 ignored；verify-version `PASS (3.2.1, versionCode 81, 24 literals)`）；e2e 163/163（exe `8789a59d…`）
- [x] verifier 独立复跑：fmt 0、clippy 0、dx-shell 57/0、dx-app 149/0、verify-version PASS
- [x] 报告定稿：无 `{{...}}` 模板占位符；结论带条件 PASS（BLOCKER 0、开放 MAJOR 0、MINOR 2、OBS 12、NIT 0）；不含报告自身/ZIP/notes 哈希
- [ ] **发布后**：生成 `dist/Stage15-Evidence-and-Release.zip` 并记录哈希；将报告/ZIP/notes 哈希、GitHub release 事实、CI 结果、回填提交写入 `docs/evidence/stage15/release/release-record.md` 与 docs 阶段15 报告 §5.2
- [ ] **发布后**：回填 `CHANGELOG.en.md`、`docs/ADR.md`、`docs/ADR.en.md`、`开发日志.md` 各 8 处发布事实占位
- [ ] **发布后**：将本报告复制到 `docs/evidence/stage15/verifier-report.md`（保留 `D:\probe_test\stage15\verifier-draft.md` 初稿），并更新 `EVIDENCE-INDEX.md`/`SUMMARY.md`/`INVENTORY.txt`/`MANIFEST.sha256` 纳入报告

## 10. English Summary

**DroidExtend Stage 15 (v3.2.1) Independent Verification Report — Final v1.0 (2026-12-20 23:03)**

**Verdict: conditional PASS.** BLOCKER 0; open MAJOR 0; MINOR 2; OBS 12; NIT 0. All user-facing checks, independent re-runs and evidence cross-checks are complete. The final Setup is frozen (`dist/DroidExtend-Setup-3.2.1.exe`, 28,328,685 B, SHA256 `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32`, built 22:34:36 with the finalized README embedded; verifier recomputed 22:36) and passed a real-machine upgrade 3.2.0 → 3.2.1 on the final Setup: 17/17 `all_ok=true` (`upgrade-final/result.json`; Setup rc=0 in 2.91 s; exe `d8b829f3…` icon_count 0 → `8789a59d…` icon_count 1; desktop shortcut args `''` → `gui`; registry DisplayVersion 3.2.1; install dir remains `D:\DroidExtend`; 3.2.1 launches and exits cleanly in 9.16 s; no new directories). The remaining conditions are post-release backfill only: GitHub release facts, evidence ZIP/report/notes hashes, CI result and the backfill commit, to be written after release into `docs/evidence/stage15/release/release-record.md` and §5.2 of the docs Stage 15 report; this report does not self-reference those values.

**MAJOR-1 (found during verification, fixed and closed).** The first upgrade probe (`upgrade-pass1`) scored 16/17 with `desktop_lnk_args_gui` false: the public desktop shortcut kept empty arguments. Root cause: Inno's default `UsePreviousTasks=yes` inherited the 3.2.0 `Deselected Tasks=desktopicon` recorded because 3.2.0's task used `checkedonce`; removing `checkedonce` alone was not enough. Fix: `UsePreviousTasks=no` in `tools/installer/DroidExtend.iss` (L59-66) plus a rebuilt Setup; pass2 on the provisional Setup recycled as `upgrade-pass2-provisional` scored 17/17, and the final frozen Setup scored 17/17 in `upgrade-final`.

**User feedback ① (missing window and tray icons) — PASS.** `rust/dx-app/build.rs` generates a pure-Rust `.res` with 7 RT_ICON entries + 1 RT_GROUP_ICON and links it only into the dx-app binary (`cargo:rustc-link-arg-bin=dx-app`); `ExtractIconExW` returns `groups 1 extracted 2` and the extracted 32/16 px pixels match the ICO frames. `rust/dx-shell/src/icon.rs` parses the ICO (ICO next to the exe preferred, else embedded `DroidExtend.ico` via `include_bytes!`), picks the closest frame, creates icons with `CreateIconFromResourceEx`, applies `WM_SETICON` (ICON_SMALL/ICON_BIG) after window creation (`gui.rs` L617-620), and destroys owned handles on drop. `tray.rs` (L457-461) uses `TrayIcon::load()` (same ICO, fallback `LoadIconW(IDI_APPLICATION)` with `owned=false`), kept alive for the whole message loop; `WM_DESTROY` removes the icon before the handle drops. Evidence on the final exe (`8789a59d…`): `probe/act/result.json` shows `WM_GETICON` small `0x199d0c9f` / big `0x1f50050f`, RGBA SHA256 `4aa6e027…` (ICO 16 frame) and `8834d345…` (ICO 32 frame), `window_icon_matches_ico_rgb/rgba` true, `not_default` true; `probe/tray2` (final exe) shows the D icon as the first tile of the overflow panel (`02-overflow-open.png`, `crop-overflow.png`, visual check).

**User feedback ② (installer directory apparently hard-coded / unknown folder) — PASS (explanation + policy fix).** The directory is not hard-coded: `DefaultDirName={localappdata}\Programs\{AppName}` is only the fresh-install default; `DisableDirPage=no` keeps the directory page; `UsePreviousAppDir=yes` reuses the previous install path recorded by Inno in the uninstall registry (`Inno Setup: App Path`); `InitializeWizard` only falls back to `PreviousInstallDir()` / the default when the requested directory is unusable and never overrides a usable `/DIR=`. The in-app updater still passes `/DIR={install_dir}` (`rust/dx-update/src/install.rs` L106), and the existing `xtask/tests/stage9_packaging.rs` contract tests still pass. `upgrade-final` confirms `installed_in_previous_dir`, `install_location_unchanged` (`D:\DroidExtend\`), `no_new_programs_dir` (`new_dirs_under_local_programs []`), `setup_log_destdir`. The “unknown folder” the user mentioned could not be confirmed; a full scan found no new directory created by 3.2.0, and the docs record this honestly.

**User feedback ③ (shortcut cannot reopen the window after minimizing to tray) — PASS.** Root cause was UIPI: the elevated primary instance's hidden window could not be shown by a non-elevated second instance via `FindWindowW`+`ShowWindow` (returns 0, error 5). Fix: a named auto-reset event `Local\DroidExtend.Activate` (`ActivateSignal::create/wait` in `single.rs` L215-245; listener thread `dx-shell-activate` in `gui.rs` L577-596 posting `ShellUserEvent::Activate`); the second instance opens the event with `EVENT_MODIFY_STATE`, calls `AllowSetForegroundWindow(ASFW_ANY)`, `SetEvent`, and exits 0 without triggering elevation (the event signal is attempted before the UAC/elevation gate in `gui_launch_gate`); fallback to `FindWindowW` remains. The primary handles `Activate` by `show_window` (L327-340): `SW_RESTORE` if iconic else `SW_SHOW`, `SetForegroundWindow`, `UiEvent::Shown`, debug log `window shown from tray`; ignored once `exit_requested`. Evidence: `uac-activate/act_elev/result.json` 17/17 (elevated primary pid 28864, hwnd `0xf00b36`; second instance rc=0 in 0.019 s, no new UAC prompt, window foreground again, rect `[128,128,1142,806]` preserved, `no_uac_at_all []`, `consent_total []`); non-elevated probe on the final exe (`probe/act/result.json`) ALL_OK, second instance exits 0 in 0.02 s, window restored with unchanged rect, log lines hidden/shown/clean exit.

**Installer wizard & desktop shortcut.** `[CustomMessages]` cn/en `SelectDirReuse` (L181-183) plus `InitializeWizard` (L404-423) sets `WizardForm.SelectDirLabel.Caption` only when the reused directory equals `PreviousInstallDir()`. An independent Inno Setup 6.7.3 experiment (`%TEMP%\dx-verifier\innolabel\probe.iss`, same structure) proved that at `InitializeWizard` time `DirEdit` already holds the previous directory, the caption survives Inno's `wpSelectDir` page entry (`CurPageChanged wpSelectDir: SelectDirLabel="ZH-REUSE-MARKER …"`) and the UIA tree shows it. `[Tasks] desktopicon` no longer has `checkedonce`; the `[Icons]` desktop entry (L252) carries `Parameters: "gui"` and `IconFilename: "{app}\DroidExtend.ico"`. Caveat: the real DroidExtend Setup was probed silently (`/SILENT`), so its GUI wizard page was not screenshotted (OBS-1; retained as an evidence boundary).

**Test hooks & regression.** `DX_INSTANCE_SUFFIX` is read only in `single.rs` (L24/L86/L95; filters to ASCII alnum/`-`/`_`, max 32 chars, falls back to the base name) and `DX_TEST_AUTO_QUIT_MS` only in `dx-app/src/cli/gui.rs` (L712/L720/L786/L3674-3680; unset/invalid/0 → `None` → default behaviour unchanged; when set, triggers the normal `Quit` shutdown path). With neither set, names are the 3.2.0-compatible `Local\DroidExtend.SingleInstance` and `Local\DroidExtend.Activate`. Lead's final gates (`gates/summary.txt`, 22:11–22:12): all exit 0; tests and tests-en both 39 suites / 1465 passed / 0 failed / 4 ignored; verify-version `PASS (3.2.1, versionCode 81, 24 literals)`. The single first-run tests-en failure was the pre-existing race `new_connection_replaces_old_and_resets_client_state` (handshake log count not awaited), fixed with `wait_until` in test code only — exe bytes unchanged. e2e 163/163 on the final exe (22:12:53–22:19:04, 371.3 s; mirror60 47, mirror30 24, mirror120 24, auto 26, ui 20, minor1 22; `summary.json` `exe_sha256` = `8789a59d…`). Exe size grows by 72,704 B (+1.33%) for the embedded icon.

**Independent re-run (clean target dir `%TEMP%\dx-verifier-target`, log `%TEMP%\dx-verifier\results.log`, 22:16:17–22:18:43).** `cargo fmt --all -- --check` exit 0; `cargo clippy --offline -p dx-shell -p dx-app --all-targets` exit 0 (no warnings, 43.91 s); `cargo test --offline -p dx-shell` 57 passed / 0 failed / 0 ignored (incl. 4 icon and 6 single tests); `cargo test --offline -p dx-app --lib` 149 passed / 0 failed; `xtask verify-version` → `version check: PASS (3.2.1, versionCode 81, 24 literals checked)` exit 0. The re-run post-dates all relevant source mtimes except `tools/installer/DroidExtend.iss` (22:23:45, `UsePreviousTasks=no`), which is outside cargo gates and was validated by the rebuilt Setup (provisional and final) with 17/17 upgrade probes.

**Minor findings.** MINOR-1: `UsePreviousTasks=no` means users who intentionally unchecked the desktop shortcut on 3.2.0 will get it re-checked/recreated on upgrade (unavoidable with Inno's task inheritance; documented in §6.2 and README). MINOR-2: the `SelectDirReuse` caption is static; if the user later clicks Browse and picks another folder the caption still says the previous location is reused (cosmetic; deferred to 3.2.2). OBS highlights: real Setup GUI wizard not screenshotted (OBS-1); pre-existing `last_error()` check in `SingleInstance::acquire` without `SetLastError(0)` (OBS-2); event DACL covers a same-user elevated primary, not over-the-shoulder elevation by another admin account (OBS-3); `AllowSetForegroundWindow(ASFW_ANY)` broad but brief (OBS-4); `show_window` also runs when already visible (OBS-5); listener thread not joined, handles released by drop/process exit (OBS-6); same-user pre-creation of named objects possible, same trust model as before (OBS-7); `parse_ico` payload validation delegated to `CreateIconFromResourceEx` (OBS-8); no automated assertions for new installer settings (OBS-9); +72,704 B exe size (OBS-10); placeholder/evidence status history (OBS-11); old 3.2.0 process coexistence falls back to FindWindow (OBS-12).

**Evidence boundary & post-release items.** Evidence is assembled under `docs/evidence/stage15/` (`build/`, `gates/`, `probe/`, `uac-activate/`, `upgrade/`, `e2e/`, `stability/`, `scripts/`, `release/`, plus index files and MANIFEST); the ZIP `dist/Stage15-Evidence-and-Release.zip` is generated after this report is finalized. Post-release backfill (written by lead into `docs/evidence/stage15/release/release-record.md` and §5.2 of the docs Stage 15 report): ZIP/report/notes hashes, GitHub release facts (tag/commit/time/assets), CI result, backfill commit, and the remaining 8 placeholder occurrences each in `CHANGELOG.en.md`, `docs/ADR.md`, `docs/ADR.en.md` and `开发日志.md`. Not covered: fresh install, other drives/folders, uninstall/rollback, non-admin users, in-app update path, cross-session/multi-desktop/remote sessions, over-the-shoulder elevation, stability re-run (not re-run per user request to shorten testing; no PASS claimed; `stability/` holds prior Stage 13 evidence for reference), other Windows versions/DPI/theme combinations, and a GUI-wizard screenshot of the real Setup. This report is final (v1.0); the verdict remains conditional PASS until the post-release backfill items in §9 are completed.
