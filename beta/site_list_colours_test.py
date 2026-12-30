#!/usr/bin/env python3
"""A button in the site list wears the ground of what it opens.

Operator, 2026-11-23: "make home, charts/ and auto-tourneys buttons all have
a blue background (like the pages do). civvis, ai debugger have a black
background (same as simulator)", and of the sixth button: "civ 6 can have the
steam color of blue. the background can be styled how you think steam is".
Later the same day, of Doctor Strange's CIVVIS: "highlight dr strange civ 6
button in dr strange colors". On 2026-11-24, of CIVVIS: "lets give civvis a
gold background on the button, rather than black"; it was white for a day
from 2026-11-25, and on 2026-11-26: "return civvis to a gold highlight". Edge
of Tomorrow joined the list on 2026-11-25 ("above
civ 6 and below ai debugger add: Edge of Tomorrow"): it opens the simulator,
so it had the simulator's black, until later that day: "also, highlight the
edge of tomorrow button in the appropriate edge of tomorrow colors. maybe
like the movie poster vibe". On 2026-11-26 it was named Civ: Edge of
Tomorrow ("change edge of tomorrow to - Civ: edge of tomorrow"), and AI
Debugger was given a little green bug after its name ("maybe add a green
little bug to the end of ai debugger if theres space"). On 2026-11-28 the
three games played on the simulator went into a folder that ends the list
("move our minigames into a new folder: minigames/ that can sit below civ 6
in the list. the order in the minigames should be edge ..., doc....,
moneyball..."), and AI Debugger, named CIVVIS AI Debugger since 2026-11-26,
took its shorter name back ("change civvis ai debugger to AI Debugger"). On
2026-12-25 Charts/ was named Other, the games went to its foot, their folder
going with its black button, and Civ 6 left the list with its Steam blue
("lets change charts/ to Other and lets move thought exercises to the bottom
of other. lets remove civ 6 link too").

Until then a list was all one colour, the colour of the page it stood on:
six blue buttons on the pages, six black ones in the simulator. Now a button
says where it goes, and says the same thing on every page:

    Home, Other and the charts under it          the pages' blue
    CIVVIS                                       gold
    AI Debugger                                  the simulator's black, and
                                                 a green bug after the name
    Doctor Strange's CIVVIS                       Doctor Strange's blue and
                                                 crimson, in an orange glow
    CIVVIS: Edge of Tomorrow                        the film poster's gunmetal
                                                 into ember, ringed in steel
    CIVVIS: Moneyball                            a ballpark's greens, ringed
                                                 in the base lines' chalk

and the page on screen keeps its colour and is ringed in white (it was gold
until gold became CIVVIS's).

The pages do it without a word in the markup, which a dozen tests pin as it
stands: a link that ends at the lane's own address (`../`, or two up from a
page of charts) is CIVVIS, one that ends `/debugger` is AI Debugger (the
simulator with a seat of your own), one that ends `/doctor-strange` is Doctor
Strange's Civ 6 (the same game shown as a tree of two timelines), one that
ends `/edge-of-tomorrow` is Edge of Tomorrow (the same game with a jump back;
the three are the simulator at addresses of their own since 2026-11-26, and
were `?mode=play`, `?mode=strange` and `?mode=tomorrow` until then). So this
reads every page `publish.sh` publishes and holds each list to it: the rules
are there, and they catch those links and no other. The simulator's own
list names its links, and is held to the same colours by name.

    python3 beta/site_list_colours_test.py
"""

from __future__ import annotations

import pathlib
import re
import unittest

BETA = pathlib.Path(__file__).resolve().parent

PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")
VIEWER = (BETA.parent / "web" / "index.html").read_text(encoding="utf-8")

#: The pages `publish.sh` publishes, found in the script rather than listed
#: here: a page added to a lane is held to this the day it is added.
# A page `publish.sh` still publishes from a pinned revision that has it,
# which main's tree no longer does (AI Insights since 2026-12-04), is not here.
SOURCES = sorted(source for source in set(re.findall(r'_page="\$source_tree/beta/([a-z_]+\.html)"', PUBLISH))
                 if (BETA / source).is_file())

NAV = re.compile(r'<nav class="site-nav" aria-label="CIVVIS sites">(.*?)</nav>', re.S)
LINK = re.compile(r'<a class="(site-link(?: sub-link)?)" href="([^"]*)"([^>]*)>([^<]+)</a>')

#: The pages' blue, which was every button's and is still the list's own rule.
BLUE = (
    "    --action-bg: #274b66;\n"
    "    --action-fg: #a8d8f5;\n"
    "    --action-hover: #315d7e;\n"
)
#: CIVVIS, the simulation at the lane's own address, is gold: the same gold
#: on every page (white for a day from 2026-11-25).
GOLD = (
    '  .site-link[href$="../"] { background: linear-gradient(145deg, #dec176, #aa7d30); color: #17130c; box-shadow: inset 0 0 0 1px #efd184; }\n'
    '  .site-link[href$="../"]:hover, .site-link[href$="../"]:focus-visible { background: linear-gradient(145deg, #f0d68e, #c0913c); color: #000; }\n'
)
#: The white it wore for that day, which no page's list is to carry now.
WHITE = ("#cfd6dd", "#e3e8ee", "#12171d")
#: The way to play the agents in Civilization VI itself: its name and its
#: battle red, crimson running to a brighter red, edged in steel (operator,
#: 2026-12-03: "Change button wording to: Battle CIVVIS AI in Civ 6 (swords
#: emoji). Change the color on the button to whatever you think best"). It
#: opens the site's own setup page, so the rule reads that page's address
#: (operator, 2026-12-03: "this will be our canonical setup instructions").
BATTLE_NAME = "Battle CIVVIS AI in Civ 6 ⚔️"
BATTLE = (
    '  .site-link[href$="/battle-civvis-ai-in-civ-6/"] {\n'
    "    text-transform: none; letter-spacing: normal;\n"
    "    background: linear-gradient(135deg, #7c0d14 35%, #cf2f36); color: #fff3e8;\n"
    "    box-shadow: inset 0 0 0 1px #c9d1d8, 0 0 6px rgba(225, 50, 55, 0.5);\n"
    "  }\n"
    '  .site-link[href$="/battle-civvis-ai-in-civ-6/"]:hover,\n'
    '  .site-link[href$="/battle-civvis-ai-in-civ-6/"]:focus-visible '
    "{ background: linear-gradient(135deg, #9a121b 35%, #e8454b); color: #fff; }\n"
)
#: AI Debugger's little green bug, drawn after the name (an SVG in the CSS,
#: not a word in the link), the same green on the pages and the simulator.
BUG_GREEN = "%2345d16a"
#: AI Debugger is the simulator's black, its ground (`--ink` in
#: `web/index.html`), inside the edge its own buttons have (`--line`).
BLACK = (
    '  .site-link[href$="/debugger"] { background: #050607; color: #c9cecb; box-shadow: inset 0 0 0 1px #30363a; }\n'
    '  .site-link[href$="/debugger"]:hover, .site-link[href$="/debugger"]:focus-visible { background: #181c1f; color: #fff; }\n'
)
#: Edge of Tomorrow, the simulator played with a jump back, is in the film
#: poster's colours (the lane's reading of "the movie poster vibe"): the
#: gunmetal of the exosuits under a smoky slate sky into the ember of the
#: burning beach, ringed in steel and lit by the fire, the name in the
#: title's silver-white. A rule of its own after AI Debugger's; the simulator
#: states the same colours by name.
GUNMETAL, EMBER, STEEL, SILVER = "#1e2a33", "#b04a18", "#8fa3b5", "#eef2f5"
TOMORROW = (
    '  .site-link[href$="/edge-of-tomorrow"] {\n'
    f'    background: linear-gradient(135deg, {GUNMETAL} 35%, {EMBER}); color: {SILVER};\n'
    f'    box-shadow: inset 0 0 0 1px {STEEL}, 0 0 6px rgba(255, 120, 40, 0.5);\n'
    '  }\n'
    '  .site-link[href$="/edge-of-tomorrow"]:hover,\n'
    '  .site-link[href$="/edge-of-tomorrow"]:focus-visible {\n'
    '    background: linear-gradient(135deg, #2b3b47 35%, #c2541a); color: #fff;\n'
    '    box-shadow: inset 0 0 0 1px #b9c8d6, 0 0 10px rgba(255, 130, 50, 0.8);\n'
    '  }\n'
)
#: The page on screen: its own colour, ringed in white.
RING = '  .site-link[aria-current="page"]'
#: Doctor Strange's own colours: the deep blue of his tunic into the crimson
#: of his cloak, ringed and lit by the orange of his spells' sparks, the name
#: in their pale gold. The simulator states the same colours by name.
TUNIC, CLOAK, SPARK, NAME = "#1c2a7a", "#a3122f", "#ff9a2e", "#ffe3a3"
STRANGE = (
    '  .site-link[href$="/doctor-strange"] {\n'
    f'    background: linear-gradient(135deg, {TUNIC} 30%, {CLOAK}); color: {NAME};\n'
    f'    box-shadow: inset 0 0 0 1px {SPARK}, 0 0 6px rgba(255, 138, 30, 0.6);\n'
    '  }\n'
    '  .site-link[href$="/doctor-strange"]:hover,\n'
    '  .site-link[href$="/doctor-strange"]:focus-visible {\n'
    '    background: linear-gradient(135deg, #2638a0 30%, #c8193d); color: #fff;\n'
    '    box-shadow: inset 0 0 0 1px #ffb85c, 0 0 10px rgba(255, 150, 40, 0.85);\n'
    '  }\n'
)
#: The thought exercises at the foot of Other, in their order.
GAMES = ["CIVVIS: Edge of Tomorrow", "Doctor Strange's CIVVIS", "CIVVIS: Moneyball"]
#: The pages a folder lists, by the folder's opening tag.
MENU = r'{folder}\s*<a class="site-link" [^>]*>[^<]+</a>\s*<div class="site-menu">(.*?)</div>'
#: Wizard Chess stood last in the list from 2026-11-23, on a chessboard of a
#: button, and was set aside on 2026-11-24 (operator: "lets set aside wizard
#: chess right now. please remove from civvis.ai"). No list names it and no
#: rule colours it: neither its name nor its address is on a page.
SET_ASIDE = re.compile(r"(?i)wizard.chess|chesslink")


def ground(href: str) -> str:
    """What the rules make of a link, read as the browser reads them: `$=`
    is "ends with"."""
    if href.endswith("../"):
        return "gold"
    if href.endswith("/debugger"):
        return "black"
    if href.endswith("/edge-of-tomorrow"):
        return "tomorrow"
    if href.endswith("/moneyball"):
        return "moneyball"
    if href.endswith("/doctor-strange"):
        return "strange"
    if href.endswith("/battle-civvis-ai-in-civ-6/"):
        return "battle"
    return "blue"


def lists() -> dict[str, list[tuple[str, str]]]:
    """Every published page that carries the site list, with its links as
    (name, href) in the order they stand."""
    found = {}
    for source in SOURCES:
        page = (BETA / source).read_text(encoding="utf-8")
        nav = NAV.search(page)
        if nav:
            found[source] = [(" ".join(name.split()), href) for _, href, _, name in LINK.findall(nav.group(1))]
    return found


def nav_of(source: str) -> str:
    return NAV.search((BETA / source).read_text(encoding="utf-8")).group(1)


def listed_under(source: str, folder: str) -> list[str]:
    """The names a folder of the page's list drops down, in order."""
    menu = re.search(MENU.format(folder=re.escape(folder)), nav_of(source), re.S)
    return [name for _, _, _, name in LINK.findall(menu.group(1))] if menu else []


class Pages(unittest.TestCase):
    def test_the_list_is_found_on_the_pages_that_carry_it(self):
        # Discovered, so a glob that comes up empty is a failure and not a
        # pass: Home, the setup page and the pages of charts.
        carried = lists()
        self.assertGreaterEqual(len(carried), 5, sorted(carried))
        for source, links in carried.items():
            self.assertGreaterEqual(len(links), 8, source)
            # Every link in the list is one the rules were read against.
            page = (BETA / source).read_text(encoding="utf-8")
            self.assertEqual(len(links), NAV.search(page).group(1).count("<a "), source)

    def test_every_page_states_the_grounds(self):
        for source in lists():
            page = (BETA / source).read_text(encoding="utf-8")
            with self.subTest(page=source):
                self.assertIn(BLUE, page)
                self.assertIn("    background: var(--action-bg);\n    color: var(--action-fg);\n", page)
                self.assertEqual(page.count(GOLD), 1)
                self.assertEqual(page.count(BLACK), 1)
                self.assertEqual(page.count(TOMORROW), 1)
                self.assertEqual(page.count(STRANGE), 1)
                # Civ 6's Steam blue and the games' folder's black went
                # with the two buttons on 2026-12-25.
                self.assertNotIn(".site-link[href^=", page)
                self.assertNotIn("game-folder", page)
                self.assertNotRegex(page, SET_ASIDE)
                # The strange rule comes after the black, so nothing from
                # the simulator's black is left on it at equal weight.
                self.assertLess(page.index(GOLD), page.index(BLACK))
                self.assertLess(page.index(BLACK), page.index(TOMORROW))
                self.assertLess(page.index(TOMORROW), page.index(STRANGE))
                # CIVVIS: Three Fronts and CIVVIS: At World's End came off
                # the list on 2026-12-13 (operator: "remove three fronts and
                # at worlds end from the thought exercises"): no page links
                # them or keeps the colours they wore.
                self.assertNotIn("three-fronts", page)
                self.assertNotIn("at-worlds-end", page)
                self.assertLess(page.index(STRANGE), page.index(RING))
                self.assertLess(page.index('  .site-link[href$="/moneyball"]:focus-visible {'), page.index(RING))
                # Edge of Tomorrow no longer wears AI Debugger's black.
                self.assertNotIn("#050607", TOMORROW)
                # The page on screen keeps what it would wear, ringed in
                # white, and the ring is the last rule, so it wins.
                rules = page[page.index("  .site-link {"):page.index(RING)]
                self.assertNotIn("var(--gold)", rules)
                # Nor is any of the white CIVVIS wore for a day left.
                for colour in WHITE:
                    self.assertNotIn(colour, rules)
                # AI Debugger ends in its green bug, drawn after the name.
                bug = '  .site-link[href$="/debugger"]::after {\n'
                self.assertEqual(page.count(bug), 1)
                self.assertLess(page.index(BLACK), page.index(bug))
                self.assertIn(BUG_GREEN, page[page.index(bug):page.index("  }\n", page.index(bug))])
                ring = page[page.index(RING):]
                self.assertIn("{ box-shadow: inset 0 0 0 2px #fff; }\n", ring[:ring.index("}") + 2])

    def test_the_battle_link_wears_battle_red_on_every_page(self):
        # Operator 2026-12-03: "Change button wording to: Battle CIVVIS AI
        # in Civ 6 (swords emoji). Change the color on the button to
        # whatever you think best". The same red on every page, Home's too:
        # Home's lavender network went with its old name.
        for source in lists():
            page = (BETA / source).read_text(encoding="utf-8")
            with self.subTest(page=source):
                self.assertEqual(page.count(BATTLE), 1)
                self.assertNotIn("#d4b9f6", page)
                self.assertNotIn("#2c1748", page)

    def test_a_button_wears_the_ground_of_what_it_opens(self):
        def under_names(source):
            nav = NAV.search((BETA / source).read_text(encoding="utf-8")).group(1)
            return {name for kind, _, _, name in LINK.findall(nav) if kind.endswith("sub-link")}

        for source, links in lists().items():
            beta_label = BATTLE_NAME
            worn = {name: ground(href) for name, href in links}
            with self.subTest(page=source):
                self.assertEqual({name for name, kind in worn.items() if kind == "gold"}, {"CIVVIS"})
                self.assertEqual({name for name, kind in worn.items() if kind == "black"}, {"AI Debugger"})
                self.assertEqual({name for name, kind in worn.items() if kind == "tomorrow"}, {"CIVVIS: Edge of Tomorrow"})
                self.assertEqual({name for name, kind in worn.items() if kind == "moneyball"}, {"CIVVIS: Moneyball"})
                self.assertNotIn("CIVVIS: Three Fronts", worn)
                self.assertNotIn("CIVVIS: At World's End", worn)
                # The list in the operator's order (2026-12-25: "first lets
                # have battle civvis... then civvis, then ai debugger, then
                # home, then other"), with Tournaments a page of the folder
                # since 2026-12-20 ("lets move tournaments under charts/").
                self.assertEqual([name for name in worn if name not in under_names(source)],
                                 [beta_label, "CIVVIS", "AI Debugger", "Home", "Other"])
                self.assertIn("Tournaments", under_names(source))
                # And at the foot of the folder, the games in the order
                # asked for ("the order in the minigames should be edge ...,
                # doc...., moneyball...").
                under = listed_under(source, '<div class="site-folder">')
                self.assertEqual(under[-3:], GAMES)
                self.assertEqual({name for name, kind in worn.items() if kind == "strange"}, {"Doctor Strange's CIVVIS"})
                # The list ends at the three games: Wizard Chess, which
                # stood last, is set aside, and Civ 6 is off it.
                self.assertEqual(list(worn)[-3:], GAMES)
                self.assertNotIn("Civ 6", worn)
                self.assertNotIn("Wizard Chess", worn)
                self.assertEqual({name for name, kind in worn.items() if kind == "battle"}, {beta_label})
                blue = {name for name, kind in worn.items() if kind == "blue"}
                self.assertLessEqual({"Home", "Other", "Tournaments"}, blue)
                # Chaos Monkey stood between Experiments and CIVVIS on
                # 2026-11-25 and is off the site since 2026-11-26.
                self.assertNotIn("Chaos Monkey", worn)
                # Whatever else is blue is a page of charts, set in under
                # Other, and the games under them are in their own colours:
                # none of them is blue.
                self.assertGreaterEqual(len(under) - len(GAMES), 6)
                self.assertEqual(blue - {"Home", "Other"}, set(under[:-3]))
                self.assertEqual(under_names(source), set(under))

    def test_the_simulator_is_never_the_page_on_screen_here(self):
        # The page on screen here is always one of the blue pages, or the
        # setup page, which keeps its battle red when it is on screen.
        for source in lists():
            page = (BETA / source).read_text(encoding="utf-8")
            current = re.findall(r'href="([^"]*)" aria-current="page"', NAV.search(page).group(1))
            with self.subTest(page=source):
                self.assertTrue(current)
                for href in current:
                    self.assertEqual(ground(href), "battle" if source == "battle.html" else "blue", href)


class Simulator(unittest.TestCase):
    def test_its_list_names_the_links_the_rules_colour(self):
        for mark, name in (
            ("homelink", "Home"),
            ("otherlink", "Other"),
            ("watchlink", "CIVVIS"),
            ("playlink", "AI Debugger"),
            # Two lines (operator, 2026-12-04: "battle civvis AI on top
            # please. (swords) in Civ 6 swords on bottom please").
            ("civ6betalink", 'Battle CIVVIS AI\n<span class="sword">⚔️</span> in Civ 6 <span class="sword">⚔️</span>'),
            ("tomorrowlink", "CIVVIS: Edge of Tomorrow"),
            ("strangelink", "Doctor Strange's CIVVIS"),
            ("moneyballlink", "CIVVIS: Moneyball"),
        ):
            self.assertRegex(VIEWER, rf'<a class="home-link" id="{mark}" [^>]*>{re.escape(name)}</a>')
        # Tournaments is a page of the folder since 2026-12-20, and Civ 6 and
        # the games' own folder are gone since 2026-12-25.
        for gone in ("tourlink", "civ6link", "chartslink", "gameslink", "gamesfolder"):
            self.assertNotIn(gone, VIEWER)

    def test_the_pages_are_blue(self):
        # The same blue as the pages' own lists, the charts under Other too:
        # their links are `/charts/...` as written and `charts/.../` as
        # published.
        self.assertIn('  #homelink, #otherlink, .home-menu > [href*="charts/"] { color: #a8d8f5; border-color: #3b6788; background: #274b66; }\n', VIEWER)
        self.assertIn('  #homelink:hover, #otherlink:hover, .home-menu > [href*="charts/"]:hover { color: #fff; border-color: #66c0f4; background: #315d7e; }\n', VIEWER)
        self.assertNotIn("chaoslink", VIEWER)

    def test_the_battle_link_is_the_pages_battle_red(self):
        self.assertIn(
            "  #civ6betalink {\n"
            "    color: #fff3e8; border-color: #c9d1d8;\n"
            "    background: linear-gradient(135deg, #7c0d14 35%, #cf2f36) border-box;\n",
            VIEWER,
        )
        self.assertIn("  #civ6betalink:hover { color: #fff; border-color: #fff; "
                      "background: linear-gradient(135deg, #9a121b 35%, #e8454b) border-box; }\n", VIEWER)

    def test_the_battle_link_is_two_lines_with_even_swords(self):
        # Operator, 2026-12-04: "fix the spacing and make this 2 lines
        # please. battle civvis AI on top please. (swords) in Civ 6 swords
        # on bottom please". The link is a block (in the list's grid each
        # sword would be an item of its own), its lines closer than the
        # list's 1.56, and each sword in a box 1em wide so the gaps either
        # side of "in Civ 6" match.
        self.assertIn(
            "  .head-links > #civ6betalink {\n"
            "    display: block; align-content: center;\n"
            "    grid-column: 1 / -1; white-space: pre; text-transform: none; text-align: center;\n"
            "    padding-block: 1px; font-size: 13px; font-weight: 750; line-height: 1.3;\n"
            "  }\n"
            "  #civ6betalink .sword { display: inline-block; width: 1em; }\n",
            VIEWER,
        )
        link = re.search(r'<a class="home-link" id="civ6betalink" [^>]*>(.*?)</a>', VIEWER, re.S)
        self.assertEqual(re.sub(r"<[^>]+>", "", link.group(1)).split("\n"),
                         ["Battle CIVVIS AI", "⚔️ in Civ 6 ⚔️"])
        self.assertIn('aria-label="Battle CIVVIS AI in Civ 6"', link.group(0))

    def test_the_battle_link_is_a_size_above_the_other_names(self):
        # Operator, 2026-12-04: "this text size can be slightly larger
        # than the other buttons. and the other buttons can be slightly
        # larger than they are now". The names were 9.5px (8.5px in the
        # column) and Battle CIVVIS AI 12px (11px). The four names are 10px
        # since 2026-12-30, 10.5px where the column has room for it, and the
        # list Other drops down keeps its 10.5px.
        self.assertIn("color: var(--muted); font-size: calc(var(--type-caption) + 1px); font-weight: 650;", VIEWER)
        self.assertIn("  --type-caption: 9.5px;\n", VIEWER)
        self.assertIn("  --type-label: 10px;\n", VIEWER)
        self.assertIn("    #side .brand:has(> .head-links:not([hidden])) #civ6betalink { font-size: 12px; letter-spacing: 0; }\n", VIEWER)
        self.assertIn(":is(.head-links > .home-link:not(#civ6betalink), #otherlink) { font-size: 10.5px; }\n", VIEWER)

    def test_the_one_line_links_are_one_size(self):
        # Operator, 2026-12-30: "clean up the look of the upper left corner
        # of civvis. the sizing onthe buttons looks off". Battle CIVVIS AI,
        # CIVVIS, AI Debugger, Home and Other were 37, 21, 27, 21 and 21px
        # tall, and in the two-by-two layout CIVVIS and AI Debugger split
        # their row 76px to 116 over Home and Other's 96 and 96. One rule
        # sizes the four now and the grid gives their rows one height.
        self.assertIn(
            "    display: grid; grid-template-columns: repeat(2, minmax(0, 1fr));\n"
            "    grid-template-rows: 1.5fr; grid-auto-rows: 1fr; flex: 0 0 100%; gap: 4px; margin-top: 8px;\n",
            VIEWER,
        )
        self.assertIn(
            "  .head-links > .home-link, #otherlink {\n"
            "    min-height: 26px; padding: 2px 3px; justify-content: center; text-align: center;\n"
            "    font-size: var(--type-label); line-height: 1.2; letter-spacing: 0; box-shadow: inset 0 1px #ffffff1a;\n"
            "  }\n",
            VIEWER,
        )
        # Nothing gives one of the four a height, a padding or a share of its
        # row of its own.
        rules = [chunk.rpartition("{") for chunk in VIEWER.split("}")]
        for mark in ("#watchlink", "#playlink", "#homelink"):
            own = [body for selector, _, body in rules
                   if re.search(rf"{mark}(?![\w:])", re.sub(r"/\*.*?\*/", "", selector, flags=re.S))]
            self.assertTrue(own, mark)
            for body in own:
                self.assertNotRegex(body, r"(?:height|padding|grid-column|grid-row|margin)[\w-]*\s*:", mark)

    def test_wizard_chess_is_set_aside(self):
        # The list is the names above, in the order of 2026-12-25, and ends at
        # the three games; nothing in the simulator names Wizard Chess or
        # the link it had.
        nav = VIEWER[VIEWER.index('<nav class="head-links" id="headlinks"'):]
        nav = nav[:nav.index("</nav>")]
        self.assertEqual(
            re.findall(r'<a class="home-link" id="([a-z0-9]+)"', nav),
            ["civ6betalink", "watchlink", "playlink", "homelink", "otherlink",
             "tomorrowlink", "strangelink", "moneyballlink"])
        # Off the list since 2026-12-13 (operator: "remove three fronts and
        # at worlds end from the thought exercises"). The viewer still opens
        # both at their addresses; it no longer links either.
        self.assertNotIn("frontslink", VIEWER)
        self.assertNotIn("worldsendlink", VIEWER)
        self.assertNotIn('href="three-fronts"', VIEWER)
        self.assertNotIn('href="at-worlds-end"', VIEWER)
        self.assertNotRegex(VIEWER, SET_ASIDE)

    def test_other_is_a_folder_that_drops_the_charts_and_the_three_games_down(self):
        # Operator 2026-12-25: "lets change charts/ to Other and lets move
        # thought exercises to the bottom of other". The folder ends the
        # list, as on the pages, and has the pages' names in the pages'
        # order: the charts, and under a caption the three games, at the
        # addresses they had. Its own link opens General, the first.
        nav = VIEWER[VIEWER.index('<nav class="head-links" id="headlinks"'):]
        nav = nav[:nav.index("</nav>")]
        folder = nav[nav.index('        <div class="home-folder" id="otherfolder">\n'):]
        self.assertRegex(folder, r'^        <div class="home-folder" id="otherfolder">\n'
                                 r'          <a class="home-link" id="otherlink" href="/charts/general" target="_top" title="[^"]+">Other</a>\n'
                                 r'          <div class="home-menu">\n')
        self.assertEqual(re.findall(r">([^<>\n]+)</(?:a|span)>", folder)[1:],
                         [*listed_under("landing.html", '<div class="site-folder">')[:-3], "Thought exercises", *GAMES])
        self.assertRegex(
            folder,
            r'            <span class="home-group">Thought exercises</span>\n'
            r'            <a class="home-link" id="tomorrowlink" href="edge-of-tomorrow" target="_top" title="[^"]+">CIVVIS: Edge of Tomorrow</a>\n'
            r'            <a class="home-link" id="strangelink" href="doctor-strange" target="_top" title="[^"]+">Doctor Strange\'s CIVVIS</a>\n'
            r'            <a class="home-link" id="moneyballlink" href="moneyball" target="_top" title="[^"]+">CIVVIS: Moneyball</a>\n'
            r'          </div>\n'
            r'        </div>\n'
            r'      $',
        )
        # Every nav link in the simulator carries a plain-English hover tooltip.
        for link in re.findall(r'<a class="home-link" [^>]+>', nav):
            self.assertRegex(link, r'title="[^"]+"', link)
        # The list is shut until the folder is pointed at, tabbed to or
        # tapped, and drops under the folder, inside the panel.
        menu = VIEWER[VIEWER.index("  .home-menu {\n"):]
        menu = menu[:menu.index("  }\n")]
        self.assertIn("position: absolute; top: calc(100% + 3px); left: 0;", menu)
        self.assertIn("display: none;", menu)
        self.assertIn("max-width: 100cqw;", menu)
        self.assertIn(
            "  .home-folder:hover > .home-menu,\n"
            "  .home-folder:focus-within > .home-menu,\n"
            "  .home-folder.is-open > .home-menu { display: grid; }\n",
            VIEWER,
        )
        # The sections under the masthead lie over it, so it is lifted
        # over them while the list is down.
        self.assertIn("  #side > .side-scroll { position: relative; z-index: 4; }\n", VIEWER)
        self.assertIn("  .side-head:has(.home-folder:hover, .home-folder:focus-within, .home-folder.is-open) { z-index: 6; }\n", VIEWER)
        # It drops under the whole of the links, whose last row the folder
        # is in, so half a row does not push it past the panel's edge.
        self.assertIn("gap: 4px; margin-top: 8px;\n    position: relative;\n  }\n  .head-links[hidden]", VIEWER)
        self.assertIn("  .home-folder { display: grid; min-width: 0; }\n", VIEWER)
        # Two by two, half a row each: CIVVIS beside AI Debugger, Home beside
        # Other. In the column every one of them is one track, Battle CIVVIS
        # AI too, which has a whole row otherwise.
        self.assertNotIn("grid-column: span", VIEWER[VIEWER.index("  .head-links {\n"):VIEWER.index("  .home-menu {\n")])
        self.assertIn("    #side .brand:has(> .head-links:not([hidden])) :is(.head-links > .home-link, #otherlink) "
                      "{ grid-column: auto; letter-spacing: .03em; }\n", VIEWER)
        self.assertIn('  #otherlink::after { content: "\\25BE"; }\n', VIEWER)
        # Touch: the first tap opens, a tap elsewhere closes; a pointer that
        # can hover is left to follow the link.
        script = VIEWER[VIEWER.index("<script data-home-folder>"):]
        script = script[:script.index("</script>")]
        self.assertEqual(VIEWER.count("<script data-home-folder>"), 1)
        self.assertLess(VIEWER.index('<div class="home-folder" id="otherfolder">'), VIEWER.index("<script data-home-folder>"))
        self.assertIn('const folder = document.getElementById("otherfolder");', script)
        self.assertIn('matchMedia("(hover: hover)").matches', script)
        self.assertIn('event.preventDefault();\n          folder.classList.add("is-open");', script)
        self.assertIn('if (!folder.contains(event.target)) folder.classList.remove("is-open");', script)

    def test_other_is_ringed_with_its_game(self):
        # A game on screen rings its folder as well as itself, as a page of
        # charts rings Other on the pages.
        self.assertIn(
            "  html.seat-known:is(.strange, .tomorrow, .moneyball) body:not(.watching-sim) #otherlink "
            "{ border-color: #fff; box-shadow: inset 0 0 0 1px #fff; }\n",
            VIEWER,
        )

    def test_doctor_strange_is_in_his_colours(self):
        # The same colours as on the pages, by name; the gold of the page on
        # screen, which weighs more, still lights it in strange mode.
        self.assertIn(
            "  #strangelink {\n"
            f"    color: {NAME}; border-color: {SPARK};\n"
            f"    background: linear-gradient(135deg, {TUNIC} 30%, {CLOAK}) border-box;\n"
            "    box-shadow: 0 0 6px rgba(255, 138, 30, 0.6);\n"
            "  }\n",
            VIEWER,
        )
        self.assertIn("  #strangelink:hover { color: #fff; border-color: #ffb85c; "
                      "background: linear-gradient(135deg, #2638a0 30%, #c8193d) border-box; "
                      "box-shadow: 0 0 10px rgba(255, 150, 40, 0.85); }\n", VIEWER)
        rules = [chunk.rpartition("{") for chunk in VIEWER.split("}")]
        coloured = [selector.strip() for selector, _, body in rules
                    if "#strangelink" in selector and ("color" in body or "background" in body)]
        self.assertEqual(len(coloured), 3, coloured)
        self.assertIn("html.seat-known.strange body:not(.watching-sim) #strangelink", coloured[-1])

    def test_edge_of_tomorrow_is_in_its_colours(self):
        # Operator 2026-11-25: "also, highlight the edge of tomorrow button
        # in the appropriate edge of tomorrow colors. maybe like the movie
        # poster vibe". The same colours as on the pages, by name; the white
        # ring of the page on screen, which weighs more, still marks it in
        # tomorrow mode, over the ember glow it keeps.
        self.assertIn(
            "  #tomorrowlink {\n"
            f"    color: {SILVER}; border-color: {STEEL};\n"
            f"    background: linear-gradient(135deg, {GUNMETAL} 35%, {EMBER}) border-box;\n"
            "    box-shadow: 0 0 6px rgba(255, 120, 40, 0.5);\n"
            "  }\n",
            VIEWER,
        )
        self.assertIn("  #tomorrowlink:hover { color: #fff; border-color: #b9c8d6; "
                      "background: linear-gradient(135deg, #2b3b47 35%, #c2541a) border-box; "
                      "box-shadow: 0 0 10px rgba(255, 130, 50, 0.8); }\n", VIEWER)
        for said in (f"linear-gradient(135deg, {GUNMETAL} 35%, {EMBER})", "linear-gradient(135deg, #2b3b47 35%, #c2541a)"):
            self.assertIn(said, TOMORROW)
        rules = [chunk.rpartition("{") for chunk in VIEWER.split("}")]
        coloured = [selector.strip() for selector, _, body in rules
                    if "#tomorrowlink" in selector and ("color" in body or "background" in body)]
        self.assertEqual(len(coloured), 3, coloured)
        self.assertIn("html.seat-known.tomorrow body:not(.watching-sim) #tomorrowlink", coloured[-1])
        glow = ("  html.seat-known.tomorrow body:not(.watching-sim) #tomorrowlink "
                "{ box-shadow: inset 0 0 0 1px #fff, 0 0 6px rgba(255, 120, 40, 0.5); }\n")
        self.assertEqual(VIEWER.count(glow), 1)
        self.assertLess(VIEWER.index("  #tomorrowlink {\n"), VIEWER.index(glow))
        # It does not borrow Doctor Strange's: none of his colours is on it.
        for colour in (TUNIC, CLOAK, SPARK, NAME):
            self.assertNotIn(colour, TOMORROW)

    def test_civvis_is_gold(self):
        # Operator 2026-11-26: "return civvis to a gold highlight". The same
        # gold as on the pages, by name.
        self.assertIn("  #watchlink { color: #17130c; border-color: #efd184; "
                      "background: linear-gradient(145deg, #dec176, #aa7d30); }\n", VIEWER)
        self.assertIn("  #watchlink:hover { color: #000; border-color: #fff3c9; "
                      "background: linear-gradient(145deg, #f0d68e, #c0913c); }\n", VIEWER)
        self.assertIn(GOLD.split(" { ", 1)[1].split(";", 1)[0], VIEWER)
        # And nothing of the white it wore for a day is left on the link,
        # nor the black ring that white needed while it was on screen.
        rules = [chunk.rpartition("{") for chunk in VIEWER.split("}")]
        worn = " ".join(body for selector, _, body in rules if "#watchlink" in selector)
        for colour in WHITE:
            self.assertNotIn(colour, worn)
        self.assertNotIn("#watchlink { box-shadow", VIEWER)

    def test_ai_debugger_ends_in_a_green_bug(self):
        # Operator 2026-11-26: "maybe add a green little bug to the end of ai
        # debugger if theres space". The link is a grid, so the bug is a
        # second column after the name, and the name is still its words.
        self.assertIn("  #playlink { grid-auto-flow: column; align-items: center; column-gap: .3em; }\n", VIEWER)
        # Operator 2026-11-26: "make the debugger button 30% taller. make the
        # bug bigger too", from 1.15em. The button is the others' size since
        # 2026-12-30 ("the sizing onthe buttons looks off"); the bug is still
        # the bigger one, cut from 1.6em so the name fits half a row.
        bug = VIEWER[VIEWER.index("  #playlink::after {\n"):]
        bug = bug[:bug.index("  }\n")]
        self.assertIn('content: ""; width: 1.4em; height: 1.4em;', bug)
        self.assertIn(BUG_GREEN, bug)
        # "AI Debugger" again since 2026-11-28 (operator: "change civvis ai
        # debugger to AI Debugger"); CIVVIS AI Debugger from 2026-11-26.
        self.assertRegex(VIEWER, r'<a class="home-link" id="playlink" [^>]*>AI Debugger</a>')
        self.assertNotIn("CIVVIS AI Debugger", VIEWER)

    def test_the_page_on_screen_is_ringed_in_white(self):
        # Whichever of its four pages this is keeps its own colour and is
        # ringed in white; nothing here is lit gold for being on screen. A
        # played game is AI Debugger unless the page is marked as one of the
        # other two ways of showing it.
        self.assertIn(
            "  html:not(.fronts) body.watching-sim #watchlink,\n"
            "  html.seat-known:not(.strange):not(.tomorrow):not(.moneyball):not(.worldsend) body:not(.watching-sim) #playlink,\n"
            "  html.seat-known.strange body:not(.watching-sim) #strangelink,\n"
            "  html.seat-known.tomorrow body:not(.watching-sim) #tomorrowlink,\n"
            "  html.seat-known.moneyball body:not(.watching-sim) #moneyballlink {\n"
            "    border-color: #fff; box-shadow: inset 0 0 0 1px #fff;\n"
            "  }\n",
            VIEWER,
        )

    def test_ai_debugger_keeps_the_black(self):
        # AI Debugger wears the list's own rule, the simulator's panel
        # inside its line, and nothing recolours it.
        rule = VIEWER.split("  .home-link {\n", 1)[1].split("  }\n", 1)[0]
        self.assertIn("border: 1px solid var(--line); border-radius: 6px; background: var(--panel-2);", rule)
        self.assertIn("    --panel-2: #111416;\n", VIEWER)
        rules = [chunk.rpartition("{") for chunk in VIEWER.split("}")]
        coloured = [
            selector for selector, _, body in rules
            if "#playlink" in selector and "::after" not in selector
            and ("background" in body or "color:" in body.replace("border-color:", ""))
        ]
        self.assertEqual(coloured, [], coloured)
        # The ground the pages' black buttons are set in is this page's own.
        self.assertIn("    --ink: #050607;\n", VIEWER)
        self.assertIn("    --line: #30363a;\n", VIEWER)


if __name__ == "__main__":
    unittest.main()
