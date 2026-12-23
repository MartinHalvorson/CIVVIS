#!/usr/bin/env python3
"""When `debugger_test.py` stands down, and that it never does so wrongly.

It drives a browser for two minutes, so a pull request that changes nothing it
runs on leaves it out. That is safe while the list of what it runs on is whole.
"""

from __future__ import annotations

import ast
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest

import changed_paths
import debugger_test

BETA = pathlib.Path(__file__).resolve().parent
SOURCE = (BETA / "debugger_test.py").read_text(encoding="utf-8")


def imports(name: str) -> set[str]:
    """The scripts of `beta/` that one of them imports."""
    tree, found = ast.parse((BETA / name).read_text(encoding="utf-8")), set()
    for node in ast.walk(tree):
        names = [one.name for one in node.names] if isinstance(node, ast.Import) else [node.module] if isinstance(node, ast.ImportFrom) else []
        found |= {f"{one}.py" for one in names if one and (BETA / f"{one}.py").is_file()}
    return found


class Inputs(unittest.TestCase):
    def run_with(self, *paths: str) -> subprocess.CompletedProcess:
        """The script as the gate runs it on a pull request that changes
        `paths`, with no browser: going on is failing at once."""
        with tempfile.TemporaryDirectory() as folder:
            listed = pathlib.Path(folder) / "changed-paths"
            listed.write_text("".join(f"{path}\n" for path in paths), encoding="utf-8")
            return subprocess.run(
                [sys.executable, "debugger_test.py"], cwd=BETA, capture_output=True, text=True, timeout=60,
                env={**os.environ, changed_paths.ENV: str(listed), "CIVVIS_TEST_CHROME": str(pathlib.Path(folder) / "no-browser")})

    def test_the_list_is_everything_it_reads(self):
        # Scripts it imports, and what those import.
        scripts, seen = {"debugger_test.py"}, set()
        while scripts - seen:
            name = sorted(scripts - seen)[0]
            seen.add(name)
            scripts |= imports(name)
        self.assertEqual({f"beta/{name}" for name in scripts},
                         {path for path in debugger_test.INPUTS if path.startswith("beta/")})
        # A file is read through `shipped`, which refuses one not listed, and
        # the repository's folder is named nowhere else.
        read = {node.args[0].value for node in ast.walk(ast.parse(SOURCE))
                if isinstance(node, ast.Call) and getattr(node.func, "id", "") == "shipped"}
        self.assertEqual(read, {path for path in debugger_test.INPUTS if not path.startswith("beta/")})
        self.assertEqual(SOURCE.count("__file__"), 1)
        self.assertEqual(sum(isinstance(node, ast.Name) and node.id == "ROOT" for node in ast.walk(ast.parse(SOURCE))), 2)
        with self.assertRaises(AssertionError):
            debugger_test.shipped("web/index.html")
        for path in debugger_test.INPUTS:
            self.assertTrue((BETA.parent / path).is_file(), path)

    def test_it_stands_down_only_when_none_of_it_is_changed(self):
        idle = self.run_with("beta/elo.html", "src/lib.rs", "web/index.html")
        self.assertEqual((idle.returncode, idle.stdout[:8]), (0, "not run:"), idle.stderr[-400:])
        for path in debugger_test.INPUTS:
            with self.subTest(path=path):
                begun = self.run_with("beta/elo.html", path)
                self.assertNotEqual(begun.returncode, 0)
                self.assertIn("no-browser", begun.stderr)
                self.assertNotIn("not run:", begun.stdout)


if __name__ == "__main__":
    unittest.main()
