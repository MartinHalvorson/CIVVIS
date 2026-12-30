"""Where the planner's Lua leaves out `%2^32`, and where it must not.

An i32 wraps around at 2^32 and a Lua number does not, so a sum takes a
remainder unless its bounds show that it needs none. These tests look at the
bounds a loop proves, and at addresses that leave the remainder to the memory.
"""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control.planner.lower import lower  # noqa: E402
from civ6_control.planner.wasm import Module  # noqa: E402
import test_workshop_planner as bench  # noqa: E402
from test_workshop_planner import DATA, I32, I64, access, get, i32, put, tee  # noqa: E402

A, INDEX, SUM, AT, MORE = 0, 4, 5, 6, 7        # an argument and four locals of `program`
ADD, SUB, MUL, AND, SHL = b"\x6a", b"\x6b", b"\x6c", b"\x71", b"\x74"
EQZ, EQ, NE, LESS = b"\x45", b"\x46", b"\x47", b"\x49"
WRAP = "%4294967296"
IMAGE = bytes(i * 37 % 251 for i in range(4096))
ASKED = [(0, a) for a in (0, 1, 2, 3, 5, 8, 13, 31, 63, 64, 2**31, 2**32 - 1)]


def loop(body: bytes) -> bytes:
    """Rounds until `leave`."""
    return b"\x02\x40\x03\x40" + body + b"\x0c\x00\x0b\x0b"


def leave(test: bytes) -> bytes:
    return test + b"\x0d\x01"


def add_to(local: int, value: bytes) -> bytes:
    return get(local) + value + ADD + put(local)


def small(mask: int) -> bytes:
    return get(A) + i32(mask) + AND


class Ranges(unittest.TestCase):
    def text(self, code: bytes, result: bytes = get(SUM)) -> str:
        """The Lua of a function, once it has answered as WebAssembly does."""
        module = bench.Builder(IMAGE)
        root = module.add(bench.ROOT, I64, [I32] * 4, code + result + b"\xad")
        binary = bench.finish(module)
        if bench.LUA and bench.shutil.which("node"):
            requests = [(seat, bench.struct.pack("<IIQdfI", root + 1, a, 0, 0, 0, 0)) for seat, a in ASKED]
            bench.compare(binary, requests)
        return "\n".join(line for b in lower(Module.read(binary), root).blocks for line in b.lines)

    def assigned(self, text: str, local: int) -> list[str]:
        """What a local is set to, besides constants."""
        lines = [line.split("=", 1)[1] for line in text.split("\n") if line.startswith(f"v{local}=")]
        return [line for line in lines if not line.isdigit()]

    def test_a_countdown_proves_that_it_stays_above_zero(self):
        read = add_to(SUM, i32(DATA) + get(INDEX) + ADD + access(0x28, 2))
        down = small(63) + i32(4) + MUL + put(INDEX) + loop(
            leave(get(INDEX) + EQZ) + read + get(INDEX) + i32(4) + SUB + put(INDEX))
        self.assertEqual(self.assigned(self.text(down), INDEX), ["((v0%64)*4)", "(v4-4)"])
        # Without the test at the top the last round goes below zero, and so it
        # does where the test leaves room for less than a step.
        endless = small(63) + i32(4) + MUL + put(INDEX) + loop(
            read + get(INDEX) + i32(4) + SUB + tee(INDEX) + leave(i32(2**32 - 4) + EQ))
        short = small(63) + i32(8) + MUL + put(INDEX) + loop(
            leave(get(INDEX) + i32(8) + LESS) + get(INDEX) + i32(12) + SUB + put(INDEX) + add_to(SUM, get(INDEX))
            + leave(get(INDEX) + i32(2**31) + LESS + EQZ))
        for code in (endless, short):
            self.assertIn(WRAP, self.assigned(self.text(code), INDEX)[-1])

    def test_a_counter_that_climbs_slowly_never_reaches_the_end(self):
        def up(first: int, step: int, stop: bytes) -> bytes:
            return i32(first) + put(INDEX) + loop(
                get(INDEX) + i32(step) + ADD + put(INDEX) + add_to(SUM, get(INDEX)) + leave(get(INDEX) + stop + EQ))

        self.assertEqual(self.assigned(self.text(up(0, 1, small(63) + i32(1) + ADD)), INDEX), ["(v4+1)"])
        self.assertEqual(self.assigned(self.text(up(3, 8, small(63) + i32(8) + MUL + i32(11) + ADD)), INDEX),
                         ["(v4+8)"])
        # From near the end it passes it, and in larger steps it might.
        for code in (up(-1, 1, small(63)), up(-64, 8, i32(0)), up(-2**20 - 8, 8, i32(0)),
                     up(0, 9, small(63) + i32(9) + MUL + i32(9) + ADD)):
            self.assertIn(WRAP, self.assigned(self.text(code), INDEX)[0])

    def test_a_counter_set_anew_inside_its_loop_proves_nothing(self):
        rounds = get(MORE) + i32(1) + SUB + tee(MORE) + leave(EQZ)
        code = i32(0) + put(INDEX) + i32(5) + put(MORE) + loop(
            get(INDEX) + i32(1) + ADD + put(INDEX) + add_to(SUM, get(INDEX))
            + get(INDEX) + i32(2) + EQ + b"\x04\x40" + get(A) + put(INDEX) + b"\x0b" + rounds)
        self.assertIn("(v4+1)" + WRAP, self.text(code))
        # Two that take turns: one starts at zero, but the other near the end.
        code = i32(2**32 - 4) + put(MORE) + loop(
            get(MORE) + i32(1) + ADD + get(INDEX) + put(MORE) + put(INDEX) + add_to(SUM, get(INDEX))
            + leave(get(INDEX) + EQZ))
        self.assertIn("(v7+1)" + WRAP, self.text(code))

    def test_a_write_in_an_inner_loop_counts_for_the_loops_around_it(self):
        def code(inner: bytes) -> bytes:
            return i32(1) + put(INDEX) + i32(3) + put(MORE) + loop(
                get(INDEX) + i32(1) + ADD + put(AT) + add_to(SUM, get(AT))
                + loop(inner + get(MORE) + i32(1) + SUB + tee(MORE) + i32(1) + AND + leave(EQZ))
                + leave(get(MORE) + i32(1) + LESS) + leave(get(MORE) + i32(8) + LESS + EQZ))

        self.assertEqual(self.assigned(self.text(code(b"")), AT), ["(v4+1)"])
        self.assertEqual(self.assigned(self.text(code(get(A) + put(INDEX))), AT), [f"((v4+1){WRAP})"])

    def test_every_way_back_to_a_loop_counts(self):
        def code(first: bytes, second: bytes) -> bytes:
            return i32(1) + put(INDEX) + i32(4) + put(MORE) + loop(
                get(INDEX) + i32(1) + ADD + put(AT) + add_to(SUM, get(AT)) + get(MORE) + i32(1) + SUB + tee(MORE)
                + leave(EQZ) + first + put(INDEX) + get(MORE) + i32(1) + AND + b"\x0d\x00" + second + put(INDEX))

        self.assertEqual(self.assigned(self.text(code(i32(7), small(15))), AT), ["(v4+1)"])
        for ways in ((get(A), i32(7)), (i32(7), get(A))):
            self.assertEqual(self.assigned(self.text(code(*ways)), AT), [f"((v4+1){WRAP})"])

    def test_an_inner_loop_learns_from_the_way_into_the_outer_one(self):
        code = small(7) + i32(4) + MUL + put(MORE) + loop(
            leave(get(MORE) + EQZ) + get(MORE) + put(INDEX)
            + loop(leave(get(INDEX) + EQZ) + get(INDEX) + i32(4) + SUB + put(INDEX) + add_to(SUM, get(INDEX)))
            + get(MORE) + i32(4) + SUB + put(MORE))
        text = self.text(code)
        self.assertEqual(self.assigned(text, INDEX), ["v7", "(v4-4)"])
        self.assertEqual(self.assigned(text, MORE), ["((v0%8)*4)", "(v7-4)"])

    def test_one_less_where_there_is_one(self):
        code = get(A) + get(A) + i32(0) + NE + SUB + put(SUM)
        self.assertEqual(self.assigned(self.text(code), SUM), ["(v0-(v0~=0 and 1 or 0))"])
        code = get(A) + get(A) + i32(1) + NE + SUB + put(SUM)
        self.assertIn(WRAP, self.assigned(self.text(code), SUM)[0])

    # A base and an index from records, four bytes each. With some arguments the
    # base is below zero and only the sum is an address.
    WHERE = (i32(DATA) + i32(2**32 - 4096) + get(A) + i32(1) + AND + MUL
             + i32(DATA + 1024) + get(A) + i32(1) + AND + EQZ + MUL + ADD + access(0x36, 2)
             + i32(DATA) + small(31) + get(A) + i32(1) + AND + i32((DATA + 5120) // 4) + MUL + ADD + access(0x36, 2, 4)
             + i32(DATA) + access(0x28, 2) + i32(DATA) + access(0x28, 2, 4) + i32(2) + SHL + ADD + put(AT))
    READ = add_to(SUM, get(AT) + access(0x28, 2, 4)) + add_to(SUM, get(AT) + access(0x2D, 0, 1))

    def test_an_address_that_only_reads_use_leaves_the_remainder_to_the_memory(self):
        text = self.text(self.WHERE + self.READ)
        self.assertNotIn(WRAP, self.assigned(text, AT)[0])
        # So does one that no local keeps.
        text = self.text(self.WHERE[:-2] + access(0x28, 2, 4) + put(SUM))
        self.assertEqual(self.assigned(text, SUM), ["m[((m[16384]+(m[16385]*4))+4)/4]"])

    def test_any_other_use_of_an_address_wants_the_remainder(self):
        for name, use in {
            "write": get(AT) + i32(7) + access(0x36, 2) + add_to(SUM, i32(DATA + 1024) + access(0x28, 2)),
            "compare": add_to(SUM, get(AT) + i32(DATA + 1100) + LESS),
            "keep": get(AT) + put(MORE) + add_to(SUM, get(MORE)),
            "pass": i32(DATA) + get(AT) + access(0x36, 2) + add_to(SUM, i32(DATA) + access(0x28, 2)),
            "loop": i32(2) + put(INDEX) + loop(leave(get(INDEX) + EQZ) + self.READ + get(INDEX) + i32(1) + SUB + put(INDEX)),
        }.items():
            with self.subTest(name):
                self.assertIn(WRAP, self.assigned(self.text(self.WHERE + self.READ + use), AT)[0])

    def test_an_address_stays_what_it_was_where_two_ways_meet(self):
        # One way sets it, the other keeps what was there. Then it is added.
        for local, before in (AT, small(63) + put(AT)), (A, b""):
            where = self.WHERE[:-2] + put(local)
            leaves = small(1) + EQZ + b"\x0d\x00"
            for one in (small(1) + b"\x04\x40" + where, small(1) + b"\x04\x40\x05" + where,
                        b"\x02\x40" + leaves + where, b"\x02\x40" + where + leaves + i32(8) + put(local)):
                text = self.text(before + one + b"\x0b" + add_to(SUM, get(local)))
                self.assertIn(WRAP, "".join(self.assigned(text, local)))
        code = i32(DATA) + put(AT) + small(1) + b"\x04\x40" + self.WHERE + self.READ + b"\x0b"
        text = self.text(code + self.READ)
        self.assertNotIn(WRAP, "".join(self.assigned(text, AT)))

    @unittest.skipUnless(bench.LUA, "needs lua5.1")
    def test_the_memory_takes_the_remainder_of_a_read(self):
        source = (bench.planner.HERE / "Memory.lua").read_text(encoding="utf-8")
        self.assertIn("i%1073741824", source)
        checks = r"""
        local W = 1073741824
        local m = setmetatable({[0]=0x44332211, 0x88776655, 0xCCBBAA99, limit=16}, {__index=ABSENT})
        for i=0,2 do assert(m[i+W]==m[i] and m[i-W]==m[i] and m[i+5*W]==m[i]) end
        assert(m[0.25]==0x55443322 and m[0.25+W]==0x55443322 and m[1.5-W]==0xAA998877)
        assert(m[3+W]==0 and m[4+W]==nil and m[-1]==nil and m[W-1]==nil and m.g9==nil)
        """
        start = source.index("__index=function(m,i)") + len("__index=")
        absent = source[start:source.index("end}", start) + 3]
        script = "local shift={256,65536,16777216}\nlocal ABSENT=" + absent + "\n" + checks
        done = bench.subprocess.run([bench.LUA, "-e", script], capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 0, done.stderr)


if __name__ == "__main__":
    unittest.main()
