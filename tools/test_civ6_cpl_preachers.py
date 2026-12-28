"""Keep religious grants, charges and pressure tied to the active Premier rules."""

import json
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as bbg  # noqa: E402
import civ6_bbg_preachers as preachers  # noqa: E402
import civ6_fidelity as fidelity  # noqa: E402
from test_civ6_cpl_research import premier  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")


class LeaguePreachers(unittest.TestCase):
    def test_worship_income_replaces_the_shipped_effects(self):
        buildings = premier("buildings")
        self.assertEqual(buildings["pagoda"]["effects"], {"influence_points": 1})
        self.assertEqual(buildings["dar_e_mehr"]["effects"], {"not_pillaged": 1})
        self.assertEqual(buildings["dar_e_mehr"]["yields"], {"faith": 3, "culture": 3})

    def test_wonder_replacements_leave_the_guru_discount(self):
        self.assertEqual(premier("buildings")["mosque"]["effects"],
                         {"religious_unit_spread_charges": 2, "missionaries": 1})
        wonders = premier("wonders")
        self.assertEqual(wonders["hagia_sophia"]["effects"], {"empire_shrine_science": 2})
        temple = wonders["meenakshi_temple"]["effects"]
        self.assertNotIn("gurus", temple)
        self.assertEqual(temple["apostles"], 2)
        self.assertEqual(temple["guru_purchase_discount_pct"], 30)
        self.assertEqual(temple["empire_woods_rainforest_faith"], 1)

    @unittest.skipUnless(DATABASE, "requires the private Premier gameplay database")
    def test_attached_grants_and_their_targets_match_the_committed_overlay(self):
        tables = fidelity.load_cache_database(Path(DATABASE)).tables
        ours = bbg.Ours()
        preachers.apply(tables, ours.file("buildings"), ours.file("wonders"))
        for name, keys in (("buildings", ["mosque", "pagoda", "dar_e_mehr"]),
                           ("wonders", ["meenakshi_temple", "hagia_sophia"])):
            overlay = json.loads((bbg.OUT / f"{name}.json").read_text(encoding="utf-8"))
            for key in keys:
                expected = bbg.overlay_of(ours.shipped[name][key], ours.files[name][key])
                self.assertEqual(overlay[key]["effects"], expected["effects"])

        # Leaving the same argument rows behind without an active link must fail.
        stale = {"BuildingType": "BUILDING_PAGODA", "ModifierId": "PAGODA_ADJUST_FAVOR"}
        with patch.dict(tables["BuildingModifiers"], {tuple(stale.values()): stale}):
            with self.assertRaisesRegex(ValueError, "PAGODA_ADJUST_FAVOR"):
                preachers.apply(tables, {}, {})
        with patch.dict(tables["Building_YieldsPerEra"], {("BUILDING_DAR_E_MEHR", "YIELD_FAITH"): {}}):
            with self.assertRaisesRegex(ValueError, "DAR_E_MEHR"):
                preachers.apply(tables, {}, {})
        del tables["BuildingModifiers"]["BUILDING_MOSQUE", "BBG_MOSQUE_GRANT_MISSIONARY"]
        with self.assertRaisesRegex(ValueError, "BBG_MOSQUE_GRANT_MISSIONARY"):
            preachers.apply(tables, {}, {})

    def test_league_stave_church_pays_faith_on_resources(self):
        self.assertEqual(premier("buildings")["stave_church"]["effects"],
                         {"coastal_resource_production": 1, "visible_resource_faith": 1})

    @unittest.skipUnless(DATABASE, "requires the private Premier gameplay database")
    def test_a_woods_bonus_cannot_return_alongside_the_active_stave_church_income(self):
        tables = fidelity.load_cache_database(Path(DATABASE)).tables
        tables["ModifierArguments"]["STAVE_CHURCH_FAITHWOODSADJACENCY", "Amount"]["Value"] = "1"
        with self.assertRaisesRegex(ValueError, "STAVE_CHURCH_FAITHWOODSADJACENCY"):
            preachers.apply(tables, {}, {})

    @unittest.skipUnless(DATABASE, "requires the private Premier gameplay database")
    def test_pressure_and_religious_unit_cost_progression(self):
        db = fidelity.load_cache_database(Path(DATABASE))
        theirs = fidelity.project_units(db)
        units = premier("units")
        for kind in ("missionary", "apostle", "inquisitor", "guru"):
            for key in ("charges", "religious_strength", "moves", "cost", "cost_per_copy"):
                self.assertEqual(units[kind][key], theirs[kind][key], (kind, key))
        for kind in ("missionary", "apostle"):
            self.assertEqual(units[kind]["religious_spread"], theirs[kind]["religious_spread"])
        eviction = {r["UnitType"]: int(r["ReligionEvictPercent"]) for r in db.rows("Units")
                    if int(r["ReligiousStrength"]) > 0}
        self.assertEqual(eviction, {"UNIT_MISSIONARY": 10, "UNIT_APOSTLE": 25,
                                    "UNIT_INQUISITOR": 75, "UNIT_GURU": 0})
        # The fixed pressure constants and the league's trade and condemnation changes.
        params = premier("parameters")
        with patch.object(fidelity, "load_ours", return_value=params):
            ours = fidelity.ours_parameters()
        spread = {r["Name"]: float(r["Value"]) for r in db.rows("GlobalParameters")
                  if r["Name"].startswith("RELIGION_SPREAD_")}
        self.assertEqual(spread, {k: row["value"] for k, row in ours.items()
                                  if k.startswith("RELIGION_SPREAD_")})


if __name__ == "__main__":
    unittest.main()
