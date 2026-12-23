#!/usr/bin/env python3
"""The globe's ground is tested against depth its own frame wrote, not against the clear alone.

Operator, 2026-12-06, on a 4 GB Snapdragon laptop (Adreno graphics, Edge):
"investigate and fix the flashing issue on civvis.ai on this machine. right
half the planet flashes."

The whole-globe WebGL painter (`drawPlanetGpuMap`, `web/assets/app.js`) clears
the canvas, draws the ocean's disc, then draws every cell of the ground with
one depth for the whole cell: how far the cell faces the viewer. The depth
test settles the pixel or so by which neighbouring cells overlap. The ocean
was drawn with the test off, so the ground was tested against the cleared
depth buffer and nothing else.

That graphics processor keeps a coarse copy of the depth buffer and rejects
whole blocks of pixels against it before shading them, and the clear did not
always reach the copy. A frame was then tested, eight pixels square at a
time, against the frame before it. On a globe turning west to east every cell
of the right half faces the viewer less than it did a frame ago, so its depth
is the greater one and it lost: the right half showed the ocean through the
ground in blocks, for a frame, several times a minute.

Measured there in play, with the ink canvas out of sight and each captured
frame compared with a frame drawn without the ground: 24 of 140 frames torn
on the build of that day, on the right half only, and none of 140 with the
ocean's pass writing its depth (`docs/VIEWER_SMOOTHNESS.md`, "The right half
of the planet flashed").

No runner has that graphics processor, so what is held here is the order the
painter gives its commands in and the depths its shaders write, read from the
script as it ships.
"""

from __future__ import annotations

import pathlib
import re
import unittest

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "web" / "assets"


def source(name: str = "app.js") -> str:
    return (ASSETS / name).read_text(encoding="utf-8").replace("\r\n", "\n")


def painter() -> str:
    text = source()
    start = text.index("function drawPlanetGpuMap(")
    return text[start:text.index("\n}\n", start)]


def shader(name: str) -> str:
    text = source("app_palette.js")
    start = text.index(f"const {name} = `")
    return text[start:text.index("`;", start)]


class TheOceanIsTheFloorOfTheGroundsDepth(unittest.TestCase):
    def passes(self):
        body = painter()
        clear = body.index("gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);")
        ocean = body.index("gl.useProgram(ocean.program);")
        ocean_drawn = body.index("gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);")
        ground = body.index("gl.useProgram(ground.program);")
        ground_drawn = body.index("gl.drawArraysInstanced(gl.TRIANGLES, 0, 18, map.cells.length);")
        self.assertLess(clear, ocean)
        self.assertLess(ocean, ocean_drawn)
        self.assertLess(ocean_drawn, ground)
        self.assertLess(ground, ground_drawn)
        return body, clear, body[ocean:ocean_drawn], body[ground:ground_drawn]

    def test_the_ocean_is_drawn_with_the_test_on_and_always_passing_so_it_writes_its_depth(self):
        body, clear, ocean_pass, _ = self.passes()
        self.assertIn("gl.enable(gl.DEPTH_TEST);", ocean_pass)
        self.assertIn("gl.depthFunc(gl.ALWAYS);", ocean_pass)
        # With the test off nothing is written, which is how the ground came to be tested against the clear alone.
        self.assertNotIn("gl.disable(gl.DEPTH_TEST)", ocean_pass)
        # And writing is on from before the clear, with nothing in the painter turning it off.
        self.assertLess(body.index("gl.depthMask(true);"), clear)
        self.assertNotIn("gl.depthMask(false)", body)

    def test_the_ground_is_then_tested_against_it(self):
        _, _, _, ground_pass = self.passes()
        self.assertIn("gl.enable(gl.DEPTH_TEST);", ground_pass)
        self.assertIn("gl.depthFunc(gl.LEQUAL);", ground_pass)

    def test_the_ocean_is_behind_every_cell_of_the_ground(self):
        # The ocean's corners are at .999; a cell is at minus how far it faces the viewer, times .999, and a cell
        # facing away by more than .03 is not drawn: so no cell is deeper than .03, and all of them pass. A chart is
        # laid out past that, but short of the point opposite its middle: under .999 as well.
        self.assertIn("gl_Position = vec4(pixel / uViewport * 2. - 1., .999, 1.);", shader("PLANET_GPU_MAP_OCEAN_VS"))
        ground = shader("PLANET_GPU_MAP_GROUND_VS")
        self.assertIn("gl_Position = vec4(pixel / uViewport * 2. - 1., -facing * .999, 1.);", ground)
        self.assertIn("if (iGround.a < -.5 || facing <= uBehind) {", ground)

    def test_the_ocean_writes_over_its_whole_square_not_its_disc_alone(self):
        # The ground's edge is bled a pixel past the limb; a fragment discarded outside the disc would leave that
        # pixel tested against the clear again. Outside the disc the ocean is the black the canvas was cleared to.
        ocean = shader("PLANET_GPU_MAP_OCEAN_FS")
        code = "\n".join(line for line in ocean.split("\n") if not line.strip().startswith("//"))
        self.assertIsNone(re.search(r"\bdiscard\b", code))
        self.assertIn("fragColor = vec4(colour * coverage, 1.);", ocean)
        self.assertIn("float coverage = clamp(r - length(v) + .5, 0., 1.);", ocean)
        self.assertIn("vec2 pixel = uCenter + aCorner * (uRadius + 2.);", shader("PLANET_GPU_MAP_OCEAN_VS"))
        self.assertIn("gl.clearColor(0, 0, 0, 1);", painter())
        self.assertIn("gl.uniform1f(ground.at.uBleed, .8 * DPR);", painter())


if __name__ == "__main__":
    unittest.main()
