# NBox: registers the tasks that let NBox switch VB-Audio Virtual Cable on/off without admin prompts.
# Runs elevated, once: from the NBox installer, or from the "Set up" button inside NBox.
#
#   \NBox\CableOn   -> enables the VB-Cable device   (NBox runs it when it opens)
#   \NBox\CableOff  -> disables it                    (NBox runs it when it closes, and at boot
#                                                      in case NBox crashed with the cable on)
#
# Both run as SYSTEM; the security descriptor lets normal users start them. CableOn uses
# Enable-PnpDevice because pnputil can fail to re-enable the cable after a reboot (error 1167,
# "not connected"). If another app is using the cable, Windows may refuse to disable it until reboot.
# The enable command is inline, not a script file, so nobody can swap a file that SYSTEM would run.
# -DisableNow also turns the cable off immediately (used by the installer, since NBox isn't running yet).

param([switch]$DisableNow)

$ErrorActionPreference = 'Stop'

$hwid = 'VBAudioVACWDM'
$pnputil = Join-Path $env:SystemRoot 'System32\pnputil.exe'
$powershell = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
# SYSTEM + Administrators: full control. Authenticated Users: read + execute (= may run the task).
$sddl = 'D:(A;;FA;;;SY)(A;;FA;;;BA)(A;;GRGX;;;AU)'

$enable = "`$ErrorActionPreference='Stop'; Get-PnpDevice -Class MEDIA | Where-Object { `$_.HardwareID -contains '$hwid' } | Enable-PnpDevice -Confirm:`$false"
$onArgs = "-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -Command `"$enable`""
$offArgs = "/disable-device /deviceid `"$hwid`""

function Get-TaskXml([string]$command, [string]$arguments, [string]$triggers, [string]$desc) {
@"
<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>$desc</Description>
    <SecurityDescriptor>$sddl</SecurityDescriptor>
  </RegistrationInfo>
  <Triggers>$triggers</Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>S-1-5-18</UserId>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>Queue</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>PT1M</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>$command</Command>
      <Arguments>$arguments</Arguments>
    </Exec>
  </Actions>
</Task>
"@
}

$on  = Get-TaskXml $powershell $onArgs '' 'NBox: turn VB-Audio Virtual Cable on while NBox is open.'
$off = Get-TaskXml $pnputil $offArgs '<BootTrigger><Enabled>true</Enabled></BootTrigger>' 'NBox: turn VB-Audio Virtual Cable off when NBox closes (and at boot).'

Register-ScheduledTask -TaskPath '\NBox\' -TaskName 'CableOn'  -Xml $on  -Force | Out-Null
Register-ScheduledTask -TaskPath '\NBox\' -TaskName 'CableOff' -Xml $off -Force | Out-Null

if ($DisableNow) {
    & $pnputil /disable-device /deviceid $hwid | Out-Null
}
