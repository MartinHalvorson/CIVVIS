#!/usr/bin/env python3
"""Every page of the site, filled as the publish fills it, draws in a browser without an error.

A page's figures are drawn by a script in it, from a slot that is empty in the
tree. Read as text, a page whose script stops half way passes: on 2026-12-22 a
tidying of `performance.html` took out a function the next lines call, every
test was green, and the page published would have held its heading and the
words "This copy of the page has no figures".

The pages and what fills each are read off `publish.sh`. They are filled twice:
from a few of the ledger's real games (`sample_ledger.py`), the same on every
machine, where every section must be drawn; and from no ledger at all, where a
page may say what it lacks. In neither may a script stop.

    python3 beta/pages_draw_test.py
"""

from __future__ import annotations

import atexit
import concurrent.futures
import contextlib
import json
import lzma
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
import unittest.mock as mock
import urllib.request
from collections.abc import Callable

import sample_ledger
from verify import Devtools, find_chrome, free_port, fresh_profile, tether, uncaught_problems

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
SLOT = re.compile(r'<script type="application/json" id="([\w-]+)">\s*(.*?)\s*</script>', re.S)


#: The boxes a phone may still scroll sideways, by their first class. The row
#: of tournaments is made to be, with arrows.
SIDEWAYS = {
    "tournaments.html": ("tour-reel",),
}

#: With every fold open, each box that hides some of what is in it.
HIDDEN = """(() => {
  for (const fold of document.querySelectorAll("details")) fold.open = true;
  return [...document.querySelectorAll("body *")].filter((box) => box.clientWidth && box.scrollWidth > box.clientWidth + 2
      && ["auto", "scroll"].includes(getComputedStyle(box).overflowX))
    .map((box) => [box.classList[0] || box.id || box.tagName, box.scrollWidth - box.clientWidth, box.textContent.trim().replace(/\\s+/g, " ").slice(0, 60)]);
})()"""


#: With every fold open, the sections and figures that take no room.
UNDRAWN = """(() => {
  for (const fold of document.querySelectorAll("details")) fold.open = true;
  return [...document.querySelectorAll("section, figure")].filter((box) => !box.offsetHeight).map((box) => box.id || box.className);
})()"""


def fillers() -> dict[str, list[str]]:
    """Each page's file and the scripts that fill it, in the publish's order."""
    publish = (BETA / "publish.sh").read_text(encoding="utf-8")
    sources = dict(re.findall(r'^(\w+)_page="\$source_tree/beta/([\w-]+\.html)"$', publish, re.M))
    files = {at: sources[page] for at, page in re.findall(r'^(\w+)_at="\$\(address "\$(\w+)_page"', publish, re.M)}
    found: dict[str, list[str]] = {}
    for line in re.findall(r"^ +(?:fill \w+\.py .*|for filler in .*)$", publish, re.M):
        if "for filler in" in line:
            loop = re.findall(r"\w+\.py", line)
            page = re.search(r'fill "\$filler" "\$out/\$(\w+)_at/index\.html"', publish)[1]
        else:
            loop = re.findall(r"fill (\w+\.py)", line)
            page = re.search(r'"\$out/\$(\w+)_at/index\.html"', line)[1]
        if page in files and (BETA / files[page]).is_file():
            found.setdefault(files[page], []).extend(loop)
    return found


#: With every fold open, how far the page itself runs past the screen, and what
#: of it does.
PAST_THE_EDGE = """(() => {
  for (const fold of document.querySelectorAll("details")) fold.open = true;
  const edge = document.documentElement.clientWidth;
  if (document.documentElement.scrollWidth <= edge) return [];
  return [...document.querySelectorAll("body *")].filter((box) => box.clientWidth && box.getBoundingClientRect().right > edge + 1)
    .slice(0, 8).map((box) => [box.id || box.getAttribute("class") || box.tagName, Math.round(box.getBoundingClientRect().right - edge)])
    .concat([["the page", document.documentElement.scrollWidth - edge]]);
})()"""


def filled(stage: pathlib.Path, under: pathlib.Path, source: pathlib.Path, file: str, scripts: list[str]) -> pathlib.Path:
    page = under / file.replace(".html", "") / "index.html"
    page.parent.mkdir(parents=True)
    shutil.copy(BETA / file, page)
    for script in scripts:
        done = subprocess.run([sys.executable, str(BETA / script), str(source), str(page)], capture_output=True, text=True,
                              timeout=240, env={**os.environ, "GIT_NO_LAZY_FETCH": "1", "CIVVIS_FILL_CACHE": str(stage / "cache")})
        if done.returncode:
            raise AssertionError(f"{script} could not fill {file}: {done.stderr[-600:]}")
    return page


class _Chrome:
    """The one Chrome of this process, started when a page is first asked for
    and ended with the process. Starting one took 0.6 s on a fleet Mac and more
    on a hosted runner, and `random_page_test.py` started 116 of them."""

    running: "_Chrome | None" = None

    def __init__(self, chrome: str):
        self.profile, self.port = fresh_profile("civvis-pages-draw-profile-"), free_port()
        self.process = subprocess.Popen(
            [chrome, "--headless=new", f"--remote-debugging-port={self.port}", f"--user-data-dir={self.profile}",
             "--no-first-run", "--disable-gpu", "about:blank"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        tether(self.process)
        atexit.register(self.close)
        address, deadline = None, time.time() + 60
        while address is None and time.time() < deadline:
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{self.port}/json/version", timeout=2) as answer:
                    address = json.load(answer).get("webSocketDebuggerUrl")
            except OSError:
                time.sleep(0.05)
        if address is None:
            self.close()
            raise AssertionError("Chrome never offered a debugging address within 60s")
        self.dev = Devtools(address)

    def close(self) -> None:
        self.process.terminate()
        try:
            self.process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()
        shutil.rmtree(self.profile, ignore_errors=True)

    @classmethod
    def shared(cls, chrome: str) -> "_Chrome":
        """The running one, or a new one where it has died."""
        if cls.running is None or cls.running.process.poll() is not None or not cls.running.dev.alive:
            cls.running = cls(chrome)
        return cls.running

    def page(self) -> tuple[Devtools, Callable[[], None]]:
        """A page with a store and a cache of its own (a browser context, what
        an incognito window is), and what closes it."""
        context = self.dev.call("Target.createBrowserContext")["browserContextId"]
        target = self.dev.call("Target.createTarget", {"url": "about:blank", "browserContextId": context})["targetId"]
        dev = Devtools(f"ws://127.0.0.1:{self.port}/devtools/page/{target}")
        dev.call("Page.enable")
        dev.call("Runtime.enable")

        def close() -> None:
            with contextlib.suppress(RuntimeError):  # a Chrome that died took its pages with it
                self.dev.call("Target.disposeBrowserContext", {"browserContextId": context})
        return dev, close


def browser(test: unittest.TestCase | type[unittest.TestCase]) -> Devtools:
    """A page of Chrome for one test, or for one class of them, which nothing
    another page did can reach, closed when the test or the class is over."""
    chrome = find_chrome()
    if not pathlib.Path(chrome).exists() and not shutil.which(chrome):
        raise unittest.SkipTest("no Chrome on this machine to open the pages in")
    dev, close = _Chrome.shared(chrome).page()
    (test.addClassCleanup if isinstance(test, type) else test.addCleanup)(close)
    return dev


def opened(dev: Devtools, address: str, width: int, phone: bool = False) -> None:
    dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 900, "deviceScaleFactor": 1, "mobile": phone})
    dev.console.clear()
    dev.call("Page.navigate", {"url": address})
    deadline = time.time() + 30
    while time.time() < deadline:
        with contextlib.suppress(Exception):  # the page may be between two documents
            # Unreviewed Gen AI Charts draws its lower sections after it loads.
            if dev.evaluate(f"location.href === {json.dumps(address)} && document.readyState === 'complete' && !document.querySelector('html.drawing')"):
                break
        time.sleep(0.01)


class OneChrome(unittest.TestCase):
    """The pages of a script share a Chrome, and nothing that is in it."""

    def written(self, text: str) -> str:
        page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-one-chrome-")) / "index.html"
        self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
        page.write_text(text, encoding="utf-8")
        return page.as_uri()

    def test_a_page_finds_nothing_another_one_left(self):
        address = self.written("<script>window.found = localStorage.getItem('kept'); localStorage.setItem('kept', 'mine');</script>")
        first, second = browser(self), browser(self)
        opened(first, address, 700)
        self.assertIsNone(first.evaluate("window.found"))
        # What a page keeps reaches the next one when Chrome has written it
        # down, which a busy runner did after the next one had looked (#9252).
        # Not until it is there to be found does the other page's answer count.
        deadline = time.time() + 10
        while first.evaluate("window.found") != "mine" and time.time() < deadline:
            opened(first, f"{address}?{time.time()}", 700)
        self.assertEqual(first.evaluate("window.found"), "mine", "nothing is kept at all")
        opened(second, address, 320)
        self.assertIsNone(second.evaluate("window.found"))
        self.assertEqual([dev.evaluate("innerWidth") for dev in (first, second)], [700, 320])

    def test_a_page_is_closed_with_its_test_and_the_chrome_is_not(self):
        class Inner(unittest.TestCase):
            def test_it(inner):
                browser(inner)

        browser(self)
        shared = _Chrome.running
        pages = lambda: len([one for one in shared.dev.call("Target.getTargets")["targetInfos"] if one["type"] == "page"])
        before = pages()
        self.assertTrue(Inner("test_it").run().wasSuccessful())
        self.assertEqual(pages(), before)
        self.assertIs(_Chrome.running, shared)
        self.assertIsNone(shared.process.poll())

    def test_another_chrome_is_started_when_the_first_has_died(self):
        browser(self)
        shared = _Chrome.running
        shared.process.kill()
        shared.process.wait()
        dev = browser(self)
        self.assertIsNot(_Chrome.running, shared)
        self.assertEqual(dev.evaluate("6 * 7"), 42)

    def test_the_browser_named_in_the_environment_is_the_one(self):
        with mock.patch.dict(os.environ, {"CIVVIS_TEST_CHROME": "/nowhere/chrome"}):
            self.assertEqual(find_chrome(), "/nowhere/chrome")
            with self.assertRaises(unittest.SkipTest):
                browser(self)


class EveryPageDraws(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-pages-draw-"))
        cls.addClassCleanup(shutil.rmtree, stage, ignore_errors=True)
        source = sample_ledger.laid(stage)
        cls.drawn = cls.every_page(stage, "sample", source)
        # The same repository, so what a script keeps of the tree is read once.
        sample_ledger.taken_away(source)
        cls.bare = cls.every_page(stage, "bare", source)

    @staticmethod
    def every_page(stage: pathlib.Path, name: str, source: pathlib.Path) -> dict[str, pathlib.Path]:
        """Each page as the publish fills it from `source`, under `stage`."""
        with concurrent.futures.ThreadPoolExecutor(4) as pool:
            jobs = {file: pool.submit(filled, stage, stage / name, source, file, scripts) for file, scripts in fillers().items()}
        return {file: job.result() for file, job in jobs.items()}

    def test_the_publish_s_pages_are_found(self):
        found = fillers()
        self.assertGreaterEqual(len(found), 10, found)
        self.assertIn("home_rankings.py", found["landing.html"])
        self.assertEqual(found["performance.html"], ["performance_page.py"])
        self.assertIn("civs_page.py", found["random.html"])

    def test_the_sample_names_no_machine_and_no_mailbox(self):
        # Packed, it is closed to `tools/test_no_personal_information.py`.
        text = lzma.decompress(sample_ledger.SAMPLE.read_bytes()).decode("utf-8")
        self.assertEqual(re.findall(r"/(?:Users|home)/\w+|[\w.]+@[\w-]+\.\w+", text), [])

    def test_each_page_draws_every_section_and_no_script_stops(self):
        dev = browser(self)
        for file, page in self.drawn.items():
            slots = dict(SLOT.findall(page.read_text(encoding="utf-8")))
            self.assertNotIn("null", slots.values(), f"{file}: the sample fills every slot; take it again (sample_ledger.py)")
            # The narrowest phone in use is read as one: its scrollbar takes no
            # room, so that is 320 px on every machine that runs this. A window
            # as narrow with a scrollbar that takes 15 of it leaves 305.
            for width in (1280, 390, 320, 305):
                with self.subTest(page=file, width=width):
                    opened(dev, f"{page.as_uri()}?{width}", width, phone=width <= 320)
                    self.assertEqual(uncaught_problems(dev.console), [])
                    empty = dev.evaluate("[...document.querySelectorAll('[id$=\"-empty\"]')].filter((n) => n.offsetHeight)"
                                         ".map((n) => n.textContent.trim()).join()")
                    self.assertEqual(empty, "", f"given {', '.join(slots)} and says it has nothing")
                    self.assertEqual(dev.evaluate(UNDRAWN), [], "sections not drawn; if one reads something new of a "
                                     "run's summary, take the sample again (sample_ledger.py)")
                    if width == 390:
                        hidden = dev.evaluate(HIDDEN)
                        self.assertEqual([box for box in hidden if box[0] not in SIDEWAYS.get(file, ())], [],
                                         "a phone has these off the edge of their box: its class, the px, its first words")
                    if width <= 320:
                        self.assertEqual(dev.evaluate(PAST_THE_EDGE), [], "the whole page scrolls sideways: what is past the edge, and the px")

    def test_with_no_ledger_no_script_stops(self):
        dev = browser(self)
        for file, page in self.bare.items():
            with self.subTest(page=file):
                opened(dev, page.as_uri(), 1280)
                self.assertEqual(uncaught_problems(dev.console), [])


@unittest.skipUnless(shutil.which("node"), "needs node to run the pages' own formatters")
class Numbers(unittest.TestCase):
    """The pages that write thousands of numbers group a whole number's digits themselves.

    `toLocaleString` takes the browser about 0.05 ms a number on a slow
    computer: 4,384 of them were 220 of the 520 ms Civ Analytics took to show
    anything. The text has to be the same, whatever it is given.
    """

    def test_a_number_reads_as_the_browser_would_write_it(self):
        found = 0
        for name in ("civs.html", "random.html", "tournaments.html", "general.html", "landing.html", "research.html",
                     "scoreboard/table.js"):
            source = (BETA / name).read_text(encoding="utf-8")
            formatters = re.findall(r"^ *const (?:fmt|num|count) = (\(n\) => .*toLocaleString.*);$", source, re.M)
            self.assertEqual(source.count("toLocaleString("), len(formatters), f"{name}: a number written another way")
            for formatter in formatters:
                found += 1
                self.assertIn("Number.isSafeInteger(", formatter, name)
                subprocess.run([shutil.which("node"), "-e", """
const assert = require("node:assert/strict"), ours = FORMATTER, theirs = n => Number(n).toLocaleString("en-US");
for (const n of [0, 7, 999, 1000, 12345, 999999, 1e6, 1234567890, 2 ** 53 - 1, 2 ** 53, 1e21, -1, -999, -1000, -1234567,
                 .5, 1234.5678, -9876.54321, "12345", "", "1234.5", Infinity, -Infinity])
  assert.equal(ours(n), theirs(n), String(n));
""".replace("FORMATTER", formatter)], check=True)
        self.assertEqual(found, 12)


if __name__ == "__main__":
    unittest.main()
