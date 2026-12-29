# NBox uninstaller helper: removes NBox's cable on/off tasks and leaves VB-Cable switched on,
# so it behaves like a normal audio device again. VB-Cable itself is not removed (other apps may
# use it); it can be uninstalled from VB-Audio's own setup if wanted.

$ErrorActionPreference = 'SilentlyContinue'

Unregister-ScheduledTask -TaskPath '\NBox\' -TaskName 'CableOn'  -Confirm:$false
Unregister-ScheduledTask -TaskPath '\NBox\' -TaskName 'CableOff' -Confirm:$false

# Remove the now-empty \NBox task folder.
try {
    $svc = New-Object -ComObject 'Schedule.Service'
    $svc.Connect()
    $svc.GetFolder('\').DeleteFolder('NBox', 0)
} catch { }

Get-PnpDevice -Class MEDIA | Where-Object { $_.HardwareID -contains 'VBAudioVACWDM' } | Enable-PnpDevice -Confirm:$false
exit 0
