[Setup]
AppId={{11111111-2222-3333-4444-555555555555}
AppName=DXFixture
AppVersion=1.0.0
DefaultDirName={localappdata}\Programs\DXFixture
PrivilegesRequired=lowest
OutputDir=out
OutputBaseFilename=old-setup
CreateUninstallRegKey=no
Uninstallable=yes
[Files]
Source: "files\old\DroidExtend.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "files\old\_internal\python314.dll"; DestDir: "{app}\_internal"; Flags: ignoreversion
[UninstallDelete]
Type: files; Name: "{app}\settings.json"
Type: filesandordirs; Name: "{app}\*"