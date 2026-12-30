#!/usr/bin/env python3
"""The Tournaments page: its record is counted off the ledger, and it fits its slot.

The last class here opens the page in a browser, filled with a record, and
reads the row of game squares as it is drawn: the labels at its two ends and
where they stand. Set `CIVVIS_TEST_CHROME` to run it with a particular
browser binary.
"""

from __future__ import annotations

import contextlib
import copy
import io
import json
import math
import pathlib
import re
import shutil
import subprocess
import tempfile
import time
import unittest

import elo_page
import home_rankings
import page_slot
import research_page
import tournaments_page
from headless import Chrome, chrome_installed

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
PAGE = elo_page.with_scoreboard((BETA / "tournaments.html").read_text(encoding="utf-8"))
LANDING = (BETA / "landing.html").read_text(encoding="utf-8")
VIEWER = (ROOT / "web" / "index.html").read_text(encoding="utf-8")
PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")

ON = {"players": 6, "map": "Continents.lua"}
MATCH = {"players": 6, "map": "Continents.lua"}


def rated(elo: float, margin: float, games: int, wins: int, **more) -> dict:
    return {"elo": elo, "margin": margin, "games": games, "wins": wins, **more}


def elo_record() -> dict:
    """ELO Rankings' record (`beta/elo_page.py`): two agents, two Firaxis
    levels and one person, in each reading, and the `scoreboard` this page's
    ELO Leaderboard draws (Home's table, since 2026-12-13), built from a
    reading of the verification games in two of its four kinds of game."""
    def reading(holy, jack, deity, king, dev):
        return {
            "strategies": {"rows": [
                {"kind": "agent", "id": "holy", "name": "LeapOfFaith", "tilt": "Religion", **rated(holy, 30, 400, 250)},
                {"kind": "agent", "id": "jack", "name": "JackOfAllTrades", "tilt": "Balanced", **rated(jack, 29, 400, 200)},
                {"kind": "rung", "name": "Deity", "elo": 1955},
            ], "tables": 900, "players": 4, "turns": 250, "runs": 3, "latest_run": "2026-11-27"},
            "firaxis": {"days": 7, "games": 40, "to": "2026-11-27T10:00:00Z", "levels": [
                {"level": 8, "name": "Deity", "now": rated(deity, 90, 30, 9)},
                {"level": 5, "name": "King", "now": rated(king, 150, 10, 7)},
                {"level": 4, "name": "Prince", "now": None},
            ]},
            "people": [{"name": "dev", **rated(dev, 180, 3, 2)}],
        }
    on = reading(holy=1547, jack=1155, deity=1042, king=595, dev=1210)
    on["off"] = reading(holy=1543, jack=1191, deity=1452, king=799, dev=1100)
    # Two of the named setups' fits (`strategy_elo --setup`): the agents
    # alone, no Firaxis level or person read beside them.
    def agents_only(holy, jack):
        rows = [{"kind": "agent", "id": "holy", "name": "LeapOfFaith", "tilt": "Religion", **rated(holy, 40, 100, 40)}]
        if jack is not None:
            rows.append({"kind": "agent", "id": "jack", "name": "JackOfAllTrades", "tilt": "Balanced", **rated(jack, 40, 100, 50)})
        return {"strategies": {"rows": rows, "tables": 120, "players": 6, "turns": 250, "runs": 1}, "firaxis": None, "people": []}
    on["setups"] = {"continents6_science": agents_only(1300, 1400), "pangaea2": agents_only(1200, None)}
    prince = {"level": 4, "name": "Prince", **rated(1000.0, 0, 10, 10, bound=""), "baseline": True}
    def verified(holy, moonshot, deity):
        return {"days": 30, "games": 120, "rated": 120, "rivals": 5, "to": "2026-11-27T10:00:00Z", "baseline": 4,
                "levels": [{"level": 8, "name": "Deity", **rated(deity, 170, 90, 12, bound="")}, prince],
                "agents": [{"id": "holy", "name": "LeapOfFaith", "tilt": "Religion", **rated(holy, 175, 70, 20, bound=""), "levels": [[8, 60, 10], [4, 10, 10]]},
                           {"id": "moonshot", "name": "MoonshotFactory", "tilt": "Science", **rated(moonshot, 240, 50, 11, bound=""), "levels": [[8, 50, 11]]}]}
    none = {"days": 30, "games": 0, "rated": 0, "rivals": 5, "to": None, "baseline": 4, "levels": [], "agents": []}
    on["verified"] = {"continents6": verified(1570, 1590, 1470), "continents6_no_diplo": verified(1710, 1540, 1720),
                      "continents6_no_diplo_religion": none, "pangaea2_domination": dict(none, rivals=1)}
    roster = {"jack": {"name": "JackOfAllTrades", "tilt": "Balanced"}, "moonshot": {"name": "MoonshotFactory", "tilt": "Science"},
              "holy": {"name": "LeapOfFaith", "tilt": "Religion"}}
    on["scoreboard"] = elo_page.scoreboard(on["verified"], roster, on["setups"])
    return on


def run(tag: str, outcome: str, civ: str | None, minute: int, **more) -> dict:
    """One line of the results file, as `civ6_ladder.result_row` writes it."""
    return {
        "tag": tag,
        "game": re.sub(r"-cont\d+$", "", tag),
        "utc": f"2026-11-21T10:{minute:02d}:00Z",
        "civ": civ,
        "difficulty": "DIFFICULTY_DEITY",
        "outcome": outcome,
        "victory": None,
        "turns": 100 + minute,
        **ON,
        **more,
    }


class TournamentsPage(unittest.TestCase):
    def record(self, *more: dict) -> dict:
        """Four definitions: one played out, one being played, one waiting
        behind a tag prefix of its own, and one whose time came and went."""
        specs = [
            {"name": "First idea", "idea": "Does the opening matter?", "conditions": "Lv 8 6P Continents Online",
             "start": "civvis-20261121T100000Z", "end": "civvis-20261121T102000Z", "series_size": 2,
             "match": {**MATCH, "difficulty": "DIFFICULTY_DEITY"}, "note": "Kept."},
            {"name": "Second idea", "conditions": "Lv 8 6P Continents Online",
             "start": "civvis-20261121T102000Z", "series_size": 5,
             "match": {**MATCH, "difficulty": "DIFFICULTY_DEITY"}},
            {"name": "Never played", "conditions": "c", "start": "civvis-20261121T090000Z",
             "end": "civvis-20261121T093000Z", "series_size": 3, "match": {"players": 8}},
            {"name": "Level ladder", "idea": "Two agents at one table, level by level.",
             "conditions": "Lv 4-8 6P Continents Online, 2 CIVVIS + 4 AI",
             "start": "civvis-t6-", "end": "civvis-t7-", "series_size": 50, "match": MATCH},
        ]
        rows = [
            run("civvis-20261121T100000Z", "win", "CIVILIZATION_ROME", 5, victory="VICTORY_DIPLOMATIC"),
            run("civvis-20261121T101000Z", "rival_victory", "CIVILIZATION_GRAN_COLOMBIA", 15, victory="VICTORY_TECHNOLOGY"),
            run("civvis-20261121T102000Z", "defeat", "CIVILIZATION_MALI", 25),
            run("civvis-20261121T103000Z", "unfinished", None, 31),                      # never reached a board
            run("civvis-20261121T103500Z", "rival_victory", "CIVILIZATION_GAUL", 40),
            run("civvis-20261121T103500Z-cont1", "win", "CIVILIZATION_GAUL", 45, victory="VICTORY_RELIGIOUS"),
            run("civvis-20261121T105000Z", "abandoned", "CIVILIZATION_KOREA", 55),
            # Runs from the ledger's older tag families sort after every
            # prefix a scheduled table owns and were played months before.
            run("settler-20260730T101433Z", "win", None, 0, utc="2026-07-30T10:20:00Z", players=None, map=None),
            run("civvis-tinywar-20260731T231249Z", "unfinished", None, 0, utc="2026-07-31T23:30:00Z", players=None, map=None),
        ]
        return tournaments_page.record(rows + list(more), specs, ["Rome", "Gran Colombia", "Mali", "Gaul", "Korea"],
                                       self.videos, self.descriptions, self.listed)

    #: The definitions file's `videos`, `descriptions` and `hyperparameters`, as `record` is handed them.
    videos: dict | None = None
    descriptions: dict | None = None
    listed: dict | None = None

    def test_the_record_is_what_runs_what_waits_and_what_has_finished(self):
        record = self.record()
        self.assertEqual([(t["id"], t["name"]) for t in record["finished"]], [(1, "First idea")])
        self.assertEqual([(t["id"], t["name"]) for t in record["running"]], [(2, "Second idea")])
        # A definition with no finished game waits, numbered on from the
        # last tournament begun. One whose `end` the games have passed never
        # ran and is not listed.
        self.assertEqual(record["scheduled"], [{
            "id": 3, "description": "", "name": "Level ladder", "idea": "Two agents at one table, level by level.",
            "hyperparameters": [], "conditions": "Lv 4-8 6P Continents Online, 2 CIVVIS + 4 AI", "note": "", "size": 50,
        }])
        first, second = record["finished"][0], record["running"][0]
        self.assertEqual((first["games"], first["size"], first["wins"], first["losses"]), (2, 2, 1, 1))
        self.assertEqual((first["start"], first["end"]), ("2026-11-21 10:00", "2026-11-21 10:15"))
        self.assertEqual((first["idea"], first["note"]), ("Does the opening matter?", "Kept."))
        self.assertEqual((second["games"], second["size"], second["wins"], second["losses"]), (3, 5, 1, 2))
        self.assertIsNone(second["end"])
        self.assertEqual(second["idea"], "")
        # The queue moving on is what retires a definition that never ran: a
        # table tagged past the ladder's `end`, played after the games ahead
        # of it. The old runs that merely sort past it retire nothing (above).
        later = run("civvis-t7-20261121T120000Z", "unfinished", None, 0, utc="2026-11-21T12:10:00Z")
        self.assertEqual(self.record(later)["scheduled"], [])
        # The totals count every game of every tournament begun, through
        # the last of them. No definition here is the benchmark.
        self.assertEqual(record["totals"], {"tournaments": 2, "games": 5, "wins": 2, "losses": 3, "through": "2026-11-21 10:55"})
        self.assertEqual(record["through"], "2026-11-21 10:55")
        self.assertIsNone(record["benchmark"])

    def test_dates_are_plain_and_a_series_carries_its_wall_time_and_run_time(self):
        # Operator 2026-11-21: "for all start and end dates, lets use
        # YYYY-MM-DD 24 hr time with no z. add a wall time and run time
        # duration cols."
        record = self.record()
        first, second = record["finished"][0], record["running"][0]
        dated = re.compile(r"\d{4}-\d{2}-\d{2} \d{2}:\d{2}")
        for stamp in (first["start"], first["end"], second["start"], record["through"]):
            self.assertTrue(dated.fullmatch(stamp), stamp)
        self.assertEqual(second["start"], "2026-11-21 10:20")
        # The home page's count is not touched: it still writes its `Z`, for
        # the live mirror's Mode line and a lane pinned to the older page.
        series = tournaments_page.ranks.tournament_series(
            [run("civvis-20261121T100000Z", "win", "CIVILIZATION_ROME", 5)],
            [{"name": "n", "start": "civvis-20261121T100000Z", "series_size": 1, "match": MATCH}])
        self.assertEqual((series[0]["start"], series[0]["end"]), ("2026-11-21 10:00Z", "2026-11-21 10:05Z"))
        # The first idea's two games ran 10:00 to 10:05 and 10:10 to 10:15:
        # a quarter of an hour on the clock, ten minutes of it in play.
        self.assertEqual((first["wall"], first["run"]), ("15m", "10m"))
        # The running one's three: 10:20 to 10:25, 10:35 to the 10:45 result
        # of the resumed run that counted, and 10:50 to 10:55. Both run to
        # its last finished game.
        self.assertEqual((second["wall"], second["run"]), ("35m", "20m"))
        # Hours and minutes from an hour up, to the nearest minute.
        self.assertEqual([tournaments_page.lasted(seconds) for seconds in (0, 59 * 60 + 29, 59 * 60 + 30, 79380, 100 * 3600)],
                         ["0m", "59m", "1h 00m", "22h 03m", "100h 00m"])
        # A night the machine was off is wall time and not run time.
        night = [("civvis-20261120T230000Z", {"utc": "2026-11-20T23:12:00Z"}),
                 ("civvis-20261121T090000Z", {"utc": "2026-11-21T09:15:00Z"})]
        self.assertEqual(tournaments_page.durations(night), ("10h 15m", "27m"))
        # A game with no time in its tag, or no result time, is not measured,
        # and a series with none that can be has neither figure.
        self.assertEqual(tournaments_page.durations(night + [("civvis-t6-", {"utc": "2026-11-21T09:30:00Z"}),
                                                             ("civvis-20261121T093000Z", {"utc": None})]),
                         ("10h 15m", "27m"))
        self.assertEqual(tournaments_page.durations([("settler-old", {"utc": "2026-07-30T10:20:00Z"})]), ("", ""))
        # A start that is not a date is shown as it is, and no end stays none.
        self.assertEqual(tournaments_page.plain("settler-old"), "settler-old")
        self.assertIsNone(tournaments_page.plain(None))
        # A game with explicit clocked seconds (e.g. a reloaded -cont run) uses
        # its clocked play time instead of full wall span across the reload gap.
        reloaded = [("civvis-20261120T230000Z", {"utc": "2026-11-21T09:00:00Z", "seconds": 900})]
        self.assertEqual(tournaments_page.durations(reloaded), ("10h 00m", "15m"))
        # An unclocked -cont run spanning > 4h across crash/reload downtime counts
        # in wall time only, not play time: alone, how long it was played is not
        # known, and beside a timed game it adds nothing.
        unclocked_cont = [("civvis-20261120T230000Z", {"tag": "civvis-20261120T230000Z-cont1", "utc": "2026-11-21T09:00:00Z"})]
        self.assertEqual(tournaments_page.durations(unclocked_cont), ("10h 00m", ""))
        self.assertEqual(tournaments_page.durations(unclocked_cont + reloaded), ("10h 00m", "15m"))
        # Indefinite (series_size=None) series trim results to the latest 100
        # and emit results_offset so the UI preserves accurate game numbering.
        many = [
            run(f"civvis-t99-20261120T{i // 60:02d}{i % 60:02d}00Z", "win" if i % 2 == 0 else "defeat",
                "CIVILIZATION_ROME", i % 60,
                victory="VICTORY_SCIENCE" if i % 2 == 0 else None,
                utc=f"2026-11-20T{1 + i // 60:02d}:{i % 60:02d}:00Z")
            for i in range(115)
        ]
        indef = tournaments_page.record(
            many,
            [{"name": "Ongoing", "conditions": "Lv 8 6P Continents Online",
              "start": "civvis-t99-", "indefinite": True, "match": MATCH}],
            ["Rome"],
        )["running"][0]
        self.assertEqual(indef["games"], 115)
        self.assertEqual(len(indef["results"]), 100)
        self.assertEqual(indef["results_offset"], 15)

    def test_a_series_carries_its_games_in_the_order_played(self):
        first, second = self.record()["finished"][0], self.record()["running"][0]
        self.assertEqual(first["results"], [
            {"civ": "Rome", "won": True, "how": "Diplomatic victory", "turns": 105, "level": 8},
            {"civ": "Gran Colombia", "won": False, "how": "Rival Science victory", "turns": 115, "level": 8},
        ])
        # A game reloaded from its autosave is one game, by its best run.
        self.assertEqual([(g["civ"], g["how"]) for g in second["results"]],
                         [("Mali", "Eliminated"), ("Gaul", "Religious victory"), ("Korea", "Conceded")])
        # Wins by victory and losses by how they were lost, most first.
        self.assertEqual(first["victories"], [["Diplomatic", 1]])
        self.assertEqual(first["endings"], [["Rival Science victory", 1]])
        self.assertEqual(second["victories"], [["Religious", 1]])
        self.assertEqual(second["endings"], [["Conceded", 1], ["Eliminated", 1]])
        # One level throughout: no record per level.
        self.assertEqual(first["levels"], [])

    def test_a_table_of_two_agents_and_mixed_levels_reads_plainly(self):
        # Tournament 6 (operator 2026-11-21): hotseat tables with two CIVVIS
        # agents, ten games at each level from 4 to 8. The run records both
        # civs joined by `+`, and each game its own difficulty.
        spec = {"name": "Level ladder", "conditions": "c", "start": "civvis-t6-", "end": "civvis-t7-",
                "series_size": 50, "match": MATCH}
        rows = [
            run("civvis-t6-20261121T100000Z", "win", "CIVILIZATION_PHOENICIA+CIVILIZATION_AUSTRALIA", 5,
                difficulty="DIFFICULTY_PRINCE", victory="VICTORY_TECHNOLOGY"),
            run("civvis-t6-20261121T101000Z", "rival_victory", "CIVILIZATION_ROME+CIVILIZATION_MALI", 15,
                difficulty="DIFFICULTY_PRINCE", victory="VICTORY_CULTURE"),
            run("civvis-t6-20261121T102000Z", "win", "CIVILIZATION_ROME+CIVILIZATION_GAUL", 25,
                difficulty="DIFFICULTY_KING", victory="VICTORY_TECHNOLOGY"),
            run("civvis-20261121T103000Z", "win", "CIVILIZATION_ROME", 35),   # not this table's tag
        ]
        record = tournaments_page.record(rows, [spec], ["Phoenicia", "Australia", "Rome", "Mali", "Gaul"])
        (ladder,) = record["running"]
        self.assertEqual(ladder["games"], 3)
        self.assertEqual(ladder["results"][0]["civ"], "Phoenicia & Australia")
        self.assertEqual([g["level"] for g in ladder["results"]], [4, 4, 5])
        self.assertEqual(ladder["levels"], [[4, 1, 1], [5, 1, 0]])
        self.assertEqual(ladder["victories"], [["Science", 2]])
        self.assertEqual(record["scheduled"], [])

    def test_an_indefinite_tournament_benchmarks_its_win_rate_by_level_day_by_day(self):
        # Operator 2026-11-22: "whenever we have no other tourney, we run lv 6,
        # lv 7, lv 8 (x 2) games. diplomacy off. benchmark our win rates
        # roughly for these games over time."
        spec = {"name": "Bench", "conditions": "c", "start": "civvis-t7-", "end": "civvis-t8-",
                "indefinite": True, "match": MATCH}
        turn = ["DIFFICULTY_EMPEROR", "DIFFICULTY_IMMORTAL", "DIFFICULTY_DEITY", "DIFFICULTY_DEITY"]
        rows = []
        for i in range(12):
            day = 21 + i // 8
            rows.append(run(f"civvis-t7-202611{day}T{i:02d}0000Z", "win" if i % 4 != 3 else "rival_victory",
                            "CIVILIZATION_ROME", 0, utc=f"2026-11-{day}T{i:02d}:30:00Z", difficulty=turn[i % 4]))
        record = tournaments_page.record(rows, [spec], ["Rome"])
        (bench,) = record["running"]
        self.assertEqual((bench["games"], bench["size"], bench["end"]), (12, None, None))
        self.assertEqual(bench["benchmark"]["days"], ["11-21", "11-22"])
        self.assertEqual(
            [(lv["level"], lv["wins"], lv["games"], lv["days"]) for lv in bench["benchmark"]["levels"]],
            [(6, 3, 3, [[2, 2], [1, 1]]), (7, 3, 3, [[2, 2], [1, 1]]), (8, 3, 6, [[2, 4], [1, 2]])])
        # The 95% range: Wilson's, honest at 100% on three games.
        self.assertEqual(bench["benchmark"]["levels"][0]["range"], [44, 100])
        self.assertEqual(tournaments_page.wilson(50, 100), [40, 60])
        self.assertIsNone(tournaments_page.wilson(0, 0))
        # A series of a fixed size carries no benchmark.
        self.assertNotIn("benchmark", self.record()["running"][0])
        # Scheduled, it has no size to show.
        waiting = tournaments_page.record([], [spec], ["Rome"])
        self.assertEqual([(t["name"], t["size"]) for t in waiting["scheduled"]], [("Bench", None)])
        for piece in ('t.size == null ? (over ? "" : " · indefinite") : " of " + t.size',
                      't.size == null ? "Indefinite" : plural(t.size, "game", "games")',
                      'const benchTable = bench(t.benchmark);',
                      'if (benchTable) body.append(benchTable);',
                      'el("p", "tour-latest-title", "Win rate by level")'):
            self.assertIn(piece, PAGE)

    def test_a_game_against_an_ai_mod_rates_no_firaxis_level(self):
        # Five of Tournament 8's games on 2026-12-11 were against RHAI and
        # Real Strategy, and stood in its win rate against Firaxis' levels.
        spec = {"name": "Bench", "conditions": "c", "start": "civvis-t7-", "end": "civvis-t8-",
                "indefinite": True, "match": MATCH}
        rows = [run(f"civvis-t7-20261121T10{i:02d}00Z", "win" if i < 3 else "defeat", "CIVILIZATION_ROME", i)
                for i in range(6)]
        # The second was resumed: its first run names the mod, its last has no
        # summary of its own.
        rows[1]["tag"] += "-cont1"
        asked = []

        def modding(tags):
            asked.append(list(tags))
            return {rows[0]["tag"]: ["rhai"], rows[1]["game"]: ["real-strategy"], rows[2]["tag"]: [], rows[3]["tag"]: None}

        (bench,) = tournaments_page.record(rows, [spec], ["Rome"], modding=modding)["running"]
        # The record keeps every game played; the rate by level does not.
        self.assertEqual((bench["games"], bench["wins"]), (6, 3))
        self.assertEqual([(lv["level"], lv["wins"], lv["games"]) for lv in bench["benchmark"]["levels"]], [(8, 1, 4)])
        self.assertEqual(bench["benchmark"]["mods"], 2)
        self.assertEqual(len(asked), 1)   # every series' runs in one read
        # None met: nothing to say.
        (bench,) = tournaments_page.record(rows, [spec], ["Rome"])["running"]
        self.assertNotIn("mods", bench["benchmark"])
        self.assertEqual(bench["benchmark"]["levels"][0]["games"], 6)
        # A definition that counts by player tests the mods: it keeps them.
        (tested,) = tournaments_page.record(rows, [{**spec, "by_player": True}], ["Rome"], modding=modding)["running"]
        self.assertNotIn("mods", tested["benchmark"])
        self.assertEqual(tested["benchmark"]["levels"][0]["games"], 6)
        self.assertEqual(len(asked), 1)

    def test_the_games_against_our_own_mod_are_a_series_found_by_the_mod(self):
        # Operator 2026-12-24: "Add them as a series". They carry plain tags,
        # which no definition owns, beside games against other mods that do too.
        spec = {"name": "Bench", "conditions": "c", "start": "civvis-t7-", "end": "civvis-t8-", "indefinite": True, "match": MATCH}
        tested = {"name": "Ours", "description": "Ours", "conditions": "c", "since": "2026-11-21", "mods": ["fix", "fix-trial"], "indefinite": True}
        rows = [run(f"civvis-20261121T10{i:02d}00Z", "win" if i < 4 else "rival_victory", "CIVILIZATION_ROME" if i < 5 else "CIVILIZATION_MALI", i) for i in range(7)]
        rows.append(run("civvis-20261121T100000Z-cont1", "win", "CIVILIZATION_ROME", 9))
        before = run("civvis-20261119T100000Z", "win", "CIVILIZATION_ROME", 0, utc="2026-11-19T10:30:00Z")
        said = {row["tag"]: ["fix-trial"] for row in rows}
        said[rows[0]["tag"]] = ["fix"]                       # the published build, then the trial: one game
        said[rows[6]["tag"]] = ["rhai-5"]                    # a plain tag too, and another's mod
        said[before["tag"]] = ["fix"]                        # before the series began
        modding = lambda tags: {tag: said[tag] for tag in tags if tag in said}
        read = lambda rows, tested: tournaments_page.record(rows, [spec], ["Rome", "Mali"], modding=modding, tested=tested)
        record = read([before, *rows], tested)
        ours = record["mod_test"]
        self.assertEqual((ours["id"], ours["description"], ours["games"], ours["wins"], ours["losses"]), (None, "Ours", 6, 4, 2))
        self.assertEqual((ours["size"], ours["end"], ours["resting"]), (None, None, False))
        # Its civs are picked, so one that played most of the games is told.
        self.assertEqual(ours["note"], "Rome played 5 of the 6 games, so this is not an even draw of civs")
        # It is no tournament and has no number, and counts in no total.
        self.assertEqual((record["running"], record["finished"], record["totals"]["games"]), ([], [], 0))
        # Left for something else, it is paused.
        later = [run(f"civvis-t12-20261121T12{i:02d}00Z", "win", "CIVILIZATION_ROME", 0, utc=f"2026-11-21T12:{i:02d}:30Z") for i in range(tournaments_page.RESTING_GAMES)]
        self.assertTrue(read(rows + later, tested)["mod_test"]["resting"])
        # Without a definition, or a game of it, there is none.
        self.assertIsNone(read(rows, None)["mod_test"])
        self.assertIsNone(read(rows, {**tested, "mods": ["nobody"]})["mod_test"])

    def test_the_definition_of_our_own_mod_s_games_names_its_builds(self):
        import ai_mods

        defined = json.loads((ROOT / "data" / "tournaments.json").read_text(encoding="utf-8"))
        self.assertEqual(sorted(defined["mod_test"]["mods"]), sorted(ai_mods.OWN_BUILDS))
        # Beside the tournaments, so nothing that walks them counts it.
        self.assertFalse([spec for spec in defined["tournaments"] if spec.get("mods")])

    def test_a_kind_of_game_is_compared_with_itself_over_time(self):
        # The chart set the benchmark's 17% at Lv 8 over kinds played weeks
        # later. That 17% was two kinds in one, 33% with the Diplomatic
        # victory allowed and 3.7% with it off, and the second was 15% by
        # 2026-12-16: nothing on the page said so.
        every = {"conquest": True, "culture": True, "diplomatic": True, "religious": True, "score": True, "technology": True}
        off = {**every, "diplomatic": False}
        said = {}

        def played(name, day, wins, games, victories, **more):
            rows = []
            for i in range(games):
                row = {**run(f"{name}-{i:03d}", "win" if i < wins else "defeat", "CIVILIZATION_ROME", 0, **more),
                       "utc": f"2026-{day}T00:00:00Z", "players": more.get("players", 6), "map": more.get("map", "Continents.lua")}
                said[row["tag"]] = victories
                rows.append((row["tag"], row))
            return rows

        bench = (played("on", "11-23", 35, 106, every) + played("off", "11-22", 5, 134, off)
                 + played("easy", "11-22", 9, 9, off, difficulty="DIFFICULTY_PRINCE"))   # another level's: not in it
        later = played("later", "12-04", 8, 53, off) + played("modded", "12-05", 9, 9, off)
        duel = played("duel", "12-01", 7, 118, {**dict.fromkeys(every, False), "conquest": True, "score": True},
                      players=2, map="Pangaea.lua")
        odd = played("odd", "12-01", 1, 2, {**every, "religious": False})   # no kind: only the Religious victory off
        kinds = tournaments_page.kinds(
            [(bench, "Benchmark", None), (later, "Tournament 8", 0), (duel, "Benchmark", 1), (odd, "Benchmark", 2)],
            said, {key for key, _ in later if key.startswith("modded")})
        self.assertEqual([(kind["name"], kind.get("moved", False)) for kind in kinds], [
            ("6P Continents, every victory", False), ("6P Continents, Diplomatic off", True),
            ("2P Pangaea, Domination and Score only", False)])
        self.assertEqual(kinds[1]["periods"], [
            {"of": "Benchmark", "card": None, "from": "2026-11-22", "to": "2026-11-22", "wins": 5, "games": 134, "range": [2, 8]},
            {"of": "Tournament 8", "card": 0, "from": "2026-12-04", "to": "2026-12-04", "wins": 8, "games": 53, "range": [8, 27]}])
        # Fisher's exact test, two-sided; and a record with nothing in it.
        self.assertAlmostEqual(tournaments_page.chance(5, 134, 8, 53), 0.01008, places=5)
        self.assertAlmostEqual(tournaments_page.chance(35, 106, 29, 83), 0.877, places=3)
        self.assertEqual(tournaments_page.chance(0, 3, 0, 4), 1.0)
        self.assertAlmostEqual(tournaments_page.chance(3, 3, 0, 3), 0.1)
        self.assertEqual(tournaments_page.kinds([], {}), [])
        # The tournament's games that no kind has are counted, less another
        # level's and those against a mod; one with none is not listed.
        lost = played("lost", "12-07", 0, 15, {})
        whole = later + lost + played("level", "12-07", 1, 1, off, difficulty="DIFFICULTY_PRINCE")
        mods = {key for key, _ in later if key.startswith("modded")}
        self.assertEqual(tournaments_page.unplaced([(whole, "Tournament 8")], kinds, mods), [{"of": "Tournament 8", "games": 15}])
        self.assertEqual(tournaments_page.unplaced([(later, "Tournament 8")], kinds, mods), [])
        # A kind the record does not name reads as every victory on.
        self.assertEqual(tournaments_page.rule({}), "every victory")
        self.assertEqual(tournaments_page.rule({"diplomatic": False, "religious": False}), "Diplomatic and Religious off")

    def test_a_game_of_no_tournament_opens_no_finished_one(self):
        """A single seat's games are tagged by the moment they were launched,
        so a definition of them that ends at a prefix ends never. Tournament
        5's ended at `civvis-t`: on 2026-12-23 a game against the CIVVIS AI
        Fix mod became its fiftieth, a month after its last, and the next one
        a "Tournament 9" under the name of the tournament still waiting."""
        specs = json.loads((ROOT / "data" / "tournaments.json").read_text(encoding="utf-8"))["tournaments"]
        moment = re.compile(r"civvis-\d{8}T\d{6}Z")
        untagged = [spec for spec in specs if moment.fullmatch(spec["start"])]
        self.assertGreaterEqual(len(untagged), 4)
        for spec in untagged:
            self.assertRegex(spec.get("end") or "", moment, spec["name"])
        seat = {"difficulty": "DIFFICULTY_DEITY", "players": 6, "map": "Continents.lua"}
        rows = [
            run("civvis-20261121T125957Z", "rival_victory", "CIVILIZATION_ROME", 0, utc="2026-11-21T13:11:00Z", **seat),
            run("civvis-t6-20261121T211000Z", "win", "CIVILIZATION_ROME", 0, utc="2026-11-21T21:30:00Z", **seat),
            run("civvis-20261223T052403Z", "win", "CIVILIZATION_ROME", 0, utc="2026-12-23T05:40:42Z", **seat),
        ]
        record = tournaments_page.record(rows, specs, [])
        self.assertEqual([(view["name"], view["games"], view["wins"], view["end"]) for view in record["finished"]],
                         [("Lv 8 Deity 50-game series, best strategy per civ", 1, 0, "2026-11-21 13:11")])
        self.assertEqual([view["name"] for view in record["running"]], ["Level ladder Lv 4-8, 1 CIVVIS agent + 5 AI"])
        self.assertEqual(record["elsewhere"], {"games": 1, "through": "2026-12-23 05:40"})

    def test_the_benchmark_is_not_an_experiment(self):
        # Operator 2026-11-25: "tourney 7 is benchmark. please remove from
        # experiments and make the official benchmark for now." The
        # definition marked `benchmark` is drawn on its own, with no number;
        # the tournaments are numbered without it, so one begun after it and
        # one scheduled after that are 3 and 4, not 4 and 5.
        specs = [
            {"name": "First idea", "conditions": "c", "start": "civvis-20261121T100000Z",
             "end": "civvis-20261121T102000Z", "series_size": 2, "match": MATCH},
            {"name": "Bench", "benchmark": True, "description": "Official Benchmark", "conditions": "c",
             "start": "civvis-t7-", "end": "civvis-t8-", "indefinite": True, "match": MATCH,
             "hyperparameters": {"Games": "Indefinite"}},
            {"name": "After the bench", "conditions": "c", "start": "civvis-t8-", "end": "civvis-t9-",
             "series_size": 2, "match": MATCH},
            {"name": "Waiting", "conditions": "c", "start": "civvis-t9-", "series_size": 3, "match": MATCH},
        ]
        rows = [
            run("civvis-20261121T100000Z", "win", "CIVILIZATION_ROME", 5),
            run("civvis-20261121T101000Z", "defeat", "CIVILIZATION_ROME", 15),
            run("civvis-t7-20261121T110000Z", "win", "CIVILIZATION_ROME", 0, utc="2026-11-21T11:30:00Z"),
            run("civvis-t7-20261121T120000Z", "defeat", "CIVILIZATION_ROME", 0, utc="2026-11-21T12:30:00Z"),
            run("civvis-t8-20261121T130000Z", "win", "CIVILIZATION_ROME", 0, utc="2026-11-21T13:30:00Z"),
        ]
        # The file's lines are by a tournament's number: "2" is the second
        # tournament's, never the benchmark's, though the benchmark began
        # second.
        descriptions = {"1": "One", "2": "Two", "3": "Three"}
        listed = {"2": {"Games": "Two's"}}
        record = tournaments_page.record(rows, specs, ["Rome"], {"2": "https://youtu.be/an7y2IlGhU0"}, descriptions, listed)
        tournaments = record["finished"] + record["running"]
        self.assertEqual(sorted((t["id"], t["name"], t["description"]) for t in tournaments),
                         [(1, "First idea", "One"), (2, "After the bench", "Two")])
        self.assertEqual(record["running"][0]["hyperparameters"], [["Games", "Two's"]])
        self.assertEqual(record["running"][0]["video"], "https://www.youtube.com/watch?v=an7y2IlGhU0")
        self.assertEqual([(t["id"], t["name"], t["description"]) for t in record["scheduled"]], [(3, "Waiting", "Three")])
        bench = record["benchmark"]
        self.assertEqual((bench["id"], bench["name"], bench["description"], bench["games"], bench["size"]),
                         (None, "Bench", "Official Benchmark", 2, None))
        self.assertEqual((bench["hyperparameters"], bench["video"], bench["last"]), ([["Games", "Indefinite"]], "", "2026-11-21 12:30"))
        self.assertIn("benchmark", bench)   # its win rate by level
        # The totals are the tournaments' own games, through the last of
        # them; the page's `through` is every game's.
        self.assertEqual(record["totals"], {"tournaments": 2, "games": 3, "wins": 2, "losses": 1, "through": "2026-11-21 13:30"})
        # It is never scheduled, games or none.
        self.assertIsNone(tournaments_page.record([], specs[1:2], ["Rome"])["benchmark"])
        self.assertEqual(tournaments_page.record([], specs[1:2], ["Rome"])["scheduled"], [])
        # The committed definitions: one is the benchmark, with its own
        # title line and its own hyperparameters, and inside it its third
        # category (operator 2026-11-27: "add a third category to the
        # tournament for lv 8 deity no diplo no religion"); the five before
        # it are Tournaments 1 to 6 (the fourth is Tournaments 4 and 5).
        defined = json.loads((ROOT / "data" / "tournaments.json").read_text(encoding="utf-8"))
        marked = [spec for spec in defined["tournaments"] if spec.get("benchmark")]
        self.assertEqual([(spec["name"], spec["description"], spec["start"]) for spec in marked],
                         [("Lv 4 to Lv 8 against the Firaxis AI, 1 CIVVIS agent + 5 AI", "Official Benchmark", "civvis-t7-")])
        self.assertEqual([(spec["name"], spec["description"], spec["start"]) for spec in marked[0]["categories"]], [
            ("Lv 8 Deity against the Firaxis AI, 1 CIVVIS agent + 5 AI, Diplomatic and Religious victories off",
             "Lv 8 Deity, Diplomatic and Religious off", "civvis-t7-20261127T063345Z"),
            ("2P Pangaea Online, only Domination, Score (T9)",
             "2P Pangaea Online, only Domination, Score (T9)", "civvis-t9-"),
            ("3P Pangaea Online, only Domination, Score (T10)",
             "3P Pangaea Online, only Domination, Score (T10)", "civvis-t9-20261203T214704Z"),
        ])
        # Operator 2026-11-26: "please add a tournament with 100 lv 8 deity
        # games, no diplo." The definition after the benchmark's is
        # Tournament 7: its line in `descriptions` and `hyperparameters` is
        # by that number, every one of the thirteen hyperparameters listed.
        self.assertEqual(defined["descriptions"]["7"], "100 Lv 8 Deity games, no Diplo allowed")
        self.assertEqual(list(defined["hyperparameters"]["7"]), list(tournaments_page.HYPERPARAMETERS))
        # Operator 2026-12-04: "Start a new indefinite tournament ... Level, Victory Type & ELO
        # Benchmarking" (T11): an indefinite definition, not the benchmark, so it is Tournament 8.
        self.assertEqual(defined["descriptions"]["8"],
                         "Level, Victory Type & ELO Benchmarking: Lv 4-8, four victory kinds, 2P duels")
        # Operator 2026-12-06 (T13): "a tournament testing the top noncheating mods". T12 has
        # no definition, so T13 is Tournament 9.
        self.assertEqual(defined["descriptions"]["9"],
                         "Top Non-Cheating AI Mods, wins by player")
        self.assertNotIn("10", defined["descriptions"])
        # One game in each committed tournament's range (51 in the fourth
        # definition's, so it is Tournaments 4 and 5) and one benchmark game.
        def game(tag: str, **more) -> dict:
            stamp = re.search(r"(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})", tag)
            return run(tag, "rival_victory", "CIVILIZATION_ROME", 0,
                       utc=f"{stamp[1]}-{stamp[2]}-{stamp[3]}T{stamp[4]}:{stamp[5]}:30Z", **more)
        committed = defined["tournaments"]
        rows = [game("civvis-20261119T190000Z"), game("civvis-20261119T210000Z"), game("civvis-20261120T000000Z")]
        rows += [game(f"civvis-20261120T06{minute:02d}00Z") for minute in range(51)]
        rows += [game("civvis-t6-20261122T010000Z", difficulty="DIFFICULTY_KING"),
                 game("civvis-t7-20261126T010000Z", difficulty="DIFFICULTY_PRINCE")]
        listed = lambda rows: tournaments_page.record(rows, committed, ["Rome"], defined["videos"],
                                                      defined["descriptions"], defined["hyperparameters"])
        before = listed(rows)
        self.assertEqual(sorted(t["id"] for t in before["running"] + before["finished"]), [1, 2, 3, 4, 5, 6])
        self.assertEqual(before["benchmark"]["games"], 1)
        self.assertEqual(before["categories"], [])   # no summary says a game of it was played
        # T11 never began in these rows, so the queue has passed it by; T13 waits behind
        # Tournament 7.
        self.assertEqual([(t["id"], t["description"], t["size"]) for t in before["scheduled"][:1]],
                         [(7, "100 Lv 8 Deity games, no Diplo allowed", 100)])
        self.assertEqual([t["name"] for t in before["scheduled"][1:]], ["Top Non-Cheating AI Mods"])
        self.assertEqual([name for name, _ in before["scheduled"][0]["hyperparameters"]],
                         list(tournaments_page.HYPERPARAMETERS))
        # Its first game (tagged `civvis-t8-`, the benchmark's `end`) makes
        # it the tournament running, still number 7, and the benchmark's
        # count does not take it; a game below Deity is not one of its own.
        during = listed(rows + [game("civvis-t8-20261126T070000Z"),
                                game("civvis-t8-20261126T080000Z", difficulty="DIFFICULTY_IMMORTAL")])
        self.assertEqual([t["name"] for t in during["scheduled"]], ["Top Non-Cheating AI Mods"])
        self.assertEqual([(t["id"], t["description"], t["games"], t["size"]) for t in during["running"]],
                         [(7, "100 Lv 8 Deity games, no Diplo allowed", 1, 100)])
        self.assertEqual(during["benchmark"]["games"], 1)
        # With T11 begun (Tournament 8), T13 is scheduled as 9, its own line and every
        # hyperparameter; its first table makes it the running tournament 9.
        later = listed(rows + [game("civvis-t8-20261126T070000Z"), game("civvis-t11-20261205T010000Z")])
        self.assertEqual([(t["id"], t["description"], t["size"]) for t in later["scheduled"]],
                         [(9, defined["descriptions"]["9"], None)])
        self.assertEqual([name for name, _ in later["scheduled"][0]["hyperparameters"]],
                         list(tournaments_page.HYPERPARAMETERS))
        playing = listed(rows + [game("civvis-t8-20261126T070000Z"), game("civvis-t11-20261205T010000Z"),
                                 game("civvis-t13-20261208T010000Z", difficulty="DIFFICULTY_PRINCE")])
        self.assertEqual([(t["id"], t["name"], t["games"]) for t in playing["running"] if t["id"] == 9],
                         [(9, "Top Non-Cheating AI Mods", 1)])
        self.assertEqual(playing["scheduled"], [])
        # The page draws it in the left-hand column, under ELO Rankings
        # (operator 2026-11-27: "in tournaments, move elo rankings to left
        # side at the top. lets put the tournament on the rigth. scheudel can
        # stay top right. benchmark left."); it stood under Scheduled on the
        # right before.
        main = PAGE[PAGE.index('<div class="tour-main">'):PAGE.index('<div class="tour-side">')]
        self.assertLess(main.index('id="tour-elo"'), main.index('id="tour-benchmark"'))
        for piece in (
            '<section class="tour-section" id="tour-benchmark" hidden aria-labelledby="tour-benchmark-title">',
            '<h2 class="rank-title" id="tour-benchmark-title">Benchmark</h2>',
            "const benchmark = data.benchmark;",
            'benchBox.querySelector("[data-cards]").append(playing(benchmark));',
            'line.append(el("span", "tour-no", t.description || "Benchmark"));',
            # Whether it is being played is read off the ledger, like a
            # tournament's (`resting`).
            '"CIVVIS’s official benchmark against the Firaxis AI"',
            '(benchmark.resting ? ", paused" : ", played whenever no tournament is")',
            ': "Nothing is scheduled.";',
        ):
            self.assertIn(piece, PAGE)

    def test_a_tournament_of_several_ais_counts_its_wins_by_player(self):
        # Operator 2026-12-06 (T13): "lets track the total wins by player". Each table's
        # run summary says who sat at it and who won (`by_player`, tools/civ6_t13.py).
        spec = {"name": "Mods", "conditions": "c", "start": "civvis-t13-", "prefix": "civvis-t13-",
                "indefinite": True, "by_player": True, "match": {"difficulty": "DIFFICULTY_PRINCE"}}
        prince = {"difficulty": "DIFFICULTY_PRINCE", "utc": "2026-12-08T04:30:00Z"}
        rows = [run("civvis-t13-20261208T010000Z", "win", "CIVILIZATION_GAUL+CIVILIZATION_KOREA", 1, **prince),
                run("civvis-t13-20261208T020000Z", "rival_victory", "CIVILIZATION_ROME+CIVILIZATION_MALI", 2, **prince),
                run("civvis-t13-20261208T030000Z", "defeat", "CIVILIZATION_ROME+CIVILIZATION_MALI", 3, **prince),
                run("civvis-t13-20261208T040000Z", "unfinished", None, 4, **prince)]

        def seated(*names, winner):
            players = [{"seat": i, "name": name, "kind": "civvis", "seats": 1} for i, name in enumerate(names[:2])]
            players.append({"seat": None, "name": names[2], "kind": "ai", "seats": 4})
            return {"players": players, "winner": winner}
        said = {
            "civvis-t13-20261208T010000Z": seated("HolyRoller", "TouristTrap", "Firaxis AI", winner="TouristTrap"),
            "civvis-t13-20261208T020000Z": seated("LeapOfFaith", "SiegeTheDay", "Real Strategy", winner="Real Strategy"),
            "civvis-t13-20261208T030000Z": seated("SiegeTheDay", "LeapOfFaith", "Real Strategy", winner="Real Strategy"),
            "civvis-t13-20261208T040000Z": seated("LeapOfFaith", "CultureShock", "AI+", winner=None),
        }
        asked = []
        record = tournaments_page.record(rows, [spec], ["Rome"],
                                         seating=lambda tags: asked.append(list(tags)) or {t: said.get(t) for t in tags})
        (view,) = record["running"]
        self.assertEqual(view["players"]["games"], 3, "a table that never finished is not counted")
        self.assertEqual([(p["name"], p["kind"], p["wins"], p["games"], p["seats"], p["share"])
                          for p in view["players"]["players"]], [
            ("Lv 4 (Prince) Real Strategy", "ai", 2, 2, 8, 25.0),
            ("Lv 4 (Prince) CIVVIS CultureShock 20261208", "civvis", 1, 1, 1, 100.0),
            ("Lv 4 (Prince) CIVVIS LeapOfFaith 20261208", "civvis", 0, 3, 3, 0.0),
            ("Lv 4 (Prince) CIVVIS SiegeTheDay 20261208", "civvis", 0, 2, 2, 0.0),
            ("Lv 4 (Prince) Firaxis", "ai", 0, 1, 4, 0.0),
        ])
        self.assertEqual(len(asked), 1, "every table's players are read in one pass")
        # A summary that does not say leaves its table out; a definition that does
        # not count by player has no `players`, and nothing is read for it.
        self.assertIsNone(tournaments_page.by_player([("civvis-t13-x", {"tag": "civvis-t13-x"})], {}))
        plain = {key: value for key, value in spec.items() if key != "by_player"}
        quiet = tournaments_page.record(rows, [plain], ["Rome"], seating=lambda tags: self.fail("read"))
        self.assertNotIn("players", quiet["running"][0])
        # The page draws it under the strip, for a tournament being played
        # and for one that has finished: the one card draws both.
        for piece in ('const standings = (t) => {', 'el("p", "tour-latest-title", "Wins by player")',
                      'const standingTable = standings(t);',
                      'if (standingTable) body.append(standingTable);'):
            self.assertIn(piece, PAGE)
        # The committed T13 counts by player.
        defined = json.loads((ROOT / "data" / "tournaments.json").read_text(encoding="utf-8"))
        (t13,) = [spec for spec in defined["tournaments"] if spec.get("start") == "civvis-t13-"]
        self.assertTrue(t13["by_player"])
        self.assertEqual(t13["match"], {"difficulty": "DIFFICULTY_PRINCE", "players": 6, "map": "Continents.lua"})

    #: A benchmark, its third category, the tournament after them and one
    #: waiting: the committed list's shape since 2026-11-27.
    CATEGORY_SPECS = [
        {"name": "First idea", "conditions": "c", "start": "civvis-20261121T100000Z",
         "end": "civvis-20261121T102000Z", "series_size": 2, "match": MATCH},
        {"name": "Bench", "benchmark": True, "description": "Official Benchmark", "conditions": "c",
         "start": "civvis-t7-", "end": "civvis-t8-", "indefinite": True, "match": MATCH,
         "victories": {"religious": True}, "categories": [
             {"name": "Third", "description": "Lv 8 Deity, Diplomatic and Religious off",
              "conditions": "Lv 8, no Diplomatic or Religious victory", "start": "civvis-t7-20261121T120000Z",
              "end": "civvis-t8-", "indefinite": True, "match": {**MATCH, "difficulty": "DIFFICULTY_DEITY"},
              "victories": {"diplomatic": False, "religious": False}, "hyperparameters": {"Games": "Indefinite"}},
         ]},
        {"name": "After the bench", "conditions": "c", "start": "civvis-t8-", "end": "civvis-t9-",
         "series_size": 2, "match": MATCH},
        {"name": "Waiting", "conditions": "c", "start": "civvis-t9-", "series_size": 3, "match": MATCH},
    ]
    CATEGORY_ROWS = [
        run("civvis-20261121T100000Z", "win", "CIVILIZATION_ROME", 5),
        run("civvis-20261121T101000Z", "defeat", "CIVILIZATION_ROME", 15),
        run("civvis-t7-20261121T110000Z", "win", "CIVILIZATION_ROME", 0, utc="2026-11-21T11:30:00Z"),
        run("civvis-t7-20261121T120000Z", "defeat", "CIVILIZATION_ROME", 0, utc="2026-11-21T12:30:00Z"),
        run("civvis-t7-20261121T130000Z", "win", "CIVILIZATION_ROME", 0, utc="2026-11-21T13:30:00Z"),
        run("civvis-t7-20261121T140000Z", "rival_victory", "CIVILIZATION_ROME", 0, utc="2026-11-21T14:30:00Z"),
        run("civvis-t8-20261121T150000Z", "win", "CIVILIZATION_ROME", 0, utc="2026-11-21T15:30:00Z"),
    ]
    #: What the run summaries say: two of the benchmark's games since the
    #: category began were its, one was the benchmark's own.
    CATEGORY_SAID = {
        "civvis-t7-20261121T120000Z": {"diplomatic": False, "religious": False},
        "civvis-t7-20261121T130000Z": {"diplomatic": False, "religious": False},
        "civvis-t7-20261121T140000Z": {"diplomatic": True, "religious": True},
    }

    def test_the_benchmark_s_third_category_stands_beside_it_unnumbered(self):
        # Operator 2026-11-27: "add a third category to the tournament for lv
        # 8 deity no diplo no religion". Its games are the benchmark's
        # conductor's, tagged as the benchmark's are; it is drawn beside the
        # benchmark under its own title line, counted apart from it, and the
        # tournaments keep their numbers.
        said = self.CATEGORY_SAID
        record = tournaments_page.record(self.CATEGORY_ROWS, self.CATEGORY_SPECS, ["Rome"],
                                         switches=lambda tags: {tag: said[tag] for tag in tags if tag in said})
        bench, (third,) = record["benchmark"], record["categories"]
        self.assertEqual((bench["id"], bench["name"], bench["games"], bench["wins"], bench["losses"]),
                         (None, "Bench", 2, 1, 1))
        self.assertEqual((third["id"], third["name"], third["description"], third["games"], third["wins"],
                          third["losses"], third["size"]),
                         (None, "Third", "Lv 8 Deity, Diplomatic and Religious off", 2, 1, 1, None))
        self.assertEqual((third["start"], third["last"], third["hyperparameters"]),
                         ("2026-11-21 12:00", "2026-11-21 13:30", [["Games", "Indefinite"]]))
        self.assertEqual([(lv["level"], lv["wins"], lv["games"]) for lv in third["benchmark"]["levels"]], [(8, 1, 2)])
        tournaments = record["finished"] + record["running"]
        self.assertEqual(sorted((t["id"], t["name"]) for t in tournaments), [(1, "First idea"), (2, "After the bench")])
        self.assertEqual([(t["id"], t["name"]) for t in record["scheduled"]], [(3, "Waiting")])
        self.assertEqual(record["totals"]["games"], 3)
        # Never scheduled, like the benchmark.
        self.assertEqual(tournaments_page.record([], self.CATEGORY_SPECS[1:2], ["Rome"])["scheduled"], [])
        # Without the summaries no game reads as played with a victory off:
        # the benchmark keeps every game and the category has none.
        plain = tournaments_page.record(self.CATEGORY_ROWS, self.CATEGORY_SPECS, ["Rome"])
        self.assertEqual((plain["benchmark"]["games"], plain["categories"]), (4, []))
        # The category is the benchmark's even with no game of the
        # benchmark's own to draw.
        only = tournaments_page.record(self.CATEGORY_ROWS[3:5], self.CATEGORY_SPECS, ["Rome"],
                                       switches=lambda tags: {tag: said[tag] for tag in tags if tag in said})
        self.assertEqual((only["benchmark"], [t["name"] for t in only["categories"]]), (None, ["Third"]))
        # The page draws each under the benchmark, in its section.
        for piece in (
            "const categories = list(data.categories);",
            "const t = p.card == null ? null : categories[p.card];",
            "more.append(playing(t));",
            'benchBox.querySelector("[data-cards]").append(box);',
        ):
            self.assertIn(piece, PAGE)

    def test_the_switches_are_read_off_the_run_summaries_on_the_ledger(self):
        # The page and the home table read the summaries the ledger keeps
        # for each run, as Win Analytics does (`research_page.victories_of`).
        with tempfile.TemporaryDirectory() as scratch:
            repo = pathlib.Path(scratch)
            git = lambda *args: subprocess.run(["git", "-C", scratch, *args], check=True, capture_output=True, text=True)
            git("init", "-q")
            (repo / "results.jsonl").write_text("".join(json.dumps(row) + "\n" for row in self.CATEGORY_ROWS),
                                                encoding="utf-8")
            for tag, said in self.CATEGORY_SAID.items():
                summary = {"seat": {"victories": {**said, "science": True}}}
                (repo / "runs" / tag).mkdir(parents=True)
                (repo / "runs" / tag / "summary.json").write_text(json.dumps(summary), encoding="utf-8")
            git("add", "-A")
            git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "ledger")
            git("update-ref", "refs/remotes/origin/ledger", "HEAD")
            (repo / "data").mkdir()
            (repo / "data" / "tournaments.json").write_text(json.dumps({"tournaments": self.CATEGORY_SPECS}),
                                                            encoding="utf-8")
            record = tournaments_page.tournaments(repo)
            self.assertEqual((record["benchmark"]["games"], [(t["name"], t["games"]) for t in record["categories"]]),
                             (2, [("Third", 2)]))
            table = home_rankings.tournaments(repo)
            self.assertEqual([(row["id"], row["tournament"], row["games"]) for row in table], [
                (3, "After the bench", 1), (2, "Bench", 2), (1, "First idea", 2), (None, "Third", 2)])

    def test_the_counting_is_the_home_tables_own(self):
        # The page, the live mirror's Mode line and an older home page's
        # table count one set of series: the detail the page asks for adds
        # keys to `tournament_series` rows and changes none of them.
        specs = json.loads((ROOT / "data" / "tournaments.json").read_text(encoding="utf-8"))["tournaments"]
        rows = [run("civvis-20261119T190000Z", "win", "CIVILIZATION_ROME", 5),
                run("civvis-20261120T050000Z", "defeat", "CIVILIZATION_MALI", 15)]
        plain = home_rankings.tournament_series(rows, specs)
        detailed = home_rankings.tournament_series(rows, specs, detail=True)
        self.assertEqual(
            [{key: value for key, value in row.items() if key not in ("definition", "played")} for row in detailed],
            plain,
        )
        self.assertTrue(all("played" not in row and "definition" not in row for row in plain))
        record = tournaments_page.record(rows, specs, [])
        self.assertEqual(
            sorted(t["id"] for t in record["running"] + record["finished"]), sorted(row["id"] for row in plain))
        # Every committed definition's idea, where it has one, is a sentence.
        for spec in specs:
            if "idea" in spec:
                self.assertIsInstance(spec["idea"], str)
                self.assertTrue(spec["idea"].strip())

    def test_the_page_carries_one_empty_slot_and_publishing_fills_it(self):
        self.assertEqual(PAGE.count('<script type="application/json" id="tournaments-data">null</script>'), 1)
        record = self.record()
        record["running"][0]["note"] = "</script><b>x"   # a sentence cannot close the slot
        filled = tournaments_page.fill(PAGE, record)
        self.assertEqual(filled.count("</script>"), PAGE.count("</script>"))
        self.assertEqual(json.loads(tournaments_page.SLOT.search(filled)[2]), record)
        # Nothing but the slot moved.
        self.assertEqual(tournaments_page.SLOT.sub("", filled), tournaments_page.SLOT.sub("", PAGE))
        # The publish script is what runs it: the lane's own page, filled by
        # the lane's own script from the lane's own definitions. (Both lanes
        # had head's definitions until 2026-11-22; a tournament scheduled on
        # main now reaches the front page's list with a promotion.)
        self.assertNotIn('"$repo_root/beta/tournaments', PUBLISH)
        for line in (
            'tournaments_page="$source_tree/beta/tournaments.html"',
            'if [ -f "$tournaments_page" ]; then',
            # At the address the page states itself; `tournaments` is where
            # a revision from before pages said so had it.
            'tournaments_at="$(address "$tournaments_page" tournaments)"',
            'cp "$tournaments_page" "$out/$tournaments_at/index.html"',
            'fill tournaments_page.py "$out/$tournaments_at/index.html"',
            'pages+=("$tournaments_at")',
            # And its links are held inside the lane like every page's: the
            # guard runs over every page the lane carries.
            'for address in carried:',
        ):
            self.assertIn(line, PUBLISH)
        # The address follows the page's name in the site list (operator
        # 2026-11-23: "clean up the URL please. standardized."), and the
        # page is Tournaments again (operator 2026-11-26: "change
        # experiments back to tournaments"; it was Experiments from
        # 2026-11-25, "rename tournaments to experiments").
        # A page of Charts/ since 2026-12-20 (operator: "lets move
        # tournaments under charts/"), so its address is under charts/ as
        # the list has it; /tournaments forwards there.
        self.assertIn('<link rel="canonical" href="https://civvis.ai/charts/tournaments/">', PAGE)
        self.assertNotIn("civvis.ai/experiments/", PAGE)
        # The page is authored lane-relative: nothing in it links the site root.
        self.assertEqual(re.findall(r'(?:href|src)="(/[^"]*)"', PAGE), [])

    def test_elo_rankings_stands_across_the_top_with_a_column_a_setup_and_publishing_fills_it(self):
        # Operator 2026-11-27: "lets add victory type cols to elo rankings
        # and move elo rankings to the top full wdith of tournaments. 6p
        # Continents Online (Diplo off, Diplo on, science, culture, religion,
        # diplomacy, domination, score) , 2P Pangaea (religion off, religion
        # on). we can elo for each, sortable by score". It stood on the right
        # over the benchmark from earlier that day ("list Diplo off first (and
        # default for sorting)"), then across the top of the page; since the
        # same evening ("in tournaments, move elo rankings to left side at
        # the top. lets put the tournament on the rigth. scheudel can stay
        # top right. benchmark left.") it is the first thing in the left
        # column, over the benchmark, and the right column is Scheduled over
        # the tournaments, finished and being played, in their one row.
        record = PAGE[PAGE.index('<div class="tour-record" id="tour-record" hidden>'):PAGE.index('<p class="tour-legend">')]
        main = record[record.index('<div class="tour-main">'):record.index('<div class="tour-side">')]
        side = record[record.index('<div class="tour-side">'):]
        self.assertEqual([main.index(f'id="tour-{name}"') for name in ("elo", "benchmark")], sorted(main.index(f'id="tour-{name}"') for name in ("elo", "benchmark")))
        self.assertLess(main.index('<section'), main.index('id="tour-elo"') + 1)
        order = [side.index(f'id="tour-{name}"') for name in ("scheduled", "tournaments")]
        self.assertEqual(order, sorted(order))
        for name in ("tournaments", "scheduled"):
            self.assertNotIn(f'id="tour-{name}"', main)
        # Since 2026-12-13 the table is a copy of Home's, its scoreboard
        # (operator: "change the elo table in tournaments to be a copy of the
        # elo table on home/"): the title that table's script writes, who is
        # listed, the way to ELO Rankings, and the block itself, from the one
        # source all three pages take it from (`beta/elo_table_test.py`).
        section = record[record.index('id="tour-elo"'):]
        section = section[:section.index("</section>")]
        self.assertIn('<h2 class="rank-title" id="tour-elo-title" data-fair-title>ELO Leaderboard: Civ 6 no-cheat AI</h2>', section)
        self.assertIn('title="Elo history for the simulator and Civilization VI">Elo over time</a>', section)
        self.assertIn('<div class="fair-elo" hidden>', section)
        for gone in ("elo-table: begin", 'class="elo-table"', " .elo-table"):
            self.assertNotIn(gone, PAGE, gone)
        # Its figures are ELO Rankings' own record, written by the same
        # script into a slot of the same name, once.
        self.assertEqual(PAGE.count('<script type="application/json" id="elo-data">null</script>'), 1)
        self.assertLess(PUBLISH.index('fill tournaments_page.py "$out/$tournaments_at/index.html"'),
                        PUBLISH.index('fill elo_page.py "$out/$tournaments_at/index.html"'))
        filled = elo_page.fill(tournaments_page.fill(PAGE, self.record()), elo_record())
        self.assertEqual(json.loads(elo_page.SLOT.search(filled)[2]), elo_record())
        self.assertEqual(json.loads(tournaments_page.SLOT.search(filled)[2]), self.record())
        self.assertEqual(filled.count("</script>"), PAGE.count("</script>"))
        # Its rules are its own block's or this card's: the page's own
        # `.rank-*` are not touched.
        style = re.sub(r"/\*.*?\*/", "", PAGE[:PAGE.index("</style>")], flags=re.S)
        rules = [part.rsplit("{", 1)[0].split("{")[-1].strip() for part in style.split("}") if "{" in part]
        found = 0
        for rule in rules:
            if any(name in rule for name in ("tr.is-agent", "tr.is-level", "tr.is-person", "tr.is-mod", "td.is-value", "td.is-sorted",
                                             "td.is-cheat", "td.is-none")):
                found += 1
                self.assertTrue(all(part.strip().startswith((".fair-elo", "#tour-elo")) for part in rule.split(",")), rule)
        self.assertGreater(found, 8)
        # The card's own: its head, and no second inset round the table.
        self.assertIn(".tour-elo-head { display: flex; flex-wrap: wrap; align-items: flex-end; justify-content: space-between; "
                      "gap: 4px 16px; margin: 0 0 8px; }", PAGE)
        self.assertIn("#tour-elo .fair-elo-card { padding: 0; border: 0; border-radius: 0; background: none; }", PAGE)

    def test_without_a_ledger_the_page_says_it_has_no_record(self):
        with tempfile.TemporaryDirectory() as empty:
            source = pathlib.Path(empty)
            self.assertIsNone(tournaments_page.tournaments(source))
            page = source / "index.html"
            page.write_text(PAGE, encoding="utf-8")
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(tournaments_page.main(["tournaments_page.py", empty, str(page)]), 0)
            self.assertEqual(tournaments_page.SLOT.search(page.read_text(encoding="utf-8"))[2], "null")
            # A page with no slot is left byte for byte.
            page.write_text("<html>no slot</html>", encoding="utf-8")
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(tournaments_page.main(["tournaments_page.py", empty, str(page)]), 0)
            self.assertEqual(page.read_text(encoding="utf-8"), "<html>no slot</html>")
        # The unfilled page shows one sentence and keeps the record hidden.
        self.assertIn('<p class="tour-empty" id="tour-empty">This copy of the page has no tournament record.', PAGE)
        self.assertIn('<div class="tour-record" id="tour-record" hidden>', PAGE)
        self.assertIn("if (!data) return;", PAGE)

    def test_a_definition_it_cannot_count_costs_the_record_not_the_publish(self):
        with tempfile.TemporaryDirectory() as scratch:
            source = pathlib.Path(scratch)
            (source / "data").mkdir()
            (source / "data" / "tournaments.json").write_text('{"tournaments": [{"series_size": "many"}]}', encoding="utf-8")
            rows = [run("civvis-20261121T100000Z", "win", "CIVILIZATION_ROME", 5)]
            results = home_rankings.results
            home_rankings.results = lambda _source: rows
            try:
                said = io.StringIO()
                with contextlib.redirect_stderr(said):
                    self.assertIsNone(tournaments_page.tournaments(source))
                self.assertIn("no record", said.getvalue())
            finally:
                home_rankings.results = results

    def test_every_page_lists_tournaments_third_under_charts(self):
        # Operator 2026-11-21: "Between Home and CIVVIS, we want to add a
        # Tournaments view." This page lists the site's pages as the others
        # do, with itself marked. It was named Auto-Tourneys in the list
        # and on the tab from 2026-11-22 ("make sure Tournaments changes to
        # Auto-Tourneys") and at /auto-tourneys/ from 2026-11-23, and took
        # its first name and address back on 2026-11-24 ("change
        # auto-outnrye to Tournaments. Auto-tourney suggests some self
        # imrpvoing tourney thing"): Tournaments, at /tournaments/. On
        # 2026-11-25 it was named Experiments ("rename tournaments to
        # experiments"), in the list, on the tab and in its address,
        # /experiments/, and each series on it "Experiment 4: 50 game
        # series"; on 2026-11-26 it took its name, its address and the
        # series' titles back ("change experiments back to tournaments"):
        # "Tournament 4: 50 game series". As on the home
        # page, the list is a row across the top, over the title (operator
        # 2026-11-24: "try putting the vertical menu from home... civ across
        # the top instead"; from 2026-11-21 it stood to the left of the
        # title), and Other drops its pages down.
        self.assertRegex(PAGE, r'<header class=\"shell site-header\">\s*<!--[\s\S]*?-->\s*<nav class=\"site-nav\"[^>]*>[\s\S]*?</nav>\s*<script data-site-folder>[\s\S]*?</script>\s*<div class=\"site-brand\">\s*<div class=\"site-lockup\">')
        self.assertRegex(LANDING, r'<header class=\"shell site-header\">\s*<!--[\s\S]*?-->\s*<nav class=\"site-nav\"[^>]*>[\s\S]*?</nav>\s*<script data-site-folder>[\s\S]*?</script>\s*<div class=\"site-brand\">\s*<div class=\"site-lockup\">')
        # Tournaments stood second, before Charts/, from 2026-11-28 (operator:
        # "move tournaments above charts in the ordering"). Since 2026-12-20
        # it is the third page under Charts/, ringed there on this page,
        # after General and ELO Rankings (operator: "lets move tournaments
        # under charts/. please reorder: general, elo rankings, tournaments,
        # win analytics, civ analytics, civvis ai interpretability, civvis
        # performance, project chronology, less refined gen ai charts").
        # Since 2026-12-25 Charts/ is named Other and ends the row, with the
        # thought exercises at its foot, and Civ 6's link is gone (operator:
        # "lets change charts/ to Other and lets move thought exercises to
        # the bottom of other. lets remove civ 6 link too", then "first lets
        # have battle civvis... then civvis, then ai debugger, then home,
        # then other").
        self.assertIn(
            '<nav class="site-nav" aria-label="CIVVIS sites">\n'
            '      <a class="site-link" href="../../battle-civvis-ai-in-civ-6/" '
            'title="Get CIVVIS AI fix from the Steam Workshop for Single Player or set up the desktop app for Hot Seat.">'
            'Battle CIVVIS AI in Civ 6 ⚔️</a>\n'
            '      <a class="site-link" href="../../" title="Every civilization is played by a CIVVIS AI agent.">CIVVIS</a>\n'
            '      <a class="site-link" href="../../debugger" '
            'title="You play one civilization. CIVVIS AI agents play the rest.">AI Debugger</a>\n'
            '      <a class="site-link" href="../../home/" '
            'title="Overview, live ELO Leaderboard, game totals, and showcase videos.">Home</a>\n'
            '      <div class="site-folder">\n'
            '        <a class="site-link" href="../general/" '
            'title="Charts of the games CIVVIS AI agents play, and thought exercises to play yourself.">Other</a>\n'
            '        <div class="site-menu">\n',
            PAGE,
        )
        self.assertIn(
            'track changes over time.">ELO Rankings</a>\n'
            '          <a class="site-link sub-link" href="./" aria-current="page">Tournaments</a>\n'
            '          <a class="site-link sub-link" href="../win-analytics/" ',
            PAGE,
        )
        nav = PAGE[PAGE.index('<nav class="site-nav"'):PAGE.index("</nav>")]
        self.assertEqual(nav.count('aria-current="page"'), 1)
        # At the foot of Other, last, the three games under their caption,
        # in the order asked on 2026-11-28 ("the order in the minigames
        # should be edge ..., doc...., moneyball...").
        self.assertIn(
            '          <span class="site-group">Thought exercises</span>\n'
            '          <a class="site-link sub-link" href="../../edge-of-tomorrow" '
            'title="Play one civilization, and jump back to a checkpoint when a timeline goes wrong.">CIVVIS: Edge of Tomorrow</a>\n'
            '          <a class="site-link sub-link" href="../../doctor-strange" '
            'title="Branch one world into parallel timelines and simulate rival AI strategies side by side.">Doctor Strange\'s CIVVIS</a>\n'
            '          <a class="site-link sub-link" href="../../moneyball" '
            'title="Draft player strategies from their stats alone, ten turns at a time, to guide a civ to victory.">CIVVIS: Moneyball</a>\n'
            '        </div>\n'
            '      </div>\n'
            "    </nav>",
            PAGE,
        )
        self.assertIn('  .site-link[aria-current="page"],\n  .site-folder:has([aria-current="page"]) > .site-link { box-shadow: inset 0 0 0 2px #fff; }\n', PAGE)
        self.assertIn("<title>Tournaments · CIVVIS.ai</title>", PAGE)
        self.assertIn('<meta name="description" content="CIVVIS tournaments: series of games that each test a question, ', PAGE)
        # The Debugger is AI Debugger in this list again (operator
        # 2026-11-21: "AI Debugger (rename plz)", after a day as Strategy
        # Debugger and Strat Debugger), and every name stands on one line
        # ("make sure it fits on one line"): the column is as wide as
        # AUTO-TOURNEYS was, at every width, and the rule that
        # narrowed it on a phone under 380px is still gone.
        for page in (PAGE, LANDING, VIEWER):
            self.assertNotIn("Strategy Debugger", page)
            self.assertNotIn("Strat Debugger", page)
        for page in (PAGE, LANDING):
            self.assertNotIn("min-content", page)
        # The home page and the viewer list the same names in the same order
        # (2026-12-25, above), each in its own markup, with the three games
        # last.
        for page, pattern in (
            (LANDING, r'>Battle CIVVIS AI in Civ 6 ⚔️</a>'
                      r'\s*<a class="site-link" href="\.\./"[^>]*>CIVVIS</a>'
                      r'\s*<a class="site-link" href="\.\./debugger"[^>]*>AI Debugger</a>'
                      r'\s*<a class="site-link" href="\./" aria-current="page">Home</a>'
                      r'\s*<div class="site-folder">\s*<a class="site-link" href="\.\./charts/general/"[^>]*>Other</a>'
                      r'[\s\S]*?>ELO Rankings</a>\s*<a class="site-link sub-link" href="\.\./charts/tournaments/"[^>]*>Tournaments</a>'
                      r'[\s\S]*?<span class="site-group">Thought exercises</span>'
                      r'\s*<a class="site-link sub-link" href="\.\./edge-of-tomorrow"[^>]*>CIVVIS: Edge of Tomorrow</a>'
                      r'\s*<a class="site-link sub-link" href="\.\./doctor-strange"[^>]*>[^<]*</a>'
                      r'\s*<a class="site-link sub-link" href="\.\./moneyball"[^>]*>CIVVIS: Moneyball</a>'
                      r'\s*</div>\s*</div>\s*</nav>'),
            (VIEWER, r'id="civ6betalink" [^>]*>Battle CIVVIS AI\n'
                     r'<span class="sword">⚔️</span> in Civ 6 <span class="sword">⚔️</span></a>\s*'
                     r'<a class="home-link" id="watchlink" href="\./" target="_top"[^>]*>CIVVIS</a>\s*'
                     r'<a class="home-link" id="playlink" href="debugger" target="_top"[^>]*>AI Debugger</a>\s*'
                     r'<a class="home-link" id="homelink" href="/home" target="_top"[^>]*>Home</a>\s*'
                     r'<div class="home-folder" id="otherfolder">\s*'
                     r'<a class="home-link" id="otherlink" href="/charts/general" target="_top"[^>]*>Other</a>\s*'
                     r'<div class="home-menu">[\s\S]*?<a class="home-link" href="/charts/tournaments" target="_top"[^>]*>Tournaments</a>'
                     r'[\s\S]*?<span class="home-group">Thought exercises</span>\s*'
                     r'<a class="home-link" id="tomorrowlink" href="edge-of-tomorrow" target="_top"[^>]*>[^<]*</a>\s*'
                     r'<a class="home-link" id="strangelink" href="doctor-strange" target="_top"[^>]*>[^<]*</a>\s*'
                     r'<a class="home-link" id="moneyballlink" href="moneyball" target="_top"[^>]*>[^<]*</a>\s*'
                     r'</div>\s*</div>\s*</nav>'),
        ):
            self.assertRegex(page, pattern)
        for page in (PAGE, LANDING, VIEWER):
            self.assertNotIn(">Auto-Tourneys</a>", page)
            self.assertNotIn("auto-tourneys/", page)
            # Nor is it listed by the name it had from 2026-11-25 to
            # 2026-11-26, or linked at the address it had.
            self.assertNotIn(">Experiments</a>", page)
            self.assertEqual(re.findall(r'href="[./]*/?experiments/?"', page), [])
        # The viewer lists the page in the folder Other, as every page does,
        # since 2026-12-25. Its links are root-absolute as written and
        # lane-relative as published: `publish.sh` turns a root link to any
        # page the lane carries into the lane's own.
        self.assertIn('href="/charts/tournaments"', VIEWER)
        self.assertIn('href="/charts/general"', VIEWER)
        self.assertIn("""needle, replacement = f'href="/{address}"', f'href="{address}/"'""", PUBLISH)

    def test_a_tournament_links_its_result_video_on_youtube(self):
        # Operator 2026-11-21: "on our new tournaments page we are building
        # out. we can link to the youtube tournament result videos."
        self.assertEqual([t["video"] for t in self.record()["finished"] + self.record()["running"]], ["", ""])
        # A video is listed by its tournament's number, in either address
        # YouTube gives, and is carried as the watch page.
        self.videos = {"1": "https://youtu.be/an7y2IlGhU0?si=abc", "2": "https://www.youtube.com/watch?v=HgqxiWQKCqc&t=5s"}
        record = self.record()
        self.assertEqual(record["finished"][0]["video"], "https://www.youtube.com/watch?v=an7y2IlGhU0")
        self.assertEqual(record["running"][0]["video"], "https://www.youtube.com/watch?v=HgqxiWQKCqc")
        self.assertNotIn("video", record["scheduled"][0])
        # Anything that is not a YouTube video is left out, and said.
        for elsewhere in ("https://example.com/watch?v=an7y2IlGhU0", "javascript:alert(1)",
                          "http://www.youtube.com/watch?v=an7y2IlGhU0", "https://www.youtube.com/@civvis", 7):
            self.videos = {"1": elsewhere}
            said = io.StringIO()
            with contextlib.redirect_stderr(said):
                self.assertEqual(self.record()["finished"][0]["video"], "")
            self.assertIn("Tournament 1's video is not a YouTube link", said.getvalue())
        self.videos = ["not", "a", "map"]
        self.assertEqual(self.record()["finished"][0]["video"], "")
        # The page links it under the idea the tournament tests, in a tab of
        # its own, and checks the address again before it does.
        for piece in (
            'const link = el("a", "tour-video", "Result video");',
            r'if (!/^https:\/\/www\.youtube\.com\/watch\?v=[\w-]{11}$/.test(t.video || "")) return null;',
            'link.target = "_blank";',
            "const clip = video(t);",
            "if (clip) about.append(clip);",
        ):
            self.assertIn(piece, PAGE)
        # The definitions name the three videos the channel has, by number,
        # and the record made from them carries each on its own tournament.
        defined = json.loads((ROOT / "data" / "tournaments.json").read_text(encoding="utf-8"))
        self.assertEqual(defined["videos"], {
            "1": "https://www.youtube.com/watch?v=an7y2IlGhU0",
            "3": "https://www.youtube.com/watch?v=HgqxiWQKCqc",
            "4": "https://www.youtube.com/watch?v=4pQAMeV5W2Q",
        })
        for link in defined["videos"].values():
            self.assertTrue(tournaments_page.VIDEO.fullmatch(link), link)

    def test_a_tournament_has_a_short_description_on_its_title_line(self):
        # Operator 2026-11-21: "for each tournament, we should have a short
        # description. T1: Proof of concept, 10 game series. T2: Abandoned.
        # T3: 30 game series. T4: 50 game series T5: Repeat 50 game series
        # but with 2/6 CIVVIS AI Agents (2nd half no Diplo allowed). T6:
        # Benchmarking across levels: 5 games at each level (no Diplo
        # allowed). the descriptions can be on the title line. please make
        # title line bigger too."
        every = lambda record: {t["id"]: t["description"] for t in record["finished"] + record["running"] + record["scheduled"]}
        self.assertEqual(every(self.record()), {1: "", 2: "", 3: ""})
        # A description is listed by its tournament's number, as a video
        # is, whether the tournament has finished, is running or waits.
        self.descriptions = {"1": "Proof of concept", "2": "  Repeat it,\n over 5 games ", "3": "Benchmarking across levels"}
        self.assertEqual(every(self.record()), {1: "Proof of concept", 2: "Repeat it, over 5 games", 3: "Benchmarking across levels"})
        # A definition's own description is used for a number with no line,
        # and the line listed for a number is the one shown.
        spec = {"name": "n", "description": "From the definition", "conditions": "c", "start": "civvis-t6-", "series_size": 2, "match": MATCH}
        rows = [run("civvis-t6-20261121T100000Z", "win", "CIVILIZATION_ROME", 5)]
        own = lambda listed: tournaments_page.record(rows, [spec], ["Rome"], None, listed)["running"][0]["description"]
        self.assertEqual(own(None), "From the definition")
        self.assertEqual(own({"2": "Another tournament's"}), "From the definition")
        self.assertEqual(own({"1": "From the list"}), "From the list")
        # Anything that is not a few words is not a description.
        for odd in ({"1": ""}, {"1": "   "}, {"1": 7}, {"1": None}, ["not", "a", "map"]):
            self.assertEqual(own(odd), "From the definition")
        # The page writes it on the title line after the number, the same
        # line in all three lists, with the definition's name under it.
        for piece in (
            'line.append(el("span", "tour-no", "Tournament " + t.id + (t.description ? ":" : "")));',
            'if (t.description) line.append(" " + t.description);',
            'ident.append(titled(t, "h3"), el("p", "tour-name", t.name));',
            # The largest line a tournament has, the number in gold.
            "  .tour-title { margin: 0; color: #fff; font-size: 19px; font-weight: 700; line-height: 1.3; }\n"
            "  .tour-title .tour-no { color: var(--gold); }",
            "  .tour-queue .tour-title { font-size: 16px; }",
            # It is read whole on a phone: under it, not beside it, the
            # record.
            "  @media (max-width: 600px) {\n"
            "    .tour-head { display: block; }\n"
            "    .tour-figure { margin-top: 6px; text-align: left; }\n"
            "  }",
        ):
            self.assertIn(piece, PAGE)
        # One title line for all three lists, written by one function.
        self.assertEqual(PAGE.count("titled(t, "), 1)
        self.assertEqual(PAGE.count("identity(t, "), 2)   # a series in full, finished or being played, and one scheduled
        # Bigger than the lines it replaced: the 13px number in the table
        # and the 11.5px number over a 17px name in the two lists.
        for gone in ("tour-number", 'el("b", "", "Tournament " + t.id)', "td.is-name b"):
            self.assertNotIn(gone, PAGE)
        # The definitions carry the operator's descriptions, word for word,
        # and no tournament from the first to the last described is left
        # out. The benchmark, which was the seventh ("Indefinite
        # Benchmarking Tourney", 2026-11-23), is not a tournament since
        # 2026-11-25 and carries its own on its definition. Tournament 7 is
        # the one the operator scheduled on 2026-11-26.
        defined = json.loads((ROOT / "data" / "tournaments.json").read_text(encoding="utf-8"))
        self.assertEqual(defined["descriptions"], {
            "1": "Proof of concept, 10 game series",
            "2": "Abandoned",
            "3": "30 game series",
            "4": "50 game series",
            "5": "Repeat 50 game series but with 2/6 CIVVIS AI Agents (2nd half no Diplo allowed)",
            "6": "Benchmarking across levels: 5 games at each level (no Diplo allowed)",
            "7": "100 Lv 8 Deity games, no Diplo allowed",
            "8": "Level, Victory Type & ELO Benchmarking: Lv 4-8, four victory kinds, 2P duels",
            "9": "Top Non-Cheating AI Mods, wins by player",
        })
        self.assertEqual(list(defined["descriptions"]), [str(n) for n in range(1, len(defined["descriptions"]) + 1)])
        tournaments = [spec for spec in defined["tournaments"] if not spec.get("benchmark")]
        self.assertGreaterEqual(len(defined["descriptions"]), len(tournaments))

    def test_every_tournament_spells_out_its_hyperparameters(self):
        # Operator 2026-11-23: "please spell out the tourney hyperparameters
        # for each tourney clearly."
        every = lambda record: {t["id"]: t["hyperparameters"] for t in record["finished"] + record["running"] + record["scheduled"]}
        self.assertEqual(every(self.record()), {1: [], 2: [], 3: []})
        # Listed by the tournament's number, as a description is, and put in
        # the one order every tournament shares, whatever the file's order.
        # A name the list does not know follows, in the file's order.
        self.listed = {
            "1": {"Turn limit": "250", "Extra": "  last,\n  in file order ", "Games": "2", "AI level": "Lv 8 Deity"},
            "3": {"Games": "50", "Blank": "  ", "Number": 7},
        }
        self.assertEqual(every(self.record()), {
            1: [["Games", "2"], ["AI level", "Lv 8 Deity"], ["Turn limit", "250"], ["Extra", "last, in file order"]],
            2: [],
            3: [["Games", "50"]],   # scheduled, and anything not a few words left out
        })
        # A definition's own are used for a number with no line.
        spec = {"name": "n", "hyperparameters": {"Games": "From the definition"}, "conditions": "c",
                "start": "civvis-t6-", "series_size": 2, "match": MATCH}
        rows = [run("civvis-t6-20261121T100000Z", "win", "CIVILIZATION_ROME", 5)]
        own = lambda given: tournaments_page.record(rows, [spec], ["Rome"], None, None, given)["running"][0]["hyperparameters"]
        self.assertEqual(own(None), [["Games", "From the definition"]])
        self.assertEqual(own({"2": {"Games": "Another tournament's"}}), [["Games", "From the definition"]])
        self.assertEqual(own({"1": {"Games": "From the list"}}), [["Games", "From the list"]])
        for odd in ({"1": {}}, {"1": "Games: 2"}, {"1": {"Games": ""}}, ["not", "a", "map"]):
            self.assertEqual(own(odd), [["Games", "From the definition"]])
        # The definitions file spells out all thirteen for every tournament
        # begun, in the shared order, each a few words.
        defined = json.loads((ROOT / "data" / "tournaments.json").read_text(encoding="utf-8"))
        self.assertEqual(tournaments_page.HYPERPARAMETERS, (
            "Games", "AI level", "Players", "Victory types", "Civ", "Strategy", "Map", "Game speed",
            "Turn limit", "Ruleset", "Played in", "Game end", "CIVVIS agent",
        ))
        self.assertEqual(list(defined["hyperparameters"]), [str(n) for n in range(1, len(defined["hyperparameters"]) + 1)])
        tournaments = [spec for spec in defined["tournaments"] if not spec.get("benchmark")]
        self.assertGreaterEqual(len(defined["hyperparameters"]), len(tournaments) + 1)   # 4 and 5 share one
        for number, given in defined["hyperparameters"].items():
            self.assertEqual(tuple(given), tournaments_page.HYPERPARAMETERS, number)
            self.assertEqual(tournaments_page.hyperparameters(defined["hyperparameters"], int(number), {}),
                             [[name, value] for name, value in given.items()], number)
        # The benchmark's are on its definition, all thirteen, and so are
        # its third category's.
        (bench,) = [spec for spec in defined["tournaments"] if spec.get("benchmark")]
        third, duel, trio = bench["categories"]
        self.assertEqual(tuple(bench["hyperparameters"]), tournaments_page.HYPERPARAMETERS)
        self.assertEqual(tuple(third["hyperparameters"]), tournaments_page.HYPERPARAMETERS)
        self.assertEqual(tuple(duel["hyperparameters"]), tournaments_page.HYPERPARAMETERS)
        self.assertEqual(duel["match"], {"players": 2, "map": "Pangaea.lua"})
        self.assertTrue(duel["strict_victories"])
        self.assertEqual(duel["victories"], research_page.DUEL_VICTORIES)
        # T10: three civilizations on the Duel map, the same victories, apart by player count.
        self.assertEqual(tuple(trio["hyperparameters"]), tournaments_page.HYPERPARAMETERS)
        self.assertEqual(trio["match"], {"players": 3, "map": "Pangaea.lua"})
        self.assertTrue(trio["strict_victories"])
        self.assertEqual(trio["victories"], research_page.DUEL_VICTORIES)
        # What the ledger shows, spelled out where it differs from the rest.
        hp = {**defined["hyperparameters"], "benchmark": bench["hyperparameters"], "third": third["hyperparameters"]}
        # T11 (Tournament 8, operator 2026-12-04) also plays 2P Pangaea Duel games.
        self.assertEqual(hp.pop("8")["Map"],
                         "Continents, Small, 9 city-states (6P); Pangaea, Duel, 3 city-states (2P); a new map each game")
        self.assertEqual({n: hp[n]["Map"] for n in hp}, {n: "Continents, Small, 9 city-states, a new map each game" for n in hp})
        self.assertEqual({hp[n]["Game speed"] for n in hp} | {hp[n]["Turn limit"] for n in hp}, {"Online", "250"})
        self.assertIn("all but Diplomatic", hp["5"]["Victory types"])
        self.assertTrue(hp["6"]["Victory types"].startswith("All but Diplomatic"))
        self.assertIn("Hot Seat for games 1-7", hp["6"]["Played in"])
        self.assertIn("Lv 8 Deity 1 game in 2", hp["benchmark"]["AI level"])
        self.assertEqual((hp["third"]["AI level"], hp["third"]["Victory types"]),
                         ("Lv 8 Deity", "Science, Culture, Domination and Score; Diplomatic and Religious off"))
        # The page draws them in all three lists, a name and its value to a
        # line, as text.
        for piece in (
            "const hyper = (t) => {",
            'div.append(el("dt", "", name), el("dd", "", value));',
            # Under the results and closed until pressed (operator
            # 2026-11-24: "there is too much text on pages"): a press away,
            # every name and value as he asked for them.
            'const box = el("details", "tour-hyper-box");',
            'box.append(el("summary", "", "Hyperparameters"), dl);',
            "  .tour-hyper { display: grid; grid-template-columns: max-content minmax(0, 1fr);",
            "  .tour-hyper > div { display: contents; }",
            "Hyperparameters are the settings every game of a tournament was played under.",
        ):
            self.assertIn(piece, PAGE)
        self.assertEqual(PAGE.count("const settings = hyper(t);"), 2)   # a series in full, played or being played, and one scheduled

    def test_a_tournament_is_its_name_on_the_left_third_and_the_rest_on_the_right(self):
        # Operator 2026-11-22: "lets have The tournaments structure to be
        # tournament number, name, and description on the left third. and
        # everything else moved to the right two thirds."
        for piece in (
            # The left third: the title line (number and description) and
            # the definition's name, the same wherever a tournament is drawn.
            '    const identity = (t, tag) => {\n'
            '      const ident = el(tag, "tour-ident");\n'
            '      ident.append(titled(t, "h3"), el("p", "tour-name", t.name));\n'
            '      if (String(t.description).startsWith(t.name)) ident.lastChild.hidden = true;   // the title line has it already\n'
            '      return ident;\n'
            '    };',
            # Two parts side by side once the list they are in is wide
            # enough. The list is the container, so Scheduled in its own
            # column stands them one under the other, and so does a
            # tournament in the row of them, which is the container of its
            # own card.
            "container: tour / inline-size;",
            "  @container tour (min-width: 640px) {\n"
            "    .tour-split { grid-template-columns: 33.333% minmax(0, 1fr); }\n"
            "    .tour-split > .tour-ident { padding-right: 24px; }\n"
            "  }",
            'const card = el("article", "tour-card tour-split");',
            "card.append(identity(t, \"div\"), body);",
            'const item = el("li", "tour-split");',
            "item.append(identity(t, \"div\"), body);",
            "    scroll-snap-align: end; container: tour / inline-size;",
        ):
            self.assertIn(piece, PAGE)
        # A finished tournament is the same card as one being played, with
        # no games still to play and the day it ended: the table it was a
        # pair of rows in until 2026-12-09 is gone, and with it the Notes
        # line the table's notes had moved to.
        for piece in (
            "    const series = (t, over) => {",
            "body.append(head, strip(t, !over), counts(t));",
            'body.append(el("p", "tour-meta", [t.conditions, "started " + fmtStamp(t.start), over && t.end ? "ended " + fmtStamp(t.end) : "",',
            "const results = over ? [] : list(t.results);",
            "    const playing = (t) => series(t, false);",
        ):
            self.assertIn(piece, PAGE)
        for gone in ('el("tr", "is-title")', "tr.is-title", '<th scope="col">Notes</th>', '"is-note"',
                     "ident.rowSpan", "cell.colSpan", "dataset.label", 'id="tour-finished"', 'id="tour-running"', "Newest first"):
            self.assertNotIn(gone, PAGE)
        # Tournament cards still never use rank-table (only the moved #bench win-rate tables do).
        self.assertNotIn("rank-table", PAGE[PAGE.index('<div class="tour-record"'):PAGE.index('<section class="res-block tour-win-rates"')])

    def test_a_row_of_games_says_where_it_starts_and_ends(self):
        # Operator 2026-11-24: "in tourneys we should label the first game
        # and last game in the chart. just like a first and last label to
        # make the flow clear". `Drawn` below reads the labels off the page
        # as a browser draws it; these are the page's own lines, held on a
        # machine with no browser too.
        for piece in (
            # A row that starts later than the tournament's first game (an
            # indefinite one's latest 100) says which game it starts at.
            '        ended(squares[0], "first", skipped ? "Game " + (skipped + 1) : "First");\n'
            '        ended(squares[squares.length - 1], "last", "Last");',
            'square.append(el("span", "tour-end is-" + side, text));',
            # A label stands in its own square's margin, so a wrapped row
            # never parts the two.
            "  .tour-game.is-first { margin-left: var(--lead, 28px); }",
            "  .tour-game.is-last { margin-right: var(--trail, 28px); }",
            "  .tour-end.is-first { left: calc(-1 * var(--lead, 28px)); }",
            # The first square's margin is whole squares, 14px each.
            '(first ? Math.ceil((wide + 4) / 14) * 14 : Math.ceil(wide + 5)) + "px");',
        ):
            self.assertIn(piece, PAGE)
        # Everything that draws a row of games draws it through `strip`, in
        # the one card: with the games still to play, or without.
        self.assertEqual(PAGE.count("strip(t, "), 1)
        self.assertIn("body.append(head, strip(t, !over), counts(t));", PAGE)

    def test_the_page_draws_what_waits_and_one_row_of_tournaments_and_trusts_nothing_as_markup(self):
        for piece in (
            '<section class="tour-section" id="tour-scheduled" aria-labelledby="tour-scheduled-title">',
            # The tournaments, finished and being played, in one row.
            '<section class="tour-section" id="tour-tournaments" hidden aria-labelledby="tour-tournaments-title">',
            '<ol class="tour-reel" tabindex="0" aria-labelledby="tour-tournaments-title"></ol>',
            # A tournament's two dates and, after them, its two durations.
            't.wall ? "wall time " + t.wall : "", t.run ? "run time " + t.run : ""',
            # What the bare dates and the two durations mean, said once.
            "Dates are UTC, on the 24-hour clock.",
            "Wall time is from a tournament&#8217;s first game starting to its last game ending.",
            "Run time is the time its games were in play, added up, without the time between them.",
            # Two columns, the left 60% and the right 40% (operator
            # 2026-11-25: "put the experiments list on the left 60%. the
            # scheduled games & benchmark can be on the right"; 2026-11-27:
            # "move elo rankings to left side at the top. lets put the
            # tournament on the rigth"); narrower, one column.
            "  @media (min-width: 1100px) {\n"
            "    .tour-record { grid-template-columns: minmax(0, 3fr) minmax(0, 2fr); align-items: start; }\n"
            "    .tour-record > :not(.tour-main):not(.tour-side) { grid-column: 1 / -1; }\n"
            "  }",
            # The row is in the order the tournaments began, by number,
            # the ones being played after the finished ones.
            "const running = list(data.running).slice().sort(byNumber);",
            "const scheduled = list(data.scheduled);",
            "const finished = list(data.finished).slice().sort(byNumber);",
            "for (const [t, over] of [...finished.map((t) => [t, true]), ...running.map((t) => [t, false])]) {",
            # It opens at its right end, before the page is first painted,
            # and stays there until the reader moves it.
            "const end = () => { reel.scrollLeft = reel.scrollWidth; };",
            'if (typeof ResizeObserver === "function") new ResizeObserver(() => { if (!moved) end(); say(); }).observe(reel);',
            "overflow-x: auto; overflow-y: hidden; overscroll-behavior-x: contain; scroll-snap-type: x mandatory;",
            # Scheduling is adding a definition, and the page says where.
            'href="https://civvis.ai/github/blob/main/data/tournaments.json"',
            'href="https://civvis.ai/github/blob/ledger/results.jsonl"',
            # The publish check finds the page by its slot (`beta/verify.py`).
            'id="tournaments-data"',
        ):
            self.assertIn(piece, PAGE)
        for unsafe in ("innerHTML", "insertAdjacentHTML", "document.write"):
            self.assertNotIn(unsafe, PAGE)
        verify = (BETA / "verify.py").read_text(encoding="utf-8")
        self.assertIn("""    "charts/tournaments": b'id="tournaments-data"',\n""", verify)
        self.assertIn("""    "tournaments": "charts/tournaments",\n""", verify)
        self.assertIn("""    "auto-tourneys": "tournaments",\n""", verify)
        self.assertIn("""    "experiments": "tournaments",\n""", verify)
        self.assertIn("ten-player CPL (Civilization Players League) free-for-alls", PAGE)
        self.assertIn("RomanHoliday&#8217;s AI Rework", PAGE)
        self.assertIn('button.title = "Expand or hide the exact AI rules turned on, turned off, or upgraded in this tournament";', PAGE)


#: Open every kind of game under the benchmark, whose card is drawn then,
#: and wait for the page to have drawn them.
OPENED = """Promise.all([...document.querySelectorAll(".tour-kind-more")].map((kind) => new Promise((done) => {
  if (kind.open) return done();
  kind.addEventListener("toggle", () => done(), { once: true });
  kind.open = true;
})))"""

#: Read off the page as it is drawn: every row of game squares, with where
#: its squares and its two labels stand, measured from the row's own left
#: edge. `step` is how far two squares in one line are apart.
ROWS = """(() => [...document.querySelectorAll(".tour-strip")].map((row) => {
  const box = row.getBoundingClientRect();
  const squares = [...row.children].map((square) => square.getBoundingClientRect());
  const label = (side) => {
    const node = row.querySelector(".tour-end.is-" + side);
    if (!node) return null;
    const at = node.getBoundingClientRect(), square = node.parentNode;
    return { text: node.textContent, left: at.left - box.left, right: at.right - box.left, top: at.top, bottom: at.bottom,
      square: [...row.children].indexOf(square), open: square.classList.contains("is-open") };
  };
  return {
    title: row.closest(".tour-card") ? row.closest(".tour-card").querySelector(".tour-name").textContent : "",
    width: box.width,
    squares: squares.map((at) => ({ left: at.left - box.left, right: at.right - box.left, top: at.top, bottom: at.bottom })),
    lines: new Set(squares.map((at) => Math.round(at.top))).size,
    first: label("first"), last: label("last"),
    labels: row.querySelectorAll(".tour-end").length,
  };
}))()"""


#: Read off the page as it is drawn: the row of tournaments, where it has
#: been scrolled to, and each tournament in it, measured from the row's own
#: left edge.
REEL = """(() => { const section = document.getElementById("tour-tournaments"), reel = section.querySelector(".tour-reel");
  const box = reel.getBoundingClientRect(), root = document.documentElement;
  return {
    hidden: section.hidden, sub: section.querySelector("[data-sub]").textContent, at: section.querySelector("[data-at]").textContent,
    steps: [...section.querySelectorAll(".tour-reel-step")].map((step) => step.disabled),
    left: reel.scrollLeft, span: reel.scrollWidth - reel.clientWidth, width: box.width, height: box.height,
    more: reel.classList.contains("has-before"),
    slides: [...reel.children].map((slide) => { const at = slide.getBoundingClientRect(); return {
      title: slide.querySelector(".tour-title").textContent, state: slide.querySelector(".tour-state").textContent,
      running: slide.classList.contains("is-running"), left: at.left - box.left, right: at.right - box.left, height: at.height,
      squares: slide.querySelectorAll(".tour-game").length, open: slide.querySelectorAll(".tour-game.is-open").length,
      latest: slide.querySelectorAll(".tour-latest li").length, meta: slide.querySelector(".tour-meta").textContent }; }),
    page: [root.scrollWidth, root.clientWidth],
    old: ["tour-running", "tour-finished"].filter((id) => document.getElementById(id)),
    under: box.top >= document.getElementById("tour-scheduled").getBoundingClientRect().bottom,
  }; })()"""


class Drawn(unittest.TestCase):
    """The row of game squares, and the row of tournaments, drawn in a
    browser from a filled page."""

    @classmethod
    def setUpClass(cls):
        cls.stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-tournaments-"))
        cls.chrome = None
        # A series of each kind the page draws a row for. The benchmark, in
        # the left-hand column: indefinite, with more games than its row
        # draws, and its third category under it, twelve games its run
        # summaries say were played with the Diplomatic and Religious
        # victories off. Running: a tournament of a fixed size with games
        # still to play. Finished: one played out, and one that ended after a
        # single game.
        rows = [run(f"civvis-t7-2026112{1 + i // 100}T{i % 100 // 4:02d}{i % 4 * 15:02d}00Z",
                    "win" if i % 3 == 0 else "rival_victory", "CIVILIZATION_ROME", 0,
                    utc=f"2026-11-2{1 + i // 100}T{i % 100 // 4:02d}:{i % 4 * 15 + 10:02d}:00Z") for i in range(240)]
        third = [run(f"civvis-t7-20261124T{i:02d}0000Z", "win" if i == 5 else "defeat", "CIVILIZATION_ROME", 0,
                     utc=f"2026-11-24T{i:02d}:40:00Z") for i in range(12)]
        off = {row["tag"]: {"diplomatic": False, "religious": False} for row in third}
        bench = tournaments_page.record(rows + third, [
            {"name": "Bench", "benchmark": True, "conditions": "c", "start": "civvis-t7-",
             "end": "civvis-t8-", "indefinite": True, "match": MATCH, "victories": {"religious": True}, "categories": [
                 {"name": "Third", "description": "Lv 8 Deity, Diplomatic and Religious off",
                  "conditions": "c", "start": "civvis-t7-20261124T000000Z", "end": "civvis-t8-", "indefinite": True,
                  "match": MATCH, "victories": {"diplomatic": False, "religious": False}},
             ]},
        ], ["Rome"], switches=lambda tags: {tag: off[tag] for tag in tags if tag in off},
            # Two of the category's twelve were against an AI mod.
            modding=lambda tags: {row["tag"]: ["rhai"] for row in third[:2]})
        record = TournamentsPage().record()
        single = copy.deepcopy(record["finished"][0])
        single.update(name="One game", results=single["results"][:1], games=1, wins=1, losses=0)
        record["benchmark"] = bench["benchmark"]
        record["categories"] = bench["categories"]
        record["kinds"] = bench["kinds"]
        record["finished"] = record["finished"] + [single]
        cls.record = record
        bench_slot = {
            "to": "2026-12-13 12:00Z", "days": [2, 7, 30, None], "games": 40,
            "rungs": {"8": "Deity", "7": "Immortal", "6": "Emperor", "5": "King", "4": "Prince"},
            "tables": {
                name: {"games": 10, "levels": [
                    {"level": level, "windows": [{"days": d, "games": 6, "wins": 3} for d in (2, 7, 30, None)]}
                    for level in (8, 7, 6, 5, 4)
                ]}
                for name in ("on", "off", "religion_off", "duel")
            },
        }
        page = cls.stage / "index.html"
        filled_page = elo_page.fill(tournaments_page.fill(PAGE, record), elo_record())
        filled_page = page_slot.fill(home_rankings.BENCHMARK_SLOT, filled_page, bench_slot)
        page.write_text(filled_page, encoding="utf-8")
        cls.address = page.as_uri()
        # The row of tournaments, on a page of its own: five that have
        # finished, which the record lists newest first, the third of them a
        # long one, and two being played at once.
        many = copy.deepcopy(record)
        done, live = record["finished"][0], record["running"][0]

        def numbered(base: dict, number: int, games: int | None = None) -> dict:
            view = copy.deepcopy(base)
            view.update(id=number, name=f"Idea {number}", description=f"the idea numbered {number}")
            if games:
                results = [copy.deepcopy(view["results"][i % len(view["results"])]) for i in range(games)]
                wins = sum(1 for game in results if game["won"])
                view.update(results=results, games=games, wins=wins, losses=games - wins, size=games)
            return view

        many["finished"] = [numbered(done, number, 150 if number == 3 else None) for number in (5, 4, 3, 2, 1)]
        many["running"] = [numbered(live, 6), numbered(live, 7)]
        cls.many = many
        row = cls.stage / "row.html"
        row.write_text(elo_page.fill(tournaments_page.fill(PAGE, many), elo_record()), encoding="utf-8")
        cls.row_address = row.as_uri()
        if not chrome_installed():
            return
        cls.chrome = Chrome("tournaments", "--disable-gpu", "--window-size=1500,1200")
        cls.dev = cls.chrome.dev
        cls.dev.call("Page.enable")
        cls.dev.call("Runtime.enable")

    @classmethod
    def tearDownClass(cls):
        if cls.chrome:
            cls.chrome.close()
        shutil.rmtree(cls.stage, ignore_errors=True)

    def rows(self, width: int, address: str | None = None) -> dict:
        """The page opened in a window `width` wide: its rows, by the name
        of the tournament each is of."""
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        address = address or self.address
        self.sized(width)
        drawn = "document.readyState === 'complete' && location.href === %s && !!document.querySelector('.tour-end')" % json.dumps(address)
        for attempt in range(1, 5):
            self.dev.call("Page.navigate", {"url": address})
            deadline = time.time() + 15
            while time.time() < deadline:
                try:
                    if self.dev.evaluate(drawn):
                        self.dev.evaluate(OPENED)
                        return {row["title"]: row for row in self.dev.evaluate(ROWS)}
                except Exception:  # noqa: BLE001 - the page may be between two documents
                    pass
                time.sleep(0.1)
            print(f"attempt {attempt}: the page had not drawn its rows after 15s; opening it again.")
        self.fail(f"the page never drew its rows ({self.dev.console[-5:]})")

    def sized(self, width: int) -> None:
        self.dev.call("Emulation.setDeviceMetricsOverride",
                      {"width": width, "height": 1200, "deviceScaleFactor": 1, "mobile": False})

    def row(self, width: int, still: bool = False) -> dict:
        """The page with seven tournaments opened in a window `width` wide:
        its row of them. `still` asks the page for no motion, as a reader's
        settings can, so a step is taken at once."""
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Emulation.setEmulatedMedia",
                      {"features": [{"name": "prefers-reduced-motion", "value": "reduce" if still else "no-preference"}]})
        self.addCleanup(lambda: self.dev.call("Emulation.setEmulatedMedia", {"features": []}))
        self.rows(width, self.row_address)
        return self.dev.evaluate(REEL)

    def on(self, place: str) -> dict:
        """The row, once it says it is on `place` ("6 of 7") and has come to rest.

        Each reading waits for the browser to draw. An overloaded computer
        leaves half a second and more between two frames, and a glide stands
        still there: read by the clock alone it was taken for at rest 25 px
        short (2026-12-23, about 1 step in 80), and the next frame ended it."""
        drawn = "(async () => { for (let i = 0; i < 3; i++) await new Promise((done) => requestAnimationFrame(done)); return %s; })()" % REEL.strip().rstrip(";")
        deadline, seen, last = time.time() + 8, None, None
        while time.time() < deadline:
            seen = self.dev.evaluate(drawn)
            if seen["at"] == place and last is not None and seen["left"] == last:
                return seen
            last = seen["left"]
            time.sleep(0.15)
        self.fail(f"the row never came to rest on {place}: it says {seen and seen['at']}, {seen and seen['left']} along")

    def press(self, key: str, code: int) -> None:
        for kind in ("keyDown", "keyUp"):
            self.dev.call("Input.dispatchKeyEvent", {"type": kind, "key": key, "code": key, "windowsVirtualKeyCode": code})

    def test_the_tournaments_are_one_row_that_opens_on_the_ones_being_played(self):
        # Operator 2026-12-09: "civvis tournaments shoudl scroll horizontally
        # through the tournaments. default to the ongoing tournament(s),
        # which should be on the right end of the scroll".
        for width in (1500, 1000, 390):
            drawn = self.row(width)
            where = f"at {width}px"
            self.assertFalse(drawn["hidden"], where)
            # One row where Running stood over Finished, under Scheduled.
            self.assertEqual(drawn["old"], [], where)
            self.assertTrue(drawn["under"], where)
            # The record lists the finished ones newest first; the row is
            # in the order they began, and the ones being played are last.
            self.assertEqual([slide["title"] for slide in drawn["slides"]],
                             [f"Tournament {number}: the idea numbered {number}" for number in range(1, 8)], where)
            self.assertEqual([slide["state"] for slide in drawn["slides"]], ["Finished"] * 5 + ["Being played"] * 2, where)
            self.assertEqual([slide["running"] for slide in drawn["slides"]], [False] * 5 + [True] * 2, where)
            # It opens at its right end, the last tournament being played
            # whole in it with its right edge on the row's.
            last = drawn["slides"][-1]
            self.assertGreater(drawn["span"], 0, where)
            self.assertLess(abs(drawn["left"] - drawn["span"]), 1.5, where)
            self.assertLess(abs(last["right"] - drawn["width"]), 1.5, where)
            self.assertGreaterEqual(last["left"], 0, where)
            self.assertEqual((drawn["at"], drawn["steps"], drawn["more"]), ("7 of 7", [False, True], True), where)
            self.assertEqual(drawn["sub"], "In the order they were played, the first on the left. "
                             "The agents are playing Tournament 6 and Tournament 7 now. Last game finished Nov 21, 2026, 10:55 UTC.", where)
            # The row scrolls; the page does not scroll sideways for it.
            self.assertLessEqual(drawn["page"][0], drawn["page"][1], where)
            self.assertEqual(self.dev.console, [], where)
        # A row wide enough for two (the page in one column) holds both of
        # the tournaments being played; in the right-hand column of a wide
        # window and on a phone it holds the last, and the other is a step
        # to the left.
        whole = {width: [slide["title"][:12] for slide in self.row(width)["slides"]
                         if slide["left"] >= -0.5 and slide["right"] <= self.dev.evaluate(REEL)["width"] + 0.5]
                 for width in (1500, 1000, 390)}
        self.assertEqual(whole, {1500: ["Tournament 7"], 1000: ["Tournament 6", "Tournament 7"], 390: ["Tournament 7"]})

    def test_a_finished_tournament_is_the_card_one_being_played_is(self):
        drawn = self.row(1500)
        over, live = drawn["slides"][0], drawn["slides"][-1]
        # Every game it played and none still to play; the day it ended;
        # and no list of its latest games, which its row of squares is.
        self.assertEqual((over["squares"], over["open"], over["latest"]), (2, 0, 0))
        self.assertEqual(over["meta"], "Lv 8 6P Continents Online · started Nov 21, 2026, 10:00 UTC · ended Nov 21, 2026, 10:15 UTC"
                         " · wall time 15m · run time 10m · Kept.")
        # One being played: the games still to play, outlined, and its latest.
        self.assertEqual((live["squares"], live["open"], live["latest"]), (5, 2, 3))
        self.assertNotIn("ended", live["meta"])
        self.assertEqual(drawn["slides"][2]["squares"], 150)

    def test_the_arrows_and_the_keys_step_a_tournament_at_a_time(self):
        self.row(1500, still=True)
        step = "document.querySelectorAll('#tour-tournaments .tour-reel-step')[%d].click()"
        # The arrow to the left: the tournament before, whole in the row.
        self.dev.evaluate(step % 0)
        drawn = self.on("6 of 7")
        self.assertLess(abs(drawn["slides"][5]["right"] - drawn["width"]), 1.5)
        self.assertEqual(drawn["steps"], [False, False])
        self.dev.evaluate(step % 1)
        self.assertEqual(self.on("7 of 7")["steps"], [False, True])
        # With the row in hand, the keys: Home is the first tournament, at
        # the left end, where there is nothing before it to show an edge of.
        self.dev.evaluate("document.querySelector('.tour-reel').focus()")
        self.press("Home", 36)
        drawn = self.on("1 of 7")
        self.assertEqual((drawn["left"], drawn["steps"], drawn["more"]), (0, [True, False], False))
        self.press("ArrowRight", 39)
        drawn = self.on("2 of 7")
        self.assertLess(abs(drawn["slides"][1]["right"] - drawn["width"]), 1.5)
        self.press("ArrowLeft", 37)
        self.on("1 of 7")
        self.press("End", 35)
        drawn = self.on("7 of 7")
        self.assertLess(abs(drawn["left"] - drawn["span"]), 1.5)
        self.assertEqual(self.dev.console, [])

    def test_a_step_glides_unless_the_reader_asked_for_no_motion(self):
        # Without that setting a step is a glide, and it still comes to
        # rest on a whole tournament.
        self.row(1500)
        self.dev.evaluate("document.querySelectorAll('#tour-tournaments .tour-reel-step')[0].click()")
        drawn = self.on("6 of 7")
        self.assertLess(abs(drawn["slides"][5]["right"] - drawn["width"]), 1.5)

    def test_the_row_is_as_tall_as_the_tournament_in_it(self):
        # A long tournament elsewhere in the row does not leave a short one
        # standing over empty room: the row is as tall as what is in it.
        drawn = self.row(1500, still=True)
        heights = [slide["height"] for slide in drawn["slides"]]
        room = drawn["height"] - heights[6]
        self.assertTrue(0 <= room < 40, (drawn["height"], heights))
        # The third, 150 games, is the tallest of the finished ones, and one
        # being played, with its latest games listed, is taller than a
        # finished one of as many games.
        self.assertGreater(heights[2], heights[0] + 20)
        self.assertGreater(heights[6], heights[0] + 20)
        step = "document.querySelectorAll('#tour-tournaments .tour-reel-step')[0].click()"
        for place, number in (("6 of 7", 6), ("5 of 7", 5), ("4 of 7", 4), ("3 of 7", 3)):
            self.dev.evaluate(step)
            drawn = self.on(place)
            self.assertLess(abs(drawn["height"] - (heights[number - 1] + room)), 1.5, place)
        self.assertEqual(self.dev.console, [])

    def test_the_row_stays_on_the_ones_being_played_until_the_reader_moves_it(self):
        # While the page settles (here, the window changing size) the row
        # is kept at its right end; once the reader has moved it, it is
        # left where the reader put it.
        self.row(1500, still=True)
        self.sized(1250)
        drawn = self.on("7 of 7")
        self.assertGreater(drawn["span"], 0)
        self.assertLess(abs(drawn["left"] - drawn["span"]), 1.5)
        self.dev.evaluate("document.querySelectorAll('#tour-tournaments .tour-reel-step')[0].click()")
        self.on("6 of 7")
        self.sized(1500)
        drawn = self.on("6 of 7")
        self.assertLess(abs(drawn["slides"][5]["right"] - drawn["width"]), 1.5)
        self.assertEqual(self.dev.console, [])

    def test_the_elo_leaderboard_is_home_s_table_at_the_top_of_the_left_column(self):
        # The first thing in the left column, level with Scheduled at the
        # top of the right, over the benchmark; its table drawn, Home's
        # scoreboard (operator 2026-12-13: "change the elo table in
        # tournaments to be a copy of the elo table on home/";
        # `beta/elo_table_test.py` holds what it says).
        self.rows(1500)
        drawn = self.dev.evaluate("""(() => { const card = document.getElementById('tour-elo');
          const box = id => document.getElementById(id).getBoundingClientRect();
          const record = box('tour-record'), elo = box('tour-elo');
          const pane = card.querySelector('.fair-elo-scroll'), block = card.querySelector('.fair-elo'), head = card.querySelector('.tour-elo-head');
          return {hidden: card.hidden, tables: card.querySelectorAll('table').length,
            names: [...card.querySelectorAll('tbody tr')].map(row => row.children[1].firstChild.textContent.trim()),
            widths: [...card.querySelectorAll('tbody tr')].map(row => row.children.length),
            title: card.querySelector('[data-fair-title]').textContent, scale: card.querySelector('[data-fair-scale]').textContent,
            sorted: [...card.querySelectorAll('thead [aria-sort]')].map(h => h.dataset.fairCol),
            cheat: [...card.querySelectorAll('tbody td.is-cheat')].map(cell => cell.textContent),
            unsure: [...card.querySelectorAll('tbody td.is-value small.is-unsure')].map(s => s.textContent),
            fits: [pane.scrollWidth <= pane.clientWidth, card.scrollWidth <= card.clientWidth + 1,
              block.getBoundingClientRect().right <= elo.right, head.getBoundingClientRect().bottom <= block.getBoundingClientRect().top],
            more: [...head.querySelectorAll('a')].map(a => [a.textContent, a.getAttribute('href')]),
            top: [Math.abs(elo.top - box('tour-scheduled').top) <= 1, elo.left === record.left && elo.right < box('tour-scheduled').left,
              elo.bottom <= box('tour-benchmark').top || box('tour-benchmark').height === 0, box('tour-scheduled').bottom <= box('tour-tournaments').top || box('tour-tournaments').height === 0]}; })()""")
        self.assertFalse(drawn["hidden"])
        self.assertEqual(drawn["top"], [True, True, True, True])
        # As Home's opens: the players given no bonus, ranked by 6P
        # Continents with the Diplomatic victory off, each saying "(none)"
        # on the Scale of Cheating, and a margin over 200 marked.
        self.assertEqual((drawn["title"], drawn["scale"], drawn["sorted"]),
                         ("ELO Leaderboard: Civ 6 no-cheat AI", "Firaxis play · Scale of Cheating: no stars", ["continents6_no_diplo"]))
        self.assertEqual(drawn["names"][:3], ["Lv 4 (Prince) CIVVIS LeapOfFaith Religion", "Lv 4 (Prince) CIVVIS MoonshotFactory Science", "Lv 4 (Prince) Firaxis"])
        self.assertEqual(set(drawn["cheat"]), {"(none)"})
        self.assertEqual(drawn["unsure"], ["±240", "±240"])
        self.assertEqual(drawn["more"], [
            ["Elo over time", "../elo-rankings/#elo-over-time"],
            ["Play in Civ VI →", "../../battle-civvis-ai-in-civ-6/"],
        ])
        # One table: every row runs from the player and the scale through
        # the four kinds of game, a column each, and in this column's width
        # the four stand side by side: nothing scrolls, and nothing spills
        # out of the card.
        self.assertEqual(drawn["tables"], 1)
        self.assertEqual(set(drawn["widths"]), {3 + 4})
        self.assertEqual(drawn["fits"], [True, True, True, True])
        self.assertEqual(self.dev.console, [])

    def test_the_elo_leaderboard_s_four_columns_fit_the_left_column_on_a_laptop(self):
        # The left column is narrower than Home's page gives the table,
        # 690px of card in a 1280px window, so there a column's name takes
        # more lines and the cells a little less padding (the scoreboard's
        # own rules, `fair-elo`): the four kinds of game are all in sight
        # with nothing to scroll, in two columns and in one. A 1100px window
        # gives it 576px, and a phone 322: until 2026-12-22 both scrolled.
        for width in (1500, 1280, 1100, 1000, 768, 390, 360):
            with self.subTest(width=width):
                self.rows(width)
                fits = self.dev.evaluate("""(() => { const card = document.getElementById('tour-elo'), pane = card.querySelector('.fair-elo-scroll');
                  return [pane.scrollWidth <= pane.clientWidth, document.documentElement.scrollWidth <= innerWidth,
                    Math.round(card.querySelector('.fair-elo').getBoundingClientRect().width)]; })()""")
                self.assertEqual(fits[:2], [True, True], f"the table scrolls sideways in a card {fits[2]}px wide")
        self.assertEqual(self.dev.console, [])

    def test_a_row_of_games_is_labelled_first_and_last(self):
        # Operator 2026-11-24: "in tourneys we should label the first game
        # and last game in the chart. just like a first and last label to
        # make the flow clear".
        rows = self.rows(1500)
        self.assertEqual(sorted(rows), ["Bench", "First idea", "One game", "Second idea", "Third"])
        for name, row in rows.items():
            self.assertEqual(row["labels"], 2, name)
            self.assertEqual((row["first"]["square"], row["last"]["square"]), (0, len(row["squares"]) - 1), name)
            self.assertEqual(row["last"]["text"], "Last", name)
        # A tournament played out: its first game and its last.
        self.assertEqual((rows["First idea"]["first"]["text"], len(rows["First idea"]["squares"])), ("First", 2))
        # One still being played: "Last" is on its last game, not yet played.
        running = rows["Second idea"]
        self.assertEqual((running["first"]["text"], len(running["squares"])), ("First", 5))
        self.assertEqual((running["first"]["open"], running["last"]["open"]), (False, True))
        # One game is both.
        self.assertEqual((rows["One game"]["first"]["text"], rows["One game"]["first"]["square"],
                          rows["One game"]["last"]["square"]), ("First", 0, 0))
        # An indefinite tournament's row is its latest 100 games, so it
        # does not start at the first: it says which game it starts at.
        self.assertEqual(self.record["benchmark"]["games"], 240)
        self.assertEqual((rows["Bench"]["first"]["text"], len(rows["Bench"]["squares"])), ("Game 141", 100))
        # The benchmark's category, its twelve games from the first.
        self.assertEqual((rows["Third"]["first"]["text"], len(rows["Third"]["squares"])), ("First", 12))

    def test_the_benchmark_s_category_is_drawn_under_it_by_its_own_title(self):
        # Operator 2026-11-27: "add a third category to the tournament for lv
        # 8 deity no diplo no religion": a card of its own in the benchmark's
        # section, under the benchmark's, with no number.
        self.rows(1500)
        drawn = self.dev.evaluate("""(() => { const box = document.getElementById('tour-benchmark');
          return {hidden: box.hidden, sub: box.querySelector('[data-sub]').textContent,
            cards: [...box.querySelectorAll('.tour-card')].map((card) => [card.querySelector('.tour-title').textContent,
              card.querySelector('.tour-name').textContent, card.querySelector('.tour-rate').textContent])}; })()""")
        self.assertFalse(drawn["hidden"])
        self.assertEqual(drawn["cards"], [
            ["Benchmark", "Bench", "240 games · indefinite · 33.3% won"],
            ["Lv 8 Deity, Diplomatic and Religious off", "Third", "12 games · indefinite · 8.3% won"],
        ])
        # Under each table of win rates by level, how to read it, and how many
        # games it leaves out for having met an AI mod, where any did.
        legends = self.dev.evaluate("""[...document.querySelectorAll('#tour-benchmark .tour-bench-box')].map((box) =>
          [box.querySelector('tbody td').textContent, box.querySelector('.tour-legend').textContent.split('; ')[1]])""")
        self.assertEqual([said for _, said in legends], [
            "hover over or tap a day for its record.", "hover over or tap a day for its record. 2 games against AI mods are left out."])
        self.assertTrue(legends[1][0].startswith("10% 1–9"), legends)
        # Under the benchmark, one chart: a head a kind of game, and under it
        # a line a period with its dates, whose games they are, and the win
        # rate at Lv 8 with its 95% range, all on one scale. Lv 8 alone,
        # because the kinds are dealt their levels in different shares.
        self.assertEqual(self.dev.evaluate("[...document.querySelectorAll('.tour-kind-of')].map((head) => head.textContent)"),
                         ["6P Continents, every victory", "6P Continents, Diplomatic and Religious off"])
        lines = self.dev.evaluate("""(() => [...document.querySelectorAll('.tour-kind')].map((line) => {
          const track = line.querySelector('.tour-kind-track').getBoundingClientRect();
          const part = (side) => { const at = line.querySelector('.tour-kind-' + side).getBoundingClientRect();
            return [(at.left - track.left) / track.width, (at.right - track.left) / track.width]; };
          return {name: line.querySelector('.tour-kind-name').textContent, said: line.querySelector('.tour-kind-rate').textContent,
            opens: line.tagName === 'SUMMARY', bar: part('bar'), range: part('range')}; }))()""")
        want = [period for kind in self.record["kinds"]["kinds"] for period in kind["periods"]]
        scale = max(10, 10 * math.ceil(max(period["range"][1] for period in want) / 10))
        self.assertEqual([line["name"] for line in lines], ["Nov 21 to Nov 23, 2026 Benchmark", "Nov 24, 2026 Benchmark"])
        self.assertEqual([line["opens"] for line in lines], [False, True])   # the benchmark's own card is over them
        for line, period in zip(lines, want):
            low, high = period["range"]
            self.assertTrue(line["said"].endswith(f"{low}–{high}% · {period['wins']}–{period['games'] - period['wins']}"), line)
            self.assertAlmostEqual(line["bar"][1], 100 * period["wins"] / period["games"] / scale, delta=0.02)
            self.assertAlmostEqual(line["range"][0], low / scale, delta=0.02)
            self.assertAlmostEqual(line["range"][1], high / scale, delta=0.02)
        # A period opens on the card of its own games.
        self.dev.evaluate(OPENED)
        self.assertEqual(self.dev.evaluate("""[...document.querySelectorAll('.tour-kind-more')].map((kind) =>
          kind.querySelector('.tour-card .tour-rate').textContent)"""), ["12 games · indefinite · 8.3% won"])
        self.assertEqual(self.dev.evaluate("document.querySelectorAll('.tour-kind-news').length"), 0)   # nothing to say
        self.assertEqual(self.dev.console, [])
        # A kind that moved by more than chance is said, in words.
        self.assertEqual(self.dev.evaluate("document.querySelectorAll('.tour-kind-out').length"), 0)   # every game is on a line
        moved = copy.deepcopy(self.record)
        moved["kinds"]["unplaced"] = [{"of": "Tournament 8", "games": 15}, {"of": "Tournament 9", "games": 1}]
        moved["kinds"]["kinds"][1].update(moved=True, periods=[
            {"of": "Benchmark", "card": None, "from": "2026-11-22", "to": "2026-12-04", "wins": 5, "games": 134, "range": [2, 8]},
            {"of": "Tournament 8", "card": 0, "from": "2026-12-04", "to": "2026-12-16", "wins": 8, "games": 53, "range": [8, 27]}])
        page = self.stage / "moved.html"
        page.write_text(elo_page.fill(tournaments_page.fill(PAGE, moved), elo_record()), encoding="utf-8")
        self.rows(1500, page.as_uri())
        self.assertEqual(self.dev.evaluate("[...document.querySelectorAll('.tour-kind-news')].map((line) => line.textContent)"),
                         ["6P Continents, Diplomatic and Religious off: up from 3.7% to 15%, more than chance would give."])
        self.assertEqual(self.dev.evaluate("[...document.querySelectorAll('.tour-kind-out')].map((line) => line.textContent)"),
                         ["15 more Lv 8 games of Tournament 8 are on no line: their records do not say which victories were allowed.",
                          "1 more Lv 8 game of Tournament 9 is on no line: its record does not say which victories were allowed."])

    def test_a_tournament_the_agents_have_left_is_paused_and_not_being_played(self):
        # An indefinite tournament has no end, so having none does not say it
        # is being played: from 2026-12-16 to 2026-12-22 the page said the
        # agents were playing Tournament 8 while every game was another's.
        self.assertFalse(tournaments_page.resting("2026-12-16T12:33", "2026-12-17T12:32:59Z"))
        self.assertTrue(tournaments_page.resting("2026-12-16T12:33", "2026-12-17T12:33:00Z"))
        self.assertFalse(tournaments_page.resting("", "2026-12-17T12:33:00Z"))   # never a guess from a line with no time
        self.assertTrue(tournaments_page.resting("2026-12-16T12:33", "2026-12-16T14:00:00Z", tournaments_page.RESTING_GAMES))
        spec = {"name": "Open", "conditions": "c", "start": "civvis-t11-", "end": "civvis-t12-", "indefinite": True, "match": MATCH}
        rows = [run("civvis-t11-20261216T100000Z", "win", "CIVILIZATION_ROME", 0, utc="2026-12-16T12:33:00Z")]
        read = lambda more: tournaments_page.record(rows + more, [spec], ["Rome"])
        # Within the day it is the games in between that say so (2026-12-23:
        # "being played now", 22 games and 12 hours after its last). Dealt in
        # turn with others, a series has fewer between two of its own.
        between = [run(f"civvis-t12-20261216T1{hour}0000Z", "win", "CIVILIZATION_ROME", 0, utc=f"2026-12-16T1{hour}:50:00Z") for hour in range(3, 8)]
        self.assertFalse(read(between[:4])["running"][0]["resting"])
        self.assertTrue(read(between)["running"][0]["resting"])
        again = run("civvis-t11-20261216T180000Z", "win", "CIVILIZATION_ROME", 0, utc="2026-12-16T18:40:00Z")
        self.assertFalse(read(between + [again])["running"][0]["resting"])
        alone = read([])
        self.assertEqual((alone["running"][0]["resting"], alone["elsewhere"]), (False, None))
        # Another series' game, a launch that never reached a board (no
        # game), and one game in two runs (counted once, by its last).
        other = [run("civvis-t12-20261222T170000Z", "rival_victory", "CIVILIZATION_ROME", 0, utc="2026-12-22T17:55:08Z"),
                 run("civvis-t12-20261222T180000Z", "unfinished", "CIVILIZATION_ROME", 0, utc="2026-12-22T18:55:00Z"),
                 run("civvis-t12-20261221T170000Z", "win", "CIVILIZATION_ROME", 0, utc="2026-12-21T17:00:00Z"),
                 run("civvis-t12-20261221T170000Z-cont1", "win", "CIVILIZATION_ROME", 0, utc="2026-12-21T18:00:00Z")]
        left = read(other)
        self.assertTrue(left["running"][0]["resting"])
        self.assertEqual(left["elsewhere"], {"games": 2, "through": "2026-12-22 17:55"})
        # Drawn: the slide says when it stopped, and the line over the row
        # what has been played since, never "now".
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        many = copy.deepcopy(self.many)
        for view in many["running"]:
            view.update(resting=True, last="2026-12-16 12:33")
        many.update(through="2026-12-16 12:33", elsewhere=left["elsewhere"])
        page = self.stage / "paused.html"
        page.write_text(elo_page.fill(tournaments_page.fill(PAGE, many), elo_record()), encoding="utf-8")
        self.rows(1500, page.as_uri())
        drawn = self.dev.evaluate(REEL)
        self.assertEqual([slide["state"] for slide in drawn["slides"]][-2:], ["Paused since Dec 16, 2026"] * 2)
        self.assertEqual(drawn["sub"], "In the order they were played, the first on the left. Last game finished Dec 16, 2026, 12:33 UTC; "
                         "2 games outside the tournaments since, through Dec 22, 2026, 17:55 UTC.")

    def test_our_mod_s_games_lead_the_page_until_the_agents_leave_them(self):
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        for resting in (False, True):
            record = copy.deepcopy(self.many)
            record["mod_test"] = {**copy.deepcopy(record["running"][-1]), "id": None, "description": "Our mod", "name": "Our mod", "resting": resting, "last": "2026-12-24 03:17"}
            page = self.stage / f"mod-{resting}.html"
            page.write_text(elo_page.fill(tournaments_page.fill(PAGE, record), elo_record()), encoding="utf-8")
            for width in (1500, 390):
                self.rows(width, page.as_uri())
                drawn = self.dev.evaluate("""(() => { const box = document.getElementById('tour-mod'), top = (id) => document.getElementById(id).getBoundingClientRect().top;
                  return {title: box.querySelector('.tour-title').textContent, sub: box.querySelector('[data-sub]').textContent, first: top('tour-mod') < Math.min(top('tour-elo'), top('tour-scheduled')),
                    last: top('tour-mod') > top('tour-tournaments'), over: document.documentElement.scrollWidth - document.documentElement.clientWidth}; })()""")
                said = "Paused; the last game finished Dec 24, 2026, 03:17 UTC" if resting else "The newest games the agents have played; the last finished Dec 24, 2026, 03:17 UTC"
                self.assertEqual(drawn, {"title": "Our mod", "sub": said + ". They count in no tournament, rating or benchmark on this page.",
                                         "first": not resting, "last": resting, "over": 0}, (resting, width))
        # A record without one draws none.
        self.rows(1500)
        self.assertTrue(self.dev.evaluate("document.getElementById('tour-mod').hidden"))

    def test_settings_open_under_the_results_and_the_row_makes_room(self):
        many = copy.deepcopy(self.many)
        many["running"][-1]["hyperparameters"] = [["Games", "Indefinite"], ["AI level", "Lv 8 Deity"]]
        page = self.stage / "settings.html"
        page.write_text(elo_page.fill(tournaments_page.fill(PAGE, many), elo_record()), encoding="utf-8")
        self.rows(1500, page.as_uri())
        drawn = self.dev.evaluate("""(async () => { const reel = document.querySelector('.tour-reel'), card = reel.lastElementChild;
          const box = card.querySelector('.tour-hyper-box'), names = box.querySelector('dl');
          const shut = [box.open, box.offsetHeight, reel.offsetHeight];
          box.querySelector('summary').click();
          // The row's height eases to its new one over 0.2 s, and starts to a frame or two after the press.
          for (let still = 0; still < 6;) {
            await new Promise((done) => requestAnimationFrame(done));
            still = reel.getAnimations().length ? 0 : still + 1;
          }
          return {shut, open: [box.open, box.offsetHeight, reel.offsetHeight], text: names.innerText,
            last: card.querySelector('.tour-body').lastElementChild === box}; })()""")
        self.assertEqual((drawn["shut"][0], drawn["open"][0]), (False, True))
        # Closed it is its one line; opened, the row grows by what it holds.
        grew = drawn["open"][1] - drawn["shut"][1]
        self.assertLess(drawn["shut"][1], 30)
        self.assertGreater(grew, 40)
        # Four heights, each rounded to a whole pixel (`offsetHeight`), so the
        # two differences may stand two pixels apart with nothing amiss. Held
        # to under two, this failed on main (run 51411569986) and twice on a
        # pull request that touched another page, each time "2 not less than 2",
        # and once at three (run 51419103817): it was read 0.2 s after the press,
        # while the row was still on its way.
        self.assertLessEqual(abs(drawn["open"][2] - drawn["shut"][2] - grew), 2)
        self.assertIn("Lv 8 Deity", drawn["text"])
        self.assertTrue(drawn["last"])
        self.assertEqual(self.dev.console, [])

    def test_a_label_has_its_room_in_the_row_and_the_squares_keep_their_columns(self):
        for width in (1500, 700, 420):
            rows = self.rows(width)
            for name, row in rows.items():
                where = f"{name} at {width}px"
                squares, first, last = row["squares"], row["first"], row["last"]
                start, end = squares[0], squares[-1]
                # Each label is in its row, on its square's line, clear of
                # the square it names by at least the gap between two.
                self.assertGreaterEqual(first["left"], -0.01, where)
                self.assertLessEqual(first["right"], start["left"] - 3, where)
                self.assertGreaterEqual(last["left"], end["right"] + 3, where)
                self.assertLessEqual(last["right"], row["width"] + 0.01, where)
                for label, square in ((first, start), (last, end)):
                    self.assertLess(abs((label["top"] + label["bottom"]) - (square["top"] + square["bottom"])) / 2, 1.5, where)
                # The first label starts the row, and takes no more room
                # than the whole squares it needs.
                self.assertLess(start["left"] - first["right"], 14 + 4, where)
                # Every square is in a column of the same grid, 14px apart,
                # in whichever line of a wrapped row it falls.
                for square in squares:
                    self.assertAlmostEqual(square["left"] / 14, round(square["left"] / 14), places=2, msg=where)
                # No square is under a label.
                for label in (first, last):
                    for square in squares:
                        apart = (square["right"] <= label["left"] or square["left"] >= label["right"]
                                 or square["bottom"] <= label["top"] or square["top"] >= label["bottom"])
                        self.assertTrue(apart, where)
            # The long row is wrapped at every one of these widths.
            self.assertGreater(rows["Bench"]["lines"], 1, width)

    def test_the_line_under_the_row_counts_the_tournaments_and_says_the_benchmark_is_apart(self):
        # It said "Every tournament so far: 736 games" on a page whose last
        # table counted "1,539 tournament games", the benchmark's with them.
        self.rows(1280)
        seen = self.dev.evaluate("""(() => ({
          line: document.querySelector(".tour-past [data-rank-note], #tour-record [data-rank-note]").textContent,
          table: document.getElementById("res-counted-tourney").textContent,
          totals: JSON.parse(document.getElementById("tournaments-data").textContent).totals,
        }))()""")
        totals = seen["totals"]
        self.assertGreater(totals["tournaments"], 1)
        self.assertEqual(seen["line"], (
            f"All {totals['tournaments']} tournaments: {totals['games']} games, {totals['wins']}–{totals['losses']} "
            f"({100 * totals['wins'] / totals['games']:.1f}% won). The benchmark’s games and those against AI mods are counted apart."))
        self.assertRegex(seen["table"], r"^[\d,]+ tournament and benchmark games against Civilization VI’s own AI")

    def test_the_firaxis_benchmark_renders_at_the_bottom_without_double_elo_border(self):
        for width in (1500, 1280, 390):
            self.rows(width)
            seen = self.dev.evaluate("""(() => {
              const bench = document.getElementById("bench");
              const record = document.getElementById("tour-record");
              const eloCard = document.querySelector("#tour-elo .fair-elo-card");
              const root = document.documentElement;
              return {
                hidden: bench.hidden,
                belowRecord: bench.getBoundingClientRect().top >= record.getBoundingClientRect().bottom - 1,
                tables: [...bench.querySelectorAll("table.res-rates")].map((t) => [t.id, t.querySelectorAll("tbody tr").length]),
                eloBorder: getComputedStyle(eloCard).borderTopWidth,
                page: [root.scrollWidth, root.clientWidth],
              }; })()""")
            self.assertFalse(seen["hidden"], width)
            self.assertTrue(seen["belowRecord"], width)
            self.assertEqual(seen["tables"], [
                ["res-rates-on", 5], ["res-rates-off", 5], ["res-rates-religion_off", 5], ["res-rates-duel", 5]
            ], width)
            self.assertEqual(seen["eloBorder"], "0px", width)
            self.assertEqual(seen["page"][0], seen["page"][1], width)
            # Each head of a column of figures ends where its figures do. The
            # first of them, "Last 2 days", began at the left as "AI level"
            # does, for it is the first of its own row.
            heads = self.dev.evaluate("""[...document.querySelectorAll("#bench table.res-rates")].flatMap((table) =>
              [...table.tHead.rows[1].cells].map((th) => getComputedStyle(th).textAlign))""")
            self.assertEqual(heads, ["right"] * 16, width)
            deity_tip = self.dev.evaluate("document.querySelector('#res-rates-on tbody tr td').title")
            self.assertIn("+40% Science/Culture/Faith, +100% Production/Gold, +4 Combat Strength, +50% unit XP", deity_tip, width)
        self.assertEqual(self.dev.console, [])

    def test_player_standings_and_self_play_lanes_have_playbook_and_bonus_tooltips(self):
        page = (ROOT / "beta" / "tournaments.html").read_text(encoding="utf-8")
        for key in ("LeapOfFaith", "CultureShock", "MoonshotFactory", "SwingVote", "SiegeTheDay", "JackOfAllTrades", "ForwardSettle", "HammerTime", "RunUpTheScore"):
            self.assertIn(f"{key}: ", page)
        self.assertIn("const playerTip = (p) =>", page)
        self.assertIn("if (tip) playerCell.title = tip;", page)
        self.assertIn("if (LANE_TIPS[lane]) th.title = LANE_TIPS[lane];", page)
        self.assertIn("STANDINGS_HEADS", page)
        self.assertIn("Civilization VI AI difficulty level tested against zero-bonus CIVVIS", page)
        self.assertIn("Victory path or strategy goal assigned to each CIVVIS seat at the start of the game", page)
        self.assertIn("RomanHoliday\\u2019s AI Rework (RHAI) v3.2.8 gives its AI extra Amenities", page)
        self.assertIn("standard RomanHoliday\\u2019s AI Rework (RHAI) builds also add +1\\u2605 extra AI-only bonuses", page)
        self.rows(1280)
        standings_heads = self.dev.evaluate(
            "[...document.querySelectorAll('.tour-bench thead th')].map((th) => [th.textContent, th.title])"
        )
        self.assertTrue(standings_heads)
        for label, tip in standings_heads:
            self.assertTrue(tip, f"missing tooltip on tournament table header {label!r}")
        lane_heads = self.dev.evaluate(
            "[...document.querySelectorAll('[data-lanes] thead th')].map((th) => [th.textContent, th.title])"
        )
        for label, tip in lane_heads:
            self.assertTrue(tip, f"missing tooltip on lane header {label!r}")
        lane_tips = self.dev.evaluate(
            "[...document.querySelectorAll('[data-lanes] tbody th')].map((th) => [th.textContent, th.title])"
        )
        if lane_tips:
            for label, tip in lane_tips:
                self.assertTrue(tip, f"missing tooltip on lane {label!r}")
        for col in ("Tournament", "Games", "Rules", "On by default", "Rules changed", "Setup", "Wall time"):
            self.assertRegex(page, rf'<th scope="col"[^>]*title="[^"]+">{re.escape(col)}</th>')
        self.assertRegex(page, r'<summary title="[^"]+">Earlier changes</summary>')
        self.assertEqual(len(re.findall(r'<th scope="col" rowspan="2" title="[^"]+">AI level</th>', page)), 4)
        self.assertIn('Know another Civ&nbsp;VI AI mod to test? <a href="../../home/?kind=feature#report"', page)


if __name__ == "__main__":
    unittest.main()
