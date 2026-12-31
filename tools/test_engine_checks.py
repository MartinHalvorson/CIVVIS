#!/usr/bin/env python3
"""The engine's own checks stop it without a message each: which functions are
emptied, that nothing else is, and what a publish does with it
(tools/engine_checks.mjs)."""

from __future__ import annotations

import json
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOOL = ROOT / "tools" / "engine_checks.mjs"
PUBLISH = (ROOT / "beta" / "publish.sh").read_text(encoding="utf-8")


def section(number: int, *body: int) -> bytes:
    size = len(body)
    return bytes([number, *([size] if size < 128 else [size & 127 | 128, size >> 7]), *body])


def name(text: str) -> list[int]:
    return [len(text), *text.encode()]


#: A crash that writes 1 where its message goes and stops, like the standard
#: library's; and `go(which)`, which comes to crash `which`, or answers 7.
CRASH = [0, 0x41, 0, 0x41, 1, 0x36, 2, 0, 0x00, 0x0b]
NAMES = [
    "_RNvNtCs4MnC0F3lCve_4core9panicking18panic_bounds_check",
    "_RNvNtCs4MnC0F3lCve_4core6option13unwrap_failed.llvm.3915998542927918356",
    "_RNvNtCs4MnC0F3lCve_4core6option13expect_failed",
    # Another crate's function of the same name, and one that only holds it.
    "_RNvNtCs2vncLwcdpNP_6civvis6option13unwrap_failed",
    "_RNCNvNtCs4MnC0F3lCve_4core6option13unwrap_failed0B3_",
]
GO = [0, *[byte for which in range(len(NAMES)) for byte in (0x20, 0, 0x41, which, 0x46, 0x04, 0x40, 0x10, which, 0x00, 0x0b)],
      0x41, 7, 0x0b]


def module(names: list[str] | None = NAMES) -> bytes:
    count = len(NAMES)
    listed = [count, *[byte for which, one in enumerate(names or []) for byte in (which, *name(one))]]
    size = [len(listed) & 127 | 128, len(listed) >> 7]
    return b"".join([
        b"\0asm\x01\0\0\0",
        section(1, 2, 0x60, 0, 0, 0x60, 1, 0x7f, 1, 0x7f),
        section(3, count + 1, *[0] * count, 1),
        section(5, 1, 0, 1),
        section(7, 2, *name("go"), 0, count, *name("memory"), 2, 0),
        section(10, count + 1, *(len(CRASH), *CRASH) * count, len(GO), *GO),
        section(0, *name("name"), 1, *size, *listed) if names else b"",
    ])


@unittest.skipUnless(shutil.which("node"), "needs node, as publishing the engine does")
class TheChecks(unittest.TestCase):
    def tool(self, engine: bytes) -> tuple[subprocess.CompletedProcess, bytes | None]:
        with tempfile.TemporaryDirectory() as folder:
            before, after = Path(folder, "before.wasm"), Path(folder, "after.wasm")
            before.write_bytes(engine)
            done = subprocess.run(["node", str(TOOL), str(before), str(after)], capture_output=True, text=True, timeout=60)
            return done, after.read_bytes() if after.exists() else None

    def test_a_check_stops_the_engine_where_it_did_and_says_nothing(self):
        done, made = self.tool(module())
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("2 of the standard library's checks", done.stdout)
        program = """
            const out = [];
            for (const hex of process.argv.slice(1)) {
              for (let which = 0; which < 6; which++) {
                const {exports} = (await WebAssembly.instantiate(Buffer.from(hex, 'hex'), {})).instance;
                let end; try { end = exports.go(which); } catch (error) { end = error.message; }
                out.push([end, new Uint8Array(exports.memory.buffer)[0]]);
              }
            }
            console.log(JSON.stringify(out));
        """
        ran = subprocess.run(["node", "--input-type=module", "-e", program, module().hex(), made.hex()],
                             capture_output=True, text=True, timeout=60)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        ends = json.loads(ran.stdout)
        before, after = ends[:6], ends[6:]
        self.assertEqual([end for end, _ in before], [end for end, _ in after])
        self.assertEqual(before[5], [7, 0])
        self.assertEqual([said for _, said in before[:5]], [1] * 5)
        # A message somebody wrote, and a function that is no check, are left.
        self.assertEqual([said for _, said in after[:5]], [0, 0, 1, 1, 1])

    def test_everything_else_is_byte_for_byte_as_it_was(self):
        _, made = self.tool(module())
        kept = bytes([len(CRASH), *CRASH])
        code = module().index(kept)
        self.assertEqual(made[:code - 2], module()[:code - 2])
        emptied = bytes([3, 0, 0x00, 0x0b])
        self.assertEqual(made[code:], emptied * 2 + module()[code + 2 * len(kept):])

    def test_an_engine_it_cannot_read_is_left_alone(self):
        for wrong in (module(None), module([one.replace("4core", "4kern") for one in NAMES]), b"\0asm\x02\0\0\0", module()[:-3]):
            done, made = self.tool(wrong)
            self.assertEqual(done.returncode, 1)
            self.assertIsNone(made)


class ThePublish(unittest.TestCase):
    BLOCK = PUBLISH.split("tools/test_engine_checks.py runs from here ---\n", 1)[1].split("  # --- to here ---", 1)[0]

    def run_block(self, *, node: str | None, setting: str = "") -> tuple[str, str]:
        """The step, with this for `node`: what it says, and what wasm-opt is then given."""
        with tempfile.TemporaryDirectory() as folder:
            home = Path(folder)
            (home / "bin").mkdir()
            (home / "bin" / "cp").symlink_to(shutil.which("cp"))
            (home / "raw.wasm").write_text("engine")
            if node is not None:
                (home / "bin" / "node").write_text("#!/bin/bash\n" + node)
                (home / "bin" / "node").chmod(0o755)
            script = (f"set -euo pipefail\nrepo_root={ROOT}; raw_wasm={home}/raw.wasm; scratch={home}\n{self.BLOCK}\n"
                      'echo "given $(<"$to_shrink")"')
            done = subprocess.run(["/bin/bash", "-c", script], capture_output=True, text=True, timeout=30,
                                  env={"PATH": str(home / "bin"), **({"CIVVIS_ENGINE_CHECKS": setting} if setting else {})})
            self.assertEqual(done.returncode, 0, done.stderr)
            said, given = done.stdout.rsplit("given ", 1)
            return said, given.strip()

    def test_the_engine_without_the_messages_is_shrunk(self):
        said, given = self.run_block(node='[ "$1" = "' + str(TOOL) + '" ] && echo "$(<"$2") without" > "$3"')
        self.assertEqual(given, "engine without")
        self.assertNotIn("::warning::", said)
        self.assertRegex(PUBLISH, r'shrink=\(wasm-opt [^\n]* "\$to_shrink"\)')

    def test_an_engine_with_them_is_published_if_need_be(self):
        said, given = self.run_block(node='echo half > "$3"; exit 1')
        self.assertEqual(given, "engine")
        self.assertIn("::warning::", said)
        for without in ({"node": None}, {"node": "exit 9", "setting": "0"}):
            said, given = self.run_block(**without)
            self.assertEqual(given, "engine")
            self.assertNotIn("::warning::", said)


if __name__ == "__main__":
    unittest.main()
