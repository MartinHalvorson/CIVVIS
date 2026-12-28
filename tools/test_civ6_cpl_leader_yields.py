"""Validate the BBG yield replacements on the Premier draft's two leader traits."""

import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402


class StockRewards(unittest.TestCase):
    def test_stock_traits_do_not_pass_the_league_checks(self):
        tables = {"TraitModifiers": {
            ("TRAIT_LEADER_NZINGA_MBANDE", "TRAIT_FOREIGN_CONTINENT_YIELD"): {},
            ("TRAIT_LEADER_HWARANG", "TRAIT_ADJUST_CITY_SCIENCE_PER_GOVERNOR_TITLE_MODIFIER"): {},
        }}
        self.assertFalse(overlay.mbande_matches(tables, Path()))
        self.assertFalse(overlay.hwarang_matches(tables))


DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")


@unittest.skipUnless(DATABASE, "needs the Premier gameplay database")
class LeagueRewards(unittest.TestCase):
    def setUp(self):
        self.path = Path(DATABASE)
        self.tables = overlay.fidelity.load_cache_database(self.path).tables

    def test_the_sixth_science_grant_also_requires_establishment(self):
        self.assertTrue(overlay.hwarang_matches(self.tables))
        row = "BBG_REQUIRES_CITY_HAS_6_GOV_TITLE", "Established"
        self.tables["RequirementArguments"][row]["Value"] = "0"
        self.assertFalse(overlay.hwarang_matches(self.tables))

    def test_both_mbanza_grants_require_fifteen_percent(self):
        self.assertTrue(overlay.mbande_matches(self.tables, self.path))
        for kind in ("CULTURE", "GOLD"):
            row = f"BBG_MODIFIER_MBANZA_ADD{kind}YIELD", "Amount"
            args = self.tables["ModifierArguments"][row]
            args["Value"] = "10"
            self.assertFalse(overlay.mbande_matches(self.tables, self.path))
            args["Value"] = "15"


if __name__ == "__main__":
    unittest.main()
