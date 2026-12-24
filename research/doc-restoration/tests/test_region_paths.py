from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

import numpy as np
from PIL import Image

from docres import cli, region_paths


class RegionPathsTests(unittest.TestCase):
    def test_feather_mask_and_composite_weights_sum_to_one(self) -> None:
        base = np.full((64, 64, 3), 200, dtype=np.uint8)
        restored = np.full((64, 64, 3), 100, dtype=np.uint8)
        mask = region_paths.feather_mask((10, 10, 50, 50), (64, 64), feather_px=6)
        self.assertEqual(mask.shape, (64, 64))
        self.assertTrue(np.all((mask >= 0.0) & (mask <= 1.0)))
        self.assertTrue(np.allclose(mask + (1.0 - mask), 1.0))
        comp = region_paths.feather_composite(base, restored, mask)
        self.assertEqual(int(comp[0, 0, 0]), 200)
        self.assertEqual(int(comp[30, 30, 0]), 100)
        self.assertTrue(100 < int(comp[11, 30, 0]) < 200)

    def test_dynamic_pad_and_aspect_grouping(self) -> None:
        padded = region_paths.dynamic_pad_box((20, 20, 50, 34), (100, 100), pad=8, multiple=16)
        self.assertEqual((padded[2] - padded[0]) % 16, 0)
        self.assertEqual((padded[3] - padded[1]) % 16, 0)
        self.assertLessEqual(padded[0], 20)
        self.assertGreaterEqual(padded[2], 50)

        groups = region_paths.group_boxes_by_aspect(
            [(0, 0, 100, 20), (0, 0, 120, 24), (0, 0, 20, 100)], ratio_tol=1.5
        )
        self.assertEqual(len(groups), 2)

    def test_fallback_on_empty_and_low_confidence(self) -> None:
        img = np.full((64, 64, 3), 240, dtype=np.uint8)
        called = []

        def _restore(crop: np.ndarray) -> np.ndarray:
            called.append(crop.shape)
            return np.zeros_like(crop)

        out_empty, info_empty = region_paths.restore_with_path("region_limited", img, [], [], _restore)
        self.assertTrue(info_empty["fallback_triggered"])
        np.testing.assert_array_equal(out_empty, img)
        self.assertEqual(called, [])

        out_low, info_low = region_paths.restore_with_path(
            "vertical_rotated", img, [(8, 8, 24, 56)], [True], _restore, confidence=0.1, min_confidence=0.3
        )
        self.assertTrue(info_low["fallback_triggered"])
        np.testing.assert_array_equal(out_low, img)
        self.assertEqual(called, [])

    def test_vertical_rotation_round_trip_identity(self) -> None:
        img = np.full((80, 64, 3), 245, dtype=np.uint8)
        img[20:60, 26:30] = 30
        seen_shapes = []

        def _identity(crop: np.ndarray) -> np.ndarray:
            seen_shapes.append(crop.shape)
            return crop.copy()

        out, info = region_paths.restore_with_path(
            "vertical_rotated",
            img,
            [(18, 12, 38, 68)],
            [True],
            _identity,
            feather_px=0,
            pad=4,
            multiple=16,
        )
        self.assertFalse(info["fallback_triggered"])
        self.assertEqual(info["vertical_rotated_count"], 1)
        # Rotated crop must be wider than tall.
        self.assertGreater(seen_shapes[0][1], seen_shapes[0][0])
        np.testing.assert_array_equal(out, img)

    def test_detect_fallback_boxes_blank_returns_empty(self) -> None:
        blank = np.full((64, 64, 3), 250, dtype=np.uint8)
        self.assertEqual(region_paths.detect_fallback_boxes(blank), [])

    def test_cli_region_bench_parser(self) -> None:
        args = cli._parser().parse_args(
            [
                "region-bench",
                "--dataset", "/tmp/ds",
                "--split", "val",
                "--cli", "/tmp/cli",
                "--models-dir", "/tmp/m",
                "--out", "/tmp/out",
            ]
        )
        self.assertEqual(args.command, "region-bench")
        self.assertEqual(args.split, "val")


if __name__ == "__main__":
    unittest.main()
