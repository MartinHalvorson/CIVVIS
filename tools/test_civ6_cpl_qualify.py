"""Qualification fails when an input or an entire layer of tests is missing."""

import contextlib
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_cpl_qualify as q  # noqa: E402


class Qualification(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)

    def test_ci_executes_both_lua_globs_and_local_discovery_is_not_empty(self):
        workflow = (q.ROOT / ".github/workflows/tests.yml").read_text()
        self.assertIn("tests=(tools/civ6_control/mod/*_test.lua)", workflow)
        self.assertIn("premier=(tools/civ6_control/cpl_*_test.lua)", workflow)
        self.assertIn('tests+=("${premier[@]}")', workflow)
        self.assertIn('python3 tools/run_mod_tests.py "${tests[@]}"', workflow)
        self.assertIn("test_civ6_cpl_qualify", q.test_modules(q.TOOLS))
        with self.assertRaisesRegex(ValueError, "missing Premier test modules"):
            q.test_modules(self.root)
        with self.assertRaisesRegex(ValueError, "missing Premier Lua fixtures"):
            q.run_lua(self.root)

    def test_lua_checks_launch_the_discovered_executables(self):
        for name in q.LUA | {"cpl_board.lua"}:
            (self.root / name).touch()
        tools = {name: str(self.root / f"{name}.exe") for name in ("lua5.1", "luac5.1")}
        with patch("shutil.which", side_effect=tools.get), patch.object(subprocess, "run") as run:
            self.assertEqual(q.run_lua(self.root), len(q.LUA))
        scripts = sorted(self.root.glob("*.lua"))
        expected = [[tools["luac5.1"], "-p", script] for script in scripts]
        expected.extend([tools["lua5.1"], script] for script in scripts if script.name in q.LUA)
        self.assertEqual([call.args[0] for call in run.call_args_list], expected)

        for present in tools:
            only_one = {present: tools[present]}
            with (self.subTest(present=present), patch("shutil.which", side_effect=only_one.get),
                  patch.object(subprocess, "run") as run):
                with self.assertRaisesRegex(ValueError, "Lua 5.1"):
                    q.run_lua(self.root)
                run.assert_not_called()

    def test_native_output_cannot_trail_the_receipt(self):
        program = """
import os
from civ6_cpl_qualify import report

def fixture():
    os.write(1, b"native log")
    print("Python log")
    return {"checks": 1}

report(fixture)
"""
        result = subprocess.run([sys.executable, "-c", program], cwd=q.TOOLS, check=True,
                                capture_output=True, text=True, timeout=30)
        self.assertEqual(json.loads(result.stdout), {"checks": 1})
        self.assertIn("native log", result.stderr)
        self.assertIn("Python log", result.stderr)

    def test_missing_modules_skips_and_empty_suites_cannot_qualify(self):
        def skipped():
            raise unittest.SkipTest("no host")

        for cases in ([], [unittest.FunctionTestCase(skipped)]):
            with (patch.object(unittest.defaultTestLoader, "loadTestsFromName",
                               return_value=unittest.TestSuite(cases)),
                  contextlib.redirect_stderr(io.StringIO()), self.assertRaises(ValueError)):
                q.run_tests(["fixture"])

    def test_mismatched_inputs_or_technical_holds_fail_before_cli_launch(self):
        stack = {"mods": {"mp": 1}, "presets": {"premier": {}}}
        rules = {"gold_policy": "immediate"}
        for change in ({"mods": {}}, {"presets": {}}, {"database": {}}):
            data = {"inputs": {**stack, "database": rules, **change}}
            (self.root / "match.json").write_text(json.dumps(data))
            with self.assertRaisesRegex(ValueError, "differ"):
                q.check_opening(self.root, stack, rules)
        data = {"inputs": {**stack, "database": rules}, "errors": [], "technical_review": ["remap"]}
        (self.root / "match.json").write_text(json.dumps(data))
        with self.assertRaisesRegex(ValueError, "technical"):
            q.check_opening(self.root, stack, rules)

    def test_changed_opponent_fails_before_cli_launch(self):
        stack = {"mods": {}, "presets": {}}
        data = {"inputs": {**stack, "database": {}, "rhai": {**q.rival(), "digest": "0" * 64}},
                "errors": [], "technical_review": []}
        (self.root / "match.json").write_text(json.dumps(data))
        with self.assertRaisesRegex(ValueError, "opponent release"):
            q.check_opening(self.root, stack, {})

    def test_imported_position_includes_seats_and_not_just_the_board_hash(self):
        grid = dict(map="pangaea", teams=list(q.match.TEAMS), map_seed=7, leaders=list(range(8)),
                    starts=[[i, 2] for i in range(8)], minors=list(range(12)), board="a")
        file = self.root / q.cpl_board.FILE
        file.write_text(json.dumps(grid))
        reply = dict(map="pangaea", teams=grid["teams"], seed=7, draft={"seats": grid["leaders"]},
                     starts=dict(city_states=12, settlers=[[i - 1, 2] for i in range(8)]),
                     opening=dict(sha256=q.cpl_records.digest(file), board="a"), cheat_levels={"a": 0})
        for change in ({}, {"seed": 1}, {"draft": {"seats": grid["leaders"][::-1]}},
                       {"games": []}):
            result = subprocess.CompletedProcess([], 0, json.dumps({**reply, **change}))
            with (patch.object(q.subprocess, "run", return_value=result),
                  patch.object(q.cpl_rules, "check_lobby")):
                if change:
                    with self.assertRaisesRegex(ValueError, "opening differ"):
                        q.inspect_start(Path("simulator"), self.root, "expected")
                else:
                    q.inspect_start(Path("simulator"), self.root, "expected")

    def test_stock_control_uses_real_drift_gate_and_includes_only_summary(self):
        stock, rival = self.root / "stock", self.root / "rhai"
        proof = dict(differences_sha256="abc", compared=442, identical=374, additional_tables=27,
                     changed_ai_starting_units=0, unattached_ai_rows=1)
        with patch.object(q.balance_audit, "compare", return_value={**proof, "residual": {"row": 1}}) as check:
            self.assertEqual(q.compare_controls(stock, rival), proof)
            check.assert_called_once_with(stock, rival, immediate=True, domestic=False)
        with patch.object(q.balance_audit, "compare", side_effect=ValueError("reference drift")):
            with self.assertRaisesRegex(ValueError, "reference drift"):
                q.compare_controls(stock, rival)

    def test_plan_sets_both_policies_and_standalone_defaults_stay_compatible(self):
        self.assertEqual(q.practices(None, None, False), (True, False))
        self.assertEqual(q.practices(None, "monitored", True), (False, True))
        plan = dict(immediate_gold=False, domestic_amani=True)
        self.assertEqual(q.practices(plan, None, False), (False, True))
        for gold, domestic in (("immediate", False), ("monitored", False), (None, True)):
            with self.assertRaisesRegex(ValueError, "series determines"):
                q.practices(plan, gold, domestic)
        proof = dict(differences_sha256="abc", compared=442, identical=374, additional_tables=27,
                     changed_ai_starting_units=0, unattached_ai_rows=1)
        with patch.object(q.balance_audit, "compare", return_value=proof) as compare:
            q.compare_controls(Path("stock"), Path("rhai"), immediate=False, domestic=True)
            compare.assert_called_once_with(Path("stock"), Path("rhai"), immediate=False, domestic=True)

    def test_series_checks_the_specific_draw_the_observed_runner_and_controller(self):
        request = {"ImmediateGold": False, "MapSeed": 5}
        draft = {"seats": list("ABCDEFGH")}
        runner = "a" * 64
        installed = {"mods": {}, "presets": {}, "rhai": q.rival()}
        inputs = dict(**installed, draft=draft, database={}, runner=runner,
                      skipped_expansion_art_actions=dict(FrontEndActions=16, InGameActions=20))
        record = dict(requested=request, inputs=inputs, observed={"runner": runner}, side="civvis")
        lock = dict(**installed, runner_profile=q.cpl_provenance.PROFILE, scripts=runner, build="abc123")
        job = dict(name="Match-001", draft=draft, request=q.series.fingerprint(request))
        plan = dict(lock=lock, fixtures=[job])
        arm = self.root / job["name"] / "lakes" / "civvis"
        arm.mkdir(parents=True)
        (arm / "events.jsonl").write_text('{"kind":"seat"}\n')
        with patch.object(q.match, "check_seats", return_value=[]) as seats:
            q.check_fixture(arm, record, plan)
            seats.assert_called_once_with(request, record["observed"], [{"kind": "seat"}], False, lock["build"])
            q.check_fixture(arm, record, None)
            for changed, reason in [
                (dict(requested={**request, "MapSeed": 6}), "declared fixture"),
                (dict(inputs={**inputs, "draft": {"seats": []}}), "declared fixture"),
                (dict(inputs={**inputs, "rhai": {}}), "conditions"),
                (dict(observed={}), "runner"),
            ]:
                with self.assertRaisesRegex(ValueError, reason):
                    q.check_fixture(arm, {**record, **changed}, plan)
            with self.assertRaisesRegex(ValueError, "runner"):
                q.check_fixture(arm, {**record, "observed": {}}, None)
            with self.assertRaisesRegex(ValueError, "declared fixture"):
                q.check_fixture(self.root / "Elsewhere" / "lakes" / "civvis", record, plan)
            seats.return_value = ["wrong CIVVIS build"]
            with self.assertRaisesRegex(ValueError, "wrong CIVVIS"):
                q.check_fixture(arm, record, plan)

    def test_two_copies_of_one_map_cannot_cover_the_rotation(self):
        db = self.root / "DebugGameplay.sqlite"
        cli = self.root / "cli"
        for file in (db, cli, db.with_name("DebugConfiguration.sqlite")):
            file.write_bytes(b"fixture")
        with (patch.object(q.cpl, "checked", return_value={}), patch.object(q.match, "database", return_value={}),
              patch.object(q.match.rival_mods, "problem", return_value=None),
              patch.object(q, "check_opening", return_value={"map": "pangaea"}),
              self.assertRaisesRegex(ValueError, "missing Premier maps")):
            q.qualify(db, cli, [self.root] * len(q.cpl_draft.MAPS), True)


if __name__ == "__main__":
    unittest.main()
