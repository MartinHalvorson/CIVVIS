#!/usr/bin/env python3
"""Measure matching workers on the same boards, rejecting changed or missing evidence."""

from contextlib import redirect_stderr, redirect_stdout
import gzip
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import speed_deciders as speed


# Stand in for time -l and its worker together. The number of visible rows goes
# in an order verdict, which the ordinary live decision comparison leaves out.
WORKER = """
import json, sys
from pathlib import Path
assert sys.argv[1] == "-l"
assert "--explain" in sys.argv and "--fresh-board" in sys.argv and "--with" in sys.argv
assert sys.argv[sys.argv.index("--victory") + 1] == "science"
case = Path(sys.argv[2]).name
path = Path(sys.argv[sys.argv.index("--mirror") + 1]) / "events.jsonl"
for asked in sys.stdin:
    rows = [json.loads(line) for line in path.read_text().splitlines()]
    turn = int(asked)
    state = next(row for row in reversed(rows) if row.get("turn") == turn)
    trace = {"turn": turn, "frame": state.get("frame", 0) + (case == "stale")}
    verdict = {"kind": "order_verified", "subject": len(rows) + (case == "verdict")}
    reply = {"turn": turn, "orders": [verdict]}
    if case != "incomplete":
        reply["decision"] = trace
    if case == "missing-turn":
        del reply["turn"]
    print(json.dumps(reply), flush=True)
    print("[why] changed" if case == "reason" else "[why] same", file=sys.stderr)
if case == "extra":
    print("{}")
print("[why] 200 instructions retired" if case == "uncounted" else "200 instructions retired", file=sys.stderr)
print(0 if case == "zero" else 1, "cycles elapsed", file=sys.stderr)
"""


class RecordedOrders(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.log = self.root / "science--g.gz"
        with gzip.open(self.log, "wt") as log:
            for row in [{"kind": "seat"}, {"kind": "state", "turn": 1},
                        {"kind": "state", "turn": 1, "frame": 1}, {"kind": "state", "turn": 200},
                        {"kind": "state", "turn": 201, "terminal_snapshot": True}]:
                print(json.dumps(row), file=log)
        counter = self.root / "counter"
        counter.write_text(f"#!{sys.executable}\n{WORKER}")
        counter.chmod(0o755)
        patch = mock.patch.object(speed.speed_ab, "COUNTER", counter)
        patch.start()
        self.addCleanup(patch.stop)

    def test_growing_and_complete_logs_expose_the_intended_frames(self):
        for complete, expected in [(False, [(1, 0, 2), (1, 1, 3)]), (True, [(1, 1, 5), (200, 0, 5)])]:
            result = speed.measure(Path("worker"), self.log, complete)
            self.assertEqual(expected, [(r["turn"], r["decision"]["frame"], r["orders"][0]["subject"])
                                        for r in map(json.loads, result.replies)])
            self.assertEqual(["[why] same"] * 2, result.reasons)
            self.assertEqual({"instructions": 200, "cycles": 1}, result.counts)

    def test_historical_opening_includes_its_own_sweep_before_asking(self):
        rows = [{"kind": "setup"}, {"kind": "state", "turn": 180},
                {"kind": "tiles", "turn": 180, "chunk": 1},
                {"kind": "tiles", "turn": 180, "chunk": 2},
                {"kind": "orders", "turn": 180},
                {"kind": "tiles", "turn": 180, "frame": 1},
                {"kind": "state", "turn": 180, "frame": 1},
                {"kind": "state", "turn": 181},
                {"kind": "tiles", "turn": 181, "frame": 0, "delta": True}]
        with gzip.open(self.log, "wt") as log:
            for row in rows:
                print(json.dumps(row), file=log)
        got = speed.measure(Path("worker"), self.log, False, all_frames=True)
        self.assertEqual([4, 7, 9], [json.loads(line)["orders"][0]["subject"] for line in got.replies])

    def test_only_adjacent_tiles_of_the_opening_board_follow_its_state(self):
        rows = [{"kind": "state", "turn": 1}, {"kind": "tiles", "turn": 1},
                {"kind": "tiles", "turn": 1, "frame": 1},
                {"kind": "state", "turn": 1, "frame": 1},
                {"kind": "tiles", "turn": 1, "frame": 1},
                {"kind": "state", "turn": 2}, {"kind": "tiles", "turn": 3},
                {"kind": "state", "turn": 3}]
        lines = [json.dumps(row) + "\n" for row in rows]
        events = io.StringIO()
        frames = speed.live.growing_frames(lines, events, 2)
        for expected, length in [((1, 0), 2), ((1, 1), 4), ((2, 0), 6)]:
            self.assertEqual(next(frames), expected)
            self.assertEqual(events.getvalue(), "".join(lines[:length]))
        self.assertEqual(list(frames), [])

    def test_reloaded_opening_flushes_its_own_terrain_before_yielding_even_at_eof(self):
        rows = [{"kind": "state", "turn": 8}, {"kind": "tiles", "turn": 8},
                {"kind": "state", "turn": 9, "terminal_snapshot": True},
                {"kind": "state", "turn": 8}, {"kind": "tiles", "turn": 8}]
        lines = [json.dumps(row) + "\n" for row in rows]
        path = self.root / "events.jsonl"
        with path.open("w") as events:
            frames = speed.live.growing_frames(lines, events, None, skip_terminal=True)
            for length in (2, 5):
                self.assertEqual(next(frames), (8, 0))
                self.assertEqual(path.read_text(), "".join(lines[:length]))
            self.assertEqual(list(frames), [])

    def test_terrain_first_recordings_stop_at_each_state_even_if_a_stamp_repeats(self):
        rows = [{"kind": kind, "turn": 1} for kind in ("tiles", "state", "tiles", "state")]
        events = io.StringIO()
        frames = speed.live.growing_frames([json.dumps(r) + "\n" for r in rows], events)
        for length in (2, 4):
            self.assertEqual(next(frames), (1, 0))
            self.assertEqual(len(events.getvalue().splitlines()), length)
        self.assertEqual(list(frames), [])

    def test_timing_and_visibility_diagnostics_can_precede_a_legacy_sweep(self):
        rows = [{"kind": "state", "turn": 1}, {"kind": "export_timing", "turn": 1},
                {"kind": "revealed_api"}, {"kind": "tiles", "turn": 1},
                {"kind": "tiles_done", "turn": 1}, {"kind": "tiles", "turn": 1}]
        lines = [json.dumps(row) + "\n" for row in rows]
        events = io.StringIO()
        frames = speed.live.growing_frames(lines, events)
        self.assertEqual(next(frames), (1, 0))
        self.assertEqual(events.getvalue(), "".join(lines[:4]))
        self.assertEqual(list(frames), [])

    def test_an_opening_cannot_read_later_or_ambiguous_exports(self):
        state = '{"kind":"state","turn":1}\n'
        for item in [{"kind": "orders", "turn": 1}, {"kind": "export_timing", "turn": 2},
                     {"kind": "revealed_api", "frame": 1}, {"kind": "tiles"},
                     {"kind": "tiles", "turn": True}, {"kind": "tiles", "turn": 1, "frame": False},
                     {"kind": "tiles", "turn": 1, "frame": 0.0}]:
            with self.subTest(item=item):
                events = io.StringIO()
                rows = [state, json.dumps(item) + "\n", '{"kind":"tiles","turn":1}\n']
                self.assertEqual(next(speed.live.growing_frames(rows, events)), (1, 0))
                self.assertEqual(events.getvalue(), state)

    def test_existing_live_limit_includes_its_last_turn_and_keeps_terminal_exports(self):
        events = io.StringIO()
        rows = [json.dumps({"kind": "state", "turn": turn, "terminal_snapshot": turn == 2}) + "\n"
                for turn in (1, 2, 3)]
        self.assertEqual(list(speed.live.growing_frames(rows, events, 2)), [(1, 0), (2, 0)])
        self.assertEqual(events.getvalue(), "".join(rows[:2]))

    def test_all_frames_includes_late_replans_and_reloads_without_playing_finished_games(self):
        with gzip.open(self.log, "at") as log:
            for turn, frame in [(201, 1), (201, 2), (155, 0)]:
                print(json.dumps({"kind": "state", "turn": turn, "frame": frame}), file=log)
        result = speed.measure(Path("worker"), self.log, False, all_frames=True)
        self.assertEqual([(1, 0, 2), (1, 1, 3), (200, 0, 4), (201, 1, 6), (201, 2, 7), (155, 0, 8)],
                         [(r["turn"], r["decision"]["frame"], r["orders"][0]["subject"])
                          for r in map(json.loads, result.replies)])
        # The existing live check still stops as soon as the first late board arrives.
        self.assertEqual(len(speed.measure(Path("worker"), self.log, False).replies), 2)

    def test_all_frames_is_a_separate_workload_and_needs_a_playable_frame(self):
        old, new = self.root / "old", self.root / "new"
        old.write_text("old")
        new.write_text("new")
        args = [str(old), str(new), "--games", str(self.root), "--all-frames"]
        with mock.patch.object(sys, "platform", "darwin"), redirect_stdout(io.StringIO()) as out:
            self.assertEqual(speed.main(args), 0)
            self.assertIn("all playable frames", out.getvalue())
            self.assertIn("3 replies and 3 reason lines matched", out.getvalue())
            with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as failed:
                speed.main([*args, "--complete-file"])
            self.assertEqual(failed.exception.code, 2)
        with gzip.open(self.log, "wt") as log:
            print(json.dumps({"kind": "state", "turn": 30, "terminal_snapshot": True}), file=log)
        with self.assertRaisesRegex(ValueError, "no recorded boards"):
            speed.measure(old, self.log, False, all_frames=True)

    def test_bad_replays_and_missing_counters_fail(self):
        for case, error in [("stale", "identify board"), ("incomplete", "missing decision trace"),
                            ("missing-turn", "missing decision trace"),
                            ("extra", "extra answer"), ("uncounted", "missing Mac"),
                            ("zero", "missing Mac")]:
            with self.subTest(case=case), self.assertRaisesRegex(ValueError, error):
                speed.measure(Path(case), self.log, False)
        with self.assertRaisesRegex(ValueError, "complete file"):
            speed.measure(Path("worker"), self.log, True, all_frames=True)
        with gzip.open(self.log, "wt"):
            pass
        with self.assertRaisesRegex(ValueError, "no recorded boards"):
            speed.measure(Path("worker"), self.log, True)

    def test_no_speed_result_for_changed_verdict_or_reason(self):
        old = self.root / "old"
        old.write_text("old")
        for case, message in [("verdict", "replies differ"), ("reason", "explanations differ")]:
            new = self.root / case
            new.write_text(case)
            out, err = io.StringIO(), io.StringIO()
            with mock.patch.object(sys, "platform", "darwin"), redirect_stdout(out), redirect_stderr(err):
                self.assertEqual(1, speed.main([str(old), str(new), "--games", str(self.root)]))
            self.assertIn(message, err.getvalue())
            self.assertEqual("", out.getvalue())

    def test_the_command_checks_bytes_and_reports_the_replays_it_counted(self):
        old, new = self.root / "old", self.root / "new"
        for binary in (old, new):
            binary.write_text(binary.name)
            os.utime(binary, (123, 123))
        for other in (old, new):
            out = io.StringIO()
            with mock.patch.object(sys, "platform", "darwin"), redirect_stdout(out):
                self.assertEqual(0, speed.main([str(old), str(other), "--games", str(self.root)]))
            self.assertEqual(other == old, "Identical executables" in out.getvalue())
            self.assertIn("growing logs through turn", out.getvalue())
            self.assertIn("games=1, rounds=1), 2 replies and 2 reason lines matched", out.getvalue())
            self.assertIn("cycles 1 to 1", out.getvalue())

    def test_the_command_requires_recordings_and_mac_counters(self):
        usage = subprocess.run([sys.executable, speed.__file__, "old", "new"], capture_output=True, text=True)
        self.assertEqual(usage.returncode, 2)
        self.assertIn("--games", usage.stderr)
        with mock.patch.object(sys, "platform", "linux"), redirect_stderr(io.StringIO()), \
                self.assertRaises(SystemExit) as failed:
            speed.main(["old", "new", "--games", str(self.root)])
        self.assertEqual(failed.exception.code, 2)

    def test_alternate_initial_worker_and_pool_counts(self):
        old, new = Path("old"), Path("new")

        def reading(instructions):
            return speed.Reading(["same"], [], {"instructions": instructions, "cycles": 100})

        out = io.StringIO()
        games = [self.log, self.root / "other.gz"]
        samples = map(reading, [100, 50, 250, 300, 250, 300, 100, 50])
        with mock.patch.object(speed, "measure", side_effect=samples) as measure, redirect_stdout(out):
            speed.compare(old, new, games, 2, True)
        order = (old, new, new, old, new, old, old, new)
        self.assertEqual([mock.call(binary, games[(i // 2) % 2], True, all_frames=False)
                          for i, binary in enumerate(order)],
                         measure.call_args_list)
        self.assertIn("complete files", out.getvalue())
        self.assertIn("instructions 800 to 600 (-25.00% pooled)", out.getvalue())

    def test_nothing_to_measure(self):
        for logs, rounds in [([], 1), ([self.log], 0)]:
            with self.assertRaisesRegex(ValueError, "at least one"):
                speed.compare(Path("old"), Path("new"), logs, rounds, False)


if __name__ == "__main__":
    unittest.main()
