import copy
import hashlib
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from docres import repro, schema

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools"))

import audit_repro  # noqa: E402

SHA_A = "a" * 64
SHA_B = "b" * 64
SEED = 2
METHODS = ["enhance-0.8", "identity", "w24aug"]


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def refresh_ref(root: Path, ref: dict) -> None:
    ref["sha256"] = sha(root / ref["path"])


def write_json(path: Path, obj) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(obj, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def page_metrics():
    return {
        "cer": 0.1, "wer": 0.2,
        "hallucination": {"insertions": 1, "substitutions": 2, "deletions": 0, "reference_chars": 30,
                          "reference_lines": 2, "error_lines": 1},
        "topology": {"regions_evaluated": 4, "counter_total": 2, "counter_preserved": 1,
                     "diacritic_total": 2, "diacritic_preserved": 2, "component_count_delta_sum": 0},
        "protection": {"regions_evaluated": 1, "luminance_delta": 0.01, "hue_delta_deg": 1.0,
                       "saturation_delta": 0.02},
        "psnr_db": 20.0, "ssim": 0.5,
    }


def make_fixture(root: Path) -> dict:
    dataset_dir = root / "dataset"
    splits = {
        "train": ("blur-lowres", 20000),
        "val": ("illum-noise", 1000020000),
        "test": ("jpeg-rotate", 2000020000),
    }
    pages = []
    for split, (family, seed) in splits.items():
        page_id = f"{split}-0000"
        write_json(dataset_dir / "meta" / f"{page_id}.json", {
            "page_id": page_id, "split": split, "dpi": 150, "size_px": [620, 877],
            "degradation": {"family": family, "params": {}},
        })
        pages.append({"page_id": page_id, "split": split, "meta_path": f"meta/{page_id}.json",
                      "meta_sha256": SHA_A})
    dataset_manifest = {
        "schema": schema.MANIFEST_SCHEMA,
        "generator_version": "0.1.0",
        "environment": {"python": "3.12", "pillow": "11.3", "numpy": "2.3", "freetype": "2.13"},
        "license": {"generated_data": "Apache-2.0", "generator_code": "MIT OR Apache-2.0"},
        "fonts": [{"id": "biz-udpgothic-regular", "sha256": SHA_A, "license": "OFL-1.1",
                   "license_file_sha256": SHA_B}],
        "splits": {split: {"count": 1, "templates": ["h-body"], "degradation_families": [family],
                           "seeds": [seed]}
                   for split, (family, seed) in splits.items()},
        "pages": pages,
    }
    write_json(dataset_dir / "manifest.json", dataset_manifest)
    dataset_sha = sha(dataset_dir / "manifest.json")

    model_dir = root / "w24aug"
    model_dir.mkdir(parents=True)
    (model_dir / "config.json").write_text("{}\n", encoding="utf-8")
    (model_dir / "checkpoint.pt").write_bytes(b"checkpoint")
    (model_dir / "model.onnx").write_bytes(b"onnx-bytes")
    onnx_sha = sha(model_dir / "model.onnx")
    write_json(model_dir / "model.audit.json", {
        "sha256": onnx_sha, "license": "MIT OR Apache-2.0", "opset": 17,
        "operators": ["Add", "Relu"], "parameters": 123, "checkpoint": {},
    })

    cer_definition = {"unicode_normalization": "NFKC", "strip_whitespace": True,
                      "denominator": "reference_length", "aggregation": "micro"}
    results = {}
    for ocr_name, ocr in {
        "orono": {"engine": "pdfukei-orono-tiny", "model": "tiny", "version": "pdfukei 0.9.9"},
        "ppocr": {"engine": "pdfukei-pp-ocrv6", "model": "medium", "version": "pdfukei 0.9.9"},
    }.items():
        report = {
            "schema": schema.EVAL_REPORT_SCHEMA,
            "dataset_manifest_sha256": dataset_sha,
            "ocr": {**ocr, "params": {}},
            "cer_definition": cer_definition,
            "methods": [{
                "name": method,
                "pages": [{"page_id": "test-0000", "family": "jpeg-rotate", **page_metrics()}],
                "by_family": {"jpeg-rotate": {"pages": 1, "metrics": {"cer": 0.1}}},
                "macro": {"pages": 1, "metrics": {"cer": 0.1}},
            } for method in METHODS],
            "failures": [],
            "environment": {"platform": "test"},
        }
        rel = f"reports/{ocr_name}.json"
        write_json(root / rel, report)
        dump_dir = f"dumps/{ocr_name}"
        for method in METHODS:
            (root / dump_dir / method).mkdir(parents=True, exist_ok=True)
        results[ocr_name] = {
            "report": {"path": rel, "sha256": sha(root / rel)},
            "dump_dir": dump_dir,
            "ocr": ocr,
        }

    write_json(root / "glyph.json", {
        "w24aug": {"by_family_vs_degraded": {"jpeg-rotate": {"cells": 10, "fixed": 1,
                                                              "regressed": 0, "flipped_per_1000": 0.0}}},
    })
    (root / "requirements.txt").write_text("numpy>=2.3,<3\n", encoding="utf-8")
    (root / "requirements-train.txt").write_text("torch>=2.5\n", encoding="utf-8")
    (root / "tract-harness").mkdir()
    (root / "tract-harness" / "Cargo.lock").write_text("version = 3\n", encoding="utf-8")

    def ref(rel):
        return {"path": rel, "sha256": sha(root / rel)}

    manifest = {
        "schema": schema.REPRO_MANIFEST_SCHEMA,
        "evaluation": {
            "split": "test",
            "families": ["jpeg-rotate"],
            "methods": METHODS,
            "ocr": ["orono", "ppocr"],
            "candidate": "w24aug",
            "pbi15": "enhance-0.8",
            "cer_definition": cer_definition,
        },
        "dataset": {
            "path": "dataset",
            "manifest_sha256": dataset_sha,
            "generator_version": "0.1.0",
            "seed": SEED,
            "counts": {"train": 1, "val": 1, "test": 1},
            "size_px": [620, 877],
            "dpi": 150,
            "font": {"id": "biz-udpgothic-regular", "sha256": SHA_A,
                     "license": "OFL-1.1", "license_file_sha256": SHA_B},
            "license": {"generated_data": "Apache-2.0", "generator_code": "MIT OR Apache-2.0"},
        },
        "models": {
            "w24aug": {
                "config": ref("w24aug/config.json"),
                "checkpoint": ref("w24aug/checkpoint.pt"),
                "onnx": ref("w24aug/model.onnx"),
                "audit": ref("w24aug/model.audit.json"),
                "license": "MIT OR Apache-2.0",
                "opset": 17,
                "operators": ["Add", "Relu"],
                "parameters": 123,
            },
        },
        "results": results,
        "glyph_fidelity": {"path": "glyph.json", "sha256": sha(root / "glyph.json"),
                           "methods": ["w24aug"]},
        "environment": {"python": "3.12.11", "numpy": "2.3.1"},
        "dependencies": {
            "requirements": ref("requirements.txt"),
            "requirements_train": ref("requirements-train.txt"),
            "tract_harness_cargo_lock": ref("tract-harness/Cargo.lock"),
            "licenses": [{"name": "numpy", "version": "2.3.1", "license": "BSD-3-Clause"}],
        },
        "licenses": {
            "repository_code": "MIT OR Apache-2.0",
            "generated_data": "Apache-2.0",
            "model": "MIT OR Apache-2.0",
            "font": {"id": "biz-udpgothic-regular", "license": "OFL-1.1"},
        },
        "commands": {
            "generate": "docres generate ...",
            "export_restore": "docres export && docres restore ...",
            "enhance": "tools/pdfukei_enhance.py ...",
            "evaluate": "docres evaluate ...",
            "aggregate": "tools/gate_summary.py ...",
        },
    }
    return manifest


class ReproMetadataTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.manifest = make_fixture(self.root)

    def audit(self):
        with mock.patch("docres.audit.audit_dataset", return_value=[]):
            return repro.audit_artifacts(self.root, self.manifest)

    def test_clean_fixture_passes(self):
        self.assertEqual(self.audit(), [])

    def test_invalid_manifest_shape_is_rejected(self):
        manifest = copy.deepcopy(self.manifest)
        manifest["extra"] = 1
        self.assertEqual(repro.audit_artifacts(self.root, manifest)[0].split(":")[0], "manifest invalid")
        manifest = copy.deepcopy(self.manifest)
        manifest["evaluation"]["families"] = ["jpeg-rotate", "jpeg-rotate"]
        self.assertTrue(repro.audit_artifacts(self.root, manifest)[0].startswith("manifest invalid"))

    def test_missing_result_json_detected(self):
        (self.root / "reports/orono.json").unlink()
        self.assertTrue(any("missing file" in p for p in self.audit()))

    def test_tampered_sha_is_detected(self):
        (self.root / "w24aug/model.onnx").write_bytes(b"tampered")
        self.assertTrue(any("SHA-256 mismatch" in p for p in self.audit()))

    def test_tampered_dataset_manifest_detected(self):
        self.manifest["dataset"]["manifest_sha256"] = "0" * 64
        self.assertTrue(any("dataset: manifest SHA-256 mismatch" in p for p in self.audit()))

    def test_unknown_degradation_family_is_detected(self):
        rel = self.manifest["results"]["orono"]["report"]["path"]
        report_path = self.root / rel
        report = json.loads(report_path.read_text(encoding="utf-8"))
        for method in report["methods"]:
            for page in method["pages"]:
                page["family"] = "bogus-family"
            method["by_family"] = {"bogus-family": {"pages": 1, "metrics": {"cer": 0.1}}}
        write_json(report_path, report)
        refresh_ref(self.root, self.manifest["results"]["orono"]["report"])
        self.assertTrue(any("unknown degradation family" in p for p in self.audit()))

    def test_missing_dependency_and_dataset_problems_are_propagated(self):
        (self.root / "requirements.txt").unlink()
        self.assertTrue(any("missing file" in p for p in self.audit()))
        with mock.patch("docres.audit.audit_dataset",
                        return_value=["unregistered file (possible external data): foreign.png"]):
            problems = repro.audit_artifacts(self.root, self.manifest)
        self.assertTrue(any("unregistered file" in p for p in problems))

    def test_cli_exit_codes(self):
        manifest_path = self.root / "manifest.json"
        write_json(manifest_path, self.manifest)
        with mock.patch("docres.audit.audit_dataset", return_value=[]):
            self.assertEqual(audit_repro.main([str(manifest_path), "--root", str(self.root)]), 0)
            (self.root / "w24aug/model.onnx").write_bytes(b"tampered")
            self.assertEqual(audit_repro.main([str(manifest_path), "--root", str(self.root)]), 1)
        (self.root / "bad.json").write_text("{", encoding="utf-8")
        self.assertEqual(audit_repro.main([str(self.root / "bad.json"), "--root", str(self.root)]), 2)


if __name__ == "__main__":
    unittest.main()
