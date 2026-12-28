"""Check the active terrain, escort and matchup grants on four league units."""

import json
import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402


class LeagueUnitTraits(unittest.TestCase):
    def test_hills_and_escorts_change_only_in_the_league_overlay(self):
        stock = overlay.fidelity.load_ours("units")
        league = json.loads((overlay.OUT / "units.json").read_text(encoding="utf-8"))
        self.assertEqual(stock["oromo_cavalry"]["modifiers"],
                         ["ethiopian_oromo_cavalry_ignore_hills_movement_penalty"])
        self.assertIsNone(league["oromo_cavalry"]["modifiers"])
        self.assertNotIn("escort_mobility", stock["war_cart"].get("effects", {}))
        self.assertEqual(league["war_cart"]["effects"]["escort_mobility"], 1)

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "needs the Premier gameplay database")
    def test_grants_require_both_a_link_and_a_working_modifier(self):
        path = Path(os.environ["CIVVIS_CPL_DATABASE"])
        tables = overlay.fidelity.load_cache_database(path).tables
        self.assertTrue(overlay.unique_unit_traits_match(tables, path))
        for table, key in (
            ("TypeTags", ("UNIT_SUMERIAN_WAR_CART", "CLASS_WAR_CART")),
            ("Modifiers", ("BBG_OROMO_MOVEMENT_ON_HILL",)),
            ("Modifiers", ("ESCORT_MOBILITY_SHARED_MOVEMENT",)),
            ("ModifierArguments", ("BBG_BARBARY_CORSAIR_OCEAN_NAVIGATION", "Valid")),
            ("ModifierArguments", ("BBG_OKIHTCITAW_STRONG_AGAINST_STRONGER_UNITS", "Amount")),
            ("RequirementSetRequirements", ("BBG_UNIT_ON_HILL_REQUIREMENTS", "PLOT_IS_HILLS_REQUIREMENT")),
        ):
            with self.subTest(key=key):
                row = tables[table].pop(key)
                self.assertFalse(overlay.unique_unit_traits_match(tables, path))
                tables[table][key] = row
        # The BBG SQL drops the modifier. An orphaned reference alone is inert.
        old = "ETHIOPIAN_OROMO_CAVALRY_IGNORE_HILLS_MOVEMENT_PENALTY"
        tables["UnitAbilityModifiers"][("ABILITY_ETHIOPIAN_OROMO_CAVALRY", old)] = {}
        self.assertTrue(overlay.unique_unit_traits_match(tables, path))
        tables["Modifiers"][(old,)] = {}
        self.assertFalse(overlay.unique_unit_traits_match(tables, path))


if __name__ == "__main__":
    unittest.main()
