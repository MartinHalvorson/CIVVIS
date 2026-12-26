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

import ast
import hashlib
import json
import os
import runpy
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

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


class ManifestTest(unittest.TestCase):
    def test_input_keeps_its_name_and_digest_without_the_build_directory(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            orders = root / "private-build-directory" / "custom-engine"
            orders.parent.mkdir()
            orders.write_bytes(b"engine input")
            work = root / "work"
            with (patch.object(pack, "pyinstaller_python", return_value=Path("python")),
                  patch.object(pack, "git_revision", return_value="a" * 40),
                  patch.object(pack, "notary_credentials", return_value=None),
                  patch.object(pack.subprocess, "run", side_effect=StopIteration),
                  self.assertRaises(StopIteration)):
                pack.build(orders, work, archive=False)
            raw = (work / "stage/bundle.json").read_text(encoding="utf-8")
            self.assertNotIn(orders.parent.name, raw)
            manifest = json.loads(raw)
            self.assertEqual(manifest["revision"], "a" * 40)
            engine = manifest["civvis_orders"]
            self.assertEqual(engine["built_from"], orders.name)
            self.assertEqual(engine["name"], pack.ORDERS_NAME)
            self.assertEqual(engine["sha256"], hashlib.sha256(orders.read_bytes()).hexdigest())

    def test_only_the_mac_download_loses_local_symbols_before_signing(self):
        for archive in (False, True):
            with self.subTest(archive=archive), tempfile.TemporaryDirectory() as scratch:
                root = Path(scratch)
                orders = root / "custom-engine"
                orders.write_bytes(THIN)
                app = tree(root)
                engine = app / "Contents/Frameworks/civvis_orders"
                with (patch.object(sys, "platform", "darwin"),
                      patch.object(pack, "ORDERS_NAME", engine.name),
                      patch.object(pack, "pyinstaller_python", return_value=Path("python")),
                      patch.object(pack, "git_revision", return_value="a" * 40),
                      patch.object(pack, "notary_credentials", return_value=None),
                      patch.object(pack, "player_path", return_value=app),
                      patch.object(pack, "program_path", return_value=app / "Contents/MacOS/civvis-hotseat"),
                      patch.object(pack.subprocess, "run") as run,
                      patch.object(pack, "sign_macos_adhoc", side_effect=StopIteration),
                      self.assertRaises(StopIteration)):
                    pack.build(orders, root / "work", archive=archive)
                self.assertIn("PyInstaller", run.call_args_list[0].args[0])
                self.assertEqual(run.call_count, 2 if archive else 1)
                if archive:
                    run.assert_called_with(["strip", "-x", str(engine)], check=True)

    def test_windows_records_the_final_executable_in_the_download(self):
        with tempfile.TemporaryDirectory() as scratch:
            player = Path(scratch) / pack.NAME
            internal = player / "_internal"
            internal.mkdir(parents=True)
            engine = internal / "civvis_orders.exe"
            engine.write_bytes(b"engine with Authenticode signature")
            manifest = {"civvis_orders": {"name": engine.name}}
            pack._record_packaged_engine(player, manifest)
            record = json.loads((internal / "bundle.json").read_bytes())["civvis_orders"]
            self.assertEqual(record["packaged_bytes"], engine.stat().st_size)
            self.assertEqual(record["packaged_sha256"], hashlib.sha256(engine.read_bytes()).hexdigest())

    def test_both_mac_signers_record_the_signed_engine_before_the_outer_seal(self):
        for identity in (None, "-"):
            with self.subTest(identity=identity), tempfile.TemporaryDirectory() as scratch:
                app = tree(Path(scratch))
                engine = app / "Contents/Frameworks/civvis_orders"
                path = app / "Contents/Resources/bundle.json"
                original = hashlib.sha256(engine.read_bytes()).hexdigest()
                manifest = {"civvis_orders": {"name": engine.name, "sha256": original}}
                path.write_text(json.dumps(manifest), encoding="utf-8")
                sealed = []

                def sign(command, **kwargs):
                    if "--sign" in command and command[-1] == str(engine):
                        engine.write_bytes(THIN + b"signed")
                    if "--sign" in command and command[-1] == str(app):
                        sealed.append(path.read_bytes())

                if identity:
                    pack.sign_macos(app, identity, Path("entitlements.plist"), run=sign, manifest=manifest)
                else:
                    pack.sign_macos_adhoc(app, run=sign, manifest=manifest)
                self.assertEqual(sealed, [path.read_bytes()])
                record = json.loads(sealed[0])["civvis_orders"]
                self.assertEqual(record["sha256"], original)
                self.assertEqual(record["packaged_bytes"], len(THIN + b"signed"))
                self.assertEqual(record["packaged_sha256"], hashlib.sha256(THIN + b"signed").hexdigest())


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
    def test_screen_arguments_and_diagnostic_marks_without_operator_reports(self):
        hooks = HERE / "hotseat_app" / "hooks"

        def skipped(name: str) -> set[str]:
            return set(runpy.run_path(str(hooks / f"hook-{name}.py"))["excludedimports"])

        screen_tools = skipped("live_screen")
        ladder_tools = skipped("civ6_ladder")
        self.assertEqual(screen_tools, {"genes", "genome_audit", "live_status", "live_ledger", "scoreboard_scheduler"})
        self.assertEqual(ladder_tools, {"live_t9_status"})
        for system in ("darwin", "win32"):
            spec = pack.spec_text(pinned=Path("/stage") / pack.ORDERS_NAME,
                                  manifest_file=Path("/stage/bundle.json"), mod=[], deploy=[], lanes=[],
                                  version="2026.12.26", system=system)
            analysis = next(call for call in ast.walk(ast.parse(spec)) if isinstance(call, ast.Call)
                            and isinstance(call.func, ast.Name) and call.func.id == "Analysis")
            options = {kw.arg: kw.value for kw in analysis.keywords}
            self.assertIn("hookspath", options)
            self.assertIn(str(hooks), ast.literal_eval(options["hookspath"]))
            if "excludes" in options:
                self.assertTrue((screen_tools | ladder_tools).isdisjoint(ast.literal_eval(options["excludes"])))

        # A hook only removes imports from its own module. Exercise the
        # functions the player uses with those imports unavailable.
        with patch.dict(sys.modules, dict.fromkeys(screen_tools)):
            screen = runpy.run_path(str(HERE / "live_screen.py"))
            self.assertEqual(screen["split"]("a,b,a"), ["a", "b"])
            self.assertEqual(screen["arms_of"]("a,b", "on,off"), {"a": "on", "b": "off"})
        with patch.dict(sys.modules, dict.fromkeys(ladder_tools)), tempfile.TemporaryDirectory() as folder:
            ladder = runpy.run_path(str(HERE / "civ6_ladder.py"))
            marker = Path(folder) / "native-diagnostic.json"
            marker.write_text('{"label":"replay"}', encoding="utf-8")
            summary = ladder["with_diagnostic"]({}, Path(folder) / "summary.json")
            self.assertEqual(summary["diagnostic"]["label"], "replay")

    def test_original_steam_item_can_use_the_bundled_bonus_scripts(self):
        for system in ("darwin", "win32"):
            spec = pack.spec_text(pinned=Path("/stage") / pack.ORDERS_NAME,
                                  manifest_file=Path("/stage/bundle.json"), mod=pack.mod_files(),
                                  deploy=pack.deploy_files(), lanes=pack.lane_files(),
                                  version="2026.12.25", system=system)
            for name in ("CivvisOpening.sql", "CivvisBonusOptions.sql", "Observe.lua", "Bonuses.lua"):
                source = pack.RIVALS_WORKSHOP.with_name(name)
                self.assertTrue(source.is_file())
                self.assertIn(repr((str(source), "civ6_control/rivals")), spec)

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

    def test_the_bundle_ships_rivals_workshop_txt_for_frozen_import(self):
        # `civ6_control/rivals/__init__.py` reads Workshop.txt at import time;
        # without it every frozen command (`doctor`, `selfcheck`, `--manual-lobby`)
        # fails with FileNotFoundError on startup.
        self.assertTrue(pack.RIVALS_WORKSHOP.is_file())
        for system in ("darwin", "win32"):
            spec = pack.spec_text(pinned=Path("/stage") / pack.ORDERS_NAME,
                                  manifest_file=Path("/stage/bundle.json"), mod=pack.mod_files(),
                                  deploy=pack.deploy_files(), lanes=pack.lane_files(),
                                  version="2026.12.24", system=system)
            self.assertIn(repr((str(pack.RIVALS_WORKSHOP), "civ6_control/rivals")), spec)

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


class SignatureVerificationAndPreflightTest(unittest.TestCase):
    DEV_ID_INFO = (
        "Executable=/x/CIVVIS.app/Contents/MacOS/civvis-hotseat\n"
        "CodeDirectory v=20500 size=512 flags=0x10000(runtime) hashes=10+7 location=embedded\n"
        "Authority=Developer ID Application: Example Studio (TEAM123456)\n"
        "Authority=Developer ID Certification Authority\n"
        "Timestamp=Dec 24, 2026 at 3:00:00 AM\n"
        "TeamIdentifier=TEAM123456\n"
    )
    ADHOC_HARDENED_INFO = (
        "CodeDirectory v=20400 size=400 flags=0x10002(adhoc,runtime) hashes=8+5 location=embedded\n"
        "Signature=adhoc\n"
        "TeamIdentifier=not set\n"
    )
    ADHOC_PLAIN_INFO = (
        "CodeDirectory v=20400 size=400 flags=0x2(adhoc) hashes=8+5 location=embedded\n"
        "Signature=adhoc\n"
        "TeamIdentifier=not set\n"
    )

    def test_parse_codesign_details_extracts_authority_runtime_and_timestamp(self):
        dev = pack.parse_codesign_details(self.DEV_ID_INFO)
        self.assertTrue(dev["signed_with_developer_id"])
        self.assertTrue(dev["hardened_runtime"])
        self.assertTrue(dev["timestamped"])
        self.assertEqual(dev["team_identifier"], "TEAM123456")
        self.assertEqual(dev["authority"], "Developer ID Application: Example Studio (TEAM123456)")

        adhoc = pack.parse_codesign_details(self.ADHOC_HARDENED_INFO)
        self.assertFalse(adhoc["signed_with_developer_id"])
        self.assertTrue(adhoc["hardened_runtime"])
        self.assertFalse(adhoc["timestamped"])
        self.assertIsNone(adhoc["team_identifier"])

        plain = pack.parse_codesign_details(self.ADHOC_PLAIN_INFO)
        self.assertFalse(plain["hardened_runtime"])

    def test_verify_macos_signature_validates_every_macho_hardened_and_notarized(self):
        with tempfile.TemporaryDirectory() as scratch:
            app = tree(Path(scratch))
            seen: list[list[str]] = []

            def fake_run(cmd, **_kwargs):
                parts = [str(p) for p in cmd]
                seen.append(parts)
                if parts[:2] == ["codesign", "-dvv"]:
                    return type("Done", (), {"returncode": 0, "stdout": "", "stderr": self.DEV_ID_INFO})()
                return type("Done", (), {"returncode": 0, "stdout": "accepted", "stderr": ""})()

            report = pack.verify_macos_signature(
                app, require_developer_id=True, require_hardened=True,
                check_notarization=True, run=fake_run,
            )
            self.assertTrue(report["ok"], report["errors"])
            self.assertEqual(report["macho_count"], 4)
            self.assertEqual(report["macho_signed"], 4)
            self.assertEqual(report["macho_hardened"], 4)
            self.assertTrue(report["signed_with_developer_id"])
            self.assertTrue(report["hardened_runtime"])
            self.assertTrue(report["stapled"])
            self.assertTrue(report["gatekeeper_accepted"])
            self.assertTrue(any(c[:3] == ["xcrun", "stapler", "validate"] for c in seen))
            self.assertTrue(any(c[:2] == ["spctl", "--assess"] for c in seen))

    def test_verify_macos_signature_catches_non_hardened_or_unsigned_macho(self):
        with tempfile.TemporaryDirectory() as scratch:
            app = tree(Path(scratch))

            def fake_run(cmd, **_kwargs):
                parts = [str(p) for p in cmd]
                target = parts[-1]
                if parts[:2] == ["codesign", "-dvv"]:
                    info = self.ADHOC_PLAIN_INFO if target.endswith("civvis_orders") else self.ADHOC_HARDENED_INFO
                    return type("Done", (), {"returncode": 0, "stdout": "", "stderr": info})()
                if parts[:3] == ["codesign", "--verify", "--strict"] and target.endswith("_ssl.cpython-312-darwin.so"):
                    return type("Done", (), {"returncode": 1, "stdout": "", "stderr": "not signed"})()
                return type("Done", (), {"returncode": 0, "stdout": "", "stderr": ""})()

            report = pack.verify_macos_signature(
                app, require_developer_id=False, require_hardened=True, run=fake_run,
            )
            self.assertFalse(report["ok"])
            self.assertEqual(report["macho_count"], 4)
            self.assertEqual(report["macho_signed"], 3)
            self.assertEqual(report["unsigned_macho"],
                             ["Contents/Frameworks/lib-dynload/_ssl.cpython-312-darwin.so"])
            self.assertEqual(report["non_hardened_macho"], ["Contents/Frameworks/civvis_orders"])
            self.assertFalse(report["hardened_runtime"])

    def test_verify_windows_signatures_checks_all_three_executables(self):
        with tempfile.TemporaryDirectory() as scratch:
            player = Path(scratch) / "civvis-hotseat"
            for prog in pack.windows_programs(player):
                prog.parent.mkdir(parents=True, exist_ok=True)
                prog.write_bytes(b"MZ")

            def all_valid(cmd, **_kwargs):
                payload = json.dumps({"status": "Valid", "subject": "CN=CIVVIS", "message": "ok"})
                return type("Done", (), {"returncode": 0, "stdout": payload, "stderr": ""})()

            ok_report = pack.verify_windows_signatures(player, run=all_valid, which=lambda _: "pwsh")
            self.assertTrue(ok_report["ok"], ok_report["errors"])
            self.assertEqual(len(ok_report["programs"]), 3)
            self.assertTrue(all(p["status"] == "Valid" for p in ok_report["programs"]))

            def one_unsigned(cmd, **_kwargs):
                script = cmd[-1]
                status = "NotSigned" if "civvis_orders.exe" in script else "Valid"
                payload = json.dumps({"status": status, "subject": None, "message": status})
                return type("Done", (), {"returncode": 0, "stdout": payload, "stderr": ""})()

            bad_report = pack.verify_windows_signatures(player, run=one_unsigned, which=lambda _: "pwsh")
            self.assertFalse(bad_report["ok"])
            self.assertEqual(len(bad_report["errors"]), 1)
            self.assertIn("civvis_orders.exe", bad_report["errors"][0])

    def test_signing_preflight_reports_macos_and_windows_readiness(self):
        no_id = Calls(stdout="     0 valid identities found\n")
        mac_missing = pack.signing_preflight(
            environ={}, system="darwin", which=lambda _: "/usr/bin/tool", run=no_id,
        )
        self.assertTrue(mac_missing["ready_for_adhoc_hardened"])
        self.assertFalse(mac_missing["ready_for_developer_id"])
        self.assertFalse(mac_missing["ready_for_notarization"])
        self.assertTrue(any("APPLE_DEVELOPER_ID_P12" in m for m in mac_missing["missing"]))
        self.assertTrue(any("APPLE_NOTARY_KEY_P8" in m for m in mac_missing["missing"]))

        with_id = Calls(stdout='  1) AAAA "Developer ID Application: Example (TEAM123456)"\n')
        mac_ready = pack.signing_preflight(
            environ={"CIVVIS_NOTARY_KEY": "/k.p8", "CIVVIS_NOTARY_KEY_ID": "K1",
                     "CIVVIS_NOTARY_ISSUER": "U1"},
            system="darwin", which=lambda _: "/usr/bin/tool", run=with_id,
        )
        self.assertTrue(mac_ready["ready_for_developer_id"])
        self.assertTrue(mac_ready["ready_for_notarization"])
        self.assertEqual(mac_ready["missing"], [])

        win_missing = pack.signing_preflight(environ={}, system="win32", which=lambda _: "pwsh")
        self.assertFalse(win_missing["ready_for_windows_signing"])
        self.assertTrue(any("WINDOWS_SIGN_COMMAND" in m for m in win_missing["missing"]))

        win_ready = pack.signing_preflight(
            environ={"CIVVIS_SIGN_COMMAND": "signtool sign /fd SHA256 {file}"},
            system="win32", which=lambda _: "pwsh",
        )
        self.assertTrue(win_ready["ready_for_windows_signing"])
        self.assertEqual(win_ready["missing"], [])

    def test_workflow_asks_defender_about_every_windows_build(self):
        flow = (pack.REPO / ".github" / "workflows" / "hotseat-bundle.yml").read_text(encoding="utf-8")
        step = flow.split("- name: Microsoft Defender finds nothing in the download (Windows)\n")[1].split("\n      - name:")[0]
        self.assertRegex(step, r"\A\s+if: runner\.os == 'Windows'\n", "both Windows builds, whatever starts the run")
        self.assertLess(step.index("-SignatureUpdate"), step.index("Scan $control"))
        self.assertLess(step.index("Scan $control"), step.index("Scan $what"), "the test file is what proves the scanner sees")
        self.assertIn("civvis-hotseat-*.zip", step)
        self.assertRegex(step, r"if \(\$bad\) \{[^}]*exit 1")
        # Whole, it would be taken for malware on a contributor's own computer.
        self.assertNotIn("EICAR-STANDARD-ANTIVIRUS-" + "TEST-FILE", flow)

    def test_workflow_verifies_windows_authenticode_and_sha256sums_arm64(self):
        flow = (pack.REPO / ".github" / "workflows" / "hotseat-bundle.yml").read_text(encoding="utf-8")
        self.assertIn("Get-AuthenticodeSignature", flow)
        for exe in ("civvis-hotseat\\CIVVIS.exe", "civvis-hotseat\\civvis-hotseat.exe",
                    "civvis-hotseat\\_internal\\civvis_orders.exe"):
            self.assertIn(exe, flow)
        self.assertIn("--verify-signature CIVVIS.app", flow)
        self.assertIn("sha256sum -c SHA256SUMS.txt", flow)
        self.assertIn("civvis-hotseat-windows-arm64", flow)


if __name__ == "__main__":
    unittest.main()
