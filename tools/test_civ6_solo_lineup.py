"""What the Single Player app gives each worker after Choose AI."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_solo as solo  # noqa: E402


class ChooseAI(unittest.TestCase):
    def goals(self, lineup, seats=(1, 2, 3, 4, 5), victory="civvis", **options):
        table = solo.Table(Path("/r"), "t", Path("/r/o.sqlite"), Path("/b"), [], {}, mock.Mock(), victory)
        event = {"lineup": lineup, "seats": list(seats), "turn": 1, **options}
        with mock.patch.object(solo.hotseat.Brains, "start_all") as start:
            self.assertEqual(table.seat(event, mock.Mock()), list(seats))
        if not seats:
            start.assert_not_called()
            self.assertIsNone(table.brains)
            return {}
        start.assert_called_once_with()
        return {seat: table.brains.lane(seat) for seat in seats}

    def test_strongest_matches_the_mods_seed_and_original_computer_order(self):
        # Plan.lua counts from zero. Culture goes to the third computer at seed 3.
        seats = (11, 1, 9, 4, 2)
        want = {1: "science", 2: "science", 4: "culture", 9: "science", 11: "science"}
        self.assertEqual(self.goals("strong", seats, seed="3"), want)
        self.assertEqual(self.goals("strong", sorted(seats), seed="3", turn=90), want)
        self.assertEqual(self.goals("strong", seats, seed="-1")[2], "culture")
        self.assertEqual(self.goals("strong", seats, seed="nil")[1], "culture")

    def test_strongest_obeys_the_victory_switches_and_leaves_duels_alone(self):
        for race, goal in (("technology", "science"), ("culture", "culture")):
            self.assertEqual(set(self.goals("strong", open=[race]).values()), {goal})
        closed = {"open": ["religious", "diplomatic"], "seed": "7"}
        self.assertEqual(self.goals("strong", **closed), self.goals("mixed", **closed))
        self.assertEqual(self.goals("strong", [3]), {3: "civvis"})

    def test_jack_lets_each_decider_choose_its_own_target(self):
        self.assertEqual(set(self.goals("jack", seed="7").values()), {"civvis"})
        self.assertEqual(set(self.goals("jack", victory="score").values()), {"score"})
        self.assertEqual(set(self.goals("strong", victory="domination").values()), {"domination"})

    def test_only_the_rivals_barred_from_prophets_drop_holy_roller(self):
        self.assertEqual(self.goals("holy", [1, 2, 5], no_religion=[2]),
                         {1: "religious", 2: "civvis", 5: "religious"})
        self.assertEqual(set(self.goals("holy", no_religion=[]).values()), {"religious"})

    def test_specialists_respect_reported_victories_and_older_games(self):
        for choice, race, goal in (("holy", "religious", "religious"), ("moonshot", "technology", "science"),
                                   ("tourist", "culture", "culture"), ("swing", "diplomatic", "diplomatic"),
                                   ("siege", "conquest", "domination")):
            self.assertEqual(set(self.goals(choice).values()), {goal})
            self.assertEqual(set(self.goals(choice, open=[race]).values()), {goal})
            self.assertEqual(set(self.goals(choice, open=[]).values()), {"civvis"})
            others = [key for key in solo.RACES if key != race]
            self.assertEqual(set(self.goals(choice, open=others).values()), {"civvis"})

    def test_default_split_and_stock_keep_their_seats(self):
        for lineup, seats in (("mixed", [1, 2, 3, 4, 5]), (None, [1, 2]), ("split", [1, 3, 5])):
            event = {"lineup": lineup, "seed": "3"}
            self.assertEqual(self.goals(lineup, seats, seed="3"), solo.share_out(seats, event))
        self.assertEqual(self.goals("firaxis", []), {})


if __name__ == "__main__":
    unittest.main()
