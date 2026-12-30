#!/usr/bin/env python3
"""Civ Analytics: capital settlement, then early build orders and the
remaining decisions, then the winningest civs.

    python3 beta/civs_page_test.py
"""

from __future__ import annotations

import concurrent.futures
import contextlib
import functools
import gzip
import http.server
import io
import json
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock

import civs_page
import game_progress
import pages_draw_test
from headless import Chrome, chrome_installed

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
PAGE = (BETA / "civs.html").read_text(encoding="utf-8")
PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")


def run(tag: str, outcome: str, difficulty: str = "DIFFICULTY_DEITY", **more) -> dict:
    """One line of the results file, as `civ6_ladder.result_row` writes it."""
    return {
        "tag": tag,
        "game": re.sub(r"-cont\d+$", "", tag),
        "utc": "2026-11-21T10:00:00Z",
        "civ": "CIVILIZATION_ROME",
        "difficulty": difficulty,
        "players": 6,
        "map": "Continents.lua",
        "outcome": outcome,
        **more,
    }


def ledger(scratch: str, rows: list[dict], runs: dict[str, tuple[list[dict], dict | None]]) -> pathlib.Path:
    """A repository whose `origin/ledger` holds `rows` as its results file and
    each run's events log and summary."""
    repo = pathlib.Path(scratch)
    git = lambda *args: subprocess.run(["git", "-C", scratch, *args], check=True, capture_output=True, text=True)
    git("init", "-q")
    (repo / "results.jsonl").write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")
    for tag, (events, summary) in runs.items():
        (repo / "runs" / tag).mkdir(parents=True)
        if summary is not None:
            (repo / "runs" / tag / "summary.json").write_text(json.dumps(summary), encoding="utf-8")
        if events:
            with gzip.open(repo / "runs" / tag / "events.jsonl.gz", "wt", encoding="utf-8") as log:
                log.write("".join(json.dumps(event) + "\n" for event in events))
    git("add", "-A")
    git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "ledger")
    git("update-ref", "refs/remotes/origin/ledger", "HEAD")
    return repo


def found(turn: int, x: int) -> dict:
    return {"kind": "found", "turn": turn, "x": x, "y": 1}


class TheOrderOfThePage(unittest.TestCase):
    def test_capital_settlement_comes_first_and_the_civs_last(self):
        record = PAGE[PAGE.index('<div class="civ-record" id="civ-record" hidden>'):]
        sections = re.findall(r'<section [^>]*id="([a-z0-9-]+)"', record)
        self.assertEqual(sections, [
            "civ-capital-settlement", "res-side-builds",
            "civ-filtered", "civ-city2", "civ-city3", "civ-cities50", "civ-cities100", "civ-techs", "civ-cards",
            "civ-pantheons", "civ-founders",
            "civ-invaded", "civ-science100",
            "civ-civs", "rank-civs", "rank-civs-self",
        ])
        capital = record[record.index('<section class="civ-part civ-settlement"'):record.index("</section>")]
        self.assertIn("Finished games at Online speed against Civilization VI", capital)
        self.assertIn("a capital founded on turns 1 through 5", capital)
        # The chart of the victory aimed for is on Unreviewed Gen AI Charts (operator
        # 2026-11-25: "please move all the ai generated charts that i havent
        # approved of or we have discussed to here"); decision 9 stays, its
        # card a link to the chart there.
        self.assertNotIn('id="civ-victories"', PAGE)
        self.assertNotIn("Victory aimed for", PAGE)
        self.assertNotIn("targeted(", PAGE)
        card = PAGE[PAGE.index('id="civ-step-victory"'):PAGE.index("</details>", PAGE.index('id="civ-step-victory"'))]
        self.assertIn('<p class="rank-sub"><a href="../unreviewed-gen-ai-charts/#civ-victories">Its chart is on Unreviewed Gen AI Charts.</a></p>', card)
        # A victory is only worth the race if it can come in time.
        self.assertIn('is in reach. <a href="../unreviewed-gen-ai-charts/#civ-clock">How soon must CIVVIS win?</a></p>', card)
        self.assertIn('id="civ-clock"', (BETA / "random.html").read_text(encoding="utf-8"))
        self.assertIn('<h2 class="res-side-title" id="res-title-builds">Early build order: win rate against Lv 8 Deity AI</h2>', PAGE)
        self.assertIn('<h2 class="res-side-title" id="civ-civs-title">Winningest civs</h2>', PAGE)
        # Two tables of civs: against Deity, and the self-play seats.
        self.assertIn('<h3 class="rank-title" id="rank-civs-title">Against Lv 8 Deity AI</h3>', PAGE)
        self.assertIn('<h3 class="rank-title" id="rank-civs-self-title">CIVVIS self-play</h3>', PAGE)
        # Operator: "add a note that winningest civs is just due to whatever
        # modifications and chosen for the civ and how well the ai straetgy
        # handles that".
        why = re.sub(r"\s+", " ", PAGE[PAGE.index('<p class="civ-why">'):PAGE.index("</p>", PAGE.index('<p class="civ-why">'))])
        self.assertIn("the bonuses Civilization VI gives it", why)
        self.assertIn("how well the AI&#8217;s strategy makes use of them", why)
        # Two rankings that disagree, and the chart of how far one tells of the other.
        self.assertIn('<a href="../unreviewed-gen-ai-charts/#civ-carried">Does self-play predict Civilization VI?</a>', why)
        self.assertIn('id="civ-carried"', (BETA / "random.html").read_text(encoding="utf-8"))
        # And the same civs as rivals.
        self.assertIn('<a href="../unreviewed-gen-ai-charts/#civ-beat">Which civs beat CIVVIS?</a>', why)
        self.assertIn('id="civ-beat"', (BETA / "random.html").read_text(encoding="utf-8"))
        self.assertIn('<a href="../unreviewed-gen-ai-charts/#civ-road">Where games fall short of nine cities</a>', PAGE)
        self.assertIn('id="civ-road"', (BETA / "random.html").read_text(encoding="utf-8"))
        # The top lever is cities, a lead; the chart of what adding them does.
        self.assertIn('Other factors may explain the gap. <a href="../unreviewed-gen-ai-charts/#civ-adding">See how CIVVIS tests this in self-play.</a>', PAGE)
        self.assertIn('id="civ-adding"', (BETA / "random.html").read_text(encoding="utf-8"))

    def test_self_play_counts_the_games_its_seats_were_in(self):
        """Six seats a game, in every batch and timed hour. Until 2026-12-23
        it said "in 21 batches", a week of timed hours counted as one."""
        self.assertNotIn('"batch", "batches"', PAGE)
        self.assertEqual(len(re.findall(r'plural\(Math\.round\((?:c\.games|selfCivs\.seats) / 6\), "game", "games"\) \+ " sampled"', PAGE)), 2)
        snapshot = json.loads((BETA.parent / "data/research/self_play_seats.json").read_text(encoding="utf-8"))
        self.assertEqual([batch["seats"] % 6 for batch in snapshot["batches"] if batch["seats"] % 6], [])

    def test_capital_settlement_says_whether_to_settle_at_once(self):
        def said(first, *later, odds):
            tiles = {str(turn): {"games": games, "wins": wins, "par": 0.1, "odds": odds} for turn, (games, wins) in enumerate([first, *later], 1)}
            page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-capital-")) / "index.html"
            self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
            games = {"fields": civs_page.FIELDS, "first": "2026-11-20", "names": [], "screens": [], "rows": [], "finished": {}, "capital_settlement": tiles, "level": 8, "targets": []}
            page.write_text(civs_page.fill(PAGE, {"civs": None, "games": games, "policy_tech": None, "self_play": None, "build_orders": None}), encoding="utf-8")
            dev = pages_draw_test.browser(self)
            pages_draw_test.opened(dev, page.as_uri(), 1280)
            self.tiles = dev.evaluate("[...document.querySelectorAll('#civ-capital-tiles .civ-tile')].map((tile) => [...tile.children].map((line) => line.textContent))")
            return dev.evaluate("(() => { const say = document.getElementById('civ-capital-say'); return say.hidden ? null : say.textContent; })()")
        # Turn 1 against every later turn together, on turn 1's own odds.
        self.assertEqual(said((2000, 300), (300, 30), (50, 5), odds=0.0002), "Settled on turn 1, 15.0% won; later, 10.0%.")
        self.assertEqual(said((2000, 300), (300, 30), (50, 5), odds=0.3), "Settled on turn 1, 15.0% won; later, 10.0%, about the gap their pars alone would give.")
        self.assertEqual(said((2000, 300), (40, 5), odds=0.3), "Settled on turn 1, 15.0% won; later, 12.5%, which could be luck.")
        # Too few later games to set it against.
        self.assertIsNone(said((2000, 300), (20, 0), odds=0.01))
        # One win in two stood here as 50.0%, the highest rate of the five.
        self.assertIsNone(said((2000, 300), (5, 1), (2, 1), (0, 0), odds=0.01))
        self.assertEqual(self.tiles[1:], [["Turn 2", "20.0%", "1 win in 5 games", "Par 10.0%"], ["Turn 3", "\u2014", "1 win in 2 games"], ["Turn 4", "\u2014", "No recorded games"]])

    def test_the_civs_say_whether_the_civ_matters_and_a_thin_one_stands_last(self):
        names = ["Lucky", *(f"Civ {n}" for n in range(12))]
        def drawn(width=1280, given=None, **spread):
            civs = {"level": 8, "since": "2026-11-16", "games": 700, "wins": 90, "unfinished": 0, "unattributed_wins": 0, "played": 13, "winners": 13,
                    "through": "2026-12-22", "spread": {"least": 30, "tested": 12, **spread},
                    "rows": [{"civ": "X", "name": name, "wins": 1 if name == "Lucky" else 14 - at, "losses": 0 if name == "Lucky" else 40, "best": 8, "won": [], "par": 0.157}
                             for at, name in enumerate(names)]}
            mine = {"batches": [], "civs": {"rows": [["Poland", 1000, 270], ["Rome", 1000, 160], ["Mali", 1000, 83]], "seats": 3000, "batches": 1, "from": "2026-12-01", "to": "2026-12-02", "given": given or {}}}
            page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-winning-")) / "index.html"
            self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
            page.write_text(civs_page.fill(PAGE, {"civs": civs, "games": None, "policy_tech": None, "self_play": mine, "build_orders": None}), encoding="utf-8")
            dev = pages_draw_test.browser(self)
            pages_draw_test.opened(dev, page.as_uri(), width)
            return json.loads(dev.evaluate("""(() => { const sort = {}, rows = () => [...document.querySelectorAll("#rank-civs .rank-row")].map((r) => [r.querySelector(".rank-n").textContent, r.querySelector(".rank-name").textContent]);
              for (const b of document.querySelectorAll("#rank-civs .civ-seg button")) { b.click(); sort[b.textContent] = [rows()[0], rows().pop()]; }
              return JSON.stringify({ say: document.querySelector("#rank-civs .civ-says").textContent, self: document.querySelector("#rank-civs-self .civ-says").textContent,
                mine: [...document.querySelectorAll("#rank-civs-self .rank-row")].map((r) => [r.querySelector(".rank-name").textContent, r.title]),
                sub: document.querySelector("#rank-civs-self .rank-sub").textContent, note: document.querySelector("#rank-civs-self [data-rank-note]").textContent,
                sort, first: document.querySelector("#rank-civs .rank-value").textContent, few: document.querySelectorAll("#rank-civs .is-few").length,
                over: document.documentElement.scrollWidth - document.documentElement.clientWidth }); })()"""))
        seen = drawn(odds=0.0065, clear=[])
        self.assertEqual(seen["say"], "Some civs win more: the rates spread wider than luck gives. No one civ clearly leads.")
        self.assertEqual(seen["self"], "Poland wins most, 27%; Mali least, 8.3%.")
        self.assertIn("as each civ, Dec 1\u20132, every player", seen["sub"])
        self.assertIn(" sampled, Dec 1\u20132. One player in six wins", seen["note"])
        self.assertTrue(seen["note"].endswith("Earlier games are left out: civs\u2019 rules and the AI have changed since."))
        # A yield only the simulator gives is marked, and what it went with said.
        self.assertNotIn("marks", seen["sub"])
        self.assertEqual([name for name, _ in seen["mine"]], ["Poland", "Rome", "Mali"])
        given = drawn(odds=0.4, clear=[], given={"Poland": "+1 Production and +1 Faith"})
        self.assertEqual(given["self"], seen["self"])
        self.assertIn("+ marks the 1 civ the simulator gave a yield in every city that Civilization VI does not: "
                      "they won 27%, the others 12%. Win rate as each civ", given["sub"])
        self.assertEqual([name for name, _ in given["mine"]], ["Poland+", "Rome", "Mali"])
        self.assertTrue(given["mine"][0][1].endswith(". The simulator gave it +1 Production and +1 Faith in every city; Civilization VI does not"))
        self.assertNotIn("simulator", given["mine"][1][1])
        # Every civ given one: nothing to set them against, so nothing is said.
        self.assertNotIn("marks", drawn(odds=0.4, clear=[], given=dict.fromkeys(("Poland", "Rome", "Mali"), "+1 Food"))["sub"])
        # One game won is 100%, and leads no order: it stands last, unplaced.
        self.assertEqual(set(seen["sort"]), {"Win rate", "Surest", "Games"})
        for order, (first, last) in seen["sort"].items():
            self.assertEqual((first, last), (["1", "Civ 0"], ["", "Lucky"]), order)
        self.assertEqual((seen["few"], seen["first"]), (1, "24.5%13\u201340par 15.7%"))
        self.assertEqual(drawn(odds=0.4, clear=[])["say"], "No civ clearly wins more: the rates spread no wider than luck gives.")
        self.assertEqual(drawn(odds=0.001, clear=["Civ 0"])["say"], "Civ 0 wins more often than luck explains: 25%, par 16%.")
        self.assertLessEqual(drawn(320, odds=0.4, clear=[])["over"], 0)

    def test_the_build_orders_say_whether_one_is_better_and_show_each_rate_s_range(self):
        def drawn(clear, width=1280, apart=1):
            orders = {"level": 8, "games": 1000, "wins": 90, "finished": 1000, "from": "2026-10-31", "to": "2026-12-22", "depth": 8,
                      "items": ["Settler", "Scout", "Slinger"], "stands": {"least": 30, "tested": 3, "apart": apart, "clear": clear},
                      "tree": [[0, 18, 2, 50], [1, 782, 70, 90, [[2, 60, 12, 100]]], [2, 200, 18, 140]]}
            page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-builds-")) / "index.html"
            self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
            page.write_text(civs_page.fill(PAGE, {"civs": None, "games": None, "policy_tech": None, "self_play": None, "build_orders": orders}), encoding="utf-8")
            dev = pages_draw_test.browser(self)
            pages_draw_test.opened(dev, page.as_uri(), width)
            return dev.evaluate("""(() => { const at = (node) => node.getBoundingClientRect();
              return { say: document.querySelector("#res-builds-say b").textContent, key: document.getElementById("res-builds-say").lastChild.textContent,
                note: document.getElementById("res-builds-luck").textContent,
                rows: [...document.querySelectorAll("#res-builds > li > .res-build")].map((row) => { const box = at(row.querySelector(".res-build-range")), bar = at(row.querySelector("u")), dot = at(row.querySelector("b")), mean = at(row.querySelector("i"));
                  return { said: row.title, wide: bar.width / box.width, over: dot.x + 3 - mean.x, inside: dot.x >= box.x - 0.5, under: box.y > at(row.querySelector(".res-build-name")).y + 8 }; }) }; })()""")
        seen = drawn([])
        self.assertEqual(seen["say"], "No opening clearly wins more. Of 3 with 30 games or more, 1 stands apart from par; luck alone gives about 1.")
        self.assertEqual(drawn([], apart=0)["say"], "No opening clearly wins more. Of 3 with 30 games or more, none stands apart from par.")
        self.assertEqual(seen["key"], "Dot: win rate. Bar: its 95% range. Line: par, what the same weeks\u2019 games won.")
        self.assertIn("than luck would put any of the 3 compared", seen["note"])
        # The Settler's 11% of 18 games leads the list: its range is the
        # widest by far, and the Scout's 782 games stand on their par. The
        # Slinger's rate is the Scout's, and its own weeks won half as much
        # again: it stands left of its line.
        settler, scout, slinger = seen["rows"]
        self.assertGreater(settler["wide"], 5 * scout["wide"])
        self.assertGreater(slinger["wide"], scout["wide"])
        self.assertGreater(settler["over"], 5)
        self.assertLess(abs(scout["over"]), 1.5)
        self.assertLess(slinger["over"], -5)
        self.assertIn("Slinger: CIVVIS won 9.0% of 200 games", slinger["said"])
        self.assertTrue(slinger["said"].endswith(". Par 14%."), slinger["said"])
        self.assertTrue(all(row["inside"] and not row["under"] for row in seen["rows"]))
        # On a phone the range is a line of its own, under the name.
        self.assertTrue(all(row["under"] for row in drawn([], 360)["rows"]))
        # An opening past luck is named, with its rate and its games.
        self.assertEqual(drawn([[[1, 2], 60, 12, 100]])["say"], "Scout, Slinger wins more often than luck explains: 20% of 60 games, par 10%.")
        # More or less is against its own par, not the average of them all.
        self.assertEqual(drawn([[[2], 200, 18, 140]])["say"], "Slinger wins less often than luck explains: 9.0% of 200 games, par 14%.")

    def test_one_row_of_filters_scopes_the_cities_and_the_faith(self):
        # Operator: "filterable by the typical stuff (lvs, etc)"; the cities
        # "by lv default lv 8".
        part = PAGE[PAGE.index('id="civ-filtered"'):PAGE.index('id="civ-civs"')]
        self.assertEqual(part.count('class="civ-filters"'), 1)
        self.assertLess(part.index('class="civ-filters"'), part.index('id="civ-city2"'))
        for box in ("civ-f-games", "civ-f-diplo", "civ-f-days"):
            self.assertIn(f'class="civ-seg" id="{box}"', part)
        self.assertIn("OPENING_LEVEL = 8", (BETA / "civs_page.py").read_text(encoding="utf-8"))
        self.assertIn("pick.games === \"self\"", PAGE)
        # A step dropped unfinished is not listed (operator 2026-11-26: "lets
        # also not list the dropped in the trie for Capital Build ORder").
        self.assertIn("one it put production into and dropped unfinished is not listed.", PAGE)
        self.assertNotIn("&#8220;Scout, dropped&#8221;", PAGE)
        self.assertNotIn("A Settler can come first", PAGE)

    def test_the_page_is_one_timeline_of_a_games_decisions(self):
        # Operator 2026-11-24: "rank them into a list chronologically ...
        # merge your charts into the civ analytics chart chronologically as
        # well so the whole thing is really one logic timeline of making
        # decisions in civ". The index lists the decisions in the order a
        # game asks them, each a link to its charts, and the charts stand in
        # the same order, capital settlement first and the civs last.
        index = PAGE[PAGE.index('<nav class="civ-steps"'):PAGE.index("</nav>", PAGE.index('<nav class="civ-steps"'))]
        rows = re.findall(r'<a href="#([a-z0-9-]+)" style="--from: (\d+); --to: (\d+)"><span class="civ-step-n">(\d)</span>', index)
        self.assertEqual([row[0] for row in rows], [
            "civ-capital-settlement", "res-side-builds", "civ-step-expand", "civ-step-techs", "civ-step-cards",
            "civ-step-faith", "civ-step-invaded", "civ-step-science", "civ-step-victory"])
        self.assertEqual([row[3] for row in rows], ["1", "2", "3", "4", "5", "6", "7", "8", "9"])
        # The turns open, at Online speed, start in game order and lie in
        # the game's 250.
        spans = [(int(row[1]), int(row[2])) for row in rows]
        self.assertEqual(spans[0], (1, 5))
        self.assertIn('<span class="civ-step-turns">Turns 1&#8211;5</span>', index)
        self.assertEqual(spans, sorted(spans))
        self.assertTrue(all(1 <= lo < hi <= 250 for lo, hi in spans))
        body = PAGE[PAGE.index("</nav>"):]
        at = [body.index(f'id="{row[0]}"') for row in rows] + [body.index('id="civ-civs"')]
        self.assertEqual(at, sorted(at))
        # Each decision's head carries its place and the turns the index
        # gives it; the build orders' and the civs' heads say theirs.
        for target, lo, hi, n in rows:
            head = body[body.index(f'id="{target}"'):body.index("</header>", body.index(f'id="{target}"'))]
            self.assertIn(f'<span class="civ-step-n">{n}</span>', head)
            self.assertIn(f"turns {lo}&#8211;{hi}", head)
        # Operator 2026-11-26: "change "what the capital build fist" to
        # "Capital Build Order"".
        self.assertIn('<span class="civ-step-n">2</span>Capital Build Order &#183; turns 1&#8211;30', PAGE)
        self.assertIn('<span class="civ-step-name">Capital Build Order</span>', PAGE)
        self.assertNotIn("What the capital builds first", PAGE)
        self.assertIn("Before turn 1 &#183; set by the game&#8217;s setup, not chosen by CIVVIS", PAGE)
        # The two charts of the marks stand in their decisions, each beside
        # where CIVVIS stands, and decision 9 closes the filtered charts.
        self.assertLess(body.index('id="civ-step-expand"'), body.index('id="civ-cities50"'))
        self.assertLess(body.index('id="civ-cities50"'), body.index('id="civ-step-faith"'))
        self.assertLess(body.index('id="civ-step-science"'), body.index('id="civ-science100"'))
        self.assertLess(body.index('id="civ-science100"'), body.index('id="civ-step-victory"'))
        self.assertLess(body.index('id="civ-cities50"'), body.index('id="civ-cities100"'))
        self.assertLess(body.index('id="civ-cities100"'), body.index('id="civ-cities50-stand"'))
        for chart in ("cities50", "cities100", "science100"):
            self.assertTrue(chart == "cities100" or f'id="civ-{chart}-stand"' in body)
            self.assertIn(f'chart(document.getElementById("civ-{chart}"), c.{chart}, "{chart}");', PAGE)
        self.assertIn("A column says what went with winning, not what made the win", PAGE)
        self.assertIn('<h2 class="res-side-title" id="civ-filtered-title">Decisions 3 to 9: win rate by what CIVVIS did</h2>', PAGE)

    def test_the_techs_and_the_policy_cards_stand_under_the_filters(self):
        # Operator 2026-12-03: "add a graph to civ analytics on policy cards
        # (maybe bucketed to every 5-10 turns) by win rate descending. i want
        # to see what policy cards help win rate the most"; "also, add a
        # ranking of the techs in the tree most accelerate too. which were
        # more consistently before the others in the tree. which were really
        # gotten first?". Both are decisions of the timeline, in the order a
        # game first asks them (the first research on turn 1, the first card
        # on turn 9 in the middle game), under the one row of filters.
        part = PAGE[PAGE.index('id="civ-filtered"'):PAGE.index('id="civ-civs"')]
        self.assertLess(part.index('class="civ-filters"'), part.index('id="civ-techs"'))
        self.assertLess(part.index('id="civ-cities50"'), part.index('id="civ-step-techs"'))
        self.assertLess(part.index('id="civ-techs"'), part.index('id="civ-step-cards"'))
        self.assertLess(part.index('id="civ-cards"'), part.index('id="civ-step-faith"'))
        self.assertIn('<h3 class="rank-title" id="civ-cards-title">Policy cards: win rate while slotted, ten turns a column</h3>', part)
        self.assertIn('<h3 class="rank-title" id="civ-techs-title">Techs, in the order CIVVIS really researched them</h3>', part)
        # The techs sort by the order they were really researched, how often
        # one came before the others, how far ahead of the tree, and the win
        # rate when early; the cards by the part of their edge that is
        # outside its margin, or best win rate first by the column picked.
        for sort in ("order", "before", "ahead", "early"):
            self.assertRegex(part, rf'<button type="button" data-value="{sort}" aria-pressed="(?:true|false)" title="[^"]+">')
        self.assertIn('const sorts = { cards: "edge", techs: "order" };', PAGE)
        self.assertIn('key === "edge" ? r.sure', PAGE)
        self.assertIn("rows.sort((a, b) => tier(a) - tier(b) || valueOf(b) - valueOf(a)", PAGE)
        self.assertIn("techsChart();\n        cardsChart();", PAGE)
        self.assertIn('const tableKey = () => (pick.rivals === "mods" ? "mods/" : "") + pick.games + "/" + pick.diplo + "/" + pick.days;', PAGE)
        self.assertIn("let t = PT.tables[tableKey()];", PAGE)
        # The keys the page asks for are the keys the record holds.
        self.assertEqual(set(civs_page.WINDOWS), {"7", "30", "all"})
        for value in civs_page.WINDOWS:
            self.assertIn(f'data-value="{value}"', part[part.index('id="civ-f-days"'):])
        # A cell is shaded against its par, and what that is, the shading
        # and the edge are said.
        self.assertIn("A game&#8217;s par is the win rate of the games begun the same week with the same victories on", PAGE)
        self.assertIn("Every game still playing", PAGE)
        self.assertIn("A card is read against the games that could have slotted it", PAGE)
        self.assertIn("<b>Ahead of the tree.</b> How many places sooner it came than its cost puts it.", PAGE)

    def test_each_table_carries_its_own_note_and_no_note_runs_long(self):
        # Until 2026-12-24 one note of 1,027 words stood under the last chart
        # and held the rules of the two tables, five charts above it.
        def note(start: str, end: str) -> str:
            part = PAGE[PAGE.index(start):]
            part = part[:part.index(end)]
            return part[part.index('<details class="fine">'):part.index("</details>")]
        self.assertIn("<b>Edge when early.</b>", note('id="civ-techs"', "</section>"))
        self.assertIn("<b>Edge.</b>", note('id="civ-cards"', "</section>"))
        self.assertIn('id="civ-left"', note('id="civ-step-victory"', "</section>"))
        for inner in re.findall(r'<details class="fine">(.*?)</details>', PAGE, flags=re.S):
            for text in re.findall(r"<p\b[^>]*>(.*?)</p>", inner, flags=re.S):
                self.assertLessEqual(len(re.sub(r"<[^>]+>", " ", text).split()), 160, text[:80])

    def test_a_column_and_its_interval_are_drawn_to_one_scale(self):
        # Until 2026-12-22 the interval was a share of a height 20px less
        # than the column's, so it stood a sixth too low beside it. Both, and
        # the par beside them, are `share` of the same box.
        script = PAGE[PAGE.index("const chart = (box, tally, city) => {"):PAGE.index("// A list of win rates, best first")]
        self.assertIn('const share = (rate) => (100 * Math.min(1, rate / top)).toFixed(2) + "%";', script)
        for drawn in ("bar.style.height = b.games ? share(rates[i])", "whisker.style.bottom = share(ci[0]);",
                      'whisker.style.top = "calc(100% - " + share(ci[1]) + ")";', "par.style.bottom = share(b.par);"):
            self.assertIn(drawn, script)
        self.assertEqual(re.findall(r"100% - (\d+)px", script), [])
        self.assertIn("padding-top: 20px;", PAGE[PAGE.index(".civ-plot {"):].split("}")[0])
        for part in (".civ-bar {", ".civ-ci {", ".civ-cap {", ".civ-par {"):
            self.assertIn("position: absolute;", PAGE[PAGE.index(part):].split("}")[0])

    def test_an_edge_inside_its_margin_is_not_said_to_be_one(self):
        # The page's own sum, run here on its figures: a card that never won
        # in a dozen games is no worse than chance, one that never won in a
        # hundred is, and a card of few games does not lead one of many.
        def edge_of(edge: float, rate: float, games: int) -> tuple[float, float]:
            n = games + 4
            p = (rate * games + 2) / n
            margin = 1.96 * (p * (1 - p) / n) ** 0.5
            return margin, (1 if edge > 0 else -1) * max(0.0, abs(edge) - margin)

        self.assertIn("const n = g + 4, p = (rate * g + 2) / n;", PAGE)
        self.assertIn("const margin = 1.96 * Math.sqrt(variance);", PAGE)
        self.assertIn("sure: Math.sign(edge) * Math.max(0, Math.abs(edge) - margin)", PAGE)
        self.assertEqual(edge_of(-0.085, 0.0, 12)[1], 0)
        self.assertLess(edge_of(-0.094, 0.0, 109)[1], 0)
        self.assertGreater(edge_of(0.10, 0.22, 222)[1], edge_of(0.12, 0.25, 28)[1])
        self.assertIn('r.sure > 0 ? " is-up" : r.sure < 0 ? " is-down" : " is-unsure"', PAGE)
        self.assertIn("about one in twenty passes by luck", PAGE)

    def test_the_spans_of_counts_cover_every_count_once(self):
        # The cities at turns 50 and 100 and the science at turn 100 are counts, not
        # turns: their spans run on from the first with no gap, the last
        # with no end.
        for name in ("cities50", "cities100", "science100"):
            listed = json.loads(re.search(name + r": (\[.*?\]\]),", PAGE).group(1))
            self.assertIsNone(listed[-1][1])
            for (lo, hi), (after, _) in zip(listed, listed[1:]):
                self.assertLessEqual(lo, hi)
                self.assertEqual(after, hi + 1)
        self.assertIn("span[1] === null || n <= span[1]", PAGE)

    def test_the_spans_of_turns_cover_every_turn_once(self):
        spans = re.search(r"const SPANS = \{\s*city2: (\[.*?\]\]),\s*city3: (\[.*?\]\]),\s*invaded: (\[.*?\]\]),", PAGE, re.S)
        for text in spans.groups():
            listed = json.loads(text)
            self.assertEqual(listed[-1], [0, 0])
            turns = [t for lo, hi in listed[:-1] for t in range(lo, hi + 1)]
            self.assertEqual(turns, list(range(1, 251)))

    def test_open_ended_chart_bounds_use_left_side_inequalities(self):
        # Operator 2026-12-14: use ≤ and ≥ on the left of the number rather
        # than mixing ≤ with a trailing +.
        self.assertIn('hi === 250 ? "\\u2265" + lo : lo === 1 ? "\\u2264" + hi', PAGE)
        self.assertIn('hi === null ? "\\u2265" + lo : hi > lo ? "\\u2264" + hi : String(lo)', PAGE)
        self.assertIn('hi === null ? "\\u2265" + lo + "%"', PAGE)

    def test_the_page_carries_one_empty_slot_and_publishing_fills_it(self):
        self.assertEqual(PAGE.count('<script type="application/json" id="civ-data">null</script>'), 1)
        data = {"civs": None, "build_orders": {"tree": [], "note": "</script><b>"}}
        filled = civs_page.fill(PAGE, data)
        self.assertEqual(json.loads(civs_page.SLOT.search(filled)[2]), data)
        self.assertEqual(filled.count("</script>"), PAGE.count("</script>"))
        with tempfile.TemporaryDirectory() as empty:
            page = pathlib.Path(empty) / "index.html"
            page.write_text(PAGE, encoding="utf-8")
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(civs_page.main(["civs_page.py", empty, str(page)]), 0)
            self.assertIsNone(json.loads(civs_page.SLOT.search(page.read_text(encoding="utf-8"))[2]))
        for line in (
            'civs_page="$source_tree/beta/civs.html"',
            'civs_at="$(address "$civs_page" civs)"',
            'cp "$civs_page" "$out/$civs_at/index.html"',
            'fill civs_page.py "$out/$civs_at/index.html"',
            'pages+=("$civs_at")',
        ):
            self.assertIn(line, PUBLISH)
        self.assertIn('<link rel="canonical" href="https://civvis.ai/charts/civ-analytics/">', PAGE)
        self.assertIn("""    "charts/civ-analytics": b'id="civ-data"',\n""", (BETA / "verify.py").read_text(encoding="utf-8"))
        self.assertNotIn("innerHTML", PAGE)
        self.assertEqual(re.findall(r'(?:href|src)="(/[^"]*)"', PAGE), [])


class APageGetsItsRowsPacked(unittest.TestCase):
    """The game rows ride as one string, a character a figure, to a page
    that unpacks them (2026-12-09: the test lane stood at 99% of its bundle
    budget)."""

    # Figures of one character, two and three, with those that would need an
    # escape or an "@" in the lowest place and in a higher one.
    DATA = {"games": {"fields": ["level", "won", "army", "far"], "rows": [
        [8, 1, -1, 88 * 88 * 25 + 88 * 57 + 28], [6, 0, 86, 0], [-1, -1, 87, 88 ** 3 - 2], [24, 56, 88 * 25 + 56, -1], [28, 86, 88 * 57 + 24, 7743]]},
            "civs": {"games": 3}}
    PAGES = [pathlib.Path(civs_page.__file__).with_name(name) for name in ("civs.html", "random.html")]

    def test_a_page_that_unpacks_gets_one_string_a_character_a_figure(self):
        out = civs_page.packed(self.DATA, civs_page.UNPACKS)
        # A field to each "|", so like figures stand side by side: -1 is "#",
        # and a field that passes 86 leads with "~" and takes two a game.
        level, won, army, far = out["games"]["rows"].split("|")
        self.assertEqual((level, won), (",*# }", "%$#!z"))
        self.assertEqual([len(level), len(won), len(army), len(far)], [5, 5, 1 + 2 * 5, 2 + 3 * 5])
        self.assertEqual((army[0], far[:2]), ("~", "~~"))
        # Nothing in it is escaped, and none of it can read as an address.
        self.assertEqual(json.dumps(out["games"]["rows"]), '"' + out["games"]["rows"] + '"')
        self.assertFalse(set(out["games"]["rows"]) & set('<@"\\'))
        self.assertEqual(out["games"]["fields"], ["level", "won", "army", "far"])
        self.assertEqual(out["civs"], {"games": 3})
        self.assertIsInstance(self.DATA["games"]["rows"], list)

    def test_a_page_that_cannot_or_rows_that_are_not_whole_numbers_stay_as_they_are(self):
        self.assertIs(civs_page.packed(self.DATA, "no unpacking here"), self.DATA)
        for cell in (True, 0.5, -2):
            odd = {"games": {"fields": ["level"], "rows": [[8], [cell]]}}
            self.assertIs(civs_page.packed(odd, civs_page.UNPACKS), odd)
        self.assertIsNone(civs_page.packed(None, civs_page.UNPACKS))
        self.assertEqual(civs_page.packed({"civs": {}}, civs_page.UNPACKS), {"civs": {}})

    def test_each_real_page_unpacks_before_it_reads_a_row(self):
        for page in self.PAGES:
            text = page.read_text(encoding="utf-8")
            with self.subTest(page.name):
                self.assertEqual(text.count(civs_page.UNPACKS), 1)
                start = text.index(civs_page.UNPACKS)
                self.assertLess(start, text.index("data.games.rows.length"))
                self.assertLess(text.index("JSON.parse(document.getElementById(\"civ-data\")"), start)

    @unittest.skipUnless(shutil.which("node"), "node is not installed")
    def test_each_real_page_turns_the_string_back_into_the_same_rows(self):
        packed = civs_page.packed(self.DATA, civs_page.UNPACKS)["games"]["rows"]
        for page in self.PAGES:
            text = page.read_text(encoding="utf-8")
            start = text.index(civs_page.UNPACKS)
            define = text[start:text.index("if (data.games) data.games.rows = ", start)]
            script = define + "process.stdout.write(JSON.stringify([unpackRows(%s), unpackRows(%s), unpackRows(%s)]));" % (
                json.dumps(packed), json.dumps(""), json.dumps(self.DATA["games"]["rows"]))
            with self.subTest(page.name):
                out = subprocess.run(["node", "-e", script], check=True, capture_output=True, text=True).stdout
                self.assertEqual(json.loads(out), [self.DATA["games"]["rows"], [], self.DATA["games"]["rows"]])


class APageGetsTheFieldsItReads(unittest.TestCase):
    """Each page embeds only the row fields its script names (2026-12-08:
    both pages carried every field, and the test lane went over its bundle
    budget)."""

    DATA = {"games": {"fields": ["level", "won", "flight", "religion"], "first": "2026-11-20",
                      "rows": [[8, 1, 3, 22], [6, 0, -1, 0]], "names": ["Tithe"]},
            "civs": {"games": 2}}

    def test_a_field_the_page_never_names_is_left_out_in_order(self):
        page = 'const [LEVEL, WON] = ["level", "won"].map(F); const R = F("religion");'
        out = civs_page.for_page(self.DATA, page)
        self.assertEqual(out["games"]["fields"], ["level", "won", "religion"])
        self.assertEqual(out["games"]["rows"], [[8, 1, 22], [6, 0, 0]])
        # Everything else in the record rides as it was.
        self.assertEqual(out["games"]["names"], ["Tithe"])
        self.assertEqual(out["civs"], {"games": 2})
        # The record handed in is not changed.
        self.assertEqual(self.DATA["games"]["fields"], ["level", "won", "flight", "religion"])

    def test_a_page_naming_every_field_or_a_record_without_rows_is_untouched(self):
        page = '"level" "won" "flight" "religion"'
        self.assertIs(civs_page.for_page(self.DATA, page), self.DATA)
        self.assertIsNone(civs_page.for_page(None, page))
        self.assertEqual(civs_page.for_page({"civs": {}}, page), {"civs": {}})
        # What self-play carries over goes to the page that draws it.
        self.assertEqual(civs_page.for_page({"civs": {}, "carried": [1]}, page), {"civs": {}})
        self.assertEqual(civs_page.for_page({"civs": {}, "carried": [1]}, page + " data.carried"), {"civs": {}, "carried": [1]})
        self.assertEqual(civs_page.for_page({"civs": {}, "worth_adding": {"games": 1}}, page), {"civs": {}})
        self.assertIn(".worth_adding", (BETA / "random.html").read_text(encoding="utf-8"))
        self.assertEqual(civs_page.for_page({"civs": {}, "ai_mods": {"mods": []}}, page), {"civs": {}})
        self.assertIn(".ai_mods", (BETA / "random.html").read_text(encoding="utf-8"))
        self.assertEqual(civs_page.for_page({"civs": {}, "culture_race": {"levels": []}}, page), {"civs": {}})
        self.assertIn(".culture_race", (BETA / "random.html").read_text(encoding="utf-8"))
        self.assertIn(".carried", (BETA / "random.html").read_text(encoding="utf-8"))
        self.assertNotIn(".carried", PAGE)

    def test_the_unreviewed_charts_get_self_plays_newest_day_and_none_of_its_seats(self):
        """Until 2026-12-23 the page carried 38 KB of self-play's seats for a
        pick that emptied its charts; it reads the newest day alone."""
        page = (BETA / "random.html").read_text(encoding="utf-8")
        batches = [{"from": "2026-12-14", "to": "2026-12-21", "seats": 600}, {"from": "2026-12-21", "to": "2026-12-23", "seats": 60},
                   {"from": "2026-12-01", "to": "2026-12-14", "seats": 60}]
        sent = civs_page.for_page({**self.DATA, "self_play": {"batches": batches}, "carried": [1]}, page)
        self.assertEqual({key: value for key, value in sent.items() if key != "games"}, {"newest": "2026-12-23", "carried": [1]})
        self.assertIn("isoDay(data.newest)", page)
        script = page[page.index("const unpackRows = "):page.index("</script>", page.index("const unpackRows = "))]
        self.assertNotIn("self_play", script)
        for held in (None, {}, {"batches": []}):
            self.assertNotIn("newest", civs_page.for_page({**self.DATA, "self_play": held}, page))
        # Civ Analytics draws the seats and keeps them.
        self.assertEqual(civs_page.for_page({**self.DATA, "self_play": {"batches": batches}}, PAGE)["self_play"], {"batches": batches})

    def test_a_tested_rule_brings_its_sentence(self):
        words = json.loads((BETA / "rule_words.json").read_text(encoding="utf-8"))["words"]
        named, block, modded = list(words)[:3]
        games = {"screens": [named, "nobody-wrote-this-up"], "blocks": [{"name": block}, {"name": f"{named} + 2 more"}]}
        self.assertEqual(civs_page.tested_rules(BETA.parent, games), {tag: words[tag] for tag in (named, block)})
        games["modded"] = {"screens": [modded], "blocks": []}
        self.assertEqual(civs_page.tested_rules(BETA.parent, games), {tag: words[tag] for tag in (named, block, modded)})
        self.assertIsNone(civs_page.tested_rules(BETA.parent, {"screens": [], "blocks": []}))

    def test_the_dealt_blocks_go_only_to_a_page_that_reads_them(self):
        data = {"games": {**self.DATA["games"], "blocks": [{"name": "x", "genes": 1, "on": [0], "off": [1]}]}}
        page = '"level" "won" "flight" "religion"'
        self.assertNotIn("blocks", civs_page.for_page(data, page)["games"])
        self.assertEqual(civs_page.for_page(data, page + " GAMES.blocks")["games"]["blocks"], data["games"]["blocks"])

    def test_each_real_page_names_every_field_it_looks_up(self):
        # A page looks fields up only through `F`, by a name in quotes; a
        # field named any other way would be cut from its rows.
        for name in ("civs.html", "random.html"):
            page = (BETA / name).read_text(encoding="utf-8")
            self.assertIn("GAMES.fields.indexOf(name)", page)
            self.assertNotRegex(page, r"\bF\((?!\")[^)]")
            self.assertNotIn("fields[", page)


class TheDealtBlocks(unittest.TestCase):
    """Genes the live host dealt some games and not others with no screen
    named (2026-12-09: from 12-04 it dealt 44 genes to about half its games,
    and four smaller sets each to their own half, read by no chart)."""

    @staticmethod
    def table(arms: dict[str, list[int]], games: int = 120, always=("asks-go-once-a-turn",), **more):
        """`games` games a minute apart, each forced `always` and every gene
        of `arms` whose list holds a 1 at its place; `more` gives a game's
        table, lane or screen by its place."""
        out = []
        for at in range(games):
            began = f"20261204T{at // 60:02d}{at % 60:02d}00Z"
            forced = [*always, *(gene for gene, on in arms.items() if on[at])]
            out.append((began, more.get("tables", ["t11"] * games)[at], more.get("lanes", ["science"] * games)[at],
                        forced, more.get("screens", [""] * games)[at]))
        return out

    def test_genes_dealt_to_the_same_games_are_one_block_and_a_lasting_gene_none(self):
        import random

        draw = random.Random(7)
        one = [draw.randrange(2) for _ in range(120)]
        two = [draw.randrange(2) for _ in range(120)]
        played = self.table({
            "b-one": one, "b-two": one, "c-solo": two,
            # On for good from the 60th game: a list changed once, not a deal.
            "lasting": [int(at >= 60) for at in range(120)],
        })
        blocks = civs_page.dealt_blocks(played)
        self.assertEqual([(b["name"], b["genes"]) for b in blocks],
                         [("b-one + 1 more", ["b-one", "b-two"]), ("c-solo", ["c-solo"])])
        # Every run on or off is short: every game was dealt, the ones
        # before the first on and after the last on too.
        self.assertEqual(blocks[0]["on"], [at for at in range(120) if one[at]])
        self.assertEqual(blocks[0]["off"], [at for at in range(120) if not one[at]])
        # Places are the games as handed in, whatever order they came in.
        shuffled = list(reversed(played))
        again = civs_page.dealt_blocks(shuffled)
        self.assertEqual(sorted(shuffled[at][0] for at in again[0]["on"]),
                         sorted(played[at][0] for at in blocks[0]["on"]))

    def test_a_gene_the_list_held_before_its_deal_joins_its_block(self):
        import random

        draw = random.Random(11)
        deal = [0] * 50 + [draw.randrange(2) for _ in range(150)]
        before = [1] * 45 + [0] * 5 + deal[50:]
        blocks = civs_page.dealt_blocks(self.table({"fresh": deal, "held-before": before}, games=200))
        self.assertEqual([b["genes"] for b in blocks], [["fresh", "held-before"]])
        self.assertTrue(all(at >= 50 for at in blocks[0]["on"] + blocks[0]["off"]))

    def test_a_screen_a_lean_or_a_thin_deal_is_no_block(self):
        import random

        draw = random.Random(3)
        arm = [draw.randrange(2) for _ in range(120)]
        tables = ["t7" if on else "t9" for on in arm]
        # A screen's gene rides its on arm, and the screen names it.
        screened = self.table({"free-shot-is-taken": arm},
                              screens=["free-shot-is-taken"] * 120)
        self.assertEqual(civs_page.dealt_blocks(screened), [])
        # Two tables playing two lists in turn.
        self.assertEqual(civs_page.dealt_blocks(self.table({"t7-only": arm}, tables=tables)), [])
        # Too few games off.
        thin = [0 if at in (10, 20, 30) else 1 for at in range(120)]
        self.assertEqual(civs_page.dealt_blocks(self.table({"mostly": thin})), [])
        # A game nobody recorded is no game.
        unrecorded = [(began, table, lane, [], screen) for began, table, lane, _, screen in self.table({"x": arm})]
        self.assertEqual(civs_page.dealt_blocks(unrecorded), [])

    def test_the_rows_carry_the_blocks_of_their_newest_days_off_the_summaries(self):
        import random

        draw = random.Random(5)
        arm = [draw.randrange(2) for _ in range(80)]
        tags = [[f"civvis-t11-20261204T{at // 60:02d}{at % 60:02d}00Z"] for at in range(80)]
        tags[3].append(tags[3][0] + "-cont1")
        # The oldest row is beyond `DEALT_DAYS`: not read.
        days = [0] + [civs_page.DEALT_DAYS + 5] * 79
        played = [(game, "science", "") for game in tags]
        forced = {game[0]: ["asks-go-once-a-turn", *(["dealt"] if arm[at] else [])] for at, game in enumerate(tags)}
        with mock.patch.object(civs_page.research_page, "summaries",
                               side_effect=lambda source, asked, said: {tag: forced[tag] for tag in asked}) as read:
            blocks = civs_page.dealt(BETA.parent, played, 5, days)
        self.assertNotIn(tags[0][0], read.call_args[0][1])
        self.assertNotIn(tags[3][1], read.call_args[0][1])
        self.assertEqual([(b["name"], b["genes"]) for b in blocks], [("dealt", 1)])
        self.assertEqual(blocks[0]["on"], [at for at in range(1, 80) if arm[at]])
        self.assertEqual(blocks[0]["off"], [at for at in range(1, 80) if not arm[at]])


class TheRecord(unittest.TestCase):
    def test_the_record_is_the_tree_the_games_the_self_play_and_the_civs(self):
        tree = {"level": 8, "games": 2, "tree": [[0, 2, 1]], "items": ["Scout"]}
        civs = {"rows": [{"name": "Greece", "wins": 1, "losses": 1}], "games": 2}
        games = {"rows": [[8, 1, 1, 0, 12, 20, 1, 2, 3]]}
        with mock.patch.object(civs_page.research_page, "build_orders_record", return_value=tree), \
                mock.patch.object(civs_page.ranks, "civs", return_value=civs), \
                mock.patch.object(civs_page.ranks, "results", return_value=[{}]), \
                mock.patch.object(civs_page, "game_rows", return_value=games), \
                mock.patch.object(civs_page.worth_adding, "worth_adding", return_value={"games": 9}), \
                contextlib.redirect_stderr(io.StringIO()):
            record = civs_page.record(BETA.parent)
        self.assertEqual((record["build_orders"], record["civs"], record["games"], record["worth_adding"]),
                         (tree, civs, games, {"games": 9}))
        # What cannot be read costs the page that figure, never the publish.
        with mock.patch.object(civs_page.research_page, "build_orders_record", side_effect=ValueError("no ledger")), \
                mock.patch.object(civs_page.ranks, "civs", return_value=None), \
                mock.patch.object(civs_page.ranks, "results", return_value=None), \
                mock.patch.object(civs_page, "SELF_PLAY", pathlib.Path("no/such/file.json")), \
                mock.patch.object(civs_page.worth_adding, "worth_adding", side_effect=ValueError("no reports")), \
                contextlib.redirect_stderr(io.StringIO()) as said:
            self.assertIsNone(civs_page.record(BETA.parent))
        self.assertIn("civs_page: the rules not sorted by what they add (no reports)", said.getvalue())
        self.assertIn("civs_page: no tree of build orders (no ledger)", said.getvalue())
        self.assertIn("civs_page: no self-play seats", said.getvalue())

    def test_a_belief_is_named_as_the_game_names_it(self):
        self.assertEqual(civs_page.belief_name("BELIEF_GOD_OF_THE_FORGE"), "God of the Forge")
        self.assertEqual(civs_page.belief_name("BELIEF_LADY_OF_THE_REEDS_AND_MARSHES"), "Lady of the Reeds and Marshes")
        self.assertEqual(civs_page.belief_name("BELIEF_DIVINE_SPARK"), "Divine Spark")
        self.assertEqual(civs_page.belief_name("BELIEF_CROSS_CULTURAL_DIALOGUE"), "Cross-Cultural Dialogue")

    def test_a_games_runs_are_read_as_one_game(self):
        first = {"cities": [1, 14], "pantheon": None, "religion": None}
        later = {"cities": [12, 14, 30, 41], "pantheon": "BELIEF_DIVINE_SPARK",
                 "religion": {"turn": 40, "founder": "BELIEF_TITHE", "follower": "BELIEF_WORK_ETHIC"}}
        # A reloaded run plays a few turns over: only its cities past the
        # first run's last count.
        self.assertEqual(civs_page.merged([first, later]), {
            "cities": [1, 14, 30, 41], "pantheon": "BELIEF_DIVINE_SPARK", "religion": later["religion"]})
        # No first run, no opening: the game is not read.
        self.assertIsNone(civs_page.merged([None, later]))
        held = civs_page.held_marks({"games": [["g", [1, 9, 20], "BELIEF_DIVINE_SPARK", [30, "BELIEF_TITHE", "BELIEF_WORK_ETHIC"]],
                                               ["h", [1], None, None]]})
        self.assertEqual(held["g"]["religion"], {"turn": 30, "founder": "BELIEF_TITHE", "follower": "BELIEF_WORK_ETHIC"})
        self.assertEqual(held["h"], {"cities": [1], "pantheon": None, "religion": None})

    def test_a_game_ends_in_the_victory_of_the_run_that_counts(self):
        """The best outcome any run reached, as `build_games` counts it: a
        defeat outranks a rival's victory, and an unfinished run none."""
        ended = civs_page.endings([
            run("w", "unfinished"), run("w-cont1", "win", victory="VICTORY_TECHNOLOGY"),
            run("r", "rival_victory", victory="VICTORY_CULTURE"),
            run("d", "rival_victory", victory="VICTORY_RELIGIOUS"), run("d-cont1", "defeat"),
            run("s", "unfinished"),
            run("x", "rival_victory", victory="VICTORY_NOT_A_KIND")])
        self.assertEqual(ended, {"w": 1, "r": 2, "d": 0, "s": 0, "x": 0})
        self.assertEqual(len(civs_page.ENDINGS), len(civs_page.TARGET_NAMES))

    def test_a_row_per_game_with_its_level_switch_result_day_cities_and_faith(self):
        # "e" was played against an AI mod nobody rates: in no row and not
        # finished.
        games = [("a", ["a"], True, "2026-11-20", 8), ("b", ["b"], False, "2026-11-22", 8),
                 ("c", ["c"], False, "2026-11-21", 6), ("d", ["d"], False, "2026-11-21", 6),
                 ("e", ["e"], True, "2026-11-19", 8)]
        held = {
            "a": {"cities": [1, 12, 25], "pantheon": "BELIEF_DIVINE_SPARK",
                  "religion": {"turn": 22, "founder": "BELIEF_TITHE", "follower": "BELIEF_WORK_ETHIC"}},
            "b": {"cities": [1, 30], "pantheon": "BELIEF_DIVINE_SPARK", "religion": None},
            "c": {"cities": [1], "pantheon": None, "religion": None},
            "e": {"cities": [1, 9, 14], "pantheon": None, "religion": None},
        }
        with mock.patch.object(civs_page, "finished_games", return_value=games), \
                mock.patch.object(civs_page, "summary_marks", return_value={}), \
                mock.patch.object(civs_page, "summary_invasions", return_value={"b": 0}), \
                mock.patch.object(civs_page.game_progress, "figures", return_value={
                    "a": {"cities50": 6, "rival_cities50": 5, "science100": 81, "victory": 1,
                          "screen": "free-shot-is-taken", "arm": 1},
                    "b": {"screen": "", "arm": -1},
                    "e": {"cities50": 5, "victory": 1, "screen": "", "arm": -1, "rival_mods": ["deity-plus-plus"]}}), \
                mock.patch.object(civs_page.research_page, "switches", return_value={"a": True, "b": False}), \
                mock.patch.object(civs_page.research_page, "summaries", side_effect=lambda source, tags, read: (
                    {"a": "on", "b": "religion_off"} if read is civs_page.research_page.rate_table else {})), \
                mock.patch.object(civs_page, "_held_openings", return_value={
                    # "b"'s opening is in the snapshot alone: a Settler dropped
                    # for Walls, one for a Builder.
                    "b": ["UNIT_SCOUT", "UNIT_SETTLER:dropped", "BUILDING_WALLS", "UNIT_SETTLER:dropped", "UNIT_BUILDER",
                          "UNIT_SETTLER"]}):
            # "a" was won with a Diplomatic victory; "b"'s continuation ended in
            # a rival's Science victory; "c" names no victory.
            out = civs_page.game_rows(BETA.parent, [
                run("a", "win", victory="VICTORY_DIPLOMATIC"), run("b", "unfinished"),
                run("b-cont1", "rival_victory", victory="VICTORY_TECHNOLOGY"), run("c", "defeat")], held, {"a": 41})
        self.assertEqual(out["fields"], ["level", "diplo", "won", "day", "city2", "city3", "pantheon", "founder", "follower", "religion", "invaded", "ended",
                                         "cities50", "rival_cities50", "science100", "victory", "capped100", "short100",
                                         "statue_offered", "statue_started", "statue_built", "dvp_short",
                                         "faith50", "faith100", "science_ours100",
                                         "follow100", "follow150", "rel_progress", "mahabodhi_offered", "mahabodhi_built",
                                         "spaceport", "launches", "space_lost", "space_won", "exoplanet", "offworld", "flight", "rival_flight",
                                         "cities100", "campuses100", "population100", "districts100",
                                         "army50", "army100", "settler_army",
                                         "dvp150", "rival_dvp150", "favor150", "screen", "arm",
                                         "space_offered", "space_ours", "space_share",
                                         "techs100", "rival_techs100", "techs150", "rival_techs150",
                                         "boosted100", "inspired100",
                                         "met50", "seen100", "public100",
                                         "raid_wars", "raid_pillages", "edge_turns", "soft_seen",
                                         "production100", "spent_district", "spent_building", "spent_settler", "spent_builder", "spent_military",
                                         "victories_on"])
        self.assertEqual(out["first"], "2026-11-20")
        self.assertEqual(out["names"], ["Divine Spark", "Tithe", "Work Ethic"])
        self.assertEqual(out["targets"], ["Science", "Culture", "Diplomatic", "Religious", "Domination", "Score"])
        # "a" was dealt the on arm of a screen; "b" none.
        self.assertEqual(out["screens"], ["free-shot-is-taken"])
        # No summary here tells what the games were forced: no block.
        self.assertEqual(out["blocks"], [])
        # Oldest first; "d" has no reading and is only counted as finished.
        # "a" was first invaded on turn 41, "b" never, and of "c" no log says.
        # A game no summary told of its marks reads -1 for each, 0 for its
        # target.
        unread = [-1] * 28
        # No summary held a turn-150 board: the race reads -1.
        race = [-1] * 3
        research = [-1] * 6  # technologies at 100 and 150, then boosted and inspired
        # "a" founded its religion on turn 22; "b" and "c" none. "b" dropped
        # one Settler for a soldier or Walls, by the snapshot of the openings.
        # The space race's Great People trail the row, unread (-1) here,
        # then the research race, and after them what we had found of our
        # rivals and the raids we ran (unread here too).
        people = [-1, -1, -1]
        scouting = [-1] * 7
        spent = [-1] * len(civs_page.SPENT_FIELDS)
        # Last, the table its victories put it in: "b" was played with the
        # Religious victory off too, and no summary says of "c".
        on, religion_off = (1 + [name for name, _ in civs_page.research_page.RATE_TABLES].index(name) for name in ("on", "religion_off"))
        self.assertEqual(out["rows"], [[8, 1, 1, 0, 12, 25, 1, 2, 3, 22, 41, 3, 6, 5, 81, 1, *unread, -1, *race, 1, 1, *people, *research, *scouting, *spent, on],
                                       [6, 2, 0, 1, 0, 0, 0, 0, 0, 0, -1, 0, -1, -1, -1, 0, *unread, -1, *race, 0, -1, *people, *research, *scouting, *spent, 0],
                                       [8, 0, 0, 2, 30, 0, 1, 0, 0, 0, 0, 1, -1, -1, -1, 0, *unread, 1, *race, 0, -1, *people, *research, *scouting, *spent, religion_off]])
        self.assertEqual(out["finished"], {"8": 2, "6": 2})
        self.assertEqual(out["level"], 8)
        self.assertIsNone(out["modded"])

    def test_the_games_against_a_rated_mod_stand_apart(self):
        # From 2026-12-13 nearly every live game was against an AI mod, and
        # the page counted none. "a" and "f" were against Civilization VI's
        # own AI; "b" (by its summary) and "c" (by its ledger row) against a
        # mod the ELO Rankings rate, "d" against two at once, "e" against one
        # nobody rates, and "g" with a rated one ended before it read a thing.
        games = [("a", ["a"], True, "2026-12-01", 8), ("b", ["b"], False, "2026-12-13", 8), ("c", ["c"], True, "2026-12-12", 7),
                 ("d", ["d"], True, "2026-12-14", 8), ("e", ["e"], True, "2026-12-14", 8), ("f", ["f"], False, "2026-12-02", 8),
                 ("g", ["g"], False, "2026-12-14", 8)]
        cities = {"cities": [1, 12], "pantheon": None, "religion": None}
        with mock.patch.object(civs_page, "finished_games", return_value=games) as finished, \
                mock.patch.object(civs_page, "summary_marks", return_value={}), \
                mock.patch.object(civs_page, "summary_invasions", return_value={}), \
                mock.patch.object(civs_page.game_progress, "figures", return_value={
                    "b": {"victory": 1, "cities50": 4, "rival_mods": ["real-strategy"], "screen": "free-shot-is-taken", "arm": 1}, "d": {"rival_mods": ["rhai", "ai-plus"]},
                    "e": {"rival_mods": ["deity-plus-plus"]}, "g": {"rival_mods": ["rhai"]}}), \
                mock.patch.object(civs_page.research_page, "switches", return_value={}), \
                mock.patch.object(civs_page.research_page, "summaries", return_value={}), \
                mock.patch.object(civs_page, "_held_openings", return_value={}):
            out = civs_page.game_rows(BETA.parent, [run("a", "win"), run("b", "defeat"), run("c", "win", rival_mods=["rhai-5"])],
                                      {key: cities for key in "abcdef"}, {})
        # Their ledger rows no longer say so to `finished_games`, which would
        # leave them out.
        self.assertFalse(any("rival_mods" in row for row in finished.call_args.args[0]))
        at = lambda table, name: [row[table["fields"].index(name)] for row in table["rows"]]
        self.assertEqual((at(out, "level"), at(out, "day"), at(out, "won")), ([8, 8], [0, 1], [1, 0]))
        self.assertEqual(out["finished"], {"8": 2})
        modded = out["modded"]
        self.assertEqual(modded["fields"], [*out["fields"], "rival_mod"])
        self.assertEqual((at(modded, "level"), at(modded, "day"), at(modded, "won"), at(modded, "cities50")), ([7, 8], [11, 12], [1, 0], [-1, 4]))
        self.assertEqual([modded["mods"][mod - 1] for mod in at(modded, "rival_mod")], ["RHAI v5.222 Beta", "Real Strategy v2.3.1"])
        self.assertEqual((modded["first"], modded["finished"], modded["newest"]), ("2026-12-01", {"7": 1, "8": 2}, {"7": 11, "8": 12}))
        # A rule dealt at random is as fairly tried against a mod: the live
        # screens read these too, by the file's own list of them.
        self.assertEqual((at(modded, "screen"), at(modded, "arm"), modded["screens"], modded["blocks"]), ([0, 1], [-1, 1], ["free-shot-is-taken"], []))

    def test_the_games_against_mods_go_in_a_file_of_their_own(self):
        # Only a visitor who picks them is sent them: 25 KB of 258 packed.
        def made() -> dict:
            fields = ["level", "won", "day", "cities50", "launches"]
            return {"games": {"fields": fields, "first": "2026-12-01", "rows": [[8, 1, 0, 6, 0]], "finished": {"8": 1}, "level": 8,
                              "modded": {"fields": [*fields, "rival_mod"], "first": "2026-12-01", "rows": [[8, 0, 9, 4, 0, 2]], "mods": ["One", "Two"],
                                         "finished": {"8": 1}, "newest": {"8": 9}}}}
        asks = '<script>const unpackRows = 0, PAGE = [GAMES.modded, MOD_FILE.rest, "level", "won", "day", "cities50"];</script>'
        kept, beside = civs_page.set_apart(civs_page.for_page(made(), asks), asks)
        self.assertEqual(kept["games"]["modded"], {"rest": "mods.json", "newest": {"8": 9}})
        # Cut to the fields the page reads, as the rows it opens on are, and
        # the mod kept, which the slot has no use for.
        self.assertEqual(kept["games"]["fields"], ["level", "won", "day", "cities50"])
        self.assertEqual(beside["fields"], ["level", "won", "day", "cities50", "rival_mod"])
        self.assertEqual((beside["mods"], beside["finished"], beside["first"]), (["One", "Two"], {"8": 1}, "2026-12-01"))
        self.assertIsInstance(beside["rows"], str)
        # A page that reads none is given none.
        plain = asks.replace("GAMES.modded", "GAMES")
        kept, beside = civs_page.set_apart(civs_page.for_page(made(), plain), plain)
        self.assertIsNone(beside)
        self.assertNotIn("modded", kept["games"])
        # Civ Analytics reads a third as many of their fields, in the summary
        # it opens on: they are in its slot, without what they share.
        whole = made()
        whole["games"]["modded"].update(names=["Tithe"], screens=[], blocks=[])
        reads = asks.replace("MOD_FILE.rest", "0")
        kept, beside = civs_page.set_apart(civs_page.for_page(whole, reads), reads)
        self.assertIsNone(beside)
        self.assertEqual(sorted(kept["games"]["modded"]), ["fields", "finished", "first", "mods", "newest", "rows"])
        self.assertEqual(kept["games"]["modded"]["fields"], [*kept["games"]["fields"], "rival_mod"])
        self.assertIsInstance(kept["games"]["modded"]["rows"], str)
        self.assertIn(civs_page.ASKS_FOR_THE_MODS, PAGE)
        self.assertNotIn(civs_page.ASKS_FOR_THE_MODS_FILE, PAGE)
        # Unreviewed asks for the file; with no such game there is none.
        random = (BETA / "random.html").read_text(encoding="utf-8")
        self.assertTrue(civs_page.ASKS_FOR_THE_MODS in random and civs_page.ASKS_FOR_THE_MODS_FILE in random)
        none = made()
        none["games"]["modded"] = None
        self.assertIsNone(civs_page.set_apart(civs_page.for_page(none, asks), asks)[1])
        self.assertEqual(civs_page.set_apart(None, asks), (None, None))
        with tempfile.TemporaryDirectory() as scratch:
            page = pathlib.Path(scratch) / "index.html"
            page.write_text(asks + (BETA / "random.html").read_text(encoding="utf-8"), encoding="utf-8")
            with mock.patch.object(civs_page, "record", return_value=made()), contextlib.redirect_stderr(io.StringIO()), \
                 mock.patch.dict("os.environ", clear=False) as env:
                env.pop("CIVVIS_FILL_CACHE", None)
                self.assertEqual(civs_page.main(["civs_page.py", scratch, str(page)]), 0)
            self.assertEqual(json.loads((page.parent / "mods.json").read_text(encoding="utf-8"))["mods"], ["One", "Two"])
            self.assertIn('"rest":"mods.json"', page.read_text(encoding="utf-8"))

    def test_capital_settlement_pools_online_games_through_turn_five(self):
        rows = [run("a", "win"), run("b", "defeat"), run("b-cont1", "defeat"),
                run("c", "win", "DIFFICULTY_EMPEROR"), run("d", "defeat", "DIFFICULTY_EMPEROR"),
                run("e", "win"), run("f", "defeat"), run("g", "defeat"), run("h", "unfinished"),
                run("i", "defeat"), run("j", "win"), run("later", "defeat"),
                run("standard", "defeat"), run("unknown", "win")]
        # Some capital turns come from the historical snapshot and others
        # from ledger summaries. A continuation is part of the same game.
        # No founding, later founding, and unverified or Standard speed
        # do not count toward any of the five Online-speed buckets.
        held = {key: {"cities": cities} for key, cities in {
            "a": [1, 14], "b": [1], "c": [1], "e": [3], "f": [], "h": [2],
            "j": [5], "later": [6], "standard": [3], "unknown": [4],
        }.items()}
        runs = {row["tag"]: ([], {"speed": "GAMESPEED_ONLINE"}) for row in rows if row["tag"] != "unknown"}
        runs["b-cont1"][1].pop("speed")
        runs["d"][1]["founding_marks"] = {"cities": [2, 13]}
        runs["i"][1]["founding_marks"] = {"cities": [4]}
        runs["standard"][1]["speed"] = "GAMESPEED_STANDARD"
        with tempfile.TemporaryDirectory() as scratch:
            repo = ledger(scratch, rows, runs)
            out = civs_page.game_rows(repo, rows, held)
        self.assertEqual(out["capital_settlement"], {
            # Deity won 3 of its 5 games here and Emperor 1 of its 2.
            1: {"games": 3, "wins": 2, "par": round((0.6 + 0.6 + 0.5) / 3, 4), "odds": 1.0}, 2: {"games": 1, "wins": 0, "par": 0.5, "odds": 1.0},
            3: {"games": 1, "wins": 1, "par": 0.6, "odds": 1.0}, 4: {"games": 1, "wins": 0, "par": 0.6, "odds": 0.8},
            5: {"games": 1, "wins": 1, "par": 0.6, "odds": 1.0},
        })

    def test_a_turn_s_par_is_what_its_levels_alone_would_win(self):
        # Turn 1 looks three times as good as turn 2, and is not: it was
        # played at Prince, and at each level the two turns won alike.
        settled = {(1, 4): [90, 45], (1, 8): [10, 1], (2, 4): [10, 5], (2, 8): [90, 9]}
        out = civs_page.turn_pars(settled)
        self.assertEqual((out[1], out[2]), ({"games": 100, "wins": 46, "par": 0.46, "odds": 1.0}, {"games": 100, "wins": 14, "par": 0.14, "odds": 1.0}))
        self.assertEqual(out[3], {"games": 0, "wins": 0, "par": None, "odds": None})
        self.assertEqual(list(out), list(civs_page.CAPITAL_TURNS))
        # So with two weeks at one level: turn 2 was founded in the good one.
        weeks = {(1, (8, "on", 1)): [90, 0], (1, (8, "on", 2)): [10, 4], (2, (8, "on", 1)): [10, 0], (2, (8, "on", 2)): [90, 36]}
        self.assertEqual([civs_page.turn_pars(weeks)[turn]["par"] for turn in (1, 2)], [0.04, 0.36])
        self.assertIn('"Par " + (100 * par).toFixed(1) + "%"', PAGE)

    def test_the_marks_and_the_target_come_off_the_games_summaries(self):
        first, second, third = "civvis-20261120T010000Z", "civvis-20261120T020000Z", "civvis-20261120T030000Z"
        fourth = "civvis-t12-20261120T040000Z"
        fifth = "civvis-20261120T050000Z"
        board = lambda cities, rivals, science, best, **growth: {"cities": cities, "rival_cities": rivals, "science": science, "rival_science": best, **growth}
        with tempfile.TemporaryDirectory() as scratch:
            repo = ledger(scratch, [], {
                # The first run reaches turn 50; its reload holds turn 100
                # and its own turn 50, which the first run's outranks.
                # Its Statue of Liberty was offered on turn 131; the reload
                # started it on 140 and built it on 166, and ended the game
                # two Diplomatic Victory points short. 9 cities followed our
                # religion at turn 100, which the reload's own turn 100 does
                # not outrank; the reload holds turn 150 (14) and ends the
                # game 61% of the way to a Religious victory. The Mahabodhi
                # Temple was offered on 64 and never built.
                first: ([], {"economy_marks": {"50": board(4, 5, 11.5, 65.7, faith=19.6, military=87, rival_military=227)}, "victory_target": "religious",
                             "diplo_wonder_marks": {"statue_of_liberty": {"offered": 131, "started": None, "built": None},
                                                    "mahabodhi_temple": {"offered": 64, "started": None, "built": None}},
                             "clock_margin": {"lanes": {"diplomatic": {"points_short": 5.0},
                                                        "religious": {"progress": 0.333}}},
                             "religion_marks": {"at": {"100": {"cities_following": 9, "converted": 0}}},
                             "screen_gene": "religion-seat-claims-the-mahabodhi", "screen_arm": "off",
                             # Its capital dropped a Settler for a Slinger, then one
                             # for a Builder it also dropped, then a Warrior: two.
                             "build_order": [["UNIT_SCOUT", 4], ["UNIT_SETTLER", 12, "dropped"], ["UNIT_SLINGER", 13],
                                             ["UNIT_SETTLER", 15, "dropped"], ["UNIT_BUILDER", 17, "dropped"],
                                             ["UNIT_WARRIOR", 18], ["UNIT_SETTLER", 22]],
                             "build_order_reading": 2,
                             # The first run read the race and saw no Spaceport yet,
                             # no Offworld Mission and no flight.
                             "launch_marks": {"spaceport_turn": None, "launches_completed": 0, "last_launch_turn": None,
                                              "offworld_turn": None, "flight_speed": None, "rival_flight_speed": None},
                             # It saw one space person offered, at a tenth of the cost.
                             "space_person_marks": {"offered": 1, "ours": 0, "share": 10, "people": {}},
                             # It stopped before turn 150: 27 technologies at
                             # turn 100 to the best rival's 41.
                             "tech_marks": {"100": {"techs": 27, "rival_techs": 41}},
                             # By turn 100 it had boosted 9 technologies and
                             # inspired 5 civics.
                             "boosts": {"at_t100": {"techs_boosted": 9, "civics_inspired": 5, "techs_researched": 27},
                                        "techs_boosted": 20},
                             # It had met two rivals by turn 50; it opened one war,
                             # pillaged twice, held an edge for ten turns at peace
                             # and let three unescorted civilians pass.
                             "reach_marks": {"at": {"50": {"rivals_met": 2, "rival_cities_seen": 3,
                                                           "rival_cities_public": 9}}},
                             "raid_marks": {"first": 1, "last": 99, "declared": 1, "first_declared": 61,
                                            "pillages": 2, "war_turns": 12, "edge_turns": 10, "soft": 3}}),
                # Its turn 100 counts 3 of 7 cities housing-capped and all 7
                # short of Amenities, 5 of them with a Campus, 40 citizens.
                first + "-cont1": ([], {"economy_marks": {"50": board(1, 9, 0, 1), "100": board(
                    7, 9, 51.0, 183.0, housing_capped=3, amenity_short=7, faith=131.4, campuses=5, districts=11, population=40,
                    military=476, rival_military=896),
                    # At turn 150 we held 14 Diplomatic Victory points to the
                    # best rival's 10 and made 6.6 Favor a turn.
                    "150": board(8, 9, 70.0, 200.0, dvp=14, rival_dvp=10, favor=6.6)},
                    "diplo_wonder_marks": {"statue_of_liberty": {"offered": 150, "started": 140, "built": 166}},
                    "clock_margin": {"lanes": {"diplomatic": {"points_short": 2.0}, "religious": {"progress": 0.614}}},
                    "religion_marks": {"at": {"100": {"cities_following": 3}, "150": {"cities_following": 14}}},
                    # A continuation inherits its game's arm. Its Spaceport stood
                    # on turn 171 and two stages were done before a rival won
                    # with a Science victory on turn 196.
                    "screen_gene": "religion-seat-claims-the-mahabodhi", "screen_arm": "off",
                    # Offworld Mission came on turn 188; our flight never
                    # passed 1 a turn while a rival's reached 6.
                    "launch_marks": {"spaceport_turn": 171, "launches_completed": 2, "last_launch_turn": 190,
                                     "offworld_turn": 188, "flight_speed": 1, "rival_flight_speed": 6},
                    # The reload saw three offered and took one: the run
                    # that saw the most of them leads.
                    "space_person_marks": {"offered": 3, "ours": 1, "share": 42, "people": {}},
                    # The reload's turn 100 does not override the first run's;
                    # its turn 150 is the game's.
                    "tech_marks": {"100": {"techs": 30, "rival_techs": 40}, "150": {"techs": 44, "rival_techs": 63}},
                    # Nor does the reload's count of boosts.
                    "boosts": {"at_t100": {"techs_boosted": 12, "civics_inspired": 7}},
                    # The reload's turn 50 does not outrank the first run's; its
                    # turn 100 had seen 12 of the 30 cities of the rivals met.
                    # Its raid counts add to the first run's.
                    "reach_marks": {"at": {"50": {"rivals_met": 5}, "100": {
                        "rivals_met": 4, "rival_cities_seen": 12, "rival_cities_public": 30}}},
                    "raid_marks": {"first": 100, "last": 196, "declared": 0, "first_declared": None,
                                   "pillages": 3, "war_turns": 0, "edge_turns": 5, "soft": 1},
                    "outcome": {"kind": "victory", "victory_type": "VICTORY_TECHNOLOGY", "won": False, "turn": 196}}),
                # No marks on record, an unknown target, and a best rival
                # with no science and no army.
                second: ([], {"economy_marks": {"100": board(3, 4, 5.0, 0, military=50, rival_military=0)},
                              "victory_target": "space"}),
                # A T12 game: its rivals played Deity ++; its continuation
                # does not repeat the list.
                fourth: ([], {"economy_marks": {"50": board(4, 6, 10.0, 20.0)}, "victory_target": "science",
                              # A met rival's city count could not be read at turn
                              # 100, and the run read no raid.
                              "reach_marks": {"at": {"100": {"rivals_met": 3, "rival_cities_seen": 4,
                                                             "rival_cities_public": None}}},
                              "rival_mods": ["deity-plus-plus"]}),
                fourth + "-cont1": ([], {"victory_target": "science"}),
                # Launched on turn 188; its continuation opened after the
                # launch and first saw the stage on its own first board.
                # Its opening was read another way (before drops were marked).
                fifth: ([], {"victory_target": "science",
                             "build_order": [["UNIT_SCOUT", 4], ["UNIT_SETTLER", 12, "dropped"], ["UNIT_SLINGER", 13]],
                             "build_order_reading": 1,
                             "launch_marks": {"spaceport_turn": 160, "launches_completed": 4, "last_launch_turn": 188}}),
                fifth + "-cont1": ([], {"launch_marks": {"spaceport_turn": 192, "launches_completed": 4,
                                                         "last_launch_turn": 192},
                                        "outcome": {"kind": "victory", "victory_type": "VICTORY_TECHNOLOGY", "won": True, "turn": 203}}),
            })
            out = game_progress.figures(repo, [(first, [first, first + "-cont1"], True, "2026-11-20"),
                                            (second, [second], False, "2026-11-20"), (third, [third], False, "2026-11-20"),
                                            (fourth, [fourth, fourth + "-cont1"], False, "2026-11-20"),
                                            (fifth, [fifth, fifth + "-cont1"], False, "2026-11-20")])
        self.assertEqual(out[first], {"cities50": 4, "rival_cities50": 5, "science100": 28, "victory": 4,
                                      "capped100": 43, "short100": 100,
                                      "statue_offered": 131, "statue_started": 140, "statue_built": 166, "dvp_short": 2,
                                      "faith50": 20, "faith100": 131, "science_ours100": 51,
                                      "follow100": 9, "follow150": 14, "rel_progress": 61,
                                      "mahabodhi_offered": 64, "mahabodhi_built": 0,
                                      "spaceport": 171, "launches": 2, "space_lost": 196, "space_won": 0,
                                      "exoplanet": 0, "offworld": 188, "flight": 1, "rival_flight": 6,
                                      "cities100": 7, "campuses100": 71, "population100": 40, "districts100": 11,
                                      "army50": 38, "army100": 53, "settler_army": 2,
                                      "dvp150": 14, "rival_dvp150": 10, "favor150": 7,
                                      "screen": "religion-seat-claims-the-mahabodhi", "arm": 0,
                                      "space_offered": 3, "space_ours": 1, "space_share": 42,
                                      "techs100": 27, "rival_techs100": 41, "techs150": 44, "rival_techs150": 63,
                                      "boosted100": 9, "inspired100": 5,
                                      "met50": 2, "seen100": 12, "public100": 30,
                                      "raid_wars": 1, "raid_pillages": 5, "edge_turns": 15, "soft_seen": 4,
                                      **dict.fromkeys(civs_page.SPENT_FIELDS, -1)})
        # A summary from before 2026-12-07 holds no growth counts and no
        # wonder reading; its Statue reads 0 (never) only once it has one.
        self.assertEqual(out[second], {"cities50": -1, "rival_cities50": -1, "science100": -1, "victory": 0,
                                       "capped100": -1, "short100": -1,
                                       "statue_offered": -1, "statue_started": -1, "statue_built": -1, "dvp_short": -1,
                                       "faith50": -1, "faith100": -1, "science_ours100": 5,
                                       "follow100": -1, "follow150": -1, "rel_progress": -1,
                                       "mahabodhi_offered": -1, "mahabodhi_built": -1,
                                       "spaceport": -1, "launches": -1, "space_lost": 0, "space_won": 0,
                                       "exoplanet": -1, "offworld": -1, "flight": -1, "rival_flight": -1,
                                       "cities100": 3, "campuses100": -1, "population100": -1, "districts100": -1,
                                       "army50": -1, "army100": -1, "settler_army": -1,
                                       "dvp150": -1, "rival_dvp150": -1, "favor150": -1,
                                       "screen": "", "arm": -1,
                                       "space_offered": -1, "space_ours": -1, "space_share": -1,
                                       "techs100": -1, "rival_techs100": -1, "techs150": -1, "rival_techs150": -1,
                                       "boosted100": -1, "inspired100": -1,
                                       "met50": -1, "seen100": -1, "public100": -1,
                                       "raid_wars": -1, "raid_pillages": -1, "edge_turns": -1, "soft_seen": -1,
                                       **dict.fromkeys(civs_page.SPENT_FIELDS, -1)})
        # A total a met rival's unread count leaves partial is unread, and
        # a game whose runs read no raid has no raid counts.
        self.assertEqual([out[fourth][field] for field in ("met50", "seen100", "public100", "raid_wars", "soft_seen")],
                         [-1, 4, -1, -1, -1])
        # A game with no summary at all is not in the answer.
        self.assertNotIn(third, out)
        # The Exoplanet launch is the earliest any run saw all four stages.
        self.assertEqual(out[fifth]["exoplanet"], 188)
        # And the Science victory that ended it was ours, not a rival's.
        self.assertEqual((out[fifth]["space_won"], out[fifth]["space_lost"]), (203, 0))
        # An opening read another way than the reader reads now is unread.
        self.assertEqual(out[fifth]["settler_army"], -1)
        # Only a game against an AI mod carries `rival_mods`.
        self.assertTrue(out[fourth]["rival_mods"])
        self.assertEqual(out[fourth]["cities50"], 4)
        self.assertNotIn("rival_mods", out[first])
        self.assertNotIn("rival_mods", out[second])

    def test_a_reload_whose_first_run_left_no_summary_does_not_say_its_turn_100(self):
        """Resumed at turn 187, it read its board there for turn 100's: "our"
        49 technologies stood among games with 26 until 2026-12-24."""
        lost, kept = "civvis-20261107T010000Z", "civvis-20261107T020000Z"
        late = {"tech_marks": {"100": {"techs": 49, "rival_techs": 76}, "150": {"techs": 49, "rival_techs": 76}},
                "boosts": {"at_t100": {"techs_boosted": 0, "civics_inspired": 0}}, "victory_target": "culture",
                "economy_marks": {"150": {"cities": 7, "science": 80, "rival_science": 200}}}
        with tempfile.TemporaryDirectory() as scratch:
            repo = ledger(scratch, [run(lost + "-cont1", "rival_victory"), run(kept + "-cont1", "rival_victory")],
                          {lost + "-cont1": ([], late), kept: ([], {"victory_target": "culture"}), kept + "-cont1": ([], late)})
            out = game_progress.figures(repo, [(tag, [tag, tag + "-cont1"], False, "2026-11-07") for tag in (lost, kept)])
        read = lambda tag: [out[tag][field] for field in ("techs100", "rival_techs100", "techs150", "rival_techs150", "boosted100", "inspired100")]
        self.assertEqual(read(lost), [-1] * 6)
        self.assertEqual(read(kept), [49, 76, 49, 76, 0, 0])
        # Its other word stands, for the marks that say when they were read.
        self.assertEqual((out[lost]["victory"], out[lost]["dvp150"]), (civs_page.TARGETS.index("culture") + 1, -1))


class TheSnapshots(unittest.TestCase):
    def test_the_marks_are_read_off_the_event_logs_or_the_summaries(self):
        first, second, third = "civvis-20261120T010000Z", "civvis-20261120T020000Z", "civvis-20261120T030000Z"
        rows = [run(first, "win"), run(first + "-cont1", "win"), run(second, "defeat", "DIFFICULTY_EMPEROR"),
                run(third, "rival_victory"), run("civvis-20261120T040000Z-cont1", "defeat")]
        pantheon = {"kind": "order_verified", "order_kind": "pantheon", "turn": 18, "verb": "BELIEF_DIVINE_SPARK"}
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()):
            repo = ledger(scratch, rows, {
                first: ([found(1, 1), found(14, 2), {"kind": "state", "turn": 15}], {}),
                # The game's second run founds its third city and its pantheon.
                first + "-cont1": ([found(14, 2), found(31, 3), pantheon], {}),
                second: ([found(1, 1), found(20, 2)], {}),
                # Its summaries carry the reading: left to them.
                third: ([found(1, 1)], {"founding_marks": {"cities": [1, 9, 15], "pantheon": None, "religion": None}}),
                # A game whose first run was never published.
                "civvis-20261120T040000Z-cont1": ([found(150, 9)], {}),
            })
            out = repo / "out" / "game_marks.json"
            self.assertEqual(civs_page.main(["civs_page.py", "--marks", scratch, str(out)]), 0)
            taken = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(taken["games"], [[first, [1, 14, 31], "BELIEF_DIVINE_SPARK", None], [second, [1, 20], None, None]])
            self.assertEqual(out.read_text(encoding="utf-8"), civs_page.written(taken))
            # On the page: the snapshot's games and the summary's.
            (repo / civs_page.MARKS).parent.mkdir(parents=True, exist_ok=True)
            (repo / civs_page.MARKS).write_text(out.read_text(encoding="utf-8"), encoding="utf-8")
            record = civs_page.record(repo)["games"]
        self.assertEqual(sorted(row[0] for row in record["rows"]), [6, 8, 8])
        self.assertEqual(sorted((row[4], row[5]) for row in record["rows"]), [(9, 15), (14, 31), (20, 0)])
        self.assertEqual(record["finished"], {"6": 1, "8": 3})

    def test_the_first_invasions_are_read_off_the_event_logs_or_the_summaries(self):
        """Operator 2026-11-24: "a chart of the win odds by the turn that a
        civ is first invaded by another civ"."""
        first, second, third = "civvis-20261120T010000Z", "civvis-20261120T020000Z", "civvis-20261120T030000Z"
        fifth, sixth = "civvis-20261120T050000Z", "civvis-20261120T060000Z"
        rows = [run(first, "win"), run(first + "-cont1", "win"), run(second, "defeat"),
                run(third, "rival_victory"), run("civvis-20261120T040000Z-cont1", "defeat"),
                run(fifth, "defeat"), run(sixth, "defeat")]
        seat = {"kind": "seat", "local_player": 0}
        land = {"kind": "tiles", "turn": 1, "plots": [{"x": 5, "y": 5, "o": 0}, {"x": 9, "y": 9, "o": -1}]}
        board = lambda turn: {"kind": "state", "turn": turn, "rivals": [{"player": 1, "civ": "CIVILIZATION_CHINA"}]}
        attack = lambda turn, at, by=1: {"kind": "combat", "turn": turn, "against_us": True,
                                         "attacker": {"player": by, "type": "unit", "x": 0, "y": 0},
                                         "defender": {"player": 0, "type": "unit", "x": at[0], "y": at[1]}}
        def preach(turn):
            fight = attack(turn, (5, 5))
            fight["attacker"]["kind"], fight["defender"]["kind"] = "UNIT_APOSTLE", "UNIT_MISSIONARY"
            return fight

        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()):
            repo = ledger(scratch, rows, {
                # Out past our borders on turn 20; the game's second run
                # sees China on our land on turn 120.
                first: ([seat, land, board(1), attack(20, (9, 9)), board(100)], {}),
                first + "-cont1": ([seat, land, board(98), attack(120, (5, 5)), board(160)], {}),
                # Only barbarians attacked: never invaded, through turn 80.
                second: ([seat, land, board(1), attack(30, (5, 5), by=63), board(80)], {}),
                # Its summary carries the reading: left to it.
                third: ([seat, land, board(1)], {"first_invasion": {"turn": 33, "by": "CIVILIZATION_CHINA", "from": 1, "through": 90},
                                                 "finished_utc": "2026-12-05T01:00:00Z"}),
                # A summary from before #6196, whose invasion was an Apostle
                # striking a Missionary: the log is read, and has China's
                # army on turn 60. Never invaded was never in doubt.
                fifth: ([seat, land, board(1), preach(33), board(50), attack(60, (5, 5)), board(80)],
                        {"first_invasion": {"turn": 33, "by": "CIVILIZATION_CHINA", "from": 1, "through": 80}, "finished_utc": "2026-11-27T01:00:00Z"}),
                sixth: ([seat, land, board(1)], {"first_invasion": {"turn": None, "by": None, "from": 1, "through": 70}, "finished_utc": "2026-11-27T01:00:00Z"}),
                # A game whose first run was never published.
                "civvis-20261120T040000Z-cont1": ([seat, land, board(150), attack(151, (5, 5))], {}),
            })
            out = repo / "out" / "first_invasions.json"
            self.assertEqual(civs_page.main(["civs_page.py", "--invasions", scratch, str(out)]), 0)
            taken = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(taken["games"], [[first, 120, 160], [second, 0, 80], [fifth, 60, 80]])
            self.assertEqual(out.read_text(encoding="utf-8"), civs_page.written(taken))
            # A refresh keeps what it holds and asks again only of the game
            # it could not read.
            with mock.patch.object(civs_page, "read_invasion", return_value=None) as asked:
                self.assertEqual(civs_page.invasions_snapshot(repo, taken)["games"], taken["games"])
            self.assertEqual([call.args[1] for call in asked.call_args_list], [["civvis-20261120T040000Z", "civvis-20261120T040000Z-cont1"]])
            self.assertEqual(civs_page.held_invasions(taken), {first: 120, second: 0, fifth: 60})
            games = [game[:4] for game in civs_page.finished_games(civs_page.ranks.results(repo))]
            self.assertEqual(civs_page.summary_invasions(repo, games), {third: 33, sixth: 0})
            # On the page: the snapshot's games and the summary's, in its field.
            with mock.patch.object(civs_page, "held_marks", return_value={
                    key: {"cities": [1], "pantheon": None, "religion": None} for key in (first, second, third, fifth, sixth)}):
                (repo / civs_page.INVASIONS).parent.mkdir(parents=True, exist_ok=True)
                (repo / civs_page.INVASIONS).write_text(out.read_text(encoding="utf-8"), encoding="utf-8")
                (repo / civs_page.MARKS).write_text('{"games": []}', encoding="utf-8")
                record = civs_page.record(repo)["games"]
        invaded = record["fields"].index("invaded")
        self.assertEqual(sorted(row[invaded] for row in record["rows"]), [0, 0, 33, 60, 120])
        self.assertIsNone(civs_page.merged_invasion([None, {"turn": 151, "through": 160}]))

    def test_a_game_from_before_the_readers_is_read_off_its_log(self):
        """The figures whose readers came in December (`LATE_FIELDS`), for the
        games played before: read once off the logs into a snapshot, which
        the page's rows take."""
        early, whole, lost = "civvis-20261120T010000Z", "civvis-20261215T020000Z", "civvis-20261120T030000Z"
        rows = [run(early, "win"), run(early + "-cont1", "win"), run(whole, "defeat"), run(lost, "defeat")]
        seat = {"kind": "seat", "local_player": 0}

        def board(turn, ours, theirs):
            return {"kind": "state", "turn": turn, "military": ours, "public_stats": {}, "science": 1, "cities": [{"id": 1, "x": 5, "y": 5}],
                    "rivals": [{"player": 1, "civ": "CIVILIZATION_CHINA", "military": theirs}]}

        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()):
            repo = ledger(scratch, rows, {
                # Its summary knows the economy, and nothing of the armies.
                early: ([seat, board(1, 20, 20), board(50, 30, 120), board(60, 30, 120)],
                        {"economy_marks": {"50": {"cities": 4}}, "victory_target": "science"}),
                early + "-cont1": ([seat, board(58, 30, 120), board(100, 90, 120), board(120, 90, 120)], {}),
                # Every reader was in place: left to its summary.
                whole: ([seat, board(1, 20, 20), board(50, 60, 120)],
                        {"economy_marks": {"50": {"military": 10, "rival_military": 100}}, "raid_marks": {"declared": 2}, "space_person_marks": {"offered": 0}}),
                # A summary and no log: asked again next time.
                lost: ([], {"victory_target": "science"}),
            })
            out = repo / civs_page.LATE_MARKS
            self.assertEqual(civs_page.main(["civs_page.py", "--late-marks", scratch, str(out)]), 0)
            taken = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual((taken["fields"], [game[0] for game in taken["games"]]), (list(civs_page.LATE_FIELDS), [early]))
            figures = civs_page.held_late(taken)
            told = figures[early]
            # A game's runs are read as one game, and a turn it never had is -1.
            self.assertEqual((told["army50"], told["army100"], told["raid_wars"], told["met50"], told["dvp150"]), (25, 75, 0, 1, -1))
            # A refresh keeps what it holds and asks again only of the game
            # it could not read.
            asked = []
            with mock.patch.object(civs_page, "late_figures", side_effect=lambda source, game, fields: asked.append(game[0])), \
                    mock.patch("concurrent.futures.ProcessPoolExecutor", concurrent.futures.ThreadPoolExecutor):
                self.assertEqual(civs_page.late_snapshot(repo, taken)["games"], taken["games"])
            self.assertEqual(asked, [lost])
            # On the page: the log's word for the first game, its summary's
            # for the second.
            held = {key: {"cities": [1], "pantheon": None, "religion": None} for key in (early, whole)}
            page = civs_page.game_rows(repo, rows, held, {}, figures)
        at = page["fields"].index
        self.assertEqual([[row[at(field)] for field in ("cities50", "victory", "army50", "army100", "raid_wars")] for row in page["rows"]],
                         [[4, 1, 25, 75, 0], [-1, 0, 10, -1, 2]])
        # Every one of them is a figure of the rows.
        self.assertLessEqual(set(civs_page.LATE_FIELDS), set(civs_page.FIELDS))

    def test_what_our_production_went_to_is_read_off_the_logs_of_older_games(self):
        """`civ6_ladder.production_spent`, whose reader came on 2026-12-24: a
        snapshot of its own (`--production`), over a game's runs."""
        early, short, whole = "civvis-20261120T010000Z", "civvis-20261120T020000Z", "civvis-20261225T020000Z"
        rows = [run(early, "win"), run(early + "-cont1", "win"), run(short, "defeat"), run(whole, "defeat")]

        def boards(first, last, producing, made=10):
            return [{"kind": "state", "turn": turn, "public_stats": {"production": made}, "science": 1,
                     "cities": [{"id": 1, "producing": producing, "yields": {"production": made}}]} for turn in range(first, last + 1)]

        spent = {"turns": 50, "district": 10, "building": 20, "settler": 0, "builder": 0, "army": 60, "walls": 5, "other": 5}
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()):
            repo = ledger(scratch, rows, {
                # Two runs, as one game: thirty turns of soldiers, twenty of Campuses.
                early: (boards(40, 80, "UNIT_ARCHER"), {"victory_target": "science"}),
                early + "-cont1": (boards(81, 100, "DISTRICT_CAMPUS"), {}),
                # Over at turn 90: forty turns are too few to say.
                short: (boards(40, 90, "UNIT_ARCHER"), {}),
                whole: ([], {"production_spent": {"51": spent}, "economy_marks": {"100": {"production": 81.6}}}),
            })
            out = repo / civs_page.PRODUCTION
            self.assertEqual(civs_page.main(["civs_page.py", "--production", scratch, str(out)]), 0)
            taken = json.loads(out.read_text(encoding="utf-8"))
            self.assertIn("--production", taken["about"])
            self.assertEqual((taken["fields"], taken["games"]), (
                ["production100", "spent_district", "spent_building", "spent_settler", "spent_builder", "spent_military"],
                [[early, 10, 40, 0, 0, 0, 60], [short, -1, -1, -1, -1, -1, -1]]))
            (repo / civs_page.MARKS).write_text('{"games": []}', encoding="utf-8")
            held = {key: {"cities": [1], "pantheon": None, "religion": None} for key in (early, whole)}
            with mock.patch.object(civs_page, "held_marks", return_value=held):
                page = civs_page.record(repo)["games"]
        at = page["fields"].index
        self.assertEqual([[row[at(field)] for field in ("won", "production100", "spent_district", "spent_military")] for row in page["rows"]],
                         [[1, 10, 40, 60], [0, 82, 10, 65]])
        # A page that asks what it went to is given the sums, not five
        # figures a game: games, then each use's sum and sum of squares.
        asked = civs_page.for_page({"games": page}, 'F("won") GAMES.spending')["games"]
        self.assertEqual((asked["fields"], asked["rows"]), (["won"], [[1], [0]]))
        self.assertEqual(asked["spending"], {
            "by": ["level", "diplo", "victories_on", "victory", "won"], "uses": ["district", "building", "settler", "builder", "military"],
            "rows": [[8, *asked["spending"]["rows"][0][1:3], 0, 0, 1, 10, 100, 20, 400, 0, 0, 0, 0, 65, 4225],
                     [8, *asked["spending"]["rows"][1][1:3], 1, 1, 1, 40, 1600, 0, 0, 0, 0, 0, 0, 60, 3600]]})
        self.assertNotIn("spending", civs_page.for_page({"games": page}, 'F("won")')["games"])

    def test_the_filler_says_how_many_games_it_wrote_not_how_many_columns(self):
        """Packed rows run by columns since #9056, and the message counted
        the 65 columns of 2,730 games."""
        games = {"fields": ["level", "won"], "rows": [[8, 1], [7, 0], [6, 1]], "names": [], "screens": []}
        with tempfile.TemporaryDirectory() as scratch:
            for unpacks, how in (("", "plain"), (civs_page.UNPACKS + "0; ", "packed")):
                page = pathlib.Path(scratch) / f"{how}.html"
                page.write_text(f'<script type="application/json" id="civ-data"></script><script>{unpacks}F("level"); F("won"); GAMES.rows</script>', encoding="utf-8")
                said = io.StringIO()
                with mock.patch.object(civs_page, "record", return_value={"games": games}), contextlib.redirect_stderr(said), \
                        mock.patch.dict("os.environ", {"CIVVIS_FILL_CACHE": ""}):
                    self.assertEqual(civs_page.main(["civs_page.py", scratch, str(page)]), 0)
                self.assertIn("wrote 3 games' cities and faith", said.getvalue(), how)

    def test_a_card_and_a_tech_are_named_as_the_game_names_them(self):
        self.assertEqual(civs_page.type_name("POLICY_GOD_KING"), "God King")
        self.assertEqual(civs_page.type_name("POLICY_GOV_CLASSICAL_REPUBLIC"), "Republican Legacy")
        self.assertEqual(civs_page.type_name("POLICY_FIVE_YEAR_PLAN"), "Five-Year Plan")
        self.assertEqual(civs_page.type_name("POLICY_FEED_THE_TROOPS"), "Hard Tack")
        self.assertEqual(civs_page.type_name("POLICY_LEVEE_EN_MASSE"), "Lev\u00e9e en Masse")
        self.assertEqual(civs_page.type_name("TECH_THE_WHEEL"), "The Wheel")
        self.assertEqual(civs_page.type_name("TECH_ADVANCED_AI"), "Advanced AI")
        self.assertEqual(civs_page.type_name("TECH_ANIMAL_HUSBANDRY"), "Animal Husbandry")

    def test_a_games_runs_cards_and_techs_are_read_as_one_game(self):
        first = {"first": 1, "last": 60, "techs": {"TECH_MINING": 9, "TECH_POTTERY": 20},
                 "policies": {"POLICY_DISCIPLINE": [[9, 30]], "POLICY_GOD_KING": [[9, 58]]},
                 "offers": {"POLICY_DISCIPLINE": [[9, 60]], "POLICY_GOD_KING": [[9, 58]]}}
        # The game reloaded at turn 55: its next run plays 55 to 60 over.
        later = {"first": 55, "last": 90, "techs": {"TECH_MINING": 55, "TECH_WRITING": 70},
                 "policies": {"POLICY_GOD_KING": [[55, 61]], "POLICY_AGOGE": [[62, 90]]},
                 "offers": {"POLICY_GOD_KING": [[55, 61]], "POLICY_AGOGE": [[62, 90]], "POLICY_RAID": [[80, 90]]}}
        game = civs_page.merged_policy_tech([first, None, later])
        self.assertEqual(game, {
            "first": 1, "last": 90,
            "techs": {"TECH_MINING": 9, "TECH_POTTERY": 20, "TECH_WRITING": 70},
            "policies": {"POLICY_AGOGE": [[62, 90]], "POLICY_DISCIPLINE": [[9, 30]], "POLICY_GOD_KING": [[9, 61]]},
            "offers": {"POLICY_AGOGE": [[62, 90]], "POLICY_DISCIPLINE": [[9, 60]], "POLICY_GOD_KING": [[9, 61]], "POLICY_RAID": [[80, 90]]},
        })
        self.assertIsNone(civs_page.merged_policy_tech([None]))
        # A run whose boards never said what was on offer leaves the game's
        # unsaid; one read before the offers were leaves it to be read again.
        silent = civs_page.merged_policy_tech([first, {**later, "offers": None}])
        unread = civs_page.merged_policy_tech([first, {key: value for key, value in later.items() if key != "offers"}])
        self.assertIsNone(silent["offers"])
        self.assertNotIn("offers", unread)
        self.assertEqual([civs_page.unoffered(one) for one in (game, silent, unread)], [False, False, True])
        # Boards that never carried the slots read no cards, not no card.
        self.assertIsNone(civs_page.merged_policy_tech([{"first": 1, "last": 9, "techs": {}, "policies": None}])["policies"])
        # The snapshot holds each name once, at its place, and gives the game back.
        snapshot = civs_page.policy_tech_snapshot({"g": game, "h": {"first": 1, "last": 9, "techs": {"TECH_MINING": 5}, "policies": None}})
        self.assertEqual(snapshot["games"][1], ["h", 1, 9, [5], None])
        self.assertEqual(civs_page.held_policy_tech(json.loads(civs_page.written(snapshot)))["g"], game)
        # A refresh keeps every place and adds the new names after.
        again = civs_page.policy_tech_snapshot({"i": {"first": 1, "last": 9, "techs": {"TECH_ARCHERY": 4}, "policies": {"POLICY_SURVEY": [[3, 9]]}}}, snapshot)
        self.assertEqual(again["techs"][:len(snapshot["techs"])], snapshot["techs"])
        self.assertEqual(again["cards"][:len(snapshot["cards"])], snapshot["cards"])
        self.assertEqual(civs_page.held_policy_tech(again)["g"], game)
        # A game whose boards never said is held as such, and one from before
        # the cards on offer were read says nothing of them.
        self.assertEqual(civs_page.held_policy_tech(civs_page.policy_tech_snapshot({"g": silent, "u": unread})), {"g": silent, "u": unread})

    def test_a_card_counts_once_a_span_and_against_the_games_still_playing(self):
        span = civs_page.CARD_SPAN
        games = [
            {"won": True, "first": 1, "last": 35, "policies": {"POLICY_GOD_KING": [[9, 12], [15, 18]], "POLICY_AGOGE": [[25, 35]]}, "offers": {"POLICY_AGOGE": [[25, 35]]}},
            {"won": False, "first": 1, "last": 15, "policies": {"POLICY_GOD_KING": [[9, 15]]}, "offers": {"POLICY_GOD_KING": [[9, 15]]}},
        ] + [{"won": False, "first": 1, "last": 5, "policies": {"POLICY_GOD_KING": [[3, 4]]}, "offers": {}}] * 3
        with mock.patch.object(civs_page, "CARD_GAMES", 1):
            table = civs_page.card_table(games, ["POLICY_AGOGE", "POLICY_GOD_KING"])
        self.assertEqual((table["games"], table["wins"]), (5, 1))
        # Every game in turns 1-10, two in 11-20, one in 21-30 and 31-40.
        self.assertEqual(table["base"][:10], [5, 1, 2, 1, 1, 1, 1, 1, 0, 0])
        self.assertEqual(len(table["base"]), 2 * civs_page.CARD_SPANS)
        rows = {row[0]: row for row in table["rows"]}
        # God King: in five games, in play in turns 1-10 in all of them and in
        # 11-20 in two, its two runs there counting the first game once.
        self.assertEqual(rows[1], [1, 5, 1, 0, 5, 1, 2, 1])
        # Agoge: one game, from turns 21-30 on.
        self.assertEqual(rows[0], [0, 1, 1, 2, 1, 1, 1, 1])
        # The pars, in thousandths: with one cohort, the games that were
        # offered the card or slotted it.
        self.assertEqual(table["pars"], [[1000, 1000], [200, 500]])
        # Best win rate first; a card in fewer than `CARD_GAMES` games is not listed.
        self.assertEqual([row[0] for row in table["rows"]], [0, 1])
        self.assertEqual([row[0] for row in civs_page.card_table(games, ["POLICY_AGOGE", "POLICY_GOD_KING"])["rows"]], [1])
        # A turn past the last span stands in it.
        late = civs_page.card_table([{"won": True, "first": 240, "last": 260, "policies": {"POLICY_AGOGE": [[255, 260]]}, "offers": {}}] * 5, ["POLICY_AGOGE"])
        self.assertEqual(late["rows"], [[0, 5, 5, civs_page.CARD_SPANS - 1, 5, 5]])
        self.assertEqual(late["pars"], [[1000]])
        self.assertEqual(span, 10)

    def test_a_card_is_read_against_the_games_that_could_slot_it(self):
        # Ten games went well and won half, and they alone unlocked the Space
        # Agency; ten went badly and won none. Beside every game still being
        # played its 40% is 15 points over par, and beside those it was on
        # offer to 10 under. Agoge was on offer to all in turns 1-10 alone.
        early = {"POLICY_AGOGE": [[1, 9]]}
        well, badly = {**early, "POLICY_SPACE": [[11, 20]]}, early
        games = [{"won": i in (0, 1, 5, 6, 7), "first": 1, "last": 20, "offers": well,
                  "policies": {"POLICY_SPACE": [[12, 20]]} if i < 5 else {"POLICY_AGOGE": [[2, 9]]}} for i in range(10)]
        games += [{"won": False, "first": 1, "last": 20, "offers": badly, "policies": {}} for _ in range(10)]
        table = civs_page.card_table(games, ["POLICY_AGOGE", "POLICY_SPACE"])
        self.assertEqual(list(zip(table["rows"], table["pars"])), [([0, 5, 3, 0, 5, 3], [250]), ([1, 5, 2, 1, 5, 2], [500])])

    def test_a_card_and_a_tech_are_read_against_their_own_weeks_games(self):
        # Ten games of a week that lost nearly all, ten of one that won half.
        # Chivalry was slotted in the first week alone, and Raid in half of
        # the second's games, all of them won.
        self.assertEqual(civs_page.cohort("on", "2026-12-20"), ("on", "2026-12-14", None))
        self.assertEqual(civs_page.cohort("off", "2026-12-21", "science"), ("off", "2026-12-21", "science"))
        early, late = civs_page.cohort("on", "2026-11-09"), civs_page.cohort("on", "2026-11-23")
        both = {"POLICY_CHIVALRY": [[1, 10]], "POLICY_RAID": [[1, 10]]}
        games = [{"won": i == 0, "first": 1, "last": 10, "cohort": early, "techs": {"TECH_POTTERY": 5, "TECH_MINING": 9},
                  "policies": {"POLICY_CHIVALRY": [[3, 10]]}, "offers": both} for i in range(10)]
        games += [{"won": i < 5, "first": 1, "last": 10, "cohort": late, "techs": {"TECH_MINING": 5, "TECH_POTTERY": 9},
                   "policies": {"POLICY_RAID": [[3, 10]]} if i < 5 else {}, "offers": both} for i in range(10)]
        table = civs_page.card_table(games, ["POLICY_CHIVALRY", "POLICY_RAID"])
        self.assertEqual(table["base"][:2], [20, 6])
        self.assertEqual(list(zip(table["rows"], table["pars"])), [([1, 5, 5, 0, 5, 5], [500]), ([0, 10, 1, 0, 10, 1], [100])])
        # Mining came first in the week that won half and second in the other,
        # and each half won its par: the week's edge is not the tech's.
        self.assertEqual(self.mining(games), [10, 5, 10, 1, 500, 100])

    def test_a_card_and_a_tech_are_read_against_games_aimed_at_the_same_victory(self):
        # One week, one set of victories: of the twenty games told to aim for
        # the Religious victory ten won, and none of the twenty told to aim
        # for Science. Scripture was slotted in all the religious games and
        # Raid in five of the others, and neither did better than its own.
        card = lambda name: {"offers": {"POLICY_SCRIPTURE": [[1, 40]], "POLICY_RAID": [[1, 40]]}, "policies": {name: [[1, 40]]} if name else {}}
        runs = [(aim, i < won, f"civvis-20261124T{at:02}{i:02}00Z", card(name if i < games else None))
                for at, (aim, won, name, games) in enumerate((("religious", 10, "POLICY_SCRIPTURE", 20), ("science", 0, "POLICY_RAID", 5))) for i in range(20)]
        summaries = {tag: ([], {"victory_target": aim, "seat": {"victories": {"diplomatic": False, "religious": True}},
                                "policy_tech_marks": {"first": 1, "last": 40, "techs": {"TECH_POTTERY": 4}, **marks}}) for aim, _, tag, marks in runs}
        rows = [run(tag, "win" if won else "defeat") for _, won, tag, _ in runs]
        with tempfile.TemporaryDirectory() as scratch:
            found = civs_page.policy_tech(ledger(scratch, rows, summaries), rows, {})
        table = found["tables"]["8/any/all"]
        table = found["tables"].get(table.get("same"), table)["cards"]
        self.assertEqual({found["cards"][row[0]]: (row[1], row[2], pars[0]) for row, pars in zip(table["rows"], table["pars"])},
                         {"Scripture": (20, 10, 500), "Raid": (5, 0, 0)})

    def mining(self, games: list[dict]) -> list[int]:
        """The games that took Mining early and late, their wins and pars."""
        techs = ["TECH_MINING", "TECH_POTTERY"]
        return next(row[8:] for row in civs_page.tech_table(games, techs)["rows"] if row[0] == 0)

    def test_a_tech_is_early_by_its_place_in_the_order_and_not_by_its_turn(self):
        # The fast games won 8 in 10 and the slow 2 in 10, whichever tech was
        # first. By the turn, Mining had early won 14 of 20 and late 6.
        games = [{"won": i < (8 if fast else 2), "techs": {"TECH_MINING": a, "TECH_POTTERY": b}}
                 for fast, turns in ((True, (5, 9)), (False, (20, 30))) for a, b in (turns, turns[::-1]) for i in range(10)]
        self.assertEqual(self.mining(games), [20, 10, 20, 10, 500, 500])

    def test_a_tech_an_attack_brings_forward_is_read_against_the_games_attacked(self):
        # Games invaded by Mining's middle turn lost, and mostly took it
        # first; the rest won half. The loss is the invasion's: each side won
        # its par. An invasion after that turn is none yet.
        first, second = {"TECH_MINING": 5, "TECH_POTTERY": 9}, {"TECH_POTTERY": 3, "TECH_MINING": 5}
        games = [{"won": invaded != 4 and i % 2 == 0, "invaded": invaded, "techs": techs}
                 for invaded, techs, n in ((4, first, 16), (4, second, 4), (0, first, 2), (60, first, 2), (0, second, 8), (60, second, 8)) for i in range(n)]
        self.assertEqual(self.mining(games), [20, 2, 20, 8, 100, 400])

    def test_the_techs_are_ranked_by_the_order_they_were_really_researched(self):
        techs = ["TECH_MINING", "TECH_POTTERY", "TECH_WRITING"]
        games = [
            {"won": True, "techs": {"TECH_MINING": 5, "TECH_POTTERY": 9, "TECH_WRITING": 20}},
            {"won": False, "techs": {"TECH_POTTERY": 6, "TECH_MINING": 8}},
            # Two techs on one turn share the middle of their places.
            {"won": False, "techs": {"TECH_MINING": 7, "TECH_POTTERY": 7, "TECH_WRITING": 9}},
        ]
        table = civs_page.tech_table(games, techs)
        self.assertEqual((table["games"], table["wins"]), (3, 1))
        rows = {techs[row[0]]: row for row in table["rows"]}
        # Mining: places 1, 2 and 1.5 (its quartiles to the half); before
        # Pottery and Writing in the first game, after Pottery in the second,
        # level with Pottery and before Writing in the third: 3.5 of 5.
        self.assertEqual(rows["TECH_MINING"][:8], [0, 3, 1, 7, 1, 1.5, 2, 700])
        # Won one of the two games that took it at place 1.5 or sooner, none of
        # the one that took it later.
        # Its games are one cohort, so the par of both is its win rate.
        self.assertEqual(rows["TECH_MINING"][8:], [2, 1, 1, 0, 333, 333])
        # Writing came last in both its games, a place ahead of nothing.
        self.assertEqual(rows["TECH_WRITING"][1:3], [2, 1])
        self.assertEqual(rows["TECH_WRITING"][7], 0)
        self.assertEqual([techs[row[0]] for row in table["rows"]], ["TECH_MINING", "TECH_POTTERY", "TECH_WRITING"])
        # The tree is read cheapest first off data/techs.json.
        places = civs_page.tree_places(ROOT)
        self.assertEqual(places["TECH_POTTERY"], 2)
        self.assertEqual(len(places), 77)
        self.assertEqual(sorted(places.values())[-1], 77)

    def test_the_cards_and_techs_are_read_off_the_event_logs_or_the_summaries(self):
        first, second, third = "civvis-20261120T010000Z", "civvis-20261120T020000Z", "civvis-20261120T030000Z"
        rows = [run(first, "win"), run(first + "-cont1", "win"), run(second, "defeat", "DIFFICULTY_EMPEROR"),
                run(third, "rival_victory")]
        board = lambda turn, techs, cards: {"kind": "state", "turn": turn, "techs": techs, "policies": cards, "available_policies": cards}
        marks = {"first": 1, "last": 40, "techs": {"TECH_POTTERY": 4}, "policies": {"POLICY_GOD_KING": [[9, 40]]}, "offers": {"POLICY_GOD_KING": [[9, 40]]}}
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()):
            repo = ledger(scratch, rows, {
                first: ([board(1, [], []), board(9, ["TECH_MINING"], ["POLICY_DISCIPLINE"])], {"seat": {"victories": {"diplomatic": True}}}),
                first + "-cont1": ([board(9, ["TECH_MINING"], ["POLICY_DISCIPLINE"]), board(30, ["TECH_MINING", "TECH_WRITING"], [])], {}),
                second: ([board(1, ["TECH_POTTERY"], None)], {}),
                # Its summary carries the reading: left to it.
                third: ([board(1, [], [])], {"policy_tech_marks": marks}),
            })
            out = repo / "out" / "policy_tech.json"
            self.assertEqual(civs_page.main(["civs_page.py", "--policy-tech", scratch, str(out)]), 0)
            taken = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(out.read_text(encoding="utf-8"), civs_page.written(taken))
            held = civs_page.held_policy_tech(taken)
            self.assertEqual(sorted(held), [first, second])
            self.assertEqual(held[first], {"first": 1, "last": 30, "techs": {"TECH_MINING": 9, "TECH_WRITING": 30},
                                           "policies": {"POLICY_DISCIPLINE": [[9, 9]]}, "offers": {"POLICY_DISCIPLINE": [[9, 9]]}})
            # Held without the cards on offer, it is read over again.
            before = {**taken, "games": [game[:5] if game[0] == first else game for game in taken["games"]]}
            self.assertEqual(civs_page.policy_tech_refresh(repo, before)["games"], taken["games"])
            self.assertIsNone(held[second]["policies"])
            # On the page: the snapshot's games and the summary's, a table
            # for each level, switch and window, a repeat naming the first.
            # The tree and the cards' slots are the source tree's.
            (repo / civs_page.POLICY_TECH).parent.mkdir(parents=True, exist_ok=True)
            for data in (civs_page.TECHS_DATA, pathlib.Path("data/policies.json")):
                (repo / data).write_text((ROOT / data).read_text(encoding="utf-8"), encoding="utf-8")
            (repo / civs_page.POLICY_TECH).write_text(out.read_text(encoding="utf-8"), encoding="utf-8")
            with mock.patch.object(civs_page, "CARD_GAMES", 1):
                record = civs_page.record(repo)["policy_tech"]
        self.assertEqual(record["finished"], {"6": 1, "8": 2})
        self.assertEqual(sorted(record["tables"]), sorted(f"{lv}/{sw}/{d}" for lv in (6, 8) for sw in ("any", "on", "off", "religion_off") for d in ("7", "30", "all")))
        deity = record["tables"]["8/any/7"]
        self.assertEqual((deity["techs"]["games"], deity["cards"]["games"], deity["cards"]["wins"]), (2, 2, 1))
        # One was played with the Diplomatic victory on and one with it off,
        # so neither is the other's par: each is its own.
        self.assertTrue(deity["cards"]["pars"])
        for row, pars in zip(deity["cards"]["rows"], deity["cards"]["pars"]):
            self.assertEqual(pars, [1000 * won // games if games else 0 for games, won in zip(row[4::2], row[5::2])])
        self.assertEqual(record["tables"]["8/any/all"], {"same": "8/any/7"})
        self.assertEqual(record["tables"]["8/on/7"]["techs"]["games"], 1)
        # The Emperor game's boards carried no slots: its techs count, it has no cards.
        emperor = record["tables"]["6/any/7"]
        self.assertEqual((emperor["techs"]["games"], emperor["cards"]["games"]), (1, 0))
        self.assertEqual(sorted(record["cards"]), ["Discipline", "God King"])
        self.assertEqual(record["slots"][record["cards"].index("God King")], "economic")
        self.assertIn("Writing", record["techs"])
        self.assertEqual(record["tree"], 77)
        self.assertEqual(record["tree_places"][record["techs"].index("Pottery")], 2)
        # Unreviewed Gen AI Charts is filled by this script too, and draws
        # neither: its slot is spared the tables and its publish the reading.
        self.assertIn(civs_page.CARDS_AND_TECHS, PAGE)
        self.assertNotIn(civs_page.CARDS_AND_TECHS, (BETA / "random.html").read_text(encoding="utf-8"))
        with mock.patch.object(civs_page, "policy_tech") as counted, contextlib.redirect_stderr(io.StringIO()):
            civs_page.record(repo, cards_and_techs=False)
        counted.assert_not_called()

    def test_the_cards_and_techs_of_games_against_a_rated_mod_have_tables_of_their_own(self):
        """2026-12-24: 540 games against AI mods had been read for no table."""
        own, modded, told, unrated, both = (f"civvis-20261215T0{hour}0000Z" for hour in range(1, 6))
        rows = [run(own, "win"), run(modded, "defeat"), {**run(told, "win"), "rival_mods": ["rhai"]}, run(unrated, "win"), run(both, "win")]
        board = lambda turn, techs, cards: {"kind": "state", "turn": turn, "techs": techs, "policies": cards, "available_policies": cards}
        log = lambda tech: [board(1, [], ["POLICY_DISCIPLINE"]), board(9, [tech], ["POLICY_DISCIPLINE"])]
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()):
            repo = ledger(scratch, rows, {
                own: (log("TECH_MINING"), {}), modded: (log("TECH_WRITING"), {"rival_mods": ["rhai-5"]}), told: (log("TECH_POTTERY"), {}),
                unrated: (log("TECH_WHEEL"), {"rival_mods": ["deity-plus-plus"]}), both: (log("TECH_WHEEL"), {"rival_mods": ["rhai", "rhai-5"]})})
            taken = civs_page.policy_tech_refresh(repo)
            self.assertEqual([game[0] for game in taken["games"]], [own, modded, told])
            with mock.patch.object(civs_page, "read_policy_techs", return_value={}) as read:
                # A publish reads no log of theirs: the snapshot has it.
                found = civs_page.policy_tech(repo, rows, {})
                self.assertEqual([[game[0] for game in call.args[1]] for call in read.call_args_list], [[own]])
                self.assertIsNone(found)
                found = civs_page.policy_tech(repo, rows, civs_page.held_policy_tech(taken))
        self.assertEqual(found["finished"], {"8": 1})
        self.assertEqual({key: found["tables"][key]["techs"]["games"] for key in ("8/any/7", "mods/8/any/7")}, {"8/any/7": 1, "mods/8/any/7": 2})
        self.assertEqual({found["techs"][row[0]] for row in found["tables"]["mods/8/any/7"]["techs"]["rows"]}, {"Writing", "Pottery"})
        self.assertEqual({found["techs"][row[0]] for row in found["tables"]["8/any/7"]["techs"]["rows"]}, {"Mining"})

    def test_a_log_is_read_for_the_offers_of_a_game_a_table_counts(self):
        # A summary from before the cards on offer were read sends the publish
        # to the game's log; one of a game against AI mods, on no table, or of
        # a game whose boards never said, does not.
        old = {"first": 1, "last": 40, "techs": {"TECH_POTTERY": 4}, "policies": {"POLICY_SURVEY": [[9, 40]]}}
        tags = [f"civvis-20261220T0{n}0000Z" for n in range(1, 5)]
        summaries = [{"policy_tech_marks": old}, {"policy_tech_marks": old, "rival_mods": ["deity-plus-plus"]},
                     {"policy_tech_marks": {**old, "offers": None}}, {"policy_tech_marks": {**old, "offers": {"POLICY_SURVEY": [[1, 40]]}}}]
        rows = [run(tag, "win") for tag in tags]
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()), \
             mock.patch.object(civs_page, "read_policy_techs", return_value={}) as read, mock.patch.object(civs_page, "CARD_GAMES", 1):
            table = civs_page.policy_tech(ledger(scratch, rows, {tag: ([], summary) for tag, summary in zip(tags, summaries)}), rows, {})["tables"]["8/any/7"]
        self.assertEqual([[game[0] for game in call.args[1]] for call in read.call_args_list], [tags[:1]])
        # Its techs count whatever it says of the cards; its cards only with both.
        self.assertEqual((table["techs"]["games"], table["cards"]["games"]), (3, 1))

    def test_games_with_the_religious_victory_off_too_have_tables_of_their_own(self):
        # One button, "Off", read the two as one: 6.5% at Deity to 2026-12-22,
        # which was 36 of 318 with the Diplomatic victory off and 5 of 308
        # with the Religious off as well.
        tags = [f"civvis-20261120T0{n}0000Z" for n in range(1, 5)]
        off = [{}, {"religious": False}, {"religious": False}]
        switches = [{"diplomatic": True, "religious": True}, *({"diplomatic": False, "religious": True, **more} for more in off)]
        rows = [run(tag, result) for tag, result in zip(tags, ("win", "win", "defeat", "defeat"))]
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()):
            repo = ledger(scratch, rows, {
                tag: ([], {"seat": {"victories": on}, "policy_tech_marks": {"first": 1, "last": 40, "techs": {"TECH_POTTERY": 4}, "policies": {}}})
                for tag, on in zip(tags, switches)})
            tables = civs_page.policy_tech(repo, rows, {})["tables"]
        held = {switch: tables[f"8/{switch}/7"]["techs"] for switch in civs_page.SWITCHES}
        self.assertEqual({switch: (table["games"], table["wins"]) for switch, table in held.items()},
                         {"any": (4, 2), "on": (1, 1), "off": (1, 1), "religion_off": (2, 0)})
        # Every set the page offers has its tables.
        buttons = PAGE[PAGE.index('id="civ-f-diplo"'):]
        self.assertEqual(tuple(re.findall(r'data-value="(\w+)"', buttons[:buttons.index("</div>")])), civs_page.SWITCHES)

    def test_the_self_play_seats_are_counted_batch_by_batch(self):
        header = {"kind": "header", **civs_page.research_page.SETUP}
        seat = lambda win, civ, two=None, three=None, religion=True: {
            "kind": "game", "win": win, "civ": civ, "founded_religion": religion,
            **({"city_two_turn": two} if two else {}), **({"city_three_turn": three} if three else {})}
        with tempfile.TemporaryDirectory() as scratch:
            batches = pathlib.Path(scratch)
            old, new, other = (batches / name for name in ("20261115T000000Z-aaaa", "20261121T000000Z-bbbb", "20261122T000000Z-cccc"))
            for directory, rows in (
                # Before the rows wrote their cities: none counted, not "never".
                (old, [header, seat(True, "Rome"), seat(False, "Greece", religion=False)]),
                (new, [header, seat(True, "Rome", 12, 20), seat(False, "Rome", 12), seat(False, "Greece", 30, 41, False),
                       {**seat(True, "Mali", 9, 15), "table": "cpl"}]),  # a seat of ten
                (other, [{**header, "players": 8}, seat(True, "Rome", 9, 15)]),
            ):
                directory.mkdir()
                (directory / "rows-continuous.jsonl").write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")
            (batches / "not-a-batch").mkdir()
            out = batches / "seats.json"
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(civs_page.main(["civs_page.py", "--self-play", scratch, str(out)]), 0)
            taken = json.loads(out.read_text(encoding="utf-8"))
        self.assertEqual([b["batch"] for b in taken["batches"]], [old.name, new.name])
        self.assertNotIn("city2", taken["batches"][0])
        self.assertEqual(taken["batches"][1]["city2"], {"12": [2, 1], "30": [1, 0]})
        self.assertEqual(taken["batches"][1]["city3"], {"0": [1, 0], "20": [1, 1], "41": [1, 0]})
        self.assertEqual(taken["batches"][0]["religion"], {"0": [1, 0], "1": [1, 1]})
        drawn = civs_page.self_play(taken)
        self.assertEqual([b["from"] for b in drawn["batches"]], ["2026-11-15", "2026-11-21"])
        # The civs of both, best win rate first: too few seats to leave one out.
        self.assertEqual(drawn["civs"]["rows"], [["Rome", 3, 2], ["Greece", 2, 0]])
        self.assertEqual(drawn["civs"]["seats"], 5)

    def test_each_command_brings_its_own_snapshot_up_to_date(self):
        """The snapshot in the file goes in, the new one takes its place, and
        a file that is there and cannot be read is left as it is."""
        self.assertEqual({*civs_page.SNAPSHOTS}, {"--marks", "--invasions", "--late-marks", "--production", "--rival-turns", "--policy-tech"})
        for command, (_, holds) in civs_page.SNAPSHOTS.items():
            with self.subTest(command), tempfile.TemporaryDirectory() as scratch:
                out, given = pathlib.Path(scratch) / "new folder" / "taken.json", []

                def taken(source, before):
                    given.append((source, before))
                    return {"about": "Corvée", "games": [*(before or {"games": []})["games"], [len(given)]]}

                with mock.patch.dict(civs_page.SNAPSHOTS, {command: (taken, holds)}):
                    for games in (1, 2):
                        with contextlib.redirect_stderr(io.StringIO()) as said:
                            self.assertEqual(civs_page.main(["civs_page.py", command, "source", str(out)]), 0)
                        self.assertEqual(said.getvalue(), f"civs_page: {games} {holds} in {out}, 1 of them new\n")
                    self.assertEqual(out.read_text(encoding="utf-8"), '{\n "about": "Corvée",\n "games": [\n[1],\n[2]\n ]\n}\n')
                    self.assertEqual(given, [(pathlib.Path("source"), None), (pathlib.Path("source"), {"about": "Corvée", "games": [[1]]})])
                    out.write_text("{cut off", encoding="utf-8")
                    with self.assertRaises(ValueError):
                        civs_page.main(["civs_page.py", command, "source", str(out)])
                    self.assertEqual(out.read_text(encoding="utf-8"), "{cut off")
        for command, fields in (("--late-marks", civs_page.LATE_FIELDS), ("--production", civs_page.SPENT_FIELDS)):
            with mock.patch.object(civs_page.ranks, "results", return_value=[]), mock.patch.object(civs_page.research_page, "summaries", return_value={}):
                self.assertEqual(civs_page.SNAPSHOTS[command][0](pathlib.Path("source"), None)["fields"], list(fields))

    def test_a_game_is_left_to_the_summaries_only_when_every_run_says_it(self):
        said = {"a1": (True, 3), "a2": (True, 4), "b1": (True, 5), "b2": (False, 9), "c1": (True, 6), "d1": (True, None)}
        games = [("a", ("a1", "a2"), True, "2026-12-01"), ("b", ("b1", "b2"), True, "2026-12-01"),
                 ("c", ("c1", "in no summary"), False, "2026-12-01"), ("d", ("d1",), False, "2026-12-01")]
        reader = object()
        with mock.patch.object(civs_page.research_page, "summaries", return_value=said) as asked:
            found = civs_page.off_summaries(pathlib.Path("source"), games, reader, lambda runs: [run for run in runs if run])
        self.assertEqual(found, {"a": [3, 4]})
        asked.assert_called_once_with(pathlib.Path("source"), ["a1", "a2", "b1", "b2", "c1", "d1", "in no summary"], reader)

    def test_a_filled_page_is_told_what_it_was_given(self):
        whole = {"build_orders": {"games": 1}, "games": {"rows": [0, 0]}, "policy_tech": {"finished": {"6": 1, "8": 2}},
                 "self_play": {"batches": [{"seats": 3}, {"seats": 1}]}, "civs": {"games": 5}, "worth_adding": {"measures": [0] * 6}}
        self.assertEqual(civs_page.told({**whole, "games": {"rows": "packed"}}, whole),
                         "1 build orders, 2 games' cities and faith, 3 games' policy cards and techs, 4 self-play seats, "
                         "5 games' civ records, what 6 things are worth adding")
        self.assertEqual(civs_page.told({"civs": {"games": 5}}, whole), "5 games' civ records")

    def test_the_record_is_printed_or_written_into_the_page_that_is_named(self):
        with mock.patch.object(civs_page, "record", side_effect=lambda source: {"read from": str(source), "card": "Corvée"}), \
                contextlib.redirect_stdout(io.StringIO()) as printed:
            self.assertEqual(civs_page.main(["civs_page.py", "source"]), 0)
        self.assertEqual(printed.getvalue(), '{\n  "read from": "source",\n  "card": "Corvée"\n}\n')
        for words, called in ((["source", "page"], "fill_page"), (["--self-play", "source", "page"], "refresh_self_play")):
            with mock.patch.object(civs_page, called) as asked:
                self.assertEqual(civs_page.main(["civs_page.py", *words]), 0)
            asked.assert_called_once_with(pathlib.Path("source"), pathlib.Path("page"))

    def test_words_it_does_not_know_are_answered_with_how_to_call_it(self):
        for words in ([], ["--marks", "source", "file", "more"], ["--nothing", "source", "file"]):
            with contextlib.redirect_stderr(io.StringIO()) as said:
                self.assertEqual(civs_page.main(["civs_page.py", *words]), 2)
            self.assertIn("--marks", said.getvalue())

    def test_the_self_play_hours_carry_the_seats_past_the_snapshot_a_batch_a_week(self):
        """2026-12-09: the snapshot stopped at 2026-11-24 while the
        tournament played on; each benchmark hour on the ledger now carries
        its games' seats (`tools/self_play_hour.py` `charts`)."""
        sys.path.insert(0, str(ROOT / "tools"))
        import self_play_hour

        # The hour keeps the snapshot's table, and the page reads its line.
        self.assertEqual(self_play_hour.SETUP, civs_page.research_page.SETUP)
        hour = lambda taken, **tallies: {"taken": taken, "games": 9, "charts": tallies}
        hours = [
            hour("2026-11-24T02:00:05Z", seats=6, civs={"Rome": [6, 1]}),  # the snapshot's last day
            hour("2026-12-09T02:00:05Z", seats=12, city2={"12": [4, 2], "9": [1, 1]}, religion={"1": [3, 1]}, civs={"Rome": [6, 1], "Inca": [6, 1]}),
            hour("2026-12-13T20:00:05Z", seats=6, city2={"12": [2, 0], "0": [1, 0]}, civs={"Rome": [6, 0]}),
            hour("2026-12-14T02:00:05Z", seats=6, civs={"Maya": [6, 1]}),  # the next Monday
            # Nothing the page can count: no seats, a broken day, a bad pair.
            hour("2026-12-10T02:00:05Z", seats=0, civs={"Rome": [6, 1]}),
            hour("December 10", seats=6, civs={"Rome": [6, 1]}),
            {"taken": "2026-12-10T08:00:05Z", "games": 9},
            hour("2026-12-11T02:00:05Z", seats=6, civs={"Rome": [6, True], "Gaul": [6, 1]}),
        ]
        weeks = civs_page.hour_batches(hours, after="2026-11-24")
        self.assertEqual([(w["batch"], w["began"], w["ended"], w["seats"]) for w in weeks],
                         [("hours-2026-12-07", "2026-12-09", "2026-12-13", 24), ("hours-2026-12-14", "2026-12-14", "2026-12-14", 6)])
        self.assertEqual(weeks[0]["city2"], {"0": [1, 0], "9": [1, 1], "12": [6, 2]})
        self.assertEqual(weeks[0]["civs"], {"Gaul": [6, 1], "Inca": [6, 1], "Rome": [12, 1]})
        self.assertEqual(weeks[0]["religion"], {"1": [3, 1]})
        # The page draws them after the snapshot's own batches.
        drawn = civs_page.self_play({"batches": [{"batch": "20261123T000000Z-aaaa", "began": "2026-11-23", "ended": "2026-11-24",
                                                  "seats": 6, "religion": {"1": [6, 1]}, "civs": {"Rome": [6, 1]}}, *weeks]})
        self.assertEqual([(b["from"], b["to"]) for b in drawn["batches"]], [("2026-11-23", "2026-11-24"), ("2026-12-09", "2026-12-13")])
        self.assertIn(["Maya", 6, 1], drawn["civs"]["rows"])
        self.assertEqual((drawn["civs"]["from"], drawn["civs"]["to"]), ("2026-11-23", "2026-12-14"))
        self.assertEqual(civs_page.hour_batches([], after=None), [])
        # A day at a time, for the civs.
        days = civs_page.hour_batches(hours, after="2026-11-24", by_day=True)
        self.assertEqual([(d["began"], d["ended"], d["seats"]) for d in days],
                         [("2026-12-09", "2026-12-09", 12), ("2026-12-11", "2026-12-11", 6), ("2026-12-13", "2026-12-13", 6), ("2026-12-14", "2026-12-14", 6)])

    def test_the_self_play_civs_are_ranked_on_the_newest_week(self):
        """2026-12-23: pooled since October, the page said Mali won 8.3% of
        its seats, ten days after a correction of its Mines took it from
        about 19% to 4%."""
        def batch(began, ended, seats, mali):
            return {"batch": ended, "began": began, "ended": ended, "seats": seats, "religion": {"1": [seats, 1]},
                    "civs": {"Mali": [seats // 2, mali], "Rome": [seats // 2, 5]}}
        old, eve, first, last = (batch("2026-12-01", "2026-12-13", 40_000, 9000), batch("2026-12-16", "2026-12-16", 40_000, 7000),
                                 batch("2026-12-17", "2026-12-17", 30_000, 600), batch("2026-12-23", "2026-12-23", 30_000, 500))
        told = lambda *batches: [b["ended"] for b in civs_page.recent_civs(list(batches))]
        # Seven days, the newest among them, whatever order they come in.
        self.assertEqual(told(last, old, first, eve), ["2026-12-17", "2026-12-23"])
        # Too few seats in them: back a batch at a time until there are enough.
        thin = batch("2026-12-23", "2026-12-23", 6000, 100)
        self.assertEqual(told(old, eve, thin), ["2026-12-13", "2026-12-16", "2026-12-23"])
        self.assertEqual(told(old, eve, batch("2026-12-23", "2026-12-23", 10_000, 100)), ["2026-12-16", "2026-12-23"])
        # The record's days and not the clock's: a stopped tournament keeps its last week.
        self.assertEqual(told(old), ["2026-12-13"])
        self.assertEqual(civs_page.recent_civs([]), [])
        self.assertEqual(civs_page.recent_civs([{"batch": "x", "began": "2026-12-23", "ended": "2026-12-23", "seats": 6}]), [])
        # The cities and the religions keep every batch.
        drawn = civs_page.self_play({"batches": [old, eve, first, last]})
        self.assertEqual(len(drawn["batches"]), 4)
        self.assertEqual(drawn["civs"], {"rows": [["Mali", 30_000, 1100], ["Rome", 30_000, 10]], "seats": 60_000, "from": "2026-12-17", "to": "2026-12-23"})
        # Off the days, when the caller holds them.
        self.assertEqual(civs_page.self_play({"batches": [old]}, [last, first])["civs"], drawn["civs"])

    def test_a_yield_only_the_simulator_gives_is_read_off_the_rules_each_batch_played(self):
        """2026-12-23: 30 of the 50 civs had a flat yield in every city that
        the game does not give, and held 24 of the ranking's first 26 places."""
        with tempfile.TemporaryDirectory() as scratch:
            repo = pathlib.Path(scratch)
            git = lambda *args: subprocess.run(["git", "-C", scratch, *args], check=True, capture_output=True, text=True).stdout.strip()
            def ruled(**effects):
                (repo / "data").mkdir(exist_ok=True)
                (repo / civs_page.RULES).write_text(json.dumps({name: {"effects": held} for name, held in effects.items()}), encoding="utf-8")
                git("add", "-A")
                git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "rules")
                return git("rev-parse", "--short=9", "HEAD")
            git("init", "-q")
            both = ruled(Poland={"city_production": 1, "city_faith": 1.0}, Rome={"free_monument": 1}, Mali={"city_gold": 0})
            one = ruled(Poland={"city_production": 1}, Rome={}, Mali={"mine_gold": 4}, Cree={"city_food": 2})
            none = ruled(Poland={}, Rome={}, Mali={}, Cree={})
            self.assertEqual(civs_page.flat_yields(repo, {both}), {"Poland": "+1 Production and +1 Faith"})
            self.assertEqual(civs_page.flat_yields(repo, {both, one, none, "0" * 9}).keys(), {"Poland", "Cree"})
            self.assertEqual(civs_page.flat_yields(repo, {none}), {})
            # No build git holds: the rules of the tree.
            (repo / civs_page.RULES).write_text(json.dumps({"Inca": {"effects": {"city_food": 1}}}), encoding="utf-8")
            self.assertEqual(civs_page.flat_yields(repo, {"0" * 9}), {"Inca": "+1 Food"})
            self.assertEqual(civs_page.flat_yields(repo, set()), {"Inca": "+1 Food"})
        # An hour names the build it played, and a batch of hours all of theirs.
        hour = lambda taken, build: {"taken": taken, "games": 1, "charts": {"seats": 6, "civs": {"Rome": [6, 1]}}, "build": build}
        week = civs_page.hour_batches([hour("2026-12-22T02:00:00Z", "c44b2728e"), hour("2026-12-22T03:00:00Z", "ab46906d1"),
                                       hour("2026-12-23T03:00:00Z", None), hour("2026-12-23T04:00:00Z", "--all")], after="2026-12-01")
        self.assertEqual([batch["builds"] for batch in week], [["ab46906d1", "c44b2728e"]])

    def test_the_committed_snapshots_hold_what_the_page_reads(self):
        marks = json.loads((ROOT / civs_page.MARKS).read_text(encoding="utf-8"))
        self.assertEqual((ROOT / civs_page.MARKS).read_text(encoding="utf-8"), civs_page.written(marks))
        self.assertGreater(len(marks["games"]), 3000)
        keys = [game[0] for game in marks["games"]]
        self.assertEqual(keys, sorted(set(keys)))
        for key, cities, pantheon, religion in marks["games"]:
            self.assertTrue(len(cities) <= 3 and cities == sorted(cities), key)
            self.assertTrue(pantheon is None or pantheon.startswith("BELIEF_"), key)
            self.assertTrue(religion is None or len(religion) == 3, key)
        seats = json.loads((ROOT / civs_page.SELF_PLAY).read_text(encoding="utf-8"))
        self.assertEqual((ROOT / civs_page.SELF_PLAY).read_text(encoding="utf-8"), civs_page.written(seats, "batches"))
        self.assertTrue(any("city2" in b for b in seats["batches"]))
        self.assertTrue(civs_page.self_play(seats)["civs"]["rows"])
        cards = json.loads((ROOT / civs_page.POLICY_TECH).read_text(encoding="utf-8"))
        self.assertEqual((ROOT / civs_page.POLICY_TECH).read_text(encoding="utf-8"), civs_page.written(cards))
        self.assertGreater(len(cards["games"]), 3000)
        keys = [game[0] for game in cards["games"]]
        self.assertEqual(keys, sorted(set(keys)))
        self.assertTrue(all(tech.startswith("TECH_") for tech in cards["techs"]))
        self.assertTrue(all(card.startswith("POLICY_") for card in cards["cards"]))
        for key, first, last, turns, runs, *offers in cards["games"]:
            self.assertTrue(type(first) is int and type(last) is int and first <= last, key)
            self.assertTrue(len(turns) <= len(cards["techs"]) and all(type(t) is int and 0 <= t <= last for t in turns), key)
            for held in (runs, *offers):
                self.assertTrue(held is None or all(first <= a <= b <= last and 0 <= c < len(cards["cards"]) for c, a, b in held), key)
        invaded = json.loads((ROOT / civs_page.INVASIONS).read_text(encoding="utf-8"))
        self.assertEqual((ROOT / civs_page.INVASIONS).read_text(encoding="utf-8"), civs_page.written(invaded))
        self.assertGreater(len(invaded["games"]), 3000)
        keys = [game[0] for game in invaded["games"]]
        self.assertEqual(keys, sorted(set(keys)))
        for key, turn, through in invaded["games"]:
            # A turn, or 0 for never, within the turns the logs cover.
            self.assertTrue(type(turn) is int and type(through) is int and 0 <= turn <= through, key)

    def test_game_rows_excludes_short_turn_limits_and_policy_tech_excludes_unmarked_modded_games(self):
        rows = [
            {"tag": "civvis-20261215T010000Z", "outcome": "win", "difficulty": "DIFFICULTY_DEITY",
             "players": 6, "map": "Continents.lua", "max_turns": 250, "civ": "CIVILIZATION_ROME"},
            {"tag": "civvis-20261215T020000Z", "outcome": "win", "difficulty": "DIFFICULTY_DEITY",
             "players": 6, "map": "Continents.lua", "max_turns": 120, "civ": "CIVILIZATION_ROME"},
            {"tag": "civvis-20261215T030000Z", "outcome": "defeat", "difficulty": "DIFFICULTY_DEITY",
             "players": 6, "map": "Continents.lua", "max_turns": 250, "civ": "CIVILIZATION_GREECE"},
        ]
        kept = civs_page.finished_games(rows)
        self.assertEqual([g[0] for g in kept], ["civvis-20261215T010000Z", "civvis-20261215T030000Z"])
        # Even when a modded game has no policy_tech_marks in its summary, it
        # must still be excluded from policy_tech's `finished` total.
        def fake_summaries(_source, tags, said):
            summaries = {
                "civvis-20261215T010000Z": {"policy_tech_marks": {"first": 1, "last": 100, "techs": {"TECH_MINING": 8}, "policies": {"POLICY_GOD_KING": [[9, 40]]}}},
                "civvis-20261215T030000Z": {"rival_mods": ["rhai"]},
            }
            return {t: said(summaries[t]) for t in tags if t in summaries}

        with mock.patch.object(civs_page.research_page, "summaries", side_effect=fake_summaries), \
             mock.patch.object(civs_page, "read_policy_tech", return_value={}):
            with tempfile.TemporaryDirectory() as tmp:
                pt = civs_page.policy_tech(pathlib.Path(tmp), rows, {})
        self.assertEqual(pt["finished"], {"8": 1})
        t = pt["tables"]["8/any/all"]
        while "same" in t:
            t = pt["tables"][t["same"]]
        self.assertEqual(t["techs"]["games"], 1)


def made_record() -> dict:
    """A record small enough to do its sums by hand: four techs whose edges
    are clear, clear and small, only luck, and clear the other way, and two
    cards, one of them with a long name and a turn in every span."""
    spans = 22
    tables = {f"8/{diplo}/{days}": {"same": "8/any/all"} for diplo in ("any", "on", "off", "religion_off") for days in ("7", "30", "all")}
    tables["8/any/all"] = {
        "from": "2026-11-01", "to": "2026-12-20",
        "cards": {"games": 2000, "wins": 240, "base": [2000, 240] * spans + [0, 0] * (25 - spans),
                  "rows": [[0, 900, 180, 0, *([400, 80] * spans)], [1, 30, 6, 12, *([20, 4] * 4)]],
                  # Each par in thousandths: the second won what its weeks did.
                  "pars": [[110] * spans, [200] * 4]},
        # Its place, games, wins, turn, the three marks of its place in the
        # order, how often before the others (in a thousand), then the games
        # and wins when it was early and when it was later, and the pars of
        # both; one from before a tech had pars has none.
        "techs": {"games": 2000, "wins": 240, "rows": [
            [0, 400, 100, 20, 1, 2, 3, 900, 200, 80, 200, 20],
            [1, 2000, 230, 40, 2, 3, 4, 700, 1000, 150, 1000, 80],
            [2, 20, 6, 60, 3, 4, 5, 500, 10, 4, 10, 2],
            [3, 400, 80, 80, 4, 5, 6, 300, 200, 20, 200, 60, 150, 250]]},
    }
    # A level the page does not open on: the one tech, and no cards.
    tables["7/any/all"] = {"from": "2026-11-01", "to": "2026-12-20", "cards": {"games": 0, "wins": 0, "base": [], "rows": []},
                           "techs": {"games": 77, "wins": 7, "rows": [[2, 77, 7, 33, 1, 1, 1, 0, 40, 4, 37, 3]]}}
    return {
        "build_orders": None, "self_play": None, "civs": None,
        "games": {"fields": ["level", "diplo", "won", "day", "city2", "city3", "pantheon", "founder", "follower", "invaded",
                             "cities50", "rival_cities50", "science100", "cities100", "victories_on", "victory"],
                  "first": "2026-11-01", "names": ["Tithe", "Pilgrimage"], "screens": [], "finished": {"8": 2000}, "capital_settlement": {},
                  "level": 8, "targets": list(civs_page.TARGET_NAMES), "rows": [[*row, 1][:16] for row in [[8 - i % 2, 1, int(i < 3), 10, 15, 30, 0, 0, 0, 60, 3, 5, 40, -1, 1] for i in range(24)]
                  # Wide and won half, narrow and won none; and at turn 50
                  # five cities or two, which won 5 of 20 each.
                  + [[8, 1, int(i < 10), 10, 15, 30, 0, 0, 0, 60, 5 if i < 5 or i > 24 else 2, 4, 40, 10 if i < 20 else 2, 1] for i in range(40)]
                  # At Lv 6, a week that won 2 of 20 and the next, which won
                  # 10 of 20: Sunday 11-15 and Monday 11-16. Pilgrimage was
                  # picked in the first and Tithe in the second.
                  + [[6, 1, int(i < 2), 14, 12 if i < 10 else 18, 0, 1, 2 if i < 10 else 0, 0, -1, -1, -1, -1, -1, 1] for i in range(20)]
                  + [[6, 1, int(i < 10), 15, 18, 0, 1, 1 if 5 <= i < 15 else 0, 0, -1, -1, -1, -1, -1, 1] for i in range(20)]
                  # At Lv 5, one week with the Diplomatic victory off: 20 games
                  # won 10, and 20 with the Religious victory off too won none.
                  # Tithe was picked in ten of those.
                  + [[5, 0, int(i < 10), 15, 18, 30 if i < 20 else 0, 1, 1 if 20 <= i < 30 else 0, 0, -1, -1, -1, -1, -1, 2 if i < 20 else 3] for i in range(40)]
                  # At Lv 4, one week with every victory on: 20 games aimed at
                  # the Religious victory won 10 and 20 at Science none. Tithe
                  # was picked in ten of the second.
                  + [[4, 1, int(i < 10), 15, 18, 30 if i < 20 else 0, 1, 1 if 20 <= i < 30 else 0, 0, -1, -1, -1, -1, -1, 1, 4 if i < 20 else 1] for i in range(40)]
                  # At Lv 3, one week: aimed at the Religious victory, 20
                  # games with a religion won 10 and 10 without won none;
                  # aimed at Science, 10 with one won 1 and 40 without won 4.
                  # Tithe was in the ten that won and Pilgrimage in the rest,
                  # and the follower belief was Pilgrimage every time.
                  + [[3, 1, int(i < 10), 15, 18, 0, 1, 1 if i < 10 else 2, 2, 0, -1, -1, -1, -1, 1, 4] for i in range(20)]
                  + [[3, 1, 0, 15, 18, 0, 2, 0, 0, 0, -1, -1, -1, -1, 1, 4] for _ in range(10)]
                  + [[3, 1, int(i < 1), 15, 18, 0, 1, 2, 2, 0, -1, -1, -1, -1, 1, 1] for i in range(10)]
                  + [[3, 1, int(i < 4), 15, 18, 0, 2, 0, 0, 0, -1, -1, -1, -1, 1, 1] for i in range(40)]
                  # At Lv 2, both beliefs were taken as the follower's.
                  + [[2, 1, i % 2, 15, 18, 0, 0, 1, 1 if i < 12 else 2, 0, -1, -1, -1, -1, 1, 1] for i in range(24)]]},
        "policy_tech": {"span": 10, "spans": 25, "cards": ["Professional Army of the Long Name", "Raid"], "slots": ["military", "wildcard"],
                        "techs": ["Clear", "Small", "Luck", "Worse"], "tree_places": [2, 3, 4, 5], "tree": 8,
                        "finished": {"8": 2000}, "tables": tables},
    }


def levers_record() -> dict:
    """`made_record` with 200 Deity games of its own: a week that won 28 of
    80 and a later one that won 8 of 120. Nine cities at turn 100 win more in
    both. Five at turn 50 were had mostly in the first week, and win no more
    in either. Science is on record for 60 games of the first alone, and
    wins by more than the nine cities and less surely."""
    record = made_record()
    fields = record["games"]["fields"]

    def games(day: int, won: int, count: int, nine: int, five: int, half: int = 0, less: int = 0) -> list:
        kept = {"level": 8, "diplo": 1, "won": won, "day": day, "city2": 15, "city3": 30, "invaded": -1, "rival_cities50": 4, "victories_on": 1, "victory": 1}
        return [[{**kept, "cities100": 9 if i < nine else 4, "cities50": 5 if i < five else 3,
                  "science100": 60 if i < half else 30 if i < half + less else -1}.get(name, 0) for name in fields] for i in range(count)]

    record["games"]["rows"] = [*games(10, 1, 28, 20, 21, 17, 6), *games(10, 0, 52, 20, 39, 13, 24),
                               *games(45, 1, 8, 8, 1), *games(45, 0, 112, 32, 14)]
    return record


class Drawn(unittest.TestCase):
    """The techs and the policy cards in a browser, on `made_record`."""

    @classmethod
    def setUpClass(cls):
        cls.stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-civs-"))
        cls.chrome = None
        # Served, as the page asks for the tables it does not open on.
        slot, rest = civs_page.split(made_record(), PAGE)
        (cls.stage / "index.html").write_text(civs_page.fill(PAGE, slot), encoding="utf-8")
        (cls.stage / civs_page.REST).write_text(json.dumps(rest), encoding="utf-8")
        (cls.stage / "levers.html").write_text(civs_page.fill(PAGE, civs_page.split(levers_record(), PAGE)[0]), encoding="utf-8")
        cls.asked, cls.lost = [], False

        class Site(http.server.SimpleHTTPRequestHandler):
            def do_GET(self):
                name = self.path.split("?")[0].lstrip("/")
                cls.asked.append(name)
                if cls.lost and name == civs_page.REST:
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
        if not chrome_installed():
            return
        cls.chrome = Chrome("civs", "--disable-gpu", "--window-size=1440,1200")
        cls.dev = cls.chrome.dev
        cls.dev.call("Page.enable")
        cls.dev.call("Runtime.enable")

    @classmethod
    def tearDownClass(cls):
        if cls.chrome:
            cls.chrome.close()
        cls.site.shutdown()
        cls.site.server_close()
        shutil.rmtree(cls.stage, ignore_errors=True)

    def until(self, expression: str) -> None:
        deadline = time.time() + 10
        while time.time() < deadline:
            if self.dev.evaluate(expression):
                return
            time.sleep(0.05)
        self.fail(f"never so: {expression}")

    def opened(self, width: int, page: str = "", act: str = "", at: str = "") -> None:
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Emulation.setDeviceMetricsOverride",
                      {"width": width, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
        address = f"{self.address}{page}?{time.time()}&act={act}{at}"
        self.dev.call("Page.navigate", {"url": address})
        deadline = time.time() + 20
        ready = f"document.readyState === 'complete' && location.href === {json.dumps(address)} && !!document.querySelector('#civ-techs td') && !!document.querySelector('#civ-cards [data-chart] *')"
        while time.time() < deadline:
            try:
                if self.dev.evaluate(ready):
                    return
            except Exception:  # noqa: BLE001 - the page may be between two documents
                pass
            time.sleep(0.05)
        self.fail(f"the page never drew its techs ({self.dev.console[-5:]})")

    def test_the_page_is_shown_before_its_longest_table_is_drawn(self):
        # The cards were 2,700 of the page's 4,900 elements, four screens
        # down, and a slow computer waited for them to see the top.
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        seen = self.dev.call("Page.addScriptToEvaluateOnNewDocument", {"source": """addEventListener("DOMContentLoaded", () => {
          const cards = document.querySelector("#civ-cards [data-chart]"); if (!cards) return;
          const rows = () => cards.querySelectorAll("tr").length;
          const act = new URLSearchParams(location.search).get("act"), before = rows();
          if (act) (act === "pointerdown" ? document.body : window).dispatchEvent(new Event(act, { bubbles: true }));
          window.held = [document.querySelectorAll("#civ-techs td").length > 0, before, rows()]; })"""})
        self.addCleanup(self.dev.call, "Page.removeScriptToEvaluateOnNewDocument", {"identifier": seen["identifier"]})
        self.opened(1440)
        every = self.dev.evaluate("document.querySelectorAll('#civ-cards [data-chart] tr').length")
        self.assertGreater(every, 3)
        self.assertEqual(self.dev.evaluate("held"), [True, 0, 0])
        for act in ("pointerdown", "keydown", "scroll"):  # at the reader's first move, there and then
            with self.subTest(act):
                self.opened(1440, act=act)
                self.assertEqual(self.dev.evaluate("held"), [True, 0, every])
        # An address into the page lands where its part will stay.
        self.opened(1440, at="#civ-invaded")
        self.assertEqual(self.dev.evaluate("held"), [True, every, every])

    def press(self, chart: str, value: str) -> None:
        self.dev.evaluate(f"document.querySelector('#{chart} [data-value=\"{value}\"]').click()")

    def techs(self) -> list[dict]:
        """Each tech's name, its edge as written and the edge's class."""
        return json.loads(self.dev.evaluate(
            "JSON.stringify([...document.querySelectorAll('#civ-techs tr')].filter((r) => r.querySelector('.civ-tech-name') && r.querySelector('td')).map((r) => {"
            " const heads = [...document.querySelectorAll('#civ-techs th')].map((n) => n.textContent.trim());"
            " const cell = r.children[heads.indexOf('Edge when early')];"
            " return {name: r.querySelector('.civ-tech-name').textContent, edge: cell ? cell.textContent : null, look: cell ? cell.className : null}; }))"))

    def test_a_tech_s_edge_has_its_margin_and_luck_is_not_coloured(self):
        self.opened(1440)
        self.assertEqual(self.dev.evaluate("document.querySelector('#civ-cards .civ-says').textContent"),
                         "Professional Army of the Long Name went with more wins; no other card clearly mattered.")
        self.press("civ-techs", "early")
        told = self.techs()
        # Luck's 20 points come off twenty games: they are behind Small's 7,
        # which come off two thousand.
        self.assertEqual([row["name"] for row in told], ["Clear", "Small", "Luck", "Worse"])

        def written(ge: int, we: int, gl: int, wl: int, par_early: float = 0, par_late: float = 0) -> str:
            early, late = (we + 1) / (ge + 2), (wl + 1) / (gl + 2)
            margin = 1.96 * (early * (1 - early) / (ge + 2) + late * (1 - late) / (gl + 2)) ** 0.5
            edge = 100 * ((we / ge - par_early) - (wl / gl - par_late))
            return ("+" if edge > 0 else "\u2212") + f"{abs(edge):.1f}\u00b1{100 * margin:.1f}"

        self.assertEqual([re.sub(r"\s+", "", row["edge"]) for row in told],
                         [written(*games) for games in
                          ((200, 80, 200, 20), (1000, 150, 1000, 80), (10, 4, 10, 2), (200, 20, 200, 60, 0.15, 0.25))])
        self.assertEqual([re.search(r"is-(up|down|unsure)", row["look"])[1] for row in told], ["up", "up", "unsure", "down"])
        # The answer names those clear with all four compared at once: Worse's
        # 10 points are past the 9.7 that takes.
        self.assertEqual(self.dev.evaluate("document.querySelector('#civ-techs .civ-says').textContent"),
                         "Taken early, Clear and Small went with more wins, and Worse with fewer; no other tech\u2019s place clearly mattered.")

    def test_the_page_opens_on_the_leads_furthest_past_their_margins(self):
        """Operator, 2026-12-23: "Add a 'biggest levers' summary"."""
        for width in (1440, 390):
            self.opened(width, "levers.html")
            shown = json.loads(self.dev.evaluate(
                "JSON.stringify([...document.querySelectorAll('#civ-levers-list a')].map((a) => [a.getAttribute('href'), a.querySelector('.civ-step-name').textContent,"
                " a.querySelector('.civ-lever-points').textContent, a.querySelector('.civ-lever-now').textContent, a.dataset.tipText]))"))
            # Nine cities before science, whose +37 could be as little as +12;
            # five at turn 50, 29% of whose games won against 11%, is the
            # weeks' doing and is not listed.
            self.assertEqual([row[:4] for row in shown], [["#civ-cities100", "Nine cities by turn 100", "+24", "33%"],
                                                         ["#civ-science100", "Half the leader\u2019s science at turn 100", "+37", "\u2014"]])
            self.assertEqual(shown[0][4], "Nine cities by turn 100: won 35% of 80 games; the rest, 6.7% of 120 games."
                                          " Among like games +24, 95% range +14 to +35. In the last two weeks 33% of games had them, down from 50%."
                                          " Week by week: 50%, 33%.")
            # A line where there are weeks to join, and none over one week.
            self.assertEqual(self.dev.evaluate("[...document.querySelectorAll('#civ-levers-list path')].map((n) => (n.getAttribute('d').match(/[ML]/g) || []).length)"), [2, 0])
            self.assertEqual(self.dev.evaluate("document.getElementById('civ-levers-say').textContent"),
                             "Nine cities by turn 100 — CIVVIS’s win rate was 24 percentage points higher in games that reached this milestone. CIVVIS reached it in 33% of recent games, down from 50%.")
            self.assertEqual(self.dev.evaluate("document.querySelector('#civ-levers .rank-sub > span').textContent"),
                             "Lv 8 Deity games. Bars show the 95% range for the difference in win rate between similar games. Other factors may explain the gap. See how CIVVIS tests this in self-play.")
            levers_note = self.dev.evaluate("document.querySelector('#civ-levers details.fine').innerHTML")
            self.assertIn("zero-bonus CIVVIS", levers_note)
            self.assertIn("../../battle-civvis-ai-in-civ-6/#bonus-levels", levers_note)
            self.assertIn("../elo-rankings/", levers_note)
            # First on the page, and each row stands inside it.
            self.assertTrue(self.dev.evaluate(
                "(() => { const box = document.getElementById('civ-levers'), r = box.getBoundingClientRect();"
                " return box.offsetHeight > 0 && r.bottom <= document.querySelector('nav.civ-steps').getBoundingClientRect().top"
                " && [...box.querySelectorAll('.civ-lever *')].every((n) => n.getBoundingClientRect().right <= r.right + 0.5)"
                " && document.documentElement.scrollWidth <= innerWidth; })()"), width)
        # `made_record` has no mark with games enough on both sides.
        self.opened(1440)
        self.assertEqual(json.loads(self.dev.evaluate(
            "JSON.stringify([document.getElementById('civ-levers-say').textContent, document.querySelector('#civ-levers .is-head').offsetHeight, document.getElementById('civ-levers-list').children.length])")),
            ["No milestone shows a clear link to more wins yet.", 0, 0])

    def test_a_lead_says_how_self_play_s_test_of_it_came_out(self):
        """2026-12-24: the levers were told by their leads alone, and nine
        cities stood above 100 Production, which wins more surely."""
        tally = lambda rules, off, more: {"off": [rules, off, 0], "all": [rules, more, 1]}
        tested = {"games": 9, "any": tally(832, 100, 156), "apart": [], "rules": {"wide": ["", "on", {}]},
                  "measures": [{"name": "cities", "adds": tally(28, 24, 17), "costs": tally(15, 6, 4), "rules": [["wide", 0.5]]}]}
        cut = civs_page.for_page({**levers_record(), "worth_adding": tested}, PAGE)
        # Of the tests this page carries the counts it says, and no rule.
        self.assertEqual(cut["worth_adding"], {"measures": [{"name": "cities", "adds": tally(28, 24, 17)}]})
        (self.stage / "tested.html").write_text(civs_page.fill(PAGE, cut), encoding="utf-8")
        for width in (1440, 320):
            self.opened(width, "tested.html")
            said = json.loads(self.dev.evaluate("JSON.stringify([...document.querySelectorAll('#civ-levers-list .civ-step-name')].map((n) => [...n.childNodes].map((c) => c.textContent)))"))
            self.assertEqual(said, [["Nine cities by turn 100", "Self-play: 24 of 28 rules adding them win more"], ["Half the leader\u2019s science at turn 100"]])
            self.assertIn(". In self-play 24 of the 28 rules that add them win more with the Diplomatic victory off, and 17 with every victory on. In the last two weeks",
                          self.dev.evaluate("document.querySelector('#civ-levers-list a').dataset.tipText"))
            self.assertTrue(self.dev.evaluate("[...document.querySelectorAll('#civ-levers small')].every((n) => n.scrollWidth <= n.clientWidth) && document.documentElement.scrollWidth <= innerWidth"), width)

    def with_mods(self, *lots) -> dict:
        """`levers_record` with games against two mods, `lots` of (level, mod,
        day, cities at turn 100, games, won), and their techs and cards."""
        record = levers_record()
        fields = record["games"]["fields"]
        kept = {"diplo": 1, "city2": 15, "city3": 30, "invaded": -1, "rival_cities50": 4, "victories_on": 1, "victory": 1, "cities50": 4, "science100": -1}
        rows = [[*({**kept, "level": level, "day": day, "cities100": cities, "won": int(i < won)}.get(name, 0) for name in fields), mod]
                for level, mod, day, cities, games, won in lots for i in range(games)]
        record["games"]["modded"] = {"fields": [*fields, "rival_mod"], "first": record["games"]["first"], "rows": rows, "mods": ["One", "Two", "Unmet"],
                                     "finished": {str(level): 1 + sum(row[fields.index("level")] == level for row in rows) for level, *_ in lots},
                                     "newest": {str(level): max(lot[2] for lot in lots if lot[0] == level) for level, *_ in lots}}
        tables = record["policy_tech"]["tables"]
        whole = tables["8/any/all"]
        tables["mods/8/any/all"] = {**whole, "techs": {**whole["techs"], "games": 41}, "cards": {**whole["cards"], "games": 42}}
        return record

    def test_the_games_against_ai_mods_are_a_pick_of_their_own(self):
        """2026-12-24: the page left them out, and from December 13 nearly
        every game was one: every card had stopped on December 22."""
        record = self.with_mods((8, 1, 60, 9, 20, 12), (8, 2, 60, 4, 20, 2))
        slot, rest = civs_page.split(civs_page.packed(record, PAGE), PAGE)
        (self.stage / "mods.html").write_text(civs_page.fill(PAGE, slot), encoding="utf-8")
        (self.stage / civs_page.REST).write_text(json.dumps(rest), encoding="utf-8")
        self.addCleanup((self.stage / civs_page.REST).write_text, json.dumps(civs_page.split(made_record(), PAGE)[1]), encoding="utf-8")
        for width in (1440, 390):
            self.opened(width, "mods.html")
            text = lambda place: self.dev.evaluate(f"document.querySelector({json.dumps(place)}).textContent")
            own = text("#civ-counted")
            self.assertRegex(own, r"^200 games against Lv 8 Deity AI · .*, none since except against AI mods · CIVVIS won 36 \(18%\)$")
            self.press("civ-f-rivals", "mods")
            self.assertRegex(text("#civ-counted"), r"^40 games against Lv 8 Deity AI mods · .* · CIVVIS won 14 \(35%\)$")
            self.assertIn("All 40 games: 35%.", text("#civ-cities100 [data-sub]"))
            self.until("/41 games/.test(document.querySelector('#civ-techs [data-sub]').textContent) && /42 games/.test(document.querySelector('#civ-cards [data-sub]').textContent)")
            self.assertTrue(text("#civ-left").startswith("1 of the 41 finished games at this level are left out"))
            # Those met, and not every mod that is rated.
            self.assertIn("ELO Rankings rates: One and Two.", text("#civ-modded"))
            self.assertIn("standard RomanHoliday\u2019s AI Rework / RHAI builds add +1\u2605 extra AI-only bonuses", text("#civ-modded"))
            self.assertIn('href="../tournaments/#bench-mods"', PAGE)
            self.assertTrue(self.dev.evaluate("document.documentElement.scrollWidth <= innerWidth"), width)
            # Nothing to pick in self-play, and the pick holds on the way back.
            self.press("civ-f-rivals", "own")
            self.assertEqual(text("#civ-counted"), own)
        # With no such game there is no such pick.
        self.opened(1440)
        self.assertEqual(self.dev.evaluate("document.getElementById('civ-rivals').offsetHeight + document.getElementById('civ-modded').offsetHeight"), 0)

    def test_the_biggest_levers_count_the_games_against_ai_mods_too(self):
        def said(*lots):
            (self.stage / "both.html").write_text(civs_page.fill(PAGE, civs_page.split(civs_page.packed(self.with_mods(*lots), PAGE), PAGE)[0]), encoding="utf-8")
            self.opened(1440, "both.html")
            return json.loads(self.dev.evaluate(
                "JSON.stringify([document.getElementById('civ-levers-say').textContent, document.getElementById('civ-levers-games').textContent,"
                " document.querySelector('#civ-levers-list a').dataset.tipText])"))
        # A mod that is beaten by nine cities as Civilization VI's own AI is.
        say, games, tip = said((8, 1, 58, 9, 20, 12), (8, 1, 58, 4, 20, 2))
        self.assertEqual(games, "Lv 8 Deity AI, 240 of them, 40 against AI mods")
        self.assertIn("won 40% of 100 games; the rest, 7.1% of 140 games", tip)
        # Of all the last two weeks' games; that it fell is by those against
        # Civilization VI's own AI, met before.
        self.assertTrue(say.endswith("CIVVIS reached it in 38% of recent games, down from 50%."), say)
        # Met by the mod alone, a fall may be the mod's doing.
        say, _, _ = said((8, 1, 90, 9, 10, 9), (8, 1, 90, 4, 40, 0))
        self.assertTrue(say.endswith("CIVVIS reached it in 20% of recent games."), say)
        # Two mods, one beaten by any number of cities and met with nine, one
        # by none and met with four: no lead is made of the difference.
        _, _, tip = said((8, 1, 58, 9, 40, 40), (8, 2, 58, 4, 40, 0))
        self.assertIn("won 57% of 120 games; the rest, 5.0% of 160 games. Among like games +24, 95% range +14 to +35.", tip)

    def test_biggest_levers_explains_when_mix_shift_flips_raw_and_matched_change(self):
        """Simpson's paradox guard: never write '29% of recent games, up from 34%'
        when the stratified change rises while a shifted game mix lowers the raw share."""
        def render(rows):
            record = levers_record()
            fields = record["games"]["fields"]
            mark = {"level": 8, "city2": -1, "city3": -1, "invaded": -1, "cities50": -1, "science100": -1, "founder": -1,
                    "rival_cities50": 4, "victories_on": 1, "victory": 1}
            record["games"]["rows"] = [[{**mark, **row}.get(name, 0) for name in fields] for row in rows]
            (self.stage / "paradox.html").write_text(civs_page.fill(PAGE, civs_page.split(record, PAGE)[0]), encoding="utf-8")
            self.opened(1440, "paradox.html")
            return json.loads(self.dev.evaluate(
                "JSON.stringify([document.getElementById('civ-levers-say').textContent,"
                " document.querySelector('#civ-levers-list a').dataset.tipText,"
                " [...document.querySelectorAll('#civ-levers .is-head span[title]')].map((s) => s.title)])"))

        def batch(diplo, day, count, reached, win_hit, win_miss):
            out = []
            for i in range(count):
                hit = i < reached
                won = int(i < win_hit) if hit else int(i - reached < win_miss)
                out.append({"diplo": diplo, "day": day, "cities100": 9 if hit else 4, "won": won})
            return out

        # Stratified UP (+20pp in diplo=1 and +20pp in diplo=0) while raw share falls (52% earlier -> 29% recent).
        up_rows = (
            batch(1, 10, 100, 60, 48, 4) + batch(0, 10, 20, 2, 2, 0)
            + batch(1, 40, 20, 16, 13, 0) + batch(0, 40, 100, 20, 16, 4)
        )
        say, tip, head_tips = render(up_rows)
        self.assertIn("CIVVIS reached it in 30% of recent games, up 15 points among similar games (52% overall earlier).", say)
        self.assertNotIn("up from 52%", say)
        self.assertIn("In the last two weeks 30% of games had them, up 15 points among similar games (52% overall earlier).", tip)
        self.assertEqual(len(head_tips), 2)
        self.assertIn("Percentage-point win rate lead", head_tips[0])
        self.assertIn("last 14 days", head_tips[1])

        # Opposite direction: stratified DOWN while raw share rises (25% earlier -> 60% recent).
        down_rows = (
            batch(1, 10, 20, 18, 15, 0) + batch(0, 10, 100, 12, 10, 4)
            + batch(1, 40, 100, 70, 56, 4) + batch(0, 40, 20, 0, 0, 0)
        )
        say_down, tip_down, _ = render(down_rows)
        self.assertRegex(say_down, r"CIVVIS reached it in 58% of recent games, down \d+ points among similar games \(25% overall earlier\)\.")
        self.assertNotIn("down from 25%", say_down)
        self.assertRegex(tip_down, r"In the last two weeks 58% of games had them, down \d+ points among similar games \(25% overall earlier\)\.")

    def test_a_lead_is_set_against_games_of_as_many_cities(self):
        """Until 2026-12-24 the list held no districts, which led it, and said
        to start with cities. More cities bring more districts, so the answer
        says what is left of the lead among games that held as many."""
        def said(*lots):
            record = levers_record()
            fields = record["games"]["fields"] = [*record["games"]["fields"], *(name for name in ("districts100", "production100") if name not in record["games"]["fields"])]
            mark = {"level": 8, "diplo": 1, "day": 10, "city2": -1, "city3": -1, "invaded": -1, "cities50": -1, "science100": -1, "founder": -1, "production100": -1,
                    "rival_cities50": 4, "victories_on": 1, "victory": 1}
            record["games"]["rows"] = [[{**mark, "won": int(i < won), "cities100": cities, "districts100": districts}.get(name, 0) for name in fields]
                                       for cities, districts, games, won in lots for i in range(games)]
            (self.stage / "even.html").write_text(civs_page.fill(PAGE, civs_page.split(record, PAGE)[0]), encoding="utf-8")
            self.opened(1440, "even.html")
            return json.loads(self.dev.evaluate("(() => { const a = document.querySelector('#civ-levers-list a');"
                                                " return JSON.stringify([document.getElementById('civ-levers-say').textContent, a.getAttribute('href'), a.dataset.tipText]); })()"))
        # Six cities or four, twelve districts win 30 points more.
        say, href, tip = said((6, 12, 50, 20), (6, 11, 50, 5), (4, 14, 50, 20), (4, 6, 50, 5))
        self.assertEqual(say, "Twelve districts by turn 100 — CIVVIS’s win rate was 30 percentage points higher in games that reached this milestone (30 at the same number of cities). CIVVIS reached it in 50% of recent games.")
        self.assertEqual(href, "../unreviewed-gen-ai-charts/#civ-districts")
        self.assertRegex(tip, r"^Twelve districts by turn 100: won 40% of 100 games; the rest, 10% of 100 games\. Among like games \+30, 95% range \+\d+ to \+\d+; 30 at the same number of cities\.")
        # Eight cities win, and four do not, whatever stands in them.
        say, _, tip = said((8, 12, 60, 30), (8, 6, 30, 15), (4, 12, 30, 0), (4, 6, 120, 0))
        self.assertEqual(say, "Twelve districts by turn 100 — CIVVIS’s win rate was 23 percentage points higher in games that reached this milestone (no clear lead at the same number of cities). CIVVIS reached it in 38% of recent games.")
        self.assertIn("; no clear lead at the same number of cities.", tip)

    def test_a_lever_is_cut_where_its_chart_is(self):
        """Each lever opens a chart, of this page or of Unreviewed, and says
        the turn or the count that chart's own sentence is cut at."""
        away = "../unreviewed-gen-ai-charts/#"
        other = (BETA / "random.html").read_text(encoding="utf-8")
        marks = re.findall(r'\{ to: "([^"]+)", name: "([^"]+)"', PAGE)
        self.assertEqual(len(marks), 9)
        for place, _ in marks:
            self.assertEqual((other if place.startswith(away) else PAGE).count(f'id="{place.removeprefix(away)}"'), 1, place)
        self.assertEqual([place for place, _ in marks if place.startswith(away)], [away + "civ-districts", away + "civ-spent"])
        self.assertRegex(other, r"\bWEALTHY = 100\b")
        self.assertIn('"With " + WEALTHY + " Production or more at turn 100, "', other)
        ends = PAGE[PAGE.index("const ENDS = {"):PAGE.index("const says = (city")]
        for name, cut in (("second city by turn 29", "Founded by turn 29"), ("third city by turn 41", "Founded by turn 41"),
                          ("No invasion by turn 75", "invaded by turn 75"), ("Five cities", "With five or more"),
                          ("Nine cities", "With nine or more"), ("Half the leader", "With half the leader")):
            self.assertTrue(any(name in said for _, said in marks), name)
            self.assertIn(cut, ends)

    def test_a_gap_that_is_the_games_and_not_the_choice_is_said_to_be_par_s(self):
        # At Lv 5 a third city went down in the twenty games that won ten, and
        # in none of the twenty with the Religious victory off, which won none:
        # 50% to 0% of twenty is no luck, and each is its own games' par.
        self.opened(1440)
        self.press("civ-f-games", "5")
        self.assertEqual(self.dev.evaluate("document.querySelector('#civ-city3 .civ-says').textContent"),
                         "Founded by turn 41, 50% won; later or never, 0%, about the gap their pars alone would give.")

    def test_a_chart_says_its_answer_and_when_it_could_be_luck(self):
        for width in (1440, 390):
            self.opened(width)
            said = json.loads(self.dev.evaluate(
                "JSON.stringify(Object.fromEntries(['city2', 'cities50', 'cities100'].map((n) => {"
                " const b = document.querySelector('#civ-' + n + ' .civ-says'); return [n, b && b.textContent]; })))"))
            # Every second city here went down on turn 15: nothing to set it against.
            self.assertEqual(said, {"city2": None, "cities50": "With five or more, 25% won; with two or fewer, 25%, which could be luck.",
                                    "cities100": "With nine or more, 50% won; with three or fewer, 0%."})
            self.assertEqual(json.loads(self.dev.evaluate(
                "JSON.stringify([...document.querySelectorAll('#civ-cities50-stand .civ-tile')].map((t) => [...t.children].map((n) => n.textContent)))")),
                [["CIVVIS\u2019s cities at turn 50", "3", "median over 52 games \u00b7 the best rival it had met held 4"],
                 ["Level with the best rival or ahead", "38%", "20 of 52 games held as many cities as the best rival at turn 50, or more"],
                 ["Nine or more cities at turn 100", "50%", "20 of 40 games \u00b7 the median held 6"]])

    def test_a_column_and_a_belief_stand_beside_their_own_weeks_par(self):
        # Beside every game together (12 of 40, 30%) Tithe's 5 of 10 leads and
        # Pilgrimage's 2 of 10 trails; Tithe won what its week did, and
        # Pilgrimage twice what its own did.
        for width in (1440, 390):
            self.opened(width)
            self.press("civ-f-games", "6")
            told = json.loads(self.dev.evaluate(
                "JSON.stringify([...document.querySelectorAll('#civ-founders .civ-row')].map((r) => { const at = (n) => { const b = r.querySelector('.civ-range ' + n).getBoundingClientRect(); return (b.left + b.right) / 2; };"
                " return [r.querySelector('.civ-row-name').textContent, Math.abs(at('b') - at('i')) <= 1, at('b'), r.dataset.tipText]; }))"))
            # Founder beliefs are conditioned on religion-founding games in
            # each week so founding a religion does not inflate every belief's
            # edge over par (Tithe = 50% vs week-2 religion par 50%, Pilgrimage
            # = 20% vs week-1 religion par 20%).
            self.assertEqual([row[:2] for row in told], [["Tithe", True], ["Pilgrimage", True]])
            self.assertGreater(told[0][2], told[1][2] + 20)
            self.assertTrue(told[0][3].endswith(". Par 50% (0.0 points)."), told[0][3])
            self.assertTrue(told[1][3].endswith(". Par 20% (0.0 points)."), told[1][3])
            # The second city: turn 12 in ten games of the first week, turn 18
            # in its other ten and all twenty of the second, (1 + 10) of 30.
            columns = json.loads(self.dev.evaluate(
                "JSON.stringify([...document.querySelectorAll('#civ-city2 .civ-col')].filter((c) => c.querySelector('.civ-par')).map((c) => {"
                " const box = c.getBoundingClientRect(), line = c.querySelector('.civ-par').getBoundingClientRect(), bar = c.querySelector('.civ-bar').getBoundingClientRect();"
                " return {par: (box.bottom - line.bottom) / box.height, bar: bar.height / box.height, wide: Math.round(box.width - line.width), tip: c.dataset.tipText}; }))"))
            self.assertEqual(len(columns), 2)
            self.assertTrue(columns[0]["tip"].endswith(". Par 10.0% (+10.0 points)."), columns[0]["tip"])
            self.assertTrue(columns[1]["tip"].endswith(". Par 37% (\u22123.3 points)."), columns[1]["tip"])
            for column, rate, par in ((columns[0], 0.2, 0.1), (columns[1], 10 / 30, 11 / 30)):
                self.assertAlmostEqual(column["par"] / column["bar"], par / rate, delta=0.03)
                self.assertEqual(column["wide"], 0)
            self.assertIn("All 40 games: 30%. Line: par, what the same weeks\u2019 games won.",
                          self.dev.evaluate("document.querySelector('#civ-city2 [data-sub]').textContent"))
            self.assertEqual(json.loads(self.dev.evaluate(
                "JSON.stringify([...document.querySelectorAll('#civ-religion .civ-tile-sub')].map((n) => n.textContent))")),
                ["CIVVIS won 7 of 20 games \u00b7 par 30%", "CIVVIS won 5 of 20 games \u00b7 par 30%"])

    def test_games_with_the_religious_victory_off_are_their_own_par(self):
        # One week, the Diplomatic victory off throughout: Tithe's ten games
        # had the Religious victory off as well, and none of those twenty was
        # won. Beside the week's other games as well, par would say 25%.
        self.opened(1440)
        self.press("civ-f-games", "5")
        told = self.dev.evaluate("document.querySelector('#civ-founders .civ-row').dataset.tipText")
        self.assertIn("Tithe", told)
        self.assertTrue(told.endswith(". Par 0% (0.0 points)."), told)

    def test_games_aimed_at_the_same_victory_are_their_own_par(self):
        # One week with every victory on: Tithe's ten games were all aimed at
        # Science, and none of those twenty was won. Beside the twenty aimed
        # at the Religious victory as well, par would say 25%.
        self.opened(1440)
        self.press("civ-f-games", "4")
        told = self.dev.evaluate("document.querySelector('#civ-founders .civ-row').dataset.tipText")
        self.assertIn("Tithe", told)
        self.assertTrue(told.endswith(". Par 0% (0.0 points)."), told)

    def test_a_religion_is_read_by_the_victory_the_games_aimed_for(self):
        for width in (1440, 390):
            self.opened(width)
            self.press("civ-f-games", "3")
            self.assertEqual(self.dev.evaluate("document.querySelector('#civ-religion-say .civ-says').textContent"),
                             "Aimed at the Religious victory, 50% won with a religion, 0% without."
                             " Aimed at another, 10% won with a religion, 10% without, which could be luck.")
            # The two figures over every game stand, and each game is in one
            # row under one of them.
            self.assertEqual(json.loads(self.dev.evaluate(
                "JSON.stringify([...document.querySelectorAll('#civ-religion .civ-tile')].map((t) => [t.querySelector('.civ-tile-value').textContent, t.querySelector('.civ-tile-sub').textContent,"
                " ...[...t.querySelectorAll('.civ-row')].map((r) => r.querySelector('.civ-row-name').textContent + ' ' + r.querySelector('.civ-row-value').textContent)]))")),
                [["37%", "CIVVIS won 11 of 30 games \u00b7 par 26%", "Aimed at Religious 50%(20)", "Aimed at another 10%(10)"],
                 ["8.0%", "CIVVIS won 4 of 50 games \u00b7 par 15%", "Aimed at Religious 0%(10)", "Aimed at another 10%(40)"]])
            # One scale for both: 10% stands at the same place in each, and
            # none of the ten at the left end, short of its line.
            at = json.loads(self.dev.evaluate(
                "JSON.stringify([...document.querySelectorAll('#civ-religion .civ-range')].map((r) => { const box = r.getBoundingClientRect(), of = (n) => { const b = r.querySelector(n).getBoundingClientRect(); return (b.left + b.right) / 2 - box.left; };"
                " return [of('b'), of('i'), r.querySelector('u').getBoundingClientRect().width, box.width]; }))"))
            self.assertEqual(len(at), 4)
            self.assertAlmostEqual(at[1][0], at[3][0], delta=1)
            self.assertAlmostEqual(at[2][0], 3, delta=1)
            self.assertGreater(at[2][1], at[2][0] + 10)
            self.assertGreater(at[0][0], at[0][1] + 10)
            # A range over more games is the narrower.
            self.assertLess(at[3][2], at[1][2])
            self.assertGreater(at[0][3], 60)

    def test_a_belief_s_list_says_which_clearly_mattered(self):
        said = "document.querySelector('#civ-{} [data-sub]').textContent"
        self.opened(1440)
        self.press("civ-f-games", "3")
        # Two beliefs, both clear: there is no other to speak of.
        self.assertEqual(self.dev.evaluate(said.format("founders")),
                         "Tithe went with more wins, and Pilgrimage with fewer.The follower belief was Pilgrimage every time.")
        self.assertFalse(self.dev.evaluate("!!document.getElementById('civ-followers')"))
        # Two follower beliefs are a choice, and have their chart.
        self.press("civ-f-games", "2")
        self.assertEqual(self.dev.evaluate(said.format("followers")), "Neither clearly went with more wins or fewer.")
        self.assertEqual(self.dev.evaluate("[...document.querySelectorAll('#civ-followers .civ-row-name')].map((n) => n.textContent).join()"), "Pilgrimage,Tithe")
        # One founder belief is set against none, so the list has no answer.
        self.assertEqual(self.dev.evaluate(said.format("founders")), "")

    def test_no_figure_hides_its_column_s_par(self):
        for width in (1440, 390):
            self.opened(width)
            hidden = json.loads(self.dev.evaluate(
                "JSON.stringify([...document.querySelectorAll('#civ-filtered .civ-col')].filter((c) => { const p = c.querySelector('.civ-par');"
                " if (!p) return false; const line = p.getBoundingClientRect(), cap = c.querySelector('.civ-cap').getBoundingClientRect();"
                " return line.top > cap.top + 1 && line.bottom < cap.bottom - 1; }).map((c) => c.dataset.tipText))"))
            self.assertEqual(hidden, [])

    def test_a_gap_that_is_the_weeks_and_not_the_choice_could_be_luck(self):
        # `says` sets the two ends' rates less their pars against each other.
        self.assertIn("const gap = Math.sign(w1 / g1 - w2 / g2) * ((w1 - e1) / g1 - (w2 - e2) / g2);", PAGE)
        self.assertIn("const luck = gap <= 1.96 * Math.sqrt(", PAGE)

    def test_a_card_s_edge_and_its_shading_are_over_its_par(self):
        self.opened(1440)
        told = json.loads(self.dev.evaluate(
            "JSON.stringify([...document.querySelectorAll('#civ-cards tbody tr:not(.is-base)')].map((r) => {"
            " const edge = r.querySelector('.civ-heat-edge'), cell = r.querySelector('td.civ-heat-cell[data-tip-value]');"
            " return [r.querySelector('.civ-heat-name').textContent, edge.textContent.split('\u00b1')[0].trim(), edge.className.split(' ').pop(), cell.textContent, cell.style.background]; }))"))
        # Both won 20% where every game won 12%. The first's weeks won 11%;
        # the second's won 20%, so it is no better than they were.
        self.assertEqual([row[:4] for row in told], [["Professional Army of the Long Name", "+9.0", "is-up", "20"], ["Raid", "0.0", "is-unsure", "20"]])
        self.assertNotEqual(told[0][4], told[1][4])

    def test_no_window_hides_a_column_the_reader_is_not_told_of(self):
        # A scroll box takes what does not fit without a sign of it, so it is
        # asked for its own widths.
        for width in (360, 390, 639, 640, 768, 939, 940, 1100, 1120, 1440):
            with self.subTest(width=width):
                self.opened(width)
                for sort in ("order", "before", "ahead", "early"):
                    self.press("civ-techs", sort)
                    self.assertEqual(json.loads(self.dev.evaluate(
                        "JSON.stringify([...document.querySelectorAll('#civ-techs .civ-scroll, #civ-cards .civ-scroll')]"
                        ".map((n) => n.scrollWidth - n.clientWidth))")), [0, 0], sort)

    def test_a_phone_keeps_the_column_the_techs_are_sorted_by(self):
        heads = ("JSON.stringify([...document.querySelectorAll('#civ-techs th')].filter((n) => n.offsetWidth)"
                 ".map((n) => n.textContent.trim()).filter(Boolean).slice(2))")
        self.opened(390)
        for sort, head in (("before", ["Before the others"]), ("ahead", ["Ahead of the tree"]), ("early", ["Edge when early"])):
            self.press("civ-techs", sort)
            self.assertEqual(json.loads(self.dev.evaluate(heads)), head)
        self.opened(1440)
        self.assertEqual(len(json.loads(self.dev.evaluate(heads))), 6)

    def test_a_phone_shows_a_card_s_edge_and_every_turn_and_a_tap_reads_one(self):
        self.opened(390)
        seen = json.loads(self.dev.evaluate(
            "JSON.stringify((() => { const box = document.querySelector('#civ-cards .civ-scroll').getBoundingClientRect();"
            " const row = [...document.querySelectorAll('#civ-cards tr')].find((r) => r.textContent.includes('Long Name'));"
            " const inside = (n) => { const b = n.getBoundingClientRect(); return b.width > 0 && b.left >= box.left - 1 && b.right <= box.right + 1; };"
            " const turns = [...row.querySelectorAll('td.civ-heat-cell[data-tip-value]')], edge = row.querySelector('.civ-heat-edge');"
            " const tip = document.querySelector('.civ-tip'), before = !tip || tip.hidden; turns[9].click();"
            " const after = document.querySelector('.civ-tip');"
            " return {turns: turns.length, inside: turns.every(inside), edge: inside(edge), lines: new Set(turns.map((n) => n.getBoundingClientRect().top)).size,"
            "  before, after: !after.hidden, says: after.textContent}; })())"))
        self.assertEqual((seen["turns"], seen["inside"], seen["edge"], seen["lines"]), (22, True, True, 1))
        self.assertEqual((seen["before"], seen["after"]), (True, True))
        self.assertIn("20%", seen["says"])

    def test_the_tables_not_opened_on_are_asked_for_when_a_filter_is_reached_for(self):
        names = "[...document.querySelectorAll('#civ-techs td.civ-tech-name')].map((n) => n.textContent).join()"
        self.asked.clear()
        self.opened(1440)
        self.assertEqual(self.dev.evaluate(names), "Clear,Small,Luck,Worse")
        self.assertNotIn(civs_page.REST, self.asked)
        # A pointer on the filters is a head start, and asks once.
        for _ in range(2):
            self.dev.evaluate("document.querySelector('#civ-filtered .civ-filters').dispatchEvent(new PointerEvent('pointerenter'))")
        self.press("civ-f-games", "7")
        self.until(f"{names} === 'Luck'")
        self.assertIn("77 games", self.dev.evaluate("document.querySelector('#civ-techs [data-sub]').textContent"))
        self.assertIn("No game here has its policy cards", self.dev.evaluate("document.getElementById('civ-cards').textContent"))
        self.press("civ-f-games", "8")
        self.assertEqual(self.dev.evaluate(names), "Clear,Small,Luck,Worse")
        self.assertEqual(self.dev.evaluate("document.querySelectorAll('#civ-filtered [aria-busy]').length"), 0)
        self.assertEqual(self.asked.count(civs_page.REST), 1)

    def test_a_level_not_played_of_late_says_so(self):
        # "Last 7" counts back from the level's own newest game: on December 23
        # it was December 8 to 13 for Lv 4, and nothing said it was no newer.
        counted = "document.getElementById('civ-counted').textContent.split(' \u00b7 ')[1]"
        self.opened(1440)
        for level, dates in (("7", "Nov 11, none since"), ("6", "Nov 15\u201316"), ("5", "Nov 16")):
            self.press("civ-f-games", level)
            self.assertEqual(self.dev.evaluate(counted), dates, level)

    def test_the_diplomatic_victory_off_is_not_read_with_the_religious_off_too(self):
        counted = "document.getElementById('civ-counted').textContent.split(' \u00b7 ')"
        self.opened(1440)
        self.press("civ-f-games", "5")
        for pick, said in (("any", ["CIVVIS won 10 (25%)"]),
                           ("off", ["Diplomatic victory off", "CIVVIS won 10 (50%)"]),
                           ("religion_off", ["Diplomatic and Religious victories off", "CIVVIS won 0 (0%)"]),
                           ("on", ["every victory allowed", "CIVVIS won 0"])):
            self.press("civ-f-diplo", pick)
            self.assertEqual(self.dev.evaluate(counted)[-len(said):], said, pick)
            self.assertTrue(self.dev.evaluate(counted)[0].startswith({"any": "40 games ", "on": "0 games "}.get(pick, "20 games ")), pick)

    def test_a_file_that_does_not_arrive_is_said_and_asked_for_again(self):
        names = "[...document.querySelectorAll('#civ-techs td.civ-tech-name')].map((n) => n.textContent).join()"
        self.opened(1440)
        type(self).lost = True
        try:
            self.press("civ-f-games", "7")
            self.until("document.querySelector('#civ-techs [data-sub]').textContent === 'The figures for these games did not arrive.'")
        finally:
            type(self).lost = False
        # The figures of the level before are not left under this one's name.
        self.assertEqual(self.dev.evaluate(names), "")
        self.dev.evaluate("document.querySelector('#civ-techs [data-chart] button').click()")
        self.until(f"{names} === 'Luck'")

    def test_policy_cards_caps_at_top_25_and_expands_on_show_all(self):
        record = made_record()
        pt = record["policy_tech"]
        pt["cards"] = [f"Card {i:02d}" for i in range(32)]
        pt["slots"] = ["economic"] * 32
        pt["tables"]["8/any/all"]["cards"] = {
            "games": 100,
            "wins": 20,
            "base": [100, 20] + [0, 0] * 24,
            "rows": [[i, 20, 4 + (i % 5), 0, 20, 4 + (i % 5)] for i in range(32)],
            "pars": [[200] for _ in range(32)],
        }
        (self.stage / "many-cards.html").write_text(civs_page.fill(PAGE, civs_page.split(record, PAGE)[0]), encoding="utf-8")
        self.opened(1440, "many-cards.html")
        rows = "document.querySelectorAll('#civ-cards tbody tr:not(.is-base)').length"
        self.assertEqual(self.dev.evaluate(rows), 25)
        self.assertEqual(self.dev.evaluate("document.querySelector('#civ-cards .rank-more').textContent"), "Show all 32")
        self.assertIn("Expand the table", self.dev.evaluate("document.querySelector('#civ-cards .rank-more').title"))
        self.assertIn("Lv 8 Deity — Civ VI AI gets +40% Science/Culture/Faith, +100% Production/Gold, +4 Combat Strength, +50% unit XP, +4 Warriors, +2 Builders, +2 Settlers", self.dev.evaluate("document.querySelector('#civ-f-games button[data-value=\"8\"]').title"))
        self.assertIn("Military (red)", self.dev.evaluate("document.querySelector('#civ-cards button[data-slot=\"military\"]').title"))
        self.assertIn("RomanHoliday&#8217;s AI Rework", PAGE)
        self.dev.evaluate("document.querySelector('#civ-cards .rank-more').click()")
        self.assertEqual(self.dev.evaluate(rows), 32)
        self.assertEqual(self.dev.evaluate("document.querySelector('#civ-cards .rank-more').textContent"), "Show the top 25")


class TheTablesNotOpenedOn(unittest.TestCase):
    def test_the_slot_keeps_the_table_the_page_opens_on_and_the_file_has_all(self):
        made = made_record()
        slot, rest = civs_page.split(made, PAGE)
        self.assertEqual(list(slot["policy_tech"]["tables"]), ["8/any/all"])
        self.assertEqual(slot["policy_tech"]["rest"], civs_page.REST)
        self.assertEqual(rest, made_record()["policy_tech"])
        self.assertEqual({key: value for key, value in slot.items() if key != "policy_tech"},
                         {key: value for key, value in made.items() if key != "policy_tech"})
        self.assertEqual(made, made_record())

    def test_a_page_that_asks_for_no_file_keeps_everything(self):
        made = made_record()
        self.assertEqual(civs_page.split(made, PAGE.replace(civs_page.ASKS_FOR_THE_REST, "PT.none")), (made, None))
        self.assertEqual(civs_page.split(None, PAGE), (None, None))
        self.assertEqual(civs_page.split({**made, "policy_tech": None}, PAGE), ({**made, "policy_tech": None}, None))
        # Without the table it opens on, the page would open on a wait.
        del made["policy_tech"]["tables"]["8/any/all"]
        self.assertEqual(civs_page.split(made, PAGE), (made, None))

    def test_filling_the_page_writes_the_file_beside_it(self):
        with tempfile.TemporaryDirectory() as scratch:
            page = pathlib.Path(scratch) / "index.html"
            page.write_text(PAGE, encoding="utf-8")
            with mock.patch.object(civs_page, "record", return_value=made_record()), contextlib.redirect_stderr(io.StringIO()), \
                 mock.patch.dict("os.environ", clear=False) as env:
                env.pop("CIVVIS_FILL_CACHE", None)
                self.assertEqual(civs_page.main(["civs_page.py", scratch, str(page)]), 0)
            self.assertEqual(json.loads((page.parent / civs_page.REST).read_text(encoding="utf-8")), made_record()["policy_tech"])
            self.assertIn('"rest":"tables.json"', page.read_text(encoding="utf-8"))

    def test_structured_search_metadata_and_column_tooltips(self):
        block = re.search(r'<script type="application/ld\+json">\s*(\{.*?\})\s*</script>', PAGE, re.S)
        self.assertIsNotNone(block, "Civ Analytics should expose Schema.org Dataset JSON-LD")
        data = json.loads(block.group(1))
        self.assertEqual(data.get("@context"), "https://schema.org")
        self.assertEqual(data.get("@type"), "Dataset")
        self.assertEqual(data.get("url"), "https://civvis.ai/charts/civ-analytics/")
        self.assertTrue(data.get("isAccessibleForFree"))
        for phrase in (
            "Expected baseline win rate given the mix of games in this bucket",
            "95% statistical confidence interval (Wilson score) around the win rate",
            'corner.title = "Policy card slotted by CIVVIS during the game";',
            "Typical position in CIVVIS’s research order",
            "How many tech-tree slots earlier (+) or later (−)",
            'sum.title = "Expand the underlying counts, win rates, par, and 95% confidence intervals as a table";',
            'reset.title = "Clear the search query and slot filter to show all policy cards";',
            'clear.title = "Clear the tech search query to show all technologies";',
            'emptyClear.title = "Clear the civilization search query to show all civilizations";',
        ):
            self.assertIn(phrase, PAGE)


if __name__ == "__main__":
    unittest.main()
