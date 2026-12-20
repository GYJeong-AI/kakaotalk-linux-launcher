"""Check all local Wine modules before the release binary embeds them. No network."""
import hashlib
from pathlib import Path
import sys

root = Path(__file__).resolve().parents[1]
remaining = {"winex11-classic.so", "winex11-return.so", "winex11-dropdown.so", "winex11-present.so", "winex11-popup.so", "winex11.so", "win32u.so", "imm32.dll", "dwrite.dll", "wineserver"}
for entry in (root/"wine-patches/modules.sha256").read_text().splitlines():
    want, file = entry.split()
    if file not in remaining:
        sys.exit("unexpected module")
    remaining.remove(file)
    source = root/"build"/"wine"/file
    if not source.is_file() or hashlib.sha256(source.read_bytes()).hexdigest() != want:
        sys.exit("Build the pinned Wine modules first: tools/build_wine.sh")
    print(file, want)
if remaining:
    sys.exit("incomplete Wine module list")

