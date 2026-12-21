; Inno Setup script for the Windows installer.
; Stage the app first (see .github/workflows/release.yml): dist\CVBuilder\ holds
; CVBuilder.exe (the Tauri app), tectonic\ and pdfium\. Then from the repo root:
;   iscc /DMyAppVersion=2.0.0 installer\windows\CVBuilder.iss
; Output: dist\CVBuilder-Setup-<version>.exe
; The AppId and the exe name are the same as in 1.0, so 2.0 installs over it as an upgrade.

#ifndef MyAppVersion
  #define MyAppVersion "0.0.0"
#endif
#define MyAppName "CV Builder"
#define MyAppExeName "CVBuilder.exe"

[Setup]
; Never change AppId: Windows uses it to recognise upgrades of this app.
AppId={{C6186117-6C21-4E9E-BE3C-0DEB4718C3FF}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher=CV Builder
DefaultDirName={autopf}\CVBuilder
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
; Per-user install by default (no admin prompt); the user may choose all users.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=CVBuilder-Setup-{#MyAppVersion}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\..\app\src-tauri\icons\icon.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[InstallDelete]
; 1.0 was a Python app: its libraries are not part of 2.0.
Type: filesandordirs; Name: "{app}\_internal"

[Files]
Source: "..\..\dist\CVBuilder\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
; Microsoft's small WebView2 installer, run only when the WebView2 runtime is missing
; (it is built into Windows 11 and most Windows 10 machines).
Source: "..\..\dist\MicrosoftEdgeWebview2Setup.exe"; DestDir: "{tmp}"; Flags: deleteafterinstall; Check: NeedsWebView2

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\Uninstall {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{tmp}\MicrosoftEdgeWebview2Setup.exe"; Parameters: "/silent /install"; StatusMsg: "Installing Microsoft Edge WebView2..."; Check: NeedsWebView2; Flags: waituntilterminated
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#MyAppName}}"; Flags: nowait postinstall skipifsilent

; Your templates, applications and settings live in Documents\CVBuilder and are
; deliberately left in place on uninstall.

[Code]
// The WebView2 runtime registers a version under this client GUID, per machine or per user.
function NeedsWebView2(): Boolean;
var
  Version: String;
begin
  Result := not (
    RegQueryStringValue(HKLM, 'SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version) and (Version <> '') and (Version <> '0.0.0.0')
    or RegQueryStringValue(HKCU, 'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version) and (Version <> '') and (Version <> '0.0.0.0'));
end;
