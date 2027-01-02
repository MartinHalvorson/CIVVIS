#!/usr/bin/env python3
"""What the rules add to a seat and to its wins (`worth_adding.py`), on
batches made by hand.

    python3 beta/worth_adding_test.py
"""

from __future__ import annotations

import json
import pathlib
import tempfile
import unittest

import worth_adding

PROFILE = {"player_contract": "one", "target_mix": "a", "native_competitions": True}
#: Each tag's Production, districts, science and cities, then its points with
#: every victory on and with the Diplomatic off. Errors are 1, 0.1, 1 and 0.1.
RULES = {**{f"good-{i}": (10 - i, 1.0, 0.0, 0.5, 2.0, 1.0) for i in range(6)}, **{f"land-{i}": (1.0, 0.0, 0.0, 0.9 - i / 10, 0.0, 1.0) for i in range(5)},
         "harm": (4.0, 0.0, 9.0, 0.0, -2.0, 0.0), "less": (-5.0, 0.0, 0.0, -0.5, 0.0, -1.0), "idle": (2.9, 0.29, 2.9, 0.29, 9.0, 9.0)}


def batch(number: int, counted: bool, rules: dict = RULES, wins: float = 1.0, voted: int = 30, **more) -> dict:
    """A report whose rules win `wins` times their points, with what they add
    where `counted`; science is in every report, as it is in the real ones.
    With every victory on, `voted` of 100 games end in a Diplomatic one."""
    won = lambda place: [{"tag": tag, "win_delta_pp": wins * worth[place], "win_se_pp": 0.4} for tag, worth in rules.items()]
    built = lambda worth: {"production_150": {"diff": worth[0], "se": 1}, "districts_150": {"diff": worth[1], "se": 0.1}, "cities_150": {"diff": worth[3], "se": 0.1}}
    ends = lambda diplomatic: {"civvis": {"won_by": {"diplomatic": diplomatic, "science": 60 - diplomatic // 2}}, "science": {"won_by": {"science": 40 - diplomatic + diplomatic // 2}}}
    return {"games": 60_000, "profile": PROFILE,
            "continuous_batch_timing": {"started_at": f"2026-12-{number:02}T01:00:00Z", "completed_at": f"2026-12-{number:02}T09:00:00Z"},
            "genes": [{"tag": tag, "science_end": {"diff": worth[2], "se": 1}, "unit_ledger": {"cities_lost": {"diff": 9, "se": 1}, **(built(worth) if counted else {})}}
                      for tag, worth in rules.items()],
            "endings": {"by_mask_target": {"none": ends(voted), "diplomatic": ends(0), "diplomatic+religious": ends(0)}},
            "genes_by_mask": {mask: {"games": 20_000, "genes": won(place)} for mask, place in (("none", 4), ("diplomatic", 5), ("diplomatic+religious", 5))}, **more}


def read(batches: list[dict]) -> dict | None:
    with tempfile.TemporaryDirectory() as scratch:
        root = pathlib.Path(scratch)
        for name, text in {worth_adding.WORDS: json.dumps({"words": {"good-0": "Builds first."}}), worth_adding.LIVE: "# a note, good-2\ngood-1,land-0\n",
                           worth_adding.LEDGER: json.dumps({"rules": {"deployment_genome": ["good-0"]}})}.items():
            (root / name).parent.mkdir(parents=True, exist_ok=True)
            (root / name).write_text(text, encoding="utf-8")
        folder = root / worth_adding.REPORTS
        folder.mkdir(parents=True)
        for number, report in enumerate(batches, start=1):
            (folder / f"2026-12-{number:02}-standard-202612{number:02}T010000Z-abcd.json").write_text(json.dumps(report), encoding="utf-8")
        return worth_adding.worth_adding(root)


class WorthAdding(unittest.TestCase):
    def test_the_rules_that_add_each_thing_are_counted_by_their_wins(self):
        data = read([*(batch(n, False) for n in range(1, 6)), batch(6, True)])
        days = ["2026-12-01", "2026-12-05"]
        self.assertEqual((data["sets"], data["waits"], data["read"]), ([["off", 200_000, days], ["all", 100_000, days]], {}, 60_000))
        # `idle` adds 2.9 errors of everything: not told, however much it wins.
        # One rule adds science: too few to tell.
        self.assertEqual([(one["name"], one["adds"], one["costs"]) for one in data["measures"]], [
            ("districts", {"all": [6, 6, 0], "off": [6, 6, 0]}, {"all": [0, 0, 0], "off": [0, 0, 0]}),
            ("production", {"all": [7, 6, 1], "off": [7, 6, 0]}, {"all": [1, 0, 0], "off": [1, 0, 1]}),
            ("cities", {"all": [11, 6, 0], "off": [11, 11, 0]}, {"all": [1, 0, 0], "off": [1, 0, 1]})])
        self.assertEqual(data["any"], {"all": [14, 7, 1], "off": [14, 12, 1]})
        # Cities by themselves; one rule adds Production and no cities.
        self.assertEqual(data["apart"], [{"has": "cities", "lacks": "production", "all": [5, 0, 0], "off": [5, 5, 0]}])

    def test_the_rules_that_add_the_most_are_told_one_by_one(self):
        data = read([*(batch(n, False) for n in range(1, 6)), batch(6, True)])
        rules = {one["name"]: one["rules"] for one in data["measures"]}
        self.assertEqual([len(told) for told in rules.values()], [worth_adding.NAMED] * 3)
        self.assertEqual(rules["production"][:2], [["good-0", 10.0], ["good-1", 9.0]])
        self.assertEqual(rules["cities"][:2], [["land-0", 0.9], ["land-1", 0.8]])
        self.assertEqual(set(data["rules"]), {tag for told in rules.values() for tag, _ in told})
        # Five batches of 0.4 a mask, and two masks with the Diplomatic off.
        self.assertEqual(data["rules"]["good-0"], ["Builds first.", "on", {"all": [2.0, 0.35], "off": [1.0, 0.25]}])
        self.assertEqual([data["rules"][tag][1] for tag in ("good-1", "good-2", "land-0")], ["live", "off", "live"])

    def test_a_batch_whose_amounts_are_read_has_none_of_its_wins_read(self):
        """A lucky seat has built more and won more, so the batches that say
        what a rule adds say nothing here of who won."""
        data = read([*(batch(n, True) for n in range(1, 5)), *(batch(n, True, wins=100.0) for n in (5, 6, 7))])
        self.assertEqual((data["read"], data["sets"][0]), (180_000, ["off", 160_000, ["2026-12-01", "2026-12-04"]]))
        self.assertEqual(data["rules"]["good-0"][2]["off"][0], 1.0)

    def test_every_amount_is_read_off_the_same_batches(self):
        """A batch that counts cities alone would tell more of the rules that
        add cities, the small ones, and those win less often."""
        part = batch(6, True)
        for rule in part["genes"]:
            del rule["unit_ledger"]["production_150"]
        self.assertEqual(read([*(batch(n, False) for n in range(1, 6)), part, batch(7, True)])["read"], 60_000)
        self.assertIsNone(read([*(batch(n, False) for n in range(1, 6)), part]))

    def test_only_the_newest_batches_of_one_contract_are_read(self):
        self.addCleanup(setattr, worth_adding, "GAMES", worth_adding.GAMES)
        worth_adding.GAMES = 300_000
        mixed = {**PROFILE, "table_mix": "cpl:70,standard:30"}
        data = read([batch(1, False, wins=9.0), batch(2, False), batch(3, False, wins=9.0, profile={**PROFILE, "player_contract": "two"}), *(batch(n, False) for n in (4, 5, 6)), batch(7, True, profile=mixed)])
        self.assertEqual((data["sets"][1][1:], data["rules"]["good-0"][2]["all"][0]), ([80_000, ["2026-12-02", "2026-12-06"]], 2.0))

    def test_wins_are_read_off_games_that_end_as_today_s_do(self):
        """2026-12-24: most of the games with every victory on were from when
        the World Congress decided nine in ten of them (#9112), and what a
        rule was worth there says little of what it is worth now."""
        old = [batch(n, False, wins=50.0, voted=90) for n in range(1, 6)]
        data = read([*old, batch(6, False), batch(7, False), batch(8, True)])
        # Too few since: not told, and the page says how many there are.
        self.assertEqual((data["sets"], data["waits"]), ([["off", 280_000, ["2026-12-01", "2026-12-07"]]], {"all": [40_000, 60_000]}))
        self.assertEqual([list(data["any"]), list(data["measures"][0]["adds"]), list(data["rules"]["good-0"][2])], [["off"]] * 3)
        data = read([*old, batch(6, False), batch(7, False, voted=44), batch(8, False, voted=16), batch(9, True)])
        self.assertEqual((data["sets"][1], data["waits"]), (["all", 60_000, ["2026-12-06", "2026-12-08"]], {}))
        self.assertEqual(data["rules"]["good-0"][2]["all"][0], 2.0)

    def test_too_few_batches_or_rules_say_nothing(self):
        self.assertIsNone(read([batch(n, False) for n in range(1, 8)]), "no batch counts what was built")
        self.assertIsNone(read([batch(1, False), batch(2, True)]), "40,000 games of wins")
        few = {tag: RULES[tag] for tag in ("good-0", "good-1", "land-0", "less")}
        self.assertIsNone(read([*(batch(n, False, few) for n in range(1, 6)), batch(6, True, few)]))
        self.assertIsNone(read([]))


if __name__ == "__main__":
    unittest.main()
