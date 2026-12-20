"""Download the Tectonic LaTeX engine into vendor/tectonic/ for bundling.

Usage: python scripts/fetch_tectonic.py [--target windows-x86_64|macos-x86_64|macos-arm64|linux-x86_64]

With no --target it picks the current machine. Every download is checked against
the SHA-256 that GitHub published for the release before anything is unpacked.
app.spec bundles vendor/tectonic/ into the app, and the app also uses it when run
from source (python -m src.app).
"""
import argparse
import hashlib
import io
import platform
import shutil
import ssl
import sys
import tarfile
import urllib.request
import zipfile
from pathlib import Path

VERSION = "0.17.0"
BASE_URL = f"https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%40{VERSION}/"

# target: (asset file name, sha256 from the GitHub release)
ASSETS = {
    "windows-x86_64": (f"tectonic-{VERSION}-x86_64-pc-windows-msvc.zip",
                       "f61ce51f0b0ade1015b7de7ef368541c5424e9756ecbd0d7af97d6d48030845f"),
    "macos-x86_64": (f"tectonic-{VERSION}-x86_64-apple-darwin.tar.gz",
                     "7c90ef5b6ddb1eb1937e4337add5237b79338e4b9676459fa91187d24d6cdf80"),
    "macos-arm64": (f"tectonic-{VERSION}-aarch64-apple-darwin.tar.gz",
                    "a3f1cac7c5678f01661a92212f58480ae3b0634115d880dbc59e2953ded45667"),
    "linux-x86_64": (f"tectonic-{VERSION}-x86_64-unknown-linux-musl.tar.gz",
                     "8533d07f9ccbd7a65824b9e0459041bca34af1eb33daba48f59215593753a3b7"),
}

DEST = Path(__file__).resolve().parent.parent / "vendor" / "tectonic"


def current_target() -> str:
    system = platform.system()
    machine = platform.machine().lower()
    if system == "Windows":
        return "windows-x86_64"  # also runs on Windows on Arm through emulation
    if system == "Darwin":
        return "macos-arm64" if machine in ("arm64", "aarch64") else "macos-x86_64"
    if system == "Linux" and machine in ("x86_64", "amd64"):
        return "linux-x86_64"
    sys.exit(f"No Tectonic build for {system} {machine}")


def https_context() -> ssl.SSLContext:
    """Use certifi's certificates when installed (python.org Python on macOS has none)."""
    try:
        import certifi
        return ssl.create_default_context(cafile=certifi.where())
    except ImportError:
        return ssl.create_default_context()


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--target", choices=sorted(ASSETS), default=None)
    target = ap.parse_args().target or current_target()
    name, sha256 = ASSETS[target]
    exe_name = "tectonic.exe" if target.startswith("windows") else "tectonic"
    exe = DEST / exe_name
    stamp = DEST / "VERSION"

    if exe.is_file() and stamp.is_file() and stamp.read_text().strip() == f"{VERSION} {target}":
        print(f"Tectonic {VERSION} ({target}) already in {DEST}")
        return

    print(f"Downloading {name} ...")
    with urllib.request.urlopen(BASE_URL + name, timeout=120, context=https_context()) as resp:
        data = resp.read()
    digest = hashlib.sha256(data).hexdigest()
    if digest != sha256:
        sys.exit(f"Checksum mismatch for {name}: got {digest}, expected {sha256}")

    if DEST.exists():
        shutil.rmtree(DEST)
    DEST.mkdir(parents=True)
    if name.endswith(".zip"):
        with zipfile.ZipFile(io.BytesIO(data)) as zf:
            member = next(m for m in zf.namelist() if Path(m).name == exe_name)
            exe.write_bytes(zf.read(member))
    else:
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tf:
            member = next(m for m in tf.getmembers() if Path(m.name).name == exe_name and m.isfile())
            exe.write_bytes(tf.extractfile(member).read())
    exe.chmod(0o755)
    stamp.write_text(f"{VERSION} {target}\n")
    print(f"Tectonic {VERSION} ({target}) saved to {exe}")


if __name__ == "__main__":
    main()
