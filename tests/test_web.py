"""Offline GIO handoff. A private MIME database and no display, D-Bus or Wine."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

binary = Path(sys.argv[1]).resolve(strict=True)
assert binary.name == "kakaotalk-linux-launcher"
with tempfile.TemporaryDirectory(prefix="ktn-web-") as folder:
    home = Path(folder)
    apps = home / "data/applications"
    apps.mkdir(parents=True)
    settings = home / "config/kakaotalk-linux-launcher"
    settings.mkdir(parents=True, mode=0o700)
    cfg = settings / "browser.json"
    result = home / "result"
    env = dict(HOME=folder, XDG_CONFIG_HOME=str(settings.parent),
               XDG_DATA_HOME=str(apps.parent), XDG_DATA_DIRS=str(apps.parent),
               XDG_CONFIG_DIRS=str(settings.parent), XDG_RUNTIME_DIR=folder,
               GIO_USE_VFS="local", PATH="/usr/bin:/bin", LANG="C.UTF-8")
    stub = home / "browser"
    stub.write_text('#!/bin/sh\n[ "$#" = 2 ] && printf "%s\\n%s" "$1" "$2" > "$HOME/result"\n')
    stub.chmod(0o700)
    for app in ("first", "second", "other"):
        category = "Utility" if app == "other" else "WebBrowser"
        (apps / (app + ".desktop")).write_text(
            f"[Desktop Entry]\nType=Application\nName={app}\nExec=\"{stub}\" {app} %u\n"
            f"Categories=Network;{category};\nMimeType=x-scheme-handler/https;x-scheme-handler/http;\n")
    subprocess.run(["update-desktop-database", apps], check=True, env=env)
    url = "https://example.invalid/한글?q=1%26two&x=$(false)#end"

    def run(default, choice, expected):
        (settings.parent / "mimeapps.list").write_text(
            f"[Default Applications]\nx-scheme-handler/https={default}.desktop\n")
        cfg.write_text(json.dumps(choice))
        cfg.chmod(0o600)
        result.unlink(missing_ok=True)
        p = subprocess.run([binary, "--web-stdin"], env=env, input=url, text=True,
                           capture_output=True, timeout=8)
        assert url not in p.stdout + p.stderr
        if expected:
            assert p.returncode == 0, p.stderr
            for _ in range(150):
                if result.exists() and result.read_text() == expected + "\n" + url:
                    break
                time.sleep(0.01)
            else:
                raise AssertionError("mock browser did not receive one intact URL")
        else:
            # A missing, non-browser or Ask choice requires the absent UI.
            assert p.returncode != 0 and not result.exists()
        assert json.loads(cfg.read_text()) == choice

    run("first", "System", "first")
    run("second", "System", "second")
    run("second", {"Fixed": "first.desktop"}, "first")
    run("other", "System", None)
    run("first", {"Fixed": "other.desktop"}, None)
    run("first", "Ask", None)
    (apps / "second.desktop").unlink()
    run("first", {"Fixed": "second.desktop"}, None)
    print("PASS 7 offline web cases")
