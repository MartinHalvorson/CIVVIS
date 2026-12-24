#!/usr/bin/env python3
"""`compare_deciders.py` sees a changed reply, and says when it proved nothing."""

from __future__ import annotations

import contextlib
import io
import json
import tempfile
import unittest
from pathlib import Path

import compare_deciders


class CompareDecidersTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.runs = self.root / "runs"
        self.record("long", range(1, 91))
        self.record("short", range(1, 31))

    def record(self, name: str, turns) -> None:
        run = self.runs / name
        run.mkdir(parents=True)
        (run / "events.jsonl").write_text("{}\n")
        lines = [json.dumps({"run": name, "decision": {"turn": turn}, "orders": []}) for turn in turns]
        (run / "decisions.jsonl").write_text("\n".join([*lines, "cut off {", ""]))

    def decider(self, name: str, reply: str) -> str:
        """A stand-in that answers `reply`, where `$4` is the turn it was asked for."""
        path = self.root / name
        path.write_text(f'#!/bin/sh\n{reply}\n')
        path.chmod(0o755)
        return str(path)

    def compare(self, old: str, new: str, *options: str) -> tuple[int, str]:
        said = io.StringIO()
        with contextlib.redirect_stdout(said):
            status = compare_deciders.main([old, new, "--runs", str(self.runs), "--turns", "5", *options])
        return status, said.getvalue()

    def test_equal_replies_pass_and_only_long_games_count(self):
        same = self.decider("same", 'echo "turn $4 sales=1"')
        status, said = self.compare(same, same, "--reach", "sales=")
        self.assertEqual(status, 0, said)
        self.assertIn("10 decisions of 1 recorded games: 0 differ", said)
        self.assertIn("sales=: in 10 replies", said)

    def test_one_changed_reply_fails_and_is_shown(self):
        turn = compare_deciders.positions(self.runs, 6, 5)[2][1]
        old = self.decider("old", 'echo "turn $4 sales=1"')
        new = self.decider("new", f'[ "$4" = {turn} ] && echo "turn $4 sales=2" || echo "turn $4 sales=1"')
        status, said = self.compare(old, new, "--victory", "science")
        self.assertEqual(status, 1, said)
        self.assertIn(f"DIFFERENT long turn {turn} for science", said)
        self.assertIn("sales=2", said)
        self.assertIn("5 decisions of 1 recorded games: 1 differ", said)

    def test_a_build_that_stops_answering_is_a_difference(self):
        status, said = self.compare(self.decider("old", "echo reply"), self.decider("new", "exit 3"))
        self.assertEqual(status, 1, said)
        self.assertIn("(exit 0, 3)", said)

    def test_no_reply_and_no_reach_prove_nothing(self):
        silent = self.decider("silent", "exit 2")
        status, said = self.compare(silent, silent)
        self.assertEqual(status, 2, said)
        self.assertIn("10 more had no reply from either build", said)

        same = self.decider("same", "echo reply")
        status, said = self.compare(same, same, "--reach", "science_power_fuel")
        self.assertEqual(status, 2, said)
        self.assertIn("science_power_fuel: in 0 replies, so its code is not proved", said)

        self.assertEqual(self.compare(same, same, "--runs", str(self.root / "none"))[0], 2)

    def test_the_live_genes_and_the_named_ones_are_on(self):
        live = compare_deciders.LIVE_GENES.read_text(encoding="utf-8").strip().split(",")
        every = self.decider("every", 'echo "$@"')
        status, said = self.compare(every, every, "--with", "a-new-gene", "--with", live[0],
                                    "--reach", f"--with {live[-1]}", "--reach", "--with a-new-gene",
                                    "--reach", f"a-new-gene --with {live[0]}")
        self.assertEqual(status, 2, said)
        self.assertIn(f"--with {live[-1]}: in 10 replies", said)
        self.assertIn("--with a-new-gene: in 10 replies", said)
        self.assertIn(f"a-new-gene --with {live[0]}: in 0 replies", said)  # not twice

    def test_the_same_turns_are_drawn_every_time(self):
        drawn = compare_deciders.positions(self.runs, 6, 5)
        self.assertEqual(drawn, compare_deciders.positions(self.runs, 6, 5))
        self.assertEqual({run.name for run, _ in drawn}, {"long"})
        self.assertTrue(all(turn >= compare_deciders.FIRST_TURN for _, turn in drawn))


if __name__ == "__main__":
    unittest.main()
