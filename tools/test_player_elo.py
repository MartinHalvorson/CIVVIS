"""Data boundaries and identities behind the offline player rating."""

from __future__ import annotations

import gzip
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))


@unittest.skipUnless(importlib.util.find_spec("numpy"), "the offline fit needs NumPy")
class PlayerCalibration(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        from game_elo import player
        cls.tool = player

    def test_stock_only_and_a_defeat_without_a_winner(self):
        summary = dict(configured=True, speed="GAMESPEED_ONLINE", difficulty="DIFFICULTY_DEITY",
                       seat=dict(players=6, local_player=0, map_seed=7),
                       outcome=dict(kind="defeat", turn=35))
        events = gzip.compress(json.dumps(dict(kind="state", cities=[], turn=30)).encode())
        read = self.tool.civ6.game_of
        self.assertIsNone(read("run", summary, lambda _: events), "the original fit needs a winner")
        game = read("run", summary, lambda _: events, player_calibration=True)
        self.assertEqual((game["winner"], game["seed"]), (-1, 7))
        summary["outcome"] = dict(kind="victory", turn=35, team=0)
        summary["rival_mods_active"] = ["other"]
        self.assertIsNone(read("run", summary, self.fail, player_calibration=True))
        self.assertEqual(read("run", summary, lambda _: events)["winner"], 0)

    def test_one_vote_per_map_even_after_a_resume(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "samples.gz"
            with gzip.open(path, "wt") as stream:
                for seed, count in [(0, 5), (1, 2), (0, 1), (1, 7)]:
                    print(json.dumps(dict(run=str(count), seed=seed, samples=[{}] * count)), file=stream)
            self.assertEqual([g["run"] for g in self.tool.games_at(path)], ["5", "7"])

    def test_equal_chances_recover_the_fixed_ladder(self):
        for seats in (2, 6):
            for level, rating in self.tool.civ6.LEVELS.items():
                games = [dict(players=seats, level=level, winner=i) for i in range(seats)]
                self.assertAlmostEqual(self.tool.rating(games), rating)
                games.append(dict(players=seats, level=level, winner=-1))
                self.assertLess(self.tool.rating(games), rating)

    def test_custom_victories_use_the_pooled_reference(self):
        p = self.tool
        for off, expected in [([], "all"), ([p.DIPLO], "noDiplo"), ([p.RELIGION, p.DIPLO], "neither"),
                              (["VICTORY_CULTURE"], "six")]:
            self.assertEqual(p.group(dict(players=6, off=off)), expected)
            self.assertEqual(p.group(dict(players=2, off=off)), "duel")

    def test_rust_and_lua_ship_the_same_fit(self):
        p = self.tool
        model = json.loads((p.civ6.ROOT / "data/player_elo.json").read_text(encoding="utf-8"))
        report = p.civ6.LUA.read_text(encoding="utf-8")
        self.assertEqual(report, p.updated(report, model))

    def test_partial_corpus_cannot_overwrite_the_fit(self):
        with self.assertRaisesRegex(ValueError, "wins and losses"):
            self.tool.fit([dict(players=2, winner=0, level="prince")])


if __name__ == "__main__":
    unittest.main()
