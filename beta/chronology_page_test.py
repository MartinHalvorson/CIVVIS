#!/usr/bin/env python3
"""Project Chronology: the project's milestones along a timeline.

Operator, 2026-11-28: "add a project chronology to charts/ at the end for
now. post the important milestones along a timeline. show the progress we've
made. ai capability, simulator performance, new features, other".

The page (`beta/chronology.html`, `/charts/project-chronology/`) is the last
under Charts/. Its milestones are a file somebody keeps by hand,
`data/chronology.json`, written into the page's slot by
`beta/chronology_page.py` when the site is published. A list kept by hand is
right the day it is written, so this holds it three ways:

- every line to its shape (`TheFile`), with the script's own check;
- every milestone that restates a file of this repository to that file
  (`TheFacts`): the first wins the ladder record keeps, the record videos,
  the self-play batches, the games-per-minute runs, the tournaments. A
  figure read off the ledger branch cannot be read again from this tree, and
  the file says so and names the day it was read;
- and the page to what was asked for (`ThePage`, `TheRecord`).

    python3 beta/chronology_page_test.py
"""

from __future__ import annotations

import contextlib
import datetime as dt
import io
import json
import pathlib
import re
import tempfile
import unittest

import chronology_page
import general_page
import self_play_page
import verify

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
PAGE = (BETA / "chronology.html").read_text(encoding="utf-8")
PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")
DATA = json.loads((ROOT / "data" / "chronology.json").read_text(encoding="utf-8"))
MILESTONES = DATA["milestones"]

#: The four categories, in the operator's words and order.
CATEGORIES = [
    ("capability", "AI capability"),
    ("performance", "Simulator performance"),
    ("features", "New features"),
    ("other", "Other"),
]


def load(path: str):
    return json.loads((ROOT / path).read_text(encoding="utf-8"))


def citing(kind: str, ref) -> list[dict]:
    """The milestones that name this source."""
    return [milestone for milestone in MILESTONES
            if any(source["kind"] == kind and source["ref"] == ref for source in milestone["sources"])]


worded = chronology_page.worded


def one(title: str) -> dict:
    found = [milestone for milestone in MILESTONES if milestone["title"] == title]
    assert len(found) == 1, f"{len(found)} milestones are titled {title!r}"
    return found[0]


def script() -> str:
    start = PAGE.index("<script>", PAGE.index('id="chronology-data"'))
    return PAGE[start:PAGE.index("</script>", start)]


#: The readings a publish takes (`chronology_page.LIVE`), each a second over
#: the whole ledger: set aside, so that a test takes them only to test them.
READINGS = dict(chronology_page.LIVE)


def setUpModule() -> None:
    chronology_page.LIVE.update(dict.fromkeys(READINGS, lambda tree: None))


def tearDownModule() -> None:
    chronology_page.LIVE.update(READINGS)


class TheFile(unittest.TestCase):
    def test_every_line_is_in_shape(self):
        self.assertEqual(chronology_page.problems(DATA), [])

    def test_the_categories_are_the_four_asked_for_in_that_order(self):
        self.assertEqual([(category["key"], category["name"]) for category in DATA["categories"]], CATEGORIES)
        for key, name in CATEGORIES:
            with self.subTest(category=name):
                self.assertTrue([milestone for milestone in MILESTONES if milestone["category"] == key])

    def test_the_milestones_are_in_date_order_and_none_is_twice(self):
        days = [milestone["date"] for milestone in MILESTONES]
        self.assertEqual(days, sorted(days))
        titles = [milestone["title"] for milestone in MILESTONES]
        self.assertEqual(len(titles), len(set(titles)))

    def test_a_milestone_is_a_title_and_a_sentence_or_two(self):
        for milestone in MILESTONES:
            with self.subTest(milestone=milestone["title"]):
                self.assertLessEqual(len(milestone["title"]), 60)
                self.assertLessEqual(len(milestone["detail"]), 330)
                self.assertTrue(milestone["detail"].endswith("."))

    def test_a_day_is_in_words(self):
        """`11-05` is 5 November to one reader and 11 May to the next."""
        said = [milestone[field] for milestone in MILESTONES for field in ("title", "detail")]
        said += [figure["span"] for figure in DATA["progress"]] + [DATA["checked"]]
        for text in said:
            with self.subTest(text=text):
                self.assertNotRegex(text, r"(?<![\w-])(\d{4}-)?(0[1-9]|1[0-2])-[0-3]\d(?![\w-])")

    def test_the_timeline_names_only_a_few_and_names_them_shortly(self):
        major = [milestone for milestone in MILESTONES if milestone.get("major")]
        self.assertTrue(2 <= len(major) <= 8, len(major))
        for milestone in major:
            with self.subTest(milestone=milestone["title"]):
                self.assertLessEqual(len(milestone["label"]), 22)
        # No two named ones share a row within three weeks: their names
        # would meet on a phone.
        for key, _ in CATEGORIES:
            days = sorted(chronology_page.day(milestone["date"]) for milestone in major if milestone["category"] == key)
            for earlier, later in zip(days, days[1:]):
                self.assertGreaterEqual((later - earlier).days, 21, key)

    def test_a_file_it_names_is_in_the_tree(self):
        named = sorted({source["ref"] for milestone in MILESTONES for source in milestone["sources"] if source["kind"] == "data"})
        # Discovered, so an empty list fails rather than passes.
        self.assertGreaterEqual(len(named), 5)
        for path in named:
            with self.subTest(path=path):
                self.assertTrue((ROOT / path).is_file())

    def test_it_says_when_the_ledger_was_read(self):
        self.assertRegex(DATA["checked"], r"read from those records on [A-Z][a-z]{2} \d+, 2026")
        self.assertTrue(any(re.search(r"results\.jsonl.*2026-\d\d-\d\dT\d\d:\d\d:\d\dZ", line) for line in DATA["about"]))
        self.assertTrue(any("checked" in line and "ledger" in line for line in DATA["about"]))

    def test_the_progress_row_restates_milestones(self):
        self.assertEqual(chronology_page.PROGRESS, ("category", "label", "was", "now", "span"))
        self.assertTrue(2 <= len(DATA["progress"]) <= 4)
        text = " ".join(milestone["title"] + " " + milestone["detail"] for milestone in MILESTONES)
        for figure in DATA["progress"]:
            with self.subTest(figure=figure["label"]):
                for reading in (figure["was"], figure["now"]):
                    # "Lv 8 Deity" is worded "at Lv 8 Deity" in its milestone,
                    # so a reading is looked for number by number.
                    for number in re.findall(r"[\d,.]+", reading):
                        self.assertIn(number, text)


class TheFacts(unittest.TestCase):
    """A milestone that restates a file of this repository agrees with it."""

    def test_the_first_wins_are_the_ladder_records(self):
        wins = load("docs/civ6_ladder.json")["wins"]
        self.assertEqual(sorted(wins), sorted(f"DIFFICULTY_{name}" for name in (
            "SETTLER", "CHIEFTAIN", "WARLORD", "PRINCE", "KING", "EMPEROR")))
        for difficulty, win in wins.items():
            with self.subTest(difficulty=difficulty):
                found = citing("ledger", win["tag"])
                self.assertEqual(len(found), 1, win["tag"])
                milestone = found[0]
                self.assertEqual(milestone["category"], "capability")
                day = win["utc"][:10]
                # Its own day, or, where one milestone tells several wins,
                # the day said in its sentence.
                self.assertTrue(milestone["date"] == day or f"({worded(day)})" in milestone["detail"], day)
                self.assertGreaterEqual(milestone["date"], day)
                level = chronology_page_level(difficulty)
                self.assertIn(level, milestone["title"] + " " + milestone["detail"])
                if win["turns"] < 250:
                    self.assertIn(f"turn {win['turns']}", milestone["detail"])
                else:
                    self.assertIn("250 turns", milestone["detail"])

    def test_the_record_videos_are_the_performance_pages(self):
        videos = {video["video"]: video for video in load("data/performance/fastest_game_videos.json")["videos"]}
        cited = [(milestone, source) for milestone in MILESTONES for source in milestone["sources"] if source["kind"] == "video"]
        self.assertTrue(cited)
        for milestone, source in cited:
            with self.subTest(milestone=milestone["title"]):
                video = videos[source["ref"]]
                self.assertEqual(milestone["date"], video["posted"])
                self.assertIn(str(video["seconds"]), milestone["title"])
                self.assertEqual(milestone["category"], "performance")
        seconds = [video["seconds"] for video in videos.values()]
        figure = next(figure for figure in DATA["progress"] if figure["label"] == "Fastest whole game on video")
        self.assertEqual(figure["was"], f"{max(seconds)} s")
        self.assertEqual(figure["now"], f"under {min(seconds)} s")
        # The records its sentences name on the way down.
        by = {video["seconds"]: video["posted"] for video in videos.values()}
        self.assertIn("14 seconds two days later", one("A whole game in 52 seconds, on video")["detail"])
        self.assertEqual((chronology_page.day(by[14]) - chronology_page.day(by[52])).days, 2)
        self.assertIn(f"9 seconds on {worded(by[9])}", one("A whole game in under 6 seconds")["detail"])

    def test_the_self_play_times_are_the_batches(self):
        batches = load("data/performance/self_play_times.json")["batches"]
        first, newest = batches[0], batches[-1]
        base = one("The baseline: ten minutes a self-play game")
        self.assertEqual(base["date"], first["ended"])
        for said in (f"{first['games']:,} ", f"{worded(first['began'])} to {worded(first['ended'])}", f"{round(first['p'][2])} s", f"{first['a_turn']:.1f} s a turn"):
            self.assertIn(said, base["detail"])
        faster = one("A self-play game in under two and a half minutes")
        batch = next(batch for batch in batches if batch["ended"] == faster["date"] and f"{batch['games']:,} " in faster["detail"])
        self.assertLess(batch["p"][2], 150)
        for said in (f"{worded(batch['began'])} to {worded(batch['ended'])}", f"{round(batch['p'][2])} s", f"{batch['a_turn']:.2f} s a turn",
                     f"{first['p'][2] / batch['p'][2]:.1f} times faster"):
            self.assertIn(said, faster["detail"])
        latest = one("Games per minute: 18 on one machine")
        self.assertEqual(latest["date"], newest["ended"])
        self.assertIn(f"from {worded(newest['began'])} to {worded(newest['ended'])}, the median game takes {round(newest['p'][2])} s", latest["detail"])
        figure = next(figure for figure in DATA["progress"] if figure["label"] == "A self-play game, the median")
        self.assertEqual((figure["was"], figure["now"]), (f"{round(first['p'][2])} s", f"{round(newest['p'][2])} s"))
        self.assertIn(f"{worded(first['began'])} to {worded(first['ended'])}", figure["span"])
        self.assertIn(f"{worded(newest['began'])} to {worded(newest['ended'])}", figure["span"])

    def test_the_games_per_minute_are_the_runs(self):
        runs = load("data/performance/games_per_minute.json")["runs"]
        first, best = runs[0], max(runs, key=lambda run: run["games_per_minute"])
        began = one("Games per minute: 18 on one machine")
        self.assertEqual(began["date"], first["taken"][:10])
        self.assertIn(f"{first['games_per_minute']:.1f} on an {first['machine']['cores']}-core M5 Max", began["detail"])
        self.assertIn("M5 Max", first["machine"]["chip"])
        # The record two days on stays where it was set, with its own run.
        second = one("24 games a minute: 35,000 a day")
        then = next(run for run in runs if run["taken"][:10] == second["date"])
        self.assertIn(f"{then['games_per_minute']:.1f} games a minute", second["detail"])
        self.assertEqual(round(then["games_per_minute"] * 60 * 24, -3), 35000)
        # The record as it stands, from the headless benchmark's first runs.
        top = one("31 games a minute: 45,000 a day")
        self.assertEqual(top["date"], best["taken"][:10])
        self.assertIn(f"{best['games_per_minute']:.1f} games a minute", top["detail"])
        self.assertEqual(round(best["games_per_minute"] * 60 * 24, -3), 45000)
        # Those runs and no later ones: the entry is of its day, and a duel
        # took 0.32 s on 2026-12-23.
        quickest = min(run["fastest_seconds"] for run in load("data/performance/headless_benchmark.json")["runs"] if run["kind"] == "latency" and run["taken"][:10] == top["date"])
        self.assertIn(f"{quickest:.2f} s from launch", top["detail"])
        # Against a game by hand, the speed timeline's own reading.
        hand = next(stop for stop in load("data/performance/speedup_timeline.json")["stops"] if stop["key"] == "hand")
        by_hand = hand["readings"][-1]["seconds"]
        self.assertEqual(by_hand, 5 * 3600)
        self.assertIn(f"{round(by_hand / (60 / best['games_per_minute'])):,} times", top["detail"])
        self.assertIn("five-hour game", top["detail"])

    def test_the_tournaments_are_the_tournaments_pages(self):
        tournaments = load("data/tournaments.json")["tournaments"]
        first = tournaments[0]
        began = one("Tournaments begin")
        stamp = re.search(r"(\d{4})(\d{2})(\d{2})T", first["start"])
        self.assertEqual(began["date"], "-".join(stamp.groups()))
        self.assertEqual(first["series_size"], 10)
        self.assertIn("ten games", began["detail"])
        self.assertEqual(first["match"]["difficulty"], "DIFFICULTY_DEITY")
        benchmark = [tournament for tournament in tournaments if tournament.get("benchmark")]
        self.assertEqual(len(benchmark), 1)
        started = one("The official benchmark starts")
        tag = next(source["ref"] for source in started["sources"] if source["kind"] == "ledger")
        self.assertTrue(tag.startswith(benchmark[0]["start"]))
        self.assertEqual(started["date"], "-".join(re.search(r"(\d{4})(\d{2})(\d{2})T", tag).groups()))
        eighth = next(tournament for tournament in tournaments if tournament["start"] == "civvis-t8-")
        self.assertEqual(eighth["series_size"], 100)
        self.assertIn("no Diplomatic victory", eighth["conditions"])
        even = one("An even share of wins at Deity")
        self.assertIn("a hundred Deity games with the Diplomatic victory off, ends 21 to 79", even["detail"])

    def test_the_millionth_self_play_game_is_general_s_count(self):
        counted = general_page.record(None, self_play_page.reports(ROOT), dt.datetime.now(dt.timezone.utc))["self_play"]
        milestone, total = one("One million self-play games"), counted["undated"]
        for at, games in enumerate(counted["daily"]):
            total += games
            if total >= 1_000_000:
                break
        self.assertEqual(milestone["date"], (dt.date.fromisoformat(counted["from"]) + dt.timedelta(days=at)).isoformat())
        self.assertAlmostEqual(sum(counted["daily"][at - 4:at + 1]) / total, 2 / 3, delta=0.05)

    def test_the_two_millionth_self_play_game_is_general_s_count(self):
        counted = general_page.record(None, self_play_page.reports(ROOT), dt.datetime.now(dt.timezone.utc))["self_play"]
        milestone, total = one("Two million self-play games"), counted["undated"]
        for at, games in enumerate(counted["daily"]):
            total += games
            if total >= 2_000_000:
                break
        self.assertEqual(milestone["date"], (dt.date.fromisoformat(counted["from"]) + dt.timedelta(days=at)).isoformat())

    def test_the_spans_of_days_it_states_add_up(self):
        day = chronology_page.day
        first_win = one("First win against Civilization VI's own AI")
        deity = one("First win at Lv 8 Deity")
        first_run = one("CIVVIS takes a seat in the real Civilization VI")
        self.assertIn(f"{(day(deity['date']) - day(first_win['date'])).days} days after the first win at Lv 1", deity["detail"])
        self.assertIn(f"{(day(first_win['date']) - day(first_run['date'])).days} days after the first game", first_win["detail"])
        figure = next(figure for figure in DATA["progress"] if figure["label"] == "Highest level beaten in Civilization VI")
        self.assertEqual(figure["span"], f"{(day(deity['date']) - day(first_win['date'])).days} days: {worded(first_win['date'])} to {worded(deity['date'])}")
        start, last = MILESTONES[0], one("Pull request 6,000")
        self.assertEqual(start["title"], "The project starts")
        self.assertIn(f"{(day(last['date']) - day(start['date'])).days} days in", last["detail"])
        pr10k = one("Pull request 10,000")
        self.assertIn(f"{(day(pr10k['date']) - day(start['date'])).days} days in", pr10k["detail"])
        self.assertIn(f"{(day(pr10k['date']) - day(last['date'])).days} days after", pr10k["detail"])


def chronology_page_level(difficulty: str) -> str:
    """`DIFFICULTY_KING` as the milestones word it: `Lv 5 King`."""
    names = ["Settler", "Chieftain", "Warlord", "Prince", "King", "Emperor", "Immortal", "Deity"]
    name = difficulty.removeprefix("DIFFICULTY_").title()
    return f"Lv {names.index(name) + 1} {name}"


class TheRecord(unittest.TestCase):
    def setUp(self):
        self.record = chronology_page.record(ROOT)

    def test_it_is_the_file_counted_and_spanned(self):
        record = self.record
        self.assertEqual(len(record["milestones"]), len(MILESTONES))
        self.assertEqual((record["from"], record["to"]), (MILESTONES[0]["date"], MILESTONES[-1]["date"]))
        self.assertEqual(record["days"], (chronology_page.day(record["to"]) - chronology_page.day(record["from"])).days)
        self.assertEqual([(category["key"], category["name"]) for category in record["categories"]], CATEGORIES)
        self.assertEqual(sum(category["count"] for category in record["categories"]), len(MILESTONES))
        self.assertEqual([figure["label"] for figure in record["progress"]], [figure["label"] for figure in DATA["progress"]])
        for shown, figure in zip(record["progress"], DATA["progress"]):
            self.assertEqual(list(shown), list(chronology_page.PROGRESS))
            for field in chronology_page.PROGRESS:
                if not (figure.get("live") and field in ("now", "span")):
                    self.assertEqual(shown[field], figure[field])
        self.assertEqual(record["checked"], DATA["checked"])
        self.assertNotIn("about", record)

    def test_a_figure_that_moves_is_read_when_the_site_is_published(self):
        # Written by hand, the median stood at 93 s for a month while the
        # benchmark went to 5.0.
        live = {figure["live"]: figure for figure in DATA["progress"] if figure.get("live")}
        self.assertEqual(set(live), set(chronology_page.LIVE))
        self.addCleanup(chronology_page.LIVE.update, dict(chronology_page.LIVE))
        shown = lambda key: next(figure for figure in chronology_page.record(ROOT)["progress"] if figure["label"] == live[key]["label"])
        chronology_page.LIVE.update(deity=lambda tree: ("31%", "50 of 160 in the 30 days to Jan 5"), self_play=lambda tree: None)
        self.assertEqual((shown("deity")["now"], shown("deity")["was"]), ("31%", "0.7%"))
        # Its label says which games: over every kind of Deity game the rate is
        # half this, and Win Analytics has that one.
        self.assertIn("every victory allowed", shown("deity")["label"])
        self.assertEqual(shown("deity")["span"], "5 of the first 766, to Nov 15, then 50 of 160 in the 30 days to Jan 5")
        # What cannot be read stands as the file has it, and costs no publish.
        self.assertEqual({field: shown("self_play")[field] for field in ("now", "span")}, {field: live["self_play"][field] for field in ("now", "span")})

        def broken(tree):
            raise KeyError("tables")

        chronology_page.LIVE.update(deity=broken)
        with contextlib.redirect_stderr(io.StringIO()) as said:
            self.assertEqual(shown("deity")["now"], live["deity"]["now"])
        self.assertIn("not read again", said.getvalue())

    def test_the_live_figures_are_home_s_and_performance_s_own(self):
        import home_rankings
        import performance_page

        for module, name in ((home_rankings, "benchmark"), (performance_page, "newest_hour")):
            self.addCleanup(setattr, module, name, getattr(module, name))
        windows = [{"days": 7, "games": 38, "wins": 7}, {"days": 30, "games": 312, "wins": 84}, {"days": None, "games": 900, "wins": 90}]
        home_rankings.benchmark = lambda tree: {"to": "2026-12-16 12:24Z", "tables": {"on": {"levels": [{"level": 7, "windows": []}, {"level": 8, "windows": windows}]}}}
        performance_page.newest_hour = lambda tree: {"taken": "2026-12-22", "games": 11105, "p": [3.8, 5.0, 6.4]}
        self.assertEqual(chronology_page.deity(ROOT), ("27%", "84 of 312 in the 30 days to Dec 16"))
        self.assertEqual(chronology_page.self_play(ROOT), ("5.0 s", "11,105 in one hour on Dec 22"))
        # When Diplomatic-off 30d data and worker counts are present, both are disclosed.
        off_windows = [{"days": 30, "games": 100, "wins": 15}]
        home_rankings.benchmark = lambda tree: {
            "to": "2026-12-16 12:24Z",
            "tables": {
                "on": {"levels": [{"level": 8, "windows": windows}]},
                "off": {"levels": [{"level": 8, "windows": off_windows}]},
            },
        }
        performance_page.newest_hour = lambda tree: {"taken": "2026-12-22", "games": 11105, "p": [3.8, 5.0, 6.4], "workers": 16}
        self.assertEqual(chronology_page.deity(ROOT), ("27%", "84 of 312 in the 30 days to Dec 16 (Diplomatic victory off: 15%)"))
        self.assertEqual(chronology_page.self_play(ROOT), ("5.0 s", "11,105 in one hour on Dec 22, 16 at once"))
        # A handful of games is no rate, and no hour is no reading.
        windows[1].update(games=12, wins=6)
        performance_page.newest_hour = lambda tree: None
        self.assertEqual((chronology_page.deity(ROOT), chronology_page.self_play(ROOT)), (None, None))

    def test_only_a_major_milestone_carries_a_label(self):
        for row in self.record["milestones"]:
            with self.subTest(milestone=row["title"]):
                self.assertEqual("major" in row, "label" in row)
                self.assertEqual(set(row) - {"major", "label"}, {"date", "category", "title", "detail", "sources"})

    def test_a_source_is_worded_and_opens_where_it_can(self):
        source = chronology_page.source
        repo = "https://civvis.ai/github"
        self.assertEqual(source({"kind": "pr", "ref": 541}), {"kind": "pr", "label": "#541", "href": f"{repo}/pull/541"})
        first = "67c2dd97c21bda34b03a28aa98d530a5669cd4f7"
        self.assertEqual(source({"kind": "commit", "ref": first}), {"kind": "commit", "label": "67c2dd9", "href": f"{repo}/commit/{first}"})
        self.assertEqual(source({"kind": "release", "ref": "v0.6.0"}), {"kind": "release", "label": "v0.6.0", "href": f"{repo}/releases/tag/v0.6.0"})
        self.assertEqual(source({"kind": "data", "ref": "data/tournaments.json"}),
                         {"kind": "data", "label": "tournaments.json", "href": f"{repo}/blob/main/data/tournaments.json"})
        self.assertEqual(source({"kind": "video", "ref": "https://www.youtube.com/watch?v=iHlUWPIqr5g", "says": "the game"}),
                         {"kind": "video", "label": "the game", "href": "https://www.youtube.com/watch?v=iHlUWPIqr5g"})
        # A game has no address of its own: it is printed as its tag.
        self.assertEqual(source({"kind": "ledger", "ref": "lad-7"}), {"kind": "ledger", "label": "game lad-7"})
        self.assertEqual(source({"kind": "ledger", "ref": "results.jsonl", "says": "the ledger's results"}),
                         {"kind": "ledger", "label": "the ledger's results"})
        for row in self.record["milestones"]:
            for found in row["sources"]:
                self.assertTrue(found["label"])
                self.assertTrue(found.get("href", "https://").startswith("https://"))

    def test_a_line_out_of_shape_is_said(self):
        def wrong(change) -> list[str]:
            data = json.loads(json.dumps(DATA))
            change(data)
            return chronology_page.problems(data)

        self.assertTrue(wrong(lambda data: data["milestones"][3].update(date="2026-7-22")))
        self.assertTrue(wrong(lambda data: data["milestones"][3].update(date="2026-13-01")))
        self.assertTrue(wrong(lambda data: data["milestones"][3].update(category="speed")))
        self.assertTrue(wrong(lambda data: data["milestones"][3].update(detail=" ")))
        self.assertTrue(wrong(lambda data: data["milestones"][3].update(sources=[])))
        self.assertTrue(wrong(lambda data: data["milestones"][3].update(major=True)))  # no label
        self.assertTrue(wrong(lambda data: data["milestones"][3].update(sources=[{"kind": "pr", "ref": "541"}])))
        self.assertTrue(wrong(lambda data: data["milestones"][3].update(sources=[{"kind": "commit", "ref": "main"}])))
        # Two commits came to begin with the first one's seven digits.
        self.assertTrue(wrong(lambda data: data["milestones"][0].update(sources=[{"kind": "commit", "ref": "67c2dd9"}])))
        self.assertTrue(wrong(lambda data: data["milestones"][3].update(sources=[{"kind": "video", "ref": "https://example.com/v", "says": "it"}])))
        self.assertTrue(wrong(lambda data: data["milestones"][3].update(sources=[{"kind": "data", "ref": "docs/<b>.md"}])))
        self.assertTrue(wrong(lambda data: data["milestones"][3].update(sources=[{"kind": "wiki", "ref": "x"}])))
        self.assertTrue(wrong(lambda data: data["milestones"].reverse()))
        self.assertTrue(wrong(lambda data: data["categories"].append(dict(data["categories"][0]))))
        self.assertTrue(wrong(lambda data: data["progress"][0].pop("span")))
        self.assertTrue(wrong(lambda data: data["progress"][1].update(live="no such reading")))
        self.assertTrue(wrong(lambda data: data["progress"][1].update(span="one stretch of days")))
        self.assertTrue(wrong(lambda data: data.pop("milestones")))
        self.assertEqual(wrong(lambda data: None), [])

    def test_a_file_it_cannot_use_costs_the_page_its_record_and_not_the_publish(self):
        with tempfile.TemporaryDirectory() as scratch:
            tree = pathlib.Path(scratch)
            said = io.StringIO()
            with contextlib.redirect_stderr(said):
                self.assertIsNone(chronology_page.record(tree))
            self.assertIn("cannot be read", said.getvalue())
            (tree / "data").mkdir()
            broken = json.loads(json.dumps(DATA))
            broken["milestones"][0]["date"] = "yesterday"
            (tree / "data" / "chronology.json").write_text(json.dumps(broken), encoding="utf-8")
            said = io.StringIO()
            with contextlib.redirect_stderr(said):
                self.assertIsNone(chronology_page.record(tree))
            self.assertIn("The project starts", said.getvalue())
            page = tree / "index.html"
            page.write_text(PAGE, encoding="utf-8")
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(chronology_page.main(["chronology_page.py", str(tree), str(page)]), 0)
            self.assertIn('<script type="application/json" id="chronology-data">null</script>', page.read_text(encoding="utf-8"))

    def test_it_is_written_into_the_slot_and_cannot_close_it(self):
        filled = chronology_page.fill(PAGE, self.record)
        slot = chronology_page.SLOT.search(filled)
        self.assertEqual(json.loads(slot[2]), self.record)
        unsafe = json.loads(json.dumps(self.record))
        unsafe["milestones"][0]["title"] = "</script><script>alert(1)</script>"
        text = chronology_page.SLOT.search(chronology_page.fill(PAGE, unsafe))[2]
        self.assertNotIn("<", text)
        self.assertEqual(json.loads(text), unsafe)
        self.assertIsNone(chronology_page.fill("<p>no slot</p>", self.record))


class ThePage(unittest.TestCase):
    def test_it_is_under_charts_before_unreviewed_gen_ai_charts_and_ringed(self):
        self.assertIn("<title>Project Chronology · CIVVIS.ai</title>", PAGE)
        self.assertIn('<link rel="canonical" href="https://civvis.ai/charts/project-chronology/">', PAGE)
        nav = PAGE[PAGE.index('<nav class="site-nav"'):PAGE.index("</nav>")]
        # The charts: the thought exercises stand under them since 2026-12-25.
        menu = nav[nav.index('<div class="site-menu">'):nav.index('<span class="site-group">')]
        names = re.findall(r'<a class="site-link sub-link" href="([^"]+)"[^>]*>([^<]+)</a>', menu)
        # The last page under Charts/ until 2026-12-11, when General was
        # put after it (operator: "Add the live charts for these over time a
        # new chart/General"). Since 2026-12-20 General is the first and
        # Unreviewed Gen AI Charts is the one after this
        # (operator: "lets move tournaments under charts/. please
        # reorder: general, elo rankings, tournaments, win analytics, civ
        # analytics, civvis ai interpretability, civvis performance, project
        # chronology, less refined gen ai charts").
        self.assertEqual(names[-2:], [("./", "Project Chronology"), ("../unreviewed-gen-ai-charts/", "Unreviewed Gen AI Charts")])
        self.assertEqual(
            [name for _, name in names],
            ["General", "ELO Rankings", "Tournaments", "Win Analytics", "Civ Analytics", "Civ AI Interpretability",
             "CIVVIS Performance", "Project Chronology", "Unreviewed Gen AI Charts"],
        )
        self.assertIn('<a class="site-link sub-link" href="./" aria-current="page">Project Chronology</a>', nav)
        # Charts/ itself opens the folder's first page, as on every page:
        # General since 2026-12-20 (Civ Analytics from 2026-12-10).
        self.assertIn('<a class="site-link" href="../general/" ', nav)

    def test_every_other_page_lists_it_before_unreviewed_gen_ai_charts_with_the_same_words(self):
        said = ('title="The project&#8217;s milestones along a timeline: AI capability, simulator performance, new features.">Project Chronology</a>\n'
                '          <a class="site-link sub-link" href="')
        sources = sorted(source for source in set(re.findall(r'_page="\$source_tree/beta/([a-z_]+\.html)"', PUBLISH))
                         if (BETA / source).is_file())
        listing = [source for source in sources if "Project Chronology</a>" in (BETA / source).read_text(encoding="utf-8")]
        # Discovered: Home, Tournaments and the other seven pages of Charts/.
        self.assertGreaterEqual(len(listing), 10)
        for source in listing:
            if source == "chronology.html":
                continue
            with self.subTest(page=source):
                self.assertIn(said, (BETA / source).read_text(encoding="utf-8"))

    def test_it_opens_on_one_line(self):
        main = PAGE[PAGE.index('<main class="shell">'):PAGE.index("</main>")]
        self.assertEqual(main.count('<p class="intro">'), 1)
        intro = main[main.index('<p class="intro">'):main.index("</p>")]
        self.assertLess(len(re.sub(r"\s+", " ", re.sub(r"<[^>]+>", "", intro))), 220)

    def test_a_copy_with_no_record_says_so_in_one_sentence(self):
        self.assertIn('<script type="application/json" id="chronology-data">null</script>', PAGE)
        self.assertIn('<p class="chr-empty" id="chr-empty">', PAGE)
        self.assertIn('<div class="chr-record" id="chr-record" hidden>', PAGE)
        code = script()
        self.assertIn('document.getElementById("chr-empty").hidden = true;', code)
        self.assertIn('document.getElementById("chr-record").hidden = false;', code)

    def test_it_has_the_figures_the_switches_the_timeline_and_the_list_in_that_order(self):
        main = PAGE[PAGE.index('<main class="shell">'):PAGE.index("</main>")]
        order = [main.index(mark) for mark in (
            'id="chr-tiles"', 'id="chr-cats"', 'id="chr-svg"', 'id="chr-order"', 'id="chr-months"', 'id="chr-note"')]
        self.assertEqual(order, sorted(order))
        # One row of switches over everything they scope, none in a card; the
        # order is the list's alone. Over the timeline, which it does not
        # turn, it took a row of its own at 1280 px.
        filters = main[main.index('<div class="chr-filters">'):main.index('<section class="chr-card"')]
        self.assertEqual(filters.count('class="chr-seg"'), 1)
        listed = main[main.index('id="chr-list-title"'):main.index('id="chr-months"')]
        self.assertIn('<button type="button" data-order="oldest" aria-pressed="true" title="List milestones chronologically from project start to today">Oldest first</button>', listed)
        self.assertIn('<button type="button" data-order="newest" aria-pressed="false" title="List the most recent milestones first">Newest first</button>', listed)

    def test_the_slot_is_data_and_never_markup(self):
        code = script()
        for unsafe in ("innerHTML", "outerHTML", "insertAdjacentHTML", "document.write", "eval("):
            self.assertNotIn(unsafe, code)
        self.assertIn("textContent", code)
        # An address becomes a link only when it is https.
        self.assertIn('source.href.startsWith("https://")', code)
        self.assertIn('link.rel = "noreferrer";', code)

    def test_the_categories_wear_three_hues_and_the_grey(self):
        root = PAGE[PAGE.index("  :root {"):PAGE.index("  }", PAGE.index("  :root {"))]
        for token in ("--c-capability: #3987e5;", "--c-performance: #d95926;", "--c-features: #199e70;", "--c-other: #93a3b5;"):
            self.assertIn(token, root)
        for key, _ in CATEGORIES:
            self.assertIn(f"  .chr-{key} {{ --c: var(--c-{key}); }}\n", PAGE)
        # Text never wears a category's colour: only a swatch and a dot do.
        style = PAGE[PAGE.index("<style>"):PAGE.index("</style>")]
        wearing = re.findall(r"^\s*([^{}\n]+)\{[^}]*var\(--c[,)][^}]*\}", style, re.M)
        self.assertEqual(sorted(name.strip() for name in wearing), [".chr-dot", ".chr-swatch"])

    def test_a_dot_is_a_link_to_its_line_with_room_to_hit(self):
        code = script()
        self.assertIn('href: `#chr-m-${milestone.at}`', code)
        self.assertIn("item.id = `chr-m-${milestone.at}`;", code)
        self.assertIn('svg("circle", { class: "chr-hit", cx: dot.cx, cy: dot.cy, r: 12 })', code)
        self.assertIn('mark.setAttribute("aria-label", `${milestone.date}, ${lane.category.name}: ${milestone.title}`);', code)
        for event in ('"pointerenter"', '"focus"', '"pointerleave"', '"blur"'):
            self.assertIn(f"mark.addEventListener({event}", code)

    def test_publish_places_it_fills_it_and_the_check_knows_it(self):
        self.assertIn('chronology_page="$source_tree/beta/chronology.html"', PUBLISH)
        self.assertIn('chronology_at="$(address "$chronology_page" charts/project-chronology)"', PUBLISH)
        self.assertIn('  fill chronology_page.py "$out/$chronology_at/index.html"\n  pages+=("$chronology_at")', PUBLISH)
        self.assertIn("  without+=(project-chronology)", PUBLISH)
        # Last of Charts/ in the lane's list, after Unreviewed Gen AI Charts.
        self.assertLess(PUBLISH.index('pages+=("$random_at")'), PUBLISH.index('pages+=("$chronology_at")'))
        self.assertEqual(verify.PAGES["charts/project-chronology"], b'id="chronology-data"')
        self.assertIn(verify.PAGES["charts/project-chronology"], PAGE.encode())
        self.assertIn('btn.title = "Clear category, Major only, and search filters to show all milestones";', PAGE)


if __name__ == "__main__":
    unittest.main()
