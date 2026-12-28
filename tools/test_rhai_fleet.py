"""The fleet tool reads the ships among a rival's military units, live and simulated."""

from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import rhai_fleet as fleet  # noqa: E402


class Book:
    """Three kinds of unit under the host's names, as `civ6_edge_ledger.UnitBook` answers."""

    UNITS = {"warrior": {"class": "military", "strength": 20},
             "galley": {"class": "military", "strength": 30, "domain": "sea"},
             "settler": {"class": "civilian"},
             "biplane": {"class": "military", "strength": 80, "domain": "air"}}

    def key(self, kind):
        return kind.removeprefix("UNIT_").lower() if isinstance(kind, str) else None

    def spec(self, key):
        return self.UNITS.get(key or "", {})


def _state(turn: int, units: list[tuple[int, int, str]]) -> dict:
    rivals: dict[int, list] = {}
    for player, name, kind in units:
        rivals.setdefault(player, []).append({"id": name, "kind": kind})
    return {"kind": "state", "turn": turn,
            "rivals": [{"player": player, "units": seen} for player, seen in rivals.items()]}


def _rival(seed: int, seat: int, marks: list[tuple[int, int, int]], alive: bool = True) -> dict:
    return {"kind": "rival", "seed": seed, "seat": seat,
            "trace": [{"turn": turn, "alive": alive, "fighters": fighters, "ships": ships}
                      for turn, fighters, ships in marks]}


class FleetTest(unittest.TestCase):
    def test_a_unit_is_land_or_sea_only_when_it_is_military_with_a_combat_strength(self):
        book = Book()
        self.assertEqual(fleet.domain_of(book, "UNIT_WARRIOR"), "land")
        self.assertEqual(fleet.domain_of(book, "UNIT_GALLEY"), "sea")
        self.assertIsNone(fleet.domain_of(book, "UNIT_SETTLER"))
        self.assertIsNone(fleet.domain_of(book, "UNIT_BIPLANE"))
        self.assertIsNone(fleet.domain_of(book, "UNIT_UNKNOWN"))
        self.assertIsNone(fleet.domain_of(book, None))

    def test_a_unit_counts_once_in_each_ten_turns_it_was_seen_in(self):
        seen: dict = {}
        book = Book()
        for turn in (41, 42, 49):
            self.assertEqual(fleet.note(_state(turn, [(2, 7, "UNIT_GALLEY"), (2, 8, "UNIT_WARRIOR"),
                                                      (2, 9, "UNIT_SETTLER")]), book, seen), turn)
        fleet.note(_state(50, [(2, 7, "UNIT_GALLEY"), (3, 7, "UNIT_WARRIOR")]), book, seen)
        self.assertIsNone(fleet.note({"kind": "combat", "turn": 50}, book, seen))
        self.assertEqual(seen, {(40, 2, 7): ("sea", "galley"), (40, 2, 8): ("land", "warrior"),
                                (50, 2, 7): ("sea", "galley"), (50, 3, 7): ("land", "warrior")})

    def test_the_live_share_is_ships_over_all_units_of_the_games_that_saw_any(self):
        games = [
            {"tag": "a", "seen": {(40, 2, 1): ("sea", "galley"), (40, 2, 2): ("land", "warrior"),
                                  (40, 3, 1): ("land", "warrior"), (50, 2, 1): ("sea", "galley")}},
            {"tag": "b", "seen": {(40, 2, 1): ("land", "warrior")}},
            {"tag": "c", "seen": {}},
        ]
        table = fleet.live_table(games)
        self.assertEqual(table[40], {"games": 2, "land": 3, "ships": 1, "share": 0.25,
                                     "games_with_a_ship": 1, "kinds": {"galley": 1}})
        self.assertEqual((table[50]["games"], table[50]["share"]), (1, 1.0))
        self.assertEqual((table[60]["games"], table[60]["share"]), (0, None))

    def test_the_simulated_share_is_what_the_living_chairs_own_at_a_mark(self):
        rows = [_rival(1, 1, [(40, 10, 1), (50, 12, 3)]),
                _rival(1, 2, [(40, 20, 5), (50, 8, 0)]),
                _rival(1, 3, [(40, 9, 9)], alive=False),
                {"kind": "rival", "seed": 1, "seat": 4, "trace": [{"turn": 40, "alive": True}]},
                {"kind": "game", "seed": 1, "seat": 0}]
        table, uncounted = fleet.simulated_table(rows)
        self.assertEqual(uncounted, 1, "a row written before the counts")
        self.assertEqual(table[40], {"chairs": 2, "fighters": 15.0, "ships": 3.0, "share": 0.2})
        self.assertEqual(table[50], {"chairs": 2, "fighters": 10.0, "ships": 1.5, "share": 0.15})

    def test_the_curve_is_read_from_the_rust_source(self):
        with tempfile.TemporaryDirectory() as folder:
            source = Path(folder) / "rival_army.rs"
            source.write_text("const LIVE_SHIPS: [(u32, f64); 2] = [\n    (15, 0.0),\n    (25, 0.09),\n];\n")
            self.assertEqual(fleet.live_ships_curve(source), [(15, 0.0), (25, 0.09)])
            source.write_text("const OTHER: u32 = 1;\n")
            self.assertEqual(fleet.live_ships_curve(source), [])
        curve = fleet.live_ships_curve()
        self.assertTrue(curve and curve[0][1] == 0.0, "the source of this tree has the curve")

    def test_the_report_prints_live_beside_the_curve_and_simulated_rows(self):
        with tempfile.TemporaryDirectory() as folder:
            rows = Path(folder) / "rows.jsonl"
            rows.write_text("\n".join(json.dumps(row) for row in (
                _rival(1, 1, [(40, 10, 2), (50, 10, 3)]), {"kind": "game", "seed": 1, "seat": 0})) + "\n")
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                numbers = fleet.report(Path(folder) / "no-ledger", [rows], curve=[(35, 0.0), (45, 0.1)],
                                       book=Book())
        self.assertEqual(numbers["live_games"], 0)
        self.assertEqual(numbers["simulated_games"], 1)
        self.assertEqual(numbers["simulated"][40]["share"], 0.2)
        line = next(line for line in out.getvalue().splitlines() if line.startswith("  t 40-49"))
        self.assertIn(" 10%", line, "the curve mid-way through the ten turns")
        self.assertIn(" 20%", line, "simulated on the first turn")
        self.assertIn(" 30%", line, "and on the turn after them")


if __name__ == "__main__":
    unittest.main()
