param(
    [string]$Repo = 'D:\dsh projects\droid-extend',
    [string]$Work = 'D:\dx_bench_runs\real10',
    [string]$Seed = (Join-Path $Repo 'docs\bench\stage10\seed-mirror.json'),
    [string]$InstanceSuffix = 'real10',
    [string]$Version = '3.3.2'
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Web.Extensions | Out-Null
. (Join-Path $Repo 'tools\bench\engine-ctl.ps1')

$result = [ordered]@{
    timestamp = (Get-Date).ToString('s')
    scenario = 'real-device'
    steps = [ordered]@{}
    ok = $true
    failure = $null
    alive_after = @()
}
$script:conn = $null
$script:uiProc = $null
$script:enginePid = 0
$script:killIds = @()

function Write-Step([string]$name, $data) {
    $result.steps[$name] = $data
    Write-Host ('=== ' + $name + ' ===')
    if ($null -ne $data) { Write-Host ($data | ConvertTo-Json -Depth 8 -Compress) }
}
function Read-SharedText([string]$path) {
    if (-not (Test-Path -LiteralPath $path)) { return '' }
    $fs = [IO.File]::Open($path, 'Open', 'Read', 'ReadWrite')
    try {
        $sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8)
        $t = $sr.ReadToEnd()
        $sr.Close()
    } finally { $fs.Close() }
    return $t
}
function Wait-For([scriptblock]$cond, [int]$seconds, [string]$what) {
    $deadline = (Get-Date).AddSeconds($seconds)
    $lastErr = ''
    while ((Get-Date) -lt $deadline) {
        try {
            $v = & $cond
            if ($v) { return $v }
        } catch { $lastErr = $_.Exception.Message }
        Start-Sleep -Milliseconds 250
    }
    throw ('timeout waiting for ' + $what + ' (' + $lastErr + ')')
}
function Get-TreeIds([int]$rootPid) {
    $all = @(Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId)
    $ids = New-Object System.Collections.Generic.List[int]
    if ($all | Where-Object { [int]$_.ProcessId -eq $rootPid }) { $ids.Add($rootPid) }
    $added = $true
    while ($added) {
        $added = $false
        foreach ($p in $all) {
            $ppid = [int]$p.ParentProcessId
            $pid2 = [int]$p.ProcessId
            if ($ids.Contains($ppid) -and -not $ids.Contains($pid2)) {
                $ids.Add($pid2)
                $added = $true
            }
        }
    }
    return $ids.ToArray()
}
function Stop-Tree([int]$rootPid) {
    if ($rootPid -le 0) { return }
    $ids = @(Get-TreeIds $rootPid)
    [array]::Reverse($ids)
    foreach ($id in $ids) {
        try { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue } catch { }
    }
}
function Get-UiSnap {
    return (Invoke-EngineRpc -Conn $script:conn -Method 'ui_snapshot' -TimeoutMs 4000).data.value
}
function Get-EngStatus {
    return (Invoke-EngineRpc -Conn $script:conn -Method 'engine_status' -TimeoutMs 4000).data
}

$run = Join-Path $Work 'run'
$dataDir = Join-Path $run 'data'
$runResult = Join-Path $Work 'real-device-result.json'

try {
    $adbExe = Join-Path $Repo 'tools\platform-tools\adb.exe'
    $adbText = (& $adbExe devices -l 2>&1 | Out-String)
    Write-Step 'preflight' @{ adb = $adbText.Trim(); elevated = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator); repo_head = (& 'D:\dsh projects\.tools\git\cmd\git.exe' -C $Repo log --oneline -1) }
    if ($adbText -notmatch 'd1de99c4\s+device') { throw 'expected device d1de99c4 is not listed as device' }

    if (Test-Path -LiteralPath $run) { Remove-Item -LiteralPath $run -Recurse -Force }
    New-Item -ItemType Directory -Path $run, (Join-Path $run 'tools\native'), $dataDir -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $Repo ("dist\dx-app-{0}.exe" -f $Version)) -Destination (Join-Path $run ("dx-app-{0}.exe" -f $Version)) -Force
    Copy-Item -LiteralPath (Join-Path $Repo ("dist\dx-engine-{0}.exe" -f $Version)) -Destination (Join-Path $run 'DroidExtend.Engine.exe') -Force
    Copy-Item -LiteralPath (Join-Path $Repo 'tools\native\DroidCapture.exe') -Destination (Join-Path $run 'tools\native\DroidCapture.exe') -Force
    & cmd.exe /c mklink /J (Join-Path $run 'tools\platform-tools') (Join-Path $Repo 'tools\platform-tools') | Out-Null
    & cmd.exe /c mklink /J (Join-Path $run 'tools\ffmpeg') (Join-Path $Repo 'tools\ffmpeg') | Out-Null
    Copy-Item -LiteralPath $Seed -Destination (Join-Path $dataDir 'settings.json') -Force

    $env:DX_INSTANCE_SUFFIX = $InstanceSuffix
    $uiExe = Join-Path $run ("dx-app-{0}.exe" -f $Version)
    $uiArgs = 'gui --no-elevate --stream --data-dir "{0}"' -f $dataDir
    $launchAt = Get-Date
    $script:uiProc = Start-Process -FilePath $uiExe -ArgumentList $uiArgs -WorkingDirectory $run -PassThru
    Write-Host ('launched ui pid=' + $script:uiProc.Id + ' at ' + $launchAt.ToString('HH:mm:ss.fff'))

    $deadline = (Get-Date).AddSeconds(90)
    while (-not $script:conn) {
        if ((Get-Date) -gt $deadline) { throw 'engine pipe did not become reachable' }
        try {
            $script:conn = Connect-EnginePipe -Suffix $InstanceSuffix -TimeoutMs 700 -ClientName 'dx-real-test' -ClientVersion $Version
        } catch {
            Start-Sleep -Milliseconds 300
        }
    }
    $snap = Wait-For { $s = Get-UiSnap; if ($s.streaming) { return $s } } 90 'streaming state'
    $streamMs = [int]((Get-Date) - $launchAt).TotalMilliseconds
    $st = Get-EngStatus
    $script:enginePid = [int]$st.info.pid
    $script:killIds = @($script:uiProc.Id, $script:enginePid)
    $logPath = Join-Path $dataDir 'DroidExtend.log'
    $logText = Read-SharedText $logPath
    $startedLine = ($logText -split "`n" | Where-Object { $_ -match '\u6295\u5c4f\u5df2\u5f00\u59cb' } | Select-Object -Last 1)
    Write-Step 'initial_stream' @{
        ui_pid = $script:uiProc.Id; engine_pid = $script:enginePid; engine_version = $st.info.version
        lifecycle = $st.lifecycle; session_running = $st.session_running; stream_ms = $streamMs
        device = $snap.device; stat = $snap.stat; streaming = $snap.streaming; dot = $snap.dot
        summary = $snap.summary; metrics = $snap.metrics; gpu = $snap.gpu; display = $snap.display
        mouse = $snap.mouse; form = $snap.form; engine_block = $snap.engine
        log_started_line = $startedLine
    }

    # ---- stop ----
    $t0 = Get-Date
    $rStop = Invoke-EngineUiAct -Conn $script:conn -Name 'stop' -TimeoutMs 15000
    $snapStop = Wait-For { $s = Get-UiSnap; if (-not $s.streaming) { return $s } } 30 'stopped state'
    $stStop = Get-EngStatus
    Write-Step 'stop' @{ stop_ms = [int]((Get-Date) - $t0).TotalMilliseconds; act = $rStop; stat = $snapStop.stat; streaming = $snapStop.streaming; session_running = $stStop.session_running; dot = $snapStop.dot }

    # ---- linkspeed (real phone) ----
    $beforeLen = (Read-SharedText $logPath).Length
    $t0 = Get-Date
    $rLink = Invoke-EngineUiAct -Conn $script:conn -Name 'linkspeed' -TimeoutMs 15000
    $new = Wait-For {
        $txt = Read-SharedText $logPath
        $chunk = if ($txt.Length -gt $beforeLen) { $txt.Substring($beforeLen) } else { '' }
        if ($chunk -match '(\u94fe\u8def [0-9.]+ Mbps)|(\u94fe\u8def\u6d4b\u901f\u5931\u8d25)|(\u6ca1\u6709\u53ef\u7528\u7684\u5b89\u535c\u8bbe\u5907)') { return $chunk }
    } 45 'linkspeed result'
    $linkMs = [int]((Get-Date) - $t0).TotalMilliseconds
    $linkLines = @($new -split "`n" | Where-Object { $_.Trim().Length -gt 0 })
    $settingsAfterLink = (Invoke-EngineRpc -Conn $script:conn -Method 'settings_get' -TimeoutMs 4000).data
    Write-Step 'linkspeed' @{ act = $rLink; elapsed_ms = $linkMs; lines = $linkLines; settings_after = $settingsAfterLink }

    # ---- diagnose ----
    $beforeLen = (Read-SharedText $logPath).Length
    $t0 = Get-Date
    $rDiag = Invoke-EngineUiAct -Conn $script:conn -Name 'diagnose' -TimeoutMs 15000
    $new = Wait-For {
        $txt = Read-SharedText $logPath
        $chunk = if ($txt.Length -gt $beforeLen) { $txt.Substring($beforeLen) } else { '' }
        if ($chunk -match '\u8bca\u65ad\u7ed3\u675f') { return $chunk }
    } 45 'diagnose end'
    $diagMs = [int]((Get-Date) - $t0).TotalMilliseconds
    $diagLines = @($new -split "`n" | Where-Object { $_.Trim().Length -gt 0 })
    Write-Step 'diagnose' @{ act = $rDiag; elapsed_ms = $diagMs; lines = $diagLines }

    # ---- cursor check ----
    $beforeLen = (Read-SharedText $logPath).Length
    $t0 = Get-Date
    $rCursor = Invoke-EngineUiAct -Conn $script:conn -Name 'cursorCheck' -TimeoutMs 15000
    $new = Wait-For {
        $txt = Read-SharedText $logPath
        $chunk = if ($txt.Length -gt $beforeLen) { $txt.Substring($beforeLen) } else { '' }
        if ($chunk -match '(\u68c0\u6d4b\u7ed3\u675f)|(\u62a5\u544a\u6ca1\u5199\u51fa\u6765)') { return $chunk }
    } 45 'cursor check end'
    $cursorMs = [int]((Get-Date) - $t0).TotalMilliseconds
    $cursorLines = @($new -split "`n" | Where-Object { $_.Trim().Length -gt 0 })
    $zips = @(Get-ChildItem -LiteralPath $dataDir -Recurse -Filter '*.zip' -ErrorAction SilentlyContinue | Select-Object FullName, Length, LastWriteTime)
    Write-Step 'cursor_check' @{ act = $rCursor; elapsed_ms = $cursorMs; lines = $cursorLines; reports = $zips }

    # ---- restart streaming ----
    $beforeLen = (Read-SharedText $logPath).Length
    $t0 = Get-Date
    $rStart = Invoke-EngineUiAct -Conn $script:conn -Name 'start' -TimeoutMs 15000
    $snap2 = Wait-For { $s = Get-UiSnap; if ($s.streaming) { return $s } } 45 'restart streaming'
    $restartMs = [int]((Get-Date) - $t0).TotalMilliseconds
    $st2 = Get-EngStatus
    $logText2 = Read-SharedText $logPath
    $chunk2 = if ($logText2.Length -gt $beforeLen) { $logText2.Substring($beforeLen) } else { '' }
    $started2 = @($chunk2 -split "`n" | Where-Object { $_ -match '\u6295\u5c4f\u5df2\u5f00\u59cb' })
    Write-Step 'restart_stream' @{ act = $rStart; restart_ms = $restartMs; session_running = $st2.session_running; streaming = $snap2.streaming; device = $snap2.device; metrics = $snap2.metrics; log_started = $started2 }

    # ---- stop + graceful quit via window close (seed close_action=quit) ----
    $rStop2 = Invoke-EngineUiAct -Conn $script:conn -Name 'stop' -TimeoutMs 15000
    $null = Wait-For { $s = Get-UiSnap; if (-not $s.streaming) { return $s } } 30 'stopped state 2'
    $quitAt = Get-Date
    $uiProcRef = Get-Process -Id $script:uiProc.Id -ErrorAction SilentlyContinue
    $closeRequested = if ($uiProcRef) { $uiProcRef.CloseMainWindow() } else { $false }
    $uiExited = Wait-For { if ($script:uiProc.HasExited) { return $true } } 15 'ui process exit'
    Close-EnginePipe $script:conn
    $script:conn = $null
    $engExited = Wait-For { if (-not (Get-Process -Id $script:enginePid -ErrorAction SilentlyContinue)) { return $true } } 20 'engine process exit'
    Write-Step 'quit' @{ close_requested = $closeRequested; ui_exited = $uiExited; engine_exited = $engExited; quit_ms = [int]((Get-Date) - $quitAt).TotalMilliseconds }
}
catch {
    $result.ok = $false
    $result.failure = $_.Exception.Message
    Write-Host ('FAILED: ' + $_.Exception.Message)
    Write-Host ($_.ScriptStackTrace)
}
finally {
    try { if ($script:conn) { Close-EnginePipe $script:conn } } catch { }
    foreach ($id in $script:killIds) { Stop-Tree $id }
    if ($script:uiProc) { Stop-Tree $script:uiProc.Id }
    Start-Sleep -Milliseconds 500
    $alive = @()
    foreach ($id in $script:killIds) {
        if ($id -gt 0 -and (Get-Process -Id $id -ErrorAction SilentlyContinue)) { $alive += $id }
    }
    $result.alive_after = $alive
    ($result | ConvertTo-Json -Depth 12) | Set-Content -LiteralPath $runResult -Encoding UTF8
    Write-Host ('result written: ' + $runResult)
}
if (-not $result.ok) { exit 1 }
exit 0
