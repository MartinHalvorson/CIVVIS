#!/usr/bin/env python3
"""The globe's two programs are linked, and drawn with once, before its first world.

`planetGpuMapResources` asks whether the ground and ocean programs linked, and
the answer waits for their compile; the graphics driver then makes the rest of
each at the first draw that uses it. Together that was 350-550 ms of the first
world's frame on a 4 GB laptop. The page's first script does both on the
surface the globe will use (`PLANET_GPU_EARLY`, app_palette.js), while app.js
is still on its way. A page with no such surface links as its first render
draws the deck (`app_setup.js`). These run both, and the parts of `app.js` that
take the surface over, in node against a fake WebGL context that notes every
question the page would have had to wait for.
"""
from __future__ import annotations

import json
import pathlib
import re
import subprocess
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
APP = ROOT / "web" / "assets" / "app.js"
SETUP = ROOT / "web" / "assets" / "app_setup.js"
PALETTE = ROOT / "web" / "assets" / "app_palette.js"
TITLE = "// ---- The globe's programs compile while the first world's panels are drawn"


def read(path: pathlib.Path) -> str:
    return path.read_text(encoding="utf-8").replace("\r\n", "\n")


def block() -> str:
    text = read(SETUP)
    start = text.index(TITLE)
    return text[start:text.index("\n}\n", start) + 3]


def function(name: str) -> str:
    text = read(APP)
    start = text.index(f"function {name}(")
    return text[start:text.index("\n}\n", start)]


def early() -> str:
    text = read(PALETTE)
    start = text.index("// ── The globe's programs, ready before its first world")
    return text[start:text.index("\n}\n", text.index("function planetGpuEarlyCanvas(", start)) + 3]


HARNESS = r"""
const calls = [];
class WebGL2RenderingContext {}
const fake = () => Object.assign(new WebGL2RenderingContext(), {
  MAX_VERTEX_ATTRIBS: 1, MAX_TEXTURE_IMAGE_UNITS: 2,
  getParameter: () => 16,
  deleteShader: shader => calls.push(["deleteShader", shader]),
  deleteProgram: program => calls.push(["deleteProgram", program]),
});
let made = 0;
let planetGpuMapLink = (gl, vertex, fragment, attributes) => {
  calls.push(["link", vertex, attributes.join()]);
  made += 1;
  return {program: "p" + made, vertex: "v" + made, fragment: "f" + made};
};
let drawSide = (...given) => calls.push(["drawSide", given.length]);
const PLANET_GPU_MAP = true, PLANET_GPU_EARLY = null, planetGpuMapDrawOnce = () => calls.push(["drawOnce"]);
let planetGpuMapResources = () => null;
const PLANET_GPU_MAP_GROUND_VS = "ground vs", PLANET_GPU_MAP_GROUND_FS = "ground fs";
const PLANET_GPU_MAP_OCEAN_VS = "ocean vs", PLANET_GPU_MAP_OCEAN_FS = "ocean fs";
const PLANET_GPU_MAP_GROUND_ATTRIBUTES = ["aTemplate", "iCenter"];
let PLANET_GPU = null, state = null, declined = "", gl = null;
const planetCameraBase = () => ({});
const planetGpuMapDeclines = () => declined;
const createPlanetGpu = () => (PLANET_GPU = PLANET_GPU || {gl});
__BLOCK__
const step = (what) => { calls.length = 0; what(); return calls.slice(); };
const out = {};
gl = fake();
out.noWorld = step(() => drawSide(true));
state = {map: {}};
declined = "lens";
out.declined = step(() => drawSide(true));
declined = "";
out.first = step(() => drawSide(true));
out.again = step(() => drawSide());
const ground = planetGpuMapLink(gl, "ground vs", "ground fs", ["aTemplate", "iCenter"]);
const ocean = planetGpuMapLink(gl, "ocean vs", "ocean fs", ["aCorner"]);
out.held = [ground.program, ocean.program, made];
out.later = step(() => planetGpuMapLink(gl, "ground vs", "ground fs", ["aTemplate", "iCenter"]));
console.log(JSON.stringify(out));
"""

# One deck drawn for a context in the given state, then the globe's own link
# of the ground program: whether the deck linked early, and what that link did.

FRESH = r"""
const calls = [];
class WebGL2RenderingContext {}
let made = 0;
let planetGpuMapLink = (gl, vertex, fragment, attributes) => {
  calls.push(["link", vertex, attributes.join()]);
  made += 1;
  return {program: "p" + made, vertex: "v" + made, fragment: "f" + made};
};
let drawSide = () => calls.push(["drawSide"]);
const PLANET_GPU_MAP = true, PLANET_GPU_EARLY = null, planetGpuMapDrawOnce = () => {};
let planetGpuMapResources = () => null;
const PLANET_GPU_MAP_GROUND_VS = "ground vs", PLANET_GPU_MAP_GROUND_FS = "ground fs";
const PLANET_GPU_MAP_OCEAN_VS = "ocean vs", PLANET_GPU_MAP_OCEAN_FS = "ocean fs";
const PLANET_GPU_MAP_GROUND_ATTRIBUTES = ["aTemplate", "iCenter"];
const state = {map: {}};
const planetCameraBase = () => ({});
const planetGpuMapDeclines = () => "";
const given = __GIVEN__;
let PLANET_GPU = given.map === "none" ? null : {map: given.map};
const gl = Object.assign(given.webgl2 ? new WebGL2RenderingContext() : {}, {
  MAX_VERTEX_ATTRIBS: 1, MAX_TEXTURE_IMAGE_UNITS: 2,
  getParameter: name => name === 1 ? given.attributes : 16,
  deleteShader: shader => calls.push(["deleteShader", shader]),
  deleteProgram: program => calls.push(["deleteProgram", program]),
});
const createPlanetGpu = () => (PLANET_GPU = PLANET_GPU?.gl ? PLANET_GPU : {...PLANET_GPU, gl});
__BLOCK__
drawSide();
const linkedEarly = calls.filter(call => call[0] === "link").length;
calls.length = 0;
planetGpuMapLink(gl, "ground vs", "ground fs", given.groundAttributes);
console.log(JSON.stringify({linkedEarly, after: calls}));
"""


# The page as it loads: the early surface, then `app.js`'s own way to a globe.
# `page` says what kind of browser it is; the world's scripts run after it.
PAGE = r"""
const assert = require("node:assert/strict");
const page = __PAGE__, log = [], timers = [], waited = [], contexts = [], touched = [];
let now = 0, linked = false, failed = false, caught = false, serial = 0;
globalThis.setTimeout = (run, ms = 0) => { timers.push({at: now + ms, run}); return timers.length; };
const pass = ms => { for (const end = now + ms;;) { timers.sort((a, b) => a.at - b.at); if (!timers.length || timers[0].at > end) { now = end; return; } const next = timers.shift(); now = next.at; next.run(); } };
class Surface {}
function context(options) {
  const gl = new Surface(), name = contexts.push(gl), held = {}, constants = new Map();
  Object.assign(gl, {name, options, lost: false, COMPLETION: 777});
  const state = gl.state = {program: null, array: null, buffer: null, unit: 0, bound: {}, enabled: new Set(["DITHER"]), size: null};
  const answers = {
    isContextLost: () => gl.lost,
    getExtension: what => what === "KHR_parallel_shader_compile" ? (page.parallel === false ? null : {COMPLETION_STATUS_KHR: 777})
      : what === "WEBGL_lose_context" ? {loseContext() { gl.lost = true; }} : null,
    getParameter: what => what === "MAX_VIEWPORT_DIMS" ? [16384, 16384] : /RENDERER/.test(what) ? "Adreno" : 16384,
    createProgram: () => ({program: ++serial, on: name}), createShader: () => ({shader: ++serial}), createBuffer: () => ({buffer: ++serial}), createTexture: () => ({texture: ++serial}),
    createVertexArray: () => ({array: ++serial, layout: {}}),
    getProgramParameter(program, what) {
      assert.equal(program.on, name, "a program of another context");
      if (what === 777) return gl.lost || linked;
      if (!linked) waited.push(what);
      return !failed;
    },
    getUniformLocation: (program, uniform) => ({program, uniform}),
    useProgram(program) { state.program = program; }, bindVertexArray(array) { state.array = array; },
    bindBuffer(target, buffer) { state.buffer = buffer; }, bufferData(target, data) { state.buffer.size = data.byteLength ?? data; },
    enableVertexAttribArray(at) { state.array.layout[at] = [null, 0]; },
    vertexAttribPointer(at, n, type, norm, stride, offset) { state.array.layout[at][0] = [n, stride, offset]; (state.array.reads ??= []).push([state.buffer, stride, offset, n, at]); },
    vertexAttribDivisor(at, every) { state.array.layout[at][1] = every; },
    enable(what) { state.enabled.add(what); }, disable(what) { state.enabled.delete(what); }, depthFunc(how) { state.depth = how; }, depthMask(on) { state.writes = on; },
    viewport(...size) { state.size = size; }, activeTexture(unit) { state.unit = +String(unit).replace("TEXTURE", "") || unit; }, bindTexture(target, texture) { state.bound[state.unit + target] = texture; },
    uniform1i(at, unit) { assert.equal(at.program, state.program); (state.units ??= {})[at.uniform] = unit; },
    drawArrays(mode, first, count) { drew(mode, first, count, 1); }, drawArraysInstanced(mode, first, count, many) { drew(mode, first, count, many); },
    flush() { log.push({flush: name}); },
    uniform2f(at, x, y) { assert.equal(at.program, state.program); if (at.uniform === "uViewport") at.program.over = [x, y]; },
    fenceSync: () => ({fence: ++serial, after: draws().length}), deleteSync() {},
    getSyncParameter(fence, what) { assert.equal(what, "SYNC_STATUS"); return caught ? "SIGNALED" : "UNSIGNALED"; },
  };
  const drew = (mode, first, count, many) => {
    // Every corner drawn is inside its buffer: outside it a browser draws nothing, and nothing is made ready.
    for (const [buffer, stride, offset, n, at] of state.array.reads) { const last = state.array.layout[at][1] ? many - 1 : first + count - 1; assert.ok(last * stride + offset + 4 * n <= buffer.size, `attribute ${at} past its buffer`); }
    log.push({drew: [mode, first, count, many], program: state.program.program, layout: JSON.stringify(state.array.layout), depth: state.depth, writes: state.writes,
              tested: state.enabled.has("DEPTH_TEST"), blended: state.enabled.has("BLEND"), over: state.program.over, size: state.size, on: name, units: {...state.units}});
  };
  return new Proxy(gl, {get: (target, key) => key in target ? target[key] : key in answers ? answers[key] : /^[A-Z][A-Z0-9_]*$/.test(key) ? (key === "TEXTURE0" ? 0 : key) : typeof key === "string" ? (...given) => { if (/^link/.test(key)) log.push({linked: given[0].program, on: name}); } : undefined});
}
const element = () => {
  const made = {style: {}, width: 300, height: 150, listeners: {}, setAttribute() {}, remove() { made.gone = true; }, addEventListener(what, run) { made.listeners[what] = run; },
    getContext(kind, options) { if (kind === "2d") return page.plain === false ? null : {setTransform() { touched.push([made.width, made.height, contexts.length]); }}; if (page.throws) throw new Error("no"); if (page.refused || kind !== "webgl2") return null; return made.context ??= context(options); }};
  return made;
};
if (page.document !== false) globalThis.document = {hidden: !!page.hidden, createElement: element};
globalThis.window = {CIVVIS_LEAN_FX: page.lean ?? ""};
globalThis.location = {search: page.search ?? ""};
if (page.webgl2 !== false) globalThis.WebGL2RenderingContext = Surface;
__EARLY__
const placed = [], area = {insertBefore: made => placed.push(made)}, cv = {width: 1511, height: 772}, PLANET_GPU_MAX_PIXELS = 16777216, PLANET_GPU_MAP_ATLAS_MAX = 4096, PLANET_GPU_MAP_FACE_MAX = 2048;
const PLANET_GPU_MAP_STATS = {declined: ""}, planetGpuHide = () => {}, planetCameraBase = () => ({}), planetGpuMapDeclines = () => "";
let PLANET_GPU = null, state = null, drawSide = () => log.push({deck: true});
const leanEffects = () => { const why = window.CIVVIS_LEAN_FX; return !!why && why !== "full"; };
__APP__
__SETUP__
// A first world: the deck, then the globe's own way to its programs.
const world = () => { state = {map: {}}; drawSide(true); const gpu = createPlanetGpu(); return gpu && [gpu, planetGpuMapResources(gpu)]; };
const draws = () => log.filter(entry => entry.drew), links = () => log.filter(entry => entry.linked);
__RUN__
"""


def page(run: str, **kind) -> None:
    app = "".join(function(name) + "\n}\n" for name in (
        "planetGpuShader", "planetGpuProgram", "planetGpuSoftwareRenderer", "createPlanetGpu", "planetGpuMapProgram",
        "planetGpuMapTexture", "planetGpuMapHolds", "planetGpuMapResources"))
    node(PAGE.replace("__PAGE__", json.dumps(kind)).replace("__EARLY__", early()).replace("__APP__", app)
         .replace("__SETUP__", block()).replace("__RUN__", run) + '\nconsole.log("1");')


def node(script: str):
    # Piped in: with the shaders it is longer than a Windows command line may be.
    run = subprocess.run(["node", "-"], input=script, capture_output=True, text=True, encoding="utf-8", timeout=60)
    if run.returncode:
        raise AssertionError(run.stderr)
    return json.loads(run.stdout.strip().splitlines()[-1])


class TheFirstWorldsPanelsCoverTheCompile(unittest.TestCase):
    def test_the_deck_links_both_programs_once_and_the_globe_takes_them(self):
        out = node(HARNESS.replace("__BLOCK__", block()))
        # No world yet, or a world the GPU path declines: the deck only.
        self.assertEqual(out["noWorld"], [["drawSide", 1]])
        self.assertEqual(out["declined"], [["drawSide", 1]])
        # The first deck of a world the path would draw links both, then draws.
        self.assertEqual(out["first"], [["link", "ground vs", "aTemplate,iCenter"],
                                         ["link", "ocean vs", "aCorner"], ["drawSide", 1]])
        self.assertEqual(out["again"], [["drawSide", 0]])
        # The globe's own links get those programs, and nothing is linked twice.
        self.assertEqual(out["held"], ["p1", "p2", 2])
        self.assertEqual(out["later"], [["link", "ground vs", "aTemplate,iCenter"]])

    def fresh(self, **given):
        wanted = {"map": "none", "webgl2": True, "attributes": 16,
                  "groundAttributes": ["aTemplate", "iCenter"]}
        wanted.update(given)
        script = FRESH.replace("__BLOCK__", block()).replace("__GIVEN__", json.dumps(wanted))
        return node(script)

    def test_only_a_context_that_has_not_made_the_programs_links_early(self):
        self.assertEqual(self.fresh()["linkedEarly"], 2)
        self.assertEqual(self.fresh(map=None)["linkedEarly"], 0)
        self.assertEqual(self.fresh(map={"made": True})["linkedEarly"], 0)
        self.assertEqual(self.fresh(webgl2=False)["linkedEarly"], 0)
        self.assertEqual(self.fresh(attributes=9)["linkedEarly"], 0)

    def test_a_program_linked_for_other_attribute_names_is_not_used(self):
        after = self.fresh(groundAttributes=["aTemplate"])["after"]
        self.assertEqual(after, [["deleteShader", "v1"], ["deleteShader", "f1"],
                                 ["deleteProgram", "p1"], ["link", "ground vs", "aTemplate"]])


class TheEarlyLinkIsTheGlobesOwn(unittest.TestCase):
    def test_it_links_the_programs_planet_gpu_map_resources_links(self):
        resources = function("planetGpuMapResources")
        linked = re.findall(r"planetGpuMapLink\(gl, (\w+), (\w+),\s*(\w+|\[[^\]]*\])\)", resources)
        self.assertEqual(linked, [
            ("PLANET_GPU_MAP_GROUND_VS", "PLANET_GPU_MAP_GROUND_FS", "PLANET_GPU_MAP_GROUND_ATTRIBUTES"),
            ("PLANET_GPU_MAP_OCEAN_VS", "PLANET_GPU_MAP_OCEAN_FS", '["aCorner"]'),
        ])
        early = block()
        for vertex, fragment, attributes in linked:
            self.assertIn(f"[{vertex}, {fragment}, {attributes}]", early)

    def test_the_render_draws_the_deck_before_the_globe(self):
        render = function("render")
        self.assertLess(render.index("drawSide(newWorld);"), render.index("\n  draw();"))

    def test_the_globe_still_asks_about_its_programs_where_it_did(self):
        resources = function("planetGpuMapResources")
        self.assertIn("const ground = planetGpuMapProgram(gl, groundLinked,", resources)
        self.assertNotIn("getProgramParameter", block())


class TheFirstScriptMakesThemReady(unittest.TestCase):
    def test_it_is_the_first_script_and_what_it_holds_is_nowhere_else(self):
        index = read(ROOT / "web" / "index.html")
        scripts = re.findall(r'<script src="/assets/(\w+\.js)"></script>', index)
        self.assertEqual(scripts[0], "app_palette.js")
        self.assertLess(scripts.index("app_palette.js"), scripts.index("app.js"))
        for name in ("PLANET_GPU_MAP_GROUND_VS =", "PLANET_GPU_MAP_OCEAN_FS =", "function planetGpuMapLink(",
                     "const PLANET_GPU_OVERLAY_QUAD_VS =", "function planetGpuOverlayResources("):
            self.assertIn(name, early())
            self.assertNotIn(name, read(APP) + read(SETUP))

    def test_the_globe_lays_its_buffers_out_as_the_early_draw_did(self):
        # A driver may make a program again for another layout.
        resources = function("planetGpuMapResources")
        self.assertIn("planetGpuMapGroundArray(gl, templateBuffer, staticBuffer, dynamicBuffer)", resources)
        self.assertIn("planetGpuMapOceanArray(gl, quadBuffer)", resources)
        self.assertNotIn("vertexAttribPointer", resources)
        self.assertIn('canvas.getContext("webgl2", planetGpuContextOptions(antialias))', function("createPlanetGpu"))

    def test_linked_and_drawn_with_once_without_waiting_and_the_globe_takes_the_surface(self):
        # Asked to paint, it has these two alone; every other page goes on to the overlay's (below).
        for lean in ("full",):
            page("""
assert.equal(contexts.length, 1); assert.equal(links().length, 2); assert.equal(contexts[0].options.antialias, !leanEffects());
pass(400); assert.equal(draws().length, 0); assert.deepEqual(waited, []);
linked = true; pass(100);
// Each program once, with the test, the layout and the call the globe draws it with, into one pixel; and sent off at once.
const [ocean, ground] = draws(); assert.equal(draws().length, 2); assert.deepEqual(log.at(-1), {flush: 1});
assert.deepEqual([ocean.drew, ocean.depth, ground.drew, ground.depth], [["TRIANGLE_STRIP", 0, 4, 1], "ALWAYS", ["TRIANGLES", 0, 18, 1], "LEQUAL"]);
for (const {tested, writes, blended, size} of draws()) assert.deepEqual([tested, writes, blended, size], [true, true, false, [0, 0, 1, 1]]);
assert.deepEqual(ground.units, {uLines: 0, uMarks: 1, uClosePlaces: 2, uCloseInk: 3});
assert.deepEqual([ground.program, ocean.program], links().map(entry => entry.linked));
assert.deepEqual(timers.map(timer => timer.at), [120000], "still asking");
const surface = PLANET_GPU_EARLY.canvas, [gpu, map] = world();
assert.equal(gpu.canvas, surface); assert.deepEqual(placed, [surface]); assert.deepEqual([surface.width, surface.height], [1511, 772]);
assert.equal(contexts.length, 1); assert.equal(gpu.gl, PLANET_GPU_EARLY.gl);
assert.deepEqual([map.ground.program.program, map.ocean.program.program], [ground.program, ocean.program]);
// Nothing is linked again but the narrow surface's own program, nothing drawn again, nothing waited for.
assert.equal(links().length, 3); assert.equal(draws().length, 2); assert.deepEqual(waited, []);
assert.equal(ground.layout, JSON.stringify(map.groundVao.layout)); assert.equal(ocean.layout, JSON.stringify(map.oceanVao.layout));
// Another world, and a minute: the surface stays.
world(); pass(200000); assert.equal(contexts[0].lost, false); assert.equal(links().length, 3); assert.equal(draws().length, 2);
""", lean=lean)

    def test_a_page_then_makes_the_overlays_three_one_at_a_time(self):
        for lean in ("memory", ""):
            page("""
linked = true; pass(1000);
// The globe's two, then flags and badges alone until the graphics process is done with them.
assert.equal(contexts[0].options.antialias, !leanEffects()); assert.equal(links().length, 5); assert.equal(draws().length, 3); assert.deepEqual(waited, []);
caught = true; pass(1000); assert.equal(draws().length, 5); assert.deepEqual(timers.map(timer => timer.at), [120000], "still asking");
const [quad, tail, rim] = draws().slice(2), overlay = PLANET_GPU_EARLY.overlay;
assert.deepEqual([quad, tail, rim].map(entry => entry.program), ["quad", "tail", "rim"].map(name => overlay[name].program.program));
assert.deepEqual([quad.drew, tail.drew, rim.drew], [["TRIANGLE_STRIP", 0, 4, 1], ["TRIANGLE_STRIP", 0, 4, 1], ["TRIANGLE_STRIP", 0, 4, 1]]);
// Laid over what is there, as a frame draws them, and each sent off at once.
for (const {tested, blended, over} of [quad, tail, rim]) assert.deepEqual([tested, blended, over], [false, true, [1, 1]]);
for (const entry of [quad, tail, rim]) assert.deepEqual(log[log.indexOf(entry) + 1], {flush: 1});
assert.deepEqual([quad, tail, rim].map(entry => entry.layout), [overlay.quadVao, overlay.tailVao, overlay.rimVao].map(array => JSON.stringify(array.layout)));
// The globe has them from its first frame, and nothing is made twice.
const [gpu, map] = world(); assert.ok(map); assert.equal(gpu.overlay, overlay); assert.equal(planetGpuOverlayResources(gpu), overlay);
assert.equal(links().length, 6); assert.equal(draws().length, 5); assert.deepEqual(waited, []);
""", lean=lean)

    def test_a_page_asked_to_paint_never_makes_them(self):
        page("""caught = linked = true; pass(100000); assert.equal(links().length, 2); assert.equal(PLANET_GPU_EARLY.overlay, null); assert.equal(world()[0].overlay, null);""", lean="full")

    def test_a_globe_that_comes_meanwhile_sees_to_the_rest(self):
        page("""
linked = true; pass(1000); assert.equal(draws().length, 3);
const [gpu] = world(); caught = true; pass(5000);
assert.equal(draws().length, 3, "the script went on with a surface it had given away");
assert.equal(planetGpuOverlayResources(gpu), null); assert.equal(planetGpuOverlayResources(gpu), null); assert.ok(planetGpuOverlayResources(gpu));
assert.equal(draws().length, 5); assert.equal(links().length, 6);
""", lean="memory")
        # Not begun: the globe's frames link them, as they always did.
        page("""pass(100); const [gpu] = world(); assert.equal(gpu.overlay, null); assert.equal(planetGpuOverlayResources(gpu), null); assert.equal(gpu.overlay.state, "linking");""", lean="memory")

        # Taken, its programs not yet: the script's timer has nothing more to do with it either.
        page("""linked = true; pass(1000); state = {map: {}}; createPlanetGpu(); caught = true; pass(5000); assert.equal(draws().length, 3);""", lean="memory")

    def test_a_globe_on_another_surface_makes_its_own(self):
        for otherwise in ('window.CIVVIS_LEAN_FX = "full";', "contexts[0].lost = true;"):
            page("caught = linked = true; pass(1000); assert.ok(PLANET_GPU_EARLY.overlay);" + otherwise +
                 "const [gpu] = world(); assert.equal(gpu.gl.name, 2); assert.equal(gpu.overlay, null);", lean="memory")

    def test_the_deck_asks_for_nothing_right_before_a_frame_but_the_globes_own(self):
        page("""caught = linked = true; pass(25); assert.equal(draws().length, 2); drawSide(true); drawSide(true); assert.equal(links().length, 2); assert.equal(draws().length, 2);""", lean="memory")

    def test_overlay_programs_that_do_not_link_are_given_up(self):
        page("""failed = linked = true; pass(1000); assert.equal(draws().length, 0); assert.equal(PLANET_GPU_EARLY.overlay.state, "failed"); assert.deepEqual(timers.map(timer => timer.at), [120000]);""", lean="memory")

    def test_a_world_that_comes_first_draws_once_as_the_globe_is_made(self):
        page("""
pass(50); const [gpu, map] = world();
assert.equal(contexts.length, 1); assert.equal(links().length, 3); assert.equal(draws().length, 2);
assert.deepEqual(draws().map(entry => entry.program), [map.ocean.program.program, map.ground.program.program]);
linked = true; pass(5000); world(); assert.equal(draws().length, 2);
""")
        # Linked while the page's thread was too busy for a timer: the deck asks.
        page("""linked = true; world(); assert.equal(draws().length, 2); assert.ok(log.findIndex(entry => entry.drew) < log.findIndex(entry => entry.deck)); assert.deepEqual(waited, []);""")

    def test_a_browser_that_cannot_say_whether_it_has_linked_is_not_asked(self):
        page("""
pass(1000); assert.equal(links().length, 2); assert.equal(draws().length, 0); assert.deepEqual(waited, []); assert.equal(timers.length, 1);
const [gpu] = world(); assert.equal(gpu.gl, PLANET_GPU_EARLY.gl); assert.equal(draws().length, 2);
""", parallel=False)

    def test_a_page_that_turned_lean_meanwhile_gets_a_surface_of_its_new_kind(self):
        page("""
linked = true; pass(100); window.CIVVIS_LEAN_FX = "measured"; const [gpu, map] = world();
assert.equal(contexts.length, 2); assert.equal(contexts[0].lost, true); assert.equal(contexts[1].options.antialias, false); assert.equal(gpu.gl.name, 2);
assert.equal(map.ground.program.on, 2); assert.deepEqual(draws().map(entry => entry.on), [1, 1, 1, 2, 2]);
""")

    def test_a_surface_the_browser_took_back_is_not_used(self):
        page("""
contexts[0].lost = true; linked = true; pass(500); assert.equal(draws().length, 0);
const [gpu] = world(); assert.equal(gpu.gl.name, 2); assert.equal(draws().length, 2);
""")

    def test_programs_that_do_not_link_are_not_drawn_with(self):
        page("""failed = linked = true; pass(500); assert.equal(draws().length, 0); const [, map] = world(); assert.equal(map, null); assert.equal(draws().length, 0); assert.match(PLANET_GPU_MAP_STATS.declined, /link|shader/);""")

    def test_a_plain_canvas_is_used_before_the_graphics_process_has_work(self):
        # The browser waits for that process at the page's first plain canvas:
        # one pixel of it, once, before the surface is asked for.
        page("""assert.deepEqual(touched, [[1, 1, 0]]); assert.equal(contexts.length, 1); assert.ok(PLANET_GPU_EARLY);""")
        # Where a plain canvas has no context the surface is made all the same.
        page("""assert.deepEqual(touched, []); assert.equal(contexts.length, 1); assert.ok(PLANET_GPU_EARLY);""", plain=False)
        # A page that will not have the surface now does not open the channel for it.
        page("""assert.deepEqual(touched, []);""", hidden=True)

    def test_a_page_that_shows_no_globe_gives_the_surface_back(self):
        page("""
linked = true; pass(119000); assert.equal(contexts[0].lost, false); pass(2000); assert.equal(contexts[0].lost, true); assert.equal(timers.length, 0);
// The first globe after that has its programs linked by the deck, as before.
state = {map: {}}; drawSide(true); assert.equal(contexts.length, 2); assert.equal(links().length, 5); assert.equal(log.at(-1).deck, true);
const [gpu, map] = world(); assert.equal(links().length, 5); assert.equal(gpu.gl.name, 2); assert.equal(draws().length, 4);
""", lean="full")

    def test_where_there_is_to_be_no_surface_the_script_runs_on(self):
        for kind in ({"hidden": True}, {"webgl2": False}, {"search": "?map=canvas"}, {"refused": True}, {"throws": True}, {"document": False}):
            page("""assert.equal(PLANET_GPU_EARLY, null); assert.equal(contexts.length, 0); assert.equal(timers.length, 0); assert.equal(planetGpuEarlyCanvas(true), null);""", **kind)
        # Opened in the background: the deck links and the globe draws once, both when a world is drawn.
        page("""linked = true; const [gpu, map] = world(); assert.equal(contexts.length, 1); assert.equal(links().length, 3); assert.equal(draws().length, 2);""", hidden=True)


if __name__ == "__main__":
    unittest.main()
