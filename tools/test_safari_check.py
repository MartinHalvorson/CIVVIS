#!/usr/bin/env python3
"""`safari_check.py` says what is wrong with a page, and nothing of a sound one.

On a Mac two small pages are opened as well: one where an element does move
when the page is laid out afresh, and one with an animation, a scrolled list
and a clock, where nothing is out of place.
"""

from __future__ import annotations

import functools
import http.server
import re
import shutil
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import safari_check  # noqa: E402
from safari_check import View  # noqa: E402

WORKFLOWS = Path(__file__).resolve().parent.parent / ".github" / "workflows"
PLAYS = View("", 1440, 900, plays=True)

FILLER = "".join(f"<p>{n}</p>" for n in range(120))
#: The attribute the question leaves behind is all that this page's fault is made of.
WRONG = f"<style>i {{ display: block; width: 40px }} body[style] i {{ width: 90px }}</style><body><i>turn 100</i>{FILLER}"
SOUND = f"""<style>@keyframes go {{ from {{ margin-left: 0 }} to {{ margin-left: 60px }} }}
  b {{ display: block; animation: go .2s forwards }} div {{ height: 50px; overflow: auto; container-type: inline-size }}</style>
  <body><b>slides in <u>once</u></b><div>{FILLER}</div><script>document.querySelector("div").scrollTop = 400</script>"""
BROKEN = f"<body>{FILLER}<script>nowhere()</script><img src='/none.png'>"


def answer(moved=0, turn="1", boxes=2348, worst=()):
    return {"boxes": boxes, "moved": moved, "turn": turn, "worst": list(worst)}


def lines(*answers, messages=()):
    return [*({"at": 5.0 * n + 5, "answer": a} for n, a in enumerate(answers)), {"messages": list(messages)}]


class WhatIsAFault(unittest.TestCase):
    def test_a_sound_page_has_none(self):
        self.assertEqual(safari_check.faults(PLAYS, lines(answer(turn="8"), answer(turn="90"))), [])

    def test_an_element_out_of_place_is_named(self):
        worst = [{"element": "strong", "text": "116", "px": 18}]
        found = safari_check.faults(PLAYS, lines(answer(turn="8"), answer(3, "116", worst=worst)))
        self.assertEqual(found, ['after 10 s 3 of 2348 elements stood in the wrong place: strong "116" by 18 px'])

    def test_a_game_that_stands_still_is_one_where_it_should_play(self):
        still = lines(answer(turn="1"), answer(turn="1"))
        self.assertEqual(safari_check.faults(PLAYS, still), ['the game stood still at "1"'])
        self.assertEqual(safari_check.faults(View("debugger", 1440, 900), still), [])

    def test_a_page_that_says_nothing_is_one(self):
        self.assertEqual(safari_check.faults(PLAYS, []), ["the page never answered", "the browser ended before its time"])
        self.assertIn("only 12 elements on the page", safari_check.faults(View("home", 1, 1), lines(answer(boxes=12))))

    def test_what_the_page_said_is_told_once(self):
        found = safari_check.faults(View("home", 1, 1), lines(answer(), messages=["x is not defined"] * 3))
        self.assertEqual(found, ["the page said: x is not defined"])

    def test_a_browser_that_measures_a_box_twice_is_no_fault(self):
        said = ["ResizeObserver loop completed with undelivered notifications. at https://civvis.ai/test/:0"]
        self.assertEqual(safari_check.faults(View("home", 1, 1), lines(answer(), messages=said)), [])

    def test_the_report_names_every_page_and_the_faults(self):
        text = safari_check.report("https://civvis.ai/test/", [(PLAYS, lines(answer(turn="8")), []), (View("debugger", 844, 390, True), [], ["it is empty"])])
        self.assertIn("1 of 2 pages are wrong", text)
        self.assertIn("| front page 1440x900 | 2,348 | 0 | 8 |", text)
        self.assertIn("**debugger 844x390 phone**\n- it is empty", text)


class WhenItRuns(unittest.TestCase):
    def test_it_looks_before_each_promotion_and_not_long_before(self):
        def minutes(name):
            minute, hours = re.search(r'cron: "(\d+) (\S+) \* \* \*"', (WORKFLOWS / name).read_text(encoding="utf-8")).groups()
            hours = range(0, 24, int(hours[2:])) if hours.startswith("*/") else map(int, hours.split(","))
            return [hour * 60 + int(minute) for hour in hours]
        if not (WORKFLOWS / "to-prod-auto-6h.yml").exists():
            self.skipTest("the promotion's workflow is not checked out here")
        looks = minutes("safari-auto-6h.yml")
        for promotion in minutes("to-prod-auto-6h.yml"):
            self.assertTrue(any(20 <= (promotion - look) % 1440 <= 60 for look in looks), promotion)


@unittest.skipUnless(sys.platform == "darwin" and shutil.which("swiftc"), "Safari's engine is on a Mac only")
class InSafarisEngine(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.directory = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.directory.cleanup)
        cls.root = Path(cls.directory.name)
        for name, page in (("wrong", WRONG), ("sound", SOUND), ("broken", BROKEN)):
            (cls.root / f"{name}.html").write_text(f"<!doctype html>{page}", encoding="utf-8")
        handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(cls.root))
        handler.func.log_message = lambda *_: None
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        cls.addClassCleanup(server.server_close)
        cls.addClassCleanup(server.shutdown)
        cls.site = f"http://127.0.0.1:{server.server_port}/"
        cls.program, cls.question = safari_check.build(cls.root)

    def found(self, name, **view):
        with mock.patch.object(safari_check, "WAITS", (3, 1)):
            view = View(f"{name}.html", 800, 600, **view)
            seen = safari_check.look(self.program, self.question, self.site, view, self.root)
        self.assertTrue((self.root / f"{view.name.replace(' ', '-')}-2.png").exists())
        return safari_check.faults(view, seen)

    def test_it_finds_the_element_that_is_out_of_place(self):
        found = self.found("wrong")
        self.assertIn('1 of 121 elements stood in the wrong place: i "turn 100" by 50 px', found[0])

    def test_it_leaves_alone_what_moves_by_itself(self):
        self.assertEqual(self.found("sound", phone=True), [])

    def test_it_tells_what_failed_on_the_page(self):
        found = " ".join(self.found("broken"))
        self.assertRegex(found, r"nowhere")
        self.assertRegex(found, r"could not load http.*/none\.png")


if __name__ == "__main__":
    unittest.main()
