# Third-party notices

Este arquivo está no repositório e acompanha os pacotes: `.zip`, `setup.exe` e `.msi` do Windows,
`.tar.gz`, `.deb`, `.rpm` e AppImage do Linux, e o `.app` do macOS. Ele descreve o que é redistribuído e sob qual licença.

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

- **AppImage** e **`.tar.gz`** levam o `libmpv.so.1` e as dependências do pacote `libmpv1` da
  distro de build (Ubuntu 22.04, build GPL), com as licenças dos pacotes da distro. Ficam de fora a
  glibc e a pilha de vídeo, áudio e fontes, usadas do sistema (`packaging/linux/bundle-libs.sh`).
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

Ícones Lucide (ISC). Os paths usados estão em `desktopApp/src/ui/icons.rs`.

## rar-reader

Leitor de RAR para o leitor de mangá (`.rar`/`.cbr`), em Rust puro, licença **BSD-2-Clause**
(https://github.com/centrevilletech/rar-reader). É um porte dos leitores de RAR do libarchive 3.8.11
(RAR 1.5–4.x e RAR 5), sem código do unRAR/UnRAR.dll. Ele só lê: não é usado para criar arquivos.

## dav1d

Decodificador AV1 usado para as páginas AVIF do leitor de mangá, ligado **estaticamente** ao
executável (https://code.videolan.org/videolan/dav1d), versão **1.5.5** nos pacotes, sob **BSD-2-Clause**:

```
Copyright © 2018-2025, VideoLAN and dav1d authors
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
(INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## Crates Rust

O executável liga **estaticamente** as dependências Rust de `desktopApp/Cargo.lock`: **573 pacotes**
(diretas, transitivas e de build, em todas as plataformas — cada SO compila o subconjunto dele).
Nenhuma delas é distribuída como biblioteca separada, mas as licenças pedem atribuição, e é o que
esta seção faz. Levantado em 27/12/2026 com `cargo metadata`; a receita para regerar está no fim.

| Família de licença | Pacotes |
| --- | --- |
| MIT e/ou Apache-2.0 | 542 |
| Zlib | 23 |
| Unicode-3.0 (ICU4X, `unicode-ident`) | 20 |
| Unlicense (com MIT) | 17 |
| BSD 2 e 3 cláusulas | 8 |
| ISC | 6 |
| BSL-1.0 (Boost) | 3 |
| MPL-2.0 | 1 |
| CC0-1.0, OFL-1.1, CDLA-Permissive-2.0 | 1 cada |

### Dependências diretas

| Crate | Versão | Licença | Para quê |
| --- | --- | --- | --- |
| `aes-gcm` | 0.10.3 | Apache-2.0 OR MIT | cifra da sessão salva (AES-256-GCM) |
| `base64` | 0.22.1 | MIT OR Apache-2.0 | PKCE do login e valor do Cookie |
| `discordipc` | 0.1.2 | MIT OR Apache-2.0 | Rich Presence pelo IPC local do Discord |
| `eframe` | 0.37.0 | MIT OR Apache-2.0 | janela, contexto e ciclo de quadros |
| `egui_glow` | 0.37.0 | MIT OR Apache-2.0 | desenho da interface e do vídeo no OpenGL |
| `image` | 0.25.10 | MIT OR Apache-2.0 | capas e páginas do leitor (png, jpeg, webp, avif, gif, bmp, tiff) |
| `keyring` | 4.2.0 | MIT OR Apache-2.0 | chave da sessão no cofre do sistema |
| `libloading` | 0.8.9 | ISC | carrega o libmpv em runtime |
| `rand` | 0.9.5 | MIT OR Apache-2.0 | nonce da cifra e verificador do PKCE |
| `rar-reader` | 0.1.0 | BSD-2-Clause | leitor de `.rar`/`.cbr` (ver acima) |
| `reqwest` | 0.12.28 | MIT OR Apache-2.0 | HTTP do acervo, do login e das capas |
| `serde` / `serde_json` | 1.0.229 / 1.0.157 | MIT OR Apache-2.0 | estado, configuração e cache em JSON |
| `sha2` | 0.10.9 | MIT OR Apache-2.0 | prefixo SHA-256 do nome de arquivo no cache do leitor |
| `url` | 2.5.9 | MIT OR Apache-2.0 | montagem do redirect do OAuth |
| `webbrowser` | 1.2.7 | MIT OR Apache-2.0 | abrir o navegador no login e no MyAnimeList |
| `winresource` | 0.1.34 | MIT | ícone do `.exe` no build do Windows (só build) |

### O que foge do MIT/Apache e merece atenção

- **`self_cell`** — `Apache-2.0 OR GPL-2.0-only`, escolhido Apache-2.0.
- **`r-efi`** — `MIT OR Apache-2.0 OR LGPL-2.1-or-later`, escolhido MIT/Apache-2.0.
- **`ring`** (TLS) — `Apache-2.0 AND ISC`; **`rustls-webpki`** e **`untrusted`** — ISC.
- **`icu_*`, `zerovec`, `yoke`, `litemap`, `writeable`, `unicode-ident`** — Unicode-3.0 (Unicode
  License, a mesma dos dados de normalização); **`unicode-properties`** — MIT/Apache-2.0 e Unicode-3.0.
- **`zlib-rs`, `foldhash`, `slotmap`** — Zlib; **`adler2`** — 0BSD/MIT/Apache-2.0.
- **`clipboard-win`, `error-code`** — BSL-1.0 (Boost), no Windows.
- **`mp4parse`** — MPL-2.0: lê o contêiner AVIF; usado sem modificações (https://github.com/mozilla/mp4parse-rust).
- **`webpki-roots`** — CDLA-Permissive-2.0 (a lista de CAs só, sem código).
- **`epaint_default_fonts`** — OFL-1.1 e Ubuntu-font-1.0: as fontes padrão do egui, que vêm
  compiladas no binário mesmo sem serem usadas (a interface usa Inter, Bricolage e Karla, acima).
- **`constant_time_eq`** — CC0-1.0/MIT-0/Apache-2.0.

### Como regerar esta lista

```sh
cargo metadata --manifest-path desktopApp/Cargo.toml --format-version 1 > meta.json
python - <<'PY'
import json, collections
m = json.load(open('meta.json', encoding='utf-8'))
pk = [p for p in m['packages'] if p['name'] != 'anigui-desktop']
print(len(pk), 'pacotes')
for lic, n in collections.Counter(p.get('license') or 'SEM' for p in pk).most_common():
    print(n, lic)
PY
```

`cargo license --manifest-path desktopApp/Cargo.toml` (do `cargo-license`) dá a mesma informação em
tabela, se estiver instalado. O texto integral das licenças está nos fontes de cada crate, que o
próprio `cargo` guarda em `~/.cargo/registry/src`; nenhum deles é modificado.

## Marcas

Anitsu, Anitsu Cloud e o acervo pertencem aos seus autores. Este projeto não é oficial e não
redistribui conteúdo do acervo.

Os botões do leitor levam à ficha da obra no **MyAnimeList** (texto `MAL`) ou no **AniList** (a marca
do AniList). A marca do AniList é o SVG oficial de https://anilist.co/img/icons/icon.svg, com os dois
paths copiados sem alteração em `desktopApp/src/ui/icons.rs`; as marcas são usadas só para identificar o
destino do link e continuam dos seus donos. O AniGUI não é afiliado a nenhum dos dois sites.
