#!/usr/bin/env bash
# Linux desktop bootstrap for the v1.0.0 GitHub release. Run as the desktop user.
set -euo pipefail
export PATH=/usr/bin:/bin
fail() { echo "$*" >&2; exit 1; }
(( EUID != 0 )) || fail "sudo 없이 일반 사용자로 실행하세요."
[[ -n ${DISPLAY:-} ]] || fail "Ubuntu 데스크톱에서 X11 또는 XWayland를 활성화하고 실행하세요."
[[ $(dpkg --print-architecture) == amd64 ]] || fail "amd64 CPU가 필요합니다."
. /etc/os-release
case "$ID/$VERSION_ID/${VERSION_CODENAME:-}" in
    ubuntu/24.04/noble|ubuntu/26.04/resolute) ;;
    *) fail "Ubuntu 24.04 또는 26.04에서 실행하세요." ;;
esac
pkg=kakaotalk-linux-launcher
version=1.0.0-1
file="${pkg}_${version}_amd64.deb"
url=https://github.com/GYJeong-AI/kakaotalk-linux-launcher/releases/download/v1.0.0
installed=$(dpkg-query -W -f='${db:Status-Status} ${Version}' "$pkg" 2>/dev/null || true)
if [[ $installed == installed\ * ]] && dpkg --compare-versions "${installed#installed }" gt "$version"; then
    fail "이미 최신 버전이 설치되어 있습니다. 앱 메뉴에서 실행하세요."
fi
umask 077
work=$(mktemp -d /tmp/kakaotalk-install.XXXXXXXX)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
fetch() {
    if command -v curl >/dev/null; then
        curl -q --fail --show-error --location --proto '=https' --max-filesize "$2" --connect-timeout 20 --max-time 600 --retry 2 --output "$1" "$url/$1"
    else
        wget --no-config --https-only --timeout=60 --tries=2 -O "$1" "$url/$1"
    fi
    [[ -s $1 && $(stat -c %s "$1") -le $2 ]] || fail "다운로드 크기 오류"
}
echo "리눅스 카카오톡 런처 1.0.0 · 패키지를 확인합니다."
fetch SHA256SUMS 4096
expected=$(awk -v n="$file" 'NF==2 && $2==n {print $1}' SHA256SUMS)
[[ $expected =~ ^[a-f0-9]{64}$ ]] || fail "검증할 체크섬이 없습니다."
fetch "$file" 120000000
printf '%s  %s\n' "$expected" "$file" | sha256sum --check --strict -
[[ $(dpkg-deb -f "$file" Package) == "$pkg" && $(dpkg-deb -f "$file" Version) == "$version" && $(dpkg-deb -f "$file" Architecture) == amd64 ]] || fail "배포 정보가 일치하지 않습니다."
extras=()
if ! locale -a | grep -ix 'ko_KR.utf8' >/dev/null; then
    extras+=(language-pack-ko)
fi
chmod 0711 "$work"
chmod 0644 "$file"
sudo apt-get --no-remove install -y "./$file" "${extras[@]}"
[[ $(dpkg-query -W -f='${db:Status-Status} ${Version}' "$pkg") == "installed $version" ]] || fail "패키지 설치를 확인할 수 없습니다."
cd "$HOME"
echo "공식 Windows용 카카오톡과 전용 Wine을 준비합니다. 설치 안내가 나오면 확인하세요."
/usr/bin/kakaotalk-linux-launcher setup
