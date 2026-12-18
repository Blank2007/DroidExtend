$ErrorActionPreference='Continue'
$root='D:\dsh projects\droid-extend'
$out=Join-Path $root 'tools\tmp\stage6-verify\gates_final'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$env:TEMP='D:\dsh projects\droid-extend\rust\target\tmp\verify'
$env:TMP=$env:TEMP
New-Item -ItemType Directory -Force -Path $env:TEMP | Out-Null
$env:PATH='C:\Users\15530\.cargo\bin;'+$env:PATH
$git='D:\dsh projects\.tools\git\cmd\git.exe'
if (-not (Test-Path $git)) { $git='D:\probe_test\git\cmd\git.exe' }
if (-not (Test-Path $git)) { $git='C:\Users\15530\.qoder\bin\git\cmd\git.exe' }
function Run-Gate($name, $cmd) {
  $sw=[System.Diagnostics.Stopwatch]::StartNew()
  Write-Output "=== GATE $name ==="
  $log=Join-Path $out ($name+'.log')
  Invoke-Expression ($cmd + ' *> "' + $log + '"')
  $rc=$LASTEXITCODE
  $sw.Stop()
  Write-Output "$name exit=$rc elapsed_ms=$($sw.ElapsedMilliseconds)"
  Add-Content -Path (Join-Path $out 'summary.txt') -Value "$name exit=$rc elapsed_ms=$($sw.ElapsedMilliseconds)"
}
"started $(Get-Date -Format o)" | Set-Content (Join-Path $out 'summary.txt')
Set-Location $root
& $git rev-parse HEAD *> (Join-Path $out 'git_head.txt')
& $git status --short --branch *> (Join-Path $out 'git_status_branch.txt')
& $git diff --stat *> (Join-Path $out 'git_diff_stat.txt')
& $git diff *> (Join-Path $out 'git_diff.patch')
& $git diff -- rust/Cargo.lock rust/dx-app/Cargo.toml rust/dx-input/Cargo.toml *> (Join-Path $out 'git_diff_deps.txt')
& $git diff --name-only *> (Join-Path $out 'git_diff_names.txt')
& $git ls-files --others --exclude-standard *> (Join-Path $out 'git_untracked.txt')
$h=(Get-FileHash (Join-Path $root 'rust\target\debug\dx-app.exe') -Algorithm SHA256).Hash.ToLower()
$fi=Get-Item (Join-Path $root 'rust\target\debug\dx-app.exe')
"exe sha256=$h size=$($fi.Length) mtime=$($fi.LastWriteTime.ToString('yyyy-MM-dd HH:mm:ss'))" | Tee-Object -FilePath (Join-Path $out 'exe.txt')
Get-ChildItem (Join-Path $root 'rust\dx-input\src\*.rs'),(Join-Path $root 'rust\dx-input\tests\*.rs'),(Join-Path $root 'rust\dx-session\src\session.rs'),(Join-Path $root 'rust\dx-app\src\cli\input.rs'),(Join-Path $root 'rust\dx-app\src\cli\session.rs'),(Join-Path $root 'rust\dx-app\src\cli.rs'),(Join-Path $root 'tests\test_touch_stage6.py'),(Join-Path $root 'tools\tmp\stage6-touch\e2e_touch.py'),(Join-Path $root 'tools\tmp\stage6-touch\old_reference.py') | ForEach-Object { '{0} {1} {2}' -f $_.LastWriteTime.ToString('yyyy-MM-dd HH:mm:ss'), $_.Length, $_.FullName } | Set-Content (Join-Path $out 'source_inventory.txt') -Encoding UTF8
Set-Location (Join-Path $root 'rust')
Run-Gate 'fmt' 'cargo fmt --all --check'
Run-Gate 'clippy' 'cargo clippy --workspace --all-targets --offline -- -D warnings'
Run-Gate 'test' 'cargo test --workspace --offline'
Run-Gate 'xtask' 'cargo xtask check'
"finished $(Get-Date -Format o)" | Add-Content -Path (Join-Path $out 'summary.txt')
