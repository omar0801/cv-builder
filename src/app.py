"""Entry point: python -m src.app (dev) or the PyInstaller build (src/app.py as a script)."""
import sys
from pathlib import Path

if __package__ in (None, ""):
    # Run as a script (PyInstaller): make "src" importable as a package.
    sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from src.ui import run_app

if __name__ == "__main__":
    run_app()
