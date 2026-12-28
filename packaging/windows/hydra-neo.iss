; Dev-OS fork: the Windows installer of Marelle (Inno Setup 6). The app was
; Hydra Neo: its AppId, folder and exe name stay, so Marelle installs over it
; and keeps the data, the login item and the updates.
; Built by tools/package/installer-windows.ps1 from the release folder that
; package-windows.ps1 makes. Per-user install, no admin rights.
;
; The Start menu shortcut carries the windows' AppUserModel ID
; (gg.hydralauncher.neo, services/taskbar_identity), so the taskbar shows
; Marelle's icon and groups its windows.

#ifndef SourceDir
  #error SourceDir (the package's Hydra folder) is required
#endif
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef OutputDir
  #define OutputDir "."
#endif

[Setup]
AppId={{6B2E3C1A-9F4D-4E8B-A5C7-D3F0E1B2A4C9}
AppName=Marelle
AppVersion={#AppVersion}
AppVerName=Marelle {#AppVersion}
AppPublisher=Marelle (Dev-OS, a Hydra fork)
DefaultDirName={localappdata}\Programs\Hydra Neo
DefaultGroupName=Marelle
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=Marelle-{#AppVersion}-setup
SetupIconFile={#SourceDir}\..\..\..\..\crates\hydra-gpui\resources\marelle.ico
UninstallDisplayIcon={app}\Hydra Neo.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; Marelle itself is closed by [Code]; this is for what else holds its files,
; as a game with the overlay in it
CloseApplications=yes

[Languages]
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
french.ClosingTitle=Fermeture de Marelle
french.ClosingText=Marelle est ouverte. L'installateur la ferme avant de continuer.
french.ClosingWait=Marelle enregistre ce qui est en cours...
french.ClosingAdmin=Marelle est ouverte en mode administrateur.%n%nWindows va vous demander l'autorisation de la fermer : répondez Oui.
french.ClosingFailed=Marelle est encore ouverte. Fermez-la (clic droit sur son icône près de l'horloge, puis Quitter), puis relancez l'installation.
english.ClosingTitle=Closing Marelle
english.ClosingText=Marelle is open. Setup closes it before going on.
english.ClosingWait=Marelle is saving what is in progress...
english.ClosingAdmin=Marelle is running as administrator.%n%nWindows will ask for your permission to close it: answer Yes.
english.ClosingFailed=Marelle is still open. Close it (right-click its icon near the clock, then Quit), then run Setup again.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

; the shortcuts under the old name
[InstallDelete]
Type: files; Name: "{autoprograms}\Hydra Neo.lnk"
Type: files; Name: "{autodesktop}\Hydra Neo.lnk"

[Icons]
Name: "{autoprograms}\Marelle"; Filename: "{app}\Hydra Neo.exe"; AppUserModelID: "gg.hydralauncher.neo"
Name: "{autodesktop}\Marelle"; Filename: "{app}\Hydra Neo.exe"; AppUserModelID: "gg.hydralauncher.neo"; Tasks: desktopicon

[Run]
Filename: "{app}\Hydra Neo.exe"; Description: "{cm:LaunchProgram,Marelle}"; Flags: nowait postinstall skipifsilent

; Dev-OS fork: when Marelle is the home app of Windows' Xbox mode, the app
; before it comes back
[UninstallRun]
Filename: "{app}\marelle-home.exe"; Parameters: "--leave"; Flags: runhidden; RunOnceId: "LeaveXboxMode"

[Code]
const
  EVENT_MODIFY_STATE = $0002;
  GENERIC_WRITE = $40000000;
  SHARE_ALL = 7;
  OPEN_EXISTING = 3;
  ERROR_SHARING_VIOLATION = 32;
  { the app ends itself within 55 s, whatever hangs (services/quit.rs) }
  QUIT_WAIT = 60;
  KILL_WAIT = 8;

function OpenEvent(Access: Cardinal; Inherit: Integer; Name: String): THandle;
  external 'OpenEventW@kernel32.dll stdcall';
function SetEvent(Event: THandle): Integer;
  external 'SetEvent@kernel32.dll stdcall';
function CloseHandle(Handle: THandle): Integer;
  external 'CloseHandle@kernel32.dll stdcall';
function CreateFile(Name: String; Access, Share, Security, Creation, Flags: Cardinal; Template: THandle): THandle;
  external 'CreateFileW@kernel32.dll stdcall';

{ Windows refuses to write a program that runs, even one we may not look at
  because it is elevated. }
function InUse(Name: String): Boolean;
var
  Handle: THandle;
begin
  Result := False;
  if not FileExists(Name) then Exit;
  Handle := CreateFile(Name, GENERIC_WRITE, SHARE_ALL, 0, OPEN_EXISTING, 0, 0);
  if Handle = THandle(-1) then
    Result := DLLGetLastError = ERROR_SHARING_VIOLATION
  else
    CloseHandle(Handle);
end;

{ The app, or the server it runs, which ends with it. }
function MarelleRuns: Boolean;
begin
  Result := InUse(ExpandConstant('{app}\Hydra Neo.exe')) or
    InUse(ExpandConstant('{app}\server\node.exe'));
end;

{ The same name as `event_name` in services/installer_signal.rs. }
function QuitEventName: String;
var
  Path: String;
begin
  Path := ExpandConstant('{app}\Hydra Neo.exe');
  StringChangeEx(Path, '\', '/', True);
  Result := 'Local\marelle-quit:' + Lowercase(Path);
end;

function AskToQuit: Boolean;
var
  Event: THandle;
begin
  Event := OpenEvent(EVENT_MODIFY_STATE, 0, QuitEventName);
  Result := Event <> 0;
  if Result then begin
    Result := SetEvent(Event) <> 0;
    CloseHandle(Event);
  end;
end;

function WaitForEnd(Page: TOutputProgressWizardPage; Seconds: Integer): Boolean;
var
  Step: Integer;
begin
  for Step := 1 to Seconds * 5 do begin
    if not MarelleRuns then Break;
    Page.SetProgress(Step, Seconds * 5);
    Sleep(200);
  end;
  Result := not MarelleRuns;
end;

{ taskkill's arguments for the app's processes in this folder. The folder of
  an elevated one can be hidden from us: it is taken for ours, since ours is
  running and none other was found. '' when there is none. Not their
  children: a game started from Marelle goes on. }
function KillArguments: String;
var
  Locator, Service, Found, Process: Variant;
  Index: Integer;
  Ours, Hidden, Pid: String;
begin
  Ours := '';
  Hidden := '';
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Service := Locator.ConnectServer('.', 'root\cimv2');
    Found := Service.ExecQuery('SELECT ProcessId, ExecutablePath FROM Win32_Process WHERE Name = ''Hydra Neo.exe''');
    for Index := 0 to Found.Count - 1 do begin
      Process := Found.ItemIndex(Index);
      Pid := ' /PID ' + IntToStr(Process.ProcessId);
      if VarIsNull(Process.ExecutablePath) then
        Hidden := Hidden + Pid
      else if CompareText(Process.ExecutablePath, ExpandConstant('{app}\Hydra Neo.exe')) = 0 then
        Ours := Ours + Pid;
    end;
  except
    Log('Looking for the app failed: ' + GetExceptionMessage);
  end;
  if Ours = '' then Ours := Hidden;
  if Ours <> '' then Ours := '/F' + Ours;
  Result := Ours;
end;

{ A version without the event (5.0.17 and older), or one that hangs. }
function EndMarelle(Page: TOutputProgressWizardPage): Boolean;
var
  Arguments: String;
  Code: Integer;
begin
  Result := False;
  Arguments := KillArguments;
  Log('taskkill ' + Arguments);
  if Arguments = '' then Exit;
  if Exec(ExpandConstant('{sys}\taskkill.exe'), Arguments, '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0) then
    Result := WaitForEnd(Page, KILL_WAIT);
  if Result or not MarelleRuns then begin
    Result := True;
    Exit;
  end;
  if SuppressibleMsgBox(CustomMessage('ClosingAdmin'), mbInformation, MB_OKCANCEL, IDOK) <> IDOK then Exit;
  if ShellExec('runas', ExpandConstant('{sys}\taskkill.exe'), Arguments, '', SW_HIDE, ewWaitUntilTerminated, Code) then
    Result := WaitForEnd(Page, KILL_WAIT);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Page: TOutputProgressWizardPage;
  Closed: Boolean;
begin
  Result := '';
  if not MarelleRuns then Exit;
  Page := CreateOutputProgressPage(CustomMessage('ClosingTitle'), CustomMessage('ClosingText'));
  Page.SetText(CustomMessage('ClosingWait'), '');
  Page.Show;
  try
    Closed := False;
    if AskToQuit then begin
      Log('Asked the app to quit');
      Closed := WaitForEnd(Page, QUIT_WAIT);
    end;
    if not Closed then Closed := EndMarelle(Page);
  finally
    Page.Hide;
  end;
  Log('The app is closed: ' + IntToStr(Ord(Closed)));
  if not Closed then Result := CustomMessage('ClosingFailed');
end;
