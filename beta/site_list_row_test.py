#!/usr/bin/env python3
"""The site list is one row across the top of every page, and its folders,
Charts/ and Thought exercises/, drop their pages down.

Operator, 2026-11-24: "try putting the vertical menu from home... civ across
the top instad. charts/ can drop down folder style and the user can pick the
right chart". Until then the list stood in a column to the left of the title,
and the pages of Charts/ were listed under it only on those pages.

So every page `publish.sh` publishes with a header (Home, Tournaments and the
pages of Charts/) carries the list first in its header, over the title, and
in it Charts/ is a folder: its own link still opens the folder's first page,
and a list of all its pages, the same on every page, drops down from it when
it is pointed at, tabbed to or, on a touch screen, tapped. The page on screen
is ringed in white, and on a page of Charts/ so is the folder.

Operator, 2026-11-28: "move our minigames into a new folder: minigames/ that
can sit below civ 6 in the list. the order in the minigames should be edge
..., doc...., moneyball...". So the row ends in a second folder, Thought exercises/,
after Civ 6: the three games played on the simulator, which until then stood
in the row between Charts/ and CIVVIS, drop down from it in that order, and
its own link opens the first of them. They keep the addresses they had. A
list that would drop past the right edge of the page, as the last name's
would at some widths, is moved left until it is on the page.

The simulator keeps its list behind a button in a column: the map has the
top of the screen. (So does Wizard Chess's page, which is set aside since
2026-11-24 and is not published.)

    python3 beta/site_list_row_test.py
"""

from __future__ import annotations

import pathlib
import re
import unittest

BETA = pathlib.Path(__file__).resolve().parent
PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")
# A page `publish.sh` still publishes from a pinned revision that has it,
# which main's tree no longer does (AI Insights since 2026-12-04), is not here.
SOURCES = sorted(source for source in set(re.findall(r'_page="\$source_tree/beta/([a-z_]+\.html)"', PUBLISH))
                 if (BETA / source).is_file())

#: Charts/'s pages, in the order its list gives them, by address (operator,
#: 2026-11-24: "move ai interpretablity to the top of the charts/ then civ
#: analytics, win analytics. elo rankings.. civvis performanc"; and, later
#: that day, "we want a new ai insights", which is listed over them; and,
#: 2026-11-26, "please add another chart to the end of charts/ called random
#: ai charts"; and, 2026-11-28, "add a project chronology to charts/ at the
#: end for now", the last until General was put after it on 2026-12-11: "Add
#: the live charts for these over time a new chart/General"). AI Insights left
#: the list on 2026-12-04, when its
#: one chart moved to Unreviewed Gen AI Charts (operator: "move ai inishgt
#: chart into unreviewed gen ai charts. scra the title and notes").
#: Civ AI Interpretability stands under ELO Rankings since 2026-12-10
#: (operator: "lets move civ ai interpreability under elo rankings in the
#: list"); Charts/ itself still opens it.
#: Since 2026-12-20 the order is the one asked that day, and Tournaments, a
#: name of the row until then, is the third page of it (operator: "lets move
#: tournaments under charts/. please reorder: general, elo rankings,
#: tournaments, win analytics, civ analytics, civvis ai interpretability,
#: civvis performance, project chronology, less refined gen ai charts").
CHARTS = [
    ("general", "General"),
    ("elo-rankings", "ELO Rankings"),
    ("tournaments", "Tournaments"),
    ("win-analytics", "Win Analytics"),
    ("civ-analytics", "Civ Analytics"),
    ("civ-ai-interpretability", "Civ AI Interpretability"),
    ("civvis-performance", "CIVVIS Performance"),
    ("project-chronology", "Project Chronology"),
    ("unreviewed-gen-ai-charts", "Unreviewed Gen AI Charts"),
]
#: Thought exercises/'s games, in the order its list gives them, by address
#: (operator, 2026-11-28: "the order in the minigames should be edge ...,
#: doc...., moneyball...").
GAMES = [
    ("edge-of-tomorrow", "CIVVIS: Edge of Tomorrow"),
    ("doctor-strange", "Doctor Strange's CIVVIS"),
    ("moneyball", "CIVVIS: Moneyball"),
]
LINK = re.compile(r'<a class="(site-link(?: sub-link)?)" href="([^"]*)"([^>]*)>([^<]+)</a>')


def headed() -> dict[str, str]:
    """The published pages whose header carries the site list."""
    found = {}
    for source in SOURCES:
        page = (BETA / source).read_text(encoding="utf-8")
        if '<header class="shell site-header">' in page and '<nav class="site-nav"' in page:
            found[source] = page
    return found


def address(page: str) -> str:
    return re.search(r'<link rel="canonical" href="https://civvis\.ai/([^"]+)">', page).group(1)


class Row(unittest.TestCase):
    def test_the_pages_with_a_header_are_found(self):
        # Discovered, so an empty glob fails rather than passes.
        self.assertGreaterEqual(set(headed()), {
            "landing.html", "tournaments.html", "research.html", "elo.html",
            "civs.html", "performance.html", "interpretability.html",
            "random.html", "chronology.html", "general.html", "battle.html",
        })

    def test_the_list_is_first_in_the_header_over_the_title(self):
        for source, page in headed().items():
            header = page[page.index('<header class="shell site-header">'):page.index("</header>")]
            with self.subTest(page=source):
                self.assertRegex(header, r'^<header class="shell site-header">\s*<!--[\s\S]*?-->\s*<nav class="site-nav"')
                self.assertLess(header.index('<nav class="site-nav"'), header.index('<div class="site-brand">'))
                self.assertLess(header.index('<div class="site-brand">'), header.index('<h1 class="site-title">'))
                self.assertIn("  .site-nav { display: flex; flex: 1 0 100%; flex-wrap: wrap; align-items: center; gap: 5px; }\n", page)
                # Every name on one line, and nothing left of the column.
                self.assertIn("    white-space: nowrap;\n", page[page.index("  .site-link {"):])
                self.assertNotIn(".site-nav { display: grid", page)
                self.assertNotIn("width: 0; min-width: 100%", page)

    def test_the_names_are_tall_enough_for_a_finger(self):
        # 24px high and 5px apart was easy to miss on a phone. The rule comes
        # after the row's own, which weigh the same, so that it wins.
        for source, page in headed().items():
            with self.subTest(page=source):
                rule = page.index("  @media (pointer: coarse) {\n    .site-nav { gap: 8px 6px; }\n")
                block = page[rule:page.index("\n  }\n", rule)]
                self.assertIn("    .site-link { min-height: 36px; box-sizing: border-box; padding-inline: 9px; }", block)
                self.assertIn("    .site-menu { gap: 8px; }", block)
                for name in ("  .site-nav {", "  .site-link {", "  .site-menu {"):
                    self.assertLess(page.index("\n" + name), rule)

    def test_charts_drops_the_same_list_down_on_every_page(self):
        for source, page in headed().items():
            here = address(page)
            nav = page[page.index('<nav class="site-nav"'):page.index("</nav>")]
            with self.subTest(page=source):
                # Two folders: Charts/, and Thought exercises/ at the end of the row.
                self.assertEqual(nav.count('<div class="site-folder">'), 1)
                self.assertEqual(nav.count('<div class="site-folder'), 2)
                folder = nav[nav.index('<div class="site-folder">'):]
                top = LINK.search(folder)
                self.assertEqual((top.group(1), top.group(4)), ("site-link", "Charts/"))
                menu = folder[folder.index('<div class="site-menu">'):folder.index("</div>")]
                listed = LINK.findall(menu)
                self.assertEqual([name for _, _, _, name in listed], [name for _, name in CHARTS])
                self.assertTrue(all(cls == "site-link sub-link" for cls, _, _, _ in listed))
                # Each entry is lane-relative and lands on its page: `./` on
                # the page itself, a sibling from a page of Charts/, and
                # down into charts/ from Home and Tournaments.
                for (_, href, rest, name), (slug, _) in zip(listed, CHARTS):
                    if here == f"charts/{slug}/":
                        self.assertEqual((href, rest), ("./", ' aria-current="page"'))
                    elif here.startswith("charts/"):
                        self.assertEqual(href, f"../{slug}/")
                    else:
                        self.assertEqual(href, f"../charts/{slug}/")
                # Charts/ itself opens the folder's first page.
                self.assertEqual(top.group(2), listed[0][1])
                # Nothing but the two folders' pages is set in as a sub-link.
                self.assertEqual(nav.count("sub-link"), len(CHARTS) + len(GAMES))

    def test_thought_exercises_ends_the_row_and_drops_the_three_games_down(self):
        for source, page in headed().items():
            here = address(page)
            # Every game is the viewer at the lane's own level: one up from
            # Home and Tournaments, two from a page of Charts/.
            up = "../../" if here.startswith("charts/") else "../"
            nav = page[page.index('<nav class="site-nav"'):page.index("</nav>")]
            with self.subTest(page=source):
                self.assertEqual(nav.count('<div class="site-folder game-folder">'), 1)
                before, folder = nav.split('<div class="site-folder game-folder">')
                # The way to play the agents in Civilization VI itself follows
                # AI Debugger as a name of the row like the others, on one line
                # (operator, 2026-12-01: "fix the positioning of the new
                # 'Play against CIVVIS.ai Agents in Civ 6' (and update
                # wording)"). From 2026-12-01 until then the two stood in a
                # box of their own, the link on two lines under Civ 6: the
                # row centres what is in it, so the box lifted Civ 6 above
                # the other names and hung the link under them, and on a
                # phone it ran Thought exercises/ off the screen.
                self.assertNotIn("civ6-links", page)
                # The row in the order asked for on 2026-12-22 (operator:
                # "lets reorder to: home, civvis, ai debugger, battle
                # civvis..., civ 6, charts/, thought exercises/").
                row = [link for link in LINK.findall(before) if link[0] == "site-link"]
                self.assertEqual([name for _, _, _, name in row],
                                 ["Home", "CIVVIS", "AI Debugger", "Battle CIVVIS AI in Civ 6 ⚔️", "Civ 6", "Charts/"])
                beta = row[3]
                # It opens the setup page on the site, lane-relative, not the
                # README on GitHub (operator, 2026-12-03: "the online page
                # should have instruction on how to help setup visually ...
                # this will be our canonical setup instructions").
                self.assertEqual(beta[1], ("../../" if here.startswith("charts/") else "../") + "battle-civvis-ai-in-civ-6/")
                self.assertNotIn("target=", beta[2])
                # The same name on every page, Home's too (operator,
                # 2026-12-03: "Change button wording to: Battle CIVVIS AI
                # in Civ 6 (swords emoji)").
                self.assertEqual(beta[3], 'Battle CIVVIS AI in Civ 6 ⚔️')
                self.assertRegex(before, r'>AI Debugger</a>\n      <a class="site-link" href="(\.\./)+battle-civvis-ai-in-civ-6/"[^>]*>[^<\n]+</a>\n      <a class="site-link" [^>]*>Civ 6</a>\n')
                # The label keeps its own case and stays on one line.
                self.assertRegex(page, r'\.site-link\[href\$="/battle-civvis-ai-in-civ-6/"\] \{'
                                       r'\s*text-transform: none; letter-spacing: normal;')
                self.assertNotIn("white-space: pre", page[page.index(".site-link {"):page.index(".site-folder {")])
                self.assertRegex(folder, r'^\s*<a class="site-link" [^>]*>Thought exercises/</a>\s*<div class="site-menu">'
                                         r'(\s*<a class="site-link sub-link" [^>]*>[^<]+</a>){%d}\s*</div>\s*</div>\s*$' % len(GAMES))
                top, *listed = LINK.findall(folder)
                self.assertEqual((top[0], top[3]), ("site-link", "Thought exercises/"))
                self.assertEqual([(cls, href, name) for cls, href, _, name in listed],
                                 [("site-link sub-link", up + slug, name) for slug, name in GAMES])
                # Thought exercises/ itself opens the folder's first game, as
                # Charts/ opens its first page.
                self.assertEqual(top[1], listed[0][1])
                # No game is ever the page on screen here.
                self.assertNotIn("aria-current", folder)
                # The folder does not wear the colours of the game it opens:
                # its own rule, the simulator's black, follows the games'
                # rules, which weigh the same, and comes before the ring.
                own = ("  .game-folder > .site-link { background: #050607; color: #c9cecb; box-shadow: inset 0 0 0 1px #30363a; }\n"
                       "  .game-folder > .site-link:hover, .game-folder > .site-link:focus-visible "
                       "{ background: #181c1f; color: #fff; box-shadow: inset 0 0 0 1px #30363a; }\n")
                self.assertEqual(page.count(own), 1)
                for slug, _ in GAMES:
                    self.assertLess(page.index(f'  .site-link[href$="/{slug}"]:focus-visible {{'), page.index(own))
                self.assertLess(page.index(own), page.index('  .site-link[aria-current="page"],'))

    def test_the_list_opens_by_pointer_keyboard_and_touch(self):
        for source, page in headed().items():
            with self.subTest(page=source):
                self.assertIn("  .site-menu {\n    position: absolute;", page)
                self.assertIn("    display: none;", page[page.index("  .site-menu {"):])
                self.assertIn(
                    "  .site-folder:hover > .site-menu,\n"
                    "  .site-folder:focus-within > .site-menu,\n"
                    "  .site-folder.is-open > .site-menu { display: grid; }\n",
                    page,
                )
                # A strip over the gap keeps the list open on the way down.
                self.assertIn('  .site-menu::before { content: ""; position: absolute; left: 0; right: 0; top: -7px; height: 7px; }\n', page)
                # Touch: the first tap opens, a tap elsewhere closes; a
                # pointer that can hover is left to follow the link.
                script = page[page.index("<script data-site-folder>"):]
                script = script[:script.index("</script>")]
                self.assertIn('matchMedia("(hover: hover)").matches', script)
                # Every folder of the row is wired, not the first alone.
                self.assertIn('for (const folder of document.querySelectorAll(".site-folder")) {', script)
                self.assertNotIn('document.querySelector(".site-folder")', script)
                self.assertIn('event.preventDefault();\n          folder.classList.add("is-open");\n          fit();', script)
                self.assertIn('if (!folder.contains(event.target)) folder.classList.remove("is-open");', script)
                # A list that would drop past the right edge is moved left
                # onto the page, when it is pointed at, tabbed to or tapped
                # open, and never further than the page's own left edge.
                self.assertIn('const past = menu.getBoundingClientRect().right - (document.documentElement.clientWidth - 8);', script)
                self.assertIn('if (past > 0) menu.style.left = `${-Math.ceil(Math.min(past, Math.max(room, 0)))}px`;', script)
                self.assertIn('folder.addEventListener("pointerenter", fit);', script)
                self.assertIn('folder.addEventListener("focusin", fit);', script)
                self.assertEqual(page.count("<script data-site-folder>"), 1)
                self.assertLess(page.index("</nav>"), page.index("<script data-site-folder>"))

    def test_the_page_on_screen_is_ringed_and_so_is_its_folder(self):
        for source, page in headed().items():
            nav = page[page.index('<nav class="site-nav"'):page.index("</nav>")]
            with self.subTest(page=source):
                self.assertEqual(nav.count('aria-current="page"'), 1)
                self.assertIn(
                    '  .site-link[aria-current="page"],\n'
                    '  .site-folder:has([aria-current="page"]) > .site-link { box-shadow: inset 0 0 0 2px #fff; }\n',
                    page,
                )


if __name__ == "__main__":
    unittest.main()
