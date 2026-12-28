"""Verify league Faith on the coast, city Appeal and Pasture production."""

import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402


class CoastalEconomies(unittest.TestCase):
    def test_the_stock_trait_list_does_not_match(self):
        self.assertFalse(overlay.coastal_economies_match({"TraitModifiers": {}}))

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "needs the Premier gameplay database")
    def test_the_gates_amounts_and_appeal_thresholds_are_required(self):
        path = Path(os.environ["CIVVIS_CPL_DATABASE"])
        tables = overlay.fidelity.load_cache_database(path).tables
        self.assertTrue(overlay.coastal_economies_match(tables))
        for table, key, field, change in (
            ("Modifiers", ("TRAIT_FAITH_CITY_CENTER",), "OwnerRequirementSetId", None),
            ("ModifierArguments", ("BBG_FAITH_DISTRICT_INDO_SHIPBUILDING", "Amount"), "Value", "2"),
            ("ModifierArguments", ("BBG_INDONESIA_FAITH_HARBOR_BUILDING", "DistrictType"), "Value", "DISTRICT_CAMPUS"),
            ("RequirementArguments", ("REQUIRES_PLOT_CHARMING_APPEAL", "MinimumAppeal"), "Value", "3"),
            ("ModifierArguments", ("BBG_AUSTRALIA_PASTURE_PRODUCTION_MODIFIER", "Amount"), "Value", "2"),
        ):
            with self.subTest(key=key):
                row = tables[table][key]
                previous, row[field] = row[field], change
                self.assertFalse(overlay.coastal_economies_match(tables))
                row[field] = previous


if __name__ == "__main__":
    unittest.main()
