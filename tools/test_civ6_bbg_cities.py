"""Drift checks for league city income."""

import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_cities as cities  # noqa: E402
import civ6_fidelity as fidelity  # noqa: E402


class LeagueCities(unittest.TestCase):
    def test_an_active_workshop_modifier_is_incompatible(self):
        name = "VICTORIA_PRODUCTION_WORKSHOP"
        tables = {"TraitModifiers": {("TRAIT_LEADER_VICTORIA_ALT", name): {}}, "Modifiers": {(name,): {}}}
        self.assertFalse(cities.matches(tables, Path()))

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "needs the Premier gameplay database")
    def test_population_income_and_production_are_leader_specific(self):
        path = Path(os.environ["CIVVIS_CPL_DATABASE"])
        tables = fidelity.load_cache_database(path).tables
        self.assertTrue(cities.matches(tables, path))
        for name, amount in (("YONGLE_SCIENCE_POPULATION", "1"), ("VICTORIA_PRODUCTION_FACTORY", "10"),
                             ("BBG_YONGLE_EUREKA_13_POP_MODIFIER", "2"), ("BBG_ENGINEER_LIGHTHOUSE_DOCKYARD", "2")):
            with self.subTest(name=name):
                row = tables["ModifierArguments"][name, "Amount"]
                previous, row["Value"] = row["Value"], amount
                self.assertFalse(cities.matches(tables, path))
                row["Value"] = previous
        tables["TraitModifiers"]["TRAIT_LEADER_YONGLE", "BBG_YONGLE_WALL_FOOD"] = {}
        self.assertFalse(cities.matches(tables, path))


if __name__ == "__main__":
    unittest.main()
