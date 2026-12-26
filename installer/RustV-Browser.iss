[Setup]
AppId={{A6F1F3C2-9A44-4D9C-8D78-1F0B2E6A93C4}
AppName=RustV Browser
AppVersion=0.1.0
AppVerName=RustV Browser 0.1.0
AppPublisher=RustV Project
AppPublisherURL=https://github.com/0ibro/RustV-Browser
AppSupportURL=https://github.com/0ibro/RustV-Browser
DefaultDirName={autopf}\RustV Browser
DefaultGroupName=RustV Browser
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64
PrivilegesRequired=admin
Uninstallable=yes
UninstallDisplayName=RustV Browser
UninstallDisplayIcon={app}\runtime\firefox.exe,0
OutputDir=output
OutputBaseFilename=RustV-Browser-Setup
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
SetupLogging=yes
CloseApplications=yes
RestartApplications=no
UsePreviousAppDir=yes
VersionInfoVersion=0.1.0.0
VersionInfoDescription=RustV Browser Setup
VersionInfoProductName=RustV Browser
VersionInfoCompany=RustV Project
ChangesAssociations=no
DisableWelcomePage=no

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"; GroupDescription: "Дополнительные ярлыки:"; Flags: unchecked

[Files]
Source: "payload\RustV-Browser.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "payload\runtime\*"; DestDir: "{app}\runtime"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "payload\README.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "payload\FIREFOX-NOTICE.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\RustV Browser"; Filename: "{app}\RustV-Browser.exe"; WorkingDir: "{app}"; IconFilename: "{app}\runtime\firefox.exe"
Name: "{group}\Удалить RustV Browser"; Filename: "{uninstallexe}"
Name: "{autodesktop}\RustV Browser"; Filename: "{app}\RustV-Browser.exe"; WorkingDir: "{app}"; IconFilename: "{app}\runtime\firefox.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\RustV-Browser.exe"; Description: "Запустить RustV Browser"; Flags: nowait postinstall skipifsilent

[Code]
var
  RemoveBrowserProfile: Boolean;

function InitializeUninstall(): Boolean;
begin
  Result := True;
  RemoveBrowserProfile := False;

  if not UninstallSilent then
    RemoveBrowserProfile :=
      MsgBox(
        'Удалить также профиль RustV Browser? В нём находятся закладки, пароли, история, cookies и расширения. Если выбрать «Нет», личные данные останутся на компьютере.',
        mbConfirmation,
        MB_YESNO or MB_DEFBUTTON2
      ) = IDYES;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  ProfilePath: String;
begin
  if (CurUninstallStep = usPostUninstall) and RemoveBrowserProfile then
  begin
    ProfilePath := ExpandConstant('{localappdata}\RustV-Browser');
    if DirExists(ProfilePath) then
      DelTree(ProfilePath, True, True, True);
  end;
end;
