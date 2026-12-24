"""A Hot Seat run opens its logs before the game starts, and must hear the game
wherever it writes them (`watch.LogFollower`)."""

from __future__ import annotations

import json
import os
from pathlib import Path
import sys
import tempfile
import time
import unittest
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE / "civ6_control"))

import civ6_hotseat as hotseat  # noqa: E402
import civvis_play_app as app  # noqa: E402
import watch  # noqa: E402

BLOCK = ("[1.0] Stage: Configure Content\n[1.1] Game Mode: HOTSEAT\n"
         "[1.2] Applying Component - CivvisControlAgentUI (AddUserInterfaces)\n"
         "[1.3] Stage: Initializing a new game\n")


def record(run: str, turn: int) -> str:
    return watch.PREFIX + json.dumps({"kind": "hotseat_turn", "run": run, "turn": turn}) + "\n"


class TheGameWritesSomewhereElse(unittest.TestCase):
    """Two folders; the run starts on the one the game does not use."""

    def setUp(self):
        held = tempfile.TemporaryDirectory()
        self.addCleanup(held.cleanup)
        self.base = Path(held.name)
        self.guess, self.real = self.base / "guess", self.base / "real"
        self.guess.mkdir()
        self.real.mkdir()
        self.logs, self.now = self.guess, 0.0
        for module in (watch.env, hotseat.env):
            patch = mock.patch.object(module, "logs_dir", lambda: self.logs)
            patch.start()
            self.addCleanup(patch.stop)

    def follower(self, reader):
        reader.follower = watch.LogFollower(reader.path, clock=lambda: self.now)

    def demux(self, **more):
        demux = watch.HotseatLogDemux({"hs": self.base / "run"}, **more)
        self.addCleanup(demux.close)
        if demux.follower is not None:
            self.follower(demux)
        return demux

    def test_the_events_are_read_where_they_are_written(self):
        moves = []
        demux = self.demux(on_move=lambda before, now: moves.append((before, now)))
        self.assertEqual(demux.pump(), 0)
        # An earlier game's record is in the file too, and is not this run's.
        (self.real / "Automation.log").write_text(record("old", 9) + record("hs", 1))
        self.logs = self.real
        self.assertEqual(demux.pump(), 0, "asked again only every EVERY_S")
        self.now += watch.LogFollower.EVERY_S
        self.assertEqual(demux.pump(), 1)
        self.assertEqual(moves, [(self.guess / "Automation.log", self.real / "Automation.log")])
        events = (self.base / "run" / "events.jsonl").read_text().splitlines()
        self.assertEqual([json.loads(line)["turn"] for line in events], [1])

    def test_a_log_that_was_heard_is_kept(self):
        demux = self.demux()
        (self.guess / "Automation.log").write_text(record("other", 1))
        self.assertEqual(demux.pump(), 0)
        self.assertIsNotNone(demux.follower, "another run's record is not this game heard")
        with (self.guess / "Automation.log").open("a") as handle:
            handle.write(record("hs", 1))
        self.assertEqual(demux.pump(), 1)
        self.assertIsNone(demux.follower)
        self.logs, self.now = self.real, 100.0
        (self.real / "Automation.log").write_text(record("hs", 2))
        self.assertEqual(demux.pump(), 0)

    def test_a_callers_own_path_stays_put(self):
        self.assertIsNone(self.demux(log_path=self.base / "named.log").follower)
        self.assertIsNone(hotseat.ModdingLog(self.base / "named.log").follower)

    def test_the_modding_log_is_followed_and_only_this_start_is_news(self):
        for written, expected in (("before this run", []), ("by this start", ["HOTSEAT"])):
            with self.subTest(written):
                self.logs, self.now = self.guess, 0.0
                reader = hotseat.ModdingLog(clock=lambda: self.now)
                self.follower(reader)
                log = self.real / "Modding.log"
                log.write_text(BLOCK)
                stamp = time.time() + (5 if expected else -3600)
                os.utime(log, (stamp, stamp))
                self.logs, self.now = self.real, 10.0
                blocks = reader.poll()
                self.assertEqual([block["mode"] for block in blocks], expected)
                self.assertTrue(all(block["civvis"] for block in blocks))


class TheWindowSaysSo(unittest.TestCase):
    """A game that never finishes loading, as this window sees it."""

    def view(self, age: float, platform: str):
        here = Path(__file__).resolve().parent
        snapshot = app.Snapshot(install=here, civ_running=True, mod_installed=True,
                                harness_installed=True, menu_ready=False)
        want = app.Want(playing=True, started=True, launched_at=0.0, now=age)
        with mock.patch.object(app.sys, "platform", platform):
            return app.derive(snapshot, want)

    def test_a_late_game_on_windows_says_what_to_do(self):
        for platform, word in (("win32", "cannot hear it"), ("darwin", "Open Anyway")):
            with self.subTest(platform):
                early = self.view(app.LOAD_LATE_S - 1, platform)
                late = self.view(app.LOAD_LATE_S + 1, platform)
                self.assertEqual((early.phase, late.phase), ("loading", "loading"))
                self.assertIn("a minute or two", early.body)
                self.assertIn(word, late.body)
                self.assertEqual(late.tone, "warn")


if __name__ == "__main__":
    unittest.main()
