#!/usr/bin/env python3
"""A rating run plays, and then refits, every fit the site shows."""

import json
import pathlib
import re
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import elo_run  # noqa: E402
import hosted_games  # noqa: E402
import strategy_elo_history as history  # noqa: E402


def scope(step: list) -> str:
    """The published file a rater command writes, by its scope arguments."""
    if "--setup" in step:
        return "strategy_elo_" + step[step.index("--setup") + 1].replace("-", "_")
    return "strategy_elo_no_diplo" if "--no-diplo" in step else "strategy_elo"


def count(step: list, flag: str) -> int:
    return int(step[step.index(flag) + 1]) if flag in step else 0


class RatingRun(unittest.TestCase):
    def test_every_published_fit_is_played_and_refitted(self):
        published = {path.stem for path, _ in history.FITS}
        self.assertEqual({scope(step) for step in elo_run.plays("x", 4, 1)}, published)
        self.assertEqual([scope(step) for step in elo_run.fits(4)].count("strategy_elo"), 1)
        self.assertEqual({scope(step) for step in elo_run.fits(4)}, published)

    def test_every_table_is_played_under_the_label_and_a_quarter_is_a_quarter(self):
        full, quarter = elo_run.plays("x", 1, 1), elo_run.plays("x", 4, 1)
        for flag in ("--add-games", "--add-rung-games", "--add-bonus-games"):
            self.assertEqual(sum(count(s, flag) for s in full), 4 * sum(count(s, flag) for s in quarter))
        for step in full:
            self.assertEqual(step[step.index("--run") + 1], "x")

    def test_every_setup_seats_as_many_players(self):
        steps = [step for step in elo_run.plays("x", 1, 1) if "--setup" in step and "--add-games" in step]
        self.assertEqual({(step[1][:-len(step[1].lstrip("abcdefghijklmnopqrstuvwxyz"))], count(step, "--add-games"))
                          for step in steps}, {("continents", 720), ("pangaea", 2160)})

    def test_every_setup_meets_the_upper_rungs(self):
        # A six-player setup's Prince reference wins nothing, so a fit without
        # them says only that our agents stand above it.
        source = (elo_run.ROOT / "src/strategies.rs").read_text(encoding="utf-8")
        for step in elo_run.plays("x", 1, 1):
            if "--setup" in step and "--add-games" in step:
                rungs = step[step.index("--rungs") + 1].split(",")
                self.assertEqual(rungs, ["emperor", "immortal", "deity"])
                self.assertEqual(count(step, "--add-rung-games"), 240)
                for rung in rungs:
                    self.assertIn(f'("{rung}"', source)

    def test_the_site_s_columns_rate_the_strategies_with_bonuses(self):
        steps = elo_run.bonus_plays("x", 1, 1)
        self.assertEqual([step for step in elo_run.plays("x", 1, 1) if "--add-bonus-games" in step], steps)
        self.assertEqual([scope(step) for step in steps], [f"strategy_elo_{name}" for name in elo_run.WITH_BONUSES])
        # Those the page reads its four columns at, its nearest fit for the duel.
        page = (elo_run.ROOT / "beta/elo_page.py").read_text(encoding="utf-8")
        columns = re.findall(r'"(\w+)"', re.search(r"^SCOREBOARD = \((.*)\)", page, re.M)[1])
        self.assertEqual(columns[:3], elo_run.WITH_BONUSES[:3])
        self.assertIn(f'"{columns[3]}": ("duel", "{elo_run.WITH_BONUSES[3]}")', page)
        # A step seats every strategy 120 times with it, whoever many sit down.
        self.assertEqual({(step[1], count(step, "--add-bonus-games")) for step in steps},
                         {("continents6", 240), ("continents6-no-diplo", 240), ("continents6-no-diplo-religion", 240),
                          ("pangaea2-no-religion", 720)})

    def test_the_rater_knows_every_setup_and_flag(self):
        source = (elo_run.ROOT / "src/bin/strategy_elo.rs").read_text(encoding="utf-8")
        steps = elo_run.plays("x", 1, 1) + elo_run.fits(1)
        # The rater ignores a flag it does not know, and fits: a typo would not fail.
        for flag in {arg for step in steps for arg in step if arg.startswith("--")}:
            self.assertIn(f'"{flag}"', source)
        everything = "".join(p.read_text(encoding="utf-8") for p in (elo_run.ROOT / "src").rglob("strateg*.rs"))
        for step in steps:
            if "--setup" in step:
                self.assertRegex(everything, re.escape(f'"{step[step.index("--setup") + 1]}"'))



class OnGitHubsRunners(unittest.TestCase):
    """`play --hosted`: the listed tables in batches, and their rows in the logs."""

    @staticmethod
    def stretch(series: str, first: int, games: int, *shape: str) -> list:
        return [*shape, "--series", series, "--start-seed", str(first), "--games", str(games)]

    def test_batches_hold_every_table_once_and_need_one_runner(self):
        most = int(hosted_games.MOST_SECONDS_A_RUNNER / hosted_games.PROGRAMS["strategy_elo"].seconds_a_game)
        stretches = [self.stretch("pool", 100, most - 10), self.stretch("deity", 9000, 2 * most + 30)]
        todo = elo_run.batches(stretches, hosted_games.MOST_SECONDS_A_RUNNER)
        self.assertEqual([sum(map(hosted_games.games_of, batch)) for batch in todo], [most, most, most, 20])
        seeds = [int(hosted_games.value_of(args, "--start-seed")) + game for batch in todo for args in batch
                 for game in range(hosted_games.games_of(args))]
        self.assertEqual(seeds, [*range(100, 90 + most), *range(9000, 9030 + 2 * most)])
        for batch in todo:
            games = sum(map(hosted_games.games_of, batch))
            seconds = hosted_games.PROGRAMS["strategy_elo"].seconds_a_game
            self.assertEqual(hosted_games.runners_for(games, seconds)[1], 1)
        self.assertEqual(elo_run.batches([], 60), [])

    def test_a_table_goes_to_the_log_its_fit_reads(self):
        logs = {elo_run.log_of(step).name for step in elo_run.plays("x", 4, 1)}
        self.assertEqual(logs, {f"{path.stem}_games.jsonl" for path, _ in history.FITS})

    def test_a_run_logs_what_it_lacks_and_can_be_repeated(self):
        lines = {"--no-diplo": " ".join(self.stretch("deity", 50, 3, "--no-diplo", "--run", "x")),
                 "pangaea2": " ".join(self.stretch("pool", 7, 2, "--setup", "pangaea2", "--run", "x"))}
        sent = []

        def run(command, **_):
            said = "c0ffee\n" if "rev-parse" in command else next(
                line for word, line in lines.items() if word in command) + "\n"
            return subprocess.CompletedProcess(command, 0, said, "")

        def play_all(runs, commit, program):
            sent.append((commit, program, len(runs)))
            for args in runs:
                first, series = int(hosted_games.value_of(args, "--start-seed")), hosted_games.value_of(args, "--series")
                pathlib.Path(hosted_games.value_of(args, "--out")).write_text("".join(
                    json.dumps({"kind": "pool" if series == "pool" else "lone", "rung": series,
                                "index": first + game, "seed": first + game}) + "\n"
                    for game in range(hosted_games.games_of(args))), encoding="utf-8")

        with tempfile.TemporaryDirectory() as folder, mock.patch.object(elo_run, "ROOT", pathlib.Path(folder)), \
                mock.patch.object(elo_run.subprocess, "run", run), \
                mock.patch.object(hosted_games, "play_all", play_all), mock.patch("builtins.print"):
            data = pathlib.Path(folder) / "data"
            data.mkdir()
            old = json.dumps({"kind": "lone", "rung": "deity", "index": 51, "seed": 51, "run": "x"}) + "\n"
            (data / "strategy_elo_no_diplo_games.jsonl").write_text(old, encoding="utf-8")
            for _ in range(2):
                elo_run.play_hosted([["--no-diplo", "--run", "x"], ["--setup", "pangaea2", "--run", "x"]])
            kept = lambda name: [json.loads(line)["index"]  # noqa: E731
                                 for line in (data / name).read_text(encoding="utf-8").splitlines()]
            self.assertEqual(kept("strategy_elo_no_diplo_games.jsonl"), [51, 50, 52])
            self.assertEqual(kept("strategy_elo_pangaea2_games.jsonl"), [7, 8])
        self.assertEqual(sent, [("c0ffee", "strategy_elo", 2)] * 2)

    def test_a_rung_two_steps_want_is_played_once(self):
        listed = iter([self.stretch("deity", 50, 90), self.stretch("deity", 50, 360)])

        def run(command, **_):
            said = "c0ffee" if "rev-parse" in command else " ".join(next(listed))
            return subprocess.CompletedProcess(command, 0, said + "\n", "")

        with mock.patch.object(elo_run.subprocess, "run", run), mock.patch("builtins.print"), \
                mock.patch.object(elo_run, "add_to_log"), \
                mock.patch.object(elo_run.pathlib.Path, "read_text", return_value=""), \
                mock.patch.object(hosted_games, "play_all") as play_all:
            elo_run.play_hosted([["--run", "x"], ["--run", "x", "--rungs", "deity"]])
        (runs, _), _ = play_all.call_args
        self.assertEqual([hosted_games.games_of(args) for args in runs], [360])

    def test_the_rater_reads_what_is_sent(self):
        source = (elo_run.ROOT / "src/bin/strategy_elo.rs").read_text(encoding="utf-8")
        for flag in ("--list", "--series", "--start-seed", "--games", "--jobs"):
            self.assertIn(f'"{flag}"', source)

if __name__ == "__main__":
    unittest.main()
