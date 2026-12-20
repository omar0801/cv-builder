"""LaTeX helpers: escaping, template patching and compiling with pdflatex.

No Tkinter here: errors are returned or raised, never shown in dialogs.
"""
import os
import re
import shutil
import subprocess
from dataclasses import dataclass
from pathlib import Path

from src import paths


# ---------- escaping ----------

LATEX_SPECIALS = {
    "#": r"\#",
    "$": r"\$",
    "%": r"\%",
    "&": r"\&",
    "_": r"\_",
    "{": r"\{",
    "}": r"\}",
    "~": r"\textasciitilde{}",
    "^": r"\textasciicircum{}",
    "\\": r"\textbackslash{}",
    # With the default OT1 font encoding these print as other glyphs
    # ("<" as an inverted exclamation mark, "|" as a dash), so use text commands.
    "<": r"\textless{}",
    ">": r"\textgreater{}",
    "|": r"\textbar{}",
}


def latex_escape(text: str) -> str:
    return "".join(LATEX_SPECIALS.get(ch, ch) for ch in text)


def normalize_quotes(s: str) -> str:
    return (s.replace("“", "``").replace("”", "''")
             .replace("‘", "`").replace("’", "'"))


# ---------- template patching ----------

def rewrite_module_inputs_to_absolute(tex_path: str) -> None:
    r"""Rewrite \input{...modules/...} and \includegraphics{...modules/...} to absolute paths.
    Keeps LaTeX happy when compiling from jobs/<company>/<role>/.
    """
    def absify(rel: str) -> str:
        if os.path.isabs(rel) or rel.startswith(("/", "\\")) or re.match(r"^[A-Za-z]:[\\/]", rel):
            return Path(rel).as_posix()
        rel_path = Path(rel).as_posix()
        while rel_path.startswith('../'):
            rel_path = rel_path[3:]
        if rel_path.startswith('./'):
            rel_path = rel_path[2:]
        return paths.rpath(*Path(rel_path).parts).as_posix()

    text = Path(tex_path).read_text(encoding='utf-8')
    text = re.sub(r'\\input\{([^\}]*/?modules/[^\}]*)\}',
                  lambda m: '\\input{' + absify(m.group(1)) + '}', text)
    text = re.sub(r'(\\includegraphics(?:\[[^\]]*\])?\{)([^\}]*modules/[^\}]*)(\})',
                  lambda m: m.group(1) + absify(m.group(2)) + m.group(3), text)
    Path(tex_path).write_text(text, encoding='utf-8')


def rewrite_documentclass_to_name(tex_path: str) -> None:
    r"""Reduce \documentclass{<path>/resume} to \documentclass{resume}.

    The template hardcodes ../../../base/resume, which only resolves when the job
    folder sits exactly three levels under the project root. A frozen build keeps
    base/ inside _internal, so that path misses. TEXINPUTS already carries base/
    (see with_texinputs), but pdflatex only searches it for a bare class name:
    anything containing a slash is treated as a literal path instead.
    """
    def strip_dirs(m):
        opts = m.group(1) or ''
        name = re.split(r'[\\/]', m.group(2))[-1]
        return '\\documentclass' + opts + '{' + name + '}'

    text = Path(tex_path).read_text(encoding='utf-8')
    text = re.sub(r'\\documentclass(\[[^\]]*\])?\{([^\}]*)\}', strip_dirs, text, count=1)
    Path(tex_path).write_text(text, encoding='utf-8')


def patch_candidate_name(tex_path: str, full_name: str) -> None:
    r"""Fill the candidate's name into a template.

    Replaces the first \name{...} (CV, resume.cls) and the first
    \newcommand{\candidatename}{...} (cover letter) with the escaped name.
    """
    s = Path(tex_path).read_text(encoding='utf-8')
    name = (full_name or "").strip()
    escaped = latex_escape(name) if name else "Candidate"
    s, n1 = re.subn(r"\\name\s*\{[^{}]*\}", lambda _m: "\\name{" + escaped + "}", s, count=1)
    s, n2 = re.subn(r"\\(re)?newcommand\s*\{?\\candidatename\}?\s*\{[^{}]*\}",
                    lambda m: "\\" + (m.group(1) or "") + "newcommand{\\candidatename}{" + escaped + "}",
                    s, count=1)
    if n1 or n2:
        Path(tex_path).write_text(s, encoding='utf-8')


# ---------- compiling ----------

@dataclass
class CompileResult:
    ok: bool
    pdf_path: str
    log_path: str
    error: str | None = None  # first LaTeX error line, or a short reason


@dataclass
class Engine:
    kind: str  # "tectonic" or "pdflatex"
    exe: str


def _tectonic_name() -> str:
    return "tectonic.exe" if paths.IS_WINDOWS else "tectonic"


def bundled_tectonic() -> Path | None:
    """Tectonic shipped with the app (installers) or fetched into vendor/ (dev).

    scripts/fetch_tectonic.py puts it in vendor/tectonic/; app.spec copies that
    folder into the bundle as tectonic/.
    """
    for folder in (paths.BUNDLE_ROOT / "tectonic", paths.DEV_ROOT / "vendor" / "tectonic"):
        exe = folder / _tectonic_name()
        if exe.is_file():
            return exe
    return None


def find_engine() -> Engine | None:
    """Pick the LaTeX engine.

    Order: bundled Tectonic (same output on every platform, nothing to install),
    then pdflatex on PATH, then Tectonic on PATH. CVBUILDER_TEX_ENGINE=pdflatex or
    =tectonic forces one.
    """
    forced = os.environ.get("CVBUILDER_TEX_ENGINE", "").strip().lower()
    bundled = bundled_tectonic()
    tectonic = str(bundled) if bundled else shutil.which("tectonic")
    pdflatex = shutil.which("pdflatex")
    if forced == "pdflatex":
        return Engine("pdflatex", pdflatex) if pdflatex else None
    if forced == "tectonic":
        return Engine("tectonic", tectonic) if tectonic else None
    if bundled:
        return Engine("tectonic", str(bundled))
    if pdflatex:
        return Engine("pdflatex", pdflatex)
    if tectonic:
        return Engine("tectonic", tectonic)
    return None


def engine_available() -> bool:
    return find_engine() is not None


def pdflatex_available() -> bool:
    """Kept for older callers: true when any LaTeX engine is available."""
    return engine_available()


def with_texinputs(env: dict) -> dict:
    """Ensure TEXINPUTS includes base/ and keeps default search paths."""
    env = dict(env)
    base = str(paths.rpath('base')) + os.pathsep  # trailing sep => keep defaults
    prev = env.get('TEXINPUTS', '')
    if prev and not prev.endswith(os.pathsep):
        prev += os.pathsep
    env['TEXINPUTS'] = base + prev
    return env


def first_tex_error_line(log_text: str) -> str | None:
    for line in log_text.splitlines():
        ln = line.strip()
        if ln.startswith("!") or (" Error" in ln and "!" in ln):
            return ln
    return None


def clean_latex_junk(tex_file_path: str, keep_log: bool = True) -> None:
    tex_dir = os.path.dirname(tex_file_path)
    base_name = os.path.splitext(os.path.basename(tex_file_path))[0]
    exts = [".aux", ".out", ".toc", ".fls", ".synctex.gz"]
    if not keep_log:
        exts.append(".log")
    for ext in exts:
        p = os.path.join(tex_dir, base_name + ext)
        if os.path.exists(p):
            try:
                os.remove(p)
            except OSError:
                pass


# Seconds allowed for one pdflatex pass. MiKTeX can sit forever on an
# "install missing package?" prompt, which must not hang the build.
PDFLATEX_TIMEOUT = 120

TIMEOUT_MESSAGE = (
    "pdflatex timed out after {secs} seconds. If you use MiKTeX, it may be waiting "
    "to install a missing package: open the MiKTeX Console, allow automatic package "
    "installation (or install the package), then try again."
)


def _run_pdflatex(tex_dir: str, base_name: str, env: dict) -> int:
    """Run up to two passes (for references). Stops after a failed first pass.

    Raises subprocess.TimeoutExpired if a pass takes longer than PDFLATEX_TIMEOUT.
    """
    rc = 0
    for _ in range(2):
        proc = subprocess.run(
            ["pdflatex", "-interaction=nonstopmode", "-file-line-error", f"{base_name}.tex"],
            cwd=tex_dir,
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            creationflags=paths.no_window_flags(),
            timeout=PDFLATEX_TIMEOUT,
        )
        rc = proc.returncode
        if rc != 0:
            break
    return rc


# Tectonic downloads the LaTeX files it needs on its first run (about 40 MB),
# so allow longer than for pdflatex.
TECTONIC_TIMEOUT = 600

NO_ENGINE_MESSAGE = (
    "No LaTeX engine was found. Run scripts/fetch_tectonic.py to get the bundled "
    "engine, or install a TeX distribution (MiKTeX, MacTeX or TeX Live)."
)
NETWORK_MESSAGE = (
    "Tectonic could not download the LaTeX files it needs. The first PDF build "
    "needs an internet connection; later builds work offline."
)


def _tectonic_error(stderr: str, log_path: str) -> str:
    err = None
    try:
        err = first_tex_error_line(Path(log_path).read_text(encoding="utf-8", errors="ignore"))
    except OSError:
        pass
    if err:
        return err
    low = stderr.lower()
    if any(k in low for k in ("failed to download", "error sending request", "dns error",
                              "could not resolve", "connection refused", "timed out")):
        return NETWORK_MESSAGE
    lines = [ln.strip() for ln in stderr.splitlines() if ln.strip().lower().startswith("error")]
    return lines[0] if lines else "Tectonic failed"


def _compile_tectonic(engine: Engine, tex_file_path: str, clean_files: bool) -> CompileResult:
    tex_dir = os.path.dirname(tex_file_path)
    base_name = os.path.splitext(os.path.basename(tex_file_path))[0]
    pdf_path = os.path.join(tex_dir, base_name + ".pdf")
    log_path = os.path.join(tex_dir, base_name + ".log")
    cmd = [engine.exe, "--keep-logs", "-Z", f"search-path={paths.rpath('base')}",
           "--outdir", tex_dir, f"{base_name}.tex"]
    try:
        proc = subprocess.run(cmd, cwd=tex_dir, stdin=subprocess.DEVNULL,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                              encoding="utf-8", errors="replace",
                              creationflags=paths.no_window_flags(), timeout=TECTONIC_TIMEOUT)
    except subprocess.TimeoutExpired:
        return CompileResult(False, pdf_path, log_path,
                             f"Tectonic timed out after {TECTONIC_TIMEOUT} seconds. "
                             "The first build downloads LaTeX files; check your connection.")
    except OSError as e:
        return CompileResult(False, pdf_path, log_path, f"Could not run Tectonic: {e}")
    if proc.returncode == 0 and os.path.exists(pdf_path):
        if clean_files:
            clean_latex_junk(tex_file_path, keep_log=False)
        return CompileResult(True, pdf_path, log_path)
    if clean_files:
        clean_latex_junk(tex_file_path, keep_log=True)
    return CompileResult(False, pdf_path, log_path,
                         _tectonic_error((proc.stderr or "") + (proc.stdout or ""), log_path))


def compile_latex(tex_file_path: str, clean_files: bool = False,
                  engine: Engine | None = None) -> CompileResult:
    engine = engine or find_engine()
    tex_dir = os.path.dirname(tex_file_path)
    base_name = os.path.splitext(os.path.basename(tex_file_path))[0]
    pdf_path = os.path.join(tex_dir, base_name + ".pdf")
    log_path = os.path.join(tex_dir, base_name + ".log")
    if engine is None:
        return CompileResult(False, pdf_path, log_path, NO_ENGINE_MESSAGE)
    if engine.kind == "tectonic":
        return _compile_tectonic(engine, tex_file_path, clean_files)

    try:
        rc = _run_pdflatex(tex_dir, base_name, with_texinputs(os.environ))
    except subprocess.TimeoutExpired:
        if clean_files:
            clean_latex_junk(tex_file_path, keep_log=True)
        return CompileResult(False, pdf_path, log_path,
                             TIMEOUT_MESSAGE.format(secs=PDFLATEX_TIMEOUT))
    except FileNotFoundError:
        return CompileResult(False, pdf_path, log_path,
                             "pdflatex was not found. Install a TeX distribution "
                             "(MiKTeX, MacTeX or TeX Live) and make sure it is on PATH.")
    except OSError as e:
        return CompileResult(False, pdf_path, log_path, f"Could not run pdflatex: {e}")

    if rc == 0:
        if clean_files:
            clean_latex_junk(tex_file_path, keep_log=False)
        return CompileResult(True, pdf_path, log_path)

    if clean_files:
        clean_latex_junk(tex_file_path, keep_log=True)
    err = None
    try:
        err = first_tex_error_line(Path(log_path).read_text(encoding="utf-8", errors="ignore"))
    except OSError:
        pass
    return CompileResult(False, pdf_path, log_path, err or "pdflatex failed")
