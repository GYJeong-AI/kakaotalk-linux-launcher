"""Stage only the reviewed set of files required to rebuild this package."""
from pathlib import Path
import sys

if sys.flags.isolated:
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from audit_package import checked_source, source_files


def prepare(dest):
    if not dest.is_dir() or dest.is_symlink() or any(dest.iterdir()):
        raise ValueError("expected an empty stage directory")
    for name in sorted(source_files()):
        raw = checked_source(name)
        target = dest / name
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open("xb") as f:
            f.write(raw)
        target.chmod(0o755 if target.suffix == ".sh" else 0o644)


if __name__ == "__main__":
    prepare(Path(sys.argv[1]))
