#!/usr/bin/env python3
"""A revision's engine is built once: `tools/engine_cache.py`, the lines of
`beta/publish.sh` that call it, and the steps of the publish job that carry
what it keeps from one run to the next."""

from __future__ import annotations

import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import engine_cache

ROOT = Path(__file__).resolve().parent.parent
TOOL = ROOT / "tools" / "engine_cache.py"
PUBLISH = ROOT / "beta" / "publish.sh"
WORKFLOW = ROOT / ".github" / "workflows" / "to-test-auto-30.yml"

#: No command here takes a second.
PATIENCE = 60

RUSTC = "rustc 1.99.1 (abcdef012 2026-11-01)\nbinary: rustc\ncommit-hash: abcdef0123\nhost: x86_64-unknown-linux-gnu\nrelease: 1.99.1\nLLVM version: 21.1.0\n"
CARGO = "cargo 1.99.1 (fedcba987 2026-10-20)\n"


class Fixture(unittest.TestCase):
    """A tree at a revision, a compiler that says who it is, and a build
    command that writes an engine and counts how often it ran."""

    def setUp(self):
        self.scratch = Path(tempfile.mkdtemp(prefix="civvis-engine-cache-"))
        self.addCleanup(shutil.rmtree, self.scratch, ignore_errors=True)
        self.bin = self.scratch / "bin"
        self.bin.mkdir()
        self.says("rustc", RUSTC)
        self.says("cargo", CARGO)
        self.env = {
            "PATH": os.pathsep.join([str(self.bin), os.environ["PATH"]]),
            "HOME": str(self.scratch),
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_AUTHOR_NAME": "engine cache test", "GIT_AUTHOR_EMAIL": "engine@example.invalid",
            "GIT_COMMITTER_NAME": "engine cache test", "GIT_COMMITTER_EMAIL": "engine@example.invalid",
        }
        self.tree = self.scratch / "tree"
        self.git("init", "--quiet", str(self.tree), cwd=self.scratch)
        self.write({".gitignore": "/target\n", "Cargo.toml": "[package]\n", "src/lib.rs": "pub fn turn() {}\n",
                    "src/genes.rs": "pub const ON: bool = true;\n"})
        self.commit = self.committed("a revision")
        self.cache = self.scratch / "kept"
        self.built = self.scratch / "out" / "civvis.wasm"
        self.count = self.scratch / "builds"
        # The build: an engine made of the source it is given, and a mark for each run.
        self.script("build", f'''#!/bin/sh
echo "Compiling civvis"
echo run >> "{self.count}"
mkdir -p "{self.built.parent}"
{{ printf '\\000asm'; cat src/lib.rs src/genes.rs; printf '%s' "$CIVVIS_COMMIT"; }} > "{self.built}"
''')
        self.command = ["build", "--release", "--", "-C", "llvm-args=-inline-threshold=3000"]

    # --- the fixture's hands ---------------------------------------------

    def git(self, *args, cwd=None):
        ran = subprocess.run(["git", *args], cwd=cwd or self.tree, capture_output=True, text=True, env=self.env,
                             timeout=PATIENCE)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        return ran.stdout.strip()

    def write(self, files: dict):
        for path, text in files.items():
            (self.tree / path).parent.mkdir(parents=True, exist_ok=True)
            (self.tree / path).write_text(text)

    def committed(self, message: str) -> str:
        self.git("add", "--all")
        self.git("commit", "--quiet", "-m", message)
        return self.git("rev-parse", "HEAD")

    def script(self, name: str, text: str):
        path = self.bin / name
        path.write_text(text)
        path.chmod(path.stat().st_mode | stat.S_IXUSR)

    def says(self, name: str, text: str):
        self.script(name, f"#!/bin/sh\ncat <<'SAID'\n{text}SAID\n")

    def key(self, **more):
        return engine_cache.build_key(more.pop("tree", self.tree), more.pop("commit", self.commit),
                                      more.pop("command", self.command), {**self.env, **more})

    def builds(self) -> int:
        return len(self.count.read_text().splitlines()) if self.count.exists() else 0

    def run_tool(self, *, command=None, env=None, commit=None):
        argv = [sys.executable, str(TOOL), "--tree", str(self.tree), "--commit", commit or self.commit,
                "--cache", str(self.cache), "--built", str(self.built), "--", *(self.command if command is None else command)]
        return subprocess.run(argv, capture_output=True, text=True, env={**self.env, **(env or {})},
                              cwd=self.scratch, timeout=PATIENCE)


class TheKey(Fixture):
    def test_the_same_build_has_the_same_key_wherever_its_output_goes(self):
        key = self.key()
        self.assertRegex(key, r"^[0-9a-f]{64}$")
        self.assertEqual(self.key(), key)
        for name, value in (("CARGO_TARGET_DIR", "/somewhere/else"), ("CARGO_BUILD_TARGET_DIR", "/elsewhere"),
                            ("CARGO_BUILD_JOBS", "2"), ("HOME", "/another/home"), ("TERM", "dumb"),
                            ("CIVVIS_OPENINGS", "1"), ("RUNNER_TEMP", "/tmp/x")):
            with self.subTest(env=name):
                self.assertEqual(self.key(**{name: value}), key)
        # What git ignores is a build's own output, and a file's hour is not its content.
        (self.tree / "target").mkdir()
        (self.tree / "target" / "anything").write_text("left by a build")
        os.utime(self.tree / "src" / "lib.rs", (1, 1))
        self.assertEqual(self.key(), key)
        # The same tree somewhere else.
        copy = self.scratch / "elsewhere"
        self.git("worktree", "add", "--quiet", "--detach", str(copy), self.commit)
        self.assertEqual(self.key(tree=copy), key)

    def test_every_edit_to_the_tree_is_another_build(self):
        first = self.key()
        keys = {first}

        def another(why):
            key = self.key()
            self.assertIsNotNone(key, why)
            self.assertNotIn(key, keys, why)
            keys.add(key)

        self.write({"src/genes.rs": "pub const ON: bool = false;\n"})
        another("a gene read as false")
        self.write({"src/lib.rs": "pub fn turn() { }\n"})
        another("a second file edited")
        self.write({"src/new.rs": "// a file git has never seen\n"})
        another("a file git does not track")
        self.write({"src/new.rs": "// the same file, other content\n"})
        another("that file's content")
        (self.tree / "src" / "new.rs").rename(self.tree / "src" / "renamed.rs")
        another("that file's name")
        (self.tree / "Cargo.toml").unlink()
        another("a tracked file gone")
        self.write({"build.rs": "fn main() {}\n"})
        self.git("add", "build.rs")
        another("a file added to the index and not committed")
        self.write({"src/lib.rs": "pub fn turn() { /* staged */ }\n"})
        self.git("add", "src/lib.rs")
        another("an edit that is staged")
        self.git("reset", "--quiet")
        # And back at the revision, it is the first build again.
        (self.tree / "src" / "renamed.rs").unlink()
        (self.tree / "build.rs").unlink()
        self.git("checkout", "--quiet", "--", ".")
        self.assertEqual(self.key(), first)

    def test_the_revision_the_compiler_the_command_and_its_environment_are_each_part_of_it(self):
        key = self.key()
        keys = {key}

        def another(why, **more):
            other = self.key(**more)
            self.assertIsNotNone(other, why)
            self.assertNotIn(other, keys, why)
            keys.add(other)

        named = ("CIVVIS_COMMIT", "CIVVIS_COMMIT_TIME", "CIVVIS_BUILT_AT", "CIVVIS_RELEASE", "RUSTFLAGS",
                 "CARGO_ENCODED_RUSTFLAGS", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER", "RUSTC_BOOTSTRAP", "RUSTUP_TOOLCHAIN", "CARGO_INCREMENTAL")
        self.assertEqual(set(engine_cache.BUILD_ENV), {*named, "RUSTC"})     # RUSTC names the compiler; below
        for name in (*named, "CARGO_PROFILE_RELEASE_LTO", "CARGO_PROFILE_RELEASE_OPT_LEVEL",
                     "CARGO_BUILD_RUSTFLAGS", "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS"):
            another(name, **{name: "1"})
            another(f"{name}, another value", **{name: "2"})
        another("a word of the command", command=[*self.command[:-1], "llvm-args=-inline-threshold=250"])
        another("a word more", command=[*self.command, "-C", "opt-level=s"])
        another("the same letters as other words", command=["build", "--release --", "-C", "llvm-args=-inline-threshold=3000"])
        another("the words in another order", command=[self.command[1], self.command[0], *self.command[2:]])
        self.says("rustc", RUSTC.replace("LLVM version: 21.1.0", "LLVM version: 21.1.1"))
        another("the compiler's LLVM")
        self.says("rustc", RUSTC.replace("abcdef0123", "0123abcdef"))
        another("the commit the compiler was built from")
        self.says("cargo", CARGO.replace("1.99.1", "1.99.2"))
        another("cargo")
        self.script("other-rustc", "#!/bin/sh\necho 'rustc 2.0.0-nightly'\n")
        another("the compiler RUSTC names", RUSTC=str(self.bin / "other-rustc"))
        # Another revision with the same files in it is another build: the engine carries its revision.
        self.says("rustc", RUSTC)
        self.says("cargo", CARGO)
        self.assertEqual(self.key(), key)
        self.git("commit", "--quiet", "--allow-empty", "-m", "the same tree, another revision")
        another("the revision", commit=self.git("rev-parse", "HEAD"))

    def test_what_cannot_be_read_is_no_key(self):
        self.assertIsNotNone(self.key())
        self.assertIsNone(self.key(commit=""))
        self.assertIsNone(self.key(command=[]))
        self.assertIsNone(self.key(commit="0" * 40), "a tree that is not at the revision named")
        self.assertIsNone(self.key(commit=self.commit[:12]), "a revision not named in full")
        self.assertIsNone(self.key(tree=self.scratch / "nothing here"))
        plain = self.scratch / "no repository"
        plain.mkdir()
        self.assertIsNone(self.key(tree=plain))
        self.assertIsNone(self.key(RUSTC=str(self.bin / "no such compiler")))
        for name in ("rustc", "cargo"):
            with self.subTest(fails=name):
                text = (self.bin / name).read_text()
                self.script(name, "#!/bin/sh\necho 'cannot say'\nexit 1\n")
                self.assertIsNone(self.key())
                self.script(name, "#!/bin/sh\nexit 0\n")              # says nothing
                self.assertIsNone(self.key())
                (self.bin / name).unlink()
                lonely = {"PATH": os.pathsep.join([str(self.bin), "/usr/bin", "/bin"])}
                if shutil.which(name, path=lonely["PATH"]) is None:
                    self.assertIsNone(self.key(**lonely))
                self.script(name, text)
        self.assertIsNotNone(self.key())

    def test_the_names_that_say_where_and_not_what_are_the_only_ones_left_out(self):
        env = {"CARGO_TARGET_DIR": "a", "CARGO_BUILD_TARGET_DIR": "b", "CARGO_BUILD_JOBS": "3",
               "CARGO_BUILD_RUSTFLAGS": "-C x", "CARGO_PROFILE_RELEASE_LTO": "fat", "RUSTFLAGS": "-C y",
               "CARGO_HOME": "/h", "CIVVIS_COMMIT": "c", "PATH": "/p", "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_LINKER": "l"}
        self.assertEqual(engine_cache.build_env(env), [
            ("CARGO_BUILD_RUSTFLAGS", "-C x"), ("CARGO_PROFILE_RELEASE_LTO", "fat"),
            ("CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_LINKER", "l"), ("CIVVIS_COMMIT", "c"), ("RUSTFLAGS", "-C y")])
        # What `src/` is stamped with at compile time is all in the list.
        stamped = set()
        for source in (ROOT / "src").rglob("*.rs"):
            stamped.update(re.findall(r'option_env!\(\s*"([A-Z0-9_]+)"', source.read_text(encoding="utf-8")))
        self.assertEqual(stamped - set(engine_cache.BUILD_ENV), set())
        self.assertIn("CIVVIS_COMMIT", stamped)


class TheFinishedEngine(Fixture):
    """What is kept of an engine after its checks, wasm-opt and its hints."""

    def test_another_script_or_setting_is_another_finished_engine(self):
        raw, checks, hints = (self.tree / one for one in ("raw.wasm", "checks.mjs", "hints.mjs"))
        raw.write_bytes(b"\0asm\x01\0\0\0")
        checks.write_text("1")
        hints.write_text("1")

        def key(**env):
            return engine_cache.post_key(raw, hints, {"PATH": os.environ["PATH"], **env}, checks)

        first = key()
        self.assertEqual(key(), first)
        self.assertNotEqual(key(CIVVIS_ENGINE_CHECKS="0"), first)
        checks.write_text("2")
        second = key()
        self.assertNotEqual(second, first)
        hints.write_text("2")
        self.assertNotEqual(key(), second)
        said = subprocess.run([sys.executable, str(TOOL), "--post-key", str(raw)], capture_output=True, text=True, check=True).stdout.strip()
        with_ours = engine_cache.post_key(raw, TOOL.with_name("engine_hints.mjs"), dict(os.environ), TOOL.with_name("engine_checks.mjs"))
        self.assertEqual(said, with_ours)


class BuiltOnce(Fixture):
    def test_the_first_run_builds_and_keeps_and_the_second_takes_what_was_kept(self):
        first = self.run_tool(env={"CIVVIS_COMMIT": self.commit})
        self.assertEqual(first.returncode, 0, first.stderr)
        self.assertEqual(first.stdout, f"{self.built}\n")                # one line: the engine to use
        self.assertEqual(self.builds(), 1)
        made = self.built.read_bytes()
        self.assertEqual(made, b"\0asm" + b"pub fn turn() {}\npub const ON: bool = true;\n" + self.commit.encode())
        key = engine_cache.build_key(self.tree, self.commit, self.command, {**self.env, "CIVVIS_COMMIT": self.commit})
        self.assertEqual([p.name for p in self.cache.iterdir()], [f"{key}.wasm"])
        self.assertEqual((self.cache / f"{key}.wasm").read_bytes(), made)
        self.assertIn("Compiling civvis\n", first.stderr)               # the build's own words, in the log
        self.assertIn(f"kept as {key}.wasm for the next publish of {self.commit[:9]}\n", first.stderr)

        self.built.write_bytes(b"\0asm what another lane has built there since")
        second = self.run_tool(env={"CIVVIS_COMMIT": self.commit, "CARGO_TARGET_DIR": "/another/place"})
        self.assertEqual(second.returncode, 0, second.stderr)
        self.assertEqual(second.stdout, f"{self.cache / (key + '.wasm')}\n")
        self.assertEqual(self.builds(), 1)                                # not built again
        self.assertEqual(Path(second.stdout.strip()).read_bytes(), made)
        self.assertNotIn("Compiling", second.stderr)
        self.assertIn(f"the engine of {self.commit[:9]} was built before: taken from {key}.wasm, not built again\n",
                      second.stderr)

    def test_another_build_is_built(self):
        self.assertEqual(self.run_tool().returncode, 0)
        self.write({"src/genes.rs": "pub const ON: bool = false;\n"})
        edited = self.run_tool()
        self.assertEqual((edited.returncode, edited.stdout), (0, f"{self.built}\n"))
        self.assertEqual(self.builds(), 2)
        self.assertIn(b"ON: bool = false", self.built.read_bytes())
        self.assertEqual(len(list(self.cache.iterdir())), 2)
        self.assertEqual(self.run_tool(env={"RUSTFLAGS": "-C target-cpu=mvp"}).returncode, 0)
        self.assertEqual(self.builds(), 3)
        self.assertEqual(self.run_tool(command=[*self.command, "more"]).returncode, 0)
        self.assertEqual(self.builds(), 4)
        # Each of the four is taken the next time it is asked for.
        self.assertEqual(self.run_tool(command=[*self.command, "more"]).returncode, 0)
        self.assertEqual(self.run_tool(env={"RUSTFLAGS": "-C target-cpu=mvp"}).returncode, 0)
        self.assertEqual(self.run_tool().returncode, 0)
        self.git("checkout", "--quiet", "--", ".")
        back = self.run_tool()
        self.assertEqual(self.builds(), 4)
        self.assertIn(b"ON: bool = true", Path(back.stdout.strip()).read_bytes())

    def test_the_build_runs_in_the_tree_with_the_environment_it_was_given(self):
        self.script("build", f'#!/bin/sh\npwd > "{self.scratch}/where"\nprintf \'%s\' "$CIVVIS_COMMIT_TIME" > "{self.scratch}/when"\n'
                             f'mkdir -p "{self.built.parent}" && printf \'\\000asm\' > "{self.built}"\n')
        ran = self.run_tool(env={"CIVVIS_COMMIT_TIME": "2026-12-14T04:20:24Z"})
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertEqual(Path((self.scratch / "where").read_text().strip()).resolve(), self.tree.resolve())
        self.assertEqual((self.scratch / "when").read_text(), "2026-12-14T04:20:24Z")

    def test_the_environment_it_is_handed_is_the_builds_and_the_keys(self):
        """Asked as a function, with an environment that is not this
        process's: the build runs in it, and the key is of it."""
        self.script("build", f'#!/bin/sh\nprintf \'%s\' "$CIVVIS_COMMIT" > "{self.scratch}/stamp"\n'
                             f'mkdir -p "{self.built.parent}" && printf \'\\000asm\' > "{self.built}"\n')
        self.assertNotIn("CIVVIS_COMMIT", os.environ)
        env = {**self.env, "CIVVIS_COMMIT": "the revision it is stamped with"}
        status, found = engine_cache.engine(self.tree, self.commit, self.cache, self.built, self.command, env)
        self.assertEqual((status, found), (0, self.built))
        self.assertEqual((self.scratch / "stamp").read_text(), "the revision it is stamped with")
        self.assertEqual([p.name for p in self.cache.iterdir()],
                         [engine_cache.build_key(self.tree, self.commit, self.command, env) + ".wasm"])

    def test_a_build_that_fails_is_a_failure_and_keeps_nothing(self):
        self.script("build", "#!/bin/sh\necho 'error[E0308]: mismatched types' >&2\nexit 101\n")
        failed = self.run_tool()
        self.assertEqual((failed.returncode, failed.stdout), (101, ""))
        self.assertIn("error[E0308]", failed.stderr)
        self.assertFalse(self.cache.exists() and list(self.cache.iterdir()))
        for what, body in (("nothing", "exit 0"), ("an empty file", f'mkdir -p "{self.built.parent}" && : > "{self.built}"'),
                           ("something that is no module", f'mkdir -p "{self.built.parent}" && echo "<html>" > "{self.built}"')):
            with self.subTest(writes=what):
                self.script("build", f"#!/bin/sh\n{body}\n")
                ran = self.run_tool()
                self.assertEqual((ran.returncode, ran.stdout), (1, ""))
                self.assertIn(f"the build produced no WebAssembly module at {self.built}\n", ran.stderr)
                self.assertFalse(self.cache.exists() and list(self.cache.iterdir()))
        missing = self.run_tool(command=["no-such-build-command"])
        self.assertEqual((missing.returncode, missing.stdout), (127, ""))

    def test_a_kept_file_that_is_no_engine_is_not_taken(self):
        self.assertEqual(self.run_tool().returncode, 0)
        kept = next(self.cache.iterdir())
        for what, content in (("cut short", b"\0as"), ("empty", b""), ("something else", b"not a module at all")):
            with self.subTest(kept=what):
                before = self.builds()
                kept.write_bytes(content)
                again = self.run_tool()
                self.assertEqual((again.returncode, again.stdout), (0, f"{self.built}\n"))
                self.assertEqual(self.builds(), before + 1)
                self.assertEqual(kept.read_bytes(), self.built.read_bytes())      # and it is put right
        self.assertEqual([p.name for p in self.cache.iterdir()], [kept.name])     # no half-written file left

    def test_with_no_key_it_builds_every_time_and_keeps_nothing(self):
        self.script("rustc", "#!/bin/sh\nexit 1\n")
        for expected in (1, 2):
            ran = self.run_tool()
            self.assertEqual((ran.returncode, ran.stdout), (0, f"{self.built}\n"))
            self.assertEqual(self.builds(), expected)
            self.assertIn("what the compiler is given could not all be read: building, and keeping nothing\n", ran.stderr)
        self.assertFalse(self.cache.exists())
        elsewhere = self.run_tool(commit="1" * 40)                            # a tree not at the revision named
        self.assertEqual(elsewhere.returncode, 0)
        self.assertEqual(self.builds(), 3)
        self.assertFalse(self.cache.exists())

    def test_an_engine_that_cannot_be_kept_is_still_the_build(self):
        self.cache.write_text("a file where the directory should be")
        ran = self.run_tool()
        self.assertEqual((ran.returncode, ran.stdout), (0, f"{self.built}\n"))
        self.assertIn("the engine could not be kept", ran.stderr)
        self.assertIn("; the build stands\n", ran.stderr)

    def test_it_wants_a_command(self):
        none = self.run_tool(command=[])
        self.assertEqual(none.returncode, 2)
        self.assertIn("no build command after --", none.stderr)
        self.assertEqual(self.builds(), 0)


class ThePublishScriptCallsIt(Fixture):
    """The lines of `beta/publish.sh` that build the engine, run as they are
    written with a stand-in for cargo."""

    def lines(self) -> str:
        text = PUBLISH.read_text(encoding="utf-8")
        named = text.index("engine_build=(cargo rustc --lib ")
        start = text.index('raw_wasm="${CARGO_TARGET_DIR:-$engine_tree/target}', named)
        end = text.index('[ -f "$raw_wasm" ] || { echo "the wasm build produced nothing at $raw_wasm" >&2; exit 1; }\n', start)
        return text[named:text.index("\n\n", named) + 1] + text[start:end]

    def publish(self, *, cache: bool, pinned: bool = True, inline: bool = True, guide: str = ""):
        self.script("cargo", f'''#!/bin/sh
[ "$1" = "-V" ] && {{ echo "cargo 1.99.1"; exit 0; }}
echo run >> "{self.count}"
printf '%s\\n' "$@" > "{self.scratch}/words"
printf '%s' "$CARGO_ENCODED_RUSTFLAGS" > "{self.scratch}/flags"
mkdir -p "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release"
{{ printf '\\000asm'; cat src/genes.rs; printf '%s|%s|%s' "$CIVVIS_COMMIT" "$CIVVIS_COMMIT_TIME" "${{CIVVIS_BUILT_AT-unset}}"; }} \\
  > "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/civvis.wasm"
''')
        script = f'''set -euo pipefail
repo_root="{ROOT}"
engine_tree="{self.tree}"
commit="{self.commit}"
commit_time="2026-12-14T04:20:24Z"
commit_ref="{self.commit if pinned else ''}"
engine_cache="{self.scratch / 'engines' if cache else ''}"
inline_args=({'-C "llvm-args=-inline-threshold=3000" -C "llvm-args=-inline-instr-cost=60"' if inline else ''})
guide_args=({guide})
{self.lines()}
[ -f "$raw_wasm" ] || exit 9
echo "USE $raw_wasm"
'''
        return subprocess.run(["bash", "-c", script], capture_output=True, text=True, cwd=self.scratch, timeout=PATIENCE,
                              env={**self.env, "CARGO_TARGET_DIR": str(self.scratch / "target")})

    def told(self) -> tuple[list[str], list[str]]:
        """What the stand-in was told: its words, and the flags for every crate."""
        return ((self.scratch / "words").read_text().splitlines(), (self.scratch / "flags").read_text().split("\x1f"))

    def test_a_pinned_revision_is_built_once_and_the_same_words_reach_cargo(self):
        first = self.publish(cache=True)
        self.assertEqual(first.returncode, 0, first.stderr)
        raw = self.scratch / "target" / "wasm32-unknown-unknown" / "release" / "civvis.wasm"
        self.assertEqual(first.stdout, f"USE {raw}\n")
        told = self.told()
        self.assertEqual(told, (["rustc", "--lib", "--target", "wasm32-unknown-unknown", "--release", "--crate-type", "cdylib"],
                                ["-C", "llvm-args=-inline-threshold=3000", "-C", "llvm-args=-inline-instr-cost=60"]))
        made = raw.read_bytes()
        self.assertEqual(made, b"\0asmpub const ON: bool = true;\n" + f"{self.commit}|2026-12-14T04:20:24Z|".encode())

        second = self.publish(cache=True)
        self.assertEqual(second.returncode, 0, second.stderr)
        self.assertEqual(self.builds(), 1)
        used = Path(second.stdout.strip().removeprefix("USE "))
        self.assertEqual(used.parent.resolve(), (self.scratch / "engines").resolve())
        self.assertEqual(used.read_bytes(), made)

        # Without the option, and from a working tree, it is built as it always was.
        (self.scratch / "words").unlink()
        self.assertEqual(self.publish(cache=False).stdout, f"USE {raw}\n")
        self.assertEqual(self.builds(), 2)
        self.assertEqual(self.told(), told)
        self.assertEqual(raw.read_bytes(), made)
        self.assertEqual(self.publish(cache=True, pinned=False).stdout, f"USE {raw}\n")
        self.assertEqual(self.builds(), 3)

    def test_a_record_of_a_game_is_added_to_the_command_and_not_to_the_name(self):
        """An engine tested on /test and promoted the next day is that
        engine, whatever record of a game has been made in between."""
        guide = '"-Cprofile-use=/a place/engine.profdata" "-Cllvm-args=-inline-savings-multiplier=1"'
        added = ["-Cprofile-use=/a place/engine.profdata", "-Cllvm-args=-inline-savings-multiplier=1"]
        self.assertEqual(self.publish(cache=True, guide=guide).returncode, 0)
        told = self.told()
        self.assertEqual(told[0][-2:], ["--crate-type", "cdylib"])
        self.assertEqual(told[1][-3:], ["llvm-args=-inline-instr-cost=60", *added])
        for other in ("", guide.replace("a place", "another place")):
            taken = self.publish(cache=True, guide=other)
            self.assertEqual(taken.returncode, 0, taken.stderr)
            self.assertIn("was built before", taken.stderr)
        self.assertEqual(self.builds(), 1)
        self.assertEqual(self.publish(cache=False, guide=guide).returncode, 0)
        self.assertEqual(self.builds(), 2)
        self.assertEqual(self.told(), told)

    def test_the_pruned_tree_is_what_is_kept_under_its_own_name(self):
        self.assertEqual(self.publish(cache=True).returncode, 0)
        self.write({"src/genes.rs": "pub const ON: bool = false;\n"})          # as the prune leaves a gene
        pruned = self.publish(cache=True)
        self.assertEqual(pruned.returncode, 0, pruned.stderr)
        self.assertEqual(self.builds(), 2)
        self.assertIn(b"ON: bool = false", Path(pruned.stdout.strip().removeprefix("USE ")).read_bytes())
        # No inline scale is another command, so another build.
        self.assertEqual(self.publish(cache=True, inline=False).returncode, 0)
        self.assertEqual(self.builds(), 3)
        self.assertEqual(self.told()[1], [""])
        self.assertEqual(self.publish(cache=True, inline=False).returncode, 0)
        self.assertEqual(self.builds(), 3)

    def test_a_failed_build_stops_the_script(self):
        self.publish(cache=True)                                              # writes the stand-in
        self.write({"src/lib.rs": "pub fn turn() { broken }\n"})
        self.script("cargo", '#!/bin/sh\n[ "$1" = "-V" ] && { echo "cargo 1.99.1"; exit 0; }\necho "error: could not compile" >&2\nexit 101\n')
        text = self.lines()
        script = f'''set -euo pipefail
repo_root="{ROOT}"; engine_tree="{self.tree}"; commit="{self.commit}"; commit_time="t"; commit_ref="{self.commit}"
engine_cache="{self.scratch / 'engines'}"; inline_args=(); guide_args=()
{text}
echo "WENT ON"
'''
        ran = subprocess.run(["bash", "-c", script], capture_output=True, text=True, cwd=self.scratch, timeout=PATIENCE,
                             env={**self.env, "CARGO_TARGET_DIR": str(self.scratch / "target")})
        self.assertEqual(ran.returncode, 101)
        self.assertNotIn("WENT ON", ran.stdout)
        self.assertIn("error: could not compile", ran.stderr)

    def test_the_script_takes_the_option_and_prunes_before_it_asks(self):
        text = PUBLISH.read_text(encoding="utf-8")
        self.assertIn('    --engine-cache) engine_cache="${2:?--engine-cache needs a directory}"; shift 2 ;;\n', text)
        self.assertEqual(text.count("cargo rustc"), 1)                         # one command, for both ways of building
        self.assertEqual(text.count('"${engine_build[@]}"'), 3)                # and one that makes a record of a game
        # The key reads the tree as the compiler will: after the genes are pruned.
        self.assertLess(text.index('python3 "$repo_root/tools/wasm_gene_prune.py" "$engine_tree"'),
                        text.index('python3 "$repo_root/tools/engine_cache.py" --tree "$engine_tree" --commit "$commit"'))
        self.assertIn('if [ -n "$engine_cache" ] && [ -n "$commit_ref" ]; then\n', text)
        # The engine is stamped the same way whichever way it is built.
        self.assertEqual(text.count('CIVVIS_COMMIT="$commit" CIVVIS_COMMIT_TIME="$commit_time" CIVVIS_BUILT_AT=""'), 2)


class ThePublishJobCarriesIt(unittest.TestCase):
    def job(self) -> str:
        text = WORKFLOW.read_text(encoding="utf-8")
        return text[text.index("\n  publish:\n"):]

    def steps(self) -> list[str]:
        return re.findall(r"^      - (?:name: (.+)|uses: (\S+))$", self.job(), flags=re.M)

    def test_each_lane_takes_its_revisions_engine_before_it_builds_and_keeps_one_it_built(self):
        job = self.job()
        for lane, output in (("stable", "stable"), ("test", "head")):
            with self.subTest(lane=lane):
                restore = job.index(f"        id: engine-{lane}\n        uses: actions/cache/restore@v4\n")
                build = job.index(f"      - name: Build the {lane} lane\n")
                save = job.index(f"        if: steps.{lane}.outputs.built == 'true' && !inputs.rehearsal\n        uses: actions/cache/save@v4\n")
                self.assertLess(restore, build)
                self.assertLess(build, save)
                took = job[restore:build]
                # The newest engine kept for exactly this revision, whichever lane built it.
                self.assertIn("          path: engines/kept\n", took)
                self.assertIn(f"          key: publish-engine-${{{{ steps.lanes.outputs.{output} }}}}-\n", took)
                self.assertIn(f"          restore-keys: publish-engine-${{{{ steps.lanes.outputs.{output} }}}}-\n", took)
                kept = job[save:save + 400]
                self.assertIn("          path: engines/kept\n", kept)
                self.assertIn(f"          key: publish-engine-${{{{ steps.lanes.outputs.{output} }}}}-${{{{ github.run_id }}}}\n", kept)
                self.assertIn('--engine-cache "$PWD/engines/kept"', job[build:save])
                self.assertIn(f"        id: {lane}\n", job[build:save])

    def test_the_promoted_lane_can_find_the_engine_the_test_lane_kept(self):
        """A cache is found by its key AND its path. The two lanes had a
        directory each, so a promotion never found the engine /test had
        built, and compiled it again every time (2026-12-14 to 12-23)."""
        job = self.job()
        paths = re.findall(r"uses: actions/cache/(?:restore|save)@v4\n        with:\n          path: (\S+)\n", job)
        self.assertEqual([path for path in paths if path != "engine-profile"], ["~/git-objects"] + ["engines/kept"] * 4)
        # One directory, so the first lane's engine is gone from it before the
        # second lane's is looked for, and is not kept again with it.
        emptied = job.index("        run: rm -rf engines/kept\n")
        self.assertLess(job.index("        if: steps.stable.outputs.built == 'true' && !inputs.rehearsal\n"), emptied)
        self.assertLess(emptied, job.index("        id: engine-test\n"))
        self.assertEqual(job.count("rm -rf engines"), 1)

    def test_the_lanes_are_resolved_before_any_engine_is_looked_for(self):
        job = self.job()
        self.assertLess(job.index("      - name: Resolve the two lanes\n"), job.index("        id: engine-stable\n"))
        self.assertEqual(job.count("actions/cache/restore@v4"), 4)            # objects, two engines, one game
        self.assertEqual(job.count("actions/cache/save@v4"), 3)               # and here, a new compiler's first
        self.assertEqual(job.count("--engine-cache"), 2)

    def test_what_a_run_built_is_told_by_what_is_in_the_directory(self):
        """The step says `built=true` when the directory holds a file it did
        not hold before: run as it is written, with a stand-in publish."""
        job = self.job()
        for lane in ("stable", "test"):
            with self.subTest(lane=lane):
                start = job.index(f"      - name: Build the {lane} lane\n")
                body = job[job.index("        run: |\n", start) + len("        run: |\n"):]
                body = body[:body.index("\n\n")]
                script = "\n".join(line[10:] for line in body.splitlines())
                scratch = Path(tempfile.mkdtemp(prefix="civvis-engine-step-"))
                self.addCleanup(shutil.rmtree, scratch, ignore_errors=True)
                (scratch / "beta").mkdir()
                publish = scratch / "beta" / "publish.sh"
                output = scratch / "output"

                def run(makes: str, stable="a" * 40, head="b" * 40):
                    publish.write_text("#!/bin/sh\nwhile [ $# -gt 0 ]; do case \"$1\" in --engine-cache) cache=\"$2\";; --out) out=\"$2\";; "
                                       "--symbols-out) sym=\"$2\";; esac; shift; done\n"
                                       f"mkdir -p \"$cache\" \"$out\" \"$sym\"\n{makes}\n")
                    publish.chmod(0o755)
                    output.write_text("")
                    text = script.replace("${{ steps.lanes.outputs.stable }}", stable).replace("${{ steps.lanes.outputs.head }}", head)
                    self.assertNotIn("${{", text)
                    ran = subprocess.run(["bash", "-euo", "pipefail", "-c", text], cwd=scratch, capture_output=True, text=True,
                                         env={**os.environ, "GITHUB_OUTPUT": str(output)}, timeout=PATIENCE)
                    self.assertEqual(ran.returncode, 0, ran.stderr)
                    return output.read_text()

                self.assertEqual(run('printf x > "$cache/one.wasm"'), "built=true\n")       # the first engine
                self.assertEqual(run(":"), "")                                               # taken, nothing new
                self.assertEqual(run('printf y > "$cache/two.wasm"'), "built=true\n")       # another build of it
                self.assertEqual(run(":"), "")
                if lane == "test":
                    # One revision in both lanes: the stable lane's site is copied and nothing is built.
                    (scratch / "lane-stable").mkdir(exist_ok=True)
                    (scratch / "wasm-symbols" / "stable").mkdir(parents=True, exist_ok=True)
                    shutil.rmtree(scratch / "lane-test", ignore_errors=True)
                    shutil.rmtree(scratch / "wasm-symbols" / "test", ignore_errors=True)
                    self.assertEqual(run("exit 7", stable="c" * 40, head="c" * 40), "")
                    self.assertTrue((scratch / "lane-test").is_dir())


if __name__ == "__main__":
    unittest.main()
