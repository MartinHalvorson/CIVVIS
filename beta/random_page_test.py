#!/usr/bin/env python3
"""Unreviewed Gen AI Charts: the charts an agent added to the other pages of Charts/
on its own, moved to one page at the end of Charts/ (operator, 2026-11-26:
"please add another chart to the end of charts/ called random ai charts.
please move all the ai generated charts that i havent approved of or we have
discussed to here").

A chart here is the one that stood on its page, with its markup, its rules
and its script, and it reads the same record: the page carries the slot of
each page its charts came from, and the publish fills them with that page's
own script.

    python3 beta/random_page_test.py
"""

from __future__ import annotations

import contextlib
import functools
import html.parser
import http.server
import importlib
import itertools
import json
import math
import pathlib
import random
import re
import shutil
import statistics
import tempfile
import threading
import time
import unittest

import pages_draw_test
import getting_stronger
import race_clock

BETA = pathlib.Path(__file__).resolve().parent
PAGE = (BETA / "random.html").read_text(encoding="utf-8")
PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")

#: The groups, in the order of Charts/: the group's key, the slot its
#: page's record is written into, the script that writes it, the page it
#: came from (file, address under charts/, name), and the charts that moved,
#: by the id each is found by. Those ids are on this page and on no other. A
#: page that left the site when its charts came here has no address (`None`):
#: AI Insights, whose one chart moved here on 2026-12-04 without its title
#: and notes (operator: "move ai inishgt chart into unreviewed gen ai charts.
#: scra the title and notes"), first as it was first under Charts/.
GROUPS = [
    ("insights", "insights-data", "insights_page", "insights.html", None, "AI Insights",
     ["ins-speed"]),
    ("civs", "civ-data", "civs_page", "civs.html", "civ-analytics", "Civ Analytics",
     ["civ-stronger", "civ-carried", "civ-adding", "civ-attacks", "civ-leaders", "civ-beat", "civ-clock", "civ-mods", "civ-fix", "civ-culture", "civ-victories", "civ-marks", "civ-spent", "civ-gap", "civ-statue", "civ-faith", "civ-space", "civ-makeup", "civ-research", "civ-army", "civ-raids", "civ-volume", "civ-ends", "civ-cities", "civ-road", "civ-districts", "civ-screens"]),
    ("research", "research-data", "research_page", "research.html", "win-analytics", "Win Analytics",
     ["res-each", "res-table", "elo-levels"]),
    ("perf", "performance-data", "performance_page", "performance.html", "civvis-performance", "CIVVIS Performance",
     ["perf-rival-turns", "perf-path-steps", "perf-spans-plot", "perf-batches"]),
]


def drawn_below() -> list[str]:
    """What draws the sections under the row of games, victories and days."""
    return re.search(r"const BELOW = \[([\w, ]+)\];", PAGE)[1].split(", ")


def group(key: str) -> str:
    """The markup of one group, its opening tag to the next group's."""
    start = PAGE.index(f'<section class="rnd-group rnd-{key}"')
    later = [PAGE.find('<section class="rnd-group', start + 1), PAGE.find("</main>", start)]
    return PAGE[start:min(i for i in later if i > 0)]


def style() -> str:
    return PAGE[PAGE.index("<style>"):PAGE.index("</style>")]


class ThePage(unittest.TestCase):
    def test_it_is_the_last_page_under_charts_and_ringed(self):
        self.assertIn("<title>Unreviewed Gen AI Charts · CIVVIS.ai</title>", PAGE)
        self.assertIn('<link rel="canonical" href="https://civvis.ai/charts/unreviewed-gen-ai-charts/">', PAGE)
        nav = PAGE[PAGE.index('<nav class="site-nav"'):PAGE.index("</nav>")]
        # The charts: the thought exercises stand under them since 2026-12-25.
        menu = nav[nav.index('<div class="site-menu">'):nav.index('<span class="site-group">')]
        names = re.findall(r'<a class="site-link sub-link" href="([^"]+)"[^>]*>([^<]+)</a>', menu)
        # The last page under Charts/ until 2026-11-28, when Project
        # Chronology was put after it (operator: "add a project chronology
        # to charts/ at the end for now").
        # And General after that on 2026-12-11 ("Add the live charts for
        # these over time a new chart/General"). The last again since
        # 2026-12-20, after Project Chronology
        # (operator: "lets move tournaments under charts/. please
        # reorder: general, elo rankings, tournaments, win analytics, civ
        # analytics, civvis ai interpretability, civvis performance, project
        # chronology, less refined gen ai charts").
        self.assertEqual(names[-2:], [("../project-chronology/", "Project Chronology"), ("./", "Unreviewed Gen AI Charts")])
        self.assertEqual(
            [name for _, name in names],
            ["General", "ELO Rankings", "Tournaments", "Win Analytics", "Civ Analytics", "Civ AI Interpretability",
             "CIVVIS Performance", "Project Chronology", "Unreviewed Gen AI Charts"],
        )
        self.assertIn('<a class="site-link sub-link" href="./" aria-current="page">Unreviewed Gen AI Charts</a>', nav)
        # Charts/ itself opens the folder's first page, as on every page:
        # General since 2026-12-20 (Civ Analytics from 2026-12-10).
        self.assertIn('<a class="site-link" href="../general/" ', nav)

    def test_it_opens_on_one_line(self):
        intro = re.search(r'<p class="intro">\s*(.*?)\s*</p>', PAGE, re.S)[1]
        self.assertEqual(intro, "AI coding tools created these charts from CIVVIS game data. They still need review, so treat the findings as preliminary.")

    def test_the_publish_places_it_last_under_charts_and_fills_its_slots(self):
        self.assertIn('random_page="$source_tree/beta/random.html"', PUBLISH)
        self.assertIn('random_at="$(address "$random_page" charts/unreviewed-gen-ai-charts)"', PUBLISH)
        # Its block follows CIVVIS Performance's, so the lane lists it after
        # the pages its charts came from and `/charts` opens the first of them.
        self.assertLess(PUBLISH.index('pages+=("$performance_at")'), PUBLISH.index('pages+=("$random_at")'))
        loop = re.search(r'for filler in ([a-z_. ]+); do\n    fill "\$filler" "\$out/\$random_at/index.html"', PUBLISH)
        self.assertIsNotNone(loop)
        self.assertEqual(sorted(loop[1].split()), sorted(f"{script}.py" for _, _, script, *_ in GROUPS))


class TheCharts(unittest.TestCase):
    def test_the_widest_self_play_window_is_not_called_every_game(self):
        """It is a sample, one timed hour in about every six, as Win
        Analytics says of the same games; those against the AI are not."""
        for kind, said in (("self_play", "All"), ("ai", "Every game")):
            control = PAGE[PAGE.index(f'id="res-window-{kind}"'):].split("</div>")[0]
            self.assertIn(f'data-window="all" aria-pressed="false">{said}</button>', control)
            self.assertIn('title="', control)
        for level in ("5", "6", "7", "8"):
            self.assertRegex(PAGE, rf'<button type="button" data-level="{level}"[^>]+title="Zero-bonus CIVVIS vs\. Lv {level}')
        self.assertIn("Standard RomanHoliday&#8217;s AI Rework (RHAI) builds", PAGE)
        self.assertIn("const LEVEL_TIPS = {", PAGE)
        self.assertIn("+40% Science/Culture/Faith, +100% Production/Gold, +4 Combat Strength, +50% unit XP, +4 Warriors, +2 Builders, +2 Settlers", PAGE)
        self.assertIn('button.title = "Show the AI rules that add the most " + thing(one) + " and how each affects win rate";', PAGE)

    def test_the_groups_stand_in_the_order_of_charts(self):
        self.assertEqual(re.findall(r'<section class="rnd-group rnd-([a-z]+)"', PAGE), [g[0] for g in GROUPS])

    def test_every_chart_stands_once_in_the_list_by_question(self):
        asked = PAGE[PAGE.index("const ASKED = ["):PAGE.index("].map(([name, ids])")]
        listed = " ".join(re.findall(r'\[".*?", "([^"]+)"\]', asked)).split()
        moved = PAGE[PAGE.index('id="random-moved"'):PAGE.index("</main>")]
        self.assertEqual(sorted(listed), sorted(["ins-speed", *re.findall(r'<section class="res-section" id="([\w-]+)"', moved)]))

    def test_each_group_is_named_for_its_page_and_links_back(self):
        for key, slot, _, _, at, name, _ in GROUPS:
            with self.subTest(group=key):
                markup = group(key)
                self.assertIn(f'data-slot="{slot}"', markup)
                if at is None:
                    # Its page is gone, so the line names it and links nowhere.
                    self.assertIn(f'<h2 class="rnd-from" id="rnd-{key}-from">From {name}</h2>', markup)
                else:
                    self.assertIn(f'<h2 class="rnd-from" id="rnd-{key}-from">From <a href="../{at}/">{name}</a></h2>', markup)
                # Folded away until its record arrives.
                self.assertIn(" hidden>", markup[:markup.index(">") + 1])

    def test_each_group_closes_what_it_opens(self):
        # A chart's markup is pasted in from its page: one closing tag too
        # many there (a row's `</div>` it once stood in) would close the
        # group and the record around it, and the next group would fall out
        # of the page's grid.
        class Tags(html.parser.HTMLParser):
            VOID = {"meta", "link", "br", "img", "input", "hr", "source", "col", "wbr"}

            def __init__(self):
                super().__init__()
                self.open, self.wrong = [], []

            def handle_starttag(self, tag, attrs):
                if tag not in self.VOID:
                    self.open.append(tag)

            def handle_endtag(self, tag):
                if tag in self.VOID:
                    return
                if self.open and self.open[-1] == tag:
                    self.open.pop()
                else:
                    self.wrong.append((tag, self.getpos(), self.open[-1:] or None))

        for key, *_ in GROUPS:
            with self.subTest(group=key):
                markup = group(key)
                tags = Tags()
                tags.feed(markup[:markup.rindex("</section>") + len("</section>")])
                self.assertEqual((tags.wrong, tags.open), ([], []))

    def test_each_moved_chart_is_here_and_not_on_its_page(self):
        for key, _, _, source, at, _, moved in GROUPS:
            if at is None:
                # Its page left the tree with nothing on it.
                self.assertFalse((BETA / source).exists(), source)
                for chart in moved:
                    self.assertIn(f'id="{chart}"', group(key))
                continue
            page = (BETA / source).read_text(encoding="utf-8")
            for chart in moved:
                with self.subTest(chart=chart):
                    self.assertIn(f'id="{chart}"', group(key))
                    self.assertNotIn(f'id="{chart}"', page)

    def test_each_slot_is_the_one_its_pages_script_fills(self):
        # The record is the page's own: a chart reads here what it read there.
        for key, slot, script, *_ in GROUPS:
            with self.subTest(group=key):
                self.assertEqual(PAGE.count(f'<script type="application/json" id="{slot}">null</script>'), 1)
                filler = importlib.import_module(script)
                filled = filler.fill(PAGE, {"marker": key})
                self.assertIsNotNone(filled, f"{script}.fill finds no slot here")
                self.assertIn(f'<script type="application/json" id="{slot}">{{"marker":"{key}"}}</script>', filled)

    def test_each_groups_rules_are_held_to_the_group(self):
        # Two pages may give one class two looks (`.rank-title`, `.res-section`):
        # each group's rules name its group first, so they cannot meet.
        css = style()
        blocks = re.split(r"\n  /\* From ([A-Za-z ]+)\. \*/\n", css)
        named = dict(zip(blocks[1::2], blocks[2::2]))
        self.assertEqual(list(named), [g[5] for g in GROUPS])
        for key, *_, name, _ in GROUPS:
            with self.subTest(group=key):
                body = re.sub(r"/\*.*?\*/", "", named[name], flags=re.S)
                for selectors in re.findall(r"([^{}]+)\{[^{}]*\}", re.sub(r"@media[^{]*\{", "", body)):
                    for selector in selectors.split(","):
                        selector = selector.strip()
                        if not selector or selector.startswith(("from", "to", "@")) or re.fullmatch(r"[\d.]+%", selector):
                            continue
                        self.assertTrue(selector.startswith(f".rnd-{key}"), f"{name}: {selector!r}")

    def test_each_groups_script_reads_its_own_slot(self):
        scripts = re.findall(r"<script>\n(.*?)\n  </script>", PAGE, re.S)
        for key, slot, *_ in GROUPS:
            with self.subTest(group=key):
                self.assertEqual(sum(f'document.getElementById("{slot}")' in s for s in scripts), 1)

    def test_a_group_is_shown_before_its_charts_are_drawn(self):
        # A chart is drawn at the width its card is given; a hidden card has none.
        shower = PAGE.index('document.querySelectorAll(".rnd-group[data-slot]")')
        for key, slot, *_ in GROUPS:
            self.assertLess(shower, PAGE.rindex(f'document.getElementById("{slot}")'))


class TheEarlyGap(unittest.TestCase):
    """The early gap, week by week (2026-12-07): drawn off Civ Analytics' game
    rows, so each publish fills it, and empty the day a mark it reads leaves
    the rows. Every field it reads is one `civs_page` writes."""

    def test_it_reads_only_fields_the_rows_carry(self):
        import civs_page

        script = PAGE[PAGE.index("// ---- The early gap, week by week"):PAGE.index("const gap = () =>")]
        read = re.findall(r'"(\w+)"', script[:script.index(".map(F)")])
        self.assertEqual(read, ["cities50", "rival_cities50", "science100", "invaded", "capped100", "short100"])
        for field in read + ["level", "diplo", "won", "day"]:
            self.assertIn(field, civs_page.FIELDS)

    def test_it_is_drawn_with_the_victories_and_follows_the_same_picks(self):
        self.assertIn("gap", drawn_below())
        self.assertIn('id="civ-gap-figures"', group("civs"))


class TheLeadAtFifty(unittest.TestCase):
    """Won, by our cities against the biggest rival's at turn 50
    (2026-12-08): the early gap against the result, off fields the gap
    already reads, so it has the whole record and costs the rows nothing."""

    def test_the_bands_cover_every_lead_once(self):
        bands = PAGE[PAGE.index("const LEAD_BANDS = "):PAGE.index("const CIVVIS_INK")]
        self.assertIn('[["≥2 behind", -Infinity, -1], ["1 behind", -1, 0], ["Level", 0, 1], ["Ahead", 1, Infinity]]', bands)

    def test_chart_bounds_use_left_side_inequalities(self):
        self.assertIn('const RACE_BANDS = [["Behind", -Infinity, 0], ["Level", 0, 1], ["1–3 ahead", 1, 4], ["≥4 ahead", 4, Infinity]];', PAGE)
        self.assertIn('const FAVOR_BANDS = [["Under 4", 0, 4], ["4–5", 4, 6], ["6–7", 6, 8], ["≥8", 8, Infinity]];', PAGE)

    def test_it_counts_games_holding_both_readings_under_the_picks(self):
        script = PAGE[PAGE.index("const gap = () =>"):PAGE.index("// ---- The Statue of Liberty, week by week")]
        self.assertIn("r[LEVEL] === lv && allowed(r)", script)
        self.assertIn("r[CITIES] >= 0 && r[RIVAL] >= 0", script)
        self.assertIn("r[CITIES] - r[RIVAL] >= lo && r[CITIES] - r[RIVAL] < hi", script)
        self.assertIn('bars("Won, by CIVVIS’s cities against the biggest rival’s at turn 50"', script)
        # The table splits the wins by seat, a seat with ten games or more.
        self.assertIn('["Lead at turn 50", "Games", "Won", ...aims.map(([name]) => name + ", won")]', script)
        self.assertIn(".length >= FEW", script)
        self.assertIn("figures.replaceChildren(table, byLead);", script)


class TheStatue(unittest.TestCase):
    """The Statue of Liberty, week by week (2026-12-07): drawn off Civ
    Analytics' game rows, so each publish fills it, only for games played
    with the Diplomatic victory on. Every field it reads is one `civs_page`
    writes."""

    def test_it_reads_only_fields_the_rows_carry(self):
        import civs_page

        script = PAGE[PAGE.index("// ---- The Statue of Liberty, week by week"):PAGE.index("const statue = () =>")]
        read = re.findall(r'"(\w+)"', script[:script.index(".map(F)")])
        self.assertEqual(read, ["statue_offered", "statue_started", "statue_built", "dvp_short",
                                "dvp150", "rival_dvp150", "favor150"])
        for field in read + ["level", "diplo", "won", "day"]:
            self.assertIn(field, civs_page.FIELDS)

    def test_it_counts_only_diplomatic_games_and_is_drawn_with_the_gap(self):
        script = PAGE[PAGE.index("const statue = () =>"):PAGE.index("const BOXES = [")]
        self.assertIn("r[DIPLO] === 1", script)
        self.assertIn("statue", drawn_below())
        self.assertIn('id="civ-statue-figures"', group("civs"))



class TheNotes(unittest.TestCase):
    def test_a_long_note_is_a_term_a_paragraph(self):
        # Until 2026-12-24 seven notes were one block of 180 to 240 words.
        for inner in re.findall(r'<details class="fine">(.*?)</details>', PAGE, flags=re.S):
            told = [(text, len(re.sub(r"<[^>]+>", " ", text).split()))
                    for text in re.findall(r"<p\b[^>]*>(.*?)</p>", inner, flags=re.S)]
            for text, words in told:
                self.assertLessEqual(words, 140, text.strip()[:80])
            if sum(words for _, words in told) > 140:
                for text, _ in told:
                    self.assertTrue(text.strip().startswith("<b>"), text.strip()[:80])
            # The longest had 317 words; what a legend or a table says itself
            # is not said again.
            self.assertLessEqual(sum(words for _, words in told), 280, inner.strip()[:200])

    def test_a_thin_week_is_said_to_join_the_one_before_on_a_line_only(self):
        # The lines draw a week of under ten games with the week before it.
        # The tables under them list every week, so a note that says it is
        # "counted with" the week before is wrong of the figures below it.
        self.assertNotIn("counted with the week before", PAGE)
        self.assertGreaterEqual(PAGE.count("joins the week before it"), 9)


class TheReligiousRace(unittest.TestCase):
    """The religious race, week by week (2026-12-07): drawn off Civ
    Analytics' game rows, so each publish fills it, only for games aimed at
    a Religious victory, under the Diplomatic pick. Every field it reads is
    one `civs_page` writes."""

    def test_it_reads_only_fields_the_rows_carry(self):
        import civs_page

        script = PAGE[PAGE.index("// ---- The religious race, week by week"):PAGE.index("const faith = () =>")]
        read = re.findall(r'"(\w+)"', script[:script.index(".map(F)")])
        self.assertEqual(read, ["faith50", "faith100", "follow100", "follow150", "rel_progress",
                                "mahabodhi_offered", "mahabodhi_built"])
        for field in read + ["level", "diplo", "won", "day", "victory"]:
            self.assertIn(field, civs_page.FIELDS)
        # The fourth target is the Religious one.
        self.assertEqual(civs_page.TARGETS.index("religious") + 1, 4)
        self.assertIn("const RELIGIOUS = 4;", script)

    def test_it_counts_only_religious_games_and_is_drawn_with_the_statue(self):
        script = PAGE[PAGE.index("const faith = () =>"):PAGE.index("const BOXES = [")]
        self.assertIn("r[VICTORY] === RELIGIOUS", script)
        self.assertIn("rows = rows.filter(allowed);", script)
        self.assertIn("faith", drawn_below())
        self.assertIn('id="civ-faith-figures"', group("civs"))

class TheFounding(unittest.TestCase):
    """When our religion was founded (2026-12-08): the religious race's
    first panels, off the row's `religion` turn, which every game's log
    holds, so it has history."""

    def test_it_reads_the_founding_turn_the_rows_carry(self):
        import civs_page

        self.assertIn('const RELIGION_TURN = F("religion");', PAGE)
        self.assertIn("religion", civs_page.FIELDS)
        self.assertIn("const FOUNDED_BY = 35;", PAGE)

    def test_the_share_and_the_bands_count_what_they_say(self):
        script = PAGE[PAGE.index("const faith = () =>"):PAGE.index("// ---- The space race, week by week")]
        # A religion by turn 35 counts every game of the week; 0 is none.
        self.assertIn("rs.filter((r) => r[RELIGION_TURN] > 0 && r[RELIGION_TURN] <= FOUNDED_BY).length / rs.length", script)
        # The bands cover every game once: none (0), then by turn.
        bands = PAGE[PAGE.index("const FOUNDING_BANDS = "):PAGE.index("const faith = () =>")]
        self.assertIn('["By 25", 1, 26], ["26–30", 26, 31], ["31–35", 31, 36], ["36 or later", 36, Infinity], ["None", 0, 1]', bands)
        self.assertIn("rows.filter((r) => r[RELIGION_TURN] >= lo && r[RELIGION_TURN] < hi)", script)
        for head in ("Religion by t35", "Founded, median turn"):
            self.assertIn('"' + head + '"', script)


class TheSpaceRace(unittest.TestCase):
    """The space race, week by week (2026-12-08): drawn off Civ Analytics'
    game rows, so each publish fills it, only for games aimed at a Science
    victory, under the Diplomatic pick. Every field it reads is one
    `civs_page` writes."""

    def test_it_reads_only_fields_the_rows_carry(self):
        import civs_page

        script = PAGE[PAGE.index("// ---- The space race, week by week"):PAGE.index("const space = () =>")]
        read = re.findall(r'"(\w+)"', script[:script.index(".map(F)")])
        self.assertEqual(read, ["spaceport", "launches", "space_lost"])
        for field in read + ["level", "diplo", "won", "day", "victory"]:
            self.assertIn(field, civs_page.FIELDS)
        # The first target is the Science one.
        self.assertEqual(civs_page.TARGETS.index("science") + 1, 1)
        self.assertIn("const SPACE_LANE = 1;", script)

    def test_it_counts_only_science_games_and_is_drawn_with_the_others(self):
        script = PAGE[PAGE.index("const space = () =>"):PAGE.index("// ---- Live screens, gene by gene")]
        self.assertIn("r[VICTORY] === SPACE_LANE", script)
        self.assertIn("rows = rows.filter(allowed);", script)
        self.assertIn("space", drawn_below())
        self.assertIn('id="civ-space-figures"', group("civs"))


class TheLastLeg(unittest.TestCase):
    """The space race's last leg (2026-12-08): our Exoplanet launch against
    a rival's Science victory, and how fast each Expedition flew. The launch
    turn has history; Offworld Mission and the flights fill from the games
    after the ladder began reading them."""

    def test_it_reads_the_launch_offworld_mission_and_both_flights(self):
        import civs_page

        script = PAGE[PAGE.index("// ⭐ The last leg"):PAGE.index("const space = () =>")]
        read = re.findall(r'"(\w+)"', script[:script.index(".map(F)")])
        self.assertEqual(read, ["exoplanet", "offworld", "flight", "rival_flight"])
        for field in read:
            self.assertIn(field, civs_page.FIELDS)

    def test_a_record_without_the_fields_reads_no_game_and_a_flight_needs_one(self):
        script = PAGE[PAGE.index("const space = () =>"):PAGE.index("// ---- What CIVVIS's science is made of")]
        self.assertIn("const reads = (field) => (field < 0 ? [] : rs.filter((r) => r[field] >= 0));", script)
        # Only a flight that began is a speed; 0 is a game that never flew.
        self.assertIn("reads(FLIGHT).filter((r) => r[FLIGHT] > 0)", script)
        self.assertIn("reads(RIVAL_FLIGHT).filter((r) => r[RIVAL_FLIGHT] > 0)", script)
        self.assertIn('"launchedAt"], ["A rival’s Science victory, the median turn", RIVAL_INK, "lostAt"]', script)
        # Launches come after turn 150, so its scale starts there.
        self.assertIn('250, [150, 200, 250], (v) => "turn " + Math.round(v), "", 150),', script)
        for head in ("Exoplanet launch", "Offworld Mission", "CIVVIS’s flight", "Rivals’ flight"):
            self.assertIn('"' + head + '"', script)


class TheSpacePeople(unittest.TestCase):
    """The space race's Great People (2026-12-09): of Goddard, von Braun,
    Korolev, Kwolek and Sagan, the share of those offered that we took, and
    our points for the class when one came on offer. Filled from the games
    after the ladder began reading them."""

    def test_it_reads_only_fields_the_rows_carry(self):
        import civs_page

        script = PAGE[PAGE.index("// ⭐ The space race's Great People"):PAGE.index("const space = () =>")]
        read = re.findall(r'"(\w+)"', script[:script.index(".map(F)")])
        self.assertEqual(read, ["space_offered", "space_ours", "space_share"])
        for field in read:
            self.assertIn(field, civs_page.FIELDS)

    def test_taken_counts_people_not_games_and_both_panels_wait_for_a_reading(self):
        script = PAGE[PAGE.index("const space = () =>"):PAGE.index("// ---- What CIVVIS's science is made of")]
        # Each game weighs by the space people it offered.
        self.assertIn("const offeredCount = offeredPeople.reduce((a, r) => a + r[SPACE_OFFERED], 0);", script)
        self.assertIn("reads(SPACE_SHARE)", script)
        self.assertIn('...(weeks.some((w) => w.peopleOurs) ? [panel("The space race’s Great People CIVVIS took"', script)
        self.assertIn('...(weeks.some((w) => w.peopleBank) ? [panel("CIVVIS’s points when one of them came on offer"', script)
        for head in ("Space people taken", "CIVVIS’s points when offered"):
            self.assertIn('"' + head + '"', script)


class TheScienceMakeup(unittest.TestCase):
    """What CIVVIS's science is made of, week by week (2026-12-08): the Science
    games' turn-100 mark off Civ Analytics' rows, so each publish fills it.
    Every field it reads is one `civs_page` writes."""

    def test_it_reads_only_fields_the_rows_carry(self):
        import civs_page

        script = PAGE[PAGE.index("// ---- What CIVVIS's science is made of"):PAGE.index("const makeup = () =>")]
        read = re.findall(r'"(\w+)"', script[:script.index(".map(F)")])
        self.assertEqual(read, ["cities100", "campuses100", "population100"])
        for field in read + ["science_ours100", "level", "diplo", "day", "victory"]:
            self.assertIn(field, civs_page.FIELDS)

    def test_it_counts_only_science_games_and_is_drawn_with_the_others(self):
        script = PAGE[PAGE.index("const makeup = () =>"):PAGE.index("// ---- Live screens, gene by gene")]
        self.assertIn("r[VICTORY] === SPACE_LANE", script)
        # Citizens per city divide by cities the row holds.
        self.assertIn("r[POPULATION100] / r[CITIES100]", script)
        self.assertIn("held = rs.filter((r) => r[CITIES100] > 0)", script)
        self.assertIn("makeup", drawn_below())
        self.assertIn('id="civ-makeup-figures"', group("civs"))


class TheResearchRace(unittest.TestCase):
    """The research race, week by week (2026-12-09): our technologies and the
    best met rival's at turns 100 and 150 off Civ Analytics' rows, so each
    publish fills it. Every field it reads is one `civs_page` writes."""

    def test_it_reads_only_fields_the_rows_carry(self):
        import civs_page

        script = PAGE[PAGE.index("// ---- The research race"):PAGE.index("const research = () =>")]
        read = re.findall(r'"(\w+)"', script[script.index("const [TECHS100"):script.index(".map(F)")])
        self.assertEqual(read, ["techs100", "rival_techs100", "techs150", "rival_techs150", "boosted100", "inspired100"])
        for field in read + ["level", "diplo", "day", "victory", "won"]:
            self.assertIn(field, civs_page.FIELDS)

    def test_it_counts_science_games_with_a_reading_and_is_drawn_with_the_others(self):
        script = PAGE[PAGE.index("const research = () =>"):PAGE.index("// ---- Our army against the strongest rival's")]
        self.assertIn("r[VICTORY] === SPACE_LANE && r[TECHS100] >= 0 && r[RIVAL_TECHS100] > 0", script)
        self.assertIn("r[TECHS150] >= 0 && r[RIVAL_TECHS150] > 0", script)
        # Eurekas and Inspirations (2026-12-09): a week's median over the
        # games that read them, in a panel and two columns of the table.
        self.assertIn("middle(rs.filter((r) => r[BOOSTED100] >= 0).map((r) => r[BOOSTED100]))", script)
        self.assertIn('panel("Eurekas and Inspirations by turn 100", weeks,', script)
        self.assertIn('"Eurekas by t100", "Inspirations by t100"]', script)
        self.assertIn("research", drawn_below())
        self.assertIn('id="civ-research-figures"', group("civs"))


class TheArmy(unittest.TestCase):
    """Our army against the strongest rival's, week by week (2026-12-08): the
    turn-50 and turn-100 military marks and the turn 50-99 invasions off Civ
    Analytics' rows, so each publish fills it. Every field it reads is one
    `civs_page` writes."""

    def test_it_reads_only_fields_the_rows_carry(self):
        import civs_page

        script = PAGE[PAGE.index("// ---- Our army against the strongest rival's"):PAGE.index("const army = () =>")]
        read = re.findall(r'"(\w+)"', script[:script.index(".map(F)")])
        self.assertEqual(read, ["army50", "army100", "settler_army"])
        for field in read + ["invaded", "won", "level", "diplo", "day", "cities50"]:
            self.assertIn(field, civs_page.FIELDS)

    def test_invaded_counts_only_games_no_one_had_invaded_by_turn_50(self):
        script = PAGE[PAGE.index("const invadedMid = (rs) =>"):PAGE.index("const bars = (")]
        # 0 is never invaded; -1 (no log says) is left out.
        self.assertIn("r[INVADED] === 0 || r[INVADED] >= 50", script)
        self.assertIn("r[INVADED] >= 50 && r[INVADED] < 100", script)

    def test_the_settlers_dropped_for_a_soldier_count_each_game_once(self):
        """The Settlers the capital dropped for a soldier (2026-12-08): a
        game counts once its opening is on record (-1 is none), in one band."""
        bands = PAGE[PAGE.index("const SETTLER_BANDS = "):PAGE.index("const settlerDropped = ")]
        self.assertIn('[["None", 0, 1], ["One", 1, 2], ["Two or more", 2, Infinity]]', bands)
        script = PAGE[PAGE.index("const settlerDropped = "):PAGE.index("// ---- Where the games go")]
        self.assertIn("rs.filter((r) => r[SETTLER_ARMY] >= 0)", script)
        self.assertIn("read.filter((r) => r[SETTLER_ARMY] > 0).length / read.length", script)
        self.assertIn("opened.filter((r) => r[SETTLER_ARMY] >= lo && r[SETTLER_ARMY] < hi)", script)
        for name in ("Settlers the capital dropped for a soldier", "Won, by the Settlers the capital dropped for a soldier"):
            self.assertIn('"' + name + '"', script)

    def test_it_is_drawn_with_the_others(self):
        self.assertIn("army", drawn_below())
        self.assertIn('id="civ-army-figures"', group("civs"))


class TheRaids(unittest.TestCase):
    """Scouting and raids, week by week (2026-12-09): how much of our rivals
    we had found (`civ6_ladder.reach_marks`) and the wars we opened, our
    pillages, the army edge left unused and the unescorted civilians that
    passed our soldiers (`civ6_ladder.raid_marks`), off Civ Analytics' rows.
    Every field it reads is one `civs_page` writes."""

    SCRIPT = PAGE[PAGE.index("// ---- Scouting and raids:"):PAGE.index("// ---- Where the games go")]

    def test_it_reads_only_fields_the_rows_carry(self):
        import civs_page

        read = re.findall(r'"(\w+)"\]?\.map\(F\)|"(\w+)"(?=[,\]])', self.SCRIPT[:self.SCRIPT.index("const SEEN_BANDS")])
        names = [a or b for a, b in read]
        self.assertEqual(names, ["met50", "seen100", "public100", "raid_wars", "raid_pillages", "edge_turns", "soft_seen"])
        for field in names + ["won", "level", "diplo", "day"]:
            self.assertIn(field, civs_page.FIELDS)
        # In the order the rows carry them.
        self.assertEqual([field for field in civs_page.FIELDS if field in names], names)

    def test_cities_seen_is_a_share_of_what_the_met_rivals_hold(self):
        script = self.SCRIPT[self.SCRIPT.index("const citiesSeen = (rs) =>"):self.SCRIPT.index("const raids = () =>")]
        # A game whose total could not be read (-1) or that had met no one
        # (0) is left out, and a count past the total is held to it.
        self.assertIn("rs.filter((r) => r[SEEN100] >= 0 && r[PUBLIC100] > 0)", script)
        self.assertIn("Math.min(r[SEEN100], r[PUBLIC100])", script)
        self.assertIn('[["Under 25%", 0, 25], ["25–49%", 25, 50], ["50–74%", 50, 75], ["75% or more", 75, Infinity]]', self.SCRIPT)

    def test_a_raid_reading_counts_only_the_games_that_hold_it(self):
        # -1 is a game from before the reading: not a game that struck no one.
        self.assertIn("field < 0 ? [] : rs.filter((r) => r[field] >= 0)", self.SCRIPT)
        self.assertIn("read.filter((r) => r[field] > 0).length / read.length", self.SCRIPT)
        for name in ("Rivals CIVVIS had met by turn 50", "Their cities CIVVIS had seen by turn 100",
                     "Won, by their cities CIVVIS had seen at turn 100", "Games in which CIVVIS struck a rival",
                     "Turns an army edge over a neighbour went unused",
                     "Unescorted Settlers and Builders that passed CIVVIS soldiers"):
            self.assertIn('"' + name + '"', self.SCRIPT)

    def test_it_is_drawn_with_the_others(self):
        self.assertIn("raids", drawn_below())
        self.assertIn('id="civ-raids-figures"', group("civs"))


class TheVolume(unittest.TestCase):
    """Where the games go, week by week (2026-12-08): each week's games at the
    level by the victory the seat aimed for, a panel a seat on one scale, off
    Civ Analytics' rows, so each publish fills it."""

    def test_it_reads_only_fields_the_rows_carry(self):
        import civs_page

        for field in ["victory", "won", "level", "diplo", "day"]:
            self.assertIn(field, civs_page.FIELDS)

    def test_a_seat_a_panel_on_one_scale_and_drawn_with_the_others(self):
        script = PAGE[PAGE.index("const volume = () =>"):PAGE.index("// ---- How the games end")]
        self.assertIn("played().filter((r) => r[LEVEL] === lv && r[VICTORY] > 0)", script)
        # Games a day over the week's days on record, so the newest week,
        # still being played, reads like the others.
        self.assertIn("const days = Math.min(monday + 6, first + newest) - Math.max(monday, first) + 1;", script)
        self.assertIn("week[name] = [mine.length / days, rs.length];", script)
        # Only the seats dealt a game in the last two weeks get a panel.
        self.assertIn("r[VICTORY] === lane && r[DAY] > newest - 14", script)
        # One top for every panel, so the seats compare.
        self.assertIn("const top = ceiling(Math.max(0, ...weeks.flatMap(", script)
        self.assertIn("volume", drawn_below())
        self.assertIn('id="civ-volume-figures"', group("civs"))


class TheEndings(unittest.TestCase):
    """How the games end, week by week (2026-12-08): the Science and
    Religious seats' wins by route and their games a rival's Science victory
    ended, off Civ Analytics' rows, so each publish fills it. Every field it
    reads is one `civs_page` writes."""

    def test_it_reads_only_fields_the_rows_carry(self):
        import civs_page

        self.assertIn('const ENDED = F("ended");', PAGE)
        for field in ["ended", "won", "victory", "level", "diplo", "day"]:
            self.assertIn(field, civs_page.FIELDS)
        # The page names the ending by `targets`, which `ENDINGS` follows.
        self.assertEqual(len(civs_page.ENDINGS), len(civs_page.TARGET_NAMES))

    def test_a_win_is_split_by_its_victory_and_a_loss_by_the_rivals(self):
        script = PAGE[PAGE.index("const ends = () =>"):PAGE.index("// ---- Live screens, gene by gene")]
        self.assertIn("own: share(rs, (r) => r[WON] && r[ENDED] === seat)", script)
        self.assertIn("diplomatic: share(rs, (r) => r[WON] && r[ENDED] === DIP)", script)
        # Every rival victory has its own column, a Diplomatic one too: it was
        # counted under "Lost otherwise", which the note keeps for games that
        # name no victory (2026-12-24).
        self.assertIn('names.map((name, i) => ["lost" + (i + 1), share(rs, (r) => !r[WON] && r[ENDED] === i + 1)])', script)
        self.assertIn("otherwise: share(rs, (r) => !r[WON] && !(r[ENDED] > 0)),", script)
        self.assertIn('...names.map((name) => "Lost to " + name), "Lost otherwise"', script)

    def test_the_seats_drawn_come_off_the_games(self):
        # Domination, drawn by name, was two empty panels at Deity while
        # Culture's games had none (2026-12-24).
        script = PAGE[PAGE.index("const ends = () =>"):PAGE.index("// ---- How many cities win")]
        for name in ("Science", "Culture", "Religious", "Domination", "Score"):
            self.assertNotIn('"' + name + '"', script)
        self.assertIn('dealt(seat) >= FEW && points(weeks, "own", true).filter((p) => p.fig[1] >= FEW).length > 1', script)
        self.assertIn("steady.length ? steady.slice(0, 3) : every.slice(0, 1)", script)
        self.assertIn("ends", drawn_below())
        self.assertIn('id="civ-ends-figures"', group("civs"))


class TheCities(unittest.TestCase):
    """How many cities win (2026-12-08): the Science and Religious seats'
    win rate by our cities at turn 100 and each week's share holding nine or
    more, off Civ Analytics' rows, so each publish fills it. Every field it
    reads is one `civs_page` writes."""

    def test_it_reads_only_fields_the_rows_carry(self):
        import civs_page

        for field in ["cities100", "won", "victory", "level", "diplo", "day"]:
            self.assertIn(field, civs_page.FIELDS)
        self.assertIn('const [CITIES100, CAMPUSES100, POPULATION100] = ["cities100", "campuses100", "population100"].map(F);', PAGE)

    def test_bands_cover_every_count_and_the_share_is_nine_or_more(self):
        script = PAGE[PAGE.index("const CITY_BANDS = ["):PAGE.index("// ---- Live screens, gene by gene")]
        # The other charts hold games "at the same number of cities" by these.
        self.assertIn('const CITY_BANDS = [["Under 6", 0, 6], ["6–7", 6, 8], ["8–9", 8, 10], ["10 or more", 10, Infinity]];', script)
        self.assertIn('const WIN_BANDS = [["Under 5", 0, 5], ["5–6", 5, 7], ["7–8", 7, 9], ["9 or more", 9, Infinity]];', script)
        # Nine is the lever of Civ Analytics' first panel.
        self.assertIn("const ENOUGH = 9,", script)
        self.assertIn('name: "Nine cities by turn 100", adds: "cities", them: true, at: CITIES100, has: (n) => n > 8 }', (BETA / "civs.html").read_text(encoding="utf-8"))
        self.assertIn("r[CITIES100] >= lo && r[CITIES100] < hi", script)
        self.assertIn("(r) => r[CITIES100] >= ENOUGH", script)
        # A game with no turn-100 mark (-1) is in no band and no share.
        self.assertIn("&& r[CITIES100] >= 0)", script)
        self.assertIn("cities", drawn_below())
        self.assertIn('id="civ-cities-figures"', group("civs"))


class TheLiveScreens(unittest.TestCase):
    """Live screens, gene by gene (2026-12-07): each screened gene's two arms
    off Civ Analytics' game rows, so each publish fills it. Every field it
    reads is one `civs_page` writes."""

    def test_it_reads_only_fields_the_rows_carry(self):
        import civs_page

        script = PAGE[PAGE.index("// ---- Live screens, gene by gene"):PAGE.index("const screens = () =>")]
        read = re.findall(r'"(\w+)"', script[:script.index(".map(F)")])
        self.assertEqual(read, ["screen", "arm", "science_ours100"])
        for field in read + ["level", "diplo", "won", "day", "cities50", "science100"]:
            self.assertIn(field, civs_page.FIELDS)

    def test_it_counts_only_dealt_games_and_is_drawn_with_the_others(self):
        script = PAGE[PAGE.index("const screens = () =>"):PAGE.index("const BOXES = [")]
        self.assertIn("r[SCREEN] > 0 && r[ARM] >= 0", script)
        self.assertIn("names[place - 1]", script)
        # A block the host dealt unnamed (`civs_page.dealt_blocks`) is read
        # as a screen after the named ones, a copy of each game it dealt
        # standing in its arm, and is never judged as a seat's gene.
        self.assertIn("const names = [...from.screens, ...blocks.map((b) => b.name)];", script)
        self.assertIn("for (const [on, places] of [[1, block.on], [0, block.off]])", script)
        self.assertIn("dealt[SCREEN] = from.screens.length + 1 + b;", script)
        self.assertIn("dealt[ARM] = on;", script)
        self.assertIn("const named = place <= from.screens.length && SEAT_GENES.find(", script)
        self.assertIn("rows = rows.filter((r) => r[LEVEL] === lv);", script)
        # Science at turn 100 is our own a turn, and the differences are taken
        # lane by lane, the victory each game aimed for.
        self.assertIn("r[OURS]", script)
        # A lane is a victory aimed for under one set of victories on.
        self.assertIn('const lane = r[VICTORY] + "/" + r[DIPLO] + "/" + r[RULES];', script)
        self.assertIn("lanes.get(lane)[r[ARM]]", script)
        # A share's spread never collapses to nothing on a lane nobody won.
        self.assertIn("laned(set, (r) => 100 * r[WON], true)", script)
        self.assertIn("(xs.length + 2)", script)
        # Invaded before turn 100, not the early gap's turn 50: over half the
        # Deity first invasions before turn 100 come in turns 50 to 99.
        self.assertIn("r[INVADED] > 0 && r[INVADED] < 100", script)
        self.assertIn('{ name: "Invaded before turn 100", key: "invaded", unit: " points", good: -1,', script)
        # The verdict reads the lane-by-lane intervals and the stop rule.
        self.assertIn("const WORTH = 8;", script)
        self.assertIn('if (won.hi < WORTH) return "can stop: adds under " + WORTH + " points";', script)
        self.assertIn('name.append(el("span", "civ-verdict", said), el("span", "civ-verdict", g.seats));', script)
        # A gene named for a seat is judged on that seat's games alone.
        self.assertIn('const said = g.seat ? "aiming for " + aimOf(g.seat.label) + ": " + verdict(g.seat) : verdict(g);', script)
        self.assertIn('["religion-seat-", "Religious"]', PAGE)
        self.assertIn("rs.filter((r) => r[VICTORY] === ownAt)", script)
        # Which seats a screen's games aimed for, the most first.
        self.assertIn("aims.set(r[VICTORY], (aims.get(r[VICTORY]) || 0) + 1)", script)
        self.assertIn(".sort((a, b) => b[1] - a[1])", script)
        self.assertIn("rows = rows.filter(allowed);", script)
        self.assertIn("screens", drawn_below())
        self.assertIn('id="civ-screens-figures"', group("civs"))


class TheLevelsBeside(unittest.TestCase):
    def test_each_table_has_its_real_and_simulated_games_side_by_side(self):
        levels = PAGE[PAGE.index('id="elo-levels-table"'):PAGE.index("</thead>", PAGE.index('id="elo-levels-table"'))]
        self.assertEqual(re.findall(r'class="is-group">([^<]+)</th>', levels), ["Every victory allowed", "Diplomatic victory off"])
        self.assertEqual(re.findall(r'<th scope="col"[^>]*>(\w+)</th>', levels), ["Level", "Strategy", "Real", "Simulated", "Real", "Simulated"])
        # Folded under the chart that says what it comes to.
        section = PAGE[PAGE.index('id="elo-levels"'):PAGE.index('id="elo-levels-note"')]
        self.assertLess(section.index('id="elo-levels-says"'), section.index('id="elo-levels-charts"'))
        self.assertLess(section.index("<summary>How it is counted</summary>"), section.index('id="elo-levels-table"'))

    def test_no_rating_is_read(self):
        # Two scales are not one: the simulator's levels stood at the newest
        # fit and the real ones at the fits of the days their games were played.
        self.assertNotIn("elo-data", PAGE)


def wilson(wins: int, games: int) -> tuple[float, float]:
    """The 95% range of a share, in percent, as the page works it out."""
    p, z = wins / games, 1.96
    d = 1 + z * z / games
    centre = p + z * z / (2 * games)
    half = z * math.sqrt(p * (1 - p) / games + z * z / (4 * games * games))
    return 100 * (centre - half) / d, 100 * (centre + half) / d


#: Every panel as it is drawn: its name, the height of its axis figures on
#: the screen, its scale, and each bar and point in the scale's own percent.
PANELS = """(() => [...document.querySelectorAll('#civ-gap-grid .civ-gap-panel')].map((panel) => {
  const texts = (cls) => [...panel.querySelectorAll('text.' + cls)];
  const said = (n) => n.textContent, ticks = texts('tick');
  const lines = [...panel.querySelectorAll('line.grid')].map((n) => +n.getAttribute('y1'));
  const zero = Math.max(...lines), top = Math.min(...lines);
  const at = (y) => (zero - y) / (zero - top);
  const span = (n) => [at(+n.getAttribute('y2')), at(+n.getAttribute('y1'))].sort((a, b) => a - b);
  return {
    name: panel.querySelector('.civ-gap-name').textContent,
    tall: ticks.length ? parseFloat(getComputedStyle(ticks[0]).fontSize) * panel.querySelector('svg').getBoundingClientRect().width / 320 : null,
    title: parseFloat(getComputedStyle(panel.querySelector('.civ-gap-name')).fontSize),
    ticks: ticks.map(said), values: texts('bar-value').map(said),
    bars: [...panel.querySelectorAll('.bar-range')].map(span),
    ranges: [...panel.querySelectorAll('line.range')].map(span),
    dots: panel.querySelectorAll('circle.dot').length,
    moved: [...panel.querySelectorAll('.civ-gap-key b')].map((n) => [n.textContent, n.className]),
    thin: panel.querySelector('.civ-gap-thin') ? panel.querySelector('.civ-gap-thin').textContent : null };
}))()"""


class InChrome(unittest.TestCase):
    """The page with one record of games in it, open in a browser."""

    @classmethod
    def record(cls) -> dict:
        raise NotImplementedError

    @classmethod
    def setUpClass(cls):
        cls.stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-unreviewed-"))
        cls.chrome = None
        record = cls.record()
        import civs_page
        filled = civs_page.fill(PAGE, record)
        page = cls.stage / "index.html"
        page.write_text(filled, encoding="utf-8")
        cls.address = page.as_uri()
        with contextlib.suppress(unittest.SkipTest):  # without a Chrome each test says so itself
            cls.dev = pages_draw_test.browser(cls)
            cls.dev.call("Emulation.setDeviceMetricsOverride", {"width": 1440, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
            cls.chrome = True

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.stage, ignore_errors=True)


class VictoriesRead(InChrome):
    """The victories of a record, as the page says them and draws them."""

    #: The answer, each victory's row (its words, and where its bar ends and
    #: its par stands on the track), and the lines of both panels of wins.
    READ = """(() => ({
      says: document.getElementById("civ-victories-says").textContent,
      rows: [...document.querySelectorAll("#civ-victories .civ-row")].map((row) => {
        const track = row.querySelector(".civ-row-track").getBoundingClientRect(), par = row.querySelector(".civ-row-par").getBoundingClientRect();
        return [row.querySelector(".civ-row-name").textContent, row.querySelector(".civ-row-value").textContent,
          (row.querySelector(".civ-row-fill").getBoundingClientRect().right - track.left) / track.width, ((par.left + par.right) / 2 - track.left) / track.width]; }),
      lines: Object.fromEntries([...document.querySelectorAll("#civ-gap-grid .civ-gap-panel, #civ-space-grid .civ-gap-panel")].map((panel) =>
        [panel.querySelector(".civ-gap-name").textContent, [...panel.querySelectorAll(".civ-gap-key > span")].map((line) => line.textContent)])),
      page: [document.documentElement.scrollWidth, document.documentElement.clientWidth] }))()"""

    def read(self, width: int = 1440, diplo: str = "any") -> dict:
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
        self.dev.call("Page.navigate", {"url": self.address})
        ready = "document.readyState === 'complete' && !document.querySelector('html.drawing') && location.href === %s && !!document.querySelector('.civ-row')" % json.dumps(self.address)
        deadline = time.time() + 20
        while time.time() < deadline:
            try:
                if self.dev.evaluate(ready):
                    self.dev.evaluate(f"document.querySelector('#rnd-civ-f-diplo [data-value={diplo}]').click()")
                    return self.dev.evaluate(self.READ)
            except Exception:  # noqa: BLE001 - the page may be between two documents
                pass
            time.sleep(0.1)
        self.fail(f"the page never drew its victories ({self.dev.console[-5:]})")


class LikeWithLike(VictoriesRead):
    """Win rates read against the games of their own weeks and settings."""

    #: From Monday 2026-11-02, (week, Diplomatic victory, victory aimed for,
    #: games, won); the aims are places in `targets`, 0 for none.
    #: Of the Science seat's fifty games, a rival won thirty with a Science
    #: victory; of its nine wins three are Science ones and six Diplomatic.
    PLAYED = [(0, 1, 6, 30, 0), (0, 1, 1, 10, 0),
              (1, 1, 4, 40, 24), (1, 1, 2, 40, 4), (1, 1, 1, 20, 7), (1, 0, 1, 20, 2), (2, 0, 0, 20, 12)]

    @classmethod
    def record(cls) -> dict:
        rows = []
        for week, diplo, aim, games, won in cls.PLAYED:
            for i in range(games):
                science = i < won and (i == 0 or diplo == 0)   # won by Science: one with the Diplomatic victory on, two with it off
                lost = 185 if i >= won and i % 4 else 0
                rows.append([8, diplo, int(i < won), 7 * week + i % 7, aim, 150 if i % 2 == 0 else 0, 0, lost,
                             170 if science else 0, 1 if science or lost else 3 if i < won else 0])
        return {"games": {"fields": ["level", "diplo", "won", "day", "victory", "spaceport", "launches", "space_lost", "exoplanet", "ended"],
                          "first": "2026-11-02", "names": [], "screens": [], "rows": rows, "finished": {"8": len(rows)},
                          "level": 8, "targets": ["Science", "Culture", "Diplomatic", "Religious", "Domination", "Score"]},
                "self_play": None}

    def test_what_self_play_says_is_set_against_the_game_itself(self):
        def drawn(carried, width=1280):
            page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-carried-")) / "index.html"
            self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
            text = json.dumps({**self.record(), "carried": carried})
            page.write_text(re.sub(r'(<script type="application/json" id="civ-data">).*?(</script>)', lambda m: m[1] + text + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
            dev = pages_draw_test.browser(self)
            pages_draw_test.opened(dev, page.as_uri(), width)
            return dev.evaluate("""(() => { const at = (n) => { const r = n.getBoundingClientRect(); return (r.left + r.right) / 2; }; return {
              shown: !document.getElementById("civ-carried").hidden, says: document.getElementById("civ-carried-says").textContent,
              marks: [...document.querySelectorAll("#civ-carried .car-axis span")].map((n) => [n.textContent, at(n)]),
              rows: [...document.querySelectorAll("#civ-carried .car-row:not(.is-head)")].map((row) => ({
                name: row.querySelector(".scr-name").firstChild.textContent, value: row.querySelector(".car-value").textContent, tip: row.querySelector(".scr-track").getAttribute("aria-label"),
                look: row.className, dot: row.querySelector("em") && at(row.querySelector("em")), lines: [...row.querySelectorAll("i")].map(at),
                bar: [...row.querySelectorAll("u")].flatMap((n) => [n.getBoundingClientRect().left, n.getBoundingClientRect().right]) })),
              over: document.documentElement.scrollWidth - document.documentElement.clientWidth }; })()""")
        lesson = lambda name, share, margin, games=1000: {"name": name, "share": share, "margin": margin, "games": games}
        seen = drawn([lesson("city2", 0.9, 0.6), lesson("city3", 0.5, 0.3), lesson("religion", -0.8, 0.5), lesson("civ", 0.3, 0.4, 1072), lesson("moon", 1, 0.1)])
        self.assertEqual(seen["says"], "Wins in both: an early second city and an early third. Not shown to hold in the game: which civ is strongest. "
                                       "The other way round in the game: founding a religion.")
        self.assertEqual([(row["name"], row["value"]) for row in seen["rows"]],
                         [("An early second city", "90%"), ("An early third city", "50%"), ("Founding a religion", "\u221280%"), ("Which civ is strongest", "30%")])
        self.assertEqual(["is-better" in row["look"] for row in seen["rows"]], [True, True, False, False])
        self.assertEqual(["is-worse" in row["look"] for row in seen["rows"]], [False, False, True, False])
        self.assertTrue(seen["rows"][3]["tip"].startswith("30% (\u221210% to 70%): Which civ is strongest: how much of its edge in self-play shows in 1,072 games"))
        # The dot stands between the lines of none and of all, as its share does.
        (nothing, none), (everything, whole) = seen["marks"]
        self.assertEqual((nothing, everything), ("0%", "100%"))
        for row, share, margin in zip(seen["rows"], (0.9, 0.5, -0.8, 0.3), (0.6, 0.3, 0.5, 0.4)):
            for told, stands in ((share, row["dot"]), (share - margin, row["bar"][0]), (share + margin, row["bar"][1])):
                self.assertAlmostEqual((stands - none) / (whole - none), told, delta=0.02)
            for mark, line in zip((none, whole), row["lines"]):
                self.assertAlmostEqual(mark, line, delta=1.5)
        self.assertLessEqual(drawn([lesson("city2", 0.9, 0.6), lesson("civ", 0.3, 1.4)], 320)["over"], 0)
        # Too few games: the row says so, and nothing is drawn on it.
        thin = drawn([lesson("city2", 0.9, 0.6), {"name": "civ", "games": 20}])
        self.assertEqual(thin["says"], "Wins in both: an early second city. Too few games to say: which civ is strongest.")
        self.assertEqual([row["value"] for row in thin["rows"]], ["90%", "\u2013"])
        self.assertIsNone(thin["rows"][1]["dot"])
        self.assertFalse(drawn(None)["shown"])
        self.assertFalse(drawn([])["shown"])

    def test_what_is_worth_adding_is_counted_by_the_rules_that_add_it(self):
        def drawn(worth, width=1280, pick=None):
            page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-adding-")) / "index.html"
            self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
            text = json.dumps({**self.record(), "worth_adding": worth})
            page.write_text(re.sub(r'(<script type="application/json" id="civ-data">).*?(</script>)', lambda m: m[1] + text + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
            dev = pages_draw_test.browser(self)
            pages_draw_test.opened(dev, page.as_uri(), width)
            if pick:
                dev.evaluate(f"""document.querySelector('#civ-adding-pick [data-value="{pick}"]').click()""")
            return dev.evaluate("""(() => ({
              shown: !document.getElementById("civ-adding").hidden, says: document.getElementById("civ-adding-says").textContent, over: document.getElementById("civ-adding-over").textContent,
              heads: [...document.querySelectorAll("#civ-adding .sci-set")].map((n) => n.textContent), picks: [...document.querySelectorAll("#civ-adding-pick button")].map((n) => [n.textContent, n.getAttribute("aria-pressed")]),
              tallies: [...document.querySelectorAll("#civ-adding .wide-row")].map((row) => [row.querySelector(".scr-name").firstChild.textContent, row.querySelector("small").textContent,
                ...[...row.querySelectorAll(".wide-bar")].map((bar) => [...bar.children].map((n) => [n.className, n.textContent, Math.round(n.getBoundingClientRect().width)]))]),
              said: document.querySelector("#civ-adding .wide-bar span")?.getAttribute("aria-label"),
              rows: [...document.querySelectorAll("#civ-adding .sci-row")].filter((row) => row.querySelector(".scr-track")).map((row) => ({
                name: [...row.querySelector(".scr-name").childNodes].map((n) => n.textContent), values: [...row.querySelectorAll(".car-value")].map((n) => n.textContent),
                looks: [...row.querySelectorAll(".scr-track")].map((n) => n.className.replace("scr-track", "").trim()), tip: row.querySelector(".scr-track").getAttribute("aria-label"),
                at: [...row.querySelectorAll(".scr-track")].map((track) => { const box = track.getBoundingClientRect(), mid = (n) => { const r = n.getBoundingClientRect(); return ((r.left + r.right) / 2 - box.left) / box.width; };
                  return mid(track.querySelector("em")) - mid(track.querySelector("i")); }) })),
              wide: document.documentElement.scrollWidth - document.documentElement.clientWidth }))()""")
        none = {"all": [0, 0, 0], "off": [0, 0, 0]}
        worth = {"sets": [["off", 393781, ["2026-12-19", "2026-12-24"]], ["all", 63334, ["2026-12-24", "2026-12-26"]]], "waits": {}, "read": 10000, "any": {"all": [832, 100, 39], "off": [832, 156, 55]},
                 "measures": [{"name": "production", "adds": {"all": [25, 22, 1], "off": [25, 24, 0]}, "costs": {"all": [12, 3, 6], "off": [12, 4, 6]}, "rules": [["production-first", 16.0], ["settler-never-idles-2", 5.5]]},
                              {"name": "districts", "adds": {"all": [28, 24, 0], "off": [28, 25, 1]}, "costs": none, "rules": [["production-first", 1.81]]},
                              {"name": "cities", "adds": {"all": [28, 17, 2], "off": [28, 24, 1]}, "costs": none, "rules": [["no-city-limit", 0.68], ["settler-never-idles-2", 0.5]]}],
                 "apart": [{"has": "cities", "lacks": "production", "all": [7, 0, 1], "off": [7, 5, 1]}],
                 "rules": {"production-first": ["", "on", {"all": [1.72, 0.35], "off": [6.23, 0.24]}], "no-city-limit": ["Every site that pays is settled.", "off", {"all": [-0.94, 0.15], "off": [-0.32, 0.11]}],
                           "settler-never-idles-2": ["A Settler always has somewhere to go.", "live", {"all": [0.04, 0.15], "off": [3.29, 0.1]}]}}
        seen = drawn(worth)
        self.assertEqual(seen["says"], "With the Diplomatic victory off: nearly always Production (24 of the 25 rules that add it win more), districts (25 of 28) and cities (24 of 28). Of all rules, 19% do.")
        self.assertEqual(seen["over"], "Amounts are read over 10,000 games, and wins over others: 393,781 with the Diplomatic victory off, Dec 19 to Dec 24; 63,334 with every victory on, Dec 24 to Dec 26.")
        self.assertEqual(seen["heads"], ["Diplomatic victory off393,781 games", "Every victory on63,334 games"])
        # A piece a count, none for none, as wide as its count.
        self.assertEqual([[name, rules, *[[piece[:2] for piece in bar] for bar in bars]] for name, rules, *bars in seen["tallies"]], [
            ["Add Production", "25 rules", [["is-more", "24"], ["", "1"]], [["is-more", "22"], ["", "2"], ["is-fewer", "1"]]],
            ["Add districts", "28 rules", [["is-more", "25"], ["", "2"], ["is-fewer", "1"]], [["is-more", "24"], ["", "4"]]],
            ["Add cities", "28 rules", [["is-more", "24"], ["", "3"], ["is-fewer", "1"]], [["is-more", "17"], ["", "9"], ["is-fewer", "2"]]],
            ["Add cities, not Production", "7 rules", [["is-more", "5"], ["", "1"], ["is-fewer", "1"]], [["", "6"], ["is-fewer", "1"]]],
            ["Any rule", "832 rules", [["is-more", "156"], ["", "621"], ["is-fewer", "55"]], [["is-more", "100"], ["", "693"], ["is-fewer", "39"]]],
            ["Cost Production", "12 rules", [["is-more", "4"], ["", "2"], ["is-fewer", "6"]], [["is-more", "3"], ["", "3"], ["is-fewer", "6"]]]])
        self.assertAlmostEqual(seen["tallies"][3][3][0][2] / seen["tallies"][3][3][1][2], 6, delta=0.4)
        self.assertEqual(seen["said"], "24 of 25 rules: that add Production win more, with the Diplomatic victory off.")
        self.assertEqual(seen["picks"], [["Production", "true"], ["Districts", "false"], ["Cities", "false"]])
        self.assertEqual([row["name"] + row["values"] for row in seen["rows"]], [
            ["Production first", "+16.0 Production a turn", "+6.2", "+1.7"], ["Settler never idles", "+5.5 Production a turn \u00b7 on only in live games", "+3.3", "0.0"]])
        # Another measure, its own rules; both columns stand on one scale.
        cities = drawn(worth, pick="cities")
        self.assertEqual(cities["picks"], [["Production", "false"], ["Districts", "false"], ["Cities", "true"]])
        self.assertEqual([row["name"] + row["values"] for row in cities["rows"]], [
            ["No city limit", "+0.68 cities \u00b7 off", "\u22120.3", "\u22120.9"], ["Settler never idles", "+0.50 cities \u00b7 on only in live games", "+3.3", "0.0"]])
        self.assertEqual([row["looks"] for row in cities["rows"]], [["is-worse", "is-worse"], ["is-better", ""]])
        self.assertEqual(cities["rows"][0]["tip"], "\u22120.3 points (\u22120.4 to \u22120.2): Diplomatic victory off. Every site that pays is settled.")
        self.assertEqual(len(cities["tallies"]), 5, "no rule costs cities")
        scale = cities["rows"][1]["at"][0] / 3.29
        for row, worths in zip(seen["rows"] + cities["rows"], ((6.23, 1.72), (3.29, 0.04), (-0.32, -0.94), (3.29, 0.04))):
            for off, points in zip(row["at"], worths):
                self.assertAlmostEqual(off / scale, points, delta=0.08)
        self.assertLessEqual(drawn(worth, 320)["wide"], 0)
        # Cities that win nothing by themselves are said not to.
        alone = {**worth, "apart": [{"has": "cities", "lacks": "production", "all": [7, 4, 0], "off": [7, 1, 1]}]}
        self.assertTrue(drawn(alone)["says"].endswith("and cities (24 of 28), but not cities without Production (1 of 7). Of all rules, 19% do."))
        # A set with too few games like today's has no column, and the note
        # says so; the other's bars take the room.
        waits = {**json.loads(json.dumps(worth), object_hook=lambda one: {k: v for k, v in one.items() if k != "all"}), "sets": worth["sets"][:1], "waits": {"all": [3334, 60000]}}
        for width in (1280, 320):
            lone = drawn(waits, width)
            self.assertEqual((lone["heads"], lone["says"]), (seen["heads"][:1], seen["says"]))
            self.assertEqual({len(bars) for _, _, *bars in lone["tallies"]} | {len(row["values"]) for row in lone["rows"]}, {1})
            self.assertGreater(sum(piece[2] for piece in lone["tallies"][0][2]), 0.6 * min(width, 1000))
            self.assertLessEqual(lone["wide"], 0)
        self.assertTrue(lone["over"].endswith("Dec 24. Those with every victory on are shown once 60,000 have been played with today\u2019s World Congress votes, which changed what wins them: 3,334 so far."))
        self.assertFalse(drawn(None)["shown"])

    def test_our_mod_beside_the_game_s_own_ai_says_how_its_newest_build_did(self):
        import ai_mods

        def drawn(own, width=1280):
            page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-fix-")) / "index.html"
            self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
            mods = {"since": "2026-12-06", "to": "2026-12-24", "measures": ["won"], "mods": [{"name": "AI+ (2019-03-15)", "games": 129, "gaps": [[36, 11, 69, 210, 76, 40]]}]}
            text = json.dumps({**self.record(), "ai_mods": {**mods, "own": own}})
            page.write_text(re.sub(r'(<script type="application/json" id="civ-data">).*?(</script>)', lambda m: m[1] + text + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
            dev = pages_draw_test.browser(self)
            pages_draw_test.opened(dev, page.as_uri(), width)
            return dev.evaluate("""(() => ({
              shown: !document.getElementById("civ-fix").hidden, says: document.getElementById("civ-fix-says").textContent, over: document.getElementById("civ-fix-over").textContent,
              rows: [...document.querySelectorAll("#civ-fix-rows .fix-row")].map((row) => {
                const track = row.querySelector(".scr-track"), wide = track.getBoundingClientRect(), name = row.querySelector(".scr-name"), value = row.querySelector(".car-value");
                const [line, bar, dot] = ["i", "u", "em"].map((tag) => track.querySelector(tag).getBoundingClientRect()), middle = (r) => ((r.left + r.right) / 2 - wide.left - 5) / (wide.width - 10);
                return { name: [name.firstChild.textContent, name.querySelector("small").textContent], value: value.textContent, tip: track.getAttribute("aria-label"), look: row.className.replace("car-row mod-row fix-row", "").trim(),
                  line: middle(line), dot: middle(dot), from: (bar.left - wide.left - 5) / (wide.width - 10), to: (bar.right - wide.left - 5) / (wide.width - 10),
                  inside: dot.left >= wide.left - 0.5 && dot.right <= wide.right + 0.5, cut: Math.max(value.scrollWidth - value.clientWidth, name.scrollWidth - name.clientWidth), share: wide.width / row.getBoundingClientRect().width }; }),
              wide: document.documentElement.scrollWidth - document.documentElement.clientWidth }))()""")
        # Keep the first series on screen even after a later build arrives.
        own = {"to": "2026-12-24", "builds": ai_mods.SIDE_BY_SIDE["builds"][:6]}
        for width in (1280, 390, 320):
            seen = drawn(own, width)
            self.assertEqual(seen["says"], "Version 8 won 3 of 6 on Deity and 3 of 6 on Prince in autoplay.")
            self.assertLessEqual(seen["wide"], 0, width)
            for row, share in zip(seen["rows"], (0.5, 0.8, 1, 1, 0.5, 3 / 6), strict=True):
                self.assertAlmostEqual(row["line"], 0.5, delta=0.01)
                self.assertAlmostEqual(row["dot"], share, delta=0.01)
                self.assertTrue(row["inside"], (width, row["name"]))
                self.assertLessEqual(row["cut"], 0, (width, row["name"]))
                self.assertGreater(row["share"], 0.3, width)
        self.assertEqual(seen["over"], "To Dec 24.")
        self.assertEqual([(row["name"], row["value"], row["look"]) for row in seen["rows"]], [
            (["Version 4 · Deity", "10 of 20 won"], "50%", ""), (["Development build · Deity", "16 of 20 won"], "80%", "is-better"),
            (["Version 6 · Deity", "all 6 won"], "100%", "is-better"), (["Version 7 · Deity", "all 6 won"], "100%", "is-better"),
            (["Version 8 · Deity", "3 of 6 won"], "50%", ""),
            (["Version 8 · Prince", "3 of 6 won"], "50%", "")])
        self.assertEqual(seen["rows"][1]["tip"], "80% (95% range 58\u201392%): Development build of CIVVIS AI fix won 16 of 20 games on Deity. Firaxis won 4.")
        self.assertAlmostEqual(seen["rows"][1]["from"], 0.584, delta=0.01)
        self.assertAlmostEqual(seen["rows"][1]["to"], 0.919, delta=0.01)
        self.assertAlmostEqual(seen["rows"][3]["from"], 0.61, delta=0.01)
        # A future test at two levels, including a win by the unassigned slot.
        trial = [{"build": "Development build", "difficulty": "Prince", "games": 20, "won": 3, "autoplay": 1},
                 {"build": "Development build", "difficulty": "King", "games": 6, "won": 6}]
        shown = drawn({**own, "builds": trial}, 320)
        self.assertEqual(shown["says"], "The development build won 3 of 20 on Prince and all 6 on King in autoplay.")
        self.assertTrue(shown["rows"][0]["tip"].endswith("Firaxis won 16. The autoplay slot won 1."))
        self.assertEqual(drawn({**own, "builds": trial[:1]})["says"], "The development build won 3 of 20 on Prince in autoplay.")
        newest = {"build": "Next build", "difficulty": "Prince", "games": 20, "won": 12}
        self.assertEqual(drawn({**own, "builds": own["builds"] + [newest]})["says"], "Next build won 12 of 20 on Prince in autoplay.")
        earlier = drawn({"to": "2026-12-23", "builds": [{"build": "Version 7", "games": 6, "won": 6}]})
        self.assertEqual(earlier["says"], "Version 7 won all 6 on Deity in autoplay.")
        self.assertEqual(earlier["rows"][0]["name"], ["Version 7 · Deity", "all 6 won"])
        self.assertFalse(drawn(None)["shown"])
        section = PAGE.split('id="civ-fix"', 1)[1].split("</section>", 1)[0]
        for expected in ("v4–v8", "v13+", 'href="../elo-rankings/"', 'href="../win-analytics/"'):
            self.assertIn(expected, section)

    def test_the_culture_race_says_how_far_both_sides_are_and_what_follows(self):
        def drawn(race, width=1280):
            page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-culture-")) / "index.html"
            self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
            text = json.dumps({**self.record(), "culture_race": race})
            page.write_text(re.sub(r'(<script type="application/json" id="civ-data">).*?(</script>)', lambda m: m[1] + text + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
            dev = pages_draw_test.browser(self)
            pages_draw_test.opened(dev, page.as_uri(), width)
            return dev.evaluate("""(() => ({
              shown: !document.getElementById("civ-culture").hidden, says: document.getElementById("civ-culture-says").textContent, over: document.getElementById("civ-culture-over").textContent,
              sides: [...document.querySelectorAll("#civ-culture-grid > div")].map((box) => [...box.querySelectorAll(".cul-row")].map((row) => {
                const track = row.querySelector(".scr-track"), wide = track.getBoundingClientRect(), value = row.querySelector(".car-value"), values = [...value.querySelectorAll("span")];
                const dots = [...track.querySelectorAll("em")].map((dot) => dot.getBoundingClientRect()), bars = [...track.querySelectorAll("u")].map((bar) => bar.getBoundingClientRect());
                const middle = (r) => (r.top + r.bottom) / 2, name = row.querySelector(".scr-name");
                return { name: [name.firstChild.textContent, name.querySelector("small").textContent], value: values.length ? values.map((one) => one.textContent) : value.textContent, tip: track.getAttribute("aria-label"),
                  at: dots.map((r) => ((r.left + r.right) / 2 - wide.left - 5) / (wide.width - 10)), bars: bars.map((r) => r.width / (wide.width - 10)),
                  inside: dots.every((r) => r.left >= wide.left - 0.5 && r.right <= wide.right + 0.5), beside: values.map((one, i) => Math.abs(middle(one.getBoundingClientRect()) - middle(dots[i]))),
                  cut: value.scrollWidth - value.clientWidth, share: wide.width / row.getBoundingClientRect().width }; })),
              wide: document.documentElement.scrollWidth - document.documentElement.clientWidth }))()""")
        race = {"since": "2026-09-10", "to": "2026-12-22", "steps": [0, 20, 40, 60, 80], "lots": [[280, 10], [844, 60], [237, 39], [65, 27], [9, 8]], "levels": [
            {"level": 8, "games": 534, "won": 5, "read": 432, "ours": [0, 0.31, 2.17], "theirs": [22, 30.48, 40]},
            {"level": 7, "games": 69, "won": 2, "read": 43, "ours": [0, 0, 0.04], "theirs": [17.5, 21.2, 32.1]},
            {"level": 4, "games": 4, "won": 4, "read": 4, "ours": None, "theirs": None}]}
        seen = drawn(race)
        self.assertEqual(seen["says"], "At Deity, games aiming for Culture have drawn 0.3% of the tourists a win takes, their closest rival 30%. "
                                       "Where a rival had 60% or more, one won by Culture in 47% of games; under 40%, in 6%.")
        self.assertEqual(seen["over"], "Games against Civilization VI\u2019s own AI begun Sep 10 to Dec 22.")
        levels, lots = seen["sides"]
        self.assertEqual([(row["name"], row["value"]) for row in levels], [
            (["Lv 8 Deity", "5 of 534 won"], ["0.3%", "30%"]), (["Lv 7 Immortal", "2 of 69 won"], ["0%", "21%"]), (["Lv 4 Prince", "4 of 4 won"], "\u2013")])
        self.assertEqual(levels[0]["tip"], "0.3% v 30%: Lv 8 Deity: CIVVIS 0.3% (middle half 0% to 2.2%), its closest rival 30% (middle half 22% to 40%), "
                                           "over 432 games that reached turn 150.")
        # One scale down the side, from none to the furthest third quarter.
        for at, value in zip(levels[0]["at"] + levels[1]["at"], (0.31, 30.48, 0, 21.2)):
            self.assertAlmostEqual(at, value / 40, delta=0.01)
        self.assertAlmostEqual(levels[0]["bars"][1], 18 / 40, delta=0.01)
        self.assertEqual([(row["name"], row["value"]) for row in lots], [
            (["Under 20%", "280 games"], "4%"), (["20\u201339%", "844 games"], "7%"), (["40\u201359%", "237 games"], "16%"),
            (["60\u201379%", "65 games"], "42%"), (["80% or more", "9 games"], "\u2013")])
        self.assertEqual(lots[3]["tip"], "42% (95% range 30\u201354%): Closest rival at 60\u201379% at turn 150: a rival won by Culture in 27 of 65 games.")
        self.assertEqual(lots[4]["tip"], "Too few games: Closest rival at 80% or more: 9 games.")
        for width in (1280, 390, 320):
            seen = drawn(race, width)
            self.assertLessEqual(seen["wide"], 0, width)
            for row in (row for side in seen["sides"] for row in side):
                self.assertLessEqual(row["cut"], 0, (width, row["name"]))
                self.assertGreater(row["share"], 0.3, width)
                self.assertTrue(row["inside"], (width, row["name"]))
                # Each figure stands level with its own dot.
                self.assertTrue(all(off < 3 for off in row["beside"]), (width, row["beside"]))
        # Lots that luck could part say nothing; a ledger of a few games says
        # so, and none draws nothing.
        level = {**race, "lots": [[280, 28], [844, 84], [237, 24], [65, 8], [16, 2]]}
        self.assertEqual(drawn(level)["says"], "At Deity, games aiming for Culture have drawn 0.3% of the tourists a win takes, their closest rival 30%.")
        thin = drawn({**race, "lots": [[1, 0], [0, 0], [2, 1], [0, 0], [0, 0]], "levels": race["levels"][2:]})
        self.assertEqual((thin["shown"], thin["says"]), (True, "Too few games to say yet."))
        self.assertEqual({str(row["value"]) for side in thin["sides"] for row in side}, {"\u2013"})
        self.assertFalse(drawn(None)["shown"])

    def test_the_rivals_that_attack_us_are_told_by_how_they_stood(self):
        def drawn(raids, width=1280):
            page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-raids-")) / "index.html"
            self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
            text = json.dumps({**self.record(), "rival_attacks": raids})
            page.write_text(re.sub(r'(<script type="application/json" id="civ-data">).*?(</script>)', lambda m: m[1] + text + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
            dev = pages_draw_test.browser(self)
            pages_draw_test.opened(dev, page.as_uri(), width)
            return dev.evaluate("""(() => ({
              shown: !document.getElementById("civ-attacks").hidden, says: document.getElementById("civ-attacks-says").textContent, over: document.getElementById("civ-attacks-over").textContent,
              near: document.getElementById("civ-attacks-near").textContent, beside: !document.getElementById("civ-army-near").hidden,
              panels: [...document.querySelectorAll("#civ-attacks-grid > div")].map((box) => ({ name: box.querySelector(".mod-name").textContent.trim(),
                rows: [...box.querySelectorAll(".raid-row")].map((row) => { const track = row.querySelector(".scr-track"), wide = track.getBoundingClientRect(), value = row.querySelector(".car-value"), name = row.querySelector(".scr-name");
                  const part = (n) => { const r = n && n.getBoundingClientRect(); return n && [(r.left - wide.left) / wide.width, (r.right - wide.left) / wide.width]; };
                  return { name: name.textContent, value: value.textContent, tip: track.getAttribute("aria-label"), bar: part(track.querySelector("b")), range: part(track.querySelector("u")),
                    ink: track.querySelector("b") && getComputedStyle(track.querySelector("b")).backgroundColor, cut: Math.max(value.scrollWidth - value.clientWidth, name.scrollWidth - name.clientWidth) }; }) })),
              wide: document.documentElement.scrollWidth - document.documentElement.clientWidth }))()""")
        raids = {"games": 1958, "from": "2026-10-31", "to": "2026-12-24", "neighbour": 9, "rows": {
            "stance": [["friend", [4007, 10, 0.25, 0.14, 0.46]], ["warm", [1052, 66, 6.27, 4.91, 7.99]], ["cold", [10829, 1129, 10.43, 9.8, 11.09]], ["denounced", [686, 180, 26.24, 22.98, 29.78]]],
            "tiles": [[5, [2428, 567, 23.35, 21.55, 25.26]], [9, [2677, 361, 13.49, 12.18, 14.91]], [14, [1494, 91, 6.09, 4.98, 7.44]], ["more", None], ["unseen", [4892, 347, 7.09, 6.39, 7.87]]],
            "army": [[0, [643, 191, 29.7, 26.29, 33.36]], [0.25, [1468, 322, 21.93, 19.83, 24.2]], [0.5, [1830, 315, 17.21, 15.5, 19.08]], [1, [906, 90, 9.93, 8.15, 12.05]], [2, [257, 10, 3.89, 2.12, 7.03]]],
            "friends": [[20, [332, 2, 0.6, 0.17, 2.17]], [40, [1153, 90, 7.81, 6.39, 9.5]], [100, [2796, 1012, 36.19, 34.43, 38]]],
            "won60": [[0, [1254, 104, 8.29, 6.89, 9.95]], [1, [545, 66, 12.11, 9.63, 15.12]], [2, None]],
            "won100": [[0, [543, 39, 7.18, 5.3, 9.67]], [1, [782, 73, 9.34, 7.49, 11.58]], [2, [477, 79, 16.56, 13.5, 20.16]]]}}
        seen = drawn(raids)
        self.assertTrue(seen["shown"])
        self.assertEqual(seen["says"], "A declared friend attacked within 20 turns 0.3% of the time, an unfriendly rival 10%, one that had denounced CIVVIS 26%. With two or more friends at turn 100 CIVVIS won 17% of games; with none, 7%.")
        self.assertEqual((seen["over"], seen["near"]), ("Finished Lv 8 Deity games of six players, whichever AI the rivals play: 1,958 games, Oct 31 to Dec 24.", "9"))
        self.assertEqual([(panel["name"], [(row["name"], row["value"]) for row in panel["rows"]]) for panel in seen["panels"]], [
            ("Attacked, by how they stood with CIVVIS", [("Friend or ally", "0.3%"), ("Friendly or neutral", "6%"), ("Unfriendly", "10%"), ("Denounced CIVVIS", "26%")]),
            ("Attacked, by distance friends left out", [("Within 5 tiles", "23%"), ("6\u20139 tiles", "13%"), ("10\u201314 tiles", "6%"), ("Over 14 tiles", "\u2013"), ("No city seen", "7%")]),
            ("Neighbours that attacked, by CIVVIS’s army against theirs friends left out", [("Under a quarter", "30%"), ("A quarter to half", "22%"), ("Half to equal", "17%"), ("Equal to double", "10%"), ("Double or more", "4%")]),
            ("Neighbours that were friends", [("Turn 20", "0.6%"), ("Turn 40", "8%"), ("Turn 100", "36%")]),
            ("Games won, by friends at turn 60", [("None", "8%"), ("One friend", "12%"), ("Two or more", "\u2013")]),
            ("Games won, by friends at turn 100", [("None", "7%"), ("One friend", "9%"), ("Two or more", "17%")])])
        stance, tiles, _, friends, _, won = (panel["rows"] for panel in seen["panels"])
        self.assertEqual(won[2]["tip"], "17% (14% to 20%): Two or more: 79 of 477 games won.")
        self.assertEqual(stance[3]["tip"], "26% (23% to 30%): Denounced CIVVIS: attacked CIVVIS within 20 turns 180 times in 686 readings.")
        self.assertEqual(tiles[3]["tip"], "Too few readings: Over 14 tiles: not told.")
        self.assertEqual(friends[1]["tip"], "8% (6% to 10%): Turn 40: 90 of 1,153 neighbours were declared friends or allies.")
        # Every bar starts from nought on one scale, and its range is over its end.
        for row, rate, low, high in ((stance[3], 26.24, 22.98, 29.78), (tiles[0], 23.35, 21.55, 25.26), (friends[2], 36.19, 34.43, 38)):
            self.assertAlmostEqual(row["bar"][0], 0, delta=0.01)
            self.assertAlmostEqual(row["bar"][1], rate / 38, delta=0.01)
            self.assertAlmostEqual(row["range"][0], low / 38, delta=0.01)
            self.assertAlmostEqual(row["range"][1], high / 38, delta=0.01)
        self.assertEqual((tiles[3]["bar"], tiles[3]["range"]), (None, None))
        # A friend or a win is good news and an attack is not.
        self.assertEqual(won[0]["ink"], friends[0]["ink"])
        self.assertNotEqual(stance[0]["ink"], friends[0]["ink"])
        # The army chart points here only while the two lots stand apart.
        self.assertTrue(seen["beside"])
        near = {**raids, "rows": {**raids["rows"], "army": [[0.25, [40, 8, 20, 10, 35]], [1, [40, 6, 15, 7, 29]]]}}
        self.assertFalse(drawn(near)["beside"])
        # Wins are told of only when friends and none stand clear of each other.
        close = {**raids, "rows": {**raids["rows"], "won100": [[0, [543, 39, 7.18, 5.3, 9.67]], [1, None], [2, [77, 12, 15.6, 9.1, 25.3]]], "stance": raids["rows"]["stance"][:3] + [["denounced", None]]}}
        self.assertEqual(drawn(close)["says"], "A declared friend attacked within 20 turns 0.3% of the time, an unfriendly rival 10%.")
        self.assertFalse(drawn(None)["shown"])
        for width in (390, 320):
            seen = drawn(raids, width)
            self.assertLessEqual(seen["wide"], 0, width)
            self.assertLessEqual(max(row["cut"] for panel in seen["panels"] for row in panel["rows"]), 0, width)

    def test_the_leaders_that_attack_or_befriend_us_are_named(self):
        def drawn(known, width=1280):
            page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-leaders-")) / "index.html"
            self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
            text = json.dumps({**self.record(), "rival_leaders": known})
            page.write_text(re.sub(r'(<script type="application/json" id="civ-data">).*?(</script>)', lambda m: m[1] + text + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
            dev = pages_draw_test.browser(self)
            pages_draw_test.opened(dev, page.as_uri(), width)
            return dev.evaluate("""(() => { const plot = document.getElementById("civ-leaders-plot"), at = plot.getBoundingClientRect(), wide = plot.clientWidth, high = plot.clientHeight, side = plot.clientLeft;
              const box = (n) => { const r = n.getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom]; };
              return { shown: !document.getElementById("civ-leaders").hidden, says: document.getElementById("civ-leaders-says").textContent,
                dots: [...plot.querySelectorAll(".who-dot")].map((n) => { const [l, t, r, b] = box(n); return { tip: n.getAttribute("aria-label"), kind: n.className, stop: n.tabIndex, x: ((l + r) / 2 - at.left - side) / wide, y: 1 - ((t + b) / 2 - at.top) / high, box: [l + 4, t + 4, r - 4, b - 4] }; }),
                names: [...plot.querySelectorAll(".who-name")].filter((n) => n.style.visibility !== "hidden").map((n) => ({ name: n.textContent, box: box(n) })),
                table: [...document.querySelectorAll("#civ-leaders-figures tbody tr")].map((tr) => [...tr.children].map((td) => td.textContent)),
                over: document.documentElement.scrollWidth - document.documentElement.clientWidth, right: document.getElementById("civ-leaders").getBoundingClientRect().right }; })()""")
        row = lambda name, games, foe, pal, clear, full=None: [name, full or name + ", X", games, [foe, max(0, foe - 8), foe + 8], [pal, max(0, pal - 8), pal + 8], clear]  # noqa: E731
        known = {"all": [20.0, 35.0], "fewest": 50, "met": 77, "rows": [
            row("Hungary", 111, 36.0, 30.0, [1, 0], "Hungary, Matthias Corvinus"), row("Gaul", 60, 31.0, 34.0, [0, 0]), row("Rome (Trajan)", 115, 26.0, 12.0, [0, 1]), row("Khmer", 118, 26.0, 13.0, [0, 1]),
            row("Indonesia", 117, 12.0, 66.0, [0, 1]), row("Portugal", 136, 2.2, 26.0, [1, 0]), row("Canada", 128, 0.0, 49.0, [1, 0])]}
        seen = drawn(known)
        self.assertTrue(seen["shown"])
        self.assertEqual(seen["says"], "Hungary attacked CIVVIS in 36% of games, Canada in none of 128. Indonesia became a friend in 66% of games, Rome (Trajan) in 12%.")
        # A dot stands at its two shares, on axes that go to whole tens.
        for dot, (_, _, _, foe, pal, _) in zip(seen["dots"], known["rows"]):
            self.assertAlmostEqual(dot["x"], pal[0] / 70, delta=0.004)
            self.assertAlmostEqual(dot["y"], foe[0] / 40, delta=0.004)
        self.assertEqual([dot["kind"].split()[1:] for dot in seen["dots"]], [["is-raider"], [], [], [], [], ["is-calm"], ["is-calm"]])
        self.assertEqual(seen["dots"][0]["tip"], "Hungary, Matthias Corvinus: attacked CIVVIS in 36% (28% to 44%) of 111 games, a friend in 30% (22% to 38%).")
        # The ones that stand out are named and are stops of the Tab key.
        self.assertEqual([dot["stop"] for dot in seen["dots"]], [0, -1, 0, 0, 0, 0, 0])
        self.assertEqual(sorted(name["name"] for name in seen["names"]), ["Canada", "Hungary", "Indonesia", "Khmer", "Portugal", "Rome (Trajan)"])
        self.assertEqual(seen["table"][-1], ["Canada, X", "128", "0%", "0%\u20138%", "49%", "41%\u201357%"])
        meets = lambda a, b: a[0] < b[2] and b[0] < a[2] and a[1] < b[3] and b[1] < a[3]  # noqa: E731
        for width in (1280, 390, 320):
            seen = drawn(known, width)
            self.assertLessEqual(seen["over"], 0, width)
            self.assertGreaterEqual(len(seen["names"]), 4, width)
            for i, name in enumerate(seen["names"]):
                self.assertLessEqual(name["box"][2], seen["right"], width)
                self.assertFalse(any(meets(name["box"], other["box"]) for other in seen["names"][:i]), (width, name))
                self.assertFalse(any(meets(name["box"], dot["box"]) for dot in seen["dots"]), (width, name))
        # With one side clear it tells that side; with none, that.
        alone = drawn({**known, "rows": [r if r[0] == "Canada" else [*r[:5], [0, 0]] for r in known["rows"]]})
        self.assertEqual(alone["says"], "Canada attacked CIVVIS in none of 128 games.")
        self.assertEqual(drawn({**known, "rows": [[*r[:5], [0, 0]] for r in known["rows"]]})["says"], "No leader is clear of the average yet.")
        few = drawn({**known, "rows": []})
        self.assertEqual((few["shown"], few["says"], few["dots"]), (True, "No leader has been met in 50 games yet.", []))
        self.assertFalse(drawn(None)["shown"])

    def test_the_lower_sections_are_drawn_once_the_page_shows(self):
        """Drawn before it showed, they held the whole page back."""
        page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-below-")) / "index.html"
        self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
        text = json.dumps(self.record())
        page.write_text(re.sub(r'(<script type="application/json" id="civ-data">).*?(</script>)', lambda m: m[1] + text + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
        dev = pages_draw_test.browser(self)
        # What stands when the page shows, and after what `?` asks be done then.
        dev.call("Page.addScriptToEvaluateOnNewDocument", {"source": """window.look = () => [document.documentElement.classList.contains("drawing"), document.querySelectorAll("#civ-victories .civ-row").length > 0,
            document.querySelectorAll("#civ-gap-grid .civ-gap-panel").length, document.querySelectorAll("#civ-space-grid .civ-gap-panel").length];
          addEventListener("DOMContentLoaded", () => { window.shown = look();
            if (location.search === "?press") { document.querySelector("#rnd-civ-f-diplo [data-value=on]").click(); window.pressed = look(); }
            if (location.search.startsWith("?broken")) document.getElementById("civ-gap").remove();
            new MutationObserver((_, watch) => { if (!look()[0]) { performance.mark("drawn"); watch.disconnect(); } }).observe(document.documentElement, { attributeFilter: ["class"] }); });"""})
        address = page.as_uri()

        def seen(at: str) -> tuple:
            pages_draw_test.opened(dev, at, 1280)
            return dev.evaluate("window.shown"), dev.evaluate("look()")

        shown, after = seen(address)
        self.assertEqual(shown, [True, True, 0, 0])
        self.assertEqual(after[:2], [False, True])
        self.assertGreater(min(after[2:]), 0)
        # A link to a section, and a page read again where its reader was.
        dev.call("Page.navigate", {"url": "about:blank"})
        self.assertEqual(seen(address + "#civ-space"), (after, after))
        dev.call("Page.navigate", {"url": "about:blank"})
        self.assertEqual(seen(address)[0], [True, True, 0, 0])
        dev.evaluate("window.shown = null")
        dev.call("Page.reload")
        until = time.time() + 20
        while time.time() < until and not dev.evaluate("document.readyState === 'complete' && !!window.shown"):
            time.sleep(0.02)
        self.assertEqual(dev.evaluate("window.shown"), after)
        # A press before the last is drawn draws them all, and once.
        shown, last = seen(address + "?press")
        self.assertEqual((shown, dev.evaluate("window.pressed"), last), ([True, True, 0, 0], after, after))
        # One that cannot be drawn does not stop the others.
        self.assertEqual(seen(address + "?broken")[1], [False, True, 0, after[3]])
        # A tab nobody looks at has timers about once a second: a section to
        # each took 14 seconds. Another tab over this one hides it.
        dev.call("Target.createTarget", {"url": "about:blank", "browserContextId": dev.call("Target.getTargetInfo")["targetInfo"]["browserContextId"]})
        until = time.time() + 10
        while time.time() < until and not dev.evaluate("document.hidden"):
            time.sleep(0.02)
        self.assertTrue(dev.evaluate("document.hidden"))
        self.assertEqual(seen(address + "?broken&hidden")[1][0], False)
        self.assertEqual(seen(address + "?hidden")[1], after)
        self.assertLess(dev.evaluate("""(() => { const drawn = performance.getEntriesByName("drawn")[0]; return drawn ? drawn.startTime - performance.timing.domContentLoadedEventEnd + performance.timeOrigin : 1e9; })()"""), 5000)

    def test_the_last_charts_wait_for_the_page_too(self):
        """The leaders' names, Win Analytics' charts and CIVVIS Performance's,
        3,600 to 15,000 px down: each read how wide its plot was while the
        page was being read, and the browser laid out all of it to say."""
        import performance_page
        import research_page
        known = {"all": [20.0, 35.0], "fewest": 50, "met": 77, "rows": [["Canada", "Canada, X", 128, [0, 0, 8], [49, 41, 57], [1, 1]], ["Rome", "Rome, Y", 90, [60, 50, 70], [5, 2, 9], [1, 1]]]}
        page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-last-")) / "index.html"
        self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
        text = json.dumps({**self.record(), "rival_leaders": known})
        filled = re.sub(r'(<script type="application/json" id="civ-data">).*?(</script>)', lambda m: m[1] + text + m[2], PAGE, count=1, flags=re.S)
        page.write_text(performance_page.fill(research_page.fill(filled, VictoryTiming.endings()), GameTimes.times(True)), encoding="utf-8")
        dev = pages_draw_test.browser(self)
        dev.call("Page.addScriptToEvaluateOnNewDocument", {"source": """window.look = () => { const count = (all) => document.querySelectorAll(all).length;
            return { names: [...document.querySelectorAll("#civ-leaders-plot .who-name")].filter((name) => name.style.transform).length, panels: count("#res-timing .res-panel"), ends: count("#res-summary tbody tr"),
              spans: count("#perf-spans-plot svg"), batches: count("#perf-batches-plot svg"), builds: count("#perf-batches-table tbody tr") }; };
          window.jumps = () => ["civ-leaders", "res-each", "res-table", "rnd-perf-spans", "perf-batches"].filter((id) => document.querySelector(`#rnd-toc a[href="#${id}"]`));
          addEventListener("DOMContentLoaded", () => { if (!document.getElementById("rnd-toc")) return; window.shown = look(); window.links = jumps(); requestAnimationFrame(() => setTimeout(() => { window.first = look(); }));
            if (location.search === "?press") { document.querySelector("#res-span button[aria-pressed=false]").click(); window.pressed = look(); } });"""})
        address = page.as_uri()

        def seen(at: str) -> tuple:
            dev.call("Page.navigate", {"url": "about:blank"})
            pages_draw_test.opened(dev, at, 1280)
            return dev.evaluate("window.shown"), dev.evaluate("look()")

        none = {"names": 0, "panels": 0, "ends": 0, "spans": 0, "batches": 0, "builds": 0}
        shown, after = seen(address)
        self.assertEqual(shown, none)
        self.assertGreater(min(after.values()), 0, after)
        # Nor in the first picture: on a timer alone they came before it.
        self.assertEqual(dev.evaluate("window.first"), none)
        # The list of charts at the page's top is whole from the start: grown
        # later, it would push the page down.
        self.assertEqual(dev.evaluate("window.links"), ["civ-leaders", "res-each", "res-table", "rnd-perf-spans", "perf-batches"])
        # A link to the last of them lands where it will stay.
        self.assertEqual(seen(address + "#perf-batches"), (after, after))
        # A press draws the charts it changes there and then, and no others.
        self.assertEqual(seen(address + "?press"), (none, after))
        self.assertEqual(dev.evaluate("window.pressed"), {**none, "panels": after["panels"], "ends": after["ends"]})

    def test_the_clock_says_by_which_turn_a_win_comes_in_time(self):
        # Rivals win from turn 170 to 200, by Science but for every fourth.
        games = [(170 + i % 31, False, 2 if i % 4 == 0 else 1) for i in range(310)]
        games += [(168, True, 4)] * 5 + [(172, True, 3)] * 9 + [(192, True, 1), (140, False, 0), (170, False, 6)]
        said = race_clock.clock(games, 6, 250, 6)

        def drawn(clock, width=1280):
            page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-clock-")) / "index.html"
            self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
            text = json.dumps({**self.record(), "race_clock": clock})
            page.write_text(re.sub(r'(<script type="application/json" id="civ-data">).*?(</script>)', lambda m: m[1] + text + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
            dev = pages_draw_test.browser(self)
            pages_draw_test.opened(dev, page.as_uri(), width)
            return dev.evaluate("""(() => { const box = document.getElementById("civ-clock"), at = (n) => n.getBoundingClientRect(), field = box.querySelector(".clock-field");
              if (!field) return { shown: !box.hidden };
              const f = at(field), of = (n) => (at(n).left - f.left) / f.width, tip = document.getElementById("rnd-civ-tip"), told = () => field.getAttribute("aria-label");
              const first = told(), key = (name) => field.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true }));
              field.focus(); key("PageUp"); const later = [told(), tip.textContent, of(box.querySelector(".clock-hand"))]; key("ArrowLeft"); const back = told(); field.blur();
              field.dispatchEvent(new PointerEvent("pointermove", { clientX: f.left, clientY: f.top + 50, bubbles: true })); const pointed = told();
              box.querySelector("details").open = true;
              const spots = [...box.querySelectorAll(".clock-axis span"), box.querySelector(".clock-said")].filter((n) => at(n).width).map((n) => [at(n).left, at(n).right]);
              return { shown: !box.hidden, says: document.getElementById("civ-clock-says").textContent, key: document.getElementById("civ-clock-key").textContent, first, later, back, pointed,
                layers: [...field.querySelectorAll(".clock-lost")].map((n) => n.style.getPropertyValue("--ink")), line: field.querySelector(".clock-open").getAttribute("d"), half: of(field.querySelector(".clock-half")),
                rows: [...box.querySelectorAll(".clock-row")].map((row) => ({ says: row.querySelector("p").textContent, high: at(row.querySelector(".clock-strip")).height, bricks: row.querySelector("path").getAttribute("d").split("M").length - 1,
                  mid: row.querySelector(".clock-mid") && of(row.querySelector(".clock-mid")) })),
                table: [...box.querySelectorAll("table tr")].map((tr) => [...tr.children].map((td) => td.textContent)), over: document.getElementById("civ-clock-over").textContent,
                axis: spots.slice(0, -1).every((s, i) => !i || s[0] > spots[i - 1][1]), inside: spots.every((s) => s[0] >= f.left - 1 && s[1] <= f.right + 1),
                past: document.documentElement.scrollWidth - document.documentElement.clientWidth }; })()""")
        seen = drawn(said)
        self.assertTrue(seen["shown"])
        self.assertEqual(said["open"][185 - 100], 48.7)
        self.assertEqual(seen["says"], "A win at turn 170 comes in time in 97% of games; at turn 185, in half; at turn 200, in 0%.")
        self.assertEqual(seen["key"], "Lost to Science75%Lost to Culture25%")
        self.assertEqual(seen["layers"], ["var(--v-science)", "var(--v-culture)"])
        # The line is the games open, at one step a turn, its half marked.
        points = [tuple(map(float, point.split(","))) for point in seen["line"][1:].split("L")]
        self.assertEqual(points, [(i, round(100 - v, 1)) for i, v in enumerate(said["open"])])
        self.assertAlmostEqual(seen["half"], 85 / 150, delta=0.002)
        self.assertRegex(seen["first"], r"^Turn 185: 49% of games still open \(\u00b15\.\d\)\. Won by a rival: Science 39%, Culture 13%\.$")
        # By the keyboard and under the pointer it tells the turn it is on.
        self.assertTrue(seen["later"][0].startswith("Turn 195: "))
        self.assertTrue(seen["later"][1].startswith("Turn 195"))
        self.assertAlmostEqual(seen["later"][2], 95 / 150, delta=0.002)
        self.assertTrue(seen["back"].startswith("Turn 194: "))
        self.assertEqual(seen["pointed"], "Turn 100: 100% of games still open. Won by a rival: none.")
        # CIVVIS's wins, the soonest kind first, a brick each at one height.
        self.assertEqual([row["says"] for row in seen["rows"]], ["Religious 5 half by turn 168, 100% open", "Diplomatic 9 half by turn 172, 91% open", "Science 1"])
        self.assertEqual([row["bricks"] for row in seen["rows"]], [5, 9, 1])
        self.assertEqual([round(row["high"]) - 1 for row in seen["rows"]], [20, 36, 4])
        self.assertAlmostEqual(seen["rows"][1]["mid"], 72 / 150, delta=0.003)
        self.assertEqual(seen["table"][0], ["Turn", "Still open", "95% range", "Science", "Culture"])
        self.assertEqual((seen["table"][1][0], seen["table"][-1][:2]), ("160", ["250", "0%"]))
        self.assertTrue(seen["over"].startswith("Over 327 finished Deity games, 310 of them won by a rival, "))
        for width in (1280, 390, 320):
            seen = drawn(said, width)
            self.assertLessEqual(seen["past"], 0, width)
            self.assertTrue(seen["axis"], width)
            self.assertTrue(seen["inside"], width)
        self.assertFalse(drawn(None)["shown"])
        # Few games say so, where the page's others would.
        self.assertTrue(drawn(race_clock.clock(games[:12], 6, 250, 6))["shown"])

    def test_whether_our_empire_grows_is_said_under_whether_we_win_more(self):
        def week(day, played, **figures):
            return [{"day": day, "set": "on", "level": 8, "mod": "", "aim": "science", "civ": "KOREA", "won": i < 9, "diplomatic": False,
                     **{field: figure + (i % 2 or -1) for field, figure in figures.items()}} for i in range(played)]

        first, last = ({"cities100": 6, "science_ours100": 60, "production100": 70}, {"cities100": 6, "science_ours100": 40, "production100": 110})
        said = getting_stronger.stronger(week("2026-11-09", 80, **first) + week("2026-11-16", 90, **first) + week("2026-12-21", 70, **last))
        look = """(() => { const box = document.getElementById("civ-stronger-economy");
          return { shown: !box.hidden, says: document.getElementById("civ-stronger-built").textContent,
            panels: [...box.querySelectorAll(".civ-gap-panel")].map((fig) => [fig.querySelector(".civ-gap-name").textContent, fig.querySelector(".civ-gap-key").textContent, !!fig.querySelector(".is-luck")]),
            tips: [...box.querySelectorAll(".hit")].map((n) => n.getAttribute("aria-label")),
            table: [...document.querySelectorAll("#civ-stronger-mark-figures tr")].map((tr) => [...tr.children].map((td) => td.textContent)),
            past: document.documentElement.scrollWidth - document.documentElement.clientWidth }; })()"""

        def drawn(stronger, width=1280):
            page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-economy-")) / "index.html"
            self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
            text = json.dumps({**self.record(), "stronger": stronger})
            page.write_text(re.sub(r'(<script type="application/json" id="civ-data">).*?(</script>)', lambda m: m[1] + text + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
            dev = pages_draw_test.browser(self)
            pages_draw_test.opened(dev, page.as_uri(), width)
            return dev.evaluate(look)

        seen = drawn(said)
        self.assertEqual(seen["says"], "Its empire at turn 100: more Production a turn, from 70 to 110; less science a turn, from 60 to 40; no clear change in cities (6.0).")
        self.assertEqual(seen["panels"], [["Cities", "The average: 6.0 \u2192 6.0", True], ["Science a turn", "The average: 60 \u2192 40", False],
                                          ["Production a turn", "The average: 70 \u2192 110", False]])
        low, high = [round(v) for v in said["economy"]["production100"][-1][3:5]]
        self.assertEqual(seen["tips"][-1], f"110: Week of Dec 21. Production a turn at turn 100: 95% range {low}\u2013{high}, from 70 games at every level and against every mod.")
        self.assertEqual(seen["table"][:2], [["Week of", "At turn 100", "Games", "The average", "95% range"],
                                             ["Dec 21", "Cities", "70", "6.0", "\u2013".join("%.1f" % v for v in said["economy"]["cities100"][-1][3:5])]])
        for width in (390, 320):
            self.assertLessEqual(drawn(said, width)["past"], 0, width)
        # A record from before the figures, or with too few of them, has none.
        self.assertFalse(drawn({**said, "economy": {}})["shown"])

    def test_whether_civvis_gets_stronger_is_said_and_drawn_for_each_set_of_victories(self):
        def week(day, played, won, kind, diplomatic=False):
            return [{"day": day, "set": kind, "level": 8, "mod": "", "aim": "science", "won": i < won, "diplomatic": diplomatic} for i in range(played)]

        games = week("2026-11-02", 300, 6, "on") + week("2026-11-16", 200, 60, "on", True) + week("2026-12-14", 60, 30, "on", True) + week("2026-12-21", 9, 5, "on", True)
        games += week("2026-11-16", 200, 20, "off") + week("2026-12-14", 60, 7, "off")
        said = getting_stronger.stronger(games)

        def drawn(stronger, width=1280):
            page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-stronger-")) / "index.html"
            self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
            text = json.dumps({**self.record(), "stronger": stronger})
            page.write_text(re.sub(r'(<script type="application/json" id="civ-data">).*?(</script>)', lambda m: m[1] + text + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
            dev = pages_draw_test.browser(self)
            pages_draw_test.opened(dev, page.as_uri(), width)
            return dev.evaluate("""(() => { const box = document.getElementById("civ-stronger");
              return { shown: !box.hidden, says: document.getElementById("civ-stronger-says").textContent,
                panels: [...box.querySelectorAll(".civ-gap-panel")].map((fig) => ({ name: fig.querySelector(".civ-gap-name").textContent, key: fig.querySelector(".civ-gap-key").textContent,
                  luck: !!fig.querySelector(".is-luck"), ticks: [...fig.querySelectorAll(".tick")].map((n) => n.textContent), at: [...fig.querySelectorAll(".dot")].map((n) => Number(n.getAttribute("cx"))),
                  tips: [...fig.querySelectorAll(".hit")].map((n) => n.getAttribute("aria-label")), moved: fig.querySelector(".civ-gap-key b").title })),
                table: [...box.querySelectorAll("table tr")].map((tr) => [...tr.children].map((td) => td.textContent)),
                past: document.documentElement.scrollWidth - document.documentElement.clientWidth }; })()""")

        seen = drawn(said)
        self.assertTrue(seen["shown"])
        on, off = [[round(at[2]) for at in said["sets"][name]] for name in ("on", "off")]
        self.assertEqual(seen["says"], f"With every victory allowed, yes: it would win {on[-1]}% of Lv 8 Deity games, up from {on[0]}% in the week of Nov 2. "
                         "94% of the 101 games it won with every victory allowed, at any level, were Diplomatic victories. "
                         f"With the Diplomatic victory off, no clear change: it would win {off[-1]}%.")
        first, second = seen["panels"]
        self.assertEqual((first["name"], second["name"]), ("Every victory allowed", "Diplomatic victory off"))
        self.assertEqual((first["key"], first["luck"], second["luck"]), (f"Would win: {on[0]}% \u2192 {on[-1]}%", False, True))
        # One axis and one scale for both: a week stands at the same place in
        # each, and the second's first week is not at the left.
        self.assertEqual(first["ticks"][:5], second["ticks"][:5])
        self.assertEqual(first["at"][1:], second["at"])
        self.assertEqual((first["ticks"][3:], second["ticks"][5]), (["Nov 2", "Nov 16", "Dec 14\u201321"], "Dec 14"))
        self.assertEqual(first["moved"], "The week of Nov 2 and the weeks of Dec 14\u201321.")
        low, high = [round(v) for v in said["sets"]["on"][-1][3:5]]
        self.assertEqual(first["tips"][-1], f"{on[-1]}%: Weeks of Dec 14\u201321. Every victory allowed: 95% range {low}\u2013{high}%. It won 35 of 69 games, at every level and against every mod.")
        self.assertEqual(seen["table"][:2], [["Week of", "Victories allowed", "Games", "Won", "Of the same games", "95% range"],
                                             ["Dec 14\u201321", "Every victory allowed", "69", "35", f"{on[-1]}%", f"{low}\u2013{high}%"]])
        for width in (390, 320):
            self.assertLessEqual(drawn(said, width)["past"], 0, width)
        self.assertFalse(drawn(None)["shown"])
        # One week of games says so.
        few = drawn(getting_stronger.stronger(games[:200]))
        self.assertEqual((few["shown"], few["says"], few["panels"]), (True, "200 games since November 2, 2026: too few to compare one week with another.", []))
        # Weaker, and with no set that moved up.
        fell = getting_stronger.stronger(week("2026-11-02", 200, 100, "on") + week("2026-11-09", 200, 20, "on"))
        self.assertRegex(drawn(fell)["says"], r"^With every victory allowed, weaker: it would win 10% of Lv 8 Deity games, down from 50% in the week of Nov 2\.$")

    def test_the_leaders_that_win_are_ranked_by_how_often_and_how(self):
        def drawn(beat, width=1280):
            page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-beat-")) / "index.html"
            self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
            text = json.dumps({**self.record(), "rival_winners": beat})
            page.write_text(re.sub(r'(<script type="application/json" id="civ-data">).*?(</script>)', lambda m: m[1] + text + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
            dev = pages_draw_test.browser(self)
            pages_draw_test.opened(dev, page.as_uri(), width)
            return dev.evaluate("""(() => { const box = document.getElementById("civ-beat"), at = (n) => n.getBoundingClientRect();
              return { shown: !box.hidden, says: document.getElementById("civ-beat-says").textContent, key: document.getElementById("civ-beat-key").textContent,
                lots: [...box.querySelectorAll(".beat-lot")].map((n) => n.textContent), over: document.getElementById("civ-beat-over").textContent,
                rows: [...box.querySelectorAll(".beat-row")].map((row) => { const track = row.querySelector(".beat-track"), t = at(track), of = (n) => [(at(n).left - t.left) / t.width, at(n).width / t.width];
                  return { name: row.firstChild.textContent, value: row.querySelector("b").textContent, tip: track.getAttribute("aria-label"),
                    bars: [...track.querySelectorAll("i:not(.beat-range)")].map((n) => [n.style.getPropertyValue("--ink"), ...of(n)]), range: of(track.querySelector(".beat-range")), all: of(track.querySelector(".beat-all"))[0],
                    clash: at(row.firstChild).right > at(row.querySelector("b")).left && at(row.firstChild).bottom > at(row.querySelector("b")).top + 1 && at(row.firstChild).top < at(row.querySelector("b")).bottom - 1 }; }),
                table: (() => { const fold = box.querySelector("details"); fold.open = true; return [...box.querySelectorAll("table tr")].map((tr) => [...tr.children].map((td) => td.textContent)); })(),
                past: document.documentElement.scrollWidth - document.documentElement.clientWidth }; })()""")
        row = lambda i, rate, how, clear=0: ["Civ " + str(i), "Civ " + str(i) + ", Leader", 100, [rate, max(0, rate - 5), rate + 10], how, clear]  # noqa: E731
        beat = {"all": 18.0, "fewest": 50, "met": 77, "games": 1505, "kinds": [90, 6, 0, 0, 0, 4], "rows": [
            row(0, 40.0, [30, 6, 0, 0, 0, 4], 1), *(row(i, 30.0 - i, [30 - i, 0, 0, 0, 0, 0]) for i in range(1, 18)), row(18, 0.0, [0] * 6, 1)]}
        seen = drawn(beat)
        self.assertTrue(seen["shown"])
        self.assertEqual(seen["says"], "Civ 0 won 40% of its games, Civ 18 none. Rivals win mostly by Science.")
        self.assertEqual(seen["key"], "Science90%Culture6.0%Score4.0%")
        self.assertEqual(seen["lots"], ["Win most", "Win least"])
        self.assertEqual([one["name"] for one in seen["rows"]], ["Civ " + str(i) for i in (*range(10), *range(14, 19))])
        # The bar is the share it won, cut by how, on one scale for them all.
        first = seen["rows"][0]
        self.assertEqual([ink for ink, _, _ in first["bars"]], ["var(--v-science)", "var(--v-culture)", "var(--v-score)"])
        for (_, start, wide), (at, long) in zip(first["bars"], ((0, 30), (30, 6), (36, 4))):
            self.assertAlmostEqual(start, at / 50, delta=0.004)
            self.assertAlmostEqual(wide, long / 50, delta=0.004)
        for one, asked in zip(seen["rows"], [beat["rows"][i] for i in (*range(10), *range(14, 19))]):
            rate, low, high = asked[3]
            self.assertAlmostEqual(sum(wide for _, _, wide in one["bars"]), rate / 50, delta=0.006)
            self.assertAlmostEqual(one["range"][0], low / 50, delta=0.004)
            self.assertAlmostEqual(one["range"][1], (high - low) / 50, delta=0.004)
            self.assertAlmostEqual(one["all"], 18 / 50, delta=0.004)
        self.assertEqual(first["tip"], "Civ 0, Leader: won 40% (35% to 50%) of 100 games: 30 by Science, 6 by Culture, 4 by Score.")
        self.assertEqual((first["value"], seen["rows"][-1]["value"]), ("40% of 100", "0% of 100"))
        self.assertEqual(seen["table"][0], ["Leader", "Games", "Won", "95% range", "Science", "Culture", "Score"])
        self.assertEqual(len(seen["table"]), 20)
        self.assertEqual(seen["table"][1], ["Civ 0, Leader \u2605", "100", "40%", "35%\u201350%", "30", "6", "4"])
        self.assertIn("1,505 Deity games that ended in a victory", seen["over"])
        for width in (390, 320):
            seen = drawn({**beat, "rows": [["France (Catherine de Medici)", *one[1:]] for one in beat["rows"]]}, width)
            self.assertLessEqual(seen["past"], 0, width)
            self.assertFalse(any(one["clash"] for one in seen["rows"]), width)
        few = drawn({**beat, "rows": beat["rows"][:7]})
        self.assertEqual((few["lots"], len(few["rows"])), (["Every leader"], 7))
        none = drawn({**beat, "rows": []})
        self.assertEqual((none["shown"], none["says"], none["rows"]), (True, "No leader has sat in 50 games yet.", []))
        self.assertFalse(drawn(None)["shown"])

    def test_the_ai_mods_are_set_beside_the_game_s_own_ai(self):
        def drawn(mods, width=1280):
            page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-mods-")) / "index.html"
            self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
            text = json.dumps({**self.record(), "ai_mods": mods})
            page.write_text(re.sub(r'(<script type="application/json" id="civ-data">).*?(</script>)', lambda m: m[1] + text + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
            dev = pages_draw_test.browser(self)
            pages_draw_test.opened(dev, page.as_uri(), width)
            return dev.evaluate("""(() => ({
              shown: !document.getElementById("civ-mods").hidden, says: document.getElementById("civ-mods-says").textContent, over: document.getElementById("civ-mods-over").textContent,
              panels: [...document.querySelectorAll("#civ-mods-grid > div")].map((box) => ({ name: box.querySelector(".mod-name").textContent,
                rows: [...box.querySelectorAll(".mod-row")].map((row) => { const track = row.querySelector(".scr-track"), wide = track.getBoundingClientRect(), value = row.querySelector(".car-value");
                  const mid = (n) => { const r = n.getBoundingClientRect(); return ((r.left + r.right) / 2 - wide.left) / wide.width; };
                  return { name: row.querySelector(".scr-name").textContent, value: value.textContent, look: row.className.replace("car-row mod-row", "").trim(), tip: track.getAttribute("aria-label"),
                    dot: track.querySelector("em") && mid(track.querySelector("em")), bar: track.querySelector("u") && track.querySelector("u").getBoundingClientRect().width / wide.width,
                    cut: value.scrollWidth - value.clientWidth, share: wide.width / row.getBoundingClientRect().width }; }) })),
              ladder: document.getElementById("civ-mods-levels").offsetHeight > 0 && [...document.querySelectorAll("#civ-mods-ladder .lvl-row")].map((row) => { const track = row.querySelector(".lvl-track");
                const mid = (n) => { const r = n.getBoundingClientRect(); return (r.left + r.right) / 2; }, box = track.getBoundingClientRect(), at = (which) => [...track.querySelectorAll(which)].map(mid);
                return { name: row.querySelector(".scr-name").textContent, value: row.querySelector(".lvl-value").textContent, look: row.className.replace("lvl-row", "").trim(), above: row.querySelector(".scr-name").getBoundingClientRect().bottom <= box.top + 1, beside: row.querySelector(".scr-name").getBoundingClientRect().right <= box.left, tip: track.getAttribute("aria-label"), lines: at("i"), dots: at("b"),
                  said: [...track.querySelectorAll("b")].map((n) => n.textContent).join(""), inside: [...track.querySelectorAll("b")].every((n) => { const r = n.getBoundingClientRect(); return r.left >= box.left - 1 && r.right <= box.right + 1; }) }; }),
              wide: document.documentElement.scrollWidth - document.documentElement.clientWidth }))()""")
        mods = {"since": "2026-12-06", "to": "2026-12-24", "measures": ["won", "eliminated", "invaded", "cities", "army", "techs"], "mods": [
            {"name": "RHAI v5.222 Beta", "games": 116, "gaps": [[-30, 14, 71, 93, 22, 52], [36, 15, 71, 93, 46, 10], [29, 25, 70, 93, 71, 42], [3.2, 0.5, 66, 85, 7.9, 4.7], [967, 222, 42, 46, 1578, 611], [2, 1.9, 56, 70, 39.7, 37.7]]},
            {"name": "AI+ (2019-03-15)", "games": 129, "gaps": [[36, 11, 69, 210, 76, 40], [-8, 10, 69, 210, 3, 11], [-17, 16, 67, 209, 29, 46], [0.02, 0.3, 52, 192, 4.7, 4.68], None, [-4.6, 1.1, 67, 203, 33, 37.6]]}]}
        seen = drawn(mods)
        # Invasions and technologies are over their own range, not over that of
        # twelve compared at once, and the sentence leaves them out.
        self.assertEqual(seen["says"], "RHAI v5.222 Beta is harder to beat, by 30 points: it settles more cities, builds a bigger army and eliminates CIVVIS more often. "
                                       "AI+ (2019-03-15) is easier to beat, by 36 points.")
        self.assertEqual(seen["over"], "Games begun Dec 6 to Dec 24: RHAI v5.222 Beta, 116; AI+ (2019-03-15), 129.")
        mods_section = PAGE.split('id="civ-mods"', 1)[1].split("</section>", 1)[0]
        self.assertIn("standard RomanHoliday&#8217;s AI Rework / RHAI builds add AI bonuses; Fair removes them", mods_section)
        self.assertIn("pre-v13", mods_section)
        self.assertIn("before v13+ embedded the full CIVVIS engine", mods_section)
        self.assertIn('href="../elo-rankings/"', mods_section)
        self.assertIn('href="../../battle-civvis-ai-in-civ-6/"', mods_section)
        self.assertEqual([(panel["name"], [row["value"] for row in panel["rows"]]) for panel in seen["panels"]], [
            ("Games CIVVIS wins points", ["\u221230", "+36"]), ("CIVVIS eliminated points", ["+36", "\u22128"]), ("CIVVIS invaded by turn 100 points", ["+29", "\u221217"]),
            ("Most cities a rival has, turn 50", ["+3.2", "0.0"]), ("Strongest rival army, turn 100", ["+158%", "\u2013"]), ("Most technologies a rival has, turn 100", ["+2.0", "\u22124.6"])])
        # Fewer wins are worse for CIVVIS, and more of anything a rival has.
        self.assertEqual([[row["look"] for row in panel["rows"]] for panel in seen["panels"]],
                         [["is-worse", "is-better"], ["is-worse", ""], ["is-worse", "is-better"], ["is-worse", ""], ["is-worse", ""], ["is-worse", "is-better"]])
        self.assertEqual([row["tip"] for row in seen["panels"][0]["rows"]], [
            "\u221230 points (\u221244 to \u221216): RHAI v5.222 Beta: 22% over 71 games; Civilization VI\u2019s own AI, 52% over 93.",
            "+36 points (+25 to +47): AI+ (2019-03-15): 76% over 69 games; Civilization VI\u2019s own AI, 40% over 210."])
        self.assertTrue(seen["panels"][4]["rows"][0]["tip"].startswith("+158% (+122% to +195%): RHAI v5.222 Beta: 1,578 over 42 games"))
        self.assertTrue(seen["panels"][4]["rows"][1]["tip"].startswith("Too few games: AI+ (2019-03-15), strongest rival army, turn 100: too few games"))
        # Each panel has one scale, nought in its middle.
        first, second = seen["panels"][0]["rows"]
        self.assertAlmostEqual((first["dot"] - 0.5) / (second["dot"] - 0.5), -30 / 36, delta=0.03)
        self.assertAlmostEqual(first["bar"] / second["bar"], 14 / 11, delta=0.05)
        for width in (1280, 390, 320):
            seen = drawn(mods, width)
            self.assertLessEqual(seen["wide"], 0, width)
            for row in (row for panel in seen["panels"] for row in panel["rows"]):
                self.assertLessEqual(row["cut"], 0, (width, row["name"], row["value"]))
                self.assertGreater(row["share"], 0.3, width)
        # None that is clear, too few of any, and no mod at all.
        level = {**mods, "mods": [{**mod, "gaps": [[1, 9, 40, 40, 41, 40]] * 6} for mod in mods["mods"]]}
        self.assertEqual(drawn(level)["says"], "No mod is clearly harder to beat.")
        self.assertFalse(drawn(mods)["ladder"], "no mod's levels are known")
        # With them, what each is worth stands first, on the levels of the
        # game's own AI: a mod two harder has its Lv 4 on the line of Lv 6.
        worth = {**mods, "plain": 238, "mods": [{**mods["mods"][0], "levels": [2.0, 0.61]}, {**mods["mods"][1], "levels": [-2.24, 0.67]}, {**mods["mods"][1], "name": "Even", "levels": [0.04, 0.5]}]}
        for width in (1280, 320):
            seen = drawn(worth, width)
            self.assertEqual([(row["name"], row["value"], row["look"], row["said"]) for row in seen["ladder"]], [
                ("Civilization VI\u2019s own AI", "", "", "45678"), ("RHAI v5.222 Beta", "+2.0+1.4 to +2.6", "is-worse", "45678"),
                ("AI+ (2019-03-15)", "\u22122.2\u22122.9 to \u22121.6", "is-better", "45678"), ("Even", "0.0\u22120.5 to +0.5", "", "45678")])
            lines = seen["ladder"][0]["lines"]
            for row, above in zip(seen["ladder"], (0, 2.0, -2.24, 0.04)):
                self.assertTrue(row["inside"], (width, row["name"]))
                # A name under its row would read as the next one's.
                self.assertTrue(row["beside"] if width > 520 else row["above"], (width, row["name"]))
                self.assertAlmostEqual((row["dots"][0] - lines[0]) / (lines[1] - lines[0]), above, delta=0.06)
                self.assertEqual([round(x) for x in row["lines"]], [round(x) for x in lines])
            self.assertLessEqual(seen["wide"], 0)
        self.assertEqual(seen["ladder"][1]["tip"], "+2.0 levels (+1.4 to +2.6): RHAI v5.222 Beta, 116 games, beside Civilization VI\u2019s own AI, 238: Lv 4 Prince is as hard as its Lv 6.0, and Lv 8 Deity harder than its Lv 8.")
        self.assertTrue(seen["ladder"][2]["tip"].endswith("Lv 4 Prince is easier than its Lv 4, and Lv 8 Deity as hard as its Lv 5.8."))
        self.assertTrue(seen["says"].startswith("RHAI v5.222 Beta plays 2.0 levels above Civilization VI\u2019s own AI: it settles more cities, builds a bigger army and eliminates CIVVIS more often."))
        pair = {**worth, "mods": worth["mods"][:2]}
        self.assertTrue(drawn(pair)["says"].endswith("more often. AI+ (2019-03-15) plays 2.2 levels below it."))
        self.assertTrue(drawn({**pair, "mods": [level["mods"][0], pair["mods"][1]]})["says"].endswith("harder to beat. AI+ (2019-03-15) plays 2.2 levels below Civilization VI\u2019s own AI."))
        thin = drawn({**mods, "mods": [{**mod, "gaps": [None] * 6} for mod in mods["mods"]]})
        self.assertEqual((thin["says"], {row["value"] for panel in thin["panels"] for row in panel["rows"]}), ("Too few games to say yet.", {"\u2013"}))
        self.assertFalse(drawn(None)["shown"])

    def test_a_victory_s_win_rate_stands_beside_its_own_weeks_par(self):
        # On 2026-12-22 the list put Diplomatic first, at its weeks' own rate,
        # and Score and Domination last at 0%, tried in weeks that won
        # three games in a thousand.
        for width in (1440, 320):
            seen = self.read(width)
            self.assertEqual(seen["says"], "Above par: Religious; below: Culture. Score cannot be judged: almost nothing was won in its weeks.")
            # Par is each game at the rate of its week and setting: Science's
            # fifty are ten at 0%, twenty at 35% and twenty at 10%.
            self.assertEqual([row[:2] for row in seen["rows"]], [
                ["Religious", "60%(40)par 35%"], ["Science", "18%(50)par 18%"], ["Culture", "10%(40)par 35%"], ["Score", "0%(30)par 0%"]], width)
            top = next(top for top in (10, 20, 30, 40, 50, 60, 80, 100) if top >= wilson(24, 40)[1] - 0.5)
            for (_, _, bar, par), (won, level) in zip(seen["rows"], ((60, 35), (18, 18), (10, 35), (0, 0))):
                self.assertAlmostEqual(bar, won / top, delta=0.02)
                self.assertAlmostEqual(par, level / top, delta=0.02)
            self.assertLessEqual(seen["page"][0], seen["page"][1], width)
        # With the Diplomatic victory off alone, the Science seat's twenty
        # are all there is of their week.
        off = self.read(diplo="off")
        self.assertEqual((off["says"], [row[:2] for row in off["rows"]]),
                         ("No victory is above or below par beyond luck.", [["Science", "10%(20)par 10%"]]))
        self.assertEqual(self.dev.console, [])

    def test_wins_are_drawn_apart_for_each_diplomatic_setting(self):
        # Together they read "1% \u2192 40%", over weeks that ran from every game
        # with it on to most with it off.
        lines = self.read()["lines"]
        self.assertEqual(lines["CIVVIS won"], ["Every victory: 0% \u2192 35%", "Diplomatic off: 10% \u2192 60%"])
        # One setting picked is one line.
        lines = self.read(diplo="on")["lines"]
        self.assertEqual(lines["CIVVIS won"], ["Share of the games: 0% \u2192 35%"])

    def test_the_space_race_is_our_science_victories_against_a_rivals(self):
        # "How the games ended" set our wins of any kind, most of them
        # Diplomatic, against a rival's Science victories alone.
        science = [row for row in self.record()["games"]["rows"] if row[4] == 1]
        ours, lost, built, launched = (sum(1 for row in science if hit(row)) for hit in (
            lambda row: row[2] and row[9] == 1, lambda row: row[7] > 0, lambda row: row[5] > 0, lambda row: row[8] > 0))
        self.assertEqual((len(science), sum(row[2] for row in science), ours, launched), (50, 9, 3, 3))
        seen = self.read()
        self.assertEqual(self.dev.evaluate("document.getElementById('civ-space-says').textContent"),
                         f"Of 50 games, a rival won the space race in {lost} and CIVVIS in 3. It finished a Spaceport in {built} and launched the last stage in 3.")
        self.assertEqual(self.dev.evaluate("""(() => {
          const panel = [...document.querySelectorAll("#civ-space-grid .civ-gap-panel")][0];
          return [panel.querySelector(".civ-gap-name").textContent, [...panel.querySelectorAll(".bar-value")].map((n) => n.textContent),
            [...panel.querySelectorAll(".bar")].map((n) => n.getAttribute("fill")), [...panel.querySelectorAll(".hit")].map((n) => n.dataset.tipText.split(",")[0])]; })()"""), [
            "How far the space race got", [f"{round(100 * n / 50)}%" for n in (built, launched, ours, lost)],
            ["#3987e5", "#3987e5", "#3987e5", "#d95926"],
            ["How far the space race got: CIVVIS finished a Spaceport", "How far the space race got: CIVVIS launched the Exoplanet Expedition",
             "How far the space race got: CIVVIS won with a Science victory", "How far the space race got: a rival won with a Science victory"]])
        week = [row for row in science if row[3] // 7 == 1]
        share = lambda rows, hit: math.floor(100 * sum(1 for row in rows if hit(row)) / len(rows) + 0.5)
        first = [row for row in science if row[3] // 7 == 0]
        self.assertEqual(seen["lines"]["Won with a Science victory"], [
            f"By CIVVIS: 0% \u2192 {share(week, lambda row: row[2] and row[9] == 1)}%",
            f"By a rival: {share(first, lambda row: row[7] > 0)}% \u2192 {share(week, lambda row: row[7] > 0)}%"])
        self.assertEqual(self.dev.console, [])


class TheVictoriesOn(VictoriesRead):
    """Games with the Religious victory off as well as the Diplomatic, which
    `diplo` calls 0 like those with the Diplomatic alone off."""

    #: (week, `victories_on`, victory aimed for, games, won, our cities at
    #: turn 50, the best rival's). In each week the Diplomatic victory was off:
    #: with the Religious on, half were won, ahead in cities and aiming at a
    #: Religious victory; with it off too none was, behind and aiming at Culture.
    PLAYED = [(0, 2, 4, 20, 10, 6, 4), (0, 3, 2, 20, 0, 3, 6), (1, 2, 4, 20, 10, 6, 4), (1, 3, 2, 20, 0, 3, 6), (1, 1, 0, 5, 3, 4, 4)]

    @classmethod
    def record(cls) -> dict:
        rows = [[8, int(rules == 1), int(i < won), 7 * week + i % 7, aim, ours, theirs, rules]
                for week, rules, aim, games, won, ours, theirs in cls.PLAYED for i in range(games)]
        return {"games": {"fields": ["level", "diplo", "won", "day", "victory", "cities50", "rival_cities50", "victories_on"],
                          "first": "2026-11-02", "names": [], "screens": [], "rows": rows, "finished": {"8": len(rows)},
                          "level": 8, "targets": ["Science", "Culture", "Diplomatic", "Religious", "Domination", "Score"]},
                "self_play": None}

    def test_a_victory_s_win_rate_stands_beside_its_own_weeks_par(self):
        # Together each par would be 25%: Religious above, Culture below.
        seen = self.read()
        self.assertEqual([row[:2] for row in seen["rows"]], [["Religious", "50%(40)par 50%"], ["Culture", "0%(40)par 0%"]])
        self.assertEqual(seen["says"], "No victory is above or below par beyond luck. Culture cannot be judged: almost nothing was won in its weeks.")
        self.assertEqual(self.dev.console, [])

    def test_wins_are_drawn_apart_for_each_diplomatic_setting(self):
        # Five games with every victory on are too few for a line.
        self.assertEqual(self.read()["lines"]["CIVVIS won"], ["Diplomatic off: 50% \u2192 50%", "Religious off too: 0% \u2192 0%"])

    def test_the_diplomatic_victory_off_is_not_picked_with_the_religious_off_too(self):
        # "Off" was both to 2026-12-22: the forty games won 25%, a rate no
        # game here was played at.
        for diplo, won, aimed in (("off", "50%", "Religious"), ("religion_off", "0%", "Culture")):
            seen = self.read(diplo=diplo)
            self.assertEqual(seen["lines"]["CIVVIS won"], [f"Share of the games: {won} \u2192 {won}"], diplo)
            self.assertEqual([row[0] for row in seen["rows"]], [aimed], diplo)
            self.assertIn("40 games against Lv 8 Deity AI", self.dev.evaluate("document.getElementById('rnd-civ-counted').textContent"), diplo)

    def test_a_bar_of_wins_has_its_par_across_it(self):
        self.read()
        drawn = json.loads(self.dev.evaluate("""(() => { const panel = [...document.querySelectorAll("#civ-gap-grid .civ-gap-panel")].find((p) => p.querySelector(".bar"));
          const at = (node) => node.getBoundingClientRect(), zero = at(panel.querySelectorAll(".grid")[0]).top;
          return JSON.stringify({ key: panel.querySelector(".civ-gap-key").textContent,
            bars: [...panel.querySelectorAll(".bar")].map((b) => Math.round(zero - at(b).top)), pars: [...panel.querySelectorAll(".bar-par")].map((b) => Math.round(zero - at(b).top)),
            tips: [...panel.querySelectorAll(".hit")].map((h) => h.dataset.tipValue + " " + h.dataset.tipText.slice(h.dataset.tipText.indexOf("over "))) }); })()"""))
        self.assertTrue(drawn["key"].endswith("Par"), drawn["key"])
        # Behind won 0% beside 0%, ahead 50% beside 50%, and neither is the
        # 25% of both; the five games level have a tip and no line.
        self.assertEqual(len(drawn["tips"]), 3)
        self.assertEqual(len(drawn["pars"]), 2)
        self.assertAlmostEqual(drawn["pars"][0], 0, delta=1)
        self.assertAlmostEqual(drawn["pars"][1], max(drawn["bars"][0], drawn["bars"][-1]), delta=1)
        self.assertIn("Par 50%: the win rate of the same weeks\u2019 games with the same victories allowed and aimed for.", drawn["tips"][-1])
        self.assertIn("over 5 games", drawn["tips"][1])


class TheRivalsPicked(unittest.TestCase):
    """The games against AI mods, asked for by a pick (2026-12-24): most live
    games were against one and no chart here counted them. Served, as the
    page asks for them in a file."""

    #: Thirty Deity games against Civilization VI's own AI, ten of them won,
    #: to November 11, and forty against two mods, thirty won, from December 1,
    #: each of these dealt an arm of a live screen.
    FIELDS = ["level", "diplo", "victories_on", "victory", "won", "day", "cities50", "rival_cities50", "screen", "arm"]
    OWN = [[8, 1, 1, 1, int(i < 10), i % 10, 5, 6, 0, -1] for i in range(30)]
    MODS = [[8, 1, 1, 1, int(i < 30), 29 + i % 10, 3, 9, 1, i // 2 % 2, 1 + 2 * (i % 2)] for i in range(40)]

    @classmethod
    def setUpClass(cls):
        import civs_page
        cls.stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-unreviewed-rivals-"))
        cls.asked, cls.lost, cls.chrome = [], False, None
        made = {"games": {"fields": cls.FIELDS, "first": "2026-11-02", "names": [], "screens": [], "rows": cls.OWN, "finished": {"8": 30}, "level": 8,
                          "targets": ["Science"], "modded": {"fields": [*cls.FIELDS, "rival_mod"], "first": "2026-11-02", "rows": cls.MODS, "screens": ["free-shot-is-taken"],
                                                             "mods": ["Mod One", "Mod Two", "Mod Three"], "finished": {"8": 41}, "newest": {"8": 38}}},
                "self_play": None}
        slot, beside = civs_page.set_apart(made, PAGE)
        (cls.stage / "index.html").write_text(civs_page.fill(PAGE, slot), encoding="utf-8")
        # The file is a publish newer than the page: a field more, first, and
        # a first day a day earlier.
        newer = {**beside, "fields": ["launches", *beside["fields"]], "first": "2026-11-01",
                 "rows": civs_page.packed({"games": {**beside, "rows": [[0, *(value + 1 if at == cls.FIELDS.index("day") else value for at, value in enumerate(row))]
                                                                    for row in cls.MODS]}}, PAGE)["games"]["rows"]}
        (cls.stage / civs_page.MODS_FILE).write_text(json.dumps(newer), encoding="utf-8")

        class Site(http.server.SimpleHTTPRequestHandler):
            def do_GET(self):
                name = self.path.split("?")[0].lstrip("/")
                cls.asked.append(name)
                if cls.lost and name == civs_page.MODS_FILE:
                    self.send_error(404)
                else:
                    super().do_GET()

            def end_headers(self):
                # Or one test's file answers the next one's page.
                self.send_header("Cache-Control", "no-store")
                super().end_headers()

            def log_message(self, *_):
                pass

        cls.site = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Site, directory=str(cls.stage)))
        threading.Thread(target=cls.site.serve_forever, daemon=True).start()
        cls.address = f"http://127.0.0.1:{cls.site.server_address[1]}/"
        with contextlib.suppress(unittest.SkipTest):  # without a Chrome each test says so itself
            cls.dev = pages_draw_test.browser(cls)
            cls.dev.call("Emulation.setDeviceMetricsOverride", {"width": 1440, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
            cls.chrome = True

    @classmethod
    def tearDownClass(cls):
        cls.site.shutdown()
        cls.site.server_close()
        shutil.rmtree(cls.stage, ignore_errors=True)

    def opened(self, lost: bool = False) -> None:
        if not self.chrome:
            self.skipTest("Chrome is not installed")
        type(self).lost = lost
        pages_draw_test.opened(self.dev, self.address, 1440)
        self.until("document.getElementById('rnd-civ-counted').textContent")
        self.asked.clear()

    def until(self, script: str) -> None:
        deadline = time.time() + 20
        while not self.dev.evaluate(f"Boolean({script})"):
            self.assertLess(time.time(), deadline, script)
            time.sleep(0.02)

    def press(self, value: str) -> None:
        self.dev.evaluate(f"document.querySelector('#rnd-civ-f-rivals [data-value=\"{value}\"]').click()")

    def seen(self) -> dict:
        return self.dev.evaluate("""(() => { const at = (id) => document.getElementById(id);
          return { said: at("rnd-civ-counted").textContent.trim(), shown: !at("rnd-civ-rivals").hidden, note: at("rnd-civ-modded").hidden ? "" : at("rnd-civ-mods").textContent,
                   picked: at("rnd-civ-f-rivals").querySelector('[aria-pressed="true"]').dataset.value, waits: at("rnd-civ-part").hasAttribute("aria-busy"),
                   aim: at("civ-victories").textContent.replace(/\\s+/g, " "), dealt: at("civ-screens-grid").textContent }; })()""")

    def test_a_pick_fetches_the_games_against_mods_and_draws_them_alone(self):
        self.opened()
        first = self.seen()
        self.assertTrue(first["shown"])
        self.assertEqual((first["picked"], first["note"]), ("own", ""))
        self.assertEqual(first["said"], "30 games against Lv 8 Deity AI \u00b7 Nov 2\u201311, none since except against AI mods \u00b7 CIVVIS won 10 (33%)")
        self.assertIn("33%(30)", first["aim"])
        self.assertEqual(first["dealt"], "")
        self.press("mods")
        self.until("document.getElementById('rnd-civ-counted').textContent.startsWith('40 games against')")
        then = self.seen()
        # Read by the file's own fields and first day; its left-out game too.
        self.assertTrue(then["said"].startswith("40 games against Lv 8 Deity AI mods \u00b7 Dec 1\u201310 \u00b7 CIVVIS won 30 (75%)"), then["said"])
        self.assertEqual((then["picked"], then["waits"], then["note"]), ("mods", False, "Mod One and Mod Three"))
        self.assertIn("75%(40)", then["aim"])
        self.assertIn("Free shot is taken", then["dealt"])
        self.assertIn("20 games off, 20 on", then["dealt"])
        # Once: a pick back and forth asks for nothing more.
        self.press("own")
        self.assertEqual(self.seen()["said"], first["said"])
        self.press("mods")
        self.assertEqual(self.seen()["said"], then["said"])
        self.assertEqual(self.asked.count("mods.json"), 1)

    def test_a_hand_on_its_way_to_the_pick_asks_already(self):
        self.opened()
        self.dev.evaluate("document.getElementById('rnd-civ-rivals').dispatchEvent(new PointerEvent('pointerenter'))")
        deadline = time.time() + 20
        while "mods.json" not in self.asked:
            self.assertLess(time.time(), deadline)
            time.sleep(0.02)
        self.assertEqual(self.seen()["picked"], "own")

    def test_a_file_that_does_not_arrive_is_said_and_asked_for_again(self):
        self.opened(lost=True)
        self.press("mods")
        self.until("document.getElementById('rnd-civ-counted').textContent.includes('did not arrive')")
        seen = self.seen()
        self.assertTrue(seen["said"].startswith("The games against AI mods did not arrive: pick them once more. 30 games against Lv 8 Deity AI \u00b7"), seen["said"])
        self.assertEqual((seen["picked"], seen["waits"]), ("own", False))
        type(self).lost = False
        self.press("mods")
        self.until("document.getElementById('rnd-civ-counted').textContent.startsWith('40 games against')")

    def test_a_page_with_no_such_game_offers_no_pick(self):
        self.assertIn('id="rnd-civ-rivals" hidden>', PAGE)
        self.assertIn("rivalsBox.hidden = !MOD_FILE.rest;", PAGE)

    def test_a_par_leaves_the_mod_out_and_a_comparison_keeps_it_in(self):
        # A week holds a game or two against each mod, too few for a par; and
        # a change week by week must not be one of the mods dealt.
        self.assertIn('const parOf = parAmong((r) => sameWeekAnyMod(r) + "/" + r[VICTORY]), parOfAnyAim = parAmong(sameWeekAnyMod);', PAGE)
        self.assertIn('const sameWeek = (r) => sameWeekAnyMod(r) + "/" + (r[MOD] || 0);', PAGE)
        self.assertIn('const kindOf = (r) => r[DIPLO] + "/" + r[RULES] + "/" + r[VICTORY] + "/" + (r[MOD] || 0);', PAGE)


class Drawn(InChrome):
    """The small charts of the games' weeks, drawn in a browser."""

    #: Three weeks from Monday 2026-11-02: thirty games, twenty, then four.
    #: The last alone holds what a turn-100 mark of growth reads.
    #: Science at turn 100 stands at about 21% in the first, 41% in the second.
    FIELDS = ["level", "diplo", "won", "day", "ended", "invaded", "cities50", "rival_cities50", "capped100", "short100", "science100"]

    @classmethod
    def record(cls) -> dict:
        rows = []
        for week, games in enumerate((30, 20, 4)):
            for i in range(games):
                level_or_ahead = i % 5 == 0
                rows.append([8, 1, int(i % 4 == 0), 7 * week + i % 7, 0, 30 if i % 3 == 0 else 0,
                             5 if level_or_ahead else 3, 5 if i % 10 else 4,
                             40 if week == 2 else -1, 20 if week == 2 else -1,
                             20 * (week + 1) + i % 3 if week < 2 else -1])
        cls.rows = rows
        return {"games": {"fields": cls.FIELDS, "first": "2026-11-02", "names": [], "screens": [], "rows": rows,
                          "finished": {"8": len(rows)}, "level": 8, "targets": []}, "self_play": None}

    def panels(self, width: int) -> dict:
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Emulation.setDeviceMetricsOverride",
                      {"width": width, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
        self.dev.call("Page.navigate", {"url": self.address})
        ready = ("document.readyState === 'complete' && !document.querySelector('html.drawing') && location.href === %s && "
                 "!!document.querySelector('#civ-gap-grid .civ-gap-panel')" % json.dumps(self.address))
        deadline = time.time() + 20
        while time.time() < deadline:
            try:
                if self.dev.evaluate(ready):
                    return {panel["name"]: panel for panel in self.dev.evaluate(PANELS)}
            except Exception:  # noqa: BLE001 - the page may be between two documents
                pass
            time.sleep(0.1)
        self.fail(f"the page never drew its panels ({self.dev.console[-5:]})")

    def test_the_list_of_charts_is_folded_and_takes_you_to_one(self):
        # Open, its thirty links were 915px of a phone before the first chart.
        self.panels(390)
        seen = self.dev.evaluate("""(() => { const list = document.getElementById("rnd-toc"), tall = list.getBoundingClientRect().height, links = [...list.querySelectorAll("a")];
          list.open = true;
          links.at(-1).click();
          return { tall, open: list.open, said: list.querySelector("summary").textContent, links: links.length, lost: links.filter((a) => !document.querySelector(a.getAttribute("href"))).length, at: location.hash }; })()""")
        self.assertLess(seen["tall"], 60)
        self.assertGreater(seen["links"], 1)
        self.assertEqual((seen["open"], seen["said"], seen["lost"]), (False, f"Jump to one of {seen['links']} charts", 0))
        self.assertTrue(seen["at"].startswith("#"), seen)

    def test_the_list_is_by_question_and_leaves_out_what_is_not_drawn(self):
        self.panels(390)
        seen = self.dev.evaluate("""(() => ({
          groups: [...document.querySelectorAll("#rnd-toc nav > div")].map((box) => [box.querySelector("b").textContent, [...box.querySelectorAll("a")].map((a) => [a.getAttribute("href").slice(1), a.textContent])]),
          drawn: [...document.querySelectorAll("#random-moved section.res-section[id]")].filter((sec) => !sec.closest("[hidden]")).map((sec) => sec.id) }))()""")
        listed = [id_ for _, links in seen["groups"] for id_, _ in links]
        self.assertEqual(sorted(listed), sorted(seen["drawn"]))
        self.assertNotIn("civ-clock", listed)
        groups = {name: dict(links) for name, links in seen["groups"]}
        self.assertNotIn("More", groups)
        self.assertEqual(groups["What wins?"]["civ-victories"], "Wins, by the victory aimed for")
        # Half of them ended in "week by week".
        self.assertEqual(groups["Against the best rival"]["civ-gap"], "The early gap")
        self.assertTrue(all(links for links in groups.values()))

    def test_axis_figures_stand_smaller_than_the_title_at_every_width(self):
        # A panel is drawn 320 wide and stretched to its column: in two
        # columns its axis figures stood 15px tall under a 12.5px title.
        for width in (1440, 1024, 768, 390):
            for panel in self.panels(width).values():
                if panel["tall"] is not None:
                    self.assertLessEqual(panel["tall"], panel["title"] + 0.1, (width, panel["name"]))
                    self.assertGreaterEqual(panel["tall"], 8.5, (width, panel["name"]))
        self.assertEqual(self.dev.console, [])

    def test_a_bar_says_its_games_and_its_range_on_a_scale_that_fits(self):
        bars = self.panels(1440)["Won, by CIVVIS’s cities against the biggest rival’s at turn 50"]
        won = lambda rows: (sum(row[2] for row in rows), len(rows))
        lead = [(row, row[6] - row[7]) for row in self.rows]
        bands = [won([row for row, by in lead if keep(by)]) for keep in (
            lambda by: by < -1, lambda by: by == -1, lambda by: by == 0, lambda by: by > 0)]
        held = [(wins, games) for wins, games in bands if games]
        self.assertEqual(bars["values"], [f"{math.floor(100 * wins / games + 0.5)}%" for wins, games in held])
        self.assertIn("Games", bars["ticks"])
        for _, games in held:
            self.assertIn(str(games), bars["ticks"])
        # The scale is the least that holds each range over ten games.
        sure = [wilson(wins, games) for wins, games in held if games >= 10]
        self.assertTrue(sure)
        most = max([high for _, high in sure] + [100 * wins / games for wins, games in held if games < 10])
        top = next(top for top in (10, 20, 30, 40, 50, 60, 80, 100) if top >= most - 0.5)
        self.assertIn(f"{top}%", bars["ticks"])
        for (low, high), drawn in zip(sure, bars["bars"]):
            self.assertAlmostEqual(drawn[0], low / top, delta=0.01)
            self.assertAlmostEqual(drawn[1], high / top, delta=0.01)
        self.assertEqual(len(bars["bars"]), len(sure))

    #: Every fold open, and the frame after it, when a box has been measured.
    SETTLED = """document.querySelectorAll("details").forEach((fold) => { fold.open = true; });
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(done, 50))));"""
    #: A box's hidden pixels, whether its table is laid out down, and each
    #: row's figures in sight, by the name they stand under.
    TABLE = """(box) => [box.scrollWidth - box.clientWidth, box.classList.contains("is-stacked"),
        [...box.querySelectorAll("tbody tr")].map((row) => [...row.cells].filter((cell) => cell.offsetWidth)
            .map((cell) => [cell.dataset.group || "", cell.dataset.label || "", cell.textContent]))]"""

    def test_a_table_too_wide_for_the_window_is_laid_out_down(self):
        # Until 2026-12-22 a phone had 148 to 1,197 px of each of seventeen
        # tables off its edge, and a desktop some of five.
        heads = ["Week of", "Games", "Won", "Cities at 50", "Rival at 50", "Invaded before 50", "Capped at 100", "Short at 100"]
        for width in (390, 1440):
            self.panels(width)
            hidden, stacked, rows = json.loads(self.dev.evaluate(f"""(async () => {{ {self.SETTLED}
                return JSON.stringify(({self.TABLE})(document.getElementById("civ-gap-figures"))); }})()"""))
            self.assertLessEqual(hidden, 1, width)
            self.assertEqual(stacked, width == 390, width)
            # The newest week first. No game here has a science mark, and on
            # a phone what there is no figure for is not a line.
            newest = rows[0]
            self.assertEqual(newest[0][2], "Nov 16", width)
            self.assertEqual(newest[1][2], "4", width)
            if width == 390:
                self.assertEqual([name for _, name, _ in newest], ["", *heads[1:]])
                self.assertNotIn("\u2013", [figure for *_, figure in newest])
            else:
                self.assertIn("\u2013", [figure for *_, figure in newest])
        self.assertEqual(self.dev.console, [])

    def test_a_table_in_a_closed_fold_is_measured_when_it_opens(self):
        # Sixteen of the page's eighteen tables are in a closed "How it is
        # counted". Each was measured at every change of level, and the page
        # laid out again for each: 60% of the change, 100 ms on a slow phone.
        self.panels(390)
        read, stacked = self.dev.evaluate("""(async () => {
            const settled = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(done, 50))));
            const box = document.getElementById("civ-gap-figures"), fold = box.closest("details");
            fold.open = false;
            await settled();
            const own = Object.getOwnPropertyDescriptor(Element.prototype, "clientWidth"), read = [];
            Object.defineProperty(Element.prototype, "clientWidth", { configurable: true, get() {
                if (this.classList.contains("rnd-fit") && this.closest("details:not([open])")) read.push(this.id);
                return own.get.call(this);
            } });
            const table = box.querySelector("table").cloneNode(true);
            table.querySelectorAll("[data-label]").forEach((cell) => delete cell.dataset.label);
            box.classList.remove("is-stacked");
            box.replaceChildren(table);
            await settled();
            const shut = box.classList.contains("is-stacked");
            fold.open = true;
            await settled();
            Object.defineProperty(Element.prototype, "clientWidth", own);
            return [read, [shut, box.classList.contains("is-stacked"), box.scrollWidth - box.clientWidth <= 1, !!table.querySelector("[data-label]")]];
        })()""")
        self.assertEqual(read, [])
        self.assertEqual(stacked, [False, True, True, True])
        self.assertEqual(self.dev.console, [])

    def test_a_table_s_grouped_columns_open_a_line_with_their_heading(self):
        # The figures' table has two heads, one over the other; a figure that
        # comes after the box was measured is measured again.
        self.panels(390)
        hidden, stacked, rows = json.loads(self.dev.evaluate(f"""(async () => {{ {self.SETTLED}
            const table = document.getElementById("res-summary"), box = table.closest(".res-scroll");
            for (let at = box; at; at = at.parentElement) at.hidden = false;
            const row = table.tBodies[0].insertRow();
            for (const text of ["Science", "634", "73.5%", "619", "186", "15", "190", "\u2014", "55.0%", "210", "\u2014"]) row.insertCell().textContent = text;
            {self.SETTLED}
            return JSON.stringify(({self.TABLE})(box)); }})()"""))
        self.assertLessEqual(hidden, 1)
        self.assertTrue(stacked)
        self.assertEqual([[group, name] for group, name, _ in rows[0]], [
            ["", ""], ["CIVVIS vs Lv 8 Deity AI", "Games"], ["", "Share"], ["", "Deity AI won"], ["", "Median turn"], ["", "CIVVIS won"], ["", "Median turn"],
            # Its own first figure is one there is nothing to say of.
            ["CIVVIS self-play", "Share"], ["", "Median turn"]])

    def test_a_thin_week_is_counted_with_the_week_before_it(self):
        # Until 2026-12-22 it was a faint dot off the line, and the newest
        # games counted for nothing until their week had ten.
        won = self.panels(1440)["CIVVIS won"]
        weeks = [[row for row in self.rows if row[3] // 7 in held] for held in ((0,), (1, 2))]
        sure = [wilson(sum(row[2] for row in week), len(week)) for week in weeks]
        self.assertEqual((won["dots"], len(won["ranges"])), (2, 2))
        top = max(int(tick[:-1]) for tick in won["ticks"] if tick.endswith("%"))
        for (low, high), drawn in zip(sure, won["ranges"]):
            self.assertAlmostEqual(drawn[0], low / top, delta=0.01)
            self.assertAlmostEqual(drawn[1], high / top, delta=0.01)
        # The scale is the points': the four games alone reach past 60%.
        self.assertGreater(wilson(1, 4)[1], 60)
        self.assertLess(top, 60)

    def test_weeks_are_joined_from_what_each_was_made_of(self):
        self.panels(1440)
        made = PAGE[PAGE.index("    const mean = (xs) =>"):PAGE.index("    const weekly = () => {")]
        line = PAGE[PAGE.index("    const rangeOf = (value, n) =>"):PAGE.index("    // One small chart: `series` are")]
        said = self.dev.evaluate("(() => { const FEW = 10;" + made + line + """
          const week = (i, k, month = "Dec") => ({ monday: 7 * i, label: month + " " + (1 + 7 * i), k });
          const of = (n, v) => Array.from({ length: n }, () => v);
          const read = (weeks, ranged) => points(weeks, "k", ranged).map((p) => [p.weeks, p.label, Math.round(10 * p.fig[0]) / 10, p.fig[1]]);
          return {
            median: read([week(0, middle(of(20, 5))), week(1, middle(of(3, 9))), week(2, middle(of(4, 9)))]),
            share: read([week(0, [10, 20]), week(1, [50, 4])], true),
            pooled: read([week(0, pooled(10, 100, 12)), week(1, pooled(9, 10, 5))]),
            oldest: read([week(0, [100, 2], "Nov"), week(1, [10, 30])], true),
            apart: read([week(0, [0, 26]), week(5, [100, 2])], true),
            count: read([week(0, [31, 30]), week(1, [2, 3])]),
            alone: read([week(0, [40, 4])], true) };
        })()""")
        self.assertEqual(said, {
            # The middle of all 27 readings, not of the weeks' two figures.
            "median": [["Dec 1\u201315", "Dec 1", 5, 27]],
            "share": [["Dec 1\u20138", "Dec 1", 16.7, 24]],
            # Nineteen things of 110, over the seventeen games.
            "pooled": [["Dec 1\u20138", "Dec 1", 17.3, 17]],
            # The oldest has no week before it, and joins the one after.
            "oldest": [["Nov 1\u2013Dec 8", "Dec 8", 15.6, 32]],
            # Five weeks apart is not one stretch of games.
            "apart": [["Dec 1", "Dec 1", 0, 26], ["Dec 36", "Dec 36", 100, 2]],
            # Games a day do not add up.
            "count": [["Dec 1", "Dec 1", 31, 30], ["Dec 8", "Dec 8", 2, 3]],
            "alone": [["Dec 1", "Dec 1", 40, 4]]})

    def test_a_change_holds_among_games_alike_or_is_grey(self):
        # A week's games are a mix, and the mix moves: "90% \u2192 67%" of the
        # Deity Religious seat's games had a religion by turn 35, and with
        # every victory allowed the share had held.
        self.panels(1440)
        made = PAGE[PAGE.index("    const mean = (xs) =>"):PAGE.index("    const weekly = () => {")]
        line = PAGE[PAGE.index("    const rangeOf = (value, n) =>"):PAGE.index("    // One small chart: `series` are")]
        said = self.dev.evaluate("(() => { const FEW = 10, [DIPLO, RULES, VICTORY, DAY, READ, MOD] = [0, 1, 2, 3, 4, 5], GAMES = { first: '2026-12-07' };"
                                 " const day = String, isoDay = (iso) => Date.parse(iso) / 864e5;" + made + line + """
          // `n` games of a kind in a week, `hit` of them with the mark.
          const kind = (diplo, aim, week, n, hit) => Array.from({ length: n }, (_, i) => [diplo, diplo ? 1 : 2, aim, 7 * week, i < hit ? 1 : 0]);
          const share = (rs) => ({ k: [100 * rs.filter((r) => r[READ]).length / rs.length, rs.length] });
          const spreadOut = (centre, n, diplo, week) => Array.from({ length: n }, (_, i) => [diplo, 1, 1, 7 * week, centre + i % 5]);
          const is = (rows, made, ranged) => { const weeks = weekByWeek(rows, made), at = points(weeks, "k", ranged);
            return [verdict(weeks, "k", ranged, at[0], at[at.length - 1]), ran(weeks, "k", ranged).clear, weeks.map((w) => w.games)]; };
          const medianOf = (rs) => ({ k: middle(rs.map((r) => r[READ])) }), meanOf = (rs) => ({ k: average(rs.map((r) => r[READ])) });
          return {
            // Nine in ten with every victory on and half with some off, both weeks.
            mix: is([...kind(1, 1, 0, 80, 72), ...kind(0, 1, 0, 20, 10), ...kind(1, 1, 1, 20, 18), ...kind(0, 1, 1, 80, 40)], share, true),
            // The victory aimed for is a kind too.
            aims: is([...kind(1, 1, 0, 80, 72), ...kind(1, 2, 0, 20, 10), ...kind(1, 1, 1, 20, 18), ...kind(1, 2, 1, 80, 40)], share, true),
            // Better in both kinds, under the same moving mix.
            clear: is([...kind(1, 1, 0, 50, 10), ...kind(0, 1, 0, 50, 5), ...kind(1, 1, 1, 50, 40), ...kind(0, 1, 1, 50, 30)], share, true),
            // Up over all, and down in each kind.
            turned: is([...kind(1, 1, 0, 10, 10), ...kind(0, 1, 0, 90, 27), ...kind(1, 1, 1, 90, 72), ...kind(0, 1, 1, 10, 1)], share, true),
            few: is([...kind(1, 1, 0, 60, 54), ...kind(0, 1, 1, 60, 20)], share, true),
            luck: is([...kind(1, 1, 0, 20, 10), ...kind(1, 1, 1, 20, 11)], share, true),
            bare: is([...kind(1, 1, 0, 20, 2), ...kind(1, 1, 1, 20, 19)], (rs) => ({ k: pooled(share(rs).k[0], 100, rs.length) }), false),
            median: is([...spreadOut(20, 40, 1, 0), ...spreadOut(40, 10, 0, 0), ...spreadOut(20, 10, 1, 1), ...spreadOut(40, 40, 0, 1)], medianOf, false),
            medianClear: is([...spreadOut(20, 40, 1, 0), ...spreadOut(40, 10, 0, 0), ...spreadOut(28, 10, 1, 1), ...spreadOut(48, 40, 0, 1)], medianOf, false),
            mean: is([...spreadOut(20, 40, 1, 0), ...spreadOut(40, 10, 0, 0), ...spreadOut(20, 10, 1, 1), ...spreadOut(40, 40, 0, 1)], meanOf, false),
            meanClear: is([...spreadOut(20, 40, 1, 0), ...spreadOut(40, 10, 0, 0), ...spreadOut(28, 10, 1, 1), ...spreadOut(48, 40, 0, 1)], meanOf, false) };
        })()""")
        self.assertEqual({name: found[:2] for name, found in said.items()}, {
            "mix": ["mix", False], "aims": ["mix", False], "clear": ["clear", True], "turned": ["mix", False], "few": ["few", False],
            "luck": ["luck", False], "bare": ["bare", True], "median": ["mix", False], "medianClear": ["clear", True],
            "mean": ["mix", False], "meanClear": ["clear", True]})
        self.assertEqual(said["mix"][2], [100, 100])

    def test_par_is_of_games_aimed_at_the_same_victory(self):
        # One week: the ten games aimed at the Religious victory won five and
        # the ten at Science none, so par is 50% and 0%, not 25%. The chart of
        # the aims themselves keeps the week's.
        self.panels(1440)
        source = PAGE[PAGE.index("    const sameWeekAnyMod = (r) => {"):PAGE.index("    const counted = () => {")]
        said = self.dev.evaluate("(() => { const [LEVEL, DIPLO, WON, DAY, VICTORY, RULES, MOD] = [0, 1, 2, 3, 4, 5, 6], isoDay = (iso) => Date.parse(iso) / 864e5;"
                                 " const add = (tally, key, won) => { const t = tally[key] || (tally[key] = [0, 0]); t[0] += 1; t[1] += won; };"
                                 " const GAMES = { first: '2026-12-07', rows: [4, 1].flatMap((aim) => Array.from({ length: 10 }, (_, i) => [8, 1, aim === 4 && i < 5 ? 1 : 0, 0, aim, 1])) };"
                                 " const FIRST = isoDay(GAMES.first), played = () => GAMES.rows;"
                                 + source + " return [GAMES.rows.slice(0, 10), GAMES.rows.slice(10)].map((rs) => [wonShare(rs).par, parOfAnyAim(rs[0])]); })()")
        self.assertEqual(said, [[50, 0.25], [0, 0.25]])
        self.assertEqual(PAGE.count("parOfAnyAim(r)"), 1)

    def test_all_won_is_not_below_a_par_of_all(self):
        # At Lv 4 CIVVIS won all 20 of its Religious games and the page said
        # "Below par: Religious.": the top of 20 of 20's range was rounded to a
        # hair under 100%, as it was for one count of games in four.
        self.panels(1440)
        ranged = PAGE[PAGE.index("    const rangeOf = (value, n) => {"):PAGE.index("    const ranging = (value, n)")]
        ends = self.dev.evaluate("(() => {" + ranged + " const off = []; for (let n = 1; n <= 2000; n++) if (rangeOf(100, n)[1] !== 100 || rangeOf(0, n)[0] !== 0) off.push(n);"
                                 " return [off.length, rangeOf(50, 20).map(Math.round), rangeOf(100, 20).map(Math.round), rangeOf(0, 20).map(Math.round)]; })()")
        self.assertEqual(ends, [0, [30, 70], [84, 100], [0, 16]])
        judged = PAGE[PAGE.index("    const named = (names) => (names.length < 2"):PAGE.index("    // ---- The early gap, week by week")]
        against = lambda rows: self.dev.evaluate("(() => { const FEW = 10;" + ranged + judged + f" return against({json.dumps(rows)}); }})()")
        self.assertEqual(against([["Religious", 20, 20, 20], ["Science", 35, 35, 34.9]]), "No victory is above or below par beyond luck.")
        self.assertEqual(against([["Religious", 20, 12, 20], ["Science", 40, 39, 20]]), "Above par: Science; below: Religious.")

    def test_a_share_of_a_few_new_games_is_said_as_a_count(self):
        # "It opened a war in 15% of its games" was three of the newest twenty.
        self.panels(1440)
        source = PAGE[PAGE.index("    const asCount = ("):PAGE.index("    // One small chart: `series` are")]
        said = self.dev.evaluate("(() => { const FEW = 10;" + source + " return [[15, 20, false], [15, 40, false], [80, 12, true]].map(([to, n, clear]) => inNewest({ to, fig: [to, n], clear })); })()")
        self.assertEqual(said, ["3 of its newest 20 games", "15% of its newest games", "80% of its newest games"])

    def test_the_weekly_charts_share_one_way_to_put_games_in_weeks(self):
        # Eleven copies of it stood here, and none knew what kinds of game a
        # week held.
        self.assertEqual(PAGE.count("d + 3) % 7") + PAGE.count("r[DAY] + 3) % 7"), 2)
        self.assertGreaterEqual(PAGE.count("weekByWeek(rows"), 11)

    def test_a_week_s_mean_and_median_have_their_ranges_too(self):
        # Only shares of the games had one, and a mean of eleven games read
        # as sure as one of three hundred.
        panels = self.panels(1440)
        cities = panels["Cities at turn 50"]
        # Two lines of two points, the first line first.
        self.assertEqual(len(cities["ranges"]), 4)
        for drawn, weeks in zip(cities["ranges"], ((0,), (1, 2))):
            held = [row[6] for row in self.rows if row[3] // 7 in weeks]
            mean, half = sum(held) / len(held), 1.96 * statistics.stdev(held) / math.sqrt(len(held))
            top = max(int(tick) for tick in cities["ticks"] if tick.isdigit())
            self.assertAlmostEqual(drawn[0], (mean - half) / top, delta=0.01)
            self.assertAlmostEqual(drawn[1], (mean + half) / top, delta=0.01)
        # A median's: thirty readings of 20 to 22, then twenty of 40 to 42.
        science = panels["Science at turn 100, share of the best rival\u2019s"]
        top = max(int(tick[:-1]) for tick in science["ticks"] if tick.endswith("%"))
        self.assertEqual(len(science["ranges"]), 2)
        for drawn, (low, high) in zip(science["ranges"], ((20, 22), (40, 42))):
            self.assertAlmostEqual(drawn[0], low / top, delta=0.01)
            self.assertAlmostEqual(drawn[1], high / top, delta=0.01)

    def test_science_is_told_apart_for_the_games_aiming_for_it(self):
        # One line of every game read 20% where the games aiming for Science
        # made 41% of the best rival's and the rest 18%, and it moved with how
        # many of each a week had. The same figures a seat, and another mix.
        self.panels(1440)
        source = PAGE[PAGE.index("    const weekly = () => {"):PAGE.index("    // The 95% range (Wilson's) of a share of games")]
        said = self.dev.evaluate("(() => { const [LEVEL, WON, DAY, VICTORY, SCIENCE] = [0, 1, 2, 3, 4], [CITIES, RIVAL, INVADED, CAPPED, SHORT] = [-1, -1, -1, -1, -1], SCIENCE_SEAT = 1;"
                                 " const pick = { games: 8 }, allowed = () => true, average = () => null, winning = () => ({});"
                                 " const middle = (xs) => (xs.length ? [[...xs].sort((a, b) => a - b)[xs.length >> 1], xs.length] : null);"
                                 " const weekByWeek = (rows, made) => [0, 1].map((week) => made(rows.filter((r) => r[DAY] === week)));"
                                 " const games = (n, week, aim, science) => Array.from({ length: n }, () => [8, 0, week, aim, science]);"
                                 " const GAMES = { rows: [...games(12, 0, 1, 40), ...games(3, 0, 4, 20), ...games(3, 1, 1, 40), ...games(12, 1, 4, 20)] }, played = () => GAMES.rows;"
                                 + source + " return weekly().map((w) => [w.science, w.others]); })()")
        self.assertEqual(said, [[[40, 12], [20, 3]], [[40, 3], [20, 12]]])

    def test_a_line_says_its_first_point_and_its_last(self):
        # The third week's four games are counted with the second's.
        panels = self.panels(1440)
        self.assertEqual(panels["Science at turn 100, share of the best rival\u2019s"]["moved"], [["21% \u2192 41%", ""]])
        # The same cities both weeks, and a share that moved by a game or two.
        self.assertEqual(panels["Cities at turn 50"]["moved"], [["3.4 \u2192 3.4", "is-luck"], ["4.9 \u2192 4.9", "is-luck"]])
        self.assertEqual(panels["CIVVIS won"]["moved"], [["27% \u2192 25%", "is-luck"]])
        self.assertEqual(panels["CIVVIS’s cities at turn 100 that cannot grow freely"]["moved"], [])

    def test_a_change_is_worded_once_and_judged_by_both_ranges(self):
        self.panels(1440)
        source = PAGE[PAGE.index("    const rangeOf = (value, n) =>"):PAGE.index("    // One small chart: `series` are")]
        said = self.dev.evaluate("(() => {" + source + """
          return [step("Turn 136", "Turn 116"), step("3.4 cities", "3.9 cities"), step("+1.5 a turn", "\u22122.0 a turn"),
            byLuck([10, 1000], [20, 1000], true), byLuck([10, 20], [20, 20], true), byLuck([20, 1000], [10, 1000], true),
            byLuck([5, 40, 4, 6], [8, 40, 7, 9], false), byLuck([5, 40, 3, 7], [6, 40, 4, 8], false),
            spread([5, 40], false)];
        })()""")
        self.assertEqual(said, ["Turn 136 \u2192 116", "3.4 \u2192 3.9", "+1.5 \u2192 \u22122.0", False, True, False, False, True, None])

    def test_too_few_weeks_for_a_line_are_said_in_words(self):
        # Four games in one week drew two dots in an empty chart.
        thin = self.panels(1440)["CIVVIS’s cities at turn 100 that cannot grow freely"]
        self.assertEqual(thin["dots"], 0)
        self.assertEqual(thin["thin"], "Housing-capped, the mean share: 40% in 4 games, Nov 16"
                         "Short of Amenities, the mean share: 20% in 4 games, Nov 16Too few games to draw a line.")



class CitiesSaid(InChrome):
    """How many cities win, and the change of a figure without a range."""

    FIELDS = ["level", "victory", "diplo", "won", "day", "ended", "cities50", "cities100"]

    @classmethod
    def record(cls) -> dict:
        # Two weeks, both seats: forty games each with nine cities, a quarter
        # won, and forty with four, a twentieth.
        rows = [[8, seat, 1, int(i % (4 if cities == 9 else 20) == 0), i % 14, 0, 3, cities]
                for seat in (1, 2) for cities in (9, 4) for i in range(40)]
        return {"games": {"fields": cls.FIELDS, "first": "2026-11-02", "names": [], "screens": [], "rows": rows,
                          "finished": {"8": len(rows)}, "level": 8, "targets": ["Science", "Religious"]}, "self_play": None}

    def test_the_answer_is_said_first_and_a_count_is_not_judged(self):
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Page.navigate", {"url": self.address})
        said, deadline = None, time.time() + 20
        while time.time() < deadline and not said:
            try:
                said = self.dev.evaluate("""!document.querySelector('html.drawing') && document.querySelector('#civ-volume-grid .civ-gap-key b') && [
                    document.getElementById('civ-cities-says').textContent,
                    ...new Set([...document.querySelectorAll('#civ-volume-grid .civ-gap-key b')].map((n) => n.className))]""")
            except Exception:  # noqa: BLE001 - the page may be between two documents
                pass
            time.sleep(0.1)
        self.assertEqual(said, ["With nine or more cities at turn 100, games aiming for Science won 25% and for Religion 25%;"
                                " with under five, 5% and 5%.", "is-bare"])


class TheRoad(InChrome):
    """The road to nine cities (2026-12-23): where the games holding so many
    cities at turn 50 stood at turn 100."""

    FIELDS = ["level", "victory", "diplo", "won", "day", "ended", "invaded", "cities50", "cities100"]

    @classmethod
    def record(cls) -> dict:
        rows = []

        def games(level: int, start: int, end: int, n: int, invaded: int = 0) -> None:
            rows.extend([level, 1, 1, 0, 3, 0, invaded, start, end] for _ in range(n))

        games(8, 4, 9, 15)
        games(8, 4, 7, 15)
        games(8, 4, 5, 10, invaded=60)
        games(8, 5, 9, 16)
        games(8, 5, 8, 4)
        # A game that ended before turn 100, and one with no turn-50 count.
        games(8, 4, -1, 30)
        games(8, -1, 9, 30)
        # Lv 7: as many invaded, and it cost them nothing.
        games(7, 4, 7, 20)
        games(7, 4, 7, 20, invaded=60)
        # Lv 6: an invasion before turn 50 is in the picture, not in its cost.
        games(6, 4, 7, 20)
        games(6, 4, 3, 20, invaded=30)
        # Lv 5: too few to say.
        games(5, 4, 14, 5)
        return {"games": {"fields": cls.FIELDS, "first": "2026-11-02", "names": [], "screens": [], "rows": rows,
                          "finished": {"8": 120}, "level": 8, "targets": ["Science"]}, "self_play": None}

    READ = """[...document.querySelectorAll('#civ-road .road-row:not(.is-head)')].length && [8, 7, 6, 5, 4].map((level) => {
      const button = document.querySelector(`#rnd-civ-f-games [data-value="${level}"]`);
      if (!button) return null;
      button.click();
      return { says: document.getElementById('civ-road-says').textContent, none: !document.getElementById('civ-road-none').hidden,
        heads: [...document.querySelectorAll('#civ-road .is-head .road-end')].map((n) => n.textContent + (n.classList.contains('is-nine') ? '|' : '')),
        rows: [...document.querySelectorAll('#civ-road .road-row:not(.is-head)')].map((row) => ({ name: [...row.querySelector('.road-name').childNodes].map((n) => n.textContent),
          cells: [...row.querySelectorAll('.road-cell')].map((n) => n.textContent + (n.classList.contains('is-median') ? '*' : '')), full: [...row.querySelectorAll('.road-cell')].map((n) => Number(n.style.getPropertyValue('--full'))),
          part: row.querySelector('.road-part').textContent, few: row.classList.contains('is-few'), tip: row.querySelectorAll('.road-cell')[7].dataset.tipValue + ' ' + row.querySelectorAll('.road-cell')[7].dataset.tipText })),
        figures: [...document.querySelectorAll('#civ-road-figures tbody tr')].map((tr) => [...tr.children].map((n) => n.textContent)) };
    })"""

    def test_each_start_is_a_row_of_where_its_games_stood(self):
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Page.navigate", {"url": self.address})
        seen, deadline = None, time.time() + 20
        while time.time() < deadline and not seen:
            with contextlib.suppress(Exception):  # the page may be between two documents
                seen = self.dev.evaluate(self.READ)
            time.sleep(0.1)
        deity, immortal, emperor, king, _ = seen
        self.assertEqual(deity["says"], "From four cities at turn 50, 38% of games reached nine by turn 100; from five, 80%."
                                        " The median game adds four in between; an invasion then costs 3.0.")
        self.assertEqual(deity["heads"], ["≤2", "3", "4", "5", "6", "7", "8", "9|", "10", "11", "12+"])
        five, four = deity["rows"]
        self.assertEqual([(row["name"], row["part"]) for row in (five, four)], [(["5", "20 games"], "80%"), (["4", "40 games"], "38%")])
        self.assertEqual(four["cells"], ["", "", "", "25", "", "38*", "", "38", "", "", ""])
        self.assertEqual(five["cells"], ["", "", "", "", "", "", "20", "80*", "", "", ""])
        # The shades of every row are on one scale.
        self.assertEqual((five["full"][7], round(four["full"][7], 2), four["full"][0]), (1, 0.47, 0))
        self.assertEqual(four["tip"], "38% 15 games of 40 with 4 at turn 50 held 9 at turn 100")
        self.assertEqual(deity["figures"], [["5", "20", "9", "80%", "80% of 20", "–", "0%"], ["4", "40", "7", "38%", "50% of 30", "0% of 10", "0%"]])
        # An invasion that cost nothing, or came before turn 50, is not told.
        self.assertEqual(immortal["says"], "From four cities at turn 50, 0% of games reached nine by turn 100. The median game adds three in between.")
        self.assertEqual(emperor["says"], "From four cities at turn 50, 0% of games reached nine by turn 100.")
        # Five games are drawn faint and answer nothing.
        self.assertEqual((king["says"], king["rows"][0]["few"], king["rows"][0]["cells"][-1]), ("", True, "100*"))


class DistrictsSaid(InChrome):
    """How many districts win (2026-12-23): the win rate with fewer and with
    more finished districts a city, held at the same number of cities."""

    FIELDS = ["level", "victory", "diplo", "won", "day", "ended", "cities50", "cities100", "districts100", "invaded", "production100", "spent_settler", "spent_military"]

    @classmethod
    def record(cls) -> dict:
        rows = []

        def games(level: int, cities: int, districts: int, n: int, won: int, invaded: int = 0, made: int = -1, settlers: int = -1, soldiers: int = -1) -> None:
            rows.extend([level, 1 + i % 2, 1, int(i < won), i % 14, 0, 3, cities, districts, invaded, *(v + i % 3 - 1 if v > 0 else v for v in (made, settlers, soldiers))]
                        for i in range(n))

        # Deity: at either size, two districts a city won 40% and one 10%.
        for cities in (4, 9):
            games(8, cities, cities, 40, 4, made=60, settlers=20, soldiers=25)
            games(8, cities, 2 * cities, 40, 16, made=90, settlers=10, soldiers=15)
        # Lv 7: the wide empires won more and held more districts, and at one
        # size the districts made no difference.
        for cities, fewer, more, rate in ((4, 80, 20, 0.05), (9, 20, 80, 0.4)):
            games(7, cities, cities, fewer, round(fewer * rate))
            games(7, cities, 2 * cities, more, round(more * rate))
        # Lv 5: a rival invaded most of the games with few districts, and it
        # is that which lost them and bought the soldiers.
        for invaded, fewer, more, rate, soldiers in ((60, 80, 20, 0.05, 40), (0, 20, 80, 0.4, 10)):
            games(5, 6, 6, fewer, round(fewer * rate), invaded, made=70, settlers=12, soldiers=soldiers)
            games(5, 6, 12, more, round(more * rate), invaded, made=70, settlers=12, soldiers=soldiers)
        # Lv 6: too few to say. A game with no reading is in no bar.
        games(6, 9, 18, 5, 5)
        games(6, 9, 9, 5, 0)
        games(8, 9, -1, 30, 30)
        return {"games": {"fields": cls.FIELDS, "first": "2026-11-02", "names": [], "screens": [], "rows": rows,
                          "finished": {"8": 190}, "level": 8, "targets": ["Science", "Religious"]}, "self_play": None}

    def test_what_else_set_them_apart_is_drawn_and_an_invasion_is_not_the_districts_doing(self):
        """2026-12-24: at the same number of cities the games with more
        districts made a third more Production, and the page did not say so.
        Their fewer soldiers were mostly their fewer invasions."""
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Page.navigate", {"url": self.address})
        seen, deadline = None, time.time() + 20
        while time.time() < deadline and not seen:
            with contextlib.suppress(Exception):  # the page may be between two documents
                seen = self.dev.evaluate("""document.querySelector('#civ-districts-grid svg') && [8, 5, 7].map((level) => {
                    document.querySelector(`#rnd-civ-f-games [data-value="${level}"]`).click();
                    const panel = [...document.querySelectorAll('#civ-districts-grid .civ-gap-panel')].find((fig) => fig.textContent.includes('What else set them apart'));
                    const bars = panel ? [...panel.querySelectorAll('.bar')].map((n) => Number(n.getAttribute('width'))) : [];
                    return [document.getElementById('civ-districts-says').textContent, panel && [...panel.querySelectorAll('.bar-value')].map((n) => n.textContent).join(' '),
                      bars.map((wide) => Math.round(wide)).join(' ')];
                  })""")
            time.sleep(0.1)
        said = "At the same number of cities, games with 1.5 or more districts a city at turn 100 won "
        self.assertEqual(seen, [
            # Production on a scale of its own, the two shares on one.
            [said + "40% and those with fewer 10%. With more districts they also made 90 Production a turn, not 60, and spent less of it on Settlers.",
             "60 90 20% 10% 25% 15%", "180 270 216 108 270 162"],
            [said + "23% and those with fewer 23%: too close to call.", "70 70 12% 12% 25% 25%", "270 270 129 129 270 270"],
            # No game says what it made: no panel.
            [said + "23% and those with fewer 23%: too close to call.", None, ""]])

    def test_the_answer_holds_the_number_of_cities(self):
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Page.navigate", {"url": self.address})
        seen, deadline = None, time.time() + 20
        while time.time() < deadline and not seen:
            with contextlib.suppress(Exception):  # the page may be between two documents
                seen = self.dev.evaluate("""document.querySelector('#civ-districts-grid svg') && [8, 7, 6].map((level) => {
                    document.querySelector(`#rnd-civ-f-games [data-value="${level}"]`).click();
                    return [document.getElementById('civ-districts-says').textContent,
                      [...document.querySelectorAll('#civ-districts-grid .civ-gap-panel:first-child .bar-value')].map((n) => n.textContent).join(' ')];
                  })""")
            time.sleep(0.1)
        self.assertEqual(seen, [
            ["At the same number of cities, games with 1.5 or more districts a city at turn 100 won 40% and those with fewer 10%."
             " With more districts they also made 90 Production a turn, not 60, and spent less of it on Settlers.", "10% 40% 10% 40%"],
            ["At the same number of cities, games with 1.5 or more districts a city at turn 100 won 23% and those with fewer 23%: too close to call.",
             "5% 5% 40% 40%"],
            ["At the same number of cities, do more districts win?", "0% 100%"]])

    def test_it_reads_only_fields_the_rows_carry(self):
        import civs_page

        script = PAGE[PAGE.index("// ---- How many districts win"):PAGE.index("// ---- Live screens, gene by gene")]
        self.assertIn('const DISTRICTS100 = F("districts100");', script)
        for field in self.FIELDS:
            self.assertIn(field, civs_page.FIELDS)


class Answered(InChrome):
    """Nine groups of small charts asked a question and left the answer to be
    found among up to seven of them. Each now says it, in its charts' own
    figures, and asks where the games picked are too few."""

    ASKED = {
        "gap": "Is CIVVIS closing on the best rival?", "statue": "Does CIVVIS get the Diplomatic points in time?",
        "faith": "Is CIVVIS\u2019s religion early, rich and spreading?", "makeup": "Where does CIVVIS’s science come from?",
        "research": "Does CIVVIS keep up in technologies?", "army": "Is CIVVIS\u2019s army big enough to keep rivals off?",
        "raids": "Does CIVVIS scout its rivals, and take what they leave open?",
        "volume": "Is each victory aimed for often enough to read?", "ends": "Who ends the games, and by which victory?"}
    FIELDS = ["level", "diplo", "won", "day", "religion", "invaded", "ended", "cities50", "rival_cities50", "science100", "victory",
              "statue_offered", "statue_built", "science_ours100", "cities100", "campuses100", "population100", "army50", "army100",
              "techs100", "rival_techs100", "techs150", "rival_techs150", "follow100", "met50", "seen100", "public100", "raid_wars", "raid_pillages"]
    SCI, CUL, DIP, REL, DOM = 1, 2, 3, 4, 5

    @classmethod
    def record(cls) -> dict:
        rows = []

        def games(n: int, level: int, week: int, seat: int, **marks) -> None:
            """`n` games of one kind; a mark may be a function of its place."""
            base = {"level": level, "day": 7 * week, "victory": seat, "diplo": 1, "won": 0, "ended": 0, "religion": 0}
            for i in range(n):
                row = {**base, **{key: value(i) if callable(value) else value for key, value in marks.items()}}
                rows.append([row.get(field, -1) for field in cls.FIELDS])

        read = {"rival_cities50": 5, "science100": lambda i: 20 + 20 * (i % 2), "statue_offered": 0, "statue_built": 0, "army50": 40, "army100": 50,
                "cities100": 6, "campuses100": 50, "population100": 36, "techs100": 26, "rival_techs100": 40, "techs150": 42, "rival_techs150": 60,
                "follow100": 3, "met50": 2, "seen100": 4, "public100": 8, "raid_wars": lambda i: i % 2, "raid_pillages": lambda i: int(i % 4 == 0)}
        first = {**read, "cities50": 3, "invaded": 0, "science_ours100": 50}
        later = {**read, "cities50": 4, "invaded": lambda i: 60 * (i % 2), "science_ours100": 70}
        games(20, 8, 0, cls.SCI, **first, ended=cls.SCI)
        games(20, 8, 0, cls.REL, **first, religion=30, won=1, ended=cls.REL)
        games(20, 8, 0, cls.REL, **first, ended=cls.SCI)
        games(20, 8, 2, cls.SCI, **{**later, "statue_built": lambda i: 150 * (i < 6)}, won=lambda i: int(i < 5), ended=cls.SCI)
        games(20, 8, 2, cls.REL, **later, religion=30, won=lambda i: int(i < 10), ended=lambda i: cls.DIP if i < 11 else cls.CUL)
        games(4, 8, 2, cls.DOM)
        # Lv 7: a religion came late to the record, and so did every win.
        games(20, 7, 0, cls.REL, **first, ended=cls.SCI)
        games(20, 7, 2, cls.REL, **later, religion=30, won=lambda i: i % 2, ended=lambda i: cls.REL if i % 2 else cls.SCI)
        games(12, 7, 2, cls.SCI, **{**later, "cities50": 6, "techs100": 30, "rival_techs100": 30, "techs150": 60}, ended=cls.SCI)
        # Lv 5: level at turn 100, and left behind by turn 150.
        games(12, 5, 2, cls.SCI, **{**later, "techs100": 30, "rival_techs100": 30}, ended=cls.SCI)
        games(5, 6, 2, cls.SCI, **later, ended=cls.SCI)
        # Lv 4: not played since the first week.
        games(20, 4, 0, cls.SCI, **first, won=1, ended=cls.SCI)
        return {"games": {"fields": cls.FIELDS, "first": "2026-11-02", "names": [], "screens": [], "rows": rows, "finished": {"8": 104}, "level": 8,
                          "targets": ["Science", "Culture", "Diplomatic", "Religious", "Domination", "Score"]}, "self_play": None}

    def said(self, level: int, width: int = 1440) -> dict:
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
        self.dev.call("Page.navigate", {"url": self.address})
        deadline = time.time() + 20
        while time.time() < deadline:
            with contextlib.suppress(Exception):  # the page may be between two documents
                if self.dev.evaluate("document.readyState === 'complete' && !document.querySelector('html.drawing') && !!document.querySelector('#rnd-civ-f-games [data-value=\"%d\"]')" % level):
                    # To another level and back: an answer is not left standing.
                    return self.dev.evaluate("""((level) => {
                        for (const one of [8, 6, level]) document.querySelector(`#rnd-civ-f-games [data-value="${one}"]`).click();
                        const says = (id) => document.getElementById("civ-" + id + "-says").textContent;
                        return { says: Object.fromEntries(%s.map((id) => [id, says(id)])),
                          lines: Object.fromEntries([...document.querySelectorAll("#civ-gap-grid .civ-gap-panel, #civ-army-grid .civ-gap-panel")].map((panel) =>
                            [panel.querySelector(".civ-gap-name").textContent, [...panel.querySelectorAll(".civ-gap-key b")].map((b) => b.textContent + (b.className ? " " + b.className : ""))])),
                          over: document.documentElement.scrollWidth - document.documentElement.clientWidth }; })(%d)""" % (json.dumps(list(self.ASKED)), level))
            time.sleep(0.1)
        self.fail(f"the page never drew its games ({self.dev.console[-5:]})")

    def test_the_question_is_in_the_page_and_the_answer_takes_its_place(self):
        for key, asks in self.ASKED.items():
            written = asks.replace("\u2019", "&#8217;")
            self.assertEqual(PAGE.count(f'<b class="civ-gap-says" id="civ-{key}-says">{written}</b>'), 1, key)
        for width in (1440, 320):
            seen = self.said(8, width)
            self.assertEqual(seen["says"], {
                "gap": "In cities, closing: 1.0 behind at turn 50, from 2.0. In science, no clear change: at turn 100 games aiming for it made 30% of the best rival\u2019s; the rest 30%.",
                "statue": "CIVVIS won 10 of 100 games with a Diplomatic victory. It built the Statue of Liberty in 6.",
                "faith": "CIVVIS has a religion by turn 35 in 100% of its newest games, from 50%. With one it won 75%, without 0%.",
                "makeup": "70 science a turn at turn 100, from 50: 6 cities, 50% with a Campus, 6.0 citizens each.",
                "research": "CIVVIS is behind: 26 technologies at turn 100 to the best met rival\u2019s 40, and 42 to 60 at turn 150.",
                "army": "CIVVIS\u2019s army is 50% of the strongest rival\u2019s at turn 100. Of the newest games not invaded by turn 50, 50% were by turn 99, from 0%.",
                "raids": "CIVVIS had seen 50% of its met rivals\u2019 cities by turn 100. It opened a war in 50% of its newest games and pillaged in 25%.",
                "volume": "Enough games to read, ten a week: Science (20 in the last two weeks) and Religious (20). Too few: Domination (4).",
                "ends": "Rivals won 63% of 104 games in the last 28 days, most often by a Science victory; CIVVIS 34%, most often by a Religious victory.",
            }, width)
            self.assertLessEqual(seen["over"], 0, width)
        # The figures are the ones the charts under them are labelled with.
        self.assertEqual(seen["lines"]["Science at turn 100, share of the best rival\u2019s"], ["30% \u2192 30% is-luck", "30% \u2192 30% is-luck"])
        self.assertEqual(seen["lines"]["Invaded in turns 50 to 99"], ["0% \u2192 50%"])
        self.assertEqual(self.dev.console, [])

    def test_a_difference_of_the_weeks_is_not_put_down_to_the_religion(self):
        # None of Lv 7's twenty without a religion was won, and neither was
        # any other game of their week.
        says = self.said(7)["says"]
        self.assertEqual(says["faith"], "CIVVIS has a religion by turn 35 in 100% of its newest games, from 0%.")
        self.assertEqual(says["research"], "CIVVIS keeps up: 30 technologies at turn 100 to the best met rival\u2019s 30, and 60 to 60 at turn 150.")
        self.assertEqual(self.said(5)["says"]["research"], "CIVVIS is behind: 30 technologies at turn 100 to the best met rival\u2019s 30, and 42 to 60 at turn 150.")
        self.assertEqual(says["volume"], "Enough games to read, ten a week: Religious (20 in the last two weeks). Too few: Science (12).")

    def test_no_pick_empties_every_chart(self):
        """Self-play was a pick until 2026-12-23, and fourteen charts then said
        its seats record none of their marks."""
        self.said(8)
        picks = "[...document.querySelectorAll('#rnd-civ-f-games button')].map((b) => b.textContent)"
        self.assertTrue(all(name.startswith("Lv ") for name in self.dev.evaluate(picks)), self.dev.evaluate(picks))
        self.assertNotIn("self-play seat records", PAGE)

    def test_a_level_not_played_of_late_is_not_called_the_last_days(self):
        # On December 23 "the last 28 days" of Lv 4 ended on the 13th.
        says = self.said(4)["says"]
        self.assertEqual(says["volume"], "Enough games to read, ten a week: Science (20 in the two weeks to Nov 2).")
        self.assertEqual(says["ends"], "CIVVIS won 100% of 20 games in the 28 days to Nov 2, most often by a Science victory; rivals 0%.")
        counted = "document.getElementById('rnd-civ-counted').textContent.split(' \u00b7 ')[1]"
        self.assertEqual(self.dev.evaluate(counted), "Nov 2, none since")
        self.said(5)
        self.assertEqual(self.dev.evaluate(counted), "Nov 16")

    def test_under_ten_games_the_question_stands(self):
        says = self.said(6)["says"]
        self.assertEqual({key: value for key, value in says.items() if key != "volume"}, {key: value for key, value in self.ASKED.items() if key != "volume"})
        self.assertEqual(says["volume"], "No victory is aimed for often enough to read, ten games a week: Science (5 in the last two weeks).")


class GameTimes(InChrome):
    """The games by how long they took and game time build by build: both
    stopped on 2026-11-21, at 92.6 s, for a month in which the simulator
    became some eighteen times faster."""

    @classmethod
    def record(cls) -> dict:
        return {"games": None, "self_play": None}

    @staticmethod
    def times(spread: bool) -> dict:
        def batch(began: str, middle: float) -> dict:
            return {"batch": began.replace("-", "") + "T184151Z-b41a", "began": began, "ended": began, "commit": "39c314e77", "games": 1044,
                    "p": [middle / 4, middle / 2, middle, middle * 2, middle * 4], "fastest": {"secs": middle / 5, "turn": 150, "victory": "science"},
                    "slowest": middle * 5, "turns": 200, "a_turn": middle / 200}

        batches = [batch("2026-11-15", 138.7), batch("2026-11-20", 138.2), batch("2026-11-21", 92.6)]
        window = lambda held: {"games": 1000 * len(held), "from": held[0]["began"], "to": held[-1]["ended"], "batches": [b["batch"] for b in held],
                               "p": held[-1]["p"], "spans": {"37": 400, "39": 600 * len(held)}, "slowest": 400.0}
        day = lambda taken, middle, workers: {"taken": taken, "games": 9000, "p": [middle - 1, middle, middle + 2], "turns": 200, "workers": workers, "build": "60eb43fec"}
        return {"batches": batches, "windows": {"latest": window(batches[-1:]), "7": window(batches[1:]), "all": window(batches)}, "taken": "2026-11-22",
                "spans_per_tenfold": 20, "path": None,
                "days": [day("2026-11-20T10:00", 40.0, 14), day("2026-12-09T22:07", 33.9, 14), day("2026-12-22T16:00", 5.0, 16)],
                "hour": {"taken": "2026-12-22", "games": 11105, "p": [3.8, 5.0, 6.4], "turns": 201, "workers": 16, "build": "60eb43fec",
                         # Four games an hour ran far past the hundredth-slowest.
                         **({"spans": {"23": 1105, "27": 9000, "32": 996, "90": 4}, "per_tenfold": 40} if spread else {})}}

    LOOK = """(() => { const at = (id) => document.getElementById(id), words = (box) => [...box.querySelectorAll("text")].map((t) => t.textContent);
      const plot = at("perf-batches-plot").firstChild, spans = at("perf-spans-plot").firstChild;
      return document.readyState !== "complete" || document.querySelector("html.drawing") || !location.href.endsWith("%s") || !plot || !spans ? null : {
        says: at("perf-batches-say").textContent, now: at("rnd-spans-now").textContent, counted: at("rnd-perf-counted").textContent,
        buttons: [...document.querySelectorAll("#rnd-perf-window button")].filter((b) => b.offsetWidth).map((b) => [b.textContent, b.getAttribute("aria-pressed")]),
        dots: plot.querySelectorAll("circle").length, runs: [...plot.querySelectorAll("path")].filter((p) => p.getAttribute("fill") === "none").length,
        words: words(plot), washes: plot.querySelectorAll("rect.res-hover").length,
        spans: words(spans), aria: spans.getAttribute("aria-label"), tail: at("perf-tail").hidden ? "" : at("perf-tail").textContent,
        rows: [...document.querySelectorAll("#perf-batches-table tbody tr")].map((row) => [...row.cells].map((cell) => cell.textContent)),
        wide: [document.documentElement.scrollWidth, document.documentElement.clientWidth] }; })()"""

    def look(self, spread: bool, width: int) -> dict:
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        import performance_page
        name = f"times-{int(spread)}-{width}.html"
        (self.stage / name).write_text(performance_page.fill(PAGE, self.times(spread)), encoding="utf-8")
        self.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
        self.dev.call("Page.navigate", {"url": (self.stage / name).as_uri()})
        deadline = time.time() + 20
        while time.time() < deadline:
            with contextlib.suppress(Exception):  # the page may be between two documents
                seen = self.dev.evaluate(self.LOOK % name)
                if seen:
                    return seen
            time.sleep(0.05)
        self.fail(f"the page never drew its game times ({self.dev.console[-5:]})")

    def test_where_the_steps_are_is_said_before_it_is_drawn(self):
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        import performance_page
        reading = {"taken": "2026-12-23", "built": "2026-12-23", "build": "17239ef221", "games": 24, "turns": 238.0, "steps": 1000, "bytes": 40000, "kept": 700, "saved": 300}
        path = {"setup": "6 players", "readings": [reading], "kinds": [{"kind": "move", "steps": 720, "kept": 420, "saved": 300}, {"kind": "end_turn", "steps": 280}]}
        page = self.stage / "steps.html"
        page.write_text(performance_page.fill(PAGE, {**self.times(True), "path": path}), encoding="utf-8")
        self.dev.call("Page.navigate", {"url": page.as_uri()})
        said, deadline = None, time.time() + 20
        while time.time() < deadline and not said:
            with contextlib.suppress(Exception):  # the page may be between two documents
                said = self.dev.evaluate("location.href.endsWith('steps.html') && document.querySelector('.perf-step-count') && document.getElementById('rnd-path-says').textContent")
            time.sleep(0.05)
        self.assertEqual(said, "One-hex moves are 72% of a game\u2019s steps. Taking each unit\u2019s walk as one step would save 30% of them all.")

    def test_what_each_ai_mod_adds_to_a_turn_is_drawn(self):
        def drawn(name: str, rivals: list) -> list:
            import performance_page
            page = self.stage / name
            page.write_text(performance_page.fill(PAGE, {**self.times(True), "turn": {"rivals": rivals, "rival_turns": 150}}), encoding="utf-8")
            self.dev.call("Page.navigate", {"url": page.as_uri()})
            deadline = time.time() + 20
            while time.time() < deadline:
                with contextlib.suppress(Exception):  # the page may be between two documents
                    said = self.dev.evaluate(f"""!location.href.endsWith({json.dumps(name)}) || document.readyState !== 'complete' ? '' : JSON.stringify([
                        document.getElementById('rnd-perf-rivals').offsetHeight > 0, document.getElementById('rnd-rivals-says').textContent,
                        [...document.querySelectorAll('#perf-rival-turns .perf-step-name')].map((n) => n.textContent), [...document.querySelectorAll('#perf-rival-turns .perf-step-count')].map((n) => n.textContent),
                        [...document.querySelectorAll('#perf-rival-turns .perf-step-track')].map((n) => [...n.children].map((i) => i.offsetWidth)), document.getElementById('rnd-rivals-note').textContent,
                        [...document.querySelectorAll('.rnd-index a, .rnd-toc a')].some((a) => a.hash === '#rnd-perf-rivals')])""")
                    if said:
                        return json.loads(said)
                time.sleep(0.05)
            self.fail(f"the page never drew ({self.dev.console[-5:]})")

        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        rival = lambda name, games, *parts: {"name": name, "games": games, "levels": [4, 8], "a_turn": list(parts)}
        # A phone too: the bars had 8px of 320 beside the names and figures.
        self.dev.call("Emulation.setDeviceMetricsOverride", {"width": 320, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
        shown, says, names, counts, bars, note, listed = drawn("rivals.html", [rival("", 49, 2.0, 0.5, 0.3), rival("Quick", 40, 2.1, 0.6, 0.31), rival("Slow", 45, 3.2, 1.0, 0.32)])
        self.assertTrue(shown and listed)
        self.assertEqual(says, "A turn against Slow takes 4.5\u00a0s, 61% longer than against Civilization VI’s own AI. CIVVIS decides in 0.30 to 0.32\u00a0s whoever it plays.")
        # The slowest first, and the mod-less AI beside them to measure from.
        self.assertEqual((names, counts), (["Slow", "Quick", "Civilization VI’s own AI"], ["4.5\u00a0s+61%", "3.0\u00a0s+8%", "2.8\u00a0sno mod"]))
        self.assertEqual([len(bar) for bar in bars], [3, 3, 3])
        self.assertGreater(sum(bars[0]), 1.5 * sum(bars[2]))
        self.assertGreater(sum(bars[0]), 200)
        self.assertIn("over turns 1 to 150", note)
        self.assertIn("each of Lv 4 to 8, the levels counting alike: 45 against Slow, 40 against Quick, 49 against Civilization VI’s own AI.", note)
        # Mods no slower than it say so, and with none there is no chart.
        self.assertTrue(drawn("alike.html", [rival("", 49, 2.0, 0.5, 0.3), rival("Quick", 40, 2.05, 0.5, 0.3)])[1]
                        .startswith("No mod makes a turn much longer than Civilization VI’s own AI does: 2.8\u00a0s. CIVVIS decides in 0.30\u00a0s"))
        self.assertFalse(drawn("alone.html", [rival("", 49, 2.0, 0.5, 0.3)])[0])

    def test_the_chart_runs_on_from_the_last_batch(self):
        # 305 is what a scrollbar that takes room leaves of 320.
        for width in (1440, 320, 305):
            seen = self.look(False, width)
            self.assertEqual(seen["says"], "The median game took 92.6 s on Nov 21 and 5.0 s on Dec 22.")
            # Three batches and the two hours after the last of them, two lines:
            # none joins a batch to an hour, played under another load.
            self.assertEqual((seen["dots"], seen["runs"]), (5, 2))
            self.assertIn("Batches, 7 at once", seen["words"])
            self.assertIn(("" if width < 400 else "Benchmark hours, ") + "14\u201316 at once", seen["words"])
            self.assertEqual([row[0] for row in seen["rows"]],
                             ["Dec 22, 16:00", "Dec 9, 22:07", "Nov 21, 18:41", "Nov 20, 18:41", "Nov 15, 18:41"])
            self.assertEqual(seen["rows"][0][1:], ["60eb43fec", "9,000", "\u2014", "4.0 s", "5.0 s", "7.0 s", "\u2014", "\u2014", "200 turns", "0.025 s"])
            self.assertLessEqual(seen["wide"][0], seen["wide"][1])

    def test_a_batch_is_never_called_the_latest_games(self):
        # No hour says how its games were spread: the newest batch, and what a
        # game takes now.
        seen = self.look(False, 1440)
        self.assertEqual(seen["buttons"], [["Newest batch", "true"], ["7 days of batches", "false"], ["Every batch", "false"]])
        self.assertEqual(seen["now"], "The newest batch is from Nov 21; a game now takes 5.0 s (Dec 22).")
        self.assertEqual(seen["washes"], 1)

    def test_it_opens_on_the_newest_hour_once_one_says_its_spread(self):
        for width in (1440, 320, 305):
            seen = self.look(True, width)
            self.assertEqual(seen["buttons"][0], ["Newest hour", "true"])
            self.assertEqual(len(seen["buttons"]), 4)
            self.assertEqual((seen["now"], seen["washes"]), ("", 0))
            self.assertEqual(seen["counted"], "11,105 games \u00b7 the benchmark hour of Dec 22 \u00b7 build 60eb43fec")
            # Three percentiles, those an hour keeps, and an axis held to its games.
            self.assertIn("p10 3.8 s, p50 5.0 s, p90 6.4 s.", seen["aria"])
            self.assertNotIn("p99", seen["spans"])
            # Forty spans to a tenfold, 32 the last with one game in a hundred,
            # and twice as long as that the end of the axis: 10^(45 / 40) s.
            self.assertIn("ran longer than 13.3 s", seen["tail"])
            self.assertTrue({"5 s", "10 s"} <= set(seen["spans"]), seen["spans"])
            self.assertEqual(seen["tail"].split(" ran ")[0], "4 games (<0.1%)")
            self.assertLessEqual(seen["wide"][0], seen["wide"][1])


class VictoryTiming(InChrome):
    """When each side's victories land. Until 2026-12-23 one line held
    CIVVIS's wins against the AI and the AI's own: at Deity 434 of its 442
    Science victories were the AI's, and 58 of its 59 Diplomatic ones ours."""

    @classmethod
    def record(cls) -> dict:
        return {"games": None, "self_play": None}

    @staticmethod
    def endings() -> dict:
        import research_page
        ai = {"day": "2026-12-20", "games": 100,
              "turns": {"science": {180: 30, 190: 28, 195: 2}, "diplomatic": {150: 10, 171: 20}, "culture": {120: 1, 168: 1}, "religious": {160: 8}},
              "won": {"science": {195: 2}, "diplomatic": {150: 10, 171: 20}, "religious": {160: 5}}}
        # Four Science wins in a thousand of self-play's come at turn 40: too
        # few to open every panel there.
        own = {"day": "2026-12-20", "games": 1000, "turns": {"science": {40: 4, 210: 996}}}
        return {"turns": 250, "victories": research_page.VICTORIES, "level": 8, "self_play_taken": "2026-12-20",
                "self_play": {"windows": {"7": research_page.window([own], 7)}},
                "levels": {"8": {"windows": {"30": research_page.window([ai], 30), "all": research_page.window([ai], None)}}}}

    LOOK = """(() => { const panels = [...document.querySelectorAll("#res-timing .res-panel")];
      return document.readyState !== "complete" || document.querySelector("html.drawing") || !location.href.endsWith("timing.html?%d") || panels.length < 6 ? null : {
        says: document.getElementById("res-each-says").textContent,
        panels: Object.fromEntries(panels.map((panel) => [panel.querySelector("h4").textContent, {
          facts: [...panel.querySelectorAll("dd")].map((line) => line.textContent),
          lines: [...panel.querySelectorAll('path[fill="none"]')].map((line) => Boolean(line.getAttribute("stroke-dasharray"))),
          marks: panel.querySelectorAll(".res-game").length, turns: [...panel.querySelectorAll("text")].map((label) => label.textContent).filter((said) => !said.endsWith("%%")) }])),
        table: [...document.querySelectorAll("#res-summary tbody tr")].map((row) => [...row.cells].slice(0, 7).map((cell) => cell.textContent)),
        wide: [document.documentElement.scrollWidth, document.documentElement.clientWidth] }; })()"""

    def look(self, width: int) -> dict:
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        import research_page
        page = self.stage / "timing.html"
        page.write_text(research_page.fill(PAGE, self.endings()), encoding="utf-8")
        self.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
        self.dev.call("Page.navigate", {"url": page.as_uri() + f"?{width}"})
        deadline = time.time() + 20
        while time.time() < deadline:
            with contextlib.suppress(Exception):  # the page may be between two documents
                seen = self.dev.evaluate(self.LOOK % width)
                if seen:
                    return seen
            time.sleep(0.05)
        self.fail(f"the page never drew its victories ({self.dev.console[-5:]})")

    def test_each_side_s_wins_are_its_own_line(self):
        for width in (1440, 320):
            seen = self.look(width)
            self.assertEqual(seen["says"], "Median turn of a win: CIVVIS Diplomatic 171; Deity AI Science 180.", width)
            science, diplomatic = seen["panels"]["Science"], seen["panels"]["Diplomatic"]
            self.assertEqual(science["facts"], ["CIVVIS won: 2 (2.0%) \u00b7 median turn 195", "Deity AI won: 58 (58%) \u00b7 median turn 180",
                                                "Self-play: 1,000 (100%) \u00b7 median turn 210"], width)
            # Self-play's line and the AI's, dashed; our two wins are two marks.
            self.assertEqual((science["lines"], science["marks"]), ([False, True], 2), width)
            self.assertEqual(diplomatic["facts"], ["CIVVIS won: 30 (30%) \u00b7 median turn 171", "Deity AI won: none in 100 games",
                                                   "Self-play: none in 1,000 games"], width)
            self.assertEqual((diplomatic["lines"], diplomatic["marks"]), ([False], 0), width)
            self.assertEqual(seen["panels"]["Score"]["facts"][0], "CIVVIS won: none in 100 games", width)
            self.assertLessEqual(seen["wide"][0], seen["wide"][1], width)

    def test_a_side_with_few_games_is_never_a_line(self):
        religious = self.look(1440)["panels"]["Religious"]
        # Five of ours and three of theirs, all on turn 160: four marks of a
        # turn's games at most, then the count in words.
        self.assertEqual((religious["lines"], religious["marks"]), ([], 7))
        self.assertEqual(religious["facts"][:2], ["CIVVIS won: 5 (5.0%) \u00b7 median turn 160", "Deity AI won: 3 (3.0%) \u00b7 median turn 160"])

    def test_the_panels_share_an_axis_that_opens_where_games_end(self):
        # The first marked game ended on turn 120; four games of self-play's
        # thousand on turn 40 do not empty half of every panel.
        panels = self.look(1440)["panels"]
        for name in ("Science", "Diplomatic", "Culture", "Religious"):
            self.assertEqual([turn for turn in panels[name]["turns"] if turn != "0"][0], "100", name)
            self.assertEqual(panels[name]["turns"][-1], "250", name)

    def test_the_table_s_medians_stand_by_the_side_they_are_of(self):
        rows = {row[0]: row[1:] for row in self.look(1440)["table"]}
        self.assertEqual(rows["Science"], ["60", "60.0%", "58", "180", "2", "195"])
        self.assertEqual(rows["Diplomatic"], ["30", "30.0%", "0", "\u2014", "30", "171"])
        self.assertEqual(rows["Domination"], ["0", "0.0%", "\u2014", "\u2014", "\u2014", "\u2014"])


class LevelsApart(InChrome):
    """Each level of the real AI beside the simulator's of that name, by the
    games one strategy wins against it. Until 2026-12-23 the two were ratings
    on two scales, and the page said the simulator was far harder at every
    level: at King its games are won more often."""

    @classmethod
    def record(cls) -> dict:
        return {"games": None, "self_play": None}

    @staticmethod
    def table(rows: dict) -> list:
        """One table: a level's strategies, each its real and its simulated
        games as `[played, won, by Diplomacy]`."""
        names = {8: "Lv 8 Deity", 7: "Lv 7 Immortal", 6: "Lv 6 Emperor", 5: "Lv 5 King", 4: "Lv 4 Prince"}
        aims = {"MoonshotFactory": "Science", "LeapOfFaith": "Religious"}
        return [{"level": level, "name": names[level], "seats": [{"name": name, "aim": aims[name], "real": real, "sim": sim}
                                                                 for name, (real, sim) in seats.items()]} for level, seats in rows.items()]

    LOOK = """(() => document.readyState !== "complete" || document.querySelector("html.drawing") || !location.href.endsWith("levels.html?%s") || !document.querySelector(".lev-row") ? null : {
        says: document.getElementById("elo-levels-says").textContent,
        panels: [...document.querySelectorAll("#elo-levels-charts > div")].map((panel) => [panel.querySelector("h4").textContent, panel.querySelector("p").textContent,
          [...panel.querySelectorAll(".lev-row:not(.is-axis)")].map((row) => [row.firstChild.textContent, ...[...row.querySelectorAll("b")].map((b) => b.textContent), row.querySelectorAll(".is-gap").length])]),
        dots: [...document.querySelectorAll(".lev-row:not(.is-axis)")].map((row) => [...row.querySelectorAll(".is-dot")].map((dot) => { const box = dot.getBoundingClientRect(); return box.left + box.width / 2; })),
        ticks: [...document.querySelectorAll("#elo-levels-charts > div:first-child .is-tick")].filter((tick) => tick.offsetWidth).map((tick) => { const box = tick.getBoundingClientRect(); return [parseInt(tick.textContent), box.left + box.width / 2, box.left, box.right]; }),
        table: [...document.querySelectorAll("#elo-levels-table tbody tr")].map((row) => [...row.cells].map((cell) => cell.textContent)),
        wide: [document.documentElement.scrollWidth, document.documentElement.clientWidth] })()"""

    def look(self, tables: dict, width: int = 1440, launches: list | None = None) -> dict:
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        import research_page
        page, name = self.stage / "levels.html", f"{width}-{time.time_ns()}"
        page.write_text(research_page.fill(PAGE, {"simulated_levels": {"days": 30, "taken": "2026-12-23", "tables": tables, "launches": launches or []}}), encoding="utf-8")
        self.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
        self.dev.call("Page.navigate", {"url": page.as_uri() + "?" + name})
        deadline = time.time() + 20
        while time.time() < deadline:
            with contextlib.suppress(Exception):  # the page may be between two documents
                seen = self.dev.evaluate(self.LOOK % name)
                if seen:
                    return seen
            time.sleep(0.05)
        self.fail(f"the page never drew its levels ({self.dev.console[-5:]})")

    ON = {8: {"MoonshotFactory": ([120, 48, 40], [100, 4, 0]), "LeapOfFaith": ([40, 12, 6], [100, 0, 0])},
          7: {"MoonshotFactory": ([40, 24, 5], [50, 10, 0])},
          6: {"MoonshotFactory": ([40, 20, 10], [50, 45, 0]), "LeapOfFaith": ([20, 12, 2], [50, 10, 0])},
          5: {"MoonshotFactory": ([40, 28, 8], [50, 50, 0])}, 4: {"LeapOfFaith": ([10, 10, 1], [50, 49, 0])}}
    OFF = {8: {"MoonshotFactory": ([150, 6, 0], [100, 5, 0]), "LeapOfFaith": ([150, 30, 0], [100, 1, 0])}}

    def test_it_says_which_is_harder_and_for_whom(self):
        for width in (1440, 390, 320):
            seen = self.look({"on": self.table(self.ON), "off": self.table(self.OFF)}, width)
            # 60 of 160, and 4% and none of the simulated ones weighed three
            # to one, as the real games were. One strategy's Emperor is easier
            # and the other's harder, so the answer says nothing of Emperor.
            self.assertEqual(seen["says"], "No, it is harder: CIVVIS wins 38% of real Deity games and 3% of simulated ones, or 12% and 3% with the "
                                           "Diplomatic victory off. In the simulator, Immortal is harder; King is easier; Prince shows no clear gap.", width)
            self.assertEqual(seen["panels"], [
                ["MoonshotFactory (Science)", "Every victory allowed. By Diplomacy: 63 of 120 real wins, 0 of 109 simulated",
                 [["Lv 8 Deity", "40%", "4%", 1], ["Lv 7 Immortal", "60%", "20%", 1], ["Lv 6 Emperor", "50%", "90%", 1], ["Lv 5 King", "70%", "100%", 1]]],
                ["MoonshotFactory (Science)", "Diplomatic victory off", [["Lv 8 Deity", "4%", "5%", 0]]],
                ["LeapOfFaith (Religious)", "Every victory allowed. By Diplomacy: 9 of 34 real wins, 0 of 59 simulated",
                 [["Lv 8 Deity", "30%", "0%", 1], ["Lv 6 Emperor", "60%", "20%", 1], ["Lv 4 Prince", "100%", "98%", 0]]],
                ["LeapOfFaith (Religious)", "Diplomatic victory off", [["Lv 8 Deity", "20%", "1%", 1]]]], width)
            self.assertLessEqual(seen["wide"][0], seen["wide"][1], width)
            for (_, _, _, right), (_, _, left, _) in zip(seen["ticks"], seen["ticks"][1:]):
                self.assertLess(right, left, width)
        self.assertEqual(seen["table"][0], ["Lv 8 Deity", "MoonshotFactory", "40%48/120", "4%4/100", "4%6/150", "5%5/100"])
        self.assertEqual(seen["table"][4], ["Lv 6 Emperor", "LeapOfFaith", "60%12/20", "20%10/50", "–", "–"])

    def test_a_dot_stands_at_its_share_on_the_axis(self):
        seen = self.look({"on": self.table(self.ON)})
        (low, left, *_), (high, right, *_) = seen["ticks"][0], seen["ticks"][-1]
        share = lambda x: low + (x - left) * (high - low) / (right - left)
        for (real, sim), wanted in zip(seen["dots"], ((40, 4), (60, 20), (50, 90), (70, 100))):
            self.assertAlmostEqual(share(real), wanted[0], delta=0.5)
            self.assertAlmostEqual(share(sim), wanted[1], delta=0.5)

    def test_the_turn_a_rival_launches_stands_on_the_same_rows(self):
        launches = [{"level": 8, "name": "Lv 8 Deity", "real": [273, 186, 185, 188], "sim": [374, 173, 173, 174]},
                    {"level": 7, "name": "Lv 7 Immortal", "real": [39, 199, 193, 202], "sim": [166, 189, 188, 191]},
                    {"level": 6, "name": "Lv 6 Emperor", "real": [22, 205, 200, 214], "sim": [71, 208, 205, 209]}]
        for width in (1440, 320):
            seen = self.look({"on": self.table(self.ON)}, width, launches)
            self.assertEqual(seen["panels"][-1], ["When a rival wins by Science", "Median turn. In the simulator, 13 turns sooner at Deity, 10 at Immortal.",
                             [["Lv 8 Deity", "t186", "t173", 1], ["Lv 7 Immortal", "t199", "t189", 1], ["Lv 6 Emperor", "t205", "t208", 0]]], width)
            self.assertLessEqual(seen["wide"][0], seen["wide"][1], width)
        # The later turn stands to the right, on both sides.
        real, sim = zip(*seen["dots"][-3:])
        self.assertEqual((list(real), list(sim)), (sorted(real), sorted(sim)))
        level = self.look({"on": self.table(self.ON)}, launches=launches[2:])
        self.assertEqual(level["panels"][-1][1], "Median turn. No clear gap between the two.")
        later = self.look({"on": self.table(self.ON)}, launches=[{**launches[0], "sim": [374, 195, 194, 196]}])
        self.assertEqual(later["panels"][-1][1], "Median turn. In the simulator, 9 turns later at Deity.")

    def test_a_gap_inside_the_margins_is_too_close_to_call(self):
        near = {8: {"MoonshotFactory": ([20, 4, 0], [40, 6, 0])}}
        self.assertEqual(self.look({"on": self.table(near)})["says"],
                         "As far as the games can tell: CIVVIS wins 20% of real Deity games and 15% of simulated ones.")
        easier = {8: {"MoonshotFactory": ([100, 10, 0], [100, 50, 0])}}
        seen = self.look({"on": self.table(near), "off": self.table(easier)})
        self.assertEqual(seen["says"], "No clear gap with every victory allowed: CIVVIS wins 20% of real Deity games and 15% of simulated ones. "
                                       "Easier with the Diplomatic victory off: 10% and 50%.")


class ScreensDrawn(InChrome):
    """Live screens, gene by gene: what each gene changed, in a browser."""

    FIELDS = ["level", "victory", "diplo", "won", "day", "ended", "invaded", "cities50", "screen", "arm", "science_ours100"]
    SCREENS = ["helps", "science-seat-only", "a-few-games", "invites-war", *(f"nothing-{word}" for word in ("one", "two", "three", "four"))]

    @classmethod
    def record(cls) -> dict:
        rows = []

        def deal(screen: str, lane: int, arm: int, games: int, won: int, invaded: int = 0, science: int = 50) -> None:
            place = cls.SCREENS.index(screen)
            for i in range(games):
                rows.append([8, lane, 1, int(i < won), 20 - place, 0, 60 if i < invaded else 0, 3 + i % 3, place + 1, arm, science + i % 5])

        # The off arm drew the lane that wins and the on arm the one that does
        # not: together 47% off against 44% on, and in each lane the gene adds 20.
        deal("helps", 1, 0, 200, 120, science=60), deal("helps", 1, 1, 20, 16, science=70)
        deal("helps", 2, 0, 100, 20, science=30), deal("helps", 2, 1, 180, 72, science=40)
        # Made for the Science seat, dealt to another as well, where it reads the other way.
        deal("science-seat-only", 1, 0, 60, 10), deal("science-seat-only", 1, 1, 60, 14)
        deal("science-seat-only", 2, 0, 60, 40), deal("science-seat-only", 2, 1, 60, 5)
        deal("a-few-games", 1, 0, 4, 1), deal("a-few-games", 1, 1, 6, 1)
        deal("invites-war", 1, 0, 80, 10, invaded=20), deal("invites-war", 1, 1, 80, 10, invaded=50)
        for name in cls.SCREENS[4:]:
            deal(name, 1, 0, 40, 6, invaded=10), deal(name, 1, 1, 40, 6, invaded=10)
        cls.rows = rows
        # Two rules the host switched together, with no test named: games of
        # the last one's, on and off.
        last = len(cls.SCREENS)
        blocks = [{"name": "goes-with-another + 1 more", "genes": 2, **{side: [at for at, row in enumerate(rows) if row[8] == last and row[9] == arm] for side, arm in (("on", 1), ("off", 0))}}]
        return {"tested_rules": {"nothing-one": "It changes nothing."}, "games": {"fields": cls.FIELDS, "first": "2026-11-02", "names": [], "screens": cls.SCREENS, "blocks": blocks, "rows": rows,
                          "finished": {"8": len(rows)}, "level": 8, "targets": ["Science", "Religious"]}, "self_play": None}

    def drawn(self, width: int) -> dict:
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
        self.dev.call("Page.navigate", {"url": self.address + f"?{width}"})
        look = """(() => { const box = document.getElementById("civ-screens-grid");
          const rows = [...box.querySelectorAll(".scr-row:not(.is-head)")];
          return document.readyState !== "complete" || document.querySelector("html.drawing") || !location.href.endsWith("?%d") || !rows.length ? null : {
            shown: rows.filter((row) => row.offsetHeight).length,
            rows: rows.map((row) => ({ name: row.querySelector(".scr-name").firstChild.textContent,
              said: [...row.querySelectorAll(".scr-name small")].map((line) => line.textContent),
              cells: [...row.querySelectorAll(".scr-cell")].map((cell) => ({ value: cell.querySelector("span").textContent,
                side: cell.classList.contains("is-better") ? 1 : cell.classList.contains("is-worse") ? -1 : 0,
                tip: cell.querySelector(".scr-track").dataset.tipValue, text: cell.querySelector(".scr-track").dataset.tipText })) })),
            says: document.getElementById("civ-screens-says").textContent, few: box.querySelector(".scr-few").textContent,
            wide: [document.documentElement.scrollWidth, document.documentElement.clientWidth] }; })()""" % width
        deadline = time.time() + 20
        while time.time() < deadline:
            with contextlib.suppress(Exception):  # the page may be between two documents
                seen = self.dev.evaluate(look)
                if seen:
                    return seen
            time.sleep(0.05)
        self.fail(f"the page never drew its screens ({self.dev.console[-5:]})")

    def won_gap(self, screen: str, lanes: tuple[int, ...]) -> tuple[float, float, float]:
        """On less off in games won, lane by lane, with its 95% range."""
        total = weight = spread = 0.0
        for lane in lanes:
            arms = [[100 * row[3] for row in self.rows if row[8] == self.SCREENS.index(screen) + 1 and row[1] == lane and row[9] == arm]
                    for arm in (0, 1)]
            w = 1 / sum(1 / len(arm) for arm in arms)
            total += w * (sum(arms[1]) / len(arms[1]) - sum(arms[0]) / len(arms[0]))
            weight += w
            for arm in arms:
                p = (sum(arm) / 100 + 1) / (len(arm) + 2)
                spread += w * w * 1e4 * p * (1 - p) / len(arm)
        half = 1.96 * math.sqrt(spread) / weight
        return total / weight, total / weight - half, total / weight + half

    def test_a_gene_is_the_difference_it_made_and_not_its_two_arms(self):
        seen = self.drawn(1440)
        self.assertEqual([row["name"] for row in seen["rows"]], ["Helps", "Science player only", "Invites war", "Nothing one", "Nothing two", "Nothing three", "Nothing four", "Goes with another and 1 more rule"])
        helps = seen["rows"][0]
        value, low, high = self.won_gap("helps", (1, 2))
        self.assertAlmostEqual(value, 20)
        say = lambda v: ("+" if v > 0 else "\u2212") + f"{abs(v):.1f}"
        self.assertEqual((helps["cells"][0]["value"], helps["cells"][0]["side"]), ("+20.0", 1))
        self.assertEqual(helps["cells"][0]["tip"], f"+20.0 points ({say(low)} to {say(high)})")
        # Its two arms are there to be read, and read together they say the opposite.
        self.assertIn("47% of 300 off, 44% of 200 on", helps["cells"][0]["text"])
        self.assertEqual(helps["said"][0], "won more")

    def test_a_rule_says_what_it_does_and_a_block_how_many_it_is(self):
        """Until 2026-12-25 a row was a code name: `boosted-bargain-first + 42 more`."""
        said = {row["name"]: row["said"] for row in self.drawn(1440)["rows"]}
        self.assertEqual(said["Nothing one"][0], "It changes nothing.")
        self.assertRegex(said["Nothing two"][0], "^keep going|^can stop")  # no sentence is written for it
        self.assertEqual(said["Goes with another and 1 more rule"][0], "2 rules switched on and off together.")

    def test_a_seat_s_gene_is_read_on_that_seat_and_says_so(self):
        seat = self.drawn(1440)["rows"][1]
        value, _, _ = self.won_gap("science-seat-only", (1,))
        self.assertEqual(seat["cells"][0]["value"], f"+{value:.1f}")
        self.assertIn("60 games off, 60 on, aiming for Science", seat["said"][1])
        # The figures table below the chart also reports seat-scoped games and
        # gap (60 / 60 Science seats), matching the chart and verdict.
        table_row = self.dev.evaluate("""(() => {
          const tr = [...document.querySelectorAll('#civ-screens-figures tbody tr')].find((r) => r.cells[0].children[0].textContent === 'science-seat-only');
          return tr ? [...tr.cells].slice(1, 5).map((td) => td.textContent) : null;
        })()""")
        self.assertEqual(table_row[1], "60 / 60")
        self.assertTrue(table_row[3].startswith(f"+{value:.1f} "), table_row)
        self.assertIn('["domination-seat-", "Domination"]', PAGE)

    def test_worse_is_said_where_a_rise_is_worse_and_luck_is_counted(self):
        seen = self.drawn(1440)
        war = next(row for row in seen["rows"] if row["name"] == "Invites war")
        self.assertEqual((war["cells"][1]["value"], war["cells"][1]["side"], war["said"][0]), ("+37.5", -1, "invaded more"))
        ranges = [cell for row in seen["rows"] for cell in row["cells"] if cell["tip"]]
        clear = sum(cell["side"] != 0 for cell in ranges)
        # The answer stands over the chart, the widest from zero first.
        self.assertEqual(seen["says"], "Beyond luck: Helps had more science, Invites war was invaded more, Helps won more. "
                                       f"{clear} of {len(ranges)} ranges are clear of zero, and luck alone gives about {round(len(ranges) / 20)}.")
        self.assertEqual(seen["few"], "Too few games to tell: A few games (4 off, 6 on).")

    def test_a_phone_shows_the_newest_six_and_the_rest_at_a_press(self):
        for width in (390, 859, 860):
            with self.subTest(width=width):
                seen = self.drawn(width)
                self.assertEqual(seen["wide"][0], seen["wide"][1])
                self.assertEqual(seen["shown"], 8 if width == 860 else 6)
        self.drawn(390)
        self.dev.evaluate("document.querySelector('#civ-screens-grid .scr-all').click()")
        self.assertEqual(self.dev.evaluate("[...document.querySelectorAll('#civ-screens-grid .scr-row')].filter((row) => row.offsetHeight).length"), 8)


class ScreensOfLuck(InChrome):
    """One range in twenty leaves zero by luck, and is no gene's doing."""

    @classmethod
    def record(cls) -> dict:
        rows = [[8, 1, 1, int(i < 6), 20, 0, 60 if i < (32 if arm and not place else 20) else 0, 3 + i % 3, place + 1, arm, 50 + i % 5]
                for place in range(5) for arm in (0, 1) for i in range(80)]
        return {"games": {"fields": ScreensDrawn.FIELDS, "first": "2026-11-02", "names": [], "screens": [f"nothing-{i}" for i in range(5)], "rows": rows,
                          "finished": {"8": len(rows)}, "level": 8, "targets": ["Science", "Religious"]}, "self_play": None}

    def test_the_answer_names_no_gene_for_one_range_in_twenty(self):
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Page.navigate", {"url": self.address})
        deadline, seen = time.time() + 20, None
        while time.time() < deadline and not seen:
            with contextlib.suppress(Exception):  # the page may be between two documents
                seen = self.dev.evaluate("""(() => { const orange = document.querySelectorAll("#civ-screens-grid .scr-cell.is-worse").length;
                  return document.readyState === "complete" && !document.querySelector("html.drawing") && orange ? [orange, document.getElementById("civ-screens-says").textContent] : null; })()""")
            time.sleep(0.05)
        self.assertEqual(seen, [1, "No rule has clearly helped or hurt. 1 of 20 ranges is clear of zero, and luck alone gives about 1."])


class FourMarksOfAWin(InChrome):
    """The marks a Science or a Religious seat's game met at turn 100, and how
    often each count won (2026-12-24), on games made by hand."""

    FIELDS = ["level", "victory", "diplo", "won", "day", "ended", "invaded", "cities100", "districts100", "science100", "faith100"]
    SCIENCE, RELIGIOUS = 1, 4

    @classmethod
    def record(cls) -> dict:
        rows = []

        def games(n: int, wins: int, aim: int, cities: int, districts: int, science: int, faith: int, invaded: int = 0, level: int = 8, day: int = 3) -> None:
            for i in range(n):
                rows.append([level, aim, 1, int(i < wins), day, 0, invaded, cities, districts, science, faith])

        # Every mark on its line, and one short of it. Science is the Science
        # seat's and Faith the Religious seat's: each here has the other's.
        games(20, 12, cls.SCIENCE, 7, 12, 40, 0)
        games(20, 1, cls.SCIENCE, 6, 11, 39, 100, invaded=100)
        games(20, 10, cls.RELIGIOUS, 7, 12, 0, 100, day=10)
        games(20, 2, cls.RELIGIOUS, 6, 11, 40, 99, invaded=101)
        games(10, 3, cls.SCIENCE, 9, 11, 50, 0, invaded=60)
        # A game that never reached the turn, and another seat's.
        games(15, 15, cls.SCIENCE, -1, -1, -1, -1)
        games(15, 15, 2, 9, 15, 80, 0)
        # Lv 7: a few games with none. Lv 6: many of either, and no gap.
        games(20, 9, cls.SCIENCE, 7, 12, 40, 0, level=7)
        games(4, 0, cls.SCIENCE, 2, 3, 10, 0, 40, level=7)
        games(20, 9, cls.SCIENCE, 7, 12, 40, 0, level=6)
        games(20, 7, cls.SCIENCE, 2, 3, 10, 0, 40, level=6)
        games(12, 2, 2, 7, 12, 40, 0, level=5)
        return {"games": {"fields": cls.FIELDS, "first": "2026-11-02", "names": [], "screens": [], "rows": rows,
                          "finished": {"8": len(rows)}, "level": 8, "targets": ["Science", "Culture", "Diplomatic", "Religious"]}, "self_play": None}

    READ = """document.readyState === "complete" && !document.querySelector("html.drawing") && document.querySelector("#civ-marks-grid figure") && [8, 7, 6, 5].map((level) => {
      document.querySelector(`#rnd-civ-f-games button[data-value="${level}"]`).click();
      const panels = [...document.querySelectorAll("#civ-marks-grid .civ-gap-panel")], texts = (p, s) => p ? [...p.querySelectorAll(s)].map((n) => n.textContent) : [];
      return { says: document.getElementById("civ-marks-says").textContent, none: !document.getElementById("civ-marks-none").hidden,
        names: panels.map((p) => p.querySelector(".civ-gap-name").textContent), count: texts(panels[0], ".bar-value"), each: texts(panels[1], ".bar-value"),
        tip: panels[1] ? [...panels[1].querySelectorAll(".hit")].map((n) => n.dataset.tipText) : [],
        weeks: [...document.querySelectorAll("#civ-marks-figures table:last-child tbody tr")].map((tr) => [...tr.children].map((n) => n.textContent)) }; })"""

    def test_each_count_of_marks_and_each_mark_is_set_out(self):
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Page.navigate", {"url": self.address})
        seen, deadline = None, time.time() + 20
        while time.time() < deadline and not seen:
            with contextlib.suppress(Exception):  # the page may be between two documents
                seen = self.dev.evaluate(self.READ)
            time.sleep(0.1)
        self.assertTrue(seen, self.dev.console[-5:])
        deity, immortal, emperor, king = seen
        self.assertEqual(deity["names"], ["Won, by the marks a game met", "Won, without each mark and with it", "Marks met, of four"])
        # None, the Science seat; one, the Religious (no invasion by turn
        # 100: it came at 101); two; and all four, of either.
        self.assertEqual(deity["count"], ["5%", "10%", "30%", "60%", "50%"])
        self.assertEqual(deity["each"], ["8%", "50%", "12%", "55%", "8%", "50%", "13%", "40%"])
        self.assertIn("with twelve or more districts, over 40 games", deity["tip"][3])
        self.assertEqual(deity["says"], "Games with three or four won 55%; with none or one, 8%. Most often missing: twelve districts, met in 44%.")
        self.assertEqual(deity["weeks"], [["Nov 9", "\u2013", "4.0 in 20 games"], ["Nov 2", "2.0 in 50 games", "1.0 in 20 games"]])
        # Four games are too few to set against the rest; an even gap is no
        # answer; and a level with neither seat says so.
        self.assertEqual(immortal["says"], "Most often missing: seven cities, met in 83%.")
        self.assertEqual(emperor["says"], "Games with three or four won 45%; with none or one, 35%: too close to call. Most often missing: seven cities, met in 50%.")
        self.assertEqual((king["says"], king["none"], king["names"]), ("Does the position at turn 100 tell a win?", True, []))


class WhatOurProductionBuys(InChrome):
    """Our Production at turn 100 and what it went to from turn 51 on, in the
    games won and lost (2026-12-24), on games made by hand."""

    FIELDS = ["level", "victory", "diplo", "won", "day", "ended", "invaded", "production100", "spent_military", "victories_on"]

    @classmethod
    def record(cls) -> dict:
        rows = []

        def games(n: int, wins: int, made: int, military: int, invaded: int = 0, level: int = 8, aim: int = 1, day: int = 3) -> None:
            for i in range(n):
                rows.append([level, aim, 1, int(i < wins), day, 0, invaded, made, military, 1])

        # Not invaded by turn 100: under a fifth in soldiers and walls wins
        # half its games and more of it one in ten. The invaded have both.
        games(40, 20, 130, 12)
        games(40, 4, 60, 20, invaded=101)
        games(20, 2, 40, 35, invaded=60, aim=4)
        # Over before turn 100, and another seat's.
        games(10, 0, -1, -1)
        games(30, 30, 200, 5, aim=2)
        # Lv 7: the armed games are another week's, so nothing like them to
        # set them against. Lv 6: no reading at all.
        games(30, 15, 130, 12, level=7)
        games(30, 3, 130, 30, level=7, day=10)
        games(20, 9, -1, -1, level=6)
        # The sums the page is given in place of five figures a game:
        # districts, buildings, Settlers, Builders, the military.
        sums = [[8, 1, 1, 1, 1, 24, *[24 * 30, 24 * 900], *[24 * 40, 24 * 1600], *[240, 2400], *[24 * 8, 24 * 64], *[24 * 12, 24 * 144]],
                [8, 1, 1, 1, 0, 60, *[60 * 20, 60 * 400], *[600, 12000], *[600, 6000], *[600, 6000], *[1200, 24000]],
                [8, 1, 1, 4, 0, 60, *[60 * 20, 60 * 400], *[600, 12000], *[600, 6000], *[600, 6000], *[2400, 96000]],
                [8, 1, 1, 2, 1, 30, *[3000, 300000], *[0, 0], *[0, 0], *[0, 0], *[0, 0]],
                [8, 0, 2, 1, 1, 30, *[3000, 300000], *[0, 0], *[0, 0], *[0, 0], *[0, 0]]]
        return {"games": {"fields": cls.FIELDS, "first": "2026-11-02", "names": [], "screens": [], "rows": rows,
                          "finished": {"8": len(rows)}, "level": 8, "targets": ["Science", "Culture", "Diplomatic", "Religious"],
                          "spending": {"by": ["level", "diplo", "victories_on", "victory", "won"], "uses": ["district", "building", "settler", "builder", "military"],
                                       "rows": sums}}, "self_play": None}

    READ = """document.readyState === "complete" && !document.querySelector("html.drawing") && document.querySelector("#civ-spent-grid figure") && [["8", "on"], ["7", "on"], ["6", "on"], ["8", "any"]].map(([level, diplo]) => {
      document.querySelector(`#rnd-civ-f-games button[data-value="${level}"]`).click();
      document.querySelector(`#rnd-civ-f-diplo button[data-value="${diplo}"]`).click();
      const panels = [...document.querySelectorAll("#civ-spent-grid .civ-gap-panel")], texts = (p, s) => p ? [...p.querySelectorAll(s)].map((n) => n.textContent) : [];
      return { says: document.getElementById("civ-spent-says").textContent, none: !document.getElementById("civ-spent-none").hidden,
        names: panels.map((p) => p.querySelector(".civ-gap-name").textContent), bars: panels.map((p) => texts(p, ".bar-value")),
        tips: panels.map((p) => [...p.querySelectorAll(".hit")].map((n) => n.dataset.tipText)),
        weeks: [...document.querySelectorAll("#civ-spent-figures table:last-child tbody tr")].map((tr) => [...tr.children].map((n) => n.textContent)) }; })"""

    def test_it_says_what_production_wins_and_what_it_went_to(self):
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Page.navigate", {"url": self.address})
        seen, deadline = None, time.time() + 20
        while time.time() < deadline and not seen:
            with contextlib.suppress(Exception):  # the page may be between two documents
                seen = self.dev.evaluate(self.READ)
            time.sleep(0.1)
        self.assertTrue(seen, self.dev.console[-5:])
        deity, immortal, emperor, either = seen
        self.assertEqual(deity["names"], ["Won, by CIVVIS’s Production a turn at turn 100", "What it went to, turns 51 to 100", "Won, by the share of it in soldiers and walls"])
        self.assertEqual(deity["bars"], [["10%", "10%", "50%"], ["40%", "10%", "30%", "20%", "12%", "30%", "10%", "10%", "8%", "10%"], ["50%", "10%", "10%"]])
        # The wins' and the losses' means and their ranges, off the sums: the
        # 120 games lost put 20 in sixty and 40 in sixty.
        self.assertIn("the mean share on soldiers, ships and walls in games won, over 24 games, 95% range 12\u201312%.", deity["tips"][1][4])
        self.assertIn("in games lost, over 120 games, 95% range 28\u201332%.", deity["tips"][1][5])
        self.assertEqual(deity["says"], "With 100 Production or more at turn 100, 50% won; with under 75, 10%."
                                        " Uninvaded games with a fifth of it or more in soldiers and walls won 40 points less often.")
        self.assertEqual(deity["weeks"], [["Nov 2", "110", "60", "20%"]])
        # Another week's games are not set against these; a level that holds
        # no reading says so; and the victories picked pick the sums too.
        self.assertEqual(immortal["says"], "Where does CIVVIS’s Production go?")
        self.assertEqual((emperor["none"], emperor["names"]), (True, []))
        self.assertEqual(either["bars"][1][2], "69%")


class WhatTheOldLogsSay(InChrome):
    """The wins by the figures the logs of older games filled in
    (`civs_page.LATE_FIELDS`, 2026-12-24), on games made by hand."""

    FIELDS = ["level", "victory", "diplo", "won", "day", "ended", "invaded", "religion", "follow100", "faith100", "space_offered", "space_ours", "spaceport",
              "statue_offered", "statue_started", "statue_built", "dvp150", "rival_dvp150", "army50", "army100"]

    @classmethod
    def record(cls) -> dict:
        rows = []

        def games(n: int, wins: int, level: int = 8, **said) -> None:
            for i in range(n):
                game = {"level": level, "victory": 1, "diplo": 2, "won": int(i < wins), "day": 3, "ended": 0, "invaded": 0, **said}
                rows.append([game.get(field, -1) for field in cls.FIELDS])

        race = {"diplo": 1, "statue_started": 0, "statue_built": 0, "dvp150": 9, "rival_dvp150": 8}
        # The Statue: twelve of the Science seat's had begun it by turn 150
        # and won nine. Ten began and finished it later: they stand where
        # they stood at turn 150. A game over before then is in no bar.
        games(12, 9, **{**race, "statue_offered": 120, "statue_started": 130, "statue_built": 170, "ended": 3})
        games(20, 2, **{**race, "statue_offered": 0})
        games(10, 0, **{**race, "statue_offered": 140, "statue_started": 160, "statue_built": 190})
        games(30, 0, **{**race, "statue_offered": 0, "dvp150": -1, "rival_dvp150": -1})
        # Faith is the Religious seat's.
        games(20, 12, victory=4, religion=22, follow100=9, faith100=120)
        games(20, 1, victory=4, religion=22, follow100=3, faith100=30)
        # The Great People, over the games that offered one.
        games(20, 2, spaceport=0, space_offered=3, space_ours=0)
        games(20, 10, spaceport=150, space_offered=3, space_ours=2)
        games(15, 15, spaceport=0, space_offered=0, space_ours=0)
        # Armies: a third of either side is invaded.
        for army in (30, 80):
            games(400, 40, victory=2, army50=army, army100=60)
            games(200, 20, victory=2, army50=army, army100=60, invaded=70)
        # Lv 7: the strong are left alone. Lv 6: too few to say.
        games(60, 0, 7, victory=2, army50=30, army100=60, invaded=70)
        games(60, 0, 7, victory=2, army50=80, army100=60)
        games(12, 0, 6, victory=2, army50=30, army100=60, invaded=70)
        games(12, 0, 6, victory=2, army50=80, army100=60, invaded=70)
        return {"games": {"fields": cls.FIELDS, "first": "2026-11-02", "names": [], "screens": [], "rows": rows,
                          "finished": {"8": len(rows)}, "level": 8, "targets": ["Science", "Culture", "Diplomatic", "Religious"]}, "self_play": None}

    READ = """document.readyState === "complete" && !document.querySelector("html.drawing") && document.querySelector("#civ-army-grid figure") && [8, 7, 6].map((level) => {
      document.querySelector(`#rnd-civ-f-games button[data-value="${level}"]`).click();
      const chart = (id, name) => { const panel = [...document.querySelectorAll(id + " .civ-gap-panel")].find((p) => p.querySelector(".civ-gap-name").textContent === name);
        return panel ? { bars: [...panel.querySelectorAll(".bar-value")].map((n) => n.textContent), ticks: [...panel.querySelectorAll(".tick")].map((n) => n.textContent), tip: [...panel.querySelectorAll(".hit")].map((n) => n.dataset.tipText) } : null; };
      const said = (id) => document.getElementById("civ-" + id + "-says").textContent;
      return { statue: chart("#civ-statue-grid", "Won, by where the Statue stood at turn 150"), faith: chart("#civ-faith-grid", "Won, by CIVVIS’s Faith a turn at turn 100"),
        space: chart("#civ-space-grid", "Won, by the space race\u2019s Great People CIVVIS took"), says: [said("statue"), said("faith"), said("army")] }; })"""

    def test_the_wins_are_set_out_by_each_figure(self):
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Page.navigate", {"url": self.address})
        seen, deadline = None, time.time() + 20
        while time.time() < deadline and not seen:
            with contextlib.suppress(Exception):  # the page may be between two documents
                seen = self.dev.evaluate(self.READ)
            time.sleep(0.1)
        self.assertTrue(seen, self.dev.console[-5:])
        deity, immortal, emperor = seen
        # A bar a band that holds a game, and under it the games it is over.
        self.assertEqual(deity["statue"]["bars"], ["10%", "0%", "75%"])
        self.assertEqual([tick for tick in deity["statue"]["ticks"] if tick in ("20", "10", "12", "50")], ["20", "10", "12"])
        self.assertIn("aiming for Science, the Statue begun at turn 150, over 12 games", deity["statue"]["tip"][-1])
        self.assertEqual(deity["faith"]["bars"], ["5%", "60%"])
        self.assertIn("100 to 149 Faith a turn at turn 100, over 20 games", deity["faith"]["tip"][1])
        self.assertEqual(deity["space"]["bars"], ["10%", "50%"])
        self.assertEqual(deity["says"][0], "CIVVIS won 9 of 72 games with a Diplomatic victory."
                                           " With the Statue of Liberty begun by turn 150 it won 75%, without 7%; among games with as many Diplomatic points by then, 68 more in a hundred.")
        self.assertTrue(deity["says"][1].endswith("With 100 Faith a turn or more at turn 100 it won 60%, with less 5%."), deity["says"][1])

    def test_the_army_s_answer_says_no_more_than_the_games_do(self):
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Page.navigate", {"url": self.address})
        seen, deadline = None, time.time() + 20
        while time.time() < deadline and not seen:
            with contextlib.suppress(Exception):  # the page may be between two documents
                seen = self.dev.evaluate(self.READ)
            time.sleep(0.1)
        deity, immortal, emperor = [level["says"][2] for level in seen]
        now = " CIVVIS\u2019s army is 60% of the strongest rival\u2019s at turn 100."
        self.assertEqual(deity, "A bigger army at turn 50 did not come with fewer invasions by turn 99: 33% of games with half the strongest rival\u2019s or more, 33% with less." + now)
        self.assertEqual(immortal, "A bigger army at turn 50 came with fewer invasions by turn 99: 0% of games with half the strongest rival\u2019s or more, 100% with less." + now)
        # Twelve games a side, every one invaded: no margin, and no answer.
        self.assertNotIn("A bigger army", emperor)


class TheFlights(InChrome):
    """The turns played after our launch (2026-12-24): the games we won with
    it over the line, those a rival's Science victory ended under it."""

    FIELDS = ["level", "victory", "diplo", "won", "day", "ended", "invaded", "spaceport", "launches", "exoplanet", "space_won", "space_lost"]
    #: Lv 8: twelve won, the last turn played 14 after the launch (the record
    #: has our win a turn later), and eleven lost 5 after it; a game a rival
    #: won before any launch is in neither. Lv 7: too few for the answer.
    PLAYED = [(8, 12, 180, 195, 0), (8, 11, 180, 0, 185), (8, 9, 0, 0, 170), (7, 3, 180, 191, 0), (7, 12, 180, 0, 180)]

    @classmethod
    def record(cls) -> dict:
        rows = [[level, 1, 0, int(ours > 0), 3, 1, 0, 150, 4 if launched else 0, launched, ours, rival]
                for level, games, launched, ours, rival in cls.PLAYED for _ in range(games)]
        return {"games": {"fields": cls.FIELDS, "first": "2026-11-02", "names": [], "screens": [], "rows": rows,
                          "finished": {"8": 32, "7": 15}, "level": 8, "targets": ["Science", "Culture", "Diplomatic", "Religious"]}, "self_play": None}

    READ = """document.readyState === "complete" && !document.querySelector("html.drawing") && document.querySelector("#civ-space-grid figure") && [8, 7].map((level) => {
      document.querySelector(`#rnd-civ-f-games button[data-value="${level}"]`).click();
      const panel = [...document.querySelectorAll("#civ-space-grid .civ-gap-panel")].find((p) => p.querySelector(".civ-gap-name").textContent === "Turns played after CIVVIS’s launch");
      const line = panel.querySelector(".grid").getBoundingClientRect().top;
      return { says: document.getElementById("civ-space-says").textContent, key: [...panel.querySelectorAll(".civ-gap-key span")].map((n) => n.textContent),
        over: [...panel.querySelectorAll("rect[fill]")].filter((n) => n.getBoundingClientRect().bottom <= line + 1).length, bricks: panel.querySelectorAll("rect[fill]").length,
        tips: [...panel.querySelectorAll(".hit")].map((n) => n.getAttribute("aria-label")) }; })"""

    def test_a_launch_is_set_against_the_turns_it_had_left(self):
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Page.navigate", {"url": self.address})
        seen, deadline = None, time.time() + 20
        while time.time() < deadline and not seen:
            with contextlib.suppress(Exception):  # the page may be between two documents
                seen = self.dev.evaluate(self.READ)
            time.sleep(0.1)
        self.assertTrue(seen, self.dev.console[-5:])
        deity, immortal = seen
        self.assertEqual(deity["key"], ["CIVVIS won with it: median 14 in 12 games", "A rival\u2019s Science victory: median 5 in 11 games"])
        self.assertEqual((deity["over"], deity["bricks"]), (12, 23))
        self.assertEqual(deity["tips"], ["14 turns after CIVVIS\u2019s launch: CIVVIS won 12 games.", "5 turns after CIVVIS\u2019s launch: a rival won 11 games."])
        self.assertTrue(deity["says"].endswith(" Its winning flights took a median 14 turns; rivals that won after its launch left it 5."), deity["says"])
        # Three wins make no typical flight; a rival can win on the launch's own turn.
        self.assertEqual(immortal["key"], ["CIVVIS won with it: median 10 in 3 games", "A rival\u2019s Science victory: median 0 in 12 games"])
        self.assertNotIn("median", immortal["says"])


class WhatGoesWithWinning(InChrome):
    """Every lead read the same way, against games alike, the best first."""

    FIELDS = ["level", "victory", "diplo", "victories_on", "won", "day", "cities100", "districts100", "population100", "techs100"]

    @classmethod
    def record(cls) -> dict:
        # Wins come of districts and of cities. Citizens only follow the
        # cities, and techs only the kind of game that is won more often.
        cls.rows, chance = [], random.Random(5)
        for easy, wide, built in itertools.product((0, 1), repeat=3):
            for i in range(80):
                won = i < 80 * (0.05 + 0.3 * easy + 0.2 * wide + 0.3 * built)
                often = lambda yes: chance.random() < (0.85 if yes else 0.15)
                cls.rows.append([8, 1, easy, 2 - easy, int(won), 3, 11 if wide else 5, 14 if built else 6, 60 if often(wide) else 30, 40 if often(easy) else 20])
        # A Culture seat's games are not among them, nor a level's not picked.
        cls.rows += [[8, 2, 1, 1, 0, 3, 11, 14, 60, 40]] * 50
        cls.rows += [[7, 1, 1, 1, i % 2, 3, 5 + i % 7, 14, 60, 40] for i in range(60)]
        return {"games": {"fields": cls.FIELDS, "first": "2026-11-02", "names": [], "screens": [], "rows": cls.rows,
                          "finished": {"8": len(cls.rows)}, "level": 8, "targets": ["Science", "Culture", "Diplomatic", "Religious"]}, "self_play": None}

    def gap(self, field: str, cut: int, *alike: str) -> float:
        """The win rate at `cut` or over less the rest's, in points, among
        games with the same `alike` figures, each kind by its games."""
        total = weight = 0.0
        rows = [dict(zip(self.FIELDS, row)) for row in self.rows if row[0] == 8 and row[1] == 1]
        for kind in {tuple(row[name] for name in alike) for row in rows}:
            sides = [[row["won"] for row in rows if tuple(row[name] for name in alike) == kind and (row[field] >= cut) == over] for over in (True, False)]
            w = 1 / sum(1 / len(side) for side in sides)
            total += w * (statistics.mean(sides[0]) - statistics.mean(sides[1]))
            weight += w
        return 100 * total / weight

    def drawn(self, level: int = 8, width: int = 1440) -> dict:
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
        self.dev.call("Page.navigate", {"url": self.address + f"?{level}-{width}"})
        look = """(() => { const pick = document.querySelector('#rnd-civ-f-games button[data-value="%d"]');
          if (document.readyState !== "complete" || document.querySelector("html.drawing") || !location.href.endsWith("?%d-%d") || !pick) return null;
          pick.click();
          return { says: document.getElementById("civ-wins-says").textContent, wide: [document.documentElement.scrollWidth, document.documentElement.clientWidth],
            rows: [...document.querySelectorAll("#civ-wins-rows .win-row:not(.is-head)")].map((row) => ({ name: row.querySelector(".scr-name").firstChild.textContent,
              where: row.querySelector("small").textContent, value: row.querySelector(".car-value").textContent, better: row.classList.contains("is-better"),
              ring: row.querySelector(".is-ring") ? row.querySelector(".is-ring").classList.contains("is-clear") : null, tip: row.querySelector(".scr-track").dataset.tipText,
              dots: [...row.querySelectorAll("em")].map((dot) => dot.getBoundingClientRect().left + dot.offsetWidth / 2) })) }; })()""" % (level, level, width)
        deadline = time.time() + 20
        while time.time() < deadline:
            with contextlib.suppress(Exception):  # the page may be between two documents
                seen = self.dev.evaluate(look)
                if seen:
                    return seen
            time.sleep(0.05)
        self.fail(f"the page never drew its leads ({self.dev.console[-5:]})")

    def test_a_lead_is_read_against_games_alike_and_the_best_stands_first(self):
        seen = self.drawn()
        rows = {row["name"]: row for row in seen["rows"]}
        signed = lambda v: ("+" if v > 0 else "\u2212") + str(round(abs(v)))
        for name, field, cut in (("Districts", "districts100", 14), ("Cities", "cities100", 11), ("Citizens", "population100", 60)):
            self.assertEqual(rows[name]["value"], signed(self.gap(field, cut, "diplo")), name)
            self.assertTrue(rows[name]["better"], name)
        self.assertEqual([row["name"] for row in seen["rows"]], ["Districts", "Cities", "Citizens", "Techs"])
        self.assertEqual(rows["Districts"]["where"], "14 or more at turn 100")
        # Techs go with the easier kind of game and with nothing in it: every
        # game together would have them well ahead.
        self.assertGreater(self.gap("techs100", 40), 15)
        self.assertFalse(rows["Techs"]["better"])

    def test_the_ring_is_the_same_lead_at_the_same_number_of_cities(self):
        rows = {row["name"]: row for row in self.drawn()["rows"]}
        # Districts keep it, citizens only followed the cities, and cities
        # are not set against themselves.
        self.assertEqual({name: row["ring"] for name, row in rows.items()}, {"Districts": True, "Cities": None, "Citizens": False, "Techs": False})
        ring = self.gap("districts100", 14, "diplo", "cities100")
        self.assertIn(f"At the same number of cities +{round(ring)} (", rows["Districts"]["tip"])
        held, own = rows["Citizens"]["dots"]
        self.assertLess(held, own)

    def test_the_answer_names_what_stands_clear_and_nothing_where_nothing_does(self):
        seen = self.drawn()
        self.assertEqual(seen["says"], f"Districts go with the most wins, {seen['rows'][0]['value']} points. At the same number of cities, districts still do. "
                                       "No clear gain: techs.")
        self.assertEqual(self.drawn(7)["says"], "No lead here clearly goes with more wins.")
        phone = self.drawn(8, 390)
        self.assertEqual(phone["wide"][0], phone["wide"][1])


class TheDiplomaticRace(InChrome):
    """The lines of the Diplomatic race follow the games aiming for Science.
    With every game in them they told which victories were aimed for: in
    December 2026 the points a loss stood short read 3, then 13, and the
    Science seat's had stayed at 3.5."""

    @classmethod
    def record(cls) -> dict:
        fields = ["level", "diplo", "won", "day", "victory", "statue_offered", "statue_started", "statue_built", "dvp_short", "dvp150", "rival_dvp150", "favor150", "ended"]
        rows = []

        def games(count: int, week: int, aim: int, won: int, short: int, points: int) -> None:
            for i in range(count):
                ours = i < won
                rows.append([8, 1, int(ours), 7 * week + i % 7, aim, 120 if aim == 1 else 0, 0, 0, -1 if ours else short, points, 9, 5, 3 if ours else 1])

        games(20, 0, 1, 1, 15, 3)
        games(4, 0, 2, 0, 15, 3)
        games(20, 1, 1, 8, 2, 13)
        games(40, 1, 2, 0, 14, 3)
        return {"games": {"fields": fields, "first": "2026-11-02", "names": [], "screens": [], "rows": rows, "finished": {"8": len(rows)},
                          "level": 8, "targets": ["Science", "Culture", "Diplomatic", "Religious", "Domination", "Score"]}, "self_play": None}

    def test_its_lines_are_of_one_seat_and_its_answer_counts_the_near_misses(self):
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        pages_draw_test.opened(self.dev, self.address, 1280)
        seen = self.dev.evaluate("""({ says: document.getElementById("civ-statue-says").textContent,
          lines: Object.fromEntries([...document.querySelectorAll("#civ-statue-grid .civ-gap-panel")].map((panel) => [panel.querySelector(".civ-gap-name").textContent, panel.querySelector(".civ-gap-key").textContent])),
          weeks: [...document.querySelectorAll("#civ-statue-figures table")[0].querySelectorAll("tbody tr")].map((row) => [row.children[1].textContent, row.lastChild.textContent]) })""")
        # Twelve of the losses stood two points short, what a session gives.
        self.assertTrue(seen["says"].startswith("CIVVIS won 9 of 84 games with a Diplomatic victory and lost 12 one World Congress session short of it. "), seen["says"])
        self.assertIn("15.0 \u2192 2.0", seen["lines"]["CIVVIS’s losses: Diplomatic points short of twenty"])
        self.assertIn("3.0 \u2192 13.0", seen["lines"]["Diplomatic points at turn 150"])
        self.assertIn("100% \u2192 100%", seen["lines"]["The Statue of Liberty by the game\u2019s end"])
        self.assertEqual(seen["weeks"], [["20", "2.0"], ["20", "15.0"]])

    def test_table_headers_explain_percentiles_and_columns(self):
        for col in ("Victory", "Busiest span", "Strategy", "Game time", "Share so far", "p1", "p10", "p50", "p90", "p99"):
            self.assertRegex(PAGE, rf'<th scope="col"[^>]*title="[^"]+">{re.escape(col)}</th>')


if __name__ == "__main__":
    unittest.main()
