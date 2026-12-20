$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8
$ids = @('ROOT\DISPLAY\0001')
$bad = 0
foreach ($id in $ids) {
  try {
    Disable-PnpDevice -InstanceId $id -Confirm:$false -ErrorAction Stop | Out-Null
  } catch {
    $bad++
    Write-Output ($id + '|error|' + [string]$_.Exception.Message)
    continue
  }
  $ok = $false
  $st = 'unknown'
  for ($i = 0; $i -lt 20; $i++) {
    Start-Sleep -Milliseconds 250
    $d = Get-PnpDevice -InstanceId $id -ErrorAction SilentlyContinue
    $st = if ($d) { [string]$d.Status } else { 'gone' }
    if (-not $d -or $st -ne 'OK') { $ok = $true; break }
  }
  if (-not $ok) { $bad++ }
  Write-Output ($id + '|' + $st)
}
if ($bad -gt 0) { exit 5 }
exit 0
