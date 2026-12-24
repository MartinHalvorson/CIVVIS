#!/usr/bin/env python3
"""The side-by-side runner runs what the loop ran, and a red script stays red.

`beta/run_tests.py` replaced a shell loop in `published-build`:

    cd beta; for script in test_*.py *_test.py; do python3 "$script"; done

Four things have to hold for that to be a speed-up and nothing else: it finds
the scripts the two globs found, it runs each the way the loop did, a failure
anywhere fails the run, and the workflow runs it over everything.
"""

from __future__ import annotations

import contextlib
import io
import json
import os
import re
import subprocess
import sys
import tempfile
import textwrap
import time
import unittest
from pathlib import Path
from unittest import mock

BETA = Path(__file__).resolve().parent
REPO = BETA.parent
sys.path.insert(0, str(BETA))

import run_tests as runner  # noqa: E402

WORKFLOW = (REPO / ".github" / "workflows" / "tests.yml").read_text(encoding="utf-8")
#: What `published-build` runs, and `cargo-test` on a pull request without Rust.
CHECKS = (REPO / ".github" / "actions" / "site-checks" / "action.yml").read_text(encoding="utf-8")

PASSING = """
    import unittest
    class T(unittest.TestCase):
        def test_one(self): pass
        def test_two(self): pass
    unittest.main()
"""
FAILING = """
    import unittest
    class T(unittest.TestCase):
        def test_bad(self): self.fail("the reason is printed")
    unittest.main()
"""
PLAIN = """
    assert __name__ == "__main__"
    print("a plain script ran")
"""
PLAIN_FAILING = """
    raise SystemExit("a plain script said no")
"""


def tree(root: Path, files: dict) -> Path:
    beta = root / "beta"
    beta.mkdir()
    for name, body in files.items():
        (beta / name).write_text(textwrap.dedent(body), encoding="utf-8")
    return beta


def result(name: str, returncode: int = 0) -> runner.Result:
    return runner.Result(name=name, returncode=returncode, tests=3,
                         skipped=0, seconds=1.0, output=f"output of {name}")


def step() -> str:
    """The step that runs these, the last of the site's checks."""
    return CHECKS.split("- name: The publish pipeline's own tests\n", 1)[1]


def script_lines(text: str) -> list[str]:
    """What the step runs: its lines but the comments."""
    return [line.strip() for line in text.splitlines()
            if line.strip() and not line.strip().startswith("#")]


class Fixture(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)

    def run_main(self, beta: Path, *args: str):
        said = io.StringIO()
        with contextlib.redirect_stdout(said), contextlib.redirect_stderr(said):
            code = runner.main(list(args), beta=beta)
        return code, said.getvalue()


class WhatItFinds(Fixture):
    def test_both_names_are_taken_and_nothing_else(self):
        beta = tree(self.root, {
            "test_serve.py": PASSING, "homes_test.py": PASSING,
            "serve.py": "", "verify.py": "", "run_tests.py": "",
            "tests.py": "", "latest_test.txt": "", "test_notes.md": "",
        })
        (beta / "more_test.py").mkdir()
        (beta / "nested").mkdir()
        (beta / "nested" / "inner_test.py").write_text("", encoding="utf-8")
        self.assertEqual(runner.test_scripts(beta), ["homes_test.py", "test_serve.py"])

    def test_a_name_that_is_both_is_one_script(self):
        beta = tree(self.root, {"test_engine_test.py": PASSING})
        self.assertEqual(runner.test_scripts(beta), ["test_engine_test.py"])

    def test_the_real_directory_gives_what_the_loops_globs_gave(self):
        listed = subprocess.run(
            ["bash", "-c", "shopt -s nullglob; printf '%s\\n' test_*.py *_test.py"],
            cwd=BETA, capture_output=True, text=True, check=True).stdout.split()
        self.assertEqual(runner.test_scripts(), sorted(set(listed)))
        names = runner.test_scripts()
        self.assertGreater(len(names), 50)
        self.assertTrue(any(name.startswith("test_") for name in names))
        self.assertTrue(any(name.endswith("_test.py") and not name.startswith("test_")
                            for name in names))
        self.assertIn(Path(__file__).name, names)

    def test_the_slow_scripts_named_first_still_exist(self):
        names = runner.test_scripts()
        for name in runner.START_FIRST:
            with self.subTest(name=name):
                self.assertIn(name, names)
        self.assertEqual(len(set(runner.START_FIRST)), len(runner.START_FIRST))

    def test_the_slow_scripts_start_first_and_nothing_is_lost(self):
        names = ["a_test.py", "debugger_test.py", "test_b.py", "wizard_chess_test.py"]
        ordered = runner.start_order(names)
        self.assertEqual(ordered[:2], ["wizard_chess_test.py", "debugger_test.py"])
        self.assertEqual(sorted(ordered), sorted(names))

    def test_no_script_at_all_is_an_error_not_an_empty_pass(self):
        beta = tree(self.root, {"serve.py": ""})
        code, said = self.run_main(beta)
        self.assertEqual(code, 1)
        self.assertIn("no beta test scripts discovered", said)


class HowAScriptIsRun(Fixture):
    def test_as_a_program_in_its_own_directory(self):
        beta = tree(self.root, {
            "beside.txt": "found beside the script",
            "where_test.py": """
                import os, sys
                assert __name__ == "__main__"
                assert os.path.basename(sys.argv[0]) == "where_test.py", sys.argv
                print(open("beside.txt").read())
                print("cwd", os.path.basename(os.getcwd()))
            """,
        })
        ran = runner.run_one("where_test.py", beta=beta)
        self.assertTrue(ran.passed, ran.output)
        self.assertIn("found beside the script", ran.output)
        self.assertIn("cwd beta", ran.output)

    def test_it_is_handed_what_the_step_was_handed(self):
        beta = tree(self.root, {"told_test.py": """
            import os
            print("told", os.environ["CIVVIS_CHANGED_PATHS"])
        """})
        with mock.patch.dict(os.environ, {"CIVVIS_CHANGED_PATHS": "/somewhere/changed-paths"}):
            ran = runner.run_one("told_test.py", beta=beta)
        self.assertIn("told /somewhere/changed-paths", ran.output)

    def test_a_plain_script_and_a_unittest_script_both_pass(self):
        beta = tree(self.root, {"plain_test.py": PLAIN, "test_cases.py": PASSING})
        plain = runner.run_one("plain_test.py", beta=beta)
        cases = runner.run_one("test_cases.py", beta=beta)
        self.assertTrue(plain.passed and cases.passed)
        self.assertEqual((plain.tests, cases.tests), (0, 2))

    def test_every_exit_status_but_success_is_a_failure(self):
        """The loop ran under `bash -e`: any status but 0 stopped it. That
        includes 5, which unittest gives when it ran no test at all."""
        for status in (1, 2, 5, 124, 137, -9):
            with self.subTest(status=status):
                self.assertFalse(result("x_test.py", returncode=status).passed)
        self.assertTrue(result("x_test.py", returncode=0).passed)
        beta = tree(self.root, {"empty_test.py": "import unittest\nunittest.main()\n"})
        ran = runner.run_one("empty_test.py", beta=beta)
        if ran.returncode == 0:
            self.skipTest("this Python calls a run of no tests a success")
        self.assertFalse(ran.passed)

    def test_a_script_that_never_finishes_is_stopped_and_fails(self):
        beta = tree(self.root, {"forever_test.py": "import time\nprint('began', flush=True)\ntime.sleep(60)\n"})
        ran = runner.run_one("forever_test.py", beta=beta, timeout=1.5)
        self.assertFalse(ran.passed)
        self.assertEqual(ran.returncode, 124)
        self.assertIn("began", ran.output)
        self.assertIn("no verdict after 2 s", ran.output)
        self.assertLess(ran.seconds, 30)
        self.assertEqual(runner.RUNNING, set())

    def alive(self, pid: int) -> bool:
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return False
        return True

    def test_what_a_stopped_script_started_is_stopped_with_it(self):
        """These scripts launch a browser. Ending the script alone would
        leave one running for every script that hung."""
        beta = tree(self.root, {"launcher_test.py": """
            import subprocess, sys, time
            started = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(120)"])
            open("started.pid", "w").write(str(started.pid))
            print("launched", flush=True)
            time.sleep(120)
        """})
        ran = runner.run_one("launcher_test.py", beta=beta, timeout=3)
        self.assertEqual(ran.returncode, 124)
        self.assertIn("launched", ran.output)
        # Not by waiting it out: what it started holds the script's output
        # open, and a run that waited for that would wait two minutes here.
        self.assertLess(ran.seconds, 9)
        pid = int((beta / "started.pid").read_text())
        for _ in range(50):
            if not self.alive(pid):
                break
            time.sleep(0.1)
        self.assertFalse(self.alive(pid), "the process the script started outlived it")

    def test_something_that_left_the_group_does_not_hold_the_run(self):
        """A process the script started in a session of its own is out of
        reach, and it holds the script's output open. The run says so and
        goes on; it does not wait for it."""
        beta = tree(self.root, {"escapes_test.py": """
            import subprocess, sys, time
            started = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(120)"],
                                       start_new_session=True)
            open("started.pid", "w").write(str(started.pid))
            print("launched", flush=True)
            time.sleep(120)
        """})
        with mock.patch.object(runner, "LAST_WORDS", 1.0):
            ran = runner.run_one("escapes_test.py", beta=beta, timeout=3)
        pid = int((beta / "started.pid").read_text())
        self.addCleanup(lambda: self.alive(pid) and os.kill(pid, 9))
        self.assertEqual(ran.returncode, 124)
        self.assertFalse(ran.passed)
        self.assertLess(ran.seconds, 20)
        self.assertIn("something it started is still running", ran.output)
        self.assertIn("no verdict after 3 s", ran.output)
        self.assertEqual(runner.RUNNING, set())

    def test_an_interrupted_run_stops_the_scripts_it_started(self):
        beta = tree(self.root, {"slow_test.py": "import time\ntime.sleep(120)\n"})
        began = []
        def interrupted(names, *, jobs, run, say=print):
            import threading
            worker = threading.Thread(target=run, args=(names[0],), daemon=True)
            worker.start()
            for _ in range(100):
                if runner.RUNNING:
                    break
                time.sleep(0.05)
            began.extend(process.pid for process in runner.RUNNING)
            raise KeyboardInterrupt
        with mock.patch.object(runner.side_by_side, "run_all", interrupted), \
                contextlib.redirect_stdout(io.StringIO()), self.assertRaises(KeyboardInterrupt):
            runner.main([], beta=beta)
        self.assertEqual(len(began), 1)
        for _ in range(50):
            if not self.alive(began[0]) and not runner.RUNNING:
                break
            time.sleep(0.1)
        self.assertFalse(self.alive(began[0]))


class ARedRun(Fixture):
    def test_every_failing_script_is_named_and_the_others_still_ran(self):
        """The loop stopped at the first failure, so a second broken script
        was learned of one push later."""
        beta = tree(self.root, {
            "a_test.py": FAILING, "b_test.py": PLAIN_FAILING,
            "c_test.py": PLAIN, "test_d.py": PASSING,
        })
        code, said = self.run_main(beta, "--jobs", "2")
        self.assertEqual(code, 1)
        self.assertIn("FAILED: a_test.py, b_test.py", said)
        self.assertIn("the reason is printed", said)
        self.assertIn("a plain script said no", said)
        self.assertRegex(said, r"(?m)^ok +[\d.]+ s +0  c_test\.py$")
        self.assertRegex(said, r"(?m)^ok +[\d.]+ s +2  test_d\.py$")
        self.assertNotIn("a plain script ran", said, "a passing script's output is not printed")

    def test_a_green_run_says_so(self):
        beta = tree(self.root, {"c_test.py": PLAIN, "test_d.py": PASSING})
        code, said = self.run_main(beta)
        self.assertEqual(code, 0)
        self.assertRegex(said, r"Ran 2 scripts in [\d.]+ s on \d+ at a time")
        self.assertTrue(said.rstrip().endswith("OK"))

    def test_red_twice_is_a_failure(self):
        calls = []
        def run(name):
            calls.append(name)
            return result(name, returncode=1 if name == "bad_test.py" else 0)
        results, only_alone = runner.side_by_side.run_all(
            ["bad_test.py", "good_test.py"], jobs=2, run=run, say=lambda line: None)
        self.assertEqual(calls.count("bad_test.py"), 2)
        self.assertEqual(only_alone, [])
        said = []
        self.assertFalse(runner.report(results, only_alone, wall=1.0, jobs=2, say=said.append))
        self.assertIn("FAILED: bad_test.py", said)

    def test_in_a_workflow_the_scripts_that_failed_are_left_on_the_job_by_name(self):
        """The merge gate reads them back (`tools/ci_gate.py`): a failure
        `main` has too excuses the scripts `main` fails and no others."""
        results = [result("b_test.py", returncode=1), result("good_test.py"), result("a_test.py", returncode=2)]
        said = []
        with mock.patch.dict(os.environ, {"GITHUB_ACTIONS": "true"}):
            self.assertFalse(runner.report(results, [], wall=1.0, jobs=2, say=said.append))
        self.assertEqual([line for line in said if line.startswith("::error")],
                         ["::error title=site tests failed::b_test.py a_test.py"])
        self.assertEqual(said[-1], "::error title=site tests failed::b_test.py a_test.py")
        # A script that failed beside the others and passed alone did not fail.
        said = []
        with mock.patch.dict(os.environ, {"GITHUB_ACTIONS": "true"}):
            self.assertTrue(runner.report([result("page_test.py")], ["page_test.py"], wall=1.0, jobs=2, say=said.append))
        self.assertEqual([line for line in said if line.startswith("::error")], [])
        # On a person's machine there is no job to leave it on.
        said = []
        with mock.patch.dict(os.environ, {}, clear=True):
            self.assertFalse(runner.report(results, [], wall=1.0, jobs=2, say=said.append))
        self.assertEqual([line for line in said if line.startswith("::")], [])
        self.assertEqual(said[-1], "FAILED: b_test.py, a_test.py")

    def test_red_beside_the_others_and_green_alone_is_a_warning(self):
        seen = []
        def run(name):
            seen.append(name)
            return result(name, returncode=1 if seen.count(name) == 1 and name == "page_test.py" else 0)
        results, only_alone = runner.side_by_side.run_all(
            ["page_test.py", "good_test.py"], jobs=2, run=run, say=lambda line: None)
        self.assertEqual(only_alone, ["page_test.py"])
        said = []
        with mock.patch.dict(os.environ, {"GITHUB_ACTIONS": "true"}):
            self.assertTrue(runner.report(results, only_alone, wall=1.0, jobs=2, say=said.append))
        warned = [line for line in said if line.startswith("::warning::")]
        self.assertEqual(len(warned), 1)
        self.assertIn("page_test.py failed beside the other test scripts and passed by itself", warned[0])

    def test_a_slow_script_that_does_not_start_first_is_named(self):
        """`lean_page_test.py` took 100 s from the day a test was added to it, started
        in the middle of the run, and nothing said so."""
        long = runner.SLOW_SECONDS
        slow, known, quick = result("new_page_test.py"), result(runner.START_FIRST[0]), result("quick_test.py")
        slow.seconds, known.seconds, quick.seconds = long, 3 * long, long - 1
        said = []
        with mock.patch.dict(os.environ, {"GITHUB_ACTIONS": "true"}):
            self.assertTrue(runner.report([slow, known, quick], [], wall=1.0, jobs=2, say=said.append))
        warned = [line for line in said if line.startswith("::warning::")]
        self.assertEqual(len(warned), 1, said)
        self.assertIn("new_page_test.py took 60 s", warned[0])
        self.assertEqual(said[-1], "OK")

    def test_a_passing_script_is_never_run_twice(self):
        calls = []
        def run(name):
            calls.append(name)
            return result(name)
        runner.side_by_side.run_all(["a_test.py", "b_test.py"], jobs=2, run=run, say=lambda line: None)
        self.assertEqual(sorted(calls), ["a_test.py", "b_test.py"])

    def test_a_warning_from_a_passing_script_reaches_the_workflow(self):
        """`battle_page_test.py` lets a pull request through a fault that is
        on `main` and says so with a `::warning` line."""
        ok = result("battle_page_test.py")
        ok.output = "noise\n::warning::main is broken: the README\nmore noise\n"
        said = []
        self.assertTrue(runner.report([ok], [], wall=1.0, jobs=1, say=said.append))
        self.assertIn("::warning::main is broken: the README", said)
        self.assertNotIn("noise", said)


class WhichScripts(Fixture):
    NAMES = ["debugger_test.py", "elo_page_test.py", "elo_table_test.py", "test_serve.py"]

    def test_no_argument_is_everything(self):
        self.assertEqual(runner.select(self.NAMES, []), self.NAMES)

    def test_names_globs_and_paths_all_work(self):
        self.assertEqual(runner.select(self.NAMES, ["debugger_test"]), ["debugger_test.py"])
        self.assertEqual(runner.select(self.NAMES, ["elo_*"]), ["elo_page_test.py", "elo_table_test.py"])
        self.assertEqual(runner.select(self.NAMES, ["beta/test_serve.py", "elo_*", "test_serve"]),
                         ["test_serve.py", "elo_page_test.py", "elo_table_test.py"])

    def test_a_name_that_matches_nothing_is_an_error_not_an_empty_pass(self):
        with self.assertRaises(SystemExit) as stopped:
            runner.select(self.NAMES, ["nothing_test.py"])
        self.assertIn("no test script in beta/ matches", str(stopped.exception))

    def test_list_names_them_and_runs_nothing(self):
        beta = tree(self.root, {"a_test.py": PLAIN_FAILING, "test_b.py": PASSING})
        code, said = self.run_main(beta, "--list")
        self.assertEqual(code, 0)
        self.assertEqual(said.split(), ["a_test.py", "test_b.py"])


class WhatAChangeCanReach(Fixture):
    """A pull request runs the scripts it can change the verdict of."""

    READS = {"charts_test.py": ["data/civs.json", "docs/screens/"], "plain_test.py": []}

    def ran(self, *changed: str | None, args=(), reads=READS) -> list[str]:
        """The scripts that ran when a pull request changes `changed`; with
        `None`, when nobody says what changed."""
        beta = self.root / "beta"
        beta.mkdir(exist_ok=True)
        for name in ("charts_test.py", "plain_test.py", "new_test.py"):
            (beta / name).write_text(f"open('{name}.ran', 'w').close()\n", encoding="utf-8")
            (beta / f"{name}.ran").unlink(missing_ok=True)
        (beta / runner.READS).unlink(missing_ok=True)
        if reads is not None:
            (beta / runner.READS).write_text(json.dumps(reads), encoding="utf-8")
        listed = self.root / "changed"
        listed.write_text("".join(f"{path}\n" for path in changed if path), encoding="utf-8")
        environment = {} if None in changed else {"CIVVIS_CHANGED_PATHS": str(listed)}
        kept = {key: value for key, value in os.environ.items() if key != "CIVVIS_CHANGED_PATHS"}
        with mock.patch.dict(os.environ, {**kept, **environment}, clear=True):
            code, self.said = self.run_main(beta, *args)
        self.assertEqual(code, 0, self.said)
        return sorted(path.name[:-len("_test.py.ran")] for path in beta.glob("*.ran"))

    def test_a_change_to_the_engine_leaves_out_what_does_not_open_it(self):
        self.assertEqual(self.ran("src/game.rs", "docs/FIDELITY.md"), ["new"])
        self.assertIn("2 of 3 scripts stand down", self.said)

    def test_a_script_runs_when_a_file_it_opens_changes(self):
        self.assertEqual(self.ran("src/game.rs", "data/civs.json"), ["charts", "new"])
        self.assertEqual(self.ran("docs/screens/a-new-one.json"), ["charts", "new"])
        self.assertEqual(self.ran("data/civs.json.bak"), ["new"])

    def test_every_script_runs_when_the_site_or_a_workflow_changes(self):
        for path in ("beta/general.html", "web/app.js", ".github/workflows/tests.yml"):
            with self.subTest(path=path):
                self.assertEqual(self.ran("src/game.rs", path), ["charts", "new", "plain"])

    def test_every_script_runs_when_nobody_says_what_changed(self):
        self.assertEqual(self.ran(None), ["charts", "new", "plain"])
        self.assertEqual(self.ran(), ["charts", "new", "plain"])  # a list with nothing in it
        self.assertEqual(self.ran("src/game.rs", reads=None), ["charts", "new", "plain"])

    def test_a_change_that_reaches_no_script_passes(self):
        reads = dict.fromkeys(("charts_test.py", "new_test.py", "plain_test.py"), [])
        self.assertEqual(self.ran("src/game.rs", reads=reads), [])

    def test_a_script_asked_for_by_name_runs(self):
        self.assertEqual(self.ran("src/game.rs", args=("plain_test",)), ["plain"])

    def test_a_push_to_main_is_told_nothing_that_would_leave_one_out(self):
        """`main` has a list of its own under another name, and running every
        script there is what makes leaving some out of a pull request safe."""
        with mock.patch.dict(os.environ, {"CIVVIS_PUSHED_PATHS": __file__}):
            self.assertEqual(self.ran(None), ["charts", "new", "plain"])

    def test_what_is_recorded_is_of_scripts_there_are(self):
        reads = json.loads((runner.BETA / runner.READS).read_text(encoding="utf-8"))
        self.assertEqual(sorted(set(reads) - set(runner.test_scripts())), [])
        self.assertEqual(sorted(reads), list(reads))
        for name, places in reads.items():
            with self.subTest(script=name):
                self.assertEqual(places, sorted(set(places)))
                self.assertFalse([place for place in places if place.startswith(("/", ".")) or place.startswith(runner.THE_SITE)])


class HowManyAtATime(unittest.TestCase):
    def test_no_more_than_the_number_that_was_measured(self):
        self.assertEqual(runner.scripts_at_a_time(4), runner.JOBS_AT_MOST)
        self.assertEqual(runner.scripts_at_a_time(64), runner.JOBS_AT_MOST)

    def test_no_more_than_the_cores_there_are(self):
        self.assertEqual(runner.scripts_at_a_time(2), min(2, runner.JOBS_AT_MOST))
        self.assertEqual(runner.scripts_at_a_time(1), 1)

    def test_a_machine_that_cannot_count_its_cores_runs_one(self):
        self.assertEqual(runner.scripts_at_a_time(None), 1)
        self.assertEqual(runner.scripts_at_a_time(0), 1)

    def test_a_run_given_no_number_uses_it_and_a_number_given_is_used(self):
        for args, expected in (([], runner.scripts_at_a_time(os.cpu_count())), (["--jobs", "7"], 7)):
            with self.subTest(args=args), \
                    mock.patch.object(runner, "test_scripts", return_value=["a_test.py"]), \
                    mock.patch.object(runner.side_by_side, "run_all",
                                      return_value=([result("a_test.py")], [])) as run_all, \
                    mock.patch.object(runner, "run_one", return_value=result("a_test.py")) as run_one, \
                    contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(runner.main(args), 0)
                self.assertEqual(run_all.call_args.kwargs["jobs"], expected)
                self.assertEqual(run_all.call_args.args[0], ["a_test.py"])
                run_all.call_args.kwargs["run"]("a_test.py")
                run_one.assert_called_once_with("a_test.py", beta=runner.BETA)


class WhatItSays(Fixture):
    """`--said`: what failed, for the gate when it runs these itself."""

    def test_the_scripts_that_failed_are_written_when_all_have_run(self):
        said = self.root / "said.json"
        beta = tree(self.root, {"a_test.py": "raise SystemExit(1)\n", "b_test.py": "print('Ran 1 test')\n"})
        self.assertEqual(self.run_main(beta, "--said", str(said))[0], 1)
        self.assertEqual(json.loads(said.read_text()), {"failed": ["a_test.py"]})
        self.assertEqual(self.run_main(beta, "b_test.py", "--said", str(said))[0], 0)
        self.assertEqual(json.loads(said.read_text()), {"failed": []})

    def test_a_run_that_found_nothing_to_run_says_nothing(self):
        said = self.root / "said.json"
        self.assertEqual(self.run_main(tree(self.root, {}), "--said", str(said))[0], 1)
        self.assertFalse(said.exists())


class TheWorkflowRunsIt(unittest.TestCase):
    def test_the_step_runs_the_runner_with_nothing_narrowing_it(self):
        lines = script_lines(step())
        self.assertEqual(lines, ["shell: bash", 'run: python3 beta/run_tests.py --said "$RUNNER_TEMP/site-said.json"'])

    def test_the_loop_is_gone_and_no_other_step_runs_a_script_by_name(self):
        job = WORKFLOW.split("\n  published-build:\n", 1)[1].split("\n  control-mod:\n", 1)[0]
        job += CHECKS
        ran = [line for line in script_lines(job) if re.search(r"\bpython3\b", line)]
        self.assertNotIn("for script in", job)
        self.assertEqual([line for line in ran if "_test.py" in line or "test_" in line], [])
        self.assertEqual(sum("beta/run_tests.py" in line for line in ran), 1)

    def test_a_hung_script_is_named_before_the_job_is_cut_off(self):
        """It is stopped, then run once more by itself. Both waits and the
        rest of the job have to fit in the time the job is given, or the run
        ends with no word about which script it was."""
        job = WORKFLOW.split("\n  published-build:\n", 1)[1].split("\n  control-mod:\n", 1)[0]
        given = int(re.search(r"(?m)^    timeout-minutes: (\d+)$", job).group(1)) * 60
        self.assertLessEqual(2 * runner.SCRIPT_SECONDS + 180, given)
        # And no shorter than twice the longest script takes on the runner.
        self.assertGreaterEqual(runner.SCRIPT_SECONDS, 2 * 234)
        import inspect
        self.assertIs(inspect.signature(runner.run_one).parameters["timeout"].default,
                      runner.SCRIPT_SECONDS)

    def test_the_step_is_still_told_what_the_pull_request_changes(self):
        """The runner hands its environment on, and the step before this one
        writes the list there (`beta/changed_paths_test.py` holds its place)."""
        self.assertLess(CHECKS.index('echo "CIVVIS_CHANGED_PATHS='),
                        CHECKS.index("- name: The publish pipeline's own tests\n"))


if __name__ == "__main__":
    unittest.main()
