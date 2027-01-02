#!/usr/bin/env python3
"""The camera's way to another place is painted once and moved.

After every order the camera goes to the next unit for a second and a half, and each
of its pictures was a whole drawing of the map. Now the way is one picture, as much
larger than the view as the way is long (`flatGlide`, web/assets/app_setup.js), and
those that walk are drawn on top. Held here: where it lies, when it may not be shown,
and that it is let go of; that the letters on it are the page's own; and that a flat
map that is played is drawn at every refresh of the screen, where it is cheap enough.
"""
from __future__ import annotations

import shutil
import subprocess
import unittest

from flat_stand_test import between, function

GLIDE = between("app_setup.js", "const FLAT_GLIDE_MOST =", "// A globe needs no sheets")

# A page of 200 by 100 pixels over a world 5,000 wide. Everything painted is written down.
PAGE = """
const assert = require("node:assert/strict");
const painted = [], shown = [];
const canvasOf = name => {
  const canvas = {name, width: 0, height: 0, hidden: false, beside: null, after(other) { other.beside = name; }, remove() { this.beside = null; }};
  const ink = {canvas, setTransform() {}, drawImage(from, ...at) { shown.push([name, from.name, ...at].join()); }};
  canvas.getContext = (kind, asked) => { assert.equal(asked, undefined, "of the page's own kind"); return ink; }; return canvas;
};
let made = 0; const document = {createElement: () => canvasOf("way" + ++made)};
const cv = canvasOf("page"); cv.width = 200; cv.height = 100; let cx = cv.getContext("2d");
let MAPW = 200, MAPH = 100, DPR = 1, mapLens = "", chart = "", sel = null, selCity = null, sitePick = null, rdrag = null, route = null, tacks = [];
let cameraFlight = null, cameraFollowManual = null, gpuNeedsSettledPaint = false, cityPlateBoxes = [], tilt = 1, clock = 0, fallout = 0;
const performance = {now: () => clock}, S = 36, YS = .5, cam = {x: 0, y: 0, scale: 1, rot: 0, tilt: 0}; let COSR = 1, SINR = 0;
const WW = () => 5000, WH = () => 1e9, mapWrapsX = () => true, mapWrapsY = () => false, wrapX = x => x + Math.round((cam.x - x) / 5000) * 5000, wrapY = y => y;
let state = {turn: 1, map: {tiles: [{fallout_until: 9}]}, cities: []}; const falloutHeld = new Set(), falloutStrength = () => fallout;
const anim = {moves: new Map(), slotMoves: new Map(), strike: null, claims: []}, cameraTiltProjection = () => tilt, routePreviewNow = () => route;
const flatGround = {moving: null, now: null, shown: false}, flatChartView = () => chart, flatWorldTransform = () => {};
const mapUnits = () => [1, 2, 3], restlessUnits = units => new Set(units.filter(id => anim.moves.has(id)));
const drawFlatGround = () => { painted.push([cx.canvas.name, MAPW, MAPH, cam.x, cam.y]); return {of: painted.length}; };
const drawFlatOverGround = (ground, now0, stood = null, without = null) => {
  if (without) { assert.equal(stood, null); cityPlateBoxes = [{city: 3, x: 70, y: 30}]; painted.at(-1).push("without " + [...without]); }
  else { assert.equal(cx, page); shown.push("over " + [...stood]); }
};
""" + "".join(function("app_setup.js", name) for name in ("canvasBesideTheMap", "flatSheetView", "flatSeamInView")) + GLIDE + """
const page = cx;
// One picture of the animation loop; `draw` is what anybody else asks for.
const loop = () => { flatGround.moving = true; shown.length = 0; try { return drawFlatGlide(clock); } finally { flatGround.moving = null; } };
const draw = () => { shown.length = 0; return drawFlatGlide(clock); };
const go = (x, y = 0) => { cameraFlight = {x, y, scale: cam.scale}; }, rest = () => { cameraFlight = null; draw(); };
const lasting = () => { assert.equal(loop(), true); assert.equal(loop(), true); };
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the viewer")
class OnePictureForAGlide(unittest.TestCase):
    def page(self, script: str, head: str = PAGE) -> None:
        run = subprocess.run(["node", "-"], input=head + script, text=True, capture_output=True, encoding="utf-8", timeout=30)
        self.assertEqual(run.returncode, 0, run.stderr[-2500:])

    def test_the_way_is_painted_once_and_moved(self):
        self.page("""
go(100, 60); anim.moves.set(2, {});
assert.equal(draw(), true, "the answer to an order paints the way the camera is about to go");
// Half the way and two pixels on each side, from half way: 100 across, and 60 at half height down.
assert.deepEqual(painted, [["way1", 304, 134, 50, 30, "without 2"]]);
assert.deepEqual(shown, ["page,way1,-2,-2", "over 2"]); assert.deepEqual([cam.x, cam.y, MAPW, MAPH, cx === page], [0, 0, 200, 100, true]);
for (const [x, y, left, top] of [[10, 6, -12, -5], [50.3, 30, -52, -17], [99.6, 59.9, -102, -32], [100, 60, -102, -32]]) {
  cam.x = x; cam.y = y; assert.equal(loop(), true); assert.deepEqual(shown, [`page,way1,${left},${top}`, "over 2"]);
  assert.deepEqual(cityPlateBoxes, [{city: 3, x: 70 + left, y: 30 + top}], "a nameplate is found where it is shown");
  assert.equal(flatGround.shown, true); assert.equal(flatGround.now.x, x); assert.equal(gpuNeedsSettledPaint, true);
}
// It is there, and the walk is not over.
cameraFlight = null; anim.moves.clear(); assert.equal(loop(), true); assert.deepEqual(shown.at(-1), "over 2"); assert.equal(painted.length, 1);
const canvas = flatGlide.canvas; assert.deepEqual([canvas.hidden, canvas.beside], [true, "page"], "its letters are the page's");
assert.equal(draw(), false, "at rest the map is painted sharp"); assert.deepEqual([flatGlide.canvas, canvas.width, canvas.beside], [null, 0, null]);
""")

    def test_on_a_sharper_screen_and_a_turned_map(self):
        self.page("""
DPR = 2; cv.width = 401; cv.height = 200; MAPW = 200.4; go(100); loop();
assert.deepEqual(painted[0].slice(0, 3), ["way1", 302.4, 102]); assert.deepEqual([flatGlide.canvas.width, flatGlide.canvas.height], [605, 204]);
assert.deepEqual(shown[0], "page,way1,-2,-2"); cam.x = 100; loop(); assert.deepEqual(shown[0], "page,way1,-202,-2"); rest();
// A quarter round: what was across is down.
DPR = 1; cv.width = 200; MAPW = 200; COSR = 0; SINR = 1; cam.x = 0; go(100); loop(); assert.deepEqual(painted[1].slice(0, 3), ["way2", 204, 154]);
""")

    def test_it_is_shown_for_its_own_state_and_view_only(self):
        self.page("""
go(100); lasting(); assert.equal(painted.length, 1);
const but = (why, change, back) => { const had = painted.length; change(); lasting(); assert.equal(painted.length, had + 1, why); back(); lasting(); };
const first = state; but("another state", () => { state = {...state}; }, () => { state = first; });
but("a unit picked", () => { sel = {id: 1}; }, () => { sel = null; });
but("a city picked", () => { selCity = {id: 1}; }, () => { selCity = null; });
but("sites to pick", () => { sitePick = {}; }, () => { sitePick = null; });
but("a route aimed at", () => { route = {}; }, () => { route = null; });
but("a lens", () => { mapLens = "religion"; }, () => { mapLens = ""; });
but("another window", () => { cv.width = MAPW = 220; }, () => { cv.width = MAPW = 200; });
but("one that stood has been told to go", () => { anim.moves.set(1, {}); }, () => { anim.moves.clear(); sel = {}; });
const had = painted.length; anim.slotMoves.set(3, {}); loop(); assert.equal(painted.length, had + 1, "one in a stack steps aside"); anim.slotMoves.clear();
rdrag = {}; assert.equal(loop(), false, "an order being dragged is drawn as it goes"); rdrag = null;
""")

    def test_which_ways_are_painted_as_they_were(self):
        self.page("""
const not = (why, change, back) => { change(); assert.equal(loop(), false, why); assert.equal(draw(), false, why); back(); flatGlide.pause = 0; };
go(100);
not("nobody sent it", () => { cameraFlight = null; }, () => go(100));
not("a zoom", () => { cameraFlight.scale = 1.1; }, () => go(100));
not("a turn of the map", () => { cameraFlight.rot = 1; }, () => go(100));
not("a tilt of it", () => { cameraFlight.tilt = 1; }, () => go(100));
not("a walk that is followed", () => { cameraFollowManual = {}; }, () => { cameraFollowManual = null; });
not("a world known whole", () => { chart = "plain"; }, () => { chart = ""; });
not("fallout, which breathes", () => { fallout = 1; }, () => { fallout = 0; });
not("longer than it is worth", () => go(420), () => go(100));
assert.equal(painted.length, 0);
// Until enough of the way is behind.
go(420); cam.x = 60; assert.equal(loop(), true); assert.deepEqual([painted[0][3], painted[0][1]], [240, 564]); rest(); cam.x = 0;
// The seam of a round world would be on it.
MAPW = cv.width = 4600; go(300); not("the seam", () => {}, () => {}); assert.equal(painted.length, 1); assert.deepEqual([MAPW, cam.x, cx === page], [4600, 0, true]);
""")

    def test_what_breathes_goes_on_in_steps(self):
        self.page("""
go(100); loop(); clock = 5000; loop(); assert.equal(painted.length, 1, "where nothing breathes one serves the whole way");
for (const [name, set] of Object.entries({
  "a camp on the alert": () => { state.barbarian_alerts = [{}]; }, "land that changes hands": () => { state.barbarian_alerts = []; anim.claims.push({}); },
  "a flag to be taken": () => { anim.claims.length = 0; state.arena_flags = [{}]; }, "a city about to leave": () => { state.arena_flags = []; state.cities = [{loyalty: 20}]; },
  "a city in revolt": () => { state.cities = [{loyalty: null, amenity_surplus: -6}]; }})) {
  set(); const had = painted.length; flatGlide.at = clock; clock += FLAT_GLIDE_BEAT_MS; lasting(); assert.equal(painted.length, had); clock++; lasting(); assert.equal(painted.length, had + 1, name);
}
state.cities = [{loyalty: null, amenity_surplus: null}, {loyalty: 100, amenity_surplus: 2}, {}]; clock += 5000; const had = painted.length; loop(); assert.equal(painted.length, had);
""")

    def test_none_is_made_where_none_lasts(self):
        self.page("""
go(100); const makes = () => { const had = painted.length; state = {...state}; loop(); return painted.length - had; };
assert.deepEqual(Array.from({length: 9}, makes), [1, 0, 0, 0, 1, 0, 0, 0, 1], "every picture another state");
""")

    def test_the_page_asks_before_it_paints(self):
        scene = function("app.js", "drawScene")
        self.assertLess(scene.index("if (mobiusDrawMain()) return;"), scene.index("if (drawFlatGlide()) return;"))
        self.assertLess(scene.index("if (drawFlatGlide()) return;"), scene.index("flatStandServes(now0)"))
        self.assertIn("dropFlatGlide();", function("app_setup.js", "dropFlatSheets"))
        self.assertIn("flatGround[name] ||= canvasBesideTheMap();", function("app_setup.js", "paintFlatSheet"))
        self.assertIn(".remove();", function("app_setup.js", "dropFlatPictures"))
        render = function("app.js", "render")
        self.assertLess(render.index("if (handedOn) centerOn(sel.pos);"), render.index("\n  draw(); drawMini();"), "the way is known before the map is painted")

    def test_a_played_map_is_drawn_at_every_refresh(self):
        """Refreshes come a hair early or late, and the early ones were let pass: 34 pictures a second of 60."""
        self.page("""
assert.equal(every(0), 60); assert.equal(every(5), 60);
assert.equal(every(20), 20, "a dear picture has half of the time and no more");
state.trail = {}; assert.ok(every(0) < 50, "where turns are watched they want the thread");
""", """
const assert = require("node:assert/strict");
let drawCost = 0, state = {}, handDragAt = -Infinity; const animationRefreshInterval = () => 1000 / 60;
""" + between("app.js", "const MAX_ANIMATION_PAINT_SHARE =", "function animTick(now)") + """
const every = cost => { drawCost = cost; let last = -1e9, n = 0; for (let i = 0; i < 60; i++) { const now = 1000 + i * 1000 / 60 + (i % 2 ? .2 : -.2); if (now - last > animationPaintInterval(now, false)) { last = now; n++; } } return n; };
""")


if __name__ == "__main__":
    unittest.main()
