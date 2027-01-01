#!/usr/bin/env python3
"""The globe's ground, painted in a worker beside the page.

A lean page has `web/assets/ground_bake_worker.js` paint what a turn changes of the
globe's ground and make the keys of its marks, with the painters of
`web/assets/ground_bake_shared.js` (`docs/VIEWER_SMOOTHNESS.md`, "The ground is painted
in a worker, beside the page"). The shipping scripts run in Node here:

1. The worker's painters draw what the page's own do, call for call, and its mark keys
   are the page's. Where the browser cuts a clip with hard edges, a fill cuts the cell.
2. A turn waits for its ground and is then drawn whole: until then it is neither on the
   page nor acknowledged. What comes too late is dropped, a worker that fails leaves the
   painting to the page, and a square that came round meanwhile is painted again.
3. Lean pages have it, others not, and nobody downloads it before it is of use.
4. A world's end and an oversized sheet give the worker's memory back.
"""

from __future__ import annotations

import hashlib
import json
import pathlib
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
ASSETS = ROOT / "web" / "assets"
APP = (ASSETS / "app.js").read_text(encoding="utf-8")
PALETTE = (ASSETS / "app_palette.js").read_text(encoding="utf-8")
LAUNCHES = (ASSETS / "app_launches.js").read_text(encoding="utf-8")
SETUP = (ASSETS / "app_setup.js").read_text(encoding="utf-8")
SHARED_PATH = ASSETS / "ground_bake_shared.js"
WORKER_PATH = ASSETS / "ground_bake_worker.js"
SERVER_RS = (ROOT / "src" / "server.rs").read_text(encoding="utf-8")
SERVER_FILES_RS = (ROOT / "src" / "server" / "files.rs").read_text(encoding="utf-8")
INDEX_HTML = (ROOT / "web" / "index.html").read_text(encoding="utf-8")

NODE = shutil.which("node")


def between(source: str, start: str, end: str) -> str:
    begin = source.index(start)
    return source[begin:source.index(end, begin)]


def function_src(source: str, name: str) -> str:
    return between(source, f"function {name}(", "\n}\n") + "\n}\n"


def run_node(script: str) -> str:
    done = subprocess.run(
        [NODE, "-"],
        input=script,
        text=True,
        encoding="utf-8",
        capture_output=True,
        timeout=60,
    )
    if done.returncode != 0:
        raise AssertionError(f"node exited {done.returncode}:\n{done.stderr[-4000:]}\n{done.stdout[-1500:]}")
    return done.stdout


# Recording 2D context that logs every state change and draw operation with
# rounded numeric arguments so exact draw-call parity is asserted cleanly.
RECORDER_JS = r"""
function roundNum(v) {
  if (typeof v === "number") return Number.isFinite(v) ? Math.round(v * 1e6) / 1e6 : String(v);
  if (Array.isArray(v)) return v.map(roundNum);
  return v;
}
let smoothClips = true;
function makeRecordingContext(log) {
  let state = {
    fillStyle: "#000", strokeStyle: "#000", globalAlpha: 1,
    lineWidth: 1, lineCap: "butt", lineJoin: "miter",
  };
  const stack = [];
  const rec = (op, ...args) => log.push([op, ...args.map(roundNum)]);
  const ctx = {
    get fillStyle() { return state.fillStyle; },
    set fillStyle(v) { state.fillStyle = v; rec("fillStyle", typeof v === "object" && v && v._grad ? v._grad : v); },
    get strokeStyle() { return state.strokeStyle; },
    set strokeStyle(v) { state.strokeStyle = v; rec("strokeStyle", v); },
    get globalAlpha() { return state.globalAlpha; },
    set globalAlpha(v) { state.globalAlpha = v; rec("globalAlpha", v); },
    get lineWidth() { return state.lineWidth; },
    set lineWidth(v) { state.lineWidth = v; rec("lineWidth", v); },
    get lineCap() { return state.lineCap; },
    set lineCap(v) { state.lineCap = v; rec("lineCap", v); },
    get lineJoin() { return state.lineJoin; },
    set lineJoin(v) { state.lineJoin = v; rec("lineJoin", v); },
    save() { stack.push({...state}); rec("save"); },
    restore() { if (stack.length) state = stack.pop(); rec("restore"); },
    getTransform() { return {a: 2, b: 0, c: 0, d: 2, e: 7, f: 9}; },
    // What a clip leaves of a filled square: a smooth edge, or none.
    getImageData(x, y, w, h) {
      const data = new Uint8ClampedArray(4 * w * h);
      data[3] = smoothClips ? 128 : 255;
      return {data};
    },
    beginPath() { rec("beginPath"); },
    closePath() { rec("closePath"); },
    moveTo(x, y) { rec("moveTo", x, y); },
    lineTo(x, y) { rec("lineTo", x, y); },
    bezierCurveTo(a, b, c, d, e, f) { rec("bezierCurveTo", a, b, c, d, e, f); },
    quadraticCurveTo(a, b, c, d) { rec("quadraticCurveTo", a, b, c, d); },
    arc(x, y, r, s, e) { rec("arc", x, y, r, s, e); },
    rect(x, y, w, h) { rec("rect", x, y, w, h); },
    clip() { rec("clip"); },
    fill() { rec("fill"); },
    stroke() { rec("stroke"); },
    clearRect(x, y, w, h) { rec("clearRect", x, y, w, h); },
    fillRect(x, y, w, h) { rec("fillRect", x, y, w, h); },
    translate(x, y) { rec("translate", x, y); },
    scale(x, y) { rec("scale", x, y); },
    rotate(a) { rec("rotate", a); },
    setTransform(a, b, c, d, e, f) { rec("setTransform", a, b, c, d, e, f); },
    drawImage(img, x, y, w, h, ...rest) {
      rec("drawImage", img && img._tag ? img._tag : "sprite", x, y, w, h, ...rest);
    },
    createRadialGradient(x0, y0, r0, x1, y1, r1) {
      const stops = [];
      return {
        _grad: {type: "radial", x0, y0, r0, x1, y1, r1, stops},
        addColorStop(o, c) { stops.push([o, c]); },
      };
    },
  };
  return ctx;
}
"""


@unittest.skipUnless(NODE, "needs node to run viewer scripts")
class WorkerBakeParityTests(unittest.TestCase):
    def test_pure_shared_and_worker_match_main_thread_draw_calls_across_all_layers_and_turns(self):
        # Extract the REAL main-thread ground painters from the shipping scripts.
        main_painters = "\n".join([
            between(PALETTE, "const S = 36", "\n") + "\n",
            between(PALETTE, "const COASTLINE_INK =", "function tileGroundColor("),
            between(PALETTE, "const isWater =", "// Every natural wonder"),
            between(PALETTE, "const VOLCANO_FEATURES =", "// The ground painters"),
            between(PALETTE, "function iceSheetGeometry(", "const FLAT_ICE_SHEET_CACHE"),
            between(APP, "const MAP_CIV_HIERARCHY =", "const EDGE_CORNERS ="),
            function_src(APP, "hash2"),
            function_src(APP, "roadProminence"),
            between(APP, "function planetGpuMapFaceCoords(", "function planetGpuMapGeometry("),
            between(APP, "function planetGpuMapFaceGeometry(", "function planetGpuMapFaceSize("),
            between(APP, "const PLANET_GPU_MAP_INK_REACH =", "function planetGpuMapSettling("),
            function_src(APP, "planetPath"),
            function_src(APP, "appendPlanetPaintPath"),
            function_src(APP, "planetCellInradius"),
            between(APP, "const PLANET_LANE_TILE =", "// The globe has pentagons"),
            "const SKY_MARKERS = 58;\nconst YS = 0.92;\n",
            between(APP, "function drawPlanetGroundWash(", "function buildPlanetNaturalWonderPlacements("),
            function_src(SETUP, "planetGroupsInOrder"),
            function_src(SETUP, "planetGpuMapJoinRect"),
            between(LAUNCHES, "let falloutHeld =", "function newFallout("),
            between(LAUNCHES, "function falloutStrength(", "function drawFlatFallout("),
            between(LAUNCHES, "function drawPlanetFallout(", "// The radiation sign"),
        ])

        test_script = f"""
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const shared = require({json.dumps(str(SHARED_PATH))});
const workerSource = fs.readFileSync({json.dumps(str(WORKER_PATH))}, "utf8");
{RECORDER_JS}

// ---- Main-thread globals used by the shipping app.js painters ----
const key = pos => pos[0] + "," + pos[1];
let state = {{turn: 42, players: []}};
let TMAP = new Map();
let RULES = null;
let mapLens = "terrain";
let cam = {{scale: 0.72}};
let PLANET = null;
let cx = null;
const PALETTE = {{
  0: {{col: "#c0392b", lanes: ["#5c1610", "#f5b7b1"], cs: false}},
  1: {{col: "#2980b9", lanes: ["#154360", "#aed6f1"], cs: false}},
  2: {{col: "#1e8449", lanes: ["#0e3b20", "#82e0aa"], cs: true}},
}};
const pcol = id => PALETTE[id].col;
const jerseyLanes = id => PALETTE[id].lanes;
const ownerIsCityState = id => Boolean(PALETTE[id] && PALETTE[id].cs);
const document = {{
  createElement(tag) {{
    assert.equal(tag, "canvas");
    const spriteLog = [];
    return {{width: 0, height: 0, _tag: "fallout-glow", getContext: () => makeRecordingContext(spriteLog)}};
  }},
}};

{main_painters}

// Build a synthetic spherical mesh on cube face 0 (+X) with both hexagons and a pentagon,
// covering all 10 ground layers: volcanic soil, ice, wash (major + city-state), survey grid,
// roads (connected + isolated), coastlines, frontiers (major + CS + mitres), cliffs, rivers, fallout.
function norm3(x, y, z) {{
  const l = Math.hypot(x, y, z) || 1;
  return [x / l, y / l, z / l];
}}
const cornerList = [];
const cornerIndex = new Map();
function addCorner(x, y, z) {{
  const [nx, ny, nz] = norm3(x, y, z);
  const k = nx.toFixed(6) + "," + ny.toFixed(6) + "," + nz.toFixed(6);
  if (cornerIndex.has(k)) return cornerIndex.get(k);
  const id = cornerList.length / 3;
  cornerList.push(nx, ny, nz);
  cornerIndex.set(k, id);
  return id;
}}

// 3x3 cluster of cells on face 0 (+X), where cell (1,1) is a pentagon-like 5-gon and others 6-gons.
const gridCells = [];
const radiusStep = 0.085;
for (let r = 0; r < 3; r++) {{
  for (let q = 0; q < 3; q++) {{
    const s = (q - 1) * radiusStep * 1.8;
    const t = (r - 1) * radiusStep * 1.8;
    const center = norm3(1, -t, -s);
    const sides = (q === 1 && r === 1) ? 5 : 6;
    const ids = [];
    for (let k = 0; k < sides; k++) {{
      const ang = (Math.PI * 2 * k) / sides + 0.15;
      const cs = s + Math.cos(ang) * radiusStep * 0.85;
      const ct = t + Math.sin(ang) * radiusStep * 0.85;
      ids.push(addCorner(1, -ct, -cs));
    }}
    const nbrs = [];
    for (let k = 0; k < sides; k++) {{
      const nq = (q + (k === 0 ? 1 : k === 3 ? -1 : 0) + 3) % 3;
      const nr = (r + (k === 1 ? 1 : k === 4 ? -1 : 0) + 3) % 3;
      nbrs.push(nq + "," + nr);
    }}
    gridCells.push({{pos: [q, r], center, ids, nbrs}});
  }}
}}

const corners = new Float64Array(cornerList);
const trueArea = new Float64Array(gridCells.length).fill(0.009);
const trueInradius = new Float64Array(gridCells.length).fill(0.055);
const cellKeys = gridCells.map(c => key(c.pos));
const faceCells = [gridCells.map((_, i) => i), [], [], [], [], []];
PLANET = {{corners}};
const map = {{
  cells: gridCells,
  cellKeys,
  cellIndex: new Map(cellKeys.map((k, i) => [k, i])),
  trueArea,
  trueInradius,
  faceCells,
}};

function makeTiles(turn) {{
  return [
    {{pos: [0, 0], terrain: "grassland", feature: "volcanic_soil", owner: 0, road: 2, river_edges: [true, false, false, false, false, false], cliff_edges: null, fallout_until: turn + 8}},
    {{pos: [1, 0], terrain: "plains",    feature: "volcano",       owner: 0, road: 1, river_edges: [false, false, false, true, false, false], cliff_edges: null, fallout_until: turn + 5}},
    {{pos: [2, 0], terrain: "coast",     feature: "ice",           owner: null, road: 0, river_edges: null, cliff_edges: null, fallout_until: 0}},
    {{pos: [0, 1], terrain: "desert",    feature: null,            owner: 1, road: 0, river_edges: null, cliff_edges: [false, true, false, false, false, false], fallout_until: 0}},
    {{pos: [1, 1], terrain: "grassland", feature: null,            owner: 1, road: 3, river_edges: [false, true, false, false, false], cliff_edges: null, fallout_until: turn + 4}},
    {{pos: [2, 1], terrain: "ocean",     feature: "ice",           owner: null, road: 0, river_edges: null, cliff_edges: null, fallout_until: 0}},
    {{pos: [0, 2], terrain: "tundra",    feature: "volcanic_soil", owner: 2, road: 1, river_edges: null, cliff_edges: null, fallout_until: 0}},
    {{pos: [1, 2], terrain: "coast",     feature: null,            owner: 2, road: 0, river_edges: null, cliff_edges: null, fallout_until: 0}},
    {{pos: [2, 2], terrain: "snow",      feature: null,            owner: 0, road: 0, river_edges: null, cliff_edges: [true, false, false, false, false, false], fallout_until: 0}},
  ];
}}

// ---- Test 1: Direct parity between app.js planetGpuMapPaintGround and ground_bake_shared.js ----
const bake = {{radius: 420}};
const geometry = planetGpuMapFaceGeometry(map, bake, 0);
const scenarios = [
  {{name: "detail-spectator-terrain", scale: 0.72, radius: 420, spectator: true,  visible: null, lens: "terrain", held: []}},
  {{name: "detail-fog-empire",        scale: 0.72, radius: 420, spectator: false, visible: new Set(["0,0", "1,1", "0,2", "2,0"]), lens: "empire", held: ["1,0"]}},
  {{name: "detail-cutoff",            scale: 0.30, radius: 180, spectator: true,  visible: null, lens: "terrain", held: []}},
  {{name: "survey-no-detail",         scale: 0.20, radius: 120, spectator: true,  visible: null, lens: "terrain", held: []}},
  {{name: "far-below-sky-markers",    scale: 0.15, radius: 40,  spectator: true,  visible: null, lens: "terrain", held: []}},
  {{name: "tiny-ice-tiles",           scale: 0.03, radius: 18,  spectator: true,  visible: null, lens: "terrain", held: []}},
];

for (const sc of scenarios) {{
  const tiles = makeTiles(42);
  state = {{turn: 42, map: {{tiles}}}};
  TMAP = new Map(tiles.map(t => [key(t.pos), t]));
  mapLens = sc.lens;
  falloutHeld = new Set(sc.held);
  const face = planetGpuMapFaceGeometry(map, {{radius: sc.radius}}, 0);
  const entries = planetGpuMapFaceEntries(map, face, null);

  // Arm A: Main-thread app.js painter (mutating cx)
  const mainLog = [];
  const mainCtx = makeRecordingContext(mainLog);
  cx = mainCtx;
  planetGpuMapPaintGround(entries, {{scale: sc.scale, radius: sc.radius, visible: sc.visible, spectator: sc.spectator}});

  // Arm B: Shared pure painter (must NOT touch global cx!)
  const sharedLog = [];
  const sharedCtx = makeRecordingContext(sharedLog);
  const sentinelCx = {{sentinel: true}};
  cx = sentinelCx;
  const glowTag = {{width: 64, height: 64, _tag: "fallout-glow"}};
  shared.paintGround(sharedCtx, entries, {{
    tmap: TMAP,
    visible: sc.visible,
    spectator: sc.spectator,
    scale: sc.scale,
    radius: sc.radius,
    turn: state.turn,
    empireLens: sc.lens === "empire",
    roadProminence: roadProminence(cam.scale),
    falloutHeld: falloutHeld.size ? falloutHeld : null,
    getPlayerColor: pcol,
    getJerseyLanes: jerseyLanes,
    isCityState: ownerIsCityState,
    getFalloutGlow: () => glowTag,
  }});
  assert.equal(cx, sentinelCx, "pure shared painter must never touch global cx");
  assert.ok(mainLog.some(([op, colour]) => op === "fillStyle" && colour === "#e2f0f4"),
            `${{sc.name}} must still paint the ice`);
  assert.ok(mainLog.length > 0, `${{sc.name}} should emit canvas draw calls`);
  assert.deepEqual(sharedLog, mainLog, `draw-call parity mismatch in scenario ${{sc.name}}`);
}}

// ---- Test 2: Dedicated Worker multi-turn dirty-patch parity ----
let workerLogs = [];
const createdCanvases = [];
class MockOffscreenCanvas {{
  constructor(w, h) {{
    this.width = w; this.height = h;
    this._log = [];
    this._ctx = makeRecordingContext(this._log);
    this._tag = w === 64 && h === 64 ? "fallout-glow" : w === 8 ? "cutout" : "sheet";
    createdCanvases.push(this);
  }}
  getContext(kind) {{ assert.equal(kind, "2d"); return this._ctx; }}
  transferToImageBitmap() {{
    const ops = this._log.splice(0);
    workerLogs.push(ops);
    return {{width: this.width, height: this.height, ops, closed: false, close() {{ this.closed = true; }}}};
  }}
}}

const workerOutbox = [];
const workerScope = {{
  OffscreenCanvas: MockOffscreenCanvas,
  CIVVIS_GROUND_BAKE: shared,
  postMessage(msg, transfer) {{ workerOutbox.push({{msg, transfer}}); }},
  close() {{ workerScope._closed = true; }},
}};
workerScope.self = workerScope;
workerScope.globalThis = workerScope;
vm.runInNewContext(workerSource, workerScope);

workerScope.onmessage({{data: {{type: "init", sharedUrl: null}}}});
assert.equal(workerOutbox.pop().msg.type, "ready");

const initialTiles = makeTiles(10);
workerScope.onmessage({{
  data: {{
    type: "initWorld",
    worldGen: 1,
    seed: 777,
    cells: gridCells,
    corners,
    cellKeys,
    trueArea,
    trueInradius,
    faceCells,
    tiles: initialTiles.map(shared.slimTile),
    volcanoFeatures: [],
  }},
}});
assert.equal(workerOutbox.pop().msg.type, "worldReady");

const size = 512, k = 2 * size / (Math.PI * 420);
const patchRects = [
  {{face: 0, rect: {{x0: 140, y0: 140, x1: 280, y1: 260}}}},
  {{face: 0, rect: {{x0: 290, y0: 260, x1: 400, y1: 370}}}},
];

let curTiles = initialTiles;
for (let step = 0; step < 4; step++) {{
  const turn = 11 + step;
  const nextTiles = curTiles.map(t => ({{...t}}));
  const delta = [];
  if (step === 0) {{ nextTiles[3].owner = 0; delta.push(["0,1", shared.slimTile(nextTiles[3])]); }}
  if (step === 1) {{ nextTiles[3].road = 2;  delta.push(["0,1", shared.slimTile(nextTiles[3])]); }}
  if (step === 2) {{ nextTiles[8].feature = "volcanic_soil"; nextTiles[8].fallout_until = turn + 6; delta.push(["2,2", shared.slimTile(nextTiles[8])]); }}
  if (step === 3) {{ nextTiles[0].owner = 2; delta.push(["0,0", shared.slimTile(nextTiles[0])]); }}
  curTiles = nextTiles;

  state = {{turn, map: {{tiles: curTiles}}}};
  TMAP = new Map(curTiles.map(t => [key(t.pos), t]));
  mapLens = step === 2 ? "empire" : "terrain";
  falloutHeld = new Set(step === 2 ? ["0,0"] : []);
  const spectator = step !== 1;
  const visible = spectator ? null : new Set(["0,0", "1,0", "1,1", "0,1", "2,0"]);

  // Main thread paints the exact same patch list onto its sheet via planetGpuMapPaintPatches.
  const mainSheetLog = [];
  const mainSheetCtx = makeRecordingContext(mainSheetLog);
  const mainSheetCanvas = {{width: 512, height: 512}};
  const mockGl = {{
    TEXTURE_2D: 1, TEXTURE_CUBE_MAP_POSITIVE_X: 10, RGBA: 2, UNSIGNED_BYTE: 3,
    UNPACK_SKIP_PIXELS: 4, UNPACK_SKIP_ROWS: 5,
    pixelStorei() {{}}, texSubImage2D() {{}},
  }};
  const mainMap = {{...map, patchCanvas: mainSheetCanvas, patchContext: mainSheetCtx, readOut: false}};
  const mainPatches = patchRects.map(p => ({{face: p.face, geometry, rect: p.rect}}));
  cx = {{}};
  planetGpuMapPaintPatches(mockGl, mainMap, mainPatches, size, k, {{scale: 0.72, radius: 420, visible, spectator}});

  // Worker paints the exact same dirty tile delta + patch rects onto OffscreenCanvas.
  workerScope.onmessage({{
    data: {{
      type: "bakePatches",
      worldGen: 1,
      bakeSeq: step + 1,
      turn,
      seed: 777,
      tileDelta: delta,
      fullTiles: null,
      palette: PALETTE,
      env: {{
        scale: 0.72,
        radius: 420,
        turn,
        spectator,
        visible: spectator ? null : [...visible],
        empireLens: mapLens === "empire",
        roadProminence: roadProminence(cam.scale),
        falloutHeld: falloutHeld.size ? [...falloutHeld] : null,
      }},
      size,
      k,
      whole: false,
      patches: patchRects,
    }},
  }});
  const reply = workerOutbox.pop();
  assert.equal(reply.msg.type, "baked");
  assert.equal(reply.msg.worldGen, 1);
  assert.equal(reply.msg.bakeSeq, step + 1);
  assert.equal(reply.transfer.length, 1, "ImageBitmap must be transferred");
  assert.equal(reply.msg.bitmaps[0], reply.transfer[0]);
  assert.deepEqual(reply.msg.bitmaps[0].ops, mainSheetLog, `turn ${{turn}} worker OffscreenCanvas draw ops must match main-thread sheet identically`);
}}

// ---- Test 3: World-end reset releases OffscreenCanvas memory cleanly ----
const mainSheet = createdCanvases.find(c => c._tag === "sheet");
assert.ok(mainSheet && mainSheet.width >= 512);
workerScope.onmessage({{data: {{type: "resetWorld", worldGen: 2}}}});
const resetMsg = workerOutbox.pop().msg;
assert.equal(resetMsg.type, "worldReset");
assert.equal(resetMsg.memoryReleased, true);
assert.equal(mainSheet.width, 1, "resetWorld must shrink sheet canvas width to 1");
assert.equal(mainSheet.height, 1, "resetWorld must shrink sheet canvas height to 1");

// Oversized patch sheet shrinks back to 512px steady state after transfer.
workerScope.onmessage({{
  data: {{
    type: "initWorld", worldGen: 2, seed: 888, cells: gridCells, corners, cellKeys,
    trueArea, trueInradius, faceCells, tiles: initialTiles.map(shared.slimTile), volcanoFeatures: [],
  }},
}});
workerOutbox.pop();
workerScope.onmessage({{
  data: {{
    type: "bakePatches", worldGen: 2, bakeSeq: 1, turn: 1, seed: 888, tileDelta: null, fullTiles: null,
    palette: PALETTE,
    env: {{scale: 0.72, radius: 420, turn: 1, spectator: true, visible: null, empireLens: false, roadProminence: 1, falloutHeld: null}},
    size: 1024, k: 2 * 1024 / (Math.PI * 420), whole: false,
    patches: [{{face: 0, rect: {{x0: 0, y0: 0, x1: 768, y1: 768}}}}],
  }},
}});
const bigReply = workerOutbox.pop().msg;
assert.equal(bigReply.type, "baked");
const latestSheet = createdCanvases.filter(c => c._tag === "sheet").at(-1);
assert.equal(latestSheet.width, 512, "oversized sheet must shrink back to 512px steady state");
assert.equal(latestSheet.height, 512, "oversized sheet must shrink back to 512px steady state");
// ---- Test 4: a browser that cuts a clip with hard edges on a worker's canvas ----
const soilOn = cutout => {{
  const log = [], tiles = makeTiles(42);
  TMAP = new Map(tiles.map(t => [key(t.pos), t]));
  shared.drawPlanetStrategicVolcanicSoil(makeRecordingContext(log), planetGpuMapFaceEntries(map, geometry, null),
    {{tmap: TMAP, visible: null, spectator: true, cutout}});
  return log;
}};
smoothClips = false;
assert.equal(shared.clipsHaveHardEdges(new MockOffscreenCanvas(8, 8)), true);
smoothClips = true;
assert.equal(shared.clipsHaveHardEdges(new MockOffscreenCanvas(8, 8)), false);
const clipped = soilOn(null), cutout = new MockOffscreenCanvas(8, 8), cut = soilOn(cutout);
assert.equal(clipped.filter(([op]) => op === "clip").length, 2, "a cell of soil is clipped to its own ground");
assert.deepEqual(cut.map(([op]) => op), ["save", "setTransform", "drawImage", "restore", "save", "setTransform", "drawImage", "restore"]);
assert.equal(cutout._log.filter(([op]) => op === "clip").length, 0);
const inks = log => log.filter(([op]) => ["bezierCurveTo", "arc", "stroke", "rotate"].includes(op));
assert.deepEqual(inks(cutout._log), inks(clipped), "it is the same soil");
assert.equal(cutout._ctx.globalCompositeOperation, "destination-in", "and a fill cuts it");
for (const [op, ...at] of cut) if (op === "drawImage")
  assert.ok(at.slice(1).every(Number.isInteger), "whole pixels: what is copied stays sharp");
console.log("PARITY_OK");
"""
        self.assertEqual(run_node(test_script).strip(), "PARITY_OK")

    def test_shared_mark_constants_match_app_and_palette(self):
        script = f"""
const assert = require("node:assert/strict");
const shared = require({json.dumps(str(SHARED_PATH))});
{between(PALETTE, "const NATURAL_WONDER_ART =", "function isNaturalWonder(")}
{between(PALETTE, "const VOLCANO_FEATURES =", "function isVolcano(")}
{between(PALETTE, "const PLANET_GPU_CLOSE_SLOT =", "const PLANET_GPU_MAP_GROUND_FS =")}
{between(APP, "const ARTIFACT_RESOURCES =", "\n")}
{between(APP, "const DISTRICT_FAMILY =", "const districtColor =")}
{between(APP, "const PLANET_GPU_MARK_UNREAD =", "function planetGpuMapMarkFields(")}

assert.deepEqual([...shared.DEFAULT_NATURAL_WONDERS].sort(), Object.keys(NATURAL_WONDER_ART).sort());
assert.deepEqual([...shared.DEFAULT_VOLCANO_FEATURES].sort(), [...VOLCANO_FEATURES].sort());
assert.deepEqual([...shared.ARTIFACT_RESOURCES].sort(), [...ARTIFACT_RESOURCES].sort());
assert.deepEqual(shared.DISTRICT_FAMILY, DISTRICT_FAMILY);
assert.deepEqual([...shared.PLANET_GPU_MARK_UNREAD].sort(), [...PLANET_GPU_MARK_UNREAD].sort());
assert.deepEqual([...shared.PLANET_GPU_MARK_DISASTERS].sort(), [...PLANET_GPU_MARK_DISASTERS].sort());
assert.equal(shared.PLANET_GPU_CLOSE_SLOT, PLANET_GPU_CLOSE_SLOT);
assert.equal(shared.PLANET_GPU_CLOSE_GUTTER, PLANET_GPU_CLOSE_GUTTER);
assert.equal(shared.PLANET_GPU_CLOSE_PITCH, PLANET_GPU_CLOSE_PITCH);
console.log("CONSTANTS_OK");
"""
        self.assertEqual(run_node(script).strip(), "CONSTANTS_OK")

    def test_stage2_worker_mark_keys_match_main_thread_identically(self):
        main_mark_src = "\n".join([
            between(PALETTE, "const S = 36", "\n") + "\n",
            "const YS = 0.92;\n",
            between(PALETTE, "function withGaps(", "function sightMoved("),
            between(PALETTE, "const NATURAL_WONDER_ART =", "const VOLCANO_FEATURES ="),
            function_src(APP, "hash2"),
            function_src(SETUP, "farmLot"),
            between(APP, "const ARTIFACT_RESOURCES =", "\n") + "\n",
            between(APP, "const DISTRICT_FAMILY =", "const districtColor ="),
            between(APP, "function districtIconPositions(", "// A district's completed buildings"),
            function_src(APP, "resourceIsImproved"),
            function_src(APP, "hillSeatsLow"),
            between(APP, "function shouldDrawResourceBadges()", "// Flat-map wrapping"),
            between(APP, "const PLANET_GPU_MARK_UNREAD =", "function planetGpuMapPaintMark("),
        ])
        script = f"""
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const shared = require({json.dumps(str(SHARED_PATH))});
const workerSource = fs.readFileSync({json.dumps(str(WORKER_PATH))}, "utf8");

const key = pos => pos[0] + "," + pos[1];
let state = null;
let RULES = {{
  features: {{}},
  buildings: {{
    library: {{district: "campus", cost: 90}},
    university: {{district: "campus", cost: 250}},
    shrine: {{district: "holy_site", cost: 70}},
    monument: {{district: "city_center", cost: 60}},
  }},
}};
let SHOW_RESOURCES = true;
let SHOW_ARTIFACT_SITES = false;
let mapLens = "terrain";
let falloutHeld = new Set();
const districtLensDistrict = () => null;

{main_mark_src}

class MockOffscreenCanvas {{
  constructor(w, h) {{ this.width = w; this.height = h; }}
  getContext() {{ return {{setTransform(){{}}, clearRect(){{}}, save(){{}}, restore(){{}}}}; }}
  transferToImageBitmap() {{ return {{width: this.width, height: this.height, close(){{}}}}; }}
}}

const outbox = [];
const scope = {{
  OffscreenCanvas: MockOffscreenCanvas,
  CIVVIS_GROUND_BAKE: shared,
  postMessage(msg, transfer) {{ outbox.push({{msg, transfer}}); }},
}};
scope.self = scope; scope.globalThis = scope;
vm.runInNewContext(workerSource, scope);
scope.onmessage({{data: {{type: "init", sharedUrl: null}}}});
assert.equal(outbox.pop().msg.type, "ready");

function makeTile(pos, overrides = {{}}) {{
  // Realistic TileDoc property order including heavy unread fields.
  return {{
    adjacency: [{{bonus: 2}}],
    appeal: 3,
    cliff_edges: [false, false, false, false, false, false],
    coastal_lowland: 0,
    continent: 1,
    disaster_yields: {{faith: 0, food: 0, production: 0}},
    district: null,
    district_yields: null,
    drought: false,
    fallout_until: 0,
    feature: null,
    flooded: false,
    hills: false,
    improvement: null,
    owner: null,
    owner_city: null,
    owner_city_name: null,
    pillaged: false,
    planned_district: null,
    pos,
    resource: null,
    river: false,
    river_edges: [false, false, false, false, false, false],
    road: 0,
    storm: null,
    submerged: false,
    terrain: "grassland",
    tourism: 0,
    wonder: null,
    yields: {{food: 2, production: 1}},
    ...overrides,
  }};
}}

let tiles = [
  makeTile([0, 0], {{terrain: "mountain"}}),
  makeTile([1, 0], {{hills: true, owner: 0, improvement: "farm"}}),
  makeTile([2, 0], {{hills: true, owner: 0, district: "campus"}}),
  makeTile([3, 0], {{feature: "forest", resource: "iron", improvement: "mine", owner: 1}}),
  makeTile([4, 0], {{feature: "ice", terrain: "coast"}}),
  makeTile([5, 0], {{feature: "great_barrier_reef", terrain: "coast"}}),
  makeTile([6, 0], {{resource: "antiquity_site", owner: 0}}),
  makeTile([7, 0], {{terrain: "plains", fallout_until: 14}}),
  makeTile([8, 0], {{terrain: "desert"}}),
  makeTile([9, 0], {{hills: true, owner: 1, wonder: "pyramids"}}),
  makeTile([10, 0], {{feature: "custom_wonder", terrain: "plains"}}),
];

function extractBuildingSpecs(rules) {{
  const out = {{}};
  for (const [id, b] of Object.entries(rules.buildings || {{}})) {{
    if (b && b.district && b.district !== "city_center") out[id] = {{district: b.district, cost: b.cost || 0}};
  }}
  return out;
}}

scope.onmessage({{
  data: {{
    type: "initWorld",
    worldGen: 1,
    seed: 909,
    cells: [],
    corners: new Float64Array(0),
    cellKeys: [],
    trueArea: new Float64Array(0),
    trueInradius: new Float64Array(0),
    faceCells: [[], [], [], [], [], []],
    tiles: tiles.map(shared.slimTile),
    volcanoFeatures: [],
    naturalWonderFeatures: [],
    buildingSpecs: extractBuildingSpecs(RULES),
    rulesVersion: 1,
  }},
}});
assert.equal(outbox.pop().msg.type, "worldReady");

let prevMainKeys = null;
let workerApplied = null;
let lastEpoch = 0;

function applyWorkerMarkResult(mr, curTiles) {{
  if (mr.mode === "full") {{
    const byIndex = new Array(curTiles.length).fill(null);
    const wanted = [];
    for (const [idx, tileKey, markKey] of mr.entries) {{
      const item = {{tileKey, markKey}};
      byIndex[idx] = item;
      wanted.push(item);
    }}
    workerApplied = {{
      byIndex,
      wanted,
      looks: mr.looks,
      campSet: new Set(mr.campKeys),
      cityTiles: new Set(mr.cityKeys),
      disasters: new Map(mr.disasterEntries),
      districtBuildings: new Map(mr.districtBuildingEntries),
      falloutIndices: new Set(mr.falloutIndices),
    }};
  }} else {{
    assert.equal(mr.mode, "delta");
    const byIndex = workerApplied.byIndex;
    for (const [idx, tileKey, markKey] of mr.changes) {{
      byIndex[idx] = markKey === null ? null : {{tileKey, markKey}};
    }}
    if (mr.campKeys) workerApplied.campSet = new Set(mr.campKeys);
    if (mr.cityKeys) workerApplied.cityTiles = new Set(mr.cityKeys);
    if (mr.disasterEntries) workerApplied.disasters = new Map(mr.disasterEntries);
    if (mr.districtBuildingEntries) workerApplied.districtBuildings = new Map(mr.districtBuildingEntries);
    for (const idx of mr.falloutAdded || []) workerApplied.falloutIndices.add(idx);
    for (const idx of mr.falloutRemoved || []) workerApplied.falloutIndices.delete(idx);
    workerApplied.wanted = byIndex.filter(Boolean);
    workerApplied.looks = mr.looks;
  }}
  lastEpoch = mr.markEpoch;
}}

function verifyTurn(stepName, nextTiles, opts) {{
  const turn = opts.turn;
  const camps = opts.camps || [];
  const cities = opts.cities || [];
  const active_disasters = opts.active_disasters || [];
  SHOW_RESOURCES = opts.showResources !== undefined ? opts.showResources : true;
  SHOW_ARTIFACT_SITES = opts.showArtifacts !== undefined ? opts.showArtifacts : false;
  falloutHeld = new Set(opts.held || []);
  const about = `909|${{SHOW_RESOURCES}}|symbol_word|${{SHOW_ARTIFACT_SITES}}|${{shouldDrawResourceBadges()}}|true|`;

  state = {{turn, seed: 909, camps, cities, active_disasters, map: {{tiles: nextTiles}}}};
  const mainKeys = planetGpuMapMarkKeys({{visible: null, spectator: true}}, opts.resetMain ? null : prevMainKeys);
  prevMainKeys = mainKeys;

  const msg = {{
    type: "bakePatches",
    worldGen: 1,
    bakeSeq: opts.seq,
    turn,
    seed: 909,
    tileDelta: opts.tileDelta ?? null,
    tilesAdded: opts.tilesAdded ?? null,
    fullTiles: opts.fullTiles ?? null,
    rulesUpdate: opts.rulesUpdate ?? null,
    palette: {{}},
    env: {{scale: 0.72, radius: 400, turn, spectator: true, visible: null, empireLens: false, roadProminence: 1, falloutHeld: falloutHeld.size ? [...falloutHeld] : null}},
    size: 512,
    k: 1,
    whole: false,
    patches: [],
    markRequest: {{
      about,
      incremental: Boolean(opts.expectDelta),
      prevMarkEpoch: opts.expectDelta ? lastEpoch : 0,
      showResourceBadges: shouldDrawResourceBadges(),
      showArtifactSites: SHOW_ARTIFACT_SITES,
      camps,
      cities: cities.map(c => ({{pos: c.pos, districts: c.districts || null, buildings: c.buildings || null, pillaged_buildings: c.pillaged_buildings || null}})),
      activeDisasters: active_disasters.filter(e => shared.PLANET_GPU_MARK_DISASTERS.has(e.kind)),
    }},
  }};
  scope.onmessage({{data: msg}});
  const reply = outbox.pop().msg;
  assert.equal(reply.type, "baked", stepName);
  assert.ok(reply.markResult, `${{stepName}} must include markResult`);
  if (opts.expectMode) assert.equal(reply.markResult.mode, opts.expectMode, `${{stepName}} expected mode`);
  if (opts.expectUnchangedContext) {{
    assert.equal(reply.markResult.campKeys, null, `${{stepName}} unchanged camps should omit array`);
    assert.equal(reply.markResult.cityKeys, null, `${{stepName}} unchanged cities should omit array`);
    assert.equal(reply.markResult.disasterEntries, null, `${{stepName}} unchanged disasters should omit entries`);
    assert.equal(reply.markResult.districtBuildingEntries, null, `${{stepName}} unchanged buildings should omit entries`);
  }}
  applyWorkerMarkResult(reply.markResult, nextTiles);

  const mainPairs = mainKeys.wanted.map(x => [x.tileKey, x.markKey]);
  const workerPairs = workerApplied.wanted.map(x => [x.tileKey, x.markKey]);
  assert.deepEqual(workerPairs, mainPairs, `${{stepName}}: markKey parity mismatch`);
  assert.equal(workerApplied.looks, new Set(mainPairs.map(([, k]) => k)).size, `${{stepName}}: looks count mismatch`);
  assert.deepEqual([...workerApplied.campSet].sort(), [...mainKeys.context.campSet].sort(), `${{stepName}}: campSet`);
  assert.deepEqual([...workerApplied.cityTiles].sort(), [...mainKeys.context.cityTiles].sort(), `${{stepName}}: cityTiles`);
  assert.deepEqual([...workerApplied.disasters.entries()].sort(), [...mainKeys.disasters.entries()].sort(), `${{stepName}}: disasters`);
  assert.deepEqual([...workerApplied.districtBuildings.entries()].sort(), [...mainKeys.context.districtBuildings.entries()].sort(), `${{stepName}}: districtBuildings`);
  assert.deepEqual([...workerApplied.falloutIndices].sort((a, b) => a - b), [...mainKeys.falloutIndices].sort((a, b) => a - b), `${{stepName}}: falloutIndices`);
}}

// Turn 10: initial full pass with city, district buildings, camp, and blizzard + ignored flood.
const citiesT10 = [
  {{pos: [1, 0], districts: {{campus: [2, 0]}}, buildings: ["university", "library", "monument"], pillaged_buildings: ["library"]}},
];
verifyTurn("turn10-full", tiles, {{
  seq: 1, turn: 10, camps: [[8, 0], [5, 0]], cities: citiesT10,
  active_disasters: [{{kind: "blizzard", tiles: [[8, 0], [5, 0]]}}, {{kind: "flood", tiles: [[1, 0]]}}],
  expectDelta: false, expectMode: "full",
}});

// Turn 11: incremental delta — only tile 3 owner changes (improves resource color!) & tile 8 gets yields only.
const tilesT11 = tiles.slice();
tilesT11[3] = {{...tiles[3], owner: 2}};
tilesT11[8] = {{...tiles[8], yields: {{food: 5}}}};
tilesT11._prevTiles = tiles;
tilesT11._changedIndices = [3, 8];
verifyTurn("turn11-delta-same-context", tilesT11, {{
  seq: 2, turn: 11, camps: [[8, 0], [5, 0]], cities: citiesT10,
  active_disasters: [{{kind: "blizzard", tiles: [[8, 0], [5, 0]]}}],
  tileDelta: [[3, "3,0", shared.slimTile(tilesT11[3]), null], [8, "8,0", shared.slimTile(tilesT11[8]), null]],
  expectDelta: true, expectMode: "delta", expectUnchangedContext: true,
}});

// Turn 12: delta with building pillage cleared, camp removed, fallout held toggled, hurricane added.
const tilesT12 = tilesT11.slice();
tilesT12[4] = {{...tilesT11[4], submerged: true}};
tilesT12._prevTiles = tilesT11;
tilesT12._changedIndices = [4];
const citiesT12 = [
  {{pos: [1, 0], districts: {{campus: [2, 0]}}, buildings: ["university", "library"], pillaged_buildings: []}},
];
verifyTurn("turn12-delta-context-and-fallout-held", tilesT12, {{
  seq: 3, turn: 12, camps: [], cities: citiesT12,
  active_disasters: [{{kind: "hurricane", tiles: [[8, 0]]}}],
  held: ["7,0"],
  tileDelta: [[4, "4,0", shared.slimTile(tilesT12[4]), null]],
  expectDelta: true, expectMode: "delta",
}});

// Turn 13: player-view exploration splice (`tiles._added`) inserts a newly discovered tile at index 2.
const newExplored = makeTile([11, 0], {{hills: true, resource: "horses", improvement: "pasture", owner: 0}});
const tilesT13 = [...tilesT12.slice(0, 2), newExplored, ...tilesT12.slice(2)];
tilesT13._prevTiles = tilesT12;
tilesT13._added = [2];
tilesT13._before = withGaps(tilesT12, [2]);
tilesT13._changedIndices = [2];
verifyTurn("turn13-added-splice", tilesT13, {{
  seq: 4, turn: 13, camps: [], cities: citiesT12,
  active_disasters: [{{kind: "hurricane", tiles: [[8, 0]]}}],
  held: [],
  tilesAdded: [2],
  tileDelta: [[2, "11,0", shared.slimTile(newExplored), null]],
  expectDelta: true, expectMode: "full",
}});

// Turn 14: rulesUpdate arrives adding custom_wonder as natural_wonder + fallout expires at turn 14.
RULES = {{
  features: {{custom_wonder: {{natural_wonder: true}}}},
  buildings: {{...RULES.buildings, library: {{district: "campus", cost: 400}}}},
}};
const tilesT14 = tilesT13.map(t => ({{...t}}));
tilesT14._prevTiles = tilesT13;
tilesT14._changedIndices = [];
verifyTurn("turn14-rules-update-and-fallout-expiry", tilesT14, {{
  seq: 5, turn: 14, camps: [], cities: citiesT12,
  active_disasters: [],
  rulesUpdate: {{
    volcanoFeatures: [],
    naturalWonderFeatures: ["custom_wonder"],
    buildingSpecs: extractBuildingSpecs(RULES),
    rulesVersion: 2,
  }},
  fullTiles: tilesT14.map(shared.slimTile),
  expectDelta: false, expectMode: "full", resetMain: true,
}});

// Turn 15: toggle SHOW_ARTIFACT_SITES on -> antiquity_site at [6,0] appears in marks!
const tilesT15 = tilesT14.slice();
tilesT15._prevTiles = tilesT14;
tilesT15._changedIndices = [];
verifyTurn("turn15-artifact-toggle", tilesT15, {{
  seq: 6, turn: 15, camps: [], cities: citiesT12, active_disasters: [],
  showArtifacts: true, tileDelta: [],
  expectDelta: false, expectMode: "full", resetMain: true,
}});

console.log("MARK_KEYS_PARITY_OK");
"""
        self.assertEqual(run_node(script).strip(), "MARK_KEYS_PARITY_OK")

    def test_stage2_whole_face_and_closeup_square_draw_call_parity(self):
        main_painters = "\n".join([
            between(PALETTE, "const S = 36", "\n") + "\n",
            between(PALETTE, "const COASTLINE_INK =", "function tileGroundColor("),
            between(PALETTE, "const isWater =", "// Every natural wonder"),
            between(PALETTE, "const VOLCANO_FEATURES =", "// The ground painters"),
            between(PALETTE, "function iceSheetGeometry(", "const FLAT_ICE_SHEET_CACHE"),
            between(PALETTE, "const PLANET_GPU_CLOSE_SLOT =", "const PLANET_GPU_MAP_GROUND_FS ="),
            between(APP, "const MAP_CIV_HIERARCHY =", "const EDGE_CORNERS ="),
            function_src(APP, "hash2"),
            function_src(APP, "roadProminence"),
            between(APP, "function planetGpuMapFaceCoords(", "function planetGpuMapGeometry("),
            between(APP, "function planetGpuMapFaceGeometry(", "function planetGpuMapFaceSize("),
            between(APP, "const PLANET_GPU_MAP_INK_REACH =", "function planetGpuMapSettling("),
            function_src(APP, "planetPath"),
            function_src(APP, "appendPlanetPaintPath"),
            function_src(APP, "planetCellInradius"),
            between(APP, "const PLANET_LANE_TILE =", "// The globe has pentagons"),
            "const SKY_MARKERS = 58;\nconst YS = 0.92;\n",
            between(APP, "function drawPlanetGroundWash(", "function buildPlanetNaturalWonderPlacements("),
            function_src(SETUP, "planetGroupsInOrder"),
            function_src(SETUP, "planetGpuMapJoinRect"),
            between(LAUNCHES, "let falloutHeld =", "function newFallout("),
            between(LAUNCHES, "function falloutStrength(", "function drawFlatFallout("),
            between(LAUNCHES, "function drawPlanetFallout(", "// The radiation sign"),
        ])
        script = f"""
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const shared = require({json.dumps(str(SHARED_PATH))});
const workerSource = fs.readFileSync({json.dumps(str(WORKER_PATH))}, "utf8");
{RECORDER_JS}

const key = pos => pos[0] + "," + pos[1];
let state = {{turn: 25, players: []}};
let TMAP = new Map();
let RULES = null;
let mapLens = "terrain";
let cam = {{scale: 0.95}};
let PLANET = null;
let cx = null;
const PALETTE = {{
  0: {{col: "#c0392b", lanes: ["#5c1610", "#f5b7b1"], cs: false}},
  1: {{col: "#2980b9", lanes: ["#154360", "#aed6f1"], cs: false}},
}};
const pcol = id => PALETTE[id].col;
const jerseyLanes = id => PALETTE[id].lanes;
const ownerIsCityState = () => false;
const document = {{
  createElement() {{ return {{width: 0, height: 0, _tag: "fallout-glow", getContext: () => makeRecordingContext([])}}; }},
}};

{main_painters}

function norm3(x, y, z) {{ const l = Math.hypot(x, y, z) || 1; return [x / l, y / l, z / l]; }}
const cornerList = [];
const cornerIndex = new Map();
function addCorner(x, y, z) {{
  const [nx, ny, nz] = norm3(x, y, z);
  const k = nx.toFixed(6) + "," + ny.toFixed(6) + "," + nz.toFixed(6);
  if (cornerIndex.has(k)) return cornerIndex.get(k);
  const id = cornerList.length / 3;
  cornerList.push(nx, ny, nz); cornerIndex.set(k, id); return id;
}}
const gridCells = [];
const step = 0.085;
for (let r = 0; r < 3; r++) {{
  for (let q = 0; q < 3; q++) {{
    const s = (q - 1) * step * 1.8, t = (r - 1) * step * 1.8;
    const center = norm3(1, -t, -s), ids = [], nbrs = [];
    for (let k = 0; k < 6; k++) {{
      const ang = (Math.PI * 2 * k) / 6 + 0.1;
      ids.push(addCorner(1, -(t + Math.sin(ang) * step * 0.85), -(s + Math.cos(ang) * step * 0.85)));
      nbrs.push(((q + (k === 0 ? 1 : k === 3 ? -1 : 0) + 3) % 3) + "," + ((r + (k === 1 ? 1 : k === 4 ? -1 : 0) + 3) % 3));
    }}
    gridCells.push({{pos: [q, r], center, ids, nbrs}});
  }}
}}
const corners = new Float64Array(cornerList);
const trueArea = new Float64Array(gridCells.length).fill(0.009);
const trueInradius = new Float64Array(gridCells.length).fill(0.055);
const cellKeys = gridCells.map(c => key(c.pos));
const faceCells = [gridCells.map((_, i) => i), [], [], [], [], []];
PLANET = {{corners}};
const map = {{cells: gridCells, cellKeys, cellIndex: new Map(cellKeys.map((k, i) => [k, i])), trueArea, trueInradius, faceCells}};
const tiles = gridCells.map((c, i) => ({{
  pos: c.pos, terrain: i % 3 === 0 ? "coast" : "grassland", feature: i === 2 ? "ice" : i === 4 ? "volcanic_soil" : null,
  owner: i % 2, road: i === 1 || i === 4 ? 2 : 0, river_edges: i === 4 ? [true, false, false, false, false, false] : null,
  cliff_edges: i === 1 ? [false, true, false, false, false, false] : null, fallout_until: i === 4 ? 30 : 0,
}}));
state = {{turn: 25, map: {{tiles}}}};
TMAP = new Map(tiles.map(t => [key(t.pos), t]));

const createdCanvases = [];
class MockOffscreenCanvas {{
  constructor(w, h) {{
    this.width = w; this.height = h;
    this._log = []; this._ctx = makeRecordingContext(this._log);
    this._tag = w === 64 && h === 64 ? "fallout-glow" : w === 8 ? "cutout" : "sheet";
    createdCanvases.push(this);
  }}
  getContext() {{ return this._ctx; }}
  transferToImageBitmap() {{
    const ops = this._log.splice(0);
    return {{width: this.width, height: this.height, ops, closed: false, close() {{ this.closed = true; }}}};
  }}
}}

const outbox = [];
const scope = {{
  OffscreenCanvas: MockOffscreenCanvas, CIVVIS_GROUND_BAKE: shared,
  postMessage(msg, transfer) {{ outbox.push({{msg, transfer}}); }},
}};
scope.self = scope; scope.globalThis = scope;
vm.runInNewContext(workerSource, scope);
scope.onmessage({{data: {{type: "init", sharedUrl: null}}}}); outbox.pop();
scope.onmessage({{
  data: {{
    type: "initWorld", worldGen: 1, seed: 505, cells: gridCells, corners, cellKeys,
    trueArea, trueInradius, faceCells, tiles: tiles.map(shared.slimTile), volcanoFeatures: [],
  }},
}}); outbox.pop();

// ---- 1. Whole-face parity (1024px face) & sheet shrink back to 512px ----
const wholeSize = 1024, wholeRadius = 460, wholeK = 2 * wholeSize / (Math.PI * wholeRadius);
const wholeGeom = planetGpuMapFaceGeometry(map, {{radius: wholeRadius}}, 0);
const mainWholeLog = [];
const mainWholeCtx = makeRecordingContext(mainWholeLog);
mainWholeCtx.setTransform(1, 0, 0, 1, 0, 0);
mainWholeCtx.globalAlpha = 1;
mainWholeCtx.clearRect(0, 0, wholeSize, wholeSize);
mainWholeCtx.save();
mainWholeCtx.setTransform(wholeK, 0, 0, wholeK, wholeSize / 2, wholeSize / 2);
cx = mainWholeCtx;
planetGpuMapPaintGround(planetGpuMapFaceEntries(map, wholeGeom, null), {{scale: 0.95, radius: wholeRadius, visible: null, spectator: true}});
mainWholeCtx.restore();

scope.onmessage({{
  data: {{
    type: "bakePatches", worldGen: 1, bakeSeq: 1, turn: 25, seed: 505, mode: "whole",
    palette: PALETTE,
    env: {{scale: 0.95, radius: wholeRadius, turn: 25, spectator: true, visible: null, empireLens: false, roadProminence: roadProminence(cam.scale), falloutHeld: null}},
    size: wholeSize, k: wholeK, whole: true, patches: [{{face: 0, patchIndex: 0}}, {{face: 1, patchIndex: 1}}],
  }},
}});
const wholeReply = outbox.pop();
assert.equal(wholeReply.msg.type, "baked");
assert.equal(wholeReply.msg.whole, true);
assert.equal(wholeReply.msg.bitmaps.length, 2);
assert.equal(wholeReply.transfer.length, 2);
assert.deepEqual(wholeReply.msg.bitmaps[0].ops, mainWholeLog, "whole-face worker draw ops must match main-thread face paint");
const sheetCanvas = createdCanvases.find(c => c._tag === "sheet");
assert.equal(sheetCanvas.width, 512, "1024px whole-face sheet must shrink back to 512px steady state");
assert.equal(sheetCanvas.height, 512);

// ---- 2. Close-up square parity (negative gutter coords, mixed dirty spot + full 512x512 square, patchIndex preserved) ----
const closeSide = 3, closeFaceSize = closeSide * PLANET_GPU_CLOSE_PITCH, closeRadius = 1200;
const closeK = 2 * closeFaceSize / (Math.PI * closeRadius);
const closeGeom = planetGpuMapFaceGeometry(map, {{radius: closeRadius}}, 0);
const closePatches = [
  {{face: 0, rect: {{x0: 620, y0: 640, x1: 760, y1: 740}}, at: [120, 140], patchIndex: 0}},
  {{face: 0, rect: {{x0: -PLANET_GPU_CLOSE_GUTTER, y0: -PLANET_GPU_CLOSE_GUTTER, x1: PLANET_GPU_CLOSE_PITCH + PLANET_GPU_CLOSE_GUTTER, y1: PLANET_GPU_CLOSE_PITCH + PLANET_GPU_CLOSE_GUTTER}}, at: [512, 0], patchIndex: 1}},
];
const mainCloseLog = [];
const mainCloseCtx = makeRecordingContext(mainCloseLog);
const mainCloseCanvas = {{width: 512, height: 512}};
const mockGl = {{
  TEXTURE_2D: 1, TEXTURE_CUBE_MAP_POSITIVE_X: 10, RGBA: 2, UNSIGNED_BYTE: 3,
  UNPACK_SKIP_PIXELS: 4, UNPACK_SKIP_ROWS: 5, pixelStorei(){{}}, texSubImage2D(){{}},
}};
cx = {{}};
planetGpuMapPaintPatches(
  mockGl,
  {{...map, patchCanvas: mainCloseCanvas, patchContext: mainCloseCtx, readOut: false}},
  closePatches.map(p => ({{face: p.face, geometry: closeGeom, rect: p.rect, at: p.at}})),
  closeFaceSize, closeK, {{scale: 0.95, radius: closeRadius, visible: null, spectator: true}}
);

scope.onmessage({{
  data: {{
    type: "bakePatches", worldGen: 1, bakeSeq: 2, turn: 25, seed: 505, mode: "close",
    palette: PALETTE,
    env: {{scale: 0.95, radius: closeRadius, turn: 25, spectator: true, visible: null, empireLens: false, roadProminence: roadProminence(cam.scale), falloutHeld: null}},
    size: closeFaceSize, k: closeK, whole: false, patches: closePatches,
  }},
}});
const closeReply = outbox.pop();
assert.equal(closeReply.msg.type, "baked");
assert.equal(closeReply.msg.mode, "close");
assert.equal(closeReply.msg.whole, false);
assert.deepEqual(closeReply.msg.bitmaps[0].ops, mainCloseLog, "close-up square draw ops must match planetGpuMapPaintPatches");
// Verify patchIndex & at survived layoutPatchSheet sorting (patch 1 is taller 512px than patch 0 100px)!
const byIndex = new Map(closeReply.msg.placements.map(p => [p.patchIndex, p]));
assert.deepEqual(byIndex.get(0).at, [120, 140]);
assert.deepEqual(byIndex.get(1).at, [512, 0]);
assert.equal(byIndex.get(1).width, PLANET_GPU_CLOSE_SLOT);
assert.equal(byIndex.get(1).height, PLANET_GPU_CLOSE_SLOT);
assert.equal(sheetCanvas.width, 512, "close-up sheet must shrink back to 512px steady state");
assert.equal(sheetCanvas.height, 512);

console.log("WHOLE_AND_CLOSE_PARITY_OK");
"""
        self.assertEqual(run_node(script).strip(), "WHOLE_AND_CLOSE_PARITY_OK")


@unittest.skipUnless(NODE, "needs node to run viewer scripts")
class WorkerBakeCompleteFrameTests(unittest.TestCase):
    def _coordinator_harness(self) -> str:
        worker_block = SETUP[SETUP.index("// ---- The ground is painted in a worker, beside the page"):]
        bake_lines_block = between(
            SETUP,
            "// ---- The globe's painted ground, a square at a time",
            "// ---- Without a graphics processor",
        )
        dirty_block = between(APP, "function planetGpuMapDirtyCells(", "// --- marks")
        face_coords_block = between(APP, "function planetGpuMapFaceCoords(", "function planetGpuMapGeometry(")
        painted_query = between(APP, "function paintedQuery()", "// One published boundary")
        spec_loop = between(APP, "let specPending = null;", "// Take over a replacement server process")
        palette_helpers = (
            between(PALETTE, "function sameTilePosition(", "// Mountain ground")
            + between(PALETTE, "const isWater =", "// Every natural wonder")
            + between(PALETTE, "const VOLCANO_FEATURES =", "// A footprint continues")
        )
        return "\n".join([
            f'const shared = require({json.dumps(str(SHARED_PATH))});',
            "globalThis.CIVVIS_GROUND_BAKE = shared;",
            palette_helpers,
            face_coords_block,
            dirty_block,
            bake_lines_block,
            painted_query,
            worker_block,
            spec_loop,
        ])

    def test_a_turn_waits_for_its_ground_and_is_then_drawn_whole(self):
        harness = self._coordinator_harness()
        script = f"""
const assert = require("node:assert/strict");
const key = pos => pos[0] + "," + pos[1];
const VIEWER_ID = "test-viewer";
const reasoningLog = {{cursor: 0}}, reasoningIsRead = () => false;
const PLANET_STRATEGIC_DETAIL_SCALE = 0.30, SKY_MARKERS = 58, DPR = 1;
const PLANET_GPU_MAP = true, PLANET_GPU_MAP_SETTLE_MS = 100, PLANET_GPU_MAP_REBAKE_DRIFT = 0.1;
const PLANET_GPU_MAP_MOVING_DRIFT = 0.25, PLANET_GPU_MAP_MOVING_REBAKE_MS = 200;
const HAND_TURN_WAIT = 2, HAND_TURN_WAIT_MS = 400, HAND_ON_CAMERA_MS = 150;
const MAPW = 800, MAPH = 600;
let clock = 1000, SPEC = true, state = null, TMAP = new Map(), tileStore = null, paintedFrame = null;
let lastSeed2 = null, sel = null, selCity = null, mapLens = "terrain";
let cameraZoom = null, cameraFlight = null, touchGesture = null, viewChanging = false;
let gpuNeedsSettledPaint = false, turnGivesWayUntil = 0, lastIdleDraw = 0, drawCost = 1;
let falloutHeld = new Set(), cx = {{}};
const cam = {{scale: 0.72}};
const PLANET = {{corners: new Float64Array([1,0,0, 1,0.1,0, 1,0,0.1, 1,0.1,0.1])}};
const PLANET_GPU_MAP_STATS = {{faceBakes: 0, fullBakes: 0, bakeMs: 0, lineMs: 0}};
const performance = {{now: () => clock}};
const window = {{CIVVIS_PAGE_MODE: "watch"}};
const addEventListener = () => {{}};
const rafQueue = [];
const requestAnimationFrame = fn => {{ rafQueue.push(fn); }};
const flushRaf = () => {{
  const batch = rafQueue.splice(0);
  for (const fn of batch) fn(clock);
}};

// Controllable location, OffscreenCanvas, and Worker mocks.
let currentUrl = "https://civvis.ai/", lean = false, processors = 4, gigabytes;
const leanEffects = () => lean;
globalThis.location = {{get href() {{ return currentUrl; }}, get search() {{ return new URL(currentUrl).search; }}}};
Object.defineProperty(globalThis, "navigator", {{configurable: true, value: {{get hardwareConcurrency() {{ return processors; }}, get deviceMemory() {{ return gigabytes; }}}}}});
globalThis.OffscreenCanvas = class FakeOffscreenCanvas {{ constructor(w, h) {{ this.width = w; this.height = h; }} }};

const spawnedWorkers = [];
let workerCtorShouldThrow = false;
class FakeWorker {{
  constructor(url) {{
    if (workerCtorShouldThrow) throw new Error("worker blocked");
    this.url = url;
    this.posted = [];
    this.terminated = false;
    this.onmessage = null;
    this.onerror = null;
    this.onmessageerror = null;
    spawnedWorkers.push(this);
  }}
  postMessage(msg) {{ this.posted.push(msg); }}
  terminate() {{ this.terminated = true; }}
  emit(data) {{ if (this.onmessage) this.onmessage({{data}}); }}
  emitError(message) {{ if (this.onerror) this.onerror({{message}}); }}
}}
globalThis.Worker = FakeWorker;

// Recording WebGL2 context + GPU map fixture.
const glLog = [];
const skip = {{}};
const gl = {{
  TEXTURE_CUBE_MAP: 1, TEXTURE_2D: 2, TEXTURE_CUBE_MAP_POSITIVE_X: 100,
  RGBA: 10, UNSIGNED_BYTE: 11, UNPACK_PREMULTIPLY_ALPHA_WEBGL: 12,
  UNPACK_FLIP_Y_WEBGL: 13, UNPACK_SKIP_PIXELS: 14, UNPACK_SKIP_ROWS: 15,
  bindTexture() {{}},
  pixelStorei(p, v) {{ skip[p] = v; }},
  texImage2D(target) {{ glLog.push({{op: "texImage2D", target}}); }},
  texSubImage2D(target, level, x, y, ...rest) {{
    const src = rest.at(-1);
    if (rest.length === 3) {{
      glLog.push({{op: "texSubImage2D_readOut", target, x, y, w: src.width, h: src.height}});
    }} else {{
      glLog.push({{op: "texSubImage2D", target, x, y, w: rest[0], h: rest[1], sx: skip[14], sy: skip[15], src}});
    }}
  }},
  generateMipmap() {{ glLog.push({{op: "generateMipmap"}}); }},
  deleteTexture() {{}},
}};
const fake2d = {{
  setTransform() {{}}, clearRect() {{}}, save() {{}}, restore() {{}},
  beginPath() {{}}, rect() {{}}, clip() {{}}, drawImage() {{}},
  getImageData(x, y, w, h) {{ return {{x, y, width: w, height: h}}; }},
}};
const map = {{
  maxCube: 512, lines: 1, planet: PLANET, readOut: false,
  faceCanvas: {{width: 1, height: 1}}, patchCanvas: {{width: 1, height: 1}},
  faceContext: fake2d, patchContext: fake2d,
  cells: [{{pos: [0, 0], center: [1, 0, 0], ids: [0, 1, 2], nbrs: ["1,0"]}},
          {{pos: [1, 0], center: [1, 0.01, 0], ids: [1, 2, 3], nbrs: ["0,0"]}}],
  cellKeys: ["0,0", "1,0"],
  cellIndex: new Map([["0,0", 0], ["1,0", 1]]),
  trueArea: new Float64Array([0.01, 0.01]),
  trueInradius: new Float64Array([0.05, 0.05]),
  faceCells: [[0, 1], [], [], [], [], []],
  bake: null,
  closeOn: false,
}};
const PLANET_GPU = {{gl, lost: false, soft: false, map}};

const pcol = () => "#c0392b";
const jerseyLanes = () => ["#5c1610", "#f5b7b1"];
const ownerIsCityState = () => false;
const roadProminence = () => 1;
const planetMap = () => true;
const planetReady = () => true;
const tetraNetIsOpen = () => false;
const planetCamera = () => ({{radius: 256 / Math.PI / cam.scale, chart: false}});
const planetEarthCenter = () => [400, 300];
const skyOnCanvas = () => true;
const planetGpuMapDeclines = () => "";
const planetViewBasis = () => ({{out: [1, 0, 0], right: [0, 0, -1], up: [0, 1, 0]}});
const planetGpuMapFaceSize = () => 512;
const planetGpuMapFaceGeometry = (m, b, face) => ({{
  reach: 10,
  byIndex: new Map(face === 0 ? [[0, {{box: [-40, -40, -20, -20]}}], [1, {{box: [20, 20, 40, 40]}}]] : []),
}});
const planetGpuMapFaceEntries = () => [];
let mainPaintCalls = 0;
// A turn as the page's own loop takes it: the ground waits there, and only there.
const arrive = st => {{ specPending = st; specFetching = false; fetchedQueries.length = 0; clock += 20; flushRaf(); }};
const pictures = [];
const answer = (worker, msg = worker.posted.at(-1), more = {{}}) => {{
  const picture = {{closed: 0, close() {{ this.closed++; }}}};
  pictures.push(picture);
  worker.emit({{type: "baked", worldGen: msg.worldGen, bakeSeq: msg.bakeSeq, whole: false, mode: msg.mode, bitmaps: [picture],
    placements: (msg.patches || []).map(({{face, rect}}, i) => ({{face, rect, x: 3, y: 5 + i, width: rect.x1 - rect.x0, height: rect.y1 - rect.y0, bitmapIndex: 0}})), ...more}});
  return picture;
}};
function planetGpuMapPaintGround() {{ mainPaintCalls++; }}
function planetGpuMapPaintFaces(glArg, m, bakeArg) {{
  for (let f = 0; f < 6; f++) glArg.texImage2D(glArg.TEXTURE_CUBE_MAP_POSITIVE_X + f);
  bakeArg.tiles = state.map.tiles; bakeArg.turn = state.turn; bakeArg.held = falloutHeld; bakeArg.visible = null;
  return 6;
}}
const planetGpuCloseIdle = () => {{}};
const planetGpuClose = () => false;
const falloutStrength = (t, turn = state?.turn || 0) => shared.falloutStrength(t, turn, falloutHeld);
const gameFinished = st => Boolean(st && st.finished);
const stateFrameSequence = st => st.turn;
const worldTransitionPending = () => false;
const handOnCamera = () => false;
const samePausedSnapshot = () => false;
const heldFinishedWorld = () => 0;
const adoptTiles = st => st;
const paintTurnSides = () => {{}};
const paintTurnPanels = () => {{}};
const initAdvancedSettings = () => {{}};

// Track fetchJSON("/state" + paintedQuery()) calls to prove paintedQuery acknowledgement discipline!
const fetchedQueries = [];
const queuedResponses = [];
function fetchJSON(url) {{
  fetchedQueries.push(url);
  return new Promise(resolve => {{
    if (queuedResponses.length) resolve(queuedResponses.shift());
  }});
}}

const presentedTurns = [];
function render(st, recordChronicle = true, accepting = false) {{
  state = st;
  TMAP = new Map(st.map.tiles.map(t => [key(t.pos), t]));
  const frame = {{
    scale: cam.scale, radius: 256 / Math.PI, visible: null, spectator: true,
    centerX: 400, centerY: 300, basis: planetViewBasis(), sheet: null,
  }};
  planetGpuMapBakeLines(gl, map, frame);
  presentedTurns.push({{seed: st.seed, turn: st.turn}});
  paintedFrame = {{seed: st.seed, turn: st.turn, finished: gameFinished(st), sequence: st.turn}};
  if (gameFinished(st)) workerGroundBakeReset();
}}

{harness}

const makeWorldState = (seed, turn, owner0, opts = {{}}) => ({{
  seed, turn, spectate: true, view_player: null,
  finished: Boolean(opts.finished),
  players: [{{id: 0, civ: "Rome"}}],
  map: {{tiles: [{{pos: [0, 0], terrain: "grassland", owner: owner0, road: 0}}, {{pos: [1, 0], terrain: "plains", owner: null, road: 0}}]}},
}});

// ---- 1. Who has it ----
for (const [url, isLean, count, wanted] of [
  ["https://civvis.ai/", false, 8, false], ["https://civvis.ai/", true, 8, true], ["https://civvis.ai/", true, 2, false],
  ["https://civvis.ai/", true, undefined, true], ["https://civvis.ai/?worker-bake=0", true, 8, false], ["https://civvis.ai/?a=1&worker-bake=1", false, 2, true],
]) {{
  currentUrl = url; lean = isLean; processors = count;
  assert.equal(workerGroundBakeEnabled(), wanted, `${{url}} lean ${{isLean}} processors ${{count}}`);
}}
currentUrl = "https://civvis.ai/"; lean = true; processors = 8;
gigabytes = 2; assert.equal(workerGroundBakeEnabled(), false, "a computer with little memory keeps what it has");
gigabytes = 4; assert.equal(workerGroundBakeEnabled(), true);
lean = false; gigabytes = undefined;
arrive(makeWorldState(100, 1, 0));
arrive(makeWorldState(100, 2, 1));
assert.equal(spawnedWorkers.length, 0, "with full effects the page has no such worker");
assert.equal(paintedFrame.turn, 2);
assert.equal(mainPaintCalls, 1, "and paints its ground itself");
currentUrl = "https://civvis.ai/?worker-bake=1";
const savedOC = globalThis.OffscreenCanvas;
globalThis.OffscreenCanvas = undefined;
assert.equal(workerGroundBakeEnabled(), false, "nor has a browser without such canvases");
globalThis.OffscreenCanvas = savedOC;

// ---- 2. A turn waits for its ground, and is then drawn whole ----
state = null; map.bake = null; paintedFrame = null; presentedTurns.length = 0; mainPaintCalls = 0;
arrive(makeWorldState(200, 1, 0));
assert.equal(spawnedWorkers.length, 0, "a world's first turn is painted whole, by the page");
assert.equal(paintedFrame.turn, 1);
const t2 = makeWorldState(200, 2, 1);
arrive(t2);
assert.equal(spawnedWorkers.length, 1);
const worker = spawnedWorkers[0];
assert.deepEqual(worker.posted.map(m => m.type), ["init", "initWorld", "bakePatches"]);
assert.ok(worker.posted[0].sharedUrl.endsWith("/assets/ground_bake_shared.js"));
for (let picture = 0; picture < 3; picture++) {{
  assert.equal(workerGroundBakePending(), true);
  assert.equal(state.turn, 1, "the turn before stays on the page");
  assert.match(paintedQuery(), /\\?painted=1&world=200/, "and only that one is acknowledged");
  clock += 16.7; flushRaf(); specFetch();
  assert.equal(fetchedQueries.length, 0, "no other turn is asked for meanwhile");
}}
const asked = worker.posted[2];
answer(worker, asked, {{bakeSeq: asked.bakeSeq + 99}});
assert.equal(WORKER_GROUND_BAKE.stats.droppedStale, 1, "an answer to something else is dropped");
assert.equal(workerGroundBakePending(), true);
glLog.length = 0;
const picture = answer(worker, asked);
assert.equal(state.turn, 1, "it is drawn in a picture of the page, and not in between");
assert.equal(specPending, t2, "as a turn that has just arrived");
flushRaf();
assert.equal(state.turn, 2);
assert.match(paintedQuery(), /\\?painted=2&world=200/);
assert.equal(mainPaintCalls, 0, "the page painted none of it");
const uploads = glLog.filter(e => e.op === "texSubImage2D");
assert.equal(uploads.length, asked.patches.length);
uploads.forEach((e, i) => {{
  const {{rect}} = asked.patches[i];
  assert.deepEqual([e.x, e.y, e.w, e.h], [rect.x0, rect.y0, rect.x1 - rect.x0, rect.y1 - rect.y0]);
  assert.deepEqual([e.src, e.sx, e.sy], [picture, 3, 5 + i], "from its place on the sheet");
}});
assert.deepEqual([skip[gl.UNPACK_SKIP_PIXELS], skip[gl.UNPACK_SKIP_ROWS]], [0, 0], "the next upload is no sheet");
assert.equal(glLog.at(-1).op, "generateMipmap");
assert.equal(WORKER_GROUND_BAKE.ready, null);
assert.equal(picture.closed, 1, "the picture is let go of");
assert.equal(fetchedQueries.length, 1, "the turn is acknowledged and the next one asked for, once");

// ---- 3. Something newer was drawn while the worker painted ----
arrive(makeWorldState(200, 3, 0));
assert.equal(workerGroundBakePending(), true);
const other = makeWorldState(200, 3, 0);
render(other);   // as "Watch as" does, straight from its own answer
answer(worker);
assert.equal(WORKER_GROUND_BAKE.ready, null);
assert.equal(specPending, null, "it does not come back over the newer one");
assert.equal(state, other);

// ---- 4. A square the globe turned to meanwhile shows the turn before: it waits again ----
arrive(makeWorldState(200, 4, 1));
const waited = {{face: 5}};
WORKER_GROUND_BAKE.pending.plan.pending.add(waited);
assert.equal(map.bake.pending.has(waited), false);
answer(worker); flushRaf();
assert.equal(state.turn, 4);
assert.equal(map.bake.pending.has(waited), true);
map.bake.pending.delete(waited);

// ---- 5. The world ends: the worker lets go of its memory, and a late answer is dropped ----
arrive(makeWorldState(200, 5, 0));
const late = worker.posted.at(-1);
workerGroundBakeCancelPending();
arrive(makeWorldState(200, 6, 1, {{finished: true}}));
assert.equal(state.turn, 6, "a finished world waits for nothing");
assert.equal(worker.posted.at(-1).type, "resetWorld");
glLog.length = 0;
answer(worker, late); flushRaf();
assert.equal(glLog.length, 0);
assert.equal(state.turn, 6);

// ---- 6. A worker that fails leaves the painting to the page, from this very turn on ----
arrive(makeWorldState(300, 1, 0));
mainPaintCalls = 0;
arrive(makeWorldState(300, 2, 1));
assert.equal(state.turn, 1);
assert.equal(workerGroundBakePending(), true);
worker.emitError("out of memory");
assert.equal(worker.terminated, true);
assert.equal(workerGroundBakePending(), false);
flushRaf();
assert.equal(state.turn, 2, "the turn it had is drawn all the same");
assert.equal(mainPaintCalls, 1);
assert.equal(fetchedQueries.length, 1);
arrive(makeWorldState(300, 3, 0));
assert.equal(spawnedWorkers.length, 1, "and no other worker is started");
assert.equal(state.turn, 3);
assert.equal(mainPaintCalls, 2);

// ---- 7. Its ground is asked for as the turn arrives, and not a picture later ----
(async () => {{
  WORKER_GROUND_BAKE.failed = false;
  const come = async st => {{
    specPending = null; specFetching = false; fetchedQueries.length = 0; queuedResponses.push(st);
    specFetch(); await new Promise(setImmediate);
  }};
  arrive(makeWorldState(400, 1, 0));
  const early = makeWorldState(400, 2, 1);
  await come(early);
  const second = spawnedWorkers.at(-1);
  assert.equal(second.posted.at(-1).type, "bakePatches", "no picture was drawn in between");
  assert.equal(state.turn, 1);
  assert.equal(specPending, null, "the turn waits for its ground");
  specFetch();
  assert.equal(fetchedQueries.length, 1, "no other turn is asked for meanwhile");
  answer(second); flushRaf();
  assert.equal(state, early, "the first picture after it arrived has it");
  assert.equal(second.posted.filter(m => m.type === "bakePatches").length, 1, "and it was asked for once");
  assert.equal(fetchedQueries.length, 2, "then the next turn is asked for");
  // A turn the worker has nothing to do for is not planned a second time.
  const plain = makeWorldState(400, 3, 1), queue = workerGroundBakeQueueSkippedDelta;
  let left = 0; workerGroundBakeQueueSkippedDelta = st => {{ left++; queue(st); }};
  await come(plain);
  assert.equal(specPending, plain, "it is the page's to draw");
  assert.equal(WORKER_GROUND_BAKE.declined, plain);
  flushRaf();
  assert.equal(state, plain);
  assert.equal(left, 1);
  assert.equal(WORKER_GROUND_BAKE.declined, null, "and it is let go of");
  // A hand on the map goes first, as it does in the page's own loop.
  const under = makeWorldState(400, 4, 0), asks = second.posted.length;
  turnGivesWayUntil = clock + 100; handDragAt = clock;
  await come(under);
  assert.equal(second.posted.length, asks);
  assert.equal(specPending, under);
  turnGivesWayUntil = 0; handDragAt = -Infinity;
  flushRaf(); answer(second); flushRaf();
  assert.equal(state, under);
  // The next world is the page's own to open.
  await come(makeWorldState(401, 1, 0));
  assert.equal(second.posted.length, asks + 1);
  assert.equal(specPending.seed, 401);

  assert.ok(pictures.every(p => p.closed === 1), "every picture that came was let go of, once");
  console.log("COMPLETE_FRAME_OK");
}})().catch(error => {{ console.error(error); process.exit(1); }});
"""
        self.assertEqual(run_node(script).strip(), "COMPLETE_FRAME_OK")

    def test_stage2_mark_keys_whole_face_and_closeup_complete_frame(self):
        # Extract real coordinator, bakeLines, and close-up functions from app_setup.js + worker!
        worker_block = SETUP[SETUP.index("// ---- The ground is painted in a worker, beside the page"):]
        bake_lines_block = between(
            SETUP,
            "// ---- The globe's painted ground, a square at a time",
            "// ---- Without a graphics processor",
        )
        close_block = between(
            SETUP,
            "// ---- Zoomed in, only the squares on the stage are kept",
            "// The first ground of a world",
        )
        dirty_block = between(APP, "function planetGpuMapDirtyCells(", "// --- marks")
        face_coords_block = between(APP, "function planetGpuMapFaceCoords(", "function planetGpuMapGeometry(")
        painted_query = between(APP, "function paintedQuery()", "// One published boundary")
        spec_loop = between(APP, "let specPending = null;", "// Take over a replacement server process")
        palette_helpers = (
            between(PALETTE, "function sameTilePosition(", "// Mountain ground")
            + between(PALETTE, "const isWater =", "// Every natural wonder")
            + between(PALETTE, "const VOLCANO_FEATURES =", "// A footprint continues")
            + between(PALETTE, "const PLANET_GPU_CLOSE_SLOT =", "const PLANET_GPU_MAP_GROUND_FS =")
        )
        harness = "\n".join([
            f'const shared = require({json.dumps(str(SHARED_PATH))});',
            "globalThis.CIVVIS_GROUND_BAKE = shared;",
            palette_helpers,
            face_coords_block,
            dirty_block,
            bake_lines_block,
            close_block,
            painted_query,
            worker_block,
            spec_loop,
        ])
        script = f"""
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const workerSource = fs.readFileSync({json.dumps(str(WORKER_PATH))}, "utf8");

const key = pos => pos[0] + "," + pos[1];
const VIEWER_ID = "stage2-viewer";
const reasoningLog = {{cursor: 0}}, reasoningIsRead = () => false;
const PLANET_STRATEGIC_DETAIL_SCALE = 0.30, SKY_MARKERS = 58, DPR = 1;
const PLANET_GPU_MAP = true, PLANET_GPU_MAP_SETTLE_MS = 100, PLANET_GPU_MAP_REBAKE_DRIFT = 0.1;
const PLANET_GPU_MAP_MOVING_DRIFT = 0.25, PLANET_GPU_MAP_MOVING_REBAKE_MS = 200;
const PLANET_GPU_MAP_FACE_QUALITY = 1.2;
const HAND_TURN_WAIT = 2, HAND_TURN_WAIT_MS = 400, HAND_ON_CAMERA_MS = 150;
const MAPW = 800, MAPH = 600;
let clock = 1000, SPEC = true, state = null, TMAP = new Map(), tileStore = null, paintedFrame = null;
let lastSeed2 = null, sel = null, selCity = null, mapLens = "terrain";
let cameraZoom = null, cameraFlight = null, touchGesture = null, viewChanging = false;
let gpuNeedsSettledPaint = false, turnGivesWayUntil = 0, lastIdleDraw = 0, drawCost = 1;
let falloutHeld = new Set(), cx = {{}};
let SHOW_RESOURCES = true, RESOURCE_DISPLAY = "symbol_word", SHOW_ARTIFACT_SITES = false;
let RULES = {{buildings: {{library: {{district: "campus", cost: 90}}}}, features: {{}}}};
let fakeLean = false;
const leanEffects = () => fakeLean;
const shouldDrawResourceBadges = () => SHOW_RESOURCES;
const cam = {{scale: 0.72}};
let activeRadius = 180;
const PLANET = {{corners: new Float64Array([1,0,0, 1,0.1,0, 1,0,0.1, 1,0.1,0.1])}};
const PLANET_GPU_MAP_STATS = {{faceBakes: 0, fullBakes: 0, bakeMs: 0, lineMs: 0}};
const performance = {{now: () => clock}};
const window = {{CIVVIS_PAGE_MODE: "watch"}};
const addEventListener = () => {{}};
const rafQueue = [];
const requestAnimationFrame = fn => {{ rafQueue.push(fn); }};
const flushRaf = () => {{ const batch = rafQueue.splice(0); for (const fn of batch) fn(clock); }};

globalThis.location = {{href: "https://civvis.ai/?worker-bake=1", search: "?worker-bake=1"}};

class MockOffscreenCanvas {{
  constructor(w, h) {{ this.width = w; this.height = h; }}
  getContext() {{
    const noop = () => {{}};
    return new Proxy({{}}, {{
      get(_, prop) {{
        if (prop === "createRadialGradient") return () => ({{addColorStop: noop}});
        return noop;
      }},
    }});
  }}
  transferToImageBitmap() {{ return {{width: this.width, height: this.height, closed: false, close() {{ this.closed = true; }}}}; }}
}}
globalThis.OffscreenCanvas = MockOffscreenCanvas;

// Run the REAL ground_bake_worker.js asynchronously via manual drain queue!
const liveWorkers = [];
class RealAsyncWorker {{
  constructor(url) {{
    this.url = url;
    this.posted = [];
    this.inQueue = [];
    this.outQueue = [];
    this.terminated = false;
    this.onmessage = null;
    this.onerror = null;
    this.scope = {{
      OffscreenCanvas: MockOffscreenCanvas,
      CIVVIS_GROUND_BAKE: shared,
      postMessage: (msg, transfer) => {{ this.outQueue.push({{data: msg, transfer}}); }},
      close: () => {{ this.terminated = true; }},
    }};
    this.scope.self = this.scope; this.scope.globalThis = this.scope;
    vm.runInNewContext(workerSource, this.scope);
    liveWorkers.push(this);
  }}
  postMessage(msg) {{
    this.posted.push(msg);
    this.inQueue.push(msg);
  }}
  stepIn() {{
    while (this.inQueue.length) {{
      const msg = this.inQueue.shift();
      this.scope.onmessage({{data: msg}});
    }}
  }}
  stepOut() {{
    this.stepIn();
    const batch = this.outQueue.splice(0);
    for (const ev of batch) if (this.onmessage) this.onmessage(ev);
    return batch;
  }}
  terminate() {{ this.terminated = true; }}
}}
globalThis.Worker = RealAsyncWorker;

const glLog = [];
let nextTexId = 10;
const skip = {{}};
const gl = {{
  TEXTURE_CUBE_MAP: 1, TEXTURE_2D: 2, TEXTURE_CUBE_MAP_POSITIVE_X: 100,
  RGBA: 10, RGBA8: 16, UNSIGNED_BYTE: 11, UNPACK_PREMULTIPLY_ALPHA_WEBGL: 12,
  UNPACK_FLIP_Y_WEBGL: 13, UNPACK_SKIP_PIXELS: 14, UNPACK_SKIP_ROWS: 15,
  TEXTURE_MIN_FILTER: 20, TEXTURE_MAG_FILTER: 21, TEXTURE_WRAP_S: 22, TEXTURE_WRAP_T: 23,
  LINEAR: 24, NEAREST: 25, LINEAR_MIPMAP_LINEAR: 26, CLAMP_TO_EDGE: 27,
  createTexture() {{ return nextTexId++; }},
  deleteTexture(t) {{ glLog.push({{op: "deleteTexture", t}}); }},
  bindTexture(target, t) {{ glLog.push({{op: "bindTexture", target, t}}); }},
  texParameteri() {{}},
  texStorage2D(target, levels, fmt, w, h) {{ glLog.push({{op: "texStorage2D", target, w, h}}); }},
  pixelStorei(p, v) {{ skip[p] = v; }},
  texImage2D(target, level, fmt, ...rest) {{
    const src = rest.at(-1);
    glLog.push({{op: "texImage2D", target, isNull: src === null, src}});
  }},
  texSubImage2D(target, level, x, y, ...rest) {{
    const src = rest.at(-1);
    if (rest.length === 3) glLog.push({{op: "texSubImage2D_readOut", target, x, y, w: src.width, h: src.height}});
    else glLog.push({{op: "texSubImage2D", target, x, y, w: rest[0], h: rest[1], sx: skip[14], sy: skip[15], src}});
  }},
  generateMipmap(target) {{ glLog.push({{op: "generateMipmap", target}}); }},
}};
const fake2d = {{
  setTransform(){{}}, clearRect(){{}}, save(){{}}, restore(){{}},
  beginPath(){{}}, rect(){{}}, clip(){{}}, drawImage(){{}},
  getImageData(x, y, w, h) {{ return {{x, y, width: w, height: h}}; }},
}};
const map = {{
  maxCube: 1024, maxClose: 4096, lines: 1, planet: PLANET, readOut: false,
  faceCanvas: {{width: 1, height: 1}}, patchCanvas: {{width: 1, height: 1}},
  faceContext: fake2d, patchContext: fake2d,
  cells: [{{pos: [0, 0], center: [1, 0, 0], ids: [0, 1, 2], nbrs: ["1,0"]}},
          {{pos: [1, 0], center: [1, 0.01, 0], ids: [1, 2, 3], nbrs: ["0,0"]}}],
  cellKeys: ["0,0", "1,0"],
  cellIndex: new Map([["0,0", 0], ["1,0", 1]]),
  trueArea: new Float64Array([0.01, 0.01]),
  trueInradius: new Float64Array([0.05, 0.05]),
  faceCells: [[0, 1], [], [], [], [], []],
  bake: null,
  close: null,
  closeAhead: null,
  closeOn: false,
  markKeys: null,
}};
const PLANET_GPU = {{gl, lost: false, soft: false, map}};

const pcol = () => "#c0392b";
const jerseyLanes = () => ["#5c1610", "#f5b7b1"];
const ownerIsCityState = () => false;
const roadProminence = () => 1;
const planetMap = () => true;
const planetReady = () => true;
const tetraNetIsOpen = () => false;
const planetCamera = () => ({{radius: activeRadius / cam.scale, chart: false}});
const planetEarthCenter = () => [400, 300];
const skyOnCanvas = () => true;
const planetGpuMapDeclines = () => "";
const planetViewBasis = () => ({{out: [1, 0, 0], right: [0, 0, -1], up: [0, 1, 0]}});
const planetGpuMapFaceSize = r => {{
  const w = r * DPR * Math.PI / 2 * PLANET_GPU_MAP_FACE_QUALITY;
  return Math.max(256, 2 ** Math.ceil(Math.log2(Math.max(1, w))));
}};
const planetGpuMapFaceGeometry = (m, b, face) => ({{
  reach: 10,
  byIndex: new Map(face === 0 ? [[0, {{box: [-40, -40, -20, -20]}}], [1, {{box: [20, 20, 40, 40]}}]] : []),
}});
const planetGpuMapFaceEntries = () => [];
let mainGroundPaintCalls = 0, mainFacePaintCalls = 0, mainPatchPaintCalls = 0;
function planetGpuMapPaintGround() {{ mainGroundPaintCalls++; }}
function planetGpuMapPaintPatches() {{ mainPatchPaintCalls++; }}
function planetGpuMapPaintFaces(glArg, m, bakeArg) {{
  mainFacePaintCalls++;
  for (let f = 0; f < 6; f++) glArg.texImage2D(glArg.TEXTURE_CUBE_MAP_POSITIVE_X + f, 0, glArg.RGBA, 512, 512, 0, glArg.RGBA, glArg.UNSIGNED_BYTE, null);
  bakeArg.tiles = state.map.tiles; bakeArg.turn = state.turn; bakeArg.held = falloutHeld; bakeArg.visible = null;
  return 6;
}}
const planetGpuMapTexture = () => nextTexId++;
const falloutStrength = (t, turn = state?.turn || 0) => shared.falloutStrength(t, turn, falloutHeld);
const gameFinished = st => Boolean(st && st.finished);
const stateFrameSequence = st => st.turn;
const worldTransitionPending = () => false;
const handOnCamera = () => false;
const samePausedSnapshot = () => false;
const heldFinishedWorld = () => 0;
const adoptTiles = st => st;
const paintTurnSides = () => {{}};
const paintTurnPanels = () => {{}};
const initAdvancedSettings = () => {{}};
const fetchedQueries = [];
function fetchJSON(url) {{ fetchedQueries.push(url); return new Promise(() => {{}}); }}

// A turn as the page's own loop takes it: the ground waits there, and only there.
const arrive = st => {{ specPending = st; specFetching = false; fetchedQueries.length = 0; clock += 20; flushRaf(); }};
let mainMarkKeyFallbackCalls = 0;
function simulatePlanetGpuMapMarks(frame) {{
  const about = [state.seed, SHOW_RESOURCES, RESOURCE_DISPLAY, SHOW_ARTIFACT_SITES, shouldDrawResourceBadges()].join("|");
  const seenBy = `${{about}}|${{frame.spectator}}|${{state.view_player ?? ""}}`;
  const keys = map.markKeys;
  if (!keys || keys.state !== state || keys.visible !== frame.visible || keys.about !== seenBy || keys.held !== falloutHeld) {{
    mainMarkKeyFallbackCalls++;
  }}
}}

function render(st, recordChronicle = true, accepting = false) {{
  state = st;
  TMAP = new Map(st.map.tiles.map(t => [key(t.pos), t]));
  const frame = {{
    scale: cam.scale, radius: activeRadius, visible: null, spectator: true,
    centerX: 400, centerY: 300, basis: planetViewBasis(), sheet: null,
  }};
  planetGpuMapBakeLines(gl, map, frame);
  simulatePlanetGpuMapMarks(frame);
  paintedFrame = {{seed: st.seed, turn: st.turn, finished: gameFinished(st), sequence: st.turn}};
  if (gameFinished(st)) workerGroundBakeReset();
}}

{harness}

function makeState(seed, turn, tiles, prevTiles, changedIndices, opts = {{}}) {{
  if (prevTiles) {{
    tiles._prevTiles = prevTiles;
    tiles._changedIndices = changedIndices;
  }}
  return {{
    seed, turn, spectate: true, view_player: null, finished: Boolean(opts.finished),
    players: [{{id: 0, civ: "Rome"}}, {{id: 1, civ: "Greece"}}],
    camps: opts.camps || [],
    cities: opts.cities || [{{pos: [0, 0], districts: {{campus: [1, 0]}}, buildings: ["library"]}}],
    active_disasters: opts.disasters || [],
    map: {{tiles}},
  }};
}}

// ---- 1. Turn 1 builds initial bake synchronously; Turns 2 & 3 offload patches + markKeys ----
const t1Tiles = [
  {{pos: [0, 0], terrain: "grassland", hills: true, owner: 0, road: 0, feature: null}},
  {{pos: [1, 0], terrain: "plains", district: "campus", owner: 0, road: 0, feature: "forest"}},
];
arrive(makeState(500, 1, t1Tiles));
assert.equal(paintedFrame.turn, 1);
assert.equal(mainFacePaintCalls, 1);
assert.equal(mainMarkKeyFallbackCalls, 1, "Turn 1 ran main markKeys");

// Turn 2: border changes on tile 0 -> patches + full markResult in ONE worker round-trip!
const t2Tiles = [{{...t1Tiles[0], owner: 1}}, t1Tiles[1]];
arrive(makeState(500, 2, t2Tiles, t1Tiles, [0]));
assert.equal(state.turn, 1, "Turn 2 held while worker runs");
assert.equal(paintedFrame.turn, 1, "complete-frame rule held");
const w = liveWorkers[0];
const t2Out = w.stepOut();
assert.equal(t2Out.at(-1).data.type, "baked");
assert.equal(t2Out.at(-1).data.markResult.mode, "full");
const t2Bm = t2Out.at(-1).data.bitmaps[0];
mainMarkKeyFallbackCalls = 0; mainPatchPaintCalls = 0;
flushRaf();
assert.equal(state.turn, 2);
assert.equal(paintedFrame.turn, 2);
assert.equal(t2Bm.closed, true, "bitmap closed after commit");
assert.equal(mainPatchPaintCalls, 0);
assert.equal(mainMarkKeyFallbackCalls, 0, "planetGpuMapMarks hit worker-populated map.markKeys!");
assert.equal(map.markKeys.wanted.length, 2);
assert.equal(map.markKeys.looks, 2);
assert.equal(map.markKeys._workerMarkEpoch, 1);
assert.equal(map.markKeys.wanted[0].tile, t2Tiles[0], "live tile object wired on markKeys");

// Turn 3: incremental delta markResult + dirty patch in ONE worker round-trip!
const t3Tiles = [{{...t2Tiles[0], owner: 0, improvement: "mine", resource: "iron"}}, t2Tiles[1]];
arrive(makeState(500, 3, t3Tiles, t2Tiles, [0]));
assert.equal(state.turn, 2);
const t3Out = w.stepOut();
assert.equal(t3Out.at(-1).data.markResult.mode, "delta", "steady turn uses delta markResult");
assert.equal(t3Out.at(-1).data.markResult.changes.length, 1);
assert.equal(t3Out.at(-1).data.markResult.cityKeys, null, "unchanged cities omitted in delta");
flushRaf();
assert.equal(state.turn, 3);
assert.equal(mainMarkKeyFallbackCalls, 0, "delta markKeys bypassed main-thread planetGpuMapMarkKeys");
assert.equal(map.markKeys._workerMarkEpoch, 2);
assert.equal(map.markKeys.wanted[0].tile, t3Tiles[0]);
assert.equal(WORKER_GROUND_BAKE.stats.markKeyCommits, 2);

// ---- 2. Something newer is drawn while the worker has turn 4: its answer is dropped, and the next keys come whole ----
const t4Tiles = [{{...t3Tiles[0], owner: 1}}, t3Tiles[1]];
const t5Tiles = [{{...t4Tiles[0], owner: 0, road: 2, hills: false}}, t4Tiles[1]];
arrive(makeState(500, 4, t4Tiles, t3Tiles, [0]));
w.stepIn(); // the worker has painted turn 4, and its keys are of that turn now
render(makeState(500, 4, t4Tiles, t3Tiles, [0])); // as "Watch as" does, straight from its own answer
const supersededOut = w.stepOut();
assert.equal(supersededOut[0].data.bitmaps[0].closed, true, "its picture is let go of");
assert.equal(WORKER_GROUND_BAKE.ready, null);
mainMarkKeyFallbackCalls = 0;
arrive(makeState(500, 5, t5Tiles, t4Tiles, [0]));
assert.equal(w.stepOut().at(-1).data.markResult.mode, "full", "the page has not the keys the worker would change");
flushRaf();
assert.equal(state.turn, 5);
assert.equal(mainMarkKeyFallbackCalls, 0);
assert.equal(map.markKeys.wanted[0].markKey.includes('["hills",false]'), true);

// ---- 3. Another zoom: the page makes those faces itself, bit by bit, and no turn waits. Without any, the worker does ----
activeRadius = 320;
const t6Tiles = [{{...t5Tiles[0], owner: 1}}, t5Tiles[1]];
const sentBefore = w.posted.length;
mainFacePaintCalls = 0;
arrive(makeState(500, 6, t6Tiles, t5Tiles, [0]));
assert.equal(state.turn, 6);
assert.equal(w.posted.length, sentBefore, "nothing is asked of the worker");

// Also test whole when map.bake = null (e.g. after context reset) at 512px!
activeRadius = 180;
map.bake = null;
fakeLean = true; // lean page defers off-stage faces even at 512px
const t7Tiles = [{{...t6Tiles[0], owner: 0}}, t6Tiles[1]];
glLog.length = 0;
arrive(makeState(500, 7, t7Tiles, t6Tiles, [0]));
assert.equal(w.posted.at(-1).whole, true);
assert.equal(w.posted.at(-1).mode, "whole");
const t7Out = w.stepOut();
const t7Bitmaps = t7Out.at(-1).data.bitmaps;
flushRaf();
assert.equal(state.turn, 7);
assert.equal(mainFacePaintCalls, 0);
assert.ok(t7Bitmaps.every(bm => bm.closed));
assert.equal(WORKER_GROUND_BAKE.stats.wholeBakes, 1);
fakeLean = false;

// ---- 4. Close-up square offload (far && map.close): dirty patch + free-slot fill + readOut safety ----
activeRadius = 900; // sharp = 2048 > maxCube (1024) -> far = true -> close-up squares!
const t8Tiles = [{{...t7Tiles[0], owner: 1}}, t7Tiles[1]];
arrive(makeState(500, 8, t8Tiles, t7Tiles, [0])); // first close-up turn creates map.close synchronously
assert.equal(state.turn, 8);
assert.ok(map.close && map.closeOn, "Turn 8 initialized map.close");
const close = map.close;
// Force one visible square to be missing (in close.free) so Stage 2 plans BOTH dirty patch AND missing fill!
const face0Squares = planetGpuMapSquares(close.side * PLANET_GPU_MAP_SQUARE).filter(sq => sq.face === 0 && planetGpuCloseShows(sq, {{radius: activeRadius, centerX: 400, centerY: 300, basis: planetViewBasis(), sheet: null}}));
assert.ok(face0Squares.length >= 2);
const droppedSquare = face0Squares.find(sq => close.places.has(sq) && sq.a !== 1);
if (droppedSquare) planetGpuClosePut(close, droppedSquare, -1);

const t9Tiles = [{{...t8Tiles[0], owner: 0}}, t8Tiles[1]];
glLog.length = 0; mainPatchPaintCalls = 0; mainMarkKeyFallbackCalls = 0;
arrive(makeState(500, 9, t9Tiles, t8Tiles, [0]));
assert.equal(state.turn, 8, "close-up turn held while worker paints");
const t9Msg = w.posted.at(-1);
assert.equal(t9Msg.mode, "close");
assert.equal(t9Msg.whole, false);
assert.ok(t9Msg.patches.length >= 1, "planned close-up dirty/fill patches");
assert.ok(t9Msg.patches.every(p => Array.isArray(p.at) && p.at.length === 2));
const t9Out = w.stepOut();
const t9Bm = t9Out.at(-1).data.bitmaps[0];
flushRaf();
assert.equal(state.turn, 9);
assert.equal(t9Bm.closed, true, "close-up bitmap closed immediately");
assert.equal(mainPatchPaintCalls, 0, "close-up dirty & fill bypassed main-thread painting");
assert.equal(mainMarkKeyFallbackCalls, 0, "close-up turn committed markKeys too");
assert.ok(glLog.some(e => e.op === "texSubImage2D" && e.target === gl.TEXTURE_2D), "uploaded to close.ink TEXTURE_2D");
assert.equal(WORKER_GROUND_BAKE.stats.closeBakes, 1);

// Test Safari map.readOut = true on close-up commit too!
map.readOut = true;
const t10Tiles = [{{...t9Tiles[0], owner: 1}}, t9Tiles[1]];
glLog.length = 0;
arrive(makeState(500, 10, t10Tiles, t9Tiles, [0]));
const t10Out = w.stepOut();
flushRaf();
assert.equal(state.turn, 10);
assert.equal(t10Out.at(-1).data.bitmaps[0].closed, true);
assert.ok(glLog.some(e => e.op === "texSubImage2D_readOut" && e.target === gl.TEXTURE_2D));
map.readOut = false;

// Test close-up slot contention: intermediate rAF consumes the planned free slot before worker commits!
const droppedSquare2 = face0Squares.find(sq => close.places.has(sq) && sq.a !== 1);
if (droppedSquare2) {{
  planetGpuClosePut(close, droppedSquare2, -1);
  const t11Tiles = [{{...t10Tiles[0], owner: 0}}, t10Tiles[1]];
  arrive(makeState(500, 11, t11Tiles, t10Tiles, [0]));
  assert.equal(state.turn, 10);
  const plannedSlot = WORKER_GROUND_BAKE.pending.plan.fillSquares[0]?.slot;
  if (plannedSlot !== undefined) {{
    // Simulate an intermediate rAF stealing `plannedSlot` from close.free while worker is in flight.
    const idxInFree = close.free.indexOf(plannedSlot);
    if (idxInFree >= 0) close.free.splice(idxInFree, 1);
    const t11Out = w.stepOut();
    flushRaf();
    assert.equal(state.turn, 11, "Turn 11 commits safely despite stolen close-up free slot");
    assert.equal(t11Out.at(-1).data.bitmaps[0].closed, true);
    assert.ok(close.places.has(droppedSquare2), "planetGpuCloseFill backfills skipped square on same frame");
    // Restore stolen slot into free pool.
    close.free.push(plannedSlot);
  }}
}}

// A square that came round while the worker painted shows the turn before: it is painted once more.
const back = face0Squares.find(sq => close.places.has(sq) && sq.a !== 1);
const t11bTiles = [{{...t10Tiles[0], owner: 0, road: 0}}, t10Tiles[1]];
arrive(makeState(500, 11, t11bTiles, state.map.tiles, [0]));
assert.equal(WORKER_GROUND_BAKE.pending?.plan.mode, "close");
WORKER_GROUND_BAKE.pending.plan.places.delete(back);
const puts = [], put = planetGpuClosePut;
planetGpuClosePut = (made, square, slot) => {{ puts.push([square === back, slot < 0]); put(made, square, slot); }};
mainGroundPaintCalls = 0;
w.stepOut(); flushRaf();
planetGpuClosePut = put;
assert.equal(state.map.tiles, t11bTiles);
assert.deepEqual(puts.filter(([its]) => its), [[true, true], [true, false]], "taken off the sheet, and put back");
assert.ok(mainGroundPaintCalls > 0, "painted by the page, as it is now");

// Test 2048px whole-face memory cap: faceSize > 1024 must NOT dispatch whole-face to worker!
map.maxCube = 2048;
activeRadius = 700; // sharp = 2048 <= maxCube (2048) -> !far, faceSize = 2048 > 1024 cap!
map.bake = null; map.close = null; map.closeOn = false;
const prevDispatched = WORKER_GROUND_BAKE.stats.dispatched;
const t12Tiles = [{{...t11bTiles[0], owner: 1}}, t11bTiles[1]];
arrive(makeState(500, 12, t12Tiles, t11bTiles, [0]));
assert.equal(state.turn, 12, "2048px whole-face falls back synchronously to respect 8 GB memory cap");
assert.equal(WORKER_GROUND_BAKE.stats.dispatched, prevDispatched, "zero worker dispatch for 2048px whole-face");

console.log("STAGE2_COMPLETE_FRAME_OK");
"""
        self.assertEqual(run_node(script).strip(), "STAGE2_COMPLETE_FRAME_OK")


class WorkerBakeAssetWiringTests(unittest.TestCase):
    def test_the_painters_are_fetched_once_and_by_the_page_that_has_use_for_them(self):
        fetched = json.loads(run_node(
            "const location = {href: 'https://www.civvis.ai/test/'}, asked = [];"
            "const document = {createElement: tag => ({tag}), head: {append(...given) { asked.push(...given); }}};"
            + between(SETUP, "const WORKER_GROUND_BAKE_SCRIPT", "function workerGroundBakeEnsure()")
            + "const before = asked.length, first = workerGroundBakePainters(), again = workerGroundBakePainters();"
              "globalThis.CIVVIS_GROUND_BAKE = {};"
              "console.log(JSON.stringify([before, first, again, asked, workerGroundBakePainters()]));"))
        self.assertEqual(fetched, [0, False, False, [{"tag": "script", "src": "https://www.civvis.ai/assets/ground_bake_shared.js"}], True])
        hold = function_src(SETUP, "workerGroundBakeHold")
        self.assertLess(hold.index("workerGroundBakeEnabled()"), hold.index("workerGroundBakePainters()"))
        self.assertLess(hold.index("PLANET_GPU?.map && !PLANET_GPU.soft"), hold.index("workerGroundBakePainters()"),
                        "a page without a graphics card has no use for them")

    def test_server_and_html_and_cache_bust_wire_both_new_assets(self):
        self.assertTrue(SHARED_PATH.is_file())
        self.assertTrue(WORKER_PATH.is_file())
        self.assertNotIn("ground_bake", INDEX_HTML,
                         "neither script may be named by the page: a visit without use for them would download them")
        self.assertIn('include_str!("../web/assets/ground_bake_shared.js")', SERVER_RS)
        self.assertIn('include_str!("../web/assets/ground_bake_worker.js")', SERVER_RS)
        self.assertIn('"/assets/ground_bake_shared.js"', SERVER_FILES_RS)
        self.assertIn('"/assets/ground_bake_worker.js"', SERVER_FILES_RS)

        # Verify cache_bust.py + held_versions.py produce zero strangers with the new worker/shared refs!
        sys.path.insert(0, str(ROOT / "beta"))
        import cache_bust  # noqa: E402
        import held_versions  # noqa: E402

        with tempfile.TemporaryDirectory() as td:
            lane = pathlib.Path(td)
            (lane / "assets").mkdir()
            (lane / "civvis.wasm").write_bytes(b"\0asm")
            (lane / "worker.js").write_text("self.onmessage=()=>{};", encoding="utf-8")
            (lane / "shim.js").write_text(
                'const here = ""; const WASM_URL = new URL("civvis.wasm", here).href;\n'
                'const WORKER_URL = new URL("worker.js", here).href;\n',
                encoding="utf-8",
            )
            (lane / "assets" / "app_setup.js").write_text(
                'const W="assets/ground_bake_worker.js", S="assets/ground_bake_shared.js";',
                encoding="utf-8",
            )
            (lane / "assets" / "ground_bake_shared.js").write_text(SHARED_PATH.read_text(encoding="utf-8"), encoding="utf-8")
            (lane / "assets" / "ground_bake_worker.js").write_text(WORKER_PATH.read_text(encoding="utf-8"), encoding="utf-8")
            (lane / "index.html").write_text(
                '<head><script src="shim.js"></script></head>'
                '<body><script src="assets/app_setup.js"></script></body>',
                encoding="utf-8",
            )
            cache_bust.version_lane(lane)
            listed = held_versions.held(lane)
            self.assertEqual(held_versions.strangers(lane, listed), [])
            setup_out = (lane / "assets" / "app_setup.js").read_text(encoding="utf-8")
            worker_sha = hashlib.sha256((lane / "assets" / "ground_bake_worker.js").read_bytes()).hexdigest()
            shared_sha = hashlib.sha256((lane / "assets" / "ground_bake_shared.js").read_bytes()).hexdigest()
            self.assertIn(f"assets/ground_bake_worker.js?v={worker_sha}", setup_out)
            self.assertIn(f"assets/ground_bake_shared.js?v={shared_sha}", setup_out)


@unittest.skipUnless(NODE, "needs node to run viewer scripts")
class WorkerBakeSpecFrameAndStage3Tests(unittest.TestCase):
    def test_specframe_commit_alignment_no_competing_raf_and_strict_bitmap_disposal(self):
        worker_block = SETUP[SETUP.index("// ---- The ground is painted in a worker, beside the page"):]
        bake_lines_block = between(
            SETUP,
            "// ---- The globe's painted ground, a square at a time",
            "// ---- Without a graphics processor",
        )
        dirty_block = between(APP, "function planetGpuMapDirtyCells(", "// --- marks")
        face_coords_block = between(APP, "function planetGpuMapFaceCoords(", "function planetGpuMapGeometry(")
        painted_query = between(APP, "function paintedQuery()", "// One published boundary")
        spec_loop = between(APP, "let specPending = null;", "// Take over a replacement server process")
        palette_helpers = (
            between(PALETTE, "function sameTilePosition(", "// Mountain ground")
            + between(PALETTE, "const isWater =", "// Every natural wonder")
            + between(PALETTE, "const VOLCANO_FEATURES =", "// A footprint continues")
        )
        harness = "\n".join([
            f'const shared = require({json.dumps(str(SHARED_PATH))});',
            "globalThis.CIVVIS_GROUND_BAKE = shared;",
            palette_helpers,
            face_coords_block,
            dirty_block,
            bake_lines_block,
            painted_query,
            worker_block,
            spec_loop,
        ])
        script = f"""
const assert = require("node:assert/strict");
const key = pos => pos[0] + "," + pos[1];
const VIEWER_ID = "specframe-viewer";
const reasoningLog = {{cursor: 0}}, reasoningIsRead = () => false;
const PLANET_STRATEGIC_DETAIL_SCALE = 0.30, SKY_MARKERS = 58, DPR = 1;
const PLANET_GPU_MAP = true, PLANET_GPU_MAP_SETTLE_MS = 100, PLANET_GPU_MAP_REBAKE_DRIFT = 0.1;
const PLANET_GPU_MAP_MOVING_DRIFT = 0.25, PLANET_GPU_MAP_MOVING_REBAKE_MS = 200;
const HAND_TURN_WAIT = 2, HAND_TURN_WAIT_MS = 400, HAND_ON_CAMERA_MS = 150;
const MAPW = 800, MAPH = 600;
let clock = 1000, SPEC = true, state = null, TMAP = new Map(), tileStore = null, paintedFrame = null;
let lastSeed2 = null, sel = null, selCity = null, mapLens = "terrain";
let cameraZoom = null, cameraFlight = null, touchGesture = null, viewChanging = false;
let gpuNeedsSettledPaint = false, turnGivesWayUntil = 0, lastIdleDraw = 0, drawCost = 1;
let falloutHeld = new Set(), cx = {{}};
const cam = {{scale: 0.72}};
const PLANET = {{corners: new Float64Array([1,0,0, 1,0.1,0, 1,0,0.1, 1,0.1,0.1])}};
const PLANET_GPU_MAP_STATS = {{faceBakes: 0, fullBakes: 0, bakeMs: 0, lineMs: 0}};
const performance = {{now: () => clock}};
const window = {{CIVVIS_PAGE_MODE: "watch"}};
const addEventListener = () => {{}};
const rafQueue = [];
let rafCalls = 0;
const requestAnimationFrame = fn => {{ rafCalls++; rafQueue.push(fn); }};
const flushRaf = () => {{ const batch = rafQueue.splice(0); for (const fn of batch) fn(clock); }};

globalThis.location = {{href: "https://civvis.ai/?worker-bake=1", search: "?worker-bake=1"}};
globalThis.OffscreenCanvas = class FakeOffscreenCanvas {{ constructor(w, h) {{ this.width = w; this.height = h; }} }};
const spawned = [];
class FakeWorker {{
  constructor() {{ this.posted = []; this.onmessage = null; spawned.push(this); }}
  postMessage(msg) {{ this.posted.push(msg); }}
  terminate() {{ this.terminated = true; }}
  emit(data) {{ if (this.onmessage) this.onmessage({{data}}); }}
}}
globalThis.Worker = FakeWorker;
const gl = {{
  TEXTURE_CUBE_MAP: 1, TEXTURE_2D: 2, TEXTURE_CUBE_MAP_POSITIVE_X: 100,
  RGBA: 10, UNSIGNED_BYTE: 11, UNPACK_PREMULTIPLY_ALPHA_WEBGL: 12,
  UNPACK_FLIP_Y_WEBGL: 13, UNPACK_SKIP_PIXELS: 14, UNPACK_SKIP_ROWS: 15,
  bindTexture() {{}}, pixelStorei() {{}}, texImage2D() {{}}, texSubImage2D() {{}}, generateMipmap() {{}}, deleteTexture() {{}},
}};
const fake2d = {{setTransform(){{}}, clearRect(){{}}, save(){{}}, restore(){{}}, beginPath(){{}}, rect(){{}}, clip(){{}}, drawImage(){{}}}};
const map = {{
  maxCube: 512, lines: 1, planet: PLANET, readOut: false,
  faceCanvas: {{width: 1, height: 1}}, patchCanvas: {{width: 1, height: 1}},
  faceContext: fake2d, patchContext: fake2d,
  cells: [{{pos: [0, 0], center: [1, 0, 0], ids: [0, 1, 2], nbrs: ["1,0"]}},
          {{pos: [1, 0], center: [1, 0.01, 0], ids: [1, 2, 3], nbrs: ["0,0"]}}],
  cellKeys: ["0,0", "1,0"],
  cellIndex: new Map([["0,0", 0], ["1,0", 1]]),
  trueArea: new Float64Array([0.01, 0.01]),
  trueInradius: new Float64Array([0.05, 0.05]),
  faceCells: [[0, 1], [], [], [], [], []],
  bake: null, closeOn: false,
}};
const PLANET_GPU = {{gl, lost: false, soft: false, map}};
const pcol = () => "#c0392b", jerseyLanes = () => ["#5c1610", "#f5b7b1"], ownerIsCityState = () => false;
const roadProminence = () => 1, planetMap = () => true, planetReady = () => true, tetraNetIsOpen = () => false;
const planetCamera = () => ({{radius: 256 / Math.PI / cam.scale, chart: false}});
const planetEarthCenter = () => [400, 300], skyOnCanvas = () => true, planetGpuMapDeclines = () => "";
const planetViewBasis = () => ({{out: [1, 0, 0], right: [0, 0, -1], up: [0, 1, 0]}});
const planetGpuMapFaceSize = () => 512;
const planetGpuMapFaceGeometry = (m, b, face) => ({{
  reach: 10, byIndex: new Map(face === 0 ? [[0, {{box: [-40, -40, -20, -20]}}], [1, {{box: [20, 20, 40, 40]}}]] : []),
}});
const planetGpuMapFaceEntries = () => [];
function planetGpuMapPaintGround() {{}}
function planetGpuMapPaintFaces(glArg, m, bakeArg) {{
  bakeArg.tiles = state.map.tiles; bakeArg.turn = state.turn; bakeArg.held = falloutHeld; bakeArg.visible = null;
  return 6;
}}
const planetGpuCloseIdle = () => {{}}, planetGpuClose = () => false;
const falloutStrength = (t, turn = state?.turn || 0) => shared.falloutStrength(t, turn, falloutHeld);
const gameFinished = st => Boolean(st && st.finished);
const stateFrameSequence = st => st.turn;
const worldTransitionPending = () => false, handOnCamera = () => false, samePausedSnapshot = () => false;
const heldFinishedWorld = () => 0, adoptTiles = st => st, leanEffects = () => true;
const paintTurnSides = () => {{}}, initAdvancedSettings = () => {{}};
let panelCommits = 0, mapCommits = 0;
const paintTurnPanels = st => {{ panelCommits++; paintedFrame = {{seed: st.seed, turn: st.turn, finished: false, sequence: st.turn}}; clock += 8; }};
const fetched = [];
function fetchJSON(url) {{ fetched.push(url); return new Promise(() => {{}}); }}

function render(st) {{
  state = st;
  TMAP = new Map(st.map.tiles.map(t => [key(t.pos), t]));
  const frame = {{scale: cam.scale, radius: 256 / Math.PI, visible: null, spectator: true, centerX: 400, centerY: 300, basis: planetViewBasis(), sheet: null}};
  planetGpuMapBakeLines(gl, map, frame);
  clock += 12; // heavy enough (> TURN_FITS_MS) to engage two-picture pacing!
  if (mapFirst) {{ mapCommits++; panelsOwed = st; return; }}
  paintedFrame = {{seed: st.seed, turn: st.turn, finished: false, sequence: st.turn}};
}}

{harness}

const mkState = (turn, owner0) => ({{
  seed: 700, turn, spectate: true, view_player: null, finished: false,
  players: [{{id: 0, civ: "Rome"}}],
  map: {{tiles: [{{pos: [0, 0], terrain: "grassland", owner: owner0, road: 0}}, {{pos: [1, 0], terrain: "plains", owner: null, road: 0}}]}},
}});

// Turn 1 synchronous init; sets turnCost = 12 -> turnTakesTwoPictures() = true!
specPending = mkState(1, 0); specFetching = false; flushRaf();
assert.equal(state.turn, 1);
assert.equal(turnTakesTwoPictures(), true, "two-picture pacing active for heavy turns");

// Turn 2 dispatches to worker; worker reply must NOT schedule a competing rAF!
const t2 = mkState(2, 1);
specPending = t2; specFetching = false; flushRaf();
const w = spawned[0];
const msg2 = w.posted.find(m => m.type === "bakePatches");
const rafBeforeReply = rafCalls;
const bm2 = {{closed: 0, close() {{ this.closed++; }}}};
w.emit({{
  type: "baked", worldGen: msg2.worldGen, bakeSeq: msg2.bakeSeq, whole: false, mode: "patches",
  bitmaps: [bm2],
  placements: msg2.patches.map(({{face, rect}}) => ({{face, rect, x: 0, y: 0, width: rect.x1 - rect.x0, height: rect.y1 - rect.y0, bitmapIndex: 0}})),
}});
assert.equal(rafCalls, rafBeforeReply, "worker reply MUST NOT schedule a competing requestAnimationFrame");
assert.equal(rafQueue.length, 1, "only specFrame itself is scheduled");
assert.equal(state.turn, 1, "not committed before specFrame");
assert.equal(specPending, t2, "queued cleanly for specFrame");

// Next specFrame runs picture 1 (map only), NOT acknowledging yet; following specFrame runs picture 2 (panels)!
fetched.length = 0;
flushRaf();
assert.equal(state.turn, 2, "picture 1 renders map on specFrame");
assert.equal(mapCommits, 1);
assert.equal(panelCommits, 0);
assert.equal(bm2.closed, 1, "bitmap closed on picture 1 commit");
assert.equal(fetched.length, 0, "not acknowledged until two-picture panels complete");
flushRaf();
assert.equal(panelCommits, 1, "picture 2 completes panels inside specFrame");
assert.equal(fetched.length, 1, "acknowledged once after complete turn");

// CancelPending must also close and drop any ready bitmaps (no leak on world transitions).
const t3 = mkState(3, 0);
specPending = t3; specFetching = false; flushRaf();
const msg3 = w.posted.at(-1);
const bm3 = {{closed: 0, close() {{ this.closed++; }}}};
w.emit({{type: "baked", worldGen: msg3.worldGen, bakeSeq: msg3.bakeSeq, whole: false, mode: "patches", bitmaps: [bm3], placements: []}});
assert.ok(WORKER_GROUND_BAKE.ready);
workerGroundBakeCancelPending();
assert.equal(WORKER_GROUND_BAKE.ready, null);
assert.equal(bm3.closed, 1, "cancelPending must close ready bitmaps");

// A worker reply arriving while a newer specPending already exists must close its bitmaps and NOT clobber specPending!
const t4 = mkState(4, 1);
const t5Newer = mkState(5, 0);
specPending = t4; specFetching = false; flushRaf();
const msg4 = w.posted.at(-1);
specPending = t5Newer;
const bm4 = {{closed: 0, close() {{ this.closed++; }}}};
const droppedBefore = WORKER_GROUND_BAKE.stats.droppedStale;
w.emit({{type: "baked", worldGen: msg4.worldGen, bakeSeq: msg4.bakeSeq, whole: false, mode: "patches", bitmaps: [bm4], placements: []}});
assert.equal(bm4.closed, 1, "superseded reply bitmap closed immediately");
assert.equal(specPending, t5Newer, "must never clobber newer specPending");
assert.equal(WORKER_GROUND_BAKE.stats.droppedStale, droppedBefore + 1);

console.log("SPECFRAME_ALIGNMENT_OK");
"""
        self.assertEqual(run_node(script).strip(), "SPECFRAME_ALIGNMENT_OK")

    def test_stage3_minimap_look_map_exact_parity_single_worker_and_fallback(self):
        mini_helpers = "\n".join([
            between(APP, "const dot3 =", "const cross3 ="),
            between(APP, "const cross3 =", ";\n") + ";",
            function_src(APP, "planetMiniCellIndex"),
            function_src(APP, "planetPointInsideCell"),
            function_src(APP, "planetMiniCellAt"),
            function_src(SETUP, "planetMiniSeams"),
            between(SETUP, "const PLANET_MINI_LOOK_SIDE =", "// Where every empire's name belongs."),
        ])
        worker_block = SETUP[SETUP.index("// ---- The ground is painted in a worker, beside the page"):]
        script = f"""
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const shared = require({json.dumps(str(SHARED_PATH))});
const workerSource = fs.readFileSync({json.dumps(str(WORKER_PATH))}, "utf8");
globalThis.CIVVIS_GROUND_BAKE = shared;

const key = pos => pos[0] + "," + pos[1];
let DPR = 1, PLANET = null, PLANET_MINI_INDEX = null;
let state = {{seed: 88, turn: 1}}, specPending = null;
const idleCallbacks = [];
globalThis.requestIdleCallback = fn => {{ idleCallbacks.push(fn); }};
globalThis.ImageData = class {{ constructor(w, h) {{ this.width = w; this.height = h; this.data = new Uint8ClampedArray(4 * w * h); }} }};
const AZIMUTHAL_MINI_SQUARE_HALF = Math.acos(-0.6);
const performance = {{now: () => 0}};
let wbOn = true;
globalThis.location = {{get href() {{ return wbOn ? "https://civvis.ai/?worker-bake=1" : "https://civvis.ai/?worker-bake=0"; }}, get search() {{ return wbOn ? "?worker-bake=1" : "?worker-bake=0"; }}}};
const leanEffects = () => false;
globalThis.Worker = class {{}};
globalThis.OffscreenCanvas = class {{ constructor(w, h) {{ this.width = w; this.height = h; }} getContext() {{ return {{}}; }} transferToImageBitmap() {{ return {{close(){{}}}}; }} }};

{mini_helpers}
{worker_block}

// Build an uneven spherical world (864 perturbed cells, same generator as beta/minimap_look_test.py).
let dice = 7;
const chance = () => (dice = (dice * 16807) % 2147483647) / 2147483647;
const N = 12, cellsMap = new Map(), cornersList = [], ids = new Map(), sides = new Map();
const at = (face, a, b) => {{
  const s = Math.tan((a / N - .5) * Math.PI / 2), t = Math.tan((b / N - .5) * Math.PI / 2);
  const p = [[1, s, t], [-1, s, t], [s, 1, t], [s, -1, t], [s, t, 1], [s, t, -1]][face], long = Math.hypot(...p);
  return p.map(v => v / long);
}};
const corner = p => {{
  const name = p.map(v => Math.round(v * 1e6) + 0).join();
  if (!ids.has(name)) {{ ids.set(name, cornersList.length / 3); const q = p.map(v => v + (chance() - .5) * .03), long = Math.hypot(...q); cornersList.push(...q.map(v => v / long)); }}
  return ids.get(name);
}};
for (let face = 0; face < 6; face++) for (let b = 0; b < N; b++) for (let a = 0; a < N; a++) {{
  const cell = {{pos: [face * N + a, b], center: at(face, a + .5, b + .5), nbrs: [],
                ids: [at(face, a, b), at(face, a + 1, b), at(face, a + 1, b + 1), at(face, a, b + 1)].map(corner)}};
  cellsMap.set(key(cell.pos), cell);
  cell.ids.forEach((id, i) => {{ const side = [id, cell.ids[(i + 1) % 4]].sort((p, q) => p - q).join(); (sides.get(side) || sides.set(side, []).get(side)).push([cell, i]); }});
}}
for (const [[one, i], [two, j]] of sides.values()) {{ one.nbrs[i] = key(two.pos); two.nbrs[j] = key(one.pos); }}
PLANET = {{cells: cellsMap, corners: Float64Array.from(cornersList)}};

// 1. Direct bit-for-bit parity between main-thread planetMiniLookMap and shared.buildPlanetMiniLookMap!
const index = planetMiniCellIndex();
for (const _ of planetMiniLookMap(index));
const mainLook = index.look;
const cellsArr = [...PLANET.cells.values()];
const cellKeys = cellsArr.map(c => key(c.pos));
const sharedLook = shared.buildPlanetMiniLookMap(cellsArr, PLANET.corners, cellKeys, PLANET_MINI_LOOK_SIDE);
assert.equal(sharedLook.length, mainLook.length);
assert.deepEqual(sharedLook, mainLook, "Stage 3 buildPlanetMiniLookMap must match planetMiniLookMap bit-for-bit across all 262,144 entries");

// 2. Real ground_bake_worker.js handles buildMiniLook inside the SINGLE existing worker isolate with zero-copy ArrayBuffer transfer!
const outbox = [];
const workerScope = {{
  OffscreenCanvas: globalThis.OffscreenCanvas,
  CIVVIS_GROUND_BAKE: shared,
  postMessage(msg, transfer) {{ outbox.push({{msg, transfer}}); }},
}};
workerScope.self = workerScope; workerScope.globalThis = workerScope;
vm.runInNewContext(workerSource, workerScope);
workerScope.onmessage({{data: {{type: "init", sharedUrl: null}}}});
assert.equal(outbox.pop().msg.type, "ready");
workerScope.onmessage({{
  data: {{
    type: "initWorld", worldGen: 1, seed: 88, cells: cellsArr, corners: PLANET.corners, cellKeys,
    trueArea: new Float64Array(cellsArr.length), trueInradius: new Float64Array(cellsArr.length),
    faceCells: [[], [], [], [], [], []], tiles: [], volcanoFeatures: [],
  }},
}});
assert.equal(outbox.pop().msg.type, "worldReady");

// Coordinator wiring: request miniLook, verify idle slices pause while worker runs, verify transfer & exact install!
index.look = null; index.lookFor = null;
const posted = [];
const fakeW = {{
  postMessage(msg) {{ posted.push(msg); workerScope.onmessage({{data: msg}}); }},
  terminate() {{}},
}};
WORKER_GROUND_BAKE.worker = fakeW;
WORKER_GROUND_BAKE.worldGen = 1;
WORKER_GROUND_BAKE.syncedWorldGen = 1;
WORKER_GROUND_BAKE.syncedPlanet = PLANET;
WORKER_GROUND_BAKE.syncedCellCount = cellsArr.length;
WORKER_GROUND_BAKE.syncedFirstCell = cellsArr[0];
WORKER_GROUND_BAKE.miniLookGen = -1;
WORKER_GROUND_BAKE.miniLookPending = null;

// Start planetMiniLookSoon while worker is already synced: delegates directly to single worker with zero main-thread idle slices!
const proj = {{kind: "globe", width: 100, height: 100, centerX: 50, centerY: 50, half: 48, basis: {{out: [0,0,1], right: [1,0,0], up: [0,1,0]}}}};
planetMiniLookSoon(index, proj, 100, 100);
assert.equal(idleCallbacks.length, 0, "no main-thread idle slices scheduled when worker takes buildMiniLook");
assert.equal(posted.length, 1);
assert.equal(posted[0].type, "buildMiniLook");
const reply = outbox.pop();
assert.equal(reply.msg.type, "miniLookReady");
assert.equal(reply.transfer.length, 1);
assert.equal(reply.transfer[0], reply.msg.look.buffer, "Uint16Array buffer transferred zero-copy");
assert.deepEqual(reply.msg.look, mainLook, "worker miniLookReady matches main-thread bit-for-bit");

workerGroundBakeOnMessage({{data: reply.msg}});
assert.equal(index.look, reply.msg.look, "installed cleanly on PLANET_MINI_INDEX");
assert.equal(WORKER_GROUND_BAKE.stats.miniLookCompleted, 1);

// 3. Stale miniLookReady after world reset is dropped safely!
index.look = null;
WORKER_GROUND_BAKE.worldGen = 2;
workerGroundBakeOnMessage({{data: reply.msg}});
assert.equal(index.look, null, "stale worldGen miniLookReady must be ignored");
assert.equal(WORKER_GROUND_BAKE.stats.miniLookDropped, 1);

// 4. Worker failure falls back gracefully to main-thread planetMiniLookSoon!
index.look = null; index.lookFor = [proj, 100, 100]; index.lookWorkerGen = 2;
WORKER_GROUND_BAKE.miniLookPending = {{worldGen: 2, index}};
WORKER_GROUND_BAKE.worker = fakeW;
workerGroundBakeFail("simulated worker crash");
assert.equal(idleCallbacks.length, 1, "worker failure resumes main-thread planetMiniLookSoon fallback");
while (idleCallbacks.length) idleCallbacks.shift()();
assert.deepEqual(index.look, mainLook, "fallback completes bit-for-bit identical look map");

// 5. Disabled (?worker-bake=0) falls back directly to main-thread planetMiniLookSoon!
wbOn = false; WORKER_GROUND_BAKE.failed = false; index.look = null; index.lookFor = null;
assert.equal(workerGroundBakeRequestMiniLook(index), false);
planetMiniLookSoon(index, proj, 100, 100);
assert.equal(idleCallbacks.length, 1);
while (idleCallbacks.length) idleCallbacks.shift()();
assert.deepEqual(index.look, mainLook);

console.log("STAGE3_MINILOOK_OK");
"""
        self.assertEqual(run_node(script).strip(), "STAGE3_MINILOOK_OK")


if __name__ == "__main__":
    unittest.main(verbosity=2)
