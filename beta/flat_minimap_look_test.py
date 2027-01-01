#!/usr/bin/env python3
"""A flat world's minimap: which tiles a pixel holds is worked out once, and a turn mixes their colours."""
from pathlib import Path
import re
import shutil
import subprocess
import unittest

ASSETS = Path(__file__).resolve().parents[1] / "web/assets"
APP = (ASSETS / "app.js").read_text(encoding="utf-8")
SETUP = (ASSETS / "app_setup.js").read_text(encoding="utf-8")
LOOKED = SETUP[SETUP.index("// ---- A flat world's minimap is looked up"):SETUP.index("// --- end of the looked-up minimap of a flat world")]

WORLD = r"""
const assert = require("node:assert/strict");
const SQ3 = Math.sqrt(3), TERRITORY_TINT_SCALE = .5, MAP_CIV_HIERARCHY = {minimapCityState:.2, minimapMajor:.8};
let DPR = 1;
globalThis.ImageData = class { constructor(w, h) { this.width = w; this.height = h; this.data = new Uint8ClampedArray(4 * w * h); } };
const key = pos => pos[0] + "," + pos[1], rgbOf = ink => ink.match(/\d+/g).map(Number);
const shade = (ink, f) => "rgb(" + rgbOf(ink).map(v => Math.round(v * f)) + ")", tileGroundColor = tile => tile.ink;
const banners = ["rgb(250,10,30)", "rgb(20,240,60)"], cityBannerColor = owner => banners[owner], ownerIsCityState = owner => owner === 1;
const miniHexCenter = (pos, layout) => [layout.originX + SQ3 * layout.size * (pos[0] + pos[1] / 2), layout.originY + 1.5 * layout.size * pos[1]];
let put = []; const mx2 = {putImageData: (image, x, y) => put.push([image, x, y])};
const INKS = ["rgb(200,100,0)", "rgb(10,20,130)", "rgb(90,180,60)"], COLS = 13, ROWS = 9;
const world = () => Array.from({length: COLS * ROWS}, (_, i) => { const r = i / COLS | 0; return {pos: [i % COLS - (r >> 1), r], ink: INKS[(i * 7 + r) % 3], owner: [null, 0, 1, undefined][(i * 5 + r) % 4]}; });
const layoutOf = (size, width, height) => ({size, originX: (width - size * SQ3 * COLS) / 2 + SQ3 * size / 2, originY: (height - size * (1.5 * ROWS + .5)) / 2 + size});
const all = tiles => new Set(tiles.map(t => key(t.pos)));
const until = (tiles, layout, visible, chart, w, h) => { let turns = 0; while (!flatMiniLooked(tiles, layout, visible, chart, w, h)) assert.ok(++turns < 50); return turns; };
// The colour a tile has, and a pixel's by a search of every tile.
const inkOf = (tile, seen) => { let ink = rgbOf(seen ? tile.ink : shade(tile.ink, .42)); if (tile.owner != null) { const a = .5 * (tile.owner === 1 ? .2 : .8), over = rgbOf(banners[tile.owner]); ink = ink.map((v, i) => v * (1 - a) + over[i] * a); } return ink; };
const search = (tiles, layout, visible, chart, w, h, looks) => {
  const middles = tiles.map(t => miniHexCenter(t.pos, layout)), inks = tiles.map(t => inkOf(t, visible.has(key(t.pos)))), reach = layout.size + 1e-9, out = [];
  for (let y = 0; y < h * DPR; y++) for (let x = 0; x < w * DPR; x++) {
    const sum = [0, 0, 0];
    for (let j = 0; j < looks; j++) for (let i = 0; i < looks; i++) {
      const a = (x + (i + .5) / looks) / DPR - w / 2, b = (y + (j + .5) / looks) / DPR - h / 2;
      const px = w / 2 + a * Math.cos(chart) + b * Math.sin(chart), py = h / 2 - a * Math.sin(chart) + b * Math.cos(chart);
      let best = -1, near = Infinity;
      middles.forEach(([mx, my], t) => { const dx = Math.abs(px - mx), dy = Math.abs(py - my), far = dx * dx + dy * dy; if (far < near && dx <= reach * SQ3 / 2 && dy <= reach - dx / SQ3) { near = far; best = t; } });
      if (best >= 0) for (let c = 0; c < 3; c++) sum[c] += inks[best][c];
    }
    out.push(sum.map(v => v / (looks * looks)));
  }
  return out;
};
const same = (tiles, layout, visible, chart, w, h, looks) => {
  put = []; until(tiles, layout, visible, chart, w, h);
  const [[image, x, y]] = put, want = search(tiles, layout, visible, chart, w, h, looks); let off = 0;
  assert.deepEqual([put.length, x, y, image.width, image.height], [1, 0, 0, w * DPR, h * DPR]);
  want.forEach((ink, pixel) => { assert.equal(image.data[4 * pixel + 3], 255); if (ink.some((v, c) => Math.abs(v - image.data[4 * pixel + c]) > 1.01)) off++; });
  return off === 0;
};
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class ALookedUpFlatMinimap(unittest.TestCase):
    def check_js(self, script):
        done = subprocess.run(["node", "-"], input=WORLD + LOOKED + script, text=True, encoding="utf-8", capture_output=True)
        self.assertEqual(done.returncode, 0, done.stderr[-2500:])

    def test_a_pixel_is_what_a_search_of_every_tile_says(self):
        self.check_js(r"""
const tiles = world(), some = new Set(tiles.filter((_, i) => i % 3).map(t => key(t.pos)));
// Tiles hardly wider than a pixel, wide ones, a turned chart, and a finer screen.
for (const [size, chart, dpr, looks] of [[1.05, 0, 1, 4], [2.9, 0, 1, 4], [4.2, 0, 1, 2], [1.6, .5, 1, 4], [3.1, -1.1, 1, 2], [1.3, 0, 2, 4], [2.2, .3, 2, 2]]) {
  DPR = dpr; const w = 120, h = 70, layout = layoutOf(size, w, h);
  for (const visible of [all(tiles), some]) assert.ok(same(tiles, layout, visible, chart, w, h, looks), `${size} ${chart} ${dpr}`);
}
// A chart whose first row stands half a tile further in than its second, and one with a gap.
DPR = 1; for (const part of [tiles.slice(COLS), tiles.filter((_, i) => i % 5)]) assert.ok(same(part, layoutOf(2.4, 80, 50), all(part), 0, 80, 50, 4));
""")

    def test_every_pixel_is_shared_out_whole(self):
        self.check_js(r"""
const tiles = world(), layout = layoutOf(1.7, 60, 40); until(tiles, layout, all(tiles), .2, 60, 40);
const {ends, cells, parts} = flatMini.stage; let i = 0;
assert.equal(ends.length, 2400); assert.equal(cells.length, ends[2399]);
for (const end of ends) { let sum = 0; const seen = new Set(); for (; i < end; i++) { sum += parts[i]; seen.add(cells[i]); assert.ok(cells[i] <= tiles.length); } assert.equal(sum, 256); assert.ok(seen.size); }
""")

    def test_a_turn_works_out_an_eighth_and_the_tiles_are_painted_until_then(self):
        self.check_js(r"""
const tiles = world(), layout = layoutOf(1.7, 60, 44), see = all(tiles), ask = (...a) => flatMiniLooked(...a), said = [], done = [];
for (let turn = 0; turn < 11; turn++) { said.push(ask(tiles, layout, see, 0, 60, 44)); done.push(flatMini.stage?.done ?? null); }
assert.deepEqual(done, [null, 6, 12, 18, 24, 30, 36, 42, 44, 44, 44]);
assert.deepEqual(said, [false, false, false, false, false, false, false, false, false, true, true]);
// Another size, another turn of the chart, a tile more: laid out anew.
const kept = flatMini.stage;
for (const other of [[tiles, layoutOf(1.8, 60, 44), see, 0, 60, 44], [tiles, layout, see, .1, 60, 44], [tiles, layout, see, 0, 61, 44], [tiles.slice(1), layout, see, 0, 60, 44]]) {
  until(tiles, layout, see, 0, 60, 44); assert.equal(ask(...other), false); assert.equal(flatMini.stage, null);
}
DPR = 2; until(tiles, layout, see, 0, 60, 44); assert.equal(flatMini.stage.image.width, 120); DPR = 1;
// As many tiles in other places: not looked up in the old ones.
until(tiles, layout, see, 0, 60, 44); const moved = [...tiles]; moved[3] = {...tiles[3], pos: tiles[4].pos}; moved[4] = {...tiles[4], pos: tiles[3].pos};
put = []; assert.equal(ask(moved, layout, see, 0, 60, 44), false); assert.equal(put.length, 0); assert.ok(same(moved, layout, see, 0, 60, 44, 4));
delete globalThis.ImageData; flatMini = null; assert.equal(ask(tiles, layout, see, 0, 60, 44), false); assert.equal(flatMini, null);
""")

    def test_the_next_turn_s_colours_are_the_next_turn_s(self):
        self.check_js(r"""
const tiles = world(), layout = layoutOf(1.7, 60, 44), see = all(tiles); assert.ok(same(tiles, layout, see, 0, 60, 44, 4));
const stage = flatMini.stage, next = tiles.map((t, i) => i % 4 ? t : {...t, owner: 0, ink: INKS[2]});
assert.ok(same(next, layout, see, 0, 60, 44, 4)); banners[0] = "rgb(1,2,3)"; assert.ok(same(next, layout, see, 0, 60, 44, 4));
assert.ok(same(next, layout, new Set([key(next[5].pos)]), 0, 60, 44, 4)); assert.equal(flatMini.stage, stage);
""")

    def test_the_minimap_paints_the_tiles_only_where_they_are_not_looked_up(self):
        mini = APP[APP.index("function drawMini() {"):APP.index('mini.addEventListener("click"')]
        order = [mini.index(part) for part in (
            "if (!bgHit) {", "mx2.setTransform(DPR, 0, 0, DPR, 0, 0);",
            'const looked = canCacheBg && typeof flatMiniLooked === "function" && flatMiniLooked(tiles, layout, visible, 0, miniWidth, miniHeight);',
            "if (!looked) { mx2.fillStyle", "if (!looked) drawFlatMiniTiles(tiles, layout, visible);",
            "drawMiniNaturalWonderPerimeters(tiles, layout);", "mx2.drawImage(bg.canvas")]
        self.assertEqual(order, sorted(order))
        self.assertNotIn("mx2.rotate(", mini)
        # Both ways take their colours from the same places.
        painted = SETUP[SETUP.index("function drawFlatMiniTiles("):]
        painted = painted[:painted.index("\n}")]
        for part in ("shade(", "0.42", "cityBannerColor(owner)", "TERRITORY_TINT_SCALE * (ownerIsCityState(owner)",
                     "MAP_CIV_HIERARCHY.minimapCityState : MAP_CIV_HIERARCHY.minimapMajor"):
            self.assertIn(part, painted)
            self.assertIn(part, LOOKED)
        self.assertEqual(len(re.findall(r"^let flatMini = null;", SETUP, re.M)), 1)


if __name__ == "__main__":
    unittest.main(verbosity=2)
