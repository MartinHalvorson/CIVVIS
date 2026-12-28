"""The parallel runner runs what discovery ran, and a red file stays red.

`tools/run_tool_tests.py` replaced `python3 -m unittest discover -s tools -p
'test_*.py'` in the gate. Three things have to hold for that to
be a speed-up and nothing else: it finds the files discovery finds, a failure
anywhere fails the run, and the workflow runs it over everything.
"""

from __future__ import annotations

import re
import subprocess
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path
from unittest import mock

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "tools"))

import run_tool_tests as runner  # noqa: E402

WORKFLOW = REPO / ".github" / "workflows" / "tests.yml"

PASSING = """
    import unittest
    class T(unittest.TestCase):
        def test_one(self): pass
        def test_two(self): pass
"""
FAILING = """
    import unittest
    class T(unittest.TestCase):
        def test_ok(self): pass
        def test_bad(self): self.fail("the reason is printed")
"""
SKIPPING = """
    import unittest
    class T(unittest.TestCase):
        def test_ok(self): pass
        @unittest.skip("not here")
        def test_skipped(self): pass
"""


def tree(root: Path, files: dict) -> Path:
    tools = root / "tools"
    for name, body in files.items():
        path = tools / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(textwrap.dedent(body), encoding="utf-8")
    return tools


def result(name: str, returncode: int = 0, tests: int = 3) -> runner.Result:
    return runner.Result(name=name, returncode=returncode, tests=tests,
                         skipped=0, seconds=1.0, output=f"output of {name}")


class ItFindsWhatDiscoveryFinds(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.tools = tree(self.root, {
            "test_top.py": PASSING,
            "helper.py": "VALUE = 1\n",
            "package/__init__.py": "",
            "package/test_inside.py": PASSING,
            "package/deeper/__init__.py": "",
            "package/deeper/test_deep.py": SKIPPING,
            "package/deeper/test_top.py": PASSING,
            "loose/test_never_collected.py": FAILING,
        })

    def discovery(self) -> int:
        """How many tests the command this replaced runs on the same tree."""
        finished = subprocess.run(
            [sys.executable, "-m", "unittest", "discover", "-s", "tools",
             "-p", runner.PATTERN],
            cwd=self.root, text=True, capture_output=True)
        self.assertEqual(finished.returncode, 0, finished.stderr)
        return int(re.search(r"Ran (\d+) tests", finished.stderr).group(1))

    def test_packages_are_entered_and_plain_directories_are_not(self):
        self.assertEqual(runner.test_files(self.tools),
                         ["test_deep.py", "test_inside.py", "test_top.py"])

    def test_it_runs_exactly_the_tests_discovery_runs(self):
        names = runner.test_files(self.tools)
        results, only_alone = runner.run_all(
            names, jobs=3, say=lambda line: None,
            run=lambda name: runner.run_one(name, tools=self.tools))
        self.assertEqual(only_alone, [])
        self.assertTrue(all(found.passed for found in results))
        # Two files share the name `test_top.py`; both are run.
        self.assertEqual(sum(found.tests for found in results), self.discovery())
        self.assertEqual(sum(found.tests for found in results), 8)
        self.assertEqual(sum(found.skipped for found in results), 1)

    def test_the_real_tree_has_the_nested_suites(self):
        names = runner.test_files()
        self.assertIn("test_run_tool_tests.py", names)
        nested = {path.name for path in (REPO / "tools").glob("*/test_*.py")
                  if (path.parent / "__init__.py").is_file()}
        self.assertTrue(nested, "tools/ has had test files in packages since "
                                "civ6_control; if that changed, drop this")
        self.assertLessEqual(nested, set(names))
        self.assertEqual(len(names), len(set(names)))

    def test_long_files_near_the_end_of_the_alphabet_start_early(self):
        # The ranker used to start 306th of 315 and finish alone. The
        # Wasm pruning and web asset tests started 312th and 313th.
        jobs = runner.files_at_a_time(4, hosted=True)
        order = runner.start_order(runner.test_files())
        self.assertIn("test_train_decision_ranker.py", order[:jobs])
        self.assertIn("test_wasm_gene_prune.py", order[:2 * jobs])
        self.assertIn("test_web_assets.py", order[:2 * jobs])

    def test_the_slow_files_named_first_still_exist(self):
        names = set(runner.test_files())
        self.assertEqual([name for name in runner.START_FIRST if name not in names], [])
        ordered = runner.start_order(sorted(names))
        self.assertEqual(ordered[:len(runner.START_FIRST)], list(runner.START_FIRST))
        self.assertEqual(sorted(ordered), sorted(names))


class ShortFilesTogether(unittest.TestCase):
    def test_start_long_files_alone_and_collect_the_others_once(self):
        names = ["test_first.py", "test_workshop_worker_ci.py", "test_second.py",
                 "test_workshop_planner.py", "test_last.py"]
        self.assertEqual(runner.batches(names, 1), [[name] for name in names])
        self.assertEqual(runner.batches(names, 2), [
            ["test_workshop_planner.py"], ["test_workshop_worker_ci.py"],
            ["test_first.py", "test_second.py"], ["test_last.py"]])

    def test_discovery_in_a_batch_keeps_packages_counts_and_failures(self):
        with tempfile.TemporaryDirectory() as temporary:
            tools = tree(Path(temporary), {
                "test_a.py": PASSING, "pkg/__init__.py": "", "pkg/test_a.py": SKIPPING,
                "pkg/test_b.py": FAILING, "test_unselected.py": FAILING,
            })
            say = []
            results, retries = runner.run_all(
                ["test_a.py", "test_b.py"], jobs=1, batch_size=10, retry=False,
                run=lambda *names: runner.run_one(*names, tools=tools), say=say.append)
            batch, = results
            self.assertFalse(batch.passed)
            self.assertEqual(retries, [])
            self.assertEqual((batch.tests, batch.skipped), (6, 1))
            self.assertIn("the reason is printed", batch.output)
            self.assertIn("test_a.py", batch.name)
            self.assertIn("test_b.py", batch.name)
            self.assertFalse(runner.report(results, retries, wall=1, jobs=1, say=say.append))
            self.assertIn("from 2 files", "\n".join(say))

    def test_sharing_a_process_requires_a_strict_run(self):
        with mock.patch.object(runner.sys, "stderr"), self.assertRaises(SystemExit):
            runner.main(["--batch-size", "10"])
        with mock.patch.object(runner.sys, "stderr"), self.assertRaises(SystemExit):
            runner.main(["--strict", "--batch-size", "0"])


class ARedFileIsARedRun(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def run_tree(self, files: dict):
        tools = tree(self.root, files)
        lines: list[str] = []
        results, only_alone = runner.run_all(
            runner.test_files(tools), jobs=2, say=lines.append,
            run=lambda name: runner.run_one(name, tools=tools))
        passed = runner.report(results, only_alone, wall=1.0, jobs=2,
                               say=lines.append)
        return passed, "\n".join(lines)

    def test_a_failing_test_fails_the_run_and_its_output_is_shown(self):
        passed, said = self.run_tree({"test_a.py": PASSING, "test_b.py": FAILING})
        self.assertFalse(passed)
        self.assertIn("the reason is printed", said)
        self.assertIn("FAILED: test_b.py", said)
        self.assertIn("running test_b.py again, by itself", said)

    def test_a_file_that_cannot_be_imported_fails_the_run(self):
        passed, said = self.run_tree(
            {"test_a.py": PASSING, "test_broken.py": "import no_such_module\n"})
        self.assertFalse(passed)
        self.assertIn("no_such_module", said)

    def test_a_file_with_no_tests_is_named_and_does_not_fail(self):
        """Discovery passed over such a file without a word."""
        passed, said = self.run_tree(
            {"test_a.py": PASSING, "test_empty.py": "VALUE = 1\n"})
        self.assertTrue(passed, said)
        self.assertIn("no tests in: test_empty.py", said)
        self.assertIn("Ran 2 tests", said)

    def test_a_file_that_never_finishes_is_stopped_and_fails(self):
        tools = tree(self.root, {"test_stuck.py": """
            import time, unittest
            class T(unittest.TestCase):
                def test_forever(self): time.sleep(60)
        """})
        found = runner.run_one("test_stuck.py", tools=tools, timeout=1.0)
        self.assertFalse(found.passed)
        self.assertIn("no verdict after 1 s", found.output)

    def test_every_exit_status_but_success_is_a_failure(self):
        for returncode in (1, 2, 124, -9):
            with self.subTest(returncode=returncode):
                self.assertFalse(result("test_x.py", returncode).passed)
        # "No tests ran" passes only when none did.
        self.assertTrue(result("test_x.py", runner.NO_TESTS_RAN, tests=0).passed)
        self.assertFalse(result("test_x.py", runner.NO_TESTS_RAN, tests=4).passed)


class APassStillSaysWhatItWasAskedToSay(unittest.TestCase):
    """A warning a passing test gives the workflow is not swallowed with the
    rest of its output."""

    WARNS = """
        import unittest
        class T(unittest.TestCase):
            def test_lets_it_through(self):
                print("chatter nobody needs")
                print("::warning title=main is broken::README.md on main ends with `## Play`")
                print("::warning title=main is broken::README.md on main ends with `## Play`")
                print("  ::warning::indented, so not a command")
                self.skipTest("main is at fault")
            def test_notes(self):
                print("::notice title=tested-main::abc")
                print("::error::a passing file does not get to fail the run this way")
    """

    def run_tree(self, files: dict):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        tools = tree(Path(directory.name), files)
        lines: list[str] = []
        results, only_alone = runner.run_all(
            runner.test_files(tools), jobs=2, say=lines.append,
            run=lambda name: runner.run_one(name, tools=tools))
        passed = runner.report(results, only_alone, wall=1.0, jobs=2, say=lines.append)
        return passed, lines

    def test_a_warning_from_a_passing_file_is_printed_once_and_nothing_else_of_it_is(self):
        passed, lines = self.run_tree({"test_a.py": PASSING, "test_w.py": self.WARNS})
        self.assertTrue(passed)
        self.assertEqual(
            [line for line in lines if "::" in line],
            ["::warning title=main is broken::README.md on main ends with `## Play`",
             "::notice title=tested-main::abc"])
        self.assertFalse(any("chatter" in line for line in lines))
        self.assertEqual(lines[-1], "OK")

    def test_a_failing_file_prints_everything_as_before_and_no_line_twice(self):
        both = self.WARNS.rstrip() + "\n            def test_bad(self): self.fail('the reason')\n"
        passed, lines = self.run_tree({"test_w.py": both})
        self.assertFalse(passed)
        said = "\n".join(lines)
        self.assertIn("chatter nobody needs", said)
        self.assertEqual(said.count("::notice title=tested-main::abc"), 1)

    def test_only_whole_lines_that_begin_a_command_count(self):
        messages = runner.workflow_messages
        self.assertEqual(messages(""), [])
        self.assertEqual(messages("ok\n.\nRan 1 test\n"), [])
        self.assertEqual(messages("a\n::warning::x\nb\n::notice::y\n::warning::x\n"),
                         ["::warning::x", "::notice::y"])
        self.assertEqual(messages("say ::warning::x\n ::warning::x\n::error::x\n::debug::x\n"), [])


class AFailureIsSettledAlone(unittest.TestCase):
    def settle(self, verdicts: dict, *, retry: bool = True):
        """`verdicts` maps a name to its exit statuses, in the order run."""
        calls: list[str] = []

        def run(name):
            calls.append(name)
            return result(name, verdicts[name].pop(0))

        lines: list[str] = []
        results, only_alone = runner.run_all(
            sorted(verdicts), jobs=2, retry=retry, run=run, say=lines.append)
        passed = runner.report(results, only_alone, wall=1.0, jobs=2,
                               say=lines.append)
        return passed, only_alone, calls, "\n".join(lines)

    def test_strict_check_does_not_retry_a_failure(self):
        passed, only_alone, calls, said = self.settle(
            {"test_a.py": [0], "test_b.py": [1]}, retry=False)
        self.assertFalse(passed)
        self.assertEqual(only_alone, [])
        self.assertEqual(sorted(calls), ["test_a.py", "test_b.py"])
        self.assertIn("output of test_b.py", said)

    def test_strict_rejects_an_empty_selection_of_tests(self):
        empty = result("test_a.py", tests=0)
        with mock.patch.object(runner, "test_files", return_value=[empty.name]), \
                mock.patch.object(runner, "run_all", return_value=([empty], [])) as ran, \
                mock.patch.object(runner.sys, "stderr"):
            self.assertEqual(runner.main(["--strict"]), 1)
        self.assertFalse(ran.call_args.kwargs["retry"])

    def test_red_twice_is_a_failure(self):
        passed, only_alone, calls, said = self.settle(
            {"test_a.py": [0], "test_b.py": [1, 1]})
        self.assertFalse(passed)
        self.assertEqual(only_alone, [])
        self.assertEqual(calls.count("test_b.py"), 2)
        self.assertIn("output of test_b.py", said)

    def test_red_beside_the_others_and_green_alone_is_a_warning(self):
        passed, only_alone, calls, said = self.settle(
            {"test_a.py": [0], "test_b.py": [1, 0]})
        self.assertTrue(passed)
        self.assertEqual(only_alone, ["test_b.py"])
        self.assertIn("test_b.py failed beside the other test files", said)
        self.assertIn("\nOK", said)

    def test_a_passing_file_is_never_run_twice(self):
        _, _, calls, _ = self.settle({"test_a.py": [0], "test_b.py": [0]})
        self.assertEqual(sorted(calls), ["test_a.py", "test_b.py"])

    def test_the_second_runs_wait_for_every_first_run(self):
        """`by itself` has to mean it: nothing else is still running."""
        order: list[str] = []
        verdicts = {"test_a.py": [1, 0], "test_b.py": [0], "test_c.py": [1, 1]}

        def run(name):
            order.append(name)
            return result(name, verdicts[name].pop(0))

        runner.run_all(sorted(verdicts), jobs=3, run=run, say=lambda line: None)
        self.assertEqual(sorted(order[:3]), sorted(verdicts))
        self.assertEqual(order[3:], ["test_a.py", "test_c.py"])


class ChoosingFiles(unittest.TestCase):
    NAMES = ["test_ci_gate.py", "test_ci_scope.py", "test_genes.py"]

    def test_no_argument_is_everything(self):
        self.assertEqual(runner.select(self.NAMES, []), self.NAMES)

    def test_names_globs_and_paths_all_work(self):
        self.assertEqual(runner.select(self.NAMES, ["test_genes"]), ["test_genes.py"])
        self.assertEqual(runner.select(self.NAMES, ["tools/test_genes.py"]),
                         ["test_genes.py"])
        self.assertEqual(runner.select(self.NAMES, ["test_ci_*", "test_ci_gate.py"]),
                         ["test_ci_gate.py", "test_ci_scope.py"])

    def test_a_name_that_matches_nothing_is_an_error_not_an_empty_pass(self):
        with self.assertRaises(SystemExit):
            runner.select(self.NAMES, ["test_gene.py"])


class HowManyAtATime(unittest.TestCase):
    def test_three_files_to_every_two_cores(self):
        self.assertEqual([runner.files_at_a_time(cores) for cores in (1, 2, 3, 4, 8, 10, 16)],
                         [1, 3, 4, 6, 12, 15, 24])

    def test_the_hosted_runner_gets_the_six_that_was_measured(self):
        """Four cores. Six was faster than four on all three runners tried,
        and sixteen broke a file that passes by itself."""
        self.assertEqual(runner.files_at_a_time(4), 6)

    def test_a_machine_that_cannot_count_its_cores_runs_one(self):
        self.assertEqual(runner.files_at_a_time(None), 1)
        self.assertEqual(runner.files_at_a_time(0), 1)

    def test_a_computer_with_other_work_gives_it_six_at_most(self):
        self.assertEqual([runner.files_at_a_time(cores, hosted=False) for cores in (None, 2, 4, 10, 18)],
                         [1, 3, 6, 6, 6])
        self.assertEqual([self.asked(cores=18, hosted=hosted) for hosted in (True, False)], [27, 6])
        self.assertEqual(self.asked("--jobs", "12", cores=18, hosted=False), 12)

    def asked(self, *arguments, cores=4, hosted=True):
        """How many at a time a run with these arguments runs and reports."""
        with mock.patch.object(runner.os, "cpu_count", return_value=cores), \
                mock.patch.dict(runner.os.environ, {"GITHUB_ACTIONS": "true" if hosted else ""}), \
                mock.patch.object(runner, "test_files", return_value=["test_a.py"]), \
                mock.patch.object(runner, "run_all", return_value=([], [])) as ran, \
                mock.patch.object(runner, "report", return_value=True) as reported:
            self.assertEqual(runner.main(list(arguments)), 0)
        self.assertEqual(ran.call_args.kwargs["jobs"], reported.call_args.kwargs["jobs"])
        return ran.call_args.kwargs["jobs"]

    def test_a_run_given_no_number_uses_it(self):
        self.assertEqual(self.asked(), 6)
        self.assertEqual(self.asked(cores=10), 15)
        self.assertEqual(self.asked(cores=None), 1)

    def test_a_number_given_is_the_number_used(self):
        self.assertEqual(self.asked("--jobs", "2"), 2)
        self.assertEqual(self.asked("--jobs", "9", cores=2), 9)


class TheWorkflowRunsAllOfIt(unittest.TestCase):
    def steps(self) -> str:
        return "\n".join(line.partition("#")[0]
                         for line in WORKFLOW.read_text(encoding="utf-8").splitlines())

    def test_the_step_runs_the_runner_with_nothing_narrowing_it(self):
        found = re.findall(r"run: (python3 tools/run_tool_tests\.py[^\n]*)", self.steps())
        self.assertEqual([line.strip() for line in found],
                         ["python3 tools/run_tool_tests.py"],
                         "a file name or glob here is a suite nobody runs")

    def test_the_runner_collects_what_the_old_command_collected(self):
        self.assertEqual(runner.PATTERN, "test_*.py")
        self.assertNotIn("unittest discover -s tools -p 'test_*.py'", self.steps())


if __name__ == "__main__":
    unittest.main()
