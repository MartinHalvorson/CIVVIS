#!/usr/bin/env python3
"""Prove a published build actually plays, in a real browser.

A static bundle can be complete, well-formed, correctly typed and still dead:
a missing sprite atlas, a module served as the wrong MIME type, a route the
shim forgot. None of that shows up in a compile. So the gate on publishing is
this — serve the exact directory that will be deployed, open it in Chrome, and
watch the game play turns.

Two things make a browser check of CIVVIS lie if you let them:

* **Headless Chrome presents no frames, so it fires no `requestAnimationFrame`
  at all** unless something consumes them. The viewer's spectator loop *is* a
  rAF loop, so without `Page.startScreencast` and an ack for every frame the
  page simply parks and a working build reads as a hang.
* A page can boot, paint its whole chrome, and be showing nothing — every panel
  empty behind a plausible-looking screenshot. Turns advancing is the only
  evidence that the engine underneath is alive.

Dependency-free on purpose, like the rest of `tools/`: a WebSocket client small
enough to read is cheaper than a wheel to install on every machine that cuts a
build.

    ./beta/verify.py                     check ./beta/dist
    ./beta/verify.py --seconds 30        watch it for longer
"""

from __future__ import annotations

import argparse
import base64
import functools
import gzip
import hashlib
import http.server
import json
import os
import pathlib
import queue
import re
import shutil
import socket
import socketserver
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request

# Where Chrome is, on whichever machine is cutting the build.
#
# Builds get published from a Mac and checked from the Windows box that runs
# the spectator, so a single hard-coded path means the check simply does not
# run on one of them — and a check that silently does not run is worse than
# no check.
CHROME_CANDIDATES = [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    os.path.expandvars(r"%LOCALAPPDATA%\Google\Chrome\Application\chrome.exe"),
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
    # Edge is the same browser underneath and is on every Windows machine,
    # which Chrome is not: a laptop that has only Edge runs these checks too
    # (2026-12-05, the Windows on ARM laptop the lean page was measured on).
    # After every Chrome, so a machine that has both is checked as before.
    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
]


def find_chrome() -> str:
    """The browser the checks run in: `CIVVIS_TEST_CHROME` where it is set.
    On a Mac that plays the live game it has to be Chrome for Testing: the
    mirror's follower talks to the newest "Google Chrome", and sent the page
    of a check that had started one to the live game's address."""
    if os.environ.get("CIVVIS_TEST_CHROME"):
        return os.environ["CIVVIS_TEST_CHROME"]
    for candidate in CHROME_CANDIDATES:
        if candidate and pathlib.Path(candidate).exists():
            return candidate
    for name in ("google-chrome", "chromium", "chrome"):
        found = shutil.which(name)
        if found:
            return found
    return CHROME_CANDIDATES[0]


# Every cleanup this file promises happens in a ``finally``, and a ``finally``
# is a promise the operating system never co-signed: kill the checker — a
# harness timeout, a task kill, a closed session — and the headless Chrome it
# spawned keeps pumping animation frames forever. Twenty-six of them were once
# found on the Windows box sharing fifteen cores between them. A kill-on-close
# job object makes the OS itself the janitor: the browser's lifetime is tied
# to ours however we end, teardown code or none.
_JOBS: list = []  # job handles must outlive us; closing one is the kill

# macOS and Linux have no such object, and until 2026-11-29 a check killed
# there left its browser running just the same: four headless Chrome for
# Testing were found on the Mac after one to four days, 4 GB between them,
# one on a whole core, each with an icon of its own in the menu bar (the
# operator: "please invsetigate all the magnifying glassres appearing in the
# menu bar up top"). There a watchdog of its own session is the janitor: it
# waits for us or the child to end, and if we went first it ends the child,
# SIGTERM and then SIGKILL, so long as its pid is still that program's (a
# pid is handed out again once its process is gone). It polls once a
# second, and a child that ends first ends it.
_WATCH = r"""
parent=$1 child=$2 name=$3
while kill -0 "$parent" 2>/dev/null && kill -0 "$child" 2>/dev/null; do sleep 1; done
kill -0 "$parent" 2>/dev/null && exit 0
ours() { case "$(ps -o comm= -p "$child" 2>/dev/null)" in *"$name"*) return 0;; esac; return 1; }
ours || exit 0
kill "$child" 2>/dev/null
for _ in 1 2 3 4 5; do sleep 1; ours || exit 0; done
kill -9 "$child" 2>/dev/null
"""


def _watch(child: subprocess.Popen) -> int | None:
    """The watchdog that ends *child* if we die first (`_WATCH`), by its pid.
    It is started in the background by a shell that ends at once, so it is
    nobody's child of ours and no zombie of it waits on us once it is done."""
    program = child.args[0] if isinstance(child.args, (list, tuple)) else str(child.args).split()[0]
    # A process's name as `ps` gives it is its whole path on macOS and the
    # first fifteen characters of its file's name on Linux: both hold this.
    name = os.path.basename(str(program))[:15]
    start = '/bin/sh -c "$0" tether "$1" "$2" "$3" </dev/null >/dev/null 2>&1 & echo $!'
    try:
        said = subprocess.run(["/bin/sh", "-c", start, _WATCH, str(os.getpid()), str(child.pid), name],
                              stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=10,
                              start_new_session=True, close_fds=True).stdout.strip()
        return int(said) if said.isdigit() else None
    except (OSError, subprocess.SubprocessError):
        return None


def tether(child: subprocess.Popen) -> int | None:
    """Kill *child* the moment we die, however we die: by a kill-on-close job
    object on Windows, and elsewhere by a watchdog, whose pid is returned."""
    if sys.platform != "win32":
        return _watch(child)
    import ctypes

    class Basic(ctypes.Structure):
        _fields_ = [
            ("PerProcessUserTimeLimit", ctypes.c_int64),
            ("PerJobUserTimeLimit", ctypes.c_int64),
            ("LimitFlags", ctypes.c_uint32),
            ("MinimumWorkingSetSize", ctypes.c_size_t),
            ("MaximumWorkingSetSize", ctypes.c_size_t),
            ("ActiveProcessLimit", ctypes.c_uint32),
            ("Affinity", ctypes.c_size_t),
            ("PriorityClass", ctypes.c_uint32),
            ("SchedulingClass", ctypes.c_uint32),
        ]

    class Io(ctypes.Structure):
        _fields_ = [(field, ctypes.c_uint64) for field in (
            "ReadOperationCount", "WriteOperationCount", "OtherOperationCount",
            "ReadTransferCount", "WriteTransferCount", "OtherTransferCount",
        )]

    class Extended(ctypes.Structure):
        _fields_ = [
            ("BasicLimitInformation", Basic),
            ("IoInfo", Io),
            ("ProcessMemoryLimit", ctypes.c_size_t),
            ("JobMemoryLimit", ctypes.c_size_t),
            ("PeakProcessMemoryUsed", ctypes.c_size_t),
            ("PeakJobMemoryUsed", ctypes.c_size_t),
        ]

    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    job = kernel32.CreateJobObjectW(None, None)
    if not job:
        return
    limits = Extended()
    limits.BasicLimitInformation.LimitFlags = 0x2000  # KILL_ON_JOB_CLOSE
    assigned = kernel32.SetInformationJobObject(
        job, 9, ctypes.byref(limits), ctypes.sizeof(limits)
    ) and kernel32.AssignProcessToJobObject(job, int(child._handle))
    if assigned:
        _JOBS.append(job)
    else:
        kernel32.CloseHandle(job)
    return None


def fresh_profile(prefix: str) -> str:
    """A throwaway browser profile, minus the wreckage of dead runs.

    The ``shutil.rmtree`` in the ``finally`` has the same blind spot as the
    ``terminate`` beside it: a hard-killed run leaves its profile behind, a
    few hundred megabytes each. Anything under this prefix untouched for a
    day belongs to no live check — with ``tether`` its Chrome is already
    gone — so each run starts by burying the previous casualties.
    """
    temp = pathlib.Path(tempfile.gettempdir())
    cutoff = time.time() - 24 * 3600
    for stale in temp.glob(prefix + "*"):
        try:
            if stale.is_dir() and stale.stat().st_mtime < cutoff:
                shutil.rmtree(stale, ignore_errors=True)
        except OSError:
            pass
    return tempfile.mkdtemp(prefix=prefix)


# The site is two whole sets of pages: the promoted stable lane at the root
# and the automatic head lane under /test, each one revision's site and
# nothing else — viewer, landing page, the pages of Charts/, downloads page.
# Each lane is checked separately (`--mount root` / `--mount test`) because
# they are different builds from different commits, and a deploy that works
# in one lane and not the other is exactly the mistake worth catching.
#
# The pages a lane can carry beside its viewer, each with the bytes that prove
# the page answering at its address is that page: the home page by its small,
# fixed utility nav (a more durable marker than a label that is part of the
# page's editorial design), the pages `beta/publish.sh` fills by the slot it
# fills, the downloads page by the release links that are its whole job.
#
# A page is named here by its address in the lane, which follows its name in
# the site list (operator 2026-11-23: "clean up the URL please. standardized.
# please remove research from the url"): the pages of Charts/ under charts/,
# Tournaments among them since 2026-12-20, at charts/tournaments (at
# tournaments until then, but for 2026-11-23 to 2026-11-24, when it was
# named Auto-Tourneys and at auto-tourneys, and 2026-11-25 to 2026-11-26,
# when it was named Experiments and at experiments), Civ AI Interpretability at
# charts/civ-ai-interpretability (at charts/ai-interpretability until it took
# that name on 2026-11-24).
PAGES = {
    "home": b'aria-label="CIVVIS links"',
    "charts/tournaments": b'id="tournaments-data"',
    "charts/win-analytics": b'id="research-data"',
    "charts/elo-rankings": b'id="elo-data"',
    "charts/civ-analytics": b'id="civ-data"',
    "charts/civvis-performance": b'id="performance-data"',
    "charts/civ-ai-interpretability": b'id="interpretability-data"',
    # Not main's since 2026-12-04 (`RETIRED`), still a pinned revision's.
    "charts/ai-insights": b'id="insights-data"',
    # Its figures arrive in the slots of the pages its charts came from, so it
    # is known by its own record of where each chart came from instead.
    "charts/unreviewed-gen-ai-charts": b'id="random-moved"',
    "charts/project-chronology": b'id="chronology-data"',
    "charts/general": b'id="gen-record"',
    # The setup steps: its tabs, Windows and Mac, by the row's own name.
    "battle-civvis-ai-in-civ-6": b'aria-label="Your computer"',
    "download": b"releases/latest/download/",
}

# Pages main no longer has that a lane pinned to an older revision still
# carries, and links from its own pages: AI Insights, whose one chart moved to
# Unreviewed Gen AI Charts on 2026-12-04 (operator: "move ai inishgt chart into
# unreviewed gen ai charts. scra the title and notes"), and which left the tree
# with nothing on it. The test lane, main's, is published without it, and
# its address answers 404 there as any page a lane does not carry does; the
# front page keeps it until a promotion brings a revision without it. Once no
# lane can be pinned to a revision that has it, its entry in `PAGES` and here
# can go.
RETIRED = {"charts/ai-insights"}

# Where four of them answered until 2026-11-23, and where each is now. A lane
# is one revision's site, and a page says in its own revision where it lives
# (`address` in `beta/publish.sh`), so a lane pinned to a revision from before
# the move carries these pages at the addresses on the left: the front page,
# until the move is promoted. In a lane that has the page at its new address
# the old one forwards to it (`MOVED` in `beta/_worker.js`, which a test holds
# to this table).
#
# Each line is one move. A page that has moved twice has two: AI
# Interpretability went from interpretability to charts/ai-interpretability
# with the others, and on 2026-11-24 took the name Civ AI Interpretability
# (operator: "please change AI interpretability to "Civ AI
# Interpretability"") and the address that goes with it. Tournaments went
# to auto-tourneys and back, and on 2026-11-25 took the name Experiments
# (operator: "rename tournaments to experiments") and the address that goes
# with it, and on 2026-11-26 went back again (operator: "change experiments
# back to tournaments"; `BETWEEN`), and on 2026-12-20 became a page of
# Charts/ (operator: "lets move tournaments under charts/") and went to
# charts/tournaments. An address is followed move by move
# (`moves_from`) to wherever a lane has the page.
FORMER = {
    "experiments": "tournaments",
    "auto-tourneys": "tournaments",
    "tournaments": "charts/tournaments",
    "research": "charts/win-analytics",
    "performance": "charts/civvis-performance",
    "interpretability": "charts/ai-interpretability",
    "charts/ai-interpretability": "charts/civ-ai-interpretability",
    # Random AI Charts, named Unreviewed Gen AI Charts on 2026-11-27 (operator:
    # "change random ai charts to unreviewed gen AI charts").
    "charts/random-ai-charts": "charts/unreviewed-gen-ai-charts",
}

# A page that went back to an address it had left, by that address, and the
# addresses it had in between (Tournaments, at auto-tourneys from 2026-11-23
# to 2026-11-24 while it was named Auto-Tourneys, and at experiments from
# 2026-11-25 to 2026-11-26 while it was named Experiments). A lane pinned to
# a revision from in between carries the page at the address it had then,
# and the address it went back to forwards to it (`BETWEEN` in
# `beta/_worker.js`, which a test holds to this table). It is asked of every
# address on the way an address's moves take, the address itself first, once
# the lane has the page at none of them.
BETWEEN = {
    "tournaments": ["auto-tourneys", "experiments"],
}


def moves_from(address: str) -> list:
    """Where the page at an address went from there, move by move, in order."""
    went = []
    while address in FORMER and FORMER[address] not in went:
        address = FORMER[address]
        went.append(address)
    return went


def ahead_problem(page: str) -> str | None:
    """Why a published viewer's simulator pages would not get their own
    script early, or get it twice; `None` when they would get it once.

    Those pages run one script more before their first frame, which the
    page's loader writes a tag for at the end of the page
    (`data-lazy-script`). A page whose head script asks for it up there is
    given its address (`civvis-script-ahead`, beta/publish.sh), and it has to
    be the address the tag asks for, version and all: any other is a second
    download of 110 KB on the pages that wait for it. A page from before its
    head script asked has neither, and is as it was published."""
    reads = 'meta[name="civvis-script-ahead"]' in page
    given = re.findall(r'<meta name="civvis-script-ahead" content="([^"]*)">', page)
    if not reads:
        return "the published viewer is given a script to ask for early that it never reads" if given else None
    lazy = re.findall(r'<script data-lazy-script="([^"]*)">', page)
    if len(lazy) != 1 or len(given) != 1:
        return "the published viewer's head is not given the one script its simulator pages run before their first frame"
    if given[0] != lazy[0]:
        return f"the published viewer's head asks for {given[0]} and its loader for {lazy[0]}: one script, twice"
    if not re.fullmatch(r"assets/[^\"?#]+\.js\?v=[0-9a-f]{64}", lazy[0]):
        return f"the published viewer's simulator pages ask for {lazy[0]}, which is not a content-versioned script"
    if page.index(given[0]) > page.index('meta[name="civvis-script-ahead"]'):
        return "the published viewer's head script runs before the address it reads is in the page"
    return None


def sheets_problem(timing: dict | None) -> str | None:
    """Why a first visit's picture sheets did not wait for its world's file,
    or `None`: `timing` is, in the page's own milliseconds, when the world's
    file was in (`world`) and when each sheet was asked for (`sheets`).

    The first frame cannot be drawn without the world's file, and over
    HTTP/3 a server shares a line among everything asked for at one
    priority, so a sheet asked for while the file is on its way is sent
    beside it (`FIRST_FRAME_SHEETS` in web/assets/app.js)."""
    if not timing or not isinstance(timing.get("world"), (int, float)):
        return "a first visit with its engine held back was sent no world's file of the bank"
    sheets = [asked for asked in timing.get("sheets") or [] if isinstance(asked, (int, float))]
    if not sheets:
        return "a first visit with its engine held back asked for none of its first frame's picture sheets"
    early = [asked for asked in sheets if asked < timing["world"]]
    if early:
        return (
            f"a first visit asked for {len(early)} of its first frame's {len(sheets)} picture sheets "
            f"while its world's file was still on its way (at {min(early):.0f} ms, the file in at {timing['world']:.0f} ms)")
    return None


def recording_problem(bank: dict, on_disk) -> str | None:
    """Why a lane's bank is not one a build may publish since 2026-12-09, or
    `None`: it names, or its folder holds, a recording of a world's turns.

    A build bakes where each world starts so that a first visit has it to
    draw while its engine comes down. From 2026-12-06 it also recorded each
    world's first thirty-two turns, and the page showed those in the
    engine's place; the operator had that out (2026-12-09: "we don't want a
    recording. we want the simulation to start immediately and be blazingly
    fast, but nothing from a precomputed recording"). A shim from those
    days hands over any recording its bank names, so a bank that names one
    is refused whatever the shim, and so is a file of one left beside it."""
    named = [what for what, world in [("its first visit", bank), *(
        (f"its {mode} page", world) for mode, world in (bank.get("modes") or {}).items())]
        if isinstance(world, dict) and world.get("turns")]
    if named:
        return (
            f"the published shim's bank names a recording of a world's turns for {' and '.join(named)}: "
            "every turn a page shows is one its own engine played")
    files = sorted(name for name in on_disk if ".turns." in name)
    if files:
        return (
            f"the lane carries {len(files)} files of a world's recorded turns ({files[0]}): "
            "every turn a page shows is one its own engine played")
    return None


def held_back_reading_js(marker: str) -> str:
    """The script that reads what a page says of itself on a visit made with
    its engine held back, or `null` while the page at the address that
    holds `marker` has no shim yet: what `still_problem` is given."""
    return (
        f"(() => {{ const r = location.search.includes({json.dumps(marker)}) && window.__civvisBeta; "
        "if (!r) return null; "
        "const note = document.getElementById('civvis-engine-note'); "
        "const held = (value) => typeof value === 'boolean' ? value : null; "
        "return {ready: !!r.ready, error: r.error, turns: r.turns || 0, lastTurn: r.lastTurn || 0, "
        "played: r.played || {}, opening: r.opening || {}, presetError: r.presetError || null, "
        "awaited: held(window.CIVVIS_ENGINE_AWAITED), loading: held(window.CIVVIS_ENGINE_LOADING), "
        "note: note ? note.textContent : null, "
        "recordings: performance.getEntriesByType('resource')"
        ".filter((entry) => /\\.turns\\./.test(entry.name)).length}; })()")


def still_problem(drawn: dict, later: dict, what: str, *, noted: bool) -> str | None:
    """Why `what` did not stand still while it had no engine, or `None`.

    `drawn` is what the page said of itself once it had drawn its world from
    the bank, its engine held back, and `later` what it said
    `STILL_SECONDS` on, the engine still held back: how many turns it had
    been handed and the last of them (`turns`, `lastTurn`: every answer the
    shim gives a page is counted there, whoever made it), what a shim that
    played recordings says it played (`played`), how many files of recorded
    turns the page asked for (`recordings`), whether its stopwatch and its
    globe are held (`awaited`, `loading`: `None` on a shim that holds
    neither), and what the note at the centre of the screen says (`note`).
    `noted` is whether this shim puts that note up.

    A page with no engine has nobody to play its world: a turn it is shown
    then is a recording's."""
    if not later or not drawn:
        return f"with its engine held back {what} could not be read"
    if later.get("ready"):
        return f"{what}'s engine was in while it was being held back: the visit says nothing of a world with no engine"
    shown = (later.get("played") or {}).get("turns", 0)
    if (later.get("turns", 0) > drawn.get("turns", 0) or later.get("lastTurn") != drawn.get("lastTurn") or shown):
        return (
            f"with its engine held back {what} was shown turns no engine of its own had played "
            f"(turn {drawn.get('lastTurn')} when its world was drawn, turn {later.get('lastTurn')} "
            f"{STILL_SECONDS:g} s on" + (f", {shown} of them from a recording" if shown else "") + ")")
    if later.get("recordings"):
        return f"with its engine held back {what} asked for {later['recordings']} files of recorded turns"
    note = later.get("note")
    if note and "record" in note.lower():
        return f"with its engine held back {what} says its turns are from a recording ({note!r})"
    if later.get("awaited") is False:
        return f"with its engine held back {what} started its stopwatch: nothing is playing its world"
    if later.get("loading") is False:
        return f"with its engine held back {what} let its world turn, which it holds still for an engine to load"
    if noted and "Loading the game engine" not in (note or ""):
        return (
            f"with its engine held back {what} stood still for {STILL_SECONDS:g} s and did not say why "
            f"(the note at the centre of its screen: {note!r})")
    return None


def page_at(address: str) -> str:
    """The page an address is, by its present address."""
    return (moves_from(address) or [address])[-1]


def left_by(name: str) -> list:
    """The addresses a page has left, the one it left last first."""
    led = [old for old in FORMER if old != name and page_at(old) == name]
    return sorted(led, key=lambda old: len(moves_from(old)))


def forwards_to(address: str, carried: list):
    """Where an address a lane does not carry forwards in it, as the router
    does: to the first address the lane has the page at, following its moves,
    or else, from an address on the way (the address itself first), to one
    the page had in between two stays there."""
    went = moves_from(address)
    onward = next((now for now in went if now in carried), None)
    if onward is not None:
        return onward
    back = next((stop for stop in (address, *went) if stop in BETWEEN), None)
    return next((away for away in BETWEEN.get(back, ()) if away in carried), None)


def first_address(name: str) -> str:
    """The address a page had first: the one it left first, unless that was
    only where it was in between two stays at another, which is then the one."""
    first = (left_by(name) or [name])[-1]
    return next((back for back, between in BETWEEN.items() if first in between), first)


# Every address a page can answer at, in the site list's order, a page's
# present address before the ones it has left.
ADDRESSES = [address for name in PAGES for address in (name, *left_by(name))]


def lane_pages(build: dict) -> list:
    """The pages a lane carries, by address, as its own `build.json` lists them.

    A lane has the pages its revision has: a promoted revision from before a
    page was written is published without it, and a page that only main has
    must not answer on the front page. `publish.sh` writes the list as
    `pages`; a bundle from before it did carried every page there was, at the
    addresses they had then.

    In the lane's own order, which is the site list's: the router opens a
    folder (`/charts`) at the first page this list has in it, so the check of
    that has to read the list as the router does. Until 2026-11-24 this
    returned them in `PAGES`' order instead. The two agreed until Charts/ was
    reordered that day (#5751), and from then the check asked `/charts` for
    Win Analytics while the router opened AI Interpretability, and every
    publish failed."""
    listed = build.get("pages")
    if listed is None:
        return [first_address(name) for name in PAGES]
    return [address for address in listed if address in ADDRESSES]


def pages_left_out(carried: list) -> list:
    """The pages a lane does not have at either of their addresses."""
    have = {page_at(address) for address in carried}
    return [name for name in PAGES if name not in have]


def lane_page_problems(dist: pathlib.Path, mount: str, build: dict) -> list:
    """Whether the lane's directory holds exactly the pages it says it carries.

    The test lane is main's, and main has every page there is, so a test lane
    short of one has lost it in the build. Either lane holding a page it does
    not list is holding another revision's page: that is how a page nobody
    had promoted came to answer on the front page until 2026-11-22."""
    lane = dist if mount == "root" else dist / "test"
    carried = lane_pages(build)
    problems = []
    unknown = sorted(set(build.get("pages") or []) - set(ADDRESSES))
    if unknown:
        problems.append(
            f"build.json lists {', '.join(unknown)}, which this check does not know as a page")
    twice = sorted(
        old for old in FORMER
        if old in carried and any(now in carried for now in moves_from(old)))
    if twice:
        problems.append(
            f"the lane carries a page at the address it left as well as its own: {', '.join(twice)}")
    if mount == "test":
        # At its present address: main's pages say where they live, and a
        # page of main's still at an address it left has lost that line.
        # A page main has retired (`RETIRED`) is the one it may lack.
        problems += [
            f"the test lane has no {name} page; main has every page"
            for name in PAGES if name not in carried and name not in RETIRED
        ]
    for name in ADDRESSES:
        present = (lane / name / "index.html").is_file()
        if name in carried and not present:
            problems.append(f"{name}/index.html is missing from a lane that lists the page")
        if name not in carried and present:
            problems.append(
                f"{name}/index.html is in a lane whose revision ({build.get('short', '?')}) "
                "does not have the page")
    return problems


# The atlases are republished as WebP when Pillow is available and stay PNG
# when it is not, so the required-files list asks for the unit-flag atlas the
# viewer draws in whichever form this build actually chose. (publish.sh leaves
# out art the viewer no longer references, so a retired atlas is no witness.)
#
# A lane pinned to a revision from between #5940 and #5965 draws its units
# with the unit-glyph atlas instead, and the front page is pinned there until
# a promotion moves it: requiring only the unit-flag atlas failed every
# deploy from 2026-11-27 23:41Z (the stable lane at 7f620d7), so neither lane
# reached the site until it was taken back.
def required(mount: str, pages=None) -> list:
    lane = "" if mount == "root" else "test/"
    pages = list(PAGES) if pages is None else pages
    return [
        f"{lane}index.html",
        f"{lane}civvis.wasm",
        f"{lane}shim.js",
        f"{lane}worker.js",
        f"{lane}build.json",
        (f"{lane}assets/civ6-unit-flags.webp", f"{lane}assets/civ6-unit-flags.png",
         f"{lane}assets/unit-glyphs.webp", f"{lane}assets/unit-glyphs.png"),
        # The landing photographs are deliberately not pinned by name here:
        # each lane ships its own revision's art, so the stable lane's set
        # legitimately differs from head's. The page's own references are
        # checked against the disk further down instead.
        # The pages the lane carries: its revision's, by its own build.json.
        *(f"{lane}{name}/index.html" for name in pages),
        # Deployment-global rather than lane content: the shell always sits at
        # the site root, whichever lane is being checked.
        "_worker.js",
        # Its existence is behaviour: without it, Pages answers unknown paths
        # with the front page instead of a 404.
        "404.html",
        # Without it every request runs the Worker, build.json's among them,
        # and the free plan allows 100,000 runs a day.
        "_routes.json",
    ]


#: The visits made as a browser that holds no engine: the pace the engine is
#: held back to, as a slow line holds it (the seconds the whole of it would
#: take), how long a page that has drawn its world is then watched for a turn
#: it has no engine to have played (`still_problem`; a recording was shown at
#: four frames a second), and how many turns the engine has to be seen to
#: play of a watched world once it is let go, the one that was drawn among
#: them.
HELD_ENGINE_SECONDS = 90.0
STILL_SECONDS = 2.0
ENGINE_TURNS_WANTED = 3
#: And how long such a visit's world's file is held before it is sent: long
#: enough that the viewer's scripts have run by then, as they have on a slow
#: line, so that what the page asks for meanwhile can be told from what it
#: asks for once the file is in (`sheets_problem`).
WORLD_FILE_SECONDS = 0.5


# --------------------------------------------------------------- the server


class Handler(http.server.SimpleHTTPRequestHandler):
    extensions_map = {
        **http.server.SimpleHTTPRequestHandler.extensions_map,
        ".wasm": "application/wasm",
        ".js": "text/javascript",
        ".json": "application/json",
        ".webp": "image/webp",
    }

    #: How many seconds the engine is sent over. Zero is as fast as it is
    #: read. The visits that check what a page shows while it has no engine
    #: hold the engine back, as a slow line would, and let go of it once
    #: the page has been watched (`main`): a download under way is sent at
    #: whatever this says now.
    engine_seconds = 0.0

    #: How many seconds a world's file of the bank is held before it is sent
    #: (`WORLD_FILE_SECONDS`, on the visits made with the engine held back).
    world_seconds = 0.0

    #: How many of the bank's files have gone out as their brotli copies.
    bank_copies_sent = 0

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def send_head(self):
        """A file of the bank a first visit's world comes from goes out as
        the site sends it (`BANKED` in beta/_worker.js): to a browser that
        reads brotli, the file's text in brotli where the build has that
        copy, as JSON the browser decodes on the way in. So the visits this
        check makes read the bytes a visitor's browser is sent."""
        path = self.path.split("?", 1)[0].split("#", 1)[0]
        banked = re.search(r"/assets/openings/[^/]+\.json\.gz$", path)
        if banked and Handler.world_seconds:
            time.sleep(Handler.world_seconds)
        if banked and re.search(r"\bbr\b", self.headers.get("Accept-Encoding", "")):
            copy = pathlib.Path(self.translate_path(path)[:-len(".gz")] + ".br")
            if copy.is_file():
                source = copy.open("rb")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Encoding", "br")
                self.send_header("Vary", "Accept-Encoding")
                self.send_header("Content-Length", str(os.fstat(source.fileno()).st_size))
                self.end_headers()
                Handler.bank_copies_sent += 1
                return source
        return super().send_head()

    def copyfile(self, source, outputfile):
        if "civvis.wasm" not in self.path:
            super().copyfile(source, outputfile)
            return
        step = 65536
        steps = max(1, os.fstat(source.fileno()).st_size / step)
        while True:
            chunk = source.read(step)
            if not chunk:
                return
            outputfile.write(chunk)
            if Handler.engine_seconds:
                outputfile.flush()
                time.sleep(Handler.engine_seconds / steps)

    def log_message(self, fmt, *args):
        pass


class Server(socketserver.ThreadingMixIn, socketserver.TCPServer):
    """Each request on a thread of its own, as a host serves them: an engine
    being held back must not hold back the files beside it."""

    allow_reuse_address = True
    daemon_threads = True
    #: Connections the system holds while they wait to be accepted. A page
    #: asks for some twenty files at once, each on a connection of its own,
    #: and with the default of 5 a later page of the same browser had one
    #: or two of them reset (`net::ERR_CONNECTION_RESET`, four gate runs in
    #: fourteen on macOS, 2026-12-06): a script that never ran, or a first
    #: visit with no world to draw.
    request_queue_size = 128


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def serve(root: pathlib.Path, port: int) -> socketserver.TCPServer:
    httpd = Server(
        ("127.0.0.1", port), functools.partial(Handler, directory=str(root))
    )
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    return httpd


# ------------------------------------------------------- a WebSocket client


class WebSocket:
    """Just enough RFC 6455 to talk to Chrome: text frames, client-masked."""

    def __init__(self, url: str):
        rest = url.split("://", 1)[1]
        hostport, _, path = rest.partition("/")
        host, _, port = hostport.partition(":")
        self.sock = socket.create_connection((host, int(port or 80)), timeout=30)
        key = base64.b64encode(os.urandom(16)).decode()
        self.sock.sendall(
            (
                f"GET /{path} HTTP/1.1\r\n"
                f"Host: {hostport}\r\n"
                "Upgrade: websocket\r\n"
                "Connection: Upgrade\r\n"
                f"Sec-WebSocket-Key: {key}\r\n"
                "Sec-WebSocket-Version: 13\r\n\r\n"
            ).encode()
        )
        self.buffer = b""
        while b"\r\n\r\n" not in self.buffer:
            chunk = self.sock.recv(65536)
            if not chunk:
                raise RuntimeError("the browser closed the debugging socket")
            self.buffer += chunk
        head, _, self.buffer = self.buffer.partition(b"\r\n\r\n")
        if b"101" not in head.split(b"\r\n")[0]:
            raise RuntimeError(f"the debugging socket refused the upgrade: {head!r}")

    def _need(self, count: int) -> bytes:
        while len(self.buffer) < count:
            try:
                chunk = self.sock.recv(1 << 20)
            except socket.timeout:
                # The connection/handshake has a deadline, not an otherwise
                # healthy idle reader. Keep even a partial frame. Each CDP
                # command still has its own separate response deadline.
                continue
            if not chunk:
                raise RuntimeError("the browser closed the debugging socket")
            self.buffer += chunk
        held, self.buffer = self.buffer[:count], self.buffer[count:]
        return held

    def send(self, text: str) -> None:
        payload = text.encode()
        header = bytearray([0x81])
        length = len(payload)
        if length < 126:
            header.append(0x80 | length)
        elif length < (1 << 16):
            header.append(0x80 | 126)
            header += struct.pack(">H", length)
        else:
            header.append(0x80 | 127)
            header += struct.pack(">Q", length)
        mask = os.urandom(4)
        header += mask
        self.sock.sendall(
            bytes(header) + bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        )

    def recv(self) -> str:
        while True:
            first, second = self._need(2)
            opcode = first & 0x0F
            length = second & 0x7F
            if length == 126:
                (length,) = struct.unpack(">H", self._need(2))
            elif length == 127:
                (length,) = struct.unpack(">Q", self._need(8))
            payload = self._need(length)
            if opcode == 0x8:  # close
                raise RuntimeError("the browser closed the debugging socket")
            if opcode == 0x9:  # ping -> pong
                self.sock.sendall(b"\x8a\x80" + os.urandom(4))
                continue
            if opcode in (0x1, 0x2, 0x0):
                return payload.decode("utf-8", "replace")


class Devtools:
    """Request/response and events over one CDP socket."""

    def __init__(self, url: str):
        self.ws = WebSocket(url)
        self.next_id = 1
        self.answers: dict[int, queue.Queue] = {}
        self.console: list[str] = []
        self.lock = threading.Lock()
        self.alive = True
        self.read_error: Exception | None = None
        threading.Thread(target=self._read, daemon=True).start()

    def _disconnect(self, error: Exception) -> None:
        with self.lock:
            if not self.alive:
                return
            self.alive = False
            self.read_error = error
            pending, self.answers = self.answers, {}
        for waiting in pending.values():
            waiting.put(error)

    def _read(self) -> None:
        try:
            self._listen()
        except Exception as error:
            self._disconnect(error)

    def _listen(self) -> None:
        while self.alive:
            message = json.loads(self.ws.recv())
            if "id" in message:
                with self.lock:
                    waiting = self.answers.pop(message["id"], None)
                if waiting:
                    waiting.put(message)
            elif message.get("method") == "Page.screencastFrame":
                # Acking is what keeps frames — and so rAF — coming.
                self.call(
                    "Page.screencastFrameAck",
                    {"sessionId": message["params"]["sessionId"]},
                    wait=False,
                )
            elif message.get("method") == "Runtime.consoleAPICalled":
                if message["params"].get("type") in ("error", "warning"):
                    parts = [
                        str(a.get("value", a.get("description", "")))
                        for a in message["params"].get("args", [])
                    ]
                    self.console.append(" ".join(parts))
            elif message.get("method") == "Runtime.exceptionThrown":
                detail = message["params"]["exceptionDetails"]
                self.console.append(
                    detail.get("exception", {}).get("description") or detail.get("text", "")
                )

    def call(self, method: str, params: dict | None = None, wait: bool = True):
        box = queue.Queue() if wait else None
        with self.lock:
            if not self.alive:
                raise RuntimeError(f"{method}: debugging connection closed") from self.read_error
            ident = self.next_id
            self.next_id += 1
            if box is not None:
                self.answers[ident] = box
        try:
            self.ws.send(json.dumps({"id": ident, "method": method, "params": params or {}}))
        except OSError as error:
            self._disconnect(error)
            raise RuntimeError(f"{method}: debugging connection closed") from error
        if box is None:
            return None
        try:
            answer = box.get(timeout=60)
        except queue.Empty:
            raise RuntimeError(f"{method} never answered")
        finally:
            with self.lock:
                self.answers.pop(ident, None)
        if isinstance(answer, Exception):
            raise RuntimeError(f"{method}: debugging connection closed") from answer
        if "error" in answer:
            raise RuntimeError(f"{method} failed: {answer['error']}")
        return answer.get("result", {})

    def evaluate(self, expression: str):
        result = self.call(
            "Runtime.evaluate",
            {"expression": expression, "returnByValue": True, "awaitPromise": True},
        )
        if result.get("exceptionDetails"):
            raise RuntimeError(result["exceptionDetails"].get("text", "evaluation failed"))
        return result.get("result", {}).get("value")


# -------------------------------------------------------------- the password


def check_gate(dist: pathlib.Path) -> list[str]:
    """Prove the published directory routes the way it is meant to.

    Everything the site does before a file is served lives in `_worker.js`, and
    that file has already been lost once, silently: written as a Pages
    `functions/` directory it was resolved against the *working directory*
    rather than the directory being deployed, so a deploy from one level up
    uploaded a site with no routing at all. Nothing failed. So the routing is
    asked rather than assumed, against the real runtime under wrangler.

    What it asserts changed when the test lane was opened. It used to prove the
    door was shut; it now proves it is *open*, which is the property that
    matters when a channel is pointing people at it — a stray `BETA_PASSWORD`
    left in the Pages environment would be just as invisible, and just as
    wrong, as the missing door was. `beta/worker_test.py` covers the same
    ground plus the password path without needing Node.
    """
    port = free_port()
    log = tempfile.NamedTemporaryFile(prefix="wrangler-", suffix=".log", delete=False)
    dev = subprocess.Popen(
        [
            "npx", "--yes", "wrangler", "pages", "dev", str(dist),
            "--port", str(port), "--compatibility-date=2026-01-01",
        ],
        stdout=log, stderr=subprocess.STDOUT,
    )
    tether(dev)
    try:
        deadline = time.time() + 120
        ready = False
        while time.time() < deadline and not ready:
            if dev.poll() is not None:
                return [f"wrangler exited before serving anything (see {log.name})"]
            try:
                # `/build.json`, not `/`: the root can be a redirect to
                # YouTube, and `urlopen` follows redirects, so probing it
                # would make this loop's readiness depend on reaching
                # youtube.com. Every lane has its build.json, where a pinned
                # revision need not have any one page.
                urllib.request.urlopen(f"http://127.0.0.1:{port}/build.json", timeout=2).read()
                ready = True
            except Exception:
                time.sleep(1)
        if not ready:
            return [f"wrangler never came up (see {log.name})"]

        problems: list[str] = []
        base = f"http://127.0.0.1:{port}"

        def get(path, cookie=None):
            request = urllib.request.Request(base + path)
            if cookie:
                request.add_header("Cookie", cookie)
            return urllib.request.urlopen(request, timeout=15)

        # The root is the stable simulator. A `ROOT_REDIRECT` left set in the
        # Pages environment would quietly turn the product back into a
        # forward, and nothing else would look wrong.
        root = get("/").read()
        if b"shim.js" not in root:
            problems.append("/ is not serving the stable viewer; is ROOT_REDIRECT set?")

        # Every page a lane carries answers at its own address, and a page it
        # does not carry answers 404 there. The second half is the lane rule
        # itself: the front page holds what was promoted, so a page only main
        # has must not be reachable at the root, whether or not anything
        # links it.
        #
        # And an address a page has left forwards to the page, in a lane that
        # has it at its new one: the old addresses are in links this site
        # does not control. (`urlopen` follows the forward, so where the
        # answer came from is asked as well as what it is.)
        def lane_routes(prefix, which, carried):
            for name in ADDRESSES:
                address = f"{prefix}/{name}/"
                marker = PAGES[page_at(name)]
                moved_to = forwards_to(name, carried) if name not in carried else None
                forwards = moved_to is not None
                try:
                    answer = get(address)
                    body = answer.read()
                except urllib.error.HTTPError as answer:
                    if name in carried:
                        problems.append(
                            f"{which}'s {name} page answers HTTP {answer.code} at {address}")
                    elif forwards:
                        problems.append(
                            f"{address} answers HTTP {answer.code}; it is meant to forward to "
                            f"{prefix}/{moved_to}/")
                    elif answer.code != 404:
                        problems.append(f"{address} answers HTTP {answer.code} rather than 404")
                    continue
                landed = urllib.parse.urlsplit(answer.geturl()).path
                if forwards:
                    if landed != f"{prefix}/{moved_to}/":
                        problems.append(
                            f"{address} answers from {landed}; it is meant to forward to "
                            f"{prefix}/{moved_to}/")
                    elif marker not in body:
                        problems.append(
                            f"{address} forwards to {landed}, which is not {which}'s {moved_to} page")
                elif name not in carried:
                    problems.append(
                        f"{address} answers, but {which}'s revision does not have the page")
                elif landed != address:
                    problems.append(f"{address} answers from {landed} rather than from itself")
                elif marker not in body:
                    problems.append(f"{which}'s {name} page is not being served at {address}")
            # A folder of the site list opens the first page the lane has in
            # it, as Charts/ does in the list.
            for folder in dict.fromkeys(name.split("/")[0] for name in carried if "/" in name):
                first = next(name for name in carried if name.startswith(folder + "/"))
                try:
                    landed = urllib.parse.urlsplit(get(f"{prefix}/{folder}/").geturl()).path
                except urllib.error.HTTPError as answer:
                    problems.append(
                        f"{prefix}/{folder}/ answers HTTP {answer.code}; it is meant to open "
                        f"{prefix}/{first}/")
                    continue
                if landed != f"{prefix}/{first}/":
                    problems.append(
                        f"{prefix}/{folder}/ answers from {landed}; it is meant to open "
                        f"{prefix}/{first}/")

        # The simulator's own pages (operator 2026-11-26: "maybe change the
        # url for this to be of the form: civvis.ai/edge-of-tomorrow. the
        # others can be civvis.ai/debugger and civvis.ai/doctor-strange")
        # are the lane's viewer at addresses of their own, in a lane whose
        # build says it has them (`SIMULATOR_PAGES` in beta/_worker.js).
        def simulator_routes(prefix, which, build):
            for name in build.get("simulator_pages") or []:
                address = f"{prefix}/{name}"
                try:
                    answer = get(address)
                    body = answer.read()
                except urllib.error.HTTPError as answer:
                    problems.append(f"{which}'s {name} page answers HTTP {answer.code} at {address}")
                    continue
                landed = urllib.parse.urlsplit(answer.geturl()).path
                if landed != address:
                    problems.append(f"{address} answers from {landed} rather than from itself")
                elif b"shim.js" not in body:
                    problems.append(f"{address} is not serving {which}'s viewer")

        lane_routes("", "the stable lane", lane_pages(json.loads((dist / "build.json").read_text())))
        simulator_routes("", "the stable lane", json.loads((dist / "build.json").read_text()))

        # And so is the test lane — when this directory carries one. A
        # standalone publish.sh build is a single lane and has no /test; the
        # assembled two-lane site always does. A `TEST_PASSWORD` left in the
        # Pages environment would put a door back in front of everyone, and
        # would look exactly like a working site from every other angle.
        if (dist / "test" / "index.html").is_file():
            head_lane = get("/test/").read()
            if b"Test build" in head_lane and b"shim.js" not in head_lane:
                problems.append("/test/ is asking for a password; is TEST_PASSWORD set?")
            elif b"shim.js" not in head_lane:
                problems.append("/test/ is not serving the viewer")

            # Reviewing the test lane means clicking around /test without
            # ever landing in prod, so its pages must answer at their own
            # addresses, not merely exist as files.
            lane_routes(
                "/test", "the test lane",
                lane_pages(json.loads((dist / "test" / "build.json").read_text())))
            simulator_routes("/test", "the test lane", json.loads((dist / "test" / "build.json").read_text()))
        else:
            print("    (single-lane build: no /test to route)")

        # /beta — the lane's day-one name — is scrapped, and dead paths in
        # general answer 404. The second probe is what proves 404.html is
        # doing its job: without it, Pages serves the front page for any
        # unknown HTML path (its single-page-app fallback), which is how a
        # "scrapped" URL came back from the dead once already.
        #
        # Wizard Chess was a page at /wizard-chess from 2026-11-23 and was set
        # aside on 2026-11-24 (operator: "lets set aside wizard chess right
        # now. please remove from civvis.ai"). No lane lists it, so its
        # address is a dead path like the others.
        for dead in ("/beta/", "/no-such-page", "/wizard-chess/"):
            try:
                get(dead)
                problems.append(f"{dead} still answers; it is meant to 404")
            except urllib.error.HTTPError as gone:
                if gone.code != 404:
                    problems.append(f"{dead} answers HTTP {gone.code} rather than 404")

        # What a page left open and a crawler ask for without end is answered
        # without the Worker (`_routes.json`), whose runs the free plan counts.
        # The Worker's own forward to the repository has no Referrer-Policy;
        # the one Pages makes has the `_headers` one.
        if (dist / "_redirects").is_file():
            class Stay(urllib.request.HTTPRedirectHandler):
                def redirect_request(self, *args):
                    return None

            try:
                answer = urllib.request.build_opener(Stay).open(f"{base}/github/issues", timeout=15)
            except urllib.error.HTTPError as forward:
                answer = forward
            if answer.status != 302 or not answer.headers.get("Referrer-Policy"):
                problems.append(
                    f"/github/issues answers HTTP {answer.status} from the Worker; is _routes.json in force?")

        # Both engines reach their pages as modules, not as HTML apologies.
        modules = ["/civvis.wasm"]
        if (dist / "test" / "index.html").is_file():
            modules.append("/test/civvis.wasm")
        for lane in modules:
            module = get(lane)
            if module.read(4) != b"\x00asm":
                problems.append(f"{lane} is not being served as a WebAssembly module")
            if module.headers.get("Content-Type") != "application/wasm":
                problems.append(
                    f"{lane} is served as "
                    f"{module.headers.get('Content-Type')!r}; instantiateStreaming refuses it"
                )
        return problems
    finally:
        dev.terminate()
        try:
            dev.wait(timeout=15)
        except subprocess.TimeoutExpired:
            dev.kill()


# ------------------------------------------------------------------- checks


# A canvas that drew nothing is uniformly transparent. Sample it rather than
# trusting that a screenshot with chrome in it means the world underneath was
# rendered. The map is asked for by id: the viewer also keeps a WebGL surface
# under it, earlier in the document, and that one has no 2D context to read.
# This check runs Chrome with --disable-gpu, where the viewer keeps painting
# the whole map on the 2D canvas.
MAP_CANVAS_COLOURS_JS = (
    "(() => { const c = document.getElementById('map'); if (!c) return -1;"
    " const g = c.getContext('2d'); if (!g) return -1;"
    " const d = g.getImageData(0, 0, c.width, c.height).data;"
    " const seen = new Set(); for (let i = 0; i < d.length; i += 4 * 997)"
    "   seen.add(`${d[i]},${d[i+1]},${d[i+2]},${d[i+3]}`);"
    " return seen.size; })()"
)


def uncaught_problems(console: list[str]) -> list[str]:
    """Whether the page threw. An uncaught exception reaches `Devtools.console`
    with its stack, which a warning does not, and a page throwing in its draw
    loop can still play turns: printing these and passing on is how a build
    with a map that had stopped painting went out."""
    thrown = [line for line in console if "\n    at " in line]
    if not thrown:
        return []
    return [f"the page threw {len(thrown)} time(s), first: {thrown[0][:160]}"]


def map_delivery_problems(
    report: dict, *, allow_legacy_full_map: bool = False
) -> list[str]:
    """Validate the browser's map-transfer contract.

    The current engine must send one complete baseline followed by smaller
    patches.  A promoted stable lane can legitimately predate that protocol,
    so its caller may accept repeated complete frames; a lane that does send
    patches must still prove that they are smaller than the baseline.
    """
    problems = []
    full_frames = report.get("fullMapFrames", 0)
    patch_frames = report.get("patchFrames", 0)
    full_tiles = report.get("fullMapTiles", 0)
    patch_tiles = report.get("patchTiles", 0)
    full_bytes = report.get("fullMapBytes", 0)
    patch_bytes = report.get("patchBytes", 0)

    if full_frames < 1:
        problems.append("the browser never received its initial complete map")
    if patch_frames < 1:
        if not allow_legacy_full_map:
            problems.append("the browser never received a map patch after its first frame")
        return problems
    if patch_tiles * full_frames >= full_tiles * patch_frames:
        problems.append(
            "a map patch carried at least as many tiles per frame as the complete baseline"
        )
    if patch_bytes * full_frames >= full_bytes * patch_frames:
        problems.append(
            "a map patch transferred at least as many bytes per frame as the complete baseline"
        )
    return problems


_JS_NUMBER = re.compile(r"-?(?:0[xX][0-9a-fA-F]+|(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?)")
_JS_NAME = re.compile(r"[A-Za-z_$][\w$]*")
_JS_WORDS = {"true": True, "false": False, "null": None, "!0": True, "!1": False}
_JS_ESCAPES = {"b": "\b", "f": "\f", "n": "\n", "r": "\r", "t": "\t", "v": "\v", "0": "\0"}


def read_js_literal(text: str, at: int) -> tuple:
    """The value of the JavaScript literal that starts at `text[at]`, and
    where it ends.

    The tables a published shim carries are written into it as JSON
    (`bake_openings.mjs`, `engine_delta.mjs`, `cache_bust.py`), and the
    publish then prints the whole file again without its comments and
    whitespace (`esbuild --minify-whitespace`, beta/publish.sh). What comes
    out is the same value and no longer JSON: a string with double quotes in
    it is written between single quotes, 5000 is `5e3`, 0.5 is `.5`. On
    2026-12-06 the gate read the bank with a JSON reader, met a mode page's
    `'{"spectate":false,…}'`, and every publish failed at "Check the test
    lane plays" until this read what a browser reads.

    Read here: objects, arrays, strings in any of the three quotes, numbers
    as JavaScript writes them, `true`, `false`, `null` (and `!0`, `!1`). A
    whole number comes back an `int` however it was written, as it would from
    the JSON files it is compared with. Anything else (a name, a call, a
    template with a value in it) is not a table and raises `ValueError`
    saying where."""

    def refuse(i: int, what: str):
        raise ValueError(f"{what} at character {i}: {text[i:i + 40]!r}")

    def skip(i: int) -> int:
        while text[i:i + 1].isspace():
            i += 1
        return i

    def string(i: int) -> tuple:
        quote, out, paired = text[i], [], False
        i += 1
        while True:
            c = text[i:i + 1]
            if c == quote:
                break
            if not c or (c == "\n" and quote != "`"):
                refuse(i, "a string with no end")
            if quote == "`" and text.startswith("${", i):
                refuse(i, "a template with a value in it")
            if c != "\\":
                out.append(c)
                i += 1
                continue
            escape = text[i + 1:i + 2]
            try:
                if escape == "u" and text[i + 2:i + 3] == "{":
                    close = text.index("}", i)
                    out.append(chr(int(text[i + 3:close], 16)))
                    i = close + 1
                elif escape in ("u", "x"):
                    width = 4 if escape == "u" else 2
                    digits = text[i + 2:i + 2 + width]
                    if len(digits) != width:
                        raise ValueError
                    out.append(chr(int(digits, 16)))
                    paired = paired or escape == "u"
                    i += 2 + width
                elif not escape:
                    raise ValueError
                else:
                    # A line end after a backslash is no character at all.
                    out.append("" if escape == "\n" else _JS_ESCAPES.get(escape, escape))
                    i += 2
            except ValueError:
                refuse(i, "an escape that names no character")
        made = "".join(out)
        if paired:
            # Two `\u` escapes that are one character between them (JSON
            # writes anything past U+FFFF that way) are one character here.
            made = made.encode("utf-16", "surrogatepass").decode("utf-16", "surrogatepass")
        return made, i + 1

    def value(i: int) -> tuple:
        i = skip(i)
        c = text[i:i + 1]
        if c and c in "\"'`":
            return string(i)
        if c == "{" or c == "[":
            close = "}" if c == "{" else "]"
            made = {} if c == "{" else []
            i = skip(i + 1)
            while text[i:i + 1] != close:
                if c == "{":
                    if text[i:i + 1] and text[i] in "\"'`":
                        key, i = string(i)
                    else:
                        name = _JS_NAME.match(text, i) or _JS_NUMBER.match(text, i)
                        if not name:
                            refuse(i, "no name for a value")
                        key, i = name.group(), name.end()
                    i = skip(i)
                    if text[i:i + 1] != ":":
                        refuse(i, "a name with no value")
                    made[key], i = value(i + 1)
                else:
                    item, i = value(i)
                    made.append(item)
                i = skip(i)
                if text[i:i + 1] == ",":
                    i = skip(i + 1)
                elif text[i:i + 1] != close:
                    refuse(i, f"no {close} to end with")
            return made, i + 1
        for word, meant in _JS_WORDS.items():
            if text.startswith(word, i) and not _JS_NAME.match(text, i + len(word)):
                return meant, i + len(word)
        number = _JS_NUMBER.match(text, i)
        if number and not _JS_NAME.match(text, number.end()):
            written = number.group()
            if re.fullmatch(r"-?\d+", written):
                return int(written), number.end()
            if "x" in written.lower():
                return int(written, 16), number.end()
            read = float(written)
            return (int(read) if read.is_integer() and abs(read) < 2 ** 53 else read), number.end()
        refuse(i, "not a value written out")

    return value(at)


def shim_constants(shim: str, name: str) -> list:
    """Every value `shim` declares `const name` to be: one, in a shim that
    states it once. The declaration is read as JavaScript (`read_js_literal`),
    which is what it is once the publish has printed the file again — including
    when `--minify-syntax` joins consecutive `const` bindings with commas."""
    return [read_js_literal(shim, match.end())[0] for match in re.finditer(rf"(?:\bconst\s+|,\s*){name}\s*=\s*", shim)]


# The bank's brotli copies, read where they were written: Python reads no
# brotli of its own, and a build that has a bank was baked by node
# (beta/bake_openings.mjs). Prints the name of every copy that is not its
# gzip file's text.
_BANK_COPIES_JS = r"""
const fs = require("node:fs"), path = require("node:path"), zlib = require("node:zlib");
const [folder, ...names] = process.argv.slice(1);
for (const name of names) {
  const copy = name.slice(0, -".gz".length) + ".br";
  let same = false;
  try {
    same = zlib.brotliDecompressSync(fs.readFileSync(path.join(folder, copy)))
      .equals(zlib.gunzipSync(fs.readFileSync(path.join(folder, name))));
  } catch (error) {}
  if (!same) console.log(copy);
}
"""


#: What a filled page's record says of a file beside the page that it asks
#: for: Civ Analytics' tables (`civs_page.split`).
REST_FILE = re.compile(r'"rest":\s*"([^"/]+\.json)"')


def rest_problem(folder: pathlib.Path, pages: list) -> str | None:
    """Why a chart page's filters would find nothing, if they would: a page
    that keeps some of its figures in a file has that file beside it, whole."""
    for name in pages:
        page = folder / name / "index.html"
        for rest in REST_FILE.findall(page.read_text(encoding="utf-8") if page.is_file() else ""):
            try:
                whole = json.loads((page.parent / rest).read_text(encoding="utf-8"))
            except (OSError, ValueError):
                return f"{name} asks for {rest}, and it is not there or cannot be read"
            if rest == "tables.json":
                if not isinstance(whole, dict) or not whole.get("tables"):
                    return f"{name} asks for {rest}, and it holds no tables"
            elif not isinstance(whole, (dict, list)) or not whole:
                return f"{name} asks for {rest}, and it is empty"
    return None


def bank_copies_problem(folder: pathlib.Path, names: list) -> str | None:
    """What is wrong with the brotli copies beside the bank's gzip files
    `names` in `folder`, or `None` when each is its file's text."""
    node = shutil.which("node")
    if not node:
        return "the bank's brotli copies cannot be read without node, which wrote them"
    try:
        ran = subprocess.run([node, "-e", _BANK_COPIES_JS, str(folder), *names],
                             capture_output=True, text=True, timeout=300)
    except (OSError, subprocess.TimeoutExpired) as error:
        return f"the bank's brotli copies could not be read ({error})"
    if ran.returncode != 0:
        return f"the bank's brotli copies could not be read ({ran.stderr.strip()[-200:]})"
    wrong = ran.stdout.split()
    return f"the baked {wrong[0]} is not the text of the file it is sent in place of" if wrong else None


#: `formatBuildSize` in megabytes, its white space taken out. Its argument has
#: whatever name the minifier left it: `bytes` in the source, one letter in a
#: published script since #8478 (2026-12-22), when this looked for `bytes`,
#: took the lane for one that still says MiB and refused every publish.
SIZE_IN_MB = re.compile(r"functionformatBuildSize\(([\w$]+)\)\{.{0,200}?\(\1/1e6\)\.toFixed\(1\)\}MB")


def marker_size(viewer_source: str, shown_bytes: int) -> str:
    """The build marker's size as this viewer's own source prints it: a
    current one says "Build" and megabytes, a pinned one can still say
    "Build size" and MiB."""
    label = "Build" if "buildmark-size" in viewer_source else "Build size"
    if SIZE_IN_MB.search(re.sub(r"\s+", "", viewer_source)):
        return f"{label} {shown_bytes / 1e6:.1f} MB"
    return f"{label} {shown_bytes / 1048576:.1f} MiB"


def main(argv: list[str] | None = None) -> int:
    here = pathlib.Path(__file__).resolve().parent
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dist", default=str(here / "dist"))
    parser.add_argument(
        "--mount",
        choices=("test", "root"),
        default="root",
        help="which lane to open in the browser: 'root' (default — the shape "
             "publish.sh emits on its own, and the promoted stable lane of an "
             "assembled two-lane site) or 'test' (the head lane mounted at "
             "/test of an assembled site)",
    )
    parser.add_argument("--seconds", type=float, default=25.0)
    parser.add_argument("--min-turns", type=int, default=3)
    # Deliberately beside the bundle, not inside it: anything written into
    # dist/ is deployed, and a check's own screenshot has no business on
    # civvis.ai. Named per lane so checking both does not overwrite the
    # evidence of the first.
    parser.add_argument("--screenshot", default=None)
    parser.add_argument("--chrome", default=find_chrome())
    parser.add_argument(
        "--no-gate",
        action="store_true",
        help="skip the routing check (it needs npx wrangler, and takes half a minute; "
             "beta/worker_test.py covers the same ground with only Chrome)",
    )
    parser.add_argument(
        "--allow-legacy-full-map",
        action="store_true",
        help="accept an engine that predates compact map patches; reserved for the "
             "pinned stable lane, while the current test lane remains strict",
    )
    args = parser.parse_args(argv)
    lane = "" if args.mount == "root" else "test/"
    if args.screenshot is None:
        args.screenshot = str(here / f"verify-{args.mount}.png")

    dist = pathlib.Path(args.dist).resolve()
    if not dist.is_dir():
        print(f"no build at {dist} — run ./beta/publish.sh first", file=sys.stderr)
        return 1

    print(f"==> checking the {args.mount} lane of the bundle at {dist}")
    build_file = dist / lane / "build.json"
    if not build_file.is_file():
        print(f"    MISSING {lane}build.json", file=sys.stderr)
        return 1
    build = json.loads(build_file.read_text())
    pages = lane_pages(build)
    page_problems = lane_page_problems(dist, args.mount, build)
    for problem in page_problems:
        print(f"    {problem}", file=sys.stderr)
    if page_problems:
        return 1
    needed = required(args.mount, pages)
    missing = [
        entry
        for entry in needed
        if not any((dist / name).exists() for name in ((entry,) if isinstance(entry, str) else entry))
    ]
    if missing:
        for entry in missing:
            print(f"    MISSING {entry if isinstance(entry, str) else ' or '.join(entry)}", file=sys.stderr)
        return 1
    left_out = pages_left_out(pages)
    print(
        f"    {len(needed)} required files present, build {build['short']}, "
        f"pages: {', '.join(pages) or 'none'}"
        + (f" (its revision has no {', '.join(left_out)})" if left_out else "")
    )

    page = (dist / lane / "index.html").read_text(encoding="utf-8")
    for absolute in ('"/assets/',):
        if absolute in page:
            print(f"    the published viewer still asks for {absolute}", file=sys.stderr)
            return 1
    def digest(relative: str) -> str:
        return hashlib.sha256((dist / lane / relative).read_bytes()).hexdigest()

    def check_version(text: str, pattern: str, expected: str, label: str) -> bool:
        match = re.search(pattern, text)
        if not match:
            print(f"    the published viewer has no content-versioned {label}", file=sys.stderr)
            return False
        if match.group(1) != expected:
            print(
                f"    the published viewer gives {label} version {match.group(1)}, "
                f"but its bytes are {expected}",
                file=sys.stderr,
            )
            return False
        return True

    wasm_version = digest("civvis.wasm")
    shim_version = digest("shim.js")
    shim = (dist / lane / "shim.js").read_text(encoding="utf-8")
    # A lane whose shim can make this build's engine out of the one a browser
    # holds has no page-level request for the engine: it would download the
    # whole of it on the very visits that are spared it (beta/publish.sh,
    # "The page itself no longer asks for the engine"). A revision from
    # before that asks at low priority, as it was published.
    if "ENGINE_DELTAS" in shim:
        if re.search(r'<link rel="preload" href="civvis\.wasm', page):
            print("    the published viewer asks for the whole engine on every visit", file=sys.stderr)
            return 1
    elif not check_version(
        page,
        r'<link rel="preload" href="civvis\.wasm\?v=([0-9a-f]{64})" as="fetch" '
        r'type="application/wasm" crossorigin fetchpriority="low">',
        wasm_version,
        "WASM preload",
    ):
        return 1
    if not check_version(
        page,
        r'<script src="shim\.js\?v=([0-9a-f]{64})"></script>',
        shim_version,
        "shim script",
    ):
        return 1
    # The shim is the first thing the page names to the server, by the
    # address its tag asks for: named after the viewer's scripts, or not at
    # all, a server that sends preloads ahead of the page sends it after all
    # of them, and the world's file and the engine wait for it
    # (beta/publish.sh, "The shim is named to the server as well").
    if not check_version(
        page,
        r'<link rel="preload" href="shim\.js\?v=([0-9a-f]{64})" as="script">',
        shim_version,
        "shim preload",
    ):
        return 1
    first_named = re.search(r'<link rel="preload" href="([^"?]+)', page)
    if first_named.group(1) != "shim.js":
        print(
            f"    the published viewer names {first_named.group(1)} to the server before its shim",
            file=sys.stderr,
        )
        return 1
    problem = ahead_problem(page)
    if problem:
        print(f"    {problem}", file=sys.stderr)
        return 1

    if not check_version(
        shim,
        r'new URL\("civvis\.wasm\?v=([0-9a-f]{64})",\s*here\)\.href',
        wasm_version,
        "WASM URL in shim.js",
    ):
        return 1
    if not check_version(
        shim,
        r'new URL\("worker\.js\?v=([0-9a-f]{64})",\s*here\)\.href',
        digest("worker.js"),
        "worker URL in shim.js",
    ):
        return 1

    def read_shim_json_const(name: str) -> list:
        """What the shim says `name` is, or nothing where that cannot be
        read: the caller then says which of the shim's tables is wrong."""
        try:
            return shim_constants(shim, name)
        except ValueError as unread:
            print(f"    the published shim's {name} is not a table written out: {unread}", file=sys.stderr)
            return []

    # A shim that starts its worker from a copy of worker.js carries exactly
    # the file beside it (`carry_worker` in beta/cache_bust.py). One with the
    # slot still empty would fetch the file at the browser's lowest priority
    # again; one from before there was a slot has nothing to hold to.
    if "WORKER_SOURCE" in shim:
        carried = read_shim_json_const("WORKER_SOURCE")
        worker_text = (dist / lane / "worker.js").read_text(encoding="utf-8")
        if len(carried) != 1 or carried[0] is None or carried[0] != worker_text:
            print("    the published shim does not carry the worker.js beside it", file=sys.stderr)
            return 1
    # The engine's differences (beta/engine_delta.mjs): the shim's table, the
    # files and the index the next build reads say the same thing, and every
    # file is the one its address names. A lane published without them (the
    # step failed, or no engine the site serves differs) has the table empty
    # or still `null`, and no files.
    if "ENGINE_DELTAS" in shim:
        told = read_shim_json_const("ENGINE_DELTAS")
        if len(told) != 1:
            print("    the published shim does not state its engine differences once", file=sys.stderr)
            return 1
        table = told[0] or {}
        folder = dist / lane / "assets" / "engine-deltas"
        on_disk = {path.name for path in folder.glob("*.bin.gz")} if folder.is_dir() else set()
        named = set()
        for held, address in table.items():
            found = re.fullmatch(r"assets/engine-deltas/([0-9a-f]{16})\.bin\.gz\?v=([0-9a-f]{16})", address)
            file = folder / f"{held[:16]}.bin.gz"
            if (not re.fullmatch(r"[0-9a-f]{64}", held) or not found or found.group(1) != held[:16]
                    or not file.is_file()):
                print(f"    the engine difference from {held[:16]} is not where the shim says", file=sys.stderr)
                return 1
            packed = file.read_bytes()
            if hashlib.sha256(packed).hexdigest()[:16] != found.group(2) or gzip.decompress(packed)[:4] != b"CVD1":
                print(f"    the engine difference from {held[:16]} is not the file its address names", file=sys.stderr)
                return 1
            named.add(file.name)
        if named != on_disk:
            print("    the lane carries engine differences its shim does not name", file=sys.stderr)
            return 1
        if table:
            index = json.loads((folder / "index.json").read_text(encoding="utf-8"))
            if index.get("engine") != wasm_version or set(index.get("deltas", {})) != set(table):
                print("    the engine differences' index is not this lane's", file=sys.stderr)
                return 1

    baked_visit = False
    baked_mode = None
    watched_mode = None
    bank_copied = False
    # A first visit's world, and the worlds the simulator's other pages open
    # on (beta/bake_openings.mjs): the shim's bank and the files say the
    # same thing, every file is the one its address names, and none of them
    # is a recording of a world's turns (`recording_problem`). A page that
    # watches its world through one civilization's eyes has that world baked
    # as seen so. A lane published without them (the step failed) has the
    # bank still `null` and no files.
    if "OPENING_BANK" in shim:
        told = read_shim_json_const("OPENING_BANK")
        if len(told) != 1:
            print("    the published shim does not state its baked openings once", file=sys.stderr)
            return 1
        bank = told[0] or {}
        folder = dist / lane / "assets" / "openings"
        on_disk = {path.name for path in folder.glob("*")} if folder.is_dir() else set()
        named = set()
        problem = recording_problem(bank, on_disk)
        if problem:
            print(f"    {problem}", file=sys.stderr)
            return 1
        worlds = [("", bank.get("seeds", {}), None)]
        for mode, world in bank.get("modes", {}).items():
            request = json.loads(world.get("preset", "null"))
            if (not isinstance(request, dict) or request.get("force") is not True
                    or not re.fullmatch(r"[0-9a-f]{12}-", world.get("at", "")) or not world.get("seeds")):
                print(f"    the published shim's world for its {mode} page is not one it can ask for", file=sys.stderr)
                return 1
            view = world.get("view")
            if view is not None and (isinstance(view, bool) or not isinstance(view, int) or view < 0
                                     or request.get("spectate") is not True):
                print(f"    the published shim's world for its {mode} page is seen through eyes that page does not watch by",
                      file=sys.stderr)
                return 1
            worlds.append((world["at"], world["seeds"], view))
            if watched_mode is None and request.get("spectate") is True:
                watched_mode = mode
        for prefix, files, view in worlds:
            for seed, version in files.items():
                file = folder / f"{prefix}{seed}.json.gz"
                if not file.is_file() or hashlib.sha256(file.read_bytes()).hexdigest()[:16] != version:
                    print(f"    the baked {file.name} is not the file the shim asks for", file=sys.stderr)
                    return 1
                named.add(file.name)
                baked = json.loads(gzip.decompress(file.read_bytes()))
                well_formed = (
                    all(isinstance(baked.get(part), dict) for part in ("state", "rules", "gene_program"))
                    and baked["state"].get("seed") == int(seed)
                    and (view is None or baked["state"].get("view_player") == view))
                if not well_formed:
                    print(f"    the baked {file.name} is not what the shim reads", file=sys.stderr)
                    return 1
        # Each file's text again in brotli, which is what the site sends a
        # browser in the file's place (`BANKED` in beta/_worker.js): a bank
        # has all of them or none, and every one is its file's text exactly.
        copies = {name[:-len(".gz")] + ".br" for name in named}
        if copies & on_disk:
            problem = bank_copies_problem(folder, sorted(named)) if copies <= on_disk else (
                "the lane's bank has brotli copies of some of its files and not of others")
            if problem:
                print(f"    {problem}", file=sys.stderr)
                return 1
            named |= copies
            bank_copied = True
        if named != on_disk:
            print("    the lane carries baked openings its shim does not name", file=sys.stderr)
            return 1
        baked_visit = bool(bank.get("seeds"))
        baked_mode = next(iter(bank.get("modes", {})), None)

    asset_urls = re.findall(r'''["'](assets/[^"']+)["']''', page)
    if not asset_urls:
        print("    the published viewer contains no atlas references", file=sys.stderr)
        return 1
    for asset_url in asset_urls:
        match = re.fullmatch(r"(assets/[^?]+)\?v=([0-9a-f]{64})", asset_url)
        if not match or match.group(2) != digest(match.group(1)):
            print(
                f"    the published viewer has an unversioned or mismatched atlas: {asset_url}",
                file=sys.stderr,
            )
            return 1

    # The landing page, by its own references: every photograph the lane's
    # home page asks for must ship beside it, content-versioned like the
    # atlases. Reference-driven rather than a pinned filename list, because
    # each lane carries its own revision's art.
    home_page = (
        (dist / lane / "home" / "index.html").read_text(encoding="utf-8") if "home" in pages else ""
    )
    for asset_url in re.findall(r'''["'](assets/[^"']+)["']''', home_page):
        match = re.fullmatch(r"(assets/[^?]+)\?v=([0-9a-f]{64})", asset_url)
        if (
            not match
            or not (dist / lane / "home" / match.group(1)).is_file()
            or match.group(2) != digest(f"home/{match.group(1)}")
        ):
            print(
                f"    the landing page has a missing, unversioned, or mismatched "
                f"photograph: {asset_url}",
                file=sys.stderr,
            )
            return 1

    problem = rest_problem(dist / lane, pages)
    if problem:
        print(f"    {problem}", file=sys.stderr)
        return 1

    print(
        f"    the viewer is relative-pathed for /{lane}; JS, WASM, and atlases are content-versioned"
    )

    # The download page names its binaries; the release workflow builds
    # binaries under names it chooses. Nothing connects the two but agreement,
    # and a disagreement is a 404 on the only page whose whole job is handing
    # somebody a program. Renaming an asset must therefore fail here rather
    # than on a visitor's click.
    downloads = (
        (dist / lane / "download" / "index.html").read_text(encoding="utf-8")
        if "download" in pages else ""
    )
    linked = set(re.findall(r"releases/latest/download/([^\"']+)", downloads))
    workflow = here.parent / ".github" / "workflows" / "release.yml"
    if "download" not in pages:
        print("    this lane's revision has no download page")
    elif not linked:
        print("    the download page links no release assets at all", file=sys.stderr)
        return 1
    elif workflow.exists():
        built = set(re.findall(r"^\s*asset:\s*(\S+)\s*$", workflow.read_text(encoding="utf-8"), re.M))
        orphans = sorted(linked - built)
        if orphans:
            for name in orphans:
                print(f"    the download page links {name}, which no release job builds", file=sys.stderr)
            return 1
        print(f"    {len(linked)} downloads, every one of them built by release.yml")
    else:
        print(f"    {len(linked)} downloads linked (no release.yml here to check them against)")

    if not args.no_gate:
        print("==> routing the exact directory to be deployed, under wrangler")
        gate_problems = check_gate(dist)
        for problem in gate_problems:
            print(f"    {problem}", file=sys.stderr)
        if gate_problems:
            print("\nFAILED: the site would not route correctly", file=sys.stderr)
            return 1
        print("    / is the stable lane and /test the head lane; each answers with its own pages and no others")

    if not pathlib.Path(args.chrome).exists():
        print(f"    no Chrome at {args.chrome}; skipping the browser check", file=sys.stderr)
        return 1

    port = free_port()
    httpd = serve(dist, port)
    profile = fresh_profile("civvis-verify-")
    debug_port = free_port()
    url = f"http://127.0.0.1:{port}/{lane}"
    print(f"==> opening {url} in headless Chrome")

    chrome = subprocess.Popen(
        [
            args.chrome,
            "--headless=new",
            f"--remote-debugging-port={debug_port}",
            f"--user-data-dir={profile}",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-gpu",
            "--window-size=1600,1000",
            "--hide-scrollbars",
            # Audio on from the first frame. A browser normally holds it until
            # a click, and a headless check never clicks, so sound code here
            # ran only half of itself. On 2026-11-06 a sound function named
            # `tone` replaced the renderer's colour helper: this check passed,
            # and every real visitor's game froze at their first click.
            #
            # Nothing here builds an AudioContext to prove the flag took: on a
            # Linux runner with no sound device that call hung the page for the
            # whole 60-second answer window and failed every deploy.
            "--autoplay-policy=no-user-gesture-required",
            url,
        ],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    tether(chrome)

    try:
        target = None
        deadline = time.time() + 30
        while time.time() < deadline and target is None:
            try:
                listing = json.loads(
                    urllib.request.urlopen(
                        f"http://127.0.0.1:{debug_port}/json/list", timeout=2
                    ).read()
                )
                target = next(
                    (t for t in listing if t.get("type") == "page" and t.get("webSocketDebuggerUrl")),
                    None,
                )
            except Exception:
                time.sleep(0.25)
        if target is None:
            print("    Chrome never offered a page to drive", file=sys.stderr)
            return 1

        dev = Devtools(target["webSocketDebuggerUrl"])
        dev.call("Runtime.enable")
        dev.call("Page.enable")
        # Without this the page never gets an animation frame and the whole
        # spectator loop stands still.
        dev.call(
            "Page.startScreencast",
            {"format": "jpeg", "quality": 40, "maxWidth": 800, "maxHeight": 500},
        )

        print(f"==> watching for {args.seconds:.0f}s")
        booted = False
        deadline = time.time() + args.seconds
        report = {}
        last_line = 0.0
        while time.time() < deadline:
            report = dev.evaluate(
                "(() => { const r = window.__civvisBeta; return r ? "
                "{ready: r.ready, error: r.error, requests: r.requests, turns: r.turns, "
                "paints: r.paints, lastTurn: r.lastTurn, fullMapFrames: r.fullMapFrames, "
                "patchFrames: r.patchFrames, fullMapTiles: r.fullMapTiles, "
                "patchTiles: r.patchTiles, fullMapBytes: r.fullMapBytes, "
                "patchBytes: r.patchBytes} : null; })()"
            ) or {}
            if report.get("error"):
                print(f"    the engine failed: {report['error']}", file=sys.stderr)
                return 1
            if report.get("ready") and not booted:
                booted = True
                print("    the engine answered; the page is live")
            if time.time() - last_line > 4:
                last_line = time.time()
                print(
                    f"    turn {report.get('lastTurn')} "
                    f"({report.get('turns', 0)} turns, {report.get('paints', 0)} repaints, "
                    f"{report.get('requests', 0)} requests)"
                )
            if report.get("turns", 0) >= args.min_turns and report.get("lastTurn", 0) >= args.min_turns:
                break
            time.sleep(0.4)

        shot = dev.call("Page.captureScreenshot", {"format": "png"})
        pathlib.Path(args.screenshot).write_bytes(base64.b64decode(shot["data"]))

        boot_failed = dev.evaluate(
            "document.body.innerText.includes('CIVVIS boot failed')"
        )
        painted = dev.evaluate(MAP_CANVAS_COLOURS_JS)
        build_marker = dev.evaluate(
            "document.getElementById('buildmark')?.textContent || ''"
        )

        # A first visit, which draws its world from the build's bank while
        # its engine is on its way (beta/bake_openings.mjs, `baked` in
        # beta/shim.js) and is shown nothing more until that engine plays
        # (operator 2026-12-09: "we don't want a recording. we want the
        # simulation to start immediately and be blazingly fast, but nothing
        # from a precomputed recording"). Here the engine arrives before the
        # world is drawn and the bank is never read, so the visit is made
        # again as a browser that holds no engine, with the engine held back
        # as a slow line holds it: the page draws its world, and is then
        # watched for a turn it has no engine to have played. The engine is
        # let go, and has to have made the world that was drawn (the page
        # holds its opening answer against the baked one, whole) and to play
        # it on.
        held_back_problem = None

        def held_back_visit(query: str, marker: str, done) -> dict:
            """What a page says of itself on a visit by a browser that holds
            no engine, with the engine held back, once `done` holds of it or
            the page has failed; the last that was read if neither comes in
            time. The visit is begun when `query` is given, and read on when
            it is `None`."""
            if query is not None:
                Handler.engine_seconds = HELD_ENGINE_SECONDS
                Handler.world_seconds = WORLD_FILE_SECONDS
                dev.call("Page.navigate", {"url": f"{url}?{query}"})
            seen = {}
            deadline = time.time() + args.seconds
            while time.time() < deadline:
                try:
                    seen = dev.evaluate(held_back_reading_js(marker)) or {}
                except Exception:
                    seen = {}
                if seen.get("error") or (seen and done(seen)):
                    break
                time.sleep(0.2)
            return seen

        # A shim from before 2026-12-06 draws a baked world and says nothing
        # of whether the engine then made the same one.
        checks_opening = "report.opening.checked" in shim

        def opening_checked(seen: dict) -> bool:
            return not checks_opening or bool(seen["opening"].get("checked"))

        def drawn_problem(seen: dict, what: str) -> str | None:
            """Why the world a visit drew from the bank is not its engine's,
            or `None`: asked to, the page holds the engine's own opening
            answer against the baked one, whole."""
            opening = seen.get("opening") or {}
            if seen.get("error") or seen.get("presetError") or not seen.get("ready"):
                return f"with its engine held back {what} never started ({seen.get('error') or seen.get('presetError')})"
            if not opening.get("baked"):
                return f"with its engine held back {what} drew no world from the build's bank"
            if checks_opening and (not opening.get("checked") or opening.get("differed")):
                return f"the world {what} draws from the build's bank is not the world its engine makes"
            return None

        # A browser that holds no engine: the visit above noted this build's
        # as held, and a page that finds the note draws nothing from the
        # bank. The note is taken away in each new page itself, before its
        # scripts run, so no visit depends on what the page before it was
        # doing when it was left.
        if baked_visit or baked_mode:
            dev.call("Page.addScriptToEvaluateOnNewDocument", {
                "source": "try { localStorage.removeItem('civvis-engine-seen'); } catch (_) {}"})
        # What asks the page to hold its engine's opening answer against the
        # baked one whole: `opening=check`, and `played=check` on a shim
        # from before 2026-12-09.
        whole = "opening=check&played=check"

        def held_back_problem_of(query: str, what: str, watched: bool) -> str | None:
            """Why `what`, visited at `query` with its engine held back, did
            not draw its world from the bank, or did not stand still while
            it had no engine, or drew a world that is not its engine's, or
            (`watched`: a world that plays itself) was not played on by its
            engine once that was in; `None` when it did all of them."""
            drawn = held_back_visit(
                query, query,
                lambda seen: seen["ready"] or (seen["opening"].get("baked") and seen["turns"] >= 1))
            later = drawn
            noted = "civvis-engine-note" in shim
            if drawn.get("opening", {}).get("baked") and not drawn.get("ready") and not drawn.get("error"):
                time.sleep(STILL_SECONDS)
                # Read once the note is up, on a shim that puts one up: it is
                # due well inside the wait, but a runner that is still
                # drawing the first frame runs the page's timers late, and
                # a page watched for longer is held to no less.
                later = held_back_visit(
                    None, query,
                    lambda seen: not noted or seen["ready"] or "Loading the game engine" in (seen["note"] or ""))
            Handler.engine_seconds = 0.0
            after = held_back_visit(
                None, query,
                lambda seen: seen["ready"] and opening_checked(seen)
                and (not watched or seen["turns"] >= ENGINE_TURNS_WANTED))
            problem = drawn_problem(after, what) or still_problem(drawn, later, what, noted=noted)
            if problem:
                return problem
            if watched and after.get("turns", 0) < ENGINE_TURNS_WANTED:
                return (
                    f"once its engine was in {what} was played {after.get('turns', 0) - 1} turns on from the world "
                    f"it had drawn, not the {ENGINE_TURNS_WANTED - 1} it was given time for")
            print(
                f"    its world was drawn from the bank and stood still at turn {later.get('lastTurn')} for "
                f"{STILL_SECONDS:g} s with the engine held back; it is the world the engine then made"
                + (f", and the engine played it on to turn {after.get('lastTurn')}" if watched else ""))
            return None

        if baked_visit:
            print("==> a first visit again, its engine held back")
            held_back_problem = held_back_problem_of(whole, "a first visit", True)
            # Its first frame's picture sheets waited for its world's file,
            # which this server held back for that (`WORLD_FILE_SECONDS`),
            # on a build whose shim tells the page a file is on its way. The
            # shim alone decides that the check is made: a page that stops
            # listening to it is what the check is for.
            if not held_back_problem and "CIVVIS_WORLD_FILE" in shim:
                held_back_problem = sheets_problem(dev.evaluate(
                    "(() => { const all = performance.getEntriesByType('resource'); "
                    "const world = all.find((entry) => /\\/assets\\/openings\\/[^?]*\\.json\\.gz/.test(entry.name)); "
                    "const sheets = all.filter((entry) => "
                    "/\\/civ6-(unit-flags|yield-icons|city-banner-shields|unit-flag-plates)\\.[a-z]+(\\?|$)/.test(entry.name)); "
                    "return { world: world ? world.responseEnd : null, sheets: sheets.map((entry) => entry.startTime) }; })()"))
                if not held_back_problem:
                    print("    its first frame's picture sheets were asked for once its world's file was in")

        # One of the simulator's other pages, the same way. It opens on a
        # world of its own, made by a request it posts before anything else,
        # and draws that world from the bank while the engine is held back;
        # the engine then has to have made the same world. Reached by the
        # old link's `mode=`, which a static server can serve.
        if baked_mode and not held_back_problem:
            print(f"==> the {baked_mode} page, its engine held back")
            held_back_problem = held_back_problem_of(
                f"mode={baked_mode}&{whole}", f"the {baked_mode} page", baked_mode == watched_mode)
            # The script that page runs before its first frame was asked for
            # from the page's head first (`ahead_problem`). Whether the
            # loader's tag then takes that answer is the browser's cache's
            # doing and cannot be read here: this server lets a browser keep
            # nothing (`end_headers`), so the tag asks again, where the site
            # sends the script to be kept for a year and it is one request
            # (fifteen live first visits, 2026-12-06, three of them with the
            # script still arriving when the tag was written).
            if not held_back_problem and 'meta[name="civvis-script-ahead"]' in page:
                asked = dev.evaluate(
                    "performance.getEntriesByType('resource')"
                    ".filter((entry) => /\\/app_debugger\\.js/.test(entry.name))"
                    ".map((entry) => entry.initiatorType)") or []
                if asked[:1] != ["link"]:
                    held_back_problem = (
                        f"the {baked_mode} page asked for the script its first frame waits on "
                        f"{'only at the end of the page' if asked[:1] == ['script'] else f'as {asked}'}, not from its head")
                else:
                    print("    the script its first frame waits on was asked for from the page's head")
        # And the page that is watched and not played, as the first visit
        # was: where it watches through its first civilization's eyes its
        # world is baked as seen so, the shim having told the engine whose
        # eyes, and the world drawn is held whole against the engine's,
        # which is what says the engine was told.
        if watched_mode and watched_mode != baked_mode and not held_back_problem:
            print(f"==> the {watched_mode} page, its engine held back")
            held_back_problem = held_back_problem_of(
                f"mode={watched_mode}&{whole}", f"the {watched_mode} page", True)
        Handler.engine_seconds = 0.0
        Handler.world_seconds = 0.0
        if bank_copied and (baked_visit or baked_mode):
            print("    the bank's files went to this browser " + (
                f"as their brotli copies ({Handler.bank_copies_sent}), as the site sends them"
                if Handler.bank_copies_sent else "in gzip: it asked for no brotli"))

        dev.call("Page.stopScreencast", wait=False)
        dev.alive = False

        print()
        problems = []
        if not report.get("ready"):
            problems.append("the engine never answered")
        if report.get("turns", 0) < args.min_turns:
            problems.append(
                f"only {report.get('turns', 0)} turns played, wanted {args.min_turns}"
            )
        problems.extend(
            map_delivery_problems(
                report, allow_legacy_full_map=args.allow_legacy_full_map
            )
        )
        full_frames = report.get("fullMapFrames", 0)
        patch_frames = report.get("patchFrames", 0)
        full_tiles = report.get("fullMapTiles", 0)
        patch_tiles = report.get("patchTiles", 0)
        full_bytes = report.get("fullMapBytes", 0)
        patch_bytes = report.get("patchBytes", 0)
        if held_back_problem:
            problems.append(held_back_problem)
        if boot_failed:
            problems.append("the page reported 'CIVVIS boot failed'")
        if isinstance(painted, int) and painted < 8:
            problems.append(f"the map canvas holds only {painted} distinct colours")
        # The test lane is built from current main, but the root lane is
        # intentionally pinned to the last promoted revision.  publish.sh
        # (the invoking tree's, for both lanes) writes the current manifest
        # into each, so an old pinned
        # viewer can have ``wasm_bytes`` in build.json without knowing how to
        # render the new marker field.  Gate the new assertion on the viewer
        # contract, rather than on the publisher's manifest alone.  Since
        # #1289 that contract lives in ``assets/app.js``, not the page —
        # read both, or a current lane reads as a legacy viewer and the
        # size assertion silently skips.
        app_js = dist / lane / "assets" / "app.js"
        viewer_source = page + (
            app_js.read_text(encoding="utf-8") if app_js.is_file() else ""
        )
        wasm_bytes = build.get("wasm_bytes")
        download_bytes = build.get("download_bytes")

        def positive(value):
            return isinstance(value, int) and not isinstance(value, bool) and value > 0

        # A lane runs its own revision's shim. A current one hands the viewer
        # the manifest's compressed download when it records one and the
        # module otherwise; one pinned from before the manifest counted the
        # download (2026-11-18) knows only the module. (Until 2026-11-22 both
        # lanes ran head's shim, and this read the download unasked.)
        shim_counts_download = "download_bytes" in shim
        shown_bytes = (
            download_bytes if shim_counts_download and positive(download_bytes) else wasm_bytes
        )
        marker_contract = ("formatBuildSize", "server_artifact_bytes")
        marker_has_build_size = all(token in viewer_source for token in marker_contract) and (
            "buildmark-size" in viewer_source or "Build size" in viewer_source
        )
        expected_size = None
        if marker_has_build_size:
            if not positive(shown_bytes):
                problems.append(
                    f"the build manifest has no positive integer size for its marker: "
                    f"download_bytes={download_bytes!r} wasm_bytes={wasm_bytes!r}"
                )
            else:
                expected_size = marker_size(viewer_source, shown_bytes)
                if expected_size not in build_marker:
                    problems.append(
                        f"the build marker does not show {expected_size!r}: {build_marker!r}"
                    )
        else:
            print(
                "    pinned legacy viewer has no build-size marker; "
                "accepting its commit/age contract"
            )
        order = [
            build_marker.find(build["short"][:7]),
            build_marker.find("Commit is"),
            build_marker.find("Build is"),
        ]
        if expected_size:
            order.append(build_marker.find(expected_size))
        order_contract = "commit, commit age, build age"
        if expected_size:
            order_contract += ", build size"
        if any(position < 0 for position in order) or order != sorted(order):
            problems.append(
                f"the build marker order is not {order_contract}: {build_marker!r}"
            )
        fatal = [
            line
            for line in dev.console
            if "favicon" not in line.lower() and line.strip()
        ]
        for line in fatal[:8]:
            print(f"    console: {line[:180]}")
        problems.extend(uncaught_problems(fatal))

        print(f"    build       {build['short']}")
        if positive(wasm_bytes):
            print(f"    engine      {wasm_bytes:,} bytes")
        else:
            print("    engine      size not recorded")
        if positive(download_bytes):
            print(f"    download    {download_bytes:,} bytes compressed")
        print(f"    marker      {build_marker}")
        print(f"    turns       {report.get('turns', 0)} (reached turn {report.get('lastTurn')})")
        full_frame_bytes = full_bytes / max(1, full_frames)
        patch_frame_bytes = patch_bytes / max(1, patch_frames)
        print(
            f"    map delta   {patch_frames} patches / {patch_tiles:,} changed tiles / "
            f"{patch_frame_bytes:,.0f} bytes per frame after {full_frames} complete map frame(s) / "
            f"{full_frame_bytes:,.0f} bytes per frame"
        )
        print(f"    repaints    {report.get('paints', 0)}")
        print(f"    canvas      {painted} distinct sampled colours")
        print(f"    screenshot  {args.screenshot}")

        if problems:
            print()
            for problem in problems:
                print(f"FAILED: {problem}", file=sys.stderr)
            return 1
        print()
        print("this build plays. it is publishable.")
        return 0
    finally:
        chrome.terminate()
        try:
            chrome.wait(timeout=10)
        except subprocess.TimeoutExpired:
            chrome.kill()
        httpd.shutdown()
        shutil.rmtree(profile, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
