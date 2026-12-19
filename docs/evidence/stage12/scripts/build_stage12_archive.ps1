#requires -Version 5.1
<#
.SYNOPSIS
  Stage 12 evidence index / inventory / summary / release-snapshot ZIP builder (PowerShell).
.DESCRIPTION
  Deterministic archive: entries are sorted, every ZIP entry gets the fixed timestamp
  1980-01-01T00:00:00Z and is deflated via .NET ZipArchive CompressionLevel Optimal.
  MANIFEST.sha256 lists every entry except itself as '<sha256>  <size:>10>  <rel>'.
  Re-running overwrites the ZIP and the generated EVIDENCE-INDEX.md, SUMMARY.md and INVENTORY.txt.
  Usage: powershell -NoProfile -ExecutionPolicy Bypass -File docs/evidence/stage12/scripts/build_stage12_archive.ps1 [-Json] [-NoZip]
#>
[CmdletBinding()]
param([switch]$Json,[switch]$NoZip)
$ErrorActionPreference='Stop'
$Root=(Resolve-Path (Join-Path $PSScriptRoot '..\..\..\..')).Path
$EV='docs/evidence/stage12'
$ZipOut='dist/Stage12-Evidence-and-Release.zip'
$Fixed=[DateTimeOffset]::new(1980,1,1,0,0,0,[TimeSpan]::Zero)
$GeneratedAt=if($env:DX_STAGE12_NOW){$env:DX_STAGE12_NOW}else{'2026-12-19'}
$Head='893f2e9'
$Required=@(
  'docs/阶段12-修复2.4.9应用内更新失败与3.0.2.md',
  'docs/STAGE12_FIX_2_4_9_IN_APP_UPDATE_AND_3_0_2.en.md',
  'dist/notes-3.0.2.release.md',
  "$EV/EVIDENCE-INDEX.md", "$EV/INVENTORY.txt", "$EV/SUMMARY.md",
  "$EV/gates/exitcodes.txt", "$EV/build/artifact-hashes.txt", "$EV/verifier-report.md",
  "$EV/probe/results.json", "$EV/upgrade-final/run-result-final.json",
  "$EV/release/README.md", "$EV/scripts/build_stage12_archive.ps1"
)
$IncludeFiles=@(
  'docs/阶段12-修复2.4.9应用内更新失败与3.0.2.md',
  'docs/STAGE12_FIX_2_4_9_IN_APP_UPDATE_AND_3_0_2.en.md',
  'dist/notes-3.0.2.release.md',
  'rust/xtask/src/main.rs', 'rust/xtask/src/build.rs', 'rust/xtask/src/release.rs',
  'rust/xtask/src/autorel.rs', 'rust/xtask/tests/stage9_packaging.rs',
  'rust/xtask/tests/vdd_install_cmd.rs', 'rust/xtask/Cargo.toml',
  'rust/Cargo.toml', 'rust/Cargo.lock', 'android/AndroidManifest.xml',
  'tools/installer/DroidExtend.iss', '.github/workflows/rust.yml', '.github/workflows/ci.yml',
  'AGENTS.md', 'README.md', 'README.en.md', 'docs/ADR.md', 'docs/ADR.en.md',
  '开发日志.md', 'CHANGELOG.en.md', 'tools/toolchain.lock.json', '第三方组件许可.txt'
)
$SkipParts=@('__pycache__','.git','target','dist')
$SkipExt=@('.pyc','.pyo','.tmp')
function Get-Sha([string]$rel){ (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $Root $rel)).Hash.ToLower() }
function Get-Group([string]$rel){
  if($rel.StartsWith("$EV/gates/")){ return 'gates: 门禁日志（20:26–20:28 首跑与 20:48 冻结后复跑）' }
  if($rel.StartsWith("$EV/build/")){ return 'build: 产物哈希/APK 可复现/构建日志' }
  if($rel.StartsWith("$EV/probe/")){ return 'probe: 安装器 /DIR 盘符根低权限探针（6 场景 + 19 路径规则）' }
  if($rel.StartsWith("$EV/upgrade-final/")){ return 'upgrade-final: 最终冻结 Setup 真实 2.4.9→3.0.2 升级与冒烟' }
  if($rel.StartsWith("$EV/upgrade/")){ return 'upgrade: 19:58 早期构建真实 2.4.9→3.0.2 升级与冒烟' }
  if($rel.StartsWith("$EV/release/")){ return 'release: 发布记录（发布后回填 release-record.md）' }
  if($rel.StartsWith("$EV/scripts/")){ return 'scripts: 归档脚本' }
  if($rel.StartsWith("$EV/")){ return 'evidence 顶层: 索引/摘要/复核报告' }
  if($rel.StartsWith('docs/')){ return '报告: 中文/英文验收报告' }
  if($rel.StartsWith('dist/')){ return '发布说明: notes-3.0.2.release.md' }
  return '冻结源文件: xtask/Cargo/ISS/CI/ADR/README/日志/许可'
}
function Write-Utf8Lf([string]$path,[string[]]$lines){ [IO.File]::WriteAllText($path, (($lines -join "`n") + "`n"), [Text.UTF8Encoding]::new($false)) }
$Generated=@('EVIDENCE-INDEX.md','INVENTORY.txt','SUMMARY.md','MANIFEST.sha256')
$payload=New-Object System.Collections.Generic.List[string]
foreach($rel in $IncludeFiles){ if(Test-Path -LiteralPath (Join-Path $Root $rel) -PathType Leaf){ $payload.Add($rel) } }
$evBase=Join-Path $Root $EV
Get-ChildItem -LiteralPath $evBase -Recurse -File | ForEach-Object {
  $rel=$_.FullName.Substring($Root.Length+1).Replace('\','/')
  $name=$_.Name
  if($Generated -contains $name){ return }
  foreach($p in $SkipParts){ if(($rel.Split('/')) -contains $p){ return } }
  if($SkipExt -contains $_.Extension.ToLower()){ return }
  $payload.Add($rel)
}
$payload=@($payload | Sort-Object -Unique)
$hashes=@{}; $sizes=@{}
foreach($rel in $payload){ $hashes[$rel]=Get-Sha $rel; $sizes[$rel]=(Get-Item -LiteralPath (Join-Path $Root $rel)).Length }
$totalPayload=($payload | ForEach-Object { $sizes[$_] } | Measure-Object -Sum).Sum
$groups=@{}
foreach($rel in $payload){ $g=Get-Group $rel; if(-not $groups.ContainsKey($g)){ $groups[$g]=New-Object System.Collections.Generic.List[string] }; $groups[$g].Add($rel) }
# SUMMARY.md
$sum=@()
$sum+='# Stage 12 Evidence Summary — DroidExtend 3.0.2'
$sum+=''
$sum+="生成：$GeneratedAt（DX_STAGE12_NOW）；仓库 HEAD ``$Head``（分支 rust-rewrite，阶段 12 改动未提交）；目标版本 3.0.2（热修正式版，versionCode 78）。"
$sum+=''
$sum+=('归档载荷 {0} 个文件、{1:N0} 字节（不含 MANIFEST 与生成时自计的 INVENTORY）；生成文件 SUMMARY.md/EVIDENCE-INDEX.md/INVENTORY.txt 一并入包。' -f $payload.Count, $totalPayload)
$sum+=''
$sum+='| 分组 | 文件数 | 字节 |'
$sum+='|---|---|---|'
foreach($g in ($groups.Keys | Sort-Object)){ $b=($groups[$g] | ForEach-Object { $sizes[$_] } | Measure-Object -Sum).Sum; $sum+=('| {0} | {1} | {2:N0} |' -f $g,$groups[$g].Count,$b) }
$sum+=''
$sum+='## 关键结论（2026-12-19 20:48 冻结，发布前）'
$sum+=''
$sum+='- 缺陷：2.4.9 应用内更新到 3.0.1 报 InvalidPath（`/DIR=D:\`；2.4.2-beta2 起 WebUI 版 `dirname(HOST)` 得盘符根）。修复：`tools/installer/DroidExtend.iss` `[Code] InitializeWizard` 容错并回退旧安装目录/默认目录（ADR-014）。'
$sum+='- 门禁（20:26–20:28 首跑、20:48 冻结后复跑，`gates/exitcodes.txt` 6 项 exit=0）：fmt 0 B；clippy 72 B；cargo test 31 套件 1,371 passed；xtask check 39 suites 1,371 passed；verify-version 65 B（3.0.2，vc78，24 字面量）；en-locale 通过。'
$sum+='- 冻结构建（20:37:17，`build/build-all-final.txt`）：`cargo xtask build all` → Setup 28,164,666 B `6e5b974f…4943`、APK 157,987 B `e7f0adda…61f3`（vc78/3.0.2，clean copy 重建同 SHA）、dx-app 4,889,600 B `1e177f74…04a7`（--version 3.0.2）。'
$sum+='- 探针（`probe/`，低权限独立 AppId）：旧 ISS `/VERYSILENT /DIR=D:\` exit 1（`You must enter a full path with drive letter`）；热修 `/DIR=D:\` 有旧注册表 → 旧路径 exit 0、无旧注册表 → 默认 per-user 目录 exit 0；合法 `/DIR=` 两种 ISS 均 exit 0；19/19 路径规则一致。'
$sum+='- 真实升级（`upgrade/`、`upgrade-final/`）：19:58 早期构建 20.28 s exit 0；20:40:39–20:40:43 最终冻结 Setup 6.12 s exit 0（用户点 UAC）——`Ignoring unusable /DIR value "D:\"; installing to "D:\DroidExtend" instead.`、`Installation process succeeded.`；`_internal` 删除、文件 153→35、settings.json 一致、`unins000.dat` 533,399→17,961 B；升级后冒烟 9/9 PASS。'
$sum+='- 复核：`verifier-report.md`（lead 复核，非第三方独立；14,919 B / `26934d5c…`）PASS（带边界），BLOCKER 0 / MAJOR 0；GAP 2（真实 UAC 由用户点击、冻结 Setup 内 README 为 20:34 快照）、UNVERIFIED 3。'
$sum+='- 发布：发布前快照；release commit/tag/URL、6 资产 SHA256 与 CI 结论发布后回填 docs 报告 §5.2、`release/release-record.md` 与开发日志 §78，不重写本 ZIP。'
Write-Utf8Lf (Join-Path $evBase 'SUMMARY.md') $sum
# EVIDENCE-INDEX.md
$idx=@()
$idx+='# Stage 12 Evidence Index — DroidExtend 3.0.2'
$idx+=''
$idx+='阶段 12（修复 2.4.9 应用内更新 InvalidPath 与 3.0.2 热修）验收证据索引。由 `docs/evidence/stage12/scripts/build_stage12_archive.ps1` 生成。'
$idx+=''
$idx+='## 摘要'
$idx+=''
$idx+='| 项 | 值 |'
$idx+='|---|---|'
$idx+="| 生成时间 | $GeneratedAt |"
$idx+=('| 归档载荷文件数 | {0}（另有 SUMMARY.md、EVIDENCE-INDEX.md、INVENTORY.txt 与 MANIFEST.sha256） |' -f $payload.Count)
$idx+=('| 归档载荷总字节 | {0:N0} |' -f $totalPayload)
$idx+="| 仓库 HEAD | ``$Head``（分支 ``rust-rewrite``；阶段 12 改动未提交，发布后以 release commit 为准） |"
$idx+='| 目标版本 | 3.0.2（热修正式版；versionCode 78；24 处版本字面量） |'
$idx+='| 复核 | `verifier-report.md`（lead 复核，14,919 B，`26934d5c…`，PASS（带边界），BLOCKER 0 / MAJOR 0） |'
$idx+='| 发布事实 | 发布前快照；发布后回填 docs 报告 §5.2 与 `release/release-record.md` |'
$idx+=''
$idx+='## 分组统计'
$idx+=''
$idx+='| 分组 | 文件数 | 字节 |'
$idx+='|---|---|---|'
foreach($g in ($groups.Keys | Sort-Object)){ $b=($groups[$g] | ForEach-Object { $sizes[$_] } | Measure-Object -Sum).Sum; $idx+=('| {0} | {1} | {2:N0} |' -f $g,$groups[$g].Count,$b) }
$idx+=''
foreach($g in ($groups.Keys | Sort-Object)){
  $idx+="## $g"
  $idx+=''
  $idx+='| 文件 | 字节 | SHA-256 |'
  $idx+='|---|---|---|'
  foreach($rel in $groups[$g]){ $idx+=('| `{0}` | {1:N0} | `{2}` |' -f $rel,$sizes[$rel],$hashes[$rel]) }
  $idx+=''
}
$idx+='## 对账与说明'
$idx+=''
$idx+='- 门禁：`gates/exitcodes.txt` 6 项 exit=0（fmt/clippy/cargo-test/xtask-check/verify-version/en-locale-test）加冻结构建记录；20:26–20:28 首跑、20:48 冻结后复跑（build-all 不再重跑以保冻结 hash，见 20:37:17 `build/build-all-final.txt`）。'
$idx+='- 产物：`build/artifact-hashes.txt` 记录 Setup 28,164,666 B `6e5b974f…4943`、APK 157,987 B `e7f0adda…61f3`、dx-app 4,889,600 B `1e177f74…04a7`、notes 24,957 B `823badd2…197a6b`；`build/apk-repro-build.txt` 证明 clean copy 重建 APK 同 SHA；`build/apk-badging.txt`、`build/apksigner.txt`、`build/exe-version.txt` 为独立核对。'
$idx+='- 探针：`probe/README.md` + `results.json` + `logs/`（6 场景）；`probe/matrix.iss` 19/19 路径规则。'
$idx+='- 真实升级：`upgrade/`（19:58 早期构建）、`upgrade-final/`（20:40 最终冻结包；`run-result-final.json`、`real-install-final.log`、`before.json`/`after.json`/`upgrade-analysis.json`、`evidence/` 9/9 冒烟）。'
$idx+='- 归档包：`dist/Stage12-Evidence-and-Release.zip`（固定时间戳 1980-01-01T00:00:00Z、.NET ZipArchive CompressionLevel Optimal / DEFLATE、MANIFEST.sha256 逐行 `<sha256>  <size:>10>  <rel>`）。发布前快照；发布后只回填 docs 与 `release/`，不重写该 ZIP。'
$idx+='- 索引文件本身也在归档包内；MANIFEST 涵盖除 MANIFEST 外的全部条目（含 SUMMARY.md、EVIDENCE-INDEX.md、INVENTORY.txt）。'
Write-Utf8Lf (Join-Path $evBase 'EVIDENCE-INDEX.md') $idx
foreach($n in 'SUMMARY.md','EVIDENCE-INDEX.md'){ $rel="$EV/$n"; $hashes[$rel]=(Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $evBase $n)).Hash.ToLower(); $sizes[$rel]=(Get-Item -LiteralPath (Join-Path $evBase $n)).Length }
# INVENTORY.txt
$inv=@('# Stage 12 INVENTORY — 归档条目（不含 INVENTORY.txt 自身与 MANIFEST.sha256）','')
$inv+=("# generated=$GeneratedAt files={0} bytes={1}" -f ($payload.Count+2), ($totalPayload + $sizes["$EV/SUMMARY.md"] + $sizes["$EV/EVIDENCE-INDEX.md"]))
$invList=@($payload) + @("$EV/SUMMARY.md","$EV/EVIDENCE-INDEX.md") | Sort-Object -Unique
foreach($rel in $invList){ $inv+=('{0}  {1,10}  {2}' -f $hashes[$rel],$sizes[$rel],$rel) }
Write-Utf8Lf (Join-Path $evBase 'INVENTORY.txt') $inv
$invRel="$EV/INVENTORY.txt"; $hashes[$invRel]=(Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $evBase 'INVENTORY.txt')).Hash.ToLower(); $sizes[$invRel]=(Get-Item -LiteralPath (Join-Path $evBase 'INVENTORY.txt')).Length
$entries=@(@($payload) + @("$EV/SUMMARY.md","$EV/EVIDENCE-INDEX.md",$invRel) | Sort-Object -Unique)
$missing=@($Required | Where-Object { -not (Test-Path -LiteralPath (Join-Path $Root $_) -PathType Leaf) })
$result=[ordered]@{ok=($missing.Count -eq 0); payload_files=$payload.Count; payload_bytes=[int64]$totalPayload; entries_total=($entries.Count+1); missing_required=$missing; generated_at=$GeneratedAt; head=$Head}
if($NoZip){ if($Json){ $result | ConvertTo-Json -Compress -Depth 6 }; if($missing.Count -gt 0){ exit 2 } else { exit 0 } }
$zpath=Join-Path $Root $ZipOut
New-Item -ItemType Directory -Force -Path (Split-Path $zpath -Parent) | Out-Null
$manifest=@(); foreach($rel in $entries){ $manifest+=('{0}  {1,10}  {2}' -f $hashes[$rel],$sizes[$rel],$rel) }
$manifestText=($manifest -join "`n") + "`n"
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$fs=[IO.File]::Open($zpath,[IO.FileMode]::Create)
$zip=New-Object System.IO.Compression.ZipArchive($fs,[System.IO.Compression.ZipArchiveMode]::Create,$false)
try{
  foreach($rel in (@($entries) + @('MANIFEST.sha256'))){
    $entry=$zip.CreateEntry($rel,[System.IO.Compression.CompressionLevel]::Optimal)
    $entry.LastWriteTime=$Fixed
    $stream=$entry.Open()
    try{
      if($rel -eq 'MANIFEST.sha256'){ $bytes=[Text.Encoding]::UTF8.GetBytes($manifestText) } else { $bytes=[IO.File]::ReadAllBytes((Join-Path $Root $rel)) }
      $stream.Write($bytes,0,$bytes.Length)
    } finally { $stream.Dispose() }
  }
} finally { $zip.Dispose(); $fs.Dispose() }
$result.zip=$ZipOut
$result.zip_bytes=(Get-Item -LiteralPath $zpath).Length
$result.zip_sha256=(Get-FileHash -Algorithm SHA256 -LiteralPath $zpath).Hash.ToUpper()
if($Json){ $result | ConvertTo-Json -Compress -Depth 6 }
if($missing.Count -gt 0){ exit 2 } else { exit 0 }
