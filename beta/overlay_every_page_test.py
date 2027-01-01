#!/usr/bin/env python3
"""Every page's globe is drawn by the graphics processor, not a lean one's alone.

The overlay (app_setup.js, "WebGL 2 batched globe overlays") had been kept to lean
pages. On any other, the trails, the natural wonders, the health bars, the flags and
the badges took the graphics process of a 4 GB laptop some 23 ms a frame that it does
in 5 ("Every page's globe is drawn by the graphics processor" in
docs/VIEWER_SMOOTHNESS.md). These hold what a page that is not lean may expect of it:
the painters' own look, and their order.

What the overlay queues, uploads and draws is in beta/globe_patches_test.py.
"""
from __future__ import annotations

import json
import pathlib
import re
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


def function(name: str, called: str) -> str:
    return cut(name, f"\nfunction {called}(", "\n}\n") + "\n}\n"


def node(script: str):
    run = subprocess.run([NODE, "-"], input=script, capture_output=True, text=True, encoding="utf-8")
    if run.returncode:
        raise AssertionError(run.stderr)
    return json.loads(run.stdout)


INK = "\n".join(function("app_setup.js", name) for name in ("planetGpuOverlayActive", "planetGpuOverlayPause", "planetGpuOverlayInked", "planetGpuOverlayInkedTile", "planetGpuOverlayOnInk"))
STATE = "const planetGpuOverlayState = {active: ON, paused: false, ink: []};\n" + INK


@unittest.skipUnless(NODE, "needs node to run the page's code")
class WhatIsDrawnThere(unittest.TestCase):
    def test_trails_go_to_it_and_without_it_are_the_pages_own(self):
        steps = """
let UNIT_TAIL_TURNS = 2; const key = p => p.join(), pcol = o => "#c" + o, pcol2 = o => "#t" + o, cx = {}, leanEffects = () => false;
const cells = [0, 1, 2].map(x => ({center: [x / 10, 0, 1]})), PLANET = {cells: new Map(cells.map((cell, x) => [x + ",0", cell]))}, TMAP = new Map(cells.map((_, x) => [x + ",0", {}]));
const planetProject = null, planetChartAntipodeFloor = null, state = {turn: 5, unit_move_trails: [{turn: 5, owner: 1, path: [[0, 0], [1, 0], [2, 0]]}]};
const told = [], strokePlanetTailRoute = (points, color, trim, alpha) => told.push(["page", points.length, color, trim, alpha]);
const planetGpuOverlayQueueTail = (segs, trim, color, alpha, joined) => told.push(["overlay", segs.length / 4, color, trim, alpha, joined]);
let drawPlanetUnitMovementTails = () => { throw new Error("fell back"); };
""" + cut("app_setup.js", "// ---- Active movement tails resolve", "// ---- Lean small health bars") + """
drawPlanetUnitMovementTails({centerOf: c => ({x: c.center[0] * 100, y: 0, z: 1})}, null, 1); console.log(JSON.stringify(told));"""
        self.assertEqual(node(STATE.replace("ON", "true") + steps), [["overlay", 2, "#c1", "#t1", .75, [False, True]]])
        # Not begun, or stood aside: the gradient, not a lean page's flat tone.
        self.assertEqual(node(STATE.replace("ON", "false") + steps), [["page", 3, "#c1", "#t1", .75]])
        self.assertEqual(node(STATE.replace("ON", "true") + "planetGpuOverlayPause(true);" + steps), [["page", 3, "#c1", "#t1", .75]])

    def test_small_health_bars_go_to_it_and_those_with_figures_do_not(self):
        steps = """
const told = [], cx = {fillRect() { told.push("flat"); }}, leanEffects = () => LEAN, healthFigureLegible = (_, size) => size > 2.7, strategicUnitCounterHalfWidth = r => r;
let drawStrategicUnitHealth = (x, y, r) => told.push("page " + r);
const planetGpuOverlayQueueHealth = (x, by, bw, bh, frame, frac, color, pulse) => told.push(["overlay", x, +by.toFixed(3), +bw.toFixed(3), +bh.toFixed(3), +frame.toFixed(3), frac, color, pulse > 0]);
""" + cut("app_setup.js", "{\n  const paintHealth = drawStrategicUnitHealth;", "  let wonderEdgeCache = null;") + """}
for (const [r, hp] of [[8, 60], [8, 20], [8, 100], [9.5, 60], [12, 60]]) drawStrategicUnitHealth(10, 10, r, hp, 0);
planetGpuOverlayPause(true); drawStrategicUnitHealth(10, 10, 8, 60, 0); console.log(JSON.stringify(told));"""
        bars = [["overlay", 10, 10.32, 10.24, 3.2, .4, .6, "#4fd45c", False], ["overlay", 10, 10.32, 10.24, 3.2, .4, .2, "#f04f3f", True]]
        on = STATE.replace("ON", "true")
        self.assertEqual(node(on + steps.replace("LEAN", "false")), [*bars, "page 9.5", "page 12", "page 8"])
        # The unit that is painted on the page: a lean page's is two flat rectangles there.
        self.assertEqual(node(on + steps.replace("LEAN", "true")), [*bars, "page 9.5", "page 12", "flat", "flat"])
        self.assertEqual(node(STATE.replace("ON", "false") + steps.replace("LEAN", "false")), ["page 8", "page 8", "page 8", "page 9.5", "page 12", "page 8"])

    def test_a_sheet_is_held_from_its_first_stamp_to_the_end_of_the_frame(self):
        steps = function("app_setup.js", "planetGpuOverlayHolds") + """
const flags = {}, badges = {}, planetGpuOverlayState = {active: true, unitSheet: null, citySheet: null, unit: {count: 0}, city: {count: 0}}, s = planetGpuOverlayState, out = [];
const ask = () => out.push([planetGpuOverlayHolds(flags), planetGpuOverlayHolds(badges)]);
ask(); s.unitSheet = flags; s.unit.count = 1; ask(); s.citySheet = badges; ask(); s.city.count = 2; ask(); s.unit.count = 0; ask(); s.active = false; ask();
console.log(JSON.stringify(out));"""
        self.assertEqual(node(steps), [[False, False], [True, False], [True, False], [True, True], [False, True], [False, False]])

    def test_a_line_has_the_ink_of_its_width_however_thin_it_is(self):
        # The shader's own two sums, which read as JavaScript.
        shader = cut("app_palette.js", "const PLANET_GPU_OVERLAY_TAIL_FS", "}`;")
        covered = re.search(r"float covered\(float away\) \{(.*?)\n\}", shader, re.S).group(1).replace("float ", "let ")
        joint = re.search(r"cov \*= (.*);", shader).group(1)
        said = node("const {min, max} = Math, clamp = (v, a, b) => min(b, max(a, v)); let vHalfW, uDpr;"
                    "const covered = away => {" + covered + "};"
                    "const across = (width, dpr, off) => { vHalfW = width / 2; uDpr = dpr; let ink = 0; for (let i = -40; i <= 40; i++) ink += covered(Math.abs(i + off) / dpr); return ink; };"
                    "const wide = []; for (const width of [.4, .6, 1.1, 2.2, 6.2]) for (const dpr of [1, 1.25, 2]) for (const off of [0, .2, .5, .8]) wide.push(across(width, dpr, off) / (width * dpr));"
                    # One step's round end over part of a pixel, and what the next adds to it: as if inked at one stroke.
                    "const met = []; for (const a of [.3, .54, .98, 1]) for (const inked of [0, .25, .5, 1]) for (const own of [.4, 1]) {"
                    " const vColor = {a}, fade = 1, cov = own * (" + joint + "); met.push([a * inked + a * cov * (1 - a * inked), a * (inked + own * (1 - inked))]); }"
                    "console.log(JSON.stringify({wide, met}));")
        for part in said["wide"]:
            self.assertAlmostEqual(part, 1, places=6)
        for got, want in said["met"]:
            self.assertAlmostEqual(got, want, places=2)


@unittest.skipUnless(NODE, "needs node to run the page's code")
class WhatStandsOnAName(unittest.TestCase):
    """The page's canvas lies over the overlay's: a unit left to the overlay would be under every name and plate."""

    def loop(self, setting: str, on: str = "true") -> list:
        body = cut("app.js", "    // What the page's canvas holds lies over all the overlay draws", "    const style = drawPlanetUnitFlag(unit, ux, uy, r, outline);")
        return node(STATE.replace("ON", on) + """
const DPR = 2, gpuOverlay = ON, cx = {save() {}, clip() {}}, planetPath = () => {}, isNaturalWonder = f => f === "peak", healthFigureLegible = (_, size, scale) => size * scale >= 6;
let cuts = 0; const planetGpuOverlayCutTo = points => { cuts++; return true; };
const unit = ({x = 0, y = 0, r = 9, inradius = 14, stacked = false, feature = null, clipped = false, walking = null, unitAlpha = 1}) => {
  cuts = 0; const cell = {center: {x, y}, tile: {feature}}, stack = {stacked}, outline = 1.2, ux = walking?.x ?? x, uy = walking?.y ?? y, commandTokenClip = clipped, clipCell = clipped ? {points: [1, 2, 3]} : null;
""".replace("ON", on) + body + """
  const paged = !planetGpuOverlayActive(); if (pauseOverlay) planetGpuOverlayPause(false); return [paged, doClip, cuts]; };
planetGpuOverlayInked(100, 100, 60, 12);
console.log(JSON.stringify([""" + setting + "].map(unit)));")

    def test_a_unit_on_a_name_is_painted_after_it_and_cut_there(self):
        out = self.loop("{}, {x: 130, y: 118}, {x: 130, y: 123}, {x: 130, y: 118, clipped: true}, {clipped: true}, {feature: 'peak'}, {feature: 'peak', clipped: true}, {unitAlpha: .4}")
        self.assertEqual(out, [[False, False, 0], [True, False, 0], [False, False, 0], [True, True, 0], [False, False, 1], [True, False, 0], [True, True, 0], [True, False, 0]])

    def test_a_stack_is_painted_in_one_place(self):
        # By its tile, so that each of it gets the same answer wherever it sits; and where the bars carry figures, which only the page writes.
        out = self.loop("{stacked: true, x: 130, y: 134}, {x: 130, y: 134}, {stacked: true, x: 130, y: 136}, {stacked: true, r: 10}, {r: 10}, {stacked: true, r: 9.8},"
                        "{stacked: true, x: 300, y: 300, walking: {x: 130, y: 120}}, {stacked: true, x: 130, y: 120, walking: {x: 300, y: 300}}")
        self.assertEqual([row[0] for row in out], [True, False, False, True, False, False, True, False])

    def test_without_the_overlay_nothing_is_asked(self):
        out = self.loop("{x: 130, y: 118, clipped: true}, {feature: 'peak'}, {stacked: true, r: 12}", on="false")
        self.assertEqual([row[1:] for row in out], [[True, 0], [False, 0], [False, 0]])

    def test_a_city_s_name_says_where_it_is(self):
        out = node(STATE.replace("ON", "true") + """
const CITY_TEXT_SPRITE_FONT = "f", CITY_TEXT_HAND_MS = 9, CITY_TEXT_CUT_MS = 9, cityTextSprites = {map: new Map(), latest: new Map(), spent: 0, cutTurn: null}, leanEffects = () => false, state = null;
let gpuNeedsSettledPaint = false, viewChanging = false;
const context = () => { const g = {boxes: [], measureText: s => ({width: s.length * 7}), setTransform() {}, strokeText() {}, fillText() {}, getTransform: () => ({a: 1.25, b: 0}), drawImage(_, ...box) { g.boxes.push(box); }}; return g; };
const document = {createElement: () => ({getContext: context})}, cx = context(), other = context();
""" + function("app_setup.js", "cityInkWaits") + function("app_setup.js", "drawCityStrokedText") + """
for (const baseline of ["alphabetic", "middle"]) drawCityStrokedText(cx, "Rome", 200, 90, 800, 12.5, "#fff", "#000", 3.5, baseline);
drawCityStrokedText(other, "Rome", 500, 90, 800, 12.5, "#fff", "#000", 3.5); drawCityStrokedText(cx, "", 1, 1, 800, 12, "#fff", "#000", 3);
console.log(JSON.stringify({boxes: cx.boxes, ink: planetGpuOverlayState.ink}));""")
        self.assertEqual(len(out["boxes"]), 2)
        flat = [side for x, y, w, h in out["boxes"] for side in (x, y, x + w, y + h)]
        self.assertEqual(len(out["ink"]), 8)
        for got, want in zip(out["ink"], flat, strict=True):
            self.assertAlmostEqual(got, want)

    def test_a_plate_says_so_with_all_that_hangs_on_it(self):
        for minor in (False, True):
            left, top, right, bottom, reach = node(STATE.replace("ON", "true") + """
const DPR = 1.25, SPEC = true, CITY_NAMEPLATE_WIDTHS = new Map(), cityPlateBoxes = [], leanEffects = () => true, UI_K = () => 1, state = {players: [{is_minor: MINOR}]}, TAU = Math.PI * 2;
const cityBannerColor = () => "#d44", pcol2 = () => "#fff", shade = c => c, cityNameInk = (_, d) => d, cityGovernor = () => null, drawCiv6CityBannerWallShields = (_, x, y, w) => grow(x - w / 2, y - w / 2, w, w);
const strategicUnitGlyphSeat = (x, y, r) => ({x, y, size: r}), drawUnitPictogram = (_, x, y, s) => grow(x - s, y - s, s * 2, s * 2);
let path = [0, 0, 0, 0]; const reach = [1e9, 1e9, -1e9, -1e9], grow = (x, y, w, h, pad = 0) => { reach[0] = Math.min(reach[0], x - pad); reach[1] = Math.min(reach[1], y - pad); reach[2] = Math.max(reach[2], x + w + pad); reach[3] = Math.max(reach[3], y + h + pad); };
const cx = {lineWidth: 1, save() {}, restore() {}, beginPath() {}, roundRect(...box) { path = box.slice(0, 4); }, arc(x, y, r) { path = [x - r, y - r, r * 2, r * 2]; }, fill() { grow(...path); }, stroke() { grow(...path, cx.lineWidth / 2); },
  fillRect: grow, fillText() {}, strokeText() {}, measureText: s => ({width: s.length * 7}), getTransform: () => ({a: 1.25, b: 0, c: 0, d: 1.25, e: 0, f: 0})};
""".replace("MINOR", json.dumps(minor)) + function("app.js", "drawCityNameplate") + """
drawCityNameplate({id: 1, owner: 0, name: "Rome", pop: 5, hp: 90, wall_max: 100, wall_hp: 40, queue: [{unit: "warrior"}], queue_cost: 50, production: 20}, 300, 200, 40);
console.log(JSON.stringify([...planetGpuOverlayState.ink.slice(0, 4), reach]));""")
            self.assertLessEqual(left, reach[0])
            self.assertLessEqual(top, reach[1])
            self.assertGreaterEqual(right, reach[2])
            self.assertGreaterEqual(bottom, reach[3])
            # And it does not send half the map to the page.
            self.assertLess(right - left, reach[2] - reach[0] + 20)
            self.assertLess(bottom - top, reach[3] - reach[1] + 20)


SIGHT = cut("app.js", "const PLANET_SIGHT =", "// Exact sight is a moving shape")
HEXES = """
const key = p => p.join(), hex = (x, y, r = 10) => ({center: {x, y, z: 1}, points: Array.from({length: 6}, (_, i) => ({x: x + r * Math.sin(i * Math.PI / 3), y: y - r * Math.cos(i * Math.PI / 3)}))});
"""


@unittest.skipUnless(NODE, "needs node to run the page's code")
class APlayersGlobe(unittest.TestCase):
    """Somebody's own globe, or a side's that is watched: what lies under the units there is drawn under them still."""

    def sight(self, on: str) -> dict:
        # Two tiles in sight, side by side, and a third that is not.
        return node(STATE.replace("ON", on) + HEXES + SIGHT + function("app.js", "drawPlanetVisibilityPerimeter") + """
const said = [], queued = [], cx = {save() {}, restore() {}, beginPath() { said.push([]); }, moveTo(x, y) { said.at(-1).push([x, y]); }, lineTo(x, y) { said.at(-1).at(-1).push(x, y); }, stroke() { said.push([cx.strokeStyle, cx.lineWidth, cx.globalAlpha, cx.lineCap]); }};
const planetGpuOverlayQueueEdges = (byWeight, lanes) => planetGpuOverlayActive() && !!queued.push([...byWeight], lanes);
const at = (q, x, nbrs) => ({tile: {pos: [q, 0]}, cell: {nbrs}, ...hex(x, 50)});
drawPlanetVisibilityPerimeter([at(0, 50, ["1,0", "a", "b", "c", "d", null]), at(1, 67, ["2,0", "e", "f", "0,0", "g", "h"]), at(2, 84, ["i", "j", "k", "1,0", "l", "m"])], new Set(["0,0", "1,0"]));
drawPlanetVisibilityPerimeter([at(2, 84, ["i", "j", "k", "1,0", "l", "m"])], new Set(["0,0", "1,0"])); console.log(JSON.stringify({said, queued}));""")

    def test_the_line_round_what_is_in_sight_goes_to_the_overlay(self):
        there, page = self.sight("true"), self.sight("false")
        self.assertEqual([there["said"], page["queued"]], [[], []])
        [[weight, segments]], lanes = there["queued"]
        # Every side but the two that they share, at the page's own weight; and the page draws the same.
        self.assertEqual([weight, len(segments)], [1, 10])
        self.assertEqual([page["said"][0], page["said"][2]], [segments, segments])
        self.assertEqual([page["said"][1], page["said"][3]], [["#050a0f", 3, .68, "round"], ["#d5f4ff", 1.15, .94, "round"]])
        self.assertEqual(lanes, [["#050a0f", 3, .68], ["#d5f4ff", 1.15, .94]])

    def marks(self, selected: str, on: str = "true", mode: str = "null") -> dict:
        body = cut("app.js", "  const highlighted = new Map();\n  if (sel) {", "  // How far round the world a thing standing on it can be")
        return node(STATE.replace("ON", on) + HEXES + "const gpuOverlay = ON, REACH_WASH = 'wash', REACH_TILE_EDGE = 'edge', state = {legal_actions: [{unit: 1, type: 'attack', target: [3, 0]}, {unit: 2, type: 'attack', target: [4, 0]}, "
                    "{unit: 1, type: 'move', to: [1, 0]}, {unit: 1, type: 'move', to: [4, 0]}, {unit: 1, type: 'paradrop', to: [2, 0]}, {unit: 2, type: 'paradrop', to: [1, 0]}, {unit: 1, type: 'jump', to: [4, 0]}]};".replace("ON", on) +
                    "let painted = 0; const cx = {fill() {}, stroke() { painted++; }}, planetPath = () => {};"
                    "const cells = [0, 1, 2, 3, 4].map(q => ({tile: {pos: [q, 0]}, ...hex(100 * q, 50)})), sel = " + selected + ", interfaceMode = " + mode + ";" +
                    "const planetMap = () => false, canonPos = pos => pos, DIRS = [[1, 0], [-1, 0]];" + function("app.js", "besideKeys") + function("app.js", "flightOrders") + function("app.js", "reachTiles") + body +
                    "const s = planetGpuOverlayState.ink; console.log(JSON.stringify({painted, tiles: s.filter((_, i) => i % 4 === 0).map((left, i) => Math.round((left + s[i * 4 + 2]) / 200)), size: s.slice(0, 4)}));")

    def test_the_tiles_a_selected_unit_may_go_to_or_strike_say_where_they_are(self):
        out = self.marks("{id: 1, pos: [0, 0], reachable: [[1, 0], [2, 0]]}")
        # And its own, which the line round them takes in; not another unit's target.
        self.assertEqual([out["painted"], out["tiles"]], [3, [0, 1, 2, 3]])
        for got, want in zip(out["size"], (-10.66, 38, 10.66, 62), strict=True):
            self.assertAlmostEqual(got, want, places=2)

    def test_an_armed_flight_lights_where_it_lands_and_not_where_the_unit_walks(self):
        unit = "{id: 1, pos: [0, 0], reachable: [[1, 0]]}"
        # Its own tile and what it may strike stay; a move of one tile is a walk.
        for mode, tiles in (("null", [0, 1, 3]), ("'airlift'", [0, 3, 4]), ("'paradrop'", [0, 2, 3]), ("'jump'", [0, 3, 4])):
            self.assertEqual(self.marks(unit, mode=mode)["tiles"], tiles, mode)

    def test_with_nowhere_to_go_or_no_overlay_nothing_is_said(self):
        self.assertEqual(self.marks("null")["tiles"], [])
        self.assertEqual(self.marks("{id: 5, pos: [0, 0], reachable: []}")["tiles"], [])
        self.assertEqual(self.marks("{id: 5, pos: [0, 0]}")["tiles"], [])
        out = self.marks("{id: 1, pos: [0, 0], reachable: [[1, 0]]}", on="false")
        self.assertEqual([out["painted"], out["tiles"]], [2, []])

    def badges(self, marks: str, on: str = "true") -> dict:
        body = cut("app.js", "    const onMark = marked > 0", "    // Up close there is room for the whole plate")
        return node(STATE.replace("ON", on) + "const gpuOverlay = ON;".replace("ON", on) + marks + cut("app.js", "  const marked = gpuOverlay", "  for (const city of state.cities) {") + """
const DPR = 1.25, paged = [], cx = {}, bannerColor = 0, cityOutline = 0, isCapital = false, r = 8, city = {}, pcol2 = () => 0, drawCityIconGlow = () => {}, drawCityIcon = () => {};
for (const [x, cityState] of [[100, false], [300, false], [500, true]]) { const cell = {center: {x, y: 50}}, drawPlanetCityStamp = () => { paged.push(!planetGpuOverlayActive()); return true; };
""" + body + """
planetGpuOverlayInked(x + 190, 40, 20, 20); }   // its name, which runs over the next city
console.log(JSON.stringify({paged, ink: planetGpuOverlayState.ink.length / 4, first: planetGpuOverlayState.ink.slice(4, 8), active: planetGpuOverlayActive()}));""")

    def test_a_city_on_such_a_tile_is_painted_over_it_and_says_so_too(self):
        out = self.badges("planetGpuOverlayInked(90, 40, 20, 20);")
        # A name is no such tile: those cities stay where they were. So two marks of the first city's, and a name each.
        self.assertEqual([out["paged"], out["ink"], out["active"]], [[True, False, False], 5, True])
        self.assertEqual(out["first"], [88, 38, 112, 62])
        out = self.badges("")
        self.assertEqual([out["paged"], out["ink"], out["active"]], [[False, False, False], 3, True])
        self.assertEqual(self.badges("", on="false")["paged"], [True, True, True])

    def test_new_land_says_where_it_is_while_it_glows(self):
        out = node(STATE.replace("ON", "true") + HEXES + function("app.js", "drawPlanetClaims") + """
const planetEffectsShown = () => true, pcol = () => 0, planetPath = () => {}, cx = {save() {}, restore() {}, fill() {}, stroke() {}}, anim = {claims: [{t0: 0, pos: [0, 0]}, {t0: -5000, pos: [1, 0]}]};
drawPlanetClaims(new Map([["0,0", hex(100, 50)], ["1,0", hex(300, 50)]]), null, 100); console.log(JSON.stringify(planetGpuOverlayState.ink));""")
        self.assertEqual([round(v) for v in out], [89, 38, 111, 62])


if __name__ == "__main__":
    unittest.main()
