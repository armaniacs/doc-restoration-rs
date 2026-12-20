import unittest

import numpy as np

from docres import tiling


class PlanTest(unittest.TestCase):
    def test_tiles_cover_every_pixel(self):
        for h, w, tile, overlap in ((877, 620, 256, 16), (256, 256, 256, 16), (300, 700, 64, 8), (10, 10, 64, 8)):
            cover = np.zeros((max(h, tile), max(w, tile)), dtype=int)
            for y, x in tiling.plan(h, w, tile, overlap):
                self.assertGreaterEqual(y, 0)
                self.assertLessEqual(y + tile, cover.shape[0])
                self.assertLessEqual(x + tile, cover.shape[1])
                cover[y:y + tile, x:x + tile] += 1
            self.assertTrue((cover >= 1).all(), (h, w))

    def test_a4_at_150dpi_uses_48_tiles_of_256_with_16_overlap(self):
        self.assertEqual(len(tiling.plan(1754, 1240, 256, 16)), 48)

    def test_invalid_parameters_rejected(self):
        for tile, overlap in ((4, 0), (64, -1), (64, 32), (64, 40)):
            with self.assertRaises(tiling.TilingError):
                tiling.plan(100, 100, tile, overlap)
        with self.assertRaises(tiling.TilingError):
            tiling.plan(0, 10, 64, 8)


class SplitMergeTest(unittest.TestCase):
    def roundtrip(self, h, w, tile=64, overlap=8, seed=0):
        img = np.random.default_rng(seed).random((h, w, 3)).astype(np.float32)
        tiles, corners = tiling.split(img, tile, overlap)
        self.assertEqual(tiles.shape[1:], (3, tile, tile))
        self.assertEqual(tiles.dtype, np.float32)
        return img, tiling.merge(tiles, corners, h, w, overlap)

    def test_identity_roundtrip_for_many_shapes(self):
        for h, w in ((64, 64), (100, 100), (200, 130), (65, 400), (30, 50), (1, 1), (63, 129)):
            if min(h, w) < 2:
                continue  # reflect padding needs at least two pixels
            img, out = self.roundtrip(h, w)
            self.assertEqual(out.shape, img.shape)
            self.assertTrue(np.allclose(out, img, atol=1e-6), (h, w))

    def test_zero_overlap_roundtrip(self):
        img, out = self.roundtrip(150, 90, overlap=0)
        self.assertTrue(np.allclose(out, img, atol=1e-6))

    def test_blending_hides_a_constant_offset_seam(self):
        img = np.zeros((128, 128, 3), dtype=np.float32)
        tiles, corners = tiling.split(img, 64, 16)
        tiles = tiles + np.arange(len(tiles), dtype=np.float32)[:, None, None, None] * 0.01
        out = tiling.merge(tiles, corners, 128, 128, 16)
        step = np.abs(np.diff(out[:, :, 0], axis=1)).max()
        self.assertLess(step, 0.01)

    def test_non_finite_values_rejected(self):
        img = np.zeros((64, 64, 3), dtype=np.float32)
        img[3, 3, 0] = np.nan
        with self.assertRaises(tiling.TilingError):
            tiling.split(img, 64, 8)
        tiles, corners = tiling.split(np.zeros((64, 64, 3), dtype=np.float32), 64, 8)
        tiles[0, 0, 0, 0] = np.inf
        with self.assertRaises(tiling.TilingError):
            tiling.merge(tiles, corners, 64, 64, 8)

    def test_bad_shapes_rejected(self):
        with self.assertRaises(tiling.TilingError):
            tiling.split(np.zeros((64, 64), dtype=np.float32), 64, 8)
        with self.assertRaises(tiling.TilingError):
            tiling.merge(np.zeros((2, 3, 64, 64), dtype=np.float32), [(0, 0)], 64, 64, 8)


if __name__ == "__main__":
    unittest.main()
