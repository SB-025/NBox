; NBox installer hooks (included by Tauri's NSIS installer, which runs elevated: perMachine).
;
; After install:  offer to download + install VB-Audio Virtual Cable from vb-audio.com,
;                 then register NBox's cable on/off tasks and switch the cable off until NBox runs.
; Before uninstall: remove those tasks and leave VB-Cable switched on as a normal device.

!define NBOX_PS 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File'

!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Checking for VB-Audio Virtual Cable..."
  nsExec::ExecToLog '${NBOX_PS} "$INSTDIR\scripts\install-vbcable.ps1" -CheckOnly'
  Pop $0
  ${If} $0 != 0
    MessageBox MB_YESNO|MB_ICONQUESTION "NBox plays sounds into your game mic through VB-Audio Virtual Cable, a free audio driver made by VB-Audio Software.$\r$\n$\r$\nDownload and install it now from vb-audio.com?$\r$\n$\r$\n(VB-Cable is donationware. If you like it, you can support its author at vb-audio.com.)" /SD IDYES IDNO nbox_skip_vbcable
    DetailPrint "Downloading VB-Audio Virtual Cable from vb-audio.com..."
    nsExec::ExecToLog '${NBOX_PS} "$INSTDIR\scripts\install-vbcable.ps1"'
    Pop $0
    ${If} $0 != 0
      MessageBox MB_OK|MB_ICONEXCLAMATION "VB-Audio Virtual Cable couldn't be installed automatically (code $0).$\r$\n$\r$\nYou can install it yourself from https://vb-audio.com/Cable/ and NBox will pick it up." /SD IDOK
    ${EndIf}
    nbox_skip_vbcable:
  ${EndIf}

  ; Only set up on/off control if the cable is actually there now.
  nsExec::ExecToLog '${NBOX_PS} "$INSTDIR\scripts\install-vbcable.ps1" -CheckOnly'
  Pop $0
  ${If} $0 == 0
    DetailPrint "Setting up automatic cable on/off..."
    nsExec::ExecToLog '${NBOX_PS} "$INSTDIR\scripts\cable-tasks.ps1" -DisableNow'
    Pop $0
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  DetailPrint "Removing NBox cable on/off tasks..."
  nsExec::ExecToLog '${NBOX_PS} "$INSTDIR\scripts\uninstall-cleanup.ps1"'
  Pop $0
!macroend
