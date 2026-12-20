#!/usr/bin/env bash
# Build the Unix and PE Wine modules for one exact Ubuntu/WineHQ ABI.
# Use a fresh extraction and keep the source .tar.gz beside the local package.
set -euo pipefail
umask 022
repo=$(cd "$(dirname "$0")/.." && pwd)
if (( $# != 2 )); then
  echo "usage: $0 wine_12.0~rc2~resolute.orig.tar.gz wine-devel_12.0~rc2~resolute-1_amd64.deb" >&2
  exit 2
fi
src=$(realpath "$1")
deb=$(realpath "$2")
checkhash() {
  test "$(sha256sum < "$2" | cut -d' ' -f1)" = "$1" || { echo "SHA-256 mismatch for $(basename "$2")" >&2; exit 1; }
}
checkhash 70b355ada28e99d953ad66ba0f98ea229d24c7f225c7335e6110da8878b491c5 "$src"
checkhash 597a56c7dad7d83808efbf7f03ef2a4233efdf83d8439f0bddb0d33041fd1cd6 "$deb"
test "$(uname -m)" = x86_64
test "$(id -u)" != 0
out="$repo/build/wine"
mkdir -p "$out"
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
cd "$temp"
export LC_ALL=C TZ=UTC SOURCE_DATE_EPOCH=1797033600
mkdir wine-source wine-build
tar -xzf "$src" -C wine-source --strip-components=1
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d wine-source < "$repo/wine-patches/0001-qt-hangul-x11.patch"
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d wine-source < "$repo/wine-patches/0002-standalone-tray.patch"
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d wine-source < "$repo/wine-patches/0003-qt-interactive-resize.patch"
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d wine-source < "$repo/wine-patches/0004-tray-popup.patch"
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d wine-source < "$repo/wine-patches/0005-qt-dispatch.patch"
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d wine-source < "$repo/wine-patches/0006-qt-press-anchor.patch"
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d wine-source < "$repo/wine-patches/0007-qt-hangul-focus.patch"
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d wine-source < "$repo/wine-patches/0008-dwrite-colr.patch"
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d wine-source < "$repo/wine-patches/0009-qt-timer.patch"
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d wine-source < "$repo/wine-patches/0010-qt-coarse.patch"
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d wine-source < "$repo/wine-patches/0011-qt-surface.patch"
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d wine-source < "$repo/wine-patches/0012-qt-pacing.patch"
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d wine-source < "$repo/wine-patches/0013-qt-ime-order.patch"
# Link against the exact loader ABI. No install or maintainer script runs.
dpkg-deb --fsys-tarfile "$deb" | tar -xf - ./opt/wine-devel/lib/wine/x86_64-unix/ntdll.so
ntdll="$temp/opt/wine-devel/lib/wine/x86_64-unix/ntdll.so"
checkhash 087b083e1dc479d98e85547fc0a04697d5c6fc01331f34cc0161e521e4dda678 "$ntdll"
export CFLAGS="-O2 -g0 -fno-ident -ffile-prefix-map=$temp/wine-build=. -ffile-prefix-map=$temp/wine-source=wine -ffile-prefix-map=$temp=."
export LDFLAGS="${KTN_LINK_FLAGS:-} -Wl,--build-id=sha1"
cd wine-build
../wine-source/configure --prefix=/opt/wine-devel --libdir=/opt/wine-devel/lib --disable-tests --enable-win64 --without-mingw
for name in FONTCONFIG FREETYPE X11 XRENDER XI XFIXES XCOMPOSITE XRANDR XCURSOR XKBREGISTRY; do
  grep -q "^#define SONAME_LIB$name " include/config.h || { echo "missing build support for $name" >&2; exit 1; }
done
mkdir -p dlls/ntdll
ln -s "$ntdll" dlls/ntdll/ntdll.so
make -j4 -o dlls/ntdll/ntdll.so dlls/win32u/win32u.so
make -j4 -o dlls/ntdll/ntdll.so -o dlls/win32u/win32u.so dlls/winex11.drv/winex11.so server/wineserver
strip --strip-unneeded -o wineserver server/wineserver
strip --strip-unneeded -o win32u.so dlls/win32u/win32u.so
strip --strip-unneeded -o winex11.so dlls/winex11.drv/winex11.so
# Preserve ktn13 for existing profiles. Only the separate popup builds get 0014.
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d ../wine-source < "$repo/wine-patches/0014-qt-popup-alpha.patch"
make -j4 -o dlls/ntdll/ntdll.so -o dlls/win32u/win32u.so dlls/winex11.drv/winex11.so
strip --strip-unneeded -o winex11-popup.so dlls/winex11.drv/winex11.so
# Apply 0015 on top of 0014 in a distinct test artifact.
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d ../wine-source < "$repo/wine-patches/0015-qt-popup-present.patch"
make -j4 -o dlls/ntdll/ntdll.so -o dlls/win32u/win32u.so dlls/winex11.drv/winex11.so
strip --strip-unneeded -o winex11-present.so dlls/winex11.drv/winex11.so
# 0017 and 0016 are siblings, both based on 0015.
patch --batch --fuzz=0 -p1 -d ../wine-source < "$repo/wine-patches/0017-qt-return.patch"
make -j4 -o dlls/ntdll/ntdll.so -o dlls/win32u/win32u.so dlls/winex11.drv/winex11.so
strip --strip-unneeded -o winex11-return.so dlls/winex11.drv/winex11.so
patch --batch --fuzz=0 -p1 -d ../wine-source < "$repo/wine-patches/0018-classic-tray.patch"
make -j4 -o dlls/ntdll/ntdll.so -o dlls/win32u/win32u.so dlls/winex11.drv/winex11.so
strip --strip-unneeded -o winex11-classic.so dlls/winex11.drv/winex11.so
patch --batch --fuzz=0 -R -p1 -d ../wine-source < "$repo/wine-patches/0018-classic-tray.patch"
patch --batch --fuzz=0 -R -p1 -d ../wine-source < "$repo/wine-patches/0017-qt-return.patch"
# Optional button-menu EWMH hints. No change to 0015, which has a distinct pin.
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d ../wine-source < "$repo/wine-patches/0016-qt-dropdown.patch"
make -j4 -o dlls/ntdll/ntdll.so -o dlls/win32u/win32u.so dlls/winex11.drv/winex11.so
strip --strip-unneeded -o winex11-dropdown.so dlls/winex11.drv/winex11.so
# Keep the PE build separate from the Unix ABI build. No system-wide
# alternatives changes, no link timestamp, no recycled build directories.
(
  mkdir "$temp/wine-pe" "$temp/tools"
  ln -s "$(command -v x86_64-w64-mingw32-gcc-posix)" "$temp/tools/x86_64-w64-mingw32-gcc"
  export PATH="$temp/tools:$PATH" x86_64_CC=x86_64-w64-mingw32-gcc
  export CFLAGS="-O2 -g0 -fno-ident -ffile-prefix-map=$temp/wine-pe=. -ffile-prefix-map=$temp/wine-source=wine -ffile-prefix-map=$temp=."
  export CROSSCFLAGS="$CFLAGS" CROSSLDFLAGS="-Wl,--no-insert-timestamp"
  cd "$temp/wine-pe"
  ../wine-source/configure --prefix=/opt/wine-devel --libdir=/opt/wine-devel/lib --disable-tests --enable-archs=x86_64
  pe=dlls/imm32/x86_64-windows/imm32.dll
  text=dlls/dwrite/x86_64-windows/dwrite.dll
  make -j4 "$pe" "$text"
  x86_64-w64-mingw32-strip --strip-unneeded -o "$temp/wine-build/imm32.dll" "$pe"
  x86_64-w64-mingw32-strip --strip-unneeded -o "$temp/wine-build/dwrite.dll" "$text"
)
sha256sum win32u.so winex11.so winex11-popup.so winex11-present.so winex11-dropdown.so winex11-return.so winex11-classic.so imm32.dll dwrite.dll wineserver
sha256sum -c "$repo/wine-patches/modules.sha256"
install -m 0644 win32u.so winex11.so winex11-popup.so winex11-present.so winex11-dropdown.so winex11-return.so winex11-classic.so imm32.dll dwrite.dll wineserver "$out"
cp include/config.h "$out/config.h"

