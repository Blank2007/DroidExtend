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
rem      appeared, and only report success when nefcon also exited 0
rem
rem  Usage (the GUI passes all four):
rem    vdd_install_cmd.bat [Src] [Nef] [Dest] [Log]
rem  Exit codes: 0 ok, 2 not elevated, 3 driver package incomplete,
rem              4 no Display device with HardwareIds exactly Root\MttVDD,
rem              5 settings missing or nefcon install failed.
rem ============================================================================
setlocal EnableExtensions EnableDelayedExpansion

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
    certutil -addstore -f TrustedPublisher "%CAT%" >>"%LOG%" 2>&1
    call :Log "certutil catalog exit = !ERRORLEVEL!"
) else (
    call :Log "WARNING: no catalog at %CAT% - the driver may be refused"
)
if exist "%SIGNER%" (
    certutil -addstore -f TrustedPublisher "%SIGNER%" >>"%LOG%" 2>&1
    call :Log "certutil signer exit = !ERRORLEVEL!"
) else (
    call :Log "WARNING: no signer certificate found (looked next to this script, in %DEST% and in %SRC%)"
)

rem --- 6. remove any stale node, then install ----------------------------
"%NEF%" --remove-device-node --hardware-id "%HWID%" --class-guid "%CLASSGUID%" >>"%LOG%" 2>&1
call :Log "nefcon remove-device-node exit = !ERRORLEVEL!"
timeout /t 1 /nobreak >nul 2>&1
"%NEF%" install "%INF%" "%HWID%" >>"%LOG%" 2>&1
set "NEFRC=!ERRORLEVEL!"
call :Log "nefcon install exit = !NEFRC!"

rem --- 7. did OUR device actually appear? ---------------------------------
rem  ADR-006: ownership is the PnP HardwareIds value Root\MttVDD, full-string
rem  and case-insensitive.  A Display description such as "Virtual Display",
rem  a friendly name or an instance id is never proof: GameViewer, MuMu and
rem  Parsec are Display nodes too.  nefcon exit code 0 alone is not proof
rem  either.  pnputil text is localized, so do not grep its labels: read the
rem  canonical DEVPKEY_Device_HardwareIds property printed by /properties.
rem  ADR-006：只认 HardwareIds 整值等于 Root\MttVDD 的 Display 设备节点，
rem  不看设备描述、实例 ID，也不把 nefcon 单独返回 0 当作成功。
timeout /t 2 /nobreak >nul 2>&1
set "OWNED="
set "PNPOWNED="
set "REGOWNED="
if exist "%PNP%" del /q "%PNP%" >nul 2>&1
pnputil /enum-devices /class Display /deviceids > "%PNP%" 2>&1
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
pnputil /enum-devices /class Display /properties > "%PNP%" 2>&1
set "PNPPROPRC=!ERRORLEVEL!"
call :Log "pnputil properties exit = !PNPPROPRC!"
call :CheckPnpHardwareIds
rem  A non-zero pnputil exit makes its output untrustworthy: discard a partial
rem  match and go to the registry fallback below.
if not "!PNPPROPRC!"=="0" set "PNPOWNED="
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
        reg query "HKLM\SYSTEM\CurrentControlSet\Enum\ROOT" /s /v HardwareID > "%PNP%" 2>&1
        set "REGQRYRC=!ERRORLEVEL!"
        call :Log "registry HardwareID query exit = !REGQRYRC!"
        call :CheckRegistryHardwareId
    )
)
if defined PNPOWNED (
    call :Log "owned display device found: HardwareIds contains the exact value %HWID%"
    set "OWNED=1"
)
if defined REGOWNED (
    call :Log "owned display device found in registry: HardwareID is exactly %HWID% and ClassGUID is the Display class"
    set "OWNED=1"
)
rem  Success needs both proofs: an owned Display node AND nefcon exit 0.
if defined OWNED (
    if "!NEFRC!"=="0" (
        call :Log "owned display device confirmed and nefcon exit code is 0"
        set "RESULT=0"
    ) else (
        call :Log "ERROR: owned display device is present but nefcon install exit = !NEFRC! - install not successful"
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
)
if exist "%PNP%" del /q "%PNP%" >nul 2>&1
echo Log: %LOG%
exit /b !RESULT!

rem --- helpers --------------------------------------------------------------
rem  Parse `pnputil /enum-devices /class Display /properties`.  Only an exact
rem  value directly below the canonical DEVPKEY_Device_HardwareIds heading
rem  proves ownership; DEVPKEY_Device_MatchingDeviceId and other properties
rem  may also mention Root\MttVDD and must not count.  Sets PNPOWNED=1.
rem  解析 /properties：只认 DEVPKEY_Device_HardwareIds 属性下的整行精确值。
:CheckPnpHardwareIds
set "PNPOWNED="
set "PNPREADABLE="
set "INHWIDS="
for /f "usebackq eol=| tokens=*" %%L in ("%PNP%") do (
    set "LINE=%%L"
    if /i "!LINE:~0,26!"=="DEVPKEY_Device_HardwareIds" (
        set "PNPREADABLE=1"
        set "INHWIDS=1"
    ) else (
        if "!INHWIDS!"=="1" (
            set "VALUE=!LINE: =!"
            set "VALUE=!VALUE:,=!"
            if /i "!VALUE!"=="%HWID%" set "PNPOWNED=1"
            if /i "!LINE:~0,8!"=="DEVPKEY_" set "INHWIDS=0"
            if "!LINE:~0,1!"=="{" set "INHWIDS=0"
        )
    )
)
exit /b 0

rem  Fallback for systems without pnputil /enum-devices: `reg query ... /s /v
rem  HardwareID` prints each devnode key followed by its HardwareID value.
rem  A node counts only if the whole value is exactly Root\MttVDD AND its
rem  ClassGUID is the Display class GUID (never a similar id or another class).
rem  注册表回退同样要求 HardwareID 整值精确匹配且 ClassGUID 属于 Display 类。
:CheckRegistryHardwareId
set "REGOWNED="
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
if /i "!KEYGUID!"=="{%CLASSGUID%}" set "REGOWNED=1"
exit /b 0

:Log
set "LINE=%~1"
>>"%LOG%" echo(!LINE!
exit /b 0
