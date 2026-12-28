"""The rare reward must survive projection even when new meteors are disabled."""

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


class Meteor(unittest.TestCase):
    def test_ordinary_villages_have_no_meteor_rewards(self):
        gifts = json.loads((bbg.OUT / "goody_huts.json").read_text())
        self.assertEqual(gifts["meteor_goodies"], {
            "meteor_grant_goodies": {"min_turn": 30, "weight": 99},
            "meteor_grant_two_tech_boosts": {"reward": {"tech_boosts": 2}, "weight": 1},
        })
        self.assertFalse(any(name.startswith("meteor_") for category, entries in gifts.items()
                             if category != "meteor_goodies" for name in entries))

    @unittest.skipUnless(DATABASE, "requires the private Premier gameplay database")
    def test_new_frequencies_or_changed_reward_gates_require_review(self):
        with closing(sqlite3.connect(Path(DATABASE).resolve().as_uri() + "?mode=ro", uri=True)) as source, \
                closing(sqlite3.connect(":memory:")) as db:
            source.backup(db)
            self.assertTrue(bbg.meteor_rewards_match(db))
            for change in (
                "UPDATE GoodyHutSubTypes SET MinOneCity=1 WHERE GoodyHut='METEOR_GOODIES'",
                "DELETE FROM GoodyHutSubTypes WHERE SubTypeGoodyHut='METEOR_GRANT_TWO_TECH_BOOSTS'",
                "UPDATE ModifierArguments SET Value='1' WHERE ModifierId='GOODY_SCIENCE_GRANT_TWO_TECH_BOOSTS'",
                "UPDATE ModifierArguments SET Value='0' WHERE ModifierId='GOODY_METEOR_UNIT_REFUND_COST'",
                "UPDATE RandomEvent_Frequencies SET OccurrencesPerGame=1 WHERE RandomEventType='RANDOM_EVENT_METEOR_SHOWER'",
            ):
                with self.subTest(change=change):
                    self.assertGreater(db.execute(change).rowcount, 0)
                    self.assertFalse(bbg.meteor_rewards_match(db))
                    db.rollback()
