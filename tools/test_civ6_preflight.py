#!/usr/bin/env python3
"""Regression tests for live CIV VI preflight checks."""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_preflight  # noqa: E402


class DeciderArmTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.home = Path(self.tmp.name)
        self.run = self.home / "civvis-civ6-runs/control/prior"
        self.run.mkdir(parents=True)
        (self.run / "events.jsonl").write_text('{}\n')
        self.binary = self.home / "supplied-decider"
        self.binary.touch()
        home = mock.patch.object(civ6_preflight.Path, "home", return_value=self.home)
        home.start()
        self.addCleanup(home.stop)

    def check(self, *, code=0, stdout='{"orders": []}\n', stderr="", **arm):
        report = civ6_preflight.Report()
        with mock.patch.object(civ6_preflight.subprocess, "run",
                               return_value=mock.Mock(returncode=code, stdout=stdout,
                                                      stderr=stderr)) as run:
            civ6_preflight.check_decider(report, str(self.binary), **arm)
        return report, run

    def test_requested_treatments_and_lane_reach_the_supplied_binary(self):
        report, run = self.check(with_=["first", "second"], without=["off"],
                                 victory="domination", strategy="experimental")
        self.assertEqual([], report.failures)
        self.assertEqual(
            [str(self.binary), "--mirror", str(self.run), "--serve", "--fresh-board",
             "--victory", "domination", "--strategy", "experimental",
             "--with", "first", "--with", "second", "--without", "off"],
            run.call_args.args[0])
        self.assertEqual("1\n", run.call_args.kwargs["input"])

    def test_unsupported_arm_fails_with_the_decider_diagnostic(self):
        report, _ = self.check(code=2, stdout="", with_=["new-policy"],
                               stderr='civvis-orders: unknown --with treatment "new-policy"\n')
        self.assertEqual(1, len(report.failures))
        self.assertIn('unknown --with treatment "new-policy"', report.failures[0])

    def test_nonzero_exit_fails_even_after_printing_orders(self):
        report, _ = self.check(code=2, stderr=" \n")
        self.assertEqual(1, len(report.failures))
        self.assertIn("exited 2", report.failures[0])

    def test_empty_orders_are_a_valid_protocol_response(self):
        report, run = self.check()
        self.assertEqual([], report.failures)
        self.assertEqual([str(self.binary), "--mirror", str(self.run), "--serve", "--fresh-board"],
                         run.call_args.args[0])

    def test_first_game_still_checks_an_unsupported_arm(self):
        (self.run / "events.jsonl").unlink()
        report, run = self.check(code=2, stdout="", with_=["new-policy"],
                                 stderr='unknown --with treatment "new-policy"')
        run.assert_called_once()
        self.assertEqual(1, len(report.failures))
        self.assertIn("new-policy", report.failures[0])
        self.assertEqual(1, len(report.warnings))

    def test_startup_metadata_is_still_rejected(self):
        report, _ = self.check(stdout='{"controller": "advanced"}\n{"orders": []}\n')
        self.assertEqual(1, len(report.failures))
        self.assertIn("NOT an orders response", report.failures[0])


def _helpers(text: str):
    return mock.patch.object(
        civ6_preflight.subprocess,
        "run",
        return_value=mock.Mock(stdout=text),
    )


class InstalledSourceMatchesTest(unittest.TestCase):
    def test_exact_worktree_source_matches(self) -> None:
        self.assertTrue(civ6_preflight.installed_source_matches(b"print('ok')\n", b"print('ok')\n"))

    def test_configured_install_prelude_matches_its_source_suffix(self) -> None:
        source = b"print('ok')\n"
        installed = b"CivvisControlConfig = { RunTag = 'live' }\n\n" + source

        self.assertTrue(civ6_preflight.installed_source_matches(installed, source))

    def test_an_installed_copy_without_comment_lines_matches(self) -> None:
        source = b"-- why\nlocal a = 1\n\n-- more\nreturn a\n"
        self.assertTrue(civ6_preflight.installed_source_matches(
            b"-- prelude\nCivvisControlConfig = {}\n\nlocal a = 1\nreturn a\n", source))

    def test_only_the_agent_uses_compact_code_and_keeps_string_contents(self) -> None:
        source = b'-- note\r\nlocal x, y = 2, "a = b";\r\n'
        live = b'-- run settings\nlocal x,y=2,"a = b";\n'
        self.assertTrue(civ6_preflight.installed_source_matches(live, source, agent=True))
        self.assertFalse(civ6_preflight.installed_source_matches(live, source))
        self.assertFalse(civ6_preflight.installed_source_matches(live.replace(b"a = b", b"a=b"), source, agent=True))

    def test_different_installed_source_does_not_match(self) -> None:
        self.assertFalse(civ6_preflight.installed_source_matches(b"print('old')\n", b"print('new')\n"))


class SteamSignInTest(unittest.TestCase):
    def test_signed_out_client_reads_zero(self) -> None:
        """The state that blocked every run on 2026-08-01.

        `steamid=0` is what a running-but-unauthenticated client carries, and it
        must be distinguishable from "no Steam at all" — one is fixable by the
        launcher, the other needs a human.
        """
        with _helpers("69141 /Steam Helper -steampid=69126 -steamid=0 -uimode=7\n"):
            self.assertEqual(civ6_preflight.steam_account_id(), 0)

    def test_signed_in_client_reads_its_account(self) -> None:
        with _helpers("69141 /Steam Helper -steamid=76561198766826522 -uimode=7\n"):
            self.assertEqual(
                civ6_preflight.steam_account_id(), 76561198766826522
            )

    def test_a_lagging_helper_does_not_mask_a_signed_in_client(self) -> None:
        """⚠ Steam runs several helpers and a freshly spawned one can still read 0
        while the client is authenticated. Taking any single line would report a
        signed-in host as signed out and refuse every batch — a false FAIL here is
        worse than the bug, because it stops work that would have succeeded."""
        with _helpers(
            "69141 /Steam Helper -steamid=76561198766826522\n"
            "69146 /Steam Helper --type=gpu-process -steamid=0\n"
        ):
            self.assertEqual(
                civ6_preflight.steam_account_id(), 76561198766826522
            )

    def test_no_steam_at_all_is_unknown_not_signed_out(self) -> None:
        """None, not 0. "Steam is absent" must not be reported as "signed out",
        which would send the operator to a login screen that is not the problem."""
        with _helpers(""):
            self.assertIsNone(civ6_preflight.steam_account_id())


class BundleSignatureTest(unittest.TestCase):
    """Issue #1342: the harness unsigns `Civ6.app` and preflight never looked.

    Every one of these is a WARN. A broken seal does not refuse a launch — a
    host with a healthy trust record plays with the mod installed, and a host
    with a poisoned one is refused with the signature valid — so failing here
    would block runs that would have worked.
    """

    def _seal(self, **fields):
        seal = {"bundle": "/Games/Civ6.app", "state": "broken",
                "ours": [], "foreign": [], "detail": ""}
        seal.update(fields)
        return mock.patch(
            "civ6_control.install.signature_report", return_value=seal
        )

    def test_a_valid_signature_passes_without_a_warning(self) -> None:
        report = civ6_preflight.Report()
        with self._seal(state="valid", detail="valid on disk"):
            civ6_preflight.check_bundle(report)

        self.assertEqual((report.failures, report.warnings), ([], []))

    def test_our_own_install_warns_and_names_the_reversal(self) -> None:
        report = civ6_preflight.Report()
        with self._seal(detail="a sealed resource is missing or invalid",
                        ours=["/Games/Civ6.app/Contents/Assets/DLC/CivvisControl/a.lua"]):
            civ6_preflight.check_bundle(report)

        self.assertEqual(report.failures, [])
        self.assertIn("--uninstall", report.warnings[0])

    def test_a_foreign_file_is_called_out_as_not_ours_to_fix(self) -> None:
        """The one state teardown cannot resolve, so it must not read like the
        routine one."""
        report = civ6_preflight.Report()
        with self._seal(detail="a sealed resource is missing or invalid",
                        ours=["/Games/Civ6.app/.../CivvisControl/a.lua"],
                        foreign=["/Games/Civ6.app/Contents/Resources/other"]):
            civ6_preflight.check_bundle(report)

        self.assertEqual(report.failures, [])
        self.assertIn("NOT", report.warnings[0])
        self.assertIn("/Contents/Resources/other", report.warnings[0])

    def test_no_game_installed_warns_instead_of_exiting_preflight(self) -> None:
        """⚠ `civ6_env.install_dir` raises SystemExit. Preflight is routinely run
        on machines that only ever edit the mod, and letting that escape would
        abort every other check after it."""
        report = civ6_preflight.Report()
        with mock.patch("civ6_control.install.signature_report",
                        side_effect=SystemExit("install not found")):
            civ6_preflight.check_bundle(report)

        self.assertEqual(report.failures, [])
        self.assertEqual(len(report.warnings), 1)



class SealCacheTest(unittest.TestCase):
    """Each live game is a one-attempt batch, so preflight runs at every game
    boundary, and `codesign -v` on Civ6.app was most of it (2.3-3.7 s). A
    VALID verdict is reused while the bundle's own files are unchanged."""

    def setUp(self) -> None:
        import tempfile
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.bundle = root / "Civ6.app"
        for part in ("Contents/_CodeSignature", "Contents/MacOS",
                     "Contents/Assets/DLC/Expansion2"):
            (self.bundle / part).mkdir(parents=True)
        (self.bundle / "Contents/Info.plist").write_text("plist")
        (self.bundle / "Contents/_CodeSignature/CodeResources").write_text("seal")
        (self.bundle / "Contents/MacOS/Civ6_Exe_Child").write_text("binary")
        self.cache = root / "cache" / "preflight-seal.json"
        self.calls = 0

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def _run(self, state="valid", cache=True):
        def report_seal():
            self.calls += 1
            return {"bundle": str(self.bundle), "state": state, "ours": [],
                    "foreign": [], "detail": "valid on disk" if state == "valid" else "broken"}
        report = civ6_preflight.Report()
        with mock.patch("civ6_control.install.bundle_dir", return_value=self.bundle), \
             mock.patch("civ6_control.install.signature_report", side_effect=report_seal), \
             mock.patch("builtins.print") as printed:
            civ6_preflight.check_bundle(report, self.cache if cache else None)
        lines = " ".join(str(c.args[0]) for c in printed.call_args_list if c.args)
        return report, lines

    def test_a_valid_verdict_is_reused_while_the_bundle_is_unchanged(self) -> None:
        self._run()
        report, lines = self._run()
        self.assertEqual(self.calls, 1)
        self.assertIn("preflight: cached pass from", lines)
        self.assertEqual(report.seal["state"], "valid")
        self.assertEqual((report.failures, report.warnings), ([], []))

    def test_any_change_to_the_bundle_asks_codesign_again(self) -> None:
        self._run()
        (self.bundle / "Contents/MacOS/Civ6_Exe_Child").write_text("a patched binary")
        self._run()
        self.assertEqual(self.calls, 2)
        (self.bundle / "Contents/Assets/DLC/CivvisControl").mkdir()  # the mod left installed
        self._run()
        self.assertEqual(self.calls, 3)

    def test_an_expired_verdict_asks_again(self) -> None:
        self._run()
        kept = __import__("json").loads(self.cache.read_text())
        kept["at"] -= civ6_preflight.SEAL_CACHE_TTL_S + 1
        self.cache.write_text(__import__("json").dumps(kept))
        self._run()
        self.assertEqual(self.calls, 2)

    def test_a_broken_verdict_is_never_kept(self) -> None:
        self._run()
        self.cache.unlink()
        self._run(state="broken")
        self._run(state="broken")
        self.assertEqual(self.calls, 3)
        self.assertFalse(self.cache.exists())

    def test_without_the_flag_every_preflight_runs_codesign(self) -> None:
        self._run(cache=False)
        self._run(cache=False)
        self.assertEqual(self.calls, 2)
        self.assertFalse(self.cache.exists())

    def test_the_climb_asks_for_the_cache(self) -> None:
        source = (Path(civ6_preflight.__file__).resolve().parent
                  / "civ6_civvis_climb.py").read_text(encoding="utf-8")
        self.assertRegex(source, r'"--skip-engine",\s+"--cache-seal", "--skip-decider"')

    def test_skip_decider_omits_generic_decider_probe_without_warning(self) -> None:
        import io
        from contextlib import redirect_stdout
        with mock.patch.object(civ6_preflight, "check_lua"), \
             mock.patch.object(civ6_preflight, "check_modinfo"), \
             mock.patch.object(civ6_preflight, "check_python"), \
             mock.patch.object(civ6_preflight, "check_installed"), \
             mock.patch.object(civ6_preflight, "check_bundle"), \
             mock.patch.object(civ6_preflight, "check_host"), \
             mock.patch.object(civ6_preflight, "check_decider") as probe, \
             mock.patch.object(sys, "argv", ["civ6_preflight.py", "--skip-engine", "--skip-decider"]), \
             redirect_stdout(io.StringIO()) as out:
            rc = civ6_preflight.main()
        self.assertEqual(rc, 0)
        probe.assert_not_called()
        self.assertIn("preflight clear (0 warning(s))", out.getvalue())


class OneCodesignPerPreflightTest(unittest.TestCase):
    """`check_bundle` and `check_host` both ran codesign on the same Civ6.app,
    ~3.7 s each, and preflight runs at every live game boundary."""

    def _launcher(self, app="/Games/Civ6.app"):
        launcher = mock.Mock()
        launcher.game_binary.return_value = Path(app) / "Contents" / "MacOS" / "Civ6"
        launcher.bundle_signature_error.return_value = "asked codesign"
        return launcher

    def _report(self, **seal):
        report = civ6_preflight.Report()
        if seal:
            report.seal = {"bundle": "/Games/Civ6.app", "ours": [], "foreign": [],
                           "detail": "", **seal}
        return report

    def test_a_valid_verdict_for_this_bundle_is_reused(self) -> None:
        launcher = self._launcher()
        self.assertIsNone(civ6_preflight.bundle_signature(self._report(state="valid"), launcher))
        launcher.bundle_signature_error.assert_not_called()

    def test_a_broken_verdict_for_this_bundle_is_reused_with_its_detail(self) -> None:
        launcher = self._launcher()
        why = civ6_preflight.bundle_signature(
            self._report(state="broken", detail="a sealed resource is missing or invalid"),
            launcher)
        self.assertEqual(why, "a sealed resource is missing or invalid")
        launcher.bundle_signature_error.assert_not_called()

    def test_no_verdict_an_unknown_one_or_another_bundle_asks_again(self) -> None:
        for report, app in ((self._report(), "/Games/Civ6.app"),
                            (self._report(state="unknown", detail="could not run codesign"),
                             "/Games/Civ6.app"),
                            (self._report(state="valid"), "/Other/Civ6.app")):
            launcher = self._launcher(app)
            self.assertEqual(civ6_preflight.bundle_signature(report, launcher), "asked codesign")
            launcher.bundle_signature_error.assert_called_once()

    def test_check_bundle_records_its_verdict_and_check_host_reads_it(self) -> None:
        report = civ6_preflight.Report()
        seal = {"bundle": "/Games/Civ6.app", "state": "valid", "ours": [],
                "foreign": [], "detail": "valid on disk"}
        with mock.patch("civ6_control.install.signature_report", return_value=seal):
            civ6_preflight.check_bundle(report)
        self.assertIs(report.seal, seal)
        source = Path(civ6_preflight.__file__).read_text(encoding="utf-8")
        host = source[source.index("def check_host("):source.index("def check_engine(")]
        self.assertIn("bundle_signature(report, launcher)", host)
        self.assertNotIn("launcher.bundle_signature_error()", host)

if __name__ == "__main__":
    unittest.main()


class MissingInstalledFileTest(unittest.TestCase):
    """A file the harness will install at attempt start must not fail preflight.

    Failing it is a chicken-and-egg that halts the ladder: only an attempt
    installs the file, and a fail refuses every attempt (measured 2026-08-16,
    four instant no-turn failures over two newly merged test scripts)."""

    def test_a_missing_installed_file_warns_instead_of_failing(self) -> None:
        import io
        import tempfile
        from contextlib import redirect_stdout
        with tempfile.TemporaryDirectory() as tmp:
            mod = Path(tmp) / "mod"
            installed = Path(tmp) / "installed"
            mod.mkdir()
            installed.mkdir()
            (mod / "present.lua").write_text("print('ok')\n")
            (mod / "fresh_from_main.lua").write_text("print('new')\n")
            (installed / "present.lua").write_text("print('ok')\n")
            report = civ6_preflight.Report()
            with mock.patch.object(civ6_preflight, "MOD", mod), \
                 mock.patch.object(civ6_preflight, "INSTALLED", installed), \
                 redirect_stdout(io.StringIO()):
                civ6_preflight.check_installed(report)
            self.assertEqual(report.failures, [])
            self.assertTrue(any("fresh_from_main.lua" in w for w in report.warnings))
