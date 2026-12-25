; Inno Setup 6 script for the MCHOSE Control Windows installer.
; Build from the repository root after staging release\mchose-control-windows-<arch>:
;   packaging\windows\build-installer.ps1
;   packaging\windows\build-installer.ps1 -Arch arm64
; ARM64 installers require Inno Setup 6.3 or newer.

#ifndef AppVersion
  #define AppVersion "1.0.0"
#endif

; ArchName selects the staged release directory and output filename.
; ArchAllowed / InstallMode map to Inno Setup's architecture directives.
#ifndef ArchName
  #define ArchName "x86_64"
#endif
#ifndef ArchAllowed
  #define ArchAllowed "x64compatible"
#endif
#ifndef InstallMode
  #define InstallMode "x64compatible"
#endif

[Setup]
AppId=MCHOSE-Control-Desktop
AppName=MCHOSE Control
AppVersion={#AppVersion}
AppVerName=MCHOSE Control {#AppVersion}
AppPublisher=MD-KAMRAAN-AJMAL
AppPublisherURL=https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control
AppSupportURL=https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control/issues
AppUpdatesURL=https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control/releases
AppCopyright=MIT License
DefaultDirName={autopf}\MCHOSE Control
DefaultGroupName=MCHOSE Control
DisableProgramGroupPage=yes
AllowNoIcons=yes
LicenseFile=..\..\LICENSE
OutputDir=..\..\release
OutputBaseFilename=mchose-control-windows-{#ArchName}-setup
SetupIconFile=..\..\assets\AppIcon.ico
UninstallDisplayIcon={app}\AppIcon.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
ArchitecturesAllowed={#ArchAllowed}
ArchitecturesInstallIn64BitMode={#InstallMode}
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: checkedonce

[Files]
Source: "..\..\release\mchose-control-windows-{#ArchName}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\MCHOSE Control"; Filename: "{app}\mchose-control.exe"; IconFilename: "{app}\AppIcon.ico"
Name: "{autodesktop}\MCHOSE Control"; Filename: "{app}\mchose-control.exe"; IconFilename: "{app}\AppIcon.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\mchose-control.exe"; Description: "{cm:LaunchProgram,MCHOSE Control}"; Flags: nowait postinstall skipifsilent
