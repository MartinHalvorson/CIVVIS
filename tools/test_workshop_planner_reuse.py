"""The same compiled helper can appear at several Wasm function indices."""
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
from test_workshop_planner import blob, section  # noqa: E402


def repeated_helpers(*, slot=0, target=4):
    # input and output_len return 4, but have different signatures.
    four = bytes.fromhex("00 41 04 0b")
    double = bytes.fromhex("00 20 00 41 02 6c 0b")
    triple = bytes.fromhex("00 20 00 41 03 6c 0b")
    # Read the request word at 4, double via f4 and via the table entry
    # pointing to f4, then triple via f5. Store the answer back at 4.
    decide = bytes.fromhex("00 41 04 41 04 28 02 00 10 04 41 00 11 00 00 10 05 36 02 00 41 04 0b")
    functions = [four, decide, four, double, double, triple, four]
    return (b"\0asm\1\0\0\0"
            + section(1, bytes.fromhex("02 60 01 7f 01 7f 60 00 01 7f"))
            + section(3, bytes.fromhex("07 00 00 01 00 00 00 00"))
            + section(4, bytes.fromhex("01 70 00 02"))
            + section(5, b"\x01\0\1")
            + section(7, b"\x04\x05input\0\0\x06decide\0\1\x0aoutput_len\0\2\x06memory\2\0")
            + section(9, bytes([1, 0, 0x41, slot, 0x0b, 1, target]))
            + section(10, b"\x07" + b"".join(map(blob, functions))))


class Reuse(unittest.TestCase):
    def test_only_identical_code_and_type_share_the_first_definition(self):
        code = "".join(planner._pages(planner.Module.read(repeated_helpers())))
        self.assertIn("F[4]=F[3]\n", code)
        self.assertIn("F[6]=F[0]\n", code)
        self.assertIn("F[2]=function(", code)
        self.assertIn("F[5]=function(", code)
        self.assertLess(code.index("F[4]=F[3]\n"), code.index("D.link(0,{4,0})\n"))

    def test_links_leave_holes_alone_and_bound_long_runs(self):
        m = planner.Module.read(repeated_helpers())
        m.table = {999999: 2, **dict.fromkeys(range(1025), 4)}
        first, tail, last = planner._links(m)
        self.assertEqual(first, "D.link(0,{" + ",".join(["4,0"] * 1024) + "})\n")
        self.assertEqual(tail, "D.link(1024,{4,0})\n")
        self.assertEqual(last, "D.link(999999,{2,1})\n")
        m.table.clear()
        self.assertEqual(list(planner._links(m)), [])

    @unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
    def test_absent_slot_and_wrong_signature_still_trap(self):
        for binary in (repeated_helpers(slot=1), repeated_helpers(target=2)):
            with tempfile.TemporaryDirectory() as tmp:
                for name, source in planner.render(binary).items():
                    (Path(tmp) / name).write_text(source)
                subprocess.run(["lua5.1", "-e", """
                    function include(name) dofile(name..'.lua') end
                    include('CivvisPlanner')
                    local a = CivvisPlanner.new(0)
                    local ok,err = pcall(a.decide,a,string.char(2,0,0,0))
                    assert(not ok and err:find('planner indirect call mismatch',1,true))
                """], cwd=tmp, check=True)

    @unittest.skipUnless(shutil.which("node") and shutil.which("lua5.1"), "needs Node and Lua 5.1")
    def test_direct_and_indirect_calls_use_the_same_body_with_each_seats_memory(self):
        with tempfile.TemporaryDirectory() as tmp:
            for name, source in planner.render(repeated_helpers()).items():
                (Path(tmp) / name).write_text(source)
            subprocess.run(["lua5.1", "-e", """
                function include(name) dofile(name..'.lua') end
                include('CivvisPlanner')
                local a,b = CivvisPlanner.new(0),CivvisPlanner.new(1)
                assert(a:decide(string.char(2,0,0,0)) == string.char(24,0,0,0))
                assert(b:decide(string.char(3,0,0,0)) == string.char(36,0,0,0))
                assert(a:decide('') == string.char(32,1,0,0))
            """], cwd=tmp, check=True)
