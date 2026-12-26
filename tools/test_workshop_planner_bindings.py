"""The compiler can shorten names only in generated code."""
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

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

    def test_only_whole_register_names_are_shortened(self):
        keep = "v100,v80,v62,s70,s91,q88,t62,w0,xv1,v0x,w11x,at10,M.unknown(m)"
        self.assertEqual(planner._shorten(keep), keep)
        self.assertEqual(planner._shorten("v61=w61"), "vZ=wZ")
        for name, short in planner._REGISTERS.items():
            self.assertEqual(planner._shorten(f"local {name}={name}+1"), f"local {short}={short}+1")

    @bench.TOOLS
    def test_heap_text_survives_binding_and_every_page_loads_independently(self):
        data = b"M.load32(m,v0) N.band(s1,8) M.tick(m) " * 1600
        module = bench.Builder(data)
        # A load, a store and an xor through their short names.
        code = get(0) + get(0) + access(0x28, 0) + get(1) + b"\xa7\x73" + access(0x3A, 0) + const(I64, 5)
        roots = [module.add(ROOT, I64, [], code + b"\xa7\xad") for _ in range(300)]
        binary = bench.finish(module)
        with patch.object(planner, "MAX_SOURCE", 36000):
            pages = planner.render(binary)
            bench.compare(binary, [(0, bytes([k, 0, 0, 0]) + (DATA + k).to_bytes(4, "little") + bytes([k]) * 24)
                                   for k in roots[:200]] + [(0, bytes(32))], page=36000)
        self.assertGreater(len(pages), 3)
        self.assertTrue(any(data[:70].decode() in body for body in pages.values()))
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
