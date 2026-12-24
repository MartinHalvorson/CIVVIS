#!/usr/bin/env python3
"""`civ6_hotseat.py --manual-lobby`: a person sets the game up, nothing touches
the screen, and the installed mod is inert without its harness.

The Lua side of every inertness claim is `tools/civ6_control/mod/
harness_gate_test.lua`; this holds the harness, the installer and the one
query both sides share.
"""

from __future__ import annotations

import argparse
import io
import json
import os
import re
import sqlite3
import subprocess
import sys
import tempfile
import textwrap
import time
import unittest
import xml.etree.ElementTree as ET
from contextlib import closing
from pathlib import Path
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_hotseat as hotseat  # noqa: E402
import hotseat_options  # noqa: E402
from civ6_control import install, screen_free  # noqa: E402

TAG = "hs-manual-test"


def manual_args(**overrides) -> argparse.Namespace:
    """The parser's own defaults for `--manual-lobby`, as `main` hands them on."""
    with patch.object(hotseat, "run_manual", side_effect=lambda a: a), \
            patch.object(hotseat.screen_free, "engaged", return_value=True), \
            patch.object(hotseat, "read_current", return_value=None):
        args = hotseat.main(["--manual-lobby", "--tag", TAG])
    for key, value in overrides.items():
        setattr(args, key, value)
    return args


class ScreenFreeTest(unittest.TestCase):
    """The screen modules are never imported on this path: pinned by importing
    the harness and a decision worker the way `--manual-lobby` runs them."""

    PROBE = textwrap.dedent("""
        import json, sys
        sys.path.insert(0, sys.argv[1])
        sys.argv = ["civ6_hotseat.py", "--manual-lobby"]
        import civ6_hotseat, civ6_brain
        from civ6_control import screen_free
        refused = []
        for call in (lambda: civ6_hotseat.play.click_at(1, 2),
                     lambda: civ6_hotseat.play.screenshot("/tmp/never.png"),
                     lambda: civ6_hotseat.play.game_window(),
                     lambda: civ6_hotseat.play.macos_input.press_key("escape"),
                     lambda: civ6_hotseat.play.macos_window.place_game("x"),
                     lambda: civ6_hotseat.popup_clear.frontmost()):
            try:
                call()
            except screen_free.ScreenAutomationOff:
                refused.append(True)
        print(json.dumps({
            "engaged": screen_free.engaged(),
            "real": screen_free.loaded_for_real(),
            "pil": sorted(m for m in sys.modules if m == "PIL" or m.startswith("PIL.")),
            "stand_ins": sorted(n for n in screen_free.SCREEN_MODULES
                                if isinstance(sys.modules.get(n), screen_free.StandIn)),
            "refused": len(refused),
        }))
    """)

    def test_the_harness_and_its_workers_load_no_screen_module(self) -> None:
        env = {k: v for k, v in os.environ.items() if k != screen_free.ENV}
        out = subprocess.run([sys.executable, "-c", self.PROBE, str(HERE)], env=env,
                             capture_output=True, text=True, timeout=120, check=True)
        report = json.loads(out.stdout.strip().splitlines()[-1])
        self.assertTrue(report["engaged"], "the flag alone engages the guard before civ6_control loads")
        self.assertEqual(report["real"], [], "no screen module was imported as itself")
        self.assertEqual(report["pil"], [], "Pillow is never loaded")
        self.assertEqual(report["stand_ins"], sorted(screen_free.SCREEN_MODULES))
        self.assertEqual(report["refused"], 6, "every click, capture and window move is refused")

    def test_pillow_reads_as_absent(self) -> None:
        probe = ("import sys; sys.path.insert(0, sys.argv[1]); import civ6_control\n"
                 "try:\n    import PIL\nexcept ModuleNotFoundError:\n    print('absent')\n")
        out = subprocess.run([sys.executable, "-c", probe, str(HERE)],
                             env=dict(os.environ, **{screen_free.ENV: "1"}),
                             capture_output=True, text=True, timeout=60, check=True)
        self.assertEqual(out.stdout.strip(), "absent")

    def test_engaging_after_a_real_import_is_refused(self) -> None:
        probe = ("import sys; sys.path.insert(0, sys.argv[1])\n"
                 "from civ6_control import macos_input, screen_free\n"
                 "try:\n    screen_free.engage()\nexcept RuntimeError as e:\n    print('refused')\n")
        env = {k: v for k, v in os.environ.items() if k != screen_free.ENV}
        out = subprocess.run([sys.executable, "-c", probe, str(HERE)], env=env,
                             capture_output=True, text=True, timeout=60, check=True)
        self.assertEqual(out.stdout.strip(), "refused")

    def test_unset_changes_nothing(self) -> None:
        # Every existing caller: the guard is not engaged in this test process.
        self.assertFalse(screen_free.engaged())
        self.assertIn("civ6_control.macos_input", screen_free.loaded_for_real())

    def test_manual_lobby_never_runs_with_the_screen_modules_loaded(self) -> None:
        with patch.object(hotseat, "run_manual") as run, \
                patch.object(hotseat, "read_current", return_value=None):
            self.assertEqual(hotseat.main(["--manual-lobby"]), 2)
        run.assert_not_called()

    def test_the_manual_path_names_no_screen_function(self) -> None:
        import ast
        import inspect
        names = set()
        for function in (hotseat.run_manual, hotseat.manual_stall_note, hotseat.manual_lobby_config):
            for node in ast.walk(ast.parse(textwrap.dedent(inspect.getsource(function)))):
                if isinstance(node, ast.Name):
                    names.add(node.id)
                elif isinstance(node, ast.Attribute):
                    names.add(node.attr)
        for name in ("set_up_game", "rescue_popup", "end_stalled_turn", "quit_civ", "launcher",
                     "park_upper_left", "fit_on_screen", "place_game", "read_screen", "click",
                     "apply_person_options", "clear_run_logs", "notify", "play", "popup_clear",
                     "operator_presence", "wait_for_hands_off", "launch"):
            self.assertNotIn(name, names, f"the manual path names {name}")


class ManualConfigTest(unittest.TestCase):
    def test_every_seat_is_installed_and_gated_on_this_harness(self) -> None:
        config = hotseat.manual_lobby_config(manual_args(), Path("/r"), Path("/r/o.sqlite"))
        self.assertTrue(config["RequireHarness"])
        self.assertEqual(config["HarnessRun"], TAG)
        self.assertEqual(config["HarnessFreshSeconds"], hotseat.HARNESS_FRESH_S)
        self.assertEqual(config["HotseatSeats"], hotseat.MANUAL_SEATS)
        self.assertEqual(config["HotseatHumanSeats"], [0])
        self.assertEqual(config["HotseatStubSeats"], [])
        self.assertEqual(config["HotseatNames"],
                         {str(s): f"CIVVIS jack {s}" for s in hotseat.MANUAL_SEATS})
        self.assertEqual(config["OrdersDb"], "/r/o.sqlite")
        # #5943: a person's game gets the cover and their hand-over pressed,
        # both gated on this harness in the mod (harness_gate_test.lua part 6).
        self.assertTrue(config["HotseatCover"] and config["HotseatAutoStart"])
        self.assertTrue(install.hotseat_cover_wanted(config))
        # And the cover's own: quiet, with a wait bar (asked otherwise, as asked).
        self.assertEqual((config["HotseatCoverSound"], config["HotseatCoverTimer"]), ("music", True))

    def test_nothing_is_set_on_the_persons_game(self) -> None:
        config = hotseat.manual_lobby_config(manual_args(), Path("/r"), Path("/r/o.sqlite"))
        for key in ("MaxTurns", "Difficulty", "PlayerDifficulty", "GameSpeed", "MapScript",
                    "MapSize", "Leader", "HumanPlayers"):
            self.assertIsNone(config[key], key)
        self.assertEqual(config["VictoriesOff"], [])
        for key in ("DebugTimeScale", "DebugTimeScaleAB", "VSyncABTurns"):
            self.assertIsNone(config[key], key)

    def test_the_seats_do_not_depend_on_any_count_the_person_gave(self) -> None:
        one = hotseat.manual_lobby_config(manual_args(players=2), Path("/r"), Path("/r/o"))
        six = hotseat.manual_lobby_config(manual_args(players=6), Path("/r"), Path("/r/o"))
        self.assertEqual(one["HotseatSeats"], six["HotseatSeats"])

    def test_the_stub_plays_row_one_for_a_test(self) -> None:
        config = hotseat.manual_lobby_config(manual_args(auto_human="stub"), Path("/r"), Path("/r/o"))
        self.assertEqual(config["HotseatStubSeats"], [0])
        self.assertEqual(config["HotseatHumanSeats"], [])
        self.assertFalse(install.hotseat_cover_wanted(config), "no person, no cover")

    def test_the_default_paths_carry_no_new_key(self) -> None:
        from test_civ6_hotseat import game_args
        config = hotseat.hotseat_config(game_args(), Path("/r"), Path("/r/o.sqlite"))
        for key in ("RequireHarness", "HarnessRun", "HarnessFreshSeconds"):
            self.assertNotIn(key, config)
        self.assertEqual(config["MaxTurns"], 250)

    def test_flags_the_lobby_decides_are_refused(self) -> None:
        for extra in (["--attach"], ["--resume", "x.Civ6Save"], ["--civvis-seats", "1"],
                      ["--victories-off", "VICTORY_DIPLOMATIC"]):
            with patch.object(hotseat, "run_manual") as run:
                self.assertEqual(hotseat.main(["--manual-lobby", *extra]), 2, extra)
            run.assert_not_called()


class PersonFacingInstallTest(unittest.TestCase):
    def install(self, config: dict) -> Path:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        with patch.object(install, "check_syntax", return_value=None):
            install._write_mod(Path(tmp.name), config)
        return Path(tmp.name)

    def test_no_create_game_default_is_changed(self) -> None:
        config = hotseat.manual_lobby_config(manual_args(), Path("/r"), Path("/r/o.sqlite"))
        out = self.install(config)
        tree = ET.fromstring((out / "CivvisControl.modinfo").read_text())
        self.assertIsNone(tree.find("./FrontEndActions"), "no UpdateDatabase of the setup screen")
        self.assertIsNotNone(tree.find("./InGameActions"))
        self.assertEqual(tree.findtext("./Properties/EnabledByDefault"), "1")
        contexts = [f.text for f in tree.findall(
            "./InGameActions/AddUserInterfaces[@id='CivvisControlAgentUI']/File")]
        self.assertEqual(contexts, [f"CivvisControlAgentSeat{s}.xml" for s in hotseat.MANUAL_SEATS])
        files = {f.text for f in tree.findall("./Files/File")}
        for action in tree.iter():
            for child in action.findall("File"):
                if action.tag != "Files":
                    self.assertIn(child.text, files, "every file an action names is listed")
        covers = [f.text for f in tree.findall(
            "./InGameActions/AddUserInterfaces[@id='CivvisHotseatCoverUI']/File")]
        self.assertEqual(covers, ["CivvisHotseatCover.xml"], "the person's cover is installed")
        self.assertIn("CivvisHotseatCover.lua", files)
        for script in ["CivvisControlAutoClose.lua", "CivvisControlHeartbeat.lua",
                       "CivvisHotseatCover.lua"] + [
                f"CivvisControlAgentSeat{s}.lua" for s in hotseat.MANUAL_SEATS]:
            head = (out / script).read_text().split("}\n", 1)[0]
            self.assertIn("RequireHarness = true,", head, script)
            self.assertIn(f'HarnessRun = "{TAG}",', head, script)
            self.assertIn("MaxTurns = nil,", head, "no turn limit set in the game: " + script)
            size = len((out / script).read_bytes())
            self.assertLess(size, install.LUA_SIZE_KNOWN_GOOD, script)

    STOCK_MENU = (b"-- shipped\r\nfunction OnHotSeat()\r\nend\r\nfunction OnShow()\r\nend\r\n"
                  b"function Initialize()\r\n\tContextPtr:SetShowHandler( OnShow );\r\nend\r\n"
                  b"Initialize();\r\n")

    def front_install(self, stock: bytes | None, **overrides) -> tuple[Path, dict]:
        config = hotseat.manual_lobby_config(manual_args(front_lobby=True, **overrides),
                                             Path("/r"), Path("/r/o.sqlite"))
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        menu = Path(tmp.name) / "MainMenu.lua"
        if stock is not None:
            menu.write_bytes(stock)
        with patch.object(install, "stock_front_menu", return_value=menu):
            return self.install(config), config

    def test_the_front_lobby_is_off_unless_asked_for(self) -> None:
        config = hotseat.manual_lobby_config(manual_args(), Path("/r"), Path("/r/o.sqlite"))
        self.assertNotIn("FrontLobby", config)
        self.assertNotIn("FrontLobbyAt", config)
        self.assertIsNone(install.front_menu(config, self.STOCK_MENU))
        out = self.install(config)
        self.assertFalse((out / install.FRONT_MENU).exists())
        self.assertFalse((out / "CivvisFrontLobby.lua").exists(), "never a file of its own")

    def test_the_front_lobby_is_this_installs_own_menu_with_the_hook_appended(self) -> None:
        before = int(time.time())
        out, config = self.front_install(self.STOCK_MENU)
        self.assertIs(config["FrontLobby"], True)
        self.assertGreaterEqual(config["FrontLobbyAt"], before)
        menu = (out / install.FRONT_MENU).read_bytes()
        self.assertTrue(menu.startswith(self.STOCK_MENU), "the shipped script, byte for byte")
        added = menu[len(self.STOCK_MENU):].decode("utf-8")
        hook = (install.MOD_SOURCE / "CivvisFrontLobby.lua").read_text(encoding="utf-8")
        self.assertTrue(added.endswith(hook))
        settings = added[:-len(hook)].strip()
        self.assertEqual(settings, "CivvisFrontLobbyConfig = { "
                         f"ArmedAt = {config['FrontLobbyAt']}, "
                         f"WindowSeconds = {install.FRONT_LOBBY_WINDOW_S}, "
                         "Seats = { 1, 2, 3, 4, 5 }, "
                         'Names = { [1] = "CIVVIS 1", [2] = "CIVVIS 2", [3] = "CIVVIS 3", [4] = "CIVVIS 4", [5] = "CIVVIS 5" } };')
        self.assertFalse((out / "CivvisFrontLobby.lua").exists(), "never a file of its own")

        tree = ET.fromstring((out / "CivvisControl.modinfo").read_text())
        front = tree.find("./FrontEndActions")
        self.assertEqual([child.tag for child in front], ["ImportFiles"],
                         "one file import, and no UpdateDatabase of the setup screen")
        self.assertEqual([f.text for f in front.findall("./ImportFiles/File")], [install.FRONT_MENU])
        self.assertEqual(front.findtext("./ImportFiles/Properties/LoadOrder"), "9999")
        files = [f.text for f in tree.findall("./Files/File")]
        self.assertEqual(files.count(install.FRONT_MENU), 1)
        for action in tree.iter():
            for child in action.findall("File"):
                if action.tag != "Files":
                    self.assertIn(child.text, files, "every file an action names is listed")
        self.assertIsNotNone(tree.find("./InGameActions"))

    def test_the_front_lobby_is_left_out_where_it_would_not_fit(self) -> None:
        """No menu script, or not the one the hook was written against: the
        install is exactly the by-hand one."""
        for stock in (None, b"", b"function OnShow()\nend\nContextPtr:SetShowHandler( OnShow );\n",
                      self.STOCK_MENU.replace(b"ContextPtr:SetShowHandler( OnShow )", b"")):
            out, config = self.front_install(stock)
            self.assertIs(config["FrontLobby"], True)
            self.assertFalse((out / install.FRONT_MENU).exists(), stock)
            tree = ET.fromstring((out / "CivvisControl.modinfo").read_text())
            self.assertIsNone(tree.find("./FrontEndActions"), stock)
            self.assertNotIn(install.FRONT_MENU, [f.text for f in tree.findall("./Files/File")])
        config = hotseat.manual_lobby_config(manual_args(front_lobby=True), Path("/r"), Path("/r/o"))
        self.assertIsNotNone(install.front_menu(config, self.STOCK_MENU))
        for broken in ({"FrontLobbyAt": None}, {"FrontLobbyAt": "soon"}, {"RequireHarness": False},
                       {"HotseatSeats": []}):
            self.assertIsNone(install.front_menu({**config, **broken}, self.STOCK_MENU), broken)

    def test_the_rows_the_player_picked_named_for_their_agents(self) -> None:
        """The CIVVIS window's seat picker: rows 1, 2 and 4 CIVVIS's (row 2 and
        row 4 the same agent), row 3 and 5 Civ VI's own AI."""
        args = manual_args(front_lobby=True, agents="holy,siege,jack,holy,tourist",
                           front_seats="4,1,2")
        self.assertIsNone(hotseat.read_people_flags(args))
        self.assertIsNone(hotseat.read_front_seats(args))
        self.assertEqual(args.front_seats, [1, 2, 4])
        config = hotseat.manual_lobby_config(args, Path("/r"), Path("/r/o"))
        self.assertEqual(config["FrontLobbySeats"], [1, 2, 4])
        self.assertEqual(config["HotseatSeats"], [1, 2, 3, 4, 5], "every seat keeps its context")
        menu = install.front_menu(config, self.STOCK_MENU).decode("utf-8")
        self.assertIn('Seats = { 1, 2, 4 }, Names = { [1] = "CIVVIS HolyRoller 1", '
                      '[2] = "CIVVIS SiegeTheDay", [4] = "CIVVIS HolyRoller 2" } };', menu)

    def test_the_rows_left_to_civ_vi_are_not_called_a_setup_fault(self) -> None:
        """The first whole round: rows 4 and 6 (seats 3 and 5) were given to
        Civ VI's own AI, so they take no hand-over turn. Their workers stop
        and no warning tells the person to set the game up again."""
        args = manual_args(front_lobby=True, front_seats=[1, 2, 4])
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            lines: list[str] = []
            monitor = hotseat.Monitor(run_dir, TAG, [1, 2, 3, 4, 5], args, lines.append)
            self.addCleanup(monitor.close)
            with (run_dir / "events.jsonl").open("a") as out:
                for turn, player in ((1, 0), (1, 1), (1, 2), (1, 4), (2, 0)):
                    out.write(json.dumps({"kind": "hotseat_turn", "phase": "begin",
                                          "player": player, "turn": turn,
                                          "human": player == 0}) + "\n")
            with patch("sys.stdout", new=io.StringIO()):
                monitor.poll()
            self.assertEqual(monitor.take_unseated(), [3, 5])
            self.assertFalse([line for line in lines if line.startswith("⚠")], lines)
            self.assertIn("row 4 and row 6: Civ VI's own AI, as chosen, so their decision "
                          "workers are stopped", lines)
            self.assertIn("seats verified: every CIVVIS seat (row 2, row 3 and row 5) took "
                          "turn 1 as a Hot Seat human", lines)

    def test_front_seats_are_checked(self) -> None:
        for given, front in (("0,1", True), ("6", True), ("", True), ("x", True), ("1,2", False)):
            args = manual_args(front_lobby=front, front_seats=given or None)
            if given:
                self.assertIsNotNone(hotseat.read_front_seats(args), given)
        args = manual_args(front_lobby=True)
        self.assertIsNone(hotseat.read_front_seats(args))
        self.assertNotIn("FrontLobbySeats", hotseat.manual_lobby_config(args, Path("/r"), Path("/o")))
        menu = install.front_menu(hotseat.manual_lobby_config(args, Path("/r"), Path("/o")),
                                  self.STOCK_MENU).decode("utf-8")
        self.assertIn('Seats = { 1, 2, 3, 4, 5 }, Names = { [1] = "CIVVIS 1", [2] = "CIVVIS 2", [3] = "CIVVIS 3", [4] = "CIVVIS 4", [5] = "CIVVIS 5" } };', menu,
                      "no agents named: CIVVIS and the row's place")

    def test_a_row_keeps_one_name_from_the_staging_room_into_the_game(self) -> None:
        """Live 2026-12-03 (both quick games' lobby records): the staging room
        said "CIVVIS 1" to "CIVVIS 5" and each seat then renamed itself
        "CIVVIS jack N" on its first turn; with the picker, two rows the
        staging room numbered ("CIVVIS HolyRoller 1", "2") both became
        "CIVVIS HolyRoller" in the game."""
        def claimed(out: Path, seat: int) -> str:
            script = (out / f"{install.HOTSEAT_AGENT.format(seat=seat)}.lua").read_text()
            return re.search(r'HotseatName = ("[^"]*"|nil),', script).group(1)

        out, config = self.front_install(self.STOCK_MENU)
        self.assertEqual(config["HotseatNames"]["3"], "CIVVIS jack 3", "the harness's own name")
        menu = (out / install.FRONT_MENU).read_text(encoding="utf-8")
        for seat in hotseat.MANUAL_SEATS:
            self.assertEqual(claimed(out, seat), f'"CIVVIS {seat}"')
            self.assertIn(f'[{seat}] = "CIVVIS {seat}"', menu, "the same name the hook is told")

        out, config = self.front_install(self.STOCK_MENU, front_seats=[1, 2, 4],
                                         agents=["holy", "siege", "jack", "holy", "tourist"])
        menu = (out / install.FRONT_MENU).read_text(encoding="utf-8")
        for seat, name in ((1, "CIVVIS HolyRoller 1"), (2, "CIVVIS SiegeTheDay"),
                           (4, "CIVVIS HolyRoller 2")):
            self.assertEqual(claimed(out, seat), f'"{name}"')
            self.assertIn(f'[{seat}] = "{name}"', menu)
        self.assertEqual(claimed(out, 3), '"CIVVIS JackOfAllTrades"',
                         "a row left to Civ VI never takes a turn: its seat keeps the harness's name")

        out, _ = self.front_install(self.STOCK_MENU, front_seats=[3])
        self.assertEqual(claimed(out, 3), '"CIVVIS"', "a single opponent is CIVVIS")
        self.assertIn('Seats = { 3 }, Names = { [3] = "CIVVIS" }',
                      (out / install.FRONT_MENU).read_text(encoding="utf-8"))

        # No front lobby asked for, and the operator's table: the harness's names, as before.
        config = hotseat.manual_lobby_config(manual_args(), Path("/r"), Path("/r/o"))
        self.assertEqual(claimed(self.install(config), 2), '"CIVVIS jack 2"')
        self.assertEqual(install.front_row_names(config), {})
        from test_civ6_hotseat import game_args
        table = hotseat.hotseat_config(game_args(), Path("/r"), Path("/r/o"))
        table.update({"FrontLobby": True, "FrontLobbyAt": int(time.time())})
        self.assertEqual(install.front_row_names(table), {}, "never an operator's table")

    def test_a_workshop_copy_is_handed_the_settings_and_nothing_is_installed(self) -> None:
        config = hotseat.manual_lobby_config(manual_args(front_lobby=True, see_through=True),
                                             Path("/r"), Path("/r/o.sqlite"))
        config["HotseatSeeThrough"] = True
        lines: list[str] = []
        with tempfile.TemporaryDirectory() as tmp:
            db = Path(tmp) / "c.sqlite"
            with patch.object(hotseat.workshop, "shared_db", return_value=db), \
                    patch.object(hotseat.modinstall, "mod_present", return_value=True), \
                    patch.object(hotseat.modinstall, "uninstall", return_value=True) as removed, \
                    patch.object(hotseat.modinstall, "install",
                                 side_effect=AssertionError("installed")):
                target = hotseat.publish_to_workshop(config, Path("/ws/123"), lines.append)
            self.assertEqual(target, Path("/ws/123"))
            removed.assert_called_once()
            with closing(sqlite3.connect(db)) as con:
                tags = dict(con.execute("SELECT seat, value FROM config WHERE key = 'RunTag'"))
        self.assertEqual(tags[-1], config["RunTag"])
        self.assertEqual(tags[3], f"{config['RunTag']}-p3")
        self.assertIs(config["FrontLobby"], False)
        self.assertIs(config["HotseatSeeThrough"], False)
        self.assertNotIn("FrontLobbyAt", config)
        said = "\n".join(lines)
        self.assertIn("has no front lobby", said)
        self.assertIn("has no see-through wait", said)
        self.assertIn("removed an older CIVVIS install", said)

    def test_run_manual_asks_for_a_workshop_copy_before_installing(self) -> None:
        source = Path(hotseat.__file__).read_text(encoding="utf-8")
        body = source[source.index("def run_manual("):]
        body = body[:body.index("\ndef ")]
        self.assertLess(body.index("workshop.copy_in_use()"), body.index("modinstall.install(config)"))
        self.assertIn("workshop.withdraw()", body)

    STOCK_SETUP = (b"-- shipped\r\nfunction OnConfirmClick()\r\n\tNetwork.HostGame(1);\r\nend\r\n"
                   b"function OnShow()\r\nend\r\nContextPtr:SetShowHandler(OnShow);\r\n"
                   b"ContextPtr:SetInputHandler(OnInputHandler);\r\n")
    STOCK_ROOM = (b"-- shipped\r\nfunction OnReadyButton()\r\n\tNetwork.LaunchGame();\r\nend\r\n"
                  b"function OnShow()\r\nend\r\nContextPtr:SetShowHandler(OnShow);\r\n"
                  b"ContextPtr:SetInputHandler( OnInputHandler, true );\r\n")

    def quick_install(self, setup: bytes | None, room: bytes | None,
                      **overrides) -> tuple[Path, dict]:
        """A `--quick-game` install over a game folder holding these scripts."""
        config = hotseat.manual_lobby_config(
            manual_args(front_lobby=True, quick_game=True, **overrides),
            Path("/r"), Path("/r/o.sqlite"))
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        front = Path(tmp.name)
        (front / "Multiplayer").mkdir()
        (front / install.FRONT_MENU).write_bytes(self.STOCK_MENU)
        for name, shipped in ((install.FRONT_SETUP, setup), (install.FRONT_ROOM, room)):
            if shipped is not None:
                (front / "Multiplayer" / name).write_bytes(shipped)
        with patch.object(install, "stock_front_menu", return_value=front / install.FRONT_MENU):
            return self.install(config), config

    def test_a_quick_game_rides_on_three_of_this_installs_own_scripts(self) -> None:
        out, config = self.quick_install(self.STOCK_SETUP, self.STOCK_ROOM)
        self.assertIs(config["FrontLobbyQuick"], True)
        hook = (install.MOD_SOURCE / "CivvisFrontLobby.lua").read_text(encoding="utf-8")
        head = ("CivvisFrontLobbyConfig = { "
                f"ArmedAt = {config['FrontLobbyAt']}, "
                f"WindowSeconds = {install.FRONT_LOBBY_WINDOW_S}, "
                "Seats = { 1, 2, 3, 4, 5 }, "
                'Names = { [1] = "CIVVIS 1", [2] = "CIVVIS 2", [3] = "CIVVIS 3", [4] = "CIVVIS 4", [5] = "CIVVIS 5" }, Quick = true'
                f", Table = {install.lua_value(hotseat.QUICK_TABLE)}"
                f", Modes = {install.lua_value(list(hotseat.QUICK_MODES))}")
        for name, shipped, role in ((install.FRONT_MENU, self.STOCK_MENU, ""),
                                    (install.FRONT_SETUP, self.STOCK_SETUP, ', Role = "setup"'),
                                    (install.FRONT_ROOM, self.STOCK_ROOM, ', Role = "room"')):
            script = (out / name).read_bytes()
            self.assertTrue(script.startswith(shipped), f"{name}: the shipped script, byte for byte")
            added = script[len(shipped):].decode("utf-8")
            self.assertTrue(added.endswith(hook), name)
            self.assertEqual(added[:-len(hook)].strip(), head + role + " };", name)
        tree = ET.fromstring((out / "CivvisControl.modinfo").read_text())
        front = tree.find("./FrontEndActions")
        self.assertEqual([child.tag for child in front], ["ImportFiles"])
        self.assertEqual([f.text for f in front.findall("./ImportFiles/File")],
                         list(install.FRONT_FILES))
        files = [f.text for f in tree.findall("./Files/File")]
        for name in install.FRONT_FILES:
            self.assertEqual(files.count(name), 1, name)

    def test_a_quick_game_is_all_three_scripts_or_the_plain_front_lobby(self) -> None:
        """A setup page or staging room script that is missing, or not the one
        the hook presses: Confirm Settings and Start Game stay the player's,
        and nothing of the quick game is installed."""
        plain, _ = self.front_install(self.STOCK_MENU)
        for setup, room in ((None, self.STOCK_ROOM), (self.STOCK_SETUP, None),
                            (self.STOCK_SETUP.replace(b"OnConfirmClick", b"OnConfirm"), self.STOCK_ROOM),
                            (self.STOCK_SETUP, self.STOCK_ROOM.replace(b"Network.LaunchGame", b"Launch")),
                            (self.STOCK_SETUP.replace(b"ContextPtr:SetShowHandler(OnShow)", b""),
                             self.STOCK_ROOM),
                            # An input handler registered another way than the hook re-registers it.
                            (self.STOCK_SETUP.replace(b"(OnInputHandler)", b"(OnInputHandler, true)"),
                             self.STOCK_ROOM),
                            (self.STOCK_SETUP, self.STOCK_ROOM.replace(b", true )", b" )"))):
            out, config = self.quick_install(setup, room)
            self.assertIs(config["FrontLobbyQuick"], True)
            self.assertFalse((out / install.FRONT_SETUP).exists())
            self.assertFalse((out / install.FRONT_ROOM).exists())
            menu = (out / install.FRONT_MENU).read_text(encoding="utf-8")
            self.assertNotIn("Quick = true", menu)
            self.assertNotIn("Role =", menu)
            tree = ET.fromstring((out / "CivvisControl.modinfo").read_text())
            self.assertEqual([f.text for f in tree.findall("./FrontEndActions/ImportFiles/File")],
                             [install.FRONT_MENU])
            self.assertEqual((out / "CivvisControl.modinfo").read_text(),
                             (plain / "CivvisControl.modinfo").read_text(),
                             "the modinfo is the plain front lobby's")

    def test_a_quick_game_is_off_unless_asked_for_and_needs_the_front_lobby(self) -> None:
        config = hotseat.manual_lobby_config(manual_args(front_lobby=True), Path("/r"), Path("/r/o"))
        self.assertNotIn("FrontLobbyQuick", config)
        scripts = install.front_scripts(config, {install.FRONT_MENU: self.STOCK_MENU,
                                                 install.FRONT_SETUP: self.STOCK_SETUP,
                                                 install.FRONT_ROOM: self.STOCK_ROOM})
        self.assertEqual(list(scripts), [install.FRONT_MENU])
        self.assertEqual(scripts[install.FRONT_MENU], install.front_menu(config, self.STOCK_MENU))
        alone = manual_args(quick_game=True)
        self.assertIn("--front-lobby", hotseat.read_front_seats(alone))
        self.assertNotIn("FrontLobbyQuick",
                         hotseat.manual_lobby_config(alone, Path("/r"), Path("/r/o")))
        self.assertIsNone(hotseat.read_front_seats(manual_args(front_lobby=True, quick_game=True)))

    def test_a_quick_game_seats_only_the_rows_the_player_picked(self) -> None:
        out, _ = self.quick_install(self.STOCK_SETUP, self.STOCK_ROOM, front_seats=[1, 2, 4])
        for name in install.FRONT_FILES:
            self.assertIn('Seats = { 1, 2, 4 }, Names = { [1] = "CIVVIS 1", [2] = "CIVVIS 2", '
                          '[4] = "CIVVIS 3" }, Quick = true',
                          (out / name).read_text(encoding="utf-8"), name)

    def test_the_quick_steps_say_nothing_is_left_and_what_to_do_if_it_stops(self) -> None:
        said = hotseat.QUICK_STEPS.format(start=hotseat.START_CIV, most=len(hotseat.MANUAL_SEATS),
                                          table=hotseat_options.QUICK_TABLE_WORDS)
        for words in ("Nothing else", "our", "single-player game", hotseat_options.QUICK_TABLE_WORDS,
                      "no AI cheats or difficulty bonuses", "starts the game by itself",
                      "Confirm Settings", "Start Game"):
            self.assertIn(words, " ".join(said.split()))

    def test_a_quick_game_is_our_single_player_table(self) -> None:
        """Operator 2026-12-07: the playtest as close as possible to our single
        player settings. The table the quick game sets is the ladder's: Small
        Continents (six players), Standard start positions, Online speed, Lv 8
        Deity, no game modes."""
        self.assertEqual(hotseat.QUICK_TABLE, {
            "Map": "Continents.lua", "MapSize": "MAPSIZE_SMALL", "StartPosition": 2,
            "GameSpeed": "GAMESPEED_ONLINE", "Difficulty": "DIFFICULTY_DEITY", "ModesOff": True})
        self.assertEqual(list(hotseat.QUICK_MODES), list(hotseat.play.GAME_MODES))
        # The same map the single-player lane sets up (civ6_civvis_climb's own
        # defaults; T11 and the live seat add Deity) at the speed every lane
        # game plays.
        climb = (Path(hotseat.__file__).parent / "civ6_civvis_climb.py").read_text(encoding="utf-8")
        for flag, key in (("--map", "Map"), ("--map-size", "MapSize")):
            default = re.search(rf'ap\.add_argument\("{flag}", default="([^"]+)"', climb)
            self.assertIsNotNone(default, flag)
            self.assertEqual(default.group(1), hotseat.QUICK_TABLE[key], flag)
        self.assertEqual(hotseat.play.game_speed.DEFAULT_SPEED, hotseat.QUICK_TABLE["GameSpeed"])
        # The ladder never sets a start position, so its games keep Civ VI's
        # single-player default (SetupParameters.xml: Standard, 2); Hot Seat's
        # own is Balanced (1).
        play_source = Path(hotseat.play.__file__).read_text(encoding="utf-8")
        for name, source in (("civ6_civvis_climb.py", climb), ("civ6_play.py", play_source)):
            self.assertNotIn("StartPosition", source, name)
            self.assertNotRegex(source, r'SetValue\(\s*["\']start["\']', name)
        config = hotseat.manual_lobby_config(manual_args(front_lobby=True, quick_game=True),
                                             Path("/r"), Path("/r/o"))
        self.assertEqual(config["FrontLobbyTable"],
                         dict(hotseat.QUICK_TABLE, Modes=list(hotseat.play.GAME_MODES)))
        self.assertNotIn("HotseatAgentCheatLevels", config,
                         "quick games attach no AI cheats to CIVVIS seats by default")
        self.assertNotIn("HotseatAgentCheatNewGame", config)
        picked = hotseat.manual_lobby_config(
            manual_args(front_lobby=True, quick_game=True, front_seats=[1, 2, 4]),
            Path("/r"), Path("/r/o"))
        self.assertNotIn("HotseatAgentCheatLevels", picked,
                         "partial CIVVIS tables also attach no AI cheats by default")
        opted_in = hotseat.manual_lobby_config(
            manual_args(front_lobby=True, quick_game=True, front_seats=[1, 2, 4],
                        agent_cheat_level=[4]),
            Path("/r"), Path("/r/o"))
        self.assertEqual(opted_in["HotseatAgentCheatLevels"], {"1": 4, "2": 4, "4": 4},
                         "explicit --agent-cheat-level still opts in for CIVVIS seats only")
        self.assertIs(opted_in["HotseatAgentCheatNewGame"], True)
        for plain in (manual_args(), manual_args(front_lobby=True)):
            config = hotseat.manual_lobby_config(plain, Path("/r"), Path("/r/o"))
            self.assertNotIn("FrontLobbyTable", config, "a game set up by hand keeps the page")
            self.assertNotIn("HotseatAgentCheatLevels", config, "and no bonus follows its rows")

    def test_the_quick_games_table_is_read_back_from_the_game(self) -> None:
        """A setting sent is read back where it lands: the started game's own
        record (`hotseat_lobby`, CivvisControlHeartbeat.lua) against the table."""
        def lobby(**over):
            players = [{"id": seat, "slot": "human", "difficulty": "DIFFICULTY_DEITY"}
                       for seat in range(6)]
            event = {"map": "Continents.lua", "size": "MAPSIZE_SMALL", "start": 2,
                     "speed": "GAMESPEED_ONLINE", "players": players}
            event.update(over)
            return event
        self.assertEqual(hotseat.quick_table_read_back(lobby()), [])
        self.assertEqual(hotseat.quick_table_read_back(lobby(map="../Maps/Continents.lua")), [])
        prince = lobby()
        prince["players"][0]["difficulty"] = "DIFFICULTY_PRINCE"
        prince["players"][3]["difficulty"] = None
        self.assertEqual(hotseat.quick_table_read_back(prince),
                         ["rows 1, 4 not at DIFFICULTY_DEITY"])
        self.assertEqual(hotseat.quick_table_read_back(lobby(map="Pangaea.lua", size="MAPSIZE_TINY",
                                                             start=1, speed=None)),
                         ["map Pangaea.lua (ours Continents.lua)",
                          "size MAPSIZE_TINY (ours MAPSIZE_SMALL)",
                          "start 1 (ours 2)",
                          "speed ? (ours GAMESPEED_ONLINE)"])
        self.assertEqual(hotseat.quick_table_read_back(lobby(start=None)), ["start ? (ours 2)"],
                         "a game that does not say its start position is not taken as ours")
        custom_table = {"Map": "Pangaea.lua", "MapSize": "MAPSIZE_TINY", "StartPosition": 2,
                        "GameSpeed": "GAMESPEED_STANDARD", "Difficulty": "DIFFICULTY_PRINCE",
                        "Leader": "LEADER_TRAJAN", "ModesOff": True}
        custom_lobby = lobby(map="Pangaea.lua", size="MAPSIZE_TINY", speed="GAMESPEED_STANDARD")
        for row in custom_lobby["players"]:
            row["difficulty"] = "DIFFICULTY_PRINCE"
        custom_lobby["players"][0]["leader"] = "LEADER_TRAJAN"
        self.assertEqual(hotseat.quick_table_read_back(custom_lobby, custom_table), [])
        custom_lobby["players"][0]["leader"] = "LEADER_GANDHI"
        self.assertEqual(hotseat.quick_table_read_back(custom_lobby, custom_table),
                         ["leader LEADER_GANDHI (ours LEADER_TRAJAN)"])
        # Low-difficulty quick tables keep CIVVIS human rows at DIFFICULTY_PRINCE
        # so Civ VI does not grant PLAYER_IS_LOW_DIFFICULTY_HUMAN bonuses.
        low_table = {**hotseat.QUICK_TABLE, "Difficulty": "DIFFICULTY_SETTLER"}
        low_lobby = lobby(players=[
            {"id": 0, "slot": "human", "difficulty": "DIFFICULTY_SETTLER"},
            {"id": 1, "slot": "human", "difficulty": "DIFFICULTY_PRINCE"},
            {"id": 2, "slot": "ai", "difficulty": "DIFFICULTY_SETTLER"},
        ])
        self.assertEqual(hotseat.quick_table_read_back(low_lobby, low_table), [])
        low_lobby["players"][1]["difficulty"] = "DIFFICULTY_SETTLER"
        self.assertEqual(hotseat.quick_table_read_back(low_lobby, low_table),
                         ["row 2 not at DIFFICULTY_SETTLER"])
        source = Path(hotseat.__file__).read_text(encoding="utf-8")
        self.assertIn('differs = quick_table_read_back(event, config["FrontLobbyTable"])', source,
                      "the manual run reads it back when the game's record arrives")

    def test_a_quick_game_takes_the_top_setup_selections_and_caps_small_maps(self) -> None:
        """The initial screen exposes Civ VI's five top Create Game selections:
        leader, difficulty, speed, map type, and map size."""
        for bad in (
            dict(quick_game=False, quick_speed="GAMESPEED_QUICK"),
            dict(quick_game=True, quick_leader="not-a-leader"),
            dict(quick_game=True, quick_map="no_extension"),
        ):
            self.assertIsNotNone(hotseat.read_front_seats(manual_args(front_lobby=True, **bad)), bad)
        random_leader = manual_args(front_lobby=True, quick_game=True, quick_leader="random")
        self.assertIsNone(hotseat.read_front_seats(random_leader))
        self.assertIsNone(random_leader.quick_leader)

        custom = manual_args(front_lobby=True, quick_game=True, quick_leader="LEADER_TRAJAN",
                             quick_difficulty="DIFFICULTY_PRINCE", quick_speed="GAMESPEED_STANDARD",
                             quick_map="Pangaea.lua", quick_map_size="MAPSIZE_TINY")
        self.assertIsNone(hotseat.read_front_seats(custom))
        config = hotseat.manual_lobby_config(custom, Path("/r"), Path("/r/o"))
        self.assertEqual(config["FrontLobbyTable"], {
            "Map": "Pangaea.lua", "MapSize": "MAPSIZE_TINY", "StartPosition": 2,
            "GameSpeed": "GAMESPEED_STANDARD", "Difficulty": "DIFFICULTY_PRINCE",
            "Leader": "LEADER_TRAJAN", "ModesOff": True, "Modes": list(hotseat.play.GAME_MODES),
        })
        self.assertEqual(config["FrontLobbySeats"], [1, 2, 3],
                         "Tiny has 4 players (rows 0..3), so seats past row 3 are omitted")
        self.assertNotIn("HotseatAgentCheatLevels", config)

        duel = manual_args(front_lobby=True, quick_game=True, quick_map_size="MAPSIZE_DUEL")
        self.assertIsNone(hotseat.read_front_seats(duel))
        duel_cfg = hotseat.manual_lobby_config(duel, Path("/r"), Path("/r/o"))
        self.assertEqual(duel_cfg["FrontLobbySeats"], [1], "Duel has 2 players (rows 0..1)")
        self.assertNotIn("HotseatAgentCheatLevels", duel_cfg)

        huge = manual_args(front_lobby=True, quick_game=True, quick_map_size="MAPSIZE_HUGE")
        self.assertIsNone(hotseat.read_front_seats(huge))
        huge_cfg = hotseat.manual_lobby_config(huge, Path("/r"), Path("/r/o"))
        self.assertNotIn("FrontLobbySeats", huge_cfg, "Huge keeps all 5 CIVVIS seats")
        self.assertNotIn("HotseatAgentCheatLevels", huge_cfg)

        out, _ = self.quick_install(self.STOCK_SETUP, self.STOCK_ROOM,
                                    quick_leader="LEADER_TRAJAN",
                                    quick_speed="GAMESPEED_QUICK",
                                    quick_map="Pangaea.lua",
                                    quick_map_size="MAPSIZE_TINY",
                                    quick_difficulty="DIFFICULTY_KING")
        room = (out / install.FRONT_ROOM).read_text(encoding="utf-8")
        self.assertIn('["Leader"] = "LEADER_TRAJAN"', room)
        self.assertIn('["GameSpeed"] = "GAMESPEED_QUICK"', room)
        self.assertIn('["Difficulty"] = "DIFFICULTY_KING"', room)
        self.assertIn("Seats = { 1, 2, 3 }", room)

    def test_crowded_quick_players_and_per_seat_difficulties(self) -> None:
        """`--quick-players` and `--quick-seat-difficulties` support crowded
        tables (e.g. 7 players on 4P Tiny Pangaea with mixed Firaxis AI levels)."""
        for bad in (
            dict(quick_game=False, quick_players=7),
            dict(quick_game=False, quick_seat_difficulties="4=DIFFICULTY_DEITY"),
            dict(quick_game=True, quick_players=1),
            dict(quick_game=True, quick_players=13),
            dict(quick_game=True, quick_seat_difficulties=""),
            dict(quick_game=True, quick_seat_difficulties="bad"),
            dict(quick_game=True, quick_seat_difficulties="12=DIFFICULTY_DEITY"),
            dict(quick_game=True, quick_seat_difficulties="4=DIFFICULTY_BOGUS"),
        ):
            self.assertIsNotNone(hotseat.read_front_seats(manual_args(front_lobby=True, **bad)), bad)

        crowded = manual_args(
            front_lobby=True, quick_game=True,
            quick_map="Pangaea.lua", quick_map_size="MAPSIZE_TINY",
            quick_players=7, quick_difficulty="DIFFICULTY_PRINCE",
            quick_seat_difficulties="4=DIFFICULTY_DEITY,5=DIFFICULTY_DEITY,6=DIFFICULTY_PRINCE",
            front_seats="1,2,3", agents=["holy", "tourist", "jack", "jack", "jack"],
        )
        self.assertIsNone(hotseat.read_front_seats(crowded))
        config = hotseat.manual_lobby_config(crowded, Path("/r"), Path("/r/o"))
        self.assertEqual(config["FrontLobbyTable"], {
            "Map": "Pangaea.lua", "MapSize": "MAPSIZE_TINY", "StartPosition": 2,
            "GameSpeed": "GAMESPEED_ONLINE", "Difficulty": "DIFFICULTY_PRINCE",
            "Players": 7,
            "SeatDifficulties": {
                "4": "DIFFICULTY_DEITY",
                "5": "DIFFICULTY_DEITY",
                "6": "DIFFICULTY_PRINCE",
            },
            "ModesOff": True, "Modes": list(hotseat.play.GAME_MODES),
        })
        self.assertEqual(config["FrontLobbySeats"], [1, 2, 3])
        self.assertNotIn("HotseatAgentCheatLevels", config)
        self.assertIn("7 players on a Tiny Pangaea map at Online speed",
                      hotseat.quick_table_words(config["FrontLobbyTable"]))
        self.assertIn("mixed difficulties (base Prince)",
                      hotseat.quick_table_words(config["FrontLobbyTable"]))

        # A crowded 7-player Tiny table keeps all 5 CIVVIS seats when requested
        # (not clipped to Tiny's default 4 players).
        five_civvis = manual_args(
            front_lobby=True, quick_game=True,
            quick_map="Pangaea.lua", quick_map_size="MAPSIZE_TINY",
            quick_players=7, quick_difficulty="DIFFICULTY_PRINCE",
            quick_seat_difficulties="6=DIFFICULTY_DEITY",
        )
        self.assertIsNone(hotseat.read_front_seats(five_civvis))
        five_cfg = hotseat.manual_lobby_config(five_civvis, Path("/r"), Path("/r/o"))
        self.assertNotIn("FrontLobbySeats", five_cfg, "all 5 MANUAL_SEATS fit on a 7-player Tiny table")

        # Read-back verifies player count and per-seat difficulties.
        good_lobby = {
            "map": "Pangaea.lua", "size": "MAPSIZE_TINY", "start": 2, "speed": "GAMESPEED_ONLINE",
            "players": [
                {"id": 0, "slot": "human", "difficulty": "DIFFICULTY_PRINCE"},
                {"id": 1, "slot": "human", "difficulty": "DIFFICULTY_PRINCE"},
                {"id": 2, "slot": "human", "difficulty": "DIFFICULTY_PRINCE"},
                {"id": 3, "slot": "human", "difficulty": "DIFFICULTY_PRINCE"},
                {"id": 4, "slot": "computer", "difficulty": "DIFFICULTY_DEITY"},
                {"id": 5, "slot": "computer", "difficulty": "DIFFICULTY_DEITY"},
                {"id": 6, "slot": "computer", "difficulty": "DIFFICULTY_PRINCE"},
            ],
        }
        self.assertEqual(hotseat.quick_table_read_back(good_lobby, config["FrontLobbyTable"]), [])
        short_lobby = {**good_lobby, "players": good_lobby["players"][:-1]}
        self.assertIn("players 6 (ours 7)",
                      hotseat.quick_table_read_back(short_lobby, config["FrontLobbyTable"]))
        wrong_diff_lobby = {
            **good_lobby,
            "players": [
                {**p, "difficulty": "DIFFICULTY_PRINCE"} if p["id"] == 4 else p
                for p in good_lobby["players"]
            ],
        }
        self.assertEqual(
            hotseat.quick_table_read_back(wrong_diff_lobby, config["FrontLobbyTable"]),
            ["difficulty mismatch (row 5 expected DIFFICULTY_DEITY)"],
        )

        # Installed Lua carries Players and SeatDifficulties cleanly.
        out, _ = self.quick_install(
            self.STOCK_SETUP, self.STOCK_ROOM,
            quick_map="Pangaea.lua", quick_map_size="MAPSIZE_TINY",
            quick_players=7, quick_difficulty="DIFFICULTY_PRINCE",
            quick_seat_difficulties={"4": "DIFFICULTY_DEITY", "5": "DIFFICULTY_DEITY",
                                     "6": "DIFFICULTY_PRINCE"},
            front_seats=[1, 2, 3],
        )
        menu = (out / install.FRONT_MENU).read_text(encoding="utf-8")
        self.assertIn('["Players"] = 7', menu)
        self.assertIn('["SeatDifficulties"] = { ["4"] = "DIFFICULTY_DEITY"', menu)
        self.assertIn("Seats = { 1, 2, 3 }", menu)

    def test_a_quick_game_installs_no_ai_bonuses_by_default(self) -> None:
        out, _ = self.quick_install(self.STOCK_SETUP, self.STOCK_ROOM)
        self.assertFalse((out / f"{install.HOTSEAT_HANDICAP}.lua").exists())
        self.assertFalse((out / f"{install.HOTSEAT_HANDICAP}.sql").exists())
        self.assertNotIn(f"{install.HOTSEAT_HANDICAP}.lua", (out / "CivvisControl.modinfo").read_text())
        installed = json.loads((out / "config.json").read_text())
        self.assertNotIn("HotseatAgentCheatLevels", installed)
        self.assertNotIn("HotseatAgentCheatNewGame", installed)
        # Explicit --agent-cheat-level still installs the handicap script when requested.
        out_opt, _ = self.quick_install(self.STOCK_SETUP, self.STOCK_ROOM, agent_cheat_level=[4])
        script = (out_opt / f"{install.HOTSEAT_HANDICAP}.lua").read_text(encoding="utf-8")
        self.assertIn('["1"] = 4', script)
        # An install that cannot carry the quick game's setup script drops any
        # row-level bonuses and omits the quick table.
        out_plain, _ = self.quick_install(self.STOCK_SETUP.replace(b"OnConfirmClick", b"OnConfirm"),
                                          self.STOCK_ROOM)
        self.assertFalse((out_plain / f"{install.HOTSEAT_HANDICAP}.lua").exists())
        self.assertNotIn("HotseatAgentCheatLevels", json.loads((out_plain / "config.json").read_text()))
        self.assertNotIn("Table =", (out_plain / install.FRONT_MENU).read_text(encoding="utf-8"))

    def test_the_workshop_copy_carries_no_quick_table(self) -> None:
        config = hotseat.manual_lobby_config(manual_args(front_lobby=True, quick_game=True),
                                             Path("/r"), Path("/r/o"))
        with patch.object(hotseat.workshop, "publish") as publish, \
                patch.object(hotseat.modinstall, "mod_present", return_value=False):
            hotseat.publish_to_workshop(config, Path("/w"), lambda *_: None)
        published = publish.call_args.args[0]
        for key in ("FrontLobbyQuick", "FrontLobbyTable", "HotseatAgentCheatLevels",
                    "HotseatAgentCheatNewGame"):
            self.assertNotIn(key, published, key)

    def test_the_real_hook_parses_under_each_role(self) -> None:
        """The three installed joins hold together as text: the settings line,
        then the hook, after the shipped script's last statement."""
        out, _ = self.quick_install(self.STOCK_SETUP, self.STOCK_ROOM)
        for name in install.FRONT_FILES:
            text = (out / name).read_text(encoding="utf-8")
            self.assertEqual(text.count("CivvisFrontLobbyConfig = {"), 1, name)
            self.assertLess(text.index("-- shipped"), text.index("CivvisFrontLobbyConfig = {"))

    def test_the_operator_install_never_carries_the_front_lobby(self) -> None:
        from test_civ6_hotseat import game_args
        config = hotseat.hotseat_config(game_args(), Path("/r"), Path("/r/o"))
        config.update({"FrontLobby": True, "FrontLobbyAt": int(time.time())})
        self.assertIsNone(install.front_menu(config, self.STOCK_MENU))

    def test_the_front_steps_name_what_is_left_to_do(self) -> None:
        for said in ("Hot Seat setup page by itself", "Confirm Settings", "CIVVIS", "Start Game",
                     "Multiplayer -> Hot Seat"):
            self.assertIn(said, hotseat.FRONT_STEPS)
        self.assertIn(str(len(hotseat.MANUAL_SEATS)),
                      hotseat.FRONT_STEPS.format(start="x", most=len(hotseat.MANUAL_SEATS)))

    def test_the_operator_install_keeps_its_frontend_defaults(self) -> None:
        from test_civ6_hotseat import game_args
        out = self.install(hotseat.hotseat_config(game_args(), Path("/r"), Path("/r/o")))
        tree = ET.fromstring((out / "CivvisControl.modinfo").read_text())
        self.assertIsNotNone(tree.find("./FrontEndActions/UpdateDatabase"))
        self.assertNotIn("RequireHarness", (out / "CivvisControlAutoClose.lua").read_text()
                         .split("}\n", 1)[0])

    def test_require_harness_without_seats_is_refused(self) -> None:
        with self.assertRaises(SystemExit):
            self.install({"RunTag": "x", "RequireHarness": True})
        with self.assertRaises(SystemExit):
            self.install({"RunTag": "x", "RequireHarness": True, "Hotseat": True,
                          "HotseatSeats": [1]})


class HarnessBeatTest(unittest.TestCase):
    def test_the_beat_reads_back_as_the_mod_reads_it(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            db = Path(tmp) / "orders.sqlite"
            beat = hotseat.HarnessBeat(db, TAG)
            self.assertIsNone(beat.age(), "no beat yet")
            self.assertTrue(beat.beat())
            age = beat.age()
            self.assertIsNotNone(age)
            self.assertTrue(0 <= age <= 2, age)
            beat.clear()
            self.assertIsNone(beat.age(), "a stop deletes the row")

    def test_a_beat_is_rewritten_only_every_two_seconds(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            clock = [100.0]
            beat = hotseat.HarnessBeat(Path(tmp) / "o.sqlite", TAG, clock=lambda: clock[0])
            beat.beat()
            with closing(sqlite3.connect(str(Path(tmp) / "o.sqlite"))) as db:
                db.execute("UPDATE harness SET beat = 1")
                db.commit()
            beat.beat()
            self.assertGreater(beat.age(), 1000, "inside the interval the row is not touched")
            clock[0] += hotseat.HARNESS_BEAT_S
            beat.beat()
            self.assertLessEqual(beat.age(), 2)

    def test_the_mod_sends_this_exact_query(self) -> None:
        head, tail = hotseat.HARNESS_AGE_SQL.split("{run}")
        self.assertEqual(tail, "'")
        select, _, rest = head.partition(" FROM")
        for name in ("CivvisControlAgent.lua", "CivvisControlAutoClose.lua",
                     "CivvisControlHeartbeat.lua"):
            source = (install.MOD_SOURCE / name).read_text()
            self.assertIn(f'DB.Query("{select}"\n\t\t\t.. " FROM{rest}" .. run .. "\'")', source, name)
            self.assertIn(f"tonumber(cfg.HarnessFreshSeconds) or {hotseat.HARNESS_FRESH_S}", source)


MODDING = """\
[10.0] Stage: Configure Content
[10.0] Game Mode: {mode}
[10.0] Map Script: Pangaea.lua
[10.0] Map Size: 0xdc23bbc1
[10.0] Human Players: {humans}
[10.0] AI Players: 1
[10.0] Applied in-game actions (in order of application):
{ours}[12.0] Applying Component - CivvisControlHeartbeatHUD (ReplaceUIScript)
[16.0] Stage: Initializing a new game
"""


class ModdingLogTest(unittest.TestCase):
    def log(self, tmp: str, text: str, mode: str = "a") -> Path:
        path = Path(tmp) / "Modding.log"
        with path.open(mode) as handle:
            handle.write(text)
        return path

    def test_a_hotseat_game_with_the_mod(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = self.log(tmp, "[1.0] earlier launch\n", "w")
            reader = hotseat.ModdingLog(path)
            self.log(tmp, MODDING.format(mode="HOTSEAT", humans=3, ours=(
                "[12.0] Applying Component - CivvisControlAgentUI (AddUserInterfaces)\n")))
            (block,) = reader.poll()
            self.assertEqual((block["mode"], block["map"], block["humans"], block["ais"]),
                             ("HOTSEAT", "Pangaea.lua", 3, 1))
            self.assertTrue(block["civvis"])
            self.assertEqual(block["stage"], "Initializing a new game")
            self.assertIsNone(hotseat.modding_verdict(block))
            self.assertEqual(reader.poll(), [], "each game once")

    def test_a_hotseat_game_without_the_mod_says_restart(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            reader = hotseat.ModdingLog(self.log(tmp, "", "w"))
            self.log(tmp, MODDING.format(mode="HOTSEAT", humans=2, ours=""))
            (block,) = reader.poll()
            self.assertFalse(block["civvis"])
            verdict = hotseat.modding_verdict(block)
            self.assertIn("without the CIVVIS mod", verdict)
            self.assertIn("quit Civ VI completely, start it again", verdict)

    def test_a_single_player_game_is_not_ours(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            reader = hotseat.ModdingLog(self.log(tmp, "", "w"))
            self.log(tmp, MODDING.format(mode="Single-Player", humans=1, ours=""))
            (block,) = reader.poll()
            self.assertIn("plays only Hot Seat games", hotseat.modding_verdict(block))

    def test_a_new_launch_starts_a_new_log(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            reader = hotseat.ModdingLog(self.log(tmp, "x" * 5000 + "\n", "w"))
            Path(tmp, "Modding.log").unlink()
            self.log(tmp, MODDING.format(mode="HOTSEAT", humans=2, ours=""), "w")
            self.assertEqual(len(reader.poll()), 1, "a recreated log is read from its start")

    def test_a_block_with_no_closing_stage_is_settled(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            clock = [0.0]
            reader = hotseat.ModdingLog(self.log(tmp, "", "w"), clock=lambda: clock[0])
            self.log(tmp, "[1.0] Stage: Configure Content\n[1.0] Game Mode: HOTSEAT\n")
            self.assertEqual(reader.poll(), [])
            clock[0] = 31.0
            self.assertEqual(len(reader.poll()), 1)

    def test_a_slow_start_is_not_a_game_without_the_mod(self) -> None:
        """Measured 2026-12-16 on a 4 GB Windows laptop: our component came
        34.6 s into the block, and the player was told to quit the game."""
        with tempfile.TemporaryDirectory() as tmp:
            clock = [0.0]
            reader = hotseat.ModdingLog(self.log(tmp, "", "w"), clock=lambda: clock[0])
            self.log(tmp, "[1.0] Stage: Configure Content\n[1.0] Game Mode: HOTSEAT\n")
            self.assertEqual(reader.poll(), [])
            for second in range(5, 35, 5):
                clock[0] = float(second)
                self.log(tmp, f"[{second}.0] LocalizedText - Loading Text/{second}.xml\n")
                self.assertEqual(reader.poll(), [], f"{second} s in and still being written")
            clock[0] = 35.0
            self.log(tmp, "[35.0] Applying Component - CivvisControlAgentUI (AddUserInterfaces)\n"
                          "[51.0] Stage: Initializing a new game\n")
            (block,) = reader.poll()
            self.assertTrue(block["civvis"])
            self.assertIsNone(hotseat.modding_verdict(block))


def lobby(*slots: str, **extra) -> dict:
    players = [{"id": i, "slot": s, "human": s == "human", "difficulty": "DIFFICULTY_PRINCE"}
               for i, s in enumerate(slots)]
    return dict({"kind": "hotseat_lobby", "players": players, "hotseat": True,
                 "map": "Pangaea.lua", "size": "MAPSIZE_TINY", "speed": "GAMESPEED_ONLINE",
                 "max_turns": 250}, **extra)


class LobbyTest(unittest.TestCase):
    def test_every_human_row_after_the_first_is_civvis(self) -> None:
        seats, problems = hotseat.lobby_seats(lobby("human", "human", "computer", "human"))
        self.assertEqual(seats, [1, 3])
        self.assertEqual(problems, [])

    def test_only_the_person_is_human(self) -> None:
        seats, problems = hotseat.lobby_seats(lobby("human", "computer", "computer"))
        self.assertEqual(seats, [])
        (problem,) = problems
        self.assertIn("no seat to play", problem)
        self.assertIn("at least one more player set to Human", problem)

    def test_a_human_row_past_the_installed_seats(self) -> None:
        seats, problems = hotseat.lobby_seats(lobby(*["human"] * 8))
        self.assertEqual(seats, hotseat.MANUAL_SEATS)
        (problem,) = problems
        self.assertIn("row 7 and row 8 are Human", problem)
        self.assertIn("set them to AI", problem)

    def test_the_first_row_must_be_the_persons(self) -> None:
        seats, problems = hotseat.lobby_seats(lobby("computer", "human"))
        self.assertEqual(seats, [1])
        self.assertIn("The first row is not Human", problems[0])

    def test_the_game_is_read_back_in_one_line(self) -> None:
        line = hotseat.describe_lobby(lobby("human", "human", "computer"), [1])
        self.assertIn("Hot Seat, 3 players on Pangaea.lua MAPSIZE_TINY at GAMESPEED_ONLINE", line)
        self.assertIn("turn limit 250", line)
        self.assertIn("row 1 you (human, DIFFICULTY_PRINCE)", line)
        self.assertIn("row 2 CIVVIS jack 1 (human", line)
        self.assertIn("row 3 Civ VI AI (computer", line)

    def test_a_stall_is_said_not_clicked(self) -> None:
        lines: list[str] = []
        with tempfile.TemporaryDirectory() as tmp:
            args = manual_args(auto_human=None, no_notify=True)
            monitor = hotseat.Monitor(Path(tmp), TAG, hotseat.MANUAL_SEATS, args, lines.append)
            monitor.active, monitor.last_event = 1, 0.0
            with patch.object(hotseat, "rescue_popup") as rescue, \
                    patch.object(hotseat, "end_stalled_turn") as end:
                self.assertTrue(hotseat.manual_stall_note(monitor, lines.append, 400.0))
                self.assertFalse(hotseat.manual_stall_note(monitor, lines.append, 500.0))
            monitor.close()
            rescue.assert_not_called()
            end.assert_not_called()
        self.assertEqual(len(lines), 1)
        self.assertIn("Nothing here clicks", lines[0])
        self.assertIn("NEXT TURN", lines[0])

    def test_a_stall_is_said_on_a_machine_booted_moments_ago(self) -> None:
        # `time.monotonic()` counts from boot: a CI runner up 40 s reads 40.
        lines: list[str] = []
        with tempfile.TemporaryDirectory() as tmp:
            monitor = hotseat.Monitor(Path(tmp), TAG, hotseat.MANUAL_SEATS,
                                      manual_args(auto_human=None, no_notify=True), lines.append)
            monitor.active, monitor.last_event = 1, 0.0
            self.assertTrue(hotseat.manual_stall_note(monitor, lines.append, 40.0))
            monitor.close()
        self.assertEqual(len(lines), 1)

    def test_stop_leaves_the_persons_game_up(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            current = {"pid": 1234, "tag": TAG, "run_dir": tmp, "manual_lobby": True}
            alive = iter([True, False])
            out: list[str] = []
            with patch.object(hotseat, "read_current", return_value=current), \
                    patch.object(hotseat, "harness_alive", side_effect=lambda _p: next(alive, False)), \
                    patch.object(hotseat.os, "kill") as kill, \
                    patch("builtins.print", side_effect=lambda *a, **k: out.append(" ".join(map(str, a)))):
                self.assertEqual(hotseat.stop_command(argparse.Namespace(quit_game=True, resign=False)), 0)
            kill.assert_called_once()
            self.assertTrue(any("they stay up" in line for line in out))


#: The end-to-end run: `--manual-lobby` in its own process, screen-free as it
#: runs for a person, against a scripted Civ VI (its two logs and its pid).
CHILD = textwrap.dedent(r"""
    import json, os, signal, subprocess, sys, time
    from pathlib import Path
    from types import SimpleNamespace
    tools, tmp, scenario = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3]
    sys.path.insert(0, str(tools))
    sys.argv = ["civ6_hotseat.py", "--manual-lobby"]
    import civ6_hotseat as hotseat
    import civ6_env as env
    from civ6_control import install, screen_free

    REFUSED = {"swiftc", "cliclick", "screencapture"}
    spawned = []
    RealPopen = subprocess.Popen
    class Watched(RealPopen):
        def __init__(self, args, *rest, **kw):
            argv = [str(a) for a in ([args] if isinstance(args, (str, bytes)) else args)]
            spawned.append(argv)
            if os.path.basename(argv[0]) in REFUSED or "System Events" in " ".join(argv):
                raise AssertionError(f"a screen tool was started: {argv}")
            super().__init__(args, *rest, **kw)
    subprocess.Popen = Watched

    logs = tmp / "Logs"; logs.mkdir()
    (logs / "Modding.log").write_text("[1.0] an earlier launch\n")
    automation = logs / "Automation.log"; automation.write_text("")
    env.logs_dir = lambda: logs
    env.assets_dir = lambda: tmp / "Assets"
    (tmp / "Assets" / "DLC").mkdir(parents=True)
    # The user Mods folder the game scans, as on a Mac (a person's game installs
    # there, outside the app); "dlc" is the host with none, as on Windows.
    env.scanned_user_mods_dir = lambda: None if scenario == "dlc" else tmp / "Mods"
    index_drops = []
    install._drop_mod_index = lambda: index_drops.append(1)
    install.check_syntax = lambda path: None
    pids = []
    def listed(*a, **k):
        counts["ps"] += 1
        return list(pids)
    env.game_pids = listed
    # The scripted game's pids, as `os.kill(pid, 0)` would find them.
    hotseat.watch.GameLiveness._running = staticmethod(lambda pid: pid in pids)
    def refuse(*a, **k):
        raise AssertionError("the manual lobby launched or set something up")
    hotseat.launcher.launch = refuse
    hotseat.apply_person_options = refuse
    started, lanes, recorded = [], [], []
    class FakeBrains:
        def __init__(self, run_dir, tag, seats, orders_db, binary, victory, log, treatments=None):
            started.append(list(seats))
            lanes.append(victory)
        def start_all(self): pass
        def keep_alive(self): pass
        def stop(self): pass
    hotseat.Brains = FakeBrains
    # The people's record as the harness posts to it: what the summary said then.
    def record(run_dir, log, resigned=False):
        recorded.append({"resigned": resigned,
                         "summary": json.loads((run_dir / "summary.json").read_text())})
    hotseat.record_person_game = record
    # How often the log is relayed against how often the loop's upkeep runs.
    counts = {"pumps": 0, "beats": 0, "ps": 0}
    RealPump, RealBeat = hotseat.watch.HotseatLogDemux.pump, hotseat.HarnessBeat.beat
    def counted_pump(self):
        counts["pumps"] += 1
        return RealPump(self)
    def counted_beat(self):
        counts["beats"] += 1
        return RealBeat(self)
    hotseat.watch.HotseatLogDemux.pump = counted_pump
    hotseat.HarnessBeat.beat = counted_beat

    TAG = "hs-manual-e2e"
    def event(**fields):
        with automation.open("a") as handle:
            handle.write("CIVVISJSON " + json.dumps(fields) + "\n")
    def modding(ours):
        with (logs / "Modding.log").open("a") as handle:
            handle.write("[9.0] Stage: Configure Content\n[9.0] Game Mode: HOTSEAT\n"
                         "[9.0] Map Script: Pangaea.lua\n[9.0] Human Players: 3\n[9.0] AI Players: 1\n"
                         + ("[9.5] Applying Component - CivvisControlAgentUI (AddUserInterfaces)\n"
                            if ours else "") + "[9.9] Stage: Initializing a new game\n")
    players = {"alone": ["human", "computer"]}.get(scenario, ["human", "human", "human", "computer"])
    LOBBY = dict(ctx="heartbeat", kind="hotseat_lobby", run=TAG, turn=1, hotseat=True,
                 map="Pangaea.lua", size="MAPSIZE_TINY", speed="GAMESPEED_ONLINE", max_turns=250,
                 t=1795800000,
                 players=[{"id": i, "slot": s, "human": s == "human", "leader": f"LEADER_{i}",
                           "difficulty": "DIFFICULTY_KING" if i == 0 else "DIFFICULTY_PRINCE"}
                          for i, s in enumerate(players)])
    def turn(seat, phase, human):
        event(ctx="autoclose", screen="PlayerChange", kind="hotseat_turn", run=TAG, phase=phase,
              player=seat, turn=1, human=human, civvis=not human)
    steps = [lambda: pids.append(4242), lambda: modding(scenario != "nomod")]
    if scenario not in ("nomod",):
        steps += [lambda: event(**LOBBY), lambda: turn(0, "begin", True), lambda: turn(0, "end", True),
                  lambda: turn(1, "begin", False)]
    if scenario == "stall":
        steps += [lambda: None] * 30           # 15 s on the harness's clock, past --stall-seconds 5
    if scenario not in ("nomod", "alone"):
        steps += [lambda: event(ctx="agent", kind="turn", run=TAG + "-p1", turn=1, orders_applied=3,
                                orders_source="civvis", cities=1, units=2, score=5),
                  lambda: turn(1, "end", False)]
    if scenario == "won":
        # The table's own record of the person's victory (CivvisControlHeartbeat.lua
        # `CivvisEnding.onVictory`), then "one more turn" and Civ VI closed later.
        steps += [lambda: event(ctx="heartbeat", kind="victory", run=TAG, turn=1, t=1795803600,
                                team=0, victory=3, victory_type="VICTORY_TECHNOLOGY", members=[0],
                                source="table", local_player=0)] + [lambda: None] * 4
    if scenario == "reload":
        # Reloading a save or starting a second Hot Seat game emits another
        # hotseat_lobby; CIVVIS resets its workers cleanly and keeps playing.
        LOBBY2 = dict(LOBBY, turn=3)
        steps += [lambda: event(**LOBBY2), lambda: turn(0, "begin", True), lambda: turn(0, "end", True),
                  lambda: turn(1, "begin", False),
                  lambda: event(ctx="agent", kind="turn", run=TAG + "-p1", turn=3, orders_applied=2,
                                orders_source="civvis", cities=1, units=3, score=7),
                  lambda: turn(1, "end", False)]
    if scenario == "resign":
        # `--stop --resign`: its request, then the signal (stop_command).
        steps += [lambda: (hotseat.RUN_ROOT / TAG / "stop.json").write_text(
            json.dumps({"quit_game": False, "resign": True})), lambda: os.kill(os.getpid(), signal.SIGTERM)]
    elif scenario in ("close", "stall", "won", "dlc", "reload"):
        steps += [lambda: pids.clear()]
    else:
        steps += [lambda: None] * 6 + [lambda: os.kill(os.getpid(), signal.SIGTERM)]
    # The game drives the harness's clock: each of its sleeps advances
    # `time.monotonic` by exactly what it asked for, and the game plays its
    # next step each time the clock passes a loop's pass (the relay sleeps in
    # 20 ms steps between passes), so nothing depends on how fast this machine
    # runs. It starts at 10 s, as on a CI runner booted moments ago. A run that
    # never ends on its own is stopped after 10 minutes of its clock.
    clock = [10.0]
    due = [10.0 + hotseat.PASS_S]
    # Give the harness its own clock. subprocess.wait may poll a real Git
    # child with time.sleep during checkout_revision. Charging each poll
    # to the game could spend all ten simulated minutes before the lobby.
    hotseat.time = SimpleNamespace(**vars(time))
    hotseat.time.monotonic = lambda: clock[0]
    def fake_sleep(seconds):
        clock[0] += seconds
        if clock[0] > 610.0:
            raise SystemExit("the run never ended")
        if counts["pumps"] == 0:
            # Keep the game closed until the harness has printed the
            # launch instructions and begun relaying the logs.
            due[0] = clock[0] + hotseat.PASS_S
            return
        if clock[0] + 1e-9 >= due[0]:
            due[0] += hotseat.PASS_S
            if steps:
                steps.pop(0)()
    hotseat.time.sleep = fake_sleep
    real_live_genome = hotseat.live_genome
    def delayed_live_genome(*args, **kwargs):
        hotseat.time.sleep(hotseat.PASS_S)  # deterministic preflight sleep regression
        return real_live_genome(*args, **kwargs)
    hotseat.live_genome = delayed_live_genome
    binary = tmp / "civvis_orders"; binary.write_text("#!/bin/sh\n"); binary.chmod(0o755)
    extra = ["--stall-seconds", "5"] if scenario == "stall" else []
    if scenario in ("won", "resign"):
        extra += ["--name", "dev", "--agents", "holy,tourist"]
    rc = hotseat.main(["--manual-lobby", "--tag", TAG, "--orders-bin", str(binary),
                       "--no-notify", *extra])
    run_dir = hotseat.RUN_ROOT / TAG
    rows = []
    try:
        import sqlite3
        with sqlite3.connect(str(run_dir / "orders.sqlite")) as db:
            rows = db.execute("SELECT run FROM harness").fetchall()
    except Exception as error:
        rows = [str(error)]
    print("RESULT " + json.dumps({
        "rc": rc, "started": started, "lanes": lanes, "recorded": recorded, "spawned": spawned,
        "real": screen_free.loaded_for_real(),
        "pil": [m for m in sys.modules if m == "PIL" or m.startswith("PIL.")],
        "installed": ((tmp / "Assets" / "DLC" / "CivvisControl").exists()
                      or (tmp / "Mods" / "CivvisControl").exists()),
        "index_drops": len(index_drops),
        "log": (run_dir / "hotseat.log").read_text(),
        "summary": json.loads((run_dir / "summary.json").read_text()),
        "harness_rows": rows, "counts": counts,
    }))
""")


class ManualLobbyEndToEndTest(unittest.TestCase):
    """A whole `--manual-lobby` run, screen-free, against a scripted game."""

    def run_child(self, scenario: str) -> dict:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        base = Path(tmp.name)
        env = {k: v for k, v in os.environ.items() if k != screen_free.ENV}
        env.update({"CIVVIS_HOTSEAT_RUNS": str(base / "runs"),
                    "CIVVIS_GAME_LOCK_DIR": str(base / "lock"),
                    "CIVVIS_OPERATOR_HALT_FILE": str(base / "halt.json")})
        done = subprocess.run([sys.executable, "-c", CHILD, str(HERE), str(base), scenario],
                              env=env, capture_output=True, text=True, timeout=180)
        line = next((ln for ln in done.stdout.splitlines() if ln.startswith("RESULT ")), None)
        self.assertIsNotNone(line, f"no result:\n{done.stdout[-3000:]}\n{done.stderr[-3000:]}")
        result = json.loads(line[len("RESULT "):])
        result["stdout"] = done.stdout
        self.assertEqual(result["real"], [], "no screen module was imported as itself")
        self.assertEqual(result["pil"], [], "Pillow was never loaded")
        for argv in result["spawned"]:
            self.assertNotIn(Path(argv[0]).name, {"swiftc", "cliclick", "screencapture"})
        self.assertEqual(result["harness_rows"], [], "the beat is gone when the harness stops")
        return result

    def test_a_game_the_person_set_up_is_read_back_and_played(self) -> None:
        result = self.run_child("close")
        self.assertEqual(result["rc"], 0)
        self.assertIn("Main menu -> Multiplayer -> Hot Seat", result["stdout"])
        self.assertIn(hotseat.START_CIV, result["stdout"])
        log = result["log"]
        self.assertIn("Civ VI set up a game: HOTSEAT, 3 human and 1 AI players on Pangaea.lua, "
                      "CIVVIS mod loaded", log)
        self.assertIn("the game: Hot Seat, 4 players on Pangaea.lua MAPSIZE_TINY", log)
        self.assertEqual(result["started"], [[1, 2]], "workers for the Human rows after yours")
        self.assertIn("CIVVIS plays row 2 and row 3", log)
        self.assertIn("3 opening orders applied (civvis)", log)
        self.assertIn("Civ VI has closed", log)
        self.assertIn("removed the CIVVIS mod", log)
        self.assertFalse(result["installed"], "removed once Civ VI is not running")
        self.assertEqual(result["summary"]["civvis_seats"], [1, 2])
        self.assertEqual(result["summary"]["reason"], "Civ VI closed")
        # A person's game on a Mac: the mod goes in the user Mods folder the
        # game scans, outside the app (no App Management, no broken seal), and
        # the game's mod index, which holds the player's own mod choices, is
        # never dropped for it.
        self.assertRegex(log, r"installed the CIVVIS mod for a Hot Seat game you set up, at "
                              r"\S*/Mods/CivvisControl;")
        self.assertNotIn("/Assets/DLC/CivvisControl", log)
        self.assertEqual(result["index_drops"], 0)
        # One shared demux relays all six logs (table + seats 1-5) with 1 stat()
        # per poll (25 times/pass on CIVVIS turns, calmed to 100 ms on human turns).
        counts = result["counts"]
        self.assertGreater(counts["beats"], 5)
        self.assertGreaterEqual(counts["pumps"], 15 * (counts["beats"] - 2))

    def test_in_session_save_reload_resets_workers_and_keeps_playing(self) -> None:
        result = self.run_child("reload")
        self.assertEqual(result["rc"], 0)
        self.assertIn("resetting CIVVIS workers and continuing", result["log"])
        self.assertEqual(result["started"], [[1, 2], [1, 2]],
                         "workers restarted cleanly for the reloaded/second Hot Seat game")
        self.assertEqual(result["summary"]["reason"], "Civ VI closed")


    def test_without_a_scanned_user_folder_the_mod_goes_in_the_install(self) -> None:
        """Windows, or a Mac sent back to the install by `CIV6_USER_MODS=`."""
        result = self.run_child("dlc")
        self.assertEqual(result["rc"], 0)
        log = result["log"]
        self.assertRegex(log, r"installed the CIVVIS mod for a Hot Seat game you set up, at "
                              r"\S*/Assets/DLC/CivvisControl;")
        self.assertIn("removed the CIVVIS mod", log)
        self.assertFalse(result["installed"])
        self.assertGreaterEqual(result["index_drops"], 2, "at install and at removal")

    def test_a_named_persons_game_reaches_the_peoples_record_at_its_ending(self) -> None:
        import people_elo  # noqa: PLC0415
        result = self.run_child("won")
        log = result["log"]
        self.assertIn("row 1 dev (you) (human, DIFFICULTY_KING, LEADER_0)", log)
        self.assertIn("row 2 CIVVIS HolyRoller", log)
        self.assertIn("row 3 CIVVIS TouristTrap", log)
        # Each seat plays its own agent's lane, as the install names it.
        self.assertEqual(result["lanes"], [{"1": "religious", "2": "culture"}])
        # Posted at the decision, before Civ VI closed, and again at the end
        # (the record keeps one line however often it is posted).
        self.assertEqual([r["resigned"] for r in result["recorded"]], [False, False])
        decided = result["recorded"][0]["summary"]
        self.assertEqual(decided["reason"], "game over")
        for summary in (decided, result["summary"]):
            self.assertEqual((summary["result"]["kind"], summary["result"]["person"]), ("victory", True))
            self.assertEqual((summary["person"], summary["person_seat"], summary["leader"]),
                             ("dev", 0, "LEADER_0"))
            self.assertEqual((summary["players"], summary["map"], summary["map_size"], summary["speed"],
                              summary["max_turns"], summary["difficulty"]),
                             (4, "Pangaea.lua", "MAPSIZE_TINY", "GAMESPEED_ONLINE", 250, "DIFFICULTY_KING"))
            self.assertEqual(summary["seat_agents"], {"1": "holy", "2": "tourist"})
            self.assertEqual(summary["started"], "2026-11-27T17:20:00Z", "the HUD's clock at the read-back")
        row = people_elo.game_row(result["summary"])
        self.assertEqual((row["winner"], row["agents"], row["victory"], row["person"]),
                         ("person", ["holy", "tourist"], "VICTORY_TECHNOLOGY", "dev"))

    def test_stop_resign_gives_a_manual_lobby_game_to_civvis(self) -> None:
        import people_elo  # noqa: PLC0415
        result = self.run_child("resign")
        self.assertEqual([r["resigned"] for r in result["recorded"]], [True])
        summary = result["recorded"][0]["summary"]
        self.assertIsNone(summary["result"])
        self.assertEqual(summary["person"], "dev")
        row = people_elo.game_row(summary, winner="civvis", victory="resignation")
        self.assertEqual((row["winner"], row["agents"]), ("civvis", ["holy", "tourist"]))

    def test_a_game_with_no_name_is_not_recorded(self) -> None:
        result = self.run_child("close")
        self.assertEqual(result["recorded"], [])
        self.assertIsNone(result["summary"]["person"])
        self.assertEqual(result["lanes"], ["civvis"], "without --agents every seat plays --victory")

    def test_name_and_agents_are_read_as_a_launched_table_reads_them(self) -> None:
        with patch.object(hotseat, "run_manual", side_effect=lambda a: a), \
                patch.object(hotseat.screen_free, "engaged", return_value=True), \
                patch.object(hotseat, "read_current", return_value=None):
            args = hotseat.main(["--manual-lobby", "--agents", "Holy, jack", "--name", "dev"])
            self.assertEqual(args.agents, ["holy", "jack"])
            for bad in (["--agents", "holy,nobody"], ["--name", "'); drop"]):
                with patch("sys.stderr"):
                    self.assertEqual(hotseat.main(["--manual-lobby", *bad]), 2, bad)
        # Row 3 is the third agent whether or not row 2 is seated.
        self.assertEqual(hotseat.manual_seat_agents(argparse.Namespace(agents=["holy", "tourist", "siege"]),
                                                    [1, 3]), {1: "holy", 3: "siege"})

    def test_player_mod_flags_wire_into_manual_lobby_and_refuse_unattended(self) -> None:
        from civ6_control import player_mods  # noqa: PLC0415

        with patch.object(hotseat, "run_manual", side_effect=lambda a: a), \
                patch.object(hotseat.screen_free, "engaged", return_value=True), \
                patch.object(hotseat, "read_current", return_value=None):
            args = hotseat.main(["--manual-lobby", "--tag", "test-mods", "--standard-mods", "--bbs"])
            self.assertEqual(
                hotseat.requested_player_mods(args),
                [*player_mods.STANDARD_UI_NAMES, player_mods.BBS_NAME],
            )
            cfg = hotseat.manual_lobby_config(args, Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
            self.assertEqual(cfg["PlayerMods"], [*player_mods.STANDARD_UI_NAMES, player_mods.BBS_NAME])

            with patch("sys.stderr"):
                self.assertEqual(hotseat.main(["--manual-lobby", "--player-mods", "not-a-mod"]), 2)
                self.assertEqual(hotseat.main(["--standard-mods"]), 2)
                self.assertEqual(hotseat.main(["--bbs"]), 2)
                self.assertEqual(hotseat.main(["--player-mods", "bbs"]), 2)

        # Workshop publishing strips PlayerMods with a note.
        notes: list[str] = []
        with tempfile.TemporaryDirectory() as tmp:
            copy = Path(tmp) / "ws"
            copy.mkdir()
            pub_cfg = dict(cfg)
            with patch.object(hotseat.workshop, "publish") as publish, \
                    patch.object(hotseat.modinstall, "mod_present", return_value=False):
                hotseat.publish_to_workshop(pub_cfg, copy, notes.append)
            self.assertNotIn("PlayerMods", publish.call_args.args[0])
            self.assertTrue(any("companion UI/BBS" in line for line in notes))

        # Installing and uninstalling a manual lobby with PlayerMods syncs & removes CivvisMod_*.
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            cache = base / "cache"
            bbs_src = cache / "bbs"
            bbs_src.mkdir(parents=True)
            (bbs_src / "BBS.modinfo").write_text(
                f'<Mod id="{player_mods.BBS_MOD.mod_id}"><Properties><Name>BBS</Name></Properties></Mod>',
                encoding="utf-8",
            )
            (base / "Assets" / "DLC").mkdir(parents=True)
            mods_dir = base / "Mods"
            with patch.dict(os.environ, {player_mods.HOME_ENV: str(cache)}), \
                    patch.object(player_mods, "workshop_content_dirs", return_value=[base / "no-ws"]), \
                    patch.object(player_mods, "subscribed_workshop_mod_ids", return_value=set()), \
                    patch.object(hotseat.modinstall.env, "assets_dir", return_value=base / "Assets"), \
                    patch.object(hotseat.modinstall.env, "scanned_user_mods_dir", return_value=mods_dir), \
                    patch.object(hotseat.modinstall, "check_syntax", lambda _p: None):
                target = hotseat.modinstall.install({**cfg, "PlayerMods": ["bbs"]}, drop_index=False)
                self.assertEqual(target, mods_dir / "CivvisControl")
                bbs_installed = mods_dir / player_mods.installed_folder("bbs")
                self.assertTrue(bbs_installed.is_dir())
                self.assertIn("<EnabledByDefault>1</EnabledByDefault>",
                              (bbs_installed / "BBS.modinfo").read_text(encoding="utf-8"))
                self.assertTrue(hotseat.modinstall.uninstall())
                self.assertFalse(bbs_installed.exists())

    def test_stopping_with_civ_up_leaves_the_mod_and_the_game(self) -> None:
        result = self.run_child("stop")
        self.assertIn("stopping: signal", result["log"])
        self.assertIn("the CIVVIS mod stays installed; it does nothing without this harness",
                      result["log"])
        self.assertTrue(result["installed"], "never removed under a running Civ VI")

    def test_a_game_started_without_the_mod_is_named(self) -> None:
        result = self.run_child("nomod")
        self.assertIn("without the CIVVIS mod", result["log"])
        self.assertEqual(result["started"], [])

    def test_a_lobby_with_no_civvis_seat_says_how_to_fix_it(self) -> None:
        result = self.run_child("alone")
        self.assertIn("Only your row is Human, so CIVVIS has no seat to play", result["log"])
        self.assertEqual(result["started"], [], "no worker for a lobby with no CIVVIS seat")

    def test_a_stalled_civvis_turn_is_reported_not_clicked(self) -> None:
        result = self.run_child("stall")
        self.assertIn("has made no move for", result["log"])
        self.assertIn("Nothing here clicks in --manual-lobby mode", result["log"])
        # 20 s of a running game on the harness's clock with no `ps` every pass
        # (`watch.GameLiveness`, as `run` asks since #6005): the relay reads
        # nothing while one runs. Before, one listing a pass.
        counts = result["counts"]
        self.assertGreater(counts["beats"], 35, counts)
        self.assertLessEqual(counts["ps"], 8, counts)


if __name__ == "__main__":
    unittest.main()
