"""The rules that give a live game up, together: which are on, and what a game's events call.

Each rule's own reading is tested in `test_civ6_play_*.py`. These tests play
events through `GiveUpRules`, as `civ6_play` does.
"""

from __future__ import annotations

import argparse
import contextlib
import io
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_give_up  # noqa: E402
import civ6_play  # noqa: E402
from civ6_give_up import GiveUpRules  # noqa: E402

NO_POLICY = Path("/nonexistent/policy")


def turn_record(turn: int, ours: float, best: float, **extra) -> dict:
    return {"kind": "turn", "ctx": "agent", "turn": turn, "local_player": 0,
            "major_production": {"0": ours, "1": best, "2": best / 2}, **extra}


def state_record(turn: int, cities: int = 6, **extra) -> dict:
    held = [{"id": index, "name": f"City {index}", "original_owner": 0,
             "capital": index == 0, "original_capital": index == 0} for index in range(cities)]
    return {"kind": "state", "ctx": "agent", "turn": turn, "cities": held, **extra}


def play(rules: GiveUpRules, events: list[dict], state: dict | None = None):
    """The verdict on the first event that calls the game, the run's state and what was said."""
    state = {} if state is None else state
    said = io.StringIO()
    with contextlib.redirect_stdout(said):
        for event in events:
            verdict = rules.verdict(state, event)
            if verdict is not None:
                return verdict, state, said.getvalue()
    return None, state, said.getvalue()


class NothingAskedForNothingGivenUp(unittest.TestCase):
    #: A game every rule would call: far behind on every count, cities falling.
    HOPELESS = [event for turn in range(150, 160) for event in (
        turn_record(turn, 1, 500, score=10, rival_best=900),
        state_record(turn, 6 if turn < 152 else 1, techs=["TECH_POTTERY"], dvp=0,
                     public_stats={"city_count": 1}, founded_religions=[],
                     great_person_exhausted=["GREAT_PERSON_CLASS_PROPHET"], prophet_pending=False,
                     rivals=[{"civ": "CIVILIZATION_ROME", "techs": 60,
                              "public_stats": {"city_count": 20}}]))]

    def test_every_rule_is_off_by_default(self):
        self.assertEqual(play(GiveUpRules(), self.HOPELESS), (None, {}, ""))
        self.assertEqual(GiveUpRules().announcements(), [])

    def test_no_flag_and_no_policy_file_is_every_rule_off(self):
        for victory in ("science", "domination", "religious", "culture", None):
            rules = GiveUpRules.for_run(argparse.Namespace(civvis_victory=victory), NO_POLICY)
            self.assertEqual(rules, GiveUpRules(), victory)

    def test_a_score_gap_gives_up_nothing_whatever_an_old_launcher_asks(self):
        rules = GiveUpRules.for_run(argparse.Namespace(restart_below_leader_ratio=0.6), NO_POLICY)
        self.assertIsNone(play(rules, self.HOPELESS)[0])


class WhatIsAskedFor(unittest.TestCase):
    #: Each rule by its policy line, the seat it is for, and the field it sets.
    RULES = (
        ("CIVVIS_RESTART_BELOW_PRODUCTION_RANK=2", None, "production_rank", 2),
        ("CIVVIS_RESTART_BELOW_LEADER_PRODUCTION=1/4", None, "production_share", 0.25),
        ("CIVVIS_RESTART_ON_EARLY_CITY_LOST=3", None, "early_cities", 3),
        ("CIVVIS_RESTART_ON_CITY_COLLAPSE=3", None, "city_collapse", 3),
        ("CIVVIS_RESTART_CITY_DEFICIT=8", None, "city_deficit", 8),
        ("CIVVIS_RESTART_ON_RELIGION_LOST=1", "religious", "religion_lost", True),
        ("CIVVIS_RESTART_DOMINATION_NO_CAPITAL_FROM_TURN=100", "domination",
         "no_capital_from", 100),
        ("CIVVIS_RESTART_SCIENCE_BEHIND_TECHS=0.7", "science", "science_behind", 0.7),
    )

    def policy(self, text: str) -> Path:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        path = Path(folder.name) / "policy"
        path.write_text(text)
        return path

    def test_each_line_turns_on_one_rule_and_the_start_says_so(self):
        for line, seat, field, value in self.RULES:
            with self.subTest(line):
                rules = GiveUpRules.for_run(argparse.Namespace(civvis_victory=seat),
                                            self.policy(line + "\n"))
                self.assertEqual(rules, GiveUpRules(**{field: value}))
                self.assertEqual(len(rules.announcements()), 1)
                self.assertIn("is retired", rules.announcements()[0])

    def test_a_lane_rule_is_for_its_own_lane(self):
        for line, seat, _, _ in self.RULES:
            if seat is None:
                continue
            for other in {"science", "domination", "religious", "culture"} - {seat}:
                rules = GiveUpRules.for_run(argparse.Namespace(civvis_victory=other),
                                            self.policy(line + "\n"))
                self.assertEqual(rules, GiveUpRules(), (line, other))

    def test_a_flag_wins_over_the_policy_file(self):
        path = self.policy("CIVVIS_RESTART_BELOW_PRODUCTION_RANK=2\n"
                           "CIVVIS_RESTART_ON_CITY_COLLAPSE=3\n"
                           "CIVVIS_RESTART_ON_RELIGION_LOST=1\n")
        rules = GiveUpRules.for_run(argparse.Namespace(
            restart_below_production_rank=0, restart_on_city_collapse=5,
            restart_on_religion_lost=0, restart_below_leader_production="1/3",
            civvis_victory="religious"), path)
        self.assertEqual(rules, GiveUpRules(city_collapse=5, production_share=1 / 3))

    def test_the_game_is_played_under_the_policy_the_start_announced(self):
        path = self.policy("CIVVIS_RESTART_ON_CITY_COLLAPSE=3\n")
        said = io.StringIO()
        with mock.patch.dict(os.environ, {"CIVVIS_VERIFICATION_POLICY": str(path)}), \
                mock.patch.multiple(civ6_play, hold_macos_awake=mock.DEFAULT,
                                    wait_for_unlocked_session=mock.DEFAULT,
                                    _uninstall_owned_mod=mock.DEFAULT,
                                    _play=mock.DEFAULT) as played, \
                mock.patch.object(civ6_play.vision, "available", return_value=True), \
                mock.patch.object(civ6_play.launcher, "launch_blocker", return_value=None), \
                mock.patch.object(civ6_play.launcher, "stop"), \
                mock.patch.object(civ6_play.gamelock, "acquire", return_value=True), \
                mock.patch.object(civ6_play.gamelock, "release"), \
                contextlib.redirect_stdout(said):
            civ6_play.play(argparse.Namespace(tag="civvis-test", lock_wait=0.0, victories_off=[]))
        rules = GiveUpRules(city_collapse=3)
        played["_play"].assert_called_once_with(mock.ANY, rules)
        self.assertIn(f"[policy] {rules.announcements()[0]}\n", said.getvalue())


class ProductionRank(unittest.TestCase):
    RULES = GiveUpRules(production_rank=1)

    def test_the_standing_is_read_once(self):
        behind_later = [turn_record(150, 90, 80), turn_record(151, 10, 80)]
        verdict, state, _ = play(self.RULES, behind_later)
        self.assertIsNone(verdict)
        self.assertEqual((state["production_rank"]["turn"], state["production_rank"]["rank"]),
                         (150, 1))

    def test_a_record_without_the_standing_is_noted_once_and_the_next_is_read(self):
        verdict, state, said = play(self.RULES, [
            turn_record(150, 10, 80, major_production=None),
            turn_record(151, 10, 80, major_production=None), turn_record(152, 10, 80)])
        self.assertEqual((verdict["rule"], verdict["turn"]), ("production_rank", 152))
        self.assertEqual(state["production_rank_unreadable"], 150)
        self.assertEqual(said.count("has no production standing"), 1)
        self.assertIn("[abandon] turn 152: not top 1 by Production (rank 3 of 3)", said)


class ProductionShare(unittest.TestCase):
    RULES = GiveUpRules(production_share=0.25)
    BELOW = [turn_record(turn, 10, 100) for turn in range(40, 80)]

    def test_the_third_turn_running_from_turn_50_gives_up(self):
        verdict, _, said = play(self.RULES, self.BELOW)
        self.assertEqual((verdict["turn"], verdict["turns_below"]), (52, 3))
        self.assertIn("10% of the leader's 100 (player 1), under 25% for 3 turns running", said)

    def test_both_counts_are_online_turns(self):
        slow = GiveUpRules(production_share=0.25, production_share_from=30,
                           speed="GAMESPEED_STANDARD")
        self.assertEqual(play(slow, self.BELOW)[0]["turn"], 65)

    def test_a_seat_leading_a_race_plays_on_until_the_lead_lapses(self):
        lead = {"race": "diplomatic", "turn": 50, "ours": 19, "best_rival": 11}
        verdict, state, said = play(self.RULES, self.BELOW[:15] * 2, {"race_lead": lead})
        self.assertIsNone(verdict)
        self.assertEqual(state["race_lead_spared"]["first_turn"], 52)
        self.assertIn("we lead the diplomatic race (19 against the best rival's 11)", said)
        state["race_lead"] = None
        self.assertEqual(play(self.RULES, [turn_record(55, 10, 100)], state)[0]["turn"], 55)

    def test_a_spared_turn_counts_once_however_many_records_it_has(self):
        lead = {"race": "science", "turn": 50, "ours": 13, "best_rival": 9}
        events = [turn_record(turn, 10, 100) for turn in range(50, 55) for _ in range(3)]
        _, state, said = play(self.RULES, events, {"race_lead": lead})
        self.assertEqual((state["race_lead_spared"]["turns"], said.count("not retiring")), (3, 3))


class CitiesAndReligion(unittest.TestCase):
    def test_a_lost_early_city_is_named(self):
        verdict, _, said = play(GiveUpRules(early_cities=2), [
            state_record(20, 3), state_record(21, 1), state_record(22, 1)])
        self.assertEqual((verdict["rule"], verdict["turn"]), ("early_city_lost", 22))
        self.assertIn("lost City 1 (one of our first 2 cities, held lost since turn 21)", said)

    def test_a_collapse_gives_the_game_up_on_its_third_turn(self):
        verdict, _, said = play(GiveUpRules(city_collapse=3), [
            state_record(turn, 6 if turn < 100 else 3) for turn in range(95, 110)])
        self.assertEqual((verdict["rule"], verdict["turn"]), ("city_collapse", 102))
        self.assertIn("3 cities held of a peak of 6 (3 lost, at or below half since turn 100)",
                      said)

    def test_a_lost_religion_waits_while_a_spreader_can_bring_it_back(self):
        def record(turn, followers, charges):
            return state_record(turn, founded_religion="RELIGION_BUDDHISM",
                                cities_following_religion=followers,
                                units=[{"kind": "UNIT_MISSIONARY", "spread_charges": charges}])
        rules = GiveUpRules(religion_lost=True, religion_lost_wait=6)
        verdict, state, said = play(rules, [
            record(60, 1, 2), *(record(turn, 0, 2) for turn in range(61, 65))])
        self.assertIsNone(verdict)
        self.assertEqual(said.count("[hold] turn 63"), 1)
        self.assertIn("the retire waits until turn 66", said)
        self.assertEqual(play(rules, [record(65, 0, 0)], state)[0]["rule"], "religion_lost")

    def test_only_arabia_may_still_get_a_prophet(self):
        closed = [state_record(turn, founded_religions=[], prophet_pending=False,
                               great_person_exhausted=["GREAT_PERSON_CLASS_PROPHET"])
                  for turn in range(80, 90)]
        for leader, turn in (("LEADER_TRAJAN", 82), ("LEADER_SALADIN", None),
                             ("LEADER_SALADIN_ALT", None), (None, 82)):
            rules = GiveUpRules.for_run(argparse.Namespace(
                leader=leader, civvis_victory="religious", restart_on_religion_lost=1), NO_POLICY)
            verdict = play(rules, closed)[0]
            self.assertEqual(verdict and verdict["turn"], turn, leader)


class SpeedAndOrder(unittest.TestCase):
    def test_the_no_capital_rule_scales_its_turn_and_spares_a_level_game(self):
        def records(techs):
            return [state_record(turn, techs=["TECH"] * techs, rivals=[{"techs": 50}])
                    for turn in range(195, 210)]
        rules = GiveUpRules(no_capital_from=100, no_capital_level_techs=0.85,
                            speed="GAMESPEED_STANDARD")
        self.assertEqual(play(rules, records(20))[0]["turn"], 202)
        self.assertIsNone(play(rules, records(45))[0])

    def test_a_science_seat_on_its_congress_road_plays_on(self):
        def records(dvp):
            return [state_record(turn, techs=["TECH"] * 20, rivals=[{"techs": 50}], dvp=dvp)
                    for turn in range(145, 160)]
        rules = GiveUpRules(science_behind=0.7, science_behind_spare_dvp=10)
        self.assertEqual(play(rules, records(4))[0]["turn"], 152)
        self.assertIsNone(play(rules, records(10))[0])

    def test_the_first_rule_that_holds_is_the_one_on_record(self):
        rivals = [{"civ": "CIVILIZATION_ROME", "public_stats": {"city_count": 20}}]
        events = [state_record(20, 2), state_record(21, 1), state_record(
            22, 1, rivals=rivals, public_stats={"city_count": 1})]
        verdict, _, said = play(GiveUpRules(early_cities=2, city_deficit=8), events)
        self.assertEqual(verdict["rule"], "early_city_lost")
        self.assertEqual(said.count("[abandon]"), 1)


class CarriedBetweenRecords(unittest.TestCase):
    def test_a_city_states_capital_is_not_a_rivals(self):
        """Taking Geneva is not the start of a Domination win, on any later record either."""
        ours = state_record(100, 1)["cities"]
        geneva = {"id": 9, "original_capital": True, "original_owner": 12}
        met = {"kind": "state", "ctx": "agent", "turn": 99, "cities": ours,
               "minors": [{"player": 12}]}
        events = [met] + [dict(met, turn=turn, cities=[*ours, geneva], minors=[])
                          for turn in (100, 101, 102)]
        self.assertEqual(play(GiveUpRules(no_capital_from=100), events)[0]["turn"], 102)
        self.assertIsNone(play(GiveUpRules(no_capital_from=100), events[1:])[0])

    def test_a_capital_that_may_be_ours_or_taken_neither_counts_nor_clears(self):
        def record(turn, *cities):
            return {"kind": "state", "ctx": "agent", "turn": turn, "cities": list(cities)}
        town = {"id": 5, "original_capital": False, "original_owner": 0}
        whose = {"id": 9, "original_capital": True, "original_owner": 3}
        verdict, _, _ = play(GiveUpRules(no_capital_from=100), [
            record(100, town), record(101, town), record(102, whose), record(103, town)])
        self.assertEqual((verdict["turn"], verdict["turns"]), (103, 3))

    def test_the_leader_of_a_tie_is_the_lowest_player(self):
        reading = civ6_give_up.production_share_reading(
            turn_record(60, 10, 0, major_production={"0": 10, "4": 90, "2": 90}), 0.25)
        self.assertEqual(reading["leader"], "2")


if __name__ == "__main__":
    unittest.main()
