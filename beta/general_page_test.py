#!/usr/bin/env python3
"""The week's two counts on Home and their charts on General: the record is
counted off the run ledger's lines and the self-play reports, and both pages
draw it.

Three kinds of check. The first count lines and reports made here, as of a
moment made here, so a window's edge is where the module says it is. The
second hold the two pages, the script that publishes them and the
repository's own reports to what the module says of them: the slot each page
carries, where Home puts the figures, and that the self-play games are the
Tournaments page's own count. The last class opens both pages in a browser,
filled with a record made here, and reads them as they are drawn. Set
`CIVVIS_TEST_CHROME` to run it with a particular browser binary.
"""

from __future__ import annotations

import contextlib
import datetime
import io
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

import general_page
import home_rankings
import self_play_page
from verify import Devtools, find_chrome, free_port, fresh_profile, tether

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
HOME = (BETA / "landing.html").read_text(encoding="utf-8")
PAGE = (BETA / "general.html").read_text(encoding="utf-8")
PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")

UTC = datetime.timezone.utc
#: The moment every record here is read at.
TO = datetime.datetime(2026, 12, 12, 4, 50, tzinfo=UTC)


def ago(**back) -> datetime.datetime:
    return TO - datetime.timedelta(**back)


def run(game: str, at: datetime.datetime, outcome: str = "rival_victory", tag: str | None = None) -> dict:
    """One line of the ledger: a run of `game` recorded at `at`."""
    return {"game": game, "tag": tag or game, "outcome": outcome, "utc": at.strftime("%Y-%m-%dT%H:%M:%SZ")}


def report(games: int, **more) -> dict:
    """A self-play tournament's report of `games` six-player games."""
    profile = {"players": 6, "map": "continents", "turns": 250, "design": "independent", "genes": ["a", "b"]}
    return {"kind": "gene_screen_analysis", "games": games, "seats": 6 * games, "profile": profile, **more}


def timed(games: int, began: datetime.datetime, hours: float) -> dict:
    """A continuous batch that says when it began and how long it played."""
    return report(games, continuous_batch_timing={"started_at": began.strftime("%Y-%m-%dT%H:%M:%SZ"), "elapsed_seconds": 3600 * hours})


class Counted(unittest.TestCase):
    def test_a_game_counts_once_by_its_best_run_at_the_moment_that_run_was_recorded(self):
        rows = [
            # Stopped, then reloaded from its autosave and lost: one game,
            # ended when the reload did.
            run("civvis-a", ago(hours=30), "unfinished"),
            run("civvis-a", ago(hours=20), "defeat", tag="civvis-a-cont1"),
            # Never reached a result: not a game.
            run("civvis-b", ago(hours=10), "unfinished"),
            run("civvis-c", ago(hours=5), "win"),
            # A line that is no run of a game, and one with an ending nobody knows.
            {"utc": "2026-12-11T00:00:00Z", "outcome": "win"},
            run("civvis-d", ago(hours=4), "postponed"),
        ]
        games = general_page.firaxis_games(rows)
        self.assertEqual(games, [(ago(hours=20), 1), (ago(hours=5), 1)])

    def test_the_games_are_the_ones_a_tournament_of_every_game_would_count(self):
        # The module says its rule is `home_rankings.tournament_series`'s:
        # held here, so the two cannot come apart unnoticed.
        rows = [
            run("civvis-a", ago(hours=30), "unfinished"), run("civvis-a", ago(hours=20), "defeat", tag="civvis-a-cont1"),
            run("civvis-b", ago(hours=10), "unfinished"), run("civvis-c", ago(hours=5), "win"),
            run("civvis-d", ago(hours=3), "abandoned"), run("civvis-e", ago(hours=2), "rival_victory"),
        ]
        series = home_rankings.tournament_series(rows, [{"start": "", "indefinite": True}], detail=True)
        played = [ending["utc"] for one in series for _, ending in one["played"]]
        counted = [at.strftime("%Y-%m-%dT%H:%M:%SZ") for at, _ in general_page.firaxis_games(rows)]
        self.assertEqual(sorted(counted), sorted(played))
        self.assertEqual(len(counted), 4)

    def test_the_week_is_seven_days_of_24_hours_back_from_the_moment_it_is_read(self):
        second = datetime.timedelta(seconds=1)
        games = [
            (TO, 1),                              # this moment: the week's
            (ago(days=7) + second, 10),           # a second inside the week
            (ago(days=7), 100),                   # the week's edge: the week before's
            (ago(days=14) + second, 1000),        # a second inside the week before
            (ago(days=14), 10000),                # before both
            (TO + second, 100000),                # after the record was read: not counted
        ]
        part = general_page.kind(games, TO)
        self.assertEqual((part["week"], part["prior"], part["total"], part["undated"]), (11, 1100, 11111, 0))
        self.assertEqual(general_page.SPAN, 7)

    def test_the_days_run_from_the_first_game_to_the_day_it_is_read_with_the_empty_ones(self):
        part = general_page.kind([(ago(days=3, hours=6), 2), (ago(days=3, hours=5), 1), (ago(hours=1), 5)], TO)
        self.assertEqual(part["from"], "2026-12-08")
        self.assertEqual(part["daily"], [3, 0, 0, 0, 5])
        self.assertEqual(sum(part["daily"]), part["total"])
        # A game of the day before, an hour ago, is on its own UTC day.
        part = general_page.kind([(TO.replace(hour=0, minute=30), 1), (TO.replace(hour=0, minute=30) - datetime.timedelta(hours=1), 1)], TO)
        self.assertEqual((part["from"], part["daily"]), ("2026-12-11", [1, 1]))

    def test_a_self_play_tournament_counts_when_it_ended(self):
        day = datetime.datetime(2026, 12, 1, tzinfo=UTC)
        found = [
            # Began and played 30 hours: over two midnights, counted on the third day.
            ("2026-12-11-standard-continuous-600-total-seats-20261201T200000Z-aaaa.json", timed(100, day.replace(hour=20), 30)),
            # Says only when it began, in its name.
            ("2026-12-11-standard-continuous-60-total-seats-20261203T120000Z-bbbb.json", report(10)),
            # Says only the day it was reported: by the end of that day.
            ("2026-12-05-some-probe.json", report(7)),
            # Reported on the day the record is read: by now.
            ("2026-12-12-another-probe.json", report(3)),
            # Says no day at all: in the total and on no day.
            ("a-probe-noharm.json", report(5)),
            # Reported after the record was read: not counted.
            ("2026-12-13-tomorrow.json", report(1000)),
        ]
        games = general_page.self_play_games(found, TO)
        self.assertEqual(games, [
            (datetime.datetime(2026, 12, 3, 2, tzinfo=UTC), 100),
            (datetime.datetime(2026, 12, 3, 12, tzinfo=UTC), 10),
            (datetime.datetime(2026, 12, 5, 23, 59, 59, tzinfo=UTC), 7),
            (TO, 3),
            (None, 5),
            (datetime.datetime(2026, 12, 13, tzinfo=UTC), 1000),
        ])
        part = general_page.kind(games, TO)
        self.assertEqual((part["from"], part["daily"]), ("2026-12-03", [110, 0, 7, 0, 0, 0, 0, 0, 0, 3]))
        # The 5th's games ended a second before the 6th: under seven days
        # of 24 hours before 04:50 on the 12th, so the week's.
        self.assertEqual((part["week"], part["prior"], part["total"], part["undated"]), (10, 110, 125, 5))

    def test_no_game_is_no_kind_and_neither_kind_is_no_record(self):
        self.assertIsNone(general_page.kind([], TO))
        self.assertIsNone(general_page.record(None, None, TO))
        self.assertIsNone(general_page.record([], [], TO))
        only = general_page.record([run("civvis-a", ago(hours=1), "win")], None, TO)
        self.assertEqual((only["to"], only["span"], only["self_play"]), ("2026-12-12T04:50:00Z", 7, None))
        self.assertEqual(only["firaxis"], {"week": 1, "prior": 0, "total": 1, "undated": 0, "from": "2026-12-12", "daily": [1]})
        # Tournaments that say no day are counted and set on none.
        undated = general_page.record(None, [("a-probe.json", report(4))], TO)["self_play"]
        self.assertEqual(undated, {"week": 0, "prior": 0, "total": 4, "undated": 4, "from": None, "daily": []})

    def test_the_tree_is_read_and_what_cannot_be_is_left_out(self):
        with tempfile.TemporaryDirectory(prefix="civvis-general-") as stage:
            tree = pathlib.Path(stage)
            # No clone, so no ledger; and no reports: no record.
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertIsNone(general_page.general(tree, TO))
            reports = tree / "docs" / "gene_screens"
            reports.mkdir(parents=True)
            (reports / "2026-12-10-a-screen.json").write_text(json.dumps(report(40)), encoding="utf-8")
            (reports / "2026-12-10-not-a-report.json").write_text(json.dumps({"kind": "something else"}), encoding="utf-8")
            (reports / "2026-12-10-broken.json").write_text("{", encoding="utf-8")
            with contextlib.redirect_stderr(io.StringIO()):
                data = general_page.general(tree, TO)
            self.assertIsNone(data["firaxis"])
            self.assertEqual((data["self_play"]["week"], data["self_play"]["total"], data["self_play"]["from"]), (40, 40, "2026-12-10"))


class Slot(unittest.TestCase):
    def test_both_pages_have_the_slot_once_and_only_the_slot_changes(self):
        empty = '<script type="application/json" id="general-data">null</script>'
        data = general_page.record([run("civvis-a", ago(hours=1), "win")], [("2026-12-11-a.json", report(9))], TO)
        for page in (HOME, PAGE):
            self.assertEqual(page.count(empty), 1)
            filled = general_page.fill(page, data)
            before, after = page.split(empty)
            self.assertTrue(filled.startswith(before) and filled.endswith(after))
            slot = filled[len(before):len(filled) - len(after)]
            self.assertEqual(json.loads(general_page.SLOT.fullmatch(slot)[2]), data)
        self.assertIsNone(general_page.fill("<p>no slot</p>", data))
        # Nothing in a record can close the script element.
        self.assertNotIn("</", general_page.SLOT.search(general_page.fill(PAGE, {"to": "</script>"}))[2])

    def test_the_script_writes_into_a_page_and_leaves_one_with_no_slot(self):
        with tempfile.TemporaryDirectory(prefix="civvis-general-") as stage:
            tree = pathlib.Path(stage)
            (tree / "docs" / "gene_screens").mkdir(parents=True)
            (tree / "docs" / "gene_screens" / "2026-12-01-a-screen.json").write_text(json.dumps(report(12)), encoding="utf-8")
            page, plain = tree / "index.html", tree / "plain.html"
            page.write_text(PAGE, encoding="utf-8")
            plain.write_text("<p>a page from before the counts</p>", encoding="utf-8")
            said = io.StringIO()
            with contextlib.redirect_stderr(said):
                self.assertEqual(general_page.main(["general_page.py", str(tree), str(page)]), 0)
                self.assertEqual(general_page.main(["general_page.py", str(tree), str(plain)]), 0)
            written = json.loads(general_page.SLOT.search(page.read_text(encoding="utf-8"))[2])
            self.assertEqual((written["firaxis"], written["self_play"]["total"]), (None, 12))
            self.assertEqual(plain.read_text(encoding="utf-8"), "<p>a page from before the counts</p>")
            self.assertIn("no testing games, ", said.getvalue())
            self.assertIn("self-play games in the last 7 days (12 in all)", said.getvalue())
            self.assertIn("has no games slot; left as it is", said.getvalue())

    def test_publish_fills_it_on_home_and_on_general(self):
        self.assertIn('  fill general_page.py "$out/$home_at/index.html"\n', PUBLISH)
        self.assertIn('  fill general_page.py "$out/$general_at/index.html"\n', PUBLISH)
        self.assertIn('general_at="$(address "$general_page" charts/general)"\n', PUBLISH)
        # Home's other records are written first; the counts stand over them
        # on the page, not in the script.
        self.assertLess(PUBLISH.index('fill elo_page.py "$out/$home_at/index.html"'),
                        PUBLISH.index('fill general_page.py "$out/$home_at/index.html"'))


class Pages(unittest.TestCase):
    def test_home_opens_on_the_two_counts_the_testing_games_at_the_left(self):
        main = HOME[HOME.index('<main class="shell">'):HOME.index("</main>")]
        sections = re.findall(r'<section class="[^"]*" id="([^"]+)"', main)
        # Over the ELO Leaderboard, the benchmark and the videos.
        self.assertEqual(sections, ["games", "elo", "bench", "watch"])
        games = main[main.index('<section class="home-games"'):main.index("</section>")]
        self.assertIn('<section class="home-games" id="games" aria-label="Games played in the last 7 days" hidden>', games)
        tiles = re.findall(r'<a class="games-tile ([a-z-]+)" id="([a-z-]+)" href="([^"]+)" title="[^"]*" hidden>\s*'
                           r'<span class="games-tile-label"><span class="games-swatch" aria-hidden="true"></span>([^<]+)</span>', games)
        # "CIVVIS->Firaxis Civ 6 Testing games ... and to the right of that
        # add CIVVIS self-play games": in that order, each opening its chart.
        self.assertEqual(tiles, [
            ("is-firaxis", "games-firaxis", "../charts/general/#firaxis", "CIVVIS &#8594; Firaxis Civ 6 testing games"),
            ("is-self-play", "games-self-play", "../charts/general/#self-play", "CIVVIS self-play games"),
        ])
        self.assertEqual(games.count("<small data-games-span>last 7 days</small>"), 2)
        # Side by side, and one under the other on a phone.
        self.assertIn("  .home-games { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px; margin: 0 0 26px; }\n", HOME)
        self.assertIn("  @media (max-width: 639px) { .home-games { grid-template-columns: minmax(0, 1fr); gap: 10px; } }\n", HOME)
        self.assertIn("  .home-games[hidden], .games-tile[hidden] { display: none; }\n", HOME)

    def test_general_is_the_last_page_under_charts_and_ringed(self):
        self.assertIn("<title>General · CIVVIS.ai</title>", PAGE)
        self.assertIn('<link rel="canonical" href="https://civvis.ai/charts/general/">', PAGE)
        nav = PAGE[PAGE.index('<nav class="site-nav"'):PAGE.index("</nav>")]
        menu = nav[nav.index('<div class="site-menu">'):nav.index("</div>", nav.index('<div class="site-menu">'))]
        names = re.findall(r'<a class="site-link sub-link" href="([^"]+)"[^>]*>([^<]+)</a>', menu)
        self.assertEqual(names[-2:], [("../project-chronology/", "Project Chronology"), ("./", "General")])
        self.assertEqual(nav.count('aria-current="page"'), 1)
        self.assertIn('<a class="site-link sub-link" href="./" aria-current="page">General</a>', nav)

    def test_every_other_page_lists_it_last_under_charts_with_the_same_words(self):
        said = ('title="How many games are played, over time: the testing games inside Civilization VI '
                'and the CIVVIS self-play games.">General</a>\n        </div>')
        sources = sorted(source for source in set(re.findall(r'_page="\$source_tree/beta/([a-z_]+\.html)"', PUBLISH))
                         if (BETA / source).is_file())
        listing = [source for source in sources if ">General</a>" in (BETA / source).read_text(encoding="utf-8")]
        # Discovered: Home, Tournaments, the seven other pages of Charts/,
        # the setup page, and this one.
        self.assertGreaterEqual(len(listing), 11)
        self.assertIn("general.html", listing)
        for source in listing:
            if source == "general.html":
                continue
            with self.subTest(page=source):
                self.assertIn(said, (BETA / source).read_text(encoding="utf-8"))

    def test_it_opens_on_one_line_and_says_so_when_it_has_no_record(self):
        main = PAGE[PAGE.index('<main class="shell">'):PAGE.index("</main>")]
        self.assertEqual(main.count('<p class="intro">'), 1)
        intro = main[main.index('<p class="intro">'):main.index("</p>")]
        self.assertLess(len(re.sub(r"\s+", " ", re.sub(r"<[^>]+>", "", intro))), 220)
        self.assertIn('<p class="gen-empty" id="gen-empty">', PAGE)
        self.assertIn('<div class="gen-record" id="gen-record" hidden>', PAGE)

    def test_the_page_has_a_card_a_kind_where_home_s_figures_open(self):
        cards = re.findall(r'<section class="gen-card ([a-z-]+)" id="([a-z-]+)" aria-labelledby="([a-z-]+)" hidden>', PAGE)
        self.assertEqual(cards, [("gen-firaxis", "firaxis", "gen-title-firaxis"), ("gen-self-play", "self-play", "gen-title-self-play")])
        for _, anchor, _ in cards:
            self.assertIn(f'href="../charts/general/#{anchor}"', HOME)
        # The names are Home's own.
        for name in ("CIVVIS &#8594; Firaxis Civ 6 testing games", "CIVVIS self-play games"):
            self.assertIn(f'<span class="gen-swatch" aria-hidden="true"></span>{name}</h2>', PAGE)
            self.assertIn(f'<span class="games-swatch" aria-hidden="true"></span>{name}</span>', HOME)
        # One row of switches over both charts, and a table for each.
        self.assertEqual(re.findall(r'data-view="([a-z]+)" aria-pressed="(true|false)"', PAGE), [("week", "true"), ("day", "false")])
        self.assertEqual(re.findall(r'data-range="([a-z0-9]+)" aria-pressed="(true|false)"', PAGE), [("30", "false"), ("90", "false"), ("all", "true")])
        self.assertEqual(PAGE.count('class="gen-table-toggle" aria-pressed="false"'), 2)
        self.assertLess(PAGE.index('<div class="gen-filters">'), PAGE.index('<section class="gen-card'))

    def test_a_kind_has_one_colour_on_both_pages(self):
        self.assertIn("    --c-firaxis: #3987e5;\n    --c-self-play: #d95926;\n", PAGE)
        self.assertIn("  .gen-firaxis { --c: var(--c-firaxis); }\n  .gen-self-play { --c: var(--c-self-play); }\n", PAGE)
        self.assertIn("  .games-tile.is-firaxis { --c: #3987e5; }\n  .games-tile.is-self-play { --c: #d95926; }\n", HOME)

    def test_the_self_play_games_are_the_tournaments_pages_own_count(self):
        # The module says the self-play games are the list the Tournaments
        # page shows: held against that page's record of this repository.
        found = self_play_page.reports(ROOT)
        self.assertTrue(found, "no report under docs/gene_screens: the glob or the directory moved")
        shown = self_play_page.self_play(ROOT)
        counted = general_page.record(None, found, datetime.datetime.now(UTC))["self_play"]
        self.assertEqual(counted["total"], shown["totals"]["games"])
        self.assertEqual(counted["undated"], sum(row["games"] for row in shown["tournaments"] if not row["started"] and not row["date"]))
        self.assertEqual(sum(counted["daily"]), counted["total"] - counted["undated"])
        self.assertEqual(counted["from"], min(row["date"] for row in shown["tournaments"] if row["date"]))


def made() -> dict:
    """A record made here: 60 days of testing games, a few a day, and of
    self-play games by the thousand, with a day of none in each."""
    rows, found = [], []
    for back in range(60):
        at = ago(days=back, hours=2)
        for game in range((back * 7) % 5 + (2 if back % 3 == 0 else 0)):
            rows.append(run(f"civvis-{back}-{game}", at - datetime.timedelta(minutes=game), "win" if game % 4 == 0 else "defeat"))
        if back % 9 != 4:
            found.append((f"{at:%Y-%m-%d}-standard-continuous-{back}-total-seats-{at:%Y%m%dT%H%M%S}Z-{back:04x}.json",
                          timed(1500 + 137 * (back % 11), at - datetime.timedelta(hours=3), 3)))
    return general_page.record(rows, found, TO)


HOME_READ = """(() => {
  const text = (node) => (node ? node.textContent : null);
  const root = document.documentElement, section = document.getElementById("games");
  return {
    hidden: section.hidden,
    first: document.querySelector("main > section:not([hidden])").id,
    tiles: [...section.querySelectorAll(".games-tile")].map((tile) => ({
      hidden: tile.hidden,
      label: text(tile.querySelector(".games-tile-label")),
      week: text(tile.querySelector("[data-games-week]")),
      span: text(tile.querySelector("[data-games-span]")),
      more: text(tile.querySelector("[data-games-more]")),
      arrow: (tile.querySelector(".games-up, .games-down") || {}).className || null,
      line: tile.querySelectorAll("[data-games-spark] path").length,
      dot: tile.querySelectorAll("[data-games-spark] circle").length,
      box: [tile.getBoundingClientRect().left, tile.getBoundingClientRect().top],
    })),
    page: [root.scrollWidth, root.clientWidth],
  }; })()"""

PAGE_READ = """(() => {
  const text = (node) => (node ? node.textContent : null);
  const root = document.documentElement;
  return {
    empty: document.getElementById("gen-empty").hidden,
    record: document.getElementById("gen-record").hidden,
    read: text(document.getElementById("gen-read")),
    cards: [...document.querySelectorAll(".gen-card")].map((card) => ({
      id: card.id,
      hidden: card.hidden,
      tiles: [...card.querySelectorAll(".gen-tile")].map((tile) => [text(tile.querySelector(".gen-tile-label")), text(tile.querySelector(".gen-tile-value")), text(tile.querySelector(".gen-tile-more"))]),
      lines: card.querySelectorAll("svg .gen-line").length,
      bars: card.querySelectorAll("svg .gen-bar").length,
      ticks: [...card.querySelectorAll("svg .gen-tick")].map(text),
      rows: card.querySelectorAll(".gen-table tbody tr").length,
      top: [...(card.querySelector(".gen-table tbody tr") || { children: [] }).children].map(text),
      table: card.querySelector(".gen-table").hidden,
      tip: card.querySelector(".gen-tip").hidden ? null : [...card.querySelectorAll(".gen-tip p")].map(text),
      svg: [card.querySelector("svg").getBoundingClientRect().width, card.querySelector(".gen-plot").clientWidth],
    })),
    page: [root.scrollWidth, root.clientWidth],
  }; })()"""


def number(value: int) -> str:
    return f"{value:,}"


class Drawn(unittest.TestCase):
    """Both pages, drawn in a browser from a record made here."""

    @classmethod
    def setUpClass(cls):
        cls.stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-general-"))
        cls.profile = fresh_profile("civvis-general-profile-")
        cls.chrome = None
        cls.record = made()
        cls.pages = {}
        for name, page, data in (("home", HOME, cls.record), ("general", PAGE, cls.record), ("home-bare", HOME, None), ("general-bare", PAGE, None),
                                 ("home-half", HOME, {**cls.record, "self_play": None})):
            path = cls.stage / f"{name}.html"
            path.write_text(general_page.fill(page, data), encoding="utf-8")
            cls.pages[name] = path.as_uri()
        chrome = os.environ.get("CIVVIS_TEST_CHROME") or find_chrome()
        if not pathlib.Path(chrome).exists() and not shutil.which(chrome):
            return
        port = free_port()
        cls.chrome = subprocess.Popen(
            [chrome, "--headless=new", f"--remote-debugging-port={port}", f"--user-data-dir={cls.profile}",
             "--no-first-run", "--disable-gpu", "--window-size=1500,1200", "about:blank"],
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

    def opened(self, name: str, width: int, read: str) -> dict:
        """One of the pages opened in a window `width` wide, as `read` reads it."""
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        address = self.pages[name]
        self.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
        loaded = "document.readyState === 'complete' && location.href === %s" % json.dumps(address)
        for attempt in range(1, 5):
            self.dev.call("Page.navigate", {"url": address})
            deadline = time.time() + 15
            while time.time() < deadline:
                try:
                    if self.dev.evaluate(loaded):
                        return self.dev.evaluate(read)
                except Exception:  # noqa: BLE001 - the page may be between two documents
                    pass
                time.sleep(0.1)
            print(f"attempt {attempt}: {name} had not loaded after 15s; opening it again.")
        self.fail(f"{name} never loaded ({self.dev.console[-5:]})")

    def moved(self, part: dict) -> str:
        diff = part["week"] - part["prior"]
        if not diff:
            return "the same as the 7 days before"
        return ("▲" if diff > 0 else "▼") + f"{abs(diff):,} {'more' if diff > 0 else 'fewer'} than the 7 days before"

    def test_home_shows_the_weeks_two_counts_first_side_by_side(self):
        seen = self.opened("home", 1280, HOME_READ)
        firaxis, self_play = self.record["firaxis"], self.record["self_play"]
        self.assertFalse(seen["hidden"])
        self.assertEqual(seen["first"], "games")
        left, right = seen["tiles"]
        self.assertEqual((left["hidden"], left["label"], left["week"], left["span"]),
                         (False, "CIVVIS → Firaxis Civ 6 testing games", number(firaxis["week"]), "last 7 days"))
        self.assertEqual((right["hidden"], right["label"], right["week"], right["span"]),
                         (False, "CIVVIS self-play games", number(self_play["week"]), "last 7 days"))
        self.assertEqual((left["more"], right["more"]), (self.moved(firaxis), self.moved(self_play)))
        for tile, part in ((left, firaxis), (right, self_play)):
            self.assertEqual(tile["arrow"], "games-up" if part["week"] > part["prior"] else "games-down")
            self.assertEqual((tile["line"], tile["dot"]), (1, 1))
        # The self-play games are to the right of the testing games, on one row.
        self.assertLess(left["box"][0], right["box"][0])
        self.assertEqual(left["box"][1], right["box"][1])
        self.assertEqual(seen["page"][0], seen["page"][1])
        self.assertEqual(self.dev.console, [])

    def test_home_on_a_phone_stacks_them_and_does_not_scroll_sideways(self):
        seen = self.opened("home", 390, HOME_READ)
        left, right = seen["tiles"]
        self.assertEqual(left["box"][0], right["box"][0])
        self.assertLess(left["box"][1], right["box"][1])
        self.assertEqual(seen["page"][0], seen["page"][1])

    def test_home_without_a_record_or_a_kind_hides_what_it_cannot_count(self):
        self.assertTrue(self.opened("home-bare", 1280, HOME_READ)["hidden"])
        half = self.opened("home-half", 1280, HOME_READ)
        self.assertFalse(half["hidden"])
        self.assertEqual([tile["hidden"] for tile in half["tiles"]], [False, True])

    def test_general_draws_a_card_a_kind_with_the_figure_home_shows(self):
        seen = self.opened("general", 1280, PAGE_READ)
        self.assertEqual((seen["empty"], seen["record"]), (True, False))
        self.assertEqual(seen["read"], "Days are UTC. Counted to Dec 12, 04:50 UTC, when this copy of the site was published; the last day is the day so far.")
        self.assertEqual([card["id"] for card in seen["cards"]], ["firaxis", "self-play"])
        for card, part in zip(seen["cards"], (self.record["firaxis"], self.record["self_play"])):
            self.assertFalse(card["hidden"])
            first = datetime.date.fromisoformat(part["from"])
            self.assertEqual(card["tiles"], [
                ["Last 7 days", number(part["week"]), self.moved(part)],
                ["The 7 days before", number(part["prior"]), ""],
                ["All time", number(part["total"]), f"since {first:%b} {first.day}, {first.year}"],
            ])
            # It opens on the seven-day total, a line, over every day there is.
            self.assertEqual((card["lines"], card["bars"]), (1, 0))
            self.assertEqual(card["rows"], len(part["daily"]))
            # The newest day leads the table: the day so far, and the week's own figure.
            self.assertEqual(card["top"], ["Dec 12, 2026 (so far)", number(part["daily"][-1]), number(part["week"])])
            self.assertTrue(card["table"])
            self.assertIsNone(card["tip"])
            self.assertEqual(card["svg"][0], card["svg"][1])
        # An axis that reaches ten thousand is written short, every tick of
        # it; one that does not is written in full.
        firaxis, self_play = (card["ticks"] for card in seen["cards"])
        self.assertEqual(firaxis[0], "0")
        self.assertFalse(any(tick.endswith("K") for tick in firaxis))
        self.assertEqual(self_play[0], "0")
        self.assertTrue(self_play[1].endswith("K"), self_play)
        self.assertEqual(seen["page"][0], seen["page"][1])
        self.assertEqual(self.dev.console, [])

    def test_the_switches_scope_both_charts_and_a_table_opens(self):
        self.opened("general", 1280, PAGE_READ)
        self.dev.evaluate("""(() => {
          document.querySelector('[data-view="day"]').click();
          document.querySelector('[data-range="30"]').click();
          document.querySelector("#self-play .gen-table-toggle").click();
          return true; })()""")
        seen = self.dev.evaluate(PAGE_READ)
        pressed = self.dev.evaluate("""[...document.querySelectorAll(".gen-seg button, .gen-table-toggle")].filter((b) => b.getAttribute("aria-pressed") === "true").map((b) => b.textContent)""")
        self.assertEqual(pressed, ["Each day", "30 days", "Table"])
        for card, part in zip(seen["cards"], (self.record["firaxis"], self.record["self_play"])):
            # A bar a day that had a game, of the last thirty.
            self.assertEqual((card["lines"], card["bars"]), (0, sum(1 for games in part["daily"][-30:] if games)))
            self.assertEqual(card["rows"], 30)
        self.assertEqual([card["table"] for card in seen["cards"]], [True, False])

    def test_the_chart_says_what_stands_under_the_pointer_or_the_arrow_keys(self):
        self.opened("general", 1280, PAGE_READ)
        part = self.record["firaxis"]
        said = self.dev.evaluate("""(() => {
          const card = document.getElementById("firaxis"), plot = card.querySelector(".gen-plot");
          const tip = () => (card.querySelector(".gen-tip").hidden ? null : [...card.querySelectorAll(".gen-tip p")].map((p) => p.textContent));
          plot.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
          const last = tip();
          plot.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));
          const before = tip();
          const frame = plot.querySelector("svg").getBoundingClientRect();
          plot.dispatchEvent(new PointerEvent("pointermove", { clientX: frame.left + 2, clientY: frame.top + 40, bubbles: true }));
          const first = tip();
          plot.dispatchEvent(new PointerEvent("pointerleave", {}));
          return { last, before, first, gone: tip() }; })()""")
        daily = part["daily"]
        # The last day has not ended: its seven days are the week's, to now.
        self.assertEqual(said["last"], ["Dec 12, 2026", f"{part['week']:,} in the 7 days to now", f"{daily[-1]:,} so far that day"])
        self.assertEqual(said["before"], ["Dec 11, 2026", f"{sum(daily[-8:-1]):,} in the 7 days to it", f"{daily[-2]:,} that day"])
        first = datetime.date.fromisoformat(part["from"])
        self.assertEqual(said["first"], [f"{first:%b} {first.day}, {first.year}", f"{daily[0]:,} in the 7 days to it", f"{daily[0]:,} that day"])
        self.assertIsNone(said["gone"])

    def test_general_on_a_phone_fits_its_charts_to_the_page(self):
        seen = self.opened("general", 390, PAGE_READ)
        self.assertEqual(seen["page"][0], seen["page"][1])
        for card in seen["cards"]:
            self.assertEqual(card["svg"][0], card["svg"][1])
            self.assertLessEqual(card["svg"][0], 390)

    def test_a_page_without_a_record_says_so_and_draws_nothing(self):
        seen = self.opened("general-bare", 1280, PAGE_READ)
        self.assertEqual((seen["empty"], seen["record"]), (False, True))
        self.assertTrue(all(card["hidden"] for card in seen["cards"]))


if __name__ == "__main__":
    unittest.main()
