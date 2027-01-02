"""civ6_solo.py: the CIVVIS engine as a Single Player game's computer rivals."""

from __future__ import annotations

import gzip
import hashlib
import json
import shutil
import sqlite3
import stat
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from contextlib import closing
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_solo as solo  # noqa: E402
from civ6_control import rivals, steam_workshop  # noqa: E402

MOD = HERE / "civ6_control" / "mod"


class Command(unittest.TestCase):
    def command(self, *argv: str) -> list[str]:
        args = solo.parser().parse_args(list(argv))
        return solo.play_command(args, "solo-t", Path("/runs/solo-t/orders.sqlite"))

    def test_the_rivals_seats_and_their_settings_reach_the_game(self) -> None:
        command = self.command("--seats", "1,3", "--max-turns", "40")
        self.assertEqual(command[command.index("--solo-seats") + 1], "1,3")
        self.assertEqual(command[command.index("--solo-settings") + 1], str(Path("/runs/solo-t/solo-settings.json")))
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
        self.subscribed = self.enterContext(mock.patch.object(steam_workshop, "subscribed", return_value=True))
        for target, name, value in ((solo.env, "scanned_user_mods_dir", lambda: self.root / "Mods"),
                                    (solo, "subscriptions", lambda: [self.root / "steam", self.root / "other"])):
            patch = mock.patch.object(target, name, value)
            patch.start()
            self.addCleanup(patch.stop)

    def test_record_the_selected_script_even_if_steam_has_a_different_version(self) -> None:
        helper, _ = solo.mod_in_place(lambda _: None)
        expected = hashlib.sha256(solo.solo.body().encode("utf-8")).hexdigest()
        self.assertEqual(solo.solo.body_sha256(helper), expected)
        item = self.root / "steam" / rivals.PUBLIC_ITEM
        rivals.build(item)
        script = item / "CivvisSoloBody.lua"
        script.write_bytes(b"-- Steam version\r\nreturn 42\r\n")
        selected, _ = solo.mod_in_place(lambda _: None)
        self.assertEqual(selected, item)
        digest = hashlib.sha256(b"-- Steam version\nreturn 42\n").hexdigest()
        self.assertEqual(solo.solo.body_sha256(selected), digest)
        with mock.patch.object(Path, "read_bytes", side_effect=PermissionError("busy")):
            self.assertIsNone(solo.solo.body_sha256(selected))
        script.unlink()
        self.assertIsNone(solo.solo.body_sha256(selected))

    def test_only_a_changed_folder_needs_a_restart(self) -> None:
        said: list[str] = []
        folder, changed = solo.mod_in_place(said.append)
        self.assertEqual((folder.name, changed), ("CivvisSinglePlayer", True))
        self.assertEqual(solo.mod_in_place(said.append), (folder, False))
        (folder / "CivvisCompanionSolo.lua").write_text("-- an older version")
        self.assertEqual(solo.mod_in_place(said.append), (folder, True))

    def test_windows_line_endings_do_not_rewrite_a_working_helper(self) -> None:
        for bonus in (False, True):
            with self.subTest(bonus=bonus):
                folder = solo.solo.build(self.root / str(bonus), supplement=bonus)
                for path in folder.iterdir():
                    text = path.read_text(encoding="utf-8")
                    path.write_bytes(text.replace("\n", "\r\n").encode())
                before = {p.name: p.read_bytes() for p in folder.iterdir()}
                with mock.patch.object(Path, "write_text", side_effect=AssertionError("unexpected write")), \
                        mock.patch.object(Path, "chmod", side_effect=AssertionError("unexpected chmod")):
                    solo.solo.build(folder, supplement=bonus)
                self.assertEqual(before, {p.name: p.read_bytes() for p in folder.iterdir()})

    def test_a_busy_file_during_refresh_keeps_the_next_play_possible(self) -> None:
        folder = solo.solo.build(self.root / "helper", supplement=True)
        held = folder / solo.solo.OPTIONS
        unlink = Path.unlink

        def locked(path):
            if path == held:
                raise PermissionError(13, "busy")
            unlink(path)

        with mock.patch.object(Path, "unlink", locked):
            with self.assertRaisesRegex(PermissionError, "busy"):
                solo.solo.build(folder)
        self.assertIn(held, solo.solo._managed(folder))
        solo.solo.build(folder)
        self.assertFalse(held.exists())
        self.assertEqual({p.name for p in solo.solo._managed(folder)}, set(solo.solo.helper_payload()))

    def test_a_failed_script_check_leaves_the_previous_helper_intact(self) -> None:
        folder = solo.solo.build(self.root / "helper")
        changed = folder / "CivvisCompanionSolo.lua"
        changed.write_text("-- old")
        before = {p.name: p.read_bytes() for p in folder.iterdir()}
        with mock.patch.object(solo.install, "check_syntax", return_value="broken"):
            with self.assertRaisesRegex(SystemExit, "broken"):
                solo.solo.build(folder, supplement=True)
        self.assertEqual(before, {p.name: p.read_bytes() for p in folder.iterdir()})

    def test_windows_retries_only_the_read_only_script_that_changed(self) -> None:
        folder, _ = solo.mod_in_place(lambda _: None)
        script = folder / "CivvisCompanionSolo.lua"
        script.write_bytes(b"-- earlier build")
        script.chmod(0o444)
        replace = Path.replace
        attempts = []

        def windows(draft, target):
            attempts.append(target)
            if not target.stat().st_mode & stat.S_IWRITE:
                raise PermissionError(13, "Access is denied")
            return replace(draft, target)

        with mock.patch.object(solo.env, "on_windows", return_value=True), \
                mock.patch.object(Path, "replace", windows):
            self.assertEqual(solo.mod_in_place(lambda _: None), (folder, True))
            self.assertEqual(solo.mod_in_place(lambda _: None), (folder, False))
        self.assertEqual(attempts, [script, script])
        self.assertEqual(script.read_text(encoding="utf-8"), solo.solo.helper_payload()[script.name])

    def test_an_interrupted_upgrade_is_recognized_on_retry(self) -> None:
        folder = solo.solo.build(self.root / "helper")
        replace = Path.replace

        def busy(draft, target):
            self.assertFalse(list(draft.parent.glob("*.modinfo")))
            if target.name == "CivvisCompanionOpening.sql":
                raise PermissionError(13, "busy")
            return replace(draft, target)

        with mock.patch.object(solo.env, "on_windows", return_value=True), \
                mock.patch.object(Path, "replace", busy):
            with self.assertRaisesRegex(PermissionError, "busy"):
                solo.solo.build(folder, supplement=True)
        self.assertEqual(list(self.root.iterdir()), [folder])
        solo.solo.build(folder, supplement=True)
        self.assertEqual({p.name: p.read_text(encoding="utf-8") for p in solo.solo._managed(folder)},
                         solo.solo.helper_payload(supplement=True))

    def test_an_ai_fix_that_carries_them_plays_alone(self) -> None:
        for folder in ("steam/3859997201", "Mods/CivvisAiFix"):
            with self.subTest(folder=folder):
                own, _changed = solo.mod_in_place(lambda _line: None)
                item = self.root / folder
                rivals.build(item)
                self.assertEqual(solo.mod_in_place(lambda _line: None), (item, True))
                self.assertFalse(own.exists(), "two copies would open each turn twice")
                self.assertEqual(solo.mod_in_place(lambda _line: None), (item, False))
                shutil.rmtree(item)

    def test_original_steam_item_gets_one_picker_in_the_helper_and_can_upgrade(self) -> None:
        item = self.root / "other" / rivals.PUBLIC_ITEM
        item.mkdir(parents=True)
        old = rivals.own_ai()
        for later in ("CivvisVotesXP2.sql", "CivvisAdjacencies.sql"):
            old.pop(later)
            old[rivals.MANIFEST] = old[rivals.MANIFEST].replace(f"    <File>{later}</File>\n", "")
        old["CivvisSetup.sql"] = (rivals.SOURCE / "CivvisSetup.sql").read_text(encoding="utf-8")
        for name, text in old.items():
            (item / name).write_text(text, encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "no CIVVIS bonuses picker"):
            solo.mod_in_place(print)
        with mock.patch.object(rivals, "build_id", return_value="a9829bfa8524"):
            helper, changed = solo.mod_in_place(lambda _: None)
            self.assertTrue(changed)
            self.assertEqual(solo.mod_in_place(lambda _: None), (helper, False))
        self.assertEqual(solo.solo.body_sha256(helper), hashlib.sha256(solo.solo.body().encode("utf-8")).hexdigest())
        self.assertEqual({file.name: file.read_text(encoding="utf-8") for file in item.iterdir()}, old)
        info = ET.parse(helper / solo.solo.MANIFEST)
        self.assertEqual(info.find("References/Mod").get("id"), rivals.MOD_ID)
        self.assertEqual({file.name for file in helper.iterdir()} - {solo.solo.MANIFEST},
                         {f.text for f in info.findall("Files/File")})
        self.assertEqual(info.findtext("FrontEndActions/UpdateDatabase/File"), solo.solo.OPTIONS)
        for name, text in {**rivals.bonuses(), **rivals.match_bonuses()}.items():
            script = helper / name.replace("Civvis", "CivvisCompanion", 1)
            self.assertTrue(script.read_text(encoding="utf-8").endswith(text))
        for key in rivals.BONUS_LEVELS:
            self.assertTrue(any(c.findtext("Value") == key for c in info.iter("ConfigurationValueMatches")))
        options = (helper / solo.solo.OPTIONS).read_text(encoding="utf-8")
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript("""
                CREATE TABLE Parameters(ParameterId, Name, Description, Domain, DefaultValue,
                    ConfigurationGroup, ConfigurationId, GroupId, SortIndex, SupportsLANMultiplayer,
                    SupportsInternetMultiplayer, SupportsPlayByCloud, SupportsSinglePlayer, SupportsHotSeat);
                CREATE TABLE DomainValues(Domain, Value, Name, Description, SortIndex);
                CREATE TABLE ParameterDependencies(ParameterId, ConfigurationGroup, ConfigurationId,
                    Operator, ConfigurationValue);
            """)
            db.executescript(options)
            self.assertEqual(db.total_changes, 0, "AI fix disabled")
            db.executescript(old["CivvisSetup.sql"] + options)
            self.assertEqual(db.execute("SELECT DefaultValue FROM Parameters WHERE ConfigurationId="
                                        "'CIVVIS_BONUSES'").fetchall(), [("difficulty",)])
            self.assertEqual(db.execute("SELECT Value FROM DomainValues WHERE Domain='CivvisBonusLevels' "
                                        "ORDER BY SortIndex").fetchall(),
                             [(key,) for key in ("difficulty", *rivals.BONUS_LEVELS)])
            self.assertEqual(db.execute("SELECT count(*) FROM ParameterDependencies WHERE "
                                        "ParameterId='CivvisBonuses'").fetchone(), (4,))
            count = db.total_changes
            db.executescript(options)
            self.assertEqual(db.total_changes, count, "a newer item already supplied the picker")
        rivals.build(item)
        self.assertEqual(solo.mod_in_place(lambda _: None), (item, True))
        self.assertFalse(helper.exists())

    def test_a_locked_file_leaves_the_manifest_for_the_next_play(self) -> None:
        helper, _ = solo.mod_in_place(lambda _: None)
        manifest = helper / solo.solo.MANIFEST
        item = rivals.build(self.root / "steam" / rivals.PUBLIC_ITEM)
        files = solo.solo._managed(helper)
        held = next(path for path in files if path.suffix == ".xml")
        unlink = Path.unlink

        def locked(path):
            if path == held:
                raise PermissionError(13, "file is busy")
            unlink(path)

        # The directory may list its manifest first. Leave proof of ownership
        # until even the last file has been removed.
        order = [manifest, *sorted(files - {manifest, held}), held]
        with mock.patch.object(solo.solo, "_managed", return_value=order), \
                mock.patch.object(Path, "unlink", locked):
            with self.assertRaisesRegex(PermissionError, "file is busy"):
                solo.mod_in_place(lambda _: None)
        self.assertTrue(manifest.is_file())
        self.assertTrue(held.is_file())
        self.assertEqual(solo.mod_in_place(lambda _: None), (item, True))
        self.assertFalse(helper.exists())

    def test_no_permission_changes_to_a_normal_helper(self) -> None:
        helper, _ = solo.mod_in_place(lambda _: None)
        with mock.patch.object(Path, "chmod", side_effect=AssertionError("unexpected chmod")):
            self.assertTrue(solo.solo.remove())
        self.assertFalse(helper.exists())

    def test_refresh_cannot_write_through_a_hard_link(self) -> None:
        helper, _ = solo.mod_in_place(lambda _: None)
        script = next(helper.glob("*.lua"))
        original = self.root / "my-file.txt"
        original.write_text("keep this file")
        script.unlink()
        script.hardlink_to(original)
        with self.assertRaisesRegex(SystemExit, "unrecognized"):
            solo.solo.build(helper)
        self.assertEqual(original.read_text(), "keep this file")

    def test_only_the_read_only_file_needs_a_retry(self) -> None:
        helper, _ = solo.mod_in_place(lambda _: None)
        script = next(helper.glob("*.lua"))
        script.chmod(0o444)
        modes = []
        unlink = Path.unlink

        def windows(path):
            if path == script:
                modes.append(path.stat().st_mode)
                if not modes[-1] & stat.S_IWRITE:
                    raise PermissionError(13, "Access is denied")
            unlink(path)

        with mock.patch.object(solo.env, "on_windows", return_value=True), \
                mock.patch.object(Path, "unlink", windows):
            self.assertTrue(solo.solo.remove())
        self.assertEqual(len(modes), 2)
        self.assertTrue(modes[1] & stat.S_IWRITE)
        self.assertEqual(modes[1] & stat.S_IXUSR, modes[0] & stat.S_IXUSR)
        self.assertFalse(helper.exists())

    def test_a_junction_is_not_a_helper_to_refresh_or_remove(self) -> None:
        helper, _ = solo.mod_in_place(lambda _: None)
        before = {p.name: p.read_bytes() for p in helper.iterdir()}
        with mock.patch.object(Path, "is_junction", lambda p: p == helper, create=True):
            for attempt in (solo.solo.remove, lambda: solo.solo.build(helper)):
                with self.assertRaisesRegex(SystemExit, "a link"):
                    attempt()
        self.assertEqual({p.name: p.read_bytes() for p in helper.iterdir()}, before)

    def test_a_folder_onedrive_marked_read_only_does_not_stop_the_update(self) -> None:
        """Windows, 2026-12-25: the first Play after Steam brought version 9 failed, because
        the helper of version 8 lay in a Documents folder that OneDrive keeps."""
        rmdir = Path.rmdir
        attempts = []

        def windows(folder: Path) -> None:
            attempts.append(folder)
            if len(attempts) == 1:
                folder.chmod(0o555)
                raise PermissionError(13, "Access is denied")
            self.assertTrue(folder.stat().st_mode & stat.S_IWUSR)
            rmdir(folder)

        helper, _ = solo.mod_in_place(lambda _: None)
        item = rivals.build(self.root / "steam" / rivals.PUBLIC_ITEM)
        with mock.patch.object(solo.env, "on_windows", return_value=True), \
                mock.patch.object(Path, "rmdir", windows):
            self.assertEqual(solo.mod_in_place(lambda _: None), (item, True))
        self.assertEqual(attempts, [helper, helper])
        self.assertFalse(helper.exists())

    def test_a_folder_that_will_not_go_is_left_empty_and_play_goes_on(self) -> None:
        helper, _ = solo.mod_in_place(lambda _: None)
        item = rivals.build(self.root / "steam" / rivals.PUBLIC_ITEM)
        with mock.patch.object(Path, "rmdir", side_effect=PermissionError(13, "Access is denied")):
            self.assertEqual(solo.mod_in_place(lambda _: None), (item, True))
        self.assertEqual(list(helper.iterdir()), [], "no mod to Civ VI")
        self.assertEqual(solo.mod_in_place(lambda _: None), (item, False))
        shutil.rmtree(item)
        self.assertEqual(solo.mod_in_place(lambda _: None), (helper, True), "and it is used again")

    def test_released_item_needs_only_the_panels_it_shipped(self) -> None:
        helper, _ = solo.mod_in_place(lambda _: None)
        # The published v12, v13 and v15 manifests import the notification
        # panel. Only later builds add technology filters and city banners.
        with mock.patch.object(solo.solo, "PANELS", ("NotificationPanel_Civvis.lua",)):
            item = rivals.build(self.root / "steam" / rivals.PUBLIC_ITEM)
        self.assertFalse((item / "CityBannerManager_Civvis.lua").exists())
        self.assertEqual(solo.mod_in_place(lambda _: None), (item, True))
        self.assertFalse(helper.exists())
        self.assertEqual(solo.mod_in_place(lambda _: None), (item, False))

    def test_an_incomplete_import_does_not_retire_the_helper(self) -> None:
        helper, _ = solo.mod_in_place(lambda _: None)
        item = rivals.build(self.root / "steam" / rivals.PUBLIC_ITEM)
        manifest = item / rivals.MANIFEST
        info = ET.parse(manifest)
        imports = info.find("InGameActions/ImportFiles[@id='CivvisSoloBody']")
        for name in ("CivvisSoloAdapter.lua", "CivvisPlanner.lua", "CivvisPlanner0000.lua"):
            ET.SubElement(imports, "File").text = name
            ET.SubElement(info.find("Files"), "File").text = name
            (item / name).write_text("-- packaged script")
        info.write(manifest, encoding="utf-8")
        for node in imports.findall("File"):
            name = node.text
            with self.subTest(name=name):
                script = item / name
                saved = script.read_bytes()
                script.unlink()
                with self.assertRaisesRegex(SystemExit, name):
                    solo.mod_in_place(print)
                script.write_bytes(saved)
                imports.remove(node)
                info.write(manifest, encoding="utf-8")
                with self.assertRaisesRegex(SystemExit, name):
                    solo.mod_in_place(print)
                imports.append(node)
                info.write(manifest, encoding="utf-8")
                self.assertTrue((helper / solo.solo.MANIFEST).is_file())
        self.assertEqual(solo.mod_in_place(lambda _: None), (item, True))

    def test_all_files_declared_by_this_version_must_arrive_before_play(self) -> None:
        helper, _ = solo.mod_in_place(lambda _: None)
        item = rivals.build(self.root / "steam" / rivals.PUBLIC_ITEM)
        manifest = item / rivals.MANIFEST
        info = ET.parse(manifest)
        # A future version can add a file the app knows nothing about.
        extra = "Data/AnotherRuleset.sql"
        (item / "Data").mkdir()
        (item / extra).write_bytes(b"-- future rules")
        ET.SubElement(info.find("Files"), "File").text = extra
        info.write(manifest, encoding="utf-8")
        for name in (rivals.DEAL_SCREEN, rivals.DEAL_LOADER, rivals.QUICK_DEALS_SCREEN, extra):
            with self.subTest(name=name):
                path = item / name
                original = path.read_bytes()
                path.unlink()
                with self.assertRaisesRegex(SystemExit, name):
                    solo.mod_in_place(print)
                path.touch()
                with self.assertRaisesRegex(SystemExit, name):
                    solo.mod_in_place(print)
                path.write_bytes(original)
                self.assertTrue((helper / solo.solo.MANIFEST).is_file())
        info.find(f"Files/File[.='{extra}']").text = extra.replace("/", "\\")
        info.write(manifest, encoding="utf-8")
        self.assertEqual(solo.mod_in_place(lambda _: None), (item, True))

    def test_a_declared_file_must_be_listed_inside_the_mod(self) -> None:
        item = rivals.build(self.root / "steam" / rivals.PUBLIC_ITEM)
        manifest = item / rivals.MANIFEST
        info = ET.parse(manifest)
        files = info.find("Files")
        deal = files.find(f"File[.='{rivals.DEAL_SCREEN}']")
        files.remove(deal)
        info.write(manifest, encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, rivals.DEAL_SCREEN):
            solo.mod_in_place(print)
        files.append(deal)
        extra = ET.SubElement(files, "File")
        (item.parent / "outside.lua").write_bytes(b"-- elsewhere")
        for name in ("", "../outside.lua", r"..\outside.lua", r"C:\outside.lua", "/outside.lua"):
            with self.subTest(name=name):
                extra.text = name
                info.write(manifest, encoding="utf-8")
                with self.assertRaisesRegex(SystemExit, "Invalid mod file"):
                    solo.mod_in_place(print)

    def test_a_partial_or_duplicate_install_does_not_remove_a_working_helper(self) -> None:
        helper, _ = solo.mod_in_place(lambda _: None)
        item = rivals.build(self.root / "steam" / rivals.PUBLIC_ITEM)
        (item / f"{solo.solo.BODY}.lua").unlink()
        with self.assertRaisesRegex(SystemExit, "Missing CivvisSoloBody"):
            solo.mod_in_place(print)
        rivals.build(self.root / "Mods" / "Copy")
        with self.assertRaisesRegex(SystemExit, "Multiple CIVVIS"):
            solo.mod_in_place(print)
        self.assertTrue((helper / solo.solo.MANIFEST).is_file())

    def test_never_delete_or_replace_unrelated_files(self) -> None:
        helper, _ = solo.mod_in_place(lambda _: None)
        note = helper / "my-notes"
        note.write_bytes(b"keep me")
        with self.assertRaisesRegex(SystemExit, "my-notes"):
            solo.mod_in_place(print)
        with self.assertRaisesRegex(SystemExit, "my-notes"):
            solo.solo.remove()
        self.assertEqual(note.read_bytes(), b"keep me")
        note.unlink()
        (helper / solo.solo.MANIFEST).write_text('<Mod id="another-mod"/>')
        with self.assertRaisesRegex(SystemExit, "a different mod"):
            solo.solo.remove()

    def test_a_download_without_a_subscription_cannot_retire_the_helper(self) -> None:
        helper, _ = solo.mod_in_place(lambda _: None)
        self.subscribed.assert_not_called()
        cache = rivals.build(self.root / "other" / rivals.PUBLIC_ITEM)
        before = solo._contents(helper)
        self.subscribed.return_value = False
        self.assertEqual(solo.mod_in_place(lambda _: None), (helper, False))
        self.subscribed.assert_called_once_with(int(rivals.PUBLIC_ITEM))
        self.assertEqual(solo._contents(helper), before)
        self.subscribed.return_value = True
        self.assertEqual(solo.mod_in_place(lambda _: None), (cache, True))
        self.assertFalse(helper.exists())
        self.subscribed.return_value = False
        self.assertEqual(solo.mod_in_place(lambda _: None), (helper, True))
        self.assertEqual(solo._contents(helper), before)
        self.assertTrue((cache / rivals.MANIFEST).is_file())

    def test_a_partial_cache_does_not_hide_or_duplicate_a_manual_install(self) -> None:
        manual = rivals.build(self.root / "Mods" / rivals.PUBLIC_ITEM)
        self.assertEqual(solo.mod_in_place(lambda _: None), (manual, False))
        self.subscribed.assert_not_called()
        cache = self.root / "steam" / rivals.PUBLIC_ITEM
        cache.mkdir(parents=True)
        (cache / "CivvisSetup.sql").write_text("partial")
        self.subscribed.return_value = False
        self.assertEqual(solo.mod_in_place(lambda _: None), (manual, False))
        self.assertEqual((cache / "CivvisSetup.sql").read_text(), "partial")
        self.subscribed.return_value = None
        with self.assertRaisesRegex(SystemExit, "Multiple CIVVIS"):
            solo.mod_in_place(lambda _: None)

    def test_a_library_listed_twice_is_one_subscription(self) -> None:
        item = rivals.build(self.root / "steam" / rivals.PUBLIC_ITEM)
        try:
            (self.root / "other").symlink_to(self.root / "steam", target_is_directory=True)
        except OSError as error:
            self.skipTest(str(error))
        self.assertEqual(solo.mod_in_place(lambda _: None), (item, False))
        self.subscribed.assert_called_once_with(int(rivals.PUBLIC_ITEM))

    def test_a_foreign_file_is_rejected_before_reading_its_contents(self) -> None:
        helper, _ = solo.mod_in_place(lambda _: None)
        (helper / "notes").touch()
        with mock.patch.object(Path, "read_bytes", side_effect=AssertionError("read before checking ownership")):
            with self.assertRaisesRegex(SystemExit, "notes"):
                solo.mod_in_place(print)

    def test_prince_without_bonuses_is_required_only_from_version_10(self) -> None:
        item = rivals.build(self.root / "other" / rivals.PUBLIC_ITEM)
        manifest = item / rivals.MANIFEST
        root = ET.parse(manifest)
        setup = item / "CivvisSetup.sql"
        text = setup.read_text(encoding="utf-8")
        setup.write_text(text.replace("'fair4'", "'missing'"), encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "Missing bonus choice fair4"):
            solo._needs_helper(item)
        setup.write_text(text, encoding="utf-8")
        for criterion in root.findall("ActionCriteria/Criteria"):
            for match in criterion.findall("ConfigurationValueMatches[Value='fair4']"):
                criterion.remove(match)
        root.write(manifest, encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "Incorrect difficulty choices"):
            solo._needs_helper(item)
        root.getroot().set("version", "9")
        root.write(manifest, encoding="utf-8")
        setup.write_text(text.replace("'fair4'", "'missing'"), encoding="utf-8")
        self.assertFalse(solo._needs_helper(item))

    def test_an_item_with_and_without_match_game_difficulty(self) -> None:
        item = rivals.build(self.root / "other" / rivals.PUBLIC_ITEM)
        self.assertFalse(solo._needs_helper(item))
        manifest = item / rivals.MANIFEST
        original = manifest.read_text(encoding="utf-8")
        # An app that is already installed has this check too. It refuses one more value here.
        row = rivals.MATCH_CRITERIA.splitlines(True)[1]
        for name in ("CivvisBonusesPicked", "CivvisExactOpening"):
            line = f'    <Criteria id="{name}" any="1">\n'
            self.assertEqual(original.count(line), 1)
            manifest.write_text(original.replace(line, line + row), encoding="utf-8")
            with self.subTest(name=name), self.assertRaisesRegex(SystemExit, "Incorrect difficulty choices"):
                solo._needs_helper(item)
        # Its own condition has to stay the one choice, and all three files have to load.
        manifest.write_text(original.replace("<Value>difficulty</Value>", "<Value>ai8</Value>"), encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "Incorrect difficulty choices for CivvisBonusesMatch"):
            solo._needs_helper(item)
        manifest.write_text(original.replace("      <File>CivvisOpeningMatch.sql</File>\n", ""), encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "CivvisOpeningMatch.sql"):
            solo._needs_helper(item)
        # Version 21 and older have none of it.
        old = original.replace(rivals.MATCH_CRITERIA, "").replace(rivals.MATCH_ACTIONS, "")
        for name in rivals.MATCH_FILES.values():
            old = old.replace(f"    <File>{name}</File>\n", "")
            (item / name).unlink()
        self.assertNotRegex(old, r"Civvis\w*Match")
        manifest.write_text(old, encoding="utf-8")
        self.assertFalse(solo._needs_helper(item))

    def test_keep_the_helper_until_the_whole_item_is_installed(self) -> None:
        helper, _ = solo.mod_in_place(lambda _: None)
        item = rivals.build(self.root / "other" / rivals.PUBLIC_ITEM)
        manifest = item / rivals.MANIFEST
        original = manifest.read_text(encoding="utf-8")
        for name in ("CivvisPriorities.sql", "CivvisRivals.lua", "CivvisReport.lua", "CivvisSoloAgent11.xml"):
            with self.subTest(name=name):
                path = item / name
                data = path.read_bytes()
                path.write_bytes(b"")
                with self.assertRaisesRegex(SystemExit, name):
                    solo.mod_in_place(print)
                path.write_bytes(data)
        for where in ("Files/File[.='CivvisSolo.lua']", "FrontEndActions/UpdateDatabase",
                      "InGameActions/AddGameplayScripts/File[.='CivvisRivals.lua']",
                      "InGameActions/AddUserInterfaces/File[.='CivvisSoloAgent7.xml']",
                      "InGameActions/ImportFiles/File[.='CivvisSoloBody.lua']",
                      "ActionCriteria/Criteria[@id='CivvisRivalsOpponents']",
                      "ActionCriteria/Criteria[@id='CivvisExactOpening']/ConfigurationValueMatches[Value='ai1']",
                      "ActionCriteria/Criteria[@id='CivvisBonusesPicked']/ConfigurationValueMatches[Value='ai6']"):
            with self.subTest(where=where):
                root = ET.fromstring(original)
                node = root.find(where)
                self.assertIsNotNone(node)
                root.find(where + "/..").remove(node)
                ET.ElementTree(root).write(manifest, encoding="utf-8")
                with self.assertRaisesRegex(SystemExit, "updating"):
                    solo.mod_in_place(print)
        self.assertTrue((helper / solo.solo.MANIFEST).is_file())
        manifest.write_text(original, encoding="utf-8")
        setup = item / "CivvisSetup.sql"
        options = setup.read_bytes()
        setup.write_bytes(options.replace(b"'ai2'", b"'missing'"))
        with self.assertRaisesRegex(SystemExit, "ai2"):
            solo.mod_in_place(print)
        setup.write_bytes(options)
        # A newer version can add files and organize its existing actions differently.
        root = ET.fromstring(original)
        actions = root.find("InGameActions")
        actions[:] = list(reversed(actions))
        ET.SubElement(root.find("Files"), "File").text = "New.lua"
        extra = ET.Element("File")
        extra.text = "New.lua"
        actions.find("AddGameplayScripts[@id='CivvisBonusesScript']").insert(0, extra)
        (item / "New.lua").write_text("-- future version", encoding="utf-8")
        ET.ElementTree(root).write(manifest, encoding="utf-8")
        self.assertEqual(solo.mod_in_place(lambda _: None), (item, True))
        self.assertFalse(helper.exists())


class Said(unittest.TestCase):
    def test_the_window_checks_each_rival_through_the_same_relay_as_a_game(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            status = solo.Status(root)
            game = {"seats": [1, 3], "turn": 8, "lineup": "split", "requested_difficulty": 1}
            status.load(game)
            seats = {f"run-p{i}": i for i in range(1, 4)}
            log = root / "Automation.log"
            log.touch()
            directories = {name: root / name for name in seats}
            for path in directories.values():
                path.mkdir()
            relay = solo.watch.HotseatLogDemux(directories, log_path=log,
                                               on_event=lambda run, event: status.hear(event, seats[run]))
            self.addCleanup(relay.close)

            def send(i: int, *, kind="seat_bonus", **fields) -> None:
                data = dict(ctx="agent", run=f"run-p{i}", seat=i, kind=kind)
                data.update(fields)
                with log.open("a", encoding="utf-8") as output:
                    output.write("CIVVISJSON " + json.dumps(data, separators=(",", ":")) + "\n")
                relay.pump()

            send(1, status="applied", level=-3)
            send(1, kind="state", bonus_difficulty=1)
            send(1, kind="turn", turn=9)
            send(2, status="applied", level=4)
            send(3, status="applied", level=0, seat=2)
            send(3, status="applied", level=True)
            self.assertEqual(status.now["levels"], {"1": 1})
            self.assertEqual(status.now["turn"], 9)
            send(3, status="carried", level=-3)
            self.assertEqual(status.now["levels"], {"1": 1, "3": 1})
            self.assertFalse(status.now["bonus_error"])
            send(1, status="warriors", pending=1)
            send(3, status="city_pending", city=2)
            send(3, status="city_units", city=1)
            self.assertEqual(status.now["pending_units"], ["1/0", "3/2"])
            send(1, status="warriors", pending=0)
            self.assertEqual(status.now["pending_units"], ["3/2"])
            send(3, status="city_units", city=2)
            self.assertEqual(status.now["pending_units"], [])
            send(3, status="refused")
            self.assertTrue(status.now["bonus_error"])
            status.load(dict(game, requested_difficulty=10))
            self.assertEqual(status.now["levels"], {})
            self.assertFalse(status.now["bonus_error"])
            send(1, status="applied", level=6)
            self.assertEqual(status.now["levels"], {"1": 10})
            self.assertFalse(status.now["bonus_error"])
            send(3, status="carried", level=4)
            self.assertTrue(status.now["bonus_error"])
            status.load(game)
            send(1, kind="turn", turn=8)
            self.assertTrue(status.now["bonus_error"])
            status.load(dict(game, requested_difficulty=None))
            send(1, kind="turn", turn=8)
            self.assertFalse(status.now["bonus_error"])
            for fair in (True, False):
                request = dict(game, requested_difficulty=4)
                if fair:
                    request["fair_prince"] = True
                status.load(request)
                self.assertEqual(status.now["fair_prince"], fair)
                send(1, status="applied", level=0, fair_prince=fair)
                self.assertFalse(status.now["bonus_error"])
                send(3, status="carried", level=0, fair_prince=not fair)
                self.assertTrue(status.now["bonus_error"])
                self.assertEqual(status.now["levels"], {"1": 4, "3": 4})
            relay.close()

    def test_defeat_and_liberation_change_only_whose_bonuses_the_window_checks(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            status = solo.Status(Path(folder))
            game = dict(seats=[1, 3, 5], lineup="split", turn=90, requested_difficulty=8)
            status.load(dict(game, alive_seats=[3, 5]))
            self.assertEqual(status.now["seats"], [3, 5])
            self.assertEqual(game["seats"], [1, 3, 5])
            status.hear(dict(kind="seat_bonus", seat=5, status="carried", level=4), 5)
            status.hear(dict(kind="seat_bonus", seat=3, status="city_pending", city=1), 3)
            status.hear(dict(kind="turn", turn=91), 3)
            self.assertTrue(status.now["bonus_error"])
            status.alive([5, 2])
            self.assertEqual(status.now["seats"], [5])
            self.assertEqual(status.now["levels"], {"5": 8})
            self.assertFalse(status.now["bonus_error"])
            self.assertEqual(status.now["pending_units"], [])
            status.alive([])
            self.assertTrue(status.now["all_defeated"])
            status.alive([1, 5])
            self.assertFalse(status.now["all_defeated"])
            self.assertEqual(status.now["seats"], [1, 5])
            status.hear(dict(kind="seat_bonus", seat=1, status="carried", level=4), 1)
            self.assertEqual(status.now["levels"], {"1": 8, "5": 8})
            status.alive([1, 3, 5])
            self.assertEqual(status.now["pending_units"], ["3/1"])
            self.assertTrue(status.now["bonus_error"])
            status.load(dict(game, alive_seats=[]))
            self.assertTrue(status.now["all_defeated"])
            self.assertEqual(status.now["seats"], [])
            status.load(game)
            self.assertEqual(status.now["seats"], [1, 3, 5], "older script with no alive list")
            self.assertFalse(status.now["all_defeated"])
            self.assertFalse(status.now["bonus_error"])
            self.assertEqual(status.now["levels"], {})
            self.assertEqual(status.now["pending_units"], [])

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


class Reload(unittest.TestCase):
    """One companion stays open across changes of game and player count."""

    def setUp(self):
        import civ6_brain
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        db = self.root / "orders.sqlite"
        self.conn = self.enterContext(closing(civ6_brain.connect(db)))
        self.start = self.enterContext(mock.patch.object(solo.hotseat.Brains, "start_all"))
        self.table = solo.Table(self.root, "t", db, self.root / "engine", [], {}, mock.Mock())
        self.addCleanup(self.table.stop)
        self.log = self.root / "Automation.log"
        self.relay = solo.SoloRelay(self.table, solo.Status(self.root), log_path=self.log)
        self.addCleanup(self.relay.close)

    def send(self, *records):
        with self.log.open("a", encoding="utf-8") as log:
            for record in records:
                log.write("CIVVISJSON " + json.dumps(record) + "\n")
        self.relay.pump()

    def game(self, *seats):
        return dict(kind="solo_game", run="t", seats=list(seats), lineup="split" if seats else "firaxis")

    def loaded(self, seat):
        return dict(kind="loaded", ctx="agent", run=f"t-p{seat}")

    def board(self, seat, turn):
        return dict(kind="state", ctx="agent", run=f"t-p{seat}", turn=turn)

    def journal(self, seat, name="events"):
        lines = (self.root / f"t-p{seat}" / f"{name}.jsonl").read_text().splitlines()
        return [(event["kind"], event.get("turn")) for event in map(json.loads, lines)]

    def test_the_log_can_appear_late_but_a_refused_read_reaches_the_retry_loop(self):
        self.assertEqual(self.relay.pump(), 0)
        self.log.write_text("starting game\n")
        for operation in ("stat", "open"):
            with self.subTest(operation=operation), mock.patch.object(Path, operation, side_effect=PermissionError("busy")):
                with self.assertRaisesRegex(PermissionError, "busy"):
                    self.relay.pump()
        self.send(self.loaded(1), self.game(1), self.board(1, 3))
        offset = self.relay.offset
        with self.log.open("a") as log:
            log.write("CIVVISJSON " + json.dumps(self.board(1, 4)) + "\n")
        for operation in ("stat", "open"):
            with self.subTest(operation=operation), mock.patch.object(Path, operation, side_effect=OSError(1450, "busy")):
                with self.assertRaisesRegex(OSError, "busy"):
                    self.relay.pump()
                self.assertEqual(self.relay.offset, offset)
        self.relay.pump()
        self.assertEqual(self.journal(1), [("loaded", None), ("state", 3), ("state", 4)])
        self.log.unlink()
        with self.assertRaises(FileNotFoundError):
            self.relay.pump()

    def test_a_new_agent_keeps_its_first_board_even_in_the_same_log_read(self):
        self.send(self.game())
        self.send(self.loaded(1), self.game(1), self.board(1, 12))
        self.assertEqual(self.journal(1), [("loaded", None), ("state", 12)])
        self.start.assert_called_once()
        self.send(self.loaded(3))
        self.send(self.game(3), self.board(3, 2))
        self.assertEqual(self.journal(3), [("loaded", None), ("state", 2)])
        self.assertEqual(self.journal(1), [])
        self.assertEqual(self.journal(1, "events.session-3"), [("loaded", None), ("state", 12)])

    def test_reloading_the_same_seat_drops_both_old_orders_and_boards(self):
        import civ6_brain
        self.send(self.loaded(1), self.game(1), self.board(1, 31))
        civ6_brain.write_turn(self.conn, "t-p1", 12, [("research", None, "TECH_WRITING", None, None)])
        self.send(self.loaded(1), self.game(1), self.board(1, 12))
        self.assertEqual(self.journal(1), [("loaded", None), ("state", 12)])
        self.assertEqual(self.journal(1, "events.session-2"), [("loaded", None), ("state", 31)])
        self.assertFalse(self.conn.execute("SELECT * FROM ready").fetchall())
        self.assertFalse(self.conn.execute("SELECT * FROM orders").fetchall())

    def test_a_backlog_starts_only_the_latest_game_and_wakes_its_worker(self):
        with mock.patch.object(solo.watch, "_READ_BYTES", 17):
            self.send(self.loaded(1), self.game(1), self.board(1, 7), self.game(),
                      self.loaded(2), self.game(2), self.board(2, 5))
        self.start.assert_called_once()
        self.assertEqual(self.table.brains.seats, [2])
        self.assertEqual(self.journal(1), [])
        self.assertEqual(self.journal(2), [("loaded", None), ("state", 5)])
        with mock.patch.object(self.table.brains, "wake") as wake:
            self.send(self.board(2, 6))
            wake.assert_called_once_with(2)

    def test_a_batch_ending_between_the_agent_and_game_preserves_the_marker(self):
        self.send(self.game(), self.game(), self.loaded(1))
        self.send(self.game(1), self.board(1, 12))
        self.assertEqual(self.journal(1), [("loaded", None), ("state", 12)])

    def test_repeated_refusals_during_a_backlog_cannot_seat_an_older_game(self):
        before = [self.loaded(1), self.game(1), self.board(1, 7)]
        after = [self.loaded(2), self.game(2), self.board(2, 5)]
        records = [("CIVVISJSON " + json.dumps(r) + "\n").encode() for r in before + after]
        self.log.write_bytes(b"".join(records))
        original = self.relay._extract_raw

        def refuse_second(line):
            if '"t-p2"' in line:
                raise MemoryError
            return original(line)

        with mock.patch.object(solo.watch, "_READ_BYTES", len(b"".join(records[:3]))), \
                mock.patch.object(self.relay, "_extract_raw", refuse_second):
            with self.assertRaises(MemoryError):
                self.relay.pump()
        self.start.assert_not_called()
        with mock.patch.object(Path, "stat", side_effect=OSError(1450, "insufficient resources")):
            with self.assertRaises(OSError):
                self.relay.pump()
        self.start.assert_not_called()
        self.relay.pump()
        self.start.assert_called_once()
        self.assertEqual(self.table.brains.seats, [2])
        self.assertEqual(self.journal(1), [])
        self.assertEqual(self.journal(2), [("loaded", None), ("state", 5)])

    def test_load_acknowledgement_follows_the_reset_even_when_the_turn_repeats(self):
        first, second = "A1" * 16, "B2" * 16

        def answer():
            return self.conn.execute("SELECT load_id FROM solo_load WHERE run = 't'").fetchone()[0]

        def load(identifier):
            self.send(self.loaded(1), dict(self.game(1), load_id=identifier), self.board(1, 12))

        # A reused tag may have answers even on the first load.
        self.conn.executescript("INSERT INTO ready VALUES ('t-p1',12,1,0);")
        load(first)
        self.assertEqual(answer(), first)
        self.assertEqual(self.conn.execute("SELECT count(*) FROM ready").fetchone()[0], 0)
        self.conn.executescript("""
            INSERT INTO ready VALUES ('t-p1',12,1,0);
            CREATE TRIGGER refuse BEFORE DELETE ON ready BEGIN SELECT RAISE(ABORT,'busy'); END;
        """)
        with self.assertRaisesRegex(sqlite3.Error, "busy"):
            load(second)
        self.assertEqual(answer(), first)
        self.assertIsNone(self.table.brains)
        self.conn.executescript("DROP TRIGGER refuse;")
        self.relay.pump()
        self.assertEqual(answer(), second)
        self.assertEqual(self.conn.execute("SELECT count(*) FROM ready").fetchone()[0], 0)
        self.assertEqual(self.journal(1), [("loaded", None), ("state", 12)])
        self.assertEqual(self.start.call_count, 2)
        load("bad id")
        self.assertEqual(answer(), second, "never accept a malformed identifier")

    def test_all_seats_and_the_ui_can_identify_a_new_load(self):
        settings = solo.solo.seat_sets({"RunTag": "t", "HarnessRun": "t"}, {})
        self.assertEqual(len(settings), len(solo.solo.SEATS) + 1)
        self.assertTrue(all(row["SoloLoadCheck"] is True for row in settings.values()))

    def test_a_failed_reset_cannot_start_workers_with_the_previous_games_answers(self):
        self.send(self.loaded(1), self.game(1), self.board(1, 12))
        self.conn.executescript("""
            INSERT INTO ready VALUES ('t-p1',12,0,0);
            CREATE TRIGGER refuse BEFORE DELETE ON ready BEGIN SELECT RAISE(ABORT,'busy'); END;
        """)
        with self.assertRaisesRegex(sqlite3.Error, "busy"):
            self.send(self.loaded(1), self.game(1), self.board(1, 12))
        self.start.assert_called_once()
        self.assertIsNone(self.table.brains)

    def test_what_the_computer_refused_is_done_on_the_next_read(self):
        refused = OSError(1450, "Insufficient system resources")
        self.start.side_effect = [refused, None]
        with self.assertRaises(OSError):
            self.send(self.loaded(1), self.game(1), self.board(1, 12))
        self.relay.pump()
        self.assertEqual(self.start.call_count, 2)
        self.assertEqual(self.table.brains.seats, [1])
        self.assertEqual(self.journal(1), [("loaded", None), ("state", 12)])
        with mock.patch.object(self.table.brains, "wake", side_effect=[refused, None]) as wake:
            with self.assertRaises(OSError):
                self.send(self.board(1, 13))
            self.relay.pump()
            self.relay.pump()
            self.assertEqual(wake.call_args_list, [mock.call(1)] * 2)
        self.assertEqual(self.journal(1)[-1], ("state", 13))


class KeepGoing(unittest.TestCase):
    """One refused call is not the end of a game; a computer that refuses everything is."""

    def play(self, *passes) -> tuple[tuple[int, str], list[str]]:
        """Passes 50 s apart, each what it returns or raises."""
        times, said = iter(range(0, 10_000, 50)), []
        with mock.patch.object(solo.time, "sleep", side_effect=OSError("refused as well")):
            over = solo.keep_going(mock.Mock(side_effect=passes), solo.threading.Event(), said.append,
                                   clock=lambda: next(times))
        return over, said

    def test_a_passing_refusal_is_logged_with_its_place_and_play_goes_on(self) -> None:
        over, said = self.play(None, OSError("no memory"), None, None, "Civ VI closed")
        self.assertEqual(over, (0, "Civ VI closed"))
        self.assertEqual(len(said), 2)
        self.assertRegex(said[0], r"^trying again: no memory \(\w+, \w+\.py:\d+\)$")
        self.assertIn("goes on after", said[1])

    def test_refusals_with_play_between_them_never_add_up(self) -> None:
        over, _said = self.play(*[MemoryError(), None] * 20, "Civ VI closed")
        self.assertEqual(over, (0, "Civ VI closed"))

    def test_what_stays_refused_ends_it_and_says_what(self) -> None:
        over, said = self.play(*[OSError("disk full")] * 20)
        self.assertEqual(over, (1, "CIVVIS could not prepare the rivals' turns. disk full"))
        self.assertEqual(said[-1], over[1])

    def test_a_stop_is_heard_while_it_tries(self) -> None:
        stopped = solo.threading.Event()
        with mock.patch.object(solo.time, "sleep", side_effect=lambda _s: stopped.set()):
            self.assertEqual(solo.keep_going(mock.Mock(side_effect=OSError), stopped, mock.Mock()), (0, "stopped"))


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

    def play_with(self, relay_for) -> tuple[int, dict]:
        """A whole session around this `relay_for`: (exit status, the status file it left)."""
        # Keep the real heartbeat, status file and log in the scratch run.
        def replace(owner, name, **kwargs):
            return self.enterContext(mock.patch.object(owner, name, **kwargs))

        replace(solo.hotseat, "RUN_ROOT", new=self.root)
        replace(solo.hotseat, "freeze_binary", return_value=self.root / "engine")
        replace(solo.hotseat, "write_current")
        replace(solo.hotseat, "read_current", return_value=None)
        replace(solo.signal, "signal")
        replace(solo, "engine")
        replace(solo, "seat_settings", return_value=({}, [], {}))
        (self.root / "CivvisSoloBody.lua").write_bytes(b"-- selected script\n")
        replace(solo, "mod_in_place", return_value=(self.root, False))
        replace(solo.solo, "publish")
        replace(solo.gamelock, "acquire", return_value=True)
        release = replace(solo.gamelock, "release")
        replace(solo, "SoloRelay")
        replace(solo.watch, "relay_for", side_effect=relay_for)
        log = solo.hotseat.Log(self.root / "test.log")
        self.addCleanup(log.handle.close)
        replace(solo.hotseat, "Log", return_value=log)
        with mock.patch("builtins.print"):
            code = solo.main(["--person", "--tag", "mine"])
        self.assertTrue(log.handle.closed)
        release.assert_called_once()
        run = self.root / "mine"
        with closing(sqlite3.connect(run / "orders.sqlite")) as conn:
            self.assertEqual(conn.execute("SELECT * FROM harness").fetchall(), [])
        ended = json.loads((run / solo.STATUS).read_text())
        self.assertEqual(ended["phase"], "ended")
        return code, ended

    def test_the_selected_controller_is_identified_for_each_rival(self) -> None:
        run = self.root / "mine"

        def on_read(*_args):
            (run / "stop.json").touch()
            return 0

        self.assertEqual(self.play_with(on_read)[0], 0)
        config = json.loads((run / "config.json").read_text())
        digest = hashlib.sha256(b"-- selected script\n").hexdigest()
        self.assertEqual(config["AgentBodySha256"], digest)
        settings = solo.solo.seat_sets(config, {})
        for seat in solo.solo.SEATS:
            self.assertEqual(settings[seat]["AgentBodySha256"], digest)

    def test_a_stale_heartbeat_ends_play_even_when_the_log_is_quiet(self) -> None:
        self.enterContext(mock.patch.object(solo, "PATIENCE_S", 0.0))
        original = solo.hotseat.HarnessBeat.beat

        def lose_beat(beat):
            return original(beat) if beat.last is None else False

        reads = []
        def on_read(*_args):
            reads.append(True)
            if len(reads) > 1:  # bound the session even if it ignores the failed beat
                (self.root / "mine" / "stop.json").touch()
            return 0

        self.enterContext(mock.patch.object(solo.hotseat.HarnessBeat, "beat", lose_beat))
        code, ended = self.play_with(on_read)
        self.assertEqual(code, 1)
        self.assertIn("heartbeat", ended["reason"])

    def test_retry_the_first_heartbeat_before_advertising_readiness(self) -> None:
        original = solo.hotseat.HarnessBeat.beat
        attempts = []

        def refused(beat):
            run = self.root / "mine"
            attempts.append(((run / solo.STATUS).exists(), (run / "config.json").exists()))
            return len(attempts) > 1 and original(beat)

        def on_read(*_args):
            (self.root / "mine" / "stop.json").touch()
            return 0

        self.enterContext(mock.patch.object(solo.hotseat.HarnessBeat, "beat", refused))
        self.enterContext(mock.patch.object(solo.time, "sleep"))
        code, ended = self.play_with(on_read)
        self.assertEqual((code, ended["reason"]), (0, "stopped"))
        self.assertEqual(attempts[:2], [(False, False)] * 2)
        self.assertTrue((self.root / "mine" / "config.json").exists())
        self.assertIn("goes on after", (self.root / "test.log").read_text())

    def test_a_lasting_failure_ends_the_session_and_closes_its_log(self) -> None:
        self.enterContext(mock.patch.object(solo, "PATIENCE_S", 0.0))
        code, ended = self.play_with(sqlite3.OperationalError("database is locked"))
        self.assertEqual(code, 1)
        self.assertIn("database is locked", ended["reason"])

    def test_a_refused_call_leaves_the_session_running(self) -> None:
        def relay_for(*_args) -> int:
            relay_for.calls += 1
            if relay_for.calls == 1:
                raise OSError(1450, "Insufficient system resources exist")
            (self.root / "mine" / "stop.json").touch()
            return 0

        relay_for.calls = 0
        code, ended = self.play_with(relay_for)
        self.assertEqual((code, ended["reason"], relay_for.calls), (0, "stopped", 2))
        self.assertIn("goes on after", (self.root / "test.log").read_text())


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
    def test_a_seats_turn_opens_plays_and_closes(self) -> None:
        lua = shutil.which("lua5.1")
        if not lua:
            self.skipTest("needs lua5.1")
        for name in ("solo_seat_test.lua", "solo_leftovers_test.lua"):
            with self.subTest(name):
                done = subprocess.run([lua, (MOD / name).as_posix()], capture_output=True, text=True)
                self.assertEqual(done.returncode, 0, done.stdout + done.stderr)


if __name__ == "__main__":
    unittest.main()
