# Troca entre setup.exe e MSI, inclusive vindo da 0.7.3 publicada. Roda como administrador.
param([string]$Arch)
$ErrorActionPreference = "Stop"
$root = $PWD.Path
$new = @{ setup = "$root\AniGUI-rust-windows-$Arch-setup.exe"; msi = "$root\AniGUI-rust-windows-$Arch.msi" }
New-Item -ItemType Directory -Force "$root\old" | Out-Null
gh release download v0.7.3 -p "AniGUI-rust-windows-$Arch-setup.exe" -p "AniGUI-rust-windows-$Arch.msi" -D "$root\old" --clobber
$old = @{ setup = "$root\old\AniGUI-rust-windows-$Arch-setup.exe"; msi = "$root\old\AniGUI-rust-windows-$Arch.msi" }
$dir = "$env:ProgramFiles\AniGUI"
$data = "$env:LOCALAPPDATA\AniGUI"

function Entries {
  Get-ChildItem "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", "HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall" -ErrorAction SilentlyContinue |
    Get-ItemProperty | Where-Object DisplayName -like "AniGUI*"
}
function Run($file, $arguments) {
  $p = Start-Process $file -ArgumentList $arguments -Wait -PassThru
  if ($p.ExitCode -ne 0) {
    Get-ChildItem "$root\*.log" | ForEach-Object { "---- $_"; Get-Content $_ -Tail 60 }
    throw "$file $arguments terminou com $($p.ExitCode)"
  }
}
function Install($kind, $path) {
  if ($kind -eq "msi") { Run "msiexec.exe" "/i `"$path`" /qn /norestart /l*v `"$root\msi.log`"" }
  else { Run $path "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LOG=`"$root\setup.log`"" }
}
function Remove-All {
  foreach ($e in @(Entries)) {
    if ($e.WindowsInstaller -eq 1) { Run "msiexec.exe" "/x $($e.PSChildName) /qn /norestart" }
    else { Run $e.UninstallString.Trim('"') "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART" }
  }
}
function Assert-Only($kind) {
  $all = @(Entries)
  if ($all.Count -ne 1) { $all | Format-List DisplayName, DisplayVersion, PSChildName | Out-String; throw "esperava 1 entrada, há $($all.Count)" }
  $isMsi = $all[0].WindowsInstaller -eq 1
  if ($isMsi -ne ($kind -eq "msi")) { throw "ficou a entrada errada: $($all[0].PSChildName)" }
  foreach ($f in "AniGUI-rust.exe", "libmpv-2.dll") { if (-not (Test-Path "$dir\$f")) { throw "faltou $f depois de instalar $kind" } }
  if ((Get-FileHash "$dir\AniGUI-rust.exe").Hash -ne (Get-FileHash "$root\AniGUI-rust.exe").Hash) { throw "o executável não é o novo" }
  if (Test-Path "$dir\portable.txt") { throw "instalador levou o marcador de portátil" }
  if (-not (Test-Path "$data\favorites.json")) { throw "os dados do usuário sumiram" }
}

New-Item -ItemType Directory -Force $data | Out-Null
Set-Content "$data\favorites.json" "[]"

foreach ($case in @(
    @("old", "msi", "setup"), @("old", "setup", "msi"),
    @("old", "msi", "msi"), @("old", "setup", "setup"),
    @("new", "setup", "msi"), @("new", "msi", "setup"))) {
  $from, $first, $second = $case
  $path = if ($from -eq "old") { $old[$first] } else { $new[$first] }
  "== $from $first -> new $second"
  Install $first $path
  Install $second $new[$second]
  Assert-Only $second
  Remove-All
  if (@(Entries).Count -ne 0) { throw "sobrou entrada depois de desinstalar" }
  if (Test-Path "$dir\AniGUI-rust.exe") { throw "sobrou o executável depois de desinstalar" }
}

"== os dois da 0.7.3 já duplicados, atualizando por cada um"
foreach ($kind in "setup", "msi") {
  Install "msi" $old.msi; Install "setup" $old.setup
  Install $kind $new[$kind]; Assert-Only $kind; Remove-All
}

if ($Arch -eq "arm64") {
  "== x64 da 0.7.3 (emulado) -> arm64 novo"
  gh release download v0.7.3 -p "AniGUI-rust-windows-x64.msi" -D "$root\old" --clobber
  foreach ($kind in "setup", "msi") {
    Install "msi" "$root\old\AniGUI-rust-windows-x64.msi"
    Install $kind $new[$kind]; Assert-Only $kind; Remove-All
  }
}
if (-not (Test-Path "$data\favorites.json")) { throw "desinstalação silenciosa apagou os dados" }

"== desinstalar apagando os dados poupa os downloads"
$ours = "favorites.json", "queue.json.tmp-1-2", "session.tmp-9", "covers\21.jpg", "covers\-7.jpg",
  "covers\playlist-3.png", "leitor\0123456789abcdef-Cap 1.cbz"
$downloads = "MeusDownloads\teste.mkv", "covers\Naruto - 01.mkv", "covers\001.jpg", "leitor\Naruto - 01.mkv.part.0"
foreach ($f in $ours + $downloads) { New-Item -ItemType File -Force "$data\$f" | Out-Null }
Install "setup" $new.setup
$e = @(Entries)[0]
Run $e.UninstallString.Trim('"') "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /APAGARDADOS=1"
foreach ($f in $ours) { if (Test-Path -LiteralPath "$data\$f") { throw "sobrou $f depois de apagar os dados" } }
foreach ($f in $downloads) { if (-not (Test-Path -LiteralPath "$data\$f")) { throw "o desinstalador apagou o download $f" } }
"OK: todos os casos"
