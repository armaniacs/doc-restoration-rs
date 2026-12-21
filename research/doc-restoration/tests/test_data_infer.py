import tempfile
import unittest
from pathlib import Path
from unittest import mock

import numpy as np

from docres import data, generate, infer

from .test_generate import make_spec, needs_font


class RssParseTest(unittest.TestCase):
    def test_macos_and_gnu_formats(self):
        self.assertEqual(infer._parse_peak_rss_kb("      12345678  maximum resident set size\n"), 12345678 // 1024)
        self.assertEqual(infer._parse_peak_rss_kb("\tMaximum resident set size (kbytes): 4321\n"), 4321)
        self.assertIsNone(infer._parse_peak_rss_kb("nothing here"))


class InferGuardTest(unittest.TestCase):
    def test_missing_harness_is_reported(self):
        with self.assertRaises(infer.InferenceError):
            infer.run_tract(Path("/nonexistent/harness"), Path("m.onnx"), np.zeros((1, 3, 8, 8), np.float32), 8)

    def test_test_split_needs_explicit_unseal(self):
        with self.assertRaises(infer.InferenceError) as ctx:
            infer.restore_dataset(Path("/nonexistent"), "test", Path("m.onnx"), Path("h"), Path("o"), 256, 16)
        self.assertIn("sealed", str(ctx.exception))


@needs_font
class DataGuardTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.dataset = Path(cls.tmp.name) / "ds"
        generate.generate(make_spec(cls.dataset, size_px=(480, 640), counts=(("train", 4), ("val", 3), ("test", 3))))

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_test_split_is_never_loaded(self):
        with self.assertRaises(data.DataError):
            data.load_pairs(self.dataset, "test")

    def test_train_and_val_load_without_touching_test_files(self):
        real_read = data._read

        def guarded(path):
            if "test-" in Path(path).name:
                raise AssertionError(f"test file was read: {path}")
            return real_read(path)

        with mock.patch.object(data, "_read", guarded):
            train = data.load_pairs(self.dataset, "train")
            val = data.load_pairs(self.dataset, "val")
        self.assertEqual(len(train), 4)
        self.assertEqual(len(val), 3)

    def test_pairs_are_aligned_and_bounded(self):
        pair = data.load_pairs(self.dataset, "train", limit=1)[0]
        self.assertEqual(pair.clean.shape, pair.degraded.shape)
        self.assertGreaterEqual(float(pair.clean.min()), 0.0)
        self.assertLessEqual(float(pair.clean.max()), 1.0)
        self.assertTrue(pair.ink.any())

    def test_patch_sampling_is_deterministic_and_shaped(self):
        pair = data.load_pairs(self.dataset, "train", limit=1)[0]
        a = data.sample_patch(pair, 64, np.random.default_rng(3))
        b = data.sample_patch(pair, 64, np.random.default_rng(3))
        self.assertEqual(a[0].shape, (3, 64, 64))
        self.assertEqual(a[2].shape, (64, 64))
        for x, y in zip(a, b):
            self.assertTrue(np.array_equal(x, y))
        with self.assertRaises(data.DataError):
            data.sample_patch(pair, 4096, np.random.default_rng(0))

    def test_tampered_dataset_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            copy = Path(tmp) / "ds"
            generate.generate(make_spec(copy, size_px=(480, 640), counts=(("train", 1), ("val", 1), ("test", 1))))
            (copy / "clean/train-0000.png").write_bytes(b"x")
            with self.assertRaises(data.DataError):
                data.load_pairs(copy, "train")


if __name__ == "__main__":
    unittest.main()
