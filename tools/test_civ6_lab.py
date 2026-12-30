#!/usr/bin/env python3
"""The parallel Civilization VI lab (`civ6_lab.py`) and its reader (`civ6_lab_read.py`)."""

from __future__ import annotations

import csv
import io
import json
import math
import re
import sys
import tempfile
import threading
import unittest
from importlib.util import find_spec
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_lab as lab  # noqa: E402
import civ6_lab_read as read  # noqa: E402

try:
    from lupa.lua51 import LuaRuntime
except ImportError:
    LuaRuntime = None

VERSION = '{"App.WinProductVersion" : "1.0.12.54", "App.WinProductVersionStr" : "(951533)"}'
needs_flock = unittest.skipUnless(find_spec("fcntl"), "lab homes and job queues require POSIX file locks")


class Scratch(unittest.TestCase):
    """A user's home with an installed game, and a lab beside it."""

    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.user, self.lab = Path(folder.name) / "user", Path(folder.name) / "lab"
        self.install = self.user / lab.SUPPORT / "Steam/steamapps/common" / lab.CIV
        app = self.install / "Civ6.app/Contents"
        (app / "AspyrAssets/global/String").mkdir(parents=True)
        (app / "AspyrAssets/global/String/App.json").write_text(VERSION)
        (app / "Assets/DLC").mkdir(parents=True)
        self.options = self.user / lab.OPTIONS
        self.options.mkdir(parents=True)
        (self.options / "AppOptions.txt").write_text(
            "[Video]\nRenderWidth 2560\nEnableAudio 1\n[Performance]\nMaxJobThreads -1\nTickIntervalInMS 0\n")
        (self.options / "GraphicsOptions.txt").write_text("VSync 1\nUIOnlyRendering 0\n")
        (self.options / "UserOptions.txt").write_text(
            "CopyrightAccept 1.0.12.54 (951533)\nAutoSaveFrequency 1\nAI_MasterLogging 1\n")
        self.lock = Path(folder.name) / "seat.lock"
        for patch in (mock.patch.object(lab, "LAB", self.lab), mock.patch.object(read, "LAB", self.lab),
                      mock.patch.object(lab.gamelock, "LOCK", self.lock),
                      mock.patch.object(lab.gamelock, "OPERATOR_HALT", Path(folder.name) / "halt.json"),
                      mock.patch.object(lab.env, "install_dir", lambda *_: self.install),
                      mock.patch.object(lab.env, "game_pids", lambda: []),
                      mock.patch.object(lab.Path, "home", lambda: self.user)):
            patch.start()
            self.addCleanup(patch.stop)


class Home(Scratch):
    def setUp(self) -> None:
        super().setUp()
        if sys.platform == "win32":
            # Option copies need no privileged Steam link. The wait tests
            # use the real game lock but never start a game in a loading slot.
            self.enterContext(mock.patch.object(Path, "symlink_to", autospec=True))
            self.enterContext(mock.patch.object(lab, "loading_place", side_effect=io.BytesIO))

    def test_a_game_gets_the_users_options_with_its_own_changes(self) -> None:
        before = {path.name: path.read_text() for path in self.options.iterdir()}
        root = lab.make_home(3)
        options = root / lab.OPTIONS
        self.assertIn("RenderWidth 1280\nEnableAudio 0", (options / "AppOptions.txt").read_text())
        self.assertIn("MaxJobThreads 1\nTickIntervalInMS 5\n", (options / "AppOptions.txt").read_text())
        self.assertIn("UIOnlyRendering 1", (options / "GraphicsOptions.txt").read_text())
        user = (options / "UserOptions.txt").read_text()
        self.assertIn("AutoSaveFrequency 100\nAI_MasterLogging 0", user)
        self.assertIn("CopyrightAccept 1.0.12.54 (951533)", user)
        self.assertIn("AutoSaveFrequency 1\n", (lab.make_home(3, save_every_turn=True) / lab.OPTIONS / "UserOptions.txt").read_text())
        self.assertEqual({path.name: path.read_text() for path in self.options.iterdir()}, before, "the user's own files changed")

    def test_only_the_user_accepts_the_copyright_notice(self) -> None:
        for text in ("AutoSaveFrequency 1\n", "CopyrightAccept 1.0.11.0 (900000)\n"):
            (self.options / "UserOptions.txt").write_text(text)
            with self.assertRaisesRegex(SystemExit, "copyright notice"):
                lab.make_home(1)
            self.assertNotIn("951533", (self.lab / "homes/1" / lab.OPTIONS / "UserOptions.txt").read_text())

    def test_unknown_options_are_named(self) -> None:
        path = self.options / "AppOptions.txt"
        self.assertEqual(lab.set_options(path, {"RenderWidth": 640, "Nonsense": 1}), ["Nonsense"])
        self.assertIn("RenderWidth 640", path.read_text())

    def games(self, **told: str):
        """Open games, by what `ps` says of each process."""
        said = {pid[1:]: text for pid, text in told.items()}
        return (mock.patch.object(lab.env, "game_pids", lambda: list(map(int, said))),
                mock.patch.object(lab.subprocess, "run", lambda line, **_: mock.Mock(stdout=said[line[-1]])))

    def test_another_civilization_vi_or_its_mods_hold_the_seat(self) -> None:
        ours = f"/x/Civ6_Exe_Child A=1 CFFIXED_USER_HOME={self.lab}/homes/12 B=2"
        pids, ps = self.games(p41=ours)
        with pids, ps:
            self.assertEqual(lab.open_games(), {41: 12})
            self.assertIsNone(lab.seat_taken())
            (self.install / "Civ6.app/Contents/Assets/DLC/CivvisControl").mkdir()
            self.assertIn("CivvisControl", lab.seat_taken())
        pids, ps = self.games(p41=ours, p99=f"/x/Civ6_Exe_Child HOME={self.user}")
        with pids, ps:
            self.assertIn("99", lab.seat_taken())

    def holder(self, pid: int, tag: str) -> None:
        self.lock.mkdir(exist_ok=True)
        (self.lock / "holder.json").write_text(json.dumps({"pid": pid, "tag": tag, "since": "2026-12-24T00:00:00Z"}))

    def test_the_lab_holds_the_lock_that_all_harnesses_share(self) -> None:
        self.assertIsNone(lab.seat_taken())
        self.assertEqual(json.loads((self.lock / "holder.json").read_text())["pid"], lab.os.getpid())
        self.assertIsNone(lab.seat_taken(), "it is the lab's already")
        lab.leave_seat()
        self.assertFalse(self.lock.exists())
        # A second run of the lab plays beside the first and leaves the lock to it.
        self.holder(lab.os.getppid(), lab.SEAT)
        self.assertIsNone(lab.seat_taken())
        lab.leave_seat()
        self.assertTrue(self.lock.exists())
        self.holder(lab.os.getppid(), "civvis-ladder")
        self.assertIn("civvis-ladder", lab.seat_taken())
        with mock.patch.object(lab.gamelock, "_alive", lambda pid: False):
            self.assertIsNone(lab.seat_taken(), "the harness that had it is gone")
        lab.gamelock.OPERATOR_HALT.write_text("{}")
        lab.leave_seat()
        self.assertIn("halt", lab.seat_taken())

    def test_a_run_that_only_waits_gives_the_lock_back(self) -> None:
        ours, users = f"/x/Civ6_Exe_Child CFFIXED_USER_HOME={self.lab}/homes/12", f"/x/Civ6_Exe_Child HOME={self.user}"
        self.assertIsNone(lab.seat_taken())
        for told, kept in ({"p41": ours, "p99": users}, True), ({"p99": users}, False):
            pids, ps = self.games(**told)
            with pids, ps:
                self.assertIn("99", lab.seat_taken())
            self.assertEqual(self.lock.exists(), kept)

    def test_a_person_can_open_the_game_while_the_lab_waits_for_processors(self) -> None:
        game = lab.job(1, "+d1 -")
        self.assertIsNone(lab.seat_taken())
        seen = []

        def wait(_seconds):
            seen.append(self.lock.exists())

        with mock.patch.object(game, "prepare"), mock.patch.object(game, "say"), \
                mock.patch.object(lab, "idle_percent", side_effect=[0, 90, 90]), \
                mock.patch.object(lab, "open_games", side_effect=[{}, {99: None}, {}]), \
                mock.patch.object(lab.BROKEN_OFF, "wait", wait), \
                mock.patch.object(game, "_play", return_value="done") as play:
            self.assertEqual(game.play(), "done")
        self.assertEqual(seen, [True, False], "give back the lock while the person plays")
        self.assertTrue(self.lock.exists(), "reacquire it before starting")
        play.assert_called_once()

    def test_a_halt_during_the_idle_sample_cancels_the_start(self) -> None:
        game = lab.job(1, "+d1 -")
        with mock.patch.object(game, "prepare"), mock.patch.object(lab, "idle_percent", return_value=90), \
                mock.patch.object(lab.gamelock, "operator_halt_description", return_value="halted"), \
                mock.patch.object(game, "_play") as play:
            self.assertEqual(game.play(), "broken off")
        play.assert_not_called()

    @needs_flock
    def test_a_home_belongs_to_one_run_and_only_its_own_leftover_is_ended(self) -> None:
        with mock.patch.object(lab, "open_games", lambda: {41: 1, 42: 2, 99: None}), mock.patch.object(lab.os, "kill") as kill:
            with lab.claim_home(1):
                self.assertIsNone(lab.claim_home(1))
            kill.assert_called_once_with(41, lab.signal.SIGKILL)


class Jobs(Scratch):
    def test_a_line_asks_for_a_game(self) -> None:
        game = lab.job(2, "p1_t4 walls 110 p1mix/walls 1,3,5")
        self.assertEqual((game.save, game.start, game.arm, game.until, game.seats), ("p1_t4", "p1_t4", "walls", 110, "1,3,5"))
        self.assertEqual(game.out, self.lab / "out/p1mix/walls")
        self.assertEqual(game.setup["Difficulty"], "DIFFICULTY_PRINCE")
        plain = lab.job(2, "d1_t4 - 60 d1/original")
        self.assertIsNone(plain.arm)
        self.assertEqual((plain.seats, plain.setup["Difficulty"]), ("1,2,3,4,5", "DIFFICULTY_DEITY"))

    def test_a_new_map_takes_values_of_the_setup(self) -> None:
        start = lab.job(1, "+d9 main")
        self.assertEqual((start.until, start.keep, start.save), (4, "d9", None))
        game = lab.job(1, "+k1 main UNTIL=250 SEATS=3 GameSpeed=GAMESPEED_QUICK MapSeed=7 GAMEMODE_HEROES=true VICTORY_CULTURE=false")
        self.assertEqual((game.until, game.keep, game.seats), (250, None, "1,2,3"))
        self.assertEqual(game.setup, {"Difficulty": "DIFFICULTY_DEITY", "GameSpeed": "GAMESPEED_QUICK", "MapSeed": 7, "GameSeed": game.setup["GameSeed"],
                                      "GameValues": {"GAMEMODE_HEROES": True, "VICTORY_CULTURE": False},
                                      "GameModes": {"GAMEMODE_HEROES": True}})

    def test_two_builds_play_the_same_map_with_their_seats_exchanged(self) -> None:
        one, two = (lab.job(1, f"+e1 walls UNTIL=110 AT={seats} REST=main OUT={out}/walls") for seats, out in (("1,3,5", "e1a"), ("2,4", "e1b")))
        self.assertEqual(one.setup, two.setup)
        self.assertEqual((one.setup["MapSeed"], one.start, one.rest, two.seats), (one.setup["GameSeed"], "e1", "main", "2,4"))
        self.assertEqual((one.out, one.keep), (self.lab / "out/e1a/walls", None))
        self.assertNotEqual(lab.job(1, "+e2 walls").setup["MapSeed"], one.setup["MapSeed"])

    def test_a_line_that_is_no_job_is_refused(self) -> None:
        for line in ("d1_t4 main", "d1_t4 main soon d1/main", "d1_t4 main 110 d1/main 1,3 walls", "+d9", "+d9 main quick", "+d9 main REST=walls"):
            with self.subTest(line), self.assertRaises(ValueError):
                lab.job(1, line)

    @needs_flock
    def test_the_list_is_taken_from_the_top_and_can_grow(self) -> None:
        jobs = self.lab / "jobs.txt"
        jobs.parent.mkdir(parents=True)
        jobs.write_text("# a remark\none\n\ntwo\n")
        self.assertEqual(lab.take(jobs), "one")
        jobs.write_text(jobs.read_text() + "three\nstop\nfour\n")
        self.assertEqual([lab.take(jobs) for _ in range(3)], ["two", "three", None])
        self.assertEqual(jobs.read_text(), "# a remark\n\nstop\nfour\n")

    def test_the_operators_halt_ends_the_list(self) -> None:
        jobs = self.lab / "jobs.txt"
        jobs.parent.mkdir(parents=True)
        jobs.write_text("one\n")
        with mock.patch.object(lab.gamelock, "operator_halt_description", lambda: "halted"), mock.patch("builtins.print"):
            self.assertIsNone(lab.take(jobs))
        self.assertEqual(jobs.read_text(), "one\n")

    @needs_flock
    def test_breaking_off_ends_the_games_and_starts_no_other(self) -> None:
        jobs, started = self.lab / "jobs.txt", threading.Event()
        jobs.parent.mkdir(parents=True)
        jobs.write_text("d1_t4 main 5 d1/main\nd2_t4 main 5 d2/main\n")
        self.addCleanup(lab.BROKEN_OFF.clear)

        def play(_) -> str:
            started.set()
            lab.BROKEN_OFF.wait(20)
            return "the game ended by itself (-15)"

        def join(timeout=None) -> None:
            if not lab.BROKEN_OFF.is_set():
                started.wait(20)
                raise KeyboardInterrupt

        with mock.patch.object(lab.Game, "play", play), mock.patch.object(lab.Game, "stop") as stop, \
                mock.patch.object(lab.threading.Thread, "join", side_effect=join), mock.patch("builtins.print"):
            lab.run(jobs, 1)
        stop.assert_called_once()
        self.assertEqual(jobs.read_text(), "d2_t4 main 5 d2/main\n")

    @needs_flock
    def test_the_seat_is_free_after_the_run(self) -> None:
        jobs, held = self.lab / "jobs.txt", []
        jobs.parent.mkdir(parents=True)
        jobs.write_text("d1_t4 main 5 d1/main\nd2_t4 main 5 d2/main\n")

        def play(_) -> str:
            held.append((lab.seat_taken(), self.lock.exists()))
            return "turn 6"

        with mock.patch.object(lab.Game, "play", play), mock.patch("builtins.print"):
            self.assertEqual(lab.run(jobs, 1), 0)
        self.assertEqual(held, [(None, True)] * 2)
        self.assertFalse(self.lock.exists())

    @needs_flock
    def test_one_broken_game_does_not_end_the_others(self) -> None:
        jobs = self.lab / "jobs.txt"
        jobs.parent.mkdir(parents=True)
        jobs.write_text("d1_t4 main 5 d1/main\nnonsense\nd2_t4 main 5 d2/main\nd3_t4 main 5 d3/main\n")
        endings = iter(["start failed (MOD_CONFIG)", "stuck on turn 3", "turn 6"])
        with mock.patch.object(lab.Game, "play", lambda game: next(endings)), mock.patch("builtins.print") as said:
            self.assertEqual(lab.run(jobs, 1), 3)
        self.assertIn("d1_t4 main", said.call_args.args[0])
        self.assertIn("d2_t4 main", said.call_args.args[0])
        self.assertNotIn("d3_t4 main", said.call_args.args[0])
        self.assertIn("nonsense", said.call_args.args[0])

    def test_stop_on_the_local_players_defeat_even_when_stats_lag(self) -> None:
        game = lab.job(1, "+d1 -")
        game.logs.mkdir(parents=True)
        log = game.logs / "Automation.log"
        defeat = dict(ctx="agent", kind="defeat", defeat=0, player=0, local_player=0, ours=True, turn=192)
        event = "CIVVISJSON " + json.dumps(defeat)
        other = [dict(ours=False), dict(ours=1), dict(player=1), dict(player=False),
                 dict(local_player=-1), dict(ctx="hud"), dict(turn=-1), dict(turn=None)]
        log.write_bytes(("CIVVISJSON {broken defeat}\nother: " + event + "\n"
                         + "".join("CIVVISJSON " + json.dumps(defeat | row) + "\n" for row in other)
                         + event).encode())
        self.assertIsNone(game.result(191, stop_on_defeat=True))
        with log.open("ab") as stream:
            stream.write(b"\r\n")
        self.assertEqual(game.result(191, stop_on_defeat=True), "defeated on turn 192")
        self.assertIsNone(game.result(191, stop_on_defeat=True))
        game.read_to = 0
        self.assertIsNone(game.result(191), "autoplay can keep observing")

    def test_stop_before_turn_one_only_on_a_complete_lab_error(self) -> None:
        game = lab.job(1, "+d1 -")
        game.logs.mkdir(parents=True)
        log = game.logs / "Automation.log"
        self.assertIsNone(game.start_error())
        log.write_bytes(b'CIVVISLAB menu tries=0 error=nil\r\nother: CIVVISLAB start failed=HOST_LUA\n'
                        b'{"kind":"victory"}\nCIVVISLAB start failed=MOD_CON')
        self.assertIsNone(game.start_error())
        self.assertEqual(game.result(7), "won on turn 7", "the menu reader must leave the event stream alone")
        with log.open("ab") as stream:
            stream.write(b"TENT\r\nCIVVISLAB .\r\n")
        with mock.patch.object(lab.subprocess, "Popen") as launch, mock.patch.object(lab.subprocess, "run") as usage, \
                mock.patch.object(game, "wait", side_effect=[None]), mock.patch.object(game, "say"), \
                mock.patch.object(game, "stop") as stop:
            usage.return_value.stdout = "00:01"
            launch.return_value.pid = 999
            launch.return_value.poll.return_value = None
            self.assertEqual(game._play(mock.Mock()), "start failed (MOD_CONTENT)")
        stop.assert_called_once()
        self.assertEqual((game.out / "Automation.log").read_bytes(), log.read_bytes())
        self.assertEqual(json.loads((game.out / "lab.json").read_text())["ending"], "start failed (MOD_CONTENT)")


class Mods(Scratch):
    def test_the_harness_makes_the_settings(self) -> None:
        config = lab.game_config(self.lab / "homes/4", "walls", "1,3", {"GameValues": {"GAMEMODE_HEROES": True}, "GameSpeed": "X"})
        self.assertTrue(config["FiraxisSelfPlay"] and config["AiFixTrial"])
        self.assertEqual((config["AiFixSeats"], config["GameSpeed"]), ("1,3", "X"))
        self.assertEqual(config["GameValues"], {"CIVVIS_LINEUP": "mixed", "GAMEMODE_HEROES": True})
        self.assertFalse(config["Play"], "nobody plays the human's seat")
        self.assertFalse(lab.game_config(self.lab / "homes/4", None, "1,3", {})["AiFixSeats"], "the original AI in every seat")

    def test_a_second_build_shares_no_name_with_the_first(self) -> None:
        first = lab.rivals.trial_files()
        second = lab.second_build(first, [2, 4])
        self.assertEqual(len(second), len(first))
        self.assertFalse(second.keys() & first.keys())
        for name, text in second.items():
            self.assertIsNone(re.search("CIVTRY_|Trial|" + lab.rivals.TRIAL_ID, name + text))
        scripts = [text for name, text in second.items() if name.endswith(".lua")]
        self.assertEqual([text.count('local only = ",2,4,"') for text in scripts], [1, 1])
        with self.assertRaisesRegex(RuntimeError, "ask for their seats"):
            lab.second_build({"CivvisTrialRivals.lua": "return true"}, [2, 4])

    def test_the_lab_replaces_only_the_menu_actions_of_the_control_mod(self) -> None:
        text = (HERE / "civ6_control/mod/CivvisControl.modinfo").read_text()
        made = lab.menu_modinfo(text)
        self.assertEqual(made.count("<FrontEndActions>"), 1)
        self.assertIn("<File>MainMenu.lua</File><File>My2K.lua</File></ImportFiles>", made)
        self.assertEqual(made.split("</FrontEndActions>")[1].replace("\t\t<File>MainMenu.lua</File>\n\t\t<File>My2K.lua</File>\n", ""),
                         text.split("</FrontEndActions>")[1])
        with self.assertRaises(RuntimeError):
            lab.menu_modinfo("<Mod/>")

    @unittest.skipIf(LuaRuntime is None, "needs lupa")
    def test_menu_additions_compile_after_a_call_with_or_without_a_semicolon(self) -> None:
        lua = LuaRuntime()
        for name, hook in (("My2K", lab.NOTICE), ("MainMenu", lab.MENU % "{}")):
            for last in ("FiraxisLive.SetUIReady()", "Initialize();"):
                with self.subTest(script=name, last=last):
                    lua.compile(last + "\n" + hook)

    @unittest.skipIf(LuaRuntime is None, "needs lupa")
    def test_only_the_connection_notice_is_acknowledged(self) -> None:
        text = "TXT_KEY_MY2K_ADDITION_FIRAXIS_LIVE_NOT_CONNECTED"
        for message, pressed in ((text, 1), ("Please accept the updated terms", 0), (None, 0)):
            lua = LuaRuntime(unpack_returned_tuples=True)
            lua.globals().message = message
            lua.execute("""
                pressed, m_currentDialogData = 0, nil
                Locale = {Lookup = function(key) return "text of " .. key end}
                ContextPtr = {SetUpdate = function(_, f) update = f end, ClearUpdate = function() update = nil end}
                m_cancelFunction = function() pressed = pressed + 1 end
                function CreateMessageDialog() m_currentDialogData = message and {message = message} or nil end
            """)
            lua.execute(lab.NOTICE)
            lua.execute("CreateMessageDialog() for _ = 1, 10 do if update then update(0.2) end end")
            self.assertEqual(lua.globals().pressed, pressed, message)

    @unittest.skipIf(LuaRuntime is None, "needs lupa")
    def test_a_failed_launch_is_logged_before_the_menu_can_post_a_dialog_or_retry(self) -> None:
        for fault, reason in ((1544755159, "SCRIPT_PROCESSING"), (-44, "MOD_CONFIG"), (777, "777")):
            with self.subTest(fault=fault):
                lua = LuaRuntime(unpack_returned_tuples=True)
                lua.globals().fault = fault
                lua.execute("""
                    log = ""
                    Automation = {Log=function(s) log=log..s end, GetLocalParameter=function() return 1 end}
                    Modding = {GetLastLoadError=function() return fault end}
                    DB = {MakeHash=function(k) return ({SCRIPT_PROCESSING=1544755159, MOD_CONFIG=-44})[k] end}
                    ContextPtr = {SetShowHandler=function(_,f) show=f end, SetUpdate=function() error("retry") end}
                    function OnShow() error("dialog") end
                """)
                lua.execute(lab.MENU % "{}")
                lua.execute("show()")
                self.assertIn(f"CIVVISLAB start failed={reason}\n", lua.globals().log)

    @unittest.skipIf(LuaRuntime is None, "needs lupa")
    def test_play_now_fills_missing_map_options_before_the_lab_applies_overrides(self) -> None:
        for options, explicit, hotseat, refresh in ((True, {}, False, True),
                                                   (True, {"BBMMinAttempts": 2}, False, False),
                                                   (True, {}, True, False), (False, {}, False, False)):
            with self.subTest(options=options, explicit=explicit, hotseat=hotseat):
                lua = LuaRuntime(unpack_returned_tuples=True)
                lua.globals().options, lua.globals().hotseat = options, hotseat
                lua.execute("""
                    local function noop() end
                    OnShow, steps, map, values = noop, "", {existing=0}, {}
                    ContextPtr = {SetShowHandler=function(_,f) show=f end, SetUpdate=function(_,f) tick=f end,
                                  ClearUpdate=noop}
                    GameInfo, ServerType = {Maps={[10]={DefaultPlayers=4}}}, {}
                    MapConfiguration = {SetScript=noop, SetMapSize=noop, GetMapSize=function() return 10 end,
                        SetMaxMajorPlayers=noop, GetValue=function(k) return map[k] end,
                        SetValue=function(k,v) map[k]=v end}
                    GameConfiguration = setmetatable({GetHiddenPlayerCount=function() return 0 end,
                        IsHotseat=function() return hotseat end, SetValue=function(k,v) values[k]=v end},
                        {__index=function() return noop end})
                    DB = {ConfigurationQuery=function(q)
                        assert(q:find("FROM Parameters") and q:find("SupportsSinglePlayer"))
                        if options then return {{ConfigurationId="existing"}, {ConfigurationId="disabled"},
                            {ConfigurationId="BBMMinAttempts"}, {ConfigurationId="BBMMinAttempts"}} end
                        return {}
                    end}
                    function BuildHeadlessGameSetup() steps=steps.."B" end
                    function RebuildPlayerParameters(fresh) assert(fresh) steps=steps.."P" end
                    function GameSetup_RefreshParameters()
                        steps=steps.."R"
                        map.BBMMinAttempts, map.disabled, values.lineup = 5, true, "default"
                    end
                    function ReleasePlayerParameters() steps=steps.."L" end
                    function HideGameSetup() steps=steps.."H" end
                    Network = {HostGame=function() steps=steps.."X" end}
                """)
                config = dict(MapValues={"disabled": False, **explicit}, GameValues={"lineup": "site"},
                              GameSeed=42, MapSeed=43)
                lua.execute(lab.MENU % lab.install.lua_value(config))
                lua.execute("show() tick(1.1)")
                self.assertEqual(lua.globals().steps, "BPRLHX" if refresh else "X")
                self.assertEqual(lua.eval("map.BBMMinAttempts"), 5 if refresh else explicit.get("BBMMinAttempts"))
                self.assertIs(lua.eval("map.disabled"), False)
                self.assertEqual(lua.eval("values.lineup"), "site")
                self.assertEqual(lua.eval("map.RANDOM_SEED"), 43)
                self.assertEqual(lua.eval("values.GAME_SYNC_RANDOM_SEED"), 42)

    @unittest.skipIf(LuaRuntime is None, "needs lupa")
    def test_menu_uses_configuration_for_modded_sizes_and_reports_setup_errors(self) -> None:
        for size, expected in (("ENORMOUS", None), ("ABSENT", "MAP_SIZE"), ("BROKEN", "HOST_LUA")):
            with self.subTest(size=size):
                lua = LuaRuntime(unpack_returned_tuples=True)
                lua.execute("""
                    local function noop() end
                    log, shown = "", 0
                    OnShow = function() shown=shown+1 end
                    Automation = {Log=function(s) log=log..s end}
                    ContextPtr = {SetShowHandler=function(_,f) show=f end, SetUpdate=function(_,f) tick=f end,
                                  ClearUpdate=noop}
                    GameInfo, ServerType = {Maps={}}, {}
                    MapConfiguration = {SetScript=noop, SetMapSize=noop, GetMapSize=function() return 99 end,
                                        SetMaxMajorPlayers=function(n) players=n end}
                    GameConfiguration = setmetatable({GetHiddenPlayerCount=function() return 0 end},
                                                     {__index=function() return noop end})
                    DB = {ConfigurationQuery=function(q, domain, kind)
                        if q:find("FROM Parameters") then return {} end
                        assert(domain=="StandardMapSizes" and q:find("MapSizes"))
                        if kind=="MAPSIZE_BROKEN" then error("bad setup") end
                        if kind=="MAPSIZE_ENORMOUS" then return {{DefaultPlayers=16}} end
                        return {}
                    end}
                    Network = {HostGame=function() hosted=players end}
                """)
                lua.execute(lab.MENU % lab.install.lua_value({"MapSize": "MAPSIZE_" + size}))
                lua.execute("show() tick(1.1)")
                self.assertEqual(lua.globals().shown, 1)
                if expected:
                    self.assertIsNone(lua.globals().hosted)
                    self.assertIn(f"CIVVISLAB start failed={expected}\n", lua.globals().log)
                else:
                    self.assertEqual(lua.globals().hosted, 16)
                    self.assertNotIn("start failed", lua.globals().log)

    @unittest.skipIf(LuaRuntime is None, "needs lupa")
    def test_the_menu_loads_the_save_twice_at_most(self) -> None:
        lua = LuaRuntime(unpack_returned_tuples=True)
        lua.execute("""
            loads, kept, shown = {}, {}, 0
            Automation = {Log = function() end, GetLocalParameter = function(key, other) return kept[key] or other end,
                          SetLocalParameter = function(key, value) kept[key] = value end}
            Modding = {GetLastLoadError = function() return 0 end}
            SaveLocations, SaveTypes, SaveDirectories, ServerType = {}, {}, {}, {}
            Network = {LoadGame = function(file) loads[#loads+1] = file.Name return true end}
            ContextPtr = {SetShowHandler = function(_, f) show = f end, SetUpdate = function(_, f) update = f end,
                          ClearUpdate = function() update = nil end}
            function OnShow() shown = shown + 1 end
        """)
        for _ in range(4):  # the script starts over whenever the front end does
            lua.execute(lab.MENU % lab.install.lua_value({"Save": "civvis-lab"}))
            lua.execute("show() for _ = 1, 10 do if update then update(0.3) end end")
        self.assertEqual(list(lua.globals().loads.values()), ["civvis-lab", "civvis-lab"])
        self.assertEqual(lua.globals().shown, 4, "the shipped menu still shows")


def write_game(folder: Path, seats: str, science: dict[int, float], *, cities: float = 5, lost=(), turns=(99, 100), **note) -> None:
    """A game's logs: six players, `science` for the seats named, 100 for the others."""
    folder.mkdir(parents=True)
    (folder / "lab.json").write_text(json.dumps({"seats": seats, **note}))
    names = ["CIVILIZATION_ROME", "CIVILIZATION_CANADA", "CIVILIZATION_KOREA", "CIVILIZATION_INCA", "CIVILIZATION_CREE", "CIVILIZATION_MALI"]
    with open(folder / "Player_Stats.csv", "w", newline="") as file:
        write = csv.writer(file)
        write.writerow(["Game Turn", "Player"])
        for turn in turns:
            for seat, name in enumerate(names):
                row = [turn, name, cities, 40, *[0] * 10, science.get(seat, 100), 50, 60, 0, 80, 0]
                write.writerow(row)
    majors = [{"civ": name, "player": seat, "military": 300} for seat, name in enumerate(names)]
    (folder / "events.jsonl").write_text("".join(json.dumps({"kind": "turn", "turn": turn, "majors": majors}) + "\n" for turn in turns)
                                         + '{"kind": "turn", "majors": [')
    (folder / "Cultural_Identity.csv").write_text("Turn, EventType, CityName, Owner\n" + "".join(f"{t}, x, {c}, {o}\n" for t, c, o in lost))


class Reader(Scratch):
    def setUp(self) -> None:
        super().setUp()
        patch = mock.patch.object(read, "city_names", lambda: {
            "TORONTO": {"CIVILIZATION_TORONTO", "CIVILIZATION_CANADA"}, "OTTAWA": {"CIVILIZATION_CANADA"}, "BUSAN": {"CIVILIZATION_KOREA"}})
        patch.start()
        self.addCleanup(patch.stop)

    def test_the_interval_is_a_t_interval_of_logarithms(self) -> None:
        mean, low, high = read.interval([math.log(2), math.log(8)])
        self.assertAlmostEqual(mean, 4)
        self.assertAlmostEqual(math.log(high / mean), 12.71 * math.log(4) / math.sqrt(2) / math.sqrt(2))
        self.assertAlmostEqual(mean / low, high / mean)
        self.assertTrue(math.isnan(read.interval([0.5])[1]))

    def test_an_arm_is_read_on_its_own_seats_only(self) -> None:
        write_game(self.lab / "out/d1mix/main", "1,3", {1: 100, 3: 100})
        write_game(self.lab / "out/d1mix/walls", "1,3", {1: 200, 3: 200, 2: 900})
        write_game(self.lab / "out/d1mix/other", "2,4", {2: 900})
        lines = read.report(["main"], ["walls", "other"], lab=self.lab)
        self.assertIn("     1", lines[2])
        self.assertIn("2.00", lines[2])
        self.assertTrue(lines[3].rstrip().endswith("0"), "other seats than the base's are no pair")
        self.assertEqual(len(read.report(["main"], ["walls"], games="ours", lab=self.lab)[2].split()), 2)

    def test_several_runs_of_the_base_are_averaged(self) -> None:
        for name, value in (("main", 100), ("main_b", 400), ("walls", 200)):
            write_game(self.lab / "out/d1" / name, "1,2,3,4,5", dict.fromkeys(range(1, 6), value))
        games = {name: read.Played(self.lab / "out/d1" / name) for name in ("main", "main_b", "walls")}
        self.assertAlmostEqual(read.compare([games["main"]], games["walls"], 100)["science"], math.log(2))
        self.assertAlmostEqual(read.compare([games["main"], games["main_b"]], games["walls"], 100)["science"], 0)
        self.assertIsNone(read.compare([games["main"]], games["walls"], 101))

    def test_lost_cities_are_counted_once_for_the_seat_that_had_them(self) -> None:
        # Toronto is on two lists. Taken by an attack, then free, then taken back: one city lost by seat 1, one by seat 2.
        write_game(self.lab / "out/d1mix/main", "1,2", {}, lost=[(50, "TORONTO", 2), (60, "TORONTO", 62), (70, "TORONTO", 1),
                                                                 (80, "OTTAWA", 62), (120, "BUSAN", 4)])
        played = read.Played(self.lab / "out/d1mix/main")
        self.assertEqual(played.lost, [(50, "attack", 1), (60, "loyalty", 2), (80, "loyalty", 1), (120, "attack", 2)])
        self.assertEqual((played.losses(100, "loyalty", {1, 2}), played.losses(100, "attack", {2})), (1, 0))

    def test_two_builds_in_one_game_are_read_with_their_seats_exchanged(self) -> None:
        # Seats 1, 3 and 5 have ten times the land. The arm makes twice the Science of the other build wherever it sits.
        rich, poor = {1: 1000, 3: 1000, 5: 1000}, {2: 100, 4: 100}
        odd, even = {**{s: 2 * v for s, v in rich.items()}, **poor}, {**rich, **{s: 2 * v for s, v in poor.items()}}
        write_game(self.lab / "out/d1a/walls", "1,3,5", odd, rest="main", start="e1", lost=[(50, "TORONTO", 2)])
        self.assertEqual(len(read.report(["main"], ["walls"], games="both", lab=self.lab)[2].split()), 2, "half a pair")
        write_game(self.lab / "out/d1b/walls", "2,4", even, rest="main", start="e1")
        write_game(self.lab / "out/d1b/rush", "2,4", even, rest="other", start="e1")
        pair = read.exchanged([read.Played(self.lab / "out" / name / "walls") for name in ("d1a", "d1b")], 100)
        self.assertAlmostEqual(pair["science"], math.log(2))
        self.assertAlmostEqual(pair["arm attack"], 1 / 6)
        self.assertEqual(pair["base attack"], 0)
        lines = read.report(["main"], ["walls", "rush"], games="both", lab=self.lab)
        self.assertEqual((lines[2].split()[:2], lines[3].split()), (["walls", "1"], ["rush", "0"]))
        self.assertEqual(len(read.report(["main"], ["walls"], lab=self.lab)[2].split()), 2, "no game beside the original AI")


if __name__ == "__main__":
    unittest.main()
