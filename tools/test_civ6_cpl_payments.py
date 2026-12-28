"""Corroborate private treasury readings with actual deals and the living seats."""

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_conduct as conduct  # noqa: E402

TEAM = "1:2:4:2:4"
FUND = "0:1:3:3:4"


class PaymentTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name)
        self.capitals = {i: f"CIVILIZATION_MINOR_{i}" for i in range(12)}
        self.lines, self.deals = [], []
        self.fund(TEAM)
        self.fund(FUND)
        self.record(2)
        self.record(3, TEAM, "-1.25")
        self.record(4, TEAM + "," + FUND, "0")
        self.record(5, TEAM + "," + FUND)

    def fund(self, item):
        a, b, amount, turn, term = item.split(":")
        self.deals.extend((f"Turn {turn}, Enacting Deal id 1029 for player {a} and {b}",
                           f", Enacting Deal Item ID 2, from player {a}, to player {b}, type Gold, "
                           f"subType 0 (), value type YIELD_GOLD, amount {amount}, duration {term}"))

    def record(self, turn, active="-", income="1", gone=None):
        funds = ["1", income] + ["1"] * 6
        if gone is not None:
            funds[gone] = "x"
        court = ",".join(f"CIVILIZATION_TEST:{i}=" + ("gone" if i == gone else "none") for i in range(8))
        count = 8 - (gone is not None)
        held = ",".join(f"{minor}={idx + 8}" for idx, minor in self.capitals.items())
        lead = ",".join(f"{minor}=none" for minor in self.capitals.values())
        self.lines.extend((f"CPLHOLD {turn} {held}", f"CPLLEAD {turn} 4 {lead}", f"CPLCOURT {turn} 2 0 {court}",
                           f"CPLFUNDS {turn} {count} {count}", f"CPLPAY {turn} {','.join(funds)} {active}"))
        if income.startswith("-"):
            self.lines.append(f"CPLNET {turn} 1 outgoing")

    def check(self, mutate=None, last=5):
        lines = "\n".join(self.lines)
        if mutate:
            self.assertIn(mutate[0], lines)
            lines = lines.replace(*mutate, 1)
        (self.folder / "Automation.log").write_text(lines + "\n")
        (self.folder / "DiplomacyDeals.log").write_text("\n".join(self.deals) + "\n")
        review = conduct.Review(self.folder)
        review.trades()
        review.witnesses(last, self.capitals)
        records = review.payments.check(review, last, {"payments": "v1"}, conduct.LOBBY)
        return review, records

    def test_recovery_after_a_new_deal_does_not_clear_the_flag(self):
        review, records = self.check()
        self.assertFalse(review.incomplete)
        self.assertEqual(review.counts["active_gold_items"], 5)
        self.assertEqual(review.flags, ["turn 3 seat 1 negative income with outgoing gold per turn"])
        self.assertEqual(records, [dict(first=3, last=3, seat=1, minimum=-1.25,
                                        following="nonnegative", new_incoming=3)])

    def test_both_directions_on_one_account_and_a_sustained_deficit(self):
        self.lines.append("CPLNET 4 1 incoming\nCPLNET 4 1 outgoing")
        review, records = self.check(("CPLPAY 4 1,0,", "CPLPAY 4 1,-2,"))
        self.assertFalse(review.incomplete)
        self.assertEqual(len(review.flags), 3)
        self.assertEqual(records, [dict(first=3, last=4, seat=1, minimum=-2,
                                        following="nonnegative", new_incoming=0)])

    def test_an_opponent_can_pay_while_negative_and_a_term_can_end(self):
        self.record(6, FUND)
        review, records = self.check(("CPLPAY 6 1,", "CPLPAY 6 -2,"), last=6)
        self.assertFalse(review.incomplete)
        self.assertEqual(len(records), 1)

    def test_a_fallen_teammate_needs_review_once_even_on_positive_income(self):
        self.lines = []
        self.record(2)
        self.record(3, TEAM)
        self.record(4, gone=1)
        self.record(5, gone=1)
        review, records = self.check()
        self.assertFalse(review.incomplete)
        self.assertFalse(records)
        self.assertEqual(review.flags, ["turn 4 check prior gold from fallen teammate 1 to seat 2"])

    def test_gaps_invalid_terms_disagreements_and_duplicate_items_are_incomplete(self):
        for old, new in [
                ("CPLPAY 4", "CPLPAY 3"), ("CPLPAY 4", "MISSING"),
                ("CPLFUNDS 4 8 8", "CPLFUNDS 4 7 7"), ("CPLPAY 3 1,", "CPLPAY 3 x,"),
                ("CPLPAY 2 1,", "CPLPAY 2 nan,"), ("CPLNET 3 1 outgoing", "CPLNET 3 1 incoming"),
                ("CPLNET 3 1 outgoing", ""), (TEAM, TEAM + "," + TEAM), (TEAM, "-"),
                (TEAM, "1:1:4:2:4"), (TEAM, "1:2:5:2:4"), (TEAM, "1:2:4:4:5"),
                (TEAM, "1:2:4:2:1"), (TEAM, "1:2:-1:2:4"), (TEAM, "8:2:4:2:4")]:
            with self.subTest(new=new):
                self.assertTrue(self.check((old, new))[0].incomplete)

    def test_missing_signature_cannot_downgrade_new_records(self):
        review, _ = self.check()
        self.assertIsNone(review.payments.check(review, 5, {}, conduct.LOBBY))
        self.assertIn("gold payment coverage", review.incomplete)
        self.deals = self.deals[:2]
        self.assertIn("unmatched recurring gold", self.check()[0].incomplete)


if __name__ == "__main__":
    unittest.main()
