; Instalador do AniGUI (Inno Setup 6.3+, que suporta arm64). Compilar com:
;   iscc /DAppVersion=0.7.1 /DSuffix=x64 /DArch=x64 /DSourceDir=. anigui.iss
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "."
#endif
#ifndef Suffix
  #define Suffix "x64"
#endif
#ifndef Arch
  #define Arch "x64"
#endif
; AppId por arquitetura: x64 e arm64 podem conviver na mesma máquina.
#if Arch == "arm64"
  #define AppGuid "{{B7F1C0D2-3A4E-4B59-8C11-6D2E9F0A1B23}"
#else
  #define AppGuid "{{9A31B2C4-1F77-4C1E-9B0D-1C2A7E64F3A1}"
#endif

[Setup]
AppId={#AppGuid}
AppName=AniGUI
AppVersion={#AppVersion}
AppPublisher=Bryan
AppPublisherURL=https://github.com/SouBryan/anigui-rust
DefaultDirName={autopf}\AniGUI
DefaultGroupName=AniGUI
UninstallDisplayIcon={app}\AniGUI-rust.exe
OutputBaseFilename=AniGUI-rust-windows-{#Suffix}-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed={#Arch}
ArchitecturesInstallIn64BitMode={#Arch}
LicenseFile={#SourceDir}\THIRD-PARTY.md
; A limpeza opcional do desinstalador mexe no %LOCALAPPDATA% de quem desinstala, de propósito.
UsedUserAreasWarning=no

[Languages]
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#SourceDir}\AniGUI-rust.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\libmpv-2.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\THIRD-PARTY.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\AniGUI"; Filename: "{app}\AniGUI-rust.exe"
Name: "{group}\{cm:UninstallProgram,AniGUI}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\AniGUI"; Filename: "{app}\AniGUI-rust.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\AniGUI-rust.exe"; Description: "{cm:LaunchProgram,AniGUI}"; Flags: nowait postinstall skipifsilent

[Code]
// Um AniGUI por máquina: antes de instalar, sai o que veio do MSI (qualquer arquitetura) ou do
// setup da outra arquitetura. O mesmo AppId o Inno já atualiza por cima.
const
  // UpgradeCode de cada MSI, iguais aos do release.yml desde a primeira versão.
  MsiX64 = '{3C6C64B0-9E2F-4F0B-8A16-4E1D7B2A55C9}';
  MsiArm64 = '{5E7A2B93-4C1D-4F68-A0B7-2D9C8E14F3C2}';
#if Arch == "arm64"
  OtherSetup = '{9A31B2C4-1F77-4C1E-9B0D-1C2A7E64F3A1}_is1';
#else
  OtherSetup = '{B7F1C0D2-3A4E-4B59-8C11-6D2E9F0A1B23}_is1';
#endif

function MsiEnumRelatedProducts(UpgradeCode: String; Reserved, Index: Cardinal; ProductCode: String): Cardinal;
  external 'MsiEnumRelatedProductsW@msi.dll stdcall';

var
  DeleteData: Boolean;

function MsiProduct(UpgradeCode: String): String;
var
  Buffer: String;
begin
  SetLength(Buffer, 38);
  if MsiEnumRelatedProducts(UpgradeCode, 0, 0, Buffer) = 0 then
    Result := Buffer
  else
    Result := '';
end;

function OtherSetupUninstaller(): String;
begin
  if not RegQueryStringValue(HKLM64, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\' + OtherSetup,
    'UninstallString', Result) then
    Result := '';
end;

function RunRemoval(FileName, Params: String; var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Result := '';
  if not Exec(FileName, Params, '', SW_HIDE, ewWaitUntilTerminated, Code) then
    Code := -1;
  if Code = 3010 then
  begin
    NeedsRestart := True;
    Result := 'Reinicie o computador para terminar de remover o AniGUI anterior e rode o instalador de novo.';
  end
  else if Code <> 0 then
    Result := 'Não foi possível remover o AniGUI já instalado (código ' + IntToStr(Code) + ').';
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  X64, Arm64, Setup: String;
begin
  Result := '';
  X64 := MsiProduct(MsiX64);
  Arm64 := MsiProduct(MsiArm64);
  Setup := OtherSetupUninstaller();
  if (X64 = '') and (Arm64 = '') and (Setup = '') then
    exit;
  if SuppressibleMsgBox('O AniGUI já está instalado neste computador por outro instalador.' + #13#10#13#10 +
    'A instalação anterior será substituída. Seus dados são mantidos.', mbConfirmation, MB_OKCANCEL, IDOK) <> IDOK then
  begin
    Result := 'Instalação cancelada. Nada foi alterado.';
    exit;
  end;
  if X64 <> '' then
    Result := RunRemoval(ExpandConstant('{sys}\msiexec.exe'), '/x ' + X64 + ' /qn /norestart', NeedsRestart);
  if (Result = '') and (Arm64 <> '') then
    Result := RunRemoval(ExpandConstant('{sys}\msiexec.exe'), '/x ' + Arm64 + ' /qn /norestart', NeedsRestart);
  if (Result = '') and (Setup <> '') then
    Result := RunRemoval(RemoveQuotes(Setup), '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', NeedsRestart);
end;

// Caixinha do desinstalador. Desinstalação silenciosa (é a que o MSI usa na troca) mantém os dados.
function InitializeUninstall(): Boolean;
var
  Form: TSetupForm;
  Check: TNewCheckBox;
  OkButton, CancelButton: TNewButton;
begin
  Result := True;
  DeleteData := False;
  if UninstallSilent then
    exit;
  Form := CreateCustomForm(ScaleX(440), ScaleY(120), False, False);
  try
    Form.Caption := 'Desinstalar AniGUI';

    Check := TNewCheckBox.Create(Form);
    Check.Parent := Form;
    Check.SetBounds(ScaleX(16), ScaleY(16), ScaleX(408), ScaleY(20));
    Check.Caption := 'Apagar também meus dados do AniGUI';

    with TNewStaticText.Create(Form) do
    begin
      Parent := Form;
      SetBounds(ScaleX(34), ScaleY(40), ScaleX(390), ScaleY(30));
      Caption := 'Login, preferências, favoritos, playlists, progresso e caches. Downloads ficam.';
    end;

    OkButton := TNewButton.Create(Form);
    OkButton.Parent := Form;
    OkButton.SetBounds(ScaleX(256), ScaleY(84), ScaleX(80), ScaleY(24));
    OkButton.Caption := 'Continuar';
    OkButton.ModalResult := mrOk;
    OkButton.Default := True;

    CancelButton := TNewButton.Create(Form);
    CancelButton.Parent := Form;
    CancelButton.SetBounds(ScaleX(344), ScaleY(84), ScaleX(80), ScaleY(24));
    CancelButton.Caption := 'Cancelar';
    CancelButton.ModalResult := mrCancel;
    CancelButton.Cancel := True;

    Result := Form.ShowModal() = mrOk;
    DeleteData := Result and Check.Checked;
  finally
    Form.Free();
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Code: Integer;
begin
  if (CurUninstallStep = usPostUninstall) and DeleteData then
  begin
    DelTree(ExpandConstant('{localappdata}\AniGUI'), True, True, True);
    // Chave que abre a sessão, no Gerenciador de Credenciais.
    Exec(ExpandConstant('{sys}\cmdkey.exe'), '/delete:session-key.AniGUI', '', SW_HIDE, ewWaitUntilTerminated, Code);
  end;
end;
