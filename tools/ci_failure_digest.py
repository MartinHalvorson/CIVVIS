#!/usr/bin/env python3
"""What a failed job of the gate said, in a screenful.

★ A RED GATE NAMED THE CHECK AND LEFT THE REASON IN A MEGABYTE OF LOG.
`ship` ended with "required checks failed: cargo-test", and whoever read
that then had to fetch the job's log and find the failure in it. Of the 38
jobs that failed on pull requests merged on 2026-12-13, the log of a failed
`cargo-test` was a median 1.1 MB and 5,560 lines (largest 2.6 MB, 12,513
lines), nearly all of it `PASS` lines and toolchain setup, with colour codes
that stop a plain search for `FAIL [` from matching. The failure itself is a
handful of lines: which tests, where each panicked, and what it said.

`digest` takes a job's log as GitHub serves it and returns those lines. It
reads five things, because the gate's jobs fail in five ways:

- tests that failed under `cargo nextest`, each with the place it panicked
  and the message;
- tests that failed under Python's `unittest`, each with the last frame in
  this repository and the exception;
- compiler errors, each with its place in the source;
- a compiler the kernel killed, which is how a build that has outgrown its
  runner's memory ends: cargo says so in the last twenty-five characters of
  a line three thousand long;
- an annotation a step wrote on purpose (`##[error]changed path is not
  claimed: ...`): the policy check's own refusals.

A step that failed in none of those ways (a ratchet script that prints its
finding and exits 1) is answered with the last lines it printed.

Nothing here talks to GitHub: `tools/civvis_collab.py why` fetches the log
and prints what this returns, and `ship` prints it when the gate fails.

    python3 tools/ci_failure_digest.py job.log     # a log already on disk
"""

from __future__ import annotations

from pathlib import Path
import re
import sys
from typing import List, Optional, Sequence, Tuple

#: How many failing tests (or compiler errors) are spelled out; the rest are
#: counted. A pull request that breaks forty tests has usually broken one
#: thing, and the first dozen say which.
MOST_FAILURES = 12

#: How many lines of one failure's message are kept.
MOST_MESSAGE_LINES = 6

#: How many closing lines of a step are shown when it failed in no way this
#: knows how to read.
TAIL_LINES = 15

#: No line is printed wider than this; a panic that formats a whole map is
#: cut, with a mark that it was.
WIDEST = 300

COLOUR = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")
STAMP = re.compile(r"^﻿?\d{4}-\d\d-\d\dT[\d:.]+Z ?")
STEP_STARTS = "##[group]Run "
STEP_HEADER_ENDS = "##[endgroup]"
ANNOTATION = "##[error]"
EXIT_CODE = re.compile(r"^##\[error\]Process completed with exit code \d+\.?$")

#: A line nextest prints for a test that did not pass: the verdict, the time
#: it took, its place in the run, the binary and the test.
NEXTEST_VERDICT = re.compile(
    r"^\s*(?:TRY \d+ )?(FAIL|SIGABRT|SIGSEGV|SIGKILL|SIGBUS|SIGILL|TIMEOUT|ABORT|LEAK-FAIL)"
    r"\s+\[[^\]]*\]\s+(?:\(\s*\d+/\d+\)\s+)?(\S+)\s+(\S.*?)\s*$"
)
#: Any line nextest prints for a test, passed or not: where one test's output
#: stops.
NEXTEST_STATUS = re.compile(
    r"^\s*(?:TRY \d+ )?[A-Z][A-Z-]+\s+\[[^\]]*\]\s+(?:\(\s*\d+/\d+\)\s+)?\S+\s+\S"
)
NEXTEST_SUMMARY = re.compile(r"^\s*Summary \[[^\]]*\]\s+(.*\S)\s*$")
NEXTEST_ENDS = re.compile(r"^\s*(?:Cancelling due to|Summary \[|─{6,}|error: test run failed)")
#: What nextest and the test harness print around a test's own output.
NEXTEST_FRAME = re.compile(
    r"^\s*(?:(?:stdout|stderr|output) ───|running \d+ tests?$|test \S+ \.\.\. FAILED$"
    r"|failures:$|test result: )"
)
PANICKED = re.compile(r"panicked at (.+?):\s*$")
PANIC_ENDS = re.compile(r"^\s*(?:note: run with `RUST_BACKTRACE|stack backtrace:|$)")

UNITTEST_VERDICT = re.compile(r"^(FAIL|ERROR): (\S+) \((.+?)\)(.*)$")
UNITTEST_RULE = re.compile(r"^(?:={30,}|-{30,})$")
PYTHON_FRAME = re.compile(r'^\s+File "([^"]+)", line (\d+)')

COMPILER_ERROR = re.compile(r"^(error(?:\[E\d+\])?): (.*\S)\s*$")
COMPILER_PLACE = re.compile(r"^\s*(?:-->|:::) (\S+)")
#: What cargo says after the errors, which names no cause.
COMPILER_AFTERMATH = ("could not compile", "test run failed", "command `", "aborting due to")
#: Cargo's account of a process it started that was killed outright: the whole
#: command line in backticks, then the signal. Nothing sends a compiler that
#: signal on a gate runner but the kernel, when memory has run out.
KILLED = re.compile(
    r"process didn't exit successfully: `(?:\S*/)?([^/\s`]+)[^`]*` \(signal: 9, SIGKILL: kill\)\s*$"
)
COULD_NOT_COMPILE = re.compile(r"^error: could not compile (`[^`]+`(?: \([^)]*\))?)")


def cut(line: str) -> str:
    return line if len(line) <= WIDEST else line[: WIDEST - 1] + "…"


def clean(log: str) -> List[str]:
    """The log's lines without the colour codes and without the time GitHub
    puts in front of each."""
    return [STAMP.sub("", COLOUR.sub("", line)).rstrip("\r") for line in log.splitlines()]


def failed_step_parts(lines: Sequence[str]) -> Tuple[List[str], List[str]]:
    """The step that failed, as the command it ran and what it printed.

    The step ends at the first "Process completed with exit code" GitHub
    wrote, and starts at the `Run` before that; GitHub writes the command,
    the shell and the environment as a header first. Any other annotation is
    not an ending: the tooling's own tests print `::error` lines from their
    fixtures in a step that passes. A log with no exit code (an action that
    failed rather than a command) ends at its last annotation, and one with
    no annotation at all (a cancelled job, a log cut short) is answered with
    all of it and no command.
    """
    end = next((index for index, line in enumerate(lines) if EXIT_CODE.match(line)), None)
    if end is None:
        marked = [index for index, line in enumerate(lines) if line.startswith(ANNOTATION)]
        if not marked:
            return [], list(lines)
        end = marked[-1]
    start = 0
    for index in range(end, -1, -1):
        if lines[index].startswith(STEP_STARTS):
            start = index
            break
    command: List[str] = []
    for index in range(start, end):
        if lines[index] == STEP_HEADER_ENDS:
            command = [
                line for line in lines[start + 1 : index]
                if line.strip() and not line.startswith(("shell: ", "env:", "  "))
            ]
            start = index + 1
            break
    return command, list(lines[start : end + 1])


def failed_step(lines: Sequence[str]) -> List[str]:
    """What the step that failed printed."""
    return failed_step_parts(lines)[1]


def annotations(step: Sequence[str]) -> List[str]:
    """What the step wrote as errors on purpose, without the bare exit code."""
    said: List[str] = []
    for line in step:
        if line.startswith(ANNOTATION) and not EXIT_CODE.match(line):
            text = line[len(ANNOTATION) :].strip()
            if text and text not in said:
                said.append(text)
    return said


def nextest_failures(step: Sequence[str]) -> List[Tuple[str, str, str, List[str]]]:
    """Each test nextest failed, once, in the order it failed: the verdict,
    the test, where it panicked and what it said.

    nextest prints a failed test's output under its verdict line and lists
    the verdict lines again under the summary, so the first sighting carries
    the output and the later ones are the same test.
    """
    found: List[Tuple[str, str, str, List[str]]] = []
    seen = set()
    for index, line in enumerate(step):
        match = NEXTEST_VERDICT.match(line)
        if not match:
            continue
        verdict, binary, test = match.groups()
        if (binary, test) in seen:
            continue
        seen.add((binary, test))
        output: List[str] = []
        for following in step[index + 1 :]:
            if NEXTEST_STATUS.match(following) or NEXTEST_ENDS.match(following):
                break
            output.append(following)
        place, message = "", []
        for at, text in enumerate(output):
            panic = PANICKED.search(text)
            if not panic:
                continue
            place = panic.group(1)
            for said in output[at + 1 :]:
                if PANIC_ENDS.match(said):
                    break
                message.append(said.strip())
            break
        if not place:
            # No panic: a timeout, a signal, or a test that printed and
            # exited. Its last words are the best account there is.
            message = [
                text.strip() for text in output
                if text.strip() and not NEXTEST_FRAME.match(text)
            ][-3:]
        found.append((verdict, test, place, message))
    return found


def nextest_summary(step: Sequence[str]) -> Optional[str]:
    for line in reversed(step):
        match = NEXTEST_SUMMARY.match(line)
        if match:
            return match.group(1)
    return None


def unittest_failures(step: Sequence[str]) -> List[Tuple[str, str, str, List[str]]]:
    """Each test `unittest` failed: the verdict, the test, the last frame
    that is a file of this repository, and the exception."""
    found: List[Tuple[str, str, str, List[str]]] = []
    seen = set()
    for index, line in enumerate(step):
        match = UNITTEST_VERDICT.match(line)
        if not match or index == 0 or not UNITTEST_RULE.match(step[index - 1]):
            continue
        verdict, _, test, case = match.groups()
        name = test + case
        block: List[str] = []
        rules = 0
        for following in step[index + 1 :]:
            if UNITTEST_RULE.match(following):
                rules += 1
                if rules == 2:
                    break
                continue
            block.append(following)
        place, last_frame = "", -1
        for at, text in enumerate(block):
            frame = PYTHON_FRAME.match(text)
            if frame:
                last_frame = at
                path = frame.group(1)
                if "/site-packages/" not in path and "/lib/python" not in path:
                    place = f"{short_path(path)}:{frame.group(2)}"
        message = []
        for text in block[last_frame + 1 :]:
            # After the last frame comes its line of source, indented, and
            # then the exception, which starts at the margin.
            if not message and (not text.strip() or text.startswith(" ")):
                continue
            message.append(text.rstrip())
        while message and not message[-1].strip():
            message.pop()
        if (name, tuple(message)) in seen:
            continue
        seen.add((name, tuple(message)))
        found.append((verdict, name, place, message))
    return found


def short_path(path: str) -> str:
    """A path on the runner as a path in the repository."""
    match = re.search(r"/work/[^/]+/[^/]+/(.+)$", path)
    return match.group(1) if match else path


def compiler_errors(step: Sequence[str]) -> List[Tuple[str, str]]:
    """Each compiler error once, with the place it points at.

    The library and its test build print the same error; cargo's own closing
    lines ("could not compile") name no cause and are left out.
    """
    found: List[Tuple[str, str]] = []
    for index, line in enumerate(step):
        match = COMPILER_ERROR.match(line)
        if not match or match.group(2).startswith(COMPILER_AFTERMATH):
            continue
        places: List[str] = []
        for following in step[index + 1 :]:
            if not following.strip() or COMPILER_ERROR.match(following):
                break
            place = COMPILER_PLACE.match(following)
            if place and not place.group(1).startswith("/rustc/"):
                places.append(place.group(1))
        if not places:
            continue  # a tool's own "error:" line, not the compiler's
        entry = (f"{match.group(1)}: {match.group(2)}", ", used at ".join(places[:2]))
        if entry not in found:
            found.append(entry)
    return found


def killed_for_memory(step: Sequence[str]) -> List[str]:
    """What to make of a compiler that was killed, or nothing.

    Said in words because the log's own are cut off: the signal is the end of
    a line that starts with the compiler's whole command line, and `cut` stops
    long before it. Whoever reads the digest is about to look for the fault in
    their change, and it is rarely there: the build's memory follows the size
    of the whole crate (`tools/ci_peak_memory.py`).
    """
    for index, line in enumerate(step):
        match = KILLED.search(line)
        if not match:
            continue
        what = ""
        for earlier in reversed(step[max(0, index - 6) : index]):
            named = COULD_NOT_COMPILE.match(earlier)
            if named:
                what = f" while it built {named.group(1)}"
                break
        return [
            f"{match.group(1)} was killed{what} (signal: 9, SIGKILL): "
            "the build ran out of its runner's memory",
            "    That is rarely the change's own doing, and no test ran. The build's memory "
            "follows the size of the whole crate;",
            "    the job's step \"Say how much memory the build used\" has the figure, "
            "and tools/ci_peak_memory.py what it means.",
        ]
    return []


def tail(step: Sequence[str]) -> List[str]:
    """The last things a step printed before it ended."""
    body = [line.rstrip() for line in step if line.strip() and not line.startswith("##[")]
    return body[-TAIL_LINES:]


def shown(message: Sequence[str]) -> List[str]:
    lines = [cut(line) for line in message[:MOST_MESSAGE_LINES]]
    if len(message) > MOST_MESSAGE_LINES:
        lines.append(f"(and {len(message) - MOST_MESSAGE_LINES} more lines)")
    return lines


def digest(log: str) -> List[str]:
    """What the failed step of a job's log said, most telling first."""
    command, step = failed_step_parts(clean(log))
    out: List[str] = []

    tests = nextest_failures(step) + unittest_failures(step)
    if not tests:
        # Annotations speak only when no test runner did: a failing test
        # file's fixtures print `::error` lines of their own, and they are
        # not why it failed.
        out.extend(cut(text) for text in annotations(step))
    for verdict, test, place, message in tests[:MOST_FAILURES]:
        out.append(f"{verdict} {test}")
        if place:
            out.append(f"    at {place}")
        out.extend("    " + line for line in shown(message))
    if len(tests) > MOST_FAILURES:
        out.append(f"and {len(tests) - MOST_FAILURES} more failing tests:")
        out.extend(f"    {test}" for _, test, _, _ in tests[MOST_FAILURES:])
    summary = nextest_summary(step)
    if summary:
        out.append(f"Summary: {summary}")

    errors = compiler_errors(step)
    for error, place in errors[:MOST_FAILURES]:
        out.append(cut(f"{error} ({place})"))
    if len(errors) > MOST_FAILURES:
        out.append(f"and {len(errors) - MOST_FAILURES} more compiler errors")
    out.extend(killed_for_memory(step))

    if not out:
        out.extend(cut(line) for line in tail(step))
    if not out and command:
        # A step that failed without a word: what it ran is all there is.
        out.append("the step printed nothing before it failed; it ran:")
        out.extend("    " + cut(line) for line in command[:MOST_MESSAGE_LINES])
    return out


def main(argv: Sequence[str]) -> int:
    if len(argv) != 1:
        print(__doc__.strip().splitlines()[-1].strip(), file=sys.stderr)
        return 2
    lines = digest(Path(argv[0]).read_text(encoding="utf-8", errors="replace"))
    print("\n".join(lines) if lines else "the log names no failure")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
