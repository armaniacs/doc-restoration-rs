from __future__ import annotations

import json
import shutil
import tempfile
import unittest
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

from docres import cli, external_bench


def _make_sample_rgb(size: tuple[int, int] = (64, 64)) -> Image.Image:
    im = Image.new("RGB", size, (245, 245, 245))
    draw = ImageDraw.Draw(im)
    # Dark stroke inside text box (0..32, 0..32)
    draw.rectangle((6, 8, 26, 14), fill=(25, 25, 25))
    # Colored figure inside protected box (32..64, 32..64)
    draw.rectangle((36, 36, 60, 60), fill=(40, 120, 200))
    return im


class ExternalBenchTests(unittest.TestCase):
    def test_ensure_external_dir_rejects_repo_paths(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            fake_repo = Path(td) / "repo"
            (fake_repo / ".git").mkdir(parents=True)
            inside = fake_repo / "out"
            outside = Path(td) / "external-out"
            with self.assertRaises(external_bench.ExternalBenchError):
                external_bench.ensure_external_dir(inside, repo_root=fake_repo)
            with self.assertRaises(external_bench.ExternalBenchError):
                external_bench.ensure_external_dir(fake_repo, repo_root=fake_repo)
            resolved = external_bench.ensure_external_dir(outside, repo_root=fake_repo)
            self.assertEqual(resolved, outside.resolve())

    def test_manga109s_requires_license_ack(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            with self.assertRaises(external_bench.ExternalBenchError) as ctx:
                external_bench.load_manga109s_samples(Path(td), ack_license=False)
            self.assertIn("--ack-manga109s-license", str(ctx.exception))

    def test_load_publaynet_manifest_and_coco_conversion(self) -> None:
        t_boxes, p_boxes = external_bench._extract_publaynet_boxes(
            [
                {"category_id": 1, "bbox": [10.2, 5.1, 20.4, 10.2]},
                {"category_id": 4, "bbox": [30, 30, 50, 50]},
            ],
            64,
            64,
        )
        self.assertEqual(t_boxes, [(10, 5, 31, 16)])
        self.assertEqual(p_boxes, [(30, 30, 64, 64)])

        t_dict, p_dict = external_bench._extract_publaynet_boxes(
            {"category_id": [2, 5], "bbox": [[1, 2, 10, 12], [20, 20, 10, 10]]},
            64,
            64,
        )
        self.assertEqual(t_dict, [(1, 2, 11, 14)])
        self.assertEqual(p_dict, [(20, 20, 30, 30)])

        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            (root / "images").mkdir()
            _make_sample_rgb().save(root / "images" / "p0.png")
            manifest = {
                "items": [
                    {
                        "sample_id": "publaynet-val-00000",
                        "row_idx": 0,
                        "image": "images/p0.png",
                        "text_boxes": [[0, 0, 32, 32]],
                        "protected_boxes": [[32, 32, 64, 64]],
                    }
                ]
            }
            (root / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")
            samples = external_bench.load_publaynet_samples(root, limit=1)
            self.assertEqual(len(samples), 1)
            self.assertEqual(samples[0].text_boxes, [(0, 0, 32, 32)])
            self.assertEqual(samples[0].protected_boxes, [(32, 32, 64, 64)])

    def test_load_manga109s_samples_and_strict_volume_cap(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            ann = root / "annotations"
            imgs = root / "images" / "BookA"
            ann.mkdir(parents=True)
            imgs.mkdir(parents=True)
            pages_xml = []
            for idx in range(10):
                _make_sample_rgb().save(imgs / f"{idx:03d}.jpg", format="JPEG")
                pages_xml.append(
                    f'<page index="{idx}" width="64" height="64">'
                    f'<frame id="f{idx}" xmin="0" ymin="0" xmax="60" ymax="60"/>'
                    f'<text id="t{idx}" xmin="4" ymin="4" xmax="28" ymax="20">a</text>'
                    f"</page>"
                )
            xml_text = f'<book title="BookA"><pages>{"".join(pages_xml)}</pages></book>'
            (ann / "BookA.xml").write_text(xml_text, encoding="utf-8")
            # For 10 pages, strict <20% allows at most 1 page even if max_pages_per_volume=5.
            samples = external_bench.load_manga109s_samples(
                root, ack_license=True, max_pages_per_volume=5, limit=20
            )
            self.assertEqual(len(samples), 1)
            self.assertEqual(samples[0].text_boxes, [(4, 4, 28, 20)])
            self.assertEqual(samples[0].protected_boxes, [(0, 0, 60, 60)])

    def test_degrade_crops_odd_size_and_is_deterministic(self) -> None:
        odd = _make_sample_rgb((65, 47))
        c1, d1, lr1 = external_bench.degrade_for_zero_shot(odd, seed=42)
        c2, d2, lr2 = external_bench.degrade_for_zero_shot(odd, seed=42)
        self.assertEqual(c1.size, (64, 46))
        self.assertEqual(d1.size, (64, 46))
        self.assertEqual(lr1.size, (32, 23))
        np.testing.assert_array_equal(np.asarray(c1), np.asarray(c2))
        np.testing.assert_array_equal(np.asarray(d1), np.asarray(d2))
        np.testing.assert_array_equal(np.asarray(lr1), np.asarray(lr2))

    def test_score_page_separates_text_protected_and_detects_invented_chroma(self) -> None:
        clean = np.asarray(_make_sample_rgb((64, 64)), dtype=np.uint8)
        # Apply artificial red tint inside text region (which is achromatic in clean),
        # while keeping protected region identical.
        tinted = clean.copy()
        tinted[4:20, 4:20] = np.array([220, 120, 120], dtype=np.uint8)
        # Protected box covers full page, so text pixels must be excluded from protected metrics.
        scores = external_bench.score_page(
            clean, tinted, text_boxes=[(0, 0, 32, 32)], protected_boxes=[(0, 0, 64, 64)]
        )
        self.assertGreater(scores["invented_chroma_mae"], 0.0)
        self.assertEqual(scores["protected_chroma_mae"], 0.0)
        self.assertEqual(scores["protected_psnr_db"], 99.0)
        self.assertIsNotNone(scores["text_ink_mae"])
        self.assertIsNotNone(scores["text_bg_mae"])
        self.assertLess(scores["text_psnr_db"], 99.0)

    def test_evaluate_external_benchmark_and_cli_parsing(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            img_path = root / "sample.png"
            _make_sample_rgb((64, 64)).save(img_path)
            sample = external_bench.ExternalSample(
                sample_id="s1",
                dataset="TestDS",
                image_path=img_path,
                text_boxes=[(0, 0, 32, 32)],
                protected_boxes=[(32, 32, 64, 64)],
                meta={},
            )

            def _stub(method_id: str, deg: Path, _lr: Path, out: Path) -> float:
                shutil.copyfile(deg, out)
                return 12.5 if method_id != "identity" else 0.0

            report_dir = root / "report"
            report = external_bench.evaluate_external_benchmark(
                [sample],
                ["identity", "classical-1x"],
                _stub,
                report_dir,
                dataset_name="TestDS",
                seed=7,
                repo_root=root / "fake-repo",
            )
            self.assertEqual(report["pages"], 1)
            self.assertTrue((report_dir / "report.json").is_file())
            self.assertTrue((report_dir / "report.md").is_file())
            md = (report_dir / "report.md").read_text(encoding="utf-8")
            self.assertIn("TestDS", md)
            self.assertIn("classical-1x", md)

            parser = cli._parser()
            args = parser.parse_args(
                [
                    "external-bench",
                    "eval-manga109s",
                    "--data-dir", str(root),
                    "--out", str(report_dir),
                    "--cli", str(img_path),
                    "--models-dir", str(root),
                    "--ack-manga109s-license",
                ]
            )
            self.assertTrue(args.ack_manga109s_license)
            self.assertEqual(args.external_command, "eval-manga109s")


if __name__ == "__main__":
    unittest.main()
