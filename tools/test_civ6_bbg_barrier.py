"""Construction must use the league Flood Barrier cost at every sea level."""

from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402


class FloodBarrier(unittest.TestCase):
    def test_remove_the_cost_override_alongside_the_base_price_change(self):
        stock = overlay.fidelity.load_ours("buildings")["flood_barrier"]
        league = json.loads((overlay.OUT / "buildings.json").read_text())["flood_barrier"]
        self.assertEqual(stock["effects"]["cost_per_coastal_lowland"], 80)
        self.assertEqual(league["cost"], 120)
        self.assertEqual(league["tech"], "scientific_theory")
        self.assertEqual(league["effects"], {"cost_per_coastal_lowland": None})

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires a resolved Premier game")
    def test_price_and_contributions_must_match_the_resolved_game(self):
        path = Path(os.environ["CIVVIS_CPL_DATABASE"]).resolve()
        with closing(sqlite3.connect(path.as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
            self.assertTrue(overlay.flood_barrier_matches(db))
            for table, field, amount in (
                ("Buildings", "Cost", 80),
                ("Buildings_XP2", "CostMultiplierPerTile", 1),
                ("Buildings_XP2", "CostMultiplierPerSeaLevel", 1),
                ("Building_BuildChargeProductions", "PercentProductionPerCharge", 20),
            ):
                with self.subTest(field=field):
                    db.execute(f"CREATE TEMP TABLE {table} AS SELECT * FROM main.{table}")
                    db.execute(f"UPDATE temp.{table} SET {field}=? WHERE BuildingType='BUILDING_FLOOD_BARRIER'",
                               (amount,))
                    self.assertFalse(overlay.flood_barrier_matches(db))
                    db.rollback()
                    db.execute(f"DROP TABLE temp.{table}")


if __name__ == "__main__":
    unittest.main()
