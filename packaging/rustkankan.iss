; Windows 安装包。用法：iscc /DVersion=0.1.0 packaging\rustkankan.iss
#ifndef Version
  #define Version "0.1.0"
#endif

[Setup]
AppId={{7C0B3E52-52B5-4F0C-9B1E-6A5D0E3C9F41}
AppName=RustKanKan
AppVersion={#Version}
AppPublisher=大佬AI论坛
AppPublisherURL=https://www.dalao.cc/
DefaultDirName={autopf}\RustKanKan
DisableProgramGroupPage=yes
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=RustKanKan-{#Version}-windows-x64-setup
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\rustkankan.exe
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=force

[Languages]
#if FileExists(SourcePath + "ChineseSimplified.isl")
Name: "zh"; MessagesFile: "ChineseSimplified.isl"
#endif
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\target\release\rustkankan.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\RustKanKan"; Filename: "{app}\rustkankan.exe"
Name: "{autodesktop}\RustKanKan"; Filename: "{app}\rustkankan.exe"; Tasks: desktopicon

[Run]
; 以当前用户的身份登记图片格式，让右键“打开方式”里有 RustKanKan
Filename: "{app}\rustkankan.exe"; Parameters: "--register"; Flags: runasoriginaluser runhidden
Filename: "{app}\rustkankan.exe"; Description: "{cm:LaunchProgram,RustKanKan}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; 先退出托盘里的程序，再清掉开机启动和格式登记
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM rustkankan.exe"; Flags: runhidden; RunOnceId: "StopApp"
Filename: "{app}\rustkankan.exe"; Parameters: "--unregister"; Flags: runhidden; RunOnceId: "Unregister"
