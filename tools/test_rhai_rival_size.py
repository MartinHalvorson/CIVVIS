"""The rival size tool reads how big live RHAI rivals are and sets simulated chairs beside them."""

from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import rhai_rival_size as size  # noqa: E402


def _rival(cities: int, citizens: int = 0, *, science=10.0, techs=5) -> dict:
    return {"public_stats": {"city_count": cities, "population": citizens, "production": 4.0 * cities,
                             "wonder_count": cities // 3},
            "science": science, "culture": 2.0, "techs": techs, "civics": 3,
            "faith": 900.0, "faith_per_turn": 6.5, "tourism": 4}


def _frame(turn: int, rivals: list[dict], era: int = 0) -> dict:
    return {"kind": "state", "turn": turn, "rivals": rivals, "cities": [], "world_era": era}


def _game(frames: list[dict]) -> dict:
    return {"tag": "g", "width": 74, "whole": True, "frames": frames}


class Live(unittest.TestCase):
    def test_a_rival_counts_once_it_has_a_city_to_show(self):
        self.assertIsNone(size.live_rival({"public_stats": {}}))
        self.assertIsNone(size.live_rival({"public_stats": {"city_count": 0}}))
        rival = size.live_rival(_rival(7, 30, science=41.5, techs=17))
        self.assertEqual((rival["cities"], rival["population"], rival["science"], rival["techs"]),
                         (7, 30, 41.5, 17))
        listed = size.live_rival({"public_stats": {"city_count": 2}, "techs": ["a", "b", "c"]})
        self.assertEqual(listed["techs"], 3)

    def test_faith_is_what_the_rival_makes_a_turn_and_wonders_its_public_count(self):
        rival = size.live_rival(_rival(7, 30))
        self.assertEqual((rival["faith"], rival["tourism"], rival["wonders"]), (6.5, 4, 2))
        bare = size.live_rival({"public_stats": {"city_count": 2}})
        self.assertEqual((bare["faith"], bare["tourism"], bare["wonders"]), (None, None, None))

    def test_sizes_are_kept_a_game_each_at_the_marks_only(self):
        games = [_game([_frame(49, [_rival(9)]), _frame(50, [_rival(8), _rival(10)]),
                        _frame(60, [{"public_stats": {}}])]),
                 _game([_frame(50, [_rival(6)])])]
        by_turn = size.live_sizes(games, marks=(50, 60))
        self.assertEqual([[r["cities"] for r in game] for game in by_turn[50]], [[8, 10], [6]])
        self.assertEqual(by_turn[60], [], "a game with no rival to show is not a game of zeros")
        self.assertAlmostEqual(size.mean(by_turn[50], "cities"), 8.0)
        self.assertAlmostEqual(size.best(by_turn[50]), 8.0)   # 10 and 6
        self.assertIsNone(size.mean(by_turn[60], "cities"))
        self.assertIsNone(size.best(by_turn[60]))

    def test_an_era_is_dated_by_the_first_row_that_shows_it(self):
        frames = [_frame(turn, [], era) for turn, era in
                  ((1, 0), (30, 0), (31, 1), (50, 1), (51, 2), (70, 2), (73, 4))]
        clocks = size.live_eras([_game(frames), _game([_frame(1, [], 0), _frame(33, [], 1)])])
        self.assertEqual(clocks, [[31, 51, 73, 73], [33]],
                         "an era skipped between two rows is dated with the next")
        starts = size.era_starts(clocks)
        self.assertEqual(starts[0], [31, 33])
        self.assertEqual(starts[1], [51])
        self.assertEqual(starts[3], [73])
        self.assertEqual(starts[4], [])

    def test_an_era_is_on_time_when_it_is_as_short_as_the_rules_allow(self):
        counts = size.on_time([[31, 51, 71, 94, 114], [31, 53, 73], [33, 53]])
        self.assertEqual(counts[0], (2, 3), "the first era ends on turn 31")
        self.assertEqual(counts[1], (2, 3), "51 after 31, and 53 after 33")
        self.assertEqual(counts[2], (2, 2), "73 is on time after a late 53")
        self.assertEqual(counts[3], (0, 1))
        self.assertEqual(counts[4], (1, 1))
        self.assertEqual(counts[5], (0, 0))


def _sample(turn: int, cities: int, *, alive=True) -> dict:
    return {"turn": turn, "alive": alive, "cities": cities, "population": 8 * cities,
            "production": 30.0 * cities, "science": 12.0 * cities, "culture": 10.0 * cities,
            "techs": 30, "civics": 20}


def _rows(path: Path, games: list[tuple[list[list[dict]], list[int]]]) -> Path:
    lines = [{"kind": "header"}]
    for index, (chairs, eras) in enumerate(games):
        lines.append({"kind": "game", "game": index, "seed": 100 + index, "world_era_turns": eras,
                      "trace": [_sample(100, 5)]})
        lines += [{"kind": "rival", "game": index, "seed": 100 + index, "trace": trace} for trace in chairs]
    path.write_text("".join(json.dumps(line) + "\n" for line in lines))
    return path


class Simulated(unittest.TestCase):
    def test_it_reads_the_chairs_and_not_our_seat(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = _rows(Path(tmp) / "rows.jsonl", [
                ([[_sample(100, 9), _sample(150, 11)], [_sample(100, 11), _sample(150, 0)],
                  [_sample(100, 4, alive=False)], [_sample(95, 20)]], [31, 54, 75]),
                ([[_sample(100, 10)]], [31, 51]),
            ])
            by_turn, eras = size.simulated([path])
        self.assertEqual(sorted(sorted(r["cities"] for r in game) for game in by_turn[100]), [[9, 11], [10]])
        self.assertEqual([[r["cities"] for r in game] for game in by_turn[150]], [[11]],
                         "a chair with no city left is out")
        self.assertAlmostEqual(size.mean(by_turn[100], "science"), 120.0)
        self.assertEqual(eras, [[31, 54, 75], [31, 51]])

    def test_a_game_with_two_measured_seats_has_one_era_clock(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = _rows(Path(tmp) / "rows.jsonl", [([[_sample(100, 9)]], [31, 51, 71])])
            second = {"kind": "game", "game": 0, "seed": 100, "world_era_turns": [31, 51, 71],
                      "trace": [_sample(100, 4)]}
            with path.open("a") as rows:
                rows.write(json.dumps(second) + "\n")
            _, eras = size.simulated([path])
        self.assertEqual(eras, [[31, 51, 71]])


class Planned(unittest.TestCase):
    def test_it_reads_the_curve_from_the_rust_source(self):
        curve = size.planned()
        self.assertAlmostEqual(curve[100], 12.23)
        self.assertTrue(all(curve[a] <= curve[b] for a, b in zip(sorted(curve), sorted(curve)[1:])),
                        "the chairs never keep to fewer cities later")
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "pace.rs"
            source.write_text("pub const LIVE_CITIES: [(u32, f64); 2] = [\n"
                              "    (30, 4.87),\n    (100, 12.23),\n];\npub const LEAD: u32 = 12;\n")
            self.assertEqual(size.planned(source), {30: 4.87, 100: 12.23})
            source.write_text("pub const LEAD: u32 = 12;\n")
            self.assertEqual(size.planned(source), {})

    def test_tiles_apart_counts_hexes_and_wraps(self):
        self.assertEqual(size.tiles_apart((10, 10), (14, 10), 74), 4)
        self.assertEqual(size.tiles_apart((10, 10), (10, 14), 74), 4, "two rows cost one column")
        self.assertEqual(size.tiles_apart((10, 10), (12, 14), 74), 4)
        self.assertEqual(size.tiles_apart((10, 10), (13, 14), 74), 5)
        self.assertEqual(size.tiles_apart((1, 5), (72, 5), 74), 3, "the map wraps east to west")

    def test_spacing_reads_rival_cities_against_every_city_seen(self):
        def city(x, y):
            return {"x": x, "y": y}
        frame = _frame(100, [{**_rival(2), "cities": [city(10, 10), city(14, 10)]},
                             {**_rival(1), "cities": [city(30, 20)]}])
        frame["cities"] = [city(30, 25), {"name": "no plot"}]
        alone = _frame(100, [{**_rival(1), "cities": [city(5, 5)]}])
        apart = size.live_spacing([_game([frame]), _game([alone]), _game([_frame(99, [])])])
        self.assertEqual(apart, {4: 2, 5: 1}, "a rival city with no other city in sight is left out")

    def test_quartiles(self):
        self.assertIsNone(size.quartiles([]))
        self.assertEqual(size.quartiles([51, 51, 53, 51, 58]), (51, 51, 53))


def _write(root: Path, tag: str, summary: dict, states: list[dict]) -> None:
    run = root / "runs" / tag
    run.mkdir(parents=True)
    (run / "summary.json").write_text(json.dumps(summary))
    (run / "events.jsonl").write_text("".join(json.dumps(state) + "\n" for state in states))


class Report(unittest.TestCase):
    def ledger(self, root: Path) -> None:
        summary = {"difficulty": "DIFFICULTY_DEITY", "rival_mods": ["rhai-5"],
                   "seat": {"players": 6, "size": "MAPSIZE_SMALL"}}
        def frames(cities):
            return [_frame(turn, [_rival(cities(turn), 7 * cities(turn))] if turn >= 20 else [],
                           era=0 if turn < 31 else 1 if turn < 51 else 2 if turn < 71 else 3)
                    for turn in range(1, 111)]
        _write(root, "a", summary, frames(lambda turn: min(12, turn // 8)))
        _write(root, "b", summary, frames(lambda turn: min(14, turn // 8)))
        _write(root, "old", {**summary, "rival_mods": ["rhai"]}, frames(lambda turn: 3))

    def test_live_alone_prints_the_rivals_the_eras_and_the_plan(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.ledger(root)
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                result = size.report(root)
            text = out.getvalue()
            self.assertEqual(result["games"], 2, "the older RHAI is another rival")
            self.assertAlmostEqual(result["live"]["cities"][100], 12.0)   # 12 and 12 (100 // 8)
            self.assertEqual(result["eras"]["Medieval"]["live"], 51)
            self.assertEqual(result["eras"]["Medieval"]["live_on_time"], 1.0)
            self.assertIn("Renaissance", text)
            self.assertNotIn("of live", text, "no simulated column without rows")
            self.assertIn("keeps to 12.23", text)

    def test_a_simulated_batch_is_set_beside_the_live_rivals(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.ledger(root)
            rows = _rows(root / "rows.jsonl", [([[_sample(100, 9)], [_sample(100, 9)]], [31, 54, 75])] * 3)
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                result = size.report(root, [rows])
            text = out.getvalue()
            self.assertAlmostEqual(result["simulated"]["cities"][100], 9.0)
            self.assertEqual(result["eras"]["Medieval"],
                             {"live": 51, "live_on_time": 1.0, "simulated": 54, "simulated_on_time": 0.0})
            self.assertEqual(result["eras"]["Renaissance"]["simulated_on_time"], 0.0)   # 75 after 54
            self.assertEqual(result["eras"]["Classical"]["simulated_on_time"], 1.0)
            self.assertIn("75%", text)   # 9 of 12 cities
            self.assertIn("3 simulated games", text)

    def test_rows_without_a_chairs_trace_are_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.ledger(root)
            rows = _rows(root / "rows.jsonl", [([], [31])])
            with contextlib.redirect_stdout(io.StringIO()), self.assertRaises(SystemExit) as stopped:
                size.report(root, [rows])
            self.assertIn("--trace", str(stopped.exception))

    def test_an_empty_ledger_says_how_to_fill_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "runs").mkdir()
            with self.assertRaises(SystemExit) as stopped:
                size.report(Path(tmp))
            self.assertIn("live_ledger.py pull", str(stopped.exception))


class Duels(unittest.TestCase):
    def ledger(self, root: Path) -> None:
        def duel(level, mod):
            return {"difficulty": f"DIFFICULTY_{level}", "rival_mods": [mod], "seat": {"players": 2}}

        def frames(turns, cities):
            return [_frame(turn, [_rival(cities)]) for turn in turns]

        _write(root, "a", duel("KING", "rhai-5"), frames((50, 100, 100), 9))
        _write(root, "b", duel("KING", "rhai-5"), frames((50,), 5) + [_frame(100, [])])
        _write(root, "b-cont1", duel("KING", "rhai-5"), frames((100,), 11))
        _write(root, "c", duel("EMPEROR", "rhai-5"), frames((100,), 14))
        _write(root, "old", duel("KING", "rhai"), frames((50, 100), 2))
        _write(root, "six", {**duel("KING", "rhai-5"), "seat": {"players": 6}}, frames((100,), 3))

    def test_a_duel_counts_once_a_turn_at_its_level_and_against_v5_alone(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.ledger(Path(tmp))
            cities = size.duel_cities(Path(tmp), (50, 100))
        self.assertEqual({turn: sorted(held) for turn, held in cities["king"].items()},
                         {50: [5, 9], 100: [9]},
                         "a turn is read from the first log that has it, met or not")
        self.assertEqual(cities["emperor"], {100: [14]})
        self.assertEqual(cities["deity"], {})

    def test_the_curves_come_from_the_rust_source_and_rise(self):
        curves = size.duel_curves()
        self.assertEqual(list(curves), ["prince", "king", "emperor", "immortal", "deity"])
        self.assertAlmostEqual(curves["emperor"][100], 14.2)
        for level, curve in curves.items():
            held = [curve[turn] for turn in sorted(curve)]
            self.assertEqual(len(held), 14, level)
            self.assertEqual(held, sorted(held), level)

    def test_the_report_sets_a_batch_of_one_level_beside_the_live_duels(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.ledger(root)
            rows = _rows(root / "rows.jsonl", [([[_sample(100, 10)]], [31])])
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                result = size.report_duels(root, [rows], "king")
            self.assertEqual(list(result), ["king"])
            self.assertEqual(result["king"][100],
                             {"live": 9.0, "games": 1, "keeps_to": 9.4, "simulated": 10.0})
            with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                size.main(["--root", tmp, "--duels", "--rows", str(rows)])

    def test_an_empty_ledger_says_how_to_fill_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "runs").mkdir()
            with self.assertRaises(SystemExit) as stopped:
                size.report_duels(Path(tmp))
            self.assertIn("live_ledger.py pull", str(stopped.exception))

if __name__ == "__main__":
    unittest.main()
