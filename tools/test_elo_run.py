#!/usr/bin/env python3
"""A rating run plays, and then refits, every fit the site shows."""

import pathlib
import re
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import elo_run  # noqa: E402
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
        for flag in ("--add-games", "--add-rung-games"):
            self.assertEqual(sum(count(s, flag) for s in full), 4 * sum(count(s, flag) for s in quarter))
        for step in full:
            self.assertEqual(step[step.index("--run") + 1], "x")

    def test_every_setup_seats_as_many_players(self):
        steps = [step for step in elo_run.plays("x", 1, 1) if "--setup" in step]
        self.assertEqual({(step[1][:-len(step[1].lstrip("abcdefghijklmnopqrstuvwxyz"))], count(step, "--add-games"))
                          for step in steps}, {("continents", 720), ("pangaea", 2160)})

    def test_every_setup_meets_the_upper_rungs(self):
        # A six-player setup's Prince reference wins nothing, so a fit without
        # them says only that our agents stand above it.
        source = (elo_run.ROOT / "src/strategies.rs").read_text(encoding="utf-8")
        for step in elo_run.plays("x", 1, 1):
            if "--setup" in step:
                rungs = step[step.index("--rungs") + 1].split(",")
                self.assertEqual(rungs, ["emperor", "immortal", "deity"])
                self.assertEqual(count(step, "--add-rung-games"), 240)
                for rung in rungs:
                    self.assertIn(f'("{rung}"', source)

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


if __name__ == "__main__":
    unittest.main()
