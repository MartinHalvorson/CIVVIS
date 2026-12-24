#!/usr/bin/env python3
"""Tile yields are stamped from a sheet, not painted on every frame.

With yields shown, every tile in view painted its signs again on every frame, each
kind's plate with a blurred shadow of its own: over a second a frame for a standard
map seen whole on a 4 GB laptop ("Tile yields are stamped" in
docs/VIEWER_SMOOTHNESS.md). `tileYieldSheet` (app_setup.js) paints each cluster of
signs once at a size and stamps it. These run the page's own layout, painter and
sheet in node, on a canvas that notes what it is asked.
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


def page() -> str:
    """The page's own code, from the tile's yields to the overlay's batch of them."""
    app = text("app.js")
    names = ("yieldPipParts yieldPipOffsets yieldPipCluster yieldPipRow yieldPipRows yieldPipLayout strategicYieldCenterY tileYieldPlan tileYieldRadius "
             "drawYieldCluster drawTileYields drawYieldPlate drawWorkedYieldRing planetPath planetCellInradius planetStrategicScale planetStrategicAlpha "
             "withPlanetStrategicCell drawPlanetTileYieldOverlay fmtYield").split()
    functions = [app[(at := app.index(f"\nfunction {name}(")):app.index("\n}\n", at) + 3] for name in names]
    values = [re.search(rf"(?m)^const {name} = [^;]*;", app).group() for name in (
        "YIELD_ROWS", "YIELD_PLATE_PAD", "YIELD_PLATE_FILL", "YIELD_PLATE_SHADOW", "WORKED_YIELD_RING", "WORKED_YIELD_RING_OUTLINE",
        "STRATEGIC_YIELD_CENTER_FRACTION", "PLANET_STRATEGIC_INRADIUS", "TILE_OUT_OF_SIGHT")]
    setup = [cut("app_setup.js", "function unitFlagFineness()", "// A square of `side` device pixels"),
             cut("app_setup.js", "const UNIT_FLAG_PICTURE_STEP", "const unitFlagSheet ="),
             cut("app_setup.js", "const CITY_BADGE_SHEET_SIDE", "function cityBadgeStamp("),
             cut("app_setup.js", "// ---- Tile yields are stamped from a sheet", "// ---- end of the yields' sheet")]
    return "\n".join(values + functions + setup)


STAND_INS = """
const S = 36, SQ3 = Math.sqrt(3), YS = .92, window = {CIVVIS_LEAN_FX: WHY};
let DPR = 1, SHOW_YIELDS = true, CIV6_YIELD_ICON_ATLAS_READY = true, clock = 1000, paintTime = 0, city = null, WORKED = new Set(), drawn = [];
const performance = {now: () => clock}, cam = {scale: 1}, UI_K = () => 1 / Math.min(1, Math.max(cam.scale, .5)), opening = {cities: []}; let state = opening;
const leanEffects = () => !!window.CIVVIS_LEAN_FX && window.CIVVIS_LEAN_FX !== "full";
const key = p => p.join(), cityYieldTiles = () => city, planetWorkedTileSet = () => WORKED, tileYieldFull = tile => tile.yields ?? tile.found;
const canvases = [];
const context = (canvas) => { const kept = [], g = {canvas, did: [], laid: [], globalAlpha: 1, lineWidth: 1, shadowBlur: 0, shadowOffsetY: 0, at: [1, 0, 0, 1, 0, 0],
  save() { kept.push([g.globalAlpha, g.shadowBlur, g.shadowOffsetY, g.at, g.within]); }, restore() { [g.globalAlpha, g.shadowBlur, g.shadowOffsetY, g.at, g.within] = kept.pop(); },
  setTransform(...m) { g.at = m; }, translate(x, y) { const [a, b, c, d, e, f] = g.at; g.at = [a, b, c, d, e + a * x, f + d * y]; }, scale(x, y) { const [a, b, c, d, e, f] = g.at; g.at = [a * x, b, c, d * y, e, f]; },
  beginPath() { g.path = []; }, moveTo(x, y) { g.path.push([x, y]); }, lineTo(x, y) { g.path.push([x, y]); }, closePath() {}, rect(...box) { g.path = box; }, arc(x, y, r) { g.path = ["arc", x, y, r]; }, roundRect() {},
  clip() { g.within = g.path; g.did.push(["clip", g.path]); }, clearRect(...box) { g.laid = []; g.did.push(["clear", ...box]); },
  getImageData: (...box) => [!!g.making, ...box],
  fill() { g.did.push(["plate", g.at.slice(), g.globalAlpha, g.shadowBlur, g.shadowOffsetY]); }, stroke() { g.did.push(["ring", g.path, g.lineWidth, g.at.slice()]); },
  drawImage(image, ...box) { g.laid.push(box.slice(4, 7).join()); g.did.push(["stamp", canvases.indexOf(image), ...box, g.within ? "cut" : ""]); }}; return g; };
const document = {createElement: () => { const c = {width: 0, height: 0, getContext(kind, asked) { c.context ||= context(c); if (asked?.willReadFrequently) c.context.making = true; return c.context; }}; canvases.push(c); return c; }};
const map = context(null); let cx = map;
const traceYieldPlate = () => {};
const drawYieldPip = (kind, x, y, r, portion, label) => { cx.did.push(["pip", kind, x, y, r, portion, label, cx.at.slice(), cx.globalAlpha, !!cx.making]); clock += cx === map ? 0 : paintTime; };
// A tile whose hexagon has this inradius.
const at = (x, y, inradius, yields, more = {}) => { const R = inradius * 2 / SQ3; return {tile: {pos: [x, y], yields, ...more}, center: {x, y, z: 1},
  points: Array.from({length: 6}, (_, i) => ({x: x + R * Math.cos(Math.PI / 6 + i * Math.PI / 3), y: y + R * Math.sin(Math.PI / 6 + i * Math.PI / 3)}))}; };
const give = (food = 0, production = 0, gold = 0, science = 0, culture = 0, faith = 0) => ({food, production, gold, science, culture, faith});
const round = v => Array.isArray(v) ? v.map(round) : typeof v === "number" ? Math.round(v * 1e3) / 1e3 : v;
const show = (cells, visible = new Set(), spectator = true) => { map.did = []; for (const c of canvases) if (c.context) c.context.did = []; drawPlanetTileYieldOverlay(cells, visible, spectator); return map.did; };
const pips = did => did.filter(d => d[0] === "pip"), stamps = did => did.filter(d => d[0] === "stamp");
const made = () => canvases.flatMap(c => c.context?.making ? pips(c.context.did) : []);
const say = value => console.log(JSON.stringify(round(value)));
"""


def said(steps: str, why: str = '""', before: str = ""):
    run = subprocess.run([NODE, "-"], input=STAND_INS.replace("WHY", why) + before + page() + steps, capture_output=True, text=True, encoding="utf-8")
    if run.returncode:
        raise AssertionError(run.stderr)
    return json.loads(run.stdout)


@unittest.skipUnless(NODE, "needs node to run the page's code")
class TileYieldsAreStamped(unittest.TestCase):
    def test_a_cluster_is_painted_once_and_every_tile_with_it_stamps_it(self):
        out = said("const cells = [0, 1, 2].map(i => at(100 * i, 50, 30, give(2, 1)));"
                   "const first = show(cells).slice(), painted = made(), again = show(cells), more = made();"
                   "say({first, painted, stamps: stamps(again).length, more, kinds: canvases.length, clips: again.filter(d => d[0] === 'clip').length});")
        # Two of food and one of production, on a canvas the processor paints, and nothing on the page itself.
        self.assertEqual([[p[1], p[9]] for p in out["painted"]], [["food", True], ["food", True], ["production", True]])
        self.assertEqual({row[0] for row in out["first"]}, {"stamp"})
        self.assertEqual([out["stamps"], out["more"], out["kinds"], out["clips"]], [6, [], 2, 0])

    def test_a_stamp_is_where_the_painter_puts_its_signs_and_as_large(self):
        out = said("const cells = [at(400, 300, 21, give(2, 1, 0, 1))]; show(cells); const drew = stamps(show(cells)), signs = made();"
                   "show(cells); window.CIVVIS_LEAN_FX = 'full'; const painter = pips(show(cells));"
                   "window.CIVVIS_LEAN_FX = ''; const fresh = (forget => { DPR = 2; show(cells); DPR = 1; show(cells); return made(); })();"
                   "say({drew, painter, fresh});")
        # Each picture's own signs, carried by its stamp to the page.
        placed = []
        for stamp, signs in zip(out["drew"], ([out["fresh"][0]], out["fresh"][1:3], [out["fresh"][3]]), strict=True):
            _, _, _, _, side, _, left, top, wide, high, _ = stamp
            self.assertAlmostEqual(wide, high)
            for _, kind, x, y, r, _, _, (a, _, _, _, e, f), _, _ in signs:
                to = wide / side
                placed.append([kind, left + (a * x + e) * to, top + (a * y + f) * to, a * r * to])
        painter = [[kind, a * x + e, a * y + f, a * r] for _, kind, x, y, r, _, _, (a, _, _, _, e, f), _, _ in out["painter"]]
        self.assertEqual([row[0] for row in placed], ["science", "food", "food", "production"])
        self.assertEqual([row[0] for row in painter], ["science", "food", "food", "production"])
        for got, wanted in zip(placed, painter, strict=True):
            for a, b in zip(got[1:], wanted[1:], strict=True):
                self.assertAlmostEqual(a, b, delta=.02)

    def test_the_kinds_stand_apart_and_grow_as_the_map_is_drawn_out(self):
        out = said("const cells = [at(0, 0, 30, give(1, 1))], look = scale => { cam.scale = scale; show(cells); const did = stamps(show(cells)); return did.map(s => [s[6] + s[8] / 2, s[8] / s[4]]); };"
                   "window.CIVVIS_LEAN_FX = 'full'; const painter = pips(show(cells)).map(d => d[7][4] + d[2] * d[7][0]); window.CIVVIS_LEAN_FX = '';"
                   "say({painter, near: look(1), far: look(.6)});")
        apart = (4.4 * 1.13 * 2 + 2.35) * 30 / (36 * 3 ** .5 / 2 * .92)
        for (a, b) in (out["painter"], [row[0] for row in out["near"]]):
            self.assertAlmostEqual(b - a, apart, delta=.01)
        # Drawn out, a sign is a little larger on its tile (`tileYieldRadius`, to a twentieth), and they stand further apart.
        (a, _), (b, _) = out["far"]
        self.assertAlmostEqual((b - a) / apart, round(4.4 * (1 / .6) ** .24 * 20) / 20 / 4.4, delta=.002)

    def test_a_picture_is_finer_than_the_page_and_never_stamped_larger(self):
        out = said("const out = []; for (const inradius of [6, 9.3, 14, 25, 33, 60]) { show([at(0, 0, inradius, give(1))]); show([at(0, 0, inradius, give(1))]); const [s] = stamps(map.did); out.push(s[4] / s[8]); } say(out);")
        for ratio in out:       # its pixels to one of the page's
            self.assertGreaterEqual(ratio, 1.8 - 1e-3)
            self.assertLessEqual(ratio, 1.8 * 1.118 + 1e-3)

    def test_the_shadow_is_as_soft_on_the_page_and_a_lean_page_has_none(self):
        steps = "show([at(0, 0, 30, give(1))]); const [plate] = canvases[1].context.did.filter(d => d[0] === 'plate'); say(plate);"
        blur, off = said(steps)[3:5]
        self.assertAlmostEqual(blur, 4.4 * .3 * 1.8 * 1.118 ** .5, places=2)
        self.assertAlmostEqual(off, 4.4 * .12 * 1.8 * 1.118 ** .5, places=2)
        self.assertEqual(said(steps, '"memory"')[3:5], [0, 0])

    def test_a_worked_tile_has_its_ring_under_its_signs(self):
        out = said("WORKED = new Set(['0,0']); const cells = [at(0, 0, 30, give(1)), at(90, 0, 30, give(1))]; show(cells);"
                   "const rings = canvases[1].context.did.filter(d => d[0] === 'ring'); say({rings, stamps: stamps(show(cells)).map(s => s.slice(2, 5).concat(s[6] + s[8] / 2))});")
        ring, line = out["rings"]
        # As far round as the painter's: half the signs' room corner to corner, and a little.
        half = 4.4 * 1.13
        self.assertAlmostEqual(ring[1][3], (2 * half * half) ** .5 + 4.4 * .28, delta=.03)
        self.assertGreater(ring[2], line[2])
        self.assertEqual(len(out["stamps"]), 3)
        self.assertGreater(out["stamps"][0][2], out["stamps"][1][2])     # the ring first, and it is the larger
        self.assertEqual([round(s[3]) for s in out["stamps"]], [0, 0, 90])
        self.assertEqual(out["stamps"][1][:3], out["stamps"][2][:3])     # the same signs on both

    def test_a_tile_out_of_sight_is_painted_through(self):
        out = said("const cells = [at(0, 0, 30, give(1)), at(90, 0, 30, give(1))]; show(cells, new Set(['0,0']), false); const painted = made().map(p => p[8]);"
                   "say({painted, stamps: stamps(show(cells, new Set(['0,0']), false)).map(s => s.slice(2, 4)), alpha: map.globalAlpha});")
        self.assertEqual([out["painted"], out["alpha"]], [[1, .52], 1])
        self.assertNotEqual(out["stamps"][0], out["stamps"][1])

    def test_only_signs_that_leave_their_tile_are_cut_to_it(self):
        out = said("WORKED = new Set(['0,0']); const wide = [at(0, 0, 40, give(4, 4, 4))], few = [at(0, 0, 40, give(1, 1))]; show(wide); show(few);"
                   "const cuts = cells => show(cells).filter(d => d[0] === 'clip').length, pair = [at(0, 0, 40, give(4, 4))];"
                   "say([cuts(wide), stamps(map.did).map(s => s[10]), cuts(few), cuts(pair), (WORKED = new Set(), cuts(pair))]);")
        # The last two: signs that fit, with a ring that does not, and without it.
        self.assertEqual(out, [1, ["cut"] * 4, 0, 1, 0])

    def test_the_tiles_the_painter_leaves_out(self):
        out = said("const cells = [at(0, 0, 30, give(1), {district: 'campus'}), at(1, 0, 30, give(1), {wonder: 'petra'}), at(2, 0, 1.9, give(1)), at(3, 0, 30, give()), at(4, 0, 30, null, {found: give(1)})];"
                   "const all = stamps(show(cells)).length; city = new Set(['4,0']); SHOW_YIELDS = false; const ours = stamps(show([...cells, at(5, 0, 30, give(1))])).length;"
                   "city = null; const none = show(cells).length; SHOW_YIELDS = true; cam.scale = .49; say([all, ours, none, show(cells).length]);")
        self.assertEqual(out, [1, 1, 0, 0])

    def test_a_tile_says_it_yields_something_else_and_is_stamped_so(self):
        out = said("const cells = [at(0, 0, 30, give(1))], tile = cells[0].tile; show(cells); const before = stamps(show(cells)).length;"
                   "tile.yields.production = 1; state = {...state}; show(cells); const inPlace = stamps(show(cells)).length; tile.yields = give(1, 1, 1); state = {...state}; show(cells); say([before, inPlace, stamps(show(cells)).length]);")
        self.assertEqual(out, [1, 2, 3])

    def test_what_a_tile_shows_is_asked_for_once_a_state(self):
        # The globe turns under it on every frame, and a turn, a citizen or a scout changes it.
        out = said("let asked = 0; const cells = [at(0, 0, 30, give(1, 1)), at(90, 0, 30, give(2))], all = new Set(['0,0', '1,0']); for (const {tile} of cells) { const pos = tile.pos; Object.defineProperty(tile, 'pos', {get() { asked++; return pos; }}); }"
                   "const rows = [], look = visible => { asked = 0; const did = show(cells, visible, false); rows.push([asked, stamps(did).length]); }; look(all); look(all);"
                   "state = {...state}; look(all); WORKED = new Set(['0,0']); look(all); look(new Set(['0,0'])); cam.scale = .6; look(all); cam.scale = 1; look(all);"
                   "cells[0].tile.district = 'campus'; state = {...state}; look(all); say(rows);")
        self.assertEqual(out[0][0], 2)
        self.assertEqual(out[1], [0, out[0][1]])                       # the next frame asks nothing
        self.assertEqual([row[0] for row in out[2:]], [2, 2, 2, 2, 2, 1])   # and each of these asks once more
        self.assertEqual(out[3][1], out[0][1] + 1)                     # the ring
        self.assertEqual(out[7][1], 1)                                 # a district has no signs

    def test_nothing_is_out_of_a_spectator_s_sight(self):
        out = said("const cells = [at(0, 0, 30, give(1))]; show(cells, new Set(), true); const theirs = made().map(p => p[8]); show(cells, new Set(), false); say([theirs, made().map(p => p[8])]);")
        self.assertEqual(out[0], [1])
        self.assertEqual([alpha < 1 for alpha in out[1]], [True])

    def test_a_page_found_slow_is_given_its_own_pictures_in_the_same_state(self):
        steps = "const cells = [at(0, 0, 30, give(1))], side = () => stamps(show(cells))[0][4]; show(cells); say([side(), (window.CIVVIS_LEAN_FX = 'memory', show(cells), side())]);"
        (full, slow), (lean, still) = said(steps), said(steps, '"memory"')
        self.assertGreater(full, slow)      # no room for a shadow round it
        self.assertEqual([slow, still], [lean, lean])

    def test_what_the_catalog_says_is_asked_for_until_the_engine_says(self):
        out = said("const cells = [at(0, 0, 30, undefined)], {tile} = cells[0]; tile.found = give(0); show(cells); const none = stamps(show(cells)).length; tile.found = give(1, 1); show(cells); say([none, stamps(show(cells)).length]);")
        self.assertEqual(out, [0, 2])

    def test_they_are_made_as_the_time_allows_and_the_first_is_the_nearest_s(self):
        # Three milliseconds each. The far tiles come first in the list, the nearest last.
        out = said("paintTime = 3; const cells = [8, 12, 18, 27, 40].map((inradius, i) => at(100 * i, 0, inradius, give(1))); const frames = [];"
                   "for (let f = 0; f < 16; f++) { const did = show(cells); frames.push([made().map(p => p[7][0] / 1.8), pips(did).length, stamps(did).map(s => s[4] / s[8])]); clock += 10; } say(frames);")
        sizes, painted, ratios = out[0]
        self.assertEqual(painted, 0)
        self.assertGreaterEqual(sizes[0], 40 / 28.7)       # the first of its kind serves every tile
        self.assertEqual(len(ratios), 5)
        self.assertGreater(ratios[0], 1.8 * 2)
        for frame in out:
            self.assertGreaterEqual(min(frame[2]), 1)      # none is ever coarser than the page
        self.assertLess(sum(len(frame[0]) for frame in out[:2]), 5)
        self.assertEqual(sum(len(frame[0]) for frame in out), 5)
        for ratio in out[-1][2]:
            self.assertLessEqual(ratio, 1.8 * 1.118 + 1e-3)

    def test_what_stands_in_when_there_is_no_time(self):
        out = said("const look = (inradius, yields = give(1)) => { const did = show([at(0, 0, inradius, yields)]); return [pips(did).length, stamps(did).map(s => s[4] / s[8])]; };"
                   "look(8); unitFlagMaking.spent = 1e6; const up = look(40), other = [pips(show([at(0, 0, 30, give(1)), at(60, 0, 20, give(0, 1))])).length]; unitFlagMaking.spent = 0; look(40); unitFlagMaking.spent = 1e6; say({up, other, between: look(17)});")
        self.assertEqual(out["up"][0], 0)                   # only a much smaller one: stamped all the same, not painted
        self.assertEqual(out["other"][0], 0)                # the first of a kind is made whatever the time
        self.assertGreater(out["between"][1][0], 1.8 * 2)   # not the smaller, which is nearer but coarser than the page

    def test_a_tile_too_close_for_the_sheet_is_painted(self):
        out = said("const cells = [at(0, 0, 300, give(4))]; const did = show(cells); say([pips(did).length, stamps(did).length, did.filter(d => d[0] === 'clip').length, canvases.length]);")
        self.assertEqual(out, [4, 0, 1, 0])

    def test_a_page_asked_to_be_full_paints_them(self):
        out = said("const did = show([at(0, 0, 30, give(1))]); say([pips(did).length, stamps(did).length]);", '"full"')
        self.assertEqual(out, [1, 0])

    def test_icons_that_arrive_and_another_screen_make_them_again(self):
        out = said("const cells = [at(0, 0, 30, give(1))], count = () => { show(cells); return made().length; }; CIV6_YIELD_ICON_ATLAS_READY = false; const seen = [count(), count()];"
                   "CIV6_YIELD_ICON_ATLAS_READY = true; seen.push(count(), count()); DPR = 2; seen.push(count(), count()); window.CIVVIS_LEAN_FX = 'memory'; seen.push(count(), count()); say(seen);")
        self.assertEqual(out, [1, 0] * 4)

    def test_switched_off_the_sheet_is_let_go(self):
        out = said("const cells = [at(0, 0, 30, give(1))]; show(cells); const side = canvases[0].width; SHOW_YIELDS = false; show(cells); const off = [canvases[0].width, tileYieldSheet.canvas];"
                   "SHOW_YIELDS = true; show(cells); say([side, off, stamps(map.did).length, made().length]);")
        self.assertEqual(out, [1024, [0, None], 1, 1])

    def test_a_full_sheet_is_begun_again_larger_and_a_tile_s_signs_are_all_from_the_new_one(self):
        # The sheet fills with a tile's first cluster, or with its second, which takes the first one's place from under it.
        for lead in ("", "show([at(0, 0, 118, give(0, 0, 1))]);"):
            out = said(lead + "const kinds = []; for (let a = 1; a < 4; a += .1) kinds.push(at(0, 0, 118, give(a, a)));"
                       "const rows = kinds.map(cell => { const did = show([cell]), wiped = tileYieldSheet.wiped; return [stamps(did).map(s => canvases[0].context.laid.includes(s.slice(2, 5).join())), pips(did).length, wiped]; });"
                       "say({rows, side: tileYieldSheet.side, canvas: canvases[0].width});")
            self.assertGreater(out["rows"][-1][2], out["rows"][0][2])
            self.assertEqual([out["side"], out["canvas"]], [2048, 2048])
            for stamps, painted, _ in out["rows"]:
                self.assertEqual([stamps, painted], [[True, True], 0])      # from places laid since the sheet was wiped

    def test_where_the_processor_stamps_each_picture_is_on_its_own_canvas(self):
        out = said("paintTime = 9; const did = show([8, 16, 32].map(i => at(0, 0, i, give(1)))); say([stamps(did).map(s => s[1]), pips(did).length, canvases.length]);", before="const PLANET_GPU = {soft: true};")
        self.assertEqual(out, [[0, 1, 2], 0, 3])


OVERLAY = """
const queued = [], ink = []; let active = true, held = false;
const planetGpuOverlayActive = () => active, planetGpuOverlayOnInk = (x, y, r) => ink.some(([a, b]) => Math.hypot(a - x, b - y) < r), planetGpuOverlayHolds = sheet => held && sheet === tileYieldSheet;
const planetGpuOverlayQueueYield = (sheet, picture, x, y, w, h) => { queued.push([sheet === tileYieldSheet, x, y, w, h]); held = true; };
"""


@unittest.skipUnless(NODE, "needs node to run the page's code")
class TheOverlayStampsThemWhereItRuns(unittest.TestCase):
    def test_it_is_told_the_same_places(self):
        out = said("const cells = [at(100, 50, 30, give(2, 1))]; active = false; show(cells); const page = stamps(show(cells)).map(s => s.slice(6, 10)); active = true; const did = show(cells).length; say({page, did, queued});", before=OVERLAY)
        self.assertEqual(out["did"], 0)
        self.assertEqual([row[1:] for row in out["queued"]], out["page"])
        self.assertTrue(all(row[0] for row in out["queued"]))

    def test_a_tile_under_a_name_or_cut_to_itself_is_the_page_s(self):
        # The page's canvas lies over the overlay's: what is to stand on a name has to be there too.
        out = said("WORKED = new Set(['200,0']); const cells = [at(0, 0, 40, give(1)), at(100, 0, 40, give(1)), at(200, 0, 40, give(4, 4, 4))]; ink.push([5, 5]); show(cells); queued.length = 0; held = false;"
                   "const did = stamps(show(cells)); say([did.map(s => Math.round((s[6] + s[8] / 2) / 100)), queued.length]);", before=OVERLAY)
        self.assertEqual(out, [[0, 2, 2, 2, 2], 1])

    def test_a_full_sheet_it_is_to_stamp_from_is_wiped_with_the_next_frame(self):
        out = said("const kinds = []; for (let a = 1; a < 4; a += .1) kinds.push(at(0, 0, 118, give(a)), at(0, 0, 118, give(0, a))); const rows = [];"
                   "for (let f = 0; f < 3; f++) { held = false; queued.length = 0; const from = tileYieldSheet.wiped, did = show(kinds); rows.push([from, tileYieldSheet.wiped, queued.length, pips(did).length > 0]); } say(rows);", before=OVERLAY)
        first, second, _ = out
        self.assertEqual(first[0], first[1])        # not wiped under what is queued
        self.assertTrue(first[3])                   # what had no room is painted
        self.assertGreater(first[2], 5)
        self.assertEqual(second[1], first[1] + 1)   # once, before anything is queued

    def test_a_new_picture_is_sent_to_the_graphics_processor(self):
        out = said("show([at(0, 0, 30, give(1))]); const one = [tileYieldSheet.serial, tileYieldSheet.dirty.length]; show([at(0, 0, 30, give(1))]); const same = tileYieldSheet.serial; show([at(0, 0, 30, give(2))]);"
                   "const [last] = tileYieldSheet.dirty.slice(-1); say([one, same, tileYieldSheet.serial, tileYieldSheet.dirty.length, last.w > 0 && last.w === last.h]);", before=OVERLAY)
        self.assertEqual(out[0][1], 1)
        self.assertEqual([out[1], out[2] - out[0][0], out[3], out[4]], [out[0][0], 1, 2, True])

    def test_a_new_picture_brings_the_pixels_it_was_painted_with(self):
        for active in ("true", "false"):
            out = said("const planetGpuOverlayState = {active: " + active + "}; show([at(0, 0, 30, give(1))]);"
                       "say([tileYieldSheet.dirty[0].w, tileYieldSheet.dirty[0].pixels]);", before=OVERLAY)
            side = out[0]
            self.assertEqual(out[1], [True, 0, 0, side, side] if active == "true" else None)


# A globe's own list for a frame is the few tiles its other layers need, and here it is
# empty: the yields find theirs on the map. A row is x, y, nearness, inradius, yields.
GLOBE = """
const TMAP = new Map(); let PLANET_GPU = null, PLANET_HIT_FRAME = null, placed = [], listed = 0;
const planetNearPlacer = () => cell => { placed.push(cell.x); return cell.away ? undefined : cell.off ? null : {x: cell.x, y: cell.y, z: cell.z}; };
class PlanetNearCell { constructor(tile, cell, center) { Object.assign(this, at(center.x, center.y, cell.inradius), {tile, cell, center}); } }
const whole = map => map.cells.map((cell, i) => cell.away || cell.off ? null : new PlanetNearCell(TMAP.get(map.cellKeys[i]), cell, cell)).filter(Boolean).sort((a, b) => a.center.z - b.center.z);
const planetGpuMapNearCells = map => { listed++; return whole(map); };
const world = rows => { TMAP.clear(); for (const [x, y, , , yields, more] of rows) TMAP.set(key([x, y]), {pos: [x, y], yields, ...more});
  PLANET_GPU = {map: {cells: rows.map(([x, y, z, inradius, , , where]) => ({x, y, z, inradius, ...where})), cellKeys: rows.map(([x, y]) => key([x, y]))}};
  PLANET_HIT_FRAME = {few: true, camera: {radius: 100}, scale: 1, centerX: 0, centerY: 0}; return PLANET_GPU.map.cells; };
const globe = (visible, spectator) => { placed = []; listed = 0; return stamps(show([], visible, spectator)); };
const where = did => did.map(s => [s[1], ...s.slice(4)]).map(round).map(String).sort();
"""


@unittest.skipUnless(NODE, "needs node to run the page's code")
class OverAGlobeTheyFindTheirOwnTiles(unittest.TestCase):
    ROWS = ("const rows = [[0, 0, .2, 21, give(2, 1)], [100, 0, .9, 40, give(0, 3, 1)], [200, 0, .5, 30, give(4, 4, 4)], [300, 0, .4, 28, give()], [400, 0, .6, 33, give(1), {district: 'campus'}],"
            " [500, 0, .7, 1.5, give(2)], [600, 0, .8, 36, give(1, 1), {}, {off: true}], [700, 0, -.5, 36, give(3), {}, {away: true}], [800, 0, .3, 25, undefined, {found: give(0, 2)}]];")

    def test_they_are_stamped_as_from_a_list_of_every_tile_in_view(self):
        for visible, spectator in (("new Set()", "true"), ("new Set(['0,0', '800,0'])", "false")):
            out = said(self.ROWS + f"WORKED = new Set(['100,0']); world(rows); const V = {visible}; globe(V, {spectator}); const mine = where(globe(V, {spectator})), none = listed;"
                       f"PLANET_HIT_FRAME.few = false; show(whole(PLANET_GPU.map), V, {spectator}); const theirs = where(stamps(show(whole(PLANET_GPU.map), V, {spectator}))); say([mine, theirs, none]);", before=GLOBE)
            self.assertEqual(out[0], out[1])
            self.assertEqual([len(out[0]), out[2]], [9, 0])     # 2 and 2 and its ring, 3, and the catalog's 1

    def test_the_first_picture_is_the_nearest_s_wherever_it_is_on_the_map(self):
        out = said("paintTime = 9; world([[0, 0, .5, 20, give(1)], [100, 0, .2, 8, give(1)], [200, 0, .9, 40, give(1)], [300, 0, .4, 12, give(1)]]); const did = globe(); say([made().map(p => p[7][0] / 1.8), did.length]);", before=GLOBE)
        self.assertGreaterEqual(out[0][0], 40 / 28.7)
        self.assertEqual(out[1], 4)

    def test_a_tile_is_asked_what_it_shows_when_it_comes_into_view_and_once_a_state(self):
        out = said(self.ROWS + "const cells = world(rows); let asked = []; const watch = tile => { const {district} = tile; Object.defineProperty(tile, 'district', {get() { asked.push(tile.pos[0]); return district; }}); return tile; };"
                   "for (const tile of TMAP.values()) watch(tile); const rounds = [], look = () => { asked = []; globe(); rounds.push([asked.slice(), placed]); }; look(); look(); cells[6].off = false; look();"
                   "TMAP.set('0,0', watch({pos: [0, 0], yields: give(1)})); look(); state = {...state}; look(); say({rounds, last: globe().filter(s => s[6] < 50).length});", before=GLOBE)
        first, second, third, same, turn = out["rounds"]
        self.assertEqual(first, [[0, 100, 200, 300, 400, 500, 800], [0, 100, 200, 300, 400, 500, 600, 700, 800]])
        # What shows nothing is not even placed again; the catalog's is asked for until the engine says.
        self.assertEqual(second, [[800], [0, 100, 200, 500, 600, 700, 800]])
        self.assertEqual(third[0], [600, 800])
        self.assertEqual(same[0], [800])
        self.assertEqual(turn[0], [0, 100, 200, 300, 400, 500, 600, 800])
        self.assertEqual(out["last"], 1)        # and it is the new state's tile

    def test_with_a_city_s_screen_open_only_its_own_are_looked_at(self):
        out = said(self.ROWS + "world(rows); SHOW_YIELDS = false; city = new Set(['100,0', '300,0', '900,0']); globe(); const one = [globe().length, placed]; city = new Set(['0,0']); const other = [globe().length, placed];"
                   "SHOW_YIELDS = true; city = null; say([one, other, globe().length]);", before=GLOBE)
        self.assertEqual(out, [[2, [100]], [2, [0]], 8])

    def test_another_globe_and_yields_shown_again_are_read_afresh(self):
        out = said("world([[0, 0, .2, 21, give(1)]]); globe(); world([[100, 0, .2, 21, give(1)], [200, 0, .3, 21, give(1)]]); const next = globe().length;"
                   "SHOW_YIELDS = false; globe(); TMAP.set('100,0', {pos: [100, 0], yields: give(1, 1, 1)}); SHOW_YIELDS = true; say([next, globe().length]);", before=GLOBE)
        self.assertEqual(out, [2, 4])

    def test_a_chart_and_a_page_asked_to_be_full_are_given_every_tile_in_view(self):
        out = said(self.ROWS + "world(rows); globe(); const usual = globe().length, own = listed; PLANET_HIT_FRAME.camera.chart = true; const chart = [globe().length, listed];"
                   "PLANET_HIT_FRAME.camera.chart = false; window.CIVVIS_LEAN_FX = 'full'; placed = []; listed = 0; const full = pips(show([])).length; say([usual, own, chart, full > 8, listed, placed]);", before=GLOBE)
        self.assertEqual(out, [8, 0, [8, 1], True, 1, []])

    def test_from_far_out_and_with_none_in_view_nothing_is_done(self):
        out = said(self.ROWS + "world(rows); cam.scale = .49; const far = [globe().length, placed.length]; cam.scale = 1; world([[0, 0, .2, 21, give(1), {}, {off: true}]]); say([far, globe().length]);", before=GLOBE)
        self.assertEqual(out, [[0, 0], 0])


if __name__ == "__main__":
    unittest.main()
