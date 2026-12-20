"""Run the new window in any browser, against the real Python helper, without Tauri.

    python -m src.devserver            then open http://127.0.0.1:5180/
    http://127.0.0.1:5180/?demo=review shows a step filled with sample data (Priya Shah, a nurse)

For development and screenshots only; the app itself talks to src.bridge through Tauri.
"""
import json
import sys
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer

from src import bridge, material, paths

UI = paths.DEV_ROOT / "app" / "ui"
SAMPLE_PDF = paths.DEV_ROOT / "tests" / "fixtures" / "sample-cv-nurse.pdf"

SAMPLE = {
    "details": {"name": "Priya Shah", "email": "priya.shah@example.com", "phone": "", "location": "Leeds", "links": []},
    "experience": [
        {"title": "Staff Nurse", "organisation": "Northgate Hospital", "start": "Mar 2021", "end": "now",
         "achievements": ["Led medication rounds for a 28-bed acute medical ward",
                          "Mentored 6 student nurses through their placements",
                          "Cut missed observations by a third with a new handover checklist"]},
        {"title": "Healthcare Assistant", "organisation": "Meadowbank Care Home", "start": "2018", "end": "",
         "achievements": ["Personal care, observations and record keeping for 40 residents"]},
    ],
    "education": [{"title": "BSc Adult Nursing", "organisation": "University of Leeds", "start": "2018", "end": "2021",
                   "achievements": ["2:1"]}],
    "skills": ["Medication administration", "IV therapy", "Patient assessment", "SystmOne", "Mentoring"],
    "certifications": ["NMC registered nurse"], "languages": ["Gujarati (fluent)"],
    "flags": [{"where": "Healthcare Assistant, end date", "message": "The end date was unreadable in your CV."}],
}


SAMPLE_JOB = """Staff Nurse, Acute Medical Unit. Kestrel Valley Hospital (sample data).

We are looking for a registered nurse to join our busy 32-bed acute medical unit. You will assess and
monitor acutely unwell patients, give medicines safely including IV therapy, and keep accurate records
on our electronic patient record. You will support and mentor students and new starters, and help us
improve how we hand over care between shifts.

Essential: NMC registration. Experience of acute care. Medication administration and IV therapy.
Patient assessment and early warning scores (NEWS2). Clear communication with patients and families.
Desirable: mentoring or practice assessor experience. Experience of quality improvement. Phlebotomy
and cannulation."""

SAMPLE_REPLY = {
    "requirements": [
        {"text": "NMC registration", "terms": ["NMC"], "status": "met", "evidence": ["C1"]},
        {"text": "Acute care experience", "terms": ["acute"], "status": "met", "evidence": ["E1.1"]},
        {"text": "Medicines and IV therapy", "terms": ["IV therapy", "medication"], "status": "met", "evidence": ["E1.1"]},
        {"text": "Patient assessment and NEWS2", "terms": ["patient assessment", "NEWS2"], "status": "partial", "evidence": ["K3"]},
        {"text": "Mentoring students", "terms": ["mentor"], "status": "met", "evidence": ["E1.2"]},
        {"text": "Improving handovers", "terms": ["handover"], "status": "met", "evidence": ["E1.3"]},
        {"text": "Phlebotomy and cannulation", "terms": ["cannulation"], "status": "missing", "evidence": []},
    ],
    "experience": [{"id": "E1", "achievements": ["E1.1", "E1.3", "E1.2"]}, {"id": "E2", "achievements": ["E2.1"]}],
    "projects": [], "volunteering": [],
    "skills": ["IV therapy", "Medication administration", "Patient assessment", "Mentoring", "SystmOne"],
    "summary": "Staff nurse with three years on a 28-bed acute medical ward, giving medicines including IV therapy, "
               "mentoring student nurses and improving how care is handed over between shifts.",
    "cover_letter": "I would like to apply for the Staff Nurse post on your Acute Medical Unit at Kestrel Valley Hospital.\n\n"
                    "For three years I have worked on a 28-bed acute medical ward at Northgate Hospital, where I lead medication "
                    "rounds, including IV therapy, for acutely unwell patients.\n\nYou mention improving handovers between shifts. "
                    "I introduced a handover checklist on my ward that cut missed observations by a third, and I have mentored six "
                    "student nurses through their placements.\n\nI have not yet been trained in cannulation and would welcome the "
                    "chance to learn it with your team. I would be glad to talk about the role.",
    "notes": "The ad asks for cannulation, which is not in your material. If you have done it, add it; if not, the letter says you are keen to learn.",
}


def _demo_tailored(m):
    from src import tailor
    return tailor.resolve(tailor.Tailored.model_validate(SAMPLE_REPLY), m)


def _demo_docs(m, t):
    import tempfile
    from pathlib import Path
    from src import compose, latex
    out = Path(tempfile.gettempdir()) / "cvb-demo"
    out.mkdir(exist_ok=True)
    cv, letter = out / "Shah_Priya_CV.tex", out / "Shah_Priya_Cover_Letter.tex"
    cv.write_text(compose.cv_tex(m, t["selection"], t["summary"], t["skills"]), "utf-8")
    letter.write_text(compose.letter_tex(m, t["cover_letter"], "Kestrel Valley Hospital"), "utf-8")
    for f in (cv, letter):
        latex.compile_latex(str(f), clean_files=True)
    files = {"cv": str(cv.with_suffix(".pdf")), "letter": str(letter.with_suffix(".pdf"))}
    return {"folder": str(out), "files": files, "ats": compose.ats_check(files["cv"], m, t["requirements"]),
            "pages": {"cv": bridge._pages(files["cv"]), "letter": bridge._pages(files["letter"])}}


def demo_state(args):
    step = args.get("step") or "review"
    m = material.normalise(SAMPLE)
    if step in ("job", "match", "docs", "history", "material"):
        a = {"step": "job" if step in ("history", "material") else step, "company": "Kestrel Valley Hospital",
             "role": "Staff Nurse", "link": "", "job": SAMPLE_JOB, "route": "key", "prompt": None, "reply": "",
             "t": None, "folder": None, "files": None, "pages": None, "ats": None, "tab": "cv", "created": None, "stale": False}
        if step in ("match", "docs"):
            a["t"] = _demo_tailored(m)
        if step == "docs":
            a.update(_demo_docs(m, a["t"]))
        return {"mode": "app", "screen": {"history": "history", "material": "material"}.get(step, "new"), "material": m, "A": a}
    state = {"step": step, "material": m, "counts": material.counts(m)}
    if SAMPLE_PDF.exists():
        state["file"] = {"name": SAMPLE_PDF.name, **bridge.read_cv({"path": str(SAMPLE_PDF)})}
    if step in ("import", "import-chat"):
        state.update(step="import", material=None, route="chat" if step == "import-chat" else "key")
    return state


bridge.COMMANDS["demo_state"] = demo_state


class Handler(SimpleHTTPRequestHandler):
    def do_POST(self):
        if self.path != "/api":
            self.send_error(404)
            return
        req = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0))) or b"{}")
        body = json.dumps(bridge.handle(req)).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def log_message(self, *a):
        pass


def main():
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 5180
    server = ThreadingHTTPServer(("127.0.0.1", port), partial(Handler, directory=str(UI)))
    print(f"CV Builder dev server on http://127.0.0.1:{port}/", flush=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
