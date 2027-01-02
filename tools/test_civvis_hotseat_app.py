#!/usr/bin/env python3
"""The hotseat companion's one program, and the harness pieces it freezes.

The frozen bundle itself is built and run by `.github/workflows/hotseat-bundle.yml`
on macOS and Windows; these run from the checkout on every pull request, so the
routing, the self-check and the Windows branches of the lock cannot rot between
bundle builds.
"""

from __future__ import annotations

import json
import os
import re
import sqlite3
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE / "civ6_control"))

import civ6_hotseat as hotseat  # noqa: E402
import civvis_hotseat_app as app  # noqa: E402
import package_hotseat  # noqa: E402
from civ6_control import gamelock  # noqa: E402
from civ6_control import install as modinstall  # noqa: E402

APP = HERE / "civvis_hotseat_app.py"

#: Stands in for `civvis_orders --serve`: one JSON answer per turn on stdin.
FAKE_DECIDER = """#!/usr/bin/env python3
import json, sys
if "--workshop-agent" in sys.argv:
    name = sys.argv[sys.argv.index("--workshop-agent") + 1]
    print(json.dumps({"kind": "genome", "source": "strategies::planner_named", "strategy": name,
                      "victory": TARGETS[name], "treatments": ["no-city-limit-2"],
                      "production_on": ["another"], "forced": []}), file=sys.stderr, flush=True)
for line in sys.stdin:
    turn = int(line.strip() or 0)
    print(json.dumps({"turn": turn, "note": "fake decider", "orders": [
        {"kind": "research", "subject": None, "verb": "TECH_MINING", "x": None, "y": None},
        {"kind": "unit", "subject": 65536, "verb": "FOUND_CITY", "x": 31, "y": 12}]}),
        flush=True)
"""


def run_app(*args: str, env: dict | None = None, timeout: float = 120) -> subprocess.CompletedProcess:
    return subprocess.run([sys.executable, str(APP), *args], capture_output=True, text=True,
                          timeout=timeout, env={**os.environ, **(env or {})},
                          cwd=tempfile.gettempdir())


class RoutingTest(unittest.TestCase):
    def test_the_worker_name_is_the_harness_name(self):
        """The harness asks for it and this program answers to it: one name."""
        self.assertEqual(app.WORKER_COMMAND, hotseat.WORKER_COMMAND)
        self.assertEqual(hotseat.WORKER_COMMAND, "civ6_brain.py",
                         "the stale-worker check and gamelock match on the script name")

    def test_the_worker_route_is_the_brain(self):
        done = run_app("civ6_brain.py", "--help")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("--run-dir", done.stdout)
        self.assertIn("--github-refresh-seconds", done.stdout)

    def test_help_lists_the_programs_commands_and_the_harness_options(self):
        done = run_app("--help")
        self.assertEqual(done.returncode, 0, done.stderr)
        for word in ("doctor", "selfcheck", "--players", "--stop", "--status"):
            self.assertIn(word, done.stdout)

    def test_a_frozen_harness_asks_for_the_worker_by_name(self):
        seat = Path("/r/hs-p1")
        with mock.patch.object(hotseat, "FROZEN", True):
            frozen = hotseat.brain_command(seat, Path("/r/o.sqlite"), Path("/r/b"), "civvis")
        source = hotseat.brain_command(seat, Path("/r/o.sqlite"), Path("/r/b"), "civvis")
        self.assertEqual(frozen[:2], [sys.executable, "civ6_brain.py"])
        self.assertEqual(source[:2], [sys.executable, str(HERE / "civ6_brain.py")],
                         "a run from a checkout is unchanged")
        self.assertEqual(frozen[2:], source[2:])

    def test_from_a_checkout_nothing_about_the_decider_changes(self):
        self.assertFalse(hotseat.FROZEN)
        self.assertIsNone(hotseat.BUNDLED_BIN)
        if os.name != "nt":
            self.assertEqual(hotseat.ORDERS_NAME, "civvis_orders")
            self.assertEqual(hotseat.worker_session(), {"start_new_session": True})

    def test_a_frozen_harness_tries_its_own_decider_first(self):
        with tempfile.TemporaryDirectory() as temporary:
            bundled = Path(temporary) / hotseat.ORDERS_NAME
            bundled.write_text("#!/bin/sh\n")
            bundled.chmod(0o755)
            with mock.patch.object(hotseat, "BUNDLED_BIN", bundled):
                self.assertEqual(hotseat.resolve_orders_bin(None), bundled)


class ManualLobbyFrozenTest(unittest.TestCase):
    """`civvis-hotseat --manual-lobby`, the mode the bundle is for."""

    def test_from_the_command_line_the_harness_reads_argv_itself(self):
        """So its module-level switch sees `--manual-lobby` before anything of
        `civ6_control` loads, and an abbreviated flag can re-execute."""
        with mock.patch.object(hotseat, "main", return_value=0) as harness, \
                mock.patch.object(sys, "argv", ["civvis-hotseat", "--status"]):
            app.main()
            app.main(["--status"])
        self.assertEqual([call.args for call in harness.call_args_list],
                         [(None,), (["--status"],)])

    def test_single_player_is_the_rivals_program_until_the_game_closes(self):
        import civ6_solo  # noqa: PLC0415

        with mock.patch.object(civ6_solo, "main", return_value=0) as main, \
                mock.patch.dict(os.environ):
            os.environ.pop("CIVVIS_SCREEN_FREE", None)
            self.assertEqual(app.main(["single-player", "--tag", "t"]), 0)
            self.assertEqual(os.environ["CIVVIS_SCREEN_FREE"], "1")
        main.assert_called_once_with(["--person", "--with-game", "--tag", "t"])
        args = civ6_solo.parser().parse_args(main.call_args.args[0])
        self.assertTrue(args.person and args.with_game)

    def test_mods_and_steam_workshop_commands_route_without_loading_harness(self):
        from civ6_control import player_mods, steam_workshop  # noqa: PLC0415

        with mock.patch.object(player_mods, "main", return_value=0) as pmain:
            self.assertEqual(app.main(["mods"]), 0)
            self.assertEqual(app.main(["mods", "fetch", "--bbs"]), 0)
        self.assertEqual([c.args for c in pmain.call_args_list],
                         [(["status"],), (["fetch", "--bbs"],)])

        with mock.patch.object(steam_workshop, "main", return_value=0) as wmain:
            self.assertEqual(app.main(["steam-workshop", "_child", "/lib", "20", "1"]), 0)
        wmain.assert_called_once_with(["_child", "/lib", "20", "1"])

    def _reexec(self, frozen: bool) -> list[str]:
        with mock.patch.object(hotseat, "FROZEN", frozen), \
                mock.patch.object(hotseat.screen_free, "engaged", return_value=False), \
                mock.patch.object(hotseat, "read_current", return_value=None), \
                mock.patch.object(sys, "argv", ["civvis-hotseat", "--manual"]), \
                mock.patch.object(hotseat.os, "execve",
                                  side_effect=SystemExit("re-executed")) as execve:
            with self.assertRaises(SystemExit):
                hotseat.main()
        program, argv, environ = execve.call_args.args
        self.assertEqual(program, sys.executable)
        self.assertEqual(environ["CIVVIS_SCREEN_FREE"], "1")
        return argv

    def test_an_abbreviated_flag_restarts_the_frozen_program_screen_free(self):
        self.assertEqual(self._reexec(frozen=True), [sys.executable, "--manual"])

    def test_from_a_checkout_it_restarts_the_script_as_before(self):
        self.assertEqual(self._reexec(frozen=False),
                         [sys.executable, str(HERE / "civ6_hotseat.py"), "--manual"])


class HarnessRecognitionTest(unittest.TestCase):
    """`--status` and `--stop` recognise a harness pid by its command line."""

    def test_the_script_and_the_bundles_program_are_harnesses(self):
        for command in ("/usr/bin/python3 tools/civ6_hotseat.py --tag t",
                        "/Users/p/Downloads/civvis-hotseat/civvis-hotseat --manual-lobby",
                        "./civvis-hotseat",
                        "/usr/bin/python3 /r/tools/civvis_hotseat_app.py --manual-lobby",
                        '"C:\\Users\\p\\civvis-hotseat\\civvis-hotseat.exe" --tag t'):
            with self.subTest(command=command):
                self.assertTrue(hotseat.is_harness_command(command))

    def test_a_worker_or_a_folder_of_the_same_name_is_not(self):
        for command in ("/b/civvis-hotseat/civvis-hotseat civ6_brain.py --run-dir /r/t-p1",
                        "python3 /r/tools/civvis_hotseat_app.py civ6_brain.py --run-dir /r/t-p1",
                        "/bin/bash /Users/p/civvis-hotseat/civ6-hotseat.sh supervise",
                        "/Users/p/civvis-hotseat-main/target/release/civvis_orders --serve",
                        ""):
            with self.subTest(command=command):
                self.assertFalse(hotseat.is_harness_command(command))


class WindowsBranchesOfTheLockTest(unittest.TestCase):
    """⚠ `os.kill(pid, 0)` is a console Ctrl-C on Windows: a stale holder read
    as alive forever, and the next game was refused until somebody deleted the
    lock by hand. Windows asks `civ6_env` instead; POSIX is untouched."""

    def test_windows_asks_civ6_env_whether_the_holder_lives(self):
        with mock.patch.object(gamelock.sys, "platform", "win32"), \
                mock.patch("civ6_env.pid_alive", return_value=False) as alive, \
                mock.patch.object(gamelock.os, "kill",
                                  side_effect=AssertionError("os.kill on Windows")):
            self.assertFalse(gamelock._alive(4242))
        alive.assert_called_once_with(4242)

    def test_windows_reads_command_lines_without_ps(self):
        rows = [(7, '"C:\\b\\civvis-hotseat.exe" civ6_brain.py --run-dir C:\\r\\t-p1')]
        with mock.patch.object(gamelock.sys, "platform", "win32"), \
                mock.patch("civ6_env.windows_command_lines", return_value=rows), \
                mock.patch("subprocess.run", side_effect=AssertionError("ran ps")):
            self.assertEqual(gamelock._processes(), rows)

    def test_posix_keeps_its_own_probe(self):
        if os.name == "nt":
            self.skipTest("POSIX only")
        with mock.patch("civ6_env.pid_alive", side_effect=AssertionError("rerouted")):
            self.assertTrue(gamelock._alive(os.getpid()))


class BundleInputsTest(unittest.TestCase):
    def test_the_fixture_is_a_real_opening_board_with_nothing_personal(self):
        text = app.FIXTURE.read_text(encoding="utf-8")
        kinds = [json.loads(line)["kind"] for line in text.splitlines()]
        for kind in ("seat", "tiles", "tiles_done", "state"):
            self.assertIn(kind, kinds)
        self.assertEqual(kinds[-1], "state", "the board the worker answers is the last record")
        for marker in ("/Users/", "/home/", "C:\\\\Users", "mar" "tin"):
            self.assertNotIn(marker, text)

    def test_the_bundle_ships_the_mod_without_its_test_files(self):
        shipped = [path.name for path in package_hotseat.mod_files()]
        self.assertTrue(set(modinstall.SCRIPTS) <= set(shipped))
        self.assertIn("CivvisControl.modinfo", shipped)
        self.assertFalse([name for name in shipped if name.endswith("_test.lua")])

    def test_the_bundle_ships_both_live_lists_or_is_not_built(self):
        # Before 2026-11-28 it shipped neither: "no live list in this install",
        # the bare genome and no mod arms in every bundle game.
        shipped = package_hotseat.deploy_files()
        self.assertEqual([path.name for path in shipped],
                         ["live-force-on.txt", "live-mod-arms.txt", "hotseat-force-on.txt",
                          "large-table-force-off.txt", "large-table-force-on.txt"])
        self.assertTrue(all(path.is_file() for path in shipped))
        self.assertEqual({path.name for path in shipped},
                         {hotseat.LIVE_FORCE_FILE.name, hotseat.MOD_ARMS_FILE.name,
                          hotseat.HOTSEAT_FORCE_FILE.name, hotseat.LARGE_TABLE_OFF_FILE.name,
                          hotseat.LARGE_TABLE_FORCE_FILE.name},
                         "under the names the harness reads")
        with tempfile.TemporaryDirectory() as temporary:
            gone = package_hotseat.REPO / "deploy" / "no-such-list.txt"
            with mock.patch.object(package_hotseat, "DEPLOY", (shipped[0], gone)):
                with self.assertRaises(SystemExit) as stopped:
                    package_hotseat.deploy_files()
            self.assertIn("deploy/no-such-list.txt missing", str(stopped.exception))
            del temporary

    def test_the_bundle_ships_every_lane_list_where_the_harness_reads_it(self):
        # Globbed, so a new lane's file ships without a line here; a bundle
        # without them armed a `moonshot` seat with none of its lane's genes.
        shipped = package_hotseat.lane_files()
        self.assertIn("science.txt", [path.name for path in shipped])
        self.assertEqual({path.parent for path in shipped}, {hotseat.LANE_FORCE_DIR})
        source = Path(package_hotseat.__file__).read_text(encoding="utf-8")
        self.assertIn('"lanes": {path.name: sha256_file(path) for path in lanes},', source)
        spec = self.spec("darwin")
        for path in shipped:
            self.assertIn(repr((str(path), "deploy/lane-force-on")), spec)

    def spec(self, system: str) -> str:
        return package_hotseat.spec_text(
            pinned=Path("/stage") / package_hotseat.ORDERS_NAME,
            manifest_file=Path("/stage/bundle.json"), mod=package_hotseat.mod_files(),
            deploy=package_hotseat.deploy_files(), lanes=package_hotseat.lane_files(),
            version="2026.12.01", system=system)

    def test_the_spec_ships_everything_where_the_frozen_tools_look(self):
        for system in ("darwin", "win32", "linux"):
            spec = self.spec(system)
            compile(spec, f"{system}.spec", "exec")
            self.assertIn(repr((str(Path("/stage") / package_hotseat.ORDERS_NAME), ".")), spec,
                          "the decider beside the program (`civ6_hotseat.BUNDLED_BIN`)")
            self.assertIn(repr(("/stage/bundle.json", ".")), spec)
            self.assertIn(repr((str(package_hotseat.FIXTURE), "fixtures")), spec)
            for path in package_hotseat.mod_files():
                self.assertIn(repr((str(path), "civ6_control/mod")), spec)
            for path in package_hotseat.deploy_files():
                self.assertIn(repr((str(path), "deploy")), spec)
            self.assertIn("('X utf8', None, 'OPTION')", spec, "Python's UTF-8 mode")
            for module in ("civ6_brain", "civvis_play_app", "civ6_control.player_mods",
                           "civ6_control.steam_workshop", "tkinter"):
                self.assertIn(repr(module), spec.split("hiddenimports=")[1].split("\n")[0])

    def test_macos_gets_one_application_and_windows_two_programs_over_one_runtime(self):
        mac, windows = self.spec("darwin"), self.spec("win32")
        self.assertIn("BUNDLE(coll, name='CIVVIS.app'", mac)
        self.assertIn("bundle_identifier='ai.civvis.hotseat'", mac)
        self.assertIn("name='civvis-hotseat', console=False", mac,
                      "a console program in a bundle is marked background-only")
        self.assertEqual(mac.count("EXE("), 1)
        self.assertIn("name='civvis-hotseat', console=True", windows)
        self.assertIn("name='CIVVIS', console=False", windows)
        self.assertIn("COLLECT(exe, window, a.binaries", windows)
        self.assertNotIn("BUNDLE(", windows)
        dist = Path("dist")
        self.assertEqual(package_hotseat.program_path(dist, "darwin"),
                         dist / "CIVVIS.app" / "Contents" / "MacOS" / "civvis-hotseat")
        self.assertEqual(package_hotseat.window_path(dist, "darwin"), dist / "CIVVIS.app")
        self.assertEqual(package_hotseat.program_path(dist, "win32"),
                         dist / "civvis-hotseat" / "civvis-hotseat.exe")
        self.assertEqual(package_hotseat.window_path(dist, "win32"),
                         dist / "civvis-hotseat" / "CIVVIS.exe")
        self.assertEqual(package_hotseat.player_path(dist, "win32"), dist / "civvis-hotseat")
        self.assertEqual(package_hotseat.program_path(dist, "linux"),
                         dist / "civvis-hotseat" / "civvis-hotseat")
        # The harness recognises its own program at each of those paths.
        for system in ("darwin", "win32", "linux"):
            program = package_hotseat.program_path(Path("/x/dist"), system)
            self.assertTrue(hotseat.is_harness_command(f"{program} --manual-lobby"), program)
            self.assertFalse(hotseat.is_harness_command(f"{program} civ6_brain.py --run-dir r"))

    def test_the_window_has_its_icon_in_both_formats(self):
        icns = (package_hotseat.ICONS / "civvis.icns").read_bytes()
        ico = (package_hotseat.ICONS / "civvis.ico").read_bytes()
        self.assertEqual(icns[:4], b"icns")
        self.assertEqual(int.from_bytes(icns[4:8], "big"), len(icns))
        self.assertEqual(ico[:4], b"\x00\x00\x01\x00")
        self.assertGreaterEqual(int.from_bytes(ico[4:6], "little"), 4, "several sizes")
        self.assertIn("civvis.icns", self.spec("darwin"))
        self.assertIn("civvis.ico", self.spec("win32"))

    def test_frozen_the_harness_reads_the_bundles_own_lists(self):
        with tempfile.TemporaryDirectory() as temporary:
            probe = ("import sys; sys.frozen = True; sys._MEIPASS = sys.argv[1]; "
                     f"sys.path.insert(0, {str(HERE)!r}); import civ6_hotseat as h; "
                     "print(h.LIVE_FORCE_FILE); print(h.MOD_ARMS_FILE); print(h.BUNDLED_BIN.parent); "
                     "print(h.HOTSEAT_FORCE_FILE); print(h.LANE_FORCE_DIR)")
            done = subprocess.run([sys.executable, "-c", probe, temporary], capture_output=True,
                                  text=True, timeout=120)
            self.assertEqual(done.returncode, 0, done.stderr)
            genes, arms, bundled, extra, lanes = done.stdout.split()
            self.assertEqual(extra, str(Path(temporary, "deploy", "hotseat-force-on.txt")))
            self.assertEqual(lanes, str(Path(temporary, "deploy", "lane-force-on")))
            root = str(Path(temporary))
            self.assertEqual(genes, str(Path(root, "deploy", "live-force-on.txt")))
            self.assertEqual(arms, str(Path(root, "deploy", "live-mod-arms.txt")))
            self.assertEqual(bundled, root, "beside its own decider")
        # From a checkout: the checkout's, as the ladder's supervisor reads them.
        self.assertEqual(hotseat.LIVE_FORCE_FILE, HERE.parent / "deploy" / "live-force-on.txt")
        self.assertEqual(hotseat.MOD_ARMS_FILE, hotseat.play.TREE_MOD_ARMS_FILE)

    def test_the_platform_tag_names_system_and_architecture(self):
        system, machine = package_hotseat.platform_tag().split("-", 1)
        self.assertIn(system, ("macos", "windows", "linux"))
        self.assertTrue(machine)


class PlayersNameTest(unittest.TestCase):
    """Civ VI drops an apostrophe from a path, so an O'Neil's own folder will not do."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.shared = Path(folder.name)

    def chosen(self, home: str, environ: dict | None = None, windows: bool = False):
        return app.folder_civ_can_open(Path(home), environ or {}, windows=windows, shared=self.shared)

    def test_only_an_apostrophe_moves_the_games(self):
        for home in ("/Players/anna", "/Players/Jürgen Müller", "/Players/李雷", "/Players/a & b (2)"):
            with self.subTest(home=home):
                self.assertIsNone(self.chosen(home))
        self.assertEqual(list(self.shared.iterdir()), [])
        for windows in (False, True):
            folder = self.chosen("/Players/Seán O'Neil", windows=windows)
            self.assertEqual(folder, self.shared / "CIVVIS-SenONeil")
            self.assertTrue(folder.is_dir())
            self.assertIsNone(hotseat.orders_db_path_error(folder / "runs" / "orders.sqlite", windows=False))
        self.assertEqual(self.chosen("/Players/李'雷").name, "CIVVIS-player")

    def test_a_folder_the_player_named_stays(self):
        self.assertIsNone(self.chosen("/Players/O'Neil", {"CIVVIS_HOTSEAT_RUNS": "/somewhere"}))

    @unittest.skipIf(os.name == "nt", "owners are asked about on a Mac")
    def test_a_folder_somebody_else_made_is_not_used(self):
        (self.shared / "CIVVIS-ONeil").mkdir()
        with mock.patch.object(app.os, "getuid", return_value=os.getuid() + 1):
            self.assertIsNone(self.chosen("/Players/O'Neil"))
        self.assertIsNone(app.folder_civ_can_open(Path("/Players/O'Neil"), {}, windows=False,
                                                  shared=self.shared / "none"))

    def test_the_whole_program_keeps_its_games_there(self):
        home = self.shared / "O'Neil"
        home.mkdir()
        with mock.patch.object(app, "folder_civ_can_open", return_value=self.shared / "CIVVIS-ONeil"), \
                mock.patch.dict(os.environ, {"CIVVIS_HOTSEAT_RUNS": ""}), \
                mock.patch.object(app, "doctor", side_effect=lambda argv: self.seen.append(
                    os.environ["CIVVIS_HOTSEAT_RUNS"]) or 0):
            self.seen: list[str] = []
            self.assertEqual(app.main(["doctor"]), 0)
        self.assertEqual(self.seen, [str(self.shared / "CIVVIS-ONeil" / "runs")])


class DoctorTest(unittest.TestCase):
    def test_the_doctor_reports_a_fabricated_machine(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            (base / "install").mkdir()
            done = run_app("doctor", "--json", env={
                "CIV6_INSTALL": str(base / "install"), "CIV6_DIR": "",
                "CIV6_USER_DIR": str(base / "user"),
                "CIVVIS_HOTSEAT_RUNS": str(base / "runs")})
        self.assertEqual(done.returncode, 0, done.stderr)
        report = json.loads(done.stdout)
        self.assertEqual(report["install_dir"], str(base / "install"))
        self.assertEqual(report["mod"]["install_dir"],
                         str(base / "install" / "DLC" / "CivvisControl"))
        self.assertEqual(report["log_file"]["path"],
                         str(base / "user" / "Logs" / "Automation.log"))
        self.assertTrue(report["bundle"]["mod_scripts_present"])
        self.assertFalse(report["harness"]["running"])
        self.assertIn("signing", report)
        self.assertTrue(report["harness"]["orders_db_path_ok"])

    def test_doctor_reports_windows_dx11_dx12_signing_and_apostrophe_notes(self):
        import civ6_env  # noqa: PLC0415

        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            install_dir = base / "install"
            (install_dir / "DLC").mkdir(parents=True)
            user_dir = base / "user"
            user_dir.mkdir()
            runs_apostrophe = base / "O'Connor" / "runs"

            for exe, pid in (("CivilizationVI.exe", 101), ("CivilizationVI_DX12.exe", 202)):
                with self.subTest(exe=exe), \
                        mock.patch.object(civ6_env, "on_windows", return_value=True), \
                        mock.patch.object(civ6_env, "windows_processes",
                                          return_value=[(4, "System"), (pid, exe)]), \
                        mock.patch.object(hotseat, "RUN_ROOT", runs_apostrophe), \
                        mock.patch.object(hotseat, "read_current", return_value=None), \
                        mock.patch.object(app, "_dir_writable", return_value=False), \
                        mock.patch.dict(os.environ, {
                            "CIV6_INSTALL": str(install_dir), "CIV6_DIR": "",
                            "CIV6_USER_DIR": str(user_dir),
                        }):
                    report = app.doctor_report()
                self.assertTrue(report["game_running"])
                self.assertEqual(report["game_pids"], [pid])
                self.assertEqual(report["game_processes"], [{"pid": pid, "exe": exe}])
                self.assertEqual(report["game_exes_watched"],
                                 ["CivilizationVI.exe", "CivilizationVI_DX12.exe"])
                self.assertFalse(report["harness"]["orders_db_path_ok"])
                self.assertTrue(any("apostrophe" in n for n in report["notes"]))
                self.assertTrue(any("fall back to user Mods" in n for n in report["notes"]))

    def test_signing_status_distinguishes_signed_and_unsigned_on_macos_and_windows(self):
        dev_out = (
            "CodeDirectory v=20500 size=512 flags=0x10000(runtime) hashes=10+7\n"
            "Authority=Developer ID Application: Example Studio (TEAM123456)\n"
        )
        mac_signed = app.signing_status(
            Path("/Applications/CIVVIS.app/Contents/MacOS/civvis-hotseat"),
            frozen=True, system="darwin",
            run=lambda *_a, **_kw: mock.Mock(returncode=0, stdout="", stderr=dev_out),
        )
        self.assertEqual(mac_signed["state"], "developer-id")
        self.assertTrue(mac_signed["signed"])
        self.assertTrue(mac_signed["hardened_runtime"])
        self.assertIn("Signed macOS build", mac_signed["guidance"])

        adhoc_out = "CodeDirectory v=20400 size=400 flags=0x2(adhoc)\nSignature=adhoc\n"
        mac_adhoc = app.signing_status(
            Path("/Applications/CIVVIS.app/Contents/MacOS/civvis-hotseat"),
            frozen=True, system="darwin",
            run=lambda *_a, **_kw: mock.Mock(returncode=0, stdout="", stderr=adhoc_out),
        )
        self.assertEqual(mac_adhoc["state"], "adhoc")
        self.assertFalse(mac_adhoc["signed"])
        self.assertIn("Open Anyway", mac_adhoc["guidance"])

        win_valid = app.signing_status(
            Path(r"C:\CIVVIS\civvis-hotseat.exe"),
            frozen=True, system="win32", which=lambda _: "pwsh",
            run=lambda *_a, **_kw: mock.Mock(
                returncode=0,
                stdout=json.dumps({"status": "Valid", "subject": "CN=CIVVIS"}),
                stderr="",
            ),
        )
        self.assertEqual(win_valid["state"], "authenticode")
        self.assertTrue(win_valid["signed"])
        self.assertIn("Authenticode valid", win_valid["guidance"])

        win_unsigned = app.signing_status(
            Path(r"C:\CIVVIS\civvis-hotseat.exe"),
            frozen=True, system="win32", which=lambda _: "pwsh",
            run=lambda *_a, **_kw: mock.Mock(
                returncode=0,
                stdout=json.dumps({"status": "NotSigned", "subject": None}),
                stderr="",
            ),
        )
        self.assertEqual(win_unsigned["state"], "unsigned")
        self.assertFalse(win_unsigned["signed"])
        self.assertIn("SmartScreen", win_unsigned["guidance"])


@unittest.skipIf(os.name == "nt", "the fake decider is a POSIX script")
class UninstallTest(unittest.TestCase):
    def test_it_also_stops_starting_with_civ(self) -> None:
        """Left on, the switch would put the mod back the next time Civ VI starts."""
        import civ6_env
        import start_with_civ
        from civ6_control import solo
        with mock.patch.object(start_with_civ, "turn_off") as off, \
                mock.patch.object(solo, "remove", return_value=False), \
                mock.patch.object(modinstall, "uninstall", return_value=False), \
                mock.patch.object(modinstall, "install_dir", return_value=Path("/game/mod")), \
                mock.patch("builtins.print"):
            with mock.patch.object(civ6_env, "game_pids", return_value=[1]):
                self.assertEqual(app.uninstall([]), 1)
            off.assert_not_called()
            with mock.patch.object(civ6_env, "game_pids", return_value=[]):
                self.assertEqual(app.uninstall([]), 0)
            off.assert_called_once_with()


class SelfcheckTest(unittest.TestCase):
    """The whole self-check from a checkout, deciding with a stand-in binary."""

    def test_every_workshop_picker_strategy_is_exercised(self):
        setup = HERE / "civ6_control" / "rivals" / "CivvisSetup.sql"
        choices = set(re.findall(r"\(\s*'CivvisLineups',\s*'(\w+)',", setup.read_text(encoding="utf-8")))
        self.assertEqual(choices - {"site", "mixed", "split", "strong", "firaxis"},
                         set(app._workshop_targets()))

    def test_wait_for_this_game_and_reject_an_answer_from_the_last_one(self):
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        db.execute("CREATE TABLE ready (run TEXT)")
        db.execute("INSERT INTO ready VALUES ('seat')")
        self.assertFalse(app._workshop_loaded(db, "game", "second"))
        db.execute("CREATE TABLE solo_load (run TEXT, load_id TEXT)")
        db.execute("INSERT INTO solo_load VALUES ('game', 'first')")
        self.assertFalse(app._workshop_loaded(db, "game", "second"))
        db.execute("UPDATE solo_load SET load_id = 'second'")
        with self.assertRaisesRegex(app.Failed, "survived"):
            app._workshop_loaded(db, "game", "second")
        db.execute("DELETE FROM ready")
        self.assertTrue(app._workshop_loaded(db, "game", "second"))

    def test_orders_alone_cannot_pass_as_the_chosen_planner(self):
        with tempfile.TemporaryDirectory() as d:
            seat = Path(d)
            orders = [("unit", 5, "MOVE_TO", 2, 0), ("research", None, "TECH_MINING", None, None)]
            row = dict(kind="genome", source="strategies::planner_named", strategy="moonshot",
                       victory="science", forced=[], treatments=["no-city-limit-2"], production_on=["another"])
            with self.assertRaisesRegex(app.Failed, "no planner"):
                app._check_planner(seat, "moonshot", "science", orders)
            record = seat / "planner.log"
            for change in [dict(source="AdvancedAi::new"), dict(strategy="jack"), dict(victory="culture"),
                           dict(forced=["extra"]), dict(treatments=[]), dict(production_on=["no-city-limit-2"])]:
                with self.subTest(change=change), self.assertRaises(app.Failed):
                    record.write_text(json.dumps({**row, **change}), encoding="utf-8")
                    app._check_planner(seat, "moonshot", "science", orders)
            record.write_text(json.dumps(row), encoding="utf-8")
            result = app._check_planner(seat, "moonshot", "science", orders)
            self.assertIn("moonshot (science): 2 orders, 2 settings", result)
            self.assertNotEqual(result, app._check_planner(seat, "moonshot", "science", orders[::-1]))

    def test_every_check_passes_and_cleans_up_after_itself(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            decider = base / "civvis_orders"
            decider.write_text(FAKE_DECIDER.replace("TARGETS", repr(app._workshop_targets())))
            decider.chmod(decider.stat().st_mode | stat.S_IXUSR)
            scratch = base / "scratch"
            outside = base / "players-mods"
            done = run_app("selfcheck", "--orders-bin", str(decider), "--dir", str(scratch),
                           "--timeout", "60", env={"CIV6_USER_MODS": str(outside)})
            output = done.stdout + done.stderr
            self.assertFalse(outside.exists(), "selfcheck must ignore an inherited Mods folder")
            self.assertEqual(done.returncode, 0, output)
            self.assertIn("12 of 12 checks passed", output)
            self.assertIn("PASS  the window's Play: ready -> installing -> launching -> "
                          "stopping -> stopped; the harness ran `--manual-lobby --front-lobby --quick-game --fast-turns "
                          "--fast-animations --standard-mods`, the game was asked for once", output)
            ladder = hotseat.force_tags(hotseat.LIVE_FORCE_FILE.read_text(encoding="utf-8"))
            extra = [tag for tag in hotseat.hotseat_treatments() if tag not in ladder]
            self.assertIn(f"PASS  live genome: civvis_orders takes all {len(ladder) + len(extra)} genes of "
                          f"live-force-on.txt and hotseat-force-on.txt ({len(extra)} hotseat-only;", output)
            # Every shipped lane list, as the selfcheck reads them: a second lane's
            # file (`religious.txt`) is counted and named beside `science.txt`.
            lanes = hotseat.lane_force.lane_files(hotseat.LANE_FORCE_DIR)
            self.assertIn("science", lanes)
            lane = list(dict.fromkeys(tag for name, path in lanes.items()
                                      for tag in hotseat.lane_force.read(name, path.parent)
                                      if tag not in ladder + extra))
            self.assertIn(f"hotseat-only; {len(lane)} more from lane-force-on/ {', '.join(lanes)};", output)
            self.assertIn(f"live genes from deploy/live-force-on.txt", output)
            self.assertIn("--status saw it running; --stop ended it", output)
            self.assertIn("RequireHarness in every prelude", output)
            self.assertIn("screen-free, 6 screen modules stood in, 0 loaded for real", output)
            self.assertIn("turn 1: 2 orders", output)
            self.assertRegex(output, r"PASS  single player: .*single_playing -> stopping -> stopped; "
                                     r"\d+ mod files in CivvisSinglePlayer, 2 rivals' engines, 2 orders")
            pattern = r"^Workshop (\w+) \(\w+\): 2 orders, 2 settings, sha256 [0-9a-f]{64}, orders sha256 [0-9a-f]{64}$"
            self.assertCountEqual(re.findall(pattern, output, re.M), app._workshop_targets())
            self.assertFalse((scratch / "install" / "DLC" / modinstall.MOD_NAME).exists(),
                             "the mod is uninstalled again")
            self.assertFalse((scratch / "game.lock").exists(), "the lock is released")
            self.assertTrue((scratch / "runs" / "selfcheck" / "orders.sqlite").is_file())



#: A `civvis_orders` that refuses one gene by name, as the real one does
#: (`unknown --with treatment "x"`), and takes every other.
REFUSING_DECIDER = """#!/usr/bin/env python3
import sys
if "not-in-this-build" in sys.argv:
    sys.stderr.write('civvis-orders: unknown --with treatment "not-in-this-build"; this binary can '
                     'force: recon-replacement\\n')
    sys.exit(2)
"""


@unittest.skipIf(os.name == "nt", "the fake decider is a POSIX script")
class LiveGenomeCheckTest(unittest.TestCase):
    """`selfcheck`'s live genome step: the shipped lists, every gene taken."""

    def check(self, genes: str, arms: str, extra: str = "", science: str | None = None) -> str:
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            decider = base / "civvis_orders"
            decider.write_text(REFUSING_DECIDER)
            decider.chmod(decider.stat().st_mode | stat.S_IXUSR)
            (base / "live-force-on.txt").write_text(genes)
            (base / "live-mod-arms.txt").write_text(arms)
            (base / "hotseat-force-on.txt").write_text(extra)
            if science is not None:
                (base / "lane-force-on").mkdir()
                (base / "lane-force-on" / "science.txt").write_text(science)
            with mock.patch.object(hotseat, "LIVE_FORCE_FILE", base / "live-force-on.txt"), \
                    mock.patch.object(hotseat, "HOTSEAT_FORCE_FILE", base / "hotseat-force-on.txt"), \
                    mock.patch.object(hotseat, "MOD_ARMS_FILE", base / "live-mod-arms.txt"), \
                    mock.patch.object(hotseat, "LANE_FORCE_DIR", base / "lane-force-on"), \
                    mock.patch.dict(os.environ, {"CIVVIS_WITH": "not-in-this-build"}):
                return app._check_live_genome({"hotseat": hotseat}, base, str(decider))

    def test_every_listed_gene_taken_passes(self):
        said = self.check("recon-replacement,monument-first\n", "stalled-operation-release\npoll-20ms\n")
        self.assertIn("takes all 2 genes of live-force-on.txt and hotseat-force-on.txt (0 hotseat-only;", said)
        self.assertIn("mod arms stalled-operation-release, poll-20ms", said)
        said = self.check("recon-replacement\n", "poll-20ms\n", "# note\nmonument-first\nrecon-replacement\n")
        self.assertIn("takes all 2 genes of live-force-on.txt and hotseat-force-on.txt (1 hotseat-only;", said)

    def test_the_lane_genes_are_asked_too(self):
        said = self.check("recon-replacement\n", "poll-20ms\n", "",
                          "# science\nrecon-replacement\nresearch-tier-premium\n")
        self.assertIn("takes all 1 genes of live-force-on.txt and hotseat-force-on.txt (0 hotseat-only; "
                      "1 more from lane-force-on/ science;", said)
        with self.assertRaises(app.Failed) as failed:
            self.check("recon-replacement\n", "poll-20ms\n", "", "not-in-this-build\n")
        self.assertIn("does not take 1 of the 2 listed genes (not-in-this-build)", str(failed.exception))

    def test_a_hotseat_only_gene_the_decider_refuses_fails_it(self):
        with self.assertRaises(app.Failed) as failed:
            self.check("recon-replacement\n", "poll-20ms\n", "not-in-this-build\n")
        self.assertIn("(not-in-this-build)", str(failed.exception))

    def test_a_gene_the_decider_refuses_fails_it(self):
        with self.assertRaises(app.Failed) as failed:
            self.check("recon-replacement,not-in-this-build\n", "poll-20ms\n")
        self.assertIn("does not take 1 of the 2 listed genes (not-in-this-build)", str(failed.exception))

    def test_no_list_or_an_unknown_arm_fails_it(self):
        with self.assertRaises(app.Failed) as failed:
            self.check("", "poll-20ms\n")
        self.assertIn("no live gene list", str(failed.exception))
        with self.assertRaises(app.Failed) as failed:
            self.check("recon-replacement\n", "poll-20ms\nno-such-arm\n")
        self.assertIn("unknown ['no-such-arm']", str(failed.exception))


if __name__ == "__main__":
    unittest.main()
