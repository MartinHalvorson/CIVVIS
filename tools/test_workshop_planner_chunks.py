"""A large function must keep both words across every jump between chunks."""
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_workshop_planner as wasm  # noqa: E402
from civ6_control.planner import Module, lower  # noqa: E402
from civ6_control.planner.emit import Output  # noqa: E402


class Chunks(unittest.TestCase):
    @wasm.TOOLS
    def test_return_a_single_register_or_literal_directly(self):
        module = wasm.Builder()
        # The same result slot holds two different values on different exits.
        body = (wasm.get(0) + b"\x04\x7f" + wasm.get(0)
                + b"\x05" + wasm.i32(-1) + b"\x0b")
        choose = module.add((wasm.I32,), wasm.I32, [], body)
        call = wasm.get(0) + b"\x10" + wasm.leb(choose)
        root = module.add(wasm.ROOT, wasm.I64, [], call + b"\xad")
        binary = wasm.finish(module)
        code = "".join(Output(lower(Module.read(binary), choose)).chunks())
        self.assertIn("return v0\n", code)
        self.assertIn("return 4294967295\n", code)
        self.assertNotIn("s0", code)
        wasm.compare(binary, [(0, struct.pack("<II", root + 1, n) + bytes(24))
                              for n in (0, 17, 0x80000000)])

    @wasm.TOOLS
    def test_reenter_an_earlier_chunk_with_the_latest_i64(self):
        module = wasm.Builder()
        # Return immediately at zero. Otherwise the loop counts down through
        # the same chunks. Only the odd visits add to the second argument.
        add = wasm.get(1) + wasm.const(wasm.I64, 0x1ffffffff) + b"\x7c" + wasm.put(1)
        arm = wasm.get(0) + wasm.i32(1) + b"\x71\x04\x40" + add * 12 + b"\x0b"
        body = (wasm.get(0) + b"\x45\x04\x40" + wasm.get(1) + b"\x0f\x0b"
                + b"\x03\x40" + arm * 175
                + wasm.get(0) + wasm.i32(1) + b"\x6b" + wasm.put(0)
                + wasm.get(0) + b"\x0d\x00\x0b" + wasm.get(1))
        root = module.add(wasm.ROOT, wasm.I64, [], body)
        binary = wasm.finish(module)
        code = "".join(Output(lower(Module.read(binary), root)).chunks())
        self.assertIn(f"L[{root}][1]=function(m,r,p)", code)
        self.assertRegex(code, r"local [vw]\d+,[vw]\d+.*=r\[\d+\],r\[\d+\]")
        wasm.compare(binary, [(n % 2, struct.pack("<IIQ", root+1, n, 0xffffffff) + bytes(16))
                              for n in (1, 2, 3, 0)])
