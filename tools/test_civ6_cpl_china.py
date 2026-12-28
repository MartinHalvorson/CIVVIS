"""Verify the First Emperor grants and the common wall adjacencies."""

from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as bbg  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")


class FirstEmperor(unittest.TestCase):
    def test_the_overlay_changes_both_wall_adjacencies(self):
        wall = json.loads((bbg.OUT / "improvements.json").read_text())["great_wall"]
        self.assertEqual(wall["yields"], {"gold": None, "production": 1})
        self.assertEqual(wall["effects"]["adjacent_great_wall_gold"], 1)
        techs = json.loads((bbg.OUT / "tree_effects.json").read_text())["techs"]
        self.assertEqual(techs["castles"]["great_wall_culture_adjacency"], 1)
        note = json.loads((bbg.OUT / "civs.json").read_text())["China"]["note"]
        china, qin = note.split("\n")
        self.assertNotIn("Wonder", china)
        self.assertIn("Eureka and Inspiration", qin)
        for kind in ("technology", "civic"):
            self.assertNotIn("abilities/trait_" + kind + "_boost_wonder_era", bbg.STILL_DIFFERENT)

    @unittest.skipUnless(DATABASE, "requires a Premier gameplay database")
    def test_the_host_applies_the_effects_to_qin_alone(self):
        uri = Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1"
        with closing(sqlite3.connect(uri, uri=True)) as source, closing(sqlite3.connect(":memory:")) as db:
            source.backup(db)
            self.assertTrue(bbg.first_emperor_matches(db))
            for change in (
                "UPDATE LeaderTraits SET LeaderType='LEADER_QIN_ALT' WHERE TraitType='FIRST_EMPEROR_TRAIT'",
                "UPDATE Adjacency_YieldChanges SET YieldChange=2 WHERE ID='GreatWall_Culture'",
                "UPDATE RequirementSets SET RequirementSetType='REQUIREMENTSET_TEST_ANY' "
                "WHERE RequirementSetId='BBG_PLOT_IS_WALL_NEXT_TO_WALL_REQSET'",
                "DELETE FROM TraitModifiers WHERE ModifierId='TRAIT_TECHNOLOGY_BOOST_WONDER_ERA'",
                "DELETE FROM ModifierArguments WHERE ModifierId='BBG_TRAIT_WONDER_FOOD' AND Name='Amount'",
            ):
                with self.subTest(change=change):
                    db.execute(change)
                    self.assertFalse(bbg.first_emperor_matches(db))
                    db.rollback()
