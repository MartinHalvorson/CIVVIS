#!/usr/bin/env python3
"""The strengths Game Elo forecasts with are read off the published logs."""

import json
import pathlib
import random
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from game_elo import form  # noqa: E402
import strategy_elo_history as history  # noqa: E402


def tables(strengths: dict, run: str, games: int, rng: random.Random) -> list[dict]:
    """Games between everybody, each won as often as these strengths say."""
    names, log = list(strengths), []
    for _ in range(games):
        seats = rng.sample(names, len(names))
        weights = [10 ** (strengths[name] / 400) for name in seats]
        log.append({"kind": "pool", "rung": "prince", "run": run, "seats": seats,
                    "winner": rng.choices(range(len(seats)), weights)[0]})
    return log


class Form(unittest.TestCase):
    def test_the_file_is_what_the_logs_say(self):
        self.assertEqual(form.main(["--check"]), 0, "run python3 tools/game_elo/form.py")

    def test_every_published_setup_has_one(self):
        logs = {f"strategy_elo{log}" for log, _, _ in form.SETUPS.values()}
        self.assertEqual(logs, {path.stem for path, _ in history.FITS})
        for name, setup in json.loads(form.OUT.read_text(encoding="utf-8")).items():
            self.assertEqual(setup["elo"]["stock"], 1000.0, name)

    def test_it_follows_an_agent_that_changed_and_leaves_one_that_did_not(self):
        rng = random.Random(7)
        before = {"stock": 1000, "steady": 1300, "better": 1200}
        log = tables(before, "1", 800, rng) + tables({**before, "better": 1500}, "2", 800, rng)
        now = form.form(log)
        self.assertAlmostEqual(now["steady"], 1300, delta=60)
        self.assertGreater(now["better"], 1420)

    def test_only_even_tables_between_agents_count(self):
        log = tables({"stock": 1000, "one": 1200}, "1", 200, random.Random(3))
        uneven = [{**game, "rung": "deity", "winner": 0} for game in log] + [{**game, "kind": "lone"} for game in log]
        self.assertEqual(form.form(log), form.form(log + uneven))


if __name__ == "__main__":
    unittest.main()
