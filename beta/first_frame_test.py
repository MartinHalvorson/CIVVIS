#!/usr/bin/env python3
"""The viewer draws the world the site opens on, and throws nothing doing it.

    python3 beta/first_frame_test.py

Until this, nothing before a merge ran the viewer's drawing on a world. The
tests of `beta/` that open a browser drive a page against a toy engine or a
world of three words (`shim_test.py`: `{"baked": "opening"}`), and the tests
of the scripts read their text. The first thing to draw a real world with a
tree's scripts was the publish, half an hour after the merge
(`beta/verify.py`, which plays each lane in a browser before it is uploaded).
A publish that refuses a lane uploads nothing, so a script that throws while
it draws stops everything merged after it from reaching civvis.ai until
somebody mends it.

On 2026-12-15 one did. A change to the minimap assigned to a `const`, on the
path a planet world's minimap is painted by, and the world the site opens on
is a planet. Its gate was green. The publish of 09:20Z refused the lane, and
the next one, and nothing reached the site for 76 minutes.
`script_warnings_test.py` has caught that one fault since, from the scripts'
text. This catches the kind, by drawing.

What it does, in a few seconds and with no engine built or downloaded:

  - stages this tree's viewer as a lane holds it: the page as
    `beta/publish.sh`'s own lines assemble it, the scripts, the shim;
  - gives it one world from the bank of the live test lane (civvis.ai/test):
    the state, rules and gene program a first visit is sent to draw before
    its engine has arrived, which is the world the site would open on now;
  - holds the engine back, as a slow line does, opens the page in Chrome and
    waits for it to draw;
  - asks what the publish asks of a page: did it throw
    (`verify.uncaught_problems`)?

What it does not do:

  - play a turn. It is the first frame, drawn from a baked world. The
    publish's own check plays each lane for 40 seconds with its engine and
    is still the whole check.
  - know this tree's engine. The world is the live engine's. A pull request
    that changes the engine may change what a world holds, and the viewer in
    it may rightly read what an older world has not got. So on a pull request
    that changes `src/` a throw is said, as a warning on the run, and does
    not fail it: failing would leave such a change with no way in. Today's
    scripts drew worlds baked two days and some 300 commits before them with
    nothing thrown (measured 2026-12-15), so that is a rare case. `main` runs
    the check on every push, engine changes included.
  - fail for the live site. A world that cannot be fetched, or read as a
    world, is a skipped check that says why. Only a world that was handed to
    the page can fail it.
"""

from __future__ import annotations

import gzip
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
import urllib.error
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent
sys.path.insert(0, str(HERE))

import changed_paths  # noqa: E402
import verify  # noqa: E402

#: The lane the world is taken from: head's, the newest engine there is.
LIVE = "https://civvis.ai/test/"

#: What a pull request has to change for this to have something to say, and
#: what it may not change for a throw to be held against it.
VIEWER = (
    "web/", "beta/shim.js", "beta/worker.js", "beta/publish.sh",
    "beta/verify.py", "beta/changed_paths.py", "beta/first_frame_test.py",
)
ENGINE = ("src/", "crates/", "Cargo.toml", "Cargo.lock", "build.rs")

#: The lines of `beta/publish.sh` that make the viewer's page a lane's: from
#: this line to the `PY` that closes it. They are run here as they are there.
ASSEMBLY = 'python3 - "$source_tree/web/index.html" "$out/index.html" "$out/assets" ${pages[@]+"${pages[@]}"} <<\'PY\'\n'
ASSEMBLY_END = "\nPY\n"

#: Where a publish writes the bank into the shim (`beta/bake_openings.mjs`).
PLACEHOLDER = "const OPENING_BANK = null;"

#: How long a page is given to draw its world, and how long it is then
#: watched: a picture sheet that arrives later draws again when it is in.
DRAW_SECONDS = 30.0
WATCH_SECONDS = 3.0

#: Run in the page before its own scripts. It counts what is drawn, so that
#: "the page drew" is not a question of what the viewer names its state, and
#: on the visit that asks for it refuses to draw: the check's own check.
REFUSED = "first-frame=refused"
REFUSAL = "first_frame_test: this visit's canvas refuses to draw"
COUNTING_JS = """(() => {
  const proto = CanvasRenderingContext2D.prototype, draw = proto.drawImage;
  window.__firstFrame = { drawn: 0 };
  const refused = location.search.includes(%s);
  proto.drawImage = function (...what) {
    window.__firstFrame.drawn += 1;
    if (refused) throw new TypeError(%s);
    return draw.apply(this, what);
  };
})()""" % (json.dumps(REFUSED), json.dumps(REFUSAL))

READING_JS = """(() => {
  const told = window.__civvisBeta || {};
  return { drawn: (window.__firstFrame || {}).drawn || 0,
           handed: !!(told.opening && told.opening.baked),
           error: told.error || null };
})()"""


def on_the_run(kind: str, title: str, words: str) -> None:
    """Say `words` on the run this is part of, where there is one: a
    message of one line, which `beta/run_tests.py` passes on for a script
    that passed. Nowhere else is it printed twice."""
    if os.environ.get("GITHUB_ACTIONS") == "true":
        print(f"::{kind} title={title}::{' '.join(words.split())}", flush=True)


class Unavailable(Exception):
    """The live site gave no world to draw: the check has nothing to say."""


def standing_down(paths: list[str] | None) -> str | None:
    """Why this pull request is not one to draw for, or None: its changed
    paths are known and none of them is the viewer's. Unknown, as on a
    developer's machine and on `main`, is never a reason."""
    if paths is None:
        return None
    if not any(changed_paths.touches(path, VIEWER) for path in paths):
        return "this pull request changes none of the viewer"
    return None


def engine_changed(paths: list[str] | None) -> bool:
    """Whether a throw may be this pull request's engine and not its scripts:
    it is known to change the engine, whose world the live one is then not."""
    return bool(paths) and any(changed_paths.touches(path, ENGINE) for path in paths)


def fetched(path: str) -> bytes:
    request = urllib.request.Request(
        LIVE + path, headers={"User-Agent": "civvis-first-frame-test", "Accept-Encoding": "identity"})
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            return response.read()
    except (OSError, urllib.error.URLError, ValueError) as error:
        raise Unavailable(f"{LIVE}{path.split('?')[0]} could not be fetched ({error})") from error


def world_of(body: bytes) -> dict:
    """A world's file as the bank holds it, gzip or not: what a first visit
    draws from. Raises `Unavailable` for anything else."""
    try:
        text = gzip.decompress(body) if body[:2] == b"\x1f\x8b" else body
        world = json.loads(text)
    except (OSError, EOFError, ValueError) as error:
        raise Unavailable(f"the live lane's world could not be read ({error})") from error
    if not isinstance(world, dict) or not {"state", "rules", "gene_program"} <= set(world):
        raise Unavailable("the live lane's world is not a state, its rules and its gene program")
    return world


def bank_of(shim: str) -> dict:
    """The bank of openings a published shim carries, or `Unavailable`."""
    try:
        banks = verify.shim_constants(shim, "OPENING_BANK")
    except Exception as error:  # a shim this tree's reader cannot read
        raise Unavailable(f"the live lane's bank could not be read ({error})") from error
    if len(banks) != 1 or not isinstance(banks[0], dict) or not isinstance(banks[0].get("seeds"), dict) \
            or not banks[0]["seeds"]:
        raise Unavailable("the live lane's shim carries no bank of openings")
    return banks[0]


def live_world() -> dict:
    """One world of the live test lane's bank, and what it is: `seed`,
    `bank` (the lane's, cut down to that seed), `file` (gzip), `build`."""
    bank = bank_of(fetched("shim.js").decode("utf-8", "replace"))
    seed, version = sorted(bank["seeds"].items())[0]
    body = fetched(f"assets/openings/{seed}.json.gz?v={version}")
    world = world_of(body)
    try:
        build = str(json.loads(fetched("build.json")).get("short"))
    except (ValueError, AttributeError):
        build = "?"
    own = {key: value for key, value in bank.items() if key not in ("seeds", "modes")}
    own["seeds"] = {seed: str(version)}
    return {"seed": seed, "bank": own, "build": build,
            "file": gzip.compress(json.dumps(world).encode("utf-8"), mtime=0)}


def pages_of(tree: pathlib.Path) -> list[str]:
    """The addresses a lane of this tree carries pages at: each page's own
    word for it, as `address` in `beta/publish.sh` reads it."""
    found = []
    for page in sorted((tree / "beta").glob("*.html")):
        stated = re.search(r'<link rel="canonical" href="https://civvis\.ai/([a-z][a-z0-9/-]*)/">',
                           page.read_text(encoding="utf-8"))
        if stated:
            found.append(stated.group(1))
    return found


def assembly_of(publish: str) -> str:
    """The lines of the publish script that assemble the viewer's page."""
    if publish.count(ASSEMBLY) != 1:
        raise AssertionError(
            "beta/publish.sh no longer assembles the viewer's page with the line this runs "
            f"({ASSEMBLY.strip()[:60]}...): point ASSEMBLY in beta/first_frame_test.py at the line that does")
    start = publish.index(ASSEMBLY)
    return publish[start:publish.index(ASSEMBLY_END, start) + len(ASSEMBLY_END)]


def stage(tree: pathlib.Path, out: pathlib.Path, world: dict) -> None:
    """This tree's viewer at `out` as a lane holds it, with `world` as the
    one world of its bank and an engine that is no engine."""
    out.mkdir(parents=True)
    for script in ("shim.js", "worker.js"):
        shutil.copy(tree / "beta" / script, out / script)
    shutil.copytree(tree / "web" / "assets", out / "assets")
    pages = pages_of(tree)
    ran = subprocess.run(
        ["bash", "-c",
         'set -euo pipefail\nsource_tree="$1"; out="$2"; shift 2; pages=("$@")\n'
         + assembly_of((tree / "beta" / "publish.sh").read_text(encoding="utf-8")),
         "first-frame", str(tree), str(out), *pages],
        capture_output=True, text=True, check=False)
    if ran.returncode != 0:
        raise AssertionError(
            "beta/publish.sh's own lines could not assemble this tree's page, as they could not in a publish:\n"
            + (ran.stdout + ran.stderr).strip()[-1500:])
    shim = (out / "shim.js").read_text(encoding="utf-8")
    if shim.count(PLACEHOLDER) != 1:
        raise AssertionError(f"beta/shim.js does not have exactly one `{PLACEHOLDER}` for a bank to be written at")
    (out / "shim.js").write_text(
        shim.replace(PLACEHOLDER, f"const OPENING_BANK = {json.dumps(world['bank'])};"), encoding="utf-8")
    openings = out / "assets" / "openings"
    openings.mkdir(parents=True, exist_ok=True)
    (openings / f"{world['seed']}.json.gz").write_bytes(world["file"])
    # No engine: a file that is sent too slowly to arrive while this watches.
    engine = b"\0asm\x01\0\0\0" + bytes(1 << 16)
    (out / "civvis.wasm").write_bytes(engine)
    stamp = {"commit": "0" * 40, "short": "first-frame", "built_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
             "commit_time": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "pages": pages,
             "wasm_bytes": len(engine)}
    (out / "build.json").write_text(json.dumps(stamp), encoding="utf-8")


def judged(seen: dict) -> list[str]:
    """What is wrong with a visit, as the publish would say it: the page
    threw. Nothing else is held against a first frame here."""
    return verify.uncaught_problems([line for line in seen["console"] if "favicon" not in line.lower()])


class Visits:
    """One Chrome and one server over a staged lane, for as many first
    visits as are asked of it."""

    def __init__(self, lane: pathlib.Path):
        self.held = verify.Handler.engine_seconds
        verify.Handler.engine_seconds = 3600.0
        port = verify.free_port()
        self.httpd = verify.serve(lane, port)
        self.url = f"http://127.0.0.1:{port}/"
        self.profile = verify.fresh_profile("civvis-first-frame-")
        debug_port = verify.free_port()
        self.chrome = subprocess.Popen(
            [verify.find_chrome(), "--headless=new", f"--remote-debugging-port={debug_port}",
             f"--user-data-dir={self.profile}", "--no-first-run", "--no-default-browser-check",
             "--disable-gpu", "--window-size=1600,1000", "--hide-scrollbars",
             # The browser the publish opens a lane in, flag for flag (`verify.main`).
             "--autoplay-policy=no-user-gesture-required", "about:blank"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.watchdog = verify.tether(self.chrome)
        try:
            target = None
            deadline = time.time() + 30
            while time.time() < deadline and target is None:
                try:
                    with urllib.request.urlopen(f"http://127.0.0.1:{debug_port}/json/list", timeout=2) as listing:
                        target = next((one for one in json.loads(listing.read())
                                       if one.get("type") == "page" and one.get("webSocketDebuggerUrl")), None)
                except (OSError, ValueError):
                    time.sleep(0.25)
            if target is None:
                raise AssertionError("Chrome never offered a page to drive")
            self.dev = verify.Devtools(target["webSocketDebuggerUrl"])
            self.dev.call("Runtime.enable")
            self.dev.call("Page.enable")
            self.dev.call("Page.addScriptToEvaluateOnNewDocument", {"source": COUNTING_JS})
            # Without this a headless page is never given a frame to draw in.
            self.dev.call("Page.startScreencast",
                          {"format": "jpeg", "quality": 40, "maxWidth": 800, "maxHeight": 500})
        except BaseException:
            self.close()
            raise

    def visit(self, query: str = "") -> dict:
        """A first visit by a browser that holds nothing of the site: what
        the page said of itself once it had drawn, and what it printed."""
        self.dev.call("Page.navigate", {"url": "about:blank"})
        self.dev.call("Storage.clearDataForOrigin", {"origin": self.url.rstrip("/"), "storageTypes": "all"})
        before = len(self.dev.console)
        self.dev.call("Page.navigate", {"url": self.url + (f"?{query}" if query else "")})
        seen = {"drawn": 0, "handed": False, "error": None}
        deadline = time.time() + DRAW_SECONDS
        drawn_at = None
        while time.time() < deadline:
            try:
                reading = self.dev.evaluate(f"location.href.startsWith({json.dumps(self.url)}) ? {READING_JS} : null")
            except Exception:
                reading = None
            if reading:
                seen = reading
                if drawn_at is None and seen["handed"] and seen["drawn"]:
                    drawn_at = time.time()
            if drawn_at is not None and time.time() - drawn_at >= WATCH_SECONDS:
                break
            time.sleep(0.2)
        seen["console"] = list(self.dev.console[before:])
        return seen

    def close(self) -> None:
        verify.Handler.engine_seconds = self.held
        try:
            self.chrome.terminate()
            self.chrome.wait(timeout=10)
        except Exception:
            self.chrome.kill()
        self.httpd.shutdown()
        self.httpd.server_close()
        shutil.rmtree(self.profile, ignore_errors=True)


class Drawn(unittest.TestCase):
    """The tests that draw: one staged lane, one browser, set up once and
    only when there is something to draw for and a world to draw."""

    paths: list[str] | None = None
    world: dict | None = None
    visits: Visits | None = None
    scratch: str | None = None
    unavailable: str | None = None

    @classmethod
    def setUpClass(cls):
        if cls is Drawn:
            raise unittest.SkipTest("the tests are in the classes made from this one")
        Drawn.paths = changed_paths.changed()
        reason = standing_down(Drawn.paths)
        if reason:
            raise unittest.SkipTest(reason)
        if Drawn.visits is not None:
            return
        if Drawn.unavailable:
            raise unittest.SkipTest(Drawn.unavailable)
        try:
            Drawn.world = live_world()
        except Unavailable as none:
            Drawn.unavailable = str(none)
            # Said on the run as well as in its log: a check that is skipped
            # every time, for a site a runner cannot reach, checks nothing.
            on_the_run("notice", "The viewer's first frame was not drawn", str(none))
            print(f"    first frame: not drawn, {none}", file=sys.stderr)
            raise unittest.SkipTest(str(none)) from none
        try:
            verify.find_chrome()
        except BaseException as none:
            if os.environ.get("GITHUB_ACTIONS") == "true":
                raise
            raise unittest.SkipTest(f"no Chrome to draw in ({none})") from none
        Drawn.scratch = tempfile.mkdtemp(prefix="civvis-first-frame-")
        lane = pathlib.Path(Drawn.scratch) / "lane"
        stage(REPO, lane, Drawn.world)
        Drawn.visits = Visits(lane)

    def said(self, seen: dict) -> str:
        world = Drawn.world or {}
        lines = [f"the world: seed {world.get('seed')} of {LIVE} at build {world.get('build')}; "
                 f"the page drew {seen['drawn']} picture(s), "
                 f"{'was' if seen['handed'] else 'was not'} handed the world, and printed:"]
        lines += [f"    {line[:400]}" for line in seen["console"][:8]] or ["    (nothing)"]
        lines.append("The publish opens this page the same way before it uploads (beta/verify.py) "
                     "and uploads nothing if it throws. Again, here: python3 beta/first_frame_test.py")
        return "\n".join(lines)


def tearDownModule():
    if Drawn.visits is not None:
        Drawn.visits.close()
        Drawn.visits = None
    if Drawn.scratch:
        shutil.rmtree(Drawn.scratch, ignore_errors=True)


class TheSitesOpeningWorld(Drawn):
    def test_it_is_drawn_and_nothing_is_thrown(self):
        seen = self.visits.visit()
        if not (seen["handed"] and seen["drawn"]) and not judged(seen):
            # Nothing was thrown and nothing was drawn: a bank this tree's
            # shim does not read as the live one wrote it, say. Not a first
            # frame, and not a fault this can name.
            self.skipTest("the page drew nothing from the live lane's world and threw nothing: "
                          "this check has nothing to say of it\n" + self.said(seen))
        problems = judged(seen)
        if problems and engine_changed(Drawn.paths):
            note = (f"first frame: {problems[0][:300]} This pull request changes the engine, so the live "
                    "site's world may be one its viewer no longer reads: not held against it, and worth a look.")
            on_the_run("warning", "The viewer threw drawing the live site's world", note)
            self.skipTest(note + "\n" + self.said(seen))
        if problems:
            self.fail(f"drawing the world the site opens on, {problems[0][:200]}\n" + self.said(seen))


class TheCheckCanFail(Drawn):
    def test_a_page_that_throws_while_it_draws_is_seen(self):
        seen = self.visits.visit(REFUSED)
        self.assertTrue(seen["drawn"], "the page was never asked to draw, so nothing here watches its drawing\n"
                        + self.said(seen))
        problems = judged(seen)
        self.assertTrue(problems, "a canvas that throws on every picture went unseen\n" + self.said(seen))
        self.assertTrue(any(REFUSAL in line for line in seen["console"]), self.said(seen))

    def test_and_the_refusal_is_that_visit_s_alone(self):
        # The visit after it is drawn on a canvas that draws. (Whether that
        # visit throws for a reason of the page's own is the other class's
        # to say, once.)
        self.visits.visit(REFUSED)
        seen = self.visits.visit()
        self.assertTrue(seen["drawn"], self.said(seen))
        self.assertFalse(any(REFUSAL in line for line in seen["console"]), self.said(seen))


class WhenItStandsDown(unittest.TestCase):
    def test_what_is_not_known_is_never_a_reason(self):
        self.assertIsNone(standing_down(None))
        self.assertFalse(engine_changed(None))

    def test_a_pull_request_that_changes_none_of_the_viewer(self):
        for paths in ([], ["src/ai/mod.rs"], ["docs/VERSION_CONTROL.md", "tools/civvis_collab.py"],
                      ["beta/landing.html", "beta/worker_test.py"], ["website/app.js"]):
            self.assertEqual(standing_down(paths), "this pull request changes none of the viewer", paths)

    def test_one_that_changes_any_of_it_is_drawn_for(self):
        for path in ("web/assets/app.js", "web/index.html", "web/assets/terrain-atlas.png", "beta/shim.js",
                     "beta/worker.js", "beta/publish.sh", "beta/verify.py", "beta/first_frame_test.py"):
            self.assertIsNone(standing_down(["README.md", path]), path)

    def test_a_throw_is_held_against_scripts_and_not_against_an_engine_change(self):
        self.assertFalse(engine_changed(["web/assets/app.js", "beta/shim.js"]))
        self.assertFalse(engine_changed([]))
        for path in ("src/ai/mod.rs", "src/server/state.rs", "crates/civvis-foundation/src/hex.rs",
                     "Cargo.toml", "Cargo.lock", "build.rs"):
            self.assertTrue(engine_changed(["web/assets/app.js", path]), path)
        self.assertFalse(engine_changed(["web/assets/app.js", "tests/fixtures/src/x.rs", "beta/src.html"]))


class WhatItIsGiven(unittest.TestCase):
    def test_the_publish_script_still_assembles_the_page_with_the_lines_this_runs(self):
        lines = assembly_of((HERE / "publish.sh").read_text(encoding="utf-8"))
        self.assertTrue(lines.startswith(ASSEMBLY) and lines.endswith(ASSEMBLY_END))
        self.assertIn("import", lines.splitlines()[1])
        with self.assertRaisesRegex(AssertionError, "point ASSEMBLY"):
            assembly_of("echo nothing of the kind\n")

    def test_the_shim_has_the_one_place_a_bank_is_written_at(self):
        self.assertEqual((HERE / "shim.js").read_text(encoding="utf-8").count(PLACEHOLDER), 1)

    def test_the_pages_of_a_lane_are_the_ones_that_state_an_address(self):
        pages = pages_of(REPO)
        self.assertIn("home", pages)
        self.assertIn("download", pages)
        self.assertEqual(len(pages), len(set(pages)))

    def test_a_world_is_read_gzip_or_not_and_nothing_else_is_a_world(self):
        world = {"state": {"turn": 1}, "rules": {}, "gene_program": {}}
        text = json.dumps(world).encode("utf-8")
        self.assertEqual(world_of(gzip.compress(text)), world)
        self.assertEqual(world_of(text), world)
        for body in (b"", b"<!doctype html><title>404</title>", b"\x1f\x8bnot gzip at all", b"[1, 2]",
                     json.dumps({"state": {}, "rules": {}}).encode("utf-8")):
            with self.assertRaises(Unavailable, msg=body[:20]):
                world_of(body)

    def test_a_bank_is_read_from_a_shim_as_published_and_nothing_else_is_a_bank(self):
        bank = {"settings": {"ms": 0}, "engine_pace": 0, "seeds": {"42": "abc"}, "modes": {}}
        self.assertEqual(bank_of(f"const x=1;const OPENING_BANK={json.dumps(bank)};const y=2;"), bank)
        for shim in ("", "const OPENING_BANK = null;", 'const OPENING_BANK={"seeds":{}};',
                     'const OPENING_BANK={"settings":{}};', "<!doctype html>"):
            with self.assertRaises(Unavailable, msg=shim[:30]):
                bank_of(shim)

    def test_what_is_wrong_with_a_visit_is_that_the_page_threw(self):
        thrown = "TypeError: Assignment to constant variable.\n    at drawPlanetMini (http://127.0.0.1/assets/app.js:27446:11)"
        self.assertEqual(len(judged({"console": [thrown, thrown]})), 1)
        self.assertIn("threw 2 time(s)", judged({"console": [thrown, thrown]})[0])
        self.assertEqual(judged({"console": []}), [])
        self.assertEqual(judged({"console": ["a warning with no stack", "Failed to load resource: favicon.ico"]}), [])


if __name__ == "__main__":
    unittest.main(verbosity=1)
