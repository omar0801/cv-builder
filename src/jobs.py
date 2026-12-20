"""Projects, application folders and the build pipeline.

No Tkinter here. build_application() runs on a worker thread and reports through
its return value (BuildResult) and the progress callback; it never shows dialogs.
"""
import filecmp
import json
import re
import shutil
import ssl
import unicodedata
from dataclasses import dataclass, field, asdict
from datetime import datetime
from pathlib import Path
from urllib.parse import urlparse
from urllib.request import Request, urlopen
from urllib.error import URLError, HTTPError

from src import paths, latex


def https_context() -> ssl.SSLContext:
    """SSL context with certifi's certificates when available.

    Python from python.org on macOS, and apps packaged from it, ship without a
    certificate store, so plain urlopen fails on every https link there.
    """
    try:
        import certifi
        return ssl.create_default_context(cafile=certifi.where())
    except Exception:
        return ssl.create_default_context()

APPLICATION_FILE = "application.json"
SUMMARY_MARKER = "% PASTE SUMMARY HERE"
PROJECTS_MARKER = "% PROJECT PATHS HERE"
COVER_MARKER = "% PASTE HERE"


class BuildError(Exception):
    """A failure the user should see. log_path is set for LaTeX failures."""

    def __init__(self, message: str, log_path: str | None = None):
        super().__init__(message)
        self.log_path = log_path


# ---------- names ----------

# Names Windows refuses as file or folder names, with or without an extension.
_WINDOWS_RESERVED = {"con", "prn", "aux", "nul",
                     *(f"com{i}" for i in range(1, 10)), *(f"lpt{i}" for i in range(1, 10))}


def _strip_accent(ch: str) -> str:
    """'é' -> 'e', 'Ａ' -> 'A'. Characters whose base is not ASCII are kept as they are,
    so scripts that use combining marks (e.g. Japanese dakuten) are not mangled."""
    decomposed = unicodedata.normalize("NFKD", ch)
    base = "".join(c for c in decomposed if not unicodedata.combining(c))
    return base if base and base.isascii() else ch


def sanitize_name(s: str) -> str:
    """Turn free text into a safe folder/file name.

    Accents are stripped where possible, other letters and digits (any script) are
    kept, text is lowercased, whitespace becomes '_', and characters that are invalid
    in Windows or macOS file names are removed. Returns 'untitled' if nothing is left.
    """
    s = unicodedata.normalize("NFC", (s or "").strip())
    s = "".join(_strip_accent(ch) for ch in s).lower()
    s = re.sub(r"[^\w\s-]+", "", s)          # drops <>:"/\|?* and other punctuation
    s = re.sub(r"\s+", "_", s.strip())
    s = s.strip("._")                         # no leading/trailing dots (Windows, hidden files)
    if not s:
        return "untitled"
    if s.split(".")[0] in _WINDOWS_RESERVED:
        s += "_"
    return s


def ensure_unique_folder(base: Path) -> Path:
    """Return base if free, else base_1, base_2, ..."""
    if not base.exists():
        return base
    n = 1
    while True:
        cand = base.parent / f"{base.name}_{n}"
        if not cand.exists():
            return cand
        n += 1


def filename_prefix_from_name(full_name: str) -> str:
    """Return something like Last_First (letters only) for filenames."""
    parts = re.findall(r"[A-Za-zÀ-ÖØ-öø-ÿ]+", full_name or "")
    if not parts:
        return "Candidate"
    return f"{parts[-1].title()}_{parts[0].title()}"


# ---------- projects ----------

def load_projects() -> list[dict]:
    """Projects from base/projects.json plus modules/projects/*.tex.

    Each item is {'name': str, 'path': absolute str}. The list order is the
    display order; callers identify a project by its path.
    """
    projects: list[dict] = []
    json_file = paths.rpath('base', 'projects.json')
    if json_file.exists():
        data = json.loads(json_file.read_text(encoding='utf-8'))
        for item in data:
            rel_path = item.get('path', '')
            abs_path = paths.rpath(*Path(rel_path).parts)
            name = item.get('name') or Path(rel_path).stem.replace('_', ' ').title()
            projects.append({'name': name, 'path': str(abs_path)})

    listed = {Path(p['path']).resolve() for p in projects}
    proj_dir = paths.rpath('modules', 'projects')
    if proj_dir.exists():
        for tex in sorted(proj_dir.glob('*.tex')):
            if tex.resolve() not in listed:
                projects.append({'name': tex.stem.replace('_', ' ').title(),
                                 'path': str(tex.resolve())})
    return projects


def projects_dir() -> Path:
    return paths.rpath('modules', 'projects')


def copy_tex_into_projects(src: Path) -> Path:
    """Copy a .tex file into modules/projects under a unique name. Raises OSError.

    If a file with identical contents is already in modules/projects (for example
    the same file dropped twice), its path is returned and nothing is copied.
    """
    src = Path(src)
    dest_dir = projects_dir()
    dest_dir.mkdir(parents=True, exist_ok=True)
    src_size = src.stat().st_size
    for existing in sorted(dest_dir.glob('*.tex')):
        try:
            if existing.stat().st_size == src_size and filecmp.cmp(src, existing, shallow=False):
                return existing.resolve()
        except OSError:
            continue
    base = sanitize_name(src.stem) or 'project'
    dest = dest_dir / f"{base}.tex"
    n = 1
    while dest.exists():
        dest = dest_dir / f"{base}_{n}.tex"
        n += 1
    shutil.copy2(src, dest)
    return dest


# ---------- applications ----------

@dataclass
class BuildRequest:
    company: str
    role: str
    job_link: str = ""
    job_description: str = ""
    candidate_name: str = ""
    make_cv: bool = True
    summary: str = ""
    raw_summary: bool = False
    project_paths: list[str] = field(default_factory=list)
    compile_cv: bool = True
    make_cover: bool = False
    cover_body: str = ""
    compile_cover: bool = True
    clean_junk: bool = True


@dataclass
class BuildResult:
    job_folder: str
    cv_tex: str | None = None
    cv_pdf: str | None = None
    cover_tex: str | None = None
    cover_pdf: str | None = None
    warnings: list[str] = field(default_factory=list)


def fetch_job_link_html(job_link: str, job_folder: Path) -> Path | None:
    """Fetch the job posting HTML into job-posting.html (best effort).

    Only http and https links are fetched (urlopen would also read file:// and others).
    """
    if not job_link:
        return None
    if urlparse(job_link.strip()).scheme.lower() not in ("http", "https"):
        return None
    try:
        req = Request(job_link.strip(), headers={"User-Agent": "Mozilla/5.0"})
        with urlopen(req, timeout=10, context=https_context()) as resp:
            data = resp.read()
        dest = job_folder / "job-posting.html"
        dest.write_bytes(data)
        return dest
    except (HTTPError, URLError, TimeoutError, ValueError, OSError):
        return None


def create_job_folder(req: BuildRequest) -> Path:
    jobs_dir = paths.jobs_root()
    company_dir = jobs_dir / sanitize_name(req.company)
    job_folder = ensure_unique_folder(company_dir / sanitize_name(req.role or "general"))
    job_folder.mkdir(parents=True, exist_ok=True)

    notes = (
        f"# Job Application Notes - {req.company}\n\n"
        f"**Role:** {req.role}\n"
        f"**Job Link:** {req.job_link}\n"
        f"**Created:** {datetime.now().strftime('%Y-%m-%d %H:%M')}\n"
    )
    (job_folder / "job-notes.md").write_text(notes, encoding="utf-8")
    if req.job_description.strip():
        (job_folder / "job-description.txt").write_text(req.job_description.strip() + "\n", encoding="utf-8")
    save_application_record(job_folder, req)
    return job_folder


def save_application_record(job_folder: Path, req: BuildRequest) -> None:
    """Store the form inputs so the app can list, reopen and duplicate applications."""
    record = asdict(req)
    record["created"] = datetime.now().isoformat(timespec="seconds")
    (job_folder / APPLICATION_FILE).write_text(
        json.dumps(record, indent=2, ensure_ascii=False), encoding="utf-8")


def list_applications() -> list[dict]:
    """Past applications, newest first.

    Each item: {'folder': str, 'company', 'role', 'created', 'request': BuildRequest | None}.
    Folders made before application.json existed are listed from their folder names
    with request None (they can be opened but not reloaded into the form).
    """
    root = paths.jobs_root()
    items = []
    if not root.is_dir():
        return items
    for company_dir in root.iterdir():
        if not company_dir.is_dir():
            continue
        for job in company_dir.iterdir():
            if not job.is_dir():
                continue
            rec_file = job / APPLICATION_FILE
            req = None
            created = datetime.fromtimestamp(job.stat().st_mtime).isoformat(timespec="seconds")
            company, role = company_dir.name, job.name
            if rec_file.exists():
                try:
                    data = json.loads(rec_file.read_text(encoding="utf-8"))
                    created = data.pop("created", created)
                    known = BuildRequest.__dataclass_fields__.keys()
                    req = BuildRequest(**{k: v for k, v in data.items() if k in known})
                    company, role = req.company, req.role
                except (OSError, ValueError, TypeError):
                    req = None
            items.append({"folder": str(job), "company": company, "role": role,
                          "created": created, "request": req})
    items.sort(key=lambda x: x["created"], reverse=True)
    return items


# ---------- building documents ----------

def _prepare_tex(template: Path, dest: Path, candidate_name: str, fix_class: bool) -> None:
    shutil.copy(str(template), str(dest))
    latex.rewrite_module_inputs_to_absolute(str(dest))
    if fix_class:
        latex.rewrite_documentclass_to_name(str(dest))
    latex.patch_candidate_name(str(dest), candidate_name)


def build_cv(job_folder: Path, req: BuildRequest, warnings: list[str]) -> tuple[str, str | None]:
    template = paths.cv_template()
    if not template:
        raise BuildError("No CV template found at base/cv.tex.")
    prefix = filename_prefix_from_name(req.candidate_name)
    cv_path = job_folder / f"{prefix}_CV.tex"
    try:
        _prepare_tex(template, cv_path, req.candidate_name, fix_class=True)
    except OSError as e:
        raise BuildError(f"Could not prepare the CV file: {e}")

    lines = cv_path.read_text(encoding="utf-8").splitlines(keepends=True)
    if not any(SUMMARY_MARKER in ln for ln in lines) or not any(PROJECTS_MARKER in ln for ln in lines):
        warnings.append(f"CV template is missing '{SUMMARY_MARKER}' or '{PROJECTS_MARKER}'.")

    missing = [p for p in req.project_paths if not Path(p).exists()]
    if missing:
        raise BuildError("Project file not found:\n" + "\n".join(missing))
    project_inputs = [f"\\input{{{Path(p).as_posix()}}}\n" for p in req.project_paths]

    raw = latex.normalize_quotes(req.summary.strip())
    summary = raw if req.raw_summary else latex.latex_escape(raw)

    out = []
    for line in lines:
        if SUMMARY_MARKER in line:
            out.append(summary + "\n")
        elif PROJECTS_MARKER in line:
            out += project_inputs
        else:
            out.append(line)
    cv_path.write_text("".join(out), encoding="utf-8")

    if not req.compile_cv:
        return str(cv_path), None
    res = latex.compile_latex(str(cv_path), clean_files=req.clean_junk)
    if not res.ok:
        raise BuildError(f"CV did not compile: {res.error}", log_path=res.log_path)
    return str(cv_path), res.pdf_path


def build_cover_letter(job_folder: Path, req: BuildRequest, warnings: list[str]) -> tuple[str, str | None]:
    template = paths.cover_template()
    if not template:
        raise BuildError("No cover letter template found at base/cover_letter.tex.")
    prefix = filename_prefix_from_name(req.candidate_name)
    cl_path = job_folder / f"{prefix}_Cover_Letter.tex"
    try:
        _prepare_tex(template, cl_path, req.candidate_name, fix_class=False)
    except OSError as e:
        raise BuildError(f"Could not prepare the cover letter file: {e}")

    lines = cl_path.read_text(encoding="utf-8").splitlines(keepends=True)
    if not any(COVER_MARKER in ln for ln in lines):
        warnings.append(f"Cover letter template is missing '{COVER_MARKER}'.")

    body = latex.latex_escape(latex.normalize_quotes(req.cover_body.strip()))
    out, inserted = [], False
    for line in lines:
        if COVER_MARKER in line and not inserted:
            out.append(body + "\n")
            inserted = True
        else:
            out.append(line)
    cl_path.write_text("".join(out), encoding="utf-8")

    if not req.compile_cover:
        return str(cl_path), None
    res = latex.compile_latex(str(cl_path), clean_files=req.clean_junk)
    if not res.ok:
        raise BuildError(f"Cover letter did not compile: {res.error}", log_path=res.log_path)
    return str(cl_path), res.pdf_path


def build_application(req: BuildRequest, progress=lambda msg: None,
                      on_folder=lambda folder: None) -> BuildResult:
    """Create the job folder and documents. Raises BuildError on failure.

    progress(msg) and on_folder(path) are called from the worker thread; the UI must
    marshal them to the Tk thread itself. on_folder fires as soon as the folder
    exists, so the UI can offer "Open job folder" even if a later step fails.
    """
    # Check inputs before creating anything, so a bad request leaves no half-made folder.
    if req.make_cv:
        missing = [p for p in req.project_paths if not Path(p).exists()]
        if missing:
            raise BuildError("Project file not found:\n" + "\n".join(missing))

    progress("Creating job folder...")
    try:
        job_folder = create_job_folder(req)
    except OSError as e:
        raise BuildError(f"Could not create the job folder: {e}")
    on_folder(str(job_folder))
    result = BuildResult(job_folder=str(job_folder))

    if req.make_cv:
        progress("Building CV...")
        result.cv_tex, result.cv_pdf = build_cv(job_folder, req, result.warnings)
    if req.make_cover:
        progress("Building cover letter...")
        result.cover_tex, result.cover_pdf = build_cover_letter(job_folder, req, result.warnings)

    # Best effort and last, so a slow job site never delays the documents.
    if req.job_link:
        progress("Saving job posting...")
        fetch_job_link_html(req.job_link, job_folder)
    return result
