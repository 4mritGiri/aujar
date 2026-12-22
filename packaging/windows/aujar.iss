; Aujar for Windows: a normal Setup.exe (Inno Setup 6). Per-user, no administrator rights:
; installs to %LOCALAPPDATA%\Programs\Aujar, adds the Start Menu entry, `aujar` to PATH and
; opening at login, starts Aujar, and appears in Settings > Apps for uninstalling. Aujar
; checks and finishes its own setup when it starts (`aujar setup --auto`).
;
; Built by CI and the release workflow:
;   iscc /DAppVersion=0.2.1 /DSourceDir=<folder with the two programs> /O<out> aujar.iss
; Silent install (as CI tests it): Aujar-Setup.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\target\release"
#endif

[Setup]
AppId={{6B1D2C7E-4F3A-4E8B-9C21-A0D7E5F31B42}
AppName=Aujar
AppVersion={#AppVersion}
AppVerName=Aujar {#AppVersion}
AppPublisher=Aujar Contributors
AppPublisherURL=https://github.com/4mritGiri/aujar
AppSupportURL=https://github.com/4mritGiri/aujar/issues
DefaultDirName={localappdata}\Programs\Aujar
DefaultGroupName=Aujar
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputBaseFilename=Aujar-Setup-{#AppVersion}
SetupIconFile=aujar.ico
UninstallDisplayIcon={app}\aujar-ui.exe
UninstallDisplayName=Aujar
LicenseFile=..\..\LICENSE
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesEnvironment=yes
; Upgrades: close the running Aujar instead of asking for a reboot.
CloseApplications=force
RestartApplications=no

[Tasks]
Name: "autostart"; Description: "Open Aujar when I log in"
Name: "path"; Description: "Add the aujar command to my PATH"

[Files]
Source: "{#SourceDir}\aujar-ui.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\aujar.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "aujar.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "README.md"; DestDir: "{app}"; Flags: ignoreversion isreadme
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Aujar"; Filename: "{app}\aujar-ui.exe"; IconFilename: "{app}\aujar.ico"; Comment: "Search apps, files, the web and tools"

[Registry]
; The same value `aujar autostart enable` writes; `aujar autostart disable` removes it.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Aujar"; ValueData: """{app}\aujar-ui.exe"" --background"; Flags: uninsdeletevalue; Tasks: autostart
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Check: NeedsAddPath(ExpandConstant('{app}')); Tasks: path

[Run]
; Opened (not --background): the launcher shows, so the person sees Aujar is there.
Filename: "{app}\aujar-ui.exe"; Description: "Open Aujar now"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM aujar-ui.exe"; Flags: runhidden; RunOnceId: "StopUi"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM aujar.exe"; Flags: runhidden; RunOnceId: "StopDaemon"

[Code]
function NeedsAddPath(Dir: string): Boolean;
var
  Paths: string;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Paths) then
  begin
    Result := True;
    exit;
  end;
  Result := Pos(';' + Lowercase(Dir) + ';', ';' + Lowercase(Paths) + ';') = 0;
end;

procedure RemovePath(Dir: string);
var
  Paths: string;
  P: Integer;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Paths) then
    exit;
  P := Pos(';' + Lowercase(Dir), ';' + Lowercase(Paths));
  if P = 0 then
    exit;
  { P is the position in ';' + Paths, so the entry starts at P - 1 in Paths (with its ';'). }
  if P = 1 then
    Delete(Paths, 1, Length(Dir) + 1)
  else
    Delete(Paths, P - 1, Length(Dir) + 1);
  RegWriteExpandStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Paths);
end;

{ Stop the running Aujar before files are replaced (an upgrade), so nothing is locked. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM aujar-ui.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM aujar.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Result := '';
end;

{ "Open Aujar when I log in" unticked: the same opt-out `aujar autostart disable` writes, so
  Aujar's own setup (`aujar setup --auto`) does not turn it back on. }
procedure CurStepChanged(CurStep: TSetupStep);
var
  Marker: string;
begin
  if CurStep <> ssPostInstall then
    exit;
  Marker := ExpandConstant('{localappdata}\Aujar\autostart-off');
  if WizardIsTaskSelected('autostart') then
    DeleteFile(Marker)
  else
  begin
    ForceDirectories(ExtractFileDir(Marker));
    SaveStringToFile(Marker, 'Aujar does not open at login: aujar autostart enable' + #13#10, False);
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemovePath(ExpandConstant('{app}'));
end;
