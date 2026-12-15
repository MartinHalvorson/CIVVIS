#!/usr/bin/env python3
"""The download's signing, as `tools/package_hotseat.py` does it.

Operator, 2026-12-01, on seeing macOS's "Apple could not verify CIVVIS is free
of malware": "we should make sure civvis clears the 'free of malware' check on
macs and windows too". Neither check can be passed without the publisher's own
certificate, so what is tested here is that the build does the right thing the
day it is given one, and exactly what it did before when it is not. The parts
that need the certificate (Apple's notary service, a Windows signing service)
are run by nothing here; `codesign` and `xcrun` are stood in for.
"""

from __future__ import annotations

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import package_hotseat as pack  # noqa: E402

THIN = bytes.fromhex("cffaedfe") + b"\0" * 28       # arm64, as the file is on disk
FAT = bytes.fromhex("cafebabe") + b"\0" * 28        # a universal file


def tree(root: Path) -> Path:
    """A bundle the shape PyInstaller makes, small."""
    app = root / "CIVVIS.app"
    files = {
        "Contents/MacOS/civvis-hotseat": THIN,
        "Contents/Frameworks/civvis_orders": THIN,
        "Contents/Frameworks/libtcl8.6.dylib": FAT,
        "Contents/Frameworks/lib-dynload/_ssl.cpython-312-darwin.so": THIN,
        "Contents/Resources/README.md": b"# guide\n",
        "Contents/Resources/data/strategy_elo.json": b"{}\n",
        "Contents/Info.plist": b"<plist/>\n",
    }
    for name, content in files.items():
        path = app / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)
    # PyInstaller links a library's name in Frameworks to the file elsewhere.
    (app / "Contents/Frameworks/libtcl.dylib").symlink_to("libtcl8.6.dylib")
    return app


class Calls:
    """`subprocess.run`, recorded."""

    def __init__(self, stdout: str = "", returncode: int = 0) -> None:
        self.made: list[list[str]] = []
        self.stdout, self.returncode = stdout, returncode

    def __call__(self, command, **_kwargs):
        self.made.append([str(part) for part in command])
        return type("Done", (), {"stdout": self.stdout, "stderr": "",
                                 "returncode": self.returncode})()


class MachOTest(unittest.TestCase):
    def test_code_is_told_from_everything_else_by_its_first_bytes(self):
        with tempfile.TemporaryDirectory() as scratch:
            app = tree(Path(scratch))
            self.assertTrue(pack.is_macho(app / "Contents/MacOS/civvis-hotseat"))
            self.assertTrue(pack.is_macho(app / "Contents/Frameworks/libtcl8.6.dylib"))
            self.assertFalse(pack.is_macho(app / "Contents/Resources/README.md"))
            self.assertFalse(pack.is_macho(app / "Contents/Info.plist"))
            self.assertFalse(pack.is_macho(app / "Contents/missing"))

    def test_every_code_file_is_found_once_deepest_first_and_links_are_not(self):
        with tempfile.TemporaryDirectory() as scratch:
            app = tree(Path(scratch))
            found = [str(path.relative_to(app)) for path in pack.macho_files(app)]
            self.assertEqual(found, [
                "Contents/Frameworks/lib-dynload/_ssl.cpython-312-darwin.so",
                "Contents/Frameworks/civvis_orders",
                "Contents/Frameworks/libtcl8.6.dylib",
                "Contents/MacOS/civvis-hotseat",
            ])


class CodesignTest(unittest.TestCase):
    def test_a_developer_id_signs_with_the_runtime_and_apples_timestamp(self):
        command = pack.codesign_command("Developer ID Application: A Person (TEAM123456)",
                                        Path("/x/lib.dylib"))
        self.assertEqual(command, ["codesign", "--force", "--options", "runtime", "--timestamp",
                                   "--sign", "Developer ID Application: A Person (TEAM123456)",
                                   "/x/lib.dylib"])

    def test_ad_hoc_has_no_certificate_to_timestamp(self):
        command = pack.codesign_command("-", Path("/x/CIVVIS.app"), Path("/x/e.plist"), deep=True)
        self.assertEqual(command, ["codesign", "--force", "--options", "runtime",
                                   "--timestamp=none", "--deep", "--entitlements", "/x/e.plist",
                                   "--sign", "-", "/x/CIVVIS.app"])

    def test_the_files_are_signed_before_the_bundle_and_the_whole_is_checked(self):
        with tempfile.TemporaryDirectory() as scratch:
            app = tree(Path(scratch))
            calls = Calls()
            signed = pack.sign_macos(app, "Developer ID Application: A (T)", Path("/e.plist"),
                                     run=calls)
            self.assertEqual(signed, 4)
            targets = [command[-1] for command in calls.made]
            self.assertEqual(targets[:4], [str(path) for path in pack.macho_files(app)])
            self.assertEqual(targets[4:], [str(app), str(app)])
            # Only the outer bundle carries entitlements; inside-out signing never uses
            # deprecated `--deep` when signing (only `--verify --deep --strict` uses it).
            for command in calls.made[:4]:
                self.assertNotIn("--deep", command)
                self.assertNotIn("--entitlements", command)
                self.assertIn("runtime", command)
            self.assertNotIn("--deep", calls.made[4])
            self.assertIn("/e.plist", calls.made[4])
            self.assertEqual(calls.made[5][:4], ["codesign", "--verify", "--deep", "--strict"])

    def test_nested_frameworks_and_adhoc_sign_inside_out_without_deep(self):
        with tempfile.TemporaryDirectory() as scratch:
            app = tree(Path(scratch))
            fw = app / "Contents/Frameworks/Python.framework"
            (fw / "Versions/3.12").mkdir(parents=True)
            (fw / "Versions/3.12/Python").write_bytes(THIN)
            calls = Calls()
            signed = pack.sign_macos(app, "Developer ID Application: A (T)", Path("/e.plist"),
                                     run=calls)
            self.assertEqual(signed, 5)
            targets = [command[-1] for command in calls.made]
            self.assertEqual(targets[-3:], [str(fw), str(app), str(app)])
            for command in calls.made[:-1]:
                self.assertNotIn("--deep", command)
            adhoc_calls = Calls()
            self.assertEqual(pack.sign_macos_adhoc(app, run=adhoc_calls), 5)
            for command in adhoc_calls.made[:-1]:
                self.assertNotIn("--deep", command)
            self.assertEqual(adhoc_calls.made[-1][:4], ["codesign", "--verify", "--deep", "--strict"])

    def test_macos_plist_includes_bundle_version_and_minimum_os(self):
        spec = pack.spec_text(pinned=Path("/stage") / pack.ORDERS_NAME,
                              manifest_file=Path("/stage/bundle.json"), mod=pack.mod_files(),
                              deploy=pack.deploy_files(), lanes=pack.lane_files(),
                              version="2026.12.15", system="darwin")
        self.assertIn("'CFBundleVersion': '2026.12.15'", spec)
        self.assertIn("'LSMinimumSystemVersion': '12.0'", spec)

    def test_a_developer_id_build_asks_the_runtime_for_nothing(self):
        self.assertEqual(pack.ENTITLEMENTS, ())
        empty = pack.entitlements_plist(pack.ENTITLEMENTS)
        self.assertIn("<dict>\n</dict>", empty)
        one = pack.entitlements_plist(["com.apple.security.cs.disable-library-validation"])
        self.assertIn("<key>com.apple.security.cs.disable-library-validation</key><true/>", one)
        self.assertTrue(one.startswith('<?xml version="1.0" encoding="UTF-8"?>'))


class NotaryTest(unittest.TestCase):
    def test_no_credentials_is_not_a_mistake_and_half_a_key_is(self):
        self.assertIsNone(pack.notary_credentials({}))
        self.assertIsNone(pack.notary_credentials({"CIVVIS_NOTARY_KEY": " "}))
        self.assertEqual(
            pack.notary_credentials({"CIVVIS_NOTARY_KEY": "/k.p8", "CIVVIS_NOTARY_KEY_ID": "ABC",
                                     "CIVVIS_NOTARY_ISSUER": "uuid"}),
            ["--key", "/k.p8", "--key-id", "ABC", "--issuer", "uuid"])
        self.assertEqual(pack.notary_credentials({"CIVVIS_NOTARY_PROFILE": "civvis"}),
                         ["--keychain-profile", "civvis"])
        with self.assertRaises(SystemExit) as refused:
            pack.notary_credentials({"CIVVIS_NOTARY_KEY": "/k.p8"})
        self.assertIn("CIVVIS_NOTARY_KEY_ID, CIVVIS_NOTARY_ISSUER", str(refused.exception))

    def test_the_services_answer_is_read_not_the_tools_exit_code(self):
        self.assertEqual(pack.notary_verdict('{"status": "Accepted", "id": "abc-1"}'),
                         ("Accepted", "abc-1"))
        self.assertEqual(pack.notary_verdict('{"status": "Invalid", "id": "abc-2"}'),
                         ("Invalid", "abc-2"))
        self.assertEqual(pack.notary_verdict("Error: no network"), ("unreadable", ""))
        self.assertEqual(pack.notary_verdict("[]"), ("unreadable", ""))

    def test_an_accepted_archive_is_stapled(self):
        calls = Calls(stdout=json.dumps({"status": "Accepted", "id": "abc-1"}))
        got = pack.notarize(Path("/w/a.zip"), Path("/w/CIVVIS.app"), ["--keychain-profile", "p"],
                            run=calls)
        self.assertEqual(got, "abc-1")
        self.assertEqual(calls.made[0], ["xcrun", "notarytool", "submit", "/w/a.zip",
                                         "--keychain-profile", "p", "--wait",
                                         "--output-format", "json"])
        self.assertEqual(calls.made[1], ["xcrun", "stapler", "staple", "/w/CIVVIS.app"])

    def test_a_refused_archive_stops_the_build_and_names_the_log(self):
        calls = Calls(stdout=json.dumps({"status": "Invalid", "id": "abc-2"}))
        with self.assertRaises(SystemExit) as refused:
            pack.notarize(Path("/w/a.zip"), Path("/w/CIVVIS.app"), ["--keychain-profile", "p"],
                          run=calls)
        self.assertIn("Invalid", str(refused.exception))
        self.assertIn("xcrun notarytool log abc-2", str(refused.exception))
        self.assertEqual(len(calls.made), 1, "nothing is stapled to a refused application")


class WindowsTest(unittest.TestCase):
    def test_the_publishers_command_is_given_each_program(self):
        player = Path("dist") / "civvis-hotseat"
        names = [str(path.relative_to(player)) for path in pack.windows_programs(player)]
        self.assertEqual(names, ["CIVVIS.exe", "civvis-hotseat.exe",
                                 os.path.join("_internal", "civvis_orders.exe")])

    def test_the_file_is_quoted_and_a_command_that_names_none_is_refused(self):
        command = pack.sign_command_for("signtool sign /fd SHA256 {file}", Path("a b") / "C.exe")
        self.assertTrue(command.startswith("signtool sign /fd SHA256 "))
        self.assertNotEqual(command, "signtool sign /fd SHA256 a b/C.exe", "the space is quoted")
        self.assertIn("C.exe", command)
        with self.assertRaises(SystemExit):
            pack.sign_command_for("signtool sign", Path("C.exe"))
        win_amp = pack.sign_command_for("signtool sign {file}", Path("A&B/C.exe"), windows=True)
        self.assertEqual(win_amp, 'signtool sign "A&B/C.exe"')
        with self.assertRaises(SystemExit):
            pack.sign_command_for("signtool sign {file}", Path('bad"path/C.exe'), windows=True)


class InputsTest(unittest.TestCase):
    def test_the_bundle_ships_the_published_elo_where_the_frozen_program_finds_it(self):
        # `--agents strongest` reads data/strategy_elo.json; a bundle without it
        # quietly played the all-rounder (found 2026-12-02 with the agent picker).
        self.assertTrue(pack.ELO.is_file())
        self.assertIn("ratings", json.loads(pack.ELO.read_text(encoding="utf-8")))
        spec = pack.spec_text(pinned=Path("/stage") / pack.ORDERS_NAME,
                              manifest_file=Path("/stage/bundle.json"), mod=pack.mod_files(),
                              deploy=pack.deploy_files(), lanes=pack.lane_files(),
                              version="2026.12.03", system="darwin")
        self.assertIn(repr((str(pack.ELO), "data")), spec)
        profiles = [path for path, _ in pack.named_profiles(pack.ELO.parent)]
        self.assertIn(pack.ELO.with_name("strategy_elo_pangaea2_no_religion.json"), profiles)
        self.assertIn(pack.ELO.with_name("strategy_elo_continents6_science.json"), profiles)
        for path in profiles:
            self.assertIn(repr((str(path), "data")), spec)
        self.assertNotIn("strategy_elo_pangaea2_history.json", spec)

    def test_the_bundle_ships_the_leader_roster_where_the_window_finds_it(self):
        import civvis_play_app as app  # noqa: PLC0415

        self.assertEqual(app.LEADERS_DATA, pack.LEADERS)
        self.assertTrue(pack.LEADERS.is_file())
        self.assertGreater(len(json.loads(pack.LEADERS.read_text(encoding="utf-8"))["leaders"]), 50)
        for system in ("darwin", "win32"):
            spec = pack.spec_text(pinned=Path("/stage") / pack.ORDERS_NAME,
                                  manifest_file=Path("/stage/bundle.json"), mod=pack.mod_files(),
                                  deploy=pack.deploy_files(), lanes=pack.lane_files(),
                                  version="2026.12.03", system=system)
            self.assertIn(repr((str(pack.LEADERS), "data")), spec)

    def test_the_bundle_ships_the_workshop_loader_beside_the_module_that_reads_it(self):
        # `civ6_control/workshop.py` reads it beside itself (`LOADER`), and the
        # frozen harness imports that module as `civ6_control.workshop`: without
        # the file a bundle played but could not build or side-load a Workshop
        # copy of the mod (asked for 2026-12-02 by the session that wrote it).
        sys.path.insert(0, str(HERE / "civ6_control"))
        from civ6_control import workshop  # noqa: PLC0415
        self.assertEqual(workshop.LOADER, pack.WORKSHOP_LOADER)
        self.assertTrue(pack.WORKSHOP_LOADER.is_file())
        for system in ("darwin", "win32"):
            spec = pack.spec_text(pinned=Path("/stage") / pack.ORDERS_NAME,
                                  manifest_file=Path("/stage/bundle.json"), mod=pack.mod_files(),
                                  deploy=pack.deploy_files(), lanes=pack.lane_files(),
                                  version="2026.12.03", system=system)
            self.assertIn(repr((str(pack.WORKSHOP_LOADER), "civ6_control")), spec)

    def test_the_bundle_collects_player_mods_and_steam_workshop_helpers(self):
        for system in ("darwin", "win32"):
            spec = pack.spec_text(pinned=Path("/stage") / pack.ORDERS_NAME,
                                  manifest_file=Path("/stage/bundle.json"), mod=pack.mod_files(),
                                  deploy=pack.deploy_files(), lanes=pack.lane_files(),
                                  version="2026.12.14", system=system)
            hidden = spec.split("hiddenimports=")[1].split("\n")[0]
            self.assertIn("'civ6_control.player_mods'", hidden)
            self.assertIn("'civ6_control.steam_workshop'", hidden)

    def test_signing_is_off_unless_asked_for(self):
        saved = {name: os.environ.pop(name, None)
                 for name in ("CIVVIS_SIGN_IDENTITY", "CIVVIS_SIGN_COMMAND")}
        seen = {}

        def build(orders, work, archive, **options):
            seen.update(options)

        real, pack.build = pack.build, build
        try:
            with tempfile.NamedTemporaryFile() as orders:
                # argparse read the environment when the module's main built its
                # parser, so it is asked again with the variables gone.
                pack.main(["--orders-bin", orders.name])
        finally:
            pack.build = real
            for name, value in saved.items():
                if value is not None:
                    os.environ[name] = value
        self.assertEqual(seen, {"identity": None, "entitlements": (), "sign_command": None})


if __name__ == "__main__":
    unittest.main()
