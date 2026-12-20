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
# Optional open artwork build. The bundled Milk Pudding fonts remain intact.
cd "$work"
sha256sum -c - <<'HASHES'
316a5cce64ff48d73b55a574e2d3831f4d5660a3eea55dd970584d50f7d58889  KTNColor.ttf
adc58355f1b3929903d765128cbeb55ea6fafc6d3df0ed6097739f5b1180a2c7  KTNSymbols.ttf
HASHES
