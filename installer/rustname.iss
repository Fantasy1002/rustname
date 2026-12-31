#define MyAppName "rustname"
#ifndef MyAppVersion
#define MyAppVersion "0.1.0"
#endif
#define MyAppExeName "rustname.exe"

[Setup]
AppId={{B5D05D5D-3E7D-4E1A-AF6B-1F6E7E8A5A21}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
DefaultDirName={localappdata}\Programs\{#MyAppName}
DefaultGroupName={#MyAppName}
OutputDir=Output
OutputBaseFilename=rustname-setup-{#MyAppVersion}
Compression=lzma
SolidCompression=yes
PrivilegesRequired=lowest
UninstallDisplayIcon={app}\{#MyAppExeName}
CloseApplications=yes
RestartApplications=no

[Files]
Source: "..\target\release\rustname.exe"; DestDir: "{app}"; Flags: ignoreversion

[Tasks]
Name: "autostart"; Description: "Mit Windows starten (Autostart)"; Flags: checkedonce
Name: "explorer"; Description: "Explorer-Rechtsklick-Menü hinzufügen"; Flags: checkedonce

[Icons]
Name: "{autoprograms}\rustname"; Filename: "{app}\{#MyAppExeName}"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "rustname"; ValueData: """{app}\{#MyAppExeName}"" --background"; Tasks: autostart; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\*\shell\rustname"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Mit rustname umbenennen"; Tasks: explorer; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\*\shell\rustname"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\{#MyAppExeName}"; Tasks: explorer
Root: HKCU; Subkey: "Software\Classes\*\shell\rustname\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" --rename ""%1"""; Tasks: explorer
Root: HKCU; Subkey: "Software\Classes\Directory\shell\rustname"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Mit rustname umbenennen"; Tasks: explorer; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Directory\shell\rustname"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\{#MyAppExeName}"; Tasks: explorer
Root: HKCU; Subkey: "Software\Classes\Directory\shell\rustname\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" --rename ""%1"""; Tasks: explorer

[Run]
Filename: "{app}\{#MyAppExeName}"; Parameters: "--configure-install --autostart={code:AutoStartValue} --explorer-integration={code:ExplorerValue}"; Flags: runhidden waituntilterminated
Filename: "{app}\{#MyAppExeName}"; Description: "rustname jetzt starten"; Flags: nowait postinstall skipifsilent

[Code]
var
  RemoveUserData: Boolean;

function AutoStartValue(Param: String): String;
begin
  if WizardIsTaskSelected('autostart') then
    Result := 'true'
  else
    Result := 'false';
end;

function ExplorerValue(Param: String): String;
begin
  if WizardIsTaskSelected('explorer') then
    Result := 'true'
  else
    Result := 'false';
end;

procedure StopRustname;
var
  ResultCode: Integer;
begin
  if FileExists(ExpandConstant('{app}\{#MyAppExeName}')) then
  begin
    Exec(ExpandConstant('{app}\{#MyAppExeName}'), '--shutdown', '',
      SW_HIDE, ewWaitUntilTerminated, ResultCode);
    Sleep(1000);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopRustname;
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  StopRustname;
  RemoveUserData :=
    MsgBox('Auch rustname-Einstellungen, gelernte Namen und Undo-Daten entfernen?',
      mbConfirmation, MB_YESNO) = IDYES;
  Result := True;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  UserDataDir: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'rustname');
    RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Classes\*\shell\rustname');
    RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Classes\Directory\shell\rustname');
  end;
  if (CurUninstallStep = usPostUninstall) and RemoveUserData then
  begin
    UserDataDir := ExpandConstant('{userappdata}\rustname');
    DelTree(UserDataDir, True, True, True);
  end;
end;
