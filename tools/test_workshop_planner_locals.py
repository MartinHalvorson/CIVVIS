"""Function-wide facts and path-specific bounds in the Workshop compiler."""
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_workshop_planner as wasm  # noqa: E402
from civ6_control.planner import Module, Output, lower  # noqa: E402


class LocalFacts(unittest.TestCase):
    def test_a_masked_argument_still_narrows_the_next_addition(self):
        m = wasm.Builder()
        body = (wasm.get(0) + wasm.i32(255) + b"\x71" + wasm.put(0)
                + wasm.get(0) + wasm.i32(2) + b"\x6a\xad")
        root = m.add(wasm.ROOT, wasm.I64, [], body)
        fn = lower(Module.read(wasm.finish(m)), root)
        self.assertFalse(fn.seen[0].set)
        self.assertNotIn("4294967296", "".join(Output(fn).chunks()))

    @wasm.TOOLS
    def test_conditional_write_in_a_loop_keeps_the_incoming_high_word_on_the_other_path(self):
        m = wasm.Builder()
        # The low word is always seven. Only the incoming high word can
        # distinguish the two answers after a second lowering pass.
        body = (b"\x03\x40" + wasm.get(0) + b"\x04\x40"
                + wasm.const(wasm.I64, 7) + wasm.put(1) + b"\x0b\x0b" + wasm.get(1))
        root = m.add(wasm.ROOT, wasm.I64, [], body)
        binary = wasm.finish(m)
        fn = lower(Module.read(binary), root)
        self.assertEqual(list(fn.written.values()), [{1}])
        self.assertFalse(fn.seen[1].set)
        requests = [(0, struct.pack("<IIQ", root + 1, flag, 2**41 + 7) + bytes(16)) for flag in (0, 1)]
        answers = wasm.compare(binary, requests)
        self.assertNotEqual(answers[0], answers[1])


if __name__ == "__main__":
    unittest.main()
