"""Availability of shared word addresses and signed comparisons in Lua."""
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_workshop_planner as wasm  # noqa: E402
from civ6_control.planner import reuse  # noqa: E402
from civ6_control.planner.lower import Block  # noqa: E402


class Registers(unittest.TestCase):
    def test_a_write_on_one_branch_only_invalidates_that_register_at_the_join(self):
        reads = ["s0=m[v0/4]", "s1=m[(v0+4)/4]",
                 "s2=(v1+2147483648)%4294967296", "s3=(v1+2147483648)%4294967296"]
        join = Block(reads.copy())
        left = Block(["v0=8"], [join])
        right = Block(reads.copy(), [join])
        entry = Block(reads.copy(), [left, right], condition="v2~=0")
        _, names = reuse.share([entry, left, right, join], 2)
        self.assertEqual(names, ["q0", "u1"])
        self.assertIn("q0=v0/4", entry.lines)
        self.assertIn("u1=(v1+2147483648)%4294967296", entry.lines)
        self.assertEqual(right.lines, ["s0=m[q0]", "s1=m[q0+1]", "s2=u1", "s3=u1"])
        self.assertEqual(join.lines, ["q0=v0/4", *right.lines])

    @wasm.TOOLS
    def test_the_same_index_can_hold_one_word_a_pair_or_a_pair_with_a_known_zero(self):
        module = wasm.Builder()
        low = wasm.get(0)
        wide = wasm.get(1)
        extend = b"\xad"
        roots = [module.add(wasm.ROOT, wasm.I64, [kind], expr + wasm.put(4) + wasm.get(4) + end)
                 for kind, expr, end in [(wasm.I64, wide, b""), (wasm.I32, low, extend),
                                         (wasm.I64, low + extend, b""), (wasm.I64, wide, b"")]]
        wasm.compare(wasm.finish(module),
                     [(0, struct.pack("<IIQ", root + 1, 0xfedcba98, 0xfedcba9876543210) + bytes(16))
                      for root in roots])


if __name__ == "__main__":
    unittest.main()
