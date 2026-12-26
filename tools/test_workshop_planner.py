"""Execute translated control flow under the same Lua version as Civ VI."""
from __future__ import annotations

import json
from pathlib import Path
import random
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
from civ6_control.planner.wasm import Module  # noqa: E402


def leb(n):
    return bytes([n]) if n < 128 else bytes([128 | (n & 127)]) + leb(n >> 7)


def blob(s):
    return leb(len(s)) + s


def section(n, body):
    return bytes([n]) + blob(body)


def module(program, *, slots=6, image=b'\x00\xff\xfeA"\\0\r\n\x00', imports=False):
    """A tiny, valid planner. Arithmetic programs consume two words of input.

    Write the result back to byte 16. Leave the initial data alone except for
    the exercises in persistent globals and per-seat memory.
    """
    signature = b"\x60\x01\x7f\x01\x7f"
    types = section(1, b"\x02" + signature + b"\x60\x00\x01\x7f")
    functions = section(3, b"\x04\x00\x00\x01\x00")
    table = section(4, b"\x01\x70\x00\x02")
    memory = section(5, b"\x01\x01\x01\x02")
    glob = section(6, b"\x01\x7f\x01\x41\x01\x0b")
    exports = section(7, b"\x04" + b"".join(blob(k) + bytes((t, i)) for k, t, i in (
        (b"input", 0, 0), (b"decide", 0, 1), (b"output_len", 0, 2), (b"memory", 2, 0))))
    elements = section(9, b"\x01\x00\x41\x01\x0b\x01\x03")
    # f3: multiply a word by 37.
    decide = (b"\x01" + leb(slots) + b"\x7f" +
              b"\x41\x10\x28\x02\x00\x21\x01\x41\x14\x28\x02\x00\x21\x02"
              b"\x41\x10" + program + b"\x36\x02\x00\x41\x10\x0b")
    code = section(10, b"\x04" + b"".join(blob(f) for f in (
        b"\x00\x41\x10\x0b", decide, b"\x00\x41\x04\x0b",
        b"\x00\x20\x00\x41\x25\x6c\x0b")))
    data = section(11, b"\x01\x00\x41\x00\x0b" + blob(image))
    imp = section(2, b"\x01\x01m\x01x\x00\x00") if imports else b""
    return (b"\0asm\1\0\0\0" + types + imp + functions + table + memory + glob +
            exports + elements + code + data)


REFERENCE = """
const fs = require("fs"), binary = fs.readFileSync("test.wasm");
const mod = new WebAssembly.Module(binary);
const seats = [0,1].map(_ => new WebAssembly.Instance(mod).exports);
for (const [i,x,y] of JSON.parse(fs.readFileSync(0,"utf8"))) {
  const e = seats[i], offset = e.input(8), mem = new DataView(e.memory.buffer);
  mem.setUint32(offset,x,true);
  mem.setUint32(offset+4,y,true);
  console.log(new DataView(e.memory.buffer).getUint32(e.decide(8),true));
}
"""

REPLAY = """
local file = dofile
function include(name) file(name..".lua") end
local function bytes(n)
    return string.char(n%256,math.floor(n/256)%256,math.floor(n/65536)%256,math.floor(n/16777216))
end
-- Havok does not supply these globals. Generated code must not need them.
_G, rawget, rawset, loadstring, load, require, dofile = nil,nil,nil,nil,nil,nil,nil
include("CivvisPlanner")
assert(CivvisPlanner.version==1 and not CivvisPlannerImage)
local workers={CivvisPlanner.new(1),CivvisPlanner.new(2)}
local function play(seat,x,y)
    return workers[seat+1]:decide(bytes(x)..bytes(y),coroutine.yield)
end
for row in io.lines() do
    local i,a,b=row:match("(%d+) (%d+) (%d+)")
    local co=coroutine.create(play)
    local ok,answer=coroutine.resume(co,tonumber(i),tonumber(a),tonumber(b))
    while ok and coroutine.status(co)~="dead" do ok,answer=coroutine.resume(co) end
    assert(ok,answer)
    assert(#answer==4)
    local l,m,h,t=string.byte(answer,1,4)
    print(l+256*m+65536*h+16777216*t)
end
"""


class ReadModule(unittest.TestCase):
    def test_refuse_unexpected_features(self):
        with self.assertRaisesRegex(ValueError, "host imports"):
            Module.read(module(b"\x41\x01", imports=True))
        with self.assertRaisesRegex(ValueError, "section"):
            Module.read(module(b"\x41\x01") + section(13, b"\0"))
        with self.assertRaisesRegex(ValueError, "truncated"):
            Module.read(module(b"\x41\x01")[:-1])


@unittest.skipUnless(shutil.which("node") and shutil.which("lua5.1"), "needs Node and Lua 5.1")
class PlannerDifferential(unittest.TestCase):
    def check(self, program, *, slots=6, pages=False):
        binary = module(program, slots=slots)
        rng = random.Random(47)
        special = [0, 1, 2, 3, 0x7fffffff, 0x80000000, 0xfffffffe, 0xffffffff]
        samples = [(x % 2, x, y) for x in special for y in special]
        samples += [(i % 2, rng.getrandbits(32), rng.getrandbits(32)) for i in range(128)]
        with tempfile.TemporaryDirectory() as root:
            path = Path(root)
            (path / "test.wasm").write_bytes(binary)
            (path / "replay.lua").write_text(REPLAY)
            expected = subprocess.check_output(["node", "-e", REFERENCE], cwd=path,
                                               input=json.dumps(samples), text=True, timeout=20)
            with patch.object(planner, "MAX_SOURCE", 280000 if pages else planner.MAX_SOURCE):
                payload = planner.render(binary)
            if pages:
                self.assertGreater(len(payload), 2)
            for name, text in payload.items():
                self.assertLess(len(text.encode()), planner.MAX_SOURCE)
                (path / name).write_text(text)
            actual = subprocess.check_output(["lua5.1", "replay.lua"], cwd=path, text=True,
                                             input="".join(f"{i} {a} {b}\n" for i, a, b in samples),
                                             timeout=20)
            self.assertEqual(expected.splitlines(), actual.splitlines())

    def test_missing_data_page_never_arms_the_turn_controller(self):
        # Even a page containing only constants has to register. An include
        # that failed quietly used to leave every function present.
        binary = module(b"\x41\x01", image=bytes(60000))
        with patch.object(planner, "MAX_SOURCE", 50000):
            payload = planner.render(binary)
        self.assertNotIn("F[0]=", payload["CivvisPlanner0000.lua"])
        with tempfile.TemporaryDirectory() as root:
            for name, text in payload.items():
                (Path(root) / name).write_text(text)
            subprocess.run(["lua5.1", "-e", """
                CivvisPlanner={version=1}
                function include(name)
                    if name~='CivvisPlanner0000' then dofile(name..'.lua') end
                end
                local ok,err=pcall(include,'CivvisPlanner')
                assert(not ok and err:find("missing CIVVIS planner page"))
                assert(not CivvisPlanner and not CivvisPlannerImage)
                """], check=True, cwd=root)

    def test_joins_loops_jumps_and_indirect_calls(self):
        # Loop until n=0. The if produces a value. A conditional break discards
        # the extra zero but carries the result out of its enclosing block.
        self.check(bytes.fromhex("""
            20 02 41 0f 71 21 03
            02 7f 03 40
              41 00 20 01 20 03 45 0d 01 1a 1a
              20 01 41 01 71
              04 7f 20 01 41 01 11 00 00
              05 20 01 10 03 20 02 6a 0b
              21 01 20 03 41 01 6b 21 03 0c 00
            0b 00 0b
        """))

    def test_switch_and_return(self):
        self.check(bytes.fromhex("""
            02 40 02 40 02 40
                20 02 0e 03 00 01 00 02
            0b 41 02 21 01 0c 01
            0b 20 01 41 01 6a 21 01
            0b 20 01
        """))

    def test_stack_slot_reuse_and_state(self):
        # Two loads, add their values lazily, then another load in the slot
        # that formerly held the second operand. Mutate memory and a global.
        self.check(bytes.fromhex("""
            41 00 28 02 00 41 04 28 02 00 6a 41 03 28 00 00 73
            23 00 20 01 6a 24 00 23 00 6a
            41 03 20 02 36 00 00
        """))

    def test_wide_function_frame_and_chunking(self):
        # Exceed both Lua's local limit and our per-function code limit.
        step = bytes.fromhex("20 01 41 25 6c 20 02 73 21 01")
        self.check(step * 12000 + bytes.fromhex("20 01 22 7f"), slots=230, pages=True)

    def test_signed_zero_survives_constant_folding(self):
        # f64 -1 * 0, interpreted as bits, shifted to return its sign word.
        # The chunk already interned +0 during local initialization.
        self.check(bytes.fromhex("44 00 00 00 00 00 00 f0 bf 44 00 00 00 00 00 00 00 00 "
                                 "a2 bd 42 20 88 a7"))

    def test_wrapped_shift_and_select(self):
        self.check(bytes.fromhex("""
            20 01 20 02 74 20 01 20 02 76
            20 01 20 02 48 1b 41 08 6b
        """))
