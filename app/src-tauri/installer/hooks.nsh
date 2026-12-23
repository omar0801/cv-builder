; Hooks for Tauri's Windows installer (NSIS).
; CV Builder 1.0 and 2.0 were installed by an Inno Setup installer, to another folder. Remove
; that copy first, so there is one CV Builder in the Start menu. Its uninstaller leaves
; Documents\CVBuilder (material, applications, settings) in place, as this installer does.
!define CVB_OLD "Software\Microsoft\Windows\CurrentVersion\Uninstall\{C6186117-6C21-4E9E-BE3C-0DEB4718C3FF}_is1"
!macro NSIS_HOOK_PREINSTALL
  ReadRegStr $0 HKCU "${CVB_OLD}" "QuietUninstallString"
  ${If} $0 != ""
    DetailPrint "Removing the earlier CV Builder..."
    ExecWait '$0 /SUPPRESSMSGBOXES /NORESTART'
  ${EndIf}
  ; Installed for all users: Windows asks for permission to remove it.
  SetRegView 64
  ReadRegStr $0 HKLM "${CVB_OLD}" "UninstallString"
  SetRegView lastused
  ${If} $0 != ""
    DetailPrint "Removing the earlier CV Builder..."
    StrCpy $1 $0 1
    ${If} $1 == '"'
      StrCpy $0 $0 -1 1 ; without its quotes
    ${EndIf}
    ExecShellWait "runas" "$0" "/SILENT /SUPPRESSMSGBOXES /NORESTART"
  ${EndIf}
!macroend
