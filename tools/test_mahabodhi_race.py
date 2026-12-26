"""The Mahabodhi race reads from live logs when a rival finished the wonder ahead of our seat."""

from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import mahabodhi_race as race  # noqa: E402
import rhai_war_fit  # noqa: E402

OFFER = {"t": race.WONDER, "c": 200}
BUILT = {"type": race.WONDER, "x": 1, "y": 1}


def _city(cid: int, *, offer=False, built=False) -> dict:
    return {"id": cid, "x": cid, "y": 0, "buildable": [{"t": "BUILDING_MONUMENT"}] + ([OFFER] if offer else []),
            "wonders": [BUILT] if built else []}


def _game(turns: dict[int, list[dict]], tag="g") -> dict:
    """`turns`: our cities on each turn, in order."""
    return {"tag": tag, "width": 74, "whole": True,
            "frames": [{"kind": "state", "turn": turn, "cities": cities, "rivals": []}
                       for turn, cities in sorted(turns.items())]}


def _span(first: int, last: int, cities) -> dict[int, list[dict]]:
    return {turn: cities(turn) for turn in range(first, last + 1)}


class Offer(unittest.TestCase):
    def test_a_game_that_never_offered_it_is_no_race(self):
        self.assertIsNone(race.offer(_game(_span(1, 120, lambda turn: [_city(1)]))))

    def test_our_build_ends_it_as_ours(self):
        game = _game(_span(60, 120, lambda turn: [_city(1, offer=70 <= turn < 93, built=turn >= 93)]))
        self.assertEqual(race.offer(game), {"tag": "g", "offered": 70, "end": "ours", "turn": 93})

    def test_a_rivals_finish_is_the_turn_after_the_last_offer(self):
        game = _game(_span(60, 130, lambda turn: [_city(1, offer=80 <= turn <= 105), _city(2)]))
        self.assertEqual(race.offer(game), {"tag": "g", "offered": 80, "end": "rival", "turn": 106})

    def test_an_offer_that_misses_a_frame_and_comes_back_is_still_open(self):
        listed = lambda turn: 80 <= turn <= 105 and turn not in (90, 101)  # noqa: E731
        game = _game(_span(60, 130, lambda turn: [_city(1, offer=listed(turn))]))
        self.assertEqual(race.offer(game)["turn"], 106)
        self.assertEqual(race.offer(game)["end"], "rival")

    def test_an_offer_that_leaves_with_its_city_is_no_finish(self):
        def cities(turn):
            return ([_city(1, offer=turn >= 80)] if turn < 100 else []) + [_city(2)]
        game = _game(_span(60, 130, cities))
        self.assertEqual(race.offer(game), {"tag": "g", "offered": 80, "end": "open", "turn": 130})

    def test_a_city_lost_after_the_finish_does_not_undo_it(self):
        def cities(turn):
            return ([_city(1, offer=80 <= turn <= 105)] if turn < 117 else []) + [_city(2)]
        game = _game(_span(60, 130, cities))
        self.assertEqual(race.offer(game), {"tag": "g", "offered": 80, "end": "rival", "turn": 106})

    def test_an_offer_gone_at_the_very_end_of_the_log_is_open(self):
        game = _game(_span(60, 107, lambda turn: [_city(1, offer=80 <= turn <= 105)]))
        self.assertEqual(race.offer(game), {"tag": "g", "offered": 80, "end": "open", "turn": 107})
        game = _game(_span(60, 106 + race.SETTLED_TURNS, lambda turn: [_city(1, offer=80 <= turn <= 105)]))
        self.assertEqual(race.offer(game)["end"], "rival")


class Curve(unittest.TestCase):
    def test_our_builds_and_open_offers_leave_the_count_without_a_finish(self):
        offers = [{"turn": 82, "end": "rival"}, {"turn": 85, "end": "ours"},
                  {"turn": 101, "end": "rival"}, {"turn": 122, "end": "ours"},
                  {"turn": 140, "end": "open"}]
        curve = race.curve(offers, marks=(80, 90, 110, 150))
        self.assertEqual(curve[80], 0.0)
        self.assertAlmostEqual(curve[90], 20.0)            # one of five
        self.assertAlmostEqual(curve[110], 100 * (1 - 0.8 * (1 - 1 / 3)))   # then one of three
        self.assertAlmostEqual(curve[150], curve[110])

    def test_the_settings_curve_rises_evenly_over_its_turns(self):
        drawn = race.set_curve(65, 82, 120, marks=(81, 82, 101, 120, 150))
        self.assertEqual(drawn[81], 0.0)
        self.assertAlmostEqual(drawn[82], 65 / 39)
        self.assertAlmostEqual(drawn[101], 65 * 20 / 39)
        self.assertEqual(drawn[120], 65.0)
        self.assertEqual(drawn[150], 65.0)


class Setting(unittest.TestCase):
    def test_it_reads_the_setting_the_deity_profile_passes(self):
        self.assertIsNotNone(race.setting(), "the whole-game profile sets --rival-mahabodhi")
        share, first, last = race.setting()
        self.assertTrue(0 < share <= 100 and first <= last)
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "profiles.py"
            source.write_text('args = ("--rival-statue", "100:89-116",\n  "--rival-mahabodhi", "70:80-110")\n')
            self.assertEqual(race.setting(source), (70, 80, 110))
            source.write_text('args = ("--rival-statue", "100:89-116")\n')
            self.assertIsNone(race.setting(source))


def _write(root: Path, tag: str, summary: dict, states: list[dict]) -> None:
    run = root / "runs" / tag
    run.mkdir(parents=True)
    (run / "summary.json").write_text(json.dumps(summary))
    (run / "events.jsonl").write_text("".join(json.dumps(state) + "\n" for state in states))


def _summary(**changes) -> dict:
    body = {"difficulty": "DIFFICULTY_DEITY", "rival_mods": ["rhai-5"],
            "seat": {"players": 6, "size": "MAPSIZE_SMALL"}}
    body.update(changes)
    return body


class Report(unittest.TestCase):
    def ledger(self, root: Path) -> None:
        def frames(cities):
            return _game(_span(1, 130, cities))["frames"]
        _write(root, "ours", _summary(), frames(lambda t: [_city(1, offer=70 <= t < 93, built=t >= 93)]))
        _write(root, "theirs", _summary(rival_mods=["rhai"]), frames(lambda t: [_city(1, offer=80 <= t <= 105)]))
        _write(root, "never", _summary(), frames(lambda t: [_city(1)]))
        _write(root, "prince", _summary(difficulty="DIFFICULTY_PRINCE"),
               frames(lambda t: [_city(1, offer=80 <= t <= 90)]))
        _write(root, "stock", _summary(rival_mods=[]), frames(lambda t: [_city(1, offer=80 <= t <= 90)]))

    def test_it_reads_both_rhai_versions_at_deity_and_prints_the_curve(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.ledger(root)
            kept = rhai_war_fit.wanted
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                result = race.report(root)
            self.assertIs(rhai_war_fit.wanted, kept, "the other tool's selection is put back")
            self.assertEqual(result["games"], 3)
            self.assertEqual(sorted(row["end"] for row in result["offers"]), ["ours", "rival"])
            self.assertEqual(result["curve"][110], 100.0)
            self.assertEqual(result["curve"][100], 0.0)
            text = out.getvalue()
            self.assertIn("offered to our seat in 2", text)
            self.assertIn("a rival finished it first in 1: turns [106]", text)
            self.assertIn("--rival-mahabodhi", text)

    def test_an_empty_ledger_says_how_to_fill_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "runs").mkdir()
            with self.assertRaises(SystemExit) as stopped:
                race.report(Path(tmp))
            self.assertIn("live_ledger.py pull", str(stopped.exception))


if __name__ == "__main__":
    unittest.main()
