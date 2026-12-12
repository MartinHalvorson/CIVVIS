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
game needs, the share of one core an ordinary thread gets, two ways: a busy
loop in this process (`core_share`) and what the load average leaves a thread
(`load_share`). Below `SPEED_FLOOR` on either it holds, naming the power
adapter and the battery beside it (`power`). Nothing is recorded: the next
cycle measures again, so games resume by themselves the moment the host can
play.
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


def load_share(load=os.getloadavg, cores=os.cpu_count) -> tuple[float, float, int] | None:
    """What the load average leaves one thread: `(share, load, cores)`, or None
    where the host cannot say.

    `load` is the lower of the one- and five-minute averages, so neither a
    burst at a game boundary nor a host that has just recovered is misread.
    `share` is `cores / load`, at most 1.0: what each runnable thread gets when
    the cores are divided evenly.

    ★ THE BUSY LOOP ALONE DID NOT HOLD THE LANE. `core_share` measures what
    one process gets at the moment it is asked. At 14:48Z on 2026-12-12, with
    the load average near 190 on 18 cores and every hand-run measurement
    between 9% and 19%, the supervisor's own `--hold` at a game boundary let
    a fourth game through. The load average is the whole host's, whoever
    asks and whenever: it was 5 to 21 through every healthy game and 151 to
    245 through the outage.
    """
    try:
        one, five, _ = load()
        count = cores() or 0
    except (OSError, ValueError, TypeError):
        return None
    if count <= 0:
        return None
    lower = min(one, five)
    return (1.0 if lower <= count else count / lower), lower, count


def too_slow(floor: float | None = None, probes: int = SPEED_PROBES, share=core_share,
             powered=power, loaded=load_share) -> str | None:
    """Why this host cannot play a game right now, or None when it can.

    Two measurements of the same thing, and either one holds: the best of
    `probes` busy loops, and what the load average leaves a thread
    (`load_share`). Nothing is recorded: a host that speeds up plays at the
    next cycle.
    """
    floor = SPEED_FLOOR if floor is None else floor
    if floor <= 0:
        return None
    best = 0.0
    for _ in range(max(1, probes)):
        best = max(best, share())
        if best >= floor:
            break
    spread = loaded()
    crowded = spread is not None and spread[0] < floor
    if best >= floor and not crowded:
        return None
    if crowded:
        left, load, cores = spread
        measured = (f"its load average is {load:.0f} on {cores} cores, which leaves a "
                    f"thread {left:.0%} of one (a busy loop here got {best:.0%})")
    else:
        measured = f"an ordinary thread gets {best:.0%} of a core at best"
    found = powered()
    drawn = describe_power(found)
    return (f"this host is too slow to play: {measured}, and under {floor:.0%} the "
            f"rivals' turns outlast the 30 s stall limit"
            + (f". It is {drawn}" if drawn else "")
            + f". Fix: {speed_remedy(found)}. Games resume by themselves once it is fixed.")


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
                        help="print the share of a core an ordinary thread gets and the "
                             "power this Mac runs on; exit 0 when a game can be played")
    action.add_argument("--clear", action="store_true", help="remove the marker")
    args = parser.parse_args(argv)
    if args.hold:
        reason = hold() or too_slow()
        if reason is None:
            return 1
        print(reason)
        return 0
    if args.show:
        data = current()
        reason = describe(data) if data is not None else too_slow()
        if reason is None:
            return 1
        print(reason)
        return 0
    if args.speed:
        best = max(core_share() for _ in range(SPEED_PROBES))
        spread = load_share()
        drawn = describe_power(power())
        print(f"an ordinary thread gets {best:.0%} of a core (a game needs "
              f"{SPEED_FLOOR:.0%})"
              + (f"; load average {spread[1]:.0f} on {spread[2]} cores leaves a thread "
                 f"{spread[0]:.0%}" if spread else "")
              + (f"; this Mac is {drawn}" if drawn else ""))
        slow = best < SPEED_FLOOR or (spread is not None and spread[0] < SPEED_FLOOR)
        return 0 if SPEED_FLOOR <= 0 or not slow else 1
    print("cleared" if clear() else "no marker")
    return 0


if __name__ == "__main__":
    sys.exit(main())
