#!/usr/bin/env python3
"""A viewer that lost one of its scripts on the way asks for itself once more.

On 2026-12-24 one of seven loads of civvis.ai/test at phone size came without
app.js: the request failed once and nothing asked again. The scripts after it
ran into names it defines, and the page stood there with its panels and no
map until somebody reloaded it. So the first script of web/index.html reloads
the page when one of its own scripts fails while the page is being read.

What must not happen is as important: a page that can never have the script
reloads once and stops, somebody else's script (an ad blocker stops those)
reloads nothing, and neither does a script asked for once the page is up,
where a game may be running.

    python3 beta/lost_script_test.py
"""
from __future__ import annotations

import collections
import http.server
import json
import pathlib
import re
import shutil
import subprocess
import threading
import time
import unittest
import urllib.request

from verify import Devtools, find_chrome, free_port, fresh_profile, tether

ROOT = pathlib.Path(__file__).resolve().parents[1]
VIEWER = (ROOT / "web/index.html").read_text(encoding="utf-8")
PUBLISH = (ROOT / "beta/publish.sh").read_text(encoding="utf-8")
SCRIPT = re.search(r"<script data-lost-script>.*?</script>", VIEWER, re.DOTALL).group(0)


class Site(http.server.BaseHTTPRequestHandler):
    """`/page/<scripts>`: a page with the viewer's first script and the named ones.

    A script named `once…` fails the first time it is asked for, one named
    `never…` always, and any other arrives. `late` in the query asks for the
    scripts after the page is up.
    """

    asked: collections.Counter = collections.Counter()
    other = 0

    def log_message(self, *_):
        pass

    def do_GET(self):
        path, _, query = self.path.partition("?")
        type(self).asked[path] += 1
        status, kind, body = 200, "text/html; charset=utf-8", ""
        if path.startswith("/page/"):
            names = path[len("/page/"):].split("+")
            sources = [f"http://127.0.0.1:{self.other}/{name[6:]}.js" if name.startswith("other-") else f"/{name}.js"
                       for name in names]
            if query == "late":
                body = "".join(f'const s = document.createElement("script"); s.src = "{source}"; document.body.append(s);'
                               for source in sources)
                body = f'<script>addEventListener("load", () => {{ {body} }});</script>'
            else:
                body = "".join(f'<script src="{source}"></script>' for source in sources)
            body = f"<!DOCTYPE html><html><head>{SCRIPT}</head><body>{body}</body></html>"
        elif path.endswith(".js"):
            kind = "text/javascript"
            lost = path.startswith("/never") or (path.startswith("/once") and type(self).asked[path] == 1)
            status, body = (503, "") if lost else (200, "window.arrived = (window.arrived || 0) + 1;")
        else:  # Chrome shows a page of its own for an empty answer
            body = "<!DOCTYPE html><title>between two pages</title>"
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(body.encode())))
        self.end_headers()
        self.wfile.write(body.encode())


class LostScript(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        try:
            chrome = find_chrome()
        except SystemExit:
            chrome = ""
        if not chrome or not (pathlib.Path(chrome).exists() or shutil.which(chrome)):
            raise unittest.SkipTest("no Chrome on this machine to open the page in")
        cls.servers = [http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site) for _ in range(2)]
        for server in cls.servers:
            threading.Thread(target=server.serve_forever, daemon=True).start()
            cls.addClassCleanup(server.server_close)
            cls.addClassCleanup(server.shutdown)
        cls.port, Site.other = (server.server_address[1] for server in cls.servers)
        profile, port = fresh_profile("civvis-lost-script-"), free_port()
        cls.addClassCleanup(shutil.rmtree, profile, ignore_errors=True)
        browser = subprocess.Popen(
            [chrome, "--headless=new", f"--remote-debugging-port={port}", f"--user-data-dir={profile}",
             "--no-first-run", "--no-sandbox", "--remote-allow-origins=*", "about:blank"],
            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        tether(browser)
        cls.addClassCleanup(browser.wait)
        cls.addClassCleanup(browser.terminate)
        deadline = time.monotonic() + 60
        while True:
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{port}/json", timeout=5) as answer:
                    page = next(target for target in json.load(answer) if target["type"] == "page")
                break
            except (OSError, StopIteration, ValueError):
                if time.monotonic() > deadline:
                    raise AssertionError("Chrome never offered a debuggable page within 60s")
                time.sleep(0.1)
        cls.dev = Devtools(page["webSocketDebuggerUrl"])
        cls.dev.call("Page.enable")

    def open(self, scripts: str, query: str = "") -> tuple[int, int]:
        """How often the page was asked for, and how many scripts it ended with."""
        path = f"/page/{scripts}"
        self.dev.call("Page.navigate", {"url": f"http://127.0.0.1:{self.port}/between"})
        self.dev.evaluate("sessionStorage.clear()")
        Site.asked.clear()
        self.dev.call("Page.navigate", {"url": f"http://127.0.0.1:{self.port}{path}?{query}"})
        settled, before = time.monotonic(), None
        # Still when nothing has been asked for, and the page has been up, for a second.
        while time.monotonic() - settled < 1:
            time.sleep(0.05)
            try:
                now = (sum(Site.asked.values()), self.dev.evaluate("document.readyState"))
            except RuntimeError:  # between two documents
                now = None
            if now != before or now is None or now[1] != "complete":
                settled, before = time.monotonic(), now
        return Site.asked[path], self.dev.evaluate("window.arrived || 0")

    def test_a_page_whose_script_was_lost_once_comes_back_whole(self):
        self.assertEqual(self.open("a+once-b+c"), (2, 3))

    def test_a_page_with_all_its_scripts_is_asked_for_once(self):
        self.assertEqual(self.open("a+b+c"), (1, 3))

    def test_a_script_that_never_arrives_reloads_the_page_once(self):
        self.assertEqual(self.open("a+never-b+c"), (2, 2))

    def test_somebody_elses_script_reloads_nothing(self):
        self.assertEqual(self.open("a+other-never-b+c"), (1, 2))

    def test_a_script_lost_once_the_page_is_up_reloads_nothing(self):
        self.assertEqual(self.open("once-late", "late"), (1, 0))


class Place(unittest.TestCase):
    """It hears of a lost script only when it runs before that script's tag."""

    def test_it_is_the_first_thing_in_the_head(self):
        self.assertTrue(VIEWER.startswith('<!DOCTYPE html>\n<html lang="en">\n<head>\n' + SCRIPT))

    def test_the_published_page_has_it_ahead_of_the_shim(self):
        block = PUBLISH[PUBLISH.index("lost = re.search("):]
        block = block[:block.index("\n\n")]
        for page in (VIEWER, VIEWER.replace(SCRIPT + "\n", "", 1)):
            with self.subTest(has_it=SCRIPT in page):
                names = {"re": re, "page": page, "head": "<head>", "preload": "",
                         "shim_named": '\n<link rel="preload" href="shim.js" as="script">'}
                exec(block, names)  # the publish step's own lines
                self.assertEqual(names["page"].count('<script src="shim.js"></script>'), 1)
                shim = names["page"].index('<script src="shim.js"></script>')
                self.assertEqual(names["page"].index("<script"), names["page"].index(SCRIPT) if SCRIPT in page else shim)
                self.assertLess(names["page"].index("<script"), shim + 1)


if __name__ == "__main__":
    unittest.main()
