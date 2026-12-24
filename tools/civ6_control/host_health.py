#!/usr/bin/env python3
"""A host fault that no relaunch can fix: macOS stops showing the harness its game.

★★★★★ THE LANE STALLED FOR HOURS ON A HOST THAT ONLY A RESTART COULD FIX.

Every few weeks this Mac's LaunchServices / WindowServer stops registering new
apps. Civilization VI still launches and draws its main menu: CoreGraphics lists
its 1634x1084 window on screen. But System Events, which the harness uses to
find, place, click and quit the game, no longer knows the process at all
(``Can't get process "Civ6_Exe_Child"``), and a relaunched System Events sits
suspended at launch (``-2741`` / ``-600``). The game logs ``NSXPCSharedListener
... com.apple.view-bridge`` errors every ten seconds from its first second.

What the lane did with that, before this module existed:

* setup waited out sixteen "no game window yet" probes (~6 min) and reported
  "could not start a game from the main menu";
* the menu quit needs System Events, the SIGTERM after it was ignored, and the
  game was correctly never SIGKILLed, so it stayed up holding the seat;
* the supervisor retried the graceful quit every ~105 s, for hours.

Measured: 2026-09-27 (~6 h), 2026-10-15/16 (~20 h), 2026-10-27 (~8 h) and
2026-11-04 (01:54Z on). The 10-16 log carries the same System Events ``-2741``
syntax error, and 10-16 and 10-27 ended only when the Mac was restarted. On
11-04 user-level recovery was tried and failed: restarting System Events or
CoreServicesUIAgent does not help, and a test Calculator launch also stayed
suspended.

So the harness now names the fault after three probes (about a minute), records
it here, and stops the child it launched. The supervisor reads this marker
before every launch and holds the lane instead of orphaning another game. The
marker stamps the boot it was written in: a restart clears it, and so does a
later game that configures. It also allows one retry an hour, in case the host
recovers by itself.

★★★★★ AND A HOST TOO SLOW TO PLAY IS HELD THE SAME WAY, BY MEASUREMENT.

2026-12-12: this Mac was left on a 30 W power adapter. Its battery fell from
100% to 5% in 56 minutes under load (05:19Z to 06:15Z), then sat at 4-7% on
that adapter for the rest of the day. macOS then stopped using the fast cores
(five of six idle, the other thirteen at 100%, load average 150 to 245) and an
ordinary thread got a tenth of a core. Nothing said so. What the lane showed
instead, over seven hours:

* release builds went from 10 minutes to 194 (and the supervisor rebuilt
  forever, #7114, #7140, then lost a finished build to the ladder watchdog,
  #7155);
* the harness's screenshots took 2.6 s where they take 0.18 s, and setup took
  26 minutes where it takes 46 seconds;
* the one game that did launch had its first rival turn run past the mod's
  30 s `ai_phase_stall` limit and was restarted at turn 1, recorded as a
  `killed` Deity attempt.

The last healthy games ran at a load average of 5 to 21 with no stall; the
stalls began at 25 to 38. So before every launch the lane now measures what a
game needs, the share of one core an ordinary thread gets (`core_share`), and
holds below `SPEED_FLOOR`, naming the power adapter and the battery beside it
(`power`). Nothing is recorded: the next cycle measures again, so games resume
by themselves the moment the host can play.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

MARKER = Path(os.environ.get("CIVVIS_HOST_FAULT_MARKER",
                             str(Path.home() / ".civvis-host-needs-restart")))

#: One relaunch an hour tests whether the host has recovered without a restart.
#: On a host that has not, that relaunch costs about two minutes and one child
#: stopped before it hosted a game.
RETRY_AFTER_S = 3600.0

#: Words in the System Events error that mean the harness lacks a privacy
#: grant, not that LaunchServices is wedged. A restart does not fix these.
PERMISSION_WORDS = ("assistive access", "-25211", "-1743", "not authorized",
                    "not allowed")


#: The share of one core an ordinary thread must get for a game to be played.
#: The rivals' turns took 8 s at the 99th percentile and 14 s at most across
#: 3,906 phases (see `AiPhaseStallSeconds` in the control mod), and the mod
#: calls one stalled at 30 s. At a third of a core the 99th percentile is
#: 24 s. `CIVVIS_HOST_SPEED_FLOOR=0` turns the measurement off.
SPEED_FLOOR = float(os.environ.get("CIVVIS_HOST_SPEED_FLOOR", "0.33"))

#: Load per core above which no game is started, and above which one is warned
#: about: 40 and 25 on this 18-core Mac.
#:
#: ⚠ THE SHARE ABOVE DOES NOT SEE THIS. Civ VI's workers wait for each other in
#: `sched_yield`, and macOS runs a yielding thread at priority 0, at any nice
#: level: they get a core only when nothing else wants one. An ordinary thread
#: still read 35% to 49% on 2026-12-23 at a load of 75 to 110, so two games were
#: launched. One was at turn 5 after nine minutes; the other never left the
#: loading screen, in front, at nice 0. The healthy games of the day before ran
#: at a mean load of 7 and 11 (26 at most), and on 12-12 the stalls began at 25
#: to 38. `CIVVIS_HOST_LOAD_CEILING=0` turns this off.
LOAD_CEILING = float(os.environ.get("CIVVIS_HOST_LOAD_CEILING", "2.23"))
LOAD_WARNING = 1.39

#: How long one measurement spins, and how many are tried before holding. The
#: best of them is what counts: one busy instant is not a slow host.
SPEED_PROBE_S = 0.5
SPEED_PROBES = 3

#: An adapter under this many watts cannot carry a MacBook Pro under load: the
#: battery makes up the difference until it is empty.
SMALL_ADAPTER_W = 60


def core_share(seconds: float = SPEED_PROBE_S, clock=time.monotonic,
               cpu=time.process_time) -> float:
    """The share of one core a busy loop in this process gets, 0.0 to about 1.0.

    The process inherits the supervisor's priority, which is the game's, so
    this is what one thread of the game would get right now.
    """
    began, used = clock(), cpu()
    while clock() - began < seconds:
        pass
    wall = clock() - began
    return (cpu() - used) / wall if wall > 0 else 1.0


def power(runner=None) -> dict:
    """What `pmset` says of the power this Mac runs on; empty where it cannot say.

    `watts` is the adapter's rating, `source` is "AC Power" or "Battery Power",
    `percent` the battery's charge and `state` what it is doing ("charging",
    "discharging", "charged", ...).
    """
    runner = runner or subprocess.run

    def said(*argv: str) -> str:
        try:
            return runner(list(argv), capture_output=True, text=True, timeout=5).stdout or ""
        except (OSError, subprocess.SubprocessError):
            return ""

    found: dict = {}
    watts = re.search(r"Wattage\s*=\s*(\d+)\s*W", said("pmset", "-g", "ac"))
    if watts:
        found["watts"] = int(watts.group(1))
    battery = said("pmset", "-g", "batt")
    source = re.search(r"Now drawing from '([^']+)'", battery)
    if source:
        found["source"] = source.group(1)
    charge = re.search(r"(\d+)%;\s*([^;]+);", battery)
    if charge:
        found["percent"] = int(charge.group(1))
        found["state"] = charge.group(2).strip()
    return found


def describe_power(found: dict) -> str:
    """One clause for the hold line, or "" when the host said nothing."""
    parts = []
    if found.get("source") == "Battery Power":
        parts.append("on battery")
    elif "watts" in found:
        parts.append(f"on a {found['watts']} W adapter")
    elif found.get("source"):
        parts.append(f"on {found['source']}")
    if "percent" in found:
        parts.append(f"battery {found['percent']}% {found.get('state', '')}".rstrip())
    return ", ".join(parts)


def speed_remedy(found: dict) -> str:
    """What makes this host fast again, judged from its power."""
    if found.get("source") == "Battery Power":
        return "plug this Mac in to the charger it shipped with"
    if found.get("watts", SMALL_ADAPTER_W) < SMALL_ADAPTER_W:
        return (f"a {found['watts']} W adapter cannot carry this Mac under load: plug "
                "in the charger it shipped with")
    return ("lower the load on this host (`uptime`, then what is running): the "
            "game cannot get a core")


def too_slow(floor: float | None = None, probes: int = SPEED_PROBES, share=core_share,
             powered=power) -> str | None:
    """Why this host cannot play a game right now, or None when it can.

    The best of `probes` measurements must reach `floor`. Nothing is recorded:
    a host that speeds up plays at the next cycle.
    """
    floor = SPEED_FLOOR if floor is None else floor
    if floor <= 0:
        return None
    best = 0.0
    for _ in range(max(1, probes)):
        best = max(best, share())
        if best >= floor:
            return None
    found = powered()
    drawn = describe_power(found)
    return (f"this host is too slow to play: an ordinary thread gets {best:.0%} of a "
            f"core at best, and under {floor:.0%} the rivals' turns outlast the 30 s "
            f"stall limit"
            + (f". It is {drawn}" if drawn else "")
            + f". Fix: {speed_remedy(found)}. Games resume by themselves once it is fixed.")


def load_now() -> tuple[float, int] | None:
    """The load to judge this host by and its cores, or None where unknown.

    The lower of the 1 and 5 minute averages: a load that has just begun or has
    just ended is not a busy host.
    """
    try:
        return min(os.getloadavg()[:2]), os.cpu_count() or 1
    except (AttributeError, OSError):
        return None


def too_busy(ceiling: float | None = None, load=load_now) -> str | None:
    """Why this host is too busy to start a game, or None when it is not."""
    ceiling = LOAD_CEILING if ceiling is None else ceiling
    found = load() if ceiling > 0 else None
    if found is None or found[0] <= ceiling * found[1]:
        return None
    return (f"this host is too busy to play: its load is {found[0]:.0f} on {found[1]} "
            f"cores, and above {ceiling * found[1]:.0f} Civ VI's worker threads get no "
            "core (they yield, and macOS runs a yielding thread last at any nice "
            "level). Fix: stop builds and simulations on this host (`uptime`, then "
            "what is running). Games resume by themselves once it is fixed.")


def busy_warning(load=load_now) -> str | None:
    """A load a game may still be played at, but slowly, or None."""
    found = load()
    if found is None or found[0] <= LOAD_WARNING * found[1]:
        return None
    return (f"the load is {found[0]:.0f} on {found[1]} cores; games stalled at 25 to 38 "
            f"on 18 cores, and none is started above {LOAD_CEILING * found[1]:.0f}")


def boot_time() -> int | None:
    """This boot's start, in epoch seconds, or None when the host cannot say."""
    try:
        out = subprocess.run(["sysctl", "-n", "kern.boottime"], capture_output=True,
                             text=True, timeout=5).stdout
    except (OSError, subprocess.SubprocessError):
        return None
    match = re.search(r"\bsec\s*=\s*(\d+)", out or "")
    return int(match.group(1)) if match else None


def remedy(evidence: str) -> str:
    """What fixes this fault, judged from the System Events error it carries."""
    lowered = evidence.lower()
    if any(word in lowered for word in PERMISSION_WORDS):
        return ("System Settings > Privacy & Security: allow the terminal that runs "
                "the lane under Accessibility and Automation")
    return ("restart this Mac. LaunchServices has stopped registering new apps, "
            "and a restart is the only cure seen so far (10-16, 10-27, 11-04)")


def record(evidence: str, tag: str | None = None, now: float | None = None,
           path: Path | None = None) -> dict:
    """Write the marker for a fault seen in this boot. Returns what was written."""
    path = path or MARKER
    now = time.time() if now is None else now
    data = {
        "boot": boot_time(),
        "detected_utc": datetime.fromtimestamp(now, timezone.utc).strftime(
            "%Y-%m-%dT%H:%M:%SZ"),
        "retry_after": now + RETRY_AFTER_S,
        "tag": tag,
        "evidence": evidence,
        "remedy": remedy(evidence),
    }
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_text(json.dumps(data, indent=2) + "\n")
    temporary.replace(path)
    return data


def read(path: Path | None = None) -> dict | None:
    try:
        data = json.loads((path or MARKER).read_text())
    except (OSError, ValueError):
        return None
    return data if isinstance(data, dict) else None


def clear(path: Path | None = None) -> bool:
    """Remove the marker. True when there was one."""
    try:
        (path or MARKER).unlink()
    except FileNotFoundError:
        return False
    return True


def describe(data: dict) -> str:
    return (f"since {data.get('detected_utc', '?')} ({data.get('tag') or 'no run tag'}) "
            f"{data.get('evidence', 'the harness could not see the game')}. "
            f"Fix: {data.get('remedy') or remedy(str(data.get('evidence', '')))}. "
            "Games resume by themselves once it is fixed.")


def current(path: Path | None = None) -> dict | None:
    """The recorded fault if it was seen in this boot. An older one is removed:
    the restart since then was the fix."""
    data = read(path)
    if data is None:
        return None
    boot = boot_time()
    if boot is not None and data.get("boot") not in (None, boot):
        clear(path)
        return None
    return data


def hold(now: float | None = None, path: Path | None = None) -> str | None:
    """Why the lane must not launch now, or None when it may.

    A marker from an earlier boot is stale, because the restart was the fix, so
    it is removed. A marker whose hour is up lets one launch through. That
    launch rewrites the marker if the fault is still there and clears it if a
    game configures.
    """
    data = current(path)
    if data is None:
        return None
    now = time.time() if now is None else now
    try:
        retry_after = float(data.get("retry_after", 0))
    except (TypeError, ValueError):
        retry_after = 0.0
    if now >= retry_after:
        return None
    return describe(data)


def main(argv: list[str] | None = None) -> int:
    import argparse

    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--hold", action="store_true",
                        help="print why the lane must wait; exit 0 to hold, 1 to launch")
    action.add_argument("--show", action="store_true",
                        help="print the recorded fault, or why the host is too slow to "
                             "play; exit 0 when there is one")
    action.add_argument("--speed", action="store_true",
                        help="print the share of a core an ordinary thread gets, the "
                             "power this Mac runs on and a load too high for a game; "
                             "exit 0 when a game can be played")
    action.add_argument("--clear", action="store_true", help="remove the marker")
    args = parser.parse_args(argv)
    if args.hold:
        reason = hold() or too_slow() or too_busy()
        if reason is None:
            return 1
        print(reason)
        return 0
    if args.show:
        data = current()
        reason = describe(data) if data is not None else too_slow() or too_busy()
        if reason is None:
            return 1
        print(reason)
        return 0
    if args.speed:
        best = max(core_share() for _ in range(SPEED_PROBES))
        drawn = describe_power(power())
        print(f"an ordinary thread gets {best:.0%} of a core (a game needs "
              f"{SPEED_FLOOR:.0%})" + (f"; this Mac is {drawn}" if drawn else ""))
        busy = too_busy()
        if busy or busy_warning():
            print(busy or busy_warning())
        return 0 if busy is None and (SPEED_FLOOR <= 0 or best >= SPEED_FLOOR) else 1
    print("cleared" if clear() else "no marker")
    return 0


if __name__ == "__main__":
    sys.exit(main())
