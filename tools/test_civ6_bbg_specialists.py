"""Exercise both the generated league specialist rates and their underlying tables."""

import json
import os
from pathlib import Path
import sqlite3
import sys
import unittest
from contextlib import closing

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402
import civ6_bbg_specialists as specialists  # noqa: E402


class Specialists(unittest.TestCase):
    def test_projected_values_with_stock_controls(self):
        stock = overlay.fidelity.load_ours("districts")
        patch = json.loads((overlay.OUT / "districts.json").read_text())
        self.assertEqual(stock["campus"]["citizen_yields"], {"science": 2})
        self.assertNotIn("citizen_yields", stock["seowon"])
        for key, value in specialists.SPECIALISTS.items():
            change = patch[key]["citizen_yields"]
            self.assertEqual(stock[key].get("citizen_yields", {}) | change, value)
        for key, value in specialists.POINTS.items():
            self.assertEqual(sum(stock[key]["great_person_points"].values()), 2)
            self.assertEqual(patch[key]["great_person_points"], value)

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires a resolved Premier game")
    def test_replacements_and_writer_timing(self):
        catalogue = overlay.fidelity.load_ours("districts")
        path = overlay.OUT.parent / "cpl-practice" / "districts.json"
        for district, row in json.loads(path.read_text()).items():
            catalogue[district] = catalogue.get(district, {}) | row
        db = Path(os.environ["CIVVIS_CPL_DATABASE"]).resolve()
        with closing(sqlite3.connect(db.as_uri() + "?mode=ro&immutable=1", uri=True)) as connection:
            self.assertEqual(specialists.apply(connection, catalogue), 10)
            self.assertEqual(catalogue["dzong"]["citizen_yields"], {"faith": 2})
            for table, statement, error in (
                ("District_CitizenYieldChanges", """DELETE FROM District_CitizenYieldChanges
                    WHERE DistrictType='DISTRICT_SEOWON' AND YieldType='YIELD_FOOD'""", "seowon"),
                ("District_CitizenYieldChanges", """UPDATE District_CitizenYieldChanges
                    SET YieldChange=3 WHERE DistrictType='DISTRICT_SUK_DZONG'""", "dzong"),
                ("District_GreatPersonPoints", """UPDATE District_GreatPersonPoints
                    SET PointsPerTurn=2 WHERE DistrictType='DISTRICT_ROYAL_NAVY_DOCKYARD'""", "royal_navy_dockyard"),
                ("Modifiers", """UPDATE Modifiers SET SubjectRequirementSetId='REQUIREMENTS_CITY_HAS_SHRINE'
                    WHERE ModifierId='TRAIT_SHRINE_WRITING_POINTS'""", "Lavra"),
                ("TraitModifiers", """INSERT INTO TraitModifiers (TraitType, ModifierId)
                    VALUES ('TRAIT_CIVILIZATION_DISTRICT_LAVRA','TRAIT_TIER3_MUSICIAN_POINTS')""", "Lavra"),
            ):
                with self.subTest(district=error):
                    connection.execute(f"CREATE TEMP TABLE {table} AS SELECT * FROM main.{table}")
                    self.assertEqual(connection.execute(statement).rowcount, 1)
                    with self.assertRaisesRegex(ValueError, error):
                        specialists.apply(connection, catalogue)
                    connection.rollback()
                    connection.execute(f"DROP TABLE temp.{table}")


if __name__ == "__main__":
    unittest.main()
