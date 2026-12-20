"""Platform detection and where the app reads templates and writes output.

No Tkinter here: everything in this module is importable from tests.
"""
import os
import sys
import shutil
import platform
from pathlib import Path

IS_WINDOWS = platform.system() == "Windows"
IS_MAC = platform.system() == "Darwin"
IS_FROZEN = getattr(sys, "frozen", False)


def no_window_flags() -> int:
    """subprocess creationflags that stop a console window flashing up on Windows."""
    return 0x08000000 if IS_WINDOWS else 0  # CREATE_NO_WINDOW


def ensure_tex_on_path() -> None:
    """Add the usual macOS TeX/Homebrew bin folders to PATH.

    An app opened from Finder does not inherit the shell's PATH, so pdflatex from
    MacTeX (/Library/TeX/texbin) would not be found even though it works in Terminal.
    """
    if not IS_MAC:
        return
    current = os.environ.get("PATH", "").split(os.pathsep)
    extra = [d for d in ("/Library/TeX/texbin", "/opt/homebrew/bin", "/usr/local/bin")
             if os.path.isdir(d) and d not in current]
    if extra:
        os.environ["PATH"] = os.pathsep.join(extra + [c for c in current if c])


ensure_tex_on_path()

# During dev, this file lives in src/, so the project root is its parent.
DEV_ROOT = Path(__file__).resolve().parent.parent
# When packaged (PyInstaller), bundled resources live in _MEIPASS.
BUNDLE_ROOT = Path(getattr(sys, "_MEIPASS", str(DEV_ROOT)))


def documents_dir() -> Path:
    """The user's Documents folder (on Windows, wherever OneDrive or the user moved it)."""
    if IS_WINDOWS:
        try:
            import ctypes
            from ctypes import wintypes
            buf = ctypes.create_unicode_buffer(wintypes.MAX_PATH)
            # CSIDL_PERSONAL = 5 (Documents), SHGFP_TYPE_CURRENT = 0
            if ctypes.windll.shell32.SHGetFolderPathW(None, 5, None, 0, buf) == 0 and buf.value:
                return Path(buf.value)
        except Exception:
            pass
    return Path.home() / "Documents"


def _user_root() -> Path:
    """Working folder for installed builds: Documents/CVBuilder.

    An installed app's own folder is read-only in practice (Program Files needs
    admin rights; writing inside a macOS .app breaks its signature). On first
    launch, base/ and modules/ are copied out of the bundle; after that the copies
    are left alone, so templates and projects edited there survive app updates.
    """
    root = documents_dir() / "CVBuilder"
    for sub in ("base", "modules"):
        src, dest = BUNDLE_ROOT / sub, root / sub
        if src.is_dir() and not dest.exists():
            shutil.copytree(src, dest)
    return root


RESOURCE_ROOT = _user_root() if IS_FROZEN else BUNDLE_ROOT


def rpath(*parts) -> Path:
    """Resolve a path inside base/ or modules/ (dev, packaged, or macOS user folder)."""
    return (RESOURCE_ROOT / Path(*parts)).resolve()


def data_root() -> Path:
    """Folder that holds jobs/ and settings.json.

    Dev: the repo root. Installed app (Windows or macOS): Documents/CVBuilder.
    """
    return RESOURCE_ROOT if IS_FROZEN else DEV_ROOT


def jobs_root() -> Path:
    return data_root() / "jobs"


def cv_template() -> Path | None:
    p = rpath("base", "cv.tex")
    return p if p.exists() else None


def cover_template() -> Path | None:
    p = rpath("base", "cover_letter.tex")
    return p if p.exists() else None


def open_path(path) -> None:
    """Open a file or folder with the OS default handler (best effort)."""
    import subprocess
    try:
        if IS_WINDOWS:
            os.startfile(path)  # type: ignore[attr-defined]
        elif IS_MAC:
            subprocess.run(["open", str(path)])
        else:
            subprocess.run(["xdg-open", str(path)])
    except Exception:
        pass
