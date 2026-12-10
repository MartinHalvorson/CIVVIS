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
took its shorter name back ("change civvis ai debugger to AI Debugger").

Until then a list was all one colour, the colour of the page it stood on:
six blue buttons on the pages, six black ones in the simulator. Now a button
says where it goes, and says the same thing on every page:

    Home, Charts/ and its pages, Tournaments     the pages' blue
    CIVVIS                                       gold
    AI Debugger                                  the simulator's black, and
                                                 a green bug after the name
    Doctor Strange's CIVVIS                       Doctor Strange's blue and
                                                 crimson, in an orange glow
    CIVVIS: Edge of Tomorrow                        the film poster's gunmetal
                                                 into ember, ringed in steel
    CIVVIS: Moneyball                            a ballpark's greens, ringed
                                                 in the base lines' chalk
    Civ 6                                        the blue of Steam's buttons
    Thought exercises/                                   the simulator's black: the
                                                 folder of the three games,
                                                 each in its own colours in
                                                 the list it drops down

and the page on screen keeps its colour and is ringed in white (it was gold
until gold became CIVVIS's).

The pages do it without a word in the markup, which a dozen tests pin as it
stands: a link that ends at the lane's own address (`../`, or two up from a
page of Charts/) is CIVVIS, one that ends `/debugger` is AI Debugger (the
simulator with a seat of your own), one that ends `/doctor-strange` is Doctor
Strange's Civ 6 (the same game shown as a tree of two timelines), one that
ends `/edge-of-tomorrow` is Edge of Tomorrow (the same game with a jump back;
the three are the simulator at addresses of their own since 2026-11-26, and
were `?mode=play`, `?mode=strange` and `?mode=tomorrow` until then), and a
link to Steam's shop is Civ 6. So this reads every page `publish.sh`
publishes and holds each list to it: the six rules are there, and they catch
those links and no other. The one link the markup does mark is Thought exercises/'s
own: it opens the folder's first game, as Charts/ opens its first page, so by
its address alone it would wear that game's colours; the folder is classed
(`game-folder`) and a later rule of the same weight gives its link the
simulator's black. The simulator's own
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
#: Steam's button blue, the dark end under the name so the name reads.
STEAM = (
    '  .site-link[href^="https://store.steampowered.com/"] { background: linear-gradient(90deg, #1a44c2 35%, #47bfff); color: #fff; }\n'
    '  .site-link[href^="https://store.steampowered.com/"]:hover,\n'
    '  .site-link[href^="https://store.steampowered.com/"]:focus-visible { background: linear-gradient(90deg, #2352d6 35%, #73cfff); color: #fff; }\n'
)
#: Thought exercises/, the folder that ends the list (operator, 2026-11-28: "move our
#: minigames into a new folder: minigames/ that can sit below civ 6 in the
#: list"). Its own link opens its first game and would wear that game's
#: colours by its address, so a rule after the games', of the same weight,
#: gives it the simulator's black, AI Debugger's (the lane's choice).
FOLDER = (
    "  .game-folder > .site-link { background: #050607; color: #c9cecb; box-shadow: inset 0 0 0 1px #30363a; }\n"
    "  .game-folder > .site-link:hover, .game-folder > .site-link:focus-visible "
    "{ background: #181c1f; color: #fff; box-shadow: inset 0 0 0 1px #30363a; }\n"
)
#: The link of that folder itself, as the markup has it.
FOLDER_LINK = re.compile(r'<div class="site-folder game-folder">\s*<a class="site-link" href="[^"]*"[^>]*>([^<]+)</a>')
#: The pages a folder lists, by the folder's opening tag.
MENU = r'{folder}\s*<a class="site-link" [^>]*>[^<]+</a>\s*<div class="site-menu">(.*?)</div>'
#: Wizard Chess stood last in the list from 2026-11-23, on a chessboard of a
#: button, and was set aside on 2026-11-24 (operator: "lets set aside wizard
#: chess right now. please remove from civvis.ai"). No list names it and no
#: rule colours it: neither its name nor its address is on a page.
SET_ASIDE = re.compile(r"(?i)wizard.chess|chesslink")


def ground(href: str, folder: bool = False, *, home: bool = False) -> str:
    """What the rules make of a link, read as the browser reads them: `$=`
    is "ends with" and `^=` "starts with". The games' folder's own link is
    caught by the later rule (`FOLDER`), whatever it opens."""
    if folder:
        return "folder"
    if href.endswith("../"):
        return "gold"
    if href.endswith("/debugger"):
        return "black"
    if href.endswith("/edge-of-tomorrow"):
        return "tomorrow"
    if href.endswith("/moneyball"):
        return "moneyball"
    if href.endswith("/three-fronts"):
        return "fronts"
    if href.endswith("/at-worlds-end"):
        return "worldsend"
    if href.endswith("/doctor-strange"):
        return "strange"
    if href.startswith("https://store.steampowered.com/"):
        return "steam"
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
        # pass: Home, Tournaments and the pages of Charts/.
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
                self.assertEqual(page.count(STEAM), 1)
                self.assertEqual(page.count(FOLDER), 1)
                self.assertNotRegex(page, SET_ASIDE)
                # The strange rule comes after the black, so nothing from
                # the simulator's black is left on it at equal weight.
                self.assertLess(page.index(GOLD), page.index(BLACK))
                self.assertLess(page.index(BLACK), page.index(TOMORROW))
                self.assertLess(page.index(TOMORROW), page.index(STRANGE))
                # The folder's rule comes after every game's, so at equal
                # weight it is the one its link wears, and before the ring.
                self.assertLess(page.index(STRANGE), page.index(FOLDER))
                self.assertLess(page.index('  .site-link[href$="/moneyball"]:focus-visible {'), page.index(FOLDER))
                self.assertLess(page.index('  .site-link[href$="/three-fronts"]:focus-visible {'), page.index(FOLDER))
                self.assertLess(page.index('  .site-link[href$="/at-worlds-end"]:focus-visible {'), page.index(FOLDER))
                self.assertLess(page.index(FOLDER), page.index(RING))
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
            folders = set(FOLDER_LINK.findall(nav_of(source)))
            home = source == "landing.html"
            beta_label = BATTLE_NAME
            worn = {name: ground(href, name in folders, home=home) for name, href in links}
            with self.subTest(page=source):
                self.assertEqual({name for name, kind in worn.items() if kind == "gold"}, {"CIVVIS"})
                self.assertEqual({name for name, kind in worn.items() if kind == "black"}, {"AI Debugger"})
                # Thought exercises/ is the one folder so marked, and wears its own rule.
                self.assertEqual(folders, {"Thought exercises/"})
                self.assertEqual({name for name, kind in worn.items() if kind == "folder"}, {"Thought exercises/"})
                self.assertEqual({name for name, kind in worn.items() if kind == "tomorrow"}, {"CIVVIS: Edge of Tomorrow"})
                self.assertEqual({name for name, kind in worn.items() if kind == "moneyball"}, {"CIVVIS: Moneyball (concept)"})
                self.assertEqual({name for name, kind in worn.items() if kind == "fronts"}, {"CIVVIS: Three Fronts"})
                self.assertEqual({name for name, kind in worn.items() if kind == "worldsend"}, {"CIVVIS: At World's End"})
                # The list in the operator's order: Tournaments before
                # Charts/, and CIVVIS just above AI Debugger (2026-11-28:
                # "move tournaments above charts in the ordering", "move
                # civvis above the civvis ai debugger in the ordering"), then
                # Civ 6, and last the folder of the three games, which
                # stood between Charts/ and CIVVIS until later that day
                # ("move our minigames into a new folder: minigames/ that
                # can sit below civ 6 in the list").
                self.assertEqual([name for name in worn if name not in under_names(source)],
                                 ["Home", "Tournaments", "Charts/", "CIVVIS", "AI Debugger", "Civ 6", beta_label, "Thought exercises/"])
                # And in the folder, the games in the order asked for ("the
                # order in the minigames should be edge ..., doc....,
                # moneyball...").
                self.assertEqual(listed_under(source, '<div class="site-folder game-folder">'),
                                 ["CIVVIS: Edge of Tomorrow", "Doctor Strange's CIVVIS", "CIVVIS: Moneyball (concept)",
                                  "CIVVIS: Three Fronts", "CIVVIS: At World's End"])
                self.assertEqual({name for name, kind in worn.items() if kind == "strange"}, {"Doctor Strange's CIVVIS"})
                self.assertEqual({name for name, kind in worn.items() if kind == "steam"}, {"Civ 6"})
                # The list ends at the folder and its three games: Wizard
                # Chess, which stood last, below Civ 6, is set aside.
                self.assertEqual(list(worn)[-6:], ["Thought exercises/", "CIVVIS: Edge of Tomorrow",
                                                   "Doctor Strange's CIVVIS", "CIVVIS: Moneyball (concept)",
                                                   "CIVVIS: Three Fronts", "CIVVIS: At World's End"])
                self.assertNotIn("Wizard Chess", worn)
                self.assertEqual({name for name, kind in worn.items() if kind == "battle"}, {beta_label})
                blue = {name for name, kind in worn.items() if kind == "blue"}
                self.assertLessEqual({"Home", "Charts/", "Tournaments"}, blue)
                # Chaos Monkey stood between Experiments and CIVVIS on
                # 2026-11-25 and is off the site since 2026-11-26.
                self.assertNotIn("Chaos Monkey", worn)
                # Whatever else is blue is a page of Charts/, set in under
                # it, and whatever is set in under Thought exercises/ is a game in
                # its own colours: none of them is blue.
                under = set(listed_under(source, '<div class="site-folder">'))
                self.assertGreaterEqual(len(under), 6)
                self.assertEqual(blue - {"Home", "Charts/", "Tournaments"}, under)
                self.assertEqual(under_names(source) - under,
                                 {"CIVVIS: Edge of Tomorrow", "Doctor Strange's CIVVIS", "CIVVIS: Moneyball (concept)",
                              "CIVVIS: Three Fronts", "CIVVIS: At World's End"})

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
            ("chartslink", "Charts/"),
            ("tourlink", "Tournaments"),
            ("watchlink", "CIVVIS"),
            ("playlink", "AI Debugger"),
            ("civ6link", "Civ 6"),
            # Two lines (operator, 2026-12-04: "battle civvis AI on top
            # please. (swords) in Civ 6 swords on bottom please").
            ("civ6betalink", 'Battle CIVVIS AI\n<span class="sword">⚔️</span> in Civ 6 <span class="sword">⚔️</span>'),
            ("gameslink", "Thought exercises/"),
            ("tomorrowlink", "CIVVIS: Edge of Tomorrow"),
            ("strangelink", "Doctor Strange's CIVVIS"),
            ("moneyballlink", "CIVVIS: Moneyball (concept)"),
            ("frontslink", "CIVVIS: Three Fronts"),
            ("worldsendlink", "CIVVIS: At World's End"),
        ):
            self.assertRegex(VIEWER, rf'<a class="home-link" id="{mark}" [^>]*>{re.escape(name)}</a>')

    def test_the_pages_are_blue_and_civ_6_is_steam(self):
        # The same blue as the pages' own lists, and the same Steam blue.
        self.assertIn("  #homelink, #chartslink, #tourlink { color: #a8d8f5; border-color: #3b6788; background: #274b66; }\n", VIEWER)
        self.assertIn("  #homelink:hover, #chartslink:hover, #tourlink:hover { color: #fff; border-color: #66c0f4; background: #315d7e; }\n", VIEWER)
        self.assertNotIn("chaoslink", VIEWER)
        self.assertIn(
            "  #civ6link {\n"
            "    color: #fff; border-color: transparent;\n"
            "    background: linear-gradient(90deg, #1a44c2 35%, #47bfff) border-box;\n"
            "  }\n",
            VIEWER,
        )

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
            "    font-size: 13px; font-weight: 750; line-height: 1.3;\n"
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
        # column) and Battle CIVVIS AI 12px (11px).
        self.assertIn("color: var(--muted); font-size: calc(var(--type-caption) + 1px); font-weight: 650;", VIEWER)
        self.assertIn("  --type-caption: 9.5px;\n", VIEWER)
        self.assertIn("#side .brand:has(> .head-links:not([hidden])) #civ6betalink {\n"
                      "      font-family: Arial, sans-serif; font-size: 12px; letter-spacing: -.015em;\n", VIEWER)
        self.assertIn("grid-column: auto; padding: 1.5px 2px 2.5px; font-size: 9.5px; letter-spacing: .02em;\n", VIEWER)

    def test_wizard_chess_is_set_aside(self):
        # The list is the names above and ends at Thought exercises/ and its three
        # games; nothing in the simulator names Wizard Chess or the link it
        # had.
        nav = VIEWER[VIEWER.index('<nav class="head-links" id="headlinks"'):]
        nav = nav[:nav.index("</nav>")]
        self.assertEqual(
            re.findall(r'<a class="home-link" id="([a-z0-9]+)"', nav),
            ["homelink", "tourlink", "chartslink", "watchlink", "playlink", "civ6link", "civ6betalink",
             "gameslink", "tomorrowlink", "strangelink", "moneyballlink", "frontslink", "worldsendlink"])
        self.assertNotRegex(VIEWER, SET_ASIDE)

    def test_thought_exercises_is_a_folder_that_drops_the_three_games_down(self):
        # Operator 2026-11-28: "move our minigames into a new folder:
        # minigames/ that can sit below civ 6 in the list. the order in the
        # minigames should be edge ..., doc...., moneyball...". The folder
        # ends the list, its own link opens its first game, and the three
        # are in the list it drops down, at the addresses they had.
        self.assertIn(
            '        <div class="home-folder" id="gamesfolder">\n'
            '          <a class="home-link" id="gameslink" href="edge-of-tomorrow" target="_top" '
            'title="Games to play on the simulator: with a jump back, on two timelines, or by the numbers alone.">Thought exercises/</a>\n'
            '          <div class="home-menu">\n'
            '            <a class="home-link" id="tomorrowlink" href="edge-of-tomorrow" target="_top">CIVVIS: Edge of Tomorrow</a>\n'
            '            <a class="home-link" id="strangelink" href="doctor-strange" target="_top">Doctor Strange\'s CIVVIS</a>\n'
            '            <a class="home-link" id="moneyballlink" href="moneyball" target="_top">CIVVIS: Moneyball (concept)</a>\n'
            '            <a class="home-link" id="frontslink" href="three-fronts" target="_top">CIVVIS: Three Fronts</a>\n'
            '            <a class="home-link" id="worldsendlink" href="at-worlds-end" target="_top">CIVVIS: At World\'s End</a>\n'
            '          </div>\n'
            '        </div>\n'
            '      </nav>\n',
            VIEWER,
        )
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
        # The folder has a row of its own two by two, and a caret.
        self.assertIn("  .head-links > #playlink, .head-links > #civ6link, .head-links > .home-folder { grid-column: 1 / -1; }\n", VIEWER)
        self.assertIn('  #gameslink::after { content: "\\25BE"; }\n', VIEWER)
        # Touch: the first tap opens, a tap elsewhere closes; a pointer that
        # can hover is left to follow the link.
        script = VIEWER[VIEWER.index("<script data-home-folder>"):]
        script = script[:script.index("</script>")]
        self.assertEqual(VIEWER.count("<script data-home-folder>"), 1)
        self.assertLess(VIEWER.index('<div class="home-folder" id="gamesfolder">'), VIEWER.index("<script data-home-folder>"))
        self.assertIn('const folder = document.getElementById("gamesfolder");', script)
        self.assertIn('matchMedia("(hover: hover)").matches', script)
        self.assertIn('event.preventDefault();\n          folder.classList.add("is-open");', script)
        self.assertIn('if (!folder.contains(event.target)) folder.classList.remove("is-open");', script)

    def test_thought_exercises_keeps_the_black_and_is_ringed_with_its_game(self):
        # Like AI Debugger, the folder wears the list's own rule, the
        # simulator's panel inside its line: no rule recolours it.
        rules = [chunk.rpartition("{") for chunk in VIEWER.split("}")]
        coloured = [
            selector for selector, _, body in rules
            if "#gameslink" in selector
            and ("background" in body or "color:" in body.replace("border-color:", ""))
        ]
        self.assertEqual(coloured, [], coloured)
        # A game on screen rings its folder as well as itself, as a page of
        # Charts/ rings Charts/ on the pages.
        self.assertIn(
            "  html.seat-known:is(.strange, .tomorrow, .moneyball, .worldsend) body:not(.watching-sim) #gameslink "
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
        self.assertIn("  #playlink {\n"
                      "    grid-auto-flow: column; justify-content: start; align-items: center; column-gap: .3em;\n", VIEWER)
        # Operator 2026-11-26: "make the debugger button 30% taller. make the
        # bug bigger too": 1.3 times a one-line link's border box, and the
        # bug grown from 1.15em to fill it.
        self.assertIn("    min-height: calc((1.56em + 8.4px) * 1.3);\n", VIEWER)
        bug = VIEWER[VIEWER.index("  #playlink::after {\n"):]
        bug = bug[:bug.index("  }\n")]
        self.assertIn('content: ""; width: 1.6em; height: 1.6em;', bug)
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
            "  html.seat-known.moneyball body:not(.watching-sim) #moneyballlink,\n"
            "  html.seat-known.worldsend body:not(.watching-sim) #worldsendlink,\n"
            "  html.seat-known.fronts #frontslink {\n"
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
