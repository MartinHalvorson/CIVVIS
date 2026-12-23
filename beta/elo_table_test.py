#!/usr/bin/env python3
"""ELO Rankings' one table, and the scoreboard Home and Tournaments share.

Operator, 2026-11-28: "merge the home elo ranking and the elo chart together
into the same elo ranking table and replace both copies with this new merged
results. fill out as completely as possible". And later that day, of the two
tables side by side it was first drawn as: "fix the elo rankings table. (it
appears at least twice). it should be all one table. have civ 6 computer
control be just over the 2 columns it represents, not the first col with the
player strategies. we should also have data on the player strategies playing
firaxis civ 6. please fill that out too".

The table is a block of three parts, its rules, its markup and its script. It
stands on ELO Rankings alone: Home carried it too until 2026-12-10 ("drop the
second elo table from home/"), and Tournaments until 2026-12-13, when the
operator asked for Home's table there ("change the elo table in tournaments
to be a copy of the elo table on home/"). Home's table, its scoreboard, is a
block of the same three parts that Home and Tournaments carry byte for byte.
This holds the scoreboard's two copies to one another, each block to where its
page keeps it, the scale of cheating to the engine's own ladder, and, in a
browser, the table as it is drawn from a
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
#: And the scoreboard's, Home's table, which Tournaments carries a copy of.
FAIR_PARTS = {
    "rules": ("  /* fair-elo: begin", "  /* fair-elo: end */\n"),
    "markup": ("      <!-- fair-elo: begin", "      <!-- fair-elo: end -->\n"),
    "script": ("  <script>\n  // fair-elo: begin", "  // fair-elo: end\n  </script>\n"),
}


def part(page: str, name: str, parts: dict = PARTS) -> str:
    begin, end = parts[name]
    at = page.index(begin)
    return page[at:page.index(end, at) + len(end)]


def cut(page: str, start: str, end: str) -> str:
    at = page.index(start)
    return page[at:page.index(end, at) + len(end)]


#: The page that carries the one table, and the two that carry the scoreboard.
COPIES = ("elo",)
BOARDS = ("home", "tournaments")
RULES = part(PAGES["elo"], "rules")
MARKUP = part(PAGES["elo"], "markup")
SCRIPT = part(PAGES["elo"], "script")
FAIR_RULES = part(PAGES["home"], "rules", FAIR_PARTS)
FAIR_MARKUP = part(PAGES["home"], "markup", FAIR_PARTS)
FAIR_SCRIPT = part(PAGES["home"], "script", FAIR_PARTS)


#: The roster's strategies, as `home_rankings.roster` names them: a row each on Home's scoreboard.
ROSTER = {"jack": {"name": "JackOfAllTrades", "tilt": "Balanced"}, "siege": {"name": "SiegeTheDay", "tilt": "Domination"},
          "moonshot": {"name": "MoonshotMaven", "tilt": "Science"}, "holy": {"name": "HolyRoller", "tilt": "Religion"}}


def rated(elo: float, margin: float, games: int, wins: int, **more) -> dict:
    return {"elo": elo, "margin": margin, "games": games, "wins": wins, "bound": "", **more}


def floors() -> dict:
    """The record after 2026-12-23's fits: Prince won no table with the
    Diplomatic victory off, so every agent's rating there is "at least"."""
    record = elo_record()
    for row in record["setups"]["continents6_no_diplo"]["strategies"]["rows"]:
        row["bound"] = "lower"
    for row in record["scoreboard"]["rows"]:
        for figure in [row["self"][key] for key in ("continents6_no_diplo", "continents6_no_diplo_religion") if (row.get("self") or {}).get(key)]:
            if row["kind"] == "agent":
                figure["bound"] = "lower"
    return record


def elo_record(ledger: bool = True, no_diplo: bool = True, dev_first: bool = False) -> dict:
    """ELO Rankings' record (`beta/elo_page.py`) as the table reads it.

    The four-player fits the ratings began with, the record itself (every
    victory on) and `off`, each with the simulator's stand-ins at Deity and
    Prince; the two six-player fits, each with its Prince anchor; and two
    more setups, the agents alone. With the run ledger, each six-player fit
    has the Firaxis levels from the benchmark (Prince with no figure), the
    strategies whose lanes played those games (HolyRoller both ways, and with
    the Diplomatic victory on MoonshotMaven, which no fit here rates) and a
    person from their hot seat games; without it, none of them. Without
    `no_diplo`, Home's scoreboard has no figure yet in 6P Continents with the
    Diplomatic victory off, in either play."""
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
        "continents6_no_diplo": six(holy=1837, jack=1351, deity=1830, king=1064, dev=2000 if dev_first else 1100, seats=[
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
            # HolyRoller leads by 170, and 150 would do; with the Diplomatic
            # victory on MoonshotMaven leads by 20, of the 180 it takes.
            "lead": {"id": "holy", "gaps": {"moonshot": 150}},
            "levels": [{"level": 8, "name": "Deity", **rated(1720, 170, 90, 12)}, {"level": 5, "name": "King", **rated(1150, 190, 20, 14)}, prince],
            "agents": [{"id": "holy", "name": "HolyRoller", "tilt": "Religion", **rated(1710, 175, 70, 20), "levels": [[8, 50, 8], [5, 10, 7], [4, 10, 10]]},
                       {"id": "moonshot", "name": "MoonshotMaven", "tilt": "Science", **rated(1540, 150, 50, 11), "levels": [[8, 40, 4], [5, 10, 7]]}],
            # The players beyond the benchmark's own, on Home's scoreboard
            # alone: a strategy given two steps of the AI bonuses, the AI on
            # a mod at Prince and at Deity, Dev, and a centaur: Dev to turn
            # 54, HolyRoller closing the game out.
            "boosted": [{"id": "holy", "name": "HolyRoller", "tilt": "Religion", "cheat": 2, **rated(1900, 260, 6, 5), "levels": [[8, 6, 5]]}],
            "mods": [{"id": "real-strategy", "name": "Real Strategy v2.3.1", "level": 8, **rated(1460, 300, 8, 1)},
                     {"id": "real-strategy", "name": "Real Strategy v2.3.1", "level": 4, **rated(1080, 240, 9, 6)},
                     *([{"id": "ai-plus", "name": "AI+ (2019-03-15)", "level": 4, **rated(950, 240, 9, 4)}] if dev_first else [])],
            "people": [{"name": "dev", **rated(1950 if dev_first else 1330, 280, 4, 2), "levels": [[8, 4, 2]]}],
            "centaurs": [{"person": "dev", "turn": 54, "id": "holy", "name": "HolyRoller", "tilt": "Religion",
                          **rated(1750 if dev_first else 1650, 290, 3, 2, bound="lower"), "levels": [[8, 3, 2]]}]},
        "continents6": {"days": 30, "games": 100, "rated": 100, "rivals": 5, "to": "2026-11-27T10:00:00Z", "baseline": 4,
            "lead": {"id": "moonshot", "gaps": {"holy": 180}},
            "levels": [{"level": 8, "name": "Deity", **rated(1470, 165, 90, 25)}, prince],
            "agents": [{"id": "moonshot", "name": "MoonshotMaven", "tilt": "Science", **rated(1590, 160, 260, 20), "levels": [[8, 250, 15], [4, 10, 5]]},
                       {"id": "holy", "name": "HolyRoller", "tilt": "Religion", **rated(1570, 170, 40, 15), "levels": [[8, 40, 10]]}],
            **({"people": [{"name": "dev", **rated(1400, 280, 4, 2), "levels": [[8, 4, 2]]}]} if dev_first else {})},
        "continents6_no_diplo_religion": {"days": 30, "games": 22, "rated": 0, "rivals": 5, "to": "2026-11-27T09:00:00Z", "baseline": 4,
                                          "levels": [], "agents": []},
        "pangaea2_domination": {"days": 30, "games": 50, "rated": 50, "rivals": 1, "to": "2026-11-27T11:00:00Z", "baseline": 4,
            "levels": [{"level": 8, "name": "Deity", **rated(1780, 205, 40, 2)}, prince],
            "agents": [{"id": "siege", "name": "SiegeTheDay", "tilt": "Domination", **rated(1290, 175, 50, 12), "levels": [[8, 40, 2], [4, 10, 10]]}]},
    } if ledger else None
    # Home's scoreboard, every player a row, from that reading and the
    # self-play fits beside it (`elo_page.scoreboard`).
    record["scoreboard"] = elo_page.scoreboard(record["verified"], ROSTER, record["setups"])
    if not no_diplo:
        for row in record["scoreboard"]["rows"]:
            for play in ("elo", "self"):
                (row.get(play) or {}).pop("continents6_no_diplo", None)
    # The roster's strategies no table lists, the simulator's own
    # (`elo_page.TESTABLE`). The record without the ledger stands for one
    # written before they were named.
    if ledger:
        record["unlisted"] = ["ForwardSettle", "ByTheBook", "OldGuard", "TrainingWheels"]
    return record


def four_strategies() -> dict:
    """`elo_record`, with all four strategies rated in three columns: one
    clearly behind the leader, all three, and none."""
    record = elo_record()
    board = record["scoreboard"]
    figures = {"continents6": [1600, 1590, 1580, 1570], "continents6_no_diplo": [1700, 1690, 1680, 1400], "pangaea2_domination": [1900, 1500, 1490, 1480]}
    for column in board["columns"]:
        if column["key"] in figures:
            column["lead"] = {"id": "jack", "gaps": dict.fromkeys(("siege", "holy", "moonshot"), 200)}
    for row in board["rows"]:
        if row["kind"] == "agent" and not row["cheat"]:
            for key, elos in figures.items():
                row["elo"][key] = rated(elos[("jack", "siege", "holy", "moonshot").index(row["id"])], 300, 20, 8)
    return record


class Copies(unittest.TestCase):
    def test_elo_rankings_alone_carries_the_one_table(self):
        for name in COPIES:
            page = PAGES[name]
            for piece, (begin, end) in PARTS.items():
                self.assertEqual(page.count(begin), 1, (name, piece))
        # Home no longer carries it (operator 2026-12-10: "drop the second
        # elo table from home/"), nor its Home-only mode; nor Tournaments,
        # which took a copy of Home's table (2026-12-13: "change the elo
        # table in tournaments to be a copy of the elo table on home/").
        for name in BOARDS:
            for begin, _ in PARTS.values():
                self.assertNotIn(begin.strip(), PAGES[name], name)
        for gone in ("elo-table: begin", 'class="elo-table"', " .elo-table", "(`.elo-table`"):
            self.assertNotIn(gone, PAGES["tournaments"], gone)
        for name, page in PAGES.items():
            self.assertNotIn("elo-verified", page, name)
            self.assertEqual(page.count('class="elo-table"'), int(name in COPIES), name)
            # Each has the one slot its script reads, and publishing fills it.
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
        for name in COPIES:
            self.assertEqual(part(PAGES[name], "markup").count("<table "), 1, name)
            self.assertEqual(part(PAGES[name], "markup").count('<div class="elo-scroll">'), 1, name)

    def test_home_and_tournaments_carry_the_scoreboard_byte_for_byte(self):
        # Operator 2026-12-13: "change the elo table in tournaments to be a
        # copy of the elo table on home/". A copy stays one: the three parts
        # of the block are the same bytes on both pages, so a change to
        # Home's table is a change to Tournaments'.
        for name in BOARDS:
            page = PAGES[name]
            for piece, (begin, end) in FAIR_PARTS.items():
                self.assertEqual((page.count(begin), page.count(end)), (1, 1), (name, piece))
                self.assertEqual(part(page, piece, FAIR_PARTS), part(PAGES["home"], piece, FAIR_PARTS), (name, piece))
            self.assertEqual(page.count('<div class="fair-elo" hidden>'), 1, name)
            self.assertEqual(part(page, "markup", FAIR_PARTS).count("<table "), 1, name)
            self.assertEqual(page.count("<table class=\"fair-elo-table\">"), 1, name)
        # ELO Rankings keeps its own table and has none of the scoreboard.
        self.assertNotIn("fair-elo", PAGES["elo"])
        # Every rule of the block is under a `.fair-elo` name, so it is the
        # same table whatever page it stands on: it leans on no rule of
        # Home's, and no page's own rules are needed to draw it.
        style = re.sub(r"/\*.*?\*/", "", FAIR_RULES, flags=re.S)
        style = re.sub(r"@(media|container)[^{]*\{", "", style)
        selectors = [chunk.rsplit("{", 1)[0].strip() for chunk in style.split("}") if "{" in chunk]
        self.assertGreater(len(selectors), 40)
        for selector in selectors:
            for one in selector.split(","):
                self.assertTrue(one.strip().startswith(".fair-elo"), one)
        # Its card is no wider than the block, on either page: Home's card
        # has that from the page's own `.res-section`, Tournaments has no
        # such rule, and without it the table pushed the card out of its
        # column there.
        self.assertIn(".fair-elo-card { display: flex; flex-direction: column; gap: 6px; min-width: 0; padding: 6px 8px 8px; }", FAIR_RULES)
        # The script names no page: it reads the section it stands in for
        # its title, which names the table.
        self.assertIn('const title = section.querySelector("[data-fair-title]");', FAIR_SCRIPT)
        self.assertIn('block.querySelector("table").setAttribute("aria-labelledby", title.id);', FAIR_SCRIPT)
        for own in ("home-elo-title", "tour-elo-title", "res-side", "rank-title"):
            self.assertNotIn(own, FAIR_SCRIPT + FAIR_RULES, own)
        self.assertNotIn("innerHTML", FAIR_SCRIPT)

    def test_each_page_keeps_it_where_it_stood(self):
        # Home: over the benchmark (2026-11-27: "put the elo chart at the
        # top of home/ too, above the benchmarks"), with its head and the way
        # to the ratings over time. It was the page's first part until
        # 2026-12-11, when the week's two counts of games were put over it
        # ("top of home add: CIVVIS->Firaxis Civ 6 Testing games and the
        # count (for the week) ...").
        home = PAGES["home"]
        main = cut(home, '<main class="shell">', "</main>")
        self.assertEqual(re.findall(r"<section [^>]*\bid=\"([\w-]+)\"", main), ["elo", "games", "watch"])
        section = cut(home, '<section class="res-block home-elo" id="elo" aria-labelledby="home-elo-title" hidden>', "</section>")
        # Its title (operator 2026-12-10: "change elo rankings to ELO
        # Leaderboard: Civ 6 no-cheat AI (and swaps to ...Civ 6 AI)").
        self.assertIn('<h2 class="res-side-title" id="home-elo-title" data-fair-title>ELO Leaderboard: Civ 6 no-cheat AI</h2>', section)
        self.assertIn('<p class="home-bench-more"><a href="../charts/elo-rankings/">Elo over time</a></p>', section)
        self.assertNotIn(MARKUP, section)
        self.assertIn(FAIR_MARKUP, section)
        self.assertEqual(section.count("<table "), 1)
        # Tournaments: the first thing in the left column, the same
        # scoreboard under a head of its own: the title its script writes,
        # who is listed, and the way to ELO Rankings.
        tournaments = PAGES["tournaments"]
        left = cut(tournaments, '<div class="tour-main">', '<div class="tour-side">')
        self.assertEqual(re.findall(r'<section [^>]*id="([a-z-]+)"', left)[0], "tour-elo")
        section = cut(tournaments, '<section class="tour-section" id="tour-elo" hidden', "</section>")
        self.assertIn('<h2 class="rank-title" id="tour-elo-title" data-fair-title>ELO Leaderboard: Civ 6 no-cheat AI</h2>', section)
        self.assertIn('<p class="fair-elo-scale" data-fair-scale>Firaxis play · Scale of Cheating: no stars</p>', section)
        self.assertIn('<a href="../elo-rankings/" title="ELO Rankings: the ratings now and over time">Elo over time</a>', section)
        self.assertIn(FAIR_MARKUP, section)
        self.assertNotIn(MARKUP, section)
        self.assertEqual((section.count("<table "), section.count("data-fair-title"), section.count("data-fair-scale")), (1, 1, 1))
        # ELO Rankings: the player strategies at the top, then the graph.
        elo = PAGES["elo"]
        record = elo[elo.index('<div class="elo-record" id="elo-record" hidden>'):]
        self.assertEqual(re.findall(r'<section [^>]*id="([a-z-]+)"', record), ["rank-strategies", "elo-over-time"])
        section = cut(elo, '<section class="res-section" id="rank-strategies" data-elo-card hidden', "</section>")
        self.assertIn(MARKUP, section)
        # The script stands after the slot it reads, on every page: on Home
        # the scoreboard's, after the benchmark's (`home_rankings_test.py`
        # reads the page's first `el` and `day` as Win Analytics').
        for name in COPIES:
            self.assertLess(PAGES[name].index('id="elo-data"'), PAGES[name].index(SCRIPT), name)
        for name in BOARDS:
            self.assertLess(PAGES[name].index('id="elo-data"'), PAGES[name].index(FAIR_SCRIPT), name)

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
        # Each kind its colour (operator 2026-12-14: CIVVIS AI light blue,
        # original Firaxis AI pale gold, Dev accent blue), with a key.
        for kind, ink in (("agent", "#74cbff 28%"), ("level", "#f0be40 24%"), ("person", "var(--accent) 16%")):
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
        self.assertIn('const SIDES = ["control", "self"];', SCRIPT)
        self.assertIn('const sideHead = { control: "Civilization VI · computer control", self: "CIVVIS self-play" };', SCRIPT)
        # Home's mode, the verification games alone, left with Home's copy.
        for gone in ("VERIFIED", "proven", "verification games"):
            self.assertNotIn(gone, SCRIPT)
        # A margin of error over 200 is white, as its figure is: the
        # uncertain figures are the ones marked (operator 2026-12-10: "we
        # should highlight elo margins of error over 200 games in white
        # too"; and 2026-12-13, of the margins on many games that were white
        # until then: "right now we highlight the +- score uncertainty when
        # under the limit, we should highlight the over").
        self.assertIn(".elo-table td.is-value small.is-unsure { color: #fff; }", RULES)
        self.assertIn("const UNSURE = 200;", SCRIPT)
        self.assertIn("const unsure = (x) => Number(x.margin) > UNSURE;", SCRIPT)
        self.assertIn('box.append(el("small", unsure(x) ? "is-unsure" : "", pm(x.margin)))', SCRIPT)
        for gone in ("is-firm", "FIRM", "x.games) >"):
            self.assertNotIn(gone, RULES + SCRIPT)
        self.assertIn("name.colSpan = columns.length;", SCRIPT)
        self.assertNotIn("columns.length +", SCRIPT)

    def test_bounds_use_left_side_inequalities_on_every_elo_surface(self):
        # Operator 2026-12-14: use ≤ and ≥ to the left of the number instead
        # of mixing ≤ with a trailing +.
        for name, text in PAGES.items():
            with self.subTest(page=name):
                self.assertNotIn('bound === "lower" ? "+"', text)
        self.assertIn('(r.bound === "upper" ? "≤" : r.bound === "lower" ? "≥" : "") + Math.round(r.elo)', SCRIPT)
        self.assertIn('(r.bound === "upper" ? "\\u2264" : r.bound === "lower" ? "\\u2265" : "") + Math.round(r.elo)', PAGES["elo"])
        self.assertIn('el("b", "", elo(p))', PAGES["elo"])
        self.assertIn('p ? elo(p) : ""', PAGES["elo"])
        for name in ("home", "tournaments"):
            self.assertIn('(x.bound === "upper" ? "≤" : x.bound === "lower" ? "≥" : "") + Math.round(x.elo)', PAGES[name])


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
        self.assertIn('none at Prince, " + stars(4) + " at Deity. " + stars(5) + " and " + stars(6) + " are Lv 9 and Lv 10, '
                      'one and two steps past Deity.', SCRIPT)
        ladder = json.loads((ROOT / "data" / "difficulties.json").read_text(encoding="utf-8"))
        past = json.loads((ROOT / "data" / "cheat_scale.json").read_text(encoding="utf-8"))
        fair, step, deity = ladder["prince"], ladder["king"], ladder["deity"]
        self.assertEqual(sorted(past), ["lv10", "lv9"])
        for level, _ in beyond:
            rung, scale = past["lv" + level], int(level) - self.FAIR
            self.assertEqual(rung["name"], "Lv " + level)
            self.assertEqual(rung["order"] - fair["order"], scale)
            self.assertNotIn("ai_era_boosts", rung, "Gathering Storm gives none")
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
            self.assertNotIn("ai_era_boosts", rung, name)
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
        stars: rows.map(row => row.children[2].getAttribute('aria-label')),
        starts: rows.map(row => getComputedStyle(row.children[2]).textAlign),
        heads: heads.map(row => [...row.children].map(cell => [cell.textContent.trim(), cell.colSpan, cell.rowSpan])),
        over: {control: span(part(0)), self: span(part(1)), player: span(over('Player')),
          cheating: span(over('Scale of Cheating'))},
        under: {control: under('control'), self: under('self'), player: rows.length ? span(rows[0].children[1]) : null,
          cheating: rows.length ? span(rows[0].children[2]) : null},
        sub: table.querySelector('.elo-sub').textContent, label: table.querySelector('table').getAttribute('aria-label'),
        legend: [...table.querySelectorAll('.elo-kind')].filter(chip => !chip.hidden).map(chip => chip.textContent),
        pressed: [...table.querySelectorAll('.rank-sort')].filter(b => b.getAttribute('aria-pressed') === 'true').map(b => b.dataset.sort),
        note: [...table.querySelectorAll('[data-elo-note] dt')].map(dt => dt.textContent + ': ' + dt.nextElementSibling.textContent).join(' '),
        terms: [...table.querySelectorAll('[data-elo-note] dt')].map(dt => dt.textContent),
        wide: document.documentElement.scrollWidth > innerWidth}; })()"""

    DASH = "–"
    # What the Scale of Cheating says of a player given no bonus.
    NONE = "(none)"

    @classmethod
    def setUpClass(cls):
        cls.stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-elo-table-"))
        cls.profile = fresh_profile("civvis-elo-table-profile-")
        cls.chrome = None
        cls.pages = {}
        for name, page in PAGES.items():
            for kind, record in (("full", elo_record()), ("bare", elo_record(ledger=False)),
                                 ("early", elo_record(no_diplo=False)), ("dev_first", elo_record(dev_first=True)),
                                 ("floors", floors())):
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

    def test_home_with_no_record_of_the_games_shows_no_ranking(self):
        # A clone that never fetched the ledger has no verification games:
        # Home shows no ELO Leaderboard at all, rather than self-play alone.
        self.opened("home", "bare")
        shown = self.dev.evaluate("""({section: document.getElementById('elo').hidden, fair: document.querySelector('.fair-elo').hidden,
          rows: document.querySelectorAll('.fair-elo tbody tr').length, tables: document.querySelectorAll('.elo-table').length})""")
        self.assertEqual(shown, {"section": True, "fair": True, "rows": 0, "tables": 0})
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
        none = self.NONE
        self.assertEqual([row[:7] for row in drawn["rows"]], [
            ["1", "HolyRoller", none, "1700", "1500", dash, dash],
            ["2", "Lv 8 Deity", "★★★★", "1830", "1402", "≥2050", "1800"],
            ["3", "JackOfAllTrades", none, dash, dash, dash, "1300"],
            ["4", "dev", none, "1100", "1210", dash, dash],
            ["5", "Lv 5 King", "★", "1064", "978", dash, "1050"],
            ["6", "Lv 4 Prince", none, dash, dash, dash, dash],
            ["7", "MoonshotMaven", none, dash, "1250", dash, dash],
            ["", "Lv 7 Immortal", "★★★", dash, dash, dash, dash],
            ["", "Lv 6 Emperor", "★★", dash, dash, dash, dash],
            ["", "Lv 10", "★★★★★★", dash, dash, dash, dash],
            ["", "Lv 9", "★★★★★", dash, dash, dash, dash],
            ["", "Mods", dash, dash, dash, dash, dash],
        ])
        # The scale is in stars, a star a step (operator 2026-12-10: "lets
        # use stars to denote cheat level"): none is no star, and the mods,
        # whose place is not known, keep their dash. Each cell says its
        # number to a reader who is read the page, and the stars start at
        # the column's left edge, so their lengths compare.
        self.assertEqual(drawn["stars"], ["0", "4", "0", "0", "1", "0", "0", "3", "2", "6", "5", None])
        self.assertEqual(set(drawn["starts"]), {"left"})
        # Gold, silver and bronze medals mark ranks 1, 2, 3; rank 4+ stays plain text.
        medals = self.dev.evaluate("""[...document.querySelectorAll('.elo-table tbody tr')].map(row => {
          const m = row.children[0].querySelector('.elo-medal');
          return m ? [m.className, m.textContent, row.children[0].title] : null;
        })""")
        self.assertEqual(medals[:4], [
            ["elo-medal is-gold", "1", "Gold medal"],
            ["elo-medal is-silver", "2", "Silver medal"],
            ["elo-medal is-bronze", "3", "Bronze medal"],
            None,
        ])
        # A player given no bonus says "(none)" there, fainter than the
        # stars and than its own name (operator 2026-12-13: "add a somewhat
        # faint (none) to the scale of cheating col for strategies that
        # don't cheat"): the strategies, the person and Prince.
        faint = self.dev.evaluate("""[...document.querySelectorAll('.elo-table tbody tr')].map(row => { const cell = row.children[2];
          const alpha = ink => { const said = ink.match(/[\\d.]+/g).map(Number); return said.length > 3 ? said[3] : 1; };
          return [row.children[1].firstChild.textContent, cell.classList.contains('is-fair'), alpha(getComputedStyle(cell).color),
            alpha(getComputedStyle(row.children[1]).color)]; })""")
        self.assertEqual([name for name, off, _, _ in faint if off], ["HolyRoller", "JackOfAllTrades", "dev", "Lv 4 Prince", "MoonshotMaven"])
        for name, off, ink, named in faint:
            self.assertEqual((off, named), (drawn["rows"][[row[1] for row in drawn["rows"]].index(name)][2] == none, 1), name)
            if off:
                self.assertTrue(0.4 < ink < 1, (name, ink))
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
        self.assertEqual(said[11], "Mods of Civilization VI’s AI: rated on Home and Tournaments")
        self.assertEqual(drawn["cells"][11][2][:39], "AI mods rated on Home and Tournaments:\n")
        self.assertIn("RHAI v3.2.8", drawn["cells"][11][2])
        self.assertIn("RHAI v5.222 Beta", drawn["cells"][11][2])
        self.assertIn("Scale of cheating 4:", drawn["cells"][1][2])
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
        self.assertEqual(drawn["terms"], [
            "CIVVIS self-play", "One victory alone", "A level in self-play", "Firaxis AI in Civilization VI", "CIVVIS AI in Civilization VI",
            "No self-play of its own", "People", "Strategies listed", "Scale of Cheating", "±"])
        self.assertIn("CIVVIS self-play: Simulator games of 250 turns at Online speed: 6P Continents 480 Diplo off, 480 Diplo on and 120 Science; "
                      "4P Pangaea 9,000 Diplo off and 9,000 Diplo on; 2P Pangaea 120 Religion on. "
                      "Not yet rated: 6P Continents Diplo + Religion off, Culture, Religion, Diplomacy, Domination and Score; "
                      "2P Pangaea Religion off.", drawn["note"])
        self.assertIn("Benchmark games of the last 7 days through Nov 27, each in the column of its own category: "
                      "6P Continents 40 Diplo off, 40 Diplo on and 22 Diplo + Religion off; 2P Pangaea 50 Domination.", drawn["note"])
        self.assertIn("6P Continents Diplo + Religion off (the Diplomatic and the Religious victory both off) is read at our seat’s "
                      "6P Continents Diplo off figure. 2P Pangaea Domination (duels for Domination and Score alone, one classic "
                      "Firaxis AI against our seat) is read at our seat’s 2P Pangaea Religion off figure.", drawn["note"])
        self.assertIn("The same games, each strategy’s own: one seat against five Firaxis AI, or one in a duel.", drawn["note"])
        self.assertIn("The CIVVIS AI and people play with none.", drawn["note"])
        # Which strategies are listed, and who is left out (operator
        # 2026-12-12: "remove the civvis ai strats we cannot properly test
        # for. we should only have testable strategies in the elo rankings"),
        # under "How it is counted": the line over the table is at the most
        # words a page keeps in the open (`page_words_test.py`).
        self.assertIn("Strategies listed: Those a seat in Civilization VI can play, so the Firaxis AI can test them. "
                      "Left out: ForwardSettle, ByTheBook, OldGuard and TrainingWheels, in the simulator alone.", drawn["note"])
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
      const rows = [...block.querySelectorAll('tbody tr')];
      return {hidden: block.hidden || block.closest('section').hidden, title: document.querySelector('[data-fair-title]').textContent,
        scale: document.querySelector('[data-fair-scale]').textContent, sub: block.querySelector('[data-fair-sub]').textContent,
        key: [...block.querySelectorAll('[data-fair-key] li')].map(item => item.textContent),
        play: [...block.querySelectorAll('[data-fair-play]')].filter(b => b.getAttribute('aria-pressed') === 'true').map(b => b.dataset.fairPlay),
        checks: [...block.querySelectorAll('[data-fair-check]')].map(c => [c.dataset.fairCheck, c.checked]),
        cheat: !block.querySelector('thead [data-fair-cheat]').hidden,
        stars: rows.map(row => row.querySelector('td.is-cheat').getAttribute('aria-label')),
        heads: [...block.querySelectorAll('thead tr:last-child th')].map(th => (th.querySelector('b') || th).textContent.trim()),
        headTitles: [...block.querySelectorAll('thead [data-fair-col] button')].map(b => b.title),
        sorted: [...block.querySelectorAll('thead [aria-sort]')].map(h => h.dataset.fairCol),
        empty: !block.querySelector('[data-fair-empty]').hidden,
        rows: rows.map(row => [row.className, ...[...row.cells].filter(cell => !cell.hidden).map(
          cell => [...cell.childNodes].map(node => node.textContent).join(' ').trim())]),
        wide: rows.map(row => [...row.cells].map(cell => !!cell.querySelector('small.is-unsure'))),
        inks: [...new Set([...block.querySelectorAll('tbody td.is-value small')].map(s => (s.classList.contains('is-unsure') ? 'unsure ' : 'grey ')
          + getComputedStyle(s).color))].sort(),
        none: [...new Set(rows.map(row => row.querySelector('td.is-cheat')).filter(cell => cell.classList.contains('is-fair'))
          .map(cell => cell.textContent + ' ' + getComputedStyle(cell).color))],
        titles: rows.map(row => [...row.cells].map(cell => cell.title)),
        named: block.querySelector('table').getAttribute('aria-labelledby'),
        tables: document.querySelectorAll('.elo-table').length,
        page_wide: document.documentElement.scrollWidth > innerWidth}; })()"""

    def scored(self, kind: str = "full", width: int = 1280, page: str = "home") -> dict:
        """Home (or Tournaments), opened until its scoreboard has drawn, as `FAIR_READ` reads it."""
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        address = self.pages[page, kind]
        self.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
        ready = "document.readyState === 'complete' && location.href === %s && !!document.querySelector('.fair-elo tbody tr')" % json.dumps(address)
        for attempt in range(1, 5):
            self.dev.call("Page.navigate", {"url": address})
            deadline = time.time() + 15
            while time.time() < deadline:
                try:
                    if self.dev.evaluate(ready):
                        return self.dev.evaluate(self.FAIR_READ)
                except Exception:  # noqa: BLE001 - the page may be between two documents
                    pass
                time.sleep(0.1)
            print(f"attempt {attempt}: {page} had not drawn its scoreboard after 15s; opening it again.")
        self.fail(f"{page} never drew its scoreboard ({self.dev.console[-5:]})")

    def test_the_scoreboard_says_which_strategies_are_too_close_to_call(self):
        for page in BOARDS:
            path = self.stage / f"{page}-four.html"
            path.write_text(elo_page.fill(PAGES[page], four_strategies()), encoding="utf-8")
            self.pages[page, "four"] = path.as_uri()
            self.scored("four", 1280, page)
            for column, says in (
                    ("continents6_no_diplo", "With Diplomatic off, JackOfAllTrades is clearly ahead of MoonshotMaven; SiegeTheDay and HolyRoller are too close to call."),
                    ("continents6", "With every victory on, JackOfAllTrades leads the CIVVIS strategies, but all three others are too close to call."),
                    ("pangaea2_domination", "In the 2P duel, JackOfAllTrades is clearly ahead of every other CIVVIS strategy.")):
                self.dev.evaluate("document.querySelector('[data-fair-col=%s] button').click()" % column)
                self.assertEqual(self.dev.evaluate("document.querySelector('[data-fair-sub] b').textContent"), says, page)

    def test_home_s_scoreboard_is_its_one_table_non_cheating_until_cheating_is_checked(self):
        # Operator 2026-12-08: "we should have a noncheating elo section on
        # home as teh default and user can check cheating to include the
        # cheating as well (they can uncheck noncheating if they want).. lv
        # 4 prince is 1000 for all elo scales. 4 cols: 6P continenst (all
        # (often diplo), no diplo (often religion), no diplo or religion
        # (often science or culture)), and 2P domination or score only";
        # and 2026-12-10: "drop the second elo table from home/", "add scale
        # of cheating to the tpo elo chart too. col before the maps",
        # "change elo rankings to ELO Leaderboard: Civ 6 no-cheat AI (and
        # swaps to ...Civ 6 AI)".
        home = PAGES["home"]
        section = cut(home, '<section class="res-block home-elo" id="elo"', "</section>")
        self.assertEqual(re.findall(r'data-fair-col="(\w+)"', section), list(elo_page.SCOREBOARD))
        self.assertEqual([(re.sub(r"<[^>]+>", "", name), when) for name, when in
                          re.findall(r"<button type=\"button\"><b[^>]*>(.*?)</b><small>([^<]+)</small>", section)],
                         [("6P Continents", "All victories · often Diplomatic"), ("6P Continents · No Diplo", "often Religious"),
                          ("6P Continents · No Diplo or Religion", "often Science or Culture"),
                          ("2P Pangaea Duel", "Domination or Score only")])
        # Non-cheating is the check the page opens with; Cheating is not, nor
        # is the third (operator 2026-12-09: "on our home/ elo chart, we
        # should have an option to check "include centaur games"").
        self.assertEqual(re.findall(r'<label(?: title="[^"]*")?><input type="checkbox" data-fair-check="(\w+)"( checked)?> ([\w -]+)</label>', section),
                         [("fair", " checked", "Non-cheating"), ("cheat", "", "Cheating"), ("centaur", "", "Include centaur games")])
        # The switch, Firaxis play pressed as the page opens.
        self.assertEqual(re.findall(r'<button type="button" data-fair-play="(\w+)" aria-pressed="(\w+)"[^>]*>([^<]+)</button>', section),
                         [("firaxis", "true", "Firaxis play"), ("self", "false", "CIVVIS self-play")])
        self.assertNotIn("innerHTML", FAIR_SCRIPT)
        # ELO Rankings has none of it; Tournaments carries a copy
        # (`test_home_and_tournaments_carry_the_scoreboard_byte_for_byte`).
        for name in COPIES:
            self.assertNotIn("fair-elo", PAGES[name], name)
        # In a browser, from the record ELO Rankings draws. As it opens: the
        # players given no bonus alone, ranked by 6P Continents with the
        # Diplomatic victory off (operator 2026-12-13: "lets make 6p
        # continents no diplo the default col to sort the elo table by"),
        # each with its place on the Scale of Cheating in the column before
        # the kinds of game and its figure in all four; the strategies not
        # rated yet, Dev and the listed mods at Prince keep their rows; no
        # centaur until its check is; and no second table.
        read = self.scored()
        dash, none = self.DASH, self.NONE
        self.assertEqual((read["hidden"], read["title"], read["scale"], read["play"]),
                         (False, "ELO Leaderboard: Civ 6 no-cheat AI", "Firaxis play · Scale of Cheating: no stars", ["firaxis"]))
        self.assertEqual((read["checks"], read["cheat"], read["sorted"], read["empty"], read["tables"]),
                         ([["fair", True], ["cheat", False], ["centaur", False]], True, ["continents6_no_diplo"], False, 0))
        # Each column says its game in full (operator 2026-12-10: "should
        # say 6P continents ... for middle 2 cols and 2P Pangaea Duel on the
        # right col").
        self.assertEqual(read["heads"], ["#", "Player", "Scale of Cheating", "6P Continents", "6P Continents · No Diplo",
                                         "6P Continents · No Diplo or Religion", "2P Pangaea Duel"])
        self.assertEqual(read["rows"], [
            ["is-agent", "1", "HolyRoller Religion", none, "1570 ±170", "1710 ±175", dash, dash],
            ["is-agent", "2", "MoonshotMaven Science", none, "1590 ±160", "1540 ±150", dash, dash],
            ["is-person", "3", "Dev", none, dash, "1330 ±280", dash, dash],
            ["is-mod", "4", "Real Strategy v2.3.1 Lv 4 Prince", none, dash, "1080 ±240", dash, dash],
            ["is-level", "5", "Firaxis AI Lv 4 Prince", none, "1000 base", "1000 base", dash, "1000 base"],
            ["is-agent", "", "SiegeTheDay Domination", none, dash, dash, dash, "1290 ±175"],
            ["is-agent", "", "JackOfAllTrades Balanced", none, dash, dash, dash, dash]])
        # A margin over 200 is white: the uncertain figures are the ones
        # marked (operator 2026-12-10: "we should highlight elo margins of
        # error over 200 games in white too"; 2026-12-13: "right now we
        # highlight the +- score uncertainty when under the limit, we should
        # highlight the over"). Dev's ±280 and the mod's ±240 are;
        # MoonshotMaven's ±160 on 260 games, white until then, and the rest
        # at 200 or under stay grey.
        self.assertEqual([[at for at, wide in enumerate(row) if wide] for row in read["wide"]], [[], [], [4], [4], [], [], []])
        self.assertEqual([ink.split(" ")[0] for ink in read["inks"]], ["grey", "unsure"])
        self.assertIn("unsure rgb(255, 255, 255)", read["inks"])
        self.assertIn("CIVVIS AI strategy · Scale of Cheating 0: plays with no bonus", read["titles"][0][1])
        self.assertIn("Scale of Cheating 0 (none)", read["titles"][3][2])
        self.assertIn("Real Strategy v2.3.1 makes no AI-only rules changes", read["titles"][3][2])
        # No star is no bonus: the cell says "(none)", a little faint
        # (operator 2026-12-13: "add a somewhat faint (none) to the scale of
        # cheating col for strategies that don't cheat"), and says so in a
        # number to a reader who is read the page.
        self.assertEqual(read["stars"], ["0"] * 7)
        # Gold, silver and bronze medals mark ranks 1, 2, 3 on the scoreboard,
        # and CIVVIS AI rows carry a light blue tint and luminous light blue name.
        medals = self.dev.evaluate("""[...document.querySelectorAll('.fair-elo tbody tr')].map(row => {
          const m = row.cells[0].querySelector('.fair-elo-medal');
          return m ? [m.className, m.textContent, row.cells[0].title] : null;
        })""")
        self.assertEqual(medals[:4], [
            ["fair-elo-medal is-gold", "1", "Gold medal"],
            ["fair-elo-medal is-silver", "2", "Silver medal"],
            ["fair-elo-medal is-bronze", "3", "Bronze medal"],
            None,
        ])
        agent_style = self.dev.evaluate("""(() => {
          const row = document.querySelector('.fair-elo tbody tr.is-agent');
          return [getComputedStyle(row.cells[3]).backgroundColor, getComputedStyle(row.cells[1]).color];
        })()""")
        self.assertEqual(agent_style[1], "rgb(191, 233, 255)")
        self.assertNotIn(agent_style[0], ("rgba(0, 0, 0, 0)", "transparent"))
        self.assertEqual(len(read["none"]), 1)
        said, ink = read["none"][0].split(" ", 1)
        self.assertEqual(said, none)
        alpha = [float(part) for part in re.findall(r"[\d.]+", ink)]
        self.assertTrue(len(alpha) == 4 and 0.4 < alpha[3] < 1, ink)
        self.assertEqual(read["titles"][1][3], "MoonshotMaven · 6P Continents, every victory on: 1590 ±160 (95% interval 1430–1750); "
                                               "won 20 of 260 official games in the last 30 days")
        self.assertEqual(read["titles"][4][4], "Firaxis AI, Lv 4 Prince · 6P Continents, Diplomatic victory off: the baseline, held at 1000. "
                                               "Our seats won 10 of 10 official games against it in the last 30 days")
        self.assertIn('? "placed from " + count(x.wins) + " of " + count(x.games) + " official games in other setups against these rivals"', FAIR_SCRIPT)
        self.assertIn("no official game leads to Lv 4 Prince yet", read["titles"][0][5])
        self.assertEqual(read["headTitles"][0], "6P Continents, every victory on: 100 official games in the last 30 days. Rank by this column")
        # The mods' games are among them, and it says so.
        self.assertEqual(read["sub"], "With Diplomatic off, HolyRoller is clearly ahead of MoonshotMaven. "
                                      "Lv 4 Prince is 1000 in every column. Rated from 270 games in Civilization VI over the last 30 days, "
                                      "against the Firaxis AI and AI mods.")
        # Before it, which strategy leads the column it is ranked by, and
        # whether the games can tell: the medals cannot say, nor can the ±,
        # which is measured from Prince.
        lead = "(() => { const b = document.querySelector('[data-fair-sub] b'); return b && b.textContent; })()"
        self.assertEqual(self.dev.evaluate(lead), "With Diplomatic off, HolyRoller is clearly ahead of MoonshotMaven.")
        self.assertTrue(read["titles"][1][4].endswith("\n170 behind HolyRoller: over the 150 that luck could make"), read["titles"][1][4])
        self.assertNotIn("behind", read["titles"][0][4])
        for column, says in (("continents6", "With every victory on, MoonshotMaven leads the CIVVIS strategies, but HolyRoller is too close to call."),
                             ("pangaea2_domination", None), ("continents6_no_diplo", "With Diplomatic off, HolyRoller is clearly ahead of MoonshotMaven.")):
            self.dev.evaluate("document.querySelector('[data-fair-col=%s] button').click()" % column)
            self.assertEqual(self.dev.evaluate(lead), says, column)
        # Not of self-play, whose error is its own, nor with no strategy listed.
        for off, on in (("[data-fair-play=self]", "[data-fair-play=firaxis]"), ("[data-fair-check=fair]", "[data-fair-check=fair]")):
            self.dev.evaluate("document.querySelector('%s').click()" % off)
            self.assertIsNone(self.dev.evaluate(lead), off)
            self.dev.evaluate("document.querySelector('%s').click()" % on)
        self.assertEqual(self.dev.evaluate(self.FAIR_READ), read)
        # Under the table, the marks that are on it and no other: no figure
        # is a bound yet, and no player listed has a star.
        margin, unrated = "± 95% margin of error, white over 200", "– not rated there"
        self.assertEqual(read["key"], [margin, unrated])
        self.assertFalse(read["page_wide"])
        # Include centaur games checked: the centaur joins, named for Dev,
        # the Online turn of the handover and HolyRoller, and nobody else's
        # figure moves (they were placed as a person is).
        self.dev.evaluate("document.querySelector('[data-fair-check=centaur]').click()")
        centaurs = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((centaurs["title"], centaurs["scale"], centaurs["checks"]),
                         ("ELO Leaderboard: Civ 6 no-cheat AI", "Firaxis play · Scale of Cheating: no stars · centaur games included",
                          [["fair", True], ["cheat", False], ["centaur", True]]))
        # It stands second in the column the page ranks by, under
        # HolyRoller's 1710, and the players under it are a place down.
        self.assertEqual(centaurs["rows"], [read["rows"][0], ["is-centaur", "2", "dev-54-holyroller Religion", none, dash, "≥1650 ±290", dash, dash],
                                            *[[row[0], str(int(row[1]) + 1) if row[1] else "", *row[2:]] for row in read["rows"][1:]]])
        self.assertIn("Centaur: a person opens, a CIVVIS AI strategy closes the game out", centaurs["titles"][1][1])
        self.assertIn("Dev to turn 54 (counted at Online speed), then HolyRoller", centaurs["titles"][1][1])
        self.assertIn("never beaten there, so at least this", centaurs["titles"][1][4])
        self.assertEqual(centaurs["key"], [margin, "≥ unbeaten there, so at least this", unrated])
        # Its margin, ±290, is over 200 as well: white.
        self.assertEqual([at for at, wide in enumerate(centaurs["wide"][1]) if wide], [4])
        # The centaurs alone, with the scale's two unchecked.
        self.dev.evaluate("document.querySelector('[data-fair-check=fair]').click()")
        alone = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual(([row[0] for row in alone["rows"]], alone["scale"], alone["empty"]),
                         (["is-centaur"], "Firaxis play · centaur games included", False))
        self.dev.evaluate("""document.querySelector('[data-fair-check=fair]').click();
          document.querySelector('[data-fair-check=centaur]').click()""")
        # Cheating checked as well: every player ranked together, the title
        # the Civ 6 AI's. The levels over Prince, the strategy given AI
        # bonuses, and the mods at the levels over Prince join.
        self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
        both = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((both["title"], both["scale"], both["cheat"]),
                         ("ELO Leaderboard: Civ 6 AI", "Firaxis play · non-cheating and cheating", True))
        self.assertEqual([row[:5] for row in both["rows"]][:5], [
            ["is-agent", "1", "HolyRoller Religion", "★★", dash], ["is-level", "2", "Firaxis AI Lv 8 Deity", "★★★★", "1470 ±165"],
            ["is-agent", "3", "HolyRoller Religion", none, "1570 ±170"], ["is-agent", "4", "MoonshotMaven Science", none, "1590 ±160"],
            ["is-mod", "5", "Real Strategy v2.3.1 Lv 8 Deity", "★★★★", dash]])
        # A star a step (operator 2026-12-10: "lets use stars to denote
        # cheat level"), the cell saying its number as well; no step is
        # "(none)".
        self.assertEqual(both["stars"][:5], ["2", "4", "0", "0", "4"])
        self.assertEqual([row[3] for row in both["rows"]], ["★" * int(said) or none for said in both["stars"]])
        self.assertEqual(both["key"][-1], "★ one step of AI bonuses; the Firaxis AI has ★★★★ at Deity")
        self.assertEqual(len(both["rows"]), 7 + 4 + 1 + 5 + 5 + 4)
        self.assertIn("Scale of Cheating 2: plays with 2 steps of the AI bonuses Civilization VI hands its own AI over Prince",
                      both["titles"][0][1])
        # Both RHAI versions sit under Cheating at every level (RHAI v3.2.8:
        # 1–5 stars; RHAI v5.222 Beta: 2–6 stars), and hovering the cheat stars
        # cell explains every mod's audited rules changes.
        rhai3 = [(row[2], row[3], title[2]) for row, title in zip(both["rows"], both["titles"])
                 if row[2].startswith("RHAI v3.2.8")]
        self.assertEqual([(name, st) for name, st, _ in rhai3], [
            ("RHAI v3.2.8 Lv 4 Prince", "★"),
            ("RHAI v3.2.8 Lv 5 King", "★★"),
            ("RHAI v3.2.8 Lv 6 Emperor", "★★★"),
            ("RHAI v3.2.8 Lv 7 Immortal", "★★★★"),
            ("RHAI v3.2.8 Lv 8 Deity", "★★★★★"),
        ])
        self.assertIn("RHAI v3.2.8 AI-only rules changes", rhai3[0][2])
        self.assertIn("free AA Guns per Spaceport", rhai3[0][2])
        rhai5 = [(row[2], row[3], title[2]) for row, title in zip(both["rows"], both["titles"])
                 if row[2].startswith("RHAI v5.222 Beta")]
        self.assertEqual([(name, st) for name, st, _ in rhai5], [
            ("RHAI v5.222 Beta Lv 4 Prince", "★★"),
            ("RHAI v5.222 Beta Lv 5 King", "★★★"),
            ("RHAI v5.222 Beta Lv 6 Emperor", "★★★★"),
            ("RHAI v5.222 Beta Lv 7 Immortal", "★★★★★"),
            ("RHAI v5.222 Beta Lv 8 Deity", "★★★★★★"),
        ])
        self.assertIn("Prince (0) + 2 mod steps", rhai5[0][2])
        self.assertIn("Siege Move-and-Shoot", rhai5[0][2])
        self.assertIn("Deity (4)", rhai5[4][2])
        self.assertIn("RHAI v5.222 Beta Immortal cheats", rhai5[4][2])
        rs_deity = next(title[2] for row, title in zip(both["rows"], both["titles"])
                        if row[2] == "Real Strategy v2.3.1 Lv 8 Deity")
        self.assertIn("Real Strategy v2.3.1 adds no extra AI-only rules changes", rs_deity)
        # Non-cheating unchecked: the cheating alone, still ranked by the
        # column the page opened on (the bonused strategy first there).
        self.dev.evaluate("document.querySelector('[data-fair-check=fair]').click()")
        cheats = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((cheats["title"], cheats["scale"], cheats["sorted"]),
                         ("ELO Leaderboard: Civ 6 AI", "Firaxis play · Scale of Cheating: ★ and up", ["continents6_no_diplo"]))
        self.assertEqual([row[:4] for row in cheats["rows"]][:4], [
            ["is-agent", "1", "HolyRoller Religion", "★★"], ["is-level", "2", "Firaxis AI Lv 8 Deity", "★★★★"],
            ["is-mod", "3", "Real Strategy v2.3.1 Lv 8 Deity", "★★★★"], ["is-level", "4", "Firaxis AI Lv 5 King", "★"]])
        self.assertTrue(all(row[3] and set(row[3]) == {"★"} for row in cheats["rows"]))
        self.assertTrue(all(int(said) > 0 for said in cheats["stars"]))
        self.assertEqual(cheats["none"], [])
        # Another column's name ranks the table by it.
        self.dev.evaluate("document.querySelector('[data-fair-col=continents6] button').click()")
        pressed = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((pressed["sorted"], pressed["rows"][0][:5]), (["continents6"], ["is-level", "1", "Firaxis AI Lv 8 Deity", "★★★★", "1470 ±165"]))
        # Neither checked: no player is listed, and the page says how to list some.
        self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
        none = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((none["rows"], none["empty"], none["title"]), ([], True, "ELO Leaderboard: Civ 6 no-cheat AI"))
        self.assertNotIn("self-play figure", json.dumps(read, ensure_ascii=False))
        self.assertEqual(self.dev.console, [])

    def test_a_self_play_floor_is_not_said_to_be_unbeaten(self):
        # Until 2026-12-23 Home said of HolyRoller "won 200 of 386 self-play
        # tables; never beaten there, so at least this": it was a floor
        # because Lv 4 Prince had won no table, not for losing none.
        for page in ("home", "tournaments"):
            firaxis = self.scored("floors", page=page)
            self.assertFalse([mark for mark in firaxis["key"] if "Prince won no table" in mark], page)
            self.dev.evaluate("document.querySelector('[data-fair-play=self]').click()")
            read = self.dev.evaluate(self.FAIR_READ)
            self.assertEqual(read["rows"][0], ["is-agent", "1", "HolyRoller Religion", self.NONE, "1920 ±30", "≥1837 ±30", "≥1837 ±30", self.DASH])
            self.assertEqual(read["titles"][0][4], "HolyRoller · 6P Continents, Diplomatic victory off, CIVVIS self-play: ≥1837; won 250 of 400 "
                                                   "self-play tables; Lv 4 Prince won none there, so at least this")
            self.assertEqual(read["key"], ["± 95% margin of error, white over 200", "≥ Lv 4 Prince won no table there, so at least this",
                                           "– not rated there"])
            self.assertNotIn("beaten there", json.dumps(read["titles"], ensure_ascii=False))
        # ELO Rankings' table said the same figure had a 95% interval, and
        # nowhere what its mark was.
        table = self.drawn("elo", "floors")
        cells = [title for row in table["cells"] for title in row if title.startswith("CIVVIS self-play, 6P Continents Online, Diplo off: won")]
        self.assertEqual(cells[0], "CIVVIS self-play, 6P Continents Online, Diplo off: won 250 of 400 rated tables; Lv 4 Prince won none, so at least this")
        self.assertFalse([title for title in cells if "interval" in title])
        self.assertEqual(table["terms"][-1], "≥ in self-play")
        self.assertNotIn("≥ in self-play", self.drawn("elo")["terms"])

    def test_home_s_switch_swaps_the_same_table_to_civvis_self_play(self):
        # Operator 2026-12-10: "we should expand the first table with an
        # firaxis play or civvis self-play. defaults to firaxis but same
        # table with values for both that swap with the switch". The same
        # rows and columns, each figure the self-play fit's: the column's
        # own setup, or the nearest one played where it has none (Diplo +
        # Religion off reads Diplo off's here; the duel has none, so dashes);
        # a level by its stand-in, Prince's the anchor; and the people and
        # mods, who play no self-play, keep their rows with dashes.
        firaxis = self.scored()
        self.dev.evaluate("document.querySelector('[data-fair-play=self]').click()")
        read = self.dev.evaluate(self.FAIR_READ)
        dash, none = self.DASH, self.NONE
        self.assertEqual((read["title"], read["scale"], read["play"], read["sorted"], read["heads"]),
                         ("ELO Leaderboard: Civ 6 no-cheat AI", "CIVVIS self-play · Scale of Cheating: no stars", ["self"], ["continents6_no_diplo"],
                          firaxis["heads"]))
        self.assertEqual(read["rows"], [
            ["is-agent", "1", "HolyRoller Religion", none, "1920 ±30", "1837 ±30", "1837 ±30", dash],
            ["is-agent", "2", "JackOfAllTrades Balanced", none, "1412 ±29", "1351 ±29", "1351 ±29", dash],
            ["is-level", "3", "Firaxis AI Lv 4 Prince", none, "1000 base", "1000 base", "1000 base", dash],
            ["is-agent", "", "MoonshotMaven Science", none, dash, dash, dash, dash],
            ["is-agent", "", "SiegeTheDay Domination", none, dash, dash, dash, dash],
            ["is-person", "", "Dev", none, dash, dash, dash, dash],
            ["is-mod", "", "Real Strategy v2.3.1 Lv 4 Prince", none, dash, dash, dash, dash]])
        # The same rows as Firaxis play, in its own order.
        self.assertEqual(sorted(row[2] for row in read["rows"]), sorted(row[2] for row in firaxis["rows"]))
        # Every self-play margin is ±30 or under, on 400 tables: none is
        # over 200, so none is white.
        self.assertEqual([[at for at, wide in enumerate(row) if wide] for row in read["wide"]], [[]] * 7)
        self.assertEqual(read["titles"][0][3], "HolyRoller · 6P Continents, every victory on, CIVVIS self-play: 1920 ±30 "
                                               "(95% interval 1890–1950); won 250 of 400 self-play tables")
        self.assertEqual(read["titles"][0][5], "HolyRoller · 6P Continents, Diplomatic and Religious victories off, CIVVIS self-play: 1837 "
                                               "±30 (95% interval 1807–1867); won 250 of 400 self-play tables (read at the 6P Continents, "
                                               "Diplomatic victory off self-play fit, the nearest one played)")
        self.assertEqual(read["titles"][2][3], "Firaxis AI, Lv 4 Prince · 6P Continents, every victory on, CIVVIS self-play: the simulator’s "
                                               "stand-in for it, our agent with Prince’s handicap, held at 1000: the baseline every other "
                                               "figure is measured from")
        self.assertEqual(read["titles"][5][4], "Dev · 6P Continents, Diplomatic victory off, CIVVIS self-play: plays no CIVVIS self-play")
        self.assertEqual(read["titles"][3][3], "MoonshotMaven · 6P Continents, every victory on, CIVVIS self-play: not rated there yet")
        self.assertEqual(read["headTitles"], [
            "6P Continents, every victory on: CIVVIS self-play, 480 simulator tables of 6 players. Rank by this column",
            "6P Continents, Diplomatic victory off: CIVVIS self-play, 480 simulator tables of 6 players. Rank by this column",
            "6P Continents, Diplomatic and Religious victories off: CIVVIS self-play, 480 simulator tables of 6 players, read at the "
            "6P Continents, Diplomatic victory off fit, the nearest one played. Rank by this column",
            "2P Pangaea duel, Domination or Score only: no CIVVIS self-play fit yet"])
        self.assertEqual(read["sub"], "Lv 4 Prince is 1000 in every column. Rated from 960 CIVVIS self-play tables in the simulator, where our "
                                      "agent with a level’s handicap stands in for the Firaxis AI. Only the strategies Civilization VI can test "
                                      "are listed. 6P Continents · No Diplo or Religion is read from the nearest kind played: 6P Continents, "
                                      "Diplomatic victory off.")
        self.assertEqual(read["key"], ["± 95% margin of error, white over 200", "– not rated there"])
        # The checks keep working in self-play: Cheating lists the levels
        # over Prince, none with a stand-in at these setups, and the title
        # swaps.
        self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
        cheating = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((cheating["title"], cheating["scale"]), ("ELO Leaderboard: Civ 6 AI", "CIVVIS self-play · non-cheating and cheating"))
        self.assertEqual(len(cheating["rows"]), 7 + 4 + 1 + 5 + 5 + 4)
        self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
        # A column with nothing rated in the play switched to gives the
        # ranking to the one the page opens on: the duel is Firaxis play's alone.
        self.dev.evaluate("""document.querySelector('[data-fair-play=firaxis]').click();
          document.querySelector('[data-fair-col=pangaea2_domination] button').click();
          document.querySelector('[data-fair-play=self]').click()""")
        moved = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((moved["play"], moved["sorted"], moved["rows"]), (["self"], ["continents6_no_diplo"], read["rows"]))
        # And back: Firaxis play as the page opened, still by that column.
        self.dev.evaluate("document.querySelector('[data-fair-play=firaxis]').click()")
        back = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual({key: back[key] for key in ("title", "scale", "play", "sorted", "rows", "sub", "headTitles")},
                         {key: firaxis[key] for key in ("title", "scale", "play", "sorted", "rows", "sub", "headTitles")})
        self.assertFalse(read["page_wide"])
        self.assertEqual(self.dev.console, [])

    def test_home_opens_on_the_first_column_with_a_figure_where_diplo_off_has_none(self):
        # The page opens ranked by 6P Continents with the Diplomatic victory
        # off; a record with no figure there yet, in either play, opens on
        # the first column that has one, and so does the switch.
        read = self.scored("early")
        self.assertEqual((read["play"], read["sorted"], read["rows"][0][:5]),
                         (["firaxis"], ["continents6"], ["is-agent", "1", "MoonshotMaven Science", self.NONE, "1590 ±160"]))
        self.assertTrue(all(row[5] == self.DASH for row in read["rows"]))
        self.dev.evaluate("""document.querySelector('[data-fair-col=pangaea2_domination] button').click();
          document.querySelector('[data-fair-play=self]').click()""")
        moved = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((moved["play"], moved["sorted"], moved["rows"][0][:5]),
                         (["self"], ["continents6"], ["is-agent", "1", "HolyRoller Religion", self.NONE, "1920 ±30"]))
        self.assertEqual(self.dev.console, [])

    def test_every_rating_is_in_sight_on_a_phone(self):
        # Until 2026-12-22 a phone showed the players' names and "(none)",
        # and every rating was off its right edge, to be scrolled to.
        shown = """(() => { const block = document.querySelector('.fair-elo'), pane = block.querySelector('.fair-elo-scroll').getBoundingClientRect();
          const seen = node => { const r = node.getBoundingClientRect(); return r.width > 0 && r.left >= pane.left - 1 && r.right <= pane.right + 1; };
          const word = head => { const b = head.querySelector('b'); const before = getComputedStyle(b, '::before').content;
            return (before === 'none' ? '' : before.replace(/"/g, '')) + b.innerText; };
          return {figures: [...block.querySelectorAll('tbody td.is-value, tbody td.is-none')].every(seen), names: [...block.querySelectorAll('.fair-elo-name')].every(seen),
            heads: [...block.querySelectorAll('thead [data-fair-col]')].map(word), kinds: (row => row.offsetHeight ? row.innerText.trim() : '')(block.querySelector('.fair-elo-kinds')),
            cheat: [...block.querySelectorAll('.is-cheat')].some(seen),
            stars: [...block.querySelectorAll('tbody td.is-ident small')].map(note => [note.closest('tr').dataset.cheat, getComputedStyle(note, '::after').content]),
            heights: [...new Set([...block.querySelectorAll('tbody tr')].map(row => Math.round(row.getBoundingClientRect().height)))],
            rows: block.querySelectorAll('tbody tr').length}; })()"""
        self.scored(width=390)
        phone = self.dev.evaluate(shown)
        self.assertEqual((phone["figures"], phone["names"], phone["rows"]), (True, True, 7), phone)
        # The three kinds on Continents have that name once, over them.
        self.assertEqual((phone["kinds"], phone["heads"]), ("6P Continents", ["All victories", "No Diplo", "No Diplo or Religion", "2P Pangaea Duel"]))
        # A player's stars follow its note, in place of a column of them.
        self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
        both = self.dev.evaluate(shown)
        self.assertEqual((both["figures"], both["cheat"]), (True, False))
        self.assertIn(["4", '" ★★★★"'], [[cheat, said.replace('" " "', '" ')] for cheat, said in both["stars"]])
        self.assertTrue(all((said == "none") == (cheat == "0") for cheat, said in both["stars"]), both["stars"])
        # With the room, as it was: the column of stars, the names in full,
        # and no name broken over two lines.
        self.scored(width=1280)
        wide = self.dev.evaluate(shown)
        self.assertEqual((wide["cheat"], wide["kinds"], wide["heights"]), (True, "", [32]), wide)
        self.assertEqual(wide["heads"], ["6P Continents", "6P Continents · No Diplo", "6P Continents · No Diplo or Religion", "2P Pangaea Duel"])
        self.assertTrue(all(said == "none" for _, said in wide["stars"]))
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
        # A margin of error over 200 is white, as its figure is: the
        # uncertain figures are the ones marked (operator 2026-12-10: "we
        # should highlight elo margins of error over 200 games in white
        # too"; 2026-12-13: "right now we highlight the +- score uncertainty
        # when under the limit, we should highlight the over"). Deity's ±300
        # with the Religious victory off and King's ±220 in the duels are;
        # JackOfAllTrades's ±200 there is not over it, and the self-play
        # strategies' ±30 on 400 tables, white until then, are grey.
        inks = self.dev.evaluate("""[...document.querySelectorAll('.elo-table tbody tr')].flatMap(row =>
          [...row.querySelectorAll('td[data-elo-side] .elo-box small')].map(small => {
            const games = small.closest('td').title.match(/won \\d+ of (\\d+)/);
            return [Number(small.textContent.replace('±', '')), games ? Number(games[1]) : null, small.classList.contains('is-unsure'),
              getComputedStyle(small).color, getComputedStyle(small.closest('td')).color]; }))""")
        self.assertEqual(sorted({margin for margin, _, wide, _, _ in inks if wide}), [220, 300])
        self.assertIn([200, 50, False], [ink[:3] for ink in inks])
        self.assertIn([30, 400, False], [ink[:3] for ink in inks])
        for margin, games, wide, ink, figure in inks:
            self.assertEqual(wide, margin > 200, (margin, games, wide))
            if wide:
                self.assertEqual((ink, figure), ("rgb(255, 255, 255)", "rgb(255, 255, 255)"))
            else:
                self.assertNotEqual(ink, "rgb(255, 255, 255)")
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

    def test_tournaments_draws_the_same_scoreboard_as_home(self):
        # Operator 2026-12-13: "change the elo table in tournaments to be a
        # copy of the elo table on home/". From the same record the two
        # pages draw the same table, as it opens and after the same presses:
        # its title, who is listed, the column it is ranked by, every row,
        # every figure's words and which margins are marked. Each table is
        # named by its own page's title.
        same = ("title", "scale", "sub", "play", "checks", "cheat", "heads", "headTitles", "sorted", "empty", "rows", "stars", "wide",
                "titles", "tables")
        presses = """document.querySelector('[data-fair-check=cheat]').click();
          document.querySelector('[data-fair-check=centaur]').click();
          document.querySelector('[data-fair-play=self]').click();
          document.querySelector('[data-fair-col=continents6] button').click()"""
        read = {}
        for page in BOARDS:
            opened = self.scored(page=page)
            self.dev.evaluate(presses)
            read[page] = (opened, self.dev.evaluate(self.FAIR_READ))
        home, tournaments = read["home"], read["tournaments"]
        for at, when in enumerate(("as it opens", "after the presses")):
            self.assertEqual({key: tournaments[at][key] for key in same}, {key: home[at][key] for key in same}, when)
            self.assertFalse(tournaments[at]["hidden"], when)
        self.assertEqual((home[0]["sorted"], home[0]["title"], len(home[0]["rows"])), (["continents6_no_diplo"], "ELO Leaderboard: Civ 6 no-cheat AI", 7))
        self.assertEqual((home[1]["sorted"], home[1]["title"], home[1]["play"], len(home[1]["rows"])),
                         (["continents6"], "ELO Leaderboard: Civ 6 AI", ["self"], 7 + 4 + 1 + 5 + 5 + 4 + 1))
        self.assertEqual((home[0]["named"], tournaments[0]["named"]), ("home-elo-title", "tour-elo-title"))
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
            ["1", "HolyRoller", self.NONE], ["2", "JackOfAllTrades", self.NONE], ["3", "Lv 4 Prince", self.NONE], ["4", "Lv 8 Deity", "★★★★"],
            ["", "Lv 7 Immortal", "★★★"], ["", "Lv 6 Emperor", "★★"], ["", "Lv 5 King", "★"],
            ["", "Lv 10", "★★★★★★"], ["", "Lv 9", "★★★★★"], ["", "Mods", dash]])
        self.assertTrue(all(row[3:7] == [dash] * 4 for row in drawn["rows"]))
        self.assertEqual(drawn["rows"][3][7:], [dash] * 9 + ["1940", "1955", dash, dash])
        # Nor does it speak of the people and the games it has none of.
        self.assertEqual(drawn["terms"], ["CIVVIS self-play", "One victory alone", "A level in self-play", "Strategies listed", "Scale of Cheating", "±"])
        self.assertTrue(drawn["sub"].startswith("Ranked by 6P Continents · Diplo off: CIVVIS AI by self-play, the Firaxis AI by Civilization VI."), drawn["sub"])
        self.assertNotIn("people", drawn["sub"] + drawn["note"])
        # A record that names no strategy it left out still says the rule.
        self.assertIn("Those a seat in Civilization VI can play, so the Firaxis AI can test them. Scale of Cheating: ", drawn["note"])
        self.assertNotIn("Left out", drawn["note"])
        self.assertEqual(self.dev.console, [])

    def test_the_four_columns_stand_side_by_side_wherever_a_card_has_the_room(self):
        # Operator 2026-12-13: "change the elo table in tournaments to be a
        # copy of the elo table on home/". The copy stands in a narrower
        # column than Home's page gives the table, 690px on a 1280px laptop,
        # so a card narrower than the table's one line lets a column's name
        # take more lines, and the cells a little less padding: the four
        # kinds of game are all in sight with nothing to scroll, on a laptop
        # and on a tablet, on both pages.
        fits = """(() => { const pane = document.querySelector('.fair-elo-scroll'), head = document.querySelector('.fair-elo-table thead th button');
          return [pane.scrollWidth <= pane.clientWidth, document.documentElement.scrollWidth <= innerWidth,
            Math.round(head.getBoundingClientRect().height), Math.round(document.querySelector('.fair-elo').getBoundingClientRect().width)]; })()"""
        # Home's page here; Tournaments' own test lays its page out
        # (`beta/tournaments_page_test.py`).
        for width in (1100, 1000, 768):
            with self.subTest(width=width):
                self.scored("full", width, "home")
                fitted, page_fits, _, card = self.dev.evaluate(fits)
                self.assertGreaterEqual(card, 600)
                self.assertTrue(fitted, f"the table scrolls sideways in a card {card}px wide")
                self.assertTrue(page_fits)
        # Home's page at its full width has the room: a name is on one line,
        # as it was, even with Cheating checked and 6 stars visible.
        self.scored("full", 1280, "home")
        fitted, page_fits, head, _ = self.dev.evaluate(fits)
        self.assertEqual((fitted, page_fits), (True, True))
        self.assertLess(head, 40)
        self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
        fitted, page_fits, head, _ = self.dev.evaluate(fits)
        self.assertEqual((fitted, page_fits), (True, True))
        self.assertLess(head, 40)
        # And on a phone, and in the widths between: 602px of card scrolled
        # 90px until 2026-12-22, and a phone's 687px.
        for width in (740, 720, 640, 430, 390, 360):
            with self.subTest(width=width):
                self.scored("full", width, "home")
                self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
                fitted, page_fits, _, card = self.dev.evaluate(fits)
                self.assertEqual((fitted, page_fits), (True, True), f"the table scrolls sideways in a card {card}px wide")

    def test_the_active_sort_column_stands_in_focus_with_larger_bolder_figures(self):
        # The column the scoreboard is ranked by stands out with ~50% larger,
        # bolder hero numerals inside its accent spotlight lane, and switching
        # the sort column moves that focus cleanly without overflowing the card.
        read = """(() => {
          const sorted = document.querySelector('.fair-elo-table tbody td.is-sorted.is-value');
          const other = document.querySelector('.fair-elo-table tbody td.is-value:not(.is-sorted)');
          const head = document.querySelector('.fair-elo-table thead th[aria-sort]');
          const pane = document.querySelector('.fair-elo-scroll');
          return {
            col: head ? head.dataset.fairCol : null,
            sortedSize: parseFloat(getComputedStyle(sorted).fontSize),
            sortedWeight: Number(getComputedStyle(sorted).fontWeight),
            otherSize: parseFloat(getComputedStyle(other).fontSize),
            otherWeight: Number(getComputedStyle(other).fontWeight),
            headWeight: Number(getComputedStyle(head.querySelector('b')).fontWeight),
            fits: pane.scrollWidth <= pane.clientWidth,
          }; })()"""
        self.scored("full", 1280, "home")
        for col in ("continents6_no_diplo", "continents6", "pangaea2_domination"):
            if col != "continents6_no_diplo":
                self.dev.evaluate(f"document.querySelector('[data-fair-col={col}] button').click()")
            seen = self.dev.evaluate(read)
            self.assertEqual(seen["col"], col)
            self.assertGreaterEqual(seen["sortedSize"] / seen["otherSize"], 1.45, seen)
            self.assertGreater(seen["sortedWeight"], seen["otherWeight"], seen)
            self.assertGreaterEqual(seen["headWeight"], 800, seen)
            self.assertTrue(seen["fits"], seen)
        self.assertEqual(self.dev.console, [])

    def test_a_phone_shows_the_ranking_it_is_in_and_a_list_to_pick_another(self):
        # Until 2026-12-22 a phone showed the names, "(none)" and the edge of
        # one figure of seventeen, ranked by a column out of sight.
        shown = """(() => { const table = document.querySelector('.elo-table'), pane = table.querySelector('.elo-scroll');
          const on = node => node.offsetWidth > 0;
          return {fits: pane.scrollWidth <= pane.clientWidth && document.documentElement.scrollWidth <= innerWidth,
            heads: [...table.querySelectorAll('thead th')].filter(on).map(head => head.textContent),
            columns: [...new Set([...table.querySelectorAll('tbody tr')].map(row => [...row.querySelectorAll('td[data-elo-side]')].filter(on).map(cell => cell.dataset.eloSide).join(' ')))],
            names: [...table.querySelectorAll('td.is-ident')].every(on), pick: on(table.querySelector('.elo-pick')), value: table.querySelector('[data-elo-pick]').value,
            stars: [...table.querySelectorAll('td.is-ident small[data-stars]')].filter(on).map(note => note.dataset.stars.length),
            by: table.querySelector('[data-elo-by]').textContent, any: on(table.querySelector('.elo-any'))}; })()"""
        choose = "(value => { const pick = document.querySelector('[data-elo-pick]'); pick.value = value; pick.dispatchEvent(new Event('change')); })"
        self.drawn("elo", width=390)
        phone = self.dev.evaluate(shown)
        self.assertEqual((phone["fits"], phone["names"], phone["pick"], phone["any"]), (True, True, True, False), phone)
        # As it opens: by two columns, both in sight, and it says which ranks whom.
        self.assertEqual((phone["heads"], phone["columns"], phone["value"]),
                         (["", "Player", "Civilization VI", "Self-play"], ["control self"], "both:continents6_no_diplo"))
        self.assertEqual(phone["by"], "Ranked by 6P Continents · Diplo off: CIVVIS AI by self-play, the Firaxis AI and people by Civilization VI.")
        self.assertEqual(sorted(phone["stars"]), [1, 2, 3, 4, 5, 6])
        # Every column of the table is in the list, under the part it is of.
        options = self.dev.evaluate("[...document.querySelectorAll('[data-elo-pick] option')].map(option => option.value)")
        sorts = self.dev.evaluate("[...document.querySelectorAll('.elo-table .rank-sort')].map(button => button.dataset.sort)")
        self.assertEqual(options, ["both:continents6_no_diplo", *sorts])
        for value, heads, columns, by in (
                ("self:pangaea2", ["", "Player", "Self-play"], ["self"], "Ranked by 2P Pangaea · Religion on in CIVVIS self-play."),
                ("control:continents6", ["", "Player", "Civilization VI"], ["control"], "Ranked by 6P Continents · Diplo on in Civilization VI.")):
            with self.subTest(value=value):
                self.dev.evaluate(f"{choose}({json.dumps(value)})")
                picked = self.dev.evaluate(shown)
                self.assertEqual((picked["heads"], picked["columns"], picked["by"], picked["fits"]), (heads, columns, by, True))
                self.assertEqual(self.dev.evaluate(self.READ)["pressed"], [value])
        # With more room: every column, its own head to press, and no list,
        # which still says what a pressed head ranks by.
        self.drawn("elo", width=1280)
        self.dev.evaluate("document.querySelector('.rank-sort[data-sort=\"self:pangaea4\"]').click()")
        wide = self.dev.evaluate(shown)
        self.assertEqual((wide["pick"], wide["any"], wide["value"]), (False, True, "self:pangaea4"))
        self.assertEqual(wide["columns"], [" ".join(["control"] * 4 + ["self"] * 13)])
        self.assertEqual(self.dev.console, [])

    def test_on_a_tablet_the_columns_scroll_under_the_players_names(self):
        # The table is wider than a tablet: it scrolls sideways inside its
        # card, the page itself does not, and the player's name stays at the
        # card's edge, opaque, with a line down its side while anything is
        # under it.
        self.drawn("elo", width=768)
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

    def test_dev_gets_no_medal_when_first_and_gold_goes_to_first_ai_model(self):
        # Operator 2026-12-14: "no medal for dev ranking if dev is first. give
        # gold to the first ai model". When Dev sits first on either table, Dev
        # carries a faint dash and no medal, and Gold/Silver/Bronze start at the
        # first AI model; when Dev is not first, the podium stays 1, 2, 3.
        read_fair_medals = """[...document.querySelectorAll('.fair-elo tbody tr')].map(row => {
          const cell = row.cells[0], m = cell.querySelector('.fair-elo-medal');
          return [row.className, row.cells[1].textContent.trim(), cell.textContent.trim(),
            m ? m.className : null, cell.title];
        })"""
        for page in BOARDS:
            self.scored("dev_first", 1280, page)
            self.assertEqual(self.dev.evaluate(read_fair_medals)[:5], [
                ["is-person", "Dev", self.DASH, None, "No medal while first; gold goes to the first AI model"],
                ["is-agent", "HolyRollerReligion", "1", "fair-elo-medal is-gold", "Gold medal"],
                ["is-agent", "MoonshotMavenScience", "2", "fair-elo-medal is-silver", "Silver medal"],
                ["is-mod", "Real Strategy v2.3.1Lv 4 Prince", "3", "fair-elo-medal is-bronze", "Bronze medal"],
                ["is-level", "Firaxis AILv 4 Prince", "4", None, ""],
            ], page)
        # With Cheating checked on Home, Dev still leads unmedaled and the top
        # three AI models (including Firaxis AI Deity) receive Gold, Silver, Bronze.
        self.scored("dev_first", 1280, "home")
        self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
        self.assertEqual(self.dev.evaluate(read_fair_medals)[:5], [
            ["is-person", "Dev", self.DASH, None, "No medal while first; gold goes to the first AI model"],
            ["is-agent", "HolyRollerReligion", "1", "fair-elo-medal is-gold", "Gold medal"],
            ["is-level", "Firaxis AILv 8 Deity", "2", "fair-elo-medal is-silver", "Silver medal"],
            ["is-agent", "HolyRollerReligion", "3", "fair-elo-medal is-bronze", "Bronze medal"],
            ["is-agent", "MoonshotMavenScience", "4", None, ""],
        ])
        self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
        # With Include centaur games checked and a centaur sitting between Dev
        # and HolyRoller, Gold still skips to the first AI model.
        self.dev.evaluate("document.querySelector('[data-fair-check=centaur]').click()")
        self.assertEqual(self.dev.evaluate(read_fair_medals)[:6], [
            ["is-person", "Dev", self.DASH, None, "No medal while first; gold goes to the first AI model"],
            ["is-centaur", "dev-54-holyrollerReligion", self.DASH, None, "No medal before the first AI model"],
            ["is-agent", "HolyRollerReligion", "1", "fair-elo-medal is-gold", "Gold medal"],
            ["is-agent", "MoonshotMavenScience", "2", "fair-elo-medal is-silver", "Silver medal"],
            ["is-mod", "Real Strategy v2.3.1Lv 4 Prince", "3", "fair-elo-medal is-bronze", "Bronze medal"],
            ["is-level", "Firaxis AILv 4 Prince", "4", None, ""],
        ])
        self.dev.evaluate("document.querySelector('[data-fair-check=centaur]').click()")
        # Sorting by a column where Dev is not first keeps normal 1, 2, 3 medals.
        self.dev.evaluate("document.querySelector('[data-fair-col=continents6] button').click()")
        self.assertEqual(self.dev.evaluate(read_fair_medals)[:4], [
            ["is-agent", "MoonshotMavenScience", "1", "fair-elo-medal is-gold", "Gold medal"],
            ["is-agent", "HolyRollerReligion", "2", "fair-elo-medal is-silver", "Silver medal"],
            ["is-person", "Dev", "3", "fair-elo-medal is-bronze", "Bronze medal"],
            ["is-level", "Firaxis AILv 4 Prince", "4", None, ""],
        ])
        # The ELO Rankings table follows the exact same rule when Dev is first.
        self.drawn("elo", "dev_first")
        elo_medals = self.dev.evaluate("""[...document.querySelectorAll('.elo-table tbody tr')].map(row => {
          const cell = row.children[0], m = cell.querySelector('.elo-medal');
          return [row.className, row.children[1].firstChild.textContent.trim(), cell.textContent.trim(),
            m ? m.className : null, cell.title];
        })""")
        self.assertEqual(elo_medals[:5], [
            ["is-person", "dev", self.DASH, None, "No medal while first; gold goes to the first AI model"],
            ["is-agent", "HolyRoller", "1", "elo-medal is-gold", "Gold medal"],
            ["is-level", "Lv 8 Deity", "2", "elo-medal is-silver", "Silver medal"],
            ["is-agent", "JackOfAllTrades", "3", "elo-medal is-bronze", "Bronze medal"],
            ["is-level", "Lv 5 King", "4", None, ""],
        ])
        # Operator 2026-12-14 row colour scheme on the scoreboard: CIVVIS AI
        # light blue, original Firaxis AI pale gold, RHAI (v3 & v5) purple,
        # Real Strategy green, and AI+ orange — each with distinct ink and
        # harmonious name colour.
        self.scored("dev_first", 1280, "home")
        self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
        palette = self.dev.evaluate("""(() => {
          const pick = sel => {
            const row = document.querySelector('.fair-elo tbody ' + sel);
            return [getComputedStyle(row.cells[3]).backgroundColor, getComputedStyle(row.cells[1]).color];
          };
          return {
            agent: pick('tr.is-agent'),
            level: pick('tr.is-level'),
            rhai: pick('tr.is-mod[data-mod="rhai"]'),
            rhai5: pick('tr.is-mod[data-mod="rhai-5"]'),
            real_strategy: pick('tr.is-mod[data-mod="real-strategy"]'),
            ai_plus: pick('tr.is-mod[data-mod="ai-plus"]'),
          };
        })()""")
        self.assertEqual({k: v[1] for k, v in palette.items()}, {
            "agent": "rgb(191, 233, 255)",
            "level": "rgb(246, 220, 138)",
            "rhai": "rgb(216, 200, 255)",
            "rhai5": "rgb(216, 200, 255)",
            "real_strategy": "rgb(163, 240, 179)",
            "ai_plus": "rgb(255, 196, 138)",
        })
        self.assertEqual(palette["rhai"][0], palette["rhai5"][0])
        bgs = {palette[k][0] for k in ("agent", "level", "rhai", "real_strategy", "ai_plus")}
        self.assertEqual(len(bgs), 5, palette)
        for bg in bgs:
            self.assertNotIn(bg, ("rgba(0, 0, 0, 0)", "transparent"))
        self.assertEqual(self.dev.console, [])


if __name__ == "__main__":
    unittest.main()
