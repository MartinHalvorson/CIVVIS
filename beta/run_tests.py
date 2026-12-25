#!/usr/bin/env python3
"""Run every test script in `beta/`, several at a time.

    python3 beta/run_tests.py                       # what published-build runs
    python3 beta/run_tests.py debugger_test.py 'elo_*'
    python3 beta/run_tests.py --jobs 1
    python3 beta/run_tests.py --list

`published-build` ran these one after another, `python3 <script>` for each,
on a runner with four cores, and stopped at the first that failed. This runs
the same scripts the same way, each in a process of its own with `beta/` as
its directory, and differs in two things: they no longer wait for one
another, and a red run names every script that failed, not the first. On
the runner the suite takes about 230 s where it took 370 to 390
(`scripts_at_a_time` has the table).

A script is anything in `beta/` named `test_*.py` or `*_test.py`. Both
conventions are in use here and most of these are plain scripts, so neither
`unittest discover` pattern finds them all; the step in `tests.yml` took the
two globs for that reason and this takes the same two.

Several of them drive a browser, and a page that is short of processor can
miss a wait it meets when run alone. So a script that fails is run again with
nothing beside it, and that second verdict is the one that counts: red twice
is a failure, red then green is a warning that names the script. A script
that passes is never run twice. The running side by side, the second run and
the warning are `tools/run_tool_tests.py`'s, which does this for `tools/`.
"""

from __future__ import annotations

import argparse
import fnmatch
import json
import os
import signal
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Iterable, Sequence

BETA = Path(__file__).resolve().parent
sys.path.insert(0, str(BETA.parent / "tools"))

import changed_paths  # noqa: E402
import run_tool_tests as side_by_side  # noqa: E402
from ci_gate import SITE_TESTS_FAILED  # noqa: E402

#: The two names a test script goes by in `beta/`.
PATTERNS = ("test_*.py", "*_test.py")

#: The scripts that take longest, started first so that none of them is the
#: last thing running on an otherwise idle machine. Order of starting only: a
#: name missing here costs seconds, never a test. `beta/run_tests_test.py`
#: fails on a name that no longer exists, and a run names a slow script that is
#: missing (`SLOW_SECONDS`). The first two are long on `main` and on a change to
#: their page; the others by six pull requests' runs of 2026-12-24.
START_FIRST = (
    "wizard_chess_test.py",
    "debugger_test.py",
    "random_page_test.py",
    "pages_draw_test.py",
    "interpretability_page_test.py",
    "shim_test.py",
    "civs_page_test.py",
    "self_play_page_test.py",
    "publish_lanes_test.py",
    "tournaments_page_test.py",
    "general_page_test.py",
    "homes_test.py",
    "elo_page_test.py",
    "engine_delta_test.py",
)

#: What each script opens outside `beta/` and `web/`, the browsers and programs
#: it starts included: files, and directories with a closing slash. Recorded on
#: a hosted runner under `strace` (#9493 has the workflow, to record it again).
#: A script that is not in it runs on every change.
READS = "test_reads.json"

#: A change to one of these runs every script.
THE_SITE = ("beta/", "web/", ".github/")

#: A script that takes this long and is not in `START_FIRST` is named at the
#: end of the run. One new test took 100 s of every run and nothing said so.
SLOW_SECONDS = 60.0


#: The most scripts to run side by side. See `scripts_at_a_time`.
JOBS_AT_MOST = 4


def scripts_at_a_time(cores: int | None) -> int:
    """How many scripts to run side by side on `cores` cores: one to a core,
    and no more than four.

    ★ THE LONGEST SCRIPT IS THE FLOOR, AND IT IS REACHED AT THREE. Measured
    on 2026-12-14 on one hosted runner (four cores), every script as a push
    to `main` runs them, one arm after another (#7497), in seconds:

        at a time    whole suite    wizard_chess    debugger
            1        386.4, 370.8   173.9, 161.0   77.7, 77.1
            2           248.9          208.5         113.7
            3           229.8          229.8         116.9
            4      232.8, 231.6, 233.9  the suite   127.4 to 130.8
            6           231.1          231.1         125.7

    From three on the suite takes exactly as long as `wizard_chess_test.py`,
    which plays a game through in a browser. The game keeps time by frames,
    so it runs slower with neighbours and nothing shortens it; the other 57
    scripts are done by about 130 s. On a pull request its played half stands
    down unless the page is touched (`changed_paths.py`), and the longest
    left is `debugger_test.py`.

    No script failed in any arm: 464 script runs, 290 of them with
    neighbours. Four and not three so that a script added later has a place;
    not more, because six bought nothing and every browser beside another is
    slower for it.
    """
    return max(1, min(JOBS_AT_MOST, cores or 1))


@dataclass
class Result(side_by_side.Result):
    """A script's verdict is its exit status and nothing else: these are run
    as programs, and the loop this replaces failed on any status but 0."""

    @property
    def passed(self) -> bool:
        return self.returncode == 0


def test_scripts(beta: Path = BETA) -> list[str]:
    """Every test script in `beta`, by name, each once."""
    return sorted({entry.name for entry in beta.iterdir() if entry.is_file()
                   and any(fnmatch.fnmatch(entry.name, pattern) for pattern in PATTERNS)})


def start_order(names: Iterable[str]) -> list[str]:
    """`names`, with the known slow scripts at the front."""
    names = list(names)
    first = [name for name in START_FIRST if name in set(names)]
    return first + [name for name in names if name not in set(first)]


#: Seconds a script is given. The longest takes about 230 on the hosted
#: runner beside the others. A script that hangs is stopped at this and then
#: run once more by itself, and both waits have to end inside the 20 minutes
#: `published-build` is given, or the job is cut off before it says which
#: script it was (`beta/run_tests_test.py` holds the two numbers together).
SCRIPT_SECONDS = 480.0

#: Seconds a stopped script's output is waited for.
LAST_WORDS = 10.0

#: The scripts running now, so that an interrupted run can stop them.
RUNNING: set[subprocess.Popen] = set()


def stop(process: subprocess.Popen) -> None:
    """End a script and everything it started. Each script is the leader of
    a process group of its own (`run_one`), and a browser it launched is in
    that group: ending only the script would leave the browser running."""
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        pass


def run_one(name: str, *, beta: Path = BETA, timeout: float = SCRIPT_SECONDS) -> Result:
    """Run one script as `published-build` always has: `python3 <script>` in `beta/`."""
    started = time.monotonic()
    process = subprocess.Popen(
        [sys.executable, name], cwd=beta, text=True, errors="replace",
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, start_new_session=True)
    RUNNING.add(process)
    try:
        output, _ = process.communicate(timeout=timeout)
        returncode = process.returncode
    except subprocess.TimeoutExpired:
        stop(process)
        try:
            output, _ = process.communicate(timeout=LAST_WORDS)
        except subprocess.TimeoutExpired:
            # Something it started left the group and still holds the pipe
            # open. The script itself is gone; do not wait for the rest.
            process.stdout.close()
            process.wait()
            output = f"{name}: its output is lost, something it started is still running\n"
        returncode = 124
        output = (output or "") + f"\n{name}: no verdict after {timeout:.0f} s; stopped\n"
    finally:
        RUNNING.discard(process)
    ran = side_by_side.RAN.findall(output)
    skipped = side_by_side.SKIPPED.findall(output)
    return Result(name=name, returncode=returncode,
                  tests=sum(int(count) for count in ran),
                  skipped=sum(int(count) for count in skipped),
                  seconds=time.monotonic() - started, output=output)


def report(results: Sequence[Result], only_alone: Sequence[str], *,
           wall: float, jobs: int, say: Callable[[str], None] = print) -> bool:
    """Print the verdict; True when every script passed."""
    failed = [result for result in results if not result.passed]
    for result in failed:
        say("")
        say(f"===== {result.name} failed (exit {result.returncode}) =====")
        say(result.output.rstrip())
    in_actions = bool(os.environ.get("GITHUB_ACTIONS"))
    for result in results:
        if result.passed:
            for line in side_by_side.workflow_messages(result.output):
                say(line)
    for name in only_alone:
        note = (f"{name} failed beside the other test scripts and passed by "
                "itself: it was short of processor for a wait it meets alone, "
                "or it shares something with another script. Not counted as "
                "a failure.")
        say(f"::warning::{note}" if in_actions else f"warning: {note}")
    say("")
    say("slowest: " + "; ".join(
        f"{result.seconds:.1f} s {result.name}"
        for result in sorted(results, key=lambda r: -r.seconds)[:10]))
    say(f"Ran {len(results)} scripts in {wall:.1f} s on {jobs} at a time; "
        f"one at a time they took {sum(result.seconds for result in results):.1f} s")
    for result in results:
        if result.seconds >= SLOW_SECONDS and result.name not in START_FIRST:
            note = (f"{result.name} took {result.seconds:.0f} s and is not among the scripts "
                    "that start first (START_FIRST in beta/run_tests.py): make it shorter, "
                    "or name it there.")
            say(f"::warning::{note}" if in_actions else f"warning: {note}")
    if failed:
        say("FAILED: " + ", ".join(result.name for result in failed))
        if in_actions:
            # For the merge gate (`tools/ci_gate.py`, `failed_site_tests`): a
            # failure `main` has too is not held against a pull request, and
            # this is how it knows which scripts that is. An annotation on
            # the job, because that can be read back with the token a
            # workflow has.
            say(f"::error title={SITE_TESTS_FAILED}::" + " ".join(result.name for result in failed))
        return False
    say("OK")
    return True


def select(names: Sequence[str], wanted: Sequence[str]) -> list[str]:
    """The names matching any of `wanted` (script names or globs, `.py` optional)."""
    if not wanted:
        return list(names)
    chosen: list[str] = []
    for want in wanted:
        want = Path(want).name
        if not want.endswith(".py"):
            want += ".py"
        matched = [name for name in names if fnmatch.fnmatch(name, want)]
        if not matched:
            raise SystemExit(f"no test script in beta/ matches {want!r}")
        chosen.extend(name for name in matched if name not in chosen)
    return chosen


def out_of_reach(names: Sequence[str], beta: Path = BETA) -> list[str]:
    """The scripts of `names` whose verdict the pull request cannot change: it
    touches nothing of the site and nothing they open.

    ★ MOST PULL REQUESTS CHANGE THE ENGINE AND NOT THE SITE: 125 of the 139
    with Rust among the 300 merged up to 2026-12-24 21:15Z. Each ran all 110
    scripts, 159 s of a runner at the median, to draw charts in a browser out
    of files it had not touched, while 95 jobs waited for a runner.

    Empty when the change is not known, as on a push: `main` runs every script,
    so one that has come to open something new is red there within minutes of
    a change to it. Add the path to `READS` then.
    """
    paths = changed_paths.changed()
    if not paths or any(changed_paths.touches(path, THE_SITE) for path in paths):
        return []
    try:
        reads = json.loads((beta / READS).read_text(encoding="utf-8"))
    except FileNotFoundError:
        return []
    return [name for name in names if name in reads
            and not any(changed_paths.touches(path, tuple(reads[name])) for path in paths)]


def main(argv: list[str] | None = None, *, beta: Path = BETA) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("scripts", nargs="*", metavar="SCRIPT",
                        help="script names or globs; default: every one")
    parser.add_argument("--jobs", type=int, default=scripts_at_a_time(os.cpu_count()),
                        help="how many scripts to run at once")
    parser.add_argument("--list", action="store_true",
                        help="print the scripts that would run, and stop")
    parser.add_argument("--said", type=Path, metavar="FILE",
                        help="write which scripts failed to FILE, as JSON, when all have run")
    args = parser.parse_args(argv)

    names = start_order(select(test_scripts(beta), args.scripts))
    if args.list:
        print("\n".join(names))
        return 0
    if not names:
        # A rename must not quietly empty the gate, as a hand-written list
        # once quietly shrank it.
        print("no beta test scripts discovered: the globs or the naming moved",
              file=sys.stderr)
        return 1
    aside = set() if args.scripts else set(out_of_reach(names, beta))
    if aside:
        print(f"{len(aside)} of {len(names)} scripts stand down: the pull request changes "
              f"nothing of the site and nothing they open (beta/{READS})")
        names = [name for name in names if name not in aside]
    started = time.monotonic()
    try:
        results, only_alone = side_by_side.run_all(
            names, jobs=args.jobs, run=lambda name: run_one(name, beta=beta))
    except KeyboardInterrupt:
        # The scripts are in groups of their own, so the interrupt that
        # reached this process did not reach them.
        for process in list(RUNNING):
            stop(process)
        raise
    passed = report(results, only_alone,
                    wall=time.monotonic() - started, jobs=max(1, args.jobs))
    if args.said:
        args.said.write_text(json.dumps({"failed": [result.name for result in results if not result.passed]}), encoding="utf-8")
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
