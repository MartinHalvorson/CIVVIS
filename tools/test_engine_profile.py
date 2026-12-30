#!/usr/bin/env python3
"""The record of a game the browser's engine is compiled from: how it is read
out of the engine, when it is used, and the jobs that make it and take it."""

from __future__ import annotations

import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import tempfile
import unittest
import zlib
from pathlib import Path
from unittest import mock

import engine_profile

ROOT = Path(__file__).resolve().parent.parent
PUBLISH = (ROOT / "beta" / "publish.sh").read_text(encoding="utf-8")
WORKFLOWS = ROOT / ".github" / "workflows"
RUSTC = "rustc 1.100.1 (20ddd0171 2026-11-25)\nhost: x86_64-unknown-linux-gnu\nrelease: 1.100.1\nLLVM version: 22.1.8\n"

LOCK = '''version = 4

[[package]]
name = "civvis"
version = "0.6.0"
dependencies = [
 "civvis-world",
]

[[package]]
name = "civvis-world"
version = "0.6.0"

[[package]]
name = "serde_json"
version = "1.0.151"
'''


def leb(value: int) -> bytes:
    out = bytearray()
    while True:
        byte, value = value & 127, value >> 7
        out.append(byte | (128 if value else 0))
        if not value:
            return bytes(out)


def dump(functions: list[tuple[str, int, list[int]]], *, record: int = 48, names: bytes | None = None) -> bytes:
    """An engine's memory after a game, as the player writes it."""
    counts_at, data_at = 4096, 65536
    counts, data = b"", b""
    for name, shape, taken in functions:
        ahead = counts_at + len(counts) - (data_at + len(data))
        ref = int.from_bytes(hashlib.md5(name.encode()).digest()[:8], "little")
        data += struct.pack("<QQi", ref, shape, ahead).ljust(record, b"\0")
        counts += struct.pack(f"<{len(taken)}Q", *taken)
    if names is None:
        plain = "\1".join(name for name, _, _ in functions).encode()
        packed = zlib.compress(plain)
        names = leb(len(plain)) + leb(len(packed)) + packed
    at = [counts_at, counts_at + len(counts), data_at, data_at + len(data), 1 << 20, (1 << 20) + len(names)]
    return json.dumps(at).encode() + b"\n" + counts + data + names


class TheRecordIsRead(unittest.TestCase):
    def test_every_functions_branches_are_found_by_its_name(self):
        functions = [("turn", 11, [5, 0, 2]), ("civvis.1a2b-cgu.0;_RNvCs1_6civvis4draw", 12, [0]), ("walk", 2**63 + 5, [2**40])]
        # LLVM 22 writes 48 bytes of each function and LLVM 23, which builds the site, 56.
        for record in (48, 56, 64):
            with self.subTest(record=record):
                read = engine_profile.read_counts(dump(functions, record=record))
                self.assertEqual(read, {(name, shape): tuple(taken) for name, shape, taken in functions})

    def test_names_are_read_packed_and_not_and_past_the_zeros_between(self):
        packed = zlib.compress(b"c\1d")
        self.assertEqual(engine_profile.function_names(leb(3) + leb(0) + b"a\1b" + b"\0\0\0\0" + leb(3) + leb(len(packed)) + packed),
                         ["a", "b", "c", "d"])

    def test_an_engine_laid_out_another_way_is_refused_and_never_guessed_at(self):
        functions = [("turn", 11, [5]), ("walk", 12, [6]), ("draw", 13, [7])]
        head, body = dump(functions).split(b"\n", 1)
        apart = body[:24] + struct.pack("<QQi", *struct.unpack_from("<QQ", body, 24), 9) + body[44:]    # counters off their place
        for wrong in (dump(functions, record=52), dump(functions, names=leb(9) + leb(0) + b"turn\1walk"), dump([], names=b""),
                      dump(functions)[:-1], head + b"\n" + apart):
            with self.assertRaises(engine_profile.Refused):
                engine_profile.read_counts(wrong)

    def test_two_games_are_added_together(self):
        text = engine_profile.as_text([{("turn", 11): (5, 0)}, {("turn", 11): (1, 2), ("walk", 12): (0,)}])
        self.assertEqual(text, "# IR level Instrumentation Flag\n:ir\n"
                               "turn\n# Func Hash:\n11\n# Num Counters:\n2\n# Counter Values:\n6\n2\n\n"
                               "walk\n# Func Hash:\n12\n# Num Counters:\n1\n# Counter Values:\n0\n\n")


class TheEngineThatCounts(unittest.TestCase):
    def setUp(self):
        self.tree = Path(tempfile.mkdtemp(prefix="civvis-engine-profile-"))
        self.addCleanup(shutil.rmtree, self.tree, ignore_errors=True)
        (self.tree / "src").mkdir()
        self.source = self.tree / "src" / "wasm.rs"
        self.source.write_text("pub fn turn() {}\n")

    def count(self, build: Path) -> Path:
        return engine_profile.count(self.tree, [str(build), "--lib"], self.tree / "out")

    def test_the_hook_is_in_the_copy_only_while_it_is_compiled(self):
        (self.tree / "Cargo.lock").write_text(LOCK)
        for status in (0, 9):
            build = self.tree / "build"
            build.write_text('#!/bin/sh\ncat src/wasm.rs > compiled\nprintf "%s\\n" "$RUSTC_BOOTSTRAP" "$CARGO_TARGET_DIR" "$@" > words\n'
                             f'printf "%s" "$CARGO_ENCODED_RUSTFLAGS" > flags\nexit {status}\n')
            build.chmod(0o755)
            with mock.patch.dict(os.environ, {"CARGO_ENCODED_RUSTFLAGS": "-C\x1fx=a b"}):
                if status:
                    with self.assertRaises(subprocess.CalledProcessError):
                        self.count(build)
                else:
                    self.assertEqual(self.count(build), self.tree / "out/wasm32-unknown-unknown/release/civvis.wasm")
            self.assertEqual((self.tree / "compiled").read_text(), "pub fn turn() {}\n" + engine_profile.HOOK)
            self.assertEqual(self.source.read_text(), "pub fn turn() {}\n")
            # The unstable option is allowed to the engine's crates by name, and to Cargo's own question.
            self.assertEqual((self.tree / "words").read_text().splitlines(),
                             ["___,civvis,civvis_world,serde_json", str(self.tree / "out"), "--lib"])
            # Every crate counts, after the flags the engine is built with.
            self.assertEqual((self.tree / "flags").read_text().split("\x1f"), ["-C", "x=a b", *engine_profile.COUNTING])

    def test_flags_are_added_to_those_there_are(self):
        self.assertEqual(engine_profile.with_flags({"HOME": "/h"}, ["-Ca", "-Cb=c d"]),
                         {"HOME": "/h", "CARGO_ENCODED_RUSTFLAGS": "-Ca\x1f-Cb=c d"})
        for before in ({}, {"CARGO_ENCODED_RUSTFLAGS": ""}):
            self.assertEqual(engine_profile.with_flags(before, ["-Ca"]), {"CARGO_ENCODED_RUSTFLAGS": "-Ca"})
        given = {"CARGO_ENCODED_RUSTFLAGS": "-Cz"}
        self.assertEqual(engine_profile.with_flags(given, ["-Ca"]), {"CARGO_ENCODED_RUSTFLAGS": "-Cz\x1f-Ca"})
        self.assertEqual(given, {"CARGO_ENCODED_RUSTFLAGS": "-Cz"})

    def test_every_crate_of_the_engine_is_named(self):
        named = engine_profile.crates(ROOT)
        members = re.findall(r'^name = "([^"]+)"', "\n".join(path.read_text(encoding="utf-8") for path in
                             [ROOT / "Cargo.toml", *ROOT.glob("crates/*/Cargo.toml")]), re.MULTILINE)
        self.assertGreater(len(list(ROOT.glob("crates/*/Cargo.toml"))), 0)
        for name in {"civvis", *(name for name in members if name.startswith("civvis-"))}:
            self.assertIn(name.replace("-", "_"), named)

    def test_the_player_asks_the_engine_for_what_it_has(self):
        player = engine_profile.PLAYER.read_text(encoding="utf-8")
        source = (ROOT / "src" / "wasm.rs").read_text(encoding="utf-8") + engine_profile.HOOK
        asked = set(re.findall(r"wasm\.(civvis_\w+)\(", player))
        self.assertIn("civvis_counts", asked)
        for name in asked:
            self.assertRegex(source, rf'extern "C" fn {name}\(')


class WhenARecordIsUsed(unittest.TestCase):
    def setUp(self):
        self.where = Path(tempfile.mkdtemp(prefix="civvis-engine-profile-"))
        self.addCleanup(shutil.rmtree, self.where, ignore_errors=True)
        self.profile = self.where / "engine.profdata"
        bin_ = self.where / "bin"
        bin_.mkdir()
        (bin_ / "rustc").write_text(f"#!/bin/sh\ncat <<'X'\n{RUSTC}X\n")
        (bin_ / "rustc").chmod(0o755)
        self.env = {**os.environ, "PATH": f"{bin_}{os.pathsep}{os.environ['PATH']}"}
        self.env.pop("RUSTC", None)

    def keep(self, compiler=RUSTC):
        self.profile.write_bytes(b"\xfflprofi\x81")
        Path(f"{self.profile}.json").write_text(json.dumps({"compiler": compiler, "commit": "a" * 40, "seeds": [1, 2], "ran": 14092}))

    def publish(self, scale=12, profile=None, say="guide_args"):
        """The lines of `beta/publish.sh` that ask, and choose the inline limits, as they are written."""
        start = PUBLISH.index('inline_scale="${CIVVIS_WASM_INLINE_SCALE:-12}"\n')
        lines = PUBLISH[start:PUBLISH.index("engine_build=(cargo", start)]
        script = (f'set -euo pipefail\nrepo_root="{ROOT}"; engine_profile="{self.profile if profile is None else profile}"\n'
                  f'{lines}\nprintf "[%s]" ${{{say}[@]+"${{{say}[@]}}"}}\n')
        ran = subprocess.run(["bash", "-c", script], capture_output=True, text=True, timeout=60,
                             env={**self.env, "CIVVIS_WASM_INLINE_SCALE": str(scale)})
        self.assertEqual(ran.returncode, 0, ran.stderr)
        return ran.stdout, ran.stderr

    def limits(self, **how) -> dict[str, int]:
        words = self.publish(say="inline_args", **how)[0]
        return {name: int(value) for name, value in re.findall(r"\[-C\]\[llvm-args=-([a-z-]+)=(\d+)\]", words)}

    def test_one_this_compiler_made_is_handed_over_whole(self):
        self.keep()
        words, said = self.publish()
        self.assertEqual(words, "".join(f"[{word}]" for word in (f"-Cprofile-use={self.profile.resolve()}", *engine_profile.GUIDED)))
        self.assertIn("compiled from a record of 2 games of aaaaaaaaa (14,092 functions ran)", said)

    def test_none_another_compilers_or_a_broken_one_leaves_the_build_as_it_was(self):
        self.assertEqual(self.publish()[0], "[]")
        self.keep(RUSTC.replace("1.100.1", "1.101.0"))
        words, said = self.publish()
        self.assertEqual(words, "[]")
        self.assertIn("made by another compiler", said)
        self.keep()
        self.assertEqual(self.publish(scale=1)[0], "[]")                     # LLVM's own inliner: not what was measured
        self.assertEqual(self.publish(profile="")[0], "[]")
        self.profile.write_bytes(b"")
        self.assertEqual(self.publish()[0], "[]")
        Path(f"{self.profile}.json").write_text("{")
        self.assertEqual(self.publish()[0], "[]")

    def test_calls_are_opened_up_less_only_with_a_record(self):
        # The low limits were measured with a record, which knows the calls worth opening up.
        llvm = {"inline-threshold": 250, "inlinehint-threshold": 325, "inlinecold-threshold": 45,
                "locally-hot-callsite-threshold": 525, "inline-cold-callsite-threshold": 45,
                "hot-callsite-threshold": 250, "inline-instr-cost": 5, "inline-call-penalty": 25}
        without = {name: value * 12 for name, value in llvm.items()}
        self.assertEqual(self.limits(), without)
        self.assertEqual(self.limits(profile=""), without)                    # as the build that makes the record is
        self.keep(RUSTC.replace("1.100.1", "1.101.0"))
        self.assertEqual(self.limits(), without)
        self.keep()
        guided = self.limits()
        self.assertEqual(set(guided), set(without))
        lower = {name for name in without if guided[name] < without[name]}
        self.assertEqual(lower, {"inline-threshold", "inlinehint-threshold", "inlinecold-threshold",
                                 "locally-hot-callsite-threshold", "inline-cold-callsite-threshold"})
        self.assertEqual({name: guided[name] for name in set(without) - lower}, {name: without[name] for name in set(without) - lower})
        self.assertEqual(self.limits(scale=1), {})


class TheJobsAgree(unittest.TestCase):
    KEY = "engine-profile-${{ steps.compiler.outputs.key }}-"
    # The crates as well: one more renames every function of the engine. And the script: a record
    # made before it counted every crate says nothing about four of them.
    NAMED = 'echo "key=$({ rustc -vV; cat Cargo.lock tools/engine_profile.py; } | sha256sum | cut -c1-16)" >> "$GITHUB_OUTPUT"'

    def read(self, name: str) -> str:
        return (WORKFLOWS / name).read_text(encoding="utf-8")

    def test_what_is_kept_daily_is_what_the_builds_look_for(self):
        daily = self.read("engine-profile-auto-daily.yml")
        self.assertRegex(daily, r'- cron: "\d+ \d+ \* \* \*"')
        self.assertIn(self.NAMED, daily)
        self.assertIn("components: llvm-tools\n", daily)
        self.assertIn('--make-engine-profile "$PWD/engine-profile/engine.profdata"', daily)
        # One made for a pull request is not kept: it would be of a source nobody merged.
        self.assertIn("        if: github.event_name != 'pull_request'\n        uses: actions/cache/save@v4\n        with:\n"
                      f"          path: engine-profile\n          key: {self.KEY}${{{{ github.run_id }}}}\n", daily)
        for name, builds in (("to-test-auto-30.yml", 2), ("wasm-qualify.yml", 1)):
            with self.subTest(workflow=name):
                text = self.read(name)
                self.assertIn(self.NAMED, text)
                took = (f"          path: engine-profile\n          key: {self.KEY}\n          restore-keys: {self.KEY}\n")
                self.assertEqual(text.count(took), 1)
                self.assertEqual(text.count('--engine-profile "$PWD/engine-profile/engine.profdata"'), builds)
                self.assertLess(text.index(took), text.index("./beta/publish.sh --commit"))

    def test_a_compiler_without_a_record_gets_one_before_an_engine_is_built(self):
        """Rust 1.101 came to the publish on 2026-12-24 with no record of its
        own, and the site's engine was half as large again until the next."""
        publish = self.read("to-test-auto-30.yml")
        looks = publish.index("      - name: The newest record of a game this compiler can read\n")
        makes = publish.index("      - name: A new compiler's first record of a game\n")
        keeps = publish.index("      - name: Keep the first record\n")
        builds = publish.index("      - name: Build the stable lane\n")
        self.assertEqual([looks, makes, keeps, builds], sorted([looks, makes, keeps, builds]))
        making = publish[makes:keeps]
        # Only when none was found, and a site without one is still published.
        self.assertIn("        if: hashFiles('engine-profile/engine.profdata') == ''\n        continue-on-error: true\n", making)
        self.assertRegex(making, r"        timeout-minutes: \d+\n")
        self.assertIn("          rustup component add llvm-tools\n", making)
        self.assertIn('--commit HEAD --make-engine-profile "$PWD/engine-profile/engine.profdata"', making)
        self.assertIn("::warning::no engine profile could be made", making)
        # Its own build directory: the lanes' one is kept from run to run.
        self.assertIn("          CARGO_TARGET_DIR: ${{ runner.temp }}/", making)
        self.assertIn("        if: steps.first-record.outputs.made == 'true'\n        uses: actions/cache/save@v4\n        with:\n"
                      f"          path: engine-profile\n          key: {self.KEY}${{{{ github.run_id }}}}\n", publish[keeps:builds])

        # wasm-qualify makes an uncached profile when Cargo.lock or rustc has
        # none in cache yet, without writing unmerged pull-request profiles.
        qualify = self.read("wasm-qualify.yml")
        q_looks = qualify.index("      - name: The newest record of a game this compiler can read\n")
        q_makes = qualify.index("      - name: A new compiler's first record of a game\n")
        q_builds = qualify.index("      - name: Build one lane with its function map\n")
        self.assertEqual([q_looks, q_makes, q_builds], sorted([q_looks, q_makes, q_builds]))
        q_making = qualify[q_makes:q_builds]
        self.assertIn("        if: hashFiles('engine-profile/engine.profdata') == ''\n        continue-on-error: true\n", q_making)
        self.assertIn("          CARGO_TARGET_DIR: ${{ runner.temp }}/", q_making)
        self.assertIn('--commit "$QUAL_SOURCE_SHA" --make-engine-profile "$PWD/engine-profile/engine.profdata"', q_making)
        self.assertNotIn("actions/cache/save", qualify)

    def test_the_first_record_is_a_new_engines_reason_to_be_built(self):
        """An engine kept without a record is not taken once there is one:
        the limits are words of the command, and the command is its name."""
        self.assertLess(PUBLISH.index('if [ "${#guide_args[@]}" -gt 0 ]; then\n  inline_limits=('), PUBLISH.index("engine_build=(cargo rustc --lib "))
        self.assertIn('export CARGO_ENCODED_RUSTFLAGS="$(engine_flags ${inline_args[@]+"${inline_args[@]}"})"\n', PUBLISH)
        self.assertIn('-- "${engine_build[@]}")"\n', PUBLISH)

    def test_the_publish_script_makes_one_only_from_a_revision(self):
        for option, name in (("--engine-profile", "engine_profile"), ("--make-engine-profile", "profile_out")):
            self.assertIn(f'    {option}) {name}="${{2:?{option} needs a file}}"; shift 2 ;;\n', PUBLISH)
        making = PUBLISH[PUBLISH.index('if [ -n "$profile_out" ]; then\n'):]
        making = making[:making.index("\nfi\n")]
        self.assertIn('[ -n "$commit_ref" ] ||', making)
        self.assertIn('engine_profile.py" make --tree "$engine_tree" --out "$profile_out" -- "${engine_build[@]}"\n  exit', making)
        # Of the pruned tree, with the inline costs the lane is built with, and before anything of a lane is made.
        self.assertLess(PUBLISH.index('wasm_gene_prune.py" "$engine_tree"'), PUBLISH.index(making))
        self.assertLess(PUBLISH.index("inline_args+=("), PUBLISH.index(making))
        self.assertLess(PUBLISH.index(making), PUBLISH.index('rm -rf "$out"\n'))


if __name__ == "__main__":
    unittest.main()
