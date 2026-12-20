#!/usr/bin/env bash
# Reproducible local package. No host package installation, hooks, or MIME defaults.
set -euo pipefail
export TZ=UTC LC_ALL=C SOURCE_DATE_EPOCH=1797033600
umask 022
repo=$(cd "$(dirname "$0")/.." && pwd -P)
cd "$repo"
test "$(id -u)" != 0
test "$(dpkg --print-architecture)" = amd64
test "$#" = 1 || { echo "usage: tools/package.sh /path/to/wine_12.0~rc2~resolute.orig.tar.gz" >&2; exit 2; }
wine_source=$(realpath "$1")
test "$(sha256sum < "$wine_source" | cut -d' ' -f1)" = 70b355ada28e99d953ad66ba0f98ea229d24c7f225c7335e6110da8878b491c5
desktop-file-validate packaging/kakaotalk-linux-launcher.desktop
(cd build/wine && sha256sum --check ../../wine-patches/modules.sha256)
export CARGO_HOME=$(realpath "${CARGO_HOME:-$HOME/.cargo}")
export CARGO_TARGET_DIR=$(realpath -m "${CARGO_TARGET_DIR:-$repo/target}")
export RUSTFLAGS="--remap-path-prefix=$repo=/src/kakaotalk-linux-launcher --remap-path-prefix=$(realpath "$CARGO_HOME")=/src/cargo"
cargo build --release --offline --locked --features tuned
bin="$CARGO_TARGET_DIR/release/kakaotalk-linux-launcher"
test -x "$bin"
mkdir -p dist
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
python3 tools/notices.py "$stage/notices.txt"
cmp licenses/Rust-dependencies.txt "$stage/notices.txt"
mkdir -p "$stage/src/kakaotalk-linux-launcher"
python3 -IB tools/bundle.py "$stage/src/kakaotalk-linux-launcher"
inputs="$stage/src/kakaotalk-linux-launcher"
pkg="$stage/root"
doc="$pkg/usr/share/kakaotalk-linux-launcher"
src="$doc/source"
mkdir -p "$pkg/DEBIAN" "$doc/licenses" "$src"/{wine-patches,tools}
install -Dm755 "$bin" "$pkg/usr/bin/kakaotalk-linux-launcher"
install -Dm644 packaging/kakaotalk-linux-launcher.desktop "$pkg/usr/share/applications/kakaotalk-linux-launcher.desktop"
install -Dm644 packaging/kakaotalk-linux-launcher.svg "$pkg/usr/share/icons/hicolor/scalable/apps/kakaotalk-linux-launcher.svg"
install -m644 "$inputs"/licenses/{*.txt,*.md} "$doc/licenses"
install -Dm644 "$inputs/licenses/NOTICE.md" "$pkg/usr/share/doc/kakaotalk-linux-launcher/copyright"
install -m644 "$inputs"/wine-patches/*.patch "$inputs/wine-patches/modules.sha256" "$src/wine-patches"
install -m755 tools/build_wine.sh "$src/tools/"
install -m644 "$wine_source" "$src/wine_12.0~rc2~resolute.orig.tar.gz"
install -m644 packaging/USAGE.md "$doc/"
(cd "$stage/src" && tar --sort=name --mtime="@$SOURCE_DATE_EPOCH" --owner=0 --group=0 --numeric-owner -cf - kakaotalk-linux-launcher | gzip -n > "$src/kakaotalk-linux-launcher-source.tar.gz")
deps="$(cat packaging/wine-depends), $(cat packaging/extra-depends)"
v=$("$bin" --version | cut -d' ' -f2)
file="kakaotalk-linux-launcher_${v}-1_amd64.deb"
du_kib=$(du -sk --apparent-size "$pkg/usr"|cut -f1)
cat > "$pkg/DEBIAN/control" <<EOF
Package: kakaotalk-linux-launcher
Version: $v-1
Architecture: amd64
Section: net
Priority: optional
Maintainer: KakaoTalk Linux Launcher contributors <noreply@example.invalid>
Installed-Size: $du_kib
Depends: $deps
Recommends: ibus-hangul, xwayland
Description: Unofficial dedicated Ubuntu launcher for the Windows KakaoTalk client
 Creates isolated Wine profiles on request. Verifies the selected official
 installer and pins the tested runtime. No Kakao installer is included.
 For Ubuntu 26.04 and experimental Ubuntu 24.04 on amd64.
EOF
(cd "$pkg" && find usr -type f -print0 | sort -z | xargs -0 md5sum > DEBIAN/md5sums)
python3 -IB tools/audit_package.py --binary-only "$bin"
find "$pkg" -exec touch --date="@$SOURCE_DATE_EPOCH" {} +
dpkg-deb --root-owner-group -Zxz -z2 --threads-max=2 --build "$pkg" "$stage/$file"
(cd "$stage" && sha256sum "$file" > "$file.sha256")
python3 -IB tools/audit_package.py "$stage/$file" "$bin"
# Publish only an audited candidate. A failed rebuild should leave the last
# verified pair in place, even if the destination filesystem is nearly full.
test ! -L dist
publish=$(mktemp -d -- "$repo/dist/.candidate.XXXXXXXX")
trap 'rm -rf -- "$stage" "$publish"' EXIT
install -m644 "$stage/$file" "$stage/$file.sha256" "$publish/"
(cd "$publish" && sha256sum --check "$file.sha256")
mv -fT -- "$publish/$file" "dist/$file"
mv -fT -- "$publish/$file.sha256" "dist/$file.sha256"
(cd dist && sha256sum --check "$file.sha256")

