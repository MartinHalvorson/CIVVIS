#!/usr/bin/env python3
"""A picture in which only the map moved changes next to nothing on the page.

One style changed beside the map makes the browser style, paint and layer the page
for that picture. The compass needle (`turnCompassNeedle`, web/assets/app_camera.js)
and the clock's hundredths (`paintLiveClockWithFrame`, web/assets/app_clock.js) did
that to nearly every picture of a zoom on a slow computer.
"""
from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import unittest

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "web" / "assets"
NODE = shutil.which("node")


def text(name: str) -> str:
    return (ASSETS / name).read_text(encoding="utf-8").replace("\r\n", "\n")


def cut(name: str, begin: str, end: str) -> str:
    source = text(name)
    start = source.index(begin)
    return source[start:source.index(end, start)]


def function(name: str, script: str = "app.js") -> str:
    source = text(script)
    start = source.index(f"function {name}(")
    return source[start:source.index("\n}\n", start) + 3]


def node(script: str):
    return json.loads(subprocess.run([NODE, "-"], input=script, check=True, capture_output=True,
                                     text=True, encoding="utf-8").stdout)


NEEDLE = ("app_camera.js", "const NEEDLE_STEP = ", "\nconst EMPIRE_RECON_UNITS = ")
# The page's compass and timers, all run by hand.
PAGE = """
let writes = 0, timers = [];
const SUN = Math.PI * 1.25, YS = 0.7, cam = {rot: 0};
let LITF = 1, SHX = 0, SHY = 0, COSR = 1, SINR = 0;
let compassNeedle = {style: {set transform(v) { writes++; this.shown = v; }}};
const setTimeout = (run, ms) => { timers.push({run, ms}); return timers.length; };
const clearTimeout = id => { if (id) timers[id - 1].run = null; };
const waiting = () => timers.filter(timer => timer.run).length;
const pass = () => { for (const timer of timers) { const run = timer.run; timer.run = null; run?.(); } };
const degrees = d => d * Math.PI / 180;
"""


@unittest.skipUnless(NODE, "needs node to run the page's code")
class TheNeedle(unittest.TestCase):
    def page(self, script: str):
        return node(PAGE + cut(*NEEDLE) + function("setRot") + script)

    def test_hairs_wait_and_a_turn_is_shown_with_its_picture(self):
        said = self.page("""
setRot(0); setRot(0); const first = writes, idle = timers.length;
for (let i = 1; i <= 15; i++) setRot(degrees(i / 10));
const hairs = writes - first, timersThen = waiting(), wait = timers[0].ms;
pass(); const rested = compassNeedle.style.shown, afterRest = writes - first;
const from = writes; for (let i = 0; i < 20; i++) setRot(degrees(10 + 3 * i));
console.log(JSON.stringify({first, idle, hairs, timersThen, wait, rested, afterRest, turned: writes - from,
                            shown: compassNeedle.style.shown, last: `rotate(${degrees(67)}rad)`, want: `rotate(${degrees(1.5)}rad)`}));
""")
        self.assertEqual(said["idle"], 0, "a globe that is not turned has nothing to come back for")
        self.assertEqual((said["first"], said["hairs"], said["timersThen"], said["wait"]), (1, 0, 1, 250))
        self.assertEqual((said["rested"], said["afterRest"]), (said["want"], 1), "a needle at rest stands exactly right")
        self.assertEqual((said["turned"], said["shown"]), (20, said["last"]))

    def test_hairs_add_up_to_a_turn(self):
        said = self.page("""
setRot(0); const at = [];
for (let i = 1; i <= 50; i++) { const before = writes; setRot(degrees(i / 10)); if (writes > before) at.push(i / 10); }
console.log(JSON.stringify(at));
""")
        self.assertEqual(len(said), 2)
        for got, want in zip(said, (2, 4)):
            self.assertAlmostEqual(got, want, delta=.11)

    def test_the_first_paint_and_compass_face_north_and_manual_turns_still_work(self):
        opening = cut("app.js", "if (newWorld) setRot(", "\n")
        said = self.page(function("resetMapFacing") + """
const mobiusMainIsStrip = () => false, orbitCamera = delta => setRot(cam.rot + delta);
function renderFacing(newWorld) { """ + opening + """ }
setRot(degrees(120)); renderFacing(true); const start = [cam.rot, compassNeedle.style.shown];
setRot(degrees(60)); renderFacing(false); const turned = cam.rot;
resetMapFacing();
console.log(JSON.stringify([start, turned, cam.rot, compassNeedle.style.shown]));
""")
        self.assertEqual(said[0], [0, "rotate(0rad)"])
        self.assertAlmostEqual(said[1], 3.141592653589793 / 3)
        self.assertEqual(said[2:], [0, "rotate(0rad)"])

    def test_a_page_without_a_compass_still_turns(self):
        self.assertEqual(self.page("""
compassNeedle = null; setRot(degrees(30)); pass(); console.log(JSON.stringify([writes, cam.rot > .5]));
"""), [0, True])


@unittest.skipUnless(NODE, "needs node to run the page's code")
class TheHundredths(unittest.TestCase):
    def posts(self, apart: float, lean: bool = False, seconds: float = 3) -> list[float]:
        clock = text("app_clock.js")
        return node(f"""
let ms = 0, lean = {json.dumps(lean)}; const at = [];
const liveClock = {{runningSince: 1}}, liveClockMs = () => ms, leanEffects = () => lean, liveClockValue = {{isConnected: true}};
const paintLiveClock = () => at.push(ms);
""" + clock[clock.index("const LIVE_CLOCK_POST_MS ="):] + f"""
for (; ms < {seconds * 1000}; ms += {apart}) paintLiveClockWithFrame();
console.log(JSON.stringify(at));
""")

    def test_every_third_picture_at_any_rate(self):
        for rate in (60, 30, 20, 12):
            posts = self.posts(1000 / rate)
            self.assertGreaterEqual(len(posts), 3 * rate / 3 - 1, rate)
            self.assertLessEqual(len(posts), 3 * rate / 3 + 4, f"{rate} pictures a second: a third, and a new second's own")

    def test_a_fast_screen_and_a_lean_page_keep_their_pace(self):
        self.assertLessEqual(len(self.posts(1000 / 240)), 3 * 1000 / 45 + 4)
        self.assertLessEqual(len(self.posts(1000 / 60, lean=True)), 3 * 10 + 4)

    def test_a_new_second_has_its_own_picture(self):
        posts = self.posts(50)
        for second in (0, 1000, 2000):
            self.assertIn(second, posts)


if __name__ == "__main__":
    unittest.main()
