"""Independent interpreters and failure reporting for control-mod."""

import io
import shutil
import subprocess
import tempfile
import threading
import unittest
from pathlib import Path
from unittest.mock import patch

import run_mod_tests as runner


class ModTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.mod = Path(directory.name)
        self.out = io.BytesIO()

    def test_no_tests_fails(self):
        self.assertEqual(runner.run([], self.out, 2), 1)
        self.assertIn(b"no mod tests discovered", self.out.getvalue())

    def test_cli_can_limit_the_suite_to_one_interpreter(self):
        with patch.object(runner, "run", return_value=1) as run:
            self.assertEqual(runner.main(["--jobs", "1", "a_test.lua", "b_test.lua"], self.out), 1)
        run.assert_called_once_with([Path("a_test.lua"), Path("b_test.lua")], self.out, 1)

    def test_runs_the_resolved_interpreter_with_lua_directory_separators(self):
        exe = "C:/Lua tools/lua5.1.exe"
        with patch.object(shutil, "which", return_value=exe), patch.object(subprocess, "run") as launch:
            runner.run_test(Path("mod files") / "seat_test.lua")
        self.assertEqual(launch.call_args.args[0], [exe, "mod files/seat_test.lua"])

    def test_two_tests_can_run_together_and_keep_their_output_in_order(self):
        paths = [self.mod / name for name in ("b_test.lua", "a_test.lua")]
        both = threading.Barrier(2, timeout=10)

        def check(path):
            both.wait()
            return subprocess.CompletedProcess([path], 0, stdout=path.name.encode())

        with patch.object(runner, "run_test", check):
            self.assertEqual(runner.run(paths, self.out, 2), 0)
        self.assertEqual(self.out.getvalue(), b"".join(
            f"== {path}\n{path.name}\n".encode() for path in paths
        ))

    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_failure_list_includes_later_tests_and_preserves_binary_output(self):
        (self.mod / "a_test.lua").write_text('io.write(string.char(255)) os.exit(1)')
        (self.mod / "b_test.lua").write_text('assert(_VERSION == "Lua 5.1") print("ran b")')
        (self.mod / "c_test.lua").write_text('error("ran c")')
        (self.mod / "d_test.lua").write_text('print("finished")')
        self.assertEqual(runner.run(sorted(self.mod.glob("*_test.lua")), self.out, 2), 1)
        log = self.out.getvalue()
        self.assertIn(b"\xff\n", log)
        self.assertIn(b"ran b", log.splitlines())
        self.assertIn(b"ran c", log)
        self.assertTrue(log.endswith(b"\n"))
        self.assertEqual(log.splitlines()[-2:], [
            b"finished", b"::error title=mod tests failed::a_test.lua c_test.lua",
        ])
