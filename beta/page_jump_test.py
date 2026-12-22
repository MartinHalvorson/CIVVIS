#!/usr/bin/env python3
"""A page whose parts are shown by scripts at its foot is not painted until they have all run.

Operator, 2026-12-05, from a Windows-on-ARM laptop with 4 GB of memory:
"optimize www.civvis.ai and related pages for slowetr computers like this
one."

Home, Tournaments and ELO Rankings each hold their figures in slots at the
foot of the page, and a script after each slot fills its part and shows it.
The parts are not shown in the order they stand in: ELO Rankings, the first
part of all three pages, is drawn by the last script (it is one block, the
same on the three, and on Home it has to come after the benchmark's). A fast
computer runs every one of those scripts before its first paint. That laptop
painted between two of them: the benchmark's table appeared under the
introduction, and a fifth of a second later ELO Rankings appeared over it and
shoved it a whole screen down.

Measured there on 2026-12-06 (Edge, `/test` on `e99cdaa`, the layout shift
score a browser keeps): 0.25 on Home in each of four cold loads, 0.20 on
Tournaments and 0.25 on ELO Rankings in the loads that painted early. With
the pages as published and their files cached, 10 of 33 loads shifted, by
0.20 to 0.45 (Home 2 of 11, Tournaments 5 of 11, ELO Rankings 3 of 11).

So the first paint waits: `<link rel="expect" href="#slots-read"
blocking="render">` in the head, and `#slots-read`, an empty element, as the
last thing in the body, after every script. Chromium (Edge, Chrome) does not
paint until its parser has passed that element; a browser that does not know
the link paints as it did. With it, none of 18 loads shifted at all, and the
first paint came 8 to 36 ms later (`docs/VIEWER_SMOOTHNESS.md`, "A page that
jumped while it loaded").

Hiding the parts under a class until a last script took it off was tried
first and was worse on Home: the footer was painted under the introduction
and then thrown off the screen by everything arriving at once (0.73 in 3 of
5 loads).

What is held here is the two ends of it in each page as it is written, and
that the publisher's minifier leaves both standing.
"""

from __future__ import annotations

import pathlib
import re
import sys
import unittest

BETA = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(BETA))
import minify_html  # noqa: E402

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
LINK = '<link rel="expect" href="#slots-read" blocking="render">'
MARK = '<span id="slots-read" hidden></span>'


def page(file: str) -> str:
    return (BETA / file).read_text(encoding="utf-8").replace("\r\n", "\n")


def without_comments(html: str) -> str:
    return re.sub(r"<!--.*?-->", "", html, flags=re.S)


class TheFirstPaintWaitsForTheLastScript(unittest.TestCase):
    def test_the_head_asks_for_the_mark_before_anything_is_painted(self):
        for name, file in PAGES.items():
            html = without_comments(page(file))
            self.assertEqual(html.count(LINK), 1, name)
            head = html[html.index("<head>"):html.index("</head>")]
            self.assertIn(LINK, head, name)
            # A `<base>` before it would make `#slots-read` another document's, and the link would wait for nothing.
            self.assertNotIn("<base", head[:head.index(LINK)], name)
            # It is read before the page's rules and scripts: a link the parser meets after it has painted holds nothing.
            self.assertLess(head.index(LINK), head.index("<style"), name)
            self.assertNotIn("<script", head[:head.index(LINK)], name)

    def test_the_mark_is_the_last_thing_in_the_body_after_every_script(self):
        for name, file in PAGES.items():
            html = without_comments(page(file))
            self.assertEqual(html.count('id="slots-read"'), 1, name)
            self.assertEqual(html.count(MARK), 1, name)
            at = html.index(MARK)
            self.assertGreater(at, html.rindex("</script>"), name)
            self.assertGreater(at, html.rindex("</main>"), name)
            self.assertEqual("".join(html[at + len(MARK):].split()), "</body></html>", name)

    def test_every_part_a_script_shows_is_shown_before_the_mark(self):
        # The scripts that show a part are plain ones in the page, run as the parser meets them. One that was
        # deferred, a module, or loaded from a file would run after the mark, and the paint would not wait for it.
        for name, file in PAGES.items():
            html = without_comments(page(file))
            for tag in re.findall(r"<script\b[^>]*>", html):
                self.assertNotRegex(tag, r"\b(defer|async|src|type=[\"']module)", f"{name}: {tag}")
            self.assertIn(".hidden = false", html[:html.index(MARK)], name)

    def test_the_publisher_s_minifier_leaves_both_ends_standing(self):
        for name, file in PAGES.items():
            parts, _blocks = minify_html.split_html(page(file))
            small = "".join(parts)
            self.assertEqual(small.count(LINK), 1, name)
            self.assertEqual(small.count(MARK), 1, name)
            self.assertLess(small.index(LINK), small.index("</head>"), name)
            self.assertGreater(small.index(MARK), small.rindex("</script>"), name)

    def test_no_other_page_borrows_the_mark_without_the_link(self):
        for file in sorted(BETA.glob("*.html")):
            html = without_comments(file.read_text(encoding="utf-8"))
            self.assertEqual(html.count(LINK), html.count('id="slots-read"'), file.name)


if __name__ == "__main__":
    unittest.main()
