#!/usr/bin/env python3
"""A page that is not lean stamps its globe's city badges too, from finer pictures.

A badge is a glow, a disc, a skyline, a gate, a pennant and a ring. Painted on
every frame, 55 cities took the graphics process of a 4 GB laptop 12 to 13 ms
("Every page stamps its cities" in docs/VIEWER_SMOOTHNESS.md). `cityBadgeStamp`
(app_setup.js) paints each kind once onto a sheet and stamps it. These run it in
node, on a canvas that notes what it is asked.
"""
from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import unittest

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "web" / "assets"
NODE = shutil.which("node")

STAND_INS = """
const CITY_GLOW_BLUR = 7, UNIT_FLAG_FULL_FINE = 1.8, window = {CIVVIS_LEAN_FX: WHY};
const leanEffects = () => !!window.CIVVIS_LEAN_FX && window.CIVVIS_LEAN_FX !== "full";
let drawPlanetCityStamp = () => false, drawPlanetMiniCityStamp = () => false;
const canvases = [];
const context = (scale = 1.25) => {
  const kept = [], did = [];
  const g = {did, globalAlpha: 1, strokeStyle: "", lineWidth: 1, shadowColor: "", shadowBlur: 0, shadowOffsetX: 0, at: [1, 0, 0, 1, 0, 0], path: null,
    save() { kept.push([g.globalAlpha, g.shadowColor, g.shadowBlur, g.shadowOffsetX, g.at]); },
    restore() { [g.globalAlpha, g.shadowColor, g.shadowBlur, g.shadowOffsetX, g.at] = kept.pop(); },
    setTransform(...m) { g.at = m; }, getTransform: () => ({a: scale, b: 0, c: 0, d: scale, e: 0, f: 0}),
    beginPath() {}, rect(...box) { g.path = box; }, arc(...a) { g.path = a; },
    clearRect(...box) { did.push({what: "clear", box}); }, clip() { did.push({what: "clip", box: g.path, at: g.at}); },
    stroke() { did.push({what: "ring", path: g.path, line: g.lineWidth, alpha: g.globalAlpha, at: g.at, blur: g.shadowBlur}); },
    drawImage(canvas, ...box) { did.push({what: "stamp", canvas: canvases.indexOf(canvas), box, alpha: g.globalAlpha}); }};
  return g;
};
const document = {createElement: () => { const c = {width: 0, height: 0, context: context(), getContext(kind, asked) { this.inMemory = !!asked?.willReadFrequently; return this.context; }}; canvases.push(c); return c; }};
const drawCityIcon = (g, x, y, r, color, outline, minor, capital) =>
  g.did.push({what: "icon", x, y, r, color, minor, capital, at: g.at, alpha: g.globalAlpha, blur: g.shadowBlur, away: g.shadowOffsetX});
let cx = context();
const major = (x = 100, r = 8, color = "#c03030", ctx = cx) => drawPlanetCityStamp(ctx, x, 80, r, color, "#ffe08a", false, true);
const minor = (alpha = .64, x = 100) => { cx.globalAlpha = alpha; const did = drawPlanetCityStamp(cx, x, 80, 4.5, "#8844aa", "#10151d", true, false), left = cx.globalAlpha; cx.globalAlpha = 1; return [did, left]; };
"""


def setup() -> str:
    source = (ASSETS / "app_setup.js").read_text(encoding="utf-8").replace("\r\n", "\n")

    def cut(begin: str, end: str) -> str:
        start = source.index(begin)
        return source[start:source.index(end, start)]
    return (cut("function canvasScale(context)", "// ---- The stage is measured a few times a second") +
            cut("function unitFlagFineness()", "// A square of `side` device pixels") +
            cut("const CITY_BADGE_SHEET_SIDE", "// ---- On a lean page a natural wonder is stamped from a sheet too"))


def said(steps: str, why: str = '""'):
    script = STAND_INS.replace("WHY", why) + setup() + steps
    return json.loads(subprocess.run([NODE, "-"], input=script, check=True, capture_output=True, text=True, encoding="utf-8").stdout)


@unittest.skipUnless(NODE, "needs node to run the page's code")
class EveryPageStampsItsCities(unittest.TestCase):
    def test_a_badge_is_painted_once_finer_than_the_page_and_stamped(self):
        for why in ('""', "undefined"):
            out = said("const answers = [major(100), major(140.4), major(180, 8.1)];"
                       "console.log(JSON.stringify({answers, side: canvases[0].width, made: canvases[0].context.did, page: cx.did, count: canvases.length}));", why)
            self.assertEqual([out["answers"], out["count"]], [[True] * 3, 1])
            glow, icon, ring = [d for d in out["made"] if d["what"] in ("icon", "ring")]
            scale = 1.25 * 1.8
            self.assertEqual(icon["at"][:4], [scale, 0, 0, scale])
            self.assertEqual([icon["x"], icon["y"], icon["r"], icon["blur"]], [0, 0, 8, 0])
            # The glow is as wide on the page as it was: a blur in device pixels, on a picture that comes out 1.8 times smaller.
            self.assertAlmostEqual(glow["blur"], 7 * 1.8)
            self.assertAlmostEqual(glow["x"] * scale + glow["away"], 0)
            self.assertGreater(glow["away"], out["side"])                   # the shape that casts it is off the sheet
            self.assertEqual([ring["path"][:3], ring["line"], ring["blur"]], [[0, 0, 11], 1.2, 0])
            # Nothing on the page but the stamps, each on its city.
            self.assertEqual([d["what"] for d in out["page"]], ["stamp"] * 3)
            box = out["page"][0]["box"]
            half = box[2] / 2
            self.assertGreaterEqual(half, (8 * 1.25 * 1.1 + 14) * 1.8)      # room for the glow
            for stamp, (x, r) in zip(out["page"], [(100, 8), (140.4, 8), (180, 8.1)], strict=True):
                sx, sy, sw, sh, dx, dy, dw, dh = stamp["box"]
                self.assertEqual([sx, sy, sw, sh], box[:4])
                self.assertAlmostEqual(dx + dw / 2, x)
                self.assertAlmostEqual(dy + dh / 2, 80)
                self.assertAlmostEqual(dw, 2 * half / scale * r / 8)
                self.assertAlmostEqual(dh, dw)

    def test_a_city_state_is_seen_through_a_shape_at_a_time(self):
        for why in ('""', '"memory"'):
            out = said("const first = minor(), again = minor(.64, 130), fainter = minor(.28), solid = minor(1);"
                       "console.log(JSON.stringify({first, again, fainter, solid, made: canvases[0].context.did.filter(d => d.what === 'icon'), page: cx.did}));", why)
            # The page's own alpha is put back.
            self.assertEqual([out["first"], out["again"], out["fainter"], out["solid"]], [[True, .64], [True, .64], [True, .28], [True, 1]])
            self.assertEqual([d["alpha"] for d in out["made"]], [.64, .28, 1])       # painted through, once for each
            self.assertEqual([d["alpha"] for d in out["page"]], [1] * 4)             # and not faded a second time
            self.assertEqual({d["blur"] for d in out["made"]}, {0})                  # a city-state has no glow

    def test_the_graphics_processor_is_told_the_same(self):
        out = said("const queued = []; globalThis.planetGpuOverlayQueueCityBadge = (sheet, picture, x, y, w, h, alpha) => { queued.push([sheet === cityBadgeSheet, x + w / 2, y + h / 2, alpha]); return true; };"
                   "minor(); major(150); console.log(JSON.stringify({queued, page: cx.did.length}));", '"memory"')
        self.assertEqual(out["page"], 0)
        self.assertEqual([[row[0], round(row[1], 6), round(row[2], 6), row[3]] for row in out["queued"]], [[True, 100, 80, 1], [True, 150, 80, 1]])

    def test_a_canvas_whose_scale_is_known_is_not_asked_for_it(self):
        # Each answer is an object of the browser's own, about a kilobyte left for it to clear up.
        steps = ("let asked = 0; const real = cx.getTransform; cx.getTransform = () => { asked++; return real(); };"
                 "for (const [x, r] of [[100, 8], [140.4, 8.1], [180, 10.3]]) for (const mini of [false, true]) mini"
                 " ? drawPlanetMiniCityStamp(cx, x, 80, r, '#c03030', '#ffe08a', false, true, true, SCALE) : drawPlanetCityStamp(cx, x, 80, r, '#c03030', '#ffe08a', false, true, SCALE);"
                 "console.log(JSON.stringify([asked, [cx, ...canvases.map(c => c.context)].map(g => g.did), [...cityBadgeSheet.places.keys(), ...cityMiniBadgeSheet.places.keys()]]));")
        known, asked = (said(steps.replace("SCALE", scale), '"memory"') for scale in ("1.25", "undefined"))
        self.assertEqual([known[0], asked[0]], [0, 6])
        self.assertEqual(known[1:], asked[1:])
        self.assertEqual(sum(d["what"] == "stamp" for d in known[1][0]), 6)

    def test_a_page_asked_to_be_full_paints_them(self):
        self.assertEqual(said("console.log(JSON.stringify([major(), minor()[0], canvases.length]));", '"full"'), [False, False, 0])

    def test_the_minimap_of_a_page_that_is_not_lean_paints_its_own(self):
        steps = "console.log(JSON.stringify([drawPlanetMiniCityStamp(cx, 9, 9, 2.4, '#c03030', '#fff', false, true), canvases.length]));"
        self.assertEqual(said(steps), [False, 0])
        self.assertEqual(said(steps, '"memory"'), [True, 1])

    def test_the_minimaps_badges_have_a_sheet_in_memory_as_it_is(self):
        # The minimap is painted in memory: a badge from a sheet on the graphics processor would be read back for it.
        out = said("const mini = context(), on = (ctx, color) => drawPlanetMiniCityStamp(ctx, 40, 50, 2.35, color, '#f8edca', false, true);"
                   "const first = [major(), on(mini, '#c03030'), on(mini, '#c03030'), on(mini, '#30c030'), major(140)];"
                   "const kinds = [...cityMiniBadgeSheet.places.keys()].map(k => k[0]); let n = 0; while (!cityMiniBadgeSheet.wiped && n < 9999) on(mini, '#' + n++);"
                   "console.log(JSON.stringify({first, kinds, inMemory: canvases.map(c => c.inMemory), from: [...new Set(mini.did.filter(d => d.what === 'stamp').map(d => d.canvas))],"
                   "page: cx.did.filter(d => d.what === 'stamp').map(d => d.canvas), left: cityBadgeSheet.places.size, rows: cityBadgeSheet.shelves.size, wiped: cityBadgeSheet.wiped,"
                   "same: canvases.indexOf(cityBadgeSheet.canvas) + ' ' + canvases.indexOf(cityMiniBadgeSheet.canvas)}))", '"slow"')
        self.assertEqual(out, {"first": [True] * 5, "kinds": ["m", "m"], "inMemory": [False, True], "from": [1], "page": [0, 0],
                               "left": 1, "rows": 1, "wiped": 0, "same": "0 1"})

    def test_a_lean_page_keeps_its_smaller_sheet_and_pictures(self):
        out = said("major(); console.log(JSON.stringify({side: canvases[0].width, made: canvases[0].context.did.filter(d => d.what === 'icon')}));", '"memory"')
        self.assertEqual(out["side"], 512)
        self.assertEqual([[d["at"][0], d["blur"]] for d in out["made"]], [[1.25, 7], [1.25, 0]])

    def test_a_page_found_slow_while_it_runs_makes_its_own_on_the_sheet_it_has(self):
        out = said("major(); window.CIVVIS_LEAN_FX = 'measured'; major(); major();"
                   "console.log(JSON.stringify({scales: canvases[0].context.did.filter(d => d.what === 'icon').map(d => d.at[0]), sides: canvases.map(c => c.width), said: cityBadgeSheet.side}));")
        self.assertEqual(out["scales"], [2.25, 2.25, 1.25, 1.25])
        self.assertEqual([out["sides"], out["said"]], [[1024], 1024])

    def test_a_world_s_badges_stand_on_the_sheet_together(self):
        # Twenty owners, capital or not, at the largest a globe draws them and two device pixels to one.
        out = said("const fine = context(2); let boxes = [];"
                   "for (let round = 0; round < 3; round++) for (let owner = 0; owner < 20; owner++) for (const capital of [false, true])"
                   " drawPlanetCityStamp(fine, 10, 10, 10.5, '#c' + owner, '#fff', false, capital);"
                   "boxes = fine.did.map(d => d.box.slice(0, 3)); const kinds = [...new Set(boxes.map(String))].map(b => b.split(',').map(Number));"
                   "console.log(JSON.stringify({wiped: cityBadgeSheet.wiped, kinds, side: cityBadgeSheet.side, painted: canvases[0].context.did.filter(d => d.what === 'icon').length}));")
        self.assertEqual([out["wiped"], len(out["kinds"]), out["painted"]], [0, 40, 80])
        for x, y, side in out["kinds"]:
            self.assertTrue(0 <= x <= out["side"] - side and 0 <= y <= out["side"] - side)
        taken = {(x, y) for x, y, _side in out["kinds"]}
        self.assertEqual(len(taken), 40)

    def test_a_badge_too_large_for_the_sheet_is_painted_and_a_full_sheet_begun_again(self):
        out = said("const big = major(100, 400), none = canvases.length; const answers = []; for (let i = 0; i < 60; i++) answers.push(major(100, 40, '#d' + i));"
                   "console.log(JSON.stringify({big, none, all: answers.every(Boolean), wiped: cityBadgeSheet.wiped,"
                   " clears: canvases[0].context.did.filter(d => d.what === 'clear').map(d => d.box)}));")
        self.assertEqual([out["big"], out["none"], out["all"]], [False, 0, True])
        self.assertGreaterEqual(out["wiped"], 1)
        self.assertEqual(out["clears"], [[0, 0, 1024, 1024]] * out["wiped"])

    def test_a_full_sheet_the_overlay_is_to_stamp_from_is_wiped_with_the_next_frame(self):
        out = said("let held = false; function planetGpuOverlayHolds(sheet) { return held && sheet === cityBadgeSheet; }"
                   "const told = [], ask = i => told.push([major(100, 60, '#0000' + (10 + i)), cityBadgeSheet.wiped]);"
                   "let room = 0; for (; room < 40 && !cityBadgeSheet.full; room++) { ask(room); held = true; }"
                   "ask(0); ask(room + 1); held = false; ask(0); held = true; ask(1);"
                   "console.log(JSON.stringify({told, room, full: cityBadgeSheet.full}));")
        fit = out["room"] - 1
        self.assertGreater(fit, 1)
        # All that fit; one that does not is painted by the page; one that is there is stamped; another is painted.
        self.assertEqual(out["told"], [[True, 0]] * fit + [[False, 0], [True, 0], [False, 0], [True, 1], [True, 1]])
        self.assertFalse(out["full"])

    def test_the_wonders_sheet_says_its_side(self):
        # `cityBadgeSheetPlace` and `wipeCityBadgeSheet` serve it too, and go by the sheet's own side.
        source = (ASSETS / "app_setup.js").read_text(encoding="utf-8")
        start = source.index("const wonderPictureSheet = {")
        self.assertIn("side: CITY_BADGE_SHEET_SIDE", source[start:source.index("\n", start)])


if __name__ == "__main__":
    unittest.main()
