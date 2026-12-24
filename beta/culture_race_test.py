#!/usr/bin/env python3
"""How close a Culture victory is at turn 150 (`culture_race.py`), on games
made by hand and on a ledger of a few runs.

    python3 beta/culture_race_test.py
"""

from __future__ import annotations

import pathlib
import unittest
from unittest import mock

import civs_page
import culture_race


def game(theirs, ours=0.0, level: int = 8, aimed: bool = True, won: bool = False, won_culture: bool = False, lost: bool = False, day: str = "2026-12-10") -> dict:
    return {"level": level, "day": day, "won": won, "won_culture": won_culture, "lost": lost, "aimed": aimed, "ours": ours, "theirs": theirs}


class TheRace(unittest.TestCase):
    def test_a_level_tells_the_median_game_and_the_middle_half(self):
        games = [game(10.0 * i, ours=float(i), won=i in (4, 5), won_culture=i == 4) for i in range(1, 12)] + [game(None, ours=None), game(50.0, aimed=False, ours=90.0)]
        games += [game(5.0, level=7, day="2026-11-02")] * (culture_race.FEWEST - 1)
        told = culture_race.race(games, (4, 7, 8))
        self.assertEqual([row["level"] for row in told["levels"]], [8, 7, 4])
        hard, thin, none = told["levels"]
        # A game that ended before the mark counts as played and not as read,
        # and one with another aim is no Culture game.
        self.assertEqual((hard["games"], hard["won"], hard["won_culture"], hard["read"]), (12, 2, 1, 11))
        self.assertEqual((hard["ours"], hard["theirs"]), ([3.5, 6.0, 8.5], [35.0, 60.0, 85.0]))
        self.assertEqual((thin["games"], thin["read"], thin["ours"], thin["theirs"]), (9, 9, None, None))
        self.assertEqual((none["games"], none["read"], none["ours"]), (0, 0, None))
        self.assertEqual((told["since"], told["to"]), ("2026-11-02", "2026-12-10"))

    def test_the_lots_hold_every_game_at_the_hardest_level_whatever_it_aimed_for(self):
        games = [game(19.99), game(20.0, lost=True), game(39.9, aimed=False), game(60.0, aimed=False, lost=True), game(80.0), game(300.0, lost=True),
                 game(None), game(70.0, level=7, lost=True)]
        told = culture_race.race(games, (7, 8))
        self.assertEqual(told["steps"], [0, 20, 40, 60, 80])
        self.assertEqual(told["lots"], [[1, 0], [2, 1], [0, 0], [1, 1], [2, 1]])

    def test_no_game_that_aimed_for_culture_is_no_race(self):
        self.assertIsNone(culture_race.race([game(10.0, aimed=False)] * 30, (8,)))
        self.assertIsNone(culture_race.race([], (8,)))


class TheLedger(unittest.TestCase):
    def test_a_game_is_read_off_its_first_run_with_the_mark(self):
        at = lambda ours, theirs: {"culture_marks": {"100": {"percent": 1.0, "rival_percent": 2.0}, "150": {"percent": ours, "rival_percent": theirs}}}
        runs = [
            ("civvis-t11-20261210T100000Z", "win", "VICTORY_DIPLOMATIC", {"victory_target": "culture", **at(0.5, 30.0)}),
            # Resumed twice: the second run is the first to reach the mark, and
            # the third reads its own first board for it.
            ("civvis-t11-20261210T110000Z", "abandoned", None, {"victory_target": "culture", "culture_marks": {}}),
            ("civvis-t11-20261210T110000Z-cont1", "abandoned", None, {"victory_target": "culture", **at(2.0, 40.0)}),
            ("civvis-t11-20261210T110000Z-cont2", "rival_victory", "VICTORY_CULTURE", {"victory_target": "culture", **at(9.0, 95.0)}),
            ("civvis-t11-20261210T120000Z", "rival_victory", "VICTORY_TECHNOLOGY", {"victory_target": "science", **at(0.0, 20.0)}),
            # Ended before the mark; a mod named by the run that resumed the
            # game; and a first run that left nothing.
            ("civvis-t11-20261210T130000Z", "defeat", None, {"victory_target": "culture", "culture_marks": {"100": {"percent": 0.0}}}),
            ("civvis-t12-20261210T140000Z", "abandoned", None, {"victory_target": "culture", **at(1.0, 10.0)}),
            ("civvis-t12-20261210T140000Z-cont1", "win", "VICTORY_CULTURE", {"rival_mods": ["ai-plus"], "victory_target": "culture"}),
            ("civvis-t11-20261210T150000Z", "abandoned", None, None),
            ("civvis-t11-20261210T150000Z-cont1", "rival_victory", "VICTORY_CULTURE", {"victory_target": "culture", **at(4.0, 99.0)}),
        ]
        rows = [{"tag": tag, "game": tag.split("-cont")[0], "civ": "Rome", "difficulty": "DIFFICULTY_DEITY", "players": 6, "map": "Continents.lua",
                 "outcome": outcome, "victory": victory, "utc": "2026-12-10T10:00:00Z", "turns": 160} for tag, outcome, victory, _ in runs]
        told = {tag: summary for tag, *_, summary in runs if summary is not None}
        read = lambda source, tags, pick: {tag: pick(told[tag]) for tag in tags if tag in told}
        with mock.patch.object(civs_page.research_page, "summaries", side_effect=read):
            games = civs_page.culture_games(pathlib.Path("."), rows)
        self.assertEqual([(one["aimed"], one["won"], one["lost"], one["ours"], one["theirs"]) for one in games], [
            (True, True, False, 0.5, 30.0), (True, False, True, 2.0, 40.0), (False, False, False, 0.0, 20.0), (True, False, False, None, None)])
        self.assertEqual({(one["level"], one["day"]) for one in games}, {(8, "2026-12-10")})


if __name__ == "__main__":
    unittest.main()
