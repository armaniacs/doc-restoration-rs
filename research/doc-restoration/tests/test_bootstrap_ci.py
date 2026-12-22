import sys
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


if __name__ == "__main__":
    unittest.main()
