"""Compare all active city limits with the private Premier GameplayDB."""

from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
from civ6_control import cpl_rules  # noqa: E402
from civ6_fidelity import slug  # noqa: E402


def limited():
    records = json.loads((ROOT / "data/improvements.json").read_text())
    for mod in ("better-balanced-game", "cpl-practice"):
        cpl_rules.merge(records, json.loads((ROOT / "mods" / mod / "improvements.json").read_text()))
    return {kind for kind, spec in records.items() if spec.get("one_per_city")}


class ImprovementLimits(unittest.TestCase):
    def test_the_five_limited_improvements_in_the_practice_rules(self):
        self.assertEqual(limited(), {"city_park", "nubian_pyramid", "open_air_museum", "golf_course",
                                     "ice_hockey_rink"})

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires a loaded private Premier game")
    def test_every_host_limit_matches_the_active_overlay(self):
        uri = Path(os.environ["CIVVIS_CPL_DATABASE"]).resolve().as_uri()
        with closing(sqlite3.connect(uri + "?mode=ro", uri=True)) as db:
            rows = db.execute("SELECT ImprovementType FROM Improvements WHERE OnePerCity = 1").fetchall()
        self.assertEqual(limited(), {slug(name, "IMPROVEMENT_") for name, in rows})


if __name__ == "__main__":
    unittest.main()
