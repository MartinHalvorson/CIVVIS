#!/usr/bin/env python3
"""How much of self-play's edges the games against the Firaxis AI show."""

from __future__ import annotations

import math
import unittest

import carried_over


def odds(rate: float) -> float:
    return math.log(rate / (1 - rate))


def played(share: float, levels: dict[str, float], edges: list[float], games: int = 100_000) -> dict:
    """Cohorts whose choices win as often as `share` of their edge would have
    them, no luck in it."""
    return {week: [(edge, games, round(games / (1 + math.exp(-(odds(level) + share * edge))))) for edge in edges]
            for week, level in levels.items()}


class TheShare(unittest.TestCase):
    EDGES = [-0.6, 0.0, 0.5]

    def test_it_is_the_part_of_the_edge_the_games_show(self):
        for share in (-0.5, 0.0, 0.4, 1.0, 1.7):
            found, margin = carried_over.share(played(share, {"a": 0.05, "b": 0.3}, self.EDGES))
            self.assertAlmostEqual(found, share, places=2)
            self.assertLess(margin, 0.03)

    def test_a_week_won_often_is_not_read_as_a_choice_that_wins(self):
        # The choice with the edge was made in the week that won five times as
        # often, and won no more than the other choice of its week.
        weeks = {"thin": [(-0.5, 900, 45), (0.5, 100, 5)], "rich": [(-0.5, 100, 25), (0.5, 900, 225)]}
        found, margin = carried_over.share(weeks)
        self.assertAlmostEqual(found, 0.0, places=6)
        pooled, off = carried_over.share({"all": [row for rows in weeks.values() for row in rows]})
        self.assertGreater(pooled - off, 0.5)

    def test_its_margin_narrows_with_the_games(self):
        few, many = (carried_over.share(played(0.5, {"a": 0.1}, self.EDGES, games))[1] for games in (1000, 100_000))
        self.assertAlmostEqual(few / many, 10, delta=0.2)

    def test_games_that_cannot_say_say_nothing(self):
        self.assertIsNone(carried_over.share({}))
        self.assertIsNone(carried_over.share({"a": [(0.1, 40, 0), (0.5, 40, 0)]}))  # never won
        self.assertIsNone(carried_over.share({"a": [(0.1, 4, 4), (0.5, 4, 4)]}))  # always won
        self.assertIsNone(carried_over.share({"a": [(0.5, 40, 9)], "b": [(0.1, 40, 3)]}))  # one choice a week
        # Single-choice cohorts mixed alongside informative cohorts do not alter
        # the fitted share or margin.
        base = played(0.75, {"a": 0.15, "b": 0.35}, self.EDGES, games=5000)
        with_single = {**base, "solo": [(0.5, 500, 100)]}
        self.assertEqual(carried_over.share(base), carried_over.share(with_single))

    def test_small_cohorts_have_no_neyman_scott_bias(self):
        # 1000 matched pairs (N=2, W=1) with true beta = 1.0 and edge gap = 1.0:
        # P(higher wins | W=1) = 1 / (1 + e^-1) = 0.73105858. Unconditional MLE
        # converges to 2*beta = 2.0 (100% inflation); exact conditional logistic
        # regression recovers beta = 1.0.
        n_pairs = 1000
        high_wins = round(n_pairs / (1.0 + math.exp(-1.0)))
        pairs = {}
        for i in range(n_pairs):
            if i < high_wins:
                pairs[f"p{i}"] = [(0.0, 1, 0), (1.0, 1, 1)]
            else:
                pairs[f"p{i}"] = [(0.0, 1, 1), (1.0, 1, 0)]
        found, margin = carried_over.share(pairs)
        self.assertAlmostEqual(found, 1.0, delta=0.02)
        self.assertLess(margin, 0.2)
        # Symmetry check: cohorts with W > N - W use the flipped DP identically.
        flipped = {f"f{i}": [(0.0, 2, 1 if i < high_wins else 2), (1.0, 1, 1 if i < high_wins else 0)] for i in range(n_pairs)}
        found_f, _ = carried_over.share(flipped)
        # Exact P(row2 wins | W=2 in (2,1)) = 2*e^b / (1 + 2*e^b) => e^b = p / (2*(1-p))
        p_obs = high_wins / n_pairs
        expected_b = math.log(p_obs / (2.0 * (1.0 - p_obs)))
        self.assertAlmostEqual(found_f, expected_b, delta=0.02)


class TheEdges(unittest.TestCase):
    def test_turns_are_joined_until_their_seats_can_say(self):
        edges = carried_over.edges_by_turn({"0": [500, 0], "9": [4000, 1200], "11": [6000, 1800], "12": [20_000, 5000], "40": [900, 9]})
        self.assertEqual(sorted(edges), [9, 11, 12, 40])  # never is no turn
        self.assertAlmostEqual(edges[9], odds(0.3))
        self.assertEqual(edges[9], edges[11])
        self.assertAlmostEqual(edges[12], odds(0.25))
        self.assertEqual(edges[40], edges[12])
        self.assertEqual(carried_over.edges_by_turn({"9": [40, 3]}), {})


class TheLessons(unittest.TestCase):
    #: From Monday 2026-11-02: level, victories on, won, day, second city,
    #: third city, the turn its religion was founded.
    FIELDS = ["level", "victories_on", "won", "day", "city2", "city3", "religion"]
    BATCHES = [{"city2": {"12": [40_000, 10_000], "30": [40_000, 4000]}, "religion": {"0": [40_000, 4000], "1": [40_000, 10_000]}},
               {"city2": {"12": [40_000, 10_000], "30": [40_000, 4000]}, "city3": {"20": [9, 1]}}]

    def games(self, *kinds) -> dict:
        return {"level": 8, "first": "2026-11-02", "fields": self.FIELDS, "rows": [row for row, n in kinds for _ in range(n)]}

    def test_each_choice_both_records_hold_is_set_against_the_game(self):
        early, late = [8, 1, 0, 0, 12, 0, 0], [8, 1, 0, 6, 30, 0, 0]
        won = lambda row: [*row[:2], 1, *row[3:]]
        games = self.games((early, 600), (won(early), 200), (late, 720), (won(late), 80),
                           ([5, 1, 1, 0, 30, 0, 0], 900),   # another level
                           ([8, 1, 1, 0, 0, 0, 0], 5))      # no second city: no turn to read
        civs = {"Rome": {("t", "w"): [400, 40]}, "Mali": {("t", "w"): [400, 40]}, "Moon": {("t", "w"): [400, 400]}}
        told = {one["name"]: one for one in carried_over.lessons(games, self.BATCHES, civs, [["Rome", 9000, 2700], ["Mali", 9000, 450]])}
        self.assertEqual(list(told), ["city2", "religion", "civ"])  # too few seats founded a third city
        self.assertEqual(told["religion"], {"name": "religion", "games": 1605})  # no game with one to set the rest beside
        self.assertEqual((told["city2"]["games"], told["civ"]["games"]), (1600, 800))
        self.assertAlmostEqual(told["city2"]["share"], 1.0, delta=0.02)
        self.assertAlmostEqual(told["civ"]["share"], 0.0, places=3)

    def test_weeks_and_victories_stand_apart(self):
        # Won one in two with every victory on, one in ten without; the
        # religion was founded in the first kind of game alone.
        kinds = [([8, 1, won, day, 0, 0, 25], n) for day in (0, 7) for won, n in ((1, 50), (0, 50))]
        kinds += [([8, 3, won, day, 0, 0, 0], n) for day in (0, 7) for won, n in ((1, 10), (0, 90))]
        self.assertEqual(carried_over.lessons(self.games(*kinds), self.BATCHES, {}, []), [{"name": "religion", "games": 400}])

    def test_games_aimed_at_different_victories_stand_apart(self):
        # Won one in two when told to aim for the Religious victory and one in
        # ten for Science; only the first founded a religion.
        kinds = [([8, 1, won, 0, 0, 0, 25, 4], n) for won, n in ((1, 50), (0, 50))] + [([8, 1, won, 0, 0, 0, 0, 1], n) for won, n in ((1, 10), (0, 90))]
        games = {**self.games(*kinds), "fields": [*self.FIELDS, "victory"]}
        self.assertEqual(carried_over.lessons(games, self.BATCHES, {}, []), [{"name": "religion", "games": 200}])

    def test_a_share_too_wide_to_read_is_not_told(self):
        row = lambda won, turn: [8, 1, won, 0, turn, 0, 0]
        self.assertEqual(carried_over.lessons(self.games((row(0, 12), 9), (row(1, 12), 1), (row(0, 30), 9), (row(1, 30), 1)), self.BATCHES, {}, []),
                         [{"name": "city2", "games": 20}, {"name": "religion", "games": 20}])


if __name__ == "__main__":
    unittest.main()
