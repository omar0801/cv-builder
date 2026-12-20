import base64
import json
import tempfile
import unittest
import zipfile
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

from src import material

try:
    import pydantic  # noqa: F401
    import anthropic  # noqa: F401
    HAVE_AI = True
except ImportError:
    HAVE_AI = False

try:
    import pymupdf  # noqa: F401
    HAVE_PDF = True
except ImportError:
    HAVE_PDF = False

FIXTURE = Path(__file__).parent / "fixtures" / "sample-cv-nurse.pdf"
LONG = "Staff Nurse at Northgate Hospital. " * 20


class TempData(unittest.TestCase):
    """Point data_root at a temp folder so nothing is written into the repo."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        p = mock.patch("src.paths.data_root", return_value=self.root)
        p.start()
        self.addCleanup(p.stop)
        self.addCleanup(self.tmp.cleanup)


class NormaliseTests(unittest.TestCase):
    def test_cleans_and_gives_ids(self):
        m = material.normalise({
            "details": {"name": "  Priya   Shah ", "links": ["", "linkedin.com/in/x"]},
            "experience": [{"title": "Staff Nurse", "organisation": "NH", "achievements": ["a", " ", "b"]},
                           {"title": "", "organisation": "", "achievements": []}],
            "skills": ["IV", "iv", " SystmOne "], "flags": [{"where": "x", "message": ""}, {"message": "check"}],
            "unknown": 1,
        })
        self.assertEqual(m["details"]["name"], "Priya Shah")
        self.assertEqual(m["details"]["links"], ["linkedin.com/in/x"])
        self.assertEqual(len(m["experience"]), 1)  # the empty entry is dropped
        self.assertEqual(m["experience"][0]["achievements"], ["a", "b"])
        self.assertEqual(len(m["experience"][0]["id"]), 8)
        self.assertEqual(m["skills"], ["IV", "SystmOne"])
        self.assertEqual(m["flags"], [{"where": "", "message": "check"}])
        self.assertNotIn("unknown", m)

    def test_keeps_existing_ids(self):
        m = material.normalise({"experience": [{"id": "abc", "title": "Nurse"}]})
        self.assertEqual(m["experience"][0]["id"], "abc")

    def test_bad_input_is_empty(self):
        self.assertEqual(material.normalise(None), material.empty())

    def test_counts(self):
        m = material.normalise({"experience": [{"title": "A", "achievements": ["1", "2"]}],
                                "projects": [{"title": "P", "achievements": ["3"]}], "skills": ["x"]})
        self.assertEqual(material.counts(m), {"roles": 1, "achievements": 3, "skills": 1, "flags": 0})


class StoreTests(TempData):
    def test_round_trip(self):
        self.assertIsNone(material.load())
        saved = material.save({"details": {"name": "Priya"}, "skills": ["IV"]})
        self.assertEqual(material.load(), saved)
        self.assertEqual(json.loads((self.root / "material.json").read_text("utf-8"))["skills"], ["IV"])

    def test_corrupt_file_loads_as_none(self):
        (self.root / "material.json").write_text("{not json", "utf-8")
        self.assertIsNone(material.load())


class ReadCVTests(TempData):
    def _docx(self, paragraphs):
        path = self.root / "cv.docx"
        ns = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
        body = "".join(f"<w:p><w:r><w:t>{p}</w:t></w:r></w:p>" for p in paragraphs)
        with zipfile.ZipFile(path, "w") as z:
            z.writestr("word/document.xml", f'<w:document xmlns:w="{ns}"><w:body>{body}</w:body></w:document>')
        return path

    def test_docx(self):
        text = material.read_cv(self._docx(["Priya Shah", LONG]))
        self.assertTrue(text.startswith("Priya Shah\n"))

    def test_text_too_short(self):
        with self.assertRaises(material.ImportError_) as e:
            material.read_cv(self._docx(["Priya"]))
        self.assertIn("scan", str(e.exception))

    def test_old_doc_and_other_types(self):
        for name, words in (("cv.doc", ".docx or PDF"), ("cv.png", "PDF or Word")):
            p = self.root / name
            p.write_bytes(b"x")
            with self.assertRaises(material.ImportError_) as e:
                material.read_cv(p)
            self.assertIn(words, str(e.exception))

    def test_broken_docx(self):
        p = self.root / "cv.docx"
        p.write_bytes(b"not a zip")
        with self.assertRaises(material.ImportError_):
            material.read_cv(p)

    @unittest.skipUnless(HAVE_PDF and FIXTURE.exists(), "needs PyMuPDF and the sample CV")
    def test_pdf_and_pages(self):
        text = material.read_cv(FIXTURE)
        self.assertIn("Northgate Hospital", text)
        pages = material.render_pdf_pages(FIXTURE, width=300)
        self.assertEqual(len(pages), 1)
        self.assertTrue(pages[0].startswith(b"\x89PNG"))


@unittest.skipUnless(HAVE_AI, "needs pydantic and anthropic")
class ImportAITests(unittest.TestCase):
    REPLY = {"details": {"name": "Priya Shah"},
             "experience": [{"title": "Staff Nurse", "organisation": "NH", "start": "2021", "end": "now",
                             "achievements": ["Led rounds"]}],
             "skills": ["IV therapy"], "flags": [{"where": "Staff Nurse, end date", "message": "Check it"}]}

    def setUp(self):
        from src import ai
        self.ai = ai

    def test_parse_chat_reply(self):
        out = self.ai.parse_import_reply("Here you go:\n```json\n" + json.dumps(self.REPLY) + "\n```")
        self.assertEqual(out["experience"][0]["title"], "Staff Nurse")
        self.assertEqual(out["education"], [])

    def test_parse_reply_errors(self):
        for bad in ("no json here", "```json\n{\"details\": 5}\n```"):
            with self.assertRaises(self.ai.AIError):
                self.ai.parse_import_reply(bad)

    def test_prompt_holds_rules_and_cv(self):
        p = self.ai.import_chat_prompt("MY CV TEXT")
        self.assertIn("Never invent", p)
        self.assertIn("<cv>\nMY CV TEXT\n</cv>", p)

    def test_import_with_fake_client(self):
        parsed = self.ai.ImportedCV.model_validate(self.REPLY)
        calls = []

        def parse(**kw):
            calls.append(kw)
            return SimpleNamespace(parsed_output=parsed, stop_reason="end_turn")
        client = SimpleNamespace(beta=SimpleNamespace(messages=SimpleNamespace(parse=parse)))
        out = self.ai.import_cv("cv text", client=client)
        self.assertEqual(out["skills"], ["IV therapy"])
        self.assertIs(calls[0]["output_format"], self.ai.ImportedCV)
        self.assertEqual(calls[0]["model"], self.ai.DEFAULT_MODEL)

    def test_import_cut_off(self):
        client = SimpleNamespace(beta=SimpleNamespace(messages=SimpleNamespace(
            parse=lambda **kw: SimpleNamespace(parsed_output=None, stop_reason="max_tokens"))))
        with self.assertRaises(self.ai.AIError):
            self.ai.import_cv("cv", client=client)


@unittest.skipUnless(HAVE_AI, "needs pydantic and anthropic")
class BridgeTests(TempData):
    def setUp(self):
        super().setUp()
        from src import bridge
        self.bridge = bridge

    def test_unknown_and_errors_are_plain(self):
        self.assertFalse(self.bridge.handle({"id": 1, "cmd": "nope"})["ok"])
        r = self.bridge.handle({"id": 2, "cmd": "save_api_key", "args": {"key": "hello"}})
        self.assertEqual(r, {"id": 2, "ok": False, "error": "That does not look like a Claude API key. It starts with sk-ant-."})

    def test_read_uploaded_docx_keeps_a_copy(self):
        ns = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
        buf = self.root / "src.docx"
        with zipfile.ZipFile(buf, "w") as z:
            z.writestr("word/document.xml", f'<w:document xmlns:w="{ns}"><w:body><w:p><w:r><w:t>{LONG}</w:t></w:r></w:p></w:body></w:document>')
        data = base64.b64encode(buf.read_bytes()).decode()
        r = self.bridge.handle({"id": 3, "cmd": "read_cv", "args": {"name": "../../evil/cv.docx", "data": data}})
        self.assertTrue(r["ok"], r)
        self.assertEqual(r["data"]["pages"], [])
        self.assertTrue((self.root / "imports" / "cv.docx").exists())  # the name cannot escape the folder

    def test_save_and_load_material(self):
        r = self.bridge.handle({"id": 4, "cmd": "save_material", "args": {"material": {"skills": ["IV"]}}})
        self.assertEqual(r["data"]["counts"]["skills"], 1)
        r = self.bridge.handle({"id": 5, "cmd": "load_material"})
        self.assertEqual(r["data"]["material"]["skills"], ["IV"])


if __name__ == "__main__":
    unittest.main()
