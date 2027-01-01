#!/usr/bin/env python3
"""The site's one Elo table, on Home, Tournaments and ELO Rankings.

Operator, 2026-12-23: "we should use the format of the elo table on home
rather than the elo table under elo rankings. please replace the later table
and sync/link the 2 so there is no drift". Until then ELO Rankings had a
table of its own, and Tournaments a copy of Home's that this file held to it
byte for byte. Now there is one: its rules, its markup and its script are the
three files of `beta/scoreboard/`, a page names where each goes, and
`beta/elo_page.py` puts them there when the site is built.

This holds each page to naming the block and carrying none of it, the block
to leaning on no page, the scale of cheating to the engine's own ladder, and,
in a browser, the table as each page draws it from a record.

Set `CIVVIS_TEST_CHROME` to run the browser part with a particular binary.

    python3 beta/elo_table_test.py
"""

from __future__ import annotations

import json
import pathlib
import re
import shutil
import tempfile
import time
import unittest

import elo_page
import home_rankings
import tournaments_page
from headless import Chrome, chrome_installed

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
#: The pages that show the table: as they are committed, and as published.
RAW = {name: (BETA / file).read_text(encoding="utf-8")
       for name, file in (("home", "landing.html"), ("tournaments", "tournaments.html"), ("elo", "elo.html"))}
PAGES = {name: elo_page.with_scoreboard(page) for name, page in RAW.items()}
PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")

#: The table's three parts, the files they are kept in.
FAIR_RULES, FAIR_MARKUP, FAIR_SCRIPT = ((BETA / "scoreboard" / name).read_text(encoding="utf-8")
                                        for name in ("table.css", "table.html", "table.js"))


def cut(page: str, start: str, end: str) -> str:
    at = page.index(start)
    return page[at:page.index(end, at) + len(end)]


#: The roster's strategies, as `home_rankings.roster` names them: a row each on Home's scoreboard.
ROSTER = {"jack": {"name": "JackOfAllTrades", "tilt": "Balanced"}, "siege": {"name": "SiegeTheDay", "tilt": "Domination"},
          "moonshot": {"name": "MoonshotFactory", "tilt": "Science"}, "holy": {"name": "LeapOfFaith", "tilt": "Religion"}}


def rated(elo: float, margin: float, games: int, wins: int, **more) -> dict:
    return {"elo": elo, "margin": margin, "games": games, "wins": wins, "bound": "", **more}


def floors() -> dict:
    """The record after 2026-12-23's fits: Prince won no table with the
    Diplomatic victory off, so every agent's and stand-in's rating there is
    "at least"."""
    record = elo_record()
    for row in record["setups"]["continents6_no_diplo"]["strategies"]["rows"]:
        row["bound"] = "lower"
    for row in record["scoreboard"]["rows"]:
        for key in ("continents6_no_diplo", "continents6_no_diplo_religion"):
            figure = (row.get("self") or {}).get(key)
            if not figure:
                continue
            if row["kind"] == "agent":
                figure["bound"] = "lower"
            elif row["kind"] == "level" and row["level"] == 4:
                figure["bound"] = "upper"
    deity = next(r for r in record["scoreboard"]["rows"] if r["kind"] == "level" and r["level"] == 8)
    deity["self"]["continents6_no_diplo"] = {
        "elo": 2150.0, "margin": 45, "bound": "lower", "games": None, "wins": None, "stand": "Deity",
    }
    return record


def elo_record(ledger: bool = True, no_diplo: bool = True, dev_first: bool = False) -> dict:
    """ELO Rankings' record (`beta/elo_page.py`) as the table reads it.

    The four-player fits the ratings began with, the record itself (every
    victory on) and `off`, each with the simulator's stand-ins at Deity and
    Prince; the two six-player fits, each with its Prince anchor; and two
    more setups, the agents alone. With the run ledger, each six-player fit
    has the Firaxis levels from the benchmark (Prince with no figure), the
    strategies whose lanes played those games (LeapOfFaith both ways, and with
    the Diplomatic victory on MoonshotFactory, which no fit here rates) and a
    person from their hot seat games; without it, none of them. Without
    `no_diplo`, Home's scoreboard has no figure yet in 6P Continents with the
    Diplomatic victory off, in either play."""
    def agents(holy, jack):
        rows = [{"kind": "agent", "id": "holy", "name": "LeapOfFaith", "tilt": "Religion", **rated(holy, 30, 400, 250)}]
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
            {"id": "holy", "name": "LeapOfFaith", "tilt": "Religion", "now": rated(1700, 110, 25, 6), "levels": [[8, 20, 3], [5, 5, 3]]}]),
        "continents6": six(holy=1920, jack=1412, deity=1402, king=978, dev=1210, seats=[
            {"id": "holy", "name": "LeapOfFaith", "tilt": "Religion", "now": rated(1500, 120, 15, 5), "levels": [[8, 15, 5]]},
            {"id": "moonshot", "name": "MoonshotFactory", "tilt": "Science", "now": rated(1250, 140, 12, 2), "levels": [[8, 12, 2]]}]),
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
            # LeapOfFaith leads by 170, and 150 would do; with the Diplomatic
            # victory on MoonshotFactory leads by 20, of the 180 it takes.
            "lead": {"id": "holy", "gaps": {"moonshot": 150}},
            "levels": [{"level": 8, "name": "Deity", **rated(1720, 170, 90, 12)}, {"level": 5, "name": "King", **rated(1150, 190, 20, 14)}, prince],
            "agents": [{"id": "holy", "name": "LeapOfFaith", "tilt": "Religion", "last": "2026-12-08", **rated(1710, 175, 70, 20), "levels": [[8, 50, 8], [5, 10, 7], [4, 10, 10]]},
                       {"id": "moonshot", "name": "MoonshotFactory", "tilt": "Science", "last": "2026-12-06", **rated(1540, 150, 50, 11), "levels": [[8, 40, 4], [5, 10, 7]]}],
            # The players beyond the benchmark's own, on Home's scoreboard
            # alone: a strategy given two steps of the AI bonuses, the AI on
            # a mod at Prince and at Deity, Dev, and a centaur: Dev to turn
            # 54, LeapOfFaith closing the game out.
            "boosted": [{"id": "holy", "name": "LeapOfFaith", "tilt": "Religion", "cheat": 2, **rated(1900, 260, 6, 5), "levels": [[8, 6, 5]]}],
            "mods": [{"id": "real-strategy", "name": "Real Strategy v2.3.1", "level": 8, **rated(1460, 300, 8, 1)},
                     {"id": "real-strategy", "name": "Real Strategy v2.3.1", "level": 4, **rated(1080, 240, 9, 6)},
                     *([{"id": "ai-plus", "name": "AI+ (2019-03-15)", "level": 4, **rated(950, 240, 9, 4)}] if dev_first else [])],
            "people": [{"name": "dev", **rated(1950 if dev_first else 1330, 280, 4, 2), "levels": [[8, 4, 2]]}],
            "centaurs": [{"person": "dev", "turn": 54, "id": "holy", "name": "LeapOfFaith", "tilt": "Religion",
                          **rated(1750 if dev_first else 1650, 290, 3, 2, bound="lower"), "levels": [[8, 3, 2]]}]},
        "continents6": {"days": 30, "games": 100, "rated": 100, "rivals": 5, "to": "2026-11-27T10:00:00Z", "baseline": 4,
            "lead": {"id": "moonshot", "gaps": {"holy": 180}},
            "levels": [{"level": 8, "name": "Deity", **rated(1470, 165, 90, 25)}, prince],
            "agents": [{"id": "moonshot", "name": "MoonshotFactory", "tilt": "Science", **rated(1590, 160, 260, 20), "levels": [[8, 250, 15], [4, 10, 5]]},
                       {"id": "holy", "name": "LeapOfFaith", "tilt": "Religion", "last": "2026-12-05", **rated(1570, 170, 40, 15), "levels": [[8, 40, 10]]}],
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


def hotseat_games() -> dict:
    record = elo_record()
    board = record["scoreboard"]
    rival = next(r for r in board["rows"] if r.get("id") == "rhai-5" and r["level"] == 6)
    rival["elo"]["continents6"] = rated(1480, 270, 16, 10)
    board["columns"][0]["hotseat"] = [
        {"opponent": rival["player"], "speed": "Quick", "ours": 3, "theirs": 3, "games": 10, "wins": 9}]
    board["other_hotseat"] = [
        {"setup": "10P Pangaea (Large), Diplomatic victory off",
         "opponent": "Lv 7 (Immortal) RHAI v5.222 Beta",
         "speed": "Online", "ours": 5, "theirs": 5, "games": 2, "wins": 0}]
    return record


def bonus_games() -> dict:
    """The strategy with Emperor's bonuses rated in self-play too, from 600 tables a setup."""
    record = elo_record()
    board = record["scoreboard"]
    for column in board["columns"]:
        if (column.get("self") or {}).get("fit"):
            column["self"]["boosted"] = 600
    for row in board["rows"]:
        if row["kind"] == "agent" and row["cheat"]:
            row["self"] = {"continents6_no_diplo": rated(2400, 180, 120, 40)}
    return record


def first_games() -> dict:
    record = elo_record()
    for row in record["scoreboard"]["rows"]:
        if row["kind"] == "agent" and row["id"] == "jack":
            row["elo"]["continents6"] = rated(1590, 510, 1, 1, bound="lower")
        if row.get("id") in ("rhai-fair", "rhai-5-fair"):
            row["elo"]["continents6_no_diplo"] = rated(947.8, 881, 1, 1, bound="upper",
                                                       matchup="5 seats against CIVVIS MoonshotFactory")
            # A different result in another column must not decide a tie here.
            if row["id"] == "rhai-5-fair":
                row["elo"]["continents6"] = rated(1750, 610, 1, 0, bound="lower")
    return record


class OneTable(unittest.TestCase):
    def test_every_page_with_the_table_takes_it_from_the_one_source(self):
        # Found by reading the pages, not by a list: any page that shows the
        # table names its three parts, once each, and carries none of them.
        shown = {path.name for path in BETA.glob("*.html") if any(line in path.read_text(encoding="utf-8") for line in elo_page.TABLE_PARTS)}
        self.assertEqual(shown, {"landing.html", "tournaments.html", "elo.html"})
        for path in sorted(BETA.glob("*.html")):
            page = path.read_text(encoding="utf-8")
            for line in elo_page.TABLE_PARTS:
                self.assertEqual(page.count(line), int(path.name in shown), (path.name, line))
            for copied in ('class="fair-elo"', "fair-elo-table", "data-fair-col", "data-fair-play", "fair-elo: begin", "elo-table"):
                self.assertNotIn(copied, page, path.name)
        for name, page in PAGES.items():
            for part in (FAIR_RULES, FAIR_MARKUP, FAIR_SCRIPT):
                self.assertEqual(page.count(part), 1, name)
            for line in elo_page.TABLE_PARTS:
                self.assertNotIn(line, page, name)
            self.assertEqual(page.count('<div class="fair-elo" hidden>'), 1, name)
            self.assertEqual(page.count('<table class="fair-elo-table">'), 1, name)
            # Each has the one slot its script reads, before it, and
            # publishing fills it.
            self.assertEqual(page.count('<script type="application/json" id="elo-data">null</script>'), 1, name)
            self.assertLess(page.index('id="elo-data"'), page.index(FAIR_SCRIPT), name)
        for at in ("home_at", "tournaments_at", "elo_at"):
            self.assertIn(f'fill elo_page.py "$out/${at}/index.html"', PUBLISH)

    def test_a_page_that_names_part_of_the_table_is_not_published(self):
        rules, markup, script = elo_page.TABLE_PARTS
        self.assertEqual(elo_page.with_scoreboard("<html></html>"), "<html></html>")
        for page in (rules + script, rules + markup, rules + markup + script + script):
            with self.assertRaises(ValueError):
                elo_page.with_scoreboard(page)
        whole = elo_page.with_scoreboard(rules + markup + script)
        self.assertEqual(whole, FAIR_RULES + FAIR_MARKUP + FAIR_SCRIPT)
        self.assertEqual(elo_page.with_scoreboard(whole), whole)

    def test_the_table_leans_on_no_page(self):
        # Every rule of the block is under a `.fair-elo` name, so it is the
        # same table whatever page it stands on: no page's own rules are
        # needed to draw it.
        style = re.sub(r"/\*.*?\*/", "", FAIR_RULES, flags=re.S)
        style = re.sub(r"@(media|container)[^{]*\{", "", style)
        selectors = [chunk.rsplit("{", 1)[0].strip() for chunk in style.split("}") if "{" in chunk]
        self.assertGreater(len(selectors), 40)
        for selector in selectors:
            for one in selector.split(","):
                self.assertTrue(one.strip().startswith(".fair-elo"), one)
        # A comment that ends early would take the first rule with it.
        self.assertEqual(FAIR_RULES.count("/*"), FAIR_RULES.count("*/"))
        self.assertNotIn("/*", re.sub(r"/\*.*?\*/", "", FAIR_RULES, flags=re.S))
        # Its card is no wider than the block, on any page: Home's card
        # has that from the page's own `.res-section`, Tournaments has no
        # such rule, and without it the table pushed the card out of its
        # column there.
        self.assertIn(".fair-elo-card { display: flex; flex-direction: column; gap: 6px; min-width: 0; padding: 6px 8px 8px; }", FAIR_RULES)
        # The script names no page: it reads the section it stands in for
        # its title, which names the table.
        self.assertIn('const title = section.querySelector("[data-fair-title]");', FAIR_SCRIPT)
        self.assertIn('block.querySelector("table").setAttribute("aria-labelledby", title.id);', FAIR_SCRIPT)
        for own in ("home-elo-title", "tour-elo-title", "elo-leaderboard", "res-side", "rank-title"):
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
        self.assertEqual(re.findall(r"<section [^>]*\bid=\"([\w-]+)\"", main), ["series", "elo", "games", "watch"])
        section = cut(home, '<section class="res-block home-elo" id="elo" aria-labelledby="home-elo-title" hidden>', "</section>")
        # Its title (operator 2026-12-10: "change elo rankings to ELO
        # Leaderboard: Civ 6 no-cheat AI (and swaps to ...Civ 6 AI)").
        self.assertIn('<h2 class="res-side-title" id="home-elo-title" data-fair-title>ELO Leaderboard: Civ 6 no-cheat AI</h2>', section)
        self.assertIn('<a href="../steam-mod-civvis-ai-fix/#strategies" title="See playbooks and counterplay for all 9 CIVVIS AI strategies">Meet the 9 strategies</a>', section)
        self.assertIn('<a href="../charts/elo-rankings/#elo-over-time" title="View historical Elo trend lines for CIVVIS strategies and Firaxis AI levels">Elo over time</a>', section)
        self.assertIn('<th class="is-n" scope="col" title="Rank in the currently sorted column (ties share a place; Human Dev sits unmedaled above the AI podium)"><span aria-label="Place">#</span></th>', section)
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
        self.assertIn('<a href="../elo-rankings/#elo-over-time" title="Elo history for the simulator and Civilization VI">Elo over time</a>', section)
        self.assertIn(FAIR_MARKUP, section)
        self.assertEqual((section.count("<table "), section.count("data-fair-title"), section.count("data-fair-scale")), (1, 1, 1))
        # ELO Rankings: the leaderboard at the top, under a head of its own,
        # then the graph.
        elo = PAGES["elo"]
        record = elo[elo.index('<div class="elo-record" id="elo-record" hidden>'):]
        self.assertEqual(re.findall(r'<section [^>]*id="([a-z-]+)"', record), ["elo-leaderboard", "elo-over-time"])
        section = cut(elo, '<section class="elo-leaderboard" id="elo-leaderboard" data-elo-card hidden aria-labelledby="elo-leaderboard-title">', "</section>")
        self.assertIn('<h2 class="rank-title" id="elo-leaderboard-title" data-fair-title>ELO Leaderboard: Civ 6 no-cheat AI</h2>', section)
        self.assertIn('<p class="fair-elo-scale" data-fair-scale>Firaxis play · Scale of Cheating: no stars</p>', section)
        self.assertIn('whenTh.title = "UTC timestamp of each published rating fit or benchmark snapshot";', elo)
        self.assertIn(FAIR_MARKUP, section)
        self.assertEqual((section.count("<table "), section.count("data-fair-title"), section.count("data-fair-scale")), (1, 1, 1))

    def test_bounds_use_left_side_inequalities_on_every_elo_surface(self):
        # Operator 2026-12-14: use ≤ and ≥ to the left of the number instead
        # of mixing ≤ with a trailing +.
        for name, text in PAGES.items():
            with self.subTest(page=name):
                self.assertNotIn('bound === "lower" ? "+"', text)
        self.assertIn('(r.bound === "upper" ? "\\u2264" : r.bound === "lower" ? "\\u2265" : "") + Math.round(r.elo)', PAGES["elo"])
        self.assertIn('el("b", "", elo(p))', PAGES["elo"])
        self.assertIn('p ? elo(p) : ""', PAGES["elo"])
        for name in PAGES:
            self.assertIn('(x.bound === "upper" ? "≤" : x.bound === "lower" ? "≥" : "") + Math.round(x.elo)', PAGES[name])


class Cheating(unittest.TestCase):
    """The Scale of Cheating: "Prince 0, King 1, Emperor 2, Immortal 3, Deity
    4" (and 2026-12-08: "add a lv 5 and lv 6 on the cheat scale (so what a lv
    9 ai and a lv 10 ai would cheat at)")."""

    def test_a_level_s_place_is_its_steps_over_prince(self):
        rows = elo_record()["scoreboard"]["rows"]
        self.assertEqual({(row["player"], row["cheat"]) for row in rows if row["kind"] == "level"},
                         {("Lv 4 (Prince) Firaxis", 0), ("Lv 5 (King) Firaxis", 1), ("Lv 6 (Emperor) Firaxis", 2),
                          ("Lv 7 (Immortal) Firaxis", 3), ("Lv 8 (Deity) Firaxis", 4)})
        self.assertEqual({row["cheat"] for row in rows if row["kind"] == "person"}, {0})

    def test_what_a_step_is_said_to_give_is_what_the_engine_gives(self):
        # The engine's ladder is the game's own (`data/difficulties.json`),
        # and its two steps past Deity `data/cheat_scale.json`. Until
        # 2026-12-23 the table said King had no combat bonus and gave Emperor
        # and Immortal one less than the game does.
        ladder = json.loads((ROOT / "data" / "difficulties.json").read_text(encoding="utf-8"))
        ladder |= json.loads((ROOT / "data" / "cheat_scale.json").read_text(encoding="utf-8"))
        said = dict(re.findall(r'^      (\d): "(.+)",$', cut(FAIR_SCRIPT, "const CHEAT_STEPS = {", "    };"), re.M))
        # Prince's own AI has one step of yields and combat XP. The scale
        # counts from there, so the level's row says it and a seat of ours,
        # which the game gives nothing, does not.
        self.assertEqual({key for key in ladder["prince"] if key.startswith("ai_")}, {"ai_yield_pct", "ai_xp_pct"})
        prince = ladder["prince"]["ai_yield_pct"]
        self.assertIn(f"at Prince, where the scale starts, gains +{prince['science']}% Science/Culture/Faith, "
                      f"+{prince['production']}% Production/Gold and +{ladder['prince']['ai_xp_pct']}% unit XP.", FAIR_SCRIPT)
        self.assertEqual(said.pop("0"), "Plays under base Prince rules with no AI-only bonuses.")
        self.assertEqual(sorted(said), ["1", "2", "3", "4", "5", "6"])
        plural = lambda n, word: f"{n} {word}{'' if n == 1 else 's'}"
        for steps, rung in zip("123456", ("king", "emperor", "immortal", "deity", "lv9", "lv10")):
            gives, units = ladder[rung], ladder[rung]["ai_bonus_units"]
            pct = gives["ai_yield_pct"]
            self.assertEqual(gives["order"] - ladder["prince"]["order"], int(steps), rung)
            self.assertEqual((pct["science"], pct["production"]), (pct["culture"], pct["gold"]), rung)
            self.assertEqual(pct["science"], pct["faith"], rung)
            self.assertNotIn("ai_era_boosts", gives, "Gathering Storm gives none")
            self.assertEqual(said[steps], (
                f"{gives['name']} ({plural(int(steps), 'step')}): +{pct['science']}% Science/Culture/Faith, +{pct['production']}% Production/Gold, "
                f"+{gives['ai_combat_strength']} Combat Strength, +{gives['ai_xp_pct']}% unit XP, "
                + ", ".join(f"+{plural(units[unit], unit.title())}" for unit in ("warrior", "builder", "settler") if units.get(unit)) + "."), rung)


class Drawn(unittest.TestCase):
    """The table, drawn in a browser from a filled page."""

    DASH = "–"
    # What the Scale of Cheating says of a player given no bonus.
    NONE = "(none)"

    @classmethod
    def setUpClass(cls):
        cls.stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-elo-table-"))
        cls.chrome = None
        cls.pages = {}
        for name, page in PAGES.items():
            # The tournament record reveals the parent of the scoreboard.
            # Without it the rows exist but the whole section stays hidden.
            if name == "tournaments":
                page = tournaments_page.fill(page, {"finished": []})
            for kind, record in (("full", elo_record()), ("bare", elo_record(ledger=False)),
                                 ("early", elo_record(no_diplo=False)), ("dev_first", elo_record(dev_first=True)),
                                 ("floors", floors()), ("first", first_games()), ("hotseat", hotseat_games()),
                                 ("bonuses", bonus_games())):
                path = cls.stage / f"{name}-{kind}.html"
                path.write_text(elo_page.fill(page, record), encoding="utf-8")
                cls.pages[name, kind] = path.as_uri()
        if not chrome_installed():
            return
        cls.chrome = Chrome("elo-table", "--disable-gpu", "--window-size=1280,1200")
        cls.dev = cls.chrome.dev
        cls.dev.call("Page.enable")
        cls.dev.call("Runtime.enable")

    @classmethod
    def tearDownClass(cls):
        if cls.chrome:
            cls.chrome.close()
        shutil.rmtree(cls.stage, ignore_errors=True)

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

    def test_home_offers_the_same_destinations_before_ratings_even_without_game_data(self):
        for kind in ("bare", "full"):
            self.opened("home", kind)
            links = self.dev.evaluate("""[...document.querySelectorAll('main .start-here a')].map(a => [
              a.getAttribute('href'), a.offsetHeight > 0 && !!(a.compareDocumentPosition(document.querySelector('#elo'))
                & Node.DOCUMENT_POSITION_FOLLOWING)])""")
            self.assertEqual(links, [["../", True], ["../debugger", True], ["../steam-mod-civvis-ai-fix/", True]])

    def test_the_ratings_guide_stays_open_when_switching_games(self):
        for page in PAGES:
            self.scored(page=page, width=360)
            read = self.dev.evaluate("""(() => {
              const guide = document.querySelector('.fair-elo-guide');
              const closed = !guide.open;
              guide.querySelector('summary').click();
              document.querySelector('[data-fair-play=self]').click();
              return [closed, guide.open, guide.querySelector('p').offsetHeight > 0, guide.scrollWidth <= guide.clientWidth];
            })()""")
            self.assertEqual(read, [True] * 4, page)
        for phrase in ("+400 Elo", "build date", "real games inside", "Scale of Cheating", "RHAI", "Fair", "centaur game"):
            self.assertIn(phrase, FAIR_MARKUP)
        elo_src = (BETA / "elo.html").read_text(encoding="utf-8")
        for href in (
            'href="../../steam-mod-civvis-ai-fix/#strategies"',
            'href="../../steam-mod-civvis-ai-fix/#bonus-levels"',
            'href="../../steam-mod-civvis-ai-fix/"',
        ):
            self.assertIn(href, elo_src)
        for control in ('data-board="6p"', 'data-board="4p"', 'data-diplo="on"', 'data-diplo="off"', 'data-ci="off"', 'data-ci="on"'):
            self.assertRegex(elo_src, rf'title="[^"]+" {re.escape(control)}')
        # Every filter checkbox, Scale of Cheating header, and sortable map column explains itself on hover.
        self.assertEqual(len(re.findall(r'<label title="[^"]+"><input type="checkbox" data-fair-check=', FAIR_MARKUP)), 3)
        cheat_head = re.search(r'<th class="is-cheat"[^>]+title="([^"]+)"', FAIR_MARKUP)
        self.assertIsNotNone(cheat_head)
        for phrase in ("Lv 8 (Deity)", "Lv 9&#8211;10", "RHAI", "Fair", "+10% unit XP"):
            self.assertIn(phrase, cheat_head.group(1))
        self.assertEqual(len(re.findall(r'data-fair-col="[^"]+" title="Sort by Elo in ', FAIR_MARKUP)), 4)

    def test_home_with_no_record_of_the_games_shows_no_ranking(self):
        # A clone that never fetched the ledger has no verification games:
        # Home shows no ELO Leaderboard at all, rather than self-play alone.
        self.opened("home", "bare")
        shown = self.dev.evaluate("""({section: document.getElementById('elo').hidden, fair: document.querySelector('.fair-elo').hidden,
          rows: document.querySelectorAll('.fair-elo tbody tr').length, tables: document.querySelectorAll('.fair-elo-table').length})""")
        self.assertEqual(shown, {"section": True, "fair": True, "rows": 0, "tables": 1})
        self.assertEqual(self.dev.console, [])

    def test_elo_rankings_with_no_record_of_the_games_shows_its_graph_alone(self):
        self.opened("elo", "bare")
        shown = self.dev.evaluate("""({board: document.getElementById('elo-leaderboard').offsetHeight, rows: document.querySelectorAll('.fair-elo tbody tr').length,
          record: document.getElementById('elo-record').hidden})""")
        self.assertEqual(shown, {"board": 0, "rows": 0, "record": False})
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
        tables: document.querySelectorAll('.fair-elo-table').length,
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

    def test_hotseat_results_compare_the_right_column_and_show_the_opponent(self):
        for page in PAGES:
            self.scored(page=page)
            hidden = "document.querySelector('[data-fair-hotseat]').hidden"
            self.assertTrue(self.dev.evaluate(hidden))
            before = self.scored("hotseat", width=360, page=page)
            self.assertEqual(before["sorted"], ["continents6_no_diplo"])
            self.assertFalse(self.dev.evaluate(hidden))
            read = self.dev.evaluate("""(() => {
              const box = document.querySelector('[data-fair-hotseat]');
              box.querySelector('summary').click();
              const text = box.innerText;
              box.querySelector('button').click();
              return [text, box.scrollWidth <= box.clientWidth];
            })()""")
            self.assertTrue(read[1], page)
            self.assertIn("12 games in the last 30 days", read[0])
            self.assertIn("CIVVIS won 9 of 10 against Lv 6 (Emperor) RHAI v5.222 Beta", read[0])
            self.assertIn("Quick speed · 3 CIVVIS seats and 3 rival seats", read[0])
            self.assertIn("Other setups · outside the four rated columns", read[0])
            self.assertIn("CIVVIS won 0 of 2 against Lv 7 (Immortal) RHAI v5.222 Beta · 10P Pangaea (Large), Diplomatic victory off · Online speed · 5 CIVVIS seats and 5 rival seats", read[0])
            after = self.dev.evaluate(self.FAIR_READ)
            self.assertEqual(after["sorted"], ["continents6"])
            self.assertEqual(after["checks"], [["fair", True], ["cheat", True], ["centaur", False]])
            [index] = [i for i, row in enumerate(after["rows"]) if row[2] == "Lv 6 (Emperor) RHAI v5.222 Beta"]
            self.assertIn("CIVVIS won 10 of 16 official games", after["titles"][index][3])
            self.dev.evaluate("document.querySelector('[data-fair-play=self]').click()")
            self.assertTrue(self.dev.evaluate(hidden))
            self.dev.evaluate("document.querySelector('[data-fair-play=firaxis]').click()")
            self.assertFalse(self.dev.evaluate(hidden))

    def test_comparison_link_opens_the_named_setup_with_both_kinds_of_player(self):
        for key, expected in [("continents6", True), ("unknown", False), ("continents6_no_diplo_religion", False)]:
            self.pages["elo", "link"] = self.pages["elo", "hotseat"] + "?compare=" + key + "#elo-leaderboard"
            read = self.scored("link", page="elo")
            self.assertEqual(read["sorted"], ["continents6" if expected else "continents6_no_diplo"])
            self.assertEqual(read["checks"][1], ["cheat", expected])
            self.assertEqual(self.dev.evaluate("document.querySelector('[data-fair-hotseat]').open"), expected)

    def test_one_game_shows_the_players_result_and_equal_elo_shares_a_place(self):
        for page in PAGES:
            read = self.scored("first", 1280, page)
            fair = [(row, title) for row, title in zip(read["rows"], read["titles"]) if row[2].endswith(" Fair")]
            self.assertEqual(len(fair), 2)
            for row, title in fair:
                self.assertEqual((row[1], row[5]), ("6", "≈948 ±881 1 loss"))
                self.assertIn("5 seats against CIVVIS MoonshotFactory", title[4])
                self.assertIn("provisional", title[4])
            self.assertIn("≈ provisional Elo from one game", read["key"])
            self.assertFalse(any(mark.startswith(("≤", "≥")) for mark in read["key"]))
            self.dev.evaluate("document.querySelector('[data-fair-col=continents6] button').click()")
            sorted_rows = self.dev.evaluate(self.FAIR_READ)["rows"]
            self.assertEqual(sorted_rows[0][4], "≈1750 ±610 1 win")
            self.assertTrue(sorted_rows[0][2].endswith("RHAI v5.222 Fair"))
            self.assertEqual([row[1] for row in sorted_rows[:4]], ["1", "2", "2", "4"])
            self.assertIn("≈1590 ±510 1 win", [row[4] for row in sorted_rows if row[0] == "is-agent"])
            self.dev.evaluate("document.querySelector('[data-fair-play=self]').click()")
            self.assertFalse(any(mark.startswith("≈") for mark in self.dev.evaluate(self.FAIR_READ)["key"]))

    def test_the_scoreboard_says_which_strategies_are_too_close_to_call(self):
        for page in PAGES:
            path = self.stage / f"{page}-four.html"
            path.write_text(elo_page.fill(PAGES[page], four_strategies()), encoding="utf-8")
            self.pages[page, "four"] = path.as_uri()
            self.scored("four", 1280, page)
            for column, says in (
                    ("continents6_no_diplo", "With the Diplomatic victory off, JackOfAllTrades is clearly ahead of MoonshotFactory; SiegeTheDay and LeapOfFaith could be as strong."),
                    ("continents6", "With every victory on, JackOfAllTrades is rated highest of the CIVVIS strategies, but the other three could each be as strong."),
                    ("pangaea2_domination", "In the two-player duel, JackOfAllTrades is clearly ahead of every other CIVVIS strategy.")):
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
                         ([["fair", True], ["cheat", False], ["centaur", False]], True, ["continents6_no_diplo"], False, 1))
        # Each column says its game in full (operator 2026-12-10: "should
        # say 6P continents ... for middle 2 cols and 2P Pangaea Duel on the
        # right col").
        self.assertEqual(read["heads"], ["#", "Level-Player-Version", "Scale of Cheating", "6P Continents", "6P Continents · No Diplo",
                                         "6P Continents · No Diplo or Religion", "2P Pangaea Duel"])
        self.assertEqual(read["rows"], [
            ["is-agent", "1", "Lv 4 (Prince) CIVVIS LeapOfFaith 20261208 Religion", none, "1570 ±170", "1710 ±175", dash, dash],
            ["is-agent", "2", "Lv 4 (Prince) CIVVIS MoonshotFactory 20261206 Science", none, "1590 ±160", "1540 ±150", dash, dash],
            ["is-person", "3", "Lv 4 (Prince) Human Dev", none, dash, "1330 ±280", dash, dash],
            ["is-mod", "4", "Lv 4 (Prince) Real Strategy v2.3.1", none, dash, "1080 ±240", dash, dash],
            ["is-level", "5", "Lv 4 (Prince) Firaxis", none, "1000 base", "1000 base", dash, "1000 base"],
            ["is-agent", "", "Lv 4 (Prince) CIVVIS SiegeTheDay Domination", none, dash, dash, dash, "1290 ±175"],
            ["is-agent", "", "Lv 4 (Prince) CIVVIS JackOfAllTrades Balanced", none, dash, dash, dash, dash],
            # Operator 2026-12-24: "yes non cheating RHAI should be on the
            # table": both versions without their bonuses, unrated yet.
            ["is-mod", "", "Lv 4 (Prince) RHAI v3.2.8 Fair", none, dash, dash, dash, dash],
            ["is-mod", "", "Lv 4 (Prince) RHAI v5.222 Fair", none, dash, dash, dash, dash]])
        # A margin over 200 is white: the uncertain figures are the ones
        # marked (operator 2026-12-10: "we should highlight elo margins of
        # error over 200 games in white too"; 2026-12-13: "right now we
        # highlight the +- score uncertainty when under the limit, we should
        # highlight the over"). Dev's ±280 and the mod's ±240 are;
        # MoonshotFactory's ±160 on 260 games, white until then, and the rest
        # at 200 or under stay grey.
        self.assertEqual([[at for at, wide in enumerate(row) if wide] for row in read["wide"]], [[], [], [4], [4], [], [], [], [], []])
        self.assertEqual([ink.split(" ")[0] for ink in read["inks"]], ["grey", "unsure"])
        self.assertIn("unsure rgb(255, 255, 255)", read["inks"])
        self.assertIn("CIVVIS AI strategy · Scale of Cheating 0: plays with no bonus", read["titles"][0][1])
        self.assertIn("Playbook: ", read["titles"][0][1])
        self.assertIn("formerly HolyRoller", read["titles"][0][1])
        self.assertIn("Playbook: Prioritizes Campuses, industry, and Spaceports", read["titles"][1][1])
        self.assertNotIn("Playbook:", read["titles"][4][1])
        guide_text = self.dev.evaluate("document.querySelector('.fair-elo-guide').textContent")
        for former in ("HolyRoller", "TouristTrap", "ProdMaxxer", "MoonshotMaven", "ScoreToSettle"):
            self.assertIn(former, guide_text)
        self.assertIn("same rules, constraints, and fog-of-war information as a human player", guide_text)
        self.assertIn("Suggest Feature / Report Issue", guide_text)
        table_js = (BETA / "scoreboard" / "table.js").read_text(encoding="utf-8")
        self.assertIn("tally: ", table_js)
        self.assertIn("RunUpTheScore", table_js)
        self.assertIn("Scale of Cheating 0 (none)", read["titles"][3][2])
        self.assertIn("Real Strategy v2.3.1 makes no AI-only rules changes", read["titles"][3][2])
        # No star is no bonus: the cell says "(none)", a little faint
        # (operator 2026-12-13: "add a somewhat faint (none) to the scale of
        # cheating col for strategies that don't cheat"), and says so in a
        # number to a reader who is read the page.
        self.assertEqual(read["stars"], ["0"] * 9)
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
        self.assertEqual(read["titles"][1][3], "Lv 4 (Prince) CIVVIS MoonshotFactory 20261206 · 6P Continents, every victory on: 1590 ±160 (95% interval 1430–1750); "
                                               "won 20 of 260 official games in the last 30 days")
        self.assertEqual(read["titles"][4][4], "Lv 4 (Prince) Firaxis · 6P Continents, Diplomatic victory off: the baseline, held at 1000. "
                                               "CIVVIS won 10 of 10 official games against it in the last 30 days")
        self.assertIn('? "no games of this kind yet, so placed from its others: won " + count(x.wins) + " of " + count(x.games) + " official games"', FAIR_SCRIPT)
        self.assertIn("no official game leads to Lv 4 (Prince) yet", read["titles"][0][5])
        self.assertEqual(read["headTitles"][0], "6P Continents, every victory on: 100 official games in the last 30 days. Rank by this column")
        # The mods' games are among them, and it says so.
        self.assertEqual(read["sub"], "With the Diplomatic victory off, LeapOfFaith is clearly ahead of MoonshotFactory. "
                                      "The Firaxis AI at Lv 4 (Prince) is set at 1000. Ratings use 270 games in Civilization VI "
                                      "against the built-in AI and AI mods across difficulty levels in the last 30 days.")
        # Before it, which strategy leads the column it is ranked by, and
        # whether the games can tell: the medals cannot say, nor can the ±,
        # which is measured from Prince.
        lead = "(() => { const b = document.querySelector('[data-fair-sub] b'); return b && b.textContent; })()"
        self.assertEqual(self.dev.evaluate(lead), "With the Diplomatic victory off, LeapOfFaith is clearly ahead of MoonshotFactory.")
        self.assertTrue(read["titles"][1][4].endswith("\n170 behind LeapOfFaith: more than the 150 luck alone can make"), read["titles"][1][4])
        self.assertNotIn("behind", read["titles"][0][4])
        for column, says in (("continents6", "With every victory on, MoonshotFactory is rated highest of the CIVVIS strategies, but LeapOfFaith could be as strong."),
                             ("pangaea2_domination", None), ("continents6_no_diplo", "With the Diplomatic victory off, LeapOfFaith is clearly ahead of MoonshotFactory.")):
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
        margin, unrated = "± 95% margin of error, white if over 200", "– not rated there"
        self.assertEqual(read["key"], [margin, unrated])
        self.assertFalse(read["page_wide"])
        # Include centaur games checked: the centaur joins, named for Dev,
        # the Online turn of the handover and LeapOfFaith, and nobody else's
        # figure moves (they were placed as a person is).
        self.dev.evaluate("document.querySelector('[data-fair-check=centaur]').click()")
        centaurs = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((centaurs["title"], centaurs["scale"], centaurs["checks"]),
                         ("ELO Leaderboard: Civ 6 no-cheat AI", "Firaxis play · Scale of Cheating: no stars · centaur games included",
                          [["fair", True], ["cheat", False], ["centaur", True]]))
        # It stands second in the column the page ranks by, under
        # LeapOfFaith's 1710, and the players under it are a place down.
        self.assertEqual(centaurs["rows"], [read["rows"][0], ["is-centaur", "2", "Lv 4 (Prince) Centaur dev-54-leapoffaith Religion", none, dash, "≥1650 ±290", dash, dash],
                                            *[[row[0], str(int(row[1]) + 1) if row[1] else "", *row[2:]] for row in read["rows"][1:]]])
        self.assertIn("Centaur: a person opens, a CIVVIS AI strategy closes the game out", centaurs["titles"][1][1])
        self.assertIn("Dev to turn 54 (counted at Online speed), then LeapOfFaith", centaurs["titles"][1][1])
        self.assertIn("never beaten there, so it could be far higher", centaurs["titles"][1][4])
        self.assertEqual(centaurs["key"], [margin, "≥ unbeaten there, so it could be far higher", unrated])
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
            ["is-agent", "1", "Lv 6 (Emperor) CIVVIS LeapOfFaith Religion", "★★", dash], ["is-level", "2", "Lv 8 (Deity) Firaxis", "★★★★", "1470 ±165"],
            ["is-agent", "3", "Lv 4 (Prince) CIVVIS LeapOfFaith 20261208 Religion", none, "1570 ±170"], ["is-agent", "4", "Lv 4 (Prince) CIVVIS MoonshotFactory 20261206 Science", none, "1590 ±160"],
            ["is-mod", "5", "Lv 8 (Deity) Real Strategy v2.3.1", "★★★★", dash]])
        # A star a step (operator 2026-12-10: "lets use stars to denote
        # cheat level"), the cell saying its number as well; no step is
        # "(none)".
        self.assertEqual(both["stars"][:5], ["2", "4", "0", "0", "4"])
        self.assertEqual([row[3] for row in both["rows"]], ["★" * int(said) or none for said in both["stars"]])
        self.assertEqual(both["key"][-1], "★ one step of AI bonuses; the Firaxis AI has ★★★★ at Deity")
        self.assertEqual(len(both["rows"]), 9 + 4 + 1 + 5 + 5 + 4)
        self.assertIn("Scale of Cheating 2: plays with 2 steps of the AI bonuses Civilization VI hands its own AI over Prince",
                      both["titles"][0][1])
        # Both RHAI versions sit under Cheating at every level, one star over
        # the difficulty's own (1–5), and hovering the cheat stars cell
        # explains every mod's audited rules changes.
        rhai3 = [(row[2], row[3], title[2]) for row, title in zip(both["rows"], both["titles"])
                 if row[2].endswith(" RHAI v3.2.8")]
        self.assertEqual([(name, st) for name, st, _ in rhai3], [
            ("Lv 4 (Prince) RHAI v3.2.8", "★"),
            ("Lv 5 (King) RHAI v3.2.8", "★★"),
            ("Lv 6 (Emperor) RHAI v3.2.8", "★★★"),
            ("Lv 7 (Immortal) RHAI v3.2.8", "★★★★"),
            ("Lv 8 (Deity) RHAI v3.2.8", "★★★★★"),
        ])
        self.assertIn("RHAI v3.2.8 AI-only rules changes", rhai3[0][2])
        self.assertIn("free AA Guns per Spaceport", rhai3[0][2])
        rhai5 = [(row[2], row[3], title[2]) for row, title in zip(both["rows"], both["titles"])
                 if row[2].endswith(" RHAI v5.222 Beta")]
        self.assertEqual([(name, st) for name, st, _ in rhai5], [
            ("Lv 4 (Prince) RHAI v5.222 Beta", "★"),
            ("Lv 5 (King) RHAI v5.222 Beta", "★★"),
            ("Lv 6 (Emperor) RHAI v5.222 Beta", "★★★"),
            ("Lv 7 (Immortal) RHAI v5.222 Beta", "★★★★"),
            ("Lv 8 (Deity) RHAI v5.222 Beta", "★★★★★"),
        ])
        self.assertIn("Prince (0) + 1 mod step", rhai5[0][2])
        self.assertIn("Siege Move-and-Shoot", rhai5[0][2])
        self.assertIn("Deity (4)", rhai5[4][2])
        self.assertIn("RHAI v5.222 Beta Immortal cheats", rhai5[4][2])
        rs_deity = next(title[2] for row, title in zip(both["rows"], both["titles"])
                        if row[2] == "Lv 8 (Deity) Real Strategy v2.3.1")
        self.assertIn("Real Strategy v2.3.1 adds no extra AI-only rules changes", rs_deity)
        # Non-cheating unchecked: the cheating alone, still ranked by the
        # column the page opened on (the bonused strategy first there).
        self.dev.evaluate("document.querySelector('[data-fair-check=fair]').click()")
        cheats = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((cheats["title"], cheats["scale"], cheats["sorted"]),
                         ("ELO Leaderboard: Civ 6 AI", "Firaxis play · Scale of Cheating: ★ and up", ["continents6_no_diplo"]))
        self.assertEqual([row[:4] for row in cheats["rows"]][:4], [
            ["is-agent", "1", "Lv 6 (Emperor) CIVVIS LeapOfFaith Religion", "★★"], ["is-level", "2", "Lv 8 (Deity) Firaxis", "★★★★"],
            ["is-mod", "3", "Lv 8 (Deity) Real Strategy v2.3.1", "★★★★"], ["is-level", "4", "Lv 5 (King) Firaxis", "★"]])
        self.assertTrue(all(row[3] and set(row[3]) == {"★"} for row in cheats["rows"]))
        self.assertTrue(all(int(said) > 0 for said in cheats["stars"]))
        self.assertEqual(cheats["none"], [])
        # Another column's name ranks the table by it.
        self.dev.evaluate("document.querySelector('[data-fair-col=continents6] button').click()")
        pressed = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((pressed["sorted"], pressed["rows"][0][:5]), (["continents6"], ["is-level", "1", "Lv 8 (Deity) Firaxis", "★★★★", "1470 ±165"]))
        # Neither checked: no player is listed, and the page says how to list some.
        self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
        none = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((none["rows"], none["empty"], none["title"]), ([], True, "ELO Leaderboard: Civ 6 no-cheat AI"))
        self.assertNotIn("self-play figure", json.dumps(read, ensure_ascii=False))
        self.assertEqual(self.dev.console, [])

    def test_a_self_play_floor_is_not_said_to_be_unbeaten(self):
        # Until 2026-12-23 Home said of LeapOfFaith "won 200 of 386 self-play
        # tables; never beaten there, so at least this": it was a floor
        # because Lv 4 Prince had won no table, not for losing none.
        for page in PAGES:
            firaxis = self.scored("floors", page=page)
            self.assertFalse([mark for mark in firaxis["key"] if "Prince won no table" in mark], page)
            self.dev.evaluate("document.querySelector('[data-fair-play=self]').click()")
            read = self.dev.evaluate(self.FAIR_READ)
            self.assertEqual(read["rows"][0], ["is-agent", "1", "Lv 4 (Prince) CIVVIS LeapOfFaith 20261127 Religion", self.NONE, "1920 ±30", "≥1837 ±30", "≥1837 ±30", self.DASH])
            self.assertEqual(read["titles"][0][4], "Lv 4 (Prince) CIVVIS LeapOfFaith 20261127 · 6P Continents, Diplomatic victory off, CIVVIS self-play: ≥1837; won 250 of 400 "
                                                   "self-play tables; Lv 4 (Prince) won none there, so it could be far higher")
            self.assertEqual(read["key"], ["± 95% margin of error, white if over 200", "≥ Lv 4 (Prince) won no table there, so it could be far higher",
                                           "≤ has not won there yet, so it could be far lower", "– not rated there"])
            self.assertNotIn("beaten there", json.dumps(read["titles"], ensure_ascii=False))
            self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
            cheating = self.dev.evaluate(self.FAIR_READ)
            [deity_i] = [i for i, row in enumerate(cheating["rows"]) if row[2] == "Lv 8 (Deity) Firaxis"]
            self.assertEqual(cheating["titles"][deity_i][4],
                             "Lv 8 (Deity) Firaxis · 6P Continents, Diplomatic victory off, CIVVIS self-play: ≥2150; "
                             "the simulator’s stand-in for it, a CIVVIS agent with Deity’s handicap; Lv 4 (Prince) won none there, so it could be far higher")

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
            ["is-agent", "1", "Lv 4 (Prince) CIVVIS LeapOfFaith 20261127 Religion", none, "1920 ±30", "1837 ±30", "1837 ±30", dash],
            ["is-agent", "2", "Lv 4 (Prince) CIVVIS JackOfAllTrades 20261127 Balanced", none, "1412 ±29", "1351 ±29", "1351 ±29", dash],
            ["is-level", "3", "Lv 4 (Prince) Firaxis", none, "1000 base", "1000 base", "1000 base", dash],
            ["is-agent", "", "Lv 4 (Prince) CIVVIS MoonshotFactory Science", none, dash, dash, dash, dash],
            ["is-agent", "", "Lv 4 (Prince) CIVVIS SiegeTheDay Domination", none, dash, dash, dash, dash],
            ["is-person", "", "Lv 4 (Prince) Human Dev", none, dash, dash, dash, dash],
            ["is-mod", "", "Lv 4 (Prince) Real Strategy v2.3.1", none, dash, dash, dash, dash],
            ["is-mod", "", "Lv 4 (Prince) RHAI v3.2.8 Fair", none, dash, dash, dash, dash],
            ["is-mod", "", "Lv 4 (Prince) RHAI v5.222 Fair", none, dash, dash, dash, dash]])
        # The same rows as Firaxis play, in its own order, each CIVVIS
        # strategy at the version this play last rated.
        unversioned = lambda rows: sorted(re.sub(r" \d{8}\b", "", row[2]) for row in rows)
        self.assertEqual(unversioned(read["rows"]), unversioned(firaxis["rows"]))
        # Every self-play margin is ±30 or under, on 400 tables: none is
        # over 200, so none is white.
        self.assertEqual([[at for at, wide in enumerate(row) if wide] for row in read["wide"]], [[]] * 9)
        self.assertEqual(read["titles"][0][3], "Lv 4 (Prince) CIVVIS LeapOfFaith 20261127 · 6P Continents, every victory on, CIVVIS self-play: 1920 ±30 "
                                               "(95% interval 1890–1950); won 250 of 400 self-play tables")
        self.assertEqual(read["titles"][0][5], "Lv 4 (Prince) CIVVIS LeapOfFaith 20261127 · 6P Continents, Diplomatic and Religious victories off, CIVVIS self-play: 1837 "
                                               "±30 (95% interval 1807–1867); won 250 of 400 self-play tables (read at the 6P Continents, "
                                               "Diplomatic victory off self-play fit, the nearest one played)")
        self.assertEqual(read["titles"][2][3], "Lv 4 (Prince) Firaxis · 6P Continents, every victory on, CIVVIS self-play: the simulator’s "
                                               "stand-in for it, a CIVVIS agent with Prince’s handicap, held at 1000: the baseline every other "
                                               "figure is measured from")
        self.assertEqual(read["titles"][5][4], "Lv 4 (Prince) Human Dev · 6P Continents, Diplomatic victory off, CIVVIS self-play: plays no CIVVIS self-play")
        self.assertEqual(read["titles"][3][3], "Lv 4 (Prince) CIVVIS MoonshotFactory · 6P Continents, every victory on, CIVVIS self-play: not rated there yet")
        self.assertEqual(read["headTitles"], [
            "6P Continents, every victory on: CIVVIS self-play, 480 simulator tables of 6 players. Rank by this column",
            "6P Continents, Diplomatic victory off: CIVVIS self-play, 480 simulator tables of 6 players. Rank by this column",
            "6P Continents, Diplomatic and Religious victories off: CIVVIS self-play, 480 simulator tables of 6 players, read at the "
            "6P Continents, Diplomatic victory off fit, the nearest one played. Rank by this column",
            "2P Pangaea duel, Domination or Score only: no CIVVIS self-play fit yet"])
        self.assertEqual(read["sub"], "The stand-in for the Firaxis AI at Lv 4 (Prince) is set at 1000. Across 960 simulated games, "
                                      "CIVVIS uses each difficulty’s bonuses to model the Firaxis AI. Only the strategies Civilization VI can test "
                                      "are listed. 6P Continents · No Diplo or Religion uses ratings from the closest setup tested, "
                                      "6P Continents, Diplomatic victory off.")
        self.assertEqual(read["key"], ["± 95% margin of error, white if over 200", "– not rated there"])
        # The checks keep working in self-play: Cheating lists the levels
        # over Prince, none with a stand-in at these setups, and the title
        # swaps.
        self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
        cheating = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((cheating["title"], cheating["scale"]), ("ELO Leaderboard: Civ 6 AI", "CIVVIS self-play · non-cheating and cheating"))
        # Not the strategy with bonuses, which only Firaxis play has rated.
        self.assertEqual(len(cheating["rows"]), 9 + 4 + 5 + 5 + 4)
        self.assertNotIn("Lv 6 (Emperor) CIVVIS LeapOfFaith Religion", [row[2] for row in cheating["rows"]])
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
                         (["firaxis"], ["continents6"], ["is-agent", "1", "Lv 4 (Prince) CIVVIS MoonshotFactory 20261206 Science", self.NONE, "1590 ±160"]))
        self.assertTrue(all(row[5] == self.DASH for row in read["rows"]))
        self.dev.evaluate("""document.querySelector('[data-fair-col=pangaea2_domination] button').click();
          document.querySelector('[data-fair-play=self]').click()""")
        moved = self.dev.evaluate(self.FAIR_READ)
        self.assertEqual((moved["play"], moved["sorted"], moved["rows"][0][:5]),
                         (["self"], ["continents6"], ["is-agent", "1", "Lv 4 (Prince) CIVVIS LeapOfFaith 20261127 Religion", self.NONE, "1920 ±30"]))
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
        self.assertEqual((phone["figures"], phone["names"], phone["rows"]), (True, True, 9), phone)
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

    def test_pointing_at_a_row_lights_it_from_end_to_end(self):
        self.scored(page="elo")
        at = self.dev.evaluate("""(() => { const cell = document.querySelectorAll('.fair-elo tbody tr')[1].children[1];
          cell.scrollIntoView({block: 'center'});
          const r = cell.getBoundingClientRect(); return [Math.round(r.left + r.width / 2), Math.round(r.top + r.height / 2)]; })()""")
        self.dev.call("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": at[0], "y": at[1]})
        lit = None
        deadline = time.time() + 5
        while time.time() < deadline:
            lit = self.dev.evaluate("""[...document.querySelectorAll('.fair-elo tbody tr')].map(row =>
              [...row.children].filter(cell => !cell.classList.contains('is-sorted')).every(cell => getComputedStyle(cell).boxShadow !== 'none'))""")
            if lit[1]:
                break
            time.sleep(0.1)
        self.assertEqual(lit, [False, True] + [False] * 7)
        self.assertEqual(self.dev.console, [])

    def test_every_page_draws_the_same_table(self):
        # Operator 2026-12-23: "sync/link the 2 so there is no drift" (and of
        # Tournaments, 2026-12-13: "change the elo table in tournaments to be
        # a copy of the elo table on home/"). From the same record the three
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
        for page in PAGES:
            opened = self.scored(page=page)
            self.dev.evaluate(presses)
            read[page] = (opened, self.dev.evaluate(self.FAIR_READ))
        home = read["home"]
        for at, when in enumerate(("as it opens", "after the presses")):
            for page, drawn in read.items():
                self.assertEqual({key: drawn[at][key] for key in same}, {key: home[at][key] for key in same}, (page, when))
                self.assertFalse(drawn[at]["hidden"], (page, when))
        self.assertEqual((home[0]["sorted"], home[0]["title"], len(home[0]["rows"])), (["continents6_no_diplo"], "ELO Leaderboard: Civ 6 no-cheat AI", 9))
        self.assertEqual((home[1]["sorted"], home[1]["title"], home[1]["play"], len(home[1]["rows"])),
                         (["continents6"], "ELO Leaderboard: Civ 6 AI", ["self"], 9 + 4 + 5 + 5 + 4 + 1))
        self.assertEqual({page: drawn[0]["named"] for page, drawn in read.items()},
                         {"home": "home-elo-title", "tournaments": "tour-elo-title", "elo": "elo-leaderboard-title"})
        self.assertEqual(self.dev.console, [])

    def test_the_four_columns_stand_side_by_side_wherever_a_card_has_the_room(self):
        # Operator 2026-12-13: "change the elo table in tournaments to be a
        # copy of the elo table on home/". The copy stands in a narrower
        # column than Home's page gives the table, 690px on a 1280px laptop,
        # so a card narrower than the table's one line lets a column's name
        # take more lines, and the cells a little less padding: the four
        # kinds of game are all in sight with nothing to scroll, on a laptop
        # and on a tablet, on every page.
        fits = """(() => { const pane = document.querySelector('.fair-elo-scroll'), head = document.querySelector('.fair-elo-table thead th button');
          return [pane.scrollWidth <= pane.clientWidth, document.documentElement.scrollWidth <= innerWidth,
            Math.round(head.getBoundingClientRect().height), Math.round(document.querySelector('.fair-elo').getBoundingClientRect().width)]; })()"""
        # Home and ELO Rankings here; Tournaments' own test lays its page out
        # (`beta/tournaments_page_test.py`).
        for page, width in ((page, width) for page in ("home", "elo") for width in (1100, 1000, 768)):
            with self.subTest(page=page, width=width):
                self.scored("full", width, page)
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
        for page, width in ((page, width) for page in ("home", "elo") for width in (740, 720, 640, 430, 390, 360)):
            with self.subTest(page=page, width=width):
                self.scored("full", width, page)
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

    def test_dev_gets_no_medal_when_first_and_gold_goes_to_first_ai_model(self):
        # Operator 2026-12-14: "no medal for dev ranking if dev is first. give
        # gold to the first ai model". When Dev sits first, Dev
        # carries a faint dash and no medal, and Gold/Silver/Bronze start at the
        # first AI model; when Dev is not first, the podium stays 1, 2, 3.
        read_fair_medals = """[...document.querySelectorAll('.fair-elo tbody tr')].map(row => {
          const cell = row.cells[0], m = cell.querySelector('.fair-elo-medal');
          return [row.className, row.cells[1].textContent.trim(), cell.textContent.trim(),
            m ? m.className : null, cell.title];
        })"""
        for page in PAGES:
            self.scored("dev_first", 1280, page)
            self.assertEqual(self.dev.evaluate(read_fair_medals)[:5], [
                ["is-person", "Lv 4 (Prince) Human Dev", self.DASH, None, "No medal while first; gold goes to the first AI model"],
                ["is-agent", "Lv 4 (Prince) CIVVIS LeapOfFaith 20261208 Religion", "1", "fair-elo-medal is-gold", "Gold medal"],
                ["is-agent", "Lv 4 (Prince) CIVVIS MoonshotFactory 20261206 Science", "2", "fair-elo-medal is-silver", "Silver medal"],
                ["is-mod", "Lv 4 (Prince) Real Strategy v2.3.1", "3", "fair-elo-medal is-bronze", "Bronze medal"],
                ["is-level", "Lv 4 (Prince) Firaxis", "4", None, ""],
            ], page)
        # With Cheating checked on Home, Dev still leads unmedaled and the top
        # three AI models (including Firaxis AI Deity) receive Gold, Silver, Bronze.
        self.scored("dev_first", 1280, "home")
        self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
        self.assertEqual(self.dev.evaluate(read_fair_medals)[:5], [
            ["is-person", "Lv 4 (Prince) Human Dev", self.DASH, None, "No medal while first; gold goes to the first AI model"],
            ["is-agent", "Lv 6 (Emperor) CIVVIS LeapOfFaith Religion", "1", "fair-elo-medal is-gold", "Gold medal"],
            ["is-level", "Lv 8 (Deity) Firaxis", "2", "fair-elo-medal is-silver", "Silver medal"],
            ["is-agent", "Lv 4 (Prince) CIVVIS LeapOfFaith 20261208 Religion", "3", "fair-elo-medal is-bronze", "Bronze medal"],
            ["is-agent", "Lv 4 (Prince) CIVVIS MoonshotFactory 20261206 Science", "4", None, ""],
        ])
        self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
        # With Include centaur games checked and a centaur sitting between Dev
        # and LeapOfFaith, Gold still skips to the first AI model.
        self.dev.evaluate("document.querySelector('[data-fair-check=centaur]').click()")
        self.assertEqual(self.dev.evaluate(read_fair_medals)[:6], [
            ["is-person", "Lv 4 (Prince) Human Dev", self.DASH, None, "No medal while first; gold goes to the first AI model"],
            ["is-centaur", "Lv 4 (Prince) Centaur dev-54-leapoffaith Religion", self.DASH, None, "No medal before the first AI model"],
            ["is-agent", "Lv 4 (Prince) CIVVIS LeapOfFaith 20261208 Religion", "1", "fair-elo-medal is-gold", "Gold medal"],
            ["is-agent", "Lv 4 (Prince) CIVVIS MoonshotFactory 20261206 Science", "2", "fair-elo-medal is-silver", "Silver medal"],
            ["is-mod", "Lv 4 (Prince) Real Strategy v2.3.1", "3", "fair-elo-medal is-bronze", "Bronze medal"],
            ["is-level", "Lv 4 (Prince) Firaxis", "4", None, ""],
        ])
        self.dev.evaluate("document.querySelector('[data-fair-check=centaur]').click()")
        # Sorting by a column where Dev is not first keeps normal 1, 2, 3 medals.
        self.dev.evaluate("document.querySelector('[data-fair-col=continents6] button').click()")
        self.assertEqual(self.dev.evaluate(read_fair_medals)[:4], [
            ["is-agent", "Lv 4 (Prince) CIVVIS MoonshotFactory 20261206 Science", "1", "fair-elo-medal is-gold", "Gold medal"],
            ["is-agent", "Lv 4 (Prince) CIVVIS LeapOfFaith 20261208 Religion", "2", "fair-elo-medal is-silver", "Silver medal"],
            ["is-person", "Lv 4 (Prince) Human Dev", "3", "fair-elo-medal is-bronze", "Bronze medal"],
            ["is-level", "Lv 4 (Prince) Firaxis", "4", None, ""],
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

    LEVELS = """(() => {
      const box = document.querySelector('[data-fair-levels]');
      return {hidden: box.hidden || !box.offsetHeight, names: [...box.querySelectorAll('label')].map(l => l.textContent.trim()),
              on: [...box.querySelectorAll('input')].filter(i => i.checked).map(i => i.dataset.fairLevel),
              titles: [...box.querySelectorAll('label')].map(l => l.title),
              fits: box.scrollWidth <= box.clientWidth && [...box.children].every(l => l.getBoundingClientRect().right <= innerWidth)};
    })()"""

    def toggle(self, *checks: str) -> dict:
        """Click each check, a kind of player's or a level's, and read the table."""
        for check in checks:
            kind = "level" if check.isdigit() else "check"
            self.dev.evaluate("document.querySelector('[data-fair-%s=\"%s\"]').click()" % (kind, check))
        return self.dev.evaluate(self.FAIR_READ)

    def test_cheating_opens_a_check_for_each_level(self):
        # Operator 2026-12-30: "we should also allow users to select the cheat
        # levels they want to include, when cheating filter is selected. they
        # can include Lv4 (prince) through lv 8 (deity). and check or uncheck
        # any of them. these checking options can just pop up if cheating is
        # selected on civvis.ai".
        every = ["Lv 4 (Prince)", "Lv 5 (King)", "Lv 6 (Emperor)", "Lv 7 (Immortal)", "Lv 8 (Deity)"]
        level = lambda row: re.match(r"Lv (\d+)", row[2])[1]  # noqa: E731
        for page in PAGES:
            opened = self.scored(page=page)
            self.assertTrue(self.dev.evaluate(self.LEVELS)["hidden"], page)
            both = self.toggle("cheat")
            shown = self.dev.evaluate(self.LEVELS)
            self.assertEqual((shown["hidden"], shown["names"], shown["on"], shown["fits"]), (False, every, list("45678"), True), page)
            self.assertIn("Players at Prince that still have AI bonuses of their own, such as RomanHoliday\u2019s AI Rework (RHAI)", shown["titles"][0])
            self.assertTrue(shown["titles"][4].startswith("Deity (4 steps): +40% Science/Culture/Faith"), shown["titles"][4])
            fair_rhai_tips = self.dev.evaluate(
                "[...document.querySelectorAll('.fair-elo-table tbody tr[data-mod] td.is-ident')]"
                ".filter((td) => td.textContent.includes('RHAI') && td.textContent.includes('Fair'))"
                ".map((td) => td.title)"
            )
            self.assertTrue(fair_rhai_tips, page)
            for tip in fair_rhai_tips:
                self.assertIn("Fair variant: AI-only bonuses removed", tip)
            # Unchecked, a level takes its players with bonuses off the table
            # and nobody else: Prince's keep the ones who have none.
            without = self.toggle("4", "7")
            self.assertEqual([row[2] for row in without["rows"]],
                             [row[2] for row in both["rows"] if row[3] == self.NONE or level(row) in "568"], page)
            self.assertEqual((without["title"], without["scale"]),
                             ("ELO Leaderboard: Civ 6 AI", "Firaxis play · non-cheating and cheating at Lv 5, Lv 6 and Lv 8"))
            # One level by itself, the strategies with bonuses among it.
            alone = self.toggle("fair", "5", "8")
            self.assertEqual({level(row) for row in alone["rows"]}, {"6"})
            self.assertEqual(alone["rows"][0][:4], ["is-agent", "1", "Lv 6 (Emperor) CIVVIS LeapOfFaith Religion", "★★"])
            self.assertEqual(alone["scale"], "Firaxis play · cheating at Lv 6")
            # No level: the page says what to check, and names no cheating table.
            none = self.toggle("6")
            says = "document.querySelector('[data-fair-empty-says]').textContent"
            self.assertEqual((none["rows"], none["empty"], none["title"]), ([], True, "ELO Leaderboard: Civ 6 no-cheat AI"))
            self.assertEqual(self.dev.evaluate(says), "Check a cheating level to list players.")
            self.assertEqual(self.toggle("fair")["rows"], opened["rows"])
            # The levels picked are kept while Cheating is off, and hidden.
            self.toggle("8", "cheat")
            self.assertTrue(self.dev.evaluate(self.LEVELS)["hidden"])
            again = self.toggle("cheat")
            self.assertEqual(self.dev.evaluate(self.LEVELS)["on"], ["8"])
            self.assertEqual({level(row) for row in again["rows"] if row[3] != self.NONE}, {"8"})
            # The offer to compare with King to Deity lists all of them again.
            self.toggle("cheat")
            self.dev.evaluate("document.querySelector('[data-fair-show-cheat]').click()")
            self.assertEqual(self.dev.evaluate(self.FAIR_READ)["rows"], both["rows"])
            self.assertEqual(self.dev.evaluate(self.LEVELS)["on"], list("45678"))
            self.assertEqual(self.dev.console, [])
        # On a phone the checks take the lines they need and widen nothing.
        self.scored(width=360)
        self.toggle("cheat")
        narrow = self.dev.evaluate(self.LEVELS)
        self.assertEqual((narrow["hidden"], narrow["fits"]), (False, True))
        self.assertFalse(self.dev.evaluate(self.FAIR_READ)["page_wide"])

    def test_self_play_ranks_a_strategy_with_bonuses_and_counts_the_games_behind_it(self):
        # Operator 2026-12-30: "we should test and rank our top CIVVIS
        # strategies at higher cheat levels too".
        self.scored("bonuses")
        self.dev.evaluate("document.querySelector('[data-fair-play=self]').click()")
        games = lambda read: re.search(r"Across ([\d,]+) simulated", read["sub"])[1]  # noqa: E731
        self.assertEqual(games(self.dev.evaluate(self.FAIR_READ)), "960")
        self.assertNotIn("rate boosted CIVVIS strategies", self.dev.evaluate(self.FAIR_READ)["sub"])
        listed = self.toggle("cheat")
        self.assertEqual((listed["rows"][0][1:3], games(listed)), (["1", "Lv 6 (Emperor) CIVVIS LeapOfFaith Religion"], "2,160"))
        self.assertIn("rate boosted CIVVIS strategies (matching Advanced Setup → CIVVIS bonuses in the Steam mod)", listed["sub"])
        # With Prince's level alone nothing on the table comes from them.
        prince_only = self.toggle("5", "6", "7", "8")
        self.assertEqual(games(prince_only), "960")
        self.assertNotIn("rate boosted CIVVIS strategies", prince_only["sub"])
        self.assertEqual(self.dev.console, [])

    def test_a_level_past_deity_gets_a_check_once_a_player_there_is_rated(self):
        record = elo_record()
        board = record["scoreboard"]
        holy = next(r for r in board["rows"] if r["kind"] == "agent" and r["cheat"] == 2)
        board["rows"].append({**holy, "cheat": 6, "player": "Lv 10 (Deity+2) CIVVIS LeapOfFaith"})
        path = self.stage / "home-past.html"
        path.write_text(elo_page.fill(PAGES["home"], record), encoding="utf-8")
        self.pages["home", "past"] = path.as_uri()
        self.scored("past")
        self.toggle("cheat")
        self.assertEqual(self.dev.evaluate(self.LEVELS)["names"][5:], ["Lv 10 (Deity+2)"])
        self.assertIn("Lv 10 (Deity+2) CIVVIS LeapOfFaith Religion", [row[2] for row in self.dev.evaluate(self.FAIR_READ)["rows"]])
        self.assertNotIn("Lv 10 (Deity+2) CIVVIS LeapOfFaith Religion", [row[2] for row in self.toggle("10")["rows"]])

    def test_bonus_comparison_hint_shows_until_cheating_is_checked(self):
        for page in PAGES:
            self.scored("dev_first", 1280, page)
            before = self.dev.evaluate("""(() => {
              const hint = document.querySelector('[data-fair-cheat-hint]');
              const btn = document.querySelector('[data-fair-show-cheat]');
              return {hidden: hint.hidden, text: btn.textContent};
            })()""")
            self.assertFalse(before["hidden"], page)
            self.assertEqual(before["text"], "Compare with King–Deity Firaxis AI & AI mods (★+) →", page)
            self.dev.evaluate("document.querySelector('[data-fair-play=self]').click()")
            self.assertTrue(self.dev.evaluate("document.querySelector('[data-fair-cheat-hint]').hidden"), page)
            self.dev.evaluate("document.querySelector('[data-fair-play=firaxis]').click()")
            self.dev.evaluate("document.querySelector('[data-fair-show-cheat]').click()")
            after = self.dev.evaluate("""(() => ({
              hintHidden: document.querySelector('[data-fair-cheat-hint]').hidden,
              fair: document.querySelector('[data-fair-check=fair]').checked,
              cheat: document.querySelector('[data-fair-check=cheat]').checked,
              hasDeity: [...document.querySelectorAll('.fair-elo tbody tr')].some(r => r.textContent.includes('Lv 8 (Deity) Firaxis')),
            }))()""")
            self.assertEqual(after, {"hintHidden": True, "fair": True, "cheat": True, "hasDeity": True}, page)
            self.dev.evaluate("document.querySelector('[data-fair-check=cheat]').click()")
            self.assertFalse(self.dev.evaluate("document.querySelector('[data-fair-cheat-hint]').hidden"), page)
        self.scored("hotseat", 1280, "home")
        self.assertEqual(
            self.dev.evaluate("document.querySelector('[data-fair-show-cheat]').textContent"),
            "Compare with King–Deity Firaxis AI & RHAI (★+) →")
        self.assertIn("RomanHoliday’s AI Rework (RHAI)", self.dev.evaluate("document.querySelector('[data-fair-show-cheat]').title"))
        self.assertIn("RomanHoliday’s AI Rework (RHAI)", self.dev.evaluate("document.querySelector('[data-fair-cheat]').title"))
        self.assertIn("plain-English guide", self.dev.evaluate("document.querySelector('.fair-elo-guide > summary').title"))
        self.assertIn("Hot Seat results", self.dev.evaluate("document.querySelector('[data-fair-hotseat] > summary').title"))
        self.assertIn("Sort the leaderboard", self.dev.evaluate("document.querySelector('[data-fair-hotseat] button').title"))
        self.assertIn("RomanHoliday’s AI Rework (RHAI)", self.dev.evaluate("document.querySelector('.fair-elo-guide').textContent"))
        self.dev.evaluate("document.querySelector('[data-fair-show-cheat]').click()")
        rhai_tips = self.dev.evaluate("""(() => {
          const row = [...document.querySelectorAll('.fair-elo tbody tr')].find(r => r.textContent.includes('RHAI'));
          return row ? [row.querySelector('td.is-ident').title, row.querySelector('td.is-cheat').title] : [];
        })()""")
        self.assertEqual(len(rhai_tips), 2)
        self.assertIn("RHAI = RomanHoliday’s AI Rework.", rhai_tips[0])
        self.assertIn("RHAI = RomanHoliday’s AI Rework.", rhai_tips[1])
        self.scored("floors", 1280, "home")
        self.dev.evaluate("document.querySelector('[data-fair-play=self]').click()")
        self.assertEqual(
            self.dev.evaluate("document.querySelector('[data-fair-show-cheat]').textContent"),
            "Compare with King–Deity Firaxis stand-ins (★+) →")
        self.assertIn("Firaxis stand-ins", self.dev.evaluate("document.querySelector('[data-fair-show-cheat]').title"))
        self.scored("bonuses", 1280, "home")
        self.dev.evaluate("document.querySelector('[data-fair-play=self]').click()")
        self.assertEqual(
            self.dev.evaluate("document.querySelector('[data-fair-show-cheat]').textContent"),
            "Compare with King–Deity CIVVIS & Firaxis stand-ins (★+) →")
        self.assertIn("King–Deity CIVVIS strategies", self.dev.evaluate("document.querySelector('[data-fair-show-cheat]').title"))
        self.assertEqual(self.dev.console, [])


if __name__ == "__main__":
    unittest.main()
