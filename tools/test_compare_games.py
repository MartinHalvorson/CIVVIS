#!/usr/bin/env python3
"""`compare_games.py` sees a changed game, and says when it proved nothing."""

from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

import compare_games

#: A build that reports, and writes a row and a journal as `gene_screen` does.
PLAYS = """
echo "build: {commit} (build-tree) · 833 genes sha 06 · binary sha {commit}ff"
echo "1 games (2 seats) in {secs}s (0.{secs} games/s)"
echo '{{"build":{{"commit":"{commit}","dirty":false,"genes_sha256":"06","binary_sha256":"{commit}ff"}}}}' > rows.jsonl
echo '{{"won":true,"commit_lost":{lost},"secs":{secs}.5,"cpu_secs":{secs}.4e-1}}' >> rows.jsonl
echo "t9 p0 Policies Slotted {card}" > rows.jsonl.journal.5.txt
"""


class CompareGamesTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def build(self, name: str, script: str) -> str:
        path = self.root / name
        path.write_text(f"#!/bin/sh\n{script}\n")
        path.chmod(0o755)
        return str(path)

    def plays(self, name: str, *, secs: int = 1, lost: int = 0, card: str = "bastions") -> str:
        return self.build(name, PLAYS.format(commit=f"c0{name}", secs=secs, lost=lost, card=card))

    def compare(self, old: str, new: str, *options: str) -> tuple[int, str]:
        said = io.StringIO()
        with contextlib.redirect_stdout(said):
            status = compare_games.main([old, new, "--games", "4", *options])
        return status, said.getvalue()

    def test_two_builds_differ_by_their_clocks_and_their_names_only(self):
        status, said = self.compare(self.plays("a"), self.plays("b", secs=7), "--reach", "Slotted bastions")
        self.assertEqual(status, 0, said)
        self.assertIn("4 of 4 games played, 20 lines: 0 differ", said)
        self.assertIn("Slotted bastions: in 4 games", said)

    def test_a_changed_row_or_reason_is_shown_where_it_starts(self):
        old = self.plays("a")
        for changed, file, text in (({"lost": 3}, "rows.jsonl", '"commit_lost":3'),
                                    ({"card": "limes"}, "rows.jsonl.journal.5.txt", "Slotted limes")):
            status, said = self.compare(old, self.plays("b", **changed))
            self.assertEqual(status, 1, said)
            self.assertIn(f"in {file}\n", said)
            self.assertIn(text, said)
            self.assertIn("4 differ", said)

    def test_a_missing_file_and_a_crash_are_differences(self):
        old = self.plays("a")
        status, said = self.compare(old, self.build("b", 'echo "thread main panicked" >&2; exit 101'))
        self.assertEqual(status, 1, said)
        self.assertIn("exit 101 'thread main panicked'", said)
        silent = PLAYS.format(commit="c0", secs=1, lost=0, card="bastions") + "rm rows.jsonl.journal.5.txt"
        status, said = self.compare(old, self.build("silent", silent))
        self.assertEqual(status, 1, said)
        self.assertIn("in rows.jsonl.journal.5.txt", said)

    def test_what_proves_nothing_is_not_a_pass(self):
        old = self.plays("a")
        refuses = 'echo "unknown flag --rivals" >&2; exit 2'
        for (first, second), options, reason in (
            ((old, old), (), "the same file, byte for byte"),
            ((self.build("c", refuses), self.build("d", refuses + " # built again")), (), "not played: unknown flag --rivals"),
            ((old, self.plays("b")), ("--reach", "Slotted limes"), "Slotted limes: in 0 games, so its code is not proved"),
        ):
            status, said = self.compare(first, second, *options)
            self.assertEqual(status, 2, said)
            self.assertIn(reason, said)

    def test_a_seed_names_the_same_games_and_they_are_not_all_alike(self):
        games = compare_games.drawn_games(60, 1)
        self.assertEqual(games, compare_games.drawn_games(60, 1))
        self.assertNotEqual(games, compare_games.drawn_games(60, 2))
        for options in games:
            seed = options[options.index("--start-seed") + 1]
            self.assertEqual(options[options.index("--journal") + 1], seed)
        for flag in ("--map", "--p-on", "--live-genome", "--rivals", "--victory-mask"):
            holding = sum(flag in options for options in games)
            self.assertTrue(0 < holding < len(games), f"{flag} in {holding} games")


if __name__ == "__main__":
    unittest.main()
