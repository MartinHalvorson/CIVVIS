#!/usr/bin/env python3
"""The strengths Game Elo forecasts with are read off the published logs."""

import json
import math
import pathlib
import random
import statistics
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
            self.assertEqual(statistics.median(setup["elo"].values()), form.MIDDLE_ELO, name)

    def test_it_follows_an_agent_that_changed_and_leaves_one_that_did_not(self):
        rng = random.Random(7)
        before = {"stock": 1000, "steady": 1300, "better": 1200}
        log = tables(before, "1", 800, rng) + tables({**before, "better": 1500}, "2", 800, rng)
        now = form.form(log)
        self.assertAlmostEqual(now["steady"] - now["stock"], 300, delta=60)
        self.assertGreater(now["better"] - now["stock"], 420)

    def test_an_agent_that_gets_worse_does_not_move_the_others(self):
        # The site's own rival has a number on this scale and no games in these logs.
        rng = random.Random(9)
        before = {"stock": 1000, "one": 1450, "two": 1500, "three": 1550, "four": 1600}
        log = tables(before, "1", 1500, rng)
        then, now = form.form(log), form.form(log + tables({**before, "stock": 400}, "2", 1500, rng))
        self.assertLess(now["stock"], then["stock"] - 100)
        for name in ("one", "two", "three", "four"):
            self.assertAlmostEqual(now[name], then[name], delta=45, msg=name)

    def test_only_even_tables_between_agents_count(self):
        log = tables({"stock": 1000, "one": 1200}, "1", 200, random.Random(3))
        uneven = [{**game, "rung": "deity", "winner": 0} for game in log] + [{**game, "kind": "lone"} for game in log]
        self.assertEqual(form.form(log), form.form(log + uneven))

    def test_the_placings_behind_the_winner_count_for_less_than_the_win(self):
        # "one" wins every table, so only the placings tell the other two apart.
        log = [{"kind": "pool", "rung": "prince", "run": "1", "seats": ["stock", "one", "two"], "winner": 1}] * 60
        ahead = [{**game, "finish": [0.0, 1.0, 0.5]} for game in log]
        level = [{**game, "finish": [0.25, 1.0, 0.25]} for game in log]
        wins, placed, tied = form.form(log), form.form(ahead), form.form(level)
        self.assertEqual(wins["two"], wins["stock"])
        self.assertEqual(tied["two"], tied["stock"])
        self.assertGreater(placed["two"], placed["stock"] + 100)
        self.assertGreater(placed["one"], placed["two"])

    def test_a_table_that_does_not_say_how_it_finished_counts_by_its_winner(self):
        log = tables({"stock": 1000, "one": 1200, "two": 1100}, "1", 200, random.Random(3))
        self.assertEqual(form.form(log), form.form([{**game, "finish": [None] * 3} for game in log]))

    def test_the_placings_make_a_few_tables_say_more(self):
        # Games as they were measured to be: a strength shows whole in who wins, and by
        # `SHOWS` in the order of the others.
        rng, true = random.Random(11), {"stock": 1000, "one": 1300, "two": 1150, "three": 900, "four": 1250}
        off = {"wins": 0.0, "placings": 0.0}
        for _ in range(25):
            log = []
            for game in tables(true, "1", 60, rng):
                seats, winner = game["seats"], game["seats"][game["winner"]]
                luck = {seat: form.SHOWS * true[seat] / form.PER_LOGIT - math.log(-math.log(rng.random())) for seat in seats}
                order = [winner, *sorted(set(seats) - {winner}, key=luck.get, reverse=True)]
                log.append({**game, "finish": [1 - order.index(seat) / (len(seats) - 1) for seat in seats]})
            for how, told in (("placings", log), ("wins", [{**game, "finish": None} for game in log])):
                now = form.form(told)
                off[how] += sum((now[seat] - true[seat]) ** 2 for seat in true)
        self.assertLess(off["placings"], off["wins"])


if __name__ == "__main__":
    unittest.main()
