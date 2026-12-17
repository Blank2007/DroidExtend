# Install the Virtual Display Driver (VDD 25.7.23, SignPath-signed) - must run ELEVATED.
# Creates C:\VirtualDisplayDriver, drops in vdd_settings.xml, trusts the catalog signer,
# then root-enumerates + installs the device with nefcon.
#
# The mode table lives in ONE place: tools\vdd\vdd25\VirtualDisplayDriver\vdd_settings.xml.
# It is copied here together with the driver binaries and is what the driver reads when its
# device node starts.  Keep it broad - DroidExtend reads the phone's native resolution over
# adb and picks the closest entry, so more entries mean less black bar on the phone.
#
# RELOCATABLE: every path below defaults to whatever sits next to THIS file, so the script
# works from a source checkout, from {app}\tools of an installed copy, and from the
# spaceless %TEMP% copy the GUI makes before elevating.  The GUI always passes -Src / -Nef /
# -Log explicitly anyway; the defaults only matter for a hand-run.
param(
    [string]$Src  = (Join-Path $PSScriptRoot 'vdd\vdd25\VirtualDisplayDriver'),
    [string]$Nef  = (Join-Path $PSScriptRoot 'vdd\nefcon\x64\nefconw.exe'),
    [string]$Dest = 'C:\VirtualDisplayDriver',
    [string]$Log  = (Join-Path $PSScriptRoot 'vdd\install.log')
)
$ErrorActionPreference = 'Continue'
$CLASSGUID = '4D36E968-E325-11CE-BFC1-08002BE10318'
$HWID      = 'Root\MttVDD'

# ---- ownership: HardwareIds Root\MttVDD only (ADR-006) ---------------------
# MttVDD.inf declares the hardware id Root\MttVDD.  The device node's instance
# id is ROOT\DISPLAY\ plus a free index (ROOT\DISPLAY\0000, 0001, ...) that other
# virtual display adapters (GameViewer, MuMu, Parsec, ...) also occupy, and
# several of them are called "... Virtual Display Adapter" too.  So neither
# the instance id nor FriendlyName proves ownership: only an exact HardwareIds
# token Root\MttVDD does.  Test-MttVddHardwareId is the single ownership
# predicate; Get-MttVddDevice returns only the Display-class devices that pass it.
function Test-MttVddHardwareId {
    param([string[]]$HardwareIds)
    foreach ($id in @($HardwareIds)) {
        if ($null -eq $id) { continue }
        # Full-token, case-insensitive: Root\MttVDD matches; Root\MttVDD2,
        # Root\MttVDD\foo, Root\MuMuIddDriver, Root\GameViewerIddDriver do not.
        if ([string]::Equals([string]$id, $HWID, [StringComparison]::OrdinalIgnoreCase)) { return $true }
    }
    return $false
}

function Get-MttVddDevice {
    # All Display-class PnP devices whose HardwareIds contain exactly Root\MttVDD.
    # Never filters on FriendlyName, InstanceId or a "Virtual Display" name.
    $owned = @()
    $devices = @(Get-PnpDevice -Class Display -ErrorAction SilentlyContinue)
    foreach ($d in $devices) {
        if ($null -eq $d) { continue }
        $ids = @()
        try {
            $prop = Get-PnpDeviceProperty -InstanceId $d.InstanceId -KeyName 'DEVPKEY_Device_HardwareIds' -ErrorAction SilentlyContinue
            if ($prop -and $null -ne $prop.Data) { $ids = @($prop.Data) }
        } catch {
            # No readable HardwareIds -> ownership cannot be proven -> not ours.
            $ids = @()
        }
        if (Test-MttVddHardwareId -HardwareIds $ids) {
            $owned += [pscustomobject]@{
                InstanceId   = [string]$d.InstanceId
                Status       = [string]$d.Status
                FriendlyName = [string]$d.FriendlyName
                HardwareIds  = ($ids -join ';')
            }
        }
    }
    return $owned
}

function Log([string]$m) {
    $s = (Get-Date -Format 'HH:mm:ss') + '  ' + $m
    Write-Host $s
    # -ErrorAction Stop + a real catch: Add-Content only raises a NON-terminating error by
    # default, which the old empty `catch {}` swallowed, so failures went unreported.
    try {
        Add-Content -LiteralPath $Log -Value $s -Encoding UTF8 -ErrorAction Stop
    } catch {
        Write-Warning ('could not append to ' + $Log + ': ' + $_.Exception.Message)
    }
}

# Add-Content never creates the parent directory.  The log is the ONLY channel the GUI can
# read (an elevated child gets its own console, so its stdout is lost), hence: make sure the
# directory exists before the first Log call, and never let a bad $Log kill the install.
try {
    $logDir = Split-Path -Parent $Log
    if ($logDir -and -not (Test-Path -LiteralPath $logDir)) {
        New-Item -ItemType Directory -Force -Path $logDir | Out-Null
    }
} catch {
    Write-Warning ('could not create log directory for ' + $Log + ': ' + $_.Exception.Message)
}

Log '=== VDD install start ==='
# Print every path up front: this is what makes a remote bug report actionable.
Log ('PSScriptRoot = ' + $PSScriptRoot)
Log ('Src  = ' + $Src)
Log ('Nef  = ' + $Nef)
Log ('Dest = ' + $Dest)
Log ('Log  = ' + $Log)

$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
$admin = $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
Log "elevated = $admin"
if (-not $admin) { Log 'ERROR: not elevated'; exit 2 }

# Validate BOTH inputs before touching anything, so a missing file fails in one second
# instead of after the driver has already been half-staged.
if (-not (Test-Path -LiteralPath $Src)) {
    Log ('ERROR: driver source folder missing: ' + $Src)
    Log '  expected the "vdd" folder to sit next to vdd_install.ps1; pass -Src to override'
    exit 3
}
if (-not (Test-Path -LiteralPath $Nef)) {
    Log ('ERROR: nefcon missing: ' + $Nef)
    Log '  expected "vdd\nefcon\x64\nefconw.exe" next to vdd_install.ps1; pass -Nef to override'
    exit 3
}

# ---- 1. stage driver + settings into C:\VirtualDisplayDriver -----------------
New-Item -ItemType Directory -Force -Path $Dest | Out-Null
# -LiteralPath on the source: a path with [ ] or wildcard characters must not be globbed.
# Copy-Item through the pipeline raises a NON-terminating error on failure, so the file
# count below is the real proof that something landed - never trust "it did not throw".
# 1.9.1 -- the file about to be overwritten may hold sizes the user added by
# hand (the custom-resolution work of 1.8.2 writes extra <resolution> rows), so
# keep the current one next to it first.  Uninstall deliberately leaves that
# file alone; a re-install must not silently throw the same work away.
# 1.9.1 —— 下面这次复制会覆盖目标目录里的同名文件，而 vdd_settings.xml 里可能有
# 用户用「自定义」自己加进去的分辨率（1.8.2 起会往里面多写 <resolution> 行）。
# 卸载时这份文件是被刻意保留的，重新安装就不该悄悄把它冲掉：先备份一份。
$prevSettings = Join-Path $Dest 'vdd_settings.xml'
$prevBackup   = $prevSettings + '.bak'
# Only take the backup when there is none yet: the first install of this machine
# is the one that still holds the sizes the user typed in by hand.  Overwriting
# the backup on every re-install would quietly lose exactly that copy.  (1.9.1:
# keep new comments in this file ASCII -- PowerShell 5 reads a BOM-less UTF-8
# script as ANSI and can swallow the newline right after a CJK character, which
# turns the next line into part of the comment.  See the log for 1.9.1.)
if ((Test-Path -LiteralPath $prevSettings) -and -not (Test-Path -LiteralPath $prevBackup)) {
    Copy-Item -LiteralPath $prevSettings -Destination $prevBackup -Force
    Log ('kept the previous mode table as ' + $prevBackup)
}
elseif (Test-Path -LiteralPath $prevBackup) {
    Log ('previous mode table already saved as ' + $prevBackup + ' - left alone')
}
Get-ChildItem -LiteralPath $Src -Force | Copy-Item -Destination $Dest -Recurse -Force
$staged = @(Get-ChildItem -LiteralPath $Dest -Force -ErrorAction SilentlyContinue).Count
Log ('staged ' + $staged + ' entries into ' + $Dest)
if ($staged -eq 0) {
    Log ('ERROR: nothing was copied from ' + $Src + ' into ' + $Dest)
    exit 3
}

$settings = Join-Path $Dest 'vdd_settings.xml'
$inf      = Join-Path $Dest 'MttVDD.inf'
foreach ($need in @($settings, $inf)) {
    if (-not (Test-Path -LiteralPath $need)) {
        Log ('ERROR: ' + $need + ' did not make it into ' + $Dest + ' - cannot continue')
        exit 5
    }
}

try {
    [xml]$cfg = Get-Content -LiteralPath $settings -Raw -ErrorAction Stop
    $res = @($cfg.vdd_settings.resolutions.resolution)
    $hz  = @($cfg.vdd_settings.global.g_refresh_rate)
    Log ("vdd_settings.xml: " + $res.Count + " resolutions x " + $hz.Count + " refresh rates (" + ($hz -join '/') + " Hz)")
    foreach ($r in $res) { Log ("  mode " + $r.width + "x" + $r.height) }

    # The driver builds (every resolution) x (every global refresh rate) into one
    # fixed-size buffer.  Overflow it and IddCxMonitorArrival fails with
    # STATUS_NOT_SUPPORTED: the adapter comes up with an EMPTY mode table, so the
    # screen never reaches the desktop and nothing explains why.  See upstream
    # issue #254 (108 combinations fail, 96 work).  If what is on disk is over
    # our ceiling, put the shipped file back - the machine is already broken and
    # a repair is the only useful move.
    $modes = $res.Count * [Math]::Max(1, $hz.Count)
    $shipped = Join-Path $Src 'vdd_settings.xml'
    if ($modes -gt 90 -and (Test-Path -LiteralPath $shipped)) {
        Log ('mode table is ' + $modes + ' combinations (ceiling 90) - resetting to the shipped list')
        Copy-Item -LiteralPath $shipped -Destination $settings -Force
        [xml]$cfg = Get-Content -LiteralPath $settings -Raw -ErrorAction Stop
        $res = @($cfg.vdd_settings.resolutions.resolution)
        $hz  = @($cfg.vdd_settings.global.g_refresh_rate)
        $modes = $res.Count * [Math]::Max(1, $hz.Count)
        Log ('  now ' + $res.Count + ' resolutions x ' + $hz.Count + ' refresh rates = ' + $modes + ' combinations')
    } elseif ($modes -gt 90) {
        Log ('WARNING: mode table is ' + $modes + ' combinations, over the ceiling of 90 -')
        Log '         the driver may refuse to hand the display to Windows. Trim'
        Log '         tools\vdd\vdd25\VirtualDisplayDriver\vdd_settings.xml.'
    }
} catch {
    Log ("WARNING: could not parse " + $settings + " : " + $_)
}

# ---- 2. trust the catalog signer -------------------------------------------
$cat = Join-Path $Dest 'mttvdd.cat'
try {
    & certutil.exe -addstore -f TrustedPublisher $cat *>&1 | ForEach-Object { Log ("certutil: " + $_) }
} catch { Log "certutil failed: $_" }
try {
    $sig = Get-AuthenticodeSignature $cat
    Log ("catalog signature status: " + $sig.Status + "  signer: " + $sig.SignerCertificate.Subject)
    if ($sig.SignerCertificate) {
        $cer = Join-Path $Dest 'signer.cer'
        Export-Certificate -Cert $sig.SignerCertificate -FilePath $cer -Force | Out-Null
        Import-Certificate -FilePath $cer -CertStoreLocation Cert:\LocalMachine\TrustedPublisher | Out-Null
        Log 'imported signer certificate into LocalMachine\TrustedPublisher'
    }
} catch { Log "cert import failed: $_" }

# ---- 3. remove any stale node, then create + install ------------------------
& $Nef --remove-device-node --hardware-id $HWID --class-guid $CLASSGUID *>&1 |
    ForEach-Object { Log ("nefcon/rm: " + $_) }
Start-Sleep -Milliseconds 500
& $Nef install $inf $HWID *>&1 |
    ForEach-Object { Log ("nefcon/install: " + $_) }
$nefInstallRc = $LASTEXITCODE
Log ("nefcon install exit code = " + $nefInstallRc)

# ---- 4. verify --------------------------------------------------------------
# Success is decided by ownership AND exit code (ADR-006): the install counts
# only when nefcon reported success and a Display-class PnP device whose
# HardwareIds contain exactly Root\MttVDD is present with status OK.  Friendly
# names and instance ids are never evidence of ownership (see the helpers above).
Start-Sleep -Seconds 2
$owned = @()
try {
    $owned = @(Get-MttVddDevice)
} catch {
    Log ('WARNING: could not enumerate Display devices by HardwareIds: ' + $_.Exception.Message)
}
$found = $false
if ($owned.Count -gt 0) {
    foreach ($d in $owned) {
        Log ("device: " + $d.InstanceId + "  status=" + $d.Status + "  name=" + $d.FriendlyName + "  hardwareIds=" + $d.HardwareIds)
        if ($d.Status -eq 'OK') { $found = $true }
    }
} else {
    Log ('no display device with hardware id ' + $HWID + ' found after install')
}

# ---- 5. make sure the extra screen is actually switched on -------------------
if ($found -and $nefInstallRc -eq 0) {
    try {
        Add-Type -AssemblyName System.Windows.Forms -ErrorAction SilentlyContinue
        $n = [System.Windows.Forms.Screen]::AllScreens.Count
        Log ("screens now attached to the desktop: " + $n)
    } catch { Log ("screen count check skipped: " + $_) }
}

$exitCode = 0
if (-not $found) {
    if ($owned.Count -eq 0) {
        Log ('ERROR: no owned display device (' + $HWID + ') after install')
        $exitCode = 4
    } else {
        Log ('ERROR: owned display device found (' + $HWID + ') but none has status OK')
        $exitCode = 5
    }
} elseif ($nefInstallRc -ne 0) {
    Log ('ERROR: nefcon install exit code was ' + $nefInstallRc + ' - install not successful')
    $exitCode = 5
}
Log '=== VDD install done ==='
exit $exitCode
