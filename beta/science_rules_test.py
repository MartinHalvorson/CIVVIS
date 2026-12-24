#!/usr/bin/env python3
"""The rules sorted by the science they add (`science_rules.py`), on batches
made by hand.

    python3 beta/science_rules_test.py
"""

from __future__ import annotations

import json
import pathlib
import random
import statistics
import tempfile
import unittest

import science_rules

PROFILE = {"player_contract": "one", "target_mix": "a", "native_competitions": True}


def batch(number: int, rules: dict, noise: float = 0.0, **more) -> dict:
    """A report: `rules` is each tag's `(science, wins with every victory on,
    wins with the Diplomatic off)`; `noise` is luck shared by a rule's science
    and its wins, as a lucky seat's is."""
    luck = {tag: random.Random(f"{number} {tag}").gauss(0, noise) for tag in rules}
    wins = lambda place: [{"tag": tag, "win_delta_pp": worth[place] + luck[tag], "win_se_pp": 0.5} for tag, worth in rules.items()]
    return {"games": 10_000, "profile": PROFILE,
            "continuous_batch_timing": {"started_at": f"2026-12-{number:02}T01:00:00Z", "completed_at": f"2026-12-{number:02}T09:00:00Z"},
            "genes": [{"tag": tag, "science_end": {"diff": worth[0] + luck[tag], "se": 0.5}} for tag, worth in rules.items()],
            "genes_by_mask": {"none": {"genes": wins(1)}, "diplomatic": {"genes": wins(2)}, "diplomatic+religious": {"genes": wins(2)}},
            "endings": {"by_mask_target": {"none": {"science": {"won_by": {"diplomatic": 9, "science": 1}}}}}, **more}


def read(batches: list[dict]) -> dict | None:
    with tempfile.TemporaryDirectory() as scratch:
        folder = pathlib.Path(scratch) / science_rules.REPORTS
        folder.mkdir(parents=True)
        for number, report in enumerate(batches, start=1):
            (folder / f"2026-12-{number:02}-standard-202612{number:02}T010000Z-abcd.json").write_text(json.dumps(report), encoding="utf-8")
        return science_rules.science_rules(pathlib.Path(scratch))


class ScienceRules(unittest.TestCase):
    def test_each_lot_reads_the_wins_of_its_own_rules(self):
        rules = {**{f"more-{i}": (5.0, 0.1 * (i % 2), 1.0 + 0.2 * (i % 2)) for i in range(6)}, **{f"flat-{i}": (0.0, 0.0, 0.0) for i in range(8)},
                 **{f"big-{i}": (20.0, 1.0, 5.0) for i in range(4)}, **{f"less-{i}": (-2.0, 0.0, -0.4) for i in range(5)}}
        data = read([batch(number, rules) for number in range(1, 7)])
        self.assertEqual([data[key] for key in ("games", "from", "to", "cuts", "diplomatic")], [60_000, "2026-12-01", "2026-12-06", [-1, 1, 3, 10], 0.9])
        # No rule adds 1 to 3, and four that add 10 or more are too few.
        self.assertEqual(data["sets"]["off"], [[5, -0.4, 0.0], [8, 0.0, 0.0], None, [6, 1.1, 0.11], None])
        self.assertEqual(data["sets"]["all"], [[5, 0.0, 0.0], [8, 0.0, 0.0], None, [6, 0.05, 0.06], None])

    def test_luck_shared_by_science_and_wins_is_not_read_as_wins(self):
        """Rules that do nothing, whose lucky batches add science and wins at
        once: sorted by the same games they are read off, those that seem to
        add science seem to win."""
        rules = {f"idle-{i}": (0.0, 0.0, 0.0) for i in range(400)}
        batches = [batch(number, rules, noise=3.0) for number in range(1, 7)]
        lots = read(batches)["sets"]["off"]
        for count, points, margin in filter(None, lots):
            self.assertLess(abs(points), margin * 1.6 + 0.05, (count, points, margin))
        whole = [sum(rule["science_end"]["diff"] for rule in per) / 6 for per in zip(*(b["genes"] for b in batches))]
        won = [sum(rule["win_delta_pp"] for rule in per) / 6 for per in zip(*(b["genes_by_mask"]["diplomatic"]["genes"] for b in batches))]
        seeming = [wins for science, wins in zip(whole, won) if science >= 1]
        self.assertGreater(sum(seeming) / len(seeming), 1)

    def test_a_lot_of_few_rules_has_the_wider_range_it_needs(self):
        for count, wanted in ((6, 2.571), (30, 2.045), (720, 1.963)):
            read_off = [float(i % 2) for i in range(count)]
            errors = science_rules.margin(read_off) / (statistics.stdev(read_off) / count ** 0.5)
            self.assertAlmostEqual(errors, wanted, delta=0.03)

    def test_only_the_newest_batches_of_one_contract_are_read(self):
        rules = {f"more-{i}": (5.0, 0.0, 1.0) for i in range(6)}
        old = {f"more-{i}": (5.0, 0.0, 9.0) for i in range(6)}
        self.addCleanup(setattr, science_rules, "GAMES", science_rules.GAMES)
        science_rules.GAMES = 40_000
        data = read([batch(1, old), batch(2, rules), batch(3, old, profile={**PROFILE, "player_contract": "two"}), *(batch(n, rules) for n in (4, 5, 6))])
        self.assertEqual((data["games"], data["from"]), (40_000, "2026-12-02"))
        self.assertEqual(data["sets"]["off"][3][:2], [6, 1.0])

    def test_too_little_to_read_is_no_record(self):
        rules = {f"more-{i}": (5.0, 0.0, 1.0) for i in range(6)}
        self.assertIsNone(read([]))
        self.assertIsNone(read([batch(number, rules) for number in (1, 2, 3)]))
        self.assertIsNone(read([{key: value for key, value in batch(number, rules).items() if key != "genes_by_mask"} for number in range(1, 7)]))
        self.assertIsNone(read([batch(number, {"one": (5.0, 0.0, 1.0)}) for number in range(1, 7)]))


if __name__ == "__main__":
    unittest.main()
