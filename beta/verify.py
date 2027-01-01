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
import dataclasses
import functools
import gzip
import hashlib
import http.server
import itertools
import json
import os
import pathlib
import re
import shutil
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

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
# `tools/site_wasm_browser_ci.py` and `tools/site_public_browser_ci.py` drive
# their own browsers with these names of this module.
from headless import (  # noqa: E402,F401
    Chrome, Devtools, WebSocket, find_chrome, free_port, fresh_profile, tether,
)

#: How the publish opens a lane, and `first_frame_test.py` a pull request's.
BROWSER_FLAGS = (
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
)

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
    "steam-mod-civvis-ai-fix": b'aria-label="Your computer"',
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
    "battle-civvis-ai-in-civ-6": "steam-mod-civvis-ai-fix",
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
        if not re.search(r"civvis\.wasm|/engine-halves/", self.path):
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


def serve(root: pathlib.Path, port: int) -> socketserver.TCPServer:
    httpd = Server(
        ("127.0.0.1", port), functools.partial(Handler, directory=str(root))
    )
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    return httpd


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
                        name = _JS_NAME.match(text, i)
                        if name:
                            key, i = name.group(), name.end()
                        elif _JS_NUMBER.match(text, i):
                            # The seed "638006000" is printed `638006e3`, and a
                            # browser names the value by the number that is.
                            number, i = value(i)
                            key = str(number)
                        else:
                            refuse(i, "no name for a value")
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


class Refused(Exception):
    """A lane that cannot be published. Its arguments say why, a line each."""


@dataclasses.dataclass(frozen=True)
class Lane:
    """One lane of the bundle, as its files say it."""

    at: str  #: its address under the site's root: "" or "test/"
    folder: pathlib.Path
    build: dict  #: its `build.json`
    pages: list
    page: str  #: the viewer's page, as it ships
    shim: str

    def read(self, name: str) -> str:
        return (self.folder / name).read_text(encoding="utf-8")

    def digest(self, name: str) -> str:
        return hashlib.sha256((self.folder / name).read_bytes()).hexdigest()

    def require_version(self, text: str, pattern: str, name: str, label: str) -> None:
        """Refuses the lane unless `text` asks for the file `name` by the
        version its bytes have, where `pattern` finds that version."""
        match = re.search(pattern, text)
        if not match:
            raise Refused(f"the published viewer has no content-versioned {label}")
        expected = self.digest(name)
        if match.group(1) != expected:
            raise Refused(
                f"the published viewer gives {label} version {match.group(1)}, but its bytes are {expected}")

    def holds_picture(self, asset_url: str, under: str = "") -> bool:
        """Whether a page in the folder `under` asks for a picture that is
        there, by the version its bytes have."""
        match = re.fullmatch(r"(assets/[^?]+)\?v=([0-9a-f]{64})", asset_url)
        return bool(match and (self.folder / under / match.group(1)).is_file()
                    and match.group(2) == self.digest(under + match.group(1)))

    def shim_table(self, name: str, unstated: str):
        """What the shim's one `name` is. A lane whose shim states none, or
        two, or one that is no table written out is refused: `unstated`."""
        try:
            told = shim_constants(self.shim, name)
        except ValueError as unread:
            raise Refused(f"the published shim's {name} is not a table written out: {unread}", unstated) from unread
        if len(told) != 1:
            raise Refused(unstated)
        return told[0]


def open_lane(dist: pathlib.Path, mount: str) -> Lane:
    """The lane `mount` of the bundle at `dist`, with every file and page it
    is required to have."""
    at = "" if mount == "root" else "test/"
    folder = dist / at
    if not (folder / "build.json").is_file():
        raise Refused(f"MISSING {at}build.json")
    build = json.loads((folder / "build.json").read_text())
    pages = lane_pages(build)
    problems = lane_page_problems(dist, mount, build)
    if problems:
        raise Refused(*problems)
    needed = [(entry,) if isinstance(entry, str) else entry for entry in required(mount, pages)]
    missing = [names for names in needed if not any((dist / name).exists() for name in names)]
    if missing:
        raise Refused(*(f"MISSING {' or '.join(names)}" for names in missing))
    left_out = pages_left_out(pages)
    print(
        f"    {len(needed)} required files present, build {build['short']}, "
        f"pages: {', '.join(pages) or 'none'}"
        + (f" (its revision has no {', '.join(left_out)})" if left_out else "")
    )
    return Lane(at, folder, build, pages, page=(folder / "index.html").read_text(encoding="utf-8"),
                shim=(folder / "shim.js").read_text(encoding="utf-8"))


def check_scripts(lane: Lane) -> None:
    """The viewer asks for its engine and its scripts by the versions they
    have, the shim before anything else."""
    if '"/assets/' in lane.page:
        raise Refused('the published viewer still asks for "/assets/')
    # A lane whose shim can make this build's engine out of the one a browser
    # holds has no page-level request for the engine: it would download the
    # whole of it on the very visits that are spared it (beta/publish.sh,
    # "The page itself no longer asks for the engine"). A revision from
    # before that asks at low priority, as it was published.
    if "ENGINE_DELTAS" not in lane.shim:
        lane.require_version(
            lane.page,
            r'<link rel="preload" href="civvis\.wasm\?v=([0-9a-f]{64})" as="fetch" '
            r'type="application/wasm" crossorigin fetchpriority="low">',
            "civvis.wasm", "WASM preload")
    elif re.search(r'<link rel="preload" href="civvis\.wasm', lane.page):
        raise Refused("the published viewer asks for the whole engine on every visit")
    lane.require_version(lane.page, r'<script src="shim\.js\?v=([0-9a-f]{64})"></script>', "shim.js", "shim script")
    # The shim is the first thing the page names to the server, by the
    # address its tag asks for: named after the viewer's scripts, or not at
    # all, a server that sends preloads ahead of the page sends it after all
    # of them, and the world's file and the engine wait for it
    # (beta/publish.sh, "The shim is named to the server as well").
    lane.require_version(
        lane.page, r'<link rel="preload" href="shim\.js\?v=([0-9a-f]{64})" as="script">', "shim.js", "shim preload")
    first_named = re.search(r'<link rel="preload" href="([^"?]+)', lane.page)
    if first_named.group(1) != "shim.js":
        raise Refused(f"the published viewer names {first_named.group(1)} to the server before its shim")
    problem = ahead_problem(lane.page)
    if problem:
        raise Refused(problem)
    for name, label in (("civvis.wasm", "WASM"), ("worker.js", "worker")):
        lane.require_version(lane.shim, rf'new URL\("{re.escape(name)}\?v=([0-9a-f]{{64}})",\s*here\)\.href',
                           name, f"{label} URL in shim.js")
    # A shim that starts its worker from a copy of worker.js carries exactly
    # the file beside it (`carry_worker` in beta/cache_bust.py). One with the
    # slot still empty would fetch the file at the browser's lowest priority
    # again; one from before there was a slot has nothing to hold to.
    if "WORKER_SOURCE" in lane.shim:
        another = "the published shim does not carry the worker.js beside it"
        if lane.shim_table("WORKER_SOURCE", another) != lane.read("worker.js"):
            raise Refused(another)
    check_thread_first(lane)


def check_thread_first(lane: Lane) -> None:
    """A shim that takes the thread the page's first lines start
    (beta/thread_first.js) has such a page, which asks for the engine's first
    part at the address the shim will, or every first visit downloads two."""
    script = re.search(r"<script data-thread-first>(.*?)</script>", lane.page, re.DOTALL)
    if "civvisThread" not in lane.shim:
        if script:
            raise Refused("the published viewer starts a thread for its engine that its shim does not take")
        return
    if not script or script.start() > lane.page.index("shim.js?v="):
        raise Refused("the published viewer does not start its engine's thread before its shim")
    told = lane.shim_table("ENGINE_HALVES", "the published shim does not state its engine's parts once") or {}
    if re.findall(r"assets/engine-halves/[^\"'`]+", script.group(1)) != [part for part in (told.get("first"),) if part]:
        raise Refused("the published viewer asks for another first part of its engine than its shim")


def check_engine_deltas(lane: Lane) -> None:
    """The engine's differences (beta/engine_delta.mjs): the shim's table, the
    files and the index the next build reads say the same thing, and every
    file is the one its address names. A lane published without them (the
    step failed, or no engine the site serves differs) has the table empty
    or still `null`, and no files."""
    if "ENGINE_DELTAS" not in lane.shim:
        return
    table = lane.shim_table("ENGINE_DELTAS", "the published shim does not state its engine differences once") or {}
    folder = lane.folder / "assets" / "engine-deltas"
    named = set()
    for held, address in table.items():
        found = re.fullmatch(r"assets/engine-deltas/([0-9a-f]{16})\.bin\.gz\?v=([0-9a-f]{16})", address)
        file = folder / f"{held[:16]}.bin.gz"
        if (not re.fullmatch(r"[0-9a-f]{64}", held) or not found or found.group(1) != held[:16]
                or not file.is_file()):
            raise Refused(f"the engine difference from {held[:16]} is not where the shim says")
        packed = file.read_bytes()
        if hashlib.sha256(packed).hexdigest()[:16] != found.group(2) or gzip.decompress(packed)[:4] != b"CVD1":
            raise Refused(f"the engine difference from {held[:16]} is not the file its address names")
        named.add(file.name)
    named |= check_engine_starts(lane, table, folder) | check_engine_firsts(lane, table, folder)
    if named != {path.name for path in folder.glob("*.bin.gz")}:
        raise Refused("the lane carries engine differences its shim does not name")
    if named:
        index = json.loads((folder / "index.json").read_text(encoding="utf-8"))
        if index.get("engine") != lane.digest("civvis.wasm") or set(index.get("deltas", {})) != set(table):
            raise Refused("the engine differences' index is not this lane's")
    check_past_engines(folder)


def stages(sent: bytes, sizes: int | list[int]) -> list[bytes] | None:
    """What a file of the engine's first part has in it: its stages, laid end
    to end behind their number and sizes (`staged` in beta/engine_halves.mjs),
    or itself where the shim names one size. `None` if the sizes are others."""
    if not isinstance(sizes, list):
        return [sent] if len(sent) == sizes else None
    front = b"CVS1" + struct.pack(f"<B{len(sizes)}I", len(sizes), *sizes)
    if not sent.startswith(front) or len(sent) != len(front) + sum(sizes):
        return None
    ends = list(itertools.accumulate(sizes, initial=len(front)))
    return [sent[start:end] for start, end in zip(ends, ends[1:])]


def first_part_made(lane: Lane, first: str) -> bool:
    """Whether the part of the engine the lane's shim has first is the one of
    that version, or begins with it where it is in stages."""
    halves = lane.shim_table("ENGINE_HALVES", "a start on an engine's first part, and no parts") or {}
    file = lane.folder / str(halves.get("first")).split("?")[0]
    made = stages(file.read_bytes(), halves["bytes"][0]) if file.is_file() else None
    return bool(made) and hashlib.sha256(made[0]).hexdigest() == first


def check_engine_starts(lane: Lane, deltas: dict, folder: pathlib.Path) -> set[str]:
    """The names of the differences to the engine's first part, to another that
    is cut, and from there to all of it, for a browser that holds an older
    engine: each is the file its address names, for an engine there is a whole difference from, and the first
    part is the one the lane has. A lane whose shim knows of none has none."""
    if "ENGINE_STARTS" not in lane.shim:
        return set()
    starts = lane.shim_table("ENGINE_STARTS", "the published shim does not state its engine's starts once") or {}
    named = set()
    for held, start in starts.get("from", {}).items():
        made = sum(len(size) if isinstance(size, list) else 1 for size in start["bytes"])
        if not (len(start["parts"]) == len(start["bytes"]) and made == len(starts["turns"]) + 1 == len(starts["versions"])):
            raise Refused(f"the start from {held[:16]} is not in as many parts as it has turns to go on them")
        for part, address, size in zip(ENGINE_PARTS, start["parts"], start["bytes"]):
            name = f"{held[:16]}.{part}.bin.gz"
            found = re.fullmatch(rf"assets/engine-deltas/{re.escape(name)}\?v=([0-9a-f]{{16}})", address)
            file = folder / name
            if held not in deltas or not found or not file.is_file():
                raise Refused(f"the {part} part's difference from {held[:16]} is not where the shim says")
            packed = file.read_bytes()
            sent = stages(gzip.decompress(packed), size)
            if hashlib.sha256(packed).hexdigest()[:16] != found.group(1) or not sent or any(one[:4] != b"CVD1" for one in sent):
                raise Refused(f"the {part} part's difference from {held[:16]} is not the file its address names")
            named.add(name)
    if starts and not first_part_made(lane, starts["versions"][0]):
        raise Refused("the engine's starts are not of the first part the shim names")
    return named


def check_engine_firsts(lane: Lane, deltas: dict, folder: pathlib.Path) -> set[str]:
    """The names of the differences to the engine's first part alone, for a
    browser whose engine is some days old: each is the file its address names,
    for an engine there is no whole difference from, and what they make is the
    first part the lane has. A shim from before 2026-12-31's evening knows of
    none."""
    if "ENGINE_FIRSTS" not in lane.shim:
        return set()
    firsts = lane.shim_table("ENGINE_FIRSTS", "the published shim does not state its engine's first parts once") or {}
    named = set()
    for held, (version, size) in firsts.get("from", {}).items():
        file = folder / f"{held}.first.bin.gz"
        if not re.fullmatch(r"[0-9a-f]{16}", held) or any(whole.startswith(held) for whole in deltas) or not file.is_file():
            raise Refused(f"the first part's difference from {held} is not where the shim says")
        packed = file.read_bytes()
        sent = stages(gzip.decompress(packed), size)
        if hashlib.sha256(packed).hexdigest()[:16] != version or not sent or any(one[:4] != b"CVD1" for one in sent):
            raise Refused(f"the first part's difference from {held} is not the file its address names")
        named.add(file.name)
    if firsts and not first_part_made(lane, firsts["versions"][0] if "versions" in firsts else firsts["version"]):
        raise Refused("the differences to the first part alone are not to the one the shim names")
    return named


def check_past_engines(folder: pathlib.Path) -> None:
    """The older engines a lane carries for the next build to take its
    differences from: each is the engine it is named for, and there is no
    other. A lane from before 2026-12-31's evening has none."""
    index = folder / "index.json"
    engines = json.loads(index.read_text(encoding="utf-8")).get("engines", {}) if index.is_file() else {}
    for held, told in engines.items():
        file = folder / f"{held[:16]}.engine.gz"
        if told.get("file") != file.name or not file.is_file():
            raise Refused(f"the older engine {held[:16]} is not where the index says")
        packed = file.read_bytes()
        if (hashlib.sha256(packed).hexdigest()[:16] != told.get("v")
                or hashlib.sha256(gzip.decompress(packed)).hexdigest() != held):
            raise Refused(f"the older engine {held[:16]} is another")
    if {f"{held[:16]}.engine.gz" for held in engines} != {path.name for path in folder.glob("*.engine.gz")}:
        raise Refused("the lane carries older engines its index does not name")


#: What the shim calls the parts, in the order they are fetched.
ENGINE_PARTS = ("first", "second", "third", "fourth", "fifth")


def check_engine_halves(lane: Lane) -> None:
    """The engine in parts (beta/engine_halves.mjs): the shim's addresses, and
    at them the files they name, the first a module and each of the others the
    difference that makes one. A lane published without them (the step failed)
    has the slot still `null`, and no files. The first is in stages, one file of
    several (`stages`), and before 2026-12-31's evening was not. A lane from
    before that day has two, and one of its morning three, and theirs are all
    modules; one of its noon has four. Until 2027-01-01 they were `.wasm`. That they are the engine, and answer as it does, is proved where they are made."""
    if "ENGINE_HALVES" not in lane.shim:
        return
    parts = lane.shim_table("ENGINE_HALVES", "the published shim does not state its engine's parts once") or {}
    folder = lane.folder / "assets" / "engine-halves"
    named = []
    told = [part for at, part in enumerate(ENGINE_PARTS) if at < 2 or part in parts]
    for part, size in zip(told, parts.get("bytes", ())):
        found = re.fullmatch(r"assets/engine-halves/(([0-9a-f]{16})\.(?:bin|wasm))\?v=([0-9a-f]{64})", str(parts.get(part)))
        file = folder / found.group(1) if found else None
        if file is None or not file.is_file():
            raise Refused(f"the engine's {part} part is not where the shim says")
        sent = file.read_bytes()
        begins = [b"CVD1" if "fourth" in parts else b"\0asm"] * (len(size) if isinstance(size, list) else 1)
        if part == "first":
            begins[0] = b"\0asm"
        if ([one[:4] for one in stages(sent, size) or ()] != begins or hashlib.sha256(sent).hexdigest() != found.group(3)
                or not found.group(3).startswith(found.group(2))):
            raise Refused(f"the engine's {part} part is not the file its address names")
        named.append(file.name)
    if (parts and len(named) != len(told)) or set(named) != {path.name for path in folder.glob("*.*") if path.suffix in (".bin", ".wasm")}:
        raise Refused("the lane carries parts of an engine its shim does not name")


@dataclasses.dataclass(frozen=True)
class Openings:
    """The worlds a lane has baked for a page to draw while its engine is on
    its way, as `check_openings` found them."""

    first_visit: bool = False  #: whether a first visit has one
    mode: str | None = None  #: the first of the simulator's other pages that has one
    watched_mode: str | None = None  #: the first of those that is watched and not played
    copied: bool = False  #: whether the files lie there in brotli too


def world_of(mode: str, world: dict) -> tuple[str, dict, int | None]:
    """The world baked for the simulator's page `mode`: what its files' names
    begin with, the files, and the player it is seen through, if it is."""
    request = json.loads(world.get("preset", "null"))
    if (not isinstance(request, dict) or request.get("force") is not True
            or not re.fullmatch(r"[0-9a-f]{12}-", world.get("at", "")) or not world.get("seeds")):
        raise Refused(f"the published shim's world for its {mode} page is not one it can ask for")
    view = world.get("view")
    if view is not None and (isinstance(view, bool) or not isinstance(view, int) or view < 0
                             or request.get("spectate") is not True):
        raise Refused(
            f"the published shim's world for its {mode} page is seen through eyes that page does not watch by")
    return world["at"], world["seeds"], view


def check_world(file: pathlib.Path, seed: str, version: str, view: int | None) -> None:
    """A baked world's file is the one the shim asks for, and what it reads."""
    if not file.is_file() or hashlib.sha256(file.read_bytes()).hexdigest()[:16] != version:
        raise Refused(f"the baked {file.name} is not the file the shim asks for")
    baked = json.loads(gzip.decompress(file.read_bytes()))
    if not (all(isinstance(baked.get(part), dict) for part in ("state", "rules"))
            and baked["state"].get("seed") == int(seed)
            and (view is None or baked["state"].get("view_player") == view)):
        raise Refused(f"the baked {file.name} is not what the shim reads")


def check_openings(lane: Lane) -> Openings:
    """A first visit's world, and the worlds the simulator's other pages open
    on (beta/bake_openings.mjs): the shim's bank and the files say the same
    thing, every file is the one its address names, and none of them is a
    recording of a world's turns (`recording_problem`). A page that watches
    its world through one civilization's eyes has that world baked as seen
    so. A lane published without them (the step failed) has the bank still
    `null` and no files."""
    if "OPENING_BANK" not in lane.shim:
        return Openings()
    bank = lane.shim_table("OPENING_BANK", "the published shim does not state its baked openings once") or {}
    folder = lane.folder / "assets" / "openings"
    on_disk = {path.name for path in folder.glob("*")}
    problem = recording_problem(bank, on_disk)
    if problem:
        raise Refused(problem)
    modes = bank.get("modes", {})
    named = set()
    for prefix, files, view in [("", bank.get("seeds", {}), None), *(world_of(*mode) for mode in modes.items())]:
        for seed, version in files.items():
            file = folder / f"{prefix}{seed}.json.gz"
            check_world(file, seed, version, view)
            named.add(file.name)
    # Each file's text again in brotli, which is what the site sends a
    # browser in the file's place (`BANKED` in beta/_worker.js): a bank
    # has all of them or none, and every one is its file's text exactly.
    copies = {name[:-len(".gz")] + ".br" for name in named}
    copied = bool(copies & on_disk)
    if copied:
        problem = bank_copies_problem(folder, sorted(named)) if copies <= on_disk else (
            "the lane's bank has brotli copies of some of its files and not of others")
        if problem:
            raise Refused(problem)
        named |= copies
    if named != on_disk:
        raise Refused("the lane carries baked openings its shim does not name")
    return Openings(
        first_visit=bool(bank.get("seeds")),
        mode=next(iter(modes), None),
        watched_mode=next((mode for mode, world in modes.items()
                           if json.loads(world["preset"]).get("spectate") is True), None),
        copied=copied)


def check_pictures(lane: Lane) -> None:
    """Every picture the viewer and the landing page ask for ships beside
    them, by its version, and every file a chart page keeps figures in."""
    asset = re.compile(r'''["'](assets/[^"']+)["']''')
    asset_urls = asset.findall(lane.page)
    if not asset_urls:
        raise Refused("the published viewer contains no atlas references")
    for asset_url in asset_urls:
        if not lane.holds_picture(asset_url):
            raise Refused(f"the published viewer has an unversioned or mismatched atlas: {asset_url}")
    # The landing page, by its own references: every photograph the lane's
    # home page asks for must ship beside it, content-versioned like the
    # atlases. Reference-driven rather than a pinned filename list, because
    # each lane carries its own revision's art.
    home_page = lane.read("home/index.html") if "home" in lane.pages else ""
    # Home sits one level below the lane root. Older prefetch scripts
    # prepend that step in JS, newer ones include it in both addresses.
    # In either case the shim names the exact pair, in fetch order.
    prefetch = re.search(r"<script data-engine-prefetch>(.*?)</script>", home_page, re.DOTALL)
    if prefetch:
        script = prefetch.group(1)
        try:
            hints = shim_constants(script, "parts")
        except ValueError as error:
            raise Refused("the landing page has unreadable engine parts") from error
        if hints:
            parts = (lane.shim_table("ENGINE_HALVES", "the landing page expects an engine in parts")
                     if "ENGINE_HALVES" in lane.shim else None)
            up = "" if 'new URL("../" + part,' in script else "../"
            expected = [up + parts[name] for name in ENGINE_PARTS if name in parts] if parts else []
            if hints != [expected]:
                raise Refused("the landing page prefetches different engine parts from its shim")
        home_page = home_page[:prefetch.start()] + home_page[prefetch.end():]
    for asset_url in asset.findall(home_page):
        if not lane.holds_picture(asset_url, "home/"):
            raise Refused(f"the landing page has a missing, unversioned, or mismatched photograph: {asset_url}")
    problem = rest_problem(lane.folder, lane.pages)
    if problem:
        raise Refused(problem)


def check_downloads(lane: Lane) -> None:
    """The download page names its binaries; the release workflow builds
    binaries under names it chooses. Nothing connects the two but agreement,
    and a disagreement is a 404 on the only page whose whole job is handing
    somebody a program. Renaming an asset must therefore fail here rather
    than on a visitor's click."""
    if "download" not in lane.pages:
        print("    this lane's revision has no download page")
        return
    linked = set(re.findall(r"releases/latest/download/([^\"']+)", lane.read("download/index.html")))
    if not linked:
        raise Refused("the download page links no release assets at all")
    workflow = HERE.parent / ".github" / "workflows" / "release.yml"
    if not workflow.exists():
        print(f"    {len(linked)} downloads linked (no release.yml here to check them against)")
        return
    built = set(re.findall(r"^\s*asset:\s*(\S+)\s*$", workflow.read_text(encoding="utf-8"), re.M))
    if linked - built:
        raise Refused(*(f"the download page links {name}, which no release job builds"
                        for name in sorted(linked - built)))
    print(f"    {len(linked)} downloads, every one of them built by release.yml")


#: What the page's shim says of the game so far, or `null` before it has run.
REPORT_JS = (
    "(() => { const r = window.__civvisBeta; return r ? "
    "{ready: r.ready, error: r.error, requests: r.requests, turns: r.turns, "
    "paints: r.paints, lastTurn: r.lastTurn, fullMapFrames: r.fullMapFrames, "
    "patchFrames: r.patchFrames, fullMapTiles: r.fullMapTiles, "
    "patchTiles: r.patchTiles, fullMapBytes: r.fullMapBytes, "
    "patchBytes: r.patchBytes} : null; })()"
)


def watch(dev: Devtools, seconds: float, min_turns: int) -> dict:
    """The page's last report of itself, once it has played `min_turns` turns
    or `seconds` have gone by."""
    print(f"==> watching for {seconds:.0f}s")
    booted = False
    deadline = time.time() + seconds
    report = {}
    last_line = 0.0
    while time.time() < deadline:
        report = dev.evaluate(REPORT_JS) or {}
        if report.get("error"):
            raise Refused(f"the engine failed: {report['error']}")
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
        if report.get("turns", 0) >= min_turns and report.get("lastTurn", 0) >= min_turns:
            break
        time.sleep(0.4)
    return report


#: When a first visit's world's file was in, and when its first frame's picture
#: sheets were asked for: what `sheets_problem` is given.
SHEETS_JS = (
    "(() => { const all = performance.getEntriesByType('resource'); "
    "const world = all.find((entry) => /\\/assets\\/openings\\/[^?]*\\.json\\.gz/.test(entry.name)); "
    "const sheets = all.filter((entry) => "
    "/\\/civ6-(unit-flags|yield-icons|city-banner-shields|unit-flag-plates)\\.[a-z]+(\\?|$)/.test(entry.name)); "
    "return { world: world ? world.responseEnd : null, sheets: sheets.map((entry) => entry.startTime) }; })()"
)

#: What asked for the script the simulator's page runs before its first frame.
SCRIPT_ASKED_BY_JS = (
    "performance.getEntriesByType('resource')"
    ".filter((entry) => /\\/app_debugger\\.js/.test(entry.name))"
    ".map((entry) => entry.initiatorType)"
)

#: What asks the page to hold its engine's opening answer against the baked one
#: whole: `opening=check`, and `played=check` on a shim from before 2026-12-09.
WHOLE = "opening=check&played=check"


class HeldBack:
    """The simulator's pages as a browser that holds no engine meets them, on
    a line slow enough that the engine is a while coming.

    A first visit draws its world from the build's bank while its engine is on
    its way (beta/bake_openings.mjs, `baked` in beta/shim.js) and is shown
    nothing more until that engine plays (operator 2026-12-09: "we don't want a
    recording. we want the simulation to start immediately and be blazingly
    fast, but nothing from a precomputed recording"). On the visit that was
    watched the engine arrives before the world is drawn and the bank is never
    read, so the visit is made again with the engine held back: the page draws
    its world, and is then watched for a turn it has no engine to have played.
    The engine is let go, and has to have made the world that was drawn (the
    page holds its opening answer against the baked one, whole) and to play it
    on."""

    def __init__(self, dev: Devtools, url: str, lane: Lane, seconds: float):
        self.dev, self.url, self.lane, self.seconds = dev, url, lane, seconds
        # A shim from before 2026-12-06 draws a baked world and says nothing
        # of whether the engine then made the same one.
        self.checks_opening = "report.opening.checked" in lane.shim
        self.noted = "civvis-engine-note" in lane.shim

    def problem(self, openings: Openings) -> str | None:
        """What is wrong with the first of the lane's baked worlds that is not
        drawn as it should be, or `None`."""
        # A browser that holds no engine: the visit above noted this build's
        # as held, and a page that finds the note draws nothing from the
        # bank. The note is taken away in each new page itself, before its
        # scripts run, so no visit depends on what the page before it was
        # doing when it was left.
        if openings.first_visit or openings.mode:
            self.dev.call("Page.addScriptToEvaluateOnNewDocument", {
                "source": "try { for (const key of ['civvis-engine-seen', 'civvis-engine-parts']) "
                          "localStorage.removeItem(key); } catch (_) {}"})
        try:
            problem = None
            if openings.first_visit:
                problem = self.first_visit()
            if openings.mode and not problem:
                problem = (self.other_page(openings.mode, openings.mode == openings.watched_mode)
                           or self.script_problem(openings.mode))
            # And the page that is watched and not played, as the first visit
            # was: where it watches through its first civilization's eyes its
            # world is baked as seen so, the shim having told the engine whose
            # eyes, and the world drawn is held whole against the engine's,
            # which is what says the engine was told.
            if openings.watched_mode and openings.watched_mode != openings.mode and not problem:
                problem = self.other_page(openings.watched_mode, True)
            return problem
        finally:
            Handler.engine_seconds = 0.0
            Handler.world_seconds = 0.0

    def first_visit(self) -> str | None:
        print("==> a first visit again, its engine held back")
        problem = self.visited(WHOLE, "a first visit", True)
        # Its first frame's picture sheets waited for its world's file,
        # which this server held back for that (`WORLD_FILE_SECONDS`),
        # on a build whose shim tells the page a file is on its way. The
        # shim alone decides that the check is made: a page that stops
        # listening to it is what the check is for.
        if problem or "CIVVIS_WORLD_FILE" not in self.lane.shim:
            return problem
        problem = sheets_problem(self.dev.evaluate(SHEETS_JS))
        if not problem:
            print("    its first frame's picture sheets were asked for once its world's file was in")
        return problem

    def other_page(self, mode: str, watched: bool) -> str | None:
        """One of the simulator's other pages, the same way. It opens on a
        world of its own, made by a request it posts before anything else,
        and draws that world from the bank while the engine is held back;
        the engine then has to have made the same world. Reached by the
        old link's `mode=`, which a static server can serve."""
        print(f"==> the {mode} page, its engine held back")
        return self.visited(f"mode={mode}&{WHOLE}", f"the {mode} page", watched)

    def script_problem(self, mode: str) -> str | None:
        """Why the script the page `mode` runs before its first frame was not
        asked for from the page's head first (`ahead_problem`), or `None`.

        Whether the loader's tag then takes that answer is the browser's
        cache's doing and cannot be read here: this server lets a browser keep
        nothing (`end_headers`), so the tag asks again, where the site
        sends the script to be kept for a year and it is one request
        (fifteen live first visits, 2026-12-06, three of them with the
        script still arriving when the tag was written)."""
        if 'meta[name="civvis-script-ahead"]' not in self.lane.page:
            return None
        asked = self.dev.evaluate(SCRIPT_ASKED_BY_JS) or []
        if asked[:1] != ["link"]:
            return (
                f"the {mode} page asked for the script its first frame waits on "
                f"{'only at the end of the page' if asked[:1] == ['script'] else f'as {asked}'}, not from its head")
        print("    the script its first frame waits on was asked for from the page's head")
        return None

    def visited(self, query: str, what: str, watched: bool) -> str | None:
        """Why `what`, visited at `query` with its engine held back, did
        not draw its world from the bank, or did not stand still while
        it had no engine, or drew a world that is not its engine's, or
        (`watched`: a world that plays itself) was not played on by its
        engine once that was in; `None` when it did all of them."""
        Handler.engine_seconds = HELD_ENGINE_SECONDS
        Handler.world_seconds = WORLD_FILE_SECONDS
        self.dev.call("Page.navigate", {"url": f"{self.url}?{query}"})
        drawn = self.read_until(
            query, lambda seen: seen["ready"] or (seen["opening"].get("baked") and seen["turns"] >= 1))
        later = drawn
        if drawn.get("opening", {}).get("baked") and not drawn.get("ready") and not drawn.get("error"):
            time.sleep(STILL_SECONDS)
            # Read once the note is up, on a shim that puts one up: it is
            # due well inside the wait, but a runner that is still
            # drawing the first frame runs the page's timers late, and
            # a page watched for longer is held to no less.
            later = self.read_until(
                query,
                lambda seen: not self.noted or seen["ready"] or "Loading the game engine" in (seen["note"] or ""))
        Handler.engine_seconds = 0.0
        after = self.read_until(
            query,
            lambda seen: seen["ready"] and (not self.checks_opening or bool(seen["opening"].get("checked")))
            and (not watched or seen["turns"] >= ENGINE_TURNS_WANTED))
        problem = self.drawn_problem(after, what) or still_problem(drawn, later, what, noted=self.noted)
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

    def read_until(self, query: str, done) -> dict:
        """What the page visited at `query` says of itself, once `done` holds
        of it or the page has failed; the last that was read if neither comes
        in time."""
        seen = {}
        deadline = time.time() + self.seconds
        while time.time() < deadline:
            try:
                seen = self.dev.evaluate(held_back_reading_js(query)) or {}
            except Exception:
                seen = {}
            if seen.get("error") or (seen and done(seen)):
                break
            time.sleep(0.2)
        return seen

    def drawn_problem(self, seen: dict, what: str) -> str | None:
        """Why the world a visit drew from the bank is not its engine's,
        or `None`: asked to, the page holds the engine's own opening
        answer against the baked one, whole."""
        opening = seen.get("opening") or {}
        if seen.get("error") or seen.get("presetError") or not seen.get("ready"):
            return f"with its engine held back {what} never started ({seen.get('error') or seen.get('presetError')})"
        if not opening.get("baked"):
            return f"with its engine held back {what} drew no world from the build's bank"
        if self.checks_opening and (not opening.get("checked") or opening.get("differed")):
            return f"the world {what} draws from the build's bank is not the world its engine makes"
        return None


def positive(value) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and value > 0


def marker_problems(lane: Lane, marker: str) -> list[str]:
    """What the build marker in the page's corner gets wrong: the commit, its
    age, the build's age and the size of the download, in that order."""
    problems = []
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
    viewer_source = lane.page + (lane.read("assets/app.js") if (lane.folder / "assets/app.js").is_file() else "")
    wasm_bytes, download_bytes = lane.build.get("wasm_bytes"), lane.build.get("download_bytes")
    # A lane runs its own revision's shim. A current one hands the viewer
    # the manifest's compressed download when it records one and the
    # module otherwise; one pinned from before the manifest counted the
    # download (2026-11-18) knows only the module. (Until 2026-11-22 both
    # lanes ran head's shim, and this read the download unasked.)
    counts_download = "download_bytes" in lane.shim
    shown_bytes = download_bytes if counts_download and positive(download_bytes) else wasm_bytes
    expected_size = None
    if not (all(token in viewer_source for token in ("formatBuildSize", "server_artifact_bytes"))
            and ("buildmark-size" in viewer_source or "Build size" in viewer_source)):
        print("    pinned legacy viewer has no build-size marker; accepting its commit/age contract")
    elif not positive(shown_bytes):
        problems.append(
            f"the build manifest has no positive integer size for its marker: "
            f"download_bytes={download_bytes!r} wasm_bytes={wasm_bytes!r}")
    else:
        expected_size = marker_size(viewer_source, shown_bytes)
        if expected_size not in marker:
            problems.append(f"the build marker does not show {expected_size!r}: {marker!r}")
    order = [marker.find(part) for part in (lane.build["short"][:7], "Commit is", "Build is", expected_size) if part]
    if any(position < 0 for position in order) or order != sorted(order):
        problems.append(
            f"the build marker order is not commit, commit age, build age{', build size' if expected_size else ''}: "
            f"{marker!r}")
    return problems


def say_what_was_seen(lane: Lane, report: dict, marker: str, painted, screenshot: str) -> None:
    """The facts of the visit that was watched, for the log."""
    wasm_bytes, download_bytes = lane.build.get("wasm_bytes"), lane.build.get("download_bytes")
    full_frames, patch_frames = report.get("fullMapFrames", 0), report.get("patchFrames", 0)
    print(f"    build       {lane.build['short']}")
    print(f"    engine      {f'{wasm_bytes:,} bytes' if positive(wasm_bytes) else 'size not recorded'}")
    if positive(download_bytes):
        print(f"    download    {download_bytes:,} bytes compressed")
    print(f"    marker      {marker}")
    print(f"    turns       {report.get('turns', 0)} (reached turn {report.get('lastTurn')})")
    print(
        f"    map delta   {patch_frames} patches / {report.get('patchTiles', 0):,} changed tiles / "
        f"{report.get('patchBytes', 0) / max(1, patch_frames):,.0f} bytes per frame after "
        f"{full_frames} complete map frame(s) / "
        f"{report.get('fullMapBytes', 0) / max(1, full_frames):,.0f} bytes per frame"
    )
    print(f"    repaints    {report.get('paints', 0)}")
    print(f"    canvas      {painted} distinct sampled colours")
    print(f"    screenshot  {screenshot}")


def play(dev: Devtools, url: str, lane: Lane, openings: Openings, args: argparse.Namespace) -> list[str]:
    """What is wrong with the lane as a browser at `url` sees it played."""
    dev.call("Runtime.enable")
    dev.call("Page.enable")
    # Without this the page never gets an animation frame and the whole
    # spectator loop stands still.
    dev.call(
        "Page.startScreencast",
        {"format": "jpeg", "quality": 40, "maxWidth": 800, "maxHeight": 500},
    )
    report = watch(dev, args.seconds, args.min_turns)

    shot = dev.call("Page.captureScreenshot", {"format": "png"})
    pathlib.Path(args.screenshot).write_bytes(base64.b64decode(shot["data"]))
    boot_failed = dev.evaluate("document.body.innerText.includes('CIVVIS boot failed')")
    painted = dev.evaluate(MAP_CANVAS_COLOURS_JS)
    marker = dev.evaluate("document.getElementById('buildmark')?.textContent || ''")

    held_back_problem = HeldBack(dev, url, lane, args.seconds).problem(openings)
    if openings.copied and (openings.first_visit or openings.mode):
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
        problems.append(f"only {report.get('turns', 0)} turns played, wanted {args.min_turns}")
    problems += map_delivery_problems(report, allow_legacy_full_map=args.allow_legacy_full_map)
    if held_back_problem:
        problems.append(held_back_problem)
    if boot_failed:
        problems.append("the page reported 'CIVVIS boot failed'")
    if isinstance(painted, int) and painted < 8:
        problems.append(f"the map canvas holds only {painted} distinct colours")
    problems += marker_problems(lane, marker)
    fatal = [line for line in dev.console if "favicon" not in line.lower() and line.strip()]
    for line in fatal[:8]:
        print(f"    console: {line[:180]}")
    problems += uncaught_problems(fatal)
    say_what_was_seen(lane, report, marker, painted, args.screenshot)
    return problems


def check(dist: pathlib.Path, args: argparse.Namespace) -> list[str]:
    """What is wrong with the lane `args` names of the bundle at `dist`, as it
    is played. One that cannot be played as it lies there is `Refused`."""
    print(f"==> checking the {args.mount} lane of the bundle at {dist}")
    lane = open_lane(dist, args.mount)
    check_scripts(lane)
    check_engine_deltas(lane)
    check_engine_halves(lane)
    openings = check_openings(lane)
    check_pictures(lane)
    print(f"    the viewer is relative-pathed for /{lane.at}; JS, WASM, and atlases are content-versioned")
    check_downloads(lane)

    if not args.no_gate:
        print("==> routing the exact directory to be deployed, under wrangler")
        problems = check_gate(dist)
        if problems:
            raise Refused(*problems, "FAILED: the site would not route correctly")
        print("    / is the stable lane and /test the head lane; each answers with its own pages and no others")

    if not pathlib.Path(args.chrome).exists():
        raise Refused(f"no Chrome at {args.chrome}; skipping the browser check")
    port = free_port()
    url = f"http://127.0.0.1:{port}/{lane.at}"
    httpd = serve(dist, port)
    try:
        print(f"==> opening {url} in headless Chrome")
        try:
            chrome = Chrome("verify", *BROWSER_FLAGS, url=url, binary=args.chrome)
        except RuntimeError as why:
            raise Refused(str(why)) from why
        try:
            return play(chrome.dev, url, lane, openings, args)
        finally:
            chrome.close()
    finally:
        httpd.shutdown()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dist", default=str(HERE / "dist"))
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
    if args.screenshot is None:
        args.screenshot = str(HERE / f"verify-{args.mount}.png")
    dist = pathlib.Path(args.dist).resolve()
    if not dist.is_dir():
        print(f"no build at {dist} — run ./beta/publish.sh first", file=sys.stderr)
        return 1

    try:
        problems = check(dist, args)
    except Refused as why:
        for line in why.args:
            print(f"    {line}", file=sys.stderr)
        return 1
    print()
    for problem in problems:
        print(f"FAILED: {problem}", file=sys.stderr)
    if problems:
        return 1
    print("this build plays. it is publishable.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
