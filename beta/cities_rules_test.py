#!/usr/bin/env python3
"""The rules that change a seat's cities and their wins (`cities_rules.py`),
on batches made by hand.

    python3 beta/cities_rules_test.py
"""

from __future__ import annotations

import json
import pathlib
import tempfile
import unittest

import cities_rules
import science_rules

PROFILE = {"player_contract": "one", "target_mix": "a", "native_competitions": True}
#: Each tag's cities, its points with every victory on and with Diplomatic off.
RULES = {"wide": (0.7, -0.9, -0.3), **{f"good-{i}": (0.2 - i / 100, 0.1, 1.0) for i in range(6)},
         "late": (0.1, 0.6, 0.0), "bare": (-0.3, 0.0, 0.8), "worse": (-0.2, -0.7, -0.9), "idle": (0.03, 5.0, 5.0)}


def batch(number: int, counted: bool, rules: dict = RULES, wins: float = 1.0, **more) -> dict:
    """A report whose rules win `wins` times their points, with their cities
    where `counted`."""
    won = lambda place: [{"tag": tag, "win_delta_pp": wins * worth[place], "win_se_pp": 0.4} for tag, worth in rules.items()]
    ledger = lambda worth: {"unit_ledger": {"cities_lost": {"diff": 9, "se": 1}, **({"cities_150": {"diff": worth[0], "se": 0.02}} if counted else {})}}
    return {"games": 10_000, "profile": PROFILE,
            "continuous_batch_timing": {"started_at": f"2026-12-{number:02}T01:00:00Z", "completed_at": f"2026-12-{number:02}T09:00:00Z"},
            "genes": [{"tag": tag, **ledger(worth)} for tag, worth in rules.items()],
            "genes_by_mask": {"none": {"genes": won(1)}, "diplomatic": {"genes": won(2)}, "diplomatic+religious": {"genes": won(2)}}, **more}


def read(batches: list[dict], **files) -> dict | None:
    with tempfile.TemporaryDirectory() as scratch:
        root = pathlib.Path(scratch)
        for name, text in {str(cities_rules.WORDS): json.dumps({"words": {"wide": "Settles every site."}}),
                           str(cities_rules.LEDGER): json.dumps({"rules": {"deployment_genome": ["good-0"]}}), str(cities_rules.LIVE): "# a note, wide\ngood-1,wide\n"}.items():
            (root / name).parent.mkdir(parents=True, exist_ok=True)
            (root / name).write_text(text, encoding="utf-8")
        folder = root / science_rules.REPORTS
        folder.mkdir(parents=True)
        for number, report in enumerate(batches, start=1):
            (folder / f"2026-12-{number:02}-standard-202612{number:02}T010000Z-abcd.json").write_text(json.dumps(report), encoding="utf-8")
        return cities_rules.cities_rules(root)


class CitiesRules(unittest.TestCase):
    def test_the_rules_are_counted_on_each_side_by_their_wins(self):
        data = read([*(batch(n, False) for n in range(1, 6)), batch(6, True)])
        self.assertEqual([data[key] for key in ("games", "days", "read")], [50_000, ["2026-12-01", "2026-12-05"], 10_000])
        # `idle` adds 0.03 to within 0.02: not told, however much it wins.
        self.assertEqual(data["counts"], {"off": {"adds": [8, 6, 1], "costs": [2, 1, 1]}, "all": {"adds": [8, 1, 1], "costs": [2, 0, 1]}})
        self.assertEqual(len(data["rules"]), cities_rules.NAMED)
        self.assertEqual([row[:4] for row in data["rules"][:3]], [["wide", "Settles every site.", 0.7, "live"], ["good-0", "", 0.2, "on"], ["good-1", "", 0.19, "live"]])
        self.assertEqual(data["rules"][3][3], "off")
        # Five batches of 0.4 a mask, and two masks with the Diplomatic off.
        self.assertEqual(data["rules"][0][4], {"all": [-0.9, 0.35], "off": [-0.3, 0.25]})

    def test_a_batch_whose_cities_are_read_has_none_of_its_wins_read(self):
        """A lucky seat has more cities and more wins, so the batches that
        say which rules add cities say nothing here of who won."""
        data = read([*(batch(n, True) for n in range(1, 5)), *(batch(n, True, wins=100.0) for n in (5, 6, 7))])
        self.assertEqual((data["read"], data["games"], data["days"]), (30_000, 40_000, ["2026-12-01", "2026-12-04"]))
        self.assertEqual(data["rules"][0][4]["off"][0], -0.3)

    def test_too_few_batches_or_rules_say_nothing(self):
        self.assertIsNone(read([batch(n, False) for n in range(1, 8)]), "no batch counts cities")
        self.assertIsNone(read([*(batch(n, False) for n in range(1, 4)), batch(4, True)]), "three batches of wins")
        few = {tag: RULES[tag] for tag in ("wide", "good-0", "good-1", "worse")}
        self.assertIsNone(read([*(batch(n, False, few) for n in range(1, 6)), batch(6, True, few)]))
        self.assertIsNone(read([]))


if __name__ == "__main__":
    unittest.main()
