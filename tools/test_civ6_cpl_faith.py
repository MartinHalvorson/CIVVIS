"""Private religion screen readbacks, including same-art and missing-frame cases."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_conduct  # noqa: E402

BUDDHISM = "1=RELIGION_BUDDHISM@22:0:ac"
CUSTOM = "6=RELIGION_CUSTOM_1@0:0:ac"


class FaithTests(unittest.TestCase):
    def setUp(self):
        self.review = cpl_conduct.Review(Path("."))
        self.data = self.review.devotion
        self.data.founded = {(1, "RELIGION_BUDDHISM"): 2, (6, "RELIGION_CUSTOM_1"): 3}

    def observe(self, turn, religions, states="........"):
        self.data.read(f"CPLFAITH {turn} {states} {religions}".split(), self.review)

    def check(self):
        self.data.check(self.review, 4, {"religion_icons": "1"})

    def test_different_coordinates_on_one_sheet_are_different_icons(self):
        self.observe(2, "-", ".y..g...")
        self.observe(3, BUDDHISM)
        self.observe(4, BUDDHISM + "," + CUSTOM)
        self.check()
        self.assertTrue(self.data.checked)
        self.assertEqual(self.review.counts["religion_icons"], 2)
        self.assertFalse(self.review.incomplete or self.review.flags)

    def test_same_tile_and_two_turns_of_eligibility_are_separate_reviews(self):
        self.observe(2, "-", "y.......")
        self.observe(3, BUDDHISM, "y.......")
        self.observe(4, BUDDHISM + "," + CUSTOM.replace("@0:", "@22:"))
        self.check()
        self.assertIn("turn 3 check delayed pantheon for seat 0", self.review.flags)
        self.assertIn("seats 1 and 6 share a religion icon", self.review.flags)

    def test_changing_art_and_disappearing_or_unexpected_founders_are_held(self):
        self.observe(2, "-")
        self.observe(3, BUDDHISM)
        self.observe(4, BUDDHISM.replace("ac", "bb") + "," + CUSTOM.replace("6=", "2="))
        self.check()
        self.assertFalse(self.data.checked)
        self.assertTrue({"religion icon changed", "unobserved religion", "religion founder missing",
                         "religion founder differs from log"} <= self.review.incomplete)

    def test_new_games_need_continuous_complete_evidence(self):
        self.observe(2, "-", "x.......")
        self.observe(3, BUDDHISM)
        self.observe(4, BUDDHISM + "," + CUSTOM)
        self.check()
        self.assertIn("pantheon eligibility", self.review.incomplete)
        del self.data.snapshots[2]
        self.check()
        self.assertIn("religion coverage", self.review.incomplete)

    def test_bad_records_cannot_hide_a_duplicate(self):
        self.observe(2, "-")
        self.observe(2, "-")
        self.observe(3, BUDDHISM + "," + BUDDHISM)
        self.observe(4, "unknown")
        self.check()
        self.assertTrue({"religion icon", "religion snapshot", "repeated religion founder",
                         "religion coverage"} <= self.review.incomplete)

    def test_legacy_archive_does_not_claim_it_compared_textures(self):
        self.data.check(self.review, 4, {})
        self.assertFalse(self.data.checked)
        self.assertFalse(self.review.incomplete)


if __name__ == "__main__":
    unittest.main()
