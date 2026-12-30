#!/usr/bin/env python3
"""The computer control benchmark: one game with CIVVIS at the controls of
Civilization VI, timed end to end, and its chart at the top of the CIVVIS
Performance page."""

from __future__ import annotations

import contextlib
import datetime
import html
import io
import json
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

import control_times
import home_rankings
import pages_draw_test
import performance_page

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
PAGE = (BETA / "performance.html").read_text(encoding="utf-8")
SECTION = PAGE[PAGE.index('<section class="res-section" id="perf-control"'):PAGE.index('<section class="res-section" id="perf-history"')]
SCRIPT = PAGE[PAGE.index("// ---- CIVVIS computer control: game speed over time"):PAGE.index('document.getElementById("perf-empty").hidden = true;')]

sys.path.insert(0, str(ROOT / "tools"))
import civ6_ladder  # noqa: E402


def run(tag: str, utc: str, outcome: str = "rival_victory", **fields) -> dict:
    """One line of `results.jsonl`: a run of the harness."""
    row = {
        "tag": tag,
        "game": re.sub(r"-cont\d+$", "", tag),
        "utc": utc,
        "outcome": outcome,
        "difficulty": "DIFFICULTY_DEITY",
        "players": 6,
        "turns": 180,
    }
    row.update(fields)
    return row


def played(day: str, minutes: list[float], turns: int = 180, **fields) -> list[dict]:
    """A day's games from before the clock, each launched at a whole hour and
    recorded `minutes` later, so its time is read off its two stamps."""
    rows = []
    for hour, took in enumerate(minutes):
        stamp = day.replace("-", "") + f"T{hour:02d}0000Z"
        seconds = round(took * 60)
        rows.append(run(f"civvis-{stamp}", f"{day}T{hour:02d}:{seconds // 60:02d}:{seconds % 60:02d}Z", turns=turns, **fields))
    return rows


class TheGames(unittest.TestCase):
    def test_it_reads_the_one_ledger_by_the_one_ladder(self):
        # The page's other parts read the same file under the same names.
        self.assertEqual(control_times.RESULTS_REF, home_rankings.RESULTS_REF)
        self.assertEqual(control_times.OUTCOMES, home_rankings.OUTCOMES)
        self.assertEqual(control_times.CIV6_RUNGS, home_rankings.CIV6_RUNGS)
        self.assertLessEqual(control_times.COMPLETE, set(control_times.OUTCOMES))
        self.assertEqual(control_times.level("DIFFICULTY_DEITY"), 8)
        self.assertEqual(control_times.level("DIFFICULTY_SETTLER"), 1)
        self.assertIsNone(control_times.level(None))
        for games in ([3.0], [1.0, 2.0, 3.0, 4.0], [float(n) for n in range(1, 62)]):
            for p in control_times.PERCENTILES:
                self.assertEqual(control_times.percentile(games, p), performance_page.percentile(games, p))

    def test_a_game_before_the_clock_runs_from_its_tag_s_stamp_to_its_result(self):
        games, untimed = control_times.game_times([run("civvis-t7-20261124T150035Z", "2026-11-24T15:13:11Z", turns=203, difficulty="DIFFICULTY_KING")])
        self.assertEqual(untimed, 0)
        self.assertEqual(games, [{"day": "2026-11-24", "seconds": 756.0, "turns": 203, "level": 5, "players": 6, "clocked": False, "busy": False, "split": None}])

    def test_a_clocked_game_is_the_harness_s_own_seconds(self):
        # The stamps say 756 s; the clock is what counts, and it says its parts.
        row = run("civvis-t7-20261124T150035Z", "2026-11-24T15:13:11Z", outcome="win", seconds=741.5, setup_seconds=48.0, play_seconds=665.5)
        games, _ = control_times.game_times([row])
        self.assertEqual((games[0]["seconds"], games[0]["clocked"], games[0]["split"]), (741.5, True, (48.0, 665.5, 28.0)))
        # A clocked run without its parts is still a time.
        bare, _ = control_times.game_times([run("civvis-20261124T150035Z", "2026-11-24T15:13:11Z", seconds=741.5)])
        self.assertEqual((bare[0]["seconds"], bare[0]["clocked"], bare[0]["split"]), (741.5, True, None))

    def test_a_reloaded_game_is_the_sum_of_its_runs_and_has_no_time_before_the_clock(self):
        # A continuation's tag carries the first run's stamp, so the stamps
        # cannot time it. The clock can: each run says its own seconds.
        first = run("civvis-20261124T100000Z", "2026-11-24T10:05:00Z", outcome="unfinished", seconds=300.0, setup_seconds=50.0, play_seconds=240.0)
        again = run("civvis-20261124T100000Z-cont1", "2026-11-24T12:10:00Z", outcome="win", seconds=500.0, setup_seconds=60.0, play_seconds=420.0)
        games, untimed = control_times.game_times([again, first])
        self.assertEqual((len(games), untimed), (1, 0))
        self.assertEqual((games[0]["seconds"], games[0]["split"], games[0]["day"]), (800.0, (110.0, 660.0, 30.0), "2026-11-24"))
        # The same game from before the clock, and one whose first run had none.
        for rows in (
            [{k: v for k, v in row.items() if "seconds" not in k} for row in (first, again)],
            [{k: v for k, v in first.items() if "seconds" not in k}, again],
        ):
            self.assertEqual(control_times.game_times(rows), ([], 1))

    def test_only_a_game_played_to_a_victory_counts(self):
        rows = []
        for hour, outcome in enumerate(control_times.OUTCOMES):
            rows.append(run(f"civvis-20261124T{hour:02d}0000Z", f"2026-11-24T{hour:02d}:10:00Z", outcome=outcome))
        games, untimed = control_times.game_times(rows)
        self.assertEqual((len(games), untimed), (2, 0))
        # A reloaded game ended the best way any of its runs did.
        stopped = run("civvis-20261123T100000Z", "2026-11-23T10:05:00Z", outcome="unfinished", seconds=300.0)
        won = run("civvis-20261123T100000Z-cont1", "2026-11-23T10:20:00Z", outcome="win", seconds=600.0)
        self.assertEqual([game["seconds"] for game in control_times.game_times([stopped, won])[0]], [900.0])

    def test_a_line_that_cannot_be_timed_costs_nothing_but_itself(self):
        good = run("civvis-20261124T100000Z", "2026-11-24T10:12:00Z")
        odd = [
            run("civvis-notag", "2026-11-24T11:00:00Z"),  # no stamp in the tag
            run("civvis-20261124T120000Z", "2026-11-24T11:00:00Z"),  # recorded before it was launched
            run("civvis-20261124T130000Z", "not a moment"),
            run("civvis-20269999T130000Z", "2026-11-24T13:10:00Z"),  # not a day
            {"tag": "civvis-20261124T140000Z", "outcome": "win"},  # no result stamp
            {"outcome": "win", "utc": "2026-11-24T15:00:00Z"},  # no tag
        ]
        for seconds in (True, "741", -5, 0, float("nan")):
            odd.append(run(f"civvis-odd-{seconds}", "2026-11-24T16:00:00Z", seconds=seconds))
        games, untimed = control_times.game_times([good, *odd])
        self.assertEqual([game["seconds"] for game in games], [720.0])
        self.assertEqual(untimed, 8)
        # The turn a game ended on is a whole turn or it is unknown.
        for turns in (0, None, True, "180", 180.5):
            game = control_times.game_times([run("civvis-20261124T100000Z", "2026-11-24T10:12:00Z", turns=turns)])[0][0]
            self.assertIsNone(game["turns"], turns)

    def test_non_standard_duels_short_games_and_modded_runs_are_excluded(self):
        standard = run("civvis-20261124T100000Z", "2026-11-24T10:12:00Z", players=6, map="Continents.lua", max_turns=250)
        duel = run("civvis-20261124T110000Z", "2026-11-24T11:04:00Z", players=2, map="Pangaea.lua")
        short = run("civvis-20261124T120000Z", "2026-11-24T12:06:00Z", players=6, map="Continents.lua", max_turns=150)
        modded = run("civvis-20261124T130000Z", "2026-11-24T13:15:00Z", players=6, rival_mods=["rhai"])
        games, untimed = control_times.game_times([standard, duel, short, modded])
        self.assertEqual((len(games), untimed), (1, 0))
        self.assertEqual(games[0]["seconds"], 720.0)
        resumed = [
            run("civvis-20261124T120000Z", "2026-11-24T12:05:00Z", outcome="unfinished", seconds=300.0),
            run("civvis-20261124T120000Z-cont1", "2026-11-24T12:11:00Z", outcome="win", seconds=360.0),
            run("civvis-20261124T130000Z", "2026-11-24T13:10:00Z", outcome="win", seconds=600.0),
            run("civvis-20261124T140000Z", "2026-11-24T14:10:00Z", outcome="win", seconds=600.0, civ="CIVILIZATION_ROME+CIVILIZATION_GREECE"),
        ]
        g2, u2 = control_times.game_times(resumed, modded_tags=frozenset({"civvis-20261124T130000Z"}))
        self.assertEqual((len(g2), u2, g2[0]["seconds"]), (1, 0, 660.0))

    def test_a_game_against_one_rated_mod_is_timed_apart(self):
        # From 2026-12-13 nearly every game was against an AI mod, and the
        # chart had stopped. Two mods at once, or one nobody rates, are in
        # neither reading, and a mod is known by the line or by the summary.
        rows = [
            run("civvis-20261224T010000Z", "2026-12-24T01:12:00Z"),
            run("civvis-20261224T020000Z", "2026-12-24T02:15:00Z", rival_mods=["rhai-5"]),
            run("civvis-20261224T030000Z", "2026-12-24T03:05:00Z", outcome="unfinished", seconds=300.0),
            run("civvis-20261224T030000Z-cont1", "2026-12-24T03:20:00Z", seconds=700.0),
            run("civvis-20261224T040000Z", "2026-12-24T04:10:00Z", rival_mods=["rhai", "ai-plus"]),
            run("civvis-20261224T050000Z", "2026-12-24T05:10:00Z", rival_mods=["deity-plus-plus"]),
            run("civvis-20261224T060000Z", "2026-12-24T06:10:00Z", rival_mods=["rhai"], players=2),
        ]
        faced = control_times.mods_faced(rows, {"civvis-20261224T030000Z-cont1": ["ai-plus"]})
        self.assertEqual(faced, {"civvis-20261224T020000Z": "rhai-5", "civvis-20261224T030000Z": "ai-plus", "civvis-20261224T060000Z": "rhai"})
        modded = frozenset({"civvis-20261224T030000Z-cont1"})
        times = lambda **more: [game["seconds"] for game in control_times.game_times(rows, modded_tags=modded, **more)[0]]
        self.assertEqual((times(), times(against=faced)), ([720.0], [900.0, 1000.0]))

    def test_the_line_the_harness_writes_is_the_line_the_page_reads(self):
        # The names on the run's line are the ladder's (`tools/civ6_ladder.py`
        # `result_row`), from the summary the harness writes: read here from
        # that code, so neither side can rename a reading alone.
        summary = {
            "tag": "civvis-t7-20261124T150035Z",
            "finished_utc": "2026-11-24T15:13:11Z",
            "started_utc": "2026-11-24T15:00:36Z",
            "timing": {"seconds": 755.2, "setup_seconds": 47.9, "play_seconds": 679.0, "end_seconds": 28.3, "load": 3.1},
            "difficulty": "DIFFICULTY_DEITY",
            "last_turn": 191,
            "outcome": {"kind": "victory", "won": True, "victory": 3},
            "seat": {"players": 6},
            "reason": "stopped",
        }
        row = civ6_ladder.result_row(civ6_ladder.result_entry(summary))
        games, untimed = control_times.game_times([json.loads(json.dumps(row))])
        self.assertEqual(untimed, 0)
        self.assertEqual(games[0]["seconds"], 755.2)
        self.assertTrue(games[0]["clocked"])
        self.assertEqual([round(part, 1) for part in games[0]["split"]], [47.9, 679.0, 28.3])
        self.assertEqual((games[0]["turns"], games[0]["level"], games[0]["players"]), (191, 8, 6))
        self.assertTrue(games[0]["busy"])

    def test_a_game_on_a_busy_computer_is_one_by_its_line_or_by_the_record(self):
        def busy(rows, **named) -> list[bool]:
            return [game["busy"] for game in control_times.game_times(rows, **named)[0]]

        game = lambda **fields: run("civvis-20261223T100000Z", "2026-12-23T10:12:00Z", seconds=720.0, **fields)
        self.assertEqual(control_times.BUSY, 2.5)
        for load, is_busy in ((None, False), (0.9, False), (2.49, False), (2.5, True), (5.8, True), ("9", False), (True, False)):
            self.assertEqual(busy([game(load=load)]), [is_busy], load)
        self.assertEqual(busy([game()]), [False])
        # A reloaded game is busy when any run of it was.
        again = run("civvis-20261223T100000Z-cont1", "2026-12-23T10:30:00Z", seconds=300.0, load=2.6)
        self.assertEqual(busy([game(load=0.8, outcome="unfinished"), again]), [True])
        # From before the line said so, by the name of the game.
        self.assertEqual(busy([game()], busy=frozenset({"civvis-20261223T100000Z"})), [True])

    def test_the_record_of_busy_games_is_read_whole(self):
        held = json.loads((ROOT / control_times.BUSY_GAMES).read_text(encoding="utf-8"))
        self.assertEqual(control_times.busy_games(ROOT), frozenset(held["games"]))
        self.assertGreater(len(held["games"]), 0)
        self.assertIn(f"{control_times.BUSY} times the work", PAGE)
        for game, load in held["games"].items():
            self.assertRegex(game, r"^civvis-t\d+-\d{8}T\d{6}Z$")
            self.assertGreaterEqual(load, control_times.BUSY, game)
        self.assertEqual(control_times.busy_games(BETA), frozenset())


class TheRecord(unittest.TestCase):
    def test_a_day_is_its_games_at_three_percentiles(self):
        minutes = [10, 11, 12, 13, 14, 15, 16, 17, 18, 30]
        day = control_times.summary(control_times.game_times(played("2026-11-20", minutes, turns=120))[0])
        # Nearest rank on the ten games: the 1st, the 5th and the 9th.
        self.assertEqual(day["p"], [600, 840, 1080])
        self.assertEqual(day["a_turn"], [5.0, 7.0, 9.0])
        self.assertEqual((day["games"], day["turns"], day["levels"], day["players"], day["clocked"]), (10, 120, [8, 8], 6, 0))
        self.assertNotIn("split", day)

    def test_the_parts_of_a_game_are_shown_from_three_clocked_games(self):
        def clocked(n: int) -> list[dict]:
            return [
                run(f"civvis-20261124T{hour:02d}0000Z", f"2026-11-24T{hour:02d}:13:00Z", seconds=700.0 + 10 * hour, setup_seconds=40.0 + hour, play_seconds=630.0 + 8 * hour)
                for hour in range(n)
            ]

        two = control_times.summary(control_times.game_times(clocked(2))[0])
        three = control_times.summary(control_times.game_times(clocked(3))[0])
        self.assertNotIn("split", two)
        self.assertNotIn("split_games", two)
        self.assertEqual((three["clocked"], three["split"]), (3, [41, 638, 31]))
        self.assertEqual(control_times.MIN_GAMES, 3)
        # How many games the parts are the middle of goes with them. On the
        # clock's first day, 2026-11-24, three clocked games' parts (49 s,
        # 12.5 min, 44 s: 14.1 min) stood under a tile reading 12.7 min, the
        # middle of the week's 452, as "the middle game's".
        self.assertEqual(three["split_games"], 3)
        unclocked = [run(f"civvis-20261123T{hour:02d}0000Z", f"2026-11-23T{hour:02d}:11:00Z") for hour in range(5)]
        mixed = control_times.summary(control_times.game_times(clocked(3) + unclocked)[0])
        self.assertEqual((mixed["games"], mixed["clocked"], mixed["split_games"]), (8, 3, 3))

    def test_the_page_says_how_many_games_the_parts_come_from_while_they_are_few(self):
        block = SCRIPT[SCRIPT.index("// Where a game's time goes"):SCRIPT.index("const all = control.all")]
        self.assertIn("drawn = Number(week.split_games) || 0", block)
        self.assertIn("const lead = drawn && drawn < Number(week.games)\n", block)
        self.assertIn('? "Where a game’s time goes, in the " + count(drawn) + " timed part by part so far: "', block)
        self.assertIn(': "Where a typical game’s time goes: ";', block)
        # The reader rounds the parts to whole seconds, so no tenth is shown.
        self.assertIn('const part = (x) => (x < 99.5 ? Math.round(x) + " s" : span(x));', block)
        self.assertEqual(block.count("part(parts["), 3)
        self.assertNotIn("span(parts[", block)

    def test_the_record_is_the_days_the_last_week_and_the_first(self):
        rows = (
            played("2026-08-01", [40, 41, 42], turns=250, difficulty="DIFFICULTY_SETTLER", players=None)
            + played("2026-08-03", [39, 44], turns=250, difficulty="DIFFICULTY_SETTLER", players=None)  # two games: not a point
            + played("2026-08-09", [50, 51, 52], difficulty="DIFFICULTY_KING")  # past the first seven days
            + played("2026-11-17", [20, 21, 22])  # before the last seven
            + played("2026-11-18", [13, 14, 15])
            + played("2026-11-24", [11, 12, 12.5, 16])
        )
        # A game we were eliminated from and one somebody stopped are no part of it.
        rows += [run("civvis-20261124T200000Z", "2026-11-24T20:03:00Z", outcome="defeat"), run("civvis-20261124T210000Z", "2026-11-24T21:01:00Z", outcome="unfinished")]
        record = control_times.record(rows, 18000.0)
        self.assertEqual([day["day"] for day in record["days"]], ["2026-08-01", "2026-08-09", "2026-11-17", "2026-11-18", "2026-11-24"])
        self.assertEqual(record["days"][-1]["p"], [660, 720, 960])
        week, first = record["week"], record["first"]
        # Seven games are few for a reading, so it reaches past the seven days.
        self.assertEqual((week["from"], week["to"], week["games"], week["p"][1]), ("2026-11-17", "2026-11-24", 10, 840))
        # Each day has the same reading as it stood then, every game once,
        # the days too thin to draw among them, and none from before the long
        # stop. The newest day's is the reading now.
        self.assertEqual([[*day["lately"][:2], day["lately"][3]] for day in record["days"]],
                         [[3, 2460, 1], [8, 2520, 9], [3, 1260, 1], [6, 900, 2], [10, 840, 8]])
        self.assertEqual(record["days"][-1]["lately"], [week["games"], week["p"][1], week["a_turn"][1], 8])
        # The first seven days hold the day that was too thin to draw.
        self.assertEqual((first["from"], first["to"], first["games"], first["p"][1], first["levels"]), ("2026-08-01", "2026-08-03", 5, 2460, [1, 1]))
        self.assertEqual(record["all"], {"games": 18, "from": "2026-08-01", "to": "2026-11-24", "untimed": 0, "clocked": 0})
        self.assertEqual((record["by_hand"], record["percentiles"], record["min_games"], record["window_days"], record["window_games"]), (18000.0, [10, 50, 90], 3, 7, 50))
        # It goes into the page's slot as JSON and comes back the same.
        self.assertEqual(json.loads(json.dumps(record)), record)

    def test_one_slow_day_in_a_thin_week_is_not_the_reading(self):
        # 2026-12-22: twenty games in seven days, seventeen of them of one day
        # at a third of the usual speed, and the reading doubled overnight.
        def reading(*days):
            rows = [row for day, minutes in days for row in played(day, minutes)]
            week = control_times.record(rows, 18000.0)["week"]
            return week["from"], week["games"], week["p"][1]
        usual, slow, newest = [13] * 20, [32] * 17, ("2026-12-22", [12, 12, 12])
        # The fiftieth game is one of the 11th, which is in it whole, so sixty.
        before = [("2026-12-10", usual), ("2026-12-11", usual), ("2026-12-12", usual)]
        self.assertEqual(reading(*before, ("2026-12-16", slow), newest), ("2026-12-11", 60, 780))
        # A week with enough games is the seven days and no more, slow or not.
        self.assertEqual(reading(*before, ("2026-12-16", slow), ("2026-12-17", slow), ("2026-12-18", slow), newest), ("2026-12-16", 54, 1920))
        # And it never reaches back more than four weeks, over a long stop.
        self.assertEqual(reading(("2026-11-24", usual), newest), ("2026-12-22", 3, 720))
        self.assertEqual(reading(("2026-11-25", usual), newest), ("2026-11-25", 23, 780))

    def test_games_on_a_busy_computer_are_apart_from_every_figure(self):
        # 2026-12-16: twelve of a day's seventeen games shared the computer.
        usual = played("2026-12-12", [13] * 6) + played("2026-12-16", [9, 11, 13, 13, 14])
        shared = [run(f"civvis-20261216T{hour}0000Z", f"2026-12-16T{hour}:40:00Z", load=3.4) for hour in range(10, 22)]
        alone, record = control_times.record(usual, 18000.0), control_times.record(usual + shared, 18000.0)
        self.assertEqual((alone["busy"], [day["games"] for day in alone["days"]]), ([], [6, 5]))
        self.assertEqual([(day["day"], day["games"], day["p"][1]) for day in record["busy"]], [("2026-12-16", 12, 2400)])
        self.assertEqual({**record, "busy": []}, alone)
        # A record of nothing else has no figure to show.
        self.assertIsNone(control_times.record(shared, 18000.0))

    def test_games_against_mods_are_apart_from_every_figure(self):
        usual = played("2026-12-22", [12, 13, 14])
        # Two days, one of a single game: the line is of their reading, so it
        # ends on the week's figure however few games the last day had.
        modded = [{**row, "rival_mods": ["rhai-5"]} for row in played("2026-12-23", [15, 16, 17, 18]) + played("2026-12-24", [19])]
        plain, told = control_times.record(usual, 18000.0), control_times.record(usual + modded, 18000.0, against=control_times.mods_faced(modded, {}))
        self.assertEqual({key: value for key, value in told.items() if key != "mods"}, {key: value for key, value in plain.items() if key != "mods"})
        self.assertIsNone(plain["mods"])
        mods = told["mods"]
        self.assertEqual([(day["day"], day["games"], day["lately"][:2]) for day in mods["days"]], [("2026-12-23", 4, [4, 960]), ("2026-12-24", 1, [5, 1020])])
        self.assertEqual((mods["week"]["from"], mods["week"]["to"], mods["week"]["games"], mods["week"]["p"][1]), ("2026-12-23", "2026-12-24", 5, 1020))
        self.assertIsNone(control_times.record(usual + modded[:2], 18000.0, against=control_times.mods_faced(modded[:2], {}))["mods"])

    def test_without_a_timed_game_there_is_no_record(self):
        self.assertIsNone(control_times.record([]))
        self.assertIsNone(control_times.record([run("civvis-20261124T200000Z", "2026-11-24T20:03:00Z", outcome="abandoned")]))

    def test_the_baseline_is_the_speed_timeline_s_game_by_hand(self):
        self.assertEqual(control_times.by_hand(ROOT), 18000.0)
        with tempfile.TemporaryDirectory() as scratch:
            self.assertIsNone(control_times.by_hand(pathlib.Path(scratch)))

    def test_it_is_read_from_the_ledger_branch_of_the_clone(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = pathlib.Path(scratch)
            # A tree that is no clone, and a clone with no ledger, have none.
            self.assertIsNone(control_times.control(root))
            git = lambda *args, **more: subprocess.run(["git", "-C", str(root), *args], check=True, capture_output=True, **more)
            git("init", "-q")
            self.assertIsNone(control_times.control(root))
            lines = "".join(json.dumps(row) + "\n" for row in played("2026-11-24", [11, 12, 13])) + "half a li"
            blob = git("hash-object", "-w", "--stdin", input=lines.encode()).stdout.decode().strip()
            tree = git("mktree", input=f"100644 blob {blob}\tresults.jsonl\n".encode()).stdout.decode().strip()
            identity = ["-c", "user.name=test", "-c", "user.email=test@example.invalid"]
            commit = subprocess.run(["git", "-C", str(root), *identity, "commit-tree", tree, "-m", "ledger"], check=True, capture_output=True).stdout.decode().strip()
            git("update-ref", "refs/remotes/origin/ledger", commit)
            record = control_times.control(root)
            self.assertEqual((record["all"]["games"], record["days"][0]["p"], record["by_hand"]), (3, [660, 720, 780], None))
            with contextlib.redirect_stdout(io.StringIO()) as printed:
                self.assertEqual(control_times.main(["control_times.py", str(root)]), 0)
            self.assertEqual(json.loads(printed.getvalue()), record)


ROWS = played("2026-11-23", [12, 13, 14, 15]) + played("2026-11-24", [11, 12, 13])


class ThePage(unittest.TestCase):
    def test_the_page_s_record_carries_it_as_the_ledger_stands(self):
        with mock.patch.object(control_times, "results", return_value=ROWS), contextlib.redirect_stderr(io.StringIO()) as said:
            record = performance_page.performance(ROOT)
        self.assertEqual(record["control"], control_times.record(ROWS, 18000.0))
        self.assertNotIn("no computer control game times", said.getvalue())
        held = json.loads(performance_page.SLOT.search(performance_page.fill(PAGE, record))[2])
        self.assertEqual(held["control"], record["control"])

    def test_a_clone_without_the_ledger_has_its_page_without_this_part(self):
        with mock.patch.object(control_times, "results", return_value=None), contextlib.redirect_stderr(io.StringIO()) as said:
            record = performance_page.performance(ROOT)
        self.assertIsNone(record["control"])
        self.assertTrue(record["speedup"] and record["videos"])
        self.assertIn("no computer control game times", said.getvalue())

    def test_a_ledger_that_cannot_be_read_costs_the_page_this_part_alone(self):
        # Every finished game writes the ledger, and the site must still publish.
        with mock.patch.object(control_times, "control", side_effect=KeyError("utc")), contextlib.redirect_stderr(io.StringIO()) as said:
            record = performance_page.performance(ROOT)
        self.assertIsNone(record["control"])
        self.assertTrue(record["speedup"] and record["videos"])
        self.assertIn("could not be timed", said.getvalue())

    def test_the_games_alone_are_a_page(self):
        with tempfile.TemporaryDirectory() as scratch, mock.patch.object(control_times, "results", return_value=ROWS), contextlib.redirect_stderr(io.StringIO()):
            record = performance_page.performance(pathlib.Path(scratch))
        self.assertEqual(record["control"]["all"]["games"], 7)
        self.assertEqual((record["windows"], record["videos"], record["speedup"]), ({}, [], None))

    def test_it_is_a_top_part_of_the_page_and_shows_only_when_filled(self):
        # Operator 2026-11-24: "be a top chart for civvis performance". It
        # was the first part until 2026-11-27, when the speed timeline went
        # over it ("move civ game speedup - synthetic data pipeline up to
        # the top of civvis.ai performance"); it is the second.
        record = PAGE[PAGE.index('<div class="res-record" id="perf-record" hidden>'):]
        self.assertEqual(re.findall(r'<section class="res-section" id="([\w-]+)"', record)[:2], ["perf-line", "perf-control"])
        self.assertIn('<section class="res-section" id="perf-control" aria-labelledby="perf-control-title" hidden>', PAGE)
        self.assertIn('<h2 class="rank-title" id="perf-control-title">CIVVIS computer control: game speed over time</h2>', SECTION)
        self.assertIn('document.getElementById("perf-control").hidden = false;', SCRIPT)
        # The control, the tiles, the chart, its table, then what it counts.
        order = ['id="perf-control-measure"', 'id="perf-control-tiles"', 'id="perf-control-split"', 'id="perf-control-plot"', 'id="perf-control-table"', 'id="perf-control-note"']
        places = [SECTION.index(mark) for mark in order]
        self.assertEqual(places, sorted(places))
        buttons = re.findall(r'<button type="button" data-measure="(\w+)" aria-pressed="(\w+)" title="[^"]+">([^<]+)</button>', SECTION)
        self.assertEqual(buttons, [("game", "true", "A game"), ("turn", "false", "A turn")])
        self.assertIn('const cstate = { measure: "game" };', SCRIPT)
        for measure, _, _ in buttons:
            self.assertRegex(SCRIPT, rf"\n        {measure}: \{{ p: ")

    def test_it_is_drawn_once_the_record_shows_and_again_when_the_window_changes(self):
        # A chart is drawn to the width it has, and a hidden page has none.
        tail = PAGE[PAGE.index('document.getElementById("perf-empty").hidden = true;'):]
        shown = tail.index('document.getElementById("perf-record").hidden = false;')
        self.assertLess(shown, tail.index("if (drawControl) later(drawControl);"))
        self.assertIn("if (drawControl) charts.push(drawControl);", tail)
        self.assertIn("for (const chart of charts) chart();", tail)
        self.assertIn("drawControl = drawControlPlot;", SCRIPT)

    def test_the_seven_days_are_a_line_to_the_first_tile_and_not_over_an_empty_stretch(self):
        days = [("2026-08-01", [40, 41, 42]), ("2026-08-02", [39, 40, 44]), ("2026-08-03", [30, 31, 32]),
                ("2026-11-22", [13, 14, 15, 15, 15, 16]), ("2026-11-23", [12, 13, 14]), ("2026-11-24", [31, 32, 33])]
        record = control_times.record([row for day, minutes in days for row in played(day, minutes)], 18000.0)
        page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-control-")) / "index.html"
        self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
        page.write_text(performance_page.fill(PAGE, {"control": record}), encoding="utf-8")
        dev = pages_draw_test.browser(self)
        pages_draw_test.opened(dev, page.as_uri(), 1280)
        look = """(() => { const box = document.getElementById("perf-control");
          return { lines: [...box.querySelectorAll("path.perf-lately")].map((path) => path.getAttribute("d").split("L").length),
            ends: [...box.querySelectorAll("text.perf-now")].map((text) => text.textContent), named: !document.getElementById("perf-control-lately").hidden,
            tiles: [...box.querySelectorAll(".perf-tile-value")].map((value) => value.textContent),
            labels: [...box.querySelectorAll(".perf-tile-label")].map((label) => label.textContent) }; })()"""
        seen = dev.evaluate(look)
        self.assertEqual(seen["lines"], [3, 3])  # two stretches of three days, and nothing drawn between them
        self.assertTrue(seen["named"])
        # The day's own figure and the seven days', which is the first tile's
        # and not a middle of the three days' middles (14.0).
        self.assertEqual(seen["ends"], ["32.0 min", "15.0 min"])
        self.assertEqual(seen["tiles"][0], "15.0 min")
        self.assertEqual(seen["labels"][:2], ["A game, last 7 days", "A turn, last 7 days"])
        dev.evaluate("""document.querySelector('#perf-control-measure [data-measure="turn"]').click()""")
        turn = dev.evaluate(look)
        self.assertEqual((turn["lines"], turn["ends"][1]), ([3, 3], turn["tiles"][1]))

    def test_a_newest_day_that_stands_alone_has_a_dot_beside_each_label(self):
        # On 2026-12-22, five days after the last: the seven days' figure was
        # written at the chart's edge with nothing there.
        days = [("2026-12-15", [14, 14, 14]), ("2026-12-16", [13, 13, 13]), ("2026-12-17", [13, 14, 15]), ("2026-12-22", [11, 12, 12])]
        record = control_times.record([row for day, minutes in days for row in played(day, minutes)], 18000.0)
        page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-control-")) / "index.html"
        self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
        page.write_text(performance_page.fill(PAGE, {"control": record}), encoding="utf-8")
        dev = pages_draw_test.browser(self)
        pages_draw_test.opened(dev, page.as_uri(), 1280)
        seen = dev.evaluate("""(() => { const box = document.getElementById("perf-control"), dots = [...box.querySelectorAll("circle.perf-lately")];
          const labels = [...box.querySelectorAll("text.perf-now")], x = (node) => node.getBoundingClientRect();
          return { dots: dots.length, lines: box.querySelectorAll("path.perf-lately").length, labels: labels.length,
            gap: Math.min(...labels.map((label) => x(label).left)) - x(dots[0]).right }; })()""")
        self.assertEqual((seen["dots"], seen["lines"], seen["labels"]), (1, 1, 2))
        self.assertTrue(0 < seen["gap"] < 20, seen["gap"])

    def test_a_reading_of_more_than_seven_days_says_how_many(self):
        # The first games ran 250 turns in 39 minutes, the last 180 in 13: three
        # times faster a game and 2.2 times a turn.
        days = [("2026-12-12", [13] * 24), ("2026-12-22", [12, 12, 12])]
        rows = played("2026-08-01", [39, 39, 39], turns=250) + [row for day, minutes in days for row in played(day, minutes)]
        record = control_times.record(rows, 18000.0)
        page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-control-")) / "index.html"
        self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
        page.write_text(performance_page.fill(PAGE, {"control": record}), encoding="utf-8")
        dev = pages_draw_test.browser(self)
        pages_draw_test.opened(dev, page.as_uri(), 1280)
        labels, says, note, began = dev.evaluate("""(() => { const box = document.getElementById("perf-control"), of = (name) => [...box.querySelectorAll(name)].map((node) => node.textContent);
          return [of(".perf-tile-label"), of(".perf-tile-say"), document.getElementById("perf-control-note").textContent, of(".perf-tile-clock").pop()]; })()""")
        self.assertEqual((labels[:2], says[0]), (["A game, last 11 days", "A turn, last 11 days"], "27 games · Dec 12–22"))
        self.assertEqual(began, "now 3.0x faster a game, 2.2x a turn")
        self.assertIn("or of the days it takes to hold 50 games, four weeks at most", note)

    def test_games_against_mods_are_a_line_and_a_tile_once_they_are_the_newer(self):
        usual = [row for day in ("2026-12-13", "2026-12-14", "2026-12-15") for row in played(day, [12, 13, 14])]
        against = lambda *days: [{**row, "rival_mods": ["rhai-5"], **{key: row[key].replace("civvis-", "civvis-t12-") for key in ("tag", "game")}}
                                 for day in days for row in played(day, [16, 17, 18])]
        dev = pages_draw_test.browser(self)

        def look(modded: list[dict], width: int) -> dict:
            record = control_times.record(usual + modded, 18000.0, against=control_times.mods_faced(modded, {}))
            page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-control-")) / "index.html"
            self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
            page.write_text(performance_page.fill(PAGE, {"control": record}), encoding="utf-8")
            pages_draw_test.opened(dev, page.as_uri(), width)
            return dev.evaluate("""(() => { const box = document.getElementById("perf-control"), of = (name) => [...box.querySelectorAll(name)].map((node) => node.textContent);
              const now = [...box.querySelectorAll("text.perf-now")].map((node) => node.getBoundingClientRect()), edge = document.getElementById("perf-control-plot").getBoundingClientRect();
              return { say: document.getElementById("perf-control-say").textContent, lines: [...box.querySelectorAll("path.perf-mods")].map((path) => path.getAttribute("d").split("L").length),
                key: !document.getElementById("perf-control-mods").hidden, ends: of("text.perf-now"), labels: of(".perf-tile-label"), says: of(".perf-tile-say"), clocks: of(".perf-tile-clock"),
                values: of(".perf-tile-value"), note: document.getElementById("perf-control-note").textContent,
                apart: now.every((one, i) => now.every((other, k) => k <= i || Math.abs(one.top - other.top) >= 13)), inside: now.every((one) => one.right <= edge.right + 1),
                rows: [...box.querySelectorAll("#perf-control-table tbody tr")].map((row) => [row.cells[0].textContent, row.cells[7].textContent]) }; })()""")

        for width in (1280, 320):
            seen = look(against("2026-12-14", "2026-12-16", "2026-12-17"), width)
            self.assertEqual((seen["lines"], seen["key"], seen["apart"], seen["inside"]), ([3], True, True, True), width)
            self.assertTrue(seen["say"].endswith(" Against AI mods it now takes 17.0 min."), seen["say"])
            self.assertEqual((seen["labels"][2], seen["values"][2], seen["clocks"][2], seen["says"][2]), ("Against AI mods", "17.0 min", "5.67 s a turn", "9 games \u00b7 Dec 14\u201317 \u00b7 Lv 8"))
            # The first tile is of games that stopped, and says so.
            self.assertEqual((seen["values"][0], seen["says"][0]), ("13.0 min", "9 games \u00b7 Dec 13\u201315, none since"))
            self.assertEqual(sorted(seen["ends"]), ["13.0 min", "17.0 min"])
            self.assertIn("The orange line is the same median for the games against an AI mod ELO Rankings rates, Dec 14\u201317; no other figure counts them.", seen["note"])
            self.assertEqual(seen["rows"][:4], [["2026-12-17", "Lv 8 \u00b7 AI mods"], ["2026-12-16", "Lv 8 \u00b7 AI mods"], ["2026-12-15", "Lv 8"], ["2026-12-14", "Lv 8"]])
        # Older than the rest they are a line and no headline; and with none
        # the part is as it was.
        older = look(against("2026-12-13", "2026-12-14"), 1280)
        self.assertEqual((older["lines"], older["labels"][2], older["ends"]), ([2], "Newest day", ["13.0 min", "13.0 min"]))
        self.assertNotIn("AI mods", older["say"])
        self.assertNotIn("none since", older["says"][0])
        none = look([], 1280)
        self.assertEqual((none["lines"], none["key"], none["labels"][2]), ([], False, "Newest day"))
        self.assertNotIn("orange", none["note"])

    def test_busy_games_are_rings_that_say_they_are_not_counted(self):
        usual = [row for date in range(8, 17) for row in played(f"2026-12-{date:02d}", [12, 13, 14, 15])]
        shared = [run(f"civvis-20261216T{hour}0000Z", f"2026-12-16T{hour}:40:00Z", load=3.4) for hour in range(10, 22)]
        dev = pages_draw_test.browser(self)
        for rows, rings in ((usual, 0), (usual + shared, 1)):
            page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-control-")) / "index.html"
            self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
            page.write_text(performance_page.fill(PAGE, {"control": control_times.record(rows, 18000.0)}), encoding="utf-8")
            pages_draw_test.opened(dev, page.as_uri(), 1280)
            drawn, named, note, tile = dev.evaluate("""(() => { const box = document.getElementById("perf-control");
              return [box.querySelectorAll("circle.perf-busy").length, !document.getElementById("perf-control-busy").hidden,
                document.getElementById("perf-control-note").textContent, box.querySelector(".perf-tile-value").textContent]; })()""")
            self.assertEqual((drawn, named, tile), (rings, bool(rings), "13.0 min"))
            self.assertEqual("The rings are the median of 12 games" in note, bool(rings))

    def test_no_figure_is_written_into_the_page_and_none_of_it_is_markup(self):
        text = html.unescape(re.sub(r"<[^>]+>", " ", re.sub(r"<!--.*?-->", "", SECTION, flags=re.S)))
        self.assertIsNone(re.search(r"\d", text), re.findall(r".{0,20}\d.{0,20}", text)[:3])
        for unsafe in ("innerHTML", "insertAdjacentHTML", "outerHTML", "document.write"):
            self.assertNotIn(unsafe, SCRIPT)
        # A day becomes part of a date, so it is checked for its shape first.
        self.assertIn("const DAY_ISO = /^\\d{4}-\\d{2}-\\d{2}$/;", SCRIPT)
        self.assertIn("DAY_ISO.test(String(d.day)) && three(d.p)", SCRIPT)

    def test_the_words_are_few_and_what_it_counts_is_closed(self):
        # Operator 2026-11-24: "there is too much text on pages ... should be
        # a more visual experience. some text ok. just not too much."
        lines = re.findall(r'<p class="rank-sub">(.*?)</p>', SECTION, flags=re.S)
        self.assertEqual(len(lines), 1)
        self.assertLessEqual(len(html.unescape(lines[0]).split()), 35)
        self.assertIn('<details class="fine">\n          <summary>How it is counted</summary>', SECTION)
        self.assertNotRegex(SECTION, r"<details[^>]*\sopen")
        counted = SECTION[SECTION.index('<details class="fine">'):]
        self.assertLess(counted.index('id="perf-control-note"'), counted.index("</details>"))
        # The write-up and the games themselves are a press away.
        self.assertIn("https://civvis.ai/github/blob/main/docs/CONTROL_GAME_TIME.md", SECTION)
        self.assertTrue((ROOT / "docs/CONTROL_GAME_TIME.md").is_file())
        self.assertIn("https://civvis.ai/github/blob/ledger/results.jsonl", SECTION)


class StoodStill(unittest.TestCase):
    """Since when a time has got no faster. On 2026-12-23 the page read "2.9x
    faster in 20 weeks, halving every 13 weeks" over six weeks of no change."""

    @staticmethod
    def weeks(*middles: float, games: int = 9) -> list[tuple[str, float]]:
        """A week of games for each of `middles`, oldest first, the newest
        ending on 2026-12-22: a game a day and some, a tenth either way."""
        newest, times = datetime.date(2026, 12, 22), []
        for back, middle in enumerate(reversed(middles)):
            for game in range(games):
                day = newest - datetime.timedelta(days=7 * back + game % 7)
                times.append((day.isoformat(), middle * (0.9 + 0.2 * game / (games - 1))))
        return times

    def test_it_is_from_the_week_no_later_one_beat(self):
        self.assertEqual(control_times.still(self.weeks(1300, 800, 790, 810, 780)), {"since": "2026-11-25", "low": 780, "high": 810})
        # A better week long ago is no reason to call the rest slower.
        self.assertEqual(control_times.still(self.weeks(1300, 700, 790, 810, 780))["since"], "2026-11-25")

        # Three whole weeks are long enough, and two are not.
        self.assertEqual(control_times.still(self.weeks(1300, 800, 790, 810))["since"], "2026-12-02")

    def test_a_time_still_falling_a_short_rest_and_a_whole_record_have_none(self):
        for held in (self.weeks(1300, 1100, 950, 800, 700), self.weeks(1300, 1300, 800, 790), self.weeks(800, 790, 810, 780), []):
            self.assertIsNone(control_times.still(held))

    def test_a_slow_drift_is_no_rest(self):
        # Four parts in a hundred a week: no two neighbours stand apart.
        self.assertIsNone(control_times.still(self.weeks(*(1000 * 0.96 ** week for week in range(8)), games=60)))

    def test_a_week_of_few_games_neither_ends_it_nor_counts(self):
        times = [(day, seconds) for day, seconds in self.weeks(1300, 800, 900, 810, 780) if not "2026-12-02" <= day <= "2026-12-08"]
        self.assertEqual(control_times.still([*times, ("2026-12-03", 5000), ("2026-12-04", 5000)]), {"since": "2026-11-25", "low": 780, "high": 810})

    def test_a_slower_week_ends_it_only_beyond_luck(self):
        # The week before the newest was 8 parts in a hundred slower: five
        # games of each could be luck, and two hundred are not.
        self.assertEqual(control_times.still(self.weeks(1300, 800, 800, 864, 800, games=5))["since"], "2026-11-27")
        self.assertIsNone(control_times.still(self.weeks(1300, 800, 800, 864, 800, games=200)))

    def test_the_page_says_it_for_a_game_and_for_a_turn(self):
        rows = [row for day, took, turns in (
            ("2026-10-20", 30, 200), ("2026-10-27", 28, 200), ("2026-11-20", 14, 200), ("2026-11-27", 13, 180), ("2026-12-04", 13.5, 190),
            ("2026-12-11", 13.8, 200), ("2026-12-18", 13.2, 190)) for row in played(day, [took - 0.4, took - 0.2, took, took + 0.2, took + 0.4], turns=turns)]
        record = control_times.record(rows, 18000.0)
        self.assertEqual(record["still"]["game"], {"since": "2026-11-20", "low": 780, "high": 840})
        self.assertEqual(record["still"]["turn"]["since"], "2026-11-20")
        dev = pages_draw_test.browser(self)
        with tempfile.TemporaryDirectory() as scratch:
            page = pathlib.Path(scratch) / "page.html"
            said = []
            for control in (record, {**record, "still": {"game": None, "turn": None}}):
                page.write_text(re.sub(r'(<script type="application/json" id="performance-data">).*?(</script>)', lambda m: m[1] + json.dumps({"control": control}) + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
                pages_draw_test.opened(dev, page.as_uri(), 1280)
                for measure in ("game", "turn"):
                    said.append(dev.evaluate("""(() => { document.querySelector('#perf-control-measure [data-measure="%s"]').click();
                        return document.getElementById("perf-control-say").innerText; })()""" % measure))
        self.assertEqual(said, [
            "No faster since Nov 20: each week\u2019s median game has taken 13.0 to 14.0 min.",
            "No faster since Nov 20: each week\u2019s median turn has taken 4.14 to 4.33 s.",
            "The median game is 2.2x as fast as when the record began.",
            "The median turn is 2.1x as fast as when the record began.",
        ])


if __name__ == "__main__":
    unittest.main()
