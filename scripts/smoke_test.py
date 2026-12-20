"""Check that a built app's bundled Tectonic can make both PDFs.

Usage: python scripts/smoke_test.py <path to the bundled tectonic executable>

Builds a CV and a cover letter from the templates in base/ with that engine, in a
temporary folder, and checks that both PDFs exist and contain the test name.
Used by the release workflow on every platform after the app is built.
"""
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from src import jobs, latex, paths  # noqa: E402

NAME = "Ada Lovelace"


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    exe = Path(sys.argv[1]).resolve()
    if not exe.is_file():
        sys.exit(f"Not found: {exe}")
    engine = latex.Engine("tectonic", str(exe))
    latex.find_engine = lambda: engine

    with tempfile.TemporaryDirectory() as tmp:
        paths.jobs_root = lambda: Path(tmp) / "jobs"
        req = jobs.BuildRequest(
            company="Smoke Test", role="Engineer", candidate_name=NAME,
            summary="Special characters: 50% & $5 #1 ~ ^",
            project_paths=[jobs.load_projects()[0]["path"]],
            make_cover=True, cover_body="Dear team, this is a test.",
        )
        result = jobs.build_application(req, progress=print)

        try:
            import pymupdf
        except ImportError:  # PyMuPDF older than 1.24
            import fitz as pymupdf
        for pdf in (result.cv_pdf, result.cover_pdf):
            if not pdf or not Path(pdf).is_file():
                sys.exit(f"PDF missing: {pdf}")
            with pymupdf.open(pdf) as doc:
                text = "".join(page.get_text() for page in doc)
            if NAME.lower() not in text.lower():
                sys.exit(f"{Path(pdf).name} does not contain the name")
            print(f"OK: {Path(pdf).name}")
    print("Smoke test passed")


if __name__ == "__main__":
    main()
