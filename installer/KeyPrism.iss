#ifndef Version
  #define Version "0.4.4"
#endif
[Setup]
AppId={{8C3C5F3E-B60E-4B01-8BC1-117328BEDAB6}
AppName=KeyPrism
AppVersion={#Version}
AppPublisher=KeyPrism
AppPublisherURL=https://github.com/hannsraaz/Key-Prism
DefaultDirName={localappdata}\Programs\KeyPrism
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
DisableProgramGroupPage=yes
DisableDirPage=auto
UninstallDisplayIcon={app}\KeyPrism.exe
OutputDir=..\dist
OutputBaseFilename=KeyPrism-{#Version}-Setup-x64
Compression=lzma2
SolidCompression=yes
SetupIconFile=..\target\KeyPrism.ico
CloseApplications=yes
RestartApplications=no
ChangesAssociations=no

[Tasks]
Name: desktopicon; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "..\target\release\acer-rgb-single-zone.exe"; DestDir: "{app}"; DestName: "KeyPrism.exe"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\KeyPrism"; Filename: "{app}\KeyPrism.exe"
Name: "{userdesktop}\KeyPrism"; Filename: "{app}\KeyPrism.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\KeyPrism.exe"; Description: "Open KeyPrism in preview mode"; Flags: nowait postinstall skipifsilent

[Code]
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Cmd: String;
  RunKey: String;
begin
  if Step = usUninstall then begin
    RunKey := 'Software\Microsoft\Windows\CurrentVersion\Run';
    if RegQueryStringValue(HKCU, RunKey, 'AcerRGB-SingleZone', Cmd) then
      if Pos(Lowercase(ExpandConstant('"{app}\KeyPrism.exe" ')), Lowercase(Cmd)) = 1 then
        RegDeleteValue(HKCU, RunKey, 'AcerRGB-SingleZone');
  end;
end;
