"""Check that the Cardinal's title groups stay complete under BBG changes."""

import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_moksha as moksha  # noqa: E402
import civ6_bbg_overlay as bbg  # noqa: E402


class Moksha(unittest.TestCase):
    def test_the_two_paths_replace_stock_rewards(self):
        row = json.loads((bbg.OUT / "governors.json").read_text())["moksha"]
        self.assertEqual(row["establish_turns"], 4)
        self.assertEqual(row["effects"]["culture_pct"], 15)
        titles = row["promotions"]
        self.assertIsNone(titles["grand_inquisitor"])
        self.assertIsNone(titles["laying_on_of_hands"])
        self.assertIsNone(titles["citadel_of_god"]["effects"]["building_completion_faith_pct"])
        self.assertIsNone(titles["patron_saint"]["effects"]["apostle_extra_promotion"])
        self.assertEqual(titles["divine_architect"]["requires"], ["connoisseur"])
        self.assertEqual(titles["curator"]["requires"], ["divine_architect", "patron_saint"])

    def test_different_tourism_scaling_or_partial_religious_immunity_is_rejected(self):
        objects = dict.fromkeys(moksha.OBJECTS, 100)
        self.assertEqual(moksha.combine(moksha.CURATOR, objects), {"great_work_tourism_pct": 100})
        objects["GREATWORKOBJECT_MUSIC"] = 50
        with self.assertRaisesRegex(ValueError, "Curator"):
            moksha.combine(moksha.CURATOR, objects)
        del objects["GREATWORKOBJECT_MUSIC"]
        with self.assertRaisesRegex(ValueError, "Curator"):
            moksha.combine(moksha.CURATOR, objects)
        with self.assertRaisesRegex(ValueError, "incomplete"):
            moksha.combine(moksha.CONNOISSEUR, {"PRESSURE": 1})
        with self.assertRaisesRegex(ValueError, "incomplete"):
            moksha.combine(moksha.CITADEL, {"holy_site_prophet_points": 2})
