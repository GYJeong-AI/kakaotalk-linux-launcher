#!/usr/bin/env python3
"""Collect license notices for exactly the packages resolved in Cargo.lock."""
import json
from pathlib import Path
import subprocess
import sys

metadata = json.loads(subprocess.check_output([
    'cargo', 'metadata', '--offline', '--locked', '--format-version', '1',
]))
entries = {}
for p in metadata['packages']:
    if p['id'] in metadata['workspace_members']:
        continue
    if 'MIT' not in p['license']:
        raise SystemExit("need license review for "+p['name'])
    base = Path(p['manifest_path']).parent
    notices = [base/('LICENSE-MIT' if (base/'LICENSE-MIT').is_file() else 'LICENSE')]
    if 'Unicode-3.0' in p['license']:
        notices.append(base/'LICENSE-UNICODE')
    for notice in notices:
        entries.setdefault(notice.read_text(encoding="utf-8").strip(),[]).append(p["name"]+" "+p["version"])
with Path(sys.argv[1]).open('w',encoding='utf-8') as out:
    for text, packages in entries.items():
        print("Packages", ", ".join(sorted(packages)),file=out)
        print(text, file=out, end="\n\n")

