#!/usr/bin/env python3
"""The strength test of our Workshop mod (`civ6_ai_fix_bench.py`).

A game of the test is filed for or against the mod by what the seats really
played, so most of what is held here is a game that must NOT count.
"""

from __future__ import annotations

import json
import sqlite3
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_ai_fix_bench as bench  # noqa: E402
import civ6_play  # noqa: E402
import live_status  # noqa: E402
from civ6_control import install, rival_mods, rivals  # noqa: E402


def major(seat: int, fix: bool, **values) -> dict:
    row = {"player": seat, "team": seat, "civ": f"CIVILIZATION_{seat}", "score": 100, "cities": 5,
           "science": 50.0, **values}
    return {**row, "fix": "holy|holy|0|0"} if fix else row


def game(seats=(1, 2, 3), turns=60, winner=1, build="abc123abc123", edit=lambda turn, majors: majors,
         ending=True, **row) -> list[dict]:
    """The rows of a game in which the mod's seats score half as much again."""
    out = [{"kind": "autoplay", "started": True, "ai_fix_seats": ",".join(map(str, seats)),
            "ai_fix_build": build, "ai_fix_lineup": "mixed", **row}]
    for turn in range(1, turns + 1):
        majors = [major(seat, seat in seats, score=150 if seat in seats else 100) for seat in range(6)]
        out.append({"kind": "turn", "self_play": True, "turn": turn, "majors": edit(turn, majors)})
    if ending:
        out.append({"kind": "victory", "team": winner, "victory_type": "VICTORY_TECHNOLOGY", "turn": turns})
    return out


class Games(unittest.TestCase):
    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)

    def read(self, lines: list[dict], tag="firaxis-selfplay-1") -> dict | None:
        folder = self.root / tag
        folder.mkdir()
        path = folder / "events.jsonl"
        path.write_text("".join(json.dumps(line) + "\n" for line in lines) + "{torn", encoding="utf-8")
        return bench.read_game(path)

    def test_a_game_is_its_own_control(self) -> None:
        read = self.read(game())
        self.assertIsNone(read["problem"])
        self.assertEqual((read["seats"], read["winner"], read["build"]), ((1, 2, 3), 1, "abc123abc123"))
        self.assertAlmostEqual(bench.percent(bench.edge(read, 50, "score")), 0.5)
        self.assertAlmostEqual(bench.edge(read, 50, "cities"), 0.0)
        self.assertIsNone(bench.edge(read, 100, "score"), "the game was over by then")
        self.assertIsNone(bench.edge(read, 50, "culture"), "a reading nobody took is not a zero")

    def test_an_order_that_failed_is_shown_and_the_game_counts(self) -> None:
        def failing(turn, majors):
            late = {9: "9: could not go to war: x"}.get(turn, "50: could not fear a winner: y")
            return [{**m, "fix_fault": late} if m["player"] == 2 and turn >= 9 else m for m in majors]
        read = self.read(game(edit=failing))
        self.assertIsNone(read["problem"])
        self.assertIn("orders that failed in firaxis-selfplay-1: 2, first on turn 9: could not go to war: x",
                      bench.show(bench.report([read])))

    def test_a_trial_against_the_published_build(self) -> None:
        def both(turn, majors):
            return [{**m, "fix_rest": "holy|holy|0|0"} if m["player"] in (4, 5) else m for m in majors]
        named = {"ai_fix_trial": True, "ai_fix_rest": "4,5", "ai_fix_rest_build": "def456"}
        read = self.read(game(edit=both, **named))
        self.assertIsNone(read["problem"])
        block = bench.report([read, self.read(game(), "firaxis-selfplay-2")])["builds"]
        self.assertEqual(sorted(block), ["abc123abc123 mixed", "abc123abc123 mixed against published def456"])
        self.assertIn("over the published def456 seats", bench.show(bench.report([read])))
        self.assertNotIn("orders that failed", bench.show(bench.report([read])))
        self.assertIn("published build had no plan for seat 4", self.read(game(**named), "firaxis-selfplay-3")["problem"])
        self.assertIn("seat 4 played with the published build", self.read(game(edit=both), "firaxis-selfplay-4")["problem"])

    def test_the_seat_the_autoplay_took_is_on_neither_side(self) -> None:
        read = self.read(game(edit=lambda turn, majors: [{**m, "score": 9999} if m["player"] == 0 else m
                                                         for m in majors]))
        self.assertAlmostEqual(bench.percent(bench.edge(read, 50, "score")), 0.5)

    def test_the_same_ai_on_both_sides_reads_zero(self) -> None:
        # One runaway seat. A ratio of means says the mod is ahead here,
        # whichever side the runaway is dealt to more often.
        science = {0: 0, 1: 400, 2: 60, 3: 90, 4: 120, 5: 75}
        table = {50: {seat: {"science": value} for seat, value in science.items()}}
        reads = [bench.edge({"turns": table, "seats": bench.deal(index)}, 50, "science") for index in range(40)]
        self.assertAlmostEqual(sum(reads), 0.0)
        self.assertGreater(max(reads), 0.5)

    def test_a_seat_out_of_the_game_counts_against_its_side(self) -> None:
        read = self.read(game(edit=lambda turn, majors: [m for m in majors if turn < 40 or m["player"] != 1]))
        self.assertIsNone(read["problem"])
        self.assertAlmostEqual(bench.percent(bench.edge(read, 50, "score")), (0.1 * 1.5 * 1.5 / 1.0) ** (1 / 3) - 1,
                               msg="a tenth of the median seat, 100")

    def test_an_ordinary_self_play_game_is_not_one_of_these(self) -> None:
        self.assertIsNone(self.read([{"kind": "autoplay", "started": True, "seat": 0}, *game()[1:]]))

    def test_games_that_do_not_count_say_why(self) -> None:
        def strip(seat):
            return lambda turn, majors: [{k: v for k, v in m.items() if k != "fix" or m["player"] != seat}
                                         for m in majors]

        def leak(turn, majors):
            return [{**m, "fix": "siege|siege|0|0"} if m["player"] == 5 and turn == 30 else m for m in majors]

        for name, lines, why in (
                ("no plan", game(edit=strip(2)), "no plan for seat 2"),
                ("leak", game(edit=leak), "seat 5 played with the mod"),
                ("old build", game(build=None), "which build"),
                ("stopped", game(ending=False), "no ending"),
                ("not started", game(started=False), "autoplay manager")):
            with self.subTest(name):
                self.assertIn(why, self.read(lines, tag=name)["problem"])

    def test_all_five_can_play_one_build_but_cannot_measure_a_head_to_head_edge(self) -> None:
        rows = game(seats=bench.COMPUTER_SEATS, ai_fix_trial=True)
        ended = [*rows[:-1], {"kind": "autoplay_end", "turn": 60}]
        victory = self.read(rows, tag="victory")
        stopped = self.read(ended, tag="autoplay")
        comparison = self.read(game(seats=(1, 3, 5)), tag="mixed")
        result = bench.report([victory, stopped, comparison])
        self.assertEqual(result["counted"], 1)
        self.assertEqual(result["builds"], bench.report([comparison])["builds"])
        self.assertEqual(set(result["left_out"]), {"victory", "autoplay"})
        for trial in (victory, stopped):
            self.assertIsNone(trial["problem"], "the timing report can still use a one-build game")
            self.assertIn("both sides", result["left_out"][trial["tag"]])
            self.assertIsNone(bench.edge(trial, 50, "science"))
        self.assertIn("left out victory:", bench.show(result))
        self.assertEqual(bench.report([victory])["builds"], {})

    def test_a_deal_cannot_count_a_seat_twice_or_give_the_observer_a_vote(self) -> None:
        games = [self.read(game(seats=seats), tag=tag) for tag, seats in (
            ("twice", (1, 1, 2)), ("observer", (0, 2)), ("valid", (2, 3, 4, 5)))]
        result = bench.report(games)
        self.assertEqual(set(result["left_out"]), {"twice", "observer"})
        self.assertEqual(result["builds"]["abc123abc123 mixed"]["wins"]["expected"], 0.8)

    def test_a_published_comparison_must_cover_the_other_seats_exactly(self) -> None:
        def read(other):
            def add_rest(turn, majors):
                return [{**m, "fix_rest": "holy|holy|0|0"} if m["player"] in other else m for m in majors]

            return self.read(game(edit=add_rest, ai_fix_trial=True, ai_fix_rest=",".join(map(str, other)),
                                  ai_fix_rest_build="def456"), tag=str(other))

        wrong = [read(rest) for rest in ((4,), (3, 4, 5), (4, 5, 4))]
        result = bench.report([*wrong, read((5, 4))])
        self.assertEqual(set(result["left_out"]), {g["tag"] for g in wrong})
        self.assertEqual(result["counted"], 1)

    def test_the_report_takes_the_game_as_the_unit(self) -> None:
        games = [self.read(game(winner=winner), tag=f"g{index}") for index, winner in enumerate((1, 2, 4, 0))]
        games.append(self.read(game(ending=False), tag="stopped"))
        result = bench.report(games)
        self.assertEqual((result["counted"], list(result["left_out"])), (4, ["stopped"]))
        block = result["builds"]["abc123abc123 mixed"]
        self.assertEqual((block["wins"]["games"], block["wins"]["won"]), (3, 2), "seat 0's win is nobody's")
        self.assertAlmostEqual(block["wins"]["expected"], 1.8)
        edge = block["edges"]["turn 50"]["score"]
        self.assertEqual(edge["games"], 4, "four games, not twenty seats")
        self.assertAlmostEqual(edge["mean"], 0.5)
        text = bench.show(result)
        self.assertIn("left out stopped: the game has no ending", text)
        self.assertIn("2 of 3 a computer seat won", text)

    def test_builds_are_never_pooled(self) -> None:
        result = bench.report([self.read(game(), tag="a"), self.read(game(build="fff"), tag="b")])
        self.assertEqual({k: v["games"] for k, v in result["builds"].items()}, {"abc123abc123 mixed": 1, "fff mixed": 1})
        self.assertIsNone(result["builds"]["fff mixed"]["edges"]["turn 50"]["score"]["low"])

    def test_the_interval_is_student_s(self) -> None:
        read = bench.interval([0.1, 0.2, 0.3])
        self.assertAlmostEqual(read["mean"], 0.2)
        self.assertAlmostEqual(read["high"] - read["mean"], 4.30 * 0.1 / 3 ** 0.5, places=6)


class Playing(unittest.TestCase):
    def test_every_pair_of_games_puts_each_seat_on_both_sides(self) -> None:
        for index in range(0, 40, 2):
            first, second = bench.deal(index), bench.deal(index + 1)
            self.assertEqual(sorted(first + second), [1, 2, 3, 4, 5])
            self.assertEqual(len(first), 3)
        self.assertGreater(len({bench.deal(index) for index in range(0, 40, 2)}), 5)

    def args(self, **more) -> SimpleNamespace:
        return SimpleNamespace(**{"first": 0, "games": 3, "seed": 0, "difficulty": "DIFFICULTY_DEITY",
                                  "extra": [], "plan": False, "trial": False, "rest": "stock", "lineups": "mixed,strong", **more})

    def test_the_operator_s_halt_starts_nothing(self) -> None:
        started: list = []
        self.assertEqual(bench.play(self.args(), run=started.append, halted=lambda: "halted by the operator"), 3)
        self.assertEqual(started, [])

    def test_two_failures_in_a_row_stop_the_series(self) -> None:
        started: list = []
        self.assertEqual(bench.play(self.args(games=9), run=lambda line: started.append(line) or 1,
                                    halted=lambda: None), 1)
        self.assertEqual(len(started), 2)

    def test_the_command_is_one_civ6_play_accepts(self) -> None:
        words = bench.command((1, 3, 5), "strong", "DIFFICULTY_DEITY", [])[2:]
        args = civ6_play.build_parser().parse_args(words)
        self.assertIsNone(civ6_play.apply_firaxis_self_play(args))
        config = civ6_play.build_config(args)
        self.assertEqual((config["AiFixSeats"], config["Play"]), ("1,3,5", False))
        self.assertEqual(config["GameValues"]["CIVVIS_LINEUP"], "strong")

    def test_each_lineup_plays_both_deals_of_the_seats(self) -> None:
        self.assertEqual([bench.lineup(i, ["mixed", "strong"]) for i in range(6)],
                         ["mixed", "mixed", "strong", "strong", "mixed", "mixed"])

    def test_choose_ai_reaches_the_actual_create_game_database(self) -> None:
        # Run the files referenced by the installed FrontEnd action. A value in
        # the control Lua alone cannot change the Create Game screen on macOS.
        for mode in ("strong", "jack", "holy", "tourist", "moonshot", "swing", "siege", "mixed"):
            words = bench.command((1, 3, 5), mode, "DIFFICULTY_DEITY", [])[2:]
            args = civ6_play.build_parser().parse_args(words)
            self.assertIsNone(civ6_play.apply_firaxis_self_play(args))
            with tempfile.TemporaryDirectory() as tmp:
                target = Path(tmp)
                install._write_mod(target, civ6_play.build_config(args))
                control = ET.parse(target / "CivvisControl.modinfo")
                actions = control.findall("FrontEndActions/UpdateDatabase")
                files = {file.text for file in control.findall("Files/File")}
                additions = [a for a in actions if a.get("id") != "CivvisControlSetupDefaults"]
                self.assertEqual(len(additions), int(mode != "mixed"), mode)
                for published in (True, False):
                    with self.subTest(mode=mode, published=published), sqlite3.connect(":memory:") as db:
                        db.executescript("""
                            CREATE TABLE Parameters(ParameterId PRIMARY KEY, Name, Description, Domain,
                                DefaultValue, ConfigurationGroup, ConfigurationId, GroupId, SortIndex,
                                SupportsSinglePlayer DEFAULT 1, SupportsHotSeat DEFAULT 1,
                                SupportsLANMultiplayer, SupportsInternetMultiplayer, SupportsPlayByCloud,
                                Visible DEFAULT 1);
                            CREATE TABLE DomainValues(Domain, Value, Name, Description, SortIndex);
                            CREATE TABLE ParameterDependencies(ParameterId, ConfigurationGroup,
                                ConfigurationId, Operator, ConfigurationValue);
                            INSERT INTO Parameters (ParameterId, DefaultValue)
                                VALUES ('GameDifficulty', 'DIFFICULTY_DEITY');
                        """)
                        if published:
                            db.executescript((rivals.SOURCE / "CivvisSetup.sql").read_text())
                        for action in additions:
                            self.assertGreater(int(action.findtext("Properties/LoadOrder", "0")), 0)
                            name = action.findtext("File")
                            self.assertIn(name, files)
                            db.executescript((target / name).read_text())
                        rows = db.execute("""
                            SELECT p.DefaultValue, p.Visible FROM Parameters p
                            JOIN DomainValues v ON v.Domain = p.Domain AND v.Value = p.DefaultValue
                            WHERE p.ConfigurationGroup = 'Game' AND p.ConfigurationId = 'CIVVIS_LINEUP'
                              AND p.SupportsSinglePlayer
                        """).fetchall()
                        want = [(mode, int(published))] if published or mode != "mixed" else []
                        self.assertEqual(rows, want)
                        difficulty = db.execute("SELECT DefaultValue FROM Parameters WHERE "
                                                "ParameterId='GameDifficulty'").fetchone()
                        self.assertEqual(difficulty, ("DIFFICULTY_DEITY",))

    def test_only_explicit_benchmarks_get_a_lineup_override(self) -> None:
        def front_end(folder):
            return ET.tostring(ET.parse(folder / "CivvisControl.modinfo").find("FrontEndActions"))

        values = {"GameValues": {"CIVVIS_LINEUP": "holy"}}
        for other in ({}, {"AiFixSeats": "1"}, {"FiraxisSelfPlay": True},
                      {"FiraxisSelfPlay": True, "AiFixSeats": "1", "GameValues": {}}):
            with tempfile.TemporaryDirectory() as tmp:
                target = Path(tmp)
                install._write_mod(target, {**values, **other})
                self.assertEqual(front_end(target), front_end(install.MOD_SOURCE))
        with tempfile.TemporaryDirectory() as tmp, self.assertRaises(ValueError):
            install._write_mod(Path(tmp), {"FiraxisSelfPlay": True, "AiFixSeats": "1",
                                          "GameValues": {"CIVVIS_LINEUP": "not-a-lineup"}})

    def test_autoplay_confirms_the_requested_lineup(self) -> None:
        for wanted, observed, mismatch in (("strong", "strong", False), ("strong", "mixed", True),
                                            ("holy", None, True), (None, None, False)):
            row = {"kind": "autoplay", "ctx": "agent", "started": True}
            if observed:
                row["ai_fix_lineup"] = observed
            reading = {"requested_lineup": wanted}
            civ6_play.firaxis_self_play_note(reading, row)
            self.assertEqual(reading["autoplay"].get("ai_fix_lineup"), observed)
            self.assertEqual(reading["autoplay"].get("requested_lineup"), wanted)
            self.assertEqual(bool(reading["autoplay"].get("lineup_error")), mismatch)
            self.assertTrue(reading["autoplay"]["started"])
            self.assertNotIn("lineup_error", row)

    def test_the_autoplay_seat_and_nonsense_are_refused(self) -> None:
        for seats in ("0,1", "", "one", "1,,2", "-1"):
            args = civ6_play.build_parser().parse_args(["--firaxis-self-play", f"--ai-fix-seats={seats}"])
            self.assertIn("computer seats", civ6_play.apply_firaxis_self_play(args) or "", seats)


class TheModStaysOutOfOtherGames(unittest.TestCase):
    """A Steam subscription switches the mod on for every Mac on the account."""

    OWN = rival_mods.OWN_MOD_ID

    def test_it_is_our_mod(self) -> None:
        self.assertEqual((rival_mods.OWN_MOD_ID, str(rival_mods.OWN_WORKSHOP_ITEM)),
                         (rivals.MOD_ID, rivals.PUBLIC_ITEM))
        self.assertIn(self.OWN, rival_mods.known_ids())
        self.assertEqual(rival_mods.names_for_ids([self.OWN.upper()]), ["civvis-ai-fix"])

    def test_a_game_of_ours_seats_nobody_with_it(self) -> None:
        config = civ6_play.build_config(civ6_play.build_parser().parse_args(["--tag", "civvis-1"]))
        self.assertEqual((config["AiFixSeats"], config["AiFixId"]), ("", self.OWN))

    def test_nothing_else_touches_the_list_that_keeps_it_out(self) -> None:
        # The agent writes it once, as the game loads, and AI fix reads it. If another
        # script clears it, a subscribed copy plays every computer seat of our own games
        # and nothing records that. A script that wants to leave seats to AI fix needs a
        # list with a name of its own.
        scripts = [path for path in Path(rivals.__file__).parents[1].rglob("*.lua") if not path.name.endswith("_test.lua")]
        self.assertGreater(len(scripts), 20)
        self.assertEqual({path.name for path in scripts if "CivvisAiFixOnly" in path.read_text(encoding="utf-8")},
                         {"CivvisControlAgent.lua", "Observe.lua"})

    def test_only_the_opponent_playing_every_computer_gets_a_leader_vote(self) -> None:
        # The gameplay database is shared, including by the autoplay player.
        # Load both builds as on a subscribed Mac testing a trial. A Lua seat
        # mask cannot stop the engine reading a list on every major leader.
        def game_config(*words):
            args = civ6_play.build_parser().parse_args(words)
            args.rival_mods = rival_mods.parse_opponents(args.rival_mods)
            with patch.object(rival_mods, "own_subscribed", return_value=Path("steam")):
                self.assertIsNone(civ6_play.apply_firaxis_self_play(args))
            return civ6_play.build_config(args)

        steam, trial = ({build + "_LEADER_" + kind for kind in ("VOTES", "STAGES")} for build in ("CIVVIS", "CIVTRY"))
        own = game_config("--rival-mods", rival_mods.OWN_NAME)
        private = game_config("--rival-mods", rival_mods.TRIAL_NAME)
        seats = ("--firaxis-self-play", "--ai-fix-seats", "1,3,5")
        for title, config, keep in (
            ("ordinary install", {}, steam | trial),
            ("stock", game_config(), set()),
            ("unassigned opponents", {"AiFixSeats": "1,3"}, set()),
            ("all published", own, steam),
            ("all trial", private, trial),
            ("stock autoplay", game_config("--firaxis-self-play"), set()),
            ("published vs stock", game_config(*seats), set()),
            ("trial vs stock", game_config(*seats, "--ai-fix-trial"), set()),
            ("two builds", game_config(*seats, "--ai-fix-trial", "--ai-fix-rest", "published"), set()),
            ("autoplay player left out", game_config("--firaxis-self-play", "--ai-fix-seats", "1,2,3,4,5"), set()),
        ):
            with self.subTest(title), tempfile.TemporaryDirectory() as tmp, sqlite3.connect(":memory:") as db:
                target = Path(tmp)
                install._write_mod(target, config)
                control = ET.parse(target / "CivvisControl.modinfo")
                if not config:
                    self.assertEqual((target / "CivvisControl.modinfo").read_bytes(),
                                     (install.MOD_SOURCE / "CivvisControl.modinfo").read_bytes())
                db.executescript("""
                    CREATE TABLE Types(Type PRIMARY KEY);
                    INSERT INTO Types VALUES ('WC_RES_DIPLOVICTORY'), ('WC_RES_WORLD_RELIGION');
                    CREATE TABLE AiListTypes(ListType PRIMARY KEY);
                    CREATE TABLE AiLists(ListType PRIMARY KEY, LeaderType, System);
                    CREATE TABLE AiFavoredItems(ListType, Item, Favored);
                    CREATE TABLE Districts(DistrictType PRIMARY KEY);
                    CREATE TABLE DistrictReplaces(CivUniqueDistrictType, ReplacesDistrictType);
                    INSERT INTO Districts VALUES ('DISTRICT_CAMPUS'), ('DISTRICT_ENCAMPMENT'), ('DISTRICT_THEATER');
                    INSERT INTO AiListTypes VALUES ('Original');
                    INSERT INTO AiLists VALUES ('Original', 'TRAIT_LEADER_MAJOR_CIV', 'Resolutions');
                    INSERT INTO AiFavoredItems VALUES ('Original', 'WC_RES_DIPLOVICTORY', 1);
                """)
                order = []
                for payload in (rivals.files(), rivals.trial_files()):
                    manifest, = (v for k, v in payload.items() if k.endswith(".modinfo"))
                    for action in ET.fromstring(manifest).findall("InGameActions/UpdateDatabase"):
                        name = action.findtext("File")
                        if name.endswith("Votes.sql"):
                            order.append((int(action.findtext("Properties/LoadOrder")), payload[name]))
                self.assertEqual(len(order), 2)
                for action in control.findall("InGameActions/UpdateDatabase"):
                    name = action.findtext("File")
                    self.assertIn(name, [f.text for f in control.findall("Files/File")])
                    rank = int(action.findtext("Properties/LoadOrder"))
                    self.assertGreater(rank, max(n for n, _ in order))
                    order.append((rank, (target / name).read_text()))
                for _, sql in sorted(order):
                    db.executescript(sql)
                for table in ("AiListTypes", "AiLists", "AiFavoredItems"):
                    self.assertEqual({v for v, in db.execute(f"SELECT ListType FROM {table}")}, keep | {"Original"})
                self.assertEqual(db.execute("SELECT * FROM AiFavoredItems WHERE ListType='Original'").fetchall(),
                                 [("Original", "WC_RES_DIPLOVICTORY", 1)])

    def test_a_trial_build_is_asked_for_and_read_back(self) -> None:
        trial = SimpleNamespace(rival_mods=[], ai_fix_seats="1,3", ai_fix_trial=True, ai_fix_rest="stock")
        both = SimpleNamespace(**{**vars(trial), "ai_fix_rest": "published"})
        mine = rival_mods.TRIAL_MOD_ID
        self.assertEqual(rivals.TRIAL_ID, mine)
        self.assertIn(mine, rival_mods.known_ids())
        self.assertEqual(civ6_play.rival_mods_drift({"rival_mods": [mine]}, trial), [])
        self.assertTrue(civ6_play.rival_mods_drift({"rival_mods": [self.OWN]}, trial), "the published build played")
        self.assertEqual(civ6_play.rival_mods_drift({"rival_mods": [self.OWN, mine]}, both), [])
        self.assertTrue(civ6_play.rival_mods_drift({"rival_mods": [mine]}, both))
        self.assertTrue(civ6_play.rival_mods_drift({"rival_mods": [mine]}, SimpleNamespace(rival_mods=[])),
                        "a trial left behind stops a lane game")

    def test_the_trial_seats_and_the_rest_reach_the_game(self) -> None:
        def config(*more):
            args = civ6_play.build_parser().parse_args(
                ["--firaxis-self-play", "--ai-fix-seats", "4,2", "--ai-fix-trial", *more])
            self.assertIsNone(civ6_play.apply_firaxis_self_play(args))
            return civ6_play.build_config(args)
        with patch.object(rival_mods, "own_subscribed", return_value=Path("steam")):
            alone, both = config(), config("--ai-fix-rest", "published")
        self.assertEqual((alone["AiFixSeats"], alone["AiFixTrial"], alone.get("AiFixRest")), ("2,4", True, None))
        self.assertEqual(both["AiFixRest"], "1,3,5", "seat 0 is on neither side")
        args = civ6_play.build_parser().parse_args(
            ["--firaxis-self-play", "--ai-fix-seats", "2", "--ai-fix-trial", "--ai-fix-rest", "published"])
        with patch.object(rival_mods, "own_subscribed", return_value=None):
            self.assertIn("none", civ6_play.apply_firaxis_self_play(args))

    def test_the_trial_is_installed_beside_steam_s_copy_and_removed(self) -> None:
        with tempfile.TemporaryDirectory() as scratch:
            parent = Path(scratch)
            with patch.object(rival_mods, "own_subscribed", return_value=Path("steam")):
                self.assertTrue(rival_mods.sync(parent, [], False, True))
                self.assertFalse(rival_mods.sync(parent, [], False, True), "unchanged the second time")
            folder, = parent.iterdir()
            self.assertEqual({p.name: p.read_text(encoding="utf-8") for p in folder.iterdir()}, rivals.trial_files())
            self.assertTrue(rival_mods.sync(parent, []))
            self.assertEqual(list(parent.iterdir()), [])

    def test_a_lane_game_is_filed_against_it_and_a_test_game_needs_it(self) -> None:
        lane = SimpleNamespace(rival_mods=[], ai_fix_seats=None)
        test = SimpleNamespace(rival_mods=[], ai_fix_seats="1,3")
        self.assertEqual(civ6_play.rival_mods_drift({"rival_mods": [self.OWN]}, lane), [])
        self.assertEqual(civ6_play.rival_mods_drift({"rival_mods": [self.OWN]}, test), [])
        self.assertTrue(civ6_play.rival_mods_drift({"rival_mods": []}, test))
        with patch.object(live_status, "opponent_kind", return_value="modded"):
            self.assertEqual(live_status.opponent_name({"seat": {"rival_mods": [self.OWN]}}), "civvis-ai-fix")

    def test_the_build_is_installed_only_where_steam_has_none(self) -> None:
        with tempfile.TemporaryDirectory() as scratch:
            dlc, steam = Path(scratch) / "DLC", Path(scratch) / "289070"
            dlc.mkdir()
            folder = dlc / rival_mods.installed_folder(rival_mods.OWN_NAME)
            with patch("civ6_control.player_mods.workshop_content_dirs", return_value=[steam]):
                self.assertTrue(rival_mods.sync(dlc, [], own=True))
                self.assertEqual({p.name for p in folder.iterdir()}, set(rivals.files()))
                self.assertFalse(rival_mods.sync(dlc, [], own=True), "the same build again")
                self.assertTrue(rival_mods.sync(dlc, []), "the next game takes it away")
                self.assertFalse(folder.exists())
                (steam / rivals.PUBLIC_ITEM).mkdir(parents=True)
                (steam / rivals.PUBLIC_ITEM / rivals.MANIFEST).write_text("<Mod/>")
                with patch("civ6_control.steam_workshop.subscribed", return_value=True):
                    self.assertFalse(rival_mods.sync(dlc, [], own=True), "two copies of one mod")

    def test_the_stamp_names_the_files(self) -> None:
        payload = rivals.own_ai()  # not the app's half: the benchmarks never run it
        stamp = rivals.build_id(payload)
        self.assertRegex(stamp, r"^[0-9a-f]{12}$")
        self.assertTrue(payload["CivvisRivals.lua"].startswith(f'local build = "{stamp}"\n'))
        self.assertNotEqual(stamp, rivals.build_id({**payload, "CivvisSetup.sql": "changed"}))
        self.assertEqual(rivals.files()["CivvisRivals.lua"], payload["CivvisRivals.lua"])


if __name__ == "__main__":
    unittest.main()
