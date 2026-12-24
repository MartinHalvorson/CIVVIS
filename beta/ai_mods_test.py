#!/usr/bin/env python3
"""The AI mods set against Civilization VI's own AI (`ai_mods.py`), on games
made by hand and on a ledger of a few runs.

    python3 beta/ai_mods_test.py
"""

from __future__ import annotations

import math
import pathlib
import re
import sys
import unittest
from unittest import mock

import ai_mods
import civs_page
import elo_page

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "tools"))
from civ6_control import rival_mods  # noqa: E402


def game(mod: str, won: int, kind: tuple = (8, "on", 1), day: str = "2026-12-10", **more) -> dict:
    return {"mod": mod, "day": day, "kind": kind, **{measure: None for measure in ai_mods.MEASURES}, "won": won, **more}


class TheGap(unittest.TestCase):
    def test_a_mod_is_only_set_against_games_of_its_own_kind(self):
        # The mod wins half as often as the plain AI's games at each level,
        # and was played mostly at the easy one: pooled, it would look easier.
        games = [game("", 100 * (i < 8), (4,)) for i in range(10)] + [game("", 100 * (i < 8), (8,)) for i in range(40)]
        games += [game("hard", 100 * (i < 16), (4,)) for i in range(40)] + [game("hard", 100 * (i < 2), (8,)) for i in range(10)]
        value, margin, ours, theirs, mean, plain = ai_mods.gap(games, "hard", "won")
        self.assertAlmostEqual(value, ((40 - 80) + (20 - 20)) / 2, places=2)
        self.assertEqual((ours, theirs), (50, 50))
        self.assertAlmostEqual(mean - plain, value, places=2)
        # The margin uses heteroscedastic Welch-style stratified variance.
        v0_a, v1_a = 10 * 0.8 * 0.2 / 9, 40 * 0.4 * 0.6 / 39
        v0_b, v1_b = 40 * 0.2 * 0.8 / 39, 10 * 0.2 * 0.8 / 9
        w = 8.0
        expected_se = math.sqrt(w * w * (v0_a / 10 + v1_a / 40 + v0_b / 40 + v1_b / 10)) / (2 * w)
        self.assertAlmostEqual(margin, 196 * expected_se, delta=0.02)
        # Heteroscedastic check: a huge low-variance plain sample must not shrink
        # the margin of a small high-variance modded sample.
        het_games = ([game("", 0, army=100 + (i % 2)) for i in range(400)]
                     + [game("wild", 0, army=1000 if i % 2 else 0) for i in range(16)])
        het = ai_mods.gap(het_games, "wild", "army")
        self.assertGreater(het[1], 240.0)

    def test_a_kind_only_one_side_played_tells_nothing(self):
        games = [game(mod, 100 * (i % 2), (4,)) for mod in ("", "hard") for i in range(12)]
        alone = [game("hard", 100, (8,)) for _ in range(30)] + [game("other", 100, (4,)) for _ in range(30)]
        self.assertEqual(ai_mods.gap(games + alone, "hard", "won"), ai_mods.gap(games, "hard", "won"))
        self.assertIsNone(ai_mods.gap(alone + games[:12], "hard", "won"))

    def test_a_game_that_does_not_say_is_not_a_nought(self):
        games = [game(mod, 0, cities=5 + (mod == "hard") + i % 2) for mod in ("", "hard") for i in range(12)]
        self.assertEqual(ai_mods.gap(games + [game("hard", 0)] * 9, "hard", "cities")[0], 1)
        self.assertIsNone(ai_mods.gap(games, "hard", "army"))

    def test_the_hardest_stands_first_and_the_plain_ai_counts_from_the_first_of_them(self):
        games = [game("", 100 * (i % 2)) for i in range(40)] + [game("", 100, day="2026-11-01") for _ in range(40)]
        games += [game("easy", 100 * (i % 4 > 0), day="2026-12-12") for i in range(24)] + [game("hard", 100 * (i % 4 == 0)) for i in range(24)]
        games += [game("few", 0, day="2026-12-11") for _ in range(ai_mods.FEWEST - 1)]
        told = ai_mods.compare(games, {"easy": "Easy", "hard": "Hard", "few": "Few"})
        self.assertEqual([(mod["name"], mod["games"], (mod["gaps"][0] or [None])[0]) for mod in told["mods"]], [("Hard", 24, -25), ("Easy", 24, 25), ("Few", 9, None)])
        self.assertEqual((told["since"], told["to"], told["measures"]), ("2026-12-10", "2026-12-12", list(ai_mods.MEASURES)))
        self.assertEqual([mod["gaps"][1:] for mod in told["mods"]], [[None] * 5] * 3)
        self.assertIsNone(ai_mods.compare(games[:80], {"easy": "Easy"}))


class TheLevels(unittest.TestCase):
    """How many difficulty levels a mod is worth."""

    @staticmethod
    def played(offsets: dict[str, float], each: int = 200, aims=((1, 0.0),)) -> list[dict]:
        """Games won as often as the log odds say: 1.2 a level from evens at
        Lv 6, each mod `offsets` levels harder, `aims` with their own worth."""
        out = []
        for mod, above in offsets.items():
            for level in civs_page.LEVELS:
                for aim, worth in aims:
                    share = 1 / (1 + math.exp(1.2 * (level + above - 6) - worth))
                    out += [game(mod, 100 * (i < round(each * share)), (level, "on", aim)) for i in range(each)]
        return out

    def test_a_mod_is_worth_the_levels_it_was_made_with(self):
        told = ai_mods.levels(self.played({"": 0.0, "hard": 2.0, "even": 0.0, "easy": -1.5}))
        self.assertEqual(sorted(told), ["easy", "even", "hard"])
        for mod, made in (("hard", 2.0), ("even", 0.0), ("easy", -1.5)):
            self.assertAlmostEqual(told[mod][0], made, delta=0.05)
            self.assertLess(told[mod][1], 0.3)
        # A quarter of the games, and the range is twice as wide.
        few = ai_mods.levels(self.played({"": 0.0, "hard": 2.0}, 50))
        self.assertAlmostEqual(few["hard"][1] / ai_mods.levels(self.played({"": 0.0, "hard": 2.0}))["hard"][1], 2, delta=0.1)

    def test_a_mod_is_not_harder_for_the_aim_it_was_met_with(self):
        """Against the mod every game had the aim that wins least; pooled, it
        would look two levels harder."""
        aims = ((1, 1.2), (2, -1.2))
        games = [one for one in self.played({"": 0.0, "met": 0.0}, 100, aims) if one["mod"] == "" or one["kind"][2] == 2]
        above, margin = ai_mods.levels(games)["met"]
        self.assertLess(abs(above), 0.1)
        self.assertGreater(margin, 0.2)

    def test_what_the_games_cannot_say_is_not_told(self):
        games = self.played({"": 0.0, "hard": 1.0}, 40)
        self.assertNotIn("few", ai_mods.levels(games + [game("few", 0, (8, "on", 1))] * (ai_mods.FEWEST_LEVELS - 1)))
        self.assertIn("few", ai_mods.levels(games + [game("few", 0, (8, "on", 1))] * ai_mods.FEWEST_LEVELS))
        self.assertEqual(ai_mods.levels([one for one in games if one["mod"]]), {}, "nothing to set it beside")
        self.assertEqual(ai_mods.levels([one for one in games if one["kind"][0] == 8]), {}, "one level has no step")
        backwards = [{**one, "kind": (12 - one["kind"][0], "on", 1)} for one in games]
        self.assertEqual(ai_mods.levels(backwards), {}, "a harder level that wins more")
        self.assertEqual(ai_mods.levels([]), {})

    def test_the_page_is_given_them_with_the_plain_games_they_stand_beside(self):
        told = ai_mods.compare(self.played({"": 0.0, "hard": 2.0}, 40), {"hard": "Hard"})
        self.assertAlmostEqual(told["mods"][0]["levels"][0], 2.0, delta=0.2)
        self.assertEqual(told["plain"], 200)
        self.assertIsNone(ai_mods.compare([game(mod, 100 * (i % 2)) for mod in ("", "hard") for i in range(40)], {"hard": "Hard"})["mods"][0]["levels"])


class TheLedger(unittest.TestCase):
    def games(self, runs: list[tuple[str, str, dict]]) -> list[dict]:
        """`mod_games` over runs of `(tag, outcome, summary)`; a run without a
        summary has `None`."""
        rows = [{"tag": tag, "game": tag.split("-cont")[0], "civ": "Rome", "difficulty": "DIFFICULTY_DEITY", "players": 6, "map": "Continents.lua",
                 "outcome": outcome, "utc": "2026-12-10T10:00:00Z", "turns": 150} for tag, outcome, _ in runs]
        told = {tag: summary for tag, _, summary in runs if summary is not None}
        read = lambda source, tags, pick: {tag: pick(told[tag]) for tag in tags if tag in told}
        with mock.patch.object(civs_page.research_page, "summaries", side_effect=read):
            return civs_page.mod_games(pathlib.Path("."), rows)

    def summary(self, mods=None, turn=None, **more) -> dict:
        return {"rival_mods": mods, "finished_utc": "2026-12-10T12:00:00Z", "first_invasion": {"turn": turn, "through": 150}, **more}

    def test_each_game_is_read_under_the_ai_it_was_played_against(self):
        marks = {"50": {"rival_cities": 7}, "100": {"rival_military": 1500}}
        seen = {game["mod"]: game for game in self.games([
            ("civvis-t11-20261210T100000Z", "win", self.summary([], 120)),
            # The first run does not name the mod; the run that resumed it does.
            ("civvis-t12-20261210T110000Z", "abandoned", self.summary(None, 80, economy_marks=marks, tech_marks={"100": {"techs": 30, "rival_techs": 41}})),
            ("civvis-t12-20261210T110000Z-cont1", "defeat", self.summary(["rhai-5"])),
            # A mod the ratings leave out, and two at once.
            ("civvis-t12-20261210T120000Z", "win", self.summary(["deity-plus-plus"])),
            ("civvis-t12-20261210T130000Z", "win", self.summary(["rhai", "ai-plus"])),
            # Nothing of it was kept.
            ("civvis-t12-20261210T140000Z", "win", None),
        ])}
        self.assertEqual(set(seen), {"", "rhai-5"})
        self.assertEqual({measure: seen["rhai-5"][measure] for measure in ai_mods.MEASURES},
                         {"won": 0, "eliminated": 100, "invaded": 100, "cities": 7, "army": 1500, "techs": 41})
        self.assertEqual({measure: seen[""][measure] for measure in ai_mods.MEASURES},
                         {"won": 100, "eliminated": 0, "invaded": 0, "cities": None, "army": None, "techs": None})
        self.assertLessEqual(set(seen), {"", *elo_page.MODS})

    def test_our_own_mod_is_one_whichever_build_the_rivals_had(self):
        self.assertEqual(ai_mods.OWN_BUILDS, (rival_mods.OWN_NAME, rival_mods.TRIAL_NAME))
        seen = self.games([
            ("civvis-20261210T100000Z", "win", self.summary(["civvis-ai-fix"])),
            ("civvis-20261210T110000Z", "abandoned", self.summary(["civvis-ai-fix"])),
            ("civvis-20261210T110000Z-cont1", "defeat", self.summary(["civvis-ai-fix-trial"])),
            ("civvis-20261210T120000Z", "win", self.summary(["civvis-ai-fix", "rhai"])),
        ])
        self.assertEqual([(game["mod"], game["won"]) for game in seen], [("civvis-ai-fix", 100), ("civvis-ai-fix", 0)])
        self.assertNotIn(ai_mods.OWN, elo_page.MODS)

    def test_a_series_of_our_mod_counts_games_its_side_could_have_won(self):
        builds = ai_mods.SIDE_BY_SIDE["builds"]
        self.assertTrue(builds)
        self.assertEqual(len({(one["build"], one["difficulty"]) for one in builds}), len(builds))
        for one in builds:
            self.assertTrue(one["difficulty"])
            self.assertTrue(0 <= one["won"] <= one["games"] - one.get("autoplay", 0) <= one["games"] and one["games"], one)

    def test_winners_by_difficulty_from_the_workshop_record(self):
        notes = pathlib.Path(__file__).resolve().parents[1] / "docs" / "CIV6_WORKSHOP.md"
        text = notes.read_text(encoding="utf-8")
        for build, difficulty in (("Version 7", "Deity"), ("Version 8", "Deity"), ("Version 8", "Prince")):
            with self.subTest(build=build, difficulty=difficulty):
                suffix = "" if build == "Version 7" else " on " + difficulty
                section = text.partition(f"### {build} comparison{suffix}\n")[2].partition("\n### ")[0]
                self.check_series(section, build, difficulty)

    def check_series(self, section, build, difficulty):
        rows = re.findall(r"^\| (\d+) \| ([\d, ]+) \| (\d+) \|", section, re.M)
        self.assertEqual([int(game) for game, _, _ in rows], list(range(1, 7)))
        seats = [list(map(int, slots.split(", "))) for _, slots, _ in rows]
        for first, second in zip(seats[::2], seats[1::2], strict=True):
            self.assertEqual((len(first), len(second)), (3, 2))
            self.assertEqual(sorted(first + second), [1, 2, 3, 4, 5])
        winners = [int(winner) for _, _, winner in rows]
        self.assertTrue(set(winners) <= set(range(6)))
        wins = sum(winner in slots for winner, slots in zip(winners, seats, strict=True))
        record, = (row for row in ai_mods.SIDE_BY_SIDE["builds"] if (row["build"], row["difficulty"]) == (build, difficulty))
        self.assertEqual((record["games"], record["won"], record.get("autoplay", 0)), (len(rows), wins, winners.count(0)))

    def test_a_game_whose_first_run_was_lost_does_not_say_when_it_was_invaded(self):
        [game] = self.games([("civvis-t12-20261210T110000Z", "abandoned", None), ("civvis-t12-20261210T110000Z-cont1", "rival_victory", self.summary(["rhai"], 130))])
        self.assertEqual((game["mod"], game["won"], game["eliminated"], game["invaded"]), ("rhai", 0, 0, None))


if __name__ == "__main__":
    unittest.main()
