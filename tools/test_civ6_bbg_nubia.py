"""Verify BBG Nubian district production, naval ranged units and Pyramid yields."""

import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402


class Nubia(unittest.TestCase):
    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "needs the Premier gameplay database")
    def test_the_accepted_modifiers_match_and_changes_are_detected(self):
        path = Path(os.environ["CIVVIS_CPL_DATABASE"])
        tables = overlay.fidelity.load_cache_database(path).tables
        self.assertTrue(overlay.nubia_matches(tables, path))
        for name in ("NUBIA_RANGED_EXPERIENCE_MODIFIER", "BBG_TRAIT_ATOMIC_RANGED_UNIT_PRODUCTION_NAVAL",
                     "TRAIT_PYRAMID_DISTRICT_PRODUCTION_MODIFIER"):
            with self.subTest(name=name):
                row = tables["ModifierArguments"][name, "Amount"]
                previous, row["Value"] = row["Value"], "37"
                self.assertFalse(overlay.nubia_matches(tables, path))
                row["Value"] = previous

    def test_pyramids_do_not_require_capital_adjacency_in_the_league(self):
        import json
        shipped = json.loads((overlay.fidelity.REPO / "data/civs.json").read_text())["Nubia"]["note"]
        league = json.loads((overlay.OUT / "civs.json").read_text())["Nubia"]["note"]
        self.assertIn("beside its City Center", shipped)
        self.assertNotIn("beside its City Center", league)
        self.assertIn("naval ranged", league)


if __name__ == "__main__":
    unittest.main()
