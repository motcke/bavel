; Bavel installer, Inno Setup 6 (SPEC 6.3, D50).
; Build after `cargo build --release -p bavel`:
;   iscc /DAppVersion=1.1.1 installer\bavel.iss
; Output: target\installer\Bavel-Setup-<version>.exe

#ifndef AppVersion
  #error Pass the version: iscc /DAppVersion=x.y.z installer\bavel.iss
#endif

[Setup]
; Never change AppId: upgrades and uninstall find the installed copy by it.
AppId={{ED6D0CAC-AEE5-400D-B0D4-75E606807AF3}
AppName=Bavel
AppVersion={#AppVersion}
AppVerName=Bavel {#AppVersion}
AppPublisher=Bavel
AppPublisherURL=https://github.com/motcke/bavel
VersionInfoVersion={#AppVersion}
; Per user, no admin rights: {autopf} is %LOCALAPPDATA%\Programs here.
PrivilegesRequired=lowest
DefaultDirName={autopf}\Bavel
DisableProgramGroupPage=yes
DisableDirPage=auto
DisableReadyPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; Bavel is closed by StopBavel below, not by the Restart Manager.
CloseApplications=no
OutputDir=..\target\installer
OutputBaseFilename=Bavel-Setup-{#AppVersion}
SetupIconFile=..\crates\bavel\res\bavel.ico
; Built by docs/tools/make-icons.py, for 100%, 150% and 200% scaling.
WizardImageFile=wizard-large-100.bmp,wizard-large-150.bmp,wizard-large-200.bmp
WizardSmallImageFile=wizard-small-100.bmp,wizard-small-150.bmp,wizard-small-200.bmp
UninstallDisplayIcon={app}\bavel.exe
UninstallDisplayName=Bavel
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes

[Languages]
Name: "hebrew"; MessagesFile: "compiler:Languages\Hebrew.isl"

[CustomMessages]
hebrew.AutoStart=הפעלה עם Windows

[Tasks]
Name: "autostart"; Description: "{cm:AutoStart}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Registry]
; The same value Bavel's own "start with Windows" writes (SPEC 6.3).
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Bavel"; ValueData: """{app}\bavel.exe"""; Tasks: autostart; Flags: uninsdeletevalue

[Files]
Source: "..\target\release\bavel.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Bavel"; Filename: "{app}\bavel.exe"
Name: "{autodesktop}\Bavel"; Filename: "{app}\bavel.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\bavel.exe"; Description: "{cm:LaunchProgram,Bavel}"; Flags: nowait postinstall

[Code]
const
  WM_COMMAND = $0111;
  CMD_EXIT = 106; { the tray menu's Exit command (D39) }

{ Close a running Bavel through its own Exit command, so the file can be
  replaced or removed and the tray icon goes away. Waits up to 5 s. }
procedure StopBavel();
var
  I: Integer;
begin
  if FindWindowByClassName('Bavel.Main') = 0 then
    Exit;
  PostMessage(FindWindowByClassName('Bavel.Main'), WM_COMMAND, CMD_EXIT, 0);
  for I := 1 to 50 do
  begin
    Sleep(100);
    if FindWindowByClassName('Bavel.Main') = 0 then
      Exit;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopBavel();
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  StopBavel();
  Result := True;
end;

{ Bavel can also set the start-with-Windows value from its menu; remove it
  with the program in every case. The settings and logs in %APPDATA%\Bavel stay. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Bavel');
end;
