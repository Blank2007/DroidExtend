@echo off
rem ============================================================================
rem  Install the Virtual Display Driver WITHOUT PowerShell.
rem
rem  This is the fallback the GUI offers when tools\vdd_install.ps1 cannot
rem  run -- on a stripped Windows 10 / LTSC image powershell.exe exists but
rem  dies before its first line (exit 0xFFFF0000 = 4294901760), which is why
rem  the standard install left a completely empty log.
rem
rem  Same job as vdd_install.ps1, using only tools Windows always ships:
rem    * copy the driver package into the destination folder
rem    * drop the mode table back to the shipped list when it is over the
rem      driver's ceiling (90 combinations)
rem    * trust the catalog signer with certutil
rem    * remove any stale node and install the device with nefcon
rem    * prove a Display device node with HardwareIds exactly Root\MttVDD
rem      appeared AND that the owned node is started with no problem, then
rem      report success only when nefcon also exited 0
rem
rem  Usage (the GUI passes all four):
rem    vdd_install_cmd.bat [Src] [Nef] [Dest] [Log]
rem  Exit codes: 0 ok, 2 not elevated, 3 driver package incomplete,
rem              4 no Display device with HardwareIds exactly Root\MttVDD,
rem              5 settings missing, nefcon install failed, or the owned
rem                node exists but is not started / has a problem.
rem  The registry fallback has no runtime state to read: there it can only
rem  prove the node is enabled (ConfigFlags 0), never that it is started.
rem ============================================================================
setlocal EnableExtensions EnableDelayedExpansion

rem  External programs go through CALL: the exit code is passed through
rem  unchanged, and a .cmd standing in for the real tool on PATH returns to
rem  this script (a .cmd invoked without CALL would end it).  This is what
rem  lets the tests run this real script with stubbed pnputil / reg / certutil.

set "SRC=%~1"
set "NEF=%~2"
set "DEST=%~3"
set "LOG=%~4"
if "%SRC%"==""  set "SRC=%~dp0vdd\vdd25\VirtualDisplayDriver"
if "%NEF%"==""  set "NEF=%~dp0vdd\nefcon\x64\nefconw.exe"
if "%DEST%"=="" set "DEST=C:\VirtualDisplayDriver"
if "%LOG%"==""  set "LOG=%~dp0vdd_install_cmd.log"

set "HWID=Root\MttVDD"
set "CLASSGUID=4D36E968-E325-11CE-BFC1-08002BE10318"
set "INF=%DEST%\MttVDD.inf"
set "CAT=%DEST%\mttvdd.cat"
set "SETTINGS=%DEST%\vdd_settings.xml"
set "PNP=%TEMP%\droidextend_vdd_pnp.txt"
set "RESULT=4"
set "NEFRC="

if not exist "%LOG%" break > "%LOG%"

call :Log "=== VDD install (cmd fallback) start ==="
call :Log "time    = %DATE% %TIME%"
call :Log "src     = %SRC%"
call :Log "nefcon  = %NEF%"
call :Log "dest    = %DEST%"
call :Log "log     = %LOG%"

rem --- 1. must be elevated -----------------------------------------------
whoami /groups | findstr /C:"S-1-16-12288" >nul 2>&1
if errorlevel 1 (
    call :Log "ERROR: not running as administrator"
    set "RESULT=2"
    goto :Done
)
call :Log "elevated = yes"

rem --- 2. inputs ----------------------------------------------------------
if not exist "%SRC%\" (
    call :Log "ERROR: driver source folder missing: %SRC%"
    set "RESULT=3"
    goto :Done
)
if not exist "%NEF%" (
    call :Log "ERROR: nefcon missing: %NEF%"
    set "RESULT=3"
    goto :Done
)

rem --- 3. stage the driver package ---------------------------------------
if not exist "%DEST%" mkdir "%DEST%" >nul 2>&1
rem 1.9.1 -- vdd_settings.xml may hold resolutions the user added by hand, and
rem the xcopy below overwrites it.  Uninstall keeps that file on purpose; a
rem re-install has to keep the old copy around as well.
rem 1.9.1 —— vdd_settings.xml 里可能有用户自己加的分辨率，下面的 xcopy 会覆盖它。
rem 卸载时这份文件是刻意保留的，重新安装也要把它留一份备份。
if exist "%SETTINGS%" if not exist "%SETTINGS%.bak" copy /Y "%SETTINGS%" "%SETTINGS%.bak" >nul 2>&1
if exist "%SETTINGS%.bak" call :Log "kept the previous mode table as %SETTINGS%.bak"
xcopy "%SRC%\*" "%DEST%\" /E /I /Y /Q >nul 2>&1
set "XCRC=!ERRORLEVEL!"
call :Log "xcopy exit = !XCRC!"
if not exist "%INF%" (
    call :Log "ERROR: %INF% did not make it into %DEST%"
    set "RESULT=3"
    goto :Done
)
if not exist "%SETTINGS%" (
    call :Log "ERROR: %SETTINGS% did not make it into %DEST%"
    set "RESULT=5"
    goto :Done
)

rem --- 4. keep the mode table under the driver's ceiling ------------------
rem  Every <resolution> is multiplied by every <g_refresh_rate>.  Over 90
rem  combinations the driver refuses to report the monitor at all (upstream
rem  issue #254), so a table that is already too big gets replaced.
set "RES=0"
set "HZ=0"
for /f %%c in ('type "%SETTINGS%" ^| findstr /c:"<resolution" ^| find /c /v ""') do set "RES=%%c"
for /f %%c in ('type "%SETTINGS%" ^| findstr /c:"<g_refresh_rate>" ^| find /c /v ""') do set "HZ=%%c"
set /a MODES=!RES! * !HZ!
call :Log "mode table = !RES! resolutions x !HZ! refresh rates = !MODES! combinations"
if !MODES! GTR 90 (
    if exist "%SRC%\vdd_settings.xml" (
        copy /Y "%SRC%\vdd_settings.xml" "%SETTINGS%" >nul 2>&1
        call :Log "table was over the ceiling of 90 - reset to the shipped list"
    ) else (
        call :Log "WARNING: table is over the ceiling of 90 and there is no shipped copy"
    )
)

rem --- 5. trust the catalog signer ---------------------------------------
rem  certutil is part of Windows, so this needs no PowerShell.  The .cat is
rem  added as a publisher AND the signer certificate travels with this script
rem  (tools\vdd_signer.cer): the .ps1 used to export it from the catalog, which
rem  certutil cannot do.  The driver package may carry its own copy, so all
rem  three places are searched -- a package fetched from elsewhere works too.
set "SIGNER=%~dp0vdd_signer.cer"
if not exist "%SIGNER%" set "SIGNER=%DEST%\signer.cer"
if not exist "%SIGNER%" set "SIGNER=%SRC%\signer.cer"
if exist "%CAT%" (
    call certutil -addstore -f TrustedPublisher "%CAT%" >>"%LOG%" 2>&1
    call :Log "certutil catalog exit = !ERRORLEVEL!"
) else (
    call :Log "WARNING: no catalog at %CAT% - the driver may be refused"
)
if exist "%SIGNER%" (
    call certutil -addstore -f TrustedPublisher "%SIGNER%" >>"%LOG%" 2>&1
    call :Log "certutil signer exit = !ERRORLEVEL!"
) else (
    call :Log "WARNING: no signer certificate found (looked next to this script, in %DEST% and in %SRC%)"
)

rem --- 6. remove any stale node, then install ----------------------------
call "%NEF%" --remove-device-node --hardware-id "%HWID%" --class-guid "%CLASSGUID%" >>"%LOG%" 2>&1
call :Log "nefcon remove-device-node exit = !ERRORLEVEL!"
call timeout /t 1 /nobreak >nul 2>&1
call "%NEF%" install "%INF%" "%HWID%" >>"%LOG%" 2>&1
set "NEFRC=!ERRORLEVEL!"
call :Log "nefcon install exit = !NEFRC!"

rem --- 7. did OUR device actually appear, and is it healthy? ---------------
rem  ADR-006: ownership is the PnP HardwareIds value Root\MttVDD, full-string
rem  and case-insensitive.  A Display description such as "Virtual Display",
rem  a friendly name or an instance id is never proof: GameViewer, MuMu and
rem  Parsec are Display nodes too.  nefcon exit code 0 alone is not proof
rem  either.  pnputil text is localized, so do not grep its labels: read the
rem  canonical DEVPKEY_Device_HardwareIds property printed by /properties.
rem  ADR-006：只认 HardwareIds 整值等于 Root\MttVDD 的 Display 设备节点，
rem  不看设备描述、实例 ID，也不把 nefcon 单独返回 0 当作成功。
rem  MINOR-01: ownership alone is not success.  The same device block must
rem  also report DEVPKEY_Device_DevNodeStatus with DN_STARTED (0x8) set and
rem  DN_HAS_PROBLEM (0x400) clear, and DEVPKEY_Device_ProblemCode 0.  A
rem  disabled node, a node with a problem, or an owned block without those
rem  properties is owned but unhealthy: exit code 5, with the reason logged.
rem  归属成立还不够：同一个设备块的 DevNodeStatus 必须带 DN_STARTED 且无
rem  DN_HAS_PROBLEM，ProblemCode 必须为 0，否则退出码 5 并在日志写明原因。
call timeout /t 2 /nobreak >nul 2>&1
set "OWNED="
set "HEALTHY="
set "PNPOWNED="
set "PNPHEALTHY="
set "PNPREADABLE="
set "PNPDIAG="
set "PNPHEALTHYINFO="
set "REGOWNED="
set "REGHEALTHY="
set "REGDIAG="
set "REGGOODNODE="
set "FAILSTATE="
if exist "%PNP%" del /q "%PNP%" >nul 2>&1
call pnputil /enum-devices /class Display /deviceids > "%PNP%" 2>&1
set "PNPRC=!ERRORLEVEL!"
call :Log "pnputil exit = !PNPRC!"
if exist "%PNP%" type "%PNP%" >>"%LOG%"
rem  Keep the compact /deviceids listing in the log.  Its section labels are
rem  localized and it also lists Compatible IDs, so use /properties for the
rem  decision: the DEVPKEY name is stable, and only values directly below
rem  DEVPKEY_Device_HardwareIds are accepted.
rem  /deviceids 只写日志；/properties 的 DEVPKEY 名不随界面语言变化，
rem  只有 DEVPKEY_Device_HardwareIds 下面整行等于 Root\MttVDD 才算数。
if exist "%PNP%" del /q "%PNP%" >nul 2>&1
call pnputil /enum-devices /class Display /properties > "%PNP%" 2>&1
set "PNPPROPRC=!ERRORLEVEL!"
call :Log "pnputil properties exit = !PNPPROPRC!"
call :CheckPnpHardwareIds
rem  A non-zero pnputil exit makes its output untrustworthy: discard a partial
rem  match (both ownership and node state) and go to the registry fallback.
if not "!PNPPROPRC!"=="0" (
    set "PNPOWNED="
    set "PNPHEALTHY="
    set "PNPREADABLE="
    set "PNPDIAG="
    set "PNPHEALTHYINFO="
)
rem  Fall back ONLY when pnputil is unavailable or gave no readable Display
rem  hardware-id list: missing /enum-devices, failed call, empty or
rem  unrecognized output.  A complete list that simply lacks our id is a
rem  negative answer and must not be overruled by a stale registry key.
rem  只有 pnputil 不可用、调用失败或输出为空/无法识别时才回退注册表；
rem  pnputil 已给出可读的设备列表时以它为准，没有我们的 ID 就是失败。
set "PNPNEGATIVE="
if "!PNPPROPRC!"=="0" if defined PNPREADABLE set "PNPNEGATIVE=1"
if not defined PNPOWNED (
    if defined PNPNEGATIVE (
        call :Log "pnputil listed Display devices but none has HardwareIds exactly %HWID% - registry fallback not used for a valid list"
    ) else (
        call :Log "pnputil did not provide a readable Display hardware id list (exit=!PNPPROPRC!) - checking registry HardwareID values"
        if exist "%PNP%" del /q "%PNP%" >nul 2>&1
        call reg query "HKLM\SYSTEM\CurrentControlSet\Enum\ROOT" /s /v HardwareID > "%PNP%" 2>&1
        set "REGQRYRC=!ERRORLEVEL!"
        call :Log "registry HardwareID query exit = !REGQRYRC!"
        call :CheckRegistryHardwareId
        if not "!REGQRYRC!"=="0" (
            rem  A failed query is not evidence either: drop whatever it printed.
            set "REGOWNED="
            set "REGHEALTHY="
            set "REGDIAG="
            set "REGGOODNODE="
            call :Log "registry HardwareID query failed - its output is not used"
        )
    )
)
if defined PNPOWNED (
    rem  Only now, after the exit code check, is pnputil output trustworthy
    rem  enough to print its verdict.  Lines parsed from a failed call are
    rem  never reported as a healthy node.
    call :Log "owned display device found: HardwareIds contains the exact value %HWID%"
    if defined PNPHEALTHYINFO call :Log "owned PnP node is healthy: !PNPHEALTHYINFO!"
    if defined PNPDIAG call :Log "owned PnP node is NOT healthy: !PNPDIAG!"
    set "OWNED=1"
)
if defined REGOWNED (
    call :Log "owned display device found in registry: HardwareID is exactly %HWID% and ClassGUID is the Display class"
    set "OWNED=1"
)
if defined PNPHEALTHY set "HEALTHY=1"
if defined REGHEALTHY set "HEALTHY=1"
rem  Success needs three proofs now: an owned Display node, a node state that
rem  says it is actually running, and nefcon exit 0.  The PnP path reads the
rem  runtime DevNodeStatus / ProblemCode; the registry fallback can only show
rem  that the node is enabled, and the log says exactly that.
if defined OWNED (
    if defined HEALTHY (
        if "!NEFRC!"=="0" (
            if defined PNPHEALTHY call :Log "owned PnP display node is started and healthy: DevNodeStatus and ProblemCode OK; nefcon exit code is 0"
            if not defined PNPHEALTHY call :Log "owned display node is enabled per registry ConfigFlags: the registry has no runtime started state; nefcon exit code is 0"
            set "RESULT=0"
        ) else (
            call :Log "ERROR: owned display device is healthy but nefcon install exit = !NEFRC! - install not successful"
            set "RESULT=5"
        )
    ) else (
        call :Log "ERROR: owned display device exists but is NOT started/healthy - install not successful"
        if defined PNPDIAG call :Log "  PnP node state: !PNPDIAG!"
        if defined REGDIAG call :Log "  registry node state: !REGDIAG!"
        if defined PNPDIAG set "FAILSTATE=!PNPDIAG!"
        if defined REGDIAG set "FAILSTATE=!REGDIAG!"
        set "RESULT=5"
    )
) else (
    call :Log "ERROR: no Display device with HardwareIds exactly %HWID% was found after install; nefcon exit = !NEFRC!"
    rem  RESULT stays 4: absence of our node is failure 4 even if nefcon said 0.
)

:Done
if "!RESULT!"=="0" (
    call :Log "=== VDD install (cmd fallback) done ==="
) else (
    call :Log "=== VDD install (cmd fallback) failed, code !RESULT! ==="
    if defined FAILSTATE echo ERROR: !FAILSTATE!
)
if exist "%PNP%" del /q "%PNP%" >nul 2>&1
echo Log: %LOG%
exit /b !RESULT!

rem --- helpers --------------------------------------------------------------
rem  Parse `pnputil /enum-devices /class Display /properties` one device block at a
rem  time.  pnputil output is localized, but the DEVPKEY_* names and the
rem  layout are not: block header lines start in column 1, property headings
rem  are indented 4 spaces and their values 8.  A block starts at its
rem  DEVPKEY_Device_HardwareIds heading and ends at the next non-indented line
rem  (or EOF), so state is only ever read from the same block that owns the id.
rem  Ownership: one HardwareIds value line, exactly Root\MttVDD (spaces and
rem  commas ignored as before).  Health: DEVPKEY_Device_DevNodeStatus with
rem  DN_STARTED set and DN_HAS_PROBLEM clear, plus ProblemCode 0.
rem  Sets: PNPOWNED, PNPHEALTHY, PNPREADABLE, PNPDIAG (first unhealthy node).
rem  逐块解析 /properties：归属看 HardwareIds 整值；健康看同一设备块的
rem  DevNodeStatus 与 ProblemCode。只在同块内取值，不跨设备借状态。
:CheckPnpHardwareIds
set "PNPOWNED="
set "PNPHEALTHY="
set "PNPREADABLE="
set "PNPDIAG="
set "INPROPS=0"
set "CURPROP="
set "B_HWIDS=0"
set "B_DN="
set "B_PROB="
set "B_INST="
set "B_STATUS="
for /f "usebackq eol=| delims=" %%L in ("%PNP%") do (
    set "LINE=%%L"
    call :PnpFeedLine
)
call :PnpFinishBlock
exit /b 0

:PnpFeedLine
if not defined LINE exit /b 0
if not "!LINE:~0,1!"==" " (
    rem  A non-indented line closes the properties of the previous block and
    rem  starts the header of the next one.  The Status label is captured for
    rem  the log only; the decision uses the canonical DEVPKEY values.
    if "!INPROPS!"=="1" call :PnpFinishBlock
    if /i "!LINE:~0,7!"=="Status:" for /f "tokens=*" %%S in ("!LINE:~7!") do set "B_STATUS=%%S"
    exit /b 0
)
set "T=!LINE!"
for /l %%I in (1,1,16) do if "!T:~0,1!"==" " set "T=!T:~1!"
if not defined T exit /b 0
if /i "!T:~0,8!"=="DEVPKEY_" (
    set "INPROPS=1"
    set "CURPROP=OTHER"
    if /i "!T:~0,26!"=="DEVPKEY_Device_HardwareIds" if "!T:~26,1!"==" " set "CURPROP=HWIDS"
    if /i "!T:~0,28!"=="DEVPKEY_Device_DevNodeStatus" if "!T:~28,1!"==" " set "CURPROP=DEVNODE"
    if /i "!T:~0,26!"=="DEVPKEY_Device_ProblemCode" if "!T:~26,1!"==" " set "CURPROP=PROBLEM"
    if /i "!T:~0,25!"=="DEVPKEY_Device_InstanceId" if "!T:~25,1!"==" " set "CURPROP=INSTANCE"
    if "!CURPROP!"=="HWIDS" set "PNPREADABLE=1"
    exit /b 0
)
if "!T:~0,1!"=="{" (
    rem  Some properties are printed by GUID instead of a DEVPKEY name.
    set "INPROPS=1"
    set "CURPROP=OTHER"
    exit /b 0
)
if not "!INPROPS!"=="1" exit /b 0
if "!CURPROP!"=="HWIDS" (
    set "VALUE=!T: =!"
    set "VALUE=!VALUE:,=!"
    if /i "!VALUE!"=="%HWID%" set "B_HWIDS=1"
    exit /b 0
)
if "!CURPROP!"=="DEVNODE" for /f "tokens=1" %%V in ("!T!") do set "B_DN=%%V"
if "!CURPROP!"=="PROBLEM" for /f "tokens=1" %%V in ("!T!") do set "B_PROB=%%V"
if "!CURPROP!"=="INSTANCE" set "B_INST=!T!"
exit /b 0

:PnpFinishBlock
if not "!INPROPS!"=="1" exit /b 0
if not "!B_HWIDS!"=="1" goto :PnpBlockReset
set "PNPOWNED=1"
set "NODEID=!B_INST!"
if not defined NODEID set "NODEID=unknown instance"
set "WHY="
if not defined B_DN set "WHY=DEVPKEY_Device_DevNodeStatus was not printed for this node"
if not defined B_PROB if defined WHY set "WHY=!WHY!; "
if not defined B_PROB set "WHY=!WHY!DEVPKEY_Device_ProblemCode was not printed for this node"
if defined WHY goto :PnpBlockDiag
set "DNVAL="
set "PCVAL="
if /i "!B_DN:~0,2!"=="0x" set /a "DNVAL=!B_DN!" 2>nul
if /i "!B_PROB:~0,2!"=="0x" set /a "PCVAL=!B_PROB!" 2>nul
if not defined DNVAL set "WHY=DEVPKEY_Device_DevNodeStatus is not a hex number: !B_DN!"
if not defined PCVAL if not defined WHY set "WHY=DEVPKEY_Device_ProblemCode is not a hex number: !B_PROB!"
if defined WHY goto :PnpBlockDiag
set "DNSTART="
set "DNPROBLEM="
set /a "DNSTART=DNVAL & 0x8"
set /a "DNPROBLEM=DNVAL & 0x400"
if not "!DNSTART!"=="0" if "!DNPROBLEM!"=="0" if "!PCVAL!"=="0" goto :PnpBlockHealthy
set "WHY=DevNodeStatus=!B_DN! ProblemCode=!B_PROB!"
if "!DNSTART!"=="0" set "WHY=!WHY!; DN_STARTED is not set"
if not "!DNPROBLEM!"=="0" set "WHY=!WHY!; DN_HAS_PROBLEM is set"
if not "!PCVAL!"=="0" set "WHY=!WHY!; problem code !PCVAL!"
if defined B_STATUS set "WHY=!WHY!; Status label !B_STATUS!"
goto :PnpBlockDiag

:PnpBlockHealthy
set "PNPHEALTHY=1"
if not defined PNPHEALTHYINFO set "PNPHEALTHYINFO=instance !NODEID!, DevNodeStatus !B_DN!, ProblemCode !B_PROB!"
goto :PnpBlockReset

:PnpBlockDiag
if not defined PNPDIAG set "PNPDIAG=instance !NODEID! is owned but not started/healthy: !WHY!"
goto :PnpBlockReset

:PnpBlockReset
set "INPROPS=0"
set "CURPROP="
set "B_HWIDS=0"
set "B_DN="
set "B_PROB="
set "B_INST="
set "B_STATUS="
exit /b 0

rem  Fallback for systems without pnputil /enum-devices: `reg query ... /s /v
rem  HardwareID` prints each devnode key followed by its HardwareID value.
rem  A node counts only if the whole value is exactly Root\MttVDD AND its
rem  ClassGUID is the Display class GUID (never a similar id or another class).
rem  The registry has no runtime Started bit, so the state check here is
rem  ConfigFlags: 0 = enabled; a missing value or any other value = not
rem  healthy (disabled nodes carry CONFIGFLAG_DISABLED 0x1).  This fallback
rem  can therefore only prove enabled, not started - and the log says so.
rem  注册表回退同样要求 HardwareID 整值精确匹配且 ClassGUID 属于 Display 类。
rem  注册表没有运行时 Started 位，只能看 ConfigFlags：0 为 enabled，其余
rem  或缺失都算不健康（禁用节点带 CONFIGFLAG_DISABLED 0x1）。
:CheckRegistryHardwareId
set "REGOWNED="
set "REGHEALTHY="
set "REGDIAG="
set "REGGOODNODE="
set "CURKEY="
for /f "usebackq eol=| tokens=*" %%L in ("%PNP%") do (
    set "LINE=%%L"
    if /i "!LINE:~0,5!"=="HKEY_" (
        set "CURKEY=!LINE!"
    ) else (
        for /f "tokens=1,2* delims= " %%A in ("!LINE!") do (
            if /i "%%A"=="HardwareID" if /i "%%B"=="REG_MULTI_SZ" if /i "%%C"=="!HWID!" call :CheckRootKeyIsDisplay "!CURKEY!"
        )
    )
)
exit /b 0

:CheckRootKeyIsDisplay
set "KEYGUID="
for /f "tokens=1,2* delims= " %%A in ('reg query "%~1" /v ClassGUID 2^>nul') do (
    if /i "%%A"=="ClassGUID" if /i "%%B"=="REG_SZ" set "KEYGUID=%%C"
)
if /i not "!KEYGUID!"=="{%CLASSGUID%}" exit /b 0
set "REGOWNED=1"
call :CheckRegistryNodeEnabled "%~1"
exit /b 0

:CheckRegistryNodeEnabled
set "NODEKEY=%~1"
set "KEYCF="
for /f "tokens=1,2* delims= " %%A in ('reg query "%~1" /v ConfigFlags 2^>nul') do (
    if /i "%%A"=="ConfigFlags" if /i "%%B"=="REG_DWORD" set "KEYCF=%%C"
)
if not defined KEYCF (
    if not defined REGDIAG set "REGDIAG=registry node !NODEKEY! has no readable ConfigFlags value - enabled state cannot be confirmed"
    exit /b 0
)
set "CFVAL="
if /i "!KEYCF:~0,2!"=="0x" set /a "CFVAL=!KEYCF!" 2>nul
if not defined CFVAL (
    if not defined REGDIAG set "REGDIAG=registry node !NODEKEY! has an unreadable ConfigFlags value: !KEYCF!"
    exit /b 0
)
if "!CFVAL!"=="0" (
    set "REGHEALTHY=1"
    if not defined REGGOODNODE set "REGGOODNODE=!NODEKEY!"
) else (
    if not defined REGDIAG set "REGDIAG=registry node !NODEKEY! is disabled: ConfigFlags=!KEYCF!"
)
exit /b 0

:Log
set "LINE=%~1"
>>"%LOG%" echo(!LINE!
exit /b 0
