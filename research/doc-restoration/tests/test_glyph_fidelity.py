import sys
import tempfile
import unittest
from pathlib import Path

from PIL import Image, ImageFilter

from docres import fonts, generate

from .test_generate import FONTS_DIR, make_spec, needs_font

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools"))

import glyph_fidelity  # noqa: E402


class CellBoxesTest(unittest.TestCase):
    def test_horizontal_line_is_split_into_square_cells(self):
        size, boxes = glyph_fidelity.cell_boxes({"bbox": [10, 5, 85, 30], "text": "あいう", "vertical": False})
        self.assertEqual(size, 25)
        self.assertEqual(boxes, [[10, 5, 35, 30], [35, 5, 60, 30], [60, 5, 85, 30]])

    def test_vertical_line_is_split_downwards(self):
        size, boxes = glyph_fidelity.cell_boxes({"bbox": [10, 5, 35, 80], "text": "あいう", "vertical": True})
        self.assertEqual(boxes[1], [10, 30, 35, 55])

    def test_ruby_and_irregular_lines_are_skipped(self):
        self.assertIsNone(glyph_fidelity.cell_boxes({"bbox": [0, 0, 75, 25], "text": "あいう", "vertical": False, "ruby": [{}]}))
        self.assertIsNone(glyph_fidelity.cell_boxes({"bbox": [0, 0, 70, 25], "text": "あいう", "vertical": False}))


@needs_font
class FidelityTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.dataset = Path(cls.tmp.name) / "ds"
        generate.generate(make_spec(cls.dataset, counts=(("train", 1), ("val", 3), ("test", 1))))
        font_path, _ = fonts.load_font(Path(FONTS_DIR), "biz-udpgothic-regular")
        cls.templates = glyph_fidelity.Templates(font_path)

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def methods(self, extra=None):
        d = self.dataset
        out = {"clean": lambda m: d / m["files"]["clean_png"]["path"],
               "degraded": lambda m: d / m["files"]["degraded_png"]["path"]}
        out.update(extra or {})
        return out

    def test_clean_pages_are_classified_perfectly(self):
        results = glyph_fidelity.evaluate(self.dataset, self.templates, self.methods())
        summary = glyph_fidelity.summarize(results)
        self.assertEqual(summary["clean"]["accuracy"], 1.0)
        self.assertLessEqual(summary["degraded"]["accuracy"], 1.0)
        self.assertEqual(summary["clean"]["vs_degraded"]["regressed"], 0)

    def test_heavy_blur_lowers_accuracy_and_is_reported_as_regression(self):
        blur_dir = Path(self.tmp.name) / "blur"
        blur_dir.mkdir(exist_ok=True)
        for p in (self.dataset / "clean").glob("val-*.png"):
            Image.open(p).filter(ImageFilter.GaussianBlur(6)).save(blur_dir / p.name)
        extra = {"blur": lambda m: blur_dir / f"{m['page_id']}.png"}
        summary = glyph_fidelity.summarize(glyph_fidelity.evaluate(self.dataset, self.templates, self.methods(extra)))
        self.assertLess(summary["blur"]["accuracy"], summary["clean"]["accuracy"])


if __name__ == "__main__":
    unittest.main()
