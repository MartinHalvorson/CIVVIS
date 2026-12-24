#!/usr/bin/env python3
"""Whether CIVVIS is getting stronger (`getting_stronger.py`), on games made by
hand, on seasons whose truth is known, and on a ledger of a few runs.

    python3 beta/getting_stronger_test.py
"""

from __future__ import annotations

import pathlib
import random
import unittest
from unittest import mock

import civs_page
import getting_stronger

WEEKS = ["2026-11-02", "2026-11-09", "2026-11-16", "2026-11-23", "2026-11-30"]


def games(day: str, played: int, won: int, level: int = 8, kind: str = "on", mod: str = "", aim: str = "science", diplomatic: bool = False) -> list[dict]:
    return [{"day": day, "set": kind, "level": level, "mod": mod, "aim": aim, "won": i < won, "diplomatic": diplomatic} for i in range(played)]


class TheWeeks(unittest.TestCase):
    def test_a_thin_week_is_read_with_the_one_before_and_the_first_with_the_one_after(self):
        few, enough = getting_stronger.FEWEST - 1, getting_stronger.FEWEST
        days = ["2026-11-08"] * few + ["2026-11-09"] * enough + ["2026-11-16"] * enough + ["2026-11-29"] * few
        self.assertEqual(getting_stronger.weeks_of(days), {
            "2026-11-02": ("2026-11-02", "2026-11-09"), "2026-11-09": ("2026-11-02", "2026-11-09"),
            "2026-11-16": ("2026-11-16", "2026-11-23"), "2026-11-23": ("2026-11-16", "2026-11-23")})

    def test_the_equations_are_solved(self):
        [first, second] = getting_stronger.solve([[4.0, 2.0], [2.0, 5.0]], [[8.0, 12.0], [0.0, 16.0]])
        for got, want in zip(first + second, [1.0, 2.0, -2.0, 4.0]):
            self.assertAlmostEqual(got, want)


class TheFigure(unittest.TestCase):
    def test_a_week_dealt_easier_games_is_not_a_stronger_one(self):
        """Its games won half as often again, and CIVVIS was no better."""
        dealt = games(WEEKS[0], 200, 40) + games(WEEKS[0], 200, 120, level=5) + games(WEEKS[1], 300, 180, level=5)
        first, second = getting_stronger.fitted(dealt)
        self.assertEqual([week[5:] for week in (first, second)], [[400, 160], [300, 180]])
        self.assertAlmostEqual(first[2], 20, delta=1.5)
        self.assertAlmostEqual(second[2], first[2], delta=1.5)
        # Nor is one dealt a softer mod, which other weeks met too.
        dealt = games(WEEKS[0], 200, 40) + games(WEEKS[0], 200, 120, mod="ai-plus") + games(WEEKS[1], 300, 180, mod="ai-plus")
        first, second = getting_stronger.fitted(dealt)
        self.assertAlmostEqual(second[2], first[2], delta=1.5)

    def test_a_gain_is_told_from_games_at_another_level(self):
        """No game of the second week was against Deity: King says it."""
        first, second = getting_stronger.fitted(games(WEEKS[0], 300, 15) + games(WEEKS[0], 300, 90, level=5) + games(WEEKS[1], 300, 240, level=5))
        self.assertAlmostEqual(first[2], 5, delta=1)
        self.assertGreater(second[2], 25)
        self.assertGreater(second[3], first[4])

    def test_the_range_stays_inside_nought_and_a_hundred(self):
        for won in (0, 60):
            for week in getting_stronger.fitted(games(WEEKS[0], 60, won) + games(WEEKS[1], 60, 60 - won)):
                self.assertLess(0 <= week[3] and week[3], week[4])
                self.assertTrue(0 <= week[3] <= week[2] <= week[4] <= 100, week)

    def test_the_range_holds_the_truth_as_often_as_it_says(self):
        """Forty seasons, each week a strength of its own, levels and aims
        worth what they are and dealt anew each week."""
        luck, held, read = random.Random(4), 0, 0
        for _ in range(40):
            strength = {week: luck.gauss(-1.2, 1.0) for week in WEEKS}
            worth = {8: 0.0, 7: luck.gauss(1.2, 0.4), 5: luck.gauss(3.5, 0.6)}
            aim = {"science": 0.0, "culture": luck.gauss(0, 0.6)}
            season = []
            for week in WEEKS:
                share = luck.random()
                for _ in range(120):
                    level, aimed = luck.choice([8, 7, 5]), "science" if luck.random() < share else "culture"
                    season += games(week, 1, luck.random() < getting_stronger.chance(strength[week] + worth[level] + aim[aimed]), level=level, aim=aimed)
            mix = sum(one["aim"] == "science" for one in season) / len(season)
            for week, _, _, low, high, *_ in getting_stronger.fitted(season):
                truth = 100 * sum(part * getting_stronger.chance(strength[week] + aim[name]) for name, part in (("science", mix), ("culture", 1 - mix)))
                held, read = held + (low <= truth <= high), read + 1
        self.assertEqual(read, 200)
        self.assertGreaterEqual(held / read, 0.91)


class TheRecord(unittest.TestCase):
    def test_each_set_of_victories_is_read_by_itself(self):
        on = games(WEEKS[0], 100, 10, diplomatic=True) + games(WEEKS[1], 100, 40)
        off = games(WEEKS[0], 100, 10, kind="off") + games(WEEKS[1], 100, 10, kind="off")
        told = getting_stronger.stronger(on + off + games(WEEKS[1], 90, 5, kind="religion_off") + games("2026-11-01", 80, 80))
        self.assertEqual(told["level"], 8)
        # One week of a set is nothing to compare, and a game from before
        # CIVVIS played Deity is not read.
        self.assertEqual(list(told["sets"]), ["on", "off"])
        self.assertEqual(told["sets"]["on"], getting_stronger.fitted(on))
        self.assertEqual([week[0] for week in told["sets"]["on"]], WEEKS[:2])
        self.assertEqual(told["won"], [50, 10])

    def test_no_game_is_no_record(self):
        self.assertIsNone(getting_stronger.stronger([]))
        self.assertIsNone(getting_stronger.stronger(games("2026-11-01", 80, 80)))
        # One week of games is said to be too few to compare.
        self.assertEqual(getting_stronger.stronger(games(WEEKS[0], 100, 10)), {"level": 8, "games": 100, "sets": {}, "won": [10, 0]})


class TheLedger(unittest.TestCase):
    def test_the_games_read_are_the_full_six_player_ones_against_the_ai_or_a_rated_mod(self):
        def summary(aim="science", mods=None, off=(), players=6, turns=250, speed="GAMESPEED_ONLINE") -> dict:
            on = {name: name not in off for name in ("science", "culture", "diplomatic", "religious", "domination", "score")}
            return {"speed": speed, "max_turns": turns, "victory_target": aim, "rival_mods": mods, "seat": {"players": players, "victories": on}}

        runs = [
            ("civvis-t11-20261210T100000Z", "win", "VICTORY_DIPLOMATIC", summary()),
            ("civvis-t11-20261210T110000Z", "rival_victory", "VICTORY_CULTURE", summary("religious", off=("diplomatic",))),
            # Resumed: the mod and the aim are its first run's, the ending its last's.
            ("civvis-t12-20261210T120000Z", "abandoned", None, summary("culture", ["ai-plus"], ("diplomatic", "religious"))),
            ("civvis-t12-20261210T120000Z-cont1", "win", "VICTORY_TECHNOLOGY", summary(None, None, ("diplomatic", "religious"))),
            # Not read: our own mod, one ELO Rankings leave out, two at once,
            # a game set to end sooner, a slower one, three players, and one
            # that left no summary.
            ("civvis-20261223T100000Z", "win", "VICTORY_CULTURE", summary(mods=["civvis-ai-fix"])),
            ("civvis-t12-20261210T140000Z", "win", "VICTORY_CULTURE", summary(mods=["deity-plus-plus"])),
            ("civvis-t12-20261210T150000Z", "win", "VICTORY_CULTURE", summary(mods=["ai-plus", "rhai"])),
            ("civvis-t11-20261210T160000Z", "rival_victory", "VICTORY_SCORE", summary(turns=170)),
            ("civvis-t11-20261210T170000Z", "win", "VICTORY_CULTURE", summary(speed="GAMESPEED_STANDARD")),
            ("civvis-t10-20261210T180000Z", "win", "VICTORY_CULTURE", summary(players=3)),
            ("civvis-t11-20261210T190000Z", "win", "VICTORY_CULTURE", None),
        ]
        rows = [{"tag": tag, "game": tag.split("-cont")[0], "civ": "Rome", "difficulty": "DIFFICULTY_DEITY", "players": 6, "map": "Continents.lua",
                 "outcome": outcome, "victory": victory, "utc": "2026-12-10T10:00:00Z", "turns": 160, "rival_mods": (told or {}).get("rival_mods")}
                for tag, outcome, victory, told in runs]
        told = {tag: summary for tag, *_, summary in runs if summary is not None}
        read = lambda source, tags, pick: {tag: pick(told[tag]) for tag in tags if tag in told}
        with mock.patch.object(civs_page.research_page, "summaries", side_effect=read):
            found = civs_page.strength_games(pathlib.Path("."), rows)
        self.assertEqual(found, [
            {"day": "2026-12-10", "set": "on", "level": 8, "mod": "", "won": True, "aim": "science", "diplomatic": True},
            {"day": "2026-12-10", "set": "off", "level": 8, "mod": "", "won": False, "aim": "religious", "diplomatic": False},
            {"day": "2026-12-10", "set": "religion_off", "level": 8, "mod": "ai-plus", "won": True, "aim": "culture", "diplomatic": False}])


if __name__ == "__main__":
    unittest.main()
