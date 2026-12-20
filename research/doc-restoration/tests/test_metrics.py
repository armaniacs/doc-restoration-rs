import unittest

import numpy as np

from docres import metrics

CER_DEF = {"unicode_normalization": "NFKC", "strip_whitespace": True,
           "denominator": "reference_length", "aggregation": "micro"}


def ink_image(draw, size=40):
    img = np.full((size, size), 255.0)
    draw(img)
    return img


def ring(img):
    img[8:32, 8:32] = 0
    img[12:28, 12:28] = 255


def solid(img):
    img[8:32, 8:32] = 0


def two_dots(img):
    img[10:14, 10:14] = 0
    img[10:14, 26:30] = 0


def one_dot(img):
    img[10:14, 10:14] = 0


class EditOpsTest(unittest.TestCase):
    def test_counts(self):
        self.assertEqual(metrics.edit_ops(list("abc"), list("abc")), (0, 0, 0))
        self.assertEqual(metrics.edit_ops(list("abc"), list("axc")), (0, 1, 0))
        self.assertEqual(metrics.edit_ops(list("abc"), list("abxc")), (1, 0, 0))
        self.assertEqual(metrics.edit_ops(list("abc"), list("ac")), (0, 0, 1))
        self.assertEqual(metrics.edit_ops([], list("ab")), (2, 0, 0))
        self.assertEqual(metrics.edit_ops(list("ab"), []), (0, 0, 2))


class TextMetricsTest(unittest.TestCase):
    def test_hand_computed_cer(self):
        r = metrics.text_metrics("日本語の文字", "日本誤の文字を", CER_DEF)
        self.assertAlmostEqual(r["cer"], 2 / 6)
        h = r["hallucination"]
        self.assertEqual((h["insertions"], h["substitutions"], h["deletions"], h["reference_chars"]), (1, 1, 0, 6))

    def test_whitespace_and_width_normalization(self):
        r = metrics.text_metrics("ＡＢ C\nあ い", "ABCあい", CER_DEF)
        self.assertEqual(r["cer"], 0.0)

    def test_whitespace_kept_when_configured(self):
        d = dict(CER_DEF, strip_whitespace=False)
        self.assertGreater(metrics.text_metrics("あ い", "あい", d)["cer"], 0.0)

    def test_max_length_denominator(self):
        d = dict(CER_DEF, denominator="max_length")
        self.assertAlmostEqual(metrics.text_metrics("ab", "abcd", d)["cer"], 2 / 4)

    def test_empty_reference_is_an_error(self):
        with self.assertRaises(metrics.MetricError):
            metrics.text_metrics("  \n", "abc", CER_DEF)

    def test_empty_hypothesis_is_all_deletions(self):
        r = metrics.text_metrics("あい", "", CER_DEF)
        self.assertEqual(r["cer"], 1.0)
        self.assertEqual(r["hallucination"]["deletions"], 2)

    def test_wer_uses_line_tokens_and_error_lines(self):
        r = metrics.text_metrics("一行目\n二行目\n三行目", "一行目\n二行日\n三行目", CER_DEF)
        self.assertAlmostEqual(r["wer"], 1 / 3)
        self.assertEqual(r["hallucination"]["error_lines"], 1)
        self.assertEqual(r["hallucination"]["reference_lines"], 3)


class ImageMetricsTest(unittest.TestCase):
    def test_psnr(self):
        a = np.zeros((16, 16), dtype=np.uint8)
        self.assertEqual(metrics.psnr(a, a), metrics.PSNR_IDENTICAL_DB)
        b = a + 10
        self.assertAlmostEqual(metrics.psnr(a, b), 10 * np.log10(255 ** 2 / 100))

    def test_psnr_shape_mismatch(self):
        with self.assertRaises(metrics.MetricError):
            metrics.psnr(np.zeros((8, 8)), np.zeros((8, 9)))

    def test_ssim_identity_and_degradation(self):
        rng = np.random.default_rng(0)
        a = rng.integers(0, 255, (32, 32)).astype(np.float64)
        self.assertAlmostEqual(metrics.ssim(a, a), 1.0)
        self.assertLess(metrics.ssim(a, np.full_like(a, 128)), 0.5)

    def test_ssim_small_image_rejected(self):
        with self.assertRaises(metrics.MetricError):
            metrics.ssim(np.zeros((4, 4)), np.zeros((4, 4)))


class TopologyTest(unittest.TestCase):
    def region(self, kind):
        return [{"bbox": [0, 0, 40, 40], "kind": kind}]

    def test_ring_has_one_hole(self):
        t = metrics.glyph_topology(ink_image(ring))
        self.assertEqual((t["components"], t["holes"]), (1, 1))

    def test_counter_lost_when_filled(self):
        c = metrics.topology_counts(ink_image(ring), ink_image(solid), self.region("counter"))
        self.assertEqual((c["counter_total"], c["counter_preserved"]), (1, 0))

    def test_counter_preserved_when_unchanged(self):
        c = metrics.topology_counts(ink_image(ring), ink_image(ring), self.region("counter"))
        self.assertEqual((c["counter_total"], c["counter_preserved"]), (1, 1))

    def test_diacritic_lost_when_a_dot_disappears(self):
        c = metrics.topology_counts(ink_image(two_dots), ink_image(one_dot), self.region("dakuten"))
        self.assertEqual((c["diacritic_total"], c["diacritic_preserved"]), (1, 0))
        self.assertEqual(c["component_count_delta_sum"], -1)

    def test_unchanged_diacritic_preserved(self):
        c = metrics.topology_counts(ink_image(two_dots), ink_image(two_dots), self.region("dakuten"))
        self.assertEqual(c["diacritic_preserved"], 1)

    def test_blank_reference_region_is_skipped(self):
        blank = np.full((40, 40), 255.0)
        c = metrics.topology_counts(blank, blank, self.region("counter"))
        self.assertEqual(c["regions_evaluated"], 0)

    def test_counter_region_without_hole_is_not_counted(self):
        c = metrics.topology_counts(ink_image(solid), ink_image(solid), self.region("counter"))
        self.assertEqual(c["counter_total"], 0)


class ProtectionTest(unittest.TestCase):
    LABELS = {"photo": 1, "light_gray": 2, "bright_yellow": 3, "red_text": 4, "bleed_through": 5}

    def setUp(self):
        self.mask = np.zeros((20, 20), dtype=np.uint8)
        self.mask[5:15, 5:15] = 3
        self.region = [{"kind": "bright_yellow", "bbox": [5, 5, 15, 15]}]

    def patch(self, color):
        img = np.full((20, 20, 3), 255, dtype=np.uint8)
        img[5:15, 5:15] = color
        return img

    def test_identical_is_zero(self):
        a = self.patch((255, 244, 60))
        d = metrics.protection_deltas(a, a, self.mask, self.region, self.LABELS)
        self.assertEqual((d["luminance_delta"], d["hue_delta_deg"], d["saturation_delta"]), (0.0, 0.0, 0.0))

    def test_yellow_washed_out_changes_saturation_and_luminance(self):
        d = metrics.protection_deltas(self.patch((255, 244, 60)), self.patch((255, 255, 255)),
                                      self.mask, self.region, self.LABELS)
        self.assertGreater(d["saturation_delta"], 0.5)
        self.assertGreater(d["luminance_delta"], 0.0)

    def test_hue_shift_is_circular(self):
        d = metrics.protection_deltas(self.patch((255, 0, 10)), self.patch((255, 10, 0)),
                                      self.mask, self.region, self.LABELS)
        self.assertLess(d["hue_delta_deg"], 5.0)

    def test_pixels_outside_mask_label_are_ignored(self):
        a, b = self.patch((255, 244, 60)), self.patch((255, 244, 60))
        b[0:3, 0:3] = 0
        d = metrics.protection_deltas(a, b, self.mask, self.region, self.LABELS)
        self.assertEqual(d["luminance_delta"], 0.0)

    def test_empty_region_set(self):
        d = metrics.protection_deltas(self.patch((0, 0, 0)), self.patch((0, 0, 0)), self.mask, [], self.LABELS)
        self.assertEqual(d["regions_evaluated"], 0)


def page(cer, ins, sub, dele, chars, lines=1, err=0, **topo):
    return {
        "cer": cer, "wer": cer,
        "hallucination": {"insertions": ins, "substitutions": sub, "deletions": dele,
                          "reference_chars": chars, "reference_lines": lines, "error_lines": err},
        "topology": {"regions_evaluated": topo.get("n", 0), "counter_total": topo.get("ct", 0),
                     "counter_preserved": topo.get("cp", 0), "diacritic_total": 0,
                     "diacritic_preserved": 0, "component_count_delta_sum": topo.get("delta", 0)},
        "protection": {"regions_evaluated": 0, "luminance_delta": 0.0, "hue_delta_deg": 0.0,
                       "saturation_delta": 0.0},
    }


class AggregateTest(unittest.TestCase):
    def test_micro_cer_weights_by_reference_length(self):
        pages = [page(0.5, 0, 1, 0, 2), page(0.0, 0, 0, 0, 8)]
        self.assertAlmostEqual(metrics.aggregate(pages, CER_DEF)["cer"], 1 / 10)

    def test_page_mean_and_median(self):
        pages = [page(0.0, 0, 0, 0, 1), page(0.2, 0, 0, 1, 5), page(1.0, 0, 0, 5, 5)]
        mean = metrics.aggregate(pages, dict(CER_DEF, aggregation="page_mean"))["cer"]
        med = metrics.aggregate(pages, dict(CER_DEF, aggregation="page_median"))["cer"]
        self.assertAlmostEqual(mean, 1.2 / 3)
        self.assertAlmostEqual(med, 0.2)

    def test_rates_come_from_summed_counts_and_undefined_stays_none(self):
        pages = [page(0.0, 1, 0, 0, 1000, ct=2, cp=1, n=2), page(0.0, 0, 0, 0, 1000, ct=0, n=1)]
        m = metrics.aggregate(pages, CER_DEF)
        self.assertAlmostEqual(m["insertion_per_1000"], 0.5)
        self.assertAlmostEqual(m["counter_preserved_rate"], 0.5)
        self.assertIsNone(m["diacritic_preserved_rate"])
        self.assertIsNone(m["luminance_delta"])

    def test_zero_pages_rejected(self):
        with self.assertRaises(metrics.MetricError):
            metrics.aggregate([], CER_DEF)

    def test_micro_with_max_length_rejected(self):
        with self.assertRaises(metrics.MetricError):
            metrics.aggregate([page(0.0, 0, 0, 0, 1)], dict(CER_DEF, denominator="max_length"))

    def test_macro_is_unweighted_over_families(self):
        by_family = {"a": {"pages": 9, "metrics": {"cer": 0.1, "x": None}},
                     "b": {"pages": 1, "metrics": {"cer": 0.5, "x": 1.0}}}
        m = metrics.macro_average(by_family)
        self.assertAlmostEqual(m["cer"], 0.3)
        self.assertEqual(m["x"], 1.0)


if __name__ == "__main__":
    unittest.main()
