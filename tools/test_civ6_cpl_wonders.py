"""Protect the Premier wonder pool and optional Firaxis comparison."""

from __future__ import annotations

import json
import os
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_cpl_wonders as w  # noqa: E402


class PremierWonders(unittest.TestCase):
    def setUp(self):
        self.extra = json.loads(w.OUTPUT.read_text())

    def test_full_pool_with_three_excluded(self):
        additions = self.extra.keys() - w.stock()
        self.assertEqual(len(additions), 20)
        self.assertTrue(all(self.extra[name]["natural_wonder"] for name in additions))
        pool = additions | w.stock()
        self.assertEqual(len(pool), 54)
        removals = {w.name(value) for value in ("FEATURE_NAMIB", "FEATURE_MATTERHORN", "FEATURE_BERMUDA_TRIANGLE")}
        self.assertEqual(removals, w.EXCLUDED)
        self.assertEqual(len(pool - removals), 51)

    def test_corrections_to_the_inherited_bbg_rows(self):
        self.assertEqual(w.stock().intersection(self.extra), {"dead_sea", "lake_retba", "pantanal", "torres_del_paine"})
        for sea in ("dead_sea", "lake_retba"):
            self.assertEqual(self.extra[sea], {"fresh_water": True})
        self.assertEqual(self.extra["pantanal"]["placement"]["not_adjacent_types"], ["snow"])
        self.assertEqual(self.extra["torres_del_paine"]["placement"]["not_adjacent_types"], ["desert", "snow"])

    def test_host_yields_and_features(self):
        self.assertEqual(self.extra["barringer_crater"]["yields"], {"food": 2, "gold": 3, "science": 3})
        self.assertEqual(self.extra["cerro_de_potosi"]["adjacent_yields"], {"gold": 3, "production": 1})
        self.assertEqual(self.extra["ounianga"]["adjacent_yields"], {"food": 1})
        self.assertTrue(self.extra["lake_victoria"]["lake"])
        self.assertTrue(self.extra["krakatoa"]["volcano"])
        self.assertEqual(self.extra["mosi_oa_tunya"]["appeal"], 4)

    def test_placement_carries_height_water_and_shapes(self):
        def placement(key):
            return self.extra[key]["placement"]
        self.assertEqual(placement("bioluminescent_bay")["land_distance"], [1, 1])
        self.assertEqual(placement("sinai")["mountain_terrain"], ["desert", "plains"])
        self.assertEqual(placement("motlatse_canyon")["shape"], "roraima")
        self.assertEqual(placement("namib_sand_sea")["shape"], "straight")
        self.assertEqual(placement("sri_pada")["adjacent_feature"], ["jungle"])
        self.assertTrue(placement("lencois_maranhenses")["requires_coast"])
        self.assertTrue(placement("motlatse_canyon")["requires_river"])
        self.assertFalse(placement("barringer_crater")["hills"])
        self.assertIn("plains", placement("barringer_crater")["not_adjacent_types"])
        self.assertNotIn("plains_hills", placement("barringer_crater")["not_adjacent_types"])

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires a private CPL game database")
    def test_all_rows_match_the_active_host(self):
        self.assertEqual(self.extra, w.load(Path(os.environ["CIVVIS_CPL_DATABASE"])))


if __name__ == "__main__":
    unittest.main()
