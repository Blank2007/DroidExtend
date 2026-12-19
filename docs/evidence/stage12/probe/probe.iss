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
OutputBaseFilename=probe-setup
WizardStyle=modern
ShowLanguageDialog=no
[Files]
Source: "dummy.txt"; DestDir: "{app}"; Flags: ignoreversion
[Code]
function NormalizeInstallDir(const Path: String): String;
var
  P: String;
begin
  P := Trim(Path);
  StringChangeEx(P, '/', '\', True);
  while (Length(P) > 3) and (P[Length(P)] = '\') do
    P := Copy(P, 1, Length(P) - 1);
  Result := P;
end;

function IsUsableInstallDir(const Path: String): Boolean;
var
  P: String;
  I: Integer;
  Ch: Char;
begin
  Result := False;
  P := NormalizeInstallDir(Path);
  if Length(P) > 240 then
    Exit;
  // UNC path: Inno accepts \\server\share; leave it alone if well formed.
  if (Length(P) >= 2) and (P[1] = '\') and (P[2] = '\') then
  begin
    Result := Pos('\', Copy(P, 3, Length(P) - 2)) > 0;
    Exit;
  end;
  // Inno requires at least 4 characters (X:\dir) when root directories are
  // not allowed; this also rejects drive roots such as "D:\".
  if Length(P) < 4 then
    Exit;
  if Pos(UpperCase(Copy(P, 1, 1)), 'ABCDEFGHIJKLMNOPQRSTUVWXYZ') = 0 then
    Exit;
  if (P[2] <> ':') or (P[3] <> '\') then
    Exit;
  for I := 3 to Length(P) do
  begin
    Ch := P[I];
    if (Ch = '/') or (Ch = ':') or (Ch = '*') or (Ch = '?') or (Ch = '"') or
       (Ch = '<') or (Ch = '>') or (Ch = '|') or (Ord(Ch) < 32) then
      Exit;
  end;
  Result := True;
end;

function PreviousInstallDir(): String;
var
  Key, Value: String;
begin
  Result := '';
  Key := 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE}_is1';
  if RegQueryStringValue(HKLM64, Key, 'Inno Setup: App Path', Value) and IsUsableInstallDir(Value) then
    Result := NormalizeInstallDir(Value)
  else if RegQueryStringValue(HKLM32, Key, 'Inno Setup: App Path', Value) and IsUsableInstallDir(Value) then
    Result := NormalizeInstallDir(Value)
  else if RegQueryStringValue(HKCU64, Key, 'Inno Setup: App Path', Value) and IsUsableInstallDir(Value) then
    Result := NormalizeInstallDir(Value)
  else if RegQueryStringValue(HKCU32, Key, 'Inno Setup: App Path', Value) and IsUsableInstallDir(Value) then
    Result := NormalizeInstallDir(Value);
end;

procedure InitializeWizard();
var
  RequestedDir, FixedDir: String;
begin
  RequestedDir := WizardForm.DirEdit.Text;
  if IsUsableInstallDir(RequestedDir) then
    Exit;
  FixedDir := PreviousInstallDir();
  if FixedDir = '' then
    FixedDir := ExpandConstant('{localappdata}\Programs\{#AppName}');
  Log(Format('Ignoring unusable /DIR value "%s"; installing to "%s" instead.', [RequestedDir, FixedDir]));
  WizardForm.DirEdit.Text := FixedDir;
end;

