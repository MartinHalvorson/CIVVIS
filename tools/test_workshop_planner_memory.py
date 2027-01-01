"""A table made to measure stays as large as it was made, whatever a seat keeps in it.

Lua gives a table room for a new field by resizing all of it, to a power of two.
A rival's memory is such a table: two fields that were not there from the start
took it from 70 MB to 128 MB.
"""
from __future__ import annotations

from pathlib import Path
import re
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_workshop_planner as bench  # noqa: E402

PLANNER = Path(__file__).resolve().parent / "civ6_control" / "planner"


def fields() -> set[str]:
    """What the planner's own Lua ever stores beside the words of a seat."""
    found: set[str] = set()
    for name in ("Memory", "Natives", "Numbers", "Runtime"):
        code = re.sub(r"--.*", "", (PLANNER / f"{name}.lua").read_text(encoding="utf-8"))
        for many in re.findall(r"\bm\.\w+(?:\s*,\s*m\.\w+)*\s*=(?!=)", code):
            found |= set(re.findall(r"m\.(\w+)", many))
    # Only a table without room of its own grows at an edge.
    return found - {"edge"}


class MeasuredTable(unittest.TestCase):
    def test_the_fields_are_found(self):
        self.assertLessEqual({"size", "limit", "fuel", "yield", "sent", "sent_at"}, fields())

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_no_field_makes_lua_resize_the_table(self):
        # 5,000 words take 80 KB. Resized, they would take the 128 KB of 8,192.
        names = ",".join(f'"{name}"' for name in sorted(fields()))
        memory = (PLANNER / "Memory.lua").read_text(encoding="utf-8")
        script = "print=nil\nlocal M,initial,maximum={},2,512\n" + memory + """
            local m = assert(M.exact(5001))
            collectgarbage() collectgarbage()
            local before = collectgarbage("count")
            for _=1,3 do
                for _,name in ipairs({%s}) do m[name] = 1 end
                m.yield = nil
            end
            collectgarbage() collectgarbage()
            local more = collectgarbage("count")-before
            assert(more<8, "the table grew by "..more.." KB")
            assert(m.room==5001 and m[5000]==0 and m[5001]==nil)
        """ % names
        out = subprocess.run([bench.LUA, "-"], input=script, text=True, capture_output=True, timeout=60)
        self.assertEqual(out.returncode, 0, out.stderr)


if __name__ == "__main__":
    unittest.main()
