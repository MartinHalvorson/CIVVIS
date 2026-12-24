#!/usr/bin/env python3
"""Agents on one computer take turns to compile CIVVIS.

Every agent builds in its own worktree, and each build ends in one long compile
of the same crate, on six threads. On 2026-12-24 a shared 18-core Mac had five
of those running at once, on 30 threads, where 69 threads in all wanted a core
and the load was 77 to 85. No live game may start there above a load of 40
(`host_health.too_busy`).

This is a `rustc-wrapper`: cargo runs it in place of `rustc`, with the compiler
and its arguments. The long compile waits until fewer than two older ones are
running, or fewer than one while Civilization VI is playing a game here. Every
other compile goes straight through. Oldest first, so two builds finish early
instead of five finishing late. It also runs at nice 10, unless it is lower
already, so that a game comes first. That alone would not do: Civ's waiting
threads get a core only when nothing else wants one, at any nice.

    civvis-build-turn.py install    copies this file to ~/bin and prints the line
                                    for ~/.cargo/config.toml that turns it on
    CIVVIS_BUILD_TURNS=0        off for one command; another number for more turns
    civvis-build-turn.py status who is compiling and who waits

WHY A COPY. Cargo cannot build anything while its wrapper is missing, and a file
in a checkout is missing whenever that checkout is on an older commit. Run
`install` again after changing this file.

HOW A TURN ENDS. A build holds a lock on a ticket file, and then becomes the
compiler (`exec`), which keeps the lock until it exits, however it exits. A
killed build leaves a ticket nobody holds, and the next one in line removes it.

It never stands in the way: if the queue cannot be read, or after 45 minutes,
the compile runs.
"""

from __future__ import annotations

import fcntl
import os
import re
import shutil
import sys
import time
from pathlib import Path

CRATE = "civvis"
TURNS = 2
TURNS_IN_A_GAME = 1
LONGEST_WAIT = 45 * 60.0
POLL = 2.0
NICE = 10
# A game being played adds to its log many times a turn; an idle Civ does not.
GAME_IS_QUIET_AFTER = 120.0


def queue_dir() -> Path:
    return Path(os.environ.get("CIVVIS_BUILD_QUEUE") or Path.home() / ".cache" / "civvis" / "build-turns")


def runs_dir() -> Path:
    return Path(os.environ.get("CIVVIS_RUNS_DIR") or Path.home() / "civvis-civ6-runs")


def is_long(args: list[str]) -> bool:
    """The compile of the whole crate, not of a dependency, a check or a question."""
    try:
        if args[args.index("--crate-name") + 1] != CRATE:
            return False
    except (ValueError, IndexError):
        return False
    emitted = [arg.partition("=")[2] for arg in args if arg.startswith("--emit=")]
    return any("link" in kinds.split(",") for kinds in emitted)


def game_is_played(root: Path, now: float) -> bool:
    """Whether a run's event log has just grown."""
    for kind, pattern in (("control", "events.jsonl"), ("hotseat", "events.jsonl"), ("hotseat", "*/events.jsonl")):
        try:
            newest = sorted((run for run in (root / kind).iterdir() if run.is_dir()),
                            key=lambda run: run.stat().st_mtime, reverse=True)[:3]
            if any(now - log.stat().st_mtime < GAME_IS_QUIET_AFTER for run in newest for log in run.glob(pattern)):
                return True
        except OSError:
            continue
    return False


def turns_now() -> int:
    asked = os.environ.get("CIVVIS_BUILD_TURNS", "")
    if asked.isdigit():
        return int(asked)
    return TURNS_IN_A_GAME if game_is_played(runs_dir(), time.time()) else TURNS


def take_ticket(queue: Path) -> tuple[int, Path]:
    """A locked ticket. It is locked before it gets its name, so no other build
    can find it unheld and take it for a dead one."""
    queue.mkdir(parents=True, exist_ok=True)
    unnamed = queue / f"new-{os.getpid()}"
    held = os.open(unnamed, os.O_CREAT | os.O_RDWR | os.O_TRUNC, 0o644)
    fcntl.flock(held, fcntl.LOCK_EX)
    os.write(held, f"{os.getpid()} {os.getcwd()}\n".encode())
    ticket = queue / f"ticket-{time.time_ns():020d}-{os.getpid()}"
    unnamed.rename(ticket)
    return held, ticket


def is_held(ticket: Path) -> bool:
    """Whether a build still holds this ticket; one that nobody holds is removed."""
    try:
        probe = os.open(ticket, os.O_RDWR)
    except FileNotFoundError:
        return False
    try:
        fcntl.flock(probe, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        return True
    else:
        ticket.unlink(missing_ok=True)
        return False
    finally:
        os.close(probe)


def tickets(queue: Path) -> list[Path]:
    return [ticket for ticket in sorted(queue.glob("ticket-*")) if is_held(ticket)]


def wait_for_turn(queue: Path) -> int:
    """Returns when it is this build's turn, with the lock that says so."""
    held, mine = take_ticket(queue)
    give_up = time.monotonic() + LONGEST_WAIT
    while time.monotonic() < give_up:
        older = [ticket for ticket in sorted(queue.glob("ticket-*")) if ticket.name < mine.name and is_held(ticket)]
        turns = turns_now()
        if turns == 0 or len(older) < turns:
            break
        time.sleep(POLL)
    return held


def status() -> int:
    waiting = tickets(queue_dir())
    turns = turns_now()
    print(f"{turns or 'any number of'} at a time; {len(waiting)} long compiles")
    for place, ticket in enumerate(waiting):
        try:
            pid, _, where = ticket.read_text().strip().partition(" ")
        except OSError:
            continue
        since = re.match(r"ticket-(\d+)-", ticket.name)
        minutes = (time.time_ns() - int(since[1])) / 60e9 if since else 0.0
        print(f"  {'compiling' if not turns or place < turns else 'waiting  '}  {minutes:5.1f} min  {pid:>6}  {where}")
    return 0


def step_back() -> None:
    """Nice 10, or as low as it already is. Read with `getpriority`: at nice 20,
    where zsh puts a job run in the background at nice 15, `os.nice(0)` fails."""
    try:
        if os.getpriority(os.PRIO_PROCESS, 0) < NICE:
            os.setpriority(os.PRIO_PROCESS, 0, NICE)
    except OSError as why:
        print(f"civvis-build-turn: compiling at the usual priority: {why}", file=sys.stderr)


def install() -> int:
    home = Path.home() / "bin" / "civvis-build-turn.py"
    home.parent.mkdir(parents=True, exist_ok=True)
    fresh = home.with_name(f".{home.name}-{os.getpid()}")
    shutil.copyfile(__file__, fresh)
    fresh.chmod(0o755)
    fresh.replace(home)  # in one step: a build may be starting
    print(f'{home} is in place. To turn it on, put this under [build] in ~/.cargo/config.toml:\n'
          f'rustc-wrapper = "{home}"')
    return 0


def main(argv: list[str]) -> int:
    if argv == ["status"]:
        return status()
    if argv == ["install"]:
        return install()
    if not argv:
        print(__doc__)
        return 2
    if is_long(argv) and not os.environ.get("CI") and os.environ.get("CIVVIS_BUILD_TURNS") != "0":
        try:
            os.set_inheritable(wait_for_turn(queue_dir()), True)
        except OSError as why:
            print(f"civvis-build-turn: compiling without a turn: {why}", file=sys.stderr)
        step_back()
    os.execvp(argv[0], argv)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
