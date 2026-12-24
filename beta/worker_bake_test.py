#!/usr/bin/env python3
"""Hermetic parity, complete-frame, and memory-release tests for `?worker-bake=1`.

Stage 1 of `docs/VIEWER_SMOOTHNESS.md` moves globe ground-patch painting
(`planetGpuMapPaintGround`) into a dedicated Web Worker
(`web/assets/ground_bake_worker.js`) sharing pure painters
(`web/assets/ground_bake_shared.js`) over `OffscreenCanvas` -> `ImageBitmap` ->
`texSubImage2D`, opt-in behind `?worker-bake=1` (default OFF).

These tests run the shipping JavaScript files in Node to prove:
1. Default mode (no `?worker-bake=1`) spawns zero workers and is 100% unchanged.
2. Under `?worker-bake=1`, every Canvas 2D draw call emitted by both the pure
   shared module and the worker matches the main-thread `planetGpuMapPaintGround`
   identically across all 10 layers and multi-turn dirty patches (zero drift).
3. Complete-frame invariant: while a worker bake is in flight, `paintedQuery()`
   is not acknowledged and the previous turn stays presented; once the matching
   `ImageBitmap` returns, `texSubImage2D` uploads, bitmaps close, and the turn
   commits atomically; stale `worldGen` / `bakeSeq` responses are dropped safely;
   worker errors fall back cleanly to synchronous main-thread painting without
   stalling.
4. World-end resets and oversized patch sheets release worker `OffscreenCanvas`
   memory cleanly, and cache-busting versions both new assets with zero strangers.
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
    drawImage(img, x, y, w, h) {
      rec("drawImage", img && img._tag ? img._tag : "sprite", x, y, w, h);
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
  {{name: "survey-no-detail",         scale: 0.20, radius: 120, spectator: true,  visible: null, lens: "terrain", held: []}},
  {{name: "far-below-sky-markers",    scale: 0.15, radius: 40,  spectator: true,  visible: null, lens: "terrain", held: []}},
];

for (const sc of scenarios) {{
  const tiles = makeTiles(42);
  state = {{turn: 42, map: {{tiles}}}};
  TMAP = new Map(tiles.map(t => [key(t.pos), t]));
  mapLens = sc.lens;
  falloutHeld = new Set(sc.held);
  const entries = planetGpuMapFaceEntries(map, geometry, null);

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
    this._tag = (w === 64 && h === 64) ? "fallout-glow" : "sheet";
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
console.log("PARITY_OK");
"""
        self.assertEqual(run_node(test_script).strip(), "PARITY_OK")


@unittest.skipUnless(NODE, "needs node to run viewer scripts")
class WorkerBakeCompleteFrameTests(unittest.TestCase):
    def _coordinator_harness(self) -> str:
        worker_block = SETUP[SETUP.index("// ---- Opt-in OffscreenCanvas worker ground-patch bake"):]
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

    def test_default_off_complete_frame_stale_drop_error_fallback_and_reset(self):
        harness = self._coordinator_harness()
        script = f"""
const assert = require("node:assert/strict");
const key = pos => pos[0] + "," + pos[1];
const VIEWER_ID = "test-viewer";
const reasoningLog = {{cursor: 0}};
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
let currentUrl = "https://civvis.ai/";
globalThis.location = {{get href() {{ return currentUrl; }}}};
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
  if (workerGroundBakeHold(st, recordChronicle, accepting)) return;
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

// ---- 1. Default OFF (no ?worker-bake=1): ZERO workers spawned, synchronous path 100% unchanged ----
assert.equal(workerGroundBakeEnabled(), false);
const s1 = makeWorldState(100, 1, 0);
render(s1);
const s2Default = makeWorldState(100, 2, 1);
render(s2Default);
assert.equal(spawnedWorkers.length, 0, "default mode must spawn zero workers");
assert.equal(paintedFrame.turn, 2);
assert.equal(mainPaintCalls, 1, "default mode paints dirty ground synchronously on main thread");

// Also verify unsupported browser (no OffscreenCanvas) stays disabled even with ?worker-bake=1
currentUrl = "https://civvis.ai/?worker-bake=1";
const savedOC = globalThis.OffscreenCanvas;
globalThis.OffscreenCanvas = undefined;
assert.equal(workerGroundBakeEnabled(), false, "unsupported OffscreenCanvas must disable worker bake");
globalThis.OffscreenCanvas = savedOC;
assert.equal(workerGroundBakeEnabled(), true);

// ---- 2. Under ?worker-bake=1: Complete-frame hold & atomic commit ----
// Reset state to Turn 1 of seed 200 (Turn 1 builds initial bake synchronously).
state = null; map.bake = null; paintedFrame = null; glLog.length = 0;
presentedTurns.length = 0; fetchedQueries.length = 0; mainPaintCalls = 0;
const w200t1 = makeWorldState(200, 1, 0);
render(w200t1);
assert.equal(spawnedWorkers.length, 0, "first turn builds initial bake before incremental worker bake");
assert.equal(paintedFrame.turn, 1);

// Feed Turn 2 through the real specFrame loop across multiple rAF ticks!
const w200t2 = makeWorldState(200, 2, 1);
specPending = w200t2;
specFetching = false;
fetchedQueries.length = 0;
clock += 20;
flushRaf(); // specFrame pops specPending -> render(w200t2) -> workerGroundBakeHold dispatches & holds!
assert.equal(spawnedWorkers.length, 1, "worker spawned lazily on first dirty turn under ?worker-bake=1");
const worker = spawnedWorkers[0];
assert.equal(worker.posted[0].type, "init");
assert.ok(worker.posted[0].sharedUrl.endsWith("/assets/ground_bake_shared.js"));
assert.equal(worker.posted[1].type, "initWorld");
assert.equal(worker.posted[2].type, "bakePatches");
assert.equal(workerGroundBakePending(), true, "Turn 2 bake must be pending");

// COMPLETE-FRAME INVARIANT across subsequent animation frames while worker bake is in flight:
for (let idleTick = 0; idleTick < 3; idleTick++) {{
  clock += 16.7;
  flushRaf();
  assert.equal(state.turn, 1, `frame ${{idleTick}}: previous turn stays presented while worker bakes`);
  assert.equal(paintedFrame.turn, 1, `frame ${{idleTick}}: paintedFrame MUST NOT advance before ImageBitmap arrives`);
  assert.match(paintedQuery(), /\\?painted=1&world=200/, "paintedQuery must still acknowledge Turn 1 only");
  assert.equal(fetchedQueries.length, 0, `frame ${{idleTick}}: specFrame must NOT call specFetch while worker bake is pending`);
}}
specFetch();
assert.equal(fetchedQueries.length, 0, "direct specFetch must also be suppressed while worker bake is pending");

// Stale response with wrong bakeSeq is dropped and its bitmap is closed!
const staleSeqBitmap = {{width: 512, height: 512, closed: false, close() {{ this.closed = true; }}}};
worker.emit({{
  type: "baked",
  worldGen: worker.posted[2].worldGen,
  bakeSeq: worker.posted[2].bakeSeq + 99,
  whole: false,
  bitmaps: [staleSeqBitmap],
  placements: [],
}});
assert.equal(staleSeqBitmap.closed, true, "stale bakeSeq bitmap must be closed immediately");
assert.equal(WORKER_GROUND_BAKE.stats.droppedStale, 1);
assert.equal(state.turn, 1, "stale response must not commit Turn 2");

// Matching response arrives -> schedules rAF commit -> uploads via texSubImage2D & commits Turn 2 atomically!
const t2Bitmap = {{width: 512, height: 512, closed: false, close() {{ this.closed = true; }}}};
const t2Patch = worker.posted[2].patches[0];
glLog.length = 0;
worker.emit({{
  type: "baked",
  worldGen: worker.posted[2].worldGen,
  bakeSeq: worker.posted[2].bakeSeq,
  whole: false,
  bitmaps: [t2Bitmap],
  placements: [{{
    face: t2Patch.face, rect: t2Patch.rect,
    x: 0, y: 0, width: t2Patch.rect.x1 - t2Patch.rect.x0, height: t2Patch.rect.y1 - t2Patch.rect.y0,
    wholeFace: false, bitmapIndex: 0,
  }}],
}});
// Still not committed until rAF tick:
assert.equal(state.turn, 1);
flushRaf();
// Now committed atomically!
assert.equal(state.turn, 2, "Turn 2 committed after ImageBitmap returned");
assert.equal(paintedFrame.turn, 2, "paintedFrame advanced only after atomic commit");
assert.match(paintedQuery(), /\\?painted=2&world=200/, "paintedQuery now acknowledges Turn 2");
assert.equal(t2Bitmap.closed, true, "transferred ImageBitmap closed immediately after texSubImage2D");
assert.equal(mainPaintCalls, 0, "main-thread ground painter was bypassed by worker ImageBitmap");
assert.equal(glLog.filter(e => e.op === "texSubImage2D").length, 1, "texSubImage2D uploaded worker ImageBitmap");
assert.equal(glLog.at(-1).op, "generateMipmap");
assert.equal(fetchedQueries.length, 1, "specFetch acknowledged Turn 2 and asked for Turn 3");
assert.match(fetchedQueries[0], /\\?painted=2&world=200/);

// ---- 3. Safari map.readOut = true upload path ----
map.readOut = true;
specFetching = false; fetchedQueries.length = 0; glLog.length = 0;
const w200t3 = makeWorldState(200, 3, 0);
render(w200t3);
assert.equal(workerGroundBakePending(), true);
const t3Msg = worker.posted.at(-1);
assert.equal(t3Msg.type, "bakePatches");
const t3Bitmap = {{width: 512, height: 512, closed: false, close() {{ this.closed = true; }}}};
const t3Patch = t3Msg.patches[0];
worker.emit({{
  type: "baked", worldGen: t3Msg.worldGen, bakeSeq: t3Msg.bakeSeq, whole: false,
  bitmaps: [t3Bitmap],
  placements: [{{face: t3Patch.face, rect: t3Patch.rect, x: 0, y: 0, width: t3Patch.rect.x1 - t3Patch.rect.x0, height: t3Patch.rect.y1 - t3Patch.rect.y0, wholeFace: false, bitmapIndex: 0}}],
}});
flushRaf();
assert.equal(state.turn, 3);
assert.equal(t3Bitmap.closed, true);
assert.equal(glLog.filter(e => e.op === "texSubImage2D_readOut").length, 1);
map.readOut = false;

// ---- 4. World-end reset drops stale worldGen response & posts resetWorld ----
specFetching = false; fetchedQueries.length = 0;
const w200t4 = makeWorldState(200, 4, 1);
render(w200t4);
const oldWorldGen = worker.posted.at(-1).worldGen;
const oldBakeSeq = worker.posted.at(-1).bakeSeq;
assert.equal(workerGroundBakePending(), true);

// World ends -> render finished Turn 5 synchronously, resetWorld sent!
const w200End = makeWorldState(200, 5, 1, {{finished: true}});
render(w200End);
assert.equal(state.turn, 5);
assert.equal(worker.posted.at(-1).type, "resetWorld", "finished world must send resetWorld to release worker canvas memory");
assert.ok(WORKER_GROUND_BAKE.worldGen > oldWorldGen);

// Late response from the previous worldGen MUST be discarded safely!
const staleWorldBitmap = {{width: 512, height: 512, closed: false, close() {{ this.closed = true; }}}};
glLog.length = 0;
worker.emit({{type: "baked", worldGen: oldWorldGen, bakeSeq: oldBakeSeq, whole: false, bitmaps: [staleWorldBitmap], placements: []}});
assert.equal(staleWorldBitmap.closed, true, "stale worldGen bitmap must be closed");
assert.equal(glLog.length, 0, "stale worldGen must never upload to WebGL");
assert.equal(state.turn, 5, "stale worldGen must not rewind state");

// ---- 5. Worker failure falls back cleanly to main-thread sync bake without stalling ----
const w300t1 = makeWorldState(300, 1, 0);
render(w300t1);
assert.equal(state.seed, 300);
specFetching = false; fetchedQueries.length = 0; mainPaintCalls = 0;
const w300t2 = makeWorldState(300, 2, 1);
render(w300t2);
assert.equal(workerGroundBakePending(), true);
assert.equal(state.turn, 1, "still held while Turn 2 is in worker");

// Simulate worker crash!
worker.emitError("simulated OffscreenCanvas OOM");
assert.equal(worker.terminated, true, "failed worker must be terminated");
assert.equal(WORKER_GROUND_BAKE.failed, true);
assert.equal(workerGroundBakePending(), false, "no longer stalled pending");
assert.equal(state.turn, 2, "Turn 2 committed via synchronous main-thread fallback");
assert.equal(paintedFrame.turn, 2, "paintedFrame advanced via fallback");
assert.equal(mainPaintCalls, 1, "main-thread planetGpuMapPaintGround ran as fallback");
assert.equal(fetchedQueries.length, 1, "specFetch resumed cleanly after fallback");

// Subsequent Turn 3 runs directly on main thread with zero new worker spawns!
const countBefore = spawnedWorkers.length;
const w300t3 = makeWorldState(300, 3, 0);
render(w300t3);
assert.equal(spawnedWorkers.length, countBefore, "no worker respawn after failure");
assert.equal(state.turn, 3);
assert.equal(mainPaintCalls, 2);

console.log("COMPLETE_FRAME_OK");
"""
        self.assertEqual(run_node(script).strip(), "COMPLETE_FRAME_OK")


class WorkerBakeAssetWiringTests(unittest.TestCase):
    def test_only_a_page_asked_to_use_the_worker_fetches_the_painters(self):
        fetched = lambda address: json.loads(run_node(
            f"const location = {{href: {json.dumps(address)}}}, asked = [];"
            "const document = {createElement: tag => ({tag}), head: {append(...given) { asked.push(...given); }}};"
            + between(SETUP, "const WORKER_GROUND_BAKE_SCRIPT", "function workerGroundBakeEnsure()")
            + "console.log(JSON.stringify(asked));"))
        for address in ("https://www.civvis.ai/", "https://www.civvis.ai/test/?worker-bake=0", "https://www.civvis.ai/debugger?seed=4"):
            self.assertEqual(fetched(address), [], address)
        self.assertEqual(fetched("https://www.civvis.ai/?worker-bake=1"),
                         [{"tag": "script", "src": "https://www.civvis.ai/assets/ground_bake_shared.js"}])

    def test_server_and_html_and_cache_bust_wire_both_new_assets(self):
        self.assertTrue(SHARED_PATH.is_file())
        self.assertTrue(WORKER_PATH.is_file())
        self.assertNotIn("ground_bake", INDEX_HTML,
                         "neither script may be named by the page: a visit that did not ask for the worker would download it")
        self.assertIn('include_str!("../web/assets/ground_bake_shared.js")', SERVER_RS)
        self.assertIn('include_str!("../web/assets/ground_bake_worker.js")', SERVER_RS)
        self.assertIn('("GET", "/assets/ground_bake_shared.js")', SERVER_RS)
        self.assertIn('("GET", "/assets/ground_bake_worker.js")', SERVER_RS)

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


if __name__ == "__main__":
    unittest.main(verbosity=2)
