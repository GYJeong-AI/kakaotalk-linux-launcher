#!/usr/bin/env bash
set -euo pipefail
test "$#" = 5 || { echo "usage: build_fonts.sh Twemoji.Mozilla.ttf emoji-test.txt twemoji-17.0.3.tar.gz emoji-variation-sequences.txt NotoEmoji.ttf" >&2; exit 2; }
root=$(cd "$(dirname "$0")/.." && pwd -P)
work="$root/build/fonts"
mkdir -p "$work"
export PYTHONDONTWRITEBYTECODE=1 PYTHONHASHSEED=0 TZ=UTC
py=${PYTHON:-python3}
"$py" "$root/tools/build_symbols.py" "$5" "$4" --out "$work/KTNSymbols.ttf"
"$py" "$root/tools/build_compat.py" "$1" "$2" "$3" --out "$work"
for f in KTNSymbols.ttf KTNColor.ttf; do
    cmp "$work/$f" "$root/assets/$f"
done
