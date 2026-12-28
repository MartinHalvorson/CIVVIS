"""The simulator overlay and the private Firaxis host must agree on the preset."""

import json
import os
import sqlite3
import sys
import unittest
from contextlib import closing
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
from civ6_control import cpl_victory as host  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_VICTORY_DATABASE")


def overlay(name):
    return json.loads((ROOT / f"mods/cpl-practice/{name}.json").read_text())


class VictoryOverlay(unittest.TestCase):
    def test_requirements_and_projects(self):
        parameters = overlay("parameters")
        for key in ("GREATWORK_ART_LOCK_TIME", "TOURISM_TOURISM_TO_MOVE_CITIZEN", "TOURISM_BASE_FROM_WONDER"):
            self.assertEqual(parameters[key.lower().replace("greatwork", "great_work")], host.GLOBALS[key])
        self.assertEqual(parameters["moon_landing_culture_multiplier"],
                         host.BONUSES["PROJECT_COMPLETION_GRANT_CULTURE_BASED_ON_SCIENCE_RATE", "Multiplier"])
        self.assertEqual(parameters["world_congress"]["world_leader"]["from_era"], 2)
        self.assertEqual(overlay("civics")["future_civic"]["cost"], 5250)

    def test_the_practice_tree_uses_percentages_of_the_printed_value(self):
        effects = overlay("tree_effects")
        self.assertEqual(overlay("modifiers")["computers_boost_all_tourism"]["effects"]["tourism_pct"],
                         host.BONUSES["COMPUTERS_BOOST_ALL_TOURISM", "Amount"])
        self.assertEqual(effects["civics"]["cultural_hegemony"]["tourism_pct"],
                         host.BONUSES["CULTURAL_HEGEMONY_BOOST_ALL_TOURISM", "Amount"])
        self.assertEqual(effects["civics"]["opera_ballet"]["writing_tourism_pct"] + 100,
                         host.BONUSES["OPERA_BALLET_BOOST_WRITING_TOURISM", "ScalingFactor"])
        for (key, argument), value in host.BONUSES.items():
            if key.startswith("STEAMPOWER_"):
                self.assertEqual(argument, "ScalingFactor")
                self.assertEqual(effects["techs"]["steam_power"]["art_tourism_pct"] + 100, value)

    def test_all_host_categories_including_repeated_art(self):
        rates = overlay("parameters")["great_work_rates"]
        for kind, (tourism, primary, yield_value) in host.WORKS.items():
            rate = rates.get(kind.lower(), rates["art"])
            self.assertEqual(rate, {primary.lower(): yield_value, "tourism": tourism}, kind)
        for slot in ("ART", "PALACE"):
            primary, tourism = host.SLOTS[slot]
            self.assertEqual(rates["repeated_artist"], {"culture": primary, "tourism": tourism})

    @unittest.skipUnless(DATABASE, "requires a completed private Premier game")
    def test_match_the_effective_firaxis_database(self):
        path = Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1"
        with closing(sqlite3.connect(path, uri=True)) as db:
            checked = host.check(db)
            # Firaxis uses a one-based chronology. CIVVIS uses an index into the era list.
            eras = [row[0] for row in db.execute("SELECT EraType FROM Eras ORDER BY ChronologyIndex")]
            self.assertEqual(eras[0], "ERA_ANCIENT")
            era = eras.index(checked["world_leader"])
        self.assertEqual(overlay("parameters")["world_congress"]["world_leader"]["from_era"], era)
        self.assertEqual(overlay("civics")["future_civic"]["cost"], checked["future_civic"])


if __name__ == "__main__":
    unittest.main()
