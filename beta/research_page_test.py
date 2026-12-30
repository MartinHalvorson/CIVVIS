#!/usr/bin/env python3
"""The Research page: when each victory lands, counted off both kinds of game."""

from __future__ import annotations

import ast
import contextlib
import datetime
import io
import json
import math
import os
import pathlib
import re
import shutil
import subprocess
import tempfile
import unittest
from unittest import mock

import civs_page
import home_rankings
import interpretability_page
import research_page
from pages_draw_test import browser, opened

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
PAGE = (BETA / "research.html").read_text(encoding="utf-8")
#: Civ Analytics, where the tree of build orders stands since 2026-11-23.
CIVS = (BETA / "civs.html").read_text(encoding="utf-8")
#: ELO Rankings, the page after Win Analytics under Charts/.
ELO = (BETA / "elo.html").read_text(encoding="utf-8")
LANDING = (BETA / "landing.html").read_text(encoding="utf-8")
TOURNAMENTS = (BETA / "tournaments.html").read_text(encoding="utf-8")
VIEWER = (ROOT / "web" / "index.html").read_text(encoding="utf-8")
PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")


def run(tag: str, outcome: str, turns: int, victory: str | None = None, **more) -> dict:
    """One line of the results file, as `civ6_ladder.result_row` writes it."""
    return {
        "tag": tag,
        "game": re.sub(r"-cont\d+$", "", tag),
        "utc": "2026-11-21T10:00:00Z",
        "civ": "CIVILIZATION_ROME",
        "difficulty": "DIFFICULTY_DEITY",
        "players": 6,
        "map": "Continents.lua",
        "outcome": outcome,
        "victory": victory,
        "turns": turns,
        **more,
    }


FULL = ("GAMESPEED_ONLINE", 250)


class GamesAgainstMods(unittest.TestCase):
    """The games whose rivals played an AI mod, which stand apart."""

    RUNS = [("10", "win", "VICTORY_DIPLOMATIC", ["rhai"], []), ("11", "rival_victory", "VICTORY_TECHNOLOGY", [], ["rhai-5"]), ("12", "defeat", None, ["ai-plus"], ["ai-plus"]),
            ("13", "win", "VICTORY_CULTURE", [], []), ("14", "win", "VICTORY_CULTURE", ["rhai", "ai-plus"], []), ("15", "win", "VICTORY_CULTURE", ["civvis-fix"], [])]

    def played(self):
        rows, told = [], {}
        for hour, outcome, victory, row, summary in self.RUNS:
            tag = f"civvis-20261220T{hour}0000Z"
            rows.append(run(tag, outcome, 170, victory, **({"rival_mods": row} if row else {})))
            told[tag] = {"speed": "GAMESPEED_ONLINE", "max_turns": 250, "seat": {"victories": {"diplomatic": True, "religious": True}}, "rival_mods": summary}
        return rows, mock.patch.object(research_page, "summaries", side_effect=lambda _s, tags, fn: {tag: fn(told[tag]) for tag in tags if tag in told})

    def test_a_game_against_one_rated_mod_is_counted_by_its_row_or_its_summary(self):
        rows, summaries = self.played()
        with summaries:
            kept = research_page.against_mods(pathlib.Path("."), rows)
        # Not one against the game's own AI, two mods at once, or an unrated one.
        self.assertEqual([row["tag"][16:18] for row in kept], ["10", "11", "12"])
        self.assertFalse(any("rival_mods" in row for row in kept))
        self.assertEqual(sum("rival_mods" in row for row in rows), 4, "the rows handed in are left as they were")

    def test_the_two_sides_share_no_game(self):
        rows, summaries = self.played()
        with summaries:
            count = lambda held, **more: {level: (one["windows"]["all"]["games"], one["windows"]["all"].get("other_losses", 0), sorted(one["allowed"]))  # noqa: E731
                                          for level, one in research_page.levels_played(pathlib.Path("."), held, "{}", lambda tags: research_page.limits(pathlib.Path("."), tags) if more else research_page.unmodded_limits(pathlib.Path("."), tags), **more).items()}
            self.assertEqual(count(research_page.against_mods(pathlib.Path("."), rows), mods=True), {"8": (2, 1, ["none"])})
            self.assertEqual(count(rows), {"8": (1, 0, ["none"])})
            self.assertEqual(research_page.against_mods(pathlib.Path("."), []), [])

    def test_a_page_without_the_pick_is_not_sent_them(self):
        data = {"levels": {}, "modded_levels": {"8": {}}}
        self.assertIn("modded_levels", research_page.for_page(PAGE, data))
        self.assertNotIn("modded_levels", research_page.for_page(PAGE.replace(research_page.MODS_PICK, ""), data))


class GamesAgainstTheAI(unittest.TestCase):
    def test_a_game_counts_once_by_its_victory_and_turn(self):
        rows = [
            run("civvis-20261120T100000Z", "rival_victory", 185, "VICTORY_TECHNOLOGY"),
            run("civvis-20261120T110000Z", "win", 173, "VICTORY_DIPLOMATIC"),
            # A reloaded game: two runs, one game, ended the best way any run did.
            run("civvis-20261121T090000Z", "rival_victory", 160, "VICTORY_CULTURE"),
            run("civvis-20261121T090000Z-cont1", "win", 171, "VICTORY_RELIGIOUS"),
            # No victory, so no type and no turn: left out.
            run("civvis-20261121T100000Z", "defeat", 120),
            run("civvis-20261121T110000Z", "abandoned", 90),
            run("civvis-20261121T120000Z", "unfinished", 40),
            # Another table: left out.
            run("civvis-20261121T130000Z", "win", 150, "VICTORY_CULTURE", players=4, map="Pangaea.lua"),
            # Another level: counted, under its own level.
            run("civvis-20261121T140000Z", "win", 150, "VICTORY_CULTURE", difficulty="DIFFICULTY_PRINCE"),
            run("civvis-20261121T150000Z", "rival_victory", 201, "VICTORY_TECHNOLOGY", difficulty="DIFFICULTY_PRINCE"),
            # Two CIVVIS agents at one table (the row names both): either
            # one winning is a win there, so it is no level's game.
            run("civvis-t6-20261121T131243Z", "win", 224, "VICTORY_TECHNOLOGY", difficulty="DIFFICULTY_PRINCE",
                civ="CIVILIZATION_GREECE+CIVILIZATION_VIETNAM"),
            # A level under the page's lowest (operator 2026-11-23: "ai level
            # in charts can go from lv 4 to lv 8"): left out.
            run("civvis-20261121T153000Z", "win", 150, "VICTORY_CULTURE", difficulty="DIFFICULTY_WARLORD"),
            # A level the game does not have: left out.
            run("civvis-20261121T160000Z", "win", 150, "VICTORY_CULTURE", difficulty="DIFFICULTY_NIGHTMARE"),
            run("civvis-20261121T170000Z", "win", 150, "VICTORY_CULTURE", difficulty=None),
        ]
        levels = research_page.level_groups(rows, lambda tags: {tag: FULL for tag in tags})
        # A level per level played, lowest first, and no other.
        self.assertEqual(list(levels), [4, 8])
        self.assertEqual(len(levels[4]), 1)
        self.assertEqual(levels[4][0]["games"], 2)
        self.assertEqual(levels[4][0]["turns"], {"culture": {150: 1}, "science": {201: 1}})
        self.assertEqual(levels[4][0]["won"], {"culture": {150: 1}})
        groups = levels[8]
        self.assertEqual([g["day"] for g in groups], ["2026-11-20", "2026-11-21"])
        self.assertEqual(groups[0]["games"], 2)
        self.assertEqual(groups[0]["turns"], {"science": {185: 1}, "diplomatic": {173: 1}})
        self.assertEqual(groups[0]["won"], {"diplomatic": {173: 1}})
        self.assertEqual(groups[1]["games"], 1)
        self.assertEqual(groups[1]["turns"], {"religious": {171: 1}})

    def test_a_game_played_short_of_250_turns_is_left_out(self):
        # The Score series of 2026-11-12 to 15 ran to 170, 160 and 120 turns:
        # their Score victories at the limit would read as a spike that the
        # 250-turn game never has. A run with no summary says nothing of its
        # limit and is left out too; a longer limit is the same game to 250.
        rows = [
            run("civvis-20261113T100000Z", "rival_victory", 170, "VICTORY_SCORE"),
            run("civvis-20261113T110000Z", "rival_victory", 150, "VICTORY_TECHNOLOGY"),
            run("civvis-20261113T120000Z", "rival_victory", 190, "VICTORY_TECHNOLOGY"),
            run("civvis-20261113T130000Z", "rival_victory", 200, "VICTORY_TECHNOLOGY"),
            run("civvis-20261113T140000Z", "rival_victory", 210, "VICTORY_TECHNOLOGY"),
        ]
        known = {
            "civvis-20261113T100000Z": ("GAMESPEED_ONLINE", 170),
            "civvis-20261113T110000Z": ("GAMESPEED_STANDARD", 500),
            "civvis-20261113T130000Z": ("GAMESPEED_ONLINE", 500),
            "civvis-20261113T140000Z": FULL,
        }
        asked = []
        groups = research_page.level_groups(rows, lambda tags: asked.extend(tags) or known)[8]
        self.assertEqual(groups[0]["turns"], {"science": {200: 1, 210: 1}})
        # One lookup for every game that ended in a victory.
        self.assertEqual(sorted(asked), sorted(row["tag"] for row in rows))

    def test_the_turn_limits_come_from_the_run_summaries_on_the_ledger(self):
        with tempfile.TemporaryDirectory() as scratch:
            repo = pathlib.Path(scratch)
            git = lambda *args: subprocess.run(["git", "-C", scratch, *args], check=True, capture_output=True, text=True)
            git("init", "-q")
            for tag, summary in (
                ("civvis-a", {"speed": "GAMESPEED_ONLINE", "max_turns": 250, "outcome": {"turn": 190}}),
                ("civvis-b-cont1", {"speed": "GAMESPEED_ONLINE", "max_turns": 170}),
            ):
                (repo / "runs" / tag).mkdir(parents=True)
                (repo / "runs" / tag / "summary.json").write_text(json.dumps(summary), encoding="utf-8")
            (repo / "runs" / "civvis-c").mkdir()
            (repo / "runs" / "civvis-c" / "summary.json").write_text("not json", encoding="utf-8")
            git("add", "-A")
            git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "ledger")
            git("update-ref", "refs/remotes/origin/ledger", "HEAD")
            found = research_page.limits(repo, ["civvis-a", "civvis-missing", "civvis-b-cont1", "civvis-c"])
            self.assertEqual(found, {"civvis-a": FULL, "civvis-b-cont1": ("GAMESPEED_ONLINE", 170)})
            self.assertEqual(research_page.limits(repo / "nowhere", ["civvis-a"]), {})

    def ledger(self, scratch: str, rows: list[dict], more: dict | None = None) -> pathlib.Path:
        """A clone whose ledger holds these result lines, every run played to
        the full length. `more` is what else a run's summary says, by tag."""
        repo = pathlib.Path(scratch)
        git = lambda *args: subprocess.run(["git", "-C", scratch, *args], check=True, capture_output=True, text=True)
        git("init", "-q")
        (repo / "results.jsonl").write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")
        for row in rows:
            (repo / "runs" / row["tag"]).mkdir(parents=True)
            summary = {"speed": "GAMESPEED_ONLINE", "max_turns": 250, **(more or {}).get(row["tag"], {})}
            (repo / "runs" / row["tag"] / "summary.json").write_text(json.dumps(summary), encoding="utf-8")
        git("add", "-A")
        git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "ledger")
        git("update-ref", "refs/remotes/origin/ledger", "HEAD")
        return repo

    def test_the_record_holds_a_kind_per_level_and_opens_on_deity(self):
        # Operator 2026-11-21: "an option to select by level too. so i could
        # for example go to level 4 and see the win rate of civvis against
        # level 4. broken down by victor type and timeline."
        rows = [
            run("civvis-20261120T100000Z", "rival_victory", 185, "VICTORY_TECHNOLOGY"),
            run("civvis-20261120T110000Z", "win", 173, "VICTORY_DIPLOMATIC"),
            run("civvis-t6-20261121T210000Z", "win", 224, "VICTORY_TECHNOLOGY", difficulty="DIFFICULTY_PRINCE"),
            run("civvis-t6-20261122T010000Z", "win", 230, "VICTORY_CULTURE", difficulty="DIFFICULTY_PRINCE"),
            run("civvis-t6-20261122T050000Z", "rival_victory", 241, "VICTORY_TECHNOLOGY", difficulty="DIFFICULTY_PRINCE"),
            run("civvis-20261101T050000Z", "rival_victory", 233, "VICTORY_TECHNOLOGY", difficulty="DIFFICULTY_KING"),
        ]
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()):
            record = research_page.research(self.ledger(scratch, rows))
        # No self-play snapshot in that clone; the games against the AI stand alone.
        self.assertIsNone(record["self_play"])
        self.assertNotIn("deity", record)
        self.assertEqual(list(record["levels"]), ["4", "5", "8"])
        self.assertEqual(record["level"], 8)
        self.assertEqual(
            [kind["name"] for kind in record["levels"].values()],
            ["CIVVIS vs Lv 4 Prince AI", "CIVVIS vs Lv 5 King AI", "CIVVIS vs Lv 8 Deity AI"],
        )
        prince = record["levels"]["4"]["windows"]
        self.assertEqual(sorted(prince), ["30", "7", "all"])
        # The win rate the page prints is these two: 2 of 3.
        week = prince["7"]
        self.assertEqual((week["from"], week["to"], week["games"]), ("2026-11-21", "2026-11-22", 3))
        self.assertEqual(sum(v["won"] for v in week["victories"].values()), 2)
        self.assertEqual(week["victories"]["science"]["won_turns"][223], 1)
        # A level's window counts back from that level's own newest game, so
        # a level last played weeks ago still has a last week.
        king = record["levels"]["5"]["windows"]["7"]
        self.assertEqual((king["from"], king["to"], king["games"]), ("2026-11-01", "2026-11-01", 1))
        # The page as written opens on the level the record opens on.
        self.assertEqual(research_page.OPENING_LEVEL, 8)
        self.assertEqual(research_page.level_name(4), "Lv 4 Prince")

    def test_without_deity_games_the_record_opens_on_the_highest_level_played(self):
        rows = [
            run("civvis-20261101T050000Z", "win", 233, "VICTORY_TECHNOLOGY", difficulty="DIFFICULTY_KING"),
            run("civvis-t6-20261121T210000Z", "win", 224, "VICTORY_TECHNOLOGY", difficulty="DIFFICULTY_PRINCE"),
        ]
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()):
            record = research_page.research(self.ledger(scratch, rows))
        self.assertEqual((list(record["levels"]), record["level"]), (["4", "5"], 5))


class TournamentWinRates(unittest.TestCase):
    """Operator 2026-11-22: "to the top of win analytics roughly, please list
    our win rate against lv 4... lv 8 deity ai in tournament games". And
    2026-11-23: "at the top of win analytics, we should have a last 1 day win
    rate col, last 3 days, last 7 days, last 30 days. this will help us track
    win rates. order the cols lv 8 down to level 4. this will be our primary
    Firaxis Civ 6 AI benchmark - win rate on each level. half the games can
    be diplo, half no diplo. we should have a table on the left the is with
    diplo excluded and a table on the right that allows diplo wins. we can
    drop the wins, losses. games (n) should be listed after each value. so
    like 100% (5) or 14% (181). at the top, we should have win rate (total
    games)". Later that day he reversed the sides: "put diplo victory allowed
    to the left of no diplo victory". And 2026-11-27: "add a third category
    to the tournament for lv 8 deity no diplo no religion. lets grind this
    hard. self improve from our mistakes."."""

    SPECS = [
        {"name": "Deity series", "start": "civvis-20261001T000000Z", "end": "civvis-t", "series_size": 2,
         "match": {"difficulty": "DIFFICULTY_DEITY", "players": 6, "map": "Continents.lua"}},
        {"name": "Level ladder", "start": "civvis-t6-20261121T204000Z", "end": "civvis-t7-", "series_size": 25,
         "match": {"players": 6, "map": "Continents.lua"}},
        {"name": "Indefinite", "start": "civvis-t7-", "end": "civvis-t8-", "indefinite": True,
         "match": {"players": 6, "map": "Continents.lua"}},
    ]
    ROWS = [
        # Before any tournament began: a verification game, not a tournament's.
        run("civvis-20260920T100000Z", "win", 200, "VICTORY_TECHNOLOGY"),
        # The Deity series: a loss on 10-20, then a game that took two runs
        # and was won by the second, which is one win.
        run("civvis-20261020T100000Z", "rival_victory", 185, "VICTORY_TECHNOLOGY"),
        run("civvis-20261117T100000Z", "abandoned", 90),
        run("civvis-20261117T100000Z-cont1", "win", 240, "VICTORY_CULTURE"),
        # An elimination and a game conceded early are losses; a launch that
        # never reached a board is not a game.
        run("civvis-20261118T100000Z", "defeat", 120),
        run("civvis-20261119T100000Z", "abandoned", 60),
        run("civvis-20261119T110000Z", "unfinished", 0),
        # A King game in the Deity series' days is not that tournament's.
        run("civvis-20261119T120000Z", "win", 230, "VICTORY_TECHNOLOGY", difficulty="DIFFICULTY_KING"),
        # A game whose summary says nothing of its Diplomatic victory.
        run("civvis-20261119T130000Z", "rival_victory", 199, "VICTORY_TECHNOLOGY"),
        # The ladder, by level, and a table of four players it does not count.
        run("civvis-t6-20261121T210000Z", "win", 224, "VICTORY_TECHNOLOGY", difficulty="DIFFICULTY_PRINCE"),
        run("civvis-t6-20261121T220000Z", "win", 230, "VICTORY_CULTURE", difficulty="DIFFICULTY_PRINCE"),
        run("civvis-t6-20261121T230000Z", "rival_victory", 241, "VICTORY_TECHNOLOGY", difficulty="DIFFICULTY_KING"),
        run("civvis-t6-20261122T010000Z", "win", 250, "VICTORY_SCORE", difficulty="DIFFICULTY_EMPEROR", players=4),
        # A level under the tables' lowest: a tournament's game, not a row.
        run("civvis-t6-20261122T020000Z", "win", 210, "VICTORY_TECHNOLOGY", difficulty="DIFFICULTY_WARLORD"),
        # The indefinite benchmark.
        run("civvis-t7-20261122T030000Z", "rival_victory", 233, "VICTORY_TECHNOLOGY", difficulty="DIFFICULTY_IMMORTAL"),
        # Its third category, the Religious victory off as well: a Deity win
        # and a Deity loss, and an Immortal game, a level that table does
        # not list.
        run("civvis-t7-20261122T033000Z", "win", 214, "VICTORY_TECHNOLOGY"),
        run("civvis-t7-20261122T034000Z", "rival_victory", 228, "VICTORY_TECHNOLOGY", difficulty="DIFFICULTY_IMMORTAL"),
        run("civvis-t7-20261122T035000Z", "rival_victory", 231, "VICTORY_CULTURE"),
        run("civvis-t7-20261122T040000Z", "rival_victory", 236, "VICTORY_CULTURE"),
    ]
    #: Each run's Diplomatic victory, as its summary says it. The game of
    #: 11-17 says it only in its first run, the one of 11-19 13:00 nowhere.
    SWITCH = {
        "civvis-20260920T100000Z": True,
        "civvis-20261020T100000Z": True,
        "civvis-20261117T100000Z": True,
        "civvis-20261118T100000Z": False,
        "civvis-20261119T100000Z": True,
        "civvis-20261119T120000Z": True,
        "civvis-t6-20261121T210000Z": False,
        "civvis-t6-20261121T220000Z": False,
        "civvis-t6-20261121T230000Z": False,
        "civvis-t6-20261122T010000Z": False,
        "civvis-t6-20261122T020000Z": False,
        "civvis-t7-20261122T030000Z": False,
        "civvis-t7-20261122T033000Z": False,
        "civvis-t7-20261122T034000Z": False,
        "civvis-t7-20261122T035000Z": False,
        "civvis-t7-20261122T040000Z": True,
    }
    #: The runs played with the Religious victory off as well.
    RELIGION_OFF = {"civvis-t7-20261122T033000Z", "civvis-t7-20261122T034000Z", "civvis-t7-20261122T035000Z"}
    #: So each run's table: its Diplomatic switch's, or the third.
    TABLES = {
        **{tag: "on" if on else "off" for tag, on in SWITCH.items()},
        **dict.fromkeys(RELIGION_OFF, "religion_off"),
    }

    def switch(self, tags: list[str]) -> dict[str, str]:
        return {tag: self.TABLES[tag] for tag in tags if tag in self.TABLES}

    def games(self) -> list[tuple]:
        return research_page.tournament_games(self.ROWS, self.SPECS, self.switch)

    def test_the_games_are_the_tournaments_finished_games_by_level_and_switch(self):
        at = lambda day, hour, minute=0: datetime.datetime(2026, int(day[:2]), int(day[3:]), hour, minute)
        self.assertEqual(
            sorted(self.games()),
            [
                (at("10-20", 10), 8, False, "on"),
                (at("11-17", 10), 8, True, "on"),
                (at("11-18", 10), 8, False, "off"),
                (at("11-19", 10), 8, False, "on"),
                (at("11-21", 21), 4, True, "off"),
                (at("11-21", 22), 4, True, "off"),
                (at("11-21", 23), 5, False, "off"),
                (at("11-22", 3), 7, False, "off"),
                (at("11-22", 3, 30), 8, True, "religion_off"),
                (at("11-22", 3, 40), 7, False, "religion_off"),
                (at("11-22", 3, 50), 8, False, "religion_off"),
                (at("11-22", 4), 8, False, "on"),
            ],
        )
        # They are the games the Tournaments page counts, level by level,
        # the same series, the same wins and losses, less the one game whose
        # summary does not say which table it stands in.
        series = home_rankings.tournament_series(self.ROWS, self.SPECS, detail=True)
        listed = [
            ending for row in series for _, ending in row["played"]
            if home_rankings.level(ending.get("difficulty")) in research_page.RATE_LEVELS
        ]
        self.assertEqual(len(listed), len(self.games()) + 1)
        self.assertEqual(sum(ending["outcome"] == "win" for ending in listed), sum(won for _, _, won, _ in self.games()))
        self.assertEqual(research_page.tournament_games(self.ROWS, [], self.switch), [])
        # The summaries are asked for once, for the run each game ended in
        # and for its first: the game of 11-17 ended in its second run.
        asked = []
        research_page.tournament_games(self.ROWS, self.SPECS, lambda tags: asked.append(tags) or {})
        self.assertEqual(len(asked), 1)
        self.assertIn("civvis-20261117T100000Z-cont1", asked[0])
        self.assertIn("civvis-20261117T100000Z", asked[0])
        self.assertEqual(len(asked[0]), len(set(asked[0])))
        # No summary read: no game in either table.
        self.assertEqual(research_page.tournament_games(self.ROWS, self.SPECS), [])

    def test_the_games_since_the_newest_counted_are_counted_whatever_their_tag(self):
        # 2026-12-23: the conductor dealt under plain tags, which no series
        # holds, and the page said "none has finished since" over 28 games.
        to = "2026-11-22 04:00Z"
        rows = [
            run("civvis-t7-20261122T040000Z", "win", 180, "VICTORY_TECHNOLOGY"),            # the newest counted
            run("civvis-20261122T050000Z", "win", 180, "VICTORY_TECHNOLOGY"),               # a mod, by its summary
            run("civvis-20261122T060000Z", "unfinished", 90),                               # resumed, and lost:
            run("civvis-20261122T060000Z-cont1", "defeat", 120),                            # one game, a mod by its first run
            run("civvis-t12-20261122T070000Z", "rival_victory", 190, "VICTORY_CULTURE", rival_mods=["rhai"]),
            run("civvis-20261122T080000Z", "unfinished", 40),                               # no result
            run("civvis-20261122T090000Z", "abandoned", 40),                                # nor here
        ]
        said = {"civvis-20261122T050000Z": research_page.MODDED, "civvis-20261122T060000Z": research_page.MODDED}
        switch = lambda tags: {tag: said[tag] for tag in tags if tag in said}
        self.assertEqual(research_page.games_since(rows, to, switch), {"games": 3, "mods": 3})
        # A game the tables leave out for another reason is a game all the same.
        rows.append(run("civvis-20261122T100000Z", "win", 150, "VICTORY_RELIGIOUS"))
        self.assertEqual(research_page.games_since(rows, to, switch), {"games": 4, "mods": 3})
        self.assertEqual(research_page.games_since(rows, "2026-11-23 00:00Z", switch), {"games": 0, "mods": 0})

    def test_a_game_against_an_ai_mod_is_in_no_table(self):
        # 2026-12-11: the scoreboard conductor deals T11 seats against RHAI
        # and Real Strategy at Deity for the ELO Rankings' mod rows. A loss
        # to a mod is no loss to Firaxis' Lv 8. The run summary names the
        # mod (the ledger's result lines did not), in the run a game ended
        # in or only in its first.
        rows = self.ROWS + [
            run("civvis-t7-20261122T050000Z", "rival_victory", 180, "VICTORY_TECHNOLOGY"),
            run("civvis-t7-20261122T060000Z", "abandoned", 90),
            run("civvis-t7-20261122T060000Z-cont1", "rival_victory", 200, "VICTORY_CULTURE"),
            # A result line that names its mod is read as well.
            run("civvis-t7-20261122T070000Z", "rival_victory", 190, "VICTORY_TECHNOLOGY", rival_mods=["rhai"]),
        ]
        said = {"civvis-t7-20261122T050000Z": research_page.MODDED,
                "civvis-t7-20261122T060000Z": research_page.MODDED,
                "civvis-t7-20261122T060000Z-cont1": "on",
                "civvis-t7-20261122T070000Z": "on"}
        switch = lambda tags: {**self.switch(tags), **{tag: said[tag] for tag in tags if tag in said}}
        self.assertEqual(sorted(research_page.tournament_games(rows, self.SPECS, switch)), sorted(self.games()))
        # Played against Firaxis' own AI the same three games are Lv 8 losses in the table.
        plain = [{key: value for key, value in row.items() if key != "rival_mods"} for row in rows]
        firaxis = lambda tags: {**self.switch(tags), **{tag: "on" for tag in tags if tag in said}}
        self.assertEqual(len(research_page.tournament_games(plain, self.SPECS, firaxis)), len(self.games()) + 3)
        # Read off the ledger: a summary naming a mod answers MODDED, one
        # naming `[]` (Firaxis' own AI) its table.
        on = {"seat": {"victories": {"diplomatic": True}}}
        more = {"civvis-t7-20261122T050000Z": {**on, "rival_mods": ["real-strategy"]},
                "civvis-t7-20261122T060000Z": {**on, "rival_mods": []}}
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()):
            source = GamesAgainstTheAI().ledger(scratch, rows, more)
            self.assertEqual(research_page.tables_of(source, sorted(more)),
                             {"civvis-t7-20261122T050000Z": research_page.MODDED, "civvis-t7-20261122T060000Z": "on"})

    def test_a_game_began_at_its_tags_stamp(self):
        began = research_page.started
        self.assertEqual(began("civvis-t7-20261123T042112Z", {}), datetime.datetime(2026, 11, 23, 4, 21, 12))
        # A tag with no stamp: the moment the ending was recorded.
        self.assertEqual(began("civvis-table-a", {"utc": "2026-11-21T10:00:00Z"}), datetime.datetime(2026, 11, 21, 10))
        self.assertIsNone(began("civvis-table-a", {}))
        self.assertIsNone(began("civvis-20261340T000000Z", {}))

    def test_a_summary_says_whether_the_diplomatic_victory_was_on(self):
        said = research_page.diplomatic
        # A single-player game reports its own switches once the board is up.
        self.assertIs(said({"seat": {"victories": {"diplomatic": False, "culture": True}}}), False)
        self.assertIs(said({"seat": {"victories": {"diplomatic": True}}}), True)
        # A hotseat table names what it was asked to switch off.
        self.assertIs(said({"victories_off": ["VICTORY_DIPLOMATIC"], "seat": {}}), False)
        self.assertIs(said({"victories_off": ["VICTORY_RELIGIOUS"]}), True)
        self.assertIs(said({"victories_off": []}), True)
        # Neither: not known, which is not "on".
        for summary in ({}, {"seat": None}, {"seat": {}}, {"seat": {"victories": {}}}, {"seat": {"victories": {"diplomatic": "no"}}}):
            self.assertIsNone(said(summary), summary)

    def test_a_summary_says_which_table_its_game_stands_in(self):
        # The Religious switch is read as the Diplomatic one is: the game's
        # own report, or what a hotseat table was asked to switch off.
        self.assertIs(research_page.religious({"seat": {"victories": {"diplomatic": False, "religious": False}}}), False)
        self.assertIs(research_page.religious({"seat": {"victories": {"religious": True}}}), True)
        self.assertIs(research_page.religious({"victories_off": ["VICTORY_DIPLOMATIC", "VICTORY_RELIGIOUS"]}), False)
        self.assertIs(research_page.religious({"victories_off": ["VICTORY_DIPLOMATIC"]}), True)
        self.assertIsNone(research_page.religious({"seat": {"victories": {"diplomatic": False}}}))
        table = research_page.rate_table
        seat = lambda **on: {"seat": {"victories": on}}  # noqa: E731
        self.assertEqual(table(seat(diplomatic=True, religious=True)), "on")
        self.assertEqual(table(seat(diplomatic=False, religious=True)), "off")
        # Both off: the third table, and never the Diplo Off one.
        self.assertEqual(table(seat(diplomatic=False, religious=False)), "religion_off")
        self.assertEqual(table({"victories_off": ["VICTORY_DIPLOMATIC", "VICTORY_RELIGIOUS"]}), "religion_off")
        self.assertEqual(table({"victories_off": ["VICTORY_DIPLOMATIC"]}), "off")
        # A summary silent on the Religious victory: a game with it on, as
        # every game was before the third table.
        self.assertEqual(table(seat(diplomatic=False)), "off")
        self.assertEqual(table(seat(diplomatic=True)), "on")
        # Only the Religious victory off: no table lists such a game; and
        # nothing said of the Diplomatic victory, no table either.
        self.assertIsNone(table(seat(diplomatic=True, religious=False)))
        self.assertIsNone(table(seat(religious=False)))
        self.assertIsNone(table({}))

    def test_the_tables_list_their_levels_in_every_window(self):
        self.assertEqual(research_page.RATE_LEVELS, [8, 7, 6, 5, 4])
        # The last 2, 7 and 30 days and every game (operator 2026-12-11:
        # "lets change last 30 days on our win rate tables to 'All'", then
        # "lets change win rate table cols to 2 days, 7 days, 30 days, all").
        self.assertEqual(research_page.RATE_DAYS, [2, 7, 30, None])
        self.assertEqual(research_page.RATE_TABLES, [("on", [8, 7, 6, 5, 4]), ("off", [8, 7, 6, 5, 4]), ("religion_off", [8, 7, 6, 5, 4]), ("duel", [8, 7, 6, 5, 4])])
        rates = research_page.win_rates(self.games())
        self.assertEqual(list(rates), ["to", "days", "games", "tables"])
        # Every window but All counts back from the newest tournament game in
        # either table, the Deity loss begun 11-22 04:00.
        self.assertEqual((rates["to"], rates["days"]), ("2026-11-22 04:00Z", [2, 7, 30, None]))
        self.assertEqual(list(rates["tables"]), ["on", "off", "religion_off", "duel"])
        cells = lambda table, level: [
            (w["days"], w["games"], w["wins"])
            for row in rates["tables"][table]["levels"] if row["level"] == level
            for w in row["windows"]
        ]
        for name in ("on", "off", "religion_off", "duel"):
            self.assertEqual([row["level"] for row in rates["tables"][name]["levels"]], [8, 7, 6, 5, 4])
        # Diplomatic off: the ladder's and the benchmark's games are in the
        # last two days, the Deity elimination of 11-18 only from the last
        # week on. None of the games with the Religious victory off is among
        # them.
        self.assertEqual(cells("off", 8), [(2, 0, 0), (7, 1, 0), (30, 1, 0), (None, 1, 0)])
        self.assertEqual(cells("off", 7), [(2, 1, 0), (7, 1, 0), (30, 1, 0), (None, 1, 0)])
        # A level nobody has played is still a row.
        self.assertEqual(cells("off", 6), [(2, 0, 0), (7, 0, 0), (30, 0, 0), (None, 0, 0)])
        self.assertEqual(cells("off", 5), [(2, 1, 0), (7, 1, 0), (30, 1, 0), (None, 1, 0)])
        self.assertEqual(cells("off", 4), [(2, 2, 2), (7, 2, 2), (30, 2, 2), (None, 2, 2)])
        # Diplomatic on: the newest game in the last two days; the game
        # conceded on 11-19 (two days and 18 hours back) and the win of
        # 11-17 from the last week on; the loss of 10-20, more than 30 days
        # back, only in All.
        self.assertEqual(cells("on", 8), [(2, 1, 0), (7, 3, 1), (30, 3, 1), (None, 4, 1)])
        for level in (7, 6, 5, 4):
            self.assertEqual(cells("on", level), [(2, 0, 0), (7, 0, 0), (30, 0, 0), (None, 0, 0)])
        # The Religious victory off as well: the Deity win and loss, the
        # Immortal loss, and Lv 6/5/4 rows all present.
        self.assertEqual(cells("religion_off", 8), [(2, 2, 1), (7, 2, 1), (30, 2, 1), (None, 2, 1)])
        self.assertEqual(cells("religion_off", 7), [(2, 1, 0), (7, 1, 0), (30, 1, 0), (None, 1, 0)])
        for level in (6, 5, 4):
            self.assertEqual(cells("religion_off", level), [(2, 0, 0), (7, 0, 0), (30, 0, 0), (None, 0, 0)])
        # A table's games, and the record's, are what the widest window,
        # All, holds: the 10-20 loss too.
        self.assertEqual(
            (rates["tables"]["off"]["games"], rates["tables"]["on"]["games"], rates["tables"]["religion_off"]["games"], rates["games"]),
            (5, 4, 3, 12),
        )
        self.assertIsNone(research_page.win_rates([]))
        # A game at a level under Prince (or an unlisted table) counts for
        # nothing, not even the newest moment every window is measured back from.
        self.assertIsNone(research_page.win_rates([(datetime.datetime(2026, 11, 27, 7), 3, True, "religion_off")]))
        later = research_page.win_rates(self.games() + [(datetime.datetime(2026, 11, 27, 7), 3, True, "religion_off")])
        self.assertEqual(later, rates)
        # Lv 5 and Lv 4 religion_off games now count and advance `to`.
        lv5 = research_page.win_rates(self.games() + [(datetime.datetime(2026, 11, 27, 7), 5, True, "religion_off")])
        self.assertEqual(lv5["to"], "2026-11-27 07:00Z")
        self.assertEqual(lv5["tables"]["religion_off"]["games"], 4)

    def test_duel_requires_native_pangaea_online_and_all_six_switches(self):
        seat = {"players": 2, "size": "MAPSIZE_DUEL", "map": "Pangaea.lua",
                "speed": "GAMESPEED_ONLINE", "victories": research_page.DUEL_VICTORIES}
        self.assertEqual(research_page.rate_table({"seat": seat}), "duel")
        for field, drift in [
            ("map", "Continents.lua"), ("speed", "GAMESPEED_STANDARD"),
            ("size", "MAPSIZE_TINY"), ("victories", {"diplomatic": False}),
            ("victories", dict(seat["victories"], culture=True)),
            ("victories", dict(seat["victories"], score=False)),
        ]:
            with self.subTest(field=field, drift=drift):
                self.assertIsNone(research_page.rate_table({"seat": dict(seat, **{field: drift})}))

    def test_all_single_seat_firaxis_tournaments_and_unlisted_series_count(self):
        # Operator 2026-12-14: "Update Firaxis Civ 6 AI benchmark: win rate by
        # level with all the latest games. Appears to be missing many."
        # Every single-seat tournament definition (T1–T11) plus unmodded T12
        # and future unlisted `civvis-t<N>-` series counts, while multi-CIVVIS
        # (`by_player` / `+` in civ), modded seats, and plain non-tournament
        # runs (such as A/B screen experiments) stay out.
        first_duel = "civvis-20261201T034551Z"
        second_duel = "civvis-t9-20261201T050000Z"
        plain_screen = "civvis-20261201T050000Z"
        bench = "civvis-t7-20261201T051000Z"
        t8 = "civvis-t8-20261201T052000Z"
        t12_stock = "civvis-t12-20261208T053000Z"
        t12_mod = "civvis-t12-20261208T054000Z"
        t13_multi = "civvis-t13-20261210T055000Z"
        t14_future = "civvis-t14-20261215T060000Z"
        duel = {"players": 2, "map": "Pangaea.lua"}
        six = {"players": 6, "map": "Continents.lua"}
        rows = [
            run(first_duel, "rival_victory", 250, difficulty="DIFFICULTY_DEITY", **duel),
            run(second_duel, "win", 100, difficulty="DIFFICULTY_PRINCE", **duel),
            run(plain_screen, "win", 100, difficulty="DIFFICULTY_PRINCE", **duel),
            run(bench, "win", 150, difficulty="DIFFICULTY_DEITY", **six),
            run(t8, "win", 150, difficulty="DIFFICULTY_DEITY", **six),
            run(t12_stock, "win", 150, difficulty="DIFFICULTY_KING", **six),
            run(t12_mod, "rival_victory", 150, difficulty="DIFFICULTY_DEITY", **six),
            run(t13_multi, "win", 150, difficulty="DIFFICULTY_PRINCE", **six),
            run(t14_future, "win", 150, difficulty="DIFFICULTY_PRINCE", **six),
        ]
        classes = {first_duel: "duel", second_duel: "duel", plain_screen: "duel",
                   bench: "on", t8: "off", t12_stock: "religion_off",
                   t12_mod: research_page.MODDED, t13_multi: "on", t14_future: "religion_off"}
        with mock.patch.object(research_page, "tables_of", side_effect=lambda _, tags: {
            tag: classes[tag] for tag in tags
        }):
            rates = research_page.tournament_rates(ROOT, rows)
            tables = rates["tables"]
        self.assertEqual(rates["to"], "2026-12-15 06:00Z")
        self.assertEqual([tables[name]["games"] for name in ("on", "off", "religion_off", "duel")],
                         [1, 1, 2, 2])
        self.assertEqual([row["level"] for row in tables["duel"]["levels"]], [8, 7, 6, 5, 4])
        self.assertEqual(tables["duel"]["levels"][-1]["windows"][-1]["wins"], 1)
        self.assertEqual(tables["religion_off"]["levels"][-2]["windows"][-1]["wins"], 1)
        self.assertEqual(tables["religion_off"]["levels"][-1]["windows"][-1]["wins"], 1)

    def test_a_t11_game_counts_in_the_table_of_its_own_category(self):
        # Operator 2026-12-05: "games from this tourney should update the
        # respective cateorgy for our elo scoring and win rates", broadened
        # 2026-12-14 so every single-seat Firaxis tournament (T1–T11) and
        # unlisted series (unmodded T12, future tags) counts across Lv 8–4.
        defined = json.loads((ROOT / research_page.TOURNAMENTS).read_text(encoding="utf-8"))["tournaments"]
        counted = research_page.rated_specs(defined)
        self.assertEqual([spec["start"] for spec in counted if not spec.get("by_player")],
                         [spec["start"] for spec in defined if not spec.get("by_player")]
                         + [spec["start"] for spec in research_page.UNLISTED_SERIES])
        self.assertFalse(any(spec.get("by_player") for spec in counted))
        # It is no second benchmark: the Tournaments page still numbers it.
        self.assertEqual(len([spec for spec in defined if spec.get("benchmark")]), 1)
        self.assertEqual(research_page.rated_specs([]), [])
        six, duel = {"players": 6, "map": "Continents.lua"}, {"players": 2, "map": "Pangaea.lua"}
        games = {
            "civvis-t7-20261204T220000Z": ("on", "DIFFICULTY_DEITY", "rival_victory", six),
            "civvis-t11-20261205T010000Z": ("on", "DIFFICULTY_DEITY", "win", six),
            "civvis-t11-20261205T020000Z": ("off", "DIFFICULTY_IMMORTAL", "win", six),
            "civvis-t11-20261205T030000Z": ("religion_off", "DIFFICULTY_DEITY", "rival_victory", six),
            "civvis-t11-20261205T040000Z": ("religion_off", "DIFFICULTY_IMMORTAL", "rival_victory", six),
            "civvis-t11-20261205T050000Z": ("religion_off", "DIFFICULTY_EMPEROR", "win", six),
            "civvis-t11-20261205T053000Z": ("religion_off", "DIFFICULTY_PRINCE", "win", six),
            "civvis-t11-20261205T060000Z": ("duel", "DIFFICULTY_DEITY", "defeat", duel),
            "civvis-t11-20261205T070000Z": ("duel", "DIFFICULTY_EMPEROR", "win", duel),
            # Earlier single-seat tournament games (T8) count too, in All and 30d.
            "civvis-t8-20261126T060000Z": ("off", "DIFFICULTY_DEITY", "win", six),
        }
        rows = [run(tag, outcome, 150, difficulty=difficulty, **table) for tag, (_, difficulty, outcome, table) in games.items()]
        with mock.patch.object(research_page, "tables_of", side_effect=lambda _, tags: {tag: games[tag][0] for tag in tags}):
            rates = research_page.tournament_rates(ROOT, rows)
        tables = rates["tables"]
        self.assertEqual(rates["to"], "2026-12-05 07:00Z")
        self.assertEqual([tables[name]["games"] for name in ("on", "off", "religion_off", "duel")], [2, 2, 4, 2])
        won = lambda name: {row["level"]: (row["windows"][0]["games"], row["windows"][0]["wins"]) for row in tables[name]["levels"]}
        # The last 2 days back from T11's newest game: the benchmark's last
        # game is inside it, and each T11 game in its own table and row.
        self.assertEqual(won("on")[8], (2, 1))
        self.assertEqual(won("off")[7], (1, 1))
        self.assertEqual(won("religion_off"), {8: (1, 0), 7: (1, 0), 6: (1, 1), 5: (0, 0), 4: (1, 1)})
        self.assertEqual((won("duel")[8], won("duel")[6]), ((1, 0), (1, 1)))

    def test_a_table_of_three_players_stands_in_no_table(self):
        # T10's three-player Pangaea games carry the duel's switches at
        # another table: no six-player cohort is theirs.
        seat = {"players": 3, "size": "MAPSIZE_DUEL", "map": "Pangaea.lua", "speed": "GAMESPEED_ONLINE",
                "victories": research_page.DUEL_VICTORIES}
        self.assertIsNone(research_page.rate_table({"seat": seat}))
        self.assertEqual(research_page.rate_table({"seat": dict(seat, players=6)}), "religion_off")
        # A seat that names no count is the six-player game it always was.
        self.assertEqual(research_page.rate_table({"seat": {"victories": {"diplomatic": False}}}), "off")

    def test_a_day_is_24_hours_back_from_the_newest_game(self):
        newest = datetime.datetime(2026, 11, 23, 4, 21, 12)
        ago = lambda **back: newest - datetime.timedelta(**back)
        games = [
            (newest, 8, True, "off"),
            (ago(days=1, hours=23, minutes=59), 8, False, "off"),
            # Two days to the second is outside the last two and inside the
            # last 7, and so on at each edge.
            (ago(days=2), 8, False, "off"),
            (ago(days=6, hours=23), 8, True, "off"),
            (ago(days=7), 8, False, "off"),
            (ago(days=29, hours=23), 8, False, "off"),
            (ago(days=30), 8, True, "off"),
            (ago(days=400), 8, False, "off"),
        ]
        deity = research_page.win_rates(games)["tables"]["off"]["levels"][0]
        self.assertEqual(deity["level"], 8)
        # All is every game, however far back.
        self.assertEqual([(w["days"], w["games"], w["wins"]) for w in deity["windows"]], [(2, 2, 1), (7, 4, 2), (30, 6, 2), (None, 8, 3)])

    def test_the_record_holds_them_off_the_ledger_and_the_definitions(self):
        said = lambda on: {"seat": {"victories": {"diplomatic": on}}}
        more = {tag: said(on) for tag, on in self.SWITCH.items()}
        for tag in self.RELIGION_OFF:
            more[tag]["seat"]["victories"]["religious"] = False
        # One of the ladder's games was a hotseat table, and so was one of
        # the third category's.
        more["civvis-t6-20261121T230000Z"] = {"victories_off": ["VICTORY_DIPLOMATIC"]}
        more["civvis-t7-20261122T035000Z"] = {"victories_off": ["VICTORY_DIPLOMATIC", "VICTORY_RELIGIOUS"]}
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()):
            source = GamesAgainstTheAI().ledger(scratch, self.ROWS, more)
            tags = [row["tag"] for row in self.ROWS] + ["civvis-missing"]
            self.assertEqual(research_page.switches(source, tags), self.SWITCH)
            self.assertEqual(research_page.tables_of(source, tags), self.TABLES)
            # No definitions in the clone: no table, and the charts' games
            # are counted as before.
            bare = research_page.research(source)
            self.assertIsNone(bare["tournament_rates"])
            self.assertIn("8", bare["levels"])
            (source / "data").mkdir()
            (source / research_page.TOURNAMENTS).write_text(json.dumps({"tournaments": self.SPECS}), encoding="utf-8")
            record = research_page.research(source)
            said = io.StringIO()
            page = source / "index.html"
            page.write_text(PAGE, encoding="utf-8")
            with contextlib.redirect_stderr(said):
                self.assertEqual(research_page.main(["research_page.py", scratch, str(page)]), 0)
            written = json.loads(research_page.SLOT.search(page.read_text(encoding="utf-8"))[2])
        # With what the seat has played since the newest counted: nothing here.
        self.assertEqual(record["tournament_rates"], {**research_page.win_rates(self.games()), "since": {"games": 0, "mods": 0}})
        self.assertEqual(written["tournament_rates"], record["tournament_rates"])
        self.assertIn("12 tournament games into", said.getvalue())
        self.assertEqual(bare["levels"], record["levels"])

    def test_the_committed_definitions_are_where_the_record_reads_them(self):
        defined = json.loads((ROOT / research_page.TOURNAMENTS).read_text(encoding="utf-8"))
        self.assertTrue(defined["tournaments"])
        # The same file the Tournaments page counts its tournaments from.
        self.assertIn('path = source / "data" / "tournaments.json"', (BETA / "tournaments_page.py").read_text(encoding="utf-8"))
        self.assertEqual(research_page.TOURNAMENTS, pathlib.Path("data/tournaments.json"))


class SimulatedLevels(unittest.TestCase):
    """The simulator's levels beside the real ones: games won by the same
    strategy at the same table, on Unreviewed Gen AI Charts."""

    RECORD = {"taken": "2026-12-23", "launches": [], "games": [
        ["on", "moonshot", 8, 96, 5, 0], ["on", "holy", 8, 96, 1, 0], ["off", "moonshot", 8, 96, 4, 0], ["on", "moonshot", 5, 48, 48, 0]]}

    def test_each_strategy_s_games_stand_beside_its_simulated_ones(self):
        day = lambda n: datetime.datetime(2026, 12, 22) - datetime.timedelta(days=n)
        games = [
            (day(0), 8, True, "on", "moonshot", True), (day(1), 8, True, "on", "moonshot", False), (day(29), 8, False, "on", "moonshot", True),
            (day(30), 8, True, "on", "moonshot", True),  # out of the 30 days before the newest
            (day(2), 8, True, "on", "holy", True), (day(3), 8, True, "on", None, False),  # another aim, played by neither
            (day(2), 7, True, "on", "moonshot", False),  # a level nobody simulated
            # A table counts back from its own newest game.
            (day(40), 8, False, "off", "moonshot", False), (day(69), 8, True, "off", "moonshot", False),
            (day(0), 8, True, "religion_off", "moonshot", False),
        ]
        games = [(*game, None) for game in games]
        found = research_page.simulated_levels(self.RECORD, games)
        seat = lambda name, aim, real, sim: {"name": name, "aim": aim, "real": real, "sim": sim}
        self.assertEqual(found, {"days": 30, "taken": "2026-12-23", "tables": {
            "on": [{"level": 8, "name": "Lv 8 Deity", "seats": [
                seat("MoonshotFactory", "Science", [3, 2, 1], [96, 5, 0]), seat("LeapOfFaith", "Religious", [1, 1, 1], [96, 1, 0])]}],
            "off": [{"level": 8, "name": "Lv 8 Deity", "seats": [seat("MoonshotFactory", "Science", [2, 1, 0], [96, 4, 0])]}]}, "launches": []})
        self.assertIsNone(research_page.simulated_levels(self.RECORD, []))

    def test_a_rival_s_launch_is_the_middle_turn_of_both_tables(self):
        day = lambda n: datetime.datetime(2026, 12, 22) - datetime.timedelta(days=n)
        lost = lambda n, turn, level=8, table="on", seat="moonshot": (day(n), level, False, table, seat, False, turn)
        games = [*(lost(1, 180 + i) for i in range(6)), *(lost(1, 190 + i, table="off", seat="holy") for i in range(5)),
                 lost(31, 100), lost(1, 100, seat=None), lost(1, None),  # too old, another aim, no launch
                 *(lost(1, 200 + i, 7) for i in range(9)), *(lost(1, 200 + i, 6) for i in range(12))]
        record = {**self.RECORD, "launches": [["on", 8, [170] * 6], ["on", 7, [190] * 20], ["on", 6, [200] * 9], ["off", 8, [172] * 5]]}
        self.assertEqual(research_page.simulated_levels(record, games)["launches"],
                         [{"level": 8, "name": "Lv 8 Deity", "real": [11, 185, 181, 193], "sim": [11, 170, 170, 172]}])

    def test_a_real_game_s_strategy_is_the_aim_it_was_told(self):
        seat = {"players": 6, "victories": {"VICTORY_DIPLOMATIC": True}}
        runs = {"a": ("science", "VICTORY_DIPLOMATIC", True), "b": ("religious", "VICTORY_RELIGIOUS", False), "c": ("culture", None, True), "d": (None, None, True)}
        rows, said = [], {}
        for at, (name, (aim, by, diplo)) in enumerate(runs.items()):
            tag = f"civvis-t7-2026112{at + 1}T100000Z"
            rows.append(run(tag, "win" if by else "rival_victory", 200, by))
            said[tag] = {"victory_target": aim, "outcome": {"victory_type": by, "victory": 3}, "seat": seat, "victories_off": [] if diplo else ["VICTORY_DIPLOMATIC"]}
        # The last game is the one a rival launched in.
        said[tag]["outcome"] = {"victory_type": "VICTORY_TECHNOLOGY", "victory": 1, "won": False, "turn": 187}
        with mock.patch.object(research_page, "summaries", lambda _, tags, read: {tag: read(said[tag]) for tag in tags}), \
                mock.patch.object(research_page, "rate_table", lambda summary: "off" if summary["victories_off"] else "on"):
            games = research_page.seated_games(ROOT, rows)
        self.assertEqual(sorted((at.day, level, won, *stands) for at, level, won, *stands in games), [
            (21, 8, True, "on", "moonshot", True, None), (22, 8, True, "off", "holy", False, None), (23, 8, False, "on", None, False, None), (24, 8, False, "on", None, False, 187)])

    @staticmethod
    def game(index: int, winner: int, **more) -> dict:
        own = index % 6
        return {"index": index, "players": 6, "turns": 250, "setup": "continents6", "diplomatic": True, "rung": "deity", "challengers": [own],
                "seats": ["moonshot" if seat == own else "civ6:deity" for seat in range(6)], "rules": 517, "congress": "live", "winner": winner, "victory": "science",
                "end_turn": 170 + index, **more}

    def counted(self, *games: dict) -> dict:
        with tempfile.TemporaryDirectory() as scratch:
            log = pathlib.Path(scratch) / "log.jsonl"
            log.write_text("".join(json.dumps(game) + "\n" for game in games), encoding="utf-8")
            return research_page.count_simulated([log], "2026-12-23")

    def test_a_log_is_counted_by_table_strategy_and_level(self):
        off = {"setup": "continents6-no-diplo", "diplomatic": False}
        found = self.counted(self.game(0, 0), self.game(1, 1, victory="diplomatic"), self.game(2, 5, victory="diplomatic"), self.game(2, 5), self.game(0, 3, **off))
        self.assertEqual(found["games"], [["on", "moonshot", 8, 3, 2, 1], ["off", "moonshot", 8, 1, 0, 0]])
        # The turns a rival launched, each game once.
        self.assertEqual(found["launches"], [["on", 8, [172]], ["off", 8, [170]]])
        self.assertEqual((found["taken"], found["rules"]), ("2026-12-23", {"moonshot": 517}))
        self.assertEqual(json.loads(research_page.written_simulated(found)), found)

    def test_a_table_of_another_kind_is_refused(self):
        wrong = [self.game(0, 0, seats=["moonshot", "holy", *["civ6:deity"] * 4]), self.game(0, 0, seats=["jack", *["civ6:deity"] * 5]),
                 self.game(0, 0, rung="king"), self.game(0, 0, setup="continents6-no-diplo"), self.game(0, 0, turns=100),
                 # The bare strategy is not the live seat, which plays its rules on top.
                 self.game(0, 0, rules=0), {key: value for key, value in self.game(0, 0).items() if key != "rules"},
                 # Nor is one that sits out the World Congress.
                 {key: value for key, value in self.game(0, 0).items() if key != "congress"}]
        for game in wrong:
            with self.subTest(game=game), self.assertRaises(ValueError):
                self.counted(game)
        with self.assertRaises(ValueError):
            self.counted(self.game(0, 0), self.game(1, 1, rules=400))

    def test_the_record_holds_every_level_of_both_tables(self):
        record = json.loads((ROOT / research_page.SIMULATED).read_text(encoding="utf-8"))
        self.assertEqual([row[:3] for row in record["games"]],
                         [[table, agent, level] for table in ("on", "off") for agent in ("moonshot", "holy") for level in (8, 7, 6, 5, 4)])
        for *_, games, won, diplomatic in record["games"]:
            self.assertGreaterEqual(games, 48)
            self.assertTrue(0 <= diplomatic <= won <= games)
        self.assertEqual(sorted(record["rules"]), ["holy", "moonshot"])

    def test_only_the_page_that_draws_them_is_sent_them(self):
        data = {"levels": {}, "simulated_levels": {"days": 30}}
        self.assertNotIn("simulated_levels", research_page.for_page(PAGE, data))
        random = (BETA / "random.html").read_text(encoding="utf-8")
        self.assertEqual(research_page.for_page(random, data)["simulated_levels"], {"days": 30})


class BuildOrders(unittest.TestCase):
    """Operator 2026-11-23: "add a tree for the early build order win rates
    for deity games. meaning, when scout was built first, what percentage of
    those games won? when settler was secnod, what percentage of
    scout-settler won? a person should be able to click thourgh and see the
    win rates of all the units. we should sort the tree by win rates
    descending. so the very first thing is: the winngest first build,
    underneath the second winnest first bulid. if etierh is clicked, then the
    winninest combinations of first build second build. etc... add this chart
    to the top of win analytics"."""

    SCOUT, SLINGER, SETTLER, BUILDER = "UNIT_SCOUT", "UNIT_SLINGER", "UNIT_SETTLER", "UNIT_BUILDER"

    #: The games: a tag's stamp, how it ended, and what its capital built.
    PLAYED = [
        ("20261120T010000Z", "win", [SCOUT, SETTLER, SLINGER]),
        ("20261120T020000Z", "rival_victory", [SCOUT, SETTLER, BUILDER]),
        ("20261120T030000Z", "defeat", [SCOUT, SLINGER, SETTLER]),
        ("20261120T040000Z", "abandoned", [SCOUT, SLINGER]),
        ("20261121T050000Z", "win", [SLINGER, SCOUT, SETTLER]),
        ("20261121T060000Z", "rival_victory", [SCOUT, SLINGER, SETTLER]),
        ("20261122T070000Z", "win", [SETTLER]),
    ]

    def rows(self) -> list[dict]:
        return [run(f"civvis-{stamp}", outcome, 200) for stamp, outcome, _ in self.PLAYED]

    def known(self) -> dict[str, list[str]]:
        return {f"civvis-{stamp}": builds for stamp, _, builds in self.PLAYED}

    def test_a_game_is_a_finished_game_against_deity_with_one_agent_in_it(self):
        rows = self.rows() + [
            # Somebody stopped it: no result.
            run("civvis-20261122T080000Z", "unfinished", 40),
            # Another level, and a table of two CIVVIS agents.
            run("civvis-20261122T090000Z", "win", 200, difficulty="DIFFICULTY_KING"),
            run("civvis-20261122T100000Z", "win", 200, civ="CIVILIZATION_ROME+CIVILIZATION_KOREA"),
            # A game reloaded: one game, ended the best way a run did, its
            # first run first, where the opening is.
            run("civvis-20261122T110000Z-cont2", "win", 210),
            run("civvis-20261122T110000Z", "unfinished", 90),
            run("civvis-20261122T110000Z-cont1", "rival_victory", 200),
        ]
        games = research_page.build_games(rows)
        self.assertEqual(len(games), len(self.PLAYED) + 1)
        self.assertEqual(
            games[-1],
            ("civvis-20261122T110000Z", ["civvis-20261122T110000Z", "civvis-20261122T110000Z-cont1", "civvis-20261122T110000Z-cont2"], True, "2026-11-22"),
        )
        self.assertEqual([won for _, _, won, _ in games[:7]], [True, False, False, False, True, False, True])
        self.assertEqual(research_page.build_games(rows, level=5), [("civvis-20261122T090000Z", ["civvis-20261122T090000Z"], True, "2026-11-22")])
        self.assertEqual(research_page.BUILD_LEVEL, home_rankings.CIV6_RUNGS.index("deity") + 1)

    def test_build_games_and_level_groups_exclude_duels_short_games_and_modded_rivals(self):
        standard = run("civvis-20261122T010000Z", "win", 190, victory="VICTORY_TECHNOLOGY")
        duel = run("civvis-20261122T020000Z", "win", 90, victory="VICTORY_CONQUEST", players=2, map="Pangaea.lua")
        short = run("civvis-20261122T030000Z", "win", 100, victory="VICTORY_SCORE", max_turns=150)
        modded = run("civvis-20261122T040000Z", "win", 180, victory="VICTORY_TECHNOLOGY", rival_mods=["rhai"])
        rows = [standard, duel, short, modded]
        self.assertEqual([g[0] for g in research_page.build_games(rows)], ["civvis-20261122T010000Z"])
        levels = research_page.level_groups(rows, lambda tags: {tag: FULL for tag in tags})
        self.assertEqual(sum(g["games"] for g in levels[8]), 1)

    def test_the_tree_lists_each_build_best_win_rate_first(self):
        tree = research_page.build_orders(research_page.build_games(self.rows()), self.known())
        self.assertEqual({key: tree[key] for key in ("level", "games", "wins", "finished", "from", "to", "depth")}, {
            "level": 8, "games": 7, "wins": 3, "finished": 7, "from": "2026-11-20", "to": "2026-11-22", "depth": research_page.BUILD_DEPTH,
        })
        named = lambda nodes: [(tree["items"][node[0]], node[1], node[2]) for node in nodes]
        # The first builds: the winningest at the top, the next under it.
        first = tree["tree"]
        self.assertEqual(named(first), [("Settler", 1, 1), ("Slinger", 1, 1), ("Scout", 5, 1)])
        # One game opened with a Settler and one with a Slinger: a line of
        # one game is not opened further.
        self.assertEqual([len(node) for node in first], [4, 4, 5])
        # Every game here was begun in one week with the same victories on:
        # its par is what they all won, 3 of 7, in thousandths.
        self.assertEqual([node[3] for node in first], [429] * 3)
        # Scout first: then the Settler (1 of 2) over the Slinger (0 of 3).
        second = first[2][4]
        self.assertEqual(named(second), [("Settler", 2, 1), ("Slinger", 3, 0)])
        # Scout, Settler: the two third builds, the one that won first.
        self.assertEqual(named(second[0][4]), [("Slinger", 1, 1), ("Builder", 1, 0)])
        # Scout, Slinger: one game built nothing more, so the builds under
        # it hold two of its three games.
        self.assertEqual(named(second[1][4]), [("Settler", 2, 0)])
        self.assertEqual(tree["items"], ["Settler", "Slinger", "Scout", "Builder"])

    def test_a_build_the_capital_dropped_is_not_in_the_tree(self):
        # Operator 2026-11-26: "lets also not list the dropped in the trie
        # for Capital Build ORder". The game's builds close up over it.
        dropped = self.SCOUT + research_page.DROPPED
        played = [("a", True, [dropped, self.SETTLER, self.SLINGER]), ("b", False, [self.SETTLER, self.SLINGER]),
                  ("c", True, [dropped])]
        games = [(key, [key], won, "2026-11-20") for key, won, _ in played]
        tree = research_page.build_orders(games, {key: builds for key, _, builds in played})
        self.assertEqual(tree["tree"], [[0, 2, 1, 500, [[1, 2, 1, 500]]]])
        self.assertEqual(tree["items"], ["Settler", "Slinger"])
        # A game that dropped all it began has no opening to count.
        self.assertEqual((tree["games"], tree["finished"]), (2, 3))

    def test_a_tie_goes_to_the_build_more_games_played_then_to_its_name(self):
        played = [("a", True, [self.SCOUT]), ("b", False, [self.SCOUT]), ("c", True, [self.SLINGER]), ("d", False, [self.SLINGER]),
                  ("e", True, [self.SETTLER]), ("f", False, [self.SETTLER]), ("g", True, [self.SETTLER]), ("h", False, [self.SETTLER])]
        games = [(key, [key], won, "2026-11-20") for key, won, _ in played]
        tree = research_page.build_orders(games, {key: builds for key, _, builds in played})
        self.assertEqual([(tree["items"][node[0]], node[1], node[2]) for node in tree["tree"]], [("Settler", 4, 2), ("Scout", 2, 1), ("Slinger", 2, 1)])

    def test_an_opening_stands_out_only_past_what_luck_gives_so_many(self):
        # `(builds, games, wins)`: the games of each opening.
        def stands(*openings):
            games, known = [], {}
            for at, (builds, played, won) in enumerate(openings):
                for n in range(played):
                    key = f"{at}-{n}"
                    games.append((key, [key], n < won, "2026-11-20"))
                    known[key] = builds
            tree = research_page.build_orders(games, known)
            found = tree["stands"]
            self.assertEqual(found["least"], research_page.BUILD_STANDS)
            return found["tested"], [([tree["items"][at] for at in path], n, w) for path, n, w, _ in found["clear"]]
        scout, slinger, settler = [self.SCOUT], [self.SLINGER], [self.SETTLER]
        # 2026-12-22, near enough: the thin Settler leads the list and is not
        # compared, and Scout and Slinger are one rate.
        self.assertEqual(stands((scout, 1494, 130), (slinger, 231, 19), (settler, 18, 2)), (2, []))
        # One that wins twice as often over as many games is clear, and the
        # rest with it, below: they are what it is set against.
        self.assertEqual(stands((scout, 500, 40), (slinger, 500, 90)), (2, [(["Scout"], 500, 40), (["Slinger"], 500, 90)]))
        # A second build is compared as well, named down to it.
        tested, clear = stands((scout, 400, 20), ([self.SCOUT, self.SETTLER], 100, 30), (slinger, 500, 40))
        self.assertEqual((tested, clear[0]), (3, (["Scout", "Settler"], 100, 30)))
        # Alone it would pass at 5%; among three it is what luck gives.
        gap = stands((scout, 1000, 80), ([self.SCOUT, self.SETTLER], 60, 10), (slinger, 1000, 80))
        self.assertEqual(gap, (3, []))
        # Every game opening alike leaves nothing to set it against.
        self.assertEqual(stands((scout, 200, 20)), (0, []))

    def test_an_opening_is_read_against_the_games_it_was_played_among(self):
        def tree(*groups):
            games, known, tables, aims = [], {}, {}, {}
            for at, (day, table, builds, played, won, *aim) in enumerate(groups):
                for n in range(played):
                    key = f"{at}-{n}"
                    games.append((key, [key], n < won, day))
                    known[key], tables[key], aims[key] = builds, table, aim[0] if aim else None
            found = research_page.build_orders(games, known, tables=tables, aims=aims)
            return ({found["items"][node[0]]: tuple(node[1:4]) for node in found["tree"]},
                    {key: found["stands"][key] for key in ("tested", "apart")}, found["stands"]["clear"])
        scout, slinger = [self.SCOUT], [self.SLINGER]
        # A bad week and a good one, begun a Sunday and the Monday after it.
        # Most Scouts are the good week's and most Slingers the bad one's, and
        # in each the two won alike: over both weeks the Scout won 41% and the
        # Slinger 9%, which is 1 in 10^17, and neither is apart from its par.
        weeks = lambda table, other: [(table[0], table[1], scout, 40, 2), (table[0], table[1], slinger, 400, 20),
                                      (other[0], other[1], scout, 400, 180), (other[0], other[1], slinger, 40, 18)]
        first, stands, clear = tree(*weeks(("2026-11-15", "on"), ("2026-11-16", "on")))
        self.assertEqual(first, {"Scout": (440, 182, 414), "Slinger": (440, 38, 86)})
        self.assertEqual((stands, clear), ({"tested": 2, "apart": 0}, []))
        # So with two sets of victories in one week: with the Religious
        # victory off as well, games are won one time in sixty.
        self.assertEqual(tree(*weeks(("2026-11-16", "religion_off"), ("2026-11-16", "off"))), (first, stands, clear))
        # And with the victory the games were told to aim for.
        kinds = weeks(("2026-11-16", "off"), ("2026-11-16", "off"))
        self.assertEqual(tree(*[(*group, aim) for group, aim in zip(kinds, ("science", "science", "religious", "religious"))]), (first, stands, clear))
        self.assertNotEqual(tree(*kinds)[1], stands)
        self.assertEqual([research_page.aimed({"victory_target": aim}) for aim in ("religious", "civvis", None)], ["religious", None, None])
        # Better than its own weeks' games in both, and it is named, with par.
        first, stands, clear = tree(("2026-11-15", "on", scout, 200, 40), ("2026-11-15", "on", slinger, 200, 4),
                                    ("2026-11-16", "on", scout, 100, 60), ("2026-11-16", "on", slinger, 100, 30))
        self.assertEqual((stands, clear[0]), ({"tested": 2, "apart": 2}, [[0], 300, 100, 223]))
        self.assertEqual(first["Scout"][2], 223)

    def test_choices_may_differ_with_no_one_of_them_clearly_ahead(self):
        # Two weeks, one won 5% and one 40%.
        def spread(*wins):
            owns = {f"civ {at}": {"bad": [40, bad], "good": [40, good]} for at, (bad, good) in enumerate(wins)}
            held = {week: [40 * len(wins), sum(own[week][1] for own in owns.values())] for week in ("bad", "good")}
            return research_page.spread(owns, held)
        # Ten civs that won alike, week for week.
        alike = spread(*[(2, 16)] * 10)
        self.assertEqual((alike["tested"], alike["clear"]), (10, []))
        self.assertGreater(alike["odds"], 0.95)
        # Half of them won a little more in both weeks and half a little less:
        # together that is past luck, and no one of them is.
        half = spread(*[(4, 20)] * 5, *[(1, 11)] * 5)
        self.assertLess(half["odds"], 0.05)
        self.assertEqual(half["clear"], [])
        # One far ahead is named.
        self.assertEqual(spread((12, 34), *[(1, 14)] * 9)["clear"], ["civ 0"])
        # A civ with too few games is not compared, and one alone is no spread.
        few = research_page.spread({"a": {"w": [29, 29]}, "b": {"w": [40, 1]}}, {"w": [69, 30]})
        self.assertEqual((few["tested"], few["odds"]), (1, None))
        self.assertEqual(research_page.spread({}, {}), {"least": research_page.BUILD_STANDS, "tested": 0, "odds": None, "clear": []})

    def test_the_tree_is_no_deeper_than_its_depth_and_a_game_without_an_opening_is_left_out(self):
        games = [("a", ["a", "a-cont1"], True, "2026-11-20"), ("b", ["b"], False, "2026-11-21"), ("c", ["c"], False, "2026-11-22")]
        # A game's opening is asked of its first run, then of the rest.
        known = {"a-cont1": [self.SCOUT, self.SLINGER, self.SETTLER], "b": [self.SCOUT, self.SLINGER, self.BUILDER]}
        tree = research_page.build_orders(games, known, depth=2)
        self.assertEqual((tree["games"], tree["wins"], tree["finished"], tree["from"], tree["to"]), (2, 1, 3, "2026-11-20", "2026-11-21"))
        self.assertEqual(tree["tree"], [[0, 2, 1, 500, [[1, 2, 1, 500]]]])
        self.assertEqual(tree["items"], ["Scout", "Slinger"])
        self.assertIsNone(research_page.build_orders(games, {}))
        self.assertIsNone(research_page.build_orders([], known))

    def test_a_build_is_named_as_the_game_names_it(self):
        for item, name in (
            ("UNIT_SCOUT", "Scout"),
            ("UNIT_HEAVY_CHARIOT", "Heavy Chariot"),
            ("BUILDING_MONUMENT", "Monument"),
            ("BUILDING_WALLS", "Ancient Walls"),
            ("DISTRICT_HOLY_SITE", "Holy Site"),
            ("DISTRICT_THEATER", "Theater Square"),
            ("DISTRICT_GOVERNMENT", "Government Plaza"),
            ("BUILDING_GOV_WIDE", "Ancestral Hall"),
            # A civ's own unit: the type leads with the civ, the name does not.
            ("UNIT_GREEK_HOPLITE", "Hoplite"),
            ("UNIT_GAUL_GAESATAE", "Gaesatae"),
            ("UNIT_AZTEC_EAGLE_WARRIOR", "Eagle Warrior"),
            ("UNIT_SUMERIAN_WAR_CART", "War-Cart"),
            ("BUILDING_TAJ_MAHAL", "Taj Mahal"),
            # A project, by the name the game gives it.
            ("PROJECT_ENHANCE_DISTRICT_HOLY_SITE", "Holy Site Prayers"),
            ("PROJECT_REPAIR_OUTER_DEFENSES", "Repair Outer Defenses"),
            # An item the capital dropped unfinished (operator 2026-11-24).
            ("UNIT_SCOUT:dropped", "Scout, dropped"),
            ("DISTRICT_HOLY_SITE:dropped", "Holy Site, dropped"),
        ):
            self.assertEqual(research_page.build_name(item), name)

    def test_an_opening_comes_from_the_snapshot_or_the_runs_summary(self):
        first, second, third, fourth = (f"civvis-{stamp}" for stamp, _, _ in self.PLAYED[:4])
        rows = self.rows()[:4]
        reading = research_page.ladder().BUILD_ORDER_READING
        more = {
            # The harness writes the builds with their turns, and how it read them.
            second: {"build_order": [[self.SCOUT, 4], [self.SETTLER, 12], [self.BUILDER, 16]], "build_order_reading": reading},
            # Held by the snapshot too, which is not asked twice.
            first: {"build_order": [[self.BUILDER, 9]], "build_order_reading": reading},
            third: {"build_order": [], "build_order_reading": reading},
            # Read another way than the reader reads now: not taken.
            fourth: {"build_order": [[self.SLINGER, 6]], "build_order_reading": reading - 1},
        }
        snapshot = {"reading": reading, "items": [self.SCOUT, self.SETTLER, self.SLINGER], "games": [[first, [0, 1, 2]]]}
        self.assertEqual(research_page.held_openings(snapshot), {first: [self.SCOUT, self.SETTLER, self.SLINGER]})
        # A snapshot read another way holds nothing the tree takes.
        self.assertEqual(research_page.held_openings({**snapshot, "reading": reading - 1}), {})
        self.assertEqual(research_page.held_openings({key: value for key, value in snapshot.items() if key != "reading"}), {})
        self.assertEqual(research_page.builds_named([[self.SCOUT, 4], ["UNIT_SETTLER", 12]]), [self.SCOUT, self.SETTLER])
        # A step the capital dropped is marked.
        self.assertEqual(
            research_page.builds_named([[self.SCOUT, 4, "dropped"], ["UNIT_SETTLER", 12]]),
            [self.SCOUT + research_page.DROPPED, self.SETTLER],
        )
        for none in (None, [], "UNIT_SCOUT", [[4]]):
            self.assertIsNone(research_page.builds_named(none))
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()):
            source = GamesAgainstTheAI().ledger(scratch, rows, more)
            self.assertEqual(
                research_page.openings(source, [first, second, third, fourth, "civvis-missing"]),
                {first: [self.BUILDER], second: [self.SCOUT, self.SETTLER, self.BUILDER]},
            )
            # No snapshot in the clone: the summaries alone, two games that
            # opened differently, so neither is opened further.
            bare = research_page.research(source)["build_orders"]
            self.assertEqual((bare["games"], bare["finished"], bare["items"]), (2, 4, ["Builder", "Scout"]))
            self.assertEqual(bare["tree"], [[0, 1, 1, 500], [1, 1, 0, 500]])
            (source / research_page.BUILD_ORDERS).parent.mkdir(parents=True)
            (source / research_page.BUILD_ORDERS).write_text(json.dumps(snapshot), encoding="utf-8")
            record = research_page.research(source)["build_orders"]
            said = io.StringIO()
            page = source / "index.html"
            page.write_text(PAGE, encoding="utf-8")
            civs = source / "civs.html"
            civs.write_text(CIVS, encoding="utf-8")
            with contextlib.redirect_stderr(said):
                self.assertEqual(research_page.main(["research_page.py", scratch, str(page)]), 0)
                self.assertEqual(civs_page.main(["civs_page.py", scratch, str(civs)]), 0)
            # Win Analytics has had no tree since 2026-11-23 and is not sent
            # it; Civ Analytics is sent the record built here.
            self.assertNotIn("build_orders", json.loads(research_page.SLOT.search(page.read_text(encoding="utf-8"))[2]))
            written = json.loads(civs_page.SLOT.search(civs.read_text(encoding="utf-8"))[2])
        # Two of the four games have an opening: one win of two, Scout then
        # Settler, then the Slinger of the game won over the Builder.
        self.assertEqual((record["games"], record["wins"], record["finished"]), (2, 1, 4))
        self.assertEqual(record["tree"], [[0, 2, 1, 500, [[1, 2, 1, 500, [[2, 1, 1, 500], [3, 1, 0, 500]]]]]])
        self.assertEqual(record["items"], ["Scout", "Settler", "Slinger", "Builder"])
        self.assertEqual(written["build_orders"], record)
        self.assertIn("civs_page: wrote 2 build orders", said.getvalue())

    def test_the_snapshot_is_read_off_the_event_logs_on_the_ledger(self):
        import gzip

        scout = lambda turn, **more: {"kind": "state", "turn": turn, "units": more.pop("units", []), "cities": [{
            "id": 1, "capital": True, "x": 5, "y": 5, "buildings": [], "districts": [], "wonders": [],
            "buildable": [{"t": self.SCOUT, "c": 15, "pr": more.get("production_progress", 0)}], **more}]}
        opening = [
            scout(1, producing_hash=7, production_cost=15, production_progress=11, production_turns=1),
            {"kind": "host_move", "turn": 1, "unit": 9},
            scout(2, producing_hash=0, production_cost=-1, production_progress=-1, units=[{"id": 2, "kind": self.SCOUT, "x": 5, "y": 5}]),
        ]
        first, second, third = "civvis-20261120T010000Z", "civvis-20261120T020000Z", "civvis-20261120T030000Z"
        fourth = "civvis-20261120T040000Z"
        reading = research_page.ladder().BUILD_ORDER_READING
        rows = [run(first, "win", 200), run(second + "-cont1", "rival_victory", 200), run(third, "defeat", 150),
                run(fourth, "defeat", 160)]
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()):
            repo = pathlib.Path(scratch)
            git = lambda *args: subprocess.run(["git", "-C", scratch, *args], check=True, capture_output=True, text=True)
            git("init", "-q")
            (repo / "results.jsonl").write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")
            for tag, events, summary in (
                (first, opening, {}),
                # A game reloaded from a save: its one published run opens
                # mid-game, so its opening is in no log.
                (second + "-cont1", [scout(140, producing_hash=7, production_cost=15, production_progress=3)], {}),
                # Its summary carries the opening, read the way the reader
                # reads now: left to the summary.
                (third, opening, {"build_order": [[self.SETTLER, 9]], "build_order_reading": reading}),
                # One read another way is read again off the log.
                (fourth, opening, {"build_order": [[self.SETTLER, 9]]}),
            ):
                (repo / "runs" / tag).mkdir(parents=True)
                (repo / "runs" / tag / "summary.json").write_text(json.dumps(summary), encoding="utf-8")
                with gzip.open(repo / "runs" / tag / "events.jsonl.gz", "wt", encoding="utf-8") as log:
                    log.write("".join(json.dumps(event) + "\n" for event in opening if events is opening) or json.dumps(events[0]) + "\n")
            git("add", "-A")
            git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "ledger")
            git("update-ref", "refs/remotes/origin/ledger", "HEAD")
            self.assertEqual([event["kind"] for event in research_page.run_events(repo, first)], ["state", "state"])
            self.assertEqual(list(research_page.run_events(repo, "civvis-missing")), [])
            out = repo / "out" / "build_orders.json"
            self.assertEqual(research_page.main(["research_page.py", "--build-orders", scratch, str(out)]), 0)
            taken = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual((taken["level"], taken["reading"], taken["items"], taken["games"]),
                             (8, reading, [self.SCOUT], [[first, [0]], [fourth, [0]]]))
            # A game per line, and a second run adds nothing it holds.
            self.assertIn('\n["civvis-20261120T010000Z",[0]],\n', out.read_text(encoding="utf-8"))
            held = {**taken, "items": ["UNIT_WARRIOR", self.SCOUT], "games": [[first, [1, 0]], [fourth, [1]]]}
            again = research_page.openings_snapshot(repo, held)
            self.assertEqual((again["items"], again["games"]), (held["items"], held["games"]))
            # A snapshot read another way is read again whole.
            anew = research_page.openings_snapshot(repo, {**held, "reading": reading - 1})
            self.assertEqual((anew["items"], anew["games"]), ([self.SCOUT], [[first, [0]], [fourth, [0]]]))
            # Read afresh (`--again`, for a change to how an opening is read):
            # the snapshot's own readings are dropped, and the game whose
            # summary carries an opening is read off its log too.
            self.assertEqual(research_page.main(["research_page.py", "--build-orders", scratch, str(out), "--again"]), 0)
            fresh = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual((fresh["items"], fresh["games"]), ([self.SCOUT], [[first, [0]], [third, [0]], [fourth, [0]]]))
            # With no snapshot, a publish reads off their logs the openings
            # no summary holds the way the reader reads now.
            self.assertEqual(research_page.research(repo)["build_orders"]["games"], 3)

    def test_the_committed_snapshot_holds_openings_the_tree_can_list(self):
        taken = json.loads((ROOT / research_page.BUILD_ORDERS).read_text(encoding="utf-8"))
        self.assertEqual(research_page.BUILD_ORDERS, pathlib.Path("data/research/build_orders.json"))
        self.assertEqual(taken["level"], research_page.BUILD_LEVEL)
        self.assertGreater(len(taken["games"]), 1000)
        keys = [key for key, _ in taken["games"]]
        self.assertEqual(keys, sorted(set(keys)))
        for key, builds in taken["games"]:
            self.assertTrue(builds and len(builds) <= 10, key)
            self.assertTrue(all(isinstance(at, int) and 0 <= at < len(taken["items"]) for at in builds), key)
        self.assertEqual(len(taken["items"]), len(set(taken["items"])))
        # Written a game to a line, as `written_openings` writes it.
        self.assertEqual((ROOT / research_page.BUILD_ORDERS).read_text(encoding="utf-8"), research_page.written_openings(taken))
        # Every build in it has a name the page can print.
        for item in taken["items"]:
            self.assertRegex(research_page.build_name(item), r"^[A-Z][A-Za-z\u2019' -]+(, dropped)?$", item)
        # Read the way the reader reads now: the page takes it.
        self.assertEqual(taken["reading"], research_page.ladder().BUILD_ORDER_READING)
        self.assertEqual(research_page.held_openings(taken).keys(), {key for key, _ in taken["games"]})


class SelfPlayHours(unittest.TestCase):
    """Past the snapshot, the self-play endings come from the ledger's
    benchmark hours (2026-12-09: the snapshot stopped at 2026-11-24)."""

    @staticmethod
    def hour(taken: str, minutes: float = 60.0, **endings) -> dict:
        return {"taken": taken, "minutes": minutes, "games": 9, "charts": {"seats": 54, "endings": endings}}

    def test_each_hour_past_the_snapshot_is_a_group_of_its_games(self):
        hours = [
            self.hour("2026-11-24T02:00:05Z", science={"201": 4}),  # the snapshot's last day
            self.hour("2026-12-09T02:00:05Z", 75.5, science={"201": 2, "199": 1}, culture={"180": 1}, nothing={"10": 9}),
            self.hour("2026-12-09T08:00:05Z", science={"oops": 3, "205": True, "210": 2}),
            self.hour("2026-12-10T02:00:05Z"),  # nothing finished
            {"taken": "2026-12-10T08:00:05Z", "games": 4},  # an hour from before `charts`
            self.hour("10 December", science={"200": 1}),
        ]
        groups = research_page.hour_groups(hours, after="2026-11-24")
        self.assertEqual(groups, [
            {"day": "2026-12-09", "games": 4, "turns": {"science": {201: 2, 199: 1}, "culture": {180: 1}}, "at": "2026-12-09T03:15:35Z"},
            {"day": "2026-12-09", "games": 2, "turns": {"science": {210: 2}}, "at": "2026-12-09T09:00:05Z"},
        ])
        self.assertEqual(len(research_page.hour_groups(hours, after=None)), 3)

    def test_the_short_windows_count_back_from_the_newest_hour(self):
        groups = research_page.hour_groups([
            self.hour("2026-12-07T02:00:05Z", science={"201": 5}),
            self.hour("2026-12-08T20:00:05Z", culture={"180": 1}),
            self.hour("2026-12-09T02:00:05Z", science={"190": 2}),
        ], after=None)
        recent = research_page.hour_windows(groups)
        self.assertEqual(list(recent), ["1", "3"])
        self.assertEqual((recent["1"]["games"], recent["1"]["hours"], recent["1"]["until"]), (3, 24, "2026-12-09T03:00:05Z"))
        self.assertEqual(recent["3"]["games"], 8)
        self.assertEqual(recent["1"]["victories"]["science"]["median"], 190)
        self.assertEqual(research_page.hour_windows([]), {})

    def test_the_record_reads_the_snapshot_then_the_hours(self):
        snapshot = {"taken": "2026-11-24", "batches": [{"ended": "2026-11-24", "games": 3, "turns": {"science": {"200": 3}}}]}
        hours = [self.hour("2026-12-09T02:00:05Z", science={"201": 2})]
        with tempfile.TemporaryDirectory() as scratch:
            source = pathlib.Path(scratch)
            (source / research_page.SELF_PLAY).parent.mkdir(parents=True)
            (source / research_page.SELF_PLAY).write_text(json.dumps(snapshot), encoding="utf-8")
            with mock.patch.object(research_page.self_play_hours, "lines", return_value=hours), \
                    contextlib.redirect_stderr(io.StringIO()):
                out = research_page.research(source)
            with mock.patch.object(research_page.self_play_hours, "lines", return_value=None), \
                    contextlib.redirect_stderr(io.StringIO()):
                before = research_page.research(source)
        windows = out["self_play"]["windows"]
        self.assertEqual((windows["all"]["games"], windows["all"]["to"]), (5, "2026-12-09"))
        self.assertEqual((windows["1"]["games"], windows["1"]["until"]), (2, "2026-12-09T03:00:05Z"))
        self.assertEqual(out["self_play_taken"], "2026-12-09")
        # Without hours the page reads the snapshot exactly as before.
        self.assertEqual((before["self_play"]["windows"]["all"]["games"], before["self_play_taken"]), (3, "2026-11-24"))
        self.assertNotIn("1", before["self_play"]["windows"])


class SelfPlaySets(unittest.TestCase):
    """When self-play's games end, apart for the victories they allowed: since
    2026-12-12 they are dealt three sets in turn, and the hours say which was
    which from 2026-12-23."""

    @staticmethod
    def hour(taken: str, **sets) -> dict:
        """An hour whose games are `sets`' (`_` for `+`); what is no count, and
        a set nobody deals (`moon`), is in no total."""
        total: dict = {}
        for endings in (held for off, held in sets.items() if off != "moon"):
            for victory, turns in endings.items():
                for turn, n in ((turn, n) for turn, n in turns.items() if turn.isdigit() and n is not True):
                    held = total.setdefault(victory, {})
                    held[turn] = held.get(turn, 0) + n
        return {"taken": taken, "minutes": 60, "charts": {"endings": total, "endings_allowed": {off.replace("_", "+"): held for off, held in sets.items()}}}

    def hours(self, games: int) -> list[dict]:
        return [
            {"taken": "2026-12-22T04:00:00Z", "minutes": 60, "charts": {"endings": {"science": {"230": 9000}}}},  # before the hours said
            self.hour("2026-12-23T10:00:00Z", none={"diplomatic": {"182": games}}, diplomatic={"science": {"207": games}},
                      diplomatic_religious={"culture": {"195": games}}, moon={"science": {"9": 5}}),
            self.hour("2026-12-26T16:00:00Z", none={"diplomatic": {"162": 200, "oops": 7}}, diplomatic={"religious": {"190": 100}},
                      diplomatic_religious={"science": {"210": 200, "211": True}}),
        ]

    def test_each_set_has_windows_of_its_own_games(self):
        sets = research_page.allowed_windows(research_page.hour_groups(self.hours(400), after=None))
        self.assertEqual(list(sets), ["none", "diplomatic", "diplomatic+religious"])
        every = sets["none"]
        self.assertEqual(list(every), ["1", "3", "7", "30", "all"])
        self.assertEqual((every["1"]["games"], every["1"]["hours"], every["1"]["until"]), (200, 24, "2026-12-26T17:00:00Z"))
        self.assertEqual((every["7"]["games"], every["7"]["from"], every["7"]["to"]), (600, "2026-12-23", "2026-12-26"))
        # A set's own victories alone: the rest would be rows of zeros.
        self.assertEqual(list(every["all"]["victories"]), ["diplomatic"])
        self.assertEqual(every["all"]["victories"]["diplomatic"]["median"], 182)
        self.assertEqual({v: held["games"] for v, held in sets["diplomatic"]["all"]["victories"].items()}, {"science": 400, "religious": 100})
        self.assertEqual({v: held["games"] for v, held in sets["diplomatic+religious"]["all"]["victories"].items()}, {"science": 200, "culture": 400})

    def test_a_set_too_small_to_draw_keeps_them_together(self):
        groups = lambda games: research_page.hour_groups(self.hours(games), after=None)
        self.assertIsNone(research_page.allowed_windows(groups(399)))  # Diplomatic off holds 499
        self.assertIsNotNone(research_page.allowed_windows(groups(400)))
        self.assertIsNone(research_page.allowed_windows([]))
        self.assertIsNone(research_page.allowed_windows(research_page.hour_groups([self.hour("2026-12-23T10:00:00Z", none={"science": {"200": 5000}})], after=None)))

    def test_only_the_page_that_offers_them_is_sent_them(self):
        record = {"levels": {}, "self_play": {"windows": {}, "allowed": {"none": {}}}}
        self.assertEqual(research_page.for_page(PAGE, record)["self_play"], record["self_play"])
        self.assertEqual(research_page.for_page((BETA / "random.html").read_text(encoding="utf-8"), record)["self_play"], {"windows": {}})
        self.assertIn("allowed", record["self_play"])
        # The benchmark's too, 200 KB of them.
        level = {"name": "CIVVIS vs Deity AI", "windows": {}, "allowed": {"none": {}}}
        record = {"levels": {"8": level}, "self_play": None}
        self.assertEqual(research_page.for_page(PAGE, record)["levels"]["8"], level)
        self.assertEqual(research_page.for_page((BETA / "random.html").read_text(encoding="utf-8"), record)["levels"]["8"], {"name": "CIVVIS vs Deity AI", "windows": {}})
        self.assertIn("allowed", record["levels"]["8"])

    def test_the_page_draws_the_set_picked(self):
        groups = research_page.hour_groups(self.hours(400), after=None)
        games = research_page.kind("CIVVIS self-play", groups, research_page.hour_windows(groups))
        record = {"turns": 250, "victories": research_page.VICTORIES, "self_play": {**games, "allowed": research_page.allowed_windows(groups)}, "levels": {}}
        dev = browser(self)
        with tempfile.TemporaryDirectory() as scratch:
            page = pathlib.Path(scratch) / "index.html"
            page.write_text(research_page.fill(PAGE, record), encoding="utf-8")
            pick = """((name) => { const button = [...document.querySelectorAll("#res-allowed-self_play button")].find((b) => b.firstChild.textContent.trim() === name); button.click();
              return [document.querySelector("#res-kind-self_play [data-count]").textContent, button.getAttribute("aria-pressed"),
                [...document.querySelectorAll("#res-legend button")].map((b) => b.textContent.trim().replace(/\\s+/g, " ")).filter((s) => !/[a-z] ?0%%$/.test(s)).join(", ")]; })(%s)"""
            for width in (1280, 390, 320):
                opened(dev, f"{page.as_uri()}?{width}", width)
                for name, count, key in (
                    ("All games", "10,700 games sampled · Dec 22–26 · median turn 230", None),
                    ("Every victory", "600 games sampled · Dec 23–26 · median turn 182", "Diplomatic100%"),
                    ("Diplomatic off", "500 games sampled · Dec 23–26 · median turn 207", "Science80%, Religious20%"),
                    ("Diplomatic and Religious off", "600 games sampled · Dec 23–26 · median turn 195", "Science33%, Culture67%"),
                ):
                    with self.subTest(width=width, set=name):
                        told, pressed, legend = dev.evaluate(pick % json.dumps(name))
                        self.assertEqual((told, pressed), (count, "true"))
                        if key:
                            self.assertEqual(legend.replace(" ", ""), key.replace(" ", ""))
                self.assertEqual(dev.evaluate("document.documentElement.scrollWidth - document.documentElement.clientWidth"), 0)
                # Each says its median beside its name, whichever is picked.
                medians = """[...document.querySelectorAll("#res-allowed-self_play small")].map((b) => b.textContent)"""
                self.assertEqual(dev.evaluate(medians), ["median turn 230", "median turn 182", "median turn 207", "median turn 195"])
            # A shorter window counts the set picked in it.
            dev.evaluate("""document.querySelector('#res-window-self_play [data-window="1"]').click()""")
            self.assertTrue(dev.evaluate(pick % json.dumps("Every victory"))[0].startswith("200 games sampled · 24 hours to Dec 26, 17:00 UTC"))
            self.assertEqual(dev.evaluate(medians)[1:], ["median turn 162", "median turn 190", "median turn 210"])
            # With no hour that says, no choice is offered.
            page.write_text(research_page.fill(PAGE, {**record, "self_play": games}), encoding="utf-8")
            opened(dev, f"{page.as_uri()}?none", 1280)
            self.assertEqual(dev.evaluate("document.getElementById('res-allowed-control').offsetHeight"), 0)


class SelfPlayRules(unittest.TestCase):
    """How self-play's games end, apart for the victories they allowed."""

    @staticmethod
    def report(day: str, mask: str = "cycle:none,diplomatic", kinds: dict | None = None, dealt: dict | None = None, at: str = "0100", **profile) -> tuple[str, dict]:
        endings = {"by_kind": {v: {"games": n} for v, n in (kinds or {}).items()}}
        if dealt:
            # Two kinds of seat, whose wins between them are the set's games.
            endings["by_mask_target"] = {off: {"science": {"won_by": won}, "score": {"won_by": {"score": 1}}} for off, won in dealt.items()}
        return (f"{day}-standard-continuous-60-total-seats-{day.replace('-', '')}T{at}00Z-abcd.json",
                {"profile": {**research_page.BATCH_TABLE, "victory_mask": mask, **profile}, "endings": endings})

    def test_a_day_s_batches_are_added_up_within_each_set_of_victories(self):
        found = [
            self.report("2026-12-01", mask="", kinds={"science": 6, "diplomatic": 4}),
            self.report("2026-12-20", dealt={"none": {"diplomatic": 9}, "diplomatic": {"science": 7, "culture": 2}}),
            self.report("2026-12-20", dealt={"none": {"diplomatic": 8, "science": 1}, "diplomatic": {"science": 9}}),
            # Another table, a report that does not say, and a day too long ago.
            self.report("2026-12-21", dealt={"none": {"culture": 50}}, players=4),
            self.report("2026-12-21", mask=None, kinds={"culture": 50}),
            self.report("2026-11-01", mask="", kinds={"culture": 50}),
        ]
        self.assertEqual(research_page.VICTORIES, ["science", "culture", "diplomatic", "religious", "domination", "score"])
        self.assertEqual(research_page.self_play_rules(found), [
            ["none", [["2026-12-01", 6, 0, 4, 0, 0, 0], ["2026-12-20", 1, 0, 17, 0, 0, 2]]],
            ["diplomatic", [["2026-12-20", 16, 2, 0, 0, 0, 2]]],
        ])
        self.assertIsNone(research_page.self_play_rules(found[3:5]))

    def test_the_page_draws_a_chart_a_set_and_says_how_most_end(self):
        rules = [["none", [["2026-12-01", 60, 0, 40, 0, 0, 0], ["2026-12-20", 5, 5, 90, 0, 0, 0]]], ["diplomatic", [["2026-12-20", 80, 20, 0, 0, 0, 0]]]]
        turns = [0] * 199 + [100]
        games = {"name": "CIVVIS self-play", "windows": {"7": {"games": 100, "from": "2026-12-20", "to": "2026-12-20", "victories": {
            v: {"games": 100 if v == "science" else 0, "won": 0, "turns": turns if v == "science" else []} for v in research_page.VICTORIES}}}}
        record = {"turns": 250, "victories": research_page.VICTORIES, "self_play": games, "levels": {}, "self_play_rules": rules}
        dev = browser(self)
        with tempfile.TemporaryDirectory() as scratch:
            page = pathlib.Path(scratch) / "index.html"
            page.write_text(research_page.fill(PAGE, record), encoding="utf-8")
            read = """JSON.stringify([document.getElementById("res-say-rules").textContent, document.getElementById("res-rules-count").textContent,
                [...document.querySelectorAll("#res-rules > div")].map((box) => [box.querySelector("h4").textContent,
                    [...box.querySelectorAll("g > rect[style]")].map((bar) => Math.round(bar.getAttribute("height") / 1.4))])])"""
            for width in (1280, 390):
                opened(dev, f"{page.as_uri()}?{width}", width)
                said, counted, charts = json.loads(dev.evaluate(read))
                self.assertEqual(said, "With every victory allowed, 90% now end in a Diplomatic victory; on Dec 1 it was 40%. With Diplomatic off, 80% end in Science.")
                self.assertEqual(counted, "300 games · Dec 1–20 · a column is a day")
                # A bar is as tall as its victory's share of the day's games.
                self.assertEqual(charts, [["Every victory", [60, 40, 5, 5, 90]], ["Diplomatic off", [80, 20]]])
            # One victory picked in the key above is the one drawn here too.
            dev.evaluate("""document.querySelector('#res-legend [data-victory="diplomatic"]').click()""")
            self.assertEqual(json.loads(dev.evaluate(read))[2], [["Every victory", [40, 90]], ["Diplomatic off", []]])

    def test_the_day_the_votes_began_to_move_is_marked_and_named_as_the_cause(self):
        # The chart showed a step from 24% to 90% and left the reader to guess.
        rules = [["none", [["2026-12-01", 60, 0, 40, 0, 0, 0], ["2026-12-20", 5, 5, 90, 0, 0, 0]]], ["diplomatic", [["2026-12-20", 80, 20, 0, 0, 0, 0]]]]
        record = {"turns": 250, "victories": research_page.VICTORIES, "levels": {}, "self_play_rules": rules,
                  "self_play": {"name": "CIVVIS self-play", "windows": {"7": {"games": 100, "from": "2026-12-20", "to": "2026-12-20", "victories": {
                      v: {"games": 100 if v == "science" else 0, "won": 0, "turns": [0] * 199 + [100] if v == "science" else []} for v in research_page.VICTORIES}}}}}
        cause = " Since Dec 15, the dashed line, every player moves its World Congress votes to the winning side. Played without it, 33% of the same games do."
        dev = browser(self)
        with tempfile.TemporaryDirectory() as scratch:
            page = pathlib.Path(scratch) / "index.html"
            # A chart that opens after that day has no step to explain.
            for since, told in (("2026-12-15", cause), ("2026-11-15", "")):
                page.write_text(research_page.fill(PAGE, {**record, "congress_votes": {"since": since, "moving": [140, 160], "still": [53, 160]}}), encoding="utf-8")
                opened(dev, f"{page.as_uri()}?{since}", 1280)
                said, marks = json.loads(dev.evaluate("""JSON.stringify([document.getElementById("res-say-rules").textContent,
                    [...document.querySelectorAll("#res-rules > div")].map((box) => { const mark = box.querySelector(".res-since"), bars = box.querySelectorAll("g > rect[style]");
                        return mark ? [bars[0].getBoundingClientRect().right < mark.getBoundingClientRect().left, mark.getBoundingClientRect().left < bars[bars.length - 1].getBoundingClientRect().left] : null; })])"""))
                self.assertEqual(said, "With every victory allowed, 90% now end in a Diplomatic victory; on Dec 1 it was 40%." + told + " With Diplomatic off, 80% end in Science.")
                self.assertEqual(marks, [[True, True] if told else None, None])

    def test_the_days_the_votes_moved_are_closed_by_a_second_line(self):
        """Since 2026-12-24 self-play's votes stay where they are cast, and
        the page would have gone on saying that every seat moves them."""
        day = lambda date, science, diplomatic: [date, science, 0, diplomatic, 0, 0, 0]
        held = [day("2026-12-01", 60, 40), day("2026-12-15", 20, 80), day("2026-12-24", 0, 100), day("2026-12-25", 65, 35), day("2026-12-26", 70, 30)]
        record = {"turns": 250, "victories": research_page.VICTORIES, "levels": {}, "self_play": {"name": "CIVVIS self-play", "windows": {"7": {
            "games": 100, "from": "2026-12-26", "to": "2026-12-26", "victories": {
                v: {"games": 100 if v == "science" else 0, "won": 0, "turns": [0] * 199 + [100] if v == "science" else []} for v in research_page.VICTORIES}}}}}
        dev = browser(self)
        with tempfile.TemporaryDirectory() as scratch:
            page = pathlib.Path(scratch) / "index.html"
            for days, told, count in (
                    (held, " Between the dashed lines, Dec 15\u201324, every player moved its World Congress votes to the winning side, and 90% ended in a Diplomatic victory; 30% do now.", 2),
                    (held[2:], " Until Dec 25, the dashed line, every player moved its World Congress votes to the winning side, and 90% ended in a Diplomatic victory; 30% do now.", 1),
                    (held[3:], "", 0)):
                page.write_text(research_page.fill(PAGE, {**record, "self_play_rules": [["none", days], ["diplomatic", [day("2026-12-26", 100, 0)]]],
                                                          "congress_votes": {"since": "2026-12-15", "until": "2026-12-25", "between": [180, 200],
                                                                             "moving": [140, 160], "still": [53, 160]}}), encoding="utf-8")
                opened(dev, f"{page.as_uri()}?{count}", 1280)
                says, marks = json.loads(dev.evaluate("""JSON.stringify([document.getElementById("res-say-rules").textContent,
                    [...document.querySelectorAll("#res-rules > div")].map((box) => box.querySelectorAll(".res-since").length)])"""))
                self.assertIn(told + " With Diplomatic off, 100% end in Science.", says)
                self.assertEqual("World Congress" in says, bool(told), says)
                self.assertEqual(marks, [count, 0])
                if count == 2:
                    self.assertTrue(says.startswith("With every victory allowed, 70% now end in a Science victory"), says)

    def test_now_is_the_newest_batch_and_a_change_within_a_day_is_a_line_across_it(self):
        """On December 24, 2026 four of five batches were from before the
        votes stopped moving, and the page said 76% "now" end by Diplomacy."""
        day = lambda date, science, diplomatic: [date, science, 0, diplomatic, 0, 0, 0]
        record = {"turns": 250, "victories": research_page.VICTORIES, "levels": {}, "self_play": {"name": "CIVVIS self-play", "windows": {"7": {
            "games": 100, "from": "2026-12-24", "to": "2026-12-24", "victories": {
                v: {"games": 100 if v == "science" else 0, "won": 0, "turns": [0] * 199 + [100] if v == "science" else []} for v in research_page.VICTORIES}}}},
            "self_play_rules": [["none", [day("2026-12-01", 60, 40), day("2026-12-15", 20, 80), day("2026-12-24", 24, 76)]], ["diplomatic", [day("2026-12-24", 100, 0)]]],
            "self_play_newest": {"none": [67, 0, 33, 0, 0, 0], "diplomatic": [90, 10, 0, 0, 0, 0]},
            "congress_votes": {"since": "2026-12-15", "until": "2026-12-24 12:00", "between": [178, 200], "moving": [140, 160], "still": [53, 160]}}
        dev = browser(self)
        with tempfile.TemporaryDirectory() as scratch:
            page = pathlib.Path(scratch) / "index.html"
            page.write_text(research_page.fill(PAGE, record), encoding="utf-8")
            opened(dev, page.as_uri(), 1280)
            says, across = json.loads(dev.evaluate("""JSON.stringify([document.getElementById("res-say-rules").textContent, (() => {
                const box = document.querySelector("#res-rules > div"), lines = box.querySelectorAll(".res-since"), columns = box.querySelectorAll("rect[fill=transparent]"),
                    last = columns[columns.length - 1].getBoundingClientRect(), line = lines[lines.length - 1].getBoundingClientRect();
                return [lines.length, ((line.left + line.right) / 2 - last.left) / last.width]; })()])"""))
        self.assertEqual(says, "With every victory allowed, 67% now end in a Science victory. Between the dashed lines, Dec 15\u201324, every player moved its World Congress votes "
                               "to the winning side, and 89% ended in a Diplomatic victory; 33% do now. With Diplomatic off, 90% end in Science.")
        self.assertEqual(across[0], 2)
        self.assertAlmostEqual(across[1], 0.5, delta=0.06)

    def test_the_newest_batch_is_the_one_begun_last_with_enough_games(self):
        ends = lambda science, culture: {"none": {"science": science, "culture": culture}, "diplomatic": {"culture": 1200}}
        found = [self.report("2026-12-24", at="0905", dealt=ends(500, 700)), self.report("2026-12-24", at="0402", dealt=ends(1100, 100)),
                 self.report("2026-12-24", at="1100", dealt=ends(20, 20))]
        # The score win is the helper's other seat's.
        self.assertEqual(research_page.newest_rules(found), {"none": [500, 700, 0, 0, 0, 1], "diplomatic": [0, 1200, 0, 0, 0, 1]})
        self.assertIsNone(research_page.newest_rules(found[2:]))

    def test_the_first_day_the_votes_stay_put_is_read_off_the_batches(self):
        ends = lambda diplomatic: {"none": {"diplomatic": diplomatic, "science": 100 - diplomatic}, "diplomatic": {"science": 100}}
        found = [self.report(date, at=at, dealt=ends(n)) for date, at, n in (
            ("2026-12-10", "0100", 30), ("2026-12-20", "0100", 90), ("2026-12-24", "0402", 88), ("2026-12-24", "0905", 34), ("2026-12-25", "0100", 33))]
        # The third batch's games ended with their votes moving and the
        # fourth's not, on one day. 100 games and the helper's score win each.
        for reports, until, between in ((found[:3], None, None), (found[::-1], "2026-12-24 09:05", [178, 202])):
            with mock.patch.object(research_page.self_play_page, "reports", return_value=reports):
                told = research_page.research(BETA.parent)["congress_votes"]
            self.assertEqual((told["since"], told.get("until"), told.get("between")), ("2026-12-15", until, between))

    def test_the_turn_to_culture_is_counted_from_the_batches_of_the_week_before_and_since(self):
        dealt = lambda culture: {"none": {"diplomatic": 9, "culture": 1}, "diplomatic": {"science": 10 - culture, "culture": culture}}
        began = interpretability_page.CULTURE_SINCE
        found = [
            self.report("2026-12-10", dealt=dealt(9)),  # over a week before it
            self.report("2026-12-20", dealt=dealt(1)),
            self.report("2026-12-22", dealt=dealt(2)),
            self.report("2026-12-24", dealt=dealt(6)),
            self.report("2026-12-24", dealt=dealt(9), players=4),
        ]
        self.assertEqual(research_page.culture_turn(found), {"since": began.replace(" ", "T") + "Z", "sets": {"diplomatic": [[3, 22], [6, 11]]}})
        # Told once there is something on both sides of it.
        self.assertIsNone(research_page.culture_turn(found[:3]))
        self.assertIsNone(research_page.culture_turn(found[3:]))

    def test_the_turn_to_culture_is_marked_where_it_happened_and_named(self):
        # Science fell from 84% to 46% in a day and the page only said that
        # most games now ended in Culture.
        day = lambda science, culture: [["2026-12-20", science, culture, 0, 0, 0, 0], ["2026-12-23", science, culture, 0, 0, 0, 0], ["2026-12-24", 50, 50, 0, 0, 0, 0]]
        rules = [["none", [["2026-12-20", 5, 5, 90, 0, 0, 0], ["2026-12-24", 5, 5, 90, 0, 0, 0]]], ["diplomatic", day(80, 20)], ["diplomatic+religious", day(85, 15)]]
        turn = lambda *since: {"since": "2026-12-23T20:23Z", "sets": {"diplomatic": [[20, 100], [since[0], 100]], "diplomatic+religious": [[15, 100], [since[1], 100]]}}
        record = {"turns": 250, "victories": research_page.VICTORIES, "levels": {}, "self_play_rules": rules,
                  "self_play": {"name": "CIVVIS self-play", "windows": {"7": {"games": 100, "from": "2026-12-20", "to": "2026-12-24", "victories": {
                      v: {"games": 100 if v == "science" else 0, "won": 0, "turns": [0] * 199 + [100] if v == "science" else []} for v in research_page.VICTORIES}}}}}
        opens = "With every victory allowed, 90% now end in a Diplomatic victory."
        cause = " A player with no victory of its own to aim for now tries for Culture first, not Science."
        both = " With Diplomatic off, Culture wins 40% since Dec 23, up from 20%; with Religious off too, 55%, up from 15%." + cause
        # A set where Culture did not move is told as any other, unmarked.
        one = " With Diplomatic and Religious off, Culture wins 55% since Dec 23, up from 15%." + cause + " With Diplomatic off, 50% end in Science."
        dev = browser(self)
        with tempfile.TemporaryDirectory() as scratch:
            page = pathlib.Path(scratch) / "index.html"
            for name, held, told, marked in (("both", turn(40, 55), both, (False, True, True)), ("one", turn(22, 55), one, (False, False, True))):
                page.write_text(research_page.fill(PAGE, {**record, "culture_turn": held}), encoding="utf-8")
                opened(dev, f"{page.as_uri()}?{name}", 1280)
                said, marks = json.loads(dev.evaluate("""JSON.stringify([document.getElementById("res-say-rules").textContent,
                    [...document.querySelectorAll("#res-rules > div")].map((box) => { const mark = box.querySelector(".res-since"), bars = [...box.querySelectorAll("g > rect[style]")].map((bar) => bar.getBoundingClientRect());
                        if (!mark) return null;
                        const at = mark.getBoundingClientRect().left, last = Math.max(...bars.map((bar) => bar.left));
                        // Late on Dec 23: past the middle of that day's column, before the next.
                        const eve = Math.max(...bars.map((bar) => bar.left).filter((left) => left < last));
                        return at > eve + bars[0].width / 2 && at <= last; })])"""))
                self.assertEqual(said, opens + told)
                self.assertEqual(marks, [True if one else None for one in marked])

    def test_a_page_with_no_place_for_it_is_not_sent_it(self):
        record = {"levels": {}, "self_play_rules": [["none", []]], "congress_votes": None, "culture_turn": None}
        self.assertIn("self_play_rules", research_page.for_page(PAGE, record))
        self.assertNotIn("self_play_rules", research_page.for_page((BETA / "random.html").read_text(encoding="utf-8"), record))
        self.assertIn("congress_votes", research_page.for_page(PAGE, record))
        self.assertNotIn("congress_votes", research_page.for_page((BETA / "random.html").read_text(encoding="utf-8"), record))
        self.assertIn("culture_turn", research_page.for_page(PAGE, record))
        self.assertNotIn("culture_turn", research_page.for_page((BETA / "random.html").read_text(encoding="utf-8"), record))


class Windows(unittest.TestCase):
    def test_a_window_counts_back_from_the_newest_game(self):
        groups = [
            {"day": "2026-10-20", "games": 4, "turns": {"score": {250: 4}}},
            {"day": "2026-11-15", "games": 3, "turns": {"science": {200: 2, 210: 1}}},
            {"day": "2026-11-21", "games": 2, "turns": {"diplomatic": {185: 1, 205: 1}}, "won": {"diplomatic": {205: 1}}},
        ]
        week = research_page.window(groups, 7)
        self.assertEqual((week["from"], week["to"], week["games"]), ("2026-11-15", "2026-11-21", 5))
        self.assertEqual(week["victories"]["science"]["median"], 200)
        self.assertEqual(week["victories"]["diplomatic"]["median"], 185)
        self.assertEqual(week["victories"]["diplomatic"]["won"], 1)
        # CIVVIS's wins are placed on their turns too, so the page can draw
        # them apart from the Deity AI's; a victory CIVVIS never won carries
        # no row of zeros.
        won = week["victories"]["diplomatic"]["won_turns"]
        self.assertEqual((len(won), won[204], sum(won)), (250, 1, 1))
        self.assertNotIn("won_turns", week["victories"]["science"])
        self.assertNotIn("won_turns", week["victories"]["score"])
        self.assertEqual(week["victories"]["score"]["games"], 0)
        self.assertIsNone(week["victories"]["score"]["median"])
        turns = week["victories"]["diplomatic"]["turns"]
        self.assertEqual(len(turns), 250)
        self.assertEqual((turns[184], turns[204], sum(turns)), (1, 1, 2))
        every = research_page.window(groups, None)
        self.assertEqual((every["from"], every["games"]), ("2026-10-20", 9))
        self.assertEqual(every["victories"]["score"]["turns"][249], 4)
        # A victory found as the last turn ends is stamped the turn after; it
        # is the last turn's. Nothing else outside the game counts.
        self.assertEqual(research_page.per_turn({251: 2, 250: 1, 252: 5, 0: 3})[249], 3)
        self.assertEqual(sum(research_page.per_turn({252: 5, 0: 3})), 0)
        self.assertIsNone(research_page.window([], 7))

    def test_every_victory_is_listed_in_one_order(self):
        self.assertEqual(research_page.VICTORIES, ["science", "culture", "diplomatic", "religious", "domination", "score"])
        self.assertEqual(sorted(research_page.LEDGER.values()), sorted(research_page.VICTORIES))
        # The page colours them in that order, and the stack runs in it.
        colours = re.findall(r"--v-(\w+): #[0-9a-f]{6};", PAGE)
        self.assertEqual(colours, research_page.VICTORIES)
        # Benchmark disclosure explains zero-bonus CIVVIS vs. Firaxis Deity handicaps.
        for phrase in ("zero AI bonuses", "+100% Production/Gold", 'href="../../battle-civvis-ai-in-civ-6/#bonus-levels"', 'href="../elo-rankings/"'):
            self.assertIn(phrase, PAGE)


class SelfPlay(unittest.TestCase):
    HEADER = {"kind": "header", "speed": "online", "turns": 250, "players": 6, "map": "continents", "all_seats": True}

    def batch(self, root: pathlib.Path, name: str, header: dict, games: list[tuple[int, str, int]]) -> None:
        directory = root / name
        directory.mkdir(parents=True)
        lines = [json.dumps(header)]
        for seed, victory, turn in games:
            for seat in range(6):  # every seat names the same ending
                lines.append(json.dumps({"kind": "game", "seed": seed, "seat": seat, "victory": victory, "turn": turn}))
        lines.append("{torn")
        (directory / "rows-continuous.jsonl").write_text("\n".join(lines) + "\n", encoding="utf-8")

    def test_the_snapshot_holds_a_game_per_seed_and_only_the_one_table(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = pathlib.Path(scratch)
            self.batch(root, "20261120T000256Z-6ad9", self.HEADER, [(1, "science", 204), (2, "diplomatic", 205), (3, "science", 204)])
            self.batch(root, "20261121T083532Z-db65", self.HEADER, [(4, "score", 250)])
            self.batch(root, "20261119T000000Z-aaaa", {**self.HEADER, "turns": 125}, [(5, "science", 120)])
            # A mixed batch keeps its six-seat games alone.
            with (root / "20261121T083532Z-db65" / "rows-continuous.jsonl").open("a", encoding="utf-8") as rows:
                rows.write("\n" + json.dumps({"kind": "game", "seed": 6, "seat": 0, "victory": "science", "turn": 150, "table": "cpl"}) + "\n")
            (root / "not-a-batch").mkdir()
            snap = research_page.snapshot(root)
            self.assertEqual([b["batch"] for b in snap["batches"]], ["20261120T000256Z-6ad9", "20261121T083532Z-db65"])
            first = snap["batches"][0]
            self.assertEqual((first["began"], first["games"]), ("2026-11-20", 3))
            self.assertEqual(first["turns"], {"science": {"204": 2}, "diplomatic": {"205": 1}})
            self.assertEqual((snap["batches"][1]["games"], snap["batches"][1]["turns"]), (1, {"score": {"250": 1}}))
            self.assertGreaterEqual(first["ended"], first["began"])
            # The file is a line per batch and reads back as it was written.
            text = research_page.written(snap)
            self.assertEqual(json.loads(text), snap)
            self.assertEqual(sum(line.startswith('{"batch"') for line in text.splitlines()), 2)
            # And the page reads it as a group per batch.
            groups = research_page.self_play_groups(snap)
            self.assertEqual(groups[0]["turns"]["science"], {204: 2})

    #: A moment for the newest game of the batches below to finish at.
    NOW = 1795546800.0  # 2026-11-24T19:00:00Z

    def part(self, root: pathlib.Path, batch: str, name: str, games: list[tuple[int, float]], written: float) -> None:
        """One worker's games of a batch, in the order it played them, each
        with how long it took, in a file last written at `written`."""
        directory = root / batch / "parts"
        directory.mkdir(parents=True, exist_ok=True)
        lines = [json.dumps(self.HEADER)]
        for seed, secs in games:
            for seat in range(2):  # every seat's row carries the game's length
                lines.append(json.dumps({"kind": "game", "seed": seed, "seat": seat, "secs": secs}))
        (directory / name).write_text("\n".join(lines) + "\n", encoding="utf-8")
        os.utime(directory / name, (written, written))

    def rows_written(self, root: pathlib.Path, batch: str, written: float) -> None:
        os.utime(root / batch / "rows-continuous.jsonl", (written, written))

    def test_a_game_finished_when_its_part_was_last_written_less_the_games_after_it(self):
        # A row has no clock, only how long its game took, and a part is one
        # worker's games end to end: the last finished when the file was last
        # written, and each one before it that game's length earlier.
        hour = 3600.0
        with tempfile.TemporaryDirectory() as scratch:
            root = pathlib.Path(scratch)
            self.part(root, "20261124T000000Z-aaaa", "part-1.jsonl", [(1, 2 * hour), (2, hour), (3, 3 * hour)], self.NOW)
            self.part(root, "20261124T000000Z-aaaa", "part-4.jsonl", [(4, hour), (5, 0)], self.NOW - 10 * hour)
            first = research_page.part_finishes(root / "20261124T000000Z-aaaa" / "parts" / "part-1.jsonl")
            self.assertEqual(first, {3: self.NOW, 2: self.NOW - 3 * hour, 1: self.NOW - 4 * hour})
            # A row with no length is dated with the game after it; a batch's
            # games are its parts' together.
            every = research_page.batch_finishes(root / "20261124T000000Z-aaaa")
            self.assertEqual(every[4], self.NOW - 10 * hour)
            self.assertEqual(every[5], self.NOW - 10 * hour)
            self.assertEqual(sorted(every), [1, 2, 3, 4, 5])
            self.assertEqual(research_page.batch_finishes(root / "no-such-batch"), {})
        self.assertEqual(research_page.stamp(self.NOW), "2026-11-24T19:00:00Z")

    def test_the_last_day_is_the_24_hours_before_the_newest_game_finished(self):
        # Operator 2026-11-24: "to win analytics civvis self play, add 3 days
        # and 1 day options please. 1 day covers last 24 hrs". A batch runs
        # for six hours to a day and a half, so a day is counted game by
        # game, back from the moment the newest finished.
        self.assertEqual(research_page.RECENT, [("1", 1), ("3", 3)])
        hour = 3600.0
        now = self.NOW
        with tempfile.TemporaryDirectory() as scratch:
            root = pathlib.Path(scratch)
            # A batch from a week ago: in neither window, and its parts are
            # not opened (this one's would put a game at this very hour).
            self.batch(root, "20261117T000000Z-0001", self.HEADER, [(1, "science", 200)])
            self.part(root, "20261117T000000Z-0001", "part-1.jsonl", [(1, hour)], now)
            self.rows_written(root, "20261117T000000Z-0001", now - 7 * 24 * hour)
            # A batch with no parts, whose rows were last written 50 hours
            # ago: its games count from then.
            self.batch(root, "20261122T000000Z-0002", self.HEADER, [(2, "culture", 180), (3, "culture", 181)])
            self.rows_written(root, "20261122T000000Z-0002", now - 50 * hour)
            # The running batch, two workers. The first played games 4 to 7,
            # finishing 30 h, 24 h, 23 h and 1 h ago; the second game 8,
            # finishing now, and game 9, which reached no victory.
            self.batch(root, "20261123T120000Z-0003", self.HEADER, [
                (4, "science", 204), (5, "science", 205), (6, "diplomatic", 205), (7, "science", 204), (8, "score", 250),
            ])
            self.part(root, "20261123T120000Z-0003", "part-4.jsonl",
                      [(4, hour), (5, 6 * hour), (6, hour), (7, 22 * hour)], now - hour)
            self.part(root, "20261123T120000Z-0003", "part-8.jsonl", [(9, hour), (8, 5 * hour)], now)
            self.rows_written(root, "20261123T120000Z-0003", now - 60)
            snap = research_page.snapshot(root)
            last = snap["last"]
            self.assertEqual(last["to"], "2026-11-24T19:00:00Z")
            self.assertEqual(list(last["windows"]), ["1", "3"])
            day, three = last["windows"]["1"], last["windows"]["3"]
            # 24 hours: the games that finished 23 h and 1 h ago and now. The
            # one that finished exactly 24 hours before the newest is out.
            self.assertEqual((day["hours"], day["games"], day["from"]), (24, 3, "2026-11-23T20:00:00Z"))
            self.assertEqual(day["turns"], {"science": {"204": 1}, "diplomatic": {"205": 1}, "score": {"250": 1}})
            # 72 hours: those, the two before them and the batch of 50 hours ago.
            self.assertEqual((three["hours"], three["games"], three["from"]), (72, 7, "2026-11-22T17:00:00Z"))
            self.assertEqual(three["turns"]["science"], {"204": 2, "205": 1})
            self.assertEqual(three["turns"]["culture"], {"180": 1, "181": 1})
            # The batches are held as they were, whole.
            self.assertEqual([b["games"] for b in snap["batches"]], [1, 2, 5])
            # The file keeps a line per window after the batches and reads
            # back as it was written.
            text = research_page.written(snap)
            self.assertEqual(json.loads(text), snap)
            self.assertEqual(sum(line.startswith('   "') for line in text.splitlines()), 2)
            self.assertLess(text.index('"batches"'), text.index('"last"'))

            # As the page reads them: a window like any other, with the hours
            # it covers and the moment they run back from, before the longer
            # windows.
            recent = research_page.recent_windows(snap)
            self.assertEqual(list(recent), ["1", "3"])
            self.assertEqual(
                {key: recent["1"][key] for key in ("from", "to", "games", "hours", "until")},
                {"from": "2026-11-23", "to": "2026-11-24", "games": 3, "hours": 24, "until": "2026-11-24T19:00:00Z"},
            )
            self.assertEqual(recent["1"]["victories"]["science"]["games"], 1)
            self.assertEqual(recent["1"]["victories"]["science"]["median"], 204)
            self.assertEqual(recent["1"]["victories"]["score"]["turns"][249], 1)
            self.assertEqual((recent["3"]["from"], recent["3"]["games"], recent["3"]["hours"]), ("2026-11-22", 7, 72))
            kind = research_page.kind("CIVVIS self-play", research_page.self_play_groups(snap), recent)
            self.assertEqual(list(kind["windows"]), ["1", "3", "7", "30", "all"])
            # The longer windows are counted as before, by whole batches.
            self.assertEqual(kind["windows"]["7"]["games"], 7)
            self.assertEqual(kind["windows"]["all"]["games"], 8)
            # A snapshot from before these windows were kept has none, and
            # neither has a kind that is not self-play.
            self.assertEqual(research_page.recent_windows({"batches": snap["batches"]}), {})
            self.assertEqual(research_page.recent_windows({**snap, "last": {"to": "soon", "windows": last["windows"]}}), {})
            plain = research_page.kind("CIVVIS self-play", research_page.self_play_groups(snap))
            self.assertEqual(list(plain["windows"]), ["7", "30", "all"])
        self.assertIsNone(research_page.last_windows([]))

    def test_the_committed_snapshot_is_the_one_table(self):
        snap = json.loads((ROOT / research_page.SELF_PLAY).read_text(encoding="utf-8"))
        self.assertTrue(snap["batches"])
        self.assertRegex(snap["taken"], r"^\d{4}-\d{2}-\d{2}$")
        # It holds the last 24 and 72 hours already counted, and the page's
        # record offers them.
        last = snap["last"]
        self.assertRegex(last["to"], research_page.STAMPED.pattern)
        self.assertEqual(list(last["windows"]), [key for key, _ in research_page.RECENT])
        every = sum(batch["games"] for batch in snap["batches"])
        counts = []
        for (key, days), held in zip(research_page.RECENT, last["windows"].values()):
            self.assertEqual(held["hours"], 24 * days)
            self.assertEqual(sum(n for turns in held["turns"].values() for n in turns.values()), held["games"])
            self.assertLessEqual(set(held["turns"]), set(research_page.VICTORIES))
            span = research_page.stamped(last["to"]) - research_page.stamped(held["from"])
            self.assertTrue(datetime.timedelta(0) <= span < datetime.timedelta(hours=24 * days), (key, span))
            counts.append(held["games"])
        self.assertTrue(0 < counts[0] <= counts[1] <= every, counts)
        self.assertEqual(list(research_page.recent_windows(snap)), ["1", "3"])
        for batch in snap["batches"]:
            self.assertRegex(batch["batch"], research_page.BATCH.pattern)
            counted = sum(n for turns in batch["turns"].values() for n in turns.values())
            self.assertEqual(counted, batch["games"])
            self.assertLessEqual(set(batch["turns"]), set(research_page.VICTORIES))
            # 251 is a victory found as turn 250 ended; `per_turn` counts it on 250.
            self.assertTrue(all(1 <= int(turn) <= 251 for turns in batch["turns"].values() for turn in turns))


class RunSummaries(unittest.TestCase):
    """`summaries`: what each run's summary says, asked of the run's own
    directory, so that `runs` is read once however many runs are asked for."""

    FILES = {
        "results.jsonl": "",
        "runs/README.md": "a file among the runs, which is not a run\n",
        "runs/a/summary.json": json.dumps({"speed": "GAMESPEED_ONLINE", "max_turns": 250}),
        "runs/a/events.jsonl.gz": "the log of a",
        "runs/b/events.jsonl.gz": "a run with a log and no summary",
        "runs/c/summary.json": "{ not json",
        "runs/d/summary.json": json.dumps(["a", "list"]),
        "runs/e with a space/summary.json": json.dumps({"speed": "GAMESPEED_QUICK", "max_turns": 330}),
        "runs/f/summary.json": json.dumps({"speed": "GAMESPEED_STANDARD"}),
        "runs/f/deeper/summary.json": json.dumps({"speed": "not this one"}),
        # A name git writes in quotes where it is not asked for names as they are.
        'runs/g "quoted"/summary.json': json.dumps({"speed": "GAMESPEED_EPIC"}),
    }

    def ledger(self, files: dict | None = None) -> pathlib.Path:
        scratch = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, scratch, ignore_errors=True)
        git = lambda *args: subprocess.run(["git", "-C", str(scratch), *args], check=True, capture_output=True, text=True)
        git("init", "-q")
        for path, text in (self.FILES if files is None else files).items():
            (scratch / path).parent.mkdir(parents=True, exist_ok=True)
            (scratch / path).write_text(text, encoding="utf-8")
        git("add", "-A")
        git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "ledger")
        git("update-ref", "refs/remotes/origin/ledger", "HEAD")
        return scratch

    def speed(self, summary: dict):
        return summary.get("speed")

    def test_each_run_that_has_a_readable_summary_is_answered(self):
        source = self.ledger()
        asked = ["f", "no such run", "a", "b", "c", "d", "e with a space", "README.md", "a", "f/deeper", 'g "quoted"']
        self.assertEqual(research_page.summaries(source, asked, self.speed), {
            "a": "GAMESPEED_ONLINE", "e with a space": "GAMESPEED_QUICK", "f": "GAMESPEED_STANDARD",
            'g "quoted"': "GAMESPEED_EPIC",
            # A name that is a path below a run is asked by its path, as every name was.
            "f/deeper": "not this one"})
        self.assertEqual(research_page.summaries(source, ["a/nothing", "f/deeper", "/a", "a/", "f"], self.speed),
                         {"f/deeper": "not this one", "f": "GAMESPEED_STANDARD"})
        # Each answer is its own run's, whatever stands between two of them.
        both = lambda summary: (summary.get("speed"), summary.get("max_turns"))  # noqa: E731
        self.assertEqual(research_page.summaries(source, ["b", "e with a space", "c", "a", "d", "f"], both), {
            "e with a space": ("GAMESPEED_QUICK", 330), "a": ("GAMESPEED_ONLINE", 250), "f": ("GAMESPEED_STANDARD", None)})
        self.assertEqual(research_page.summaries(source, [], self.speed), {})
        self.assertEqual(research_page.summaries(source, ["no such run", "b"], self.speed), {})
        self.assertEqual(research_page.limits(source, ["a", "f"]), {"a": ("GAMESPEED_ONLINE", 250), "f": ("GAMESPEED_STANDARD", None)})

    def test_every_key_a_script_asks_a_summary_for_is_kept_for_the_publish(self):
        """The publish reads summaries cut to `_SUMMARY_KEEP_KEYS`, so a key
        left out is missing there and nowhere else: `finished_utc` was, and
        222 games' invasions were unknown on the test pages of 2026-12-24."""
        asked: dict[str, set[str]] = {}
        for path in sorted(pathlib.Path(research_page.__file__).parent.glob("*.py")):
            if path.name.endswith("_test.py"):
                continue
            tree = ast.parse(path.read_text(encoding="utf-8"))
            # A summary is `summary` wherever a script reads one, but for the
            # lambdas given to `summaries`, which name it as they like.
            names = {"summary"} | {
                given.args.args[0].arg for call in ast.walk(tree) if isinstance(call, ast.Call)
                and getattr(call.func, "attr", getattr(call.func, "id", "")) == "summaries"
                for given in call.args if isinstance(given, ast.Lambda)}
            of = lambda node: isinstance(node, ast.Name) and node.id in names  # noqa: E731
            for node in ast.walk(tree):
                key = None
                if isinstance(node, ast.Call) and isinstance(node.func, ast.Attribute) and node.func.attr == "get" and of(node.func.value):
                    key = node.args[0]
                elif isinstance(node, ast.Compare) and isinstance(node.ops[0], (ast.In, ast.NotIn)) and of(node.comparators[0]):
                    key = node.left
                elif isinstance(node, ast.Subscript) and of(node.value):
                    key = node.slice
                if isinstance(key, ast.Constant) and isinstance(key.value, str):
                    asked.setdefault(key.value, set()).add(f"{path.name}:{node.lineno}")
        self.assertGreater(len(asked), 20)
        kept = research_page._SUMMARY_KEEP_KEYS
        self.assertEqual({key: sorted(where) for key, where in asked.items() if key not in kept}, {})
        self.assertEqual(kept - set(asked), set(), "kept for no script")

    def test_fill_cache_extracts_incrementally_and_reuses_cached_summaries(self):
        source = self.ledger()
        with tempfile.TemporaryDirectory() as cache_dir, mock.patch.dict(os.environ, {"CIVVIS_FILL_CACHE": cache_dir}):
            research_page._SUMMARY_EXTRACTS.clear()
            first = research_page.summaries(source, ["a", "f/deeper"], self.speed)
            self.assertEqual(first, {"a": "GAMESPEED_ONLINE", "f/deeper": "not this one"})
            # Second call in a fresh process state (cleared in-memory dict) reads from disk without cat-file.
            research_page._SUMMARY_EXTRACTS.clear()
            calls, real = [], subprocess.run

            def recorded(argv, **more):
                calls.append(argv[3:])
                return real(argv, **more)

            with mock.patch.object(research_page.subprocess, "run", recorded):
                second = research_page.summaries(source, ["a"], self.speed)
            self.assertEqual(second, {"a": "GAMESPEED_ONLINE"})
            self.assertFalse(any(argv[:1] == ["cat-file"] for argv in calls))
            # Asking for an unseen tag fetches only the missing tag and merges into the cache.
            calls.clear()
            with mock.patch.object(research_page.subprocess, "run", recorded):
                third = research_page.summaries(source, ["a", "f"], self.speed)
            self.assertEqual(third, {"a": "GAMESPEED_ONLINE", "f": "GAMESPEED_STANDARD"})
            self.assertEqual(sum(1 for argv in calls if argv[:1] == ["cat-file"]), 1)

    def test_level_groups_and_build_games_deduplicate_resumes_and_drop_modded_runs(self):
        rows = [
            {"tag": "civvis-20261215T010000Z", "outcome": "unfinished", "difficulty": "DIFFICULTY_DEITY",
             "players": 6, "map": "Continents.lua", "civ": "CIVILIZATION_ROME"},
            {"tag": "civvis-20261215T010000Z-cont1", "outcome": "win", "victory": "VICTORY_TECHNOLOGY",
             "turns": 180, "difficulty": "DIFFICULTY_DEITY", "players": 6, "map": "Continents.lua",
             "civ": "CIVILIZATION_ROME"},
            {"tag": "civvis-20261215T020000Z", "outcome": "win", "victory": "VICTORY_TECHNOLOGY",
             "turns": 175, "difficulty": "DIFFICULTY_DEITY", "players": 6, "map": "Continents.lua",
             "civ": "CIVILIZATION_GREECE"},
            {"tag": "civvis-20261215T030000Z", "outcome": "win", "victory": "VICTORY_TECHNOLOGY",
             "turns": 100, "difficulty": "DIFFICULTY_DEITY", "players": 6, "map": "Continents.lua",
             "max_turns": 150, "civ": "CIVILIZATION_JAPAN"},
        ]
        lg = research_page.level_groups(rows, limit=lambda tags: {t: ("GAMESPEED_ONLINE", 250) for t in tags})
        self.assertEqual(sum(g["games"] for g in lg[8]), 2)
        bg = research_page.build_games(rows, modded_tags=frozenset({"civvis-20261215T020000Z"}))
        self.assertEqual([g[0] for g in bg], ["civvis-20261215T010000Z"])

    def test_the_runs_are_listed_once_and_each_summary_asked_of_its_own_directory(self):
        """By its path from the top of the branch, each summary has git read
        `runs` again, and `runs` holds every run."""
        source = self.ledger()
        calls, real = [], subprocess.run

        def recorded(argv, **more):
            calls.append((argv[3:], more.get("input")))
            return real(argv, **more)

        with mock.patch.object(research_page.subprocess, "run", recorded):
            found = research_page.summaries(source, ["a", "b", "no such run", "e with a space", "f/deeper", "f"], self.speed)
        self.assertEqual(sorted(found), ["a", "e with a space", "f", "f/deeper"])
        self.assertEqual([argv for argv, _ in calls], [["ls-tree", "-z", "refs/remotes/origin/ledger:runs"], ["cat-file", "--batch"]])
        lines = calls[1][1].decode().splitlines()
        by_path = "refs/remotes/origin/ledger:runs/f/deeper/summary.json"
        self.assertEqual(lines.pop(3), by_path)               # the one name that is not a directory of `runs`
        self.assertEqual(len(lines), 4)                       # the four runs `runs` lists, and not the one it does not
        for line in lines:
            self.assertRegex(line, r"^[0-9a-f]{40}:summary\.json$")
        trees = research_page.run_trees(source)
        self.assertEqual(lines, [f"{trees[tag]}:summary.json" for tag in ("a", "b", "e with a space", "f")])

    def test_the_runs_are_the_directories_of_runs_and_nothing_else(self):
        source = self.ledger()
        trees = research_page.run_trees(source)
        self.assertEqual(sorted(trees), ["a", "b", "c", "d", "e with a space", "f", 'g "quoted"'])
        for tag, tree in trees.items():
            shown = subprocess.run(["git", "-C", str(source), "rev-parse", f"refs/remotes/origin/ledger:runs/{tag}"],
                                   check=True, capture_output=True, text=True)
            self.assertEqual(tree, shown.stdout.strip())

    def test_no_ledger_is_no_answer_and_nothing_more_is_asked(self):
        scratch = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, scratch, ignore_errors=True)
        subprocess.run(["git", "-C", str(scratch), "init", "-q"], check=True, capture_output=True)
        calls, real = [], subprocess.run

        def recorded(argv, **more):
            calls.append(argv[3:])
            return real(argv, **more)

        for source in (scratch, scratch / "not a directory at all", self.ledger({"results.jsonl": ""})):
            with self.subTest(source=source.name), mock.patch.object(research_page.subprocess, "run", recorded):
                calls.clear()
                self.assertEqual(research_page.run_trees(source), {})
                self.assertEqual(research_page.summaries(source, ["a"], self.speed), {})
                self.assertEqual([argv[0] for argv in calls], ["ls-tree", "ls-tree"])
        with mock.patch.object(research_page.subprocess, "run", side_effect=OSError("no git")):
            self.assertEqual(research_page.run_trees(scratch), {})
            self.assertEqual(research_page.summaries(scratch, ["a"], self.speed), {})

    def test_the_two_addresses_are_one_address_in_two_parts(self):
        self.assertEqual(research_page.RUNS_REF, "refs/remotes/origin/ledger:runs")
        self.assertEqual(research_page.RUNS_REF + "/{tag}/" + research_page.SUMMARY_IN_RUN.split(":", 1)[1].strip(),
                         research_page.SUMMARY_REF)
        self.assertEqual(research_page.SUMMARY_IN_RUN.format(tree="0" * 40), "0" * 40 + ":summary.json\n")


class Page(unittest.TestCase):
    def test_the_page_carries_one_empty_slot_and_publishing_fills_it(self):
        self.assertEqual(PAGE.count('<script type="application/json" id="research-data">null</script>'), 1)
        data = {"turns": 250, "victories": ["science"], "self_play": {"name": "</script><b>x"}, "levels": {}, "level": 8}
        filled = research_page.fill(PAGE, data)
        self.assertEqual(filled.count("</script>"), PAGE.count("</script>"))
        self.assertEqual(json.loads(research_page.SLOT.search(filled)[2]), data)
        self.assertEqual(research_page.SLOT.sub("", filled), research_page.SLOT.sub("", PAGE))
        for line in (
            'research_page="$source_tree/beta/research.html"',
            'if [ -f "$research_page" ]; then',
            # At the address the page states itself, which is where its
            # relative links are right; `research` is where a revision from
            # before pages said so had it.
            'research_at="$(address "$research_page" research)"',
            'cp "$research_page" "$out/$research_at/index.html"',
            'fill research_page.py "$out/$research_at/index.html"',
            'pages+=("$research_at")',
        ):
            self.assertIn(line, PUBLISH)
        # The address follows the page's name in the site list (operator
        # 2026-11-23: "clean up the URL please. standardized. please remove
        # research from the url"): Win Analytics, under Charts/.
        self.assertIn('<link rel="canonical" href="https://civvis.ai/charts/win-analytics/">', PAGE)
        # Authored lane-relative: nothing in it links the site root.
        self.assertEqual(re.findall(r'(?:href|src)="(/[^"]*)"', PAGE), [])

    def test_a_page_from_before_the_level_picker_is_sent_the_deity_games_where_it_reads_them(self):
        # Until 2026-11-22 the stable lane served its own revision's page
        # with head's figures (`publish.sh` took the page from `$source_tree`
        # and the script from `$repo_root`), and a page that read the Deity
        # games under `deity` (up to 2026-11-21), sent only `levels`, would
        # have shown its Deity charts empty until the next promotion. A lane
        # is now filled by its own revision's script, so the two always
        # agree; `for_page` still sends an older page what it reads.
        self.assertIn('research_page="$source_tree/beta/research.html"', PUBLISH)
        self.assertIn('fill research_page.py "$out/$research_at/index.html"', PUBLISH)
        self.assertNotIn('"$repo_root/beta/research', PUBLISH)
        deity = {"name": "CIVVIS vs Lv 8 Deity AI", "windows": {"7": {"games": 3}, "30": {"games": 3}, "all": {"games": 3}}}
        king = {"name": "CIVVIS vs Lv 5 King AI", "windows": {"7": {"games": 1}, "30": {"games": 1}, "all": {"games": 1}}}
        rates = {"to": "2026-11-22 04:00Z", "days": [1, 3, 7, 30], "games": 2, "tables": {"off": {"games": 2, "levels": []}, "on": {"games": 0, "levels": []}}}
        data = {"turns": 250, "victories": ["science"], "self_play": None, "self_play_taken": "", "levels": {"5": king, "8": deity}, "level": 8,
                "tournament_rates": rates}
        old = '<html><script type="application/json" id="research-data">null</script><script>data["deity"]</script></html>'
        sent = research_page.for_page(old, data)
        self.assertEqual(sent["deity"], {"name": "CIVVIS vs Deity AI", "windows": deity["windows"]})
        self.assertNotIn("levels", sent)
        self.assertNotIn("level", sent)
        # Nor the table of win rates, which it has no place for either.
        self.assertNotIn("tournament_rates", sent)
        self.assertEqual((sent["turns"], sent["victories"], sent["self_play"]), (250, ["science"], None))
        # No Deity games: the old page is told so, as it always was.
        self.assertIsNone(research_page.for_page(old, {**data, "levels": {"5": king}, "level": 5})["deity"])
        self.assertIsNone(research_page.for_page(old, None))
        # This revision's page has the picker and is sent the record whole.
        self.assertEqual(PAGE.count(research_page.LEVEL_PICKER), 1)
        self.assertEqual(research_page.for_page(PAGE, data), data)
        # And that is what publishing writes into each: the same record, in
        # the shape the page on disk reads.
        with tempfile.TemporaryDirectory() as scratch:
            rows = [
                run("civvis-20261120T100000Z", "rival_victory", 185, "VICTORY_TECHNOLOGY"),
                run("civvis-20261101T050000Z", "win", 233, "VICTORY_TECHNOLOGY", difficulty="DIFFICULTY_KING"),
            ]
            source = GamesAgainstTheAI().ledger(scratch, rows)
            said = io.StringIO()
            for name, page in (("old.html", old), ("new.html", PAGE)):
                (source / name).write_text(page, encoding="utf-8")
                with contextlib.redirect_stderr(said):
                    self.assertEqual(research_page.main(["research_page.py", scratch, str(source / name)]), 0)
            sent_old = json.loads(research_page.SLOT.search((source / "old.html").read_text(encoding="utf-8"))[2])
            sent_new = json.loads(research_page.SLOT.search((source / "new.html").read_text(encoding="utf-8"))[2])
        self.assertEqual(sent_old["deity"]["windows"], sent_new["levels"]["8"]["windows"])
        self.assertNotIn("levels", sent_old)
        self.assertEqual((list(sent_new["levels"]), sent_new["level"], "deity" in sent_new), (["5", "8"], 8, False))
        self.assertIn("wrote 1 CIVVIS vs Deity AI games into", said.getvalue())
        self.assertIn("wrote 1 CIVVIS vs Lv 5 King AI games and 1 CIVVIS vs Lv 8 Deity AI games into", said.getvalue())

    def test_without_figures_the_page_says_so(self):
        with tempfile.TemporaryDirectory() as empty:
            source = pathlib.Path(empty)
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertIsNone(research_page.research(source))
            page = source / "index.html"
            page.write_text(PAGE, encoding="utf-8")
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(research_page.main(["research_page.py", empty, str(page)]), 0)
            self.assertEqual(research_page.SLOT.search(page.read_text(encoding="utf-8"))[2], "null")
            page.write_text("<html>no slot</html>", encoding="utf-8")
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(research_page.main(["research_page.py", empty, str(page)]), 0)
            self.assertEqual(page.read_text(encoding="utf-8"), "<html>no slot</html>")
        self.assertIn('<p class="res-empty" id="res-empty">This copy of the page has no figures.', PAGE)
        self.assertIn('<div class="res-record" id="res-record" hidden>', PAGE)
        self.assertIn("if (!data) return;", PAGE)

    def test_the_page_draws_from_data_and_trusts_none_of_it_as_markup(self):
        self.assertNotIn("innerHTML", PAGE)
        self.assertNotIn("insertAdjacentHTML", PAGE)
        # The two kinds of game's charts. Each victory's timing and the
        # figures moved to Unreviewed Gen AI Charts on 2026-11-26
        # (`test_each_victorys_timing_and_the_figures_moved_to_random_ai_charts`).
        for piece in ('id="res-kind-self_play"', 'id="res-kind-ai"'):
            self.assertIn(piece, PAGE)

    def worded(self, text: str, level: int = research_page.OPENING_LEVEL) -> str:
        """A sentence of the page for one level, as its script's `worded`
        writes it: `{level}` is "Lv 8 Deity", `{rung}` is "Deity" and both
        `{ais}` and `{ai}` are "AI", its rivals being the game's own."""
        rung = home_rankings.CIV6_RUNGS[level - 1].title()
        return text.replace("{ais}", "AI").replace("{ai}", "AI").replace("{level}", f"Lv {level} {rung}").replace("{rung}", rung)

    def test_the_games_against_the_ai_are_drawn_by_every_victory_then_by_each_sides_wins(self):
        # Operator 2026-11-21: "on civvis vs deity ai, start with all
        # victories by type along timeline, then just the deity ai wins, then
        # the civvis wins, then the civvis self play stuff".
        # The script draws its column charts off one list in that order. The
        # three charts of the games against the AI are named for the level
        # chosen.
        charts = re.findall(r'\{ id: "([\w-]+)", kind: "(\w+)", side: "(\w+)", label: "([^"]+)"', PAGE)
        self.assertEqual(
            charts,
            [
                ("ai", "ai", "all", "CIVVIS vs {level} {ais}: all games"),
                ("ai-rival", "ai", "rival", "CIVVIS vs {level} {ais}: {rung} {ai} wins"),
                ("ai-civvis", "ai", "civvis", "CIVVIS vs {level} {ais}: CIVVIS wins"),
                ("self_play", "self_play", "all", "CIVVIS self-play"),
            ],
        )
        # The charts of one kind share a scale, so the two sides' charts
        # stand against the first; self-play has its own.
        # ... but for CIVVIS's wins, on a scale of their own since 2026-12-23
        # (`test_civvis_wins_are_drawn_on_their_own_scale_and_say_so`).
        self.assertIn("for (const chart of CHARTS) drawStacks(chart, ymax[scaleOf(chart)]);", PAGE)
        # On the page a chart stands under its kind's name, so its title
        # there is the short one, `head`; `label` is the whole name.
        heads = re.findall(r'\{ id: "([\w-]+)", kind: "\w+", side: "\w+", label: "[^"]+", head: "([^"]+)"', PAGE)
        self.assertEqual(
            heads,
            [
                ("ai", "Turn Length and Victory Type Histogram of All Games"),
                ("ai-rival", "{rung} {ai} wins"),
                ("ai-civvis", "CIVVIS wins against {rung} {ais}"),
                ("self_play", "When they end"),
            ],
        )
        self.assertIn('box.querySelector("[data-title]").textContent = worded(chart.head);', PAGE)
        # Each chart of the markup the script fills stands under the title
        # the list gives it for the level the page opens on.
        at = {}
        for name, head in heads:
            box = (
                f'<div class="res-kind" id="res-kind-{name}">\n              <h3 class="res-kind-title">'
                f"<span data-title>{self.worded(head)}</span> <small data-count></small></h3>"
            )
            self.assertEqual(PAGE.count(box), 1, name)
            at[name] = PAGE.index(box)
        self.assertEqual(PAGE.count('<div class="res-kind" id="res-kind-'), len(charts))
        # On the page the graphs are one wide column in this order (operator
        # 2026-11-22: "at the very top, we should have a wide civvis self
        # play graph. below it, the civvis vs lv 8 deity ai. then deity ai
        # wins, and civvis wins"): self-play's chart of every victory is the
        # first chart of the page, and the three of the games against the AI
        # follow it as the list has them.
        graphs = PAGE.index('<div class="res-graphs">')
        own, ai = PAGE.index('<section class="res-block" id="res-side-self_play"'), PAGE.index('<section class="res-block" id="res-side-ai"')
        places = [graphs, own, at["self_play"], ai, at["ai"], at["ai-rival"], at["ai-civvis"]]
        self.assertEqual(places, sorted(places))
        self.assertEqual(PAGE.index('class="res-kind"'), at["self_play"] + len("<div "))
        # One thing stands over the graphs and the rankings besides the
        # page's own opening lines, the benchmark against the game's own AI
        # (operator 2026-11-23: "at the top of win analytics, we should have
        # a last 1 day win rate col, last 3 days, last 7 days, last 30 days
        # ... a table on the left the is with diplo excluded and a table on
        # the right that allows diplo wins";
        # `test_the_benchmark_stands_over_the_graphs_as_three_tables`): one
        # block across the page, its two tables side by side and the third
        # (2026-11-27) under the left one. The tree of
        # build orders stood over it on 2026-11-23 and is on Civ Analytics
        # since (`test_the_build_orders_stand_as_a_tree_a_reader_opens_on_civ_analytics`).
        # Nothing else is over the graphs' column, whose first block is
        # self-play's. The key to the colours and the span of a column are
        # over the first chart, in its panel.
        over = PAGE[PAGE.index('<div class="res-record" id="res-record" hidden>') : graphs]
        self.assertEqual((over.count('class="res-section"'), over.count("<h2"), over.count("<section")), (4, 1, 1))
        self.assertNotIn("res-side-builds", PAGE)
        self.assertNotIn("res-kind", over)
        self.assertEqual(PAGE[graphs:own].strip(), '<div class="res-graphs">')
        key = PAGE[own : at["self_play"]]
        self.assertIn('<ul class="res-legend" id="res-legend" aria-label="Victory types"></ul>', key)
        self.assertIn('<div class="res-seg" id="res-span">', key)
        # The graphs' column is the page's width: the rankings that stood to
        # its right are on ELO Rankings and Civ Analytics since 2026-11-23.
        self.assertIn(".res-layout { display: grid; grid-template-columns: minmax(0, 1fr); gap: 16px; align-items: start; min-width: 0; }", PAGE)
        self.assertNotIn("res-lists", PAGE)
        for gone in ("res-sides", 'class="res-side"', "res-side-body", 'id="res-when"', "subgrid"):
            self.assertNotIn(gone, PAGE)
        # The two sides' charts are the first one split by who won: what is
        # not CIVVIS's win on a turn is the AI's, and every column is a
        # share of all the games counted, so the two add up to the first.
        self.assertIn('if (side === "civvis") return won;', PAGE)
        self.assertIn("return all.map((n, i) => Math.max(0, (Number(n) || 0) - (Number(won[i]) || 0)));", PAGE)
        self.assertIn("const h = y(0) - y(s.bins[v][i] / s.w.games);", PAGE)

    def test_each_victorys_timing_and_the_figures_moved_to_random_ai_charts(self):
        # Operator 2026-11-25: "please add another chart to the end of
        # charts/ called random ai charts. please move all the ai generated
        # charts that i havent approved of or we have discussed to here."
        # Each victory's timing (a small chart per victory, the games against
        # the AI and self-play as two lines) and the figures (a table per
        # victory, every span of turns as a table, and how they are counted)
        # stood under the graphs here; they are on Unreviewed Gen AI Charts now, read
        # off the same record (`research_page.py` still writes it whole).
        # Nothing of them is left on Win Analytics: not their markup, their
        # rules or their script.
        for gone in (
            'id="res-each"', 'id="res-timing"', "Each victory&#8217;s timing", "res-panel", "res-cross", "is-wash",
            'id="res-table"', 'id="res-summary"', 'id="res-spans"', 'id="res-note-ai"', 'id="res-note-self"',
            "res-details", "Every span of turns as a table", "Median turn", "Busiest span",
            "drawTiming", "drawTables", "const KINDS", "const LABEL", "busiest",
        ):
            self.assertNotIn(gone, PAGE)
        # The column charts no longer point a reader at tables below them.
        self.assertNotIn("in the tables below", PAGE)
        # What the graphs read still counts what the moved charts read.
        for kept in ("const win = (kind) => {", "const binned = (turns, span) => {", "const sided = (vic, side) => {"):
            self.assertIn(kept, PAGE)

    def test_each_kind_of_game_counts_a_window_of_its_own_and_the_ai_games_open_on_30_days(self):
        # Operator 2026-11-22: "default civvis vs ai stuff to last 30 days.
        # higher levels finish faster". The games against the AI open on
        # their last 30 days; self-play, thousands of games a week, stays on
        # its last 7. So each kind has its own control, in its own head, and
        # the script counts each kind by its own choice.
        windows = re.findall(
            r'<div class="res-seg" id="res-window-(\w+)">\s*(?:<!--.*?-->\s*'
            r'<button type="button"(?: title="[^"]*")? data-window="1" aria-pressed="false">(?:Last |<span class="res-wide">Last </span>)1 day</button>\s*'
            r'<button type="button"(?: title="[^"]*")? data-window="3" aria-pressed="false">(?:Last |<span class="res-wide">Last </span>)3 days</button>\s*)?'
            r'<button type="button"(?: title="[^"]*")? data-window="7" aria-pressed="(true|false)">(?:Last |<span class="res-wide">Last </span>)7 days</button>\s*'
            r'<button type="button"(?: title="[^"]*")? data-window="30" aria-pressed="(true|false)">(?:Last |<span class="res-wide">Last </span>)30 days</button>\s*'
            r'<button type="button"(?: title="[^"]*")? data-window="all" aria-pressed="(true|false)">(?:Every game|All)</button>\s*</div>',
            PAGE,
            re.S,
        )
        # The benchmark over them, the first thing on the page, has none
        # since 2026-11-23: its tables list their windows side by side.
        self.assertEqual(
            windows,
            [("self_play", "true", "false", "false"), ("ai", "false", "true", "false")],
        )
        self.assertNotIn('id="res-window"', PAGE)
        self.assertIn("return games && games.windows ? games.windows[state.windows[kind]] : null;", PAGE)
        self.assertIn('choose(group.id, "data-window", (value) => { state.windows[kind] = value; });', PAGE)
        self.assertNotIn("state.window ", PAGE)
        self.assertNotIn("state.window]", PAGE)
        # Each control stands in the head of the kind it counts, after the
        # kind's name and before its charts.
        for kind, name in (("self_play", "res-title-self_play"), ("ai", "res-title-ai")):
            head = PAGE[PAGE.index(f'<section class="res-block" id="res-side-{kind}"') :]
            head = head[: head.index("</header>")]
            self.assertLess(head.index(f'id="{name}"'), head.index(f'id="res-window-{kind}"'), kind)
        # The record holds every window a control can ask for, for each kind
        # and at every level (`research_page.kind`).
        self.assertEqual([key for key, _ in research_page.WINDOWS], ["7", "30", "all"])
        self.assertEqual(sorted(set(re.findall(r'data-window="(\w+)"', PAGE))), ["1", "3", "30", "7", "all"])

    def test_self_play_alone_offers_its_last_day_and_its_last_three(self):
        # Operator 2026-11-24: "to win analytics civvis self play, add 3 days
        # and 1 day options please. 1 day covers last 24 hrs". Two more
        # choices in self-play's control, shortest first, and none in the
        # control of the games against the AI.
        def offered(kind: str) -> list:
            control = PAGE[PAGE.index(f'<div class="res-seg" id="res-window-{kind}">') :]
            control = control[: control.index("</div>")]
            found = re.findall(r'<button type="button"(?: title="[^"]*")? data-window="(\w+)" aria-pressed="(?:true|false)">(.+?)</button>', control)
            # Self-play's five lose their "Last" on a phone, so it stands in
            # a span of its own there; read, a choice says the same.
            return [(window, said.replace('<span class="res-wide">Last </span>', "Last ")) for window, said in found]

        self.assertEqual(
            offered("self_play"),
            [("1", "Last 1 day"), ("3", "Last 3 days"), ("7", "Last 7 days"), ("30", "Last 30 days"), ("all", "All")],
        )
        self.assertEqual(offered("ai"), [("7", "Last 7 days"), ("30", "Last 30 days"), ("all", "Every game")])
        # The record holds what the control offers, under the same names.
        self.assertEqual(
            [key for key, _ in research_page.RECENT] + [key for key, _ in research_page.WINDOWS],
            [key for key, _ in offered("self_play")],
        )
        # Self-play still opens on its last 7 days.
        control = PAGE[PAGE.index('id="res-window-self_play"') :]
        control = control[: control.index("</div>")]
        self.assertIn('data-window="7" aria-pressed="true"><span class="res-wide">Last </span>7 days</button>', control)
        self.assertEqual(control.count('aria-pressed="true"'), 1)
        # Five choices are wider than a phone: there each loses its "Last",
        # and narrower still the control scrolls in its own width.
        self.assertEqual(control.count('<span class="res-wide">Last </span>'), 4)
        self.assertIn("#res-window-self_play { max-width: 100%; overflow-x: auto; }", PAGE)
        self.assertRegex(
            PAGE,
            r"@media \(max-width: 479px\) \{\s*#res-window-self_play \.res-wide \{ display: none; \}\s*"
            r"#res-window-self_play button \{ padding: 0 8px; \}\s*\}",
        )
        # Under the title the page says what a day is: the hours, and the
        # moment they run back from.
        self.assertIn(
            'if (w.hours && w.until) return w.hours + " hours to " + day(w.to) + ", " + String(w.until).slice(11, 16) + " UTC";',
            PAGE,
        )
        # A window the record does not hold (a snapshot from before these
        # were counted) is not offered.
        self.assertIn(
            'if (kind === "self_play") button.hidden = !(data.self_play && data.self_play.windows '
            "&& data.self_play.windows[button.dataset.window]);",
            PAGE,
        )

    def test_the_benchmark_tables_name_their_games_and_no_par_note_stands_over_them(self):
        # Operator 2026-11-26: "drop the expected win rate thing warning
        # message and just add to the title: 6P Continents Online for the
        # first. 2nd is 6P Continents Online, Diplo Off". The big note of the
        # 1/6 par (operator 2026-11-24: "add a big note to firaxis civ 6
        # benchmark that expected win rate for a 6P game is 1/6 or 16.7%")
        # is gone, rule and all. Between the benchmark's head and its two
        # tables stands one line and no more: what the tables say (operator
        # 2026-12-24, asked whether a one-line answer may stand there: "sure").
        # Each table's title ends with the games it counts. The par still shades every cell (the test after this one).
        # Later that day the titles became only those games: "remove the
        # diplo vicotry alloewd and diplo vicotry off parts of the title.
        # leave diplo off at the end of the second". The third table, from
        # 2026-11-27 ("add a third category to the tournament for lv 8 deity
        # no diplo no religion"), is named the same way.
        side = PAGE.index('<section class="res-block" id="res-side-tourney" aria-labelledby="res-title-tourney">')
        block = PAGE[side : PAGE.index("</section>", side)]
        between = block[block.index("</header>") + len("</header>") : block.index('<div class="res-bench-pair">')]
        self.assertEqual(re.sub(r"<!--.*?-->", "", between, flags=re.S).strip(), '<p class="res-say" id="res-say-tourney" hidden></p>')
        for gone in ("res-bench-par", "Expected win rate", "beats the Firaxis AI", "Diplomatic victory allowed ·", "Diplomatic victory off ·"):
            self.assertNotIn(gone, PAGE)
        for name, title in (
            ("on", "6P Continents Online"),
            ("off", "6P Continents Online, Diplo Off"),
            ("religion_off", "6P Continents Online, Diplo Off, Religion Off"),
            ("duel", "2P Pangaea Online, only Domination, Score"),
        ):
            self.assertIn(f'<h3 class="res-bench-title" id="res-title-rates-{name}">{title} <small id="res-rates-count-{name}"></small></h3>', block)

    def test_a_benchmark_cell_is_shaded_by_its_rate_against_the_par(self):
        # Operator 2026-11-24: "we should highlight the winr ate by level.
        # white for 16.7% - dark green for 100% win rare. white to red for
        # 16.7 -> 0. bxakground of the cells please. 16.7 is 1/6 expected
        # win rate." Every cell with games in it takes the shade of its
        # exact rate as its background, and the text that reads on it; a
        # cell with no game keeps the page's dark and its dash.
        self.assertIn("const PAR = 1 / 6, PAR_WHITE = [255, 255, 255], PAR_GREEN = [22, 101, 52], PAR_RED = [220, 38, 38];", PAGE)
        self.assertIn(
            '            if (games) td.append(" ", el("small", "", "(" + fmt(games) + ")"));\n'
            "            if (rated) Object.assign(td.style, shade(wins / games, name === \"duel\" ? 1 / 2 : PAR));\n",
            PAGE,
        )
        # Tiles stand apart, the games in brackets take the tile's text
        # colour, and the rules stay the benchmark's own.
        self.assertIn(".res-rates { border-collapse: separate; border-spacing: 3px; }", PAGE)
        self.assertIn(".res-rates td.is-rate small { color: inherit; opacity: 0.75; }", PAGE)
        self.assertIn("White marks par: 16.7% for a six-player game and 50% for a duel, deepening to dark green at 100% and to red at 0%.", PAGE)

    @unittest.skipUnless(shutil.which("node"), "needs node to run the page's shade")
    def test_the_shade_is_white_at_the_par_dark_green_at_100_and_red_at_0(self):
        start = PAGE.index("    const PAR = 1 / 6,")
        script = PAGE[start : PAGE.index("    const BENCH", start)]
        rates = [0, 0.05, 1 / 6, 0.4, 1]
        out = subprocess.run(
            ["node", "-e", script + f"console.log(JSON.stringify([...{rates}.map(x => shade(x)), shade(0.5, 0.5)]));"],
            check=True, capture_output=True, text=True,
        ).stdout
        red, pink, par, green, deep, duel_par = json.loads(out)
        self.assertEqual(red, {"background": "rgb(220, 38, 38)", "color": "#fff"})
        self.assertEqual(par, {"background": "rgb(255, 255, 255)", "color": "#101820"})
        self.assertEqual(duel_par, par)
        self.assertEqual(deep, {"background": "rgb(22, 101, 52)", "color": "#fff"})
        # Between, the mix is straight: 5% is 70% of the way to red, 40%
        # 28% of the way to dark green, and both still read in dark text.
        self.assertEqual(pink, {"background": "rgb(231, 103, 103)", "color": "#101820"})
        self.assertEqual(green, {"background": "rgb(190, 212, 198)", "color": "#101820"})

    @unittest.skipUnless(shutil.which("node"), "needs node to run the page's stall note")
    def test_two_hours_or_more_since_the_newest_game_is_said(self):
        # 2026-12-09: the live host stopped at 06:24 UTC and the charts read
        # its last game for hours with nothing to say so.
        start = PAGE.index("    const stalled = (to, now, since) => {")
        script = "const fmt = (n) => Number(n).toLocaleString('en-US');" + PAGE[start : PAGE.index("    };", start) + 6]
        at = "Date.parse('2026-12-09T06:24Z')"
        out = subprocess.run(
            ["node", "-e", script + f"console.log(JSON.stringify([stalled('2026-12-09 06:24Z', {at} + 119 * 6e4),"
             f" stalled('2026-12-09 06:24Z', {at} + 3.7 * 36e5), stalled('2026-12-09 06:24Z', {at} + 30 * 36e5),"
             f" stalled('', {at}), stalled('2026-12-09 06:24Z', {at} + 47.9 * 36e5),"
             f" stalled('2026-12-09 06:24Z', {at} + 149 * 36e5),"
             f" stalled('2026-12-09 06:24Z', {at} + 149 * 36e5, {{games: 226, mods: 226}}),"
             f" stalled('2026-12-09 06:24Z', {at} + 3 * 36e5, {{games: 1, mods: 1}}),"
             f" stalled('2026-12-09 06:24Z', {at} + 60 * 6e4, {{games: 9, mods: 9}}),"
             f" stalled('2026-12-09 06:24Z', {at} + 28 * 36e5, {{games: 31, mods: 28}}),"
             f" stalled('2026-12-09 06:24Z', {at} + 28 * 36e5, {{games: 4, mods: 0}})]));"],
            check=True, capture_output=True, text=True,
        ).stdout
        # From two days on it is said in days (2026-12-22: the page read
        # "149 hours ago").
        self.assertEqual(json.loads(out), ["", " (3 hours ago: none has finished since)",
                                           " (30 hours ago: none has finished since)", "",
                                           " (47 hours ago: none has finished since)",
                                           " (6 days ago: none has finished since)",
                                           # What the seat played instead is said (2026-12-22).
                                           " (6 days ago: the 226 games since were against AI mods)",
                                           " (3 hours ago: the 1 game since was against an AI mod)", "",
                                           " (28 hours ago: 28 of the 31 games since were against AI mods)",
                                           " (28 hours ago: the 4 games since were of other kinds)"])
        self.assertIn('document.getElementById("res-counted-tourney").textContent += stalled(BENCH.to, Date.now(), BENCH.since);', PAGE)

    def test_the_win_rate_over_the_charts_counts_every_loss(self):
        # 2026-12-24: it counted the games that ended in a victory alone, so
        # "Every game" at Lv 5 King read 50% where CIVVIS had won 28%.
        late = lambda n: [0] * 179 + [n]  # noqa: E731
        held = {"games": 60, "from": "2026-12-01", "to": "2026-12-20", "victories": {
            v: {"games": 0, "won": 0, "turns": []} for v in research_page.VICTORIES}}
        held["victories"]["science"] = {"games": 50, "won": 10, "turns": late(50), "won_turns": late(10)}
        held["victories"]["religious"] = {"games": 10, "won": 5, "turns": late(10), "won_turns": late(5)}
        windows = {"7": held, "30": {**held, "other_losses": 40}, "all": {**held, "other_losses": 1}}
        record = {"turns": 250, "victories": research_page.VICTORIES, "levels": {"8": {"name": "CIVVIS vs Lv 8 Deity AI", "windows": windows}}}
        read = """((days) => { document.querySelector(`#res-window-ai [data-window="${days}"]`).click();
          return [document.getElementById("res-counted-ai").textContent, ...["ai", "ai-rival", "ai-civvis"].map((id) => document.querySelector(`#res-kind-${id} [data-count]`).textContent.split(" · ").filter((s) => !/^(Dec|med)/.test(s)).join(" · "))]; })(%s)"""
        dev = browser(self)
        with tempfile.TemporaryDirectory() as scratch:
            page = pathlib.Path(scratch) / "index.html"
            page.write_text(research_page.fill(PAGE, record), encoding="utf-8")
            opened(dev, page.as_uri(), 1280)
            for days, said in (("30", "CIVVIS won 15 of 100 games (15%) · Deity AI won 45 · 40 lost by elimination or conceded"),
                               ("all", "CIVVIS won 15 of 61 games (25%) · Deity AI won 45 · 1 lost by elimination or conceded"),
                               ("7", "CIVVIS won 15 of 60 games (25%) · Deity AI won 45")):
                with self.subTest(days=days):
                    self.assertEqual(dev.evaluate(read % json.dumps(days)), [
                        said, "60 games ended in a victory", "45 of 60 games", "15 of 60 games · on its own scale"])

    def test_the_games_against_ai_mods_are_a_pick_of_their_own(self):
        """2026-12-24: nearly every game in Civilization VI had been against
        an AI mod since December 13, and these charts had none of them."""
        def level(victory, won, lost, to, others=0, **more):
            turns = lambda n: [0] * 169 + [n]  # noqa: E731
            held = {v: {"games": 0, "won": 0, "turns": []} for v in research_page.VICTORIES}
            held[victory] = {"games": won + lost, "won": won, "turns": turns(won + lost), "won_turns": turns(won)}
            one = {"games": won + lost, "from": "2026-12-06", "to": to, "victories": held, **({"other_losses": others} if others else {})}
            return {"name": "", "windows": {days: one for days in ("7", "30", "all")}, **more}
        off = level("culture", 1, 1, "2026-12-24")["windows"]
        record = {"turns": 250, "victories": research_page.VICTORIES, "levels": {"8": level("science", 15, 45, "2026-12-22"), "4": level("science", 9, 1, "2026-12-16")},
                  "modded_levels": {"8": level("diplomatic", 30, 76, "2026-12-24", 42, allowed={"none": off, "diplomatic": off})}}
        read = """(() => { const said = (id) => document.getElementById(id).textContent.replace(/\\s+/g, " ").trim();
          return { title: said("res-title-ai"), rate: said("res-counted-ai"), say: said("res-say-ai"), pick: [...document.querySelectorAll("#res-rivals button")].map((b) => [b.textContent.replace(/\\s+/g, " "), b.getAttribute("aria-pressed"), b.title]),
            heads: ["ai", "ai-rival", "ai-civvis"].map((id) => document.querySelector(`#res-kind-${id} [data-title]`).textContent), empty: [...document.querySelectorAll("#res-level-stops [data-empty]")].map((n) => n.dataset.level),
            sets: !document.getElementById("res-allowed-ai-control").hidden, wide: document.documentElement.scrollWidth - document.documentElement.clientWidth }; })()"""
        press = """document.querySelector('#res-rivals [data-rivals="%s"]').click()"""
        dev = browser(self)
        with tempfile.TemporaryDirectory() as scratch:
            page = pathlib.Path(scratch) / "index.html"
            page.write_text(research_page.fill(PAGE, record), encoding="utf-8")
            for width in (1280, 320):
                opened(dev, page.as_uri(), width)
                own = dev.evaluate(read)
                self.assertEqual((own["title"], own["rate"]), ("CIVVIS vs Lv 8 Deity AI", "CIVVIS won 15 of 60 games (25%) \u00b7 Deity AI won 45"))
                self.assertEqual(own["pick"], [["Civilization VI\u2019s AI to Dec 22", "true", "60 games \u00b7 Dec 6\u201322"], ["AI mods to Dec 24", "false", "148 games \u00b7 Dec 6\u201324"]])
                self.assertEqual((own["empty"], own["sets"]), (["5", "6", "7"], False))
                dev.evaluate(press % "mods")
                mods = dev.evaluate(read)
                self.assertEqual((mods["title"], mods["rate"]), ("CIVVIS vs Lv 8 Deity AI mods", "CIVVIS won 30 of 148 games (20%) \u00b7 Deity AI mods won 76 \u00b7 42 lost by elimination or conceded"))
                self.assertEqual(mods["say"], "The Deity AI mods win by Diplomatic (100%). CIVVIS wins by Diplomatic (100%).")
                self.assertEqual(mods["heads"], ["Turn Length and Victory Type Histogram of All Games", "Deity AI mod wins", "CIVVIS wins against Deity AI mods"])
                self.assertEqual((mods["empty"], mods["sets"], [one[1] for one in mods["pick"]]), (["4", "5", "6", "7"], True, ["false", "true"]))
                self.assertLessEqual(max(own["wide"], mods["wide"]), 0)
                dev.evaluate(press % "own")
                self.assertEqual(dev.evaluate(read), own)
            # A record with none has nothing to pick.
            page.write_text(research_page.fill(PAGE, {**record, "modded_levels": {}}), encoding="utf-8")
            opened(dev, page.as_uri(), 1280)
            self.assertTrue(dev.evaluate('document.getElementById("res-rivals-control").offsetHeight === 0'))

    def test_civvis_wins_are_drawn_on_their_own_scale_and_say_so(self):
        # Operator 2026-12-23, asked which change would help the three charts
        # against the AI: "Own scale for CIVVIS wins". On the shared scale
        # their tallest column stood at 4% of a 20% axis.
        self.assertIn('    const scaleOf = (chart) => (chart.id === "ai-civvis" ? chart.id : chart.kind);\n', PAGE)
        self.assertIn("        ymax[scaleOf(chart)] = Math.max(ymax[scaleOf(chart)] || 0, s ? Math.max(...s.totals) / s.w.games : 0);\n", PAGE)
        self.assertIn("      for (const chart of CHARTS) drawStacks(chart, ymax[scaleOf(chart)]);\n", PAGE)
        self.assertNotIn("ymax[chart.kind]", PAGE)
        # The chart whose scale is not its kind's says so beside its count.
        self.assertIn('          + (scaleOf(chart) === chart.kind ? "" : " · on its own scale");\n', PAGE)
        self.assertEqual(PAGE.count('id: "ai-civvis"'), 1)

    def test_the_turn_axis_opens_where_the_games_begin_to_end(self):
        # 2026-12-22: no game ends in its first hundred turns, and an axis
        # from 0 left two fifths of every histogram empty. The axis opens on
        # the fifty turns of the earliest ending, the same in every chart.
        self.assertIn("      const x = (turn) => m.l + ((turn - turnFrom) / (TURNS - turnFrom)) * (width - m.l - m.r);\n", PAGE)
        self.assertIn("      for (let t = turnFrom; t <= TURNS; t += every) {\n", PAGE)
        self.assertIn("        if (i * state.span < turnFrom) return;\n", PAGE)
        self.assertIn('          const at = sided(w.victories[v], "all").findIndex((n) => Number(n) > 0);\n', PAGE)
        # Fifty is a multiple of both spans a column can be (5 and 10 turns)
        # and of both tick steps (25 and 50), so no column is cut by the edge.
        self.assertIn("      turnFrom = Math.min(Math.floor(first / 50) * 50, Math.floor(Math.max(0, TURNS - 100) / 50) * 50);\n", PAGE)
        self.assertIn('(turnFrom ? ", from turn " + turnFrom : "")', PAGE)

    def test_a_cell_of_fewer_than_5_games_is_grey_and_has_no_rate(self):
        # Operator 2026-11-26: "for the firaxis civ 6 ai benchmark, lets
        # exclude cells with sample size less than 5 from results. can show
        # the box grayed out or blued out like existing or something". A cell
        # of 1 to 4 games shows no rate and no shade, only its games in
        # brackets, on a grey tile; 5 games or more is rated as before.
        self.assertIn("    const MIN_GAMES = 5;\n", PAGE)
        self.assertIn('const games = Number(w.games) || 0, wins = Number(w.wins) || 0, rated = games >= MIN_GAMES;', PAGE)
        self.assertIn('else if (games) td.title = "Fewer than " + MIN_GAMES + " games: left out, too few to rate";', PAGE)
        self.assertIn(".res-rates td.is-few { background: rgba(147, 163, 181, 0.14); color: var(--muted); }", PAGE)
        self.assertIn("A cell of fewer than 5 games is left out: a grey tile with no rate, only its games in brackets.", PAGE)

    @unittest.skipUnless(shutil.which("node"), "needs node to run the page's table loop")
    def test_the_table_loop_rates_only_cells_of_5_games_or_more(self):
        # The page's own loop over a row's windows, run in node on a stand-in
        # for the DOM: no games, 1, 4 (all won), 5 and 30.
        start = PAGE.index("    const PAR = 1 / 6,")
        helpers = PAGE[start : PAGE.index("    const BENCH", start)]
        at = PAGE.index("          for (const w of Array.isArray(row.windows) ? row.windows : []) {")
        loop = PAGE[at : PAGE.index("            tr.append(td);\n          }\n", at) + len("            tr.append(td);\n          }\n")]
        stand_in = (
            "const el = (tag, cls, text) => ({ tag, className: cls, kids: text == null ? [] : [text], style: {}, title: '',"
            " append(...k) { this.kids.push(...k); } });\n"
            "const fmt = (n) => String(n);\n"
            "const name = 'on';\n"
            + "const pct = " + PAGE[PAGE.index("const pct = (x) =>") + len("const pct = ") : PAGE.index('"%");', PAGE.index("const pct = (x) =>")) + len('"%");')] + "\n"
            + "const tr = { cells: [], append(td) { this.cells.push(td); } };\n"
            + "const row = { windows: [{ games: 0, wins: 0 }, { games: 1, wins: 1 }, { games: 4, wins: 4 }, { games: 5, wins: 1 }, { games: 30, wins: 3 }] };\n"
        )
        show = (
            "console.log(JSON.stringify(tr.cells.map((td) => ({ cls: td.className, text: td.kids.map((k) => typeof k === 'string' ? k : k.kids.join('')).join(''),"
            " shaded: 'background' in td.style, title: td.title }))));"
        )
        out = subprocess.run(["node", "-e", helpers + stand_in + loop + show], check=True, capture_output=True, text=True).stdout
        none, one, four, five, thirty = json.loads(out)
        self.assertEqual(none, {"cls": "is-zero", "text": "—", "shaded": False, "title": ""})
        for cell, n in ((one, 1), (four, 4)):
            self.assertEqual(cell, {"cls": "is-few", "text": f"— ({n})", "shaded": False, "title": "Fewer than 5 games: left out, too few to rate"})
        self.assertEqual(five, {"cls": "is-rate", "text": "20% (5)", "shaded": True, "title": ""})
        self.assertEqual(thirty, {"cls": "is-rate", "text": "10% (30)", "shaded": True, "title": ""})

    def test_the_self_play_count_is_highlighted(self):
        # Operator 2026-11-24: "hightlight the civvis self play game count
        # in the chart. 13k is a very solid number". Self-play's chart puts
        # its count of games in a highlighted figure, its days after it;
        # the charts of the games against the AI keep the plain count.
        self.assertIn(
            'if (s && chart.kind === "self_play") {\n'
            '        tally.replaceChildren(el("b", "res-big-count", fmt(s.w.games) + (s.w.games === 1 ? " game" : " games")), " sampled · " + days(s.w));',
            PAGE,
        )
        self.assertIn(".res-kind-title .res-big-count { display: inline-block;", PAGE)
        self.assertRegex(PAGE, r"\.res-kind-title \.res-big-count \{[^}]*color: #fff; font-size: 20px; font-weight: 800;")

    def test_the_self_play_sample_is_not_called_every_game(self):
        """Past the snapshot the chart holds the timed hours alone
        (`hour_groups`), one in six, and the chart under it every batch:
        121,387 games and 777,787 for one week. Until 2026-12-23 the page
        said it counted every game."""
        side = PAGE[PAGE.index('id="res-side-self_play"') : PAGE.index('id="res-side-ai"')]
        self.assertNotIn("Every game", side)
        note = " ".join(PAGE[PAGE.index("Games that ended in a victory, by the turn") :].split("</p>")[0].split())
        self.assertIn("Self-play&#8217;s turns are a sample: one timed hour of games in about every six", note)
        self.assertIn("count the batches in full", note)
        self.assertNotIn("Every game that ended in a victory", PAGE)

    def test_the_benchmark_stands_over_the_graphs_as_three_tables(self):
        # Operator 2026-11-23: "at the top of win analytics, we should have a
        # last 1 day win rate col, last 3 days, last 7 days, last 30 days.
        # this will help us track win rates. order the cols lv 8 down to
        # level 4. this will be our primary Firaxis Civ 6 AI benchmark - win
        # rate on each level. half the games can be diplo, half no diplo. we
        # should have a table on the left the is with diplo excluded and a
        # table on the right that allows diplo wins. we can drop the wins,
        # losses. games (n) should be listed after each value. so like 100%
        # (5) or 14% (181). at the top, we should have win rate (total
        # games)".
        # The benchmark is over the graphs, the width of the page, and the
        # first thing in the record: the tree of build orders, which stood
        # over it later that day, is on Civ Analytics since.
        record = PAGE.index('<div class="res-record" id="res-record" hidden>')
        side = PAGE.index('<section class="res-block" id="res-side-tourney" aria-labelledby="res-title-tourney">')
        layout = PAGE.index('<div class="res-layout">')
        self.assertLess(record, side)
        self.assertLess(side, layout)
        self.assertEqual(re.findall(r'<section class="res-block" id="([^"]+)"', PAGE[record:side]), [])
        block = PAGE[side : PAGE.index("</section>", side)]
        self.assertEqual(PAGE[side + len(block) + len("</section>") : layout].strip(), "")
        self.assertIn('<h2 class="res-side-title" id="res-title-tourney">Firaxis Civ 6 AI benchmark: win rate by level</h2>', block)
        # Two tables side by side, each named and with the count of its
        # games after its name. The games that allowed the Diplomatic
        # victory are at the left and the games with it off at the right
        # (operator, later on 2026-11-23, reversing the sides he first asked
        # for: "put diplo victory allowed to the left of no diplo victory"),
        # and nothing stands between the pair's opening and the left table.
        # The third, the Deity games with the Religious victory off as well
        # (operator 2026-11-27: "add a third category to the tournament for
        # lv 8 deity no diplo no religion"), comes after them in the same
        # grid of two, so it stands under the left one.
        self.assertEqual(block.count("<table"), 4)
        pair = block.index('<div class="res-bench-pair">')
        off, on = block.index('<div class="res-section" id="res-bench-off">'), block.index('<div class="res-section" id="res-bench-on">')
        third = block.index('<div class="res-section" id="res-bench-religion_off">')
        self.assertLess(pair, on)
        self.assertLess(on, off)
        self.assertLess(off, third)
        self.assertLess(third, block.index('<details class="fine">'))
        self.assertEqual(block[pair + len('<div class="res-bench-pair">') : on].strip(), "")
        self.assertIn(".res-bench-pair { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px; min-width: 0; }", PAGE)
        self.assertIn("@media (max-width: 859px) { .res-bench-pair { grid-template-columns: minmax(0, 1fr); } }", PAGE)
        for name, title in (
            ("on", "6P Continents Online"),
            ("off", "6P Continents Online, Diplo Off"),
            ("religion_off", "6P Continents Online, Diplo Off, Religion Off"),
            ("duel", "2P Pangaea Online, only Domination, Score"),
        ):
            self.assertIn(
                f'<h3 class="res-bench-title" id="res-title-rates-{name}">{title} <small id="res-rates-count-{name}"></small></h3>', block
            )
            table = block[block.index(f'<table class="rank-table res-rates" id="res-rates-{name}" aria-labelledby="res-title-rates-{name}">') :]
            table = table[: table.index("</table>")]
            # Over the columns: "Win rate (total games)". Under it a column
            # per window, the last 2, 7 and 30 days and All, every game
            # (operator 2026-12-11: "lets change win rate table cols to 2
            # days, 7 days, 30 days, all"; until then the last 1, 3 and 7
            # days and All), in the order the record lists a row's cells.
            # No column of wins or of losses.
            self.assertRegex(
                table,
                r'<th scope="col" rowspan="2"(?: title="[^"]+")?>AI level</th>'
                r'<th scope="colgroup" colspan="4" class="is-group"(?: title="[^"]+")?>Win rate \(total games\)</th>',
            )
            self.assertEqual(
                [None if days == "all" else int(days) for days in re.findall(r'<th scope="col" data-days="(\d+|all)"(?: title="[^"]+")?>', table)],
                research_page.RATE_DAYS,
            )
            self.assertEqual(
                re.findall(r'data-days="\d+"(?: title="[^"]+")?><span class="res-wide">Last </span>([^<]+)</th>', table),
                ["2 days", "7 days", "30 days"],
            )
            self.assertRegex(table, r'<th scope="col" data-days="all"(?: title="[^"]+")?>All</th></tr>')
            self.assertNotIn("1 day", table)
            self.assertNotIn("3 days", table)
            self.assertEqual(len(re.findall(r"<th[ >]", table)), 2 + len(research_page.RATE_DAYS))
            for gone in ("Wins", "Losses", ">Games<"):
                self.assertNotIn(gone, table)
            self.assertIn("<tbody></tbody>", table)
        # The windows stand side by side, so there is none to choose.
        self.assertNotIn("res-window-tourney", PAGE)
        self.assertIn('const state = { windows: { self_play: "7", ai: "30" }, allowed: "any", rivals: "own", span: 5,', PAGE)
        # The script draws every table off the record's `tournament_rates`,
        # in the record's order of rows, Lv 8 Deity first: a cell is the wins
        # as a share of its games and then the games in brackets, "14% (181)".
        self.assertIn("const BENCH = data.tournament_rates && data.tournament_rates.tables ? data.tournament_rates : null;", PAGE)
        self.assertIn('for (const name of ["on", "off", "religion_off", "duel"]) {', PAGE)
        self.assertEqual([name for name, _ in research_page.RATE_TABLES], ["on", "off", "religion_off", "duel"])
        self.assertIn('const body = document.querySelector("#res-rates-" + name + " tbody");', PAGE)
        # A row is named by its level's number and rung, "8 Deity", with no
        # "Lv" before it (operator 2026-12-10: "drop Lv from ecah row label
        # in the firaxis civ 6 ai benchmarks"), here and on Tournaments' copy.
        for page in (PAGE, (pathlib.Path(__file__).parent / "tournaments.html").read_text()):
            self.assertIn('const level = el("td", "", String(row.level));', page)
            self.assertNotIn('"Lv " + row.level', page)
        self.assertIn('const td = el("td", rated ? "is-rate" : games ? "is-few" : "is-zero", rated ? pct(wins / games) : "—");', PAGE)
        self.assertIn('td.append(" ", el("small", "", "(" + fmt(games) + ")"));', PAGE)
        self.assertIn("const render = () => { notes(); draw(); };", PAGE)
        self.assertIn("drawRates();\n    render();", PAGE)
        # A record with no tournament games hides the block, and a hidden
        # block is not drawn (a block is a grid, which `hidden` alone would
        # not hide).
        self.assertIn('document.getElementById("res-side-tourney").hidden = !BENCH;', PAGE)
        self.assertIn(".res-record[hidden], .res-empty[hidden], .res-kind[hidden], .res-block[hidden] { display: none; }", PAGE)
        # The table's own rules stand after the shared table's, which they
        # adjust at the same weight.
        self.assertLess(PAGE.index(".rank-table td { padding:"), PAGE.index(".res-rates td { padding:"))
        self.assertLess(PAGE.index(".rank-table th.is-group {"), PAGE.index(".res-rates th.is-group {"))
        # What it counts is said under it, with the page its games are
        # listed on, which table a game stands in, and what a loss is, as
        # `tournament_games` counts one: every finished game that CIVVIS did
        # not win.
        self.assertIn('Finished benchmark games from the <a href="../tournaments/">Tournaments</a> page', block)
        self.assertIn("2P Pangaea counts only duels on Pangaea at Online speed that allowed no victory but Domination and Score.", block)
        self.assertIn("A win is a CIVVIS victory; a loss is a rival&#8217;s victory, CIVVIS&#8217;s elimination, or a game conceded early.", block)
        self.assertIn("A day is 24 hours, counted back from the newest tournament game.", block)
        self.assertEqual(home_rankings.OUTCOMES, ["win", "defeat", "rival_victory", "abandoned", "unfinished"])

    def test_the_build_orders_stand_as_a_tree_a_reader_opens_on_civ_analytics(self):
        # Operator 2026-11-23: "add a tree for the early build order win
        # rates for deity games ... a person should be able to click thourgh
        # and see the win rates of all the units. we should sort the tree by
        # win rates descending. so the very first thing is: the winngest
        # first build, underneath the second winnest first bulid. if etierh
        # is clicked, then the winninest combinations of first build second
        # build. etc... add this chart to the top of win analytics". Later
        # that day it moved to a page of its own (operator: "add another
        # page: Civ Analytics. First can be the civ records (pulled from win
        # analytics), then early build order"), and on 2026-11-24 to its top
        # ("top chart is build order"). Capital settlement now comes
        # first, followed by the build tree, then the cities and faith.
        PAGE = CIVS
        record = PAGE.index('<div class="civ-record" id="civ-record" hidden>')
        side = PAGE.index('<section class="res-block civ-builds" id="res-side-builds" aria-labelledby="res-title-builds" hidden>')
        self.assertEqual(re.findall(r'<section [^>]*id="([a-z-]+)"', PAGE[record:side]), ["civ-capital-settlement"])
        block = PAGE[side : PAGE.index("</section>", side)]
        after = PAGE[side + len(block) + len("</section>") :]
        self.assertEqual(re.search(r'<section [^>]*id="([a-z-]+)"', after)[1], "civ-filtered")
        self.assertIn('<h2 class="res-side-title" id="res-title-builds">Early build order: win rate against Lv 8 Deity AI</h2>', block)
        self.assertIn('<p class="res-counted" id="res-counted-builds">', block)
        # One panel: the two headings, then the list the script fills.
        self.assertEqual(block.count('class="res-section"'), 1)
        self.assertIn('<div class="res-builds-head" aria-hidden="true"><span>Build order</span><span>Win rate (total games)</span></div>', block)
        self.assertIn('<ul class="res-builds" id="res-builds" aria-labelledby="res-title-builds"></ul>', block)
        # The note says what a step is, which games count and what a row is
        # (operator 2026-11-26: a step dropped unfinished is not listed).
        for sentence in (
            "CIVVIS&#8217;s capital&#8217;s build order: what it finished, in order.",
            "one it put production into and dropped unfinished is not listed.",
            "The first steps are listed best win rate first; press one to list the steps after it, then the third,",
            "A row is CIVVIS&#8217;s win rate over the games whose build order opened with exactly the steps down to it and, in brackets, those games.",
            "An item bought with Gold or Faith, or handed over (a pantheon&#8217;s free Settler or Builder), is not a step.",
            "Every finished game on record against the Deity AI counts, in a tournament or not: a win is a CIVVIS victory; a loss is a rival&#8217;s victory, CIVVIS&#8217;s elimination, or a game conceded early.",
            "A build order only one game played is not opened further.",
        ):
            self.assertIn(sentence, block)
        self.assertIn(f'<span id="res-builds-depth">{["zero", "one", "two", "three", "four", "five", "six", "seven", "eight"][research_page.BUILD_DEPTH]}</span>', block)
        self.assertIn('<span id="res-builds-left"></span>', block)
        # Hidden until the record holds a tree, and drawn once: no control
        # changes its games, and a second drawing would close what a reader
        # has opened.
        self.assertIn("const BUILDS = data.build_orders && Array.isArray(data.build_orders.tree) && data.build_orders.tree.length ? data.build_orders : null;", PAGE)
        self.assertIn('    if (BUILDS) {\n      document.getElementById("res-side-builds").hidden = false;', PAGE)
        self.assertEqual(PAGE.count('document.getElementById("res-builds").replaceChildren('), 1)
        draw = PAGE[PAGE.index("    if (BUILDS) {") : PAGE.index("    // ---- The cities and the faith")]
        # The record's order is the page's: best win rate first, as sent.
        self.assertIn('document.getElementById("res-builds").replaceChildren(...BUILDS.tree.map((node) => row(node, [])));', draw)
        self.assertNotIn(".sort(", draw)
        # A row: its place in the order, its name, then `14% (181)`.
        self.assertIn('el("span", "res-build-place", String(path.length)),', draw)
        self.assertIn('el("span", "res-build-name", name(item)),', draw)
        self.assertIn('figures.append(el("span", "res-build-rate", n ? pct((Number(won) || 0) / n) : "\\u2014"), el("span", "res-build-games", "(" + fmt(n) + ")"));', draw)
        # A build with builds after it is a button that opens them under it
        # and closes them again; one with none is a plain row.
        self.assertIn('const line = el(opens ? "button" : "div", "res-build");', draw)
        self.assertIn('line.setAttribute("aria-expanded", "false");', draw)
        self.assertIn('const open = line.getAttribute("aria-expanded") !== "true";', draw)
        self.assertIn("below.append(...next.map((child) => row(child, path)));", draw)
        self.assertIn("if (below) below.hidden = !open;", draw)
        # The whole order down to a row is its title and what a reader hears.
        self.assertIn('const said = path.join(", then ") + ": CIVVIS won "', draw)
        # The games left out are counted in the note.
        self.assertIn('document.getElementById("res-builds-left").textContent = left > 0', draw)
        # The two figures keep their widths, so they stand in columns down
        # the tree, and the builds after a build are set in under a rule.
        self.assertIn(".res-build { display: grid; grid-template-columns: 12px auto minmax(0, 1fr) 150px 52px 58px;", PAGE)
        self.assertIn(".res-builds ul { margin-left: 6px; padding-left: 14px; border-left: 1px solid var(--border-strong); }", PAGE)
        self.assertIn(".res-builds ul[hidden] { display: none; }", PAGE)
        self.assertIn('.res-build[aria-expanded="true"] > .res-build-mark { border-left-color: var(--accent); transform: rotate(90deg); }', PAGE)
        self.assertIn("button.res-build:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }", PAGE)
        # A phone: a step in is half as deep, and under 360px the figures
        # stand one over the other and a name may wrap.
        self.assertIn(".res-builds ul { margin-left: 5px; padding-left: 6px; }", PAGE)
        self.assertIn(".res-build-figures { display: grid; justify-items: end; min-width: 40px; line-height: 1.25; }", PAGE)
        # A page from before the tree is not sent it, nor is Win Analytics
        # since the tree left it.
        old = '<html><script type="application/json" id="research-data">null</script></html>'
        self.assertNotIn("build_orders", research_page.for_page(old, {"levels": {}, "build_orders": {"tree": []}}))
        self.assertNotIn("build_orders", research_page.for_page(globals()["PAGE"], {"levels": {}, "build_orders": {"tree": []}}))
        self.assertIn("build_orders", research_page.for_page(
            research_page.LEVEL_PICKER + research_page.BUILD_TREE, {"levels": {}, "build_orders": {"tree": []}}))
        # The page's filler reads the build-order tree directly from Win Analytics' helper without recomputing every other chart.
        self.assertIn("research_page.build_orders_record(source, rows)", (BETA / "civs_page.py").read_text(encoding="utf-8"))
        self.assertIn('fill civs_page.py "$out/$civs_at/index.html"', PUBLISH)

    def test_a_level_picks_the_games_against_the_ai(self):
        # Operator 2026-11-21: "on the civvis vs deity ai chart, lets have an
        # option to select by level too. so i could for example go to level 4
        # and see the win rate of civvis against level 4. broken down by
        # victor type and timeline. and i can filter for civvis wins vs Deity
        # AI wins like before."
        # And 2026-11-22: "civvis vs lv 8 deity ai chart should have a lv 1
        # to lv 8 slider at the top. defaults to 8. but people can change the
        # level if they want."
        # And 2026-11-23: "ai level in charts can go from lv 4 to lv 8".
        # The picker is a slider over the levels the page lists, Prince to
        # Deity, the game's highest, standing on the level the record opens
        # on, Deity.
        first, last = research_page.LEVELS[0], len(home_rankings.CIV6_RUNGS)
        self.assertEqual(research_page.LEVELS, list(range(4, last + 1)))
        self.assertEqual((last, research_page.OPENING_LEVEL), (8, 8))
        self.assertIn(
            f'<input type="range" id="res-level" min="{first}" max="{last}" step="1" value="{research_page.OPENING_LEVEL}" '
            f'aria-valuetext="Lv {research_page.OPENING_LEVEL} {home_rankings.CIV6_RUNGS[-1].title()}">',
            PAGE,
        )
        self.assertEqual(PAGE.count('id="res-level"'), 1)
        self.assertIn('<label for="res-level">AI level</label>', PAGE)
        # Under it, its scale: the five levels under the site's names for
        # them, in order, the opening one lit, and no level under Prince.
        stops = re.findall(
            r'<span data-level="(\d)" data-rung="(\w+)"( data-on)?><b>Lv (\d)</b> <small>(\w+)</small></span>',
            PAGE,
        )
        self.assertEqual(
            stops,
            [
                (str(at), rung.title(), " data-on" if at == research_page.OPENING_LEVEL else "", str(at), rung.title())
                for at, rung in enumerate(home_rankings.CIV6_RUNGS, 1)
                if at in research_page.LEVELS
            ],
        )
        self.assertEqual([stop[4] for stop in stops], ["Prince", "King", "Emperor", "Immortal", "Deity"])
        scale = PAGE[PAGE.index('<div class="res-level-stops" id="res-level-stops" aria-hidden="true">') :]
        self.assertEqual(scale[: scale.index("</div>")].count("<span data-level="), len(research_page.LEVELS))
        # The thumb stands over the level it is on: the track runs from the
        # middle of the first of the five names to the middle of the last.
        self.assertIn("width: calc(80% + 18px); height: 20px; margin: 0 calc(10% - 9px); padding: 0;", PAGE)
        self.assertIn(".res-level-stops { display: grid; grid-template-columns: repeat(5, minmax(0, 1fr)); }", PAGE)
        # The page says the same range in words.
        self.assertIn("one level at a time, Lv 4 Prince to Lv 8 Deity, by the slider over them,", PAGE)
        self.assertNotIn("Lv 1 Settler", PAGE)
        # It is at the top of the games against the AI, the first thing
        # in their head, over their name. The buttons it replaces are gone.
        side = PAGE.index('<section class="res-block" id="res-side-ai"')
        name = PAGE.index('<h2 class="res-side-title" id="res-title-ai"')
        self.assertLess(side, PAGE.index('id="res-level"'))
        self.assertLess(PAGE.index('id="res-level-stops"'), name)
        self.assertLess(name, PAGE.index('id="res-kind-ai"'))
        self.assertNotIn("res-kind", PAGE[side:name])
        for gone in ('<div class="res-seg" id="res-level">', "levelButtons", "#res-level button", 'choose("res-level"'):
            self.assertNotIn(gone, PAGE)
        # The level chosen is the kind drawn wherever the games against the
        # AI are: the record holds a kind per level under `levels`.
        self.assertIn('const games = kind === "ai" ? levels()[state.level] : data[kind];', PAGE)
        self.assertIn(
            'const state = { windows: { self_play: "7", ai: "30" }, allowed: "any", rivals: "own", span: 5, level: RUNGS[data.level] ? String(data.level) : "8" };',
            PAGE,
        )
        self.assertIn('const RUNGS = Object.fromEntries(levelStops.map((stop) => [stop.dataset.level, stop.dataset.rung]));', PAGE)
        self.assertIn('levelSlider.addEventListener("input", () => picked(levelSlider.value));', PAGE)
        self.assertIn("if (stop) picked(stop.dataset.level);", PAGE)
        # A page with the slider is still a page with a level picker, so it
        # is sent the record with a kind per level.
        self.assertIn(research_page.LEVEL_PICKER, PAGE)
        # Every heading and key that names those games is a sentence the
        # script words for the level chosen, and as the page is written each
        # reads for the level it opens on.
        said = re.findall(r'data-say="([^"]+)">([^<]+)<', PAGE)
        self.assertEqual(
            [template for template, _ in said],
            ["CIVVIS vs {level} {ais}"],
        )
        for template, text in said:
            self.assertEqual(text, self.worded(template))
        self.assertEqual(self.worded("CIVVIS vs {level} {ais}: {rung} {ai} wins", 4), "CIVVIS vs Lv 4 Prince AI: Prince AI wins")
        self.assertIn(
            '.replaceAll("{level}", "Lv " + state.level + " " + RUNGS[state.level])'
            '.replaceAll("{rung}", RUNGS[state.level]);',
            PAGE,
        )
        self.assertIn('for (const node of document.querySelectorAll("[data-say]")) node.textContent = worded(node.dataset.say);', PAGE)
        # The win rate: CIVVIS's wins as a share of the level's finished
        # games, the ones that ended in no victory too, on the line under the
        # side's name (`test_the_win_rate_over_the_charts_counts_every_loss`).
        self.assertIn('<h2 class="res-side-title" id="res-title-ai" data-say="CIVVIS vs {level} {ais}">CIVVIS vs Lv 8 Deity AI</h2>', PAGE)
        self.assertIn('const rate = document.getElementById("res-counted-ai"), w = win("ai");', PAGE)
        self.assertNotIn("pct(won / w.games)", PAGE)
        # No name of one level is left where the level chosen belongs: the
        # charts' script names Deity only in the operator's own words. (The
        # script of the two lists, after it, is not about a level chosen.)
        script = PAGE[PAGE.index("<script>") : PAGE.index("</script>", PAGE.index("<script>"))]
        self.assertIn("const CHARTS = [", script)
        self.assertEqual(re.findall(r'"[^"\n]*Deity[^"\n]*"', script), [])

    def test_every_page_lists_charts_after_civ_6_with_tournaments_under_it(self):
        # Operator 2026-11-21: "between home and tournaments, we should add a
        # "Research"." This page lists the site's pages as the others do,
        # with itself marked. It was Musings later that day (operator:
        # "musings (rename research)") and is Charts since 2026-11-22
        # (operator: "Change musings to "Charts". Move performance from under
        # civvis to charts. Charts is where almost all our charts can go");
        # the file and the data kept theirs, and the address did until
        # 2026-11-23, when it took the page's name. Later that day it
        # became a folder of pages, named with its slash (operator: "in
        # charts, we should have at least win analytics, CIVVIS Performance
        # ... We should change just "Charts" to "Charts/" with the
        # intentional slash"): this page is Win Analytics, the first under
        # it and the one Charts/ opens. Since 2026-11-24 the list is a row
        # across the top and Charts/ drops its pages down (operator: "charts/
        # can drop down folder style and the user can pick the right
        # chart"), with this page ringed in it. AI Insights was the first
        # page under it, and the one Charts/ opened, from later that day
        # (operator: "we want a new ai insights") until it left the list on
        # 2026-12-04 ("move ai inishgt chart into unreviewed gen ai charts.
        # scra the title and notes"); Civ AI Interpretability is again.
        # Since 2026-12-10 it stands under ELO Rankings (operator: "lets move
        # civ ai interpreability under elo rankings in the list"), and
        # Charts/ opens Civ Analytics, the first now.
        # Since 2026-12-20 Tournaments is a page of Charts/, the third, in
        # the order asked that day, and Charts/ opens General (operator:
        # "lets move tournaments under charts/. please reorder: general, elo
        # rankings, tournaments, win analytics, civ analytics, civvis ai
        # interpretability, civvis performance, project chronology, less
        # refined gen ai charts"). Since 2026-12-25 Charts/ is named
        # Other and ends the row, with the thought exercises at its foot
        # (operator: "lets change charts/ to Other and lets move thought
        # exercises to the bottom of other", "first lets have battle
        # civvis... then civvis, then ai debugger, then home, then other").
        self.assertIn(
            '<nav class="site-nav" aria-label="CIVVIS sites">\n'
            '      <a class="site-link" href="../../battle-civvis-ai-in-civ-6/" '
            'title="Get CIVVIS AI fix from the Steam Workshop for Single Player or set up the desktop app for Hot Seat.">'
            'Battle CIVVIS AI in Civ 6 ⚔️</a>\n'
            '      <a class="site-link" href="../../" title="Every civilization is played by a CIVVIS AI agent.">CIVVIS</a>\n',
            PAGE,
        )
        self.assertIn(
            '      <a class="site-link" href="../../home/" '
            'title="Overview, live ELO Leaderboard, game totals, and showcase videos.">Home</a>\n'
            '      <div class="site-folder">\n'
            '        <a class="site-link" href="../general/" '
            'title="Charts of the games CIVVIS AI agents play, and thought exercises to play yourself.">Other</a>\n'
            '        <div class="site-menu">\n'
            '          <a class="site-link sub-link" href="../general/" '
            'title="How many games are played, over time: CIVVIS self-play, Firaxis Single Player Benchmarking, Firaxis Hotseat Testing and Dev Playtesting.">General</a>\n'
            '          <a class="site-link sub-link" href="../elo-rankings/" '
            'title="Compare AI ratings by game setup and track changes over time.">ELO Rankings</a>\n'
            '          <a class="site-link sub-link" href="../tournaments/" '
            'title="Series of games that each test a question, in Civilization VI or in the simulator: running, scheduled and finished.">Tournaments</a>\n'
            '          <a class="site-link sub-link" href="./" aria-current="page">Win Analytics</a>\n'
            '          <a class="site-link sub-link" href="../civ-analytics/" '
            'title="How CIVVIS does as each civ, and the early build orders that win against Deity.">Civ Analytics</a>\n'
            '          <a class="site-link sub-link" href="../civ-ai-interpretability/" '
            'title="How a CIVVIS AI agent decides: one turn step by step, its plan through a game, and what each rule is worth in wins.">Civ AI Interpretability</a>\n'
            '          <a class="site-link sub-link" href="../civvis-performance/" '
            'title="How fast the simulator plays: the fastest game on video and how long a self-play game takes.">CIVVIS Performance</a>\n'
            '          <a class="site-link sub-link" href="../project-chronology/" '
            'title="The project&#8217;s milestones along a timeline: AI capability, simulator performance, new features.">Project Chronology</a>\n'
            '          <a class="site-link sub-link" href="../unreviewed-gen-ai-charts/" '
            'title="Charts that AI agents made on their own and the developer has not reviewed yet.">Unreviewed Gen AI Charts</a>\n'
            '          <span class="site-group">Thought exercises</span>\n',
            PAGE,
        )
        # The three games end the folder, and so the list, in the order asked
        # on 2026-11-28 ("the order in the minigames should be edge ...,
        # doc...., moneyball...").
        self.assertRegex(PAGE, r'>AI Debugger</a>\s*<a class="site-link" [^>]*>Home</a>\s*<div class="site-folder">')
        self.assertRegex(PAGE, r'<span class="site-group">Thought exercises</span>\s*'
                               r'<a class="site-link sub-link" href="\.\./\.\./edge-of-tomorrow"[^>]*>CIVVIS: Edge of Tomorrow</a>\s*'
                               r'<a class="site-link sub-link" href="\.\./\.\./doctor-strange"[^>]*>Doctor Strange\'s CIVVIS</a>\s*'
                               r'<a class="site-link sub-link" href="\.\./\.\./moneyball"[^>]*>CIVVIS: Moneyball</a>\s*</div>\s*</div>\s*</nav>')
        self.assertNotIn(">Civ 6</a>", PAGE)
        nav = PAGE[PAGE.index('<nav class="site-nav"'):PAGE.index("</nav>")]
        self.assertEqual(nav.count('aria-current="page"'), 1)
        self.assertIn("  .site-folder:hover > .site-menu,\n  .site-folder:focus-within > .site-menu,\n  .site-folder.is-open > .site-menu { display: grid; }\n", PAGE)
        # The page's opening words are one line and name no other page: the
        # list over them does (operator, 2026-11-24: "there is too much text
        # on pages, particualrly home/ and charts/ ... some text ok. just
        # not too much").
        intro = PAGE[PAGE.index('<p class="intro">'):]
        intro = intro[:intro.index("</p>")]
        self.assertNotIn("<a ", intro)
        self.assertLess(len(re.sub(r"<[^>]+>", "", intro).split()), 20)
        # The two pages after it under Charts/ (operator 2026-11-23: "add
        # that to a new page: Charts/ELO Rankings. this should be after win
        # analytics in the ordering ... add another page: Civ Analytics")
        # list the same branch with themselves in gold, at the addresses
        # their names make.
        for page, name, address in ((ELO, "ELO Rankings", "elo-rankings"), (CIVS, "Civ Analytics", "civ-analytics")):
            nav = page[page.index('<nav class="site-nav"'):page.index("</nav>")]
            # The charts Other drops down: its list up to the games, which
            # end it.
            charts = nav[:nav.index('<span class="site-group">')]
            self.assertEqual(
                re.findall(r'<a class="site-link sub-link" href="([^"]+)"[^>]*>([^<]+)</a>', charts),
                [(("./" if listed == name else f"../{at}/"), listed) for at, listed in (
                    ("general", "General"), ("elo-rankings", "ELO Rankings"), ("tournaments", "Tournaments"),
                    ("win-analytics", "Win Analytics"), ("civ-analytics", "Civ Analytics"),
                    ("civ-ai-interpretability", "Civ AI Interpretability"), ("civvis-performance", "CIVVIS Performance"),
                    ("project-chronology", "Project Chronology"), ("unreviewed-gen-ai-charts", "Unreviewed Gen AI Charts"))],
            )
            self.assertEqual(nav.count('aria-current="page"'), 1)
            self.assertIn(f'<a class="site-link sub-link" href="./" aria-current="page">{name}</a>', nav)
            self.assertIn(f'<link rel="canonical" href="https://civvis.ai/charts/{address}/">', page)
            self.assertIn(f"<title>{name} · CIVVIS.ai</title>", page)
            self.assertEqual(re.findall(r'(?:href|src)="(/[^"]*)"', page), [])
        self.assertRegex(PAGE, r'<header class=\"shell site-header\">\s*<!--[\s\S]*?-->\s*<nav class=\"site-nav\"[^>]*>[\s\S]*?</nav>\s*<script data-site-folder>[\s\S]*?</script>\s*<div class=\"site-brand\">\s*<div class=\"site-lockup\">')
        self.assertIn("<title>Win Analytics · CIVVIS.ai</title>", PAGE)
        for page in (PAGE, LANDING, TOURNAMENTS, VIEWER):
            self.assertNotIn(">Research</a>", page)
            self.assertNotIn(">Musings</a>", page)
            self.assertNotIn(">Charts</a>", page)
        for page, pattern in (
            # Other after Home, last, since 2026-12-25.
            (LANDING, r'>Home</a>'
                      r'\s*<div class="site-folder">\s*<a class="site-link" href="\.\./charts/general/"[^>]*>Other</a>'),
            (TOURNAMENTS, r'>Home</a>'
                          r'\s*<div class="site-folder">\s*<a class="site-link" href="\.\./general/"[^>]*>Other</a>'),
            (VIEWER, r'id="homelink" [^>]*>Home</a>\s*<div class="home-folder" id="otherfolder">\s*'
                     r'<a class="home-link" id="otherlink" href="/charts/general" target="_top"[^>]*>Other</a>'),
        ):
            self.assertRegex(page, pattern)

    def test_spread_uses_generalized_cmh_without_inflating_correlated_strata(self):
        # 2-group exact Mantel-Haenszel check: one stratum with 20 games each,
        # 12 wins vs 4 wins -> Mantel-Haenszel chi2 = (N-1)*(a*d - b*c)^2 / (n1*n2*m1*m2).
        a, b, c, d = 12, 8, 4, 16
        n1, n2, m1, m2, N = a + b, c + d, a + c, b + d, a + b + c + d
        expected_q = (N - 1) * (a * d - b * c) ** 2 / (n1 * n2 * m1 * m2)
        expected_p = float(f"{math.erfc(math.sqrt(expected_q / 2.0)):.2g}")
        res = research_page.spread(
            {"A": {("s1",): (n1, a)}, "B": {("s1",): (n2, c)}},
            {("s1",): (N, m1)},
            least=10,
        )
        self.assertEqual(res["tested"], 2)
        self.assertEqual(res["odds"], expected_p)
        # Multi-group correlated strata: summing per-group diagonal z^2 would
        # double-count the shared stratum constraint; CMH keeps df = G - 1 and
        # matches exact chi2 survival function.
        owns = {
            f"C{i}": {("s1",): (12, 6 if i == 0 else 2), ("s2",): (12, 6 if i == 0 else 2)}
            for i in range(4)
        }
        held = {("s1",): (48, 12), ("s2",): (48, 12)}
        multi = research_page.spread(owns, held, least=10)
        self.assertEqual(multi["tested"], 4)
        self.assertEqual(multi["odds"], 0.015)
        # Untested groups (< least) do not alter the tested-only CMH p-value.
        with_small = {**owns, "Tiny": {("s1",): (2, 2)}}
        held_small = {("s1",): (50, 14), ("s2",): (48, 12)}
        same = research_page.spread(with_small, held_small, least=10)
        self.assertEqual(same["tested"], 4)
        self.assertEqual(same["odds"], multi["odds"])

    def test_level_allowed_and_losses_splits_civ6_ai_rulesets_and_tracks_non_victory_losses(self):
        rows = [
            run("civvis-20261210T100000Z", "win", 170, "VICTORY_DIPLOMATIC"),
            run("civvis-20261210T110000Z", "rival_victory", 185, "VICTORY_TECHNOLOGY"),
            run("civvis-20261210T120000Z", "defeat", 95),
            run("civvis-20261210T130000Z", "abandoned", 110),
        ]
        summaries_map = {
            "civvis-20261210T100000Z": {"speed": "GAMESPEED_ONLINE", "max_turns": 250, "seat": {"victories": {"diplomatic": True, "religious": True}}},
            "civvis-20261210T110000Z": {"speed": "GAMESPEED_ONLINE", "max_turns": 250, "seat": {"victories": {"diplomatic": False, "religious": True}}},
            "civvis-20261210T120000Z": {"speed": "GAMESPEED_ONLINE", "max_turns": 250, "seat": {"victories": {"diplomatic": False, "religious": True}}},
            "civvis-20261210T130000Z": {"speed": "GAMESPEED_ONLINE", "max_turns": 250, "seat": {"victories": {"diplomatic": True, "religious": True}}},
        }
        with mock.patch.object(research_page, "summaries", side_effect=lambda _s, tags, fn: {t: fn(summaries_map[t]) for t in tags if t in summaries_map}):
            allowed, losses = research_page.level_allowed_and_losses(pathlib.Path("."), rows)
        self.assertEqual(sorted(allowed[8]), ["diplomatic", "none"])
        self.assertEqual(allowed[8]["none"]["all"]["games"], 1)
        self.assertEqual(allowed[8]["diplomatic"]["all"]["games"], 1)
        self.assertEqual(len(losses[8]), 2)
        research_page._attach_other_losses(allowed[8]["diplomatic"], losses[8], "diplomatic")
        self.assertEqual(allowed[8]["diplomatic"]["all"]["other_losses"], 1)

    def test_a_rule_set_s_window_ends_where_the_level_s_does(self):
        """2026-12-24: the 30 days with Diplomatic and Religious off ended on
        that set's own last victory, six days before the level's, and held 318
        games where the win-rate table above has 229."""
        both_off, every = {"diplomatic": False, "religious": False}, {"diplomatic": True, "religious": True}
        ends = [("20261222", "win", "VICTORY_DIPLOMATIC", every), ("20261216", "rival_victory", "VICTORY_TECHNOLOGY", both_off),
                ("20261120", "rival_victory", "VICTORY_TECHNOLOGY", both_off), ("20261216", "defeat", None, both_off), ("20261120", "abandoned", None, both_off)]
        rows, meta = [], {}
        for hour, (day, outcome, victory, on) in enumerate(ends, 10):
            tag = f"civvis-{day}T{hour}0000Z"
            rows.append(run(tag, outcome, 170, *([victory] if victory else [])))
            meta[tag] = {"speed": "GAMESPEED_ONLINE", "max_turns": 250, "seat": {"victories": on}}
        with mock.patch.object(research_page, "summaries", side_effect=lambda _s, tags, fn: {t: fn(meta[t]) for t in tags if t in meta}):
            allowed, losses = research_page.level_allowed_and_losses(pathlib.Path("."), rows)
        held = allowed[8]["diplomatic+religious"]
        research_page._attach_other_losses(held, losses[8], "diplomatic+religious", "2026-12-22")
        self.assertEqual({label: (one["games"], one.get("other_losses")) for label, one in held.items() if one}, {"7": (1, 1), "30": (1, 1), "all": (2, 2)})
        # Back from its own last game it reaches the older ones.
        groups = [{"day": day, "games": 1, "turns": {}} for day in ("2026-11-20", "2026-12-16")]
        self.assertEqual(
            [research_page.window(groups, 30)["games"], research_page.window(groups, 30, "2026-12-22")["games"]],
            [2, 1],
        )
        self.assertIsNone(research_page.window(groups, 7, "2027-01-30"))

    def test_ai_mods_toggle_and_note_explain_rhai_extra_bonuses(self):
        self.assertIn('data-rivals="mods" aria-pressed="false" title="Games against AI mods rated on ELO Rankings', PAGE)
        self.assertIn("standard RomanHoliday&#8217;s AI Rework (RHAI) builds add +1&#9733; extra AI-only bonuses", PAGE)
        self.assertIn('href="../tournaments/#bench-mods"', PAGE)

    def test_level_bonus_tooltips_match_difficulties_json(self):
        ladder = json.loads((ROOT / "data" / "difficulties.json").read_text(encoding="utf-8"))
        prince = ladder["prince"]
        prince_bits = (
            f"+{prince['ai_yield_pct']['science']}% Science/Culture/Faith",
            f"+{prince['ai_yield_pct']['production']}% Production/Gold",
            f"+{prince['ai_xp_pct']}% unit XP",
        )
        for rel_path in (
            "beta/research.html",
            "beta/tournaments.html",
            "beta/civs.html",
            "beta/random.html",
            "beta/elo.html",
            "beta/scoreboard/table.js",
        ):
            text = (ROOT / rel_path).read_text(encoding="utf-8")
            for bit in prince_bits:
                self.assertIn(bit, text, f"{rel_path} Lv 4 (prince)")
            for lv, key in ((5, "king"), (6, "emperor"), (7, "immortal"), (8, "deity")):
                row = ladder[key]
                sci = row["ai_yield_pct"]["science"]
                prod = row["ai_yield_pct"]["production"]
                cs = row["ai_combat_strength"]
                xp = row["ai_xp_pct"]
                units = row["ai_bonus_units"]
                w = units.get("warrior", 0)
                b = units.get("builder", 0)
                s = units.get("settler", 0)
                parts = [
                    f"+{sci}% Science/Culture/Faith",
                    f"+{prod}% Production/Gold",
                    f"+{cs} Combat Strength",
                    f"+{xp}% unit XP",
                    f"+{w} {'Warrior' if w == 1 else 'Warriors'}",
                    f"+{b} {'Builder' if b == 1 else 'Builders'}",
                ]
                if s:
                    parts.append(f"+{s} {'Settler' if s == 1 else 'Settlers'}")
                self.assertIn(", ".join(parts), text, f"{rel_path} Lv {lv} ({key})")

    def test_structured_search_metadata_and_benchmark_table_tooltips(self):
        page = (ROOT / "beta" / "research.html").read_text(encoding="utf-8")
        block = re.search(r'<script type="application/ld\+json">\s*(\{.*?\})\s*</script>', page, re.S)
        self.assertIsNotNone(block, "Win Analytics should expose Schema.org Dataset JSON-LD")
        data = json.loads(block.group(1))
        self.assertEqual(data.get("@context"), "https://schema.org")
        self.assertEqual(data.get("@type"), "Dataset")
        self.assertEqual(data.get("url"), "https://civvis.ai/charts/win-analytics/")
        self.assertTrue(data.get("isAccessibleForFree"))
        self.assertEqual(len(re.findall(r'<th scope="col" rowspan="2" title="[^"]+">AI level</th>', page)), 4)
        self.assertEqual(len(re.findall(r'<th scope="col" data-days="all" title="[^"]+">All</th>', page)), 4)


if __name__ == "__main__":
    unittest.main()
