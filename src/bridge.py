"""The Python helper behind the Tauri window.

The Rust shell starts this as a child process and talks to it in JSON lines:
    request:  {"id": 7, "cmd": "read_cv", "args": {"path": "C:/.../cv.pdf"}}
    reply:    {"id": 7, "ok": true, "data": {...}}   or   {"id": 7, "ok": false, "error": "plain message"}
Each request runs on its own thread, so a long Claude call never blocks the others.
Run directly for a manual test:  python -m src.bridge
"""
import base64
import json
import sys
import threading
import traceback
from datetime import datetime
from pathlib import Path

from src import ai, compose, jobs, latex, material, paths, settings, tailor

_out_lock = threading.Lock()


class UserError(Exception):
    """A problem the user can fix; the message is shown as is."""


def _send(msg: dict) -> None:
    line = json.dumps(msg, ensure_ascii=False)
    with _out_lock:
        sys.stdout.write(line + "\n")
        sys.stdout.flush()


# ---- commands ---------------------------------------------------------------

def status(args):
    s = settings.load_settings()
    return {"has_material": material.load() is not None, "has_key": bool(ai.get_api_key()),
            "model": s.get("ai_model"), "models": ai.MODELS, "data_folder": str(paths.data_root())}


def read_cv(args):
    """Read a CV file: its text, and page images when it is a PDF."""
    if "data" in args:  # sent by the window: keep a copy of the original beside the material
        name = Path(args.get("name") or "cv.pdf").name
        folder = paths.data_root() / "imports"
        folder.mkdir(parents=True, exist_ok=True)
        dest = folder / name
        dest.write_bytes(base64.b64decode(args["data"]))
        path = str(dest)
    else:
        path = args["path"]
    try:
        text = material.read_cv(path)
    except material.ImportError_ as e:
        raise UserError(str(e))
    pages = []
    if path.lower().endswith(".pdf"):
        pages = [base64.b64encode(p).decode() for p in material.render_pdf_pages(path)]
    return {"text": text, "pages": pages, "chars": len(text)}


def import_with_key(args):
    model = settings.load_settings().get("ai_model") or ai.DEFAULT_MODEL
    return material.normalise(ai.import_cv(args["text"], model=model))


def import_prompt(args):
    return {"prompt": ai.import_chat_prompt(args["text"])}


def parse_import_reply(args):
    return material.normalise(ai.parse_import_reply(args["reply"]))


def load_material(args):
    data = material.load()
    return {"material": data, "counts": material.counts(data) if data else None}


def save_material(args):
    data = material.save(args["material"])
    return {"material": data, "counts": material.counts(data)}


def save_api_key(args):
    key = (args.get("key") or "").strip()
    if key and not key.startswith("sk-ant-"):
        raise UserError("That does not look like a Claude API key. It starts with sk-ant-.")
    ai.save_api_key(key)
    return {"has_key": bool(key)}


# ---- applications -------------------------------------------------------------

def _material():
    m = material.load()
    if not m:
        raise UserError("Set up your material first.")
    return m


def _model():
    return settings.load_settings().get("ai_model") or ai.DEFAULT_MODEL


def fetch_job(args):
    return {"text": ai.fetch_job_text(args.get("url", ""))}


def tailor_with_key(args):
    return tailor.tailor(args.get("company", ""), args.get("role", ""), args.get("job_text", ""), _material(), model=_model())


def tailor_prompt(args):
    return {"prompt": tailor.chat_prompt(args.get("company", ""), args.get("role", ""), args.get("job_text", ""), _material())}


def parse_tailor_reply(args):
    return tailor.parse_chat_reply(args.get("reply", ""), _material())


def _pages(pdf, width=1000):
    return [base64.b64encode(p).decode() for p in material.render_pdf_pages(pdf, width=width)] if pdf and Path(pdf).exists() else []


def build_documents(args):
    """Write and compile the CV and cover letter for one application, check the CV, save the record."""
    m = _material()
    company, role = (args.get("company") or "").strip(), (args.get("role") or "").strip()
    t = args.get("tailored") or {}
    if not company:
        raise UserError("Add the company name first.")
    if not m["details"].get("name"):
        raise UserError("Add your name in My material first: it goes at the top of the CV.")
    folder = Path(args["folder"]) if args.get("folder") else None
    if folder is None or not folder.is_dir():
        folder = jobs.ensure_unique_folder(paths.jobs_root() / jobs.sanitize_name(company) / jobs.sanitize_name(role or "general"))
        folder.mkdir(parents=True, exist_ok=True)
    prefix = jobs.filename_prefix_from_name(m["details"]["name"])
    cv_tex = folder / f"{prefix}_CV.tex"
    letter_tex = folder / f"{prefix}_Cover_Letter.tex"
    cv_tex.write_text(compose.cv_tex(m, t.get("selection") or {}, t.get("summary", ""), t.get("skills") or []), encoding="utf-8")
    files = {"cv": None, "letter": None}
    res = latex.compile_latex(str(cv_tex), clean_files=True)
    if not res.ok:
        raise UserError(f"The CV could not be typeset: {res.error}")
    files["cv"] = res.pdf_path
    if (t.get("cover_letter") or "").strip():
        letter_tex.write_text(compose.letter_tex(m, t["cover_letter"], company), encoding="utf-8")
        res = latex.compile_latex(str(letter_tex), clean_files=True)
        if not res.ok:
            raise UserError(f"The cover letter could not be typeset: {res.error}")
        files["letter"] = res.pdf_path
    ats = compose.ats_check(files["cv"], m, t.get("requirements") or [])
    if args.get("job_text"):
        (folder / "job-description.txt").write_text(args["job_text"].strip() + "\n", encoding="utf-8")
    record = {"version": 2, "company": company, "role": role, "job_link": args.get("job_link", ""),
              "job_description": args.get("job_text", ""), "candidate_name": m["details"]["name"],
              "created": args.get("created") or datetime.now().isoformat(timespec="seconds"),
              "tailored": t, "files": files, "ats": ats}
    (folder / jobs.APPLICATION_FILE).write_text(json.dumps(record, indent=2, ensure_ascii=False), encoding="utf-8")
    return {"folder": str(folder), "files": files, "ats": ats, "created": record["created"],
            "pages": {"cv": _pages(files["cv"]), "letter": _pages(files["letter"])}}


def list_applications(args):
    out = []
    for a in jobs.list_applications():
        out.append({"folder": a["folder"], "company": a["company"], "role": a["role"], "created": a["created"]})
    return out


def load_application(args):
    folder = Path(args["folder"])
    try:
        rec = json.loads((folder / jobs.APPLICATION_FILE).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        raise UserError("This application could not be opened. Its folder may have been moved.")
    files = rec.get("files") or {}
    rec["folder"] = str(folder)
    rec["pages"] = {"cv": _pages(files.get("cv")), "letter": _pages(files.get("letter"))}
    return rec


def open_path(args):
    p = Path(args.get("path", "")).resolve()
    root = paths.data_root().resolve()
    if root not in p.parents and p != root:
        raise UserError("Only files in your CV Builder folder can be opened.")
    if not p.exists():
        raise UserError("That file is no longer there.")
    paths.open_path(str(p))
    return {}


COMMANDS = {f.__name__: f for f in (status, read_cv, import_with_key, import_prompt, parse_import_reply,
                                     load_material, save_material, save_api_key, fetch_job, tailor_with_key,
                                     tailor_prompt, parse_tailor_reply, build_documents, list_applications,
                                     load_application, open_path)}


def handle(req: dict) -> dict:
    rid = req.get("id")
    fn = COMMANDS.get(req.get("cmd"))
    if fn is None:
        return {"id": rid, "ok": False, "error": f"Unknown command: {req.get('cmd')}"}
    try:
        return {"id": rid, "ok": True, "data": fn(req.get("args") or {})}
    except (UserError, ai.AIError) as e:
        return {"id": rid, "ok": False, "error": str(e)}
    except Exception:
        traceback.print_exc(file=sys.stderr)
        return {"id": rid, "ok": False, "error": "Something went wrong. Try again, and if it keeps happening, restart the app."}


def main():
    paths.ensure_tex_on_path()
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stdin.reconfigure(encoding="utf-8")
    _send({"ready": True})
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except ValueError:
            _send({"id": None, "ok": False, "error": "Bad request"})
            continue
        threading.Thread(target=lambda r=req: _send(handle(r)), daemon=True).start()


if __name__ == "__main__":
    main()
