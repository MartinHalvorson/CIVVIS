#!/usr/bin/env python3
"""`compare_deciders.py` sees a changed reply, and says when it proved nothing."""

from __future__ import annotations

import contextlib
import io
import json
import os
import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path

import compare_deciders

TRACE = r"""printf '{"turn":%s,"decision":{"turn":%s,"frame":%s},"orders":[]}\n' "$turn" "$turn" "$frame" """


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
        self.assertIn("10 decisions of 1 recorded games: 0 differ", said.splitlines())
        self.assertIn("sales=: in 10 replies", said)

    def test_game_limit_counts_only_the_newest_replayable_runs(self):
        self.record("recent", [70, 80])
        self.record("older", [60])
        for stamp, name in enumerate(("older", "long", "recent", "short"), 1):
            os.utime(self.runs / name, (stamp, stamp))
        recent, long = self.runs / "recent", self.runs / "long"
        self.assertEqual(compare_deciders.whole_games(self.runs, 2),
                         [(recent, [70, 80]), (long, list(range(1, 91)))])
        sampled = compare_deciders.positions(self.runs, 2, 2)
        self.assertEqual([run for run, _ in sampled], [recent, recent, long, long])

    def test_one_changed_reply_fails_and_is_shown(self):
        turn = compare_deciders.positions(self.runs, 6, 5)[2][1]
        old = self.decider("old", 'echo "turn $4 sales=1"')
        new = self.decider("new", f'[ "$4" = {turn} ] && echo "turn $4 sales=2" || echo "turn $4 sales=1"')
        status, said = self.compare(old, new, "--victory", "science")
        self.assertEqual(status, 1, said)
        self.assertIn(f"DIFFERENT long turn {turn} for science", said)
        self.assertIn("sales=2", said)
        self.assertIn("5 decisions of 1 recorded games: 1 differ", said)

    def test_changed_reasons_differ_and_a_changed_list_of_genes_does_not(self):
        def says(name: str, genes: str, why: str) -> str:
            return self.decider(name, f'echo "{genes}" >&2; echo "[why] {why}" >&2; echo "turn $4"')

        old = says("old", "genes: a b", "a wall first")
        status, said = self.compare(old, says("new", "genes: a", "a wall first"))
        self.assertEqual(status, 0, said)
        status, said = self.compare(old, says("other", "genes: a b", "a barracks first"))
        self.assertEqual(status, 1, said)
        self.assertIn("DIFFERENT long same replies for science", said)
        self.assertIn("a barracks first", said)

    def test_a_whole_game_goes_through_one_process(self):
        def counts(name: str, forgets: int) -> str:
            """Replies how many turns it remembers, and forgets them all after turn `forgets`."""
            return self.decider(name, 'while read turn; do seen=$((seen + 1)); echo "turn $turn seen=$seen"; '
                                      f'[ "$turn" = {forgets} ] && seen=0; done; :')

        old = counts("old", 0)
        status, said = self.compare(old, old, "--whole-games", "--victory", "culture", "--reach", "turn 90 seen=90")
        self.assertEqual(status, 0, said)
        self.assertIn("90 decisions of 1 recorded games: 0 differ", said)

        status, said = self.compare(old, counts("new", 40), "--whole-games", "--victory", "culture")
        self.assertEqual(status, 1, said)
        self.assertIn("DIFFERENT long turn 41 for culture", said)
        self.assertIn("50 differ", said)

    def test_a_game_cut_short_differs_from_there_on(self):
        whole = self.decider("whole", 'while read turn; do echo "turn $turn"; done')
        short = self.decider("short", 'while read turn; do echo "turn $turn"; [ "$turn" = 80 ] && exit 3; done')
        status, said = self.compare(whole, short, "--whole-games", "--victory", "culture")
        self.assertEqual(status, 1, said)
        self.assertIn("DIFFERENT long turn 81 for culture (exit 0, 3)", said)

    def test_a_build_that_stops_answering_is_a_difference(self):
        status, said = self.compare(self.decider("old", "echo reply"), self.decider("new", "exit 3"))
        self.assertEqual(status, 1, said)
        self.assertIn("(exit 0, 3)", said)

    def test_matching_partial_replays_do_not_pass(self):
        for reply in (
            'while read turn; do echo "$turn"; [ "$turn" = 80 ] && exit 0; done',
            'while read turn; do echo "$turn"; done; echo extra',
            'while read turn; do echo "$turn"; done; exit 3',
            'while read turn; do [ "$turn" = 80 ] && echo " " || echo "$turn"; done',
            """while read turn; do
                if [ "$turn" = 80 ]; then
                    echo '{"orders":[],"note":"no revealed terrain or no state yet"}'
                else
                    echo "$turn"
                fi
            done""",
        ):
            with self.subTest(reply=reply):
                same = self.decider("same", reply)
                status, said = self.compare(same, same, "--whole-games", "--victory", "science")
                self.assertEqual(status, 2, said)
                self.assertIn("INCOMPLETE long", said)

    def test_a_missing_reply_cannot_be_offset_by_an_extra_reply(self):
        same = self.decider("same", 'case "$*" in *"--victory science"*) echo a; echo b;; esac')
        status, said = self.compare(same, same)
        self.assertEqual(status, 2, said)
        self.assertIn("INCOMPLETE long", said)

    def test_no_reply_and_no_reach_prove_nothing(self):
        silent = self.decider("silent", "exit 2")
        status, said = self.compare(silent, silent)
        self.assertEqual(status, 2, said)
        self.assertIn("10 more had no reply from the old build", said)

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

    def test_archived_boards_work_only_when_requested_and_only_once_a_turn(self):
        run = self.runs / "archive"
        run.mkdir()
        events = run / "events.jsonl"
        boards = [
            {"kind": "state", "turn": 20},
            {"kind": "state", "turn": 20, "frame": 1},
            {"kind": "state", "turn": 60, "frame": 0},
            {"kind": "state", "turn": 60, "frame": 0},
            {"kind": "other", "text": "state", "turn": 61},
            {"kind": "state", "turn": 62},
            {"kind": "state", "turn": 62, "terminal_snapshot": True},
            {"kind": "state", "turn": None}, {"kind": "state", "turn": True},
            {"kind": "state", "turn": -1}, {"kind": "state"}, ["state"],
        ]
        raw = "\n".join(json.dumps(b) for b in boards) + '\n{"kind":"state","turn":63'
        events.write_text(raw)
        self.assertEqual(compare_deciders.recorded_turns(run), [])
        self.assertEqual(compare_deciders.board_frames(events), {20: 1, 60: 0})
        self.assertEqual(compare_deciders.whole_games(self.runs, 6, from_events=True), [(run, [20, 60])])
        same = self.decider("repeat", 'turn=$4; frame=0; if [ "$turn" = 20 ]; then frame=1; fi; ' + TRACE)
        status, said = self.compare(same, same, "--from-events")
        self.assertEqual(status, 0, said)
        self.assertIn("4 decisions of 1 recorded games: 0 differ", said)
        self.assertEqual(events.read_text(), raw)
        self.assertFalse((run / "decisions.jsonl").exists())

    def test_whole_archive_reads_the_events_once_and_uses_all_eligible_turns(self):
        log = self.runs / "long" / "events.jsonl"
        log.write_text('{"kind":"state","turn":1}\n{"kind":"state","turn":70}\n')
        with patch.object(compare_deciders, "board_frames", wraps=compare_deciders.board_frames) as reads:
            answer = 'frame=0; while read -r turn; do ' + TRACE + '; done'
            old = self.decider("old", answer)
            new = self.decider("new", answer + "\n# second binary")
            status, said = self.compare(old, new, "--from-events", "--whole-games", "--victory", "science")
        self.assertEqual(status, 0, said)
        self.assertIn("2 decisions of 1 recorded games: 0 differ", said)
        self.assertEqual(sum(call.args[0] == log for call in reads.call_args_list), 1)
        self.assertNotIn("identical executable", said)
        self.assertEqual(compare_deciders.recorded_turns(log.parent), list(range(1, 91)))

    def test_matching_openings_do_not_answer_the_last_replan(self):
        log = self.runs / "long" / "events.jsonl"
        log.write_text('{"kind":"state","turn":60}\n{"kind":"state","turn":60,"frame":2}\n'
                       '{"kind":"deal_session","turn":60,"state":"open"}\n')
        valid = {"turn": 60, "decision": {"turn": 60, "frame": 2}, "orders": []}
        for reply in ("not JSON", {}, {"orders": []}, {"turn": 60, "orders": []},
                      {"decision": valid["decision"], "orders": []}, valid | {"orders": [1]},
                      valid | {"turn": 59}, valid | {"decision": {"turn": 60, "frame": 0}},
                      valid | {"decision": {"turn": 59, "frame": 2}}):
            with self.subTest(reply=reply):
                line = reply if isinstance(reply, str) else json.dumps(reply)
                worker = self.decider("bad", f"echo '{line}'")
                status, said = self.compare(worker, worker, "--from-events", "--reach", "orders")
                self.assertEqual(status, 2, said)
                self.assertIn("INCOMPLETE long", said)
                self.assertIn("60.2", said)
                self.assertIn("orders: in 0 replies", said)

    def test_a_whole_game_cannot_answer_the_same_board_twice(self):
        log = self.runs / "long" / "events.jsonl"
        log.write_text('{"kind":"state","turn":1}\n{"kind":"state","turn":70}\n')
        same = self.decider("same", 'frame=0; turn=1; while read -r ignored; do ' + TRACE + '; done')
        status, said = self.compare(same, same, "--from-events", "--whole-games", "--victory", "science")
        self.assertEqual(status, 2, said)
        self.assertIn("70.0", said)
        self.assertIn("1 usable", said)
        self.assertIn("1 more had no usable reply", said)

    def test_repeating_a_binary_is_visible_even_under_a_second_name(self):
        old = self.decider("old", "echo reply")
        new = self.decider("new", "echo reply")
        for second in (old, new):
            status, said = self.compare(old, second)
            self.assertEqual(status, 0, said)
            self.assertIn("identical executable", said)

    def test_the_same_turns_are_drawn_every_time(self):
        drawn = compare_deciders.positions(self.runs, 6, 5)
        self.assertEqual(drawn, compare_deciders.positions(self.runs, 6, 5))
        self.assertEqual({run.name for run, _ in drawn}, {"long"})
        self.assertTrue(all(turn >= compare_deciders.FIRST_TURN for _, turn in drawn))


if __name__ == "__main__":
    unittest.main()
