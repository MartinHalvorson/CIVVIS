#!/usr/bin/env python3
"""The globe's WebGL paths do not wait for the graphics process to answer.

A WebGL call that returns an answer (getError, a link or compile status,
readPixels into an array) waits for the graphics process's one thread to
reach it, behind the painting of the whole page. On a 4 GB laptop the page's
own questions held it 2.5 s while the world came up
(docs/VIEWER_SMOOTHNESS.md, "The page waited for the graphics process to
answer"). These read `web/assets/app.js` to keep those questions off the
paths that run every boot.
"""
from __future__ import annotations

import json
import pathlib
import re
import subprocess
import unittest

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "web" / "assets"


def source(name: str = "app.js") -> str:
    return (ASSETS / name).read_text(encoding="utf-8").replace("\r\n", "\n")


def function(name: str, script: str = "app.js") -> str:
    text = source(script)
    start = text.index(f"function {name}(")
    return text[start:text.index("\n}\n", start)]


def code(body: str) -> str:
    return "\n".join(line for line in body.split("\n") if not line.strip().startswith("//"))


CAUGHT_UP = r"""
let now = 0;
const timers = [];
const setTimeout = (fn, ms) => timers.push({at: now + ms, fn});
const performance = {now: () => now};
// Each fence signals `lags.shift()` ms after it is made.
let lags;
const gl = {SYNC_GPU_COMMANDS_COMPLETE: 1, SYNC_STATUS: 2, SIGNALED: 3,
  isContextLost: () => false, flush() {}, deleteSync() {},
  fenceSync() { return {done: now + lags.shift()}; },
  getSyncParameter(fence) { return now >= fence.done ? 3 : 0; }};
__BLOCK__
const run = (given) => {
  lags = given.slice(); now = 0; timers.length = 0;
  let read = null;
  planetGpuWhenCaughtUp(gl, () => { read = now; });
  while (read === null && timers.length) {
    timers.sort((a, b) => a.at - b.at);
    const next = timers.shift(); now = next.at; next.fn();
  }
  return read;
};
console.log(JSON.stringify([
  run([40, 60]),                 // caught up at once: read after the second fence
  run([1500, 900, 300, 80]),     // behind, then caught up
  run(Array(400).fill(400)),     // never caught up: read at the wait's end
]));
"""


class TheFirstFrameIsReadWhenTheGraphicsProcessHasCaughtUp(unittest.TestCase):
    def test_a_fresh_fence_that_signals_quickly_or_the_wait_lets_the_read_go(self):
        text = source()
        block = text[text.index("function planetGpuWhenDone("):text.index("// A path that finds, after the fact")]
        block = block.replace("const PLANET_GPU_CAUGHT_UP_MS", "var PLANET_GPU_CAUGHT_UP_MS")
        done = subprocess.run(["node", "-e", CAUGHT_UP.replace("__BLOCK__", block)],
                              capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        quick, behind, never = json.loads(done.stdout)
        self.assertEqual(quick, 100)     # first fence signals at 40, the fresh one 60 ms later
        self.assertGreater(behind, 2700)
        self.assertLess(behind, 3000)
        self.assertGreaterEqual(never, 10000)
        self.assertLess(never, 10900)


class TheWholeGlobeAsksNothingThatWaits(unittest.TestCase):
    def test_the_painter_asks_no_get_error(self):
        self.assertNotIn("getError", code(function("drawPlanetGpuMap")))

    def test_the_first_frame_is_read_back_through_a_fence(self):
        probe = code(function("planetGpuMapProbe"))
        self.assertIn("gl.bindBuffer(gl.PIXEL_PACK_BUFFER, buffer);", probe)
        self.assertIn("gl.readPixels(x, y, side, side, gl.RGBA, gl.UNSIGNED_BYTE, 0);", probe)
        self.assertLess(probe.index("planetGpuWhenCaughtUp(gl, () => {"), probe.index("gl.getBufferSubData("))
        # Read straight into an array, readPixels waits.
        self.assertIsNone(re.search(r"readPixels\([^)]*pixels\)", probe))

    def test_a_larger_bake_or_mark_sheet_is_read_back_again(self):
        painter = code(function("drawPlanetGpuMap"))
        self.assertIn("faceSize > (gpu.mapProbedFace || 0) || atlas > (gpu.mapProbedAtlas || 0)", painter)
        self.assertIn("gpu.mapProbed = false;", painter)
        self.assertIn("if (!gpu.mapProbed) planetGpuMapProbe(gpu, centerPx);", painter)

    def test_both_programs_are_linked_before_either_is_asked_about(self):
        resources = code(function("planetGpuMapResources"))
        ocean_linked = resources.index("const oceanLinked = planetGpuMapLink(")
        self.assertLess(resources.index("const groundLinked = planetGpuMapLink("), ocean_linked)
        self.assertLess(ocean_linked, resources.index("const ground = planetGpuMapProgram(gl, groundLinked,"))
        link = code(function("planetGpuMapLink", "app_palette.js"))
        self.assertNotIn("getProgramParameter", link)
        self.assertNotIn("getShaderParameter", link)

    def test_a_fence_is_polled_not_waited_on(self):
        when = code(function("planetGpuWhenDone"))
        self.assertIn("gl.getSyncParameter(fence, gl.SYNC_STATUS) !== gl.SIGNALED", when)
        self.assertIn("setTimeout(poll, 20)", when)
        self.assertNotIn("clientWaitSync", when)


class TheNarrowSurfaceAsksOnItsOwnFrame(unittest.TestCase):
    def test_context_creation_does_not_ask_about_the_surface_program(self):
        create = code(function("createPlanetGpu"))
        self.assertNotIn("getProgramParameter", create)
        self.assertNotIn("getUniformLocation", create)
        self.assertNotIn("getProgramParameter", code(function("planetGpuProgram")))

    def test_the_surface_asks_on_its_first_frame(self):
        surface = code(function("drawPlanetGpuSurface"))
        self.assertLess(surface.index("if (!planetGpuSurfaceProgram(gpu)) return false;"),
                        surface.index("gl.useProgram(gpu.program);"))
        # On WebGL 2 its getError waits for a fence; WebGL 1 has none and asks at once.
        self.assertLess(surface.index('if (typeof gl.fenceSync === "function")'),
                        surface.index("planetGpuWhenDone(gl, () => {"))


if __name__ == "__main__":
    unittest.main()
