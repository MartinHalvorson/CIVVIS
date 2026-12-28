// What a build bakes for a first visit, and what it does not (run by
// bake_openings_test.py).
//
// A build bakes where a world starts and none of its play: no turn is
// recorded, by this script or for any shim (operator 2026-12-09: "we don't
// want a recording ... nothing from a precomputed recording"). Held here
// three ways: the script has nothing left that records a turn, the bank it
// writes for a lane names no recording whatever that lane's shim would read,
// and `shim.js` has nothing left that would hand one over.
//
// And the simulator's other pages: the request each posts for its world is
// read out of `shim.js` itself, and a world is baked only off an engine that
// makes it, and opens it the same way for a page that waits and one that
// does not.
//
// And the grid of a globe, which a file has only the seams of: what the shim
// makes of them is the engine's grid, number for number, for globes of every
// size, and a grid it does not make again is baked as the engine wrote it.
//
// And the brotli copies the site sends in the bank's files' place: each is
// its file's text exactly, a folder has all of them or none, and the copy
// sees further back than gzip can, which is what it is for.

import assert from "node:assert/strict";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";
import * as bake from "./bake_openings.mjs";
import { answersRead, brotliCopy, brotliName, globeGridOf, gridSeams, rawOpening, withSeams, modeOpening, modeRequests, modesWithEyes, writeBrotliCopies } from "./bake_openings.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const shimSource = fs.readFileSync(path.join(here, "shim.js"), "utf8");
const bakeSource = fs.readFileSync(path.join(here, "bake_openings.mjs"), "utf8");

const text = (value) => JSON.stringify(value);

// ------------------------------------------------------------ no recording

// Nothing here records a turn: the functions that did are gone, no file of
// turns is named, and the bank is written without one.
for (const gone of ["recording", "firstTurns", "modeTurns", "patchReader", "difference"]) {
  assert.equal(bake[gone], undefined, `bake_openings.mjs still has ${gone}, which recorded a world's turns`);
}
assert.ok(!/\.turns\./.test(bakeSource), "bake_openings.mjs names a file of a world's turns");
assert.ok(!/bank\.turns|turns\s*:/.test(bakeSource), "bake_openings.mjs writes turns into the bank");
// And the page has nothing that would hand one over: no reader of a
// recorded frame, no address of a recording, no frame from anywhere but
// its engine.
for (const gone of ["opening-turns-patch", "patchedFrame", "playedAhead", "playRecorded", ".turns.json", "First turns from"]) {
  assert.ok(!shimSource.includes(gone), `shim.js still has ${gone}`);
}

// ------------------------------------------------------- the other pages

// Every page of the simulator with an address of its own has a request, as
// the text `shim.js` posts for it (`OPENING_PRESET` with nothing linked).
const requests = modeRequests(shimSource);
assert.deepEqual(Object.keys(requests).sort(), ["fronts", "moneyball", "play", "strange", "tomorrow", "worldsend"]);
assert.equal(requests.play, '{"spectate":false,"map_topology":"flat","force":true}');
assert.equal(requests.tomorrow,
  '{"spectate":false,"num_players":2,"map_script":"continents","map_topology":"flat","force":true}');
assert.equal(requests.moneyball, requests.strange, "pages that ask for the same world share its file");
assert.equal(JSON.parse(requests.fronts).spectate, true);
assert.equal(JSON.parse(requests.fronts).victory_conditions.domination, true);
// A shim that does not say what its pages open on has none.
assert.deepEqual(modeRequests("const OPENING_BANK = null;\n"), {});
assert.deepEqual(modeRequests(shimSource.replace("// <mode-worlds>", "//")), {});

// A stand-in engine with a world of its own once it is asked for one: a
// city-state in its first seat and two civilizations after it, seen from
// above until it is told whose eyes. `refuses` answers the request with an
// error; `fickle` opens another world when the page's reads come in the
// order of a page that does not wait; `minors` is a world of city-states
// alone, `blind` an engine that shows no world through a seat's eyes, and
// `above` one that says it does and goes on showing the world from above.
function pageEngine({ refuses = false, fickle = false, minors = false, blind = false, above = false } = {}) {
  let made = null;
  let ranEarly = false;
  let eyes;
  const asked = [];
  const ask = (method, target, body, seed) => {
    asked.push(`${method} ${target}`);
    if (target === "/new") {
      made = JSON.parse(body);
      return Buffer.from(text(refuses ? { error: "no such map" } : { seed, turn: 1, players: [
        { id: 0, is_minor: true }, { id: 3, is_minor: minors }, { id: 5, is_minor: minors }] }));
    }
    if (target === "/view") {
      if (blind) return Buffer.from(text({ seed, turn: 1, error: "no such player" }));
      if (!above) eyes = JSON.parse(body).player;
      return Buffer.from(text({ seed, turn: 1, view_player: eyes }));
    }
    if (target === "/runtime" && made) ranEarly = true;
    if (target.startsWith("/state")) {
      return Buffer.from(text({ seed, turn: 1, spectate: made ? made.spectate : true, map: made && made.map_topology,
        view_player: eyes, fickle: fickle && !ranEarly ? "another world" : undefined }));
    }
    if (target === "/rules") return Buffer.from(text({ rules: made && made.map_topology }));
    if (target === "/gene-program") return Buffer.from(text({ genes: true }));
    return Buffer.from("{}");
  };
  return { ask, asked };
}
const hold = { between_game_countdown_ms: 5000 };
const first = pageEngine();
const second = pageEngine();
const world = modeOpening(first.ask, second.ask, 91, requests.play, hold);
assert.deepEqual(JSON.parse(world.state.toString("utf8")), { seed: 91, turn: 1, spectate: false, map: "flat" });
assert.deepEqual(JSON.parse(world.rules.toString("utf8")), { rules: "flat" });
// The world is asked for before anything else, by both.
assert.equal(first.asked[0], "POST /new");
assert.equal(second.asked[0], "POST /new");
assert.throws(() => modeOpening(pageEngine({ refuses: true }).ask, pageEngine().ask, 91, requests.play, hold),
  /did not make the world/);
assert.throws(() => modeOpening(pageEngine({ fickle: true }).ask, pageEngine({ fickle: true }).ask, 91, requests.play, hold),
  /the same way twice/);
// A page that watches from above, or plays, is told nothing of eyes.
assert.ok(!first.asked.includes("POST /view") && !second.asked.includes("POST /view"));
assert.equal(world.view, undefined);

// The pages that watch their world as its first civilization sees it: Three
// Fronts, and no page of a shim that does not say.
assert.deepEqual(modesWithEyes(shimSource), ["fronts"]);
assert.deepEqual(modesWithEyes("const OPENING_BANK = null;\n"), []);
assert.deepEqual(modesWithEyes(shimSource.replace("function modeEyes(mode)", "function modeEyesOnce(mode)")), []);
// Such a page's world is baked as that civilization sees it: both engines
// are told whose eyes straight after the request that makes the world, and
// it is the first seat that is a civilization's.
const seeing = pageEngine();
const seeingAgain = pageEngine();
const seen = modeOpening(seeing.ask, seeingAgain.ask, 92, requests.fronts, hold, true);
assert.equal(seen.view, 3);
assert.equal(JSON.parse(seen.state.toString("utf8")).view_player, 3);
assert.deepEqual(seeing.asked.slice(0, 2), ["POST /new", "POST /view"]);
assert.deepEqual(seeingAgain.asked.slice(0, 2), ["POST /new", "POST /view"]);
assert.throws(() => modeOpening(pageEngine({ minors: true }).ask, pageEngine().ask, 92, requests.fronts, hold, true),
  /no civilization to watch through/);
assert.throws(() => modeOpening(pageEngine({ blind: true }).ask, pageEngine().ask, 92, requests.fronts, hold, true),
  /through a civilization's eyes/);
assert.throws(() => modeOpening(pageEngine({ above: true }).ask, pageEngine({ above: true }).ask, 92, requests.fronts, hold, true),
  /not seen through its first civilization's eyes/);

// The page asks for the gene program in between, so both engines are asked it.
assert.ok(first.asked.includes("GET /gene-program") && second.asked.includes("GET /gene-program"));

// A file holds what its own lane's shim reads, and nothing else. This script
// bakes for both lanes, and the stable one runs the shim of the last
// promotion: a file without the gene program is one a shim from before
// 2026-12-25 draws nothing from, and then no publish passes, a promotion
// neither.
const fileOf = (shim) => JSON.parse(rawOpening(world, globeGridOf(shim), answersRead(shim)).toString("utf8"));
assert.deepEqual(Object.keys(fileOf(shimSource)), ["state", "rules", "state_bytes"]);
assert.equal(fileOf(shimSource).state_bytes, world.state.length);
const before = `
      .then((opening) => (opening && opening.state && opening.rules && opening.gene_program ? opening : null))
    return { seed: Number(seed), read, left: new Set(["state", "rules", "gene_program"]), view };`;
assert.deepEqual(fileOf(before), {
  state: { seed: 91, turn: 1, spectate: false, map: "flat" }, rules: { rules: "flat" }, gene_program: { genes: true } });
assert.deepEqual(answersRead("const OPENING_BANK = null;\n"), ["state", "rules", "gene_program"]);
assert.throws(() => answersRead('left: new Set(["state", "clock"])'), /reads clock/);

// ------------------------------------------------------- the globe's grid

// A globe's grid as the engine builds and says it (`build_solid` in
// crates/civvis-foundation/src/sphere.rs, `planet_geometry` in src/obs.rs):
// ten rhombi of points welded along their edges, each point's neighbours in
// their order round it, and a corner between every two of those.
function engineGrid(n) {
  const unit = (p) => { const length = Math.hypot(...p); return p.map((v) => v / length); };
  const solid = [[0, 0, 1]], ring = Math.atan(0.5);
  for (const [from, side] of [[0, 1], [36, -1]]) {
    for (let k = 0; k < 5; k++) {
      const turn = (72 * k + from) * Math.PI / 180;
      solid.push([Math.cos(ring) * Math.cos(turn), Math.cos(ring) * Math.sin(turn), side * Math.sin(ring)]);
    }
  }
  solid.push([0, 0, -1]);
  const upper = (k) => 1 + k % 5, lower = (k) => 6 + k % 5, five = [0, 1, 2, 3, 4];
  const rhombi = [...five.map((c) => [lower(c), upper(c), upper(c + 1), 0]), ...five.map((c) => [upper(c + 1), lower(c), lower(c + 1), 11])];
  const points = [], edge = [], place = [], near = [];
  const blend = (w, p) => unit([0, 1, 2].map((axis) => w[0] * p[0][axis] + w[1] * p[1][axis] + w[2] * p[2][axis]));
  const blocks = rhombi.map((rhombus) => {
    const [a, b, c, d] = rhombus.map((at) => solid[at]), block = [];
    for (let u = 0; u <= n; u++) {
      block.push([]);
      for (let v = 0; v <= n; v++) {
        const point = u + v <= n ? blend([n - u - v, u, v], [a, b, c]) : blend([n - v, n - u, u + v - n], [b, c, d]);
        const rim = u % n === 0 || v % n === 0;
        let id = rim ? edge.find((at) => Math.hypot(...points[at].map((q, axis) => q - point[axis])) < 1e-6) : undefined;
        if (id === undefined) { id = points.push(point) - 1; near.push([]); if (rim) edge.push(id); }
        block[u].push(id);
      }
    }
    return block;
  });
  const axial = (column, row) => [column - (row - (row & 1)) / 2, row];
  blocks.forEach((block, at) => {
    for (let u = 1; u <= n; u++) for (let v = 0; v < n; v++) place[block[u][v]] = axial((at % 5) * n + u - 1, 1 + Math.floor(at / 5) * n + v);
    for (let u = 0; u <= n; u++) for (let v = 0; v <= n; v++) {
      for (const [du, dv] of [[1, 0], [1, -1], [0, -1], [-1, 0], [-1, 1], [0, 1]]) {
        const other = block[u + du]?.[v + dv], mine = near[block[u][v]];
        if (other !== undefined && other !== block[u][v] && !mine.includes(other)) mine.push(other);
      }
    }
  });
  points.forEach((point, id) => { place[id] ??= axial(0, point[2] > 0 ? 0 : 2 * n + 1); });
  const cells = [], corners = [], seen = new Map();
  for (const id of points.map((_, at) => at).sort((a, b) => place[a][0] - place[b][0] || place[a][1] - place[b][1])) {
    const c = points[id], east = Math.abs(c[2]) > 0.999999 ? [1, 0, 0] : unit([-c[1], c[0], 0]);
    const north = [c[1] * east[2] - c[2] * east[1], c[2] * east[0] - c[0] * east[2], c[0] * east[1] - c[1] * east[0]];
    const along = (p, way) => way.reduce((sum, v, axis) => sum + v * (p[axis] - c[axis]), 0);
    const round = near[id].map((at) => points[at]).map((p) => [Math.atan2(along(p, north), along(p, east)), p]).sort((a, b) => a[0] - b[0]);
    cells.push([...place[id], ...round.map(([, b], at) => {
      const a = round.at(at - 1)[1], corner = unit([0, 1, 2].map((axis) => c[axis] + a[axis] + b[axis])).map((v) => Math.round(v * 10000) + 0);
      if (!seen.has(String(corner))) { seen.set(String(corner), seen.size); corners.push(...corner); }
      return seen.get(String(corner));
    })]);
  }
  return { cells, corners, frequency: n, scale: 10000 };
}
const grid = globeGridOf(shimSource);
for (const n of [2, 3, 6, 13, 18]) {
  const whole = engineGrid(n);
  assert.equal(whole.cells.length, 10 * n * n + 2);
  assert.deepEqual(grid({ frequency: n, scale: 10000, seams: gridSeams(whole.cells) }), whole, `a globe divided ${n} times`);
}
// In a file: the seams in the grid's place, and not a byte more changed. The
// engine writes its scale as `10000.0`.
const globe = engineGrid(6);
const saidOf = (planet) => Buffer.from(`{"map":{"height":14,"planet":${planet},"script":"planet"},"pace":1.50,"seed":7}`);
const engines = saidOf(text(globe).replace('"scale":10000', '"scale":10000.0'));
const lighter = withSeams(engines, grid);
assert.equal(lighter.toString("utf8"), saidOf(text({ frequency: 6, scale: 10000, seams: gridSeams(globe.cells) })).toString("utf8"));
// What the page is handed is what the engine says, to the order of its keys
// (`?opening=check`).
const read = JSON.parse(lighter.toString("utf8"));
read.map.planet = grid(read.map.planet);
assert.equal(text(read), text(JSON.parse(engines.toString("utf8"))));
// A grid the shim makes otherwise, one that is not the first thing called a
// planet, a solid with faces, a flat world, and a shim from before this: as
// the engine said it.
const other = structuredClone(globe);
other.corners[7] += 1;
const hidden = Buffer.from(engines.toString("utf8").replace("{", '{"asked":{"planet":{"size":6}},'));
for (const [state, maker] of [[saidOf(text(other)), grid], [hidden, grid], [saidOf(text({ ...globe, solid: "tetrahedron" })), grid],
  [Buffer.from('{"map":{"height":14},"seed":7}'), grid], [engines, globeGridOf("const OPENING_BANK = null;\n")]]) {
  assert.equal(withSeams(state, maker), state);
}

// ------------------------------------------------------- the brotli copies

const packed = zlib.gzipSync(Buffer.from(text({ state: { seed: 78, tiles: Array(400).fill({ t: 0 }) }, rules: {} })), { level: 9 });
const copied = await brotliCopy(packed);
assert.ok(zlib.brotliDecompressSync(copied).equals(zlib.gunzipSync(packed)), "a copy is its file's text");
assert.ok(copied.equals(await brotliCopy(packed)), "and the same bytes each time it is made");
await assert.rejects(brotliCopy(Buffer.from("not gzip")));
// What gzip cannot see: the same 100 KB said twice. Gzip looks 32 KB back
// and writes it out twice; the copy writes it once.
const said = Array.from({ length: 800 }, (_, at) => crypto.createHash("sha512").update(`tile ${at}`).digest("hex")).join("");
const twice = zlib.gzipSync(Buffer.from(text({ frames: [said, said] })), { level: 9 });
assert.ok((await brotliCopy(twice)).length < twice.length * 0.6,
  `${(await brotliCopy(twice)).length} bytes in brotli of ${twice.length} in gzip`);

assert.equal(brotliName("77.json.gz"), "77.json.br");
assert.equal(brotliName("0123456789ab-77.json.gz"), "0123456789ab-77.json.br");
for (const other of ["77.json.br", "77.json", "notes.txt", "77.bin.gz"]) assert.equal(brotliName(other), null, other);

const bank = fs.mkdtempSync(path.join(os.tmpdir(), "civvis-bank-"));
try {
  const opening = zlib.gzipSync(Buffer.from(text({ state: { seed: 77 }, rules: {} })), { level: 9 });
  fs.writeFileSync(path.join(bank, "77.json.gz"), opening);
  fs.writeFileSync(path.join(bank, "0123456789ab-78.json.gz"), packed);
  fs.writeFileSync(path.join(bank, "aside.txt"), "no file of the bank");
  const wrote = await writeBrotliCopies(bank);
  assert.deepEqual(fs.readdirSync(bank).sort(),
    ["0123456789ab-78.json.br", "0123456789ab-78.json.gz", "77.json.br", "77.json.gz", "aside.txt"]);
  assert.ok(fs.readFileSync(path.join(bank, "0123456789ab-78.json.br")).equals(copied));
  assert.ok(zlib.brotliDecompressSync(fs.readFileSync(path.join(bank, "77.json.br"))).equals(zlib.gunzipSync(opening)));
  assert.deepEqual(wrote, { files: 2, bytes: copied.length + fs.statSync(path.join(bank, "77.json.br")).size });
  // All of them or none: one file that cannot be copied takes the others'
  // copies with it, the ones an earlier pass wrote included.
  fs.writeFileSync(path.join(bank, "79.json.gz"), "not gzip");
  await assert.rejects(writeBrotliCopies(bank));
  assert.deepEqual(fs.readdirSync(bank).sort(), ["0123456789ab-78.json.gz", "77.json.gz", "79.json.gz", "aside.txt"]);
} finally {
  fs.rmSync(bank, { recursive: true, force: true });
}

console.log("no recording: the bake records no turn and shim.js has nothing that would hand one over");
console.log("the other pages' worlds: asked for as shim.js asks, and baked off an engine that opens them the same twice");
console.log("the bank's brotli copies: each its file's text, all of them or none");
