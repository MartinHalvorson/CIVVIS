"""BBG scientific and civil actions, with an optional accepted gameplay cache."""

import json
import os
import sqlite3
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402
import civ6_bbg_retirements as retirements  # noqa: E402


class Retirements(unittest.TestCase):
    def test_aalto_needs_appeal_four_and_not_just_an_aptly_named_set(self):
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        db.executescript("""
            CREATE TABLE RequirementSets (RequirementSetId, RequirementSetType);
            CREATE TABLE RequirementSetRequirements (RequirementSetId, RequirementId);
            CREATE TABLE Requirements (RequirementId, RequirementType, Inverse);
            CREATE TABLE RequirementArguments (RequirementId, Name, Value);
            INSERT INTO RequirementSets VALUES ('PLOT_BREATHTAKING_APPEAL', 'REQUIREMENTSET_TEST_ALL');
            INSERT INTO RequirementSetRequirements VALUES ('PLOT_BREATHTAKING_APPEAL', 'plot');
            INSERT INTO Requirements VALUES ('plot', 'REQUIREMENT_PLOT_IS_APPEAL_BETWEEN', 0);
            INSERT INTO RequirementArguments VALUES ('plot', 'MinimumAppeal', '4');
        """)
        self.assertTrue(retirements.breathtaking_matches(db))
        for change in [
            "UPDATE RequirementArguments SET Value='3'",
            "UPDATE Requirements SET Inverse=1",
            "INSERT INTO RequirementArguments VALUES ('plot','MaximumAppeal','5')",
        ]:
            with self.subTest(change=change):
                db.execute(change)
                self.assertFalse(retirements.breathtaking_matches(db))
                db.rollback()

    def test_the_removed_era_roll_and_culture_bomb_do_not_survive_a_merge(self):
        league = json.loads((overlay.OUT / "great_people.json").read_text())
        self.assertIsNone(league["euclid"]["boost_targets"]["eras"])
        self.assertEqual(league["euclid"]["effects"]["tech_boosts"], 1)
        self.assertIsNone(league["mimar_sinan"]["effects"]["industrial_zone_culture_bomb"])
        self.assertEqual(league["mimar_sinan"]["charges"], 2)

    @unittest.skipUnless(os.environ.get("CIVVIS_CPL_DATABASE"), "requires a local gameplay cache")
    def test_the_seven_activations_match_the_accepted_game(self):
        ours = overlay.Ours()
        people = ours.file("great_people")
        count = retirements.project(Path(os.environ["CIVVIS_CPL_DATABASE"]), people)
        self.assertEqual(count, 7)
        patch = overlay.overlay_of(ours.shipped["great_people"], people)
        self.assertEqual(patch.keys(), retirements.ACTIVATIONS.keys())
        league = json.loads((overlay.OUT / "great_people.json").read_text())
        for name, fields in patch.items():
            for field, value in fields.items():
                self.assertEqual(league[name][field], value, (name, field))


if __name__ == "__main__":
    unittest.main()
