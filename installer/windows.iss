; Inno Setup script for the Windows installer. CI builds it with:
;   ISCC /DAppVersion=1.0.1 /DOutputName=qzkeyboard-v1.0.1-windows-x64-setup installer\windows.iss
; Paths are relative to this file; expects target\release\qzkeyboard.exe.

#ifndef AppVersion
  #error Pass /DAppVersion=x.y.z
#endif
#ifndef OutputName
  #define OutputName "qzkeyboard-" + AppVersion + "-windows-x64-setup"
#endif

[Setup]
; Never change AppId: Windows uses it to recognise upgrades of the same app.
AppId={{6E0B7C52-3F0D-4B0E-9C55-8A3D5B1F7E21}
AppName=qzkeyboard
AppVersion={#AppVersion}
AppVerName=qzkeyboard {#AppVersion}
AppPublisher=sarbazx
AppPublisherURL=https://github.com/sarbazx/qzkeyboard
AppSupportURL=https://github.com/sarbazx/qzkeyboard/issues
AppUpdatesURL=https://github.com/sarbazx/qzkeyboard/releases
VersionInfoVersion={#AppVersion}
DefaultDirName={autopf}\qzkeyboard
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Windows 10 1903: the first version that ships icuuc.dll, which the app imports.
MinVersion=10.0.18362
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\qzkeyboard.exe
OutputDir=..\dist
OutputBaseFilename={#OutputName}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\target\release\qzkeyboard.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\qzkeyboard"; Filename: "{app}\qzkeyboard.exe"
Name: "{autodesktop}\qzkeyboard"; Filename: "{app}\qzkeyboard.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\qzkeyboard.exe"; Description: "{cm:LaunchProgram,qzkeyboard}"; Flags: nowait postinstall skipifsilent
