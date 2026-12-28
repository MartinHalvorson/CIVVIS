"""Check the district cost models and city effects against a resolved league game."""

import json
import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402


class DistrictEconomy(unittest.TestCase):
    def test_the_overlay_changes_only_the_league_values(self):
        stock = overlay.fidelity.load_ours("districts")
        league = json.loads((overlay.OUT / "districts.json").read_text(encoding="utf-8"))
        for name, field, default, changed in (
            ("observatory", "housing", None, 1),
            ("bath", "amenity", 1, None),
            ("entertainment_complex", "amenity", 1, 2),
            ("canal", "tech", "steam_power", "buttress"),
        ):
            self.assertEqual(stock[name].get(field), default)
            self.assertEqual(league[name][field], changed)

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "needs the Premier gameplay database")
    def test_a_discount_or_its_exception_cannot_change_silently(self):
        tables = overlay.fidelity.load_cache_database(Path(os.environ["CIVVIS_CPL_DATABASE"])).tables
        catalogue = overlay.fidelity.load_ours("districts")
        path = overlay.OUT.parent / "cpl-practice" / "districts.json"
        for key, delta in json.loads(path.read_text(encoding="utf-8")).items():
            catalogue[key] = catalogue.get(key, {}) | delta
        self.assertTrue(overlay.district_economy_matches(tables, catalogue))
        for kind, field, value in (
            ("CAMPUS", "CostProgressionParam1", "40"),
            ("GOVERNMENT", "CostProgressionParam1", "25"),
            ("DIPLOMATIC_QUARTER", "CostProgressionParam1", "25"),
            ("LIME_TEO_TOLLAN", "CostProgressionParam1", "20"),
            ("PRESERVE", "CostProgressionModel", "COST_PROGRESSION_GAME_PROGRESS"),
            ("PRESERVE", "CityStrengthModifier", "0"),
            ("CANAL", "PrereqTech", "TECH_STEAM_POWER"),
            ("OBSERVATORY", "Housing", "0"),
            ("BATH", "Entertainment", "1"),
            ("ENTERTAINMENT_COMPLEX", "Entertainment", "1"),
        ):
            with self.subTest(kind=kind, field=field):
                row = tables["Districts"][("DISTRICT_" + kind,)]
                previous, row[field] = row[field], value
                self.assertFalse(overlay.district_economy_matches(tables, catalogue))
                row[field] = previous


if __name__ == "__main__":
    unittest.main()
