"""Tests for the Hot Seat early war report."""

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))

import hotseat_early_wars as wars  # noqa: E402


def city(i, x, walls=0):
    return dict(id=i, x=x, y=6, max_wall_damage=walls)


def frame(turn, **changes):
    rival = dict(player=0, at_war=turn >= 12, military=300,
                 units=[dict(x=73, y=6, combat=20)], cities=[city(11, 18)])
    base = dict(kind="state", turn=turn, rivals=[rival], military=100,
                units=[dict(x=2, y=6, ranged=5)], cities=[city(5, 0, 100), city(6, 18)])
    return {**base, **changes}


def read(*events):
    return list(wars.openings(events, {1, 3}, 74))


class EarlyWars(unittest.TestCase):
    def test_prewar_prediction_wraps_and_does_not_follow_the_loss(self):
        after = [frame(t, cities=[city(5, 0)]) for t in range(12, 33)]
        after[0]["rivals"][0].update(military=5, units=[dict(x=18, y=6, combat=10)])
        row, = read(frame(11), *after)
        self.assertEqual((row["front"], row["basis"], row["walls"]), (5, "unit", True))
        self.assertEqual((row["nearby"], row["guards"], row["power_ratio"]), (1, 1, 3))
        self.assertIs(row["any_lost"], True)
        self.assertIs(row["front_lost"], False)

    def test_fallback_uses_only_prewar_cities_and_unknown_stays_unknown(self):
        before = frame(11, military=0)
        rival = before["rivals"][0]
        rival["units"] = [dict(x=0, y=6, combat=0), dict(x=0, y=6, combat=5, embarked=True)]
        row, = read(before, frame(12))
        self.assertEqual((row["basis"], row["front"], row["walls"]), ("city", 6, False))
        self.assertIsNone(row["power_ratio"])
        rival["cities"] = []
        row, = read(before, frame(12, cities=[]))
        self.assertIsNone(row["front"])
        self.assertIsNone(row["front_lost"])
        self.assertIs(row["any_lost"], True)

    def test_skip_other_controlled_seats_our_orders_first_contact_and_missing_turns(self):
        for t in (11, 12):
            self.assertFalse(read(frame(11), frame(12), dict(kind="war", target=0, turn=t)))
        self.assertFalse(read(frame(11, rivals=[]), frame(12)))
        self.assertFalse(read(frame(10), frame(12)))
        self.assertFalse(list(wars.openings([frame(11), frame(12)], {0, 1}, 74)))
        self.assertFalse(read(frame(11), frame(12, rivals=[])))
        self.assertFalse(read(frame(11), frame(11, rivals=[]), frame(12, cities=[])))

    def test_censored_follow_up_never_counts_as_survival(self):
        row, = read(frame(11), frame(12), frame(32))
        self.assertTrue(row["gap"])
        self.assertIsNone(row["any_lost"])
        self.assertIsNone(row["front_lost"])
        row, = read(frame(11), frame(12), frame(32, cities=[city(6, 18)]))
        self.assertTrue(row["gap"])
        self.assertIs(row["front_lost"], True)

    def test_last_turn_included_and_next_turn_excluded(self):
        events = [frame(t) for t in range(11, 33)]
        row, = read(*events, frame(33, cities=[]))
        self.assertFalse(row["gap"])
        self.assertIs(row["any_lost"], False)
        row, = read(*events, frame(32, cities=[]))
        self.assertIs(row["front_lost"], True)

    def test_report_reads_config_and_counts_a_game_once(self):
        with tempfile.TemporaryDirectory() as root:
            run = Path(root) / "match"
            seat = run / "match-p3"
            seat.mkdir(parents=True)
            (run / "config.json").write_text(json.dumps(dict(HotseatSeats=[3], MapSize="MAPSIZE_SMALL")))
            (seat / "events.jsonl").write_text("".join(json.dumps(frame(t)) + "\n" for t in [11, 12]))
            with patch.object(sys, "argv", ["wars", "--rows", str(run), str(run)]), \
                    contextlib.redirect_stdout(io.StringIO()) as output:
                wars.main()
            row = json.loads(output.getvalue())
            self.assertEqual((row["seat"], row["rival"], row["turn"]), (3, 0, 12))
            with contextlib.redirect_stdout(io.StringIO()) as output:
                wars.report([row])
            self.assertIn("Early wars observed 1, with follow-up gaps 1", output.getvalue())
            self.assertEqual(output.getvalue().splitlines()[2].split(), ["all", "1", "-", "-"])


if __name__ == "__main__":
    unittest.main()
