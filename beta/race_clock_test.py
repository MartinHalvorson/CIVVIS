#!/usr/bin/env python3
"""How long a Deity game stays open (`race_clock.py`), on games made by hand,
and the games it is given off a ledger.

    python3 beta/race_clock_test.py
"""

from __future__ import annotations

import math
import unittest

import civs_page
import race_clock

SCIENCE, CULTURE, RELIGIOUS, SCORE = 1, 2, 4, 6


def clock(games: list[tuple]) -> dict | None:
    return race_clock.clock(games, 6, 250, SCORE)


class HowLongAGameStaysOpen(unittest.TestCase):
    #: 40 games a rival won by Science at turn 150, 20 of ours at 160, 20 of a
    #: rival's by Culture at 170, and 20 that ran to an end.
    GAMES = [(150, False, SCIENCE)] * 40 + [(160, True, RELIGIOUS)] * 20 + [(170, False, CULTURE)] * 20

    def at(self, told: dict, turn: int) -> tuple:
        place = turn - told["from"]
        return told["open"][place], [kind[place] for kind in told["lost"]]

    def test_a_game_of_ours_was_open_until_it_ended_and_then_drops_out(self):
        told = clock(self.GAMES + [(200, False, 0)] * 20)
        self.assertEqual((told["games"], told["beaten"], told["from"], len(told["open"])), (100, 60, 100, 151))
        self.assertEqual(self.at(told, 149), (100, [0] * 6))
        self.assertEqual(self.at(told, 150), (60, [40, 0, 0, 0, 0, 0]))
        self.assertEqual(self.at(told, 169), (60, [40, 0, 0, 0, 0, 0]))
        # Half of the 40 still played at turn 170, so half of the 60%: ours
        # would have been lost then as often as the rest.
        self.assertEqual(self.at(told, 170), (30, [40, 30, 0, 0, 0, 0]))
        self.assertEqual(self.at(told, 250), (30, [40, 30, 0, 0, 0, 0]))
        self.assertEqual(told["won"], [[], [], [], [160] * 20, [], []])
        self.assertAlmostEqual(told["give"][50], 196 * math.sqrt(0.6 * 0.4 / 100), delta=0.05)

    def test_a_score_victory_counts_on_the_last_turn_alone(self):
        """In November 2026, 79 Deity games were set to end at turn 120, 160
        or 170, and whoever led on Score then was no quicker for it."""
        short = clock(self.GAMES + [(170, False, SCORE)] * 20)
        self.assertEqual(self.at(short, 170), (30, [40, 30, 0, 0, 0, 0]))
        self.assertEqual(short["beaten"], 60)
        full = clock(self.GAMES + [(250, False, SCORE)] * 20)
        self.assertEqual(self.at(full, 249), (30, [40, 30, 0, 0, 0, 0]))
        self.assertEqual(self.at(full, 250), (0, [40, 30, 0, 0, 0, 30]))
        self.assertEqual(full["give"][150], 0)

    def test_the_parts_make_up_the_whole_on_every_turn(self):
        told = clock([(110 + 7 * i % 141, i % 9 == 0, 1 + i % 6) for i in range(400)])
        for place, still in enumerate(told["open"]):
            self.assertAlmostEqual(still + sum(kind[place] for kind in told["lost"]), 100, delta=0.4)
        self.assertEqual(told["open"], sorted(told["open"], reverse=True))

    def test_too_few_rivals_wins_are_counted_and_not_drawn(self):
        self.assertEqual(clock(self.GAMES[:49]), {"games": 49, "beaten": 40, "fewest": 50})
        self.assertIsNone(clock([]))


class TheGamesOfALedger(unittest.TestCase):
    def test_a_game_is_the_turn_and_the_victory_its_ending_run_reached(self):
        run = {"civ": "CIVILIZATION_ROME", "difficulty": "DIFFICULTY_DEITY", "players": 6, "map": "Continents.lua", "utc": "2026-12-01T00:00:00Z"}
        rows = [
            {**run, "tag": "civvis-20261201T000000Z", "outcome": "rival_victory", "victory": "VICTORY_TECHNOLOGY", "turns": 181},
            # Reloaded from its autosave, and won.
            {**run, "tag": "civvis-20261201T010000Z", "outcome": "unfinished", "turns": 90},
            {**run, "tag": "civvis-20261201T010000Z-cont1", "game": "civvis-20261201T010000Z", "outcome": "win", "victory": "VICTORY_DIPLOMATIC", "turns": 172},
            {**run, "tag": "civvis-20261201T020000Z", "outcome": "defeat", "victory": None, "turns": 88},
            {**run, "tag": "civvis-20261201T030000Z", "outcome": "unfinished", "turns": 40},
            {**run, "tag": "civvis-20261201T040000Z", "difficulty": "DIFFICULTY_IMMORTAL", "outcome": "win", "victory": "VICTORY_CULTURE", "turns": 160},
        ]
        self.assertEqual(sorted(civs_page.clock_games(rows)), [(88, False, 0), (172, True, 3), (181, False, 1)])


if __name__ == "__main__":
    unittest.main()
