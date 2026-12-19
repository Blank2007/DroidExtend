#requires -Version 5.1
<#
.SYNOPSIS
  Stage 11 evidence index / inventory / summary / release-snapshot ZIP builder (PowerShell).
.DESCRIPTION
  Deterministic archive: entries are sorted, every ZIP entry gets the fixed timestamp
  1980-01-01T00:00:00Z and is deflated via .NET ZipArchive CompressionLevel Optimal.
  MANIFEST.sha256 lists every entry except itself as '<sha256>  <size:>10>  <rel>'.
  The generated EVIDENCE-INDEX.md, SUMMARY.md and INVENTORY.txt are hashed after they are
  written, so MANIFEST covers them too. Re-running overwrites the ZIP.
  Usage: pwsh -NoProfile -File docs/evidence/stage11/scripts/build_stage11_archive.ps1 [-Json] [-NoZip]
#>
[CmdletBinding()]
param([switch]$Json,[switch]$NoZip)
$ErrorActionPreference='Stop'
$Root=(Resolve-Path (Join-Path $PSScriptRoot '..\..\..\..')).Path
$EV='docs/evidence/stage11'
$ZipOut='dist/Stage11-Evidence-and-Release.zip'
$Fixed=[DateTimeOffset]::new(1980,1,1,0,0,0,[TimeSpan]::Zero)
$GeneratedAt=if($env:DX_STAGE11_NOW){$env:DX_STAGE11_NOW}else{'2026-12-19'}
$Head='9b92e4f'
$Required=@(
  'docs/阶段11-构建发版迁移与3.0.1.md',
  'docs/STAGE11_NATIVE_TOOLCHAIN_AND_3_0_1.en.md',
  'dist/notes-3.0.1.release.md',
  "$EV/EVIDENCE-INDEX.md", "$EV/INVENTORY.txt", "$EV/SUMMARY.md",
  "$EV/gates/exitcodes.txt", "$EV/build/artifact-check.txt", "$EV/verifier-report.md",
  "$EV/e2e/smoke.json", "$EV/minor1/registry_test.json",
  "$EV/real-device/real-full/summary.json", "$EV/real-device/real-full/round-all-final.log",
  "$EV/real-device/real-mirror-fix/real-mirror-fix.json",
  "$EV/real-device/stability/STABILITY.md", "$EV/real-device/stability/stability.json",
  "$EV/release/README.md", "$EV/scripts/run_gates.ps1"
)
$IncludeFiles=@(
  'docs/阶段11-构建发版迁移与3.0.1.md',
  'docs/STAGE11_NATIVE_TOOLCHAIN_AND_3_0_1.en.md',
  'dist/notes-3.0.1.release.md',
  'rust/xtask/src/main.rs', 'rust/xtask/src/build.rs', 'rust/xtask/src/release.rs',
  'rust/xtask/src/autorel.rs', 'rust/xtask/tests/stage9_packaging.rs',
  'rust/xtask/tests/vdd_install_cmd.rs', 'rust/xtask/Cargo.toml',
  'rust/dx-app/src/cli/gui.rs', 'rust/dx-shell/web/app.js', 'rust/Cargo.toml', 'rust/Cargo.lock',
  'android/AndroidManifest.xml', 'tools/installer/DroidExtend.iss',
  '.github/workflows/rust.yml', '.github/workflows/ci.yml',
  'AGENTS.md', 'README.md', 'README.en.md', 'docs/ADR.md', 'docs/ADR.en.md',
  'tools/toolchain.lock.json', '构建手机端 APK.bat', '第三方组件许可.txt'
)
$SkipParts=@('__pycache__','.git','target','dist')
$SkipExt=@('.pyc','.pyo')
function Get-Sha([string]$rel){ (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $Root $rel)).Hash.ToLower() }
function Get-Group([string]$rel){
  if($rel.StartsWith("$EV/gates/")){ return 'gates: 门禁日志（16:45–16:46 最终）' }
  if($rel.StartsWith("$EV/build/")){ return 'build: 产物/APK 对比/构建日志' }
  if($rel.StartsWith("$EV/e2e/")){ return 'e2e: 3.0.1 真窗冒烟' }
  if($rel.StartsWith("$EV/minor1/")){ return 'minor1: MINOR-1 真实注册表证据' }
  if($rel.StartsWith("$EV/real-device/real-full/")){ return 'real-device/real-full: 真机多轮完整回归（6 阶段 163/163，summary.json、round-all-final.log）' }
  if($rel.StartsWith("$EV/real-device/real-mirror-fix/")){ return 'real-device/real-mirror-fix: mirror 分辨率缺陷修复排查' }
  if($rel.StartsWith("$EV/real-device/touch-probe/")){ return 'real-device/touch-probe: 触摸关闭/重开排查' }
  if($rel.StartsWith("$EV/real-device/ui-probe/")){ return 'real-device/ui-probe: 设置页/复选框排查截图' }
  if($rel.StartsWith("$EV/real-device/stability/")){ return 'real-device/stability: 40 分钟 GUI 稳定性' }
  if($rel.StartsWith("$EV/real-device/")){ return 'real-device/real-device: 首轮真机回归（13:34）' }
  if($rel.StartsWith("$EV/release/")){ return 'release: 发布记录（发布后回填 release-record.md）' }
  if($rel.StartsWith("$EV/scripts/")){ return 'scripts: 门禁与归档脚本' }
  if($rel.StartsWith("$EV/")){ return 'evidence 顶层: 索引/摘要/独立验证报告' }
  if($rel.StartsWith('docs/')){ return '报告: 中文/英文验收报告' }
  if($rel.StartsWith('dist/')){ return '发布说明: notes-3.0.1.release.md' }
  return '冻结源文件: xtask/gui/app.js/Cargo/ISS/CI/文档'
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
$sum+='# Stage 11 Evidence Summary — DroidExtend 3.0.1'
$sum+=''
$sum+="生成：$GeneratedAt（DX_STAGE11_NOW）；仓库 HEAD ``$Head``（分支 rust-rewrite，阶段 11 改动未提交）；目标版本 3.0.1（稳定小版本，versionCode 77）。"
$sum+=''
$sum+=('归档载荷 {0} 个文件、{1:N0} 字节（不含 MANIFEST 与生成时自计的 INVENTORY）；生成文件 SUMMARY.md/EVIDENCE-INDEX.md/INVENTORY.txt 一并入包。' -f $payload.Count, $totalPayload)
$sum+=''
$sum+='| 分组 | 文件数 | 字节 |'
$sum+='|---|---|---|'
foreach($g in ($groups.Keys | Sort-Object)){ $b=($groups[$g] | ForEach-Object { $sizes[$_] } | Measure-Object -Sum).Sum; $sum+=('| {0} | {1} | {2:N0} |' -f $g,$groups[$g].Count,$b) }
$sum+=''
$sum+='## 关键结论（2026-12-19 17:35 冻结）'
$sum+=''
$sum+='- 最终门禁（16:45–16:46，`gates/exitcodes.txt` 5 项 exit=0）：fmt 0 B；clippy 216 B；cargo test 31 段 1,367 passed（95,241 B）；xtask check 39 suites 1,367 passed（99,476 B）；verify-version 65 B（3.0.1，vc77，24 处版本字面量）。'
$sum+='- 最终产物（16:44 `cargo xtask build all`，`build/artifact-check.txt`）：Setup 28,167,575 B `813D3ED0…8F41`；dx-app 4,889,600 B `EC40D388…E19D`；APK 157,987 B `16E12E67…D969`；idsig 5,638 B `A4418C57…ABF8`；notes 32,413 B `1F9ED244…FD9E`（17:27:55，134 行）。'
$sum+='- APK 与 3.0.0 `classes.dex` 字节一致；APK 副本重建同 SHA-256（验证员 13:23 副本证据）。'
$sum+='- 独立验证员 17:34 最终定稿 `verifier-report.md`（40,706 B，230 行，`8AEEAB04…399A`）：PASS（本地可验证范围，带边界），BLOCKER 0 / MAJOR 0；MINOR-1/2/3/4、GAP-1/3/4、UNVERIFIED-2 关闭；MINOR-5（发布前 docs/dist/索引/ZIP 刷新）由本次重建关闭；GAP-2、GAP-5、UNVERIFIED-1/3/4 开放（发布后回填）。验证员 14:14 独立门禁跑在最终 gui.rs（`CF0C2152…`），16:09 app.js 修复后的全门禁由 lead 16:45–16:46 复跑、验证员核对归档日志；未独立重建最终 Setup/最终 exe。'
$sum+='- 真机多轮完整回归 `real-device/real-full/`：6 阶段 163/163 通过（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22）。'
$sum+='- 40 分钟 GUI 稳定性 `real-device/stability/`（16 文件，555,864 B）：**PASS**——16:44:40 启动（16:44:41 窗口出现）、17:24:44 结束，2403.8 s；80/80 采样窗口存活/可响应，0 崩溃/无响应；RSS 26.44→27.19 MB（Δ +0.75 MB，峰 27.38，均 26.97）；CPU 均 0.86%（总 20.42 s）；交互 7/7，截图 8/8 非空白；`WM_CLOSE` exit 0 / 0.2 s、无残留、无运行时错误行；GAP-3 关闭。'
$sum+='- 发布：发布前快照；release commit/tag/URL、6 资产 SHA-256 与 CI 结论待发布后回填 docs 报告 §5.2 与 `release/release-record.md`。'
Write-Utf8Lf (Join-Path $evBase 'SUMMARY.md') $sum
# EVIDENCE-INDEX.md
$idx=@()
$idx+='# Stage 11 Evidence Index — DroidExtend 3.0.1'
$idx+=''
$idx+='阶段 11（原生工具链与 3.0.1）验收证据索引。由 `docs/evidence/stage11/scripts/build_stage11_archive.ps1` 生成。'
$idx+=''
$idx+='## 摘要'
$idx+=''
$idx+='| 项 | 值 |'
$idx+='|---|---|'
$idx+="| 生成时间 | $GeneratedAt |"
$idx+=('| 归档载荷文件数 | {0}（另有 SUMMARY.md、EVIDENCE-INDEX.md、INVENTORY.txt 与 MANIFEST.sha256） |' -f $payload.Count)
$idx+=('| 归档载荷总字节 | {0:N0} |' -f $totalPayload)
$idx+="| 仓库 HEAD | ``$Head``（分支 ``rust-rewrite``；阶段 11 改动未提交，发布后以 release commit 为准） |"
$idx+='| 目标版本 | 3.0.1（稳定小版本；versionCode 77；24 处版本字面量） |'
$idx+='| 独立验证 | `verifier-report.md`（17:34 最终定稿，40,706 B，230 行，SHA-256 `8AEEAB04…399A`，PASS（本地可验证范围，带边界），BLOCKER 0 / MAJOR 0） |'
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
$idx+='- 门禁：`gates/exitcodes.txt` 记录 fmt/clippy/cargo-test/xtask-check/verify-version 五项 exit=0；日志为 UTF-8，2026-12-19 16:45–16:46 最终运行（fmt 0 B、clippy 216 B、cargo-test 95,241 B / 31 段 1,367 passed、xtask-check 99,476 B / 39 suites 1,367 passed、verify-version 65 B / 24 literals）。'
$idx+='- 产物：`build/artifact-check.txt` 记录最终 16:44 产物（Setup 28,167,575 B `813D3ED0…8F41`、dx-app 4,889,600 B `EC40D388…19D`、APK 157,987 B `16E12E67…D969`、idsig 5,638 B `A4418C57…ABF8`、notes 32,413 B `1F9ED244…FD9E`）；旧 3.0.0 行保留作对照。'
$idx+='- APK：`build/apk-compare.txt` 证明 3.0.1 与 3.0.0 `classes.dex` 字节一致（116,872 B `b88c16f6…`）、28 条目、体积差 4,096 B；验证员副本重建同 SHA-256。'
$idx+='- e2e：`e2e/smoke.json` pass=true（10+8 项检查全 true，11 张 1322×988 非空白截图）；`minor1/registry_test.json` phase B 保留外来项通过；phase C 自动化未点中 UI 开关（GAP-1）已由真机 `real-full/` 的 `minor1` 22/22（显式 UI 开/关、非提权回退 `HKCU\Run`）关闭。'
$idx+='- 真机：`real-device/real-full/`（64 文件，16,085,542 B，`summary.json` 6 阶段 163/163、`round-all-final.log`、8 张手机截图）；排查证据 `real-device/real-mirror-fix/`（12）、`touch-probe/`（9）、`ui-probe/`（14）、`real-device/`（10）、`stability/`（40 分钟 GUI 稳定性 PASS 最终结果，16 文件 555,864 B，16:44:40–17:24:44）。'
$idx+='- 归档包：`dist/Stage11-Evidence-and-Release.zip`（固定时间戳 1980-01-01T00:00:00Z、.NET ZipArchive CompressionLevel Optimal / DEFLATE、MANIFEST.sha256 逐行 `<sha256>  <size:>10>  <rel>`）。发布前快照；发布后只回填 docs 与 `release/`，不重写该 ZIP。'
$idx+='- 索引文件本身也在归档包内；MANIFEST 涵盖除 MANIFEST 外的全部条目（含 SUMMARY.md、EVIDENCE-INDEX.md、INVENTORY.txt）。'
Write-Utf8Lf (Join-Path $evBase 'EVIDENCE-INDEX.md') $idx
# hashes of generated summary/index
foreach($n in 'SUMMARY.md','EVIDENCE-INDEX.md'){ $rel="$EV/$n"; $hashes[$rel]=(Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $evBase $n)).Hash.ToLower(); $sizes[$rel]=(Get-Item -LiteralPath (Join-Path $evBase $n)).Length }
# INVENTORY.txt (lists payload + summary + index; excludes itself and MANIFEST)
$inv=@('# Stage 11 INVENTORY — 归档条目（不含 INVENTORY.txt 自身与 MANIFEST.sha256）','')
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
$result.payload_manifest_note='MANIFEST covers payload + SUMMARY.md + EVIDENCE-INDEX.md + INVENTORY.txt'
if($Json){ $result | ConvertTo-Json -Compress -Depth 6 }
if($missing.Count -gt 0){ exit 2 } else { exit 0 }
