# AniGUI Rust

Cliente desktop do acervo **Anitsu Cloud**, em Rust. A organização de telas segue o AniGUI legado.

Projeto independente, reconhecido oficialmente pelo Anitsu e mantido em colaboração direta com a staff do acervo (cujo código é revisado por ela), sem vínculo oficial com o Discord.

![Acervo em grade](docs/acervo.png)

## O que tem

- **Acervo**: navegação por pastas, grade ou lista, favoritos persistentes e contador de pastas/arquivos, além de botão **Streamar pasta** para tocar todos os episódios em sequência. Na lista, as divisórias do cabeçalho são arrastáveis para redimensionar Nome, Tamanho e Modificado.
- **Playlists**: junte episódios de animes diferentes numa mesma fila e assista intercalado, sem cansar de uma série só. Na tela de pastas, "Adicionar pasta" manda todos os vídeos da pasta atual; com arquivos selecionados, "Adicionar à playlist" manda só eles; a playlist toca em ordem ou aleatória, com botão de anterior/próximo no player. Dá para renomear pelo lápis e trocar a capa: um anime da própria playlist (capa do catálogo) ou um PNG/JPG do computador, copiado para `%LOCALAPPDATA%\AniGUI\covers`. O **X** que aparece na playlist ao passar o mouse exclui a lista (nada baixado é apagado).
- **Catálogo**: capas, ano, episódios e nota, com filtro A–Z e cards que abrem direto a pasta certa.
- **Mangás**: grade própria com capa, ano, volumes e nota, filtro A–Z e busca, e cards que abrem a pasta da série no acervo. Pasta que guarda os capítulos num `.zip` abre como lista de capítulos, com o selo de volumes (`8/26 volumes`) ao lado do catálogo.
- **Leitor de mangá**: abre `.cbz`/`.zip`/`.cbr`/`.rar` e pastas de imagens (inclusive AVIF), com modos LTR, RTL e webtoon (coluna contínua), zoom, encaixe pela largura, progresso salvo por capítulo e passagem automática para o próximo. Capítulo em `.zip` abre na hora e busca página por página, sem baixar o arquivo inteiro; o que precisa descer antes (`.rar` e contêiner de capítulos) mostra barra de progresso.
- **Busca local**: tolera acento e pontuação, então `re:zero` acha `Re-Zero kara Hajimeru Isekai Seikatsu`.
- **Downloads**: clique simples no episódio toca no player; **duplo clique** baixa o episódio. Duplo clique numa pasta baixa a pasta inteira (subpastas preservadas, pede confirmação), e o botão direito tem "Baixar a pasta", "Baixar somente pastas", "Abrir pasta" e, no episódio, "Baixar episódio" e "Reproduzir no player". Em **Configurações > Organização dos downloads** dá para escolher entre **Sem pasta** (padrão, episódio solto no destino), **Pasta do anime** (`Naruto/01.mkv`) ou **Como no acervo** (todas as subpastas da nuvem). A fila roda de cima para baixo, com pausa e retomada por arquivo, downloads simultâneos, medição real de velocidade (`MB/s` e `Mbps`) e continuação depois de fechar o app; o ✓ no cabeçalho limpa os concluídos.
- **Player**: embutido (libmpv) com áudio, legendas, velocidade e tela cheia; ou MPV/VLC externos (com fila completa de episódios para pastas e playlists). Clique no vídeo pausa/continua, duplo clique alterna a tela cheia e clicar fora do player fecha. Ao terminar no player embutido, passa sozinho para o próximo episódio da pasta ou da playlist.
- **Discord Rich Presence**: exibe no perfil do Discord o anime ou o mangá, temporada/subpasta, episódio ou capítulo, capa do catálogo (ou do MyAnimeList, na leitura), barra de progresso (no player embutido), status de leitura/player externo, área de navegação (acervo, catálogo, mangás, busca ou playlists) e o botão **Ver no MyAnimeList**. O cartão pode sair pela Application do AniGUI ou no estilo **Genérico**, sem a marca do app.
- **Configurações**: pasta de destino, organização dos downloads, threads por arquivo, downloads simultâneos, tema (escuro, claro, TWICE e TWICE escuro), Discord Rich Presence (ligado/desligado e cartão AniGUI ou genérico), intervalo do aviso do acervo, player e caminhos.
- **Avisos**: um card no canto do explorador convida a dar uma estrela no repositório, e outro lembra de abrir o acervo no navegador para a conta não ficar inativa.

![Catálogo](docs/catalogo.png)

![Mangás](docs/mangas.png)

![Leitor de mangá](docs/leitor.png)

![Playlist](docs/playlist.png)

## Baixar

Na [release mais recente](https://github.com/SouBryan/anigui-rust/releases/latest):

| Sistema | Arquivo | O que é |
| --- | --- | --- |
| Windows 10/11 x64 | `AniGUI-rust-windows-x64-setup.exe` | instalador (menu iniciar, atalho, desinstalador) |
| Windows 10/11 x64 | `AniGUI-rust-windows-x64.msi` | instalador para quem distribui por GPO/Intune |
| Windows 10/11 x64 | `AniGUI-rust-windows-x64.zip` | portátil, extrair e rodar |
| Windows 11 ARM64 | `AniGUI-rust-windows-arm64-setup.exe` | instalador ARM64; também tem `.zip` e `.msi` com o mesmo sufixo |
| Linux | `AniGUI-rust-linux-x64.AppImage` | portátil, um arquivo só (glibc 2.35 ou mais nova) |
| Debian/Ubuntu/Mint | `AniGUI-rust-linux-x64.deb` | instalado em `/usr/bin`, usa o libmpv da distro |
| Fedora/openSUSE | `AniGUI-rust-linux-x64.rpm` | idem, pacote RPM |
| Linux | `AniGUI-rust-linux-x64.tar.gz` | portátil com libmpv junto |
| Linux arm64 | `AniGUI-rust-linux-arm64.AppImage` | os mesmos quatro pacotes acima, para `arm64` (Raspberry Pi 4/5, servidores ARM, etc.) |
| macOS Intel | `AniGUI-rust-macos-x64.dmg` | arrastar para Applications |
| macOS Apple Silicon | `AniGUI-rust-macos-arm64.dmg` | arrastar para Applications |

Os dois macOS também saem como `.app.tar.gz`, o mesmo app sem a imagem de disco.

Windows, AppImage, tar.gz e macOS já vão com o libmpv embutido. Os pacotes `.deb`/`.rpm` dependem do libmpv da própria distro, que o `apt`/`dnf` instala junto (é o jeito certo de atualizar junto com o sistema).

### Atualizar e desinstalar

O app não se atualiza sozinho: feche, baixe a versão nova e instale por cima.

| Pacote | Atualizar | Desinstalar |
| --- | --- | --- |
| `setup.exe`, `.msi` | rodar o novo (um substitui o outro) | Configurações do Windows > Aplicativos |
| `.zip`, `.tar.gz` | extrair por cima; `AniGUI-dados` é mantida | apagar a pasta |
| AppImage | trocar o arquivo | apagar o arquivo e a `AniGUI-dados` |
| `.deb` | `sudo apt install ./arquivo.deb` | `sudo apt remove anigui` |
| `.rpm` | `sudo dnf install ./arquivo.rpm` | `sudo dnf remove anigui` |
| `.dmg` | arrastar o novo por cima | arrastar para o Lixo |

Desinstalar mantém seus dados, a não ser que você marque a opção no desinstalador do `setup.exe` ou use **Configurações > Apagar meus dados** antes.

No macOS o app não é assinado: se o Gatekeeper reclamar, use **botão direito > Abrir**, ou rode `xattr -dr com.apple.quarantine /Applications/AniGUI.app`. O player embutido dos pacotes macOS exige **macOS 15 ou mais novo** (o libmpv vem dos bottles do Homebrew, compilados para essa versão); no macOS 11 a 14 o app abre normalmente, mas use **mpv** ou **VLC** externo nas configurações.

## Requisitos

- Windows 10/11 x64, macOS 11+ (Intel ou Apple Silicon; player embutido só no 15+) ou Linux x64/arm64 (X11 ou Wayland).
- [Rust](https://rustup.rs) estável. No Windows, toolchain MSVC com Build Tools do Visual Studio ("Desenvolvimento para desktop com C++"); no Linux, `libxkbcommon-dev libwayland-dev libx11-dev libxi-dev libxcursor-dev libxrandr-dev libgl1-mesa-dev libegl1-mesa-dev`; no macOS, Xcode Command Line Tools.
- A [dav1d](https://code.videolan.org/videolan/dav1d) 1.3 ou mais nova, para as páginas AVIF do leitor (abaixo).
- Uma conta no Anitsu.

### dav1d

No Windows, pelo [vcpkg](https://github.com/microsoft/vcpkg), com as variáveis apontando para onde ele instalou:

```powershell
vcpkg install dav1d:x64-windows-static-md pkgconf:x64-windows
$env:PKG_CONFIG = "$env:USERPROFILE\vcpkg\installed\x64-windows\tools\pkgconf\pkgconf.exe"
$env:PKG_CONFIG_PATH = "$env:USERPROFILE\vcpkg\installed\x64-windows-static-md\lib\pkgconfig"
$env:SYSTEM_DEPS_DAV1D_LINK = "static"
```

No Linux e no macOS, instale `meson`, `ninja` e `nasm` e o próprio Cargo baixa e compila a biblioteca:

```sh
export SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always SYSTEM_DEPS_DAV1D_LINK=static
```

## Como compilar

```powershell
git clone https://github.com/SouBryan/anigui-rust
cd anigui-rust
cargo build --release --manifest-path desktopApp/Cargo.toml
```

O executável sai em `desktopApp\target\release\anigui-desktop.exe`. Para rodar direto pelo Cargo:

```powershell
cargo run --manifest-path desktopApp/Cargo.toml
```

### Player embutido

O player precisa do libmpv: no Windows o `libmpv-2.dll` (build LGPL) na mesma pasta do executável, no Linux `libmpv.so.2`/`.1`, no macOS `libmpv.2.dylib` (em desenvolvimento basta `brew install mpv`). Os pacotes da [release](https://github.com/SouBryan/anigui-rust/releases/latest) já trazem a biblioteca (ou dependem do pacote da distro); quem compila do código baixa o dll no [mpv-winbuild](https://github.com/zhongfly/mpv-winbuild) e copia para `desktopApp\target\release\`. O caminho também pode ser forçado pela variável `ANIGUI_LIBMPV`.

Sem a biblioteca o app abre, mas só os players externos funcionam.

### Primeiro uso

Clique em **Entrar com Discord** e autorize a conta que você já usa no Anitsu. A sessão fica guardada cifrada, com a chave no cofre do sistema (Credential Manager no Windows, Keychain no macOS, Secret Service no Linux); para sair, use **Logout** no menu do perfil.

![Player](docs/player.png)

## Controles do leitor de mangá

| Tecla | Ação |
| --- | --- |
| ← / → | página anterior ou próxima (espelhado no RTL; no modo contínuo, rola uma tela) |
| ↑ / ↓ | no modo contínuo, rola uma tela |
| espaço / PgUp / PgDn | página anterior ou próxima |
| Home / End | primeira ou última página |
| + / − / 0 | zoom de 50% a 400% e volta a 100% |
| F | ajusta a página pela largura |
| arrastar | move a página ampliada |
| clique na metade esquerda/direita | página anterior ou próxima |
| Esc | fecha o leitor |
| etiqueta MAL / marca do AniList | abre a série no MyAnimeList, ou no AniList quando ela não tem par no MAL |

Na última página, avançar abre o próximo capítulo da pasta (ou o próximo da lista, quando o capítulo veio de um contêiner `.zip`). O botão do cabeçalho alterna LTR → RTL → WEB, e o progresso de cada capítulo fica salvo. A etiqueta `MAL` leva a série ao MyAnimeList; nas oito séries do catálogo que não têm par no MAL, o mesmo botão mostra a marca do AniList e leva para lá.

## Controles do player

| Tecla | Ação |
| --- | --- |
| Espaço | pausa e retoma |
| ← / → | volta ou avança 10 s |
| ↑ / ↓ | volume: toque muda 5%, segurando muda 10% a cada 0,25 s (mostra a % no balão) |
| F | tela cheia |
| M | mudo |
| Esc | sai da tela cheia |

Na barra: play/pause, próximo, volume (clique muda, o hover abre o controle vertical; o balão mostra a porcentagem), −10 s/+10 s, tempo, menu (áudio, legendas e velocidade) e tela cheia. O volume é salvo por tipo — vídeo e áudio guardam o próprio valor, ambos começando em 70% — então o ajuste de um episódio vale para os próximos. Em tela cheia a barra e o cursor somem depois de 3 s com o mouse parado. Quando o arquivo tem capítulos de abertura ou encerramento, aparece **Pular abertura**/**Pular encerramento** acima da barra — só enquanto o vídeo está dentro do capítulo.

Nas versões portáteis (`.zip`, `.tar.gz` e AppImage) os dados ficam na pasta `AniGUI-dados`, ao lado do programa; na primeira abertura, o que já existia na pasta do sistema é copiado para lá. Ao levar a pasta para outro computador é preciso entrar de novo. Em **Configurações > Apagar meus dados** dá para limpar tudo que o app guardou.

Onde ficam seus dados nas versões instaladas: `%LOCALAPPDATA%\AniGUI` no Windows, `~/Library/Application Support/AniGUI` no macOS e `~/.local/share/AniGUI` no Linux (preferências, favoritos, fila de downloads, playlists, cache dos catálogos e progresso de leitura de mangá). As capas ocupam no máximo 500 MB e o cache do leitor, 2 GB.

## Documentação para desenvolvimento

A documentação de arquitetura, módulos, fluxos, persistência, CI e convenções fica com o mantenedor, fora do repositório. Histórico de versões: [CHANGELOG.md](CHANGELOG.md).

## Licenças e créditos

Este projeto é distribuído sob a [PolyForm Noncommercial License 1.0.0](LICENSE) (permitidos forks, modificações e uso não comercial; **proibida venda ou qualquer exploração comercial**). Fontes, ícones e libmpv estão listados em [THIRD-PARTY.md](THIRD-PARTY.md). Os créditos do app ficam no menu do perfil, em **Sobre**.

Anitsu, Anitsu Cloud e o acervo pertencem aos seus autores. Este projeto não redistribui conteúdo.

Mais capturas: [lista](docs/lista.png), [configurações](docs/configuracoes.png), [sobre](docs/sobre.png).
