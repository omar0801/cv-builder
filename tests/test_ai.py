import json
import os
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

try:
    import pydantic  # noqa: F401
    import anthropic  # noqa: F401
    HAVE_DEPS = True
except ImportError:
    HAVE_DEPS = False

if HAVE_DEPS:
    from src import ai


class FakeClient:
    """Stands in for anthropic.Anthropic: records the request, returns a canned answer."""

    def __init__(self, parsed=None, stop_reason="end_turn"):
        self.calls = []
        response = SimpleNamespace(parsed_output=parsed, stop_reason=stop_reason)

        def parse(**kwargs):
            self.calls.append(kwargs)
            return response
        self.beta = SimpleNamespace(messages=SimpleNamespace(parse=parse))


@unittest.skipUnless(HAVE_DEPS, "anthropic and pydantic are not installed")
class AITests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        (root / "modules").mkdir()
        (root / "modules" / "skills.tex").write_text("Python, LaTeX", encoding="utf-8")
        self.projects = []
        for name in ("Robot Arm", "Web Shop", "Compiler"):
            f = root / f"{name}.tex"
            f.write_text(f"\\item {name} details", encoding="utf-8")
            self.projects.append({"name": name, "path": str(f)})
        p = mock.patch("src.paths.rpath", side_effect=lambda *parts: root.joinpath(*parts))
        p.start()
        self.addCleanup(p.stop)
        self.addCleanup(self.tmp.cleanup)

    def suggestion(self, ids=("P3", "P1"), summary="Engineer with Python.", letter="Para one.\n\nPara two."):
        return ai.Suggestion(projects=[ai.ProjectPick(id=i, reason=f"fits {i}") for i in ids],
                             summary=summary, cover_letter=letter, notes="")

    def test_suggest_maps_ids_to_projects_in_order(self):
        client = FakeClient(self.suggestion(ids=("P3", "p1", "P9", "P3")))
        res = ai.suggest("Acme", "Engineer", "We need Python.", self.projects, client=client)
        self.assertEqual(res.project_paths, [self.projects[2]["path"], self.projects[0]["path"]])
        self.assertEqual(res.reasons, {"Compiler": "fits P3", "Robot Arm": "fits p1"})
        self.assertEqual(res.cover_letter, "Para one.\n\nPara two.")

    def test_request_shape(self):
        client = FakeClient(self.suggestion())
        ai.suggest("Acme", "Engineer", "We need Python.", self.projects, model="claude-haiku-5-5", client=client)
        call = client.calls[0]
        self.assertEqual(call["model"], "claude-haiku-5-5")
        self.assertIs(call["output_format"], ai.Suggestion)
        self.assertEqual(call["fallbacks"], "default")
        msg = call["messages"][0]["content"]
        for needle in ('<project id="P2" name="Web Shop">', "Python, LaTeX", 'company="Acme"', "We need Python."):
            self.assertIn(needle, msg)

    def test_unknown_model_falls_back_to_default(self):
        client = FakeClient(self.suggestion())
        ai.suggest("Acme", "Engineer", "Text", self.projects, model="gpt-whatever", client=client)
        self.assertEqual(client.calls[0]["model"], ai.DEFAULT_MODEL)

    def test_dashes_removed(self):
        client = FakeClient(self.suggestion(summary="Builder \u2014 of things \u2013 fast."))
        res = ai.suggest("Acme", "Engineer", "Text", self.projects, client=client)
        self.assertNotIn("\u2014", res.summary)
        self.assertNotIn("\u2013", res.summary)
        self.assertEqual(res.summary, "Builder, of things - fast.")

    def test_refusal_and_cutoff(self):
        for reason, word in (("refusal", "declined"), ("max_tokens", "cut off")):
            with self.assertRaises(ai.AIError) as cm:
                ai.suggest("A", "B", "Text", self.projects, client=FakeClient(None, stop_reason=reason))
            self.assertIn(word, str(cm.exception))

    def test_needs_job_text_and_projects(self):
        with self.assertRaises(ai.AIError):
            ai.suggest("A", "B", "   ", self.projects, client=FakeClient(self.suggestion()))
        with self.assertRaises(ai.AIError):
            ai.suggest("A", "B", "Text", [], client=FakeClient(self.suggestion()))

    def test_no_key(self):
        with mock.patch("src.ai.get_api_key", return_value=""):
            with self.assertRaises(ai.AIError) as cm:
                ai.suggest("A", "B", "Text", self.projects)
        self.assertIn("API key", str(cm.exception))

    def test_long_job_text_is_cut_with_warning(self):
        client = FakeClient(self.suggestion())
        res = ai.suggest("A", "B", "x" * (ai.MAX_JOB_CHARS + 10), self.projects, client=client)
        self.assertTrue(res.warnings)
        self.assertNotIn("x" * (ai.MAX_JOB_CHARS + 1), client.calls[0]["messages"][0]["content"])

    def test_chat_prompt_contains_everything(self):
        prompt = ai.chat_prompt("Acme", "Engineer", "We need Python.", self.projects)
        for needle in ("```json", '"cover_letter"', '<project id="P3" name="Compiler">', "We need Python."):
            self.assertIn(needle, prompt)

    def test_parse_chat_reply_code_block(self):
        data = {"projects": [{"id": "P2", "reason": "shop"}], "summary": "S.", "cover_letter": "A.\n\nB."}
        reply = "Here you go:\n```json\n" + json.dumps(data, indent=2) + "\n```\nGood luck!"
        res = ai.parse_chat_reply(reply, self.projects)
        self.assertEqual(res.project_paths, [self.projects[1]["path"]])
        self.assertEqual(res.cover_letter, "A.\n\nB.")
        self.assertEqual(res.notes, "")

    def test_parse_chat_reply_bare_json(self):
        data = {"projects": [], "summary": "S.", "cover_letter": "L.", "notes": "Check dates."}
        res = ai.parse_chat_reply(json.dumps(data), self.projects)
        self.assertEqual(res.notes, "Check dates.")

    def test_parse_chat_reply_errors(self):
        for bad in ("no json here", '{"summary": "only this"}', "```json\n{not json}\n```"):
            with self.assertRaises(ai.AIError):
                ai.parse_chat_reply(bad, self.projects)

    def test_html_to_text(self):
        html = ("<html><head><title>x</title><style>p{}</style></head><body><h1>Engineer</h1>"
                "<script>var a=1;</script><p>Build  things &amp; test</p><ul><li>Python</li></ul></body></html>")
        text = ai.html_to_text(html)
        self.assertEqual(text, "Engineer\n\nBuild things & test\n\nPython")

    def _fake_page(self, html):
        resp = mock.MagicMock()
        resp.__enter__.return_value = resp
        resp.read.return_value = html.encode("utf-8")
        resp.headers.get_content_charset.return_value = "utf-8"
        return resp

    def test_fetch_job_text_reads_a_real_posting(self):
        html = "<html><body><h1>Data Engineer</h1><p>" + "Build pipelines with PySpark. " * 40 + "</p></body></html>"
        with mock.patch("urllib.request.urlopen", return_value=self._fake_page(html)):
            text = ai.fetch_job_text("https://example.com/job/1")
        self.assertIn("Data Engineer", text)

    def test_fetch_job_text_javascript_page(self):
        html = "<html><body><div id='app'></div><noscript>Enable JavaScript</noscript></body></html>"
        with mock.patch("urllib.request.urlopen", return_value=self._fake_page(html)):
            with self.assertRaises(ai.AIError) as cm:
                ai.fetch_job_text("https://example.com/job/1")
        self.assertIn("JavaScript", str(cm.exception))

    def test_fetch_job_text_blocked_and_bad_links(self):
        from urllib.error import HTTPError
        err = HTTPError("https://example.com", 403, "Forbidden", {}, None)
        with mock.patch("urllib.request.urlopen", side_effect=err):
            with self.assertRaises(ai.AIError) as cm:
                ai.fetch_job_text("https://example.com/job/1")
        self.assertIn("403", str(cm.exception))
        with self.assertRaises(ai.AIError):
            ai.fetch_job_text("file:///etc/passwd")

    def test_get_api_key_falls_back_to_env(self):
        with mock.patch("src.ai._keyring", return_value=None), \
                mock.patch.dict(os.environ, {"ANTHROPIC_API_KEY": " sk-test "}):
            self.assertEqual(ai.get_api_key(), "sk-test")


if __name__ == "__main__":
    unittest.main()
