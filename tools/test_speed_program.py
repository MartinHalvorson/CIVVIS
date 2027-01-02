"""`tools/speed_program.py`: the build `paired-cost` races."""

from __future__ import annotations

import contextlib
import io
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "tools"))

import engine_change  # noqa: E402
import speed_ab  # noqa: E402
import speed_program as program  # noqa: E402

GIT = ["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"]


def the_tree() -> dict[str, str]:
    return {name: (REPO / name).read_text(encoding="utf-8") for name in program.FILES}


class TheTreeOfToday(unittest.TestCase):
    """If one of these fails, `paired-cost` still works, on the whole program
    and two minutes slower: teach the tool the tree's new shape."""

    def setUp(self):
        self.before = the_tree()
        self.after = program.rewritten(self.before)

    def test_there_is_one_thing_to_build(self):
        manifest = self.after["Cargo.toml"]
        self.assertEqual(re.findall(r"(?m)^\[\[?(?:lib|bin|test|example|bench)\]\]?$", manifest), ["[[bin]]"])
        self.assertTrue(manifest.endswith('[[bin]]\nname = "civvis"\npath = "src/lib.rs"\n'))
        for kind in ("bins", "lib", "tests", "examples", "benches"):
            self.assertIn(f"\nauto{kind} = false\n", manifest)

    def test_everything_else_of_the_manifest_is_as_it_was(self):
        """Above all the profile: a build at other settings is another race."""
        def tables(text):
            return [table.strip() for table in re.split(r"(?m)^(?=\[)", text)
                    if not program.TARGETS.match(table) and not table.startswith("[package]")]
        self.assertEqual(tables(self.after["Cargo.toml"]), tables(self.before["Cargo.toml"]))
        self.assertIn("[profile.ci]", self.after["Cargo.toml"])

    def test_the_sources_are_added_to_and_never_changed(self):
        for name in ("src/lib.rs", "src/main.rs"):
            self.assertTrue(self.after[name].startswith(self.before[name]), name)
        for name, function in program.COMMANDS.items():
            self.assertIn(f'Some("{name}") => {function}(args),', self.after["src/main.rs"])
        without_alias = dict(self.before, **{"src/lib.rs": self.before["src/lib.rs"].replace(
            "extern crate self as civvis;\n", "")})
        for candidate in (self.after["src/lib.rs"], program.rewritten(without_alias)["src/lib.rs"]):
            self.assertEqual(
                len(re.findall(r"(?m)^extern crate self as civvis;\s*$", candidate)), 1)

    def test_it_has_the_commands_the_gate_plays(self):
        played = {speed_ab.game_command(Path("civvis"), 1, dict(speed_ab.DEFAULTS, workload=workload))[1]
                  for workload in ("screen", "site")}
        self.assertEqual(played, set(program.COMMANDS))

    def test_a_change_to_it_is_measured_again(self):
        self.assertIn("tools/speed_program.py", engine_change.HARNESS)


class ATree(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        (self.root / "src").mkdir()
        self.files = the_tree()
        self.write(self.files)
        self.git("init", "-q")
        self.git("add", ".")
        self.git("commit", "-qm", "a tree")

    def git(self, *arguments):
        subprocess.run([*GIT, "-C", str(self.root), *arguments], check=True, capture_output=True)

    def write(self, files):
        for name, text in files.items():
            (self.root / name).write_text(text, encoding="utf-8")

    def held(self):
        return {name: (self.root / name).read_text(encoding="utf-8") for name in program.FILES}

    def run_tool(self, **env):
        said, wrong = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(said), contextlib.redirect_stderr(wrong), \
                mock.patch.dict(os.environ, env):
            code = program.main([str(self.root)])
        return code, said.getvalue() + wrong.getvalue()

    def test_it_writes_the_three_files(self):
        code, said = self.run_tool()
        self.assertEqual((code, said), (0, "civvis is one crate now, with simulate and site-bench\n"))
        self.assertEqual(self.held(), program.rewritten(self.files))

    def test_a_tree_it_does_not_know_is_left_whole_with_a_notice(self):
        shapes = {
            "src/main.rs": ("fn simulate_command(args: Vec<String>) {", "fn simulate_command(args: &[String]) {"),
            "src/lib.rs": ("pub mod ", "mod program;\npub mod "),
            "Cargo.toml": ("autobins = false\n", ""),
        }
        for name, (old, new) in shapes.items():
            with self.subTest(changed=name):
                self.assertIn(old, self.files[name])
                other = dict(self.files, **{name: self.files[name].replace(old, new, 1)})
                self.write(other)
                self.git("commit", "-qam", "another shape")
                code, said = self.run_tool(GITHUB_ACTIONS="true")
                self.assertEqual(code, 0)
                self.assertTrue(said.startswith("::notice::the whole program is built"), said)
                self.assertEqual(self.held(), other)
                self.write(self.files)
                self.git("commit", "-qam", "as it was")

    def test_somebodys_own_changes_are_not_written_over(self):
        mine = dict(self.files, **{"src/lib.rs": self.files["src/lib.rs"] + "// mine\n"})
        self.write(mine)
        code, said = self.run_tool()
        self.assertEqual(code, 2)
        self.assertIn("src/lib.rs changed since the commit", said)
        self.assertEqual(self.held(), mine)

    def test_run_twice_it_writes_once(self):
        self.run_tool()
        once = self.held()
        self.assertEqual(self.run_tool()[0], 2)
        self.assertEqual(self.held(), once)


if __name__ == "__main__":
    unittest.main()
