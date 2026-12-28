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


def _row(seed: int, who: str | None, built: int | None, *, end=200, founded=False, kind="game") -> dict:
    row = {"kind": kind, "seed": seed, "turn": end, "founded_religion": founded}
    if who:
        row["mahabodhi_temple"] = who
    if built is not None:
        row["mahabodhi_built_turn"] = built
    return row


def _rows(path: Path, rows: list[dict]) -> Path:
    path.write_text("".join(json.dumps(row) + "\n" for row in [{"kind": "header"}] + rows))
    return path


class Simulated(unittest.TestCase):
    def test_it_reads_our_seats_row_of_every_game(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = _rows(Path(tmp) / "rows.jsonl", [
                _row(1, "rival", 95),
                _row(1, "ours", 95, kind="rival"),     # the builder's own row: not ours
                _row(2, "ours", 77, founded=True),
                _row(3, None, None, end=140),
                _row(4, "minor", 120),
                _row(5, "rival", None, end=131),       # stood only on the last turn
            ])
            games = race.simulated([path])
        self.assertEqual([(g["seed"], g["end"], g["turn"]) for g in games],
                         [(1, "rival", 95), (2, "ours", 77), (3, "open", 140), (4, "rival", 120),
                          (5, "rival", 131)])
        self.assertEqual([g["founded"] for g in games], [False, True, False, False, False])
        self.assertEqual([g["has_fields"] for g in games], [True, True, False, True, True])

    def test_sooner_is_zero_for_one_curve_and_signed_for_two(self):
        def group(turns, n_open):
            return ([{"turn": turn, "end": "rival"} for turn in turns]
                    + [{"turn": 200, "end": "open"}] * n_open)
        same = group([90, 100, 110], 3)
        self.assertAlmostEqual(race.sooner(same, same), 0.0)
        early, late = group(range(60, 80), 2), group(range(120, 140), 2)
        self.assertGreater(race.sooner(early, late), race.LIMIT)
        self.assertLess(race.sooner(late, early), -race.LIMIT)
        self.assertAlmostEqual(race.sooner(early, late), -race.sooner(late, early))
        self.assertEqual(race.sooner(group([], 4), group([], 3)), 0.0)

    def test_won_counts_decided_races(self):
        offers = [{"end": "ours"}, {"end": "rival"}, {"end": "rival"}, {"end": "open"}]
        self.assertEqual(race.won(offers), (1, 3))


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
            self.assertNotIn("simulated", text)

    def test_a_simulated_batch_is_printed_beside_the_live_curve(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.ledger(root)
            rows = _rows(root / "rows.jsonl",
                         [_row(seed, "rival", 100 + seed % 10) for seed in range(30)]
                         + [_row(100 + seed, "ours", 77, founded=True) for seed in range(6)]
                         + [_row(200 + seed, "rival", 108, founded=True) for seed in range(6)])
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                result = race.report(root, [rows])
            text = out.getvalue()
            self.assertIn("42 simulated games; our seat founded a religion in 12", text)
            self.assertIn("our seat founded: we built it in 6, median turn 77; a rival in 6; nobody in 0",
                          text)
            self.assertIn("races our seat won: live 1 of 2, simulated 6 of 12 where it founded", text)
            self.assertIn("simulated, our seat founded", text)
            # Our six builds on turn 77 leave the count; every game left ends in a rival's.
            self.assertEqual(result["simulated"][110], 100.0)
            self.assertAlmostEqual(result["simulated"][100], 100 * 3 / 36)
            self.assertEqual(result["simulated_founded"][110], 100.0)
            self.assertEqual(set(result["sooner"]), {"in every simulated game", "where our seat founded"})
            self.assertIn("standard errors", text)

    def test_rows_without_the_fields_are_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.ledger(root)
            old = _rows(root / "old.jsonl", [_row(seed, None, None) for seed in range(5)])
            with contextlib.redirect_stdout(io.StringIO()), self.assertRaises(SystemExit) as stopped:
                race.report(root, [old])
            self.assertIn("mahabodhi_built_turn", str(stopped.exception))
            empty = _rows(root / "empty.jsonl", [])
            with contextlib.redirect_stdout(io.StringIO()), self.assertRaises(SystemExit) as stopped:
                race.report(root, [empty])
            self.assertIn("no game row", str(stopped.exception))

    def test_an_empty_ledger_says_how_to_fill_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "runs").mkdir()
            with self.assertRaises(SystemExit) as stopped:
                race.report(Path(tmp))
            self.assertIn("live_ledger.py pull", str(stopped.exception))


if __name__ == "__main__":
    unittest.main()
