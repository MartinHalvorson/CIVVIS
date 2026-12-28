"""Private competition evidence. Never infer missing events from a final score."""

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_conduct as conduct  # noqa: E402


class ReviewTests(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.path = Path(scratch.name)
        self.minors = ["ANTIOCH", "JAKARTA", "HATTUSA"] + [f"OTHER_{i}" for i in range(9)]
        self.observed = {f"team.{i}": str(team) for i, team in enumerate(conduct.LOBBY)}
        self.observed["minors"] = ",".join(f"CIVILIZATION_{name}@{idx}:9" for idx, name in enumerate(self.minors))
        self.game = {"observed": self.observed, "last_turn": 5}
        self.write("match.json", json.dumps(self.game))
        self.write("Game_Emergencies.csv", "Game Turn, Emergency Type, Action, Player\n"
                   "2, EMERGENCY_WORLDS_FAIR, STARTED, N/A\n")
        self.write("City_BuildQueue.csv", "Game Turn, City, Production Added\n")
        self.write("Cultural_Identity.csv", "Turn, EventType, CityName, Owner\n")
        self.write("Game_Religion.csv", "Game Turn, Player, Action, Belief\n"
                   "5, 3, Found Religion, RELIGION_A\n5, 0, Found Pantheon, BELIEF_A\n")
        self.write("DiplomacyDeals.log", "Turn 5, Enacting Deal id 3 for player 1 and 0\n"
                   ", Enacting Deal Item ID 2, from player 1, to player 0, type Gold, duration 30\n")
        self.write("Governors.csv", "Turn, EventType, GovernorName, Owner, City\n")
        self.write("Game_TradeManager.csv", "Turn, Event, Origin City, Destination City\n")
        self.observe({})

    def observe(self, changes):
        lines = []
        for turn in range(2, 6):
            values = [f"CIVILIZATION_{name}={changes.get((turn, i), i + 8)}" for i, name in enumerate(self.minors)]
            lines += [f"CPLHOLD {turn} " + ",".join(values), f"CPLFUNDS {turn} 8 8"]
        self.write("Automation.log", "\n".join(lines) + "\n")

    def write(self, name, text):
        (self.path / name).write_text(text)

    def add(self, name, text):
        with (self.path / name).open("a") as file:
            file.write(text + "\n")

    def report(self):
        return conduct.Review(self.path).run()

    def test_rechecking_an_archived_game_preserves_the_restrictions(self):
        self.game["requested"] = {"ImmediateGold": True}
        self.write("match.json", json.dumps(self.game))
        self.assertIn("recurring gold exchanged under the immediate-only policy", self.report()["review"])
        self.assertIn("invalid turn archive", self.report()["incomplete"])
        self.assertEqual(conduct.summarize(self.path, self.game)["review"], self.report()["review"])
        self.game["requested"]["ImmediateGold"] = False
        self.write("match.json", json.dumps(self.game))
        self.assertEqual(self.report()["review"], [])
        self.assertIn("invalid turn archive", self.report()["incomplete"])

    def test_clean_observations_coexist_with_scored_congress_and_lawful_gold(self):
        result = self.report()
        self.assertEqual(result["counts"], {"beliefs": 1, "competitions": 1, "deal_items": 1,
                                             "gold_per_turn_items": 1, "religions": 1,
                                             "treasury_checks": 32, "city_state_snapshots": 4})
        self.assertEqual(result["review"], [])
        self.assertEqual(result["incomplete"], [])

    def test_active_emergency_and_negative_gold_are_separate_reviews(self):
        self.add("Game_Emergencies.csv", "3, EMERGENCY_CAPTURE_CITY_STATE, STARTED, N/A")
        self.add("Game_Emergencies.csv", "4, EMERGENCY_CAPTURE_CITY_STATE, SCORING, 3")
        self.add("Automation.log", "CPLNET 5 3 incoming")
        self.add("Automation.log", "CPLNET 5 1 outgoing")
        self.assertEqual(len(self.report()["review"]), 3)

    def test_same_team_belief_duplicate_founding_and_duplicate_religion(self):
        self.add("Game_Religion.csv", "5, 1, Found Pantheon, BELIEF_A")
        self.assertFalse(self.report()["review"])
        self.add("Game_Religion.csv", "5, 3, Found Pantheon, BELIEF_A")
        self.add("Game_Religion.csv", "5, 3, Found Pantheon, BELIEF_B")
        self.add("Game_Religion.csv", "5, 1, Found Religion, RELIGION_A")
        self.assertEqual(len(self.report()["review"]), 3)

    def captures(self):
        self.add("Cultural_Identity.csv", "2, City Captured, LOC_CITY_NAME_ANTIOCH, 5")
        self.add("Cultural_Identity.csv", "4, City Captured, LOC_CITY_NAME_BANDAR_BRUNEI, 5")

    def test_following_turn_after_one_kept_and_one_gone(self):
        self.captures()
        self.observe({(3, 0): 5, (5, 1): "empty"})
        report = self.report()
        self.assertEqual([item["status"] for item in report["captures"]], ["held", "gone"])
        self.assertFalse(report["review"])

    def test_no_production_does_not_prove_razing(self):
        self.captures()
        self.write("Automation.log", "")
        report = self.report()
        self.assertEqual(len(report["review"]), 2)
        self.assertIn("missing city-state snapshots", report["incomplete"])
        self.assertIn("missing gold checks", report["incomplete"])
        self.add("City_BuildQueue.csv", "3, LOC_CITY_NAME_ANTIOCH, 3")
        self.add("City_BuildQueue.csv", "5, LOC_CITY_NAME_BANDAR_BRUNEI, 3")
        self.assertIn("kept both", self.report()["review"][0])

    def test_second_retention_after_loss_is_flagged_but_next_turn_enemy_capture_exempt(self):
        self.add("Cultural_Identity.csv", "2, City Captured, LOC_CITY_NAME_ANTIOCH, 5")
        self.add("Cultural_Identity.csv", "3, City Captured, LOC_CITY_NAME_ANTIOCH, 2")
        self.add("Cultural_Identity.csv", "4, City Captured, LOC_CITY_NAME_HATTUSA, 5")
        self.observe({(3, 0): 5, (4, 0): 2, (5, 2): 5})
        report = self.report()
        self.assertEqual(report["counts"]["former_city_states_taken_from_opponents"], 1)
        self.assertIn("kept both", report["review"][0])

    def test_same_turn_taken_from_opponent_is_counted_and_other_transfers_are_separate(self):
        self.add("Cultural_Identity.csv", "2, City Captured, LOC_CITY_NAME_ANTIOCH, 5")
        self.add("Cultural_Identity.csv", "2, City Captured, LOC_CITY_NAME_ANTIOCH, 2")
        self.add("Cultural_Identity.csv", "4, City Flipped, LOC_CITY_NAME_HATTUSA, 5")
        report = self.report()
        self.assertEqual(len(report["captures"]), 2)
        self.assertEqual(report["counts"]["other_city_state_transfers"], 1)

    def test_bad_coverage_and_unrecognized_actions_stay_incomplete(self):
        self.add("Automation.log", "CPLFUNDS 3 8 8\nCPLNET 3 4 unknown\nCPLHOLD 4 bad\nCPLFUNDS 5 7 8")
        self.add("Game_Emergencies.csv", "3, EMERGENCY_NEW, STARTED, 1")
        self.add("Game_Religion.csv", "4, unknown, Found Pantheon, A")
        self.add("DiplomacyDeals.log", "Turn 3 Enacting Deal")
        (self.path / "City_BuildQueue.csv").unlink()
        self.assertGreaterEqual(len(self.report()["incomplete"]), 7)

    def test_city_trade_and_relic_cutoff(self):
        for turn in (19, 20):
            self.add("DiplomacyDeals.log", f"Turn {turn}, Enacting Deal id 4 for player 2 and 5")
            for kind in ("Great Work", "Cities"):
                self.add("DiplomacyDeals.log", f", Enacting Deal Item ID 3, from player 2, to player 5, type {kind}, x")
        self.assertEqual(len(self.report()["review"]), 3)

    def test_capture_terms_and_spies_can_have_localized_names(self):
        self.add("DiplomacyDeals.log", "Turn 109, Enacting Deal id 1148 for player 4 and 6")
        for kind, value in (("Peace", ""), ("LOC_CITY_NAME_SHEN_DU Ceded", "CITY"),
                            ("LOC_TEST", "CAPTIVE"), ("UNIT_SPY", ""), ("Gold", "YIELD_GOLD")):
            self.add("DiplomacyDeals.log", ", Enacting Deal Item ID 4, from player 4, to player 6, "
                     f"type {kind}, subType 1 (), value type {value}, amount 0, duration 0")
        flags = self.report()["review"]
        self.assertEqual(flags, ["turn 109 check city cession between seats 4 and 6",
                                 "turn 109 spy transfer between seats 4 and 6"])

    def test_second_religion_by_same_seat_and_removed_icons_require_review(self):
        self.add("Game_Religion.csv", "4, 1, Found Religion, RELIGION_A")
        self.add("Game_Religion.csv", "5, 1, Found Religion, RELIGION_B")
        self.observed["religion_icons"] = "1"
        self.write("match.json", json.dumps(self.game))
        report = self.report()
        self.assertIn("religion coverage", report["incomplete"])
        self.assertIn("religion icons", report["unverified"])
        self.assertIn("turn 5 seat 1 founded a second religion", report["review"])

    def test_wrong_lobby_blocks_audit(self):
        self.observed["team.1"] = "0"
        self.assertTrue(conduct.summarize(self.path, self.game)["incomplete"])

    def test_capital_housing_uses_turn_two_and_civilization(self):
        values = {"start.3": "12,8", "water.3": "false", "leader.3": "LEADER_JOHN_CURTIN"}
        self.assertTrue(conduct.full_housing(values, 3, "CPLHOME 2 3 12,8 6 7"))
        for line in ("CPLHOME 2 3 12,8 3 5", "CPLHOME 4 3 12,8 6 7", "CPLHOME 2 3 13,8 6 7"):
            self.assertFalse(conduct.full_housing(values, 3, line))
        for leader in ("LEADER_LADY_SIX_SKY", "LEADER_LL_TEKINICH_II"):
            values["leader.3"] = leader
            self.assertTrue(conduct.full_housing(values, 3, "CPLHOME 2 3 12,8 2 4"))
            self.assertFalse(conduct.full_housing(values, 3, "CPLHOME 2 3 12,8 2 3"))


if __name__ == "__main__":
    unittest.main()
