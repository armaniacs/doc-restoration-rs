import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools"))

import gate_summary  # noqa: E402


def report_page(family, ins, sub, dele=0, chars=10):
    return {"page_id": "val-0000", "family": family,
            "hallucination": {"insertions": ins, "substitutions": sub, "deletions": dele,
                              "reference_chars": chars}}


def transition(harmed, recovered, total=100):
    counts = {("ok", "ok"): total - harmed, ("ok", "sub"): harmed,
              ("sub", "ok"): recovered, ("del", "ok"): 0, ("ok", "del"): 0, ("del", "sub"): 0,
              ("sub", "del"): 0, ("del", "del"): 0, ("sub", "sub"): 0}
    return gate_summary.transition_summary(counts)


class GateMathTest(unittest.TestCase):
    def test_h1_uses_larger_of_double_rate_and_plus_five(self):
        low = transition(0, 0)
        pbi_low = transition(4, 0)  # 40 per 1000 -> max(80, 45) = 80
        gates = gate_summary.auxiliary_gates(transition(8, 0), pbi_low, 2.0)
        self.assertAlmostEqual(gates["H1"]["threshold"], 80.0)
        self.assertTrue(gates["H1"]["pass"])
        gates = gate_summary.auxiliary_gates(transition(9, 0), pbi_low, 2.0)
        self.assertFalse(gates["H1"]["pass"])
        pbi_very_low = transition(1, 0)  # 10 per 1000 -> max(20, 15) = 20
        self.assertAlmostEqual(gate_summary.auxiliary_gates(low, pbi_very_low, 0.0)["H1"]["threshold"], 20.0)
        self.assertAlmostEqual(
            gate_summary.auxiliary_gates(low, transition(0, 0), 0.0)["H1"]["threshold"], 5.0)

    def test_h2_requires_recovery_to_exceed_harm_and_h3_caps_flips(self):
        gates = gate_summary.auxiliary_gates(transition(2, 3), transition(1, 0), 5.0)
        self.assertTrue(gates["H2"]["pass"])
        self.assertTrue(gates["H3"]["pass"])
        gates = gate_summary.auxiliary_gates(transition(2, 2), transition(1, 0), 5.01)
        self.assertFalse(gates["H2"]["pass"])
        self.assertFalse(gates["H3"]["pass"])


class SummaryTest(unittest.TestCase):
    def test_summary_reads_reports_dumps_and_glyph_json(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "ds" / "meta").mkdir(parents=True)
            meta = {"page_id": "val-0000", "degradation": {"family": "fam"},
                    "ground_truth": "あいうえおかきくけこ"}
            (root / "ds" / "meta" / "val-0000.json").write_text(json.dumps(meta), encoding="utf-8")
            texts = {"identity": "あXうえおかきくけこ", "enhance-0.8": "あXうえおかきくけこ",
                     "w24aug": "あいうえおかきくけこ"}
            for method, text in texts.items():
                d = root / "dump" / method
                d.mkdir(parents=True)
                (d / "val-0000.txt").write_text(text, encoding="utf-8")
            report = {"methods": [
                {"name": "identity", "pages": [report_page("fam", 0, 1)]},
                {"name": "enhance-0.8", "pages": [report_page("fam", 0, 1)]},
                {"name": "w24aug", "pages": [report_page("fam", 0, 0)]},
            ]}
            (root / "report.json").write_text(json.dumps(report), encoding="utf-8")
            glyph = {"w24aug": {"by_family_vs_degraded": {"fam": {"flipped_per_1000": 4.0}}}}
            (root / "glyph.json").write_text(json.dumps(glyph), encoding="utf-8")
            summary = gate_summary.summarize(root / "ds", {"orono": root / "report.json"},
                                             {"orono": root / "dump"}, {"orono": root / "glyph.json"},
                                             "w24aug", "enhance-0.8", "identity", "val")
            row = summary["ocr"]["orono"]["families"]["fam"]
            self.assertTrue(row["predefined_gate"]["pass"])
            self.assertTrue(row["H1"]["pass"])
            self.assertTrue(row["H2"]["pass"])
            self.assertTrue(row["H3"]["pass"])
            self.assertTrue(summary["summary"]["all_ocr_auxiliary_gates"])
            self.assertTrue(summary["ocr"]["orono"]["all_cer_improved"])
            markdown = gate_summary.render_markdown(summary)
            self.assertIn("| orono | fam |", markdown)
            self.assertIn("all OCR auxiliary gates H1-H3: pass", markdown)

    def test_missing_glyph_family_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "ds" / "meta").mkdir(parents=True)
            meta = {"page_id": "val-0000", "degradation": {"family": "fam"}, "ground_truth": "あい"}
            (root / "ds" / "meta" / "val-0000.json").write_text(json.dumps(meta), encoding="utf-8")
            for method in ("identity", "enhance-0.8", "w24aug"):
                d = root / "dump" / method
                d.mkdir(parents=True)
                (d / "val-0000.txt").write_text("あい", encoding="utf-8")
            report = {"methods": [{"name": n, "pages": [report_page("fam", 0, 0, chars=2)]}
                                  for n in ("identity", "enhance-0.8", "w24aug")]}
            (root / "report.json").write_text(json.dumps(report), encoding="utf-8")
            (root / "glyph.json").write_text(json.dumps({"w24aug": {}}), encoding="utf-8")
            with self.assertRaises(gate_summary.GateError):
                gate_summary.summarize(root / "ds", {"o": root / "report.json"}, {"o": root / "dump"},
                                       {"o": root / "glyph.json"}, "w24aug", "enhance-0.8", "identity", "val")

    def test_ocr_names_must_match_across_inputs(self):
        code = gate_summary.main(["/nonexistent", "--report", "a=/x", "--dump", "b=/y", "--glyph", "a=/z"])
        self.assertEqual(code, 2)


if __name__ == "__main__":
    unittest.main()
