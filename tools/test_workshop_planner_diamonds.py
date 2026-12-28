"""Branches that meet immediately should join without another Lua dispatch."""
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_workshop_planner as wasm  # noqa: E402
from civ6_control.planner import Module, lower  # noqa: E402
from civ6_control.planner.emit import Block, Output, diamonds, dispatch, nesting  # noqa: E402


class Branches(unittest.TestCase):
    @wasm.TOOLS
    def test_one_or_both_arms_write_the_register_read_at_the_join(self):
        module = wasm.Builder()
        roots = []
        for other in (b"", b"\x05" + wasm.i32(3) + wasm.put(4)):
            body = (wasm.get(0) + b"\x04\x40" + wasm.i32(9) + wasm.put(4) + other
                    + b"\x0b" + wasm.get(4) + b"\xad")
            roots.append(module.add(wasm.ROOT, wasm.I64, [wasm.I32], body))
        binary = wasm.finish(module)
        image = Module.read(binary)
        for root in roots:
            code = "".join(Output(lower(image, root)).chunks())
            self.assertIn("if ", code)
            self.assertNotRegex(code, r"local (?:n,)?p=")
        # The first function must see a fresh zero on its untaken arm, even
        # when the previous call on that seat took the assignment.
        wasm.compare(binary, [(0, struct.pack("<II", root + 1, condition) + bytes(24))
                              for root in roots for condition in (1, 0, 7, 0)])

    def test_dispatch_folds_a_right_subtree_but_keeps_a_leaf_intact(self):
        last = "if v0~=0 then\nv1=9\nend\nreturn v1\n"
        text = dispatch([(0, "return 0\n", 0), (1, "return 1\n", 0), (2, last, 0)])
        self.assertEqual(text, "if p<1 then\nreturn 0\nelseif p<2 then\nreturn 1\nelse\n" + last + "end\n")
        self.assertEqual(nesting(text), 2)

    def test_cannot_swallow_another_entry_a_switch_or_a_loop_edge(self):
        for case in ("external", "switch", "loop"):
            with self.subTest(case=case):
                tail = Block(["return v0"], index=3)
                left = Block(["v0=1"], [tail], index=1, loop=case == "loop")
                right = Block(["v0=2"], [tail], index=2)
                fork = Block([], [left, right], "v0~=0", switch=case == "switch", index=0)
                blocks = [fork, left, right, tail]
                if case == "external":
                    blocks.append(Block([], [left], index=4, loop=True))
                diamonds(blocks)
                self.assertEqual(fork.targets, [left, right])
                self.assertEqual(fork.lines, [])


if __name__ == "__main__":
    unittest.main()
