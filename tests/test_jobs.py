import json
import os
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

from src import jobs


class TempRootMixin:
    """Point jobs_root/data_root at a temp folder so nothing is written into the repo."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        for target, value in (("src.paths.data_root", self.root),
                              ("src.paths.jobs_root", self.root / "jobs")):
            p = mock.patch(target, return_value=value)
            p.start()
            self.addCleanup(p.stop)
        # Never touch the network from tests.
        p = mock.patch("src.jobs.urlopen", side_effect=AssertionError("network used"))
        self.urlopen = p.start()
        self.addCleanup(p.stop)

    def make_project(self, name, body="\\item project\n"):
        f = self.root / "projects_src" / name
        f.parent.mkdir(parents=True, exist_ok=True)
        f.write_text(body, encoding="utf-8")
        return str(f)


class SanitizeNameTests(unittest.TestCase):
    def test_latin(self):
        self.assertEqual(jobs.sanitize_name("Google UK"), "google_uk")
        self.assertEqual(jobs.sanitize_name("  Senior   Data-Engineer "), "senior_data-engineer")

    def test_accented(self):
        self.assertEqual(jobs.sanitize_name("Société Générale"), "societe_generale")
        self.assertEqual(jobs.sanitize_name("Nestlé Müller"), "nestle_muller")

    def test_japanese(self):
        self.assertEqual(jobs.sanitize_name("グーグル株式会社"), "グーグル株式会社")
        self.assertEqual(jobs.sanitize_name("ソニー 東京"), "ソニー_東京")

    def test_punctuation_only(self):
        for s in ("?!...", "", "   ", "<>:\"/\\|?*", None):
            with self.subTest(s=s):
                self.assertEqual(jobs.sanitize_name(s), "untitled")

    def test_invalid_filename_chars_removed(self):
        out = jobs.sanitize_name('A/B\\C:D*E?F"G<H>I|J')
        self.assertEqual(out, "abcdefghij")

    def test_windows_reserved_name(self):
        self.assertEqual(jobs.sanitize_name("CON"), "con_")


class FilenamePrefixTests(unittest.TestCase):
    def test_last_first(self):
        self.assertEqual(jobs.filename_prefix_from_name("jane mary doe"), "Doe_Jane")

    def test_single_name(self):
        self.assertEqual(jobs.filename_prefix_from_name("Prince"), "Prince_Prince")

    def test_accented(self):
        self.assertEqual(jobs.filename_prefix_from_name("Zoë Müller"), "Müller_Zoë")

    def test_empty(self):
        self.assertEqual(jobs.filename_prefix_from_name(""), "Candidate")
        self.assertEqual(jobs.filename_prefix_from_name(None), "Candidate")
        self.assertEqual(jobs.filename_prefix_from_name("123 !!"), "Candidate")


class CopyTexIntoProjectsTests(TempRootMixin, unittest.TestCase):
    def setUp(self):
        super().setUp()
        self.proj_dir = self.root / "modules" / "projects"
        p = mock.patch("src.jobs.projects_dir", return_value=self.proj_dir)
        p.start()
        self.addCleanup(p.stop)

    def test_copies_new_file(self):
        src = Path(self.make_project("My Project.tex"))
        dest = jobs.copy_tex_into_projects(src)
        self.assertEqual(dest.parent, self.proj_dir)
        self.assertEqual(dest.name, "my_project.tex")
        self.assertEqual(dest.read_bytes(), src.read_bytes())

    def test_same_file_twice_returns_existing(self):
        src = Path(self.make_project("proj.tex"))
        first = jobs.copy_tex_into_projects(src)
        second = jobs.copy_tex_into_projects(src)
        self.assertEqual(first.resolve(), second.resolve())
        self.assertEqual(len(list(self.proj_dir.glob("*.tex"))), 1)

    def test_identical_bytes_under_other_name_returns_existing(self):
        first = jobs.copy_tex_into_projects(Path(self.make_project("a.tex", "same")))
        second = jobs.copy_tex_into_projects(Path(self.make_project("b.tex", "same")))
        self.assertEqual(first.resolve(), second.resolve())

    def test_different_content_same_name_gets_new_name(self):
        first = jobs.copy_tex_into_projects(Path(self.make_project("p.tex", "one")))
        (self.root / "projects_src" / "p.tex").write_text("two", encoding="utf-8")
        second = jobs.copy_tex_into_projects(self.root / "projects_src" / "p.tex")
        self.assertNotEqual(first, second)
        self.assertEqual(second.name, "p_1.tex")


class FetchJobLinkTests(TempRootMixin, unittest.TestCase):
    def test_non_http_schemes_are_not_fetched(self):
        for link in ("file:///etc/passwd", "ftp://example.com/x", "javascript:alert(1)", "example.com/job"):
            with self.subTest(link=link):
                self.assertIsNone(jobs.fetch_job_link_html(link, self.root))
        self.urlopen.assert_not_called()

    def test_empty_link(self):
        self.assertIsNone(jobs.fetch_job_link_html("", self.root))
        self.urlopen.assert_not_called()

    def test_https_is_fetched(self):
        resp = mock.MagicMock()
        resp.__enter__.return_value.read.return_value = b"<html>job</html>"
        self.urlopen.side_effect = None
        self.urlopen.return_value = resp
        dest = jobs.fetch_job_link_html("https://example.com/job", self.root)
        self.assertEqual(dest.read_bytes(), b"<html>job</html>")


class BuildApplicationTests(TempRootMixin, unittest.TestCase):
    def request(self, **kw):
        base = dict(company="Société Générale", role="Data Engineer", job_link="",
                    candidate_name="Jane O'Doe & Co", summary="I love R&D: 100% #1 ~fast_",
                    project_paths=[], compile_cv=False, compile_cover=False)
        base.update(kw)
        return jobs.BuildRequest(**base)

    def test_cv_end_to_end_without_compile(self):
        p1 = self.make_project("alpha.tex")
        p2 = self.make_project("beta.tex")
        folders = []
        res = jobs.build_application(self.request(project_paths=[p1, p2]), on_folder=folders.append)

        job = Path(res.job_folder)
        self.assertEqual(folders, [str(job)])
        self.assertEqual(job, self.root / "jobs" / "societe_generale" / "data_engineer")
        self.assertIsNone(res.cv_pdf)
        cv = Path(res.cv_tex)
        self.assertEqual(cv.name, "Co_Jane_CV.tex")
        text = cv.read_text(encoding="utf-8")
        self.assertIn(r"I love R\&D: 100\% \#1 \textasciitilde{}fast\_", text)
        self.assertIn("\\input{" + Path(p1).as_posix() + "}", text)
        self.assertIn("\\input{" + Path(p2).as_posix() + "}", text)
        self.assertIn(r"\name{Jane O'Doe \& Co}", text)
        self.assertNotIn("FULL NAME", text)
        self.assertNotIn(jobs.SUMMARY_MARKER, text)
        self.assertNotIn(jobs.PROJECTS_MARKER, text)

        record = json.loads((job / jobs.APPLICATION_FILE).read_text(encoding="utf-8"))
        self.assertEqual(record["company"], "Société Générale")
        self.assertEqual(record["project_paths"], [p1, p2])
        self.assertIn("created", record)
        self.assertEqual(res.warnings, [])

    def test_raw_summary_not_escaped(self):
        res = jobs.build_application(self.request(summary=r"\textbf{Bold} 50\%", raw_summary=True,
                                                  project_paths=[self.make_project("a.tex")]))
        self.assertIn(r"\textbf{Bold} 50\%", Path(res.cv_tex).read_text(encoding="utf-8"))

    def test_cover_letter_gets_escaped_name(self):
        res = jobs.build_application(self.request(make_cv=False, make_cover=True,
                                                  cover_body="Dear team & co, 10% better."))
        self.assertIsNone(res.cv_tex)
        text = Path(res.cover_tex).read_text(encoding="utf-8")
        self.assertNotIn("Your Name", text)
        self.assertIn(r"\newcommand{\candidatename}{Jane O'Doe \& Co}", text)
        self.assertEqual(text.count(r"\candidatename"), 3)  # definition, header, signature
        self.assertIn(r"Dear team \& co, 10\% better.", text)
        self.assertNotIn(jobs.COVER_MARKER, text)

    def test_empty_job_link_works_and_skips_fetch(self):
        res = jobs.build_application(self.request(job_link="", project_paths=[self.make_project("a.tex")]))
        self.assertFalse((Path(res.job_folder) / "job-posting.html").exists())
        self.urlopen.assert_not_called()

    def test_job_posting_fetched_after_documents(self):
        seen = {}

        def fake_fetch(link, folder):
            seen["cv_exists"] = any(Path(folder).glob("*_CV.tex"))
            seen["cover_exists"] = any(Path(folder).glob("*_Cover_Letter.tex"))
            return None

        steps = []
        with mock.patch("src.jobs.fetch_job_link_html", side_effect=fake_fetch) as f:
            jobs.build_application(self.request(job_link="https://example.com/j", make_cover=True,
                                                cover_body="Hi", project_paths=[self.make_project("a.tex")]),
                                   progress=steps.append)
        f.assert_called_once()
        self.assertEqual(seen, {"cv_exists": True, "cover_exists": True})
        self.assertIn("Building CV...", steps)
        self.assertGreater(len(steps), steps.index("Building cover letter...") + 1)

    def test_missing_project_raises_build_error_without_folder(self):
        missing = str(self.root / "nope.tex")
        folders = []
        with self.assertRaises(jobs.BuildError) as ctx:
            jobs.build_application(self.request(project_paths=[missing]), on_folder=folders.append)
        self.assertIn("Project file not found", str(ctx.exception))
        self.assertIn(missing, str(ctx.exception))
        self.assertIsNone(ctx.exception.log_path)
        self.assertEqual(folders, [])
        self.assertFalse((self.root / "jobs").exists())

    def test_compile_failure_raises_build_error_with_log(self):
        from src import latex
        fail = latex.CompileResult(False, "x.pdf", "x.log", "! Undefined control sequence.")
        with mock.patch("src.latex.compile_latex", return_value=fail):
            with self.assertRaises(jobs.BuildError) as ctx:
                jobs.build_application(self.request(compile_cv=True,
                                                    project_paths=[self.make_project("a.tex")]))
        self.assertEqual(ctx.exception.log_path, "x.log")
        self.assertIn("Undefined control sequence", str(ctx.exception))

    def test_second_build_gets_unique_folder(self):
        r1 = jobs.build_application(self.request(make_cv=False))
        r2 = jobs.build_application(self.request(make_cv=False))
        self.assertNotEqual(r1.job_folder, r2.job_folder)
        self.assertTrue(r2.job_folder.endswith("data_engineer_1"))


class ListApplicationsTests(TempRootMixin, unittest.TestCase):
    def test_empty_when_no_jobs_folder(self):
        self.assertEqual(jobs.list_applications(), [])

    def test_newest_first_and_legacy_folder(self):
        old_req = jobs.BuildRequest(company="Old Co", role="Dev")
        new_req = jobs.BuildRequest(company="New Co", role="Lead")
        for req, created in ((old_req, "2024-01-01T09:00:00"), (new_req, "2025-06-01T09:00:00")):
            folder = self.root / "jobs" / jobs.sanitize_name(req.company) / jobs.sanitize_name(req.role)
            folder.mkdir(parents=True)
            jobs.save_application_record(folder, req)
            rec = json.loads((folder / jobs.APPLICATION_FILE).read_text(encoding="utf-8"))
            rec["created"] = created
            (folder / jobs.APPLICATION_FILE).write_text(json.dumps(rec), encoding="utf-8")

        legacy = self.root / "jobs" / "legacy_co" / "analyst"
        legacy.mkdir(parents=True)
        stamp = time.mktime((2023, 3, 1, 12, 0, 0, 0, 0, -1))
        os.utime(legacy, (stamp, stamp))

        items = jobs.list_applications()
        self.assertEqual([i["company"] for i in items], ["New Co", "Old Co", "legacy_co"])
        self.assertEqual(items[0]["created"], "2025-06-01T09:00:00")
        self.assertEqual(items[0]["request"], new_req)
        self.assertEqual(items[0]["folder"], str(self.root / "jobs" / "new_co" / "lead"))
        self.assertIsNone(items[2]["request"])
        self.assertEqual(items[2]["role"], "analyst")
        for item in items:
            self.assertEqual(set(item), {"folder", "company", "role", "created", "request"})

    def test_corrupt_record_is_listed_without_request(self):
        folder = self.root / "jobs" / "acme" / "dev"
        folder.mkdir(parents=True)
        (folder / jobs.APPLICATION_FILE).write_text("{broken", encoding="utf-8")
        items = jobs.list_applications()
        self.assertEqual(len(items), 1)
        self.assertIsNone(items[0]["request"])


if __name__ == "__main__":
    unittest.main()
