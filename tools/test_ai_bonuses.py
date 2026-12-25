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
            self.assertLessEqual({"CivvisSolo.lua", "CivvisHotseatHandicap.lua", "CivvisHotseatHandicap.sql"}, names)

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

    def test_a_loaded_save_is_given_nothing_new(self):
        self.assertFalse(play.build_config(game("--cheat-level", "4", "--load-save", "x"))["HotseatAgentCheatNewGame"])

    def test_a_running_game_of_other_bonuses_is_not_restarted_in_place(self):
        plain, given = (restart_handoff.settings_of(play.build_config(game(*flags)))
                        for flags in ((), ("--cheat-level", "4")))
        self.assertNotEqual(plain, given)

    def test_a_bad_level_ends_the_launch_before_the_game(self):
        with contextlib.redirect_stderr(io.StringIO()) as said, self.assertRaises(SystemExit):
            play.main(["--difficulty", "DIFFICULTY_DEITY", "--rival-cheat-level", "3"])
        self.assertIn("already has the bonuses of level 4", said.getvalue())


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

    def test_the_summary_says_what_the_game_took(self):
        config = play.build_config(game("--cheat-level", "4", "--rival-cheat-level", "5,0,0,0,0"))
        heard = [{"seat": -1, "status": "loaded"},
                 {"seat": 0, "status": "applied", "level": 4, "attachments": 9},
                 {"seat": 0, "status": "warriors", "added": 4, "pending": 0}]
        self.assertEqual(ai_bonuses.readback(heard, config),
                         {"asked": {"0": 4, "1": 5}, "given": {"0": 4}, "took": False})
        heard.append({"seat": 1, "status": "applied", "level": 5, "base": 4, "attachments": 8})
        self.assertTrue(ai_bonuses.readback(heard, config)["took"])
        self.assertEqual(ai_bonuses.said(heard[-1]),
                         "computer player 1: AI bonuses of Lv 9 (Deity+1) given (8 effects, past its own level 4)")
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
    def test_the_script_in_a_single_player_game(self):
        done = subprocess.run([shutil.which("lua5.1") or shutil.which("lua"),
                               "tools/civ6_control/mod/single_player_bonus_test.lua"],
                              cwd=HERE.parent, capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)


if __name__ == "__main__":
    unittest.main()
