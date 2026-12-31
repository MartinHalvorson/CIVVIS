#!/usr/bin/env python3
"""The site watch sees what is down, asks again before it says so, and says it once."""

import re
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import site_watch as watch  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
PAGES = {
    "": b'<script src="shim.js?v=0a1b"></script>',
    "shim.js?v=0a1b": b'x="civvis.wasm?v=2c3d",y="assets/engine-halves/4e5f.wasm?v=4e5f"',
    "civvis.wasm?v=2c3d": b"\0asm",
    "home/": b'<form id="report-form">',
    watch.DOWNLOADS: " ".join(watch.FILES).encode(),
}
RELEASE = {"assets": [{"name": name, "state": "uploaded", "size": 30_000_000} for name in watch.FILES]}


class Site(unittest.TestCase):
    def setUp(self):
        self.pages, self.release, self.calls, self.issues = dict(PAGES), RELEASE, [], []
        for name, stand_in in (("get", self.get), ("api", self.api)):
            patch = mock.patch.object(watch, name, stand_in)
            patch.start()
            self.addCleanup(patch.stop)

    def get(self, path, limit=None):
        if path.startswith("github/"):
            return 302, b"", "https://github.com/o/r/" + path
        answer = self.pages.get(path, 404)
        return (answer, b"", "") if isinstance(answer, int) else (200, answer[:limit], "")

    def api(self, path, *, method="GET", data=None):
        if "releases/tags" in path:
            return self.release
        if method == "GET":
            return self.issues
        self.calls.append((method, path.rsplit("issues", 1)[1], data))
        return {"number": 7}


class TheLook(Site):
    def test_a_site_in_order_has_nothing_wrong(self):
        self.assertEqual(watch.look("o/r"), {})

    def test_each_part_is_seen_when_it_is_down(self):
        for path, name in (("", "The front page"), ("civvis.wasm?v=2c3d", "The game's engine"),
                           ("home/", "The home page"), (watch.DOWNLOADS, "The download page")):
            with self.subTest(path=path), mock.patch.dict(self.pages, {path: 503}):
                self.assertIn("503", watch.look("o/r")[name])

    def test_the_original_setup_link_can_move_to_the_steam_mod_page(self):
        for location in ("/" + watch.STEAM_MOD, watch.SITE + watch.STEAM_MOD):
            with mock.patch.object(watch, "get", side_effect=[
                (301, b"", location), (200, PAGES[watch.DOWNLOADS], "")
            ]) as get:
                watch.download_page("o/r")
                get.assert_called_with(watch.STEAM_MOD)
        for answer in [(301, b"", "/home/"), (200, b"no files", ""), (404, b"", "")]:
            with mock.patch.object(watch, "get", side_effect=[(301, b"", "/" + watch.STEAM_MOD), answer]):
                with self.assertRaises(ValueError):
                    watch.download_page("o/r")

    def test_a_page_in_place_of_the_engine_is_seen(self):
        self.pages["civvis.wasm?v=2c3d"] = b"<!DOCTYPE html>"
        self.assertEqual(list(watch.look("o/r")), ["The game's engine"])

    def test_a_release_without_a_whole_file_is_seen(self):
        short = [dict(asset) for asset in RELEASE["assets"]]
        short[2]["size"] = 12
        self.release = {"assets": short}
        self.assertIn(watch.FILES[2], watch.look("o/r")["The app's files"])

    def test_what_comes_back_on_a_further_look_is_not_reported(self):
        self.pages["home/"], waits = 502, []

        def sleep(seconds):
            waits.append(seconds)
            self.pages["home/"] = PAGES["home/"]

        self.assertEqual(watch.look_again("o/r", sleep), {})
        self.assertEqual(waits, [30])
        self.pages["home/"] = 502
        self.assertEqual(list(watch.look_again("o/r", lambda _: None)), ["The home page"])

    def test_the_pages_of_this_tree_hold_what_is_looked_for(self):
        for page, wanted in (("beta/landing.html", ('id="report-form"',)), ("beta/battle.html", watch.FILES)):
            path = ROOT / page
            if path.is_file():
                text = path.read_text(encoding="utf-8")
                for piece in wanted:
                    self.assertIn(piece, text, f"{page} has changed: tell tools/site_watch.py")


class TheWord(Site):
    WRONG = {"The home page": "answers 503"}

    def issue(self, state, body=None):
        return {"number": 7, "title": watch.TITLE, "state": state, "body": body or watch.compose("owner/repo", self.WRONG)}

    def test_the_first_time_an_issue_opens_and_names_the_owner(self):
        watch.update("owner/repo", self.WRONG)
        (_, _, opened), (_, where, word) = self.calls
        self.assertIn("- **The home page** answers 503", opened["body"])
        self.assertEqual(where, "/7/comments")
        self.assertTrue(word["body"].startswith("@owner: The home page."), word)

    def test_it_says_how_to_put_the_build_before_back(self):
        button = "https://github.com/owner/repo/actions/workflows/site-back-manual-only.yml"
        self.assertIn(button, watch.compose("owner/repo", self.WRONG))
        self.assertNotIn(button, watch.compose("owner/repo", {"The app's files": "answers 404"}))
        self.assertTrue((ROOT / ".github/workflows/site-back-manual-only.yml").is_file())
        self.assertLessEqual({"The app's files"}, set(watch.CHECKS))

    def test_while_it_lasts_nothing_more_is_said(self):
        self.issues = [self.issue("open")]
        watch.update("owner/repo", self.WRONG)
        self.assertEqual(self.calls, [])
        watch.update("owner/repo", {**self.WRONG, "The front page": "answers 503"})
        self.assertEqual([(method, where) for method, where, _ in self.calls], [("PATCH", "/7")])

    def test_it_closes_with_a_word_and_opens_again_the_next_time(self):
        self.issues = [self.issue("open")]
        watch.update("owner/repo", {})
        self.assertEqual([data for _, _, data in self.calls], [{"body": "Everything answers again."}, {"state": "closed"}])
        self.calls.clear()
        self.issues = [self.issue("closed")]
        watch.update("owner/repo", {})
        self.assertEqual(self.calls, [])
        watch.update("owner/repo", self.WRONG)
        self.assertEqual([where for _, where, _ in self.calls], ["/7", "/7/comments"])
        self.assertEqual(self.calls[0][2]["state"], "open")


class TheWorkflow(unittest.TestCase):
    def test_it_checks_out_what_the_tool_imports(self):
        workflow = (ROOT / ".github/workflows/site-watch-auto-15.yml").read_text(encoding="utf-8")
        source = (ROOT / "tools/site_watch.py").read_text(encoding="utf-8")
        ours = {name for name in re.findall(r"^import (\w+)", source, re.M) if (ROOT / f"tools/{name}.py").is_file()}
        self.assertEqual(ours, {"_common"})
        for name in {"site_watch", *ours}:
            self.assertIn(f"/tools/{name}.py\n", workflow)


if __name__ == "__main__":
    unittest.main()
