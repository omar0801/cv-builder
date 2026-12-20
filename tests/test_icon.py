import unittest
from pathlib import Path

ASSETS = Path(__file__).resolve().parent.parent / "assets"

try:
    from PIL import Image
except ImportError:  # Pillow is a runtime dependency, but keep tests runnable without it
    Image = None


class IconTests(unittest.TestCase):
    def test_icon_files_exist(self):
        # app.spec, the installer and the window all point at these
        for name in ("CVBuilder.ico", "CVBuilder.icns", "icon.png", "icon-32.png"):
            self.assertTrue((ASSETS / name).is_file(), f"{name} missing: run python scripts/make_icon.py")

    @unittest.skipIf(Image is None, "Pillow not installed")
    def test_ico_has_small_and_large_sizes(self):
        with Image.open(ASSETS / "CVBuilder.ico") as ico:
            sizes = ico.info["sizes"]
        for s in (16, 24, 32, 48, 256):
            self.assertIn((s, s), sizes)

    @unittest.skipIf(Image is None, "Pillow not installed")
    def test_icns_has_retina_sizes(self):
        with Image.open(ASSETS / "CVBuilder.icns") as icns:
            sizes = icns.info["sizes"]
        self.assertIn((512, 512, 2), sizes)
        self.assertTrue(any(s[0] == 16 for s in sizes), sizes)


if __name__ == "__main__":
    unittest.main()
