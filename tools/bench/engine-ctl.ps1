<#
DroidExtend dual-process split, phase 9: minimal Engine IPC control helper.

Speaks the real dx-engine-protocol wire format over the per-user named pipe
(`\\.\pipe\DroidExtend.Engine.<SID>[.<DX_INSTANCE_SUFFIX>]`): every frame is a
u32 little-endian length prefix followed by one UTF-8 JSON envelope. Only .NET
APIs available in PowerShell 5.1 are used, so the benchmark orchestrator can
drive the real Engine process (start/stop projection, read status, read logs)
without adding test-only commands to the product.

Dot-source to reuse the functions in a PowerShell session:

    . .\tools\bench\engine-ctl.ps1
    $conn = Connect-EnginePipe -Suffix bench
    (Invoke-EngineUiAct -Conn $conn -Name 'start').data
    Close-EnginePipe $conn

Or run as a CLI:

    powershell -ExecutionPolicy Bypass -File tools\bench\engine-ctl.ps1 -Action status -Suffix bench

The helper is a benchmark tool, not a UI: it sends `hello` first (required by
the Engine) with an empty capability list and the 1.0 protocol version.
#>
[CmdletBinding()]
param(
    [ValidateSet('', 'start', 'stop', 'status', 'snapshot', 'ui_snapshot', 'logs', 'shutdown', 'raw')]
    [string]$Action = '',
    [string]$Suffix = 'bench',
    [string]$Pipe = '',
    [string]$Method = '',
    [string]$ParamsJson = '',
    [int]$TimeoutMs = 5000,
    [string]$ClientName = 'dx-bench-ctl',
    [string]$ClientVersion = '3.3.2',
    [int]$LogLimit = 50
)

function Get-DroidExtendSid {
    return [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
}

function Get-EnginePipeName {
    param([string]$Suffix = '', [string]$Pipe = '')
    if ($Pipe) { return $Pipe }
    $sid = Get-DroidExtendSid
    if ($Suffix) { return ('\\.\pipe\DroidExtend.Engine.{0}.{1}' -f $sid, $Suffix) }
    return ('\\.\pipe\DroidExtend.Engine.{0}' -f $sid)
}

function Read-EngineExact {
    param($Stream, [int]$Count, [int]$TimeoutMs = 5000)
    $buf = New-Object byte[] $Count
    $off = 0
    $deadline = (Get-Date).AddMilliseconds($TimeoutMs)
    while ($off -lt $Count) {
        $remaining = [int](($deadline - (Get-Date)).TotalMilliseconds)
        if ($remaining -le 0) { throw "timed out reading $Count bytes from the Engine pipe" }
        $task = $Stream.ReadAsync($buf, $off, $Count - $off)
        if (-not $task.Wait($remaining)) { throw "timed out reading $Count bytes from the Engine pipe" }
        $n = $task.Result
        if ($n -le 0) { throw 'the Engine closed the pipe' }
        $off += $n
    }
    return ,$buf
}

function Write-EngineFrame {
    param($Stream, $Object)
    $json = $Object | ConvertTo-Json -Depth 12 -Compress
    $bytes = [System.Text.Encoding]::UTF8.GetBytes($json)
    $len = [BitConverter]::GetBytes([uint32]$bytes.Length)
    $Stream.Write($len, 0, 4)
    $Stream.Write($bytes, 0, $bytes.Length)
    $Stream.Flush()
}

function Read-EngineFrame {
    param($Stream, [int]$TimeoutMs = 5000)
    $header = Read-EngineExact -Stream $Stream -Count 4 -TimeoutMs $TimeoutMs
    $length = [BitConverter]::ToUInt32($header, 0)
    if ($length -eq 0 -or $length -gt 16777216) { throw "invalid Engine frame length $length" }
    $body = Read-EngineExact -Stream $Stream -Count ([int]$length) -TimeoutMs $TimeoutMs
    $text = [System.Text.Encoding]::UTF8.GetString($body)
    return ($text | ConvertFrom-Json)
}

function Invoke-EngineRpc {
    param($Conn, [string]$Method, $Params = $null, [int]$TimeoutMs = 5000)
    $id = [uint64]$Conn.NextId
    $Conn.NextId = $id + 1
    $payload = @{ method = $Method }
    if ($null -ne $Params) { $payload['params'] = $Params }
    $env = [ordered]@{
        protocol_version = '1.0'
        request_id = $id
        kind = 'request'
        payload = $payload
    }
    Write-EngineFrame -Stream $Conn.Stream -Object $env
    $deadline = (Get-Date).AddMilliseconds($TimeoutMs)
    while ($true) {
        $remaining = [int](($deadline - (Get-Date)).TotalMilliseconds)
        if ($remaining -le 0) { throw "timed out waiting for the response to $Method (request_id=$id)" }
        $frame = Read-EngineFrame -Stream $Conn.Stream -TimeoutMs $remaining
        if ($frame.kind -eq 'event') { continue }
        if ($frame.kind -eq 'response' -and [uint64]$frame.request_id -eq $id) { return $frame.payload }
    }
}

function Invoke-EngineUiAct {
    param($Conn, [string]$Name, $Payload = @{}, [int]$TimeoutMs = 15000)
    return Invoke-EngineRpc -Conn $Conn -Method 'ui_act' -Params @{ name = $Name; payload = $Payload } -TimeoutMs $TimeoutMs
}

function Connect-EnginePipe {
    param(
        [string]$Pipe = '',
        [string]$Suffix = '',
        [int]$TimeoutMs = 3000,
        [string]$ClientName = 'dx-bench-ctl',
        [string]$ClientVersion = '3.3.2'
    )
    $name = Get-EnginePipeName -Suffix $Suffix -Pipe $Pipe
    $prefix = '\\.\pipe\'
    if (-not $name.StartsWith($prefix)) { throw "not a pipe path: $name" }
    $pipeName = $name.Substring($prefix.Length)
    $stream = New-Object System.IO.Pipes.NamedPipeClientStream('.', $pipeName, [System.IO.Pipes.PipeDirection]::InOut, [System.IO.Pipes.PipeOptions]::None)
    try {
        $stream.Connect($TimeoutMs)
        $conn = [pscustomobject]@{ Pipe = $name; Stream = $stream; NextId = 1; Hello = $null }
        $helloParams = @{
            client = @{ name = $ClientName; version = $ClientVersion; pid = $PID }
            capabilities = @()
            protocol_version = @{ major = 1; minor = 0 }
        }
        $conn.Hello = Invoke-EngineRpc -Conn $conn -Method 'hello' -Params $helloParams -TimeoutMs $TimeoutMs
        return $conn
    } catch {
        $stream.Dispose()
        throw
    }
}

function Close-EnginePipe {
    param($Conn)
    if ($Conn -and $Conn.Stream) {
        try { $Conn.Stream.Dispose() } catch { }
    }
}

if ($Action -ne '') {
    $conn = Connect-EnginePipe -Pipe $Pipe -Suffix $Suffix -TimeoutMs $TimeoutMs -ClientName $ClientName -ClientVersion $ClientVersion
    try {
        switch ($Action) {
            'start' { $r = Invoke-EngineUiAct -Conn $conn -Name 'start' -TimeoutMs 15000 }
            'stop' { $r = Invoke-EngineUiAct -Conn $conn -Name 'stop' -TimeoutMs 15000 }
            'status' { $r = Invoke-EngineRpc -Conn $conn -Method 'engine_status' -TimeoutMs $TimeoutMs }
            'snapshot' { $r = Invoke-EngineRpc -Conn $conn -Method 'snapshot' -TimeoutMs $TimeoutMs }
            'ui_snapshot' { $r = Invoke-EngineRpc -Conn $conn -Method 'ui_snapshot' -TimeoutMs $TimeoutMs }
            'logs' { $r = Invoke-EngineRpc -Conn $conn -Method 'logs_get' -Params @{ limit = $LogLimit } -TimeoutMs $TimeoutMs }
            'shutdown' { $r = Invoke-EngineRpc -Conn $conn -Method 'engine_shutdown' -Params @{ reason = 'user_quit'; grace_ms = 1000 } -TimeoutMs $TimeoutMs }
            'raw' {
                $p = $null
                if ($ParamsJson -ne '') { $p = $ParamsJson | ConvertFrom-Json }
                $r = Invoke-EngineRpc -Conn $conn -Method $Method -Params $p -TimeoutMs $TimeoutMs
            }
        }
        $r | ConvertTo-Json -Depth 12
    } finally { Close-EnginePipe $conn }
}
