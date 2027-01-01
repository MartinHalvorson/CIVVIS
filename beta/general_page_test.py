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
import functools
import http.server
import io
import json
import pathlib
import re
import shutil
import tempfile
import threading
import time
import unittest
from unittest import mock

import elo_page
import general_page
import home_rankings
import self_play_page
from headless import Chrome, chrome_installed, free_port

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
        # Single-seat Firaxis Benchmarking games follow `home_rankings.tournament_series`'s
        # rule, while multi-seat hotseat tables split off into `hotseat_testing`.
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

    def test_multi_seat_hotseat_tables_split_out_of_firaxis_and_dedup_with_hotseat_ledger(self):
        t6 = {**run("civvis-t6-20261121T131243Z", ago(days=20), "win"), "civ": "CIVILIZATION_GREECE+CIVILIZATION_VIETNAM"}
        t13 = {**run("civvis-t13-20261210T010000Z", ago(days=2), "defeat"), "civ": "CIVILIZATION_ROME"}
        solo = {**run("civvis-solo", ago(days=1), "win"), "civ": "CIVILIZATION_ROME"}
        rows = [t6, t13, solo]
        self.assertEqual(general_page.firaxis_games(rows), [(ago(days=1), 1)])
        hotseat_rows = [
            # Same tag as t13 in results.jsonl: counted once, not twice.
            {"tag": "civvis-t13-20261210T010000Z", "at": ago(days=2, hours=2).strftime("%Y-%m-%dT%H:%M:%SZ"),
             "ended": ago(days=2).strftime("%Y-%m-%dT%H:%M:%SZ"), "result_kind": "defeat"},
            # Continuation tag (`-cont1`) for the same game as t6 in results.jsonl: deduplicated.
            {"tag": "civvis-t6-20261121T131243Z-cont1", "at": ago(days=20, hours=3).strftime("%Y-%m-%dT%H:%M:%SZ"),
             "ended": ago(days=20).strftime("%Y-%m-%dT%H:%M:%SZ"), "result_kind": "victory"},
            # A dedicated hotseat_testing.jsonl game.
            {"tag": "hotseat-20261211T050000Z", "at": ago(days=1, hours=2).strftime("%Y-%m-%dT%H:%M:%SZ"),
             "ended": ago(days=1).strftime("%Y-%m-%dT%H:%M:%SZ"), "result_kind": "victory"},
            # Same start timestamp under a resumed tag: deduplicated.
            {"tag": "hotseat-20261211T050000Z-resume", "at": ago(days=1, hours=2).strftime("%Y-%m-%dT%H:%M:%SZ"),
             "ended": ago(hours=20).strftime("%Y-%m-%dT%H:%M:%SZ"), "result_kind": "victory"},
            # Firaxis self-play: Civilization VI itself with Firaxis's own AI in
            # every seat. Counted under firaxis_self_play, not hotseat_testing.
            {"tag": "firaxis-selfplay-1", "at": ago(days=3, hours=1).strftime("%Y-%m-%dT%H:%M:%SZ"),
             "ended": ago(days=3).strftime("%Y-%m-%dT%H:%M:%SZ"), "result_kind": "victory",
             "players": 6, "civvis_seats": 0, "firaxis_seats": 6},
            # A person's row or faulted row should never count here.
            {"tag": "hotseat-person", "person": "dev", "ended": ago(hours=5).strftime("%Y-%m-%dT%H:%M:%SZ")},
            {"tag": "hotseat-fault", "setup_fault": "bad", "ended": ago(hours=4).strftime("%Y-%m-%dT%H:%M:%SZ")},
        ]
        counted = general_page.hotseat_testing_games(rows, hotseat_rows)
        self.assertEqual(sorted(counted), sorted([(ago(days=20), 1), (ago(days=2), 1), (ago(days=1), 1)]))
        self.assertEqual(general_page.firaxis_self_play_games(hotseat_rows), [(ago(days=3), 1)])

    def test_firaxis_self_play_is_firaxis_s_own_ai_in_every_seat(self):
        """Operator, 2026-12-20: "Firaxis self-play should represent the
        previous potential speed/ability of self-play games within firaxis.
        say like 6 firaxis ais competing in a hotseat game or whatever". It
        is the game's own AI against itself, and no table of ours."""
        stamp = lambda **back: ago(**back).strftime("%Y-%m-%dT%H:%M:%SZ")  # noqa: E731

        def table(tag: str, days: int, **seats) -> dict:
            return {"tag": tag, "at": stamp(days=days, hours=1), "ended": stamp(days=days), "result_kind": "victory", **seats}

        six_firaxis = table("firaxis-selfplay-six", 9, players=6, civvis_seats=0, firaxis_seats=6)
        two_firaxis = table("firaxis-selfplay-duel", 8, players=2, civvis_seats=0, firaxis_seats=2)
        ran_out = {**table("firaxis-selfplay-time", 7, players=6, civvis_seats=0, firaxis_seats=6), "result_kind": "time"}
        # CIVVIS on every seat (`civ6_hotseat.py --self-play`) is ours: a Hot
        # Seat test, which is what this row counted until 2026-12-20.
        all_civvis = table("civ6-self-play-1", 6, players=2, civvis_seats=2, firaxis_seats=0)
        mixed = table("hotseat-mixed", 5, players=6, civvis_seats=3, firaxis_seats=3)
        # An AI mod in Firaxis's seats is not Firaxis's own AI.
        modded = {**table("rival-mod-selfplay", 4, players=6, civvis_seats=0, firaxis_seats=6), "rival_mods": ["rhai-5"]}
        # Not two seats of Firaxis's, or seats that are not counts at all.
        one_seat = table("one-firaxis-seat", 3, players=1, civvis_seats=0, firaxis_seats=1)
        unsaid = table("no-seats-said", 2)
        flags = table("seats-as-flags", 1, civvis_seats=False, firaxis_seats=True)
        no_count = table("civvis-seats-a-flag", 11, civvis_seats=False, firaxis_seats=6)
        # One that never finished is not a game, here as for a table.
        stopped = {**table("firaxis-selfplay-stopped", 10, players=6, civvis_seats=0, firaxis_seats=6), "result_kind": "stopped"}
        hotseat_rows = [six_firaxis, two_firaxis, ran_out, all_civvis, mixed, modded, one_seat, unsaid, flags, no_count, stopped]
        self.assertEqual(
            sorted(general_page.firaxis_self_play_games(hotseat_rows)),
            [(ago(days=9), 1), (ago(days=8), 1), (ago(days=7), 1)],
        )
        self.assertEqual(
            sorted(general_page.hotseat_testing_games([], hotseat_rows)),
            [(ago(days=days), 1) for days in (11, 6, 5, 4, 3, 2, 1)],
        )
        # Every finished line is in one count and only one.
        both = general_page.firaxis_self_play_games(hotseat_rows) + general_page.hotseat_testing_games([], hotseat_rows)
        self.assertEqual(len(both), len(hotseat_rows) - 1)
        self.assertEqual(len(set(both)), len(both))
        # And the record says so in both parts.
        made = general_page.record(None, None, TO, hotseat_rows=hotseat_rows)
        self.assertEqual((made["firaxis_self_play"]["total"], made["hotseat_testing"]["total"]), (3, 7))

    def test_dev_playtesting_counts_dev_games_of_at_least_20_turns_including_centaurs_once(self):
        t = lambda **back: ago(**back).strftime("%Y-%m-%dT%H:%M:%SZ")  # noqa: E731
        people_rows = [
            # Standing game at turn 19: below threshold, skipped.
            {"tag": "dev-short", "person": "dev", "at": t(days=10), "ended": t(days=10), "turn": 19, "victory": "standing"},
            # Standing game at turn 20: meets threshold, counted.
            {"tag": "dev-20", "person": "dev", "at": t(days=9), "ended": t(days=9), "turn": 20, "victory": "standing"},
            # Standing + centaur continuation of the same game: counted once at latest ended.
            {"tag": "dev-pair-standing", "person": "dev", "at": t(days=6, hours=5), "ended": t(days=6), "turn": 48, "victory": "standing"},
            {"tag": "dev-pair-centaur", "person": "dev", "at": t(days=6, hours=5), "ended": t(days=5), "turn": 211,
             "closer": "jack", "taken_over": {"tag": "dev-pair-standing", "turn": 48}, "victory": "VICTORY_TECHNOLOGY"},
            # Standalone centaur game with handover at turn 25: counted.
            {"tag": "dev-centaur-only", "person": "dev", "at": t(days=3), "ended": t(days=2), "turn": 180,
             "closer": "holy", "taken_over": {"turn": 25}, "victory": "VICTORY_RELIGIOUS"},
            # Centaur game handed off at turn 12: dev played < 20 turns, skipped.
            {"tag": "dev-centaur-early", "person": "dev", "at": t(days=4), "ended": t(days=4), "turn": 200,
             "closer": "jack", "taken_over": {"turn": 12}, "victory": "VICTORY_SCIENCE"},
            # Another person's game: skipped.
            {"tag": "other-person", "person": "guest", "at": t(days=1), "ended": t(days=1), "turn": 80, "victory": "VICTORY_CONQUEST"},
        ]
        counted = general_page.dev_playtesting_games(people_rows)
        self.assertEqual(counted, [(ago(days=9), 1), (ago(days=5), 1), (ago(days=2), 1)])
        centaurs = general_page.centaur_games(people_rows)
        self.assertEqual(centaurs, [(ago(days=5), 1), (ago(days=2), 1)])

    def test_published_playtests_join_the_ledger_once_on_the_day_play_ended(self):
        # The four earlier games include both records for Playtest 2.
        ledger = [
            {"person": "dev", "turn": 41, "ended": "2026-12-01T09:08:02Z"},
            {"person": "dev", "turn": 25, "ended": "2026-12-03T14:58:08Z"},
            {"person": "dev", "turn": 48, "tag": "opening", "ended": "2026-12-06T01:45:39Z"},
            {"person": "dev", "closer": "jack", "taken_over": {"tag": "opening", "turn": 48},
             "ended": "2026-12-06T09:22:36Z"},
            {"person": "dev", "turn": 50, "ended": "2026-12-08T08:26:31Z"},
        ]
        to = datetime.datetime(2027, 1, 1, 12, tzinfo=UTC)
        with mock.patch.object(general_page, "times", return_value={}), \
                mock.patch.object(home_rankings, "results", return_value=[]), \
                mock.patch.object(self_play_page, "reports", return_value=[]), \
                mock.patch.object(general_page, "ledger_jsonl", side_effect=[[], ledger]):
            data = general_page.general(ROOT, to)
        dev, centaur = data["dev_playtesting"], data["centaur_games"]
        self.assertEqual((dev["total"], dev["week"], dev["undated"]), (13, 6, 0))
        self.assertEqual(dev["daily"][-7:], [2, 0, 1, 1, 1, 0, 1])
        self.assertEqual((centaur["total"], centaur["week"]), (3, 2))
        self.assertEqual(centaur["daily"][-7:], [0, 0, 0, 1, 1, 0, 0])
        self.assertEqual(len(ledger), 5)

        # Reimporting under the same tag or start time cannot add a game.
        later = [
            {"person": "dev", "tag": "playtest-4", "turn": 40, "ended": "2026-12-08T23:00:00Z"},
            {"person": "dev", "tag": "new-tag", "turn": 26, "at": "2026-12-29T05:48:25Z"},
        ]
        joined = general_page.record(None, None, to, people_rows=ledger + later + general_page.playtests(ROOT))
        self.assertEqual(joined["dev_playtesting"]["total"], dev["total"])
        self.assertEqual(joined["centaur_games"], centaur)
        self.assertEqual(dev["daily"][7:9], [1, 1])
        self.assertEqual(joined["dev_playtesting"]["daily"][7:9], [2, 0])

    def test_public_playtest_videos_are_distinct_from_games(self):
        tests = general_page.playtests(ROOT)
        videos = {row["video"] for row in tests}
        self.assertEqual(len(videos), len(tests))
        for row in tests:
            self.assertRegex(row["video"], r"^[A-Za-z0-9_-]{11}$")
            self.assertIsNotNone(general_page.moment(row.get("ended") or row.get("published")))
        # Playtest 2 has three parts, one of them a centaur. Playtest 3 has one.
        self.assertEqual(general_page.YOUTUBE_VIDEOS["dev_playtesting"], 4 + len(videos))
        self.assertEqual(general_page.YOUTUBE_VIDEOS["centaur_games"], 1 + sum("closer" in row for row in tests))
        self.assertIn("through Playtest 13", PAGE)
        self.assertIn("Playtests 4, 6 and 7 use upload dates", PAGE)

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
        # Two tournaments share a date. Include the undated one, but skip
        # the future report and any report that contributed no games.
        part = general_page.record(None, found + [("empty.json", report(0))], TO)["self_play"]
        self.assertEqual(part["tournaments"], 5)
        self.assertEqual((part["from"], part["daily"]), ("2026-12-03", [110, 0, 7, 0, 0, 0, 0, 0, 0, 3]))
        # The 5th's games ended a second before the 6th: under seven days
        # of 24 hours before 04:50 on the 12th, so the week's.
        self.assertEqual((part["week"], part["prior"], part["total"], part["undated"]), (10, 110, 125, 5))

    def test_no_game_is_no_kind_and_neither_kind_is_no_record(self):
        self.assertIsNone(general_page.kind([], TO))
        self.assertEqual(general_page.kind([], TO, keep_empty=True),
                         {"week": 0, "prior": 0, "total": 0, "undated": 0, "from": None, "daily": []})
        self.assertIsNone(general_page.record(None, None, TO))
        self.assertIsNone(general_page.record([], [], TO))
        only = general_page.record([run("civvis-a", ago(hours=1), "win")], None, TO)
        self.assertEqual((only["to"], only["span"], only["self_play"], only["dev_playtesting"], only["centaur_games"]),
                         ("2026-12-12T04:50:00Z", 7, None, None, None))
        self.assertEqual(only["firaxis"], {"week": 1, "prior": 0, "total": 1, "undated": 0, "from": "2026-12-12", "daily": [1],
                                           "videos": general_page.YOUTUBE_VIDEOS["firaxis"]})
        self.assertEqual(only["firaxis_self_play"], {"week": 0, "prior": 0, "total": 0, "undated": 0, "from": None, "daily": [],
                                                     "videos": general_page.YOUTUBE_VIDEOS["firaxis_self_play"]})
        self.assertEqual(only["hotseat_testing"], {"week": 0, "prior": 0, "total": 0, "undated": 0, "from": None, "daily": [],
                                                   "videos": general_page.YOUTUBE_VIDEOS["hotseat_testing"]})
        # Tournaments that say no day are counted and set on none.
        undated = general_page.record(None, [("a-probe.json", report(4))], TO)["self_play"]
        self.assertEqual(undated, {"tournaments": 1, "week": 0, "prior": 0, "total": 4, "undated": 4, "from": None, "daily": [],
                                   "videos": general_page.YOUTUBE_VIDEOS["self_play"]})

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
            self.assertNotIn("time", data["self_play"])
            # With a measure of how long a game takes, the kind has it; and
            # one that cannot be read costs the counts nothing.
            took = {"p": [3.8, 5.0, 6.4], "games": 11105, "from": "2026-12-22", "to": "2026-12-22"}
            with contextlib.redirect_stderr(io.StringIO()):
                with mock.patch.object(general_page, "times", return_value={"self_play": took, "firaxis": took}):
                    timed = general_page.general(tree, TO)
                with mock.patch.object(general_page, "times", side_effect=ValueError("odd")):
                    self.assertEqual(general_page.general(tree, TO), data)
            self.assertEqual(timed, {**data, "self_play": {**data["self_play"], "time": took}})

    def test_a_game_s_time_is_the_one_civvis_performance_reads(self):
        hour = {"taken": "2026-12-22", "games": 11105, "p": [3.8, 5.0, 6.4], "turns": 201}
        week = {"from": "2026-12-10", "to": "2026-12-16", "games": 102, "p": [607, 852, 1870], "turns": 191}
        with mock.patch.object(general_page.performance_page, "newest_hour", return_value=hour), \
                mock.patch.object(general_page.control_times, "control", return_value={"week": week}):
            self.assertEqual(general_page.times(pathlib.Path()), {
                "self_play": {"p": [3.8, 5.0, 6.4], "games": 11105, "from": "2026-12-22", "to": "2026-12-22"},
                "firaxis": {"p": [607, 852, 1870], "games": 102, "from": "2026-12-10", "to": "2026-12-16"}})
        with mock.patch.object(general_page.performance_page, "newest_hour", return_value=None), \
                mock.patch.object(general_page.control_times, "control", return_value=None):
            self.assertEqual(general_page.times(pathlib.Path()), {})

    def test_a_hot_seat_test_is_timed_when_it_was_played_in_one_go(self):
        def table(day: int, hours: float, *, run: str = "", **more) -> dict:
            began = datetime.datetime(2026, 12, day, 1, 38, 28, tzinfo=datetime.timezone.utc)
            return {"tag": "rhai5-match-" + (run or began.strftime("%Y%m%dT%H%M%SZ")), "at": began.strftime("%Y-%m-%dT%H:%M:%SZ"),
                    "ended": (began + datetime.timedelta(hours=hours)).strftime("%Y-%m-%dT%H:%M:%SZ"),
                    "players": 6, "civvis_seats": 3, "firaxis_seats": 3, "result_kind": "victory", **more}

        played = [table(17, 3.5), table(18, 4.8), table(19, 2.0), table(20, 3.0), table(21, 2.2)]
        took = {"p": [7200.0, 10800.0, 17280.0], "games": 5, "from": "2026-12-17", "to": "2026-12-21"}
        self.assertEqual(general_page.hotseat_time(played), took)
        others = [
            # Picked up again: the start it had, and the tag of the run that
            # finished it a day later. Its span holds the hours it stood still.
            table(10, 35.0, run="20261211T105358Z"),
            # A tag that says no time, or none that a clock has.
            table(11, 1.0, run="by-hand"), table(12, 1.0, run="20261399T256199Z"),
            # No ending of its own, so nothing to time.
            table(13, 1.0, ended=None),
            # Another row's game: Firaxis's own AI in every seat.
            table(14, 0.1, civvis_seats=0, firaxis_seats=6),
        ]
        self.assertEqual(general_page.hotseat_time(played + others), took)
        # Too few to say "eight in ten" of, and none at all.
        self.assertIsNone(general_page.hotseat_time(played[1:] + others))
        self.assertIsNone(general_page.hotseat_time(None))

    def test_a_firaxis_self_play_game_is_timed_by_the_harness_s_run_clock(self):
        def game(day: int, seconds: object, **more) -> dict:
            began = datetime.datetime(2026, 12, day, 1, 38, 28, tzinfo=datetime.timezone.utc)
            return {"tag": "firaxis-selfplay-" + began.strftime("%Y%m%dT%H%M%SZ"), "at": began.strftime("%Y-%m-%dT%H:%M:%SZ"),
                    "ended": (began + datetime.timedelta(hours=2)).strftime("%Y-%m-%dT%H:%M:%SZ"), "players": 6,
                    "civvis_seats": 0, "firaxis_seats": 6, "result_kind": "victory", "seconds": seconds, **more}

        # The run clock, and not the span from `at` to `ended` (two hours here).
        played = [game(17, 331.9), game(18, 600.3), game(19, 420.0), game(20, 480), game(21, 540.5)]
        took = {"p": [331.9, 480, 600.3], "games": 5, "from": "2026-12-17", "to": "2026-12-21", "nine": [331.9, 600.3]}
        self.assertEqual(general_page.firaxis_self_play_time(played), took)
        others = [
            # Counted, with no clock of its own.
            game(10, None), game(11, True), game(12, 0),
            # Not Firaxis self-play: an AI mod's game and a Hot Seat test.
            game(13, 60.0, rival_mods=["rhai-5"]), game(14, 60.0, civvis_seats=1, firaxis_seats=5),
            # Stopped before anybody won.
            game(15, 60.0, result_kind="stopped"),
            # The same game twice.
            dict(played[0]),
        ]
        self.assertEqual(general_page.firaxis_self_play_time(played + others), took)
        self.assertIsNone(general_page.firaxis_self_play_time(played[1:] + others[:-1]))
        self.assertIsNone(general_page.firaxis_self_play_time(None))
        # One game in twenty at either end is outside the range Home shows,
        # so one that sat on a busy Mac does not stretch it.
        many = general_page.firaxis_self_play_time([game(1 + at, 300 + 10 * at) for at in range(19)] + [game(20, 9000), game(21, 60)])
        self.assertEqual((many["p"], many["nine"], many["games"]), ([310, 390, 470], [300, 480], 21))
        # And it reaches Home's row.
        with mock.patch.object(general_page, "times", return_value={}), \
                mock.patch.object(general_page.home_rankings, "results", return_value=[]), \
                mock.patch.object(general_page.self_play_page, "reports", return_value=[]), \
                mock.patch.object(general_page, "ledger_jsonl", return_value=played):
            data = general_page.general(pathlib.Path(), datetime.datetime(2026, 12, 26, tzinfo=datetime.timezone.utc))
        self.assertEqual((data["firaxis_self_play"]["total"], data["firaxis_self_play"]["time"]), (5, took))

    def test_a_kind_with_no_measure_keeps_the_time_home_is_written_with(self):
        with mock.patch.object(general_page, "times", return_value={}), \
                mock.patch.object(general_page.home_rankings, "results", return_value=[]), \
                mock.patch.object(general_page.self_play_page, "reports", return_value=[("2026-12-11-a.json", report(9))]), \
                mock.patch.object(general_page, "ledger_jsonl", return_value=[
                    {"tag": "one-table", "at": "2026-12-10T01:00:00Z", "ended": "2026-12-10T04:00:00Z", "players": 6,
                     "civvis_seats": 3, "firaxis_seats": 3, "result_kind": "victory"}]):
            data = general_page.general(pathlib.Path(), TO)
        self.assertEqual(data["hotseat_testing"]["total"], 1)
        self.assertNotIn("time", data["hotseat_testing"])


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
            self.assertIn("12 CIVVIS self-play games", said.getvalue())
            self.assertIn("no Firaxis Single Player Benchmarking", said.getvalue())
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
    def test_home_stacks_six_total_rows_between_elo_and_videos(self):
        main = HOME[HOME.index('<main class="shell">'):HOME.index("</main>")]
        sections = re.findall(r'<section class="[^"]*" id="([^"]+)"', main)
        # Series, ELO Leaderboard, then the vertically stacked game-count
        # rows (five primary rows + one indented subrow), then the six videos.
        self.assertEqual(sections, ["series", "elo", "games", "watch"])
        games = main[main.index('<section class="home-games"'):main.index("</section>", main.index('<section class="home-games"'))]
        self.assertIn('<section class="home-games" id="games" aria-label="Games played" hidden>', games)
        self.assertIn('<h2 class="res-side-title">Games played</h2>', games)
        self.assertIn('href="../charts/general/"', games)
        tiles = re.findall(
            r'<a class="games-tile ([a-z -]+)" id="([a-z-]+)" href="([^"]+)" title="[^"]*" hidden>\s*'
            r'<span class="games-tile-copy">\s*'
            r'<span class="games-tile-label"><span class="games-swatch" aria-hidden="true"></span>([^<]+)</span>\s*'
            r'<span class="games-tile-desc">([^<]+)</span>\s*'
            r'</span>\s*'
            r'<span class="games-tile-stats">\s*'
            r'<span class="games-tile-value" data-games-total></span>\s*'
            r'(?:<span class="games-tile-tournaments" data-games-tournaments hidden></span>\s*)?'
            r'(<span class="games-tile-max" data-games-max hidden></span>\s*)?'
            r'</span>\s*'
            r'<svg class="games-tile-spark"[^>]*></svg>\s*'
            r'<span class="games-tile-time" data-games-time[^>]*>\s*'
            r'<span class="games-tile-time-val">([^<]+)</span>',
            games,
        )
        self.assertEqual(
            [(cls, tid, href, name, bool(max_slot), dur) for cls, tid, href, name, _, max_slot, dur in tiles],
            [
                ("is-firaxis-self-play", "games-firaxis-self-play", "../charts/general/#firaxis-self-play", "Firaxis self-play", False, "~7 min"),
                ("is-self-play", "games-self-play", "../charts/general/#self-play", "CIVVIS self-play games", True, "4–6 s"),
                ("is-firaxis", "games-firaxis", "../charts/general/#firaxis", "Firaxis Single Player Benchmarking", True, "10–31 min"),
                ("is-hotseat-testing", "games-hotseat-testing", "../charts/general/#hotseat-testing", "Firaxis Hotseat Testing", False, "2–5 hrs"),
                ("is-dev-playtesting", "games-dev-playtesting", "../charts/general/#dev-playtesting", "Dev Playtesting", False, "1–10 hrs"),
                ("is-centaur-games is-sub", "games-centaur-games", "../charts/general/#centaur-games", "Centaur Games", False, "1–5 hrs"),
            ],
        )
        self.assertIn('<span class="games-tile-meta-lbl" data-games-range>5–10 min</span>', games)
        for _, _, _, name, desc, _, _ in tiles:
            self.assertGreater(len(desc.split()), 8, name)
        # A kind of game is described once: Home says what General says.
        said = dict(re.findall(r'<section class="[^"]*" id="([a-z-]+)".*?<p class="gen-sub">(.*?)</p>', PAGE, re.S))
        self.assertEqual({tid[len("games-"):]: desc for _, tid, _, _, desc, _, _ in tiles}, said)
        # No "last 7 days" or trend numbers on Home, while keeping all 6 trend sparklines,
        # 6 time ranges, 6 YouTube video counts, and the 24 hr peak slots on self-play and
        # Firaxis Single Player Benchmarking alone, plus the final Thought exercises /
        # Minigames row with its three subindented minigame rows underneath.
        self.assertNotIn("data-games-span", HOME)
        self.assertNotIn("data-games-more", HOME)
        self.assertNotIn("last 7 days", games.lower())
        self.assertEqual(games.count("data-games-spark"), 6)
        self.assertEqual(games.count("data-games-time"), 6)
        self.assertEqual(games.count("data-games-videos"), 6)
        thought_tiles = re.findall(
            r'<a class="games-tile ((?:is-sub )?is-[a-z-]+)" id="([a-z-]+)" href="([^"]+)" title="[^"]*" hidden>\s*'
            r'<span class="games-tile-copy">\s*'
            r'<span class="games-tile-label"><span class="games-swatch" aria-hidden="true"></span>([^<]+)</span>\s*'
            r'<span class="games-tile-desc">([^<]+)</span>\s*'
            r'</span>\s*'
            r'<span class="games-tile-stats">\s*'
            r'<span class="games-tile-value"(?: data-games-total>0|><span data-games-total>0</span> <small class="games-tile-unit" data-games-unit>sets</small>)</span>\s*'
            r'<span class="games-tile-max" data-games-max>[^<]*(?:<b>0</b>[^<]*)?</span>\s*'
            r'</span>',
            games,
        )
        self.assertEqual(
            [(cls, tid, href, name) for cls, tid, href, name, _ in thought_tiles],
            [
                ("is-thought-exercises", "games-thought-exercises", "../edge-of-tomorrow", "Thought exercises / Minigames"),
                ("is-sub is-edge-of-tomorrow", "games-edge-of-tomorrow", "../edge-of-tomorrow", "CIVVIS: Edge of Tomorrow"),
                ("is-sub is-doctor-strange", "games-doctor-strange", "../doctor-strange", "Doctor Strange's CIVVIS"),
                ("is-sub is-moneyball", "games-moneyball", "../moneyball", "CIVVIS: Moneyball"),
            ],
        )
        for _, _, _, name, desc in thought_tiles:
            self.assertGreater(len(desc.split()), 8, name)
        self.assertIn('const THOUGHT_KEY = "civvis-thought-exercises-v1";', HOME)
        self.assertGreater(games.index('id="games-thought-exercises"'), games.index('id="games-centaur-games"'))
        self.assertIn("  .home-games { display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; margin: 0 0 26px; }\n", HOME)
        self.assertIn("  .home-games[hidden], .games-tile[hidden] { display: none; }\n", HOME)
        self.assertIn("  .games-tile-max[hidden] { display: none; }\n", HOME)

    def test_home_compares_both_play_modes_between_the_leaderboard_and_game_counts(self):
        start = HOME.index("</section>", HOME.index('id="elo"'))
        comparison = HOME[start:HOME.index('<section class="home-games"')]
        self.assertEqual(re.findall(r'<div class="games-visual-name">([^<]+)</div>', comparison),
                         ["Firaxis play", "CIVVIS self-play"])
        firaxis = comparison.split('id="games-visual-firaxis"', 1)[1].split("</figure>", 1)[0]
        self.assertIn("proven beating Firaxis Lv 8 Deity and all known Civ AI mods.", firaxis)
        self.assertIn('<a class="games-visual-frame" href="../steam-mod-civvis-ai-fix/"', comparison)
        self.assertIn('<a class="games-visual-frame" href="../"', comparison)
        self.assertEqual(
            re.findall(r'<a class="games-visual-cta" href="([^"]+)">', comparison),
            ["../steam-mod-civvis-ai-fix/", "../"],
        )
        for asset in ("firaxis-civ6.webp", "civvis-sim.webp"):
            self.assertIn(f'src="assets/{asset}"', comparison)
            self.assertEqual(HOME.count(f'src="assets/{asset}"'), 1)
            self.assertTrue((BETA / "assets" / asset).is_file(), f"missing beta/assets/{asset}")

    def test_general_is_the_first_page_under_charts_and_ringed(self):
        self.assertIn("<title>General · CIVVIS.ai</title>", PAGE)
        self.assertIn('<link rel="canonical" href="https://civvis.ai/charts/general/">', PAGE)
        nav = PAGE[PAGE.index('<nav class="site-nav"'):PAGE.index("</nav>")]
        # The charts: the thought exercises stand under them since 2026-12-25.
        menu = nav[nav.index('<div class="site-menu">'):nav.index('<span class="site-group">')]
        names = re.findall(r'<a class="site-link sub-link" href="([^"]+)"[^>]*>([^<]+)</a>', menu)
        # The first page under Charts/ since 2026-12-20, the last until then
        # (operator: "lets move tournaments under charts/. please
        # reorder: general, elo rankings, tournaments, win analytics, civ
        # analytics, civvis ai interpretability, civvis performance, project
        # chronology, less refined gen ai charts"),
        # so Other, as Charts/ is named since 2026-12-25, opens it, from
        # this page too.
        self.assertEqual(names[:2], [("./", "General"), ("../elo-rankings/", "ELO Rankings")])
        self.assertIn('<a class="site-link" href="./" title="Charts of the games CIVVIS AI agents play, and thought exercises to play yourself.">Other</a>', nav)
        self.assertEqual(nav.count('aria-current="page"'), 1)
        self.assertIn('<a class="site-link sub-link" href="./" aria-current="page">General</a>', nav)

    def test_every_other_page_lists_it_first_under_charts_with_the_same_words(self):
        said = ('        <div class="site-menu">\n'
                '          <a class="site-link sub-link" href="{general}" '
                'title="How many games are played, over time: CIVVIS self-play, Firaxis Single Player Benchmarking, '
                'Firaxis Hotseat Testing and Dev Playtesting.">General</a>\n')
        sources = sorted(source for source in set(re.findall(r'_page="\$source_tree/beta/([a-z_]+\.html)"', PUBLISH))
                         if (BETA / source).is_file())
        listing = [source for source in sources if ">General</a>" in (BETA / source).read_text(encoding="utf-8")]
        # Discovered: Home, the eight other pages of Charts/ (Tournaments is
        # one of them since 2026-12-20), the setup page, and this one.
        self.assertGreaterEqual(len(listing), 11)
        self.assertIn("general.html", listing)
        for source in listing:
            if source == "general.html":
                continue
            with self.subTest(page=source):
                text = (BETA / source).read_text(encoding="utf-8")
                # Beside it for a page of Charts/, under charts/ from the others.
                beside = '<link rel="canonical" href="https://civvis.ai/charts/' in text
                self.assertIn(said.format(general="../general/" if beside else "../charts/general/"), text)

    def test_it_opens_on_one_line_and_says_so_when_it_has_no_record(self):
        main = PAGE[PAGE.index('<main class="shell">'):PAGE.index("</main>")]
        self.assertEqual(main.count('<p class="intro">'), 1)
        intro = main[main.index('<p class="intro">'):main.index("</p>")]
        self.assertLess(len(re.sub(r"\s+", " ", re.sub(r"<[^>]+>", "", intro))), 220)
        self.assertIn('<p class="gen-empty" id="gen-empty">', PAGE)
        self.assertIn('<div class="gen-record" id="gen-record" hidden>', PAGE)

    def test_the_page_has_a_card_a_kind_where_home_s_figures_open(self):
        cards = re.findall(r'<section class="gen-card ([a-z-]+)" id="([a-z-]+)" aria-labelledby="([a-z-]+)" hidden>', PAGE)
        self.assertEqual(cards, [
            ("gen-self-play", "self-play", "gen-title-self-play"),
            ("gen-firaxis-self-play", "firaxis-self-play", "gen-title-firaxis-self-play"),
            ("gen-firaxis", "firaxis", "gen-title-firaxis"),
            ("gen-hotseat-testing", "hotseat-testing", "gen-title-hotseat-testing"),
            ("gen-dev-playtesting", "dev-playtesting", "gen-title-dev-playtesting"),
            ("gen-centaur-games", "centaur-games", "gen-title-centaur-games"),
        ])
        for _, anchor, _ in cards:
            self.assertIn(f'href="../charts/general/#{anchor}"', HOME)
        # The names are Home's own.
        for name in (
            "CIVVIS self-play games", "Firaxis self-play", "Firaxis Single Player Benchmarking",
            "Firaxis Hotseat Testing", "Dev Playtesting", "Centaur Games",
        ):
            self.assertIn(f'<span class="gen-swatch" aria-hidden="true"></span>{name}</h2>', PAGE)
            self.assertIn(f'<span class="games-swatch" aria-hidden="true"></span>{name}</span>', HOME)
        # One row of switches over all six charts, and a table for each.
        self.assertEqual(re.findall(r'data-view="([a-z]+)" aria-pressed="(true|false)"', PAGE), [("week", "true"), ("day", "false"), ("total", "false")])
        self.assertEqual(re.findall(r'data-range="([a-z0-9]+)" aria-pressed="(true|false)"', PAGE), [("30", "false"), ("90", "false"), ("all", "true")])
        self.assertEqual(PAGE.count('class="gen-table-toggle" aria-pressed="false"'), 6)
        self.assertLess(PAGE.index('<div class="gen-filters">'), PAGE.index('<section class="gen-card'))
        self.assertIn('<a class="gen-play-cta" href="../../steam-mod-civvis-ai-fix/"', PAGE)

    def test_a_kind_has_one_colour_on_both_pages(self):
        self.assertIn(
            "    --c-self-play: #d95926;\n"
            "    --c-firaxis-self-play: #e58359;\n"
            "    --c-firaxis: #3987e5;\n"
            "    --c-hotseat-testing: #199e70;\n"
            "    --c-dev-playtesting: #a78bfa;\n"
            "    --c-centaur-games: #c4b5fd;\n",
            PAGE,
        )
        self.assertIn(
            "  .gen-self-play { --c: var(--c-self-play); }\n"
            "  .gen-firaxis-self-play { --c: var(--c-firaxis-self-play); }\n"
            "  .gen-firaxis { --c: var(--c-firaxis); }\n"
            "  .gen-hotseat-testing { --c: var(--c-hotseat-testing); }\n"
            "  .gen-dev-playtesting { --c: var(--c-dev-playtesting); }\n"
            "  .gen-centaur-games { --c: var(--c-centaur-games); }\n",
            PAGE,
        )
        self.assertIn(
            "  .games-tile.is-self-play { --c: #d95926; }\n"
            "  .games-tile.is-firaxis-self-play { --c: #e58359; }\n"
            "  .games-tile.is-firaxis { --c: #3987e5; }\n"
            "  .games-tile.is-hotseat-testing { --c: #199e70; }\n"
            "  .games-tile.is-dev-playtesting { --c: #a78bfa; }\n"
            "  .games-tile.is-centaur-games { --c: #c4b5fd; }\n",
            HOME,
        )

    def test_the_self_play_games_are_the_tournaments_pages_own_count(self):
        # The module says the self-play games are the list the Tournaments
        # page shows: held against that page's record of this repository.
        found = self_play_page.reports(ROOT)
        self.assertTrue(found, "no report under docs/gene_screens: the glob or the directory moved")
        shown = self_play_page.self_play(ROOT)
        counted = general_page.record(None, found, datetime.datetime.now(UTC))["self_play"]
        self.assertEqual(counted["total"], shown["totals"]["games"])
        self.assertEqual(counted["tournaments"], shown["totals"]["tournaments"])
        self.assertEqual(counted["undated"], sum(row["games"] for row in shown["tournaments"] if not row["started"] and not row["date"]))
        self.assertEqual(sum(counted["daily"]), counted["total"] - counted["undated"])
        self.assertEqual(counted["from"], min(row["date"] for row in shown["tournaments"] if row["date"]))


def made() -> dict:
    """A record made here: 60 days of self-play and Firaxis Benchmarking
    games, plus automated hotseat testing and Dev Playtesting games."""
    rows, found, hotseat_rows, people_rows = [], [], [], []
    for back in range(60):
        at = ago(days=back, hours=2)
        for game in range((back * 7) % 5 + (2 if back % 3 == 0 else 0)):
            rows.append(run(f"civvis-{back}-{game}", at - datetime.timedelta(minutes=game), "win" if game % 4 == 0 else "defeat"))
        if back % 9 != 4:
            found.append((f"{at:%Y-%m-%d}-standard-continuous-{back}-total-seats-{at:%Y%m%dT%H%M%S}Z-{back:04x}.json",
                          timed(1500 + 137 * (back % 11), at - datetime.timedelta(hours=3), 3)))
    for back in (21, 9, 2):
        at = ago(days=back, hours=2)
        hotseat_rows.append({"tag": f"hotseat-{back}", "at": (at - datetime.timedelta(hours=1)).strftime("%Y-%m-%dT%H:%M:%SZ"),
                             "ended": at.strftime("%Y-%m-%dT%H:%M:%SZ"), "result_kind": "victory",
                             "players": 6, "civvis_seats": 2, "firaxis_seats": 4})
    for back in (15, 4):
        at = ago(days=back, hours=3)
        hotseat_rows.append({"tag": f"firaxis-self-{back}", "at": (at - datetime.timedelta(hours=1)).strftime("%Y-%m-%dT%H:%M:%SZ"),
                             "ended": at.strftime("%Y-%m-%dT%H:%M:%SZ"), "result_kind": "victory",
                             "players": 6, "civvis_seats": 0, "firaxis_seats": 6})
    for back, turns in ((12, 41), (8, 25), (5, 48), (2, 50)):
        at = ago(days=back, hours=1)
        people_rows.append({"tag": f"dev-{back}", "person": "dev", "at": (at - datetime.timedelta(hours=2)).strftime("%Y-%m-%dT%H:%M:%SZ"),
                            "ended": at.strftime("%Y-%m-%dT%H:%M:%SZ"), "turn": turns, "victory": "standing"})
    centaur_at = ago(days=5, hours=1)
    people_rows.append({"tag": "dev-5-centaur", "person": "dev", "at": (centaur_at - datetime.timedelta(hours=2)).strftime("%Y-%m-%dT%H:%M:%SZ"),
                        "ended": ago(days=4, hours=20).strftime("%Y-%m-%dT%H:%M:%SZ"), "turn": 211, "closer": "jack",
                        "taken_over": {"tag": "dev-5", "turn": 48}, "victory": "VICTORY_TECHNOLOGY"})
    data = general_page.record(rows, found, TO, hotseat_rows=hotseat_rows, people_rows=people_rows)
    # Times unlike the ones Home is written with, so a page that left its own
    # standing would be seen to.
    data["self_play"]["time"] = {"p": [2.2, 3.04, 9.6], "games": 11105, "from": "2026-12-22", "to": "2026-12-22"}
    data["firaxis_self_play"]["time"] = {"p": [318, 471.4, 650], "nine": [250, 730], "games": 12, "from": "2026-11-24", "to": "2026-12-22"}
    data["firaxis"]["time"] = {"p": [300, 852, 1870], "games": 102, "from": "2026-12-10", "to": "2026-12-16"}
    data["hotseat_testing"]["time"] = {"p": [9360, 12600, 30000], "games": 12, "from": "2026-12-17", "to": "2026-12-22"}
    return data


HOME_READ = """(() => {
  const text = (node) => (node ? node.textContent : null);
  const rect = (node) => {
    if (!node) return null;
    const r = node.getBoundingClientRect();
    return { left: Math.round(r.left), top: Math.round(r.top), right: Math.round(r.right), bottom: Math.round(r.bottom), width: Math.round(r.width), height: Math.round(r.height) };
  };
  const root = document.documentElement, section = document.getElementById("games");
  const visual = (id) => {
    const node = document.getElementById(id);
    const img = node ? node.querySelector("img") : null;
    return node ? {
      box: rect(node),
      imgLoaded: !!(img && img.complete && img.naturalWidth > 0 && img.naturalHeight > 0),
      imgSize: img ? [img.naturalWidth, img.naturalHeight] : null,
    } : null;
  };
  return {
    hidden: section.hidden,
    sectionBox: rect(section),
    elo: rect(document.getElementById("elo")),
    tiles: [...section.querySelectorAll(".games-tile")].map((tile) => {
      const maxNode = tile.querySelector("[data-games-max]");
      const stats = tile.querySelector(".games-tile-stats");
      const spark = tile.querySelector("[data-games-spark]");
      const cta = tile.querySelector(".games-tile-cta");
      const time = tile.querySelector("[data-games-time]");
      const videos = tile.querySelector("[data-games-videos]");
      return {
        id: tile.id,
        sub: tile.classList.contains("is-sub"),
        hidden: tile.hidden,
        label: text(tile.querySelector(".games-tile-label")),
        labelSize: parseFloat(getComputedStyle(tile.querySelector(".games-tile-label")).fontSize),
        desc: text(tile.querySelector(".games-tile-desc")),
        total: text(tile.querySelector("[data-games-total]")),
        tournaments: tile.querySelector("[data-games-tournaments]")?.innerText ?? null,
        unit: text(tile.querySelector("[data-games-unit]")),
        max: maxNode ? text(maxNode) : null,
        maxHidden: maxNode ? maxNode.hidden : null,
        maxTitle: maxNode ? (maxNode.getAttribute("title") || "") : null,
        time: text(tile.querySelector(".games-tile-time-val")),
        timeUnder: text(tile.querySelector("[data-games-time] .games-tile-meta-lbl")),
        timeTitle: time ? time.getAttribute("title") : null,
        trend: [...tile.querySelectorAll("[data-games-spark] path")].flatMap((path) => path.getAttribute("d").slice(1).split("L").map((at) => at.split(",").map(Number))),
        videos: text(tile.querySelector("[data-games-video-count]")),
        videosLbl: text(tile.querySelector("[data-games-video-lbl]")),
        videosEmpty: videos ? videos.classList.contains("is-empty") : null,
        line: tile.querySelectorAll("[data-games-spark] path").length,
        dot: tile.querySelectorAll("[data-games-spark] circle").length,
        cta: text(cta),
        box: [Math.round(tile.getBoundingClientRect().left), Math.round(tile.getBoundingClientRect().top)],
        rect: rect(tile),
        statsRight: stats ? Math.round(stats.getBoundingClientRect().right) : null,
        sparkLeft: spark ? Math.round(spark.getBoundingClientRect().left) : null,
        timeRight: time ? Math.round(time.getBoundingClientRect().right) : null,
        videosRight: videos ? Math.round(videos.getBoundingClientRect().right) : null,
        ctaRight: cta ? Math.round(cta.getBoundingClientRect().right) : null,
      };
    }),
    firaxisVisual: visual("games-visual-firaxis"),
    civvisVisual: visual("games-visual-civvis"),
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
        if (BETA / "assets").is_dir():
            shutil.copytree(BETA / "assets", cls.stage / "assets")
        cls.chrome = None
        cls.server = None
        cls.record = made()
        cls.pages = {}
        edge = {
            **cls.record,
            # Undated-only self-play: total is shown, 24 hr peak stays hidden.
            "self_play": {"week": 0, "prior": 0, "total": 120, "undated": 120, "from": None, "daily": []},
            # Firaxis with tied peak days: reports the most recent peak UTC day.
            "firaxis": {"week": 25, "prior": 0, "total": 25, "undated": 0, "from": "2026-12-10", "daily": [10, 5, 10]},
        }
        single = {
            **cls.record,
            "self_play": {**edge["self_play"], "tournaments": 1},
            "firaxis": {"week": 1, "prior": 0, "total": 1, "undated": 0, "from": "2026-12-12", "daily": [1]},
        }
        class QuietHandler(http.server.SimpleHTTPRequestHandler):
            def log_message(self, *args):
                pass
        http_port = free_port()
        cls.server = http.server.ThreadingHTTPServer(
            ("127.0.0.1", http_port), functools.partial(QuietHandler, directory=str(cls.stage)))
        threading.Thread(target=cls.server.serve_forever, daemon=True).start()
        for name, page, data in (
            ("home", elo_page.fill(HOME, {"scoreboard": elo_page.scoreboard({})}), cls.record),
            ("general", PAGE, cls.record),
            ("home-bare", HOME, None),
            ("general-bare", PAGE, None),
            ("home-half", HOME, {**cls.record, "self_play": None}),
            ("home-edge", HOME, edge),
            ("home-single", HOME, single),
        ):
            path = cls.stage / f"{name}.html"
            path.write_text(general_page.fill(page, data), encoding="utf-8")
            cls.pages[name] = f"http://127.0.0.1:{http_port}/{name}.html"
        if not chrome_installed():
            return
        cls.chrome = Chrome("general", "--disable-gpu", "--window-size=1500,1200")
        cls.dev = cls.chrome.dev
        cls.dev.call("Page.enable")
        cls.dev.call("Runtime.enable")

    @classmethod
    def tearDownClass(cls):
        if cls.chrome:
            cls.chrome.close()
        if cls.server:
            cls.server.shutdown()
            cls.server.server_close()
        shutil.rmtree(cls.stage, ignore_errors=True)

    def opened(self, name: str, width: int, read: str) -> dict:
        """One of the pages opened in a window `width` wide, as `read` reads it."""
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        address = self.pages[name]
        self.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 1200, "deviceScaleFactor": 1, "mobile": width <= 480})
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
            return "the same as the 7 days before" if part["week"] else ""
        return ("▲" if diff > 0 else "▼") + f"{abs(diff):,} {'more' if diff > 0 else 'fewer'} than the 7 days before"

    def peak_day(self, part: dict) -> tuple[int, str]:
        peak, peak_at = 0, -1
        for at, games in enumerate(part["daily"]):
            if games > 0 and games >= peak:
                peak, peak_at = games, at
        first = datetime.date.fromisoformat(part["from"])
        day = first + datetime.timedelta(days=peak_at)
        unit = "game" if peak == 1 else "games"
        return peak, f"Peak single UTC day: {number(peak)} {unit} on {day:%b} {day.day}, {day.year}"

    def test_home_shows_six_total_rows_vertically_stacked_with_subrows_durations_and_videos(self):
        seen = self.opened("home", 1280, HOME_READ)
        self.assertFalse(seen["hidden"])
        expected = [
            ("games-firaxis-self-play", "Firaxis self-play", self.record["firaxis_self_play"], False, False, "~8 min"),
            ("games-self-play", "CIVVIS self-play games", self.record["self_play"], True, False, "2–10 s"),
            ("games-firaxis", "Firaxis Single Player Benchmarking", self.record["firaxis"], True, False, "5–31 min"),
            ("games-hotseat-testing", "Firaxis Hotseat Testing", self.record["hotseat_testing"], False, False, "3–8 hrs"),
            ("games-dev-playtesting", "Dev Playtesting", self.record["dev_playtesting"], False, False, "1–10 hrs"),
            ("games-centaur-games", "Centaur Games", self.record["centaur_games"], False, True, "1–5 hrs"),
        ]
        self.assertEqual(len(seen["tiles"]), 10)
        # Firaxis self-play's row is its middle game over the middle nine in ten.
        self.assertEqual([tile["timeUnder"] for tile in seen["tiles"][:6]], ["4–12 min"] + ["per game"] * 5)
        self.assertEqual([tile["timeTitle"] for tile in seen["tiles"][:4]], [
            "Half of the games take under 7.9 min, and nine in ten take 4.2 min to 12.2 min: 12 games timed, Nov 24–Dec 22",
            "Half of the games take under 3 s, and eight in ten take 2.2 s to 9.6 s: 11,105 games timed, Dec 22",
            "Half of the games take under 14.2 min, and eight in ten take 5 min to 31.2 min: 102 games timed, Dec 10–Dec 16",
            "Half of the games take under 3.5 hours, and eight in ten take 2.6 hours to 8.3 hours: 12 games timed, Dec 17–Dec 22"])
        for tile, (tid, label, part, has_max, is_sub, dur) in zip(seen["tiles"][:6], expected):
            self.assertEqual((tile["id"], tile["hidden"], tile["sub"], tile["label"], tile["total"], tile["time"]),
                             (tid, False, is_sub, label, number(part["total"]), dur))
            expected_count = f'{number(part["tournaments"])} tournaments' if tid == "games-self-play" else None
            self.assertEqual(tile["tournaments"], expected_count)
            self.assertEqual(tile["videos"], number(part["videos"]))
            self.assertEqual(tile["videosLbl"], "video" if part["videos"] == 1 else "videos")
            self.assertEqual(tile["videosEmpty"], part["videos"] == 0)
            self.assertTrue(tile["desc"])
            self.assertEqual((tile["line"], tile["dot"]), (1, 1))
            # Every line runs over the same eight weeks, and stands on its
            # foot until the kind's first game.
            self.assertEqual((len(tile["trend"]), tile["trend"][0][0], tile["trend"][-1][0]), (56, 5, 99))
            before = 56 - len(part["daily"])
            foot = max(y for _, y in tile["trend"])
            self.assertTrue(all(y == foot for _, y in tile["trend"][:max(0, before)]), tid)
            if before > 0:
                self.assertLess(tile["trend"][before][1], foot, tid)
            if has_max:
                peak, peak_title = self.peak_day(part)
                self.assertEqual(tile["max"], f"24 hr peak: {number(peak)}")
                self.assertFalse(tile["maxHidden"])
                self.assertEqual(tile["maxTitle"], peak_title)
            else:
                self.assertIsNone(tile["max"])
                self.assertIsNone(tile["maxHidden"])
        # Final parent row + three subindented Thought exercises / Minigames rows,
        # defaulting cleanly to zero before any browser-local games are played.
        thought_expected = [
            ("games-thought-exercises", False, "Thought exercises / Minigames", "0", None, "games played", "This browser"),
            ("games-edge-of-tomorrow", True, "CIVVIS: Edge of Tomorrow", "0", None, "games played", "Play →"),
            ("games-doctor-strange", True, "Doctor Strange's CIVVIS", "0", "sets", "0 subsimulations", "Play →"),
            ("games-moneyball", True, "CIVVIS: Moneyball", "0", None, "games played", "Play →"),
        ]
        for tile, (tid, is_sub, label, total, unit, subtext, cta) in zip(seen["tiles"][6:], thought_expected):
            self.assertEqual((tile["id"], tile["hidden"], tile["sub"], tile["label"], tile["total"], tile["unit"], tile["max"], tile["cta"]),
                             (tid, False, is_sub, label, total, unit, subtext, cta))
            self.assertTrue(tile["desc"])
        # Main rows share one left edge; subrows are visibly indented and smaller.
        main_lefts = {tile["box"][0] for tile in seen["tiles"] if not tile["sub"]}
        sub_lefts = {tile["box"][0] for tile in seen["tiles"] if tile["sub"]}
        self.assertEqual(len(main_lefts), 1)
        self.assertEqual(len(sub_lefts), 1)
        self.assertGreater(next(iter(sub_lefts)), next(iter(main_lefts)) + 15)
        self.assertEqual(seen["tiles"][0]["labelSize"], seen["tiles"][1]["labelSize"])
        self.assertLess(seen["tiles"][5]["labelSize"], seen["tiles"][4]["labelSize"])
        self.assertLess(seen["tiles"][7]["labelSize"], seen["tiles"][6]["labelSize"])
        # Vertically stacked with all right-hand columns aligned.
        tops = [tile["box"][1] for tile in seen["tiles"]]
        self.assertEqual(tops, sorted(tops))
        self.assertEqual(len(set(tops)), 10)
        self.assertEqual(len({tile["statsRight"] for tile in seen["tiles"]}), 1)
        self.assertEqual(len({tile["sparkLeft"] for tile in seen["tiles"][:6]}), 1)
        self.assertEqual(len({tile["timeRight"] for tile in seen["tiles"][:6]}), 1)
        self.assertEqual(len({tile["videosRight"] for tile in seen["tiles"][:6]}), 1)
        self.assertEqual({tile["ctaRight"] for tile in seen["tiles"][6:]}, {seen["tiles"][0]["videosRight"]})
        # YouTube video count is the farthest-right column.
        self.assertGreater(seen["tiles"][0]["videosRight"], seen["tiles"][0]["timeRight"])
        self.assertEqual(seen["page"][0], seen["page"][1])
        self.assertEqual(self.dev.console, [])

    def test_home_s_totals_end_on_one_line_however_long(self):
        self.opened("home", 1280, HOME_READ)
        ends = self.dev.evaluate("""(() => {
          const cells = [...document.querySelectorAll('.games-tile:not(.is-sub) .games-tile-value')].filter((cell) => cell.offsetWidth);
          cells[1].textContent = '1,571,111';
          const range = document.createRange();
          return cells.map((cell) => { range.selectNodeContents(cell); return Math.round(range.getBoundingClientRect().right); });
        })()""")
        self.assertGreaterEqual(len(ends), 5)
        self.assertLessEqual(max(ends) - min(ends), 1, ends)

    def test_home_thought_exercises_track_played_counts_and_doctor_strange_subsimulations(self):
        self.opened("home", 1280, HOME_READ)
        try:
            # Multi-game browser history, including Doctor Strange sets + subsimulations.
            sample = {
                "tomorrow": {"games": 7, "last": "v:1|101|0"},
                "strange": {"sets": 14, "subsims": 168, "lastSet": "v:2|202|1"},
                "moneyball": {"games": 5, "last": "v:3|303|0"},
            }
            self.dev.evaluate(
                f"localStorage.setItem('civvis-thought-exercises-v1', {json.dumps(json.dumps(sample))}), true")
            seen = self.opened("home", 1280, HOME_READ)
            by_id = {tile["id"]: tile for tile in seen["tiles"]}
            self.assertEqual((by_id["games-thought-exercises"]["total"], by_id["games-thought-exercises"]["max"]),
                             ("26", "games · 168 subsims"))
            self.assertEqual((by_id["games-edge-of-tomorrow"]["total"], by_id["games-edge-of-tomorrow"]["max"]),
                             ("7", "games played"))
            self.assertEqual((by_id["games-doctor-strange"]["total"], by_id["games-doctor-strange"]["unit"], by_id["games-doctor-strange"]["max"]),
                             ("14", "sets", "168 subsimulations"))
            self.assertIn("14 sets of simulations, 168 total subsimulations", by_id["games-doctor-strange"]["maxTitle"])
            self.assertEqual((by_id["games-moneyball"]["total"], by_id["games-moneyball"]["max"]),
                             ("5", "games played"))
            # Singular wording and live cross-tab `storage` event update without reloading.
            singular = {
                "tomorrow": {"games": 1},
                "strange": {"sets": 1, "subsims": 1},
                "moneyball": {"games": 1},
            }
            self.dev.evaluate(
                f"localStorage.setItem('civvis-thought-exercises-v1', {json.dumps(json.dumps(singular))}),"
                " window.dispatchEvent(new StorageEvent('storage', { key: 'civvis-thought-exercises-v1' })), true")
            live = {tile["id"]: tile for tile in self.dev.evaluate(HOME_READ)["tiles"]}
            self.assertEqual((live["games-thought-exercises"]["total"], live["games-thought-exercises"]["max"]),
                             ("3", "games · 1 subsim"))
            self.assertEqual((live["games-edge-of-tomorrow"]["total"], live["games-edge-of-tomorrow"]["max"]),
                             ("1", "game played"))
            self.assertEqual((live["games-doctor-strange"]["total"], live["games-doctor-strange"]["unit"], live["games-doctor-strange"]["max"]),
                             ("1", "set", "1 subsimulation"))
            self.assertEqual((live["games-moneyball"]["total"], live["games-moneyball"]["max"]),
                             ("1", "game played"))
            # Single game with zero subsimulations keeps parent singular without subsim suffix.
            one_only = {"tomorrow": {"games": 1}, "strange": {"sets": 0, "subsims": 0}, "moneyball": {"games": 0}}
            self.dev.evaluate(
                f"localStorage.setItem('civvis-thought-exercises-v1', {json.dumps(json.dumps(one_only))}),"
                " window.dispatchEvent(new Event('pageshow')), true")
            one_live = {tile["id"]: tile for tile in self.dev.evaluate(HOME_READ)["tiles"]}
            self.assertEqual((one_live["games-thought-exercises"]["total"], one_live["games-thought-exercises"]["max"]),
                             ("1", "game played"))
            # Corrupt localStorage JSON falls back to zeros cleanly without console errors.
            self.dev.evaluate("localStorage.setItem('civvis-thought-exercises-v1', '{not json'), window.dispatchEvent(new Event('pageshow')), true")
            corrupt = {tile["id"]: tile for tile in self.dev.evaluate(HOME_READ)["tiles"]}
            self.assertEqual(corrupt["games-thought-exercises"]["total"], "0")
            self.assertEqual(corrupt["games-doctor-strange"]["unit"], "sets")
            self.assertEqual(corrupt["games-doctor-strange"]["max"], "0 subsimulations")
            self.assertEqual(self.dev.console, [])
        finally:
            self.dev.evaluate("localStorage.removeItem('civvis-thought-exercises-v1'), true")

    def test_home_compares_the_two_views_in_the_center_column_below_elo(self):
        for width in (1920, 1512, 1280, 640, 639, 390, 320):
            with self.subTest(width=width):
                seen = self.opened("home", width, HOME_READ)
                elo, games = seen["elo"], seen["sectionBox"]
                self.assertGreater(elo["height"], 0)
                for visual in (seen["firaxisVisual"], seen["civvisVisual"]):
                    self.assertTrue(visual["imgLoaded"])
                    self.assertEqual(visual["imgSize"], [900, 630])
                    self.assertGreater(visual["box"]["top"], elo["bottom"])
                    self.assertLess(visual["box"]["bottom"], games["top"])
                left, right = seen["firaxisVisual"]["box"], seen["civvisVisual"]["box"]
                self.assertEqual(left["left"], elo["left"])
                self.assertEqual(right["right"], elo["right"])
                if width >= 640:
                    self.assertEqual(left["top"], right["top"])
                    self.assertEqual(left["height"], right["height"])
                    self.assertLess(left["right"], right["left"])
                else:
                    self.assertLess(left["bottom"], right["top"])
                    self.assertEqual(left["width"], elo["width"])
                    self.assertEqual(right["width"], elo["width"])
                self.assertEqual(seen["page"][0], seen["page"][1])
        self.assertEqual(self.dev.console, [])

    def test_home_one_day_max_handles_undated_ties_and_singular(self):
        edge = self.opened("home-edge", 1280, HOME_READ)
        by_id = {tile["id"]: tile for tile in edge["tiles"]}
        self.assertEqual(by_id["games-self-play"]["total"], "120")
        self.assertEqual(by_id["games-self-play"]["tournaments"], "")  # Older record.
        self.assertTrue(by_id["games-self-play"]["maxHidden"])
        self.assertEqual(by_id["games-self-play"]["max"], "")
        self.assertEqual(by_id["games-firaxis"]["max"], "24 hr peak: 10")
        self.assertFalse(by_id["games-firaxis"]["maxHidden"])
        self.assertEqual(by_id["games-firaxis"]["maxTitle"], "Peak single UTC day: 10 games on Dec 12, 2026")
        single = self.opened("home-single", 1280, HOME_READ)
        self.assertEqual(next(tile for tile in single["tiles"] if tile["id"] == "games-self-play")["tournaments"], "1 tournament")
        firaxis_single = next(tile for tile in single["tiles"] if tile["id"] == "games-firaxis")
        self.assertEqual(firaxis_single["max"], "24 hr peak: 1")
        self.assertEqual(firaxis_single["maxTitle"], "Peak single UTC day: 1 game on Dec 12, 2026")
        self.assertEqual(self.dev.console, [])

    def test_home_on_a_phone_stacks_them_and_does_not_scroll_sideways(self):
        for width in (390, 320):
            seen = self.opened("home", width, HOME_READ)
            tops = [tile["box"][1] for tile in seen["tiles"]]
            self.assertEqual(tops, sorted(tops), width)
            self.assertEqual(len(set(tops)), 10, width)
            self.assertGreater(seen["tiles"][7]["box"][0], seen["tiles"][6]["box"][0], width)
            self.assertEqual(seen["page"][0], seen["page"][1], width)

    def test_home_without_a_record_or_a_kind_hides_what_it_cannot_count(self):
        self.assertTrue(self.opened("home-bare", 1280, HOME_READ)["hidden"])
        half = self.opened("home-half", 1280, HOME_READ)
        self.assertFalse(half["hidden"])
        self.assertEqual([tile["hidden"] for tile in half["tiles"]],
                         [False, True, False, False, False, False, False, False, False, False])

    def test_general_draws_all_six_cards_in_order(self):
        seen = self.opened("general", 1280, PAGE_READ)
        self.assertEqual((seen["empty"], seen["record"]), (True, False))
        self.assertEqual(seen["read"], "Days are UTC. Counted to Dec 12, 04:50 UTC, when this copy of the site was published; the last day is the day so far.")
        self.assertEqual([card["id"] for card in seen["cards"]], [
            "self-play", "firaxis-self-play", "firaxis", "hotseat-testing", "dev-playtesting", "centaur-games",
        ])
        parts = (
            self.record["self_play"], self.record["firaxis_self_play"], self.record["firaxis"],
            self.record["hotseat_testing"], self.record["dev_playtesting"], self.record["centaur_games"],
        )
        for card, part in zip(seen["cards"], parts):
            self.assertFalse(card["hidden"])
            first = datetime.date.fromisoformat(part["from"])
            prefix = f'{number(part["tournaments"])} tournaments ' if card["id"] == "self-play" else ""
            tiles = [
                ["Last 7 days", number(part["week"]), self.moved(part)],
                ["The 7 days before", number(part["prior"]), ""],
                ["All time", number(part["total"]), f"{prefix}since {first:%b} {first.day}, {first.year}"],
            ]
            # It opens on the seven-day total, a line, over every day there
            # is, with the week the newest is to be read against.
            if part["total"] >= 30:
                weeks = [sum(part["daily"][max(0, at - 6):at + 1]) for at in range(len(part["daily"]) - 1)] + [part["week"]]
                at = max(at for at, games in enumerate(weeks) if games == max(weeks))
                to = first + datetime.timedelta(days=at)
                tiles.append(["Busiest 7 days", number(max(weeks)), "these 7 days" if at == len(weeks) - 1 else f"to {to:%b} {to.day}, {to.year}"])
                self.assertEqual((card["lines"], card["bars"]), (1, 0))
            else:
                # A handful of games is a bar a day: summed over seven days
                # one game was a plateau a week wide.
                self.assertEqual((card["lines"], card["bars"]), (0, sum(1 for games in part["daily"] if games)))
            self.assertEqual(card["tiles"], tiles)
            self.assertEqual(card["rows"], len(part["daily"]))
            # The newest day leads the table: the day so far, and the week's own figure.
            self.assertEqual(card["top"], ["Dec 12, 2026 (so far)", number(part["daily"][-1]), number(part["week"])])
            self.assertTrue(card["table"])
            self.assertIsNone(card["tip"])
            self.assertEqual(card["svg"][0], card["svg"][1])
        # An axis that reaches ten thousand is written short, every tick of
        # it; one that does not is written in full.
        self_play_ticks, firaxis_ticks = seen["cards"][0]["ticks"], seen["cards"][2]["ticks"]
        self.assertEqual(firaxis_ticks[0], "0")
        self.assertFalse(any(tick.endswith("K") for tick in firaxis_ticks))
        self.assertEqual(self_play_ticks[0], "0")
        self.assertTrue(self_play_ticks[1].endswith("K"), self_play_ticks)
        self.assertEqual(seen["page"][0], seen["page"][1])
        self.assertEqual(self.dev.console, [])

    def test_a_kind_with_no_game_lately_says_when_its_last_one_was(self):
        """A second 0 beside the first told a reader nothing; and a fall is
        written with a minus sign, not a hyphen."""
        def after(week: int, prior: int, games: list[int]) -> list:
            part = {"week": week, "prior": prior, "total": sum(games), "undated": 0, "from": "2026-11-20", "daily": games}
            page = (BETA / "general.html").read_text(encoding="utf-8")
            page = general_page.fill(page, {**self.record, "centaur_games": part})
            # A name of its own each time: the browser keeps a page it has read.
            name = f"general-{week}-{prior}"
            (self.stage / f"{name}.html").write_text(page, encoding="utf-8")
            self.pages[name] = self.pages["general"].replace("general.html", f"{name}.html")
            return self.opened(name, 390, PAGE_READ)["cards"][5]["tiles"][:3]

        self.assertEqual(after(0, 0, [1, 0, 1] + [0] * 20), [["Last 7 days", "0", ""], ["Last game", "Nov 22", "20 days ago"], ["All time", "2", "since Nov 20, 2026"]])
        fell = after(1, 8, [8] + [0] * 8 + [1])
        self.assertEqual(fell[:2], [["Last 7 days", "1", "▼7 fewer than the 7 days before"], ["The 7 days before", "8", ""]])
        self.assertEqual(self.dev.evaluate("""document.querySelectorAll(".gen-card")[5].querySelector(".gen-tile-more").dataset.pct"""), "(−88%)")

    def test_a_note_is_short_and_names_no_file(self):
        page = (BETA / "general.html").read_text(encoding="utf-8")
        notes = [" ".join(re.sub(r"<[^>]+>", "", note).split()) for note in re.findall(r'<p class="gen-note">(.*?)</p>', page, re.S)]
        self.assertEqual(len(notes), 6)
        for note in notes:
            self.assertLessEqual(len(note.split()), 22, note)
            self.assertNotIn(".jsonl", note)

    def test_the_switches_scope_all_charts_and_a_table_opens(self):
        self.opened("general", 1280, PAGE_READ)
        self.dev.evaluate("""(() => {
          document.querySelector('[data-view="day"]').click();
          document.querySelector('[data-range="30"]').click();
          document.querySelector("#self-play .gen-table-toggle").click();
          return true; })()""")
        seen = self.dev.evaluate(PAGE_READ)
        pressed = self.dev.evaluate("""[...document.querySelectorAll(".gen-seg button, .gen-table-toggle")].filter((b) => b.getAttribute("aria-pressed") === "true").map((b) => b.textContent)""")
        self.assertEqual(pressed, ["Each day", "30 days", "Table"])
        parts = (
            self.record["self_play"], self.record["firaxis_self_play"], self.record["firaxis"],
            self.record["hotseat_testing"], self.record["dev_playtesting"], self.record["centaur_games"],
        )
        for card, part in zip(seen["cards"], parts):
            shown = min(30, len(part["daily"]))
            self.assertEqual((card["lines"], card["bars"]), (0, sum(1 for games in part["daily"][-shown:] if games)))
            self.assertEqual(card["rows"], shown)
        self.assertEqual([card["table"] for card in seen["cards"]], [False, True, True, True, True, True])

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

    def test_cumulative_view_avg_legend_and_synced_crosshairs(self):
        self.opened("general", 1280, PAGE_READ)
        # Inspecting one card syncs crosshairs on the other cards at the same date.
        synced = self.dev.evaluate("""(() => {
          const firaxis = document.getElementById("firaxis").querySelector(".gen-plot");
          firaxis.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
          const spCross = document.querySelector("#self-play .gen-cross").getAttribute("visibility");
          const fCross = document.querySelector("#firaxis .gen-cross").getAttribute("visibility");
          const spTipHidden = document.querySelector("#self-play .gen-tip").hidden;
          firaxis.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
          const cleared = document.querySelector("#self-play .gen-cross").getAttribute("visibility");
          return { spCross, fCross, spTipHidden, cleared }; })()""")
        self.assertEqual(synced, {"spCross": "visible", "fCross": "visible", "spTipHidden": True, "cleared": "hidden"})
        # Switching to Each day reveals the 7-day average legend on non-few cards;
        # Cumulative switches all six cards to lines and hides the legend.
        modes = self.dev.evaluate("""(() => {
          // A card of few games says what a bar is, only while it draws bars.
          const barsSaid = (view) => { document.querySelector(`[data-view="${view}"]`).click();
            return [...document.querySelectorAll(".gen-card")].filter((card) => card.querySelector(".gen-note").innerText.includes("A bar is one day")).map((card) => [card.id, card.querySelectorAll(".gen-bar").length > 0]); };
          const bars = { week: barsSaid("week"), total: barsSaid("total") };
          document.querySelector('[data-view="day"]').click();
          const dayKeyVisible = !document.querySelector("#firaxis .gen-avg-key").hidden;
          const fewKeyHidden = document.querySelector("#centaur-games .gen-avg-key").hidden;
          document.querySelector('[data-view="total"]').click();
          const totalLines = document.querySelectorAll(".gen-card .gen-line").length;
          const totalKeyHidden = document.querySelector("#firaxis .gen-avg-key").hidden;
          const plot = document.getElementById("firaxis").querySelector(".gen-plot");
          plot.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
          const tip = [...document.querySelectorAll("#firaxis .gen-tip p")].map((p) => p.textContent);
          return { bars, dayKeyVisible, fewKeyHidden, totalLines, totalKeyHidden, tip }; })()""")
        self.assertEqual(modes["bars"]["total"], [])
        self.assertIn(["centaur-games", True], modes["bars"]["week"])
        self.assertTrue(all(drawn for _, drawn in modes["bars"]["week"]), modes["bars"])
        self.assertTrue(modes["dayKeyVisible"])
        self.assertTrue(modes["fewKeyHidden"])
        self.assertEqual(modes["totalLines"], 6)
        self.assertTrue(modes["totalKeyHidden"])
        self.assertEqual(modes["tip"][1], f"{self.record['firaxis']['total']:,} cumulative to now")

    def test_a_date_stands_at_one_place_under_every_chart(self):
        # Each chart ran from its own first game: a day in one stood over
        # another day in the next, and none could be read against another.
        where = """(() => Object.fromEntries([...document.querySelectorAll(".gen-card")].map((card) => {
            const box = card.querySelector("svg").getBoundingClientRect();
            return [card.id, {
              names: [...card.querySelectorAll("svg .gen-tick")].filter((n) => /^[A-Z]/.test(n.textContent)).map((n) => [n.textContent, Math.round(n.getBoundingClientRect().left - box.left)]),
              bars: [...card.querySelectorAll("svg .gen-bar")].map((n) => { const r = n.getBoundingClientRect(); return [+(r.left - box.left).toFixed(2), +(r.right - box.left).toFixed(2)]; }),
              days: [...card.querySelectorAll("svg .gen-bar")].map((n) => Number(n.dataset.at)),
              tall: box.height,
            }];
          })))()"""
        for width in (1280, 390):
            self.opened("general", width, PAGE_READ)
            for span in ("all", "30"):
                self.dev.evaluate(f"""document.querySelector('[data-range="{span}"]').click()""")
                drawn = self.dev.evaluate(where)
                names = [card["names"] for card in drawn.values()]
                self.assertTrue(names[0])
                self.assertTrue(all(one == names[0] for one in names), (width, span, names))
                # A day of the one is the day of the other: the centaur game
                # is one of dev's, on the same day.
                self.assertEqual(len(drawn["centaur-games"]["bars"]), 1)
                self.assertIn(drawn["centaur-games"]["bars"][0], drawn["dev-playtesting"]["bars"])
                # Two days are two bars, however narrow, and a kind with few
                # games is on a short chart.
                for card in drawn.values():
                    for one, other in zip(card["bars"], card["bars"][1:]):
                        self.assertLess(one[1], other[0], (width, span))
                self.assertLess(drawn["centaur-games"]["tall"], drawn["firaxis"]["tall"])

    def test_a_kind_that_starts_late_is_read_from_its_first_day(self):
        self.opened("general", 1280, PAGE_READ)
        part = self.record["dev_playtesting"]
        said = self.dev.evaluate("""(() => {
          const card = document.getElementById("dev-playtesting"), plot = card.querySelector(".gen-plot");
          const tip = () => [...card.querySelectorAll(".gen-tip p")].map((p) => p.textContent);
          const press = (key) => { plot.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true })); return tip(); };
          const home = press("Home"), before = press("ArrowLeft");
          const frame = plot.querySelector("svg").getBoundingClientRect();
          plot.dispatchEvent(new PointerEvent("pointermove", { clientX: frame.left + 60, clientY: frame.top + 40, bubbles: true }));
          return { home, before, far: tip(), end: press("End") }; })()""")
        first = datetime.date.fromisoformat(part["from"])
        opening = [f"{first:%b} {first.day}, {first.year}", f"{part['daily'][0]} that day", f"{part['daily'][0]} in the 7 days to it"]
        self.assertEqual((said["home"], said["before"], said["far"]), (opening, opening, opening))
        self.assertEqual(said["end"], ["Dec 12, 2026", f"{part['daily'][-1]} so far that day", f"{part['week']} in the 7 days to now"])

    def test_general_on_a_phone_fits_its_charts_to_the_page(self):
        seen = self.opened("general", 390, PAGE_READ)
        self.assertEqual(seen["page"][0], seen["page"][1])
        for card in seen["cards"]:
            self.assertEqual(card["svg"][0], card["svg"][1])
            self.assertLessEqual(card["svg"][0], 390)
        general_src = (BETA / "general.html").read_text(encoding="utf-8")
        for control in ('data-view="week"', 'data-view="day"', 'data-view="total"', 'data-range="30"', 'data-range="90"', 'data-range="all"'):
            self.assertRegex(general_src, rf'{re.escape(control)}[^>]+title="[^"]+"')
        self.assertGreaterEqual(general_src.count('href="../elo-rankings/">ELO Rankings</a>'), 4)

    def test_a_page_without_a_record_says_so_and_draws_nothing(self):
        seen = self.opened("general-bare", 1280, PAGE_READ)
        self.assertEqual((seen["empty"], seen["record"]), (False, True))
        self.assertTrue(all(card["hidden"] for card in seen["cards"]))

    def test_header_buttons_stay_on_single_clean_rows(self):
        probe = """(() => {
          const navTops = new Set([...document.querySelectorAll(".site-nav > a, .site-nav > .site-folder")].map((n) => Math.round(n.getBoundingClientRect().top)));
          const utilItems = [...document.querySelectorAll(".utility-nav > *")];
          const utilTops = new Set(utilItems.map((n) => Math.round(n.getBoundingClientRect().top)));
          const brand = document.querySelector(".site-brand").getBoundingClientRect();
          const util = document.querySelector(".utility-nav").getBoundingClientRect();
          const root = document.documentElement;
          return {
            navRows: navTops.size,
            utilRows: utilTops.size,
            besideBrand: util.left >= brand.right - 1 && util.top >= brand.top && util.bottom <= brand.bottom,
            flushLeft: Math.abs(util.left - brand.left) <= 2,
            page: [root.scrollWidth, root.clientWidth],
          }; })()"""
        for width in (1280, 1120, 1024):
            seen = self.opened("home", width, probe)
            self.assertEqual((seen["navRows"], seen["utilRows"]), (1, 1), (width, seen))
            self.assertTrue(seen["besideBrand"], (width, seen))
            self.assertEqual(seen["page"][0], seen["page"][1], width)
        # At 960px, top nav is still 1 row and utility buttons sit cleanly flush-left on 1 row.
        seen_960 = self.opened("home", 960, probe)
        self.assertEqual((seen_960["navRows"], seen_960["utilRows"]), (1, 1), seen_960)
        self.assertTrue(seen_960["flushLeft"], seen_960)
        self.assertEqual(seen_960["page"][0], seen_960["page"][1])

    def test_daily_table_headers_have_tooltips(self):
        for col in ("Day (UTC)", "Games that day", "Games in the 7 days to it"):
            matches = re.findall(rf'<th scope="col" title="[^"]+">{re.escape(col)}</th>', PAGE)
            self.assertEqual(len(matches), 6, col)

    def test_chart_pages_have_consistent_mobile_pill_ctas_and_tooltips(self):
        for filename, selector, link_pat in (
            ("civs.html", ".civ-play-link", r'<a class="civ-play-link" href="../../steam-mod-civvis-ai-fix/" title="[^"]+">'),
            ("interpretability.html", ".int-cta", r'<a class="int-cta" href="../../steam-mod-civvis-ai-fix/" title="[^"]+">'),
            ("performance.html", ".speed-aim a:not(.is-quiet)", r'<a href="../../steam-mod-civvis-ai-fix/" title="[^"]+">Play the AI in Civ VI'),
            ("general.html", ".gen-play-cta", r'<a class="gen-play-cta" href="../../steam-mod-civvis-ai-fix/" title="[^"]+">'),
            ("chronology.html", ".chr-cta a", r'<p class="chr-cta"><a href="../../steam-mod-civvis-ai-fix/" title="[^"]+">'),
        ):
            src = (BETA / filename).read_text(encoding="utf-8")
            with self.subTest(page=filename):
                self.assertIn(f"{selector} {{ padding: 4px 10px; border: 1px solid var(--border); border-radius: 999px;", src)
                self.assertRegex(src, link_pat)


if __name__ == "__main__":
    unittest.main()
