import json
import tempfile
import unittest
from datetime import date
from pathlib import Path
from types import SimpleNamespace

from src import compose, material

try:
    import pydantic  # noqa: F401
    import anthropic  # noqa: F401
    HAVE_AI = True
except ImportError:
    HAVE_AI = False

M = material.normalise({
    "details": {"name": "Priya Shah", "email": "priya@example.com", "location": "Leeds"},
    "experience": [{"id": "r1", "title": "Staff Nurse", "organisation": "Northgate", "start": "2021", "end": "now",
                    "achievements": ["Led rounds", "Mentored 6 students", "Cut missed checks by a third"]},
                   {"id": "r2", "title": "Healthcare Assistant", "organisation": "Meadowbank", "achievements": ["Personal care"]}],
    "education": [{"id": "d1", "title": "BSc Nursing", "organisation": "Leeds", "achievements": ["2:1"]}],
    "projects": [{"id": "p1", "title": "Ward newsletter", "achievements": ["Wrote it monthly"]}],
    "skills": ["IV therapy", "SystmOne"], "certifications": ["NMC registered nurse"],
})
JOB = "Staff nurse wanted for an acute ward. " * 10


@unittest.skipUnless(HAVE_AI, "needs pydantic and anthropic")
class TailorTests(unittest.TestCase):
    def setUp(self):
        from src import ai, tailor
        self.ai, self.tailor = ai, tailor

    def reply(self, **over):
        data = {"requirements": [{"text": "NMC", "terms": ["NMC"], "status": "met", "evidence": ["C1"]},
                                 {"text": "Cannulation", "terms": ["cannulation"], "status": "met", "evidence": []}],
                "experience": [{"id": "E1", "achievements": ["E1.3", "E1.1", "E2.1", "E9.9"]}],
                "projects": [{"id": "P1", "achievements": ["P1.1"]}], "volunteering": [{"id": "E1", "achievements": []}],
                "skills": ["systmone", "Juggling"], "summary": "Nurse.", "cover_letter": "Para one.\n\nPara two.", "notes": ""}
        data.update(over)
        return self.tailor.Tailored.model_validate(data)

    def test_library_numbers_everything(self):
        text, ids = self.tailor.library(M)
        self.assertIn("E1 Staff Nurse, Northgate (2021 to now)", text)
        self.assertIn("  E1.2 Mentored 6 students", text)
        self.assertIn("D1 BSc Nursing", text)
        self.assertIn("C1 NMC registered nurse", text)
        self.assertEqual(ids["E2.1"], ("experience", "r2", 0))
        self.assertEqual(ids["K2"], ("skills", None, 1))

    def test_resolve_keeps_only_real_things(self):
        out = self.tailor.resolve(self.reply(), M)
        sel = out["selection"]
        self.assertEqual(sel["experience"]["r1"], [2, 0])  # other roles' and unknown ids dropped
        self.assertEqual(sel["experience"]["r2"], [0])     # a skipped role stays, with its first achievement
        self.assertEqual(sel["projects"], {"p1": [0]})
        self.assertEqual(sel["volunteering"], {})          # an id from the wrong section is ignored
        self.assertEqual(out["skills"], ["SystmOne"])      # library spelling; invented skill dropped
        self.assertEqual(out["requirements"][0]["evidence"], [{"section": "certifications", "entry": None, "index": 0}])
        self.assertEqual(out["requirements"][1]["status"], "missing")  # "met" with no evidence is not believed

    def test_short_job_and_empty_material_refused(self):
        with self.assertRaises(self.ai.AIError):
            self.tailor.chat_prompt("Co", "Role", "too short", M)
        with self.assertRaises(self.ai.AIError):
            self.tailor.chat_prompt("Co", "Role", JOB, material.empty())

    def test_chat_round_trip(self):
        prompt = self.tailor.chat_prompt("Kestrel", "Nurse", JOB, M)
        self.assertIn("Never use em dashes", prompt)
        self.assertIn('<job company="Kestrel" role="Nurse">', prompt)
        reply = "```json\n" + json.dumps(self.reply().model_dump()) + "\n```"
        self.assertEqual(self.tailor.parse_chat_reply(reply, M)["skills"], ["SystmOne"])
        with self.assertRaises(self.ai.AIError):
            self.tailor.parse_chat_reply("no json", M)

    def test_api_route_with_fake_client(self):
        calls = []
        parsed = self.reply()
        client = SimpleNamespace(beta=SimpleNamespace(messages=SimpleNamespace(
            parse=lambda **kw: calls.append(kw) or SimpleNamespace(parsed_output=parsed, stop_reason="end_turn"))))
        out = self.tailor.tailor("Kestrel", "Nurse", JOB, M, client=client)
        self.assertEqual(out["summary"], "Nurse.")
        self.assertIs(calls[0]["output_format"], self.tailor.Tailored)


class ComposeTests(unittest.TestCase):
    def test_cv_has_picked_items_in_order_and_escapes(self):
        m = json.loads(json.dumps(M))
        m["experience"][0]["achievements"][0] = "Cut costs by 50% & more"
        sel = {"experience": {"r1": [2, 0]}, "projects": {}}
        tex = compose.cv_tex(m, sel, "Nurse_1", ["IV therapy"])
        self.assertLess(tex.index("Cut missed checks"), tex.index(r"Cut costs by 50\% \& more"))
        self.assertNotIn("Mentored 6 students", tex)
        self.assertNotIn("Healthcare Assistant", tex)   # not in the selection
        self.assertNotIn("Ward newsletter", tex)
        self.assertIn(r"Nurse\_1", tex)
        self.assertIn("2021 to Present", tex)
        self.assertIn("NoCommon", tex)                 # ligatures off for ATS
        self.assertIn(r"\cvsection{Certifications}", tex)

    def test_letter(self):
        tex = compose.letter_tex(M, "One.\n\nTwo & three.", "Kestrel", today=date(2026, 12, 20))
        self.assertIn("20 December 2026", tex)
        self.assertIn(r"One.\n\nTwo \& three.".replace(r"\n", "\n"), tex)
        self.assertIn("Dear Hiring Manager,", tex)

    def test_ats_check_reads_text(self):
        text = "Priya Shah\nLeeds | priya@example.com\nSummary\nNurse\nExperience\nMentored students\nEducation\nBSc\nSkills\nIV therapy"
        orig = compose.pdf_text
        compose.pdf_text = lambda p: (text, 1)
        try:
            out = compose.ats_check("x.pdf", M, [{"terms": ["mentor", "cannulation"], "status": "partial"}])
        finally:
            compose.pdf_text = orig
        self.assertTrue(all(c["ok"] for c in out["checks"]), out["checks"])
        self.assertEqual([t["found"] for t in out["terms"]], [True, False])


if __name__ == "__main__":
    unittest.main()
