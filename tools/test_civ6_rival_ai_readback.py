#!/usr/bin/env python3
"""What the rival AI mod chose, from inside the game, in every run summary.

Operator 2026-12-06: "please get real strategy working correctly so we can
playtest this." The seat's `rival_mods` proves the game loaded Real Strategy;
the `turn` record's `rival_ai` (CivvisRivalAi, every 5th turn) proves its
script was choosing a strategy for each major, and `rival_ai_summary` says
when it stopped.
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_play  # noqa: E402


def turn(n, reading, seat=0):
    return {"kind": "turn", "turn": n, "local_player": seat, "rival_ai": reading}


class RivalAiReadingTest(unittest.TestCase):
    def test_a_stock_game_has_no_reading(self) -> None:
        record = {}
        for n in (5, 10, 15):
            civ6_play.rival_ai_reading(record, {"kind": "turn", "turn": n, "score": 3})
        self.assertIsNone(civ6_play.rival_ai_summary(record))
        self.assertIsNone(civ6_play.rival_ai_summary(None))

    def test_changes_of_strategy_are_kept_once_each(self) -> None:
        record = {}
        civ6_play.rival_ai_reading(record, turn(5, {"1": {"strategy": "NONE", "refreshed": -1}}))
        civ6_play.rival_ai_reading(record, turn(10, {"1": {"strategy": "SCIENCE", "refreshed": 7}}))
        civ6_play.rival_ai_reading(record, turn(15, {"1": {"strategy": "SCIENCE", "refreshed": 13}}))
        civ6_play.rival_ai_reading(record, turn(20, {"1": {"strategy": "CONQUEST", "refreshed": 19}}))
        one = record["players"]["1"]
        self.assertEqual(one["strategies"], [[5, "NONE"], [10, "SCIENCE"], [20, "CONQUEST"]])
        self.assertEqual(one["refreshed"], 19)
        summary = civ6_play.rival_ai_summary(record)
        self.assertTrue(summary["thinking"])
        self.assertEqual((summary["readings"], summary["turn"], summary["stale"]), (4, 20, []))

    def test_each_failed_order_is_kept_once(self) -> None:
        record = {}
        for n, why in ((70, None), (75, "74: could not go to war"), (80, "74: could not go to war"), (85, "82: x")):
            civ6_play.rival_ai_reading(record, turn(n, {"1": {"strategy": "MOON/-", "refreshed": n, "fault": why}}))
        self.assertEqual(record["players"]["1"]["faults"], ["74: could not go to war", "82: x"])

    def test_a_major_never_choosing_or_left_stale_is_named(self) -> None:
        record = {}
        civ6_play.rival_ai_reading(record, turn(100, {
            "0": {"strategy": "NONE", "refreshed": -1},          # our seat: not judged
            "1": {"strategy": "CULTURE", "refreshed": 98},
            "2": {"strategy": "NONE", "refreshed": 99},          # never chose
            "3": {"strategy": "SCIENCE", "refreshed": 100 - civ6_play.RIVAL_AI_STALE_TURNS - 1},
            "4": {"strategy": "SCIENCE"},                         # no refresh turn
        }))
        summary = civ6_play.rival_ai_summary(record)
        self.assertEqual(summary["stale"], ["2", "3", "4"])
        self.assertFalse(summary["thinking"])

    def test_wrong_types_never_make_a_reading(self) -> None:
        record = {}
        civ6_play.rival_ai_reading(record, {"kind": "turn", "turn": True, "rival_ai": {}})
        civ6_play.rival_ai_reading(record, {"kind": "turn", "turn": 5, "rival_ai": []})
        self.assertEqual(record, {})
        civ6_play.rival_ai_reading(record, turn(5, {"1": "SCIENCE", "2": {"strategy": 3, "refreshed": True}}))
        self.assertEqual(record["players"], {"2": {"strategies": []}})


if __name__ == "__main__":
    unittest.main()
