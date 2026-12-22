import importlib.util
import json
import os
import tempfile
import unittest
from pathlib import Path

import numpy as np

from docres import generate

from .test_generate import make_spec, needs_font

HAS_TORCH = all(
    importlib.util.find_spec(name) is not None for name in ("torch", "onnx", "onnxscript"))
needs_torch = unittest.skipUnless(HAS_TORCH, "training extras (torch, onnx) are not installed")
HARNESS = os.environ.get("DOCRES_TRACT_HARNESS")
needs_harness = unittest.skipUnless(HARNESS and Path(HARNESS).is_file(), "set DOCRES_TRACT_HARNESS to the built harness")

SMALL_CONFIG = {
    "seed": 0, "model": {"width": 8, "blocks": [1, 1, 1], "expansion": 2}, "patch": 64, "batch": 4,
    "steps": 4, "lr": 0.002, "weight_decay": 0.0, "ink_weight": 4.0, "ssim_weight": 0.2,
    "ink_patch_prob": 0.7, "val_every": 2, "val_patches": 8, "device": "cpu",
}


@needs_torch
class ModelTest(unittest.TestCase):
    def test_untrained_model_is_identity_and_bounded(self):
        import torch
        from docres.model import ModelConfig, RestorationNet
        net = RestorationNet(ModelConfig(width=8, blocks=(1, 1, 1))).eval()
        x = torch.rand(1, 3, 64, 64)
        self.assertTrue(torch.allclose(net(x), x, atol=1e-6))

    def test_output_is_clamped(self):
        import torch
        from docres.model import ModelConfig, RestorationNet
        net = RestorationNet(ModelConfig(width=8, blocks=(1, 1, 1))).eval()
        with torch.no_grad():
            net.tail.bias.fill_(5.0)
            y = net(torch.rand(1, 3, 32, 32))
        self.assertLessEqual(float(y.max()), 1.0)
        self.assertGreaterEqual(float(y.min()), 0.0)

    def test_config_json_roundtrip(self):
        from docres.model import ModelConfig
        cfg = ModelConfig(width=12, blocks=(2, 1, 3), expansion=3)
        self.assertEqual(ModelConfig.from_json(cfg.to_json()), cfg)


@needs_torch
class AugmentTest(unittest.TestCase):
    CFG = {"augment": {"prob": 1.0, "illumination_max": 0.2, "noise_sigma_max": 10.0}}

    def patch(self):
        return np.full((3, 32, 32), 0.9, dtype=np.float32)

    def test_disabled_or_unlucky_draw_leaves_input_unchanged(self):
        from docres import train
        x = self.patch()
        self.assertIs(train.photometric_augment(x, {}, np.random.default_rng(0)), x)
        off = {"augment": {"prob": 0.0, "illumination_max": 0.2, "noise_sigma_max": 10.0}}
        self.assertIs(train.photometric_augment(x, off, np.random.default_rng(0)), x)

    def test_augmented_patch_is_bounded_deterministic_and_darker_or_equal(self):
        from docres import train
        a = train.photometric_augment(self.patch(), self.CFG, np.random.default_rng(5))
        b = train.photometric_augment(self.patch(), self.CFG, np.random.default_rng(5))
        self.assertTrue(np.array_equal(a, b))
        self.assertEqual(a.shape, (3, 32, 32))
        self.assertTrue(0.0 <= float(a.min()) and float(a.max()) <= 1.0)
        self.assertFalse(np.array_equal(a, self.patch()))
        self.assertLess(float(a.mean()), 0.9 + 0.02)

    def test_validation_patches_are_never_augmented(self):
        from docres import data, train
        cfg = dict(SMALL_CONFIG, **self.CFG, val_patches=4)
        pair = data.Pair("p", "f", np.full((64, 64, 3), 0.9, np.float32), np.full((64, 64, 3), 0.9, np.float32),
                         np.zeros((64, 64), dtype=bool))
        x, y, _ = train.fixed_val_patches([pair], cfg)
        self.assertTrue(np.allclose(x.numpy(), 0.9))


@needs_torch
class ConfigTest(unittest.TestCase):
    def write(self, tmp, **override):
        path = Path(tmp) / "c.json"
        path.write_text(json.dumps({**SMALL_CONFIG, **override}), encoding="utf-8")
        return path

    def test_invalid_configs_rejected(self):
        from docres import train
        with tempfile.TemporaryDirectory() as tmp:
            for override in ({"patch": 30}, {"steps": 0}, {"device": "cuda"}):
                with self.assertRaises(train.TrainConfigError, msg=str(override)):
                    train.load_config(self.write(tmp, **override))
            path = Path(tmp) / "missing.json"
            path.write_text("{}", encoding="utf-8")
            with self.assertRaises(train.TrainConfigError):
                train.load_config(path)
            with self.assertRaises(train.TrainConfigError):
                train.load_config(Path(tmp) / "absent.json")


@needs_torch
@needs_font
class PipelineTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.root = Path(cls.tmp.name)
        cls.dataset = cls.root / "ds"
        generate.generate(make_spec(cls.dataset, size_px=(320, 320), counts=(("train", 4), ("val", 3), ("test", 3))))

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def run_training(self, name="run"):
        from docres import train
        cfg = self.root / f"{name}.json"
        cfg.write_text(json.dumps(SMALL_CONFIG), encoding="utf-8")
        out = self.root / name
        result = train.train(cfg, self.dataset, out)
        return out, result

    def test_training_writes_checkpoints_logs_and_provenance(self):
        out, result = self.run_training("a")
        for name in ("ckpt_best.pt", "ckpt_last.pt", "config.json", "meta.json", "train_log.jsonl"):
            self.assertTrue((out / name).is_file(), name)
        meta = json.loads((out / "meta.json").read_text(encoding="utf-8"))
        self.assertEqual(meta["splits_read"], ["train", "val"])
        self.assertEqual(meta["pretrained_weights"], "none (random initialisation)")
        self.assertEqual(len(meta["dataset_manifest_sha256"]), 64)
        self.assertEqual(len((out / "train_log.jsonl").read_text().splitlines()), SMALL_CONFIG["steps"])
        self.assertTrue(np.isfinite(result["best_val_loss"]))

    def test_training_never_reads_test_files(self):
        from unittest import mock
        from docres import data
        real_read = data._read

        def guarded(path):
            if "test-" in Path(path).name:
                raise AssertionError(f"test file was read: {path}")
            return real_read(path)

        with mock.patch.object(data, "_read", guarded):
            self.run_training("guarded")

    def test_non_empty_output_directory_is_refused(self):
        from docres import train
        cfg = self.root / "c.json"
        cfg.write_text(json.dumps(SMALL_CONFIG), encoding="utf-8")
        out = self.root / "busy"
        out.mkdir()
        (out / "x").write_text("x")
        with self.assertRaises(train.TrainConfigError):
            train.train(cfg, self.dataset, out)

    def test_export_audit_records_static_shapes_operators_and_hash(self):
        from docres.export import export_onnx, load_checkpoint
        out, _ = self.run_training("exp")
        model, state = load_checkpoint(out / "ckpt_best.pt")
        info = export_onnx(model, self.root / "m.onnx", 64, {"step": state["step"]})
        self.assertEqual(info["input"]["shape"], [1, 3, 64, 64])
        self.assertEqual(info["opset"], 17)
        self.assertEqual(len(info["sha256"]), 64)
        self.assertTrue(set(info["operators"]) <= {"Add", "Clip", "Constant", "Conv", "DepthToSpace",
                                                    "Identity", "Relu"}, info["operators"])
        self.assertTrue((self.root / "m.audit.json").is_file())
        self.assertEqual(info["license"], "MIT OR Apache-2.0")

    def test_export_rejects_tile_not_multiple_of_four(self):
        from docres.export import ExportError, export_onnx
        from docres.model import ModelConfig, RestorationNet
        with self.assertRaises(ExportError):
            export_onnx(RestorationNet(ModelConfig(width=8, blocks=(1, 1, 1))), self.root / "bad.onnx", 62)

    @needs_harness
    def test_tract_output_matches_pytorch(self):
        import torch
        from docres import infer
        from docres.export import export_onnx, load_checkpoint
        out, _ = self.run_training("tract")
        model, _ = load_checkpoint(out / "ckpt_best.pt")
        onnx_path = self.root / "t.onnx"
        export_onnx(model, onnx_path, 64)
        image = np.random.default_rng(0).random((100, 90, 3)).astype(np.float32)
        restored, report = infer.restore_image(image, Path(HARNESS), onnx_path, 64, 8)
        from docres import tiling
        tiles, corners = tiling.split(image, 64, 8)
        with torch.no_grad():
            expected = model(torch.from_numpy(tiles)).numpy()
        reference = np.clip(tiling.merge(expected, corners, 100, 90, 8), 0, 1)
        self.assertEqual(restored.shape, image.shape)
        self.assertLess(float(np.abs(restored - reference).max()), 1e-3)
        self.assertGreater(report["warm_per_tile_median_ms"], 0)


if __name__ == "__main__":
    unittest.main()
