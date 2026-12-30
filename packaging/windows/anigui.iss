; Instalador do AniGUI (Inno Setup 6.3+, que suporta arm64). Compilar com:
;   iscc /DAppVersion=0.7.6 /DSuffix=x64 /DArch=x64 /DSourceDir=. anigui.iss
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

// O número está escrito como o app escreve? "001" não está: é página de alguém, não capa.
function IsId(S: String): Boolean;
begin
  Result := IntToStr(StrToInt64Def(S, 0)) = S;
end;

// As duas funções abaixo seguem `is_cover_file` (catalog/covers.rs) e `is_cache_file` (reader/cache.rs).
function IsCoverFile(Name: String): Boolean;
var
  Tmp: Integer;
begin
  Tmp := Pos('.tmp-', Name);
  if Tmp > 0 then
    Name := Copy(Name, 1, Tmp - 1);
  if (Copy(Name, 1, 9) = 'playlist-') and (Copy(Name, Length(Name) - 3, 4) = '.png') then
    Result := IsId(Copy(Name, 10, Length(Name) - 13))
  else
    Result := (Copy(Name, Length(Name) - 3, 4) = '.jpg') and IsId(Copy(Name, 1, Length(Name) - 4));
end;

function IsCacheFile(Name: String): Boolean;
var
  I: Integer;
begin
  Result := Pos('-', Name) = 17;
  for I := 1 to 16 do
    if Result then
      Result := Pos(Copy(Name, I, 1), '0123456789abcdef') > 0;
end;

// Apaga de uma pasta de cache só o que é do app; ela sai junto se ficar vazia.
procedure DeleteCache(Dir: String; Covers: Boolean);
var
  Found: TFindRec;
  Ours: Boolean;
begin
  if FindFirst(Dir + '\*', Found) then
  try
    repeat
      if Covers then
        Ours := IsCoverFile(Found.Name)
      else
        Ours := IsCacheFile(Found.Name);
      if Ours and (Found.Attributes and FILE_ATTRIBUTE_DIRECTORY = 0) then
        DeleteFile(Dir + '\' + Found.Name);
    until not FindNext(Found);
  finally
    FindClose(Found);
  end;
  RemoveDir(Dir);
end;

// Apaga só o que o app grava, pela mesma lista de platform/wipe.rs: a pessoa pode ter escolhido um
// destino de download aqui dentro.
procedure DeleteAppData(Dir: String);
var
  Files: TStringList;
  I: Integer;
begin
  Files := TStringList.Create();
  try
    Files.CommaText := 'session.bin,settings.json,queue.json,playlists.json,favorites.json,' +
      'catalog.json,manga-catalog.json,progresso-manga.json';
    for I := 0 to Files.Count - 1 do
    begin
      DeleteFile(Dir + '\' + Files[I]);
      // Temporários de gravação interrompida.
      DelTree(Dir + '\' + Files[I] + '.tmp*', False, True, False);
    end;
  finally
    Files.Free();
  end;
  DelTree(Dir + '\session.tmp-*', False, True, False);
  DeleteCache(Dir + '\covers', True);
  DeleteCache(Dir + '\leitor', False);
  RemoveDir(Dir);
end;

// Caixinha do desinstalador. Desinstalação silenciosa (é a que o MSI usa na troca) mantém os dados, a
// não ser com /APAGARDADOS=1, que o teste dos instaladores usa.
function InitializeUninstall(): Boolean;
var
  Form: TSetupForm;
  Check: TNewCheckBox;
  OkButton, CancelButton: TNewButton;
begin
  Result := True;
  DeleteData := ExpandConstant('{param:APAGARDADOS|0}') = '1';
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
    DeleteAppData(ExpandConstant('{localappdata}\AniGUI'));
    // Chave que abre a sessão, no Gerenciador de Credenciais.
    Exec(ExpandConstant('{sys}\cmdkey.exe'), '/delete:session-key.AniGUI', '', SW_HIDE, ewWaitUntilTerminated, Code);
  end;
end;
