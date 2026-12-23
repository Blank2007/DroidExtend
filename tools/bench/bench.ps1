<#
DroidExtend dual-process split, phase 0 benchmark (D8).
Collects artifact sizes, environment facts and per-process-tree resource
samples (working set, private bytes, CPU share, threads, handles) for the
current DroidExtend.exe process tree: DroidExtend.exe, its DroidCapture.exe
capture helper and the msedgewebview2.exe renderer children.
The same script is used again in phase 9 after the UI/Engine split; keep its
output format stable.

Usage examples (run from anywhere, PowerShell 5.1+):
  # Sample a running app while you stream at 2560x1700@120 (attach mode):
  powershell -ExecutionPolicy Bypass -File tools\bench\bench.ps1 -Scenario highfps -TargetPid 8556 -Samples 3 -SampleSeconds 10

  # Launch a fresh non-elevated instance from a temp copy and measure startup + idle:
  powershell -ExecutionPolicy Bypass -File tools\bench\bench.ps1 -Scenario idle -Launch -Samples 2 -SampleSeconds 10

Outputs (outside the repository; default <repo parent>\dx_bench_runs\<scenario>_<timestamp>):
  env.json, samples.json (raw per-sample rows), summary.json
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('idle', 'connected', 'streaming', 'highfps', 'connectloop')]
    [string]$Scenario,
    [string]$OutDir = '',
    [int]$TargetPid = 0,
    [string]$Exe = '',
    [string]$ExeArgs = 'gui --no-elevate',
    [string]$InstanceSuffix = 'bench',
    [string]$DataDir = '',
    [string]$SeedSettings = '',
    [int]$Samples = 3,
    [int]$SampleSeconds = 10,
    [int]$IntervalMs = 1000,
    [int]$LaunchTimeoutSeconds = 30,
    [switch]$Launch
)

$ErrorActionPreference = 'Stop'
$Stamp = Get-Date -Format 'yyyyMMdd_HHmmss'
$Root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
if (-not (Test-Path (Join-Path $Root 'rust\Cargo.toml'))) { throw "Cannot locate repository root from $PSScriptRoot" }
if ($OutDir -eq '') { $OutDir = Join-Path (Split-Path $Root -Parent) (Join-Path 'dx_bench_runs' ("{0}_{1}" -f $Scenario, $Stamp)) }
$OutFull = [System.IO.Path]::GetFullPath($OutDir)
$RootFull = [System.IO.Path]::GetFullPath($Root)
if ($OutFull.TrimEnd('\').StartsWith($RootFull.TrimEnd('\'), [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "OutDir must be outside the repository: $OutFull"
}
New-Item -ItemType Directory -Path $OutFull -Force | Out-Null

function Get-Sha256([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-VersionFromCargo {
    $line = Select-String -Path (Join-Path $Root 'rust\Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
    if ($line) { return $line.Matches[0].Groups[1].Value }
    return $null
}

function Get-Artifacts([string]$Version, [string]$MeasuredExe) {
    $list = @()
    $candidates = @(
        @{ name = 'dx-app exe'; path = (Join-Path $Root ("dist\dx-app-{0}.exe" -f $Version)) },
        @{ name = 'installer'; path = (Join-Path $Root ("dist\DroidExtend-Setup-{0}.exe" -f $Version)) },
        @{ name = 'apk'; path = (Join-Path $Root 'dist\DroidExtend.apk') },
        @{ name = 'capture helper exe'; path = (Join-Path $Root 'tools\native\DroidCapture.exe') }
    )
    if ($MeasuredExe -and (Test-Path -LiteralPath $MeasuredExe)) {
        $candidates += @{ name = 'measured exe'; path = $MeasuredExe }
    }
    foreach ($c in $candidates) {
        if (Test-Path -LiteralPath $c.path) {
            $f = Get-Item -LiteralPath $c.path
            $list += [ordered]@{
                role = $c.name
                path = Get-DisplayPath $f.FullName
                bytes = $f.Length
                sha256 = Get-Sha256 $f.FullName
                last_write = $f.LastWriteTime.ToString('yyyy-MM-dd HH:mm:ss')
            }
        } else {
            $list += [ordered]@{ role = $c.name; path = (Get-DisplayPath $c.path); bytes = $null; sha256 = $null; error = 'missing' }
        }
    }
    return $list
}

function Get-EnvInfo([string]$Version) {
    $os = Get-CimInstance Win32_OperatingSystem
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    $cs = Get-CimInstance Win32_ComputerSystem
    $gpus = @(Get-CimInstance Win32_VideoController | ForEach-Object { $_.Name })
    return [ordered]@{
        timestamp = (Get-Date).ToString('yyyy-MM-dd HH:mm:ss zzz')
        app_version_from_cargo = $Version
        scenario = $Scenario
        os = $os.Caption
        os_version = $os.Version
        os_build = $os.BuildNumber
        cpu = $cpu.Name
        logical_processors = [Environment]::ProcessorCount
        total_ram_gb = [math]::Round($cs.TotalPhysicalMemory / 1GB, 1)
        gpus = $gpus
        powershell = $PSVersionTable.PSVersion.ToString()
        script_sha256 = Get-Sha256 $PSCommandPath
        sample_plan = [ordered]@{ samples = $Samples; sample_seconds = $SampleSeconds; interval_ms = $IntervalMs }
    }
}

function Get-DisplayPath([string]$Path) {
    if (-not $Path) { return $null }
    $full = [System.IO.Path]::GetFullPath($Path)
    $rootFull = [System.IO.Path]::GetFullPath($Root).TrimEnd('\') + '\'
    if ($full.StartsWith($rootFull, [System.StringComparison]::OrdinalIgnoreCase)) {
        return $full.Substring($rootFull.Length).Replace('\', '/')
    }
    return Split-Path $full -Leaf
}

function Get-TreePids([int]$RootPid) {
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
    return $set
}

function Read-TreeRow([int]$RootPid) {
    $pids = Get-TreePids $RootPid
    $procs = @()
    $totWs = 0L; $totPriv = 0L; $totCpu = 0.0; $totThreads = 0; $totHandles = 0
    foreach ($one in $pids) {
        $p = Get-Process -Id $one -ErrorAction SilentlyContinue
        if (-not $p) { continue }
        $p.Refresh()
        $role = if ($one -eq $RootPid) { 'root' } else { 'child' }
        $procs += [ordered]@{
            pid = $one
            role = $role
            name = $p.ProcessName
            working_set_bytes = [int64]$p.WorkingSet64
            private_bytes = [int64]$p.PrivateMemorySize64
            cpu_total_ms = [double]$p.TotalProcessorTime.TotalMilliseconds
            threads = [int]$p.Threads.Count
            handles = [int]$p.HandleCount
        }
        $totWs += [int64]$p.WorkingSet64
        $totPriv += [int64]$p.PrivateMemorySize64
        $totCpu += [double]$p.TotalProcessorTime.TotalMilliseconds
        $totThreads += [int]$p.Threads.Count
        $totHandles += [int]$p.HandleCount
    }
    if ($procs.Count -eq 0) { return $null }
    return [ordered]@{
        ts = (Get-Date).ToString('yyyy-MM-dd HH:mm:ss.fff')
        root_pid = $RootPid
        working_set_bytes = $totWs
        private_bytes = $totPriv
        cpu_total_ms = $totCpu
        threads = $totThreads
        handles = $totHandles
        processes = $procs
    }
}

function Get-Median([double[]]$Values) {
    if (-not $Values -or $Values.Count -eq 0) { return $null }
    $s = $Values | Sort-Object
    $n = $s.Count
    if ($n % 2 -eq 1) { return [double]$s[($n - 1) / 2] }
    return [double](($s[$n / 2 - 1] + $s[$n / 2]) / 2)
}

function Get-Stat($Values, [double]$Div = 1.0, [int]$Digits = 2) {
    $arr = [double[]]$Values
    if (-not $arr -or $arr.Count -eq 0) { return $null }
    return [ordered]@{
        median = [math]::Round((Get-Median $arr) / $Div, $Digits)
        avg = [math]::Round((($arr | Measure-Object -Average).Average) / $Div, $Digits)
        min = [math]::Round((($arr | Measure-Object -Minimum).Minimum) / $Div, $Digits)
        max = [math]::Round((($arr | Measure-Object -Maximum).Maximum) / $Div, $Digits)
    }
}

$Version = Get-VersionFromCargo
$RunDir = Join-Path $OutFull 'run'
$Started = $null
$ExeMeasured = $Exe
$startupMs = $null
$launchNote = $null

if ($Launch) {
    if ($Exe -eq '') { $Exe = Join-Path $Root ("dist\dx-app-{0}.exe" -f $Version) }
    if (-not (Test-Path -LiteralPath $Exe)) { throw "Exe not found: $Exe" }
    New-Item -ItemType Directory -Path $RunDir -Force | Out-Null
    # Run from a temp copy outside the repository so the build tree is never used as a working directory.
    $copy = Join-Path $RunDir (Split-Path $Exe -Leaf)
    Copy-Item -LiteralPath $Exe -Destination $copy -Force
    $ExeMeasured = $copy
    if ($DataDir -eq '') { $DataDir = Join-Path $RunDir 'data' }
    New-Item -ItemType Directory -Path $DataDir -Force | Out-Null
    if ($SeedSettings -ne '') {
        if (-not (Test-Path -LiteralPath $SeedSettings)) { throw "SeedSettings not found: $SeedSettings" }
        Copy-Item -LiteralPath $SeedSettings -Destination (Join-Path $DataDir 'settings.json') -Force
    }
    $fullArgs = $ExeArgs
    if ($fullArgs -match '\bgui\b' -and $fullArgs -notmatch '--data-dir') {
        $fullArgs = $fullArgs + ' --data-dir "' + $DataDir + '"'
    }
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $copy
    $psi.Arguments = $fullArgs
    $psi.WorkingDirectory = $RunDir
    $psi.UseShellExecute = $false
    $psi.EnvironmentVariables['DX_INSTANCE_SUFFIX'] = $InstanceSuffix
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $Started = [System.Diagnostics.Process]::Start($psi)
    $deadline = (Get-Date).AddSeconds($LaunchTimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        $Started.Refresh()
        if ($Started.HasExited) { break }
        if ($Started.MainWindowHandle -ne [IntPtr]::Zero) { $startupMs = $sw.ElapsedMilliseconds; break }
        Start-Sleep -Milliseconds 25
    }
    if ($startupMs -eq $null) {
        if ($Started.HasExited) { throw "Launched process exited before showing a window (exit $($Started.ExitCode))" }
        $launchNote = 'window handle not observed within timeout'
    }
    $TargetPid = $Started.Id
}

if ($TargetPid -le 0) { throw 'Provide -TargetPid <pid> to attach, or use -Launch.' }
$proc = Get-Process -Id $TargetPid -ErrorAction SilentlyContinue
if (-not $proc) { throw "Process $TargetPid not found" }
if (-not $ExeMeasured) {
    try { $ExeMeasured = $proc.Path } catch { $ExeMeasured = $null }
}

# Let a freshly launched window settle before sampling.
if ($Launch) { Start-Sleep -Seconds 2 }

$rawRows = New-Object System.Collections.ArrayList
$agg = @{
    ws = New-Object System.Collections.ArrayList
    priv = New-Object System.Collections.ArrayList
    cpu = New-Object System.Collections.ArrayList
    threads = New-Object System.Collections.ArrayList
    handles = New-Object System.Collections.ArrayList
    cpu_pct = New-Object System.Collections.ArrayList
}
$perNameWs = @{}   # process name -> list of working set
$perNameCpu = @{}  # process name -> accumulated CPU ms deltas

for ($s = 1; $s -le $Samples; $s++) {
    $prev = Read-TreeRow $TargetPid
    if (-not $prev) { throw "Process tree $TargetPid disappeared before sample $s" }
    $prevByPid = @{}
    foreach ($p in $prev.processes) { $prevByPid[[int]$p.pid] = $p }
    $prevTime = Get-Date
    [void]$rawRows.Add($prev)
    $count = [Math]::Max(2, [int]([Math]::Round($SampleSeconds * 1000.0 / $IntervalMs)))
    for ($i = 1; $i -lt $count; $i++) {
        Start-Sleep -Milliseconds $IntervalMs
        $cur = Read-TreeRow $TargetPid
        if (-not $cur) { throw "Process tree $TargetPid disappeared during sample $s" }
        $now = Get-Date
        $wallMs = ($now - $prevTime).TotalMilliseconds
        $dcpu = $cur.cpu_total_ms - $prev.cpu_total_ms
        $pct = if ($wallMs -gt 0) { [math]::Round(100.0 * $dcpu / ($wallMs * [Environment]::ProcessorCount), 2) } else { $null }
        $cur['cpu_pct_of_total'] = $pct
        [void]$agg.cpu_pct.Add([double]$pct)
        # per-process-name CPU delta (same-name processes are summed)
        foreach ($p in $cur.processes) {
            $name = [string]$p.name
            $old = $prevByPid[[int]$p.pid]
            if ($old -ne $null) {
                if (-not $perNameCpu.ContainsKey($name)) { $perNameCpu[$name] = 0.0 }
                $perNameCpu[$name] += ([double]$p.cpu_total_ms - [double]$old.cpu_total_ms)
            }
        }
        $prev = $cur; $prevTime = $now
        [void]$rawRows.Add($cur)
    }
    $last = $rawRows[$rawRows.Count - 1]
    [void]$agg.ws.Add([double]$last.working_set_bytes)
    [void]$agg.priv.Add([double]$last.private_bytes)
    [void]$agg.cpu.Add([double]$last.cpu_total_ms)
    [void]$agg.threads.Add([double]$last.threads)
    [void]$agg.handles.Add([double]$last.handles)
    $wsByNameRow = @{}
    foreach ($p in $last.processes) {
        $n = [string]$p.name
        if (-not $wsByNameRow.ContainsKey($n)) { $wsByNameRow[$n] = 0.0 }
        $wsByNameRow[$n] += [double]$p.working_set_bytes
    }
    foreach ($k in $wsByNameRow.Keys) {
        if (-not $perNameWs.ContainsKey($k)) { $perNameWs[$k] = New-Object System.Collections.ArrayList }
        [void]$perNameWs[$k].Add([double]$wsByNameRow[$k])
    }
}

$totalWall = ($Samples * $SampleSeconds)
$cpuShare = [ordered]@{}
foreach ($k in $perNameCpu.Keys) {
    $cpuShare[$k] = [math]::Round(100.0 * $perNameCpu[$k] / ($totalWall * 1000.0 * [Environment]::ProcessorCount), 2)
}
$wsByName = [ordered]@{}
foreach ($k in $perNameWs.Keys) {
    $wsByName[$k] = [math]::Round((Get-Median ([double[]]$perNameWs[$k])) / 1MB, 2)
}

$summary = [ordered]@{
    timestamp = (Get-Date).ToString('yyyy-MM-dd HH:mm:ss zzz')
    scenario = $Scenario
    launched = [bool]$Launch
    pid = $TargetPid
    exe = Get-DisplayPath $ExeMeasured
    startup_ms = $startupMs
    launch_note = $launchNote
    samples = $Samples
    sample_seconds = $SampleSeconds
    interval_ms = $IntervalMs
    process_names_observed = @($perNameWs.Keys)
    tree_working_set_mb = Get-Stat $agg.ws 1MB 2
    tree_private_mb = Get-Stat $agg.priv 1MB 2
    working_set_mb_by_process = $wsByName
    cpu_pct_of_total = Get-Stat $agg.cpu_pct 1.0 3
    cpu_pct_share_by_process = $cpuShare
    threads = Get-Stat $agg.threads 1.0 1
    handles = Get-Stat $agg.handles 1.0 1
    artifacts = Get-Artifacts $Version $ExeMeasured
    output_dir = (Split-Path $OutFull -Leaf)
}

$envInfo = Get-EnvInfo $Version
$utf8 = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText((Join-Path $OutFull 'env.json'), ($envInfo | ConvertTo-Json -Depth 8), $utf8)
[System.IO.File]::WriteAllText((Join-Path $OutFull 'samples.json'), (ConvertTo-Json -InputObject @($rawRows) -Depth 8), $utf8)
[System.IO.File]::WriteAllText((Join-Path $OutFull 'summary.json'), ($summary | ConvertTo-Json -Depth 8), $utf8)

if ($Started -and -not $Started.HasExited) {
    Stop-Process -Id $Started.Id -Force -ErrorAction SilentlyContinue
}

Write-Output ("scenario={0} pid={1} startup_ms={2} tree_ws_mb_med={3} tree_private_mb_med={4} cpu_pct_med={5}" -f `
    $summary.scenario, $summary.pid, $summary.startup_ms, $summary.tree_working_set_mb.median, $summary.tree_private_mb.median, $summary.cpu_pct_of_total.median)
Write-Output ("output={0}" -f $OutFull)
