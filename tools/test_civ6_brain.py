#!/usr/bin/env python3
"""Focused persistence, strategy-selection and decider protocol checks."""

from __future__ import annotations

from collections.abc import Iterator
import json
import io
import os
import sqlite3
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_brain
import civ6_play  # noqa: E402


class _JournalRead(Exception):
    """Raised by the scripted journal once every batch has been handed over."""


def run_brain_over(batches: list[list[dict]], *extra: str,
                   seed: list[tuple[int, int]] = ()) -> tuple[list[tuple], str]:
    """Run the stub brain over a journal delivered in `batches`: the first is
    what stood in the file when the brain started, the rest arrive while it
    runs.  `seed` is (turn, frame) answers already in the database.  Returns
    the (turn, frame) answers the database holds afterwards, each with its
    order count, and what the brain printed."""
    pending = [[json.dumps(event) + "\n" for event in batch] for batch in batches]

    def scripted(events: Path, offset: int) -> Iterator[tuple[str, int]]:
        if not pending:
            raise _JournalRead
        return ((line, offset + 1) for line in pending.pop(0))

    with tempfile.TemporaryDirectory() as temporary:
        run_dir = Path(temporary) / "live"
        run_dir.mkdir()
        (run_dir / "events.jsonl").touch()
        if seed:
            conn = civ6_brain.connect(run_dir / "orders.sqlite")
            for turn, frame in seed:
                civ6_brain.write_turn(conn, "live", turn, [], frame)
            conn.close()
        argv = ["civ6_brain.py", "--run-dir", str(run_dir), "--mode", "stub", *extra]
        printed = io.StringIO()
        with mock.patch.object(sys, "argv", argv), \
                mock.patch.object(civ6_brain, "read_event_lines", scripted), \
                mock.patch.object(civ6_brain.time, "sleep"), \
                mock.patch("sys.stdout", printed):
            try:
                civ6_brain.main()
            except _JournalRead:
                pass
        conn = civ6_brain.connect(run_dir / "orders.sqlite")
        answers = conn.execute(
            "SELECT turn, frame, count(*) FROM orders WHERE run = 'live' "
            "GROUP BY turn, frame ORDER BY turn, frame").fetchall()
        conn.close()
    return answers, printed.getvalue()


def played_turn(turn: int, frames: int = 1) -> list[dict]:
    """The journal of one turn played to its end, `frames` mid-turn frames in."""
    events = [{"kind": "state", "run": "live", "turn": turn, "frame": 0},
              {"kind": "orders", "run": "live", "turn": turn, "frame": 0},
              {"kind": "turn", "run": "live", "turn": turn}]
    for frame in range(1, frames + 1):
        events += [{"kind": "state", "run": "live", "turn": turn, "frame": frame},
                   {"kind": "orders", "run": "live", "turn": turn, "frame": frame}]
    return events


LOADED = {"kind": "loaded", "ctx": "agent", "run": "live"}


class FinalScoreboardTest(unittest.TestCase):
    final = {"kind": "state", "ctx": "agent", "run": "live", "turn": 251,
             "frame": 0, "terminal_snapshot": True}
    victory = {"kind": "victory", "ctx": "agent", "run": "live", "turn": 251,
               "victory_type": "VICTORY_SCORE", "turns_played": 250}

    def test_scoreboard_before_the_later_result_is_never_answered(self) -> None:
        ordinary = {"kind": "state", "run": "live", "turn": 250, "frame": 1}
        answers, _ = run_brain_over([played_turn(249), [ordinary], [self.final], [self.victory]])
        self.assertEqual([(t, f) for t, f, _ in answers], [(250, 1)])

    def test_restarting_on_the_final_board_does_not_write_an_answer(self) -> None:
        for ending in ([self.final], [self.final, self.victory]):
            with self.subTest(ending=ending):
                answers, _ = run_brain_over([played_turn(250) + ending])
                self.assertEqual(answers, [])

    def test_terminal_board_supersedes_same_poll_requests_not_a_later_live_board(self) -> None:
        board = {"kind": "state", "run": "live", "turn": 250, "frame": 2}
        old = {**board, "frame": 1}
        final_here = {**self.final, "turn": 250}
        answers, _ = run_brain_over([played_turn(249), [old, board, final_here], [board]])
        self.assertEqual([(t, f) for t, f, _ in answers], [(250, 2)])

    def test_other_seats_and_unmarked_boards_do_not_close_our_request(self) -> None:
        for final in ({**self.final, "run": "other"}, {**self.final, "ctx": "observer"}):
            with self.subTest(final=final):
                board = {"kind": "state", "run": "live", "turn": 251, "frame": 1}
                answers, _ = run_brain_over([played_turn(250), [board, final]])
                self.assertEqual([(t, f) for t, f, _ in answers], [(251, 1)])
                self.assertTrue(civ6_brain.pending_frame_needed([json.dumps(final)], "live", 250, 1))

    def test_final_scoreboard_stops_a_pending_publish_on_the_same_frame(self) -> None:
        self.assertFalse(civ6_brain.pending_frame_needed([json.dumps(self.final)], "live", 251, 0))
        normal = {**self.final, "terminal_snapshot": False}
        self.assertTrue(civ6_brain.pending_frame_needed([json.dumps(normal)], "live", 251, 0))


class PollTest(unittest.TestCase):
    """How often the journal is read: 25 ms, and a hotseat `--fast-turns`
    game's 10 ms (`--poll-seconds`); never under 5 ms."""

    def naps(self, *extra: str) -> list[float]:
        pending = [[json.dumps(LOADED) + "\n"], [], []]
        slept: list[float] = []

        def scripted(events: Path, offset: int) -> Iterator[tuple[str, int]]:
            if not pending:
                raise _JournalRead
            return ((line, offset + 1) for line in pending.pop(0))

        with tempfile.TemporaryDirectory() as temporary:
            run_dir = Path(temporary) / "live"
            run_dir.mkdir()
            (run_dir / "events.jsonl").touch()
            argv = ["civ6_brain.py", "--run-dir", str(run_dir), "--mode", "stub", *extra]
            with mock.patch.object(sys, "argv", argv), \
                    mock.patch.object(civ6_brain, "read_event_lines", scripted), \
                    mock.patch.object(civ6_brain.time, "sleep", slept.append), \
                    mock.patch("sys.stdout", io.StringIO()):
                try:
                    civ6_brain.main()
                except _JournalRead:
                    pass
        return slept

    def test_the_journal_is_read_every_25_ms_unless_asked(self) -> None:
        self.assertEqual(self.naps()[-1], 0.025)
        self.assertEqual(self.naps("--poll-seconds", "0.01")[-1], 0.01)
        self.assertEqual(self.naps("--poll-seconds", "0")[-1], 0.005, "never a busy loop")


class ReloadedGameTest(unittest.TestCase):
    """A brain started on, or running through, a game resumed from an earlier save."""

    def test_a_restarted_brain_answers_only_the_board_the_game_waits_on(self) -> None:
        history = [LOADED] + [e for turn in (1, 2, 3) for e in played_turn(turn, frames=2)]
        history += [{"kind": "state", "run": "live", "turn": 4, "frame": 0}]

        answers, printed = run_brain_over([history])

        self.assertEqual(answers, [(4, 0, 1)],
                         "no old frame is decided again, and the open turn is answered")
        self.assertIn("resuming after 3 completed turn(s); latest=3", printed)

    def test_a_restarted_brain_does_not_answer_a_finished_board(self) -> None:
        history = [LOADED] + [e for turn in (1, 2, 3) for e in played_turn(turn, frames=2)]

        answers, _ = run_brain_over([history])

        self.assertEqual(answers, [])

    def test_a_brain_started_on_a_resumed_save_plays_the_reopened_turns(self) -> None:
        # The journal ran to turn 5; the game was resumed from the turn-3 save
        # and has fallen back on turn 3 already.  The database carries what the
        # old restart wrote there: answers to the undone turns 4 and 5.
        history = [LOADED] + [e for turn in range(1, 6) for e in played_turn(turn)]
        history += [LOADED, {"kind": "state", "run": "live", "turn": 3, "frame": 0},
                    {"kind": "turn", "run": "live", "turn": 3},
                    {"kind": "orders", "run": "live", "turn": 3, "source": "fallback"},
                    {"kind": "state", "run": "live", "turn": 4, "frame": 0}]
        live = [{"kind": "turn", "run": "live", "turn": 4},
                {"kind": "state", "run": "live", "turn": 5, "frame": 0},
                {"kind": "state", "run": "live", "turn": 5, "frame": 1}]

        answers, printed = run_brain_over([history, live],
                                          seed=[(2, 1), (4, 1), (5, 1)])

        self.assertEqual(answers, [(4, 0, 1), (5, 0, 1), (5, 1, 1)],
                         "turn 4 is answered though its old self is journaled; "
                         "the undone turn 5 lost its old answer and got a new one")
        self.assertIn("dropped 1 answer(s) to turns after 4", printed)

    def test_a_running_brain_follows_a_reload_back(self) -> None:
        history = [LOADED] + [e for turn in range(1, 6) for e in played_turn(turn)]
        # Tournament 6: the workers were up before the resumed save's first board.
        live = [LOADED, {"kind": "state", "run": "live", "turn": 3, "frame": 0}]
        later = [{"kind": "turn", "run": "live", "turn": 3},
                 {"kind": "state", "run": "live", "turn": 4, "frame": 0}]

        answers, printed = run_brain_over([history, live, later], seed=[(5, 1)])

        self.assertEqual(answers, [(3, 0, 1), (4, 0, 1)])
        self.assertIn("the game was reloaded at turn 3", printed)

    def test_an_explicit_replay_turn_still_reopens_the_live_board(self) -> None:
        history = [LOADED] + [e for turn in (1, 2) for e in played_turn(turn, frames=0)]
        history += [{"kind": "state", "run": "live", "turn": 2, "frame": 0}]

        self.assertEqual(run_brain_over([history])[0], [])
        answers, printed = run_brain_over([history], "--replay-turn", "2")

        self.assertEqual(answers, [(2, 0, 1)])
        self.assertIn("reopening saved-game turn(s): 2", printed)


class EventJournalTailTest(unittest.TestCase):
    @staticmethod
    def collect(path: Path, offset: int) -> tuple[list[str], int]:
        lines = []
        for raw, offset in civ6_brain.read_event_lines(path, offset):
            lines.append(raw)
        return lines, offset

    def test_appends_during_replay_wait_for_the_first_live_poll(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "events.jsonl"
            first = '{"turn":1,"city":"Lübeck"}\r\n'.encode("utf-8")
            second = b'{"turn":2}\n'
            path.write_bytes(first + second + b'{"turn":')
            replay = civ6_brain.read_event_lines(path, 0)
            self.assertEqual(next(replay), (first.decode().replace("\r\n", "\n"), len(first)))
            with path.open("ab") as stream:
                stream.write(b'3}\n{"turn":4}\n')
            resume = len(first + second)
            self.assertEqual(list(replay), [(second.decode(), resume)])
            self.assertEqual(self.collect(path, resume),
                             (['{"turn":3}\n', '{"turn":4}\n'], path.stat().st_size))

    def test_stopping_a_busy_write_peek_does_not_hide_the_next_board(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "events.jsonl"
            first = b'{"kind":"state","turn":3}\n'
            second = b'{"kind":"state","turn":4}\n'
            path.write_bytes(first + second)
            peek = civ6_brain.read_event_lines(path, 0)
            self.assertFalse(civ6_brain.pending_frame_needed(
                (line for line, _ in peek), "live", 2, 0))
            self.assertEqual(next(peek), (second.decode(), len(first + second)))
            peek.close()
            self.assertEqual(self.collect(path, len(first)),
                             ([second.decode()], len(first + second)))
            self.assertEqual(self.collect(path, 0)[0], [first.decode(), second.decode()])

    def test_a_split_windows_newline_stays_pending_until_the_lf(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "events.jsonl"
            message = '{"city":"Lübeck","turn":9}'
            path.write_bytes(message.encode("utf-8") + b"\r")
            self.assertEqual(self.collect(path, 0), ([], 0))
            with path.open("ab") as stream:
                stream.write(b"\n")
            self.assertEqual(self.collect(path, 0),
                             ([message + "\n"], path.stat().st_size))

    def test_split_board_arrives_once_and_keeps_utf8_intact(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "events.jsonl"
            first = b'{"kind":"seat"}\n'
            board = '{"kind":"state","turn":7,"name":"Roma \u00e9"}\n'.encode("utf-8")
            split = board.index(b"\xc3") + 1
            path.write_bytes(first + board[:split])
            lines, offset = self.collect(path, 0)
            self.assertEqual(lines, [first.decode()])
            self.assertEqual(offset, len(first))
            self.assertEqual(self.collect(path, offset), ([], offset))
            with path.open("ab") as stream:
                stream.write(board[split:])
            lines, offset = self.collect(path, offset)
            self.assertEqual([json.loads(line) for line in lines],
                             [{"kind": "state", "turn": 7, "name": "Roma \u00e9"}])
            self.assertEqual(self.collect(path, offset), ([], offset))

    def test_crlf_and_invalid_utf8_keep_the_resume_position(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "events.jsonl"
            path.write_bytes(b'bad\xff\r\n{"turn":8')
            lines, offset = self.collect(path, 0)
            self.assertEqual(lines, ['bad\ufffd\n'])
            with path.open("ab") as stream:
                stream.write(b'}\r\n')
            lines, offset = self.collect(path, offset)
            self.assertEqual(json.loads(lines[0]), {"turn":8})
            self.assertEqual(self.collect(path, offset), ([], offset))

    def test_complete_batch_does_not_consume_an_unterminated_record(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "events.jsonl"
            path.write_bytes(b'{}\ninvalid\n{"turn":8}')
            lines, offset = self.collect(path, 0)
            self.assertEqual(lines, ['{}\n', 'invalid\n'])
            with path.open("ab") as stream:
                stream.write(b'\n{"turn":9}\n')
            lines, offset = self.collect(path, offset)
            self.assertEqual([json.loads(line) for line in lines], [{"turn":8}, {"turn":9}])
            self.assertEqual(offset, path.stat().st_size)

    def test_an_idle_poll_does_not_open_the_journal(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "events.jsonl"
            path.write_bytes(b'{"turn":1}\n')
            lines, offset = self.collect(path, 0)
            self.assertEqual(lines, ['{"turn":1}\n'])
            with mock.patch.object(Path, "open", side_effect=AssertionError("opened")):
                self.assertEqual(self.collect(path, offset), ([], offset))
            with path.open("ab") as stream:
                stream.write(b'{"turn":2}\n')
            lines, offset = self.collect(path, offset)
            self.assertEqual(lines, ['{"turn":2}\n'], "an append is read on the next poll")

    def test_an_unfinished_line_is_read_again_once_it_grows(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "events.jsonl"
            path.write_bytes(b'{"turn":1}\n{"tu')
            lines, offset = self.collect(path, 0)
            self.assertEqual((lines, offset), (['{"turn":1}\n'], 11))
            with mock.patch.object(Path, "open", side_effect=AssertionError("opened")):
                self.assertEqual(self.collect(path, offset), ([], offset),
                                 "the same unfinished tail is not decoded again")
            with path.open("ab") as stream:
                stream.write(b'rn":2}\n')
            lines, _ = self.collect(path, offset)
            self.assertEqual(lines, ['{"turn":2}\n'])

    def test_a_peek_from_an_older_offset_still_reads(self):
        # `still_needed` re-reads from the loop's offset without consuming.
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "events.jsonl"
            path.write_bytes(b'{"turn":1}\n{"turn":2}\n')
            _, end = self.collect(path, 0)
            lines, again = self.collect(path, 0)
            self.assertEqual((lines, again), (['{"turn":1}\n', '{"turn":2}\n'], end))


class IdlePollTest(unittest.TestCase):
    """A quiet journal is read less often; any new line restores the rate."""

    def test_the_wait_grows_with_the_quiet_up_to_a_quarter_second(self):
        wait = civ6_brain.idle_poll_seconds
        self.assertEqual(wait(0.01, 0.0), 0.01)
        self.assertEqual(wait(0.01, 0.99), 0.01, "a second of quiet first")
        self.assertAlmostEqual(wait(0.01, 1.2), 0.15)
        self.assertEqual(wait(0.01, 60.0), 0.25)
        self.assertEqual(wait(0.5, 60.0), 0.5, "never shorter than the asked interval")

    def test_the_loop_backs_off_on_a_quiet_journal_and_returns_on_a_line(self):
        self.assert_the_backoff(self.sleeps_of_a_quiet_journal())

    def test_a_process_wait_on_the_loop_thread_is_not_a_journal_poll(self):
        slept = self.sleeps_of_a_quiet_journal(process_wait=True)
        self.assertNotIn(0.001, slept)
        self.assert_the_backoff(slept)

    def test_another_threads_sleeps_are_not_the_loops(self):
        done = threading.Event()

        def waiter() -> None:
            # What `subprocess.Popen._wait` does while a child runs.
            while not done.is_set():
                time.sleep(0.001)

        other = threading.Thread(target=waiter, daemon=True)
        other.start()
        try:
            slept = self.sleeps_of_a_quiet_journal()
        finally:
            done.set()
            other.join(timeout=5)
        self.assertNotIn(0.001, slept)
        self.assert_the_backoff(slept)

    def assert_the_backoff(self, slept: list[float]) -> None:
        self.assertEqual(slept[:100], [0.01] * 100, "a second at the asked rate first")
        self.assertEqual(slept[-3], 0.25, "then four reads a second, no fewer")
        self.assertEqual(max(slept), 0.25)
        self.assertEqual(slept[-2:], [0.01, 0.01], "a new line puts the rate back")

    def sleeps_of_a_quiet_journal(self, *, process_wait: bool = False) -> list[float]:
        quiet = [[] for _ in range(120)]
        pending = [[json.dumps(LOADED) + "\n"]] + quiet + [[json.dumps(LOADED) + "\n"], []]
        clock = [0.0]
        slept: list[float] = []

        def scripted(events: Path, offset: int) -> Iterator[tuple[str, int]]:
            if not pending:
                raise _JournalRead
            if process_wait and offset == 0:
                # The first backoff in subprocess.Popen._wait can also
                # run on this very thread while the brain starts up.
                time.sleep(0.001)
            return ((line, offset + 1) for line in pending.pop(0))

        def nap(seconds: float) -> None:
            slept.append(seconds)
            clock[0] += seconds

        # Replace only the brain's reference to time. Patching the stdlib
        # functions also catches process waits on this thread and changes
        # the clock used for timeouts by other modules.
        poll_clock = mock.Mock(wraps=time, sleep=nap, monotonic=lambda: clock[0])

        # The stub brain leaves orders.sqlite open, which Windows will not delete.
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as temporary:
            run_dir = Path(temporary) / "live"
            run_dir.mkdir()
            (run_dir / "events.jsonl").touch()
            argv = ["civ6_brain.py", "--run-dir", str(run_dir), "--mode", "stub",
                    "--poll-seconds", "0.01"]
            with mock.patch.object(sys, "argv", argv), \
                    mock.patch.object(civ6_brain, "read_event_lines", scripted), \
                    mock.patch.object(civ6_brain, "time", poll_clock), \
                    mock.patch("sys.stdout", io.StringIO()):
                try:
                    civ6_brain.main()
                except _JournalRead:
                    pass
        return slept


class FakeProc:
    def __init__(self, lines: list[str]) -> None:
        self.stdout = io.StringIO("".join(lines))
        self.stdin = io.StringIO()
        self.kill = mock.Mock()
        self.wait = mock.Mock()

    def poll(self):
        return None


class _Decider(civ6_brain.Decider):
    def __init__(self, lines: list[str]) -> None:
        super().__init__(Path("/nonexistent"), Path("/nonexistent"), "domination")
        self.proc = FakeProc(lines)

    def start(self) -> None:  # pragma: no cover - must never be reached
        raise AssertionError("the canned process must not be replaced")


class OperatorHoldClockTest(unittest.TestCase):
    """The worker outlives an operator's pause instead of timing out inside it."""

    def test_the_deadline_stands_still_while_the_game_is_held(self):
        clock = civ6_brain.OperatorHoldClock(deadline=100.0)
        self.assertTrue(clock.running(50.0))
        self.assertFalse(clock.note("state", 60.0), "a board is not about the hold")
        self.assertTrue(clock.note("operator_paused", 90.0))
        # Held past the deadline: still running, however long the hold.
        self.assertTrue(clock.running(5_000.0))
        self.assertTrue(clock.note("operator_pause_held", 120.0))
        self.assertEqual(clock.held_since, 90.0, "the hold began when it was taken")
        self.assertTrue(clock.note("operator_resumed", 390.0))
        # The 300 s held are given back: 10 s were left at the hold.
        self.assertEqual(clock.deadline, 400.0)
        self.assertTrue(clock.running(399.0))
        self.assertFalse(clock.running(400.0))

    def test_a_resume_without_a_hold_changes_nothing(self):
        clock = civ6_brain.OperatorHoldClock(deadline=100.0)
        self.assertTrue(clock.note("operator_resumed", 50.0))
        self.assertEqual(clock.deadline, 100.0)
        self.assertFalse(clock.running(100.0))


class DeciderProtocolTest(unittest.TestCase):
    def test_a_plain_response_is_read(self) -> None:
        decider = _Decider([
            '{"turn":1,"orders":[{"kind":"unit","subject":7,"verb":"MOVE_TO",'
            '"x":3,"y":4}],"note":"ok"}\n'
        ])
        rows, note = decider.ask(1)
        self.assertEqual(rows, [("unit", 7, "MOVE_TO", 3, 4)])
        self.assertEqual(note, "ok")

    def test_non_response_json_is_skipped(self) -> None:
        decider = _Decider([
            '{"kind":"genome","strategy":"stock"}\n',
            '{"turn":1,"orders":[],"note":"real"}\n',
        ])
        rows, note = decider.ask(1)
        self.assertEqual(rows, [])
        self.assertEqual(note, "real")
        self.assertEqual(decider.proc.stdin.getvalue(), "1\n")

    def test_notices_do_not_queue_extra_turn_responses(self) -> None:
        decider = _Decider([
            '{"kind":"genome"}\n',
            '{"kind":"notice"}\n',
            '{"turn":1,"orders":[],"note":"first"}\n',
            '{"turn":2,"orders":[],"note":"second"}\n',
        ])
        self.assertEqual(decider.ask(1), ([], "first"))
        self.assertEqual(decider.ask(2), ([], "second"))
        self.assertEqual(decider.proc.stdin.getvalue(), "1\n2\n")

    def test_eof_after_a_notice_does_not_resend_the_request(self) -> None:
        decider = _Decider(['{"kind":"notice"}\n'])
        proc = decider.proc
        proc.stdin = mock.Mock(wraps=proc.stdin)
        self.assertEqual(decider.ask(1), ([], "decider closed"))
        self.assertIsNone(decider.proc)
        proc.stdin.write.assert_called_once_with("1\n")
        proc.stdin.close.assert_called_once()
        proc.kill.assert_called_once()
        proc.wait.assert_called_once()

    def test_only_a_fresh_server_can_recover_a_pending_frame(self) -> None:
        for bad in ["", "not json\n", "null\n", '{"turn":9,"orders":[{}]}\n',
                    '{"turn":8,"orders":[{}],"decision":{"turn":8,"frame":1}}\n',
                    '{"turn":8,"orders":null}\n']:
            with self.subTest(bad=bad):
                decider = _Decider([bad])
                old = decider.proc
                new = FakeProc(['{"turn":8,"orders":[{"kind":"unit","subject":7,"verb":"SKIP"}]}\n'])
                needed = mock.Mock(return_value=True)
                with mock.patch.object(decider, "start", side_effect=lambda: setattr(decider, "proc", new)) as start:
                    rows, note = decider.ask(8, frame=0, still_needed=needed)
                self.assertEqual(rows, [("unit", 7, "SKIP", None, None)])
                self.assertIn("restarted", note)
                old.wait.assert_called_once()
                start.assert_called_once()
                self.assertEqual(new.stdin.getvalue(), "8\n")
                self.assertEqual(needed.call_count, 2)

    def test_a_real_empty_decision_even_with_a_failure_sounding_note_is_final(self):
        decider = _Decider(['{"turn":1,"orders":[],"note":"decider closed"}\n'])
        needed = mock.Mock()
        self.assertEqual(decider.ask(1, frame=0, still_needed=needed), ([], "decider closed"))
        needed.assert_not_called()

    def test_a_stale_frame_is_dropped_before_or_after_the_replacement_starts(self):
        decider = _Decider([])
        self.assertIsNone(decider.ask(6, frame=0, still_needed=lambda: False))
        decider = _Decider([])
        new = FakeProc(['{"turn":6,"orders":[{"kind":"unit","verb":"SKIP"}]}\n'])
        with mock.patch.object(decider, "start", side_effect=lambda: setattr(decider, "proc", new)):
            self.assertIsNone(decider.ask(6, frame=0, still_needed=mock.Mock(side_effect=[True, False])))

    def test_two_broken_pipes_cost_at_most_one_restart(self):
        decider = _Decider([])
        old = decider.proc
        old.stdin = mock.Mock()
        old.stdin.flush.side_effect = old.stdin.close.side_effect = BrokenPipeError()
        new = FakeProc([])
        with mock.patch.object(decider, "start", side_effect=lambda: setattr(decider, "proc", new)) as start:
            rows, note = decider.ask(6, frame=0, still_needed=lambda: True)
        start.assert_called_once()
        self.assertEqual(rows, [])
        self.assertIn("decider died", note)
        self.assertIn("decider closed", note)
        old.wait.assert_called_once()
        new.wait.assert_called_once()

    def test_notices_and_a_restart_share_the_original_timeout(self):
        decider = _Decider([])
        decider.ask_timeout_s = 10
        budgets = []
        now = 0

        def receive(timeout):
            nonlocal now
            now += 2
            budgets.append(timeout)
            return ['{"kind":"notice"}\n', None, '{"turn":6,"orders":[]}\n'][len(budgets) - 1]

        def connect():
            decider.proc = FakeProc([])
            decider._lines_stream = decider.proc.stdout
            decider._lines = mock.Mock()
            decider._lines.get.side_effect = receive

        connect()
        with mock.patch.object(decider, "start", side_effect=connect), \
                mock.patch.object(civ6_brain.time, "monotonic", side_effect=lambda: now):
            decider.ask(6, frame=0, still_needed=lambda: True)
        self.assertEqual(budgets, [10, 8, 6])

    def test_live_worker_replaces_a_wrong_frame_only_before_host_timeout(self):
        board = {"kind": "state", "run": "live", "turn": 6, "frame": 0}
        timeout = dict(board, kind="combat_frame_timeout")
        for stale in (False, True):
            with self.subTest(stale=stale):
                decider = _Decider(['{"turn":6,"orders":[],"decision":{"turn":6,"frame":1}}\n'])
                new = FakeProc(['{"turn":6,"orders":[{"kind":"unit","verb":"SKIP"}]}\n'])
                with mock.patch.object(civ6_brain, "Decider", return_value=decider), \
                        mock.patch.object(decider, "start", side_effect=lambda: setattr(decider, "proc", new)), \
                        mock.patch.object(civ6_brain, "record_note"):
                    answers, _ = run_brain_over([[board], [timeout] if stale else [], []],
                                                "--mode", "civvis", "--bin", sys.executable,
                                                "--github-refresh-seconds", "0")
                self.assertEqual(answers, [] if stale else [(6, 0, 1)])
                self.assertEqual(new.stdin.getvalue(), "" if stale else "6\n")

    def test_a_server_lost_during_or_between_replans_waits_for_next_turn(self):
        for exited in (True, False):
            with self.subTest(exited=exited):
                decider = _Decider(['{"turn":6,"orders":[]}\n'])
                self.assertEqual(decider.ask(6, frame=0), ([], ""))
                if exited:
                    decider.proc.poll = lambda: 1
                for frame in (1, 2):
                    rows, note = decider.ask(6, frame=frame, still_needed=lambda: True)
                    self.assertEqual(rows, [])
                    self.assertIn("decider", note)
                new = FakeProc(['{"turn":7,"orders":[],"note":"fresh"}\n'])
                with mock.patch.object(decider, "start", side_effect=lambda: setattr(decider, "proc", new)):
                    self.assertEqual(decider.ask(7, frame=0, still_needed=lambda: True), ([], "fresh"))

    def test_a_live_update_waits_for_the_next_opening_board(self):
        calls = []
        updater = mock.Mock()
        updater.take_ready.side_effect = lambda: calls.append("check")
        decider = mock.Mock()

        def answer(turn, *, frame, still_needed):
            calls.append((turn, frame))
            return [], ""

        decider.ask.side_effect = answer
        boards = [[dict(kind="state", run="live", turn=t, frame=f)] for t, f in [(8, 0), (8, 1), (9, 0)]]
        with mock.patch.object(civ6_brain, "Decider", return_value=decider), \
                mock.patch.object(civ6_brain, "GitHubRuntimeUpdater", return_value=updater):
            run_brain_over(boards, "--mode", "civvis", "--bin", sys.executable, "--github-refresh-seconds", "5")
        self.assertEqual(calls, ["check", (8, 0), (8, 1), "check", (9, 0)])


class _RuntimeCommandRunner:
    def __init__(self, revision: str, fail_build: bool = False) -> None:
        self.revision = revision
        self.fail_build = fail_build
        self.calls: list[tuple[list[str], Path]] = []

    def __call__(self, command, cwd, capture_output, text, timeout, env):
        command = list(command)
        cwd = Path(cwd)
        self.calls.append((command, cwd))
        if command[0] == "git" and command[-2:] == ["rev-parse", "origin/main"]:
            return SimpleNamespace(returncode=0, stdout=self.revision + "\n", stderr="")
        if command[0] == "git" and "worktree" in command and "add" in command:
            source = Path(command[-2])
            (source / "tools").mkdir(parents=True)
            (source / ".git").write_text("gitdir: fake\n")
            (source / "tools" / "civ6_brain.py").write_text("# fetched brain\n")
            return SimpleNamespace(returncode=0, stdout="", stderr="")
        if command[0] == "cargo":
            if self.fail_build:
                return SimpleNamespace(returncode=101, stdout="", stderr="compile error")
            built = Path(env["CARGO_TARGET_DIR"]) / "release" / "civvis_orders"
            built.parent.mkdir(parents=True, exist_ok=True)
            built.write_bytes(b"verified GitHub binary")
            built.chmod(0o755)
        return SimpleNamespace(returncode=0, stdout="", stderr="")


class GitHubRuntimeUpdaterTest(unittest.TestCase):
    NEW = "a" * 40
    OLD = "b" * 40

    def updater(self, root: Path, runner: _RuntimeCommandRunner,
                current: str | None = OLD) -> civ6_brain.GitHubRuntimeUpdater:
        repo = root / "repo"
        repo.mkdir()
        return civ6_brain.GitHubRuntimeUpdater(
            repo=repo,
            current_revision=current,
            cache_root=root / "cache",
            command_runner=runner,
        )

    def test_new_main_is_built_offline_and_published_by_exact_sha(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            runner = _RuntimeCommandRunner(self.NEW)
            updater = self.updater(root, runner)

            offered = updater.refresh_once()

            self.assertIsNotNone(offered)
            self.assertEqual(offered.revision, self.NEW)
            self.assertEqual(
                offered.binary,
                (root / "cache" / "published" / self.NEW /
                 "civvis_orders").resolve(),
            )
            self.assertEqual(offered.binary.read_bytes(), b"verified GitHub binary")
            self.assertTrue(offered.brain.is_file())
            self.assertEqual(updater.take_ready(), offered)
            commands = [call[0] for call in runner.calls]
            self.assertTrue(any(command[-4:] == ["fetch", "--quiet", "origin", "main"]
                                for command in commands))
            self.assertTrue(any("worktree" in command and self.NEW in command
                                for command in commands))
            self.assertTrue(any(command[:3] == ["cargo", "build", "--release"]
                                and "--locked" in command for command in commands))

    def test_multiple_main_advances_are_built_and_offered_during_one_game(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            runner = _RuntimeCommandRunner(self.NEW)
            updater = self.updater(root, runner)

            first = updater.refresh_once()
            self.assertEqual(updater.take_ready(), first)
            runner.revision = "c" * 40
            second = updater.refresh_once()

            self.assertIsNotNone(second)
            self.assertEqual(second.revision, "c" * 40)
            self.assertEqual(updater.take_ready(), second)
            commands = [call[0] for call in runner.calls]
            self.assertTrue(any(
                command[:4] == ["git", "-C", str(updater.source), "checkout"]
                and command[-1] == "c" * 40
                for command in commands
            ))
            self.assertEqual(
                sum(command[0] == "cargo" for command in commands), 2
            )

    def test_a_failed_github_build_never_replaces_the_verified_runtime(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            updater = self.updater(
                root, _RuntimeCommandRunner(self.NEW, fail_build=True)
            )

            with self.assertRaisesRegex(RuntimeError, "compile error"):
                updater.refresh_once()

            self.assertIsNone(updater.take_ready())
            self.assertFalse(
                (root / "cache" / "published" / self.NEW / "civvis_orders").exists()
            )

    def test_an_unchanged_main_does_not_rebuild_or_restart(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            runner = _RuntimeCommandRunner(self.NEW)
            updater = self.updater(root, runner, current=self.NEW)

            self.assertIsNone(updater.refresh_once())
            self.assertIsNone(updater.take_ready())
            self.assertFalse(any(call[0][0] == "cargo" for call in runner.calls))

    def test_runtime_exec_preserves_the_run_and_replaces_provenance(self) -> None:
        runtime = civ6_brain.LiveRuntime(
            revision=self.NEW,
            binary=Path("/verified/civvis_orders"),
            brain=Path("/github/tools/civ6_brain.py"),
        )

        command = civ6_brain.runtime_exec_command(
            runtime,
            ["old-brain.py", "--run-dir", "/run", "--bin=/old/bin",
             "--victory", "science"],
        )

        self.assertEqual(command[0], sys.executable)
        self.assertEqual(command[1], "/github/tools/civ6_brain.py")
        self.assertIn("--bin=/verified/civvis_orders", command)
        self.assertEqual(
            command[command.index("--runtime-revision") + 1], self.NEW
        )
        self.assertEqual(command[command.index("--run-dir") + 1], "/run")

    def test_supplied_binary_uses_its_nearest_worktree_revision(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            checkout = Path(temporary) / "decider-checkout"
            binary = checkout / "target" / "release" / "civvis_orders"
            binary.parent.mkdir(parents=True)
            binary.write_bytes(b"worktree binary")
            (checkout / ".git").mkdir()

            with mock.patch.object(
                civ6_brain, "local_revision", return_value=self.NEW
            ) as revision:
                self.assertEqual(
                    civ6_brain.launch_provenance(
                        binary, None, Path("/bridge-checkout")
                    ),
                    (self.NEW, "binary-checkout"),
                )
            revision.assert_called_once_with(checkout.resolve())

    def test_unverified_binary_does_not_fall_back_to_the_bridge_revision(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            binary = Path(temporary) / "civvis_orders"
            binary.write_bytes(b"unpackaged binary")

            with mock.patch.object(
                civ6_brain, "local_revision", return_value=self.NEW
            ) as revision:
                self.assertEqual(
                    civ6_brain.launch_provenance(
                        binary, None, Path("/bridge-checkout")
                    ),
                    (None, "unverified-binary"),
                )
            revision.assert_not_called()

    def test_published_runtime_path_carries_its_revision(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            binary = (Path(temporary) / "published" / self.NEW
                      / "civvis_orders")
            binary.parent.mkdir(parents=True)
            binary.write_bytes(b"published binary")

            self.assertEqual(
                civ6_brain.binary_provenance(binary),
                (self.NEW, "published-path"),
            )

    def test_runtime_event_records_binary_revision_source_and_digest(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            checkout = root / "decider-checkout"
            binary = checkout / "target" / "release" / "civvis_orders"
            binary.parent.mkdir(parents=True)
            binary.write_bytes(b"exact executable bytes")
            (checkout / ".git").mkdir()
            runtime = civ6_brain.LiveRuntime(
                revision=self.NEW,
                binary=binary,
                brain=checkout / "tools" / "civ6_brain.py",
            )
            run = root / "run"
            run.mkdir()

            with mock.patch.object(
                civ6_brain, "local_revision", return_value=self.NEW
            ):
                civ6_brain.record_runtime_event(
                    run, "start", None, None, runtime,
                    source="binary-checkout",
                )

            event = json.loads(
                (root / "run" / "runtime_updates.jsonl").read_text()
            )
            self.assertEqual(event["source"], "binary-checkout")
            self.assertEqual(event["binary_revision"], self.NEW)
            self.assertEqual(event["binary_source"], "binary-checkout")
            self.assertEqual(
                event["binary_sha256"],
                "135a9af43260004bfc617b97f806fcc6600e211fe0219d6c4311ef8cc6d59b48",
            )

    def test_decider_drops_its_old_process_before_using_the_new_binary(self) -> None:
        decider = civ6_brain.Decider(
            Path("/old/civvis_orders"), Path("/run"), "science"
        )
        with mock.patch.object(decider, "stop") as stop:
            changed = decider.use_runtime(Path("/verified/civvis_orders"))

        self.assertTrue(changed)
        stop.assert_called_once_with()
        self.assertEqual(decider.binary, Path("/verified/civvis_orders"))

    def test_runtime_handoff_is_durable_and_names_both_revisions(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            run = Path(temporary)
            runtime = civ6_brain.LiveRuntime(
                revision=self.NEW,
                binary=Path("/verified/civvis_orders"),
                brain=Path("/github/tools/civ6_brain.py"),
            )

            civ6_brain.record_runtime_event(
                run, "handoff", 42, self.OLD, runtime
            )

            event = json.loads((run / "runtime_updates.jsonl").read_text())
            self.assertEqual(event["status"], "handoff")
            self.assertEqual(event["turn"], 42)
            self.assertEqual(event["from_revision"], self.OLD)
            self.assertEqual(event["to_revision"], self.NEW)
            self.assertEqual(event["source"], "origin/main")
            self.assertRegex(
                event["utc"], r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$",
                "every runtime row carries when, so staleness is computable",
            )

    def test_the_heartbeat_is_written_on_success_and_carries_a_failure(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            updater = self.updater(root, _RuntimeCommandRunner(self.NEW))
            updater._write_heartbeat()
            beat = json.loads(updater.heartbeat_path().read_text())
            self.assertEqual(beat["current_revision"], self.OLD)
            self.assertEqual(beat["last_error"], "")
            self.assertRegex(beat["utc"], r"Z$")

            # A refresh failure reaches the heartbeat, so the ladder check can
            # say WHY the game may be playing old code, not only that it might.
            updater._last_error = "cargo build failed (101)"
            updater._write_heartbeat()
            beat = json.loads(updater.heartbeat_path().read_text())
            self.assertEqual(beat["last_error"], "cargo build failed (101)")

    def test_a_disabled_refresh_stamps_the_heartbeat_as_chosen_silence(self) -> None:
        """`--github-refresh-seconds 0` runs no updater; the stamp replaces
        whatever the last enabled run froze on disk so the ladder check stops
        alarming on its age forever."""
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "live-game-runtime"
            (root / "nested").mkdir(parents=True)  # pre-existing cache is fine
            civ6_brain.write_disabled_heartbeat(cache_root=root,
                                               revision="abc123")
            beat = json.loads((root / "heartbeat.json").read_text())
            self.assertEqual(beat["refresh"], "disabled")
            self.assertEqual(beat["current_revision"], "abc123")
            self.assertEqual(beat["last_error"], "")
            self.assertRegex(beat["utc"], r"Z$")


class OrderPublicationDiskRecoveryTest(unittest.TestCase):
    @staticmethod
    def large_frame():
        # Larger than the existing database, without writing to any live file.
        return [("unit", i, "MOVE" + "x" * 1_000, 1, 2) for i in range(120)]

    @staticmethod
    def cap_database(conn):
        pages = conn.execute("PRAGMA page_count").fetchone()[0]
        assert conn.execute(f"PRAGMA max_page_count={pages}").fetchone()[0] == pages

    def test_real_sqlite_full_keeps_old_ready_until_the_same_frame_can_commit(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "probe.sqlite"
            with civ6_brain.connect(path) as writer, sqlite3.connect(path) as reader:
                civ6_brain.write_turn(writer, "run", 122, [("end", None, None, None, None)])
                self.cap_database(writer)
                rows = self.large_frame()
                with self.assertRaises(sqlite3.OperationalError) as failed:
                    civ6_brain.write_turn(writer, "run", 122, rows, frame=1)
                self.assertTrue(civ6_brain.sqlite_disk_full(failed.exception))
                self.assertFalse(writer.in_transaction)

                def capacity_returns(_delay):
                    self.assertFalse(writer.in_transaction)
                    self.assertEqual(reader.execute("SELECT frame, count FROM ready").fetchall(),
                                     [(0, 1)])
                    self.assertEqual(reader.execute("SELECT frame FROM orders").fetchall(), [(0,)])
                    writer.execute("PRAGMA max_page_count=10000")

                with mock.patch.object(civ6_brain.time, "sleep", side_effect=capacity_returns) as pause:
                    written = civ6_brain.write_turn_with_retry(
                        writer, "run", 122, rows, 1, lambda: True)
                self.assertEqual(written, len(rows))
                pause.assert_called_once_with(0.25)
                self.assertEqual(reader.execute("SELECT frame, count FROM ready").fetchall(),
                                 [(1, len(rows))])
                self.assertEqual(
                    reader.execute("SELECT subject, verb FROM orders WHERE frame=1 ORDER BY seq").fetchall(),
                    [(subject, verb) for _, subject, verb, _, _ in rows])
                self.assertEqual(reader.execute("SELECT kind FROM orders WHERE frame=0").fetchall(),
                                 [("end",)])

    def test_when_the_host_moves_on_no_late_batch_or_ready_row_is_published(self):
        with tempfile.TemporaryDirectory() as tmp:
            with civ6_brain.connect(Path(tmp) / "probe.sqlite") as writer:
                old = ("unit", 7, "FORTIFY", None, None)
                civ6_brain.write_turn(writer, "run", 122, [old])
                self.cap_database(writer)
                later = [json.dumps({"run": "run", "kind": "combat_frame_timeout",
                                     "turn": 122, "frame": 1})]
                with mock.patch.object(civ6_brain.time, "sleep") as pause:
                    written = civ6_brain.write_turn_with_retry(
                        writer, "run", 122, self.large_frame(), 1,
                        lambda: civ6_brain.pending_frame_needed(later, "run", 122, 1))
                self.assertIsNone(written)
                pause.assert_called_once()
                self.assertFalse(writer.in_transaction)
                self.assertEqual(writer.execute("SELECT frame, count FROM ready").fetchall(),
                                 [(0, 1)])
                self.assertEqual(writer.execute("SELECT subject, verb FROM orders").fetchall(),
                                 [(7, "FORTIFY")])

    def test_ready_and_orders_are_one_commit_and_a_marker_failure_rolls_back_rows(self):
        with tempfile.TemporaryDirectory() as tmp:
            with civ6_brain.connect(Path(tmp) / "probe.sqlite") as writer:
                statements = []
                writer.set_trace_callback(statements.append)
                civ6_brain.write_turn(writer, "run", 122, [])
                self.assertEqual(sum(x == "COMMIT" for x in statements), 1)
                self.assertEqual(writer.execute("SELECT frame, count FROM ready").fetchall(),
                                 [(0, 0)])
                writer.execute("""CREATE TRIGGER fail_marker BEFORE INSERT ON ready
                    WHEN NEW.frame = 1 BEGIN SELECT RAISE(ABORT, "failed ready marker"); END""")
                with self.assertRaisesRegex(sqlite3.IntegrityError, "failed ready marker"):
                    civ6_brain.write_turn(writer, "run", 122,
                                          [("research", None, "TECH_MINING", None, None)],
                                          frame=1)
                self.assertEqual(writer.execute("SELECT * FROM orders").fetchall(), [])
                self.assertEqual(writer.execute("SELECT frame, count FROM ready").fetchall(),
                                 [(0, 0)])

    def test_other_sqlite_failures_still_surface_and_old_python_recognizes_disk_full(self):
        self.assertTrue(civ6_brain.sqlite_disk_full(sqlite3.OperationalError(
            "database or disk is full")))
        with mock.patch.object(civ6_brain, "write_turn", side_effect=sqlite3.OperationalError(
                "database is locked")), mock.patch.object(civ6_brain.time, "sleep") as pause:
            with self.assertRaisesRegex(sqlite3.OperationalError, "database is locked"):
                civ6_brain.write_turn_with_retry(mock.Mock(), "run", 122, [], 0, lambda: True)
        pause.assert_not_called()

    def test_brain_retries_one_decision_and_tails_a_new_board_after_a_stale_wait(self):
        original = civ6_brain.write_turn
        for host_advances in (False, True):
            with self.subTest(host_advances=host_advances), tempfile.TemporaryDirectory() as tmp:
                run = Path(tmp)
                events = run / "events.jsonl"
                events.write_text(json.dumps({"kind": "state", "turn": 122}) + "\n")
                attempts, committed = [], []

                def publish(conn, tag, turn, rows, frame):
                    attempts.append((turn, rows, frame))
                    if len(attempts) == 1:
                        raise sqlite3.OperationalError("database or disk is full")
                    written = original(conn, tag, turn, rows, frame)
                    committed.append(turn)
                    return written

                def sleep(seconds):
                    if seconds == 0.25 and host_advances:
                        with events.open("a") as stream:
                            stream.write(json.dumps({"kind": "state", "turn": 123}) + "\n")
                    elif committed:
                        raise _JournalRead

                argv = ["civ6_brain.py", "--run-dir", str(run), "--mode", "stub"]
                with mock.patch.object(sys, "argv", argv), \
                        mock.patch("sys.stdout", io.StringIO()), \
                        mock.patch.object(civ6_brain, "write_turn", side_effect=publish), \
                        mock.patch.object(civ6_brain, "stub_orders",
                                          wraps=civ6_brain.stub_orders) as decide, \
                        mock.patch.object(civ6_brain.time, "sleep", side_effect=sleep):
                    with self.assertRaises(_JournalRead):
                        civ6_brain.main()
                if host_advances:
                    self.assertEqual([attempt[0] for attempt in attempts], [122, 123])
                    self.assertEqual(decide.call_count, 2)
                    self.assertEqual(committed, [123])
                else:
                    self.assertEqual([attempt[0] for attempt in attempts], [122, 122])
                    self.assertIs(attempts[0][1], attempts[1][1])
                    self.assertEqual(decide.call_count, 1)
                    self.assertEqual(committed, [122])

    def test_a_worker_ends_when_the_program_at_its_wake_pipe_is_gone(self):
        for lines, seconds in (("\n", 60), ("", 1)):
            with self.subTest(lines=lines), tempfile.TemporaryDirectory() as tmp:
                run = Path(tmp) / "run"
                run.mkdir()
                (run / "events.jsonl").touch()
                reader, writer = os.pipe()
                os.write(writer, lines.encode())
                os.close(writer)
                argv = ["civ6_brain.py", "--run-dir", str(run), "--mode", "stub",
                        "--wake-stdin", "--seconds", str(seconds)]
                began = time.monotonic()
                with os.fdopen(reader) as pipe, mock.patch.object(sys, "argv", argv), \
                        mock.patch.object(sys, "stdin", pipe), \
                        mock.patch("sys.stdout", io.StringIO()):
                    self.assertEqual(civ6_brain.main(), 0)
                took = time.monotonic() - began
                if lines:
                    self.assertLess(took, 30, "it was woken before, so the closed pipe ends it")
                else:
                    self.assertGreaterEqual(took, 0.9, "never woken: it stays for its time")

    def test_retry_only_while_the_host_still_needs_the_frame(self):
        def needed(*events):
            return civ6_brain.pending_frame_needed([json.dumps(e) for e in events], "run", 122, 0)

        self.assertTrue(needed(
            {"kind": "await", "turn": 122},
            {"kind": "state", "turn": 122, "frame": 0},
            {"kind": "state", "turn": 123, "run": "other"},
            {"kind": "defeat", "turn": 122, "ours": False},
            {"kind": "loaded", "ctx": "menu"}))
        for event in [
            {"kind": "state", "turn": 123},
            {"kind": "state", "turn": 122, "frame": 1},
            {"kind": "turn", "turn": 122},
            {"kind": "orders_stale", "turn": 122},
            {"kind": "orders", "turn": 122, "frame": 0},
            {"kind": "loaded", "ctx": "agent"},
            {"kind": "defeat", "turn": 122, "ours": True},
            {"kind": "victory", "turn": 122},
        ]:
            with self.subTest(event=event):
                self.assertFalse(needed(event))


class Civ6BrainTest(unittest.TestCase):
    def test_new_government_progression_is_not_blocked(self) -> None:
        seen: set[str] = set()
        rows = [("government", None, "GOVERNMENT_CLASSICAL_REPUBLIC", None, None)]

        guarded, blocked = civ6_brain.guard_government_orders(
            {"government": "GOVERNMENT_CHIEFDOM"}, rows, seen
        )

        self.assertEqual(guarded, rows)
        self.assertEqual(blocked, [])
        self.assertEqual(seen, {"GOVERNMENT_CHIEFDOM"})

    def test_return_to_an_observed_government_is_blocked(self) -> None:
        seen = {
            "GOVERNMENT_MONARCHY",
            "GOVERNMENT_THEOCRACY",
            "GOVERNMENT_MERCHANT_REPUBLIC",
        }
        rows = [
            ("research", None, "TECH_INDUSTRIALIZATION", None, None),
            ("government", None, "GOVERNMENT_MONARCHY", None, None),
        ]

        guarded, blocked = civ6_brain.guard_government_orders(
            {"government": "GOVERNMENT_MERCHANT_REPUBLIC"}, rows, seen
        )

        self.assertEqual(
            guarded,
            [("research", None, "TECH_INDUSTRIALIZATION", None, None)],
        )
        self.assertEqual(
            blocked,
            ["GOVERNMENT_MONARCHY: return to a previously used government"],
        )

    def test_anarchy_does_not_restart_the_previous_government(self) -> None:
        seen = {"GOVERNMENT_MERCHANT_REPUBLIC"}
        rows = [
            ("government", None, "GOVERNMENT_MERCHANT_REPUBLIC", None, None),
            ("unit", 7, "MOVE_TO", 3, 4),
        ]

        guarded, blocked = civ6_brain.guard_government_orders(
            {"government": None, "policy_slots": 0}, rows, seen
        )

        self.assertEqual(guarded, [("unit", 7, "MOVE_TO", 3, 4)])
        self.assertEqual(
            blocked,
            ["GOVERNMENT_MERCHANT_REPUBLIC: government transition in progress"],
        )

    def test_opening_government_choice_remains_available(self) -> None:
        seen: set[str] = set()
        rows = [("government", None, "GOVERNMENT_CHIEFDOM", None, None)]

        guarded, blocked = civ6_brain.guard_government_orders(
            {"government": None, "policy_slots": 0}, rows, seen
        )

        self.assertEqual(guarded, rows)
        self.assertEqual(blocked, [])

    def test_resume_checkpoint_contains_only_ready_turns_for_this_run(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            conn = civ6_brain.connect(Path(temporary) / "orders.sqlite")
            civ6_brain.write_turn(conn, "live", 3, [("research", None, "TECH_MINING", None, None)])
            conn.execute("INSERT INTO ready (run, turn, count) VALUES (?,?,?)", ("other", 4, 0))
            conn.commit()

            self.assertEqual(civ6_brain.completed_turns(conn, "live"), {3})
            self.assertEqual(civ6_brain.completed_turns(conn, "other"), {4})
            self.assertEqual(civ6_brain.completed_turns(conn, "missing"), set())
            conn.close()

    def test_an_explicit_autosave_replay_reopens_only_that_turn(self) -> None:
        served = {42, 43, 44}

        reopened = civ6_brain.reopen_saved_turns(served, [43, -1, 99, 43])

        self.assertEqual(reopened, [43, 99])
        self.assertEqual(served, {42, 44})

    def test_a_combat_frame_is_written_beside_the_opening_board_not_over_it(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            conn = civ6_brain.connect(Path(temporary) / "orders.sqlite")
            civ6_brain.write_turn(conn, "live", 9, [
                ("unit", 5, "MOVE_TO", 3, 2), ("unit", 5, "RANGE_ATTACK", 4, 2)])
            civ6_brain.write_turn(conn, "live", 9, [("unit", 6, "FORTIFY", None, None)], frame=1)

            rows = conn.execute(
                "SELECT frame, seq, verb FROM orders WHERE run = 'live' AND turn = 9 ORDER BY seq"
            ).fetchall()
            self.assertEqual(rows, [
                (0, 0, "MOVE_TO"), (0, 1, "RANGE_ATTACK"),
                (1, civ6_brain.FRAME_SEQ_STRIDE, "FORTIFY"),
            ], "the frame's rows sit beside the opening board's, in their own seq band")
            ready = conn.execute(
                "SELECT frame, count FROM ready WHERE run = 'live' AND turn = 9").fetchall()
            self.assertEqual(ready, [(1, 1)], "one ready row per turn names the newest frame")
            # The turn is still a completed turn for a resuming brain.
            self.assertEqual(civ6_brain.completed_turns(conn, "live"), {9})
            # Rewriting the opening board leaves the frame alone and vice versa.
            civ6_brain.write_turn(conn, "live", 9, [("unit", 7, "FORTIFY", None, None)])
            rows = conn.execute(
                "SELECT frame, seq FROM orders WHERE run = 'live' AND turn = 9 ORDER BY seq"
            ).fetchall()
            self.assertEqual(rows, [(0, 0), (1, civ6_brain.FRAME_SEQ_STRIDE)])
            conn.close()

    def test_a_database_from_before_combat_frames_gains_the_column(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "orders.sqlite"
            old = civ6_brain.sqlite3.connect(str(path))
            old.executescript("""
                CREATE TABLE orders (run TEXT NOT NULL, turn INTEGER NOT NULL, seq INTEGER NOT NULL,
                    kind TEXT NOT NULL, subject INTEGER, verb TEXT, x INTEGER, y INTEGER,
                    PRIMARY KEY (run, turn, seq));
                CREATE TABLE ready (run TEXT NOT NULL, turn INTEGER NOT NULL, count INTEGER NOT NULL,
                    PRIMARY KEY (run, turn));
                INSERT INTO orders VALUES ('live', 2, 0, 'unit', 5, 'FORTIFY', NULL, NULL);
                INSERT INTO ready VALUES ('live', 2, 1);
            """)
            old.commit()
            old.close()

            conn = civ6_brain.connect(path)
            columns = {row[1] for row in conn.execute("PRAGMA table_info(orders)")}
            self.assertIn("frame", columns)
            columns = {row[1] for row in conn.execute("PRAGMA table_info(ready)")}
            self.assertIn("frame", columns)
            self.assertEqual(
                conn.execute("SELECT frame FROM orders WHERE turn = 2").fetchall(), [(0,)],
                "rows from before the column read as the opening board")
            # And a frame can now be written on top of the migrated schema.
            civ6_brain.write_turn(conn, "live", 2, [("unit", 5, "RANGE_ATTACK", 4, 2)], frame=1)
            self.assertEqual(
                conn.execute("SELECT frame, seq FROM orders WHERE turn = 2 ORDER BY seq").fetchall(),
                [(0, 0), (1, civ6_brain.FRAME_SEQ_STRIDE)])
            conn.close()

    def test_the_ledger_recovers_only_finished_turns_for_the_run(self) -> None:
        ledger = civ6_brain.TurnLedger("live")
        for event in [
            {"kind": "state", "run": "live", "turn": 5},
            {"kind": "turn", "run": "other", "turn": 6},
            {"kind": "turn", "run": "live", "turn": 7},
            {"kind": "turn", "run": "live", "turn": "8"},
            {"kind": "turn", "run": "live", "turn": "bad"},
        ]:
            self.assertIsNone(ledger.note(event))

        self.assertEqual(ledger.served, {7, 8})
        self.assertTrue(ledger.answered(7, 0))
        self.assertFalse(ledger.answered(5, 0), "an exported board is not a finished turn")

    def test_a_save_reload_reopens_the_turns_it_undid(self) -> None:
        # Tournament 6 game 2: turns through 204 were journaled, then the game
        # was resumed from its turn-200 save and waited on each of 200-204.
        ledger = civ6_brain.TurnLedger("live", served={1, 2})
        self.assertIsNone(ledger.note({"kind": "loaded", "ctx": "agent", "run": "live"}))
        self.assertIsNone(ledger.note({"kind": "state", "run": "live", "turn": 1}),
                          "a new game's first board undoes nothing")
        self.assertEqual(ledger.served, {1, 2}, "the SQLite checkpoint survives the opening")
        for turn in range(1, 205):
            ledger.note({"kind": "state", "run": "live", "turn": turn})
            ledger.note({"kind": "turn", "run": "live", "turn": turn})
            ledger.note({"kind": "state", "run": "live", "turn": turn, "frame": 1})
            ledger.note({"kind": "orders", "run": "live", "turn": turn, "frame": 1})
        self.assertTrue(ledger.answered(200, 0))
        self.assertTrue(ledger.answered(203, 1))

        ledger.note({"kind": "loaded", "ctx": "setup"})
        self.assertIsNone(ledger.note({"kind": "state", "run": "live", "turn": 204, "frame": 2}),
                          "the setup screen's script loading is not a game load")
        ledger.note({"kind": "loaded", "ctx": "agent", "run": "live"})
        self.assertEqual(ledger.note({"kind": "state", "run": "live", "turn": 200}), 200)

        self.assertEqual(ledger.turn, 200)
        self.assertEqual(max(ledger.served), 199)
        for turn in range(200, 205):
            self.assertFalse(ledger.answered(turn, 0))
            self.assertFalse(ledger.answered(turn, 1))
        self.assertTrue(ledger.answered(199, 1))
        # The reloaded game plays on, and its own turns are finished turns.
        ledger.note({"kind": "turn", "run": "live", "turn": 200})
        self.assertTrue(ledger.answered(200, 0))
        self.assertFalse(ledger.answered(201, 0))

    def test_a_frame_the_mod_gave_up_on_is_over(self) -> None:
        ledger = civ6_brain.TurnLedger("live")
        ledger.note({"kind": "state", "run": "live", "turn": 9, "frame": 1})
        self.assertFalse(ledger.answered(9, 1))
        ledger.note({"kind": "combat_frame_timeout", "run": "live", "turn": 9, "frame": 1})
        self.assertTrue(ledger.answered(9, 1))
        self.assertFalse(ledger.answered(9, 0), "a frame never stands for the opening board")

    def test_forgetting_answers_keeps_earlier_turns_and_other_runs(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            conn = civ6_brain.connect(Path(temporary) / "orders.sqlite")
            row = [("research", None, "TECH_MINING", None, None)]
            for turn in (3, 4, 5):
                civ6_brain.write_turn(conn, "live", turn, row)
                civ6_brain.write_turn(conn, "live", turn, row, frame=1)
            civ6_brain.write_turn(conn, "other", 5, row)

            self.assertEqual(civ6_brain.forget_answers_from(conn, "live", 4), 2)

            self.assertEqual(civ6_brain.completed_turns(conn, "live"), {3})
            self.assertEqual(civ6_brain.completed_turns(conn, "other"), {5})
            self.assertEqual(
                conn.execute("SELECT DISTINCT run, turn FROM orders ORDER BY run, turn").fetchall(),
                [("live", 3), ("other", 5)])
            conn.close()

    def test_default_orders_database_is_scoped_to_its_run(self) -> None:
        run = Path("/tmp/civvis-run")

        self.assertEqual(civ6_brain.orders_db_path(run), run / "orders.sqlite")
        self.assertEqual(
            civ6_brain.orders_db_path(run, "/tmp/explicit-orders.sqlite"),
            Path("/tmp/explicit-orders.sqlite"),
        )

    def test_decider_passes_the_selected_strategy_and_reported_civilization(self) -> None:
        decider = civ6_brain.Decider(
            Path("/tmp/civvis-orders"), Path("/tmp/live-run"), "civvis",
            strategy="auto", with_=["stacked-escort"],
        )
        decider.set_civ("CIVILIZATION_ROME")

        command = decider.command()

        self.assertEqual(command[0], "/tmp/civvis-orders")
        self.assertIn("--fresh-board", command)
        self.assertEqual(command[command.index("--strategy") + 1], "auto")
        self.assertEqual(command[command.index("--civ") + 1], "CIVILIZATION_ROME")
        self.assertEqual(command[command.index("--with") + 1], "stacked-escort")

    def test_per_turn_decider_forwards_the_exact_force_on_arm(self) -> None:
        response = SimpleNamespace(returncode=0, stdout='{"orders":[]}', stderr="")
        with mock.patch.object(civ6_brain.subprocess, "run", return_value=response) as run:
            rows = civ6_brain.civvis_orders(
                Path("/tmp/civvis-orders"), Path("/tmp/live-run"), 17, "science",
                without=["peacetime-deterrence"], with_=["stacked-escort"],
            )
        self.assertEqual(rows, [])
        command = run.call_args.args[0]
        self.assertEqual(command[command.index("--with") + 1], "stacked-escort")
        self.assertEqual(
            command[command.index("--without") + 1], "peacetime-deterrence"
        )

    def test_default_decider_keeps_stock_weights(self) -> None:
        decider = civ6_brain.Decider(
            Path("/tmp/civvis-orders"),
            Path("/tmp/live-run"),
            civ6_brain.DEFAULT_VICTORY,
        )

        command = decider.command()

        # The brain no longer declares a default; it reads the chain's one copy.
        self.assertIs(civ6_brain.DEFAULT_VICTORY, civ6_play.DEFAULT_CIVVIS_VICTORY)
        self.assertEqual(civ6_brain.DEFAULT_STRATEGY, "")
        self.assertEqual(command[command.index("--victory") + 1],
                         civ6_brain.DEFAULT_VICTORY)
        self.assertNotIn("--strategy", command)
        self.assertNotIn("--with", command)


class SeatCivTest(unittest.TestCase):
    """The civ Civilization VI dealt must reach the decider, or `--strategy auto`
    answers only half the brief and reports `per_civ:false`."""

    def _run(self, *lines: str) -> Path:
        run = Path(tempfile.mkdtemp())
        (run / "events.jsonl").write_text("\n".join(lines))
        return run

    def test_the_dealt_civ_is_read_and_stripped_to_the_league_name(self) -> None:
        run = self._run(
            '{"kind":"tiles","turn":1}',
            '{"kind":"seat","civ":"CIVILIZATION_ROME","leader":"LEADER_JULIUS_CAESAR"}',
        )
        self.assertEqual(civ6_brain.seat_civ(run), "Rome")

    def test_a_unicode_line_separator_inside_a_seat_is_not_a_journal_boundary(self):
        with tempfile.TemporaryDirectory() as folder:
            run = Path(folder)
            (run / "events.jsonl").write_text(
                '{"kind":"seat","civ":"CIVILIZATION_ROME","label":"A\u2028B"}\n',
                encoding="utf-8",
            )
            self.assertEqual(civ6_brain.seat_civ(run), "Rome")

    def test_a_run_with_no_seat_event_yet_is_none_not_a_guess(self) -> None:
        """⚠ None, never a default. A wrong civ would narrow the league to a table
        that does not describe this game; no civ correctly falls back to the
        overall pick."""
        self.assertIsNone(civ6_brain.seat_civ(self._run('{"kind":"tiles","turn":1}')))

    def test_a_missing_run_directory_does_not_raise(self) -> None:
        """The decider starts lazily and this runs on the way in; an exception here
        would take the whole turn down over a naming detail."""
        self.assertIsNone(civ6_brain.seat_civ(Path("/nonexistent-run-dir")))

    def test_an_unprefixed_civ_is_passed_through(self) -> None:
        run = self._run('{"kind":"seat","civ":"Rome"}')
        self.assertEqual(civ6_brain.seat_civ(run), "Rome")


if __name__ == "__main__":
    unittest.main()


class BoardAgeTest(unittest.TestCase):
    """The brain measures its answer against the harness's receipt stamp."""

    def test_a_millisecond_stamp_gives_the_age_in_seconds(self) -> None:
        from datetime import datetime, timezone
        now = datetime(2026, 9, 1, 18, 29, 40, 500000, tzinfo=timezone.utc)
        event = {"kind": "state", "turn": 15, "utc": "2026-09-01T18:29:25.250Z"}
        self.assertAlmostEqual(civ6_brain.board_age_seconds(event, now), 15.25)

    def test_a_whole_second_stamp_is_accepted(self) -> None:
        from datetime import datetime, timezone
        now = datetime(2026, 9, 1, 18, 29, 40, tzinfo=timezone.utc)
        event = {"utc": "2026-09-01T18:29:30Z"}
        self.assertEqual(civ6_brain.board_age_seconds(event, now), 10.0)

    def test_a_missing_or_garbled_stamp_is_none_not_a_guess(self) -> None:
        self.assertIsNone(civ6_brain.board_age_seconds({"kind": "state"}))
        self.assertIsNone(civ6_brain.board_age_seconds({"utc": "yesterday"}))
        self.assertIsNone(civ6_brain.board_age_seconds({"utc": 1756751380}))


class LiveTurnClockTest(unittest.TestCase):
    """`live_turn_clock` reads the per-turn wall-clock from the receipt stamps."""

    def test_board_to_board_and_opening_wait_are_measured(self) -> None:
        import live_turn_clock
        lines = [
            {"kind": "state", "turn": 14, "frame": 0, "utc": "2026-09-01T18:27:54.000Z"},
            {"kind": "await", "turn": 14, "polls": 1, "utc": "2026-09-01T18:27:54.400Z"},
            {"kind": "orders", "turn": 14, "frame": 0, "utc": "2026-09-01T18:27:54.900Z"},
            {"kind": "turn", "turn": 14, "orders_polls": 1, "utc": "2026-09-01T18:27:55.000Z"},
            {"kind": "replan_frame", "turn": 14, "frame": 1, "utc": "2026-09-01T18:27:58.000Z"},
            {"kind": "autoclose", "turn": 14, "screen": "DiplomacyActionView",
             "utc": "2026-09-01T18:28:10.000Z"},
            {"kind": "state", "turn": 15, "frame": 0, "utc": "2026-09-01T18:29:33.000Z"},
            {"kind": "orders", "turn": 15, "frame": 0, "utc": "2026-09-01T18:29:52.500Z"},
            {"kind": "turn", "turn": 15, "orders_polls": 20, "utc": "2026-09-01T18:29:52.600Z"},
            {"kind": "state", "turn": 16, "frame": 0, "utc": "2026-09-01T18:29:53.000Z"},
            {"kind": "state", "turn": 16, "frame": 1, "utc": "2026-09-01T18:29:59.000Z"},
            {"kind": "orders", "turn": 16, "frame": 0},  # unstamped: an old-style line
        ]
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "events.jsonl"
            path.write_text("".join(json.dumps(l) + "\n" for l in lines))
            rows = live_turn_clock.turn_clock(path)
            out = io.StringIO()
            with mock.patch("sys.stdout", out):
                self.assertEqual(live_turn_clock.main([str(path), "--slowest", "1"]), 0)
        by_turn = {r["turn"]: r for r in rows}
        self.assertEqual(by_turn[14]["dur"], 99.0)
        self.assertEqual(by_turn[14]["wait"], 0.9)
        self.assertEqual((by_turn[14]["polls"], by_turn[14]["frames"], by_turn[14]["popups"]),
                         (1, 1, 1))
        self.assertEqual((by_turn[15]["dur"], by_turn[15]["wait"], by_turn[15]["polls"]),
                         (20.0, 19.5, 20))
        self.assertNotIn("dur", by_turn[16])   # last board has no successor
        self.assertNotIn("wait", by_turn[16])  # its orders line carried no stamp
        self.assertIn("turns 2", out.getvalue())
        self.assertIn("  14  18:27:54   99.0", out.getvalue())


class DeciderHardeningTest(unittest.TestCase):
    """PR 2: `--no-explain`, bounded ask timeout, control-frame protection, and `request_retire`."""

    def test_explain_false_omits_flag_from_command(self) -> None:
        decider = civ6_brain.Decider(
            Path("/tmp/civvis-orders"), Path("/tmp/run"), "domination", explain=False)
        self.assertNotIn("--explain", decider.command())

    def test_ask_times_out_and_kills_hung_decider_process(self) -> None:
        import queue

        class HungProc:
            def __init__(self) -> None:
                self.stdin = io.StringIO()
                self.stdout = io.StringIO()
                self.terminated = False
                self.killed = False

            def poll(self):
                return None

            def terminate(self):
                self.terminated = True

            def wait(self, timeout=None):
                return 0

            def kill(self):
                self.killed = True

        decider = civ6_brain.Decider(
            Path("/tmp/civvis-orders"), Path("/tmp/run"), "domination", ask_timeout_s=0.05)
        proc = HungProc()
        decider.proc = proc
        decider._lines = queue.Queue()
        decider._lines_stream = proc.stdout
        with mock.patch("sys.stdout", io.StringIO()):
            rows, note = decider.ask(1)
        self.assertEqual(rows, [])
        self.assertEqual(note, "decider timed out")
        self.assertTrue(proc.killed)
        self.assertIsNone(decider.proc)

    def test_forget_answers_from_preserves_control_frames(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            db_path = Path(tmp) / "orders.sqlite"
            conn = civ6_brain.connect(db_path)
            try:
                civ6_brain.write_turn(conn, "seat1", 5, [("unit", 1, "MOVE_TO", 2, 3)], frame=0)
                with conn:
                    conn.execute(
                        "INSERT INTO orders (run, turn, seq, kind, subject, verb, x, y, frame)"
                        " VALUES ('seat1', 5, 999999, 'retire', 0, 'operator', 0, 0, 999)"
                    )
                civ6_brain.forget_answers_from(conn, "seat1", 5)
                rows = conn.execute(
                    "SELECT frame, kind FROM orders WHERE run = 'seat1'"
                ).fetchall()
                self.assertEqual(rows, [(999, "retire")])
            finally:
                conn.close()

    def test_request_retire_does_not_create_missing_database(self) -> None:
        from civ6_control import orders as orders_mod
        with tempfile.TemporaryDirectory() as tmp:
            missing = Path(tmp) / "missing.sqlite"
            self.assertFalse(orders_mod.request_retire(missing, "run1", 1))
            self.assertFalse(missing.exists())
