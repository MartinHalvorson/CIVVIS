#!/usr/bin/env python3
"""The lever screen (`civ6_ai_fix_screen.py`): the deal, what counts, and the fit."""

from __future__ import annotations

import json
import random
import sqlite3
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from contextlib import closing
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_ai_fix_screen as screen  # noqa: E402
import civ6_play  # noqa: E402
from civ6_control import rival_mods, rivals  # noqa: E402
from civ6_control.rivals import levers  # noqa: E402


def game(index: int, worth: dict[str, float] | None = None, noise: float = 0.0, tag: str | None = None,
         edit=lambda turn, seat, major: major, ending: bool = True, build: str | None = None) -> dict:
    """A screen game in which each lever multiplies its holder's readings by `worth`."""
    held, rng = screen.deal(index), random.Random(index)
    level = {seat: 100 * rng.uniform(0.5, 2) for seat in range(6)}
    level = {seat: level[0] * rng.lognormvariate(0, noise) for seat in range(6)}
    for seat, letters in held.items():
        for letter in letters:
            level[seat] *= (worth or {}).get(letter, 1.0)
    lines = [{"kind": "autoplay", "started": True, "ai_fix_levers": levers.exposed(held),
              "ai_fix_levers_build": build or levers.stamp()}]
    for turn in range(1, 101):
        majors = [edit(turn, seat, {"player": seat, "team": seat, "levers": held.get(seat) or None,
                                    **{metric: level[seat] for metric in screen.METRICS}}) for seat in range(6)]
        lines.append({"kind": "turn", "self_play": True, "turn": turn, "majors": majors})
    if ending:
        lines.append({"kind": "victory", "team": max(screen.SEATS, key=level.get), "turn": 100})
    with tempfile.TemporaryDirectory() as root:
        path = Path(root) / (tag or f"game-{index}") / "events.jsonl"
        path.parent.mkdir()
        path.write_text("".join(json.dumps(line) + "\n" for line in lines), encoding="utf-8")
        return screen.read_game(path)


class TheDeal(unittest.TestCase):
    def test_every_pair_of_games_gives_each_seat_each_lever_once(self) -> None:
        for index in range(0, 20, 2):
            one, two = screen.deal(index), screen.deal(index + 1)
            for seat in screen.SEATS:
                self.assertEqual("".join(sorted(one[seat] + two[seat])), levers.LETTERS)
            for letter in levers.LETTERS:
                self.assertEqual(sum(letter in held for held in one.values()), 3)

    def test_levers_are_dealt_apart(self) -> None:
        # Two levers always held together could never be told apart.
        for a in levers.LETTERS:
            for b in levers.LETTERS:
                if a < b:
                    together = {(a in held, b in held) for i in range(12) for held in screen.deal(i).values()}
                    self.assertEqual(len(together), 4, a + b)

    def test_the_command_is_one_civ6_play_accepts(self) -> None:
        held = screen.deal(0)
        args = civ6_play.build_parser().parse_args(screen.command(held, "DIFFICULTY_DEITY", [])[2:])
        self.assertIsNone(civ6_play.apply_firaxis_self_play(args))
        self.assertEqual(args.ai_fix_levers, levers.exposed(held))
        self.assertEqual(civ6_play.ai_fix_builds(args), [rival_mods.TRIAL_NAME])

    def test_nonsense_is_refused(self) -> None:
        for spec in ("0=a", "1=z", "1=aa", "1", "1=a,1=b", "x=a"):
            with self.assertRaises(ValueError, msg=spec):
                levers.parse(spec)
        self.assertEqual(levers.parse("2=,1=ca"), {1: "ac", 2: ""})

    def test_the_operators_halt_starts_nothing(self) -> None:
        args = SimpleNamespace(games=2, first=0, seed=0, difficulty="DIFFICULTY_DEITY", extra=[], plan=False)
        self.assertEqual(screen.play(args, run=self.fail, halted=lambda: "halted"), 3)
        self.assertEqual(screen.play(args, run=lambda line: 1, halted=lambda: None), 1)
        self.assertEqual(screen.play(args, run=lambda line: 0, halted=lambda: None), 0)


class TheReading(unittest.TestCase):
    def test_a_planted_effect_is_found_and_the_others_read_nothing(self) -> None:
        result = screen.report([game(i, {"c": 1.5, "k": 0.8}) for i in range(8)])
        self.assertEqual(result["counted"], 8)
        read = {k: screen.bench.percent(v["mean"]) for k, v in result["marks"]["science t100"]["levers"].items()}
        self.assertAlmostEqual(read.pop("c"), 0.5, places=6)
        self.assertAlmostEqual(read.pop("k"), -0.2, places=6)
        for letter, value in read.items():
            self.assertAlmostEqual(value, 0, places=6, msg=letter)

    def test_the_interval_covers_nothing_about_nineteen_times_in_twenty(self) -> None:
        outside = total = 0
        for series in range(12):
            read = screen.report([game(series * 100 + i, noise=0.4) for i in range(8)])
            for value in read["marks"]["science t100"]["levers"].values():
                total += 1
                outside += abs(value["mean"]) > value["reach"]
        self.assertLess(outside / total, 0.12)
        self.assertGreater(outside, 0)

    def test_a_lever_added_later_reads_only_its_own_games(self) -> None:
        # `m` did nothing in an earlier build; its games still tell about the rest.
        def old(index):
            return game(index, {"c": 1.5}, build=next(iter(levers.EARLIER)))

        early = [old(i) for i in range(8)]
        alone = screen.report(early)["marks"]["science t100"]["levers"]
        self.assertNotIn("m", alone)
        self.assertAlmostEqual(screen.bench.percent(alone["c"]["mean"]), 0.5, places=6)
        both = screen.report(early + [game(i, {"c": 1.5, "m": 1.2}) for i in range(8, 12)])
        read = both["marks"]["science t100"]["levers"]
        self.assertEqual(both["counted"], 12)
        self.assertAlmostEqual(screen.bench.percent(read["m"]["mean"]), 0.2, places=6)
        self.assertAlmostEqual(screen.bench.percent(read["c"]["mean"]), 0.5, places=6)
        self.assertEqual((both["wins"]["m"]["games"], both["wins"]["c"]["games"]), (4, 12))
        self.assertIn("research science buildings first", screen.show(screen.report(early)))

    def test_too_few_games_say_so(self) -> None:
        result = screen.report([game(0), game(1)])
        self.assertEqual(result["marks"], {})
        self.assertIn("too few games", screen.show(result))

    def test_wins_are_read_against_the_holders_share(self) -> None:
        won = screen.report([game(i, {"a": 5.0}) for i in range(8)])["wins"]["a"]
        self.assertEqual((won["games"], won["won"]), (8, 8))
        self.assertAlmostEqual(won["expected"], 4.0)

    def test_civic_orders_count_each_seat_once_and_keep_unreported_separate(self) -> None:
        a, b, c = [seat for seat, letters in screen.deal(0).items() if "n" in letters]

        def measures(turn, seat, major):
            if seat == a and turn > 1:
                major["civic_orders"] = "set 1 kept 0 lost 0" if turn < 10 else "set 2 kept 4 lost 1"
            if seat == b:
                major["civic_orders"] = "set 0 kept 0 lost 0"
            if seat == c:
                major["orders"] = "set 1 kept 1 lost 0"  # Technology orders only.
            return major

        data = game(0, edit=measures)
        result = screen.report([data, game(1, build=next(iter(levers.EARLIER))), game(1, ending=False)])
        self.assertEqual(result["civic_orders"], {
            "seats": 3, "recorded": 2, "changed": 1, "missing": 1, "invalid": 0,
            "set": 2, "kept": 4, "lost": 1,
        })
        self.assertIn("2 of 3 seats", screen.show(result))
        self.assertIn("4 kept", screen.show(result))
        # Count the last observation of a seat that later left the game.
        del data["turns"][100][a]
        self.assertEqual(screen.report([data])["civic_orders"], result["civic_orders"])

    def test_civic_errors_and_reset_counters_are_reported_without_selecting_games(self) -> None:
        a, b = [seat for seat, letters in screen.deal(1).items() if "n" in letters]

        def measures(turn, seat, major):
            if seat in (a, b):
                major["civic_orders"] = "set 1 kept 5 lost 0"
            if seat == a and turn == 23:
                major["civic_orders"] = "error: unavailable"
            if seat == b and turn == 24:
                major["civic_orders"] = "set 1 kept 4 lost 0"
            return major

        result = screen.report([game(1, edit=measures)])
        self.assertEqual(result["counted"], 1)
        self.assertEqual(result["civic_orders"]["invalid"], 2)
        self.assertEqual(result["civic_orders"]["recorded"], 0)
        self.assertEqual(result["wins"], screen.report([game(1)])["wins"])
        self.assertIn("2 invalid", screen.show(result))

    def test_games_that_do_not_count_say_why(self) -> None:
        def never(turn, seat, major):
            return {**major, "levers": None}

        def extra(turn, seat, major):
            return {**major, "levers": "a"} if seat == 0 and turn == 40 else major

        self.assertIsNone(game(0)["problem"])
        self.assertIn("had asked for", game(0, edit=never)["problem"])
        self.assertIn("seat 0 held", game(0, edit=extra)["problem"])
        self.assertIn("no ending", game(0, ending=False)["problem"])
        other = screen.report([game(0, build="another")])
        self.assertEqual(other["counted"], 0)
        self.assertIn("another build", next(iter(other["left_out"].values())))


class TheMod(unittest.TestCase):
    def test_every_lever_is_a_strategy_with_its_lists(self) -> None:
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript("""
                CREATE TABLE Types(Type PRIMARY KEY, Kind);
                CREATE TABLE Strategies(StrategyType PRIMARY KEY, NumConditionsNeeded);
                CREATE TABLE StrategyConditions(StrategyType, ConditionFunction, StringValue, ThresholdValue);
                CREATE TABLE AiListTypes(ListType PRIMARY KEY);
                CREATE TABLE AiLists(ListType, System, PRIMARY KEY(ListType, System));
                CREATE TABLE Strategy_Priorities(StrategyType, ListType, PRIMARY KEY(StrategyType, ListType));
                CREATE TABLE AiFavoredItems(ListType, Item, Value, PRIMARY KEY(ListType, Item));""")
            db.executescript(levers.sql())
            asked = db.execute("SELECT StrategyType, ThresholdValue FROM StrategyConditions ORDER BY 2").fetchall()
            self.assertEqual(asked, [(f"CIVTRY_LEVER_{c.upper()}", i) for i, c in enumerate(levers.LETTERS, 1)])
            rows = db.execute("SELECT StrategyType, System, Item, Value FROM Strategy_Priorities "
                              "JOIN AiLists USING(ListType) JOIN AiFavoredItems USING(ListType)").fetchall()
        want = [(f"CIVTRY_LEVER_{letter.upper()}", system, item, value)
                for letter, (_, lists) in levers.LEVERS.items()
                for system, items in lists.items() for item, value in items.items()]
        self.assertEqual(sorted(rows), sorted(want))

    def test_it_takes_the_trial_builds_place_and_leaves_nothing_behind(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            parent = Path(root)
            self.assertTrue(rival_mods.sync(parent, [], trial="levers"))
            self.assertFalse(rival_mods.sync(parent, [], trial="levers"))
            folder, = parent.iterdir()
            mod = ET.parse(folder / "CivvisTrialLevers.modinfo").getroot()
            self.assertEqual(mod.get("id"), rival_mods.TRIAL_MOD_ID)
            named = {e.text for e in mod.find("Files")}
            self.assertEqual(named, {p.name for p in folder.iterdir()} - {"CivvisTrialLevers.modinfo"})
            self.assertEqual({e.text for e in mod.iter("File")}, named)
            self.assertTrue(rival_mods.sync(parent, [], trial=True))
            self.assertFalse((folder / "CivvisTrialLevers.modinfo").exists())
            self.assertTrue(rival_mods.sync(parent, []))
            self.assertEqual(list(parent.iterdir()), [])

    def test_the_research_orders_are_the_shipped_ones(self) -> None:
        shipped = rivals.files()
        launch, schools = levers.orders().split("schools = directResearch")[0].split("launch, marsPath = directResearch")
        rule = (Path(rivals.__file__).parent / "Research.lua").read_text(encoding="utf-8")
        self.assertIn(rule, shipped["CivvisRivals.lua"])
        self.assertIn(rule.replace("CivvisRivalsBeyond", "CivvisTrialBeyond"), launch)
        # Lever m changes two lines of it and nothing else.
        apart = [(a, b) for a, b in zip(rule.replace("CivvisRivalsBeyond", "CivvisTrialBeyond").splitlines(),
                                        schools.split("do\n", 1)[1].splitlines()) if a != b]
        self.assertEqual(len(apart), 2, apart)
        self.assertIn('"TECH_EDUCATION", "TECH_CHEMISTRY", "TECH_ROCKETRY"', apart[0][1])
        self.assertIn("expensiveTech = 120", apart[1][1])
        # What the tree shows a seat is the shipped answer too.
        beyond = levers.orders().split("local Game = ", 1)[1].split("local function beyond", 1)[1].split("\nend\n")[0]
        self.assertIn("local function beyond" + beyond, shipped["CivvisReport.lua"])

    def test_the_civic_orders_are_the_shipped_ones(self) -> None:
        shipped = rivals.files()
        rule = (Path(rivals.__file__).parent / "Civics.lua").read_text(encoding="utf-8")
        self.assertIn(rule, shipped["CivvisRivals.lua"])
        self.assertIn(rule.replace("CivvisRivalsBeyondCivics", "CivvisTrialBeyondCivics"), levers.civic_orders())
        self.assertIn("n", levers.LEVERS)
        for earlier_build, skipped in levers.EARLIER.items():
            self.assertIn("n", skipped, f"earlier build {earlier_build} had no civic lever")

    def test_the_published_mod_carries_no_lever(self) -> None:
        for name, text in rivals.files().items():
            self.assertNotRegex(text, r"CIVTRY_|Civvis(Trial|AiFix)Lever", name)


if __name__ == "__main__":
    unittest.main()
