#!/usr/bin/env python3
"""Long compiles on one computer take turns, and nothing can hold them up for good."""

from __future__ import annotations

import importlib.util
import os
import signal
import subprocess
import sys
import tempfile
import time
import unittest
import unittest.mock
from pathlib import Path

WRAPPER = Path(__file__).resolve().parent / "ops" / "civvis-build-turn.py"
spec = importlib.util.spec_from_file_location("civvis_build_turn", WRAPPER)
turn = importlib.util.module_from_spec(spec)
spec.loader.exec_module(turn)

LONG = ["--crate-name", "civvis", "--edition=2021", "src/lib.rs", "--emit=dep-info,metadata,link"]
# Stands in for rustc: notes when it starts and ends, and runs until its file "go" is there.
COMPILER = """#!/bin/sh
echo "start $NAME" >> "$LOG"
while [ ! -e "$GO" ]; do sleep 0.02; done
echo "end $NAME" >> "$LOG"
"""


class TakingTurns(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = Path(holder.name)
        self.log = self.root / "log"
        self.log.touch()
        self.compiler = self.root / "rustc"
        self.compiler.write_text(COMPILER)
        self.compiler.chmod(0o755)
        self.running: list[subprocess.Popen] = []
        self.addCleanup(self.stop_all)

    def stop_all(self):
        for child in self.running:
            if child.poll() is None:
                child.kill()
            child.wait(10)

    def build(self, name: str, args: list[str] | None = None, **env: str) -> subprocess.Popen:
        clean = {key: value for key, value in os.environ.items() if key not in ("CI", "CIVVIS_BUILD_TURNS")}
        # The wrapper is loaded with a short poll, so that a test is not mostly sleep.
        start = ("import importlib.util, sys; "
                 f"spec = importlib.util.spec_from_file_location('t', {str(WRAPPER)!r}); "
                 "t = importlib.util.module_from_spec(spec); spec.loader.exec_module(t); "
                 "t.POLL = 0.03; sys.exit(t.main(sys.argv[1:]))")
        child = subprocess.Popen(
            [sys.executable, "-c", start, str(self.compiler), *(LONG if args is None else args)],
            env={**clean, "CIVVIS_BUILD_QUEUE": str(self.root / "queue"), "CIVVIS_RUNS_DIR": str(self.root / "runs"),
                 "LOG": str(self.log), "NAME": name, "GO": str(self.root / f"go-{name}"), **env})
        self.running.append(child)
        return child

    def lines(self) -> list[str]:
        return self.log.read_text().splitlines()

    def until(self, what, why: str):
        deadline = time.monotonic() + 30
        while not what():
            self.assertLess(time.monotonic(), deadline, f"{why}: {self.lines()}")
            time.sleep(0.01)

    def until_started(self, *names: str):
        self.until(lambda: all(f"start {name}" in self.lines() for name in names), f"{names} did not start")

    def until_queued(self, count: int):
        queue = self.root / "queue"
        self.until(lambda: len(list(queue.glob("ticket-*"))) >= count, f"{count} are not queued")

    def finish(self, name: str):
        (self.root / f"go-{name}").touch()

    def stays_out(self, name: str):
        time.sleep(0.3)
        self.assertNotIn(f"start {name}", self.lines())

    def queue_up(self, *names: str):
        for place, name in enumerate(names, 1):
            self.build(name)
            self.until_queued(place)

    def test_two_at_a_time_and_the_oldest_first(self):
        self.queue_up("a", "b", "c", "d")
        self.until_started("a", "b")
        self.stays_out("c")
        self.finish("b")
        self.until_started("c")
        self.stays_out("d")
        for name in "acd":
            self.finish(name)
        self.assertEqual([child.wait(30) for child in self.running], [0, 0, 0, 0])

    def test_a_killed_build_gives_up_its_turn(self):
        self.queue_up("a", "b", "c", "d")
        self.until_started("a", "b")
        self.running[0].send_signal(signal.SIGKILL)
        self.until_started("c")
        self.stays_out("d")

    def test_a_build_killed_while_it_waits_leaves_the_line(self):
        self.queue_up("a", "b", "c", "d")
        self.until_started("a", "b")
        self.running[2].send_signal(signal.SIGKILL)
        self.finish("a")
        self.until_started("d")
        self.assertNotIn("start c", self.lines())

    def played(self, folder: str, age: float):
        log = self.root / "runs" / folder / "events.jsonl"
        log.parent.mkdir(parents=True)
        log.touch()
        os.utime(log, (time.time() - age, time.time() - age))

    def test_one_at_a_time_while_a_game_is_played(self):
        self.played("control/civvis-1", age=0)
        self.queue_up("a", "b")
        self.until_started("a")
        self.stays_out("b")
        self.finish("a")
        self.until_started("b")

    def test_which_games_count_as_played(self):
        now = time.time()
        self.assertFalse(turn.game_is_played(self.root / "runs", now), "no runs at all")
        self.played("control/old", age=3600)
        self.assertFalse(turn.game_is_played(self.root / "runs", now), "Civ is open and nothing moves")
        self.played("hotseat/single-1/seat2", age=5)
        self.assertTrue(turn.game_is_played(self.root / "runs", now), "one log per seat")

    def test_other_compiles_do_not_wait(self):
        self.queue_up("a", "b")
        self.until_started("a", "b")
        others = {"dependency": ["--crate-name", "serde", "--emit=dep-info,metadata,link"],
                  "check": ["--crate-name", "civvis", "--emit=dep-info,metadata"], "question": ["-vV"]}
        for name, args in others.items():
            self.build(name, args)
        self.build("ci", CI="true")
        self.build("off", CIVVIS_BUILD_TURNS="0")
        self.until_started(*others, "ci", "off")

    def test_a_queue_that_cannot_be_made_does_not_stop_a_build(self):
        (self.root / "file").touch()
        self.build("a", CIVVIS_BUILD_QUEUE=str(self.root / "file" / "queue"))
        self.until_started("a")

    def test_the_wait_has_an_end(self):
        queue = self.root / "queue"
        ahead = [turn.take_ticket(queue)[0] for _ in range(1)]
        self.addCleanup(lambda: [os.close(held) for held in ahead])
        with unittest.mock.patch.multiple(turn, LONGEST_WAIT=0.2, POLL=0.02), \
                unittest.mock.patch.dict(os.environ, {"CIVVIS_BUILD_TURNS": "1"}):
            begun = time.monotonic()
            os.close(turn.wait_for_turn(queue))
        self.assertGreaterEqual(time.monotonic() - begun, 0.2)

    def test_a_long_compile_steps_back_and_others_do_not(self):
        self.compiler.write_text('#!/bin/sh\nps -o nice= -p $$ > "$LOG"\n')
        here = os.getpriority(os.PRIO_PROCESS, 0)
        for args, expected in ((LONG, max(here, turn.NICE)), (["-vV"], here)):
            self.assertEqual(self.build("a", args).wait(30), 0)
            self.assertEqual(int(self.log.read_text()), expected)

    def test_a_build_at_the_lowest_priority_still_runs(self):
        # What zsh gives a job in the background of a shell at nice 15.
        self.finish("a")
        lowest = "import os, sys; os.setpriority(os.PRIO_PROCESS, 0, 20); os.execv(sys.argv[1], sys.argv[1:])"
        done = subprocess.run([sys.executable, "-c", lowest, str(WRAPPER), str(self.compiler), *LONG],
                              env={**{key: value for key, value in os.environ.items() if key != "CI"},
                                   "CIVVIS_BUILD_QUEUE": str(self.root / "queue"), "LOG": str(self.log),
                                   "NAME": "a", "GO": str(self.root / "go-a")}, capture_output=True, text=True)
        self.assertEqual((done.returncode, done.stderr), (0, ""))
        self.assertEqual(self.lines(), ["start a", "end a"])

    def test_install_copies_itself_and_changes_no_setting(self):
        said = subprocess.run([sys.executable, str(WRAPPER), "install"], env={**os.environ, "HOME": str(self.root)},
                              capture_output=True, text=True, check=True).stdout
        copy = self.root / "bin" / "civvis-build-turn.py"
        self.assertEqual(copy.read_bytes(), WRAPPER.read_bytes())
        self.assertTrue(os.access(copy, os.X_OK))
        self.assertIn(f'rustc-wrapper = "{copy}"', said)
        self.assertFalse((self.root / ".cargo").exists())
        self.assertEqual([path.name for path in copy.parent.iterdir()], [copy.name])

    def test_the_compiler_gets_its_own_words_and_its_own_exit_code(self):
        self.compiler.write_text('#!/bin/sh\nprintf "%s|" "$@" > "$LOG"\nexit 7\n')
        self.assertEqual(self.build("a").wait(30), 7)
        self.assertEqual(self.log.read_text(), "|".join(LONG) + "|")


if __name__ == "__main__":
    unittest.main()
