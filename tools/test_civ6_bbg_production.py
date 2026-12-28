"""Detect drift in league construction and Great Person effects."""

import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_production as production  # noqa: E402
import civ6_fidelity as fidelity  # noqa: E402


class Construction(unittest.TestCase):
    def test_missing_traits_do_not_match(self):
        self.assertFalse(production.matches({"TraitModifiers": {}}))

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "needs the Premier gameplay database")
    def test_districts_rates_and_city_conditions(self):
        path = Path(os.environ["CIVVIS_CPL_DATABASE"])
        tables = fidelity.load_cache_database(path).tables
        self.assertTrue(production.matches(tables))
        for table, key, field, value in (
            ("ModifierArguments", ("BBG_LINCOLN_AQUEDUCT_BONUS_PRODUCTION", "Amount"), "Value", "50"),
            ("ModifierArguments", ("BBG_SWEDEN_GOV_BUILDINGS_PRODUCTION", "DistrictType"), "Value", "DISTRICT_CAMPUS"),
            ("Modifiers", ("BBG_PTOLE_FASTER_CAMPUS_RIVER",), "SubjectRequirementSetId", None),
            ("Modifiers", ("BBG_SWEDEN_BONUS_GPP_BUILDING_LIBRARY",), "SubjectRequirementSetId", None),
            ("RequirementArguments", ("BBG_REQUIRES_OBJECT_8_TILES_OR_MORE_FROM_CAPITAL", "MinDistance"), "Value", "7"),
            ("ModifierArguments", ("TRAIT_GREATPERSON_FAVOR_MODIFIER", "Amount"), "Value", "50"),
        ):
            with self.subTest(key=key):
                row = tables[table][key]
                previous, row[field] = row[field], value
                self.assertFalse(production.matches(tables))
                row[field] = previous
        old = "TRAIT_GREAT_SCIENTIST_UNIVERSITY_MODIFIER"
        tables["Modifiers"].pop((old,), None)
        tables["TraitModifiers"]["TRAIT_CIVILIZATION_NOBEL_PRIZE", old] = {}
        self.assertTrue(production.matches(tables))
        tables["Modifiers"][old,] = {"ModifierId": old}
        self.assertFalse(production.matches(tables))


if __name__ == "__main__":
    unittest.main()
