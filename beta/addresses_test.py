#!/usr/bin/env python3
"""An address follows the page's name in the site list.

Operator, 2026-11-23: "clean up the URL please. standardized. please remove
research from the url". Until then four pages answered at addresses that were
not their names. Win Analytics was at `/research`, what the page was called
the day it was written, three names ago. CIVVIS Performance and AI
Interpretability stood beside it at the top of the site, although the list
keeps them under Charts/. Auto-Tourneys was at `/tournaments`. On 2026-11-24
Auto-Tourneys took its first name back, Tournaments (operator: "change
auto-outnrye to Tournaments"), and with it `/tournaments`; `/auto-tourneys`
forwards there. The same day AI Interpretability was named Civ AI
Interpretability (operator: "please change AI interpretability to "Civ AI
Interpretability""), and `/charts/ai-interpretability` forwards to where it
is now. On 2026-11-25 Tournaments was named Experiments (operator: "rename
tournaments to experiments"), at `/experiments`, and on 2026-11-26 it took
its name and `/tournaments` back (operator: "change experiments back to
tournaments"); `/experiments` forwards there. On 2026-12-20 Tournaments
became a page of Charts/ (operator: "lets move tournaments under charts/"),
and its address went into the folder with it; `/tournaments` forwards there.

The rule, for every page the site list names: the address is the name as the
list shows it, in lower case with a hyphen for anything that is not a letter
or a digit, and a page listed under a folder (Charts/) sits in that folder.

    Home                       /home/
    Charts/
      General                  /charts/general/
      ELO Rankings             /charts/elo-rankings/
      Tournaments              /charts/tournaments/
      Win Analytics            /charts/win-analytics/
      Civ Analytics            /charts/civ-analytics/
      Civ AI Interpretability  /charts/civ-ai-interpretability/
      CIVVIS Performance       /charts/civvis-performance/

The simulator's own pages are the exception, at the short addresses the
operator gave them (below, `SIMULATOR`), and they kept those when the three
games among them went into a folder of the list on 2026-11-28 (operator:
"move our minigames into a new folder: minigames/ that can sit below civ 6
in the list"): Thought exercises/ is a folder of the list, not of the site, and its
own link opens its first game where that game always was.

    Thought exercises/
      CIVVIS: Edge of Tomorrow   /edge-of-tomorrow
      Doctor Strange's CIVVIS    /doctor-strange
      CIVVIS: Moneyball          /moneyball

Two more games of the simulator keep the addresses they were given and are
on no list since 2026-12-13 (operator: "remove three fronts and at worlds end
from the thought exercises"): CIVVIS: Three Fronts at /three-fronts and
CIVVIS: At World's End at /at-worlds-end.

A page states its own address (its `<link rel="canonical">`), `publish.sh`
puts it there, and every link in it is relative to it. So this reads the
pages as they are written and holds each to the rule, and holds every link to
landing on a page: with pages at two depths, a link written for the wrong one
stays inside the lane and reaches nothing. It also holds the two tables of
the addresses pages have left (the router's, which forwards them, and the
publish check's) to each other and to the pages.

    python3 beta/addresses_test.py
"""

from __future__ import annotations

import pathlib
import posixpath
import re
import sys
import unittest

BETA = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(BETA))

import verify  # noqa: E402

PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")
WORKER = (BETA / "_worker.js").read_text(encoding="utf-8")
VIEWER = (BETA.parent / "web" / "index.html").read_text(encoding="utf-8")
#: The simulator's own pages, by the name the list shows, and the address
#: each opens (operator 2026-11-26: "maybe change the url for this to be of
#: the form: civvis.ai/edge-of-tomorrow. the others can be civvis.ai/debugger
#: and civvis.ai/doctor-strange"). They are the viewer at addresses of their
#: own, which the router serves (`SIMULATOR_PAGES` in _worker.js); the
#: operator named these two short, where the rule above would spell the
#: whole name.
SIMULATOR = {
    "Doctor Strange's CIVVIS": "doctor-strange",
    # Operator 2026-12-03: "lest make this send it mode the default mode in
    # doc strange. lets change the send it button to the Doctor Stranger's
    # Debugger and have that link to the present default screen": the
    # two-world screen, linked from Doctor Strange's own page, not the list.
    "Doctor Strange's Debugger": "doctor-strange-debugger",
    # "AI Debugger" again since 2026-11-28 (operator: "change civvis ai
    # debugger to AI Debugger").
    "AI Debugger": "debugger",
    "CIVVIS: Edge of Tomorrow": "edge-of-tomorrow",
    # Operator 2026-11-27: "add CIVVIS: Moneyball".
    "CIVVIS: Moneyball": "moneyball",
    # Operator 2026-12-02: "civ mode where we watch one civ in 4p tetrahedron
    # or whatever". Off the list since 2026-12-13, with the next (operator:
    # "remove three fronts and at worlds end from the thought exercises"):
    # the router still serves both addresses, and nothing links them.
    "CIVVIS: Three Fronts": "three-fronts",
    # Operator 2026-12-03: "add a minigame - CIVVIS: At World's End".
    "CIVVIS: At World's End": "at-worlds-end",
}
#: The games the list no longer names.
UNLISTED = ("CIVVIS: Three Fronts", "CIVVIS: At World's End")

#: The pages `publish.sh` publishes, found in the script rather than listed
#: here: a page added to a lane is held to the rule the day it is added.
# A page `publish.sh` still publishes from a pinned revision that has it,
# which main's tree no longer does (AI Insights since 2026-12-04), is not here.
SOURCES = sorted(source for source in set(re.findall(r'_page="\$source_tree/beta/([a-z_]+\.html)"', PUBLISH))
                 if (BETA / source).is_file())

STATED = re.compile(r'<link rel="canonical" href="https://civvis\.ai/([^"]*)/">')
LINK = re.compile(r'<a class="(site-link(?: sub-link)?)" href="([^"]*)"([^>]*)>([^<]+)</a>')

#: Names a lane already answers to, which no page may take.
TAKEN = {"test", "assets", "report", "beta", "build", "index"}


def slug(name: str) -> str:
    """A name of the site list as an address: `CIVVIS Performance` -> `civvis-performance`."""
    return re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")


def read(source: str) -> str:
    return (BETA / source).read_text(encoding="utf-8")


def stated(source: str) -> list:
    return STATED.findall(read(source))


def site_list(text: str) -> list:
    """The site list of a page: (classes, href, is this page, name) per link."""
    if '<nav class="site-nav"' not in text:
        return []
    nav = text[text.index('<nav class="site-nav"'):]
    nav = nav[:nav.index("</nav>")]
    return [
        (classes, href, 'aria-current="page"' in rest, name)
        for classes, href, rest, name in LINK.findall(nav)
    ]


def lands(address: str, link: str) -> str:
    """Where a relative link of the page at `address` comes out, in the lane."""
    target = link.split("#", 1)[0].split("?", 1)[0]
    return posixpath.normpath(posixpath.join(address, target))


#: Every page by the address it states.
ADDRESS = {source: (stated(source) or [""])[0] for source in SOURCES}


class Addresses(unittest.TestCase):
    def test_the_script_names_its_pages(self):
        # The glob this whole file stands on. Six pages on 2026-11-23.
        self.assertGreaterEqual(len(SOURCES), 6, SOURCES)
        for source in SOURCES:
            self.assertTrue((BETA / source).is_file(), source)

    def test_every_page_states_one_address_and_no_two_the_same(self):
        for source in SOURCES:
            self.assertEqual(len(stated(source)), 1, f"{source} states {stated(source)}")
            address = ADDRESS[source]
            # What `publish.sh` and the router read as a page: one name, or a
            # folder and a name.
            self.assertRegex(address, r"^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)?$", source)
            self.assertNotIn(address.split("/")[0], TAKEN, source)
        self.assertEqual(len(set(ADDRESS.values())), len(SOURCES), ADDRESS)
        # No page lives at a folder's own address: the folder opens its
        # first page.
        folders = {address.split("/")[0] for address in ADDRESS.values() if "/" in address}
        self.assertEqual(folders & set(ADDRESS.values()), set())

    def test_an_address_is_the_pages_name_in_the_site_list(self):
        named = 0
        for source in SOURCES:
            links = site_list(read(source))
            if not links:
                # A page the list does not name (the downloads page) keeps
                # the address it has.
                continue
            here = [index for index, link in enumerate(links) if link[2]]
            self.assertEqual(len(here), 1, f"{source} marks {len(here)} links as itself")
            classes, _, _, name = links[here[0]]
            if "sub-link" in classes:
                # Under the folder that stands over it in the list.
                over = [link for link in links[:here[0]] if "sub-link" not in link[0]][-1]
                self.assertTrue(over[3].endswith("/"), f"{source} stands under {over[3]!r}")
                expected = f"{slug(over[3])}/{slug(name)}"
            else:
                expected = slug(name)
            self.assertEqual(ADDRESS[source], expected, f"{source} is {name!r} in the site list")
            named += 1
        self.assertGreaterEqual(named, 5)

    def test_no_address_says_research(self):
        # The word left the site list on 2026-11-21, when the page became
        # Musings. The file names and the data slot keep it; an address a
        # reader sees does not.
        for source, address in ADDRESS.items():
            self.assertNotIn("research", address, source)
        self.assertNotIn('href="/research', VIEWER)

    def test_every_link_of_the_site_list_opens_the_page_it_names(self):
        # A name of the list to the address it opens: a page its own, a
        # folder its first page.
        by_name = {}
        for source in SOURCES:
            for classes, _, current, name in site_list(read(source)):
                if current:
                    by_name[name] = ADDRESS[source]
        firsts = {}
        for address in ADDRESS.values():
            if "/" in address:
                firsts.setdefault(address.split("/")[0], []).append(address)
        checked = 0
        for source in SOURCES:
            links = site_list(read(source))
            for index, (classes, href, current, name) in enumerate(links):
                if re.match(r"[a-z][a-z0-9+.-]*:", href):
                    continue  # Civ 6, on Steam
                where = lands(ADDRESS[source], href)
                if name in by_name:
                    self.assertEqual(where, by_name[name], f"{source}: {name} -> {href}")
                elif name.endswith("/"):
                    # The folder opens the first page listed under it:
                    # a page of the site (Charts/), or one of the
                    # simulator's own (Thought exercises/).
                    under = [link[3] for link in links[index + 1:] if "sub-link" in link[0]]
                    opens = (by_name.get(under[0]) or SIMULATOR[under[0]]) if under else sorted(firsts[slug(name)])[0]
                    if under:
                        self.assertEqual(where, opens, f"{source}: {name} -> {href}")
                    else:
                        self.assertIn(where, firsts[slug(name)], f"{source}: {name} -> {href}")
                elif name in SIMULATOR:
                    # The simulator's own pages, at addresses of their own.
                    self.assertEqual(where, SIMULATOR[name], f"{source}: {name} -> {href}")
                else:
                    # CIVVIS: the viewer, at the lane's root.
                    self.assertEqual(where, ".", f"{source}: {name} -> {href}")
                checked += 1
        self.assertGreaterEqual(checked, 25)

    def test_the_router_serves_the_simulators_pages_where_the_list_links_them(self):
        table = re.search(r"const SIMULATOR_PAGES = \{([^}]*)\};", WORKER).group(1)
        served = set(re.findall(r'"?([a-z][a-z-]*)"?\s*:', table))
        self.assertEqual(served, set(SIMULATOR.values()))
        # And the publish check knows no file stands at them.
        self.assertIn('{"debugger", "doctor-strange", "doctor-strange-debugger", "edge-of-tomorrow", "moneyball", "three-fronts", "at-worlds-end"}', PUBLISH)

    def test_the_folder_opens_the_same_page_from_everywhere(self):
        opens = {}
        for source in SOURCES:
            for classes, href, _, name in site_list(read(source)):
                if name.endswith("/"):
                    opens.setdefault(name, set()).add(lands(ADDRESS[source], href))
        # Civ AI Interpretability, Charts/'s first page again since AI
        # Insights left the list on 2026-12-04 (operator: "move ai inishgt
        # chart into unreviewed gen ai charts. scra the title and notes"), and
        # Edge of Tomorrow, the first of Thought exercises/ (operator, 2026-11-28:
        # "the order in the minigames should be edge ..., doc....,
        # moneyball...").
        # Since 2026-12-10 Civ AI Interpretability stands under ELO Rankings
        # (operator: "lets move civ ai interpreability under elo rankings in the
        # list"), and Charts/ opened Civ Analytics, the first then. Since
        # 2026-12-20 General is the first (operator: "please reorder:
        # general, elo rankings, tournaments, ..."), and Charts/ opens it.
        self.assertEqual(opens, {"Charts/": {"charts/general"}, "Thought exercises/": {"edge-of-tomorrow"}})
        self.assertIn('href="/charts/general" target="_top">Charts/</a>', VIEWER)
        self.assertRegex(VIEWER, r'<a class="home-link" id="gameslink" href="edge-of-tomorrow" target="_top"[^>]*>Thought exercises/</a>')

    def test_the_games_under_thought_exercises_keep_their_addresses(self):
        # A page listed under Charts/ sits in charts/. The games under
        # Thought exercises/ are the viewer at the addresses the operator gave them,
        # which the router serves; no page of the site sits in a minigames/.
        for source in SOURCES:
            links = site_list(read(source))
            if not links:
                continue
            names = [name for _, _, _, name in links]
            self.assertEqual(names[names.index("Thought exercises/") + 1:],
                             ["CIVVIS: Edge of Tomorrow", "Doctor Strange's CIVVIS", "CIVVIS: Moneyball"], source)
            for name in UNLISTED:
                self.assertNotIn(name, names, source)
                self.assertNotIn(SIMULATOR[name], read(source), f"{source} still links {name}")
            for classes, href, current, name in links[names.index("Thought exercises/") + 1:]:
                self.assertEqual(classes, "site-link sub-link", source)
                self.assertFalse(current, source)
                self.assertEqual(lands(ADDRESS[source], href), SIMULATOR[name], f"{source}: {name} -> {href}")
        self.assertFalse([address for address in ADDRESS.values() if address.startswith("minigames")])

    def test_every_relative_link_of_a_page_lands_on_a_page_or_the_viewer(self):
        # The same reading `publish.sh` gives the published pages, given here
        # to the pages as written, so a pull request's own checks see it.
        plain = re.compile(r"[A-Za-z0-9._~/?#=&%+-]+")
        addresses = set(ADDRESS.values())
        checked = 0
        for source in SOURCES:
            text = read(source)
            self.assertEqual(re.findall(r'(?:href|src)="(/[^"]*)"', text), [], source)
            for link in sorted(set(re.findall(r'(?:href|src)="([^"]*)"', text))):
                if not plain.fullmatch(link):
                    continue
                where = lands(ADDRESS[source], link)
                if where.startswith(f"{ADDRESS['landing.html']}/assets/"):
                    self.assertTrue(
                        (BETA / "assets" / where.split("/assets/", 1)[1]).is_file(), f"{source}: {link}")
                else:
                    self.assertIn(
                        where, addresses | {"."} | set(SIMULATOR.values()),
                        f"{source}, at {ADDRESS[source]}/, links {link}, which is no page of the site")
                checked += 1
        self.assertGreaterEqual(checked, 30)

    def test_the_viewer_links_pages_where_they_are(self):
        # Root-absolute as written (the desktop build serves the viewer at
        # the root); `publish.sh` makes each lane-relative, and knows a link
        # only as the address of a page the lane carries.
        linked = re.findall(r'href="/([a-z][^"?#]*)"', VIEWER)
        self.assertGreaterEqual(len(linked), 3, linked)
        for address in linked:
            self.assertIn(address, set(ADDRESS.values()), f'the viewer links "/{address}"')

    def test_wizard_chess_is_set_aside_and_is_no_page_of_the_site(self):
        # Operator, 2026-11-24: "lets set aside wizard chess right now. please
        # remove from civvis.ai". It was the last name in the list, at
        # /wizard-chess/, from 2026-11-23. The game stays in the tree
        # (`beta/chess.html`, `beta/chess/`); `publish.sh` publishes nothing
        # of it, no published page or the viewer names or links it, and the
        # publish check knows no such page.
        self.assertNotIn("chess.html", SOURCES)
        # The one line of `publish.sh` that names it copies nothing: it is
        # where a revision from the days the page was on the site pointed
        # its viewer's link, which is made lane-relative like every other
        # (left root-absolute it stopped every publish, the stable lane
        # being pinned to such a revision the hour the page was set aside).
        self.assertEqual(
            [line for line in PUBLISH.splitlines() if "chess" in line.lower() and not line.lstrip().startswith("#")],
            ['set_aside = ["wizard-chess", "chaos-monkey"]'])
        self.assertNotIn("wizard-chess", set(ADDRESS.values()))
        self.assertNotIn("wizard-chess", verify.ADDRESSES)
        for source in SOURCES:
            self.assertNotRegex(read(source), r"(?i)wizard.chess", source)
        self.assertNotRegex(VIEWER, r"(?i)wizard.chess|chesslink")

    def test_chaos_monkey_is_off_the_site(self):
        # Operator, 2026-11-26: "remove chaos monkey for now". It stood
        # between Experiments and CIVVIS, at /chaos-monkey/, on 2026-11-25.
        # Its page is out of the tree, `publish.sh` publishes nothing of it,
        # no page or the viewer names or links it, and the publish check
        # knows no such page. The one line of `publish.sh` that names it is
        # where an older revision's viewer pointed its link (see above).
        self.assertFalse((BETA / "chaos.html").exists())
        self.assertNotIn("chaos.html", SOURCES)
        self.assertEqual(
            [line for line in PUBLISH.splitlines() if "chaos" in line.lower() and not line.lstrip().startswith("#")],
            ['set_aside = ["wizard-chess", "chaos-monkey"]'])
        self.assertNotIn("chaos-monkey", set(ADDRESS.values()))
        self.assertNotIn("chaos-monkey", verify.ADDRESSES)
        for source in SOURCES:
            self.assertNotRegex(read(source), r"(?i)chaos.monkey", source)
        self.assertNotRegex(VIEWER, r"(?i)chaos.monkey|chaoslink")


class Moved(unittest.TestCase):
    """The addresses pages have left forward to where the pages are."""

    def router_table(self) -> dict:
        block = WORKER[WORKER.index("const MOVED = {"):]
        block = block[:block.index("};")]
        return dict(re.findall(r'^\s*"?([a-z][a-z0-9/-]*)"?: "([^"]+)",$', block, re.M))

    def test_the_router_and_the_publish_check_keep_one_table(self):
        moved = self.router_table()
        self.assertEqual(moved, verify.FORMER)
        self.assertGreaterEqual(len(moved), 5)
        # And one table of the pages back at an address they once left.
        block = WORKER[WORKER.index("const BETWEEN = {"):]
        block = block[:block.index("};")]
        between = {back: re.findall(r'"([^"]+)"', away)
                   for back, away in re.findall(r'^\s*"?([a-z][a-z0-9/-]*)"?: \[([^\]]*)\],$', block, re.M)}
        self.assertEqual(between, verify.BETWEEN)
        self.assertEqual(between, {"tournaments": ["auto-tourneys", "experiments"]})

    def test_a_page_back_at_an_address_it_left_forwards_from_the_one_in_between(self):
        # Tournaments was at /auto-tourneys/ from 2026-11-23 to 2026-11-24,
        # and at /experiments/ from 2026-11-25 to 2026-11-26. A lane pinned
        # to a revision of those days still has it there, and /tournaments/
        # forwards to it, as it did then; in a lane from after them both
        # forward to /tournaments/, and on to /charts/tournaments/ in one
        # from after 2026-12-20, when the page went there.
        for back, between in verify.BETWEEN.items():
            self.assertIn(back, verify.ADDRESSES)
            for away in between:
                self.assertEqual(verify.FORMER[away], back)
        self.assertIn("way.find((address) => Object.hasOwn(BETWEEN, address))", WORKER)

    def test_a_page_renamed_again_is_found_from_every_address_it_had(self):
        # Operator, 2026-11-25: "rename tournaments to experiments", and
        # 2026-11-26: "change experiments back to tournaments". The page has
        # been at /tournaments/, /auto-tourneys/, /tournaments/ again,
        # /experiments/ and /tournaments/ once more, and a lane has it
        # wherever its revision did.
        # Operator, 2026-12-20: "lets move tournaments under charts/". The
        # page went into the folder, to /charts/tournaments/, and
        # /tournaments/ is one more address it has left.
        self.assertEqual(ADDRESS["tournaments.html"], "charts/tournaments")
        self.assertEqual(verify.FORMER["experiments"], "tournaments")
        self.assertEqual(verify.FORMER["auto-tourneys"], "tournaments")
        self.assertEqual(verify.FORMER["tournaments"], "charts/tournaments")
        self.assertNotIn("charts/tournaments", verify.FORMER)
        self.assertEqual(verify.left_by("charts/tournaments"), ["tournaments", "experiments", "auto-tourneys"])
        under = ["home", "charts/tournaments"]   # a lane from after it went under Charts/
        back = ["home", "tournaments"]           # one with the name back, or from before either rename
        named = ["home", "experiments"]          # one pinned while it was Experiments
        between = ["home", "auto-tourneys"]      # one pinned to the days it was Auto-Tourneys
        asked = {address: [verify.forwards_to(address, lane) if address not in lane else address
                           for lane in (under, back, named, between)]
                 for address in ("charts/tournaments", "tournaments", "experiments", "auto-tourneys")}
        self.assertEqual(asked, {
            # Its address in the folder is no address at all in a lane from
            # before it went there, like any page a lane does not have yet.
            "charts/tournaments": ["charts/tournaments", None, None, None],
            "tournaments": ["charts/tournaments", "tournaments", "experiments", "auto-tourneys"],
            "experiments": ["charts/tournaments", "tournaments", "experiments", "auto-tourneys"],
            "auto-tourneys": ["charts/tournaments", "tournaments", "experiments", "auto-tourneys"],
        })
        # The router asks the same way: an address that has moved on is
        # followed first, and where the lane has the page at none of those,
        # an address the page had in between two stays at one on the way is.
        # Until 2026-12-20 only the address the moves end at was asked, and
        # that was /tournaments/, which the page has moved on from since.
        walk = WORKER[WORKER.index("  if (Object.hasOwn(MOVED, name)) {"):]
        walk = walk[:walk.index("  if (now !== name) return { absent: true };")]
        self.assertIn("      way.push(now);\n", walk)
        self.assertIn("  const back = way.find((address) => Object.hasOwn(BETWEEN, address));\n"
                      "  if (back !== undefined) {\n"
                      "    const away = BETWEEN[back].find((page) => pages.includes(page));\n", walk)
        self.assertLess(walk.index("now = MOVED[now];"), walk.index("Object.hasOwn(BETWEEN, address)"))
        self.assertIn("  const way = [name];\n  if (Object.hasOwn(MOVED, name)) {", WORKER)
        # A bundle from before lanes listed their pages had it at its first
        # address, which is where it was until 2026-12-20.
        self.assertEqual(verify.first_address("charts/tournaments"), "tournaments")
        self.assertIn("tournaments", verify.lane_pages({}))
        self.assertNotIn("auto-tourneys", verify.lane_pages({}))
        self.assertNotIn("experiments", verify.lane_pages({}))

    def test_a_page_that_moved_twice_is_followed_move_by_move(self):
        # Each line of the table is one move, and a page can have made more
        # than one: Civ AI Interpretability was at /interpretability, then at
        # /charts/ai-interpretability, and is at /charts/civ-ai-interpretability
        # since it took that name on 2026-11-24. A lane pinned to a revision
        # from before the name still has it at the second, and there
        # /interpretability forwards to the second, as it did then.
        self.assertEqual(
            verify.moves_from("interpretability"),
            ["charts/ai-interpretability", "charts/civ-ai-interpretability"])
        self.assertEqual(verify.page_at("interpretability"), "charts/civ-ai-interpretability")
        self.assertEqual(verify.page_at("charts/ai-interpretability"), "charts/civ-ai-interpretability")
        named = ["home", "charts/civ-ai-interpretability"]
        before_the_name = ["home", "charts/ai-interpretability"]
        self.assertEqual(verify.forwards_to("interpretability", named), "charts/civ-ai-interpretability")
        self.assertEqual(verify.forwards_to("charts/ai-interpretability", named), "charts/civ-ai-interpretability")
        self.assertEqual(verify.forwards_to("interpretability", before_the_name), "charts/ai-interpretability")
        self.assertIsNone(verify.forwards_to("interpretability", ["home"]))
        # The address a page left last is listed before the one it left
        # first, and a bundle from before lanes listed their pages had each
        # page at its first.
        self.assertEqual(
            verify.left_by("charts/civ-ai-interpretability"),
            ["charts/ai-interpretability", "interpretability"])
        self.assertIn("interpretability", verify.lane_pages({}))
        self.assertNotIn("charts/ai-interpretability", verify.lane_pages({}))
        # No address leads back to itself, so following the moves ends, well
        # inside the count the router allows itself.
        allowed = int(re.search(r"Object\.hasOwn\(MOVED, now\) && moves < (\d+);", WORKER).group(1))
        for old in verify.FORMER:
            went = verify.moves_from(old)
            self.assertEqual(len(went), len(set(went)), old)
            self.assertNotIn(old, went)
            self.assertLess(len(went), allowed)
        # The router walks the same way: to the first address the lane lists.
        self.assertIn("now = MOVED[now];\n      if (pages.includes(now)) return { moved: `${lane}/${now}/` };", WORKER)

    def test_every_left_address_forwards_to_a_page_that_is_there(self):
        addresses = set(ADDRESS.values())
        for old, new in self.router_table().items():
            there = verify.page_at(old)
            self.assertIn(there, addresses, f"/{old} forwards in the end to /{there}, which no page states")
            # A move lands on a page, or on an address the page has left since.
            self.assertTrue(new in addresses or new in verify.FORMER, f"/{old} forwards to /{new}")
            # An address in use is not one a page has left.
            self.assertNotIn(old, addresses, old)
            self.assertNotIn(old, {address.split("/")[0] for address in addresses}, old)

    def test_the_publish_check_knows_every_page_by_its_address(self):
        # And the pages main has retired, which only a pinned revision still
        # has (AI Insights since 2026-12-04): known, so such a lane is checked,
        # and in no page of the tree.
        self.assertEqual(set(verify.PAGES) - verify.RETIRED, set(ADDRESS.values()))
        self.assertLessEqual(verify.RETIRED, set(verify.PAGES))
        self.assertFalse(verify.RETIRED & set(ADDRESS.values()))
        # Each by the bytes that prove the page answering is that page.
        for source, address in ADDRESS.items():
            self.assertIn(verify.PAGES[address], read(source).encode("utf-8"), source)

    def test_publish_puts_every_page_where_it_says(self):
        for source in SOURCES:
            name = source[:-len(".html")]
            # The second word is where the page was before pages stated
            # their addresses; a page written since has only the one it
            # states, folder and all.
            self.assertRegex(
                PUBLISH, rf'\n[a-z]+_at="\$\(address "\${name}_page" [a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)?\)"\n', source)


if __name__ == "__main__":
    unittest.main()
