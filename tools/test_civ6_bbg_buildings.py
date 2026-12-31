"""The league's buildings and districts: what the overlay says, and that no changed row goes unseen."""

import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_buildings as structures  # noqa: E402
import civ6_bbg_overlay as bbg  # noqa: E402
import civ6_fidelity as fidelity  # noqa: E402
from test_civ6_bbg_wonders import tables as wonder_tables  # noqa: E402
from test_civ6_cpl_research import premier  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")


def tables(rows, amounts):
    empty = ("DistrictModifiers", "TechnologyModifiers", "CivicModifiers")
    return {**wonder_tables(rows, amounts), **{table: {} for table in empty}}


class LeagueBuildings(unittest.TestCase):
    def test_the_overlay_carries_the_league_effects(self):
        buildings, districts = premier("buildings"), premier("districts")
        self.assertEqual(buildings["water_mill"]["effects"], {
            "farm_production": 1, "terrace_farm_production": 1,
        })
        self.assertNotIn("requires_river_city", buildings["palgum"]["effects"])
        self.assertEqual(buildings["bank"]["effects"],
                         {"destination_route_gold": 1, "origin_route_gold": 2})
        self.assertEqual(buildings["stock_exchange"]["effects"]["origin_route_gold"], 4)
        self.assertNotIn("electricity_culture", buildings["electronics_factory"]["effects"])
        self.assertEqual(buildings["electronics_factory"]["yields"]["culture"], 4)
        self.assertEqual(districts["acropolis"]["modifiers"], [])
        self.assertEqual(districts["neighborhood"]["yields"], {"food": 2})
        self.assertEqual(premier("tree_effects")["civics"]["nuclear_program"],
                         {"research_lab_science": 3})
        self.assertNotIn("tourism_after_conservation", buildings["arena"]["effects"])
        self.assertEqual(premier("techs")["military_science"]["modifiers"], ["civic_grant_spy"])

    def test_a_changed_row_that_nobody_answers_for_is_named(self):
        stock = tables({"BANK": {"KEPT": "A", "OLD": "A", "MORE": "A"}},
                       {"KEPT": "1", "OLD": "1", "MORE": "1"})
        league = tables({"BANK": {"KEPT": "A", "NEW": "A", "MORE": "A"}},
                        {"KEPT": "1", "NEW": "1", "MORE": "2"})
        league["DistrictModifiers"] = {("DISTRICT_DAM", "KEPT"): {}}
        league["CivicModifiers"] = {("CIVIC_THEOLOGY", "KEPT"): {}}
        found = structures.census(stock, league, set(), set())
        self.assertEqual([line.split(":")[0] for line in found],
                         ["BANK MORE", "BANK NEW", "BANK OLD", "CIVIC_THEOLOGY KEPT", "DAM KEPT"])
        checked = {("BANK", name) for name in ("MORE", "NEW", "OLD")}
        self.assertEqual(len(structures.census(stock, league, set(), checked)), 2)
        self.assertEqual(len(structures.census(stock, league, {"BANK"}, set())), 2)

    @unittest.skipUnless(DATABASE, "requires the private Premier gameplay database")
    def test_a_row_that_differs_or_is_missing_stops_the_run(self):
        rows = fidelity.load_cache_database(Path(DATABASE)).tables

        def run():
            ours = bbg.Ours()
            return structures.apply(rows, *(ours.file(it) for it in ("buildings", "districts", "techs", "tree_effects")))

        self.assertIn(("WATER_MILL", "BBG_WATERMILL_PRODUCTION_FARM"), run())
        for mill in ("BUILDING_WATER_MILL", "BUILDING_PALGUM"):
            row = rows["Buildings"][mill,]
            row["RequiresAdjacentRiver"] = "1"
            with self.assertRaisesRegex(ValueError, mill):
                run()
            row["RequiresAdjacentRiver"] = "0"
        amount = rows["ModifierArguments"]["BBG_BANK_TRADEROUTE_FROM_DOMESTIC", "Amount"]
        amount["Value"] = "3"
        with self.assertRaisesRegex(ValueError, "BBG_BANK_TRADEROUTE_FROM_DOMESTIC on BANK"):
            run()
        amount["Value"] = "2"
        del rows["DistrictModifiers"]["DISTRICT_HARBOR", "BBG_HARBOR_HOUSING"]
        with self.assertRaisesRegex(ValueError, "BBG_HARBOR_HOUSING on HARBOR"):
            run()


if __name__ == "__main__":
    unittest.main()
