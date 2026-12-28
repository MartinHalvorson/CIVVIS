"""Read the Grand Vizier's effects and gates in the private Premier host."""

from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_governors as governors  # noqa: E402
import civ6_bbg_ibrahim as ibrahim  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")
ROOT = Path(__file__).resolve().parents[1]


class GrandVizier(unittest.TestCase):
    def test_the_city_and_army_branches_remove_the_stock_treaty_effects(self):
        row = json.loads((ROOT / "mods/better-balanced-game/governors.json").read_text())["ibrahim"]
        self.assertEqual(row["effects"], {"host_alliance_points": 0.5, "military_unit_production_pct": 25})
        nodes = row["promotions"]
        self.assertEqual(nodes["head_falconer"]["effects"]["science_per_pop"], 1)
        self.assertEqual(nodes["khass_oda_bashi"]["effects"]["culture_per_pop"], 1)
        self.assertIsNone(nodes["khass_oda_bashi"]["effects"]["host_alliance_points"])
        self.assertEqual(nodes["capou_agha"]["effects"]["city_unit_defense"], 3)
        self.assertEqual(nodes["capou_agha"]["effects"]["nearby_unit_movement"], 1)
        self.assertIsNone(nodes["capou_agha"]["effects"]["host_grievance_fade"])
        self.assertIsNone(nodes["grand_vizier"]["effects"]["host_loyalty_pressure_ignored"])

    def test_yield_types_and_the_ten_tile_gate_are_mandatory(self):
        with self.assertRaises(ValueError):
            ibrahim.check(None, "GOVERNOR_PROMOTION_HEAD_FALCONER", [
                ibrahim.modifier("SINGLE_CITY_ADJUST_CITY_YIELD_PER_POPULATION", 1, YieldType="YIELD_CULTURE")
            ])
        with self.assertRaises(ValueError):
            ibrahim.check(None, "GOVERNOR_PROMOTION_SERASKER", [
                ibrahim.modifier("GOVERNOR_ADJUST_DISTRICT_COMBAT_BONUS", 10)
            ])

    @unittest.skipUnless(DATABASE, "requires the private Premier gameplay database")
    def test_the_other_suleiman_and_a_shorter_range_do_not_qualify(self):
        with closing(sqlite3.connect(Path(DATABASE).resolve().as_uri() + "?mode=ro", uri=True)) as source, \
                closing(sqlite3.connect(":memory:")) as db:
            source.backup(db)
            tree = governors.project(db, expanded=True)["ibrahim"]
            self.assertEqual(tree["establish_turns"], 3)
            self.assertEqual(tree["promotions"]["grand_vizier"]["effects"],
                             {"city_amenities": 5, "city_center_housing": 5})
            db.execute("UPDATE LeaderTraits SET LeaderType='LEADER_SULEIMAN_ALT' WHERE TraitType=?",
                       (ibrahim.ABILITY,))
            with self.assertRaisesRegex(ValueError, "changed leader"):
                ibrahim.verify_assignment(db)
            db.rollback()
            for gate, argument in ((ibrahim.RANGE, "MaxDistance"), (ibrahim.CENTER, "DistrictType")):
                db.execute("""UPDATE RequirementArguments SET Value='9' WHERE Name=? AND RequirementId IN
                              (SELECT RequirementId FROM RequirementSetRequirements WHERE RequirementSetId=?)""",
                           (argument, gate))
                with self.assertRaisesRegex(ValueError, "condition"):
                    ibrahim.verify_gate(db, gate)
                db.rollback()
