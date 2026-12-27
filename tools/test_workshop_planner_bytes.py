"""Check byte reads held across a store against WebAssembly, including signs and neighbors."""
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_workshop_planner as bench  # noqa: E402
from test_workshop_planner import DATA, I64, ROOT, access, const, get  # noqa: E402


class Narrow(unittest.TestCase):
    @bench.TOOLS
    def test_read_before_overwrite_and_sign_extend_after(self):
        module = bench.Builder(bytes(range(256)) * 16)
        requests = []
        for half in (False, True):
            for signed in (False, True):
                hint = int(half)
                load = get(0) + access((0x32 if half else 0x30) + int(not signed), hint, 4)
                store = get(0) + get(1) + access(0x3D if half else 0x3C, hint, 4)
                # Keep the old load on the stack until after the same address
                # changes. Compare both readings, then the whole memory window.
                code = load + store + const(I64, 32) + b"\x86" + load + b"\x85"
                root = module.add(ROOT, I64, [], code)
                for pos in range(0, 8, 2 if half else 1):
                    for value in (0, 0xFFFF8080, 0xFFFFFFFFFFFFFFFF, 0x10000):
                        request = struct.pack("<IIQ16x", root, DATA + pos, value)
                        requests.extend([(0, request), (0, bytes(32))])
        bench.compare(bench.finish(module), requests)


if __name__ == "__main__":
    unittest.main()
