import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools"))

import char_transitions  # noqa: E402


class CharStatesTest(unittest.TestCase):
    def test_exact_match_is_all_ok(self):
        self.assertEqual(char_transitions.char_states("あいう", "あいう"), ["ok"] * 3)

    def test_substitution_and_deletion_are_distinguished(self):
        self.assertEqual(char_transitions.char_states("あいう", "あxう"), ["ok", "sub", "ok"])
        self.assertEqual(char_transitions.char_states("あいう", "あう"), ["ok", "del", "ok"])

    def test_empty_hypothesis_deletes_everything(self):
        self.assertEqual(char_transitions.char_states("あい", ""), ["del", "del"])

    def test_whitespace_and_width_are_normalized(self):
        self.assertEqual(char_transitions.char_states("A 1", "Ａ１"), ["ok", "ok"])


class TransitionsTest(unittest.TestCase):
    def test_dropped_then_misread_is_counted_as_del_to_sub(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "ds" / "meta").mkdir(parents=True)
            meta = {"page_id": "val-0000", "degradation": {"family": "f"}, "ground_truth": "あいうえ"}
            (root / "ds" / "meta" / "val-0000.json").write_text(json.dumps(meta), encoding="utf-8")
            for method, text in (("identity", "あう"), ("cand", "あxうえ")):
                d = root / "dump" / method
                d.mkdir(parents=True)
                (d / "val-0000.txt").write_text(text, encoding="utf-8")
            counts = char_transitions.transitions(root / "ds", root / "dump", "identity", "cand")
        t = counts["f"]
        self.assertEqual(t[("del", "sub")], 1)
        self.assertEqual(t[("del", "ok")], 1)
        self.assertEqual(t[("ok", "ok")], 2)


if __name__ == "__main__":
    unittest.main()
