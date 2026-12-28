#!/usr/bin/env python3
"""Run the tooling suite on every core, one test file to a process.

    python3 tools/run_tool_tests.py                      # what CI runs
    python3 tools/run_tool_tests.py test_genes.py 'test_ci_*.py'
    python3 tools/run_tool_tests.py --jobs 2
    python3 tools/run_tool_tests.py --list

`repository-ratchets`, a job of the gate, runs this once for each commit of a
pull request and each merge. It runs the tests
`python3 -m unittest discover -s tools -p 'test_*.py'` runs, and it finds them
the way that command does: every `test_*.py` in `tools/` and in the packages
below it. Each file name is then handed to that same command by itself
(`-p test_genes.py`), so a module is imported under the name discovery gives
it, with `tools/` on the path, as before. The only difference is that the
files no longer wait for one another.

That difference is the point. The suite was 647 tests and seventeen seconds
when the step was written; on 2026-12-13 it was 6,466 tests and 3.8 of its
job's 4.5 minutes, on a runner with four cores of which it used one.

Two files that share something they should not (a fixed path, a port, a
clock) can fail side by side and pass apart. So a file that fails is run
again with nothing beside it, and that second verdict is the one that counts:
red twice is a failure, red then green is reported as a warning that names
the file and does not fail the run. A file that passes is never run twice.
With --strict the first failure stands and an entirely empty suite fails.
A strict suite that used to run in one process can opt into --batch-size
to share imports across short files. The gate keeps its per-file isolation.

A passing file's output is not printed, with one exception: a line that is a
warning or a notice to the workflow (`::warning ...::`, `::notice ...::`).
A test that lets a pull request through a fault that is on `main` says so
that way (`test_third_party_notices.py`), and a pass that swallowed the line
would leave nobody told.
"""

from __future__ import annotations

import argparse
import fnmatch
import os
import re
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Iterable, Sequence

REPO = Path(__file__).resolve().parent.parent
TOOLS = REPO / "tools"

#: What discovery collects. `tools/test_ci_wiring.py` reads this to decide
#: which suites count as wired into CI.
PATTERN = "test_*.py"

#: Start long files while other workers still have work. In 16 hosted runs
#: on 2026-12-26 the ranker was among the two slowest every time, yet it
#: started 306th of 315. Refresh from the individual file timings printed
#: by run_all. The recorder suite no longer needs a head start now that its
#: pipe closes promptly. The web asset tests would otherwise start 313th.
START_FIRST = (
    "test_train_decision_ranker.py",
    "test_mutate.py",
    "test_harness_share.py",
    "test_civvis_collab.py",
    "test_wasm_gene_prune.py",
    "test_silent_genes.py",
    "test_live_status.py",
    "test_hotseat_release_gate.py",
    "test_web_assets.py",
)

#: unittest's exit status when a run collected nothing (Python 3.12 and later).
NO_TESTS_RAN = 5


#: On a computer that is not a hosted runner: what one job may take of it
#: (`heavy.sh` on the fleet's Macs gives no job more).
SHARED_AT_MOST = 6


def files_at_a_time(cores: int | None, hosted: bool = True) -> int:
    """How many test files to run side by side on `cores` cores: three to
    every two on a hosted runner, and at most `SHARED_AT_MOST` on a computer
    that is doing something else too.

    ★ ONE FILE TO A CORE LEFT MORE THAN A CORE IDLE. Some of the longest files
    wait on child processes and timers. Four files at a time on four cores
    used 2.6 to 2.7 of them. Measured on 2026-12-13 on each of three hosted
    runners (#7449), in seconds for the whole suite:

        at a time     runner A   runner B   runner C
             4          56.5       70.1       74.0
             6          49.2       67.3       71.3
             8          50.8       72.5       65.9
            12          56.6       72.0       73.6
            16          59.7       75.0       73.8

    Six is faster on all three and eight on two. By twelve the gain is gone,
    and at sixteen `test_spectator_supervisor.py` failed beside the others on
    every runner. It passes by itself, so those runs stayed green and paid
    for the file twice. No file failed that way at six or at eight.

    ★ A FLEET MAC HAS THE LIVE GAME AND THE SELF-PLAY BATCH ON IT. There the
    same rule was 27 files on 18 cores. During two such runs on 2026-12-24 the
    load read 40 and 36, and rival turns of the live game hang above about 16.
    Six at a time took 187 s where the 27 took 139 and 104. `--jobs` is for
    whoever has the computer to themselves.
    """
    cores = max(1, cores or 1)
    files = cores + cores // 2
    return files if hosted else min(files, SHARED_AT_MOST)


def on_a_hosted_runner() -> bool:
    return os.environ.get("GITHUB_ACTIONS") == "true"

RAN = re.compile(r"^Ran (\d+) tests? in ", re.MULTILINE)
SKIPPED = re.compile(r"^(?:OK|FAILED) \(.*?\bskipped=(\d+)", re.MULTILINE)


@dataclass
class Result:
    name: str
    returncode: int
    tests: int
    skipped: int
    seconds: float
    output: str
    files: int = 1

    @property
    def passed(self) -> bool:
        return self.returncode == 0 or (
            self.returncode == NO_TESTS_RAN and self.tests == 0)


def test_files(tools: Path = TOOLS, pattern: str = PATTERN) -> list[str]:
    """The file names discovery would load from `tools`, each once.

    Discovery takes every matching file in the start directory and descends
    only into packages (directories with an `__init__.py`). A name found in
    two packages is one entry: `discover -p <name>` loads both.
    """
    names: set[str] = set()

    def walk(directory: Path) -> None:
        for entry in sorted(directory.iterdir()):
            if entry.is_file() and fnmatch.fnmatch(entry.name, pattern):
                names.add(entry.name)
            elif entry.is_dir() and (entry / "__init__.py").is_file():
                walk(entry)

    walk(tools)
    return sorted(names)


def start_order(names: Iterable[str]) -> list[str]:
    """`names`, with the known slow files at the front."""
    names = list(names)
    present = set(names)
    first = [name for name in START_FIRST if name in present]
    scheduled = set(first)
    return first + [name for name in names if name not in scheduled]


def batches(names: Sequence[str], size: int) -> list[list[str]]:
    """Keep the four long Workshop files busy while the rest share imports."""
    if size == 1:
        return [[name] for name in names]
    long = ("test_workshop_planner.py", "test_workshop_archive.py",
            "test_workshop_worker_ci.py", "test_workshop_parity.py")
    short = [name for name in names if name not in long]
    return ([[name] for name in long if name in names] +
            [short[i:i + size] for i in range(0, len(short), size)])


# Keep unittest's import names, including a file found in two packages.
# The parent passes each pattern as a separate argument, just as for -p.
BATCH_DISCOVERY = """
import sys, unittest
suite = unittest.TestSuite(unittest.TestLoader().discover(sys.argv[1], pattern=name)
                           for name in sys.argv[2:])
result = unittest.TextTestRunner().run(suite)
sys.exit(0 if result.wasSuccessful() else 1)
"""


def run_one(name: str, *others: str, tools: Path = TOOLS, timeout: float = 480.0) -> Result:
    """Run a file or batch in one child, with one verdict and one timeout."""
    if others:
        command = [sys.executable, "-c", BATCH_DISCOVERY, tools.name, name, *others]
        name = ", ".join((name, *others))
    else:
        command = [sys.executable, "-m", "unittest", "discover",
                   "-s", tools.name, "-p", name]
    started = time.monotonic()
    try:
        finished = subprocess.run(
            command, cwd=tools.parent, text=True, errors="replace",
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=timeout)
        returncode, output = finished.returncode, finished.stdout
    except subprocess.TimeoutExpired as expired:
        output = expired.stdout or ""
        if isinstance(output, bytes):
            output = output.decode(errors="replace")
        returncode = 124
        output += f"\n{name}: no verdict after {timeout:.0f} s; stopped\n"
    ran = RAN.findall(output)
    skipped = SKIPPED.findall(output)
    return Result(
        name=name,
        returncode=returncode,
        tests=int(ran[-1]) if ran else 0,
        skipped=int(skipped[-1]) if skipped else 0,
        seconds=time.monotonic() - started,
        output=output,
        files=1 + len(others),
    )


def run_all(
    names: Sequence[str],
    *,
    jobs: int,
    retry: bool = True,
    batch_size: int = 1,
    run: Callable[..., Result] = run_one,
    say: Callable[[str], None] = print,
) -> tuple[list[Result], list[str]]:
    """Run `names` side by side and optionally retry each failure alone.

    Return results in submission order. Only separate processes can retry
    a single failed file in isolation.
    """
    if batch_size < 1 or (retry and batch_size != 1):
        raise ValueError("batching requires a positive size and no retries")
    with ThreadPoolExecutor(max_workers=max(1, jobs)) as pool:
        pending = [pool.submit(run, *group) for group in batches(names, batch_size)]
        for future in as_completed(pending):
            result = future.result()
            say(f"{'ok  ' if result.passed else 'FAIL'} {result.seconds:6.1f} s "
                f"{result.tests:5d}  {result.name}")

    results = [future.result() for future in pending]
    only_alone: list[str] = []
    for index, result in enumerate(results):
        if not retry or result.passed:
            continue
        name = result.name
        say(f"running {name} again, by itself")
        again = run(name)
        if again.passed:
            only_alone.append(name)
            # Keep the first run's time for the report: it is the one that
            # shared the machine, like every other file's.
            again.seconds += result.seconds
        results[index] = again
    return results, only_alone


def workflow_messages(output: str) -> list[str]:
    """The lines of a file's output that speak to the workflow: a warning or
    a notice, each given once, in the order they were printed."""
    seen: list[str] = []
    for line in output.splitlines():
        if line.startswith(("::warning", "::notice")) and line not in seen:
            seen.append(line)
    return seen


def report(results: Sequence[Result], only_alone: Sequence[str], *,
           wall: float, jobs: int, say: Callable[[str], None] = print) -> bool:
    """Print the verdict; True when every file passed."""
    failed = [result for result in results if not result.passed]
    for result in failed:
        say("")
        say(f"===== {result.name} failed (exit {result.returncode}) =====")
        say(result.output.rstrip())
    in_actions = bool(os.environ.get("GITHUB_ACTIONS"))
    for result in results:
        if result.passed:
            for line in workflow_messages(result.output):
                say(line)
    for name in only_alone:
        note = (f"{name} failed beside the other test files and passed by "
                "itself: it shares something with another file (a path, a "
                "port, a clock). Not counted as a failure.")
        say(f"::warning::{note}" if in_actions else f"warning: {note}")
    empty = [result.name for result in results
             if result.passed and result.tests == 0]
    if empty:
        say("no tests in: " + ", ".join(empty))

    tests = sum(result.tests for result in results)
    skipped = sum(result.skipped for result in results)
    one_at_a_time = sum(result.seconds for result in results)
    say("")
    say("slowest: " + "; ".join(
        f"{result.seconds:.1f} s {result.name}"
        for result in sorted(results, key=lambda r: -r.seconds)[:10]))
    files = sum(result.files for result in results)
    say(f"Ran {tests} tests ({skipped} skipped) from {files} files in "
        f"{wall:.1f} s on {jobs} at a time; one at a time they took "
        f"{one_at_a_time:.1f} s")
    if failed:
        say("FAILED: " + ", ".join(result.name for result in failed))
        return False
    say("OK")
    return True


def select(names: Sequence[str], wanted: Sequence[str]) -> list[str]:
    """The names matching any of `wanted` (file names or globs, `.py` optional)."""
    if not wanted:
        return list(names)
    chosen: list[str] = []
    for want in wanted:
        want = Path(want).name
        if not want.endswith(".py"):
            want += ".py"
        matched = [name for name in names if fnmatch.fnmatch(name, want)]
        if not matched:
            raise SystemExit(f"no test file in tools/ matches {want!r}")
        chosen.extend(name for name in matched if name not in chosen)
    return chosen


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("files", nargs="*", metavar="FILE",
                        help="test file names or globs; default: every one")
    parser.add_argument("--jobs", type=int, default=files_at_a_time(os.cpu_count(), on_a_hosted_runner()),
                        help="how many files to run at once (default: three to every two cores on a "
                             f"hosted runner, at most {SHARED_AT_MOST} anywhere else)")
    parser.add_argument("--strict", action="store_true",
                        help="keep first failures and require at least one test")
    parser.add_argument("--batch-size", type=int, default=1,
                        help="share a process across up to this many short files (requires --strict)")
    parser.add_argument("--list", action="store_true",
                        help="print the files that would run, and stop")
    args = parser.parse_args(argv)
    if args.batch_size < 1 or (args.batch_size != 1 and not args.strict):
        parser.error("use a positive --batch-size and --strict to share a process")

    names = start_order(select(test_files(), args.files))
    if args.list:
        print("\n".join(names))
        return 0
    if not names:
        print("no test files found", file=sys.stderr)
        return 1
    started = time.monotonic()
    results, only_alone = run_all(names, jobs=args.jobs, retry=not args.strict,
                                  batch_size=args.batch_size)
    if args.strict and not any(r.tests for r in results) and all(r.passed for r in results):
        print("no tests ran", file=sys.stderr)
        return 1
    passed = report(results, only_alone,
                    wall=time.monotonic() - started, jobs=max(1, args.jobs))
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
