"""Cross-check individual private incidents without changing any conduct decision."""

from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_cpl_diplomacy as d  # noqa: E402

PEACE = "turn 99 check city cession between seats 4 and 6"
CAPTIVE = "turn 174 spy transfer between seats 3 and 7"
RESET = ("turn 110 check trader reset for LOC_CITY_NAME_GOTHS to LOC_CITY_NAME_ZANZIBAR "
         "started on turn 110 (Route Ended (War Declared))")


class Evidence(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name)
        self.review = d.cpl_conduct.Review(self.path)
        for name, header in [("Cultural_Identity.csv", d.IDENTITY), ("DiplomacySummary.csv", d.SUMMARY),
                             ("DiplomacyManager.csv", d.MANAGER)]:
            self.add(name, ", ".join(header))

    def add(self, name, text):
        with (self.path / name).open("a", encoding="utf-8") as out:
            print(text, file=out)

    def item(self, number, a, b, kind, value, amount=0, duration=0):
        self.add("DiplomacyDeals.log", f", Enacting Deal Item ID {number}, from player {a}, to player {b}, "
                 f"type {kind}, subType 1 (), value type {value}, amount {amount}, duration {duration}")

    def check(self, flag):
        self.review.trades()
        self.assertIn(flag, self.review.flags)
        before = list(self.review.flags)
        found = d.evidence(self.review, [flag])
        self.assertEqual(before, self.review.flags)
        self.assertEqual(found[0]["flag"], flag)
        return found[0]

    def test_matching_capture_never_resolves_a_cession(self):
        self.add("Cultural_Identity.csv", "91, City Captured, LOC_CITY_NAME_GOTHS, 6")
        self.add("DiplomacyDeals.log", "Turn 99, Enacting Deal id 1124 for player 4 and 6")
        self.item(2, 4, 6, "Peace", "", duration=8)
        self.item(3, 6, 4, "Peace", "", duration=8)
        self.item(4, 4, 6, "LOC_CITY_NAME_GOTHS Ceded", "CITY")
        deal, = self.check(PEACE)["deals"]
        self.assertTrue(deal["bilateral_peace"])
        self.assertTrue(deal["recipient_previously_captured"])
        self.assertEqual(deal["prior_capture"], {"seat": 6, "turn": 91})
        self.add("Cultural_Identity.csv", "95, City Transferred, LOC_CITY_NAME_GOTHS, 2")
        self.add("Cultural_Identity.csv", "99, City Transferred, LOC_CITY_NAME_GOTHS, 6")
        deal, = self.check(PEACE)["deals"]
        self.assertFalse(deal["recipient_previously_captured"])
        self.assertEqual(len(deal["same_turn_city_events"]), 1)

    def test_only_enacted_items_and_matching_full_proposal_count(self):
        self.add("DiplomacyDeals.log", "Turn 174, Enacting Deal id 1411 for player 3 and 7")
        self.item(2, 7, 3, "RESOURCE_OIL", "RESOURCE_OIL", amount=10)
        self.item(3, 3, 7, "Captive", "LOC_SPY_NAME")
        self.add("DiplomacyDeals.log", "Turn 174, Removing expired Deal Items from id 1411 for player 3 and 7")
        self.add("DiplomacySummary.csv", "174, 3, 7, Deal Proposed, 0 Captive for 0 turns from 3 to 7; ")
        self.add("DiplomacySummary.csv", "174, 7, 3, Deal Accepted, 10 RESOURCE_OIL for 0 turns from 7 to 3; "
                 "0 Captive for 0 turns from 3 to 7; ")
        self.add("DiplomacyDeals.log", "Turn 174, Enacting Deal id 1412 for player 3 and 7")
        self.item(2, 3, 7, "LOC_SPY_NAME", "CAPTIVE")
        first, second = self.check(CAPTIVE)["deals"]
        self.assertEqual(first["deal"], 1411)
        self.assertEqual(first["corroborated"], ["Deal Accepted"])
        self.assertEqual([x["amount"] for x in first["items"]], [10, 0])
        self.assertEqual(second["deal"], 1412)
        # A localized item in a different bundle cannot corroborate the proposal.
        self.assertEqual(second["corroborated"], [])
        self.assertFalse(self.review.incomplete)

    def test_ambiguous_or_incomplete_bundles_are_marked(self):
        self.add("DiplomacyDeals.log", "Turn 174, Enacting Deal id 1411 for player 3 and 7")
        self.item(3, 3, 7, "Captive", "")
        self.item(3, 3, 7, "Gold", "YIELD_GOLD", amount=43)
        self.item(4, 7, 1, "Gold", "YIELD_GOLD", amount=10)
        deal, = self.check(CAPTIVE)["deals"]
        self.assertEqual(len(deal["items"]), 1)
        self.assertIn("DiplomacyDeals.log", self.review.incomplete)
        self.assertEqual(d.evidence(self.review, [PEACE])[0]["deals"], [])
        self.assertIn("unmatched deal flag", self.review.incomplete)

    def test_route_war_records_separate_team_actions_and_city_state_cascades(self):
        self.review.holds = {t: {"CIVILIZATION_ZANZIBAR": "16"} for t in (110, 111)}
        self.add("DiplomacyManager.csv", "110, 5, 7, ?, SET_WAR_STATE")
        self.add("Cultural_Identity.csv", "91, City Captured, LOC_CITY_NAME_GOTHS, 6")
        for _ in range(2):
            self.add("DiplomacySummary.csv", "110, 16, 6, At War, Suzerain War")
        self.add("DiplomacySummary.csv", "110, 12, 4, At War, Suzerain War")
        result, = d.evidence(self.review, [RESET])
        self.assertEqual(result["turn_war_requests"], [("5", "7")])
        self.assertEqual(result["minor_war_records"], [("16", "6", "Suzerain War")])
        self.assertEqual(result["prior_origin_capture"], {"turn": 91, "seat": 6})
        self.review.holds[111]["CIVILIZATION_ZANZIBAR"] = "1"
        result, = d.evidence(self.review, [RESET])
        self.assertIsNone(result["destination_minor"])
        self.assertEqual(result["minor_war_records"], [])


if __name__ == "__main__":
    unittest.main()
