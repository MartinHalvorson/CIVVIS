#!/usr/bin/env python3
"""Which addresses of the site run its Worker (`beta/_routes.json`).

The free plan allows 100,000 runs a day, and a file Pages sends by itself
costs none. On 2026-12-24 the site had spent 75,000 by noon UTC, and a page
left open was found to read `build.json` through the Worker every time a world
ended, 240 times an hour. So what is asked for without end is kept from the Worker, and what only
the Worker can answer is not.
"""

from __future__ import annotations

import json
import pathlib
import re
import sys
import unittest

BETA = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(BETA))
from verify import ADDRESSES  # noqa: E402

ROUTES = json.loads((BETA / "_routes.json").read_text(encoding="utf-8"))
WORKER = (BETA / "_worker.js").read_text(encoding="utf-8")
SIMULATOR = re.findall(r'"?([a-z-]+)"?: "', re.search(r"const SIMULATOR_PAGES = \{(.*?)\};", WORKER).group(1))


def matches(rule: str, path: str) -> bool:
    return re.fullmatch(".*".join(map(re.escape, rule.split("*"))), path) is not None


def runs_the_worker(path: str) -> bool:
    return (any(matches(rule, path) for rule in ROUTES["include"])
            and not any(matches(rule, path) for rule in ROUTES["exclude"]))


class Routes(unittest.TestCase):
    def test_what_is_asked_for_without_end_does_not_run_the_worker(self):
        for path in ("/build.json", "/test/build.json", "/github", "/github/issues/12",
                     "/github.git/info/refs", "/wp-login.php", "/blog/xmlrpc.php", "/.env", "/.git/config"):
            with self.subTest(path=path):
                self.assertFalse(runs_the_worker(path))

    def test_a_page_left_without_its_engine_does_not_run_the_worker(self):
        # `shim.js` answers these in the page. One that never got it asks the
        # site for the first three every two seconds and for the last every
        # five, for as long as it is open. On 2026-12-31 a few such test pages
        # had spent half of the day's runs by noon UTC.
        shim = (BETA / "shim.js").read_text(encoding="utf-8")
        engine = re.findall(r'"(/[^"]+)"', re.search(r"const ENGINE_ROUTES = new Set\(\[(.*?)\]\);", shim, re.S).group(1))
        for path in ("/state", "/rules", "/gene-program", "/machine-metrics"):
            with self.subTest(path=path):
                self.assertIn(path, engine)
                self.assertFalse(runs_the_worker(path))

    def test_what_every_site_is_asked_for_does_not_run_the_worker(self):
        # A crawler reads robots.txt before each visit and the page list after
        # it; a phone asks for an icon when a page is shared or kept; a scanner
        # asks for another kind of server's files. The two the site has are
        # plain files, and the rest have no file: Pages answers 404 by itself.
        for path in ("/robots.txt", "/sitemap.xml", "/favicon.ico", "/apple-touch-icon.png",
                     "/apple-touch-icon-precomposed.png", "/apple-touch-icon-120x120.png", "/ads.txt",
                     "/app-ads.txt", "/security.txt", "/humans.txt", "/login.asp", "/a/b/default.aspx",
                     "/index.jsp", "/cgi-bin/luci", "/a/test.cgi", "/config.env", "/backup.sql", "/site.bak"):
            with self.subTest(path=path):
                self.assertFalse(runs_the_worker(path))

    def test_the_test_lanes_own_list_stays_with_the_worker(self):
        # Everything under /test is sent `noindex` by the Worker.
        for path in ("/test/robots.txt", "/test/sitemap.xml"):
            with self.subTest(path=path):
                self.assertTrue(runs_the_worker(path))

    def test_what_only_the_worker_can_answer_runs_it(self):
        self.assertIn("debugger", SIMULATOR)
        pages = [f"/{name}{slash}" for name in ADDRESSES for slash in ("", "/")]
        files = ["/", "/index.html", "/civvis.wasm", "/shim.js", "/worker.js", "/assets/app.js", "/report",
                 "/assets/openings/7.json.gz", "/charts/civ-analytics/tables.json", "/charts/",
                 "/assets/engine-halves/438acc9783e3b2f2.wasm", "/assets/engine-deltas/21834a7c3e0eebf5.bin.gz",
                 "/assets/engine-deltas/index.json", "/assets/civ6-unit-flags.webp", "/versions.json",
                 "/home/assets/watch-civ.jpg"]
        for path in [*pages, *files, *(f"/{name}" for name in SIMULATOR)]:
            for address in (path, f"/test{path}"):
                with self.subTest(address=address):
                    self.assertTrue(runs_the_worker(address))

    def test_the_file_is_one_pages_takes(self):
        rules = ROUTES["include"] + ROUTES["exclude"]
        self.assertEqual(ROUTES["version"], 1)
        self.assertLessEqual(len(rules), 100)
        for rule in rules:
            self.assertTrue(rule.startswith("/") and len(rule) <= 100, rule)

    def test_every_source_address_kept_from_the_worker_is_forwarded(self):
        lines = (BETA / "_redirects").read_text(encoding="utf-8").splitlines()
        forwards = [line.split() for line in lines if line and not line.startswith("#")]
        kept = [rule for rule in ROUTES["exclude"] if rule.startswith("/github")]
        forwards = [rule for rule in forwards if rule[0].startswith("/github")]
        self.assertEqual(sorted(source for source, _, _ in forwards), sorted(kept))
        for source, target, status in forwards:
            git = ".git" if source.startswith("/github.git") else ""
            rest = "/:splat" if source.endswith("/*") else ""
            self.assertEqual((target, status), (f"https://github.com/__CIVVIS_REPOSITORY__{git}{rest}", "302"))

    def test_pages_answers_what_only_the_worker_knows_when_the_day_is_spent(self):
        # Past the day's 100,000 runs Pages goes on without the Worker (fail
        # open). The seven simulator addresses and the ones a page has left
        # have no file, so without these rules each was a 404 (2026-12-26).
        lines = (BETA / "_redirects").read_text(encoding="utf-8").splitlines()
        rules = [tuple(line.split()) for line in lines if line and not line.startswith("#")]
        moved = dict(re.findall(r'^ +"?([a-z/-]+)"?: "([^"]+)",$',
                                re.search(r"const MOVED = \{\n(.*?)\n\};", WORKER, re.S).group(1), re.M))
        self.assertEqual(len(SIMULATOR), 7)
        self.assertIn("tournaments", moved)
        wanted = []
        for lane in ("", "/test"):
            for name in SIMULATOR:
                wanted += [(f"{lane}/{name}", f"{lane}/", "200"), (f"{lane}/{name}/", f"{lane}/{name}", "301")]
            for name in ("charts", *moved):
                page = moved.get(name, "charts/general")
                while page in moved:
                    page = moved[page]
                wanted += [(f"{lane}/{name}", f"{lane}/{page}/", "302"), (f"{lane}/{name}/", f"{lane}/{page}/", "302")]
        self.assertEqual(sorted(rule for rule in rules if not rule[0].startswith("/github")), sorted(wanted))
        # Pages reads the first rule that fits, exact addresses before a `*`.
        first_star = next(at for at, rule in enumerate(rules) if "*" in rule[0])
        self.assertTrue(all("*" in rule[0] or rule[0].startswith("/github") for rule in rules[first_star:]))

    def test_a_report_the_worker_never_saw_is_offered_to_github(self):
        page = (BETA / "landing.html").read_text(encoding="utf-8")
        self.assertIn("} else if (answer.status >= 500 || !filed.error) {", page)

    def test_the_head_lane_leaves_its_copies_of_the_shell_behind(self):
        workflow = (BETA.parent / ".github/workflows/to-test-auto-30.yml").read_text(encoding="utf-8")
        self.assertIn("rm -f site/test/{_worker.js,404.html,_routes.json,_redirects,_headers}\n", workflow)


if __name__ == "__main__":
    unittest.main()
