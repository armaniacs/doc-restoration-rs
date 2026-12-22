import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np
from PIL import Image

from docres import cli, evaluate, generate, schema

from .test_generate import FONTS_DIR, make_spec, needs_font


class GeometryTest(unittest.TestCase):
    def test_rotate_bbox_tracks_rotated_ink(self):
        size = (200, 200)
        img = Image.new("RGB", size, "white")
        img.paste((0, 0, 0), (120, 40, 150, 70))
        rotated = img.rotate(3.0, resample=Image.BICUBIC, fillcolor=(255, 255, 255))
        x0, y0, x1, y1 = evaluate.rotate_bbox([120, 40, 150, 70], size, 3.0)
        ys, xs = np.nonzero(np.asarray(rotated).mean(-1) < 128)
        self.assertLessEqual(x0, xs.min() + 1)
        self.assertGreaterEqual(x1, xs.max())
        self.assertLessEqual(y0, ys.min() + 1)
        self.assertGreaterEqual(y1, ys.max())
        self.assertLess(x1 - x0, 40)

    def test_zero_angle_is_identity(self):
        self.assertEqual(evaluate.rotate_bbox([1, 2, 3, 4], (10, 10), 0.0), [1, 2, 3, 4])

    def test_bbox_is_clamped_to_page(self):
        box = evaluate.rotate_bbox([0, 0, 100, 100], (100, 100), 3.0)
        self.assertGreaterEqual(min(box), 0)
        self.assertLessEqual(max(box[2], box[3]), 100)


class RenderTest(unittest.TestCase):
    def test_markdown_handles_undefined_metrics(self):
        from .test_schema import make_report
        report = make_report()
        report["methods"][0]["macro"]["metrics"]["counter_preserved_rate"] = None
        self.assertIn("n/a", evaluate.render_markdown(report))


@needs_font
class HarnessTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.dataset = Path(cls.tmp.name) / "ds"
        generate.generate(make_spec(cls.dataset, counts=(("train", 2), ("val", 5), ("test", 3))))

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def setUp(self):
        self.out_tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.out_tmp.cleanup)
        self.out = Path(self.out_tmp.name) / "report"

    def run_cli(self, *extra, split="val"):
        return cli.main(["evaluate", str(self.dataset), "--out", str(self.out), "--split", split, *extra])

    def test_stub_ocr_report_is_valid_and_has_expected_shape(self):
        self.assertEqual(self.run_cli("--ocr", "stub-reference", "--method", "identity", "--method", "unsharp"), 0)
        report = json.loads((self.out / "report.json").read_text(encoding="utf-8"))
        schema.validate_eval_report(report)
        self.assertEqual([m["name"] for m in report["methods"]], ["identity", "unsharp"])
        identity = report["methods"][0]
        self.assertEqual(len(identity["pages"]), 5)
        self.assertEqual(identity["macro"]["metrics"]["cer"], 0.0)
        self.assertEqual(report["ocr"]["engine"], "stub-reference")
        self.assertTrue((self.out / "report.md").read_text(encoding="utf-8").startswith("# Evaluation report"))

    def test_report_is_deterministic_apart_from_resource_fields(self):
        def stable(report):
            for m in report["methods"]:
                for p in m["pages"]:
                    p.pop("cpu_ms", None)
                    p.pop("peak_rss_kb", None)
                m["macro"]["metrics"].pop("cpu_ms", None)
                for f in m["by_family"].values():
                    f["metrics"].pop("cpu_ms", None)
            return report

        first = stable(self._report())
        self.assertEqual(self.run_cli("--ocr", "stub-reference"), 0)
        second = stable(json.loads((self.out / "report.json").read_text(encoding="utf-8")))
        self.assertEqual(first, second)

    def _report(self):
        self.assertEqual(self.run_cli("--ocr", "stub-reference"), 0)
        return json.loads((self.out / "report.json").read_text(encoding="utf-8"))

    def test_identity_is_not_better_than_clean_on_image_metrics(self):
        m = self._report()["methods"][0]["macro"]["metrics"]
        self.assertLess(m["psnr_db"], metrics_identical_db())
        self.assertLess(m["ssim"], 1.0)

    def test_dump_ocr_writes_one_text_file_per_method_and_page(self):
        dump = Path(self.out_tmp.name) / "dump"
        self.assertEqual(self.run_cli("--ocr", "stub-reference", "--method", "identity", "--dump-ocr", str(dump)), 0)
        files = sorted((dump / "identity").glob("*.txt"))
        self.assertEqual(len(files), 5)
        self.assertTrue(all(f.read_text(encoding="utf-8").strip() for f in files))

    def test_test_split_is_sealed(self):
        self.assertEqual(self.run_cli("--ocr", "stub-reference", split="test"), 2)
        self.assertFalse(self.out.exists())

    def test_rotated_test_split_scores_against_rotated_reference(self):
        self.assertEqual(self.run_cli("--ocr", "stub-reference", "--unseal-test", split="test"), 0)
        m = json.loads((self.out / "report.json").read_text(encoding="utf-8"))["methods"][0]
        self.assertGreater(m["macro"]["metrics"]["psnr_db"], 12.0)
        self.assertGreater(m["macro"]["metrics"]["ssim"], 0.3)

    def test_missing_external_output_fails_without_report(self):
        with tempfile.TemporaryDirectory() as empty:
            code = self.run_cli("--ocr", "stub-reference", "--method-dir", f"learned={empty}")
        self.assertEqual(code, 2)
        self.assertFalse(self.out.exists())

    def test_external_outputs_are_scored(self):
        with tempfile.TemporaryDirectory() as outputs:
            for p in (self.dataset / "degraded").glob("val-*.png"):
                Image.open(p).save(Path(outputs) / p.name)
            self.assertEqual(self.run_cli("--ocr", "stub-reference", "--method-dir", f"copy={outputs}"), 0)
        names = [m["name"] for m in json.loads((self.out / "report.json").read_text(encoding="utf-8"))["methods"]]
        self.assertEqual(names, ["copy"])

    def test_wrong_size_output_rejected(self):
        with tempfile.TemporaryDirectory() as outputs:
            for p in (self.dataset / "degraded").glob("val-*.png"):
                Image.new("RGB", (10, 10)).save(Path(outputs) / p.name)
            code = self.run_cli("--ocr", "stub-reference", "--method-dir", f"bad={outputs}")
        self.assertEqual(code, 2)
        self.assertFalse(self.out.exists())

    def test_ocr_configuration_errors(self):
        self.assertEqual(self.run_cli(), 2)
        self.assertEqual(self.run_cli("--ocr-command", "true"), 2)
        self.assertEqual(self.run_cli("--ocr", "stub-reference", "--method", "nope"), 2)
        self.assertEqual(self.run_cli("--ocr", "stub-reference", "--method-dir", "broken"), 2)

    def test_command_ocr_is_used_and_recorded(self):
        script = Path(self.out_tmp.name) / "ocr.py"
        script.write_text('import json,sys\nprint(json.dumps({"lines":[{"text":"x"}]}))\n', encoding="utf-8")
        code = self.run_cli("--ocr-command", f"{sys.executable} {script}", "--ocr-engine", "fake",
                            "--ocr-model", "m", "--ocr-version", "1")
        self.assertEqual(code, 0)
        report = json.loads((self.out / "report.json").read_text(encoding="utf-8"))
        self.assertEqual(report["ocr"]["engine"], "fake")
        self.assertGreater(report["methods"][0]["macro"]["metrics"]["cer"], 0.9)

    def test_failing_or_malformed_ocr_command_aborts(self):
        for body in ("import sys\nsys.exit(3)\n", "print('not json')\n"):
            script = Path(self.out_tmp.name) / "bad.py"
            script.write_text(body, encoding="utf-8")
            code = self.run_cli("--ocr-command", f"{sys.executable} {script}", "--ocr-engine", "e",
                                "--ocr-model", "m", "--ocr-version", "1")
            self.assertEqual(code, 2)
            self.assertFalse(self.out.exists())

    def test_tampered_dataset_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            copy = Path(tmp) / "ds"
            generate.generate(make_spec(copy, counts=(("train", 1), ("val", 1), ("test", 1))))
            Image.new("RGB", (480, 640), "black").save(copy / "degraded/val-0000.png")
            code = cli.main(["evaluate", str(copy), "--out", str(self.out), "--ocr", "stub-reference"])
        self.assertEqual(code, 2)
        self.assertFalse(self.out.exists())


def metrics_identical_db():
    from docres import metrics
    return metrics.PSNR_IDENTICAL_DB


if __name__ == "__main__":
    unittest.main()
