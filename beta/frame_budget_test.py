#!/usr/bin/env python3
"""What a turning globe no longer does on every frame: the rules that keep it so, run as they ship.

Operator, 2026-11-28: "get www.civvis.ai running very smooth and fast. low
load times. smooth, consistent performance. clean and fast." Measured on the
exhibition that day (PR #6124, headless Chrome on an M4 Air at a Retina
window's pixel ratio, Max speed, turn ~100-130): 46 frames a second with one
frame in ten at 33 ms or worse, and the GPU process busy 86% of a core. Four
things the page did over and over for nothing:

  * every major city's icon on the globe cast a canvas shadow blur from each
    of its fills and strokes, two hundred blurs a frame on a forty-city world,
    nearly all of what the map's 2D ink cost the GPU process. The glow is now
    a cached sprite per owner and size ("A city's glow is drawn once");
  * a damaged unit's hit points were stroked as text 0.3-2.7 px tall, a
    smudge that was still 6% of the page's thread ("A health figure too small
    to read is not drawn");
  * the auto-frame's stage was measured eighteen times a frame, the first of
    them forcing a layout ("The stage is measured a few times a second");
  * the fitted map area resized both map canvases whenever the standings
    moved by a pixel or two ("A fitted map does not follow every pixel").

And `render` drew the chart without restarting the chart's own clock, so the
camera's chart painter drew it again within a tenth of a second.

Each `web/assets/app_setup.js` section is cut out of the script as it ships
and run in node on stand-ins for the browser, so what is checked is the
page's own code; the call sites in `app.js` are checked in its source.
"""

from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import unittest

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "web" / "assets"

GLOW = "// ---- A city's glow is drawn once, not on every frame"
HEALTH = "// ---- A health figure too small to read is not drawn"
STAGE = "// ---- The stage is measured a few times a second, not eighteen times a frame"
MAP_AREA = "// ---- A fitted map does not follow every pixel the standings move"
AFTER = "// ---- A finished move is let go of, drawn or not"


def cut(script: str, begin: str, end: str) -> str:
    text = (ASSETS / script).read_text(encoding="utf-8")
    start = text.index(begin)
    return text[start:text.index(end, start)]


def function(script: str, name: str) -> str:
    text = (ASSETS / script).read_text(encoding="utf-8")
    start = text.index(f"function {name}(")
    return text[start:text.index("\n}\n", start)]


def node(script: str):
    out = subprocess.run(["node", "-e", script], check=True, capture_output=True, text=True).stdout
    return json.loads(out)


GLOW_STAND_INS = """
const made = [], stamped = [], icons = [];
function stub(canvas) {
  const g = {canvas, transform: null, shadowColor: null, shadowBlur: 0, shadowOffsetX: 0,
             setTransform(a, b, c, d, e, f) { this.transform = [a, b, c, d, e, f]; },
             getTransform() { return {a: this.scale, b: 0}; },
             drawImage(image, x, y, w, h) { stamped.push({image: made.indexOf(image), x, y, w, h}); }};
  return g;
}
const document = {createElement(kind) { const c = {kind, width: 0, height: 0}; c.context = stub(c);
                                       c.getContext = () => c.context; made.push(c); return c; }};
function drawCityIcon(g, x, y, r, fill, outline, cityState, capital) {
  icons.push({x, y, r, fill, outline, cityState, capital, transform: g.transform,
              blur: g.shadowBlur, color: g.shadowColor, offset: g.shadowOffsetX,
              width: g.canvas.width});
}
const screen = stub(null);
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class CityGlow(unittest.TestCase):
    def run_glow(self, steps: str):
        return node(GLOW_STAND_INS + cut("app_setup.js", GLOW, HEALTH) + "\n" + steps +
                    "\nconsole.log(JSON.stringify({made: made.length, kept: cityGlowSprites.size,"
                    " stamped, icons}));\n")

    def test_one_owner_at_one_size_is_drawn_once_and_stamped_every_time(self):
        out = self.run_glow("screen.scale = 2;"
                            " for (let i = 0; i < 40; i++)"
                            "   drawCityIconGlow(screen, 100 + i, 50, 8.25, '#c03030', '#ffe08a', false);")
        self.assertEqual(out["made"], 1)
        self.assertEqual(len(out["icons"]), 1)
        self.assertEqual(len(out["stamped"]), 40)

    def test_the_sprite_holds_the_shadows_alone_at_the_old_blur(self):
        out = self.run_glow("screen.scale = 2; drawCityIconGlow(screen, 100, 50, 8.25, '#c03030', '#ffe08a', true);")
        icon = out["icons"][0]
        # The same blur, in the same device pixels, in the owner's colour.
        self.assertEqual((icon["blur"], icon["color"]), (7, "#c03030"))
        self.assertEqual(icon["transform"], [2, 0, 0, 2, 0, 0])
        self.assertEqual((icon["fill"], icon["outline"], icon["cityState"], icon["capital"]),
                         ("#c03030", "#ffe08a", False, True))
        # The icon itself stands well off the sprite; its shadow lands on the
        # sprite's centre.
        half = icon["width"] / 2
        self.assertLess((icon["x"] + icon["r"] * 1.1) * 2, 0)
        self.assertAlmostEqual(icon["x"] * 2 + icon["offset"], half)
        self.assertAlmostEqual(icon["y"] * 2, half)

    def test_the_stamp_is_centred_on_the_city_and_sized_to_its_radius(self):
        out = self.run_glow("screen.scale = 2;"
                            " drawCityIconGlow(screen, 100, 50, 8.25, '#c03030', '#ffe08a', false);"
                            " drawCityIconGlow(screen, 100, 50, 8.3, '#c03030', '#ffe08a', false);")
        first, second = out["stamped"]
        for stamp in (first, second):
            self.assertAlmostEqual(stamp["x"] + stamp["w"] / 2, 100)
            self.assertAlmostEqual(stamp["y"] + stamp["h"] / 2, 50)
        # 8.25 and 8.3 share a half-device-pixel bucket (16.5) and one sprite;
        # the stamp still follows the radius it was asked for.
        self.assertEqual(out["made"], 1)
        self.assertAlmostEqual(second["w"] / first["w"], 8.3 / 8.25)

    def test_the_cache_keeps_a_bounded_number(self):
        out = self.run_glow("screen.scale = 1;"
                            " for (let i = 0; i < 200; i++)"
                            "   drawCityIconGlow(screen, 10, 10, 6 + (i % 7), `#${(i * 997 % 4096).toString(16).padStart(3, '0')}`,"
                            "                    '#fff', i % 2 === 0);")
        limit = int(cut("app_setup.js", GLOW, HEALTH).split("CITY_GLOW_SPRITE_LIMIT = ")[1].split(";")[0])
        self.assertLessEqual(out["kept"], limit)
        self.assertEqual(out["made"], 200)

    def test_the_globe_draws_its_cities_without_a_shadow(self):
        frame = function("app.js", "drawPlanetMap")
        cities = frame[frame.index("for (const city of state.cities)"):frame.index("const visibleUnits")]
        self.assertNotIn("shadowBlur", cities)
        self.assertLess(cities.index("drawCityIconGlow(cx, cell.center.x, cell.center.y, r, bannerColor,"),
                        cities.index("drawCityIcon(cx, cell.center.x, cell.center.y, r, bannerColor,"))
        self.assertIn("if (!cityState) drawCityIconGlow(", cities)


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class HealthFigure(unittest.TestCase):
    def legible(self, scale: float, size: float) -> bool:
        return node(cut("app_setup.js", HEALTH, STAGE) +
                    f"\nconst g = {{getTransform: () => ({{a: {scale}, b: 0}})}};"
                    f"\nconsole.log(JSON.stringify(healthFigureLegible(g, {size})));\n")

    def test_a_figure_is_drawn_from_six_device_pixels(self):
        self.assertFalse(self.legible(1, 5.9))
        self.assertTrue(self.legible(1, 6))
        self.assertFalse(self.legible(2, 2.9))
        self.assertTrue(self.legible(2, 3))
        # The exhibition's own zoom drew them at 0.3-2.7 px.
        self.assertFalse(self.legible(1, 2.7))

    def test_the_bar_is_drawn_whatever_and_only_the_figure_waits(self):
        renderer = function("app.js", "drawStrategicUnitHealth")
        gate = renderer.index("if (healthFigureLegible(cx, bh * .76)) {")
        self.assertLess(renderer.index("cx.roundRect(x - bw / 2, by, bw * frac, bh, bh * .45);"), gate)
        self.assertLess(gate, renderer.index("cx.strokeText(String(health), x, by + bh / 2);"))
        self.assertLess(gate, renderer.index("cx.fillText(String(health), x, by + bh / 2); }"))
        self.assertLess(renderer.index("cx.fillText(String(health), x, by + bh / 2); }"),
                        renderer.index("if (frac <= 0.25)"))


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class Stage(unittest.TestCase):
    def measured(self, steps: str):
        stand_in = (
            "let clock = 0;\n"
            "const performance = {now: () => clock};\n"
            "let MAPW = 958, MAPH = 535;\n"
            "let mapAreaInsets = {left: 0, top: 213, right: 223.1875, bottom: 65};\n"
            "const livepause = {hidden: false};\n"
            "const document = {getElementById: id => id === 'livepause' ? livepause : null};\n"
            "let measures = 0;\n"
            "let observedFrameRect = function () { measures++; return {left: 40, right: MAPW - 28, top: 28, bottom: MAPH - 72}; };\n"
            "const seen = [];\n"
            "const ask = () => { observedFrameRect(); seen.push(measures); };\n"
        )
        return node(stand_in + cut("app_setup.js", STAGE, MAP_AREA) + "\n" + steps +
                    "\nconsole.log(JSON.stringify(seen));\n")

    def test_a_frame_measures_once_however_often_it_asks(self):
        self.assertEqual(self.measured("for (let i = 0; i < 18; i++) ask();"), [1] * 18)

    def test_the_stage_is_measured_again_after_a_quarter_second(self):
        self.assertEqual(self.measured("ask(); clock = 200; ask(); clock = 251; ask(); ask();"), [1, 1, 2, 2])

    def test_a_moved_map_area_or_live_box_is_measured_at_once(self):
        steps = ("ask(); MAPH = 537; ask(); mapAreaInsets = {...mapAreaInsets, top: 211}; ask();"
                 " livepause.hidden = true; ask(); ask();")
        self.assertEqual(self.measured(steps), [1, 2, 3, 4, 4])

    def test_a_caller_cannot_change_the_kept_answer(self):
        steps = ("const a = observedFrameRect(); a.left = 999; const b = observedFrameRect();"
                 " seen.push(b.left);")
        self.assertEqual(self.measured(steps), [40])


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class FittedMapTop(unittest.TestCase):
    def tops(self, steps: str):
        stand_in = (
            "const MAP_AREA = {auto: true};\n"
            "let size = {width: 958, height: 750};\n"
            "function mapAreaSize() { return size; }\n"
            "let state = {seed: 7};\n"
            "let standings = 223;\n"
            "let wantedMapAreaInsets = function () { return {left: 0, top: standings, right: 223, bottom: 65}; };\n"
            "const seen = [];\n"
            "const at = top => { standings = top; seen.push(wantedMapAreaInsets().top); };\n"
        )
        return node(stand_in + cut("app_setup.js", MAP_AREA, AFTER) + "\n" + steps +
                    "\nconsole.log(JSON.stringify(seen));\n")

    def test_the_map_follows_the_standings_down_at_once_and_not_back_up_a_few_pixels(self):
        # The heights the standings took over one exhibition world.
        self.assertEqual(self.tops("at(223); at(219); at(213); at(211); at(213); at(230); at(212);"),
                         [223, 223, 223, 223, 223, 230, 230])

    def test_a_big_change_a_new_world_a_resize_or_a_hand_set_area_fits_afresh(self):
        self.assertEqual(self.tops("at(223); at(198);"), [223, 198])
        self.assertEqual(self.tops("at(223); state = {seed: 8}; at(211);"), [223, 211])
        self.assertEqual(self.tops("at(223); size = {width: 900, height: 750}; at(211);"), [223, 211])
        self.assertEqual(self.tops("at(223); MAP_AREA.auto = false; at(211); MAP_AREA.auto = true; at(205);"),
                         [223, 211, 205])


class ChartClock(unittest.TestCase):
    def test_a_turn_s_chart_restarts_the_chart_painter_s_clock(self):
        render = function("app.js", "render")
        painted = render.index("draw(); drawSide(newWorld); drawMini(); drawPlayerHud();")
        clock = render.index("lastMiniDraw = lastIdleDraw = performance.now();")
        self.assertLess(painted, clock)


if __name__ == "__main__":
    unittest.main()
