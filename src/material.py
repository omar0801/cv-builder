"""The user's material: everything they have done, from which each CV is picked.

Stored as one JSON file, material.json, in the data folder. Organised by what
people in any role have: work experience with achievements, education, skills,
certifications, and optional projects, volunteering and languages. Nothing
here needs Tkinter, LaTeX or the network.
"""
import json
import re
import uuid
import zipfile
from pathlib import Path
from xml.etree import ElementTree

from src import paths

SECTIONS = ("experience", "education", "projects", "volunteering")
LISTS = ("skills", "certifications", "languages")
DETAIL_KEYS = ("name", "email", "phone", "location", "links")
MAX_IMPORT_CHARS = 40_000   # a CV longer than this is cut before it goes to Claude
MIN_IMPORT_CHARS = 200      # less than this means the file had no readable text


class ImportError_(Exception):
    """A CV file could not be read. The message says why and what to do."""


def empty() -> dict:
    return {"version": 1, "details": {k: ([] if k == "links" else "") for k in DETAIL_KEYS},
            **{k: [] for k in SECTIONS}, **{k: [] for k in LISTS}, "flags": []}


def material_file() -> Path:
    return paths.data_root() / "material.json"


def _text(v) -> str:
    return re.sub(r"\s+", " ", str(v or "")).strip()


def _new_id() -> str:
    return uuid.uuid4().hex[:8]


def normalise(data: dict) -> dict:
    """Return a clean copy: known keys only, strings trimmed, every item with an id."""
    out = empty()
    if not isinstance(data, dict):
        return out
    det = data.get("details") or {}
    for k in DETAIL_KEYS:
        if k == "links":
            out["details"]["links"] = [_text(x) for x in det.get("links") or [] if _text(x)]
        else:
            out["details"][k] = _text(det.get(k))
    for sec in SECTIONS:
        for item in data.get(sec) or []:
            if not isinstance(item, dict):
                continue
            clean = {k: _text(v) for k, v in item.items() if k not in ("id", "achievements") and not isinstance(v, (list, dict))}
            clean["achievements"] = [_text(a) for a in item.get("achievements") or [] if _text(a)]
            clean["id"] = _text(item.get("id")) or _new_id()
            if any(v for k, v in clean.items() if k != "id"):
                out[sec].append(clean)
    for lst in LISTS:
        seen = set()
        for x in data.get(lst) or []:
            t = _text(x)
            if t and t.lower() not in seen:
                seen.add(t.lower())
                out[lst].append(t)
    for f in data.get("flags") or []:
        if isinstance(f, dict) and _text(f.get("message")):
            out["flags"].append({"where": _text(f.get("where")), "message": _text(f.get("message"))})
    return out


def load() -> dict | None:
    """The saved material, or None if Setup has not been done yet."""
    f = material_file()
    if not f.is_file():
        return None
    try:
        return normalise(json.loads(f.read_text(encoding="utf-8")))
    except (OSError, ValueError):
        return None


def save(data: dict) -> dict:
    data = normalise(data)
    f = material_file()
    f.parent.mkdir(parents=True, exist_ok=True)
    tmp = f.with_suffix(".tmp")
    tmp.write_text(json.dumps(data, indent=2, ensure_ascii=False), encoding="utf-8")
    tmp.replace(f)
    return data


def counts(data: dict) -> dict:
    return {"roles": len(data["experience"]),
            "achievements": sum(len(i["achievements"]) for s in SECTIONS for i in data[s]),
            "skills": len(data["skills"]), "flags": len(data["flags"])}


# ---- reading an existing CV -------------------------------------------------

def _docx_text(path: Path) -> str:
    ns = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
    try:
        with zipfile.ZipFile(path) as z:
            root = ElementTree.fromstring(z.read("word/document.xml"))
    except (zipfile.BadZipFile, KeyError, ElementTree.ParseError):
        raise ImportError_("This Word file could not be opened. Save it again as .docx or PDF and retry.")
    lines = []
    for para in root.iter(ns + "p"):
        parts = []
        for node in para.iter():
            if node.tag == ns + "t" and node.text:
                parts.append(node.text)
            elif node.tag in (ns + "tab",):
                parts.append("\t")
            elif node.tag in (ns + "br", ns + "cr"):
                parts.append("\n")
        lines.append("".join(parts))
    return "\n".join(lines)


def _pdf_text(path: Path) -> str:
    try:
        import pymupdf as fitz
    except ImportError:  # older PyMuPDF (Intel Macs)
        import fitz
    try:
        with fitz.open(path) as doc:
            return "\n".join(page.get_text("text") for page in doc)
    except Exception:
        raise ImportError_("This PDF could not be opened. If it has a password, save a copy without one.")


def read_cv(path) -> str:
    """Plain text of a CV file (PDF, Word .docx, or text). Raises ImportError_ with a fix."""
    path = Path(path)
    ext = path.suffix.lower()
    if ext == ".pdf":
        text = _pdf_text(path)
    elif ext == ".docx":
        text = _docx_text(path)
    elif ext in (".txt", ".md"):
        text = path.read_text(encoding="utf-8", errors="replace")
    elif ext == ".doc":
        raise ImportError_("Old .doc files cannot be read. Open it in Word and save as .docx or PDF.")
    else:
        raise ImportError_("Use a PDF or Word (.docx) file.")
    text = re.sub(r"[ \t]+", " ", text)
    text = re.sub(r"\n\s*\n\s*\n+", "\n\n", text).strip()
    if len(text) < MIN_IMPORT_CHARS:
        raise ImportError_("No text could be read from this file. If it is a scan or a picture, "
                           "export your CV as a PDF from Word or Google Docs instead.")
    return text[:MAX_IMPORT_CHARS]


def render_pdf_pages(path, width: int = 900, max_pages: int = 4) -> list[bytes]:
    """PNG images of the first pages of a PDF, for showing the original beside the parsed fields."""
    try:
        import pymupdf as fitz
    except ImportError:
        import fitz
    out = []
    with fitz.open(Path(path)) as doc:
        for page in list(doc)[:max_pages]:
            zoom = width / page.rect.width
            out.append(page.get_pixmap(matrix=fitz.Matrix(zoom, zoom)).tobytes("png"))
    return out
