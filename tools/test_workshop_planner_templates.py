"""Closure creation must leave every function's constants and call sites intact."""
from pathlib import Path
import re
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
from civ6_control.planner.templates import CAPTURES, share_bodies, share_jumps  # noqa: E402
import test_workshop_planner as bench  # noqa: E402


def functions(expr):
    return [f"F[{i}]=function(m,v)\nlocal v78=m[72]\nreturn {expr(i)}\nend\n" for i in range(20, 56)]


class Templates(unittest.TestCase):
    def test_branch_tables_share_only_identical_rows_across_functions_and_chunks(self):
        tables = {}
        first = ["J[2]={}\n", "J[2][1]={0,1,1}\n", "J[2][2]={0,1,1}\n", "J[2][3]={}\n",
                 "L[2][0]=function(m,r,p)\nreturn J[2][1][p] or J[2][3][p]\nend\n",
                 "L[2][1]=function(m,r,p)\nreturn J[2][2][p]\nend\n"]
        second = ["J[23]={}\n", "J[23][1]={0,1,0}\n", "J[23][2]={0,1,1}\n",
                  "F[23]=function(m,v)\nreturn J[23][1][v] or J[23][2][1]\nend\n"]
        self.assertEqual(list(share_jumps(first, tables)), [
            "J[1]={0,1,1}\n", "J[2]={}\n",
            "L[2][0]=function(m,r,p)\nreturn J[1][p] or J[2][p]\nend\n",
            "L[2][1]=function(m,r,p)\nreturn J[1][p]\nend\n"])
        self.assertEqual(list(share_jumps(second, tables)), [
            "J[3]={0,1,0}\n", "F[23]=function(m,v)\nreturn J[3][v] or J[1][1]\nend\n"])

    @bench.TOOLS
    def test_switched_functions_keep_their_own_defaults_and_case_values(self):
        module = bench.Builder()
        roots = []
        for offset, last, default in ((1, 1, 2), (11, 0, 2), (21, 1, 1)):
            # Three blocks. Cases 0 and 1 pick their own block, case 2
            # repeats a block, and out-of-range indices take the default.
            code = b"\x02\x40" * 3 + bench.get(0) + b"\x0e\x03\x00\x01" + bytes([last, default])
            for value in range(offset, offset + 3):
                code += b"\x0b" + bench.i32(value) + b"\xad\x0f"
            roots.append(module.add(bench.ROOT, bench.I64, [], code))
        binary = bench.finish(module)
        inputs = [(0, (root + 1).to_bytes(4, "little") + n.to_bytes(4, "little") + bytes(24))
                  for root in roots for n in (0, 1, 2, 3, 2**32 - 1)]
        replies, pages = bench.compare_pages(binary, inputs)
        text = "".join(pages.values())
        self.assertEqual(text.count("]={0,1,1}"), 1)
        self.assertEqual(text.count("]={0,1,0}"), 1)
        self.assertNotIn("trap", replies)

    @bench.TOOLS
    def test_chunks_share_code_without_mixing_constants_or_frame_slots(self):
        def chunk(i, j, k):
            return (f"L[{i}][{j}]=function(m,r,p)\n"
                    + f"r[1]=r[1]+{k}\n" * 20 + "return p\nend\n")

        parts = [chunk(2, 31, 7), chunk(23, 1, 8), chunk(2, 3, 9), chunk(23, 3, 9)]
        common = "function(m,r,p)\n" + "r[2]=r[2]-1\n" * 10 + "return p\nend\n"
        parts.extend(["L[2][0]=" + common, "L[23][0]=" + common])
        out = share_bodies(parts, 5000)
        self.assertIn("D.make2_31=function(", out[0])
        self.assertEqual(out[-1], "L[23][0]=L[2][0]\n")
        lua = "local D,L={},{[2]={},[23]={}}\n" + "".join(out) + """
        local r={1,50}
        assert(L[2][31]({},r,70)==70 and r[1]==141)
        assert(L[23][1]({},r,1)==1 and r[1]==301)
        assert(L[23][3]({},r,7)==7 and r[1]==481)
        assert(L[23][0]({},r,8)==8 and r[2]==40)
        """
        subprocess.run([bench.LUA, "-"], input=lua, text=True, check=True, timeout=10)

    def test_entire_numbers_repeat_only_when_every_copy_agrees(self):
        sources = functions(lambda i: f"v78+{i}*F[{i}](m,v)+1.25e-{i}+{i if i % 2 else 47}")
        out = share_bodies(sources, 5000)
        self.assertIn("local function f(slot,K0,K1,K2)", out[0])
        self.assertIn("local v78=m[72]\nreturn v78+K0*F[K0](m,v)+K1+K2", out[0])
        self.assertIn("\nf(21,21,1.25e-21,21)\n", out[0])
        self.assertIn("\nf(22,22,1.25e-22,47)\n", out[0])
        self.assertFalse(any(out[1:]))
        self.assertLess(sum(map(len, out)), sum(map(len, sources)))
        across = share_bodies(sources, len(out[0]) - 1)
        self.assertIn("D.make20=function(K0,K1,K2)", across[0])
        self.assertEqual(across[1], "F[21]=D.make20(21,1.25e-21,21)\n")
        self.assertEqual(sources, share_bodies(sources, len(across[0]) - 1))

    @bench.TOOLS
    def test_early_definition_keeps_aliases_wrappers_and_forward_calls(self):
        parts = functions(lambda i: f"F[99](m,v78+{i})")
        parts[2:2] = ["F[60]=F[21]\n", "F[21]=wrap(F[21])\n"]
        out = share_bodies(parts, 5000)
        self.assertNotIn("D.make", "".join(out))
        lua = """
        local F={}
        local function wrap(inner) return function(m) return inner(m)+10 end end
        """ + "".join(out) + """
        F[99]=function(m,v) return v*2 end
        local m={[72]=7}
        assert(F[20](m)==54 and F[60](m)==56 and F[21](m)==66 and F[55](m)==124)
        """
        subprocess.run([bench.LUA, "-"], input=lua, text=True, check=True, timeout=10)

    def test_keep_data_aliases_and_unsafe_or_unprofitable_functions(self):
        self.assertLessEqual(len(planner._ALIASES) + 11 + CAPTURES, 60)
        for parts in [
            ['M.init(101,"F[0]=function(m) return 4 end")\n', "F[4]=F[3]\n"],
            functions(lambda i: f"K0+{i}"),
            functions(lambda i: f'"a{i}"'),
            functions(lambda i: f"1 -- {i}"),
            functions(lambda i: "+".join(str(i + j) for j in range(CAPTURES + 1))),
            functions(lambda i: "42"),
            ["F[7]=function(m) return 3 end\n", "F[8]=function(m) return 4 end\n"],
        ]:
            self.assertEqual(share_bodies(parts, 3000), parts)

    @bench.TOOLS
    def test_closure_can_use_every_page_binding_and_the_full_constant_allowance(self):
        bindings = ["D", "F", "J", "L", "M", "N", "O", "P", "W", "floor", "hL", *planner._ALIASES]
        chunks = functions(lambda i: ",".join([*bindings, *(str(i + n) for n in range(CAPTURES))]))
        shared = share_bodies(chunks, 5000)
        self.assertIn("local function f(slot,", shared[0])
        program = "CivvisPlannerImage={F={},M={},N={}}\n" + planner.BIND + "".join(shared)
        program += f"""
            for i=20,55 do
                assert(debug.getupvalue(F[i],{len(bindings) + CAPTURES}))
                local values={{F[i]({{}},0)}}
                for n=1,{CAPTURES} do assert(values[{len(bindings)}+n]==i+n-1) end
            end
        """
        subprocess.run([bench.LUA, "-"], input=program, text=True, check=True, timeout=10)

    @bench.TOOLS
    def test_void_fallthrough_preserves_early_returns_and_values(self):
        module = bench.Builder()
        # Return while the caller's argument is zero. Otherwise write it
        # to the answer's second word pair and fall through.
        write = module.add((bench.I32,), 0, [],
                           bench.get(0) + b"\x45\x04\x40\x0f\x0b" + bench.get(0) + b"\x24\x01")
        root = module.add(bench.ROOT, bench.I64, [],
                          bench.get(0) + b"\x10" + bench.leb(write) + bench.get(0) + b"\xad")
        binary = bench.finish(module)
        inputs = [(0, (root + 1).to_bytes(4, "little") + n.to_bytes(4, "little") + bytes(24))
                  for n in (0, 12, 0, 24, 0)]
        replies, pages = bench.compare_pages(binary, inputs)
        page = next(iter(pages.values()))
        body = page.split(f"F[{write}]=function(", 1)[1].split(f"F[{root}]=", 1)[0]
        self.assertEqual(body.splitlines().count("return"), 1)
        self.assertFalse(body.endswith("return\nend\n"))
        self.assertNotIn("trap", replies)
        self.assertEqual(len(set(replies)), len(inputs))

    @bench.TOOLS
    def test_cross_page_indirect_calls_with_two_memories(self):
        module = bench.Builder()
        roots = []
        # The compact indirect table comes after the factories. Make the
        # bindings alone span pages, including more than two link batches.
        for i in range(73, 2450):
            # Two varying literals per binding make even the local calls
            # exceed a page. Write through the address, then read it back.
            data = (bench.get(0) + bench.access(0x28, 2) + bench.i32(100000000 + i) + b"\x6a"
                    + bench.i32(700000000 + i) + b"\x73")
            code = (bench.get(0) + data + bench.access(0x36, 2)
                    + bench.get(0) + bench.access(0x28, 2) + b"\xad")
            roots.append(module.add(bench.ROOT, bench.I64, [], code))
        binary = bench.finish(module)
        size = 50_000
        inputs = [(i % 2, (i + 1).to_bytes(4, "little") + bench.DATA.to_bytes(4, "little") + bytes(24))
                  for i in roots]
        replies, payload = bench.compare_pages(binary, inputs + [(1, bytes(32)), (0, bytes(32))], page=size)
        pages = list(payload.values())[:-1]
        self.assertLess(len(payload["CivvisPlanner.lua"].encode()), planner.MAX_SOURCE)
        self.assertTrue(all(len(page.encode()) <= size for page in pages))
        self.assertIn(f"D.make{roots[0]}=function(", pages[0])
        self.assertTrue(any(re.search(rf"F\[{roots[-1]}\]=D.make{roots[0]}\(", page) for page in pages[1:]))
        self.assertNotIn("trap", replies)
        self.assertNotEqual(replies[-1], replies[-2])


if __name__ == "__main__":
    unittest.main()
