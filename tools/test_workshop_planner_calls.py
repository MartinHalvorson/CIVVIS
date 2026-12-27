"""Direct calls can change slots while the Wasm table and the loader stay fixed."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
from test_workshop_planner import (  # noqa: E402
    ANSWER, DATA, I32, REQUEST, TOOLS, Builder, access, compare, get, i32, leb, section, vector,
)


def calls():
    # Leave just enough room for the early functions on the first page.
    module = Builder(b"F[101](m)" + b"!" * 61200)
    for i in range(2, 111):
        module.add((I32,), I32, [], get(0) + i32(i) + b"\x6a")
    # This alias must still call 101 after its definition moves.
    alias = module.add((I32,), I32, [], get(0) + i32(101) + b"\x6a")
    code = i32(ANSWER) + i32(REQUEST) + access(0x28, 2)
    code += (b"\x10" + leb(101)) * 12 + b"\x10" + leb(alias)
    code += b"\x10" + leb(2) + i32(1) + b"\x11\x00\x00" + access(0x36, 2)
    code += i32(ANSWER + 4) + i32(DATA) + access(0x28, 2) + access(0x36, 2) + i32(ANSWER)
    decide = module.add((I32,), I32, [], code)

    # The general fixture puts *all* functions in the indirect call table.
    # Leave only 110 there. All other internal calls are direct.
    def table(ids):
        return section(9, b"\x01\x00" + i32(1) + b"\x0b" + vector(map(leb, ids)))

    return module.finish(decide).replace(table(range(decide + 1)), table([110]), 1)


class PrivateSlots(unittest.TestCase):
    def test_common_calls_get_short_slots_without_changing_the_image(self):
        module = planner.Module.read(calls())
        text = "".join(planner._chunks(module))
        self.assertIn('F[101](m)', text)
        self.assertEqual(text.count("F[2](m,"), 12)
        self.assertIn("=F[2]\n", text)
        self.assertIn("D.link(1,{110,0})\n", text)
        self.assertIn(f"F[{module.exports['decide']}]=function(", text)
        self.assertEqual(text, "".join(planner._chunks(module)))

    @TOOLS
    def test_alias_and_indirect_call_across_pages_match_wasm(self):
        compare(calls(), [(seat, bytes([i]) * 4) for i in (0, 17, 255) for seat in (0, 1)], page=64_000)


if __name__ == "__main__":
    unittest.main()
