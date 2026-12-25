#!/usr/bin/env python3
"""Ground that a panel hides is left out of a map, and is there when the panel goes.

A world in one of Doctor Strange's two large boxes has its standings and its
victory tracker over its map (`flatCoverTest`, web/assets/app_setup.js). What may
go wrong is ink missing that somebody can see: beside a panel, after a panel has
moved or shrunk, or on a sheet that a glide brings out from under it. The same of
cities, units and their trails past an edge of the map (`flatUnseenTest`).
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


def cover() -> str:
    source = text("app_setup.js")
    start = source.index("// --- Ground that a panel hides")
    return source[start:source.index("// --- end of the ground that a panel hides", start)]


# A map 400 by 200 with its panels: the standings over its top edge, the tracker
# at its foot, 40 pixels between them. The middle of the view is 0, 0.
PAGE = """
const S = 10; let MAPW = 400, MAPH = 200, mapAreaInsets = {left: 0, top: 0, right: 0, bottom: 0};
let cam = {scale: 1}, tilt = 1, strangePaneHudsOn = true, repaints = 0, watching = [], told = null;
const cameraTiltProjection = () => tilt, isNaturalWonder = feature => feature === "wonder";
const box = (left, top, right, bottom) => ({left, top, right, bottom, width: right - left, height: bottom - top});
const page = {map: box(0, 100, 400, 300), playerhud: box(6, 6, 394, 160), victoryhud: box(6, 200, 394, 294)};
const element = id => ({id, getBoundingClientRect: () => page[id]});
const document = {getElementById: element}, cv = {...element("map"), width: 400, height: 200};
let cx = {canvas: cv};
class ResizeObserver { constructor(tell) { told = tell; } observe(e) { watching.push(e.id); } }
const repaintMap = () => { repaints++; draw(); };
const at = (x, y, feature) => [y, x, {pos: [x, y], feature}];
// The tiles of a drawing, by where they stand.
const draw = (tiles = grid) => uncoveredFlatTiles(tiles).map(([y, x]) => [x, y]);
const grid = []; for (let y = -140; y <= 140; y += 10) for (let x = -230; x <= 230; x += 10) grid.push(at(x, y));
const out = {};
"""


@unittest.skipUnless(NODE, "needs node to run the page's code")
class GroundUnderAPanel(unittest.TestCase):
    def page(self, script: str):
        done = subprocess.run([NODE, "-"], input=PAGE + cover() + script + "\nconsole.log(JSON.stringify(out));",
                              check=True, capture_output=True, text=True, encoding="utf-8")
        return json.loads(done.stdout)

    def test_only_what_no_ink_of_can_be_seen_is_left_out(self):
        out = self.page("out.all = grid.length; out.first = draw().length; told(); out.drawn = draw(); out.watching = watching;")
        self.assertEqual(out["watching"], ["map", "playerhud", "victoryhud"])
        # Nothing is known of the panels until the browser has measured them.
        self.assertEqual(out["first"], out["all"])
        drawn = {tuple(place) for place in out["drawn"]}
        self.assertLess(len(drawn), out["all"])
        # In the map's own pixels the panels are 6..394 by ..60 and 100..194. A tile
        # left out stands 33 or more inside one, but for a side past the map's edge.
        for x in range(-230, 231, 10):
            for y in range(-140, 141, 10):
                across, down = x + 200, y + 100
                hidden = 39 < across < 361 and (down < 27 or 133 < down < 161)
                self.assertEqual((x, y) not in drawn, hidden, (across, down))

    def test_a_panel_that_leaves_ground_has_it_drawn_at_once(self):
        out = self.page("""
draw(); told(); draw(); out.settled = repaints;
told(); out.same = repaints;
page.victoryhud = box(6, 190, 394, 294); told(); out.grown = repaints;
draw(); page.victoryhud = box(6, 200, 394, 294); told(); out.shrunk = repaints;
draw(); page.playerhud = box(0, 0, 0, 0); told(); out.gone = repaints;
draw(); page.victoryhud = box(26, 200, 414, 294); told(); out.moved = repaints;
out.first = draw().length < grid.length; strangePaneHudsOn = false; out.off = draw().length === grid.length;
page.victoryhud = box(0, 0, 0, 0); told(); out.whole = repaints;
""")
        self.assertEqual([out[name] for name in ("settled", "same", "grown", "shrunk", "gone", "moved")], [0, 0, 0, 1, 2, 3])
        # A world given a small box shows no panel: it is drawn whole, and owes nothing.
        self.assertEqual((out["first"], out["off"], out["whole"]), (True, True, 3))

    def test_a_panel_past_an_edge_hides_all_of_that_side_and_one_that_comes_costs_nothing(self):
        out = self.page("""
page.map = box(50, 100, 450, 300); page.playerhud = box(250, 90, 460, 310); page.victoryhud = box(0, 0, 0, 0);
draw(); told(); out.drawn = draw(); page.victoryhud = box(56, 90, 100, 310); told(); out.come = repaints;
""")
        # The panel stands from 200 to past 400 of the map's 400 pixels, and over all of its height.
        self.assertEqual({x for x, y in out["drawn"]}, set(range(-230, 31, 10)))
        self.assertEqual(out["come"], 0)

    def test_a_map_that_stands_elsewhere_or_a_wider_sheet_is_drawn_whole(self):
        out = self.page("""
draw(); told(); const cut = draw().length, whole = () => draw().length === grid.length;
out.cut = cut < grid.length;
MAPH = 190; out.size = whole(); MAPH = 200;
mapAreaInsets = {left: 0, top: 12}; out.place = whole(); mapAreaInsets = {left: 0, top: 0};
cx = {canvas: {width: 528, height: 328}}; out.sheet = whole();
cx = {canvas: {width: 400, height: 200}}; out.back = draw().length === cut;
""")
        self.assertEqual(out, {"cut": True, "size": True, "place": True, "sheet": True, "back": True})

    def test_the_view_is_measured_as_the_camera_has_it(self):
        out = self.page("""
draw(); told(); const spans = () => { const hidden = flatCoverTest(33), rows = []; for (let y = -400; y <= 400; y++) if (hidden && hidden(0, y)) rows.push(y); return [rows[0], rows.at(-1), rows.length]; };
out.near = spans(); cam.scale = .5; out.far = spans(); tilt = .5; out.tilted = spans();
cam.scale = 8; tilt = 1; out.close = flatCoverTest(33) === null;
""")
        # Panel feet and heads at 60, 100 and 194 of 200 pixels, 33 units in.
        self.assertEqual(out["near"], [-400, 60, 327 + 27])
        self.assertEqual(out["far"], [-400, 154, (400 - 113) + (154 - 33)])
        self.assertEqual(out["tilted"], [-400, 342, (400 - 193) + (342 - 33)])
        # So near that one tile's ink reaches further than a panel: nothing is left out.
        self.assertTrue(out["close"])

    def test_a_city_is_left_out_only_with_its_nameplate_and_the_glow_round_it(self):
        out = self.page("""
MAPW = 4000; MAPH = 2000; page.map = box(0, 100, 4000, 2100); page.playerhud = box(1806, 6, 2194, 960); cv.width = MAPW; cv.height = MAPH;
draw(); told(); const spans = () => { const hidden = flatCityHidden(), across = [], down = []; for (let n = -400; n <= 400; n++) { if (hidden(n, -380)) across.push(n); if (hidden(0, n)) down.push(n); } return [across[0], across.at(-1), down[0], down.findLast(n => n < 0)]; };
out.near = spans(); cam.scale = .5; out.far = spans();
""")
        # The panel is 194 to either side of the middle and ends 140 above it. A plate is five hex
        # sides of 10 each way and two up, and its glow 8 pixels more at any zoom: 16 units at half size.
        self.assertEqual(out["near"], [-194 + 59, 194 - 59, -400, -140 - 29])
        self.assertEqual(out["far"], [-388 + 67, 388 - 67, -400, -280 - 37])

    def test_what_stands_past_an_edge_is_left_out_with_or_without_panels(self):
        out = self.page("""
const spans = hidden => { const across = [], down = []; for (let n = -900; n <= 900; n++) { if (!hidden(n, 0)) across.push(n); if (!hidden(0, n)) down.push(n); } return [across[0], across.at(-1), down[0], down.at(-1)]; };
strangePaneHudsOn = false; out.unit = spans(flatUnseenTest(33)); out.city = spans(flatCityHidden());
cam.scale = .5; tilt = .8; out.far = spans(flatUnseenTest(33)); out.farCity = spans(flatCityHidden()); cam.scale = 4; tilt = 1; out.close = spans(flatUnseenTest(33)); cam.scale = 1;
// A unit under a panel is unseen as well.
strangePaneHudsOn = true; draw(); told(); const unseen = flatUnseenTest(33); out.panel = [unseen(0, -80), unseen(0, -60), unseen(0, -140)];
// A trail is seen wherever the box round it is, so one that crosses the view is with both its ends outside.
const path = flatPathUnseenTest(); out.paths = [[[-300, 0], [300, 0]], [[0, -200], [0, 200]], [[-300, -200], [300, 200]], [[230, 0], [260, 0]], [[-230, 5], [-900, 0]], [[0, 130], [9, 300]]].map(path);
out.past = [[[234, 0], [500, 0]], [[-234, 0], [-500, 9]], [[0, 134], [0, 300]], [[0, -134], [90, -300]]].map(path); out.one = [path([[0, 0]]), path([[900, 0]])];
cam.scale = .5; tilt = .8; const farther = flatPathUnseenTest(); out.farther = [farther([[430, 0], [900, 0]]), farther([[434, 0], [900, 0]]), farther([[0, 280], [0, 900]]), farther([[0, 284], [0, 900]])];
""")
        # The view is 200 to either side and 100 up and down; a token reaches 33 and a plate 58 by 28.
        self.assertEqual((out["unit"], out["city"]), ([-233, 233, -133, 133], [-258, 258, -128, 128]))
        self.assertEqual((out["far"], out["farCity"]), ([-433, 433, -283, 283], [-466, 466, -286, 286]))
        self.assertEqual(out["close"], [-83, 83, -58, 58])
        self.assertEqual(out["panel"], [True, False, True])
        self.assertEqual((out["paths"], out["past"], out["one"]), ([False] * 6, [True] * 4, [False, True]))
        self.assertEqual(out["farther"], [False, True, False, True])

    def test_a_natural_wonder_is_always_drawn(self):
        out = self.page("draw(); told(); out.drawn = draw([at(0, 50), at(0, 50, 'wonder'), at(0, -20)]);")
        self.assertEqual(out["drawn"], [[0, 50], [0, -20]])

    def test_the_painters_ask(self):
        source = text("app.js")
        ground = source[source.index("\nfunction drawFlatGround("):]
        ground = ground[:ground.index("\n}\n")]
        self.assertLess(ground.index("uncoveredFlatTiles(inView)"), ground.index("onscreen.sort("))
        over = source[source.index("\nfunction drawFlatOverGround("):]
        over = over[:over.index("\n}\n")]
        self.assertIn("if (cityHidden?.(x, y)) continue;", over)
        # One that walks or strikes is drawn unless all its way is out of view: its trail comes out from under a panel.
        self.assertIn("if (unitHidden?.(tileX, tileY) && !anim.moves.has(u.id) && anim.strike?.id !== u.id) continue;", over)
        self.assertIn("if (pathUnseen?.(trailPoints) && anim.strike?.id !== u.id) continue;", over)
        # Where a unit has got to is written down whether or not it is drawn: a planet and a turned map go by it.
        self.assertLess(over.index("mv.e = moveSample.e;"), over.index("pathUnseen?.("))
        tails = source[source.index("\nfunction drawUnitMovementTails("):]
        self.assertIn("if (unseen?.(points)) continue;", tails[:tails.index("\n}\n")])
        # The mark that is left out must not have been what set the next one's corners.
        for skip in ("if (cityHidden?.(x, y)) continue;", "anim.strike?.id !== u.id) continue;"):
            self.assertRegex(over[over.index(skip) + len(skip):], r"^\s*cx\.lineJoin = \"miter\";")
        self.assertIn('cx.textAlign = "center"; cx.lineJoin = "round";\n  for (let i = anim.floats.length', over)


if __name__ == "__main__":
    unittest.main()
