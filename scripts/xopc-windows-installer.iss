#define AppName "xopc"
#define AppVersion "0.6.0"

[Setup]
AppId={{A7E83B1F-2C91-4B51-9F57-7D8B7A5A3B21}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=xopc
DefaultDirName={code:GetDefaultDir}
UsePreviousAppDir=no
DisableDirPage=no
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesInstallIn64BitMode=x64
OutputDir=..\dist
OutputBaseFilename=xopc-windows-x64
SetupIconFile=..\assets\prism\xopc.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
LanguageDetectionMethod=uilanguage
ShowLanguageDialog=no
UninstallDisplayName={#AppName}
CloseApplications=yes
CloseApplicationsFilter=xopc.exe
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "chinesesimplified"; MessagesFile: "ChineseSimplified.isl"

[CustomMessages]
english.LaunchProgram=Launch xopc
chinesesimplified.LaunchProgram=启动 xopc
english.CreateDesktopShortcut=Create a desktop shortcut
chinesesimplified.CreateDesktopShortcut=创建桌面快捷方式
english.Running= xopc is running. Close it and continue the installation?
chinesesimplified.Running=检测到 xopc 正在运行。是否先关闭进程并继续安装？
english.InstallCancelled=Installation canceled. Close xopc and try again.
chinesesimplified.InstallCancelled=安装已取消。请先关闭 xopc 后再重试。
english.CannotClose=Unable to close xopc. Close it manually and try again.
chinesesimplified.CannotClose=无法关闭正在运行的 xopc，请手动关闭后重试。

[Files]
Source: "..\dist\windows-x64\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion

[Icons]
Name: "{autoprograms}\xopc"; Filename: "{app}\xopc.exe"; WorkingDir: "{app}"
Name: "{userdesktop}\xopc"; Filename: "{app}\xopc.exe"; WorkingDir: "{app}"; Check: ShouldCreateDesktopIcon

[Run]
Filename: "{app}\xopc.exe"; Description: "{cm:LaunchProgram}"; Flags: postinstall nowait skipifsilent

[Code]
var
  DesktopShortcutCheck: TNewCheckBox;

function ShouldCreateDesktopIcon: Boolean;
begin
  Result := (DesktopShortcutCheck <> nil) and DesktopShortcutCheck.Checked;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if (CurPageID = wpFinished) and (DesktopShortcutCheck = nil) then
  begin
    DesktopShortcutCheck := TNewCheckBox.Create(WizardForm);
    DesktopShortcutCheck.Parent := WizardForm.FinishedPage;
    DesktopShortcutCheck.Caption := ExpandConstant('{cm:CreateDesktopShortcut}');
    DesktopShortcutCheck.Checked := True;
    DesktopShortcutCheck.Left := WizardForm.FinishedLabel.Left;
    DesktopShortcutCheck.Top := WizardForm.FinishedLabel.Top + WizardForm.FinishedLabel.Height + ScaleY(18);
    DesktopShortcutCheck.Width := WizardForm.FinishedPage.ClientWidth - DesktopShortcutCheck.Left * 2;
    DesktopShortcutCheck.Height := ScaleY(24);
    DesktopShortcutCheck.Font.Name := WizardForm.FinishedLabel.Font.Name;
    DesktopShortcutCheck.Font.Size := WizardForm.FinishedLabel.Font.Size;
  end;
end;

function GetDefaultDir(Param: String): String;
var
  Previous: String;
begin
  Previous := '';
  RegQueryStringValue(HKLM, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{A7E83B1F-2C91-4B51-9F57-7D8B7A5A3B21}_is1', 'InstallLocation', Previous);
  if (Previous <> '') and DirExists(Previous) and
     (Pos('\AppData\Local\Temp\', Lowercase(Previous)) = 0) and
     (Pos('xopc-closeapps-test-', Lowercase(Previous)) = 0) then
    Result := Previous
  else if DirExists('D:\') then
    Result := 'D:\xopc'
  else
    Result := 'C:\xopc';
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
begin
  Result := '';
  if not CheckForMutexes('xopc') then
    exit;

  if MsgBox(ExpandConstant('{cm:Running}'), mbConfirmation, MB_YESNO) <> IDYES then
  begin
    Result := ExpandConstant('{cm:InstallCancelled}');
    exit;
  end;

  Exec(ExpandConstant('{sys}\taskkill.exe'), '/IM xopc.exe /T /F', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Sleep(500);
  if CheckForMutexes('xopc') then
    Result := ExpandConstant('{cm:CannotClose}');
end;

