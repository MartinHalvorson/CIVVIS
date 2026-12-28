"""The nine CPL structures, including checks against an optional resolved gameplay DB."""

import os
import sqlite3
import sys
import unittest
from contextlib import closing
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_cpl_structures as structures  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")


def overlay(table):
    specs = structures.read(structures.MOD / f"{table}.json")
    return {k: v for k, v in specs.items() if table != "improvements" or "resources" not in v}


class Structures(unittest.TestCase):
    def test_inventory_and_replacement_targets(self):
        added = set()
        for table in ("buildings", "districts", "improvements"):
            stock = structures.read(structures.ROOT / f"data/{table}.json")
            bbg = structures.read(structures.ROOT / f"mods/better-balanced-game/{table}.json")
            for name, row in overlay(table).items():
                self.assertNotIn(name, added | set(stock) | set(bbg))
                added.add(name)
                if table != "improvements":
                    self.assertIn(row["replaces"], stock)
        self.assertEqual(added, set(structures.KEYS.values()))
        self.assertEqual(len(added), 9)
        self.assertEqual(overlay("buildings")["royal_tomb"]["unique_to"], "Phoenicia")
        self.assertEqual(overlay("buildings")["coffee_house"]["great_work_slots"], {"any": 3})
        self.assertFalse(overlay("districts")["pochteca_enclave"]["specialty"])
        for spec in overlay("improvements").values():
            self.assertFalse(spec["same_adjacent_valid"])
            self.assertEqual(spec["requires_adjacent_resource_classes"], ["bonus", "luxury"])

    @unittest.skipUnless(DATABASE, "needs the CPL lab gameplay database")
    def test_resolved_rows(self):
        with closing(sqlite3.connect(Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
            for group, specs in structures.project(db).items():
                self.assertEqual(overlay(group), specs)

    @unittest.skipUnless(DATABASE, "needs the CPL lab gameplay database")
    def test_attached_modifiers_and_progression(self):
        db = sqlite3.connect(Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1", uri=True)
        self.addCleanup(db.close)

        def amounts(table, host, prefix):
            return dict(db.execute(f"""
                SELECT ModifierId, CAST(Value AS REAL) FROM {table}Modifiers JOIN ModifierArguments USING(ModifierId)
                WHERE {table}Type=? AND Name='Amount' AND ModifierId LIKE ?
            """, (host, prefix + "%")))

        self.assertEqual(amounts("Building", "BUILDING_SUK_PILLAR_TOMB", "SUK_PILLAR_TOMB_"), {
            f"SUK_PILLAR_TOMB_{n}_YIELD_{kind}": value for n in (2, 4)
            for kind, value in (("GOLD", 2), ("SCIENCE", 1))})
        self.assertEqual(amounts("Building", "BUILDING_MER_COFFEE_HOUSE", "COFFEE_HOUSE_"),
                         {"COFFEE_HOUSE_DISTRICT_CULTURE": 1, "COFFEE_HOUSE_DISTRICT_SCIENCE": 1})
        self.assertEqual(amounts("Building", "BUILDING_MER_HLAIW", "MER_HLAIW_"),
                         {"MER_HLAIW_CULTURE_PER_POP": .25, "MER_HLAIW_FAITH_PER_POP": .25})
        self.assertEqual(amounts("Improvement", "IMPROVEMENT_LIME_THULE_WBH", "BBG_WBH_"),
                         {"BBG_WBH_FOOD_SNOW": 2, "BBG_WBH_FOOD_TUNDRA": 1})
        self.assertEqual(set(db.execute("""
            SELECT PrereqCivic, YieldType, BonusYieldChange FROM Improvement_BonusYieldChanges
            WHERE ImprovementType='IMPROVEMENT_CVS_ANACAONA_UI'
        """)), {(c, "YIELD_CULTURE", 1) for c in ("CIVIC_MEDIEVAL_FAIRES", "CIVIC_NATURAL_HISTORY")})
        discounts = amounts("District", "DISTRICT_SUK_DZONG", "SUK_DZONG_BUILDING_")
        self.assertIn("SUK_DZONG_BUILDING_SHRINE", discounts)
        self.assertEqual(set(discounts.values()), {10})
        self.assertEqual(dict(db.execute("""
            SELECT DistrictType, CostProgressionParam1 FROM Districts
            WHERE DistrictType IN ('DISTRICT_SUK_DZONG','DISTRICT_CVS_TAINO_UI','DISTRICT_LIME_TEO_TOLLAN')
        """)), {"DISTRICT_SUK_DZONG": 35, "DISTRICT_CVS_TAINO_UI": 35, "DISTRICT_LIME_TEO_TOLLAN": 25})


if __name__ == "__main__":
    unittest.main()
