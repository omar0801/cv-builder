import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from src import settings


class SettingsTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        p = mock.patch("src.paths.data_root", return_value=Path(self.tmp.name))
        p.start()
        self.addCleanup(p.stop)

    def test_defaults_when_missing(self):
        self.assertEqual(settings.load_settings(), {"candidate_name": ""})

    def test_round_trip(self):
        settings.save_settings({"candidate_name": "Zoë Ångström", "junk": 1})
        self.assertEqual(settings.load_settings()["candidate_name"], "Zoë Ångström")
        stored = json.loads(Path(self.tmp.name, "settings.json").read_text(encoding="utf-8"))
        self.assertNotIn("junk", stored)

    def test_corrupt_file_gives_defaults(self):
        Path(self.tmp.name, "settings.json").write_text("{not json", encoding="utf-8")
        self.assertEqual(settings.load_settings()["candidate_name"], "")


if __name__ == "__main__":
    unittest.main()
