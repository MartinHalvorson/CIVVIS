"""Differential tests for the Workshop planner's Lua linear memory."""
from pathlib import Path
import json
import random
import shutil
import subprocess
import unittest

PLANNER = Path(__file__).parent / "civ6_control" / "planner"
# Encodings 0x28 through 0x3e, independently of the translator.
OPS = """i32_load i64_load f32_load f64_load
i32_load8_s i32_load8_u i32_load16_s i32_load16_u
i64_load8_s i64_load8_u i64_load16_s i64_load16_u i64_load32_s i64_load32_u
i32_store i64_store f32_store f64_store i32_store8 i32_store16 i64_store8 i64_store16 i64_store32""".split()


# Share one real WebAssembly.Memory between one-instruction modules.
# Floats enter and leave Wasm as raw bits through reinterpret instructions.
WASM = r"""
const [ops, cases] = JSON.parse(require("fs").readFileSync(0, "utf8"));
const mem = new WebAssembly.Memory({initial:1, maximum:2});
const bytes = () => new Uint8Array(mem.buffer);
const section = (id, data) => [id, data.length, ...data];
const execute = {};
for (const op of [...ops, "grow", "copy", "fill"]) {
    const wide = op[1] === "6", store = op.includes("store"), load = op.includes("load");
    const bits = wide ? 0x7e : 0x7f;
    const args = [0x7f], body = [0, 0x20, 0];
    if (store || load) {
        if (store) {
            args.push(bits);
            body.push(0x20, 1);
            if (op[0] === "f") body.push(wide ? 0xbf : 0xbe);
        }
        body.push(0x28 + ops.indexOf(op), 0, 0);
        if (load && op[0] === "f") body.push(wide ? 0xbd : 0xbc);
    } else if (op === "grow") {
        body.push(0x40, 0);
    } else {
        args.push(0x7f, 0x7f);
        body.push(0x20, 1, 0x20, 2, 0xfc, op === "copy" ? 10 : 11, 0);
        if (op === "copy") body.push(0);
    }
    if (!load && op !== "grow") body.push(0x41, 0);
    body.push(0x0b);
    const module = new WebAssembly.Module(Uint8Array.from([
        0,97,115,109,1,0,0,0,
        ...section(1, [1, 0x60, args.length, ...args, 1, load ? bits : 0x7f]),
        ...section(2, [1,1,109,1,109,2,1,1,2]), // import m.m, 1-2 pages
        ...section(3, [1,0]), ...section(7, [1,1,102,0,0]),
        ...section(10, [1,body.length,...body])
    ]));
    execute[op] = new WebAssembly.Instance(module, {m:{m:mem}}).exports.f;
}
for (let i=0; i<4111; ++i) bytes()[4083+i] = i % 251;
const out = [];
for (const [op, a, low, high] of cases) {
    const v = op[1] === "6" ? (BigInt(high) << 32n) | BigInt(low) : low;
    try {
        const x = execute[op](a, v, high);
        out.push(String(typeof x === "bigint" ? BigInt.asUintN(64,x) : x >>> 0));
    } catch (e) {
        if (!(e instanceof WebAssembly.RuntimeError)) throw e;
        out.push("trap");
    }
}
console.log(out.join("\n"));
console.log(Buffer.from(mem.buffer).toString("hex"));
"""


LUA = r"""
local N, M = {}, {step = function() end}
local initial, maximum = 1, 2
-- NUMBERS
-- MEMORY
local parts = {}
for i=0,4110 do parts[i+1] = string.char(i % 251) end
local seed = table.concat(parts)
M.init(4083,seed)
local m, peer = M.new(), M.new()
assert(M.read(m,4083,#seed) == seed)
-- A zero must shadow the initial image only for the writing seat. Retain
-- a wide value across many evictions on the other seat, including a
-- misaligned store straddling independently grown pages.
do
    local one, two = M.new(), M.new()
    M.fill(one,4083,0,#seed)
    assert(M.read(one,4083,#seed) == string.rep(string.char(0),#seed))
    assert(M.read(two,4083,#seed) == seed)
    assert(M.grow(one,1)==1 and two.size==1)
    local high = 4294967295
    M.i64_store(one,65533,N.i64(5,high))
    local held = M.i64_load(one,65533)
    assert(held == N.i64(5,high))
    assert(not pcall(M.i64_load,two,65533))
    -- Neither an unaligned nor a word-aligned split store may partially
    -- change the first page before trapping on the missing second page.
    for off=1,7 do
        assert(not pcall(M.i64_store,two,65536-off,held))
        if off<4 then assert(not pcall(M.i32_store,two,65536-off,high)) end
    end
    assert(M.read(two,65528,8)==string.rep(string.char(0),8))
    assert(M.grow(two,1)==1)
    local slots = 16381
    for i=1,32 do
        local lo = 5 + i*slots
        M.i64_store(two,65533,N.i64(lo,high))
        assert(N.lo(M.i64_load(two,65533))==lo)
    end
    assert(held ~= N.i64(5,high))  -- The original pair was evicted.
    assert(N.lo(held)==5 and N.hi(held)==high)
    assert(N.lo(M.i64_load(one,65533))==5)
    assert(N.lo(M.i64_load(two,65533))==5+32*slots)
    local bytes = string.rep(seed,16)
    M.write(one,513,bytes)
    assert(M.read(one,513,#bytes)==bytes)
    assert(M.read(two,4083,#seed)==seed)
end
for line in io.lines() do
    local op, a, lo, hi = line:match("(%S+) (%d+) (%d+) (%d+)")
    a, lo, hi = tonumber(a), tonumber(lo), tonumber(hi)
    local v = lo
    if op:sub(1,3) == "i64" then v = N.i64(lo,hi)
    elseif op == "f64_store" then v = N.f64_reinterpret_i64(N.i64(lo,hi))
    elseif op == "f32_store" then v = N.f32_reinterpret_i32(lo) end
    local ok, got = pcall(assert(M[op], op), m, a, v, hi)
    if not ok then
        assert(got:find("out of bounds"), got)
        print("trap")
    else
        if op == "f32_load" then got = N.i32_reinterpret_f32(got) end
        if op == "f64_load" then got = N.i64_reinterpret_f64(got) end
        print(string.format("%.0f %.0f", N.lo(got or 0), N.hi(got or 0)))
    end
end
for _, other in ipairs({peer, M.new()}) do
    assert(M.read(other,4083,#seed) == seed and other.limit == 65536)
    assert(M.read(other,0,4083) == string.rep(string.char(0),4083))
end
assert(not pcall(M.write, m, m.limit-3, "four"))
assert(not pcall(M.read, m, m.limit+1, 0))
local hex = M.read(m,0,m.limit):gsub(".",function(c) return string.format("%02x",string.byte(c)) end)
print(hex)
"""


def operations(trials):
    rng = random.Random(0xCAFE)
    limit = 65536
    for growth in (1, 0):
        if limit > 65536:
            # Long aligned memmoves must split at both source and target
            # page boundaries while respecting the direction of overlap.
            yield "copy", 61440, 4084, 4108
            yield "copy", 61444, 61440, 32768
            yield "copy", 49152, 61444, 32768
            yield "copy", 65532, 65528, 24576
            yield "copy", 65528, 65532, 24576
            yield "fill", 65532, 0xAB, 32768
        # Include both directions of overlapping memmove and unaligned
        # accesses straddling leaf, Wasm page and allocation boundaries.
        for d, s in ((4093, 4091), (4091, 4093), (8191, 8191), (5, 4095)):
            yield "copy", d, s, 4109
        for at, length in ((0, 4096), (4093, 8193), (limit - 1, 2), (limit, 0), (limit + 1, 0)):
            yield "fill", at, 0x101FE, length
            yield "copy", at, 0, length
            yield "copy", 0, at, length
        for addr in [0, 1, 2, 3, 4093, 4095, 65533, 65535, limit, limit+1, 0xFFFFFFFF]:
            for op in OPS[14:] + OPS[:14]:
                yield op, addr, 0xAC01F080, 0xF34090AE
        for _ in range(trials):
            op = rng.choice([*OPS, "fill", "copy"])
            addr = rng.choice([rng.randrange(limit), rng.randrange(1, 17)*4096 - rng.randrange(9),
                               limit - rng.randrange(10)])
            if op in ("fill", "copy"):
                yield op, addr, rng.randrange(limit), rng.randrange(255)
                continue
            lo, hi = rng.getrandbits(32), rng.getrandbits(32)
            # Lua canonicalizes NaNs. Avoid persisting arbitrary NaN payloads.
            if op == "f32_store" and lo & 0x7FFFFFFF > 0x7F800000:
                lo = 0x7FC00000
            if op == "f64_store" and hi & 0x7FF00000 == 0x7FF00000:
                hi, lo = 0x7FF80000, 0
            yield op, addr, lo, hi
        for count in (0, 0xFFFFFFFF, growth, 1):
            yield "grow", count, 0, 0
        limit += growth * 65536
    yield "fill", 4096, 0, 4096
    yield "fill", 65536, 0, 4096


def compare(trials=1500):
    cases = list(operations(trials))
    script = LUA.replace("-- NUMBERS", (PLANNER / "Numbers.lua").read_text(encoding="utf-8"))
    script = script.replace("-- MEMORY", (PLANNER / "Memory.lua").read_text(encoding="utf-8"))
    lines = "".join(f"{op} {a} {lo} {hi}\n" for op, a, lo, hi in cases)
    actual = subprocess.run(["lua5.1", "-e", script], input=lines, text=True,
                            stdout=subprocess.PIPE, check=True).stdout.splitlines()
    expected = subprocess.run(["node", "-e", WASM], input=json.dumps([OPS, cases]), text=True,
                              stdout=subprocess.PIPE, check=True).stdout.splitlines()
    assert len(actual) == len(expected) == len(cases) + 1
    for i, (want, got) in enumerate(zip(expected[:-1], actual[:-1])):
        if got != "trap":
            lo, hi = map(int, got.split())
            got = str(lo + (hi << 32))
        if got == want:
            continue
        op = cases[i][0]
        if got != "trap" and want != "trap" and op in ("f32_load", "f64_load"):
            bits, inf = (32, 0x7F800000) if op == "f32_load" else (64, 0x7FF0000000000000)
            if all(int(x) % (1 << (bits-1)) > inf for x in (want, got)):
                continue
        raise AssertionError(f"case {i} {cases[i]} expected {want}, got {got}")
    assert len(actual[-1]) == len(expected[-1]) == 2 * 131072
    if actual[-1] != expected[-1]:
        offset = next(i for i, (a,b) in enumerate(zip(actual[-1],expected[-1])) if a != b) // 2
        raise AssertionError(f"first different byte at {offset}")
    return len(cases)


class PlannerMemoryTest(unittest.TestCase):
    @unittest.skipUnless(shutil.which("lua5.1") and shutil.which("node"), "requires Lua 5.1 and Node")
    def test_linear_memory_against_webassembly(self):
        self.assertGreater(compare(), 3000)


if __name__ == "__main__":
    unittest.main()
