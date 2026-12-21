; Hooks for Tauri's Windows installer (NSIS).
; CV Builder 1.0 and 2.0 were installed by an Inno Setup installer, to another folder. Remove
; that copy first, so there is one CV Builder in the Start menu. Its uninstaller leaves
; Documents\CVBuilder (material, applications, settings) in place, as this installer does.
!macro NSIS_HOOK_PREINSTALL
  ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\{C6186117-6C21-4E9E-BE3C-0DEB4718C3FF}_is1" "QuietUninstallString"
  StrCmp $0 "" +3
    DetailPrint "Removing the earlier CV Builder..."
    ExecWait '$0 /SUPPRESSMSGBOXES /NORESTART'
!macroend
