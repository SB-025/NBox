# NBox installer helper: installs VB-Audio Virtual Cable if it's missing.
#
# VB-Cable is VB-Audio Software's donationware (https://vb-audio.com/Cable/). Its terms don't
# allow bundling it inside other apps, so NBox doesn't ship it: this script downloads it straight
# from VB-Audio's own server, checks the installer's digital signature, and runs it.
#
#   -CheckOnly   exit 0 if VB-Cable is installed, 1 if not (no changes made)
#
# Exit codes: 0 ok / already installed, 1 not installed (CheckOnly),
#             2 download failed, 3 signature check failed, 4 driver install failed.

param([switch]$CheckOnly)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$hwid = 'VBAudioVACWDM'
$pnputil = Join-Path $env:SystemRoot 'System32\pnputil.exe'
$fallbackUrl = 'https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip'

function Test-Cable {
    $out = & $pnputil /enum-devices /deviceid $hwid /deviceids 2>$null | Out-String
    return $out -match $hwid
}

if (Test-Cable) { exit 0 }
if ($CheckOnly) { exit 1 }

[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$work = Join-Path $env:TEMP ('nbox-vbcable-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $work | Out-Null
$code = 0

try {
    # Find the newest driver pack linked from VB-Audio's page; fall back to a known one.
    $url = $null
    try {
        $page = Invoke-WebRequest 'https://vb-audio.com/Cable/' -UseBasicParsing -TimeoutSec 20
        $links = @([regex]::Matches($page.Content, 'https://download\.vb-audio\.com/Download_CABLE/VBCABLE_Driver_Pack(\d+)\.zip') |
            Sort-Object { [int]$_.Groups[1].Value } -Descending)
        if ($links.Count -gt 0) { $url = $links[0].Value }
    } catch { }
    if (-not $url) { $url = $fallbackUrl }

    $zip = Join-Path $work 'vbcable.zip'
    try {
        Invoke-WebRequest $url -OutFile $zip -UseBasicParsing -TimeoutSec 180
        Expand-Archive -Path $zip -DestinationPath (Join-Path $work 'pack') -Force
    } catch {
        $code = 2
    }

    if ($code -eq 0) {
        $exe = Join-Path $work 'pack\VBCABLE_Setup_x64.exe'
        if (-not [Environment]::Is64BitOperatingSystem) { $exe = Join-Path $work 'pack\VBCABLE_Setup.exe' }

        # Only run it if it's genuinely signed by VB-Audio's developer.
        $sig = if (Test-Path $exe) { Get-AuthenticodeSignature $exe } else { $null }
        if (-not $sig -or $sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'BUREL VINCENT') {
            $code = 3
        } else {
            Start-Process -FilePath $exe -ArgumentList '-i', '-h' -Wait | Out-Null
            Start-Sleep -Seconds 2
            if (-not (Test-Cable)) { $code = 4 }
        }
    }
} finally {
    Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}

exit $code
