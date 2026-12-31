"""Check sorted key comparisons against the original Wasm, including live order bytes."""
import itertools
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control.planner.emit import Output  # noqa: E402
from civ6_control.planner.lower import Block, lower  # noqa: E402
from civ6_control.planner.ordering import ORDER, compare_keys  # noqa: E402
from civ6_control.planner.wasm import Module  # noqa: E402
from test_workshop_planner import (  # noqa: E402
    Builder, F64, I32, I64, ROOT, TOOLS, compare, const, finish, get, i32, put, questions, tee,
)


def search(signed, pair, less, live):
    """Two tests of (a > b) - (a < b), as a byte or a full word then a byte."""
    def order(a, b):
        greater, smaller = (b"\x4a", b"\x48") if signed else (b"\x4b", b"\x49")
        return a + b + greater + a + b + smaller + b"\x6b"

    a, b, c = get(0), get(4), get(5)
    setup = get(1) + b"\xa7" + put(4) + get(1) + const(I64, 32) + b"\x88\xa7" + put(5)
    mask = i32(255) + b"\x71"
    if pair:
        # Compare (a, c) with (b, b). Either arm may supply the result.
        first = (a + b + b"\x46\x04\x40" + order(c, b) + put(6)
                 + b"\x05" + order(a, b) + put(6) + b"\x0b" + get(6))
        second = get(6) + mask
    else:
        first, second = order(a, b) + mask + tee(6), get(6)
    test = (first + i32(1) + b"\x46\x04\x7f" + i32(23) + b"\x05"
            + second + i32(255 if less else 0) + b"\x46\x04\x7f" + i32(17)
            + b"\x05" + i32(33) + b"\x0b\x0b")
    return setup + test + (get(6) + b"\x6a" if live else b"") + b"\xad"


class Ordering(unittest.TestCase):
    @TOOLS
    def test_signed_unsigned_and_either_key_word(self):
        module = Builder()
        cases = list(itertools.product((False, True), repeat=4))
        roots = [module.add(ROOT, I64, [I32] * 3, search(*case)) for case in cases]
        binary = finish(module)
        program = Module.read(binary)
        for root, case in zip(roots, cases, strict=True):
            blocks = Output(lower(program, root)).blocks
            self.assertEqual(any(ORDER in line for b in blocks for line in b.lines), case[-1], case)
        edges = (0, 1, 255, 256, 2**31 - 1, 2**31, 2**32 - 1)
        requests = [(0, struct.pack("<IIII", root + 1, a, b, c) + bytes(16))
                    for root in roots for a, b, c in itertools.product(edges, repeat=3)]
        compare(binary, requests + questions(roots, 17516, 50))

    def test_every_predecessor_must_supply_an_ordering(self):
        done = Block(["return"])
        stop = Block([], [done, done], "(v2%256)==0")
        test = Block([], [done, stop], "v2==1")
        a = Block(["x,y=v0,v1", f"v2={ORDER}"], [test])
        b = Block(["x,y=v1,v0", f"v2={ORDER}"], [test])
        other = Block(["v2=256"], [test])
        compare_keys([a, b, other, test, stop, done], [I32] * 3)
        self.assertEqual(test.condition, "v2==1")
        self.assertEqual(a.lines[-1], f"v2={ORDER}")

    def test_a_shared_stop_or_a_live_temporary_keeps_the_comparison(self):
        done = Block(["return"])
        stop = Block([], [done, done], "v2==0")
        lines = ["x,y=v0,v1", f"s0={ORDER}", "v2=(s0%256)"]
        start = Block(lines.copy(), [done, stop], "v2==1")
        compare_keys([start, Block([], [stop]), stop, done], [I32] * 3)
        self.assertEqual(start.lines, lines)
        done.lines = ["s0=s0+1", "return s0"]
        compare_keys([start, stop, done], [I32] * 3)
        self.assertEqual(start.lines, lines)

    def test_reentering_the_loop_must_not_read_the_old_order_byte(self):
        done = Block(["return"])
        stop = Block([], [done, done], "v2==0")
        lines = ["x,y=v0,v1", f"s0={ORDER}", "v2=(s0%256)"]
        more = Block([])
        start = Block(lines.copy(), [more, stop], "v2==1")
        more.targets = [start, done]
        more.condition = "v2~=0"
        blocks = [start, more, stop, done]
        compare_keys(blocks, [I32] * 3)
        self.assertEqual(start.lines, lines)
        more.lines = ["v2,v3=v0,v2"]
        compare_keys(blocks, [I32] * 4)
        self.assertEqual(start.lines, lines)
        more.lines = ["v2,v3=v0,v1"]
        compare_keys(blocks, [I32] * 4)
        self.assertEqual(start.lines, [])
        self.assertEqual(start.condition, "v0>v1")
        self.assertEqual(stop.condition, "v0==v1")

    def test_only_an_integer_word_can_use_the_difference(self):
        done = Block(["return"])
        stop = Block([], [done, done], "(v2%256)==255")
        test = Block([], [done, stop], "v2==1")
        left = Block(["x,y=u1,v2", f"v2={ORDER}"], [test])
        right = Block(["x,y=v0,v2", f"v2={ORDER}"], [test])
        blocks = [left, right, test, stop, done]
        compare_keys(blocks, [F64, I32, I32])
        self.assertEqual(left.lines[-1], f"v2={ORDER}")
        compare_keys(blocks, [I32] * 3)
        self.assertEqual(left.lines, ["v2=u1-v2"])
        self.assertEqual(stop.condition, "v2<0")


if __name__ == "__main__":
    unittest.main()
