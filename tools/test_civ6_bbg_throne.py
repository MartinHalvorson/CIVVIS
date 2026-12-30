"""The league Warlord's Throne gives ongoing bonuses in place of capture Production."""

import json
import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402


class Throne(unittest.TestCase):
    def test_league_overlay_replaces_both_capture_fields(self):
        stock = overlay.fidelity.load_ours("buildings")["warlords_throne"]["effects"]
        league = json.loads((overlay.OUT / "buildings.json").read_text())["warlords_throne"]["effects"]
        self.assertEqual(stock["capture_city_duration"], 5)
        self.assertEqual(stock["capture_city_production_pct"], 20)
        self.assertIsNone(league["capture_city_duration"])
        self.assertIsNone(league["capture_city_production_pct"])
        self.assertEqual(league["strategic_stockpile"], 30)
        self.assertEqual(league["military_unit_production_pct"], 25)
        self.assertEqual(league["unit_maintenance_discount"], 1)

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires a resolved Premier game")
    def test_attachments_and_conditions_in_the_resolved_game(self):
        path = Path(os.environ["CIVVIS_CPL_DATABASE"]).resolve()
        tables = overlay.fidelity.load_cache_database(path).tables
        self.assertTrue(overlay.throne_matches(tables))
        links = tables["BuildingModifiers"]
        building = "BUILDING_GOV_CONQUEST"
        capture = (building, "GOV_PRODUCTION_BOOST_FROM_CAPTURE")
        self.assertFalse(overlay.throne_matches(tables | {"BuildingModifiers": links | {capture: {}}}))
        for key, item in (
            ("BuildingModifiers", (building, "BUILDING_GOV_CONQUEST_RESOURCE_STOCKPILE")),
            ("ModifierArguments", ("GOV_CONQUEST_PRODUCTION_BONUS", "EndEra")),
            ("ModifierArguments", ("GOV_CONQUEST_REDUCED_MAINTENANCE", "Amount")),
        ):
            with self.subTest(key=item):
                table = tables[key].copy()
                del table[item]
                self.assertFalse(overlay.throne_matches(tables | {key: table}))


if __name__ == "__main__":
    unittest.main()
