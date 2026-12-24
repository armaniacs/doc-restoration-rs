from __future__ import annotations

import os
import unittest
from pathlib import Path

import numpy as np

try:
    import torch  # noqa: F401
    from docres import train
    HAS_TORCH = True
except ModuleNotFoundError:
    HAS_TORCH = False

CONFIG_PATH = Path(__file__).resolve().parent.parent / "configs" / "v020-rc-2x-multiscale.json"


@unittest.skipUnless(HAS_TORCH, "torch training extra not installed")
class V020MultiscaleTests(unittest.TestCase):
    def test_config_loads_cleanly(self) -> None:
        cfg = train.load_config(CONFIG_PATH)
        self.assertEqual(cfg["model"]["scale"], 2)
        self.assertEqual(cfg["steps"], 3200)
        self.assertIn("small_text_augment", cfg)
        self.assertGreater(cfg["small_text_augment"]["prob"], 0.0)

    def test_small_text_augment_alignment_and_determinism(self) -> None:
        fonts_dir = os.environ.get("DOCRES_FONTS_DIR")
        if not fonts_dir:
            self.skipTest("DOCRES_FONTS_DIR not set")
        font_paths = train._resolve_font_paths(Path(fonts_dir))
        self.assertTrue(font_paths, "expected OFL fonts under DOCRES_FONTS_DIR")
        st = {"prob": 1.0, "min_font_px": 9, "max_font_px": 16}

        r1 = np.random.default_rng(123)
        deg1, clean1, ink1, prot1, holes1 = train.synthesize_small_text_patch(128, 128, 2, font_paths, st, r1)
        r2 = np.random.default_rng(123)
        deg2, clean2, ink2, prot2, holes2 = train.synthesize_small_text_patch(128, 128, 2, font_paths, st, r2)

        self.assertEqual(deg1.shape, (3, 64, 64))
        self.assertEqual(clean1.shape, (3, 128, 128))
        self.assertEqual(ink1.shape, (128, 128))
        self.assertEqual(prot1.shape, (128, 128))
        self.assertEqual(holes1.shape, (128, 128))
        self.assertTrue(np.isfinite(deg1).all() and np.isfinite(clean1).all())
        self.assertTrue((deg1 >= 0.0).all() and (deg1 <= 1.0).all())
        self.assertGreater(float(ink1.sum()), 0.0)
        np.testing.assert_array_equal(deg1, deg2)
        np.testing.assert_array_equal(clean1, clean2)


if __name__ == "__main__":
    unittest.main()
