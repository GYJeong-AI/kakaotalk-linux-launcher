"""Import a user-provided, pinned icon into the public profile only."""
from hashlib import sha256
from io import BytesIO
import os
from pathlib import Path
import stat
import sys

PNG = '834be90f6e6205176cab23db6d3a9ae1a906a5b370f104f3429b1e789ff195b5'
RGBA = '89043a200f335eaf68edf527bb6406cc24763c6c64a837dbb8bbfcad61897337'


def check(ok):
    if not ok:
        raise SystemExit("아이콘 지문 또는 파일 권한을 확인하세요.")


def read(path):
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as f:
        info = os.fstat(f.fileno())
        check(stat.S_ISREG(info.st_mode) and info.st_uid == os.geteuid()
              and 0 < info.st_size <= 524288)
        return f.read(524289)


def main(path):
    from PIL import Image
    png = read(path)
    check(sha256(png).hexdigest() == PNG)
    with Image.open(BytesIO(png)) as im:
        check(im.size == (80, 80))
        rgba = im.convert("RGBA").tobytes()
    check(sha256(rgba).hexdigest() == RGBA)
    root = Path(os.getenv("XDG_DATA_HOME") or Path.home() / ".local/share")
    check(root.is_absolute() and ".." not in root.parts)
    dest = root / "kakaotalk-linux-launcher" / "icons"
    os.umask(0o077)
    for folder in (dest.parent, dest):
        folder.mkdir(parents=True, mode=0o700, exist_ok=True)
        info = folder.lstat()
        check(stat.S_ISDIR(info.st_mode) and info.st_uid == os.geteuid()
              and not (info.st_mode & 0o077))
    for name, data in [(PNG + ".png", png), (RGBA + ".rgba", rgba)]:
        out = dest / name
        try:
            with out.open("xb") as f:
                f.write(data)
        except FileExistsError:
            pass
        check(read(out) == data)
    print("아이콘 지문 확인 완료")


if __name__ == "__main__":
    if len(sys.argv) != 2 or not os.geteuid():
        raise SystemExit("일반 사용자로 실행하세요. python3 -IB tools/classic_icon.py FILE.png")
    main(sys.argv[1])
