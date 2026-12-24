<#
DroidExtend dual-process split, phase 9: resource & performance re-test orchestrator.

Runs the same tools/bench/bench.ps1 script that produced the phase 0 baseline
(docs/bench/stage20) against the split UI + Engine build, for the five scenarios
the task asks for, and stores the raw results under docs/bench/stage9/:

  idle        fresh launch, seed-idle.json (no auto stream), 2 x 5 s samples
  connected   fresh launch, seed-connected.json, waits until the Engine's device
              probe reports a ready phone and nothing is streaming
  streaming   fresh launch with `--stream`, seed-streaming.json (1080p60
              h264_nvenc), waits for the "projection started" log marker,
              2 x 5 s samples
  highfps     fresh launch with `--stream`, seed-highfps.json (2560x1700@120
              hevc_nvenc), waits for the log marker, 2 x 5 s samples
  highfps-warm  launch with seed-highfps.json + `--stream`, stop, start again on
              the same instance (warm WebView2 profile), attached 2 x 5 s
              sample: the like-for-like counterpart of the stage20 streaming
              baseline (attached, warm profile)
  connectloop fresh launch, seed-connectloop.json, then drives start/stop over
              the real Engine pipe (engine-ctl.ps1) for N cycles; one sample while
              streaming and one after each stop, plus a leak delta first -> last
  lifecycle   Engine crash -> UI respawns the Engine and resumes projection; UI
              restart -> the Engine survives and the new UI takes over; abrupt
              pipe disconnect -> the Engine keeps serving; last UI exit with no
              session -> the Engine exits on its own

Every bench run writes env.json / samples.json / summary.json outside the
repository (WorkDir, default <repo parent>\dx_bench_runs\stage9_<stamp>); the
orchestrator copies those JSON files into <OutDir>\<scenario>\ and writes a
machine-readable compare.json that pairs the phase 0 baseline with this run.
Before the scenarios it runs Initialize-AdbServer: if no adb server answers on
tcp:5037 it starts `adb nodaemon server` detached (via WMI), because on this
host `adb start-server` fails with "cannot open <temp>\adb.log: Permission
denied" for the detached daemon. bench.ps1 -WaitConnected / -WaitStreaming
throw when the expected state is not reached, so a scenario cannot silently
record idle numbers as a connected/streaming sample.

PowerShell 5.1+, ASCII-only source (PS 5.1 reads BOM-less files as ANSI).
Usage (from anywhere):
  powershell -ExecutionPolicy Bypass -File tools\bench\stage9-run.ps1
  powershell -ExecutionPolicy Bypass -File tools\bench\stage9-run.ps1 -Scenarios idle,streaming
#>
[CmdletBinding()]
param(
    [string]$OutDir = '',
    [string]$WorkDir = '',
    [string]$SeedDir = '',
    [string[]]$Scenarios = @('idle', 'connected', 'streaming', 'highfps', 'highfps-warm', 'connectloop', 'lifecycle'),
    [int]$Samples = 2,
    [int]$SampleSeconds = 5,
    [int]$IntervalMs = 1000,
    [int]$ConnectLoopCycles = 5,
    [int]$ConnectLoopSampleSeconds = 3,
    [int]$StreamTimeoutSeconds = 60,
    [int]$ConnectedTimeoutSeconds = 30,
    [int]$StartTimeoutSeconds = 45,
    [int]$BenchTimeoutSeconds = 600,
    [int]$AdbWaitSeconds = 60
)

$ErrorActionPreference = 'Stop'
# powershell.exe -File passes "-Scenarios idle,streaming" as one string; accept both forms.
$Scenarios = @($Scenarios | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ -ne '' })
if ($Scenarios.Count -eq 0) { throw 'no scenarios selected' }
$Stamp = Get-Date -Format 'yyyyMMdd_HHmmss'
$RepoRoot = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
if (-not (Test-Path (Join-Path $RepoRoot 'rust\Cargo.toml'))) { throw "Cannot locate repository root from $PSScriptRoot" }
if ($OutDir -eq '') { $OutDir = Join-Path $RepoRoot 'docs\bench\stage9' }
$OutFull = [System.IO.Path]::GetFullPath($OutDir)
if ($WorkDir -eq '') { $WorkDir = Join-Path (Split-Path $RepoRoot -Parent) ("dx_bench_runs\stage9_" + $Stamp) }
$WorkFull = [System.IO.Path]::GetFullPath($WorkDir)
$RootPrefix = [System.IO.Path]::GetFullPath($RepoRoot).TrimEnd('\') + '\'
if ($WorkFull.StartsWith($RootPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "WorkDir must be outside the repository: $WorkFull"
}
if (-not $OutFull.StartsWith($RootPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "OutDir must be inside the repository: $OutFull"
}
if ($SeedDir -eq '') { $SeedDir = Join-Path $RepoRoot 'docs\bench\stage9' }
$SeedFull = [System.IO.Path]::GetFullPath($SeedDir)
if (-not (Test-Path -LiteralPath $SeedFull)) { throw "SeedDir not found: $SeedFull" }

$BenchScript = Join-Path $PSScriptRoot 'bench.ps1'
if (-not (Test-Path -LiteralPath $BenchScript)) { throw "bench.ps1 not found: $BenchScript" }
. (Join-Path $PSScriptRoot 'engine-ctl.ps1')

New-Item -ItemType Directory -Path $WorkFull -Force | Out-Null
New-Item -ItemType Directory -Path $OutFull -Force | Out-Null
$LogDir = Join-Path $WorkFull 'logs'
New-Item -ItemType Directory -Path $LogDir -Force | Out-Null

function Write-Step([string]$Text) {
    # Host output: Write-Output would be captured by the caller's assignment.
    Write-Host ("[stage9 {0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $Text)
}

function ConvertTo-ArgText([string]$Value) {
    if ($Value -match '[\s"]') { return '"' + ($Value -replace '"', '\"') + '"' }
    return $Value
}

function Invoke-AdbDevicesText([string]$Adb) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Adb
    $psi.Arguments = 'devices'
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    $text = $p.StandardOutput.ReadToEnd()
    $null = $p.StandardError.ReadToEnd()
    $p.WaitForExit(15000) | Out-Null
    return $text
}

function Initialize-AdbServer {
    # Preflight: every scenario except `idle` needs a ready phone, which needs a
    # running adb server. On this host `adb start-server` fails with
    # "cannot open <temp>\adb.log: Permission denied" (the detached daemon cannot
    # create its log file), so fall back to running the server in the foreground
    # (`adb nodaemon server`) through WMI, so it outlives this script. The app
    # itself never calls `adb kill-server`, so the server stays up for the run.
    $adb = Join-Path $RepoRoot 'tools\platform-tools\adb.exe'
    if (-not (Test-Path -LiteralPath $adb)) { throw "adb not found: $adb" }
    $readyPattern = '(?m)^\S+\s+device(\s|$)'
    $listening = @(Get-NetTCPConnection -LocalPort 5037 -State Listen -ErrorAction SilentlyContinue).Count -gt 0
    if ($listening) {
        if ((Invoke-AdbDevicesText $adb) -match $readyPattern) { return }
    } else {
        Write-Step 'adb: no server on tcp:5037; starting adb server (nodaemon, detached) ...'
        $cmd = '"' + $adb + '" nodaemon server'
        $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd }
        if ($r.ReturnValue -ne 0) { throw "failed to start adb server via WMI (return $($r.ReturnValue))" }
    }
    $deadline = (Get-Date).AddSeconds($AdbWaitSeconds)
    $out = ''
    while ((Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 500
        $out = Invoke-AdbDevicesText $adb
        if ($out -match $readyPattern) { return }
    }
    throw "no adb device in 'device' state within ${AdbWaitSeconds}s (adb devices: $out)"
}

function Invoke-Bench {
    param([string[]]$BenchArgs, [string]$OutPath, [string]$LogName)
    New-Item -ItemType Directory -Path $OutPath -Force | Out-Null
    $log = Join-Path $LogDir ($LogName + '.log')
    $errLog = Join-Path $LogDir ($LogName + '.err.log')
    $full = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $BenchScript) + $BenchArgs
    $argText = ($full | ForEach-Object { ConvertTo-ArgText $_ }) -join ' '
    # Start-Process with redirection hands the child a file handle for stdout, not
    # our pipe. A -KeepRunning launch leaves the GUI grandchild holding that file
    # handle, so wait only for bench.ps1 itself (HasExited), never for EOF on the
    # output. (PowerShell's `*>` operator reads through a pipe and hangs instead.)
    $proc = Start-Process -FilePath 'powershell.exe' -ArgumentList $argText -WindowStyle Hidden -RedirectStandardOutput $log -RedirectStandardError $errLog -PassThru
    # PowerShell 5.1 quirk: without caching the handle, ExitCode is empty after exit.
    $null = $proc.Handle
    $deadline = (Get-Date).AddSeconds($BenchTimeoutSeconds)
    while (-not $proc.HasExited) {
        if ((Get-Date) -gt $deadline) {
            try { $proc.Kill() } catch { }
            throw "bench.ps1 timed out after ${BenchTimeoutSeconds}s for $LogName (log: $log)"
        }
        Start-Sleep -Milliseconds 200
    }
    $code = $proc.ExitCode
    $sumPath = Join-Path $OutPath 'summary.json'
    $summary = $null
    if (Test-Path -LiteralPath $sumPath) {
        $summary = Get-Content -Raw -Encoding UTF8 -LiteralPath $sumPath | ConvertFrom-Json
    }
    if ($code -ne 0 -or -not $summary) {
        $tail = ''
        foreach ($f in @($log, $errLog)) {
            if (Test-Path -LiteralPath $f) {
                try { $tail += ((Get-Content -LiteralPath $f -Tail 20 -ErrorAction Stop) -join "`n") + "`n" }
                catch { $tail += "(cannot read $f : $($_.Exception.Message))`n" }
            }
        }
        throw "bench.ps1 failed (exit $code) for $LogName`n$tail"
    }
    return [pscustomobject]@{ ExitCode = $code; Summary = $summary; Log = $log; OutPath = $OutPath }
}

function Copy-BenchOutputs {
    param([string]$FromDir, [string]$ToDir)
    if (-not (Test-Path -LiteralPath $FromDir)) { return }
    New-Item -ItemType Directory -Path $ToDir -Force | Out-Null
    # -Include is ignored with -LiteralPath in PowerShell 5.1, so filter by name.
    Get-ChildItem -LiteralPath $FromDir -Recurse -File | Where-Object {
        $_.Name -eq 'env.json' -or $_.Name -eq 'samples.json' -or $_.Name -eq 'summary.json'
    } | ForEach-Object {
        $rel = $_.FullName.Substring($FromDir.Length).TrimStart('\')
        $dst = Join-Path $ToDir $rel
        New-Item -ItemType Directory -Path (Split-Path $dst -Parent) -Force | Out-Null
        Copy-Item -LiteralPath $_.FullName -Destination $dst -Force
    }
}

function Get-UiValue {
    param($Conn, [int]$TimeoutMs = 5000)
    $reply = Invoke-EngineRpc -Conn $Conn -Method 'ui_snapshot' -TimeoutMs $TimeoutMs
    if ($reply.data -and $reply.data.value) { return $reply.data.value }
    throw 'ui_snapshot returned no data'
}

function Test-DeviceReadyText([string]$Text) {
    # Ready device: non-empty text that is not one of the "no device",
    # "adb unavailable" or "unauthorized" messages (Chinese literals in
    # probe_device_text; \uXXXX escapes keep this source ASCII-only).
    return ($Text -ne '') -and ($Text -notmatch '^(adb |\u6ca1\u6709|\u5df2\u8fde\u63a5\u4f46\u672a\u6388\u6743)')
}

function Wait-ReadyDevice {
    param($Conn, [int]$TimeoutSeconds = 30)
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    $last = ''
    while ((Get-Date) -lt $deadline) {
        $snap = Get-UiValue -Conn $Conn
        $last = [string]$snap.device
        if ((Test-DeviceReadyText $last) -and (-not [bool]$snap.streaming)) { return $last }
        Start-Sleep -Milliseconds 300
    }
    throw "no ready device observed within ${TimeoutSeconds}s (last device text: $last)"
}

function Wait-StreamingState {
    param($Conn, [bool]$Want, [int]$TimeoutSeconds = 45)
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    $last = $null
    while ((Get-Date) -lt $deadline) {
        $snap = Get-UiValue -Conn $Conn
        $last = $snap
        if ($Want) {
            if ([bool]$snap.streaming) { return [pscustomobject]@{ Ms = $sw.ElapsedMilliseconds; Snap = $snap } }
        } else {
            if ((-not [bool]$snap.streaming) -and (-not [bool]$snap.busy)) {
                return [pscustomobject]@{ Ms = $sw.ElapsedMilliseconds; Snap = $snap }
            }
        }
        Start-Sleep -Milliseconds 150
    }
    $stat = if ($last) { [string]$last.stat } else { '' }
    throw "timed out waiting for streaming=$Want (last stat=$stat)"
}

function Stop-ProcessTree {
    param([int]$RootPid)
    $all = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId)
    $set = @($RootPid)
    $changed = $true
    while ($changed) {
        $changed = $false
        foreach ($p in $all) {
            if (($set -contains [int]$p.ParentProcessId) -and (-not ($set -contains [int]$p.ProcessId))) {
                $set += [int]$p.ProcessId
                $changed = $true
            }
        }
    }
    [array]::Reverse($set)
    foreach ($one in $set) { Stop-Process -Id $one -Force -ErrorAction SilentlyContinue }
    $wait = (Get-Date).AddSeconds(8)
    while ((Get-Date) -lt $wait) {
        $alive = @($set | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue })
        if ($alive.Count -eq 0) { break }
        Start-Sleep -Milliseconds 150
    }
    return @($set | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue })
}

function Invoke-SingleScenario {
    param([string]$Name, [string]$Seed, [string[]]$Extra)
    $out = Join-Path $WorkFull $Name
    $benchArgs = @(
        '-Scenario', $Name, '-Launch',
        '-SeedSettings', (Join-Path $SeedFull $Seed),
        '-Samples', "$Samples", '-SampleSeconds', "$SampleSeconds", '-IntervalMs', "$IntervalMs",
        '-OutDir', $out
    ) + $Extra
    Write-Step ("scenario {0} (seed {1}) ..." -f $Name, $Seed)
    $r = Invoke-Bench -BenchArgs $benchArgs -OutPath $out -LogName $Name
    Copy-BenchOutputs -FromDir $out -ToDir (Join-Path $OutFull $Name)
    $s = $r.Summary
    Write-Step ("{0} done: startup_ms={1} connected_ms={2} stream_ms={3} ws={4}MB priv={5}MB cpu_avg={6}% threads={7} handles={8}" -f `
        $Name, $s.startup_ms, $s.connected_ms, $s.stream_ms, $s.tree_working_set_mb.median, $s.tree_private_mb.median, $s.cpu_pct_of_total.avg, $s.threads.median, $s.handles.median)
    return $s
}

function Get-ResourceMetrics($Summary) {
    return [ordered]@{
        working_set_mb = $Summary.tree_working_set_mb.median
        private_mb = $Summary.tree_private_mb.median
        cpu_pct_avg = $Summary.cpu_pct_of_total.avg
        cpu_pct_median = $Summary.cpu_pct_of_total.median
        threads = $Summary.threads.median
        handles = $Summary.handles.median
        ws_by_process = $Summary.working_set_mb_by_process
        cpu_share_by_process = $Summary.cpu_pct_share_by_process
    }
}

function Invoke-ConnectLoop {
    $base = Join-Path $WorkFull 'connectloop'
    $launchDir = Join-Path $base 'launch'
    $benchArgs = @(
        '-Scenario', 'connectloop', '-Launch',
        '-SeedSettings', (Join-Path $SeedFull 'seed-connectloop.json'),
        '-Samples', '1', '-SampleSeconds', '1', '-IntervalMs', "$IntervalMs",
        '-KeepRunning', '-OutDir', $launchDir
    )
    Write-Step 'scenario connectloop (launch) ...'
    $r = Invoke-Bench -BenchArgs $benchArgs -OutPath $launchDir -LogName 'connectloop-launch'
    $uiPid = [int]$r.Summary.pid
    $conn = $null
    $cycles = @()
    $device = ''
    $failure = $null
    $aliveAfter = @()
    try {
        $conn = Connect-EnginePipe -Suffix 'bench' -TimeoutMs 5000
        $device = Wait-ReadyDevice -Conn $conn -TimeoutSeconds $ConnectedTimeoutSeconds
        Write-Step ("connectloop device ready: {0}" -f $device)
        for ($i = 1; $i -le $ConnectLoopCycles; $i++) {
            $startSw = [System.Diagnostics.Stopwatch]::StartNew()
            $startReply = Invoke-EngineUiAct -Conn $conn -Name 'start' -TimeoutMs 15000
            if (-not ($startReply.data.value.result -eq $true)) {
                throw ("cycle $i start act returned " + ($startReply | ConvertTo-Json -Depth 8 -Compress))
            }
            $on = Wait-StreamingState -Conn $conn -Want $true -TimeoutSeconds $StartTimeoutSeconds
            $startMs = $startSw.ElapsedMilliseconds
            $streamDir = Join-Path $base ("cycle{0}-streaming" -f $i)
            $rs = Invoke-Bench -BenchArgs @('-Scenario', 'connectloop', '-TargetPid', "$uiPid", '-Samples', '1', '-SampleSeconds', "$ConnectLoopSampleSeconds", '-IntervalMs', "$IntervalMs", '-OutDir', $streamDir) -OutPath $streamDir -LogName ("connectloop-cycle{0}-streaming" -f $i)
            $stopSw = [System.Diagnostics.Stopwatch]::StartNew()
            $stopReply = Invoke-EngineUiAct -Conn $conn -Name 'stop' -TimeoutMs 15000
            $off = Wait-StreamingState -Conn $conn -Want $false -TimeoutSeconds $StartTimeoutSeconds
            $stopMs = $stopSw.ElapsedMilliseconds
            # Let the stop path finish its cleanup (touch tunnel, adb reverse, helper exit).
            Start-Sleep -Milliseconds 1500
            $stoppedDir = Join-Path $base ("cycle{0}-stopped" -f $i)
            $rt = Invoke-Bench -BenchArgs @('-Scenario', 'connectloop', '-TargetPid', "$uiPid", '-Samples', '1', '-SampleSeconds', "$ConnectLoopSampleSeconds", '-IntervalMs', "$IntervalMs", '-OutDir', $stoppedDir) -OutPath $stoppedDir -LogName ("connectloop-cycle{0}-stopped" -f $i)
            $cycles += [ordered]@{
                cycle = $i
                start_ms = $startMs
                stop_ms = $stopMs
                streaming = (Get-ResourceMetrics $rs.Summary)
                stopped = (Get-ResourceMetrics $rt.Summary)
            }
            Write-Step ("connectloop cycle {0}/{1}: start={2}ms stop={3}ms stream_ws={4}MB priv={5}MB stopped_ws={6}MB stopped_priv={7}MB stopped_threads={8} stopped_handles={9}" -f `
                $i, $ConnectLoopCycles, $startMs, $stopMs, $rs.Summary.tree_working_set_mb.median, $rs.Summary.tree_private_mb.median, $rt.Summary.tree_working_set_mb.median, $rt.Summary.tree_private_mb.median, $rt.Summary.threads.median, $rt.Summary.handles.median)
            Start-Sleep -Milliseconds 1000
        }
    } catch {
        $failure = $_.Exception.Message
        Write-Step ("connectloop FAILED: " + $failure)
    } finally {
        Close-EnginePipe $conn
        $aliveAfter = @(Stop-ProcessTree -RootPid $uiPid)
        if ($aliveAfter.Count -gt 0) { Write-Step ("warning: processes still alive after connectloop: " + ($aliveAfter -join ',')) }
    }
    $leak = $null
    if ($cycles.Count -ge 2) {
        $first = $cycles[0]
        $last = $cycles[$cycles.Count - 1]
        $leak = [ordered]@{
            first_cycle = 1
            last_cycle = $cycles.Count
            streaming_ws_delta_mb = [math]::Round([double]$last.streaming.working_set_mb - [double]$first.streaming.working_set_mb, 2)
            streaming_private_delta_mb = [math]::Round([double]$last.streaming.private_mb - [double]$first.streaming.private_mb, 2)
            stopped_ws_delta_mb = [math]::Round([double]$last.stopped.working_set_mb - [double]$first.stopped.working_set_mb, 2)
            stopped_private_delta_mb = [math]::Round([double]$last.stopped.private_mb - [double]$first.stopped.private_mb, 2)
            stopped_threads_delta = [double]$last.stopped.threads - [double]$first.stopped.threads
            stopped_handles_delta = [double]$last.stopped.handles - [double]$first.stopped.handles
        }
    }
    $summary = [ordered]@{
        timestamp = (Get-Date).ToString('yyyy-MM-dd HH:mm:ss zzz')
        scenario = 'connectloop'
        cycles_requested = $ConnectLoopCycles
        cycles_completed = $cycles.Count
        ui_pid = $uiPid
        launch_startup_ms = $r.Summary.startup_ms
        sample_seconds = $ConnectLoopSampleSeconds
        interval_ms = $IntervalMs
        device = $device
        failure = $failure
        alive_after = $aliveAfter
        leak = $leak
        cycles = $cycles
        artifacts = $r.Summary.artifacts
    }
    $utf8 = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText((Join-Path $base 'summary.json'), ($summary | ConvertTo-Json -Depth 12), $utf8)
    Copy-BenchOutputs -FromDir $base -ToDir (Join-Path $OutFull 'connectloop')
    if ($failure) { throw "connectloop failed: $failure" }
    return $summary
}

function Invoke-WarmHighFps {
    # The `streaming` / `highfps` scenarios measure a freshly launched instance,
    # whose WebView2 profile is new (large working set, see stage20 note).
    # The stage20 streaming baseline was taken on a long-running instance with a
    # warm profile, so this scenario reproduces that condition: launch with the
    # high-fps seed and --stream (the autostart command line), stop the
    # projection, start it again on the same instance, then sample attached.
    $base = Join-Path $WorkFull 'highfps-warm'
    $launchDir = Join-Path $base 'launch'
    $benchArgs = @(
        '-Scenario', 'highfps', '-Launch',
        '-SeedSettings', (Join-Path $SeedFull 'seed-highfps.json'),
        '-ExeArgs', 'gui --no-elevate --stream',
        '-Samples', '1', '-SampleSeconds', '1', '-IntervalMs', "$IntervalMs",
        '-WaitStreaming', '-StreamTimeoutSeconds', "$StreamTimeoutSeconds",
        '-KeepRunning', '-OutDir', $launchDir
    )
    Write-Step 'scenario highfps-warm (launch, stop, restart, warm-profile sample) ...'
    $r = Invoke-Bench -BenchArgs $benchArgs -OutPath $launchDir -LogName 'highfps-warm-launch'
    $uiPid = [int]$r.Summary.pid
    $conn = $null
    $failure = $null
    $aliveAfter = @()
    $stopMs = $null
    $startMs = $null
    $warmSummary = $null
    $warmDir = Join-Path $base 'warm'
    try {
        $conn = Connect-EnginePipe -Suffix 'bench' -TimeoutMs 5000
        $stopSw = [System.Diagnostics.Stopwatch]::StartNew()
        $stopReply = Invoke-EngineUiAct -Conn $conn -Name 'stop' -TimeoutMs 15000
        $off = Wait-StreamingState -Conn $conn -Want $false -TimeoutSeconds $StartTimeoutSeconds
        $stopMs = $stopSw.ElapsedMilliseconds
        Start-Sleep -Milliseconds 1500
        $startSw = [System.Diagnostics.Stopwatch]::StartNew()
        $startReply = Invoke-EngineUiAct -Conn $conn -Name 'start' -TimeoutMs 15000
        if (-not ($startReply.data.value.result -eq $true)) {
            throw ('start act returned ' + ($startReply | ConvertTo-Json -Depth 8 -Compress))
        }
        $on = Wait-StreamingState -Conn $conn -Want $true -TimeoutSeconds $StartTimeoutSeconds
        $startMs = $startSw.ElapsedMilliseconds
        # bench.ps1 settles SettleSeconds (2 s) after launch; mirror that here.
        Start-Sleep -Milliseconds 2000
        $rw = Invoke-Bench -BenchArgs @('-Scenario', 'highfps', '-TargetPid', "$uiPid", '-Samples', "$Samples", '-SampleSeconds', "$SampleSeconds", '-IntervalMs', "$IntervalMs", '-OutDir', $warmDir) -OutPath $warmDir -LogName 'highfps-warm-sample'
        $warmSummary = $rw.Summary
        Write-Step ("highfps-warm done: stop={0}ms start={1}ms ws={2}MB priv={3}MB cpu_avg={4}% threads={5} handles={6}" -f `
            $stopMs, $startMs, $warmSummary.tree_working_set_mb.median, $warmSummary.tree_private_mb.median, $warmSummary.cpu_pct_of_total.avg, $warmSummary.threads.median, $warmSummary.handles.median)
    } catch {
        $failure = $_.Exception.Message
        Write-Step ("highfps-warm FAILED: " + $failure)
    } finally {
        Close-EnginePipe $conn
        $aliveAfter = @(Stop-ProcessTree -RootPid $uiPid)
        if ($aliveAfter.Count -gt 0) { Write-Step ("warning: processes still alive after highfps-warm: " + ($aliveAfter -join ',')) }
    }
    $warmMetrics = $null
    if ($warmSummary) {
        $warmMetrics = [ordered]@{}
        $m = Get-ResourceMetrics $warmSummary
        foreach ($k in $m.Keys) { $warmMetrics[$k] = $m[$k] }
        $warmMetrics['sample_seconds'] = $warmSummary.sample_seconds
        $warmMetrics['interval_ms'] = $warmSummary.interval_ms
        $warmMetrics['samples'] = $warmSummary.samples
        $warmMetrics['process_names'] = $warmSummary.process_names_observed
        $warmMetrics['artifacts'] = $warmSummary.artifacts
    }
    $summary = [ordered]@{
        timestamp = (Get-Date).ToString('yyyy-MM-dd HH:mm:ss zzz')
        scenario = 'highfps-warm'
        ui_pid = $uiPid
        launch_startup_ms = $r.Summary.startup_ms
        launch_stream_ms = $r.Summary.stream_ms
        stop_ms = $stopMs
        restart_start_ms = $startMs
        failure = $failure
        alive_after = $aliveAfter
        warm = $warmMetrics
        artifacts = $r.Summary.artifacts
    }
    $utf8 = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText((Join-Path $base 'summary.json'), ($summary | ConvertTo-Json -Depth 12), $utf8)
    Copy-BenchOutputs -FromDir $base -ToDir (Join-Path $OutFull 'highfps-warm')
    if ($failure) { throw "highfps-warm failed: $failure" }
    return $summary
}

function Read-UiLogText([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    try {
        $fs = [System.IO.File]::Open($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
        try {
            $sr = New-Object System.IO.StreamReader($fs, [System.Text.Encoding]::UTF8)
            return $sr.ReadToEnd()
        } finally { $fs.Dispose() }
    } catch { return '' }
}

function Invoke-Lifecycle {
    # Lifecycle checks from STAGE27 that the steady-state scenarios cannot cover:
    #   1) Engine crash while streaming -> UI respawns the Engine and reconnects;
    #      the projection is resumed by an explicit `start` act.
    #   2) UI restart while streaming -> the Engine keeps the session (D5); the new
    #      UI takes over the running Engine (same pid) and sees the projection.
    #   3) IPC brief disconnect -> a second client writes a partial frame and closes
    #      abruptly; the Engine and the projection keep serving, and a normal
    #      short-lived helper connect/disconnect must not zero the UI client count.
    #   4) Idle Engine exit -> with no session and no UI attached the Engine quits
    #      on its own (30 s offline grace + 3 s shutdown grace).
    $base = Join-Path $WorkFull 'lifecycle'
    $launchDir = Join-Path $base 'launch'
    $benchArgs = @(
        '-Scenario', 'highfps', '-Launch',
        '-SeedSettings', (Join-Path $SeedFull 'seed-highfps.json'),
        '-ExeArgs', 'gui --no-elevate --stream',
        '-Samples', '1', '-SampleSeconds', '1', '-IntervalMs', "$IntervalMs",
        '-WaitStreaming', '-StreamTimeoutSeconds', "$StreamTimeoutSeconds",
        '-KeepRunning', '-OutDir', $launchDir
    )
    Write-Step 'scenario lifecycle (engine crash, UI restart, IPC brief disconnect, idle exit) ...'
    $r = Invoke-Bench -BenchArgs $benchArgs -OutPath $launchDir -LogName 'lifecycle-launch'
    $uiPid = [int]$r.Summary.pid
    $launchUiPid = $uiPid
    $runDir = Join-Path $launchDir 'run'
    $uiExe = Join-Path $runDir ([string]$r.Summary.exe)
    $dataDir = Join-Path $runDir 'data'
    $uiLog = Join-Path $dataDir 'DroidExtend.log'
    $conn = $null
    $failure = $null
    $aliveAfter = @()
    $result = [ordered]@{}
    $enginePid = 0
    $enginePid2 = 0
    $enginePid3 = 0
    $s3 = $null
    $s4 = $null
    try {
        $conn = Connect-EnginePipe -Suffix 'bench' -TimeoutMs 5000
        $st = (Invoke-EngineRpc -Conn $conn -Method 'engine_status' -TimeoutMs 5000).data
        $enginePid = [int]$st.info.pid
        $snap = Get-UiValue -Conn $conn
        if (-not [bool]$snap.streaming) { throw 'lifecycle: projection not streaming at start' }
        $result['initial'] = [ordered]@{
            ui_pid = $uiPid
            engine_pid = $enginePid
            lifecycle = [string]$st.lifecycle
            session_running = [bool]$st.session_running
            streaming = [bool]$snap.streaming
            started_at_ms = [double]$st.info.started_at_ms
        }

        # 1) Engine crash: kill the Engine process; the UI link notices the dead
        #    connection, respawns the Engine and reconnects.
        $crashSw = [System.Diagnostics.Stopwatch]::StartNew()
        Stop-Process -Id $enginePid -Force -ErrorAction Stop
        Close-EnginePipe $conn
        $conn = $null
        $deadline = (Get-Date).AddSeconds(30)
        $restarted = $false
        $st2 = $null
        while ((Get-Date) -lt $deadline) {
            try {
                if (-not $conn) { $conn = Connect-EnginePipe -Suffix 'bench' -TimeoutMs 500 }
                $st2 = (Invoke-EngineRpc -Conn $conn -Method 'engine_status' -TimeoutMs 2000).data
                if (([string]$st2.lifecycle -eq 'ready') -and ([int]$st2.info.pid -ne $enginePid)) { $restarted = $true; break }
            } catch {
                Close-EnginePipe $conn
                $conn = $null
            }
            Start-Sleep -Milliseconds 100
        }
        $crashMs = $crashSw.ElapsedMilliseconds
        if (-not $restarted) { throw 'lifecycle: Engine did not restart within 30s after being killed' }
        $enginePid2 = [int]$st2.info.pid
        $result['engine_crash'] = [ordered]@{
            killed_pid = $enginePid
            new_pid = $enginePid2
            restart_ms = $crashMs
            lifecycle = [string]$st2.lifecycle
            session_running = [bool]$st2.session_running
            new_started_at_ms = [double]$st2.info.started_at_ms
        }
        $resumeSw = [System.Diagnostics.Stopwatch]::StartNew()
        $startReply = Invoke-EngineUiAct -Conn $conn -Name 'start' -TimeoutMs 15000
        $res = Wait-StreamingState -Conn $conn -Want $true -TimeoutSeconds $StartTimeoutSeconds
        $resumeMs = $resumeSw.ElapsedMilliseconds
        $result['engine_crash']['resume_started'] = [bool]($startReply.data.value.result -eq $true)
        $result['engine_crash']['resume_ms'] = $resumeMs

        # 2) UI restart while streaming: the Engine keeps the session (D5). Kill only
        #    the UI, relaunch it with the same data dir / suffix / args and check that
        #    it takes over the running Engine (same pid) and sees the projection.
        $st = (Invoke-EngineRpc -Conn $conn -Method 'engine_status' -TimeoutMs 5000).data
        $enginePid3 = [int]$st.info.pid
        $connectPattern = ('\u5df2\u8fde\u63a5\u5f15\u64ce v[\d.]+ \(pid {0}\)' -f $enginePid3)
        $connectBefore = ([regex]::Matches((Read-UiLogText $uiLog), $connectPattern)).Count
        Stop-Process -Id $uiPid -Force -ErrorAction Stop
        Start-Sleep -Milliseconds 800
        if (-not (Get-Process -Id $enginePid3 -ErrorAction SilentlyContinue)) {
            throw 'lifecycle: Engine exited although a projection session was active'
        }
        $uiSw = [System.Diagnostics.Stopwatch]::StartNew()
        $psi = New-Object System.Diagnostics.ProcessStartInfo
        $psi.FileName = $uiExe
        $psi.Arguments = ('gui --no-elevate --stream --data-dir "{0}"' -f $dataDir)
        $psi.WorkingDirectory = $runDir
        $psi.UseShellExecute = $false
        $psi.EnvironmentVariables['DX_INSTANCE_SUFFIX'] = 'bench'
        $newUi = [System.Diagnostics.Process]::Start($psi)
        $uiPid = $newUi.Id
        $deadline = (Get-Date).AddSeconds(30)
        $takeover = $false
        $windowMs = $null
        while ((Get-Date) -lt $deadline) {
            $newUi.Refresh()
            if (($windowMs -eq $null) -and ($newUi.MainWindowHandle -ne [IntPtr]::Zero)) {
                $windowMs = $uiSw.ElapsedMilliseconds
            }
            $afterCount = ([regex]::Matches((Read-UiLogText $uiLog), $connectPattern)).Count
            if (($afterCount -gt $connectBefore) -and ($windowMs -ne $null)) {
                try {
                    $s3 = Get-UiValue -Conn $conn -TimeoutMs 2000
                    if ([bool]$s3.streaming) { $takeover = $true; break }
                } catch { }
            }
            Start-Sleep -Milliseconds 100
        }
        $uiRestartMs = $uiSw.ElapsedMilliseconds
        $connectAfter = ([regex]::Matches((Read-UiLogText $uiLog), $connectPattern)).Count
        $result['ui_restart'] = [ordered]@{
            old_ui_pid = $launchUiPid
            new_ui_pid = $uiPid
            engine_pid = $enginePid3
            engine_survived_ui_kill = $true
            takeover = $takeover
            ui_restart_ms = $uiRestartMs
            window_ms = $windowMs
            log_connect_before = $connectBefore
            log_connect_after = $connectAfter
            streaming = [bool]($s3 -and [bool]$s3.streaming)
        }
        if (-not $takeover) { throw 'lifecycle: restarted UI did not take over the running Engine within 30s' }
        $st = (Invoke-EngineRpc -Conn $conn -Method 'engine_status' -TimeoutMs 5000).data
        $result['ui_restart']['engine_pid_after'] = [int]$st.info.pid
        $result['ui_restart']['session_running_after'] = [bool]$st.session_running

        # 3) IPC brief disconnect during streaming: the Engine pipe allows at most
        #    two concurrent connections (one UI + one diagnostic, DEFAULT_MAX_CONNECTIONS=2),
        #    so free our helper slot first; a raw client writes a 2-byte partial frame
        #    and closes abruptly; then reconnect and check the Engine and the
        #    projection keep serving.
        Close-EnginePipe $conn
        $conn = $null
        Start-Sleep -Milliseconds 300
        $probeSw = [System.Diagnostics.Stopwatch]::StartNew()
        $pipeName = Get-EnginePipeName -Suffix 'bench'
        $prefix = '\\.\pipe\'
        $raw = New-Object System.IO.Pipes.NamedPipeClientStream('.', $pipeName.Substring($prefix.Length), [System.IO.Pipes.PipeDirection]::InOut, [System.IO.Pipes.PipeOptions]::None)
        $raw.Connect(3000)
        $partial = [byte[]](5, 0)
        $raw.Write($partial, 0, 2)
        $raw.Flush()
        $raw.Dispose()
        Start-Sleep -Milliseconds 300
        $conn = $null
        $connectDeadline = (Get-Date).AddSeconds(8)
        while (((Get-Date) -lt $connectDeadline) -and (-not $conn)) {
            try { $conn = Connect-EnginePipe -Suffix 'bench' -TimeoutMs 1000 } catch { $conn = $null }
            if (-not $conn) { Start-Sleep -Milliseconds 200 }
        }
        if (-not $conn) { throw 'lifecycle: helper could not reconnect after the abrupt IPC client' }
        $s4 = $null
        $deadline = (Get-Date).AddSeconds(10)
        while ((Get-Date) -lt $deadline) {
            try {
                $s4 = Get-UiValue -Conn $conn -TimeoutMs 2000
                if ([bool]$s4.streaming) { break }
            } catch { }
            Start-Sleep -Milliseconds 100
        }
        $probeMs = $probeSw.ElapsedMilliseconds
        $st = (Invoke-EngineRpc -Conn $conn -Method 'engine_status' -TimeoutMs 5000).data
        $result['ipc_disconnect'] = [ordered]@{
            method = 'second client writes a 2-byte partial frame then closes'
            recovered_ms = $probeMs
            engine_pid = [int]$st.info.pid
            streaming = [bool]($s4 -and [bool]$s4.streaming)
            ok = [bool]($s4 -and [bool]$s4.streaming -and ([int]$st.info.pid -eq $enginePid3))
        }
        if (-not $result['ipc_disconnect']['ok']) { throw 'lifecycle: Engine/projection did not survive an abrupt IPC client' }

        # 4) A normal short-lived helper connection must not zero the UI client count
        #    (regression fixed in engine.rs ui_disconnected). Stop projection, then
        #    connect + disconnect a temporary helper while the UI stays attached; with
        #    no session the Engine would idle-quit after its 30 s grace if the count
        #    were wrong. Wait 38 s and confirm it is still alive.
        $stopReply = Invoke-EngineUiAct -Conn $conn -Name 'stop' -TimeoutMs 15000
        $off = Wait-StreamingState -Conn $conn -Want $false -TimeoutSeconds $StartTimeoutSeconds
        $result['stop'] = [ordered]@{
            stop_ms = $off.Ms
            stop_act_result = [bool]($stopReply.data.value.result -eq $true)
        }
        Close-EnginePipe $conn
        $conn = $null
        Start-Sleep -Milliseconds 300
        $tmp = Connect-EnginePipe -Suffix 'bench' -TimeoutMs 3000
        Close-EnginePipe $tmp
        Start-Sleep -Seconds 38
        $alive = [bool](Get-Process -Id $enginePid3 -ErrorAction SilentlyContinue)
        $result['helper_disconnect'] = [ordered]@{ waited_s = 38; engine_alive = $alive }
        if (-not $alive) { throw 'lifecycle: Engine exited after a short-lived helper disconnected while the UI was attached' }
        $conn = $null
        $connectDeadline = (Get-Date).AddSeconds(8)
        while (((Get-Date) -lt $connectDeadline) -and (-not $conn)) {
            try { $conn = Connect-EnginePipe -Suffix 'bench' -TimeoutMs 1000 } catch { $conn = $null }
            if (-not $conn) { Start-Sleep -Milliseconds 200 }
        }
        if (-not $conn) { throw 'lifecycle: helper could not reconnect after the short-lived helper check' }

        # 5) Idle Engine exit: close the helper and kill the UI. With no session and
        #    no UI attached the Engine quits on its own (30 s grace + 3 s shutdown).
        Close-EnginePipe $conn
        $conn = $null
        $idleSw = [System.Diagnostics.Stopwatch]::StartNew()
        Stop-Process -Id $uiPid -Force -ErrorAction Stop
        $exitDeadline = (Get-Date).AddSeconds(75)
        while ((Get-Date) -lt $exitDeadline) {
            if (-not (Get-Process -Id $enginePid3 -ErrorAction SilentlyContinue)) { break }
            Start-Sleep -Milliseconds 250
        }
        $idleExitMs = $idleSw.ElapsedMilliseconds
        $exited = -not (Get-Process -Id $enginePid3 -ErrorAction SilentlyContinue)
        $result['idle_exit'] = [ordered]@{
            ui_pid = $uiPid
            engine_pid = $enginePid3
            exited = $exited
            exit_ms = $idleExitMs
        }
        if (-not $exited) { throw 'lifecycle: idle Engine did not exit within 75s after the last UI left' }
        Write-Step ("lifecycle done: engine_restart={0}ms resume={1}ms ui_restart={2}ms ipc_recover={3}ms idle_exit={4}ms" -f $crashMs, $resumeMs, $uiRestartMs, $probeMs, $idleExitMs)
    } catch {
        $failure = $_.Exception.Message
        Write-Step ("lifecycle FAILED: " + $failure)
    } finally {
        Close-EnginePipe $conn
        $roots = @($uiPid)
        if ($enginePid3 -gt 0) { $roots += $enginePid3 }
        if ($enginePid2 -gt 0) { $roots += $enginePid2 }
        $aliveAfter = @()
        foreach ($root in $roots) { $aliveAfter += @(Stop-ProcessTree -RootPid $root) }
        $aliveAfter = @($aliveAfter | Sort-Object -Unique)
        if ($aliveAfter.Count -gt 0) { Write-Step ("warning: processes still alive after lifecycle: " + ($aliveAfter -join ',')) }
    }
    $summary = [ordered]@{
        timestamp = (Get-Date).ToString('yyyy-MM-dd HH:mm:ss zzz')
        scenario = 'lifecycle'
        launch = [ordered]@{
            ui_pid = $launchUiPid
            startup_ms = $r.Summary.startup_ms
            stream_ms = $r.Summary.stream_ms
        }
        result = $result
        failure = $failure
        alive_after = $aliveAfter
        artifacts = $r.Summary.artifacts
    }
    $utf8 = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText((Join-Path $base 'summary.json'), ($summary | ConvertTo-Json -Depth 12), $utf8)
    Copy-BenchOutputs -FromDir $base -ToDir (Join-Path $OutFull 'lifecycle')
    if ($failure) { throw "lifecycle failed: $failure" }
    return $summary
}

function Read-SummaryFile([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    return (Get-Content -Raw -Encoding UTF8 -LiteralPath $Path | ConvertFrom-Json)
}

function Get-CompareEntry($Summary) {
    if (-not $Summary) { return $null }
    return [ordered]@{
        timestamp = $Summary.timestamp
        launched = $Summary.launched
        samples = $Summary.samples
        sample_seconds = $Summary.sample_seconds
        interval_ms = $Summary.interval_ms
        startup_ms = $Summary.startup_ms
        connected_ms = $Summary.connected_ms
        stream_ms = $Summary.stream_ms
        working_set_mb = $Summary.tree_working_set_mb.median
        private_mb = $Summary.tree_private_mb.median
        cpu_pct_avg = $Summary.cpu_pct_of_total.avg
        cpu_pct_median = $Summary.cpu_pct_of_total.median
        threads = $Summary.threads.median
        handles = $Summary.handles.median
        ws_by_process = $Summary.working_set_mb_by_process
        cpu_share_by_process = $Summary.cpu_pct_share_by_process
        process_names = $Summary.process_names_observed
        artifacts = $Summary.artifacts
    }
}

# ---------------------------------------------------------------- run scenarios
Initialize-AdbServer
$results = [ordered]@{}
foreach ($name in $Scenarios) {
    switch ($name) {
        'idle' {
            $results['idle'] = Invoke-SingleScenario -Name 'idle' -Seed 'seed-idle.json' -Extra @()
        }
        'connected' {
            $results['connected'] = Invoke-SingleScenario -Name 'connected' -Seed 'seed-connected.json' -Extra @('-WaitConnected', '-ConnectedTimeoutSeconds', "$ConnectedTimeoutSeconds")
        }
        'streaming' {
            $results['streaming'] = Invoke-SingleScenario -Name 'streaming' -Seed 'seed-streaming.json' -Extra @('-ExeArgs', 'gui --no-elevate --stream', '-WaitStreaming', '-StreamTimeoutSeconds', "$StreamTimeoutSeconds")
        }
        'highfps' {
            $results['highfps'] = Invoke-SingleScenario -Name 'highfps' -Seed 'seed-highfps.json' -Extra @('-ExeArgs', 'gui --no-elevate --stream', '-WaitStreaming', '-StreamTimeoutSeconds', "$StreamTimeoutSeconds")
        }
        'highfps-warm' {
            $results['highfps-warm'] = Invoke-WarmHighFps
        }
        'connectloop' {
            $results['connectloop'] = Invoke-ConnectLoop
        }
        'lifecycle' {
            $results['lifecycle'] = Invoke-Lifecycle
        }
        default { throw "unknown scenario: $name" }
    }
}

# ---------------------------------------------------------------- compare.json
$stage20Dir = Join-Path $RepoRoot 'docs\bench\stage20'
$stage20 = [ordered]@{
    idle = Get-CompareEntry (Read-SummaryFile (Join-Path $stage20Dir 'idle\summary.json'))
    streaming = Get-CompareEntry (Read-SummaryFile (Join-Path $stage20Dir 'streaming\summary.json'))
}
$stage9 = [ordered]@{}
foreach ($name in 'idle', 'connected', 'streaming', 'highfps') {
    $s = Read-SummaryFile (Join-Path $OutFull ("{0}\summary.json" -f $name))
    if ($s) { $stage9[$name] = Get-CompareEntry $s }
}
$warm = Read-SummaryFile (Join-Path $OutFull 'highfps-warm\summary.json')
if ($warm) { $stage9['highfps-warm'] = $warm }
$cl = Read-SummaryFile (Join-Path $OutFull 'connectloop\summary.json')
if ($cl) { $stage9['connectloop'] = $cl }
$lc = Read-SummaryFile (Join-Path $OutFull 'lifecycle\summary.json')
if ($lc) { $stage9['lifecycle'] = $lc }

$compare = [ordered]@{
    generated_at = (Get-Date).ToString('yyyy-MM-dd HH:mm:ss zzz')
    note = 'stage20 = single-process baseline (phase 0); stage9 = dual-process UI + Engine build measured with the same tools/bench/bench.ps1'
    stage20_baseline = $stage20
    stage9 = $stage9
}
$utf8 = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText((Join-Path $OutFull 'compare.json'), ($compare | ConvertTo-Json -Depth 12), $utf8)

Write-Step ("done: outputs in {0} (work dir {1})" -f $OutFull, $WorkFull)
