"""Technical remap evidence and token accounting for private 4v4 games."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_remap as remap  # noqa: E402


def vote(name, *yes):
    return {"roll": name, "kind": "vote", "turn": 10, "votes": [i in yes for i in range(8)]}


def snapshot(sites="4:0:3,8:0:5,12:0:7"):
    result = {"board": "84x54/921", "minors": "CIVILIZATION_A@50:31"}
    for slot in range(8):
        result[f"start.{slot}"] = f"0,{slot}"
        result[f"expansion.{slot}"] = sites
    return result


class MapReview(unittest.TestCase):
    def test_city_targets(self):
        for selected in ("pangaea", "east_west", "rich_highlands", "rich_riverlands", "lakes", "seven_seas"):
            self.assertEqual(remap.cities(selected), 4)
        three = snapshot("4:0:3,8:0:7")
        for selected in ("tilted_axis", "primordial", "continents_islands"):
            self.assertFalse(remap.flags(three, "", selected, 4))
        self.assertEqual(len(remap.flags(three, "", "lakes", 1)), 8)
        with self.assertRaises(ValueError):
            remap.cities("continents")

    def test_review_missing_or_invalid_witness(self):
        self.assertFalse(remap.flags(snapshot(), "", "lakes", 2))
        for sample in ("review", "", "missing", "4:0:3,4:0:3,8:0:5", "4:0:3,8:0:5,12:0:8",
                       "0:1:2,4:0:3,8:0:4", "4:0:3,8:0:5,50:31:7", "4:0:3,8:0:5,84:0:7"):
            state = snapshot()
            state["expansion.5"] = sample
            flags = remap.flags(state, "", "lakes", 10)
            self.assertEqual(len(flags), 1, sample)
            self.assertIn("slot 5", flags[0])

    def test_complete_after_turn_ten_and_loss_even_on_turn_ten(self):
        done = "CPLREVIEW complete\n"
        self.assertFalse(remap.flags(snapshot(), done, "lakes", 11))
        for report in ("", done + done, done + "CPLLOSS x", done + "CPLLOSS 11 3"):
            self.assertTrue(remap.flags(snapshot(), report, "lakes", 11))
        self.assertEqual(remap.flags(snapshot(), "CPLLOSS 10 6\n" + done, "lakes", 20),
                         ["check disaster in slot 6 on turn 10"])


class Vote(unittest.TestCase):
    def test_two_two_split_uses_a_token_and_nays_end_the_vote(self):
        passed = dict(vote("a", 0, 3, 2), confirm=11)
        self.assertEqual(remap.replay([passed]), {"unused": [2], "final": None, "rolls": 1})
        result = remap.replay([passed, vote("b", 4)])
        self.assertEqual(result, {"unused": [2], "final": "b", "rolls": 2})
        with self.assertRaisesRegex(ValueError, "without a token"):
            remap.replay([passed, vote("b", 6)])

    def test_technical_before_voting_leaves_both_tokens(self):
        event = dict(kind="technical", turn=10, roll="a", evidence="reviewed: start gap nine")
        self.assertEqual(remap.replay([event])["unused"], [1, 2])
        self.assertEqual(remap.replay([event, vote("b", 0, 2)])["final"], "b")
        for bad in (dict(turn=11), dict(votes=[False] * 8), dict(evidence="")):
            with self.assertRaises(ValueError):
                remap.replay([dict(event, **bad)])

    def test_two_successes_or_both_teams_in_one_vote(self):
        both = dict(vote("a", 1, 2, 5, 6), confirm=11)
        keep = dict(roll="c", kind="keep", turn=10)
        self.assertEqual(remap.replay([both, keep])["final"], "c")
        a = dict(vote("a", 2, 7), confirm=11)
        b = dict(vote("b", 0, 6), confirm=11)
        self.assertEqual(remap.replay([a, b, keep])["unused"], [])
        with self.assertRaises(ValueError):
            remap.replay([both, vote("c")])
        with self.assertRaises(ValueError):
            remap.replay([a, keep])

    def test_reject_reused_rolls_votes_and_malformed_decisions(self):
        success = dict(vote("a", 0, 3), confirm=11)
        for decisions in ([success, vote("a")], [vote("a"), vote("b")], [vote("a", 0, 3)],
                          [dict(success, confirm=10)], [dict(success, turn=9)], [dict(vote("a"), votes=[0] * 8)],
                          [dict(success, votes=[True])], [dict(vote("a"), confirm=11)], [None], {}):
            with self.assertRaises(ValueError):
                remap.replay(decisions)


if __name__ == "__main__":
    unittest.main()
