"""The compiler can shorten helper names only in generated code."""
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
from test_workshop_planner import module  # noqa: E402


class Bindings(unittest.TestCase):
    def test_no_alias_collides_with_another_helper_or_a_register(self):
        names = planner._ALIASES
        self.assertEqual(len(set(names)), len(planner._HELPERS))
        self.assertEqual(len(planner._CALLS), len(names))
        self.assertFalse(set(names) & set("DFJLMNWimprsv"))
        self.assertLess(len(names) + 9, 60)

    @unittest.skipUnless(shutil.which("node") and shutil.which("lua5.1"), "needs Node and Lua 5.1")
    def test_heap_text_survives_binding_and_every_page_loads_independently(self):
        data = b"M.i32_load(m,4) N.i64(0,8) M.step(m,16) " * 1400
        with patch.object(planner, "MAX_SOURCE", 36000):
            pages = planner.render(module(b"\x20\x01", image=data))
        self.assertGreater(len(pages), 2)
        self.assertTrue(any(data[:72].decode() in body for body in pages.values()))
        code = next(body for body in pages.values() if "F[1]=function" in body)
        self.assertNotIn("M.i32_load(m,16)", code)
        with tempfile.TemporaryDirectory() as folder:
            for name, text in pages.items():
                (Path(folder) / name).write_text(text)
            # Return the original heap through the same memory reader that
            # processes planner replies. Call a bound load and store as well.
            output = subprocess.check_output(["lua5.1", "-e", r"""
                local memory
                function include(name)
                    if CivvisPlannerImage then memory=CivvisPlannerImage.M end
                    dofile(name..".lua")
                end
                include("CivvisPlanner")
                local seat = CivvisPlanner.new(0)
                io.write(memory.read(seat.memory,0,tonumber(io.read())))
                assert(seat:decide("abcdefgh") == "abcd")
            """], cwd=folder, input=str(len(data)).encode())
        self.assertEqual(output, data)


if __name__ == "__main__":
    unittest.main()
