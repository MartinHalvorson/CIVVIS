"""Protect leader placement from both missing rows and stock ruleset drift."""

from __future__ import annotations

import json
import os
import sqlite3
import sys
import unittest
from contextlib import closing
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_cpl_bias as bias  # noqa: E402


class StartPreferences(unittest.TestCase):
    def test_the_major_roster_does_not_import_city_state_preferences(self):
        identifiers = bias.civs()
        self.assertEqual(len(identifiers), 50)
        self.assertEqual(len(set(identifiers.values())), 50)
        self.assertEqual(identifiers["Babylon"], "CIVILIZATION_BABYLON_STK")
        self.assertEqual(identifiers["Ottomans"], "CIVILIZATION_OTTOMAN")
        self.assertNotIn("Austria", identifiers)

    def test_standard_rows_change_only_start_preferences(self):
        overlay = json.loads(bias.OUTPUT.read_text())
        rows = {key: value for key, value in overlay.items() if key in bias.civs()}
        self.assertEqual(set(overlay) - rows.keys(), {name for name, _ in bias.expanded.CIVS.values()})
        self.assertEqual(len(rows), 35)
        self.assertFalse(set(rows) - bias.civs().keys())
        self.assertFalse({k for r in rows.values() for k in r} - {"start_bias", "starts_at_sea"})
        self.assertEqual(rows["Maori"], {"starts_at_sea": None, "start_bias": {
            "terrain": [{"terrain": "coast", "tier": 1}]}})
        self.assertEqual({s["placement"] for row in rows.values() if (s := row.get("start_bias", {}))
                          and "placement" in s}, bias.CUSTOM)
        self.assertEqual(rows["Kongo"]["start_bias"]["additional"], [{"tier": 5, "feature": ["forest"]}])
        self.assertEqual(rows["Maya"]["start_bias"]["additional"], [{"tier": 4, "resource": ["bananas"]}])
        self.assertEqual(rows["Scythia"]["start_bias"]["additional"], [
            {"tier": 4, "resource": ["cattle", "sheep"]}])
        self.assertEqual(sum(len(t.get("avoid_feature", [])) for row in rows.values()
                             for t in row["start_bias"].get("additional", [])), 8)

    def test_flat_hills_and_mountains_retain_distinct_preferences(self):
        self.assertEqual(bias.terrain("TERRAIN_GRASS", 2), {"terrain": "grassland", "tier": 2, "hills": False})
        self.assertEqual(bias.terrain("TERRAIN_GRASS_HILLS", 2), {"terrain": "grassland", "tier": 2, "hills": True})
        self.assertEqual(bias.terrain("TERRAIN_PLAINS_MOUNTAIN", 1), {"terrain": "mountain", "tier": 1})

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires the private host database")
    def test_the_overlay_matches_a_completed_premier_game(self):
        db = Path(os.environ["CIVVIS_CPL_DATABASE"]).resolve()
        with closing(sqlite3.connect(db.as_uri() + "?mode=ro&immutable=1", uri=True)) as connection:
            self.assertEqual(bias.project(connection), json.loads(bias.OUTPUT.read_text()))


if __name__ == "__main__":
    unittest.main()
