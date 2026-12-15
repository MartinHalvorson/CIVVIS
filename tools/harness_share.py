#!/usr/bin/env python3
"""Build and run one share of the library's unit tests.

    python3 tools/harness_share.py 2/3 -- cargo test --profile ci --locked --lib --no-fail-fast

The gate's unit-test jobs run this, one share to a job. Nothing else should:
a run on your own machine is `cargo test` as it always was, every test in
one binary.

WHY. The library's unit tests are one binary, built by one compiler process,
and that build was the longest thing in the gate and the largest: eight to
ten minutes on a hosted runner and 10.6 GB of the runner's 15.6 GB on
2026-12-15, the memory growing by about 0.2 GB a day with the crate (46
readings over 33 hours of `main`). A few weeks on, the compiler would have
been killed on every pull request at once.

A test harness is compiled like a program: what no test reaches is not
compiled at all. So a build that holds fewer tests is a smaller build.
Measured on one runner, the same commit, one build after another:

    tests in the build    build    compiler's memory
    all 11,198            442 s    10.6 GB
    every second          352 s     8.3 GB    (the other half: 371 s)
    every third           284 s     7.6 GB
    none                   43 s     3.3 GB

and on a second, slower runner, each share built and run by the steps below:
the halves 373 and 386 s to build and 57 and 76 s to run, the thirds 334 to
337 s and 39 to 53 s. Both ways of cutting ran 11,113 passing tests and 64
ignored ones between their shares, as the one binary does, and every second
build found the first one fresh (`Finished` in 0.02 s).

Two shares and not three, for now: `paired-cost` is required of the same
pull requests and takes a median 509 s, so a third share would shorten these
jobs and not the gate, and the account runs forty jobs at a time (the step
in `tests.yml` has the count). The number is the `N` the workflow's jobs give
this tool, and a third job is all a third share needs.

HOW. Every `#[test]` of the library stands alone on its line
(`tools/test_harness_share.py` holds the tree to that). The tests are
numbered in the order of their files and lines, and share `k` of `n` keeps
the tests whose number leaves `k - 1` when divided by `n`: neighbours go to
different shares, so each share is the same mix of quick and slow tests and
of every module. In every other test's place the line becomes
`#[cfg(any())]`, a condition that is never true: the compiler reads the
function and drops it. Same number of lines, so a failure still names the
line the test is on. Nothing else changes: every helper is still there for
the tests that stay.

Then, in order:

1. the command is run with `--no-run` added: the build;
2. every file is put back byte for byte, with the times it had. The tests
   that read the sources as they run (there are some) read what is
   committed, and cargo, which decides by those times whether to build
   again, finds its build fresh;
3. the command is run as given: it runs what step 1 built.

A step of the same job that runs after this one and builds the same target
with the same settings (the sampled `cargo nextest` run on `main`) finds that
build fresh too, and runs this share's tests.

WHAT HOLDS IT.

* Each test is in exactly one share, by arithmetic, and
  `tools/test_harness_share.py` checks it on the tree itself: for two, three
  and four shares, every `#[test]` line is kept by one and only one.
* After the run this tool counts. A binary that ran fewer than `LEAST_RUN`
  of the tests its share kept fails the step, passed or not (a few tests
  are compiled only under a feature or a target, so the two numbers are not
  equal). One that ran more was built whole after all (a cargo that no longer
  goes by file times would do that): every test ran, so the verdict stands,
  and a warning says the job is no longer saving anything.
* The sources are put back whatever happens to the build: it failing, the
  command not existing, the job being cancelled. A tree that already holds
  a `#[cfg(any())]` line is refused before anything is touched, and the same
  test file fails on any such line in the tree, so a share cannot be
  committed by accident.
* Warnings are not this build's to report. Helpers that only another share's
  tests use are unused here, so the jobs build with `--cap-lints allow`;
  `rust-warnings` checks the whole crate, every test in it, and fails on any.

IF A SHARE DOES NOT COMPILE AND THE WHOLE CRATE DOES. A function marked
`#[test]` that another function calls can be in another share than its
caller. None is today. Give the shared part a function of its own and have
both tests call it.
"""

from __future__ import annotations

import os
import re
import signal
import subprocess
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import BinaryIO, Sequence

REPO = Path(__file__).resolve().parent.parent

#: The attribute that makes a function a test, when it is all its line holds.
TEST = b"#[test]"
#: What a test of another share gets in its place: a condition that is never
#: true, so the compiler reads the function and drops it.
NOT_THIS_SHARE = b"#[cfg(any())]"
#: The least part of the tests a share kept that its binary may run. Not one:
#: on 2026-12-15, 27 of the library's 11,198 tests were compiled only under a
#: feature or a target the gate's build does not have.
LEAST_RUN = 0.95
#: A line of the test harness's own report, colours or not.
RESULT = re.compile(
    rb"test result: .*?(\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured"
)


class Refused(Exception):
    """The tree or the request is not one this tool will work on."""


class Stopped(BaseException):
    """The process was told to end: put the sources back, then end."""


def library_sources(root: Path) -> list[Path]:
    """Every Rust file the library's harness can be built from, in the one
    order every share counts in. `src/bin` holds the binaries' own tests,
    which other jobs build."""
    src = root / "src"
    return sorted(path for path in src.rglob("*.rs")
                  if path.relative_to(src).parts[0] != "bin")


def is_test(line: bytes) -> bool:
    return line.strip() == TEST


def split(data: bytes, before: int, which: int, of: int) -> tuple[bytes, int, int]:
    """`data` as share `which` of `of` builds it, when `before` tests precede
    this file. Returns the bytes, how many tests the file holds and how many
    of them this share keeps."""
    lines = data.split(b"\n")
    seen = kept = 0
    for at, line in enumerate(lines):
        if not is_test(line):
            continue
        if (before + seen) % of == which - 1:
            kept += 1
        else:
            lines[at] = line.replace(TEST, NOT_THIS_SHARE)
        seen += 1
    return b"\n".join(lines), seen, kept


@dataclass
class Applied:
    """What a share changed, and what is needed to undo it."""

    tests: int = 0
    kept: int = 0
    #: path -> (the bytes it had, its access time, its modification time)
    originals: dict[Path, tuple[bytes, int, int]] = field(default_factory=dict)

    def restore(self) -> None:
        for path, (data, accessed, modified) in self.originals.items():
            path.write_bytes(data)
            os.utime(path, ns=(accessed, modified))
        self.originals.clear()


def apply(root: Path, which: int, of: int) -> Applied:
    """Rewrite the library's sources under `root` to share `which` of `of`."""
    files = [(path, path.read_bytes()) for path in library_sources(root)]
    for path, data in files:
        for number, line in enumerate(data.split(b"\n"), 1):
            if line.strip() == NOT_THIS_SHARE:
                raise Refused(
                    f"{path.relative_to(root)}:{number} already holds "
                    f"`{NOT_THIS_SHARE.decode()}`: an earlier run of this tool was "
                    "ended before it could put the sources back (`git checkout -- "
                    "src` does), or the line is somebody's own and has to be "
                    "spelled another way. Nothing was changed."
                )
    applied = Applied()
    try:
        for path, data in files:
            rewritten, seen, kept = split(data, applied.tests, which, of)
            applied.tests += seen
            applied.kept += kept
            if rewritten != data:
                stat = path.stat()
                applied.originals[path] = (data, stat.st_atime_ns, stat.st_mtime_ns)
                path.write_bytes(rewritten)
    except BaseException:
        applied.restore()
        raise
    return applied


def run_and_count(command: Sequence[str], out: BinaryIO) -> tuple[int, int, int]:
    """Run `command`, passing on what it prints as it prints it. Returns its
    exit status, how many reports the test harness made and how many tests
    they account for."""
    reports = tests = 0
    with subprocess.Popen(list(command), stdout=subprocess.PIPE) as process:
        assert process.stdout is not None
        for line in process.stdout:
            out.write(line)
            out.flush()
            found = RESULT.search(line)
            if found:
                reports += 1
                tests += sum(int(number) for number in found.groups())
        status = process.wait()
    return status, reports, tests


def say(text: str) -> None:
    print(text, flush=True)


def parse_share(text: str) -> tuple[int, int]:
    found = re.fullmatch(r"([1-9]\d*)/([1-9]\d*)", text)
    if not found or int(found.group(1)) > int(found.group(2)):
        raise Refused(f"{text!r} is not a share: write it as 2/3, the second of three")
    return int(found.group(1)), int(found.group(2))


USAGE = "usage: harness_share.py K/N -- COMMAND [ARGUMENT ...]"


def main(argv: Sequence[str] | None = None, root: Path = REPO) -> int:
    argv = list(sys.argv[1:] if argv is None else argv)
    if len(argv) < 3 or argv[1] != "--":
        print(USAGE, file=sys.stderr)
        return 2
    command = argv[2:]
    out = sys.stdout.buffer

    def stop(signum, _frame):
        raise Stopped(signum)

    try:
        which, of = parse_share(argv[0])
        applied = apply(root, which, of)
    except Refused as refusal:
        print(f"harness_share: {refusal}", file=sys.stderr)
        return 2
    share = f"share {which} of {of}"
    kept, tests = applied.kept, applied.tests
    say(f"{share}: {kept} of the library's {tests} tests are in this build, "
        f"in {len(applied.originals)} rewritten files")
    earlier = {number: signal.signal(number, stop)
               for number in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP)}
    began = time.monotonic()
    try:
        try:
            built = subprocess.run(command + ["--no-run"]).returncode
        except FileNotFoundError:
            print(f"harness_share: there is no {command[0]!r} to run", file=sys.stderr)
            return 2
        except Stopped as stopped:
            return 128 + int(stopped.args[0])
    finally:
        applied.restore()
        for number, handler in earlier.items():
            signal.signal(number, handler)
    build_seconds = time.monotonic() - began
    say(f"{share}: built in {build_seconds:.0f} s; the sources are as they were")
    if built:
        say(f"::error::{share} of the unit tests did not build (exit {built}). If "
            "the whole crate builds (`rust-warnings` says), look for a `#[test]` "
            "function that another function calls: the two can be in different "
            "shares. See tools/harness_share.py.")
        return built
    began = time.monotonic()
    status, reports, ran = run_and_count(command, out)
    run_seconds = time.monotonic() - began
    say(f"{share}: ran {ran} of the {kept} tests it kept in {run_seconds:.0f} s "
        f"(exit {status})")
    if status == 0 and not reports:
        say(f"::error::{share}: the command passed and the test harness reported "
            "nothing, so nothing is known to have run.")
        return 1
    if reports and ran < LEAST_RUN * kept:
        say(f"::error::{share} kept {kept} tests and its binary ran {ran}: the "
            "build is not the one this share asked for. See tools/harness_share.py.")
        return status or 1
    if ran > kept:
        say(f"::warning::{share} kept {kept} tests and its binary ran {ran}: the "
            "harness was built again, whole, after the sources were put back. "
            "Every test ran, so the verdict stands, but this job is saving "
            "nothing. See tools/harness_share.py.")
    return status


if __name__ == "__main__":
    sys.exit(main())
