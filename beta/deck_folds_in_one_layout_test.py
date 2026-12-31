#!/usr/bin/env python3
"""Folding the command deck lays the page out and paints the map once.

A click on the deck's button moved the map's edges, and the standings' size
observer then drew the table again in its new band, each time fitting and
painting the map: four paints and seven layouts of the whole page before the
click showed (2026-12-23). `paintMapOnceAfter` holds the paint for the last
step. These run the real functions in node.
"""
from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import unittest

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "web" / "assets"
NODE = shutil.which("node")


def function(name: str, file: str = "app.js") -> str:
    text = (ASSETS / file).read_text(encoding="utf-8").replace("\r\n", "\n")
    start = text.index(f"function {name}(")
    return text[start:text.index("\n}\n", start) + 3]


HARNESS = r"""
let mapPaintHold = null, renderOwesMapPaint = false, paints = 0, charts = 0, reads = 0;
const state = {}, draw = () => { paints++; }, drawMini = () => { charts++; };
const area = {get clientWidth() { reads++; return 900; }, clientHeight: 600};
__FUNCTIONS__
const out = {}, count = work => { paints = charts = 0; work(); return [paints, charts]; };
out.alone = count(repaintMap);
out.held = count(() => paintMapOnceAfter(() => { repaintMap(); repaintMap(); paintMapOnceAfter(repaintMap, true); }));
out.nothingMoved = count(() => paintMapOnceAfter(() => {}));
out.inRender = count(() => { renderOwesMapPaint = true; paintMapOnceAfter(repaintMap); renderOwesMapPaint = false; });
out.threw = count(() => { try { paintMapOnceAfter(() => { repaintMap(); throw new Error("x"); }); } catch (_) {} });
out.released = mapPaintHold === null;
const asked = work => { reads = 0; work(); return reads; };
out.askedOnce = asked(() => paintMapOnceAfter(() => { mapAreaSize(); mapAreaSize(); mapAreaSize(); }, true));
out.askedEachTime = asked(() => paintMapOnceAfter(() => { mapAreaSize(); mapAreaSize(); }));
out.askedAfter = asked(() => { mapAreaSize(); mapAreaSize(); });
console.log(JSON.stringify(out));
"""


@unittest.skipUnless(NODE, "needs node")
class OneLayoutOnePaint(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        script = HARNESS.replace("__FUNCTIONS__", "\n".join(
            function(name) for name in ("mapAreaSize", "repaintMap", "paintMapOnceAfter")))
        cls.out = json.loads(subprocess.run([NODE, "-e", script], check=True, capture_output=True, text=True).stdout)

    def test_the_map_is_painted_once_for_all_the_steps(self):
        self.assertEqual(self.out["alone"], [1, 1])
        self.assertEqual(self.out["held"], [1, 1])
        self.assertEqual(self.out["threw"], [1, 1])
        self.assertTrue(self.out["released"])

    def test_a_layout_that_moved_nothing_paints_nothing(self):
        self.assertEqual(self.out["nothingMoved"], [0, 0])

    def test_a_render_on_its_way_still_paints_for_itself(self):
        self.assertEqual(self.out["inRender"], [0, 0])

    def test_the_area_is_measured_once_only_while_it_is_being_fitted(self):
        self.assertEqual(self.out["askedOnce"], 1)
        self.assertEqual(self.out["askedEachTime"], 2)
        self.assertEqual(self.out["askedAfter"], 2)


class TheDeckUsesIt(unittest.TestCase):
    def test_the_masthead_takes_its_band_inside_the_click(self):
        toggle = function("togglePanel")
        self.assertLess(toggle.index("paintMapOnceAfter("), toggle.index("syncResponsiveTypeBox(hud"))
        self.assertLess(toggle.index("syncResponsiveTypeBox(hud"), toggle.index("resize();"))
        self.assertIn("}, true);", toggle)

    def test_the_standings_leave_the_fit_to_whoever_is_fitting(self):
        draw = function("drawPlayerHud")
        self.assertIn("if (!fitted) refitMapAreaToChrome();", draw)
        self.assertIn("const trackFocus = !fitted &&", draw)
        self.assertLess(draw.index("syncPlayerHudShedColumns();"), draw.index("drawVictoryTracker();"))

    def test_the_ground_is_not_painted_again_inside_the_click(self):
        self.assertIn("PLANET_GPU.map.cameraMovedAt = performance.now();",
                      function("keepWholePlanetInView", "app_camera.js"))


@unittest.skipUnless(NODE, "needs node")
class AShutSectionWhileThePageOpens(unittest.TestCase):
    """Chrome lays the hidden body of a shut <details> out for its form filler
    and its page reader as a page loads: a tenth of an opening's work."""

    def test_it_has_no_body_until_it_is_findable(self):
        page = (ASSETS.parent / "index.html").read_text(encoding="utf-8")
        self.assertIn("  #side .sidebar-section:not([open], .findable)::details-content { display: none; }\n", page)
        # Only the page's scripts say a section is findable: none is from the start.
        self.assertNotRegex(page, r'class="[^"]*\bfindable\b')

    def test_it_is_findable_after_the_opening_or_when_words_are_sought(self):
        setup = (ASSETS / "app_setup.js").read_text(encoding="utf-8")
        start = setup.index("const SECTIONS_FINDABLE_AFTER_MS = ")
        block = setup[start:setup.index("\n// ---- ", start)]
        out = json.loads(subprocess.run([NODE, "-e", r"""
const run = act => {
  const on = {}, sections = [new Set(), new Set()], timers = [];
  const page = {SIDEBAR_SECTIONS: "deck", document: {querySelectorAll: what => what === "deck" ? sections.map(classList => ({classList})) : []},
    addEventListener: (what, heard) => { on[what] = heard; }, removeEventListener: (what, heard) => { if (on[what] === heard) delete on[what]; },
    setTimeout: (work, wait) => timers.push([work, wait])};
  page.window = page;
  new Function(...Object.keys(page), BLOCK)(...Object.values(page));
  act(on, timers);
  return [sections.map(classes => [...classes].join()).join("|"), "keydown" in on];
};
const press = event => run(on => on.keydown(event));
console.log(JSON.stringify({opening: run(() => {}), loaded: run((on, timers) => { on.load(); if (timers[0][1] < 10000) throw 0; }),
  later: run((on, timers) => { on.load(); timers[0][0](); }), ctrl: press({key: "f", ctrlKey: true}), cmd: press({key: "F", metaKey: true}),
  next: press({key: "F3"}), typed: press({key: "f"}), copied: press({key: "c", ctrlKey: true})}));
""".replace("BLOCK", json.dumps(block))], check=True, capture_output=True, text=True).stdout)
        unseen, findable = ["|", True], ["findable|findable", False]
        self.assertEqual(out, {"opening": unseen, "loaded": unseen, "typed": unseen, "copied": unseen,
                               "later": findable, "ctrl": findable, "cmd": findable, "next": findable})


if __name__ == "__main__":
    unittest.main()
