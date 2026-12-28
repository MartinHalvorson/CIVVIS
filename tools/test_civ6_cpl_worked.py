"""The simulator evaluates a worker independently of who selected it."""

from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_worked as income  # noqa: E402


class WorkedPlots(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.path = Path(work.name)
        # The observer uses native slot IDs, even when they skip a range.
        minors = [[i + 12, str(i)] for i in range(12)]
        self.grid = dict(width=84, height=54, starts=[[i, 5] for i in range(8)], minor_seats=minors)
        self.rows = []
        self.cities = []
        for seat, slot in enumerate([*range(8), *range(12, 24)]):
            self.rows.append(f"CPLINCOME 2 {slot} {seat} 5 {seat} 6 30000 25000 70000 25000 12969 0")
            self.cities.append(dict(seat=seat, center=[seat, 5], choices=[
                dict(plot=[seat, 4], yields=[0] * 6),
                dict(plot=[seat, 6], yields=[3, 2.5, 7, 2.5, 1.3, 0])]))
        self.rows.append("CPLINCOME complete")

    def compare(self):
        (self.path / "Automation.log").write_text("other\n" + "\n".join(self.rows) + "\n")
        return income.compare(self.path, self.grid, self.cities)

    def test_all_worker_choices_include_the_last_minor(self):
        self.assertEqual(self.compare()["yields_compared"], 120)
        self.cities[-1]["choices"][1]["yields"][1] = 2
        with self.assertRaisesRegex(ValueError, "production differs in seat 19"):
            self.compare()

    def test_a_moved_capital_and_an_unsettled_major_are_disclosed(self):
        self.rows[3] = self.rows[3].replace("3 5", "4 5", 1)
        self.rows[7] = "CPLINCOME 2 7 unsettled"
        self.assertEqual(self.compare(), dict(cities=18, city_states=12, idle=[], major_moved=[3],
                                              major_unsettled=[7], yields_compared=108))
        self.rows[8] = "CPLINCOME 2 12 unsettled"
        with self.assertRaisesRegex(ValueError, "unsettled city-state"):
            self.compare()

    def test_an_idle_citizen_is_disclosed_and_the_others_still_have_to_match(self):
        self.rows[9] = "CPLINCOME 2 13 9 5 -1 -1 20000 20000 50000 25000 12969 0"
        report = self.compare()
        self.assertEqual((report["cities"], report["city_states"], report["idle"]), (19, 11, [9]))
        self.cities[10]["choices"][1]["yields"][5] = 1
        with self.assertRaisesRegex(ValueError, "faith differs in seat 10"):
            self.compare()

    def test_unverified_samples_or_incomplete_comparisons_fail(self):
        saved = self.rows[:]
        for rows in (saved[:-1], saved[1:], saved * 2, [saved[2]] + saved,
                     ["CPLINCOME incomplete"], ["CPLINCOME 2 19 1"]):
            self.rows = rows
            with self.assertRaises(ValueError):
                self.compare()
        self.rows = saved
        self.cities[0]["choices"][1]["yields"][0] = float("nan")
        with self.assertRaisesRegex(ValueError, "food"):
            self.compare()
        self.cities[0]["choices"].pop()
        with self.assertRaisesRegex(ValueError, "worked plot"):
            self.compare()
