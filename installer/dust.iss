; Build: cargo build --release --locked, then ISCC installer\dust.iss
[Setup]
AppId={{6B0C6F0E-3B1B-4C39-9B0D-5C7E1C7B9A42}
AppName=Dust
AppVersion=0.7.0
AppPublisher=Dust
DefaultDirName={localappdata}\Programs\Dust
UsePreviousAppDir=no
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
OutputDir=..\dist
OutputBaseFilename=DustSetup
SetupIconFile=..\crates\browser\assets\dust.ico
UninstallDisplayIcon={app}\dust-planet.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; Makes Windows look at the icons again.
ChangesAssociations=yes

[Tasks]
Name: desktopicon; Description: "Add a shortcut to the desktop"; Flags: unchecked

; Dust was first called "Browser". Only the files that version installed are removed.
[InstallDelete]
Type: files; Name: "{localappdata}\Programs\Browser\browser.exe"
Type: files; Name: "{localappdata}\Programs\Browser\unins000.exe"
Type: files; Name: "{localappdata}\Programs\Browser\unins000.dat"
Type: dirifempty; Name: "{localappdata}\Programs\Browser"
Type: files; Name: "{userprograms}\Browser.lnk"
Type: files; Name: "{userdesktop}\Browser.lnk"

[Files]
Source: "..\target\release\dust.exe"; DestDir: "{app}"; Flags: ignoreversion
; Windows remembers a shortcut's picture by its file name, so a new logo needs a new name.
Source: "..\crates\browser\assets\dust.ico"; DestDir: "{app}"; DestName: "dust-planet.ico"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Dust"; Filename: "{app}\dust.exe"; IconFilename: "{app}\dust-planet.ico"
Name: "{userdesktop}\Dust"; Filename: "{app}\dust.exe"; IconFilename: "{app}\dust-planet.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\dust.exe"; Description: "Open Dust"; Flags: nowait postinstall skipifsilent

[Code]
function HasWebView2: Boolean;
var
  Version: String;
  Key: String;
begin
  Key := 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  Result := (RegQueryStringValue(HKLM, 'SOFTWARE\WOW6432Node\' + Key, 'pv', Version)
    or RegQueryStringValue(HKCU, 'Software\' + Key, 'pv', Version))
    and (Version <> '') and (Version <> '0.0.0.0');
end;

function InitializeSetup: Boolean;
begin
  Result := HasWebView2;
  if not Result then
    SuppressibleMsgBox('Dust needs the Microsoft Edge WebView2 Runtime, which this computer does not have. '
      + 'Install it from Microsoft''s website, then run this setup again.', mbCriticalError, MB_OK, IDOK);
end;
