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
; Installs to Program Files for all users (asks for administrator approval).
PrivilegesRequired=admin
; The only per-user changes are the user's own "start with Windows" entry and data folder, handled in [Code].
UsedUserAreasWarning=no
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
const
  AppIdKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{8F3B6C1E-5A47-4D52-9B0E-2C7A41D6E9F3}_is1';
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  SingleInstanceMutex = 'QuickFind.SingleInstance';
  WM_QUIT_QUICKFIND = $8004; { WM_APP + 4, handled by the tray window in tray.rs }

var
  HadStartupEntry: Boolean;

function FindWindowExW(Parent, Child: LongInt; ClassName, WindowName: String): LongInt;
  external 'FindWindowExW@user32.dll stdcall';
function PostMessageW(Wnd: LongInt; Msg: Cardinal; WParam, LParam: LongInt): Boolean;
  external 'PostMessageW@user32.dll stdcall';

function ShouldRelaunch: Boolean;
begin
  Result := ExpandConstant('{param:relaunch|0}') = '1';
end;

{ Closing the window only hides QuickFind in the tray, so ask it to quit through its tray
  window, wait for it to go, and end whatever is left (older versions ignore the request). }
procedure StopQuickFind;
var
  Wnd, I, Code: Integer;
begin
  if not CheckForMutexes(SingleInstanceMutex) then Exit;
  Wnd := FindWindowExW(-3, 0, 'QuickFindTray', ''); { -3 = HWND_MESSAGE }
  if Wnd <> 0 then PostMessageW(Wnd, WM_QUIT_QUICKFIND, 0, 0);
  for I := 1 to 20 do
  begin
    if not CheckForMutexes(SingleInstanceMutex) then Exit;
    Sleep(250);
  end;
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /T /IM QuickFind.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(500);
end;

{ Per-user installs (the old default, in %LOCALAPPDATA%\Programs) are replaced by this
  all-users install, so a second copy does not stay behind. }
procedure RemoveOldPerUserInstall;
var
  Cmd, Dir: String;
  Code, I: Integer;
begin
  if not RegQueryStringValue(HKCU, AppIdKey, 'UninstallString', Cmd) then Exit;
  Cmd := RemoveQuotes(Trim(Cmd));
  if not FileExists(Cmd) then Exit;
  Dir := ExtractFileDir(Cmd);
  Exec(Cmd, '/VERYSILENT /NORESTART /SUPPRESSMSGBOXES', '', SW_HIDE, ewWaitUntilTerminated, Code);
  { The uninstaller hands over to a temporary copy of itself, so wait for it to finish. }
  for I := 1 to 60 do
  begin
    if not FileExists(Cmd) then Break;
    Sleep(250);
  end;
  { The temporary copy may still be deleting files; retry until the empty folder can go. }
  for I := 1 to 20 do
    if not DirExists(Dir) or RemoveDir(Dir) then Break else Sleep(250);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopQuickFind;
  HadStartupEntry := RegValueExists(HKCU, RunKey, 'QuickFind');
  RemoveOldPerUserInstall;
  Result := '';
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  { The old copy's uninstaller removed the "start with Windows" entry: point it at the new copy. }
  if (CurStep = ssPostInstall) and HadStartupEntry then
    RegWriteStringValue(HKCU, RunKey, 'QuickFind', '"' + ExpandConstant('{app}\QuickFind.exe') + '"');
end;

function InitializeUninstall: Boolean;
begin
  StopQuickFind;
  Result := True;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Data: String;
begin
  if CurUninstallStep <> usPostUninstall then Exit;
  { "Start with Windows" can be switched on inside the app too, so remove it whatever the installer did. }
  RegDeleteValue(HKCU, RunKey, 'QuickFind');
  Data := ExpandConstant('{localappdata}\QuickFind');
  if DirExists(Data) and not UninstallSilent then
    if MsgBox('Also delete your QuickFind settings, search history, bookmarks and saved index?' + #13#10 + Data,
      mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      DelTree(Data, True, True, True);
end;
