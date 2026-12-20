import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from src import latex


class LatexEscapeTests(unittest.TestCase):
    def test_every_special_character(self):
        expected = {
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
            "<": r"\textless{}",
            ">": r"\textgreater{}",
            "|": r"\textbar{}",
        }
        for ch, out in expected.items():
            with self.subTest(ch=ch):
                self.assertEqual(latex.latex_escape(ch), out)

    def test_single_backslash_not_line_break(self):
        out = latex.latex_escape("a~b^c\\d")
        self.assertEqual(out, "a\\textasciitilde{}b\\textasciicircum{}c\\textbackslash{}d")
        self.assertNotIn("\\\\", out)

    def test_plain_text_unchanged(self):
        self.assertEqual(latex.latex_escape("Hello, World. 100 Société"), "Hello, World. 100 Société")

    def test_mixed_sentence(self):
        self.assertEqual(latex.latex_escape("R&D: 50% of $1M #1"), r"R\&D: 50\% of \$1M \#1")


class PatchCandidateNameTests(unittest.TestCase):
    def _patch(self, text, name):
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "t.tex"
            f.write_text(text, encoding="utf-8")
            latex.patch_candidate_name(str(f), name)
            return f.read_text(encoding="utf-8")

    def test_cv_name(self):
        self.assertEqual(self._patch("\\name{FULL NAME}\n", "Ana & Bo"), "\\name{Ana \\& Bo}\n")

    def test_cover_newcommand(self):
        out = self._patch("\\newcommand{\\candidatename}{Your Name}\n", "Jo_Smith")
        self.assertEqual(out, "\\newcommand{\\candidatename}{Jo\\_Smith}\n")

    def test_empty_name_falls_back(self):
        self.assertEqual(self._patch("\\name{FULL NAME}\n", "  "), "\\name{Candidate}\n")


def _proc(rc):
    return subprocess.CompletedProcess(args=[], returncode=rc)


class CompileLatexTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.tex = os.path.join(self.tmp.name, "doc.tex")
        Path(self.tex).write_text("x", encoding="utf-8")
        # These tests cover the pdflatex path, whatever is installed on this machine.
        patcher = mock.patch("src.latex.find_engine", return_value=latex.Engine("pdflatex", "pdflatex"))
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_success_runs_two_passes_with_timeout(self):
        with mock.patch("src.latex.subprocess.run", return_value=_proc(0)) as run:
            res = latex.compile_latex(self.tex)
        self.assertTrue(res.ok)
        self.assertIsNone(res.error)
        self.assertEqual(run.call_count, 2)
        for call in run.call_args_list:
            self.assertEqual(call.kwargs["timeout"], latex.PDFLATEX_TIMEOUT)
        self.assertTrue(100 <= latex.PDFLATEX_TIMEOUT <= 180)
        self.assertEqual(res.pdf_path, os.path.join(self.tmp.name, "doc.pdf"))

    def test_failed_first_pass_stops(self):
        Path(self.tmp.name, "doc.log").write_text(
            "This is pdfTeX\n./doc.tex:3: Undefined control sequence.\n! Undefined control sequence.\n",
            encoding="utf-8")
        with mock.patch("src.latex.subprocess.run", return_value=_proc(1)) as run:
            res = latex.compile_latex(self.tex)
        self.assertFalse(res.ok)
        self.assertEqual(run.call_count, 1)
        self.assertEqual(res.error, "! Undefined control sequence.")

    def test_failed_without_log(self):
        with mock.patch("src.latex.subprocess.run", return_value=_proc(1)):
            res = latex.compile_latex(self.tex)
        self.assertFalse(res.ok)
        self.assertEqual(res.error, "pdflatex failed")

    def test_timeout_becomes_failed_result(self):
        exc = subprocess.TimeoutExpired(cmd="pdflatex", timeout=latex.PDFLATEX_TIMEOUT)
        with mock.patch("src.latex.subprocess.run", side_effect=exc) as run:
            res = latex.compile_latex(self.tex, clean_files=True)
        self.assertFalse(res.ok)
        self.assertEqual(run.call_count, 1)
        self.assertIn("timed out", res.error)
        self.assertIn("MiKTeX", res.error)
        self.assertIn("install", res.error)

    def test_missing_pdflatex(self):
        with mock.patch("src.latex.subprocess.run", side_effect=FileNotFoundError("pdflatex")):
            res = latex.compile_latex(self.tex)
        self.assertFalse(res.ok)
        self.assertIn("not found", res.error)

    def test_clean_files_on_success_removes_junk(self):
        for ext in (".aux", ".log", ".out"):
            Path(self.tmp.name, "doc" + ext).write_text("j", encoding="utf-8")
        with mock.patch("src.latex.subprocess.run", return_value=_proc(0)):
            res = latex.compile_latex(self.tex, clean_files=True)
        self.assertTrue(res.ok)
        for ext in (".aux", ".log", ".out"):
            self.assertFalse(Path(self.tmp.name, "doc" + ext).exists())


def _tproc(rc, stderr=""):
    return subprocess.CompletedProcess(args=[], returncode=rc, stdout="", stderr=stderr)


class TectonicCompileTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.tex = os.path.join(self.tmp.name, "doc.tex")
        Path(self.tex).write_text("x", encoding="utf-8")
        self.engine = latex.Engine("tectonic", "/opt/tectonic")

    def test_success_single_run_with_search_path(self):
        def fake_run(cmd, **kw):
            Path(self.tmp.name, "doc.pdf").write_bytes(b"%PDF")
            return _tproc(0)
        with mock.patch("src.latex.subprocess.run", side_effect=fake_run) as run:
            res = latex.compile_latex(self.tex, engine=self.engine)
        self.assertTrue(res.ok)
        self.assertEqual(run.call_count, 1)
        cmd = run.call_args.args[0]
        self.assertEqual(cmd[0], "/opt/tectonic")
        self.assertIn("--keep-logs", cmd)
        self.assertTrue(any(c.startswith("search-path=") and c.endswith("base") for c in cmd))
        self.assertEqual(cmd[-1], "doc.tex")
        self.assertEqual(run.call_args.kwargs["timeout"], latex.TECTONIC_TIMEOUT)

    def test_zero_exit_without_pdf_is_failure(self):
        with mock.patch("src.latex.subprocess.run", return_value=_tproc(0)):
            res = latex.compile_latex(self.tex, engine=self.engine)
        self.assertFalse(res.ok)

    def test_error_from_log(self):
        Path(self.tmp.name, "doc.log").write_text("! Undefined control sequence.\n", encoding="utf-8")
        with mock.patch("src.latex.subprocess.run", return_value=_tproc(1, "error: halted")):
            res = latex.compile_latex(self.tex, engine=self.engine)
        self.assertEqual(res.error, "! Undefined control sequence.")

    def test_network_failure_message(self):
        err = "error: failed to download bundle index: error sending request for url"
        with mock.patch("src.latex.subprocess.run", return_value=_tproc(1, err)):
            res = latex.compile_latex(self.tex, engine=self.engine)
        self.assertEqual(res.error, latex.NETWORK_MESSAGE)

    def test_error_line_from_stderr(self):
        with mock.patch("src.latex.subprocess.run", return_value=_tproc(1, "note: x\nerror: something broke")):
            res = latex.compile_latex(self.tex, engine=self.engine)
        self.assertEqual(res.error, "error: something broke")

    def test_timeout(self):
        exc = subprocess.TimeoutExpired(cmd="tectonic", timeout=latex.TECTONIC_TIMEOUT)
        with mock.patch("src.latex.subprocess.run", side_effect=exc):
            res = latex.compile_latex(self.tex, engine=self.engine)
        self.assertFalse(res.ok)
        self.assertIn("timed out", res.error)


class FindEngineTests(unittest.TestCase):
    def _find(self, bundled=None, which=None, forced=""):
        which = which or {}
        env = {"CVBUILDER_TEX_ENGINE": forced} if forced else {}
        with mock.patch("src.latex.bundled_tectonic", return_value=Path(bundled) if bundled else None), \
             mock.patch("src.latex.shutil.which", side_effect=lambda n: which.get(n)), \
             mock.patch.dict(os.environ, env, clear=False):
            if not forced:
                os.environ.pop("CVBUILDER_TEX_ENGINE", None)
            return latex.find_engine()

    def test_bundled_tectonic_wins(self):
        e = self._find(bundled="/b/tectonic", which={"pdflatex": "/usr/bin/pdflatex"})
        self.assertEqual((e.kind, e.exe), ("tectonic", str(Path("/b/tectonic"))))

    def test_pdflatex_before_path_tectonic(self):
        e = self._find(which={"pdflatex": "/usr/bin/pdflatex", "tectonic": "/usr/bin/tectonic"})
        self.assertEqual(e.kind, "pdflatex")

    def test_path_tectonic_last(self):
        e = self._find(which={"tectonic": "/usr/bin/tectonic"})
        self.assertEqual((e.kind, e.exe), ("tectonic", "/usr/bin/tectonic"))

    def test_none(self):
        self.assertIsNone(self._find())
        with mock.patch("src.latex.find_engine", return_value=None):
            res = latex.compile_latex(os.path.join(tempfile.gettempdir(), "x.tex"))
        self.assertFalse(res.ok)
        self.assertEqual(res.error, latex.NO_ENGINE_MESSAGE)

    def test_forced_pdflatex(self):
        e = self._find(bundled="/b/tectonic", which={"pdflatex": "/usr/bin/pdflatex"}, forced="pdflatex")
        self.assertEqual(e.kind, "pdflatex")

    def test_forced_missing_is_none(self):
        self.assertIsNone(self._find(bundled="/b/tectonic", forced="pdflatex"))


class FirstErrorLineTests(unittest.TestCase):
    def test_finds_bang_line(self):
        self.assertEqual(latex.first_tex_error_line("ok\n! LaTeX Error: File `x.sty' not found.\n"),
                         "! LaTeX Error: File `x.sty' not found.")

    def test_none_when_clean(self):
        self.assertIsNone(latex.first_tex_error_line("all good\nOutput written"))


if __name__ == "__main__":
    unittest.main()
