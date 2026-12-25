; Build: cargo build --release --locked, then ISCC installer\browser.iss
[Setup]
AppId={{6B0C6F0E-3B1B-4C39-9B0D-5C7E1C7B9A42}
AppName=Browser
AppVersion=0.1.0
AppPublisher=Browser
DefaultDirName={localappdata}\Programs\Browser
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
OutputDir=..\dist
OutputBaseFilename=BrowserSetup
SetupIconFile=..\crates\browser\assets\browser.ico
UninstallDisplayIcon={app}\browser.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: desktopicon; Description: "Add a shortcut to the desktop"; Flags: unchecked

[Files]
Source: "..\target\release\browser.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Browser"; Filename: "{app}\browser.exe"
Name: "{userdesktop}\Browser"; Filename: "{app}\browser.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\browser.exe"; Description: "Open Browser"; Flags: nowait postinstall skipifsilent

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
    SuppressibleMsgBox('Browser needs the Microsoft Edge WebView2 Runtime, which this computer does not have. '
      + 'Install it from Microsoft''s website, then run this setup again.', mbCriticalError, MB_OK, IDOK);
end;
