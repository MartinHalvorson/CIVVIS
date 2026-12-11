#!/usr/bin/env python3
"""A continuation's summary keeps the table its game opened with.

The seat event counts the majors alive when a game loads, so a save reloaded
after an elimination reports one player fewer than the table had, and the
readings that file a game by its table drop it. Live Emperor
civvis-t11-20261211T040021Z-cont2 said `players 5` for a six-player game and
no ELO Rankings column held it.
"""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "beta"))

import civ6_ladder  # noqa: E402
import civ6_play  # noqa: E402
import research_page  # noqa: E402

OPENING = "civvis-t11-20261211T040021Z"
SEAT = {
    "kind": "seat", "ctx": "agent", "run": OPENING, "players": 6,
    "map_seed": 927189121, "game_seed": 927189120, "leader": "LEADER_CYRUS",
    "map": "Continents.lua", "size": "MAPSIZE_SMALL", "difficulty": "DIFFICULTY_EMPEROR",
    "speed": "GAMESPEED_ONLINE",
    "victories": {"conquest": True, "culture": True, "diplomatic": False,
                  "religious": False, "score": True, "technology": True},
}


def reloaded(**changes) -> dict:
    return {**SEAT, "run": OPENING + "-cont2", "players": 5, **changes}


class OpeningRosterTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.runs = Path(self.directory.name)

    def opening(self, seat: dict | None = SEAT, tag: str = OPENING) -> None:
        run = self.runs / tag
        run.mkdir(parents=True)
        lines = [{"kind": "hello", "run": tag}, "not json at all"]
        if seat is not None:
            lines.append(seat)
        (run / "events.jsonl").write_text(
            "".join((line if isinstance(line, str) else json.dumps(line)) + "\n" for line in lines),
            encoding="utf-8")

    def roster(self, seat: dict | None, tag: str = OPENING + "-cont2") -> dict | None:
        return civ6_play.seat_with_opening_roster(seat, tag, self.runs)

    def test_a_reload_after_an_elimination_keeps_the_opening_table(self) -> None:
        self.opening()
        seat = self.roster(reloaded())
        self.assertEqual((seat["players"], seat["alive_players"]), (6, 5))
        self.assertEqual(seat["run"], OPENING + "-cont2", "everything else is the reload's own")

    def test_the_game_is_then_filed_in_its_column_and_was_in_none_before(self) -> None:
        self.opening()
        summary = {"victories_off": ["VICTORY_RELIGIOUS", "VICTORY_DIPLOMATIC"]}
        self.assertIsNone(research_page.rate_table({**summary, "seat": reloaded()}))
        self.assertEqual(
            research_page.rate_table({**summary, "seat": self.roster(reloaded())}), "religion_off")

    def test_the_results_row_carries_both_counts(self) -> None:
        self.opening()
        row = civ6_ladder.result_row({"tag": OPENING + "-cont2", "seat": self.roster(reloaded())})
        self.assertEqual((row["players"], row["alive_players"]), (6, 5))
        self.assertNotIn("alive_players", civ6_ladder.result_row({"tag": OPENING, "seat": SEAT}))

    def test_a_first_run_and_a_full_table_are_left_as_reported(self) -> None:
        self.opening()
        self.assertEqual(self.roster(SEAT, OPENING), SEAT)
        full = reloaded(players=6)
        self.assertEqual(self.roster(full), full)
        self.assertNotIn("alive_players", self.roster(full))

    def test_another_game_under_the_opening_tag_changes_nothing(self) -> None:
        for key, other in (("map_seed", 1), ("game_seed", 2), ("leader", "LEADER_TRAJAN"),
                           ("map", "Pangaea.lua"), ("size", "MAPSIZE_TINY"),
                           ("difficulty", "DIFFICULTY_DEITY")):
            with self.subTest(key=key):
                with tempfile.TemporaryDirectory() as directory:
                    self.runs = Path(directory)
                    self.opening({**SEAT, key: other})
                    self.assertEqual(self.roster(reloaded())["players"], 5)
                    self.runs = Path(directory) / "unreported"
                    self.opening({k: v for k, v in SEAT.items() if k != key})
                    silent = {k: v for k, v in reloaded().items() if k != key}
                    self.assertEqual(self.roster(silent)["players"], 5)

    def test_no_opening_on_this_host_changes_nothing(self) -> None:
        self.assertEqual(self.roster(reloaded())["players"], 5, "no run directory")
        self.opening(seat=None)
        self.assertEqual(self.roster(reloaded())["players"], 5, "no seat event")
        self.assertIsNone(self.roster(None))
        unread = reloaded(players=None)
        self.assertEqual(self.roster(unread), unread)

    def test_an_opening_that_counted_fewer_is_not_believed(self) -> None:
        self.opening({**SEAT, "players": 4})
        self.assertEqual(self.roster(reloaded())["players"], 5)

    def test_only_the_seat_of_the_opening_run_itself_is_read(self) -> None:
        # A stray seat line naming another run (a log pasted in, a later
        # reload's) is not the opening's.
        self.opening({**SEAT, "run": OPENING + "-cont1"})
        self.assertEqual(self.roster(reloaded())["players"], 5)


if __name__ == "__main__":
    unittest.main()
