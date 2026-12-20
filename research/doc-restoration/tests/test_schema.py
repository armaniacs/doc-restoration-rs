import copy
import unittest

from docres import schema

SHA_A = "a" * 64
SHA_B = "b" * 64


def _entry(path):
    return {"path": path, "sha256": SHA_A}


def make_page():
    return {
        "schema": schema.PAGE_SCHEMA,
        "page_id": "train-0001",
        "split": "train",
        "seed": 1,
        "template_id": "h-body",
        "orientation": "horizontal",
        "dpi": 150,
        "size_px": [1240, 1754],
        "font": {"id": "biz-udpgothic-regular", "sha256": SHA_A},
        "degradation": {
            "family": "blur-lowres",
            "params": {
                "blur_sigma": 1.2, "motion_length_px": 0.0, "downscale": 2.0, "fade": 0.1,
                "illumination": 0.05, "noise_sigma": 5.0, "jpeg_quality": 70, "rotation_deg": 0.5,
            },
        },
        "ground_truth": "口田日\nぱぴ",
        "lines": [
            {"id": "l0", "text": "口田日", "bbox": [10, 10, 200, 60], "vertical": False, "reading_order": 0,
             "ruby": [{"base_start": 0, "base_end": 1, "text": "くち", "bbox": [10, 0, 40, 10]}]},
            {"id": "l1", "text": "ぱぴ", "bbox": [10, 70, 200, 120], "vertical": False, "reading_order": 1},
        ],
        "topology_regions": [
            {"char": "口", "kind": "counter", "line_id": "l0", "bbox": [10, 10, 60, 60]},
        ],
        "protection_regions": [{"kind": "photo", "bbox": [300, 300, 600, 600]}],
        "files": {
            "clean_png": _entry("clean/train-0001.png"),
            "degraded_png": _entry("degraded/train-0001.png"),
            "degraded_pdf": _entry("pdf/train-0001.pdf"),
            "protection_mask_png": _entry("masks/train-0001.png"),
        },
    }


def make_split(templates, families, seeds):
    return {"count": len(seeds), "templates": templates, "degradation_families": families, "seeds": seeds}


def make_manifest():
    return {
        "schema": schema.MANIFEST_SCHEMA,
        "generator_version": "0.1.0",
        "environment": {"python": "3.12", "pillow": "11.3", "numpy": "2.3", "freetype": "2.13"},
        "license": {"generated_data": "Apache-2.0", "generator_code": "MIT OR Apache-2.0"},
        "fonts": [{"id": "biz-udpgothic-regular", "sha256": SHA_A, "license": "OFL-1.1",
                   "license_file_sha256": SHA_B}],
        "splits": {
            "train": make_split(["h-body"], ["blur-lowres"], [1]),
            "val": make_split(["v-body"], ["fade-noise"], [2]),
            "test": make_split(["mixed-ruby"], ["jpeg-rotate"], [3]),
        },
        "pages": [{"page_id": "train-0001", "split": "train", "meta_path": "meta/train-0001.json",
                   "meta_sha256": SHA_A}],
    }


def make_report():
    metrics = {
        "cer": 0.1, "wer": 0.2,
        "hallucination": {"insertions": 1, "substitutions": 2, "deletions": 0, "reference_chars": 30,
                          "insertion_per_1000": 33.3, "substitution_per_1000": 66.7, "error_line_rate": 0.5},
        "topology": {"regions_evaluated": 4, "counter_preserved_rate": 0.75,
                     "diacritic_preserved_rate": 1.0, "component_count_delta_mean": 0.0},
        "protection": {"regions_evaluated": 1, "luminance_delta": 0.01, "hue_delta_deg": 1.0,
                       "saturation_delta": 0.02},
    }
    return {
        "schema": schema.EVAL_REPORT_SCHEMA,
        "dataset_manifest_sha256": SHA_A,
        "ocr": {"engine": "stub", "model": "none", "version": "0", "params": {}},
        "cer_definition": {"unicode_normalization": "NFKC", "strip_whitespace": True,
                           "denominator": "reference_length", "aggregation": "micro"},
        "methods": [{
            "name": "identity",
            "pages": [{"page_id": "val-0001", "family": "fade-noise", **metrics, "psnr_db": 20.0, "ssim": 0.5}],
            "by_family": {"fade-noise": {"pages": 1, "metrics": {"cer": 0.1}}},
            "macro": {"pages": 1, "metrics": {"cer": 0.1}},
        }],
        "failures": [],
        "environment": {"platform": "test"},
    }


class PageSchemaTest(unittest.TestCase):
    def test_valid_page_passes(self):
        schema.validate_page(make_page())

    def assertRejects(self, mutate, fragment):
        page = copy.deepcopy(make_page())
        mutate(page)
        with self.assertRaises(schema.SchemaError) as ctx:
            schema.validate_page(page)
        self.assertIn(fragment, str(ctx.exception))

    def test_unknown_field_rejected(self):
        self.assertRejects(lambda p: p.update(extra=1), "page.extra")

    def test_missing_field_rejected(self):
        self.assertRejects(lambda p: p.pop("ground_truth"), "page.ground_truth")

    def test_degradation_out_of_range_rejected(self):
        self.assertRejects(lambda p: p["degradation"]["params"].update(jpeg_quality=10),
                           "jpeg_quality")

    def test_degradation_unknown_param_rejected(self):
        self.assertRejects(lambda p: p["degradation"]["params"].update(sinc=1.0), "sinc")

    def test_non_finite_param_rejected(self):
        self.assertRejects(lambda p: p["degradation"]["params"].update(blur_sigma=float("nan")),
                           "blur_sigma")

    def test_bool_is_not_a_number(self):
        self.assertRejects(lambda p: p["degradation"]["params"].update(fade=True), "fade")

    def test_ground_truth_must_match_lines(self):
        self.assertRejects(lambda p: p.update(ground_truth="違う"), "ground_truth")

    def test_reading_order_must_be_permutation(self):
        self.assertRejects(lambda p: p["lines"][1].update(reading_order=5), "reading_order")

    def test_duplicate_line_ids_rejected(self):
        self.assertRejects(lambda p: p["lines"][1].update(id="l0"), "unique")

    def test_topology_region_unknown_line_rejected(self):
        self.assertRejects(lambda p: p["topology_regions"][0].update(line_id="zz"), "unknown line")

    def test_bbox_beyond_page_rejected(self):
        self.assertRejects(lambda p: p["protection_regions"][0].update(bbox=[0, 0, 5000, 10]),
                           "exceeds page size")

    def test_degenerate_bbox_rejected(self):
        self.assertRejects(lambda p: p["lines"][0].update(bbox=[10, 10, 10, 60]), "positive width")

    def test_ruby_range_beyond_text_rejected(self):
        self.assertRejects(lambda p: p["lines"][0]["ruby"][0].update(base_end=9), "exceeds line text")

    def test_topology_char_must_be_single(self):
        self.assertRejects(lambda p: p["topology_regions"][0].update(char="口田"), "single character")

    def test_bad_sha_rejected(self):
        self.assertRejects(lambda p: p["font"].update(sha256="xyz"), "64 lowercase hex")

    def test_unsupported_dpi_rejected(self):
        self.assertRejects(lambda p: p.update(dpi=200), "dpi")

    def test_staged_degradation_is_optional_extension(self):
        page = make_page()
        page["degradation"]["stages"] = [{"name": "blur-gaussian", "params": {"sigma": 1.0}}]
        schema.validate_page(page)

    def test_boundary_values_accepted(self):
        page = make_page()
        page["seed"] = 0
        page["degradation"]["params"].update(blur_sigma=0.0, jpeg_quality=95, rotation_deg=-3.0)
        schema.validate_page(page)


class ManifestSchemaTest(unittest.TestCase):
    def test_valid_manifest_passes(self):
        schema.validate_manifest(make_manifest())

    def test_split_leak_rejected(self):
        for key, value in (("degradation_families", "blur-lowres"), ("seeds", 1)):
            m = make_manifest()
            m["splits"]["test"][key].append(value)
            with self.assertRaises(schema.SchemaError) as ctx:
                schema.validate_manifest(m)
            self.assertIn("also appears", str(ctx.exception))

    def test_duplicate_page_id_rejected(self):
        m = make_manifest()
        m["pages"].append(dict(m["pages"][0]))
        with self.assertRaises(schema.SchemaError):
            schema.validate_manifest(m)

    def test_empty_split_allowed_but_fonts_required(self):
        m = make_manifest()
        m["splits"]["test"] = make_split([], [], [])
        schema.validate_manifest(m)
        m["fonts"] = []
        with self.assertRaises(schema.SchemaError):
            schema.validate_manifest(m)


class EvalReportSchemaTest(unittest.TestCase):
    def test_valid_report_passes(self):
        schema.validate_eval_report(make_report())

    def test_cer_definition_is_mandatory(self):
        r = make_report()
        del r["cer_definition"]
        with self.assertRaises(schema.SchemaError):
            schema.validate_eval_report(r)

    def test_non_finite_metric_rejected(self):
        r = make_report()
        r["methods"][0]["pages"][0]["cer"] = float("inf")
        with self.assertRaises(schema.SchemaError):
            schema.validate_eval_report(r)

    def test_duplicate_method_names_rejected(self):
        r = make_report()
        r["methods"].append(copy.deepcopy(r["methods"][0]))
        with self.assertRaises(schema.SchemaError):
            schema.validate_eval_report(r)


if __name__ == "__main__":
    unittest.main()
