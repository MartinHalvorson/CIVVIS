"""civ6_solo.py: the CIVVIS engine as a Single Player game's computer rivals."""

from __future__ import annotations

import gzip
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_solo as solo  # noqa: E402

MOD = HERE / "civ6_control" / "mod"


class Command(unittest.TestCase):
    def command(self, *argv: str) -> list[str]:
        args = solo.parser().parse_args(list(argv))
        return solo.play_command(args, "solo-t", Path("/runs/solo-t/orders.sqlite"))

    def test_the_rivals_seats_and_their_settings_reach_the_game(self) -> None:
        command = self.command("--seats", "1,3", "--max-turns", "40")
        self.assertEqual(command[command.index("--solo-seats") + 1], "1,3")
        self.assertEqual(command[command.index("--solo-settings") + 1], "/runs/solo-t/solo-settings.json")
        self.assertEqual(command[command.index("--max-turns") + 1], "40")
        self.assertEqual(command[command.index("--difficulty") + 1], "DIFFICULTY_DEITY")

    def test_seat_zero_has_no_engine_unless_asked(self) -> None:
        self.assertNotIn("--civvis-decides", self.command())
        with tempfile.NamedTemporaryFile() as binary:
            command = self.command("--seat0-engine", "--bin", binary.name)
            args = solo.parser().parse_args(["--seat0-engine", "--bin", binary.name])
            armed = solo.play_command(args, "solo-t", Path("/runs/solo-t/orders.sqlite"), ["a-rule", "b-rule"])
        self.assertIn("--civvis-decides", command)
        self.assertEqual(armed[len(command):], ["--civvis-with", "a-rule", "--civvis-with", "b-rule"],
                         "it plays by the rivals' own rules")

    def test_exact_levels_reach_just_the_requested_seats(self) -> None:
        self.assertNotIn("--ai-fix-difficulty", self.command())
        command = self.command("--seats", "2,4", "--ai-fix-difficulty", "1", "--", "--civvis-difficulty", "8")
        args = solo.play.build_parser().parse_args(command[2:])
        self.assertEqual((args.solo_seats, args.ai_fix_difficulty, args.civvis_difficulty), ("2,4", 1, 8))
        self.assertIsNone(args.rival_mods)
        for flags in (["--seats", "1,3", "--", "--players", "3"],
                      ["--person", "--ai-fix-difficulty", "5"], ["--ai-fix-difficulty", "9"],
                      ["--person", "--", "--ai-fix-difficulty=5"],
                      ["--ai-fix-difficulty", "3", "--", "--ai-fix-difficulty", "8"],
                      ["--seats", "1", "--", "--solo-seats", "3"],
                      ["--seats", "1", "--", "--rival-mods", "civvis-ai-fix"]):
            with self.subTest(flags=flags), mock.patch("sys.stderr"), self.assertRaises(SystemExit) as error:
                solo.main(flags)
            self.assertEqual(error.exception.code, 2)

    def test_level_alone_is_not_proof_the_engine_played_that_seat(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder) / "game"
            for seat in range(1, 6):
                name = f"game-p{seat}"
                events = root / name / "events.jsonl"
                events.parent.mkdir(parents=True)
                events.write_text("partial line\n" + json.dumps(
                    {"run": name, "kind": "state", "turn": 8, "bonus_difficulty": 1 if seat == 2 else 8}
                ) + "\n" + json.dumps(
                    {"run": "old" if seat == 3 else name, "kind": "orders", "turn": 8,
                     "source": "other" if seat == 4 else "civvis", "applied": 0 if seat == 5 else 2}
                ) + "\n")
            check = solo.engine_readback(root, dict.fromkeys(range(1, 7), 0), 8)
            self.assertEqual(check["unverified"], ["2", "3", "4", "5", "6"])
            self.assertEqual(check["seats"]["1"], {"difficulty": 8, "first_order_turn": 8})
            self.assertEqual(check["seats"]["2"], {"difficulty": 1})
            self.assertEqual(check["seats"]["6"], {})
            offset = (root / "game-p1" / "events.jsonl").stat().st_size
            self.assertEqual(solo.engine_readback(root, {1: offset}, 8)["unverified"], ["1"])

    def test_a_persons_own_game_names_no_seats_of_ai_fix(self) -> None:
        # AI fix plays no seat such a list leaves out (rivals/Observe.lua), and an empty one
        # would keep it from going on when the program stops.
        ours = solo.persons_own({"AiFixSeats": "", "AiFixTrial": True, "Difficulty": "DIFFICULTY_DEITY", "PollMs": 20})
        self.assertEqual({key for key, value in ours.items() if value is not None}, {"PollMs", "VictoriesOff"})

    def test_choose_ai_names_the_goal_and_the_command_line_the_other_ones(self) -> None:
        def lane(lineup: str, *victory: str) -> str:
            with mock.patch.object(solo.hotseat, "Brains") as brains:
                table = solo.Table(Path("/r"), "t", Path("/r/o.sqlite"), Path("/b"), [], {}, mock.Mock(), *victory)
                table.seat({"seats": [1, 3], "lineup": lineup, "turn": 1}, mock.Mock())
            return brains.call_args.args[5]
        self.assertEqual([lane("moonshot"), lane("split", "science"), lane("holy", "science")],
                         ["science", "science", "religious"])
        self.assertEqual(sorted(lane("split").values()), ["culture", "science"])

    def test_the_rivals_share_the_races_out(self) -> None:
        def goals(seats, **event):
            return sorted(solo.share_out(list(seats), {"seed": "7", **event}).values())
        self.assertEqual(goals(range(1, 6)), ["culture", "diplomatic", "domination", "religious", "science"],
                         "five rivals, five victories")
        self.assertEqual(goals(range(1, 8)), ["culture", "diplomatic", "domination", "religious", *["science"] * 3],
                         "two Culture seats hold each other up")
        self.assertNotIn("domination", goals(range(1, 5)), "it comes once every race is run")
        self.assertEqual(goals([1, 2]), ["culture", "religious"])
        self.assertEqual(goals([1]), ["civvis"], "alone it takes the race that one seat wins most often")
        self.assertEqual(goals([1, 3, 5], lineup="split"), ["culture", "diplomatic", "science"],
                         "Firaxis' own players found religions of their own")
        self.assertEqual(goals(range(1, 6), open=["technology", "religious"]),
                         ["religious", "science", "science", "science", "science"])
        self.assertEqual(goals([1, 2, 3], open=["technology", "conquest"]), ["domination", "science", "science"])
        self.assertEqual(goals(range(1, 4), open=[]), ["civvis"] * 3)

    def test_the_goals_change_with_the_game_and_not_with_a_reload(self) -> None:
        deals = [tuple(solo.share_out([5, 1, 2, 3, 4], {"seed": str(seed)}).values()) for seed in range(40)]
        self.assertGreater(len(set(deals)), 15)
        self.assertEqual(solo.share_out([1, 2, 3, 4, 5], {"seed": "3", "turn": 90}),
                         solo.share_out([5, 4, 3, 2, 1], {"seed": "3", "turn": 1}))

    def test_a_rival_barred_from_prophets_never_races_for_a_religion(self) -> None:
        for seed in range(40):
            goals = solo.share_out([1, 2, 3, 4], {"seed": str(seed), "no_religion": [2]})
            self.assertNotEqual(goals[2], "religious")
            self.assertIn("religious", goals.values())
        self.assertNotIn("religious", solo.share_out([1, 2], {"seed": "1", "no_religion": [1, 2]}).values())

    def test_culture_leaves_the_only_possible_founder_free(self) -> None:
        for seed in range(40):
            event = {"seed": str(seed), "no_religion": [2]}
            self.assertEqual(solo.share_out([1, 2], event), {1: "religious", 2: "culture"})
            self.assertEqual(solo.share_out([2, 1], event), {1: "religious", 2: "culture"})
            self.assertEqual(solo.share_out([2, 4, 1], dict(event, no_religion=[1, 2]))[4], "religious")
            # Neither a mixed table with Firaxis nor a closed victory reserves a founder.
            split = solo.share_out([1, 2], dict(event, lineup="split"))
            self.assertEqual(split, solo.share_out([1, 2], dict(event, lineup="split", no_religion=[])))
            closed = dict(event, open=["culture", "technology"])
            self.assertEqual(solo.share_out([1, 2], closed), solo.share_out([1, 2], dict(closed, no_religion=[])))

    def test_further_arguments_go_to_the_game(self) -> None:
        self.assertEqual(self.command("--seats", "1", "--", "--speed", "x")[-2:], ["--speed", "x"])

    def test_a_missing_engine_is_an_error(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            here, solo.HERE = solo.HERE, Path(folder) / "tools"
            try:
                with self.assertRaises(SystemExit):
                    solo.engine(Path(folder) / "none")
            finally:
                solo.HERE = here


class InPlace(unittest.TestCase):
    """Civ VI looks for mods only as it starts, so a game that is open needs a restart
    exactly when its folder changed."""

    def setUp(self) -> None:
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        self.root = Path(self.scratch.name)
        for target, name, value in ((solo.env, "scanned_user_mods_dir", lambda: self.root / "Mods"),
                                    (solo, "subscriptions", lambda: self.root / "steam")):
            patch = mock.patch.object(target, name, value)
            patch.start()
            self.addCleanup(patch.stop)

    def test_only_a_changed_folder_needs_a_restart(self) -> None:
        said: list[str] = []
        folder, changed = solo.mod_in_place(said.append)
        self.assertEqual((folder.name, changed), ("CivvisSinglePlayer", True))
        self.assertEqual(solo.mod_in_place(said.append), (folder, False))
        (folder / "CivvisSolo.lua").write_text("-- an older version")
        self.assertEqual(solo.mod_in_place(said.append), (folder, True))

    def test_an_ai_fix_that_carries_them_plays_alone(self) -> None:
        for folder in ("steam/3859997201", "Mods/CivvisAiFix"):
            with self.subTest(folder=folder):
                own, _changed = solo.mod_in_place(lambda _line: None)
                item = self.root / folder
                item.mkdir(parents=True)
                (item / f"{solo.solo.BODY}.lua").write_text("-- the item's own")
                self.assertEqual(solo.mod_in_place(lambda _line: None), (item, True))
                self.assertFalse(own.exists(), "two copies would open each turn twice")
                self.assertEqual(solo.mod_in_place(lambda _line: None), (item, False))
                shutil.rmtree(item)


class Said(unittest.TestCase):
    def test_the_window_reads_the_game_and_its_turn(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            status = solo.Status(Path(folder))
            def now() -> dict:
                return json.loads((Path(folder) / solo.STATUS).read_text())
            status.say(phase="ready", seats=[], turn=None)
            status.hear({"turn": 4})
            self.assertIsNone(now()["turn"], "no game is loaded")
            status.say(phase="playing", seats=[1, 2], turn=30)
            for turn in (31, 30, None):
                status.hear({"turn": turn})
            self.assertEqual((now()["phase"], now()["turn"]), ("playing", 31))
            status.say(phase="playing", seats=[1, 2], turn=12)
            self.assertEqual(now()["turn"], 12, "an earlier save was loaded")


class Sessions(unittest.TestCase):
    """What a player's sessions leave on their disk."""

    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)

    def session(self, name: str, *, players: bool = True) -> Path:
        run_dir = self.root / name
        (run_dir / f"{name}-p1").mkdir(parents=True)
        for journal, text in (("events.jsonl", name), ("events.session-2.jsonl", "a"), (f"{name}-p1/events.jsonl", "")):
            (run_dir / journal).write_text(text)
        (run_dir / solo.hotseat.ORDERS_NAME).write_text("the engine")
        if players:
            (run_dir / solo.SESSION).touch()
        return run_dir

    def test_the_newest_stay_packed_and_the_others_go(self) -> None:
        # The window's own sessions are called after Hot Seat; the time in the name counts.
        names = [f"{'single' if day % 2 else 'hotseat'}-202612{day:02}T101010Z" for day in range(10, 18)]
        runs = [self.session(name) for name in names]
        ours = self.session("single-20261201T101010Z", players=False)
        solo.tidy(self.root, runs[-1])
        self.assertEqual([run.name for run in runs if run.is_dir()], names[-1 - solo.SESSIONS_KEPT:])
        kept = runs[-2]
        self.assertFalse((kept / "events.jsonl").exists())
        with gzip.open(kept / "events.jsonl.gz", "rt") as packed:
            self.assertEqual(packed.read(), kept.name)
        self.assertTrue((kept / "events.session-2.jsonl.gz").is_file())
        self.assertFalse((kept / solo.hotseat.ORDERS_NAME).exists())
        self.assertEqual(list(kept.rglob("*.tmp")), [])
        for untouched in (runs[-1], ours):
            self.assertEqual((untouched / "events.jsonl").read_text(), untouched.name)
            self.assertTrue((untouched / solo.hotseat.ORDERS_NAME).is_file())

    def test_a_log_that_cannot_be_packed_is_still_there(self) -> None:
        run_dir = self.session("single-20261210T101010Z")
        with mock.patch.object(solo.shutil, "copyfileobj", side_effect=OSError("disk full")):
            solo.tidy(self.root, self.root / "now")
        self.assertEqual((run_dir / "events.jsonl").read_text(), run_dir.name)
        self.assertFalse((run_dir / "events.jsonl.gz").exists())
        solo.tidy(self.root, self.root / "now")
        self.assertTrue((run_dir / "events.jsonl.gz").is_file(), "the next session tries again")

    def test_only_a_players_own_session_is_tidied_later(self) -> None:
        for packaged, tag, marked in ((True, "single-20261224T101010Z", True), (True, "hotseat-20261224T101010Z", True),
                                      (True, "my-check", False), (False, "single-20261224T111111Z", False)):
            with self.subTest(tag=tag, packaged=packaged), mock.patch.object(solo.hotseat, "RUN_ROOT", self.root), \
                    mock.patch.object(solo.hotseat, "FROZEN", packaged), \
                    mock.patch.object(solo.gamelock, "acquire", return_value=True), \
                    mock.patch.object(solo.gamelock, "release"), \
                    mock.patch.object(solo, "engine", side_effect=SystemExit("no engine here")), \
                    mock.patch.object(solo.threading, "Thread") as thread, mock.patch.object(solo.signal, "signal"), \
                    mock.patch("builtins.print"):
                with self.assertRaises(SystemExit):
                    solo.main(["--person", "--tag", tag])
                self.assertEqual((self.root / tag / solo.SESSION).is_file(), marked)
                self.assertEqual([call.kwargs for call in thread.call_args_list],
                                 [{"target": solo.tidy, "args": (self.root, self.root / tag), "daemon": True}] * marked)

    def test_a_program_the_game_started_twice_leaves_nothing(self) -> None:
        with mock.patch.object(solo.hotseat, "RUN_ROOT", self.root), \
                mock.patch.object(solo.env, "game_pids", return_value=[1]), \
                mock.patch.object(solo.gamelock, "acquire", return_value=False), \
                mock.patch.object(solo.gamelock, "foreign_run", return_value="the window's"), \
                mock.patch("builtins.print"):
            self.assertEqual(solo.main(["--person", "--with-game", "--from-game"]), 6)
            self.assertEqual(list(self.root.iterdir()), [])
            self.assertEqual(solo.main(["--person", "--with-game", "--from-game", "--tag", "mine"]), 6)
            self.assertEqual(solo.main(["--person", "--with-game"]), 6)
        self.assertEqual(len(list(self.root.glob("*/hotseat.log"))), 2, "asked for by a person: it says why")


class Record(unittest.TestCase):
    def test_a_game_of_the_rivals_is_never_a_result_of_ours(self) -> None:
        import civ6_ladder
        with tempfile.TemporaryDirectory() as folder:
            solo.off_the_record(Path(folder))
            summary = civ6_ladder.with_diagnostic(
                {"tag": "solo-t", "difficulty": "DIFFICULTY_DEITY", "outcome": {"kind": "defeat"}},
                Path(folder) / "summary.json")
        state = {"attempts": [], "wins": {}}
        self.assertFalse(civ6_ladder.apply(state, summary))
        self.assertEqual(state["attempts"], [])


class TurnScripts(unittest.TestCase):
    # The test workflow runs every mod/*_test.lua itself, on a machine that has Lua.
    @unittest.skipUnless(shutil.which("lua5.1"), "needs lua5.1")
    def test_a_seats_turn_opens_plays_and_closes(self) -> None:
        done = subprocess.run(["lua5.1", str(MOD / "solo_seat_test.lua")], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)


if __name__ == "__main__":
    unittest.main()
