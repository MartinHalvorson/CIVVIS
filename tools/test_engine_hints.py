#!/usr/bin/env python3
"""The engine says which of its branches are rare: how they are counted, what
is said, and what a publish does with it (tools/engine_hints.mjs)."""

from __future__ import annotations

import json
import re
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOOL = ROOT / "tools" / "engine_hints.mjs"
PUBLISH = (ROOT / "beta" / "publish.sh").read_text(encoding="utf-8")


def section(number: int, *body: int) -> bytes:
    return bytes([number, len(body), *body])


#: `go(n)`: n times round a loop, with an `if` that is true once; and before
#: it a function that takes nothing, has variables of its own and a `br_if`
#: that is never taken.
IDLE = [0x01, 0x03, 0x7e,                                    # three 64-bit variables
        0x02, 0x40, 0x41, 0x00, 0x0d, 0x00, 0x0b, 0x0b]      # block { 0; br_if 0 }
GO = [0x01, 0x01, 0x7f,                                      # one more variable, i
      0x03, 0x40,                                            # loop
      0x10, 0x00,                                            #   idle()
      0x20, 0x01, 0x45, 0x04, 0x40, 0x01, 0x0b,              #   if (i == 0) { nop }
      0x20, 0x01, 0x41, 0x01, 0x6a, 0x22, 0x01,              #   i = i + 1
      0x20, 0x00, 0x49, 0x0d, 0x00, 0x0b,                    #   if (i < n) go on
      0x20, 0x01, 0x0b]                                      # i
MODULE = b"".join([
    b"\0asm\x01\0\0\0",
    section(1, 2, 0x60, 0, 0, 0x60, 1, 0x7f, 1, 0x7f),
    section(3, 2, 0, 1),
    section(5, 1, 0, 1),
    section(6, 1, 0x7f, 1, 0x41, 7, 0x0b),
    section(7, 2, 2, *b"go", 0, 1, 6, *b"memory", 2, 0),
    section(10, 2, len(IDLE), *IDLE, len(GO), *GO),
    section(0, 4, *b"last", 1, 2),
])


@unittest.skipUnless(shutil.which("node"), "needs node, as publishing the engine does")
class TheRareBranches(unittest.TestCase):
    def node(self, script: str, module: bytes = MODULE) -> object:
        """What `script` prints, given the tool as `tool` and the module as `bytes`."""
        program = (f"import * as tool from {json.dumps(TOOL.as_uri())};\n"
                   f"const bytes = Buffer.from({json.dumps(module.hex())}, 'hex');\n{script}")
        done = subprocess.run(["node", "--input-type=module", "-e", program], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr)
        return json.loads(done.stdout)

    COUNTED = """
        const {module, where} = tool.counting(bytes);
        const {exports} = (await WebAssembly.instantiate(module, {})).instance;
        exports.__branch_counts.value = 1024;
        const answer = exports.go(5000);
        const counts = new Uint32Array(exports.memory.buffer.slice(1024, 1024 + where.length * 8));
    """

    def test_a_branch_is_counted_each_way_and_the_code_does_what_it_did(self):
        read = self.node(self.COUNTED + "console.log(JSON.stringify({where, answer, counts: [...counts]}));")
        self.assertEqual(read["answer"], 5000)
        # Function 0's br_if, never taken; function 1's `if`, true the first
        # time; its br_if, false the last time. False first, then true.
        self.assertEqual(read["counts"], [5000, 0, 4999, 1, 1, 4999])
        self.assertEqual([which for which, _ in read["where"]], [0, 1, 1])
        for (which, offset), kind in zip(read["where"], (0x0d, 0x04, 0x0d)):
            self.assertEqual((IDLE, GO)[which][offset], kind)

    def test_the_counters_stand_clear_of_everything_the_engine_has(self):
        read = self.node("""
            const {module, where} = tool.counting(bytes);
            const {exports} = (await WebAssembly.instantiate(module, {})).instance;
            const had = exports.memory.buffer.byteLength;
            new Uint8Array(exports.memory.buffer).fill(0xaa);
            const first = tool.placeCounters(exports, where.length);
            exports.go(5000);
            const now = exports.memory.buffer;
            console.log(JSON.stringify({had, first, room: now.byteLength - first,
              touched: new Uint8Array(now, 0, had).filter(byte => byte !== 0xaa).length,
              counts: [...new Uint32Array(now, first, where.length * 2)]}));""")
        self.assertEqual(read, {"had": 65536, "first": 65536, "room": 65536, "touched": 0,
                                "counts": [5000, 0, 4999, 1, 1, 4999]})

    def test_the_counters_are_placed_before_the_engine_runs(self):
        # Its first call is counted, and at address 0 the counts went into the
        # rules it had not read yet: 21 publishes of 22 had no hints.
        played = TOOL.read_text(encoding="utf-8").split("async function played(", 1)[1]
        self.assertLess(played.index("placeCounters(wasm, branchCount)"), played.index("wasm.civvis_"))

    def test_the_hints_go_before_the_code_and_change_nothing_else(self):
        made = self.node(self.COUNTED + """
            const made = tool.hinted(bytes, tool.hints(where, counts));
            console.log(JSON.stringify({made: made.toString('hex'), valid: WebAssembly.validate(made),
              again: Buffer.compare(tool.hinted(made, tool.hints(where, counts)), made)}));""")
        name = b"metadata.code.branch_hint"
        idle, first, last = IDLE.index(0x0d), GO.index(0x04), GO.index(0x0d)
        body = bytes([len(name), *name, 2,
                      0, 1, idle, 1, 0,                      # function 0: one, unlikely
                      1, 2, first, 1, 0, last, 1, 1])        # function 1: one unlikely, one likely
        code = MODULE.index(section(10, 2, len(IDLE), *IDLE, len(GO), *GO))
        self.assertEqual(bytes.fromhex(made["made"]), MODULE[:code] + section(0, *body) + MODULE[code:])
        self.assertTrue(made["valid"])
        self.assertEqual(made["again"], 0, "an engine that has hints is given these in place of them")

    def test_a_branch_hardly_come_to_or_without_a_rare_side_is_left_out(self):
        found = self.node("""
            const where = [[4, 9], [3, 20], [3, 31], [3, 40], [3, 52]];
            const counts = [2999, 0, 100, 2900, 2000, 1000, 0, 90000, 96000, 4000];
            console.log(JSON.stringify(tool.hints(where, counts)));""")
        # Too few; 3% the other way; a third the other way; never the other way; 4%.
        self.assertEqual(found, [[3, [[20, 1], [40, 1], [52, 0]]]])

    def test_every_kind_of_instruction_is_passed_over_at_its_own_length(self):
        # Their numbers are 0x0d and 0x04 where they can be: a branch's own
        # bytes, for a reader that has lost its place to find.
        kinds = {
            "memory.fill": [0x41, 0x0d, 0x41, 0x04, 0x41, 0x04, 0xfc, 0x0b, 0],
            "memory.copy": [0x41, 0x0d, 0x41, 0x04, 0x41, 0x04, 0xfc, 0x0a, 0, 0],
            "elem.drop": [0xfc, 0x0d, 0x0d],
            "table.copy": [0x41, 0, 0x41, 0, 0x41, 0, 0xfc, 0x0e, 0x0d, 0x0d],
            "f32.const": [0x43, *[0x0d] * 4, 0x1a],
            "f64.const": [0x44, *[0x0d] * 8, 0x21, 0x0d],
            "i64.const": [0x42, 0x8d, 0x84, 0x04, 0x1a],
            "load and store": [0x41, 0, 0x41, 0, 0x28, 2, 0x8d, 0x04, 0x36, 2, 0x0d],
            "trunc_sat": [0x44, *[0x04] * 8, 0xfc, 3, 0x1a],
            "br_table": [*[0x02, 0x40] * 14, 0x41, 0, 0x0e, 2, 0x0d, 0x0d, 0x0d, *[0x0b] * 14],
            "call_indirect": [0x41, 0x0d, 0x41, 0, 0x11, 1, 0, 0x1a],
            "select of a type": [0x41, 0x0d, 0x41, 0x04, 0x41, 0, 0x1c, 1, 0x7f, 0x1a],
            "memory.size and grow": [0x3f, 0, 0x40, 0, 0x1a],
            "global and local": [0x23, 0, 0x24, 0],
            "vectors": [0xfd, 0x0c, *[0x0d] * 16, 0xfd, 0x15, 0x0d, 0x1a, 0x41, 0, 0xfd, 0, 4, 0x0d, 0x1a],
        }
        for name, bytes_ in kinds.items():
            with self.subTest(name):
                body = [1, 14, 0x7c, *bytes_, 0x02, 0x40, 0x41, 0, 0x0d, 0, 0x0b, 0x0b]
                module = b"".join([
                    b"\0asm\x01\0\0\0", section(1, 2, 0x60, 0, 0, 0x60, 1, 0x7f, 1, 0x7f), section(3, 1, 0),
                    section(4, 14, *[0x70, 0, 1] * 14), section(5, 1, 0, 1), section(6, 1, 0x7f, 1, 0x41, 0, 0x0b),
                    section(7, 1, 1, *b"f", 0, 0), section(9, 14, *[1, 0, 0] * 14), section(10, 1, len(body), *body)])
                read = self.node("""
                    const {module, where} = tool.counting(bytes);
                    console.log(JSON.stringify({where, before: WebAssembly.validate(bytes), after: WebAssembly.validate(module)}));""", module)
                self.assertEqual(read, {"where": [[0, len(body) - 4]], "before": True, "after": True})

    def test_an_instruction_it_does_not_know_stops_it(self):
        # 0x06 (`try`) among a function's code.
        for wrong in (MODULE.replace(bytes([0x04, 0x40, 0x01]), bytes([0x06, 0x40, 0x01])), b"\0asm\x02\0\0\0", MODULE[:-3]):
            said = self.node("let said = ''; try { tool.counting(bytes); } catch (error) { said = error.message; }"
                             "console.log(JSON.stringify(said));", wrong)
            self.assertTrue(said)

    def test_it_plays_the_world_the_compilers_record_is_made_of(self):
        ours, theirs = (re.search(r"num_players: .*?force: true", (ROOT / "tools" / name).read_text(encoding="utf-8"), re.S).group(0).split()
                        for name in ("engine_hints.mjs", "engine_profile_play.mjs"))
        self.assertEqual(ours, theirs)


class ThePublish(unittest.TestCase):
    BLOCK = PUBLISH.split("runs from here ---\nif [ \"${CIVVIS_ENGINE_HINTS", 1)[1].split("# --- to here ---", 1)[0]

    def run_block(self, *, node: str | None, setting: str = "") -> tuple[str, bytes]:
        """The step, with this for `node`: what it says, and the lane's engine after it."""
        with tempfile.TemporaryDirectory() as folder:
            home = Path(folder)
            for name in ("bin", "out", "scratch"):
                (home / name).mkdir()
            (home / "out" / "civvis.wasm").write_bytes(b"engine")
            (home / "bin" / "mv").symlink_to(shutil.which("mv"))
            (home / "bin" / "cp").symlink_to(shutil.which("cp"))
            if node is not None:
                (home / "bin" / "node").write_text("#!/bin/bash\n" + node)
                (home / "bin" / "node").chmod(0o755)
            script = (f'set -euo pipefail\nrepo_root={ROOT}; out={home}/out; scratch={home}/scratch\n'
                      f'if [ "${{CIVVIS_ENGINE_HINTS{self.BLOCK}')
            done = subprocess.run(["/bin/bash", "-c", script], capture_output=True, text=True, timeout=30,
                                  env={"PATH": str(home / "bin"), **({"CIVVIS_ENGINE_HINTS": setting} if setting else {})})
            self.assertEqual(done.returncode, 0, done.stderr)
            return done.stdout, (home / "out" / "civvis.wasm").read_bytes()

    def test_the_lanes_engine_is_the_one_with_hints(self):
        said, engine = self.run_block(node='[ "$1" = "' + str(TOOL) + '" ] && cp "$2" "$3" && echo " and hints" >> "$3"')
        self.assertEqual(engine, b"engine and hints\n")
        self.assertNotIn("::warning::", said)

    def test_an_engine_without_them_is_published(self):
        said, engine = self.run_block(node='echo half > "$3"; exit 1')
        self.assertEqual(engine, b"engine")
        self.assertIn("::warning::", said)
        for without in ({"node": None}, {"node": "exit 9", "setting": "0"}):
            said, engine = self.run_block(**without)
            self.assertEqual(engine, b"engine")
            self.assertNotIn("::warning::", said)

    def test_nothing_rewrites_the_module_afterwards(self):
        after = PUBLISH.split("tools/engine_hints.mjs\"", 1)[1]
        self.assertNotRegex(after, r"(?m)^[^#\n]*wasm-opt")
        self.assertIn("site_wasm_symbols.py", after, "the record names the engine that is published")


if __name__ == "__main__":
    unittest.main()
