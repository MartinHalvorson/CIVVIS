"""Check the active Peter grants and the scope of league Tundra production."""

import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402


class MotherRussia(unittest.TestCase):
    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires a resolved Premier game")
    def test_active_terrain_and_city_tests(self):
        tables = overlay.fidelity.load_cache_database(Path(os.environ["CIVVIS_CPL_DATABASE"])).tables
        check = overlay.mother_russia_matches
        self.assertTrue(check(tables))
        trait = "TRAIT_CIVILIZATION_MOTHER_RUSSIA"
        for name in ("TRAIT_INCREASED_TUNDRA_FAITH", "TRAIT_INCREASED_TUNDRA_HILLS_FAITH"):
            tables["TraitModifiers"][trait, name] = {}
            self.assertFalse(check(tables))
            del tables["TraitModifiers"][trait, name]
        for table, key, field, changed in (
            ("Requirements", ("BBG_REQUIRES_DISTRICT_IS_NOT_CITY_CENTER",), "Inverse", "0"),
            ("ModifierArguments", ("BBG_TOUNDRA_CITY_LAVRA_FOOD", "Amount"), "Value", "2"),
            ("Modifiers", ("TRAIT_INCREASED_TUNDRA_PRODUCTION",), "SubjectRequirementSetId", None),
            ("Modifiers", ("BBG_TOUNDRA_HILLS_CITY_LAVRA_FOOD",), "SubjectRequirementSetId", "BBG_TOUNDRA_CITY_LAVRA_REQSET"),
        ):
            with self.subTest(key=key):
                row = tables[table][key]
                previous, row[field] = row[field], changed
                self.assertFalse(check(tables))
                row[field] = previous
        self.assertTrue(check(tables))


if __name__ == "__main__":
    unittest.main()
