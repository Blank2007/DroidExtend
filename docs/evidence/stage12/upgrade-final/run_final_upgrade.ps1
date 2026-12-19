param(
    [Parameter(Mandatory=$true)][string]$Setup,
    [Parameter(Mandatory=$true)][string]$Log,
    [Parameter(Mandatory=$true)][string]$Result
)
$ErrorActionPreference = 'Stop'
$sw = [System.Diagnostics.Stopwatch]::StartNew()
try {
    $argList = @('/SILENT','/NORESTART','/DIR=D:\',('/LOG=' + $Log))
    $p = Start-Process -FilePath $Setup -ArgumentList $argList -Verb RunAs -PassThru -Wait
    $exit = $p.ExitCode
    $err = $null
} catch {
    $exit = -1
    $err = $_.Exception.Message
}
$sw.Stop()
$obj = [ordered]@{
    setup = $Setup
    exit = $exit
    seconds = [math]::Round($sw.Elapsed.TotalSeconds, 2)
    at = (Get-Date -Format 'yyyy-MM-ddTHH:mm:ss')
    error = $err
}
$obj | ConvertTo-Json | Out-File -FilePath $Result -Encoding utf8
Write-Output ($obj | ConvertTo-Json -Compress)
