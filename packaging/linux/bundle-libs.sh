#!/bin/bash
# Copia o libmpv da distro de build e as dependências dele para o pacote (AppImage e tar.gz).
# Precisa do libmpv instalado (não só baixado: sem as dependências o ldd não as acha) e do patchelf.
# Uso: bundle-libs.sh <pasta lib do pacote>
set -euo pipefail

LIB="$(mkdir -p "$1" && cd "$1" && pwd)"

# Ficam com o sistema de quem usa: glibc e a pilha de vídeo, áudio e fontes, que precisa casar com
# o driver e a configuração da máquina (mesma linha do excludelist do AppImage).
HOST='^(ld-linux.*|lib(c|m|dl|rt|pthread|resolv|gcc_s|stdc\+\+|GL|GLX|GLdispatch|EGL|OpenGL|drm|gbm|vulkan|X11|X11-xcb|xcb|asound|wayland-client|z|expat|fontconfig|freetype|harfbuzz|fribidi|com_err|gpg-error))\.so(\.[0-9]+)*$'

MPV="$(find /usr/lib -name 'libmpv.so.1' | head -1)"
if [ -z "$MPV" ]; then
  echo "erro: libmpv.so.1 não está instalado (apt-get install libmpv1)" >&2
  exit 1
fi
cp -L "$MPV" "$LIB/libmpv.so.1"

# O ldd já devolve a árvore inteira.
ldd "$MPV" | awk '$2 == "=>" && $3 ~ /^\// {print $1, $3}' | while read -r name path; do
  [[ "$name" =~ $HOST ]] || cp -L "$path" "$LIB/$name"
done

# Cada biblioteca acha as vizinhas sozinha. Sem LD_LIBRARY_PATH no wrapper, MPV, VLC e navegador
# abertos pelo app não herdam estas versões.
for file in "$LIB"/*.so*; do
  chmod u+w "$file"
  patchelf --set-rpath '$ORIGIN' "$file"
done

# Tudo que uma biblioteca do pacote pede diretamente tem de estar nele ou na lista do sistema. Sem
# isto o CI passa verde e o player só falha na máquina de quem não tem o mpv. O ldd não serve aqui:
# ele também lista o que as bibliotecas do sistema pedem, e isso vem do sistema mesmo.
broken=0
for file in "$LIB"/*.so*; do
  for name in $(patchelf --print-needed "$file"); do
    [[ "$name" =~ $HOST ]] && continue
    if [ ! -e "$LIB/$name" ]; then
      echo "erro: $(basename "$file") depende de $name, fora do pacote" >&2
      broken=1
    fi
  done
done
[ "$broken" -eq 0 ] || exit 1
echo "ok: $(find "$LIB" -name '*.so*' | wc -l) bibliotecas em $LIB"
