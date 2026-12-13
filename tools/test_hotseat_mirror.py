#!/usr/bin/env python3
"""`hotseat_mirror.py` serves a person's own board and no other, on a port and
files of its own, and stops by process id."""

from __future__ import annotations

import contextlib
import io
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))

import hotseat_mirror  # noqa: E402
from civ6_control import install  # noqa: E402

TAG = "hs-mirror"


def game(root: Path, seat_records: dict[str, dict | None]) -> Path:
    """A run folder with the named board folders; a record is the `seat` line
    a folder's events hold (None: no events yet)."""
    run_dir = root / TAG
    for name, record in seat_records.items():
        folder = run_dir / name
        folder.mkdir(parents=True)
        if record is not None:
            lines = [{"kind": "tiles", "run": name, "turn": 1, "plots": []}, dict(record, kind="seat", run=name)]
            (folder / "events.jsonl").write_text("".join(json.dumps(line) + "\n" for line in lines))
    return run_dir


class BoardTest(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.own = install.hotseat_person_tag(TAG, 0)
        self.civvis = install.hotseat_seat_tag(TAG, 1)

    def test_only_the_persons_board_is_one(self) -> None:
        run_dir = game(self.root, {self.own: {"person_board": True}, self.civvis: {"local_player": 1},
                                   "mirror-own0": None, f"{TAG}-own": None, f"x{TAG}-own0": None})
        self.assertEqual([path.name for path in hotseat_mirror.boards(run_dir)], [self.own])
        self.assertEqual(hotseat_mirror.board(run_dir), (run_dir / self.own, None))
        self.assertEqual(hotseat_mirror.person_seat(run_dir / self.own, TAG), 0)
        for name in (self.civvis, "mirror-own0", f"{TAG}-own", f"{TAG}-own0x", f"{TAG}-p0"):
            with self.subTest(name):
                self.assertIsNone(hotseat_mirror.person_seat(run_dir / name, TAG))

    def test_a_civvis_seats_board_is_refused_however_it_is_asked_for(self) -> None:
        run_dir = game(self.root, {self.civvis: {"local_player": 1}})
        folder, why = hotseat_mirror.board(run_dir)
        self.assertIsNone(folder)
        self.assertIn("--person-board", why)
        self.assertIn("other player's map", hotseat_mirror.refusal(run_dir / self.civvis, TAG))
        # A seat's events under a person's name: what wrote it decides.
        (run_dir / self.civvis).rename(run_dir / self.own)
        folder, why = hotseat_mirror.board(run_dir)
        self.assertIsNone(folder)
        self.assertIn("not written by the person's board", why)
        with contextlib.redirect_stdout(io.StringIO()) as said, \
                patch.object(hotseat_mirror.subprocess, "Popen") as popen:
            self.assertEqual(hotseat_mirror.start(run_dir, None, 8611, False, 0), 2)
        popen.assert_not_called()
        self.assertIn("not shown", said.getvalue())

    def test_a_board_with_nothing_written_yet_may_be_waited_for(self) -> None:
        run_dir = game(self.root, {self.own: None})
        self.assertEqual(hotseat_mirror.board(run_dir), (run_dir / self.own, None))
        self.assertEqual(hotseat_mirror.board(run_dir, 3)[0], None)

    def test_the_run_is_the_game_being_played_or_the_newest_with_a_board(self) -> None:
        run_dir = game(self.root, {self.own: {"person_board": True}})
        (self.root / "older").mkdir()
        self.assertEqual(hotseat_mirror.find_run(None, self.root), run_dir)
        self.assertEqual(hotseat_mirror.find_run(TAG, self.root), run_dir)
        self.assertEqual(hotseat_mirror.find_run(str(run_dir), self.root), run_dir)
        self.assertIsNone(hotseat_mirror.find_run("no-such-run", self.root))
        (self.root / "current.json").write_text(json.dumps({"tag": TAG, "run_dir": str(run_dir), "pid": 1}))
        self.assertEqual(hotseat_mirror.find_run(None, self.root), run_dir)


class FollowerTest(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.run_dir = game(self.root, {install.hotseat_person_tag(TAG, 0): {"person_board": True},
                                        install.hotseat_seat_tag(TAG, 1): {"local_player": 1}})
        self.folder = self.run_dir / install.hotseat_person_tag(TAG, 0)

    def test_the_follower_is_given_one_run_and_nothing_of_the_ladders(self) -> None:
        env = hotseat_mirror.follower_env(self.folder, 8611, environ={"HOME": "/h", "CIVVIS_RUNS": "/ladder"})
        home = self.run_dir / "mirror-own0"
        self.assertEqual(hotseat_mirror.mirror_dir(self.folder), home)
        runs = Path(env["CIVVIS_RUNS"])
        self.assertEqual(runs, home / "runs")
        # One entry: the person's board. Never a CIVVIS seat's.
        self.assertEqual([path.name for path in runs.iterdir()], [self.folder.name])
        self.assertEqual((runs / self.folder.name).resolve(), self.folder.resolve())
        self.assertEqual(env["CIVVIS_MIRROR_PORT"], "8611")
        self.assertNotEqual(hotseat_mirror.PORT, 8610)       # the ladder mirror's
        for key in ("CIVVIS_OPERATOR_HALT_FILE", "CIVVIS_FOLLOW_LOG", "CIVVIS_FOLLOW_STATUS",
                    "CIVVIS_FOLLOW_STAGE", "CIVVIS_MIRROR_BROWSER_INTENT_FILE"):
            self.assertEqual(Path(env[key]).parent, home, key)
        # Its own halt, not yet written; and no leave to manage windows.
        self.assertFalse(Path(env["CIVVIS_OPERATOR_HALT_FILE"]).exists())
        self.assertFalse(Path(env["CIVVIS_MIRROR_BROWSER_INTENT_FILE"]).exists())
        # Asked again (another board followed before): still the one entry.
        (runs / "left-over").symlink_to(self.run_dir / install.hotseat_seat_tag(TAG, 1))
        hotseat_mirror.follower_env(self.folder, 8611, environ={})
        self.assertEqual([path.name for path in runs.iterdir()], [self.folder.name])

    def test_the_game_is_over_when_its_harness_is_gone(self) -> None:
        current = self.root / "current.json"
        self.assertTrue(hotseat_mirror.game_over(self.run_dir, self.root))        # no record
        current.write_text(json.dumps({"tag": TAG, "pid": os.getpid()}))
        self.assertFalse(hotseat_mirror.game_over(self.run_dir, self.root))
        current.write_text(json.dumps({"tag": "another-game", "pid": os.getpid()}))
        self.assertTrue(hotseat_mirror.game_over(self.run_dir, self.root))
        with patch.object(hotseat_mirror, "alive", return_value=False):
            current.write_text(json.dumps({"tag": TAG, "pid": 424242}))
            self.assertTrue(hotseat_mirror.game_over(self.run_dir, self.root))
        current.write_text("{")
        self.assertTrue(hotseat_mirror.game_over(self.run_dir, self.root))

    def test_a_second_follower_is_not_started_beside_another(self) -> None:
        with contextlib.redirect_stdout(io.StringIO()) as said, \
                patch.object(hotseat_mirror, "other_followers", return_value=[777]), \
                patch.object(hotseat_mirror.subprocess, "Popen") as popen:
            self.assertEqual(hotseat_mirror.start(self.run_dir, None, 8611, False, 0), 3)
        popen.assert_not_called()
        self.assertIn("777", said.getvalue())

    def test_stop_ends_what_it_started_by_id_and_nothing_else(self) -> None:
        home = hotseat_mirror.mirror_dir(self.folder)
        home.mkdir()
        (home / "keeper.pid").write_text("500")
        killed: list[int] = []
        living = {500, 501, 502}

        def kill(pid: int, sig: int) -> None:
            if sig:
                killed.append(pid)
                living.discard(pid)

        with contextlib.redirect_stdout(io.StringIO()), \
                patch.object(hotseat_mirror, "alive", side_effect=lambda pid: pid in living), \
                patch.object(hotseat_mirror, "command_of",
                             return_value="python3 tools/hotseat_mirror.py keep run"), \
                patch.object(hotseat_mirror, "children",
                             side_effect=lambda pid: {500: [501], 501: [502]}.get(pid, [])), \
                patch.object(hotseat_mirror.os, "kill", side_effect=kill), \
                patch.object(hotseat_mirror.time, "sleep"), \
                patch.object(hotseat_mirror.time, "monotonic", side_effect=iter(range(0, 10_000, 20))), \
                patch.object(hotseat_mirror.subprocess, "run") as run:
            self.assertEqual(hotseat_mirror.stop(self.run_dir, None), 0)
        # Asked to leave first (its own halt), then the keeper, its follower
        # and the follower's server, each by id: no pattern, no other process.
        self.assertTrue((home / "halt").exists())
        self.assertEqual(killed, [500, 501, 502])
        run.assert_not_called()

    def test_stop_leaves_a_pid_that_is_not_a_keeper_alone(self) -> None:
        home = hotseat_mirror.mirror_dir(self.folder)
        home.mkdir()
        (home / "keeper.pid").write_text(str(os.getpid()))
        with contextlib.redirect_stdout(io.StringIO()) as said, \
                patch.object(hotseat_mirror, "command_of", return_value="vim notes.txt"), \
                patch.object(hotseat_mirror.os, "kill") as kill:
            self.assertEqual(hotseat_mirror.stop(self.run_dir, None), 0)
        self.assertFalse(any(call.args[1] for call in kill.call_args_list))
        self.assertIn("left alone", said.getvalue())
        self.assertFalse((home / "halt").exists())


if __name__ == "__main__":
    unittest.main()
