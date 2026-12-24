#!/usr/bin/env python3
"""A city nameplate's glow is blurred once and stamped after that.

A page that is not lean has a soft glow of the owner's colour round each major
city's plate: a blurred shadow under its fill and another under its outline.
Blurred on every frame, sixteen plates took the graphics process of a 4 GB
laptop 8 to 14 ms a frame ("A nameplate's glow is blurred once" in
docs/VIEWER_SMOOTHNESS.md). `cityPlateGlow` (app_setup.js) keeps the two on a
small canvas and `drawCityNameplate` (app.js) stamps them where the shadows
fell. These run both in node, on a canvas that notes what it is asked.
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
const canvases = [];
const context = (label) => {
  const did = [], state = {shadowBlur: 0, shadowColor: "", shadowOffsetX: 0, lineWidth: 1, fillStyle: "", strokeStyle: "", at: [1, 0, 0, 1, 0, 0]};
  let path = null;
  const inked = (what) => did.push({what, path, at: state.at, blur: state.shadowBlur, tint: state.shadowColor, away: state.shadowOffsetX,
                                    line: state.lineWidth, fill: state.fillStyle, stroke: state.strokeStyle});
  return {label, did, page: PAGE, globalAlpha: 1, font: "", textAlign: "", textBaseline: "",
    save() { did.push({what: "save"}); }, restore() { did.push({what: "restore"}); state.at = [1, 0, 0, 1, 0, 0]; },
    beginPath() { path = null; }, rect(...box) { path = box; }, roundRect(...box) { path = box; }, arc(...a) { path = a; },
    clip() { did.push({what: "clip", path, at: state.at}); }, fill() { inked("fill"); }, stroke() { inked("stroke"); },
    fillRect() {}, fillText(text) { did.push({what: "text", text: String(text), blur: state.shadowBlur}); }, strokeText() {},
    setTransform(...m) { state.at = m; }, measureText: s => ({width: s.length * 7}),
    getTransform: () => ({a: PAGE[0], b: PAGE[1], c: PAGE[2], d: PAGE[3], e: 0, f: 0}),
    drawImage(canvas, ...box) { did.push({what: "stamp", canvas: canvases.indexOf(canvas), box}); },
    get shadowBlur() { return state.shadowBlur; }, set shadowBlur(v) { state.shadowBlur = v; },
    get shadowColor() { return state.shadowColor; }, set shadowColor(v) { state.shadowColor = v; },
    get shadowOffsetX() { return state.shadowOffsetX; }, set shadowOffsetX(v) { state.shadowOffsetX = v; },
    get lineWidth() { return state.lineWidth; }, set lineWidth(v) { state.lineWidth = v; },
    get fillStyle() { return state.fillStyle; }, set fillStyle(v) { state.fillStyle = v; },
    get strokeStyle() { return state.strokeStyle; }, set strokeStyle(v) { state.strokeStyle = v; }};
};
let PAGE = [1.25, 0, 0, 1.25];
const document = {createElement: () => { const c = {width: 0, height: 0, context: context("glow"), getContext() { return this.context; }}; canvases.push(c); return c; }};
const at = (a, d = a, b = 0, c = 0) => ({a, b, c, d});
"""


def text(name: str) -> str:
    return (ASSETS / name).read_text(encoding="utf-8").replace("\r\n", "\n")


def glow() -> str:
    setup = text("app_setup.js")
    side = setup[setup.index("const CITY_PLATE_SCALE_STEP = "):]
    start = setup.index("const CITY_PLATE_GLOW_BLUR = ")
    return side[:side.index("\n") + 1] + setup[start:setup.index("// ── cached stroked city text sprites", start)]


def nameplate() -> str:
    app = text("app.js")
    start = app.index("function drawCityNameplate(")
    return app[start:app.index("\n}\n", start) + 3]


def node(script: str):
    return json.loads(subprocess.run([NODE, "-"], input=STAND_INS + script, check=True, capture_output=True, text=True, encoding="utf-8").stdout)


@unittest.skipUnless(NODE, "needs node to run the page's code")
class AGlowIsBlurredOnce(unittest.TestCase):
    def test_a_glow_holds_the_two_shadows_and_none_of_the_plate(self):
        said = node(glow() + "const g = cityPlateGlow(100, 21, '#d44', at(1.25));"
                    "console.log(JSON.stringify({w: g.w, h: g.h, room: g.room, sx: g.sx, sy: g.sy,"
                    " canvas: [g.canvas.width, g.canvas.height], did: g.canvas.context.did}));")
        w, h, room, sx, sy = (said[k] for k in ("w", "h", "room", "sx", "sy"))
        self.assertEqual(said["canvas"], [w, h * 2])
        self.assertAlmostEqual(sx / 1.25, 1, delta=0.03)
        self.assertEqual(sx, sy)
        drawn = [d for d in said["did"] if d["what"] in ("fill", "stroke")]
        self.assertEqual([d["what"] for d in drawn], ["fill", "stroke"])     # as the page casts them: the fill's, then the outline's
        clips = [d for d in said["did"] if d["what"] == "clip"]
        self.assertEqual([c["path"] for c in clips], [[0, 0, w, h], [0, h, w, h]])   # neither runs into the other's half
        self.assertEqual([c["at"] for c in clips], [[1, 0, 0, 1, 0, 0]] * 2)
        for part, ink in enumerate(drawn):
            self.assertEqual(ink["path"], [0, 0, 100, 21, 10.5])             # the plate's own shape
            self.assertEqual([ink["blur"], ink["tint"], ink["line"]], [7, "#d44", 2.5])
            a, b, c, d, e, f = ink["at"]
            self.assertEqual([a, b, c, d], [sx, 0, 0, sy])
            # The shape is off the canvas, its shadow inside with room for the blur on every side.
            self.assertLess(e + 100 * sx + 2 * sx, 0)
            self.assertAlmostEqual(e + ink["away"], room)
            self.assertAlmostEqual(f, room + part * h)
        # Half the outline and three sigmas of blur (a sigma is half of `shadowBlur`).
        self.assertGreaterEqual(room, 1.25 * sx + 3 * 3.5)
        self.assertGreaterEqual(w, 100 * sx + room * 2)
        self.assertGreaterEqual(h, 21 * sy + room * 2)

    def test_a_stamp_puts_the_glow_s_plate_on_the_page_s(self):
        said = node(glow() + "const out = [], ctx = context('page');"
                    "for (const [a, d] of [[1.25, 1.25], [1.31, 1.31], [2.5, 1.7], [.6, .6]]) for (const width of [100, 100.4, 62]) {"
                    " const g = cityPlateGlow(width, 21, '#d44', at(a, d)); ctx.did.length = 0;"
                    " for (const part of [0, 1]) stampCityPlateGlow(ctx, g, part, 40.3, 50.7, width);"
                    " out.push({a, d, width, w: g.w, h: g.h, room: g.room, made: g.width, sx: g.sx, sy: g.sy, stamps: ctx.did.map(s => s.box)}); }"
                    "console.log(JSON.stringify(out));")
        self.assertEqual(len(said), 12)
        for row in said:
            for part, (sx, sy, sw, sh, x, y, w, h) in enumerate(row["stamps"]):
                self.assertEqual([sx, sy, sw, sh], [0, part * row["h"], row["w"], row["h"]])
                across, down = w / sw, h / sh
                self.assertAlmostEqual(x + row["room"] * across, 40.3)
                self.assertAlmostEqual(y + row["room"] * down, 50.7)
                self.assertAlmostEqual(row["made"] * row["sx"] * across, row["width"])
                self.assertAlmostEqual(21 * row["sy"] * down, 21)
                # Stretched by a step's half at most, and half a pixel of width: the blur stays seven of the screen's own.
                self.assertAlmostEqual(across * row["a"], 1, delta=0.04)
                self.assertAlmostEqual(down * row["d"], 1, delta=0.031)

    def test_a_turning_globe_and_a_moving_map_make_no_new_glow(self):
        said = node(glow() + "const count = () => canvases.length, seen = [];"
                    "for (let i = 0; i < 50; i++) cityPlateGlow(100 + i * .004, 21, '#d44', at(1.25)); seen.push(count());"
                    "cityPlateGlow(120, 21, '#d44', at(1.25)); seen.push(count());"      # another name's width
                    "cityPlateGlow(100, 21, '#4d4', at(1.25)); seen.push(count());"      # another owner
                    "cityPlateGlow(100, 16, '#d44', at(1.25)); seen.push(count());"      # another height
                    "cityPlateGlow(100, 21, '#d44', at(2.5)); seen.push(count());"       # another size on the screen
                    "cityPlateGlow(100, 21, '#d44', at(1.25, .9)); seen.push(count());"  # a map leaned back
                    "cityPlateGlow(100, 21, '#d44', at(1.25)); seen.push(count());"      # and the first again
                    "const before = count(); for (let a = 1; a <= 4; a *= 1.002) cityPlateGlow(100, 21, '#d44', at(a));"
                    "console.log(JSON.stringify({seen, zoom: count() - before}));")
        self.assertEqual(said["seen"], [1, 2, 3, 4, 5, 6, 6])
        self.assertLessEqual(said["zoom"], 25)     # 700 frames of a fourfold zoom

    def test_a_map_turned_under_its_camera_is_left_to_the_page(self):
        said = node(glow() + "const none = [at(1, 1, .2, -.2), at(1, 1, .01), at(1, 1, 0, .01), at(-1), at(1, -1), at(0), at(400)]"
                    ".map(m => cityPlateGlow(100, 21, '#d44', m));"
                    "console.log(JSON.stringify({none, canvases: canvases.length, kept: cityPlateGlows.size}));")
        self.assertEqual(said, {"none": [None] * 7, "canvases": 0, "kept": 0})

    def test_the_glows_kept_are_the_latest_used(self):
        said = node(glow() + "for (let i = 0; i < 500; i++) { cityPlateGlow(60, 21, '#aaa', at(1)); cityPlateGlow(100 + i, 21, '#d44', at(1)); }"
                    "const made = canvases.length; cityPlateGlow(60, 21, '#aaa', at(1)); cityPlateGlow(599, 21, '#d44', at(1)); const held = canvases.length - made;"
                    "cityPlateGlow(100, 21, '#d44', at(1));"
                    "console.log(JSON.stringify({made, held, again: canvases.length - made, kept: cityPlateGlows.size, most: CITY_PLATE_GLOWS_KEPT}));")
        self.assertEqual([said["made"], said["held"], said["again"]], [501, 0, 1])
        self.assertEqual(said["kept"], said["most"])
        self.assertGreaterEqual(said["most"], 128)     # every major city of a large world, on the flat map at once


NAMEPLATE = """
const DPR = 1.25, SPEC = true, CITY_NAMEPLATE_WIDTHS = new Map(), cityPlateBoxes = [];
let lean = false; const leanEffects = () => lean;
const state = {players: [{is_minor: false}, {is_minor: true}]};
const cityBannerColor = () => "#d44", pcol2 = () => "#fff", shade = c => "dark " + c, cityNameInk = (_, d) => d, cityGovernor = () => null;
const cx = context("page");
const plate = (owner = 0, x = 100) => { cx.did.length = 0; drawCityNameplate({id: 1, owner, name: "Rome", pop: 5, hp: 200}, x, 100, 20);
  return cx.did.filter(d => ["stamp", "fill", "stroke", "text"].includes(d.what)); };
"""


@unittest.skipUnless(NODE, "needs node to run the page's code")
class ANameplateIsStampedWithIt(unittest.TestCase):
    def test_the_fill_s_glow_is_under_it_and_the_outline_s_over_it(self):
        said = node(glow() + NAMEPLATE + nameplate() + "plate(); const did = plate(0, 107.3);"
                    "console.log(JSON.stringify({did, canvases: canvases.length, after: cx.shadowBlur}));")
        self.assertEqual([d["what"] for d in said["did"][:4]], ["stamp", "fill", "stamp", "stroke"])
        under, fill, over, outline = said["did"][:4]
        self.assertEqual([under["box"][1], over["box"][1] > 0], [0, True])
        self.assertEqual(under["box"][4:], over["box"][4:])
        self.assertEqual([fill["fill"], fill["path"]], ["dark #d44", outline["path"]])
        self.assertEqual(outline["stroke"], "#fff")
        # Nothing on the page is blurred, and the second frame made no glow of its own.
        self.assertEqual({d["blur"] for d in said["did"] if "blur" in d}, {0})
        self.assertEqual([said["canvases"], said["after"]], [1, 0])
        # The letters are still written on the page.
        self.assertEqual([d["text"] for d in said["did"] if d["what"] == "text"], ["5", "ROME"])

    def test_a_plate_with_no_glow_to_stamp_is_blurred_as_it_was(self):
        for without in (glow() + "PAGE = [1, .2, -.2, 1];", "const cityPlateGlow = undefined;"):
            said = node(without + NAMEPLATE + nameplate() + "console.log(JSON.stringify({did: plate(), after: cx.shadowBlur}));")
            inked = [(d["what"], d["blur"]) for d in said["did"]]
            self.assertEqual(inked[:3], [("fill", 7), ("stroke", 7), ("stroke", 0)])
            self.assertEqual({blur for _what, blur in inked[2:]}, {0})
            self.assertEqual([said["did"][0]["tint"], said["after"]], ["#d44", 0])

    def test_a_lean_page_and_a_city_state_have_none(self):
        said = node(glow() + NAMEPLATE + nameplate() + "const state1 = plate(1); lean = true; const leaned = plate(0);"
                    "console.log(JSON.stringify({did: [...state1, ...leaned].map(d => [d.what, d.blur || 0]), canvases: canvases.length}));")
        self.assertEqual(said["canvases"], 0)
        self.assertNotIn("stamp", [what for what, _blur in said["did"]])
        self.assertEqual({blur for _what, blur in said["did"]}, {0})


if __name__ == "__main__":
    unittest.main()
