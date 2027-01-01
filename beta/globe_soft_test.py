#!/usr/bin/env python3
"""The globe's ground on a page that has no graphics processor.

`planetSoftGl` keeps the painted squares a graphics processor would keep, and
`planetSoftDraw` looks each pixel of the globe up in them. Both are held here to
the plain way of doing the same: the squares to what was handed over, and each
pixel to the shader's own arithmetic, one float at a time, on a small world of
864 four-sided tiles.
"""
from pathlib import Path
import re
import shutil
import subprocess
import unittest

ASSETS = Path(__file__).resolve().parents[1] / "web" / "assets"
FILES = {name: (ASSETS / name).read_text(encoding="utf-8")
         for name in ("app.js", "app_palette.js", "app_setup.js")}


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


SOFT = between("app_setup.js", "const PLANET_SOFT_FACE_MAX =", "// ---- Zoomed in, only the squares on the stage are kept")

SOURCE = "\n".join([
    "const assert = require('node:assert/strict'); const key = pos => pos.join(',');",
    "let MAPW = 300, MAPH = 220, DPR = 1, PLANET, PLANET_GPU = null; const S = 24, SKY_MARKERS = 1, leanEffects = () => true;",
    "const PARCH = '#c8b88a', PARCH_SPHERE = ['#e0d0a0', '#c8b88a', '#8a7a50', '#403010'], PLANET_STRATEGIC_INRADIUS = 20;",
    "const planetGroundPoint = p => p, planetGroundInputY = y => y, planetGroundScreenY = y => y, tetraNetIsOpen = () => false;",
    "const PLANET_STRATEGIC_DETAIL_SCALE = .3; let state = {map:{tiles:[]}};",
    "class ImageData { constructor(data, width, height) { assert.equal(data.length, 4 * width * height); Object.assign(this, {width, height, data}); } }",
    r"""
// A canvas that keeps its pixels, as they are given to it, and can be filled.
function canvas(width = 1, height = 1) {
  const made = {width, height, ink:new Uint32Array(width * height)};
  const context = {
    getImageData(x, y, w, h) {
      const out = new Uint32Array(w * h);
      for (let row = 0; row < h; row++) for (let column = 0; column < w; column++) out[row * w + column] = context.at(x + column, y + row);
      return {data:new Uint8ClampedArray(out.buffer)};
    },
    at:(x, y) => context.wash ? wash(x, y) : made.ink[y * made.width + x],
    createRadialGradient:() => ({addColorStop() {}}), fillRect() { context.wash = true; }, set fillStyle(_) {}, scale() {},
  };
  made.getContext = () => context;
  return made;
}
const document = {createElement:() => canvas()}, TMAP = new Map();
let wash = () => 0xff00ff00;                                  // what the bare sphere is filled with
""",
    between("app.js", "const dot3 =", "const cross3 ="),
    between("app.js", "const cross3 =", ";\n") + ";",
    between("app.js", "const PLANET_GPU_MAP_MARK_HALF =", "const PLANET_FLOODPLAIN_FEATURES"),
    *(function("app.js", name) for name in (
        "pointInsidePlanetCell", "planetGpuMapFaceCoords", "planetGpuMapGeometry", "planetGpuMapFaceGeometry",
        "planetGpuMapFaceSize", "planetGpuMapHolds", "planetGpuMapTexture", "createPlanetGpu", "syncPlanetGpuCanvas")),
    between("app_setup.js", "const PLANET_GPU_MAP_SQUARE =", "function planetGpuMapPaintSquare("),
    function("app_setup.js", "planetGpuSpread"),
    "function planetGpuCloseDrop() {} function rgbOf(hex) { const n = parseInt(hex.slice(1), 16); return [n >> 16, n >> 8 & 255, n & 255]; }",
    "const planetStageReach = () => Math.hypot(MAPW, MAPH) / 2; function planetViewBasis(camera) { return camera.basis; }",
    SOFT,
    r"""
// A cube blown up into a ball: 12 tiles by 12 on each face.
{
  const N = 12, cells = new Map(), corners = [], ids = new Map();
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
    cells.set(key(cell.pos), cell);
  }
  PLANET = {cells, corners:Float64Array.from(corners), reach:.1, frequency:N};
}
let dice = 7;
const chance = () => (dice = (dice * 16807) % 2147483647) / 2147483647, whole = most => Math.floor(chance() * most);
const ink = () => (whole(256) << 24 | whole(256) << 16 | whole(256) << 8 | whole(256)) >>> 0;
function basis() {
  const unit = p => { const long = Math.hypot(...p); return p.map(v => v / long); };
  const out = unit([chance() - .5, chance() - .5, chance() - .5]), right = unit(cross3([chance(), chance(), chance() + .1], out));
  return {out, right, up:cross3(out, right)};
}
// A world handed over: each face's lines from `paint(face, x, y)`, straight alpha.
function world(size, paint) {
  const gpu = planetSoftGpu(), {map, gl} = gpu;
  gpu.width = MAPW * DPR; gpu.height = MAPH * DPR;
  planetGpuMapGeometry(gl, map);
  map.bake = {faceSize:size, radius:100};
  gl.bindTexture(gl.TEXTURE_CUBE_MAP, map.lines);
  for (let face = 0; face < 6; face++) {
    const sheet = canvas(size, size);
    for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) sheet.ink[y * size + x] = paint(face, x, y);
    gl.texImage2D(gl.TEXTURE_CUBE_MAP_POSITIVE_X + face, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, sheet);
  }
  const data = new Float32Array(map.cells.length * 8);
  for (let cell = 0; cell < map.cells.length; cell++) data.set([chance(), chance(), chance(), 1, -1, -1, 0, 0], cell * 8);
  map.instances = {data};
  return gpu;
}
const frameOf = (radius, chart) => ({basis:basis(), radius, scale:.2, centerX:MAPW / 2 + whole(9), centerY:MAPH / 2 - whole(9), spectator:true, sheet:chart ? -.7 : null});
// Where on the ball a pixel looks: null off it.
function lookAt(frame, x, y) {
  const h = ((x + .5) / DPR - frame.centerX) / frame.radius, v = (frame.centerY - (y + .5) / DPR) / frame.radius, away = Math.hypot(h, v);
  if (frame.sheet == null ? away >= 1 : away >= Math.acos(frame.sheet)) return null;
  const k = frame.sheet == null ? 1 : Math.sin(away) / away, z = frame.sheet == null ? Math.sqrt(1 - away * away) : Math.cos(away);
  return {z, p:[0, 1, 2].map(i => frame.basis.out[i] * z + frame.basis.right[i] * h * k + frame.basis.up[i] * v * k)};
}
const faceOf = p => [0, 1, 2, 3, 4, 5].reduce((best, face) => planetGpuMapFaceCoords(face, ...p)[0] > planetGpuMapFaceCoords(best, ...p)[0] ? face : best, 0);
const cellsAt = (map, p, slack) => map.cells.map((cell, index) => [index, dot3(cell.center, p)]).sort((a, b) => b[1] - a[1]).slice(0, 6)
  .filter(([index]) => inside(map.cells[index], p, slack)).map(([index]) => index);
function inside(cell, p, slack) {
  const at = id => [0, 1, 2].map(i => PLANET.corners[3 * id + i]);
  return cell.ids.every((id, i) => { const n = cross3(at(id), at(cell.ids[(i + 1) % cell.ids.length])), side = Math.sign(dot3(n, cell.center)); return side * dot3(n, p) / Math.hypot(...n) >= -slack; });
}
const parts = c => [c & 255, c >>> 8 & 255, c >>> 16 & 255];
"""])


BUILT = re.search(r'PLANET_SOFT_FILL =\n  "([A-Za-z0-9+/=]+)";', SOURCE)[1]
WITHOUT_VECTORS = SOURCE.replace(BUILT, "")


@unittest.skipUnless(shutil.which("node"), "needs node to run the viewer")
class GlobeWithoutAGraphicsProcessor(unittest.TestCase):
    def check_js(self, body, ways=("vectors", "script")):
        # Each by the vector fill, and as in a browser that has no vector instructions.
        for way in ways:
            source = SOURCE if way == "vectors" else WITHOUT_VECTORS
            done = subprocess.run(["node", "-"], input=source + body, text=True, capture_output=True)
            self.assertEqual(done.returncode, 0, f"by {way}: {done.stderr[-3000:]}")

    def test_each_pixel_is_what_the_shader_would_make_it(self):
        self.check_js(r"""
const size = 256, soft = [0, 1, 2, 3, 4, 5].map(() => [chance() * 9, chance() * 9, chance() * 9]);
// Lines that change slowly, so that a texel's sixteenth either way is no matter.
const wave = (face, x, y, k) => 127 + 120 * Math.sin((x * (k + 1) + y * (3 - k)) / 60 + soft[face][k % 3]);
const lines = (face, x, y) => (Math.max(0, Math.round(wave(face, x, y, 3))) << 24 | Math.round(wave(face, x, y, 2)) << 16 | Math.round(wave(face, x, y, 1)) << 8 | Math.round(wave(face, x, y, 0))) >>> 0;
const gpu = world(size, lines), {map} = gpu;
let checked = 0, between = 0;
for (const chart of [false, true]) for (const radius of [70, 104, 160]) {
  const frame = frameOf(radius, chart); map.bake.faces = null; map.soft.ids = [];
  planetSoftDraw(gpu, frame);
  const {out} = map.soft;
  for (let i = 0; i < 500; i++) {
    const x = whole(gpu.width), y = whole(gpu.height), at = lookAt(frame, x, y), got = parts(out[y * gpu.width + x]);
    if (!at) { if (frame.sheet == null && Math.hypot(x + .5 - frame.centerX, y + .5 - frame.centerY) > radius + 1) assert.deepEqual(got, [0, 0, 0], "the sky is black"); continue; }
    if (frame.sheet == null && at.z < .1) continue;           // its edge, which fades into the black
    const tiles = cellsAt(map, at.p, 0);
    if (tiles.length !== 1 || cellsAt(map, at.p, .012).length > 1) { between++; continue; }
    const [cell] = tiles, face = faceOf(at.p), [major, s, t] = planetGpuMapFaceCoords(face, ...at.p);
    const u = (Math.atan2(s, major) * 4 / Math.PI + 1) * size / 2 - .5, v = (Math.atan2(t, major) * 4 / Math.PI + 1) * size / 2 - .5;
    if (u < 3 || v < 3 || u > size - 4 || v > size - 4) continue;
    const facing = dot3(map.cells[cell].center, frame.basis.out);
    if (facing < (frame.sheet ?? -.03)) continue;
    const light = chart ? 1 : .70 + .34 * Math.max(0, facing), alpha = wave(face, u, v, 3) / 255;
    for (let k = 0; k < 3; k++) {
      const ground = Math.min(255, map.instances.data[cell * 8 + k] * light * 255), want = ground * (1 - alpha) + wave(face, u, v, k) * alpha;
      assert.ok(Math.abs(want - got[k]) <= 9, `${chart} ${radius} at ${x},${y}: ${got} for ${want} in ${k}`);
    }
    checked++;
  }
}
assert.ok(checked > 1000 && between > 50, `${checked} ${between}`);
""")

    def test_the_vector_fill_makes_the_picture_the_script_makes(self):
        self.check_js(r"""
const lines = (face, x, y) => (x >> 3) + (y >> 4) & 1 ? ink() : 0, gpu = world(192, lines), {map} = gpu, {soft} = map;
// Marks from a sheet of its own, some of them out of sight, and a lens over some tiles.
const slot = 32, sheet = canvas(128, 128); for (let i = 0; i < sheet.ink.length; i++) sheet.ink[i] = i % 5 ? ink() : 0;
map.gl = gpu.gl; gpu.gl.bindTexture(gpu.gl.TEXTURE_2D, map.marks); gpu.gl.texImage2D(gpu.gl.TEXTURE_2D, 0, 0, 0, 0, sheet); map.marks_ = {slot, atlas:128};
map.cells.forEach((cell, index) => {
  const at = index * 8, data = map.instances.data;
  data[at + 3] = [1, 1, .3, -1][index % 4]; if (index % 3) { data[at + 4] = slot * whole(3); data[at + 5] = slot * whole(3); }
  if (index % 5 === 0) { data[at + 6] = whole(1 << 24); data[at + 7] = chance(); }
});
assert.ok(soft.room.fill, "this node has vector instructions");
let script = 0, pixels = 0, apart = 0, far = 0, marks = 0, lens = 0;
const plain = planetSoftFill; planetSoftFill = (...asked) => { script++; plain(...asked); };
for (const chart of [false, true]) for (const radius of [60, 100, 150, 400]) for (let turn = 0; turn < 3; turn++) {
  const frame = Object.assign(frameOf(radius, chart), {scale:1}); soft.stage = null; soft.ids = [];
  planetSoftDraw(gpu, frame); const fast = soft.out.slice(), fill = planetSoftFillFast;
  for (const c of soft.colour) if (c) {
    const flags = ~c >>> 24;
    if (flags & 1) marks++;
    if (flags & 2) lens++;
  }
  assert.ok(fast.every(c => c >>> 24 === 255), "no mark or tint leaves a transparent pixel");
  planetSoftFillFast = () => false; planetSoftDraw(gpu, frame); planetSoftFillFast = fill;
  soft.out.forEach((c, i) => {
    if (c === 0xff000000 && fast[i] === c) return;
    pixels++; if (c === fast[i]) return;
    // The two round in singles and in doubles, so that a pixel may look a sixteenth of a texel aside.
    apart++; const was = parts(c), is = parts(fast[i]); far += Math.max(...was.map((v, k) => Math.abs(v - is[k]))) > 48;
  });
}
assert.equal(script, 24, "the vector fill draws by itself");
assert.ok(marks > 500 && lens > 500 && pixels > 4e5, `${marks} marks, ${lens} tints, ${pixels} pixels`);
assert.ok(apart < pixels * .004 && far < pixels * .0004, `${apart} of ${pixels} apart, ${far} far`);
""", ["vectors"])

    def test_marks_cross_pixel_pairs_at_all_three_zoom_levels(self):
        self.check_js(r"""
const gpu = world(128, () => 0x64213924), {map} = gpu, {soft} = map, {room} = soft;
const sheet = canvas(128, 128), slot = 32;
sheet.ink.forEach((_, i) => { sheet.ink[i] = i % 7 ? ink() : 0; });
map.gl = gpu.gl; gpu.gl.bindTexture(gpu.gl.TEXTURE_2D, map.marks);
gpu.gl.texImage2D(gpu.gl.TEXTURE_2D, 0, 0, 0, 0, sheet);
map.marks_ = {slot, atlas:128};
planetSoftDraw(gpu, {...frameOf(101, false), scale:1});
// One mark crossing a four-pixel boundary. A lens with zero opacity
// takes the single-pixel path but makes no change of its own.
soft.ids.forEach(ids => ids.fill(0));
soft.slotX[0] = soft.slotY[0] = 0;
soft.tinted[0] = 0;
const draw = kind => {
  soft.colour[0] = (soft.colour[0] | 0xff000000) & ~(kind << 24);
  room.fill(room.frame.byteOffset);
  return soft.out.slice();
};
const bare = draw(0);
for (const step of [1, 2, 4]) for (const dim of [0, 4]) {
  soft.markStep[0] = step;
  for (const shift of [-.5, .5, 1.0625, 1.9375]) {
    soft.markX[0] = (shift - 150 + .5) * step - .5;
    soft.markY[0] = (1.375 - 110 + .5) * step - .5;
    const pixels = draw(1 | dim);
    assert.ok(pixels.some((p, i) => p !== bare[i]));
    assert.deepEqual(pixels, draw(3 | dim));
  }
}
""", ["vectors"])

    def test_four_pixels_straddling_a_cube_edge_choose_their_own_faces(self):
        self.check_js(r"""
const paint = face => (0xff004020 + 19 * face) >>> 0, gpu = world(128, paint);
const {soft} = gpu.map, x = 150, y = 110;
assert.ok(soft.room.fill);
// Put the tie at the second pixel of a group. X wins over Y and Z, Y over Z.
for (const [a, b] of [[0, 1], [0, 2], [1, 2]]) for (const s of [1, -1]) for (const t of [1, -1]) {
  const out = [0, 0, 0], right = [0, 0, 0];
  out[a] = s * Math.SQRT1_2; out[b] = t * Math.SQRT1_2;
  right[a] = -out[a]; right[b] = out[b];
  const frame = {...frameOf(101, false), centerX:x + .5, centerY:y + .5, basis:{out, right, up:cross3(out, right)}};
  planetSoftDraw(gpu, frame);
  const first = paint(2 * a + (s < 0)), next = paint(2 * b + (t < 0)), at = y * gpu.width + x;
  assert.equal((x - soft.stage.from[y - soft.stage.top]) % 4, 1);
  assert.deepEqual(Array.from(soft.out.slice(at - 1, at + 3)), [first, first, next, next]);
}
""", ["vectors"])

    def test_what_is_kept_moves_with_its_memory(self):
        self.check_js(r"""
const room = planetSoftRoom(), one = {}, two = {}, three = {};
const fill = array => array.forEach((_, i) => { array[i] = i * 7 + 1; }), holds = array => array.every((value, i) => value === (i * 7 + 1 & 0xffffffff) >>> 0);
fill(room.make(one, "a", Uint32Array, 1000)); fill(room.make(one, "b", Uint32Array, 3)); fill(room.make(two, "a", Uint32Array, 20000));
const before = one.a;
room.make(three, "a", Uint32Array, 3e6);                     // more than there is: it grows
assert.ok(holds(one.a) && holds(one.b) && holds(two.a) && one.a.length === 1000 && two.a.length === 20000);
assert.ok(three.a.every(value => value === 0));
if (room.fill) {
  assert.equal(before.length, 0, "what was held of it before is empty");
  // What is let go of is used again, and no two arrays share a place.
  const top = three.a.byteOffset; room.drop(one, "a"); fill(room.make(one, "c", Uint32Array, 900));
  assert.ok(one.c.byteOffset < one.b.byteOffset && holds(one.b) && holds(two.a));
  room.drop(three); assert.equal(room.make(three, "b", Uint32Array, 1000).byteOffset, top);
  assert.ok(three.b.every(value => value === 0), "and is empty again");
  for (const array of [one.b, one.c, two.a, three.b]) assert.equal(array.byteOffset % 16, 0);
  // A close look asks for much more, and once that is let go of so is the memory.
  const four = {}; room.make(four, "a", Uint8Array, 9e7); assert.ok(room.frame.buffer.byteLength > 9e7);
  fill(room.make(four, "z", Uint32Array, 5000)); assert.ok(four.z.byteOffset > 9e7, "the last stands far beyond what is left");
  room.make(four, "a", Uint8Array, 10); room.make(four, "b", Uint8Array, 10);
  assert.ok(room.frame.buffer.byteLength < 2e6, `${room.frame.buffer.byteLength} bytes`);
  assert.ok(room.fill && holds(four.z) && holds(one.b) && holds(one.c) && holds(two.a) && three.b.length === 1000 && four.a.length === 10);
  const spans = [one.b, one.c, two.a, three.b, four.a, four.b, four.z, room.frame].map(array => [array.byteOffset, array.byteOffset + array.byteLength, array.buffer]).sort((a, b) => a[0] - b[0]);
  spans.forEach(([from, , buffer], i) => { assert.equal(buffer, room.frame.buffer); if (i) assert.ok(from >= spans[i - 1][1], "no two share a place"); });
}
""")

    def test_a_page_out_of_memory_goes_on_in_script(self):
        self.check_js(r"""
const grow = WebAssembly.Memory.prototype.grow; let refuse = false;
WebAssembly.Memory.prototype.grow = function (pages) { if (refuse) throw new RangeError("no more"); return grow.call(this, pages); };
const dots = (face, x, y) => (x * 31 + y * 17 + face) % 7 ? 0 : 0xff2040c0, gpu = world(256, dots), {map} = gpu;
const frame = frameOf(104, false); planetSoftDraw(gpu, frame); const want = map.soft.out.slice();
refuse = true; map.soft.stage = null; gpu.width += 900; gpu.height += 900;
planetSoftDraw(gpu, frame);
assert.equal(map.soft.room.fill, null);
let same = 0, all = 0;
for (let y = 0; y < MAPH; y++) for (let x = 0; x < MAPW; x++) { all++; same += map.soft.out[y * gpu.width + x] === want[y * MAPW + x]; }
assert.ok(same > all * .99, `${same} of ${all}`); assert.equal(map.soft.image.width, gpu.width);
""", ["vectors"])

    def test_the_script_holds_the_build_of_its_source(self):
        import sys
        asked = subprocess.run([sys.executable, str(ASSETS.parents[1] / "tools" / "globe_fill.py"), "--check"], text=True, capture_output=True)
        self.assertEqual(asked.returncode, 0, asked.stdout + asked.stderr)

    def test_every_texel_knows_its_tile(self):
        self.check_js(r"""
const gpu = world(256, () => 0), {map} = gpu; let checked = 0;
for (let face = 0; face < 6; face++) {
  const ids = planetSoftFaceIds(map, map.bake, face);
  for (let i = 0; i < 400; i++) {
    const x = whole(256), y = whole(256), s = Math.tan(((x + .5) / 128 - 1) * Math.PI / 4), t = Math.tan(((y + .5) / 128 - 1) * Math.PI / 4);
    const p = [[1, -t, -s], [-1, -t, s], [s, 1, t], [s, -1, -t], [s, -t, 1], [-s, -t, -1]][face], long = Math.hypot(...p), at = p.map(v => v / long);
    assert.deepEqual(planetGpuMapFaceCoords(face, ...p).map(v => +v.toFixed(6)), [1, s, t].map(v => +v.toFixed(6)));
    assert.ok(cellsAt(map, at, .004).includes(ids[y * 256 + x]), `${face} ${x},${y}`); checked++;
  }
  assert.ok(ids.every(id => id !== PLANET_SOFT_NOBODY), "a texel of nobody's is a hole in the ground");
}
""")

    def test_every_colour_channel_at_every_opacity(self):
        self.check_js(r"""
const gl = planetSoftGl(), texture = gl.createTexture(), square = canvas(256, 256);
// Each row visits all values of each channel in a different order.
for (let a = 0; a < 256; a++) for (let x = 0; x < 256; x++)
  square.ink[256 * a + x] = a << 24 | (255 - x) << 16 | (x * 73 & 255) << 8 | x;
gl.bindTexture(gl.TEXTURE_2D, texture);
gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, square);
const actual = texture.faces[0].inks[0];
for (let i = 0; i < square.ink.length; i++) {
  const c = square.ink[i], a = c >>> 24;
  assert.equal(actual[i] >>> 24, a);
  for (const shift of [0, 8, 16])
    assert.equal(actual[i] >>> shift & 255, Math.round((c >>> shift & 255) * a / 255));
}
""")

    def test_squares_are_kept_as_they_were_handed_over(self):
        self.check_js(r"""
const gl = planetSoftGl(), size = 48, texture = gl.createTexture(), whole_ = new Uint32Array(size * size);
gl.bindTexture(gl.TEXTURE_CUBE_MAP, texture); gl.texImage2D(gl.TEXTURE_CUBE_MAP_POSITIVE_X + 2, 0, gl.RGBA, size, size, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
const face = texture.faces[2];
for (let i = 0; i < 200; i++) {
  // A patch from somewhere on a sheet, of which all the rest is something else.
  const w = 1 + whole(20), h = 1 + whole(20), x = whole(size - w + 1), y = whole(size - h + 1), sx = whole(7), sy = whole(7), sheet = canvas(40, 40);
  for (let k = 0; k < sheet.ink.length; k++) sheet.ink[k] = [0, 0xff102030, ink()][whole(3)];
  gl.pixelStorei(gl.UNPACK_SKIP_PIXELS, sx); gl.pixelStorei(gl.UNPACK_SKIP_ROWS, sy);
  gl.texSubImage2D(gl.TEXTURE_CUBE_MAP_POSITIVE_X + 2, 0, x, y, w, h, gl.RGBA, gl.UNSIGNED_BYTE, sheet);
  for (let row = 0; row < h; row++) for (let column = 0; column < w; column++) {
    const c = sheet.ink[(sy + row) * 40 + sx + column], a = c >>> 24;
    whole_[(y + row) * size + x + column] = (a << 24 | Math.round((c >>> 16 & 255) * a / 255) << 16 | Math.round((c >>> 8 & 255) * a / 255) << 8 | Math.round((c & 255) * a / 255)) >>> 0;
  }
}
assert.deepEqual(face.inks[0], whole_);
// Its smaller copies are the middle of each four, wherever the patches fell.
for (let level = 1; level < 3; level++) {
  const fine = face.inks[level - 1], small = face.inks[level], n = size >> level;
  for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) for (const shift of [0, 8, 16, 24]) {
    const sum = [[0, 0], [1, 0], [0, 1], [1, 1]].reduce((all, [i, j]) => all + (fine[(2 * y + j) * 2 * n + 2 * x + i] >>> shift & 255), 0);
    assert.equal(small[y * n + x] >>> shift & 255, sum >> 2);
  }
}
gl.pixelStorei(gl.UNPACK_SKIP_PIXELS, 0); gl.pixelStorei(gl.UNPACK_SKIP_ROWS, 0);
""")

    def test_marks_tints_and_ground_nobody_sees(self):
        self.check_js(r"""
const gpu = world(256, () => 0), {map, gl} = gpu, size = 32, frame = {...frameOf(200, false), scale:1};
// One sheet of four marks: solid red, and nothing.
const sheet = canvas(64, 64); for (let y = 0; y < 64; y++) for (let x = 0; x < 64; x++) sheet.ink[y * 64 + x] = x < 32 && y < 32 ? 0xff0000ff : 0;
gl.bindTexture(gl.TEXTURE_2D, map.marks); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, sheet);
map.marks_ = {slot:size, atlas:64};
const data = map.instances.data, facing = map.cells.map(cell => dot3(cell.center, frame.basis.out));
const [marked, faint, tinted, dark, unseen] = map.cells.map((_, index) => index).sort((a, b) => facing[b] - facing[a]);
data.set([0, 1, 0, 1, 0, 0, 0, 0], marked * 8); data.set([0, 1, 0, 0, 0, 0, 0, 0], faint * 8);
data.set([0, 1, 0, 1, -1, -1, 0x4080c0, .5], tinted * 8); data.set([1, 1, 1, 0, -1, -1, 0, 0], dark * 8); data[unseen * 8 + 3] = -1;
planetSoftDraw(gpu, frame);
const at = cell => { const c = map.cells[cell].center; return parts(map.soft.out[Math.floor(frame.centerY - dot3(c, frame.basis.up) * frame.radius) * gpu.width + Math.floor(frame.centerX + dot3(c, frame.basis.right) * frame.radius)]); };
const near = (got, want, why) => assert.ok(got.every((v, k) => Math.abs(v - want[k]) <= 3), `${why}: ${got} for ${want}`);
const lit = cell => 255 * Math.min(1, .70 + .34 * facing[cell]);
near(at(marked), [255, 0, 0], "a mark covers its tile");
near(at(faint), [.52 * 255, .48 * .30 * 255, 0], "out of sight it is faint");
near(at(tinted), [32, lit(tinted) / 2 + 64, 96], "a lens tints the ground");
near(at(dark), [76, 76, 76], "ground nobody sees is dark");
near(at(unseen), [0, 255, 0], "and ground nobody has seen is the bare sphere");
""")

    def test_the_bare_sphere_lies_where_the_globe_does(self):
        self.check_js(r"""
wash = (x, y) => (0xff000000 | y << 8 | x) >>> 0;
const gpu = world(256, () => 0), {map} = gpu; let checked = 0;
for (let cell = 0; cell < map.cells.length; cell++) map.instances.data[cell * 8 + 3] = -1;
for (const chart of [false, true]) for (const radius of [61, 83, 200]) {
  const frame = frameOf(radius, chart); planetSoftDraw(gpu, frame);
  const {out} = map.soft, reach = chart ? Math.acos(-.7) * radius : radius + .5, left = Math.max(0, Math.ceil(frame.centerX - reach - .5)), top = Math.max(0, Math.floor(frame.centerY - reach));
  for (let i = 0; i < 300; i++) {
    const x = whole(gpu.width), y = whole(gpu.height); if (Math.hypot(x + .5 - frame.centerX, y + .5 - frame.centerY) > reach - 2) continue;
    const [across, down] = parts(out[y * gpu.width + x]); checked++;
    assert.ok(Math.abs(across - (x - left) / 4) <= 1.3 && Math.abs(down - (y - top) / 4) <= 1.3, `${x},${y}: ${across},${down}`);
  }
}
assert.ok(checked > 600);
""")

    def test_the_first_pictures_are_the_canvass(self):
        self.check_js(r"""
const classes = new Set(['exhibition-boot']), frames = [], later = []; let drawn = 0;
document.documentElement = {classList:{contains:name => classes.has(name)}};
const requestAnimationFrame = todo => frames.push(todo), setTimeout = todo => later.push(todo), draw = () => { drawn++; };
const frame = () => { for (const todo of frames.splice(0)) todo(); for (const todo of later.splice(0)) todo(); };
let loading = true; const engineLoading = () => loading;
const gpu = {soft:true}; assert.equal(planetSoftWaits(gpu), true);
for (let i = 0; i < 5; i++) { frame(); assert.equal(planetSoftWaits(gpu), true); assert.equal(frames.length, 1); }  // for as long as the stage is unseen
classes.add('stage-settled'); for (let i = 0; i < 5; i++) { frame(); assert.equal(planetSoftWaits(gpu), true); assert.equal(frames.length, 1); }  // and the engine on its way
loading = false; frame(); assert.equal(planetSoftWaits(gpu), true); assert.equal(drawn, 0);  // and one frame more
frame(); assert.equal(planetSoftWaits(gpu), false); assert.equal(drawn, 1); assert.equal(frames.length, 0);
// A page that holds no stage; and one that knows many tiles, which the canvas would be slow with.
classes.clear(); const other = {soft:true}; assert.equal(planetSoftWaits(other), true); frame(); assert.equal(planetSoftWaits(other), true); frame(); assert.equal(planetSoftWaits(other), false);
state = {map:{tiles:Array(PLANET_SOFT_FEW)}}; assert.equal(planetSoftWaits({soft:true}), false); assert.equal(frames.length, 0);
""")

    def test_a_turning_globe_leaves_nothing_behind(self):
        self.check_js(r"""
const lines = () => ink(), gpu = world(256, lines), {map} = gpu;
let last;
for (let i = 0; i < 12; i++) {
  // Turned where it stands, zoomed where it stands, or somewhere else.
  const frame = [() => frameOf(60 + whole(80), i % 2 === 0), () => ({...last, basis:basis()}), () => ({...last, radius:last.radius * 1.2})][i % 3](); last = frame;
  map.soft.ids = []; planetSoftDraw(gpu, frame);
  const kept = map.soft.out.slice(), {image} = map.soft; assert.equal(image.width, gpu.width);
  map.soft.stage = null; planetSoftDraw(gpu, frame);
  assert.deepEqual(kept, map.soft.out);
}
""")

    def test_only_a_page_with_no_graphics_processor_draws_so(self):
        self.check_js(r"""
const PLANET_GPU_MAP = true, PLANET_GPU_MAX_PIXELS = 1e7, cv = {width:300, height:220}, area = {insertBefore() {}};
const planetGpuEarlyCanvas = () => null, planetGpuContextOptions = () => ({}), planetGpuSoftwareRenderer = () => software; let huge = false, software = false, asked = [];
var planetIsHuge = () => huge, planetGpuProgram = () => null;
const page = gl => { PLANET_GPU = null; asked = []; document.createElement = () => ({style:{}, setAttribute() {}, remove() {}, addEventListener() {}, getContext:kind => { asked.push(kind); return kind === "2d" ? {} : gl[kind] || null; }}); return createPlanetGpu(); };
assert.ok(page({}).soft); assert.ok(!asked.includes("webgl"), "it does not look for an older one first");
assert.equal(createPlanetGpu(), PLANET_GPU); syncPlanetGpuCanvas(); assert.deepEqual([PLANET_GPU.width, PLANET_GPU.height], [300, 220]);
software = true; assert.ok(page({webgl2:{getExtension() {}}}).soft, "nor is one the processor plays");
software = false; assert.equal(page({webgl2:{getExtension() {}}}), null); assert.ok(!PLANET_GPU.soft);
huge = true; page({}); assert.ok(!PLANET_GPU.soft, "a huge world has a path of its own");
""")

    def test_what_a_closer_view_is_drawn_from(self):
        self.check_js(r"""
let last = 0;
for (let radius = 60; radius < 1400; radius += 7) {
  const size = planetSoftFaceSize(radius), wanted = radius * Math.PI / 2 * PLANET_GPU_MAP_FACE_QUALITY;
  assert.ok(size >= last); last = size;
  if (wanted <= PLANET_SOFT_FACE_MAX) assert.equal(size, planetGpuMapFaceSize(radius));
  else assert.equal(size > PLANET_SOFT_FACE_MAX, wanted > PLANET_SOFT_FACE_MAX * PLANET_SOFT_STRETCH);
}
""")

    def test_the_page_draws_it_and_stands_aside_for_what_it_cannot(self):
        drawn = function("app.js", "drawPlanetGpuMap")
        self.assertNotIn("few tiles", drawn)  # however little of the globe is known
        self.assertLess(drawn.index("if (gpu.soft && planetSoftWaits(gpu))"), drawn.index("planetGpuMapResources(gpu)"))
        self.assertLess(drawn.index("if (near && gpu.soft)"), drawn.index("planetSoftDraw(gpu, frame)"))
        self.assertLess(drawn.index("planetSoftDraw(gpu, frame)"), drawn.index("gl.viewport("))
        self.assertIn("if (gpuMap && PLANET_GPU.soft) cx.putImageData(PLANET_GPU.map.soft.image, 0, 0);", function("app.js", "drawPlanetMap"))
        self.assertIn("!gpu || gpu.lost || gpu.soft", function("app.js", "drawPlanetGpuSurface"))
        self.assertIn("gpu.lost || gpu.soft ||", function("app.js", "planetGpuCanAnimate"))
        self.assertIn("gpu.lost || gpu.soft ||", function("app_setup.js", "planetGpuOverlayBegin"))
        self.assertIn("map.closeOn = far && !map.soft &&", function("app_setup.js", "planetGpuMapBakeLines"))
        self.assertIn("!PLANET_GPU.lost && !PLANET_GPU.soft &&", FILES["app.js"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
