"""Keep powered yields separate from the ordinary output of a building."""

import json
import os
from pathlib import Path
import sqlite3
import sys
import unittest
from contextlib import closing

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402


class PoweredIncome(unittest.TestCase):
    def test_overlay_keeps_base_and_powered_income(self):
        stock = overlay.fidelity.load_ours("buildings")
        patch = json.loads((overlay.OUT / "buildings.json").read_text())
        for name, yield_type, base, before, powered in (
            ("research_lab", "science", 3, 5, 3),
            ("stock_exchange", "gold", 8, 7, 12),
            ("food_market", "food", 5, 2, 5),
            ("shopping_mall", "gold", 10, 2, 10),
        ):
            with self.subTest(name=name):
                key = "powered_" + yield_type
                merged = stock[name]["yields"] | patch[name].get("yields", {})
                self.assertEqual(merged[yield_type], base)
                self.assertEqual(stock[name]["effects"][key], before)
                self.assertEqual(patch[name]["effects"][key], powered)

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires a resolved Premier game")
    def test_premier_rows_reproduce_every_power_change(self):
        catalogue = overlay.fidelity.load_ours("buildings")
        patch = json.loads((overlay.OUT / "buildings.json").read_text())
        path = Path(os.environ["CIVVIS_CPL_DATABASE"]).resolve()
        with closing(sqlite3.connect(path.as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
            self.assertEqual(overlay.powered_building_income(db, catalogue), 4)
            for name, building in patch.items():
                for key, amount in building.get("effects", {}).items():
                    if key.startswith("powered_"):
                        self.assertEqual(catalogue[name]["effects"][key], amount)
            db.executescript("""
                CREATE TEMP TABLE Building_YieldChangesBonusWithPower AS
                    SELECT * FROM main.Building_YieldChangesBonusWithPower;
                DELETE FROM temp.Building_YieldChangesBonusWithPower WHERE BuildingType='BUILDING_AIRPORT';
            """)
            with self.assertRaisesRegex(ValueError, "airport"):
                overlay.powered_building_income(db, catalogue)


if __name__ == "__main__":
    unittest.main()
