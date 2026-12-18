[Setup]
AppId={{11111111-2222-3333-4444-555555555555}
AppName=DXFixture
AppVersion=2.0.0
DefaultDirName={localappdata}\Programs\DXFixture
PrivilegesRequired=lowest
OutputDir=out
OutputBaseFilename=new-setup
CreateUninstallRegKey=no
Uninstallable=yes
UninstallLogMode=overwrite
[InstallDelete]
Type: filesandordirs; Name: "{app}\_internal"
[Files]
Source: "files\new\DroidExtend.exe"; DestDir: "{app}"; Flags: ignoreversion