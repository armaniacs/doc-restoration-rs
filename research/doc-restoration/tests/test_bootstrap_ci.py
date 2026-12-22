import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools"))

import bootstrap_ci  # noqa: E402


def page(pid, family, ins, sub, dele, chars=100):
    return {"page_id": pid, "family": family,
            "hallucination": {"insertions": ins, "substitutions": sub, "deletions": dele, "reference_chars": chars}}


def methods():
    base = {"a": {f"a{i}": page(f"a{i}", "a", 5, 5, 0) for i in range(6)},
            "b": {f"b{i}": page(f"b{i}", "b", 10, 0, 0) for i in range(6)}}
    better = {f: {k: page(k, f, 0, 0, 0) for k in pages} for f, pages in base.items()}
    return {"identity": base, "better": better}


class BootstrapTest(unittest.TestCase):
    def test_point_estimate_is_macro_of_micro_rates(self):
        point, _, _ = bootstrap_ci.bootstrap(methods(), draws=10)
        self.assertAlmostEqual(point["identity"]["cer"], 0.10)
        self.assertEqual(point["better"]["cer"], 0.0)

    def test_constant_pages_give_degenerate_intervals(self):
        _, samples, diffs = bootstrap_ci.bootstrap(methods(), draws=50)
        self.assertEqual(bootstrap_ci.interval(samples["identity"]["cer"]), (0.10, 0.10))
        lo, hi = bootstrap_ci.interval(diffs["better"]["cer"])
        self.assertAlmostEqual(lo, -0.10)
        self.assertAlmostEqual(hi, -0.10)

    def test_same_seed_is_deterministic(self):
        a = bootstrap_ci.bootstrap(methods(), draws=20, seed=3)[1]
        b = bootstrap_ci.bootstrap(methods(), draws=20, seed=3)[1]
        self.assertEqual(a, b)


class MergeTest(unittest.TestCase):
    def write(self, tmp, name, method, pages):
        path = Path(tmp) / name
        path.write_text(json.dumps({"methods": [{"name": method, "pages": pages}]}), encoding="utf-8")
        return path

    def test_reports_over_same_pages_are_merged_and_first_name_wins(self):
        pages = [page("a0", "a", 1, 0, 0), page("a1", "a", 2, 0, 0)]
        with tempfile.TemporaryDirectory() as tmp:
            one = self.write(tmp, "one.json", "identity", pages)
            two = self.write(tmp, "two.json", "identity", [page("a0", "a", 9, 0, 0), page("a1", "a", 9, 0, 0)])
            three = self.write(tmp, "three.json", "cand", pages)
            merged = bootstrap_ci.load(one, two, three)
        self.assertEqual(list(merged), ["identity", "cand"])
        self.assertEqual(merged["identity"]["a"]["a0"]["hallucination"]["insertions"], 1)

    def test_reports_over_different_pages_are_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            one = self.write(tmp, "one.json", "identity", [page("a0", "a", 1, 0, 0)])
            two = self.write(tmp, "two.json", "cand", [page("a9", "a", 1, 0, 0)])
            with self.assertRaises(ValueError):
                bootstrap_ci.load(one, two)


if __name__ == "__main__":
    unittest.main()
