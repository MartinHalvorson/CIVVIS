"""Verify both the upgrade chain and the Great General ability in the league."""

import json
import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402


class Hetairoi(unittest.TestCase):
    def test_both_cavalry_lines_are_present(self):
        stock = overlay.fidelity.load_ours("units")
        league = json.loads((overlay.OUT / "units.json").read_text(encoding="utf-8"))
        self.assertEqual(stock["hetairoi"]["replaces"], "horseman")
        self.assertIsNone(league["hetairoi"]["replaces"])
        for unit, successor in [("hetairoi", "knight"), ("horseman", "courser")]:
            self.assertEqual((stock[unit] | league.get(unit, {}))["upgrade_to"], successor)

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "needs the Premier gameplay database")
    def test_only_the_owners_adjacent_generals_grant_the_ability(self):
        path = Path(os.environ["CIVVIS_CPL_DATABASE"])
        tables = overlay.fidelity.load_cache_database(path).tables
        self.assertTrue(overlay.hetairoi_match(tables, path))
        for table, key, field, value in (
            ("RequirementArguments", ("AOE_REQUIRES_OWNER_ADJACENCY_BBG", "MaxDistance"), "Value", "2"),
            ("ModifierArguments", ("HETAIROI_GREAT_GENERAL_COMBAT_BONUS", "Amount"), "Value", "3"),
            ("Modifiers", ("GREAT_GENERAL_HETAIROI_COMBAT_STRENGTH_BBG",), "SubjectRequirementSetId", None),
        ):
            with self.subTest(key=key):
                row = tables[table][key]
                previous, row[field] = row[field], value
                self.assertFalse(overlay.hetairoi_match(tables, path))
                row[field] = previous
        births = tables["GreatPersonIndividualBirthModifiers"]
        del births[next(key for key in births if key[1] == "GREAT_GENERAL_HETAIROI_COMBAT_STRENGTH_BBG")]
        self.assertFalse(overlay.hetairoi_match(tables, path))


if __name__ == "__main__":
    unittest.main()
