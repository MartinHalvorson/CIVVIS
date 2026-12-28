"""The war fit reads rival-turns out of live logs and fits the chairs' terms on them."""

from __future__ import annotations

import contextlib
import gzip
import io
import json
import math
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import rhai_war_fit as fit  # noqa: E402


def _summary(**changes) -> dict:
    body = {"difficulty": "DIFFICULTY_DEITY", "rival_mods": ["rhai-5"],
            "seat": {"players": 6, "size": "MAPSIZE_SMALL"}, "last_turn": 60}
    body.update(changes)
    return body


def _state(turn: int, *, ours=((10, 10),), rivals=()) -> dict:
    return {"kind": "state", "turn": turn, "military": 100,
            "cities": [{"id": i, "x": x, "y": y} for i, (x, y) in enumerate(ours)],
            "rivals": list(rivals)}


def _rival(player: int, *, at_war=False, cities=(), units=(), state="DIPLO_STATE_UNFRIENDLY",
           military=300) -> dict:
    return {"player": player, "at_war": at_war, "diplomatic_state": state, "military": military,
            "cities": [{"id": 100 + i, "x": x, "y": y} for i, (x, y) in enumerate(cities)],
            "units": [{"combat": 20, "x": x, "y": y} for x, y in units]}


def _write(root: Path, tag: str, summary: dict, states: list[dict], *, gz=False) -> None:
    run = root / "runs" / tag
    run.mkdir(parents=True)
    (run / "summary.json").write_text(json.dumps(summary))
    text = "".join(json.dumps(state) + "\n" for state in states)
    if gz:
        with gzip.open(run / "events.jsonl.gz", "wt") as handle:
            handle.write(text)
    else:
        (run / "events.jsonl").write_text(text)


class Distance(unittest.TestCase):
    def test_odd_rows_sit_half_a_tile_east(self):
        self.assertEqual(fit.hexdist((0, 0), (0, 1), 74), 1)
        self.assertEqual(fit.hexdist((0, 0), (-1, 1), 74), 1)
        self.assertEqual(fit.hexdist((0, 0), (1, 1), 74), 2)
        self.assertEqual(fit.hexdist((3, 1), (4, 2), 74), 1)
        self.assertEqual(fit.hexdist((10, 10), (17, 10), 74), 7)

    def test_the_grid_wraps_east_to_west(self):
        self.assertEqual(fit.hexdist((0, 5), (73, 5), 74), 1)
        self.assertEqual(fit.hexdist((1, 5), (72, 5), 74), 3)
        self.assertEqual(fit.hexdist((0, 5), (73, 5), 84), 11)


class Games(unittest.TestCase):
    def test_only_six_player_deity_games_against_rhai_of_forty_turns(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            long = [_state(turn, rivals=[_rival(1)]) for turn in range(1, 61)]
            _write(root, "kept", _summary(), long, gz=True)
            _write(root, "prince", _summary(difficulty="DIFFICULTY_PRINCE"), long)
            _write(root, "duel", _summary(seat={"players": 2}), long)
            _write(root, "stock", _summary(rival_mods=[]), long)
            _write(root, "older", _summary(rival_mods=["rhai"]), long)
            _write(root, "probe", _summary(diagnostic=True), long)
            _write(root, "short", _summary(), long[:30])
            self.assertEqual([game["tag"] for game in fit.games(root)], ["kept"])

    def test_a_continuation_is_joined_to_its_game(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _write(root, "game", _summary(), [_state(t, rivals=[_rival(1)]) for t in range(1, 31)])
            _write(root, "game-cont1", _summary(),
                   [_state(t, rivals=[_rival(1, at_war=t >= 50)]) for t in range(30, 61)])
            (game,) = fit.games(root)
            self.assertEqual(game["tag"], "game")
            self.assertEqual([frame["turn"] for frame in game["frames"]], list(range(1, 61)))
            rows, marks = fit.rival_turns(game)
            self.assertEqual(marks["first_war"], 50)
            self.assertEqual(sum(row["war"] for row in rows), 1)
            self.assertEqual(len(rows), 49)  # turns 1 to 49 at peace; 49 is the war's
            self.assertTrue(game["whole"] and marks["whole"])

    def test_a_continuation_alone_is_no_game_from_its_start(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _write(root, "late-cont1", _summary(),
                   [_state(t, rivals=[_rival(1, at_war=t >= 90)]) for t in range(48, 120)])
            (game,) = fit.games(root)
            self.assertEqual(game["tag"], "late")
            self.assertFalse(game["whole"])
            rows, marks = fit.rival_turns(game)
            self.assertFalse(marks["whole"], "its first war may have come before the log")
            self.assertEqual(sum(row["war"] for row in rows), 1, "its turns still count")


class RivalTurns(unittest.TestCase):
    def game(self) -> dict:
        frames = []
        for turn in range(1, 46):
            cities = [(15, 10)] if turn >= 12 else []          # five tiles from ours, seen at 12
            units = [(11, 10), (12, 11), (30, 30)] if turn >= 18 else []
            rivals = [_rival(1, at_war=turn >= 20, cities=cities, units=units)] if turn >= 10 else []
            if turn >= 15:
                rivals.append(_rival(2, state="DIPLO_STATE_DECLARED_FRIEND", cities=[(40, 30)]))
            frames.append(_state(turn, rivals=rivals))
        return {"tag": "g", "width": 74, "frames": frames}

    def test_a_row_is_a_turn_at_peace_and_says_whether_war_came_next(self):
        rows, marks = fit.rival_turns(self.game())
        first = [row for row in rows if row["rival"] == 1]
        self.assertEqual([row["turn"] for row in first], list(range(10, 20)))
        self.assertEqual([row["war"] for row in first], [False] * 9 + [True])
        self.assertEqual(marks["first_war"], 20)
        self.assertEqual(marks["met"], {1: 10, 2: 15})

    def test_it_counts_what_the_log_holds(self):
        rows, marks = fit.rival_turns(self.game())
        by_turn = {row["turn"]: row for row in rows if row["rival"] == 1}
        self.assertIsNone(by_turn[11]["tiles"], "no city of theirs seen yet")
        self.assertEqual(by_turn[12]["tiles"], 5)
        self.assertEqual(by_turn[17]["soldiers"], 0)
        self.assertEqual(by_turn[18]["soldiers"], 2, "the third stands far from our city")
        self.assertEqual(marks["near"], {1: (12, "theirs")})
        friend = [row for row in rows if row["rival"] == 2]
        self.assertTrue(all(row["friend"] and row["tiles"] > 15 for row in friend))
        self.assertFalse(any(row["also"] for row in friend if row["turn"] < 20))
        self.assertTrue(all(row["also"] for row in friend if row["turn"] >= 20))

    def test_a_rival_inside_its_peace_treaty_cannot_declare(self):
        frames = [_state(turn, rivals=[_rival(1, at_war=20 <= turn < 30 or turn >= 45)])
                  for turn in range(10, 50)]
        rows, marks = fit.rival_turns({"tag": "g", "width": 74, "frames": frames})
        treaty = [row["turn"] for row in rows if row["treaty"]]
        self.assertEqual(treaty, list(range(30, 30 + fit.TREATY_TURNS)))
        self.assertFalse(any(fit.free(row) for row in rows if row["treaty"]))
        self.assertTrue(all(fit.free(row) for row in rows if not row["treaty"]))
        self.assertEqual([row["turn"] for row in rows if row["war"]], [19, 44])
        self.assertEqual(marks["wars_100"], 2)

    def test_a_gap_in_the_log_is_not_a_next_turn(self):
        game = self.game()
        game["frames"] = [frame for frame in game["frames"] if not 14 <= frame["turn"] <= 19]
        rows, _ = fit.rival_turns(game)
        self.assertEqual([row["turn"] for row in rows if row["rival"] == 1], [10, 11, 12])
        self.assertFalse(any(row["war"] for row in rows))


class Fit(unittest.TestCase):
    #: (rows, wars) of each cell and what sets it apart from the first.
    CELLS = (((1000, 5), {}), ((1000, 20), {"tiles": 9}), ((1000, 10), {"tiles": None}),
             ((500, 25), {"soldiers": 6}), ((1000, 8), {"also": True}), ((1000, 2), {"turn": 100}))

    def rows(self) -> list[dict]:
        out = []
        for index, ((count, wars), change) in enumerate(self.CELLS):
            for i in range(count):
                row = {"game": f"g{(index * 7 + i) % 23}", "turn": 40, "tiles": 30, "soldiers": 0,
                       "also": False, "friend": False, "war": i < wars}
                row.update(change)
                out.append(row)
        # A friend and a rival inside a peace treaty cannot declare: left out of the fit.
        out += [{"game": "g0", "turn": 40, "tiles": 3, "soldiers": 4, "also": True,
                 "friend": True, "war": False}] * 300
        out += [{"game": "g1", "turn": 40, "tiles": 3, "soldiers": 4, "also": True,
                 "friend": False, "treaty": True, "war": False}] * 300
        return out

    def test_each_term_is_the_step_in_log_odds_its_cell_shows(self):
        fitted = fit.fit(self.rows())
        logit = lambda rows, wars: math.log(wars / (rows - wars))  # noqa: E731
        base = logit(1000, 5)
        want = {"bias": base, "near": logit(1000, 20) - base, "unseen": logit(1000, 10) - base,
                "soldiers": logit(500, 25) - base, "also": logit(1000, 8) - base,
                "middle": logit(1000, 2) - base}
        self.assertEqual(list(fitted), [name for name, _ in fit.TERMS])
        for name, value in want.items():
            self.assertAlmostEqual(fitted[name][0], value, places=5, msg=name)
            self.assertGreater(fitted[name][1], 0.0, name)
            self.assertLess(fitted[name][1], 1.5, name)

    def test_the_features_are_the_chairs_own(self):
        row = {"tiles": 15, "soldiers": 2, "also": True, "turn": 76}
        self.assertEqual(fit.features(row), [1.0, 1.0, 0.0, 0.5, 1.0, 1.0])
        row = {"tiles": 16, "soldiers": 9, "also": False, "turn": 151}
        self.assertEqual(fit.features(row), [1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
        row = {"tiles": None, "soldiers": 0, "also": False, "turn": 75}
        self.assertEqual(fit.features(row), [1.0, 0.0, 1.0, 0.0, 0.0, 0.0])


class Chairs(unittest.TestCase):
    def test_it_reads_the_constants_the_chairs_roll_with(self):
        terms = fit.chair_terms()
        self.assertEqual(list(terms), [name for name, _ in fit.TERMS] + ["seen"])
        self.assertLess(terms["bias"], -4.0)
        self.assertGreater(terms["near"], 0.0)
        self.assertLess(terms["middle"], 0.0)
        self.assertGreaterEqual(terms["seen"], 1.0)

    def test_the_bands_and_the_caps_are_the_engines(self):
        source = (fit.REPO / "src" / "rival_war_pace.rs").read_text()
        self.assertIn("pub const BOND_BANDS: [u32; 5] = [30, 60, 90, 120, 150];", source)
        self.assertEqual([high for _, high in fit.BANDS[:-1]], [30, 60, 90, 120, 150])
        self.assertIn(f"const SOLDIER_TILES: i32 = {fit.SOLDIER_TILES};", source)
        self.assertIn(f"const SOLDIER_CAP: usize = {fit.SOLDIER_CAP};", source)
        self.assertIn("pub const RHAI_NEAR_TILES: i32 = 15;", source)
        self.assertIn("const RHAI_MIDDLE_TURNS: (u32, u32) = (76, 150);", source)

    def test_a_renamed_constant_stops_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "rival_war_pace.rs"
            source.write_text("const RHAI_BIAS: f64 = -5.0;\n")
            with self.assertRaises(SystemExit) as stopped:
                fit.chair_terms(source)
            self.assertIn("RHAI_NEAR", str(stopped.exception))


class Report(unittest.TestCase):
    def test_it_prints_the_tables_and_the_terms_beside_the_chairs(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for index in range(6):
                states = []
                for turn in range(1, 61):
                    near = _rival(1, at_war=turn >= 30 + index, cities=[(14, 10)])
                    far = _rival(2, at_war=turn >= 55 and index < 2, cities=[(50, 30)])
                    states.append(_state(turn, rivals=[near, far] if turn >= 5 else []))
                _write(root, f"game{index}", _summary(), states)
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                result = fit.report(root)
            self.assertEqual(result["games"], 6)
            self.assertEqual(result["wars"], 8)
            self.assertEqual(result["first_war_pct"][30], 100 / 6)
            self.assertEqual(result["first_war_pct"][45], 100.0)
            self.assertEqual(set(result["fit"]) | {"seen"}, set(result["chairs"]))
            self.assertIsNone(result["wars_by_100"], "no game reached turn 100")
            self.assertEqual(result["soldiers_near_by_band"][:2], [0.0, 0.0])
            text = out.getvalue()
            self.assertIn("6 live six-player Deity games against RHAI", text)
            self.assertIn("5 and under", text)
            self.assertIn("the chairs", text)

    def test_an_empty_ledger_says_how_to_fill_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "runs").mkdir()
            with self.assertRaises(SystemExit) as stopped:
                fit.report(Path(tmp))
            self.assertIn("live_ledger.py pull", str(stopped.exception))


if __name__ == "__main__":
    unittest.main()
