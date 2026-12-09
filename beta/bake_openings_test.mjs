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
import { brotliCopy, brotliName, modeOpening, modeRequests, modesWithEyes, writeBrotliCopies } from "./bake_openings.mjs";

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

// ------------------------------------------------------- the brotli copies

const packed = zlib.gzipSync(Buffer.from(text({ state: { seed: 78, tiles: Array(400).fill({ t: 0 }) }, rules: {}, gene_program: {} })), { level: 9 });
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
  const opening = zlib.gzipSync(Buffer.from(text({ state: { seed: 77 }, rules: {}, gene_program: {} })), { level: 9 });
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
