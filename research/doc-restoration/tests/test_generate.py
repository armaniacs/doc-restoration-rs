import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import numpy as np
from PIL import Image

from docres import audit, cli, degrade, fonts, generate, schema
from docres.layout import TEMPLATES, classify_char, render_page

FONTS_DIR = os.environ.get("DOCRES_FONTS_DIR")
needs_font = unittest.skipUnless(FONTS_DIR, "set DOCRES_FONTS_DIR to a directory populated by fetch-fonts")
SMALL = (480, 640)


def tree_hashes(root: Path) -> dict[str, str]:
    return {p.relative_to(root).as_posix(): fonts.sha256_file(p) for p in sorted(root.rglob("*")) if p.is_file()}


def make_spec(out: Path, **kw):
    defaults = dict(out_dir=out, fonts_dir=Path(FONTS_DIR or "/nonexistent"), base_seed=3,
                    counts=(("train", 5), ("val", 1), ("test", 1)), size_px=SMALL)
    defaults.update(kw)
    return generate.GenerationSpec(**defaults)


class DegradationTest(unittest.TestCase):
    def test_unknown_family_rejected(self):
        with self.assertRaises(schema.SchemaError):
            degrade.sample_params("nope", np.random.default_rng(0))

    def test_all_families_sample_within_ranges(self):
        for family in degrade.FAMILIES:
            params = degrade.sample_params(family, np.random.default_rng(1))
            schema.validate_degradation_params(params)

    def test_out_of_range_params_rejected_at_apply(self):
        img = Image.new("RGB", (64, 64), "white")
        params = dict(degrade.NEUTRAL, noise_sigma=99.0)
        with self.assertRaises(schema.SchemaError):
            degrade.apply_degradation(img, params, 0)

    def test_neutral_params_keep_image(self):
        img = Image.fromarray(np.random.default_rng(0).integers(0, 255, (32, 32, 3), dtype=np.uint8))
        out = degrade.apply_degradation(img, dict(degrade.NEUTRAL), 0)
        self.assertEqual((out.mode, out.size, out.tobytes()), (img.mode, img.size, img.tobytes()))

    def test_same_seed_same_pixels_different_seed_differs(self):
        img = Image.new("RGB", (64, 64), (200, 200, 200))
        params = dict(degrade.NEUTRAL, noise_sigma=10.0)
        a = degrade.apply_degradation(img, params, 5)
        b = degrade.apply_degradation(img, params, 5)
        c = degrade.apply_degradation(img, params, 6)
        self.assertEqual(a.tobytes(), b.tobytes())
        self.assertNotEqual(a.tobytes(), c.tobytes())

    def test_every_operation_runs_and_keeps_size(self):
        img = Image.new("RGB", (96, 80), "white")
        params = {"blur_sigma": 1.0, "motion_length_px": 5.0, "downscale": 2.0, "fade": 0.2,
                  "illumination": 0.2, "noise_sigma": 5.0, "jpeg_quality": 40.0, "rotation_deg": 1.5}
        self.assertEqual(degrade.apply_degradation(img, params, 0).size, img.size)


class CharClassTest(unittest.TestCase):
    def test_kinds(self):
        self.assertEqual(classify_char("口"), "counter")
        self.assertEqual(classify_char("が"), "dakuten")
        self.assertEqual(classify_char("ぱ"), "handakuten")
        self.assertEqual(classify_char("、"), "punctuation")
        self.assertEqual(classify_char("っ"), "small_kana")
        self.assertIsNone(classify_char("あ"))


@needs_font
class LayoutTest(unittest.TestCase):
    def setUp(self):
        self.font_path, _ = fonts.load_font(Path(FONTS_DIR), "biz-udpgothic-regular")

    def render(self, template_id, seed=1, size=SMALL):
        return render_page(template_id, size, 150, str(self.font_path), np.random.default_rng(seed))

    def test_every_template_renders_valid_annotations(self):
        for template_id in TEMPLATES:
            page = self.render(template_id)
            self.assertTrue(page.lines, template_id)
            for ln in page.lines:
                self.assertLessEqual(ln["bbox"][2], SMALL[0], template_id)
                self.assertLessEqual(ln["bbox"][3], SMALL[1], template_id)

    def test_ruby_template_emits_ruby(self):
        for seed in range(5):
            page = self.render("mixed-ruby", seed)
            self.assertTrue(any(ln.get("ruby") for ln in page.lines), seed)

    def test_vertical_lines_flagged_and_ordered_right_to_left(self):
        page = self.render("v-body")
        cols = [ln for ln in page.lines if ln["vertical"]]
        self.assertGreaterEqual(len(cols), 2)
        xs = [c["bbox"][0] for c in sorted(cols, key=lambda c: c["reading_order"])]
        self.assertEqual(xs, sorted(xs, reverse=True))

    def test_protection_regions_match_mask_labels(self):
        page = self.render("h-heading")
        mask = np.asarray(page.mask)
        for region in page.protection_regions:
            x0, y0, x1, y1 = region["bbox"]
            label = {"photo": 1, "light_gray": 2, "bright_yellow": 3, "red_text": 4,
                     "bleed_through": 5}[region["kind"]]
            self.assertTrue((mask[y0:y1, x0:x1] == label).all(), region["kind"])

    def test_red_line_registered_as_protection(self):
        page = self.render("h-red")
        self.assertIn("red_text", [r["kind"] for r in page.protection_regions])

    def test_topology_regions_are_single_cells_with_known_kinds(self):
        page = self.render("h-body", seed=2)
        self.assertTrue(page.topology_regions)
        for r in page.topology_regions:
            self.assertEqual(classify_char(r["char"]), r["kind"])


@needs_font
class GenerateTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.tmp_path = Path(self.tmp.name)

    def test_generation_is_byte_deterministic(self):
        a, b = self.tmp_path / "a", self.tmp_path / "b"
        generate.generate(make_spec(a))
        generate.generate(make_spec(b))
        self.assertEqual(tree_hashes(a), tree_hashes(b))

    def test_different_seed_changes_output(self):
        a, b = self.tmp_path / "a", self.tmp_path / "b"
        generate.generate(make_spec(a, base_seed=1))
        generate.generate(make_spec(b, base_seed=2))
        self.assertNotEqual(tree_hashes(a)["clean/train-0000.png"], tree_hashes(b)["clean/train-0000.png"])

    def test_outputs_are_complete_and_schema_valid(self):
        out = self.tmp_path / "ds"
        generate.generate(make_spec(out))
        manifest = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
        schema.validate_manifest(manifest)
        self.assertEqual(len(manifest["pages"]), 7)
        meta = json.loads((out / "meta/train-0000.json").read_text(encoding="utf-8"))
        schema.validate_page(meta)
        self.assertEqual(meta["font"]["sha256"], manifest["fonts"][0]["sha256"])
        self.assertTrue((out / meta["files"]["degraded_pdf"]["path"]).read_bytes().startswith(b"%PDF-"))
        with Image.open(out / meta["files"]["clean_png"]["path"]) as im:
            self.assertEqual(im.size, SMALL)
            self.assertEqual(im.mode, "RGB")
            self.assertEqual(round(im.info["dpi"][0]), 150)

    def test_splits_are_disjoint_in_seed_and_family(self):
        out = self.tmp_path / "ds"
        generate.generate(make_spec(out))
        splits = json.loads((out / "manifest.json").read_text(encoding="utf-8"))["splits"]
        for key in ("seeds", "degradation_families"):
            seen = [x for s in schema.SPLITS for x in splits[s][key]]
            self.assertEqual(len(seen), len(set(seen)), key)

    def test_zero_count_split_and_seed_bounds(self):
        out = self.tmp_path / "ds"
        generate.generate(make_spec(out, base_seed=0, counts=(("train", 1), ("val", 0), ("test", 0))))
        generate.generate(make_spec(self.tmp_path / "max", base_seed=generate.MAX_BASE_SEED,
                                    counts=(("train", 1), ("val", 0), ("test", 1))))
        self.assertEqual(audit.audit_dataset(out), [])

    def assertFailsCleanly(self, exc_type, **kw):
        out = self.tmp_path / "ds"
        with mock.patch("urllib.request.urlopen", side_effect=AssertionError("network used")):
            with self.assertRaises(exc_type):
                generate.generate(make_spec(out, **kw))
        self.assertFalse(out.exists())
        leftovers = [p.name for p in self.tmp_path.iterdir()]
        self.assertEqual(leftovers, [], "no staging or partial output may remain")

    def test_invalid_parameters_fail_cleanly(self):
        for kw in (dict(dpi=200), dict(size_px=(10, 640)), dict(size_px=(480, 9000)),
                   dict(base_seed=-1), dict(base_seed=generate.MAX_BASE_SEED + 1),
                   dict(counts=(("train", -1), ("val", 1), ("test", 1))),
                   dict(counts=(("train", 1),)), dict(font_id="unknown")):
            with self.subTest(kw=kw):
                self.assertFailsCleanly(generate.GenerationError, **kw)

    def test_missing_font_fails_without_network_or_partial_output(self):
        self.assertFailsCleanly(fonts.FontError, fonts_dir=self.tmp_path / "empty")

    def test_nonempty_output_dir_rejected(self):
        out = self.tmp_path / "ds"
        out.mkdir()
        (out / "keep.txt").write_text("x")
        with self.assertRaises(generate.GenerationError):
            generate.generate(make_spec(out))
        self.assertEqual([p.name for p in out.iterdir()], ["keep.txt"])

    def test_failure_midway_leaves_no_partial_output(self):
        out = self.tmp_path / "ds"
        with mock.patch("docres.generate.apply_degradation", side_effect=RuntimeError("boom")):
            with self.assertRaises(RuntimeError):
                generate.generate(make_spec(out))
        self.assertEqual([p.name for p in self.tmp_path.iterdir()], [])


@needs_font
class AuditTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.out = Path(self.tmp.name) / "ds"
        generate.generate(make_spec(self.out))

    def test_clean_dataset_has_no_problems(self):
        self.assertEqual(audit.audit_dataset(self.out), [])

    def test_external_image_detected(self):
        Image.new("RGB", (8, 8)).save(self.out / "clean/external.png")
        self.assertTrue(any("unregistered" in p for p in audit.audit_dataset(self.out)))

    def test_tampered_image_detected(self):
        Image.new("RGB", SMALL, "black").save(self.out / "clean/train-0000.png")
        self.assertTrue(any("hash mismatch" in p for p in audit.audit_dataset(self.out)))

    def test_missing_license_detected(self):
        (self.out / "licenses/biz-udpgothic-regular-OFL.txt").unlink()
        self.assertTrue(any("license file missing" in p for p in audit.audit_dataset(self.out)))

    def test_unregistered_font_detected(self):
        path = self.out / "manifest.json"
        manifest = json.loads(path.read_text(encoding="utf-8"))
        manifest["fonts"][0]["id"] = "mystery-font"
        path.write_text(json.dumps(manifest), encoding="utf-8")
        self.assertTrue(any("pinned font manifest" in p for p in audit.audit_dataset(self.out)))

    def test_missing_manifest_reported(self):
        (self.out / "manifest.json").unlink()
        self.assertTrue(audit.audit_dataset(self.out))

    def test_broken_manifest_json_reported(self):
        (self.out / "manifest.json").write_text("{", encoding="utf-8")
        self.assertTrue(any("manifest invalid" in p for p in audit.audit_dataset(self.out)))

    def test_cli_exit_codes(self):
        self.assertEqual(cli.main(["audit", str(self.out)]), 0)
        Image.new("RGB", (8, 8)).save(self.out / "foreign.png")
        self.assertEqual(cli.main(["audit", str(self.out)]), 1)


class CliErrorTest(unittest.TestCase):
    def test_generate_with_missing_fonts_exits_2_without_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "ds"
            code = cli.main(["generate", "--out", str(out), "--fonts-dir", str(Path(tmp) / "none")])
            self.assertEqual(code, 2)
            self.assertFalse(out.exists())


if __name__ == "__main__":
    unittest.main()
