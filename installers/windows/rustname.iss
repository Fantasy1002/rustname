#define MyAppName "rustname"
#define MyAppVersion "0.1.0"
#define MyAppExeName "rustname.exe"

[Setup]
AppId={{B5D05D5D-3E7D-4E1A-AF6B-1F6E7E8A5A21}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
OutputDir=Output
OutputBaseFilename=rustname-{#MyAppVersion}-setup
Compression=lzma
SolidCompression=yes
PrivilegesRequired=lowest

[Files]
Source: "..\..\target\release\rustname.exe"; DestDir: "{app}"; Flags: ignoreversion

[Tasks]
Name: "autostart"; Description: "Bei Windows-Anmeldung starten"; Flags: unchecked
Name: "explorer"; Description: "Explorer-Kontextmenü hinzufügen"; Flags: unchecked

[Icons]
Name: "{autostartmenu}\rustname"; Filename: "{app}\{#MyAppExeName}"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "rustname"; ValueData: """{app}\{#MyAppExeName}"""; Tasks: autostart
Root: HKCU; Subkey: "Software\Classes\*\shell\rustname"; ValueType: string; ValueName: ""; ValueData: "Mit rustname umbenennen"; Tasks: explorer
Root: HKCU; Subkey: "Software\Classes\*\shell\rustname\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" --rename ""%1"""; Tasks: explorer

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "rustname starten"; Flags: nowait postinstall skipifsilent
