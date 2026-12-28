"""Check Kupe's starting grants and unlocks before accepting a new BBG database."""

import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402


class KupeRules(unittest.TestCase):
    def test_stock_kupe_does_not_fit_the_league_opening(self):
        tables = {"TraitModifiers": {("TRAIT_LEADER_KUPES_VOYAGE", name): {}
                                    for name in ("CAPITAL_HOUSING", "BUILDER_PRESETTLEMENT")}}
        self.assertFalse(overlay.mana_matches(tables))

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "needs the Premier gameplay database")
    def test_the_database_gives_sailing_access_to_settlers_and_never_claims_land(self):
        path = Path(os.environ["CIVVIS_CPL_DATABASE"])
        tables = overlay.fidelity.load_cache_database(path).tables
        self.assertTrue(overlay.mana_matches(tables))
        tag = "BBG_MAORI_EARLY_SETTLER_NAVIGATION", "UnitType"
        tables["ModifierArguments"][tag]["Value"] = "UNIT_WARRIOR"
        self.assertFalse(overlay.mana_matches(tables))
        tables["ModifierArguments"][tag]["Value"] = "UNIT_SETTLER"
        tables["TraitModifiers"]["TRAIT_CIVILIZATION_MAORI_MANA", "TRAIT_MAORI_FISHING_BOAT_CULTURE_BOMB"] = {}
        self.assertFalse(overlay.mana_matches(tables))


if __name__ == "__main__":
    unittest.main()
