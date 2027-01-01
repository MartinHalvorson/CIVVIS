"""Every deployment agent can play, including at tables too small to seat all nine."""
from collections import Counter
import json
from pathlib import Path
import re
import subprocess
import sys
import unittest

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from tools import strategy_roster as roster  # noqa: E402
from tools.civ6_control import ffa_series  # noqa: E402


class Rotation(unittest.TestCase):
    order = "tourist holy jack tally siege forward swing foundry moonshot".split()
    ratings = {key: {"elo": 2000 - i} for i, key in enumerate(order)}

    def test_the_live_roster_follows_the_deployment_roster(self):
        source = (HERE.parent / "src/strategies.rs").read_text(encoding="utf-8")
        players = re.findall(r'PlayerStrategy \{\s*id: "(\w+)",\s*handle: "(\w+)",[^}]*?chassis: Chassis::Deployment,', source)
        self.assertEqual(players, list(roster.AGENT_HANDLES.items()))
        self.assertCountEqual(roster.AGENTS, self.order)
        self.assertEqual(len(set(roster.AGENT_LANES.values())), 9)
        self.assertTrue(any(set(field.split()) == set(roster.AGENTS) for field in ffa_series.POOLS["mixed"]))

    def test_every_eligible_reserve_gets_the_same_number_of_games(self):
        for seats, excluded, games, appearances in ((5, (), 3, 1), (4, (), 6, 1), (5, ("swing",), 5, 2)):
            with self.subTest(seats=seats, excluded=excluded):
                available = [name for name in self.order if name not in excluded]
                counts = Counter()
                for game in range(1, games + 1):
                    hand = roster.series_agents(self.ratings, game, seats, excluded)
                    self.assertEqual(hand, roster.series_agents(self.ratings, game, seats, excluded))
                    self.assertEqual(len(hand), seats)
                    self.assertEqual(len(set(hand)), seats)
                    self.assertTrue(set(available[:3]).issubset(hand))
                    counts.update(hand)
                self.assertEqual(counts, {key: games if i < 3 else appearances
                                          for i, key in enumerate(available)})

    def test_only_eligible_leaders_are_pinned_and_ties_follow_roster_order(self):
        self.assertEqual(roster.ranked({}), list(roster.AGENTS))
        self.assertEqual(roster.ranked({"holy": {"elo": -1}, "jack": {"elo": -1}})[:2], ["jack", "holy"])
        self.assertCountEqual(roster.series_agents(self.ratings, 7, 3, {"holy"}), ("tourist", "jack", "tally"))
        for game, seats in ((0, 5), (1, 0), (1, 10)):
            with self.assertRaises(ValueError):
                roster.series_agents(self.ratings, game, seats)

    def test_the_ten_player_runner_uses_the_published_eligible_leaders(self):
        ratings = json.loads((HERE.parent / "data/strategy_elo.json").read_text(encoding="utf-8"))["ratings"]
        order = roster.ranked(ratings, excluded={"swing"})
        for game in (1, 2):
            hand = subprocess.check_output([sys.executable, roster.__file__, str(game)], text=True)
            self.assertCountEqual(hand.strip().split(","), order[:3] + order[2*game+1:2*game+3])


if __name__ == "__main__":
    unittest.main()
