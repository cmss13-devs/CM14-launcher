"""Package the stock SS14 updater and loader beside a CM launcher build."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

REVISION = "42274cdc7869d6f0f7c87f8c381ec3de776ead2f"
REPO = "https://github.com/space-wizards/SS14.Launcher.git"


def replace(path, source, replacement, count=1):
    text = path.read_text(encoding="utf-8")
    if text.count(source) != count:
        raise RuntimeError(f"Review upstream changes in {path.name}")
    path.write_text(text.replace(source, replacement), encoding="utf-8")


def build(root, rid, destination):
    def run(*command):
        subprocess.run(command, check=True, cwd=root)

    run("git", "init", "-q")
    run("git", "fetch", "--depth=1", REPO, REVISION)
    run("git", "checkout", "--detach", REVISION)
    run("git", "submodule", "update", "--init", "--depth=1")
    launcher = root / "SS14.Launcher"
    shutil.copy2(Path(__file__).with_name("CmBridge.cs"), launcher)
    # Use only the transient account passed by the CM launcher. Keep upstream
    # policy checks, downloads, signature verification and client arguments.
    replace(launcher / "Models/Connector.cs", "_loginManager.ActiveAccount", "CmBridge.Current", 3)
    packages = root / "Directory.Packages.props"
    replace(packages, 'Include="YamlDotNet" Version="18.1.0"', 'Include="YamlDotNet" Version="18.1.2"')
    replace(packages, 'Include="System.Net.Http.WinHttpHandler" Version="10.0.14"',
            'Include="System.Net.Http.WinHttpHandler" Version="10.0.16"')
    for project in ("SS14.Launcher", "SS14.Loader"):
        args = ["-p:StartupObject=SS14.Launcher.CmBridge"] if project == "SS14.Launcher" else []
        run("dotnet", "publish", project, "--disable-build-servers", "-c", "Release", "-r", rid, "--self-contained",
            "-p:FullRelease=True", "-o", str(destination), *args)
    shutil.copy2(root / "LICENSE.txt", destination / "SS14-LICENSE.txt")
    if not (destination / "signing_key").is_file():
        raise RuntimeError("Missing upstream engine verification key")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("rid", choices=["win-x64", "linux-x64"])
    parser.add_argument("output", type=Path)
    options = parser.parse_args()
    # The upstream MVVM generator uppercases property names using the build locale.
    os.environ["DOTNET_SYSTEM_GLOBALIZATION_INVARIANT"] = "1"
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as temp:
        build(Path(temp), options.rid, options.output.resolve())
