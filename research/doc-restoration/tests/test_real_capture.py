from __future__ import annotations

import json
import shutil
import tempfile
import unittest
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

from docres import cli, real_capture
from docres.fonts import sha256_file


def _make_gt(size: tuple[int, int] = (80, 80)) -> Image.Image:
    im = Image.new("RGB", size, (250, 250, 250))
    draw = ImageDraw.Draw(im)
    draw.rectangle((16, 20, 60, 28), fill=(25, 25, 25))
    draw.rectangle((22, 42, 34, 66), fill=(35, 35, 35))
    return im


def _write_ledger(root: Path, *, tamper_sha: bool = False) -> Path:
    (root / "gt").mkdir(parents=True, exist_ok=True)
    (root / "captures").mkdir(parents=True, exist_ok=True)
    gt_path = root / "gt" / "p0.png"
    cap_path = root / "captures" / "c0.png"
    gt = _make_gt()
    gt.save(gt_path)
    # Simulate a +3px X / +2px Y shifted capture.
    cap_arr = np.full((80, 80, 3), 245, dtype=np.uint8)
    gt_arr = np.asarray(gt, dtype=np.uint8)
    cap_arr[2:, 3:] = gt_arr[:-2, :-3]
    Image.fromarray(cap_arr).save(cap_path)

    ledger = {
        "schema": real_capture.LEDGER_SCHEMA,
        "entries": [
            {
                "capture_id": "cap-0001",
                "source_page_id": "val-0000",
                "device_type": "flatbed-150dpi",
                "dpi": 150,
                "lighting": "scanner-led",
                "skew_deg": 0.0,
                "compression": "png",
                "captured_date": "2026-12-24",
                "rights_attestation": "Self-generated synthetic page for unit test.",
                "clean_gt_relpath": "gt/p0.png",
                "clean_gt_sha256": "0" * 64 if tamper_sha else sha256_file(gt_path),
                "capture_relpath": "captures/c0.png",
                "capture_sha256": sha256_file(cap_path),
            }
        ],
    }
    lp = root / "ledger.json"
    lp.write_text(json.dumps(ledger), encoding="utf-8")
    return lp


class RealCaptureTests(unittest.TestCase):
    def test_ensure_real_capture_dir_allows_external_and_eval_local_only(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            repo = Path(td) / "repo"
            (repo / ".git").mkdir(parents=True)
            tracked = repo / "research" / "caps"
            eval_local = repo / "eval-local" / "caps"
            outside = Path(td) / "outside"
            with self.assertRaises(real_capture.RealCaptureError):
                real_capture.ensure_real_capture_dir(tracked, repo_root=repo)
            self.assertEqual(real_capture.ensure_real_capture_dir(eval_local, repo_root=repo), eval_local.resolve())
            self.assertEqual(real_capture.ensure_real_capture_dir(outside, repo_root=repo), outside.resolve())

    def test_audit_accepts_valid_and_rejects_sha_mismatch(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td) / "caps"
            _write_ledger(root, tamper_sha=False)
            audited = real_capture.audit_real_capture_ledger(root, repo_root=Path(td) / "fake-repo")
            self.assertEqual(audited["count"], 1)

            bad = Path(td) / "bad"
            _write_ledger(bad, tamper_sha=True)
            with self.assertRaises(real_capture.RealCaptureError) as ctx:
                real_capture.audit_real_capture_ledger(bad, repo_root=Path(td) / "fake-repo")
            self.assertIn("SHA-256 mismatch", str(ctx.exception))

    def test_align_capture_to_gt_recovers_translation(self) -> None:
        gt = np.asarray(_make_gt(), dtype=np.uint8)
        shifted = np.full_like(gt, 250)
        shifted[2:, 3:] = gt[:-2, :-3]
        aligned, info = real_capture.align_capture_to_gt(shifted, gt, max_shift=6)
        self.assertEqual((info["dx"], info["dy"]), (-3, -2))
        self.assertLess(info["post_rmse"], info["pre_rmse"])
        self.assertEqual(aligned.shape, gt.shape)

    def test_evaluate_real_capture_set_e2e_and_cli_parsing(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td) / "caps"
            out = Path(td) / "report"
            _write_ledger(root)

            def _stub(method_id: str, deg: Path, _lr: Path, dst: Path) -> float:
                shutil.copyfile(deg, dst)
                return 5.0 if method_id != "identity" else 0.0

            report = real_capture.evaluate_real_capture_set(
                root, ["identity", "classical-1x"], _stub, out, repo_root=Path(td) / "fake-repo"
            )
            self.assertEqual(report["count"], 1)
            self.assertTrue((out / "report.json").is_file())
            self.assertTrue((out / "report.md").is_file())

            args = cli._parser().parse_args(["real-capture", "audit", "--data-dir", str(root)])
            self.assertEqual(args.command, "real-capture")
            self.assertEqual(args.real_capture_command, "audit")


if __name__ == "__main__":
    unittest.main()
