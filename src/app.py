"""Entry point: python -m src.app (dev) or the PyInstaller build (src/app.py as a script).

"--self-test" checks that a build contains everything the app imports lazily (the AI
libraries, the keychain backend, the PDF engine) and exits with 0, or 1 on failure,
without opening a window. The release workflow runs it on every build.
"""
import sys
from pathlib import Path

if __package__ in (None, ""):
    # Run as a script (PyInstaller): make "src" importable as a package.
    sys.path.insert(0, str(Path(__file__).resolve().parent.parent))


def self_test() -> int:
    report = []
    try:
        import anthropic
        from src import ai, latex
        ai.Suggestion(projects=[ai.ProjectPick(id="P1", reason="r")], summary="s",
                      cover_letter="c", notes="")
        anthropic.Anthropic(api_key="self-test")  # builds the HTTP client, sends nothing
        report.append(f"anthropic {anthropic.__version__}")
        kr = ai._keyring()
        report.append(f"keyring: {type(kr.get_keyring()).__name__ if kr else 'none'}")
        engine = latex.find_engine()
        report.append(f"engine: {engine.kind if engine else 'none'}")
        if kr is None or engine is None:
            raise RuntimeError("missing keychain backend or LaTeX engine")
        import pymupdf  # noqa: F401
        import sv_ttk  # noqa: F401
    except Exception as e:
        report.append(f"FAILED: {e!r}")
        _write_report(report)
        return 1
    report.append("OK")
    _write_report(report)
    return 0


def _write_report(lines) -> None:
    text = "\n".join(lines) + "\n"
    if sys.stdout is not None:  # windowed builds on Windows have no console
        sys.stdout.write(text)
    # Also leave it next to the app run, for builds that have no console.
    try:
        Path.cwd().joinpath("self-test.txt").write_text(text, encoding="utf-8")
    except OSError:
        pass


if __name__ == "__main__":
    if "--self-test" in sys.argv:
        sys.exit(self_test())
    from src.ui import run_app
    run_app()
