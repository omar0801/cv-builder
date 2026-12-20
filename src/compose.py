"""Write the CV and cover letter as LaTeX from the user's material, then check the PDF like an ATS.

The Classic template: one column, standard headings, no tables or text boxes, ligatures off
and a Unicode text layer, so applicant tracking systems read the words exactly as written.
"""
from __future__ import annotations

import re
from datetime import date

from src import latex

HEADINGS = {"summary": "Summary", "experience": "Experience", "education": "Education", "skills": "Skills",
            "projects": "Projects", "volunteering": "Volunteering", "certifications": "Certifications",
            "languages": "Languages"}

PREAMBLE = r"""\documentclass[10pt,a4paper]{article}
\usepackage[top=1.5cm,bottom=1.5cm,left=1.8cm,right=1.8cm]{geometry}
\usepackage{iftex}
\ifXeTeX
  \usepackage{fontspec}
  \setmainfont{texgyrepagella}[Extension=.otf, UprightFont=*-regular, BoldFont=*-bold,
    ItalicFont=*-italic, BoldItalicFont=*-bolditalic, Ligatures={TeX,NoCommon}]
\else
  \usepackage[T1]{fontenc}
  \usepackage[utf8]{inputenc}
  \usepackage{tgpagella}
  \input{glyphtounicode}\pdfgentounicode=1
  \usepackage{microtype}\DisableLigatures{encoding = *, family = *}
\fi
\usepackage[hidelinks]{hyperref}
\usepackage{enumitem}
\setlist[itemize]{leftmargin=1.1em, itemsep=1pt, topsep=2pt, parsep=0pt, label={\small\textbullet}}
\pagestyle{empty}
\setlength{\parindent}{0pt}
\linespread{1.06}
\newcommand{\cvsection}[1]{\par\vspace{9pt}{\large\bfseries #1}\par\vspace{2pt}\hrule height 0.5pt\vspace{5pt}}
\newcommand{\cventry}[3]{\par\vspace{4pt}\textbf{#1}\if\relax\detokenize{#2}\relax\else, #2\fi\hfill #3\par}
"""


def esc(text: str) -> str:
    return latex.latex_escape(latex.normalize_quotes(re.sub(r"\s+", " ", str(text or "")).strip()))


def _dates(e: dict) -> str:
    s, t = e.get("start", "").strip(), e.get("end", "").strip()
    if t.lower() in ("now", "present", "current"):
        t = "Present"
    return f"{s} to {t}" if s and t else s or t


def contact_line(d: dict) -> str:
    bits = [esc(d.get(k)) for k in ("location", "email", "phone") if d.get(k)]
    bits += [esc(x) for x in d.get("links") or []]
    return r" \quad\textbar\quad ".join(bits)


def _entries(entries: list[dict], picks: dict | None, inline: bool = False) -> list[str]:
    """Entries in material order; with picks, only picked entries and their picked achievements in order."""
    out = []
    for e in entries:
        if picks is not None and e["id"] not in picks:
            continue
        ach = e.get("achievements", [])
        chosen = [ach[i] for i in picks[e["id"]] if 0 <= i < len(ach)] if picks is not None else ach
        out.append(rf"\cventry{{{esc(e.get('title'))}}}{{{esc(e.get('organisation'))}}}{{{esc(_dates(e))}}}")
        if chosen and inline:
            out.append(r"\par " + esc("; ".join(chosen)))
        elif chosen:
            out.append(r"\begin{itemize}" + "".join(rf"\item {esc(a)}" for a in chosen) + r"\end{itemize}")
    return out


def cv_tex(m: dict, sel: dict, summary: str, skills: list[str]) -> str:
    d = m["details"]
    body = [r"\begin{center}", rf"{{\LARGE\bfseries {esc(d.get('name'))}}}\par\vspace{{4pt}}", contact_line(d),
            r"\end{center}"]
    if summary.strip():
        body += [rf"\cvsection{{{HEADINGS['summary']}}}", esc(summary)]
    exp = _entries(m.get("experience", []), sel.get("experience", {}))
    if exp:
        body += [rf"\cvsection{{{HEADINGS['experience']}}}", *exp]
    edu = _entries(m.get("education", []), None, inline=True)
    if edu:
        body += [rf"\cvsection{{{HEADINGS['education']}}}", *edu]
    if skills:
        body += [rf"\cvsection{{{HEADINGS['skills']}}}", ", ".join(esc(s) for s in skills)]
    for sec in ("projects", "volunteering"):
        items = _entries(m.get(sec, []), sel.get(sec, {}))
        if items:
            body += [rf"\cvsection{{{HEADINGS[sec]}}}", *items]
    for key in ("certifications", "languages"):
        if m.get(key):
            body += [rf"\cvsection{{{HEADINGS[key]}}}", ", ".join(esc(s) for s in m[key])]
    return PREAMBLE + "\\begin{document}\n" + "\n".join(body) + "\n\\end{document}\n"


def letter_tex(m: dict, body: str, company: str, today: date | None = None) -> str:
    d = m["details"]
    today = today or date.today()
    when = f"{today.day} {today:%B %Y}"
    paras = [esc(p) for p in re.split(r"\n\s*\n", body.strip()) if p.strip()]
    head = [esc(d.get("name"))] + [esc(d.get(k)) for k in ("location", "email", "phone") if d.get(k)]
    return (PREAMBLE.replace("[10pt,a4paper]", "[11pt,a4paper]").replace("left=1.8cm,right=1.8cm", "left=2.4cm,right=2.4cm")
            .replace("top=1.5cm", "top=2.2cm")
            + "\\begin{document}\n\\setlength{\\parskip}{0.9em}\n"
            + "\\begin{flushright}\n" + "\\\\\n".join(head) + f"\\\\[0.6em]\n{when}\n\\end{{flushright}}\n\n"
            + (f"{esc(company)}\n\n" if company.strip() else "")
            + "Dear Hiring Manager,\n\n" + "\n\n".join(paras)
            + f"\n\nKind regards,\\\\\n{esc(d.get('name'))}\n\\end{{document}}\n")


# ---- reading the PDF back, as an applicant tracking system would ------------------

LIGATURES = re.compile("[\ufb00-\ufb06]")


def pdf_text(path) -> tuple[str, int]:
    try:
        import pymupdf as fitz
    except ImportError:
        import fitz
    with fitz.open(path) as doc:
        return "\n".join(p.get_text("text") for p in doc), doc.page_count


def ats_check(cv_pdf, m: dict, requirements: list[dict]) -> dict:
    """Plain checks on the text a machine reads from the CV, and which of the ad's terms it contains."""
    text, pages = pdf_text(cv_pdf)
    flat = re.sub(r"\s+", " ", text)
    low = flat.lower()
    d = m["details"]
    checks = []

    def add(ok, label, detail=""):
        checks.append({"ok": bool(ok), "label": label, "detail": detail})

    first = text.strip().splitlines()[0].strip() if text.strip() else ""
    add(d.get("name") and first.lower() == d["name"].lower(), "Your name is the first line",
        "" if first.lower() == (d.get("name") or "").lower() else f"A machine reads the first line as \u201c{first[:40]}\u201d.")
    add(not d.get("email") or d["email"].lower() in low, "Email can be read",
        "" if d.get("email") else "Add your email in My material.")
    found = [h for h in HEADINGS.values() if re.search(rf"(^|\n){h}\s*(\n|$)", text)]
    add(len(found) >= 3, "Standard section headings", ", ".join(found))
    add(not LIGATURES.search(text), "Text copies out letter for letter",
        "" if not LIGATURES.search(text) else "Some letter pairs are joined and may be misread.")
    add(pages <= 2, f"{pages} page{'s' if pages != 1 else ''}", "" if pages <= 2 else "Most employers expect one or two pages.")

    terms = []
    for r in requirements:
        for t in r.get("terms", []):
            # Whole words, allowing endings: "mentor" matches "mentored" and "mentoring".
            hit = re.search(rf"(?<![a-z0-9]){re.escape(t.lower())}", low) is not None
            terms.append({"term": t, "found": hit, "status": r.get("status", "")})
    return {"checks": checks, "terms": terms, "pages": pages, "words": len(flat.split())}
