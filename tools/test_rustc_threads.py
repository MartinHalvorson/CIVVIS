"""`tools/rustc_threads.sh`: the compiler, reading the crate on every core and
building the unit tests with a short list of LLVM's passes."""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import tempfile
import textwrap
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
WRAPPER = REPO / "tools" / "rustc_threads.sh"
ACTION = REPO / ".github" / "actions" / "rustc-on-every-core" / "action.yml"
TOOLCHAIN = REPO / ".github" / "actions" / "rust-gate-toolchain" / "action.yml"
WORKFLOWS = REPO / ".github" / "workflows"
USED = "- uses: ./.github/actions/rustc-on-every-core\n"
OPTIONS = ["-Zthreads=4", "-Zallow-features="]
SHORT = ["-Cno-prepopulate-passes",
         "-Cpasses=cgscc(devirt<1>(inline,function(sroa,early-cse,simplifycfg,"
         "instcombine<no-verify-fixpoint>))),globaldce"]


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
        env = dict(os.environ, PATH=f"{folder}{os.pathsep}{os.environ['PATH']}")
        env.pop("RUSTC_WRAPPER", None)
        env.pop("CIVVIS_SHORT_PASSES", None)
        return env


class TheWrapper(Folder):
    def test_it_gives_the_compiler_its_own_words_and_the_two_options(self):
        env = self.compiler('printf "%s\\n" "$RUSTC_BOOTSTRAP" "$@"\nexit 7\n')
        ran = subprocess.run([str(WRAPPER), "rustc", "--crate-name", "a b", "--cfg", 'feature="x"'], env=env,
                             capture_output=True, text=True)
        self.assertEqual(ran.stdout.splitlines(), ["1", "--crate-name", "a b", "--cfg", 'feature="x"', *OPTIONS])
        self.assertEqual(ran.returncode, 7, "cargo has to see how the compiler ended")

    def test_the_short_list_goes_with_opt_level_1_where_it_was_asked_for(self):
        """The unit tests are the one build at that level. At 0 the passes
        would be run for nothing (LLVM leaves such functions alone), and a
        build at 3 is measured or shipped."""
        env = self.compiler('printf "%s\n" "$@"\n')
        for asked, level, added in (("1", "1", SHORT), ("1", "0", []), ("1", "3", []), ("", "1", []), (None, "1", [])):
            with self.subTest(asked=asked, level=level):
                words = ["--crate-name", "civvis", "-C", f"opt-level={level}", "--test"]
                ran = subprocess.run([str(WRAPPER), "rustc", *words], capture_output=True, text=True, check=True,
                                     env=env if asked is None else dict(env, CIVVIS_SHORT_PASSES=asked))
                self.assertEqual(ran.stdout.splitlines(), [*words, *added, *OPTIONS])

    @unittest.skipUnless(shutil.which("rustc"), "no Rust compiler here")
    def test_a_program_built_with_the_short_list_does_what_it_says(self):
        """The list is in LLVM's own words, and this is a compiler to say them to."""
        source = ("fn main() { let v: Vec<u64> = (0..1000).collect(); "
                  "println!(\"{}\", v.iter().filter(|x| **x % 3 == 0).map(|x| x * 2).sum::<u64>()); }\n")
        env = {k: v for k, v in os.environ.items() if k != "RUSTC_WRAPPER"}
        program = self.root / "program"
        built = subprocess.run([str(WRAPPER), "rustc", "--crate-name", "program", "-C", "opt-level=1", "-o",
                                str(program), "-"], input=source, capture_output=True, text=True,
                               env=dict(env, CIVVIS_SHORT_PASSES="1"))
        if "unknown unstable option" in built.stderr or "pass name" in built.stderr:
            self.skipTest("this compiler does not take the options, and the gate goes without them")
        self.assertEqual(built.returncode, 0, built.stderr)
        self.assertEqual(subprocess.run([str(program)], capture_output=True, text=True, check=True).stdout, "333666\n")

    def test_for_clippy_the_dependencies_are_compiled_as_they_are(self):
        """There it is RUSTC_WRAPPER, which cargo runs for every crate:
        `WRAPPER .../clippy-driver rustc ...` for ours, `WRAPPER rustc ...`
        for the others."""
        env = dict(self.compiler('printf "%s\\n" "bootstrap=$RUSTC_BOOTSTRAP" "$@"\n'), RUSTC_WRAPPER=str(WRAPPER))
        env.pop("RUSTC_BOOTSTRAP", None)
        shutil.copy(self.root / "bin" / "rustc", self.root / "bin" / "clippy-driver")

        def words(*command):
            return subprocess.run([str(WRAPPER), *command], env=env, capture_output=True, text=True,
                                  check=True).stdout.splitlines()

        self.assertEqual(words("rustc", "--crate-name", "serde"), ["bootstrap=", "--crate-name", "serde"])
        self.assertEqual(words(str(self.root / "bin" / "clippy-driver"), "rustc", "--crate-name", "civvis"),
                         ["bootstrap=1", "rustc", "--crate-name", "civvis", *OPTIONS])

    @unittest.skipUnless(shutil.which("rustc"), "no Rust compiler here")
    def test_an_unstable_feature_is_still_refused(self):
        """RUSTC_BOOTSTRAP alone would let one through, and only `main` would
        have said so. The feature is one of the compiler's own, which are
        never made stable."""
        source = "#![feature(rustc_attrs)]\npub fn a() {}\n"

        def compile_(words, source, **env):
            return subprocess.run([*words, "--crate-name", "probe", "--crate-type", "lib", "--emit", "metadata",
                                   "-o", str(self.root / "probe.rmeta"), "-"],
                                  input=source, capture_output=True, text=True,
                                  env={**{k: v for k, v in os.environ.items() if k != "RUSTC_WRAPPER"}, **env})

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
        (step,) = ACTION.read_text(encoding="utf-8").split("\n    - ")[1:]
        return step

    def run_step(self, code: str, variable: str = "RUSTC_WORKSPACE_WRAPPER") -> tuple[str, str]:
        said = self.root / "github-env"
        said.write_text("", encoding="utf-8")
        script = textwrap.dedent(self.step().split("run: |\n", 1)[1])
        ran = subprocess.run(["bash", "--noprofile", "--norc", "-e", "-o", "pipefail", "-c", script],
                             env=dict(self.compiler(code), GITHUB_ENV=str(said), GITHUB_WORKSPACE=str(REPO),
                                      RUNNER_TEMP=str(self.root), VARIABLE=variable), capture_output=True, text=True)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        return said.read_text(encoding="utf-8"), ran.stdout

    def test_a_compiler_that_takes_the_options_is_given_them(self):
        env, said = self.run_step("exit 0\n")
        self.assertEqual(env, f"RUSTC_WORKSPACE_WRAPPER={WRAPPER}\nCIVVIS_SHORT_PASSES=1\n")
        self.assertNotIn("::notice", said)
        self.assertEqual(self.run_step("exit 0\n", "RUSTC_WRAPPER")[0],
                         f"RUSTC_WRAPPER={WRAPPER}\nCIVVIS_SHORT_PASSES=1\n")

    def test_one_that_refuses_only_the_short_list_still_reads_on_every_core(self):
        env, said = self.run_step('case "$*" in *-Cpasses=*) echo "rustc-LLVM ERROR: unknown pass name" >&2; exit 1 ;; esac\n')
        self.assertEqual(env, f"RUSTC_WORKSPACE_WRAPPER={WRAPPER}\n")
        self.assertIn("::notice title=Every LLVM pass::", said)

    def test_one_that_does_not_compiles_as_before_and_the_job_goes_on(self):
        env, said = self.run_step('echo "error: unknown unstable option: threads" >&2\nexit 1\n')
        self.assertEqual(env, "")
        self.assertIn("::notice title=One compiler thread::", said)

    @unittest.skipUnless(shutil.which("rustc"), "no Rust compiler here")
    def test_the_crates_it_tries_are_ones_a_compiler_takes(self):
        """With the compiler of this machine: a mistake in the crate itself
        would read as a refusal, on every run and for good."""
        env, said = self.run_step(f'exec {shutil.which("rustc")} "$@"\n')
        if "title=One compiler thread" in said or "title=Every LLVM pass" in said:
            tried = subprocess.run(["rustc", "-Copt-level=1", "--crate-type", "lib", "--emit", "obj", "-o",
                                    str(self.root / "plain.o"), "-"], capture_output=True, text=True,
                                   input=re.search(r"echo '(pub fn .*)' \|", self.step())[1])
            self.assertEqual(tried.returncode, 0, tried.stderr)
            self.skipTest("this compiler does not take the options")
        self.assertIn("CIVVIS_SHORT_PASSES=1\n", env)

    def test_only_a_pull_request_has_it(self):
        """`main` compiles as what ships is compiled, so a difference between
        the two ways would be found there."""
        self.assertIn("\n      if: github.event_name == 'pull_request'\n", self.step())
        self.assertIn("\n        VARIABLE: ${{ inputs.variable }}\n", self.step())
        self.assertIn("\n    default: RUSTC_WORKSPACE_WRAPPER\n", ACTION.read_text(encoding="utf-8"))

    def test_who_asks_for_it_and_after_installing_the_compiler(self):
        users = {path: path.read_text(encoding="utf-8") for path in (REPO / ".github").rglob("*.yml")}
        users = {path: text for path, text in users.items() if USED in text}
        self.assertEqual(set(users), {TOOLCHAIN, WORKFLOWS / "tests.yml", WORKFLOWS / "quality.yml"})
        for path, text in users.items():
            with self.subTest(file=path.name):
                before, after = text.split(USED)
                self.assertIn("uses: dtolnay/rust-toolchain@stable", before)
                # `paired-cost` compares two programs by speed, and gains 10 s
                # in 141 (#9482): it is left as it is.
                self.assertEqual(after.startswith("        with:\n          variable: RUSTC_WRAPPER\n"),
                                 path.name == "quality.yml")
        before, after = users[WORKFLOWS / "tests.yml"].split(USED)
        self.assertIn("\n  published-build:\n", before)
        self.assertIn("run: cargo check --lib --locked --target wasm32-unknown-unknown\n", after)
        self.assertIn("\n          CARGO_INCREMENTAL: 0\n", users[WORKFLOWS / "quality.yml"].split(USED)[1])


if __name__ == "__main__":
    unittest.main()
