; Inno Setup script - builds QuickFind-Setup-<version>.exe
; Build: ISCC.exe /DAppVersion=0.1.0 installer\QuickFind.iss   (after `cargo build --release` in app\)
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
; Numeric part only (0.2.0-beta -> 0.2.0) for the Windows version resource.
#if Pos("-", AppVersion) > 0
  #define NumVersion Copy(AppVersion, 1, Pos("-", AppVersion) - 1)
#else
  #define NumVersion AppVersion
#endif

[Setup]
AppId={{8F3B6C1E-5A47-4D52-9B0E-2C7A41D6E9F3}
AppName=QuickFind
AppVersion={#AppVersion}
AppPublisher=lakmina456
AppPublisherURL=https://github.com/lakmina456/QuickFind
DefaultDirName={autopf}\QuickFind
DefaultGroupName=QuickFind
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\QuickFind.exe
SetupIconFile=..\app\assets\QuickFind.ico
OutputDir=..\dist
OutputBaseFilename=QuickFind-Setup-{#AppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
CloseApplications=yes
; Complete version resource. A blank FileVersion / copyright is one of the signals
; antivirus heuristics weigh against unknown installers.
VersionInfoVersion={#NumVersion}
VersionInfoProductVersion={#NumVersion}
VersionInfoCompany=lakmina456
VersionInfoDescription=QuickFind Setup
VersionInfoProductName=QuickFind
VersionInfoCopyright=Copyright (c) lakmina456
; Code signing (removes the SmartScreen "Unknown publisher" warning). Pass a sign command
; to ISCC to sign both the setup and its uninstaller, for example:
;   ISCC.exe "/Ssigntool=signtool.exe sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 /a $f" /DSign=signtool installer\QuickFind.iss
#ifdef Sign
SignTool={#Sign}
SignedUninstaller=yes
#endif

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Shortcuts:"; Flags: unchecked
Name: "startup"; Description: "Start QuickFind when Windows starts"; GroupDescription: "Options:"; Flags: unchecked
Name: "explorermenu"; Description: "Add ""Search in QuickFind"" to the folder menu in File Explorer"; GroupDescription: "Options:"

[Files]
Source: "..\app\target\release\QuickFind.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\app\assets\QuickFind.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\QuickFind"; Filename: "{app}\QuickFind.exe"; IconFilename: "{app}\QuickFind.ico"
Name: "{group}\Uninstall QuickFind"; Filename: "{uninstallexe}"; IconFilename: "{app}\QuickFind.ico"
Name: "{autodesktop}\QuickFind"; Filename: "{app}\QuickFind.exe"; IconFilename: "{app}\QuickFind.ico"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "QuickFind"; ValueData: """{app}\QuickFind.exe"""; Flags: uninsdeletevalue; Tasks: startup
; "Search in QuickFind" on a folder, and on the empty space inside one (Show more options on Windows 11).
Root: HKCU; Subkey: "Software\Classes\Directory\shell\QuickFind"; ValueType: string; ValueName: ""; ValueData: "Search in QuickFind"; Flags: uninsdeletekey; Tasks: explorermenu
Root: HKCU; Subkey: "Software\Classes\Directory\shell\QuickFind"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\QuickFind.exe"""; Tasks: explorermenu
Root: HKCU; Subkey: "Software\Classes\Directory\shell\QuickFind\command"; ValueType: string; ValueName: ""; ValueData: """{app}\QuickFind.exe"" -location ""%V"""; Tasks: explorermenu
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\QuickFind"; ValueType: string; ValueName: ""; ValueData: "Search in QuickFind"; Flags: uninsdeletekey; Tasks: explorermenu
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\QuickFind"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\QuickFind.exe"""; Tasks: explorermenu
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\QuickFind\command"; ValueType: string; ValueName: ""; ValueData: """{app}\QuickFind.exe"" -location ""%V"""; Tasks: explorermenu
Root: HKCU; Subkey: "Software\Classes\Drive\shell\QuickFind"; ValueType: string; ValueName: ""; ValueData: "Search in QuickFind"; Flags: uninsdeletekey; Tasks: explorermenu
Root: HKCU; Subkey: "Software\Classes\Drive\shell\QuickFind"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\QuickFind.exe"""; Tasks: explorermenu
Root: HKCU; Subkey: "Software\Classes\Drive\shell\QuickFind\command"; ValueType: string; ValueName: ""; ValueData: """{app}\QuickFind.exe"" -location ""%V"""; Tasks: explorermenu

[Run]
Filename: "{app}\QuickFind.exe"; Description: "Launch QuickFind"; Flags: nowait postinstall skipifsilent
; In-app update: the app runs this setup with /SILENT /relaunch=1 and exits; start the new version afterwards.
Filename: "{app}\QuickFind.exe"; Parameters: "--updated"; Flags: nowait runasoriginaluser; Check: ShouldRelaunch

[Code]
function ShouldRelaunch: Boolean;
begin
  Result := ExpandConstant('{param:relaunch|0}') = '1';
end;
