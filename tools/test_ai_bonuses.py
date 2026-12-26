"""CIVVIS with the AI's bonuses in a Single Player game, from the option to the game's word."""
import argparse
import contextlib
import io
import json
import sqlite3
from pathlib import Path
import subprocess
import shutil
import tempfile
import unittest
from unittest import mock
from xml.etree import ElementTree

import ai_bonuses
import civ6_civvis_climb as climb
import civ6_difficulty_schedule
import civ6_ladder
import civ6_play as play
import hotseat_options
from civ6_control import install, restart_handoff

HERE = Path(__file__).resolve().parent


def game(*flags):
    args = play.build_parser().parse_args(["--tag", "bonus-game", "--difficulty", "DIFFICULTY_DEITY", *flags])
    args.rival_mods = play.rival_mods.parse_opponents(args.rival_mods)
    return args


class LevelTest(unittest.TestCase):
    def test_a_level_reads_and_a_wrong_one_is_refused(self):
        self.assertEqual([ai_bonuses.read_level(text) for text in ("0", "4", " 6 ", "Match")], [0, 4, 6, "match"])
        for text in ("7", "-1", "deity", "", "4.0"):
            with self.subTest(text=text), self.assertRaises(argparse.ArgumentTypeError):
                ai_bonuses.read_level(text)
        self.assertEqual(ai_bonuses.read_levels("5,0,6"), [5, 0, 6])
        with self.assertRaises(argparse.ArgumentTypeError):
            ai_bonuses.read_levels("match")

    def test_match_is_what_this_games_computer_players_play_with(self):
        for difficulty, mods, level in (
                ("DIFFICULTY_DEITY", [], 4), ("DIFFICULTY_DEITY", ["rhai-5"], 5),
                ("DIFFICULTY_DEITY", ["rhai-5-fair"], 4), ("DIFFICULTY_KING", ["rhai"], 2),
                # Prince's AI gets its one step of yields; below it the AI gets nothing.
                ("DIFFICULTY_PRINCE", [], 0), ("DIFFICULTY_PRINCE", ["rhai-5"], 1),
                ("DIFFICULTY_WARLORD", [], None), ("DIFFICULTY_WARLORD", ["rhai"], 1)):
            with self.subTest(difficulty=difficulty, mods=mods):
                self.assertEqual(ai_bonuses.seat_level("match", difficulty, mods), level)
        # Raised rivals raise what `match` means, a mod's own step on top.
        self.assertEqual(ai_bonuses.seat_level("match", "DIFFICULTY_DEITY", [], [5]), 5)
        self.assertEqual(ai_bonuses.seat_level("match", "DIFFICULTY_KING", [], [3, 6]), 6)
        self.assertEqual(ai_bonuses.seat_level("match", "DIFFICULTY_KING", ["rhai-5"], [3]), 4)
        self.assertEqual(ai_bonuses.seat_level(4, "DIFFICULTY_DEITY", [], [6]), 4)
        self.assertIsNone(ai_bonuses.seat_level(0, "DIFFICULTY_DEITY"))
        self.assertIsNone(ai_bonuses.seat_level(None, "DIFFICULTY_DEITY"))
        self.assertEqual(ai_bonuses.seat_level(6, "DIFFICULTY_SETTLER"), 6)

    def test_the_scale_is_the_one_the_project_has(self):
        self.assertEqual(ai_bonuses.TOP, hotseat_options.TOP_CHEAT_LEVEL)
        self.assertEqual(len(ai_bonuses.NAMES), ai_bonuses.TOP + 1)
        self.assertEqual(ai_bonuses.DIFFICULTIES, tuple(play.LADDER[play.LADDER.index("DIFFICULTY_PRINCE"):]))
        namespace: dict = {}
        source = (HERE.parent / "beta" / "elo_page.py").read_text()
        table = source[source.index("MOD_CHEAT_LEVELS: dict"):]
        exec(table[:table.index("\n}\n") + 3], namespace)  # noqa: S102 — our own table
        self.assertEqual({mod: {level: levels[level] - (level - 4) for level in levels}
                          for mod, levels in namespace["MOD_CHEAT_LEVELS"].items()},
                         {mod: {level: step for level in range(4, 9)}
                          for mod, step in ai_bonuses.MOD_STEPS.items()})

    def test_match_uses_the_highest_selected_level_and_counts_a_mod_once(self):
        for flags, expected in (
                (["--rival-cheat-level", "5"], 5),
                (["--rival-cheat-level", "0,6,5,0,0"], 6),
                (["--rival-cheat-level", "0"], 4),
                (["--rival-mods", "civvis-ai-fix", "--ai-fix-bonuses", "5"], 5),
                (["--rival-mods", "rhai-5", "--rival-cheat-level", "5"], 6),
                (["--rival-mods", "rhai-5", "--rival-cheat-level", "6"], 6),
                (["--rival-mods", "rhai-5-fair", "--rival-cheat-level", "5"], 5)):
            with self.subTest(flags=flags):
                cfg = play.build_config(game("--cheat-level", "match", *flags))
                self.assertEqual(ai_bonuses.asked(cfg)[0], expected)
                fixed = play.build_config(game("--cheat-level", "3", *flags))
                self.assertEqual(ai_bonuses.asked(fixed)[0], 3)
                off = play.build_config(game("--cheat-level", "0", *flags))
                self.assertNotIn(0, ai_bonuses.asked(off))

    def test_a_computer_player_can_only_be_raised(self):
        self.assertEqual(ai_bonuses.rival_levels([5], "DIFFICULTY_DEITY", 4), {"1": 5, "2": 5, "3": 5})
        self.assertEqual(ai_bonuses.rival_levels([5, 0, 6], "DIFFICULTY_DEITY", 4), {"1": 5, "3": 6})
        self.assertEqual(ai_bonuses.rival_levels([0], "DIFFICULTY_DEITY", 4), {})
        with self.assertRaisesRegex(ValueError, "already has the bonuses of level 4"):
            ai_bonuses.rival_levels([4], "DIFFICULTY_DEITY", 4)
        with self.assertRaisesRegex(ValueError, "one level or 3"):
            ai_bonuses.rival_levels([5, 6], "DIFFICULTY_DEITY", 4)


class GameTest(unittest.TestCase):
    def test_a_game_nobody_asked_it_for_is_as_it_was(self):
        config = play.build_config(game())
        self.assertFalse([key for key in config if "Cheat" in key or "Handicap" in key])
        self.assertFalse([key for key in play.build_config(game("--cheat-level", "0")) if "Cheat" in key])
        with tempfile.TemporaryDirectory() as folder:
            install._write_mod(Path(folder) / "mod", config)
            self.assertFalse(list((Path(folder) / "mod").glob("CivvisHotseatHandicap*")))
            self.assertIsNone(ai_bonuses.mark(Path(folder), config))
            self.assertFalse((Path(folder) / ai_bonuses.MARK).exists())

    def test_single_player_difficulty_runs_open_the_requested_ruleset(self):
        for ruleset in ("RULESET_STANDARD", "RULESET_EXPANSION_1", "RULESET_EXPANSION_2"):
            with self.subTest(ruleset=ruleset), tempfile.TemporaryDirectory() as folder:
                config = play.build_config(game("--ruleset", ruleset, "--civvis-difficulty", "4"))
                target = Path(folder)
                install._write_mod(target, config)
                xml = ElementTree.parse(target / "CivvisControlConfig.xml")
                query = "./Parameters/Update/Where[@ParameterId='Ruleset']/../Set"
                self.assertEqual([row.get("DefaultValue") for row in xml.findall(query)],
                                 [] if ruleset == "RULESET_EXPANSION_2" else [ruleset])
                config["Hotseat"] = True
                source = (install.MOD_SOURCE / "CivvisControlConfig.xml").read_text()
                hotseat = ElementTree.fromstring(install._frontend_defaults_xml(source, config))
                self.assertEqual(hotseat.findall(query), [])

    def test_the_mod_carries_the_script_the_rows_and_the_levels(self):
        config = play.build_config(game("--cheat-level", "match", "--rival-mods", "rhai-5",
                                        "--rival-cheat-level", "5,0,0,0,6"))
        self.assertEqual(config["HotseatAgentCheatLevels"], {"0": 6})
        self.assertEqual(config["HotseatFiraxisCheatLevels"], {"1": 5, "5": 6})
        self.assertEqual(config["HotseatFiraxisBaseLevel"], 4)
        self.assertTrue(config["HotseatAgentCheatNewGame"])
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder)
            install._write_mod(target, config)
            script = (target / "CivvisHotseatHandicap.lua").read_text()
            for line in ("HandicapSinglePlayer = true", "HotseatFiraxisBaseLevel = 4"):
                self.assertIn(line, script.replace('["', "").replace('"]', ""))
            root = ElementTree.parse(target / "CivvisControl.modinfo").getroot()
            listed = {row.text for row in root.findall("./Files/File")}
            self.assertLessEqual({"CivvisHotseatHandicap.lua", "CivvisHotseatHandicap.sql"}, listed)
            actions = root.find("InGameActions")
            self.assertIsNotNone(actions.find("./AddGameplayScripts[@id='CivvisHotseatHandicapScript']"))
            self.assertIsNotNone(actions.find("./UpdateDatabase[@id='CivvisHotseatHandicapModifiers']"))
            self.assertLessEqual({row.text for row in actions.iter("File")}, listed)

    def test_computer_players_the_engine_plays_can_be_raised_too(self):
        """`civ6_solo.py --seats 1,3 -- --rival-cheat-level 5`."""
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder)
            install._write_mod(target, play.build_config(game("--solo-seats", "1,3", "--rival-cheat-level", "5")))
            names = {path.name for path in target.iterdir()}
            self.assertLessEqual({"CivvisControlSolo.lua", "CivvisHotseatHandicap.lua",
                                  "CivvisHotseatHandicap.sql"}, names)

    def test_a_rival_raise_only_falls_back_to_a_known_native_package(self):
        for host in (*ai_bonuses.LOW_DIFFICULTIES, *ai_bonuses.DIFFICULTIES):
            with self.subTest(host=host):
                cfg = play.build_config(game("--difficulty", host, "--players", "2",
                                             "--rival-cheat-level", "5", "--cheat-level", "match"))
                self.assertEqual(ai_bonuses.asked(cfg), {0: 5, 1: 5})
                if host in ai_bonuses.LOW_DIFFICULTIES:
                    self.assertNotIn("HotseatFiraxisBaseLevel", cfg)
                else:
                    self.assertEqual(cfg["HotseatFiraxisBaseLevel"], ai_bonuses.DIFFICULTIES.index(host))

    def test_our_steam_mod_gives_them_by_its_own_setting(self):
        """`--ai-fix-bonuses`: the option a player picks, not the control mod's script."""
        config = play.build_config(game("--rival-mods", "civvis-ai-fix", "--ai-fix-bonuses", "5"))
        self.assertEqual(ai_bonuses.marker(config)["label"], "computer players 1, 2, 3, 4, 5 raised to Lv 9 (Deity+1)")
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder)
            install._write_mod(target, config)
            self.assertFalse(list(target.glob("CivvisHotseatHandicap*")))
            with contextlib.closing(sqlite3.connect(":memory:")) as db:
                db.execute("CREATE TABLE Parameters(ConfigurationGroup, ConfigurationId, DefaultValue)")
                db.execute("INSERT INTO Parameters VALUES('Game', 'CIVVIS_BONUSES', 'difficulty')")
                db.executescript((target / "CivvisBenchBonuses.sql").read_text())
                self.assertEqual(db.execute("SELECT DefaultValue FROM Parameters").fetchone(), ("lv9",))
        for flags in (("--ai-fix-bonuses", "5"),
                      ("--rival-mods", "civvis-ai-fix", "--ai-fix-bonuses", "5", "--rival-cheat-level", "5"),
                      ("--rival-mods", "civvis-ai-fix", "--ai-fix-bonuses", "4")):
            with self.subTest(flags=flags), self.assertRaises(ValueError):
                play.build_config(game(*flags))

    def test_picker_numbers_are_independent_of_the_host_and_the_original_scale(self):
        for host in ("DIFFICULTY_SETTLER", "DIFFICULTY_PRINCE", "DIFFICULTY_DEITY"):
            for picked in range(1, 9):
                flags = ["--difficulty", host, "--rival-mods", "civvis-ai-fix",
                         "--ai-fix-difficulty", str(picked), "--players", "3"]
                config = play.build_config(game(*flags, "--cheat-level", "match"))
                level = picked - 4
                expected = {0: level, 1: level, 2: level}
                self.assertEqual(config["HandicapHumanDifficulty"], picked)
                self.assertEqual(ai_bonuses.asked(config), expected)
                self.assertIn(ai_bonuses.PICKER_NAMES[picked - 1], ai_bonuses.marker(config)["label"])
                self.assertTrue(config["ExportState"])
                alone = play.build_config(game(*flags))
                self.assertNotIn("HotseatAgentCheatLevels", alone)
                report = [{"seat": i, "status": "carried", "level": level} for i in (1, 2)]
                self.assertTrue(ai_bonuses.readback(report, alone)["took"])
                self.assertFalse(ai_bonuses.readback(report[:1], alone)["took"])
                with tempfile.TemporaryDirectory() as folder:
                    target = Path(folder)
                    install._write_mod(target, alone)
                    sql = (target / "CivvisBenchBonuses.sql").read_text()
                    self.assertIn(f"DefaultValue = 'ai{picked}'", sql)
                    self.assertNotIn("GAME_HANDICAP", sql)
        with self.assertRaises(ValueError):
            play.build_config(game("--ai-fix-difficulty", "4"))
        with self.assertRaises(ValueError):
            play.build_config(game("--ai-fix-difficulty", "4", "--rival-mods", "civvis-ai-fix",
                                   "--rival-cheat-level", "5"))
        for flags in (["--ai-fix-difficulty", "0"], ["--ai-fix-difficulty", "9"],
                      ["--ai-fix-difficulty", "8", "--ai-fix-bonuses", "1"]):
            with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                game(*flags)

    def test_original_control_can_play_each_ai_level_even_on_a_low_table(self):
        for n, host in enumerate((*ai_bonuses.LOW_DIFFICULTIES, *ai_bonuses.DIFFICULTIES), 1):
            explicit = play.build_config(game("--difficulty", "DIFFICULTY_SETTLER", "--civvis-difficulty", str(n)))
            match = play.build_config(game("--difficulty", host, "--cheat-level", "match"))
            for config in (explicit, match):
                self.assertEqual(ai_bonuses.asked(config), {0: n - 4})
                self.assertEqual(config["HandicapHumanDifficulty"], n)
                self.assertIn(ai_bonuses.PICKER_NAMES[n - 1], ai_bonuses.marker(config)["label"])
                self.assertTrue(config["ExportState"])
            with tempfile.TemporaryDirectory() as folder:
                target = Path(folder)
                install._write_mod(target, explicit)
                sql = (target / "CivvisHotseatHandicap.sql").read_text()
                for modifier in ("LOW_DIFFICULTY_COMBAT_SCALING", "LOW_DIFFICULTY_UNIT_XP_SCALING",
                                 "BARBARIAN_CAMP_GOLD_SCALING", "LOW_DIFFICULTY_HUMAN_MARTIAL_LAW",
                                 "HIGH_DIFFICULTY_HUMAN_MARTIAL_LAW"):
                    self.assertIn(modifier, sql)
                self.assertFalse((target / "CivvisOpening.sql").exists())
        for flags in (["--civvis-difficulty", "0"], ["--civvis-difficulty", "9"],
                      ["--civvis-difficulty", "6", "--cheat-level", "4"]):
            with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                game(*flags)

    def test_split_verifies_stock_seats_and_can_match_the_stronger_side(self):
        flags = ["--rival-mods", "civvis-ai-fix", "--ai-fix-difficulty", "5", "--players", "5",
                 "--ai-fix-lineup", "split"]
        config = play.build_config(game(*flags, "--cheat-level", "match"))
        self.assertEqual(ai_bonuses.asked(config), {0: 4, 1: 1, 3: 1})
        self.assertEqual(config["AiFixStockBonuses"], {"2": 4, "4": 4})
        report = [{"seat": i, "level": level, "status": "carried"} for i, level in enumerate([4, 1, 4, 1, 4])]
        self.assertTrue(ai_bonuses.readback(report, config)["took"])
        self.assertFalse(ai_bonuses.readback(report[:-1], config)["took"])
        lower = play.build_config(game(*flags, "--difficulty", "DIFFICULTY_PRINCE", "--cheat-level", "match"))
        self.assertEqual(ai_bonuses.asked(lower)[0], 1)
        low = ["--rival-mods", "civvis-ai-fix", "--ai-fix-difficulty", "1",
               "--difficulty", "DIFFICULTY_WARLORD", "--cheat-level", "match"]
        for lineup, expected in (("mixed", 1), ("split", 3)):
            table = play.build_config(game(*low, "--ai-fix-lineup", lineup))
            self.assertEqual(table["HandicapHumanDifficulty"], expected)
            self.assertNotIn("AiFixStockBonuses", table)
        with tempfile.TemporaryDirectory() as folder:
            install._write_mod(Path(folder), config)
            sql = (Path(folder) / "CivvisBenchBonuses.sql").read_text()
            self.assertIn("'split'", sql)
            self.assertIn("'ai5'", sql)
        with self.assertRaises(ValueError):
            play.build_config(game(*flags, "--players", "2"))

    def test_engine_seats_can_take_each_exact_package_beside_stock_opponents(self):
        for host, expected in (("SETTLER", 1), ("WARLORD", 3), ("PRINCE", 4), ("DEITY", 8)):
            for n in range(1, 9):
                flags = ["--difficulty", "DIFFICULTY_" + host, "--players", "5",
                         "--solo-seats", "4,2", "--ai-fix-difficulty", str(n)]
                table = play.build_config(game(*flags, "--cheat-level", "match"))
                self.assertEqual(ai_bonuses.asked(table), {0: max(n, expected) - 4, 2: n - 4, 4: n - 4})
                stock = {"1": expected - 4, "3": expected - 4} if expected >= 4 else {}
                self.assertEqual(table.get("AiFixStockBonuses", {}), stock)
                self.assertIn("players 2, 4 set to", ai_bonuses.marker(table)["label"])
                self.assertNotIn("AiFixBonuses", table)
                self.assertEqual(table["AiFixSeats"], "")
                self.assertTrue(table["HandicapExact"])
                self.assertEqual(table["SoloSeats"], [2, 4])
                logs = [{"seat": k, "status": "carried", "level": v}
                        for k, v in ai_bonuses.asked(table).items()]
                self.assertEqual(ai_bonuses.readback(logs, table)["took"], not stock)
                logs.extend({"seat": int(k), "status": "carried", "level": v} for k, v in stock.items())
                self.assertTrue(ai_bonuses.readback(logs, table)["took"])

    def test_engine_game_writes_one_opening_and_one_bonus_script(self):
        flags = ["--solo-seats", "2,4", "--ai-fix-difficulty", "1"]
        config = play.build_config(game(*flags))
        self.assertEqual(ai_bonuses.asked(config), {2: -3, 4: -3})
        self.assertTrue(config["ExportState"])
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder)
            install._write_mod(target, config)
            doc = ElementTree.parse(target / "CivvisControl.modinfo")
            actions = doc.findall("InGameActions/UpdateDatabase")
            self.assertEqual([(a.findtext("File"), a.findtext("Properties/LoadOrder")) for a in actions
                              if a.findtext("File") in ("CivvisHotseatHandicap.sql", "CivvisOpening.sql")],
                             [("CivvisHotseatHandicap.sql", "100000"), ("CivvisOpening.sql", "100001")])
            self.assertEqual(len(doc.findall("Files/File[.='CivvisOpening.sql']")), 1)
            self.assertEqual((target / "CivvisOpening.sql").read_text(),
                             (HERE / "civ6_control/rivals/CivvisOpening.sql").read_text())
            script = (target / "CivvisHotseatHandicap.lua").read_text()
            for key in ('HandicapExact = true', '["1"] = "stock"', '["2"] = -3', '["3"] = "stock"',
                        '["4"] = -3', '["5"] = "stock"'):
                self.assertIn(key, script)
            self.assertNotIn("BARBARIAN_CAMP_GOLD_SCALING", (target / "CivvisHotseatHandicap.sql").read_text())
            self.assertFalse((target / "CivvisBenchBonuses.sql").exists())
        saved = play.build_config(game(*flags, "--load-save", "earlier.Civ6Save", "--civvis-difficulty", "5"))
        self.assertFalse(saved["HotseatAgentCheatNewGame"])
        self.assertEqual(ai_bonuses.asked(saved), {0: 1, 2: -3, 4: -3})
        all_seats = play.build_config(game(*flags, "--solo-seats", "1,2", "--players", "3",
                                           "--cheat-level", "match"))
        self.assertEqual(ai_bonuses.asked(all_seats), {0: -3, 1: -3, 2: -3})
        self.assertNotIn("AiFixStockBonuses", all_seats)

    def test_unattended_first_meet_with_quick_deals(self):
        # QuickDeals.modinfo gives qd_diplomacyactionview order 99999. In a
        # mixed game a Firaxis rival can meet seat 0 during its own turn.
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder)
            install._write_mod(target, play.build_config(game("--solo-seats", "1,2,3")))
            doc = ElementTree.parse(target / "CivvisControl.modinfo")
            screens = doc.findall("InGameActions/ReplaceUIScript/Properties")
            leader, = [row for row in screens if row.findtext("LuaContext") == "DiplomacyActionView"]
            self.assertEqual(leader.findtext("LuaReplace"), "CivvisControlAutoClose.lua")
            self.assertGreater(int(leader.findtext("LoadOrder", "0")), 99999)
            # The closer wraps the installed Quick Deals screen.
            self.assertIn('include("diplomacyactionview_qd")', (target / "CivvisControlAutoClose.lua").read_text())

    def test_idle_workshop_install_cannot_clear_an_engine_seat(self):
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder)
            config = play.build_config(game("--solo-seats", "2,4", "--ai-fix-difficulty", "8"))
            install._write_mod(target, {**config, "RunTag": "CivvisSoloTest"})
            doc = ElementTree.parse(target / "CivvisControl.modinfo")
            names = [e.text for e in doc.findall("Files/File")]
            self.assertFalse(any(n.startswith("CivvisSolo") for n in names))
            for row in doc.findall("InGameActions/*/File"):
                self.assertIn(row.text, names)
                self.assertTrue((target / row.text).is_file())
            for name in ("CivvisControlSolo", "CivvisControlSoloMark",
                         "CivvisControlSoloAgent2", "CivvisControlSoloAgent4"):
                self.assertIn(name + ".lua", names)
            agent = (target / "CivvisControlSoloAgent2.lua").read_text()
            self.assertIn("CivvisSoloTest-p2", agent, "leave run tags alone")
            self.assertIn("ExposedMembers.CivvisControlSoloOpen", agent)
            self.assertIn("function CivvisSolo.open()", agent, "the adapter table is local to this UI context")
            self.assertTrue(agent.endswith(install.installed_lua((install.MOD_SOURCE / "CivvisControlAgent.lua").read_text())))
            turns = (target / "CivvisControlSolo.lua").read_text()
            sql = (target / "CivvisControlSolo.sql").read_text()
            self.assertIn("GameEvents.CivvisControlSoloPlays.Add", turns)
            self.assertIn("CivvisControlSoloPlays", sql)
            self.assertNotIn("CIVVIS_ENGINE_SEAT", sql)
            self.assertNotIn("X.CivvisSolo", turns)

    def test_never_assign_two_drivers_or_a_nonexistent_seat(self):
        for extra in (["--rival-mods", "civvis-ai-fix"], ["--rival-mods", "rhai-5"],
                      ["--rival-cheat-level", "5"], ["--ai-fix-lineup", "split"],
                      ["--solo-seats", "0,2"], ["--solo-seats", "4"], ["--solo-seats", "x"]):
            with self.subTest(extra=extra), self.assertRaises(ValueError):
                play.build_config(game("--solo-seats", "1", "--players", "4", "--ai-fix-difficulty", "8", *extra))
        with self.assertRaisesRegex(ValueError, "already runs"):
            play.build_config(game("--solo-seats", "1", "--rival-mods", "civvis-ai-fix"))

    def test_reattaching_uses_the_installed_level_and_keeps_the_run_unranked(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            args = game("--attach-running", "--civvis-decides", "--civvis-bin", __file__)
            run = root / args.tag
            run.mkdir()
            installed = play.build_config(game("--civvis-decides", "--cheat-level", "4",
                                               "--orders-db", str(run / "orders.sqlite")))
            events = [{"kind": "seat_bonus", "seat": 0, "level": 4, "status": "carried"},
                      {"kind": "victory", "turn": 20, "won": True}]
            (run / "events.jsonl").write_text("".join(json.dumps(dict(e, run=args.tag)) + "\n" for e in events))
            with (mock.patch.object(play, "RUN_ROOT", root),
                  mock.patch.object(play.modinstall, "installed_config", return_value=installed),
                  mock.patch.object(play.modinstall, "install_dir", return_value=root),
                  mock.patch.object(play.watch, "EventLogBridge"),
                  mock.patch.object(civ6_ladder, "record_summary"),
                  mock.patch.object(civ6_ladder, "publish_run"),
                  contextlib.redirect_stdout(io.StringIO())):
                self.assertEqual(play._attach_running_game(args), 0)
            summary = json.loads((run / "summary.json").read_text())
            self.assertEqual(summary["diagnostic"]["cheat_levels"], {"0": 4})
            self.assertEqual(summary["ai_bonuses"], {"asked": {"0": 4}, "given": {"0": 4}, "took": True})

    def test_a_loaded_save_is_given_nothing_new(self):
        self.assertFalse(play.build_config(game("--cheat-level", "4", "--load-save", "x"))["HotseatAgentCheatNewGame"])

    def test_a_bonus_run_exports_the_board_that_relays_the_grants(self):
        self.assertFalse(play.build_config(game())["ExportState"])
        for flags in (["--cheat-level", "match"], ["--rival-cheat-level", "6"],
                      ["--rival-mods", "civvis-ai-fix", "--ai-fix-bonuses", "5"]):
            with self.subTest(flags=flags):
                self.assertTrue(play.build_config(game(*flags))["ExportState"])

    def test_cannot_reuse_the_previous_workshop_level_on_restart(self):
        def settings(*flags):
            config = play.build_config(game("--rival-mods", "civvis-ai-fix", *flags))
            return restart_handoff.settings_of(config)
        five = settings("--ai-fix-bonuses", "5")
        self.assertNotEqual(settings(), five)
        self.assertNotEqual(settings("--ai-fix-bonuses", "6"), five)

    def test_a_running_game_of_other_bonuses_is_not_restarted_in_place(self):
        plain, given = (restart_handoff.settings_of(play.build_config(game(*flags)))
                        for flags in ((), ("--cheat-level", "4")))
        self.assertNotEqual(plain, given)

    def test_a_bad_level_ends_the_launch_before_the_game(self):
        with contextlib.redirect_stderr(io.StringIO()) as said, self.assertRaises(SystemExit):
            play.main(["--difficulty", "DIFFICULTY_DEITY", "--rival-cheat-level", "3"])
        self.assertIn("already has the bonuses of level 4", said.getvalue())


class OceanStartTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.live = self.root / "live-force-on.txt"
        self.live.write_text("another-treatment,founding-voyage-3\n")
        self.binary = self.root / "civvis_orders"
        self.probe = mock.Mock(return_value=subprocess.CompletedProcess([], 0, "", ""))

    def apply(self, args, config=None):
        if config is None:
            config = play.build_config(args)
        with contextlib.redirect_stdout(io.StringIO()):
            play.apply_opening_voyage(args, config, self.binary, deploy=self.root, run=self.probe)
        command = play.supervised_brain_command(args, self.root, self.root / "orders.sqlite", self.binary)
        return [command[i + 1] for i, word in enumerate(command) if word == "--with"]

    def test_direct_bonus_games_and_loaded_saves_carry_the_live_voyage(self):
        for flags in (["--civvis-difficulty", "1"], ["--cheat-level", "match", "--leader", "random"],
                      ["--rival-mods", "civvis-ai-fix", "--ai-fix-difficulty", "8"],
                      ["--civvis-difficulty", "8", "--load-save", "kupe"]):
            args = game("--civvis-decides", "--civvis-with", "other", *flags)
            self.assertEqual(self.apply(args), ["other", "founding-voyage-3"])
            self.assertEqual(self.apply(args), ["other", "founding-voyage-3"])
            self.assertEqual(play.run_forced(args), ["other", "founding-voyage-3"])
        self.assertEqual(self.probe.call_count, 4)
        attached = game("--civvis-decides", "--attach-running")
        self.assertEqual(self.apply(attached, play.build_config(game("--civvis-difficulty", "5"))),
                         ["founding-voyage-3"])

    def test_operator_choices_control_the_whole_family_and_ordinary_games_stay_unchanged(self):
        for flags in (["--civvis-decides"], ["--civvis-difficulty", "4"],
                      ["--civvis-decides", "--cheat-level", "0"]):
            self.assertEqual(self.apply(game(*flags)), [])
        for tag in ("founding-voyage-2", "founding-voyage-3"):
            for flag in ("--civvis-with", "--civvis-without", "--screen-gene"):
                value = "other," + tag if flag == "--screen-gene" else tag
                args = game("--civvis-decides", "--civvis-difficulty", "8", flag, value)
                self.assertEqual(self.apply(args), [tag] if flag == "--civvis-with" else [])
        self.probe.assert_not_called()

    def test_only_an_available_and_accepted_voyage_is_added(self):
        args = game("--civvis-decides", "--civvis-difficulty", "8")
        self.probe.return_value = subprocess.CompletedProcess(
            [], 2, "", 'civvis-orders: --with treatment "founding-voyage-3" is unknown')
        self.assertEqual(self.apply(args), [])
        self.live.write_text("another-treatment\n")
        self.assertEqual(self.apply(args), [])
        self.live.unlink()
        self.assertEqual(self.apply(args), [])
        self.probe.assert_called_once()


class RecordTest(unittest.TestCase):
    def test_the_game_is_kept_out_of_the_ladder(self):
        config = play.build_config(game("--cheat-level", "4"))
        with tempfile.TemporaryDirectory() as folder:
            marker = ai_bonuses.mark(Path(folder), config)
            self.assertEqual(marker["label"], "our seat with the AI bonuses of Lv 8 (Deity)")
            summary = civ6_ladder.with_diagnostic({"tag": "bonus-game"}, Path(folder) / "summary.json")
            self.assertEqual(summary["diagnostic"]["cheat_levels"], {"0": 4})
            self.assertFalse(civ6_ladder.apply({"attempts": [], "wins": {}}, summary))
            # A mark that is there already stays.
            (Path(folder) / ai_bonuses.MARK).write_text(json.dumps({"label": "first"}))
            ai_bonuses.mark(Path(folder), config)
            self.assertEqual(json.loads((Path(folder) / ai_bonuses.MARK).read_text()), {"label": "first"})

    def test_incomplete_grant_is_not_a_success_even_if_the_level_was_stamped(self):
        config = play.build_config(game("--cheat-level", "4"))
        events = [{"seat": 0, "status": "applied", "level": 4},
                  {"seat": 0, "status": "warriors", "added": 3, "pending": 1}]
        self.assertFalse(ai_bonuses.readback(events, config)["took"])
        self.assertFalse(ai_bonuses.readback(events[:1], config)["took"])
        short = [events[0], {**events[1], "pending": 0}]
        self.assertFalse(ai_bonuses.readback(short, config)["took"])
        events.append({"seat": 0, "status": "warriors", "added": 1, "pending": 0})
        self.assertTrue(ai_bonuses.readback(events, config)["took"])
        events.append({"seat": 0, "status": "failed", "why": "no plot"})
        self.assertFalse(ai_bonuses.readback(events, config)["took"])

    def test_only_observed_founded_cities_count_across_frames(self):
        state = {}
        ai_bonuses.observe_cities(state, {"cities": []})
        self.assertFalse(state)
        for ids in ((7,), (7, 8), (8, 9)):
            cities = [{"id": i, "original_owner": 0} for i in ids]
            cities.append({"id": 10, "original_owner": 1})
            ai_bonuses.observe_cities(state, {"cheat_level": 4, "cities": cities})
        self.assertEqual(state["bonus_cities"], {7, 8, 9})

    def test_the_first_city_must_get_its_civilians_only_once(self):
        config = play.build_config(game("--cheat-level", "4"))
        level = {"seat": 0, "status": "applied", "level": 4}
        start = [level, {"seat": 0, "status": "warriors", "added": 4, "pending": 0}]
        pair = {"seat": 0, "status": "city_units", "city": 1, "settlers": 1, "builders": 1}
        self.assertTrue(ai_bonuses.readback([*start, pair], config, founded=1)["took"])
        for reports in ([], [{**pair, "builders": 0}], [pair, pair], [pair, {**pair, "city": 2}]):
            with self.subTest(reports=reports):
                result = ai_bonuses.readback([*start, *reports], config, founded=1)
                self.assertFalse(result["took"])
                self.assertTrue(result["problems"])
        # A continued game owes no new opening units for cities already built.
        carried = [{**level, "status": "carried"}]
        self.assertTrue(ai_bonuses.readback(carried, config, founded=1)["took"])

    def test_only_the_extra_units_are_due_on_a_computer_seat(self):
        config = play.build_config(game("--rival-cheat-level", "5,0,0,0,0"))
        level = {"seat": 1, "status": "applied", "level": 5, "base": 4}
        start = [level, {"seat": 1, "status": "warriors", "added": 1, "pending": 0}]
        third = {"seat": 1, "status": "city_units", "city": 3, "settlers": 0, "builders": 1}
        self.assertTrue(ai_bonuses.readback([*start, third], config)["took"])
        for bad in ({"settlers": 1}, {"builders": 0}, {"city": 1}):
            self.assertFalse(ai_bonuses.readback([*start, {**third, **bad}], config)["took"])

    def test_a_pending_grant_clears_only_when_its_own_seat_and_city_finish(self):
        # Start at Prince so both seats owe a Settler and Builder for city one.
        config = play.build_config(game("--difficulty", "DIFFICULTY_PRINCE", "--civvis-difficulty", "8",
                                        "--rival-cheat-level", "5,0,0,0,0"))
        pending = {"seat": 0, "city": 1, "status": "city_pending", "settlers": 0, "builders": 1}
        pair = {**pending, "status": "city_units", "settlers": 1}
        save = [{"seat": 0, "status": "carried", "level": 4},
                {"seat": 1, "status": "carried", "level": 5}]
        events = [*save, pending, pending, {**pair, "seat": 1}, {**pair, "city": 2}]
        result = ai_bonuses.readback(events, config)
        self.assertFalse(result["took"])
        self.assertEqual(len(result["problems"]), 1)
        self.assertIn("our seat: city 1 is waiting for room", result["problems"][0])
        self.assertTrue(ai_bonuses.readback([*events, pair], config)["took"])
        self.assertFalse(ai_bonuses.readback([*events, pair, pair], config)["took"])

    def test_only_a_controller_package_replaces_the_human_adjustments(self):
        for flags, controller in [
            (("--cheat-level", "6"), True),
            (("--cheat-level", "match", "--difficulty", "DIFFICULTY_DEITY",
              "--rival-cheat-level", "5"), True),
            (("--cheat-level", "0", "--rival-cheat-level", "5"), False),
            (("--rival-cheat-level", "5"), False),
        ]:
            with self.subTest(flags=flags), tempfile.TemporaryDirectory() as folder:
                install._write_mod(Path(folder), play.build_config(game(*flags)))
                sql = (Path(folder) / "CivvisHotseatHandicap.sql").read_text()
                self.assertEqual("BARBARIAN_CAMP_GOLD_SCALING" in sql, controller)

    def test_readback_rejects_conflicting_stamps_or_incomplete_effects(self):
        for difficulty, count in ((1, 0), (4, 7)):
            config = play.build_config(game("--civvis-difficulty", str(difficulty)))
            row = dict(seat=0, level=difficulty - 4, status="applied", attachments=count)
            self.assertTrue(ai_bonuses.readback([row], config)["took"])
            for events in ([row, row], [dict(row, attachments=6)],
                           [dict(row, level=1, status="carried"), row]):
                self.assertFalse(ai_bonuses.readback(events, config)["took"])

    def test_a_wrong_base_cannot_make_the_reported_warriors_add_up(self):
        # A Deity game owes four Warriors from an exact Deity choice, but
        # only two on top of the game's own four for an increase to Lv 10.
        for flags, level, base, wrong in (
            (("--rival-mods", "civvis-ai-fix", "--ai-fix-difficulty", "8"), 4, None, 4),
            (("--solo-seats", "1", "--ai-fix-difficulty", "8"), 4, None, 4),
            (("--rival-mods", "civvis-ai-fix", "--ai-fix-bonuses", "6"), 6, 4, None),
            (("--rival-cheat-level", "6"), 6, 4, 3),
            # Prince already pays one step of yields even with zero extra Warriors.
            (("--difficulty", "DIFFICULTY_PRINCE", "--rival-cheat-level", "6"), 6, 0, None),
            (("--difficulty", "DIFFICULTY_SETTLER", "--rival-cheat-level", "6"), 6, None, 0),
        ):
            with self.subTest(flags=flags):
                config = play.build_config(game("--players", "2", *flags))
                for reported in (base, wrong):
                    effects = dict(seat=1, level=level, status="applied", attachments=7)
                    if reported is not None:
                        effects["base"] = reported
                    count = level - (reported or 0)
                    units = dict(seat=1, status="warriors", added=count, pending=0)
                    result = ai_bonuses.readback([effects, units], config)
                    self.assertEqual(result["took"], reported == base, result)

    def test_boost_effects_follow_the_ruleset(self):
        for ruleset, expected in (("RULESET_STANDARD", 9), ("RULESET_EXPANSION_1", 7),
                                  ("RULESET_EXPANSION_2", 7)):
            config = play.build_config(game("--ruleset", ruleset, "--civvis-difficulty", "4"))
            for count in (7, 8, 9):
                with self.subTest(ruleset=ruleset, count=count):
                    report = dict(seat=0, level=0, status="applied", attachments=count)
                    self.assertEqual(ai_bonuses.readback([report], config)["took"], count == expected)

    def test_optional_modifiers_can_differ_for_other_mods_and_older_settings(self):
        config = play.build_config(game("--civvis-difficulty", "4"))
        report = dict(seat=0, level=0, status="applied", attachments=8)
        self.assertTrue(ai_bonuses.readback([report], dict(config, RivalMods=["rhai"]))["took"])
        config.pop("RuleSet")
        self.assertTrue(ai_bonuses.readback([report], config)["took"])
        self.assertFalse(ai_bonuses.readback([dict(report, attachments=6)], config)["took"])

    def test_a_second_grant_proves_the_first_city_was_founded(self):
        config = play.build_config(game("--players", "2", "--rival-mods", "civvis-ai-fix",
                                        "--ai-fix-difficulty", "8"))
        start = [dict(seat=1, level=4, status="applied", attachments=7),
                 dict(seat=1, status="warriors", added=4, pending=0)]
        second = dict(seat=1, status="city_units", city=2, settlers=1, builders=1)
        self.assertFalse(ai_bonuses.readback([*start, second], config)["took"])
        both = [*start, second, dict(second, city=1)]
        self.assertTrue(ai_bonuses.readback(both, config)["took"])
        for extra in (dict(second, seat=0), dict(start[1], seat=0)):
            self.assertFalse(ai_bonuses.readback([*both, extra], config)["took"])
        self.assertTrue(ai_bonuses.readback([dict(seat=1, level=4, status="carried"), second],
                                            config)["took"])

    def test_a_different_reload_request_reports_the_saved_level_and_its_own_grants(self):
        for saved, requested in ((4, -3), (-1, 4), (0, 1)):
            config = play.build_config(game("--civvis-difficulty", str(requested + 4)))
            reports = [dict(seat=0, status="kept", saved=saved, requested=requested)]
            if saved == 4:
                reports.extend([dict(seat=0, status="warriors", added=1, pending=0),
                                dict(seat=0, status="city_units", city=2, settlers=1, builders=1)])
            result = ai_bonuses.readback(reports, config)
            self.assertFalse(result["took"])
            self.assertEqual(result["given"], {"0": saved})
            self.assertEqual(result["asked"], {"0": requested})
            self.assertEqual(len(result["problems"]), 1)
            self.assertIn(f"kept Lv {saved + 4}", result["problems"][0])
            self.assertIn(f"requested Lv {requested + 4}", result["problems"][0])

    def test_equal_difficulty_still_checks_the_saved_lineup(self):
        flags = ("--players", "3", "--rival-mods", "civvis-ai-fix", "--ai-fix-difficulty", "8")
        for lineup in ("mixed", "split"):
            config = play.build_config(game(*flags, "--ai-fix-lineup", lineup))
            for status in ("applied", "carried"):
                with self.subTest(lineup=lineup, status=status):
                    reports = [dict(seat=seat, status=status, level=4) for seat in (1, 2)]
                    if status == "applied":
                        reports.extend(dict(seat=seat, status="warriors", added=4, pending=0) for seat in (1, 2))
                    # Older versions have level-only reports.
                    self.assertTrue(ai_bonuses.readback(reports, config)["took"])
                    reports[0]["stock"] = False
                    reports[1]["stock"] = lineup == "split"
                    self.assertTrue(ai_bonuses.readback(reports, config)["took"])
                    reports[1]["stock"] = lineup != "split"
                    result = ai_bonuses.readback(reports, config)
                    self.assertFalse(result["took"])
                    self.assertIn("seat 2", result["problems"][0])
                    self.assertEqual(result.get("firaxis", {}), {"2": 4} if lineup == "mixed" else {})
                    self.assertEqual(config.get("AiFixStockBonuses", {}), {"2": 4} if lineup == "split" else {})

    def test_reload_checks_the_units_it_sees_without_requiring_the_opening_again(self):
        # At turn four the human and restored Deity seats had already
        # founded their capitals. Only their second grants came after reload.
        config = play.build_config(game("--players", "3", "--rival-mods", "civvis-ai-fix",
                                        "--ai-fix-lineup", "split", "--ai-fix-difficulty", "5",
                                        "--cheat-level", "match"))
        saved = [dict(seat=seat, level=level, status="carried")
                 for seat, level in enumerate((4, 1, 4))]
        second = dict(status="city_units", city=2, settlers=1, builders=1)
        self.assertTrue(ai_bonuses.readback(saved, config, founded=2)["took"])
        for seat in (0, 2):
            grant = dict(second, seat=seat)
            # A city founded before the save may since have fallen.
            self.assertTrue(ai_bonuses.readback([*saved, grant], config, founded=1)["took"])
            for wrong in (dict(grant, settlers=3), dict(grant, builders=0),
                          dict(grant, city=3), dict(grant, city=3, settlers=0, builders=0)):
                with self.subTest(wrong=wrong):
                    self.assertFalse(ai_bonuses.readback([*saved, wrong], config)["took"])
        warriors = dict(status="warriors", seat=1, added=1, pending=0)
        self.assertTrue(ai_bonuses.readback([*saved, warriors], config)["took"])
        self.assertFalse(ai_bonuses.readback([*saved, warriors, warriors], config)["took"])
        offset = dict(warriors, added=-1)
        self.assertFalse(ai_bonuses.readback([*saved, warriors, offset, warriors], config)["took"])

    def test_reload_of_an_increase_checks_only_the_extra_units(self):
        config = play.build_config(game("--players", "2", "--rival-mods", "civvis-ai-fix",
                                        "--ai-fix-bonuses", "6"))
        saved = dict(status="carried", seat=1, level=6)
        last = dict(status="city_units", seat=1, city=3, settlers=1, builders=1)
        retry = dict(status="warriors", seat=1, added=1, pending=0)
        self.assertTrue(ai_bonuses.readback([saved, last, retry], config)["took"])
        # Deity already provided the first two cities and four Warriors.
        for extra in (dict(last, city=2), dict(retry, added=3)):
            self.assertFalse(ai_bonuses.readback([saved, extra], config)["took"])

    def test_the_summary_says_what_the_game_took(self):
        config = play.build_config(game("--cheat-level", "4", "--rival-cheat-level", "5,0,0,0,0"))
        heard = [{"seat": -1, "status": "loaded"},
                 {"seat": 0, "status": "applied", "level": 4, "attachments": 7},
                 {"seat": 0, "status": "warriors", "added": 4, "pending": 0}]
        self.assertEqual(ai_bonuses.readback(heard, config),
                         {"asked": {"0": 4, "1": 5}, "given": {"0": 4}, "took": False})
        heard.append({"seat": 1, "status": "applied", "level": 5, "base": 4, "attachments": 7})
        self.assertFalse(ai_bonuses.readback(heard, config)["took"])
        heard.append({"seat": 1, "status": "warriors", "added": 1, "pending": 0})
        self.assertTrue(ai_bonuses.readback(heard, config)["took"])
        self.assertEqual(ai_bonuses.said(heard[-2]),
                         "computer player 1: AI bonuses of Lv 9 (Deity+1) given (7 effects, past its own level 4)")
        refused = {"seat": 1, "status": "refused", "level": 5, "why": "not an Ancient Era start"}
        self.assertIn("not an Ancient Era start", ai_bonuses.readback([refused], config)["problems"][0])
        self.assertIsNone(ai_bonuses.readback([], play.build_config(game())))


class ClimbTest(unittest.TestCase):
    def test_the_policy_names_the_level_and_every_reload_keeps_it(self):
        self.assertEqual([ai_bonuses.policy_level(value) for value in (None, "", "4", "match")], [0, 0, 4, "match"])
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(ai_bonuses.policy_level("deity"), 0)

    def test_a_game_with_bonuses_is_not_named_like_a_ranked_one(self):
        from test_civ6_civvis_climb import batch_of  # noqa: PLC0415
        for flags, named in (((), "civvis-t11-now"), (("--cheat-level", "match"), "civvis-bonus-now")):
            batch = batch_of("--difficulty", "DIFFICULTY_DEITY", *flags)
            batch.block_prefix, batch.difficulty_blocks = "civvis-t11-", mock.Mock()
            with self.subTest(flags=flags), contextlib.redirect_stdout(io.StringIO()), \
                    mock.patch.multiple(climb, stamp=lambda: "now", start_ladder_backfill=mock.Mock()), \
                    mock.patch.multiple(batch, checked_revision=lambda: "r", freeze_decider=Path,
                                        reserve_slot=mock.Mock(return_value={})):
                self.assertEqual(batch.next_attempt().tag, named)
                # Its place in the schedule is asked for by the schedule's own name.
                batch.reserve_slot.assert_called_once_with("civvis-t11-now")

    def test_a_game_with_bonuses_spends_neither_a_ledger_row_nor_a_difficulty_slot(self):
        from test_civ6_civvis_climb import batch_of  # noqa: PLC0415
        for flags, counted in (((), 1), (("--cheat-level", "4"), 0)):
            with self.subTest(flags=flags), tempfile.TemporaryDirectory() as folder:
                root, batch = Path(folder), batch_of(*flags)
                batch.difficulty_blocks = mock.Mock()
                attempt = climb.Attempt(batch.args, root, "game", Path("bin"), code_rev="r", lane_dealt="science")
                (root / "game").mkdir()
                with mock.patch.multiple(climb, RUN_ROOT=root, LEDGER=root / "ledger.jsonl"), \
                        contextlib.redirect_stdout(io.StringIO()):
                    batch.count(attempt, {"last_turn": 9})
                self.assertEqual((root / "ledger.jsonl").exists(), bool(counted))
                self.assertEqual(batch.difficulty_blocks.settle.call_count, counted)

    def test_the_loop_passes_the_level_on_and_keeps_the_game_out_of_its_ledger(self):
        from test_civ6_civvis_climb import BatchRefreshSecondsTests as Loop  # noqa: PLC0415
        words = {level: climb.play_command(Loop._play_args(cheat_level=level), "t", Path("o.sqlite"), Path("bin"))
                 for level in (None, 0, 4, "match")}
        self.assertNotIn("--cheat-level", words[None] + words[0])
        self.assertEqual([words[level][words[level].index("--cheat-level") + 1] for level in (4, "match")],
                         ["4", "match"])
        seat = argparse.Namespace(cheat_level="match", difficulty="DIFFICULTY_DEITY", rival_mods=["rhai-5"])
        self.assertEqual(ai_bonuses.marker(ai_bonuses.config(seat, 0)),
                         {"kind": "ai_bonuses", "label": "our seat with the AI bonuses of Lv 9 (Deity+1)",
                          "cheat_levels": {"0": 5}})
        # Nor does it fill its place in the difficulty schedule, by either reading.
        with mock.patch.object(civ6_difficulty_schedule, "_native_seat", return_value=True):
            won = {"seat": {}, "outcome": {"ctx": "agent", "run": "t", "kind": "victory", "won": True,
                                           "turns_played": 9, "victory_type": "VICTORY_CULTURE"}}
            self.assertTrue(civ6_difficulty_schedule._native_result(won, "t", {}))
            self.assertFalse(civ6_difficulty_schedule._native_result({**won, "diagnostic": {"label": "x"}}, "t", {}))
        seat.cheat_level = 0
        self.assertIsNone(ai_bonuses.marker(ai_bonuses.config(seat, 0)))


@unittest.skipUnless(shutil.which("lua5.1") or shutil.which("lua"), "no Lua here")
class ScriptTest(unittest.TestCase):
    def test_an_unreadable_low_row_waits_for_the_real_difficulty(self):
        # A requested low difficulty is no proof that the game gave the
        # rival nothing. Check the actual installed script on the first turn.
        cfg = play.build_config(game("--difficulty", "DIFFICULTY_SETTLER", "--players", "2",
                                     "--rival-cheat-level", "1"))
        with tempfile.TemporaryDirectory() as folder:
            install._write_mod(Path(folder), cfg)
            done = subprocess.run([shutil.which("lua5.1") or shutil.which("lua"), "-"], cwd=folder,
                                  capture_output=True, text=True, input="""
local turn, attached, saved = nil, {}, {}
GameEvents = { PlayerTurnStarted = { Add = function(fn) turn = fn end } }
Game = { GetCurrentGameTurn = function() return 1 end }
GameConfiguration = { GetStartTurn = function() return 1 end, GetStartEra = function() return 0 end }
GameInfo = { Eras = { [0] = { EraType = "ERA_ANCIENT" } },
    Modifiers = setmetatable({}, { __index = function() return true end }),
    Difficulties = { [1] = { DifficultyType = "DIFFICULTY_SETTLER" } } }
ExposedMembers = {}
Players = { [1] = {
    IsHuman = function() return false end, GetStartingPlot = function() return nil end,
    GetCities = function() return { GetCapitalCity = function() return nil end } end,
    GetProperty = function(_, key) return saved[key] end,
    SetProperty = function(_, key, value) saved[key] = value end,
    AttachModifierByID = function(_, id) attached[#attached + 1] = id end,
} }
dofile("CivvisHotseatHandicap.lua")
turn(1)
local reports = ExposedMembers.CivvisHandicapReports
assert(reports[#reports].status == "refused" and reports[#reports].why:find("Difficulty"))
assert(#attached == 0 and next(saved) == nil)
PlayerConfigurations = { [1] = { GetHandicapTypeID = function() return 1 end } }
local first = #reports + 1
turn(1)
turn(1)
assert(reports[first].status == "applied")
assert(reports[#reports].status == "warriors" and reports[#reports].pending == 1)
assert(#attached == 9 and attached[1] == "CIVVIS_HANDICAP_1_HIGH_DIFFICULTY_SCIENCE_SCALING")
""")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)

    def test_the_script_in_a_single_player_game(self):
        done = subprocess.run([shutil.which("lua5.1") or shutil.which("lua"),
                               "tools/civ6_control/mod/single_player_bonus_test.lua"],
                              cwd=HERE.parent, capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)


if __name__ == "__main__":
    unittest.main()
