"""Check every bit of the Workshop string scanner against WebAssembly."""
from pathlib import Path
import random
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
from test_workshop_planner import blob, section  # noqa: E402


# From the wasm32 JSON reader, starting after local.tee 1. Keep this independent
# of the compiler's matcher. The result here is the whole mask, before ctz.
SCAN = bytes.fromhex("""
    42 a2 c4 88 91 a2 c4 88 91 22 85 42 ff fd fb f7 ef df bf ff 7e 7c
    20 01 42 e0 bf ff fe fd fb f7 ef 5f 7c 84
    20 01 42 dc b8 f1 e2 c5 8b 97 ae dc 00 85 42 ff fd fb f7 ef df bf ff 7e 7c 84
    20 01 42 7f 85 83 42 80 81 82 84 88 90 a0 c0 80 7f 83
""")


def module(code):
    # input returns zero. decide reads one u64 there, applies the supplied
    # expression and writes all eight bytes back to the same address.
    decide = bytes.fromhex("01 02 7e 41 00 41 00 29 03 00 22 01") + code + bytes.fromhex("37 03 00 41 00 0b")
    return (b"\0asm\1\0\0\0"
            + section(1, bytes.fromhex("02 60 01 7f 01 7f 60 00 01 7f"))
            + section(3, b"\x03\0\0\1") + section(5, b"\x01\0\1")
            + section(7, b"\x04\x05input\0\0\x06decide\0\1\x0aoutput_len\0\2\x06memory\2\0")
            + section(10, b"\x03" + blob(b"\0A\0\x0b") + blob(decide) + blob(b"\0A\x08\x0b")))


WASM = """
const fs = require('fs'), bytes = fs.readFileSync(0);
const e = new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync('scan.wasm'))).exports;
const word = Buffer.from(e.memory.buffer, e.input(8), 8);
for (let i = 0; i < bytes.length; i += 8) {
    bytes.copy(word, 0, i, i+8);
    e.decide(8);
    word.copy(bytes, i);
}
fs.writeFileSync(1, bytes);
"""
LUA = """
function include(name) dofile(name..'.lua') end
include('CivvisPlanner')
local seat = CivvisPlanner.new(1)
while true do
    local word = io.read(8)
    if not word then break end
    io.write(seat:decide(word))
end
"""


@unittest.skipUnless(shutil.which("node") and shutil.which("lua5.1"), "needs Node and Lua 5.1")
class Scan(unittest.TestCase):
    def compare(self, code, words, *, folded):
        binary = module(code)
        pages = planner.render(binary)
        self.assertEqual("N.escape_mask(" in pages["CivvisPlanner0000.lua"], folded)
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)
            (path / "scan.wasm").write_bytes(binary)
            for name, text in pages.items():
                (path / name).write_text(text)
            expected = subprocess.check_output(["node", "-e", WASM], cwd=path, input=words)
            actual = subprocess.check_output(["lua5.1", "-e", LUA], cwd=path, input=words)
            self.assertEqual(len(actual), len(words))
            self.assertEqual(expected, actual)

    def test_all_neighbor_bytes_across_the_two_halves(self):
        pairs = b"".join(b"abc" + i.to_bytes(2, "little") + b"def" for i in range(65536))
        borrows = b'\0       "#######\\]]]]]]]'
        self.compare(SCAN, pairs + borrows + random.Random(29).randbytes(8 * 4096), folded=True)

    def test_near_misses_keep_the_normal_arithmetic(self):
        for code in (SCAN.replace(b"\x20\x01", b"\x20\x02", 1),
                     SCAN[:-1] + b"\x84", SCAN.replace(b"\x42\x7f", b"\x42\x7e")):
            with self.subTest(code=code):
                self.compare(code, random.Random(41).randbytes(8 * 64), folded=False)
