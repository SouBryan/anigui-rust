#!/bin/bash
# Roda dentro de um container limpo, sem mpv. Uso: linux.sh <arch>
set -euo pipefail
cd /w
. /etc/os-release
if [ "$ID" = fedora ]; then
  dnf install -y -q python3 mesa-libGL mesa-libEGL mesa-libgbm libdrm libX11 libX11-xcb libxcb alsa-lib \
    fontconfig freetype harfbuzz fribidi expat zlib-ng-compat libwayland-client vulkan-loader
else
  apt-get update -qq
  asound=libasound2; [ "$VERSION_ID" = 24.04 ] && asound=libasound2t64
  DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends python3 libgl1 libegl1 \
    libgbm1 libdrm2 libx11-6 libx11-xcb1 libxcb1 $asound libfontconfig1 libfreetype6 libharfbuzz0b \
    libfribidi0 libexpat1 zlib1g libvulkan1 libwayland-client0 \
    xvfb xauth libgl1-mesa-dri libxkbcommon0 libxkbcommon-x11-0 libxcursor1 libxrandr2 libxi6 >/dev/null
fi

mkdir -p /tmp/tar /tmp/ai
tar -xzf "AniGUI-rust-linux-$1.tar.gz" -C /tmp/tar
echo "== tar.gz"; python3 packaging/tests/mpv.py /tmp/tar/aniGUI/lib/libmpv.so.1
cp "AniGUI-rust-linux-$1.AppImage" /tmp/ai/AniGUI.AppImage
(cd /tmp/ai && ./AniGUI.AppImage --appimage-extract >/dev/null)
echo "== AppImage"; python3 packaging/tests/mpv.py /tmp/ai/squashfs-root/usr/lib/libmpv.so.1

if [ "$ID" = ubuntu ]; then
  echo "== dados ao lado do programa"
  xvfb-run -a /tmp/tar/aniGUI/anigui --demo --smoke
  test -d /tmp/tar/aniGUI/AniGUI-dados
  APPIMAGE_EXTRACT_AND_RUN=1 xvfb-run -a /tmp/ai/AniGUI.AppImage --demo --smoke
  test -d /tmp/ai/AniGUI-dados
  echo "OK: tar.gz e AppImage portáteis"
fi

if [ "$ID" = fedora ]; then
  echo "== rpm"
  dnf install -y -q "./AniGUI-rust-linux-$1.rpm"
  rpm -q mpv-libs
  python3 packaging/tests/mpv.py /usr/lib64/libmpv.so.2
elif [ "$VERSION_ID" = 24.04 ]; then
  echo "== deb"
  DEBIAN_FRONTEND=noninteractive apt-get install -y -qq "./AniGUI-rust-linux-$1.deb" >/dev/null
  dpkg -s libmpv2 | grep -q '^Status: install ok'
  test ! -e /usr/lib/anigui/portable.txt
  echo "OK: deb instalou o libmpv2"
fi
