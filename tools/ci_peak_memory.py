#!/usr/bin/env python3
"""How much of its runner's memory a job of the gate used.

★ THE UNIT-TEST BUILD IS SEVEN TENTHS OF THE WAY TO THE RUNNER'S MEMORY,
AND NOTHING SAID SO. The library's unit tests are one test harness, compiled
by one compiler process. On a gate runner on 2026-12-13 that process held
10.3 GB at its peak and the machine had 11.1 GB of its 15.6 GB in use, with
3 GB of swap untouched (this tool's first run in the gate); the library
without its tests takes about half of that (#7405). The compiler's memory
follows the size of the crate, and the crate had grown by 137,000 lines in
the fourteen days before (about one percent a day, to 1,018,726 lines, 63% of
them tests). At that rate the build reaches the runner's memory in about
five weeks.

When the build no longer fits, the kernel kills the compiler and cargo prints
`(signal: 9, SIGKILL: kill)` at the end of a three-thousand-character command
line. That happens on every pull request at once, whatever each one changes,
and the log names no cause. So the job measures itself on every run:

    python3 tools/ci_peak_memory.py watch FILE &     # started before the build
    python3 tools/ci_peak_memory.py report FILE      # after it, pass or fail

`watch` reads `/proc` every two seconds and keeps, in FILE, the most memory in
use at once, the most swap, and the largest single process with its name.
`report` prints them in one line, pins the same line to the job as a notice
(so the number can be read from a run without its log), and turns the notice
into a warning from `WARN_AT` of the runner's memory.

Neither can fail a job: `report` exits 0 whatever it finds or fails to find.
What to do about the warning is not this tool's to say; what moves the number
is how much one compiler process is given (more than one crate) or how much
the runner has. No setting of the build does, and the tests are the smaller
part. One runner each, 2026-12-29 (#12587), the compiler's peak and the build:

                                 every second test    every test, as on `main`
    as the gate builds           9.7 GB  232, 210 s   11.4 GB  595 s
    64 codegen units             9.3     219          10.9     569
    256 codegen units            9.4     250          11.1     605
    jemalloc gives memory back   8.9     232          11.2     624
    two compiler threads         9.2     239
    every third test             9.1     190

SO A GATE RUNNER GETS MORE SWAP. `main`'s build grew by half a gigabyte a day
that week. On GitHub `watch` first adds SWAP_BYTES of swap to the 3 GB the
runner has, so the day the build no longer fits it gets slower, with the
warning above, and is not killed. Tried on one runner the same day: held to
8 GB, half of the unit tests was killed after 81 s; with the swap it built in
282 s, and in 313 s held to 6 GB, against 292 s with all it asks for.
"""

from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time
from typing import Any, Callable, Dict, Optional, Sequence, Tuple

#: Seconds between two readings. The compiler holds its peak for tens of
#: seconds, and one reading costs a few milliseconds.
EVERY_SECONDS = 2.0

#: The share of the runner's memory from which the notice becomes a warning.
#: A build at nine tenths has about ten days left at one percent a day, and
#: then the runner's swap.
WARN_AT = 0.90

#: Swap in use, in bytes, from which it is a warning whatever the share: a
#: build that swaps has already run out of memory and is paying for it in time.
WARN_SWAP = 512 * 1024 * 1024

GB = 1024 ** 3

#: The swap `watch` adds on a gate runner, and the disk it leaves for the build.
SWAP_FILE = Path("/mnt/build-swap")
SWAP_BYTES = 8 * GB
LEAVE_ON_DISK = 8 * GB


def add_swap(place: Path = SWAP_FILE, run: Callable[..., Any] = subprocess.run) -> bool:
    """Give a gate runner SWAP_BYTES more swap. False, and no harm, where it cannot."""
    if os.environ.get("GITHUB_ACTIONS") != "true":
        return False  # somebody's own machine
    try:
        if shutil.disk_usage(place.parent).free < SWAP_BYTES + LEAVE_ON_DISK:
            return False
        for command in (["fallocate", "-l", str(SWAP_BYTES)], ["chmod", "600"], ["mkswap"], ["swapon"]):
            done = run(["sudo", "-n", *command, str(place)], stdin=subprocess.DEVNULL,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)
            if done.returncode != 0:
                return False
    except (OSError, subprocess.SubprocessError):
        return False
    return True


def memory_now(meminfo: str) -> Dict[str, int]:
    """The four numbers of `/proc/meminfo` this needs, in bytes."""
    wanted = {"MemTotal": "total", "MemAvailable": "available",
              "SwapTotal": "swap_total", "SwapFree": "swap_free"}
    found: Dict[str, int] = {}
    for line in meminfo.splitlines():
        name, _, rest = line.partition(":")
        fields = rest.split()
        if name in wanted and fields and fields[0].isdigit():
            found[wanted[name]] = int(fields[0]) * 1024
    return found


def largest_process(proc: Path, page: int) -> Tuple[int, str]:
    """The resident size of the largest process, in bytes, and its name."""
    most, name = 0, ""
    try:
        entries = [entry for entry in os.listdir(proc) if entry.isdigit()]
    except OSError:
        return most, name
    for entry in entries:
        try:
            resident = int((proc / entry / "statm").read_text().split()[1]) * page
            if resident > most:
                most, name = resident, (proc / entry / "comm").read_text().strip()
        except (OSError, ValueError, IndexError):
            continue  # the process ended between the listing and the read
    return most, name


def take(state: Dict[str, Any], proc: Path, page: int, elapsed: float) -> Dict[str, Any]:
    """Fold one reading of `proc` into `state`."""
    try:
        now = memory_now((proc / "meminfo").read_text())
    except OSError:
        now = {}
    if "total" in now and "available" in now:
        state["total"] = now["total"]
        used = now["total"] - now["available"]
        if used > state.get("used", -1):
            state["used"], state["used_at"] = used, round(elapsed)
    if "swap_total" in now and "swap_free" in now:
        state["swap_total"] = now["swap_total"]
        state["swap"] = max(state.get("swap", 0), now["swap_total"] - now["swap_free"])
    resident, name = largest_process(proc, page)
    if resident > state.get("largest", -1):
        state["largest"], state["largest_name"] = resident, name
    state["readings"] = state.get("readings", 0) + 1
    return state


def keep(path: Path, state: Dict[str, Any]) -> None:
    """Write `state` so that a reader never finds half of it."""
    partial = path.with_name(path.name + ".part")
    partial.write_text(json.dumps(state))
    os.replace(partial, path)


def watch(path: Path, proc: Path = Path("/proc"), readings: Optional[int] = None) -> int:
    """Read until killed (the runner ends it with the job), or `readings` times."""
    page = os.sysconf("SC_PAGE_SIZE")
    state: Dict[str, Any] = {}
    start = time.monotonic()
    while readings is None or state.get("readings", 0) < readings:
        if state:
            time.sleep(EVERY_SECONDS)
        keep(path, take(state, proc, page, time.monotonic() - start))
    return 0


def gigabytes(size: int) -> str:
    return f"{size / GB:.1f} GB"


def sentence(state: Dict[str, Any]) -> Optional[str]:
    """What `watch` found, in one line; ``None`` when it found nothing usable."""
    total, used = state.get("total"), state.get("used")
    if not isinstance(total, int) or not isinstance(used, int) or total <= 0:
        return None
    minutes, seconds = divmod(int(state.get("used_at", 0)), 60)
    said = (
        f"this job used at most {gigabytes(used)} of its runner's {gigabytes(total)} "
        f"of memory ({100 * used / total:.0f}%), {minutes} min {seconds:02d} s in"
    )
    if state.get("largest_name"):
        said += (f"; the largest process was {state['largest_name']}, "
                 f"at {gigabytes(int(state.get('largest', 0)))}")
    if state.get("swap_total"):
        said += (f"; swap: {gigabytes(int(state.get('swap', 0)))} "
                 f"of {gigabytes(int(state['swap_total']))} used")
    return said


def too_close(state: Dict[str, Any]) -> bool:
    """Whether the job came close enough to its runner's memory to say so."""
    return (state["used"] >= WARN_AT * state["total"]
            or int(state.get("swap", 0)) >= WARN_SWAP)


def report(path: Path) -> int:
    """Print what was measured, and pin it to the job. Always 0."""
    try:
        state = json.loads(path.read_text())
        said = sentence(state) if isinstance(state, dict) else None
    except (OSError, ValueError):
        said = None
    if said is None:
        print(f"memory: not measured ({path.name} holds no reading)")
        return 0
    print(f"memory: {said}")
    if too_close(state):
        print(
            "::warning title=This build is close to its runner's memory::"
            f"{said}. When the build no longer fits, the compiler is killed "
            "(signal: 9, SIGKILL) on every pull request at once, whatever each one "
            "changes. Its memory follows the size of the crate: "
            "tools/ci_peak_memory.py says what was measured."
        )
    else:
        print(f"::notice title=Peak memory::{said}")
    return 0


def main(argv: Sequence[str]) -> int:
    if len(argv) != 2 or argv[0] not in {"watch", "report"}:
        print("usage: ci_peak_memory.py {watch|report} FILE", file=sys.stderr)
        return 2
    if argv[0] == "watch":
        add_swap()
        return watch(Path(argv[1]))
    return report(Path(argv[1]))


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
