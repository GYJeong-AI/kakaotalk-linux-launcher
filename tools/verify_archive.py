"""Read-only WineHQ origin verification for the pinned Ubuntu inputs.

No downloads, key import, apt, package installation, or Wine execution. The
caller supplies an independently authenticated OpenPGP keyring. A signature
and exact checksums establish provenance of this build, not latestness.
"""
import argparse
import gzip
import hashlib
import io
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
from tempfile import TemporaryDirectory

SIGNER = "D43F640145369C51D786DDEA76F1A20FF987672F"
VERSION = "12.0~rc2~resolute-1"
BINARY = "wine-devel_" + VERSION + "_amd64.deb"
SOURCE = "wine_12.0~rc2~resolute.orig.tar.gz"
POOL = "pool/main/w/wine"
EXPECTED = {
    SOURCE: (75906798, "70b355ada28e99d953ad66ba0f98ea229d24c7f225c7335e6110da8878b491c5"),
    BINARY: (299775440, "597a56c7dad7d83808efbf7f03ef2a4233efdf83d8439f0bddb0d33041fd1cd6"),
}
MIB = 1024 ** 2


def check(condition, step):
    if not condition:
        raise ValueError(step)


def regular(path, limit):
    def opener(name, flags):
        return os.open(name, flags | os.O_NOFOLLOW | os.O_NONBLOCK)
    file = open(path, "rb", opener=opener)
    info = os.fstat(file.fileno())
    if not stat.S_ISREG(info.st_mode) or not 0 < info.st_size <= limit:
        file.close()
        raise ValueError("expected a bounded regular file")
    return file


def read(path, limit):
    with regular(path, limit) as stream:
        data = stream.read(limit + 1)
    check(0 < len(data) <= limit, "input size changed")
    return data


def fields(record):
    result = {}
    key = ""
    for line in record.splitlines():
        if line.startswith((" ", "\t")) and key:
            result[key] += "\n" + line.strip()
        else:
            key, sep, value = line.partition(":")
            key = key.lower()
            check(sep and key not in result and re.fullmatch(r"[a-z0-9-]+", key),
                  "invalid or duplicate field")
            result[key] = value.strip()
    return result


def verified_release(inrelease, keyring):
    raw = read(inrelease, 2 * MIB)
    check(raw.startswith(b"-----BEGIN PGP SIGNED MESSAGE-----\n") and
          raw.count(b"-----BEGIN PGP SIGNED MESSAGE-----") == 1 and
          raw.rstrip().endswith(b"-----END PGP SIGNATURE-----"), "not one InRelease")
    with TemporaryDirectory() as td:
        ring = Path(td) / "winehq.gpg"
        ring.write_bytes(read(keyring, 4 * MIB))
        result = subprocess.run(
            ["/usr/bin/gpgv", "--keyring", str(ring), "--status-fd", "1", "--output", "Release", "-"],
            input=raw, capture_output=True, timeout=15, cwd=td, env={"GNUPGHOME": td, "LC_ALL": "C"})
        check(result.returncode == 0, "invalid WineHQ signature")
        signed = read(Path(td) / "Release", 2 * MIB)
    sigs = [line.split() for line in result.stdout.decode("utf-8", "replace").splitlines()
            if line.startswith("[GNUPG:] VALIDSIG ")]
    check(len(sigs) == 1, "expected one WineHQ signature")
    sig = sigs[0]
    check(len(sig) == 12 and sig[2] == sig[11] == SIGNER and sig[9] in ("8", "9", "10"),
          "unexpected signer or signature digest")
    release = fields(signed.decode().strip())
    check(release["origin"] == "dl.winehq.org" and
          release["suite"] == release["codename"] == "resolute" and
          "amd64" in release["architectures"].split() and "main" in release["components"].split(),
          "unexpected distribution")
    return release


def checksum(index, target):
    records = [line.split() for line in index.splitlines() if line.strip()]
    check(all(len(line) == 3 for line in records), "invalid SHA-256 index")
    matches = [(size, digest) for digest, size, name in records if name == target]
    check(len(matches) == 1, "missing or duplicate checksum")
    size, digest = matches[0]
    check(re.fullmatch(r"[0-9a-f]{64}", digest) and size.isascii() and size.isdigit(),
          "invalid size or hash")
    return int(size), digest


def entry(release, target, path, package):
    compressed = read(path, 16 * MIB)
    check(checksum(release["sha256"], target) ==
          (len(compressed), hashlib.sha256(compressed).hexdigest()), "index checksum: " + target)
    with gzip.GzipFile(fileobj=io.BytesIO(compressed)) as stream:
        data = stream.read(64 * MIB + 1)
    check(len(data) <= 64 * MIB, "unusually large archive index")
    records = (fields(s) for s in data.decode().strip().split("\n\n") if s.strip())
    matches = [s for s in records if s["package"] == package and s["version"] == VERSION]
    check(len(matches) == 1 and matches[0]["architecture"] == "amd64",
          "missing or ambiguous pinned entry for " + package)
    return matches[0]


def verify(folder, keyring):
    release = verified_release(folder / "InRelease", keyring)
    deb = entry(release, "main/binary-amd64/Packages.gz", folder / "Packages.gz", "wine-devel")
    src = entry(release, "main/source/Sources.gz", folder / "Sources.gz", "wine")
    check(deb["filename"] == POOL + "/" + BINARY and src["directory"] == POOL and
          deb["source"] == "wine" and "wine-devel" in src["binary"].replace(",", " ").split(),
          "unrecognized source or package name")
    check((int(deb["size"]), deb["sha256"]) == EXPECTED[BINARY] and
          checksum(src["checksums-sha256"], SOURCE) == EXPECTED[SOURCE], "different build")
    for name, (size, digest) in EXPECTED.items():
        with regular(folder / name, size) as f:
            check(os.fstat(f.fileno()).st_size == size and
                  hashlib.file_digest(f, "sha256").hexdigest() == digest, "payload mismatch: " + name)
    return release["date"]


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("inputs", type=Path)
    ap.add_argument("keyring", type=Path)
    args = ap.parse_args()
    try:
        date = verify(args.inputs, args.keyring)
    except OSError as error:
        print("FAIL WineHQ verification:", error.strerror or "input file error", file=sys.stderr)
        return 1
    except (KeyError, ValueError, EOFError, subprocess.SubprocessError) as error:
        print("FAIL WineHQ verification:", error, file=sys.stderr)
        return 1
    print("PASS WineHQ", SIGNER, date, VERSION)
    for name, (_, digest) in EXPECTED.items():
        print(digest, name)
    return 0


if __name__ == "__main__":
    sys.exit(main())
