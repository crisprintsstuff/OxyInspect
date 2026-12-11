#ifndef AppVersion
  #define AppVersion "0.0.1"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\target\x86_64-pc-windows-msvc\dist"
#endif
#define RepoRoot "..\.."
#define Repository "https://github.com/crisprintsstuff/OxyInspect"

[Setup]
AppId={{A12A179F-48BC-4F89-87A1-69041CCCDDB2}
AppName=OxyInspect
AppVersion={#AppVersion}
AppPublisher=The OxyInspect Contributors
AppPublisherURL={#Repository}
AppSupportURL={#Repository}/issues
AppUpdatesURL={#Repository}/releases
VersionInfoVersion={#AppVersion}.0
VersionInfoProductName=OxyInspect
DefaultDirName={autopf}\OxyInspect
DisableDirPage=no
DefaultGroupName=OxyInspect
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SetupIconFile={#RepoRoot}\packaging\icons\oxyinspect.ico
UninstallDisplayIcon={app}\oxyinspect.ico
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir={#RepoRoot}\dist
OutputBaseFilename=OxyInspect-{#AppVersion}-windows-x86_64-setup

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\oxyinspect.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\packaging\icons\oxyinspect.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\LICENSE-MIT"; DestDir: "{app}"; DestName: "LICENSE-MIT.txt"; Flags: ignoreversion
Source: "{#RepoRoot}\LICENSE-APACHE"; DestDir: "{app}"; DestName: "LICENSE-APACHE.txt"; Flags: ignoreversion
Source: "{#RepoRoot}\assets\OFL-Inter.txt"; DestDir: "{app}"; DestName: "OFL-Inter.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\OxyInspect"; Filename: "{app}\oxyinspect.exe"; IconFilename: "{app}\oxyinspect.ico"; WorkingDir: "{app}"
Name: "{autodesktop}\OxyInspect"; Filename: "{app}\oxyinspect.exe"; IconFilename: "{app}\oxyinspect.ico"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\oxyinspect.exe"; Description: "{cm:LaunchProgram,OxyInspect}"; Flags: nowait postinstall skipifsilent
