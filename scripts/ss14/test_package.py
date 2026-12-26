import hashlib
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from package_client import unpack


class PackageTests(unittest.TestCase):
    def archive(self, extra="Resources/map.yml"):
        stream = BytesIO()
        with ZipFile(stream, "w") as package:
            package.writestr("Content.Client", b"fixture")
            package.writestr(extra, b"map")
        return stream, hashlib.sha256(stream.getvalue()).hexdigest()

    def test_standalone_bundle(self):
        stream, digest = self.archive()
        with TemporaryDirectory() as temp:
            target = Path(temp) / "cm14"
            unpack(stream, target, digest, "Content.Client")
            self.assertEqual((target / "Resources/map.yml").read_bytes(), b"map")

    def test_invalid_package(self):
        stream, digest = self.archive()
        with TemporaryDirectory() as temp:
            target = Path(temp) / "cm14"
            with self.assertRaises(ValueError):
                unpack(stream, target, "0" * 64, "Content.Client")
            with self.assertRaises(ValueError):
                unpack(stream, target, digest, "Content.Client.exe")
            stream, digest = self.archive("../outside")
            with self.assertRaises(ValueError):
                unpack(stream, target, digest, "Content.Client")
            self.assertFalse((Path(temp) / "outside").exists())


if __name__ == "__main__":
    unittest.main()
