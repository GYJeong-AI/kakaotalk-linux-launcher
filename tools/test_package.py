"""Distribution checks. Use only inert fixture files and temporary directories."""
import io
from pathlib import Path
import sys
import tarfile
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

if sys.flags.isolated:
    sys.path.insert(0, str(Path(__file__).resolve().parent))

import audit_package as audit
import bundle


def archive(members):
    result = io.BytesIO()
    with tarfile.open(fileobj=result, mode="w:gz") as tf:
        for name, body, mode in members:
            row = tarfile.TarInfo("kakaotalk-linux-launcher/" + name)
            row.mode = mode
            row.size = len(body)
            tf.addfile(row, io.BytesIO(body))
    return result.getvalue()


class Packaging(unittest.TestCase):
    def test_inventory(self):
        paths = audit.source_files()
        for name in paths:
            self.assertTrue(audit.checked_source(name))
        self.assertTrue({"src/wine.rs", "assets/MilkPuddingCompat.ttf", "assets/PuddingSymbols.ttf", "tools/test_package.py",
                         "tests/cli.rs", "tools/source-files.txt"} <= paths)
        self.assertFalse(any(p.endswith((".exe", ".dll", ".deb", ".log")) for p in paths))

    def test_unreviewed_file_not_selected(self):
        with TemporaryDirectory() as temp, patch.object(audit, "ROOT", Path(temp)):
            d = Path(temp)
            (d / "tools").mkdir()
            inventory = d / audit.INVENTORY
            inventory.write_text("tools/no.txt\n")
            with self.assertRaises(ValueError):
                audit.source_files()
            a = d / "tools" / "a.py"
            a.write_bytes(b"code")
            (d / "tools" / "no.txt").write_bytes(b"not for distribution")
            dest = d / "staged"
            dest.mkdir()
            with patch.object(bundle, "source_files", return_value={"tools/a.py"}):
                bundle.prepare(dest)
            self.assertEqual([f.name for f in (dest / "tools").iterdir()], ["a.py"])
            with self.assertRaises(ValueError):
                bundle.prepare(dest)
            a.unlink()
            a.symlink_to(inventory)
            with self.assertRaises(ValueError):
                audit.checked_source("tools/a.py")

    def test_source_rejections(self):
        a = ("tools/a.py", b"test", 0o644)
        b = ("tools/b.sh", b"test", 0o755)
        with TemporaryDirectory() as tmp, patch.object(audit, "ROOT", Path(tmp)), \
                patch.object(audit, "source_files", return_value={a[0], b[0]}):
            (Path(tmp) / "tools").mkdir()
            for name in (a[0], b[0], "tools/extra.py"):
                (Path(tmp) / name).write_bytes(b"test")
            self.assertEqual(audit.inspect_source(archive([a, b])), 2)
            for bad in [[a], [a, b, a], [a, b, ("tools/extra.py", b"test", 0o644)],
                        [a, (b[0], b"test", 0o644)], [a, (b[0], b"wrong", 0o755)],
                        [a, ("../outside.sh", b"test", 0o755)]]:
                with self.assertRaises(ValueError):
                    audit.inspect_source(archive(bad))


if __name__ == "__main__":
    unittest.main()
