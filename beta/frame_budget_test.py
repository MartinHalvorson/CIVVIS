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
import re
import shutil
import subprocess
import unittest

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "web" / "assets"

GLOW = "// ---- A city's glow is drawn once, not on every frame"
HEALTH = "// ---- A health figure too small to read is not drawn"
CANVAS_SCALE = "function canvasScale(context)"
STAGE = "// ---- The stage is measured a few times a second, not eighteen times a frame"
MAP_AREA = "// ---- A fitted map does not follow every pixel the standings move"
TEXT_RULES = "// ---- The text fitter asks each panel only for the rules that can be in it"
SHUT = "// ---- Text in a shut section is fitted when the section opens, not while it is shut"
BIAS = "// ---- The standings' identity bias is read once per band, not once per frame"
TAILS = "// ---- A movement tail reuses its colours' gradient instead of making two a frame"
GAUGE = "// ---- The turn gauge steps when turns come faster than it can glide"
LOOKUPS = "// ---- Two per-turn questions answered from what the turn already has"
ROADS = "// ---- A road's last priced estimate holds for a few turns"
REVEAL = "// ---- The exhibition's stage appears once its first world is in place"
AFTER = "// ---- A finished move is let go of, drawn or not"
MINI_CORNERS = "// ---- The minimap projects each corner of the planet once a redraw"
SHED = "// ---- A page that cannot hold its frame rate sheds what the reader barely sees"
CITY_BADGE = "// ---- On a lean page a city's badge is stamped from one sheet"
WONDER_PICTURES = "// ---- On a lean page a natural wonder is stamped from a sheet too"
ACTIVE_TAILS = "// ---- Active movement tails resolve their planet cells once per turn"
LEAN_HEALTH_WONDERS = "// ---- Lean small health bars and cached natural-wonder perimeters"
FLAT_BATCHING = "// ---- Flat map, flat minimap, and flat movement-tail batching"
DEFERRED_INIT = "// ── deferred cross-file init"


def cut(script: str, begin: str, end: str) -> str:
    text = (ASSETS / script).read_text(encoding="utf-8")
    start = text.index(begin)
    return text[start:text.index(end, start)]


def function(script: str, name: str) -> str:
    text = (ASSETS / script).read_text(encoding="utf-8")
    start = text.index(f"function {name}(")
    return text[start:text.index("\n}\n", start)]


def lined_up_lists() -> str:
    """What the page's caches ask of this turn's tiles and sight against the last's."""
    text = (ASSETS / "app_palette.js").read_text(encoding="utf-8")
    return text[text.index("function sameTilePosition("):text.index("function nextTileIndex(")]


def node(script: str):
    out = subprocess.run(["node", "-"], input=script, check=True, capture_output=True, text=True, encoding="utf-8").stdout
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

    def test_a_canvas_whose_scale_is_known_is_not_asked_for_it(self):
        out = node(cut("app_setup.js", HEALTH, STAGE) +
                   "\nconst g = {getTransform() { throw new Error('asked'); }};"
                   "\nconsole.log(JSON.stringify([[1, 5.9], [1, 6], [2, 2.9], [2, 3]].map(([scale, size]) => healthFigureLegible(g, size, scale))));\n")
        self.assertEqual(out, [False, True, False, True])

    def test_the_globe_and_the_minimaps_hand_on_the_scale_they_set(self):
        # Each paints at DPR: set outright at its start, and nothing after it but a
        # chart's tilt (heights only) and a turn, neither of which `canvasScale` sees.
        for name, g, ends, calls in (("drawPlanetMap", "cx", ", DPR)", ("drawPlanetCityStamp(", "healthFigureLegible(", "drawStrategicUnitHealth(")),
                               ("drawPlanetMini", "mx2", ", true, DPR)", ("drawPlanetMiniCityStamp(",)), ("drawMini", "mx2", ", false, DPR)", ("drawPlanetMiniCityStamp(",))):
            body = function("app.js", name)
            for call in calls:
                self.assertEqual(body.count(call), 1, (name, call))
                at = body.index(call)
                depth, end = 1, at + len(call)
                while depth:
                    depth += {"(": 1, ")": -1}.get(body[end], 0)
                    end += 1
                self.assertTrue(body[at:end].endswith(ends), body[at:end])
                sets = [line for line in body[:at].splitlines() if f"{g}.setTransform(" in line]
                self.assertIn(f"{g}.setTransform(DPR, 0, 0, DPR, 0, 0);", sets[-1])
            self.assertNotIn(f"{g}.scale(", body)
            self.assertNotIn(f"{g}.transform(", body)
        self.assertEqual([line.strip() for line in function("app.js", "applyPlanetGroundTilt").splitlines() if ".scale(" in line], ["cx.scale(1, projection);"])

    def test_a_bar_hands_its_scale_on_to_the_painter_of_figures(self):
        out = node("const told = [], cx = {getTransform() { throw new Error('asked'); }}, leanEffects = () => true, planetGpuOverlayActive = () => false;\n"
                   "let drawStrategicUnitHealth = (...a) => told.push(a.at(-1));\n" + cut("app_setup.js", HEALTH, STAGE) + cut("app_setup.js", LEAN_HEALTH_WONDERS, "  let wonderEdgeCache = null;") + "}\n"
                   "drawStrategicUnitHealth(0, 0, 9, 50, 0, null, 3); drawStrategicUnitHealth(0, 0, 20, 50, 0, null, 1.25); drawStrategicUnitHealth(0, 0, 9, NaN, 0, null, 2);\n"
                   "console.log(JSON.stringify(told));\n")
        self.assertEqual(out, [3, 1.25, 2])

    def test_the_bar_is_drawn_whatever_and_only_the_figure_waits(self):
        renderer = function("app.js", "drawStrategicUnitHealth")
        gate = renderer.index("if (healthFigureLegible(cx, bh * .76, scale)) {")
        self.assertLess(renderer.index("cx.roundRect(x - bw / 2, by, bw * frac, bh, bh * .45);"), gate)
        self.assertLess(gate, renderer.index("cx.strokeText(String(health), x, by + bh / 2);"))
        self.assertLess(gate, renderer.index("cx.fillText(String(health), x, by + bh / 2);\n    cx.restore(); }"))
        self.assertLess(renderer.index("cx.fillText(String(health), x, by + bh / 2);\n    cx.restore(); }"),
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
        return node(stand_in + cut("app_setup.js", MAP_AREA, TEXT_RULES) + "\n" + steps +
                    "\nconsole.log(JSON.stringify(seen));\n")

    def test_the_map_follows_the_standings_down_at_once_and_not_back_up_a_few_pixels(self):
        # The heights the standings took over one exhibition world.
        self.assertEqual(self.tops("at(223); at(219); at(213); at(211); at(213); at(230); at(212);"),
                         [223, 223, 223, 223, 223, 230, 230])

    def test_the_standings_can_grow_over_the_map_by_a_few_pixels_without_a_refit(self):
        # A first visit's turn plate refits a pixel taller on the second paint
        # (229 -> 230), which resized the GPU globe's canvas mid-boot.
        self.assertEqual(self.tops("at(229); at(230); at(233); at(212); at(234);"),
                         [229, 229, 229, 229, 234])
        self.assertEqual(self.tops("at(229); at(231); at(205);"), [229, 229, 229])

    def test_a_big_change_a_new_world_a_resize_or_a_hand_set_area_fits_afresh(self):
        self.assertEqual(self.tops("at(223); at(198);"), [223, 198])
        self.assertEqual(self.tops("at(223); state = {seed: 8}; at(211);"), [223, 211])
        self.assertEqual(self.tops("at(223); size = {width: 900, height: 750}; at(211);"), [223, 211])
        self.assertEqual(self.tops("at(223); MAP_AREA.auto = false; at(211); MAP_AREA.auto = true; at(205);"),
                         [223, 211, 205])


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class TextFitterRules(unittest.TestCase):
    """The fitter's targets for a panel, with the anchored-elsewhere rules skipped, against the full ask."""

    STAND_IN = r"""
    class El {
      constructor(id, cls) { this.id = id || ""; this.cls = cls || ""; this.kids = []; this.parent = null; }
      add(child) { child.parent = this; this.kids.push(child); return child; }
      contains(other) { for (let at = other; at; at = at.parent) if (at === this) return true; return false; }
      all() { return this.kids.flatMap(kid => [kid, ...kid.all()]); }
      matches(selector) { return selector.split(",").some(part => match(this, part.trim())); }
      querySelectorAll(selector) { asked.push([this.id || this.cls, selector]);
                                   return this.all().filter(el => el.matches(selector)); }
    }
    // Enough of a selector engine for "#id .cls", "#id", ".cls" and ".a .b".
    function match(el, part) {
      const words = part.split(/\s+/), last = words.pop();
      const here = w => (w.startsWith("#") ? el.id === w.slice(1).split(/[:\[]/)[0] : el.cls === w.slice(1));
      if (!(last.startsWith("#") ? el.id === last.slice(1) : el.cls === last.slice(1))) return false;
      if (!words.length) return true;
      const want = words[0];
      for (let at = el.parent; at; at = at.parent)
        if (want.startsWith("#") ? at.id === want.slice(1).split(/[:\[]/)[0] : at.cls === want.slice(1)) return true;
      return false;
    }
    const asked = [];
    const page = new El("page");
    const side = page.add(new El("side")), hud = page.add(new El("playerhud")), tracker = page.add(new El("victoryhud"));
    side.add(new El("", "tagline")); side.add(new El("specpause"));
    hud.add(new El("", "row")).add(new El("", "civ")); hud.add(new El("", "civ"));
    const dossier = side.add(new El("", "dossier-window")); dossier.add(new El("", "civ"));
    tracker.add(new El("", "heading"));
    const document = {getElementById: id => [page, ...page.all()].find(el => el.id === id) || null};
    const RESPONSIVE_TEXT_RULES = [
      {selector: "#side .tagline"}, {selector: "#specpause"}, {selector: "#playerhud .civ"},
      {selector: "#victoryhud .heading"}, {selector: ".dossier-window .civ"}, {selector: ".civ"},
      {selector: "#pediahead .civ, #treetitle"}, {selector: "#playerhud .civ:not(.a, .b)"},
    ];
    const names = targets => [...targets].map(([el, rule]) => `${el.id || el.cls}@${rule.selector}`).sort();
    let responsiveTextTargets = function (root) {
      const targets = new Map();
      for (const rule of RESPONSIVE_TEXT_RULES) {
        if (root.matches?.(rule.selector)) targets.set(root, rule);
        for (const element of root.querySelectorAll(rule.selector)) targets.set(element, rule);
      }
      return targets;
    };
    const full = {};
    for (const root of [side, hud, tracker, dossier]) full[root.id || root.cls] = names(responsiveTextTargets(root));
    asked.length = 0;
    """

    def run_rules(self):
        return node(self.STAND_IN + cut("app_setup.js", TEXT_RULES, SHUT) +
                    "\nconst kept = {}, queried = {};"
                    "\nfor (const root of [side, hud, tracker, dossier]) {"
                    "\n  const name = root.id || root.cls; asked.length = 0;"
                    "\n  kept[name] = names(responsiveTextTargets(root)); queried[name] = asked.map(a => a[1]);"
                    "\n}"
                    "\nconsole.log(JSON.stringify({full, kept, queried}));\n")

    def test_every_panel_gets_exactly_the_targets_it_got_before(self):
        out = self.run_rules()
        self.assertEqual(out["kept"], out["full"])
        # Not vacuous: the anchored rules still find their own panel's cells.
        self.assertIn("tagline@#side .tagline", out["kept"]["side"])
        self.assertIn("specpause@#specpause", out["kept"]["side"])
        self.assertIn("heading@#victoryhud .heading", out["kept"]["victoryhud"])

    def test_a_rule_anchored_on_another_panel_is_not_asked(self):
        queried = self.run_rules()["queried"]
        self.assertNotIn("#side .tagline", queried["playerhud"])
        self.assertNotIn("#playerhud .civ", queried["side"])
        self.assertNotIn("#victoryhud .heading", queried["side"])
        # A panel inside the anchor is still asked: the dossier stands in #side.
        self.assertIn("#side .tagline", queried["dossier-window"])
        # Rules by class, ids not on the page, and lists with a comma in
        # parentheses are always asked.
        for panel in ("side", "playerhud", "victoryhud", "dossier-window"):
            self.assertIn(".civ", queried[panel])
            self.assertIn(".dossier-window .civ", queried[panel])
            self.assertIn("#pediahead .civ, #treetitle", queried[panel])
            self.assertIn("#playerhud .civ:not(.a, .b)", queried[panel])


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class ShutSections(unittest.TestCase):
    """A deck with one shut section and one open, each with a group inside, and the figures two sections deep."""

    STAND_IN = r"""
    class El {
      constructor(localName, id, run) { this.localName = localName; this.id = id || ""; this.run = !!run;
                                        this.kids = []; this.parentElement = null; this.open = false; }
      add(child) { child.parentElement = this; this.kids.push(child); return child; }
      get firstElementChild() { return this.kids[0] || null; }
      get nextElementSibling() { const all = this.parentElement.kids; return all[all.indexOf(this) + 1] || null; }
      contains(other) { for (let at = other; at; at = at.parentElement) if (at === this) return true; return false; }
      closest(selector) { asked.push(selector);
                          for (let at = this; at; at = at.parentElement) if (at.id === "side") return at; return null; }
      all() { return this.kids.flatMap(kid => [kid, ...kid.all()]); }
    }
    const asked = [], order = [], figures = [];
    const html = new El("html"), side = html.add(new El("div", "side"));
    side.add(new El("span", "tagline", true));
    // A shut section: its first summary shows, the rest of it does not.
    const a = side.add(new El("details", "a"));
    a.add(new El("summary")).add(new El("span", "a-title", true));
    a.add(new El("div")).add(new El("span", "a-body", true));
    a.add(new El("summary")).add(new El("span", "a-second-summary", true));
    const aGroup = a.add(new El("details", "a-group")); aGroup.open = true;
    aGroup.add(new El("summary")).add(new El("span", "a-group-title", true));
    const row = aGroup.add(new El("output", "performance-simulation-value", true));
    // An open section with a shut group in it. The group's summary is not its first child.
    const b = side.add(new El("details", "b")); b.open = true;
    b.add(new El("summary")).add(new El("span", "b-title", true));
    b.add(new El("span", "b-body", true));
    const bGroup = b.add(new El("details", "b-group"));
    bGroup.add(new El("span", "b-group-lead", true));
    bGroup.add(new El("summary")).add(new El("span", "b-group-title", true));
    // Not in any fitted panel.
    const loose = html.add(new El("details", "loose")), dialog = side.add(new El("dialog", "dialog"));
    const rules = new Map();
    let responsiveTextTargets = root => new Map(root.all().filter(el => el.run).map(el => {
      rules.set(el.id, {selector: "#" + el.id}); return [el, rules.get(el.id)]; }));
    let updateSimulationStatsDisplay = now => { figures.push(now); };
    const updatePerformanceStatsDisplay = (now, force) => { order.push(`figures ${now} ${force}`); };
    const scheduleResponsiveType = panel => { order.push(`from nothing ${panel.id}`); };
    const flushResponsiveType = (...roots) => { order.push(`fit now ${roots.length}`); };
    const RESPONSIVE_TYPE_ROOT_SELECTOR = "#side,#playerhud";
    const performance = {now: () => 1234};
    let watching = null;
    class MutationObserver {
      constructor(callback) { this.callback = callback; watching = this; }
      observe(target, options) { this.target = target; this.options = options; }
    }
    let present = true;
    const document = {documentElement: html,
                      getElementById: id => (present && [html, ...html.all()].find(el => el.id === id)) || null};
    const names = targets => [...targets.keys()].map(el => el.id).sort();
    const opens = (...sections) => watching.callback(sections.map(target => ({target})));
    """

    def run_shut(self, steps: str):
        return node(self.STAND_IN + cut("app_setup.js", SHUT, BIAS) + "\n" + steps)

    def test_a_run_in_a_shut_body_is_not_a_target_and_its_first_summary_s_is(self):
        out = self.run_shut("console.log(JSON.stringify(names(responsiveTextTargets(side))));")
        # The second <summary> of a section is body, as the browser has it; an
        # open group in a shut section is shut with it; a shut group's summary
        # shows wherever in the group it stands.
        self.assertEqual(out, ["a-title", "b-body", "b-group-title", "b-title", "tagline"])

    def test_every_run_is_a_target_again_once_its_sections_are_open(self):
        out = self.run_shut("a.open = true; bGroup.open = true;"
                            "const targets = responsiveTextTargets(side);"
                            "console.log(JSON.stringify({names: names(targets),"
                            " rules: [...targets].every(([el, rule]) => rule === rules.get(el.id))}));")
        self.assertEqual(out["names"], ["a-body", "a-group-title", "a-second-summary", "a-title", "b-body",
                                        "b-group-lead", "b-group-title", "b-title", "performance-simulation-value",
                                        "tagline"])
        self.assertTrue(out["rules"])

    def test_the_figures_are_written_only_where_they_show(self):
        out = self.run_shut("updateSimulationStatsDisplay(1);"                    # the section is shut
                            "a.open = true; updateSimulationStatsDisplay(2);"     # both open
                            "aGroup.open = false; updateSimulationStatsDisplay(3);"  # their own group is shut
                            "aGroup.open = true; a.open = false; present = false;"
                            "updateSimulationStatsDisplay(4);"                    # no such row: the page's own answer
                            "console.log(JSON.stringify(figures));")
        self.assertEqual(out, [2, 4])

    def test_an_opened_section_has_its_panel_fitted_from_nothing_before_the_next_paint(self):
        out = self.run_shut("b.open = false; opens(b); const shut = order.length;"   # a section shutting
                            "dialog.open = true; opens(dialog); const other = order.length;"
                            "loose.open = true; opens(loose); const outside = order.length;"
                            "b.open = true; bGroup.open = true; opens(b, bGroup);"   # two of one panel, one batch
                            "console.log(JSON.stringify({shut, other, outside, order, asked: [...new Set(asked)],"
                            " options: watching.options, whole: watching.target === html}));")
        self.assertEqual([out["shut"], out["other"], out["outside"]], [0, 0, 0])
        self.assertEqual(out["order"], ["from nothing side", "fit now 0"])
        self.assertEqual(out["asked"], ["#side,#playerhud"])
        # Only `open` is watched: the fitter's own style writes must not call it back.
        self.assertEqual(out["options"], {"subtree": True, "attributes": True, "attributeFilter": ["open"]})
        self.assertTrue(out["whole"])

    def test_opening_what_holds_the_figures_writes_them_first(self):
        out = self.run_shut("opens(aGroup); const hidden = order.slice(); order.length = 0;"
                            "opens(b); const elsewhere = order.slice(); order.length = 0;"
                            "a.open = true; opens(a);"
                            "console.log(JSON.stringify({hidden, elsewhere, order}));")
        # Their own group reported open inside a shut section shows nothing, and
        # a section that does not hold them is not their business: the panel
        # is fitted and no figure is written.
        self.assertEqual(out["hidden"], ["from nothing side", "fit now 0"])
        self.assertEqual(out["elsewhere"], ["from nothing side", "fit now 0"])
        self.assertEqual(out["order"], ["figures 1234 true", "from nothing side", "fit now 0"])

    def test_the_page_s_fitter_and_figures_go_through_what_is_replaced(self):
        self.assertIn("of responsiveTextTargets(root))", function("app.js", "fitResponsiveType"))
        self.assertIn("updateSimulationStatsDisplay(now);", function("app.js", "updatePerformanceStatsDisplay"))
        # "From nothing": the scheduled panel is fitted whole, and the flush fits it in the same task.
        self.assertIn("responsiveTypeWholeRoots.add(root);", function("app.js", "scheduleResponsiveType"))
        flush = function("app.js", "flushResponsiveType")
        self.assertIn("cancelAnimationFrame(responsiveTypeFrame);", flush)
        self.assertIn("fitResponsiveType();", flush)
        # The figures stand in the group the rest of the report already waits on.
        index = (ASSETS.parent / "index.html").read_text(encoding="utf-8")
        group = index.index('id="performance-options-settings"')
        self.assertLess(group, index.index('id="performance-simulation-value"'))
        self.assertEqual(index[:group].rsplit("<", 1)[1].split()[0], "details")


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class IdentityBias(unittest.TestCase):
    def reads(self, steps: str):
        stand_in = (
            "let reads = 0;\n"
            "const wideQuery = {matches: false};\n"
            "function matchMedia(query) { return query === '(min-width: 2200px)' ? wideQuery : {matches: false}; }\n"
            "let playerHudColumnBias = function (hud) { reads++; return hud.bias; };\n"
            "const hud = {dataset: {typeSize: 'standard'}, className: '', bias: 1};\n"
            "const seen = [];\n"
            "const ask = () => seen.push([playerHudColumnBias(hud), reads]);\n"
        )
        return node(stand_in + cut("app_setup.js", BIAS, TAILS) + "\n" + steps +
                    "\nconsole.log(JSON.stringify(seen));\n")

    def test_one_read_while_nothing_it_depends_on_moves(self):
        self.assertEqual(self.reads("for (let i = 0; i < 10; i++) ask();"), [[1, 1]] * 10)

    def test_the_band_the_classes_or_the_width_read_it_again(self):
        steps = ("ask(); hud.dataset.typeSize = 'roomy'; hud.bias = 1.25; ask(); ask();"
                 " hud.className = 'standings-collapsed'; ask();"
                 " hud.dataset.typeSize = 'standard'; hud.className = ''; wideQuery.matches = true; hud.bias = 1.3; ask();")
        self.assertEqual(self.reads(steps), [[1, 1], [1.25, 2], [1.25, 2], [1.25, 3], [1.3, 4]])

    def test_only_three_rules_set_it(self):
        index = (ASSETS.parent / "index.html").read_text(encoding="utf-8")
        self.assertEqual(index.count("--hud-identity-bias:"), 3)
        for script in ASSETS.glob("*.js"):
            self.assertNotIn('setProperty("--hud-identity-bias"', script.read_text(encoding="utf-8"), script.name)


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class StageReveal(unittest.TestCase):
    """The exhibition's stage is shown in the frame after its first world is marked, or after the fallback."""

    def shown(self, classes: list[str], steps: str):
        stand_in = (
            f"const classes = new Set({json.dumps(classes)});\n"
            "let observer = null, timer = null, frames = [];\n"
            "const page = {classList: {contains: c => classes.has(c),"
            " add: (...cs) => { cs.forEach(c => classes.add(c)); observer && observer.fire(); }}};\n"
            "const document = {documentElement: page};\n"
            "class MutationObserver { constructor(fn) { this.fn = fn; observer = this; }"
            " observe() {} disconnect() { observer = null; } fire() { this.fn([]); } }\n"
            "function requestAnimationFrame(fn) { frames.push(fn); }\n"
            "const frame = () => { const due = frames; frames = []; due.forEach(fn => fn()); };\n"
            "function setTimeout(fn, ms) { timer = {fn, ms}; return 1; }\n"
            "function clearTimeout() { timer = null; }\n"
            "const seen = [];\n"
            "let stageHeld = false;\n"
            # Never one without the other: the turn that waits is the one drawn unseen.
            "const look = () => { seen.push(classes.has('stage-settled'));"
            " if (stageHeld !== (classes.has('exhibition-boot') && !classes.has('stage-settled'))) seen.push('held ' + stageHeld); };\n"
        )
        return node(stand_in + cut("app_setup.js", REVEAL, AFTER) + "\n" + steps +
                    "\nconsole.log(JSON.stringify(seen));\n")

    def test_the_stage_waits_for_the_first_world_and_a_frame(self):
        steps = "look(); frame(); look(); page.classList.add('seat-known'); look(); frame(); look(); frame(); look();"
        self.assertEqual(self.shown(["exhibition-boot"], steps), [False, False, False, True, True])

    def test_no_turn_is_drawn_while_the_first_world_is_out_of_sight(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        loop = source[source.index("(function specFrame(now) {"):]
        loop = loop[:loop.index("  specPending = null;\n")]
        steps = """
            let lastSpecFrameAt = 0, answerOwed = false, turnStoodAside = false, panelsOwed = null, specRestUntil = 0,
                turnGivesWayUntil = 0, handDragAt = 0, specPending = null, stageHeld = true, asked = 0;
            const HAND_ON_CAMERA_MS = 0, handOnCamera = () => false, performance = {now: () => 1000}, seen = [];
            let next = null; const requestAnimationFrame = fn => { next = fn; };
            const specFetch = () => { asked++; };
        """ + loop + """ seen.push(specPending.turn); specPending = null; })(0);
            // The turn after is asked for all the while, and kept.
            next(1); seen.push(asked); specPending = {turn: 2}; next(2); next(3); seen.push(specPending.turn);
            stageHeld = false; next(4); seen.push(specPending);
            console.log(JSON.stringify(seen));
        """
        self.assertEqual(node(steps), [2, 2, 2, None])

    def test_a_world_that_never_comes_shows_the_stage_anyway(self):
        steps = "look(); seen.push(timer.ms); timer.fn(); look();"
        self.assertEqual(self.shown(["exhibition-boot"], steps), [False, 8000, True])

    def test_other_pages_are_left_alone(self):
        steps = "look(); seen.push(timer === null && observer === null);"
        self.assertEqual(self.shown([], steps), [False, True])

    def test_only_the_exhibition_holds_its_stage_back(self):
        index = (ASSETS.parent / "index.html").read_text(encoding="utf-8")
        # The first script but one: beta/lost_script_test.py has the first.
        head = index[:index.index("</script>", index.index("<script>"))]
        # CIVVIS: Three Fronts is a watched game too, and holds its stage
        # back the same way (2026-12-02).
        self.assertIn('if (!window.CIVVIS_PAGE_MODE || window.CIVVIS_PAGE_MODE === "watch" || window.CIVVIS_PAGE_MODE === "fronts")', head)
        self.assertIn('document.documentElement.classList.add("exhibition-boot");', head)
        # The stage, and the map area's own vignette, which moves with its insets.
        for hidden in ("#maparea > *,", "#maparea::before,", "#maparea::after { visibility: hidden; }"):
            self.assertIn(f"html.exhibition-boot:not(.stage-settled) {hidden}", index)
        # The deck's row is reserved unseen, in the spectator's two-up layout,
        # inside a control group the page otherwise drops until the seat is
        # known, and without the human bar the exhibition never shows.
        for reserved in (".side-actions { display: block !important; visibility: hidden; }",
                         "#humanfooter { display: none !important; }",
                         "#specbar { display: block !important; visibility: hidden; }"):
            self.assertIn(f"html.exhibition-boot:not(.seat-known) {reserved}", index)
        self.assertIn("html:not(.seat-known) .side-actions { display: none !important; }", index)
        render = function("app.js", "render")
        self.assertIn('document.documentElement.classList.add("seat-known");', render)


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class TheUnknownsDrawings(unittest.TestCase):
    """The 190 KB of drawings on a chart's blank reaches do not share a slow line with the engine."""

    def asked(self, loading: bool) -> list:
        atlas = (ASSETS / "app_palette.js").read_text(encoding="utf-8")
        start = atlas.index("const HIDDEN_MAP_MONSTER_ATLAS = new Image();")
        return node(
            "const asked = []; let drawn = 0, state = {}; const draw = () => { drawn++; };\n"
            "class Image { set src(file) { this.file = file; asked.push(file); } getAttribute() { return this.file || null; } }\n"
            "const window = new EventTarget(); window.CIVVIS_ENGINE_LOADING = " + json.dumps(loading) + ";\n" +
            function("app.js", "engineLoading") + "\n}\n" +
            atlas[start:atlas.index("const HIDDEN_MAP_MONSTER_CELL", start)] +
            "const seen = []; const look = () => seen.push([hiddenMapMonstersReady(), asked.length]);\n"
            "look(); look(); look();\n"
            # As beta/shim.js does when the engine has answered: the mark first, then the word.
            "window.CIVVIS_ENGINE_LOADING = false; window.dispatchEvent(new Event('civvis-engine-ready'));\n"
            "seen.push(asked.length); look(); HIDDEN_MAP_MONSTER_ATLAS.onload(); look(); seen.push(drawn);\n"
            "console.log(JSON.stringify(seen));\n")

    def test_they_wait_for_an_engine_that_is_on_its_way(self):
        self.assertEqual(self.asked(True), [[False, 0]] * 3 + [1, [False, 1], [True, 1], 1])

    def test_a_chart_with_its_engine_asks_at_once_and_once(self):
        self.assertEqual(self.asked(False), [[False, 1]] * 3 + [1, [False, 1], [True, 1], 1])

    def test_the_page_says_the_engine_has_answered_after_it_lowers_the_mark(self):
        shim = (ASSETS.parent.parent / "beta" / "shim.js").read_text(encoding="utf-8")
        answered = shim[shim.index("function engineAnswered() {"):]
        answered = answered[:answered.index("\n  }\n")]
        self.assertLess(answered.index("window.CIVVIS_ENGINE_LOADING = false"), answered.index("worldPlaying();"))


def route_ink() -> str:
    return cut("app_setup.js", ACTIVE_TAILS, "function unitMovementRoutes(")


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class TailRoutes(unittest.TestCase):
    STAND_IN = r"""
    const made = [], strokes = [], originals = [];
    let matrix = [1, 0, 0, 1, 0, 0], saved = [], path = [];
    const mul = (m, n) => [m[0]*n[0] + m[2]*n[1], m[1]*n[0] + m[3]*n[1], m[0]*n[2] + m[2]*n[3],
                           m[1]*n[2] + m[3]*n[3], m[0]*n[4] + m[2]*n[5] + m[4], m[1]*n[4] + m[3]*n[5] + m[5]];
    const apply = (m, [x, y]) => [m[0]*x + m[2]*y + m[4], m[1]*x + m[3]*y + m[5]];
    const cx = {
      createLinearGradient(x0, y0, x1, y1) { const g = {axis: [x0, y0, x1, y1], stops: [], addColorStop(at, c) { this.stops.push([at, c]); }}; made.push(g); return g; },
      save() { saved.push([matrix, this.lineWidth, this.strokeStyle, this.globalAlpha]); },
      restore() { [matrix, this.lineWidth, this.strokeStyle, this.globalAlpha] = saved.pop(); },
      transform(a, b, c, d, e, f) { matrix = mul(matrix, [a, b, c, d, e, f]); },
      beginPath() { path = []; }, moveTo(x, y) { path.push(apply(matrix, [x, y])); }, lineTo(x, y) { path.push(apply(matrix, [x, y])); },
      quadraticCurveTo(x, y, endX, endY) { path.push({control: apply(matrix, [x, y]), end: apply(matrix, [endX, endY])}); },
      stroke() { const scale = Math.hypot(matrix[0], matrix[1]);
                 const g = this.strokeStyle; const [x0, y0, x1, y1] = g.axis;
                 strokes.push({path, width: this.lineWidth * scale, alpha: this.globalAlpha, stops: g.stops,
                               axis: [...apply(matrix, [x0, y0]), ...apply(matrix, [x1, y1])]}); },
    };
    """

    def strokes(self, steps: str):
        fallback = "let strokePlanetTailRoute = points => originals.push(points.length);\n"
        return node(self.STAND_IN + fallback + route_ink() + cut("app_setup.js", TAILS, GAUGE) + "\n" + steps +
                    "\nconsole.log(JSON.stringify({made: made.length, strokes, originals}));\n")

    def test_both_colours_round_the_same_corner_under_one_fade(self):
        out = self.strokes("strokePlanetTailRoute([{x: 5, y: 0}, {x: 45, y: 0}, {x: 45, y: 20}], '#c03030', '#ffe08a', .6);")
        trim, tint = out["strokes"]
        for stroke, width, colour, alpha in ((trim, 3.4, "#ffe08a", .6), (tint, 2, "#c03030", .75)):
            self.assertEqual(stroke["path"], [[5, 0], [40, 0], {"control": [45, 0], "end": [45, 5]}, [45, 20]])
            self.assertAlmostEqual(stroke["width"], width, places=9)
            self.assertEqual(stroke["axis"], [5, 0, 45, 20])
            self.assertEqual(stroke["stops"], [[0, colour + "66"], [1, colour + "e6"]])
            self.assertEqual(stroke["alpha"], alpha)

    def test_future_uses_screen_dashes_and_fades_in_the_other_direction(self):
        out = self.strokes("""
cx.setLineDash = dash => originals.push(dash.map(n => n * Math.hypot(matrix[0], matrix[1])));
const points = [{x: 20, y: 10}, {x: 20, y: 40}];
strokePlanetTailRoute(points, '#c03030', '#ffe08a', .75, true);
strokePlanetTailRoute(points, '#c03030', '#ffe08a', .75);
""")
        self.assertEqual(out["originals"], [[6, 7]])
        path = out["strokes"][0]["path"]
        self.assertEqual(path[::2], [[20, 40]] * 3)  # both wings and the first dash
        self.assertLess(path[1][1], 40)
        self.assertAlmostEqual(path[1][0] + path[3][0], 40)
        self.assertEqual(path[-1], [20, 10])
        self.assertEqual(out["strokes"][0]["axis"], [20, 40, 20, 10])
        self.assertEqual(out["strokes"][2]["axis"], [20, 10, 20, 40])

    def test_no_tip_at_the_limb_or_on_foreshortened_steps(self):
        out = self.strokes("""
cx.setLineDash = () => {};
for (const [x, tip] of [[40, false], [8, true]]) {
  strokePlanetTailRoute([{x:0, y:0}, {x, y:0}], '#c03030', '#ffe08a', .75, true, tip);
}
""")
        self.assertEqual([s["path"] for s in out["strokes"][::2]], [[[40, 0], [0, 0]], [[8, 0], [0, 0]]])

    def test_flat_route_keeps_its_drop_and_caps_the_width_at_either_zoom_extreme(self):
        out = node(self.STAND_IN + route_ink()
                   + cut("app.js", "const trailPointXY =", "// The globe has no in-flight") + """
const cam = {};
cx.translate = (x, y) => cx.transform(1, 0, 0, 1, x, y);
cx.setLineDash = () => {};
for (const scale of [.2, 1, 4]) {
  cam.scale = scale;
  strokeUnitTailRoute([[0,0], [40,0], [40,40]], '#c03030', '#ffe08a', .75, true);
}
console.log(JSON.stringify(strokes));
""")
        for stroke, zoom, width in zip(out[1::2], [.2, 1, 4], [1.2, 2, 3]):
            self.assertAlmostEqual(stroke["width"] * zoom, width)
            self.assertEqual(stroke["axis"], [0, 7, 40, 47])
            self.assertEqual(stroke["path"][0], [40, 47])
            self.assertEqual(stroke["path"][-1], [0, 7])
            self.assertEqual(stroke["path"][-2]["control"], [40, 7])

    def test_only_the_final_forecast_tile_gets_a_tip_across_a_portal(self):
        out = node(function("app.js", "hexDistUI") + "\n}\n"
                   + function("app_camera.js", "portalTrailSegments") + "\n}\n"
                   + route_ink() + """
const cam = {x:0, y:0, scale:1}, state = {map:{zones:[]}};
const unitMovementRoutes = () => [{path:[[0,0],[1,0],[20,0],[21,0]], alpha:.75, owner:0, future:true}];
const pcol = () => '#c03030', pcol2 = () => '#ffe08a', unitMapPoint = ([x,y]) => ({x,y}), mapPointToView = p => [p.x,p.y];
let drawUnitMovementTails, seen = [];
const strokeUnitTailRoute = (points, color, trim, alpha, future, tip) => seen.push([points.slice(), future, tip]);
""" + cut("app_setup.js", "{\n  let keptFlat = null;", "// ── what each tile is worth") + """
drawUnitMovementTails(1);
console.log(JSON.stringify(seen));
""")
        self.assertEqual(out, [[[[0, 0], [1, 0]], True, False], [[[20, 0], [21, 0]], True, True]])

    def test_windows_follow_each_seat_across_the_turn_boundary(self):
        script = function("app_setup.js", "unitMovementRoutes") + "\n}\n"
        out = node(script + """
let UNIT_TAIL_TURNS = 1, UNIT_FUTURE_TURNS = 1;
const path = (owner, turn) => ({owner, turn, path:[[owner,turn],[owner,turn+1]]});
const state = {turn:10, current:1,
  unit_move_trails:[path(0,9), path(1,9), path(0,10)],
  unit_future_paths:[path(1,10), path(0,11), path(1,11)]};
const read = () => unitMovementRoutes().map(t => [t.future, ...t.path[0]]);
const one = read();
UNIT_TAIL_TURNS = 0;
UNIT_FUTURE_TURNS = 2;
const ahead = read();
UNIT_TAIL_TURNS = 2;
UNIT_FUTURE_TURNS = 0;
console.log(JSON.stringify([one, ahead, read()]));
""")
        self.assertEqual(out, [
            [[False, 1, 9], [False, 0, 10], [True, 1, 10], [True, 0, 11]],
            [[True, 1, 10], [True, 0, 11], [True, 1, 11]],
            [[False, 0, 9], [False, 1, 9], [False, 0, 10]],
        ])

    def test_two_gradients_per_owner_however_many_routes_and_frames(self):
        steps = ("for (let frame = 0; frame < 60; frame++) for (let route = 0; route < 100; route++)"
                 "  strokePlanetTailRoute([{x: route + frame * .7, y: 10}, {x: route + 30, y: 25 + frame}],"
                 "                        route % 2 ? '#c03030' : '#3060c0', '#ffffff', .5);")
        out = self.strokes(steps)
        self.assertEqual(out["made"], 3)        # two colours and one shared trim
        self.assertEqual(len(out["strokes"]), 60 * 100 * 2)

    def test_a_route_back_to_where_it_began_takes_the_original_path(self):
        out = self.strokes("strokePlanetTailRoute([{x: 5, y: 5}, {x: 9, y: 9}, {x: 5, y: 5}], '#c03030', '#fff', .5);"
                           " strokePlanetTailRoute([{x: 5, y: 5}], '#c03030', '#fff', .5);"
                           " strokePlanetTailRoute([{x: 5, y: 5}, {x: 9, y: 9}], '#c03030', '#fff', 0);")
        self.assertEqual(out["originals"], [3])
        self.assertEqual(out["strokes"], [])


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class GaugeGlide(unittest.TestCase):
    def quick(self, steps: str):
        stand_in = (
            "let clock = 0;\n"
            "const performance = {now: () => clock};\n"
            "const classes = new Set();\n"
            "const document = {documentElement: {classList: {toggle: (c, on) => on ? classes.add(c) : classes.delete(c)}}};\n"
            "const drawn = [];\n"
            "let render = function (st) { drawn.push(st.turn); };\n"
            "const seen = [];\n"
            "const turn = (t, at) => { clock = at; render({turn: t}); seen.push(classes.has('turns-quick')); };\n"
        )
        return node(stand_in + cut("app_setup.js", GAUGE, LOOKUPS) + "\n" + steps +
                    "\nconsole.log(JSON.stringify({seen, drawn}));\n")

    def test_max_speed_steps_and_a_slow_pace_glides(self):
        # Max speed (a turn every ~300 ms), then 1 turn/s, then Max again.
        out = self.quick("turn(1, 0); turn(2, 300); turn(3, 600); turn(4, 1600); turn(5, 2600); turn(6, 2900);")
        self.assertEqual(out["seen"], [False, True, True, False, False, True])
        self.assertEqual(out["drawn"], [1, 2, 3, 4, 5, 6])

    def test_seat_frames_within_a_turn_do_not_count_as_turns(self):
        out = self.quick("turn(1, 0); turn(1, 100); turn(1, 200); turn(2, 1500); turn(2, 1600);")
        self.assertEqual(out["seen"], [False, False, False, False, False])

    def test_the_stylesheet_lets_go_of_the_glide_only_then(self):
        index = (ASSETS.parent / "index.html").read_text(encoding="utf-8")
        self.assertIn("transition: --rise .45s ease-out;", index)
        self.assertIn("html.turns-quick .turn-gauge { transition: none; }", index)
        self.assertIn("const TURN_GAUGE_GLIDE_MS = 450;", cut("app_setup.js", GAUGE, LOOKUPS))


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class MinimapCorners(unittest.TestCase):
    """The minimap's typed corners give the canvas what projecting each cell's corners gave it."""

    SCRIPT = r"""
    // A Goldberg planet, as the page has one: the dual of a subdivided
    // icosahedron, so every corner is shared by three cells.
    function goldberg(levels) {
      const t = (1 + Math.sqrt(5)) / 2, norm = v => { const l = Math.hypot(...v); return v.map(x => x / l); };
      let verts = [[-1,t,0],[1,t,0],[-1,-t,0],[1,-t,0],[0,-1,t],[0,1,t],[0,-1,-t],[0,1,-t],[t,0,-1],[t,0,1],[-t,0,-1],[-t,0,1]].map(norm);
      let faces = [[0,11,5],[0,5,1],[0,1,7],[0,7,10],[0,10,11],[1,5,9],[5,11,4],[11,10,2],[10,7,6],[7,1,8],
                   [3,9,4],[3,4,2],[3,2,6],[3,6,8],[3,8,9],[4,9,5],[2,4,11],[6,2,10],[8,6,7],[9,8,1]];
      for (let level = 0; level < levels; level++) {
        const mids = new Map(), next = [];
        const mid = (a, b) => { const k = a < b ? a + "," + b : b + "," + a;
          if (!mids.has(k)) { verts.push(norm(verts[a].map((x, i) => (x + verts[b][i]) / 2))); mids.set(k, verts.length - 1); }
          return mids.get(k); };
        for (const [a, b, c] of faces) { const ab = mid(a, b), bc = mid(b, c), ca = mid(c, a);
          next.push([a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]); }
        faces = next;
      }
      const corners = new Float64Array(faces.length * 3), around = verts.map(() => []);
      faces.forEach((face, f) => { corners.set(norm([0, 1, 2].map(i => face.reduce((s, v) => s + verts[v][i], 0) / 3)), 3 * f);
                                   for (const v of face) around[v].push(f); });
      const cross = (a, b) => [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]];
      const cells = verts.map((center, v) => {
        const e1 = norm(cross(center, Math.abs(center[0]) < .9 ? [1, 0, 0] : [0, 1, 0])), e2 = cross(center, e1);
        const angle = f => { const p = [corners[3*f], corners[3*f+1], corners[3*f+2]];
          return Math.atan2(dot3(p, e2), dot3(p, e1)); };
        return {center, ids: around[v].sort((a, b) => angle(a) - angle(b))};
      });
      return {corners, cells};
    }
    function basisFrom(out) {
      const n = Math.hypot(...out); out = out.map(x => x / n);
      const cross = (a, b) => [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]];
      const right = cross(Math.abs(out[2]) < .9 ? [0, 0, 1] : [1, 0, 0], out), rn = Math.hypot(...right);
      const r = right.map(x => x / rn);
      return {out, right: r, up: cross(out, r)};
    }
    // What each cell gave the canvas before: its corners projected one by one.
    function published(entry, projection) {
      const vertices = entry.cell.ids.map(id => [PLANET.corners[3*id], PLANET.corners[3*id+1], PLANET.corners[3*id+2]]);
      if (projection.kind !== "globe") {
        const points = [];
        for (const vertex of vertices) { const point = azimuthalMiniScreenPoint(vertex, projection);
          if (!point) return []; points.push(point); }
        // Since 2026-12-22 a cell wholly off the square is not given at all.
        const off = (axis, middle, side) => points.every(p => side * (p[axis] - middle) >= projection.half + 1);
        return off(0, projection.centerX, 1) || off(0, projection.centerX, -1) ||
          off(1, projection.centerY, 1) || off(1, projection.centerY, -1) ? [] : points;
      }
      if (!vertices.some(vertex => dot3(vertex, projection.basis.out) >= 0) &&
          dot3(entry.cell.center, projection.basis.out) < 0) return [];
      const points = vertices.map(vertex => orthographicMiniScreenPoint(vertex, projection, true)).filter(Boolean);
      return points.length >= 3 ? points : [];
    }
    let PLANET = null, seen = {cells: 0, painted: 0, differ: 0, nan: 0};
    let mx2 = null;
    let seed = 5;
    const rand = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
    for (const levels of [2, 1]) {
      PLANET = goldberg(levels);
      const corner = f => [PLANET.corners[3*f], PLANET.corners[3*f+1], PLANET.corners[3*f+2]];
      const outs = [corner(7), corner(7).map(v => -v), corner(0).map(v => -v)];
      for (let i = 0; i < 12; i++) outs.push([rand() - .5, rand() - .5, rand() - .5]);
      for (const out of outs) for (const kind of ["azimuthal", "globe"]) {
        const projection = {kind, width: 150, height: 150, side: 150, half: 75, centerX: 75, centerY: 75,
                            basis: basisFrom(out)};
        const screen = planetMiniCornerScreen(projection);
        seen.nan += [...screen.x].filter(Number.isNaN).length;
        for (const cell of PLANET.cells) {
          const entry = {cell};
          const before = published(entry, projection), log = [];
          mx2 = {moveTo: (x, y) => log.push(["M", x, y]), lineTo: (x, y) => log.push(["L", x, y]),
                 closePath: () => log.push(["Z"])};
          const shows = planetMiniCellShows(entry, projection, screen);
          if (shows) planetMiniCellPath(entry, screen);
          const expected = before.length
            ? [...before.map((p, k) => [k ? "L" : "M", p[0], p[1]]), ["Z"]] : [];
          seen.cells++;
          if (shows) seen.painted++;
          if (JSON.stringify(log) !== JSON.stringify(expected) || shows !== before.length > 0) seen.differ++;
        }
      }
    }
    console.log(JSON.stringify(seen));
    """

    def test_every_cell_gets_the_same_path_with_the_same_numbers(self):
        script = ("const AZIMUTHAL_MINI_SQUARE_HALF = 1.994;\n" +
                  next(line for line in (ASSETS / "app.js").read_text(encoding="utf-8").splitlines()
                       if line.startswith("const dot3 = ")) + "\n" +
                  function("app.js", "azimuthalMiniScreenPoint") + "\n}\n" +
                  function("app.js", "orthographicMiniScreenPoint") + "\n}\n" +
                  cut("app_setup.js", MINI_CORNERS, SHED) + self.SCRIPT)
        seen = node(script)
        self.assertEqual(seen["differ"], 0, seen)
        self.assertGreater(seen["painted"], seen["cells"] // 4)
        # The chart's exact antipode and the globe's centre behind it have no point.
        self.assertGreater(seen["nan"], 0)

    def test_a_patch_of_one_colour_is_one_outline_of_all_its_outer_sides(self):
        body = self.SCRIPT[:self.SCRIPT.index("    let PLANET = null, seen")]
        out = node(
            "const AZIMUTHAL_MINI_SQUARE_HALF = 1.994;\n"
            + next(line for line in (ASSETS / "app.js").read_text(encoding="utf-8").splitlines()
                   if line.startswith("const dot3 = ")) + "\n"
            + cut("app_setup.js", MINI_CORNERS, SHED) + body + r"""
    let PLANET = goldberg(2), mx2 = null, seed = 11;
    const roll = n => { seed = seed * 48271 % 0x7fffffff; return (seed >>> 7) % n; };
    const {cells} = PLANET, sideOf = new Map(), pair = (a, b) => a + ">" + b;
    cells.forEach((cell, c) => cell.ids.forEach((id, i) => sideOf.set(pair(id, cell.ids[(i + 1) % cell.ids.length]), c)));
    for (const cell of cells) cell.nbrs = cell.ids.map((id, i) => "c" + sideOf.get(pair(cell.ids[(i + 1) % cell.ids.length], id)));
    const index = {entries: cells.map((cell, c) => ({cell, key: "c" + c}))}, seams = planetMiniSeams(index), said = {sides: 0, drawn: 0, wrong: 0, open: 0, refused: 0};
    said.linked = [...seams.across].every(c => c >= 0);
    // Every corner stands at its own number, so a path names the corners it takes.
    const screen = {x: Float64Array.from({length: PLANET.corners.length / 3}, (_, i) => i), y: new Float64Array(PLANET.corners.length / 3)};
    for (let round = 0; round < 60; round++) {
      const colours = 2 + roll(5);
      seams.shown.forEach((_, c) => { seams.shown[c] = roll(12) ? roll(3) ? round % 3 : roll(colours) : -1; });
      for (let colour = 0; colour < colours; colour++) {
        const mine = cells.map((_, c) => c).filter(c => seams.shown[c] === colour), want = new Set(), got = [];
        for (const c of mine) cells[c].ids.forEach((id, i) => { said.sides++;
          if (seams.shown[seams.across[seams.first[c] + i]] !== colour) want.add(pair(id, cells[c].ids[(i + 1) % cells[c].ids.length])); });
        let first = null, at = null;
        mx2 = {beginPath() {}, moveTo(x) { if (first !== null) said.open++; first = at = x; }, lineTo(x) { got.push(pair(at, x)); at = x; },
               closePath() { got.push(pair(at, first)); first = null; }};
        if (!planetMiniPatchPath(seams, mine, colour, screen)) said.refused++;
        said.drawn += got.length;
        if (got.length !== want.size || !got.every(side => want.has(side)) || new Set(got).size !== got.length) said.wrong++;
      }
    }
    // Four cells round one corner, two of them one colour: which way the outline turns there is not known.
    let paths = 0; mx2 = {beginPath() { paths++; }, moveTo() {}, lineTo() {}, closePath() {}};
    const bare = {first: Int32Array.of(0, 3, 6), corner: Int32Array.of(0, 1, 2, 0, 3, 4), across: Int32Array.of(-1, -1, -1, -1, -1, -1),
                  next: new Int32Array(5), mark: new Int32Array(5), stamp: 0, shown: Int32Array.of(7, 7)};
    said.bare = [planetMiniPatchPath(bare, [0, 1], 7, screen), paths];
    console.log(JSON.stringify(said));
""")
        self.assertTrue(out["linked"])
        self.assertEqual((out["wrong"], out["open"], out["refused"], out["bare"]), (0, 0, 0, [False, 0]), out)
        self.assertLess(out["drawn"], .75 * out["sides"])


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class TurnLookups(unittest.TestCase):
    STAND_IN = r"""
    const key = pos => `${pos[0]},${pos[1]}`;
    let built = 0;
    function original(st) {
      if (!st?.map?.tiles) return [];
      const visible = new Set((st.visible || []).map(key));
      const owners = new Set();
      const noteOwner = owner => { if (owner !== null && owner !== undefined) owners.add(String(owner)); };
      for (const tile of st.map.tiles) noteOwner(tile.owner);
      for (const city of st.cities || []) noteOwner(city.owner);
      for (const unit of st.units || []) if (visible.has(key(unit.pos))) noteOwner(unit.owner);
      return (st.players || []).filter(p => p && !p.is_barbarian && p.civ && owners.has(String(p.id)));
    }
    let mapSearchKnownCivilizations = function (st) { built++; return original(st); };
    const world = {
      visible: [[0, 0], [1, 0], [2, 0]],
      map: {tiles: [{pos: [0, 0], owner: 0}, {pos: [1, 0], owner: null}, {pos: [2, 0]}, {pos: [3, 0], owner: 4}]},
      cities: [{pos: [1, 0], owner: 1}],
      units: [{pos: [2, 0], owner: 2}, {pos: [3, 0], owner: 3}, {pos: [0, 0], owner: 5}],
      players: [{id: 0, civ: 'Rome'}, {id: 1, civ: 'Mali'}, {id: 2, civ: 'Zulu'}, {id: 3, civ: 'Japan'},
                {id: 4, civ: 'Brazil'}, {id: 5, civ: 'Barbarians', is_barbarian: true}, {id: 6, civ: 'Unmet'}],
    };
    let state = world;
    let tileSightCalls = 0;
    function tileSight() { tileSightCalls++; return {visible: new Set(state.visible.map(key))}; }
    const focused = {matches: s => s === "[data-hud-fog]" && focused.isFog};
    const document = {activeElement: null};
    let hudFogHeldOpen = function () { return null; };
    """

    def run_lookups(self, steps: str):
        return node(self.STAND_IN + cut("app_setup.js", LOOKUPS, ROADS) + "\n" + steps)

    def test_the_civilizations_are_the_same_answer(self):
        out = self.run_lookups(
            "const mine = mapSearchKnownCivilizations(world).map(p => p.civ);"
            " const theirs = original(world).map(p => p.civ);"
            " const other = {...world, visible: [[3, 0]]};"
            " const elsewhere = mapSearchKnownCivilizations(other).map(p => p.civ);"
            " console.log(JSON.stringify({mine, theirs, elsewhere, otherTruth: original(other).map(p => p.civ), built, tileSightCalls}));")
        self.assertEqual(out["mine"], out["theirs"])
        self.assertEqual(out["mine"], ["Rome", "Mali", "Zulu", "Brazil"])
        # A state other than the page's own is asked the original way.
        self.assertEqual(out["elsewhere"], out["otherTruth"])
        self.assertEqual((out["built"], out["tileSightCalls"]), (1, 1))

    def test_a_pace_menu_is_open_only_when_it_has_the_focus(self):
        out = self.run_lookups(
            "const seen = [hudFogHeldOpen()];"
            " document.activeElement = focused; focused.isFog = false; seen.push(hudFogHeldOpen());"
            " focused.isFog = true; seen.push(hudFogHeldOpen());"
            " console.log(JSON.stringify(seen));")
        self.assertEqual(out, [False, False, True])

    def test_the_site_list_is_shown_where_it_is_parsed(self):
        index = (ASSETS.parent / "index.html").read_text(encoding="utf-8")
        nav_end = index.index("      </nav>\n", index.index('id="headlinks"'))
        early = index.index('if (window.CIVVIS_PUBLISHED_SITE) document.getElementById("headlinks").hidden = false;')
        self.assertLess(nav_end, early)
        self.assertLess(early, index.index("<script data-home-folder>"))
        # The head script's DOMContentLoaded reveal stays as the fallback.
        self.assertIn("if (links) links.hidden = false;", index)

    def test_the_deck_has_its_type_band_before_its_masthead_is_drawn(self):
        index = (ASSETS.parent / "index.html").read_text(encoding="utf-8")
        side = index.index('<div id="side">')
        early = index.index('side.dataset.typeSize = width < 330 ? "compact" : width >= 370 ? "roomy" : "standard";')
        self.assertLess(side, early)
        self.assertLess(early, index.index('<div class="side-head">', side))
        # The same thresholds the fitter uses, so it finds the band already set.
        self.assertIn('if (root.id === "side") return width < 330 ? "compact" : width >= 370 ? "roomy" : "standard";',
                      (ASSETS / "app.js").read_text(encoding="utf-8"))

    def test_first_paint_skips_layout_only_for_a_known_compact_deck(self):
        index = (ASSETS.parent / "index.html").read_text(encoding="utf-8")
        self.assertIn("flex: 0 0 clamp(220px, 18vw, 332px)", index)
        start = index.index("<script>", index.index('<div id="side">')) + len("<script>")
        script = index[start:index.index("</script>", start)]
        out = node("""
            function open(viewport, width, phone = false) {
              const window = {CIVVIS_PHONE: phone};
              function matchMedia(query) {
                const [lo, hi] = query.match(/[0-9]+/g).map(Number);
                return {matches: lo <= viewport && viewport <= hi};
              }
              let reads = 0;
              const deck = {dataset:{}, getBoundingClientRect() { reads++; return {width}; }};
              const document = {getElementById() { return deck; }};
        """ + script + """
              return [deck.dataset.typeSize, reads];
            }
            console.log(JSON.stringify([open(720, 390), open(721, 220), open(1366, 246),
                open(1833, 329.94), open(1834, 330.12), open(1920, 332), open(844, 390, true)]));
        """)
        self.assertEqual(out, [["roomy", 1], ["compact", 0], ["compact", 0], ["compact", 0],
                               ["standard", 1], ["standard", 1], ["roomy", 1]])


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class RoadEstimates(unittest.TestCase):
    def estimates(self, steps: str):
        stand_in = (
            "let state = {seed: 1, turn: 80};\n"
            "let priced = {};\n"
            "let victoryRoadTurns = function (player, road) {"
            " const v = priced[`${player.id}|${road}`]; return v === undefined ? Infinity : v; };\n"
            "const seen = [];\n"
            "const at = (turn, score) => { state = {...state, turn};"
            " if (score === null) delete priced['0|score']; else priced['0|score'] = score;"
            " const v = victoryRoadTurns({id: 0}, 'score'); seen.push(Number.isFinite(v) ? v : 'unknown'); };\n"
        )
        return node(stand_in + cut("app_setup.js", ROADS, REVEAL) + "\n" + steps +
                    "\nconsole.log(JSON.stringify(seen));\n")

    def test_a_road_unpriced_for_a_turn_keeps_its_place(self):
        # Score as the exhibition priced it: on, off, on, off, then gone for good.
        seen = self.estimates("at(81, 40); at(82, null); at(84, 37); at(85, null); at(86, null); at(87, null);"
                              " at(88, null); at(89, null);")
        self.assertEqual(seen, [40, 39, 37, 36, 35, 34, "unknown", "unknown"])

    def test_a_newly_priced_road_counts_at_once_and_a_new_world_forgets(self):
        seen = self.estimates("at(10, null); at(11, 12); state = {seed: 2, turn: 12}; at(12, null);")
        self.assertEqual(seen, ["unknown", 12, "unknown"])

    def test_only_the_ranking_reads_the_estimate(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        self.assertEqual(source.count("victoryRoadTurns("), 2)  # its definition and the ranking's call
        self.assertIn("...contenders.map(player => victoryRoadTurns(player, track.id)))]));", source)


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class TurningWorldGarbage(unittest.TestCase):
    """What a turning globe stopped building on every frame (2026-12-08)."""

    def test_the_arrangement_is_built_once_for_a_seed_and_target(self):
        stand_in = (
            "let state = {seed: 7, me: {exoplanet_target: 'a'}};\n"
            "const SKY_TARGET_FALLBACK = 'z', LIGHT_YEAR = 10;\n"
            "const hash2 = (a, b) => ((a * 31 + b) % 97) / 97;\n"
            "const SKY_SYSTEM = [{id: 'sun', orbitRadius: 0}, {id: 'earth', orbitRadius: 5},"
            " {id: 'moon', parent: 'earth', orbitRadius: 1}];\n"
            "const SKY_STARS = [{id: 'vega', galactic: {x: 2, y: 3}}];\n"
            "const skyExoBody = () => ({id: 'exo', galactic: {x: state.me.exoplanet_target === 'a' ? 4 : 5, y: 1}});\n"
            "let built = 0;\n"
        )
        positions = function("app.js", "skyPositions").replace("const helio = new Map();",
                                                               "built++; const helio = new Map();", 1)
        out = node(stand_in + function("app.js", "skyTargetId") + "\n}\n" + function("app.js", "skyEpochSeed") +
                   "\n}\nlet SKY_POS_CACHE = null, SKY_POS_SEED = null, SKY_POS_TARGET = null;\n" + positions +
                   "\n}\nconst first = skyPositions(); const again = skyPositions();"
                   " state = {...state, me: {exoplanet_target: 'b'}}; const retargeted = skyPositions();"
                   " state = {...state, seed: 8}; const reseeded = skyPositions(); skyPositions();"
                   " console.log(JSON.stringify({same: first === again, built,"
                   " exo: [first.get('exo'), retargeted.get('exo')], moved: reseeded !== retargeted}));")
        self.assertTrue(out["same"])
        self.assertEqual(out["built"], 3)
        # A new target is placed anew: the destination moves a light-year's ten units.
        self.assertEqual(out["exo"][1][0] - out["exo"][0][0], 10)
        self.assertTrue(out["moved"])

    def test_a_turning_world_turns_the_same_worlds_placing_only_those_with_ground(self):
        stand_in = (
            "const worldSpinPeriodMs = 1000;\n"
            "let planetMainUsesChart = () => false, planetEarthRadius = () => 100,"
            " planetEarthCenter = () => [0, 0], planetMap = () => true, planetFrequency = () => 20;\n"
            "const bodies = [{id: 'sun', size: 100}, {id: 'moon', size: .27, frequency: 9, earthTiles: true},"
            " {id: 'mars', size: .53, frequency: 11, earthTiles: true}, {id: 'jupiter', size: 11, frequency: 13},"
            " {id: 'vega', kind: 'star', size: 2}, {id: 'io', size: .3, frequency: 7}];\n"
            "const radii = {sun: 900, moon: 120, mars: 30, jupiter: 500, vega: 4, io: 3};\n"
            "let visibleSkyBodies = () => bodies;\n"
            "let placed = 0;\n"
            "let skyPlacement = body => { placed++; return {...body, x: 0, y: 0, r: radii[body.id]}; };\n"
            "let skyOnCanvas = () => true;\n"
            "const views = {}; const skyView = id => (views[id] ||= {longitude: 0});\n"
        )
        reference = (
            "function reference(dt) {\n"
            "  for (const body of visibleSkyBodies()) {\n"
            "    const place = skyPlacement(body, 100, 0, 0);\n"
            "    if (skyOnCanvas(place) && skyGroundFade(place) > 0)\n"
            "      skyView(body.id).longitude -= 2 * Math.PI * dt / worldSpinPeriodMs;\n"
            "  }\n"
            "}\n"
        )
        out = node(stand_in + function("app.js", "skyGroundFade") + "\n}\n" + function("app.js", "skyFrequency") +
                   "\n}\n" + function("app.js", "advanceSkyWorldSpin") + "\n}\n" + reference +
                   "reference(16); const theirs = JSON.parse(JSON.stringify(views)), theirPlaced = placed;"
                   " for (const id in views) delete views[id]; placed = 0;"
                   " advanceSkyWorldSpin(16);"
                   " console.log(JSON.stringify({mine: views, theirs, placed, theirPlaced}));")
        self.assertEqual(out["mine"], out["theirs"])
        # Mars and Io are too small on screen to show their ground; the Sun and a star have none.
        self.assertEqual(sorted(out["mine"]), ["jupiter", "moon"])
        self.assertEqual((out["placed"], out["theirPlaced"]), (4, 6))

    def test_the_minimap_colours_a_state_once(self):
        source = function("app.js", "drawPlanetMini")
        start = source.index("  const coloured = index.coloured;")
        end = source.index("    index.coloured = {state, tiles:TMAP, visible, spectator};\n  }\n") + len(
            "    index.coloured = {state, tiles:TMAP, visible, spectator};\n  }\n")
        block = source[start:end]
        out = node(
            lined_up_lists() +
            "let colourings = 0;\n"
            "const planetMiniCellColor = (tile, visible, spectator) => { colourings++;"
            " return tile ? [tile.v, visible.has(tile.k) ? 1 : 0, spectator ? 1 : 0] : null; };\n"
            "const index = {entries: [{key: 'a'}, {key: 'b'}, {key: 'c'}]};\n"
            "let state, TMAP, visible, spectator;\n"
            "const tiles = v => new Map([['a', {k: 'a', v}], ['b', {k: 'b', v: v + 1}]]);\n"
            "const fresh = () => index.entries.map(e => { const t = TMAP.get(e.key);"
            " return t ? [t.v, visible.has(t.k) ? 1 : 0, spectator ? 1 : 0] : null; });\n"
            "const seen = [];\n"
            "const redraw = () => { const before = colourings;\n" + block +
            "  seen.push({recoloured: colourings > before,"
            " right: JSON.stringify(index.entries.map(e => e.color)) === JSON.stringify(fresh())}); };\n"
            "state = {}; TMAP = tiles(1); visible = new Set(['a']); spectator = false;\n"
            "redraw(); redraw(); redraw();\n"
            "TMAP = tiles(2); redraw(); redraw();\n"
            "state = {}; redraw();\n"
            "visible = new Set(['a', 'b']); redraw();\n"
            "spectator = true; redraw(); redraw();\n"
            "console.log(JSON.stringify(seen));")
        self.assertEqual([step["recoloured"] for step in out],
                         [True, False, False, True, False, True, True, True, False])
        self.assertTrue(all(step["right"] for step in out))

    def test_a_seat_s_minimap_colours_only_what_was_found_changed_or_seen(self):
        """`adoptTiles` hands a seat's view the list before with the new tiles in it."""
        source = function("app.js", "drawPlanetMini")
        last = "    index.coloured = {state, tiles:TMAP, visible, spectator};\n  }\n"
        block = source[source.index("  const coloured = index.coloured;"):source.index(last) + len(last)]
        out = node(
            lined_up_lists() +
            "let coloured_ = [];\n"
            "const key = pos => pos.join(',');\n"
            "const planetMiniCellColor = (tile, visible) => { coloured_.push(tile ? key(tile.pos) : null);"
            " return tile ? [tile.v, visible.has(key(tile.pos)) ? 1 : 0, 0] : [0, 0, 9]; };\n"
            "const index = {entries: Array.from({length:8}, (_, i) => ({key: i + ',0'}))};\n"
            "const spectator = false, tile = (i, v = 1) => ({pos:[i, 0], v});\n"
            "let state, TMAP, visible, tiles = null;\n"
            "const turn = (next, added, changed, seen) => {\n"
            "  if (tiles) Object.defineProperties(next, {_prevTiles:{value:tiles}, _changedIndices:{value:changed},"
            " _before:{value:added ? withGaps(tiles, added) : tiles}, _added:{value:added}});\n"
            "  tiles = next; state = {map:{tiles}}; TMAP = new Map(tiles.map(t => [key(t.pos), t])); visible = new Set(seen.map(i => i + ',0'));\n"
            "  coloured_ = [];\n" + block +
            "  return {coloured: coloured_, right: index.entries.every(e => { const t = TMAP.get(e.key);"
            " return JSON.stringify(e.color) === JSON.stringify(t ? [t.v, visible.has(e.key) ? 1 : 0, 0] : [0, 0, 9]); })}; };\n"
            "const [a, c, e] = [tile(1), tile(3), tile(5)];\n"
            "const out = [turn([a, c, e], undefined, [], [1])];\n"
            "const b = tile(2), f = tile(6), c2 = tile(3, 2);\n"
            "out.push(turn([a, b, c2, e, f], [1, 4], [1, 2, 4], [2, 6]));\n"   # found two, one changed, 1 left sight
            "out.push(turn([a, b, c2, e, f], undefined, [], [2, 5]));\n"       # only sight moved
            "out.push(turn([a, b, c2, e, f], undefined, [], [2, 5]));\n"       # nothing at all
            "console.log(JSON.stringify(out));")
        self.assertTrue(all(step["right"] for step in out))
        self.assertEqual(len(out[0]["coloured"]), 8)
        self.assertEqual(sorted(set(out[1]["coloured"])), ["1,0", "2,0", "3,0", "6,0"])
        self.assertEqual(sorted(out[2]["coloured"]), ["5,0", "6,0"])
        self.assertEqual(out[3]["coloured"], [])


class ChartClock(unittest.TestCase):
    def test_a_turn_s_chart_restarts_the_chart_painter_s_clock(self):
        render = function("app.js", "render")
        painted = render.index("  renderOwesMapPaint = false;\n  draw(); drawMini();")
        clock = render.index("lastMiniDraw = lastIdleDraw = performance.now();")
        self.assertLess(painted, clock)


class StandingsMapHeight(unittest.TestCase):
    """Before its patch the standings read the map area's height once.

    A second read after `playerHudRowPitch` restyled the page laid the whole
    page out again (2026-12-08); the patch's own read pays that layout. The
    panels in the map area are absolutely positioned, so nothing between the
    reads can resize it. Later calls of `pickPlayerHudHeight` read afresh."""

    def test_one_read_before_the_patch(self):
        hud = function("app.js", "drawPlayerHud")
        before = hud[:hud.index("patchHudMarkup(hud, html);")]
        self.assertEqual(before.count("mapArea.clientHeight"), 2)
        self.assertIn("const mapHeight = mapArea.clientHeight;", before)
        self.assertIn("const pickPlayerHudHeight = (height = mapArea.clientHeight) =>", before)
        self.assertIn("playerHudSeatHeight(majors.length, mapHeight)", before)
        self.assertIn("(mapHeight * PLAYER_HUD_CITY_LIST_MAP_SHARE - seatHeight)", before)
        self.assertIn("if (!HUD_LAYOUT.players) {\n    pickPlayerHudHeight(mapHeight);", before)
        after = hud[hud.index("patchHudMarkup(hud, html);"):]
        self.assertIn("if (!HUD_LAYOUT.players) pickPlayerHudHeight();", after)


class OpenLogsKeepTheirRows(unittest.TestCase):
    """The AI strategy and event logs hold up to 240 entries, and a turn adds a
    few. Writing them all again each turn held a slow computer at 7 frames a
    second for as long as one of the two was open."""

    # A list whose entries are `<r name>` elements, and a count of what is made.
    LIST = """
let made = 0, whole = 0;
class Row { constructor(html) { made++; this.html = html; this.parentNode = null; }
  remove() { const all = this.parentNode.children; all.splice(all.indexOf(this), 1); this.parentNode = null; }
  insertAdjacentHTML(where, html) { this.parentNode.put(this.parentNode.children.indexOf(this), html); } }
class List { children = [];
  get childElementCount() { return this.children.length; }
  put(at, html) { const rows = (html.match(/<r [^>]*>/g) || []).map(row => new Row(row)); for (const row of rows) row.parentNode = this; this.children.splice(at, 0, ...rows); }
  set innerHTML(html) { whole++; for (const row of this.children) row.parentNode = null; this.children = []; this.put(0, html); }
  insertAdjacentHTML(where, html) { this.put(this.children.length, html); }
  get text() { return this.children.map(row => row.html).join(""); } }
"""

    def test_a_turn_makes_only_the_entries_it_adds(self):
        out = node(self.LIST + function("app_setup.js", "writeListRows") + """
}
let seed = 7; const roll = n => { seed = (seed * 48271) % 0x7fffffff; return (seed >>> 7) % n; };
const el = new List(), log = []; let id = 0, wrong = 0, lost = 0, spare = 0, shown = [];
for (let turn = 1; turn <= 300; turn++) {
  // A turn's own entries read forwards and the turns backwards, 40 at most; now and then the reader filters.
  const some = roll(6); for (let i = 0; i < some; i++) log.push({id: ++id, turn});
  if (!roll(4) && log.length) log.push({id: ++id, turn: log.at(-1).turn});
  const kind = roll(12) ? 0 : 2, kept = log.filter(e => !kind || e.id % kind).sort((a, b) => b.turn - a.turn || a.id - b.id).slice(0, 40);
  const rows = kept.map(e => `<r ${e.id}>`), before = new Map(el.children.map(row => [row.html, row])), count = made;
  writeListRows(el, rows);
  if (el.text !== rows.join("")) wrong++;
  if (el.children.some(row => before.has(row.html) && before.get(row.html) !== row)) lost++;
  spare += made - count - rows.filter(html => !before.has(html)).length;
}
const settled = made; writeListRows(el, el.children.map(row => row.html));
console.log(JSON.stringify({wrong, lost, spare, whole, idle: made - settled}));
""")
        self.assertEqual(out, {"wrong": 0, "lost": 0, "spare": 0, "whole": 1, "idle": 0})

    def test_a_list_written_by_someone_else_or_in_odd_pieces_is_written_whole(self):
        out = node(self.LIST + function("app_setup.js", "writeListRows") + """
}
const el = new List(), got = [], write = rows => { const count = whole; writeListRows(el, rows); got.push([el.text === rows.join(""), whole - count]); };
write(["<r 1>"]); el.innerHTML = "<r empty>"; write(["<r 1>"]);        // the empty state took its place
write(["<r 3>", "<r 2>"]); write(["<r 4><r 5>", "<r 3>"]);             // an entry of two elements
write(["<r 6>", "<r 4><r 5>", "<r 3>"]); write(["<r 6>"]); write(["<r 7>", "<r 6>", "<r 1>"]);
write(["<r 1>", "<r 7>"]);                                              // the order turned round
write([]); write(["<r 1>"]);
console.log(JSON.stringify(got));
""")
        self.assertEqual([row[0] for row in out], [True] * len(out))
        self.assertEqual([row[1] for row in out], [1, 1, 1, 1, 1, 1, 0, 0, 1, 1])

    def test_an_entry_of_the_strategy_log_is_written_out_once(self):
        out = node(
            "let made = 0; const reasonItemHtml = t => `${++made}:${t.id}`, reasonRowsMade = new WeakMap();\n"
            + function("app_setup.js", "reasonRow") + """
}
const thought = {id: 5}, first = reasonRow(thought, "red");
console.log(JSON.stringify([first, reasonRow(thought, "red"), reasonRow(thought, "blue"), reasonRow({...thought}, "blue")]));
""")
        self.assertEqual(out, ["1:5", "1:5", "2:5", "3:5"])

    def test_entries_out_of_sight_are_skipped_only_while_the_list_rests_at_its_top(self):
        # Scrolled, every entry has its real height: one added above must not move the text being read.
        draw = function("app.js", "drawReasoning")
        self.assertIn('el.classList.toggle("at-top", !keepViewport);', draw)
        self.assertLess(draw.index("anchor = ["), draw.index('toggle("at-top"'))
        self.assertLess(draw.index('toggle("at-top"'), draw.index("writeListRows("))
        page = (ASSETS.parent / "index.html").read_text(encoding="utf-8")
        self.assertIn(".reason-list.at-top > .reason-item { content-visibility: auto;", page)


class WorldSpinPace(unittest.TestCase):
    """The world's turn is owed the time a late frame took (2026-12-11).

    The camera's motions are eases and keep their fifty-millisecond step. The
    turn is a clock: stepped the same way, a page drawing fifteen frames a
    second turned its world at 60% of the pace, and stopped it with every
    turn's paint."""

    def test_a_late_frame_turns_the_world_by_the_time_it_took(self):
        out = node("const WORLD_SPIN_MAX_STEP_MS = 250;\n" + function("app.js", "worldSpinStep") + "\n}\n"
                   "console.log(JSON.stringify([0, 16.7, 50, 66, 120, 250, 400, 30000].map(worldSpinStep)));")
        self.assertEqual(out, [1, 16.7, 50, 66, 120, 250, 250, 250])

    def test_only_the_turn_takes_the_long_step(self):
        text = (ASSETS / "app.js").read_text(encoding="utf-8")
        self.assertIn("const WORLD_SPIN_MAX_STEP_MS = 250;\n", text)
        motion = function("app.js", "advanceUserCameraMotion")
        elapsed = "now - (cameraMotionLast || now - 16)"
        self.assertIn(f"const dt = Math.max(1, Math.min(50, {elapsed}));\n"
                      f"  const spinDt = worldSpinStep({elapsed});\n  cameraMotionLast = now;", motion)
        self.assertIn("if (advanceWorldSpin(spinDt)) active = worldTurnsAlone = true;", motion)
        self.assertEqual(motion.count("spinDt"), 2)


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class GlobeOverlayFastPaths(unittest.TestCase):
    """Per-frame globe overlay reductions measured on win-arm-4gb (2026-12-14)."""

    def test_city_badge_sheet_paints_once_and_stamps_on_lean_pages(self):
        stand_in = (
            "const CITY_GLOW_BLUR = 7;\n"
            "let lean = true;\n"
            "const leanEffects = () => lean, unitFlagFineness = () => lean ? 1 : 0;\n"
            "let drawPlanetCityStamp = () => false;\n"
            "const painted = [], arcs = [], stamps = [];\n"
            "const makeCtx = (canvas) => { const stack = []; return {\n"
            "  canvas, strokeStyle: null, lineWidth: 0, shadowColor: null, shadowBlur: 0, shadowOffsetX: 0,\n"
            "  save() { stack.push([this.shadowColor, this.shadowBlur, this.shadowOffsetX]); },\n"
            "  restore() { const s = stack.pop(); if (s) [this.shadowColor, this.shadowBlur, this.shadowOffsetX] = s; },\n"
            "  setTransform() {}, clearRect() {}, beginPath() {}, rect() {}, clip() {},\n"
            "  arc(x, y, r) { arcs.push({x, y, r, color: this.strokeStyle}); }, stroke() {},\n"
            "  getTransform() { return {a: 1.25, b: 0}; },\n"
            "  drawImage(img, sx, sy, sw, sh, dx, dy, dw, dh) { stamps.push({sx, sy, sw, sh, dx, dy, dw, dh}); },\n"
            "}; };\n"
            "const document = {createElement() { const c = {width: 0, height: 0}; c.ctx = makeCtx(c); c.getContext = () => c.ctx; return c; }};\n"
            "function drawCityIcon(g, x, y, r, color, outline, cs, cap) { painted.push({x, y, r, color, outline, cs, cap, blur: g.shadowBlur}); }\n"
            "const screen = makeCtx(null);\n"
        )
        out = node(
            stand_in + cut("app_setup.js", CANVAS_SCALE, STAGE) +
            cut("app_setup.js", "const PICTURE_SHEET_DIRTY", "// Whether a full sheet has to wait") +
            cut("app_setup.js", CITY_BADGE, WONDER_PICTURES) + "\n"
            "const a = drawPlanetCityStamp(screen, 100, 80, 6.6, '#c03030', '#ffe08a', false, true);\n"
            "const b = drawPlanetCityStamp(screen, 140, 90, 6.6, '#c03030', '#ffe08a', false, true);\n"
            "const cs = drawPlanetCityStamp(screen, 200, 120, 3.8, '#8844aa', '#10151d', true, false);\n"
            "lean = false;\n"
            "const off = drawPlanetCityStamp(screen, 100, 80, 6.6, '#c03030', '#ffe08a', false, true);\n"
            "console.log(JSON.stringify({a, b, cs, off, painted, arcs, stamps: stamps.length, places: cityBadgeSheet.places.size}));\n"
        )
        self.assertTrue(out["a"] and out["b"] and out["cs"])
        self.assertFalse(out["off"])
        # Major city painted glow (blur 7) + crisp icon once, plus 1 outer ring; city-state painted icon only (no glow/ring).
        self.assertEqual(len(out["painted"]), 3)
        self.assertEqual(out["painted"][0]["blur"], 7)
        self.assertEqual(out["painted"][1]["blur"], 0)
        self.assertTrue(out["painted"][2]["cs"])
        self.assertEqual(len(out["arcs"]), 1)
        self.assertEqual(out["stamps"], 3)
        self.assertEqual(out["places"], 2)

    def test_planet_frame_cell_index_projects_centers_without_full_corners(self):
        out = node(
            "let planetFrameCellStamp = 0;\n"
            "const c1 = {pos: [0, 0], center: [1, 0, 0]};\n"
            "const PLANET = {cells: new Map([['0,0', c1]])};\n"
            "const TMAP = new Map([['0,0', {pos: [0, 0]}]]);\n"
            "let fullCalls = 0, centerCalls = 0;\n"
            + function("app.js", "planetFrameCellIndex") + "\n}\n"
            "const idx = planetFrameCellIndex([], () => { fullCalls++; return {center: {x: 1, y: 2, z: 0.9}}; },"
            " cell => { centerCalls++; return {x: 1, y: 2, z: 0.9}; });\n"
            "const p1 = idx.center('0,0'); const p2 = idx.centerOf(c1); const p3 = idx.center('0,0');\n"
            "console.log(JSON.stringify({fullCalls, centerCalls, same: p1.center === p2 && p3.center === p2}));\n"
        )
        self.assertEqual(out["fullCalls"], 0)
        self.assertEqual(out["centerCalls"], 1)
        self.assertTrue(out["same"])

    def test_the_build_tag_stands_before_the_hour_of_its_build_is_known(self):
        out = node(
            "const parts = {}, part = id => parts[id] ??= {id, hidden: true, textContent: '', title: '', setAttribute() {}, append(e) { this.textContent += e.textContent; }};\n"
            "const document = {getElementById: part, createElement: () => ({})};\n"
            "const formatBuildAge = date => `${date.getUTCHours()}h`, formatBuildSize = bytes => bytes ? `${bytes} MB` : '';\n"
            "const BUILD_SIZE_MEANING = {}; let state = null, lastBuildMarkerKey = '', placed = 0;\n"
            "const syncBuildMarkerPosition = () => { placed++; };\n"
            + function("app.js", "updateBuildMarker") + "\n}\n"
            "const seen = [], show = st => { updateBuildMarker(st); const tag = part('buildmark');\n"
            "  seen.push([tag.hidden, part('buildmark-details').textContent, tag.title.split('\\n').slice(1), placed]); };\n"
            "const first = {server_commit: 'abcdef0123', server_commit_time: '2026-12-31T08:00:00Z'};\n"
            "show({}); show(first); show(first);\n"
            "show({...first, server_built_at: '2026-12-31T09:00:00Z', server_artifact_bytes: 5, server_artifact_kind: 'download'});\n"
            "show({...first, server_built_at: 'never'});\n"
            "console.log(JSON.stringify(seen));\n"
        )
        committed, built = "Committed 2026-12-31T08:00:00Z", "Built 2026-12-31T09:00:00Z"
        self.assertEqual(out[0], [True, "", [], 0])
        self.assertEqual(out[1], [False, " · Commit is 8h old", [committed], 1])
        self.assertEqual(out[2], out[1])  # said once
        self.assertEqual(out[3], [False, " · Commit is 8h old · Build is 9h old · Build 5 MB",
                                  [committed, built, "Download (compressed) 5 bytes"], 2])
        self.assertTrue(out[4][0])  # an hour that is no hour hides it, as before

    def test_the_ground_under_the_units_is_found_once_a_turn(self):
        out = node(
            "let planetFrameCellStamp = 0, keyCalls = 0;\n"
            "const key = p => { keyCalls++; return `${p[0]},${p[1]}`; };\n"
            "const c0 = {}, c1 = {}, t0 = {pos: [0, 0]}, t1 = {pos: [1, 0]};\n"
            "let PLANET = {cells: new Map([['0,0', c0], ['1,0', c1]])};\n"
            "const TMAP = new Map([['0,0', t0], ['1,0', t1]]);\n"
            "let indexedTiles = [t0, t1];\n"
            + function("app.js", "planetFrameCellIndex") + "\n}\n"
            + "let planetUnitGroundsOf = {units: null};\n"
            + function("app.js", "planetUnitGrounds") + "\n}\n"
            "const units = [{pos: [1, 0]}, {pos: [0, 0]}, {pos: [9, 9]}];\n"
            "const seen = [], frame = drawn => {\n"
            "  const idx = planetFrameCellIndex(drawn, () => null, cell => cell === c1 ? null : {x: 1, y: 2, z: 0.9});\n"
            "  const grounds = planetUnitGrounds(units), before = keyCalls;\n"
            "  // By cell and tile, what its key finds: a drawn tile's entry, one asked for, and none.\n"
            "  const same = units.map((unit, i) => idx.standing(grounds.cells[i], grounds.stands[i]) === idx.center(key(unit.pos)));\n"
            "  keyCalls = before; seen.push(same); return grounds; };\n"
            "const first = frame([]), drawn = frame([{cell: c1, center: {x: 5, y: 5, z: 1}}]), once = keyCalls;\n"
            "const held = first === drawn && planetUnitGrounds(units) === first;\n"
            "// A new turn's tiles under the same list, another world, another list.\n"
            "const fresh = {pos: [0, 0]}; TMAP.set('0,0', fresh); indexedTiles = [fresh, t1];\n"
            "const tiles = planetUnitGrounds(units).stands[1] === fresh;\n"
            "PLANET = {cells: new Map()}; const world = planetUnitGrounds(units).cells[0] === undefined;\n"
            "const list = planetUnitGrounds([units[1]]).stands.length;\n"
            "console.log(JSON.stringify({seen, once, held, tiles, world, list}));\n"
        )
        self.assertEqual(out["seen"], [[True] * 3] * 2)
        self.assertEqual(out["once"], 3)
        self.assertEqual([out["held"], out["tiles"], out["world"], out["list"]], [True, True, True, 1])

    def test_active_movement_tails_resolve_cells_once_per_turn(self):
        stand_in = (
            "let UNIT_TAIL_TURNS = 3;\n"
            "const c0 = {center: [0, 0, 1]}, c1 = {center: [0.1, 0, 1]}, c2 = {center: [0.2, 0, -0.5]};\n"
            "const PLANET = {cells: new Map([['0,0', c0], ['1,0', c1], ['2,0', c2]])};\n"
            "const TMAP = new Map([['0,0', {}], ['1,0', {}], ['2,0', {}]]);\n"
            "let keyCalls = 0;\n"
            "const key = p => { keyCalls++; return `${p[0]},${p[1]}`; };\n"
            "const pcol = o => `#c${o}`, pcol2 = o => `#t${o}`;\n"
            "let state = {turn: 10, unit_move_trails: ["
            "{turn: 4, owner: 0, path: [[0,0],[1,0]]},"
            "{turn: 9, owner: 1, path: [[0,0],[1,0],[2,0]]}"
            "]};\n"
            "const strokes = [];\n"
            "const strokePlanetTailRoute = (run, color, trim, alpha) => strokes.push({len: run.length, color, trim, alpha});\n"
            "let drawPlanetUnitMovementTails = () => { throw new Error('fallback'); };\n"
            "const planetProject = () => ({x: 0, y: 0, z: 1});\n"
            "const planetChartAntipodeFloor = () => -1;\n"
        )
        out = node(
            stand_in + cut("app_setup.js", ACTIVE_TAILS, LEAN_HEALTH_WONDERS) + "\n"
            "let centerCalls = 0;\n"
            "const cellByKey = {centerOf(c) { centerCalls++; return {x: c.center[0] * 10, y: 0, z: c.center[2]}; }};\n"
            "drawPlanetUnitMovementTails(cellByKey, null, 1);\n"
            "const keysAfter1 = keyCalls;\n"
            "drawPlanetUnitMovementTails(cellByKey, null, 1);\n"
            "drawPlanetUnitMovementTails(cellByKey, null, 1);\n"
            "const keysAfter3 = keyCalls;\n"
            "state = {...state, turn: 11};\n"
            "drawPlanetUnitMovementTails(cellByKey, null, 1);\n"
            "console.log(JSON.stringify({keysAfter1, keysAfter3, keysAfterTurn11: keyCalls, centerCalls, strokes}));\n"
        )
        # Active trail has 3 points; old trail (turn 4) is skipped; frames 2 and 3 reuse cached cells without key().
        self.assertEqual(out["keysAfter1"], 3)
        self.assertEqual(out["keysAfter3"], 3)
        self.assertEqual(out["keysAfterTurn11"], 6)
        self.assertEqual(len(out["strokes"]), 4)
        self.assertEqual(out["strokes"][0]["len"], 2)  # third cell is behind the limb (z = -0.5)

    def test_draw_planet_map_guards_zero_radius_and_exact_hex_clips(self):
        frame = function("app.js", "drawPlanetMap")
        self.assertIn("if (!drawPlanetCityStamp(cx, cell.center.x, cell.center.y, r, bannerColor, cityOutline, cityState, isCapital, DPR))", frame)
        self.assertIn("if (!(r > 0)) continue;", frame)
        self.assertIn("Math.hypot(stack.x, stack.y) + r + outline / 2 > inradius;", frame)

    def test_minimap_city_stamp_reuses_city_badge_sheet_without_aura(self):
        stand_in = (
            "const CITY_GLOW_BLUR = 7;\n"
            "let lean = true;\n"
            "const leanEffects = () => lean, unitFlagFineness = () => lean ? 1 : 0;\n"
            "let drawPlanetCityStamp = () => false;\n"
            "let drawPlanetMiniCityStamp = () => false;\n"
            "const painted = [], arcs = [], stamps = [];\n"
            "const makeCtx = (canvas) => { const stack = []; return {\n"
            "  canvas, strokeStyle: null, lineWidth: 0, shadowColor: null, shadowBlur: 0, shadowOffsetX: 0,\n"
            "  save() { stack.push([this.shadowColor, this.shadowBlur, this.shadowOffsetX]); },\n"
            "  restore() { const s = stack.pop(); if (s) [this.shadowColor, this.shadowBlur, this.shadowOffsetX] = s; },\n"
            "  setTransform() {}, clearRect() {}, beginPath() {}, rect() {}, clip() {},\n"
            "  arc(x, y, r) { arcs.push({x, y, r}); }, stroke() {},\n"
            "  getTransform() { return {a: 1.25, b: 0}; },\n"
            "  drawImage(img, sx, sy, sw, sh, dx, dy, dw, dh) { stamps.push({sw, sh, dw, dh}); },\n"
            "}; };\n"
            "const document = {createElement() { const c = {width: 0, height: 0}; c.ctx = makeCtx(c); c.getContext = () => c.ctx; return c; }};\n"
            "function drawCityIcon(g, x, y, r, color, outline, cs, cap) { painted.push({r, color, cs, cap, blur: g.shadowBlur}); }\n"
            "const mx = makeCtx(null);\n"
        )
        out = node(
            stand_in + cut("app_setup.js", CANVAS_SCALE, STAGE) +
            cut("app_setup.js", "const PICTURE_SHEET_DIRTY", "// Whether a full sheet has to wait") +
            cut("app_setup.js", CITY_BADGE, WONDER_PICTURES) + "\n"
            "const ok1 = drawPlanetMiniCityStamp(mx, 40, 50, 2.35, '#c03030', '#f8edca', false, true);\n"
            "const ok2 = drawPlanetMiniCityStamp(mx, 60, 70, 2.35, '#c03030', '#f8edca', false, true);\n"
            "const keys = [...cityMiniBadgeSheet.places.keys()];\n"
            "console.log(JSON.stringify({ok1, ok2, painted, arcs: arcs.length, stamps, keys}));\n"
        )
        self.assertTrue(out["ok1"] and out["ok2"])
        self.assertEqual(len(out["painted"]), 1)
        self.assertEqual(out["painted"][0]["blur"], 0)
        self.assertEqual(out["arcs"], 0)
        self.assertEqual(len(out["stamps"]), 2)
        self.assertTrue(out["keys"][0].startswith("m|"))
        # 2x supersampled source box is larger than screen pixel draw box.
        self.assertGreater(out["stamps"][0]["sw"], out["stamps"][0]["dw"] * 1.25)

    def test_lean_movement_tails_are_a_path_a_trail_in_flat_tones(self):
        stand_in = (
            "let UNIT_TAIL_TURNS = 2;\n"
            "const c0 = {center: [0, 0, 1]}, c1 = {center: [0.1, 0, 1]}, c2 = {center: [0.2, 0, 1]};\n"
            "const PLANET = {cells: new Map([['0,0', c0], ['1,0', c1], ['2,0', c2]])};\n"
            "const TMAP = new Map([['0,0', {}], ['1,0', {}], ['2,0', {}]]);\n"
            "const key = p => `${p[0]},${p[1]}`;\n"
            "const pcol = o => `#c${o}`, pcol2 = o => `#t${o}`;\n"
            "const leanEffects = () => true;\n"
            "const ops = {save: 0, restore: 0, beginPath: 0, stroke: 0, moveTo: 0, lineTo: 0};\n"
            "const cx = { globalAlpha: 1, strokeStyle: null, lineWidth: 0, lineCap: '', lineJoin: '',\n"
            "  save() { ops.save++; }, restore() { ops.restore++; }, beginPath() { ops.beginPath++; },\n"
            "  moveTo() { ops.moveTo++; }, lineTo() { ops.lineTo++; }, stroke() { ops.stroke++; } };\n"
            "let state = {turn: 10, unit_move_trails: [\n"
            "  {turn: 10, owner: 0, path: [[0,0],[1,0]]},\n"
            "  {turn: 10, owner: 0, path: [[1,0],[2,0]]},\n"
            "  {turn: 10, owner: 1, path: [[0,0],[2,0]]},\n"
            "  {turn: 9,  owner: 0, path: [[0,0],[1,0],[2,0]]},\n"
            "]};\n"
            "let gradientFallbacks = 0;\n"
            "const strokePlanetTailRoute = () => { gradientFallbacks++; };\n"
            "let drawPlanetUnitMovementTails = () => { throw new Error('fallback'); };\n"
            "const planetProject = () => ({x: 0, y: 0, z: 1});\n"
            "const planetChartAntipodeFloor = () => -1;\n"
        )
        out = node(
            stand_in + cut("app_setup.js", ACTIVE_TAILS, LEAN_HEALTH_WONDERS) + "\n"
            "const cellByKey = {centerOf(c) { return {x: c.center[0] * 100, y: 0, z: c.center[2]}; }};\n"
            "drawPlanetUnitMovementTails(cellByKey, null, 1);\n"
            "console.log(JSON.stringify({ops, gradientFallbacks}));\n"
        )
        # 4 trails -> 4 paths, each stroked twice (trim, then color), 0 gradient fallbacks. A path a
        # group was fewer strokes and ten times the graphics work: its bounds were the whole globe.
        self.assertEqual(out["gradientFallbacks"], 0)
        self.assertEqual(out["ops"]["save"], 1)
        self.assertEqual(out["ops"]["restore"], 1)
        self.assertEqual(out["ops"]["beginPath"], 4)
        self.assertEqual(out["ops"]["stroke"], 8)
        self.assertEqual(out["ops"]["lineTo"], 5)

    def test_lean_small_health_bars_and_cached_wonder_perimeters(self):
        stand_in = (
            "let lean = true;\n"
            "const leanEffects = () => lean;\n"
            "const healthFigureLegible = (_cx, px) => px >= 5;\n"
            "const strategicUnitCounterHalfWidth = (r) => r;\n"
            "let fallbackHealth = 0, fallbackMiniWonders = 0, planetWondersSeen = null;\n"
            "let drawStrategicUnitHealth = () => { fallbackHealth++; };\n"
            "let drawPlanetMiniNaturalWonderPerimeters = () => { fallbackMiniWonders++; };\n"
            "let drawPlanetNaturalWonderPerimeters = (cells) => { planetWondersSeen = cells.length; };\n"
            "const cxOps = {fillRect: 0, strokeRect: 0, save: 0, restore: 0};\n"
            "const cx = {fillStyle: null, strokeStyle: null, lineWidth: 0, globalAlpha: 1,\n"
            "  fillRect() { cxOps.fillRect++; }, strokeRect() { cxOps.strokeRect++; },\n"
            "  save() { cxOps.save++; }, restore() { cxOps.restore++; }};\n"
            "const mxOps = {stroke: 0, lineTo: 0};\n"
            "const mx2 = {strokeStyle: null, lineWidth: 0, lineCap: '', lineJoin: '',\n"
            "  save() {}, restore() {}, beginPath() {}, moveTo() {},\n"
            "  lineTo() { mxOps.lineTo++; }, stroke() { mxOps.stroke++; }};\n"
            "const wCell = {ids: [0, 1, 2], nbrs: ['1,0', '2,0', '3,0']};\n"
            "const pCell = {ids: [0, 1, 2], nbrs: ['0,0', '2,0', '3,0']};\n"
            "const PLANET = {cells: new Map([['0,0', wCell], ['1,0', pCell]]), corners: [0,0,1, 0.1,0,1, 0,0.1,1]};\n"
            "const TMAP = new Map([['0,0', {feature: 'wonder'}], ['1,0', {feature: null}]]);\n"
            "let wonderChecks = 0;\n"
            "const isNaturalWonder = f => { wonderChecks++; return f === 'wonder'; };\n"
            "const naturalWonderContinues = (a, b) => Boolean(b && a.feature === b.feature);\n"
            "const planetMiniScreenPoint = (p) => [p[0] * 50, p[1] * 50];\n"
        )
        out = node(
            stand_in + cut("app_setup.js", LEAN_HEALTH_WONDERS, FLAT_BATCHING) + "\n"
            "drawStrategicUnitHealth(10, 10, 6, 70, 0);\n"
            "const after70 = {...cxOps};\n"
            "drawStrategicUnitHealth(10, 10, 6, 20, 0);\n"
            "const after20 = {...cxOps};\n"
            "drawStrategicUnitHealth(10, 10, 20, 50, 0);\n"
            "drawPlanetMiniNaturalWonderPerimeters([], {half: 80});\n"
            "const checksAfter1 = wonderChecks;\n"
            "drawPlanetMiniNaturalWonderPerimeters([], {half: 80});\n"
            "const checksAfter2 = wonderChecks;\n"
            "drawPlanetNaturalWonderPerimeters([{cell: wCell}, {cell: pCell}]);\n"
            "console.log(JSON.stringify({after70, after20, fallbackHealth, checksAfter1, checksAfter2, mxOps, planetWondersSeen}));\n"
        )
        # Small non-critical bar uses 2 fillRects and 0 save/restore; critical adds strokeRect + 1 save/restore; large delegates.
        self.assertEqual(out["after70"], {"fillRect": 2, "strokeRect": 0, "save": 0, "restore": 0})
        self.assertEqual(out["after20"], {"fillRect": 4, "strokeRect": 1, "save": 1, "restore": 1})
        self.assertEqual(out["fallbackHealth"], 1)
        # Wonder edges cached after first scan; second redraw does zero isNaturalWonder checks.
        self.assertEqual(out["checksAfter1"], 2)
        self.assertEqual(out["checksAfter2"], 2)
        self.assertEqual(out["mxOps"]["stroke"], 4)  # 2 strokes (halo + gold) per redraw x 2 redraws
        self.assertEqual(out["planetWondersSeen"], 1)

    def test_draw_planet_mini_lean_paths(self):
        mini = function("app.js", "drawPlanetMini")
        self.assertIn('mx2.lineJoin = (typeof leanEffects === "function" && leanEffects()) ? "miter" : "round";', mini)
        self.assertIn("if (!drawPlanetMiniCityStamp(mx2, x, y, cityRadius, cityBannerColor(city.owner),", mini)
        fp = function("app.js", "paintMiniViewportFootprint")
        self.assertIn("mx2.shadowBlur = typeof leanEffects === \"function\" && leanEffects() ? 0 : 2;", fp)

    def test_lean_gpu_memory_guards(self):
        gpu = function("app.js", "createPlanetGpu")
        self.assertIn("const antialias = !(typeof leanEffects === \"function\" && leanEffects());", gpu)
        res = function("app.js", "planetGpuMapHolds")
        self.assertIn('const bakeOpts = made.soft || typeof leanEffects === "function" && leanEffects() ? {willReadFrequently: true} : undefined;', res)
        self.assertIn('faceCanvas.getContext("2d", bakeOpts)', res)
        self.assertIn('patchCanvas.getContext("2d", bakeOpts)', res)
        self.assertIn('markCanvas.getContext("2d", readOut ? {willReadFrequently: true} : bakeOpts)', res)
        lines = function("app_setup.js", "planetGpuMapBakeLines")
        self.assertIn("if (whole) map.faceCanvas.width = map.faceCanvas.height = 1;", lines)
        self.assertIn("if (map.patchCanvas.width * map.patchCanvas.height > 262144) map.patchCanvas.width = map.patchCanvas.height = 1;", lines)
        # The sheet a turn's patches share is the most that is kept: 512 square, 1 MB.
        self.assertIn("const PLANET_GPU_MAP_SHEET = 512;", (ASSETS / "app.js").read_text(encoding="utf-8"))

    def test_append_hex_path_caches_unit_offsets_matching_corner(self):
        app_src = (ASSETS / "app.js").read_text(encoding="utf-8")
        unit_block = app_src[app_src.index("const HEX_UNIT_X ="):app_src.index("function hexPath(")]
        out = node(
            "const cam = {rot: 0.35}; let YS = 0.7;\n"
            "let cosCalls = 0, sinCalls = 0;\n"
            "const realCos = Math.cos, realSin = Math.sin;\n"
            "Math.cos = x => { cosCalls++; return realCos(x); };\n"
            "Math.sin = x => { sinCalls++; return realSin(x); };\n"
            + function("app.js", "corner") + "\n}\n" + unit_block + "\n"
            "const pts = [];\n"
            "const cx = {moveTo(x, y) { pts.push([x, y]); }, lineTo(x, y) { pts.push([x, y]); }, closePath() {}};\n"
            "appendHexPath(100, 50, 24);\n"
            "const trig1 = {cosCalls, sinCalls};\n"
            "appendHexPath(200, 80, 24); appendHexPath(300, 90, 18);\n"
            "const trig3 = {cosCalls, sinCalls};\n"
            "const expected = Array.from({length: 6}, (_, i) => corner(100, 50, 24, i));\n"
            "const exact = Array.from({length: 6}, (_, i) => { const a = Math.PI / 180 * (60 * i - 30) + cam.rot; return [100 + 24 * realCos(a), 50 + 24 * realSin(a) * YS]; });\n"
            "const maxDiff = Math.max(...expected.map((e, i) => Math.hypot(e[0] - pts[i][0], e[1] - pts[i][1])),\n"
            "  ...exact.map((e, i) => Math.hypot(e[0] - pts[i][0], e[1] - pts[i][1])));\n"
            "const trigAfterCorner = {cosCalls, sinCalls};\n"
            "cam.rot = 1.1; appendHexPath(10, 20, 24);\n"
            "console.log(JSON.stringify({trig1, trig3, trigAfterCorner, afterRot: cosCalls, maxDiff}));\n"
        )
        self.assertEqual(out["trig1"], {"cosCalls": 6, "sinCalls": 6})
        self.assertEqual(out["trig3"], {"cosCalls": 6, "sinCalls": 6})
        self.assertEqual(out["trigAfterCorner"], {"cosCalls": 6, "sinCalls": 6})  # corner() reuses cached HEX_UNIT
        self.assertEqual(out["afterRot"], 12)  # recomputed once on rot change
        self.assertLess(out["maxDiff"], 1e-12)

    def test_flat_map_and_minimap_batching_and_flat_tails(self):
        stand_in = (
            "const S = 24, TERRITORY_TINT_SCALE = 1, UNIT_TAIL_TURNS = 2;\n"
            "const MAP_CIV_HIERARCHY = {flatWashCityState: 0.14, flatWashMajorStrategic: 0.2, minimapCityState: 0.35, minimapMajor: 0.45};\n"
            "const elev = () => 0;\n"
            "const pcol = o => `#p${o}`, pcol2 = o => `#s${o}`, cityBannerColor = o => `#b${o}`;\n"
            "const ownerIsCityState = o => o === 9;\n"
            "const tileGroundColor = t => t.c, shade = (c) => `${c}!`, key = p => `${p[0]},${p[1]}`;\n"
            "let miniCenterCalls = 0;\n"
            "const miniHexCenter = (p) => { miniCenterCalls++; return [p[0] * 4, p[1] * 4]; };\n"
            "let cxStrokes = 0, cxFills = 0, mxFills = 0, hexAppends = 0, miniAppends = 0;\n"
            "const appendHexPath = () => { hexAppends++; };\n"
            "const appendMiniHexPath = () => { miniAppends++; };\n"
            "const cx = {strokeStyle: '', fillStyle: '', lineWidth: 0, globalAlpha: 1, lineCap: '', lineJoin: '',\n"
            "  save() {}, restore() {}, translate() {}, beginPath() {}, moveTo() {}, lineTo() {},\n"
            "  stroke() { cxStrokes++; }, fill() { cxFills++; }};\n"
            "const mx2 = {fillStyle: '', globalAlpha: 1, beginPath() {}, fill() { mxFills++; }};\n"
            "const cam = {x: 0, y: 0, scale: 1};\n"
            "const unitMapPoint = (p) => ({x: p[0] * 10, y: p[1] * 10});\n"
            "const mapPointToView = (pt) => [pt.x, pt.y];\n"
            "let lean = true; const HEALTH_FIGURE_FONT = ''; const leanEffects = () => lean;\n"
            "let routeCalls = 0; const strokeUnitTailRoute = () => { routeCalls++; };\n"
            "let drawUnitMovementTails = () => {};\n"
            "let state = {turn: 5, unit_move_trails: [\n"
            "  {turn: 1, owner: 0, path: [[0,0],[1,0]]},\n"
            "  {turn: 5, owner: 0, path: [[0,0],[1,0]]},\n"
            "  {turn: 5, owner: 0, path: [[1,0],[2,0]]},\n"
            "  {turn: 4, owner: 1, path: [[0,0],[2,0]]},\n"
            "]};\n"
        )
        out = node(
            stand_in + route_ink() + function("app_setup.js", "unitMovementRoutes") + "\n}\n" + cut("app_setup.js", FLAT_BATCHING, DEFERRED_INIT) + "\n"
            "const onscreen = Array.from({length: 100}, (_, i) => [i, i, {pos: [i, 0], c: i % 2 ? '#111' : '#222', owner: i < 60 ? 0 : (i < 80 ? 9 : null)}]);\n"
            "strokeFlatHexBatch(onscreen, '#00000038');\n"
            "const gridStrokes = cxStrokes;\n"
            "drawFlatTerritoryWashes(onscreen);\n"
            "const washFills = cxFills;\n"
            "const tiles = onscreen.map(e => e[2]);\n"
            "const vis = new Set(tiles.slice(0, 50).map(t => key(t.pos)));\n"
            "drawFlatMiniTiles(tiles, {size: 2}, vis);\n"
            "cxStrokes = 0;\n"
            "drawUnitMovementTails(1);\n"
            "const leanTailStrokes = cxStrokes;\n"
            "lean = false; drawUnitMovementTails(1);\n"
            "console.log(JSON.stringify({gridStrokes, washFills, miniCenterCalls, mxFills, leanTailStrokes, routeCalls}));\n"
        )
        # 100 hexes in 48-hex chunks -> 3 outline strokes; 60 tiles of owner 0 (2 chunks) + 20 of owner 9 (1 chunk) x 2 layers = 6 fills.
        self.assertEqual(out["gridStrokes"], 3)
        self.assertEqual(out["washFills"], 6)
        # Flat minimap calls miniHexCenter once per tile (100, not 180) and batches 4 terrain colors + 2 owners -> <= 10 fills.
        self.assertEqual(out["miniCenterCalls"], 100)
        self.assertLessEqual(out["mxFills"], 10)
        # 3 active flat trails -> a path each, 6 strokes on lean; 3 route calls on full.
        self.assertEqual(out["leanTailStrokes"], 6)
        self.assertEqual(out["routeCalls"], 3)

    def test_draw_scene_draw_mini_and_mobius_fast_paths(self):
        scene = function("app.js", "drawFlatGround")
        self.assertIn("const {visible, turnVisible: visSet} = tileSight();", scene)
        self.assertIn("strokeFlatHexBatch(onscreen, \"#00000038\")", scene)
        self.assertIn("drawFlatTerritoryWashes(onscreen);", scene)
        scene = function("app.js", "drawFlatOverGround")
        self.assertIn("Math.hypot(stack.x, stack.y) + rr + tokenOutline / 2 > flatInradius;", scene)
        self.assertIn("if (!drawPlanetMiniCityStamp(cx, x, y + cityIconRadius * .16, cityIconRadius,", scene)
        mini = function("app.js", "drawMini")
        self.assertIn("const visible = tileSight().turnVisible;", mini)
        self.assertIn("drawFlatMiniTiles(tiles, layout, visible);", mini)
        self.assertIn("if (!drawPlanetMiniCityStamp(mx2, x, y, citySize * (cityState ? .55 : .62),", mini)
        mobius = (ASSETS / "app_mobius.js").read_text(encoding="utf-8")
        paint = mobius[mobius.index("function mobiusStripPaint("):mobius.index("function mobiusStripHit(")]
        self.assertIn("tileSight().turnVisible", paint)
        self.assertNotIn("const path = () => {", paint)

    def test_lru_canvas_caches_and_temp_surface_zeroing(self):
        app_src = (ASSETS / "app.js").read_text(encoding="utf-8")
        fns = "\n".join(
            function("app.js", name) + "\n}"
            for name in (
                "measureCiv6UnitIconBoxes",
                "lruCanvasGet",
                "lruCanvasPut",
                "civ6UnitIconSprite",
                "worldWonderSupersample",
                "cacheWorldWonderSprite",
                "worldWonderOutlinedSprite",
                "measureCiv6FlagPlates",
                "civ6UnitFlagPlate",
                "planetEmpireLabelSprite",
            )
        )
        out = node(
            "let lean = true; const leanEffects = () => lean;\n"
            "let DPR = 2, S = 31, cx = {};\n"
            "const created = [];\n"
            "const makeCtx = () => ({drawImage(){}, fillRect(){}, clearRect(){}, setTransform(){},\n"
            "  strokeText(){}, fillText(){}, measureText: s => ({width: s.length * 8}),\n"
            "  getImageData: (x, y, w, h) => ({data: new Uint8Array(w * h * 4).fill(255)})});\n"
            "const document = {createElement() { const c = {width: 0, height: 0, getContext(kind, asked) { c.asked = asked; return makeCtx(); }}; created.push(c); return c; }};\n"
            "const CIV6_UNIT_ICON_ATLAS = {naturalWidth: 128, naturalHeight: 128}, CIV6_UNIT_ICON_ATLAS_READY = true;\n"
            "const CIV6_UNIT_ICON_COLUMNS = 2, CIV6_UNIT_ICON_CELL = 64, CIV6_UNIT_ICON_ALPHA_FLOOR = 16;\n"
            "const CIV6_UNIT_ICON_INDEX = new Map([['warrior', 0], ['archer', 1]]);\n"
            "const CIV6_UNIT_ICON_BOXES = new Map(), CIV6_UNIT_ICON_CACHE = new Map();\n"
            "const CIV6_FLAG_PLATE_ATLAS = {naturalWidth: 64, naturalHeight: 32};\n"
            "const CIV6_FLAG_PLATE_STYLES = ['base', 'naval'], CIV6_FLAG_PLATE_ALPHA_FLOOR = 16, CIV6_FLAG_PLATE_TOLERANCE = 0.01;\n"
            "let CIV6_FLAG_PLATE_REACH = 1;\n"
            "const CIV6_FLAG_PLATE_SHAPES = new Map(), CIV6_FLAG_PLATE_TINTS = new Map();\n"
            "const civ6FlagPlateShape = s => ({rows: []}), civ6FlagPlateDecimate = p => p, civ6FlagPlateSeat = () => ({});\n"
            "const WORLD_WONDER_MAX_SUPERSAMPLE = 3, WORLD_WONDER_SPRITE_SIZE = 100, WORLD_WONDER_SPRITE_CENTER = 50;\n"
            "const WORLD_WONDER_OUTLINE_RADIUS = 2, WORLD_WONDER_KEYLINE_RADIUS = 1;\n"
            "const WORLD_WONDER_KEYLINE_COLOR = '#000', WORLD_WONDER_OUTLINE_COLOR = '#fc0';\n"
            "const WORLD_WONDER_SPRITE_PIXEL_BUDGET = 25000, WORLD_WONDER_SPRITE_CACHE = new Map();\n"
            "let worldWonderSpritePixels = 0;\n"
            "const PLANET_EMPIRE_LABELS = {sprites: new Map(), spriteDpr: 2};\n"
            + fns + "\n"
            "measureCiv6UnitIconBoxes();\n"
            "const unitSheetZeroed = created.at(-1).width === 0 && created.at(-1).height === 0;\n"
            "measureCiv6FlagPlates();\n"
            "const flagSheetZeroed = created.at(-1).width === 0 && created.at(-1).height === 0;\n"
            "const firstIcon = civ6UnitIconSprite('warrior', '#000000');\n"
            "for (let i = 1; i <= 105; i++) civ6UnitIconSprite('warrior', '#' + i);\n"
            "const iconSizeLean = CIV6_UNIT_ICON_CACHE.size;\n"
            "const firstIconEvictedZeroed = firstIcon.width === 0 && firstIcon.height === 0;\n"
            "const keepFlag = civ6UnitFlagPlate('base', '#keep');\n"
            "const evictFlag = civ6UnitFlagPlate('base', '#evict');\n"
            "const inMemory = [firstIcon, keepFlag].map(c => !!c.asked?.willReadFrequently);\n"
            "civ6UnitFlagPlate('base', '#keep');\n"
            "for (let i = 0; i < 47; i++) civ6UnitFlagPlate('base', '#f' + i);\n"
            "const flagSizeLean = CIV6_FLAG_PLATE_TINTS.size;\n"
            "const keepFlagLive = keepFlag.width === 32, evictFlagZeroed = evictFlag.width === 0 && evictFlag.height === 0;\n"
            "const firstLabel = planetEmpireLabelSprite('ROME', '#fff', 12);\n"
            "for (let i = 0; i < 125; i++) planetEmpireLabelSprite('CIV' + i, '#fff', 12);\n"
            "const labelSizeLean = PLANET_EMPIRE_LABELS.sprites.size;\n"
            "const firstLabelZeroed = firstLabel.canvas.width === 0 && firstLabel.canvas.height === 0;\n"
            "const surviving = [...PLANET_EMPIRE_LABELS.sprites.values()];\n"
            "DPR = 3; planetEmpireLabelSprite('NEW', '#fff', 12);\n"
            "const dprClearedAll = surviving.every(s => s.canvas.width === 0 && s.canvas.height === 0);\n"
            "const ssLean = worldWonderSupersample(3);\n"
            "lean = false; const ssFull = worldWonderSupersample(3);\n"
            "created.length = 0;\n"
            "const w1 = worldWonderOutlinedSprite('pyramids', () => {}, {}, 1, 1);\n"
            "const tempCanvasesZeroed = created.filter(c => c !== w1).every(c => c.width === 0 && c.height === 0);\n"
            "const w2 = worldWonderOutlinedSprite('colossus', () => {}, {}, 1, 1);\n"
            "const w3 = worldWonderOutlinedSprite('oracle', () => {}, {}, 1, 1);\n"
            "const wonderEvictedZeroed = w1.width === 0 && w1.height === 0 && w2.width === 100 && w3.width === 100;\n"
            "console.log(JSON.stringify({unitSheetZeroed, flagSheetZeroed, iconSizeLean, firstIconEvictedZeroed,\n"
            "  flagSizeLean, keepFlagLive, evictFlagZeroed, labelSizeLean, firstLabelZeroed, dprClearedAll,\n"
            "  ssLean, ssFull, tempCanvasesZeroed, wonderEvictedZeroed, inMemory}));\n"
        )
        self.assertTrue(out["unitSheetZeroed"])
        self.assertTrue(out["flagSheetZeroed"])
        self.assertEqual(out["iconSizeLean"], 96)
        self.assertTrue(out["firstIconEvictedZeroed"])
        self.assertEqual(out["flagSizeLean"], 48)
        self.assertTrue(out["keepFlagLive"])
        self.assertTrue(out["evictFlagZeroed"])
        self.assertEqual(out["labelSizeLean"], 120)
        self.assertTrue(out["firstLabelZeroed"])
        self.assertTrue(out["dprClearedAll"])
        self.assertEqual(out["ssLean"], 2)
        self.assertEqual(out["ssFull"], 3)
        self.assertTrue(out["tempCanvasesZeroed"])
        self.assertTrue(out["wonderEvictedZeroed"])
        # A flag's picture is painted on a canvas in memory. From one that is not, each
        # icon and plate was fetched back from the graphics processor for it: 5 ms a flag.
        self.assertEqual(out["inMemory"], [True, True])
        # No canvas of the whole mark atlas (38-67 MB) to upload squares of.
        self.assertNotIn("UNPACK_SKIP_PIXELS", function("app.js", "planetGpuMapMarks"))

    def test_planet_empire_label_layer_skip_and_ocean_stops(self):
        app_src = (ASSETS / "app.js").read_text(encoding="utf-8")
        stops_block = app_src[
            app_src.index("const PLANET_GPU_OCEAN_STOPS"):
            app_src.index("function drawPlanetGpuMap(")
        ]
        out = node(
            "let lean = true; const leanEffects = () => lean;\n"
            "const DPR = 1, PLANET_CITY_STATE_NAME_SCALE = 0.85, PLANET_EMPIRE_LABEL_MIN_RADIUS = 50;\n"
            "const PLANET_EMPIRE_LABELS = {settling: true};\n"
            "const PARCH_SPHERE = ['#112233', '#445566', '#778899', '#aabbcc'];\n"
            "const rgbOf = h => [parseInt(h.slice(1,3),16), parseInt(h.slice(3,5),16), parseInt(h.slice(5,7),16)];\n"
            "let labelCreates = 0, labelDraws = 0;\n"
            "const cv = {width: 1200, height: 800, after() {}};\n"
            "const document = {createElement() { labelCreates++; return {width: 0, height: 0, style: {}, setAttribute() {},\n"
            "  getContext: () => ({setTransform() {}, clearRect() {}})}; }};\n"
            "const PLANET_GPU = {canvas: {style: {cssText: 'x', display: 'block'}}, labels: null};\n"
            "const cam = {scale: 1.5}, state = {view_player: null};\n"
            "const tileSight = () => ({turnVisible: new Set()});\n"
            "const drawPlanetEmpireLabels = () => { labelDraws++; };\n"
            + function("app.js", "planetGpuHide") + "\n}\n"
            + function("app.js", "paintPlanetEmpireLabelLayer") + "\n}\n"
            + stops_block + "\n"
            "paintPlanetEmpireLabelLayer({}, 200, 100, 100);\n"
            "const skippedZoomIn = labelCreates === 0 && !PLANET_GPU.labels && !PLANET_EMPIRE_LABELS.settling;\n"
            "cam.scale = 0.4; paintPlanetEmpireLabelLayer({}, 30, 100, 100);\n"
            "const skippedSmallRadius = labelCreates === 0;\n"
            "paintPlanetEmpireLabelLayer({}, 200, 100, 100);\n"
            "const createdOnOverview = labelCreates === 1 && labelDraws === 1 && PLANET_GPU.labels.canvas.width === 1200;\n"
            "cam.scale = 1.5; paintPlanetEmpireLabelLayer({}, 200, 100, 100);\n"
            "const shrunkOnZoomIn = PLANET_GPU.labels.canvas.style.display === 'none' && PLANET_GPU.labels.canvas.width === 1 && PLANET_GPU.labels.canvas.height === 1;\n"
            "cam.scale = 0.4; paintPlanetEmpireLabelLayer({}, 200, 100, 100);\n"
            "planetGpuHide();\n"
            "const shrunkOnHide = PLANET_GPU.labels.canvas.style.display === 'none' && PLANET_GPU.labels.canvas.width === 1;\n"
            "const s1 = planetGpuOceanStops(true), s2 = planetGpuOceanStops(true);\n"
            "const p1 = planetGpuOceanStops(false), p2 = planetGpuOceanStops(false);\n"
            "console.log(JSON.stringify({skippedZoomIn, skippedSmallRadius, createdOnOverview, shrunkOnZoomIn, shrunkOnHide,\n"
            "  specSame: s1 === s2 && s1 instanceof Float32Array && s1.length === 12,\n"
            "  parchSame: p1 === p2 && p1 instanceof Float32Array && p1.length === 12 && Math.abs(p1[0] - 0x11/255) < 1e-6}));\n"
        )
        for k, v in out.items():
            self.assertTrue(v, k)

    def test_wave8_stack_slots_cache_and_p10_city_index(self):
        app_src = (ASSETS / "app.js").read_text(encoding="utf-8")
        standings_src = (ASSETS / "app_standings.js").read_text(encoding="utf-8")
        stack_block = app_src[
            app_src.index("const UNIT_STACK_BASE_SLOTS ="):
            app_src.index("function strategicUnitStackPlacement(")
        ]
        p10_block = standings_src[
            standings_src.index("let P10_CITY_INDEX_LIST ="):
            standings_src.index("function p10HappinessRow(")
        ]
        out = node(
            "let keyCalls = 0;\n"
            "const key = p => { keyCalls++; return p[0] + ',' + p[1]; };\n"
            "const UNIT_STACK_SINGLE_SLOT = {x: 0, y: 0, r: 1};\n"
            "const unitStackIdOrder = (a, b) => a.id - b.id;\n"
            "const unitStackSlots = n => Array.from({length: n}, (_, i) => ({x: i + 1, y: 0, r: 0.8}));\n"
            "const easeIO = t => t;\n"
            "const anim = {slotMoves: new Map()};\n"
            + stack_block + "\n"
            "let state = {cities: [{id: 10, name: 'Rome'}, {id: 20, name: 'Athens'}]};\n"
            + p10_block + "\n"
            "const empty = strategicUnitStackSlots([], 100);\n"
            "const units = [{id: 1, pos: [2, 3]}, {id: 2, pos: [2, 3]}, {id: 3, pos: [5, 5]}];\n"
            "const s1 = strategicUnitStackSlots(units, 100);\n"
            "const keysAfter1 = keyCalls;\n"
            "const s2 = strategicUnitStackSlots(units, 200);\n"
            "const keysAfter2 = keyCalls;\n"
            "anim.slotMoves.set(1, {from: {x: 0, y: 0, r: 1}, t0: 100, dur: 100});\n"
            "const sAnim = strategicUnitStackSlots(units, 150);\n"
            "const sAfter = strategicUnitStackSlots(units, 250);\n"
            "const sFinal = strategicUnitStackSlots(units, 300);\n"
            "const c1 = p10HappinessCity({p10_amenity_city: 20});\n"
            "const cMiss = p10HappinessCity({p10_amenity_city: 99});\n"
            "const cNull = p10HappinessCity({p10_amenity_city: null});\n"
            "state = {cities: [{id: 20, name: 'Sparta'}]};\n"
            "const c2 = p10HappinessCity({p10_amenity_city: 20});\n"
            "console.log(JSON.stringify({\n"
            "  emptyOk: empty === EMPTY_UNIT_STACK_SLOTS && empty.size === 0,\n"
            "  sameCached: s1 === s2 && keysAfter1 === 3 && keysAfter2 === 3,\n"
            "  animCloned: sAnim !== s1 && Math.abs(sAnim.get(1).x - 0.5) < 1e-9 && s1.get(1).x === 1,\n"
            "  expiredReturnsBase: anim.slotMoves.size === 0 && sAfter.get(1).x === 1 && sFinal === s1,\n"
            "  p10Ok: c1?.name === 'Athens' && cMiss === null && cNull === null && c2?.name === 'Sparta',\n"
            "}));\n"
        )
        for k, v in out.items():
            self.assertTrue(v, k)

    def test_wave8_lean_blurs_nameplate_width_cache_and_globe_culling(self):
        app_src = (ASSETS / "app.js").read_text(encoding="utf-8")
        out = node(
            "let lean = true; const leanEffects = () => lean;\n"
            "const YIELD_PLATE_SHADOW = 'rgba(0,0,0,.5)', YIELD_PLATE_FILL = '#111';\n"
            "let traced = 0, measureCalls = 0, maxBlur = 0, blurVal = 0;\n"
            "const traceYieldPlate = () => { traced++; };\n"
            "const cx = {font: '', fillStyle: '', strokeStyle: '', lineWidth: 0, textAlign: '', textBaseline: '',\n"
            "  shadowColor: '', shadowOffsetY: 0,\n"
            "  get shadowBlur() { return blurVal; },\n"
            "  set shadowBlur(v) { blurVal = v; if (v > maxBlur) maxBlur = v; },\n"
            "  save() {}, restore() {}, beginPath() {}, roundRect() {}, fill() {}, stroke() {},\n"
            "  fillRect() {}, fillText() {}, strokeText() {}, arc() {},\n"
            "  getTransform: () => ({a: 1, b: 0, c: 0, d: 1, e: 0, f: 0}),\n"
            "  measureText: s => { measureCalls++; return {width: s.length * 7}; }};\n"
            "const DPR = 1, SPEC = true;\n"
            "let cityPlateBoxes = [];\n"
            "const CITY_NAMEPLATE_WIDTHS = new Map();\n"
            "const state = {players: [{is_minor: false}]};\n"
            "const cityBannerColor = () => '#d44', pcol2 = () => '#fff', shade = c => c,\n"
            "      cityNameInk = (_, d) => d, cityGovernor = () => null;\n"
            + function("app.js", "drawYieldPlate") + "\n}\n"
            + function("app.js", "drawCityNameplate") + "\n}\n"
            "drawYieldPlate([{r: 5}, {r: 8}], 0, 0);\n"
            "const yieldLeanBlur = maxBlur;\n"
            "lean = false; drawYieldPlate([{r: 5}, {r: 8}], 0, 0);\n"
            "const yieldFullBlur = maxBlur;\n"
            "const city = {id: 1, owner: 0, name: 'Rome', is_capital: true, pop: 5, hp: 200};\n"
            "lean = true; maxBlur = 0;\n"
            "drawCityNameplate(city, 100, 100, 20);\n"
            "drawCityNameplate(city, 120, 100, 20);\n"
            "drawCityNameplate(city, 140, 100, 20);\n"
            "const plateLeanBlur = maxBlur, measuresAfter3 = measureCalls;\n"
            "lean = false; maxBlur = 0;\n"
            "drawCityNameplate(city, 140, 100, 20);\n"
            "const plateFullBlur = maxBlur, measuresAfter4 = measureCalls;\n"
            "console.log(JSON.stringify({traced, yieldLeanBlur, yieldFullBlur, plateLeanBlur, plateFullBlur,\n"
            "  measuresAfter3, measuresAfter4, boxes: cityPlateBoxes.length}));\n"
        )
        self.assertEqual(out["traced"], 2)
        self.assertEqual(out["yieldLeanBlur"], 0)
        self.assertGreater(out["yieldFullBlur"], 0)
        self.assertEqual(out["plateLeanBlur"], 0)
        self.assertEqual(out["plateFullBlur"], 7)
        self.assertEqual(out["measuresAfter3"], 1)
        self.assertEqual(out["measuresAfter4"], 1)
        self.assertEqual(out["boxes"], 4)
        planet = function("app.js", "drawPlanetMap")
        self.assertIn("const cullScreen = (!camera.chart || gpuMap) && planetGroundProjection() >= .999999;", planet)
        self.assertIn("if (cullScreen && (hit.center.x < -200 || hit.center.x > MAPW + 200 ||", planet)
        self.assertIn("if (cullScreen && (wx < -unitPad || wx > MAPW + unitPad || wy < -unitPad || wy > MAPH + unitPad)) continue;", planet)

    def test_wave10_responsive_fit_and_victory_tracker_fast_paths(self):
        out = node(
            "let lean = true, nowMs = 10000, styleReads = 0, fontWrites = 0, entryQueries = 0, propReads = 0;\n"
            "const leanEffects = () => lean;\n"
            "const performance = { now: () => nowMs };\n"
            "const getComputedStyle = () => { styleReads++; return {paddingLeft: '4px', paddingRight: '4px'}; };\n"
            "const responsiveTextRange = { selectNodeContents(){}, getBoundingClientRect: () => ({width: 30}) };\n"
            "const responsiveTypeFits = new WeakMap(), responsiveTypeRoots = new Set(), responsiveTypeWholeRoots = new Set();\n"
            "const responsiveTypeWholeAt = new WeakMap(), responsiveTypeSettling = new Set();\n"
            "const responsiveTypeColumnCells = new Map(); let responsiveTypeReady = true, responsiveTypeFrame = 0, responsiveTypeSettleTimer = 0;\n"
            "const RESPONSIVE_TYPE_WHOLE_EVERY_MS = 4000, RESPONSIVE_TYPE_SETTLE_MS = 4000;\n"
            "const setTimeout = () => 1, clearTimeout = () => {}, settleResponsiveType = () => {};\n"
            "const parent = { clientWidth: 100, clientHeight: 20 };\n"
            "const makeCell = () => {\n"
            "  let fs = '12px';\n"
            "  return { isConnected: true, textContent: '123', className: 'c', dataset: {}, parentElement: parent,\n"
            "    clientWidth: 80, clientHeight: 16, scrollWidth: 40, scrollHeight: 16,\n"
            "    style: { get fontSize() { return fs; }, set fontSize(v) { fontWrites++; fs = v; } } };\n"
            "};\n"
            "const cells = Array.from({length: 5}, makeCell);\n"
            "const rule = { min: 8, max: 12, parentWidth: true };\n"
            "const targets = new Map(cells.map(c => [c, rule]));\n"
            "const responsiveTextTargets = () => targets;\n"
            "const responsiveFitBox = () => '80,16,40,16,100,20';\n"
            "const responsiveFitHolds = (el, r) => responsiveTypeFits.has(el);\n"
            "const responsiveFitWithColumns = s => s;\n"
            + function("app.js", "responsiveFit") + "\n}\n"
            + function("app.js", "fitResponsiveType") + "\n}\n"
            "const hudColumnsThisPass = new Map(), recallHudFit = () => false, rememberHudFit = () => {};\n"
            "responsiveFit(cells, targets);\n"
            "const fitStats = {styleReads, fontWrites};\n"
            "const root = { isConnected: true };\n"
            "responsiveTypeWholeAt.set(root, nowMs);\n"
            "nowMs += 6000; styleReads = 0;\n"
            "responsiveTypeRoots.add(root); fitResponsiveType();\n"
            "const leanSkippedAt6s = styleReads === 0;\n"
            "nowMs += 7000; responsiveTypeRoots.add(root); fitResponsiveType();\n"
            "const leanRefitAt13s = styleReads === 1;\n"
            "lean = false; styleReads = 0; nowMs += 5000;\n"
            "responsiveTypeRoots.add(root); fitResponsiveType();\n"
            "const fullRefitAt5s = styleReads === 1;\n"
            "const DEDICATED_DISPLAY = false, DEDICATED_VICTORY_LEADERS = 2, DEFAULT_VICTORY_LEADERS = 3, VICTORY_TYPE_FLOOR = 8;\n"
            "let victoryTrackerRows = null, victoryTypeGuard = {key: '', stretch: new Map()};\n"
            "const victoryBandMetrics = () => ({line: 12, meter: 4, rowGap: 2, head: 14, headGap: 2, dot: 6, dotGap: 3});\n"
            "const victoryBandHeight = () => 40;\n"
            "const chooseVictoryLayout = () => ({columns: 1, rows: 2, type: 11});\n"
            "const victoryRailBox = () => ({width: 220, height: 300});\n"
            "const makeEntry = (name, focus) => ({ hidden: false, dataset: focus ? {victoryFocus: 'true'} : {},\n"
            "  querySelector: () => ({ textContent: name, scrollWidth: 50, clientWidth: 100 }) });\n"
            "const makeTrack = () => {\n"
            "  const list = [makeEntry('Rome', false), makeEntry('Greece', false), makeEntry('Egypt', true)];\n"
            "  return { querySelectorAll(s) { if (s === '.victory-entry') entryQueries++; return list; } };\n"
            "};\n"
            "const tracks = [makeTrack(), makeTrack()];\n"
            "const vStyle = {};\n"
            "const vHud = { dataset: {}, style: { getPropertyValue(k) { propReads++; return vStyle[k] || ''; }, setProperty(k, v) { vStyle[k] = v; } },\n"
            "  querySelector: s => s === '.hud-rail' ? {} : null,\n"
            "  querySelectorAll: s => s === '.victory-track' ? tracks : [] };\n"
            + function("app.js", "applyVictoryType") + "\n}\n"
            + function("app.js", "fitVictoryTracker") + "\n}\n"
            + function("app.js", "syncVictoryLeaderCapacity") + "\n}\n"
            "syncVictoryLeaderCapacity(vHud);\n"
            "const queries1 = entryQueries, props1 = propReads;\n"
            "syncVictoryLeaderCapacity(vHud);\n"
            "const queries2 = entryQueries - queries1, props2 = propReads - props1;\n"
            "console.log(JSON.stringify({fitStats, leanSkippedAt6s, leanRefitAt13s, fullRefitAt5s, queries1, queries2, props1, props2}));\n"
        )
        # 5 siblings share 1 parent -> 1 getComputedStyle call; all already at 12px -> 0 fontSize writes!
        self.assertEqual(out["fitStats"], {"styleReads": 1, "fontWrites": 0})
        self.assertTrue(out["leanSkippedAt6s"])
        self.assertTrue(out["leanRefitAt13s"])
        self.assertTrue(out["fullRefitAt5s"])
        # 2 tracks -> exactly 2 .victory-entry queries per sync (not 6!), and memoized applyVictoryType does 1 column check on steady sync.
        self.assertEqual(out["queries1"], 2)
        self.assertEqual(out["queries2"], 2)
        self.assertLessEqual(out["props2"], 1)

    def test_wave11_webgl_shader_gating_aniso_cap_and_instance_subdata(self):
        app_src = (ASSETS / "app.js").read_text(encoding="utf-8")
        shaders = (ASSETS / "app_palette.js").read_text(encoding="utf-8")
        fs = shaders[shaders.index("const PLANET_GPU_MAP_GROUND_FS ="):shaders.index("const PLANET_GPU_MAP_OCEAN_VS =")]
        self.assertIn("if (uInk > .5)", fs)
        self.assertIn("dFdx(markUv)", fs)
        self.assertIn("if (vMarkSlot.z > 0.)", fs)
        self.assertIn("textureGrad(uMarks, markUv, markDx, markDy)", fs)
        out = node(
            "let lean = true; const leanEffects = () => lean;\n"
            "let anisoSet = [];\n"
            "const glTex = { TEXTURE_MIN_FILTER: 1, LINEAR_MIPMAP_LINEAR: 2, TEXTURE_MAG_FILTER: 3, LINEAR: 4,\n"
            "  TEXTURE_WRAP_S: 5, TEXTURE_WRAP_T: 6, CLAMP_TO_EDGE: 7,\n"
            "  createTexture: () => ({}), bindTexture(){}, texParameteri(){},\n"
            "  getExtension: () => ({TEXTURE_MAX_ANISOTROPY_EXT: 99, MAX_TEXTURE_MAX_ANISOTROPY_EXT: 100}),\n"
            "  getParameter: () => 16,\n"
            "  texParameterf: (t, p, v) => { anisoSet.push(v); } };\n"
            + function("app.js", "planetGpuMapTexture") + "\n}\n"
            "planetGpuMapTexture(glTex, 0); lean = false; planetGpuMapTexture(glTex, 0);\n"
            "const PLANET_STRATEGIC_DETAIL_SCALE = 0.3;\n"
            "const PLANET_GPU_RGB_HEX = new Map();\n"
            "const tileGroundColor = t => t.c, rgbOf = h => h === '#112233' ? [17,34,51] : [68,85,102];\n"
            "let bufData = 0, bufSub = 0;\n"
            "const glBuf = { ARRAY_BUFFER: 1, DYNAMIC_DRAW: 2, bindBuffer(){},\n"
            "  bufferData() { bufData++; }, bufferSubData() { bufSub++; } };\n"
            "let state = {turn: 1}, TMAP = new Map([['0,0', {c: '#112233'}], ['1,0', {c: '#112233'}]]);\n"
            "const map = { cells: [{}, {}], cellKeys: ['0,0', '1,0'], dynamicBuffer: {}, marks_: null, instances: null };\n"
            "const frame = { scale: 1, visible: new Set(['0,0', '1,0']), spectator: true };\n"
            + lined_up_lists() + function("app.js", "planetGpuMapInstances") + "\n}\n"
            "planetGpuMapInstances(glBuf, map, frame);\n"
            "const after1 = {bufData, bufSub};\n"
            "state = {turn: 2}; TMAP = new Map([['0,0', {c: '#112233'}], ['1,0', {c: '#112233'}]]);\n"
            "planetGpuMapInstances(glBuf, map, frame);\n"
            "const after2Unchanged = {bufData, bufSub};\n"
            "state = {turn: 3}; TMAP = new Map([['0,0', {c: '#445566'}], ['1,0', {c: '#112233'}]]);\n"
            "planetGpuMapInstances(glBuf, map, frame);\n"
            "const after3Changed = {bufData, bufSub};\n"
            "console.log(JSON.stringify({anisoSet, after1, after2Unchanged, after3Changed}));\n"
        )
        self.assertEqual(out["anisoSet"], [2, 8])
        self.assertEqual(out["after1"], {"bufData": 1, "bufSub": 0})
        self.assertEqual(out["after2Unchanged"], {"bufData": 1, "bufSub": 0})
        self.assertEqual(out["after3Changed"], {"bufData": 1, "bufSub": 1})

    def test_wave11_minimap_bg_cache_batched_stars_and_palette_memo(self):
        palette_src = (ASSETS / "app_palette.js").read_text(encoding="utf-8")
        pal_block = palette_src[palette_src.index("function shade("):palette_src.index("function clothMat(")]
        out = node(
            pal_block + "\n"
            "const r1 = rgbOf('#5e9440'), r2 = rgbOf('#5e9440');\n"
            "const palOk = r1 === r2 && r1[0] === 0x5e && shade('#5e9440', 0.5) === shade('#5e9440', 0.5)\n"
            "  && tone('#5e9440', 1.2) === tone('#5e9440', 1.2) && litBase('#101010') === litBase('#101010');\n"
            "let hashCalls = 0, starFills = 0, starRects = 0;\n"
            "const SKY_BUBBLE_LY = 1, LIGHT_YEAR = 1, MAPW = 800, MAPH = 600;\n"
            "const knowsNeighbourhood = () => false, skyFade = () => 0;\n"
            "const hash2 = (a, b) => { hashCalls++; return ((a * 37 + b * 17) % 97) / 97; };\n"
            "const starsAt = [];\n"
            "const cx = { fillStyle: '', globalAlpha: 1, save(){}, restore(){},\n"
            "  fillRect(x, y, w, h){ starRects++; starsAt.push([x + w / 2, y + h / 2]); } };\n"
            "let SKY_STAR_BUCKETS = null, PLANET_GPU = null;\n"
            "const planetEarthCenter = () => [400, 300];\n"
            + function("app.js", "drawSkyStars") + "\n}\n"
            "drawSkyStars(1, 100);\n"
            "const star1 = {hashCalls, starFills, starRects};\n"
            "drawSkyStars(1, 100);\n"
            "const star2 = {hashCalls, starFills, starRects};\n"
            # Over the GPU's globe a star on its disc is left out, and only such a star.
            "const everyStar = starsAt.slice(0, 130); starsAt.length = 0;\n"
            "PLANET_GPU = {mapActive: true}; drawSkyStars(1, 100);\n"
            "const offDisc = everyStar.filter(([x, y]) => Math.hypot(x - 400, y - 300) > 100);\n"
            "const starsRound = {same: JSON.stringify(starsAt) === JSON.stringify(offDisc), left: starsAt.length};\n"
            "PLANET_GPU = {mapActive: false}; starsAt.length = 0; drawSkyStars(1, 100);\n"
            "starsRound.bare = starsAt.length;\n"
            "const PARCH = '#d8c184', TERRITORY_TINT_SCALE = 1, AZIMUTHAL_MINI_SQUARE_HALF = 1.9, AZIMUTHAL_MINI_FILL_CHUNK = 48;\n"
            "const MAP_CIV_HIERARCHY = {minimapCityState: 0.35, minimapMajor: 0.45, cityStateMarker: 0.8};\n"
            "const key = p => p.join(','), tileGroundColor = t => t.c, cityBannerColor = () => '#ff0000', ownerIsCityState = () => false;\n"
            "const leanEffects = () => true;\n"
            + function("app.js", "planetMiniCellColor") + "\n}\n"
            "const reuse = [0, 0, 0];\n"
            "const cOut = planetMiniCellColor({pos:[0,0], c:'#5e9440', owner:0}, new Set(['0,0']), true, reuse);\n"
            "const colorInPlace = cOut === reuse && Math.round(cOut[0]) > 100;\n"
            "let bgFills = 0, bgRects = [], mainDraws = 0, DPR = 1, basisX = 1;\n"
            "const planetMiniRgbStyle = packed => '#' + packed.toString(16).padStart(6, '0');\n"
            "const makeMiniCtx = (isBg) => ({ fillStyle:'', strokeStyle:'', lineWidth:1, lineJoin:'', globalAlpha:1,\n"
            "  setTransform(){}, fillRect(){ if (isBg) bgRects.push(this.fillStyle); }, save(){}, restore(){}, beginPath(){}, clip(){}, rect(){}, arc(){}, closePath(){},\n"
            "  fill(){ if (isBg) bgFills++; }, stroke(){}, drawImage(){ mainDraws++; } });\n"
            "let mx2 = makeMiniCtx(false);\n"
            "const document = { createElement: () => ({ width:0, height:0, getContext: () => makeMiniCtx(true) }) };\n"
            "const planetReady = () => true, planetMap = () => true, syncMiniCanvas = () => ({width:200, height:200});\n"
            "const planetMiniProjection = (w, h) => ({kind:'azimuthal', width:w, height:h, half:100, centerX:100, centerY:100,\n"
            "  basis:{out:[basisX,0,0], right:[0,1,0], up:[0,0,1]}});\n"
            "const tileSight = () => ({turnVisible: new Set(['0,0'])});\n"
            "const entry = {key:'0,0', cell:{center:[1,0,0]}, tile:null, color:null};\n"
            "const sea = ['5,5', '6,6'].map(key => ({key, cell:{center:[1,0,0]}, tile:null, color:null}));\n"
            "const idx = {entries:[sea[0], entry, sea[1]], coloured:null};\n"
            "const planetMiniCellIndex = () => idx, planetMiniClipPath = () => {}, planetMiniOutlinePath = () => {};\n"
            "const planetMiniCornerScreen = () => ({}), planetMiniCellShows = () => true, planetMiniCellPath = () => {};\n"
            "const planetMiniSeams = index => ({shown: new Int32Array(index.entries.length)}), planetMiniPatchPath = () => true;\n"
            "const dot3 = () => 1, drawPlanetMiniNaturalWonderPerimeters = () => {}, drawPlanetMiniViewportFootprint = () => {}, drawMiniFallout = () => {};\n"
            "const PLANET = {cells: new Map()}, anim = {blasts: []};\n"
            "let state = {view_player: null, cities: []}, TMAP = new Map([['0,0', {pos:[0,0], c:'#5e9440', owner:null}]]);\n"
            "let PLANET_MINI_BG = null;\n"
            + lined_up_lists() + function("app.js", "drawPlanetMini") + "\n}\n"
            "drawPlanetMini();\n"
            "const mini1 = {bgFills, mainDraws};\n"
            "state = {view_player: null, cities: []}; TMAP = new Map([['0,0', {pos:[0,0], c:'#5e9440', owner:null}]]);\n"
            "drawPlanetMini();\n"
            "const mini2Cached = {bgFills, mainDraws};\n"
            "basisX = 0.8; drawPlanetMini();\n"
            "const mini3Rotated = {bgFills, mainDraws};\n"
            "state = {view_player: null, cities: []}; TMAP = new Map([['0,0', {pos:[0,0], c:'#12305c', owner:0}]]);\n"
            "drawPlanetMini();\n"
            "const mini4Recolored = {bgFills, mainDraws};\n"
            "console.log(JSON.stringify({palOk, star1, star2, starsRound, colorInPlace, mini1, mini2Cached, mini3Rotated, mini4Recolored, bgRects}));\n"
        )
        self.assertTrue(out["palOk"])
        self.assertTrue(out["colorInPlace"])
        self.assertEqual(out["star1"], {"hashCalls": 520, "starFills": 0, "starRects": 130})
        self.assertEqual(out["star2"], {"hashCalls": 520, "starFills": 0, "starRects": 260})
        self.assertTrue(out["starsRound"]["same"])
        self.assertTrue(0 < out["starsRound"]["left"] < 130)
        self.assertEqual(out["starsRound"]["bare"], 130)
        self.assertEqual(out["mini1"], {"bgFills": 1, "mainDraws": 1})
        self.assertEqual(out["mini2Cached"], {"bgFills": 1, "mainDraws": 2})
        self.assertEqual(out["mini3Rotated"], {"bgFills": 2, "mainDraws": 3})
        self.assertEqual(out["mini4Recolored"], {"bgFills": 3, "mainDraws": 4})
        # The commonest colour of the square is laid under the rest, not drawn cell by cell.
        self.assertEqual(out["bgRects"], ["#07110f", "#d8c184"] * 3)

    def test_a_minimap_cell_off_the_square_is_not_drawn(self):
        out = node(
            "const AZIMUTHAL_MINI_SQUARE_HALF = 1.994, dot3 = () => 0;\n"
            + cut("app_setup.js", MINI_CORNERS, SHED) +
            "const projection = {kind:'azimuthal', half:50, centerX:60, centerY:50, basis:{out:[0,0,1], right:[1,0,0], up:[0,1,0]}};\n"
            "let PLANET = null;\n"
            # The point of the globe the chart puts at (x, y).
            "const from = ([x, y]) => { const dx = (x - 60) / 50 * 1.994, dy = (50 - y) / 50 * 1.994, a = Math.hypot(dx, dy);\n"
            "  return a ? [Math.sin(a) * dx / a, Math.sin(a) * dy / a, Math.cos(a)] : [0, 0, 1]; };\n"
            "const antipode = [0, 0, -1];\n"
            "const shows = points => { PLANET = {corners: points.flatMap(p => p === antipode ? p : from(p))};\n"
            "  return planetMiniCellShows({cell:{ids:points.map((_, i) => i)}}, projection, planetMiniCornerScreen(projection)); };\n"
            "console.log(JSON.stringify({\n"
            "  inside: shows([[50,50],[53,50],[52,53]]), over: shows([[8,40],[12,40],[10,44]]), covering: shows([[60,-28],[-6,88],[126,88]]),\n"
            "  left: shows([[2,40],[7,40],[5,44]]), right: shows([[112,40],[118,40],[115,44]]),\n"
            "  above: shows([[60,-9],[63,-9],[61,-4]]), below: shows([[60,102],[63,102],[61,109]]), antipode: shows([[50,50],antipode,[52,53]]),\n"
            "}));\n"
        )
        self.assertEqual([name for name, seen in out.items() if seen], ["inside", "over", "covering"])

    def test_a_border_is_stroked_as_the_lines_its_edges_make(self):
        out = node(
            function("app.js", "planetFrontierRuns") + "\n}\n"
            "const lane = edges => { const corners = new Map(); for (const e of edges) for (const id of [e.ia, e.ib])\n"
            "  corners.has(id) ? corners.get(id).push(e) : corners.set(id, [e]); return {corners}; };\n"
            "const E = (ia, ib, weight = 1) => ({ia, ib, weight});\n"
            "const walk = (edges, all = edges) => planetFrontierRuns(lane(all), edges).map(run =>\n"
            "  run.map(([e, back]) => back ? [e.ib, e.ia] : [e.ia, e.ib]));\n"
            "const heavy = [E(1,2), E(3,4)], light = [E(2,3,.5)];\n"
            "let seed = 5; const rnd = n => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) % n;\n"
            "let broken = 0, lost = 0;\n"
            "for (let round = 0; round < 200; round++) {\n"
            "  const edges = []; for (let i = 0; i < 14; i++) { const a = rnd(12), b = rnd(12); if (a !== b) edges.push(E(a, b)); }\n"
            "  const runs = planetFrontierRuns(lane(edges), edges);\n"
            "  const met = runs.flat().map(([e]) => e); if (met.length !== edges.length || new Set(met).size !== edges.length) lost++;\n"
            "  for (const run of runs) for (let i = 1; i < run.length; i++) {\n"
            "    const [p, pb] = run[i-1], [q, qb] = run[i]; if ((pb ? p.ia : p.ib) !== (qb ? q.ib : q.ia)) broken++; }\n"
            "}\n"
            "console.log(JSON.stringify({ring: walk([E(1,2), E(3,2), E(3,1)]), open: walk([E(5,6), E(6,7), E(4,5)]),\n"
            "  fork: walk([E(1,2), E(2,3), E(2,4)]).length, split: walk(heavy, [...heavy, ...light]).length, broken, lost}));\n"
        )
        self.assertEqual(out["ring"], [[[1, 2], [2, 3], [3, 1]]])
        self.assertEqual(out["open"], [[[4, 5], [5, 6], [6, 7]]])
        self.assertEqual((out["fork"], out["split"]), (3, 2), "a corner of three, or one of another weight, joined two lines")
        self.assertEqual((out["broken"], out["lost"]), (0, 0))

    def test_empire_names_kept_from_the_turn_before_are_the_ones_found_afresh(self):
        setup = (ASSETS / "app_setup.js").read_text(encoding="utf-8")
        out = node(
            "const PLANET_EMPIRE_LABEL_SPLIT_REACH = -2, key = p => p.join(',');\n"
            "const SIDE = 14, cells = new Map(); let found = 0;\n"
            "for (let x = 0; x < SIDE; x++) for (let y = 0; y < SIDE; y++)\n"
            "  cells.set(`${x},${y}`, {center:[x / SIDE, y / SIDE, .5], nbrs:[[1,0],[-1,0],[0,1],[0,-1]].map(([a,b]) => `${x+a},${y+b}`)});\n"
            "const PLANET = {cells};\n"
            "const planetGroundMiddle = members => { found++; const m = [0,0,0]; for (const {cell} of members) cell.center.forEach((v, i) => m[i] += v / members.length);\n"
            "  return {spot:m, reach:1}; };\n"
            "let state = {players:[0,1,2,3].map(id => ({civ:`Civ ${id}`, is_minor:id > 2, is_barbarian:id === 1}))};\n"
            + setup[setup.index("let PLANET_EMPIRE_GROUND = null;"):setup.index("function planetEmpireLabelSpots(")]
            + function("app_setup.js", "planetEmpireLabelSpots") + "\n}\n" + function("app_setup.js", "planetEmpireGroundSpots") + "\n}\n"
            "let seed = 9; const rnd = n => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) % n;\n"
            "const owner = () => [null, 0, 1, 2, 3][rnd(5)], said = spots => spots.map(s => [s.owner, s.name, s.minor, s.size,\n"
            "  ...s.spot.map(v => v.toFixed(9))].join()).sort().join('|');\n"
            "let tiles = [...cells.keys()].map(at => ({pos:at.split(',').map(Number), owner:owner()})), wrong = 0, keptWork = 0, freshWork = 0;\n"
            "for (let turn = 0; turn < 120; turn++) {\n"
            "  if (turn) { const next = tiles.slice(), changed = [];\n"
            "    for (let i = 0; i < rnd(4); i++) { const at = rnd(next.length); next[at] = {...next[at], owner:owner()}; changed.push(at); }\n"
            "    Object.defineProperties(next, {_prevTiles:{value:tiles}, _changedIndices:{value:changed}}); tiles = next; }\n"
            "  if (turn % 25 === 24) continue;\n"  # a turn the names were not asked for: the next cannot build on it
            "  state = {...state, map:{tiles}};\n"
            "  found = 0; const kept = said(planetEmpireLabelSpots(null, true, .1)); keptWork += found;\n"
            "  const held = PLANET_EMPIRE_GROUND; PLANET_EMPIRE_GROUND = null;\n"
            "  found = 0; if (said(planetEmpireLabelSpots(null, true, .1)) !== kept) wrong++; freshWork += found; PLANET_EMPIRE_GROUND = held;\n"
            "}\n"
            "const seen = new Set(['0,0', '0,1']); state.map.tiles[0].owner = state.map.tiles[1].owner = 2;\n"
            "const seat = planetEmpireLabelSpots(seen, false, .1).map(s => [s.owner, s.size]);\n"
            "console.log(JSON.stringify({wrong, saved: keptWork < freshWork * .7, seat, keptForSeat: PLANET_EMPIRE_GROUND.tiles}));\n"
        )
        self.assertEqual(out, {"wrong": 0, "saved": True, "seat": [[2, 2]], "keptForSeat": None})

    def test_wave12_sky_bodies_cache_offcanvas_reject_belt_batch_and_skynav_reuse(self):
        out = node(
            "const state = {};\n"
            "const SKY_RUNG_ORDER = {chart:0, alone:1, eye:2, glass:3, space:4};\n"
            "const SKY_SYSTEM = [{id:'earth', rung:'eye'}, {id:'sun', rung:'eye', floor:3, size:109}, {id:'mars', rung:'eye', floor:2, size:0.53}];\n"
            "const SKY_STARS = [{id:'sirius', kind:'star', rung:'glass', floor:1, size:0.01}];\n"
            "const exoBody = {id:'exo', rung:'space', floor:2, size:1};\n"
            "let curRung = 'space';\n"
            "const skyRung = () => curRung, skyExoBody = () => exoBody;\n"
            + function("app.js", "visibleSkyBodies") + "\n}\n"
            "const v1 = visibleSkyBodies(), v2 = visibleSkyBodies();\n"
            "curRung = 'eye'; const v3 = visibleSkyBodies();\n"
            "curRung = 'space';\n"
            "let hashCalls = 0, beltFills = 0, beltRects = 0;\n"
            "const SKY_BELT = {inner: 2.06, outer: 3.28, count: 40}, AU = 100;\n"
            "const SKY_SUN = {id:'sun'}, skyRungAtLeast = () => true, skyStageSpan = () => 1000;\n"
            "const skyFade = (v, lo, hi) => Math.max(0, Math.min(1, (v - lo) / (hi - lo))), skyBodyPos = b => [50000, 50000];\n"
            "const hash2 = (a, b) => { hashCalls++; return ((a * 31 + b * 17) % 97) / 97; };\n"
            "const cx = { globalAlpha: 1, fillStyle: '', save(){}, restore(){}, beginPath(){},\n"
            "  rect(){ beltRects++; }, fill(){ beltFills++; } };\n"
            + function("app.js", "drawSkyBelt") + "\n}\n"
            "drawSkyBelt(1, 0, 0, 1); const b1 = {hashCalls, beltFills, beltRects};\n"
            "drawSkyBelt(1, 0, 0, 1); const b2 = {hashCalls, beltFills, beltRects};\n"
            "let placedIds = [], scaleStopCalls = 0, dockCalls = 0, ladderWrites = 0;\n"
            "const MAPW = 800, MAPH = 600, SKY_BUBBLE_LY = 10, LIGHT_YEAR = 1e6;\n"
            "const SKY_EARTH = {id:'earth', floor:2, size:1, separation:100};\n"
            "const skyAlone = () => false, skyCrews = () => ({satellite:[], moon:[], mars:[], expedition:[]});\n"
            "const knowsNeighbourhood = () => true, skyLabelReset = () => {}, drawSkyNeighbourhood = () => {};\n"
            "const drawSkyOrbits = () => {}, drawSkyBall = () => {}, skySunDirection = () => ({x:0,y:0});\n"
            "const skyOnCanvas = () => false;\n"
            "const skyPlacement = (b, r, cx0, cy0) => { placedIds.push(b.id); return {...b, x:cx0 + 50000*r, y:cy0 + 50000*r, r:2}; };\n"
            "const activeSkyLaunches = () => [], drawSkyExpeditions = () => {}, drawSkySatellites = () => {};\n"
            "const drawSkyLaunches = () => {}, drawSkyScale = () => {}, skyDepth = () => 0;\n"
            "const performance = { now: () => 0 };\n"
            + function("app.js", "drawPlanetSky") + "\n}\n"
            "drawPlanetSky({chart:false}, 200, 400, 300);\n"
            "let SKY_NAV_UP = true, SKY_NAV_KEY = 'earth/Earth,system/Solar System', SKY_NAV_MARK = 'world:earth', SKY_NAV_SPAN = '10 km';\n"
            "let _lv = '500';\n"
            "const skyNavBar = {hidden: false}, skyNavWorldRow = {hidden: false}, skyNavScaleRow = {hidden: false};\n"
            "const skyNavSpan = {textContent: '10 km'}, skyNavLadderHeld = false;\n"
            "const skyNavLadder = { get value() { return _lv; }, set value(v) { ladderWrites++; _lv = v; } };\n"
            "const skyNavShowing = () => true, syncSkyNavDockGeometry = () => { dockCalls++; };\n"
            "const skyWorldStops = () => [{id:'earth', label:'Earth', body:{id:'earth'}}];\n"
            "const skyScaleStops = () => { scaleStopCalls++; return [{id:'system', label:'Solar System', x:0, y:0}]; };\n"
            "const planetEarthRadius = () => 50, SKY_PAN = {x:0, y:0}, skyArrival = () => 0.9;\n"
            "const skySpanLabel = () => '10 km', skyStageWidth = () => 10, skyLadderAt = () => 0.5;\n"
            + function("app.js", "skyNavHere") + "\n}\n"
            + function("app.js", "syncSkyNav") + "\n}\n"
            "syncSkyNav();\n"
            "console.log(JSON.stringify({sameCache: v1 === v2, eyeLen: v3.length, b1, b2, placedIds, scaleStopCalls, dockCalls, ladderWrites}));\n"
        )
        self.assertTrue(out["sameCache"])
        self.assertEqual(out["eyeLen"], 2)
        self.assertEqual(out["b1"], {"hashCalls": 120, "beltFills": 1, "beltRects": 40})
        self.assertEqual(out["b2"], {"hashCalls": 120, "beltFills": 2, "beltRects": 80})
        # Off-canvas Mars and Sirius are skipped without allocating skyPlacement spreads; Sun + Exo stay available.
        self.assertEqual(sorted(out["placedIds"]), ["exo", "sun"])
        # syncSkyNav reuses scales for skyNavHere (1 call, not 2), skips redundant dock sync, skips unchanged ladder write.
        self.assertEqual((out["scaleStopCalls"], out["dockCalls"], out["ladderWrites"]), (1, 1, 0))

    def test_wave13_roll_wrap_wonder_budget_and_empire_label_limb_skip(self):
        out = node(
            "let lean = true;\n"
            "const leanEffects = () => lean;\n"
            "const RES_BADGE_DETAIL_SCALE = 1, RES_WORD_LABEL_SCALE = 2, WORLD_WONDER_LABEL_SCALE = 2;\n"
            "const FINE = () => false;\n"
            "let dragState = null, touchGesture = null, cameraFlight = null;\n"
            "const cam = { scale: 1.5, rot: Math.PI - 0.02 };\n"
            + function("app.js", "planetGpuMapMarkDetail") + "\n}\n"
            "const m = {};\n"
            "planetGpuMapMarkDetail(m); const r0 = m.markRoll;\n"
            # Wrapped +/-pi seam (0.04 rad apart) must NOT trigger a repaint.
            "cam.rot = -Math.PI + 0.02; planetGpuMapMarkDetail(m); const rWrap = m.markRoll;\n"
            # On lean (0.6 rad threshold), 0.35 rad roll holds; 0.7 rad updates.
            "cam.rot = -Math.PI + 0.37; planetGpuMapMarkDetail(m); const rLeanHold = m.markRoll;\n"
            "cam.rot = -Math.PI + 0.75; planetGpuMapMarkDetail(m); const rLeanUpdate = m.markRoll;\n"
            # On full (0.1 rad threshold), 0.2 rad updates.
            "lean = false; cam.rot += 0.2; planetGpuMapMarkDetail(m); const rFullUpdate = m.markRoll;\n"
            # World wonder sprite cache budget is 1/3 on lean.
            "lean = true;\n"
            "const WORLD_WONDER_SPRITE_PIXEL_BUDGET = 300, WORLD_WONDER_SPRITE_CACHE = new Map();\n"
            "let worldWonderSpritePixels = 0;\n"
            + function("app.js", "cacheWorldWonderSprite") + "\n}\n"
            "const c1 = {width: 10, height: 6}, c2 = {width: 10, height: 6};\n"
            "cacheWorldWonderSprite('a', c1); cacheWorldWonderSprite('b', c2);\n"
            "const leanWonder = {size: WORLD_WONDER_SPRITE_CACHE.size, pixels: worldWonderSpritePixels, c1w: c1.width};\n"
            "lean = false;\n"
            "const c3 = {width: 10, height: 6}, c4 = {width: 10, height: 6};\n"
            "cacheWorldWonderSprite('c', c3); cacheWorldWonderSprite('d', c4);\n"
            "const fullWonder = {size: WORLD_WONDER_SPRITE_CACHE.size, pixels: worldWonderSpritePixels};\n"
            # drawPlanetEmpireLabels skips planetEmpireLabelSprite on far-side (limb <= 0) empires.
            "let spriteCalls = [], drawn = 0;\n"
            "const PLANET_CITY_STATE_NAME_SCALE = 5, PLANET_EMPIRE_LABEL_MIN_RADIUS = 10, SKY_MARKERS = 50;\n"
            "const PLANET_EMPIRE_LABEL_GLIDE_MS = 100, PLANET_EMPIRE_LABEL_FADE_MS = 100, PLANET_CITY_STATE_LABEL_TYPE = 0.8, PLANET_MAJOR_CITY_LABEL_SCALE = 5;\n"
            "const performance = { now: () => 200 };\n"
            "const settlePlanetEmpireLabels = () => {}, planetSpotNearness = () => 1;\n"
            "const jerseyLanes = () => ['#000', '#fff'];\n"
            "const planetProject = at => ({x: 100, y: 100, z: at[2]});\n"
            "const planetEmpireLabelSprite = (name) => { spriteCalls.push(name); return {textWidth: 40, width: 50, height: 20, canvas: {}}; };\n"
            "const PLANET_EMPIRE_LABELS = { at: 100, settling: false, list: [\n"
            "  {name: 'BackEmpire', owner: 0, minor: false, gone: false, shown: false, alpha: 0, at: [0,0,-0.5], target: [0,0,-0.5]},\n"
            "  {name: 'FrontEmpire', owner: 1, minor: false, gone: false, shown: false, alpha: 1, at: [0,0,0.8], target: [0,0,0.8]},\n"
            "  {name: 'FadingEmpire', owner: 2, minor: false, gone: true, shown: false, alpha: 0.6, at: [0,0,0.5], target: [0,0,0.5]},\n"
            "]};\n"
            "const ctx = { imageSmoothingEnabled: false, globalAlpha: 1, save(){}, restore(){}, drawImage(){ drawn++; } };\n"
            + function("app.js", "drawPlanetEmpireLabels") + "\n}\n"
            "drawPlanetEmpireLabels(ctx, {}, 1, 100, 200, 200, new Set(), true);\n"
            "console.log(JSON.stringify({wrapHeld: rWrap === r0, leanHeld: rLeanHold === r0, leanUpdated: rLeanUpdate !== r0,\n"
            "  fullUpdated: rFullUpdate !== rLeanUpdate, leanWonder, fullWonder, spriteCalls, drawn}));\n"
        )
        self.assertTrue(out["wrapHeld"])
        self.assertTrue(out["leanHeld"])
        self.assertTrue(out["leanUpdated"])
        self.assertTrue(out["fullUpdated"])
        self.assertEqual(out["leanWonder"], {"size": 1, "pixels": 60, "c1w": 0})
        self.assertEqual(out["fullWonder"], {"size": 3, "pixels": 180})
        self.assertEqual(out["spriteCalls"], ["FrontEmpire", "FadingEmpire"])
        self.assertEqual(out["drawn"], 2)

    def test_distant_globe_keeps_ice_on_canvas_and_the_simple_gpu_surface(self):
        out = node(
            function("app.js", "planetGpuColor") + "\n}\n"
            + function("app.js", "drawPlanetGroundInk") + "\n}\n"
            + """
const PLANET_STRATEGIC_DETAIL_SCALE = .3, SKY_MARKERS = 58;
const tileGroundColor = () => "#183e62", rgbOf = hex => hex.slice(1).match(/../g).map(x => parseInt(x, 16));
const ice = {feature: "ice"}, sea = {feature: null};
const colour = tile => planetGpuColor(tile, null, true).map(x => Math.round(x * 255));
const layers = [];
function drawPlanetIceSheets() { layers.push("ice"); }
function drawPlanetGroundWash() { layers.push("wash"); }
drawPlanetGroundInk([], .05, 30, null, true, false);
console.log(JSON.stringify({layers, ice: colour(ice), sea: colour(sea)}));
"""
        )
        self.assertEqual(out, {"layers": ["ice", "wash"], "ice": [226, 240, 244], "sea": [24, 62, 98]})

    def test_wave14_gpu_mesh_reuses_tmap_and_empire_labels_drop_stale_state(self):
        out = node(
            "let getterHits = 0, tileSightCalls = 0, uploaded = 0;\n"
            "const key = p => p[0] + ',' + p[1], PARCH = '#d8c184', rgbOf = () => [200, 180, 120];\n"
            "const tile = { pos: [0, 0], terrain: 'grass' };\n"
            "const TMAP = new Map([['0,0', tile]]);\n"
            "let state = { view_player: null, _sightFromTiles: true, map: { tiles: [tile] } };\n"
            "for (const prop of ['visible', 'turn_visible']) Object.defineProperty(state, prop, {\n"
            "  get() { getterHits++; return [[0, 0]]; }\n"
            "});\n"
            "const tileSight = () => { tileSightCalls++; return { visible: TMAP, turnVisible: TMAP }; };\n"
            "const planetGpuColor = () => [0.2, 0.5, 0.2];\n"
            "const PLANET = { cells: new Map([['0,0', { pos: [0, 0], center: [0, 0, 1], ids: [0, 1, 2] }]]),\n"
            "  corners: new Float64Array([1,0,0, 0,1,0, 0,0,1]) };\n"
            "const gl = { ARRAY_BUFFER: 1, STATIC_DRAW: 2, bindBuffer() {}, bufferData(t, d) { uploaded = d.length; } };\n"
            "const gpu = { gl, buffer: {}, meshState: null, vertexCount: 0 };\n"
            + function("app.js", "buildPlanetGpuMesh") + "\n}\n"
            "buildPlanetGpuMesh(gpu);\n"
            "const PLANET_CITY_STATE_NAME_SCALE = 5, PLANET_EMPIRE_LABEL_MIN_RADIUS = 10, SKY_MARKERS = 50;\n"
            "const PLANET_EMPIRE_LABELS = { state: { old: true }, settling: true, list: [] };\n"
            + function("app.js", "drawPlanetEmpireLabels") + "\n}\n"
            "drawPlanetEmpireLabels({}, {}, 6, 100, 0, 0, TMAP, true);\n"
            "const clearedOnScale = PLANET_EMPIRE_LABELS.state === null;\n"
            "PLANET_EMPIRE_LABELS.state = { old: 2 };\n"
            "drawPlanetEmpireLabels({}, {}, 1, 5, 0, 0, TMAP, true);\n"
            "const clearedOnZoomFade = PLANET_EMPIRE_LABELS.state === null;\n"
            "console.log(JSON.stringify({getterHits, tileSightCalls, uploaded, clearedOnScale, clearedOnZoomFade}));\n"
        )
        self.assertEqual(out, {"getterHits": 0, "tileSightCalls": 1, "uploaded": 54,
                               "clearedOnScale": True, "clearedOnZoomFade": True})

    def test_wave15_ground_wash_and_survey_grid_batching_and_edge_dedup(self):
        out = node(
            "let fills = 0, strokes = 0, segs = 0, pcolCalls = 0, csCalls = 0;\n"
            "const strokeWidths = [], fillAlphas = [];\n"
            "const cx = { globalAlpha: 1, fillStyle: '', strokeStyle: '', lineWidth: 1,\n"
            "  beginPath() {}, moveTo() {}, lineTo() { segs++; }, closePath() {},\n"
            "  fill() { fills++; fillAlphas.push([this.fillStyle, this.globalAlpha]); },\n"
            "  stroke() { strokes++; strokeWidths.push(this.lineWidth); } };\n"
            "const TERRITORY_TINT_SCALE = 1, MAP_CIV_HIERARCHY = { planetWashCityState: 0.2, planetWashMajorStrategic: 0.4 };\n"
            "const ownerIsCityState = o => { csCalls++; return o === 2; };\n"
            "const pcol = o => { pcolCalls++; return '#c' + o; };\n"
            "const appendPlanetPaintPath = () => {};\n"
            + function("app.js", "drawPlanetGroundWash") + "\n}\n"
            + function("app.js", "drawPlanetSurveyGrid") + "\n}\n"
            "const washCells = [\n"
            "  {tile:{owner:0}}, {tile:{owner:0}}, {tile:{owner:null}}, {tile:{owner:2}}, {tile:{owner:0}}, {tile:{owner:2}}, {tile:{owner:undefined}}\n"
            "];\n"
            "drawPlanetGroundWash(washCells, false);\n"
            "const wash = { fills, pcolCalls, csCalls, fillAlphas, endAlpha: cx.globalAlpha };\n"
            # Two adjacent triangles sharing edge (1, 2): 6 total half-edges -> 5 unique edges!
            "const gridCells = [\n"
            "  {cell:{ids:[0,1,2]}, points:[{x:0,y:0},{x:10,y:0},{x:5,y:10}], mag:1.0},\n"
            "  {cell:{ids:[1,2,3]}, points:[{x:10,y:0},{x:5,y:10},{x:15,y:10}], mag:1.01},\n"
            "  {cell:{ids:[4,5,6]}, points:[{x:30,y:0},{x:40,y:0},{x:35,y:10}], mag:1.4},\n"
            "];\n"
            "drawPlanetSurveyGrid(gridCells, 1);\n"
            "const flatGrid = { strokes, segs, style: cx.strokeStyle };\n"
            "strokes = 0; segs = 0; strokeWidths.length = 0;\n"
            "drawPlanetSurveyGrid(gridCells, 1, c => c.mag);\n"
            "const bucketGrid = { strokes, segs, widths: strokeWidths.length };\n"
            "console.log(JSON.stringify({wash, flatGrid, bucketGrid}));\n"
        )
        self.assertEqual(out["wash"], {
            "fills": 2, "pcolCalls": 2, "csCalls": 2,
            "fillAlphas": [["#c0", 0.4], ["#c2", 0.2]], "endAlpha": 1,
        })
        self.assertEqual(out["flatGrid"], {"strokes": 1, "segs": 8, "style": "rgba(214,235,231,.144)"})
        self.assertEqual(out["bucketGrid"], {"strokes": 2, "segs": 8, "widths": 2})

    def test_wave17_sparse_overlays_neighbor_pick_ledger_index_rim_and_tail_cull(self):
        setup_src = (ASSETS / "app_setup.js").read_text(encoding="utf-8")
        tail_start = setup_src.index("{\n  const fallback = drawPlanetUnitMovementTails;")
        tail_end = setup_src.index("// ---- Lean small health bars", tail_start)
        tail_block = route_ink() + function("app_setup.js", "unitMovementRoutes") + "\n}\n" + setup_src[tail_start:tail_end]
        out = node(
            # 1. ledgerRouteBetween O(1) index & looped-route semantics
            function("app.js", "ledgerRouteBetween") + "\n}\n"
            "const trails = [\n"
            "  {unit: 1, path: [[0,0],[1,0],[2,0]]},\n"
            "  {unit: 2, path: [[5,5],[6,5],[7,5]]},\n"
            "  {unit: 1, path: [[1,0],[2,0],[1,0],[3,0]]},\n"
            "];\n"
            "const stL = { unit_move_trails: trails };\n"
            "const r1 = ledgerRouteBetween(stL, 1, [1,0], [3,0]);\n"  # looped: latest [1,0] -> [3,0]
            "const r1Old = ledgerRouteBetween(stL, 1, [0,0], [2,0]);\n"  # superseded by newer trail -> null
            "const r2 = ledgerRouteBetween(stL, 2, [5,5], [7,5]);\n"
            "const cacheSame = ledgerRouteBetween._c.get(trails).size === 2;\n"
            # 2. Sparse GPU overlays
            "const key = p => p[0] + ',' + p[1];\n"
            "let SHOW_YIELDS = false, cityY = false, intel = [], mapLens = null;\n"
            "const cityYieldsShowing = () => cityY, unitIntelLayers = () => intel;\n"
            "const sel = { id: 9, pos: [0,0], reachable: [[1,0]] }, interfaceMode = null;\n"
            + function("app.js", "flightOrders") + "\n}\n" + function("app.js", "reachTiles") + "\n}\n"
            "const anim = { blasts: [{pos: [4,0], from: [5,0]}] };\n"
            "const searchSet = new Set(['6,0']);\n"
            "const mapSearchMatches = () => searchSet;\n"
            "let state = { legal_actions: [{unit: 9, type: 'attack', target: [2,0]}], arena_flags: [] };\n"
            "const baseSet = new Set(['7,0']);\n"
            "const PLANET_GPU = { map: {} };\n"
            "const planetGpuMapOverlayKeys = () => baseSet;\n"
            "const cam = { scale: 1 };\n"
            "const TMAP = new Map(Array.from({length: 10}, (_, i) => [i + ',0', {pos: [i, 0]}]));\n"
            "const projected = [];\n"
            "const planetCellEntry = t => { projected.push(key(t.pos)); return {tile: t, center: {z: 0.5}}; };\n"
            + function("app.js", "planetGpuMapOverlayWalksCells") + "\n}\n"
            + function("app.js", "planetGpuMapOverlayCells") + "\n}\n"
            "const walksSparse = planetGpuMapOverlayWalksCells();\n"
            "SHOW_YIELDS = cityY = true; const walksYields = planetGpuMapOverlayWalksCells(); SHOW_YIELDS = cityY = false;\n"
            "intel = [1]; const walksIntel = planetGpuMapOverlayWalksCells(); intel = [];\n"
            "mapLens = 'political'; const walksTint = planetGpuMapOverlayWalksCells();\n"
            "mapLens = 'settler'; const walksSettler = planetGpuMapOverlayWalksCells(); mapLens = null;\n"
            "const overlayEntries = planetGpuMapOverlayCells({chart: true}, 1, 0, 0, 100, new Set(), true);\n"
            "const baseUnmutated = baseSet.size === 1;\n"
            # 3. Neighbor-walk globe pointer picking (chain of 20 cells along x->z arc)
            "let dotCalls = 0;\n"
            "const dot3 = (a, b) => { dotCalls++; return a[0]*b[0] + a[1]*b[1] + a[2]*b[2]; };\n"
            "const chainCells = new Map();\n"
            "for (let i = 0; i < 20; i++) {\n"
            "  const ang = i * 0.05;\n"
            "  const nbrs = []; if (i > 0) nbrs.push((i-1)+',0'); if (i < 19) nbrs.push((i+1)+',0');\n"
            "  chainCells.set(i+',0', {pos: [i,0], center: [Math.sin(ang), 0, Math.cos(ang)], nbrs});\n"
            "  TMAP.set(i+',0', {pos: [i,0]});\n"
            "}\n"
            "const PLANET = { cells: chainCells };\n"
            "const planetCamera = () => ({radius: 100, chart: false, solid: false});\n"
            "const planetEarthCenter = () => [200, 200], planetGroundInputY = y => y, planetGroundPoint = p => p;\n"
            "const planetViewBasis = () => ({right: [1,0,0], up: [0,1,0], out: [0,0,1]});\n"
            "const pointInsidePlanetCell = (sx, sy, pts) => pts[0].id === 10;\n"
            "const planetCellEntryOld = planetCellEntry;\n"
            "const planetCellEntryHit = t => ({tile: t, center: {z: 0.9}, points: [{id: t.pos[0]}]});\n"
            "let fullScans = 0; const planetCells = () => { fullScans++; return []; };\n"
            "function planetEdge() { return -.03; }\n"
            + function("app.js", "planetHitCellAt").replace("planetCellEntry(", "planetCellEntryHit(") + "\n}\n"
            "const targetU = Math.sin(10 * 0.05);\n"
            "const hit1 = planetHitCellAt(200 + targetU * 100, 200);\n"
            "const dots1 = dotCalls; dotCalls = 0;\n"
            "const hit2 = planetHitCellAt(200 + targetU * 100, 200);\n"  # warm cache: starts right on cell 10!
            "const dots2 = dotCalls;\n"
            # 4. Planet movement tail screen-bounds culling (lean and full)
            "const UNIT_TAIL_TURNS = 2, MAPW = 400, MAPH = 300;\n"
            "const planetGroundProjection = () => 1;\n"
            "let lean = true, leanStrokes = 0, fullStrokes = 0;\n"
            "const leanEffects = () => lean, pcol = () => '#f00', pcol2 = () => '#fff';\n"
            "const cx = { save(){}, restore(){}, beginPath(){}, moveTo(){}, lineTo(){}, stroke(){ leanStrokes++; } };\n"
            "const strokePlanetTailRoute = () => { fullStrokes++; };\n"
            "let drawPlanetUnitMovementTails = () => {};\n"
            + tail_block + "\n"
            "const cOffA = {center: {x: -100, y: 50, z: 0.8}}, cOffB = {center: {x: -50, y: 50, z: 0.8}};\n"
            "const cOnA = {center: {x: 100, y: 50, z: 0.8}}, cOnB = {center: {x: 150, y: 50, z: 0.8}};\n"
            "PLANET.cells = new Map([['0,0', cOffA], ['1,0', cOffB], ['2,0', cOnA], ['3,0', cOnB]]);\n"
            "state = { turn: 5, unit_move_trails: [{owner: 0, turn: 5, path: [[0,0],[1,0]]}, {owner: 1, turn: 5, path: [[2,0],[3,0]]}] };\n"
            "const cellByKey = { centerOf: c => c.center };\n"
            "drawPlanetUnitMovementTails(cellByKey, null, 1);\n"
            "lean = false; drawPlanetUnitMovementTails(cellByKey, null, 1);\n"
            "console.log(JSON.stringify({r1, r1Old, r2, cacheSame, walksSparse, walksYields, walksIntel, walksTint, walksSettler,\n"
            "  projectedCount: projected.length, baseUnmutated, hit1, hit2, dots1, dots2, fullScans, leanStrokes, fullStrokes}));\n"
        )
        self.assertEqual(out["r1"], [[1, 0], [3, 0]])
        self.assertIsNone(out["r1Old"])
        self.assertEqual(out["r2"], [[5, 5], [6, 5], [7, 5]])
        self.assertTrue(out["cacheSame"])
        self.assertFalse(out["walksSparse"])
        self.assertFalse(out["walksYields"])  # they find their own tiles (beta/tile_yield_sheet_test.py)
        self.assertTrue(out["walksIntel"])
        self.assertEqual([out["walksTint"], out["walksSettler"]], [False, True])
        self.assertEqual(out["projectedCount"], 7)  # 1 base + 6 sparse overlay keys, NOT whole hemisphere
        self.assertTrue(out["baseUnmutated"])
        self.assertEqual(out["hit1"], [10, 0])
        self.assertEqual(out["hit2"], [10, 0])
        self.assertLessEqual(out["dots2"], 4)  # starts on cell 10 and checks only its 2 neighbors!
        self.assertEqual(out["fullScans"], 0)
        # Off-screen trail (owner 0) culled; only on-screen trail (owner 1) strokes (2 strokes = trim+fill on lean, 1 call on full).
        self.assertEqual((out["leanStrokes"], out["fullStrokes"]), (2, 1))
        planet = function("app.js", "drawPlanetMap")
        self.assertIn('cx.fill("evenodd");', planet)
        self.assertIn("const rimOff = cullScreen &&", planet)

    def test_wave18_clock_throttling_and_camera_caches(self):
        clock_src = (ASSETS / "app_clock.js").read_text(encoding="utf-8")
        save_block = clock_src[
            clock_src.index("const LIVE_CLOCK_SAVE_MS ="):
            clock_src.index("function restoreLiveClock(")
        ]
        frame_block = clock_src[
            clock_src.index("const LIVE_CLOCK_POST_MS ="):
        ]
        cam_src = (ASSETS / "app_camera.js").read_text(encoding="utf-8")
        land_block = cam_src[
            cam_src.index("let mainLandmassCache ="):
            cam_src.index("function mainLandmassAnchor(")
        ]
        out = node(
            # 1. app_clock.js: throttled sessionStorage writes + sub-second clock paints, ~10 Hz lean and ~20 Hz full
            "let nowWall = 10000, clockMs = 5000, storeWrites = 0, clockPaints = 0, lean = true;\n"
            "Date.now = () => nowWall;\n"
            "const LIVE_CLOCK_STORE = 'test-clock';\n"
            "const liveClock = { runningSince: 1 };\n"
            "const liveClockMs = () => clockMs;\n"
            "const sessionStorage = { setItem() { storeWrites++; } };\n"
            "const leanEffects = () => lean;\n"
            "const liveClockValue = { isConnected: true };\n"
            "const paintLiveClock = () => { clockPaints++; };\n"
            + save_block + "\n"
            + frame_block + "\n"
            "saveLiveClock({seed: 1, turn: 1});\n"
            "nowWall += 500; saveLiveClock({seed: 1, turn: 2});\n"
            "const writesThrottled = storeWrites;\n"
            "saveLiveClock({seed: 1, turn: 2}, true);\n"
            "const writesForced = storeWrites;\n"
            "nowWall += 100; liveClock.runningSince = null; saveLiveClock({seed: 1, turn: 2});\n"
            "const writesOnPause = storeWrites;\n"
            "nowWall += 2100; saveLiveClock({seed: 1, turn: 3});\n"
            "const writesAfterWindow = storeWrites;\n"
            "liveClock.runningSince = 1;\n"
            "clockMs = 1000; paintLiveClockWithFrame();\n"
            "clockMs = 1030; paintLiveClockWithFrame();\n"
            "clockMs = 1080; paintLiveClockWithFrame();\n"
            "const leanSubSecond = clockPaints;\n"
            "clockMs = 1120; paintLiveClockWithFrame();\n"
            "const leanAfter100ms = clockPaints;\n"
            "clockMs = 2005; paintLiveClockWithFrame();\n"
            "const leanOnSecondCross = clockPaints;\n"
            "lean = false; clockMs = 2010; paintLiveClockWithFrame(); clockMs = 2040; paintLiveClockWithFrame();\n"
            "const fullSubSecond = clockPaints;\n"
            "clockMs = 2055; paintLiveClockWithFrame();\n"
            "const fullAfter50ms = clockPaints;\n"
            # 2. app_camera.js: activeAreaCenter WeakSet per track
            "const ACTIVE_AREA = {radius:3, frame:8, reaimTiles:4, reaimMargin:1.25, holdMs:4000, memoryTurns:4};\n"
            "let activeAreaTrack = null, remembers = 0;\n"
            "const activeAreaRemember = () => { remembers++; };\n"
            "const activeAreaSpots = () => [], statePlayerAnchor = () => null;\n"
            "const hottestCameraArea = () => ({best: null, bestHeat: 0, areaHeat: 0});\n"
            "const performance = { now: () => 5000 };\n"
            + function("app_camera.js", "activeAreaCenter") + "\n}\n"
            "const stA = {seed: 1, turn: 10};\n"
            "activeAreaCenter(stA, 0, 5000);\n"
            "activeAreaCenter(stA, 0, 5100);\n"
            "const remSamePlayer = remembers, trackHasWeakSet = activeAreaTrack.seen instanceof WeakSet;\n"
            "activeAreaCenter(stA, 1, 5200);\n"
            "const remSwitchPlayer = remembers;\n"
            # 3. app_camera.js: watchedEmpireSubjects short-circuit & O(1) TMAP owner fast path
            "let distCalls = 0;\n"
            "const whexDist = (a, b) => { distCalls++; return Math.abs(a[0]-b[0]) + Math.abs(a[1]-b[1]); };\n"
            "const key = p => p[0] + ',' + p[1];\n"
            "const EMPIRE_STRATEGIC_UNITS = new Set(['settler']);\n"
            "const EMPIRE_RECON_UNITS = new Set(['scout']);\n"
            "const DEDICATED_DISPLAY = false, militaryUnit = () => true, warCameraSubjects = () => [], playerAnchor = () => null;\n"
            "const watchedEmpireUnitUntil = new Map();\n"
            "let watchedEmpireSubjectsCache = {state: null, player: null, anchors: [], focus: null};\n"
            "const TMAP = new Map([['0,0', {owner: 0}], ['1,0', {owner: 0}], ['20,20', {owner: null}]]);\n"
            "let state = { turn: 5, map: { tiles: [{pos:[0,0], owner:0}, {pos:[1,0], owner:0}, {pos:[20,20], owner:null}] },\n"
            "  cities: [{pos:[0,0], owner:0}],\n"
            "  units: [{id:1, type:'settler', owner:0, pos:[20,20]}, {id:2, type:'warrior', owner:0, pos:[1,0]}, {id:3, type:'scout', owner:0, pos:[40,40]}],\n"
            "  diplomacy: { wars: [] } };\n"
            + function("app_camera.js", "watchedEmpireSubjects").replace("activeAreaCenter(", "(() => null)(") + "\n}\n"
            "const subj = watchedEmpireSubjects(0);\n"
            "const subjIds = subj.filter(s => s.id).map(s => s.id);\n"
            "const subjDistCalls = distCalls;\n"
            # 4. app_camera.js: fitFullWorldView single-pass rotated bounds
            "const S = 10, SQ3 = Math.sqrt(3), COSR = 1, SINR = 0, MAPW = 800, MAPH = 600;\n"
            "const wrapX = x => x, wrapY = y => y, mapProjectionY = () => 1;\n"
            "const mapFocusPoint = () => ({x: 400, y: 300}), clampCameraY = y => y;\n"
            "const planetMap = () => false, planetReady = () => false, observedFrameRect = () => ({left:0, right:800, top:0, bottom:600});\n"
            "const clearCameraInertia = () => {};\n"
            "let cameraFlight = null, cameraZoom = null, cam = {x: 0, y: 0, scale: 1};\n"
            "state = { map: { width: 4, height: 4, tiles: [{pos:[0,0]}, {pos:[2,0]}, {pos:[0,2]}, {pos:[2,2]}] } };\n"
            + function("app_camera.js", "fitFullWorldView") + "\n}\n"
            + function("app_camera.js", "wholeBoardShot") + "\n}\n"
            "fitFullWorldView();\n"
            "const fitOk = Number.isFinite(cam.x) && Number.isFinite(cam.y) && cam.scale > 0;\n"
            # 5. app_camera.js: mainLandmassTiles cached topology + flooding invalidation
            "let canonCalls = 0;\n"
            "const DIRS = [[1,0],[-1,0],[0,1],[0,-1],[1,-1],[-1,1]];\n"
            "const worldCanonPos = p => { canonCalls++; return p; };\n"
            "const isWater = t => t.terrain === 'ocean';\n"
            "const PLANET = { cells: new Map() };\n"
            + land_block + "\n"
            "const makeTiles = (flood) => [\n"
            "  {pos:[0,0], terrain:'grass', v:1}, {pos:[1,0], terrain: flood ? 'ocean' : 'grass', v:1},\n"
            "  {pos:[2,0], terrain:'grass', v:1}, {pos:[10,10], terrain:'grass', v:1}, {pos:[11,10], terrain:'grass', v:1}\n"
            "];\n"
            "state = { map: { width: 20, height: 20, tiles: makeTiles(false) } };\n"
            "const m1 = mainLandmassTiles();\n"
            "const canon1 = canonCalls;\n"
            "const t2 = makeTiles(false); t2[0].v = 2;\n"
            "state = { map: { width: 20, height: 20, tiles: t2 } };\n"
            "const m2 = mainLandmassTiles();\n"
            "const canon2 = canonCalls;\n"
            "const m2FreshRefs = m2.includes(t2[0]);\n"
            "state = { map: { width: 20, height: 20, tiles: makeTiles(true) } };\n"
            "const m3 = mainLandmassTiles();\n"
            "const canon3 = canonCalls;\n"
            "console.log(JSON.stringify({writesThrottled, writesForced, writesOnPause, writesAfterWindow,\n"
            "  leanSubSecond, leanAfter100ms, leanOnSecondCross, fullSubSecond, fullAfter50ms,\n"
            "  remSamePlayer, trackHasWeakSet, remSwitchPlayer, subjIds, subjDistCalls, fitOk,\n"
            "  m1Len: m1.length, m2Len: m2.length, m2FreshRefs, m3Len: m3.length, canon1, canon2, canon3}));\n"
        )
        self.assertEqual(out["writesThrottled"], 1)
        self.assertEqual(out["writesForced"], 2)
        self.assertEqual(out["writesOnPause"], 3)
        self.assertEqual(out["writesAfterWindow"], 4)
        self.assertEqual(out["leanSubSecond"], 1)
        self.assertEqual(out["leanAfter100ms"], 2)
        self.assertEqual(out["leanOnSecondCross"], 3)
        self.assertEqual((out["fullSubSecond"], out["fullAfter50ms"]), (3, 4))
        self.assertIn('window.addEventListener("pagehide"', clock_src)
        self.assertEqual(out["remSamePlayer"], 1)
        self.assertTrue(out["trackHasWeakSet"])
        self.assertEqual(out["remSwitchPlayer"], 2)
        self.assertEqual(out["subjIds"], [1, 2])
        # Settler (role short-circuit) and warrior (O(1) TMAP owner) do 0 whexDist; only far scout checks!
        self.assertLessEqual(out["subjDistCalls"], 6)
        self.assertTrue(out["fitOk"])
        self.assertEqual((out["m1Len"], out["m2Len"], out["m3Len"]), (3, 3, 2))
        self.assertTrue(out["m2FreshRefs"])
        self.assertEqual(out["canon1"], out["canon2"])  # cached topology hit -> 0 new DFS neighbor scans
        self.assertGreater(out["canon3"], out["canon2"])  # flooded land -> recomputed!

    def test_wave19_mobius_solid_and_moments(self):
        mobius_src = (ASSETS / "app_mobius.js").read_text(encoding="utf-8")
        solid_src = (ASSETS / "app_solid.js").read_text(encoding="utf-8")
        moments_src = (ASSETS / "app_moments.js").read_text(encoding="utf-8")
        def run_stdin(script: str):
            out = subprocess.run(["node", "-"], input=script, check=True, capture_output=True, text=True, encoding="utf-8").stdout
            return json.loads(out)

        # 1. Mobius: cross-turn geometry reuse, zero-alloc frame pool, lean mini cadence, non-mobius cleanup.
        mobius_out = run_stdin(
            "const S = 10, SQ3 = Math.sqrt(3), TERRITORY_TINT_SCALE = 0.5;\n"
            "const MAP_CIV_HIERARCHY = {minimapCityState: 0.2, minimapMajor: 0.4};\n"
            "let keyCalls = 0, lean = true, miniDraws = 0, rafCbs = [];\n"
            "const key = p => { keyCalls++; return p[0] + ',' + p[1]; };\n"
            "const shade = c => c, tileGroundColor = () => '#336633', ownerIsCityState = () => false;\n"
            "const tileSight = () => ({turnVisible: new Set(['0,0'])});\n"
            "const cityBannerColor = () => '#ff0', pcol = () => '#f00', leanEffects = () => lean;\n"
            "const REDUCED_MOTION_QUERY = {matches: false}, OVERLAY_VISIBILITY = {minimap: true};\n"
            "const document = {hidden: false, getElementById: () => null};\n"
            "const requestAnimationFrame = cb => { rafCbs.push(cb); return rafCbs.length; };\n"
            "const performance = {now: () => 1000};\n"
            "let state = {seed: 1, map: {shape: 'mobius', width: 10, height: 6, tiles: [{pos:[0,0]}, {pos:[1,0]}, {pos:[2,0]}]},\n"
            "  cities: [], units: [], turn_visible: [[0,0]]};\n"
            "const cam = {x: 0, y: 0, scale: 1};\n"
            "const mx2 = {save(){}, restore(){}, beginPath(){}, moveTo(){}, lineTo(){}, closePath(){}, fill(){}, stroke(){}, fillRect(){}, setTransform(){}, rect(){}, arc(){}};\n"
            "const syncMiniCanvas = () => ({width: 120, height: 80}), miniViewportScreenCorners = () => [[0,0],[10,0],[10,10],[0,10]];\n"
            "const screenToWorld = (x, y) => [x, y], paintMiniViewportFootprint = () => {};\n"
            + mobius_src + "\n"
            "const mapLens = null, mapSearchMatches = () => new Set(), tacks = [], SHOW_GRID = false, SHOW_YIELDS = false;\n"
            "state.camps = []; const districtBuildingsByTile = () => new Map();\n"
            "const cx = mx2; cx.translate = cx.scale = () => {};\n"
            "const drawPlanetStrategicMark = () => {}, drawStrategicTerrainMark = () => {};\n"
            "mobiusSync(state); MOBIUS_MAIN_STRIP = false; // exercise the swapped minimap clock\n"
            "const c1 = mobiusStripCells(state.map.tiles);\n"
            "const keysAfter1 = keyCalls;\n"
            "const nextTiles = [{pos:[0,0], v:2}, {pos:[1,0], v:2}, {pos:[2,0], v:2}];\n"
            "state.map.tiles = nextTiles;\n"
            "const c2 = mobiusStripCells(nextTiles);\n"
            "const cellsReused = c1 === c2 && c2[0].tile === nextTiles[0] && keyCalls === keysAfter1;\n"
            "const OrigF64 = globalThis.Float64Array;\n"
            "let f64Allocs = 0;\n"
            "globalThis.Float64Array = class extends OrigF64 { constructor(...a) { f64Allocs++; super(...a); } };\n"
            "mobiusStripPaint(mx2, 120, 80, 'mini', 1, 0, 0.5);\n"
            "const allocs1 = f64Allocs;\n"
            "f64Allocs = 0; keyCalls = 0;\n"
            "mobiusStripPaint(mx2, 120, 80, 'mini', 1, 0.1, 0.5);\n"
            "const allocs2 = f64Allocs, keysFrame2 = keyCalls;\n"
            "mobiusStripPaint(mx2, 400, 300, 'main', 1, 0.1, 0.5);\n"
            "const poolsDistinct = mobiusStripHits.mini.drawn !== mobiusStripHits.main.drawn;\n"
            "globalThis.Float64Array = OrigF64;\n"
            "const origDrawMini = mobiusDrawMini;\n"
            "mobiusDrawMini = () => { miniDraws++; mobiusMiniLastPaint = 1000; };\n"
            "mobiusMiniLastPaint = 1000; mobiusMiniPaintCost = 0; mobiusMiniLastTick = 1000;\n"
            "mobiusMiniTick(1100); const leanAt100ms = miniDraws;\n"
            "mobiusMiniTick(1260); const leanAt260ms = miniDraws;\n"
            "lean = false; mobiusMiniLastPaint = 1000; miniDraws = 0;\n"
            "mobiusMiniTick(1050); const fullAt50ms = miniDraws;\n"
            "mobiusSync({seed: 2, map: {shape: 'planet', width: 10, height: 6}});\n"
            "const clearedOnLeave = mobiusStripHits.mini === null && mobiusStripPools.mini.length === 0 && mobiusStripGeometry.cells === null;\n"
            "console.log(JSON.stringify({cellsReused, allocs1, allocs2, keysFrame2, poolsDistinct, leanAt100ms, leanAt260ms, fullAt50ms, clearedOnLeave}));\n"
        )
        self.assertTrue(mobius_out["cellsReused"])
        # One for each place on the band, seen ground or blank.
        self.assertEqual(mobius_out["allocs1"], 60)
        self.assertEqual(mobius_out["allocs2"], 0)
        self.assertEqual(mobius_out["keysFrame2"], 0)
        self.assertTrue(mobius_out["poolsDistinct"])
        self.assertEqual((mobius_out["leanAt100ms"], mobius_out["leanAt260ms"], mobius_out["fullAt50ms"]), (0, 1, 1))
        self.assertTrue(mobius_out["clearedOnLeave"])

        # 2. Solid: shared vertex projection cache in solidCellGeometry + color-batched drawTetraNet.
        solid_out = run_stdin(
            "let projectCalls = 0, fills = 0, strokes = 0;\n"
            "const dot3 = (a, b) => a[0]*b[0] + a[1]*b[1] + a[2]*b[2];\n"
            "const cross3 = (a, b) => [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]];\n"
            "const planetViewBasis = () => ({out: [0, 0, 1]});\n"
            "const planetProject = (p, cam, s, cx0, cy0) => { projectCalls++; return {x: cx0 + p[0]*s, y: cy0 + p[1]*s, z: p[2]}; };\n"
            "const key = p => p[0] + ',' + p[1];\n"
            "const cx = { save(){}, restore(){}, clip(){}, beginPath(){}, moveTo(){}, lineTo(){}, closePath(){},\n"
            "  setTransform(){}, fillRect(){}, fill(){ fills++; }, stroke(){ strokes++; }, strokeText(){}, fillText(){} };\n"
            "const planetPath = () => {};\n"
            "const planetGpuHide = () => {}, retirePlanetEffects = () => {}, drawCityIcon = () => {}, drawPlanetUnitFlag = () => {};\n"
            "const tileSight = () => ({turnVisible: new Set()}), mapFocusBounds = () => ({left:0, top:0, right:400, bottom:300});\n"
            "const planetMiniCellColor = t => t.c, ownerIsCityState = () => false, cityBannerColor = () => '#f00', pcol2 = () => '#fff';\n"
            "const strategicUnitStackSlots = () => new Map(), strategicUnitStackPlacement = () => ({x:0, y:0, r:3});\n"
            "const eventViewPlayer = () => 0, observedPlayerIds = () => [0], playerAnchor = () => null, planetCamera = () => ({});\n"
            "const performance = { now: () => 0 };\n"
            "const MAPW = 400, MAPH = 300, DPR = 1, mapLens = 'empire', sel = null, reachTiles = () => [];\n"
            + solid_src + "\n"
            "const solid = { normals: [[0,0,1], [0,0.6,0.8]], vertices: [], inradius: 1 };\n"
            "const camera = { latitude: 0, longitude: 0, roll: 0, radius: 100, solid };\n"
            # Two cells sharing vertex ids 1 and 2, on different faces (different `toward` z values!)
            "const cellA = { ids: [0, 1, 2], flat: [[0,0,1],[1,0,1],[0,1,1]], face: 0, faces: [0,0,0], at: [0.3,0.3,1], fold: null };\n"
            "const cellB = { ids: [1, 2, 3], flat: [[1,0,1],[0,1,1],[1,1,1]], face: 1, faces: [1,1,1], at: [0.7,0.7,1], fold: null };\n"
            "const gA = solidCellGeometry(cellA, camera, 10, 100, 100, -1);\n"
            "const callsAfterA = projectCalls;\n"
            "const gB = solidCellGeometry(cellB, camera, 10, 100, 100, -1);\n"
            "const callsAfterB = projectCalls;\n"
            "const zDistinct = gA.points[1].z !== gB.points[0].z && gA.points[1].x === gB.points[0].x;\n"
            # drawTetraNet: 4 tiles on face 0 sharing 2 colors -> 2 batched ground fills (plus 1 face bg fill = 3 total fills)!
            "const PLANET = { frequency: 20, solid, cells: new Map() };\n"
            "const state = { seed: 1, view_player: null, cities: [], units: [], map: { shape: 'tetrahedron', tiles: [\n"
            "  {pos:[0,0], c:[10,20,30]}, {pos:[1,0], c:[10,20,30]}, {pos:[2,0], c:[10,20,30]}, {pos:[3,0], c:[40,50,60]}\n"
            "] } };\n"
            "const pt = (x, y) => [x, y];\n"
            "const fakeLayout = { home: 0, faces: [{points:[pt(0,0),pt(.5,0),pt(0,.5)]}], tiles: new Map([\n"
            "  ['0,0', {marker:pt(0.1,0.1), markerFace:0, pieces:[{face:0, points:[pt(0,0),pt(.1,0),pt(0,.1)]}]}],\n"
            "  ['1,0', {marker:pt(0.2,0.1), markerFace:0, pieces:[{face:0, points:[pt(.1,0),pt(.2,0),pt(.1,.1)]}]}],\n"
            "  ['2,0', {marker:pt(0.3,0.1), markerFace:0, pieces:[{face:0, points:[pt(.2,0),pt(.3,0),pt(.2,.1)]}]}],\n"
            "  ['3,0', {marker:pt(0.4,0.1), markerFace:0, pieces:[{face:0, points:[pt(.3,0),pt(.4,0),pt(.3,.1)]}]}],\n"
            "]) };\n"
            "TETRA_NET_CACHE.set(PLANET, fakeLayout); TETRA_NET.world = 1; TETRA_NET.seat = null; TETRA_NET.planet = PLANET; TETRA_NET.face = 0;\n"
            "drawTetraNet();\n"
            "console.log(JSON.stringify({callsAfterA, callsAfterB, zDistinct, fills, hitsLen: TETRA_NET.hits.length}));\n"
        )
        # cellA: 1 center + 3 corners = 4; cellB: 1 center + 1 uncached corner (id 3) = 2 -> total 6 (not 8)!
        self.assertEqual((solid_out["callsAfterA"], solid_out["callsAfterB"]), (4, 6))
        self.assertTrue(solid_out["zDistinct"])
        # 1 face bg fill + 2 batched color-group fills (3 green + 1 blue) = 3 total fills (not 1 + 4 = 5)!
        self.assertEqual(solid_out["fills"], 3)
        self.assertEqual(solid_out["hitsLen"], 4)

        # 3. Moments: memoized momentUnlocks, gameStatsView cleanup, early-exit & deduped gameStatsHover.
        moments_out = run_stdin(
            "let titleCalls = 0, qsCalls = 0, tipWrites = 0, disconnected = 0;\n"
            "const titleCase = s => { titleCalls++; return s.replace(/_/g, ' '); };\n"
            "const studyName = (tree, id) => titleCase(id);\n"
            "const escapeAttr = s => String(s), compactStat = v => String(v), pcol = () => '#f00';\n"
            "const isBattlefieldMapScript = () => false, SPEC = false, autoplaying = false, debuggerView = () => false;\n"
            "const RULES = { techs: { pottery: { unlocks: [{id: 'granary'}] }, writing: { unlocks: [{id: 'campus'}] } } };\n"
            "const state = { players: [] };\n"
            "const tipEl = { hidden: true, style: { setProperty() {} }, offsetWidth: 100, offsetHeight: 40,\n"
            "  set innerHTML(v) { tipWrites++; } };\n"
            "const cursorEl = { attrs: {}, setAttribute(k, v) { this.attrs[k] = v; } };\n"
            "const sectionEl = { querySelector: () => tipEl, getBoundingClientRect: () => ({left:0, top:0, width:400, height:300}) };\n"
            "const document = {\n"
            "  addEventListener() {},\n"
            "  getElementById: () => ({ addEventListener() {} }),\n"
            "  querySelector: s => { qsCalls++; return s === '#winner .game-stats' ? sectionEl : null; },\n"
            "  querySelectorAll: () => [cursorEl],\n"
            "};\n"
            "const localStorage = { getItem: () => null, setItem() {} };\n"
            + moments_src + "\n"
            "const u1 = momentUnlocks('techs', 'Pottery');\n"
            "const tAfter1 = titleCalls;\n"
            "const u2 = momentUnlocks('techs', 'Writing');\n"
            "const tAfter2 = titleCalls;\n"
            # Hover when charts are closed -> 0 querySelector calls!
            "gameStatsHover({ target: { closest: () => null } });\n"
            "const qsWhenClosed = qsCalls;\n"
            # Hover when charts are open -> binary search + dedupes identical (chart, index) writes!
            "gameStatsView = { turns: [1, 10, 20, 30, 40], charts: GAME_STATS_CHARTS, rows: [{ id: 0, civ: 'Rome', science: [1,2,3,4,5], production: [1,2,3,4,5], culture: [1,2,3,4,5], gold: [1,2,3,4,5], faith: [1,2,3,4,5], cities: [1,1,2,2,3] }] };\n"
            "gameStatsFrame = { left: 0, right: 100 };\n"
            "const chartEl = { closest: () => ({ dataset: { chart: 'science' } }), getBoundingClientRect: () => ({ left: 0, top: 0 }) };\n"
            "gameStatsHover({ clientX: 50, clientY: 50, target: { closest: () => chartEl } });\n"
            "gameStatsHover({ clientX: 51, clientY: 55, target: { closest: () => chartEl } });\n"
            "const writesSameTurn = tipWrites;\n"
            "gameStatsHover({ clientX: 98, clientY: 55, target: { closest: () => chartEl } });\n"
            "const writesNextTurn = tipWrites;\n"
            # gameStatsButton clears leaked view & disconnects observer!
            "gameStatsObserver = { disconnect() { disconnected++; } };\n"
            "gameStatsButton({ map: {} });\n"
            "const clearedAfterButton = gameStatsView === null && gameStatsFrame === null && disconnected === 1;\n"
            "console.log(JSON.stringify({u1, u2, tAfter1, tAfter2, qsWhenClosed, writesSameTurn, writesNextTurn, clearedAfterButton}));\n"
        )
        self.assertEqual(moments_out["u1"], "Unlocks granary")
        self.assertEqual(moments_out["u2"], "Unlocks campus")
        # 2 table entries indexed once + 1 unlock entry on u1 = 3; u2 only calls titleCase on its 1 unlock = 4 (no rescan)!
        self.assertEqual((moments_out["tAfter1"], moments_out["tAfter2"]), (3, 4))
        self.assertEqual(moments_out["qsWhenClosed"], 0)
        self.assertEqual((moments_out["writesSameTurn"], moments_out["writesNextTurn"]), (1, 2))
        self.assertTrue(moments_out["clearedAfterButton"])

    def test_wave20_arena_palette_and_launches_fast_paths(self):
        arena_src = (ASSETS / "app_arena.js").read_text(encoding="utf-8")
        palette_src = (ASSETS / "app_palette.js").read_text(encoding="utf-8")
        launches_src = (ASSETS / "app_launches.js").read_text(encoding="utf-8")
        def run_stdin(script: str):
            out = subprocess.run(["node", "-"], input=script, check=True, capture_output=True, text=True, encoding="utf-8").stdout
            return json.loads(out)

        # 1. app_arena.js: simulationStatsSection memoizes across turns and invalidates on record/view/fold changes.
        arena_out = run_stdin(
            "let escapeCalls = 0, folded = false;\n"
            "const localStorage = { getItem: () => null, setItem() {} };\n"
            "const RULES = { strategies: [{username: 'Alpha', elo: 1650}] };\n"
            "const isBattlefieldMapScript = s => s === 'battlefield';\n"
            "const reportedTurn = st => st.turn, victoryVerdict = t => t;\n"
            "const escapeAttr = s => { escapeCalls++; return String(s); };\n"
            "const hudFoldButton = () => folded ? '<f1>' : '<f0>';\n"
            "let paints = 0; const drawPlayerHud = () => paints++;\n"
            "let state = { server_instance: 's', turn: 80, victory_type: 'Science', map: { script: 'continents' },\n"
            "  players: [{id: 0, civ: 'Rome', ai_username: 'Alpha'}, {id: 1, civ: 'Greece'}] };\n"
            + arena_src + "\n"
            "recordSimulationResult(state, 'g1', [0]);\n"
            "const extraPaints = paints;\n"
            "const h1 = simulationStatsSection(), e1 = escapeCalls;\n"
            "const h2 = simulationStatsSection(), e2 = escapeCalls;\n"
            "rememberSimStatsView('civs');\n"
            "const h3 = simulationStatsSection(), e3 = escapeCalls;\n"
            "const h4 = simulationStatsSection(), e4 = escapeCalls;\n"
            "folded = true;\n"
            "const h5 = simulationStatsSection(), e5 = escapeCalls;\n"
            "console.log(JSON.stringify({ extraPaints, same12: h1 === h2, e1, e2, diff23: h2 !== h3, same34: h3 === h4, e3, e4, diff45: h4 !== h5, e5 }));\n"
        )
        self.assertEqual(arena_out["extraPaints"], 0, "render paints the updated standings after a result")
        self.assertTrue(arena_out["same12"])
        self.assertGreater(arena_out["e1"], 0)
        self.assertEqual(arena_out["e1"], arena_out["e2"])
        self.assertTrue(arena_out["diff23"])
        self.assertTrue(arena_out["same34"])
        self.assertEqual(arena_out["e3"], arena_out["e4"])
        self.assertTrue(arena_out["diff45"])
        self.assertGreater(arena_out["e5"], arena_out["e4"])

        # 2. app_palette.js: zero-string edge comparison, memoized color helpers, WeakMap flat-ice cache.
        pal_out = run_stdin(
            "const document = { readyState: 'complete' };\n"
            "class Image { getAttribute() { return ''; } }\n"
            "const RULES = { features: {} };\n"
            "let hashCalls = 0, painted = 0;\n"
            "const DIRS = [[1,0],[-1,0],[0,1],[0,-1],[1,-1],[-1,1]];\n"
            "const canonPos = p => p, key = p => p[0] + ',' + p[1];\n"
            "const hexXY = (q, r) => [q * 10, r * 10], elev = () => 0;\n"
            "const corner = (x, y, s, side) => [x + Math.cos(side), y + Math.sin(side)];\n"
            "const hash2 = (a, b) => { hashCalls++; return ((a * 31 + b * 17) & 255) / 256; };\n"
            "const cam = { scale: 1 };\n"
            "const cx = { globalAlpha: 1, save(){}, restore(){}, beginPath(){}, moveTo(){}, lineTo(){}, closePath(){},\n"
            "  fill(){ painted++; }, stroke(){} };\n"
            + palette_src + "\n"
            "const t1 = { terrain: 'grassland', feature: null, river_edges: [true, false], cliff_edges: null, fallout_until: 0 };\n"
            "const t2 = { terrain: 'grassland', feature: null, river_edges: [true, false], cliff_edges: [], fallout_until: 0 };\n"
            "const t3 = { terrain: 'grassland', feature: null, river_edges: [false, false], cliff_edges: null, fallout_until: 0 };\n"
            "const tcSame = planetGpuMapTerrainChanged(t1, t2);\n"
            "const tcDiff = planetGpuMapTerrainChanged(t1, t3);\n"
            "const dsSame = districtShade('#3a7', -0.25) === districtShade('#33aa77', -0.25) && districtShade._c.size === 2;\n"
            "const saSame = skyAlpha('#112233', 0.5) === 'rgba(17,34,51,0.5)' && skyAlpha('rgb(17,34,51)', 0.5) === 'rgba(17,34,51,0.5)';\n"
            "const rimSame = skyRim('#224466') === skyRim('#224466') && skyRim._c.size === 1;\n"
            "const iceA = { pos: [0, 0], terrain: 'ocean', feature: 'ice' };\n"
            "const iceB = { pos: [1, 0], terrain: 'ocean', feature: 'ice' };\n"
            "let TMAP = new Map([['0,0', iceA], ['1,0', iceB]]);\n"
            "drawFlatIceSheets([iceA, iceB]);\n"
            "const hash1 = hashCalls;\n"
            "drawFlatIceSheets([iceA, iceB]);\n"
            "const hash2Same = hashCalls;\n"
            # Melt neighbor iceB -> iceA's neighbor mask changes -> recomputes iceA!
            "const waterB = { pos: [1, 0], terrain: 'ocean', feature: null };\n"
            "TMAP = new Map([['0,0', iceA], ['1,0', waterB]]);\n"
            "drawFlatIceSheets([iceA, waterB]);\n"
            "const hash3Melted = hashCalls;\n"
            "console.log(JSON.stringify({ tcSame, tcDiff, dsSame, saSame, rimSame, hash1, hash2Same, hash3Melted, painted }));\n"
        )
        self.assertFalse(pal_out["tcSame"])
        self.assertTrue(pal_out["tcDiff"])
        self.assertTrue(pal_out["dsSame"])
        self.assertTrue(pal_out["saSame"])
        self.assertTrue(pal_out["rimSame"])
        self.assertGreater(pal_out["hash1"], 0)
        self.assertEqual(pal_out["hash1"], pal_out["hash2Same"])  # 0 recomputed ice hashes on steady frame!
        self.assertGreater(pal_out["hash3Melted"], pal_out["hash2Same"])  # neighbor melt invalidates mask!

        # 3. app_launches.js: hoisted activeSkyLaunches in laser station draws + skip tile scan when city pads suffice.
        launch_out = run_stdin(
            "let activeCalls = 0, tileIterated = 0;\n"
            "const SKY_LAUNCH_FLIGHTS = { laser: { project: 'lagrange' } };\n"
            "const RULES = { districts: {} };\n"
            "const citySpaceportPos = c => c.sp || null;\n"
            "const activeSkyLaunches = () => { activeCalls++; return []; };\n"
            "const skyOrbitSlot = () => 0, skySatelliteOrbit = () => ({}), skySatelliteSite = () => [0,0,1];\n"
            "const skySatelliteAngle = () => 0, planetProject = () => ({x: 10, y: 10, z: 1});\n"
            "const pcol = () => '#f00';\n"
            "const cx = { globalAlpha: 1, fillStyle: '', strokeStyle: '', lineWidth: 1, beginPath(){}, moveTo(){}, lineTo(){}, closePath(){}, fill(){}, stroke(){}, arc(){}, setLineDash(){} };\n"
            + launches_src + "\n"
            "const crew = [{id: 0, laser_stations: 10}, {id: 1, laser_stations: 10}];\n"
            "drawSkyLaserStations(crew, {}, 100, 100, 100, 2, 1, 500);\n"
            "const tilesProxy = new Proxy([{owner: 0, district: 'spaceport', pos: [9,9]}], { get(t, k) { if (k === Symbol.iterator) tileIterated++; return Reflect.get(t, k); } });\n"
            "const pads = skyLaserOrigins({cities:[]}, {cities:[{id:1, owner:0, sp:[1,1]}, {id:2, owner:0, sp:[2,2]}], map:{tiles: tilesProxy}}, 0, 2);\n"
            "console.log(JSON.stringify({ activeCalls, tileIterated, pads }));\n"
        )
        # 20 laser stations across 2 players -> exactly 1 activeSkyLaunches() call (not 20!)
        self.assertEqual(launch_out["activeCalls"], 1)
        # 2 city spaceports already cover count=2 -> 0 full-map tile scans!
        self.assertEqual(launch_out["tileIterated"], 0)
        self.assertEqual(launch_out["pads"], [[1, 1], [2, 2]])

    def test_wave21_planet_corner_cache_chronicle_and_log_panels(self):
        palette_src = (ASSETS / "app_palette.js").read_text(encoding="utf-8")
        corner_block = palette_src[palette_src.index("const PLANET_CORNER_CACHE ="):]
        out = node(
            # 1. planetCellGeometry + planetCellCornerPoints shared corner cache
            "let projCalls = 0;\n"
            "const key = p => p[0] + ',' + p[1];\n"
            "const planetChartAntipodeFloor = () => -0.9;\n"
            "const planetProject = (p, cam, s, cx0, cy0) => { projCalls++; return {x: cx0 + p[0]*s + cam.longitude, y: cy0 + p[1]*s, z: p[2]}; };\n"
            "const PLANET = {\n"
            "  corners: new Float64Array([0,0,0.8,  1,0,0.8,  0,1,-0.2,  1,1,0.8]),\n"
            "  cells: new Map([\n"
            "    ['0,0', {center:[0.3,0.3,0.9], ids:[0,1,2]}],\n"
            "    ['1,0', {center:[0.7,0.7,0.9], ids:[1,2,3]}],\n"
            "  ]),\n"
            "};\n"
            + corner_block + "\n"
            + function("app.js", "planetCellGeometry") + "\n}\n"
            "const cam0 = {latitude:0, longitude:0, roll:0, radius:10, chart:false, solid:null};\n"
            "const gA = planetCellGeometry({pos:[0,0]}, cam0, 10, 100, 100);\n"
            "const callsA = projCalls;\n"
            "const gB = planetCellGeometry({pos:[1,0]}, cam0, 10, 100, 100);\n"
            "const callsB = projCalls;\n"
            "const limbClamped = Math.abs(Math.hypot(gA.points[2].x - 100, gA.points[2].y - 100) - 100) < 1e-6;\n"
            "const sharedMatch = gA.points[1].x === gB.points[0].x && gA.points[2].y === gB.points[1].y;\n"
            "gA.points[1].x = -999;\n"
            "const isolated = gB.points[0].x !== -999;\n"
            "cam0.longitude = 0.5;\n"
            "const gB2 = planetCellGeometry({pos:[1,0]}, cam0, 10, 100, 100);\n"
            "const invalidatedOnTurn = gB2.points[0].x !== gB.points[0].x;\n"
            # 2. chronicleServer raw-key-first & two-generation rotation
            "let civTextCalls = 0, addedEvents = [];\n"
            "let seenServerEvents = new Set(), seenServerEventsPrev = new Set();\n"
            "const WORLD_ERA = /^.+ entered the (.+ era)$/;\n"
            "const SERVER_EVENT_ICONS = {General:'*', Cities:'C'}, SERVER_EVENT_VALUES = {General:4, Cities:3};\n"
            "const eventViewKey = () => 'spec', eventViewPlayer = () => null;\n"
            "const civilizationEventText = t => { civTextCalls++; return t; };\n"
            "const includeServerEventInGameLog = () => true;\n"
            "const addEvent = (icon, text, turn) => { addedEvents.push(`${turn}:${text}`); };\n"
            + function("app.js", "chronicleServer") + "\n}\n"
            "const liveBatch = { events: [{turn:1, category:'General', text:'Era started'}, {turn:2, category:'Cities', text:'Rome grew'}] };\n"
            "chronicleServer(liveBatch, true);\n"
            "const txt1 = civTextCalls, ev1 = addedEvents.length;\n"
            "chronicleServer(liveBatch, true);\n"
            "const txt2 = civTextCalls, ev2 = addedEvents.length;\n"
            # Fill past 1200 to trigger two-generation rotation, then replay liveBatch -> must NOT duplicate!
            "for (let i = 0; i < 1205; i++) seenServerEvents.add('pad|' + i);\n"
            "chronicleServer({ events: [{turn:3, category:'General', text:'Trigger rotate'}] }, true);\n"
            "chronicleServer(liveBatch, true);\n"
            "const noDupAfterRotate = addedEvents.length === 3 && seenServerEvents.size < 10 && seenServerEventsPrev.size > 1200;\n"
            # 3. Open log panels: WorldPolitics, WarLog, Reasoning, Events
            "let politicsPatches = 0, politicsKeyWrites = 0, warWrites = 0, reasonWrites = 0, eventWrites = 0, dsWrites = 0;\n"
            "const makeDs = () => new Proxy({}, { set(t, k, v) { dsWrites++; t[k] = v; return true; }, deleteProperty(t, k) { delete t[k]; return true; } });\n"
            "const makeBox = (onWrite) => ({ dataset: makeDs(), classList: {toggle() {}}, scrollTop: 0, hidden: false, textContent: '', title: '',\n"
            "  set innerHTML(v) { onWrite(v); }, querySelector: () => null, querySelectorAll: () => [] });\n"
            "const polList = makeBox(() => {}), polScope = makeBox(() => {}), polKey = makeBox(() => { politicsKeyWrites++; }), polCav = makeBox(() => {});\n"
            "const warEl = makeBox(() => { warWrites++; }), warScope = makeBox(() => {});\n"
            "const reasonEl = makeBox(() => { reasonWrites++; }), reasonScope = makeBox(() => {}), reasonCtx = makeBox(() => {}), reasonMore = makeBox(() => {});\n"
            "const evEl = makeBox(() => { eventWrites++; }), evScope = makeBox(() => {});\n"
            "const congressLaws = () => [];\n"
            "const els = { worldpolitics: polList, politicsscope: polScope, politicskey: polKey, politicscaveat: polCav, politicslaws: {},\n"
            "  wars: warEl, warscope: warScope, reasoning: reasonEl, reasoningscope: reasonScope, reasoningcontext: reasonCtx,\n"
            "  reasonmore: reasonMore, events: evEl, eventscope: evScope };\n"
            "const document = { getElementById: id => els[id] || null };\n"
            "const inClosedSidebarSection = () => false, metPlayer = () => true, markPoliticsColumn = () => {};\n"
            "const politicsColumn = 0, patchHudMarkup = () => { politicsPatches++; };\n"
            "const worldPoliticsMatrix = () => '<table></table>', worldPoliticsKey = () => '<span>k</span>';\n"
            "const syncWarOptions = () => {}, warsForLog = w => w, warIsOngoing = w => w.ended == null;\n"
            "const measureWatchedWar = () => {}, holdWatchedWar = () => {}, warCardFor = () => null;\n"
            "const warLogKey = w => String(w.id), warParties = () => [], warSawAction = () => 0, warMomentText = () => '';\n"
            "const warBelligerentRows = () => '', warLossLedger = () => '', warEntityLink = () => '', WAR_MOMENT_TONE = {}, escapeAttr = s => String(s);\n"
            "let watchedWar = null;\n"
            "let state = { seed: 7, turn: 10, spectate: true, players: [{id:0, civ:'Rome', alive:true}, {id:1, civ:'Greece', alive:true}],\n"
            "  world_politics: { bonds: [], wars: [], attitudes: {}, partial: false },\n"
            "  wars: [{id: 1, started: 5, ended: 8, outcome: 'peace', highlights: [], peace_terms: []}] };\n"
            + function("app.js", "drawWorldPolitics") + "\n}\n"
            + function("app.js", "drawWarLog") + "\n}\n"
            "drawWorldPolitics(); state.turn = 11; drawWorldPolitics();\n"
            "drawWarLog(); state.turn = 12; drawWarLog();\n"
            "const warSteadyAtPeace = warWrites;\n"
            "state.wars = [{id: 2, started: 10, ended: null, highlights: [], peace_terms: []}];\n"
            "drawWarLog(); state.turn = 13; drawWarLog();\n"
            "const warUpdatesWhenOngoing = warWrites;\n"
            # Reasoning + Events
            "const absorbReasoning = () => {}, syncReasonOptions = () => {}, syncEventOptions = () => {};\n"
            "const livePause = { available: false };\n"
            "const reasoningLog = { cursor: 1, thoughts: [{id: 10, turn: 1, headline: 'A'}], dropped: 0, truncatedTurns: 0 };\n"
            "const reasoningAwaited = null;\n"
            "const reasonFilters = { level: 'all', topic: 'all' }, eventFilters = { player: 'all', kind: 'all' };\n"
            "let reasonRenderLimit = 50;\n"
            "const reasonFilteredThoughts = () => ({ thoughts: reasoningLog.thoughts, hasMore: false, player: 0 });\n"
            "const reasonEscape = s => s, strategyMetaHtml = (a) => a, reasonItemHtml = t => `<div data-thought-id='${t.id}'></div>`;\n"
            "const heldEv = [{id: 1, turn: 1, icon: '*', text: 'Hi', important: false, tone: ''}];\n"
            "const eventsFor = () => heldEv, eventMatchesFilters = () => true;\n"
            "const reasonTint = () => '#fff', reasonRowsMade = new WeakMap();\n"
            + function("app_setup.js", "reasonRow") + "\n}\n"
            + function("app_setup.js", "writeListRows") + "\n}\n"
            + function("app.js", "drawReasoning") + "\n}\n"
            + function("app.js", "drawEvents") + "\n}\n"
            + function("app.js", "applyLogFilter") + "\n}\n"
            "drawReasoning();\n"
            "reasoningLog.cursor = 99;\n"  # another civ's thoughts bumped global cursor, filtered list unchanged!
            "drawReasoning();\n"
            "drawEvents(); drawEvents();\n"
            "const localStorage = { setItem() {} };\n"
            "applyLogFilter(eventFilters, 'k', 'kind', 'War', 'events', drawEvents);\n"
            "console.log(JSON.stringify({callsA, callsB, limbClamped, sharedMatch, isolated, invalidatedOnTurn,\n"
            "  txt1, txt2, ev1, ev2, noDupAfterRotate, politicsPatches, politicsKeyWrites,\n"
            "  warSteadyAtPeace, warUpdatesWhenOngoing, reasonWrites, eventWrites, dsWrites}));\n"
        )
        # 1. Corner cache: 4 calls for cellA (center + 3 corners) + 2 calls for cellB (center + 1 uncached corner) = 6 (not 8)
        self.assertEqual((out["callsA"], out["callsB"]), (4, 6))
        self.assertTrue(out["limbClamped"])
        self.assertTrue(out["sharedMatch"])
        self.assertTrue(out["isolated"])
        self.assertTrue(out["invalidatedOnTurn"])
        # 2. chronicleServer: 0 extra regex runs on already-seen events + 0 duplicates after 1200-event rotation
        self.assertEqual((out["txt1"], out["txt2"], out["ev1"], out["ev2"]), (2, 2, 2, 2))
        self.assertTrue(out["noDupAfterRotate"])
        # 3. Log panels: no rebuilds on steady turns, 0 dataset.signature writes, filter clears _sig
        self.assertEqual((out["politicsPatches"], out["politicsKeyWrites"]), (1, 1))
        self.assertEqual((out["warSteadyAtPeace"], out["warUpdatesWhenOngoing"]), (1, 3))
        self.assertEqual(out["reasonWrites"], 1)
        self.assertEqual(out["eventWrites"], 2)  # 1 initial + 1 after applyLogFilter cleared _sig
        self.assertEqual(out["dsWrites"], 0)

    def test_wave22_flat_map_spatial_culling_batching_and_hidden_skip(self):
        out = node(
            "const S = 36, SQ3 = Math.sqrt(3), YS = 0.7;\n"
            "const rot = 0.45, COSR = Math.cos(rot), SINR = Math.sin(rot);\n"
            "const W = 40, H = 24, WW = () => W * S * SQ3, WH = () => H * S * 1.5;\n"
            "const mapWrapsX = () => true, mapWrapsY = () => false;\n"
            "const cam = { x: 2 * S * SQ3, y: 12 * S * 1.5 };\n"
            "const wrapNear = (v, about, p) => v + Math.round((about - v) / p) * p;\n"
            "const wrapX = x => wrapNear(x, cam.x, WW()), wrapY = y => y;\n"
            "const hexXY = (q, r) => { const wx = wrapX(S * SQ3 * (q + r / 2)) - cam.x, wy = wrapY(S * 1.5 * r) - cam.y; return [COSR*wx - SINR*wy, (SINR*wx + COSR*wy)*YS]; };\n"
            "const key = p => p[0] + ',' + p[1], elev = () => 0;\n"
            "const tileGroundColor = t => t.c;\n"
            "const DIRS = [[1,0],[-1,0],[0,1],[0,-1],[1,-1],[-1,1]];\n"
            "const tiles = [], rawMap = new Map();\n"
            "for (let row = 0; row < H; row++) {\n"
            "  const shift = (row - (row & 1)) >> 1;\n"
            "  for (let col = 0; col < W; col++) {\n"
            "    const q = col - shift;\n"
            "    const t = { pos: [q, row], c: (col + row) % 3 === 0 ? '#111' : (col + row) % 3 === 1 ? '#222' : '#333' };\n"
            "    tiles.push(t); rawMap.set(q + ',' + row, t);\n"
            "  }\n"
            "}\n"
            "let tmapGets = 0, tmapHas = 0, nbrCalls = 0;\n"
            "const TMAP = { get size() { return rawMap.size; },\n"
            "  get(k) { tmapGets++; return rawMap.get(k); },\n"
            "  has(k) { tmapHas++; return rawMap.has(k); } };\n"
            "const nbrTile = (p, d) => { nbrCalls++; return rawMap.get((p[0]+d[0]) + ',' + (p[1]+d[1])); };\n"
            "let state = { map: { width: W, height: H, tiles } };\n"
            "let fillColors = [], appends = 0;\n"
            "const appendHexPath = () => { appends++; };\n"
            "const cx = { fillStyle: '', beginPath(){}, fill() { fillColors.push(this.fillStyle); } };\n"
            + cut("app_setup.js", FLAT_BATCHING, "function strokeFlatHexBatch(") + "\n"
            # 1. Spatial culling vs brute force on rotated wrapping seam viewport
            "const halfW = 280, topY = -200, botY = 200;\n"
            "const spatial = collectFlatOnscreenTiles(halfW, topY, botY);\n"
            "const brute = [];\n"
            "for (const t of tiles) { const [x, y] = hexXY(t.pos[0], t.pos[1]); if (x >= -halfW && x <= halfW && y >= topY && y <= botY) brute.push([y, x, t]); }\n"
            "const sKeys = spatial.map(e => key(e[2].pos)).sort();\n"
            "const bKeys = brute.map(e => key(e[2].pos)).sort();\n"
            "const exactMatch = sKeys.length === bKeys.length && sKeys.every((k, i) => k === bKeys[i]);\n"
            "const probes = tmapGets;\n"
            # 2. Batched terrain fills: all spatial tiles across 3 colors -> <= 6 fills (not spatial.length fills!)
            "drawFlatTerrainBatch(spatial);\n"
            "const terrainFills = fillColors.length;\n"
            # 3. Batched fog: visSet === TMAP -> 0 fills, 0 nbrTile; partial visSet -> 2 fills (edge + deep)!
            "fillColors.length = 0; nbrCalls = 0;\n"
            "drawFlatFogBatch(spatial, TMAP);\n"
            "const specFogFills = fillColors.length, specNbrs = nbrCalls;\n"
            "const partialVis = new Set([key(spatial[0][2].pos)]);\n"
            "drawFlatFogBatch(spatial, partialVis);\n"
            "const partialFogColors = [...new Set(fillColors)].sort();\n"
            "const partialFogFills = fillColors.length;\n"
            # 4. hiddenMapViewport O(1) full-map early exit
            "let cellAtCalls = 0;\n"
            "const chartIsOpen = () => false, mapEdgeVeiled = () => false, framedHexBounds = () => ({left:0,right:1,top:0,bottom:1});\n"
            "const hiddenMapCellAt = () => { cellAtCalls++; return false; };\n"
            "const HIDDEN_MAP_TALE_REACH = 100;\n"
            + function("app.js", "hiddenMapViewport") + "\n}\n"
            "const hvFull = hiddenMapViewport(halfW, topY, botY);\n"
            "const fullSkipOk = hvFull.cells.length === 0 && hvFull.monsterCells.length === 0 && cellAtCalls === 0;\n"
            "console.log(JSON.stringify({exactMatch, count: sKeys.length, probes,\n"
            "  terrainFills, specFogFills, specNbrs, partialFogColors, partialFogFills, fullSkipOk}));\n"
        )
        self.assertTrue(out["exactMatch"])
        self.assertGreater(out["count"], 20)
        self.assertLess(out["probes"], 450)  # << 960 total tiles even rotated & tilted!
        self.assertLessEqual(out["terrainFills"], 6)
        self.assertEqual((out["specFogFills"], out["specNbrs"]), (0, 0))
        self.assertEqual(out["partialFogColors"], ["rgba(6,9,15,0.26)", "rgba(6,9,15,0.45)"])
        self.assertLessEqual(out["partialFogFills"], 4)
        self.assertTrue(out["fullSkipOk"])
        ground = function("app.js", "drawFlatGround")
        self.assertIn("collectFlatOnscreenTiles(halfW, topY, botY)", ground)
        self.assertIn("drawFlatTerrainBatch(onscreen)", ground)
        self.assertIn("drawFlatFogBatch(onscreen, visSet)", function("app_setup.js", "drawFlatVeil"))

    def test_the_flat_ground_is_one_sheet_while_units_walk_and_the_camera_glides(self):
        """Ten frames of a walk, or of a drag, paint the chart once; anything
        else that asks for a paint gets a whole one."""
        out = node("""
let clock = 1000, paintCost = 20, fallout = 0, made = 0, wraps = false, circumference = 9000;
const performance = {now: () => clock};
const paints = {ground: 0, veil: 0, over: 0}, shown = [], painted = [];
const sheet = name => {
  const canvas = {name, width: 0, height: 0, after() {}, remove() {}};
  const ink = {canvas, setTransform(k, b, c, d, x, y) { this.at = [k, x, y]; }, clearRect() {},
               drawImage(from) { shown.push([canvas.name, from.name, ...this.at.map(v => +v.toFixed(3))]); }};
  canvas.getContext = () => ink; return canvas;
};
const document = {createElement: () => sheet("sheet" + ++made)};
const cv = sheet("page"); cv.width = 900; cv.height = 400; let cx = cv.getContext("2d");
let MAPW = 900, MAPH = 400, mapLens = "", drawCost = 80, gpuNeedsSettledPaint = false, globe = false;
let state = {turn: 1, map: {tiles: [{fallout_until: 9}]}}, falloutHeld = new Set(), cameraZoom = null, cameraFlight = null, touchGesture = null;
const cam = {x: 0, y: 0, scale: 1, rot: 0, tilt: 0}, DPR = 1, S = 36, YS = 1, COSR = 1, SINR = 0;
const wrapX = x => wraps ? x + Math.round((cam.x - x) / circumference) * circumference : x, wrapY = y => y;
const mapWrapsX = () => wraps, mapWrapsY = () => false, WW = () => circumference, WH = () => 1e9;
const anim = {moves: new Map(), slotMoves: new Map()}, cameraTiltProjection = () => 1, hash2 = () => 0;
let marksDropped = 0; const dropFlatMarks = () => { marksDropped++; };
const falloutStrength = (tile, turn) => { if (turn !== undefined) throw Error("a turn nobody meant"); return fallout; };
const drawFlatFogBatch = () => { paints.veil++; painted.push(["veil", cx.canvas.name, MAPW, MAPH]); };
const drawFlatGround = () => {
  paints.ground++; clock += paintCost; painted.push(["ground", cx.canvas.name, MAPW, MAPH]);
  return {hiddenMap: {cells: []}, onscreen: [], tiles: [], visSet: null};
};
const drawFlatOverGround = ground => { paints.over++; showFlatVeil(ground); };
const draw = () => { if (!globe) drawFlatOverGround(flatGroundFor(0)); };
""" + cut("app_setup.js", "function drawFlatVeil(", "function strokeFlatHexBatch(") + """
const out = {};
const count = (name, go) => { const was = {...paints}; shown.length = painted.length = 0; go(); out[name] = [paints.ground - was.ground, paints.over - was.over]; };
const frames = (n, step) => { for (let i = 0; i < n; i++) { clock += 16; if (step) step(); drawAnimationFrame(!!step); } };
// A page with nothing walking makes no sheet.
count("still", draw); out.sheetsWhenStill = made;
// Turns that come too fast for a walk to be seen make no sheet either.
anim.moves.set(1, {}); count("fast", () => { draw(); draw(); }); out.sheetsWhenFast = made;
count("firstWalk", () => frames(10));
// Once a walk has been seen the turn's own paint is kept, and its walk paints no ground at all.
count("turn", draw); out.painted = painted.slice();
count("walk", () => frames(10)); out.order = shown.slice(0, 2); out.settles = gpuNeedsSettledPaint; out.cost = drawCost;
out.restored = [cx === cv.getContext("2d"), MAPW, MAPH];
// What a caller asks for is painted from the state, and the walk goes on from it.
count("asked", draw); count("afterAsked", () => frames(3));
// The sheet goes where the camera does, and the page is painted sharp afterwards.
count("drag", () => frames(4, () => { cam.x += 10; })); out.dragged = shown.at(-2); out.owesSharp = gpuNeedsSettledPaint;
count("resting", () => frames(3));
count("glide", () => frames(3, () => { cam.scale *= 1.02; })); out.glided = shown.at(-2)[2];
count("pastTheSheet", () => frames(2, () => { cam.x += 45; }));
count("flung", () => frames(3, () => { cam.x += 300; }));
// The seam of a world that comes round stays out of the view.
frames(1); wraps = true; count("round", () => frames(3, () => { cam.x += 1; }));
circumference = 950; count("seam", () => frames(3, () => { cam.x += 1; })); out.seamOn = painted.map(p => p[1]).slice(0, 2); wraps = false;
frames(1); state = {...state, turn: 2}; count("newState", () => frames(3));
mapLens = "settler"; count("lens", () => frames(3));
fallout = 1; state = {...state}; count("fallout", () => frames(3)); fallout = 0;
// A computer that paints the ground in time has no use for a softer picture.
paintCost = 2; state = {...state}; draw(); draw(); count("quick", () => frames(3)); paintCost = 20;
draw(); draw(); out.held = [!!flatGround.picture, marksDropped]; globe = true; frames(1); out.heldByAGlobe = [!!flatGround.picture, marksDropped];
console.log(JSON.stringify(out));
""")
        self.assertEqual((out["still"], out["sheetsWhenStill"]), ([1, 1], 0))
        self.assertEqual((out["fast"], out["sheetsWhenFast"]), ([2, 2], 0))
        self.assertEqual(out["firstWalk"], [1, 10])
        self.assertEqual(out["turn"], [1, 1])
        # Both sheets are wider than the view on every side.
        self.assertEqual(out["painted"], [["ground", "sheet1", 1028, 528], ["veil", "sheet2", 1028, 528]])
        self.assertEqual(out["restored"], [True, 900, 400])
        self.assertEqual(out["walk"], [0, 10])
        self.assertFalse(out["settles"])
        self.assertLess(out["cost"], 20)
        # The ground first, then the fog over whatever stands on it.
        self.assertEqual(out["order"], [["page", "sheet1", 1, -64, -64], ["page", "sheet2", 1, -64, -64]])
        self.assertEqual((out["asked"], out["afterAsked"]), ([1, 1], [0, 3]))
        self.assertEqual(out["drag"], [0, 4])
        self.assertEqual(out["dragged"], ["page", "sheet1", 1, -104, -64])
        self.assertTrue(out["owesSharp"])
        self.assertEqual(out["resting"], [1, 3])
        self.assertEqual(out["glide"], [0, 3])
        self.assertAlmostEqual(out["glided"], 1.061, places=3)
        self.assertGreaterEqual(out["pastTheSheet"][0], 1)
        # A camera too quick for a sheet, or a seam in view, is painted whole.
        self.assertEqual(out["flung"], [3, 3])
        self.assertEqual(out["round"], [0, 3])
        self.assertEqual((out["seam"], out["seamOn"]), ([3, 3], ["page", "page"]))
        for change in ("newState", "lens"):
            self.assertEqual(out[change], [1, 3], change)
        self.assertEqual(out["fallout"], [3, 3])
        self.assertEqual(out["quick"], [3, 3])
        self.assertEqual(out["held"], [True, 0])
        self.assertEqual(out["heldByAGlobe"], [False, 1])
        # The animation loop is the only caller that may be shown an old sheet.
        tick = function("app.js", "animTick")
        self.assertIn("drawAnimationFrame(cameraMoving);", tick)
        self.assertIn("drawAnimationFrame(true); paintMiniWithCamera(now, true);", tick)
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        self.assertEqual(app.count("drawAnimationFrame("), 2)
        # A turn that opens with nobody to order does not paint the map again.
        self.assertIn("advanceToNextActionUnit(true, true);", function("app.js", "openTurnIfNew"))
        self.assertIn("if (!painted) { draw(); drawSide(); drawUbar(); }", function("app.js", "advanceToNextActionUnit"))

    def test_wave23_globe_inradius_labels_yields_and_orbits(self):
        palette_src = (ASSETS / "app_palette.js").read_text(encoding="utf-8")
        corner_block = palette_src[palette_src.index("const PLANET_CORNER_CACHE ="):]
        setup_src = (ASSETS / "app_setup.js").read_text(encoding="utf-8")
        wave23_setup = setup_src[
            setup_src.index("const CITY_TEXT_SPRITE_FONT ="):
            setup_src.index("// ── deferred cross-file init")
        ]
        app_src = (ASSETS / "app.js").read_text(encoding="utf-8")
        unit_fill_block = app_src[
            app_src.index("const STRATEGIC_UNIT_ZOOM_OUT ="):
            app_src.index("// The outer edge of a singleton command token")
        ]
        out = node(
            "const key = p => p[0] + ',' + p[1];\n"
            "const cam = { scale: 1.4 };\n"
            "let DPR = 2, lean = true;\n"
            "const leanEffects = () => lean;\n"
            "const planetChartAntipodeFloor = () => -0.95;\n"
            + "const PLANET_PROJECT_TRIG = {latitude:NaN, longitude:NaN, roll:NaN, cosLat:1, sinLat:0, cosLon:1, sinLon:0, cosRoll:1, sinRoll:0};\n"
            + function("app.js", "planetProjectTrig") + "\n}\n"
            + function("app.js", "planetProject") + "\n}\n"
            + corner_block + "\n"
            + function("app.js", "planetCellGeometry") + "\n}\n"
            + function("app.js", "planetCellInradius") + "\n}\n"
            + "let planetFrameCellStamp = 0;\n"
            + function("app.js", "planetFrameCellIndex") + "\n}\n"
            + unit_fill_block + "\n"
            + function("app.js", "skySatelliteSite") + "\n}\n"
            + wave23_setup + "\n"
            # 1. Exact match of planetCellInradiusFromCache vs planetCellInradius(planetCellGeometry)
            "const norm = v => { const l = Math.hypot(v[0], v[1], v[2]); return [v[0]/l, v[1]/l, v[2]/l]; };\n"
            "const pts = [\n"
            "  norm([0.85, 0.25, 0.3]), norm([0.92, 0.12, 0.35]), norm([0.95, 0.0, 0.22]),\n"
            "  norm([0.88, -0.1, 0.12]), norm([0.78, 0.05, 0.08]), norm([0.76, 0.2, 0.18]),\n"
            "  norm([0.1, 0.99, -0.05]), norm([-0.2, 0.96, -0.15]), norm([0.2, 0.95, 0.2]),\n"
            "];\n"
            "const corners = new Float64Array(pts.length * 3);\n"
            "pts.forEach((p, i) => { corners[3*i]=p[0]; corners[3*i+1]=p[1]; corners[3*i+2]=p[2]; });\n"
            "const cellA = { center: norm([0.86, 0.08, 0.22]), ids: [0,1,2,3,4,5] };\n"
            "const cellB = { center: norm([0.05, 0.98, 0.02]), ids: [6,7,8] };\n"
            "const PLANET = { corners, cells: new Map([['0,0', cellA], ['1,0', cellB]]) };\n"
            "const tileA = { pos: [0,0] }, tileB = { pos: [1,0] };\n"
            "const TMAP = new Map([['0,0', tileA], ['1,0', tileB]]);\n"
            "const camG = { latitude: 0.31, longitude: -0.42, roll: 0.18, radius: 220, chart: false, solid: null };\n"
            "const scaleG = 1.6, radiusG = camG.radius * scaleG, cxG = 400, cyG = 300;\n"
            "const geomA = planetCellGeometry(tileA, camG, scaleG, cxG, cyG);\n"
            "const refInA = planetCellInradius({ points: geomA.points, center: geomA.center });\n"
            "const geomB = planetCellGeometry(tileB, camG, scaleG, cxG, cyG);\n"
            "const refInB = planetCellInradius({ points: geomB.points, center: geomB.center });\n"
            "let fullProjCalls = 0, inradCalls = 0;\n"
            "const idx = planetFrameCellIndex([],\n"
            "  t => { fullProjCalls++; return planetCellGeometry(t, camG, scaleG, cxG, cyG); },\n"
            "  c => planetProject(c.center, camG, scaleG, cxG, cyG),\n"
            "  (c, ctr) => { inradCalls++; return planetCellInradiusFromCache(c, ctr, camG, scaleG, cxG, cyG, radiusG); });\n"
            "const hitA = idx.center('0,0'), hitA2 = idx.center('0,0');\n"
            "const fastInA = planetCellInradius(hitA), fastInA2 = planetCellInradius(hitA2);\n"
            "const hitB = idx.center('1,0');\n"
            "const fastInB = planetCellInradius(hitB);\n"
            # Chart mode exact check
            "const camC = { ...camG, chart: true };\n"
            "const geomC = planetCellGeometry(tileA, camC, scaleG, cxG, cyG);\n"
            "const refInC = planetCellInradius({ points: geomC.points, center: geomC.center });\n"
            "const fastInC = planetCellInradiusFromCache(cellA, geomC.center, camC, scaleG, cxG, cyG, radiusG);\n"
            # 2. strategicUnitFill memoization
            "let logCalls = 0;\n"
            "const realLog = Math.log;\n"
            "Math.log = x => { logCalls++; return realLog(x); };\n"
            "const f1 = strategicUnitFill(1.25), c1 = logCalls;\n"
            "const f2 = strategicUnitFill(1.25), c2 = logCalls;\n"
            "const f3 = strategicUnitFill(2.0), c3 = logCalls;\n"
            "Math.log = realLog;\n"
            # 3. drawCityStrokedText sprite cache & LRU eviction
            "let strokes = 0, drawImgs = 0, zeroed = 0;\n"
            "globalThis.document = {\n"
            "  createElement() {\n"
            "    let w = 0, h = 0;\n"
            "    return {\n"
            "      get width() { return w; }, set width(v) { if (v === 0 && w > 0) zeroed++; w = v; },\n"
            "      get height() { return h; }, set height(v) { h = v; },\n"
            "      getContext() { return { measureText: t => ({ width: t.length * 7 }), setTransform(){}, strokeText(){ strokes++; }, fillText(){} }; }\n"
            "    };\n"
            "  }\n"
            "};\n"
            "const fakeCtx = { getTransform: () => ({ a: 2, b: 0 }), drawImage() { drawImgs++; } };\n"
            "drawCityStrokedText(fakeCtx, 'Rome', 100, 50, 800, 12.2, '#fff', '#07100f', 3.5, 'alphabetic');\n"
            "drawCityStrokedText(fakeCtx, 'Rome', 110, 52, 800, 12.8, '#fff', '#07100f', 3.5, 'alphabetic');\n"
            "const strokesAfterZoomReuse = strokes;\n"
            "for (let i = 0; i < 140; i++) drawCityStrokedText(fakeCtx, 'City' + i, 0, 0, 800, 12, '#fff', '#07100f', 3.5, 'alphabetic');\n"
            # 4. drawSkySatelliteOrbitPath affine ellipse accuracy & edge-on fallback
            "const basis = { ring: 1.85, ux: 0.8, uy: 0.6, uz: 0, wx: -0.36, wy: 0.48, wz: 0.8 };\n"
            "const view = { ...camG, radius: 1 };\n"
            "const MAPW = 800, MAPH = 600;\n"
            "let xform = null, arcs = [], lineTos = 0, clips = 0;\n"
            "const orbitCtx = {\n"
            "  save(){}, restore(){}, beginPath(){}, stroke(){}, rect(){}, clip(){ clips++; },\n"
            "  transform(a,b,c,d,e,f) { xform = [a,b,c,d,e,f]; },\n"
            "  arc(x, y, r, from, to) { arcs.push([from, to]); }, moveTo(){}, lineTo(){ lineTos++; }\n"
            "};\n"
            "drawSkySatelliteOrbitPath(orbitCtx, basis, view, radiusG, cxG, cyG);\n"
            "const arcCalls = arcs.length, orbitXform = xform;\n"
            # The arcs are the ring less what crosses the disc, whatever way it leans, and nothing is clipped.
            "let astray = 0, looked = 0; const arcsOf = new Set();\n"
            "for (let i = 0; i < 60; i++) {\n"
            "  const lean = i * .7, node = i * 1.3, ring = 1.05 + (i % 7) * .4;\n"
            "  const b = {ring, ux:Math.cos(node), uy:Math.sin(node), uz:0,\n"
            "    wx:-Math.sin(node) * Math.cos(lean), wy:Math.cos(node) * Math.cos(lean), wz:Math.sin(lean)};\n"
            "  arcs = []; drawSkySatelliteOrbitPath(orbitCtx, b, view, radiusG, cxG, cyG); arcsOf.add(arcs.length);\n"
            "  for (let s = 0; s < 720; s++) {\n"
            "    const a = s / 720 * 2 * Math.PI, p = planetProject(skySatelliteSite(b, a), view, radiusG, cxG, cyG);\n"
            "    const off = Math.hypot(p.x - cxG, p.y - cyG) - radiusG;\n"
            "    if (Math.abs(off) < 1e-6) continue;\n"
            "    const drawn = arcs.some(([from, to]) => [-2, -1, 0, 1, 2].some(k => a + k * 2 * Math.PI >= from && a + k * 2 * Math.PI <= to));\n"
            "    looked++; if (drawn !== off > 0) astray++;\n"
            "  }\n"
            "}\n"
            "const roundTheDisc = {astray, looked, clips, arcsOf: [...arcsOf].sort()};\n"
            "xform = orbitXform;\n"
            "arcs = []; drawSkySatelliteOrbitPath(orbitCtx, {ring:.9, ux:1, uy:0, uz:0, wx:0, wy:0, wz:1}, view, radiusG, cxG, cyG);\n"
            "roundTheDisc.within = arcs.length; xform = orbitXform;\n"
            "let maxErr = 0;\n"
            "for (let s = 0; s <= 72; s++) {\n"
            "  const a = s / 72 * 6.283;\n"
            "  const ref = planetProject(skySatelliteSite(basis, a), view, radiusG, cxG, cyG);\n"
            "  const ca = Math.cos(a), sa = Math.sin(a);\n"
            "  const ex = xform[0]*ca + xform[2]*sa + xform[4];\n"
            "  const ey = xform[1]*ca + xform[3]*sa + xform[5];\n"
            "  maxErr = Math.max(maxErr, Math.hypot(ex - ref.x, ey - ref.y));\n"
            "}\n"
            "const chartLineBefore = lineTos;\n"
            "drawSkySatelliteOrbitPath(orbitCtx, basis, { ...view, chart: true }, radiusG, cxG, cyG);\n"
            "const chartFallbackLines = lineTos - chartLineBefore, chartClips = clips;\n"
            # 5. planetWorkedTileSet caching
            "const cities1 = [{ citizens: { worked_tiles: [[0,0],[1,0]] } }];\n"
            "const w1 = planetWorkedTileSet(cities1), w2 = planetWorkedTileSet(cities1);\n"
            "const w3 = planetWorkedTileSet([{ citizens: { worked_tiles: [[2,0]] } }]);\n"
            "console.log(JSON.stringify({\n"
            "  errA: Math.abs(fastInA - refInA), errB: Math.abs(fastInB - refInB), errC: Math.abs(fastInC - refInC),\n"
            "  sameA: fastInA === fastInA2, fullProjCalls, inradCalls, tileMatch: hitA.tile === tileA,\n"
            "  sharedRadius: hitA._calc === hitB._calc,\n"
            "  fillSame: f1 === f2, fillLogs: [c1, c2, c3], fillDiff: f3 < f1,\n"
            "  strokesAfterZoomReuse, drawImgs, spriteSize: cityTextSprites.map.size, zeroed,\n"
            "  arcCalls, maxErr, chartFallbackLines, chartClips, roundTheDisc,\n"
            "  workedSameRef: w1 === w2, workedRebuilt: w3 !== w1 && w3.has('2,0') && !w3.has('0,0')\n"
            "}));\n"
        )
        self.assertLess(out["errA"], 1e-12)
        self.assertLess(out["errB"], 1e-12)
        self.assertLess(out["errC"], 1e-12)
        self.assertTrue(out["sameA"])
        self.assertEqual(out["fullProjCalls"], 0)
        self.assertEqual(out["inradCalls"], 2)
        self.assertTrue(out["sharedRadius"])
        self.assertTrue(out["tileMatch"])
        self.assertTrue(out["fillSame"])
        self.assertEqual(out["fillLogs"], [1, 1, 2])
        self.assertTrue(out["fillDiff"])
        self.assertEqual(out["strokesAfterZoomReuse"], 1)
        self.assertEqual(out["drawImgs"], 142)
        self.assertEqual(out["spriteSize"], 128)
        self.assertGreaterEqual(out["zeroed"], 12)
        self.assertEqual(out["arcCalls"], 1)
        self.assertLess(out["maxErr"], 1e-9)
        self.assertEqual(out["roundTheDisc"]["astray"], 0)
        self.assertGreater(out["roundTheDisc"]["looked"], 40000)
        self.assertEqual(out["roundTheDisc"]["arcsOf"], [1, 2])
        self.assertEqual(out["roundTheDisc"]["clips"], 0)
        self.assertEqual(out["roundTheDisc"]["within"], 0)
        self.assertEqual(out["chartFallbackLines"], 72)
        self.assertEqual(out["chartClips"], 1)
        self.assertTrue(out["workedSameRef"])
        self.assertTrue(out["workedRebuilt"])
        planet_map = function("app.js", "drawPlanetMap")
        self.assertNotIn(": gpuInk ? planetCells(camera, scale, centerX, centerY)", planet_map)
        self.assertIn("planetCellInradiusFromCache(", planet_map)
        self.assertIn("drawCityStrokedText(", planet_map)
        self.assertIn("cellByKey.center", function("app.js", "planetUnitWalk"))
        self.assertIn("cellByKey.center", function("app.js", "planetStrikeLunge"))
        self.assertIn("cellByKey.center", function("app.js", "drawPlanetCombatEffects"))
        self.assertIn("drawSkySatelliteOrbitPath(", function("app.js", "drawSkySatellites"))
        # Neither asks for a clip as wide as the stage, which is painted in memory and uploaded every frame.
        for sky in (planet_map, function("app.js", "drawSkySatellites"), function("app.js", "drawSkyStars")):
            self.assertNotIn(".clip(\"evenodd\")", sky)


class TheTileOverAnEdge(unittest.TestCase):
    def test_the_grid_finds_the_tile_the_key_finds_in_every_kind_of_world(self):
        said = node("""
let state = null, TMAP = new Map(), indexedTiles = null, planet = false;
let FLAT_MAP_WRAP_X = true, FLAT_MAP_WRAP_Y = false;
const planetMap = () => planet, key = p => p[0] + "," + p[1];
const DIRS = [[1, 0], [1, -1], [0, -1], [-1, 0], [-1, 1], [0, 1]];
""" + "\n}\n".join([function("app.js", name) for name in (
            "worldWrapsX", "mapWrapsX", "mapWrapsY", "offsetColumn", "canonicalOffsetPos", "canonPos")])
            + "\n}\nlet tileGrid = null;\n" + "\n}\n".join(function("app.js", name) for name in (
            "tileCells", "knowsCell", "mapRow", "mapColumn", "nbrTile", "hiddenMapCellAt", "veilDrawsGroundAt",
            "wrapNear", "wrapX", "wrapY")) + "\n}\n"
            + function("app_palette.js", "tilesByCell") + """
}
const world = (width, height, wrap_x, known) => {
  const tiles = [];
  for (let row = 0; row < height; row++) for (let col = 0; col < width; col++)
    if (known(col, row)) tiles.push({pos: [col - Math.floor(row / 2), row]});
  state = {map: {width, height, wrap_x, tiles}};
  indexedTiles = tiles; TMAP = new Map(tiles.map(tile => [key(tile.pos), tile]));
};
let asked = 0, wrong = 0, found = 0;
const compare = () => {
  for (let row = -2; row < state.map.height + 2; row++) for (let q = -9; q < state.map.width + 3; q++)
    for (const d of [...DIRS, [2, -1], [-3, 2]]) {
      const old = TMAP.get(key(canonPos([q + d[0], row + d[1]]))), now = nbrTile([q, row], d);
      asked++; if (old) found++; if (old !== now) wrong++;
    }
};
for (const wraps of [true, false]) for (const across of [true, false]) for (const down of [true, false])
  for (const known of [() => true, (col, row) => (col * 7 + row * 5) % 3 > 0]) for (const round of [true, false]) {
    FLAT_MAP_WRAP_X = across; FLAT_MAP_WRAP_Y = down; planet = round;
    world(11, 8, wraps, known); compare();
  }
const everyWorld = {asked, wrong, found: found > 1000};
// A turn gives a changed tile a new object, in the same index: the grid has to follow.
planet = false; FLAT_MAP_WRAP_X = true; FLAT_MAP_WRAP_Y = false; world(11, 8, true, () => true); compare();
const next = [...indexedTiles], at = next[20].pos;
next[20] = {pos: at, road: 1}; TMAP.set(key(at), next[20]);
indexedTiles = next; state = {map: {...state.map, tiles: next}};
const followed = nbrTile([at[0] - 1, at[1]], DIRS[0]) === next[20];
// A switch in the display settings counts from the next question.
const over = nbrTile([10, 0], DIRS[0]); FLAT_MAP_WRAP_X = false; const wall = nbrTile([10, 0], DIRS[0]) === undefined;
// A tile off the sheet has no cell, so that world is asked by key.
indexedTiles = [...next, {pos: [40, 2]}]; TMAP.set("40,2", indexedTiles.at(-1)); state = {map: {...state.map, tiles: indexedTiles}};
const strayed = nbrTile([39, 2], DIRS[0]) === indexedTiles.at(-1) && tileGrid.cells === null;
// Whether a hex is unknown, and whether this copy of it is the one that is drawn: as the
// words said it, for every hex in and round a frame, wherever the camera stands.
const S = 24, SQ3 = Math.sqrt(3), cam = {x: 0, y: 0};
const WW = () => S * SQ3 * state.map.width, WH = () => S * 1.5 * state.map.height;
let edge = true, unknown = 0, drawn = 0, looked = 0, astray = 0;
const chartIsOpen = () => false, mapEdgeVeiled = () => edge;
const inWords = (q, r) => {
  const pos = canonPos([q, r]), col = offsetColumn(pos);
  const off = pos[1] < 0 || pos[1] >= state.map.height || col < 0 || col >= state.map.width;
  const x = S * SQ3 * (q + r / 2), y = S * 1.5 * r;
  const here = Math.abs(wrapX(x) - x) <= 1e-6 && Math.abs(wrapY(y) - y) <= 1e-6;
  return [off ? edge : !TMAP.has(key(pos)), here && !off && TMAP.has(key(pos))];
};
const look = () => {
  for (const veiled of [true, false]) for (const at of [[0, 0], [310, 90], [-900, 260]]) {
    edge = veiled; [cam.x, cam.y] = at;
    for (let r = -11; r < state.map.height + 11; r++) for (let q = -20; q < state.map.width + 20; q++) {
      const [hidden, ground] = inWords(q, r); looked++;
      if (hidden) unknown++; if (ground) drawn++;
      if (hiddenMapCellAt(q, r) !== hidden || veilDrawsGroundAt(q, r) !== ground) astray++;
    }
  }
};
look();   // the tile off the sheet still in it
for (const wraps of [true, false]) for (const across of [true, false]) for (const down of [true, false])
  for (const known of [() => true, () => false, (col, row) => (col * 7 + row * 5) % 3 > 0]) {
    FLAT_MAP_WRAP_X = across; FLAT_MAP_WRAP_Y = down;
    world(11, 8, wraps, known); look();
  }
// The veil builds no word for a hex: it asks some thousands of them at every drawing.
let words = 0; const has = TMAP.has; TMAP.has = function (...given) { words++; return has.apply(this, given); };
for (let q = -20; q < 30; q++) { hiddenMapCellAt(q, 3); veilDrawsGroundAt(q, 3); }
const veil = {looked, astray, words, both: unknown > 1000 && drawn > 1000};
console.log(JSON.stringify({everyWorld, wrong, followed, over: over.pos, wall, strayed, veil}));
""")
        self.assertGreater(said["everyWorld"]["asked"], 20000)
        self.assertTrue(said["everyWorld"]["found"])
        self.assertEqual((said["everyWorld"]["wrong"], said["wrong"]), (0, 0))
        self.assertTrue(said["followed"])
        self.assertEqual((said["over"], said["wall"]), ([0, 0], True))
        self.assertTrue(said["strayed"])
        self.assertGreater(said["veil"]["looked"], 100000)
        self.assertTrue(said["veil"]["both"])
        self.assertEqual((said["veil"]["astray"], said["veil"]["words"]), (0, 0))


class PanelsArePaintedInOnePass(unittest.TestCase):
    """The standings and the tracker change every turn, so nothing in them may ask for a sheet of its own.

    Text under an `opacity`, a blurred inner shadow and a rounded cut inside a rounded cut are each painted
    off the screen and laid over the panel, every time a number beside them changes.
    """

    @classmethod
    def setUpClass(cls):
        index = (ASSETS.parent / "index.html").read_text(encoding="utf-8")
        sheet = re.sub(r"/\*.*?\*/", "", re.search(r"<style[^>]*>(.*?)</style>", index, re.S).group(1), flags=re.S)
        cls.rules = [(" ".join(names.split()), body) for names, body in re.findall(r"([^{}]+)\{([^{}]*)\}", sheet)]

    def said(self, part: str, about: str) -> list[tuple[str, str]]:
        """The values `about` is given by the rules that have a selector ending in `part`."""
        return [(names, value.strip()) for names, body in self.rules
                if any(re.search(part + r"(?::[\w-]+(?:\([^)]*\))?|\.[\w-]+)*$", name.strip()) for name in names.split(","))
                for value in re.findall(rf"(?:^|;)\s*{about}\s*:([^;]+)", body)]

    def test_text_that_changes_is_dimmed_in_its_colour(self):
        for part in (r"\.odds-start", r"\.odds-now", r"\.odds-move", r"\.hud-city-caret", r"\.hud-city-stat b"):
            self.assertEqual(self.said(part, "opacity"), [], part)
        for part in (r"\.odds-start", r"\.hud-city-caret"):
            self.assertTrue(self.said(part, "color"), part)

    def test_a_meter_has_no_inner_shadow(self):
        self.assertTrue(self.said(r"\.victory-meter", "background"))
        for part in (r"\.victory-meter", r"\.victory-half"):
            self.assertEqual(self.said(part, "box-shadow"), [], part)

    def test_the_tracker_is_cut_by_its_rail_alone(self):
        self.assertEqual(self.said("#victoryhud", "overflow"), [])
        self.assertEqual([value for _, value in self.said(r"\.victory-region", "overflow")], ["visible"])
        self.assertTrue(self.said(r"#victoryhud \.hud-rail", "overflow-y"))

    def test_a_name_is_not_cut_round_while_it_rests(self):
        rest = [value for names, value in self.said(r"#playerhud \.diplomacy-identity", "border-radius")
                if ":hover" not in names]
        self.assertEqual(rest, ["0"])


class HandOnTheCamera(unittest.TestCase):
    """While a hand moves the globe its pictures come before the next turn.

    A slow computer painted turn after turn, each on the frame it was ready,
    and the camera's own pictures were held to half of the time left over: in
    a zoom every picture of the globe was a turn's (2026-12-22).
    """

    CLOCK = """
let clock = 1000;
const performance = {now: () => clock};
"""

    def budget(self):
        return cut("app.js", "const MAX_ANIMATION_PAINT_SHARE =", "function animTick(now)")

    def test_a_ready_turn_waits_for_the_camera_and_for_nobody_else(self):
        out = node(self.CLOCK + self.budget() + """
let drawCost = 20, specPending = null, specRestUntil = 0, lastSpecFrameAt = 0, lastSeed2 = 7;
let state = {seed: 7}, tileStore = null, sel = null, selCity = null, next = null, turns = 0;
const animationRefreshInterval = () => 1000 / 60, requestAnimationFrame = frame => { next = frame; };
const samePausedSnapshot = () => false, heldFinishedWorld = () => 0, adoptTiles = () => {};
const specFetch = () => { specPending ||= {seed: 7}; };
const render = () => { turns++; clock += 50; };
const heard = {}, addEventListener = (kind, act) => { heard[kind] = act; };
""" + cut("app.js", "let answerOwed = false", "// Take over a replacement server process") + """
// A second of refreshes with a turn always ready, each picture of the camera taking 10 ms.
const second = (hand, edge = null) => {
  const before = turns, end = clock + 1000; let camera = 0;
  while (clock < end) {
    if (hand) cameraHandAt = clock;
    if (edge) heard.pointermove(edge);
    const had = turns; clock = (Math.floor(clock / 16.7 + 1e-6) + 1) * 16.7; next();
    if (turns === had && animationPaintInterval(clock, false) < 16) { camera++; clock += 10; }
  }
  return {turns: turns - before, camera};
};
specPending = {seed: 7};
const still = second(false), held = second(true), after = second(false);
const edge = second(false, {buttons: 1}), passing = second(false, {buttons: 0});
console.log(JSON.stringify({still, held, after, edge, passing}));
""")
        # Fifty milliseconds a turn: as many as fit when nobody touches the globe, before and after.
        self.assertGreaterEqual(out["still"]["turns"], 14)
        self.assertGreaterEqual(out["after"]["turns"], 14)
        self.assertEqual(out["still"]["camera"], 0)
        # A seventh of the time under a hand, and the camera has every refresh in between.
        self.assertTrue(2 <= out["held"]["turns"] <= 3, out)
        self.assertGreaterEqual(out["held"]["camera"], 45)
        # The same for a panel's edge or a slider dragged, and nothing for a pointer only passing by.
        self.assertTrue(2 <= out["edge"]["turns"] <= 3, out)
        self.assertEqual(out["edge"]["camera"], 0, "the camera's own rate is left alone")
        self.assertGreaterEqual(out["passing"]["turns"], 14)

    def test_a_turn_never_waits_longer_than_the_cap(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        # Whether the turn was drawn in one picture or in two.
        self.assertEqual(app.count("turnGivesWayUntil = performance.now() + Math.min(HAND_TURN_WAIT_MS, "
                                   "HAND_TURN_WAIT * turnCost);"), 2)
        self.assertIn("const HAND_TURN_WAIT = 6, HAND_TURN_WAIT_MS = 1000, HAND_ON_CAMERA_MS = 150;", app)

    def test_a_drag_is_painted_once_a_refresh_however_many_moves_it_sent(self):
        out = node(self.CLOCK + self.budget() + """
let drawCost = 20, dragOwesPaint = false, gpuNeedsSettledPaint = true, lastIdleDraw = 0, lastMiniDraw = 0;
let miniBehindCamera = false, cameraZoom = null, touchGesture = null, draws = 0, minis = 0;
const state = {}, dragState = {controlled: true, lastT: 1000};
const requestAnimationFrame = () => {}, recordPerformanceFrame = () => {}, advanceUserCameraMotion = () => false;
const advanceCameraFollow = () => false, spinRunning = () => false, planetGpuCanAnimate = () => false;
const planetEmpireLabelsSettling = () => false, planetSkyAnimating = () => false, flatSkyAnimating = () => false;
const animationRefreshInterval = () => 1000 / 60, drawMini = () => minis++, paintMiniWithCamera = () => minis++;
const anim = {moves: new Map(), slotMoves: new Map(), floats: [], sparks: [], deaths: [], blasts: []};
const drawAnimationFrame = () => { draws++; };
""" + function("app.js", "animTick") + "\n}\n" + """
for (let refresh = 0; refresh < 10; refresh++) {
  for (let move = 0; move < 3; move++) dragOwesPaint = true;
  clock += 16.7; dragState.lastT = clock; animTick(clock);
}
const dragged = draws; animTick(clock += 16.7);
console.log(JSON.stringify({dragged, idle: draws - dragged, minis, hand: handOnCamera(clock)}));
""")
        self.assertEqual(out["dragged"], 10)
        self.assertEqual(out["idle"], 0)
        self.assertEqual(out["minis"], 10)
        self.assertTrue(out["hand"])
        moves = cut("app.js", 'window.addEventListener("pointermove", ev => {\n  if (ev.pointerType === "touch") return;\n  if (dragState',
                    "  if (rdrag && ev.pointerId === rdrag.pointerId) {")
        self.assertNotIn("draw();", moves)
        self.assertEqual(moves.count("dragOwesPaint = true;"), 6)
        # A turn painted in the same refresh has shown the drag already.
        self.assertIn("dragOwesPaint = false;", function("app.js", "render"))

    def test_two_threads_draw_a_world_that_turns_by_itself_every_second_refresh(self):
        out = node(self.CLOCK + self.budget() + """
let drawCost = 2, dragOwesPaint = false, gpuNeedsSettledPaint = false, lastIdleDraw = 0, lastMiniDraw = 0;
let miniBehindCamera = false, cameraZoom = null, touchGesture = null, dragState = null, draws = 0, lean = true, alone = true;
let worldTurnsAlone = true, follows = false;
const state = {trail: {}}, window = {__civvisBeta: {}}, TURN_SEEK = {paintDue: false};
const requestAnimationFrame = () => {}, recordPerformanceFrame = () => {}, leanEffects = () => lean;
const advanceUserCameraMotion = () => { worldTurnsAlone = alone; return true; };
const advanceCameraFollow = () => follows, spinRunning = () => true, planetGpuCanAnimate = () => false;
const planetEmpireLabelsSettling = () => false, planetSkyAnimating = () => false, flatSkyAnimating = () => false;
const animationRefreshInterval = () => 1000 / 60, drawMini = () => {}, paintMiniWithCamera = () => {};
const anim = {moves: new Map(), slotMoves: new Map(), floats: [], sparks: [], deaths: [], blasts: []};
const drawAnimationFrame = () => { draws++; }, noteDrawCost = () => {};
""" + function("app.js", "animTick") + "\n}\n" + """
const second = (cores) => {
  Object.defineProperty(globalThis, "navigator", {value: {hardwareConcurrency: cores}, configurable: true});
  draws = 0; for (let refresh = 0; refresh < 60; refresh++) animTick(clock += 1000 / 60);
  return draws;
};
const two = second(2), four = second(4), unsaid = second(undefined);
lean = false; const quick = second(2); lean = true;
follows = true; const followed = second(2); follows = false;
alone = false; const hand = second(2); alone = true;
console.log(JSON.stringify({two, four, unsaid, quick, followed, hand, after: second(2)}));
""")
        self.assertEqual((out["two"], out["after"]), (30, 30))
        # More threads, a browser that does not say, a computer that is quick enough, a
        # unit that is followed and a hand on the globe: every refresh.
        for name in ("four", "unsaid", "quick", "followed", "hand"):
            self.assertEqual(out[name], 60, name)

    def test_names_keep_their_size_under_a_hand_and_are_made_a_few_at_a_time(self):
        out = node(self.CLOCK + """
let hand = false, gpuNeedsSettledPaint = false, strokes = 0;
const handOnCamera = () => hand, DPR = 1, shown = [];
const document = {createElement: () => ({width: 0, height: 0, getContext: () => ({
  measureText: text => ({width: text.length * 7}), setTransform() {}, fillText() {}, strokeText() { strokes++; clock += 2; }})})};
const page = {getTransform: () => ({a: 1, b: 0}), drawImage(canvas, x, y, w, h) { shown.push([canvas, w]); }};
""" + cut("app_setup.js", "const CITY_TEXT_SPRITE_FONT =", "// On an orthographic globe, a circular satellite orbit") + """
const picture = (size, names) => {
  cityTextSprites.spent = 0; shown.length = 0; strokes = 0; gpuNeedsSettledPaint = false;
  for (let i = 0; i < names; i++) drawCityStrokedText(page, "City" + i, 0, 0, 800, size, "#fff", "#000", 3.5, "alphabetic");
  return {drawn: shown.length, made: strokes, again: gpuNeedsSettledPaint, wide: Math.max(...shown.map(s => s[1]))};
};
const first = picture(11, 40);
hand = true; const zooming = picture(14, 40), more = picture(14, 40), fresh = picture(14, 60);
hand = false; const settled = picture(14, 60), rest = picture(14, 60);
// A cut to another view on turn 5: named over the next pictures, or with the next turn's.
let state = {turn: 5}, viewChanging = true; cityTextSprites.cutTurn = 5;
const cutTo = picture(17, 60); viewChanging = false; const after = picture(17, 60); state = {turn: 6}; const turned = picture(17, 60);
console.log(JSON.stringify({first, zooming, more, fresh, settled, rest, cutTo, after, turned}));
""")
        self.assertEqual((out["first"]["drawn"], out["first"]["made"]), (40, 40))
        # Every name is there at once, four of them new; the others stretched to the size asked.
        self.assertEqual(out["zooming"]["drawn"], 40)
        self.assertEqual(out["zooming"]["made"], 4)
        self.assertTrue(out["zooming"]["again"])
        self.assertGreater(out["zooming"]["wide"], out["first"]["wide"] * 1.2)
        self.assertEqual(out["more"]["made"], 4)
        # One that has never been drawn waits its turn, and all are right once the hand is gone.
        self.assertLess(out["fresh"]["drawn"], 60)
        self.assertEqual(out["settled"]["drawn"], 60)
        self.assertFalse(out["settled"]["again"])
        self.assertEqual(out["rest"]["made"], 0)
        # "Watch as" is answered with a few new names, twice as many follow, and a turn has them all.
        self.assertEqual((out["cutTo"]["made"], out["cutTo"]["drawn"], out["cutTo"]["again"]), (9, 60, True))
        self.assertEqual((out["after"]["made"], out["after"]["again"]), (17, True))
        self.assertEqual((out["turned"]["made"], out["turned"]["drawn"], out["turned"]["again"]), (34, 60, False))
        self.assertIn("cityTextSprites.cutTurn = seen.turn;\n    render(seen, false);", (ASSETS / "app_setup.js").read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
