#!/usr/bin/env python3
"""A path that is only filled is not closed shape by shape.

Chrome takes longer over each `closePath` the more shapes the path has: a thousand closed
hexes in one path took 2.5 ms to say, and a fill closes its shapes by itself. The painters
of many shapes leave them open where nothing strokes them, on the page and in the worker
that paints the ground, and close them where an outline is drawn.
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


def function(script: str, name: str, indent: str = "") -> str:
    source = text(script)
    start = source.index(f"{indent}function {name}(")
    return source[start:source.index(f"\n{indent}}}\n", start) + len(indent) + 3]


# A canvas that writes down, for each path that is inked, how, and how many of its shapes were closed.
RECORDER = """
const inked = [];
function recorder() {
  let shapes = [];
  return {
    save() {}, restore() {}, clip() {}, createLinearGradient: () => ({addColorStop() {}}), rect() {},
    beginPath() { shapes = []; },
    moveTo(x, y) { shapes.push({closed: false, points: [[x, y]]}); },
    lineTo(x, y) { shapes.at(-1).points.push([x, y]); },
    closePath() { shapes.at(-1).closed = true; },
    fill() { inked.push(["fill", shapes.length, shapes.filter(shape => shape.closed).length]); },
    stroke() { inked.push(["stroke", shapes.length, shapes.filter(shape => shape.closed).length, shapes]); },
  };
}
const S = 36, YS = 1, HEX_UNIT_X = [0, 1, 1, 0, -1, -1], HEX_UNIT_Y = [-1, -.5, .5, 1, .5, -.5];
const cam = {rot: 0}; let hexUnitRot = 0, hexUnitYS = 1; function syncHexUnit() {}
"""


@unittest.skipUnless(NODE, "needs node to run the page's code")
class AFillClosesItsOwnShapes(unittest.TestCase):
    def node(self, script: str):
        done = subprocess.run([NODE, "-e", RECORDER + script], check=True, capture_output=True, text=True, encoding="utf-8")
        return json.loads(done.stdout)

    def test_a_flat_map_s_batches_are_filled_open_and_its_outlines_closed(self):
        said = self.node(
            "const cx = recorder(), mx2 = cx, elev = () => 0, key = String, TMAP = new Map(), DIRS = [], nbrTile = () => null;\n"
            "const FLAT_HEX_BATCH_CHUNK = 48, TERRITORY_TINT_SCALE = 1, pcol = String, cityBannerColor = String;\n"
            "const MAP_CIV_HIERARCHY = {}, ownerIsCityState = () => false, tileGroundColor = () => 'green', shade = String;\n"
            "const MINI_HEX_COS = HEX_UNIT_X, MINI_HEX_SIN = HEX_UNIT_Y, miniHexCenter = pos => pos;\n"
            + function("app.js", "appendHexPath") + function("app.js", "appendMiniHexPath")
            + "".join(function("app_setup.js", name) for name in (
                "drawFlatTerrainBatch", "drawFlatFogBatch", "drawFlatTerritoryWashes", "strokeFlatHexBatch", "drawFlatMiniTiles"))
            + "const tiles = Array.from({length: 60}, (_, i) => ({pos: [i, 0], owner: 1})), onscreen = tiles.map(t => [0, t.pos[0], t]);\n"
            "const said = {}, run = (name, paint) => { inked.length = 0; paint(); said[name] = inked.map(ink => ink.slice(0, 3)); };\n"
            "run('terrain', () => drawFlatTerrainBatch(onscreen)); run('fog', () => drawFlatFogBatch(onscreen, new Set()));\n"
            "run('territory', () => drawFlatTerritoryWashes(onscreen)); run('grid', () => strokeFlatHexBatch(onscreen, 'black'));\n"
            "run('chart', () => drawFlatMiniTiles(tiles, {size: 2}, new Set()));\n"
            "console.log(JSON.stringify(said));")
        self.assertEqual(said["terrain"], [["fill", 48, 0], ["fill", 12, 0]])
        self.assertEqual(said["fog"], [["fill", 48, 0], ["fill", 12, 0]])
        self.assertEqual(said["territory"], [["fill", 48, 0], ["fill", 12, 0]] * 2)
        self.assertEqual(said["chart"], [["fill", 48, 0], ["fill", 12, 0]] * 2)
        self.assertEqual(said["grid"], [["stroke", 48, 48], ["stroke", 12, 12]])

    def test_the_parchment_is_one_open_path(self):
        parchment = function("app.js", "drawHiddenMapParchment")
        self.assertIn("for (const cell of layer.cells) appendHexPath(cell.x, cell.y, S + 1.15, true);", parchment)
        # It is filled and clipped to, and no line is drawn round it: the one stroke is the fibres', a path of its own.
        self.assertEqual(re.findall(r"cx\.(beginPath|fill|clip|stroke)\(", parchment), ["beginPath", "fill", "fill", "clip", "beginPath", "stroke"])

    def test_the_globe_s_washes_and_the_cliffs_are_filled_open_on_the_page_and_in_the_worker(self):
        for script, indent, context in (("app.js", "", "cx"), ("ground_bake_shared.js", "  ", "ctx")):
            with self.subTest(script=script):
                self.assertRegex(function(script, "drawPlanetGroundWash", indent), rf"appendPlanetPaintPath\({context}, cell, 0?\.22, true\);")
                self.assertIn(f"if (!open) {'context' if context == 'cx' else 'ctx'}.closePath();", function(script, "appendPlanetPaintPath", indent))
                cliffs = function(script, "drawCliffEscarpments", indent)
                self.assertNotIn("closePath", cliffs)
                self.assertEqual(cliffs.count(f"{context}.fill();"), 4)

    def test_a_sheet_of_ice_is_closed_by_a_line_back_to_its_start(self):
        shape = ("{sheet: [[0, 0], [9, 0], [9, 9]], fronts: [[[0, 0], [9, 0]]], cracks: [[[1, 1], [2, 2]]], floes: [[[3, 3], [4, 3], [4, 4]]]}")
        for script, indent, call in (("app_palette.js", "", "paintIceSheets(sheets)"), ("ground_bake_shared.js", "  ", "paintIceSheets(cx, sheets)")):
            with self.subTest(script=script):
                said = self.node("const cx = recorder(); cx.globalAlpha = 1;\n" + function(script, "paintIceSheets", indent)
                                 + f"const sheets = [{{unit: 30, alpha: 1, shape: {shape}}}]; {call};\n"
                                 "console.log(JSON.stringify({cap: cx.lineCap, join: cx.lineJoin, inked: inked.map(ink => ink.slice(0, 3)),"
                                 " strokes: inked.filter(ink => ink[0] === 'stroke').map(ink => ink[3].map(shape => shape.points))}));")
                # Round ends and round joins ink the same corner, so the line back does what closing did.
                self.assertEqual([said["cap"], said["join"]], ["round", "round"])
                self.assertEqual({closed for _, _, closed in said["inked"]}, {0})
                sheet = said["strokes"][1][0]
                self.assertEqual(sheet, [[0, 0], [9, 0], [9, 9], [0, 0]])
                self.assertEqual(said["strokes"][4][0], [[3, 3], [4, 3], [4, 4], [3, 3]])
                # A front is a line, and stays one.
                self.assertEqual(said["strokes"][3][0], [[0, 0], [9, 0]])


if __name__ == "__main__":
    unittest.main()
