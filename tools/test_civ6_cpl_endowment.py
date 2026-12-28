"""The actual host and the simulator each have to pass, including the last minor."""

import csv
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_endowment as funds  # noqa: E402


class TurnOne(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.grid = dict(leaders=list(funds.CIVILIZATIONS)[:8],
                         minor_seats=[[i + 12, f"CIVILIZATION_MINOR_{i}"] for i in range(12)])
        names = [funds.CIVILIZATIONS[x] for x in self.grid["leaders"]]
        names.extend(n for _, n in self.grid["minor_seats"])
        self.rows = [[1, name, 0, 0, 0, 0, 1 + (i >= 8), 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0]
                     for i, name in enumerate(names)]
        self.rows.append([1, "CIVILIZATION_FREE_CITIES"] + [0] * 18)
        self.next_turn = [[2, row[1], 1, 1, *row[4:]] for row in self.rows]
        self.next_turn[-1][2:4] = [0, 0]
        self.balances = [dict(cities=0, settlers=1, seat=i, city_state=i >= 8, gold=5.0, faith=0.0, land=1 + (i >= 8), naval=0)
                         for i in range(20)]

    def compare(self, rows, balances):
        with (self.folder / "Player_Stats.csv").open("w", newline="") as output:
            csv.writer(output).writerows([funds.HEADER] + rows + self.next_turn)
        return funds.compare(self.folder, self.grid, balances)

    def test_host_seat_order_and_grant(self):
        self.assertEqual(self.compare(self.rows, self.balances)["seats"], 20)
        for rows in [self.rows[:-1], self.rows + self.rows[:1], self.rows[::-1]]:
            with self.assertRaises(ValueError):
                self.compare(rows, self.balances)
        for seat, col in ((7, 6), (8, 9), (19, 12), (1, 13), (20, 12)):
            rows = [row[:] for row in self.rows]
            rows[seat][col] += 1
            with self.assertRaises(ValueError):
                self.compare(rows, self.balances)

    def test_all_minors_must_have_settled_by_the_second_readback(self):
        self.next_turn[19][2] = 0
        with self.assertRaisesRegex(ValueError, "settlements"):
            self.compare(self.rows, self.balances)
        self.next_turn.clear()
        with self.assertRaisesRegex(ValueError, "turn-two"):
            self.compare(self.rows, self.balances)

    def test_simulator_must_agree_on_all_twenty_players(self):
        for key, value in (("gold", 0), ("faith", 2), ("city_state", False), ("seat", 18),
                           ("land", 1), ("naval", 1), ("naval", False), ("cities", 1), ("settlers", 0)):
            with self.assertRaises(ValueError):
                self.compare(self.rows, self.balances[:-1] + [{**self.balances[-1], key: value}])
