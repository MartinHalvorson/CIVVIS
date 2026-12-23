#!/usr/bin/env python3
"""The fitted victory clocks: the record of the fit, the table the engine reads, and the fit itself.

The first half needs no numpy and so runs wherever the tools tests run. It holds the checked-in
table to the checked-in record and the record to what the write-up says of it. The second half
fits clocks to made-up games whose answer is known, and is skipped where numpy is missing.
"""
import json
import math
import os
import re
import sys
import unittest

TOOLS = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(TOOLS)
sys.path.insert(0, os.path.join(TOOLS, "victory_clock_fit"))

import emit  # noqa: E402

try:
    import numpy as np
except ImportError:  # the fit itself needs numpy; the record's checks do not
    np = None

RECORD = os.path.join(TOOLS, "victory_clock_fit", "clock_model.json")
ACCELERATION = os.path.join(TOOLS, "victory_clock_fit", "acceleration.json")
FRESH = os.path.join(TOOLS, "victory_clock_fit", "fresh.json")
TABLE = os.path.join(REPO, "src", "ai", "advanced", "victory_portfolio", "clock_model.rs")
READINGS = os.path.join(REPO, "src", "ai", "advanced", "victory_portfolio", "learned_clock.rs")
# The site's table at another size, speed or difficulty: scored, never fitted on, and not
# published to. And on another map or with victories switched off, where the fit is published.
OTHER_TABLES = ("site-4p", "site-8p", "site-standard", "site-deity")
SAME_TABLE = ("site-pangaea", "site-islands", "site-no-diplomatic", "site-no-religious-diplomatic")


def record():
    with open(RECORD) as handle:
        return json.load(handle)


def turns(model, readings, offset):
    """`Model::turns` in learned_clock.rs, in plain Python."""
    inputs = []
    for slot, reading in enumerate(model["index"]):
        value = readings[reading] if math.isfinite(readings[reading]) else 0.0
        value = min(max(value, model["low"][slot]), model["high"][slot])
        inputs.append((value - model["mean"][slot]) / model["scale"][slot])
    answer = model["bias"] + sum(w * x for w, x in zip(model["linear"], inputs))
    for row, weight in zip(model["hidden"], model["out"]):
        answer += weight * math.tanh(row[-1] + sum(w * x for w, x in zip(row, inputs)))
    return max(math.exp(min(max(answer, -8.0), 12.0)) - offset, 0.0)


def squeezed(text):
    """Rust source with the layout rustfmt chooses taken out: no blank space, and no comma
    before a closing bracket."""
    return re.sub(r",([\]}])", r"\1", re.sub(r"\s+", "", text))


class RecordTest(unittest.TestCase):
    def test_the_table_is_the_record_written_out(self):
        with open(TABLE) as handle:
            table = handle.read()
        self.assertEqual(squeezed(table), squeezed(emit.rust(record()["models"])))

    def test_the_regimes_are_the_engines_in_its_order(self):
        with open(READINGS) as handle:
            source = handle.read()
        names = re.findall(r'Self::\w+ => "(\w+)",', source.split("const fn name(self)")[1].split("}")[0])
        self.assertEqual(names, emit.REGIMES)
        self.assertEqual(record()["regimes"], emit.REGIMES)

    def test_every_recorded_row_gives_the_recorded_answer(self):
        rec = record()
        self.assertGreaterEqual(len(rec["checks"]), 20)
        for check in rec["checks"]:
            model = rec["models"][check["regime"]]
            got = turns(model, check["readings"], rec["log_offset"])
            self.assertAlmostEqual(got, check["turns"], delta=1e-9 * (1 + check["turns"]), msg=check["regime"])

    def test_every_road_the_games_were_won_by_has_a_fitted_clock(self):
        models = record()["models"]
        for regime in emit.REGIMES:
            self.assertIn(regime, sorted(models))
            model = models[regime]
            width = len(model["index"])
            for key in ("low", "high", "mean", "scale", "linear"):
                self.assertEqual(len(model[key]), width, (regime, key))
            self.assertEqual(len(model["hidden"]), len(model["out"]), regime)
            self.assertTrue(all(len(row) == width + 1 for row in model["hidden"]), regime)
            self.assertTrue(all(scale > 0 for scale in model["scale"]), regime)

    def test_the_fitted_clocks_beat_the_forecasters_on_the_games_held_out(self):
        """What the write-up says of the fit, read off the record it cites."""
        held = record()["held_out"]
        before, after = held["before"], held["after"]
        self.assertGreaterEqual(held["games"], 500)
        # The winner's own clock: about a third of the miss, and there to be read.
        self.assertLess(after["winner_mean"], 0.4 * before["winner_mean"])
        self.assertLess(after["winner_unpriced"], 0.02)
        self.assertGreater(before["winner_unpriced"], 0.5)
        for road, scores in after["roads"].items():
            self.assertLess(scores["mean"], 0.55 * before["roads"][road]["mean"], road)
        # The soonest clock on the table against the turn the game really ended.
        table_before, table_after = before["phases"]["all"], after["phases"]["all"]
        self.assertLess(table_after["mean"], 0.65 * table_before["mean"])
        self.assertGreater(table_after["right"], 2.5 * table_before["right"])
        self.assertLess(abs(table_after["bias"]), 4.0)
        self.assertGreater(table_before["bias"], 10.0)
        for phase, scores in after["phases"].items():      # at every stage of a game
            if scores["n"] >= 50:
                self.assertLess(scores["mean"], before["phases"][phase]["mean"], phase)
        # Both gains are outside what another draw of held-out games would give.
        for key in ("winner_mean", "soonest_mean"):
            self.assertGreater(held["interval"][key]["gain"][0], 5.0, key)
            self.assertLess(held["interval"][key]["after"][1], held["interval"][key]["before"][0], key)
        # The price: a seat that did not win has a clock on every road now, and some of
        # those had run out when the game ended.
        for road in ("science", "culture", "religious", "diplomatic"):
            late = after["losers"][road]
            self.assertLess(late["early"], 0.11, road)
            self.assertTrue(5.0 <= late["by"] <= 13.0, road)

    def test_the_table_is_small(self):
        with open(TABLE) as handle:
            numbers = re.findall(r"-?\d+\.\d+(?:e-?\d+)?", handle.read())
        self.assertLess(8 * len(numbers), 10_000)

    def test_the_table_held_on_games_played_on_a_later_engine(self):
        """`score.py --write` on games played after the fit, when main had moved under it:
        what the table took off the held-out games it took off these."""
        with open(FRESH) as handle:
            fresh = json.load(handle)["site"]
        held = record()["held_out"]
        self.assertGreaterEqual(fresh["games"], 200)
        self.assertGreater(fresh["seeds"][0], 20261222101799)     # past every seed fitted on
        before, after = fresh["before"], fresh["after"]
        self.assertLess(after["winner_mean"], 0.4 * before["winner_mean"])
        self.assertLess(abs(after["winner_mean"] - held["after"]["winner_mean"]), 1.0)
        self.assertLess(after["winner_unpriced"], 0.02)
        for road in ("science", "culture", "religious", "diplomatic"):
            self.assertLess(after["roads"][road]["mean"], 0.55 * before["roads"][road]["mean"], road)
        soonest, was = after["phases"]["all"], before["phases"]["all"]
        self.assertLess(soonest["mean"], 0.65 * was["mean"])
        self.assertLess(abs(soonest["mean"] - held["after"]["phases"]["all"]["mean"]), 1.0)
        self.assertLess(abs(soonest["bias"]), 4.0)
        self.assertGreater(was["bias"], 10.0)
        self.assertGreater(soonest["right"], 2.5 * was["right"])
        for key in ("winner_mean", "soonest_mean"):
            self.assertGreater(fresh["interval"][key]["gain"][0], 5.0, key)

    def test_a_seats_own_acceleration_adds_nothing_to_its_clock(self):
        """The acceleration study's record, as the write-up reads it."""
        with open(ACCELERATION) as handle:
            study = json.load(handle)
        self.assertEqual(study["fields"], ["site"])
        self.assertGreaterEqual(study["held_out_games"], 500)
        grew = study["persistence"]
        # Economies accelerate, and faster than the 1.5 power the forecaster expects.
        self.assertTrue(2.0 <= grew["science"]["past"] <= grew["science"]["future"] <= 2.5)
        # A seat ahead of the table does not stay ahead, except in tourism.
        for name in ("science", "production", "culture"):
            self.assertLess(abs(grew[name]["correlation"]), 0.15, name)
            self.assertLess(abs(grew[name]["lifetime_correlation"]), 0.15, name)
        self.assertGreater(grew["tourism"]["correlation"], 0.3)
        # And telling the clocks about it moves none of them by a quarter of a turn.
        shipped = study["clocks"]["shipped"]
        for other in ("no_lifetime", "recent"):
            clocks = study["clocks"][other]
            self.assertLess(abs(clocks["winner_mean"] - shipped["winner_mean"]), 0.25, other)
            self.assertLess(abs(clocks["soonest_mean"] - shipped["soonest_mean"]), 0.25, other)
            for road, miss in clocks["roads"].items():
                self.assertLess(abs(miss - shipped["roads"][road]), 0.25, (other, road))

    def test_the_fit_is_published_only_at_the_table_it_was_made_at(self):
        """A fit is of one table. At every other size, speed and difficulty it was checked at it
        was no closer than the forecaster on the winner's own clock or on the table's soonest,
        so the engine publishes it at the fitted table and nowhere else."""
        rec = record()
        self.assertEqual(rec["fitted_on"], ["site"])
        self.assertEqual(rec["table"], {"seats": 6, "speed": "online", "turn_limit": 250,
                                        "difficulty": "prince"})
        with open(READINGS) as handle:
            source = handle.read()
        self.assertIn(f"const FITTED_SEATS: usize = {rec['table']['seats']};", source)
        self.assertIn(f"const FITTED_TURN_LIMIT: f64 = {rec['table']['turn_limit']}.0;", source)
        self.assertIn(f"const FITTED_DIFFICULTY: &str = \"{rec['table']['difficulty']}\";", source)
        for field in OTHER_TABLES:
            scores = rec["held_out"]["by_field"][field]
            before, after = scores["before"], scores["after"]
            worse = max(after["winner_mean"] - before["winner_mean"],
                        after["phases"]["all"]["mean"] - before["phases"]["all"]["mean"])
            self.assertGreater(worse, 1.0, field)
        # The road that is lost at each: Religion on four seats and at Standard speed,
        # Science at Deity. And the eight-seat table's soonest clock.
        for field, road in (("site-4p", "religious"), ("site-standard", "religious"),
                            ("site-deity", "science")):
            scores = rec["held_out"]["by_field"][field]
            self.assertGreater(scores["after"]["roads"][road]["mean"],
                               1.3 * scores["before"]["roads"][road]["mean"], field)
        eight = rec["held_out"]["by_field"]["site-8p"]
        self.assertLess(eight["after"]["winner_mean"], eight["before"]["winner_mean"])
        self.assertGreater(eight["after"]["phases"]["all"]["mean"], eight["before"]["phases"]["all"]["mean"])

    def test_the_fit_holds_on_another_map_and_with_victories_switched_off(self):
        """Which is why neither is a reason to fall back on the forecaster."""
        rec = record()
        for field in SAME_TABLE:
            self.assertGreaterEqual(rec["corpus"][field]["games"], 100, field)
            scores = rec["held_out"]["by_field"][field]
            before, after = scores["before"], scores["after"]
            self.assertLess(after["winner_mean"], 0.6 * before["winner_mean"], field)
            self.assertLess(after["phases"]["all"]["mean"], 0.7 * before["phases"]["all"]["mean"], field)
            self.assertGreater(after["phases"]["all"]["right"], before["phases"]["all"]["right"], field)

    def test_another_pool_of_agents_is_read_by_the_site_tables_habits(self):
        """The screen's seats are random draws of genes, not the roster. Their winner's clock
        is still closer than the forecaster's, and the table's soonest clock runs early: the
        fit expects a seat to finish the way a roster agent would."""
        scores = record()["held_out"]["by_field"]["screen"]
        before, after = scores["before"], scores["after"]
        self.assertLess(after["winner_mean"], before["winner_mean"])
        self.assertGreater(after["phases"]["all"]["mean"], before["phases"]["all"]["mean"])
        self.assertLess(after["phases"]["all"]["bias"], -10.0)

    def test_the_record_is_strict_json(self):
        """The engine's tests read the record too, and their parser takes no bare NaN."""
        def refuse(name):
            raise AssertionError(f"the record holds a bare {name}")
        with open(RECORD) as handle:
            json.load(handle, parse_constant=refuse)
        self.assertEqual(emit.plain({"mean": float("nan"), "rows": [1.5, float("inf")]}),
                         {"mean": None, "rows": [1.5, None]})

    def test_a_written_number_is_never_a_named_constant(self):
        self.assertNotEqual(emit.rounded(math.log(2)), float(f"{math.log(2):.6g}"))
        self.assertEqual(emit.rounded(1.23456789), 1.23457)
        self.assertEqual(emit.literal(emit.rounded(-0.0)), "0.0")
        self.assertEqual(emit.literal(1e-05), "1.0e-5")
        self.assertEqual(emit.literal(12.0), "12.0")


@unittest.skipIf(np is None, "the fit needs numpy")
class FitTest(unittest.TestCase):
    def games(self, seed, rows=6000):
        """Made-up rows whose real clock is known: log(turns + 3) = 4 + 0.5 a - 0.3 b + noise,
        most of them cut short by a game that ended first."""
        rng = np.random.default_rng(seed)
        x = rng.normal(size=(rows, 3))
        truth = 4.0 + 0.5 * x[:, 0] - 0.3 * x[:, 1]
        y = truth + 0.1 * rng.logistic(size=rows)
        cut = truth + rng.normal(0.0, 0.3, size=rows)
        obs = y <= cut
        return x, np.where(obs, y, cut), obs, truth

    def test_a_censored_fit_finds_the_clock_the_rows_were_made_from(self):
        import fitting
        x, y, obs, truth = self.games(3)
        self.assertLess(obs.mean(), 0.6)
        model = fitting.fit_regime(x, y, obs, censored_weight=1.0, hidden=0)
        miss = np.abs(fitting.log_turns(model, x) - truth)
        self.assertLess(float(np.median(miss)), 0.03)
        self.assertAlmostEqual(model["sigma"], 0.1, delta=0.03)
        # Winners alone are the rows that finished early: a clock fitted to them runs short.
        short = fitting.fit_regime(x, y, obs, censored_weight=0.0, hidden=0)
        self.assertLess(float(np.mean(fitting.log_turns(short, x) - truth)), -0.02)

    def test_the_network_reads_a_bend_a_straight_line_cannot(self):
        import fitting
        rng = np.random.default_rng(5)
        x = rng.normal(size=(8000, 2))
        truth = 4.0 + 0.6 * np.abs(x[:, 0])
        y = truth + 0.05 * rng.logistic(size=len(x))
        obs = np.ones(len(x), dtype=bool)
        line = fitting.fit_regime(x, y, obs, censored_weight=1.0, hidden=0)
        net = fitting.fit_regime(x, y, obs, censored_weight=1.0, hidden=8, epochs=60)
        line_miss = float(np.mean(np.abs(fitting.log_turns(line, x) - truth)))
        net_miss = float(np.mean(np.abs(fitting.log_turns(net, x) - truth)))
        self.assertLess(net_miss, 0.5 * line_miss)

    def test_the_written_model_answers_as_the_fit_did(self):
        import fitting
        x, y, obs, _ = self.games(7, rows=3000)
        model = emit.tidy(fitting.fit_regime(x, y, obs, censored_weight=0.1, hidden=4, epochs=20))
        for row, answer in zip(x[:25], fitting.turns(model, x[:25])):
            self.assertAlmostEqual(turns(model, list(row), 3.0), float(answer), delta=1e-9 * (1 + answer))

    def test_the_likeliest_of_several_starts_is_kept(self):
        import fitting
        x, y, obs, _ = self.games(5, rows=3000)
        bent = y + np.where(obs, 0.4 * np.tanh(2.0 * x[:, 2]), 0.0)
        model = fitting.fit_regime(x, bent, obs, censored_weight=1.0, hidden=4, epochs=20, seeds=(1, 2, 3))
        self.assertEqual(sorted(model["likelihood"]), ["1", "2", "3"])
        self.assertEqual(model["likelihood"][str(model["seed"])], max(model["likelihood"].values()))
        one = fitting.fit_regime(x, bent, obs, censored_weight=1.0, hidden=4, epochs=20, seed=model["seed"])
        self.assertEqual(one["hidden"], model["hidden"])

    def test_a_fit_over_two_tables_is_refused(self):
        import fit
        from types import SimpleNamespace
        games = [{"players": 6, "speed": "online", "limit": 250, "difficulty": "prince"}] * 3
        one = SimpleNamespace(games=games)
        self.assertEqual(fit.table(one, [True] * 3),
                         {"seats": 6, "speed": "online", "turn_limit": 250, "difficulty": "prince"})
        two = SimpleNamespace(games=games + [{"players": 4, "speed": "online", "limit": 250,
                                              "difficulty": "prince"}])
        self.assertEqual(fit.table(two, [True] * 3 + [False])["seats"], 6)
        with self.assertRaises(SystemExit):
            fit.table(two, [True] * 4)

    def test_the_games_a_weight_is_chosen_on_are_not_the_games_held_out(self):
        import corpus
        seeds = np.arange(20261222100000, 20261222104000)
        held, aside = corpus.held_out(seeds), corpus.set_aside(seeds)
        self.assertAlmostEqual(aside.mean(), 0.2, delta=0.03)
        # Independent of the hold-out: about a fifth of either side of it.
        self.assertAlmostEqual(aside[held].mean(), aside[~held].mean(), delta=0.05)
        self.assertTrue((corpus.set_aside(seeds[::-1])[::-1] == aside).all())

    def test_held_out_games_are_chosen_by_seed(self):
        import corpus
        seeds = np.arange(20261222100000, 20261222101000)
        held = corpus.held_out(seeds)
        self.assertTrue(0.25 < held.mean() < 0.35)
        self.assertTrue((corpus.held_out(seeds[::-1])[::-1] == held).all())


if __name__ == "__main__":
    unittest.main()
