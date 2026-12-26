"""Optionally package a CM-built standalone client in the platform's Steam depot."""
import argparse
import hashlib
import os
from pathlib import Path, PureWindowsPath
import re
import shutil
import stat
import tempfile
from urllib.parse import urlsplit
from urllib.request import urlopen
import zipfile


def unpack(archive, destination, digest, executable):
    archive.seek(0)
    if hashlib.file_digest(archive, "sha256").hexdigest() != digest.lower():
        raise ValueError("CM14 client checksum mismatch")
    archive.seek(0)
    with zipfile.ZipFile(archive) as package:
        if executable not in package.namelist():
            raise ValueError(f"Missing {executable} at the root of the CM14 client archive")
        if sum(item.file_size for item in package.infolist()) > 4 * 1024**3:
            raise ValueError("CM14 client exceeds the unpacked size limit")
        destination.mkdir(parents=True, exist_ok=False)
        for item in package.infolist():
            name = item.filename
            path = PureWindowsPath(name)
            mode = item.external_attr >> 16
            if (path.anchor or ".." in path.parts or "\\" in name or ":" in name
                    or stat.S_ISLNK(mode) or any(part.endswith((" ", ".")) for part in path.parts)):
                raise ValueError(f"Invalid path in CM14 archive {name!r}")
            target = destination / name
            if item.is_dir():
                target.mkdir(parents=True, exist_ok=True)
                continue
            target.parent.mkdir(parents=True, exist_ok=True)
            with package.open(item) as source, target.open("xb") as output:
                shutil.copyfileobj(source, output)
            if mode & 0o111 or name == executable:
                target.chmod(0o755)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=["windows", "linux"])
    platform = parser.parse_args().platform
    prefix = f"CM14_CLIENT_{platform.upper()}"
    url, digest = os.getenv(prefix + "_URL"), os.getenv(prefix + "_SHA256")
    if not url and not digest:
        print("Shipping the stock client path only.")
        return
    if urlsplit(url or "").scheme != "https" or not re.fullmatch("[0-9a-fA-F]{64}", digest or ""):
        raise ValueError(f"Set both {prefix}_URL (HTTPS) and {prefix}_SHA256")
    executable = "Content.Client.exe" if platform == "windows" else "Content.Client"
    with tempfile.TemporaryFile() as archive, urlopen(url, timeout=90) as response:
        if urlsplit(response.url).scheme != "https":
            raise ValueError("Insecure client archive redirect")
        while chunk := response.read(1024**2):
            if archive.tell() + len(chunk) > 2 * 1024**3:
                raise ValueError("CM14 client archive exceeds the download limit")
            archive.write(chunk)
        unpack(archive, Path("steam-build") / platform / "cm14", digest, executable)


if __name__ == "__main__":
    main()
