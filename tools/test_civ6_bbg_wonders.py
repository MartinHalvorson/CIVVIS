"""The league's Wonders: what the overlay says they do, and that no changed row goes unseen."""

import json
import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as bbg  # noqa: E402
import civ6_bbg_wonders as wonders  # noqa: E402
import civ6_fidelity as fidelity  # noqa: E402
from test_civ6_cpl_research import premier  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")


def tables(rows: dict[str, dict[str, str]], amounts: dict[str, str]) -> dict:
    """Wonders with their modifiers, each modifier with one amount."""
    return {
        "BuildingModifiers": {
            ("BUILDING_" + wonder, name): {} for wonder, names in rows.items() for name in names
        },
        "Modifiers": {(name,): {"ModifierType": kind}
                      for names in rows.values() for name, kind in names.items()},
        "ModifierArguments": {(name, "Amount"): {"Value": value} for name, value in amounts.items()},
        "RequirementSetRequirements": {},
        "RequirementSets": {},
    }


class LeagueWonders(unittest.TestCase):
    def test_effects_of_the_empire_replace_those_of_one_city(self):
        have = premier("wonders")
        self.assertEqual(have["chichen_itza"]["effects"],
                         {"empire_rainforest_culture": 1, "empire_rainforest_production": 1})
        self.assertEqual(have["university_of_sankore"]["effects"], {
            "domestic_route_city_faith": 1, "domestic_route_city_science": 2,
            "empire_route_gold": 2, "empire_route_science": 1, "incoming_foreign_route_gold": 1,
            "incoming_route_city_science": 2, "trade_route_capacity": 1,
        })
        self.assertEqual(have["venetian_arsenal"]["effects"],
                         {"empire_naval_unit_production_pct": 75})
        self.assertEqual(have["torre_de_belem"]["effects"], {"promote_current_ships": 1})
        self.assertEqual(have["pyramids"]["effects"], {"builder_charges": 1})

    def test_a_changed_row_that_nobody_answers_for_is_named(self):
        stock = tables({"COLOSSUS": {"KEPT": "A", "OLD": "A", "MORE": "A"}},
                       {"KEPT": "1", "OLD": "1", "MORE": "1"})
        league = tables({"COLOSSUS": {"KEPT": "A", "NEW": "A", "MORE": "A"}},
                        {"KEPT": "1", "NEW": "1", "MORE": "2"})
        found = wonders.census(stock, league, {"COLOSSUS"}, set())
        self.assertEqual([line.split()[2] for line in found], ["MORE:", "NEW:", "OLD:"])
        checked = {("COLOSSUS", name) for name in ("MORE", "NEW", "OLD")}
        self.assertEqual(wonders.census(stock, league, {"COLOSSUS"}, checked), [])
        # A row checked for one Wonder does not answer for another.
        elsewhere = {("ORACLE", name) for _, name in checked}
        self.assertEqual(len(wonders.census(stock, league, {"COLOSSUS"}, elsewhere)), 3)

    @unittest.skipUnless(DATABASE, "requires the private Premier gameplay database")
    def test_the_attached_rows_give_the_committed_overlay(self):
        rows = fidelity.load_cache_database(Path(DATABASE)).tables
        ours = bbg.Ours()
        checked = wonders.apply(rows, ours.file("wonders"))
        overlay = json.loads((bbg.OUT / "wonders.json").read_text(encoding="utf-8"))
        for name in ("chichen_itza", "colossus", "great_zimbabwe", "huey_teocalli",
                     "mont_st_michel", "orszaghaz", "taj_mahal", "university_of_sankore"):
            expected = bbg.overlay_of(ours.shipped["wonders"][name], ours.files["wonders"][name])
            self.assertEqual(overlay[name]["effects"], expected["effects"])
        self.assertIn(("UNIVERSITY_SANKORE", "UNIVERSITY_SANKORE_ADD_TRADER_CAPACITY"), checked)

        # The same rows without their link must fail.
        del rows["BuildingModifiers"]["BUILDING_COLOSSUS", "COLOSSUS_GOLD_TO_INCOMING_FOREIGN"]
        with self.assertRaisesRegex(ValueError, "COLOSSUS_GOLD_TO_INCOMING_FOREIGN"):
            wonders.apply(rows, bbg.Ours().file("wonders"))


if __name__ == "__main__":
    unittest.main()
