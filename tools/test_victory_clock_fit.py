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
TABLE = os.path.join(REPO, "src", "ai", "advanced", "victory_portfolio", "clock_model.rs")
READINGS = os.path.join(REPO, "src", "ai", "advanced", "victory_portfolio", "learned_clock.rs")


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

    def test_the_fitted_clocks_beat_the_published_ones_on_the_games_held_out(self):
        """What the write-up says of the fit, read off the record it cites."""
        held = record()["held_out"]
        before, after = held["before"], held["after"]
        self.assertGreaterEqual(held["games"], 200)
        # The winner's own clock: closer by half, and there to be read.
        self.assertLess(after["winner_mean"], 0.5 * before["winner_mean"])
        self.assertLess(after["winner_unpriced"], 0.1)
        self.assertGreater(before["winner_unpriced"], 0.3)
        # The soonest clock on the table against the turn the game really ended.
        self.assertLess(after["phases"]["all"]["mean"], 0.75 * before["phases"]["all"]["mean"])
        self.assertGreater(after["phases"]["all"]["right"], 2 * before["phases"]["all"]["right"])
        self.assertLess(abs(after["phases"]["all"]["bias"]), 5.0)
        for field, scores in held["by_field"].items():
            self.assertLess(scores["after"]["winner_mean"], scores["before"]["winner_mean"], field)
            self.assertLess(scores["after"]["phases"]["all"]["mean"],
                            scores["before"]["phases"]["all"]["mean"], field)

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

    def test_held_out_games_are_chosen_by_seed(self):
        import corpus
        seeds = np.arange(20261222100000, 20261222101000)
        held = corpus.held_out(seeds)
        self.assertTrue(0.25 < held.mean() < 0.35)
        self.assertTrue((corpus.held_out(seeds[::-1])[::-1] == held).all())


if __name__ == "__main__":
    unittest.main()
