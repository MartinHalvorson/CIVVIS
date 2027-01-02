#!/usr/bin/env python3
"""A map at rest asks for no frames: the two rules that keep it so, run as they ship.

Operator, a standing rule since 2026-11-23: "please be careful about a memory
blowup on civvis. considering the typical amount of memory people computres
have". Measured on 2026-11-28 (PR #6117): at the end of a game each of Doctor
Strange's boxes drew its whole map about twenty times a second for nothing,
and the garbage each drawing leaves Blink's heap took a tab on the 8 GB budget
from 1.6 GB to 2.1-2.2 GB within a minute. Two things kept the maps drawing:

  * `web/assets/app_setup.js`, "A finished move is let go of, drawn or not":
    the flat board let a unit's move go only when it drew that unit, so the
    move of a unit that died or walked out of sight stayed in `anim.moves`
    and the map counted itself as moving for ever. Every move whose time has
    run is let go of before each animation frame now, drawn or not;
  * `web/assets/app_debugger.js`, in Doctor Strange's box (`STRANGE_PANE`): a
    satellite over the flat board asks for frames as fast as the map can be
    drawn (`flatSkyAnimating`). In a box nobody has touched for 1.5 s it asks
    for none, unless a launch is in flight.

Each section is cut out of the script as it ships and run in node on
stand-ins for the browser, so what is checked is the page's own code.
"""

from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import unittest

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "web" / "assets"


def cut(script: str, begin: str, end: str) -> str:
    text = (ASSETS / script).read_text(encoding="utf-8")
    start = text.index(begin)
    return text[start:text.index(end, start)]


def node(script: str):
    out = subprocess.run(["node", "-e", script], check=True, capture_output=True, text=True).stdout
    return json.loads(out)


def moves_section() -> str:
    # The rule alone: its heading, its note and its one block, to the brace
    # that closes the block. The cut used to run on to the next heading this
    # file knew, 700 lines further down, and so ran in node whatever anyone
    # had since put in between. On 2026-12-15 that was a cache of the page's
    # text fitting (#7949), which wraps a function the page defines and node
    # on three stand-ins does not: both tests here failed on a name they have
    # nothing to do with.
    return cut("app_setup.js", "// ---- A finished move is let go of, drawn or not", "\n}\n") + "\n}\n"


def box_section() -> str:
    # The box's animation block, from its first line to the next rule after it.
    return cut("app_debugger.js", 'if (typeof animTick === "function") {\n    let touched',
               "// Nor, while the worlds move, is the hidden minimap's frame")


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class FinishedMovesGo(unittest.TestCase):
    def ticked(self, moves: dict, now: float):
        """The moves the page's own animation tick still sees at `now`, after the rule ran."""
        stand_in = (
            f"const anim = {{moves: new Map(Object.entries({json.dumps(moves)}))}};\n"
            "const seen = [];\n"
            "let animTick = function (now) { seen.push([now, [...anim.moves.keys()].sort()]); };\n"
            + cut("app.js", "const walkIsOver = ", "\n") + "\n"
        )
        return node(stand_in + moves_section() + f"\nanimTick({now});\nconsole.log(JSON.stringify(seen));\n")

    def test_what_is_run_is_the_rule_and_nothing_after_it(self):
        code = [line for line in moves_section().splitlines() if line.strip() and not line.startswith("//")]
        self.assertEqual((code[0], code[-1]), ("{", "}"))
        self.assertLess(len(code), 15, "the rule is one short block")
        self.assertEqual(sum("anim.moves.delete(" in line for line in code), 1)
        self.assertEqual(sum(line.lstrip().startswith("animTick = function") for line in code), 1)

    def test_a_move_whose_time_has_run_is_let_go_of_before_the_frame(self):
        moves = {
            "done": {"t0": 0, "dur": 450},       # ran out long ago: its unit is gone
            "edge": {"t0": 550, "dur": 450},     # runs out on this very frame
            "going": {"t0": 800, "dur": 450},    # still on its way
        }
        self.assertEqual(self.ticked(moves, 1000), [[1000, ["going"]]])

    def test_a_move_still_on_its_way_stays_and_the_tick_runs_as_before(self):
        moves = {"going": {"t0": 900, "dur": 180}}
        self.assertEqual(self.ticked(moves, 1000), [[1000, ["going"]]])
        self.assertEqual(self.ticked({}, 1000), [[1000, []]])


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class CraftInOrbitInABox(unittest.TestCase):
    def asked(self, steps: str, craft: bool = True):
        """What the box's `flatSkyAnimating` says after `steps` (JS run on the stand-ins)."""
        stand_in = (
            "let clock = 0;\n"
            "const performance = {now: () => clock};\n"
            "const listeners = {};\n"
            "function addEventListener(kind, listener) { listeners[kind] = listener; }\n"
            "function requestAnimationFrame() {}\n"
            "const moving = () => false;\n"
            "let animTick = function () {};\n"
            "let launches = [];\n"
            "function activeSkyLaunches() { return launches; }\n"
            f"let flatSkyAnimating = function () {{ return {json.dumps(craft)}; }};\n"
            "const said = [];\n"
            "const ask = () => said.push(flatSkyAnimating());\n"
        )
        return node(stand_in + box_section() + "\n" + steps + "\nconsole.log(JSON.stringify(said));\n")

    def test_nobody_at_the_box_and_no_launch_asks_for_no_frames(self):
        self.assertEqual(self.asked("clock = 60000; ask();"), [False])

    def test_a_launch_in_flight_still_flies(self):
        self.assertEqual(self.asked("clock = 60000; launches = [{}]; ask(); launches = []; ask();"), [True, False])

    def test_a_person_moving_the_map_keeps_the_craft_moving_for_a_moment(self):
        steps = ("clock = 60000; listeners.pointerdown({type: 'pointerdown'}); ask();"
                 " clock = 61400; ask(); clock = 61600; ask();"
                 # A pointer passing over the box is not a hand on its map; a drag is.
                 " listeners.pointermove({type: 'pointermove', buttons: 0}); ask();"
                 " listeners.pointermove({type: 'pointermove', buttons: 1}); ask();"
                 " clock = 70000; listeners.wheel({type: 'wheel'}); ask();")
        self.assertEqual(self.asked(steps), [True, True, False, False, True, True])

    def test_a_sky_with_nothing_in_it_asks_for_nothing_even_when_touched(self):
        steps = "clock = 60000; listeners.pointerdown({type: 'pointerdown'}); ask(); launches = [{}]; ask();"
        self.assertEqual(self.asked(steps, craft=False), [False, False])


if __name__ == "__main__":
    unittest.main()
