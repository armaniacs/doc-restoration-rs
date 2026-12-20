import copy
import json
import math
import tempfile
import unittest
from pathlib import Path

import numpy as np
from PIL import Image

from docres import generate, schema, stages

from .test_generate import make_spec, needs_font


class KernelTest(unittest.TestCase):
    def test_bessel_j1_known_values(self):
        got = stages.bessel_j1(np.array([0.0, 1.0, 5.0, 10.0]))
        self.assertTrue(np.allclose(got, [0.0, 0.4400505857, -0.3275791376, 0.0434727462], atol=1e-8))

    def test_kernels_are_normalized_and_symmetric(self):
        gauss = stages.blur_kernel("blur-gaussian", {"sigma_x": 1.5, "sigma_y": 1.5, "rotation_rad": 0.0,
                                                     "kernel_size": 9})
        general = stages.blur_kernel("blur-generalized", {"sigma_x": 1.0, "sigma_y": 2.0, "rotation_rad": 0.7,
                                                          "kernel_size": 11, "beta": 2.0})
        plateau = stages.blur_kernel("blur-plateau", {"sigma_x": 1.0, "sigma_y": 1.0, "rotation_rad": 0.0,
                                                      "kernel_size": 7, "beta": 1.5})
        sinc = stages.sinc_kernel(math.pi / 2, 13)
        for k in (gauss, general, plateau, sinc):
            self.assertAlmostEqual(float(k.sum()), 1.0)
            self.assertTrue(np.allclose(k, k[::-1, ::-1]))
        self.assertEqual(gauss.shape, (9, 9))
        self.assertTrue((gauss >= 0).all())

    def test_sinc_has_negative_lobes_which_cause_ringing(self):
        self.assertLess(stages.sinc_kernel(math.pi / 3, 21).min(), 0.0)

    def test_convolution_with_delta_is_identity_and_keeps_constants(self):
        rng = np.random.default_rng(0)
        arr = rng.random((17, 23, 3)) * 255
        delta = np.zeros((7, 7))
        delta[3, 3] = 1.0
        self.assertTrue(np.allclose(stages.convolve(arr, delta), arr))
        flat = np.full((10, 12, 3), 77.0)
        self.assertTrue(np.allclose(stages.convolve(flat, stages.sinc_kernel(math.pi / 2, 9)), 77.0))

    def test_convolution_matches_direct_computation(self):
        rng = np.random.default_rng(1)
        arr = rng.random((9, 9, 1))
        kernel = stages.blur_kernel("blur-gaussian", {"sigma_x": 1.0, "sigma_y": 1.0, "rotation_rad": 0.0,
                                                      "kernel_size": 7})
        padded = np.pad(arr, ((3, 3), (3, 3), (0, 0)), mode="reflect")
        direct = sum(kernel[i, j] * padded[i:i + 9, j:j + 9, 0] for i in range(7) for j in range(7))
        self.assertTrue(np.allclose(stages.convolve(arr, kernel)[..., 0], direct))


class SamplerTest(unittest.TestCase):
    def sample(self, profile, seed, sinc=True):
        return stages.sample_stages(profile, np.random.default_rng(seed), sinc)

    def test_every_profile_and_seed_yields_valid_stages(self):
        for profile in stages.PROFILES:
            for seed in range(60):
                for i, st in enumerate(self.sample(profile, seed)):
                    schema._validate_stage(st, f"{profile}[{i}]")

    def test_structure_has_two_passes_and_restore_step(self):
        names = [s["name"] for s in self.sample("second-order-full", 3, sinc=False)]
        self.assertEqual(names[-1], "restore-size")
        self.assertEqual(names.count("resize"), 2)
        self.assertEqual(names.count("jpeg"), 2)
        self.assertEqual(sum(n.startswith("noise") for n in names), 2)

    def test_sampling_is_reproducible(self):
        self.assertEqual(self.sample("second-order-mid", 9), self.sample("second-order-mid", 9))
        self.assertNotEqual(self.sample("second-order-mid", 9), self.sample("second-order-mid", 10))

    def test_no_sinc_profile_never_contains_sinc(self):
        for seed in range(80):
            self.assertNotIn("sinc", [s["name"] for s in self.sample("second-order-full", seed, sinc=False)])

    def test_sinc_pair_shares_all_non_sinc_draws(self):
        for seed in range(40):
            on = self.sample("second-order-full", seed, True)
            off = self.sample("second-order-full", seed, False)
            keep = ("resize", "noise-gaussian", "noise-poisson", "jpeg", "restore-size")
            self.assertEqual([s for s in on if s["name"] in keep], [s for s in off if s["name"] in keep])

    def test_published_probabilities_are_approximately_reproduced(self):
        n = 600
        final_sinc = swapped = internal_sinc = blurs = 0
        for seed in range(n):
            st = self.sample("second-order-full", seed)
            names = [s["name"] for s in st]
            final = [s for s in st if s["name"] == "sinc" and s["params"]["final"] == 1]
            final_sinc += bool(final)
            if final:
                swapped += names.index("jpeg", len(names) - 4) < names.index("sinc", len(names) - 4)
            internal = [s for s in st if s["name"] == "sinc" and s["params"]["final"] == 0]
            internal_sinc += len(internal)
            blurs += sum(s["name"].startswith("blur-") or (s["name"] == "sinc" and s["params"]["final"] == 0)
                         for s in st)
        self.assertTrue(0.74 < final_sinc / n < 0.86, final_sinc / n)
        self.assertTrue(0.4 < swapped / final_sinc < 0.6, swapped / final_sinc)
        self.assertTrue(0.05 < internal_sinc / blurs < 0.16, internal_sinc / blurs)

    def test_strength_orders_the_profiles(self):
        def mean_sigma(profile):
            vals = [s["params"]["sigma"] for seed in range(150) for s in self.sample(profile, seed)
                    if s["name"] == "noise-gaussian"]
            return float(np.mean(vals))
        self.assertLess(mean_sigma("second-order-mild"), mean_sigma("second-order-mid"))
        self.assertLess(mean_sigma("second-order-mid"), mean_sigma("second-order-full"))

    def test_unknown_profile_rejected(self):
        with self.assertRaises(schema.SchemaError):
            self.sample("second-order-extreme", 0)


class StageSchemaTest(unittest.TestCase):
    BLUR = {"name": "blur-gaussian", "pass": 2,
            "params": {"sigma_x": 1.0, "sigma_y": 1.0, "rotation_rad": 0.0, "kernel_size": 9}}

    def reject(self, mutate, fragment):
        st = copy.deepcopy(self.BLUR)
        mutate(st)
        with self.assertRaises(schema.SchemaError) as ctx:
            schema._validate_stage(st, "stage")
        self.assertIn(fragment, str(ctx.exception))

    def test_valid_stage_passes(self):
        schema._validate_stage(self.BLUR, "stage")

    def test_second_pass_has_narrower_sigma(self):
        self.reject(lambda s: s["params"].update(sigma_x=2.0), "sigma_x")
        ok = copy.deepcopy(self.BLUR)
        ok["pass"] = 1
        ok["params"]["sigma_x"] = 2.0
        schema._validate_stage(ok, "stage")

    def test_even_or_out_of_range_kernel_size_rejected(self):
        for size in (8, 5, 23):
            self.reject(lambda s, v=size: s["params"].update(kernel_size=v), "kernel_size")

    def test_unknown_parameter_rejected(self):
        self.reject(lambda s: s["params"].update(extra=1), "extra")

    def test_sinc_cutoff_floor_depends_on_kernel_size_and_final(self):
        def sinc(cutoff, size, final):
            return {"name": "sinc", "pass": 2, "params": {"cutoff_rad": cutoff, "kernel_size": size,
                                                            "final": final}}
        schema._validate_stage(sinc(math.pi / 4, 15, 0), "s")
        for bad in (sinc(math.pi / 4, 9, 0), sinc(math.pi / 4, 15, 1)):
            with self.assertRaises(schema.SchemaError):
                schema._validate_stage(bad, "s")

    def test_bool_is_not_a_valid_flag_or_choice(self):
        st = {"name": "noise-gaussian", "pass": 1, "params": {"sigma": 5.0, "gray": True}}
        with self.assertRaises(schema.SchemaError):
            schema._validate_stage(st, "s")


class ApplyTest(unittest.TestCase):
    def image(self):
        img = Image.new("RGB", (96, 80), (252, 250, 246))
        img.paste((20, 20, 20), (30, 20, 60, 50))
        return img

    def test_apply_is_deterministic_and_restores_size(self):
        st = stages.sample_stages("second-order-full", np.random.default_rng(4), True)
        a = stages.apply_stages(self.image(), st, 11)
        b = stages.apply_stages(self.image(), st, 11)
        self.assertEqual(a.size, (96, 80))
        self.assertEqual(a.tobytes(), b.tobytes())
        self.assertNotEqual(a.tobytes(), self.image().tobytes())

    def test_noise_depends_on_seed(self):
        st = [{"name": "noise-gaussian", "pass": 1, "params": {"sigma": 10.0, "gray": 0}}]
        a = stages.apply_stages(self.image(), st, 1)
        b = stages.apply_stages(self.image(), st, 2)
        self.assertNotEqual(a.tobytes(), b.tobytes())

    def test_poisson_noise_runs(self):
        st = [{"name": "noise-poisson", "pass": 1, "params": {"scale": 1.0, "gray": 1}}]
        self.assertEqual(stages.apply_stages(self.image(), st, 1).size, (96, 80))

    def test_sinc_rings_around_a_sharp_edge(self):
        st_blur = [{"name": "blur-gaussian", "pass": 1,
                    "params": {"sigma_x": 1.0, "sigma_y": 1.0, "rotation_rad": 0.0, "kernel_size": 9}}]
        st_sinc = [{"name": "sinc", "pass": 2, "params": {"cutoff_rad": math.pi / 3, "kernel_size": 15, "final": 1}}]
        base = self.image()
        blurred = np.asarray(stages.apply_stages(base, st_blur, 0), dtype=np.float64)
        sinc = np.asarray(stages.apply_stages(base, st_sinc, 0), dtype=np.float64)
        # Gaussian blur never overshoots the original range; a sinc filter does next to a hard edge.
        self.assertGreaterEqual(blurred.min(), 20 - 1e-6)
        self.assertLess(sinc.min(), 18)

    def test_invalid_stage_rejected_before_any_work(self):
        st = [{"name": "jpeg", "pass": 1, "params": {"quality": 5.0}}]
        with self.assertRaises(schema.SchemaError):
            stages.apply_stages(self.image(), st, 0)

    def test_unknown_stage_cannot_be_applied(self):
        with self.assertRaises(schema.SchemaError):
            stages.apply_stages(self.image(), [{"name": "future-op", "params": {}}], 0)


@needs_font
class GenerateSincTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)

    def gen(self, name, sinc):
        out = self.root / name
        generate.generate(make_spec(out, sinc=sinc, counts=(("train", 3), ("val", 2), ("test", 2))))
        return out

    def meta(self, out, page_id):
        return json.loads((out / f"meta/{page_id}.json").read_text(encoding="utf-8"))

    def test_sinc_flag_is_recorded_and_changes_only_degraded_output(self):
        on, off = self.gen("on", True), self.gen("off", False)
        # train-0002 uses second-order-mild; its clean page is identical, its degraded page differs.
        m_on, m_off = self.meta(on, "train-0002"), self.meta(off, "train-0002")
        self.assertEqual(m_on["degradation"]["family"], "second-order-mild")
        self.assertIs(m_on["degradation"]["sinc"], True)
        self.assertIs(m_off["degradation"]["sinc"], False)
        self.assertEqual(m_on["files"]["clean_png"]["sha256"], m_off["files"]["clean_png"]["sha256"])
        self.assertEqual(m_on["ground_truth"], m_off["ground_truth"])
        self.assertNotIn("sinc", [s["name"] for s in m_off["degradation"]["stages"]])

    def test_single_stage_pages_have_no_sinc_field(self):
        out = self.gen("on", True)
        self.assertNotIn("sinc", self.meta(out, "train-0000")["degradation"])
        self.assertNotIn("stages", self.meta(out, "train-0000")["degradation"])

    def test_second_order_generation_is_byte_deterministic(self):
        a, b = self.gen("a", True), self.gen("b", True)
        for rel in ("degraded/train-0002.png", "pdf/train-0002.pdf", "meta/train-0002.json",
                    "degraded/test-0001.png"):
            self.assertEqual((a / rel).read_bytes(), (b / rel).read_bytes(), rel)

    def test_held_out_families_do_not_appear_in_train(self):
        out = self.gen("a", True)
        splits = json.loads((out / "manifest.json").read_text(encoding="utf-8"))["splits"]
        self.assertTrue({"second-order-mid", "second-order-full"}.isdisjoint(splits["train"]["degradation_families"]))
        self.assertIn("second-order-mild", splits["train"]["degradation_families"])


if __name__ == "__main__":
    unittest.main()
