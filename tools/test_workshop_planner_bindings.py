"""The compiler can shorten names only in generated code."""
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
import test_workshop_planner as bench  # noqa: E402
from test_workshop_planner import DATA, I32, I64, ROOT, access, const, get  # noqa: E402


class Bindings(unittest.TestCase):
    def test_no_alias_collides_with_another_helper_or_a_register(self):
        names = planner._ALIASES
        self.assertEqual(len(set(names)), len(planner._HELPERS))
        self.assertEqual(len(planner._CALLS), len(names))
        self.assertFalse(set(names) & set("DFJLMNOPWmnprstvwxyz"))
        self.assertLess(len(names) + 9, 60)
        registers = set(planner._REGISTERS.values())
        self.assertEqual(len(registers), len(planner._REGISTERS))
        self.assertFalse(registers & (set(names) | set("DFJLMNOPWmnprxyz")))
        self.assertFalse(registers & planner._REGISTERS.keys())
        self.assertFalse((registers | set(names)) & {"if", "in", "or", "do"})

    def test_a_function_can_lend_its_last_free_letter_to_a_busy_register(self):
        fixed = planner._FREQUENT[:-1]
        spare = planner._FREQUENT[-1]
        short = planner._REGISTERS[spare]
        args = ",".join(fixed)
        text = (f"F[2]=function(m,{args})\nlocal v61,u100=0,1\n"
                "u100=N.bxor(v61,u100)\nreturn u100\nend\n")
        first = planner._shorten(text)
        self.assertIn(f"local vZ,{short}=0,1\n{short}=A(vZ,{short})\nreturn {short}", first)
        # The same module can have a function with every letter taken.
        full = text.replace(f"m,{args}", f"m,{args},{spare}")
        self.assertIn("local vZ,u100=0,1\nu100=A(vZ,u100)", planner._shorten(full))
        self.assertEqual(planner._shorten(text), first)

    def test_local_names_are_chosen_for_the_whole_function(self):
        code = ("F[4]=function(m,v100)\nlocal q9,v0\nv0=m[v100/4]\n"
                "q9=v100+v0\nreturn q9,v100,v0\nend\n")
        short = planner._shorten(code)
        arg = short.split("m,", 1)[1].split(")", 1)[0]
        work, value = short.split("local ")[1].splitlines()[0].split(",")
        self.assertEqual(len({arg, work, value}), 3)
        self.assertEqual(len(arg + work + value), 3)
        self.assertIn(f"{value}=m[{arg}/4]\n{work}={arg}+{value}\nreturn {work},{arg},{value}", short)

    def test_compact_keeps_each_helper_binding_on_its_own_line(self):
        body = "F[1]=function()\na=b[1]\nc=f(a)\nreturn c\nend\n"
        wrapper = "F[2]=D.X.helper(F[2])\n"
        self.assertEqual(planner._compact(body) + planner._compact(wrapper),
                         "F[1]=function()a=b[1]c=f(a)return c\nend\n" + wrapper)
        for text in ("a=1\nb=c\n", "a=b[1]\n", "x=1 -- ]\ny=2\n", "x=[[a)\nb]]\n", ""):
            self.assertEqual(planner._compact(text), text)

    @unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
    def test_short_trap_keeps_the_call_and_its_memory_write(self):
        module = bench.Builder()
        write = module.add((I32, I32), 0, [], get(0) + get(1) + access(0x36, 2))
        decide = module.add((I32,), I32, [],
                            bench.i32(DATA) + bench.i32(124) + b"\x10" + bench.leb(write) + b"\x00")
        pages = planner.render(module.finish(decide))
        self.assertIn(f"h({write},m,2^16,124)", pages["CivvisPlanner0000.lua"])
        with tempfile.TemporaryDirectory() as folder:
            for name, body in pages.items():
                (Path(folder) / name).write_text(body)
            subprocess.run(["lua5.1", "-e", """
                function include(name) dofile(name..".lua") end
                include("CivvisPlanner")
                local seat = CivvisPlanner.new(0)
                local ok, message = pcall(seat.decide, seat, "")
                assert(not ok and message:find("planner trapped"))
                assert(seat.memory[65536 / 4] == 124)
            """], cwd=folder, check=True)

    def test_short_trap_only_joins_adjacent_statements(self):
        self.assertEqual(planner._compact("F[K7](m,v,2)\nh()\n"), "h(K7,m,v,2)\n")
        self.assertEqual(planner._compact("F[0](m)\nh()\n"), "h(0,m)\n")
        for call in ("x=F[1](m)", "F[1](m,v)g()", "F[1](m,v)\na=1", "return F[1](m)"):
            self.assertIn("h()", planner._compact(call + "\nh()\n"))
        text = "a=[[x\nF[1](m,v)\nh()\n]]\n"
        self.assertEqual(planner._compact(text), text)

    def test_only_whole_register_names_are_shortened(self):
        keep = "v100,v80,v62,s70,s91,q88,t62,w0,xv1,v0x,w11x,at10,M.unknown(m)"
        self.assertEqual(planner._shorten(keep), keep)
        self.assertEqual(planner._shorten("v61=w61"), "vZ=wZ")
        for name, short in planner._REGISTERS.items():
            self.assertEqual(planner._shorten(f"local {name}={name}+1"), f"local {short}={short}+1")

    @bench.TOOLS
    def test_heap_text_survives_binding_and_every_page_loads_independently(self):
        calls = b"M.load32(m,v0) N.band(s1,8) M.tick(m) "
        # A run of literal markers keeps the first piece plain. Repeat the
        # same helper-shaped data through packed pieces on the later pages.
        data = (calls * 2).ljust(8192, b"~") + calls * 2400
        module = bench.Builder(data)
        # A load, a store and an xor through their short names.
        code = get(0) + get(0) + access(0x28, 0) + get(1) + b"\xa7\x73" + access(0x3A, 0) + const(I64, 5)
        roots = [module.add(ROOT, I64, [], code + b"\xa7\xad") for _ in range(300)]
        binary = bench.finish(module)
        inputs = [(0, bytes([k, 0, 0, 0]) + (DATA + k).to_bytes(4, "little") + bytes([k]) * 24)
                  for k in roots[:200]]
        size = 50_000  # Fit the numeric runtime while forcing the payload across pages.
        _, pages = bench.compare_pages(binary, inputs + [(0, bytes(32))], page=size)
        self.assertGreater(len(pages), 3)
        self.assertTrue(all(len(body.encode()) <= size for body in pages.values()))
        self.assertTrue(any(data[:70].decode() in body for body in pages.values()))
        self.assertTrue(any("M.packed{" in body for body in pages.values()))
        text = "".join(body for body in pages.values() if f"F[{roots[0]}]=" in body)
        self.assertIn(planner._CALLS["N.bxor("] + planner._CALLS["M.load32("], text)
        with tempfile.TemporaryDirectory() as folder:
            for name, body in pages.items():
                (Path(folder) / name).write_text(body)
            # Return the original heap through the same memory reader that
            # processes planner replies.
            output = subprocess.check_output(["lua5.1", "-e", r"""
                local memory
                function include(name)
                    if CivvisPlannerImage then memory=CivvisPlannerImage.M end
                    dofile(name..".lua")
                end
                include("CivvisPlanner")
                local seat = CivvisPlanner.new(0)
                io.write(memory.read(seat.memory,65536,tonumber(io.read())))
            """], cwd=folder, input=str(len(data)).encode())
        self.assertEqual(output, data)


if __name__ == "__main__":
    unittest.main()
