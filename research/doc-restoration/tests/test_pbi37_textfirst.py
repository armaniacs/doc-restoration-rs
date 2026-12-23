import importlib.util
import json
import os
import tempfile
import unittest
from pathlib import Path

import numpy as np
from PIL import Image

from docres import audit, data, fonts, generate, tiling

HAS_TORCH = all(
    importlib.util.find_spec(name) is not None for name in ("torch", "onnx", "onnxscript"))
needs_torch = unittest.skipUnless(HAS_TORCH, "training extras (torch, onnx) are not installed")

FONTS_DIR = os.environ.get("DOCRES_FONTS_DIR")
HAS_BOTH_FONTS = bool(
    FONTS_DIR
    and (Path(FONTS_DIR) / "biz-udpgothic-regular/font.ttf").is_file()
    and (Path(FONTS_DIR) / "biz-udpmincho-regular/font.ttf").is_file()
)
needs_both_fonts = unittest.skipUnless(
    HAS_BOTH_FONTS, "set DOCRES_FONTS_DIR with both gothic and mincho fonts fetched")

HARNESS = os.environ.get("DOCRES_TRACT_HARNESS")
needs_harness = unittest.skipUnless(
    HARNESS and Path(HARNESS).is_file(), "set DOCRES_TRACT_HARNESS to the built harness")


class Pbi37DataAndManifestTest(unittest.TestCase):
    def test_font_manifest_pins_gothic_and_mincho(self):
        self.assertIn("biz-udpgothic-regular", fonts.FONT_MANIFEST)
        self.assertIn("biz-udpmincho-regular", fonts.FONT_MANIFEST)
        for fid in ("biz-udpgothic-regular", "biz-udpmincho-regular"):
            spec = fonts.FONT_MANIFEST[fid]
            self.assertTrue(spec.font_url.startswith("https://"))
            self.assertRegex(spec.font_url, r"/[0-9a-f]{40}/")
            self.assertEqual(len(spec.font_sha256), 64)
            self.assertEqual(len(spec.license_sha256), 64)
            self.assertEqual(spec.license_name, "OFL-1.1")

    def test_odd_dimensions_rejected_for_scale_2(self):
        with tempfile.TemporaryDirectory() as tmp:
            spec = generate.GenerationSpec(
                out_dir=Path(tmp) / "ds",
                fonts_dir=Path(tmp) / "fonts",
                scale=2,
                size_px=(321, 320),
            )
            with self.assertRaises(generate.GenerationError):
                generate.generate(spec)

    def test_crop_aligned_patch_scale_2_has_zero_shift(self):
        h_lr, w_lr = 40, 48
        clean = np.zeros((h_lr * 2, w_lr * 2, 3), dtype=np.float32)
        degraded = np.zeros((h_lr, w_lr, 3), dtype=np.float32)
        ink = np.zeros((h_lr * 2, w_lr * 2), dtype=bool)
        prot = np.zeros((h_lr * 2, w_lr * 2), dtype=bool)
        # Put an exact marker at LR (y=12, x=15) <-> HR (24:26, 30:32).
        degraded[12, 15] = 0.75
        clean[24:26, 30:32] = 0.75
        ink[24:26, 30:32] = True
        prot[24:26, 30:32] = True
        pair = data.Pair("p", "f", degraded, clean, ink, prot)
        d, c, i_m, p_m = data.crop_aligned_patch(pair, 8, 10, 16, scale=2)
        self.assertEqual(d.shape, (3, 16, 16))
        self.assertEqual(c.shape, (3, 32, 32))
        self.assertAlmostEqual(float(d[0, 4, 5]), 0.75, places=6)
        self.assertTrue(np.allclose(c[:, 8:10, 10:12], 0.75))
        self.assertTrue(i_m[8:10, 10:12].all())
        self.assertTrue(p_m[8:10, 10:12].all())

    def test_tiling_merge_scale_2_matches_expected_shape(self):
        img = np.random.default_rng(3).random((90, 100, 3)).astype(np.float32)
        tiles, corners = tiling.split(img, 64, 8)
        up = np.repeat(np.repeat(tiles, 2, axis=2), 2, axis=3)
        merged = tiling.merge(up, corners, 90, 100, 8, scale=2)
        expected = np.repeat(np.repeat(img, 2, axis=0), 2, axis=1)
        self.assertEqual(merged.shape, (180, 200, 3))
        self.assertLess(float(np.abs(merged - expected).max()), 1e-5)

    @needs_both_fonts
    def test_multifont_scale2_dataset_audits_and_is_deterministic(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            a, b = root / "a", root / "b"
            spec_kw = dict(
                fonts_dir=Path(FONTS_DIR),
                font_ids=("biz-udpgothic-regular", "biz-udpmincho-regular"),
                scale=2,
                base_seed=7,
                counts=(("train", 4), ("val", 2), ("test", 2)),
                size_px=(320, 480),
            )
            generate.generate(generate.GenerationSpec(out_dir=a, **spec_kw))
            generate.generate(generate.GenerationSpec(out_dir=b, **spec_kw))
            self.assertEqual(audit.audit_dataset(a), [])
            manifest = json.loads((a / "manifest.json").read_text(encoding="utf-8"))
            self.assertEqual(
                [f["id"] for f in manifest["fonts"]],
                ["biz-udpgothic-regular", "biz-udpmincho-regular"],
            )
            meta0 = json.loads((a / "meta/train-0000.json").read_text(encoding="utf-8"))
            meta1 = json.loads((a / "meta/train-0001.json").read_text(encoding="utf-8"))
            self.assertEqual(meta0["font"]["id"], "biz-udpgothic-regular")
            self.assertEqual(meta1["font"]["id"], "biz-udpmincho-regular")
            self.assertIn("degraded_lr_png", meta0["files"])
            with Image.open(a / meta0["files"]["degraded_lr_png"]["path"]) as lr_im:
                self.assertEqual(lr_im.size, (160, 240))
            self.assertEqual(
                (a / "degraded_lr/train-0000.png").read_bytes(),
                (b / "degraded_lr/train-0000.png").read_bytes(),
            )
            pairs = data.load_pairs(a, "train", scale=2)
            self.assertEqual(pairs[0].degraded.shape, (240, 160, 3))
            self.assertEqual(pairs[0].clean.shape, (480, 320, 3))
            self.assertEqual(pairs[0].protection.shape, (480, 320))
            self.assertFalse(bool((pairs[0].ink & pairs[0].protection).any()))
            self.assertIsNotNone(pairs[0].holes)
            self.assertFalse(bool((pairs[0].holes & pairs[0].protection).any()))
            self.assertFalse(bool((pairs[0].holes & pairs[0].ink).any()))

    @needs_both_fonts
    def test_glyph_fidelity_supports_multifont_manifest(self):
        from tools import glyph_fidelity
        with tempfile.TemporaryDirectory() as tmp:
            ds = Path(tmp) / "ds"
            generate.generate(generate.GenerationSpec(
                out_dir=ds,
                fonts_dir=Path(FONTS_DIR),
                font_ids=("biz-udpgothic-regular", "biz-udpmincho-regular"),
                scale=1,
                base_seed=11,
                counts=(("train", 2), ("val", 2), ("test", 0)),
                size_px=(320, 480),
            ))
            out_json = Path(tmp) / "gf.json"
            rc = glyph_fidelity.main([str(ds), "--fonts-dir", FONTS_DIR, "--split", "val", "--json", str(out_json)])
            self.assertEqual(rc, 0)
            summary = json.loads(out_json.read_text(encoding="utf-8"))
            self.assertGreater(summary["clean"]["accuracy"], 0.90)


@needs_torch
class Pbi37LossAndModelTest(unittest.TestCase):
    def test_text_weighted_loss_gradient_ratio_and_zero_all_one_masks(self):
        import torch
        from docres.train import loss_fn
        cfg = {
            "ink_weight": 6.0,
            "ink_dilate": 1,
            "ssim_weight": 0.0,
            "grad_weight": 0.5,
            "protect_weight": 1.5,
            "aux_mask_weight": 0.2,
        }
        target = torch.ones(1, 3, 32, 32)
        pred = (target - 0.2).clone().requires_grad_(True)
        ink = torch.zeros(1, 32, 32)
        ink[:, 12:20, 12:20] = 1.0
        prot = torch.zeros(1, 32, 32)
        prot[:, 0:4, 0:4] = 1.0
        logits = torch.zeros(1, 1, 32, 32, requires_grad=True)
        loss, parts = loss_fn(pred, target, ink, cfg, protection=prot, mask_logits=logits)
        self.assertTrue({"l1", "ssim", "grad", "protect", "aux_mask"} <= set(parts))
        loss.backward()
        ink_grad = float(pred.grad[:, :, 14:18, 14:18].abs().mean())
        paper_grad = float(pred.grad[:, :, 24:28, 24:28].abs().mean())
        self.assertGreater(ink_grad, paper_grad * 5.0)
        self.assertTrue(torch.isfinite(logits.grad).all())

        # Extreme masks (all zeros and all ones) must not produce NaN.
        for fill in (0.0, 1.0):
            m = torch.full((1, 32, 32), fill)
            l, _ = loss_fn(target - 0.1, target, m, cfg, protection=m, mask_logits=torch.zeros(1, 1, 32, 32))
            self.assertTrue(torch.isfinite(l))

    def test_2x_model_is_block_repeat_identity_and_clamped(self):
        import torch
        from docres.model import ModelConfig, RestorationNet
        cfg = ModelConfig(width=8, blocks=(1, 1, 1), expansion=2, scale=2)
        net = RestorationNet(cfg).eval()
        x = torch.rand(1, 3, 32, 32)
        y = net(x)
        expected = x.repeat_interleave(2, dim=2).repeat_interleave(2, dim=3)
        self.assertEqual(tuple(y.shape), (1, 3, 64, 64))
        self.assertTrue(torch.allclose(y, expected, atol=1e-6))

        with torch.no_grad():
            net.tail.bias.fill_(5.0)
            y_hi = net(x)
        self.assertLessEqual(float(y_hi.max()), 1.0)
        self.assertGreaterEqual(float(y_hi.min()), 0.0)

    def test_aux_mask_model_returns_rgb_and_logits_and_exports(self):
        import torch
        from docres.export import export_onnx
        from docres.model import ModelConfig, RestorationNet
        with tempfile.TemporaryDirectory() as tmp:
            cfg = ModelConfig(width=8, blocks=(1, 1, 1), expansion=2, scale=1, aux_mask_head=True)
            net = RestorationNet(cfg).eval()
            x = torch.rand(1, 3, 32, 32)
            out, logits = net.forward_with_aux(x)
            self.assertEqual(tuple(out.shape), (1, 3, 32, 32))
            self.assertEqual(tuple(logits.shape), (1, 1, 32, 32))
            self.assertTrue(torch.allclose(out, x, atol=1e-6))

            onnx_path = Path(tmp) / "aux1x.onnx"
            info = export_onnx(net, onnx_path, 32)
            self.assertEqual(info["output"]["shape"], [1, 3, 32, 32])
            self.assertEqual(info["opset"], 17)
            self.assertTrue(info["aux_mask_head"])
            self.assertTrue(
                set(info["operators"]) <= {
                    "Add", "Clip", "Constant", "Conv", "DepthToSpace", "Identity", "Mul", "Relu", "Sigmoid"
                },
                info["operators"],
            )

    @needs_harness
    def test_2x_and_aux_mask_onnx_match_pytorch_in_tract(self):
        import torch
        from docres import infer
        from docres.export import export_onnx
        from docres.model import ModelConfig, RestorationNet
        with tempfile.TemporaryDirectory() as tmp:
            for name, cfg, tile, scale in (
                ("sr2x", ModelConfig(width=8, blocks=(1, 1, 1), scale=2), 32, 2),
                ("aux1x", ModelConfig(width=8, blocks=(1, 1, 1), scale=1, aux_mask_head=True), 32, 1),
            ):
                torch.manual_seed(0)
                net = RestorationNet(cfg).eval()
                with torch.no_grad():
                    net.tail.weight.normal_(0.0, 0.05)
                onnx_path = Path(tmp) / f"{name}.onnx"
                info = export_onnx(net, onnx_path, tile)
                self.assertEqual(info["output"]["shape"], [1, 3, tile * scale, tile * scale])
                image = np.random.default_rng(1).random((50, 44, 3)).astype(np.float32)
                restored, _ = infer.restore_image(image, Path(HARNESS), onnx_path, tile, 8, scale=scale)
                tiles, corners = tiling.split(image, tile, 8)
                with torch.no_grad():
                    expected = net(torch.from_numpy(tiles)).numpy()
                ref = np.clip(tiling.merge(expected, corners, 50, 44, 8, scale=scale), 0.0, 1.0)
                self.assertEqual(restored.shape, (50 * scale, 44 * scale, 3))
                self.assertLess(float(np.abs(restored - ref).max()), 1e-3, name)

    def test_counter_mask_captures_ring_hole_and_excludes_protection(self):
        import torch
        from docres.train import compute_counter_mask, loss_fn
        ink = torch.zeros(1, 1, 25, 25)
        # 7x7 hollow ring (`。`-shape): strictly enclosed 3x3 interior hole.
        ink[:, :, 8:15, 8:15] = 1.0
        ink[:, :, 10:13, 10:13] = 0.0
        # Open C-shape / dakuten-like gap touching exterior: must stay 0.
        ink[:, :, 2:7, 2:4] = 1.0
        ink[:, :, 2:7, 5:7] = 1.0
        cm = compute_counter_mask(ink)
        self.assertTrue(bool((cm[:, :, 10:13, 10:13] == 1.0).all()))
        self.assertEqual(float(cm[:, :, 2:7, 4:5].sum()), 0.0)
        outside = cm.clone()
        outside[:, :, 10:13, 10:13] = 0.0
        self.assertEqual(float(outside.sum()), 0.0)

        cfg = {
            "ink_weight": 6.0,
            "ink_dilate": 1,
            "ssim_weight": 0.0,
            "counter_weight": 4.0,
            "counter_overdark_scale": 1.0,
            "protect_weight": 1.5,
            "protect_chroma_weight": 2.0,
        }
        target = torch.ones(1, 3, 25, 25)
        target[:, :, 8:15, 8:15] = 0.1
        target[:, :, 10:13, 10:13] = 1.0
        pred_open = target.clone()
        pred_filled = target.clone()
        pred_filled[:, :, 10:13, 10:13] = 0.1
        prot_zero = torch.zeros(1, 25, 25)
        l_open, p_open = loss_fn(pred_open, target, ink.squeeze(1), cfg, protection=prot_zero)
        l_filled, p_filled = loss_fn(pred_filled, target, ink.squeeze(1), cfg, protection=prot_zero)
        self.assertEqual(p_open["counter"], 0.0)
        self.assertGreater(p_filled["counter"], 0.0)
        self.assertGreater(float(l_filled), float(l_open))

        # Chromatic protection loss penalises hue shift inside protection.
        prot_box = torch.zeros(1, 25, 25)
        prot_box[:, 0:6, 0:6] = 1.0
        pred_tint = target.clone()
        pred_tint[:, 0, 0:6, 0:6] -= 0.2
        pred_tint[:, 2, 0:6, 0:6] += 0.2
        _, p_tint = loss_fn(pred_tint, target, ink.squeeze(1), cfg, protection=prot_box)
        self.assertGreater(p_tint["protect_chroma"], 0.1)

        # Extreme masks stay finite.
        for fill in (0.0, 1.0):
            m = torch.full((1, 25, 25), fill)
            l, _ = loss_fn(target - 0.1, target, m, cfg, protection=m, holes=m)
            self.assertTrue(torch.isfinite(l))

    def test_subwindow_ramp_augment_covers_uniformly_dark_patches(self):
        from docres import train
        cfg = {
            "augment": {
                "prob": 1.0,
                "illumination_max": 0.42,
                "noise_sigma_max": 0.0,
                "subwindow_ramp": True,
                "gray_noise_prob": 0.0,
            }
        }
        patch = np.full((3, 32, 32), 0.9, dtype=np.float32)
        a = train.photometric_augment(patch, cfg, np.random.default_rng(7))
        b = train.photometric_augment(patch, cfg, np.random.default_rng(7))
        self.assertTrue(np.array_equal(a, b))
        self.assertTrue(0.0 <= float(a.min()) and float(a.max()) <= 1.0)
        saw_fully_dark = any(
            float(train.photometric_augment(patch, cfg, np.random.default_rng(s)).max()) < 0.85
            for s in range(40)
        )
        self.assertTrue(saw_fully_dark, "expected some sub-window ramps to stay entirely below 0.85")

    def test_aux_residual_split_identity_and_export(self):
        import torch
        from docres.export import export_onnx
        from docres.model import ModelConfig, RestorationNet
        with tempfile.TemporaryDirectory() as tmp:
            cfg = ModelConfig(
                width=8, blocks=(1, 1, 1), expansion=2, scale=1,
                aux_mask_head=True, aux_residual_split=True,
            )
            net = RestorationNet(cfg).eval()
            x = torch.rand(1, 3, 32, 32)
            out, logits = net.forward_with_aux(x)
            self.assertEqual(tuple(out.shape), (1, 3, 32, 32))
            self.assertEqual(tuple(logits.shape), (1, 1, 32, 32))
            self.assertTrue(torch.allclose(out, x, atol=1e-6))

            onnx_path = Path(tmp) / "auxsplit1x.onnx"
            info = export_onnx(net, onnx_path, 32, checkpoint_meta={"model_config": cfg.to_json()})
            self.assertEqual(info["opset"], 17)
            self.assertTrue(info["checkpoint"]["model_config"]["aux_residual_split"])
            self.assertTrue(
                set(info["operators"]) <= {
                    "Add", "Clip", "Constant", "Conv", "DepthToSpace", "Identity", "Mul", "Relu", "Sigmoid"
                },
                info["operators"],
            )
            if HARNESS and Path(HARNESS).is_file():
                from docres import infer
                with torch.no_grad():
                    net.tail.weight.normal_(0.0, 0.03)
                    net.text_tail.weight.normal_(0.0, 0.05)
                export_onnx(net, onnx_path, 32)
                image = np.random.default_rng(2).random((48, 40, 3)).astype(np.float32)
                restored, _ = infer.restore_image(image, Path(HARNESS), onnx_path, 32, 8, scale=1)
                tiles, corners = tiling.split(image, 32, 8)
                with torch.no_grad():
                    expected = net(torch.from_numpy(tiles)).numpy()
                ref = np.clip(tiling.merge(expected, corners, 48, 40, 8, scale=1), 0.0, 1.0)
                self.assertLess(float(np.abs(restored - ref).max()), 1e-3)

    def test_chroma_weight_and_halftone_augment(self):
        import torch
        from docres import train
        cfg = {
            "ink_weight": 6.0,
            "ink_dilate": 0,
            "ssim_weight": 0.0,
            "chroma_weight": 1.5,
        }
        target = torch.full((1, 3, 24, 24), 0.1)
        ink = torch.ones(1, 24, 24)
        pred_neutral = target.clone()
        pred_red = target.clone()
        pred_red[:, 0] += 0.2
        l_n, p_n = train.loss_fn(pred_neutral, target, ink, cfg)
        l_r, p_r = train.loss_fn(pred_red, target, ink, cfg)
        self.assertEqual(p_n["chroma"], 0.0)
        self.assertGreater(p_r["chroma"], 0.5)
        self.assertGreater(float(l_r), float(l_n))

        for scale in (1, 2):
            lr_s = 32
            hr_s = lr_s * scale
            deg = np.full((3, lr_s, lr_s), 0.9, dtype=np.float32)
            clean = np.full((3, hr_s, hr_s), 0.9, dtype=np.float32)
            ink_m = np.ones((hr_s, hr_s), dtype=np.float32)
            prot_m = np.zeros((hr_s, hr_s), dtype=np.float32)
            hole_m = np.ones((hr_s, hr_s), dtype=np.float32)
            d2, c2, i2, p2, h2 = train.apply_halftone_augment(
                deg, clean, ink_m, prot_m, hole_m,
                {"halftone_augment": {"prob": 1.0}},
                np.random.default_rng(10 + scale),
                scale=scale,
            )
            self.assertTrue(bool((p2 > 0.5).any()))
            mask = p2 > 0.5
            self.assertFalse(bool((i2[mask] > 0.5).any()))
            self.assertFalse(bool((h2[mask] > 0.5).any()))
            self.assertTrue(0.0 <= float(d2.min()) and float(d2.max()) <= 1.0)
            self.assertTrue(0.0 <= float(c2.min()) and float(c2.max()) <= 1.0)
            # Clean target halftone is strictly achromatic (R == G == B).
            self.assertTrue(np.allclose(c2[0][mask], c2[1][mask]))
            self.assertTrue(np.allclose(c2[1][mask], c2[2][mask]))


if __name__ == "__main__":
    unittest.main()
