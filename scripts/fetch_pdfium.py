"""Download PDFium (the PDF reader Chrome uses) into vendor/pdfium/ for the Rust app.

Usage: python scripts/fetch_pdfium.py [--target windows-x86_64|macos-x86_64|macos-arm64]

With no --target it picks the current machine. The build comes from bblanchon/pdfium-binaries
and is checked against the SHA-256 below before anything is saved. The app reads PDFs with it
(text for importing a CV, page pictures for the previews); the installer bundles it beside the app.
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
from pathlib import Path

RELEASE = "chromium/8218"
BASE_URL = "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F8218/"

# target: (asset file name, library inside the archive, sha256 of the archive)
ASSETS = {
    "windows-x86_64": ("pdfium-win-x64.tgz", "bin/pdfium.dll",
                       "b2618ee0062c49b784d42457f8ec9a7fa600f2068f3a3da29abed81966eae6ec"),
    "macos-arm64": ("pdfium-mac-arm64.tgz", "lib/libpdfium.dylib",
                    "2252fbdd084c6691da6b53629c2c512fcbe04cd20baae1eae3c4fb573e59f18f"),
    "macos-x86_64": ("pdfium-mac-x64.tgz", "lib/libpdfium.dylib",
                     "29112f4f2ea351b8285ca62dacbcbd825f184f914cbe8486b1de4a4c85013082"),
}

DEST = Path(__file__).resolve().parent.parent / "vendor" / "pdfium"


def current_target() -> str:
    system = platform.system()
    machine = platform.machine().lower()
    if system == "Windows":
        return "windows-x86_64"
    if system == "Darwin":
        return "macos-arm64" if machine in ("arm64", "aarch64") else "macos-x86_64"
    sys.exit(f"No PDFium build listed for {system} {machine}")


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
    name, lib, sha256 = ASSETS[target]
    out = DEST / lib
    stamp = DEST / "VERSION"

    if out.is_file() and stamp.is_file() and stamp.read_text().strip() == f"{RELEASE} {target}":
        print(f"PDFium {RELEASE} ({target}) already in {DEST}")
        return

    print(f"Downloading {name} ...")
    with urllib.request.urlopen(BASE_URL + name, timeout=120, context=https_context()) as resp:
        data = resp.read()
    digest = hashlib.sha256(data).hexdigest()
    if digest != sha256:
        sys.exit(f"Checksum mismatch for {name}: got {digest}, expected {sha256}")

    if DEST.exists():
        shutil.rmtree(DEST)
    out.parent.mkdir(parents=True)
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tf:
        # Only the library and the licences, read by name: nothing else from the archive is written.
        for member in tf.getmembers():
            path = Path(member.name.lstrip("./"))
            if not member.isfile():
                continue
            if path.as_posix() == lib:
                out.write_bytes(tf.extractfile(member).read())
            elif path.name.startswith("LICENSE") or path.parts[0] == "licenses":
                (DEST / "licenses").mkdir(exist_ok=True)
                (DEST / "licenses" / "_".join(path.parts)).write_bytes(tf.extractfile(member).read())
    if not out.is_file():
        sys.exit(f"{lib} was not in {name}")
    stamp.write_text(f"{RELEASE} {target}\n")
    print(f"PDFium {RELEASE} ({target}) saved to {out}")


if __name__ == "__main__":
    main()
