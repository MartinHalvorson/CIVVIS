"""`tools/rustc_threads.sh`: the compiler, reading the crate on every core."""

from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import textwrap
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
WRAPPER = REPO / "tools" / "rustc_threads.sh"
ACTION = REPO / ".github" / "actions" / "rust-gate-toolchain" / "action.yml"
OPTIONS = ["-Zthreads=4", "-Zallow-features="]


class Folder(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()

    def compiler(self, code: str) -> dict[str, str]:
        """An environment whose `rustc` is this shell script."""
        folder = self.root / "bin"
        folder.mkdir(exist_ok=True)
        (folder / "rustc").write_text("#!/bin/sh\n" + code, encoding="utf-8")
        (folder / "rustc").chmod(0o755)
        return dict(os.environ, PATH=f"{folder}{os.pathsep}{os.environ['PATH']}")


class TheWrapper(Folder):
    def test_it_gives_the_compiler_its_own_words_and_the_two_options(self):
        env = self.compiler('printf "%s\\n" "$RUSTC_BOOTSTRAP" "$@"\nexit 7\n')
        ran = subprocess.run([str(WRAPPER), "rustc", "--crate-name", "a b", "--cfg", 'feature="x"'], env=env,
                             capture_output=True, text=True)
        self.assertEqual(ran.stdout.splitlines(), ["1", "--crate-name", "a b", "--cfg", 'feature="x"', *OPTIONS])
        self.assertEqual(ran.returncode, 7, "cargo has to see how the compiler ended")

    @unittest.skipUnless(shutil.which("rustc"), "no Rust compiler here")
    def test_an_unstable_feature_is_still_refused(self):
        """RUSTC_BOOTSTRAP alone would let one through, and only `main` would
        have said so. The feature is one of the compiler's own, which are
        never made stable."""
        source = "#![feature(rustc_attrs)]\npub fn a() {}\n"

        def compile_(words, source, **env):
            return subprocess.run([*words, "--crate-name", "probe", "--crate-type", "lib", "--emit", "metadata",
                                   "-o", str(self.root / "probe.rmeta"), "-"],
                                  input=source, capture_output=True, text=True, env=dict(os.environ, **env))

        plain = compile_([str(WRAPPER), "rustc"], "pub fn a() {}\n")
        if "unknown unstable option" in plain.stderr:
            self.skipTest("this compiler has no such option: the gate reads the crate on one core")
        self.assertEqual(plain.returncode, 0, plain.stderr)
        self.assertEqual(compile_(["rustc"], source, RUSTC_BOOTSTRAP="1").returncode, 0, "the list is what refuses it")
        unstable = compile_([str(WRAPPER), "rustc"], source)
        self.assertNotEqual(unstable.returncode, 0)
        self.assertIn("not in the list of allowed features", unstable.stderr)


class TheStepThatTurnsItOn(Folder):
    def step(self) -> str:
        (step,) = [part for part in ACTION.read_text(encoding="utf-8").split("\n    - ")
                   if part.startswith("name: Read the crate on every core\n")]
        return step

    def run_step(self, code: str) -> tuple[str, str]:
        said = self.root / "github-env"
        said.write_text("", encoding="utf-8")
        script = textwrap.dedent(self.step().split("run: |\n", 1)[1])
        ran = subprocess.run(["bash", "--noprofile", "--norc", "-e", "-o", "pipefail", "-c", script],
                             env=dict(self.compiler(code), GITHUB_ENV=str(said), GITHUB_WORKSPACE=str(REPO),
                                      RUNNER_TEMP=str(self.root)), capture_output=True, text=True)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        return said.read_text(encoding="utf-8"), ran.stdout

    def test_a_compiler_that_takes_the_options_is_given_them(self):
        env, said = self.run_step("exit 0\n")
        self.assertEqual(env, f"RUSTC_WORKSPACE_WRAPPER={WRAPPER}\n")
        self.assertNotIn("::notice", said)

    def test_one_that_does_not_compiles_as_before_and_the_job_goes_on(self):
        env, said = self.run_step('echo "error: unknown unstable option: threads" >&2\nexit 1\n')
        self.assertEqual(env, "")
        self.assertIn("::notice title=One compiler thread::", said)

    def test_only_a_pull_request_has_it_and_after_the_compiler_is_installed(self):
        """`main` compiles as what ships is compiled, so a difference between
        the two ways would be found there."""
        self.assertIn("\n      if: github.event_name == 'pull_request'\n", self.step())
        action = ACTION.read_text(encoding="utf-8")
        self.assertLess(action.index("uses: dtolnay/rust-toolchain@stable"),
                        action.index("name: Read the crate on every core"))
        for workflow in (REPO / ".github").rglob("*.yml"):
            if workflow != ACTION:
                self.assertNotIn("rustc_threads", workflow.read_text(encoding="utf-8"), workflow.name)


if __name__ == "__main__":
    unittest.main()
