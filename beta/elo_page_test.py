#!/usr/bin/env python3
"""ELO Rankings: the agents over every published fit, and Civilization VI's
own AI at each level rated from the benchmark's games against it.

    python3 beta/elo_page_test.py
"""

from __future__ import annotations

import contextlib
import datetime
import io
import json
import math
import pathlib
import re
import sys
import tempfile
import unittest
from unittest.mock import patch

import elo_page
import general_page
import home_rankings as ranks

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
PAGE = elo_page.with_scoreboard((BETA / "elo.html").read_text(encoding="utf-8"))
PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")

sys.path.insert(0, str(ROOT / "tools"))
import strategy_elo_history  # noqa: E402


def at(text: str) -> datetime.datetime:
    return datetime.datetime.strptime(text, "%Y-%m-%dT%H:%M:%SZ")


def point(when: str, **ratings) -> dict:
    return {"at": when, "ratings": {key: list(value) for key, value in ratings.items()}, "ladder": {}}


class Fit(unittest.TestCase):
    def test_a_seat_that_wins_one_game_in_six_is_level_with_each_rival(self):
        # Six seats of one strength: each wins one table in six, and the
        # level is rated exactly where our seat is.
        games = [(1000.0, 0.0, i % 6 == 0) for i in range(600)]
        fitted = elo_page.fit_level(games)
        self.assertAlmostEqual(fitted["elo"], 1000.0, delta=0.05)
        self.assertEqual((fitted["games"], fitted["wins"], fitted["bound"]), (600, 100, ""))

    def test_the_rating_is_the_tables_reading_of_the_win_rate(self):
        # Many games: the imaginary pair no longer moves it, and the level
        # sits where a table of one seat and five rivals puts it,
        # rival - seat = 400 log10((1 - p) / (5 p)).
        for p in (0.05, 0.145, 0.4, 0.7):
            n = 20000
            games = [(1100.0, 0.0, i < round(p * n)) for i in range(n)]
            expected = 1100 + 400 * math.log10((1 - p) / (5 * p))
            self.assertAlmostEqual(elo_page.fit_level(games)["elo"], expected, delta=1.0, msg=p)

    def test_more_wins_rate_the_level_lower_and_the_margin_narrows_with_games(self):
        few = elo_page.fit_level([(1000.0, 0.0, i < 3) for i in range(20)])
        more = elo_page.fit_level([(1000.0, 0.0, i < 8) for i in range(20)])
        self.assertGreater(few["elo"], more["elo"])
        wide = elo_page.fit_level([(1000.0, 0.0, i < 6) for i in range(36)])
        narrow = elo_page.fit_level([(1000.0, 0.0, i < 60) for i in range(360)])
        self.assertGreater(wide["margin"], narrow["margin"])

    def test_the_twins_margin_is_added_to_the_fits_own(self):
        alone = elo_page.fit_level([(1000.0, 0.0, i < 30) for i in range(180)])
        twinned = elo_page.fit_level([(1000.0, 40.0, i < 30) for i in range(180)])
        self.assertEqual(twinned["margin"], round(math.hypot(alone["margin"], 40.0)))

    def test_a_level_never_lost_to_or_never_beaten_is_a_bound_and_still_finite(self):
        swept = elo_page.fit_level([(1000.0, 0.0, True)] * 17)
        self.assertEqual(swept["bound"], "upper")
        shut_out = elo_page.fit_level([(1000.0, 0.0, False)] * 17)
        self.assertEqual(shut_out["bound"], "lower")
        for fitted in (swept, shut_out):
            self.assertTrue(math.isfinite(fitted["elo"]))
        self.assertLess(swept["elo"], 1000)
        self.assertGreater(shut_out["elo"], 1000)
        self.assertIsNone(elo_page.fit_level([]))

    def test_a_level_read_from_duels_meets_one_ai_a_game(self):
        # Even duels against a twin at 1000 put the level at 1000; the same
        # record at a table of five AIs puts each of them 400 * log10(5) lower.
        duels = elo_page.fit_level([(1000.0, 0.0, i < 100, 1) for i in range(200)])
        sixes = elo_page.fit_level([(1000.0, 0.0, i < 100, 5) for i in range(200)])
        self.assertAlmostEqual(duels["elo"], 1000.0, delta=1.0)
        self.assertAlmostEqual(sixes["elo"], 1000.0 - 400 * math.log10(5), delta=15.0)
        # A game named without its rivals is the six-player table it always was.
        self.assertEqual(elo_page.fit_level([(1000.0, 0.0, i < 100) for i in range(200)]), sixes)


class Twins(unittest.TestCase):
    def test_a_lane_is_rated_as_the_agent_that_plays_it(self):
        self.assertEqual(elo_page.twin("science"), "moonshot")
        self.assertEqual(elo_page.twin("religious"), "holy")
        self.assertEqual(elo_page.twin("culture"), "tourist")
        self.assertEqual(elo_page.twin("diplomatic"), "swing")
        self.assertEqual(elo_page.twin("domination"), "siege")
        self.assertEqual(elo_page.twin("score"), "tally")
        self.assertEqual(elo_page.twin("production"), "foundry")
        self.assertEqual(elo_page.twin("expansion"), "forward")
        for adaptive in (None, "", "civvis"):
            self.assertEqual(elo_page.twin(adaptive), "jack")
        # A Score game from before the live lane had the plan was the adaptive seat's.
        self.assertEqual(elo_page.twin("score", at("2026-11-16T00:00:00Z")), "jack")
        self.assertEqual(elo_page.twin("score", at("2027-01-01T00:00:00Z")), "tally")
        self.assertEqual(elo_page.twin("science", at("2026-11-16T00:00:00Z")), "moonshot")
        # Every twin is an agent of the roster.
        roster = re.findall(r'id: "([a-z]+)",\s*handle:', (ROOT / "src" / "strategies.rs").read_text(encoding="utf-8"))
        for agent in {*elo_page.TWINS.values(), elo_page.ADAPTIVE}:
            self.assertIn(agent, roster)

    def test_a_game_is_rated_against_the_fit_published_when_it_began(self):
        points = [point("2026-11-21T00:00:00Z", moonshot=(1100, 50, "")),
                  point("2026-11-22T12:00:00Z", moonshot=(1050, 30, ""))]
        self.assertEqual(elo_page.in_force(points, at("2026-11-20T00:00:00Z"))["at"], "2026-11-21T00:00:00Z")
        self.assertEqual(elo_page.in_force(points, at("2026-11-22T11:59:59Z"))["at"], "2026-11-21T00:00:00Z")
        self.assertEqual(elo_page.in_force(points, at("2026-11-22T12:00:00Z"))["at"], "2026-11-22T12:00:00Z")
        games = [{"at": at("2026-11-22T06:00:00Z"), "level": 8, "won": True, "twin": "moonshot"},
                 {"at": at("2026-11-23T06:00:00Z"), "level": 8, "won": False, "twin": "moonshot"},
                 # A twin the fit has no rating for is rated as JackOfAllTrades.
                 {"at": at("2026-11-23T07:00:00Z"), "level": 8, "won": False, "twin": "nobody"}]
        points[1]["ratings"]["jack"] = [1140, 28, ""]
        self.assertEqual(elo_page.rated(games, points),
                         {8: [(1100.0, 50.0, True, 5), (1050.0, 30.0, False, 5), (1140.0, 28.0, False, 5)]})


class Benchmark(unittest.TestCase):
    def source(self, rows: list[dict]) -> pathlib.Path:
        root = pathlib.Path(tempfile.mkdtemp())
        (root / "data").mkdir()
        (root / "data" / "tournaments.json").write_text(json.dumps({"tournaments": [
            {"name": "bench", "indefinite": True, "start": "civvis-t7-", "match": {"players": 6}},
        ]}), encoding="utf-8")
        return root

    @staticmethod
    def row(stamp: str, difficulty: str, outcome: str, target: str | None = "science", **more) -> dict:
        tag = f"civvis-t7-{stamp}"
        return {"tag": tag, "game": tag, "utc": "2026-11-23T00:00:00Z", "difficulty": difficulty,
                "outcome": outcome, "players": 6, "target": target, "civ": "CIVILIZATION_GREECE", **more}

    def test_the_benchmark_games_are_the_tournaments_finished_games_at_lv_4_to_8(self):
        rows = [
            self.row("20261122T010000Z", "DIFFICULTY_DEITY", "win"),
            self.row("20261122T020000Z", "DIFFICULTY_DEITY", "rival_victory", target="religious"),
            # A launch that never reached a board is no game.
            self.row("20261122T030000Z", "DIFFICULTY_DEITY", "unfinished"),
            # Below Prince the benchmark does not deal.
            self.row("20261122T040000Z", "DIFFICULTY_WARLORD", "win"),
            # Two of our agents at one table: either winning was a win.
            self.row("20261122T050000Z", "DIFFICULTY_KING", "win", civ="CIVILIZATION_GREECE+CIVILIZATION_ROME"),
            self.row("20261122T060000Z", "DIFFICULTY_PRINCE", "defeat", target=None),
        ]
        games = elo_page.benchmark_games(self.source(rows), rows)
        self.assertEqual(
            [(g["at"].hour, g["level"], g["won"], g["twin"]) for g in games],
            [(1, 8, True, "moonshot"), (2, 8, False, "holy"), (6, 4, False, "jack")],
        )

    def test_a_benchmark_game_against_a_mod_is_that_mods(self):
        # 2026-12-11: the scoreboard's conductor dealt RHAI and Real Strategy
        # under T11's tags; Home filed those games as Firaxis Lv 4-5 games.
        rows = [
            self.row("20261122T010000Z", "DIFFICULTY_KING", "win"),
            self.row("20261122T020000Z", "DIFFICULTY_PRINCE", "defeat"),
            self.row("20261122T050000Z", "DIFFICULTY_DEITY", "defeat"),
            # Several mods, or one the scoreboard does not rate: no game.
            self.row("20261122T030000Z", "DIFFICULTY_KING", "win"),
            self.row("20261122T040000Z", "DIFFICULTY_KING", "win"),
        ]
        tags = [row["tag"] for row in rows]
        told = {tags[1]: ("rhai",), tags[2]: ("rhai-5",), tags[3]: ("rhai", "real-strategy"), tags[4]: ("not-a-rated-mod",)}
        games = elo_page.benchmark_games(self.source(rows), rows, lambda asked: {}, lambda asked: {},
                                         lambda asked: {tag: told[tag] for tag in asked if tag in told})
        self.assertEqual([(g["at"].hour, g.get("mod")) for g in games], [(1, None), (2, "rhai"), (5, "rhai-5")])
        self.assertEqual([elo_page.rival(g) for g in games], [("level", 5), ("mod", "rhai", 4), ("mod", "rhai-5", 8)])
        self.assertEqual(elo_page.said_of({"rival_mods": ["rhai"]})[2], ("rhai",))
        self.assertEqual(elo_page.said_of({})[2], ())

    def test_a_duel_is_a_table_of_one_ai_and_a_six_player_game_of_five(self):
        rows = [
            self.row("20261122T010000Z", "DIFFICULTY_DEITY", "win"),
            self.row("20261122T020000Z", "DIFFICULTY_DEITY", "defeat", players=2),
            # A result line with no player count is read as the six-player table.
            self.row("20261122T030000Z", "DIFFICULTY_DEITY", "defeat", players=None),
        ]
        root = self.source(rows)
        (root / "data" / "tournaments.json").write_text(json.dumps({"tournaments": [
            {"name": "bench", "indefinite": True, "start": "civvis-t7-", "match": {}},
        ]}), encoding="utf-8")
        games = elo_page.benchmark_games(root, rows, lambda tags: {})
        self.assertEqual([g["rivals"] for g in games], [5, 1, 5])

    def test_each_game_carries_its_diplomatic_switch_from_its_run(self):
        rows = [
            self.row("20261122T010000Z", "DIFFICULTY_DEITY", "win"),
            self.row("20261122T020000Z", "DIFFICULTY_DEITY", "defeat"),
            # A run whose summary does not say is in neither reading.
            self.row("20261122T030000Z", "DIFFICULTY_KING", "win"),
        ]
        asked = []

        def switch(tags):
            asked.extend(tags)
            return {"civvis-t7-20261122T010000Z": True, "civvis-t7-20261122T020000Z": False}

        games = elo_page.benchmark_games(self.source(rows), rows, switch)
        self.assertEqual([g["diplo"] for g in games], [True, False, None])
        self.assertIn("civvis-t7-20261122T030000Z", asked)
        # Told its switch alone, a game is the six-player game of that switch.
        self.assertEqual([g["table"] for g in games], ["on", "off", None])

    def test_each_game_carries_the_category_it_was_played_in(self):
        # Operator 2026-12-05: "games from this tourney should update the
        # respective cateorgy for our elo scoring and win rates". A game's
        # category is its table of win rates, as its run says it; a duel and
        # a game with the Religious victory off both have the Diplomatic
        # victory off, and neither is a 6P Continents Diplo off game.
        tags = [f"civvis-t7-202611{day}T010000Z" for day in ("21", "22", "23", "24", "25")]
        rows = [self.row(tag.removeprefix("civvis-t7-"), "DIFFICULTY_DEITY", "defeat",
                         players=2 if tag == tags[3] else 3 if tag == tags[4] else 6) for tag in tags]
        root = self.source(rows)
        (root / "data" / "tournaments.json").write_text(json.dumps({"tournaments": [
            {"name": "bench", "indefinite": True, "start": "civvis-t7-", "match": {}},
        ]}), encoding="utf-8")
        said = dict(zip(tags, ["on", "off", "religion_off", "duel"]))  # the three-player game stands in no table
        games = elo_page.benchmark_games(root, rows, lambda asked: {tag: tag == tags[0] for tag in asked},
                                         lambda asked: {tag: said[tag] for tag in asked if tag in said})
        self.assertEqual([(g["table"], g["diplo"], g["rivals"]) for g in games], [
            ("on", True, 5), ("off", False, 5), ("religion_off", False, 5), ("duel", False, 1), (None, False, 2)])

    def test_a_category_told_apart_by_its_switches_is_held_by_its_tags(self):
        # The benchmark's duels are a category naming its victories, and the
        # result lines do not say them: asked with no switches, as Win
        # Analytics asks, the category holds its games and each stands in
        # the table its run names. Read with the switches enforced and none
        # given, every duel was left out of the ratings.
        duel = {"conquest": True, "score": True, "diplomatic": False, "religious": False}
        rows = [self.row("20261122T010000Z", "DIFFICULTY_DEITY", "win"),
                {**self.row("20261122T020000Z", "DIFFICULTY_DEITY", "defeat", target="domination", players=2),
                 "tag": "civvis-t9-20261201T020000Z", "game": "civvis-t9-20261201T020000Z"}]
        root = self.source(rows)
        (root / "data" / "tournaments.json").write_text(json.dumps({"tournaments": [
            {"name": "bench", "indefinite": True, "start": "civvis-t7-", "end": "civvis-t8-", "match": {"players": 6},
             "victories": {"religious": True}, "categories": [
                 {"name": "duels", "indefinite": True, "start": "civvis-t9-", "prefix": "civvis-t9-",
                  "match": {"players": 2}, "victories": duel}]},
        ]}), encoding="utf-8")
        games = elo_page.benchmark_games(root, rows, lambda asked: {tag: "t9" not in tag for tag in asked},
                                         lambda asked: {tag: "duel" if "t9" in tag else "on" for tag in asked})
        self.assertEqual([(g["table"], g["twin"], g["rivals"]) for g in games], [("on", "moonshot", 5), ("duel", "siege", 1)])

    def test_each_level_is_rated_now_and_a_point_a_day_over_its_window(self):
        points = [point("2026-11-01T00:00:00Z", moonshot=(1000, 0, ""), jack=(1000, 0, ""))]
        games = []
        start = at("2026-11-10T00:00:00Z")
        # Thirty days, as Home's reading and Win Analytics' tables count: at
        # seven a category held too few games to place five levels.
        window = elo_page.WINDOW_DAYS
        self.assertEqual(window, 30)
        days = window + 3
        for day in range(days):
            for k in range(6):
                games.append({"at": start + datetime.timedelta(days=day, hours=k), "level": 8, "won": k == 0, "twin": "moonshot"})
        # Two Prince games only: never enough for a point on the line.
        games += [{"at": start + datetime.timedelta(days=days - 1, hours=7 + k), "level": 4, "won": True, "twin": "jack"} for k in range(2)]
        games.sort(key=lambda g: g["at"])
        record = elo_page.firaxis(games, points)
        self.assertEqual(record["days"], elo_page.WINDOW_DAYS)
        self.assertEqual(record["to"], "2026-12-12T08:00:00Z")
        deity, prince = record["levels"]
        self.assertEqual((deity["level"], deity["name"], prince["level"]), (8, "Deity", 4))
        # A seat that wins one table in six against five rivals: level with them.
        self.assertAlmostEqual(deity["now"]["elo"], 1000.0, delta=0.05)
        self.assertEqual(deity["now"]["games"], window * 6)
        # A point at the end of every day the benchmark played, the last at
        # the newest game, each over the days before it.
        self.assertEqual([p[0] for p in deity["series"]][:2], ["2026-11-11T00:00:00Z", "2026-11-12T00:00:00Z"])
        self.assertEqual(deity["series"][-1][0], "2026-12-12T08:00:00Z")
        self.assertEqual([p[4] for p in deity["series"]], [min(day + 1, window) * 6 for day in range(days)])
        self.assertEqual(prince["series"], [])
        self.assertEqual((prince["now"]["games"], prince["now"]["bound"]), (2, "upper"))
        # And our agents, each from its own lane's games of that window
        # against the levels as just rated: the Science lane's one win in six
        # at Deity puts MoonshotFactory level with it, and JackOfAllTrades,
        # never beaten at Prince, is rated at least a little over it. With a
        # roster each has its handle; without one, its id.
        jack, moonshot = sorted(record["agents"], key=lambda agent: agent["id"])
        self.assertEqual((moonshot["id"], moonshot["name"], moonshot["levels"]), ("moonshot", "moonshot", [[8, window * 6, window]]))
        self.assertAlmostEqual(moonshot["now"]["elo"], deity["now"]["elo"], delta=0.05)
        self.assertEqual((moonshot["now"]["games"], moonshot["now"]["wins"], moonshot["now"]["bound"]), (window * 6, window, ""))
        self.assertEqual((jack["levels"], jack["now"]["bound"]), ([[4, 2, 2]], "lower"))
        self.assertGreater(jack["now"]["elo"], prince["now"]["elo"])
        named = elo_page.firaxis(games, points, {"moonshot": {"name": "MoonshotFactory", "tilt": "Science"}})["agents"]
        self.assertEqual({(a["id"], a["name"], a["tilt"]) for a in named}, {("moonshot", "MoonshotFactory", "Science"), ("jack", "jack", "")})
        self.assertIsNone(elo_page.firaxis([], points))


class Seats(unittest.TestCase):
    """Our agents rated in Civilization VI itself, from the benchmark games
    their lanes played (operator 2026-11-28: "we should also have data on the
    player strategies playing firaxis civ 6. please fill that out too")."""

    LEVELS = [{"level": 8, "now": {"elo": 1500.0, "margin": 60}}, {"level": 5, "now": {"elo": 900.0, "margin": 80}},
              {"level": 4, "now": None}]
    NAMES = {"holy": {"name": "LeapOfFaith", "tilt": "Religion"}, "moonshot": {"name": "MoonshotFactory", "tilt": "Science"}}

    @staticmethod
    def games(twin: str, level: int, wins: int, played: int) -> list[dict]:
        return [{"twin": twin, "level": level, "won": k < wins} for k in range(played)]

    def test_an_agent_that_wins_one_game_in_six_at_a_level_is_level_with_it(self):
        # A benchmark game is a table of the agent and five AIs at the
        # level's rating: one win in six is the rating of each of them.
        (holy,) = elo_page.seats(self.games("holy", 8, 100, 600), self.LEVELS, self.NAMES)
        self.assertEqual((holy["id"], holy["name"], holy["tilt"]), ("holy", "LeapOfFaith", "Religion"))
        self.assertAlmostEqual(holy["now"]["elo"], 1500.0, delta=0.05)
        self.assertEqual((holy["now"]["games"], holy["now"]["wins"], holy["now"]["bound"]), (600, 100, ""))
        self.assertEqual(holy["levels"], [[8, 600, 100]])

    def test_the_rating_is_the_tables_reading_of_its_wins_at_every_level_it_met(self):
        # Many games at two levels: the agent stands where its expected wins
        # against five AIs of each level's rating equal its wins.
        games = self.games("holy", 8, 900, 9000) + self.games("holy", 5, 2400, 3000)
        (holy,) = elo_page.seats(games, self.LEVELS, self.NAMES)
        r = holy["now"]["elo"]
        expected = sum(n / (1 + 5 * 10 ** ((level - r) / 400)) for level, n in ((1500.0, 9000), (900.0, 3000)))
        self.assertAlmostEqual(expected, 900 + 2400, delta=3.0)
        # Its record is kept level by level, the highest first.
        self.assertEqual(holy["levels"], [[8, 9000, 900], [5, 3000, 2400]])
        # More wins against the same levels rate it higher.
        (better,) = elo_page.seats(self.games("holy", 8, 1800, 9000) + self.games("holy", 5, 2400, 3000), self.LEVELS)
        self.assertGreater(better["now"]["elo"], r)

    def test_each_agent_is_rated_from_its_own_lane_s_games_strongest_first(self):
        games = self.games("moonshot", 8, 2, 60) + self.games("holy", 8, 20, 60)
        holy, moonshot = elo_page.seats(games, self.LEVELS, self.NAMES)
        self.assertEqual((holy["id"], moonshot["id"]), ("holy", "moonshot"))
        self.assertGreater(holy["now"]["elo"], 1500.0)
        self.assertLess(moonshot["now"]["elo"], 1500.0)
        # The fit is a person's, the rivals five AIs of the level's rating.
        self.assertEqual(holy["now"], elo_page.fit_person([([1500.0] * elo_page.RIVALS, 60.0, k < 20) for k in range(60)]))
        # An agent the roster does not name is shown by its id.
        (nobody,) = elo_page.seats(self.games("nobody", 8, 1, 6), self.LEVELS, self.NAMES)
        self.assertEqual((nobody["name"], nobody["tilt"]), ("nobody", ""))

    def test_the_levels_margin_is_added_to_the_fits_own(self):
        games = self.games("holy", 8, 30, 180)
        (alone,) = elo_page.seats(games, [{"level": 8, "now": {"elo": 1500.0, "margin": 0}}])
        (placed,) = elo_page.seats(games, self.LEVELS)
        self.assertEqual(placed["now"]["margin"], round(math.hypot(alone["now"]["margin"], 60.0)))

    def test_an_agent_never_beaten_or_never_a_winner_is_a_bound_and_still_finite(self):
        (swept,) = elo_page.seats(self.games("holy", 8, 9, 9), self.LEVELS)
        (shut_out,) = elo_page.seats(self.games("holy", 8, 0, 9), self.LEVELS)
        self.assertEqual((swept["now"]["bound"], shut_out["now"]["bound"]), ("lower", "upper"))
        self.assertGreater(swept["now"]["elo"], 1500.0)
        self.assertLess(shut_out["now"]["elo"], 1500.0)
        for fitted in (swept, shut_out):
            self.assertTrue(math.isfinite(fitted["now"]["elo"]))

    def test_a_game_at_a_level_with_no_rating_is_left_out(self):
        # Prince has no rating here: an agent that only played there has no
        # figure, and one that also played Deity is rated from those games.
        self.assertEqual(elo_page.seats(self.games("holy", 4, 3, 3), self.LEVELS), [])
        (holy,) = elo_page.seats(self.games("holy", 4, 3, 3) + self.games("holy", 8, 1, 6), self.LEVELS)
        self.assertEqual((holy["now"]["games"], holy["levels"]), (6, [[8, 6, 1]]))
        self.assertEqual(elo_page.seats([], self.LEVELS), [])


class Verified(unittest.TestCase):
    """Home's ranking from the verification games alone (operator 2026-12-07:
    "civvis elo rankings on home/ should be based only on the verification
    games played against firaxis. not on self play", and "lets make lv 4
    prince firaxis ai baseline at 1000. everything else works off of
    that")."""

    NAMES = {"holy": {"name": "LeapOfFaith", "tilt": "Religion"}, "siege": {"name": "SiegeTheDay", "tilt": "Domination"}}

    @staticmethod
    def games(twin: str, level: int, wins: int, played: int, rivals: int = 5, table: str = "off",
              at_: str = "2026-12-01T00:00:00Z") -> list[dict]:
        start = at(at_)
        return [{"at": start + datetime.timedelta(minutes=k), "twin": twin, "level": level, "won": k < wins,
                 "rivals": rivals, "table": table} for k in range(played)]

    @staticmethod
    def by_name(fitted: dict) -> dict:
        return {**{f"Lv {l['level']}": l for l in fitted["levels"]}, **{a["id"]: a for a in fitted["agents"]}}

    def test_prince_is_held_at_1000_and_a_seat_winning_its_share_against_it_stands_level_with_it(self):
        # One game in six against five Princes is a sixth of the table: level.
        fitted = self.by_name(elo_page.fit_verified(self.games("holy", 4, 10, 60)))
        self.assertEqual(fitted["Lv 4"], {"level": 4, "name": "Prince", "elo": 1000.0, "margin": 0, "bound": "", "games": 60,
                                          "wins": 10, "baseline": True})
        self.assertAlmostEqual(fitted["holy"]["elo"], 1000.0, delta=0.5)
        self.assertGreater(fitted["holy"]["margin"], 0)
        self.assertEqual(fitted["holy"]["levels"], [[4, 60, 10]])

    def test_every_other_level_is_measured_from_prince_through_the_games_of_the_agents_that_met_both(self):
        # The agent wins its share against Prince and less against Deity:
        # Deity stands above it, and it as Prince does. Through a second
        # agent that met only Deity, that one is placed from Prince too.
        games = self.games("holy", 4, 20, 120) + self.games("holy", 8, 5, 120) + self.games("siege", 8, 30, 120)
        fitted = self.by_name(elo_page.fit_verified(games))
        self.assertAlmostEqual(fitted["holy"]["elo"], 1000.0, delta=60)
        self.assertGreater(fitted["Lv 8"]["elo"], fitted["holy"]["elo"] + 150)
        # Siege wins a quarter against five Deities: above Deity.
        self.assertGreater(fitted["siege"]["elo"], fitted["Lv 8"]["elo"])
        self.assertEqual([l["level"] for l in elo_page.fit_verified(games)["levels"]], [8, 4])
        self.assertEqual([a["id"] for a in elo_page.fit_verified(games)["agents"]], ["siege", "holy"])
        # Prince's figure is the baseline whatever the games say of it.
        self.assertEqual(fitted["Lv 4"]["elo"], elo_page.BASELINE)

    def test_a_duel_meets_one_ai_a_game(self):
        # Half the duels against one Prince is level with it.
        fitted = self.by_name(elo_page.fit_verified(self.games("siege", 4, 30, 60, rivals=1)))
        self.assertAlmostEqual(fitted["siege"]["elo"], 1000.0, delta=0.5)

    def test_with_no_game_against_prince_nothing_can_be_measured_from_it(self):
        self.assertIsNone(elo_page.fit_verified(self.games("holy", 8, 3, 50)))
        # A player whose games never lead to Prince's is left out.
        games = self.games("holy", 4, 10, 60) + self.games("siege", 8, 3, 50)
        fitted = elo_page.fit_verified(games)
        self.assertEqual(([l["level"] for l in fitted["levels"]], [a["id"] for a in fitted["agents"]]), ([4], ["holy"]))

    def test_a_player_never_beaten_or_never_a_winner_is_a_bound_and_still_finite(self):
        # Prince always beaten, as it is in Civilization VI: our agent is "at
        # least" its figure, a level it never beat "at most" for us, i.e. at
        # least its own.
        games = self.games("holy", 4, 30, 30) + self.games("holy", 8, 0, 30)
        fitted = self.by_name(elo_page.fit_verified(games))
        self.assertEqual(fitted["Lv 8"]["bound"], "lower")
        self.assertEqual(fitted["Lv 4"]["bound"], "")
        self.assertEqual(fitted["holy"]["bound"], "")
        alone = self.by_name(elo_page.fit_verified(self.games("holy", 4, 30, 30)))
        self.assertEqual(alone["holy"]["bound"], "lower")
        self.assertTrue(math.isfinite(alone["holy"]["elo"]))
        self.assertGreater(alone["holy"]["elo"], 1000.0)

    def test_a_centaur_beating_deity_once_rates_above_deity_not_pulled_to_prince(self):
        # Placing a 1/1 winner against five held Deity AIs must center its
        # regularization prior on the Deity opponents it faced, not on Prince
        # (1000), which otherwise pulled a 1/1 Deity win ~128 Elo below Deity.
        held = {("level", 4): 1000.0, ("level", 8): 1674.0}
        centaur = ("centaur", "dev", 48, "jack")
        placed = elo_page.fit_tables([([(centaur, 1), (("level", 8), 5)], centaur)], ("level", 4), held)
        self.assertIsNotNone(placed)
        elo, margin = placed[0][centaur]
        self.assertGreater(elo, 1674.0)
        self.assertGreater(margin, 0.0)

    def test_simulator_standins_preserve_bounds(self):
        points = [{"at": "2026-12-23T00:00:00Z", "ladder": {"prince": 1000.0, "deity": 1950.0},
                   "ratings": {"civ6:prince": [1000.0, 0.0, ""], "civ6:deity": [1950.0, 120.0, "lower"]}}]
        sim = {row["level"]: row for row in elo_page.simulator(points)}
        self.assertEqual(sim[8]["bound"], "lower")
        self.assertNotIn("bound", sim[4])

    def test_a_mod_and_prince_that_never_won_are_not_told_apart(self):
        # Both go 0-20 against our agent. Until #8484 Prince, with no prior of
        # its own, came out 350 to 500 above such a mod, and above a King that
        # had won games. King's wins now say something of Prince, a step below
        # it, and less of the mod: a little lower, "at most", and with Prince
        # well inside its margin.
        games = (
            self.games("holy", 4, 20, 20)
            + [{**g, "mod": "real-strategy"} for g in self.games("holy", 4, 20, 20)]
            + self.games("holy", 5, 16, 20)
        )
        fitted = elo_page.fit_verified(games)
        levels = {l["level"]: l for l in fitted["levels"]}
        mod = fitted["mods"][0]
        self.assertEqual((levels[4]["elo"], mod["bound"]), (1000.0, "upper"))
        self.assertLess(abs(mod["elo"] - 1000.0), mod["margin"] / 2)
        self.assertGreater(levels[5]["elo"], levels[4]["elo"] + 200)

    def test_near_relations_are_taken_to_be_near_and_nothing_else_is(self):
        kin, level, agent = elo_page.kin, lambda n: ("level", n), lambda name, cheat=0: ("agent", name, cheat)
        mod = lambda name, n: ("mod", name, n)  # noqa: E731
        apart = lambda p, q: kin(p, p) + kin(q, q) - 2 * kin(p, q)  # noqa: E731
        everyone = [level(n) for n in range(4, 9)] + [mod(m, n) for m in ("rhai", "rhai-fair", "rhai-5-fair", "ai-plus") for n in (4, 6, 8)] \
            + [agent(a) for a in ("holy", "jack")] + [agent("holy", 2)]
        for p in everyone:
            for q in everyone:
                self.assertEqual(kin(p, q), kin(q, p), (p, q))
                # A covariance: no two go together more than each with itself.
                self.assertLessEqual(kin(p, q) ** 2, kin(p, p) * kin(q, q), (p, q))
        self.assertLess(apart(level(7), level(8)), apart(level(4), level(8)))
        self.assertLess(apart(mod("rhai", 6), mod("rhai", 8)), apart(mod("rhai", 6), mod("ai-plus", 8)))
        # A mod without its bonuses is near the mod it is made from, not the
        # other version, and no other two mods are any nearer for it.
        self.assertLess(apart(mod("rhai-fair", 4), mod("rhai", 4)), apart(mod("rhai-fair", 4), mod("rhai-5", 4)))
        self.assertEqual(apart(mod("rhai", 4), mod("rhai-5", 4)), apart(mod("rhai", 4), mod("ai-plus", 4)))
        self.assertLessEqual(set(elo_page.BONUS_FREE_OF) | set(elo_page.BONUS_FREE_OF.values()), set(elo_page.MODS))
        self.assertEqual(set(elo_page.BONUS_FREE_OF), set(elo_page.MODS_AT_PRINCE))
        self.assertLess(apart(agent("holy"), agent("jack")), apart(agent("holy"), level(4)))
        # How far our strategies stand from the AIs is the games' to say.
        self.assertEqual(kin(agent("holy"), level(4)), 0)

    def test_the_fit_is_where_the_games_and_the_relations_balance(self):
        """At the likeliest ratings the games pull each player exactly as hard
        as the prior holds it: rating = K x pull. And Immortal's games say
        something of Deity, which they did not with the imaginary pair."""
        games = self.games("holy", 4, 19, 20) + self.games("holy", 7, 12, 20) + self.games("holy", 8, 3, 6)
        tables = [elo_page.table_of(g) for g in games]
        anchor, apart = ("level", 4), {}
        ratings, read = elo_page.fit_tables(tables, anchor, apart=apart, alike=elo_page.kin)
        elo = {p: e for p, (e, _) in ratings.items()}
        pull = dict.fromkeys(elo, 0.0)
        for seats, winner in tables:
            weigh = {p: n * 10 ** (elo[p] / 400) for p, n in seats}
            for p in weigh:
                pull[p] += ((p == winner) - weigh[p] / sum(weigh.values())) * elo_page.LN
        held = {p: sum(elo_page.kin(p, q) * pull[q] for q in elo) for p in elo}
        for p in elo:
            self.assertAlmostEqual(elo[p] - elo[anchor], held[p] - held[anchor], delta=0.05, msg=str(p))
            self.assertAlmostEqual(ratings[p][1], elo_page.MARGIN_Z * apart[p, anchor], msg=str(p))
        without = [table for table in tables if (("level", 7), 5) not in table[0]]
        self.assertLess(len(without), len(tables))
        margin = lambda read, **how: elo_page.fit_tables(read, anchor, **how)[0]["level", 8][1]  # noqa: E731
        self.assertLess(margin(tables, alike=elo_page.kin), margin(without, alike=elo_page.kin) - 5)

    def test_a_strategy_s_distance_to_the_hardest_level_has_a_margin_of_its_own(self):
        fitted = elo_page.fit_verified(self.games("holy", 4, 19, 20) + self.games("holy", 8, 12, 24))
        self.assertEqual(fitted["hardest"]["level"], 8)
        agent = next(a for a in fitted["agents"] if a["id"] == "holy")
        self.assertLess(fitted["hardest"]["margins"]["holy"], agent["margin"])
        # Prince is what every figure is measured from: no distance to add.
        self.assertIsNone(elo_page.fit_verified(self.games("holy", 4, 19, 20))["hardest"])

    def test_each_category_from_its_own_games_of_the_last_thirty_days(self):
        games = sorted(
            self.games("holy", 4, 10, 60, table="off") + self.games("holy", 8, 5, 60, table="off")
            # Older than the window: not counted.
            + self.games("holy", 8, 60, 60, table="off", at_="2026-10-01T00:00:00Z")
            + self.games("holy", 4, 6, 6, table="on") + self.games("siege", 4, 15, 30, rivals=1, table="duel")
            # Never against Prince: counted, not rated.
            + self.games("moonshot", 8, 0, 20, table="religion_off"),
            key=lambda g: g["at"])
        out = elo_page.verified(games, self.NAMES)
        self.assertEqual(list(out), ["continents6_no_diplo", "continents6", "continents6_no_diplo_religion", "pangaea2_domination"])
        off = out["continents6_no_diplo"]
        self.assertEqual((off["games"], off["rated"], off["days"], off["rivals"], off["baseline"]), (120, 120, 30, 5, 4))
        self.assertEqual(off["to"], max(g["at"] for g in games).strftime("%Y-%m-%dT%H:%M:%SZ"))
        self.assertEqual(off["agents"][0]["name"], "LeapOfFaith")
        self.assertEqual(off["agents"][0]["tilt"], "Religion")
        self.assertEqual(off["agents"][0]["levels"], [[8, 60, 5], [4, 60, 10]])
        self.assertEqual((out["pangaea2_domination"]["rivals"], out["pangaea2_domination"]["agents"][0]["name"]), (1, "SiegeTheDay"))
        both = out["continents6_no_diplo_religion"]
        self.assertEqual((both["games"], both["rated"], both["levels"], both["agents"]), (20, 0, [], []))
        self.assertEqual(elo_page.verified([], self.NAMES), dict.fromkeys(elo_page.VERIFIED))
        none_on = elo_page.verified(self.games("holy", 4, 10, 60, table="off"))
        self.assertIsNone(none_on["continents6"])
        # Unnamed by the roster, an agent is its id.
        self.assertEqual(none_on["continents6_no_diplo"]["agents"][0]["name"], "holy")

    def test_disabled_victory_lane_games_drop_before_adapt_and_attribute_to_jack_after(self):
        # Pre-#7028 (before 2026-12-12T08:37:13Z): single-seat games dealt a
        # victory lane switched off in that category stayed on a dead target
        # and are excluded from both verified() and firaxis().
        pre = "2026-12-01T00:00:00Z"
        games = sorted(
            self.games("holy", 4, 10, 20, table="off", at_=pre)
            + self.games("swing", 4, 20, 20, table="off", at_=pre)
            + self.games("moonshot", 4, 10, 20, table="religion_off", at_=pre)
            + self.games("holy", 4, 0, 20, table="religion_off", at_=pre)
            + self.games("swing", 4, 0, 10, table="religion_off", at_=pre)
            + self.games("siege", 4, 15, 30, rivals=1, table="duel", at_=pre)
            + self.games("moonshot", 4, 0, 20, rivals=1, table="duel", at_=pre)
            + self.games("tourist", 4, 0, 20, rivals=1, table="duel", at_=pre)
            + self.games("holy", 4, 0, 20, rivals=1, table="duel", at_=pre)
            + self.games("swing", 4, 0, 20, rivals=1, table="duel", at_=pre),
            key=lambda g: g["at"])
        out = elo_page.verified(games, self.NAMES)
        self.assertEqual(([a["id"] for a in out["continents6_no_diplo"]["agents"]], out["continents6_no_diplo"]["games"]), (["holy"], 20))
        self.assertEqual(([a["id"] for a in out["continents6_no_diplo_religion"]["agents"]], out["continents6_no_diplo_religion"]["games"]), (["moonshot"], 20))
        self.assertEqual(([a["id"] for a in out["pangaea2_domination"]["agents"]], out["pangaea2_domination"]["games"]), (["siege"], 30))
        points = [point("2026-11-01T00:00:00Z", holy=(1000, 0, ""), jack=(1000, 0, ""), swing=(1000, 0, ""))]
        over_time = elo_page.firaxis([g for g in games if g["table"] == "off"], points)
        self.assertEqual((over_time["games"], [a["id"] for a in over_time["agents"]]), (20, ["holy"]))
        # Post-#7028 (at/after 2026-12-12T08:37:13Z): `release_disabled_target`
        # switches disabled-lane seats to the adaptive planner (`jack`), so
        # those games count as `jack` without rating the disabled strategy.
        post = "2026-12-20T00:00:00Z"
        post_games = sorted(
            self.games("holy", 4, 10, 20, table="off", at_=post)
            + self.games("swing", 4, 12, 20, table="off", at_=post)
            + self.games("moonshot", 4, 10, 20, table="religion_off", at_=post)
            + self.games("holy", 4, 8, 20, table="religion_off", at_=post)
            + self.games("siege", 4, 15, 30, rivals=1, table="duel", at_=post)
            + self.games("tourist", 4, 10, 20, rivals=1, table="duel", at_=post),
            key=lambda g: g["at"])
        post_out = elo_page.verified(post_games, self.NAMES)
        self.assertEqual((sorted(a["id"] for a in post_out["continents6_no_diplo"]["agents"]), post_out["continents6_no_diplo"]["games"]),
                         (["holy", "jack"], 40))
        self.assertEqual((sorted(a["id"] for a in post_out["continents6_no_diplo_religion"]["agents"]), post_out["continents6_no_diplo_religion"]["games"]),
                         (["jack", "moonshot"], 40))
        self.assertEqual((sorted(a["id"] for a in post_out["pangaea2_domination"]["agents"]), post_out["pangaea2_domination"]["games"]),
                         (["jack", "siege"], 50))
        post_firaxis = elo_page.firaxis([g for g in post_games if g["table"] == "off"], points)
        self.assertEqual((post_firaxis["games"], sorted(a["id"] for a in post_firaxis["agents"])), (40, ["holy", "jack"]))
        # Exact boundary at DISABLED_ADAPT_AT and non-datetime safety.
        self.assertIsNone(elo_page.resolve_disabled_lane({"table": "off", "twin": "swing", "at": at("2026-12-12T08:37:12Z")}))
        self.assertIsNone(elo_page.resolve_disabled_lane({"table": "off", "twin": "swing", "at": None}))
        exact = elo_page.resolve_disabled_lane({"table": "off", "twin": "swing", "at": at("2026-12-12T08:37:13Z")})
        self.assertEqual(exact["twin"], "jack")
        # Multi-seat tables and person games are never filtered by `disabled_lane`.
        self.assertIs(elo_page.disabled_lane({"table": "off", "twin": "swing", "seats": [(("agent", "swing", 0), 1)]}), False)
        self.assertIs(elo_page.disabled_lane({"table": "off", "twin": "swing", "person": "dev"}), False)
        self.assertIs(elo_page.disabled_lane({"table": "off", "twin": "swing"}), True)
        self.assertEqual(elo_page.rung_name(1), "Settler")
        self.assertEqual(elo_page.rung_name(10), "Deity+2")


class HotSeat(unittest.TestCase):
    @staticmethod
    def row(**changes):
        return {"tag": "ffa-20261227T140000Z", "at": "2026-12-27T14:00:00Z",
                "players": 6, "map": "Continents.lua", "map_size": "MAPSIZE_SMALL", "speed": "GAMESPEED_QUICK",
                "difficulty": "DIFFICULTY_PRINCE", "rival_difficulty": "DIFFICULTY_EMPEROR",
                "civvis_seats": 3, "agents": ["holy", "siege", "tourist"], "firaxis_seats": 3,
                "free_for_all": True, "free_for_all_teams": list(range(6)),
                "rival_mods": ["rhai-5"], "rival_mods_active": ["rhai-5"], "rival_mods_in_saves": ["rhai-5"],
                "rival_mods_match_saves": True, "rival_saves_checked": 2,
                "victories_off": [], "result_kind": "victory", "victory": "VICTORY_RELIGIOUS",
                "winner": "holy", **changes}

    def test_the_rivals_get_emperor_and_only_the_winner_gets_a_win(self):
        won = elo_page.hotseat_game(self.row())
        ai = ("mod", "rhai-5", 6)
        self.assertEqual(elo_page.table_of(won), ([(("agent", "holy", 0), 1), (("agent", "siege", 0), 1),
                                                    (("agent", "tourist", 0), 1), (ai, 3)], ("agent", "holy", 0)))
        lost = elo_page.hotseat_game(self.row(winner="firaxis", at="2026-12-28T01:00:00Z"))
        self.assertEqual(lost["winner"], ai)
        eliminated = elo_page.hotseat_game(self.row(winner="firaxis", result_kind="defeat", victory="elimination"))
        self.assertEqual(eliminated["winner"], ai)
        old = elo_page.hotseat_game(self.row(at="2026-11-01T00:00:00Z"))
        self.assertNotIn("hotseat", elo_page.verified([won])["continents6"])  # no path to the anchor
        anchor = Verified.games("holy", 4, 1, 6, table="on")
        fits = elo_page.verified([*anchor, old, won, lost])
        self.assertEqual(fits["continents6"]["rated"], 8)
        board = elo_page.scoreboard(fits)
        self.assertEqual(board["columns"][0]["hotseat"], [
            {"opponent": "Lv 6 (Emperor) RHAI v5.222 Beta", "speed": "Quick", "ours": 3, "theirs": 3,
             "games": 2, "wins": 1}])
        self.assertTrue(all("hotseat" not in c for c in board["columns"][1:]))
        scores = {r["id"]: r for r in board["rows"] if r.get("elo", {}).get("continents6") and r["kind"] != "level"}
        self.assertEqual({k: (v["cheat"], v["elo"]["continents6"]["wins"], v["elo"]["continents6"]["games"])
                          for k, v in scores.items()}, {"holy": (0, 2, 8), "tourist": (0, 0, 2),
                                                       "siege": (0, 0, 2), "rhai-5": (3, 1, 2)})
        self.assertGreater(elo_page.verified([*anchor, lost])["continents6"]["mods"][0]["elo"],
                           elo_page.verified([*anchor, won])["continents6"]["mods"][0]["elo"])

    def test_shared_prince_stock_and_other_setups(self):
        row = self.row(speed=elo_page.ONLINE)
        del row["rival_difficulty"]
        self.assertEqual(elo_page.hotseat_game(row)["seats"][-1], (("mod", "rhai-5", 4), 3))
        del row["rival_mods"]
        row.update(rival_mods_active=[], rival_mods_in_saves=[], winner="firaxis", victory="VICTORY_SCORE")
        for off, name in [([], "on"), (["VICTORY_DIPLOMATIC"], "off"),
                          (["VICTORY_DIPLOMATIC", "VICTORY_RELIGIOUS"], "religion_off")]:
            game = elo_page.hotseat_game({**row, "victories_off": off})
            self.assertEqual((game["table"], game["winner"]), (name, ("level", 4)))
        row.update(players=2, map="Pangaea.lua", map_size="MAPSIZE_DUEL", free_for_all_teams=[0, 1],
                   civvis_seats=1, firaxis_seats=1, agents=["siege"],
                   victories_off=["VICTORY_RELIGIOUS", "VICTORY_DIPLOMATIC", "VICTORY_TECHNOLOGY", "VICTORY_CULTURE"])
        self.assertEqual(elo_page.hotseat_game(row)["table"], "duel")
        self.assertIsNone(elo_page.hotseat_game({**row, "victories_off": []}))

    def test_unverified_mismatched_and_unrated_games_stay_out(self):
        for change in [
            {"free_for_all": None}, {"free_for_all_teams": [0, 0, 1, 2, 3, 4]}, {"free_for_all_teams": [0, 1]},
            {"rival_mods_active": None}, {"rival_mods_match_saves": False}, {"rival_mods_match_saves": None},
            {"rival_saves_checked": 0}, {"rival_mods_in_saves": []}, {"rival_mods": ["rhai-5-fair"]},
            {"difficulty": "DIFFICULTY_SETTLER"}, {"rival_difficulty": "DIFFICULTY_UNKNOWN"},
            {"seat_cheat_levels": {"1": 2}}, {"firaxis_cheat_levels": {"4": 3}},
            {"setup_fault": "mod mismatch"}, {"person_seat": 0}, {"person": "dev"},
            {"civvis_seats": 0}, {"firaxis_seats": 0}, {"agents": ["holy", "jack", "missing"]},
            {"agents": ["holy"]}, {"players": 10}, {"map": "Pangaea.lua"}, {"map_size": "MAPSIZE_LARGE"},
            {"speed": "GAMESPEED_EPIC"}, {"victories_off": None}, {"victories_off": ["VICTORY_CULTURE"]},
            {"diplomatic": False}, {"winner": "firaxis", "result_kind": "defeat"},
            {"victories_off": ["VICTORY_RELIGIOUS"]}, {"winner": "swing"}, {"winner": "civvis"},
            {"at": "bad"}, {"result_kind": "time"}, {"result_kind": "defeat"},
        ]:
            with self.subTest(change=change):
                self.assertIsNone(elo_page.hotseat_game(self.row(**change)))
        for mods in [["unknown"], ["rhai-5", "rhai"]]:
            self.assertIsNone(elo_page.hotseat_game(self.row(rival_mods=mods, rival_mods_active=mods, rival_mods_in_saves=mods)))

    def test_record_reads_the_testing_file_once_per_game_across_both_ledgers(self):
        first = self.row()
        entries = [first, first, self.row(tag="other-tag"), self.row(tag=first["tag"] + "-cont1", at="2026-12-27T15:00:00Z"),
                   self.row(tag="void", at="2026-12-27T16:00:00Z"), self.row(tag="tournament", at="2026-12-27T17:00:00Z")]
        with patch.object(general_page, "ledger_jsonl", return_value=entries) as ledger, \
                patch.object(ranks, "void_games", return_value={"void"}):
            games = elo_page.hotseat_games(ROOT, [{"tag": "tournament-cont2", "outcome": "win"}])
            ledger.assert_called_once_with(ROOT, general_page.HOTSEAT_TESTING_REF)
            self.assertEqual(games, [elo_page.hotseat_game(first)])
        with patch.object(general_page, "ledger_jsonl", return_value=None):
            self.assertEqual(elo_page.hotseat_games(ROOT, []), [])

    def test_hotseat_per_seat_cheat_levels_and_lv9_rivals_are_rated_when_mapped(self):
        # Mapped per-seat CIVVIS bonuses rate each agent on its cheat tier;
        # mapped Firaxis bonus overrides rate Lv 9 (Deity+1) / Lv 10 (Deity+2).
        boosted = self.row(
            seat_cheat_levels={"0": 6, "1": 0, "2": 1},
            agent_cheat_levels=[6, 0, 1],
            winner="holy",
            winner_cheat_level=6,
        )
        game = elo_page.hotseat_game(boosted)
        self.assertIsNotNone(game)
        self.assertEqual(
            game["seats"],
            [(("agent", "holy", 6), 1), (("agent", "siege", 0), 1), (("agent", "tourist", 1), 1), (("mod", "rhai-5", 6), 3)],
        )
        self.assertEqual(game["winner"], ("agent", "holy", 6))
        # Explicit `agent_cheat_levels` works even without `seat_cheat_levels`,
        # and out-of-range / non-int / mismatched cheat values stay out.
        only_acl = elo_page.hotseat_game(self.row(agent_cheat_levels=[0, 1, 0], winner="siege"))
        self.assertEqual(only_acl["winner"], ("agent", "siege", 1))
        for bad in (
            self.row(seat_cheat_levels={"0": 2}, agent_cheat_levels=[1, 0, 0]),
            self.row(seat_cheat_levels={"0": 1}, agent_cheat_levels=[0, 0, 0]),
            self.row(seat_cheat_levels={"0": True}, agent_cheat_levels=[1, 0, 0]),
            self.row(seat_cheat_levels=["bad"], agent_cheat_levels=[0, 0, 0]),
            self.row(seat_cheat_levels={"0": 7}, agent_cheat_levels=[7, 0, 0]),
            self.row(agent_cheat_levels=[-1, 0, 0]),
            self.row(agent_cheat_levels=[0, True, 0]),
            self.row(agent_cheat_levels=[0, 0]),
            self.row(agent_cheat_levels="bad"),
            self.row(seat_cheat_levels={"0": 2}, agent_cheat_levels=[2, 0, 0], winner="holy", winner_cheat_level="2"),
            self.row(seat_cheat_levels={"0": 2}, agent_cheat_levels=[2, 0, 0], winner="holy", winner_cheat_level=1),
            self.row(agents=["holy", "holy", "tourist"], seat_cheat_levels={"0": 2}, agent_cheat_levels=[2, 0, 0], winner="holy"),
        ):
            self.assertIsNone(elo_page.hotseat_game(bad), bad)
        # Mixed Lv 9 / Lv 10 / Lv 4 Firaxis AI recorded via `firaxis_levels`
        # requires `winner_firaxis_level` when Firaxis wins.
        mixed_ai = self.row(
            rival_mods=[], rival_mods_active=[], rival_mods_in_saves=[],
            rival_difficulty="DIFFICULTY_PRINCE",
            firaxis_cheat_levels={"3": 5, "4": 6},
            firaxis_levels=[9, 10, 4],
            winner="firaxis",
            winner_firaxis_level=10,
        )
        mixed_game = elo_page.hotseat_game(mixed_ai)
        self.assertIsNotNone(mixed_game)
        self.assertEqual((mixed_game["level"], mixed_game["winner"]), (10, ("level", 10)))
        self.assertEqual(mixed_game["seats"][3:], [(("level", 10), 1), (("level", 9), 1), (("level", 4), 1)])
        for bad_ai in (
            {**mixed_ai, "winner_firaxis_level": None},
            {**mixed_ai, "winner_firaxis_level": "10"},
            {**mixed_ai, "winner_firaxis_level": 8},
            {**mixed_ai, "winner": "holy", "firaxis_levels": [11, 9, 4]},
            {**mixed_ai, "winner": "holy", "firaxis_levels": [3, 9, 4]},
            {**mixed_ai, "winner": "holy", "firaxis_levels": ["9", 9, 4]},
            {**mixed_ai, "winner": "holy", "firaxis_levels": [True, 9, 4]},
        ):
            self.assertIsNone(elo_page.hotseat_game(bad_ai), bad_ai)
        anchor = Verified.games("holy", 4, 1, 6, table="on")
        fitted = elo_page.verified([*anchor, mixed_game])["continents6"]
        self.assertIn((10, "Deity+2"), [(l["level"], l["name"]) for l in fitted["levels"]])
        self.assertIn((9, "Deity+1"), [(l["level"], l["name"]) for l in fitted["levels"]])
        self.assertEqual(elo_page.mod_cheat("rhai-5", 9), 6)

    def test_verified_other_setup_hotseat_series_is_summarized_outside_the_four_columns(self):
        # Series 4: verified 10P Large Pangaea Online Diplo OFF vs Immortal RHAI v5.
        series4 = self.row(
            tag="rhai5-ffa-20261228T102526Z",
            at="2026-12-28T10:25:27Z",
            players=10, map="Pangaea.lua", map_size="MAPSIZE_LARGE", speed="GAMESPEED_ONLINE",
            civvis_seats=5, firaxis_seats=5,
            agents=["tourist", "jack", "holy", "siege", "moonshot"],
            free_for_all_teams=list(range(10)),
            rival_difficulty="DIFFICULTY_IMMORTAL",
            victories_off=["VICTORY_DIPLOMATIC"],
            diplomatic=False,
            victory="VICTORY_CULTURE",
            winner="firaxis",
        )
        # Never enters the 6P Continents Elo fit.
        self.assertIsNone(elo_page.hotseat_game(series4))
        other = elo_page.hotseat_other_game(series4)
        self.assertEqual(other, {
            "at": at("2026-12-28T10:25:27Z"),
            "setup": "10P Pangaea (Large), Diplomatic victory off",
            "opponent": "Lv 7 (Immortal) RHAI v5.222 Beta",
            "speed": "Online",
            "ours": 5, "theirs": 5, "won": False,
        })
        # Setup label handles all-victories, diplo+religion off, custom off, and mixed AI levels descending.
        self.assertEqual(elo_page.hotseat_other_game({**series4, "victories_off": [], "diplomatic": True})["setup"],
                         "10P Pangaea (Large), all victories on")
        self.assertEqual(elo_page.hotseat_other_game({**series4, "victories_off": ["VICTORY_DIPLOMATIC", "VICTORY_RELIGIOUS"]})["setup"],
                         "10P Pangaea (Large), Diplomatic and Religious victories off")
        self.assertEqual(elo_page.hotseat_other_game({**series4, "victories_off": ["VICTORY_TECHNOLOGY"], "diplomatic": True})["setup"],
                         "10P Pangaea (Large), Technology off")
        mixed = elo_page.hotseat_other_game({
            **series4, "rival_mods": [], "rival_mods_active": [], "rival_mods_in_saves": [],
            "firaxis_cheat_levels": {"5": 5}, "firaxis_levels": [9, 7, 7, 7, 7], "winner_firaxis_level": 9,
        })
        self.assertEqual(mixed["opponent"], "Lv 9 (Deity+1) Firaxis + Lv 7 (Immortal) Firaxis")
        # Standard 6P Continents games and unverified 10P games stay out of other_hotseat.
        self.assertIsNone(elo_page.hotseat_other_game(self.row()))
        self.assertIsNone(elo_page.hotseat_other_game({**series4, "rival_mods_match_saves": False}))
        # Deduplicates tournament rows, void rows, duplicate tags/timestamps, and cutoff boundaries,
        # without breaking early when skipped entries precede valid Series 4 games.
        since = at("2026-11-28T07:29:17Z")
        series4_win = {**series4, "tag": "rhai5-ffa-20261228T143516Z", "at": "2026-12-28T14:35:17Z", "winner": "holy"}
        seen_in_tourn = {**series4, "tag": "rhai5-ffa-20261228T110000Z", "at": "2026-12-28T11:00:00Z", "winner": "holy"}
        unfinished_tourn = {**series4, "tag": "rhai5-ffa-20261228T113000Z", "at": "2026-12-28T11:30:00Z"}
        void_game = {**series4, "tag": "rhai5-ffa-20261228T120000Z", "at": "2026-12-28T12:00:00Z"}
        same_start = {**series4, "tag": "rhai5-ffa-20261228T102526Z-resume", "at": "2026-12-28T10:25:27Z"}
        same_tag_new_at = {**series4, "tag": "rhai5-ffa-20261228T102526Z", "at": "2026-12-28T10:26:00Z"}
        at_cutoff = {**series4, "tag": "rhai5-ffa-20261128T072917Z", "at": "2026-11-28T07:29:17Z"}
        after_to = {**series4, "tag": "rhai5-ffa-20261229T000000Z", "at": "2026-12-29T00:00:00Z"}
        tourn_rows = [
            {"tag": "rhai5-ffa-20261228T110000Z", "game": "rhai5-ffa-20261228T110000Z", "outcome": "win"},
            {"tag": "rhai5-ffa-20261228T113000Z", "game": "rhai5-ffa-20261228T113000Z", "outcome": "unfinished"},
        ]
        feed = [
            self.row(), seen_in_tourn, void_game, at_cutoff,
            series4, same_tag_new_at, same_start, unfinished_tourn, series4_win, after_to,
        ]
        with patch.object(general_page, "ledger_jsonl", return_value=feed), \
                patch.object(ranks, "void_games", return_value={"rhai5-ffa-20261228T120000Z"}):
            unbounded = elo_page.hotseat_other(ROOT, tourn_rows, since)
            bounded = elo_page.hotseat_other(ROOT, tourn_rows, since, at("2026-12-28T14:35:17Z"))
        self.assertEqual(unbounded, [{
            "setup": "10P Pangaea (Large), Diplomatic victory off",
            "opponent": "Lv 7 (Immortal) RHAI v5.222 Beta",
            "speed": "Online", "ours": 5, "theirs": 5, "games": 4, "wins": 1,
        }])
        self.assertEqual(bounded, [{
            "setup": "10P Pangaea (Large), Diplomatic victory off",
            "opponent": "Lv 7 (Immortal) RHAI v5.222 Beta",
            "speed": "Online", "ours": 5, "theirs": 5, "games": 3, "wins": 1,
        }])
        # `scoreboard()` carries `other_hotseat` when supplied and omits it when empty.
        board = elo_page.scoreboard({}, {}, other_hotseat=bounded)
        self.assertEqual(board["other_hotseat"], bounded)
        self.assertNotIn("other_hotseat", elo_page.scoreboard({}, {}))
        # `record()` surfaces Series 4 even when it was played after the newest rated-column game.
        root = Readings.tree(1000.0, 1200.0)
        older = [{**g, "diplo": True} for g in Verified.games("holy", 4, 1, 6, table="on", at_="2026-12-01T00:00:00Z")
                 + Verified.games("holy", 4, 1, 6, table="on", at_="2026-12-28T08:00:00Z")]
        with patch.object(elo_page, "benchmark_games", return_value=older), \
                patch.object(elo_page, "official_games", return_value=[]), \
                patch.object(elo_page, "hotseat_games", return_value=[]), \
                patch.object(elo_page, "people_games", return_value=[]), \
                patch.object(ranks, "results", return_value=[]), \
                patch.object(ranks, "void_games", return_value=set()), \
                patch.object(general_page, "ledger_jsonl", return_value=[at_cutoff, series4, series4_win]):
            rec = elo_page.record(root)
        self.assertEqual(rec["scoreboard"]["other_hotseat"], [{
            "setup": "10P Pangaea (Large), Diplomatic victory off",
            "opponent": "Lv 7 (Immortal) RHAI v5.222 Beta",
            "speed": "Online", "ours": 5, "theirs": 5, "games": 2, "wins": 1,
        }])


class Scoreboard(unittest.TestCase):
    """Home's scoreboard (operator 2026-12-08: "we should have a noncheating
    elo section on home as teh default and user can check cheating to
    include the cheating as well ... lv 4 prince is 1000 for all elo scales.
    4 cols ... we want all civvis ai strategies, eventually all tested 0-4
    cheat level. the firaxis ai effectively prince-deity is cheat lv 0-4. we
    should also add in the top civ strategy mods (rhai and real strategy at
    least) tested at cheat lv 0-4 ... only can count official games played
    against firaxis ai (single player or hotseat setups). should have dev
    elo in the ranking as well ... dev+<ai strategy> ... something like
    Dev+HolyRoller")."""

    NAMES = {"holy": {"name": "LeapOfFaith", "tilt": "Religion"}, "siege": {"name": "SiegeTheDay", "tilt": "Domination"},
             "tourist": {"name": "CultureShock", "tilt": "Culture"}}
    games = staticmethod(Verified.games)

    @staticmethod
    def row(stamp: str, difficulty: str, outcome: str, target: str | None = "religious", prefix: str = "civvis-t12-", **more) -> dict:
        tag = f"{prefix}{stamp}"
        return {"tag": tag, "game": tag, "difficulty": difficulty, "outcome": outcome, "target": target, "players": 6,
                "map": "Continents.lua", "civ": "CIVILIZATION_ROME", "utc": "2026-12-06T12:00:00Z", **more}

    def test_a_table_of_several_seats_is_fitted_as_the_one_model_says(self):
        # Two of ours and four Princes, every seat as strong as the next:
        # each of ours wins a table in six, and both stand level with Prince.
        prince, holy, siege = ("level", 4), ("agent", "holy", 0), ("agent", "siege", 0)
        seats = [(holy, 1), (siege, 1), (prince, 4)]
        tables = [(seats, holy if k % 6 == 0 else siege if k % 6 == 1 else prince) for k in range(600)]
        ratings, kept = elo_page.fit_tables(tables, prince)
        self.assertEqual(len(kept), 600)
        self.assertEqual(ratings[prince], (1000.0, 0.0))
        for ours in (holy, siege):
            self.assertAlmostEqual(ratings[ours][0], 1000.0, delta=0.5)
            self.assertGreater(ratings[ours][1], 0)
        # A seat listed twice is one player with two seats; a table whose
        # winner did not sit at it is no table; no table with the anchor,
        # no fit.
        twice, _ = elo_page.fit_tables([([(holy, 1), (prince, 2), (prince, 3)], holy if k % 6 == 0 else prince) for k in range(600)], prince)
        self.assertAlmostEqual(twice[holy][0], 1000.0, delta=0.5)
        self.assertEqual(elo_page.fit_tables([(seats, ("level", 8))] + tables[:6], prince)[1], tables[:6])
        self.assertIsNone(elo_page.fit_tables([([(holy, 1), (("level", 8), 5)], holy)], prince))

    def test_how_far_apart_two_players_stand_has_an_error_of_its_own(self):
        # Two of ours meet Deity often and Prince seldom: where they stand
        # from Prince is known badly, and from each other well.
        prince, deity = ("level", 4), ("level", 8)
        holy, moon = ("agent", "holy", 0), ("agent", "moonshot", 0)
        tables = [([(holy, 1), (deity, 5)], holy if k < 100 else deity) for k in range(300)]
        tables += [([(moon, 1), (deity, 5)], moon if k < 60 else deity) for k in range(300)]
        tables += [([(holy, 1), (prince, 5)], holy if k < 9 else prince) for k in range(10)]
        apart: dict = {}
        ratings, _ = elo_page.fit_tables(tables, prince, apart=apart)
        between = elo_page.MARGIN_Z * apart[holy, moon]
        self.assertLess(between, 80)
        self.assertGreater(min(ratings[holy][1], ratings[moon][1]), 250)
        # It is the margin of one were the other the baseline, and with the
        # baseline it is the margin on the page.
        from_moon, _ = elo_page.fit_tables(tables, moon)
        self.assertAlmostEqual(between, from_moon[holy][1], places=6)
        self.assertAlmostEqual(ratings[holy][0] - ratings[moon][0], from_moon[holy][0] - 1000, places=6)
        self.assertAlmostEqual(elo_page.MARGIN_Z * apart[prince, holy], ratings[holy][1], places=6)
        # The leader, and the gap each other strategy has to show: 95% over
        # all of them, so with one other it is the plain margin.
        self.assertEqual(elo_page.leading(ratings, apart), {"id": "holy", "gaps": {"moonshot": round(between)}})
        third = ("agent", "swing", 0)
        tables += [([(third, 1), (deity, 5)], third if k < 3 else deity) for k in range(10)]
        # Neither a strategy given bonuses nor one the game cannot test leads.
        tables += [([(player, 1), (deity, 5)], player) for player in (("agent", "holy", 2), ("agent", "ByTheBook", 0)) for _ in range(9)]
        apart.clear()
        ratings, _ = elo_page.fit_tables(tables, prince, apart=apart)
        lead = elo_page.leading(ratings, apart)
        self.assertEqual((lead["id"], sorted(lead["gaps"])), ("holy", ["moonshot", "swing"]))
        self.assertAlmostEqual(lead["gaps"]["moonshot"], 2.3940 * apart[holy, moon], delta=0.51)
        self.assertGreater(lead["gaps"]["swing"], 2 * lead["gaps"]["moonshot"])
        self.assertIsNone(elo_page.leading({prince: (1000.0, 0.0), holy: (1500.0, 90.0)}, apart))
        self.assertIsNone(elo_page.leading(ratings, {}))
        # Propagating held-opponent SE widens placed-entrant margins relative to zero SE.
        person = ("person", "dev")
        person_tables = [([(person, 1), (deity, 5)], person if k < 10 else deity) for k in range(30)]
        fixed, _ = elo_page.fit_tables(person_tables, prince, held={prince: 1000.0, deity: 1600.0})
        uncertain, _ = elo_page.fit_tables(person_tables, prince, held={prince: 1000.0, deity: 1600.0}, held_se={deity: 120.0})
        self.assertAlmostEqual(fixed[person][0], uncertain[person][0], places=4)
        self.assertGreater(uncertain[person][1], fixed[person][1] + 50.0)

    def test_one_seat_against_k_of_another_is_the_fit_the_benchmark_always_had(self):
        # 1 / (1 + k * 10^((them - us) / 400)): a seat that wins 2 in 7
        # against five Princes stands 400 log10(2) over them.
        games = self.games("holy", 4, 2000, 7000)
        fitted = elo_page.fit_verified(games)
        self.assertAlmostEqual(fitted["agents"][0]["elo"], 1000 + 400 * math.log10(2), delta=1.0)
        self.assertEqual((fitted["tables"], fitted["boosted"], fitted["mods"], fitted["people"], fitted["centaurs"]), (7000, [], [], [], []))

    def test_who_sat_in_our_seat_and_what_the_ais_played_are_players_of_their_own(self):
        base = self.games("holy", 4, 20, 60) + self.games("holy", 8, 10, 60)
        more = ([{**g, "cheat": 2} for g in self.games("holy", 8, 30, 60)]
                + [{**g, "mod": "rhai"} for g in self.games("holy", 8, 3, 60)]
                + [{**g, "mod": "rhai"} for g in self.games("holy", 4, 10, 60)]
                + [{**g, "person": "dev"} for g in self.games("holy", 8, 15, 60)]
                + [{**g, "person": "dev", "closer": "holy", "handover": 54} for g in self.games("holy", 8, 20, 60)])
        fitted = elo_page.fit_verified(base + more)
        self.assertEqual([a["id"] for a in fitted["agents"]], ["holy"])
        self.assertEqual(fitted["agents"][0]["games"], 240)       # its own, with none of the bonused games
        self.assertEqual(fitted["agents"][0]["levels"], [[8, 60, 10], [4, 60, 20]])
        boosted, = fitted["boosted"]
        self.assertEqual((boosted["id"], boosted["cheat"], boosted["games"], boosted["wins"]), ("holy", 2, 60, 30))
        # Given two steps of the AI bonuses it wins more against Deity than with none.
        self.assertGreater(boosted["elo"], fitted["agents"][0]["elo"] + 100)
        self.assertEqual([(m["id"], m["level"], m["games"], m["wins"]) for m in fitted["mods"]], [("rhai", 8, 60, 3), ("rhai", 4, 60, 10)])
        deity = next(l for l in fitted["levels"] if l["level"] == 8)
        # The AI on the mod lost fewer to the same seat than Firaxis' own at Deity: it stands above it.
        self.assertGreater(fitted["mods"][0]["elo"], deity["elo"])
        self.assertEqual([(p["name"], p["games"], p["wins"], p["levels"]) for p in fitted["people"]], [("dev", 60, 15, [[8, 60, 15]])])
        self.assertEqual([(p["person"], p["turn"], p["id"], p["games"], p["wins"]) for p in fitted["centaurs"]],
                         [("dev", 54, "holy", 60, 20)])
        self.assertGreater(fitted["centaurs"][0]["elo"], fitted["people"][0]["elo"])
        self.assertEqual(fitted["tables"], 420)
        # Each category names them from the roster and the mods' own names.
        out = elo_page.verified(sorted(base + more, key=lambda g: g["at"]), self.NAMES)["continents6_no_diplo"]
        self.assertEqual((out["games"], out["rated"], out["rivals"]), (420, 420, 5))
        self.assertEqual((out["boosted"][0]["name"], out["mods"][0]["name"], out["centaurs"][0]["name"]), ("LeapOfFaith", "RHAI v3.2.8", "LeapOfFaith"))

    def test_the_mods_series_is_read_by_its_tags_each_game_against_the_mod_its_summary_names(self):
        rows = [self.row("20261206T030000Z", "DIFFICULTY_DEITY", "rival_victory"),
                self.row("20261206T040000Z", "DIFFICULTY_PRINCE", "win", target="science"),
                self.row("20261206T043000Z", "DIFFICULTY_EMPEROR", "rival_victory", target="religious"),
                self.row("20261206T050000Z", "DIFFICULTY_DEITY", "win"),              # a difficulty mod: no reading
                self.row("20261206T060000Z", "DIFFICULTY_DEITY", "win"),              # no summary: nothing says what it met
                self.row("20261206T070000Z", "DIFFICULTY_KING", "win", players=2),    # Firaxis' own AI in that series
                self.row("20261206T080000Z", "DIFFICULTY_DEITY", "unfinished"),
                self.row("20261206T090000Z", "DIFFICULTY_DEITY", "win", prefix="civvis-t11-")]
        told = {"civvis-t12-20261206T030000Z": ("off", ["real-strategy"]), "civvis-t12-20261206T040000Z": ("on", ["rhai"]),
                "civvis-t12-20261206T043000Z": ("off", ["rhai-5"]),
                "civvis-t12-20261206T050000Z": ("on", ["deity-plus-plus"]), "civvis-t12-20261206T070000Z": ("duel", []),
                "civvis-t12-20261206T080000Z": ("on", ["rhai"]), "civvis-t11-20261206T090000Z": ("on", ["rhai"])}
        games = elo_page.mod_games(ROOT, rows, [], said=lambda tags: {tag: told[tag] for tag in tags if tag in told})
        self.assertEqual([(g["at"], g["level"], g["won"], g["twin"], g["rivals"], g["table"], g["mod"]) for g in games], [
            (at("2026-12-06T03:00:00Z"), 8, False, "holy", 5, "off", "real-strategy"),
            (at("2026-12-06T04:00:00Z"), 4, True, "moonshot", 5, "on", "rhai"),
            (at("2026-12-06T04:30:00Z"), 6, False, "holy", 5, "off", "rhai-5"),
            (at("2026-12-06T07:00:00Z"), 5, True, "holy", 1, "duel", None)])
        self.assertEqual(elo_page.rival(games[0]), ("mod", "real-strategy", 8))
        self.assertEqual(elo_page.rival(games[2]), ("mod", "rhai-5", 6))
        self.assertEqual(elo_page.rival(games[3]), ("level", 5))
        # A tournament the site lists that holds those tags has them as the benchmark's games.
        self.assertEqual(elo_page.mod_games(ROOT, rows, [{"start": "civvis-t12-"}], said=lambda tags: told), [])
        self.assertEqual(elo_page.mod_games(ROOT, None, []), [])

    def test_matching_fair_losses_are_separate_games_and_only_a_new_result_breaks_the_tie(self):
        # The first Prince games of both Fair builds were losses to the
        # same lane, one table apiece even when the mod had five seats.
        mods = ("rhai-fair", "rhai-5-fair", "rhai-5")
        rows = [self.row(f"20261206T0{i}0000Z", "DIFFICULTY_PRINCE", outcome)
                for i, outcome in enumerate(("win", "win", "rival_victory", "rival_victory"))]
        told = {row["tag"]: ("off", [mod]) for row, mod in zip(rows, (*mods, "rhai-5-fair"))}

        def cells(results):
            games = elo_page.mod_games(ROOT, results, [], said=lambda tags: told)
            games += self.games("holy", 4, 10, 30)
            board = elo_page.scoreboard(elo_page.verified(games, self.NAMES), self.NAMES)
            return {r["id"]: r["elo"]["continents6_no_diplo"] for r in board["rows"]
                    if r["kind"] == "mod" and r["level"] == 4}

        alone = cells(rows[:2])
        self.assertEqual(alone["rhai-fair"], alone["rhai-5-fair"])
        # RHAI v5 beats us with its bonuses: that tells on the same planner
        # without them, and on the other version hardly at all.
        first = cells(rows[:3])
        moved = {mod: first[mod]["elo"] - alone[mod]["elo"] for mod in mods[:2]}
        self.assertGreater(moved["rhai-5-fair"], 5 * abs(moved["rhai-fair"]))
        fair = first["rhai-5-fair"]
        self.assertEqual((fair["games"], fair["wins"], fair["bound"]), (1, 1, "upper"))
        self.assertEqual(fair["matchup"], "5 seats against CIVVIS LeapOfFaith")
        self.assertEqual(first["rhai-5"]["bound"], "lower")
        later = cells(rows)
        self.assertEqual([later[mod]["games"] for mod in mods], [1, 2, 1])
        self.assertEqual(later["rhai-5-fair"]["bound"], "")
        self.assertNotIn("matchup", later["rhai-5-fair"])
        self.assertGreater(later["rhai-5-fair"]["elo"], later["rhai-fair"]["elo"])

    def test_older_tournament_handles_match_the_current_roster(self):
        roster = elo_page.ranks.roster(ROOT)
        for old, key in (("ProdMaxxer", "foundry"), ("TouristTrap", "tourist"), ("HolyRoller", "holy"),
                         ("MoonshotMaven", "moonshot")):
            current = roster[key]["name"]
            self.assertEqual(elo_page.tournament_handle(old), current)
            self.assertEqual(elo_page.tournament_handle(current), current)

    def test_a_table_of_two_of_ours_and_four_ais_is_read_from_who_sat_and_who_won(self):
        spec = {"start": "civvis-t13-", "prefix": "civvis-t13-", "indefinite": True, "by_player": True,
                "match": {"difficulty": "DIFFICULTY_PRINCE", "players": 6, "map": "Continents.lua"}}

        def sat(winner, kind, ai="RHAI", second="SiegeTheDay", first="LeapOfFaith", **more):
            return {"players": [{"seat": 0, "name": first, "kind": "civvis", "seats": 1},
                                {"seat": 1, "name": second, "kind": "civvis", "seats": 1, **more},
                                {"seat": None, "name": ai, "kind": "ai", "seats": 4}], "winner": winner, "winner_kind": kind}

        rows = [self.row(f"20261207T0{k}0000Z", "DIFFICULTY_PRINCE", "win", target="holy+siege", prefix="civvis-t13-",
                         civ="CIVILIZATION_ROME+CIVILIZATION_GAUL") for k in range(1, 7)]
        told = {rows[0]["tag"]: ("off", ["rhai"], sat("SiegeTheDay", "civvis")),
                rows[1]["tag"]: ("on", [], sat("Firaxis AI", "ai", ai="Firaxis AI")),
                rows[2]["tag"]: ("religion_off", ["rhai"], sat("HolyRoller", "civvis", first="HolyRoller", cheat=3)),
                rows[3]["tag"]: ("off", ["rhai"], sat(None, None)),                         # nobody won
                rows[4]["tag"]: ("off", ["rhai"], sat("LeapOfFaith", "civvis", second="Stranger")),   # not on the roster
                rows[5]["tag"]: ("off", ["ai-booster"], sat("LeapOfFaith", "civvis"))}       # a mod with bonuses of its own
        games = elo_page.table_games(ROOT, rows, [spec], self.NAMES, said=lambda tags: {tag: told[tag] for tag in tags if tag in told})
        holy, siege = ("agent", "holy", 0), ("agent", "siege", 0)
        self.assertEqual([(g["level"], g["table"], g["seats"], g["winner"]) for g in games], [
            (4, "off", [(holy, 1), (siege, 1), (("mod", "rhai", 4), 4)], siege),
            (4, "on", [(holy, 1), (siege, 1), (("level", 4), 4)], ("level", 4)),
            (4, "religion_off", [(holy, 1), (("agent", "siege", 3), 1), (("mod", "rhai", 4), 4)], holy)])
        # A definition that does not count wins by player has no such table.
        self.assertEqual(elo_page.table_games(ROOT, rows, [{**spec, "by_player": False}], self.NAMES, said=lambda tags: told), [])
        # The benchmark's own reading leaves the same rows out: two of ours were at each.
        self.assertTrue(all("+" in row["civ"] for row in rows))

    def test_a_person_s_games_count_when_firaxis_ai_sat_at_the_table(self):
        def line(tag, **more):
            return json.dumps({"tag": tag, "at": "2026-12-08T01:00:00Z", "person": "dev", "agents": [], "winner": "person",
                               "difficulty": "DIFFICULTY_DEITY", "players": 6, "firaxis": 5, "map": "Continents.lua",
                               "map_size": "MAPSIZE_SMALL", "speed": "GAMESPEED_ONLINE", "victories_off": [], **more})

        duel_off = ["VICTORY_TECHNOLOGY", "VICTORY_CULTURE", "VICTORY_RELIGIOUS", "VICTORY_DIPLOMATIC"]
        text = "\n".join([
            line("solo"),
            line("lost", at="2026-12-08T02:00:00Z", winner="firaxis", victories_off=["VICTORY_DIPLOMATIC"]),
            line("closed", at="2026-12-08T03:00:00Z", closer="holy", taken_over={"turn": 54},
                 victories_off=["VICTORY_DIPLOMATIC", "VICTORY_RELIGIOUS"]),
            line("hotseat", at="2026-12-08T04:00:00Z", agents=["holy", "siege"], agent_cheat_level=[0, 2], firaxis=3, winner="siege"),
            line("duel", at="2026-12-08T05:00:00Z", players=2, firaxis=1, map="Pangaea.lua", map_size="MAPSIZE_DUEL",
                 victories_off=duel_off, rival_mods=["rhai"], person="Dev"),
            # No Firaxis AI at the table (a duel with one of our agents): not an official game.
            line("agents-only", agents=["holy"], firaxis=0, players=2),
            line("warlord", difficulty="DIFFICULTY_WARLORD"),          # below Prince the game helps the person
            # A person's table on another map, of another size: the six-player
            # category of its victories (operator: "elo ratings for everything").
            line("pangaea-four", at="2026-12-08T06:00:00Z", map="Pangaea.lua", map_size="MAPSIZE_TINY", players=4, firaxis=3),
            line("standard", speed="GAMESPEED_STANDARD"),
            line("duel-with-science", players=2, firaxis=1, map="Pangaea.lua", map_size="MAPSIZE_DUEL", victories_off=["VICTORY_DIPLOMATIC"]),
            line("no-switches", victories_off=None),
            line("stranger-won", agents=["holy"], firaxis=4, winner="civvis"),
            "not json"])
        games = elo_page.official_games(ROOT, text)
        dev, deity = ("person", "dev"), ("level", 8)
        self.assertEqual([(g["table"], g["seats"], g["winner"]) for g in games], [
            ("on", [(dev, 1), (deity, 5)], dev),
            ("off", [(dev, 1), (deity, 5)], deity),
            ("religion_off", [(("centaur", "dev", 54, "holy"), 1), (deity, 5)], ("centaur", "dev", 54, "holy")),
            ("on", [(dev, 1), (("agent", "holy", 0), 1), (("agent", "siege", 2), 1), (deity, 3)], ("agent", "siege", 2)),
            ("duel", [(dev, 1), (("mod", "rhai", 8), 1)], dev),
            ("on", [(dev, 1), (deity, 3)], dev)])
        self.assertEqual({g["level"] for g in games}, {8})
        # The reading against the agents' simulator ratings leaves a table with Firaxis AI at it out.
        self.assertEqual(elo_page.people_games(ROOT, text), [
            {"at": at("2026-12-08T01:00:00Z"), "person": "dev", "agents": ["holy"], "won": True, "diplo": None, "tag": "agents-only"}])

    def test_a_game_the_person_left_unfinished_is_read_by_its_standing(self):
        """Operator 2026-12-08: "dev elo should be based on the partial games
        we have that are fully commanded by the human dev". A standing is the
        order it is: who led among all, then who led among the rest, down to
        the person's place."""
        def line(tag, standing, **more):
            return json.dumps({"tag": tag, "at": "2026-12-08T01:00:00Z", "person": "dev", "agents": ["holy"],
                               "agent_cheat_level": [0], "winner": "firaxis", "victory": "standing", "turn": 48,
                               "difficulty": "DIFFICULTY_DEITY", "players": 5, "firaxis": 2,
                               "firaxis_levels": ["DIFFICULTY_DEITY", "DIFFICULTY_PRINCE"], "map": "Pangaea.lua",
                               "map_size": "MAPSIZE_SMALL", "speed": "GAMESPEED_ONLINE", "victories_off": [],
                               "standing": standing, **more})

        deity = {"who": "firaxis", "difficulty": "DIFFICULTY_DEITY"}
        prince = {"who": "firaxis", "difficulty": "DIFFICULTY_PRINCE"}
        text = "\n".join([
            line("second", [deity, {"who": "person"}, {"who": "holy", "cheat": 0}, prince]),
            line("first", [{"who": "person"}, deity, {"who": "holy", "cheat": 0}], at="2026-12-08T02:00:00Z",
                 winner="person"),
            # Nobody of Civilization VI's own AI in the order: no official game.
            line("no-firaxis-met", [{"who": "person"}, {"who": "holy", "cheat": 0}]),
            # A player the table did not seat, and a standing without the person.
            line("stranger", [deity, {"who": "person"}, {"who": "siege", "cheat": 0}]),
            line("person-left-out", [deity, prince]),
            # The game's ending with Firaxis AI at two levels: the one at `winner_difficulty`.
            json.dumps({"tag": "taken", "at": "2026-12-08T03:00:00Z", "person": "dev", "closer": "jack", "agents": ["holy"],
                        "taken_over": {"tag": "second", "turn": 48},
                        "winner": "firaxis", "winner_difficulty": "DIFFICULTY_PRINCE", "difficulty": "DIFFICULTY_DEITY",
                        "players": 5, "firaxis": 2, "firaxis_levels": ["DIFFICULTY_DEITY", "DIFFICULTY_PRINCE"],
                        "map": "Pangaea.lua", "speed": "GAMESPEED_ONLINE", "victories_off": []}),
            # Two levels and no word of which won: not guessed.
            json.dumps({"tag": "unsaid", "at": "2026-12-08T04:00:00Z", "person": "dev", "closer": "jack", "agents": [],
                        "winner": "firaxis", "difficulty": "DIFFICULTY_DEITY", "players": 5, "firaxis": 2,
                        "firaxis_levels": ["DIFFICULTY_DEITY", "DIFFICULTY_PRINCE"], "map": "Pangaea.lua",
                        "victories_off": []})])
        games = elo_page.official_games(ROOT, text)
        dev, holy, d8, p4 = ("person", "dev"), ("agent", "holy", 0), ("level", 8), ("level", 4)
        centaur = ("centaur", "dev", 48, "jack")
        # The Deity AI's head start is in no standing, ahead of the person or
        # behind (`head_start`); the finished game keeps it.
        self.assertEqual([(g["table"], g["seats"], g["winner"], g.get("stage")) for g in games], [
            ("on", [(dev, 1), (holy, 1), (p4, 1)], dev, None),
            ("on", [(dev, 1), (holy, 1)], dev, None),
            ("on", [(centaur, 1), (holy, 1), (d8, 1), (p4, 1)], p4, None)])
        self.assertEqual([elo_page.head_start(p_) for p_ in (d8, ("level", 5), ("mod", "rhai", 8), p4,
                                                              ("mod", "rhai", 4), holy, None)],
                         [True, True, True, False, False, False, False])
        # Counted once a game, and the person's place ahead of the players who
        # began even rates them above them.
        games = sorted(games + self.games("holy", 4, 40, 80, table="on") + self.games("holy", 8, 10, 80, table="on"),
                       key=lambda g: g["at"])
        read = elo_page.verified(games, self.NAMES)["continents6"]
        self.assertEqual((read["games"], read["rated"]), (163, 163))
        person = read["people"][0]
        self.assertEqual((person["name"], person["games"], person["wins"], person["bound"]), ("dev", 2, 2, "lower"))
        self.assertGreater(person["elo"], next(a["elo"] for a in read["agents"] if a["id"] == "holy"))
        # They place the person and the centaur on the scale the verification
        # games make and move nobody on it: the levels and the agents read as
        # they do without them, their games and wins too.
        alone = elo_page.verified([g for g in games if "seats" not in g], self.NAMES)["continents6"]
        for group in ("levels", "agents"):
            self.assertEqual(read[group], alone[group])
        self.assertEqual([(p_["person"], p_["turn"], p_["id"], p_["games"], p_["wins"]) for p_ in read["centaurs"]],
                         [("dev", 48, "jack", 1, 0)])
        # An agent with no figure from the verification games stays without
        # one: it is left out of the person's table.
        jack = "\n".join([line("with-jack", [prince, {"who": "person"}, {"who": "jack", "cheat": 0}], agents=["jack"])])
        read = elo_page.verified(sorted(elo_page.official_games(ROOT, jack) + self.games("holy", 8, 10, 80, table="on")
                                        + self.games("holy", 4, 40, 80, table="on"), key=lambda g: g["at"]),
                                 self.NAMES)["continents6"]
        self.assertEqual([a["id"] for a in read["agents"]], ["holy"])
        # Second to the Prince AI, ahead of JackOfAllTrades alone: the place
        # says nothing (nobody rated was behind them), so their figure is at
        # most what it is. Ahead of a rated player it would be no bound
        # (above, ahead of LeapOfFaith and the Prince AI).
        self.assertEqual([(p_["name"], p_["games"], p_["wins"], p_["bound"]) for p_ in read["people"]],
                         [("dev", 1, 0, "upper")])

    def test_a_version_of_civvis_is_a_date_in_eight_digits(self):
        # Operator 2026-12-24: "lets use 20261224 instead of 26-12-24".
        for at, said in (("2026-12-24", "20261224"), ("2027-01-05T03:04:05Z", "20270105"), ("20261224", None), ("", None), (None, None)):
            self.assertEqual(elo_page.version(at), said)
        self.assertEqual([elo_page.player_name(8, "CIVVIS LeapOfFaith", "20270105"), elo_page.player_name(6, "Firaxis"), elo_page.level_name(10)],
                         ["Lv 8 (Deity) CIVVIS LeapOfFaith 20270105", "Lv 6 (Emperor) Firaxis", "Lv 10 (Deity+2)"])

    def test_every_player_has_a_row_rated_yet_or_not(self):
        games = sorted(
            self.games("holy", 4, 20, 60, table="on") + self.games("holy", 8, 10, 60, table="on")
            + [{**g, "mod": "ai-plus"} for g in self.games("holy", 8, 5, 30, table="on")]
            + [{**g, "mod": "rhai-5"} for g in self.games("holy", 4, 15, 30, table="on")]
            + [{**g, "cheat": 1} for g in self.games("siege", 4, 20, 30, rivals=1, table="duel")]
            + self.games("siege", 4, 10, 30, rivals=1, table="duel")
            + [{**g, "person": "dev", "closer": "holy", "handover": 54} for g in self.games("holy", 4, 9, 30, table="off")]
            + [{**g, "person": "ada"} for g in self.games("holy", 4, 9, 30, table="off")],
            key=lambda g: g["at"])
        board = elo_page.scoreboard(elo_page.verified(games, self.NAMES), self.NAMES)
        self.assertEqual([c["key"] for c in board["columns"]], list(elo_page.SCOREBOARD))
        self.assertEqual([(c["games"], c["rated"]) for c in board["columns"]], [(180, 180), (60, 60), (0, 0), (60, 60)])
        self.assertEqual((board["baseline"], board["days"]), (4, 30))
        rows = {(r["kind"], r.get("id", r.get("level")), r["cheat"]): r for r in board["rows"]}
        self.assertEqual(len(rows), len(board["rows"]))
        # Every strategy of the roster, with no bonus; every level; the
        # listed mods at every level; Dev.
        for agent in self.NAMES:
            self.assertIn(("agent", agent, 0), rows)
        self.assertEqual([(r["level"], r["cheat"], r["player"]) for r in board["rows"] if r["kind"] == "level"],
                         [(4, 0, "Lv 4 (Prince) Firaxis"), (5, 1, "Lv 5 (King) Firaxis"), (6, 2, "Lv 6 (Emperor) Firaxis"),
                          (7, 3, "Lv 7 (Immortal) Firaxis"), (8, 4, "Lv 8 (Deity) Firaxis")])
        self.assertEqual([(r["id"], r["level"], r["cheat"]) for r in board["rows"] if r["kind"] == "mod"],
                         [(mod, level, elo_page.mod_cheat(mod, level))
                          for mod in ("rhai", "rhai-5", "real-strategy") for level in (4, 5, 6, 7, 8)]
                         + [("rhai-fair", 4, 0), ("rhai-5-fair", 4, 0), ("ai-plus", 8, 4)])
        # Operator 2026-12-24: "yes non cheating RHAI should be on the table":
        # both versions, unrated yet, among the rows with no cheating.
        self.assertEqual([(r["player"], r["elo"]) for r in board["rows"] if r.get("id") in elo_page.MODS_AT_PRINCE],
                         [("Lv 4 (Prince) RHAI v3.2.8 Fair", dict.fromkeys(elo_page.SCOREBOARD)),
                          ("Lv 4 (Prince) RHAI v5.222 Fair", dict.fromkeys(elo_page.SCOREBOARD))])
        self.assertEqual([elo_page.mod_cheat(mod, level) for mod in elo_page.MODS_AT_PRINCE for level in (4, 8)], [0, 4, 0, 4])
        self.assertEqual([(r["level"], r["cheat"]) for r in board["rows"] if r["kind"] == "mod" and r["id"] == "rhai"],
                         [(4, 1), (5, 2), (6, 3), (7, 4), (8, 5)])
        self.assertEqual([(r["level"], r["cheat"]) for r in board["rows"] if r["kind"] == "mod" and r["id"] == "rhai-5"],
                         [(4, 1), (5, 2), (6, 3), (7, 4), (8, 5)])
        self.assertEqual([(r["level"], r["cheat"]) for r in board["rows"] if r["kind"] == "mod" and r["id"] == "real-strategy"],
                         [(4, 0), (5, 1), (6, 2), (7, 3), (8, 4)])
        for r in board["rows"]:
            if r["kind"] == "mod":
                self.assertTrue(r.get("cheat_note"), r)
            else:
                self.assertNotIn("cheat_note", r)
        self.assertEqual({r["name"] for r in board["rows"] if r["kind"] == "level"}, {"Firaxis"})
        # Every player by one standard (operator 2026-12-24: "Lv 8 (Deity)
        # CIVVIS HolyRoller" or "Lv 4 (Prince) RHAI v5.222 Beta" or "Lv 6
        # (Emperor) Firaxis" ... "like that for all players"): the level whose
        # AI bonuses it gets, its maker and its AI, and CIVVIS's version, the
        # day of the newest game behind its figures.
        self.assertEqual({key: (rows[key]["player"], rows[key]["version"]) for key in (
            ("agent", "holy", 0), ("agent", "siege", 1), ("agent", "tourist", 0), ("mod", "rhai-5", 1), ("person", "dev", 0),
            ("centaur", "dev-54-holy", 0))}, {
            ("agent", "holy", 0): ("Lv 4 (Prince) CIVVIS LeapOfFaith", {"elo": "20261201"}),
            ("agent", "siege", 1): ("Lv 5 (King) CIVVIS SiegeTheDay", {"elo": "20261201"}),
            ("agent", "tourist", 0): ("Lv 4 (Prince) CIVVIS CultureShock", {}),
            ("mod", "rhai-5", 1): ("Lv 4 (Prince) RHAI v5.222 Beta", {}),
            ("person", "dev", 0): ("Lv 4 (Prince) Human Dev", {}),
            ("centaur", "dev-54-holy", 0): ("Lv 4 (Prince) Centaur dev-54-leapoffaith", {"elo": "20261201"})})
        # A figure where the player's games in the category lead to Prince's, and nowhere else.
        holy = rows["agent", "holy", 0]
        self.assertEqual((holy["name"], holy["note"], holy["elo"]["continents6"]["games"], holy["elo"]["continents6"]["wins"]),
                         ("LeapOfFaith", "Religion", 180, 50))
        self.assertEqual([holy["elo"][key] for key in elo_page.SCOREBOARD[1:]], [None, None, None])
        self.assertEqual(rows["agent", "tourist", 0]["elo"], dict.fromkeys(elo_page.SCOREBOARD))
        self.assertEqual(rows["person", "dev", 0]["elo"], dict.fromkeys(elo_page.SCOREBOARD))
        self.assertEqual(rows["level", 4, 0]["elo"]["continents6"], {"elo": 1000.0, "margin": 0, "bound": "", "games": 60, "wins": 20,
                                                                      "baseline": True})
        self.assertEqual(rows["level", 4, 0]["elo"]["pangaea2_domination"]["elo"], 1000.0)
        self.assertIsNone(rows["level", 4, 0]["elo"]["continents6_no_diplo_religion"])
        self.assertEqual(sorted(rows["mod", "ai-plus", 4]["elo"]["continents6"]), ["bound", "elo", "games", "margin", "wins"])
        self.assertEqual(sorted(rows["mod", "rhai-5", 1]["elo"]["continents6"]), ["bound", "elo", "games", "margin", "wins"])
        # A strategy given AI bonuses is a row of its own, beside itself with none.
        self.assertGreater(rows["agent", "siege", 1]["elo"]["pangaea2_domination"]["elo"],
                           rows["agent", "siege", 0]["elo"]["pangaea2_domination"]["elo"])
        # A person rated has a row; and a centaur, a person an agent closed a
        # game out for, is named for the person, the Online turn they handed
        # over at and the agent (operator 2026-12-09: "dev-54-holyroller").
        self.assertEqual((rows["person", "ada", 0]["name"], rows["person", "ada", 0]["elo"]["continents6_no_diplo"]["wins"]), ("Ada", 9))
        centaur = rows["centaur", "dev-54-holy", 0]
        self.assertEqual((centaur["name"], centaur["note"], centaur["person"], centaur["turn"], centaur["closer"],
                          centaur["elo"]["continents6_no_diplo"]["games"]),
                         ("dev-54-leapoffaith", "Religion", "Dev", 54, "LeapOfFaith", 30))
        # No reading (no run ledger), no scoreboard.
        self.assertIsNone(elo_page.scoreboard(None, self.NAMES))

    def test_a_person_is_placed_in_every_anchored_column_from_their_official_games(self):
        """Operator 2026-12-13: "please add dev value for all the cols".
        When a person has official games in one category but none in another
        anchored category yet, their official games place them onto that
        category's scale (`cross: True`) without moving anyone else or
        changing that category's game counts; native games take precedence."""
        dev_on = json.dumps({
            "tag": "dev-standing", "at": "2026-12-08T01:00:00Z", "person": "dev", "agents": ["holy"],
            "agent_cheat_level": [0], "winner": "firaxis", "victory": "standing", "turn": 47,
            "difficulty": "DIFFICULTY_DEITY", "players": 5, "firaxis": 2,
            "firaxis_levels": ["DIFFICULTY_DEITY", "DIFFICULTY_PRINCE"], "map": "Pangaea.lua",
            "map_size": "MAPSIZE_TINY", "speed": "GAMESPEED_ONLINE", "victories_off": [],
            "standing": [
                {"who": "firaxis", "difficulty": "DIFFICULTY_DEITY"},
                {"who": "person"},
                {"who": "holy", "cheat": 0},
                {"who": "firaxis", "difficulty": "DIFFICULTY_PRINCE"},
            ],
        })
        base = (
            self.games("holy", 4, 40, 60, table="on")
            + self.games("holy", 4, 30, 60, table="off")
            + self.games("moonshot", 4, 20, 60, table="religion_off")
            + self.games("siege", 4, 15, 60, rivals=1, table="duel")
        )
        with_dev = sorted(elo_page.official_games(ROOT, dev_on) + base, key=lambda g: g["at"])
        fits = elo_page.verified(with_dev, self.NAMES)
        alone = elo_page.verified(sorted(base, key=lambda g: g["at"]), self.NAMES)
        board = elo_page.scoreboard(fits, self.NAMES)
        dev_row = next(r for r in board["rows"] if r["kind"] == "person" and r["id"] == "dev")
        # Dev has a rating in every anchored column; native in `continents6`, cross-placed in the other three.
        self.assertNotIn("cross", dev_row["elo"]["continents6"])
        for col in ("continents6_no_diplo", "continents6_no_diplo_religion", "pangaea2_domination"):
            self.assertIsNotNone(dev_row["elo"][col], col)
            self.assertTrue(dev_row["elo"][col].get("cross"), col)
            self.assertEqual((dev_row["elo"][col]["games"], dev_row["elo"][col]["wins"]), (1, 1), col)
            # Moves no one else and does not inflate that column's game count.
            self.assertEqual((fits[col]["games"], fits[col]["rated"]), (alone[col]["games"], alone[col]["rated"]), col)
            self.assertEqual(fits[col]["agents"], alone[col]["agents"], col)
            self.assertEqual(fits[col]["levels"], alone[col]["levels"], col)
        # Higher rival ratings in `continents6` than `continents6_no_diplo_religion` put Dev higher there.
        self.assertGreater(dev_row["elo"]["continents6"]["elo"], dev_row["elo"]["continents6_no_diplo_religion"]["elo"])
        # Native games in a column take precedence over cross-column placement.
        dev_duel = json.dumps({
            "tag": "dev-duel-loss", "at": "2026-12-09T01:00:00Z", "person": "dev", "agents": [],
            "winner": "firaxis", "difficulty": "DIFFICULTY_PRINCE", "players": 2, "firaxis": 1,
            "map": "Pangaea.lua", "map_size": "MAPSIZE_DUEL", "speed": "GAMESPEED_ONLINE",
            "victories_off": ["VICTORY_TECHNOLOGY", "VICTORY_CULTURE", "VICTORY_RELIGIOUS", "VICTORY_DIPLOMATIC"],
        })
        native_fits = elo_page.verified(sorted(elo_page.official_games(ROOT, dev_on + "\n" + dev_duel) + base, key=lambda g: g["at"]), self.NAMES)
        native_dev = next(p for p in native_fits["pangaea2_domination"]["people"] if p["name"] == "dev")
        self.assertFalse(native_dev.get("cross"))
        self.assertEqual((native_dev["games"], native_dev["wins"], native_dev["bound"]), (1, 0, "upper"))

    def test_a_centaur_is_named_for_the_person_the_online_turn_and_the_agent(self):
        """Operator 2026-12-09: "we shall use the term centaur to describe
        games started by a human and finished out by centaur. we should also
        denote the turn the switchover happened, adjusted to online speed. so
        dev-54-holyroller could be a game started by dev and played to turn
        54 and handed over then to holyroller"."""
        self.assertEqual(elo_page.centaur_name("dev", 54, "LeapOfFaith"), "dev-54-leapoffaith")
        self.assertEqual(elo_page.centaur_name("Dev", None, "jack"), "dev-?-jack")
        # Counted at Online speed by the cost ratio: Standard's 108 is Online's 54.
        self.assertEqual([elo_page.online_turn(turn, speed) for turn, speed in (
            (54, "GAMESPEED_ONLINE"), (54, None), (108, "GAMESPEED_STANDARD"), (162, "GAMESPEED_EPIC"),
            (324, "GAMESPEED_MARATHON"), (100, "GAMESPEED_QUICK"), (109, "GAMESPEED_STANDARD"), (1, "GAMESPEED_MARATHON"),
            (0, "GAMESPEED_STANDARD"), ("54", "gamespeed_online"))], [54, 54, 54, 54, 54, 75, 55, 1, 0, 54])
        for turn, speed in ((None, None), (True, None), (-1, None), ("soon", None), (54, "GAMESPEED_SOMETHING")):
            self.assertIsNone(elo_page.online_turn(turn, speed), (turn, speed))
        # The table is the engine's own (`GameSpeed::cost_percent`), which has
        # two longer speeds besides that Civilization VI does not play.
        setup = (ROOT / "crates/civvis-rules/src/setup.rs").read_text(encoding="utf-8")
        body = setup[setup.index("pub const fn cost_percent"):]
        body = body[:body.index("}")]
        engine = {f"GAMESPEED_{name.upper()}": int(n) for name, n in re.findall(r"Self::(\w+) => (\d+)", body)}
        self.assertEqual({speed: engine.get(speed) for speed in elo_page.SPEED_COST_PERCENT}, elo_page.SPEED_COST_PERCENT)
        self.assertEqual(set(engine) - set(elo_page.SPEED_COST_PERCENT),
                         {"GAMESPEED_ULTRAMARATHON", "GAMESPEED_SUPERULTRAMARATHON"})
        # A line's handover turn is counted at Online speed for its name; a
        # game at another speed stands in none of the four categories, which
        # are Online's (`research_page.rate_table`), so the board holds
        # Online games alone and their turns as played.
        duel = {"at": "2026-12-08T01:00:00Z", "person": "dev", "agents": [], "winner": "person", "closer": "siege",
                "difficulty": "DIFFICULTY_PRINCE", "players": 2, "firaxis": 1, "map": "Pangaea.lua",
                "map_size": "MAPSIZE_DUEL", "victories_off": ["VICTORY_TECHNOLOGY", "VICTORY_CULTURE",
                                                              "VICTORY_RELIGIOUS", "VICTORY_DIPLOMATIC"]}
        text = "\n".join(json.dumps({**duel, **more}) for more in (
            {"tag": "standard", "speed": "GAMESPEED_STANDARD", "taken_over": {"turn": 108}},
            {"tag": "online", "at": "2026-12-08T02:00:00Z", "speed": "GAMESPEED_ONLINE", "taken_over": {"turn": 54}},
            {"tag": "unsaid", "at": "2026-12-08T03:00:00Z", "speed": "GAMESPEED_ONLINE"}))
        self.assertEqual([g["winner"] for g in elo_page.official_games(ROOT, text)],
                         [("centaur", "dev", 54, "siege"), ("centaur", "dev", None, "siege")])
        # A centaur is placed as a person is: listing it moves no other figure.
        games = sorted(elo_page.official_games(ROOT, text) + self.games("siege", 4, 10, 30, rivals=1, table="duel"),
                       key=lambda g: g["at"])
        read = elo_page.verified(games, self.NAMES)["pangaea2_domination"]
        alone = elo_page.verified([g for g in games if "seats" not in g], self.NAMES)["pangaea2_domination"]
        for group in ("levels", "agents"):
            self.assertEqual(read[group], alone[group])
        board = elo_page.scoreboard(elo_page.verified(games, self.NAMES), self.NAMES)
        self.assertEqual(sorted((r["id"], r["name"], r["elo"]["pangaea2_domination"]["games"])
                                for r in board["rows"] if r["kind"] == "centaur"),
                         [("dev-54-siege", "dev-54-siegetheday", 1), ("dev-?-siege", "dev-?-siegetheday", 1)])

    def test_each_row_carries_its_self_play_figures_for_the_switch(self):
        """Operator 2026-12-10: "we should expand the first table with an
        firaxis play or civvis self-play. defaults to firaxis but same table
        with values for both that swap with the switch". Each column is read
        at its self-play fit: its own setup's, or for a kind of game no setup
        is fitted for, the nearest one (`CONTROL`); a level by its stand-in,
        Prince's the anchor; the players who play no self-play keep dashes."""
        def fit(holy: float, tables: int, players: int) -> dict:
            rows = [{"kind": "agent", "id": "holy", "name": "LeapOfFaith", "tilt": "Religion", "elo": holy, "margin": 30.0,
                     "games": 400, "wins": 250, "bound": "", "sd": 15.0},
                    {"kind": "rung", "name": "Prince", "levels": [4], "elo": 1000.0, "margin": 0}]
            return {"strategies": {"rows": rows, "tables": tables, "players": players, "turns": 250},
                    "simulator": [{"level": 8, "name": "Deity", "elo": 1900.0, "margin": 40.0},
                                  {"level": 4, "name": "Prince", "elo": 1000.0, "margin": 0}]}
        setups = {"continents6": fit(1920.0, 720, 6), "continents6_no_diplo": fit(1837.0, 720, 6),
                  "pangaea2_no_religion": fit(1160.0, 600, 2)}
        self.assertEqual([elo_page.self_fit(key, setups) for key in elo_page.SCOREBOARD],
                         ["continents6", "continents6_no_diplo", "continents6_no_diplo", "pangaea2_no_religion"])
        self.assertEqual(elo_page.self_fit("continents6_no_diplo_religion", {**setups, "continents6_no_diplo_religion": fit(1600.0, 480, 6)}),
                         "continents6_no_diplo_religion")
        self.assertIsNone(elo_page.self_fit("pangaea2_domination", {"continents6": setups["continents6"]}))
        self.assertIsNone(elo_page.self_fit("continents6", None))
        games = self.games("holy", 4, 10, 30, table="on")
        board = elo_page.scoreboard(elo_page.verified(games, self.NAMES), self.NAMES, setups)
        self.assertEqual([c["self"] for c in board["columns"]], [
            {"fit": "continents6", "tables": 720, "players": 6, "turns": 250},
            {"fit": "continents6_no_diplo", "tables": 720, "players": 6, "turns": 250},
            {"fit": "continents6_no_diplo", "tables": 720, "players": 6, "turns": 250},
            {"fit": "pangaea2_no_religion", "tables": 600, "players": 2, "turns": 250}])
        rows = {(r["kind"], r.get("id", r.get("level")), r["cheat"]): r for r in board["rows"]}
        holy = rows["agent", "holy", 0]
        self.assertEqual([holy["self"][key]["elo"] for key in elo_page.SCOREBOARD], [1920.0, 1837.0, 1837.0, 1160.0])
        self.assertEqual(holy["self"]["continents6"], {"elo": 1920.0, "margin": 30.0, "bound": "", "games": 400, "wins": 250})
        # The Firaxis play figure stays as the official games give it.
        self.assertEqual(holy["elo"]["continents6"]["games"], 30)
        # A level by its stand-in, Prince's the baseline; no rung row is read.
        self.assertEqual(rows["level", 4, 0]["self"]["continents6"], {"elo": 1000.0, "margin": 0, "bound": "", "games": None, "wins": None,
                                                                       "stand": "Prince", "baseline": True})
        self.assertEqual(rows["level", 8, 4]["self"]["continents6"]["stand"], "Deity")
        self.assertNotIn("baseline", rows["level", 8, 4]["self"]["continents6"])
        self.assertIsNone(rows["level", 5, 1]["self"]["continents6"])
        # The players who play no self-play keep their rows, with dashes there.
        for key in (("person", "dev", 0), ("mod", "rhai", 1), ("mod", "real-strategy", 0), ("agent", "siege", 0)):
            self.assertEqual(rows[key]["self"], dict.fromkeys(elo_page.SCOREBOARD), key)
        # No setup published: every column's self-play is empty, the board as before.
        bare = elo_page.scoreboard(elo_page.verified(games, self.NAMES), self.NAMES)
        self.assertEqual([c["self"] for c in bare["columns"]], [None] * 4)
        self.assertTrue(all(r["self"] == dict.fromkeys(elo_page.SCOREBOARD) for r in bare["rows"]))
        # No run ledger: no scoreboard, self-play or not.
        self.assertIsNone(elo_page.scoreboard(None, self.NAMES, setups))

    def test_the_record_carries_it_beside_the_reading_it_is_drawn_from(self):
        source = elo_page.record.__code__.co_names
        self.assertIn("scoreboard", source)
        for reader in ("mod_games", "table_games", "hotseat_games", "official_games"):
            self.assertIn(reader, source)


class Testable(unittest.TestCase):
    """Operator 2026-12-12: "remove the civvis ai strats we cannot properly
    test for. we should only have testable strategies in the elo rankings".
    A strategy is testable when a seat in Civilization VI is rated as it: a
    victory lane's twin, or the seat with no lane. The roster's others play
    in the simulator alone, and no Elo table lists one."""

    SEATED = {"moonshot", "tourist", "holy", "swing", "siege", "jack", "tally", "foundry", "forward"}
    SIMULATOR = {"stock": "ByTheBook", "oldguard": "OldGuard", "wheels": "TrainingWheels"}

    def test_the_testable_strategies_are_the_ones_a_civilization_vi_seat_is_rated_as(self):
        self.assertEqual(elo_page.TESTABLE, {*elo_page.TWINS.values(), elo_page.ADAPTIVE})
        self.assertEqual(set(elo_page.TESTABLE), self.SEATED)
        # Every lane a game can be dealt, and a game dealt none, is rated as one of them.
        for lane in ("science", "culture", "religious", "diplomatic", "domination", None, "", "score"):
            self.assertIn(elo_page.twin(lane), elo_page.TESTABLE, lane)
        # Each is a strategy of the roster, and the roster's others are the simulator's own.
        roster = ranks.roster(ROOT)
        self.assertLessEqual(set(elo_page.TESTABLE), set(roster))
        self.assertEqual({agent: roster[agent]["name"] for agent in roster if agent not in elo_page.TESTABLE}, self.SIMULATOR)

    def test_a_fit_s_ranking_keeps_the_testable_agents_and_every_rung(self):
        rows = [{"kind": "agent", "id": "holy", "elo": 1900.0}, {"kind": "agent", "id": "stock", "elo": 1000.0},
                {"kind": "rung", "name": "Prince", "levels": [4], "elo": 1000.0}, {"kind": "agent", "id": "jack", "elo": 990.0},
                {"kind": "agent", "id": "wheels", "elo": 600.0}]
        fit = {"tables": 480, "players": 6, "turns": 250, "runs": 2, "latest_run": "2026-12-11", "rows": rows}
        kept = elo_page.listed(fit)
        self.assertEqual([(r["kind"], r.get("id", r.get("name"))) for r in kept["rows"]],
                         [("agent", "holy"), ("rung", "Prince"), ("agent", "jack")])
        self.assertEqual({k: v for k, v in kept.items() if k != "rows"}, {k: v for k, v in fit.items() if k != "rows"})
        # The fit it was given is left as it was, and no fit is no ranking.
        self.assertEqual(len(fit["rows"]), 5)
        self.assertIsNone(elo_page.listed(None))

    def test_the_scoreboard_has_no_row_for_a_strategy_of_the_simulator_alone(self):
        names = {**Scoreboard.NAMES, "jack": {"name": "JackOfAllTrades", "tilt": "Balanced"},
                 "stock": {"name": "ByTheBook", "tilt": "Balanced · lighter"}, "forward": {"name": "ForwardSettle", "tilt": "Expansion"}}
        played = [{"kind": "agent", "id": agent, "name": names[agent]["name"], "tilt": names[agent]["tilt"], "elo": elo,
                   "margin": 30.0, "games": 400, "wins": 200, "bound": "", "sd": 15.0}
                  for agent, elo in (("holy", 1900.0), ("forward", 1400.0), ("stock", 1000.0))]
        setups = {"continents6": {"strategies": {"rows": played, "tables": 720, "players": 6, "turns": 250}, "simulator": []}}
        games = Verified.games("holy", 4, 10, 30, table="on")
        board = elo_page.scoreboard(elo_page.verified(games, names), names, setups)
        agents = {r["id"]: r for r in board["rows"] if r["kind"] == "agent"}
        # The testable ones, rated yet or not; the simulator's own nowhere,
        # whatever self-play says of them.
        self.assertEqual(set(agents), {"holy", "siege", "tourist", "jack", "forward"})
        self.assertEqual(agents["forward"]["self"]["continents6"]["elo"], 1400.0)
        self.assertEqual(agents["holy"]["self"]["continents6"]["elo"], 1900.0)
        self.assertEqual(agents["jack"]["elo"], dict.fromkeys(elo_page.SCOREBOARD))
        self.assertEqual(agents["jack"]["self"], dict.fromkeys(elo_page.SCOREBOARD))
        # Every other player keeps its row.
        self.assertEqual({r["kind"] for r in board["rows"]}, {"agent", "level", "mod", "person"})

    def test_the_record_lists_them_in_every_reading_and_names_the_rest(self):
        with contextlib.redirect_stderr(io.StringIO()):
            record = elo_page.record(ROOT)
        readings = [record, record["off"], *record["setups"].values()]
        self.assertGreater(len(readings), 2)
        for view in readings:
            ranked = [r["id"] for r in view["strategies"]["rows"] if r["kind"] == "agent"]
            self.assertTrue(ranked)
            self.assertEqual(set(ranked), self.SEATED)
            if view.get("boosted"):
                levels = {(r["id"], r["cheat"]) for r in view["boosted"]["rows"]}
                self.assertEqual(levels, {(key, step) for key in self.SEATED for step in range(1, 5)})
            # The graph's lines: the same agents.
            self.assertEqual({a["id"] for a in view["agents"]}, self.SEATED)
        self.assertEqual({a["id"] for a in record["agents"]}, self.SEATED)
        # The rungs, the scale's landmarks, stay, and the agents kept are as the fit ranks them.
        whole = ranks.strategies(ROOT)["rows"]
        self.assertEqual(record["strategies"]["rows"], [r for r in whole if r["kind"] == "rung" or r["id"] in self.SEATED])
        self.assertTrue(any(r["kind"] == "rung" for r in record["strategies"]["rows"]))
        rated = {r["id"] for r in whole if r["kind"] == "agent"} - self.SEATED
        self.assertLessEqual(rated, set(self.SIMULATOR))
        self.assertLessEqual(set(self.SIMULATOR), rated)
        self.assertEqual(sorted(record["unlisted"]), sorted(self.SIMULATOR.values()))
        # `strategy_elo` still rates all of them: only the site's rankings leave them out.
        published = json.loads((ROOT / elo_page.PUBLISHED).read_text(encoding="utf-8"))["ratings"]
        self.assertLessEqual(set(self.SIMULATOR), set(published))

    def test_the_pages_say_which_strategies_are_listed(self):
        # The one table says it in self-play, on every page that shows it;
        # ELO Rankings says it over everything as well.
        self.assertIn("Only the strategies Civilization VI can test are listed.", (BETA / "scoreboard" / "table.js").read_text(encoding="utf-8"))
        self.assertIn("Elo estimates playing strength. Compare ratings within a column: each column is one kind of game. The history chart tracks simulator and <cite>Civilization VI</cite> results separately.", PAGE)
        self.assertIn("Two scales, not to be compared: CIVVIS AI by self-play, and the Firaxis AI by 6P Continents games in Civilization VI.</p>", PAGE)
        self.assertNotIn("top 10", PAGE)



class Agents(unittest.TestCase):
    def test_the_top_ten_by_the_newest_fit_each_over_every_fit(self):
        points = strategy_elo_history.read(ROOT)["points"]
        agents = elo_page.agents(ROOT, elo_page.history(ROOT))
        self.assertLessEqual(len(agents), elo_page.TOP_AGENTS)
        newest = points[-1]["ratings"]
        elos = [newest[a["id"]][0] for a in agents]
        self.assertEqual(elos, sorted(elos, reverse=True))
        self.assertFalse(any(a["id"].startswith("civ6:") for a in agents))
        for agent in agents:
            self.assertNotEqual(agent["name"], agent["id"])
            self.assertEqual([p[0] for p in agent["series"]], [p["at"] for p in points if agent["id"] in p["ratings"]])
        # The simulator's dial at the levels rated: the stand-in's ladder.
        dial = elo_page.simulator(elo_page.history(ROOT))
        published = json.loads((ROOT / "data" / "strategy_elo.json").read_text(encoding="utf-8"))
        self.assertEqual([d["level"] for d in dial], [8, 7, 6, 5, 4])
        self.assertEqual(dial[0]["elo"], round(published["ladder"]["deity"], 1))

    def test_a_published_fit_the_history_does_not_end_at_yet_is_its_newest_point(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = pathlib.Path(scratch)
            (root / "data").mkdir()
            (root / "data" / "strategy_elo_history.json").write_text(json.dumps(
                {"points": [point("2026-11-20T00:00:00Z", jack=(1100, 30, ""))]}), encoding="utf-8")
            (root / "data" / "strategy_elo.json").write_text(json.dumps(
                {"tables": 10, "ratings": {"jack": {"elo": 1150.0, "sd": 10.0, "margin95": 20.0}}}), encoding="utf-8")
            points = elo_page.history(root)
        self.assertEqual([p["ratings"]["jack"][0] for p in points], [1100, 1150.0])
        # Whose games that newest fit pooled is not known, so it claims nothing.
        self.assertEqual(elo_page.afresh(points), [])

    def test_a_fit_that_shares_no_run_with_the_one_before_is_from_new_games_only(self):
        fits = lambda *pooled: [{"at": f"2026-12-{10 + n}T00:00:00Z", **({"runs": runs} if runs is not None else {})} for n, runs in enumerate(pooled)]
        for pooled, new in (((["a"], ["a", "b"], ["b", "c"]), []),
                            ((["a", "b"], ["c"], ["c", "d"]), [["2026-12-11T00:00:00Z", 2]]),
                            ((None, ["a"], None, ["b"]), []), ((["a"], []), []), ((["a"],), [])):
            self.assertEqual(elo_page.afresh(fits(*pooled)), new, pooled)
        view = elo_page.reading(ROOT, elo_page.history(ROOT), elo_page.PUBLISHED, None)
        self.assertEqual(view["afresh"], elo_page.afresh(elo_page.history(ROOT)))
        self.assertEqual(elo_page.for_page(view, PAGE)["afresh"], view["afresh"])


class Readings(unittest.TestCase):
    """Operator 2026-11-24: "add a second elo for games with diplo off. we
    should maintain this because diplo on or off makes a big difference"."""

    @staticmethod
    def tree(on: float, off: float | None) -> pathlib.Path:
        root = pathlib.Path(tempfile.mkdtemp())
        (root / "data").mkdir()
        fits = [(elo_page.PUBLISHED, elo_page.HISTORY, on)]
        if off is not None:
            fits.append((elo_page.NO_DIPLO_PUBLISHED, elo_page.NO_DIPLO_HISTORY, off))
        for published, kept, jack in fits:
            (root / published).write_text(json.dumps({"tables": 100, "players": 4, "ratings": {
                "jack": {"elo": jack, "sd": 10.0, "margin95": 20.0, "games": 100, "wins": 30}}}), encoding="utf-8")
            (root / kept).write_text(json.dumps({"points": [point("2026-11-20T00:00:00Z", jack=(jack, 20, ""))]}),
                                     encoding="utf-8")
        return root

    @staticmethod
    def games(diplo, table: str | None = "", rivals: int = 5) -> list[dict]:
        # Games a day for three days at Deity, our seat winning its share of
        # the table (one in six against five, one in two against one): level
        # with the twin. A game is the six-player game of its switch unless
        # `table` names another category.
        start = at("2026-11-21T00:00:00Z")
        table = elo_page.TABLES.get(diplo) if table == "" else table
        return [{"at": start + datetime.timedelta(days=d, hours=k), "level": 8, "won": k == 0, "twin": "jack",
                 "diplo": diplo, "table": table, "rivals": rivals} for d in range(3) for k in range(rivals + 1)]

    def record(self, root: pathlib.Path, games: list[dict]) -> dict:
        real = elo_page.benchmark_games
        elo_page.benchmark_games = lambda source: games
        try:
            return elo_page.record(root)
        finally:
            elo_page.benchmark_games = real

    def test_each_reading_rates_its_own_games_against_its_own_fit(self):
        # The same games, played both ways: each reading counts only its
        # own, and rates our seat at the twin's rating in that reading.
        games = sorted(self.games(True) + self.games(False) + self.games(None)[:2], key=lambda g: g["at"])
        record = self.record(self.tree(1000.0, 1300.0), games)
        on, off = record["firaxis"]["levels"][0]["now"], record["off"]["firaxis"]["levels"][0]["now"]
        self.assertEqual((on["games"], off["games"]), (18, 18))
        self.assertAlmostEqual(on["elo"], 1000.0, delta=0.5)
        self.assertAlmostEqual(off["elo"], 1300.0, delta=0.5)
        self.assertEqual(record["unswitched"], 2)
        self.assertEqual([r["elo"] for r in record["strategies"]["rows"]], [1000.0])
        self.assertEqual([r["elo"] for r in record["off"]["strategies"]["rows"]], [1300.0])
        self.assertEqual(record["off"]["agents"][0]["series"], [["2026-11-20T00:00:00Z", 1300.0, 20, ""]])
        # The diplo-off reading carries every field the stock one does.
        self.assertEqual(set(record["off"]), set(record) - {"off", "unswitched", "setups", "control", "verified", "scoreboard", "unlisted"})
        # Home's reading, from the games alone: no Prince game here, so no
        # figure, and whatever the self-play fits say, the same reading.
        self.assertEqual((record["verified"]["continents6"]["games"], record["verified"]["continents6"]["levels"]), (18, []))
        prince = [{**g, "level": 4} for g in games]
        self.assertEqual(self.record(self.tree(1000.0, 1300.0), prince)["verified"],
                         self.record(self.tree(1600.0, 900.0), prince)["verified"])
        self.assertEqual(self.record(self.tree(1000.0, 1300.0), prince)["verified"]["continents6"]["levels"][0]["elo"], 1000.0)

    def test_a_game_rates_the_levels_in_its_own_category_and_no_other(self):
        # Operator 2026-12-05: "games from this tourney should update the
        # respective cateorgy for our elo scoring and win rates". T11 plays
        # four kinds of game. Read by the Diplomatic switch alone, its duels
        # and its Religious-off games all stood in the 6P Continents Diplo
        # off reading; each kind is a reading of its own.
        self.assertEqual(elo_page.CONTROL, {
            "continents6_no_diplo_religion": ("religion_off", "continents6_no_diplo"),
            "pangaea2_domination": ("duel", "pangaea2_no_religion"),
        })
        root = self.tree(1000.0, 1300.0)
        for name, jack in (("continents6", 1100.0), ("continents6_no_diplo", 1400.0), ("pangaea2_no_religion", 1250.0)):
            (root / f"data/strategy_elo_{name}.json").write_text(json.dumps({"tables": 60, "setup": name, "ratings": {
                "jack": {"elo": jack, "sd": 10.0, "margin95": 20.0, "games": 60, "wins": 10}}}), encoding="utf-8")
            (root / f"data/strategy_elo_{name}_history.json").write_text(
                json.dumps({"points": [point("2026-11-20T00:00:00Z", jack=(jack, 20, ""))]}), encoding="utf-8")
        third = [dict(game, won=False) for game in self.games(False, "religion_off")]  # never won: a bound
        games = sorted(self.games(True) + self.games(False) + third + self.games(False, "duel", rivals=1)
                       + self.games(False, None, rivals=2), key=lambda g: g["at"])
        record = self.record(root, games)
        on, off = record["setups"]["continents6"]["firaxis"], record["setups"]["continents6_no_diplo"]["firaxis"]
        # The two six-player readings hold their own 18 games each, as
        # before the other kinds were played.
        self.assertEqual((on["games"], off["games"], on["rivals"], off["rivals"]), (18, 18, 5, 5))
        self.assertAlmostEqual(on["levels"][0]["now"]["elo"], 1100.0, delta=0.5)
        self.assertAlmostEqual(off["levels"][0]["now"]["elo"], 1400.0, delta=0.5)
        self.assertEqual((record["firaxis"]["games"], record["off"]["firaxis"]["games"]), (18, 18))
        self.assertEqual(list(record["control"]), ["continents6_no_diplo_religion", "pangaea2_domination"])
        # Diplomatic and Religious off: its own games, our seat read at the
        # six-player Diplomatic-off fit, the nearest one published.
        religion = record["control"]["continents6_no_diplo_religion"]
        self.assertEqual((religion["fit"], religion["firaxis"]["games"], religion["firaxis"]["rivals"]), ("continents6_no_diplo", 18, 5))
        now = religion["firaxis"]["levels"][0]["now"]
        self.assertEqual((now["wins"], now["bound"]), (0, "lower"))
        self.assertGreater(now["elo"], 1400.0)
        # The duels: one AI a game, our seat read at the two-player
        # Religion-off fit; winning one game in two is level with it.
        duel = record["control"]["pangaea2_domination"]
        self.assertEqual((duel["fit"], duel["firaxis"]["games"], duel["firaxis"]["rivals"]), ("pangaea2_no_religion", 6, 1))
        self.assertAlmostEqual(duel["firaxis"]["levels"][0]["now"]["elo"], 1250.0, delta=0.5)
        (jack,) = duel["firaxis"]["agents"]
        self.assertEqual((jack["id"], jack["levels"]), ("jack", [[8, 6, 3]]))
        # The three-player games are in no reading, and every game said its switch.
        self.assertEqual(record["unswitched"], 0)
        # A kind nobody has played, or whose nearest fit is not published, has no reading.
        self.assertEqual(self.record(self.tree(1000.0, 1300.0), games)["control"], {})
        self.assertEqual(self.record(root, self.games(True))["control"], {})

    def test_a_kind_with_its_own_fit_published_is_read_at_that_fit(self):
        # Operator 2026-12-06: "a third noncheating new table with 6P
        # continents no diplo no religion". Once the setup with both
        # victories off has a fit of its own, its games are read there,
        # against it, and no longer against the Diplomatic-off fit under
        # `control`; the duels, with no setup of their own, stay there.
        self.assertIn("continents6_no_diplo_religion", elo_page.SETUPS)
        self.assertIsNone(elo_page.SETUPS["continents6_no_diplo_religion"])
        root = self.tree(1000.0, 1300.0)
        for name, jack in (("continents6_no_diplo", 1400.0), ("continents6_no_diplo_religion", 1700.0),
                           ("pangaea2_no_religion", 1250.0)):
            (root / f"data/strategy_elo_{name}.json").write_text(json.dumps({"tables": 60, "players": 6, "setup": name, "ratings": {
                "jack": {"elo": jack, "sd": 10.0, "margin95": 20.0, "games": 60, "wins": 10}}}), encoding="utf-8")
            (root / f"data/strategy_elo_{name}_history.json").write_text(
                json.dumps({"points": [point("2026-11-20T00:00:00Z", jack=(jack, 20, ""))]}), encoding="utf-8")
        games = sorted(self.games(False) + self.games(False, "religion_off") + self.games(False, "duel", rivals=1),
                       key=lambda g: g["at"])
        record = self.record(root, games)
        both = record["setups"]["continents6_no_diplo_religion"]
        self.assertEqual([r["elo"] for r in both["strategies"]["rows"]], [1700.0])
        # Its own 18 games, our seat at its own fit's twin: one win in six,
        # level with it.
        self.assertEqual((both["firaxis"]["games"], both["firaxis"]["rivals"]), (18, 5))
        self.assertAlmostEqual(both["firaxis"]["levels"][0]["now"]["elo"], 1700.0, delta=0.5)
        self.assertEqual(both["people"], [])
        self.assertEqual(list(record["control"]), ["pangaea2_domination"])
        # The Diplomatic-off reading still holds only its own.
        self.assertEqual(record["setups"]["continents6_no_diplo"]["firaxis"]["games"], 18)

    def test_a_strategy_with_bonuses_is_a_row_at_each_level_self_play_rated_it(self):
        # Operator 2026-12-30: "we should test and rank our top CIVVIS
        # strategies at higher cheat levels too".
        root = self.tree(1000.0, 1300.0)
        rating = lambda elo, wins: {"elo": elo, "sd": 20.0, "margin95": 39.0, "games": 120, "wins": wins, "bound": ""}  # noqa: E731
        boosted = {"tables": 480, "runs": [{"run": "2026-12-28-aaaaaaa", "tables": 240}, {"run": "2026-12-30-bbbbbbb", "tables": 240}],
                   "ratings": {"jack": {"1": rating(1500.0, 20), "4": rating(2100.0, 60)},
                               # No row of the table, with bonuses or without.
                               "stock": {"4": rating(2200.0, 70)}}}
        (root / "data/strategy_elo_continents6.json").write_text(json.dumps({
            "tables": 60, "players": 6, "setup": "continents6", "runs": [{"run": "2026-12-29-ccccccc", "tables": 60}], "boosted": boosted,
            "ratings": {"jack": {"elo": 1400.0, "sd": 10.0, "margin95": 20.0, "games": 60, "wins": 10}}}), encoding="utf-8")
        (root / "data/strategy_elo_continents6_history.json").write_text(
            json.dumps({"points": [point("2026-12-29T00:00:00Z", jack=(1400.0, 20, ""))]}), encoding="utf-8")
        board = self.record(root, self.games(True))["scoreboard"]
        rows = {row["player"]: row for row in board["rows"] if row["kind"] == "agent" and row["id"] == "jack"}
        self.assertEqual(set(rows), {f"{level} CIVVIS jack" for level in ("Lv 4 (Prince)", "Lv 5 (King)", "Lv 8 (Deity)")})
        deity = rows["Lv 8 (Deity) CIVVIS jack"]
        self.assertEqual((deity["cheat"], deity["version"]), (4, {"self": "20261230"}))
        self.assertEqual(deity["self"]["continents6"], {"elo": 2100.0, "margin": 39.0, "bound": "", "games": 120, "wins": 60})
        # The other play and the other columns have none, and the strategy
        # without bonuses keeps its own figure and its own day.
        self.assertEqual([deity["elo"][key] for key in elo_page.SCOREBOARD], [None] * 4)
        self.assertEqual([key for key, figure in deity["self"].items() if figure], ["continents6"])
        self.assertEqual((rows["Lv 4 (Prince) CIVVIS jack"]["self"]["continents6"]["elo"],
                          rows["Lv 4 (Prince) CIVVIS jack"]["version"]["self"]), (1400.0, "20261229"))
        self.assertFalse([row for row in board["rows"] if row.get("id") == "stock"])
        self.assertEqual([(column["self"] or {}).get("boosted") for column in board["columns"]], [480, None, None, None])

    def test_each_published_setup_is_a_reading_of_its_own(self):
        # Operator 2026-11-27: "6p Continents Online (Diplo off, Diplo on,
        # science, culture, religion, diplomacy, domination, score) , 2P
        # Pangaea (religion off, religion on). we can elo for each". Each
        # published setup fit is a reading of its own fit; the 6P Continents
        # Diplo on and off ones carry the benchmark's Firaxis levels played
        # their way, rated against their own twin, and the others none.
        root = self.tree(1000.0, 1300.0)
        for name, jack in (("continents6", 1100.0), ("continents6_no_diplo", 1400.0), ("continents6_science", 900.0)):
            (root / f"data/strategy_elo_{name}.json").write_text(json.dumps({"tables": 60, "players": 6, "setup": name, "ratings": {
                "jack": {"elo": jack, "sd": 10.0, "margin95": 20.0, "games": 60, "wins": 10}}}), encoding="utf-8")
            (root / f"data/strategy_elo_{name}_history.json").write_text(
                json.dumps({"points": [point("2026-11-20T00:00:00Z", jack=(jack, 20, ""))]}), encoding="utf-8")
        record = self.record(root, sorted(self.games(True) + self.games(False), key=lambda g: g["at"]))
        self.assertEqual(sorted(record["setups"]), ["continents6", "continents6_no_diplo", "continents6_science"])
        on, off, science = (record["setups"][name] for name in ("continents6", "continents6_no_diplo", "continents6_science"))
        self.assertEqual([r["elo"] for r in on["strategies"]["rows"]], [1100.0])
        self.assertAlmostEqual(on["firaxis"]["levels"][0]["now"]["elo"], 1100.0, delta=0.5)
        self.assertAlmostEqual(off["firaxis"]["levels"][0]["now"]["elo"], 1400.0, delta=0.5)
        # And the agent whose lane played those games, rated in Civilization
        # VI against the levels of its own reading: one win in six, level
        # with them.
        for reading, level in ((on, 1100.0), (off, 1400.0)):
            (jack,) = reading["firaxis"]["agents"]
            self.assertEqual((jack["id"], jack["levels"]), ("jack", [[8, 18, 3]]))
            self.assertAlmostEqual(jack["now"]["elo"], level, delta=0.5)
        self.assertEqual([r["elo"] for r in science["strategies"]["rows"]], [900.0])
        self.assertIsNone(science["firaxis"])
        self.assertEqual(science["people"], [])
        # A revision with none of them published has an empty set.
        self.assertEqual(self.record(self.tree(1000.0, None), [])["setups"], {})

    def test_a_revision_from_before_the_diplo_off_fit_has_no_second_reading(self):
        record = self.record(self.tree(1000.0, None), self.games(False))
        self.assertIsNone(record["off"])
        # Its diplo-off games are not read as diplo-on ones.
        self.assertIsNone(record["firaxis"])

    def test_the_repository_publishes_both_readings(self):
        # The diplo-off fit is kept up as the stock one is: it must not go
        # missing from a revision once it has been published.
        self.assertTrue((ROOT / elo_page.NO_DIPLO_PUBLISHED).is_file())
        off = json.loads((ROOT / elo_page.NO_DIPLO_PUBLISHED).read_text(encoding="utf-8"))
        self.assertIs(off["diplomatic"], False)
        points = elo_page.history(ROOT, elo_page.NO_DIPLO_PUBLISHED, elo_page.NO_DIPLO_HISTORY)
        self.assertTrue(points)
        self.assertTrue(elo_page.agents(ROOT, points))
        self.assertEqual(elo_page.simulator(points)[0]["level"], 8)


class People(unittest.TestCase):
    """Operator 2026-11-27: "start posting elo on the website. use the name
    dev for me". A person who plays the agents in Civilization VI is rated
    on their scale, from the people's record on the ledger branch."""

    @staticmethod
    def line(tag: str, when: str, winner: str, agents=("holy",), person="dev", **more) -> str:
        return json.dumps({"tag": tag, "at": when, "person": person, "agents": list(agents),
                           "winner": winner, "diplomatic": True, **more})

    def test_one_game_won_rates_a_person_a_little_above_the_agent_and_lost_a_little_below(self):
        # The imaginary pair makes it two wins in three against the agent
        # (or one): 400 log10(2) either side, a bound until they have both
        # won and lost.
        won = elo_page.fit_person([([1446.0], 21.0, True)])
        lost = elo_page.fit_person([([1446.0], 21.0, False)])
        self.assertAlmostEqual(won["elo"], 1446 + 400 * math.log10(2), delta=0.1)
        self.assertAlmostEqual(lost["elo"], 1446 - 400 * math.log10(2), delta=0.1)
        self.assertEqual((won["bound"], won["games"], won["wins"]), ("lower", 1, 1))
        self.assertEqual((lost["bound"], lost["games"], lost["wins"]), ("upper", 1, 0))
        # One game pins little down, and the agent's own margin is in it.
        self.assertGreater(won["margin"], 400)
        self.assertGreater(won["margin"], elo_page.fit_person([([1446.0], 0.0, True)])["margin"])
        self.assertIsNone(elo_page.fit_person([]))

    def test_the_rating_is_the_tables_reading_of_the_win_rate(self):
        # Many duels: the pair no longer moves it, and the person sits
        # 400 log10(p / (1 - p)) from the agent.
        for p in (0.1, 0.5, 0.8):
            n = 20000
            fitted = elo_page.fit_person([([1200.0], 0.0, i < round(p * n)) for i in range(n)])
            self.assertAlmostEqual(fitted["elo"], 1200 + 400 * math.log10(p / (1 - p)), delta=1.0, msg=p)
            self.assertEqual(fitted["bound"], "")
        # A table of four: winning one in four is level with three equal agents.
        level = elo_page.fit_person([([1200.0] * 3, 0.0, i % 4 == 0) for i in range(4000)])
        self.assertAlmostEqual(level["elo"], 1200.0, delta=1.0)
        # More games narrow the margin.
        few = elo_page.fit_person([([1200.0], 0.0, i % 2 == 0) for i in range(4)])
        many = elo_page.fit_person([([1200.0], 0.0, i % 2 == 0) for i in range(40)])
        self.assertLess(many["margin"], few["margin"])

    def test_the_record_is_read_a_game_a_line_and_a_line_that_is_not_a_game_is_left_out(self):
        text = "\n".join([
            self.line("b", "2026-11-28T01:00:00Z", "holy"),
            self.line("a", "2026-11-27T06:30:00Z", "person", diplomatic=False),
            "not json",
            json.dumps({"tag": "no-winner", "at": "2026-11-27T06:30:00Z", "person": "dev", "agents": ["holy"]}),
            json.dumps({"tag": "nobody", "at": "2026-11-27T06:30:00Z", "agents": ["holy"], "winner": "holy"}),
            self.line("no-agents", "2026-11-27T06:30:00Z", "person", agents=()),
            self.line("unswitched", "2026-11-29T00:00:00Z", "person", diplomatic=None),
        ])
        games = elo_page.people_games(ROOT, text)
        self.assertEqual([(g["tag"], g["person"], g["agents"], g["won"], g["diplo"]) for g in games], [
            ("a", "dev", ["holy"], True, False),
            ("b", "dev", ["holy"], False, True),
            ("unswitched", "dev", ["holy"], True, None),
        ])
        self.assertEqual(games[0]["at"], at("2026-11-27T06:30:00Z"))
        # A clone with no ledger has no record, which is not an empty one.
        self.assertIsNone(elo_page.people_games(pathlib.Path(tempfile.mkdtemp())))

    def test_each_game_is_rated_against_the_agents_fit_when_it_began(self):
        points = [point("2026-11-20T00:00:00Z", holy=(1400.0, 20, ""), jack=(1100.0, 20, "")),
                  point("2026-11-28T00:00:00Z", holy=(1500.0, 20, ""), jack=(1100.0, 20, ""))]
        text = "\n".join([
            self.line("a", "2026-11-27T06:30:00Z", "person"),
            self.line("b", "2026-11-28T06:30:00Z", "holy"),
            self.line("c", "2026-11-28T07:30:00Z", "person", agents=("nobody-rated",)),
            self.line("d", "2026-11-28T08:30:00Z", "person", person="ada", agents=("jack",)),
        ])
        rated = elo_page.people(elo_page.people_games(ROOT, text), points)
        self.assertEqual([p["name"] for p in rated], ["dev", "ada"], "strongest first")
        dev = rated[0]
        self.assertEqual(dev, {**elo_page.fit_person([([1400.0], 20.0, True), ([1500.0], 20.0, False)]),
                               "name": "dev", "met": ["holy"], "last": "2026-11-28T06:30:00Z"})
        self.assertEqual((dev["games"], dev["wins"], dev["bound"]), (2, 1, ""))
        self.assertEqual((rated[1]["games"], rated[1]["met"]), (1, ["jack"]))
        self.assertEqual(elo_page.people([], points), [])

    def test_a_game_stands_in_the_reading_its_diplomatic_switch_puts_it_in(self):
        text = "\n".join([
            self.line("a", "2026-11-27T06:30:00Z", "person", agents=("jack",)),
            self.line("b", "2026-11-27T07:30:00Z", "jack", agents=("jack",), diplomatic=False),
            self.line("c", "2026-11-27T08:30:00Z", "person", agents=("jack",), diplomatic=None),
        ])
        root = Readings.tree(1000.0, 1300.0)
        real = elo_page.people_games, elo_page.benchmark_games
        elo_page.people_games = lambda source: real[0](source, text)
        elo_page.benchmark_games = lambda source: []
        try:
            record = elo_page.record(root)
        finally:
            elo_page.people_games, elo_page.benchmark_games = real
        on, off = record["people"], record["off"]["people"]
        self.assertEqual([(p["name"], p["games"], p["wins"], p["bound"]) for p in on], [("dev", 1, 1, "lower")])
        self.assertEqual([(p["name"], p["games"], p["wins"], p["bound"]) for p in off], [("dev", 1, 0, "upper")])
        self.assertAlmostEqual(on[0]["elo"], 1000 + 400 * math.log10(2), delta=0.1)
        self.assertAlmostEqual(off[0]["elo"], 1300 - 400 * math.log10(2), delta=0.1)

    def test_a_person_stands_in_the_table_among_the_agents(self):
        # The one table (`beta/scoreboard/`): a person is a row of it, tinted
        # the page's own blue ("dev blue"), and said to be one.
        self.assertIn(".fair-elo-table tr.is-person, .fair-elo-table tr.is-centaur { --fair-ink: color-mix(in srgb, var(--accent) 16%, transparent); }", PAGE)
        self.assertIn('const KINDS = { agent: "CIVVIS AI strategy", level: "Civilization VI’s own AI", mod: "AI mod", person: "Person",', PAGE)


    def test_the_record_is_the_one_the_recorder_writes(self):
        sys.path.insert(0, str(ROOT / "tools"))
        import people_elo

        self.assertEqual(elo_page.PEOPLE_REF, f"refs/remotes/origin/{people_elo.LEDGER_BRANCH}:{people_elo.PEOPLE_PATH}")
        self.assertEqual(elo_page.PERSON, people_elo.PERSON)
        self.assertEqual(elo_page.PEOPLE_REF.split(":")[0], ranks.RESULTS_REF.split(":")[0],
                         "read off the ledger the site build already fetches")


class Page(unittest.TestCase):
    def test_the_page_carries_one_empty_slot_and_publishing_fills_it(self):
        self.assertEqual(PAGE.count('<script type="application/json" id="elo-data">null</script>'), 1)
        with contextlib.redirect_stderr(io.StringIO()):
            data = elo_page.record(ROOT)
        filled = elo_page.fill(PAGE, data)
        self.assertEqual(json.loads(elo_page.SLOT.search(filled)[2]), data)
        self.assertEqual(elo_page.SLOT.sub("", filled), elo_page.SLOT.sub("", PAGE))
        # A sentence cannot close the slot.
        sneaky = elo_page.fill(PAGE, {"agents": [{"name": "</script><b>"}]})
        self.assertEqual(sneaky.count("</script>"), PAGE.count("</script>"))
        # As it is committed the page names the one table's parts, and filling
        # it puts them in, so nothing published is without them.
        committed = (BETA / "elo.html").read_text(encoding="utf-8")
        self.assertNotEqual(committed, PAGE)
        self.assertEqual(elo_page.fill(committed, data), filled)
        for line in (
            'elo_page="$source_tree/beta/elo.html"',
            'elo_at="$(address "$elo_page" elo)"',
            'cp "$elo_page" "$out/$elo_at/index.html"',
            'fill elo_page.py "$out/$elo_at/index.html"',
            'pages+=("$elo_at")',
        ):
            self.assertIn(line, PUBLISH)
        self.assertIn('<link rel="canonical" href="https://civvis.ai/charts/elo-rankings/">', PAGE)
        self.assertIn("""    "charts/elo-rankings": b'id="elo-data"',\n""", (BETA / "verify.py").read_text(encoding="utf-8"))

    def test_a_revision_with_no_ratings_publishes_the_page_without_figures(self):
        with tempfile.TemporaryDirectory() as empty:
            self.assertIsNone(elo_page.record(pathlib.Path(empty)))
            page = pathlib.Path(empty) / "index.html"
            page.write_text(PAGE, encoding="utf-8")
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(elo_page.main(["elo_page.py", empty, str(page)]), 0)
            self.assertIsNone(json.loads(elo_page.SLOT.search(page.read_text(encoding="utf-8"))[2]))

    def test_the_leaderboard_stands_at_the_top_then_the_graph(self):
        # Operator 2026-11-23: "at the top of this page is the player
        # straetgies, pulled from win analytics"; since 2026-12-23 that is
        # Home's table ("we should use the format of the elo table on home
        # rather than the elo table under elo rankings").
        record = PAGE[PAGE.index('<div class="elo-record" id="elo-record" hidden>'):]
        sections = re.findall(r'<section [^>]*id="([a-z-]+)"', record)
        # The two readings of each Firaxis level stood beside the strategies
        # until 2026-11-26, and are on Unreviewed Gen AI Charts since (operator:
        # "please move all the ai generated charts that i havent approved of
        # or we have discussed to here"); `random_page_test.py` holds them.
        self.assertEqual(sections, ["elo-leaderboard", "elo-over-time"])
        self.assertNotIn('id="elo-levels"', PAGE)
        self.assertIn('<h2 class="rank-title" id="elo-over-time-title">Elo over time</h2>', PAGE)
        self.assertIn('<p class="elo-key-hint" id="elo-key-hint">', PAGE)
        self.assertIn("CIVVIS strategies (simulator self-play)", PAGE)
        self.assertIn("Firaxis AI levels (Civ VI benchmarks)", PAGE)


    def test_every_figure_is_shown_with_the_diplomatic_victory_on_and_off(self):
        # The graph: one reading at a time, switched over the key.
        graph = PAGE[PAGE.index('id="elo-over-time"'):PAGE.index('id="elo-legend"')]
        self.assertEqual(re.findall(r'data-diplo="(\w+)" aria-pressed="(\w+)">([^<]+)<', graph),
                         [("on", "true", "Diplo on"), ("off", "false", "Diplo off")])
        self.assertIn("const VIEWS = { on: data, off: data.off || null };", PAGE)

    def test_a_fit_without_a_ladder_gives_the_stand_ins_it_rated(self):
        # A setup's fit (`strategy_elo --setup`) keeps no ladder and seats
        # only the stand-in at Prince, the scale's anchor: it is read there,
        # so ELO Rankings shows Prince in that fit's column too.
        points = [{"at": "2026-11-27T10:00:00Z", "ladder": {}, "ratings": {"civ6:prince": [1000.0, 0, ""], "jack": [1400.0, 90, ""]}}]
        self.assertEqual(elo_page.simulator(points), [{"level": 4, "name": "Prince", "elo": 1000.0, "margin": 0}])
        # Where a ladder is kept, it is the ladder's figure, with the rung's margin.
        points[0]["ladder"] = {"prince": 1000.0, "deity": 1955.0}
        points[0]["ratings"]["civ6:deity"] = [1950.0, 46, ""]
        self.assertEqual(elo_page.simulator(points), [{"level": 8, "name": "Deity", "elo": 1955.0, "margin": 46},
                                                      {"level": 4, "name": "Prince", "elo": 1000.0, "margin": 0}])

    def test_every_agents_colour_follows_the_agent(self):
        # Colour follows the entity, never its place: every agent of the
        # roster has its own, and the palette's eight are each used once
        # solid before any is repeated dotted.
        roster = re.findall(r'id: "([a-z]+)",\s*handle:', (ROOT / "src" / "strategies.rs").read_text(encoding="utf-8"))
        table = PAGE[PAGE.index("const COLOURS = {"):PAGE.index("};", PAGE.index("const COLOURS = {"))]
        colours = {k: (c, d) for k, c, d in re.findall(r'(\w+): \["(#[0-9a-f]{6})", "([^"]*)"\]', table)}
        self.assertEqual(sorted(colours), sorted(roster))
        solid = [c for c, d in colours.values() if not d]
        self.assertEqual(len(solid), len(set(solid)))
        self.assertEqual(len(solid), 8)
        self.assertEqual(len(set(colours.values())), len(colours))

    def test_for_page_keeps_only_the_fields_each_page_reads(self):
        full = {
            "agents": [{"id": "holy"}],
            "firaxis": {"days": 7, "games": 20, "levels": [{"level": 8, "name": "Deity", "now": {"elo": 1600}, "points": [{"day": "2026-12-10"}]}]},
            "simulator": [{"level": 8, "name": "Deity", "elo": 1500}],
            "off": {"agents": [], "firaxis": {"days": 7, "levels": [{"level": 8, "name": "Deity", "now": {"elo": 1700}, "points": [1]}]}, "simulator": []},
            "setups": {"continents6": {}},
            "control": {"pangaea2_domination": {}},
            "verified": {"continents6": {}},
            "scoreboard": {"rows": [{"name": "LeapOfFaith"}]},
            "unlisted": ["OldGuard"],
            "strategies": {"rows": []}, "people": [], "fits": 3, "afresh": [],
        }
        full["firaxis"]["twins"] = ["holy"]
        full["setups"] = {"continents6": {"agents": [], "strategies": {}}, "pangaea2": {"agents": []}}
        home = (BETA / "landing.html").read_text(encoding="utf-8")
        tours = (BETA / "tournaments.html").read_text(encoding="utf-8")
        self.assertEqual(elo_page.for_page(full, home), {"scoreboard": full["scoreboard"]})
        self.assertEqual(elo_page.for_page(full, tours), {"scoreboard": full["scoreboard"]})
        # ELO Rankings has the table and the graph, and the graph draws four
        # fits: nothing else of the record is sent to it.
        for page in (PAGE, (BETA / "elo.html").read_text(encoding="utf-8")):
            sent = elo_page.for_page(full, page)
            self.assertEqual(set(sent), {"scoreboard", "agents", "firaxis", "fits", "afresh", "off", "setups"})
            self.assertEqual(sent["scoreboard"], full["scoreboard"])
            self.assertEqual(sent["setups"], {"continents6": {"agents": []}})
            self.assertEqual(set(sent["off"]), {"agents", "firaxis"})
            self.assertEqual(sent["firaxis"], {key: value for key, value in full["firaxis"].items() if key != "twins"})
        self.assertIs(elo_page.for_page(full, "<html></html>"), full)

    def test_the_graph_is_drawn_after_the_record_is_shown(self):
        # A hidden card has no width: the record is shown before the graph
        # is measured.
        script = PAGE[PAGE.index('id="elo-data">null</script>'):]
        self.assertLess(script.index('document.getElementById("elo-record").hidden = false;'), script.index("const draw = () => {"))
        self.assertNotIn("innerHTML", PAGE)
        self.assertNotIn("Date.now()", PAGE)
        self.assertEqual(re.findall(r'(?:href|src)="(/[^"]*)"', PAGE), [])



class TheLevelsAreToldApart(unittest.TestCase):
    """2026-12-22: the five Firaxis levels were one grey in one dash, told
    apart by the labels at their ends alone; the table ran off the card with
    nothing to say so; and nothing said why a player's figure here is not
    the one on Home."""

    @staticmethod
    def luminance(ink: str) -> float:
        parts = [int(ink[i : i + 2], 16) / 255 for i in (1, 3, 5)]
        r, g, b = [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in parts]
        return 0.2126 * r + 0.7152 * g + 0.0722 * b

    def test_a_higher_level_is_a_lighter_line_in_longer_dashes(self):
        inks = json.loads(re.search(r"const LEVEL_INKS = (\{[^}]*\});", PAGE).group(1).replace("8:", '"8":')
                          .replace("7:", '"7":').replace("6:", '"6":').replace("5:", '"5":').replace("4:", '"4":'))
        dashes = json.loads(re.search(r"const LEVEL_DASHES = (\{[^}]*\});", PAGE).group(1).replace("8:", '"8":')
                            .replace("7:", '"7":').replace("6:", '"6":').replace("5:", '"5":').replace("4:", '"4":'))
        self.assertEqual(sorted(inks), [str(level) for level in elo_page.LEVELS])
        self.assertEqual(sorted(dashes), sorted(inks))
        light = [self.luminance(inks[str(level)]) for level in sorted(elo_page.LEVELS, reverse=True)]
        self.assertEqual(light, sorted(light, reverse=True))
        self.assertEqual(len(set(light)), len(light))
        # The darkest still stands 3:1 on the card it is drawn on.
        card = re.search(r"--panel: (#[0-9a-f]{6});", PAGE).group(1)
        self.assertGreaterEqual((min(light) + 0.05) / (self.luminance(card) + 0.05), 3.0)
        drawn = [int(dashes[str(level)].split()[0]) for level in sorted(elo_page.LEVELS, reverse=True)]
        self.assertEqual(drawn, sorted(set(drawn), reverse=True))
        self.assertIn("colour: LEVEL_INKS[l.level] || LEVEL_INK, dash: LEVEL_DASHES[l.level] || LEVEL_DASH,", PAGE)
        # A level's key is dashed whatever its dash, an agent's dotted.
        self.assertEqual(PAGE.count('"rank-swatch" + (!line.agent ? " is-dashed" : line.dash ? " is-dotted" : "")'), 2)

    def test_the_graph_says_its_scale_is_not_the_table_s(self):
        # The table holds Lv 4 Prince at 1000 and the graph places each level
        # by our agents' self-play ratings, so one player has two figures.
        self.assertEqual(PAGE.count(". The table above has its own."), 1)
        self.assertEqual(PAGE.count("Two scales, not to be compared: "), 2)

    def test_elo_history_legend_and_table_include_playbooks_and_level_bonuses(self):
        for key in ("holy", "tourist", "moonshot", "swing", "siege", "jack", "forward", "foundry", "tally", "stock", "oldguard", "wheels"):
            self.assertIn(f"{key}: ", PAGE)
        for former in ("formerly HolyRoller", "formerly TouristTrap", "formerly ProdMaxxer",
                       "formerly MoonshotMaven"):
            self.assertIn(former, PAGE)
        self.assertIn("const lineNote = (line) =>", PAGE)
        self.assertIn('li.title = line.name + (note ? " \\u2014 " + note : "") + " Hover to preview, click to pin.";', PAGE)
        self.assertIn('if (note) th.title = line.name + " \\u2014 " + note;', PAGE)
        self.assertIn('title="Expand every plotted rating snapshot and date as a full table">Every point as a table</summary>', PAGE)
        self.assertIn('<details class="fine" id="elo-over-time-fine" title="Read how simulator self-play and Civilization VI Firaxis benchmark ratings are fit">', PAGE)

    def test_structured_search_metadata_is_valid_json_ld(self):
        block = re.search(r'<script type="application/ld\+json">\s*(\{.*?\})\s*</script>', PAGE, re.S)
        self.assertIsNotNone(block, "ELO Rankings should expose Schema.org Dataset JSON-LD")
        data = json.loads(block.group(1))
        self.assertEqual(data.get("@context"), "https://schema.org")
        self.assertEqual(data.get("@type"), "Dataset")
        self.assertEqual(data.get("url"), "https://civvis.ai/charts/elo-rankings/")
        self.assertTrue(data.get("isAccessibleForFree"))
        self.assertIn("RomanHoliday's AI Rework (RHAI)", data.get("description", ""))


if __name__ == "__main__":
    unittest.main()
