"""Check Liang's promotion filters and the league's two Builder improvements."""

import json
import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_liang as liang  # noqa: E402
import civ6_bbg_overlay as bbg  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")


class LiangTests(unittest.TestCase):
    def test_both_resource_conditions_must_grant_the_same_yield(self):
        title = "BBG_AGRICULTURE_PROMOTION"
        self.assertEqual(liang.combine(title, {liang.IMPROVED: 1, liang.SETTLED: 1}),
                         {"improved_resource_food": 1})
        for parts in ({liang.IMPROVED: 1}, {liang.IMPROVED: 1, liang.SETTLED: 2}):
            with self.assertRaisesRegex(ValueError, "incomplete or unequal"):
                liang.combine(title, parts)

    def test_the_stock_park_and_fishery_bonuses_are_removed(self):
        changes = json.loads((bbg.OUT / "improvements.json").read_text(encoding="utf-8"))
        self.assertIsNone(changes["fishery"]["effects"]["liang_production"])
        self.assertEqual(changes["city_park"]["effects"],
                         {"adjacent_water_amenity": None, "liang_culture": None, "amenity": 1})
        self.assertEqual(changes["city_park"]["housing"], 2)
        tree = json.loads((bbg.OUT / "governors.json").read_text(encoding="utf-8"))
        titles = tree["liang"]["promotions"]
        self.assertIsNone(titles["aquaculture"])
        self.assertEqual(titles["water_works"]["requires"],
                         ["parks_and_recreation", "zoning_commissioner"])

    @unittest.skipUnless(DATABASE, "requires the private Premier gameplay database")
    def test_the_resolved_game_has_the_same_park_and_fishery_permissions_and_modifiers(self):
        projected = bbg.Ours()
        rows = projected.file("improvements")
        liang.improvements(Path(DATABASE), rows)
        changes = bbg.overlay_of(projected.shipped["improvements"], rows)
        shipped = json.loads((bbg.OUT / "improvements.json").read_text(encoding="utf-8"))
        for name, part in changes.items():
            self.assertEqual(shipped[name] | part, shipped[name])
