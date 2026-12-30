#!/usr/bin/env python3
"""The Steam Workshop download (`civ6_control/steam_workshop.py`).

Operator 2026-12-06: "please get real strategy working correctly so we can
playtest this. and all other top mods. we want to run benchmarking on
everything." The top AI mods live only on the Workshop, so this host's own
Steam client downloads them. What must hold without a Steam client: it never
speaks to Steam as the game while a game is running, its child runs where
`steam_appid.txt` names Civilization VI, and an answer it cannot use is an
error, not an empty success.
"""

from __future__ import annotations

import contextlib
import ctypes
import io
import json
import os
import struct
import subprocess
import sys
import tempfile
import unittest
import urllib.parse
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from civ6_control import gamelock, steam_workshop, steam_workshop_x64  # noqa: E402


class Runner:
    def __init__(self, stdout: str, returncode: int = 0) -> None:
        self.stdout, self.returncode = stdout, returncode
        self.calls = []

    def __call__(self, argv, cwd=None, **kwargs):
        appid = Path(cwd, "steam_appid.txt").read_text().strip()
        self.calls.append({"argv": argv, "appid": appid})
        return subprocess.CompletedProcess(argv, self.returncode, self.stdout, "")


class DownloadTest(unittest.TestCase):
    def setUp(self) -> None:
        self.library = Path(__file__)  # any file: the runner never loads it
        native = mock.patch.object(steam_workshop_x64, "needed", return_value=False)
        native.start()
        self.addCleanup(native.stop)

    def test_read_subscription_without_downloading_or_releasing_the_game_lock(self) -> None:
        # 4 is an actual DownloadItem cache on the M5 Max. The game reported
        # zero subscriptions and omitted the AI fix despite its installed files.
        with mock.patch.object(steam_workshop, "_session") as session, \
                mock.patch.object(gamelock, "_holder", return_value={"pid": os.getpid()}) as holder:
            for state, expected in ((4, False), (5, True), (1, True), (13, True),
                                    (0, None), ("4", None), (True, None), (None, None)):
                session.return_value = {5: {"state": state}}
                self.assertIs(steam_workshop.subscribed(5), expected, state)
            self.assertIs(session.call_args.kwargs["lock"], contextlib.nullcontext)
            self.assertTrue(session.call_args.kwargs["state_only"])
            holder.return_value = {"pid": os.getpid() + 1}
            session.side_effect = RuntimeError("reserved")
            self.assertIsNone(steam_workshop.subscribed(5))
            self.assertIs(session.call_args.kwargs["lock"], steam_workshop._GameLock)

    def test_reading_the_state_without_a_game_install_cannot_exit_the_harness(self) -> None:
        with mock.patch.object(steam_workshop.env, "install_dir", side_effect=SystemExit("no game")):
            with self.assertRaisesRegex(RuntimeError, "no game"):
                steam_workshop._session([5], game_pids=lambda: [], state_only=True)
            self.assertIsNone(steam_workshop.subscribed(5))

    def test_subscription_child_asks_for_state_only(self) -> None:
        runner = Runner(json.dumps({"items": {"5": {"state": 4}}}))
        got = steam_workshop._session([5], game_pids=lambda: [], runner=runner, library=self.library,
                                      lock=contextlib.nullcontext, state_only=True)
        self.assertEqual(got, {5: {"state": 4}})
        argv = runner.calls[0]["argv"]
        self.assertEqual(argv[-2:], ["--state-only", "5"])
        lib = mock.Mock()
        lib.SteamAPI_ISteamUGC_GetItemState.return_value = 4
        with mock.patch("ctypes.CDLL", return_value=lib), contextlib.redirect_stdout(io.StringIO()) as out:
            steam_workshop.main(argv[argv.index("_child"):])
        self.assertEqual(json.loads(out.getvalue()), {"items": {"5": {"state": 4}}})
        lib.SteamAPI_ISteamUGC_DownloadItem.assert_not_called()
        lib.SteamAPI_ISteamUser_BLoggedOn.assert_not_called()
        lib.SteamAPI_Shutdown.assert_called_once()
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)
            steam_workshop_x64.prepare(path, self.library, b"STEAMUGC_INTERFACE_VERSION012",
                                       5, ["5"], state_only=True)
            request = (path / steam_workshop_x64.REQUEST_NAME).read_text()
            self.assertEqual(request.splitlines()[-2:], ["5", "state"])

    def test_a_windows_arm64_program_asks_an_x86_64_one(self) -> None:
        """Steam's library is x86-64 only. The request goes in a file: its path
        has an apostrophe and parentheses, and the command goes through `cmd`."""
        seen = {}

        def runner(argv, cwd=None, **kwargs):
            seen["argv"] = argv
            seen["appid"] = Path(cwd, "steam_appid.txt").read_text().strip()
            seen["request"] = Path(cwd, steam_workshop_x64.REQUEST_NAME).read_text(encoding="utf-8")
            seen["script"] = Path(cwd, argv[argv.index("-File") + 1]).read_text(encoding="ascii")
            return subprocess.CompletedProcess(argv, 0, '{"items": {"5": {"folder": "x"}}}\n', "")

        with mock.patch.object(steam_workshop_x64, "needed", return_value=True), \
                mock.patch.object(steam_workshop, "ugc_interface", return_value=b"STEAMUGC_INTERFACE_VERSION012"):
            got = steam_workshop.download_many([5, 7], game_pids=lambda: [], runner=runner, timeout_s=9,
                                               library=self.library, lock=contextlib.nullcontext)
        self.assertEqual(got[5], {"folder": "x"})
        self.assertIn("item 7", got[7]["error"])
        self.assertEqual(seen["appid"], "289070")
        self.assertEqual(seen["request"].splitlines(),
                         [str(self.library), "STEAMUGC_INTERFACE_VERSION012", "9", "5,7"])
        self.assertEqual(seen["argv"][seen["argv"].index("start"):][:6],
                         ["start", "", "/b", "/wait", "/machine", "amd64"])
        self.assertNotIn(str(self.library), " ".join(seen["argv"]))
        # The states the script waits on are this module's.
        self.assertIn(f"(state & {steam_workshop.INSTALLED}) == 0", seen["script"])
        self.assertIn(f"(state & ({steam_workshop.NEEDS_UPDATE} | {steam_workshop.DOWNLOADING} | "
                      f"{steam_workshop.DOWNLOAD_PENDING})) != 0", seen["script"])

    def test_only_a_windows_arm64_python_needs_it(self) -> None:
        mock.patch.stopall()
        for platform, needs in (("win-arm64", True), ("win-amd64", False),
                                ("macosx-14.0-arm64", False), ("linux-x86_64", False)):
            self.assertIs(steam_workshop_x64.needed(platform), needs, platform)

    def test_it_waits_for_no_game(self) -> None:
        runner = Runner("{}")
        with self.assertRaisesRegex(RuntimeError, "game is running"):
            steam_workshop.download_many([878717347], game_pids=lambda: [4242],
                                         runner=runner, library=self.library, lock=contextlib.nullcontext)
        self.assertEqual(runner.calls, [])

    def test_one_child_session_as_civilization_vi_for_every_item(self) -> None:
        runner = Runner(json.dumps({"items": {
            "878717347": {"folder": "/steam/878717347", "time_updated": 1552608000},
            "3019772473": {"error": "Steam refused to download item 3019772473"}}}))
        got = steam_workshop.download_many([878717347, 3019772473], game_pids=lambda: [],
                                           runner=runner, library=self.library, lock=contextlib.nullcontext)
        [call] = runner.calls
        self.assertEqual(call["appid"], "289070")
        self.assertEqual(call["argv"][-2:], ["878717347", "3019772473"])
        self.assertIn("_child", call["argv"])
        self.assertEqual(got[878717347]["folder"], "/steam/878717347")
        self.assertIn("error", got[3019772473])

    def test_a_failed_session_or_silence_is_an_error(self) -> None:
        for stdout in (json.dumps({"error": "SteamAPI_Init failed"}), "", "not json\n"):
            with self.assertRaises(RuntimeError, msg=stdout):
                steam_workshop.download_many([1], game_pids=lambda: [],
                                             runner=Runner(stdout, 1), library=self.library, lock=contextlib.nullcontext)

    def test_one_item_that_did_not_arrive_raises(self) -> None:
        runner = Runner(json.dumps({"items": {"5": {"error": "not installed within 300s"}}}))
        with self.assertRaisesRegex(RuntimeError, "not installed"):
            steam_workshop.download(5, game_pids=lambda: [], runner=runner, library=self.library, lock=contextlib.nullcontext)

    def test_command_reports_each_item_and_fails_a_partial_download(self) -> None:
        for items, code in (({5: {"folder": "five"}, 7: {"folder": "seven"}}, 0),
                            ({5: {"folder": "five"}, 7: {"error": "offline"}}, 1),
                            ({5: {"folder": "five"}}, 1), ({5: {}, 7: {"folder": ""}}, 1)):
            with mock.patch.object(steam_workshop, "download_many", return_value=items), \
                    contextlib.redirect_stdout(io.StringIO()) as out:
                self.assertEqual(steam_workshop.main(["download", "5", "7"]), code, items)
                self.assertEqual(json.loads(out.getvalue()), {str(k): v for k, v in items.items()})

    def test_a_helper_that_crashed_or_omitted_an_item_cannot_succeed(self) -> None:
        for items, code in (({"5": {"folder": "earlier"}}, 1), ({}, 0), ({"5": {"state": 5}}, 0),
                            ({"5": {"folder": True}}, 0), ({"5": {"folder": " "}}, 0)):
            runner = Runner(json.dumps({"items": items}), code)
            with self.assertRaisesRegex(RuntimeError, "helper|folder|item"):
                steam_workshop.download(5, game_pids=lambda: [], runner=runner,
                                        library=self.library, lock=contextlib.nullcontext)

    def test_command_outputs_a_session_failure_once_and_only_requests_each_item_once(self) -> None:
        runner = Runner(json.dumps({"items": {"5": {"folder": "ok"}}}))
        steam_workshop.download_many([5, 5], game_pids=lambda: [], runner=runner, library=self.library,
                                     lock=contextlib.nullcontext)
        self.assertEqual(runner.calls[0]["argv"].count("5"), 1)
        with mock.patch.object(steam_workshop, "download_many", side_effect=RuntimeError("game is running")), \
                contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(steam_workshop.main(["download", "5"]), 1)
            self.assertEqual(json.loads(out.getvalue()), {"error": "game is running"})

    def test_a_missing_library_is_named(self) -> None:
        with self.assertRaisesRegex(RuntimeError, "no Steam API library"):
            steam_workshop.download_many([1], game_pids=lambda: [], runner=Runner("{}"),
                                         library=Path("/nonexistent/libsteam_api.dylib"),
                                         lock=contextlib.nullcontext)

    def test_the_session_holds_the_installation_and_stays_short(self) -> None:
        held = []

        @contextlib.contextmanager
        def lock():
            held.append("in")
            yield
            held.append("out")

        runner = Runner(json.dumps({"items": {"5": {"folder": "/steam/5"}}}))
        steam_workshop.download_many([5], game_pids=lambda: [], runner=runner,
                                     library=self.library, lock=lock)
        self.assertEqual(held, ["in", "out"])
        # `civ6_play` waits 30 s for the lock (`--lock-wait 30` from the climb).
        self.assertLess(steam_workshop.SESSION_S + 0, 30)
        self.assertEqual(runner.calls[0]["argv"][runner.calls[0]["argv"].index("_child") + 2],
                         str(steam_workshop.SESSION_S))

    def test_a_reserved_installation_or_a_game_started_meanwhile_refuses(self) -> None:
        @contextlib.contextmanager
        def reserved():
            raise RuntimeError("the installation is reserved (pid 7 holds it)")
            yield  # pragma: no cover

        runner = Runner("{}")
        with self.assertRaisesRegex(RuntimeError, "reserved"):
            steam_workshop.download_many([5], game_pids=lambda: [], runner=runner,
                                         library=self.library, lock=reserved)
        answers = iter([[], [4242]])
        with self.assertRaisesRegex(RuntimeError, "game started"):
            steam_workshop.download_many([5], game_pids=lambda: next(answers), runner=runner,
                                         library=self.library, lock=contextlib.nullcontext)
        self.assertEqual(runner.calls, [])

    def test_ready_means_installed_with_nothing_left_to_fetch(self) -> None:
        self.assertTrue(steam_workshop.ready(steam_workshop.INSTALLED))
        self.assertTrue(steam_workshop.ready(steam_workshop.INSTALLED | steam_workshop.LEGACY))
        for busy in (steam_workshop.NEEDS_UPDATE, steam_workshop.DOWNLOADING,
                     steam_workshop.DOWNLOAD_PENDING):
            self.assertFalse(steam_workshop.ready(steam_workshop.INSTALLED | busy))
        self.assertFalse(steam_workshop.ready(0))


class SteamCallbacks(unittest.TestCase):
    def setUp(self):
        self.lib = mock.Mock()
        self.lib.SteamAPI_GetHSteamUser.return_value = 4
        self.lib.SteamAPI_GetHSteamPipe.return_value = 8
        self.lib.SteamAPI_ISteamUser_BLoggedOn.return_value = True
        self.lib.SteamAPI_ISteamUGC_GetItemState.return_value = 5  # logged-off Steam can still report this
        self.lib.SteamAPI_ISteamUGC_GetItemInstallInfo.side_effect = self.install
        self.lib.SteamAPI_ManualDispatch_GetNextCallback.side_effect = self.callback
        self.frames = []

    def install(self, ugc, item, size, folder, length, stamp):
        folder.value = f"/item/{item}".encode()
        return True

    def callback(self, pipe, target):
        self.assertEqual(pipe, 8)
        if not self.frames or self.frames[0] is None:
            if self.frames:
                self.frames.pop(0)
            return False
        kind, payload = self.frames.pop(0)
        self.buffer = ctypes.create_string_buffer(payload)
        # Write the SDK CallbackMsg_t as an independent native buffer.
        raw = struct.pack("@iiPi", 4, kind, ctypes.addressof(self.buffer), len(payload))
        ctypes.memmove(target, raw, len(raw))
        return True

    def event(self, item, result, app=289070):
        return 3406, struct.pack("<I4xQi4x" if sys.platform == "win32" else "<IQi", app, item, result)

    def child(self, items):
        ticks = iter(i / 4 for i in range(50))
        with mock.patch("ctypes.CDLL", return_value=self.lib), mock.patch.object(steam_workshop, "time") as clock:
            clock.monotonic.side_effect = lambda: next(ticks)
            return steam_workshop._child("fake", items, 2)["items"]

    def test_offline_steam_can_report_installed_but_cannot_confirm_a_download(self):
        self.lib.SteamAPI_ISteamUser_BLoggedOn.return_value = False
        got = self.child([5, 7])
        for item in ("5", "7"):
            self.assertIn("offline", got[item]["error"])
            self.assertIn("sign in", got[item]["error"])
        self.lib.SteamAPI_ISteamUGC_DownloadItem.assert_not_called()
        self.lib.SteamAPI_ISteamUGC_GetItemInstallInfo.assert_not_called()
        self.lib.SteamAPI_Shutdown.assert_called_once()

    def test_wait_for_our_item_and_game_and_discard_failed_or_unconfirmed_cached_copies(self):
        self.frames = [(42, b"other"), self.event(5, 1, app=999), self.event(456, 1),
                       (3406, b"short"), None, self.event(5, 16), self.event(7, 1)]
        got = self.child([5, 7, 9])
        self.assertIn("16", got["5"]["error"])
        self.assertEqual(got["7"]["folder"], "/item/7")
        self.assertIn("confirm", got["9"]["error"])
        self.lib.SteamAPI_ISteamUGC_GetItemInstallInfo.assert_called_once()
        self.lib.SteamAPI_ManualDispatch_FreeLastCallback.assert_has_calls([mock.call(8)] * 6)
        self.lib.SteamAPI_RunCallbacks.assert_not_called()
        self.lib.SteamAPI_Shutdown.assert_called_once()

    def test_confirmation_is_required_even_if_the_client_says_installed_immediately(self):
        self.frames = [None, None, self.event(5, 1)]
        self.lib.SteamAPI_ISteamUGC_GetItemState.side_effect = [21, 5]
        got = self.child([5])
        self.assertEqual(got["5"]["folder"], "/item/5")
        self.assertGreaterEqual(self.lib.SteamAPI_ManualDispatch_RunFrame.call_count, 4)
        self.lib.SteamAPI_ManualDispatch_FreeLastCallback.assert_called_once_with(8)

    def test_older_library_still_polls_for_an_install_and_explains_a_refusal(self):
        self.lib.SteamAPI_ManualDispatch_Init = None
        self.lib.SteamAPI_SteamUser_v021 = None
        self.lib.SteamAPI_ISteamUGC_DownloadItem.side_effect = [True, False]
        got = self.child([5, 7])
        self.assertEqual(got["5"]["folder"], "/item/5")
        self.assertIn("sign in", got["7"]["error"])
        self.lib.SteamAPI_RunCallbacks.assert_called()


class DetailsTest(unittest.TestCase):
    def test_mac_with_empty_openssl_paths_can_use_the_system_certificate_bundle(self) -> None:
        with (mock.patch.object(sys, "platform", "darwin"), mock.patch.dict(os.environ, {}, clear=True),
              mock.patch.object(steam_workshop.ssl, "get_default_verify_paths") as defaults,
              mock.patch.object(Path, "is_file", return_value=True),
              mock.patch.object(steam_workshop.ssl, "create_default_context") as context,
              mock.patch.object(steam_workshop.urllib.request, "urlopen") as opener):
            defaults.return_value.cafile = defaults.return_value.capath = None
            steam_workshop._open_details("test", timeout=9)
            context.assert_called_once_with(cafile="/etc/ssl/cert.pem")
            opener.assert_called_once_with("test", timeout=9, context=context.return_value)
            for variable in ("SSL_CERT_FILE", "SSL_CERT_DIR"):
                with mock.patch.dict(os.environ, {variable: "private"}):
                    steam_workshop._open_details("test", timeout=9)
                    opener.assert_called_with("test", timeout=9)
            defaults.return_value.cafile = "/configured"
            steam_workshop._open_details("test", timeout=9)
            opener.assert_called_with("test", timeout=9)

    def test_the_open_details_call_is_asked_for_every_item(self) -> None:
        seen = {}

        def opener(request, timeout=None):
            seen["url"] = request.full_url
            seen["form"] = urllib.parse.parse_qs(request.data.decode())
            return io.BytesIO(json.dumps({"response": {"publishedfiledetails": [
                {"publishedfileid": "878717347", "result": 1, "title": "AI+",
                 "hcontent_file": "1297974185720816025", "file_size": "1794489",
                 "time_updated": 1552608000, "lifetime_subscriptions": 213689,
                 "consumer_app_id": 289070}]}}).encode())

        got = steam_workshop.details([878717347, 3019772473], opener=opener)
        self.assertEqual(seen["url"], steam_workshop.DETAILS_URL)
        self.assertEqual(seen["form"]["itemcount"], ["2"])
        self.assertEqual(seen["form"]["publishedfileids[1]"], ["3019772473"])
        self.assertEqual(got[878717347]["title"], "AI+")
        self.assertEqual(got[878717347]["subscriptions"], 213689)
        self.assertEqual(got[878717347]["manifest"], "1297974185720816025")
        self.assertEqual(got[878717347]["file_size"], "1794489")


class CrossPlatformHelperTest(unittest.TestCase):
    def test_steam_library_resolves_macos_and_windows_paths(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            with mock.patch.object(steam_workshop.env, "on_windows", return_value=False):
                self.assertEqual(
                    steam_workshop.steam_library(root),
                    root / "Civ6.app" / "Contents" / "MacOS" / "libsteam_api.dylib",
                )
            with mock.patch.object(steam_workshop.env, "on_windows", return_value=True):
                win_dir = root / "Base" / "Binaries" / "Win64Steam"
                self.assertEqual(steam_workshop.steam_library(root), win_dir / "steam_api64.dll")
                win_dir.mkdir(parents=True)
                (win_dir / "steam_api.dll").write_bytes(b"dll")
                self.assertEqual(steam_workshop.steam_library(root), win_dir / "steam_api.dll")
                (win_dir / "steam_api64.dll").write_bytes(b"dll64")
                self.assertEqual(steam_workshop.steam_library(root), win_dir / "steam_api64.dll")

    def test_the_interface_version_is_the_installed_games_own(self) -> None:
        """Windows 1.0.12.74 was built with ISteamUGC 012, the Mac with 015. A
        flat call handed the other's object answers nonsense: state 3378641479
        and an empty folder (measured 2026-12-16)."""
        with tempfile.TemporaryDirectory() as tmp:
            library = Path(tmp) / "steam_api64.dll"
            self.assertEqual(steam_workshop.ugc_interface(library),
                             b"STEAMUGC_INTERFACE_VERSION012", "nothing to read: the measured one")
            game = Path(tmp) / "CivilizationVI.exe"
            game.write_bytes(b"\0STEAMUGC_INTERFACE_VERSION014\0")
            self.assertEqual(steam_workshop.ugc_interface(library),
                             b"STEAMUGC_INTERFACE_VERSION014")
            game.write_bytes(b"STEAMUGC_INTERFACE_VERSION014 STEAMUGC_INTERFACE_VERSION013")
            self.assertEqual(steam_workshop.ugc_interface(library),
                             b"STEAMUGC_INTERFACE_VERSION012", "two names say nothing")
            self.assertEqual(steam_workshop.ugc_interface(Path(tmp) / "libsteam_api.dylib"),
                             steam_workshop.UGC_INTERFACE)

    def test_an_item_with_no_folder_is_not_the_working_directory(self) -> None:
        from civ6_control import player_mods  # noqa: PLC0415
        name = "quick-deals"
        with tempfile.TemporaryDirectory() as tmp, \
                mock.patch.object(player_mods, "find_local_source",
                                  return_value=("missing", None)), \
                mock.patch.object(player_mods, "_copy_payload") as copied:
            ready, errors = player_mods.ensure_fetched(
                [name], downloader=lambda ids, **_kw: {ids[0]: {"folder": "", "state": 7}},
                workshop_dirs=[], mods_db=Path(tmp) / "none.sqlite")
        self.assertEqual((ready, errors), ([], {name: "Steam returned no folder"}))
        copied.assert_not_called()

    def test_child_command_uses_subcommand_when_frozen_and_console_exe_on_windows(self) -> None:
        lib = Path("/game/libsteam_api.dylib")
        checkout = steam_workshop.child_command(lib, 20.0, ["1", "2"],
                                                frozen=False, executable="/usr/bin/python3",
                                                windows=False)
        self.assertEqual(checkout[:2], ["/usr/bin/python3", "-I"])
        self.assertEqual(checkout[-4:], ["_child", str(lib), "20.0", "1", "2"][-4:])

        mac_frozen = steam_workshop.child_command(lib, 20.0, ["1"],
                                                  frozen=True, executable="/app/civvis-hotseat",
                                                  windows=False)
        self.assertEqual(mac_frozen, ["/app/civvis-hotseat", "steam-workshop", "_child",
                                      str(lib), "20.0", "1"])

        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            gui = folder / "CIVVIS.exe"
            cli = folder / "civvis-hotseat.exe"
            gui.write_bytes(b"gui")
            cli.write_bytes(b"cli")
            win_frozen = steam_workshop.child_command(lib, 20.0, ["1"],
                                                      frozen=True, executable=str(gui),
                                                      windows=True)
            self.assertEqual(win_frozen[0], str(cli))
            self.assertEqual(win_frozen[1:3], ["steam-workshop", "_child"])

    def test_child_reports_dll_load_failure_as_structured_error(self) -> None:
        result = steam_workshop._child("/nonexistent/libsteam_api.dylib", [1], 5.0)
        self.assertIn("error", result)
        self.assertIn("could not load Steam API library", result["error"])

    def test_windows_download_passes_create_no_window(self) -> None:
        seen = {}

        def runner(argv, **kwargs):
            seen.update(kwargs)
            return subprocess.CompletedProcess(
                argv, 0, json.dumps({"items": {"5": {"folder": "/steam/5"}}}), "")

        with mock.patch.object(steam_workshop.env, "on_windows", return_value=True), \
                mock.patch.object(steam_workshop.subprocess, "CREATE_NO_WINDOW", 0x08000000, create=True):
            got = steam_workshop.download_many([5], game_pids=lambda: [], runner=runner,
                                               library=Path(__file__), lock=contextlib.nullcontext)
        self.assertEqual(got[5]["folder"], "/steam/5")
        self.assertEqual(seen.get("creationflags"), 0x08000000)
        self.assertGreaterEqual(seen.get("timeout", 0), steam_workshop.SESSION_S + 20)


if __name__ == "__main__":
    unittest.main()
