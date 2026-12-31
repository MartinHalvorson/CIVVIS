"""Loading all pages must resolve forward calls, aliases and replacements."""
from pathlib import Path
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
from civ6_control.planner.direct import CAPTURES, bind_calls  # noqa: E402
import test_workshop_planner as bench  # noqa: E402
from test_workshop_planner_calls import calls  # noqa: E402


class DirectCalls(unittest.TestCase):
    def test_skip_data_templates_and_occupied_names(self):
        chunks = [
            'M.packed{"F[9](m)"}\n', "F[4]=F[9]\n", "F[3]=D.X.wrap(F[3])\n",
            "do\nlocal function f(slot,K0)\nF[slot]=function(m) F[9](m) end\nend\nend\n",
            "F[0]=function(m) return F[m.g0](m),D.F[3](m) end\n",
            "F[1]=function(m) return F[9](m),ya end\n",
            "F[2]=function(m) return 'F[9](m)' end\n",
            "F[3]=function(m) return [[F[9](m)]] end\n",
            "F[4]=function(m) return 0 -- F[9](m)\nend\n",
        ]
        self.assertEqual(list(bind_calls(chunks, 4000)), chunks)

    def test_page_limit_includes_bindings(self):
        code = "F[1]=function(m) return F[2](m) end\n"
        block, = bind_calls([code], 4000)
        self.assertNotIn("F[2](m)", block)
        self.assertEqual(list(bind_calls([code], len(block))), [block])
        self.assertEqual(list(bind_calls([code], len(block) - 1)), [code])

    def test_aliases_and_templates_can_separate_callers_but_page_locals_cannot(self):
        a = "F[0]=function(m) return F[2](m) end\n"
        b = "F[1]=function(m) return F[2](m) end\n"
        middle = "F[2]=F[9]\n", "do\nlocal function f(slot,K0)\nF[slot]=function(m) F[2](m) end\nend\nend\n"
        block, = bind_calls([a, *middle, "", b], 4000)
        self.assertIn("".join(middle), block)
        self.assertEqual(block.count("F[2](m)"), 1)
        self.assertEqual(block.count("return ya(m)"), 2)
        for code in ("local keep=F[2]\n", "F[7]=function(m) return ya end\n"):
            first, kept, last = bind_calls([a, code, b], 4000)
            self.assertEqual(code, kept)
            self.assertIn("D.ready", first)
            self.assertIn("D.ready", last)

    @bench.TOOLS
    def test_each_body_has_its_own_capture_limit_even_inside_a_block(self):
        self.assertLessEqual(len(planner._ALIASES) + 11 + CAPTURES, 60)
        chunks = []
        for i in range(8):
            targets = list(range(i * CAPTURES, (i + 1) * CAPTURES)) + [0]
            add = "+".join(f"F[{k}](m)" for k in targets)
            chunks.append(f"F[{200+i}]=function(m) return {add} end\n")
        blocks = list(bind_calls(chunks, 5000))
        self.assertGreater(len(blocks), 1)
        self.assertLess(len(blocks), len(chunks))
        self.assertIn("F[0](m)", blocks[0])
        program = """
        local F,D={},{ready={}}
        for i=0,199 do F[i]=function(m) return i end end
        """ + "".join(blocks) + f"""
        for i=1,#D.ready do D.ready[i]() end
        for i=0,7 do
            local sum=0
            for j=1,{CAPTURES} do sum=sum+i*{CAPTURES}+j-1 end
            assert(F[200+i](nil)==sum)
        end
        """
        subprocess.run([bench.LUA, "-"], input=program, text=True, check=True, timeout=10)

    @bench.TOOLS
    def test_late_wrapper_and_recursive_calls_share_no_seat_state(self):
        chunks = [
            "L[0][0]=function(m) return F[1](m,3),F[3](m,0) end\n",
            "F[1]=function(m,n) if n==0 then return m.x end return F[2](m,n-1) end\n",
            "F[2]=function(m,n) if n==0 then return m.x end return F[1](m,n-1) end\n",
            "F[3]=F[2]\n",
            "F[2]=wrap(F[2])\n",
        ]
        text = "".join(bind_calls(chunks, 4000))
        self.assertNotIn("F[2](m,", text)
        program = """
        local F,D,L={},{ready={}},{[0]={}}
        local function wrap(f) return function(...) return 1+f(...) end end
        """ + text + """
        for i=1,#D.ready do D.ready[i]() end
        D=nil
        for i=1,3 do
            local first,alias=L[0][0]({x=i})
            assert(first==i+2 and alias==i)
        end
        """
        subprocess.run([bench.LUA, "-"], input=program, text=True, check=True, timeout=10)

    @bench.TOOLS
    def test_link_after_slot_assignment_and_page_breaks(self):
        inputs = [(s, bytes([i]) * 4) for i in (17, 0, 255) for s in (1, 0)]
        _, pages = bench.compare_pages(calls(), inputs, page=63100)
        self.assertIn("F[101](m)", pages["CivvisPlanner0000.lua"])
        self.assertIn("D.ready[", pages["CivvisPlanner0001.lua"])


if __name__ == "__main__":
    unittest.main()
