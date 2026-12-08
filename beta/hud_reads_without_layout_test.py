#!/usr/bin/env python3
"""Two reads a turn that no longer lay the page out: the rules that keep it so, run as they ship.

A box read after the page has changed makes the browser lay the page out
before it can answer, and every one of the page's layouts starts at the
document. Traced in play on a 4 GB laptop (2026-12-08,
docs/VIEWER_SMOOTHNESS.md, "A turn laid the page out eleven times"), scripts
laid the page out about eleven times for each state it drew. Two of those
reads had nothing new to learn:

  * the sky's frame asked for the canvas's box on every call to see where the
    live research box stands, and the research box is hidden in the
    spectator's viewer;
  * the victory tracker asked its rail for its size, and a path for its width,
    after every turn had patched the standings, when only a resize changes
    them.

The functions are cut out of `web/assets/app.js` and `web/assets/app_camera.js`
as they ship and run in node on stand-ins for the browser.
"""

from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import unittest

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "web" / "assets"


def source(script: str) -> str:
    return (ASSETS / script).read_text(encoding="utf-8").replace("\r\n", "\n")


def function(script: str, name: str) -> str:
    text = source(script)
    start = text.index(f"\nfunction {name}(") + 1
    return text[start:text.index("\n}\n", start) + 2]


def statement(script: str, prefix: str) -> str:
    text = source(script)
    start = text.index(f"\n{prefix}") + 1
    end = start
    while True:
        end = text.index(";\n", end) + 2
        if end >= len(text) or not text[end].isspace() or text[end] == "\n":
            return text[start:end]


def code(body: str) -> str:
    return "\n".join(line for line in body.split("\n") if not line.strip().startswith("//"))


def node(script: str):
    out = subprocess.run(["node", "-e", script], check=True, capture_output=True, text=True).stdout
    return json.loads(out)


LIVE_STAND_INS = """
let canvasReads = 0, live = null;
const cv = {getBoundingClientRect() { canvasReads++; return {left: 100, top: 50}; }};
const document = {getElementById(id) { return id === "livepause" ? live : null; }};
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class TheSkysFrameReadsNoCanvasWhileTheResearchBoxIsHidden(unittest.TestCase):
    def ask(self, steps: str):
        return node(LIVE_STAND_INS + function("app.js", "liveControlsBox") + steps)

    def test_a_hidden_research_box_reads_nothing(self):
        said = self.ask('live = {hidden: true}; const box = liveControlsBox();'
                        'console.log(JSON.stringify({box, canvasReads}));')
        self.assertEqual(said, {"box": None, "canvasReads": 0})
        said = self.ask('const box = liveControlsBox(); console.log(JSON.stringify({box, canvasReads}));')
        self.assertEqual(said, {"box": None, "canvasReads": 0})

    def test_a_showing_box_is_placed_on_the_canvas(self):
        said = self.ask(
            'live = {hidden: false, getBoundingClientRect: () => ({left: 600, right: 800, top: 300, bottom: 500,'
            ' width: 200, height: 200})};'
            'const own = liveControlsBox(); const reads = canvasReads;'
            'const given = liveControlsBox({left: 0, top: 0});'
            'console.log(JSON.stringify({own, reads, given, canvasReads}));')
        self.assertEqual(said["own"], {"left": 500, "right": 700, "top": 250, "bottom": 450})
        self.assertEqual(said["reads"], 1)
        # A caller that already holds its origin is not read for it again.
        self.assertEqual(said["given"], {"left": 600, "right": 800, "top": 300, "bottom": 500})
        self.assertEqual(said["canvasReads"], 1)

    def test_the_frame_lets_the_box_read_the_canvas(self):
        frame = code(function("app_camera.js", "observedFrameRect"))
        self.assertIn("openBesideBox({left, right, top, bottom}, liveControlsBox())", frame)
        self.assertNotIn("getBoundingClientRect", frame)


RAIL_STAND_INS = """
let reads = 0, refits = 0, observers = [];
const state = {};
class ResizeObserver {
  constructor(callback) { this.callback = callback; this.targets = []; observers.push(this); }
  observe(target, options) { this.targets.push({target, options}); }
  disconnect() { this.targets = []; }
}
function rail(width, height) {
  return {w: width, h: height,
          get clientWidth() { reads++; return this.w; }, get clientHeight() { reads++; return this.h; }};
}
function syncVictoryLeaderCapacity() { refits++; }
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class TheVictoryRailIsMeasuredWhenItMoves(unittest.TestCase):
    def run_rail(self, steps: str):
        return node(RAIL_STAND_INS + statement("app.js", "let victoryRail = null;") +
                    statement("app.js", "const victoryRailObserver = ") +
                    function("app.js", "victoryRailBox") + steps)

    def test_a_turn_reads_the_box_the_last_layout_left(self):
        said = self.run_rail(
            'const r = rail(240, 400); const first = victoryRailBox(r); const once = reads;'
            'const again = victoryRailBox(r);'
            'console.log(JSON.stringify({first: [first.width, first.height], once, reads, refits,'
            ' box: observers[0].targets[0].options.box}));')
        self.assertEqual(said["first"], [240, 400])
        self.assertEqual(said["once"], 2)
        self.assertEqual(said["reads"], 2)
        self.assertEqual(said["refits"], 0)
        # Hidden rows can take a scrollbar away; that must not ask for a fit.
        self.assertEqual(said["box"], "border-box")

    def test_a_resized_rail_is_read_and_fitted_again(self):
        said = self.run_rail(
            'const r = rail(240, 400); victoryRailBox(r);'
            'const ro = observers[0]; ro.callback([{target: r}]); const still = refits;'
            'r.h = 300; ro.callback([{target: r}]);'
            'const box = victoryRailBox(r);'
            'console.log(JSON.stringify({still, refits, box: [box.width, box.height]}));')
        self.assertEqual(said["still"], 0)
        self.assertEqual(said["refits"], 1)
        self.assertEqual(said["box"], [240, 300])

    def test_a_new_rail_is_measured_and_watched_instead(self):
        said = self.run_rail(
            'const a = rail(240, 400), b = rail(200, 380); victoryRailBox(a); const box = victoryRailBox(b);'
            'console.log(JSON.stringify({box: [box.width, box.height], watched: observers[0].targets.length,'
            ' isB: observers[0].targets[0].target === b}));')
        self.assertEqual(said, {"box": [200, 380], "watched": 1, "isB": True})


class TheTrackerAsksNoLayoutOnATurn(unittest.TestCase):
    def test_the_fit_reads_the_kept_box(self):
        fit = code(function("app.js", "fitVictoryTracker"))
        self.assertIn("const room = rail ? victoryRailBox(rail) : null;", fit)
        self.assertNotIn("clientHeight", fit)
        self.assertNotIn("clientWidth", fit)

    def test_the_type_guard_key_asks_no_layout(self):
        sync = code(function("app.js", "syncVictoryLeaderCapacity"))
        key = sync[sync.index("const key = "):sync.index("if (key !== victoryTypeGuard.key)")]
        self.assertIn("${width}|${columns}", key)
        self.assertNotIn("clientWidth", key)
        # The names are measured only when the key moves.
        self.assertLess(sync.index("if (key !== victoryTypeGuard.key)"), sync.index("name.scrollWidth"))


if __name__ == "__main__":
    unittest.main()
