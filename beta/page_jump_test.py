#!/usr/bin/env python3
"""A page shows its header and introduction at once, and the rest in one go.

Operator, 2026-12-05, from a Windows-on-ARM laptop with 4 GB of memory:
"optimize www.civvis.ai and related pages for slowetr computers like this
one."

Ten pages hold their figures in slots at the foot of the page, and a script
after each slot fills its part and shows it, not in the order the parts stand
in: ELO Rankings, the first part of Home, is drawn by its last script. A fast
computer runs every one of those scripts before its first paint. That laptop
painted between two of them: a table appeared under the introduction, and a
fifth of a second later ELO Rankings appeared over it and shoved it a whole
screen down, a layout shift of 0.20 to 0.45 in 10 of 33 loads.

From 2026-12-06 the first paint waited for the last script (`rel="expect"` on
a mark at the end of the page). None of the parts jumped, and the wait was 8
to 36 ms on files the laptop already had. On a line that has to bring the page
it was the whole download: at 50 KB a second, a slow telephone's, Civ
Analytics showed nothing at all for 3.4 s and Unreviewed Gen AI Charts for
2.8, and a browser that is not Chromium did not know the link and jumped.

So the first paint waits for the introduction alone, and what is under it is
laid out and not seen (`visibility: hidden`) until the parser is done with
the last script. Nothing seen can be moved, in any browser, and the header
and the introduction are there in 0.2 to 0.5 s on all ten (2026-12-22, the
processor held to a quarter, 30 loads at 50 and 200 KB a second: no shift over
0.0002, and the whole page no later than before).

Laid out, because the charts take their width from the page. Leaving the parts
out of the layout under a class was tried on 2026-12-06 and was worse on
Home: the footer was painted under the introduction and then thrown off the
screen (0.73 in 3 of 5 loads). The footer is hidden with them here.
"""

from __future__ import annotations

import contextlib
import http.server
import json
import pathlib
import re
import shutil
import subprocess
import sys
import threading
import time
import unittest
import urllib.request

BETA = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(BETA))
import minify_html  # noqa: E402
from verify import Devtools, find_chrome, free_port, fresh_profile, tether  # noqa: E402

# Every data-driven page whose sections are filled and shown by footer scripts.
PAGES = {
    "Home": "landing.html",
    "Tournaments": "tournaments.html",
    "ELO Rankings": "elo.html",
    "General": "general.html",
    "Win Analytics": "research.html",
    "Civ Analytics": "civs.html",
    "Civ AI Interpretability": "interpretability.html",
    "CIVVIS Performance": "performance.html",
    "Project Chronology": "chronology.html",
    "Unreviewed Gen AI Charts": "random.html",
}
LINK = '<link rel="expect" href="#intro-read" blocking="render">'
MARK = '<span id="intro-read" hidden></span>'
HOLD = ('<script data-reading>document.documentElement.classList.add("reading"); addEventListener("DOMContentLoaded", '
        '() => document.documentElement.classList.remove("reading"));</script>')
RULE = ".reading .intro ~ *, .reading main ~ * { visibility: hidden; }"


def page(file: str) -> str:
    return (BETA / file).read_text(encoding="utf-8").replace("\r\n", "\n")


def without_comments(html: str) -> str:
    return re.sub(r"<!--.*?-->", "", html, flags=re.S)


class TheIntroductionIsPaintedFirst(unittest.TestCase):
    def test_the_head_waits_for_the_introduction_and_hides_what_is_under_it(self):
        for name, file in PAGES.items():
            html = without_comments(page(file))
            head = html[html.index("<head>"):html.index("</head>")]
            self.assertEqual((html.count(LINK + "\n" + HOLD + "\n"), head.count(RULE)), (1, 1), name)
            self.assertIn(LINK, head, name)
            # A `<base>` before it would make `#intro-read` another document's, and the link would wait for nothing.
            self.assertNotIn("<base", head[:head.index(LINK)], name)
            # It is read before the page's rules and scripts: a link the parser meets after it has painted holds nothing.
            self.assertLess(head.index(LINK), head.index("<style"), name)
            self.assertNotIn("<script", head[:head.index(LINK)], name)

    def test_the_introduction_opens_the_page_with_everything_else_beside_it(self):
        # The rule hides what follows the introduction in `<main>` and what
        # follows `<main>`: a part anywhere else would be seen and could jump.
        for name, file in PAGES.items():
            html = without_comments(page(file))
            self.assertEqual(html.count('id="intro-read"'), 1, name)
            self.assertRegex(html, r'(?s)<main class="shell">\s*<p class="intro">((?!</p>).)*</p>\s*' + re.escape(MARK), name)
            self.assertNotIn("slots-read", html, name)
            # A part that says it is seen would be, whatever the rule over it says.
            self.assertNotRegex(html, r"visibility:\s*visible", name)

    def test_every_script_is_in_the_page(self):
        # One loaded from a file could show its part after the page is seen.
        for name, file in PAGES.items():
            for tag in re.findall(r"<script\b[^>]*>", without_comments(page(file))):
                self.assertNotRegex(tag, r"\b(defer|async|src|type=[\"']module)", f"{name}: {tag}")

    def test_the_publisher_s_minifier_leaves_it_standing(self):
        for name, file in PAGES.items():
            parts, _blocks = minify_html.split_html(page(file))
            small = "".join(parts)
            self.assertEqual(small.count(LINK), 1, name)
            self.assertEqual(small.count(MARK), 1, name)
            self.assertLess(small.index(LINK), small.index("</head>"), name)


class Half(http.server.BaseHTTPRequestHandler):
    """A page whose second half is sent when the test says so."""

    page, more = b"", threading.Event()

    def do_GET(self):
        if self.path.startswith("/favicon"):
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(self.page)))
        self.end_headers()
        cut = self.page.index(b"</main>")
        with contextlib.suppress(OSError):
            self.wfile.write(self.page[:cut])
            self.wfile.flush()
            self.more.wait(30)
            self.wfile.write(self.page[cut:])

    def log_message(self, *_):
        pass


class InABrowser(unittest.TestCase):
    def test_half_a_page_shows_its_introduction_and_the_rest_moves_nothing(self):
        chrome = find_chrome()
        if not pathlib.Path(chrome).exists() and not shutil.which(chrome):
            self.skipTest("no Chrome on this machine to open the pages in")
        site = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Half)
        threading.Thread(target=site.serve_forever, daemon=True).start()
        self.addCleanup(site.server_close)
        self.addCleanup(site.shutdown)
        profile, port = fresh_profile("civvis-page-jump-"), free_port()
        self.addCleanup(shutil.rmtree, profile, ignore_errors=True)
        browser = subprocess.Popen(
            [chrome, "--headless=new", f"--remote-debugging-port={port}", f"--user-data-dir={profile}",
             "--no-first-run", "--disable-gpu", "--window-size=1280,900", "about:blank"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        tether(browser)
        self.addCleanup(browser.wait)
        self.addCleanup(browser.terminate)
        target, deadline = None, time.time() + 60
        while target is None and time.time() < deadline:
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{port}/json", timeout=2) as answer:
                    target = next((one for one in json.load(answer) if one.get("type") == "page"), None)
            except OSError:
                time.sleep(0.2)
        self.assertIsNotNone(target, "Chrome never offered a debuggable page within 60s")
        dev = Devtools(target["webSocketDebuggerUrl"])
        dev.call("Page.enable")
        dev.call("Runtime.enable")
        dev.call("Page.addScriptToEvaluateOnNewDocument", {"source": (
            "window.moved = 0; new PerformanceObserver((seen) => { for (const one of seen.getEntries()) window.moved += one.value; })"
            ".observe({type: 'layout-shift', buffered: true});")})

        def until(expression: str, why: str) -> None:
            end = time.time() + 20
            while time.time() < end:
                with contextlib.suppress(Exception):  # the page may be between two documents
                    if dev.evaluate(expression):
                        return
                time.sleep(0.03)
            self.fail(why)

        for name, file in PAGES.items():
            with self.subTest(name):
                Half.more.clear()
                Half.page = page(file).encode("utf-8")
                address = f"http://127.0.0.1:{site.server_address[1]}/{file}"
                dev.call("Page.navigate", {"url": address})
                here = f"location.href === {json.dumps(address)} && "
                until(here + "performance.getEntriesByName('first-contentful-paint').length === 1", "nothing painted of half a page")
                self.assertEqual(dev.evaluate("document.readyState"), "loading")
                looks = ("JSON.stringify([getComputedStyle(document.querySelector('.intro')).visibility,"
                         " [...new Set([...document.querySelectorAll('.intro ~ *, .intro ~ * *')].map((n) => getComputedStyle(n).visibility))]])")
                self.assertEqual(json.loads(dev.evaluate(looks)), ["visible", ["hidden"]])
                Half.more.set()
                until(here + "document.readyState === 'complete'", "the rest of the page never came")
                self.assertEqual(json.loads(dev.evaluate(looks)), ["visible", ["visible"]])
                time.sleep(0.1)
                self.assertLess(dev.evaluate("window.moved"), 0.001)


if __name__ == "__main__":
    unittest.main()
