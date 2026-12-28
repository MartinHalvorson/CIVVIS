"""The October 2026 Premier League draft for private games."""

from __future__ import annotations

import json
import os
import sqlite3
import sys
import unittest
from contextlib import closing
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_draft as d  # noqa: E402


class Draft(unittest.TestCase):
    def test_regular_season_pool_and_orders(self):
        self.assertEqual((len(d.LEADERS), len(d.COASTAL)), (89, 18))
        games = [d.generate(str(i)) for i in range(160)]
        self.assertEqual({game["map"] for game in games}, set(d.MAPS))
        for game in games:
            self.assertEqual([t for t, _ in game["map_bans"]], [1, 2] * 4)
            self.assertEqual([t for t, _, _ in game["actions"]],
                             [1, 2] * 5 + [1, 2, 2, 1] + [2, 1] * 3 + [2, 1, 1, 2])
            self.assertEqual([verb for _, verb, _ in game["actions"]],
                             ["ban"] * 10 + ["pick"] * 4 + ["ban"] * 6 + ["pick"] * 4)
            self.assertEqual(len({name for _, _, name in game["actions"]}), 24)
            self.assertEqual({name for _, verb, name in game["actions"] if verb == "pick"},
                             set(game["seats"]))
            if game["map"] == "east_west":
                self.assertFalse(d.MALI.intersection(name for _, _, name in game["actions"]))
                self.assertFalse(d.COASTAL.intersection(game["seats"][4:]))

    def test_seed_and_json_are_stable(self):
        first = d.generate("9")
        self.assertEqual(d.validate(json.loads(json.dumps(first))), d.generate("9"))
        self.assertEqual(first["map"], "east_west")
        self.assertNotEqual(first, d.generate("10"))

    def test_selected_map_preserves_the_transcript_and_automatic_bans(self):
        for name in d.MAPS:
            game = d.generate("0", survivor=name)
            self.assertEqual(game["map"], name)
            self.assertEqual(len(game["map_bans"]), 8)
            self.assertEqual(d.validate(game), game)
        east = d.generate("0", survivor="east_west")
        self.assertEqual(east["seats"][:2], ["LEADER_DIDO", "LEADER_LIME_PHOE_AHIRAM"])
        first = d.generate("9")
        self.assertEqual(d.generate("9", survivor=first["map"]), first)
        blocked = d.rotation([[first, d.generate("10")]])
        with self.assertRaisesRegex(ValueError, "unavailable"):
            d.generate("11", blocked, survivor=blocked["maps"][0])
        with self.assertRaisesRegex(ValueError, "unavailable"):
            d.generate("11", survivor="continents")

    def test_invalid_map_bans_and_survivor(self):
        for item in (None, [], [2, "lakes"], [True, "lakes"], [1, "fractal"]):
            game = d.generate("0")
            game["map_bans"][0] = item
            with self.assertRaises(ValueError):
                d.validate(game)
        game = d.generate("0")
        game["map"] = game["map_bans"][0][1]
        with self.assertRaisesRegex(ValueError, "survivor"):
            d.validate(game)

    def test_ban_pick_rotation_and_duplicate_leaders(self):
        for i in (0, 10, 14, 20):
            game = d.generate("0")
            game["actions"][i][0] = 3 - game["actions"][i][0]
            with self.assertRaisesRegex(ValueError, "order"):
                d.validate(game)
        for item in (None, [], "LEADER_INVALID", "LEADER_MANSA_MUSA", "LEADER_SUNDIATA_KEITA"):
            game = d.generate("9")
            game["actions"][11][2] = item
            with self.assertRaisesRegex(ValueError, "unavailable"):
                d.validate(game)
        game = d.generate("0")
        game["actions"][11][2] = game["actions"][0][2]
        with self.assertRaisesRegex(ValueError, "unavailable"):
            d.validate(game)

    def test_seat_swaps_within_a_team(self):
        game = d.generate("0")
        seats = game["seats"]
        seats[0], seats[5] = seats[5], seats[0]
        d.validate(game)
        seats[0], seats[4] = seats[4], seats[0]
        with self.assertRaisesRegex(ValueError, "team"):
            d.validate(game)

    def test_east_west_backlines_for_both_teams(self):
        for a, b in ((0, 5), (1, 7), (3, 6), (2, 4)):
            game = d.generate("31" if a in (0, 3) else "61")
            seats = game["seats"]
            self.assertIn(seats[a], d.COASTAL)
            seats[a], seats[b] = seats[b], seats[a]
            with self.assertRaisesRegex(ValueError, "front line"):
                d.validate(game)

    def test_diversity_counts_only_appearances_and_resets_only_banned_entries(self):
        one, two, three = (d.generate(str(i)) for i in range(3))
        first = [one] * 4 + [two] * 3 + [three] * 2
        bans = d.rotation([first])
        self.assertEqual(bans["maps"], [one["map"], two["map"]])
        self.assertEqual(len(bans["leaders"]), 8)
        self.assertTrue(set(bans["leaders"]).issubset(set(one["seats"] + two["seats"] + three["seats"])))
        second = [d.generate(str(i), bans) for i in range(3)]
        for game in second:
            self.assertEqual([t for t, _ in game["map_bans"]], [1, 2] * 3)
            self.assertFalse(set(bans["leaders"]).intersection(name for _, _, name in game["actions"]))
            with self.assertRaisesRegex(ValueError, "round bans"):
                d.validate(game, d.rotation([]))
        next_bans = d.rotation([first, second])
        self.assertIn(three["map"], next_bans["maps"])
        for key in bans:
            self.assertFalse(set(bans[key]).intersection(next_bans[key]))

    def test_invalid_history_or_incomplete_announcement(self):
        for invalid in (None, {}, [[]], [[d.generate("0")]]):
            with self.assertRaises(ValueError):
                d.rotation(invalid)
        with self.assertRaisesRegex(ValueError, "round"):
            d.generate("0", {"maps": ["lakes"], "leaders": []})
        with self.assertRaisesRegex(ValueError, "duplicate"):
            d.generate("0", {"maps": ["lakes", "lakes"], "leaders": []})

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires a loaded private CPL game")
    def test_pool_and_coast_match_installed_game(self):
        path = Path(os.environ["CIVVIS_CPL_DATABASE"]).resolve()
        config = path.with_name("DebugConfiguration.sqlite")
        with closing(sqlite3.connect(config.as_uri() + "?mode=ro", uri=True)) as db:
            rows = dict(db.execute("SELECT LeaderType, CivilizationType FROM Players "
                                   "WHERE Domain='Players:Expansion2_Players' AND HumanPlayable"))
        self.assertEqual(rows, d.CIVILIZATIONS)
        with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)) as db:
            self.assertEqual(d.verify_roster(db), {"leaders": 89, "coastal": 18})


if __name__ == "__main__":
    unittest.main()
