#!/usr/bin/env python3
"""The Performance page: the fastest game on video and how long a self-play game takes."""

from __future__ import annotations

import contextlib
import datetime
import html
import io
import json
import os
import pathlib
import re
import shutil
import tempfile
import time
import unittest

import performance_page
import speedup_timeline
from pages_draw_test import browser, opened

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
PAGE = (BETA / "performance.html").read_text(encoding="utf-8")
MARKUP, SCRIPT = PAGE.split('<script type="application/json" id="performance-data">', 1)
LANDING = (BETA / "landing.html").read_text(encoding="utf-8")
RESEARCH = (BETA / "research.html").read_text(encoding="utf-8")
TOURNAMENTS = (BETA / "tournaments.html").read_text(encoding="utf-8")
VIEWER = (ROOT / "web" / "index.html").read_text(encoding="utf-8")
PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")

HEADER = {
    "kind": "header",
    "speed": "online",
    "turns": 250,
    "players": 6,
    "map": "continents",
    "all_seats": True,
    "build": {"commit": "39c314e77f0000da86f136cb2221973742f9a197"},
}


def seats(seed: int, secs: float, turn: int = 200, victory: str = "science") -> list[dict]:
    """A game's rows as the gene screen writes them: one per seat, each with
    the game's whole wall time."""
    return [{"kind": "game", "seed": seed, "seat": seat, "secs": secs, "turn": turn, "victory": victory} for seat in range(6)]


def batch(root: pathlib.Path, name: str, games: list[list[dict]], header: dict = HEADER, finished: bool = True, ended: str | None = None, rows: str = "rows-continuous.jsonl") -> pathlib.Path:
    directory = root / name
    directory.mkdir(exist_ok=True)
    lines = [header] + [row for game in games for row in game]
    file = directory / rows
    file.write_text("".join(json.dumps(line) + "\n" for line in lines), encoding="utf-8")
    if finished:
        (directory / "analysis.json").write_text("{}", encoding="utf-8")
    if ended:
        stamp = datetime.datetime.fromisoformat(ended + "T12:00:00+00:00").timestamp()
        os.utime(file, (stamp, stamp))
    return directory


class GameTimes(unittest.TestCase):
    def test_the_percentiles_are_the_five_asked_for_in_their_order(self):
        # Operator 2026-11-21: "p1, p10, p50, p90, p99 times for games".
        self.assertEqual(performance_page.PERCENTILES, [1, 10, 50, 90, 99])
        self.assertIn("const PERCENTILES = [1, 10, 50, 90, 99];", PAGE)

    def test_a_percentile_is_the_nearest_rank_on_the_games(self):
        hundred = [float(n) for n in range(1, 101)]
        self.assertEqual([performance_page.percentile(hundred, p) for p in (1, 10, 50, 90, 99)], [1.0, 10.0, 50.0, 90.0, 99.0])
        # Five games: the 1st and the 10th percentile are the fastest game,
        # the 50th the middle one, the 90th and 99th the slowest.
        five = [10.0, 20.0, 30.0, 40.0, 50.0]
        self.assertEqual([performance_page.percentile(five, p) for p in (1, 10, 50, 90, 99)], [10.0, 10.0, 30.0, 50.0, 50.0])
        self.assertEqual(performance_page.percentile([7.5], 99), 7.5)

    def test_a_span_of_time_is_a_twentieth_of_a_tenfold(self):
        self.assertEqual(performance_page.SPANS_PER_TENFOLD, 20)
        self.assertEqual(performance_page.span(10.0), 20)
        self.assertEqual(performance_page.span(99.9), 39)
        self.assertEqual(performance_page.span(100.0), 40)
        self.assertEqual(performance_page.span(8.3), 18)

    def test_the_snapshot_holds_a_game_per_seed_of_the_finished_batches_of_the_one_table(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = pathlib.Path(scratch)
            old = batch(root, "20261101T000000Z-aaaa", [seats(1, 400.0, 220), seats(2, 600.0, 240)], ended="2026-11-02")
            # The same seed again in the batch's second file is the same game.
            batch(root, old.name, [seats(2, 600.0, 240), seats(3, 500.0, 230, "culture")], ended="2026-11-02", rows="rows-deadline-cutoff.jsonl")
            batch(root, "20261120T000000Z-bbbb", [seats(11, 80.0, 200), seats(12, 20.0, 100, "culture"), seats(13, 120.0, 240)], ended="2026-11-20")
            batch(root, "20261121T000000Z-cccc", [seats(21, 60.0, 200), seats(22, 90.0, 180)], ended="2026-11-21")
            # Still being played: no analysis yet, so it is left out.
            batch(root, "20261122T000000Z-dddd", [seats(31, 1.0)], finished=False)
            # Another table, and a directory that is not a batch.
            batch(root, "20261119T000000Z-eeee", [seats(41, 1.0)], header={**HEADER, "turns": 500})
            batch(root, "notes", [seats(51, 1.0)])
            # A row with no time, or a time that is not one, is not a game.
            batch(root, "20261118T000000Z-ffff", [seats(61, 0.0), seats(62, float("nan")), [{"kind": "game", "seed": 63, "turn": 9}]])
            snap = performance_page.snapshot(root)

        self.assertEqual([b["batch"] for b in snap["batches"]], ["20261101T000000Z-aaaa", "20261120T000000Z-bbbb", "20261121T000000Z-cccc"])
        first, second, third = snap["batches"]
        self.assertEqual((first["games"], first["began"], first["ended"], first["commit"]), (3, "2026-11-01", "2026-11-02", "39c314e77"))
        self.assertEqual(first["p"], [400.0, 400.0, 500.0, 600.0, 600.0])
        self.assertEqual(second["fastest"], {"secs": 20.0, "turn": 100, "victory": "culture"})
        self.assertEqual((second["turns"], second["a_turn"]), (200, 0.4))
        self.assertNotIn("spans", second)

        windows = snap["windows"]
        self.assertEqual(list(windows), ["latest", "7", "all"])
        # The newest finished batch alone.
        self.assertEqual((windows["latest"]["batches"], windows["latest"]["games"]), (["20261121T000000Z-cccc"], 2))
        self.assertEqual(windows["latest"]["p"], [60.0, 60.0, 60.0, 90.0, 90.0])
        # Seven days counted back from its last game: the batch of the 1st is out.
        self.assertEqual(windows["7"]["batches"], ["20261120T000000Z-bbbb", "20261121T000000Z-cccc"])
        self.assertEqual((windows["7"]["games"], windows["7"]["from"], windows["7"]["to"]), (5, "2026-11-20", "2026-11-21"))
        self.assertEqual(windows["7"]["p"], [20.0, 20.0, 80.0, 120.0, 120.0])
        self.assertEqual(windows["7"]["fastest"], {"secs": 20.0, "turn": 100, "victory": "culture", "batch": "20261120T000000Z-bbbb"})
        self.assertEqual((windows["all"]["games"], windows["all"]["slowest"]), (8, 600.0))
        # A window's games are counted in spans of time for its chart.
        self.assertEqual(windows["latest"]["spans"], {"35": 1, "39": 1})
        self.assertEqual(sum(windows["all"]["spans"].values()), 8)

        # The file holds a line per window and per batch, and reads back whole.
        text = performance_page.written(snap)
        self.assertEqual(json.loads(text), snap)
        self.assertEqual(len([line for line in text.splitlines() if line.startswith('{"batch"')]), 3)
        self.assertEqual(len([line for line in text.splitlines() if line.startswith('  "')]), 3)

    def test_the_committed_snapshot_is_whole(self):
        snap = json.loads((ROOT / performance_page.SELF_PLAY).read_text(encoding="utf-8"))
        self.assertEqual(snap["percentiles"], performance_page.PERCENTILES)
        self.assertEqual(snap["spans_per_tenfold"], performance_page.SPANS_PER_TENFOLD)
        self.assertEqual(list(snap["windows"]), performance_page.WINDOWS)
        names = [b["batch"] for b in snap["batches"]]
        self.assertEqual(names, sorted(names))
        self.assertTrue(all(performance_page.BATCH.fullmatch(name) for name in names))
        for held in [*snap["batches"], *snap["windows"].values()]:
            self.assertEqual(len(held["p"]), 5)
            self.assertEqual(held["p"], sorted(held["p"]))
            self.assertLessEqual(held["fastest"]["secs"], held["p"][0])
            self.assertLessEqual(held["p"][4], held["slowest"])
            self.assertGreater(held["games"], 0)
        for window in snap["windows"].values():
            self.assertEqual(sum(window["spans"].values()), window["games"])
            self.assertTrue(set(window["batches"]) <= set(names))
        self.assertEqual(snap["windows"]["latest"]["batches"], [names[-1]])
        self.assertEqual(snap["windows"]["all"]["games"], sum(b["games"] for b in snap["batches"]))


class RecordVideos(unittest.TestCase):
    def test_the_videos_are_youtube_links_the_fastest_first(self):
        listed = [
            {"video": "https://www.youtube.com/watch?v=C4wAsdenSpI", "seconds": 52, "time": "52 seconds", "posted": "2026-11-11", "title": "A full match"},
            {"video": "https://youtu.be/iHlUWPIqr5g?t=2", "seconds": 6, "time": "under 6 seconds", "posted": "2026-11-21", "title": "Under six"},
            {"video": "https://www.youtube.com/watch?v=2K2mHKYZ9Rg&list=PLPI7k77hCAR4", "seconds": 14, "posted": "2026-11-13", "title": "Earlier the same day"},
            {"video": "https://www.youtube.com/watch?v=9c8m87e3rCg", "seconds": 14, "posted": "2026-11-14", "title": "Later"},
            # Not a YouTube link, no time, and not an entry at all: left out.
            {"video": "https://example.com/watch?v=iHlUWPIqr5g", "seconds": 1},
            {"video": "https://www.youtube.com/watch?v=ub-F9qgqLAA"},
            {"video": "https://www.youtube.com/watch?v=ub-F9qgqLAA", "seconds": True},
            "https://www.youtube.com/watch?v=ub-F9qgqLAA",
        ]
        with contextlib.redirect_stderr(io.StringIO()) as said:
            videos = performance_page.videos(listed)
        self.assertEqual([v["id"] for v in videos], ["iHlUWPIqr5g", "9c8m87e3rCg", "2K2mHKYZ9Rg", "C4wAsdenSpI"])
        self.assertEqual(videos[0]["video"], "https://www.youtube.com/watch?v=iHlUWPIqr5g")
        self.assertEqual((videos[0]["time"], videos[1]["time"]), ("under 6 seconds", "14 seconds"))
        self.assertEqual(said.getvalue().count("left out"), 4)
        self.assertEqual(performance_page.videos(None), [])

    def test_the_committed_videos_are_all_carried_and_the_record_is_the_fastest(self):
        listed = json.loads((ROOT / performance_page.VIDEOS).read_text(encoding="utf-8"))["videos"]
        with contextlib.redirect_stderr(io.StringIO()) as said:
            videos = performance_page.videos(listed)
        self.assertEqual(said.getvalue(), "")
        self.assertEqual(len(videos), len(listed))
        self.assertEqual(len({v["id"] for v in videos}), len(videos))
        self.assertEqual(videos[0]["seconds"], min(v["seconds"] for v in listed))
        for video in videos:
            self.assertTrue(video["title"] and video["time"])
            self.assertRegex(video["posted"], r"^\d{4}-\d{2}-\d{2}$")


class TheSpeedup(unittest.TestCase):
    """The page's first part (operator 2026-11-22: "at the top of civvis
    performance we want to calculate a multiplier on the theoretical and
    experimetnal throughput of the simualtor. and the calculations. baeline
    is 5 hrs for manually played game. please add the deity computer control,
    deity self-play, civvis self-play. how much has civvis self-play speed up
    over my manual 5 hr games? add this info, maybe in tables to the top")."""

    SECTION = PAGE[PAGE.index('<section class="res-section" id="perf-speedup"'):PAGE.index('<section class="res-section" id="perf-headless"')]

    def test_the_record_carries_the_worked_tables_and_the_line_of_one_ledger(self):
        # The computer control stop reads its benchmark's record from the
        # run ledger where the clone holds it, and a bare copy of the
        # readings holds none: both are read here as a clone without it.
        held = speedup_timeline.control_times.control
        speedup_timeline.control_times.control = lambda source: None
        self.addCleanup(setattr, speedup_timeline.control_times, "control", held)
        # And the self-play stops their benchmark hours, likewise.
        hours = speedup_timeline.self_play_hours.self_play
        speedup_timeline.self_play_hours.self_play = lambda source: None
        self.addCleanup(setattr, speedup_timeline.self_play_hours, "self_play", hours)
        with contextlib.redirect_stderr(io.StringIO()):
            record = performance_page.performance(ROOT)
        self.assertEqual(record["speedup"], speedup_timeline.worked(ROOT))
        # And the same readings as a line, the part under the tables
        # (`beta/speedup_timeline_test.py` pins it): its number is the
        # tables'.
        self.assertEqual(record["timeline"], speedup_timeline.timeline(ROOT))
        self.assertEqual(record["speedup"]["answer"]["all"], record["timeline"]["speedup"])
        # A revision with the readings and nothing else still has its page.
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()) as said:
            root = pathlib.Path(scratch)
            (root / "data/performance").mkdir(parents=True)
            for name in ("speedup_timeline.json", "games_per_minute.json", "processors.json"):
                (root / "data/performance" / name).write_text((ROOT / "data/performance" / name).read_text(encoding="utf-8"), encoding="utf-8")
            alone = performance_page.performance(root)
            # Without the list of processors the two tables stand as they
            # were and the third is not drawn, nor the cloud's cost, which
            # is worked out from the measured processor's score.
            (root / speedup_timeline.PROCESSORS).unlink()
            unlisted = performance_page.performance(root)
        self.assertEqual((alone["speedup"], alone["windows"], alone["videos"]), (record["speedup"], {}, []))
        self.assertNotIn("no speedup readings", said.getvalue())
        self.assertTrue(record["speedup"]["processors"]["rows"])
        self.assertTrue(record["speedup"]["cloud"]["rows"])
        bare = {key: value for key, value in record["speedup"].items() if key not in ("processors", "cloud")}
        bare["goals"] = [{key: value for key, value in goal.items() if key != "cost"} for goal in bare["goals"]]
        self.assertEqual(unlisted["speedup"], bare)
        # And one without them says so and shows the rest.
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()) as said:
            root = pathlib.Path(scratch)
            (root / "data/performance").mkdir(parents=True)
            (root / performance_page.VIDEOS).write_text((ROOT / performance_page.VIDEOS).read_text(encoding="utf-8"), encoding="utf-8")
            without = performance_page.performance(root)
        self.assertIsNone(without["speedup"])
        self.assertTrue(without["videos"])
        self.assertIn("no speedup readings", said.getvalue())

    def test_it_is_the_first_part_of_the_page_and_shows_only_when_filled(self):
        record = PAGE[PAGE.index('<div class="res-record" id="perf-record" hidden>'):]
        # Under the speed timeline, the page's first part since 2026-11-27
        # (operator: "move civ game speedup - synthetic data pipeline up to
        # the top of civvis.ai performance"), and the computer control chart
        # (`control_times_test.py`). Each way of playing over time stands
        # before the tables since 2026-12-24, which are folded (operator:
        # "Headline, trend, then folds"). The headless game stands right
        # under the tables since 2026-12-09: they are the sums, and it is
        # the simulator's two ends as they were run.
        self.assertEqual(re.findall(r'<section class="res-section" id="([\w-]+)"', record),
                         ["perf-line", "perf-control", "perf-history", "perf-speedup", "perf-headless", "perf-path", "perf-video", "perf-times"])
        self.assertIn('<section class="res-section" id="perf-speedup" aria-labelledby="perf-speedup-title" hidden>', PAGE)
        self.assertIn('document.getElementById("perf-speedup").hidden = false;', PAGE)
        # The sentence, the tiles, one game at a time, the machine, the
        # same benchmarks processor by processor, then what renting the
        # rest of the way to the goals is estimated to cost.
        order = ['id="perf-speed-lede"', 'id="perf-speed-tiles"', 'id="perf-games-table"', 'id="perf-throughput"', 'id="perf-throughput-table"',
                 'id="perf-processors"', 'id="perf-processors-table"', 'id="perf-cloud"', 'id="perf-cloud-table"', 'id="perf-from"']
        places = [self.SECTION.index(mark) for mark in order]
        self.assertEqual(places, sorted(places))
        self.assertIn("One machine, every core: experimental and theoretical throughput", self.SECTION)
        self.assertIn("Theoretical is a calculation, not a run", self.SECTION)

    def test_every_way_of_playing_in_the_readings_has_its_name(self):
        ways = dict(re.findall(r'^      (\w+): \["([^"]+)", "[^"]+"\],$', PAGE, flags=re.M))
        shown = speedup_timeline.worked(ROOT)
        # Every stop with a row of its own, and the every-core stop, which
        # the charts of each way of playing over time name.
        self.assertEqual(list(ways), [row["key"] for row in shown["games"]] + ["all_cores"])
        # The operator's own words for the stops (2026-11-24: "human player
        # 5 hrs, Firaxis Computer control ..., Firaxis self-play ..., CIVVIS
        # self-play, "Parallel games, M5 Max, all 18 cores""). The game
        # against simulated Deity rivals is not one of them and says so.
        # The control stop is named as he named it later that day ("lets
        # also call Firaxis computer Control inside CIVVIS->Firaxis computer
        # control"), the arrow drawn as one, here as on the line under them.
        # The first is his own play and says so ("By "Human Player" change
        # it to "Human Player (me)" with subtitle note: Some are faster,
        # some are slower. I'm a bit on the slower side but 5h seems
        # reasonable."): the name here as on the line, and his note in
        # what a pointer held over the row says, where the tables keep
        # every stop's sentence.
        self.assertEqual((ways["hand"], ways["control"], ways["firaxis_self_play"], ways["self_play"], ways["all_cores"]),
                         ("Human Player (me)", "CIVVIS → Firaxis computer control", "Firaxis self-play", "CIVVIS self-play", "Parallel games"))
        self.assertIn('hand: ["Human Player (me)", "One person plays one game of Civilization VI. The baseline. Some are faster, some are slower. I’m a bit on the slower side but 5h seems reasonable."],', PAGE)
        self.assertEqual(ways["deity_sim"], "CIVVIS against Deity rivals")
        self.assertIn('if (row.worked) name.firstChild.after(" ", el("span", "perf-kind is-estimate", "Worked out, not timed"));', PAGE)
        # Every kind of throughput row, and every basis of a theory, is worded.
        self.assertIn('const KINDS = { measured: "Experimental", theory: "Theoretical", goal: "Goal" };', PAGE)
        told = PAGE[PAGE.index("const TOLD = {"):PAGE.index("const through =")]
        for row in shown["throughput"]:
            self.assertIn(f"\n        {row.get('basis') or row['kind']}: (row) =>", told)
        # The multiplier is the first figure beside the name in both tables.
        # The third, processor by processor, has its head written with its
        # rows (a column for each one-core way of playing).
        heads = re.findall(r"<thead>(.*?)</thead>", self.SECTION, flags=re.S)
        self.assertEqual(len(heads), 4)
        for head in heads[:2]:
            self.assertEqual(re.findall(r"<th[^>]*>([^<]+)</th>", head)[1], "Faster than by hand")
            self.assertRegex(head, r'<th scope="col" class="perf-sum" title="[^"]+">The calculation</th>')
        self.assertEqual(heads[2], "")
        # The fourth is the cloud's cost: what is rented, the speedup it
        # adds, the machines, the sum, and the price for an hour and a year.
        self.assertEqual(re.findall(r"<th[^>]*>([^<]+)</th>", heads[3]),
                         ["Rented", "Speedup it adds", "Machines", "The calculation", "An hour, list price", "An hour, spot price", "A year, list price"])

    def test_the_benchmarks_stand_processor_by_processor_under_the_machine(self):
        # Operator 2026-11-22: "Add in a theoretical 9980, performance and
        # m5 ultra, m6. we should have a table in civvis performance that
        # has our benchmarks (and age) across each processor. we should
        # also list the single thread score and multithread score from the
        # website".
        self.assertIn('<details class="res-kind res-fold" id="perf-processors" hidden>', self.SECTION)
        self.assertIn('document.getElementById("perf-processors").hidden = false;', PAGE)
        self.assertIn('<table class="rank-table perf-sum-table perf-proc-table" id="perf-processors-table">', self.SECTION)
        self.assertIn("Theoretical is a calculation from two scores, not a run.", self.SECTION)
        script = PAGE[PAGE.index("// The same benchmarks, processor by processor"):PAGE.index("// How each figure was measured: the reading's own account.")]
        # The multiplier beside the name as in the tables above, the run it
        # comes from, each one-core way of playing, his two scores, the age.
        self.assertIn('["Processor", "Faster than by hand", "Games a minute, every core"].forEach(column);', script)
        self.assertIn('for (const key of played) column(way(key) + ", one core");', script)
        self.assertIn('["Single thread score", "Multithread score", "Benchmark age"].forEach(column);', script)
        # A row is a run or a calculation, said beside its name in the words
        # of the table above, and a figure worked out has its sum under it.
        self.assertIn('el("span", "perf-kind is-" + kind, KINDS[kind])', script)
        self.assertIn('figured(every.a_minute, every.kind === "theory" ? every.sum : "counted in a run")', script)
        self.assertIn('game.kind === "theory" ? game.sum : game.kind === "worked" ? "worked out: " + text(game.sum) : "measured"', script)
        # The age is counted on the day the page is read, from the day of
        # the oldest reading the row rests on.
        self.assertIn("Math.floor((Date.now() - then) / DAY)", script)
        self.assertIn('age.append(el("b", "", old(row.taken))', script)
        # A score links the website's page it was read on, and an address
        # from the slot is checked for its shape before it is one.
        self.assertIn("if (!ADDRESS.test(String(address))) return document.createTextNode(words);", script)
        self.assertIn("single.append(linked(text(row.single_thread) || \"—\", row.page));", script)
        self.assertIn("multi.append(linked(text(row.multithread) || \"—\", row.page));", script)
        for row in speedup_timeline.worked(ROOT)["processors"]["rows"]:
            self.assertRegex(row["page"], r"^https://[\w.-]+/[\w/.?=&+%-]*$")
        # The website says for itself how a score is read, with the other
        # accounts of how a figure was measured.
        self.assertIn('const name = el("dt", "", "Single thread and multithread scores");', PAGE)
        self.assertIn('from.append(name, el("dd", "", text(site.from)));', PAGE)

    def test_the_goals_are_tiles_and_rows_and_the_cloud_s_cost_says_whose_estimate_it_is(self):
        # Operator 2026-11-22: "Addd 1 billion x to the scaling scale as
        # well. we should also estimate the cloud cost in $ to fill i nthe
        # remaining amount (note that this is a Fable 5.2 best estimate of
        # the numbers)".
        shown = speedup_timeline.worked(ROOT)
        # The billion went on 2026-11-24: "Change the timeline to just scale
        # to 1,000,000x (drop the 1bX)."
        self.assertEqual([goal["words"] for goal in shown["goals"]], ["1 million x"])
        # A rented machine is taken to reach the share of its cores our own
        # every-core run reached, and the words over the table say so.
        self.assertIn('(cloud.scaling ? ". A machine is taken to reach " + text(cloud.scaling) + " of its cores times that, the share CIVVIS’s own every-core run reached: "', PAGE)
        script = PAGE[PAGE.index("// ---- How many times faster than a game played by hand"):PAGE.index("// ---- The same figures as a line")]
        # A tile for every goal, with what renting the rest of the way costs.
        self.assertIn("for (const goal of goals) {", script)
        self.assertIn('tile("Goal", text(goal.words || goal.times), "a game every " + text(goal.time),', script)
        self.assertIn('(goal.cost ? ". Renting the rest: about " + text(goal.cost) + " an hour." : "")', script)
        self.assertIn(".perf-speed-tiles { grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); }", PAGE)
        # A goal of the whole line is a row of the throughput table.
        self.assertIn('row.whole ? text(row.times) + " in all" : "A game every " + text(row.one_game)', script)
        # The cloud's cost is hidden until the slot has it, opens on whose
        # estimate it is, and no name is written in the page: it is the
        # slot's.
        self.assertIn('<details class="res-kind res-fold" id="perf-cloud" hidden>', self.SECTION)
        self.assertIn("The rest of the way, rented: an estimate of the cloud cost", self.SECTION)
        self.assertIn('el("b", "", "A best estimate by " + text(cloud.by) + (cloud.taken ? ", " + day(cloud.taken) : "") + "."),', script)
        self.assertIn('" Not a quote and not a run: nothing has been played in a cloud. "', script)
        self.assertIn('document.getElementById("perf-cloud").hidden = false;', script)
        written = re.sub(r"(?<!:)//.*", "", re.sub(r"<!--.*?-->", "", self.SECTION + script, flags=re.S))
        self.assertIn("A best estimate by", written)
        self.assertNotIn("Fable", written)
        # Each figure of a row has its sum under it, and the estimate gives
        # its own account with the others.
        for cell in ("summed(row.rest, row.rest_sum, \"perf-times\")", "summed(row.an_hour, row.an_hour_sum)", "summed(row.spot_an_hour, row.spot_an_hour_sum)",
                     'el("td", "perf-sum", text(row.machines_sum))', 'el("td", "perf-sum", text(cloud.times_sum))'):
            self.assertIn(cell, script)
        self.assertIn('from.append(name, el("dd", "", text(cloud.from)));', script)
        self.assertEqual(shown["cloud"]["by"], "Claude Fable 5.2")

    def test_no_figure_is_written_into_the_page(self):
        # Every one is the slot's, so the page cannot say a figure the
        # readings do not, and cannot disagree with the line under it.
        text = html.unescape(re.sub(r"<[^>]+>", " ", re.sub(r"<!--.*?-->", "", self.SECTION, flags=re.S)))
        self.assertIsNone(re.search(r"\d", text), re.findall(r".{0,20}\d.{0,20}", text)[:3])
        script = PAGE[PAGE.index("// ---- How many times faster than a game played by hand"):PAGE.index("// ---- The same figures as a line")]
        for unsafe in ("innerHTML", "insertAdjacentHTML", "outerHTML"):
            self.assertNotIn(unsafe, script)
        # But for the operator's note on his own play, his words as he wrote
        # them (2026-11-24: "Some are faster, some are slower. I'm a bit on
        # the slower side but 5h seems reasonable."), in what a pointer held
        # over the first row says. Its figure is held to that row's reading.
        note = "Some are faster, some are slower. I’m a bit on the slower side but 5h seems reasonable."
        self.assertEqual(script.count(note), 1)
        self.assertIsNone(re.search(r"\d[\d,.]*\s*(x|s|min|h)\b", re.sub(r"//.*", "", script.replace(note, ""))))
        hand = {row["key"]: row for row in speedup_timeline.worked(ROOT)["games"]}["hand"]
        self.assertEqual(re.findall(r"\d[\d,.]*\s*(?:x|s|min|h)\b", note), [hand["time"].replace(" ", "")])


class EachWayOverTime(unittest.TestCase):
    """Operator 2026-11-24: "in civvis performance, we should have charts
    studying the improvements rates of each of these over time"."""

    SECTION = PAGE[PAGE.index('<section class="res-section" id="perf-history"'):PAGE.index('<section class="res-section" id="perf-speedup"')]
    SCRIPT = PAGE[PAGE.index("// ---- Each way of playing over time"):PAGE.index("// ---- The path through one game")]

    def test_the_record_carries_every_stop_s_readings_and_pace(self):
        shown = performance_page.performance(ROOT)
        self.assertEqual(shown["history"], speedup_timeline.history(ROOT))
        self.assertEqual([row["key"] for row in shown["history"]["rows"]], ["control", "firaxis_self_play", "self_play", "all_cores"])
        with tempfile.TemporaryDirectory() as scratch:
            # A tree with nothing to read has no charts and no page.
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertIsNone(performance_page.performance(pathlib.Path(scratch)))

    def test_the_charts_under_the_line_are_drawn_after_the_page_s_first_picture(self):
        # Each asked its width while the whole record was hidden, so the
        # answer was nought, and all were drawn before the page was seen.
        stage, dev = pathlib.Path(tempfile.mkdtemp(prefix="civvis-first-")), browser(self)
        self.addCleanup(shutil.rmtree, stage, ignore_errors=True)
        control = {"days": [{"day": f"2026-12-{day}", "games": 3, "p": [600, 700, 800], "a_turn": [3, 4, 5]} for day in (21, 22)], "week": {"from": "2026-12-21", "to": "2026-12-22", "games": 6, "p": [600, 700, 800]}}
        record = {**performance_page.performance(ROOT), "control": control, "turn": WhereATurnGoes.READING}
        (stage / "index.html").write_text(performance_page.fill(PAGE, record), encoding="utf-8")
        dev.call("Page.addScriptToEvaluateOnNewDocument", {"source": """window.look = () => ["#perf-line *", "#perf-control-plot svg", "#perf-trends svg", "#perf-path-plot svg", "#perf-turn-plot svg"]
            .map((all) => document.querySelectorAll(all).length);
          addEventListener("DOMContentLoaded", () => requestAnimationFrame(() => setTimeout(() => { window.first = look(); })));"""})

        def seen(at: str) -> tuple:
            dev.call("Page.navigate", {"url": "about:blank"})
            opened(dev, (stage / "index.html").as_uri() + at, 1280)
            until = time.time() + 10
            while time.time() < until and not dev.evaluate("!!window.first"):
                time.sleep(0.02)
            return dev.evaluate("window.first"), dev.evaluate("look()")

        first, after = seen("")
        self.assertGreater(min(after), 0, after)
        self.assertEqual(first, [after[0], 0, 0, 0, 0])
        # A link into the page lands where its part will stay.
        self.assertEqual(seen("#perf-path"), (after, after))

    def test_it_is_a_small_chart_for_each_stop_shown_only_when_filled(self):
        self.assertIn('<section class="res-section" id="perf-history" aria-labelledby="perf-history-title" hidden>', PAGE)
        self.assertIn('<div class="perf-trends" id="perf-trends"></div>', self.SECTION)
        self.assertIn('document.getElementById("perf-history").hidden = false;', self.SCRIPT)
        # One chart a stop, each over its own run of days and on its own
        # scale of seconds; never two scales on one chart.
        self.assertIn("for (const row of trends) {", self.SCRIPT)
        self.assertIn("const from = earliest - (earliest === latest ? DAY_MS : 0), to = latest + (earliest === latest ? DAY_MS : 0);", self.SCRIPT)
        self.assertIn("Math.log10(s)", self.SCRIPT)
        # Two lines on a chart are told apart by a key as well as colour,
        # and the second colour is the page's own second, not a new one.
        self.assertIn('const COLOURS = { readings: "var(--series)", days: "var(--series)", tournament: "var(--series-2)", hours: "var(--series-3)", production: "var(--series-3)" };', self.SCRIPT)
        # The key opens the line's own pace, so its name is said once.
        self.assertIn('if (row.lines.length > 1) pace.append(el("i", MARKS[line.kind] || ""), (LINES[line.kind] || text(line.kind)) + ": ");', self.SCRIPT)
        self.assertNotIn("perf-keys", self.SCRIPT)
        for mark in ("second", "third"):
            self.assertIn(f".perf-trend-pace i.is-{mark} {{ background: var(--series-{2 if mark == 'second' else 3}); }}", PAGE)
        # The days' line is not drawn over a stretch with no games.
        self.assertIn('line.kind === "days" && placed(points[i][2]) - placed(points[i - 1][2]) > 3 * DAY_MS', self.SCRIPT)
        self.assertIn("--series-2: #d95926;", PAGE)
        self.assertIn("--series-3: #199e70;", PAGE)
        # Every kind of line the record can carry has its name.
        for kind in ("readings", "days", "tournament", "hours", "production"):
            self.assertRegex(self.SCRIPT, rf'\b{kind}: "[A-Z][^"]+"')
        # The pace is said in words, the pointer reads any reading out, and
        # every reading is in a table for whoever cannot use the chart.
        for words in ('" faster"', '" slower"', '"Steady over "', '"One reading so far."', '", halving every "'):
            self.assertIn(words, self.SCRIPT)
        self.assertIn("showTip(event, day(near.taken),", self.SCRIPT)
        self.assertIn('<table class="rank-table" id="perf-history-table">', self.SECTION)
        # A reading worked out and not timed is a ring and says so.
        self.assertIn('if (newest.worked) now.append(el("small", "", "worked out, not timed"));', self.SCRIPT)
        # The figure over a chart is the stop's own, as the line has it.
        self.assertIn("newest = row.now && row.now.time ? row.now : own.points[own.points.length - 1];", self.SCRIPT)
        self.assertIn('dot.style.fill = point.worked ? "var(--panel-raised)" : colour;', self.SCRIPT)

    def test_no_figure_is_written_into_the_page(self):
        text = html.unescape(re.sub(r"<[^>]+>", " ", re.sub(r"<!--.*?-->", "", self.SECTION, flags=re.S)))
        self.assertIsNone(re.search(r"\d", text), re.findall(r".{0,20}\d.{0,20}", text)[:3])
        for unsafe in ("innerHTML", "insertAdjacentHTML", "outerHTML"):
            self.assertNotIn(unsafe, self.SCRIPT)


class TheHeadlessGame(unittest.TestCase):
    """Operator 2026-12-09: "we should visibly benchmark headless game
    fastest latency and highest throughput"."""

    SECTION = PAGE[PAGE.index('<section class="res-section" id="perf-headless"'):PAGE.index('<section class="res-section" id="perf-path"')]
    SCRIPT = PAGE[PAGE.index("// ---- The headless game"):PAGE.index("// ---- The self-play games' times.")]

    SETUPS = [{"key": "standard", "name": "6P Continents", "about": "the standard game"},
              {"key": "duel", "name": "2P Pangaea duel", "about": "two players"}]
    MACHINE = {"chip": "Apple M5 Max", "cores": 18}

    @classmethod
    def timed(cls, setup: str, mode: str, fastest: float, median: float, **more) -> dict:
        """A latency run as `tools/headless_benchmark.py` records one."""
        return {"kind": "latency", "setup": setup, "mode": mode, "threads": 1 if mode == "sequential" else 6,
                "taken": "2026-12-10T05:00:00Z", "fastest_seconds": fastest, "median_seconds": median,
                "fastest": {"seed": 7, "turn": 120, "victory": "science", "game_seconds": fastest - 0.1},
                "mean_turns": 190.4, "ms_per_turn": 130.2, "games": [{"seed": seed} for seed in range(12)],
                "machine": cls.MACHINE, "build": {"commit": "0d32f9725aaaabbbbccccddddeeeeffff00001111", "dirty": False},
                "conditions": {"quiesced": False, "load_before": 8.0}, **more}

    @classmethod
    def counted(cls, setup: str, per_minute: float, **more) -> dict:
        """An every-core run as it records one."""
        return {"kind": "throughput", "setup": setup, "mode": "sequential", "games_per_minute": per_minute,
                "games_per_second": round(per_minute / 60, 3), "workers": 18, "turns_per_second": 100.0,
                "mean_turns": 190.0, "median_game_seconds": 30.0, "taken": "2026-12-10T05:10:00Z",
                "machine": cls.MACHINE, "build": {"commit": "0d32f9725aaaabbbbccccddddeeeeffff00001111", "dirty": False},
                "conditions": {"quiesced": True, "workers_cpu_cores": 16.2}, **more}

    def book(self, scratch: str, runs: list[dict], every_core: list[dict] | None = None) -> pathlib.Path:
        source = pathlib.Path(scratch)
        (source / performance_page.HEADLESS).parent.mkdir(parents=True, exist_ok=True)
        (source / performance_page.HEADLESS).write_text(json.dumps({"setups": self.SETUPS, "runs": runs}), encoding="utf-8")
        if every_core is not None:
            (source / performance_page.GAMES_PER_MINUTE).write_text(json.dumps({"runs": every_core}), encoding="utf-8")
        return source

    def test_a_latency_is_its_games_newest_run_and_a_throughput_its_record(self):
        # Three games timed again are no run of the twelve.
        runs = [self.timed("standard", "sequential", 19.5, 31.0, taken="2026-12-11T01:00:00Z"), self.timed("standard", "sequential", 18.0, 32.0),
                self.timed("standard", "sequential", 9.0, 9.5, taken="2026-12-12T01:00:00Z", games=[{"seed": seed} for seed in range(3)]),
                self.timed("standard", "simultaneous", 8.0, 9.5), self.counted("duel", 600.0), self.counted("duel", 660.0)]
        with tempfile.TemporaryDirectory() as scratch:
            shown = performance_page.headless(self.book(scratch, runs))
        standard, duel = shown["rows"]
        self.assertEqual((standard["key"], standard["name"], standard["about"]), ("standard", "6P Continents", "the standard game"))
        # The newest run of all twelve, not the one with the luckiest game,
        # with what its fastest was and the median beside it.
        self.assertEqual(standard["latency"]["sequential"], {
            "seconds": 19.5, "median": 31.0, "turn": 120, "victory": "science", "threads": 1, "games": 12, "turns": 190.4,
            "ms_per_turn": 130.2, "taken": "2026-12-11", "build": "0d32f9725a", "machine": "Apple M5 Max, 18 cores", "quiesced": False})
        self.assertEqual((standard["latency"]["simultaneous"]["seconds"], standard["latency"]["simultaneous"]["threads"]), (8.0, 6))
        # The every-core run with the most games a second.
        self.assertEqual(duel["throughput"], {
            "games_per_second": 11.0, "games_per_minute": 660.0, "workers": 18, "cores": 16.2, "turns_per_second": 100.0, "turns": 190.0,
            "median": 30.0, "taken": "2026-12-10", "build": "0d32f9725a", "machine": "Apple M5 Max, 18 cores", "quiesced": True})
        # A game that was not run in a way has no figure there.
        self.assertIsNone(standard["throughput"])
        self.assertEqual(duel["latency"], {"sequential": None, "simultaneous": None})

    def test_the_two_records_are_of_every_game_and_say_which_game(self):
        runs = [self.timed("standard", "sequential", 21.0, 30.0), self.timed("standard", "simultaneous", 8.0, 9.5),
                self.timed("duel", "sequential", 2.5, 3.0), self.timed("duel", "simultaneous", 1.9, 2.4),
                self.timed("duel", "simultaneous", 2.1, 2.2, taken="2026-12-11T05:00:00Z"),
                self.counted("standard", 30.0), self.counted("duel", 660.0)]
        with tempfile.TemporaryDirectory() as scratch:
            shown = performance_page.headless(self.book(scratch, runs))
        quick, most = shown["latency"], shown["throughput"]
        self.assertEqual((quick["key"], quick["name"], quick["mode"], quick["seconds"]), ("duel", "2P Pangaea duel", "simultaneous", 1.9))
        self.assertEqual(shown["rows"][1]["latency"]["simultaneous"]["seconds"], 2.1)
        self.assertEqual((most["key"], most["name"], most["games_per_second"]), ("duel", "2P Pangaea duel", 11.0))

    def test_the_standard_games_every_core_runs_are_the_games_per_minute_ledgers_too(self):
        # That test is this figure on that game, and its record may be older
        # than this ledger.
        older = {"games_per_minute": 36.0, "workers": 18, "taken": "2026-11-24T15:58:49Z", "machine": self.MACHINE,
                 "build": {"commit": "d301d68d0c37a0c4c8e4e2c1bcf94d6937dcb692"}, "conditions": {"quiesced": True, "workers_cpu_cores": 15.3}}
        with tempfile.TemporaryDirectory() as scratch:
            shown = performance_page.headless(self.book(scratch, [self.counted("standard", 30.0), self.counted("duel", 20.0)], [older]))
        standard, duel = shown["rows"]
        self.assertEqual((standard["throughput"]["games_per_minute"], standard["throughput"]["build"]), (36.0, "d301d68d0c"))
        self.assertEqual(standard["throughput"]["games_per_second"], 0.6)
        # It is no other game's.
        self.assertEqual(duel["throughput"]["games_per_minute"], 20.0)
        with tempfile.TemporaryDirectory() as scratch:
            alone = performance_page.headless(self.book(scratch, [self.counted("standard", 30.0)]))
        self.assertEqual(alone["rows"][0]["throughput"]["games_per_minute"], 30.0)

    def test_the_best_benchmark_hour_is_a_run_of_the_standard_game(self):
        read = {"taken": "2026-12-22T16:00:04Z", "games": 11105, "games_an_hour": 11046.5, "p": [3.8, 5.0, 6.4], "cpu_a_game": 4.9, "turns": 201,
                "workers": 16, "cores": 16.2, "build": "60eb43fec", "machine": "Apple M5 Max", "machine_cores": 18, "full": True}
        real = speedup_timeline.self_play_hours.self_play
        self.addCleanup(setattr, speedup_timeline.self_play_hours, "self_play", real)
        speedup_timeline.self_play_hours.self_play = lambda source: {"hours": [read]}
        runs = [self.timed("standard", "sequential", 14.2, 28.1), self.counted("standard", 31.0), self.counted("duel", 138.0)]
        with tempfile.TemporaryDirectory() as scratch:
            shown = performance_page.headless(self.book(scratch, runs))
        every = shown["rows"][0]["throughput"]
        self.assertEqual((every["games_per_minute"], every["games_per_second"], every["workers"], every["taken"], every["build"], every["machine"]),
                         (184.1, 3.068, 16, "2026-12-22", "60eb43fec", "Apple M5 Max, 18 cores"))
        # It is the most games of any, though the duel is the quicker game:
        # the page dates the two bars.
        self.assertEqual((shown["throughput"]["key"], shown["rows"][1]["throughput"]["games_per_minute"]), ("standard", 138.0))
        self.assertIn('(dated ? ", " + day(run.taken) : "")', self.SCRIPT)
        # Beside the duel stands the standard game's own run of that day, the
        # one of its build: 31 a minute to 138, and not 184 of twelve days on.
        then = shown["rows"][0]["throughput_then"]
        self.assertEqual((then["games_per_minute"], then["taken"], then["build"]), (31.0, "2026-12-10", "0d32f9725a"))
        self.assertNotIn("throughput_then", shown["rows"][1])
        # The latencies are of 12-10, and the simulator has moved since.
        self.assertEqual(shown["behind"], {"taken": "2026-12-10", "times": "5.9x"})
        self.assertIn('id="perf-headless-behind" hidden', self.SECTION)
        # With new latencies there is nothing to say, and another machine's
        # hour is no run of this one's.
        with tempfile.TemporaryDirectory() as scratch:
            fresh = performance_page.headless(self.book(scratch, [self.timed("standard", "sequential", 3.0, 5.0, taken="2026-12-22T18:00:00Z"), *runs[1:]]))
        self.assertNotIn("behind", fresh)
        speedup_timeline.self_play_hours.self_play = lambda source: {"hours": [{**read, "machine": "AMD Threadripper 9985WX"}]}
        with tempfile.TemporaryDirectory() as scratch:
            other = performance_page.headless(self.book(scratch, runs))
        self.assertEqual((other["rows"][0]["throughput"]["games_per_minute"], "behind" in other), (31.0, False))

    def test_the_bars_set_the_games_of_one_day_together_and_say_what_moved_since(self):
        """Six players stood at 3.07 games a second over a duel's 2.30, on a
        simulator that had become 5.9x faster between the two counts."""
        read = {"taken": "2026-12-22T16:00:04Z", "games": 11105, "games_an_hour": 11046.5, "p": [3.8, 5.0, 6.4], "cpu_a_game": 4.9, "turns": 201,
                "workers": 16, "cores": 16.2, "build": "60eb43fec", "machine": "Apple M5 Max", "machine_cores": 18, "full": True}
        real = speedup_timeline.self_play_hours.self_play
        self.addCleanup(setattr, speedup_timeline.self_play_hours, "self_play", real)
        speedup_timeline.self_play_hours.self_play = lambda source: {"hours": [read]}
        runs = [self.timed("standard", "sequential", 14.2, 28.1), self.counted("standard", 31.0), self.counted("duel", 138.0)]
        again = [*runs, self.counted("duel", 800.0, taken="2026-12-22T18:00:00Z")]
        dev = browser(self)
        for counted, bars, said in (
            (runs, [["6P Continents, Dec 10", "0.52 games/s", "is-third"], ["2P Pangaea duel, Dec 10", "2.30 games/s", "is-third"],
                    ["6P Continents, Dec 22", "3.07 games/s", "is-now"]],
             "On Dec 10, 2P Pangaea duel ran 4.5x the games of 6P Continents. 6P Continents is up 5.9x since; the others have not been run again."),
            # Counted on one day, the records are the comparison.
            (again, [["6P Continents", "3.07 games/s", "is-third"], ["2P Pangaea duel", "13.3 games/s", "is-third"]], None),
        ):
            with self.subTest(said=said), tempfile.TemporaryDirectory() as scratch:
                shown = performance_page.headless(self.book(scratch, counted))
                page = pathlib.Path(scratch) / "index.html"
                page.write_text(re.sub(r'(<script type="application/json" id="performance-data">).*?(</script>)',
                                       lambda m: m[1] + json.dumps({"headless": shown}) + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
                opened(dev, page.as_uri(), 1280)
                seen = dev.evaluate("""(() => { const said = document.getElementById("perf-headless-alike");
                  return {bars: [...document.querySelectorAll("#perf-headless-throughput-bars .perf-hbars-name")].map((n) => [
                    n.textContent, n.nextSibling.nextSibling.textContent, n.nextSibling.firstChild.classList[1]]), said: said.hidden ? null : said.textContent}; })()""")
                self.assertEqual((seen["bars"], seen["said"]), (bars, said))

    def test_the_tiles_and_the_tables_say_what_was_run_and_what_was_worked_out(self):
        """The run of 16 games at once was said to be on all 18 cores, and a
        game last timed in November stood beside one of December."""
        read = {"taken": "2026-12-22T16:00:04Z", "games": 11105, "games_an_hour": 11046.5, "p": [3.8, 5.0, 6.4], "cpu_a_game": 4.9, "turns": 201,
                "workers": 16, "cores": 16.2, "minutes": 60.3, "build": "60eb43fec", "machine": "Apple M5 Max", "machine_cores": 18, "full": True}
        real = speedup_timeline.self_play_hours.self_play
        self.addCleanup(setattr, speedup_timeline.self_play_hours, "self_play", real)
        speedup_timeline.self_play_hours.self_play = lambda source: {"hours": [read]}
        ratio = next(stop for stop in json.loads((ROOT / speedup_timeline.LEDGER).read_text(encoding="utf-8"))["stops"] if stop["key"] == "deity_sim")["beside"]["ratio"]
        shown = speedup_timeline.worked(ROOT)
        dev = browser(self)
        with tempfile.TemporaryDirectory() as scratch:
            page = pathlib.Path(scratch) / "index.html"
            page.write_text(re.sub(r'(<script type="application/json" id="performance-data">).*?(</script>)',
                                   lambda m: m[1] + json.dumps({"speedup": shown}).replace("<", "\\u003c") + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
            opened(dev, page.as_uri(), 1280)
            tiles = dev.evaluate("[...document.querySelectorAll('#perf-speed-tiles .perf-tile')].map((n) => [...n.children].map((c) => c.textContent))")
            games = dev.evaluate("[...document.querySelectorAll('#perf-games-table tbody tr')].map((n) => [...n.cells].map((c) => c.textContent))")
            chip = dev.evaluate("[...document.querySelector('#perf-processors tbody tr').cells].map((c) => c.textContent)")
            folds = "[...document.querySelectorAll('#perf-speedup .res-fold')].map((n) => [n.id, n.open, n.querySelector('.res-fold-say').textContent])"
            closed = dev.evaluate(folds)
            tall = dev.evaluate("document.querySelector('#perf-speedup').offsetHeight")
            # A link to a folded table opens it, and that one only.
            dev.evaluate("void (location.hash = '#perf-cloud')")
            deadline = time.time() + 5
            while time.time() < deadline and not dev.evaluate("document.getElementById('perf-cloud').open"):
                time.sleep(0.05)
            opened_by_link = [name for name, is_open, _ in dev.evaluate(folds) if is_open]
        # The tables are one press away, each with what it comes to on its
        # closed line (operator, 2026-12-23: "Headline, trend, then folds").
        self.assertEqual([[name, is_open] for name, is_open, _ in closed],
                         [["perf-games", False], ["perf-throughput", False], ["perf-processors", False], ["perf-cloud", False]])
        said = {name: words for name, _, words in closed}
        self.assertEqual(said["perf-games"], "CIVVIS self-play: 3,600x")
        self.assertEqual(said["perf-throughput"], "55,232x measured, 64,800x in theory")
        self.assertRegex(said["perf-processors"], r"^\d+ processors, up to [\d,]+x in theory$")
        self.assertRegex(said["perf-cloud"], r"^about \$[\d,.]+ an hour to reach 1,000,000x$")
        self.assertLess(tall, 800)
        self.assertEqual(opened_by_link, ["perf-cloud"])
        self.assertEqual(tiles[1], ["16 games at once, measured", "55,232x", "a game every 326 ms", "11,046 games an hour on one Apple M5 Max"])
        self.assertEqual(tiles[2], ["Every core, in theory", "64,800x", "the measured run reaches 85%, with 16 games at once", "18 cores as fast as one core was measured"])
        deity = next(row for row in games if row[0].startswith("CIVVIS against Deity rivals"))
        self.assertIn("Worked out, not timed", deity[0])
        self.assertEqual((deity[2], deity[-1]), (speedup_timeline.clock(5 * ratio), "Dec 22"))
        self.assertIn(f"{speedup_timeline.clock(5 * ratio)}worked out: {ratio:g} × 5 s", chip)

    def test_no_page_calls_the_median_the_middle_game(self):
        # In Civilization the middle game is the middle of a match: "Where the
        # middle game's time goes" said another thing than it meant.
        for page in sorted((ROOT / "beta").glob("*.html")):
            told = re.sub(r"<!--.*?-->|/\*.*?\*/|^\s*//[^\n]*", "", page.read_text(encoding="utf-8"), flags=re.S | re.M)
            self.assertIsNone(re.search(r"middle game", told, re.I), page.name)

    def test_a_revision_without_runs_has_no_part(self):
        with tempfile.TemporaryDirectory() as scratch:
            self.assertIsNone(performance_page.headless(pathlib.Path(scratch)))
            self.assertIsNone(performance_page.headless(self.book(scratch, [])))
            self.assertIsNone(performance_page.headless(self.book(scratch, [{"kind": "latency", "setup": "standard", "mode": "sequential"}])))
            (pathlib.Path(scratch) / performance_page.HEADLESS).write_text("not a ledger", encoding="utf-8")
            self.assertIsNone(performance_page.headless(pathlib.Path(scratch)))

    def test_the_committed_runs_reach_the_page(self):
        shown = performance_page.performance(ROOT)["headless"]
        book = json.loads((ROOT / performance_page.HEADLESS).read_text(encoding="utf-8"))
        self.assertEqual([row["key"] for row in shown["rows"]], [setup["key"] for setup in book["setups"]])
        self.assertEqual(shown["rows"][0]["key"], performance_page.STANDARD)
        # Every game was run in both ways and on every core.
        for row in shown["rows"]:
            for mode in performance_page.MODES:
                self.assertGreater(row["latency"][mode]["seconds"], 0, (row["key"], mode))
                self.assertGreaterEqual(row["latency"][mode]["median"], row["latency"][mode]["seconds"])
            self.assertGreater(row["throughput"]["games_per_second"], 0, row["key"])
        self.assertEqual(shown["latency"]["seconds"], round(min(run["fastest_seconds"] for run in book["runs"] if run["kind"] == "latency"), 3))
        self.assertEqual(shown["throughput"]["games_per_second"], max(row["throughput"]["games_per_second"] for row in shown["rows"]))
        self.assertIn("docs/HEADLESS_BENCHMARK.md", book["about"])
        self.assertTrue((ROOT / "docs/HEADLESS_BENCHMARK.md").is_file())
        self.assertTrue((ROOT / "tools/headless_benchmark.py").is_file())

    def test_the_first_timing_of_the_standard_game_stands_beside_its_newest(self):
        old, new = self.timed("standard", "sequential", 14.2, 28.106), self.timed("standard", "sequential", 2.0, 3.0, taken="2026-12-23T20:30:00Z", machine={"chip": "Apple M4 Max", "cores": 16})
        between = self.timed("standard", "sequential", 9.0, 15.0, taken="2026-12-15T05:00:00Z")
        with tempfile.TemporaryDirectory() as scratch:
            first = performance_page.headless(self.book(scratch, [old, between, new]))["first"]
            self.assertEqual(first, {"median": 28.106, "taken": "2026-12-10", "machine": "Apple M5 Max, 18 cores", "times": "9.4x", "a_turn": ""})
            # The games are shorter now as well, so a turn's own gain is beside it.
            self.assertEqual(performance_page.headless(self.book(scratch, [old, {**new, "ms_per_turn": 18.0}]))["first"]["a_turn"], "7.2x")
            # A later run says it though its fastest game is no record. One
            # day's runs, another game's and a slower one say nothing of how
            # far this one has come.
            self.assertEqual(performance_page.headless(self.book(scratch, [old, {**new, "fastest_seconds": 15.0}]))["first"]["times"], "9.4x")
            for runs in ([old], [old, {**new, "taken": old["taken"]}], [old, {**new, "setup": "duel"}], [old, {**new, "median_seconds": 29.0}]):
                self.assertNotIn("first", performance_page.headless(self.book(scratch, runs)))

    def test_a_latency_is_drawn_to_its_median_and_says_what_it_was_run_on(self):
        """The bars were the fastest of twelve games alone, a duel won on turn
        78 in 0.74 s where the median took 3.06; and on a phone the names left
        them eight pixels."""
        other = {"chip": "Apple M4 Max", "cores": 16}
        runs = [self.timed("standard", "sequential", 14.2, 28.106), self.timed("standard", "sequential", 2.0, 4.0, taken="2026-12-23T20:30:00Z", machine=other, ms_per_turn=20.0),
                self.timed("duel", "simultaneous", 0.5, 1.0, taken="2026-12-23T20:40:00Z", machine=other), self.counted("standard", 31.0), self.counted("duel", 138.0)]
        dev = browser(self)
        with tempfile.TemporaryDirectory() as scratch:
            shown = performance_page.headless(self.book(scratch, runs))
            page = pathlib.Path(scratch) / "page.html"
            page.write_text(re.sub(r'(<script type="application/json" id="performance-data">).*?(</script>)', lambda m: m[1] + json.dumps({"headless": shown}) + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
            for width in (1280, 390, 320):
                opened(dev, page.as_uri(), width)
                seen = json.loads(dev.evaluate("""JSON.stringify((() => { const box = document.getElementById("perf-headless-latency-bars");
                    return { names: [...box.querySelectorAll(".perf-hbars-name")].map((n) => n.textContent), values: [...box.querySelectorAll(".perf-hbars-value")].map((n) => n.textContent),
                      bars: [...box.querySelectorAll(".perf-hbars-track")].map((t) => { const w = t.getBoundingClientRect().width; return [w, ...[...t.children].map((c) => +(c.getBoundingClientRect().width / w).toFixed(2))]; }),
                      over: document.documentElement.scrollWidth - innerWidth, said: document.getElementById("perf-headless-behind").textContent.trim(),
                      keys: [...document.querySelectorAll("#perf-headless-keys li")].map((n) => n.textContent), note: document.getElementById("perf-headless-note").textContent }; })())"""))
                self.assertEqual(seen["names"], ["6P Continents, a seat at a time", "2P Pangaea duel, every seat at once"])
                self.assertEqual(seen["values"], ["2.00 s median 4.00 s", "0.50 s median 1.00 s"])
                for (_, median, fastest), (faded, solid) in zip(seen["bars"], ((1, 0.5), (0.25, 0.125))):
                    self.assertAlmostEqual(median, faded, delta=0.02)
                    self.assertAlmostEqual(fastest, solid, delta=0.02)
                self.assertGreater(min(bar[0] for bar in seen["bars"]), 100, width)
                self.assertLessEqual(seen["over"], 0, width)
                self.assertEqual(seen["said"], "The median 6P Continents game is 7x as fast as on Dec 10, a turn 6.5x. It took 28.1 s then and 4.00 s on Dec 23 (Apple M5 Max, 18 cores then, Apple M4 Max, 16 cores now).")
                self.assertEqual(seen["keys"][-1], "Solid: the fastest of 12 games. Faded: the median")
                self.assertTrue(seen["note"].startswith("Latency was timed on one Apple M4 Max, 16 cores, throughput on one Apple M5 Max, 18 cores. "), seen["note"])

    def test_it_is_two_record_tiles_then_a_bar_for_every_game(self):
        self.assertIn('<section class="res-section" id="perf-headless" aria-labelledby="perf-headless-title" hidden>', PAGE)
        self.assertIn('<h2 class="rank-title" id="perf-headless-title">The headless game: fastest latency and highest throughput</h2>', self.SECTION)
        # `headless` takes it over every run, not only each game's newest.
        self.assertIn("The fastest latency is of every run.", PAGE)
        order = ['id="perf-headless-tiles"', 'id="perf-headless-latency"', 'id="perf-headless-keys"', 'id="perf-headless-latency-bars"',
                 'id="perf-headless-throughput"', 'id="perf-headless-throughput-bars"', 'id="perf-headless-table"', 'id="perf-headless-note"']
        places = [self.SECTION.index(mark) for mark in order]
        self.assertEqual(places, sorted(places))
        self.assertIn('document.getElementById("perf-headless").hidden = false;', self.SCRIPT)
        # The two records of every game come first, and are marked as measured.
        first, second = self.SCRIPT.index('tile("Fastest latency", lap(quick.seconds)'), self.SCRIPT.index('tile("Highest throughput", perSecond(most.games_per_second)')
        self.assertLess(first, second)
        self.assertLess(second, self.SCRIPT.index("const standard = played[0];"))
        # A latency is a time, in hundredths where the fast games are, and
        # a bar's length is its share of the longest.
        self.assertIn('const lap = (x) => (x < 9.995 ? Number(x).toFixed(2) + " s" : secs(x));', self.SCRIPT)
        self.assertIn("l.cell.seconds / longest", self.SCRIPT)
        self.assertIn("run.games_per_second / top", self.SCRIPT)
        # Blue is a seat at a time and orange every seat at once.
        self.assertIn('["sequential", "A seat at a time, one thread", "a seat at a time", ""]', self.SCRIPT)
        self.assertIn('["simultaneous", "Every seat at once, a thread a seat", "every seat at once", "is-second"]', self.SCRIPT)
        for link in ("data/performance/headless_benchmark.json", "docs/HEADLESS_BENCHMARK.md", "docs/GAMES_PER_MINUTE.md"):
            self.assertIn(f'href="https://civvis.ai/github/blob/main/{link}"', self.SECTION)

    def test_no_figure_is_written_into_the_page(self):
        text = html.unescape(re.sub(r"<[^>]+>", " ", re.sub(r"<!--.*?-->", "", self.SECTION, flags=re.S)))
        self.assertIsNone(re.search(r"\d", text), re.findall(r".{0,20}\d.{0,20}", text)[:3])
        for unsafe in ("innerHTML", "insertAdjacentHTML", "outerHTML"):
            self.assertNotIn(unsafe, self.SCRIPT)


class TheLine(unittest.TestCase):
    def test_words_raised_off_their_point_have_a_stem_to_it_and_no_others_do(self):
        """A stem stood over "Hyperscale" with nothing at its end: the words
        were at their point and not raised."""
        line = speedup_timeline.timeline(ROOT)
        self.assertTrue(line and line.get("lanes"), "the committed readings have a line in rows")
        # The two that share a row, set where they are neighbours and one is
        # raised: a checkout without the history reads its dates otherwise
        # and has them apart.
        next(row for row in line["projected"] if row["key"] == "m5_max").update(at=0.72, side="above", far=False)
        next(row for row in line["spans"] if row["key"] == "hyperscale").update(at=0.93, side="above", far=True)
        dev = browser(self)
        with tempfile.TemporaryDirectory() as scratch:
            page = pathlib.Path(scratch) / "page.html"
            page.write_text(re.sub(r'(<script type="application/json" id="performance-data">).*?(</script>)', lambda m: m[1] + json.dumps({"timeline": line}) + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
            # With words clear of those beside them, and wide enough to meet them.
            # The widths are given: letters are not as wide on every computer.
            for name, wide, raised in (("clear", 60, False), ("meeting", 360, True)):
                opened(dev, page.as_uri(), 1280)
                seen = json.loads(dev.evaluate("""JSON.stringify((() => { const entry = document.querySelector('[data-span="hyperscale"]'), word = entry.querySelector(".speed-name");
                    word.style.cssText = "display: inline-block; overflow: hidden; width: %dpx"; dispatchEvent(new Event("resize"));
                    const label = entry.querySelector(".speed-label").getBoundingClientRect(), at = entry.getBoundingClientRect(), stem = getComputedStyle(entry, "::before");
                    const boxes = [...entry.closest(".speed-run").querySelectorAll(".speed-stop.is-above")].map((n) => [...n.querySelector(".speed-label").children].map((l) => l.getBoundingClientRect()).filter((b) => b.width));
                    const own = boxes.find((b) => Math.abs(b[0].left - word.getBoundingClientRect().left) < 1);
                    const met = boxes.filter((b) => b !== own).flat().some((b) => own.some((o) => o.left < b.right && b.left < o.right && o.top < b.bottom - 1 && b.top < o.bottom - 1));
                    return { over: Math.round(at.top - label.bottom), stem: parseFloat(stem.height) || 0, met }; })())""" % wide))
                self.assertFalse(seen["met"], name)
                if raised:
                    self.assertGreater(seen["over"], 40)
                    # From just clear of the point's dot to just under the words.
                    self.assertAlmostEqual(seen["stem"], seen["over"] - 11, delta=1)
                else:
                    self.assertLess(seen["over"], 14)
                    self.assertEqual(seen["stem"], 0)


class ThePath(unittest.TestCase):
    """Operator 2026-11-24: "we should try to reduce the path of civvis
    through civ 6 down to the computatoinal irreducability and should have a
    chart tracking the size/num of steps"."""

    SECTION = PAGE[PAGE.index('<section class="res-section" id="perf-path"'):PAGE.index('<section class="res-section" id="perf-video"')]
    SCRIPT = PAGE[PAGE.index("// ---- The path through one game"):PAGE.index("// ---- The fastest game on video.")]

    READING = {"taken": "2026-11-24", "build": "f55bc3543685cfb88b8728435e03957d8f708792", "games": 3, "turns": 250.0, "steps": 1000, "bytes": 40000,
               "hops": 700, "walks": 400, "merged": 700, "instructions": 2000, "replay_instructions": 500,
               "kinds": {"move": 700, "end_turn": 100, "fortify": 60, "produce": 50, "ranged": 30, "attack": 20, "research": 15, "civic": 15, "buy": 10}}

    def book(self, scratch: str, *readings: dict) -> pathlib.Path:
        source = pathlib.Path(scratch)
        (source / performance_page.PATH).parent.mkdir(parents=True, exist_ok=True)
        (source / performance_page.PATH).write_text(json.dumps({"readings": list(readings)}), encoding="utf-8")
        return source

    def test_a_reading_is_its_steps_and_what_a_walk_as_one_step_would_save(self):
        older = dict(self.READING, taken="2026-11-20", steps=1200, hops=800, walks=500)
        with tempfile.TemporaryDirectory() as scratch:
            shown = performance_page.path(self.book(scratch, self.READING, older))
        # Oldest first, whatever order the ledger has them in.
        self.assertEqual([row["taken"] for row in shown["readings"]], ["2026-11-20", "2026-11-24"])
        newest = shown["readings"][-1]
        self.assertEqual((newest["steps"], newest["kept"], newest["saved"], newest["bytes"], newest["build"]), (1000, 700, 300, 40000, "f55bc35436"))
        self.assertEqual(newest["kept"] + newest["saved"], newest["steps"])
        self.assertEqual((newest["instructions"], newest["replay_instructions"], newest["replay_share"]), (2000, 500, 0.25))

    def test_a_build_stands_on_the_day_it_was_built_whenever_it_was_counted(self):
        # An old build can be counted any day, and is no news for that.
        old = dict(self.READING, taken="2026-12-23", built="2026-11-24", steps=1200, hops=800, walks=500, steps_error=40, instructions_error=90)
        new = dict(self.READING, taken="2026-12-22", built="2026-12-22")
        with tempfile.TemporaryDirectory() as scratch:
            shown = performance_page.path(self.book(scratch, new, old))
        self.assertEqual([(row["built"], row["steps"]) for row in shown["readings"]], [("2026-11-24", 1200), ("2026-12-22", 1000)])
        self.assertEqual((shown["readings"][0]["steps_error"], shown["readings"][0]["instructions_error"]), (40, 90))
        self.assertNotIn("steps_error", shown["readings"][1])
        # The kinds are the newest build's.
        self.assertEqual(sum(row["steps"] for row in shown["kinds"]), 1000)

    def drawn(self, *readings: dict, width: int = 1280) -> dict:
        """What the page shows of a ledger, in a browser."""
        with tempfile.TemporaryDirectory() as scratch:
            shown = performance_page.path(self.book(scratch, *readings))
            page = pathlib.Path(scratch) / "index.html"
            page.write_text(re.sub(r'(<script type="application/json" id="performance-data">).*?(</script>)',
                                   lambda m: m[1] + json.dumps({"path": shown}) + m[2], PAGE, count=1, flags=re.S), encoding="utf-8")
            dev = browser(self)
            opened(dev, page.as_uri(), width)
            return dev.evaluate("""(() => {
              const panel = (id) => { const at = document.getElementById(id), svg = at.querySelector("svg");
                return !at.offsetWidth || !svg ? null : {columns: svg.querySelectorAll("rect[fill=transparent]").length,
                  margins: svg.querySelectorAll(".perf-margin").length, total: svg.querySelector(".perf-end").textContent,
                  days: [...svg.querySelectorAll(".res-tick")].map((n) => n.textContent).filter((s) => /^[A-Z]/.test(s))}; };
              return {said: document.getElementById("perf-path-say").textContent, steps: panel("perf-path-plot"), work: panel("perf-path-work-plot"),
                rows: [...document.querySelectorAll("#perf-path-table tbody tr")].map((n) => [n.cells[0].textContent, n.cells[4].textContent]),
                wide: [document.documentElement.scrollWidth, document.documentElement.clientWidth]}; })()""")

    def builds(self, *steps: int, error: int = 20) -> list[dict]:
        return [dict(self.READING, taken="2026-12-23", built=f"2026-12-{day:02d}", steps=count, hops=count - 300, walks=count - 600, merged=count - 300,
                     kinds={"move": count - 300, "end_turn": 300}, instructions=2_000_000_000 * count, replay_instructions=500_000_000 * count,
                     steps_error=error, instructions_error=error * 2_000_000_000) for day, count in zip((1, 8, 15, 22), steps)]

    def test_each_build_is_a_column_of_steps_and_one_of_instructions(self):
        for width in (1280, 360, 305):
            with self.subTest(width=width):
                seen = self.drawn(*self.builds(1000, 900, 800, 750), width=width)
                self.assertEqual(seen["said"], "Since the build of Dec 1, a game takes 25% fewer steps and 25% fewer processor instructions.")
                self.assertEqual((seen["steps"]["columns"], seen["steps"]["margins"], seen["steps"]["total"]), (4, 4, "750"))
                self.assertEqual((seen["work"]["columns"], seen["work"]["total"]), (4, "1500 bn"))
                # The newest build's day is always under its column.
                self.assertEqual(seen["steps"]["days"][0], "Dec 22")
                self.assertEqual(seen["rows"][0], ["Dec 22", "750 ±40"])
                self.assertLessEqual(seen["wide"][0], seen["wide"][1])

    def test_a_change_luck_could_make_is_not_said(self):
        # Three-game readings differed by a quarter on one build.
        self.assertEqual(self.drawn(*self.builds(1000, 960, error=20))["said"], "")
        self.assertIn("more steps", self.drawn(*self.builds(1000, 1200, error=20))["said"])

    def test_one_reading_is_its_tiles_alone(self):
        seen = self.drawn(self.READING)
        self.assertEqual((seen["said"], seen["steps"], seen["work"]), ("", None, None))
        self.assertEqual(seen["rows"], [["Nov 24", "1,000"]])

    def test_the_newest_reading_s_steps_are_listed_by_kind_and_the_rest_together(self):
        with tempfile.TemporaryDirectory() as scratch:
            shown = performance_page.path(self.book(scratch, self.READING))
        kinds = shown["kinds"]
        self.assertEqual(len(kinds), performance_page.PATH_KINDS + 1)
        # The moves' bar is in its two parts: the walks, and the further
        # hexes of a walk already begun.
        self.assertEqual(kinds[0], {"kind": "move", "steps": 700, "kept": 400, "saved": 300})
        self.assertEqual([row["steps"] for row in kinds[:-1]], sorted((row["steps"] for row in kinds[:-1]), reverse=True))
        self.assertEqual(kinds[-1], {"rest": True, "kinds": 2, "steps": 25})
        self.assertEqual(sum(row["steps"] for row in kinds), 1000)

    def test_a_ledger_that_cannot_be_read_or_does_not_add_up_shows_nothing(self):
        with tempfile.TemporaryDirectory() as scratch:
            self.assertIsNone(performance_page.path(pathlib.Path(scratch)))
            self.assertIsNone(performance_page.path(self.book(scratch)))
            self.assertIsNone(performance_page.path(self.book(scratch, dict(self.READING, walks=900))))
            without = dict(self.READING)
            del without["instructions"]
            shown = performance_page.path(self.book(scratch, without))
            self.assertNotIn("replay_share", shown["readings"][0])

    def test_the_committed_readings_reach_the_page(self):
        shown = performance_page.performance(ROOT)["path"]
        book = json.loads((ROOT / performance_page.PATH).read_text(encoding="utf-8"))
        self.assertEqual(len(shown["readings"]), len(book["readings"]))
        newest = shown["readings"][-1]
        self.assertGreater(newest["steps"], newest["kept"])
        self.assertLess(newest["replay_instructions"], newest["instructions"])
        self.assertIn("docs/PATH_STEPS.md", book["about"])
        self.assertTrue((ROOT / "docs/PATH_STEPS.md").is_file())
        self.assertTrue((ROOT / "tools/path_steps.py").is_file())

    def test_it_is_tiles_and_a_column_for_every_reading(self):
        self.assertIn('<section class="res-section" id="perf-path" aria-labelledby="perf-path-title" hidden>', PAGE)
        order = ['id="perf-path-tiles"', 'id="perf-path-keys"', 'id="perf-path-plot"', 'id="perf-path-table"', 'id="perf-path-note"']
        places = [self.SECTION.index(mark) for mark in order]
        self.assertEqual(places, sorted(places))
        self.assertIn('document.getElementById("perf-path").hidden = false;', self.SCRIPT)
        # Blue is the steps that stay and orange the steps a walk as one
        # step would save.
        self.assertIn('const KEYS = [["Steps that stay", ""], ["Steps saved if each walk were one step", "is-second"]];', self.SCRIPT)
        # The saving is an upper bound (a walk that doubles back cannot be
        # one go-to), and the tile says so.
        self.assertIn('"up to " + part(newest.saved / newest.steps) + " fewer"', self.SCRIPT)
        self.assertIn('upper.style.fill = "var(--series-2)";', self.SCRIPT)
        # What a game costs is split the same way: the path, and the deciding.
        self.assertIn('const WORK_KEYS = [["The path alone", ""], ["The agents deciding", "is-second"]];', self.SCRIPT)
        # A column stands on nought, and the pointer reads a reading out.
        self.assertIn("y = (v) => m.t + (1 - v / ceiling) * (height - m.t - m.b);", self.SCRIPT)
        self.assertIn('showTip(event, day(r.built) + (r.build ? " · build " + r.build : ""), tip(r))', self.SCRIPT)
        for link in ("data/performance/path_steps.json", "docs/PATH_STEPS.md", "docs/CORE_STATE.md"):
            self.assertIn(f'href="https://civvis.ai/github/blob/main/{link}"', self.SECTION)

    def test_no_figure_is_written_into_the_page(self):
        text = html.unescape(re.sub(r"<[^>]+>", " ", re.sub(r"<!--.*?-->", "", self.SECTION, flags=re.S)))
        self.assertIsNone(re.search(r"\d", text), re.findall(r".{0,20}\d.{0,20}", text)[:3])
        for unsafe in ("innerHTML", "insertAdjacentHTML", "outerHTML"):
            self.assertNotIn(unsafe, self.SCRIPT)


class WhereATurnGoes(unittest.TestCase):
    """The time of a turn at Civilization VI's controls, in three parts."""

    READING = {
        "taken": "2026-12-23", "from": "2026-12-11", "to": "2026-12-22", "games": 40, "turns": 7000, "parts": ["others", "orders", "deciding"],
        "a_turn": [2.0, 1.5, 0.5],
        "stretches": [{"from": 1, "to": 25, "games": 40, "a_turn": [0.3, 1.0, 0.2]}, {"from": 26, "to": 50, "games": 39, "a_turn": [1.2, 0.8, 0.0]},
                      {"from": 51, "to": 75, "games": 21, "a_turn": [4.0, 2.0, 0.6]}],
    }

    def read(self, reading) -> dict | None:
        root = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root, ignore_errors=True)
        (root / "data" / "performance").mkdir(parents=True)
        (root / performance_page.TURN).write_text(json.dumps(reading), encoding="utf-8")
        return performance_page.turn_split(root)

    def test_a_reading_that_is_not_three_parts_of_seconds_shows_nothing(self):
        shown = self.read(self.READING)
        self.assertEqual((shown["games"], shown["a_turn"], len(shown["stretches"])), (40, [2.0, 1.5, 0.5], 3))
        bad = [{**self.READING, "parts": ["others", "deciding", "orders"]}, {**self.READING, "stretches": []}, {**self.READING, "a_turn": [1.0, 2.0]},
               {**self.READING, "a_turn": [1.0, 2.0, -1.0]}, {**self.READING, "a_turn": [0, 0, 0]}, {"parts": performance_page.TURN_PARTS}, [], None]
        for reading in bad:
            self.assertIsNone(self.read(reading), reading)
        self.assertIsNone(performance_page.turn_split(pathlib.Path("/nowhere")))

    def test_the_committed_reading_reaches_the_page(self):
        shown = performance_page.performance(ROOT)["turn"]
        self.assertEqual([row["from"] for row in shown["stretches"]], [1 + 25 * n for n in range(len(shown["stretches"]))])
        self.assertLessEqual(max(row["games"] for row in shown["stretches"]), shown["games"])
        self.assertIn("", [row["name"] for row in shown["rivals"]])
        self.assertGreater(shown["rival_turns"], 0)
        # A reading from before the rivals were told apart is still drawn, and
        # a mod the ELO Rankings stopped rating is not named.
        self.assertEqual(self.read(self.READING)["rivals"], [])
        rival = {"games": 50, "levels": [4, 8], "a_turn": [2.0, 1.0, 0.5]}
        self.assertEqual([row["name"] for row in self.read({**self.READING, "rivals": [{**rival, "mod": ""}, {**rival, "mod": "gone"}, {**rival, "mod": "ai-plus"}]})["rivals"]],
                         ["", "AI+ (2019-03-15)"])

    def test_it_says_who_takes_the_time_and_draws_a_column_a_stretch(self):
        control = {"days": [{"day": "2026-12-22", "games": 3, "p": [600, 700, 800], "a_turn": [3, 4, 5]}], "week": {"from": "2026-12-22", "to": "2026-12-22", "games": 3, "p": [600, 700, 800]}}
        dev, stage = browser(self), pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, stage, ignore_errors=True)

        def look(turn: dict | None, width: int) -> list:
            page = stage / "index.html"
            page.write_text(performance_page.fill(PAGE, {"control": control, "turn": turn}), encoding="utf-8")
            opened(dev, page.as_uri(), width)
            return dev.evaluate("""(() => { const part = document.getElementById("perf-turn"), plot = document.getElementById("perf-turn-plot"), of = (name) => [...part.querySelectorAll(name)];
              const edge = plot.getBoundingClientRect();
              return [part.hidden, document.getElementById("perf-turn-say").textContent, of("#perf-turn-keys li").map((li) => li.textContent),
                of("#perf-turn-plot svg path").map((path) => [Math.round(path.getBBox().height), path.style.fill]), of("#perf-turn-plot .perf-end").map((text) => text.textContent),
                [...part.querySelectorAll("tbody tr")].map((row) => [...row.cells].map((cell) => cell.textContent)),
                of("#perf-turn-plot text").every((text) => { const at = text.getBoundingClientRect(); return at.left >= edge.left - 1 && at.right <= edge.right + 1; }),
                document.getElementById("perf-turn-note").hidden]; })()""")

        for width in (1280, 320):
            hidden, say, keys, blocks, ends, table, inside, quiet = look(self.READING, width)
            self.assertEqual((hidden, quiet, inside), (False, False, True), width)
            self.assertEqual(say, "Civilization VI takes 88% of a turn: 50% to play the other seats and 38% to carry out CIVVIS’s orders. CIVVIS decides in 0.50 s.")
            self.assertEqual(keys, ["Civilization VI plays the other seats", "Civilization VI carries out CIVVIS’s orders", "CIVVIS decides"])
            self.assertEqual(len(blocks), 9)
            # Each block's height is its seconds, less the gap between two.
            tall = [height for height, _ in blocks]
            self.assertAlmostEqual(tall[6] / tall[3], 4.0 / 1.2, delta=0.2)
            self.assertEqual(ends, ["1.5 s", "6.6 s"])
            self.assertEqual(table[2], ["51–75", "21", "4.00 s", "2.00 s", "0.60 s", "6.60 s"])
        # Whose seats they are is said where it matters, the slowest mod beside
        # the game's own AI, and not where every rival takes about as long.
        rival = lambda name, others: {"name": name, "games": 50, "levels": [4, 8], "a_turn": [others, 0.8, 0.3]}
        both = {**self.READING, "rivals": [rival("", 1.9), rival("RHAI v5", 3.2), rival("AI+", 2.0)], "rival_turns": 150}
        self.assertTrue(look(both, 1280)[1].endswith(" CIVVIS decides in 0.50 s. With RHAI v5 the other seats take 3.2 s, not 1.9."))
        self.assertIn("The other seats took 1.90 s with Civilization VI’s own AI, 3.20 s with RHAI v5, 2.00 s with AI+; CIVVIS decided in 0.30 s to 0.30 s.",
                      dev.evaluate('document.getElementById("perf-turn-note").textContent'))
        for rivals in ([rival("", 1.9), rival("AI+", 2.0)], [rival("RHAI v5", 3.2)], []):
            self.assertTrue(look({**both, "rivals": rivals}, 1280)[1].endswith(" CIVVIS decides in 0.50 s."), rivals)
        self.assertEqual((look(None, 1280)[0], look({**self.READING, "stretches": self.READING["stretches"][:1]}, 1280)[0]), (True, True))


class ThePage(unittest.TestCase):
    def test_the_page_carries_one_empty_slot_and_publishing_fills_it(self):
        self.assertEqual(len(performance_page.SLOT.findall(PAGE)), 1)
        self.assertIn('<script type="application/json" id="performance-data">null</script>', PAGE)
        with contextlib.redirect_stderr(io.StringIO()):
            record = performance_page.performance(ROOT)
        self.assertEqual(list(record["windows"]), performance_page.WINDOWS)
        self.assertTrue(record["batches"] and record["videos"])
        filled = performance_page.fill(PAGE, record)
        held = json.loads(performance_page.SLOT.search(filled)[2])
        self.assertEqual(held, record)
        # No name or sentence can close the script element.
        risky = performance_page.fill(PAGE, {"videos": [{"title": "</script><b>"}]})
        self.assertNotIn("</script><b>", risky)
        self.assertIsNone(performance_page.fill("<html></html>", record))

    def test_without_figures_the_page_says_so(self):
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()) as said:
            root = pathlib.Path(scratch)
            self.assertIsNone(performance_page.performance(root))
            page = root / "index.html"
            page.write_text(PAGE, encoding="utf-8")
            self.assertEqual(performance_page.main(["performance_page.py", str(root), str(page)]), 0)
            self.assertIn('id="performance-data">null</script>', page.read_text(encoding="utf-8"))
        self.assertIn("no self-play times", said.getvalue())
        self.assertIn("no record videos", said.getvalue())
        self.assertIn('<p class="res-empty" id="perf-empty">This copy of the page has no figures.', PAGE)
        self.assertIn('<div class="res-record" id="perf-record" hidden>', PAGE)
        # Each part shows only when its own figures arrived.
        for part in ("perf-control", "perf-video", "perf-times"):
            self.assertRegex(PAGE, rf'<section class="res-section" id="{part}" aria-labelledby="{part}-title" hidden>')

    def test_a_snapshot_taken_with_other_percentiles_is_not_drawn(self):
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()) as said:
            root = pathlib.Path(scratch)
            snap = json.loads((ROOT / performance_page.SELF_PLAY).read_text(encoding="utf-8"))
            snap["percentiles"] = [5, 25, 50, 75, 95]
            (root / performance_page.SELF_PLAY).parent.mkdir(parents=True)
            (root / performance_page.SELF_PLAY).write_text(json.dumps(snap), encoding="utf-8")
            (root / performance_page.VIDEOS).write_text((ROOT / performance_page.VIDEOS).read_text(encoding="utf-8"), encoding="utf-8")
            record = performance_page.performance(root)
        self.assertEqual((record["windows"], record["batches"]), ({}, []))
        self.assertTrue(record["videos"])
        self.assertIn("rebuild it", said.getvalue())

    def test_the_page_draws_from_data_and_trusts_none_of_it_as_markup(self):
        for unsafe in ("innerHTML", "insertAdjacentHTML", "document.write", "outerHTML"):
            self.assertNotIn(unsafe, PAGE)
        # A video's id and a build's commit become part of an address, so
        # each is checked for its shape first.
        self.assertIn("const VIDEO_ID = /^[\\w-]{11}$/;", PAGE)
        self.assertIn(".filter((v) => v && VIDEO_ID.test(v.id));", PAGE)
        self.assertIn("const COMMIT = /^[0-9a-f]{7,40}$/;", PAGE)
        self.assertIn('if (!COMMIT.test(String(commit))) return document.createTextNode("—");', PAGE)

    def test_the_video_stays_on_youtube_until_its_picture_is_pressed(self):
        # Operator 2026-11-21: "website is a fast and light surface layer ...
        # store the big stuff elsewhere". The page as it loads asks YouTube
        # for one picture; the player is made by the press.
        self.assertNotIn("<iframe", PAGE)
        self.assertNotIn("<video", PAGE)
        self.assertNotIn("youtube-nocookie", MARKUP)
        press = PAGE[PAGE.index('poster.addEventListener("click"'):]
        self.assertLess(press.index('el("iframe")'), press.index("poster.replaceWith(frame);"))
        # It loops for as long as the page is open (operator 2026-11-23:
        # "please have the vido on the website all loop indefinitely").
        self.assertIn('"https://www.youtube-nocookie.com/embed/" + record.id + "?autoplay=1&rel=0&playsinline=1&loop=1&playlist=" + record.id;', press)
        # A press that asks for a new tab is the link it is.
        self.assertIn("if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button) return;", press)
        self.assertIn('<a class="perf-poster" id="perf-poster" aria-label="Play the fastest game on video" target="_blank" rel="noreferrer">', PAGE)
        self.assertIn("poster.href = watch(record);", PAGE)

    def test_the_video_then_the_times_with_one_control_over_them(self):
        order = ['id="perf-video"', 'id="perf-times"', 'id="perf-window"', 'id="perf-tiles"', 'id="perf-note"']
        places = [PAGE.index(mark) for mark in order]
        self.assertEqual(places, sorted(places))
        # The steps by kind, the games by how long they took and game time
        # batch by batch are on Unreviewed Gen AI Charts since 2026-11-26 (operator:
        # "please move all the ai generated charts that i havent approved of
        # or we have discussed to here").
        for gone in ('id="perf-path-steps"', 'id="perf-spans-plot"', 'id="perf-spans-table"', 'id="perf-batches"', "drawSpans", "drawBatches"):
            self.assertNotIn(gone, PAGE)
        # The page opens on the newest benchmark hour, then the batches.
        buttons = re.findall(r'<button type="button" data-window="(\w+)" aria-pressed="(\w+)" title="[^"]+">([^<]+)</button>', PAGE)
        self.assertEqual(buttons, [("hour", "true", "Newest hour"), ("latest", "false", "Newest batch"), ("7", "false", "7 days of batches"),
                                   ("all", "false", "Every batch")])
        self.assertEqual([key for key, _, _ in buttons], ["hour", *performance_page.WINDOWS])
        # Each says its days: the batches are a snapshot, and "last 7 days"
        # read as this week's a month after it was taken.
        self.assertIn("if (w) button.append(DATED[button.dataset.window](w));", PAGE)
        # One blue for every mark, and what a time is and is not is said.
        self.assertIn("--series: #3987e5;", PAGE)
        self.assertIn("many games side by side on one machine.", PAGE)

    def test_a_game_takes_what_the_newest_full_hour_read(self):
        read = {"taken": "2026-12-22T16:00:04Z", "minutes": 60.3, "games": 11105, "games_an_hour": 11046.5, "p": [3.8, 5.0, 6.4], "cpu_a_game": 4.9,
                "turns": 201, "workers": 16, "build": "60eb43fec", "machine": performance_page.SELF_PLAY_CHIP, "full": True}
        older = {**read, "taken": "2026-12-21T16:00:00Z", "games_an_hour": 12000.0, "p": [3.0, 4.0, 5.0]}
        held = {**read, "taken": "2026-12-22T17:00:00Z", "full": False, "p": [9.0, 20.0, 60.0]}
        elsewhere = {**read, "taken": "2026-12-22T18:00:00Z", "machine": "AMD Threadripper 9985WX"}
        real = speedup_timeline.self_play_hours.self_play
        self.addCleanup(setattr, speedup_timeline.self_play_hours, "self_play", real)
        # The newest, not the best; not one the machine was busy through, and
        # not another machine's.
        speedup_timeline.self_play_hours.self_play = lambda source: {"hours": [older, read, held, elsewhere]}
        self.assertEqual(performance_page.newest_hour(ROOT), {
            "taken": "2026-12-22", "games": 11105, "minutes": 60.3, "p": [3.8, 5.0, 6.4], "cpu": 4.9, "turns": 201, "workers": 16,
            "build": "60eb43fec", "machine": performance_page.SELF_PLAY_CHIP})
        # How the hour's games were spread goes with it once an hour says it.
        speedup_timeline.self_play_hours.self_play = lambda source: {"hours": [older, {**read, "spans": {"13": 11105}}]}
        spread = performance_page.newest_hour(ROOT)
        self.assertEqual((spread["spans"], spread["per_tenfold"]), ({"13": 11105}, 40))
        speedup_timeline.self_play_hours.self_play = lambda source: {"hours": [held, elsewhere]}
        self.assertIsNone(performance_page.newest_hour(ROOT))
        self.assertEqual(performance_page.daily_hours(ROOT), [])
        # Three percentiles, so three tiles: the two it does not keep are not drawn.
        self.assertIn("p: [null, ...HOUR.p, null]", PAGE)
        self.assertIn("if (w.p[i] == null) return;", PAGE)
        # The machine is the one the snapshot's batches were played on.
        self.assertIn("on one MacBook Pro (M5 Max)", PAGE)

    def test_a_day_of_hours_is_its_middle_one(self):
        def hour(taken: str, middle: float, **more: object) -> dict:
            return {"taken": taken + ":00:04Z", "minutes": 60.0, "games": 9000, "games_an_hour": 9000.0, "p": [middle - 1, middle, middle + 2],
                    "cpu_a_game": 4.9, "turns": 200, "workers": 16, "build": "60eb43fec", "machine": performance_page.SELF_PLAY_CHIP, "full": True, **more}

        real = speedup_timeline.self_play_hours.self_play
        self.addCleanup(setattr, speedup_timeline.self_play_hours, "self_play", real)
        speedup_timeline.self_play_hours.self_play = lambda source: {"hours": [
            hour("2026-12-20T22", 9.0), hour("2026-12-20T04", 5.0), hour("2026-12-20T10", 6.0),
            # Of two, the faster (nearest rank); and never an hour the machine
            # was busy through, or another machine's.
            hour("2026-12-22T04", 8.0), hour("2026-12-22T10", 7.0), hour("2026-12-22T16", 1.5, full=False),
            hour("2026-12-23T04", 1.5, machine="AMD Threadripper 9985WX")]}
        days = performance_page.daily_hours(ROOT)
        self.assertEqual([(day["taken"], day["p"]) for day in days],
                         [("2026-12-20T10:00", [5.0, 6.0, 8.0]), ("2026-12-22T10:00", [6.0, 7.0, 9.0])])
        self.assertEqual(days[0], {"taken": "2026-12-20T10:00", "games": 9000, "p": [5.0, 6.0, 8.0], "turns": 200, "workers": 16, "build": "60eb43fec"})
        # Unreviewed draws them and is sent them; this page is not.
        record = {"days": days, "hour": {"p": [1, 2, 3]}, "videos": [1], "windows": {}}
        random = (pathlib.Path(performance_page.__file__).resolve().parent / "random.html").read_text(encoding="utf-8")
        self.assertEqual(performance_page.for_page(record, random), {"days": days, "hour": {"p": [1, 2, 3]}, "windows": {}})
        self.assertEqual(performance_page.for_page(record, PAGE), {key: value for key, value in record.items() if key != "days"})
        # Of where a turn goes it draws each rival's, and is sent no more.
        turn = {"games": 69, "a_turn": [2.4, 1.0, 0.4], "stretches": [1, 2], "rivals": [3], "rival_turns": 150}
        self.assertEqual(performance_page.for_page({**record, "turn": turn}, random)["turn"], {"rivals": [3], "rival_turns": 150})
        self.assertEqual(performance_page.for_page({**record, "turn": turn}, PAGE)["turn"], turn)

    def test_a_chart_is_drawn_from_its_second_reading(self):
        self.assertIn('<div class="res-kind perf-path-pair" id="perf-path-kind" hidden>', PAGE)
        self.assertIn('document.getElementById("perf-path-kind").hidden = walked.length < 2;', PAGE)

    def test_a_band_cut_at_the_edge_is_said_in_the_key_not_on_the_plot(self):
        self.assertNotIn("band clipped", PAGE)
        self.assertIn('document.getElementById("perf-control-cut").hidden = !clippedAny;', PAGE)

    def test_keyboard_tooltip_busy_only_days_and_hour_only_tiles_are_handled(self):
        self.assertIn("event.pageX != null ? event.pageX : (event.clientX || 0) + window.scrollX", PAGE)
        self.assertIn("const inspectable = [...new Set([...points, ...busy, ...faced].map((d) => d.day))].sort()", PAGE)
        self.assertIn("if (win() && (HOUR || BATCHES.length)) drawTiles();", PAGE)


class TheSiteList(unittest.TestCase):
    def test_performance_stands_under_charts_on_this_page_ringed(self):
        # Operator 2026-11-21: "a submenu appears under civvis 'Performance'
        # only when CIVVIS is selected", then "performance should be a page
        # similar to the home/ and other similar pages"; 2026-11-22: "Move
        # performance from under civvis to charts. Charts is where almost
        # all our charts can go. This keeps AI Debugger as a clean tool.
        # CIVVIS as a clean tool."
        nav = PAGE[PAGE.index('<nav class="site-nav"'):PAGE.index("</nav>")]
        self.assertEqual(
            re.findall(r'<a class="([^"]+)" href="([^"]+)"[^>]*>([^<]+)</a>', nav),
            [
                # Tournaments is a page of Charts/ since 2026-12-20, in the
                # order asked that day
                # (operator: "lets move tournaments under charts/. please
                # reorder: general, elo rankings, tournaments, win analytics, civ
                # analytics, civvis ai interpretability, civvis performance, project
                # chronology, less refined gen ai charts"),
                # and the folder, named Other since 2026-12-25, opens General.
                # The order asked on 2026-12-25 (operator: "first lets have battle
                # civvis... then civvis, then ai debugger, then home, then
                # other").
                ("site-link", "../../steam-mod-civvis-ai-fix/", 'Steam Mod:\nCIVVIS AI fix'),
                ("site-link", "../../", "CIVVIS"),
                ("site-link", "../../debugger", "AI Debugger"),
                ("site-link", "../../home/", "Home"),
                ("site-link", "../general/", "Other"),
                ("site-link sub-link", "../general/", "General"),
                ("site-link sub-link", "../elo-rankings/", "ELO Rankings"),
                ("site-link sub-link", "../tournaments/", "Tournaments"),
                ("site-link sub-link", "../win-analytics/", "Win Analytics"),
                ("site-link sub-link", "../civ-analytics/", "Civ Analytics"),
                ("site-link sub-link", "../civ-ai-interpretability/", "Civ AI Interpretability"),
                ("site-link sub-link", "./", "CIVVIS Performance"),
                ("site-link sub-link", "../project-chronology/", "Project Chronology"),
                ("site-link sub-link", "../unreviewed-gen-ai-charts/", "Unreviewed Gen AI Charts"),
                # The three games end the folder (operator, 2026-12-25: "lets
                # move thought exercises to the bottom of other"), in the
                # order of 2026-11-28.
                ("site-link sub-link", "../../edge-of-tomorrow", "CIVVIS: Edge of Tomorrow"),
                ("site-link sub-link", "../../doctor-strange", "Doctor Strange's CIVVIS"),
                ("site-link sub-link", "../../moneyball", "CIVVIS: Moneyball"),
            ],
        )
        self.assertEqual(nav.count('aria-current="page"'), 1)
        self.assertIn('<a class="site-link sub-link" href="./" aria-current="page">CIVVIS Performance</a>', nav)
        self.assertIn("  .site-folder:hover > .site-menu,\n  .site-folder:focus-within > .site-menu,\n  .site-folder.is-open > .site-menu { display: grid; }\n", PAGE)
        self.assertIn("<title>CIVVIS Performance · CIVVIS.ai</title>", PAGE)
        # Every link of the page stays in its lane.
        self.assertEqual(re.findall(r'(?:href|src)="(/[^"]*)"', PAGE), [])

    def test_charts_drops_its_pages_down_on_every_page(self):
        # Charts/ is a folder that drops down to its pages (operator
        # 2026-11-24: "charts/ can drop down folder style and the user can
        # pick the right chart"), on Home and Tournaments as on its own
        # pages. Until then a branch was folded unless one of its pages was
        # on screen. Its order is the operator's of the same day: "move ai
        # interpretablity to the top of the charts/ then civ analytics, win
        # analytics. elo rankings.. civvis performanc"; AI Insights stood over
        # them from later that day ("we want a new ai insights") until it left
        # the list on 2026-12-04 ("move ai inishgt chart into unreviewed gen
        # ai charts. scra the title and notes"). Since 2026-12-25 the folder
        # is named Other, the thought exercises stand at its foot, and the
        # viewer (CIVVIS and AI Debugger, the two tools) has the same folder,
        # shut until it is pointed at.
        self.assertIn(
            '<a class="site-link sub-link" href="./" aria-current="page">Win Analytics</a>\n'
            '          <a class="site-link sub-link" href="../civ-analytics/" ',
            RESEARCH,
        )
        self.assertIn('          <a class="site-link sub-link" href="../civvis-performance/" ', RESEARCH)
        # Since 2026-12-10 Civ AI Interpretability is the fourth, under ELO
        # Rankings (operator: "lets move civ ai interpreability under elo
        # rankings in the list"). Since 2026-12-20 the order is the one
        # asked that day, with Tournaments the third page of it: Home lists
        # the nine under charts/, and Tournaments the other eight beside it.
        order = [("general", "General"), ("elo-rankings", "ELO Rankings"), ("tournaments", "Tournaments"),
                 ("win-analytics", "Win Analytics"), ("civ-analytics", "Civ Analytics"),
                 ("civ-ai-interpretability", "Civ AI Interpretability"), ("civvis-performance", "CIVVIS Performance"),
                 ("project-chronology", "Project Chronology"), ("unreviewed-gen-ai-charts", "Unreviewed Gen AI Charts")]
        for page, under, own in ((LANDING, "../charts/", None), (TOURNAMENTS, "../", "Tournaments")):
            menu = page[page.index('<div class="site-menu">'):]
            menu = menu[:menu.index('<span class="site-group">')]
            self.assertEqual(
                re.findall(r'<a class="site-link sub-link" href="([^"]+)"[^>]*>([^<]+)</a>', menu),
                [("./" if name == own else f"{under}{address}/", name) for address, name in order],
            )
        menu = VIEWER[VIEWER.index('<div class="home-menu">'):VIEWER.index('<span class="home-group">')]
        self.assertEqual(re.findall(r'<a class="home-link" href="/charts/([^"]+)" target="_top"[^>]*>([^<]+)</a>', menu), order)
        self.assertNotIn(">AI Insights</a>", VIEWER)
        for gone in ("perflink", "under-watch", "opens-watching", "sub-link"):
            self.assertNotIn(gone, VIEWER)

    def test_publishing_builds_the_page_into_a_lane_whose_revision_has_it(self):
        # The lane's own page, filled by the lane's own script from the
        # lane's own record videos and snapshot (it was head's script and
        # head's record in both lanes until 2026-11-22).
        self.assertNotIn('"$repo_root/beta/performance', PUBLISH)
        for line in (
            'performance_page="$source_tree/beta/performance.html"',
            'if [ -f "$performance_page" ]; then',
            # At the address the page states itself (operator 2026-11-23:
            # "clean up the URL please. standardized."), which is its name
            # in the site list, under Charts/; `performance` is where a
            # revision from before pages said so had it.
            'performance_at="$(address "$performance_page" performance)"',
            'mkdir -p "$out/$performance_at"',
            'cp "$performance_page" "$out/$performance_at/index.html"',
            'fill performance_page.py "$out/$performance_at/index.html"',
            'pages+=("$performance_at")',
        ):
            self.assertIn(line, PUBLISH)
        self.assertIn('<link rel="canonical" href="https://civvis.ai/charts/civvis-performance/">', PAGE)
        verify = (BETA / "verify.py").read_text(encoding="utf-8")
        self.assertIn("""    "charts/civvis-performance": b'id="performance-data"',\n""", verify)
        self.assertIn("""    "performance": "charts/civvis-performance",\n""", verify)

    def test_meta_description_and_table_header_tooltips_are_accurate(self):
        desc = re.search(r'<meta name="description" content="([^"]+)">', PAGE).group(1)
        self.assertLessEqual(len(desc), 155)
        self.assertIn("build and test", desc)
        self.assertNotIn("train", desc)
        for col in (
            "Other seats",
            "Orders",
            "Deciding",
            "One in ten faster than",
            "A walk as one step",
            "Instructions for the path alone",
            "Faster than by hand",
            "Games an hour",
            "Simulator and throughput",
            "Games a minute",
            "The run reaches",
            "Rented",
            "Speedup it adds",
            "Machines",
            "An hour, list price",
            "An hour, spot price",
            "A year, list price",
        ):
            self.assertRegex(PAGE, rf'<th scope="col" title="[^"]+">{re.escape(col)}</th>')
        for label in (
            "Processor",
            "Faster than by hand",
            "Games a minute, every core",
            "Single thread score",
            "Multithread score",
            "Benchmark age",
        ):
            self.assertIn(f'"{label}": "', PAGE)
        self.assertIn('Measured or projected wall-clock time for one ', PAGE)


if __name__ == "__main__":
    unittest.main()
