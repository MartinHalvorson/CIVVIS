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
TEXT_RULES = "// ---- The text fitter asks each panel only for the rules that can be in it"
BIAS = "// ---- The standings' identity bias is read once per band, not once per frame"
TAILS = "// ---- A movement tail reuses its colours' gradient instead of making two a frame"
GAUGE = "// ---- The turn gauge steps when turns come faster than it can glide"
LOOKUPS = "// ---- Two per-turn questions answered from what the turn already has"
ROADS = "// ---- A road's last priced estimate holds for a few turns"
REVEAL = "// ---- The exhibition's stage appears once its first world is in place"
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
        return node(stand_in + cut("app_setup.js", MAP_AREA, TEXT_RULES) + "\n" + steps +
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
        return node(self.STAND_IN + cut("app_setup.js", TEXT_RULES, BIAS) +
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
    """The exhibition's stage is shown two frames after its first world is marked, or after the fallback."""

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
            "const look = () => seen.push(classes.has('stage-settled'));\n"
        )
        return node(stand_in + cut("app_setup.js", REVEAL, AFTER) + "\n" + steps +
                    "\nconsole.log(JSON.stringify(seen));\n")

    def test_the_stage_waits_for_the_first_world_and_two_frames(self):
        steps = "look(); frame(); look(); page.classList.add('seat-known'); look(); frame(); look(); frame(); look();"
        self.assertEqual(self.shown(["exhibition-boot"], steps), [False, False, False, False, True])

    def test_a_world_that_never_comes_shows_the_stage_anyway(self):
        steps = "look(); seen.push(timer.ms); timer.fn(); look();"
        self.assertEqual(self.shown(["exhibition-boot"], steps), [False, 8000, True])

    def test_other_pages_are_left_alone(self):
        steps = "look(); seen.push(timer === null && observer === null);"
        self.assertEqual(self.shown([], steps), [False, True])

    def test_only_the_exhibition_holds_its_stage_back(self):
        index = (ASSETS.parent / "index.html").read_text(encoding="utf-8")
        head = index[:index.index("</script>")]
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
      stroke() { const scale = Math.hypot(matrix[0], matrix[1]);
                 const g = this.strokeStyle; const [x0, y0, x1, y1] = g.axis;
                 strokes.push({path, width: this.lineWidth * scale, alpha: this.globalAlpha, stops: g.stops,
                               axis: [...apply(matrix, [x0, y0]), ...apply(matrix, [x1, y1])]}); },
    };
    let strokePlanetTailRoute = function (points, color, trim, alpha) { originals.push(points.length); };
    """

    def strokes(self, steps: str):
        return node(self.STAND_IN + cut("app_setup.js", TAILS, GAUGE) + "\n" + steps +
                    "\nconsole.log(JSON.stringify({made: made.length, strokes, originals}));\n")

    def test_each_stroke_lands_where_it_did_with_its_ramp_from_head_to_tail(self):
        out = self.strokes("strokePlanetTailRoute([{x: 100.5, y: 40}, {x: 112, y: 52.25}, {x: 131, y: 49}], '#c03030', '#ffe08a', .6);")
        trim, tint = out["strokes"]
        for stroke, width, colour in ((trim, 2.2, "#ffe08a"), (tint, 1.1, "#c03030")):
            for got, want in zip(stroke["path"], [[100.5, 40], [112, 52.25], [131, 49]]):
                self.assertAlmostEqual(got[0], want[0], places=9); self.assertAlmostEqual(got[1], want[1], places=9)
            self.assertAlmostEqual(stroke["width"], width, places=9)
            for got, want in zip(stroke["axis"], [100.5, 40, 131, 49]):
                self.assertAlmostEqual(got, want, places=9)
            self.assertEqual(stroke["stops"], [[0, colour + "66"], [1, colour + "e6"]])
            self.assertEqual(stroke["alpha"], .6)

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
    const focused = {matches: s => s === "[data-hud-pace], [data-hud-fog]" && focused.isPace};
    const document = {activeElement: null};
    let hudPaceHeldOpen = function () { return null; };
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
            "const seen = [hudPaceHeldOpen()];"
            " document.activeElement = focused; focused.isPace = false; seen.push(hudPaceHeldOpen());"
            " focused.isPace = true; seen.push(hudPaceHeldOpen());"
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


class ChartClock(unittest.TestCase):
    def test_a_turn_s_chart_restarts_the_chart_painter_s_clock(self):
        render = function("app.js", "render")
        painted = render.index("draw(); drawSide(newWorld); drawMini(); drawPlayerHud();")
        clock = render.index("lastMiniDraw = lastIdleDraw = performance.now();")
        self.assertLess(painted, clock)


if __name__ == "__main__":
    unittest.main()
