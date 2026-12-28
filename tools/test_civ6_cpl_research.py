"""Match the combined Premier research trees to the resolved gameplay database."""

import json
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_fidelity as fidelity  # noqa: E402
from test_civ6_bbg_overlay import merged  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")


def premier(name):
    rows = fidelity.load_ours(name)
    for mod in ("better-balanced-game", "cpl-practice"):
        path = fidelity.REPO / "mods" / mod / f"{name}.json"
        if path.exists():
            rows = merged(rows, json.loads(path.read_text(encoding="utf-8")))
    return rows


class PremierResearch(unittest.TestCase):
    def test_the_two_overlays_preserve_trigger_details_and_column_prices(self):
        techs, civics = premier("techs"), premier("civics")
        self.assertEqual(techs["guidance_systems"]["boost"], {"trigger": "kill_with:fighter"})
        self.assertEqual(techs["guidance_systems"]["cost"], 1942.5)
        self.assertEqual(techs["advanced_ai"]["random_costs"], [2200, 2300])
        self.assertEqual(civics["craftsmanship"]["boost"], {"trigger": "improvements", "count": 2})
        self.assertEqual(civics["near_future_governance"]["boost"]["percent"], 90)
        self.assertEqual(civics["future_civic"]["cost"], 5250)

    @unittest.skipUnless(DATABASE, "needs the private Premier gameplay database")
    def test_resolved_costs_prerequisites_and_boosts(self):
        db = fidelity.load_cache_database(Path(DATABASE))
        rules = {name: premier(name) for name in ("techs", "civics", "parameters")}
        # Reuse the normal stock audit's naming and trigger conversions after
        # applying both overlays. Random Future columns have no fixed edges.
        with patch.object(fidelity, "load_ours", rules.__getitem__):
            for name, table, key, prefix, project in (
                ("techs", "Technologies", "TechnologyType", "TECH_", fidelity.project_techs),
                ("civics", "Civics", "CivicType", "CIVIC_", fidelity.project_civics),
            ):
                expected = project(db)
                actual = fidelity.ours_tree(name, key)
                self.assertEqual(actual.keys(), expected.keys())
                for node, spec in expected.items():
                    self.assertEqual(actual[node], spec, node)
                repeatable = {fidelity.slug(row[key], prefix) for row in db.rows(table)
                              if fidelity.truthy(row.get("Repeatable"))}
                self.assertEqual({k for k, v in rules[name].items() if v.get("repeatable")}, repeatable)

            # None of the espionage-only rows should turn into ordinary
            # triggers. Their fallback credit is 40% in node_boost_credit.
            triggers = fidelity.project_boosts(db)
            self.assertEqual(fidelity.ours_boosts(), triggers)
            late = [row for row in db.rows("Boosts")
                    if row["BoostClass"] == "BOOST_TRIGGER_NONE_LATE_GAME_CRITICAL_TECH"]
            self.assertEqual((len(triggers), len(late)), (120, 11))
            self.assertTrue(all(row["Boost"] == "40" for row in late))

        # The ahead-of-era technology surcharge comes from BBG. The other
        # percentages are the fixed Gathering Storm values in Game::tree_cost.
        params = {row["Name"]: row["Value"] for row in db.rows("GlobalParameters")}
        ahead = "TECH_COST_PERCENT_CHANGE_AFTER_GAME_ERA"
        self.assertEqual(int(params[ahead]), rules["parameters"][ahead.lower()])
        self.assertEqual(int(params["CIVIC_COST_PERCENT_CHANGE_AFTER_GAME_ERA"]), 20)
        for prefix in ("TECH", "CIVIC"):
            self.assertEqual(int(params[f"{prefix}_COST_PERCENT_CHANGE_BEFORE_GAME_ERA"]), -20)


if __name__ == "__main__":
    unittest.main()
