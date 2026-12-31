#!/usr/bin/env python3
"""The site's pages are pictures, charts and tables first, and words second.

Operator, 2026-11-24: "go through civvis website and clean up junk text.
there is too much text on pages, particualrly home/ and charts/. should be a
more visual experience. some text ok. just not too much."

Until that day a page opened on a paragraph, had a paragraph under every
heading and another under every chart. Now a page opens on a line or two, a
heading has at most a line under it, and what a chart counts is under a
disclosure (`<details class="fine">`, "How it is counted") that is closed
until a visitor presses it.

This holds that, of every page that opens on an intro, as written in the
repository: the words a page's script writes in when it is filled are not
read here. The pages are found, not listed, so a new page of the site is held
to it the day it is added.
"""
from __future__ import annotations

import json
import pathlib
import re
import unittest

HERE = pathlib.Path(__file__).resolve().parent

# The most words a page may open on, a heading may have under it, and any
# other paragraph may run to before it belongs in a disclosure.
INTRO = 30
SUB = 35
PARAGRAPH = 45

PAGES = {path.name: path.read_text() for path in sorted(HERE.glob("*.html")) if '<p class="intro">' in path.read_text()}


def body(page: str) -> str:
    """The page's markup as a visitor is given it: no comments, styles or
    scripts, and no dialog (it is shut until its button is pressed)."""
    page = page[page.index("<body"):]
    for block in (r"<!--.*?-->", r"<style\b.*?</style>", r"<script\b.*?</script>", r"<dialog\b.*?</dialog>"):
        page = re.sub(block, "", page, flags=re.S)
    return page


def words(markup: str) -> int:
    return len(re.sub(r"&#?\w+;", "x", re.sub(r"<[^>]+>", " ", markup)).split())


def paragraphs(markup: str) -> list[tuple[str, str]]:
    return re.findall(r"<p\b([^>]*)>(.*?)</p>", markup, flags=re.S)


class PageWords(unittest.TestCase):
    def test_the_pages_are_found(self):
        # Home, Tournaments and the five pages of Charts/ on the day this was
        # written; fewer means the glob or the intro's markup moved.
        self.assertGreaterEqual(len(PAGES), 7, sorted(PAGES))
        for name in ("landing.html", "research.html", "civs.html", "elo.html", "performance.html", "interpretability.html", "tournaments.html"):
            self.assertIn(name, PAGES)

    def test_a_page_opens_on_a_line_or_two(self):
        for name, page in PAGES.items():
            intros = [text for attrs, text in paragraphs(body(page)) if 'class="intro"' in attrs]
            self.assertEqual(len(intros), 1, name)
            self.assertLessEqual(words(intros[0]), INTRO, f"{name} opens on {words(intros[0])} words")
            # It names no other page: the list over it does.
            self.assertNotIn("<a ", intros[0], name)

    def test_a_heading_has_at_most_a_line_under_it(self):
        for name, page in PAGES.items():
            for attrs, text in paragraphs(body(page)):
                if re.search(r'class="[^"]*\b(rank-sub|int-kind-sub|civ-step-why|civ-why)\b', attrs):
                    self.assertLessEqual(words(text), SUB, f"{name}: {words(text)} words under a heading: {' '.join(text.split())[:80]}")

    def test_what_a_chart_counts_is_closed_until_it_is_pressed(self):
        for name, page in PAGES.items():
            markup = body(page)
            self.assertNotRegex(markup, r'<details class="fine"[^>]*\bopen\b', name)
            # Out in the open, no paragraph runs long.
            shown = re.sub(r'<details class="fine"[^>]*>.*?</details>', "", markup, flags=re.S)
            for attrs, text in paragraphs(shown):
                self.assertLessEqual(words(text), PARAGRAPH, f"{name}: {words(text)} words in the open: {' '.join(text.split())[:80]}")
            # A disclosure says what it holds and holds something.
            for inner in re.findall(r'<details class="fine"[^>]*>(.*?)</details>', markup, flags=re.S):
                self.assertRegex(inner, r"<summary>How it is (counted|worked out)</summary>", name)
                self.assertRegex(inner, r'<(p|div)\b', name)

    def test_every_page_with_a_disclosure_styles_it(self):
        for name, page in PAGES.items():
            if '<details class="fine"' in page:
                self.assertIn("  .fine > summary {", page, name)


#: Everything the site puts in front of a visitor: its pages, the simulator's
#: page and their scripts. Found, not listed.
SPOKEN = sorted({*HERE.glob("*.html"), *HERE.glob("scoreboard/table.*"), HERE / "shim.js",
                 HERE.parent / "web" / "index.html", *(HERE.parent / "web" / "assets").glob("*.js")})
WE = re.compile(r"(?<![\w.$-])(we|we[’'](?:re|ve|ll|d)|our|ours|us|ourselves|let[’']s)(?![\w-])", re.I)
#: `ours`, `our` and `we` are also names in the scripts: a name is followed by
#: the script's own punctuation, a word of a sentence by a space and a word.
#: In capitals it is a constant, or the country in "en-US".
A_NAME = re.compile(r"\s?[=:?,)\].;(+\-&|!\"/}]")
#: Not the project speaking: a leader on its relations with another, and the
#: engine's note this pattern puts in other words.
NOT_THE_PROJECT = ("Its opinion of me, from our relations", r"unit\(s\) of ours on the board$/")


def says_we(name: str, text: str) -> list[str]:
    """The lines of a page or a script that say "we", "our" or "us" to a
    visitor. Comments and styles are not read: they quote the operator."""
    def blank(found: re.Match) -> str:
        return re.sub(r"[^\n]", " ", found.group(0))

    if name.endswith(".html"):
        text = re.sub(r"<!--.*?-->", blank, text, flags=re.S)
        text = re.sub(r"<style\b.*?</style>", blank, text, flags=re.S)
    text = re.sub(r"/\*.*?\*/", blank, text, flags=re.S)
    said = []
    for number, line in enumerate(text.split("\n"), 1):
        if any(known in line for known in NOT_THE_PROJECT):
            continue
        line = re.sub(r"(^|\s)//(?!/?\w+\.\w).*", "", line)
        for word in WE.finditer(line):
            after = line[word.end():word.end() + 2]
            if word.group(1).isupper() or word.group(1) in ("we", "our", "ours") and A_NAME.match(after or ")"):
                continue
            said.append(f"{name}:{number}: {line[max(0, word.start() - 50):word.end() + 50].strip()}")
    return said


#: Site data files rendered directly into pages (tournaments and chronology).
SITE_DATA = (HERE.parent / "data" / "chronology.json", HERE.parent / "data" / "tournaments.json")
DATA_METADATA_KEYS = frozenset(("_doc", "about", "provenance"))


def data_says_we(name: str, obj: object, path: str = "") -> list[str]:
    """Rendered string fields of a site JSON data file that say "we", "our" or
    "us" to a visitor. Metadata blocks (`_doc`, `about`, `provenance`) quote
    the operator and are not rendered on the page."""
    said = []
    if isinstance(obj, dict):
        for key, value in obj.items():
            if key in DATA_METADATA_KEYS:
                continue
            said.extend(data_says_we(name, value, f"{path}.{key}" if path else key))
    elif isinstance(obj, list):
        for index, value in enumerate(obj):
            said.extend(data_says_we(name, value, f"{path}[{index}]"))
    elif isinstance(obj, str) and WE.search(obj):
        said.append(f"{name}:{path}: {obj}")
    return said


class TheSiteSaysCivvis(unittest.TestCase):
    """Operator, 2026-12-30: "Lets use CIVVIS instead of "we" in our language
    on the website, code, README, whatever." """

    def test_no_page_says_we(self):
        self.assertGreater(len(SPOKEN), 20, "the pages moved: nothing was read")
        said = [line for path in SPOKEN for line in says_we(path.name, path.read_text(encoding="utf-8"))]
        self.assertEqual(said, [], "say CIVVIS (or it, its) instead")

    def test_no_site_data_says_we(self):
        said = [line for path in SITE_DATA
                for line in data_says_we(path.name, json.loads(path.read_text(encoding="utf-8")))]
        self.assertEqual(said, [], "say CIVVIS (or it, its) instead")

    def test_a_page_that_says_we_is_caught(self):
        for name, text in (("a.html", "<h3>Which rivals attack us?</h3>"), ("a.html", "<b>Our army.</b>"),
                           ("a.js", 'panel("Our army at turn 50", weeks)'), ("a.js", 'tip = "a win of ours today";'),
                           ("a.js", 'say("the median where we built one")'), ("a.html", "<p>Let’s play</p>")):
            self.assertEqual(len(says_we(name, text)), 1, text)

    def test_a_name_and_a_comment_are_not_words(self):
        for name, text in (("a.js", "const ours = 1, won = ours ? 2 : r[OURS];"), ("a.js", "// we should have this"),
                           ("a.html", "<!-- our own -->"), ("a.js", "/* what we asked */"), ("a.js", 'count.toLocaleString("en-US")')):
            self.assertEqual(says_we(name, text), [], text)


if __name__ == "__main__":
    unittest.main()
