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
        quiet = contextlib.redirect_stderr(io.StringIO())
        quiet.__enter__()
        self.addCleanup(quiet.__exit__, None, None, None)

    def table(self, code=0):
        """A table that plays until the recorder is filming, then ends with `code`."""
        return [sys.executable, "-c", "import os,sys,time\n"
                f"while not os.path.exists({str(self.root / 'filming')!r}): time.sleep(.01)\n"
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

    def test_a_game_that_cannot_be_filmed_does_not_start(self):
        started = self.root / "started"
        # --stay: a test never makes a screen on the computer it runs on.
        command = ["g1", "--films", str(self.root / "films"), "--stay", "--runs", str(self.root), "--", sys.executable, "-c",
                   f"open({str(started)!r}, 'w')", "--watch"]
        with mock.patch.multiple(film_table, recorder=lambda _: self.program, game_pid=lambda: None,
                                 wide_awake=contextlib.nullcontext):
            with mock.patch.dict(os.environ, FILM_CHECK="6"):
                self.assertEqual(film_table.main(command), 6)
            self.assertEqual(film_table.main(command[:3] + ["--room-gb", "1e9"] + command[3:]), 6)
            self.assertFalse(started.exists())
            self.assertEqual(film_table.main(command[:3] + ["--room-gb", "0"] + command[3:]), 0)
        self.assertTrue(started.exists())

    def test_the_window_may_move_only_once_a_turn_is_played_and_the_screen_goes_with_the_film(self):
        heard = self.root / "heard"
        # Stands in for film_display.m: writes what it is told and ends with its standard input or on SIGTERM.
        stand_in = [sys.executable, "-c", f"import sys\nfor line in sys.stdin: open({str(heard)!r}, 'a').write(line)"]
        run = self.root / "run"
        run.mkdir()
        screen = film_table.Screen(stand_in, self.out / "screen.log", lambda: film_table.in_play(run))
        self.addCleanup(screen.close)
        screen.look()
        (run / "events.jsonl").write_text('{"kind":"seat_watch_armed"}\n')
        screen.look()
        self.assertFalse(screen.told)
        (run / "events.jsonl").write_text('{"kind":"seat_watch_armed"}\n{"kind":"watch_seat_begin","turn":1}\n')
        film_table.play(self.table(), self.program, self.out, find=lambda: 41, pause=.01, after=0, screen=screen)
        self.assertTrue(screen.told)
        self.assertIsNotNone(screen.on.poll())

    def test_a_computer_without_the_screen_films_as_before(self):
        for command in ([str(self.root / "missing")], [sys.executable, "-c", "raise SystemExit(1)"]):
            screen = film_table.Screen(command, self.out / "screen.log")
            if screen.on is not None:
                screen.on.wait(30)
            self.assertEqual(film_table.play(self.table(3), self.program, self.out, find=lambda: 41, pause=.01, after=0, screen=screen), 3)
            self.assertIsNone(screen.on)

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

    def test_civ_draws_at_full_speed_behind_others_and_the_owners_settings_come_back(self):
        options = self.root / "AppOptions.txt"
        for owner in (None, "0", "1"):
            kept = {} if owner is None else {film_table.NAP: owner}

            def defaults(verb, bundle, key, *value):
                self.assertEqual(bundle, "com.aspyr.civ6.steam")
                found = key in kept
                if verb == "write":
                    kept[key] = {"YES": "1", "NO": "0"}[value[1]]
                elif verb == "delete":
                    kept.pop(key, None)
                return subprocess.CompletedProcess([], 0 if found or verb == "write" else 1, kept.get(key, "") + "\n", "")

            text = "[Performance]\nTickIntervalInMS 16\nInactiveTickIntervalInMS 32\nThrottleWhileInactive 0\n"
            options.write_text(text)
            with self.assertRaises(KeyboardInterrupt), film_table.wide_awake(options, defaults):
                self.assertEqual(kept, {film_table.NAP: "1"})
                self.assertEqual(options.read_text(), text.replace("InMS 32", "InMS 16"))
                raise KeyboardInterrupt
            self.assertEqual(kept, {} if owner is None else {film_table.NAP: owner})
            self.assertEqual(options.read_text(), text)

    def test_a_computer_without_civs_options_still_films(self):
        ran = []
        with film_table.wide_awake(self.root / "missing.txt", lambda *a: subprocess.CompletedProcess(a, 1, "", "")):
            ran.append(1)
        self.assertEqual(ran, [1])

    def test_a_table_with_its_cover_on_is_refused(self):
        with self.assertRaises(SystemExit):
            film_table.main(["g1", "--", "python3", "tools/civ6_hotseat.py"])


if __name__ == "__main__":
    unittest.main()
