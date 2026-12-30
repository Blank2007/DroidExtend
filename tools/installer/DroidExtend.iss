; DroidExtend 安装程序（Inno Setup 6） / DroidExtend installer (Inno Setup 6)
; 编译 / Compile:
;   "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" DroidExtend.iss
;   （或者 winget install JRSoftware.InnoSetup，装到 %LOCALAPPDATA%\Programs）
;   (or `winget install JRSoftware.InnoSetup`, which puts it under %LOCALAPPDATA%\Programs)
;
; 设计要点 / Design notes:
;   * 装到 %LOCALAPPDATA%\Programs\DroidExtend，PrivilegesRequired=admin，
;     安装时会弹一次 UAC。这是刻意的 —— 程序运行期本身就是管理员身份（触摸注入
;     需要它），而且会往自己的 tools\tmp 写 adb 的临时文件。
;     Installs into %LOCALAPPDATA%\Programs\DroidExtend with PrivilegesRequired=admin,
;     which means one UAC prompt at install time.  This is deliberate -- the program
;     runs elevated at runtime (touch injection needs it) and writes adb's temporary
;     files under its own tools\tmp.
;   * 虚拟显示驱动需要管理员，安装包不代劳；装完启动程序，在
;     ≡ → 设置 → 设备 里点「安装 / 修复驱动」即可（那一步会自己提权）。
;     The virtual display driver needs administrator rights and the installer does
;     not do it for you; after installing, start the program and press
;     "安装 / 修复驱动" (Install / repair) on the Settings -> Devices page (that step
;     elevates itself).
;
; 双语 / Bilingual:
;   [Languages] 声明两种语言，Inno 在启动时按系统语言自动选，也可以让用户选
;   （两个以上语言时向导第一页会出现语言下拉，见 ShowLanguageDialog）。
;   项目专属的文案在 [Messages] 里同时写 cn. 和 en. 两份；其余通用文案由
;   Default.isl（英文，Inno 自带）和 ChineseSimplified.isl（随仓库附带）提供。
;   [Languages] declares both; Inno picks by system language and, with more than
;   one language, the wizard's first page offers a drop-down (see
;   ShowLanguageDialog).  Our own strings are written twice under cn. and en.;
;   everything else comes from Default.isl (English, ships with Inno) and the
;   ChineseSimplified.isl copied into this folder.

#define P "..\.."
#define AppName "DroidExtend"
#define AppVer "3.5.0-beta.4"

[Setup]
AppId={{7C4E1A62-9D3B-4F58-9E21-5B7A0C3D6E14}
AppName={#AppName}
AppVersion={#AppVer}
AppVerName={#AppName} {#AppVer}
AppPublisher=DroidExtend
; Shown in Apps & features, which has no per-language mechanism, so it carries
; both.
AppComments=用数据线把安卓手机变成 Windows 的拓展屏 / Turn an Android phone into a Windows extended display over USB
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
; An update has to land in the folder the running copy is already in, without
; asking: `UsePreviousAppDir=yes` makes Inno Setup reuse the folder of the
; previous installation (found in the uninstall registry key), so an upgrade
; lands in the same place by default; a first install falls back to
; DefaultDirName and shows the destination page for a real choice.
; The in-app updater passes /DIR= as well, so a silent update cannot drift into
; a second copy of the program either.
; UsePreviousAppDir is spelled out because it is the whole point here.
DisableDirPage=no
UsePreviousAppDir=yes
; 3.2.1: do not inherit the task selection of an older install. 3.2.0 and
; earlier shipped `desktopicon` with `checkedonce`, so their stored
; "Deselected Tasks" contains `desktopicon`; inheriting it would keep the old
; desktop shortcut (without `gui`) untouched on upgrade even after
; `checkedonce` is gone. Using the defaults on every upgrade makes the
; desktop shortcut ticked and refreshed by default (the user can still untick
; it on the wizard page).
UsePreviousTasks=no
; Stage 10 upgrade fix (MAJOR-1): Inno Setup does NOT run the old uninstaller
; before [Files] on an upgrade -- it appends the new undo records to the old
; unins000.dat by default. An old 2.4.9 log still contains its catch-all
; [UninstallDelete] entries ({app}\*, {app}\settings.json,
; {localappdata}\DroidExtend), so a later uninstall would wipe user data even
; though this version's [UninstallDelete] is narrow. "overwrite" makes the new
; installer replace the old uninstall log with its own records (same unins000
; file, no orphan log), so only this version's uninstall policy executes.
; 阶段 10 升级修复（MAJOR-1）：Inno Setup 升级时并不会先运行旧卸载器，而是默认把新
; 记录追加进旧的 unins000.dat。2.4.9 的旧日志里仍有 {app}\*、settings.json、
; %LOCALAPPDATA%\DroidExtend 等兜底删除项，升级后再卸载会误删用户数据。
; 用 overwrite 让新安装器用自己的记录覆盖旧卸载日志（仍是 unins000.dat，不产生
; 孤立日志），卸载时只执行本版的卸载策略。
UninstallLogMode=overwrite
PrivilegesRequired=admin
OutputDir={#P}\dist
OutputBaseFilename=DroidExtend-Setup-{#AppVer}
SetupIconFile={#P}\DroidExtend.ico
UninstallDisplayIcon={app}\DroidExtend.exe
UninstallDisplayName={#AppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
AllowNoIcons=yes
; CloseApplications=no: PrepareToInstall already stops DroidExtend.exe,
; DroidExtend.Engine.exe and the background adb server.  With "force" Setup
; still ran the Restart Manager pass afterwards: the adb server has no window
; to receive WM_CLOSE and holds tools\platform-tools\adb.exe, so every in-app
; update sat about 30 seconds on "正在关闭应用程序" (Closing applications)
; until the Restart Manager timed out.  No Restart Manager pass, no wait.
CloseApplications=no
RestartApplications=no
; "auto" shows the picker when the system language is not one of ours, which is
; exactly the case we want it in: an English Windows gets an English installer
; without anybody having to find a setting.
ShowLanguageDialog=auto

[Languages]
Name: "cn"; MessagesFile: "ChineseSimplified.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

; Only our own wording lives here.  Everything else -- buttons, page headings,
; error dialogs -- comes from the two .isl files, so there is nothing to keep in
; sync twice.
;
; 每一页的大标题是 Wizard*，标题下面那行说明才是 SelectDirDesc / ReadyLabel*。
; The big heading on each page comes from Wizard*, while the explanation line
; under it comes from SelectDirDesc / ReadyLabel*.
[Messages]
cn.SetupAppTitle=安装程序
cn.SetupWindowTitle=安装 - %1
en.SetupAppTitle=DroidExtend Setup
en.SetupWindowTitle=Setup - %1

cn.WelcomeLabel2=即将把 [name/ver] 安装到你的电脑上。%n%n这套程序用数据线把安卓手机变成 Windows 的第二块屏幕：延迟约 10 毫秒、支持手机触摸控制、拔线或点“停止”后虚拟屏自动消失。%n%n继续前请准备：一部开了 USB 调试的安卓手机、一根数据线。
en.WelcomeLabel2=This will install [name/ver] on your computer.%n%nIt turns an Android phone into a second screen for Windows over the USB cable: about 10 ms of latency, your phone's touch controls the PC, and the virtual screen disappears when you unplug or press Stop.%n%nBefore you continue, have an Android phone with USB debugging enabled and a USB cable ready.

cn.WizardSelectDir=选择安装位置
cn.SelectDirDesc=要把 [name] 装到哪里？
cn.SelectDirLabel3=安装程序会把 [name] 装到下面的文件夹。
cn.SelectDirBrowseLabel=点“下一步”继续；想换位置就点“浏览”。
cn.DiskSpaceMBLabel=至少需要 [mb] MB 可用空间。

cn.WizardSelectTasks=选择附加任务
cn.SelectTasksDesc=选择附加任务
cn.SelectTasksLabel2=请选择安装时要一并完成的附加任务，然后点“下一步”。

cn.WizardReady=准备安装
cn.ReadyLabel1=安装程序已准备好，点“安装”即可开始。
cn.ReadyLabel2a=点“安装”开始；想检查或修改设置就点“上一步”。
cn.ReadyLabel2b=点“安装”开始。
cn.ReadyMemoDir=安装位置：

cn.WizardInstalling=正在安装
cn.InstallingLabel=正在安装 [name]，请稍候……

cn.FinishedHeadingLabel=正在完成 [name] 安装向导
cn.FinishedLabelNoIcons=安装完成。[name] 已经可以使用了。
cn.FinishedLabel=安装完成。[name] 已经可以使用了。%n%n最后一步：启动程序，在 ≡ → 设置 → 设备 里点“安装 / 修复驱动”，弹出 UAC 时点“是”。Windows 不允许程序凭空多出一块屏幕，必须装一次这个驱动（只需装一次）。

cn.ConfirmUninstall=确定要卸载 %1 吗？虚拟显示驱动会保留（想彻底删除请到设备管理器里卸载 “Virtual Display Driver”）。%n%n设置、日志与更新缓存默认保留；如需一并删除用户数据，请在命令行运行卸载程序并附加 /DELETEUSERDATA 参数。
cn.UninstalledAll=%1 已成功卸载。
cn.UninstallAppFullTitle=卸载 %1
cn.UninstallStatusLabel=正在从电脑上删除 %1，请稍候……

en.WizardSelectDir=Choose the install folder
en.SelectDirDesc=Where should [name] be installed?
en.SelectDirLabel3=Setup will install [name] into the folder below.
en.SelectDirBrowseLabel=Click Next to continue, or Browse to pick another folder.
en.DiskSpaceMBLabel=At least [mb] MB of free space is required.

en.WizardSelectTasks=Choose the extra tasks
en.SelectTasksDesc=Choose the extra tasks
en.SelectTasksLabel2=Pick the extra tasks you want done while installing, then click Next.

en.WizardReady=Ready to install
en.ReadyLabel1=Setup is ready; click Install to begin.
en.ReadyLabel2a=Click Install to begin, or Back to review the settings.
en.ReadyLabel2b=Click Install to begin.
en.ReadyMemoDir=Install folder:

en.WizardInstalling=Installing
en.InstallingLabel=Installing [name], please wait...

en.FinishedHeadingLabel=Completing the [name] Setup Wizard
en.FinishedLabelNoIcons=Setup has finished installing [name]. It is ready to use.
en.FinishedLabel=Setup has finished installing [name]. It is ready to use.%n%nOne step is left: start the program, open ≡ → Settings → Devices and click "安装 / 修复驱动" (Install / repair), then answer Yes to the UAC prompt. Windows will not let a program conjure an extra screen out of nowhere -- this driver has to be installed once.

en.ConfirmUninstall=Remove %1? The virtual display driver is kept; uninstall "Virtual Display Driver" from Device Manager to remove that as well.%n%nSettings, logs and cached updates are kept by default; run the uninstaller from a command line with /DELETEUSERDATA to remove user data as well.
en.UninstalledAll=%1 was removed successfully.
en.UninstallAppFullTitle=Uninstall %1
en.UninstallStatusLabel=Removing %1 from your computer, please wait...

[CustomMessages]
cn.SelectDirReuse=检测到已安装的旧版本，默认沿用上一次的安装位置（记录在 Windows 的“应用和功能”里，不是写死的路径）。想装到别处请点“浏览”。
en.SelectDirReuse=An older version was found, so its previous install folder is reused by default (the path is recorded in Windows "Apps & features", not hard-coded). Click Browse to install somewhere else.

[Tasks]
; 3.2.1: no `checkedonce` -- with it, upgrades had the task unchecked and left
; the old desktop shortcut untouched (still launching without `gui`). Keeping
; the default checked state refreshes the shortcut on every upgrade.
Name: "desktopicon"; Description: "创建桌面快捷方式"; Languages: cn
Name: "desktopicon"; Description: "Create a desktop shortcut"; Languages: en

[Files]
; Stage 10 / ADR-009: the Rust GUI entry point (dx-app.exe built with WebView2, no Python runtime).
Source: "{#P}\dist\dx-app-{#AppVer}.exe"; DestDir: "{app}"; DestName: "DroidExtend.exe"; Flags: ignoreversion
; 双进程拆分：Engine 可执行文件与 UI 同目录安装；UI 启动时按同目录约定拉起它。
Source: "{#P}\dist\dx-engine-{#AppVer}.exe"; DestDir: "{app}"; DestName: "DroidExtend.Engine.exe"; Flags: ignoreversion
Source: "{#P}\DroidExtend.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#P}\README.md"; DestDir: "{app}"; Flags: ignoreversion
; MIT (VDD, nefcon) / Apache-2.0 (adb) / BSD-3 (R8) all require the notice to
; travel with the binary copy, so the licence file ships next to the exe and
; 帮助 -> 第三方组件许可 opens it. / "帮助 -> 第三方组件许可" is the
; Help -> Third-party component licences menu item.
Source: "{#P}\第三方组件许可.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#P}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#P}\tools\ffmpeg\bin\ffmpeg.exe"; DestDir: "{app}\tools\ffmpeg\bin"; Flags: ignoreversion
; 2.0.0 原生低延迟采集（DDA -> D3D11 视频处理器 -> NVENC，一帧都不离开显卡）；没有它自动回落到 ffmpeg / 2.0.0 native low-latency capture (DDA -> D3D11 video processor -> NVENC, no frame ever leaves the GPU); falls back to ffmpeg when absent.
Source: "{#P}\tools\native\DroidCapture.exe"; DestDir: "{app}\tools\native"; Flags: ignoreversion
Source: "{#P}\tools\platform-tools\adb.exe"; DestDir: "{app}\tools\platform-tools"; Flags: ignoreversion
Source: "{#P}\tools\platform-tools\AdbWinApi.dll"; DestDir: "{app}\tools\platform-tools"; Flags: ignoreversion
Source: "{#P}\tools\platform-tools\AdbWinUsbApi.dll"; DestDir: "{app}\tools\platform-tools"; Flags: ignoreversion
Source: "{#P}\tools\vdd_install.ps1"; DestDir: "{app}\tools"; Flags: ignoreversion
; 1.8.7 备用安装：完全不用 PowerShell，靠 certutil + nefcon 装驱动；ps1 装不上时程序会问用户要不要走这条路 / 1.8.7 fallback installer: no PowerShell at all, certutil + nefcon only; offered when the .ps1 path fails.
Source: "{#P}\tools\vdd_install_cmd.bat"; DestDir: "{app}\tools"; Flags: ignoreversion
; 随脚本走的 catalog 签名者证书（SignPath Foundation），certutil 装上它驱动才可信 / The catalog signer certificate (SignPath Foundation) that travels with the script; certutil needs it for the driver to be trusted.
Source: "{#P}\tools\vdd_signer.cer"; DestDir: "{app}\tools"; Flags: ignoreversion
; 1.9.1 卸载驱动：只删设备节点与驱动包，C:\VirtualDisplayDriver 里的分辨率表和全部设置都留着 /
; 1.9.1 driver uninstall: removes the device node and the driver package only; the mode table in
; C:\VirtualDisplayDriver and every setting stay.
Source: "{#P}\tools\vdd_uninstall.ps1"; DestDir: "{app}\tools"; Flags: ignoreversion
; 同上的 cmd 版，PowerShell 坏了也能卸 / the same in cmd, for machines where PowerShell is broken.
Source: "{#P}\tools\vdd_uninstall_cmd.bat"; DestDir: "{app}\tools"; Flags: ignoreversion
Source: "{#P}\tools\vdd\nefcon\x64\nefconw.exe"; DestDir: "{app}\tools\vdd\nefcon\x64"; Flags: ignoreversion
Source: "{#P}\tools\vdd\vdd25\VirtualDisplayDriver\*"; DestDir: "{app}\tools\vdd\vdd25\VirtualDisplayDriver"; Flags: ignoreversion
Source: "{#P}\dist\DroidExtend.apk"; DestDir: "{app}\dist"; Flags: ignoreversion
; 1.8.3 赞赏码 / the two tip QR codes: 帮助 -> 请作者喝杯奶茶 reads them from here.
; 程序目录就是 ROOT（见 paths.py），所以这里必须和 assets\donate 同名同层 /
; ROOT is the install folder, so these have to keep the assets\donate layout.
Source: "{#P}\assets\donate\wechat.png"; DestDir: "{app}\assets\donate"; Flags: ignoreversion
Source: "{#P}\assets\donate\alipay.png"; DestDir: "{app}\assets\donate"; Flags: ignoreversion

[InstallDelete]
; Stage 10 upgrade cleanup: 2.4.9 installed the Python runtime under
; {app}\_internal (and optionally kept a WebView2/CLR cache under
; {app}\_runtime). Since the uninstall log is overwritten (above) and this
; version no longer ships either, remove those legacy runtime directories on
; install so an upgraded machine does not keep stale runtimes on disk. A clean
; install is unaffected (the directories do not exist).
; 阶段 10 升级清理：2.4.9 把 Python 运行时装在 {app}\_internal（运行期还可能生成
; WebView2/CLR 缓存 {app}\_runtime）；本版不再分发它们，且升级时旧卸载日志会被
; 覆盖，所以安装时直接清掉这些旧运行时目录，避免升级后磁盘上残留。全新安装时
; 目录不存在，不受影响。
Type: filesandordirs; Name: "{app}\_internal"
Type: filesandordirs; Name: "{app}\_runtime"

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\DroidExtend.exe"; Parameters: "gui"; IconFilename: "{app}\DroidExtend.ico"; Comment: "用数据线把安卓手机变成拓展屏"; Languages: cn
Name: "{group}\{#AppName}"; Filename: "{app}\DroidExtend.exe"; Parameters: "gui"; IconFilename: "{app}\DroidExtend.ico"; Comment: "Turn an Android phone into an extended display over USB"; Languages: en
; 2.4.8: the way back when the machine comes up stuck in extend mode (issue #6) /
; 「没退出就关机」之后电脑开机卡在扩展模式时，双击这个就能恢复单屏。
Name: "{group}\{#AppName} 修复：回到单屏"; Filename: "{app}\DroidExtend.exe"; Parameters: "--fix-display"; IconFilename: "{app}\DroidExtend.ico"; Comment: "投屏没有正常退出、开机后卡在扩展模式时用这个"; Languages: cn
Name: "{group}\{#AppName} repair: back to one screen"; Filename: "{app}\DroidExtend.exe"; Parameters: "--fix-display"; IconFilename: "{app}\DroidExtend.ico"; Comment: "Use this when the PC comes back up stuck in extend mode"; Languages: en
Name: "{group}\卸载 {#AppName}"; Filename: "{uninstallexe}"; Languages: cn
Name: "{group}\Uninstall {#AppName}"; Filename: "{uninstallexe}"; Languages: en
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\DroidExtend.exe"; Parameters: "gui"; IconFilename: "{app}\DroidExtend.ico"; Tasks: desktopicon

[Run]
; 阶段 2.6：给引擎进程添加入站防火墙规则，让同一局域网里的手机可以连到本机。
; Stage 2.6: add an inbound firewall rule for the engine so a phone on the same
; LAN can reach this PC.
; 三条规则设计取舍 / Why the rule looks like this:
;   * 按程序限定（program=）、不限定端口（protocol=any）：视频 TCP 27183、
;     触控 TCP 27184、发现 UDP 27185 都是用户可在设置里修改的端口
;     （host_port / touch_port / lan_port），写死端口的规则在用户改端口后就会失效。
;     Program-scoped, all ports: the three wireless ports (TCP 27183 video,
;     TCP 27184 touch, UDP 27185 discovery) are user-configurable settings, so a
;     fixed port list would silently stop matching once the user changes one.
;   * profile=any：手机热点通常被 Windows 判为“公用网络”，只放行 private/domain
;     会让热点场景直接不可用。只有 DroidExtend.Engine.exe 这一个程序被放行，
;     且引擎自身仍需配对令牌才接受连接。
;     profile=any: phone hotspots are usually classified as Public, so allowing
;     only private/domain would break that case.  Only this one executable is
;     allowed, and the engine still requires its pairing token.
;   * 先删后加：覆盖安装时 Inno 不会运行旧卸载器，netsh add 又会每次再堆一条同名
;     规则；先 delete 让重复安装保持幂等（找不到规则时的非零返回码无副作用）。
;     Delete first: an upgrade never runs the old uninstaller and every netsh add
;     stacks another rule with the same name; deleting first keeps reinstalls
;     idempotent (a non-zero exit for "rule not found" is harmless here).
; 安装器本身以管理员运行（PrivilegesRequired=admin），所以 netsh 无需另行提权。
; The installer already runs elevated (PrivilegesRequired=admin), so netsh needs
; no separate elevation.
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall delete rule name=""DroidExtend LAN"""; Flags: runhidden waituntilterminated
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall add rule name=""DroidExtend LAN"" dir=in action=allow program=""{app}\DroidExtend.Engine.exe"" enable=yes profile=any protocol=any"; Flags: runhidden waituntilterminated
Filename: "{app}\DroidExtend.exe"; Parameters: "gui"; Description: "立即启动 {#AppName}"; Languages: cn; Flags: nowait postinstall skipifsilent shellexec
Filename: "{app}\DroidExtend.exe"; Parameters: "gui"; Description: "Start {#AppName} now"; Languages: en; Flags: nowait postinstall skipifsilent shellexec

[UninstallDelete]
; Stage 9 / ADR-005 / ADR-013: uninstall keeps user data by default.
; The installer removes the files it installed itself; the entries below only
; clear runtime scratch that is regenerated on every launch (the WebView2/CLR
; copies in _runtime, tmp and tools\tmp).  Settings, logs, diagnostics, cached
; updates, cursor-profile.json and data_dir.txt stay on disk, so reinstalling
; or upgrading keeps the user's setup.  The old catch-all {app}\* is gone on
; purpose -- it used to wipe everything.
; 阶段 9 / ADR-005 / ADR-013：默认卸载保留用户数据。下面仅清理可再生的运行时
; 缓存（_runtime、tmp、tools\tmp）；设置、日志、诊断、更新缓存、光标配置和
; data_dir.txt 保留，旧的全删兜底 {app}\* 已移除。需要连用户数据一起删除时，
; 请给卸载程序附加 /DELETEUSERDATA 参数（见 [Code]）。
Type: filesandordirs; Name: "{app}\_runtime"
Type: filesandordirs; Name: "{app}\tmp"
Type: filesandordirs; Name: "{app}\tools\tmp"

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM DroidExtend.exe /T"; Flags: runhidden; RunOnceId: "stopapp"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM DroidExtend.Engine.exe /T"; Flags: runhidden; RunOnceId: "stopengine"
; 阶段 2.6：卸载时按名称移除安装时添加的防火墙规则（幂等，规则不存在也不报错）。
; Stage 2.6: remove the inbound rule added at install time, by name (idempotent;
; a missing rule is not an error).  The uninstaller runs elevated just like the
; installer, so netsh is allowed to delete it.
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall delete rule name=""DroidExtend LAN"""; Flags: runhidden waituntilterminated; RunOnceId: "dropfirewall"
; 程序如果不得不把文件写到 {app} 之外，会把路径逐行记进 uninstall-cleanup.txt；
; 这里按行删掉这些文件本身：del 不带 /s，因此不递归、也不会删目录，路径不存在
; 就跳过；清单文件随后一并删除，清单不存在时这一条什么也不做。
; Anything the program had to write outside {app} is listed one path per line in
; uninstall-cleanup.txt; each line is deleted as a single file (del /f /q, never
; /s, so nothing recurses and no directory is ever removed), then the list
; itself.  A missing list makes this entry a no-op.
Filename: "{sys}\cmd.exe"; Parameters: "/c if exist ""{app}\uninstall-cleanup.txt"" (for /f ""usebackq delims="" %f in (""{app}\uninstall-cleanup.txt"") do @del /f /q ""%~f"" 2>nul) & del /f /q ""{app}\uninstall-cleanup.txt"""; Flags: runhidden; RunOnceId: "cleanuplist"

[Code]
// Stage 9 / ADR-005 / ADR-013 uninstall policy.
//  - Default: stop the app, remove autostart entries (HKCU Run value and the
//    logon scheduled task named DroidExtend), keep all user data.
//  - /DELETEUSERDATA (or /DELETEUSERDATA=1): additionally remove user data in
//    {app} and the %LOCALAPPDATA%\DroidExtend folder, but never github.token
//    and never %USERPROFILE%\.config\droidextend.
//  - %DROIDEXTEND_HOME% and %USERPROFILE%\.droidextend are never touched.
//  - PrepareToInstall stops a running tray copy before [Files] (upgrade path),
//    because the close button only hides the window to the tray.
var
  DeleteUserDataRequested: Boolean;
  SettingsBackupPath: String;
  SettingsBackupAvailable: Boolean;

function WantsDeleteUserData(): Boolean;
var
  I: Integer;
  Param: String;
begin
  Result := False;
  for I := 1 to ParamCount do
  begin
    Param := ParamStr(I);
    if CompareText(Param, '/DELETEUSERDATA') = 0 then
      Result := True
    else if (CompareText(Copy(Param, 1, 16), '/DELETEUSERDATA=') = 0) and (Length(Param) > 16) then
    begin
      if Param[17] <> '0' then
        Result := True;
    end;
  end;
end;

function InitializeSetup(): Boolean;
begin
  DeleteUserDataRequested := WantsDeleteUserData();
  Result := True;
end;

function InitializeUninstall(): Boolean;
begin
  DeleteUserDataRequested := WantsDeleteUserData();
  Result := True;
end;

// 3.0.2 hotfix (stage 12, 2.4.x -> 3.x in-app update):
// The 2.4.2-beta2 .. 2.4.9 in-app updater passed /DIR=<drive root> (for example
// /DIR=D:\) because it computed install_dir = dirname(dirname(core.__file__)),
// which on a PyInstaller onedir build resolves to the drive root. Inno Setup
// rejects a root path with msgInvalidPath ("You must enter a full path with
// drive letter") during Install, before any file is copied, so those users
// could never update from inside the app (2.4.9 -> 3.0.1 exited 1). The old
// exe cannot be changed, so the installer tolerates it: a malformed /DIR=
// value is ignored and the previous install directory (from the uninstall
// registry) or the default directory is used instead. This must run in
// InitializeWizard: the wizard already holds the /DIR= text at that point,
// and silent mode validates DirEdit later, at the start of Install.
function NormalizeInstallDir(const Path: String): String;
var
  P: String;
begin
  P := Trim(Path);
  StringChangeEx(P, '/', '\', True);
  while (Length(P) > 3) and (P[Length(P)] = '\') do
    P := Copy(P, 1, Length(P) - 1);
  Result := P;
end;

function IsUsableInstallDir(const Path: String): Boolean;
var
  P: String;
  I: Integer;
  Ch: Char;
begin
  Result := False;
  P := NormalizeInstallDir(Path);
  if Length(P) > 240 then
    Exit;
  // UNC path: Inno accepts \\server\share; leave it alone if well formed.
  if (Length(P) >= 2) and (P[1] = '\') and (P[2] = '\') then
  begin
    Result := Pos('\', Copy(P, 3, Length(P) - 2)) > 0;
    Exit;
  end;
  // Inno requires at least 4 characters (X:\dir) when root directories are
  // not allowed; this also rejects drive roots such as "D:\".
  if Length(P) < 4 then
    Exit;
  if Pos(UpperCase(Copy(P, 1, 1)), 'ABCDEFGHIJKLMNOPQRSTUVWXYZ') = 0 then
    Exit;
  if (P[2] <> ':') or (P[3] <> '\') then
    Exit;
  for I := 3 to Length(P) do
  begin
    Ch := P[I];
    if (Ch = '/') or (Ch = ':') or (Ch = '*') or (Ch = '?') or (Ch = '"') or
       (Ch = '<') or (Ch = '>') or (Ch = '|') or (Ord(Ch) < 32) then
      Exit;
  end;
  Result := True;
end;

function PreviousInstallDir(): String;
var
  Key, Value: String;
begin
  Result := '';
  Key := 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{7C4E1A62-9D3B-4F58-9E21-5B7A0C3D6E14}_is1';
  if RegQueryStringValue(HKLM64, Key, 'Inno Setup: App Path', Value) and IsUsableInstallDir(Value) then
    Result := NormalizeInstallDir(Value)
  else if RegQueryStringValue(HKLM32, Key, 'Inno Setup: App Path', Value) and IsUsableInstallDir(Value) then
    Result := NormalizeInstallDir(Value)
  else if RegQueryStringValue(HKCU64, Key, 'Inno Setup: App Path', Value) and IsUsableInstallDir(Value) then
    Result := NormalizeInstallDir(Value)
  else if RegQueryStringValue(HKCU32, Key, 'Inno Setup: App Path', Value) and IsUsableInstallDir(Value) then
    Result := NormalizeInstallDir(Value);
end;

procedure InitializeWizard();
var
  RequestedDir, FixedDir, PrevDir: String;
begin
  RequestedDir := WizardForm.DirEdit.Text;
  if IsUsableInstallDir(RequestedDir) then
  begin
    // Explain why an existing folder (for example D:\DroidExtend) is shown
    // instead of the default: it came from the previous installation.
    PrevDir := PreviousInstallDir();
    if (PrevDir <> '') and (CompareText(NormalizeInstallDir(RequestedDir), PrevDir) = 0) then
      WizardForm.SelectDirLabel.Caption := ExpandConstant('{cm:SelectDirReuse}');
    Exit;
  end;
  FixedDir := PreviousInstallDir();
  if FixedDir = '' then
    FixedDir := ExpandConstant('{localappdata}\Programs\{#AppName}');
  Log(Format('Ignoring unusable /DIR value "%s"; installing to "%s" instead.', [RequestedDir, FixedDir]));
  WizardForm.DirEdit.Text := FixedDir;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
  SettingsPath: String;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM DroidExtend.exe /T', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM DroidExtend.Engine.exe /T', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  // 后台 adb 服务器占着 tools\platform-tools\adb.exe（没有窗口、不会响应关闭
  // 请求）；先让它自己退出，再用 taskkill 兜底，否则这些文件替换不了。
  if FileExists(ExpandConstant('{app}\tools\platform-tools\adb.exe')) then
    Exec(ExpandConstant('{app}\tools\platform-tools\adb.exe'), 'kill-server', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM adb.exe /T', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  // Stage 10: New Inno Setup installs do NOT run the old uninstaller on
  // upgrade; UninstallLogMode=overwrite discards the old 2.4.9 undo log (and
  // its catch-all deletes), and [InstallDelete] removes the old _internal
  // runtime. This backup is defensive only: keep settings.json in {tmp} and
  // restore it after [Files] if it somehow went missing during the upgrade.
  SettingsBackupAvailable := False;
  SettingsPath := ExpandConstant('{app}\settings.json');
  SettingsBackupPath := ExpandConstant('{tmp}\DroidExtend-settings-backup.json');
  if FileExists(SettingsPath) then
    SettingsBackupAvailable := CopyFile(SettingsPath, SettingsBackupPath, False);
  Result := '';
end;


procedure RemoveAutostartEntries();
var
  ResultCode: Integer;
begin
  RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'DroidExtend');
  Exec(ExpandConstant('{sys}\schtasks.exe'), '/Delete /F /TN "DroidExtend"', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  SettingsPath: String;
begin
  if CurStep = ssPostInstall then
  begin
    SettingsPath := ExpandConstant('{app}\settings.json');
    if SettingsBackupAvailable and (not FileExists(SettingsPath)) then
      CopyFile(SettingsBackupPath, SettingsPath, False);
    // Old autostart entries point at DroidExtend.exe without the `gui`
    // subcommand (and at the removed Python host); drop them so the first
    // dx-app start recreates them correctly when autostart is enabled.
    RemoveAutostartEntries();
  end;
end;

procedure RemoveDirTreeIfExists(const Path: String);
begin
  if DirExists(Path) then
    DelTree(Path, True, True, True);
end;

procedure RemoveUserDataFiles();
var
  AppDir, LocalDir: String;
  FindRec: TFindRec;
begin
  AppDir := ExpandConstant('{app}');
  DeleteFile(AppDir + '\settings.json');
  DeleteFile(AppDir + '\settings.json.bak');
  DeleteFile(AppDir + '\DroidExtend.log');
  DeleteFile(AppDir + '\vdd_install.log');
  DeleteFile(AppDir + '\vdd_off.log');
  DeleteFile(AppDir + '\data_dir.txt');
  DeleteFile(AppDir + '\cursor-profile.json');
  DeleteFile(AppDir + '\uninstall-cleanup.txt');
  RemoveDirTreeIfExists(AppDir + '\updates');
  RemoveDirTreeIfExists(AppDir + '\logs');
  RemoveDirTreeIfExists(AppDir + '\diagnostics');
  RemoveDirTreeIfExists(AppDir + '\_runtime');
  RemoveDirTreeIfExists(AppDir + '\tmp');
  if FindFirst(AppDir + '\settings.json.corrupt-*', FindRec) then
  begin
    repeat
      if (FindRec.Attributes and FILE_ATTRIBUTE_DIRECTORY) = 0 then
        DeleteFile(AppDir + '\' + FindRec.Name);
    until not FindNext(FindRec);
    FindClose(FindRec);
  end;
  // %LOCALAPPDATA%\DroidExtend may hold the legacy data_dir.txt pointer and the
  // GitHub token; never delete github.token.
  LocalDir := ExpandConstant('{localappdata}') + '\DroidExtend';
  if DirExists(LocalDir) then
  begin
    if FileExists(LocalDir + '\github.token') then
    begin
      DeleteFile(LocalDir + '\data_dir.txt');
      DeleteFile(LocalDir + '\settings.json');
      DeleteFile(LocalDir + '\settings.json.bak');
      DeleteFile(LocalDir + '\DroidExtend.log');
    end
    else
      RemoveDirTreeIfExists(LocalDir);
  end;
  // Remove whatever else the user left in {app}, except the uninstaller's own
  // unins* files, so /DELETEUSERDATA leaves no folder shell behind.
  if FindFirst(AppDir + '\*', FindRec) then
  begin
    repeat
      if (CompareText(FindRec.Name, '.') <> 0) and (CompareText(FindRec.Name, '..') <> 0) and
         (Pos('unins', LowerCase(FindRec.Name)) <> 1) then
      begin
        if (FindRec.Attributes and FILE_ATTRIBUTE_DIRECTORY) <> 0 then
          RemoveDirTreeIfExists(AppDir + '\' + FindRec.Name)
        else
          DeleteFile(AppDir + '\' + FindRec.Name);
      end;
    until not FindNext(FindRec);
    FindClose(FindRec);
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    RemoveAutostartEntries()
  else if CurUninstallStep = usPostUninstall then
  begin
    if DeleteUserDataRequested then
      RemoveUserDataFiles();
  end;
end;
