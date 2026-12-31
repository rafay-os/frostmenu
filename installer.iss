[Setup]
AppName=FrostMenu
AppVersion=0.1.0
DefaultDirName={localappdata}\Programs\FrostMenu
DisableProgramGroupPage=yes
DisableDirPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=output
OutputBaseFilename=FrostMenu-setup
Compression=lzma2
SolidCompression=yes
UninstallDisplayIcon={app}\frostmenu.exe

[Files]
Source: "target\release\frostmenu.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "menu.ini"; DestDir: "{app}"; Flags: onlyifdoesntexist

[Tasks]
Name: startup; Description: "Start FrostMenu when Windows starts"

[Icons]
Name: "{userprograms}\FrostMenu"; Filename: "{app}\frostmenu.exe"
Name: "{userstartup}\FrostMenu"; Filename: "{app}\frostmenu.exe"; Tasks: startup

[Run]
Filename: "{app}\frostmenu.exe"; Description: "Run FrostMenu now"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/f /im frostmenu.exe"; Flags: runhidden; RunOnceId: "StopFrostMenu"

[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
var Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/f /im frostmenu.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Result := '';
end;
