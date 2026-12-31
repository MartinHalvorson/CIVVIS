"""A series game is filmed from its first window to its end, or it does not start."""
import contextlib
import io
import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent / "recording"))
import film_table

#: Stands in for the recorder: `--check` passes; a film lasts until SIGINT, or ends at once if `short` exists.
RECORDER = f"""#!{sys.executable}
import json, os, signal, sys, time
if "--check" in sys.argv: sys.exit(int(os.environ.get("FILM_CHECK", "0")))
opt = dict(zip(sys.argv[1::2], sys.argv[2::2]))
here = os.path.dirname(os.path.abspath(__file__))
def end(why):
    json.dump(dict(duration_seconds=60, dropped=0, stop_reason=why, pid=int(opt["--pid"])), open(opt["--sidecar"], "w"))
    sys.exit(0)
signal.signal(signal.SIGINT, lambda *_: end("SIGINT"))
open(opt["--out"], "w").write("film")
if os.path.exists(here + "/low"):
    os.remove(here + "/low"); end("low-disk")
if os.path.exists(here + "/short"):
    os.remove(here + "/short"); end("window closed")
open(here + "/filming", "w").close()
time.sleep(30)
"""


@unittest.skipUnless(sys.platform == "darwin" and shutil.which("swift"), "requires the macOS recorder SDK")
class WindowTimingTest(unittest.TestCase):
    def test_a_window_on_another_space_gets_a_frame_during_short_stalls(self):
        # Exercise the Swift decision at every phase of the 200 ms timer. Exit
        # before AppKit starts, so the test never opens or captures a window.
        program = """
import Foundation
for phase in 0..<200 {
    let ticks = stride(from: phase, to: 820, by: 200).map { Double($0) / 1000 }
    let first = ticks.first { needsWindowSample(idle: $0, onScreen: false) }
    precondition(first != nil && first! <= 0.45)
}
for visible in [false, true] {
    precondition(!needsWindowSample(idle: 0.12, onScreen: visible))
    precondition(needsWindowSample(idle: 0.75, onScreen: visible))
}
precondition(!needsWindowSample(idle: 0.74, onScreen: true))
exit(0)
"""
        source = (Path(film_table.__file__).parent / "match_recorder.swift").read_text()
        result = subprocess.run(["swift", "-swift-version", "5", "-"], input=program + source,
                                text=True, capture_output=True, timeout=90)
        self.assertEqual(result.returncode, 0, result.stderr)


class FilmTableTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.program = self.root / "recorder"
        self.program.write_text(RECORDER)
        self.program.chmod(self.program.stat().st_mode | stat.S_IXUSR)
        self.out = self.root / "films" / "table"
        # Fixture films have no storage cost. Do not depend on the test runner's disk.
        disk = mock.patch.object(film_table.shutil, "disk_usage", return_value=mock.Mock(free=100_000_000_000))
        self.space = disk.start()
        self.addCleanup(disk.stop)
        quiet = contextlib.redirect_stderr(io.StringIO())
        quiet.__enter__()
        self.addCleanup(quiet.__exit__, None, None, None)

    def table(self, code=0):
        """A table that plays until the recorder is filming, then ends with `code`."""
        return [sys.executable, "-c", "import os,sys,time\n"
                "until = time.monotonic() + 10\n"
                f"while not os.path.exists({str(self.root / 'filming')!r}):\n"
                "    if time.monotonic() > until: sys.exit(100)\n"
                "    time.sleep(.01)\n"
                f"sys.exit({code})"]

    def record(self, name):
        return json.loads((self.out / name).read_text())

    def test_the_film_ends_with_the_table_and_the_exit_code_is_the_tables(self):
        code = film_table.play(self.table(7), self.program, self.out, find=lambda: 41, pause=.01, after=0)
        self.assertEqual(code, 7)
        self.assertEqual(self.record("01.json"), dict(duration_seconds=60, dropped=0, stop_reason="SIGINT", pid=41))

    def test_a_window_that_closes_is_followed_by_the_next_one_in_a_new_file(self):
        (self.root / "short").touch()
        pids = iter([41, None, 42])
        film_table.play(self.table(), self.program, self.out, find=lambda: next(pids), pause=.01, after=0)
        self.assertEqual([self.record(f"0{n}.json")["pid"] for n in (1, 2)], [41, 42])
        self.assertEqual(self.record("01.json")["stop_reason"], "window closed")

    def test_low_disk_ends_one_file_and_no_new_file_opens_until_room_returns(self):
        (self.root / "low").touch()
        checks = []

        def space(where):
            if (self.out / "01.json").is_file() and where == self.out:
                checks.append(self.out.joinpath("02.mp4").exists())
                if len(checks) <= 3:
                    return mock.Mock(free=19_900_000_000)
                if len(checks) == 4:
                    return mock.Mock(free=20_001_000_000)
            return mock.Mock(free=50_000_000_000)

        self.space.side_effect = space
        code = film_table.play(self.table(8), self.program, self.out, find=lambda: 41, pause=.01, after=0)
        self.assertEqual(code, 8)
        self.assertEqual(checks, [False] * 5)
        self.assertEqual(self.record("01.json")["stop_reason"], "low-disk")
        self.assertEqual(self.record("02.json")["stop_reason"], "SIGINT")

    def test_an_unreadable_or_full_disk_does_not_stop_the_table(self):
        for free in (0, None):
            with self.subTest(free=free):
                def space(where):
                    if where == self.out:
                        return mock.Mock(free=100_000_000_000)
                    if free is None:
                        raise OSError("missing volume")
                    return mock.Mock(free=free)

                self.space.side_effect = space
                command = [sys.executable, "-c", "import time; time.sleep(.08); raise SystemExit(7)"]
                code = film_table.play(command, self.program, self.out, find=lambda: 41, pause=.01, after=0)
                self.assertEqual(code, 7)
                self.assertFalse(list(self.out.iterdir()))

    def test_preflight_respects_the_recorder_even_with_space_on_the_film_volume(self):
        for root, dest in [(19, 100), (100, 19)]:
            with self.subTest(root=root, dest=dest):
                self.space.side_effect = lambda path: mock.Mock(free=(dest if path == self.out else root) * 10**9)
                with self.assertRaises(film_table.CannotFilm):
                    film_table.check(self.program, self.out, room_gb=0)
        self.space.side_effect = OSError("unavailable")
        with self.assertRaises(film_table.CannotFilm):
            film_table.check(self.program, self.out)
        self.space.side_effect = None
        self.space.return_value.free = 20_500_000_000
        film_table.check(self.program, self.out, room_gb=0)

    def test_leave_the_active_desktop_alone_even_when_the_viewer_sits_still(self):
        cmd = ["g1", "--films", str(self.root / "films"), "--runs", str(self.root),
               "--", sys.executable, "-c", "pass", "--watch"]
        helper = mock.Mock()
        with mock.patch.multiple(film_table, recorder=lambda _: self.program, keep_logs=lambda *_: 0,
                                 front=helper, play=mock.DEFAULT) as methods:
            methods["play"].return_value = 7
            self.assertEqual(film_table.main(["--no-front", *cmd]), 7)
            helper.assert_not_called()
            self.assertIsNone(methods["play"].call_args.kwargs["front"])
            self.assertEqual(film_table.main(cmd), 7)
            helper.assert_called_once()
            self.assertIs(methods["play"].call_args.kwargs["front"], helper.return_value)

    def test_a_game_that_cannot_be_filmed_does_not_start(self):
        started = self.root / "started"
        # --stay does nothing now, but the series' controller still passes it.
        command = ["g1", "--films", str(self.root / "films"), "--stay", "--runs", str(self.root), "--", sys.executable, "-c",
                   f"open({str(started)!r}, 'w')", "--watch"]
        with mock.patch.multiple(film_table, recorder=lambda _: self.program, game_pid=lambda: None, front=lambda *_: None):
            with mock.patch.dict(os.environ, FILM_CHECK="6"):
                self.assertEqual(film_table.main(command), 6)
            self.assertEqual(film_table.main(command[:3] + ["--room-gb", "1e9"] + command[3:]), 6)
            self.assertFalse(started.exists())
            self.assertEqual(film_table.main(command[:3] + ["--room-gb", "0"] + command[3:]), 0)
        self.assertTrue(started.exists())

    def test_the_game_is_shown_again_only_once_a_turn_is_played_and_until_the_film_ends(self):
        run = self.root / "run"
        run.mkdir()
        # Stands in for film_front.m: it ends with its standard input or on SIGTERM.
        front = film_table.Front([sys.executable, "-c", "import sys; sys.stdin.read()"], self.out / "front.log", lambda: film_table.in_play(run))
        self.addCleanup(front.close)
        (run / "events.jsonl").write_text('{"kind":"seat_watch_armed"}\n')
        front.look()
        self.assertIsNone(front.on)
        (run / "events.jsonl").write_text('{"kind":"seat_watch_armed"}\n{"kind":"watch_seat_begin","turn":1}\n')
        film_table.play(self.table(), self.program, self.out, find=lambda: 41, pause=.01, after=0, front=front)
        self.assertIsNotNone(front.on.poll())
        self.assertFalse(front.over)

    def test_a_film_goes_on_without_that_help(self):
        for command in ([str(self.root / "missing")], [sys.executable, "-c", "raise SystemExit(1)"]):
            front = film_table.Front(command, self.out / "front.log")
            front.look()
            if front.on is not None:
                front.on.wait(30)
            self.assertEqual(film_table.play(self.table(3), self.program, self.out, find=lambda: 41, pause=.01, after=0, front=front), 3)
            self.assertTrue(front.over)

    @unittest.skipUnless(sys.platform == "darwin", "macOS only")
    def test_the_helper_builds_and_finds_no_window_of_an_unknown_app(self):
        with mock.patch.object(film_table, "HOME", self.root):
            program = film_table.front(self.root, self.root).command[0]
        said = subprocess.run([program, "--where", "no-such-app"], capture_output=True, text=True, timeout=30)
        self.assertEqual(said.stdout, "no window\n")

    def test_the_games_own_logs_of_this_table_are_kept_with_its_run(self):
        logs, run = self.root / "Logs", self.root / "run"
        logs.mkdir()
        for name, at in (("City_BuildQueue", 200), ("CombatLog", 50), ("AI_Tactical", 200)):
            (logs / f"{name}.csv").write_text(name)
            os.utime(logs / f"{name}.csv", (at, at))
        self.assertEqual(film_table.keep_logs(run, 100, logs), 0)
        run.mkdir()
        self.assertEqual(film_table.keep_logs(run, 100, logs), 1)
        self.assertEqual([p.name for p in (run / "game-logs").iterdir()], ["City_BuildQueue.csv"])

    def test_only_this_games_resolved_major_players_go_to_the_film(self):
        logs, run = self.root / "Logs", self.root / "run"
        logs.mkdir()
        run.mkdir()
        core = logs / "GameCore.log"
        line = ("[3411530.272] Player 1: Civilization - CIVILIZATION_POLAND (1147588701)  "
                "Leader - LEADER_JADWIGA (-1632488649), - Level - CIVILIZATION_LEVEL_FULL_CIV, SlotStatus - AI\n")
        core.write_text("unrelated\n" + line.replace("FULL_CIV", "CITY_STATE").replace("POLAND", "GENEVA")
                        + line.replace("LEADER_JADWIGA", "(null)") + line + line)
        os.utime(core, (99, 99))
        self.assertEqual(film_table.keep_logs(run, 100, logs), 0)
        os.utime(core, (101, 101))
        self.assertEqual(film_table.keep_logs(run, 100, logs), 1)
        saved = (run / "game-logs" / "StartingPlayers.json").read_text()
        self.assertEqual(json.loads(saved), [[1, "LEADER_JADWIGA", "CIVILIZATION_POLAND"]])

    def test_a_table_with_its_cover_on_is_refused(self):
        with self.assertRaises(SystemExit):
            film_table.main(["g1", "--", "python3", "tools/civ6_hotseat.py"])


if __name__ == "__main__":
    unittest.main()
