#define AppName "DroidExtendProbe12"
#define AppVer "3.0.2"
[Setup]
AppId={{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE}
AppName={#AppName}
AppVersion={#AppVer}
DefaultDirName={localappdata}\Programs\DroidExtendProbe12Default
DisableDirPage=no
UsePreviousAppDir=yes
PrivilegesRequired=lowest
OutputDir=out
OutputBaseFilename=old-setup
WizardStyle=modern
ShowLanguageDialog=no
[Files]
Source: "dummy.txt"; DestDir: "{app}"; Flags: ignoreversion
[Code]
// no hotfix: stock Inno validation of /DIR=
