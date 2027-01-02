#!/usr/bin/env python3
"""What stands still on a lean page's flat map is kept between two turns.

The pictures between two turns show the turn's own picture as it was before anything
that moves was drawn (`flatStand`, web/assets/app_setup.js), and the units that walk
are drawn on top. Held here: such a picture has every unit once, it lies where the
ground lies, and it is never shown for another turn, view or place.
"""
from __future__ import annotations

import pathlib
import shutil
import subprocess
import unittest

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "web" / "assets"
TEXT = {name: (ASSETS / name).read_text(encoding="utf-8").replace("\r\n", "\n") for name in ("app.js", "app_setup.js")}


def function(file: str, name: str) -> str:
    source = TEXT[file]
    at = source.index(f"\nfunction {name}(") + 1
    return source[at:source.index("\n}\n", at) + 3]


def between(file: str, start: str, end: str) -> str:
    source = TEXT[file]
    at = source.index(start)
    return source[at:source.index(end, at)]


STAND = between("app_setup.js", "const FLAT_STAND_FAR =", "// A view wider than the world shows it once")

# A page of 200 by 100 pixels over a world 1,000 wide. Everything drawn is written down.
PAGE = """
const assert = require("node:assert/strict");
const drawn = [], note = what => drawn.push(what);
const canvasOf = (width, height, name) => {
  const g = {fillStyle: "", globalAlpha: 1, clips: [], canvas: null, save() {}, restore() {}, setTransform() {}, fillRect() {}, beginPath() { g.clips = []; },
    rect(...box) { g.clips.push(box); }, clip() { note(["clip", ...g.clips.flat()].join()); }, stroke() {}, fill() {}, arc() {}, moveTo() {}, lineTo() {}, setLineDash() {}};
  g.drawImage = (from, ...at) => note(`${name} < ${from.name} ${at}`);
  return g.canvas = {width, height, name, getContext() { return g; }};
};
let made = 0, lean = true, sel = null, selCity = null, rdrag = false, sitePick = null, view = "plain", mapLens = "", DPR = 1, MAPW = 200, MAPH = 100;
const document = {createElement: () => canvasOf(1, 1, "kept" + ++made)};
let cx = canvasOf(200, 100, "page").getContext(), cityPlateBoxes = [];
const S = 10, YS = .5, cam = {x: 40, y: 20, scale: 1}, WW = () => 1000, wrapX = x => x + Math.round((cam.x - x) / 1000) * 1000;
const anim = {moves: new Map(), slotMoves: new Map(), strike: null, deaths: [], sparks: [], floats: [], claims: []};
const leanEffects = () => lean, flatChartView = () => view, unitHasHealth = unit => Number.isFinite(unit.hp), flatWorldTransform = () => {};
let state = {turn: 1}, ground = {tiles: [], visible: new Map(), visSet: new Map(), workedSet: new Set()};
const flatGround = {moving: null, now: null, shown: false};
const flatChart = {canvas: canvasOf(1000, 300, "ground"), x: 500, y: 75, scale: 1, view: "plain", over: ground, stats: {shown: 0}};
const mapWrapsX = () => false;
""" + function("app_setup.js", "flatChartCorner") + function("app_setup.js", "showFlatChart") + STAND + """
const loop = (work, moving = true) => { flatGround.moving = moving; try { return work(); } finally { flatGround.moving = null; } };
const keep = (at = 0, restless = new Set()) => keepFlatStand(ground, restless, at);
const serves = (at = 10, moving = true) => loop(() => flatStandServes(at), moving);
const show = () => loop(() => { drawn.length = 0; const got = showFlatStand(); assert.equal(got, ground); return drawn.slice(); });
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the viewer")
class WhatStandsStill(unittest.TestCase):
    def page(self, script: str) -> None:
        run = subprocess.run(["node", "-"], input=PAGE + script, text=True, capture_output=True, encoding="utf-8", timeout=30)
        self.assertEqual(run.returncode, 0, run.stderr[-2500:])

    def test_it_is_shown_for_its_own_turn_and_view_only(self):
        self.page("""
assert.equal(serves(), false, "there is none yet"); keep();
assert.equal(serves(), true); assert.equal(serves(10, false), true, "units walk under a camera that rests");
assert.equal(flatStandServes(10), false, "whatever asks for a drawing outside the loop has one from the state");
const but = (why, change, back) => { change(); assert.equal(serves(), false, why); back(); assert.equal(serves(), true, why); };
const first = state; but("another turn", () => { state = {turn: 2}; }, () => { state = first; });
but("all effects", () => { lean = false; }, () => { lean = true; });
but("a lens or fog", () => { view = ""; }, () => { view = "plain"; });
but("a zoom", () => { cam.scale = 1.01; }, () => { cam.scale = 1; });
but("another window", () => { cx.canvas.width = 300; }, () => { cx.canvas.width = 200; });
but("a unit picked", () => { sel = {id: 1}; }, () => { sel = null; });
but("a city picked", () => { selCity = {id: 1}; }, () => { selCity = null; });
but("an order dragged", () => { rdrag = true; }, () => { rdrag = false; });
but("sites to pick", () => { sitePick = {}; }, () => { sitePick = null; });
but("ground of another picture", () => { flatChart.over = {}; }, () => { flatChart.over = ground; });
but("somebody strikes who stood", () => { anim.strike = {id: 7}; }, () => { anim.strike = null; });
flatStand.restless.add(7); anim.strike = {id: 7}; assert.equal(serves(), true, "that one is drawn on top"); anim.strike = null;
dropFlatStand(); assert.equal(serves(), false); assert.equal(flatStand.canvas, null);
""")

    def test_it_lies_where_the_ground_lies(self):
        self.page("""
cityPlateBoxes = [{city: 3, x: 50, y: 40, width: 30, height: 9}];
for (const start of [40, 40.3, 40.5, 40.75]) for (const by of [0, .2, .5, .7, 1.5, 3.3, 11.4, -.4, -6.6]) for (const down of [0, 1, -3]) {
  cam.x = start; cam.y = 20; keep(); const was = flatChartCorner();
  cam.x += by; cam.y += down; const is = flatChartCorner(), right = is.left - was.left, below = is.top - was.top;
  assert.equal(serves(), true); const did = show(), last = did.at(-1);
  assert.equal(last, `page < ${flatStand.canvas.name} ${right},${below}`, "moved by what the ground has moved");
  // What came into view has its ground.
  const strips = []; if (right) strips.push(right > 0 ? 0 : 200 + right, 0, Math.abs(right), 100); if (below) strips.push(0, below > 0 ? 0 : 100 + below, 200, Math.abs(below));
  assert.deepEqual(did.slice(0, -1), strips.length ? [["clip", ...strips].join(), `page < ground ${is.left},${is.top}`] : []);
  assert.deepEqual(cityPlateBoxes, [{city: 3, x: 50 + right, y: 40 + below, width: 30, height: 9}], "a nameplate is found where it is shown");
  assert.equal(flatGround.shown, true); assert.equal(flatGround.now.x, cam.x);
  cityPlateBoxes = [{city: 3, x: 50, y: 40, width: 30, height: 9}];
}
// On a sharper screen the boxes are in points, and the picture in pixels.
DPR = 2; cx.canvas.width = 400; cx.canvas.height = 200; cam.x = 40; cam.y = 20; keep(); cam.x -= 3; assert.equal(serves(), true); show(); assert.equal(cityPlateBoxes[0].x, 53);
assert.ok(drawn.at(-1).endsWith(" 6,0"));
""")

    def test_further_than_a_strip_is_drawn_whole(self):
        self.page("""
keep(); cam.x = 40 + FLAT_STAND_FAR; assert.equal(serves(), true); cam.x += 1; assert.equal(serves(), false);
cam.x = 40; cam.y = 20 - 2 * FLAT_STAND_FAR; assert.equal(serves(), true); cam.y -= 2; assert.equal(serves(), false);
// Where a round world comes round, its picture jumps.
cam.x = 999; cam.y = 20; keep(); cam.x = 1001; assert.equal(serves(), false);
""")

    def test_what_pulses_under_it_goes_on(self):
        self.page("""
keep(1000); assert.equal(serves(1000 + FLAT_STAND_MS + 500), true, "two pictures at least, however slow the page"); show(); assert.equal(serves(1000 + FLAT_STAND_MS + 500), true); show();
assert.equal(serves(1000 + FLAT_STAND_MS), true); assert.equal(serves(1001 + FLAT_STAND_MS), false);
// The one drawn whole instead is kept in turn, as this one lasted.
loop(() => keep(1200)); assert.equal(flatStand.at, 1200); assert.equal(serves(1300), true);
""")

    def test_none_is_made_where_none_is_shown(self):
        self.page("""
const makes = () => { drawn.length = 0; keep(); return drawn.length; };
assert.equal(makes(), 1); assert.equal(makes(), 0, "nobody was shown that one");
let left = 0; while (!makes()) left++; assert.equal(left, FLAT_STAND_PAUSE - 1); show(); assert.equal(makes(), 1); show(); assert.equal(makes(), 1, "one a turn while they serve");
// A hand moves the map: every picture of the loop is drawn whole, and none is kept.
drawn.length = 0; for (let i = 0; i < 5; i++) loop(() => keep()); assert.equal(drawn.length, 0);
show(); loop(() => keep()); assert.equal(drawn.filter(what => what.startsWith("kept")).length, 0, "once is not lasting");
show(); drawn.length = 0; loop(() => keep()); assert.equal(drawn.length, 1);
""")

    def test_who_does_not_stand_still(self):
        self.page("""
anim.moves.set(1, {}); anim.slotMoves.set(2, {}); anim.strike = {id: 3};
const units = [{id: 1, hp: 100}, {id: 2, hp: 100}, {id: 3, hp: 100}, {id: 4, hp: 25}, {id: 5, hp: 26}, {id: 6}, {id: 7, hp: 100}];
assert.deepEqual([...restlessUnits(units)], [1, 2, 3, 4], "the bar of a unit near death flashes");
""")

    def test_every_unit_is_in_a_picture_once(self):
        """The whole drawing, with a camera before the first that moves; then only those, in the same order."""
        over = function("app.js", "drawFlatOverGround")
        self.page(r"""
const units = [[1, 30], [2, 10], [3, 20], [4, 40], [5, 5], [6, 25]].map(([id, y]) => ({id, pos: [0, y], type: "warrior", owner: 0, hp: 100, level: 1}));
const mapUnits = () => units, hexXY = (q, r) => [q, r], worldXY = pos => pos, key = pos => pos.join(), CIVILIAN_UNITS = new Set(), TMAP = new Map(), SETTLER_LENS_UNIT_ALPHA = 1;
state = {turn: 1, cities: [], legal_actions: [], barbarian_alerts: [], map: {}, spies: []}; let tacks = [], fog = 0, tails = 0;
const nothing = () => {}, retireUnitMoves = nothing, strategicUnitStackSlots = nothing, drawSitePicksFlat = nothing, drawRoutePreviewFlat = nothing;
const drawFlatMapSearchHighlights = nothing, drawFlatArenaFlags = nothing, drawFlatUnitIntel = nothing, drawFlatReachPerimeter = nothing, drawFlatReachArrows = nothing;
const drawFlatTileYieldOverlay = () => note("yields"), drawFlatSatellites = nothing, drawFlatLaunches = nothing, drawMissileStrikes = nothing, drawNuclearBlasts = nothing, drawNuclearFlash = nothing;
const showFlatVeil = () => { fog++; }, drawUnitMovementTails = () => { tails++; }, flatStrategicUnitInradius = () => 100, strategicUnitStackPlacement = () => ({x: 0, y: 0, r: 5, stacked: false});
const strategicResourceUnitPlacement = (tile, stack) => stack, arrangementSeat = () => -1, civ6UnitFlagStyle = nothing, unitTokenInk = nothing, pcol = nothing, pcol2 = nothing;
const drawStrategicUnitCounter = (x, y) => note(units.find(unit => unit.pos[1] === y).id), strategicUnitGlyphSeat = () => ({}), drawUnitPictogram = nothing, drawStrategicUnitHealth = nothing, hexPath = nothing;
const sampleUnitMove = move => move.at, mapPointToView = point => [point.x, point.y], strokeUnitTrail = () => note("trail"), animateNothing = nothing;
""" + over + r"""
const picture = (stood = false) => { drawn.length = 0; drawFlatOverGround(ground, 0, stood && flatStand.restless); return drawn.map(String); };
const walk = id => anim.moves.set(id, {mapPoints: [], at: {x: 0, y: units.find(unit => unit.id === id).pos[1], lift: 0, hop: 0, leg: 0, e: .5}});
walk(3); walk(5);
assert.deepEqual(picture(), ["2", "6", "1", "4", "kept1 < page 0,0", "trail", "5", "trail", "3", "yields"]); assert.deepEqual([fog, tails], [1, 1]);
anim.moves.delete(3);                         // it has arrived, and is not in the kept picture
flatGround.moving = true; assert.equal(flatStandServes(1), true); assert.equal(showFlatStand(), ground);
assert.deepEqual(picture(true), ["trail", "5", "3", "yields"]); assert.deepEqual([fog, tails], [1, 1], "nothing that stands is drawn again");
flatGround.moving = null; anim.moves.clear();
assert.deepEqual(picture(), ["5", "2", "3", "6", "1", "4", "kept1 < page 0,0", "yields"], "where all stand still, all are kept");
lean = false; walk(3); assert.deepEqual(picture(), ["5", "2", "trail", "3", "6", "1", "4", "yields"], "with all effects the order is the map's");
// The picture of a whole glide is of those that rest, and of nothing that moves over them (`flatGlide`).
const before = [fog, tails]; drawn.length = 0; drawFlatOverGround(ground, 0, null, new Set([3])); assert.deepEqual(drawn.map(String), ["5", "2", "6", "1", "4"]);
assert.deepEqual([fog, tails], before.map(n => n + 1), "with the fog and the roads they came by");
drawn.length = 0; drawFlatOverGround(ground, 0, new Set([3])); assert.deepEqual(drawn.map(String), ["trail", "3", "yields"]);
""")

    def test_the_page_asks_before_it_paints(self):
        scene = function("app.js", "drawScene")
        self.assertIn("const now0 = performance.now(), stood = flatStandServes(now0);\n"
                      "  drawFlatOverGround(stood ? showFlatStand() : flatGroundFor(now0), now0, stood && flatStand.restless);\n", scene)
        over = function("app.js", "drawFlatOverGround")
        standing = over[over.index("  standing: {\n  if (stood) break standing;\n"):over.index("  }\n  // --- units\n")]
        for mark in ("anim.claims", "showFlatVeil(ground);", "for (const c of [...state.cities]", "state.spies"):
            self.assertIn(mark, standing)
        self.assertIn("dropFlatStand();", function("app_setup.js", "dropFlatChart"))


if __name__ == "__main__":
    unittest.main()
