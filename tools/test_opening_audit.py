#!/usr/bin/env python3
"""Tests for `tools/opening_audit.py`."""

from __future__ import annotations

import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

TOOLS = Path(__file__).resolve().parent
if str(TOOLS) not in sys.path:
    sys.path.insert(0, str(TOOLS))

import opening_audit as audit  # noqa: E402


def value(args: list[str], flag: str) -> str:
    assert args.count(flag) == 1, flag
    return args[args.index(flag) + 1]


class Lobbies(unittest.TestCase):
    def test_a_lobby_reads_back_as_it_was_written(self) -> None:
        for text in ("6p,deity,rhai", "4p,king,firaxis,no-diplomatic,no-religious,bonus-2"):
            self.assertEqual(str(audit.Lobby.parse(text)), text)

    def test_a_lobby_nobody_can_play_is_refused(self) -> None:
        for text in ("deity,rhai", "5p,deity,rhai", "6p,hard,rhai", "6p,deity,other",
                     "6p,deity,rhai,no-fun", "6p,deity,rhai,bonus-9", "6p,deity,rhai,bonus-"):
            with self.subTest(text), self.assertRaises(SystemExit):
                audit.Lobby.parse(text)

    def test_a_closed_victory_is_not_dealt(self) -> None:
        lobby = audit.Lobby.parse("6p,deity,rhai,no-diplomatic,no-religious")
        self.assertEqual(lobby.arms(), ["free", "science", "culture"])

    def test_one_question_is_played_against_the_seats_own_choice(self) -> None:
        lobby = audit.Lobby.parse("6p,deity,rhai,no-diplomatic")
        self.assertEqual(lobby.arms(["religious", "diplomatic"]), ["free", "religious"])


class Runs(unittest.TestCase):
    def run_of(self, text: str, arm: str) -> list[str]:
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(
            audit.screen, "baseline_genome", side_effect=lambda spec: ([spec], spec)
        ):
            out = Path(folder) / "game.jsonl"
            args = audit.run_args(audit.Lobby.parse(text), arm, 7, 90, out)
            self.genome = out.with_suffix(".genome").read_text(encoding="utf-8").split()
        return args

    def test_the_table_is_the_size_the_lobby_says(self) -> None:
        for text, rivals, width in (("4p,prince,firaxis", "3", "60"), ("10p,prince,rhai", "9", "96")):
            args = self.run_of(text, "free")
            self.assertEqual((value(args, "--rival-chairs"), value(args, "--width")), (rivals, width))
            self.assertEqual((value(args, "--games"), value(args, "--start-seed")), ("7", "90"))

    def test_the_closed_victories_and_the_bonus_reach_the_game(self) -> None:
        args = self.run_of("6p,king,firaxis,no-diplomatic,bonus-2", "science")
        self.assertEqual(value(args, "--victories"), "science,culture,religious,domination,score")
        self.assertEqual(value(args, "--seat-cheat-level"), "2")
        self.assertEqual(value(args, "--difficulty"), "king")
        # The screen refuses a level of 0.
        self.assertNotIn("--seat-cheat-level", self.run_of("6p,king,firaxis", "free"))

    def test_a_seat_plays_the_rules_of_the_victory_it_is_dealt(self) -> None:
        self.assertEqual(value(self.run_of("6p,deity,rhai", "religious"), "--target-mix"), "religion")
        self.assertEqual(self.genome, ["live-religious"])
        self.assertEqual(value(self.run_of("6p,deity,rhai", "free"), "--target-mix"), "civvis")
        self.assertEqual(self.genome, ["live"])


class Reading(unittest.TestCase):
    def write(self, folder: Path, arm: str, wins: set[int], maps: int) -> None:
        rows = [{"kind": "header"}, {"kind": "rival", "seed": 0, "win": True}]
        rows += [{"kind": "game", "seed": seed, "win": seed in wins, "victory": arm} for seed in range(maps)]
        path = folder / f"6p,deity,rhai--{arm}.jsonl"
        path.write_text("\n".join(map(json.dumps, rows)) + "\n", encoding="utf-8")

    def test_a_victory_that_beats_the_seats_own_choice_is_marked(self) -> None:
        with tempfile.TemporaryDirectory() as name:
            folder = Path(name)
            self.write(folder, "free", {0, 1}, 20)
            self.write(folder, "science", set(range(1, 16)), 20)
            self.write(folder, "culture", {0, 2, 3}, 20)
            text = audit.report(folder)
        self.assertIn("### 6p,deity,rhai (20 maps)", text)
        self.assertIn("| science | 15 | 14 / 1 | +3.4 | science 15 | **better", text)
        self.assertIn("| culture | 3 | 2 / 1 | +0.6 | culture 3 |  |", text)
        self.assertLess(text.index("its own choice"), text.index("| science"))

    def test_only_maps_that_every_arm_finished_count(self) -> None:
        with tempfile.TemporaryDirectory() as name:
            folder = Path(name)
            self.write(folder, "free", set(), 20)
            self.write(folder, "science", set(range(20)), 5)
            self.assertIn("(5 maps)", audit.report(folder))

    def test_rows_without_the_free_seat_say_so(self) -> None:
        with tempfile.TemporaryDirectory() as name:
            self.write(Path(name), "science", {1}, 3)
            self.assertIn("was not played", audit.report(Path(name)))


if __name__ == "__main__":
    unittest.main()
