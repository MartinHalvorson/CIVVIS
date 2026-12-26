"""Compare the Workshop planner's Lua 5.1 numbers to native WebAssembly.

A one-instruction module per opcode accepts and returns bit patterns. The
browser engine therefore sees exactly the same input as the Lua runtime,
even for subnormals and 64-bit integers that JavaScript Numbers cannot hold.
"""
from pathlib import Path
import json
import random
import shutil
import struct
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control.planner.lower import numeric  # noqa: E402


SOURCE = Path(__file__).parent / "civ6_control" / "planner" / "Numbers.lua"


def instructions():
    """Opcode, helper name, operand type, result type, operand count."""
    for kind, code in (("i32", 0x45), ("i64", 0x50)):
        yield code, kind + "_eqz", kind, "i32", 1
        for i, name in enumerate("eq ne lt_s lt_u gt_s gt_u le_s le_u ge_s ge_u".split(), 1):
            yield code + i, kind + "_" + name, kind, "i32", 2
    for kind, code in (("f32", 0x5B), ("f64", 0x61)):
        for i, name in enumerate("eq ne lt gt le ge".split()):
            yield code + i, kind + "_" + name, kind, "i32", 2
    integer = "clz ctz popcnt add sub mul div_s div_u rem_s rem_u and or xor shl shr_s shr_u rotl rotr"
    floating = "abs neg ceil floor trunc nearest sqrt add sub mul div min max copysign"
    for kind, code in (("i32", 0x67), ("i64", 0x79), ("f32", 0x8B), ("f64", 0x99)):
        integral = kind.startswith("i")
        for i, name in enumerate((integer if integral else floating).split()):
            yield code + i, kind + "_" + name, kind, kind, 1 if i < (3 if integral else 7) else 2
    conversions = """
        i32_wrap_i64 i32_trunc_f32_s i32_trunc_f32_u i32_trunc_f64_s i32_trunc_f64_u
        i64_extend_i32_s i64_extend_i32_u i64_trunc_f32_s i64_trunc_f32_u i64_trunc_f64_s i64_trunc_f64_u
        f32_convert_i32_s f32_convert_i32_u f32_convert_i64_s f32_convert_i64_u f32_demote_f64
        f64_convert_i32_s f64_convert_i32_u f64_convert_i64_s f64_convert_i64_u f64_promote_f32
        i32_reinterpret_f32 i64_reinterpret_f64 f32_reinterpret_i32 f64_reinterpret_i64
        i32_extend8_s i32_extend16_s i64_extend8_s i64_extend16_s i64_extend32_s
    """
    for code, name in enumerate(conversions.split(), 0xA7):
        dst, _, src, *_ = name.split("_")
        yield code, name, dst if code >= 0xC0 else src, dst, 1
    for code in range(8):
        dst = "i64" if code & 4 else "i32"
        src = "f64" if code & 2 else "f32"
        yield [0xFC, code], dst + "_trunc_sat_" + src + ("_u" if code & 1 else "_s"), src, dst, 1


# Each tiny function has one parameter per operand. Use reinterpret
# instructions inside Wasm so no float ever crosses the JS boundary.
WASM = r"""
const data = JSON.parse(require("fs").readFileSync(0, "utf8"));
const bits = x => x.endsWith("32") ? 0x7f : 0x7e;
const section = (id, contents) => [id, contents.length, ...contents];
const output = [];
for (const [opcode, name, src, dst, n, vectors] of data) {
    const signature = [1, 0x60, n, ...Array(n).fill(bits(src)), 1, bits(dst)];
    const body = [0]; // no locals
    for (let i = 0; i < n; ++i) {
        body.push(0x20, i);
        if (src[0] === "f") body.push(src === "f32" ? 0xbe : 0xbf);
    }
    body.push(...[opcode].flat());
    if (dst[0] === "f") body.push(dst === "f32" ? 0xbc : 0xbd);
    body.push(0x0b);
    const module = new WebAssembly.Module(Uint8Array.from([
        0, 97, 115, 109, 1, 0, 0, 0, ...section(1, signature), ...section(3, [1, 0]),
        ...section(7, [1, 1, 102, 0, 0]), ...section(10, [1, body.length, ...body])
    ]));
    const f = new WebAssembly.Instance(module).exports.f;
    const decode = src.endsWith("32") ? Number : BigInt;
    for (const args of vectors) {
        try {
            const v = f(...args.map(decode));
            output.push(String(dst.endsWith("32") ? v >>> 0 : BigInt.asUintN(64, v)));
        } catch (err) {
            if (!(err instanceof WebAssembly.RuntimeError)) throw err;
            output.push("trap");
        }
    }
}
console.log(output.join("\n"));
"""


LUA = r"""
local N = {}
do
-- NUMBERS
end
local function input(fmt, l, h)
    if fmt == "i32" then return l end
    if fmt == "i64" then return N.i64(l, h) end
    if fmt == "f32" then return N.f32_reinterpret_i32(l) end
    return N.f64_reinterpret_i64(N.i64(l, h))
end
for line in io.lines() do
    local name, src, dst, al, ah, bl, bh = line:match("(%S+) (%S+) (%S+) (%d+) (%d+) (%d+) (%d+)")
    local a, b = input(src, tonumber(al), tonumber(ah)), input(src, tonumber(bl), tonumber(bh))
    local ok, v = pcall(assert(N[name], name), a, b)
    if not ok then
        assert(v:find("integer overflow") or v:find("integer divide by zero")
            or v:find("invalid conversion to integer"), v)
        print("trap")
    else
        if dst == "f32" then v = N.i32_reinterpret_f32(v) end
        if dst == "f64" then v = N.i64_reinterpret_f64(v) end
        local lo, hi = N.lo(v), N.hi(v)
        assert(lo >= 0 and lo < 4294967296 and lo % 1 == 0)
        assert(hi >= 0 and hi < 4294967296 and hi % 1 == 0)
        assert((hi < 2097152) == (type(v) == "number"), "noncanonical i64")
        print(string.format("%.0f %.0f", lo, hi))
    end
end
"""


def float_bits(value, width):
    return int.from_bytes(struct.pack("<f" if width == 32 else "<d", value), "little")


def is_nan(v, width):
    if not isinstance(v, int):
        return False
    return v % (1 << (width - 1)) > float_bits(float("inf"), width)


def vectors(src, count, rng, trials):
    width = int(src[1:])
    mask = (1 << width) - 1
    if src.startswith("i"):
        samples = [0, 1, 2, 3, 7, 8, 15, 16, 31, 32, 33, 63, 64, 65, mask]
        for n in (7, 15, 21, 24, 31, 32, 37, 52, 53, 63):
            if n < width:
                samples.extend([(1 << n) + off for off in (-1, 0, 1)])
        if width == 64:
            samples.extend([(1 << 63) + (1 << 39) + off for off in (-1, 0, 1)])
    else:
        samples = [float_bits(x, width) for x in (0., -0., .5, -.5, 1.5, -2.5, float("inf"),
                                                  -float("inf"), float("nan"))]
        for x in (1, 1 << 31, 1 << 32, 1 << 63, 1 << 64, 2 ** -126):
            for sign in (1, -1):
                samples.extend([float_bits(sign * x, width) + off for off in (-1, 0, 1)])
        samples.extend([1, mask, 1 << (width - 1) | 1, float_bits(float("inf"), width) - 1])
    for i, a in enumerate(samples):
        yield (a,) if count == 1 else (a, samples[-1 - i])
    if count == 2:
        for b in samples:
            yield mask, b
        yield 1 << (width - 1), mask
        yield 0, 0
        yield 0, 1 << (width - 1)
    for _ in range(trials):
        yield tuple(rng.getrandbits(rng.randint(1, width) if rng.randrange(2) else width)
                    for _ in range(count))


def compare(trials=64):
    rng = random.Random(0xC1_66)
    batches, lines, cases = [], [], []
    for code, name, src, dst, count in instructions():
        args = list(vectors(src, count, rng, trials))
        if name.endswith("_copysign"):
            # A NaN sign source is canonicalized to positive in the Lua runtime.
            width = int(src[1:])
            args = [(a, float_bits(float("nan"), width) if is_nan(b, width) else b) for a, b in args]
        batches.append([code, name, src, dst, count, [[str(v) for v in pair] for pair in args]])
        for pair in args:
            a, b = pair[0], pair[1] if count == 2 else 0
            lines.append(f"{name} {src} {dst} {a % 2**32} {a >> 32} {b % 2**32} {b >> 32}")
            cases.append((name, src, dst, pair))
    expected = subprocess.run(["node", "-e", WASM], input=json.dumps(batches), text=True,
                              stdout=subprocess.PIPE, check=True).stdout.splitlines()
    script = LUA.replace("-- NUMBERS", SOURCE.read_text(encoding="utf-8"))
    actual = subprocess.run(["lua5.1", "-e", script], input="\n".join(lines) + "\n", text=True,
                            stdout=subprocess.PIPE, check=True).stdout.splitlines()
    assert len(expected) == len(actual) == len(cases)
    for case, want, got in zip(cases, expected, actual):
        name, src, dst, args = case
        want = int(want) if want != "trap" else want
        if got != "trap":
            lo, hi = map(int, got.split())
            got = lo + (hi << 32)
        if got == want:
            continue
        # The payload of a NaN in a Lua number cannot be inspected.
        if dst.startswith("f") or "_reinterpret_f" in name:
            width = int(dst[1:])
            if is_nan(got, width) and is_nan(want, width):
                continue
        raise AssertionError(f"{name}{args} expected {want}, got {got}")
    return len(cases)


class PlannerNumbersTest(unittest.TestCase):
    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_byte_search_matches_the_original_word_expression(self):
        high = str(0x80808080)
        difference = numeric("i32_sub", [str(0x01010100), "v3"])
        combined = numeric("i32_or", [difference, "v3"])
        masked = numeric("i32_and", [combined, high])
        eq = numeric("i32_eq", [masked, high])
        ne = numeric("i32_ne", [masked, high])
        self.assertNotIn("N.", eq)
        # A different register in the OR must take the general path.
        other = numeric("i32_or", [difference, "v2"])
        alternate = numeric("i32_and", [other, high])
        self.assertIn("N.", numeric("i32_eq", [alternate, high]))
        values = []
        for shift in range(0, 32, 8):
            for fill in (0, 1, 2, 127, 128, 129, 254, 255):
                for byte in range(256):
                    x = (fill * 0x01010101) ^ ((fill ^ byte) << shift)
                    match = (((0x01010100 - x) | x) & 0x80808080) == 0x80808080
                    values.append(f"{x} {int(match)} {x & 0x22222222} {x & 0x80808080}")
        program = "local N={}\n" + SOURCE.read_text(encoding="utf-8") + f"""
for row in io.lines() do
    local v3, expected, quote, high = row:match("(%d+) (%d+) (%d+) (%d+)")
    v3, expected = tonumber(v3), tonumber(expected)
    assert({eq} == expected)
    assert({ne} == 1-expected)
    assert(N.i32_and(v3,572662306) == tonumber(quote))
    assert(N.i32_and(v3,2155905152) == tonumber(high))
end
"""
        subprocess.run(["lua5.1", "-e", program], input="\n".join(values), text=True, check=True)

    @unittest.skipUnless(shutil.which("lua5.1") and shutil.which("node"), "requires Lua 5.1 and Node")
    def test_every_numeric_instruction_against_webassembly(self):
        self.assertEqual(len(list(instructions())), 136)
        self.assertGreater(compare(), 12000)


if __name__ == "__main__":
    unittest.main()
