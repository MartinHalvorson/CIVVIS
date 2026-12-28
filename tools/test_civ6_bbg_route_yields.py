"""Ensure league routes pay for the destination, in the proper direction."""

from contextlib import closing
import os
from pathlib import Path
import sqlite3
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402


class RouteYields(unittest.TestCase):
    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires a resolved Premier game")
    def test_payments_do_not_move_to_the_origin_or_the_other_route_type(self):
        path = Path(os.environ["CIVVIS_CPL_DATABASE"]).resolve()
        with closing(sqlite3.connect(path.as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
            self.assertTrue(overlay.district_routes_match(db))
            db.execute("CREATE TEMP TABLE District_TradeRouteYields AS SELECT * FROM main.District_TradeRouteYields")
            for kind, field, amount in (
                ("FOOD", "YieldChangeAsOrigin", 1),
                ("FAITH", "YieldChangeAsDomesticDestination", 1),
                ("PRODUCTION", "YieldChangeAsInternationalDestination", 0),
            ):
                with self.subTest(kind=kind):
                    district = "AERODROME" if kind == "PRODUCTION" else "PRESERVE"
                    rows = db.execute(f"UPDATE District_TradeRouteYields SET {field}=? WHERE DistrictType=? AND YieldType=?",
                                      (amount, "DISTRICT_" + district, "YIELD_" + kind))
                    self.assertEqual(rows.rowcount, 1)
                    self.assertFalse(overlay.district_routes_match(db))
                    db.rollback()


if __name__ == "__main__":
    unittest.main()
