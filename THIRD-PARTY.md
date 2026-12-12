# Third-party notices

Este arquivo acompanha os pacotes: ele vai dentro do `.zip` portátil do Windows, do `.tar.gz` do
Linux e do repositório. Ele descreve o que é redistribuído e sob qual licença.

## libmpv — Windows (LGPL)

O player embutido do Windows usa **libmpv** de um build **LGPL**:

- Origem: https://github.com/zhongfly/mpv-winbuild
- Release usado: `2026-11-22-c2a42f414f`
- x64: `mpv-dev-lgpl-x86_64-20261122-git-c2a42f414f.7z`
  - SHA-256: `47540E48AF9918F044688CB178D9E89D348F4C11868AD67BCED3BC074ABFF8A9`
- ARM64: `mpv-dev-lgpl-aarch64-20261122-git-c2a42f414f.7z`
  - SHA-256: `F57735BB1FE2E2F770803FD1C09015638D787765C3863967A2212039F9ED8ECB`
- Licença do libmpv: LGPL-2.1-or-later (build `-Dgpl=false`)

As versões e hashes acima são os pinos do pipeline (`.github/workflows/release.yml`), que confere o
SHA-256 do arquivo baixado antes de empacotar. O `libmpv-2.dll` é distribuído junto do executável,
sem modificações.

## libmpv — macOS (Homebrew, GPL)

O `.app` do macOS leva o libmpv do **Homebrew** (formula `mpv`, 0.42.0) junto com toda a árvore de
dependências em `Contents/Frameworks` (ffmpeg, libass, libplacebo, harfbuzz, freetype, fontconfig,
glib, rubberband, zimg, entre outras — 50 dylibs no arm64 e 48 no x64):

- Origem: https://github.com/Homebrew/homebrew-core (formula `mpv`) e https://mpv.io
- Licença da formula: `GPL-2.0-or-later AND LGPL-2.1-or-later` (o build do Homebrew habilita GPL)
- Cada dependência mantém a própria licença (ffmpeg, libass, harfbuzz, freetype, glib etc.)
- Binários inalterados; fontes em https://github.com/mpv-player/mpv, https://ffmpeg.org e nos
  respectivos projetos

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

## Fontes da Galeria TWICE

Bricolage Grotesque 800 e Karla 400, 500 e 700 são instâncias estáticas das fontes variáveis do Google Fonts.

Copyright 2022 The Bricolage Grotesque Project Authors (https://github.com/ateliertriay/bricolage)

Copyright 2019 The Karla Project Authors (https://github.com/googlefonts/karla)

A licença abaixo se aplica às duas famílias.

```text
This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
https://scripts.sil.org/OFL


-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded,
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.
```

## Lucide

Ícones Lucide (ISC). Os paths usados estão em `desktopApp/src/icons.rs`.

## rar-reader

Leitor de RAR para o leitor de mangá (`.rar`/`.cbr`), em Rust puro, licença **BSD-2-Clause**
(https://github.com/centrevilletech/rar-reader). É um porte dos leitores de RAR do libarchive 3.8.11
(RAR 1.5–4.x e RAR 5), sem código do unRAR/UnRAR.dll. Ele só lê: não é usado para criar arquivos.

## Marcas

Anitsu, Anitsu Cloud e o acervo pertencem aos seus autores. Este projeto não é oficial e não
redistribui conteúdo do acervo.
