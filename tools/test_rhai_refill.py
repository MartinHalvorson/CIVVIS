"""The refill tool reads how long a rival misses the soldiers our seat killed, live and simulated."""

from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import rhai_refill as refill  # noqa: E402

CURVE = [(1, 100.0), (50, 600.0), (100, 1100.0)]


def _state(turn: int, armies: dict[int, float]) -> dict:
    return {"kind": "state", "turn": turn,
            "rivals": [{"player": player, "military_no_treasury": army}
                       for player, army in armies.items()]}


def _our_kill(turn: int, player: int) -> dict:
    return {"kind": "combat", "turn": turn, "ours": True, "against_us": False,
            "defender_killed": True, "attacker": {"type": "unit", "player": 0},
            "defender": {"type": "unit", "player": player}}


def _their_loss(turn: int, player: int) -> dict:
    return {"kind": "combat", "turn": turn, "ours": False, "against_us": True,
            "attacker_killed": True, "attacker": {"type": "unit", "player": player},
            "defender": {"type": "city", "player": 0}}


def _booked(events: list[dict]):
    army, killed, turns = defaultdict(dict), defaultdict(Counter), set()
    for event in events:
        refill.note(event, army, killed, turns)
    return army, killed, turns


def _mark(turn: int, **fields) -> dict:
    return {"turn": turn, "alive": True, **fields}


def _rival_row(seat: int, armies: dict[int, float], lost: dict[int, int], *, game=0, seed=7) -> dict:
    return {"kind": "rival", "seed": seed, "game": game, "seat": seat,
            "trace": [_mark(turn, military=army, units_lost_to_majors=lost.get(turn, 0))
                      for turn, army in armies.items()]}


def _game_row(killed: dict[int, int], openings=(), peaces=(), *, game=0, seed=7) -> dict:
    return {"kind": "game", "seed": seed, "game": game, "seat": 0,
            "rival_openings": [{"turn": turn, "rival": rival} for turn, rival in openings],
            "war_peaces": [list(pair) for pair in peaces],
            "trace": [_mark(turn, units_killed=count) for turn, count in killed.items()]}


class Curve(unittest.TestCase):
    def test_the_curve_is_read_from_the_rust_source_the_chairs_keep_to(self):
        points = refill.live_curve()
        self.assertGreaterEqual(len(points), 10)
        self.assertEqual(points[0], (1, 100.0))
        self.assertTrue(all(a[0] < b[0] and a[1] < b[1] for a, b in zip(points, points[1:])))
        with tempfile.TemporaryDirectory() as folder:
            source = Path(folder) / "army.rs"
            source.write_text("const LIVE_ARMY: [(u32, f64); 2] = [\n    (1, 100.0),\n    (20, 230.0),\n];\n")
            self.assertEqual(refill.live_curve(source), [(1, 100.0), (20, 230.0)])
            source.write_text("nothing here")
            self.assertEqual(refill.live_curve(source), [])

    def test_a_turn_between_two_points_is_on_the_line_and_outside_is_level(self):
        self.assertEqual(refill.on_the_line(CURVE, 0), 100.0)
        self.assertEqual(refill.on_the_line(CURVE, 75), 850.0)
        self.assertEqual(refill.on_the_line(CURVE, 400), 1100.0)
        self.assertIsNone(refill.on_the_line([], 50))
        self.assertEqual(refill.over_the_curve(CURVE, 425.0, 75), 0.5)
        self.assertEqual(refill.over_the_curve([], 425.0, 75), 425.0)


class Decades(unittest.TestCase):
    def test_a_decade_needs_its_three_readings_and_counts_the_kills_inside_it(self):
        army = {20: 200.0, 30: 300.0, 40: 400.0, 50: 500.0}
        kills = Counter({20: 9, 21: 1, 30: 2, 31: 4, 40: 1})
        records = refill.decades(army, lambda start, end: sum(
            count for turn, count in kills.items() if start < turn <= end))
        self.assertEqual([(r["end"], r["killed"]) for r in records], [(30, 3), (40, 5)])
        self.assertEqual((records[0]["before"], records[0]["at"], records[0]["later"]),
                         (200.0, 300.0, 400.0))
        self.assertEqual(refill.decades({30: 300.0, 40: 400.0}, lambda start, end: 0), [])

    def test_bands_are_none_one_or_two_three_to_five_and_six_or_more(self):
        self.assertEqual([refill.band_of(n) for n in (0, 1, 2, 3, 5, 6, 40)],
                         ["0", "1-2", "1-2", "3-5", "3-5", "6+", "6+"])


class Live(unittest.TestCase):
    def test_the_army_is_the_first_frame_of_a_turn_and_only_a_listed_rival_has_one(self):
        army, _, turns = _booked([_state(30, {2: 300.0}), _state(30, {2: 999.0, 3: 0}),
                                  {"kind": "state", "turn": 31}, _state(31, {3: 50.0})])
        self.assertEqual(army[2], {30: 300.0})
        self.assertEqual(army[3], {31: 50.0}, "an army of nothing is no reading")
        self.assertEqual(turns, {30, 31})

    def test_a_kill_is_a_rivals_unit_dead_by_our_blow_or_on_our_walls(self):
        blank = {"kind": "combat", "turn": 33, "ours": True, "against_us": False,
                 "defender_killed": False, "defender": {"type": "unit", "player": 2}}
        city = {"kind": "combat", "turn": 33, "ours": True, "against_us": False,
                "defender_killed": True, "defender": {"type": "city", "player": 2}}
        ours_died = {"kind": "combat", "turn": 33, "ours": False, "against_us": True,
                     "defender_killed": True, "attacker": {"type": "unit", "player": 2},
                     "defender": {"type": "unit", "player": 0}}
        _, killed, _ = _booked([_our_kill(33, 2), _our_kill(33, 2), _their_loss(34, 2),
                                _our_kill(35, 4), blank, city, ours_died])
        self.assertEqual(killed[2], Counter({33: 2, 34: 1}))
        self.assertEqual(killed[4], Counter({35: 1}))

    def test_every_rival_of_a_game_gives_its_decades(self):
        army, killed, _ = _booked(
            [_state(turn, {2: 10.0 * turn, 3: 5.0 * turn}) for turn in (20, 30, 40)]
            + [_our_kill(25, 3), _our_kill(26, 3), _our_kill(29, 3), _our_kill(31, 3)])
        records = refill.live_records([{"army": army, "killed": killed}])
        self.assertEqual(sorted((r["at"], r["killed"]) for r in records), [(150.0, 3), (300.0, 0)])


class Simulated(unittest.TestCase):
    def test_a_war_runs_from_its_opening_to_its_peace_or_to_the_end(self):
        game = _game_row({}, openings=[(49, 2), (109, 3), (113, 2)], peaces=[(49, 79), (109, 138)])
        wars = refill.wars_on_the_seat(game)
        self.assertEqual(wars[2], [(49, 79), (113, float("inf"))])
        self.assertEqual(wars[3], [(109, 138)])
        self.assertEqual(refill.wars_on_the_seat({"kind": "game"}), {})

    def test_a_chairs_losses_count_in_a_war_with_the_seat_as_far_as_the_seat_killed(self):
        armies = {turn: 10.0 * turn for turn in (20, 30, 40, 50, 60)}
        lost = {20: 0, 30: 4, 40: 9, 50: 9, 60: 12}
        game = _game_row({20: 1, 30: 3, 40: 20, 50: 20, 60: 30}, openings=[(35, 2)], peaces=[(35, 44)])
        rows = [game, _rival_row(2, armies, lost), _rival_row(3, armies, lost)]
        by_chair = defaultdict(dict)
        for row in rows[1:]:
            for record in refill.simulated_records([game, row]):
                by_chair[row["seat"]][record["end"]] = record["killed"]
        # Turns 21-30: at peace. 31-40: lost 5, the seat killed 17. 41-50: at war to 44, lost none.
        self.assertEqual(by_chair[2], {30: 0, 40: 5, 50: 0})
        self.assertEqual(by_chair[3], {30: 0, 40: 0, 50: 0}, "a chair never at war with the seat")
        capped = _game_row({20: 1, 30: 3, 40: 5, 50: 20, 60: 30}, openings=[(35, 2)])
        self.assertEqual({r["end"]: r["killed"]
                          for r in refill.simulated_records([capped, _rival_row(2, armies, lost)])},
                         {30: 0, 40: 2, 50: 0}, "no more than the seat killed of anyone")

    def test_a_dead_chair_and_a_chair_without_its_game_give_nothing(self):
        armies = {turn: 10.0 * turn for turn in (20, 30, 40)}
        dead = _rival_row(2, armies, {})
        dead["trace"][2]["alive"] = False
        self.assertEqual(refill.simulated_records([_game_row({}), dead]), [])
        self.assertEqual(refill.simulated_records([_rival_row(2, armies, {}, game=5)]), [])
        self.assertEqual(len(refill.simulated_records([_game_row({}), _rival_row(2, armies, {})])), 1)


class Table(unittest.TestCase):
    def test_a_band_is_set_against_the_decades_with_no_kill(self):
        # On the curve throughout, and a rival that fell a fifth under it and came half back.
        calm = {"end": 75, "killed": 0, "before": 750.0, "at": 850.0, "later": 950.0}
        hurt = {"end": 75, "killed": 7, "before": 750.0, "at": 680.0, "later": 855.0}
        cells = refill.table([calm, calm, hurt], CURVE)
        self.assertEqual((cells["0"]["decades"], cells["6+"]["decades"], cells["3-5"]["decades"]),
                         (2, 1, 0))
        self.assertAlmostEqual(cells["0"]["at"], 1.0)
        self.assertAlmostEqual(cells["6+"]["at"], 0.8)
        self.assertAlmostEqual(cells["6+"]["at_over_before"], 0.8)
        self.assertAlmostEqual(cells["6+"]["short_at"], 0.2)
        self.assertAlmostEqual(cells["6+"]["short_later"], 0.1)
        self.assertEqual(cells["6+"]["killed"], 7)
        self.assertIsNone(cells["3-5"]["short_at"])
        self.assertAlmostEqual(cells["0"]["short_at"], 0.0)

    def test_the_report_prints_both_tables_and_reads_rows_from_files(self):
        armies = {turn: 10.0 * turn for turn in (20, 30, 40)}
        with tempfile.TemporaryDirectory() as folder:
            rows = Path(folder) / "rows.jsonl"
            rows.write_text("\n".join(json.dumps(row) for row in (
                {"kind": "header"}, _game_row({20: 0, 30: 0, 40: 0}),
                _rival_row(2, armies, {}))) + "\nnot json\n")
            self.assertEqual([row["kind"] for row in refill.read_rows([rows])], ["game", "rival"])
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                numbers = refill.report(Path(folder) / "no-ledger", [rows], curve=CURVE)
        self.assertEqual((numbers["live_games"], numbers["simulated_games"]), (0, 1))
        self.assertEqual(numbers["simulated"]["0"]["decades"], 1)
        self.assertIn("Live:", out.getvalue())
        self.assertIn("Simulated, 1 games", out.getvalue())


if __name__ == "__main__":
    unittest.main()
