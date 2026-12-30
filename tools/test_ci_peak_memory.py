#!/usr/bin/env python3
"""The gate's unit-test job says how much of its runner's memory it used.

The `/proc` here is a directory of files written by the test, shaped as the
kernel's is: `meminfo`, and a numbered directory for each process with its
`statm` (sizes in pages) and `comm` (its name).
"""

from __future__ import annotations

import contextlib
import io
import json
from pathlib import Path
import re
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import ci_peak_memory as memory  # noqa: E402

ROOT = Path(memory.__file__).resolve().parents[1]
GB = 1024 ** 3
KB_IN_GB = 1024 * 1024
PAGE = 4096


def meminfo(*, total: float = 16, available: float = 12, swap_total: float = 4,
            swap_free: float = 4) -> str:
    return (
        f"MemTotal:       {int(total * KB_IN_GB)} kB\n"
        "MemFree:          200000 kB\n"
        f"MemAvailable:   {int(available * KB_IN_GB)} kB\n"
        "Buffers:          123456 kB\n"
        f"SwapTotal:      {int(swap_total * KB_IN_GB)} kB\n"
        f"SwapFree:       {int(swap_free * KB_IN_GB)} kB\n"
        "HugePages_Total:       0\n"
    )


class Proc:
    """A `/proc` that the test fills in."""

    def __init__(self, root: Path):
        self.root = root

    def memory(self, **numbers: float) -> None:
        (self.root / "meminfo").write_text(meminfo(**numbers))

    def process(self, pid: int, name: str, gigabytes: float) -> None:
        home = self.root / str(pid)
        home.mkdir(exist_ok=True)
        (home / "statm").write_text(f"999999 {int(gigabytes * GB / PAGE)} 100 1 0 5 0\n")
        (home / "comm").write_text(name + "\n")


class WithProc(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.dir = Path(scratch.name)
        (self.dir / "proc").mkdir()
        self.proc = Proc(self.dir / "proc")
        self.file = self.dir / "peak.json"

    def take(self, state: dict, elapsed: float = 0.0) -> dict:
        return memory.take(state, self.proc.root, PAGE, elapsed)

    def reported(self) -> str:
        printed = io.StringIO()
        with contextlib.redirect_stdout(printed):
            self.assertEqual(memory.report(self.file), 0)
        return printed.getvalue()


class Readings(WithProc):
    def test_one_reading_says_what_is_in_use_and_which_process_is_largest(self):
        self.proc.memory(total=16, available=12, swap_total=4, swap_free=3)
        self.proc.process(41, "cargo", 0.25)
        self.proc.process(42, "rustc", 2.5)
        self.proc.process(43, "python3", 0.01)
        self.assertEqual(self.take({}, 7.4), {
            "total": 16 * GB, "used": 4 * GB, "used_at": 7,
            "swap_total": 4 * GB, "swap": 1 * GB,
            "largest": int(2.5 * GB), "largest_name": "rustc", "readings": 1,
        })

    def test_the_most_is_kept_and_not_the_last(self):
        state: dict = {}
        self.proc.memory(available=10)
        self.proc.process(42, "rustc", 5)
        self.take(state, 10)
        self.proc.memory(available=3, swap_free=2.5)
        self.proc.process(42, "rustc", 11.5)
        self.take(state, 300)
        self.proc.memory(available=14, swap_free=4)
        self.proc.process(42, "nextest", 0.5)
        self.take(state, 500)
        self.assertEqual(
            (state["used"], state["used_at"], state["swap"], state["largest"],
             state["largest_name"], state["readings"]),
            (13 * GB, 300, int(1.5 * GB), int(11.5 * GB), "rustc", 3),
        )

    def test_a_process_that_ended_while_it_was_read_is_passed_over(self):
        self.proc.memory()
        self.proc.process(42, "rustc", 3)
        (self.proc.root / "7").mkdir()                        # listed, then gone
        (self.proc.root / "78").mkdir()
        (self.proc.root / "78" / "statm").write_text("\n")    # read as it went
        in_order = sorted(memory.os.listdir(self.proc.root), key=lambda name: (len(name), name))
        self.assertEqual(in_order, ["7", "42", "78", "meminfo"])
        with mock.patch.object(memory.os, "listdir", return_value=in_order):
            self.assertEqual(memory.largest_process(self.proc.root, PAGE), (3 * GB, "rustc"))

    def test_only_numbered_directories_are_processes(self):
        """`/proc/self` is the watch itself a second time, and the rest of
        `/proc` is not processes at all."""
        self.proc.process(42, "rustc", 3)
        self.proc.process(43, "watch", 5)
        (self.proc.root / "43").rename(self.proc.root / "self")
        self.assertEqual(memory.largest_process(self.proc.root, PAGE), (3 * GB, "rustc"))

    def test_a_machine_with_no_proc_is_read_as_nothing(self):
        state = memory.take({}, self.dir / "absent", PAGE, 0.0)
        self.assertEqual(state, {"largest": 0, "largest_name": "", "readings": 1})

    def test_a_line_of_meminfo_that_is_not_a_size_is_left_alone(self):
        self.assertEqual(
            memory.memory_now("MemTotal: lots kB\nMemAvailable:\nSwapTotal: 8 kB\nOther: 1 kB\n"),
            {"swap_total": 8 * 1024},
        )


class Watching(WithProc):
    def test_it_keeps_what_it_read_in_the_file_after_every_reading(self):
        self.proc.memory(available=6)
        self.proc.process(42, "rustc", 9)
        kept = []

        def and_look(seconds: float) -> None:
            kept.append(json.loads(self.file.read_text())["readings"])
            self.proc.memory(available=2)

        with mock.patch.object(memory.time, "sleep", side_effect=and_look) as slept:
            self.assertEqual(memory.watch(self.file, self.proc.root, readings=3), 0)
        self.assertEqual(kept, [1, 2])
        self.assertEqual([call.args for call in slept.call_args_list],
                         [(memory.EVERY_SECONDS,)] * 2)
        state = json.loads(self.file.read_text())
        self.assertEqual((state["readings"], state["used"], state["largest_name"]),
                         (3, 14 * GB, "rustc"))
        self.assertEqual(sorted(path.name for path in self.dir.iterdir()), ["peak.json", "proc"])


class Reporting(WithProc):
    def kept(self, **state) -> None:
        full = {"total": 16 * GB, "used": 12 * GB, "used_at": 365, "swap_total": 4 * GB,
                "swap": 0, "largest": int(11.8 * GB), "largest_name": "rustc", "readings": 300}
        full.update(state)
        self.file.write_text(json.dumps(full))

    def test_it_says_the_peak_once_in_the_log_and_once_as_a_notice(self):
        self.kept()
        said = ("this job used at most 12.0 GB of its runner's 16.0 GB of memory (75%), "
                "6 min 05 s in; the largest process was rustc, at 11.8 GB; "
                "swap: 0.0 GB of 4.0 GB used")
        self.assertEqual(self.reported(), f"memory: {said}\n::notice title=Peak memory::{said}\n")

    def test_from_nine_tenths_the_notice_is_a_warning(self):
        self.kept(used=int(memory.WARN_AT * 16 * GB) - 1)
        self.assertNotIn("::warning", self.reported())
        self.kept(used=int(memory.WARN_AT * 16 * GB) + 1)
        said = self.reported()
        self.assertIn("::warning title=This build is close to its runner's memory::this job used", said)
        self.assertIn("(signal: 9, SIGKILL)", said)
        self.assertNotIn("::notice", said)

    def test_a_build_that_swapped_is_a_warning_whatever_its_share(self):
        self.kept(used=8 * GB, swap=memory.WARN_SWAP - 1)
        self.assertNotIn("::warning", self.reported())
        self.kept(used=8 * GB, swap=memory.WARN_SWAP)
        self.assertIn("::warning", self.reported())

    def test_a_runner_without_swap_or_a_named_process_says_less(self):
        self.kept(swap_total=0, largest_name="")
        self.assertEqual(
            self.reported().splitlines()[0],
            "memory: this job used at most 12.0 GB of its runner's 16.0 GB of memory (75%), 6 min 05 s in",
        )

    def test_nothing_measured_is_said_and_is_not_a_failure(self):
        for held in (None, "", "{", "[]", "{}", json.dumps({"total": 0, "used": 0}),
                     json.dumps({"total": "16", "used": 3})):
            with self.subTest(held=held):
                if held is None:
                    self.file.unlink(missing_ok=True)
                else:
                    self.file.write_text(held)
                self.assertEqual(self.reported(), "memory: not measured (peak.json holds no reading)\n")


class FromTheCommandLine(WithProc):
    def test_report_reads_the_file_it_is_given(self):
        self.file.write_text(json.dumps({"total": 16 * GB, "used": 4 * GB}))
        printed = io.StringIO()
        with contextlib.redirect_stdout(printed):
            self.assertEqual(memory.main(["report", str(self.file)]), 0)
        self.assertIn("memory: this job used at most 4.0 GB", printed.getvalue())

    def test_watch_is_given_the_file_too(self):
        with mock.patch.object(memory, "watch", return_value=0) as watched, \
                mock.patch.object(memory, "add_swap") as added:
            self.assertEqual(memory.main(["watch", str(self.file)]), 0)
        watched.assert_called_once_with(self.file)
        added.assert_called_once_with()

    def test_anything_else_is_a_usage_error(self):
        for argv in ([], ["report"], ["measure", "x"], ["watch", "a", "b"]):
            with self.subTest(argv=argv), contextlib.redirect_stderr(io.StringIO()) as said:
                self.assertEqual(memory.main(argv), 2)
                self.assertIn("usage: ci_peak_memory.py", said.getvalue())


class MoreSwap(unittest.TestCase):
    """`add_swap` with a stand-in for `sudo` and for the disk."""

    PLACE = Path("/mnt/build-swap")

    def added(self, *, free: float = 60, refuses: str = "", actions: str = "true"):
        ran = []

        def run(command, **_):
            ran.append(command)
            return mock.Mock(returncode=int(refuses in command) if refuses else 0)

        with mock.patch.dict(memory.os.environ, {"GITHUB_ACTIONS": actions}), \
                mock.patch.object(memory.shutil, "disk_usage", return_value=mock.Mock(free=free * GB)):
            return memory.add_swap(self.PLACE, run), ran

    def test_a_gate_runner_gets_eight_gigabytes_more(self):
        done, ran = self.added()
        self.assertTrue(done)
        self.assertEqual(ran, [
            ["sudo", "-n", "fallocate", "-l", str(8 * GB), str(self.PLACE)],
            ["sudo", "-n", "chmod", "600", str(self.PLACE)],
            ["sudo", "-n", "mkswap", str(self.PLACE)],
            ["sudo", "-n", "swapon", str(self.PLACE)],
        ])

    def test_somebodys_own_machine_and_a_full_disk_are_left_alone(self):
        self.assertEqual(self.added(actions=""), (False, []))
        self.assertEqual(self.added(free=15), (False, []))

    def test_a_refusal_stops_there_and_does_not_fail_the_job(self):
        done, ran = self.added(refuses="mkswap")
        self.assertFalse(done)
        self.assertEqual(len(ran), 3)
        with mock.patch.dict(memory.os.environ, {"GITHUB_ACTIONS": "true"}), \
                mock.patch.object(memory.shutil, "disk_usage", side_effect=FileNotFoundError):
            self.assertFalse(memory.add_swap(self.PLACE, self.fail))


class TheGateMeasuresItsLargestBuild(unittest.TestCase):
    """The unit-test job starts the watch before its build and reports after
    it, on the same runs, whether the build passed or not."""

    def setUp(self):
        workflow = (ROOT / ".github" / "workflows" / "tests.yml").read_text()
        job = workflow.split("\n  cargo-test:\n", 1)[1]
        job = re.split(r"\n  [a-z][a-z-]*:\n", job, maxsplit=1)[0]
        self.steps = {}
        self.order = []
        for text in re.split(r"\n      - ", job.split("\n    steps:\n", 1)[1]):
            name = re.match(r"name: (.+)", text)
            if name:
                self.order.append(name.group(1))
                self.steps[name.group(1)] = text

    def field(self, step: str, key: str) -> str:
        found = re.search(rf"\n        {key}: (.+)", self.steps[step])
        self.assertIsNotNone(found, f"{step!r} has no {key}")
        return found.group(1)

    #: A pull request's share of the tests, and all of them on `main`: one of
    #: the two builds in any run that needs Rust.
    BUILDS = {"Run the library's unit tests": "github.event_name == 'pull_request' && ",
              "Run all of the library's unit tests": "github.event_name != 'pull_request' && "}

    def test_the_watch_starts_before_the_build_and_the_report_follows_it(self):
        steps = ["Watch how much memory the build uses", *self.BUILDS, "Say how much memory the build used"]
        first = self.order.index(steps[0])
        self.assertEqual(self.order[first:first + len(steps)], steps)
        self.assertEqual([name for name in self.order if name in steps], steps)

    def test_the_watch_is_left_running_and_holds_nothing_of_the_step(self):
        self.assertEqual(
            self.field("Watch how much memory the build uses", "run"),
            'nohup python3 tools/ci_peak_memory.py watch "$RUNNER_TEMP/peak-memory.json" > /dev/null 2>&1 &',
        )

    def test_the_report_reads_the_same_file(self):
        self.assertEqual(self.field("Say how much memory the build used", "run"),
                         'python3 tools/ci_peak_memory.py report "$RUNNER_TEMP/peak-memory.json"')

    def test_both_run_exactly_when_the_build_does_and_the_report_after_a_failure_too(self):
        (builds,) = {self.field(name, "if").removeprefix(where) for name, where in self.BUILDS.items()}
        self.assertEqual({name: self.field(name, "if") for name in self.BUILDS},
                         {name: where + builds for name, where in self.BUILDS.items()})
        self.assertEqual(self.field("Watch how much memory the build uses", "if"), builds)
        self.assertEqual(self.field("Say how much memory the build used", "if"),
                         f"always() && ({builds})")


if __name__ == "__main__":
    unittest.main()
