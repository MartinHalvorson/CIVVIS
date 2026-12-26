"""Every memory instruction leaves the same bytes in WebAssembly and in the Workshop's Lua.

Each load and store runs with every alignment it can claim, at the edges of
words, pages and the memory itself, before and after the memory grows. Seats
share the code and the initial data and nothing else.
"""
from __future__ import annotations

from pathlib import Path
import random
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control.planner.wasm import MEMORY  # noqa: E402
import test_workshop_planner as bench  # noqa: E402
from test_workshop_planner import F32, F64, I32, I64, ROOT, access, const, get, i32  # noqa: E402

PAGE = 65536
EDGE = 3 * PAGE                 # where the memory ends at first


def natural(name: str) -> int:
    """log2 of an access's bytes, from its name."""
    for size, bits in enumerate(("8", "16", "32", "64")):
        if name[4:].lstrip("loadstre").startswith(bits):
            return size
    return 2 if name[1:3] == "32" else 3


class Memory(unittest.TestCase):
    @bench.TOOLS
    def test_every_access_and_bulk_instruction(self):
        rng = random.Random(0xCAFE)
        module = bench.Builder(bytes(i % 251 for i in range(4096)))
        window = bench.WINDOW = (1, EDGE - 2)       # neither end at a word
        self.addCleanup(setattr, bench, "WINDOW", (bench.DATA, 4096))
        roots, bulk = [], {}
        for i, name in enumerate(MEMORY):
            ty = {"i32": I32, "i64": I64, "f32": F32, "f64": F64}[name[:3]]
            for hint in range(natural(name) + 1):
                for offset in (0, 40):
                    op = access(0x28 + i, hint, offset)
                    if "load" in name:
                        code = get(0) + op
                        if ty in (F32, F64):        # the data hold no NaN, see below
                            code += b"\xbc" if ty == F32 else b"\xbd"
                        code += b"\xad" if ty in (I32, F32) else b""
                    else:
                        value = {I32: get(1) + b"\xa7", I64: get(1), F32: get(3), F64: get(2)}[ty]
                        code = get(0) + value + op + get(1)
                    roots.append((module.add(ROOT, I64, [], code), hint, offset, natural(name)))
        low, high = get(1) + b"\xa7", get(1) + const(I64, 32) + b"\x88\xa7"
        # What a copy or fill leaves: the words around its first, middle and last bytes.
        half, look = high + i32(1) + b"\x76", b""
        for at in (b"", half + b"\x6a", half + i32(-8) + b"\x6a\x6a", high + b"\x6a", high + i32(-8) + b"\x6a\x6a"):
            look += const(I64, 7) + b"\x89" + get(0) + at + i32(1) + b"\x6b" + i32(-8) + b"\x71" + access(0x29, 3) + b"\x85"
        bulk["copy"] = module.add(ROOT, I64, [], get(0) + low + high + b"\xfc\x0a\x00\x00" + get(1) + look)
        bulk["fill"] = module.add(ROOT, I64, [], get(0) + low + high + b"\xfc\x0b\x00" + get(1) + look)
        bulk["grow"] = module.add(ROOT, I64, [], get(0) + b"\x40\x00\xad")
        bulk["size"] = module.add(ROOT, I64, [], b"\x3f\x00\xad")
        asked = []

        def ask(seat, root, a, b=0, c=0.0, d=0.0):
            asked.append((seat, struct.pack("<IIQdf", root + 1, a, b, c, d) + bytes(4)))

        def accesses(seat, end, rounds):
            for _ in range(rounds):
                for root, hint, offset, size in roots:
                    edge = rng.choice((8, 4096, PAGE, bench.DATA + 64, bench.DATA + 2048, EDGE - PAGE, EDGE, end, end))
                    at = edge + rng.randint(-20, 12)
                    at = min(at, end - (1 << size)) - offset >> hint << hint
                    if at < 0 or bench.REQUEST - 60 < at + offset < bench.REQUEST + 40:
                        continue
                    ask(seat, root, at, rng.getrandbits(64), rng.choice((-1.5, 2.0**-1074, 1e300, -0.0)),
                        rng.choice((0.5, -2.0**-149, 3e38)))

        def moves(seat, end):
            top = bench.DATA + 5000          # above the request
            for _ in range(400):
                n = rng.choice((0, 0, 1, 2, 3, 4, 5, 7, 8, 12, 31, 64, 257, 4109, 20_000))
                to, source = (rng.choice((top + rng.randrange(40), 24 + rng.randrange(8), end - n - rng.randrange(9)))
                              for _ in "ab")
                ask(seat, bulk["copy"], to, source + (n << 32))
                n = rng.choice((0, 0, 1, 2, 3, 4, 5, 7, 8, 9, 63, 4200, 20_000))
                ask(seat, bulk["fill"], rng.choice((top + rng.randrange(40), end - n)), rng.getrandbits(32) + (n << 32))

        # Two seats, in turns. One grows to the most the module allows.
        for seat in (0, 1):
            accesses(seat, EDGE, 2)
            moves(seat, EDGE)
        ask(0, bulk["grow"], 0)
        ask(0, bulk["grow"], 1)
        ask(0, bulk["grow"], 7)
        ask(0, bulk["grow"], bench.PAGES[1] - 4)
        ask(0, bulk["grow"], 1)
        ask(0, bulk["size"], 0)
        ask(1, bulk["size"], 0)
        grown = bench.PAGES[1] * PAGE
        accesses(0, grown, 4)
        moves(0, grown)
        accesses(1, EDGE, 1)
        asked += [(0, bytes(32) + tail) for tail in (b"", b"\xff", b"\x80\x81", b"abc")]     # requests end anywhere
        # Past the end a bulk instruction traps, and the seat starts afresh.
        for seat, end in ((1, EDGE), (0, grown), (1, EDGE)):
            ask(seat, bulk["fill" if seat else "copy"], end - 3, bench.DATA + (4 << 32))
        ask(1, bulk["copy"], bench.DATA, EDGE - 3 + (4 << 32))
        ask(1, bulk["grow"], 1)
        asked += [(1, bytes(32)), (0, bytes(32))]
        ask(0, bulk["size"], 0)
        answers = bench.compare(bench.finish(module), asked)
        self.assertEqual(answers.count("trap"), 4)
        self.assertEqual(len(answers[-3]), 2 * window[1])


if __name__ == "__main__":
    unittest.main()
