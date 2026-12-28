"""Check the host's overseas routes and naval formation unlocks for Spain."""

import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402


class TreasureFleet(unittest.TestCase):
    def test_missing_trait_is_not_valid(self):
        self.assertFalse(overlay.treasure_fleet_matches({"TraitModifiers": {}}))

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "needs the Premier gameplay database")
    def test_both_unlocks_and_only_the_international_route_bonus(self):
        tables = overlay.fidelity.load_cache_database(Path(os.environ["CIVVIS_CPL_DATABASE"])).tables
        self.assertTrue(overlay.treasure_fleet_matches(tables))
        for name, field, value in (
            ("TRAIT_NAVAL_CORPS_EARLY", "CivicType", "CIVIC_MERCANTILISM"),
            ("TRAIT_NAVAL_ARMIES_EARLY", "Corps", "true"),
            ("TRAIT_NAVAL_ARMIES_EARLY", "Domain", "DOMAIN_LAND"),
            ("TRAIT_INTERNATIONAL_GOLD", "Amount", "4"),
            ("TRAIT_DOMESTIC_PRODUCTION", "YieldType", "YIELD_FOOD"),
            ("TRAIT_INTERCONTINENTAL_INTERNATIONAL_GOLD", "Amount", "6"),
            ("TRAIT_INTERCONTINENTAL_INTERNATIONAL_FAITH", "Intercontinental", "false"),
        ):
            with self.subTest(name=name, field=field):
                row = tables["ModifierArguments"][name, field]
                previous, row["Value"] = row["Value"], value
                self.assertFalse(overlay.treasure_fleet_matches(tables))
                row["Value"] = previous
        old = "TRAIT_INTERCONTINENTAL_DOMESTIC_PRODUCTION"
        tables["TraitModifiers"]["TRAIT_CIVILIZATION_TREASURE_FLEET", old] = {}
        tables["Modifiers"][old,] = {"ModifierId": old}
        self.assertFalse(overlay.treasure_fleet_matches(tables))


if __name__ == "__main__":
    unittest.main()
