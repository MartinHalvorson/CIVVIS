#!/usr/bin/env python3
"""A paired win belongs to the controlled seats of two verified games."""

from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_lab_wins as wins  # noqa: E402


class Results(unittest.TestCase):
    def setUp(self):
        lab = tempfile.TemporaryDirectory()
        self.addCleanup(lab.cleanup)
        self.lab = Path(lab.name)
        for arm, stamp in (("a", "a" * 12), ("b", "b" * 12)):
            path = self.lab / "arms" / arm
            path.mkdir(parents=True)
            (path / "CivvisTrialRivals.lua").write_text(f'local build = "{stamp}"\n')
            (path.parent / f"{arm}.build").write_text("whole item")
        self.game("s1", "a", 0)
        self.game("s1", "b", 3)

    def game(self, start, arm, winner, *, difficulty="DIFFICULTY_WARLORD", seed=82, seats="1,3", fault=False):
        path = self.lab / "out" / start / arm
        path.mkdir(parents=True, exist_ok=True)
        settings = dict(Difficulty=difficulty, MapSeed=seed, GameSeed=seed)
        note = dict(start=start, setup=settings, arm=arm, seats=seats, save=None, rest="", ending="won on turn 171")
        (path / "lab.json").write_text(json.dumps(note))
        # Team numbers need not be the slot numbers. A defeated player might
        # no longer be in the last Turn event.
        table = [dict(player=i, team=10-i, leader=f"l{i}", civ=f"c{i}") for i in range(6)]
        seat = dict(kind="seat", ruleset="RULESET_EXPANSION_2", map="Continents.lua", size="MAPSIZE_SMALL",
                    speed="GAMESPEED_ONLINE", difficulty=difficulty, map_seed=seed, game_seed=seed,
                    players=6, local_player=0, rival_mods=[wins.TRIAL_ID], max_turns=250, modes=[],
                    victories=dict(technology=True, conquest=True, diplomatic=True))
        auto = dict(kind="autoplay", seat=0, started=True, ai_fix_trial=True, ai_fix_build=arm * 12,
                    turn=1, ai_fix_seats=seats, ai_fix_lineup="mixed", majors=table)
        early = [dict(m, fix="swing" if str(m["player"]) in seats.split(",") else None) for m in table]
        if fault:
            early[1]["fix_fault"] = "2: a command failed"
        turns = [dict(kind="turn", self_play=True, turn=t, majors=early[:n]) for t, n in [(2, 6), (171, 5)]]
        victory = dict(kind="victory", turn=171, victory_type="VICTORY_DIPLOMATIC", team=10-winner)
        self.write(path, [dict(x, run=f"{start}-{arm}") for x in [seat, auto, *turns, victory]])

    def write(self, path, events):
        (path / "events.jsonl").write_text("".join(json.dumps(x) + "\n" for x in events))

    def report(self, *starts):
        return wins.report(self.lab, "a", "b", list(starts) or ["s1"])

    def test_slot_zero_counts_and_levels_stay_separate(self):
        self.game("s2", "a", 2, difficulty="DIFFICULTY_DEITY", seed=17, seats="2,4")
        self.game("s2", "b", 1, difficulty="DIFFICULTY_DEITY", seed=17, seats="2,4", fault=True)
        result = self.report("s1", "s2")
        self.assertFalse(result["skipped"])
        self.assertEqual(result["levels"]["DIFFICULTY_WARLORD"]["gains"], 1)
        self.assertEqual(result["levels"]["DIFFICULTY_DEITY"]["losses"], 1)
        self.assertEqual(result["total"]["base"], dict(wins=1, slot_zero=1, faults=0))
        self.assertEqual(result["total"]["arm"], dict(wins=1, slot_zero=0, faults=1))
        self.assertEqual(result["pairs"][0]["arm"]["winner"], 3)
        self.assertIn("DIFFICULTY_WARLORD", wins.show(result))

    def test_two_sided_test_uses_only_the_maps_that_change_winner_side(self):
        def outcome(a, b):
            return dict(base=dict(won=a, winner=1, faults=[]), arm=dict(won=b, winner=1, faults=[]))
        gains = [outcome(False, True)] * 6
        ties = [outcome(False, False), outcome(True, True)] * 12
        self.assertEqual(wins.tally(gains + ties)["p"], 2 / 64)
        self.assertEqual(wins.tally(gains + [outcome(True, False)])["p"], 16 / 128)
        self.assertEqual(wins.tally(ties)["p"], 1)

    def test_reject_another_game_another_build_or_another_deal(self):
        path = self.lab / "out/s1/b"
        original = [json.loads(s) for s in (path / "events.jsonl").read_text().splitlines()]
        for i, change, why in [
            (0, dict(game_seed=0), "game_seed"), (0, dict(victories={}), "victories"),
            (0, dict(modes=["extra"]), "modes"), (0, dict(speed="quick"), "speed"),
            (0, dict(rival_mods=["other"]), "trial alone"), (0, dict(ruleset="base"), "ruleset"),
            (1, dict(ai_fix_build="a"*12), "expected trial"), (1, dict(started=False), "autoplay"),
            (1, dict(ai_fix_seats="2,4"), "assigned seats"), (1, dict(ai_fix_lineup="strong"), "lineup"),
            (1, dict(majors=[dict(m, leader="other") for m in original[1]["majors"]]), "roster"),
            (1, dict(majors=[dict(m, team=1) for m in original[1]["majors"]]), "independent"),
            (2, dict(run="different"), "mixed"), (2, dict(majors=[dict(player=4, fix="holy")]), "not dealt"),
            (2, dict(majors=[]), "no plan"), (4, dict(team=33), "winner"), (4, dict(kind="autoplay_end"), "no victory"),
        ]:
            with self.subTest(change=change):
                rows = original[:]
                rows[i] = dict(original[i], **change)
                self.write(path, rows)
                self.assertIn(why, self.report()["skipped"]["s1"])
        self.game("s1", "b", 1, seats="1,2")
        self.assertIn("seats", self.report()["skipped"]["s1"])
        self.game("s1", "b", 1, seed=34)
        self.assertIn("map_seed", self.report()["skipped"]["s1"])

    def test_do_not_pad_the_count_with_identical_builds_or_maps(self):
        with self.assertRaisesRegex(ValueError, "same AI fix build"):
            wins.report(self.lab, "a", "a", ["s1"])
        with self.assertRaisesRegex(ValueError, "each start"):
            self.report("s1", "s1")
        self.game("s2", "a", 1)
        self.game("s2", "b", 5)
        result = self.report("s1", "s2")
        self.assertEqual(result["total"]["maps"], 1)
        self.assertIn("repeated seeds", result["skipped"]["s2"])

    def test_partial_report_names_the_missing_start_and_exits_nonzero(self):
        with patch.object(wins, "LAB", self.lab), contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(wins.main(["a", "b", "--starts", "s1,missing", "--json"]), 1)
            result = json.loads(out.getvalue())
        self.assertEqual(result["skipped"], {"missing": "missing result for a"})
        self.assertEqual(result["total"]["maps"], 1)


if __name__ == "__main__":
    unittest.main()
