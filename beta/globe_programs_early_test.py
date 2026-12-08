#!/usr/bin/env python3
"""The globe's two programs are linked while the first world's panels are drawn.

`planetGpuMapResources` asks whether the ground and ocean programs linked, and
the answer waits for their compile: 226-287 ms of the first world's render on
a 4 GB laptop. `app_setup.js` links them as that render draws the deck, before
the globe, so they compile meanwhile ("The globe's programs compile while the
first world's panels are drawn"). These run that block in node against a fake
WebGL context, and check it links the programs `app.js` would.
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
const PLANET_GPU_MAP = true;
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
const PLANET_GPU_MAP = true;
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


def node(script: str):
    run = subprocess.run(["node", "-e", script], capture_output=True, text=True, timeout=60)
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


if __name__ == "__main__":
    unittest.main()
