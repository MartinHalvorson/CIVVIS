#!/usr/bin/env python3
"""The minimap's ground, looked up a pixel at a time instead of painted.

`planetMiniLookMap` says which cell lies each way from the middle of the world, and
`planetMiniLookFill` what a pixel shows. Both are held here to the plain way of
finding out, a search of every cell, on a small uneven world of 864 four-sided tiles.
"""
from pathlib import Path
import re
import shutil
import subprocess
import unittest

ASSETS = Path(__file__).resolve().parents[1] / "web" / "assets"
FILES = {name: (ASSETS / name).read_text(encoding="utf-8") for name in ("app.js", "app_camera.js", "app_setup.js")}


def function(file, name):
    """One of the page's functions, whole."""
    source = FILES[file]
    begin = re.search(rf"^function {name}\(", source, re.M).start()
    return source[begin:source.index("\n}\n", begin) + 3]


def between(file, start, end):
    source = FILES[file]
    begin = source.index(start)
    return source[begin:source.index(end, begin)]


LOOK = between("app_setup.js", "const PLANET_MINI_LOOK_SIDE =", "// Where every empire's name belongs.")

SOURCE = "\n".join([
    "const assert = require('node:assert/strict'); const key = pos => pos.join(',');",
    "let DPR = 1, PLANET, PLANET_MINI_INDEX = null, idle = [], clock = 0, tick = 0; const performance = {now:() => clock += tick};",
    "globalThis.requestIdleCallback = (f, how) => { idle.push(f); assert.ok(how.timeout > 0); };",
    "class ImageData { constructor(width, height) { Object.assign(this, {width, height, data:new Uint8ClampedArray(4 * width * height)}); } }",
    between("app.js", "const dot3 =", "const cross3 ="),
    between("app.js", "const cross3 =", ";\n") + ";",
    "const AZIMUTHAL_MINI_WORLD_SHARE = .8;", function("app_camera.js", "azimuthalRectWorldShare"),
    between("app.js", "const AZIMUTHAL_MINI_SQUARE_HALF =", "function azimuthalMiniProjection("),
    "function planetViewBasis(camera) { return camera.basis; }",
    *(function("app.js", name) for name in (
        "orthographicMiniProjection", "azimuthalMiniProjection", "azimuthalMiniLocalSphereAt", "azimuthalMiniSphereAt",
        "orthographicMiniSphereAt", "planetMiniSphereAt", "planetMiniCellIndex", "planetPointInsideCell", "planetMiniCellAt")),
    function("app_setup.js", "planetMiniSeams"),
    LOOK,
    r"""
let dice = 7;
const chance = () => (dice = (dice * 16807) % 2147483647) / 2147483647, whole = most => Math.floor(chance() * most);
// A cube blown up into a ball, 12 tiles by 12 on each face, with its corners pushed about.
{
  const N = 12, cells = new Map(), corners = [], ids = new Map(), sides = new Map();
  const at = (face, a, b) => {
    const s = Math.tan((a / N - .5) * Math.PI / 2), t = Math.tan((b / N - .5) * Math.PI / 2);
    const p = [[1, s, t], [-1, s, t], [s, 1, t], [s, -1, t], [s, t, 1], [s, t, -1]][face], long = Math.hypot(...p);
    return p.map(v => v / long);
  };
  const corner = p => {
    const name = p.map(v => Math.round(v * 1e6) + 0).join();
    if (!ids.has(name)) { ids.set(name, corners.length / 3); const q = p.map(v => v + (chance() - .5) * .03), long = Math.hypot(...q); corners.push(...q.map(v => v / long)); }
    return ids.get(name);
  };
  for (let face = 0; face < 6; face++) for (let b = 0; b < N; b++) for (let a = 0; a < N; a++) {
    const cell = {pos:[face * N + a, b], center:at(face, a + .5, b + .5), nbrs:[],
                  ids:[at(face, a, b), at(face, a + 1, b), at(face, a + 1, b + 1), at(face, a, b + 1)].map(corner)};
    cells.set(key(cell.pos), cell);
    cell.ids.forEach((id, i) => { const side = [id, cell.ids[(i + 1) % 4]].sort((p, q) => p - q).join(); (sides.get(side) || sides.set(side, []).get(side)).push([cell, i]); });
  }
  for (const [[one, i], [two, j]] of sides.values()) { one.nbrs[i] = key(two.pos); two.nbrs[j] = key(one.pos); }
  PLANET = {cells, corners:Float64Array.from(corners)};
}
const index = planetMiniCellIndex();
const paint = () => { for (const entry of index.entries) entry.color = [whole(256) + .4, whole(255) + .7, whole(255) + .6]; };
paint();
function basis() {
  const unit = p => { const long = Math.hypot(...p); return p.map(v => v / long); };
  const out = unit([chance() - .5, chance() - .5, chance() - .5]), right = unit(cross3([chance(), chance(), chance() + .1], out));
  return {out, right, up:cross3(out, right)};
}
const drawnUp = () => { while (idle.length) idle.shift()(); };
const parts = c => [c & 255, c >>> 8 & 255, c >>> 16 & 255, c >>> 24];
// The way a place of the map stands for, and the place a way is found at.
const wayOf = (column, row, side = PLANET_MINI_LOOK_SIDE) => {
  let x = (column + .5) / side * 2 - 1, y = (row + .5) / side * 2 - 1; const z = 1 - Math.abs(x) - Math.abs(y);
  if (z < 0) [x, y] = [(1 - Math.abs(y)) * (x < 0 ? -1 : 1), (1 - Math.abs(x)) * (y < 0 ? -1 : 1)];
  const long = Math.hypot(x, y, z); return [x / long, y / long, z / long];
};
const placeOf = ([x, y, z], side = PLANET_MINI_LOOK_SIDE) => {
  const all = Math.abs(x) + Math.abs(y) + Math.abs(z); let u = x / all, v = y / all;
  if (z < 0) [u, v] = [(1 - Math.abs(v)) * (x < 0 ? -1 : 1), (1 - Math.abs(u)) * (y < 0 ? -1 : 1)];
  return Math.min(side - 1, Math.floor((v + 1) * side / 2)) * side + Math.min(side - 1, Math.floor((u + 1) * side / 2));
};
"""])


@unittest.skipUnless(shutil.which("node"), "needs node to run the viewer")
class TheMinimapIsLookedUp(unittest.TestCase):
    def check_js(self, body):
        done = subprocess.run(["node", "-"], input=SOURCE + body, text=True, capture_output=True, encoding="utf-8")
        self.assertEqual(done.returncode, 0, done.stderr[-3000:])

    def test_each_way_leads_to_the_cell_that_is_there(self):
        self.check_js(r"""
for (const _ of planetMiniLookMap(index)); const side = PLANET_MINI_LOOK_SIDE; let many = new Set();
assert.equal(index.look.length, side * side);
for (let at = 0; at < side * side; at++) {
  const way = wayOf(at % side, Math.floor(at / side)), entry = index.entries[index.look[at]];
  if (at % 997 === 0) assert.equal(placeOf(way), at);
  assert.ok(planetPointInsideCell(way, entry), at + " is not in cell " + index.look[at]);
  many.add(index.look[at]);
}
assert.equal(many.size, 864);
// Where a walk goes round in a ring, every cell is asked.
const lost = {...index, look:null, seams:null}; planetMiniSeams(lost).across.forEach((_, i, all) => { all[i] = i % 4 ? all[i] : 5; });
const {entries} = lost, asked = planetMiniCellAt; let times = 0; planetMiniCellAt = (way, from) => { times++; return asked(way, from); };
const way = planetMiniLookMap(lost); way.next(); way.next(); assert.ok(times > 0);
""")

    def test_each_pixel_shows_what_lies_that_way(self):
        self.check_js(r"""
for (const _ of planetMiniLookMap(index)); let flat = 0, mixed = 0, off = 0, rims = 0, bad = 0, astray = 0;
const shade = way => index.entries[index.look[placeOf(way)]].color.map(v => Math.floor(v + .5));
for (const make of [azimuthalMiniProjection, orthographicMiniProjection]) for (DPR of [1, 1.25, 2]) for (const [w, h] of [[163, 163], [150, 121]]) {
  paint(); if (h === 121) index.entries.forEach((entry, i) => { entry.color = index.entries[i - i % 9].color; });   // wide patches too
  const projection = make(w, h, {basis:basis()}), image = planetMiniLooked(projection, index, [make.name, DPR, w].join()), got = new Uint32Array(image.data.buffer);
  assert.deepEqual([image.width, image.height], [Math.round(w * DPR), Math.round(h * DPR)]);
  const at = (x, y) => planetMiniSphereAt(x / DPR, y / DPR, projection), globe = projection.kind === "globe";
  const middle = (x, y) => { const way = at(x + .5, y + .5); return way && x >= 0 && y >= 0 && x < image.width && y < image.height ? shade(way).join() : null; };
  for (let i = 0; i < 2500; i++) {
    const x = whole(image.width), y = whole(image.height), shown = parts(got[y * image.width + x]);
    assert.equal(shown[3], 255);
    const away = Math.hypot((x + .5) / DPR - w / 2, (y + .5) / DPR - h / 2) - projection.half;
    if (globe && Math.abs(away * DPR) < .5) {
      // The edge: between the dark and the brightest and darkest there is.
      rims++; continue;
    }
    const own = middle(x, y);
    if (!own) { off++; assert.deepEqual(shown.slice(0, 3), [7, 17, 15]); continue; }
    const beside = [[1, 0], [-1, 0], [0, 1], [0, -1]].map(([a, b]) => middle(x + a, y + b)).filter(Boolean);
    if (beside.every(other => other === own)) { flat++; if (shown.slice(0, 3).join() !== own) astray++; continue; }
    if (globe && away * DPR > -3) continue;                     // ways bend fast there
    const looks = [[-.125, -.375], [.375, -.125], [-.375, .125], [.125, .375]].map(([a, b]) => at(x + .5 + a, y + .5 + b));
    if (!looks.every(Boolean)) continue;                         // half off the square
    mixed++;
    if ([0, 1, 2].some(c => Math.abs(shown[c] - Math.floor((looks.reduce((sum, way) => sum + shade(way)[c], 0) + 2) / 4)) > 1)) bad++;
  }
}
assert.ok(flat > 5000 && mixed > 5000 && off > 2000 && rims > 100, [flat, mixed, off, rims].join());
// A look that falls on a line may go to either side of it.
assert.ok(bad < mixed / 100, bad + " of " + mixed); assert.ok(astray < flat / 400, astray + " of " + flat);
""")

    def test_the_globes_edge_goes_over_to_the_dark(self):
        self.check_js(r"""
for (const _ of planetMiniLookMap(index)); for (const entry of index.entries) entry.color = [255, 255, 255];
const image = planetMiniLooked(orthographicMiniProjection(100, 100, {basis:basis()}), index, "white"), got = new Uint32Array(image.data.buffer), seen = new Set();
for (let y = 0; y < 100; y++) for (let x = 0; x < 100; x++) {
  const part = Math.max(0, Math.min(1, 50.5 - Math.hypot(x - 49.5, y - 49.5))), shown = parts(got[y * 100 + x]);
  [7, 17, 15].forEach((dark, c) => assert.ok(Math.abs(shown[c] - (dark + (255 - dark) * part)) <= 1.5, [x, y, part, shown].join()));
  if (part > 0 && part < 1) seen.add(shown[0]);
}
assert.ok(seen.size > 20);
""")

    def test_the_vector_fill_matches_every_pixel_of_the_plain_fill(self):
        """The shipped module and the script alone, over the same changing worlds."""
        room = between("app_setup.js", "const PLANET_SOFT_FILL_OF =", "function planetSoftGl(")
        self.check_js(room + r"""
for (const _ of planetMiniLookMap(index));
const wasm = globalThis.WebAssembly;
const other = {...index, entries:index.entries.slice(0, 13), look:index.look.map(cell => cell % 13)};
const straight = {out:[0, 0, 1], right:[1, 0, 0], up:[0, 1, 0]};
const back = {out:[0, 0, -1], right:[-1, 0, 0], up:[0, 1, 0]};
for (const make of [azimuthalMiniProjection, orthographicMiniProjection]) {
  for (DPR of [1, 1.25, 2]) for (const [w, h] of [[13, 17], [150, 121], [163, 163]]) {
    let fast = null, plain = null, frame = 0;
    for (const axes of [straight, back, basis(), basis(), straight, basis()]) {
      paint();
      const show = ++frame === 3 ? other : index;
      if (frame === 4) for (const entry of show.entries) entry.color = [123, 45, 95];
      const projection = make(w, h, {basis:axes});
      PLANET_MINI_LOOK = fast;
      const got = planetMiniLooked(projection, show, frame);
      fast = PLANET_MINI_LOOK;
      assert.equal(typeof fast.room.mini, "function");
      globalThis.WebAssembly = undefined;
      PLANET_MINI_LOOK = plain;
      const wanted = planetMiniLooked(projection, show, frame);
      plain = PLANET_MINI_LOOK;
      assert.ok(!plain.room.mini);
      globalThis.WebAssembly = wasm;
      const at = wanted.data.findIndex((v, i) => got.data[i] !== v);
      assert.equal(at, -1, `${make.name}, ${w} by ${h} at ${DPR}, frame ${frame}, channel ${at}`);
    }
  }
}
""")

    def test_the_picture_is_kept_while_nothing_it_shows_has_changed(self):
        self.check_js(r"""
for (const _ of planetMiniLookMap(index)); const projection = azimuthalMiniProjection(90, 90, {basis:basis()});
const one = planetMiniLooked(projection, index, "a"), was = one.data.slice(); paint();
assert.equal(planetMiniLooked(projection, index, "a"), one); assert.deepEqual(one.data, was);
assert.equal(planetMiniLooked(projection, index, "b"), one); assert.notDeepEqual(one.data, was);
const other = {...index}; const before = one.data.slice(); paint(); planetMiniLooked(projection, other, "b"); assert.notDeepEqual(one.data, before);
// Another size, shape or screen has a picture of its own.
const pictures = [one]; for (const next of [() => azimuthalMiniProjection(91, 90, projection), () => azimuthalMiniProjection(91, 91, projection),
                     () => orthographicMiniProjection(91, 91, projection), () => { DPR = 1.005; return orthographicMiniProjection(91, 91, projection); }]) {
  const made = planetMiniLooked(next(), index, "b"); assert.ok(!pictures.includes(made)); pictures.push(made);
}
""")

    def test_the_way_there_is_drawn_up_in_moments_to_spare(self):
        self.check_js(r"""
const small = azimuthalMiniProjection(90, 90, {basis:basis()}), large = azimuthalMiniProjection(120, 120, {basis:basis()});
tick = 1; assert.equal(planetMiniLooked(small, index, "a"), null); assert.equal(idle.length, 1);
let slices = 0;
while (idle.length) {
  assert.equal(planetMiniLooked(large, index, "a"), null, "painted until all of it is there"); assert.equal(idle.length, 1, "asked for once");
  const began = clock; idle.shift()(); slices++; assert.ok(clock - began <= PLANET_MINI_LOOK_SLICE_MS + 2, "a slice is short");
}
assert.ok(slices > 5); assert.ok(index.look); assert.equal(PLANET_MINI_LOOK.width, 120, "made for the size asked for last");
const stage = PLANET_MINI_LOOK; assert.equal(planetMiniLooked(large, index, "a"), stage.image);
// A world that has gone is not finished.
index.look = index.lookFor = null; planetMiniLooked(small, index, "c"); PLANET_MINI_INDEX = {}; drawnUp(); assert.ok(!index.look);
// Safari has no moments to spare that it tells of.
PLANET_MINI_INDEX = index; index.lookFor = null; globalThis.requestIdleCallback = undefined; let waited = [];
globalThis.setTimeout = (f, ms) => { assert.ok(ms > 0); waited.push(f); }; planetMiniLooked(small, index, "c"); while (waited.length) waited.shift()(); assert.ok(index.look);
""")

    def test_a_page_that_is_never_idle_has_it_within_a_second_or_two(self):
        """A slow computer's page has no idle moment in a running game: each slice comes when its wait is over."""
        self.check_js(r"""
let waited = 0; const asked = globalThis.requestIdleCallback; globalThis.requestIdleCallback = (f, how) => { asked(f, how); waited += how.timeout; };
tick = 1; assert.equal(planetMiniLooked(azimuthalMiniProjection(90, 90, {basis:basis()}), index, "a"), null);
while (idle.length) idle.shift()();
assert.ok(index.look); assert.ok(waited + clock < 2000, "it took " + (waited + clock) + " ms"); assert.ok(waited > 9 * clock / 2, "and leaves the page most of the time");
""")

    def test_a_world_of_cells_smaller_than_a_pixel_is_painted(self):
        self.check_js(r"""
const huge = {entries:Array(PLANET_MINI_LOOK_MOST + 1).fill(index.entries[0]), look:new Uint16Array(4)};
assert.equal(planetMiniLooked(azimuthalMiniProjection(90, 90, {basis:basis()}), huge, "a"), null); assert.equal(idle.length, 0);
""")

    def test_the_minimap_lays_it_down_and_what_stands_on_it_over_it(self):
        drawn = function("app.js", "drawPlanetMini")
        order = [drawn.index(part) for part in (
            "planetMiniLooked(projection, index, bgKey)", "const bgHit = Boolean(looked)", "if (looked) mx2.putImageData(looked, 0, 0);",
            "mx2.clip();\n  if (looked) landmarks();", "drawPlanetMiniViewportFootprint(projection);")]
        self.assertEqual(order, sorted(order))
        # What the picture depends on is all in the key.
        for part in ("projection.kind", "projection.width", "projection.height", "DPR", "index.colorSerial", "bOut[2]", "bRight[2]"):
            self.assertIn(part, drawn[drawn.index("const bgKey ="):drawn.index("const landmarks =")])

    def test_the_minimap_and_all_that_is_laid_on_it_are_in_memory(self):
        page = FILES["app.js"]
        in_memory = 'getContext("2d", {willReadFrequently:true})'
        self.assertIn(f"let mx2 = mini.{in_memory};", page)
        laid = set(re.findall(r"mx2\.drawImage\(([\w.]+)", "".join(p.read_text(encoding="utf-8") for p in ASSETS.glob("*.js"))))
        self.assertEqual(laid, {"PLANET_MINI_BG.canvas", "bg.canvas"})
        self.assertIn("PLANET_MINI_BG = {canvas:c, ctx:c." + in_memory, page)
        self.assertIn("bg = drawMini._bg = {canvas:c, ctx:c." + in_memory, page)


if __name__ == "__main__":
    unittest.main(verbosity=2)
