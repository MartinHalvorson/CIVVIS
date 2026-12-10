#!/usr/bin/env python3
"""ELO Rankings, one table on Home, Tournaments and ELO Rankings.

Operator, 2026-11-28: "merge the home elo ranking and the elo chart together
into the same elo ranking table and replace both copies with this new merged
results. fill out as completely as possible". And later that day, of the two
tables side by side it was first drawn as: "fix the elo rankings table. (it
appears at least twice). it should be all one table. have civ 6 computer
control be just over the 2 columns it represents, not the first col with the
player strategies. we should also have data on the player strategies playing
firaxis civ 6. please fill that out too".

The table is a block of three parts, its rules, its markup and its script,
that stands in each of the three pages byte for byte. This holds the copies to
one another and to where each page keeps it, the scale of cheating to the
engine's own ladder, and, in a browser, the table as it is drawn from a
record: one table, every player in one ranking, a column a setup, Civilization
VI's name over its own two columns and no other, the levels and the strategies
with their benchmark figures under it and the levels' simulator stand-ins
under CIVVIS self-play, the mods' row last, any column sorting the table, and
the players' names staying while the columns scroll under them.

Set `CIVVIS_TEST_CHROME` to run the browser part with a particular binary.

    python3 beta/elo_table_test.py
"""

from __future__ import annotations

import json
import os
import pathlib
import re
import shutil
import subprocess
import tempfile
import time
import unittest
import urllib.request

import elo_page
import home_rankings
from verify import Devtools, find_chrome, free_port, fresh_profile, tether

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
PAGES = {name: (BETA / file).read_text(encoding="utf-8")
         for name, file in (("home", "landing.html"), ("tournaments", "tournaments.html"), ("elo", "elo.html"))}
PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")

#: The block's three parts, each from its first line through its last.
PARTS = {
    "rules": ("  /* elo-table: begin", "  /* elo-table: end */\n"),
    "markup": ("        <!-- elo-table: begin", "        <!-- elo-table: end -->\n"),
    "script": ("  <script>\n  // elo-table: begin", "  // elo-table: end\n  </script>\n"),
}


def part(page: str, name: str) -> str:
    begin, end = PARTS[name]
    at = page.index(begin)
    return page[at:page.index(end, at) + len(end)]


def cut(page: str, start: str, end: str) -> str:
    at = page.index(start)
    return page[at:page.index(end, at) + len(end)]


RULES = part(PAGES["home"], "rules")
MARKUP = part(PAGES["home"], "markup")
SCRIPT = part(PAGES["home"], "script")


#: The roster's strategies, as `home_rankings.roster` names them: a row each on Home's scoreboard.
ROSTER = {"jack": {"name": "JackOfAllTrades", "tilt": "Balanced"}, "siege": {"name": "SiegeTheDay", "tilt": "Domination"},
          "moonshot": {"name": "MoonshotMaven", "tilt": "Science"}, "holy": {"name": "HolyRoller", "tilt": "Religion"}}


def rated(elo: float, margin: float, games: int, wins: int, **more) -> dict:
    return {"elo": elo, "margin": margin, "games": games, "wins": wins, "bound": "", **more}


def elo_record(ledger: bool = True) -> dict:
    """ELO Rankings' record (`beta/elo_page.py`) as the table reads it.

    The four-player fits the ratings began with, the record itself (every
    victory on) and `off`, each with the simulator's stand-ins at Deity and
    Prince; the two six-player fits, each with its Prince anchor; and two
    more setups, the agents alone. With the run ledger, each six-player fit
    has the Firaxis levels from the benchmark (Prince with no figure), the
    strategies whose lanes played those games (HolyRoller both ways, and with
    the Diplomatic victory on MoonshotMaven, which no fit here rates) and a
    person from their hot seat games; without it, none of them."""
    def agents(holy, jack):
        rows = [{"kind": "agent", "id": "holy", "name": "HolyRoller", "tilt": "Religion", **rated(holy, 30, 400, 250)}]
        if jack is not None:
            rows.append({"kind": "agent", "id": "jack", "name": "JackOfAllTrades", "tilt": "Balanced", **rated(jack, 29, 400, 200)})
        return rows

    def fit(rows, tables, players, simulator, firaxis=None, people=()):
        return {"strategies": {"rows": rows, "tables": tables, "players": players, "turns": 250, "runs": 1, "latest_run": "2026-11-27"},
                "simulator": simulator, "firaxis": firaxis if ledger else None, "people": list(people) if ledger else []}

    def four(holy, jack, deity):
        return fit(agents(holy, jack) + [{"kind": "rung", "name": "Deity", "levels": [8], "elo": deity, "margin": 46}], 9000, 4,
                   [{"level": 8, "name": "Deity", "elo": deity, "margin": 46}, {"level": 4, "name": "Prince", "elo": 1000.0, "margin": 0}])

    def six(holy, jack, deity, king, dev, seats):
        firaxis = {"days": 7, "games": 40, "to": "2026-11-27T10:00:00Z", "levels": [
            {"level": 8, "name": "Deity", "now": rated(deity, 90, 30, 9)},
            {"level": 5, "name": "King", "now": rated(king, 150, 10, 7)},
            {"level": 4, "name": "Prince", "now": None},
        ], "agents": seats}
        return fit(agents(holy, jack), 480, 6, [{"level": 4, "name": "Prince", "elo": 1000.0, "margin": 0}],
                   firaxis, [{"name": "dev", **rated(dev, 180, 3, 2)}])

    record = four(holy=1547, jack=1155, deity=1955)
    record["off"] = four(holy=1543, jack=1191, deity=1940)
    record["setups"] = {
        "continents6_no_diplo": six(holy=1837, jack=1351, deity=1830, king=1064, dev=1100, seats=[
            {"id": "holy", "name": "HolyRoller", "tilt": "Religion", "now": rated(1700, 110, 25, 6), "levels": [[8, 20, 3], [5, 5, 3]]}]),
        "continents6": six(holy=1920, jack=1412, deity=1402, king=978, dev=1210, seats=[
            {"id": "holy", "name": "HolyRoller", "tilt": "Religion", "now": rated(1500, 120, 15, 5), "levels": [[8, 15, 5]]},
            {"id": "moonshot", "name": "MoonshotMaven", "tilt": "Science", "now": rated(1250, 140, 12, 2), "levels": [[8, 12, 2]]}]),
        "continents6_science": fit(agents(1300, 1400), 120, 6, []),
        "pangaea2": fit(agents(1200, None), 120, 2, []),
    }
    # The two categories with no setup of their own (`elo_page.CONTROL`),
    # each from its own games against the nearest fit: Deity never beaten
    # with the Religious victory off as well, and the duels, one AI a game,
    # which the Domination lane's strategy played.
    record["control"] = {
        "continents6_no_diplo_religion": {"fit": "continents6_no_diplo", "firaxis": {
            "days": 7, "games": 22, "rivals": 5, "to": "2026-11-27T09:00:00Z", "agents": [],
            "levels": [{"level": 8, "name": "Deity", "now": rated(2050, 300, 20, 0, bound="lower")}]}},
        "pangaea2_domination": {"fit": "pangaea2_no_religion", "firaxis": {
            "days": 7, "games": 50, "rivals": 1, "to": "2026-11-27T11:00:00Z",
            "levels": [{"level": 8, "name": "Deity", "now": rated(1800, 160, 40, 2)},
                       {"level": 5, "name": "King", "now": rated(1050, 220, 10, 8)}],
            "agents": [{"id": "jack", "name": "JackOfAllTrades", "tilt": "Balanced", "now": rated(1300, 200, 50, 10),
                        "levels": [[8, 40, 2], [5, 10, 8]]}]}},
    } if ledger else {}
    # Home's reading, from the verification games alone (`elo_page.verified`):
    # the strategies and the levels rated together, Prince the baseline; the
    # Diplo + Religion off games never met Prince, so nothing there is rated.
    prince = {"level": 4, "name": "Prince", **rated(1000.0, 0, 10, 10), "baseline": True}
    record["verified"] = {
        "continents6_no_diplo": {"days": 30, "games": 120, "rated": 120, "rivals": 5, "to": "2026-11-27T10:00:00Z", "baseline": 4,
            "levels": [{"level": 8, "name": "Deity", **rated(1720, 170, 90, 12)}, {"level": 5, "name": "King", **rated(1150, 190, 20, 14)}, prince],
            "agents": [{"id": "holy", "name": "HolyRoller", "tilt": "Religion", **rated(1710, 175, 70, 20), "levels": [[8, 50, 8], [5, 10, 7], [4, 10, 10]]},
                       {"id": "moonshot", "name": "MoonshotMaven", "tilt": "Science", **rated(1540, 150, 50, 11), "levels": [[8, 40, 4], [5, 10, 7]]}],
            # The players beyond the benchmark's own, on Home's scoreboard
            # alone: a strategy given two steps of the AI bonuses, the AI on
            # a mod at Prince and at Deity, Dev, and a centaur: Dev to turn
            # 54, HolyRoller closing the game out.
            "boosted": [{"id": "holy", "name": "HolyRoller", "tilt": "Religion", "cheat": 2, **rated(1900, 260, 6, 5), "levels": [[8, 6, 5]]}],
            "mods": [{"id": "real-strategy", "name": "Real Strategy v2.3.1", "level": 8, **rated(1460, 300, 8, 1)},
                     {"id": "rhai", "name": "RHAI v3.2.8", "level": 4, **rated(1080, 240, 9, 6)}],
            "people": [{"name": "dev", **rated(1330, 280, 4, 2), "levels": [[8, 4, 2]]}],
            "centaurs": [{"person": "dev", "turn": 54, "id": "holy", "name": "HolyRoller", "tilt": "Religion", **rated(1650, 290, 3, 2, bound="lower"), "levels": [[8, 3, 2]]}]},
        "continents6": {"days": 30, "games": 100, "rated": 100, "rivals": 5, "to": "2026-11-27T10:00:00Z", "baseline": 4,
            "levels": [{"level": 8, "name": "Deity", **rated(1470, 165, 90, 25)}, prince],
            "agents": [{"id": "moonshot", "name": "MoonshotMaven", "tilt": "Science", **rated(1590, 160, 60, 20), "levels": [[8, 50, 15], [4, 10, 5]]},
                       {"id": "holy", "name": "HolyRoller", "tilt": "Religion", **rated(1570, 170, 40, 15), "levels": [[8, 40, 10]]}]},
        "continents6_no_diplo_religion": {"days": 30, "games": 22, "rated": 0, "rivals": 5, "to": "2026-11-27T09:00:00Z", "baseline": 4,
                                          "levels": [], "agents": []},
        "pangaea2_domination": {"days": 30, "games": 50, "rated": 50, "rivals": 1, "to": "2026-11-27T11:00:00Z", "baseline": 4,
            "levels": [{"level": 8, "name": "Deity", **rated(1780, 205, 40, 2)}, prince],
            "agents": [{"id": "siege", "name": "SiegeTheDay", "tilt": "Domination", **rated(1290, 175, 50, 12), "levels": [[8, 40, 2], [4, 10, 10]]}]},
    } if ledger else None
    # Home's scoreboard, every player a row, from that reading (`elo_page.scoreboard`).
    record["scoreboard"] = elo_page.scoreboard(record["verified"], ROSTER)
    return record


class Copies(unittest.TestCase):
    def test_the_three_pages_carry_the_one_table_byte_for_byte(self):
        for name, page in PAGES.items():
            for piece, (begin, end) in PARTS.items():
                self.assertEqual(page.count(begin), 1, (name, piece))
                self.assertEqual(part(page, piece), part(PAGES["home"], piece), (name, piece))
            # Each has the one slot the script reads, and publishing fills it.
            self.assertEqual(page.count('<script type="application/json" id="elo-data">null</script>'), 1, name)
        for at in ("home_at", "tournaments_at", "elo_at"):
            self.assertIn(f'fill elo_page.py "$out/${at}/index.html"', PUBLISH)
        # What the three tables were before it is gone from every page.
        for name, page in PAGES.items():
            for gone in ('class="elo-rank"', 'class="rank-list"', "data-rank-note></span>\n            <a", "#tour-elo .elo-pair",
                         "// ---- Player strategies", "show(VIEWS.off", 'const item = el("li", "rank-row'):
                self.assertNotIn(gone, page, (name, gone))
            # And so are the two tables side by side it was first drawn as
            # ("it should be all one table"): one table in one pane.
            for gone in ("elo-pair", 'data-elo-side="', "is-hover", "eloRow", "leading"):
                self.assertNotIn(gone, page, (name, gone))
            self.assertEqual(part(page, "markup").count("<table "), 1, name)
            self.assertEqual(part(page, "markup").count('<div class="elo-scroll">'), 1, name)

    def test_each_page_keeps_it_where_it_stood(self):
        # Home: the page's first part, under the line it opens on, over the
        # benchmark (2026-11-27: "put the elo chart at the top of home/ too,
        # above the benchmarks"), with its head and the way to the ratings
        # over time.
        home = PAGES["home"]
        main = cut(home, '<main class="shell">', "</main>")
        self.assertEqual(re.findall(r"<section [^>]*\bid=\"([\w-]+)\"", main), ["elo", "bench", "watch"])
        section = cut(home, '<section class="res-block home-elo" id="elo" aria-labelledby="home-elo-title" hidden>', "</section>")
        self.assertIn('<h2 class="res-side-title" id="home-elo-title">ELO Rankings</h2>', section)
        self.assertIn('<p class="home-bench-more"><a href="../charts/elo-rankings/">Elo over time</a></p>', section)
        self.assertIn(MARKUP, section)
        # Tournaments: the first thing in the left column, its title the way
        # to ELO Rankings.
        tournaments = PAGES["tournaments"]
        left = cut(tournaments, '<div class="tour-main">', '<div class="tour-side">')
        self.assertEqual(re.findall(r'<section [^>]*id="([a-z-]+)"', left)[0], "tour-elo")
        section = cut(tournaments, '<section class="tour-section" id="tour-elo" hidden', "</section>")
        self.assertIn('<a href="../charts/elo-rankings/" title="ELO Rankings: the ratings now and over time">ELO Rankings</a></h2>', section)
        self.assertIn(MARKUP, section)
        # ELO Rankings: the player strategies at the top, then the graph.
        elo = PAGES["elo"]
        record = elo[elo.index('<div class="elo-record" id="elo-record" hidden>'):]
        self.assertEqual(re.findall(r'<section [^>]*id="([a-z-]+)"', record), ["rank-strategies", "elo-over-time"])
        section = cut(elo, '<section class="res-section" id="rank-strategies" data-elo-card hidden', "</section>")
        self.assertIn(MARKUP, section)
        # The script stands after the slot it reads, on every page.
        for name, page in PAGES.items():
            self.assertLess(page.index('id="elo-data"'), page.index(SCRIPT), name)
        # On Home, after the benchmark's: `home_rankings_test.py` reads the
        # page's first `el` and `day` as Win Analytics'.
        self.assertLess(home.index('document.getElementById("home-benchmark")'), home.index(SCRIPT))

    def test_its_rules_are_its_own(self):
        # Every rule of the block is under `.elo-table`, so it touches
        # nothing else on any page, and no page's own rules reach into it.
        style = re.sub(r"/\*.*?\*/", "", RULES, flags=re.S)
        style = re.sub(r"@(media|container)[^{]*\{", "", style)
        selectors = [chunk.rsplit("{", 1)[0].strip() for chunk in style.split("}") if "{" in chunk]
        self.assertGreater(len(selectors), 30)
        for selector in selectors:
            for one in selector.split(","):
                self.assertTrue(one.strip().startswith(".elo-table"), one)
        # Each kind faintly its colour ("we can highlight dev blue, civvis
        # gold, and firaxis red in the elo table. faint"), with a key.
        for kind, ink in (("agent", "var(--gold) 14%"), ("level", "#e5534b 15%"), ("person", "var(--accent) 16%")):
            self.assertIn(f".elo-table tbody tr.is-{kind} {{ --elo-ink: color-mix(in srgb, {ink}, transparent); }}", RULES)
        self.assertIn(".elo-table tbody tr { height: 34px; background: var(--elo-ink, transparent); }", RULES)
        self.assertIn('<p class="elo-kinds"><span class="elo-kind is-agent">CIVVIS AI</span>'
                      '<span class="elo-kind is-level">Classic Firaxis AI</span><span class="elo-kind is-person">Dev</span></p>', MARKUP)
        # The player's name stays at the card's edge while the columns
        # scroll under it: the cell is the card's own colour with its row's
        # ink over that, so nothing shows through it.
        self.assertIn(".elo-table th.is-ident, .elo-table td.is-ident { position: sticky; left: 0; z-index: 1; text-align: left; "
                      "background: var(--panel); }", RULES)
        self.assertIn(".elo-table tbody td.is-ident { background: linear-gradient(var(--elo-ink, transparent), var(--elo-ink, transparent)), "
                      "var(--panel); }", RULES)
        for name, page in PAGES.items():
            self.assertRegex(page, r"\.(res|tour)-section \{[^}]*background: var\(--panel\);", name)
        # A part's name wraps inside the columns it is over: Civilization
        # VI's is wider than its two.
        self.assertIn("white-space: normal; text-wrap: balance;", cut(RULES, ".elo-table thead th.elo-side-head {", "}"))
        # Hidden until its script has a record to draw; nothing of the record
        # is trusted as markup.
        self.assertIn('<div class="elo-table" hidden>', MARKUP)
        self.assertIn("table.hidden = false;", SCRIPT)
        self.assertNotIn("innerHTML", SCRIPT)

    def test_the_columns_are_every_setup_rated_in_the_operator_s_order(self):
        # "6p Continents Online (Diplo off, Diplo on, science, culture,
        # religion, diplomacy, domination, score) , 2P Pangaea (religion off,
        # religion on)", with Home's two, the four-player fits, between them;
        # on the left, what Civilization VI itself measured.
        columns = re.findall(r'\["(\w+)", "([\w +]+)", (SIX|FOUR|TWO)\]', cut(SCRIPT, "const SELF = [", "];"))
        # With the Diplomatic and the Religious victory both off, third
        # (operator 2026-12-06: "a third noncheating new table with 6P
        # continents no diplo no religion"), as in Civilization VI's columns.
        self.assertEqual(columns, [
            ("continents6_no_diplo", "Diplo off", "SIX"), ("continents6", "Diplo on", "SIX"),
            ("continents6_no_diplo_religion", "Diplo + Religion off", "SIX"),
            ("continents6_science", "Science", "SIX"), ("continents6_culture", "Culture", "SIX"),
            ("continents6_religion", "Religion", "SIX"), ("continents6_diplomacy", "Diplomacy", "SIX"),
            ("continents6_domination", "Domination", "SIX"), ("continents6_score", "Score", "SIX"),
            ("pangaea4_no_diplo", "Diplo off", "FOUR"), ("pangaea4", "Diplo on", "FOUR"),
            ("pangaea2_no_religion", "Religion off", "TWO"), ("pangaea2", "Religion on", "TWO")])
        self.assertIn('const SIX = "6P Continents Online", FOUR = "4P Pangaea", TWO = "2P Pangaea";', SCRIPT)
        # Civilization VI's columns are a category each, the four tables of
        # win rates (operator 2026-12-05: "games from this tourney should
        # update the respective cateorgy for our elo scoring and win rates"):
        # Diplo off first, as the table opens, then Diplo on, then the two
        # with no setup of their own, the record's `control`.
        control = re.findall(r'\["(\w+)", "([\w +]+)", (SIX|FOUR|TWO)\]', cut(SCRIPT, "const CONTROL = [", "];"))
        self.assertEqual(control, [
            ("continents6_no_diplo", "Diplo off", "SIX"), ("continents6", "Diplo on", "SIX"),
            ("continents6_no_diplo_religion", "Diplo + Religion off", "SIX"), ("pangaea2_domination", "Domination", "TWO")])
        self.assertEqual([key for key, _, _ in control[2:]], list(elo_page.CONTROL))
        self.assertEqual([key for key, _, _ in control[:2]], [key for key, on in elo_page.SETUPS.items() if on is not None])
        # Each is read against a fit the table has a self-play column for.
        self.assertLessEqual({setup for _, setup in elo_page.CONTROL.values()}, {key for key, _, _ in columns})
        self.assertEqual(sorted(table for table, _ in elo_page.CONTROL.values()) + sorted(elo_page.TABLES.values()),
                         ["duel", "religion_off", "off", "on"])
        self.assertIn("const controlView = (key) => setups[key] || APART[key] || FOUR_PLAYER[STANDS[key]] || null;", SCRIPT)
        # Each six-player column is a fit the record names, and the
        # four-player two are the record itself and its `off`.
        self.assertEqual({key for key, _, game in columns if game == "SIX"} | {key for key, _, game in columns if game == "TWO"},
                         set(elo_page.SETUPS))
        self.assertIn("const FOUR_PLAYER = { pangaea4: data, pangaea4_no_diplo: data.off || null };", SCRIPT)
        # The two parts, Civilization VI's first, each named over its own
        # columns and no other ("have civ 6 computer control be just over the
        # 2 columns it represents, not the first col with the player
        # strategies").
        # Home ranks by the verification games alone: Civilization VI's part
        # only, named for them (operator 2026-12-07).
        self.assertIn('const SIDES = VERIFIED ? ["control"] : ["control", "self"];', SCRIPT)
        self.assertIn('const sideHead = { control: VERIFIED ? "Civilization VI · verification games" : "Civilization VI · computer control", '
                      'self: "CIVVIS self-play" };', SCRIPT)
        self.assertIn('const VERIFIED = !!table.closest("[data-elo-verified]");', SCRIPT)
        self.assertIn('<div class="res-section" data-elo-verified>\n' + MARKUP.split("\n")[0], PAGES["home"])
        for name in ("tournaments", "elo"):
            self.assertNotIn("data-elo-verified>", PAGES[name], name)
        self.assertIn("name.colSpan = columns.length;", SCRIPT)
        self.assertNotIn("columns.length +", SCRIPT)


class Cheating(unittest.TestCase):
    """The scale of cheating beside a level: "Prince 0, King 1, Emperor 2,
    Immortal 3, Deity 4"."""

    LEVELS = [(int(level), name) for level, name in re.findall(r'\[(\d+), "(\w+)"\]', cut(SCRIPT, "const LEVELS = [", "];"))]
    FAIR = int(re.search(r"const FAIR = (\d+);", SCRIPT)[1])

    def test_the_levels_are_the_ones_elo_rankings_rates(self):
        self.assertEqual(self.LEVELS, [(level, home_rankings.CIV6_RUNGS[level - 1].title()) for level in elo_page.LEVELS[::-1]])
        self.assertEqual([(name, level - self.FAIR) for level, name in self.LEVELS],
                         [("Deity", 4), ("Immortal", 3), ("Emperor", 2), ("King", 1), ("Prince", 0)])
        self.assertIn("cheating: n - FAIR });", SCRIPT)
        # An agent and a person are handed nothing.
        self.assertEqual(SCRIPT.count(", cheating: 0 })"), 2)

    def test_the_scale_runs_two_steps_past_deity(self):
        """Operator 2026-12-08: "add a lv 5 and lv 6 on the cheat scale (so what
        a lv 9 ai and a lv 10 ai would cheat at)". Lv 9 and Lv 10 keep a row
        each, 5 and 6 on the scale, by the engine's own `data/cheat_scale.json`:
        the shipped per-step amounts carried one and two steps past Deity."""
        beyond = re.findall(r'\[(\d+), "(\w+ \w+)"\]', cut(SCRIPT, "const BEYOND = [", "].map("))
        self.assertEqual(beyond, [("10", "2 steps"), ("9", "1 step")])
        self.assertIn('tilt: "Deity + " + steps + ", none rated yet"', SCRIPT)
        self.assertIn('name: "Lv " + n,', SCRIPT)
        self.assertIn("cheating: n - FAIR, at: { control: {}, self: {} } }));", SCRIPT)
        self.assertIn("for (const r of [...order(sort), ...BEYOND, MODS]) {", SCRIPT)
        self.assertIn("0 at Prince, 4 at Deity. 5 and 6 are Lv 9 and Lv 10, one and two steps past Deity.", SCRIPT)
        ladder = json.loads((ROOT / "data" / "difficulties.json").read_text(encoding="utf-8"))
        past = json.loads((ROOT / "data" / "cheat_scale.json").read_text(encoding="utf-8"))
        fair, step, deity = ladder["prince"], ladder["king"], ladder["deity"]
        self.assertEqual(sorted(past), ["lv10", "lv9"])
        for level, _ in beyond:
            rung, scale = past["lv" + level], int(level) - self.FAIR
            self.assertEqual(rung["name"], "Lv " + level)
            self.assertEqual(rung["order"] - fair["order"], scale)
            self.assertEqual(rung["ai_era_boosts"], scale)
            self.assertEqual(rung["ai_xp_pct"], scale * step["ai_xp_pct"])
            for kind, pct in step["ai_yield_pct"].items():
                self.assertEqual(rung["ai_yield_pct"][kind], scale * pct, (level, kind))
            self.assertEqual(rung["ai_combat_strength"], deity["ai_combat_strength"] + scale - 4)
            self.assertEqual(rung["ai_bonus_units"], {"warrior": scale, "builder": (scale + 1) // 2, "settler": scale // 2})

    def test_the_scale_counts_the_steps_of_bonus_the_game_hands_its_own_ai(self):
        # The engine's ladder is the game's own (`data/difficulties.json`):
        # Prince hands the AI nothing, and each level over it one more step
        # of its bonuses. The scale is that count.
        ladder = json.loads((ROOT / "data" / "difficulties.json").read_text(encoding="utf-8"))
        fair = ladder[home_rankings.CIV6_RUNGS[self.FAIR - 1]]
        self.assertEqual(home_rankings.CIV6_RUNGS[self.FAIR - 1], "prince")
        self.assertEqual([key for key in fair if key.startswith("ai_")], [])
        step = ladder[home_rankings.CIV6_RUNGS[self.FAIR]]
        self.assertGreater(step["ai_xp_pct"], 0)
        for level, name in self.LEVELS:
            rung, scale = ladder[name.lower()], level - self.FAIR
            self.assertEqual(rung["order"] - fair["order"], scale, name)
            self.assertEqual(rung.get("ai_era_boosts", 0), scale, name)
            self.assertEqual(rung.get("ai_xp_pct", 0), scale * step["ai_xp_pct"], name)
            self.assertEqual(rung.get("ai_yield_pct", {}).get("production", 0), scale * step["ai_yield_pct"]["production"], name)


class Drawn(unittest.TestCase):
    """The table, drawn in a browser from a filled page."""

    READ = """(() => { const table = document.querySelector('.elo-table');
      const rows = [...table.querySelectorAll('tbody tr')];
      const text = row => [...row.children].map(cell => { const at = cell.querySelector('.elo-box') || cell;
        return at.firstChild ? at.firstChild.textContent : ''; });
      const span = node => { if (!node) return null; const r = node.getBoundingClientRect(); return [Math.round(r.left), Math.round(r.right)]; };
      const heads = [...table.querySelectorAll('thead tr')];
      const over = text => [...heads[0].children].find(cell => cell.textContent === text);
      const part = n => heads.length ? heads[0].querySelectorAll('.elo-side-head')[n] : null;
      const under = side => { const cells = rows.length ? [...rows[0].children].filter(cell => cell.dataset.eloSide === side) : [];
        return cells.length ? [span(cells[0])[0], span(cells[cells.length - 1])[1]] : null; };
      return {hidden: table.hidden || table.closest('section').hidden,
        tables: table.querySelectorAll('table').length, panes: table.querySelectorAll('.elo-scroll').length,
        rows: rows.map(text), sides: [...rows[0].children].map(cell => cell.dataset.eloSide || ''),
        kinds: rows.map(row => row.className),
        inks: Object.fromEntries(rows.map(row => [row.className, getComputedStyle(row).backgroundColor])),
        titles: rows.map(row => row.title), cells: rows.map(row => [...row.children].map(cell => cell.title)),
        heads: heads.map(row => [...row.children].map(cell => [cell.textContent.trim(), cell.colSpan, cell.rowSpan])),
        over: {control: span(part(0)), self: span(part(1)), player: span(over('Player')),
          cheating: span(over('Scale of Cheating'))},
        under: {control: under('control'), self: under('self'), player: rows.length ? span(rows[0].children[1]) : null,
          cheating: rows.length ? span(rows[0].children[2]) : null},
        sub: table.querySelector('.elo-sub').textContent, label: table.querySelector('table').getAttribute('aria-label'),
        legend: [...table.querySelectorAll('.elo-kind')].filter(chip => !chip.hidden).map(chip => chip.textContent),
        pressed: [...table.querySelectorAll('.rank-sort')].filter(b => b.getAttribute('aria-pressed') === 'true').map(b => b.dataset.sort),
        note: table.querySelector('[data-elo-note]').textContent,
        wide: document.documentElement.scrollWidth > innerWidth}; })()"""

    DASH = "–"

    @classmethod
    def setUpClass(cls):
        cls.stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-elo-table-"))
        cls.profile = fresh_profile("civvis-elo-table-profile-")
        cls.chrome = None
        cls.pages = {}
        for name, page in PAGES.items():
            for kind, record in (("full", elo_record()), ("bare", elo_record(ledger=False))):
                path = cls.stage / f"{name}-{kind}.html"
                path.write_text(elo_page.fill(page, record), encoding="utf-8")
                cls.pages[name, kind] = path.as_uri()
        chrome = os.environ.get("CIVVIS_TEST_CHROME") or find_chrome()
        if not pathlib.Path(chrome).exists() and not shutil.which(chrome):
            return
        port = free_port()
        cls.chrome = subprocess.Popen(
            [chrome, "--headless=new", f"--remote-debugging-port={port}", f"--user-data-dir={cls.profile}",
             "--no-first-run", "--disable-gpu", "--window-size=1280,1200", "about:blank"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        tether(cls.chrome)
        target, deadline = None, time.time() + 60
        while time.time() < deadline and target is None:
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{port}/json", timeout=2) as answer:
                    pages = [page for page in json.load(answer) if page.get("type") == "page"]
                target = next((page for page in pages if page.get("webSocketDebuggerUrl")), None)
            except OSError:
                time.sleep(0.2)
        if target is None:
            cls.chrome.terminate()
            cls.chrome = None
            raise AssertionError("Chrome never offered a debuggable page within 60s")
        cls.dev = Devtools(target["webSocketDebuggerUrl"])
        cls.dev.call("Page.enable")
        cls.dev.call("Runtime.enable")

    @classmethod
    def tearDownClass(cls):
        if cls.chrome:
            cls.chrome.terminate()
            try:
                cls.chrome.wait(timeout=5)
            except subprocess.TimeoutExpired:
                cls.chrome.kill()
        shutil.rmtree(cls.stage, ignore_errors=True)
        shutil.rmtree(cls.profile, ignore_errors=True)

    def drawn(self, page: str, kind: str = "full", width: int = 1280) -> dict:
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        address = self.pages[page, kind]
        self.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
        ready = "document.readyState === 'complete' && location.href === %s && !!document.querySelector('.elo-table tbody tr')" % json.dumps(address)
        for attempt in range(1, 5):
            self.dev.call("Page.navigate", {"url": address})
            deadline = time.time() + 15
            while time.time() < deadline:
                try:
                    if self.dev.evaluate(ready):
                        return self.dev.evaluate(self.READ)
                except Exception:  # noqa: BLE001 - the page may be between two documents
                    pass
                time.sleep(0.1)
            print(f"attempt {attempt}: {page} had not drawn its ELO Rankings after 15s; opening it again.")
        self.fail(f"{page} never drew its ELO Rankings ({self.dev.console[-5:]})")

    def opened(self, page: str, kind: str = "full") -> None:
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        address = self.pages[page, kind]
        self.dev.call("Page.navigate", {"url": address})
        deadline = time.time() + 15
        while time.time() < deadline:
            try:
                if self.dev.evaluate("document.readyState === 'complete' && location.href === %s" % json.dumps(address)):
                    return
            except Exception:  # noqa: BLE001 - the page may be between two documents
                pass
            time.sleep(0.1)
        self.fail(f"{page} never loaded")

    def test_home_ranks_by_the_verification_games_alone(self):
        # Operator 2026-12-07: "civvis elo rankings on home/ should be based
        # only on the verification games played against firaxis. not on self
        # play", and "lets make lv 4 prince firaxis ai baseline at 1000.
        # everything else works off of that". Home's one table is the
        # Civilization VI columns alone, each from the record's `verified`:
        # no self-play column, no self-play figure, no person.
        drawn = self.drawn("home")
        self.assertFalse(drawn["hidden"])
        dash = self.DASH
        self.assertEqual(drawn["heads"], [
            [["", 1, 3], ["Player", 1, 3], ["Scale of Cheating", 1, 3], ["Civilization VI · verification games", 4, 1]],
            [["6P Continents Online", 3, 1], ["2P Pangaea", 1, 1]],
            [[name, 1, 1] for name in ("Diplo off", "Diplo on", "Diplo + Religion off", "Domination")]])
        self.assertEqual(drawn["sides"], ["", "", ""] + ["control"] * 4)
        self.assertEqual(drawn["over"]["control"], drawn["under"]["control"])
        self.assertIsNone(drawn["over"]["self"])
        # It opens on Diplo off: every player by what it did there, Prince at
        # the baseline, then those with no figure there, the levels with none
        # anywhere the highest first; the mods' row last.
        self.assertEqual(drawn["pressed"], ["control:continents6_no_diplo"])
        self.assertEqual(drawn["rows"], [
            ["1", "Lv 8 Deity", "4", "1720", "1470", dash, "1780"],
            ["2", "HolyRoller", "0", "1710", "1570", dash, dash],
            ["3", "MoonshotMaven", "0", "1540", "1590", dash, dash],
            ["4", "Lv 5 King", "1", "1150", dash, dash, dash],
            ["5", "Lv 4 Prince", "0", "1000", "1000", dash, "1000"],
            ["6", "SiegeTheDay", "0", dash, dash, dash, "1290"],
            ["", "Lv 7 Immortal", "3", dash, dash, dash, dash],
            ["", "Lv 6 Emperor", "2", dash, dash, dash, dash],
            ["", "Lv 10", "6", dash, dash, dash, dash],
            ["", "Lv 9", "5", dash, dash, dash, dash],
            ["", "Mods", dash, dash, dash, dash, dash],
        ])
        # Nothing of self-play or of the people: the record's self-play
        # figures (HolyRoller's 1837, the stand-ins) and its person are not
        # read; the note alone names self-play, to say so.
        page = json.dumps({**drawn, "note": ""}, ensure_ascii=False)
        for absent in ("1837", "JackOfAllTrades", "dev", "self-play", "stand-in"):
            self.assertNotIn(absent, page)
        self.assertEqual(drawn["legend"], ["CIVVIS AI", "Classic Firaxis AI"])
        self.assertIn("from the verification games in Civilization VI alone: Lv 4 Prince is the baseline at 1000", drawn["sub"])
        self.assertEqual(drawn["label"], "ELO of every player, from the verification games in Civilization VI alone")
        # What each figure is, pointed at.
        cells = drawn["cells"]
        self.assertEqual(cells[4][3], "Civilization VI, 6P Continents Online, Diplo off: the baseline, held at 1000: every figure in "
                                      "this column is measured from it. Our seat won 10 of 10 verification games against five of it, "
                                      "rated from these games alone")
        self.assertEqual(cells[1][3], "Civilization VI, 6P Continents Online, Diplo off: won 20 of 70 verification games, each against "
                                      "five of the classic Firaxis AI (Lv 8: 8 of 50, Lv 5: 7 of 10, Lv 4: 10 of 10), rated from these "
                                      "games alone; 95% interval 1535–1885")
        self.assertEqual(cells[0][3], "Civilization VI, 6P Continents Online, Diplo off: our seat won 12 of 90 verification games against "
                                      "five of it, rated from these games alone; 95% interval 1550–1890")
        self.assertEqual(cells[5][6], "Civilization VI, 2P Pangaea, Domination: won 12 of 50 verification games, each against one of "
                                      "the classic Firaxis AI (Lv 8: 2 of 40, Lv 4: 10 of 10), rated from these games alone; "
                                      "95% interval 1115–1465")
        self.assertEqual(drawn["note"],
                         "Civilization VI alone: the verification games of the last 30 days through Nov 27, each game in the column "
                         "of its own category, 6P Continents Online 120 Diplo off, 100 Diplo on and 22 Diplo + Religion off; 2P Pangaea "
                         "50 Domination. No self-play figure is read. In each column the CIVVIS AI strategies, each from the games its "
                         "victory lane played, and the classic Firaxis AI's levels, five of it at a six-player table and one in a duel, "
                         "are rated together from those games alone, with Lv 4 Prince held at 1000: the baseline every other figure is "
                         "measured from. 6P Continents Online Diplo + Religion off has had no game against Lv 4 Prince in that time, so "
                         "nothing there can be measured from it yet. The Scale of Cheating counts the steps of the bonuses Civilization "
                         "VI hands its own AI over Prince; the CIVVIS AI plays with none. ± is the 95% margin of error.")
        self.assertFalse(drawn["wide"])
        # Any column sorts: the duels rank the players by what each did there.
        self.dev.evaluate("document.querySelector('.elo-table [data-sort=\"control:pangaea2_domination\"]').click(), true")
        again = self.dev.evaluate(self.READ)
        self.assertEqual(again["pressed"], ["control:pangaea2_domination"])
        self.assertEqual([(row[1], row[6]) for row in again["rows"]][:3],
                         [("Lv 8 Deity", "1780"), ("SiegeTheDay", "1290"), ("Lv 4 Prince", "1000")])
        self.assertEqual(self.dev.console, [])

    def test_home_with_no_record_of_the_games_shows_no_ranking(self):
        # A clone that never fetched the ledger has no verification games:
        # Home shows no ELO Rankings at all, rather than self-play.
        self.opened("home", "bare")
        shown = self.dev.evaluate("""({section: document.getElementById('elo').hidden, table: document.querySelector('.elo-table').hidden,
          fair: document.querySelector('.fair-elo').hidden, rows: document.querySelectorAll('.elo-table tbody tr').length})""")
        self.assertEqual(shown, {"section": True, "table": True, "fair": True, "rows": 0})
        self.assertEqual(self.dev.console, [])

    def test_one_table_every_player_ranked_together_every_column_filled_that_can_be(self):
        drawn = self.drawn("elo")
        self.assertFalse(drawn["hidden"])
        dash = self.DASH
        # One table ("it should be all one table"), three rows of head: over
        # the player and the scale of cheating nothing, then the name of each
        # part over its own columns; the game each column was played at; and
        # the columns.
        self.assertEqual((drawn["tables"], drawn["panes"]), (1, 1))
        self.assertEqual(drawn["heads"][0], [["", 1, 3], ["Player", 1, 3], ["Scale of Cheating", 1, 3],
                                             ["Civilization VI · computer control", 4, 1], ["CIVVIS self-play", 13, 1]])
        self.assertEqual(drawn["heads"][1], [["6P Continents Online", 3, 1], ["2P Pangaea", 1, 1],
                                             ["6P Continents Online", 9, 1], ["4P Pangaea", 2, 1], ["2P Pangaea", 2, 1]])
        self.assertEqual(drawn["heads"][2], [[name, 1, 1] for name in (
            "Diplo off", "Diplo on", "Diplo + Religion off", "Domination",
            "Diplo off", "Diplo on", "Diplo + Religion off", "Science", "Culture", "Religion", "Diplomacy", "Domination", "Score",
            "Diplo off", "Diplo on",
            "Religion off", "Religion on")])
        self.assertEqual(drawn["sides"], ["", "", ""] + ["control"] * 4 + ["self"] * 13)
        # "have civ 6 computer control be just over the 2 columns it
        # represents, not the first col with the player strategies":
        # Civilization VI's name stands over its own columns exactly (four,
        # a category each, since 2026-12-05), clear of the player's and the
        # scale's, and CIVVIS self-play's over its thirteen.
        self.assertEqual(drawn["over"]["control"], drawn["under"]["control"])
        self.assertEqual(drawn["over"]["self"], drawn["under"]["self"])
        self.assertEqual(drawn["over"]["player"], drawn["under"]["player"])
        self.assertLessEqual(drawn["over"]["player"][1], drawn["over"]["cheating"][0])
        self.assertLessEqual(drawn["over"]["cheating"][1], drawn["over"]["control"][0])
        self.assertLessEqual(drawn["over"]["control"][1], drawn["over"]["self"][0])
        # It opens on Diplo off, both parts' heads pressed: every player by
        # the figure that measures it, an agent's in self-play, a level's and
        # a person's in Civilization VI (Prince, with no benchmark figure, by
        # its stand-in); a player with no figure there follows, and the levels
        # with none anywhere, the highest first; the mods' row last.
        self.assertEqual(drawn["pressed"], ["control:continents6_no_diplo", "self:continents6_no_diplo"])
        # In Civilization VI: the levels from the benchmark, the strategies
        # from the benchmark games their lanes played ("we should also have
        # data on the player strategies playing firaxis civ 6"), a strategy
        # with no such game a dash, and the person from their hot seat games.
        # A game rates its own category: the Religious-off games and the
        # duels have a column each, and no figure of theirs is in Diplo off.
        # Deity, never beaten with the Religious victory off, is "at least".
        self.assertEqual([row[:7] for row in drawn["rows"]], [
            ["1", "HolyRoller", "0", "1700", "1500", dash, dash],
            ["2", "Lv 8 Deity", "4", "1830", "1402", "2050+", "1800"],
            ["3", "JackOfAllTrades", "0", dash, dash, dash, "1300"],
            ["4", "dev", "0", "1100", "1210", dash, dash],
            ["5", "Lv 5 King", "1", "1064", "978", dash, "1050"],
            ["6", "Lv 4 Prince", "0", dash, dash, dash, dash],
            ["7", "MoonshotMaven", "0", dash, "1250", dash, dash],
            ["", "Lv 7 Immortal", "3", dash, dash, dash, dash],
            ["", "Lv 6 Emperor", "2", dash, dash, dash, dash],
            ["", "Lv 10", "6", dash, dash, dash, dash],
            ["", "Lv 9", "5", dash, dash, dash, dash],
            ["", "Mods", dash, dash, dash, dash, dash],
        ])
        # Self-play: the agents in every fit that rated them; a level's
        # stand-in where the fit rated one (the six-player fits seat only the
        # Prince anchor); nothing for a person, for a strategy no fit rates or
        # for the mods; a dash for a setup not yet rated (Diplo + Religion
        # off here, its fit not yet published).
        self.assertEqual([row[7:] for row in drawn["rows"]], [
            ["1837", "1920", dash, "1300", dash, dash, dash, dash, dash, "1543", "1547", dash, "1200"],
            [dash] * 9 + ["1940", "1955", dash, dash],
            ["1351", "1412", dash, "1400", dash, dash, dash, dash, dash, "1191", "1155", dash, dash],
            [dash] * 13,
            [dash] * 13,
            ["1000", "1000"] + [dash] * 7 + ["1000", "1000", dash, dash],
            [dash] * 13,
            [dash] * 13,
            [dash] * 13,
            [dash] * 13,
            # Lv 10 and Lv 9: nothing rates either yet.
            [dash] * 13,
            [dash] * 13,
        ])
        # Each kind faintly its own colour, the three apart; the mods' none.
        inks = drawn["inks"]
        self.assertEqual(len({inks["is-agent"], inks["is-level"], inks["is-person"]}), 3, inks)
        for kind in ("is-agent", "is-level", "is-person"):
            self.assertNotIn(inks[kind], ("rgba(0, 0, 0, 0)", "transparent"), kind)
        self.assertEqual(inks["is-mods"], "rgba(0, 0, 0, 0)")
        # A row and a figure say what they are when pointed at.
        said = drawn["titles"]
        self.assertIn("Scale of cheating 0: plays with no bonus", said[0])
        self.assertIn("Civilization VI, 6P Continents Online, Diplo off: won 6 of 25 benchmark games, each against five of the classic "
                      "Firaxis AI (Lv 8: 3 of 20, Lv 5: 3 of 5), rated against the levels’ figures in this column; 95% interval 1590–1810",
                      said[0])
        self.assertIn("CIVVIS self-play, 6P Continents Online, Diplo off: won 250 of 400 rated tables; 95% interval 1807–1867", said[0])
        self.assertIn("Scale of cheating 4: 4 steps of the bonuses Civilization VI hands its own AI", said[1])
        self.assertIn("Civilization VI, 6P Continents Online, Diplo off: our seat won 9 of 30 benchmark games against five of it; "
                      "95% interval 1740–1920", said[1])
        self.assertIn("Civilization VI, 6P Continents Online, Diplo on: won 2 of 3 games against the Civ AI Agents in Civilization VI", said[3])
        self.assertIn("Scale of cheating 0: Civilization VI hands its own AI no bonus at this level", said[5])
        # The two steps past Deity say what they are, and that nothing rates them yet.
        self.assertEqual(said[9], "Lv 10\nScale of cheating 6: 6 steps of the bonuses Civilization VI hands its own AI, two more "
                                  "than Deity’s. The game has no such level: CIVVIS hands them to an AI. None is rated yet")
        self.assertEqual(said[10], "Lv 9\nScale of cheating 5: 5 steps of the bonuses Civilization VI hands its own AI, one more "
                                  "than Deity’s. The game has no such level: CIVVIS hands them to an AI. None is rated yet")
        self.assertEqual(said[11], "Mods of Civilization VI’s AI: none is rated yet")
        self.assertEqual(drawn["cells"][6][4], "Civilization VI, 6P Continents Online, Diplo on: won 2 of 12 benchmark games, each against five "
                                               "of the classic Firaxis AI (Lv 8: 2 of 12), rated against the levels’ figures in this column; "
                                               "95% interval 1110–1390")
        self.assertEqual(drawn["cells"][1][16], "CIVVIS self-play, 4P Pangaea, Diplo off: the simulator’s stand-in for it, our agent with "
                                                "the level’s handicap (Deity), rated at these tables; 95% interval 1894–1986")
        self.assertEqual(drawn["cells"][0][10], "CIVVIS self-play, 6P Continents Online, Science: won 250 of 400 rated tables; 95% interval 1270–1330")
        # The two categories with no setup of their own say the fit our seat
        # is read at, and a duel that it is one AI a game.
        self.assertEqual(drawn["cells"][1][5], "Civilization VI, 6P Continents Online, Diplo + Religion off: our seat won 0 of 20 benchmark games "
                                               "against five of it (read against the 6P Continents Online Diplo off self-play fit); "
                                               "95% interval 1750–2350")
        self.assertEqual(drawn["cells"][1][6], "Civilization VI, 2P Pangaea, Domination: our seat won 2 of 40 benchmark games against one of it "
                                               "(read against the 2P Pangaea Religion off self-play fit); 95% interval 1640–1960")
        self.assertEqual(drawn["cells"][2][6], "Civilization VI, 2P Pangaea, Domination: won 10 of 50 benchmark games, each against one of the "
                                               "classic Firaxis AI (Lv 8: 2 of 40, Lv 5: 8 of 10), rated against the levels’ figures in this "
                                               "column; 95% interval 1100–1500")
        # How it is counted: each fit's tables, what is not yet rated, and
        # whose games a strategy's figure in Civilization VI is.
        self.assertIn("6P Continents Online Diplo off 480, 6P Continents Online Diplo on 480, 6P Continents Online Science 120, "
                      "4P Pangaea Diplo off 9,000, 4P Pangaea Diplo on 9,000, 2P Pangaea Religion on 120.", drawn["note"])
        self.assertIn("Not yet rated: 6P Continents Online Diplo + Religion off, 6P Continents Online Culture, 6P Continents Online Religion, 6P Continents Online Diplomacy, "
                      "6P Continents Online Domination, 6P Continents Online Score, 2P Pangaea Religion off.", drawn["note"])
        self.assertIn("The classic Firaxis AI in Civilization VI: benchmark games of the last 7 days through Nov 27, each game in the "
                      "column of its own category, 6P Continents Online 40 Diplo off, 40 Diplo on and 22 Diplo + Religion off; "
                      "2P Pangaea 50 Domination.", drawn["note"])
        self.assertIn("6P Continents Online Diplo + Religion off (the Diplomatic and the Religious victory both off) and 2P Pangaea "
                      "Domination (duels for Domination and Score alone, one classic Firaxis AI against our seat) have no self-play "
                      "setup of their own: our seat is read there at its 6P Continents Online Diplo off and 2P Pangaea Religion off "
                      "figures.", drawn["note"])
        self.assertIn("A CIVVIS AI in Civilization VI (HolyRoller, MoonshotMaven, JackOfAllTrades): the same games, those its victory "
                      "lane played, each against the classic Firaxis AI at the level’s figure in that column, five of it at six "
                      "players and one in a duel.", drawn["note"])
        self.assertFalse(drawn["wide"])
        # Any head sorts the table: Science puts those rated there first, and
        # the rest in the Diplo off ranking.
        self.dev.evaluate("document.querySelector('.elo-table [data-sort=\"self:continents6_science\"]').click(), true")
        again = self.dev.evaluate(self.READ)
        self.assertEqual(again["pressed"], ["self:continents6_science"])
        self.assertEqual([row[1] for row in again["rows"]],
                         ["JackOfAllTrades", "HolyRoller", "Lv 8 Deity", "dev", "Lv 5 King", "Lv 4 Prince", "MoonshotMaven", "Lv 7 Immortal",
                          "Lv 6 Emperor", "Lv 10", "Lv 9", "Mods"])
        self.assertEqual(again["rows"][0][10], "1400")
        # Civilization VI's Diplo on ranks the strategies among the levels
        # and the person by what each did there.
        self.dev.evaluate("document.querySelector('.elo-table [data-sort=\"control:continents6\"]').click(), true")
        again = self.dev.evaluate(self.READ)
        self.assertEqual(again["pressed"], ["control:continents6"])
        self.assertEqual([row[1] for row in again["rows"]],
                         ["HolyRoller", "Lv 8 Deity", "MoonshotMaven", "dev", "Lv 5 King", "JackOfAllTrades", "Lv 4 Prince", "Lv 7 Immortal",
                          "Lv 6 Emperor", "Lv 10", "Lv 9", "Mods"])
        self.assertEqual([row[4] for row in again["rows"]][:5], ["1500", "1402", "1250", "1210", "978"])
        self.assertEqual(again["rows"][0][8], "1920")
        # The duels' column ranks the players by what each did in a duel:
        # the level, the strategy that played them, then the rest.
        self.dev.evaluate("document.querySelector('.elo-table [data-sort=\"control:pangaea2_domination\"]').click(), true")
        again = self.dev.evaluate(self.READ)
        self.assertEqual(again["pressed"], ["control:pangaea2_domination"])
        self.assertEqual([(row[1], row[6]) for row in again["rows"]][:3],
                         [("Lv 8 Deity", "1800"), ("JackOfAllTrades", "1300"), ("Lv 5 King", "1050")])
        self.assertEqual(self.dev.console, [])

    FAIR_READ = """(() => { const block = document.querySelector('.fair-elo');
      return {hidden: block.hidden, title: block.querySelector('[data-fair-title]').textContent,
        scale: block.querySelector('[data-fair-scale]').textContent, sub: block.querySelector('[data-fair-sub]').textContent,
        checks: [...block.querySelectorAll('[data-fair-check]')].map(c => [c.dataset.fairCheck, c.checked]),
        cheat: !block.querySelector('thead [data-fair-cheat]').hidden,
        sorted: [...block.querySelectorAll('thead [aria-sort]')].map(h => h.dataset.fairCol),
        empty: !block.querySelector('[data-fair-empty]').hidden,
        rows: [...block.querySelectorAll('tbody tr')].map(row => [row.className, ...[...row.cells].filter(cell => !cell.hidden).map(
          cell => [...cell.childNodes].map(node => node.textContent).join(' ').trim())]),
        titles: [...block.querySelectorAll('tbody tr')].map(row => [...row.cells].map(cell => cell.title)),
        wide: document.documentElement.scrollWidth > innerWidth}; })()"""

    def test_home_s_scoreboard_stands_over_the_one_table_non_cheating_until_cheating_is_checked(self):
        # Operator 2026-12-08: "we should have a noncheating elo section on
        # home as teh default and user can check cheating to include the
        # cheating as well (they can uncheck noncheating if they want).. lv
        # 4 prince is 1000 for all elo scales. 4 cols: 6P continenst (all
        # (often diplo), no diplo (often religion), no diplo or religion
        # (often science or culture)), and 2P domination or score only".
        home = PAGES["home"]
        section = cut(home, '<section class="res-block home-elo" id="elo"', "</section>")
        self.assertLess(section.index('<div class="fair-elo" hidden>'), section.index(MARKUP))
        self.assertEqual(re.findall(r'data-fair-col="(\w+)"', section), list(elo_page.SCOREBOARD))
        self.assertEqual(re.findall(r"<button type=\"button\"><b>([^<]+)</b><small>([^<]+)</small>", section),
                         [("6P Continents", "All victories · often Diplomatic"), ("6P · No Diplo", "often Religious"),
                          ("6P · No Diplo or Religion", "often Science or Culture"), ("2P Duel", "Domination or Score only")])
        # Non-cheating is the check the page opens with; Cheating is not, nor
        # is the third (operator 2026-12-09: "on our home/ elo chart, we
        # should have an option to check "include centaur games"").
        self.assertEqual(re.findall(r'<label(?: title="[^"]*")?><input type="checkbox" data-fair-check="(\w+)"( checked)?> ([\w -]+)</label>', section),
                         [("fair", " checked", "Non-cheating"), ("cheat", "", "Cheating"), ("centaur", "", "Include centaur games")])
        script = cut(home, "  // The scoreboard (`.fair-elo`, Home's own)", "  })();")
        self.assertNotIn("innerHTML", script)
        self.assertLess(home.index(SCRIPT), home.index(script))
        # Home's own: the other two pages have none of it.
        for name in ("tournaments", "elo"):
            self.assertNotIn("fair-elo", PAGES[name], name)
        # In a browser, from the record the one table is drawn from. As it
        # opens: the players given no bonus alone, ranked by the first
        # column, each with its figure in all four; the strategies not rated
        # yet, Dev and the listed mods at Prince keep their rows; no Cheat Lv
        # column, since every row's is 0; no centaur until its check is.
        self.drawn("home")
        read = self.dev.evaluate(self.FAIR_READ)
        dash = self.DASH
        self.assertEqual((read["hidden"], read["title"], read["scale"]), (False, "Non-cheating scoreboard", "Scale of Cheating 0"))
        self.assertEqual((read["checks"], read["cheat"], read["sorted"], read["empty"]),
                         ([["fair", True], ["cheat", False], ["centaur", False]], False, ["continents6"], False))
        self.assertEqual(read["rows"], [
            ["is-agent", "1", "MoonshotMaven Science", "1590 ±160", "1540 ±150", dash, dash],
            ["is-agent", "2", "HolyRoller Religion", "1570 ±170", "1710 ±175", dash, dash],
            ["is-level", "3", "Firaxis AI Lv 4 Prince", "1000 base", "1000 base", dash, "1000 base"],
            ["is-person", "", "Dev", dash, "1330 ±280", dash, dash],
            ["is-agent", "", "SiegeTheDay Domination", dash, dash, dash, "1290 ±175"],
            ["is-mod", "", "RHAI v3.2.8 Lv 4 Prince", dash, "1080 ±240", dash, dash],
            ["is-agent", "", "JackOfAllTrades Balanced", dash, dash, dash, dash],
            ["is-mod", "", "Real Strategy v2.3.1 Lv 4 Prince", dash, dash, dash, dash]])
        self.assertIn("CIVVIS AI strategy · Scale of Cheating 0: plays with no bonus", read["titles"][0][1])
        self.assertEqual(read["titles"][0][3], "MoonshotMaven · 6P Continents, every victory on: 1590 ±160 (95% interval 1430–1750); "
                                               "won 20 of 60 official games in the last 30 days")
        self.assertEqual(read["titles"][2][4], "Firaxis AI, Lv 4 Prince · 6P Continents, Diplomatic victory off: the baseline, held at 1000. "
                                               "Our seats won 10 of 10 official games against it in the last 30 days")
        self.assertIn("no official game leads to Lv 4 Prince yet", read["titles"][0][5])
        self.assertIn("From official games in Civilization VI against the Firaxis AI alone, single player and hot seat (270 in the "
                      "last 30 days), no self-play. Lv 4 Prince is 1000 on every scale", read["sub"])
        self.assertFalse(read["wide"])
        # Include centaur games checked: the centaur joins, named for Dev,
        # the Online turn of the handover and HolyRoller, and nobody else's
        # figure moves (they were placed as a person is).
        self.dev.evaluate("document.querySelector('[data-fair-check=centaur]').click()")
        centaurs = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((centaurs["title"], centaurs["scale"], centaurs["checks"]),
                         ("Non-cheating scoreboard", "Scale of Cheating 0 · centaur games included",
                          [["fair", True], ["cheat", False], ["centaur", True]]))
        self.assertEqual(centaurs["rows"], [*read["rows"][:3], ["is-centaur", "", "dev-54-holyroller Religion", dash, "1650+ ±290", dash, dash],
                                            *read["rows"][3:]])
        self.assertIn("Centaur: a person opens, a CIVVIS AI strategy closes the game out", centaurs["titles"][3][1])
        self.assertIn("Dev to turn 54 (counted at Online speed), then HolyRoller", centaurs["titles"][3][1])
        self.assertIn("never beaten there, so at least this", centaurs["titles"][3][4])
        # The centaurs alone, with the scale's two unchecked.
        self.dev.evaluate("document.querySelector('[data-fair-check=fair]').click()")
        alone = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual(([row[0] for row in alone["rows"]], alone["scale"], alone["empty"]),
                         (["is-centaur"], "centaur games included", False))
        self.dev.evaluate("""document.querySelector('[data-fair-check=fair]').click();
          document.querySelector('[data-fair-check=centaur]').click()""")
        # Cheating checked as well: every player ranked together, with the
        # Cheat Lv column. The levels over Prince, the strategy given AI
        # bonuses, and the mods at the levels over Prince join.
        self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
        both = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((both["title"], both["scale"], both["cheat"]), ("Scoreboard", "non-cheating and cheating", True))
        self.assertEqual([row[:5] for row in both["rows"]][:5], [
            ["is-agent", "1", "MoonshotMaven Science", "0", "1590 ±160"], ["is-agent", "2", "HolyRoller Religion", "0", "1570 ±170"],
            ["is-level", "3", "Firaxis AI Lv 8 Deity", "4", "1470 ±165"], ["is-level", "4", "Firaxis AI Lv 4 Prince", "0", "1000 base"],
            ["is-agent", "", "HolyRoller Religion", "2", dash]])
        self.assertEqual(len(both["rows"]), 8 + 4 + 1 + 4 + 4)
        self.assertIn("Scale of Cheating 2: plays with 2 steps of the AI bonuses Civilization VI hands its own AI over Prince",
                      both["titles"][4][1])
        # Non-cheating unchecked: the cheating alone, ranked by the column
        # pressed (the second: the bonused strategy first there).
        self.dev.evaluate("""document.querySelector('[data-fair-check=fair]').click();
          document.querySelector('[data-fair-col=continents6_no_diplo] button').click()""")
        cheats = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((cheats["title"], cheats["scale"], cheats["sorted"]),
                         ("Cheating scoreboard", "Scale of Cheating 1 and up", ["continents6_no_diplo"]))
        self.assertEqual([row[:4] for row in cheats["rows"]][:4], [
            ["is-agent", "1", "HolyRoller Religion", "2"], ["is-level", "2", "Firaxis AI Lv 8 Deity", "4"],
            ["is-mod", "3", "Real Strategy v2.3.1 Lv 8 Deity", "4"], ["is-level", "4", "Firaxis AI Lv 5 King", "1"]])
        self.assertTrue(all(int(row[3]) > 0 for row in cheats["rows"]))
        # Neither checked: no player is listed, and the page says how to list some.
        self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
        none = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((none["rows"], none["empty"], none["title"]), ([], True, "Scoreboard"))
        self.assertNotIn("self-play figure", json.dumps(read, ensure_ascii=False))
        self.assertEqual(self.dev.console, [])

    def test_home_s_scoreboard_keeps_the_players_names_while_its_columns_scroll_on_a_narrow_screen(self):
        self.drawn("home", width=500)
        read = self.dev.evaluate("""(() => { const block = document.querySelector('.fair-elo');
          const scroll = block.querySelector('.fair-elo-scroll'); scroll.scrollLeft = 400;
          const name = block.querySelector('tbody td.is-ident').getBoundingClientRect(), box = scroll.getBoundingClientRect();
          return {wide: document.documentElement.scrollWidth > innerWidth, scrolls: scroll.scrollWidth > scroll.clientWidth,
            moved: scroll.scrollLeft > 0, name: Math.round(name.left - box.left)}; })()""")
        self.assertEqual(read, {"wide": False, "scrolls": True, "moved": True, "name": 0})
        self.assertEqual(self.dev.console, [])

    def test_each_figure_stands_in_a_box_of_its_own(self):
        # Operator 2026-11-29: "box in the number. like the other boxes, more
        # readable". Every figure column's cell holds one box, a tile apart
        # from its neighbours and from the rows over and under it, as the
        # benchmark's win rates are; a figure's tile is filled, a cell with no
        # figure an empty outline; its margin of error inside it.
        self.drawn("elo")
        boxes = self.dev.evaluate("""[...document.querySelectorAll('.elo-table tbody tr')].map(row =>
          [...row.querySelectorAll('td[data-elo-side]')].map(cell => {
            const box = cell.querySelectorAll('.elo-box'), r = cell.getBoundingClientRect();
            const b = box.length ? box[0].getBoundingClientRect() : r, style = box.length ? getComputedStyle(box[0]) : null;
            return {count: box.length, value: cell.classList.contains('is-value'), inset: [b.left - r.left, r.right - b.right, b.top - r.top, r.bottom - b.bottom],
              fill: style && style.backgroundColor, edge: style && style.boxShadow, round: style && style.borderTopLeftRadius,
              margin: !!cell.querySelector('.elo-box small'), small: cell.querySelectorAll('small').length};
          }))""")
        cells = [cell for row in boxes for cell in row]
        self.assertEqual(len(cells), 12 * 17)
        for cell in cells:
            self.assertEqual(cell["count"], 1, cell)
            self.assertTrue(all(side >= 2 for side in cell["inset"]), cell)
            self.assertEqual(cell["round"], "4px", cell)
            self.assertEqual(cell["small"], int(cell["margin"]), cell)
            if cell["value"]:
                self.assertNotIn(cell["fill"], ("rgba(0, 0, 0, 0)", "transparent"), cell)
            else:
                self.assertEqual(cell["fill"], "rgba(0, 0, 0, 0)", cell)
                self.assertIn("inset", cell["edge"], cell)
        self.assertTrue(any(cell["margin"] for cell in cells))
        self.assertEqual(self.dev.console, [])

    def test_pointing_at_a_row_lights_it_from_end_to_end(self):
        self.drawn("elo")
        at = self.dev.evaluate("""(() => { const cell = document.querySelectorAll('.elo-table tbody tr')[1].children[1];
          cell.scrollIntoView({block: 'center'});
          const r = cell.getBoundingClientRect(); return [Math.round(r.left + r.width / 2), Math.round(r.top + r.height / 2)]; })()""")
        self.dev.call("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": at[0], "y": at[1]})
        lit = None
        deadline = time.time() + 5
        while time.time() < deadline:
            lit = self.dev.evaluate("""[...document.querySelectorAll('.elo-table tbody tr')].map(row =>
              [...row.children].filter(cell => !cell.classList.contains('is-sorted')).every(cell => getComputedStyle(cell).boxShadow !== 'none'))""")
            if lit[1]:
                break
            time.sleep(0.1)
        self.assertEqual(lit, [False, True] + [False] * 10)
        self.assertEqual(self.dev.console, [])

    def test_tournaments_draws_the_same_table_as_elo_rankings(self):
        # Home ranks by the verification games alone (below); the other two
        # draw the whole table, the same.
        elo = self.drawn("elo")
        drawn = self.drawn("tournaments")
        self.assertEqual((drawn["rows"], drawn["heads"], drawn["pressed"], drawn["tables"], drawn["note"]),
                         (elo["rows"], elo["heads"], elo["pressed"], 1, elo["note"]))
        self.assertEqual(drawn["over"]["control"], drawn["under"]["control"])
        self.assertIn("Dev", drawn["legend"])
        self.assertEqual(self.dev.console, [])

    def test_with_no_run_ledger_the_levels_keep_their_rows_and_their_stand_ins(self):
        # A clone that never fetched the ledger rates no level and no
        # strategy from the benchmark and no person: the agents are ranked, a
        # level with a stand-in is ranked by it where it has one, and every
        # level keeps its row and its place on the scale.
        drawn = self.drawn("elo", "bare")
        self.assertFalse(drawn["hidden"])
        dash = self.DASH
        self.assertEqual([row[:3] for row in drawn["rows"]], [
            ["1", "HolyRoller", "0"], ["2", "JackOfAllTrades", "0"], ["3", "Lv 4 Prince", "0"], ["4", "Lv 8 Deity", "4"],
            ["", "Lv 7 Immortal", "3"], ["", "Lv 6 Emperor", "2"], ["", "Lv 5 King", "1"],
            ["", "Lv 10", "6"], ["", "Lv 9", "5"], ["", "Mods", dash]])
        self.assertTrue(all(row[3:7] == [dash] * 4 for row in drawn["rows"]))
        self.assertEqual(drawn["rows"][3][7:], [dash] * 9 + ["1940", "1955", dash, dash])
        self.assertNotIn("A CIVVIS AI in Civilization VI", drawn["note"])
        self.assertEqual(self.dev.console, [])

    def test_on_a_phone_the_columns_scroll_under_the_players_names(self):
        # The table is wider than a phone: it scrolls sideways inside its
        # card, the page itself does not, and the player's name stays at the
        # card's edge, opaque, with a line down its side while anything is
        # under it.
        self.drawn("elo", width=390)
        moved = self.dev.evaluate("""new Promise(done => {
          const table = document.querySelector('.elo-table'), pane = table.querySelector('.elo-scroll');
          // Under the page's head, a phone's height and more.
          table.querySelector('tbody tr').scrollIntoView({block: 'center'});
          const name = () => table.querySelector('tbody tr').children[1], last = () => table.querySelector('tbody tr').lastElementChild;
          const left = node => Math.round(node.getBoundingClientRect().left), right = node => Math.round(node.getBoundingClientRect().right);
          const edge = () => getComputedStyle(name(), '::after').opacity;
          const span = pane.scrollWidth - pane.clientWidth;
          const before = {span, name: left(name()), pane: left(pane), scrolled: pane.classList.contains('is-scrolled'), edge: edge()};
          pane.scrollLeft = span;
          setTimeout(() => {
            const head = table.querySelector('thead th.is-ident');
            const after = {at: pane.scrollLeft, name: left(name()), head: left(head), lastRight: right(last()), paneRight: right(pane),
              scrolled: pane.classList.contains('is-scrolled'), edge: edge(),
              ink: getComputedStyle(name()).backgroundColor, under: getComputedStyle(name()).backgroundImage,
              covered: document.elementFromPoint(left(name()) + 12, name().getBoundingClientRect().top + 6) === name()};
            pane.scrollLeft = 0;
            setTimeout(() => done({before, after, back: {at: pane.scrollLeft, scrolled: pane.classList.contains('is-scrolled')},
              wide: document.documentElement.scrollWidth > innerWidth}), 300);
          }, 300);
        })""")
        before, after = moved["before"], moved["after"]
        self.assertGreater(before["span"], 0, moved)
        self.assertEqual((before["scrolled"], before["edge"]), (False, "0"), moved)
        # Scrolled to its end: the last column is at the card's edge and the
        # name has not moved from the other.
        self.assertEqual(after["at"], before["span"], moved)
        self.assertLessEqual(abs(after["lastRight"] - after["paneRight"]), 1, moved)
        self.assertEqual((after["name"], after["head"]), (before["pane"], before["pane"]), moved)
        self.assertEqual((after["scrolled"], after["edge"], after["covered"]), (True, "1", True), moved)
        self.assertNotIn(after["ink"], ("rgba(0, 0, 0, 0)", "transparent"), moved)
        self.assertIn("linear-gradient", after["under"], moved)
        self.assertEqual(moved["back"], {"at": 0, "scrolled": False}, moved)
        self.assertFalse(moved["wide"], moved)
        self.assertEqual(self.dev.console, [])


if __name__ == "__main__":
    unittest.main()
