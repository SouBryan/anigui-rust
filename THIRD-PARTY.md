# Third-party notices

Este arquivo acompanha os pacotes: ele vai dentro do `.zip` portátil do Windows, do `.tar.gz` do
Linux e do repositório. Ele descreve o que é redistribuído e sob qual licença.

## libmpv — Windows (LGPL)

O player embutido do Windows usa **libmpv** de um build **LGPL**:

- Origem: https://github.com/zhongfly/mpv-winbuild
- Release usado: o **mais recente** do repositório (`releases/latest`), que só guarda os últimos
  builds do dia
- Asset: `mpv-dev-lgpl-x86_64-<data>-git-<commit>.7z` no x64 e `mpv-dev-lgpl-aarch64-...` no ARM64
- Licença do libmpv: LGPL-2.1-or-later (build `-Dgpl=false`)

O pipeline não fixa data nem hash de arquivo: ele pega a release `latest`, escolhe o asset da
arquitetura e confere o SHA-256 baixado contra o `digest` que o próprio GitHub informa no asset
(`.github/workflows/release.yml`), falhando o job se não bater. O nome exato do build que acompanha
uma release aparece no log do job **libmpv (LGPL)** daquela release. O `libmpv-2.dll` é distribuído
junto do executável, sem modificações.

## libmpv — macOS (Homebrew, GPL)

O `.app` do macOS leva o libmpv do **Homebrew** (formula `mpv`, 0.42.0) junto com toda a árvore de
dependências em `Contents/Frameworks` (ffmpeg, libass, libplacebo, harfbuzz, freetype, fontconfig,
glib, rubberband, zimg, entre outras — 50 dylibs no arm64 e 48 no x64):

- Origem: https://github.com/Homebrew/homebrew-core (formula `mpv`) e https://mpv.io
- Licença da formula: `GPL-2.0-or-later AND LGPL-2.1-or-later` (o build do Homebrew habilita GPL)
- Cada dependência mantém a própria licença (ffmpeg, libass, harfbuzz, freetype, glib etc.)
- Binários inalterados; fontes em https://github.com/mpv-player/mpv, https://ffmpeg.org e nos
  respectivos projetos

No **arm64** a biblioteca vem de `brew install mpv` no runner. No **Intel** o Homebrew parou de
publicar bottles x86_64 de `mpv`, `ffmpeg` e `openssl`, então o pipeline reaproveita os
`Contents/Frameworks` do `.app` Intel da release **0.6.12** e só os copia já remapeados: mesmo
libmpv do Homebrew, sem recompilar a árvore. Trocar essa origem significa trocar a versão do libmpv
x64 junto.

O player embutido desses pacotes exige **macOS 15 ou mais novo**, porque os bottles do Homebrew são
compilados com `minos 15.0`. No macOS 11–14 o app abre normalmente, mas use MPV ou VLC externo.

## libmpv — Linux

- **AppImage** e **`.tar.gz`** levam o `libmpv.so` e as dependências do pacote `libmpv1`/`libmpv2` da
  distro de build (Ubuntu 22.04), com as licenças do próprio pacote da distro.
- **`.deb`** e **`.rpm`** não embutem a biblioteca: declaram dependência do libmpv da distro
  (`libmpv2 | libmpv1`), que é atualizado junto com o sistema.

## Inter

Fonte Inter, pesos 400/500/600/700, sob SIL Open Font License 1.1. Licença em
`desktopApp/assets/fonts/OFL.txt`.

## Bricolage Grotesque

Fonte Bricolage Grotesque, peso 800, sob SIL Open Font License 1.1. Licença nos metadados de
`desktopApp/assets/fonts/BricolageGrotesque-800.ttf`.

## Karla

Fonte Karla, pesos 400/500/700, sob SIL Open Font License 1.1. Licença nos metadados de
`desktopApp/assets/fonts/Karla-400.ttf`, `desktopApp/assets/fonts/Karla-500.ttf` e
`desktopApp/assets/fonts/Karla-700.ttf`.

## Lucide

Ícones Lucide (ISC). Os paths usados estão em `desktopApp/src/icons.rs`.

## rar-reader

Leitor de RAR para o leitor de mangá (`.rar`/`.cbr`), em Rust puro, licença **BSD-2-Clause**
(https://github.com/centrevilletech/rar-reader). É um porte dos leitores de RAR do libarchive 3.8.11
(RAR 1.5–4.x e RAR 5), sem código do unRAR/UnRAR.dll. Ele só lê: não é usado para criar arquivos.

## Marcas

Anitsu, Anitsu Cloud e o acervo pertencem aos seus autores. Este projeto não é oficial e não
redistribui conteúdo do acervo.
