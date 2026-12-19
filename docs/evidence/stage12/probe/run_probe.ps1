$ErrorActionPreference = "Stop"
$base = "D:\probe_test\stage12-probe"
$out = Join-Path $base "out"
$logs = Join-Path $base "logs"
New-Item -ItemType Directory -Force -Path $logs | Out-Null
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE}_is1"
$defaultDir = Join-Path $env:LOCALAPPDATA "Programs\DroidExtendProbe12Default"
$targets = @((Join-Path $base "prev-install"), (Join-Path $base "explicit"), (Join-Path $base "old-valid"), $defaultDir, (Join-Path $base "out\matrix-target"))
foreach ($t in $targets) { if (Test-Path $t) { Remove-Item -Recurse -Force $t } }
if (Test-Path $key) { Remove-Item -Recurse -Force $key }
$results = @()
function Run-Case($name, $exe, $argList, $log) {
  $p = Start-Process -FilePath $exe -ArgumentList $argList -Wait -PassThru -WindowStyle Hidden
  $results += [pscustomobject]@{ case = $name; exit = $p.ExitCode; log = $log }
  Write-Output ("CASE " + $name + " exit=" + $p.ExitCode)
}
# 0: matrix
$log0 = Join-Path $logs "matrix.log"
Run-Case "matrix" (Join-Path $out "matrix-setup.exe") @("/VERYSILENT","/SUPPRESSMSGBOXES","/NORESTART",("/DIR=" + (Join-Path $base "out\matrix-target")),("/LOG=" + $log0)) $log0
# 1: old installer with /DIR=D:\
$log1 = Join-Path $logs "old-rootdir.log"
Run-Case "old_rootdir" (Join-Path $out "old-setup.exe") @("/VERYSILENT","/SUPPRESSMSGBOXES","/NORESTART","/DIR=D:\",("/LOG=" + $log1)) $log1
# 2: probe with /DIR=D:\ and registry previous install
New-Item -ItemType Directory -Force -Path (Join-Path $base "prev-install") | Out-Null
New-Item -ItemType Directory -Force -Path $key | Out-Null
Set-ItemProperty -Path $key -Name "Inno Setup: App Path" -Value (Join-Path $base "prev-install")
$log2 = Join-Path $logs "probe-rootdir-prev.log"
Run-Case "probe_rootdir_prev" (Join-Path $out "probe-setup.exe") @("/VERYSILENT","/SUPPRESSMSGBOXES","/NORESTART","/DIR=D:\",("/LOG=" + $log2)) $log2
# 3: probe with /DIR=D:\ and no registry previous install
Remove-Item -Recurse -Force $key
$log3 = Join-Path $logs "probe-rootdir-default.log"
Run-Case "probe_rootdir_default" (Join-Path $out "probe-setup.exe") @("/VERYSILENT","/SUPPRESSMSGBOXES","/NORESTART","/DIR=D:\",("/LOG=" + $log3)) $log3
# 4: probe with valid /DIR
$log4 = Join-Path $logs "probe-valid-dir.log"
Run-Case "probe_valid_dir" (Join-Path $out "probe-setup.exe") @("/VERYSILENT","/SUPPRESSMSGBOXES","/NORESTART",("/DIR=" + (Join-Path $base "explicit")),("/LOG=" + $log4)) $log4
# 5: old installer with valid /DIR (control)
$log5 = Join-Path $logs "old-valid-dir.log"
Run-Case "old_valid_dir" (Join-Path $out "old-setup.exe") @("/VERYSILENT","/SUPPRESSMSGBOXES","/NORESTART",("/DIR=" + (Join-Path $base "old-valid")),("/LOG=" + $log5)) $log5
# cleanup registry and default dir; keep installed evidence dirs
if (Test-Path $key) { Remove-Item -Recurse -Force $key }
if (Test-Path $defaultDir) { Write-Output ("DEFAULT_DIR_CREATED " + $defaultDir); Remove-Item -Recurse -Force $defaultDir } else { Write-Output "DEFAULT_DIR_NOT_CREATED" }
$results | ConvertTo-Json | Set-Content -Encoding UTF8 (Join-Path $base "results.json")
Write-Output "--- installed dirs ---"
foreach ($t in @((Join-Path $base "prev-install"), (Join-Path $base "explicit"), (Join-Path $base "old-valid"))) { if (Test-Path $t) { Write-Output ($t + " : " + ((Get-ChildItem $t | ForEach-Object Name) -join ",")) } else { Write-Output ($t + " : ABSENT") } }
Write-Output "--- log highlights ---"
foreach ($l in Get-ChildItem $logs -Filter *.log | Sort-Object Name) { Write-Output ("=== " + $l.Name + " (" + $l.Length + " B) ==="); Select-String -Path $l.FullName -Pattern "Ignoring unusable|full path with drive letter|must enter|Dest filename|Installation process succeeded|Setup command line|Need to restart|Message box|PROBE isusable" | ForEach-Object { Write-Output ("  " + $_.Line.Trim()) } }
