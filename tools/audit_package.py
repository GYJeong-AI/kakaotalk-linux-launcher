"""Verify a local candidate against the complete build inputs without executing it."""
import argparse
import hashlib
import io
from pathlib import Path
import re
import subprocess
import tarfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
DOC = "usr/share/kakaotalk-linux-launcher"
SRC = DOC + "/source"
WINE = "wine_12.0~rc2~resolute.orig.tar.gz"
WINE_HASH = "70b355ada28e99d953ad66ba0f98ea229d24c7f225c7335e6110da8878b491c5"
BINARY = "usr/bin/kakaotalk-linux-launcher"
SOURCE_SUFFIXES = frozenset({".rs", ".c", ".sh", ".py", ".js", ".md", ".txt", ".svg",
                              ".toml", ".lock", ".ttf", ".conf", ".json", ".patch", ".sha256",
                              ".desktop", ".qml"})
# Explicit paths. A new file in tests/, licenses/ or tools/ never opts itself in.
INVENTORY = "tools/source-files.txt"
INVENTORY_SHA256 = "ebe57699523cc1ab07b834a86ab00e27bc61d6cae9ee8e822f9f07442c9ca70b"
FORBIDDEN = re.compile(rb"/home/[a-zA-Z0-9._-]+/|[.]kakaotalk-next-lab|BEGIN [A-Z ]*PRIVATE KEY")

def require(ok, detail):
    if not ok:
        raise ValueError(detail)

def source_files():
    manifest = ROOT / INVENTORY
    require(manifest.is_file() and manifest.resolve() == manifest, "unsafe file inventory")
    data = manifest.read_bytes()
    require(hashlib.sha256(data).hexdigest() == INVENTORY_SHA256, "unreviewed source file inventory")
    names = data.decode("ascii").splitlines()
    require(names == sorted(set(names)) and INVENTORY in names, "bad source file inventory")
    for name in names:
        path = Path(name)
        require(name == path.as_posix() and not path.is_absolute() and ".." not in path.parts,
                "unsafe source path")
        require(name in {".gitignore", "LICENSE", "packaging/wine-depends", "packaging/extra-depends"}
                or path.suffix in SOURCE_SUFFIXES, "non-source entry")
    return set(names)


def checked_source(name):
    local = ROOT / name
    require(local.is_file() and local.resolve() == local and local.stat().st_size <= 6 * 1024**2,
            "missing or unsafe source input " + name)
    raw = local.read_bytes()
    require(not FORBIDDEN.search(raw), "private source content " + name)
    return raw


def audit_binary(data):
    # The stock Wine server places two unrelated NUL-terminated format
    # strings next to each other. A path must stay within one string.
    require(not FORBIDDEN.search(data) and not re.search(rb"/tmp/[^/\x00\n]+/", data),
            "private build path in executable")
    # In PE resources strings may be UTF-16LE, at either byte alignment.
    wide=re.compile(rb"/\x00(?:t\x00m\x00p\x00|h\x00o\x00m\x00e\x00)/\x00"
                    rb"(?:[^\x00/]\x00|.[^\x00])+/\x00",re.S)
    require(not wide.search(data), "private UTF-16 build path in executable")

def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def member_path(member):
    name = member.name.removeprefix("./")
    require(member.isfile() or member.isdir(), "non-regular archive entry")
    require(member.uid == member.gid == 0 and not (member.mode & 0o6022), "unexpected ownership or mode")
    require((name == "." or name == Path(name).as_posix()) and not name.startswith("/")
            and ".." not in Path(name).parts, "unexpected relative path")
    return name

def inspect_source(archive):
    expected = source_files()
    seen = set()
    size = 0
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as tf:
        for m in tf:
            name = member_path(m)
            rel = Path(name).relative_to("kakaotalk-linux-launcher")
            if m.isdir():
                continue
            size += m.size
            require(0 <= m.size <= 6*1024**2 and size <= 25*1024**2, "source size")
            require(rel.as_posix() not in seen, "duplicate source")
            seen.add(rel.as_posix())
            require(rel.as_posix() in expected, "unexpected source entry")
            require(m.mode == (0o755 if rel.suffix == ".sh" else 0o644), "source mode mismatch")
            raw = tf.extractfile(m).read()
            require(raw == checked_source(rel.as_posix()), "source content mismatch " + str(rel))
    require(seen == expected, "required rebuild inputs missing")
    return len(seen)

def check(package, binary):
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"] + "-1"
    require(package.name == "kakaotalk-linux-launcher_" + version + "_amd64.deb", "unexpected package filename")
    actual = digest(package)
    checksum = package.with_name(package.name+".sha256")
    require(checksum.read_text().strip() == actual + "  " + package.name, "package checksum mismatch")
    fields = subprocess.check_output(["/usr/bin/dpkg-deb", "--field", package], text=True)
    for line in ("Package: kakaotalk-linux-launcher", "Architecture: amd64", "Version: " + version):
        require(line in fields.splitlines(), "incorrect package identity")
    meta = subprocess.check_output(["/usr/bin/dpkg-deb", "--ctrl-tarfile", package])
    with tarfile.open(fileobj=io.BytesIO(meta)) as tf:
        control = [member_path(m) for m in tf if not m.isdir()]
    require(sorted(control) == ["control", "md5sums"], "unexpected package scripts")
    mapping = {
        BINARY: binary,
        "usr/share/applications/kakaotalk-linux-launcher.desktop": ROOT / "packaging/kakaotalk-linux-launcher.desktop",
        "usr/share/icons/hicolor/scalable/apps/kakaotalk-linux-launcher.svg": ROOT / "packaging/kakaotalk-linux-launcher.svg",
        "usr/share/doc/kakaotalk-linux-launcher/copyright": ROOT / "licenses/NOTICE.md",
        DOC + "/USAGE.md": ROOT / "packaging/USAGE.md",
        SRC + "/tools/build_wine.sh": ROOT / "tools/build_wine.sh",
    }
    for name in source_files():
        directory = Path(name).parts[0]
        if directory in ("licenses", "wine-patches"):
            prefix = DOC if directory == "licenses" else SRC
            mapping[prefix + "/" + name] = ROOT / name
    expected = set(mapping) | {SRC + "/" + WINE, SRC + "/kakaotalk-linux-launcher-source.tar.gz"}
    count = None
    with subprocess.Popen(["/usr/bin/dpkg-deb", "--fsys-tarfile", package], stdout=subprocess.PIPE) as child:
        with tarfile.open(fileobj=child.stdout, mode="r|") as tf:
            for m in tf:
                name = member_path(m)
                if m.isdir():
                    continue
                require(name in expected, "unexpected or duplicate package entry")
                expected.remove(name)
                f = tf.extractfile(m)
                if name == SRC + "/" + WINE:
                    require(hashlib.file_digest(f,"sha256").hexdigest() == WINE_HASH, "Wine source mismatch")
                elif name in mapping:
                    require(hashlib.file_digest(f,"sha256").hexdigest() == digest(mapping[name]), "content mismatch "+name)
                else:
                    require(m.size < 12 * 1024**2, "source archive too large")
                    count = inspect_source(f.read())
        child.stdout.read()
        require(child.wait() == 0, "invalid package payload")
    require(not expected and count, "missing package contents")
    audit_binary(binary.read_bytes())
    print("PASS deb",version,"payload", len(mapping)+2,"source",count,"sha256",actual)

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary-only",action="store_true")
    parser.add_argument("package",type=Path,nargs="?")
    parser.add_argument("binary",type=Path)
    args = parser.parse_args()
    if args.binary_only and args.package is None:
        audit_binary(args.binary.read_bytes())
    elif not args.binary_only and args.package is not None:
        check(args.package, args.binary)
    else:
        parser.error("expected PACKAGE BINARY or --binary-only BINARY")
