#!/usr/bin/env python3
"""The viewer plays in a browser that is told to keep nothing for a site.

Such a browser (Chrome's "block all cookies", Firefox's strictest setting, some
privacy extensions) throws at the first look at `localStorage`. On 2026-12-26
that look was in app.js, outside any `try`: the rest of the script never ran,
and civvis.ai was a black page with a menu. So the first script of
web/index.html gives such a visit a store in memory.

A page sent as a sandboxed document is refused in the same words, which is how
this file gets the refusal without a browser profile of its own.

    python3 beta/strict_settings_test.py
"""
from __future__ import annotations

import http.server
import json
import pathlib
import re
import threading
import time
import unittest

from headless import Chrome, chrome_installed

ROOT = pathlib.Path(__file__).resolve().parents[1]
VIEWER = (ROOT / "web/index.html").read_text(encoding="utf-8")
SCRIPT = re.search(r"<script data-lost-script>.*?</script>", VIEWER, re.DOTALL).group(0)
USE = """(() => {
  const answers = { flag: window.CIVVIS_NOTHING_KEPT, browsers: [], used: [] };
  for (const store of [localStorage, sessionStorage]) {
    answers.browsers.push(store instanceof Storage);
    const before = store.getItem("a");
    store.setItem("a", 1);
    store.setItem("b", "two");
    const held = [store.getItem("a"), store.length, [store.key(0), store.key(1)].sort().join(), store.key(2)];
    store.removeItem("a");
    answers.used.push([before, ...held, store.getItem("a"), store.length]);
    store.removeItem("b");
  }
  return JSON.stringify(answers);
})()"""


class Site(http.server.BaseHTTPRequestHandler):
    """`/kept` and `/refused` are a page with the viewer's first script; `/refused/lost` also names a script that never comes."""

    asked: list = []

    def log_message(self, *_):
        pass

    def do_GET(self):
        type(self).asked.append(self.path)
        lost = '<script src="/never.js"></script>' if self.path.endswith("/lost") else ""
        body = f"<!DOCTYPE html><html><head>{SCRIPT}</head><body>{lost}</body></html>".encode()
        self.send_response(503 if self.path.endswith(".js") else 200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        if self.path.startswith("/refused"):
            self.send_header("Content-Security-Policy", "sandbox allow-scripts")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


class WhatTheScriptsAskOfAStore(unittest.TestCase):
    def test_the_store_in_memory_has_all_of_it(self):
        asked = set()
        for path in [ROOT / "beta/shim.js", ROOT / "web/index.html", *(ROOT / "web/assets").glob("app*.js")]:
            asked |= set(re.findall(r"\b(?:local|session)Storage\.(\w+)", path.read_text(encoding="utf-8")))
        self.assertIn("getItem", asked)
        for name in asked:
            self.assertRegex(SCRIPT, rf"\b{name}(?:: \(|\(\) {{)",
                             f"a script uses `{name}` of the store: give it to the one in memory (web/index.html)")


class WhatAVisitorIsTold(unittest.TestCase):
    def test_no_reload_is_advised_where_webassembly_is_off(self):
        shim = (ROOT / "beta/shim.js").read_text(encoding="utf-8")
        words = shim[shim.index("function engineWords()"):]
        off = words.index('if (load.failed && typeof WebAssembly === "undefined")')
        self.assertLess(off, words.index("Reload the page to try again"))

    def test_a_page_without_javascript_says_what_it_needs(self):
        said = re.search(r"<noscript>(.*?)</noscript>", VIEWER, re.DOTALL)
        self.assertIsNotNone(said)
        self.assertIn("needs JavaScript", said.group(1))


@unittest.skipUnless(chrome_installed(), "Chrome is not installed")
class AVisit(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
        threading.Thread(target=cls.server.serve_forever, daemon=True).start()
        cls.chrome = Chrome("strict")

    @classmethod
    def tearDownClass(cls):
        cls.chrome.close()
        cls.server.shutdown()

    def open(self, path):
        Site.asked.clear()
        self.chrome.dev.call("Page.navigate", {"url": f"http://127.0.0.1:{self.server.server_port}{path}"})
        end = time.monotonic() + 20
        while time.monotonic() < end:
            if self.chrome.dev.evaluate(f"location.pathname === '{path}' && document.readyState === 'complete'"):
                return
            time.sleep(0.05)
        self.fail(f"{path} never opened")

    def test_a_refused_store_is_one_in_memory(self):
        self.open("/refused")
        answers = json.loads(self.chrome.dev.evaluate(USE))
        self.assertEqual((answers["flag"], answers["browsers"]), (True, [False, False]))
        self.assertEqual(answers["used"], [[None, "1", 2, "a,b", None, None, 1]] * 2)

    def test_a_store_that_answers_is_left_alone(self):
        self.open("/kept")
        answers = json.loads(self.chrome.dev.evaluate(USE))
        self.assertEqual((answers["flag"], answers["browsers"]), (False, [True, True]))
        self.assertEqual(answers["used"], [[None, "1", 2, "a,b", None, None, 1]] * 2)

    def test_a_lost_script_does_not_reload_a_page_that_cannot_count_it(self):
        self.open("/refused/lost")
        time.sleep(1)
        self.assertEqual(Site.asked.count("/refused/lost"), 1, Site.asked)


if __name__ == "__main__":
    unittest.main()
