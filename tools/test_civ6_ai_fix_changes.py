from __future__ import annotations

import math
import random
import unittest

import civ6_ai_fix_changes as changes


class Changes(unittest.TestCase):
    def test_a_pair_shows_every_seat_with_and_without_every_change(self) -> None:
        for index in range(0, 24, 2):
            one, two = changes.hands(index), changes.hands(index + 1)
            for seat in changes.SEATS:
                self.assertEqual(sorted(one[seat] + two[seat]), sorted(changes.CHANGES))

    def test_every_game_has_a_build_of_its_own(self) -> None:
        builds = [changes.stamp(changes.hands(index)) for index in range(12)]
        self.assertEqual(len(set(builds)), 12)
        self.assertNotIn(changes.rivals.files()["CivvisRivals.lua"].split('"', 2)[1], builds)

    def test_a_hand_nobody_holds_is_refused(self) -> None:
        for wrong in ("1=s", "1=x,2=,3=,4=,5="):
            with self.assertRaises(ValueError):
                changes.rivals.dealt(wrong)

    def games(self, worth: dict[str, float], noise: float, count: int) -> list[dict]:
        pick, out = random.Random(3), []
        for index in range(2 * count):
            held = changes.hands(index)
            land = random.Random(index // 2)
            level = pick.gauss(0, 0.2)
            openings = dict(zip(changes.SEATS, land.sample(("holy", "tourist", "moonshot", "swing", "siege"), 5)))
            majors = {seat: {"player": seat, "fix": openings[seat] + "|moonshot|34|0",
                             "science": math.exp(4 + land.gauss(0, 0.5) + level + pick.gauss(0, noise)
                                                 + sum(worth.get(letter, 0) for letter in held[seat]
                                                       if openings[seat] in changes.OPENINGS.get(letter, openings.values())))}
                      for seat in changes.SEATS}
            out.append({"build": changes.stamp(held), "problem": None, "turns": {100: majors}, "winner": 1})
        pick.shuffle(out)
        return out

    def test_the_fit_finds_what_was_put_in(self) -> None:
        both = changes.pairs(self.games({"s": 0.3, "r": -0.1}, 0.001, 6), 6)
        count, found = changes.read(both, 100, "science")
        self.assertEqual(count, 6)
        for letter in changes.CHANGES:
            self.assertAlmostEqual(found[letter][0], {"s": 0.3, "r": -0.1}.get(letter, 0), delta=0.01)
        self.assertIn("#9150", changes.report(both))

    def test_the_interval_holds_what_it_says(self) -> None:
        inside = total = 0
        for seed in range(60):
            pick = random.Random(seed)
            rows = [[([1.0 if letter in changes.hands(2 * n)[seat] else -1.0 for letter in changes.CHANGES], pick.gauss(0, 1))
                     for seat in changes.SEATS] for n in range(6)]
            for value, reach in changes.fit(rows).values():
                inside, total = inside + (abs(value) <= reach), total + 1
        self.assertGreater(inside / total, 0.91)
        self.assertLess(inside / total, 0.985)

    def test_a_game_without_its_partner_or_with_a_fault_is_left_out(self) -> None:
        games = self.games({}, 0.1, 3)
        self.assertEqual(len(changes.pairs(games, 6)), 3)
        games[0]["problem"] = "the game has no ending"
        self.assertEqual(len(changes.pairs(games, 6)), 2)


if __name__ == "__main__":
    unittest.main()
