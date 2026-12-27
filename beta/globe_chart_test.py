#!/usr/bin/env python3
"""The chart that "Swap maps" lays out, drawn by the graphics processor.

The canvas projects a chart a corner at a time (`planetProject`). The graphics
processor's ground asks four other questions of it: where a direction falls,
which squares of ground and which marks are on the stage, and which tile is
under the pointer. Each is held here to the canvas's own projection, on a small
world of 864 four-sided tiles.
"""
from pathlib import Path
import re
import shutil
import subprocess
import unittest

ASSETS = Path(__file__).resolve().parents[1] / "web" / "assets"
FILES = {name: (ASSETS / name).read_text(encoding="utf-8")
         for name in ("app.js", "app_camera.js", "app_palette.js", "app_setup.js")}


def function(file, name):
    """One of the page's functions, whole."""
    source = FILES[file]
    begin = re.search(rf"^function {name}\(", source, re.M).start()
    line_end = source.index("\n", begin)
    if source[begin:line_end].rstrip().endswith("}"):
        return source[begin:line_end + 1]
    return source[begin:source.index("\n}\n", begin) + 3]


def between(file, start, end):
    source = FILES[file]
    begin = source.index(start)
    return source[begin:source.index(end, begin)]


SOURCE = "\n".join([
    "const assert = require('node:assert/strict'); const key = pos => pos.join(',');",
    "const MAPW = 900, MAPH = 560, DPR = 1; let camera, state = {map:{tiles:[]}}, swapped = true;",
    "const cam = {scale:1}, TMAP = new Map(); let PLANET;",
    "const planetCamera = () => camera, planetEarthCenter = () => [MAPW / 2, MAPH / 2];",
    "const planetStageCenter = () => [MAPW / 2, MAPH / 2], mapProjectionsSwapped = () => swapped;",
    "const planetGroundPoint = p => p, planetGroundInputY = y => y, planetGroundScreenY = y => y;",
    between("app.js", "const PLANET_PROJECT_TRIG =", "// ------------------------------------------------------- turning"),
    between("app.js", "const dot3 =", "const cross3 ="),
    between("app.js", "const PLANET_CHART_ANTIPODE_CELLS =", "function planetPath("),
    between("app_palette.js", "const PLANET_CORNER_CACHE =", "function planetCellInradiusFromCache("),
    *(function("app.js", name) for name in (
        "planetViewBasis", "pointInsidePlanetCell", "planetCells", "planetCellEntry",
        "planetGpuMapFaceCoords", "planetGpuMapStage", "planetGpuMapOnStage", "planetGpuMapStageHolds",
        "planetHitCellAt")),
    function("app_camera.js", "planetStageReach"),
    between("app_setup.js", "const PLANET_GPU_MAP_SQUARE =", "function planetGpuMapPaintSquare("),
    between("app_setup.js", "const PLANET_GPU_MAP_NEARLY_DUE =", "function planetGpuMapIsCurrent("),
    between("app_setup.js", "// Nine points of a square", "function planetGpuCloseMake("),
    r"""
// A cube blown up into a ball: 12 tiles by 12 on each face.
{
  const N = 12, cells = new Map(), corners = [], ids = new Map(), around = new Map();
  const at = (face, a, b) => {
    const s = Math.tan((a / N - .5) * Math.PI / 2), t = Math.tan((b / N - .5) * Math.PI / 2);
    const p = [[1, s, t], [-1, s, t], [s, 1, t], [s, -1, t], [s, t, 1], [s, t, -1]][face], long = Math.hypot(...p);
    return p.map(v => v / long);
  };
  const corner = p => {
    const name = p.map(v => Math.round(v * 1e6) + 0).join();
    if (!ids.has(name)) { ids.set(name, corners.length / 3); corners.push(...p); }
    return ids.get(name);
  };
  for (let face = 0; face < 6; face++) for (let b = 0; b < N; b++) for (let a = 0; a < N; a++) {
    const cell = {pos:[face * N + a, b], center:at(face, a + .5, b + .5), nbrs:[],
                  ids:[at(face, a, b), at(face, a + 1, b), at(face, a + 1, b + 1), at(face, a, b + 1)].map(corner)};
    cells.set(key(cell.pos), cell); state.map.tiles.push({pos:cell.pos}); TMAP.set(key(cell.pos), {pos:cell.pos});
    for (const id of cell.ids) around.set(id, [...around.get(id) || [], cell]);
  }
  for (const cell of cells.values()) cell.nbrs = [...new Set(cell.ids.flatMap(id => around.get(id)))].filter(other => other !== cell).map(other => key(other.pos));
  PLANET = {cells, corners:Float64Array.from(corners), reach:.1, frequency:N};
}
let dice = 7;
const chance = () => (dice = (dice * 16807) % 2147483647) / 2147483647;
function look(radius, chart = true) {
  camera = {longitude:chance() * 6.28 - 3.14, latitude:(chance() - .5) * 3, roll:chance() * 6.28, radius, chart, solid:null};
  const reach = planetStageReach(MAPW / 2, MAPH / 2);
  return {radius, scale:1, centerX:MAPW / 2, centerY:MAPH / 2, basis:planetViewBasis(camera),
          sheet:chart ? Math.max(planetChartHorizon(camera, 1, reach), planetChartAntipodeFloor()) : null};
}
const direction = () => { const p = [chance() - .5, chance() - .5, chance() - .5], long = Math.hypot(...p); return p.map(v => v / long); };
const onStage = at => at.x >= 0 && at.x <= MAPW && at.y >= 0 && at.y <= MAPH;
const place = p => planetProject(p, camera, 1, MAPW / 2, MAPH / 2);
"""])


@unittest.skipUnless(shutil.which("node"), "needs node to run the viewer")
class GlobeChart(unittest.TestCase):
    def check_js(self, body):
        done = subprocess.run(["node", "-"], input=SOURCE + body, text=True, capture_output=True)
        self.assertEqual(done.returncode, 0, done.stderr[-3000:])

    def test_a_direction_falls_where_the_canvas_puts_it(self):
        self.check_js(r"""
for (const chart of [true, false]) for (let i = 0; i < 400; i++) {
  const frame = look(150 + chance() * 900, chart), p = direction(), {right, up, out} = frame.basis;
  const x = dot3(p, right), y = dot3(p, up), length = frame.radius * planetGpuSpread(chart, x, y, dot3(p, out)), want = place(p);
  assert.ok(Math.hypot(frame.centerX + x * length - want.x, frame.centerY - y * length - want.y) < 1e-6);
}
""")

    def test_no_ground_or_mark_on_the_sheet_is_left_out(self):
        self.check_js(r"""
let seen = 0, past = 0;
for (let i = 0; i < 60; i++) {
  const frame = look(230 + chance() * 1500), stage = planetGpuMapStage(frame);
  const close = planetGpuMapSquares(8 * PLANET_GPU_MAP_SQUARE), wide = planetGpuMapSquares(2 * PLANET_GPU_MAP_SQUARE);
  const shown = close.map(square => planetGpuCloseShows(square, frame));
  close.forEach((square, index) => {
    for (const p of planetGpuClosePoints(square)) {
      const at = place(p);
      if (!onStage(at) || at.z < frame.sheet) continue;
      seen++; if (at.z < 0) past++;
      assert.ok(shown[index], "a sharp square on the stage was left out");
      assert.ok(planetGpuMapOnStage(stage, p), "a mark on the stage was left out");
    }
  });
  for (const square of wide) if (planetGpuClosePoints(square).some(p => { const at = place(p); return onStage(at) && at.z >= frame.sheet; }))
    assert.ok(planetGpuMapSquareShows(square, frame), "a square of a face on the stage was left out");
  // And none is painted for nothing: what is asked for reaches the stage.
  const pad = 9 + frame.radius * .32 / 64;
  close.forEach((square, index) => {
    if (!shown[index]) return;
    const at = planetGpuClosePoints(square).map(place), xs = at.map(one => one.x), ys = at.map(one => one.y);
    assert.ok(Math.max(...xs) > -pad && Math.min(...xs) < MAPW + pad && Math.max(...ys) > -pad && Math.min(...ys) < MAPH + pad, "a square was painted off the stage");
  });
}
assert.ok(seen > 2000 && past > 200, "nothing past the horizon was tried");
""")

    def test_what_a_turn_changed_waits_only_past_the_sheets_edge(self):
        self.check_js(r"""
const map = {cells:[...PLANET.cells.values()]};
for (let i = 0; i < 40; i++) {
  const frame = look(230 + chance() * 600), bake = {}, dirty = new Set(map.cells.keys());
  planetGpuMapOwe(map, bake, frame, dirty);
  for (const index of bake.owed || []) assert.ok(!onStage(place(map.cells[index].center)));
}
// Owed on the globe, due as soon as the sheet shows it.
const globe = look(260, false), bake = {}, dirty = new Set(map.cells.keys());
planetGpuMapOwe(map, bake, globe, dirty);
assert.ok(bake.owed.size > 100 && !planetGpuMapOwedDue(map, bake, globe));
camera.chart = true;
assert.ok(planetGpuMapOwedDue(map, bake, {...globe, sheet:planetChartHorizon(camera, 1, planetStageReach(MAPW / 2, MAPH / 2))}));
""")

    def test_marks_kept_for_the_globe_are_not_the_charts(self):
        self.check_js(r"""
const frame = look(600), stage = planetGpuMapStage(frame);
assert.ok(planetGpuMapStageHolds(stage, frame));
assert.ok(!planetGpuMapStageHolds(stage, {...frame, sheet:null}));
assert.ok(!planetGpuMapStageHolds(planetGpuMapStage({...frame, sheet:null}), frame));
""")

    def test_the_pointer_finds_the_tile_the_canvas_drew_there(self):
        self.check_js(r"""
for (const chart of [true, false]) { let hits = 0;
  for (let i = 0; i < 40; i++) {
    look(180 + chance() * 700, chart);
    const cells = planetCells(camera, 1, MAPW / 2, MAPH / 2);
    for (let k = 0; k < 10; k++) {
      const x = chance() * MAPW, y = chance() * MAPH;
      let want = null;
      for (let index = cells.length - 1; index >= 0 && !want; index--) if (pointInsidePlanetCell(x, y, cells[index].points)) want = cells[index].tile.pos;
      const got = planetHitCellAt(x, y);
      assert.deepEqual(got, want); if (want) hits++;
    }
  }
  assert.ok(hits > 150);
}
// And without asking every tile, past the horizon too: a full look projects 864 of them.
let looked = 0, asked = 0; const whole = planetCells; planetCells = (...args) => { looked++; return whole(...args); };
for (let i = 0; i < 20; i++) { look(215); for (let k = 0; k < 40; k++) { asked++; planetHitCellAt(chance() * MAPW, chance() * MAPH); } }
assert.ok(looked <= asked / 100, `${looked} full looks for ${asked} pointers`);
""")

    def test_which_charts_the_canvas_still_draws(self):
        self.check_js(r"""
look(260); assert.ok(!planetGpuSheetDeclines(camera));
state.view_player = 0; assert.ok(planetGpuSheetDeclines(camera), "one empire's chart lies on paper");
state.view_player = null; swapped = false; assert.ok(planetGpuSheetDeclines(camera), "a people that has not found the globe");
swapped = true; look(170); assert.ok(planetGpuSheetDeclines(camera), "drawn out too far at its rim");
""")

    def test_the_shaders_know_a_sheet_from_a_ball(self):
        palette = FILES["app_palette.js"]
        for shader, end in (("PLANET_GPU_MAP_GROUND_VS", "const PLANET_GPU_CLOSE_SLOT"), ("PLANET_GPU_MAP_GROUND_FS", "const PLANET_GPU_MAP_OCEAN_VS")):
            text = between("app_palette.js", f"const {shader} =", end)
            self.assertIn("uniform float uSheet;", text)
            # Only a ball has a limb to push a corner to or to stop a pixel at.
            for line in text.splitlines():
                if re.search(r"dot\((p|n|corners\[k\]), uOut\) < ", line):
                    self.assertIn("uSheet < .5 &&", line)
        self.assertIn('"uSheet", "uBehind"', FILES["app.js"])
        self.assertIn("facing <= uBehind", palette)


if __name__ == "__main__":
    unittest.main()
