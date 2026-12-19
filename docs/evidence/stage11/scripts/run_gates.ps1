# Stage 11 gate capture (docs/evidence/stage11/gates).
# Reruns the 5 gate commands from rust/ with workspace TEMP/TMP, offline, and records real exit codes.
$ErrorActionPreference = 'Continue'
$repo = 'D:\dsh projects\droid-extend'
$rust = Join-Path $repo 'rust'
$out  = Join-Path $repo 'docs\evidence\stage11\gates'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$env:TEMP = Join-Path $rust 'target\tmp'
$env:TMP  = $env:TEMP
$utf8 = New-Object System.Text.UTF8Encoding($false)
Push-Location $rust
$steps = @(
  @('fmt',           @('fmt','--all','--','--check')),
  @('clippy',        @('clippy','--workspace','--all-targets','--offline','--','-D','warnings')),
  @('cargo-test',    @('test','--workspace','--all-targets','--offline')),
  @('xtask-check',   @('run','-q','-p','xtask','--offline','--','check')),
  @('verify-version',@('run','-q','-p','xtask','--offline','--','verify-version'))
)
$lines = New-Object System.Collections.Generic.List[string]
foreach ($s in $steps) {
  $name = $s[0]; $args2 = $s[1]
  $log = Join-Path $out ($name + '.txt')
  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  $linesOut = & cargo @args2 2>&1 | ForEach-Object { $_.ToString() }
  $code = $LASTEXITCODE
  $sw.Stop()
  [System.IO.File]::WriteAllLines($log, [string[]]$linesOut, $utf8)
  $bytes = (Get-Item $log).Length
  $entry = '{0}: exit={1} duration={2}s bytes={3}' -f $name, $code, ($sw.Elapsed.TotalSeconds.ToString('0.0')), $bytes
  $lines.Add($entry)
  Write-Output $entry
}
[System.IO.File]::WriteAllLines((Join-Path $out 'exitcodes.txt'), $lines, $utf8)
Pop-Location
Write-Output 'GATES_DONE'
