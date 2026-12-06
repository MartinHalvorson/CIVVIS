// A first visit's opening turns, recorded and read back (run by
// bake_openings_test.py).
//
// Two halves. The form: for trees that differ in each of the ways one frame
// of a world differs from the next, what `bake_openings.mjs` writes is read
// back by the lane's own `shim.js` (`patchedFrame`, the code a browser runs)
// as exactly the second tree, its keys in their order, with the first left
// as it was. And a recording: a stand-in engine that plays the watching
// loop's requests is recorded, and the file reads back frame for frame as
// what that engine answered; an engine that answers differently when the
// page's other requests are mixed in is refused.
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
import {
  brotliCopy, brotliName, difference, firstTurns, modeOpening, modeRequests, modesWithEyes, modeTurns,
  patchReader, recording, writeBrotliCopies,
} from "./bake_openings.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const shimSource = fs.readFileSync(path.join(here, "shim.js"), "utf8");
const patchedFrame = patchReader(shimSource);
assert.equal(typeof patchedFrame, "function",
  "shim.js no longer has patchedFrame between the markers bake_openings.mjs reads it by");
assert.equal(patchReader("const OPENING_BANK = null;\n"), null, "a shim that reads no recorded turns has no reader");

const text = (value) => JSON.stringify(value);
const copy = (value) => JSON.parse(text(value));

// ------------------------------------------------------------------ the form

const unit = (id, x, moves) => ({ id, pos: [x, 3], moves, fortified: false, name: `unit ${id}` });
const trail = (turn, unitId) => ({ owner: 1, path: [[turn, 2], [turn + 1, 2]], turn, unit: unitId });
const long = Array.from({ length: 300 }, (_, at) => trail(at, at % 7));
const pairs = [
  // Nothing changed.
  [{ a: 1, b: [1, 2, { c: null }] }, { a: 1, b: [1, 2, { c: null }] }],
  // A value, a key that is new, a key that is gone.
  [{ turn: 1, pace: 0, paused: false }, { turn: 2, pace: 0, winner: null }],
  // Every kind of value for every other.
  [{ a: 1, b: "x", c: null, d: [1], e: { f: 1 }, g: true }, { a: "1", b: null, c: { h: 1 }, d: { 0: 1 }, e: [1], g: 0 }],
  // The same keys in another order, and a new key ahead of an old one: an
  // object is read back with its keys where the engine wrote them.
  [{ a: 1, b: 2, c: 3 }, { c: 3, a: 1, b: 2 }],
  [{ a: 1, c: 3 }, { a: 1, b: 2, c: 3 }],
  // Keys that are whole numbers, which an object keeps in number order.
  [{ players: { 2: { gold: 5 }, 10: { gold: 1 } } }, { players: { 1: { gold: 9 }, 2: { gold: 6 }, 10: { gold: 1 } } }],
  // Members that change where they stand, one more at the end, one fewer.
  [{ units: [unit(1, 4, 2), unit(2, 9, 1), unit(3, 1, 1)] }, { units: [unit(1, 5, 1), unit(2, 9, 1), unit(3, 1, 0), unit(4, 7, 2)] }],
  [{ units: [unit(1, 4, 2), unit(2, 9, 1), unit(3, 1, 1)] }, { units: [unit(1, 4, 2), unit(2, 8, 0)] }],
  // An array that loses its front and gains at its end.
  [{ trails: long.slice(0, 280) }, { trails: long.slice(25, 300) }],
  // One that loses a member from its middle.
  [{ trails: long.slice(0, 200) }, { trails: [...long.slice(0, 90), ...long.slice(91, 200)] }],
  // Members all alike, and an array emptied and filled.
  [{ tiles: Array(500).fill({ t: 0 }) }, { tiles: [...Array(499).fill({ t: 0 }), { t: 1 }, { t: 0 }] }],
  [{ list: [1, 2, 3] }, { list: [] }],
  [{ list: [] }, { list: [3, 2, 1] }],
  // Values that carry the names the form itself uses.
  [{ x: { $: 1, k: { a: 1 }, n: 2, c: {}, s: [[0, 1]], d: ["k"] } }, { x: { $: 2, k: { a: 2 }, n: 3, c: { 0: 1 }, s: [], d: [] } }],
  // Deep.
  [{ a: { b: { c: { d: [{ e: [1, 2, { f: "g" }] }] } } } }, { a: { b: { c: { d: [{ e: [1, 2, { f: "h" }] }] } } } }],
];
for (const [a, b] of pairs) {
  const was = text(a);
  const node = difference(a, b);
  if (was === text(b)) {
    assert.equal(node, undefined, was);
    continue;
  }
  // As the page has it: off the wire.
  const read = patchedFrame(a, copy(node));
  assert.equal(text(read), text(b), `${was} was not turned into ${text(b)}`);
  assert.equal(text(a), was, "the frame before was written on");
}
// The array that slides is sent as runs of the old one, and that is what
// makes it small: place by place every member of it would be sent again.
const slid = difference({ trails: long.slice(0, 280) }, { trails: long.slice(25, 300) });
assert.ok(Object.hasOwn(slid.k.trails, "s"), text(slid).slice(0, 200));
assert.ok(text(slid).length < text(long.slice(280, 300)).length + 200, `${text(slid).length} bytes for twenty new members`);
// And one whose members change where they stand, place by place.
const moved = difference({ units: [unit(1, 4, 2), unit(2, 9, 1)] }, { units: [unit(1, 5, 1), unit(2, 9, 1)] });
assert.deepEqual(moved, { k: { units: { n: 2, c: { 0: { k: { pos: { $: [5, 3] }, moves: { $: 1 } } } } } } });

// ------------------------------------------------------------- a recording

// An engine as the watching loop finds one: a request naming the frame on the
// table plays the next, any other is answered and changes nothing. `fickle`
// is one whose world depends on what else it was asked.
function standIn(seed, fickle = false) {
  const world = { turn: 1, sequence: 0, cursor: 0, trails: [], others: 0 };
  const state = () => ({
    seed, turn: world.turn, frame_sequence: world.sequence, spectate: true, paused: false, pace: 0,
    winner: null, finished: false,
    units: [unit(1, world.turn, world.turn % 3), unit(2, 9, 1)],
    unit_move_trails: world.trails.slice(-6),
    ai_reasoning: { cursor: world.cursor, thoughts: [`thought of turn ${world.turn}`] },
    ...(fickle ? { others: world.others } : {}),
  });
  const ask = (method, target) => {
    const have = /^\/state\?have=([^&]*)&think=(\d+)$/.exec(target);
    if (!have) {
      world.others += 1;
      return Buffer.from(target.startsWith("/state") ? text(state()) : "{}");
    }
    if (have[1] === `${seed}:${world.turn}:0:${world.sequence}`) {
      world.trails.push(trail(world.turn, 1));
      world.turn += 1;
      world.sequence += 1;
      world.cursor += 3;
    }
    return Buffer.from(text(state()));
  };
  return { ask, opening: () => JSON.parse(ask("GET", "/state?painted=&viewer=x&think=0&planet=1").toString("utf8")) };
}
const played = (seed, turns, mixed, fickle = false) => {
  const engine = standIn(seed, fickle);
  return firstTurns(engine.ask, seed, engine.opening(), turns, mixed);
};

const frames = played(77, 12, false);
assert.equal(frames.length, 12);
// Each request is the read-ahead's own (`readAhead`, shim.js): the frame on
// the table and its last thought, as text.
assert.deepEqual(frames.slice(0, 3).map(({ have, think }) => [have, think]),
  [["77:1:0:0", "0"], ["77:2:0:1", "3"], ["77:3:0:2", "6"]]);
const packed = recording(77, frames, played(77, 12, true), patchedFrame);
const file = JSON.parse(zlib.gunzipSync(packed).toString("utf8"));
assert.equal(file.frames.length, 12);
assert.ok(file.frames[0].frame && !file.frames[0].patch, "the first frame is whole");
assert.ok(file.frames.slice(1).every((entry) => entry.patch && !entry.frame), "each frame after is what changed");
let shown = null;
file.frames.forEach((entry, at) => {
  shown = entry.patch ? patchedFrame(shown, entry.patch) : entry.frame;
  assert.equal(text(shown), frames[at].bytes.toString("utf8"), `frame ${at + 1}`);
  assert.equal(entry.have, frames[at].have);
  assert.equal(entry.think, frames[at].think);
});
// The same recording every time it is made.
assert.ok(packed.equals(recording(77, played(77, 12, false), played(77, 12, true), patchedFrame)));

// An engine whose world depends on what else it is asked is not recorded.
assert.throws(() => recording(78, played(78, 6, false, true), played(78, 6, true, true), patchedFrame),
  /did not play the same first turns twice/);
// A reader that does not read a patch back gets every frame whole.
const whole = JSON.parse(zlib.gunzipSync(recording(77, frames, played(77, 12, true), (prev) => prev)).toString("utf8"));
assert.ok(whole.frames.every((entry) => entry.frame && !entry.patch));
// No turns asked for, or a world that is not a watched one at the site's
// pace, is no recording.
assert.equal(recording(77, played(77, 0, false), played(77, 0, true), patchedFrame), null);
for (const change of [{ spectate: false }, { pace: 500 }, { paused: true }, { finished: true }, { winner: 2 }]) {
  const engine = standIn(79);
  assert.deepEqual(firstTurns(engine.ask, 79, { ...engine.opening(), ...change }, 4, false), [], text(change));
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
// And its first turns are recorded from the two engines that opened it, as
// the stock world's are: one asked as the watching loop asks, the other
// among the page's other requests, and nothing written unless they agree.
const watching = standIn(81);
const watchingAgain = standIn(81);
const watchedTurns = modeTurns(
  watching.ask, watchingAgain.ask, 81, { state: Buffer.from(text(watching.opening())) }, 5, patchedFrame);
const watchedFile = JSON.parse(zlib.gunzipSync(watchedTurns).toString("utf8"));
assert.deepEqual(watchedFile.frames.map(({ have }) => have), ["81:1:0:0", "81:2:0:1", "81:3:0:2", "81:4:0:3", "81:5:0:4"]);
const moody = standIn(82, true);
assert.throws(() => modeTurns(
  moody.ask, standIn(82, true).ask, 82, { state: Buffer.from(text(moody.opening())) }, 5, patchedFrame),
  /did not play the same first turns twice/);
// A world that waits for its player has none.
assert.equal(modeTurns(standIn(83).ask, standIn(83).ask, 83,
  { state: Buffer.from(text({ ...standIn(83).opening(), spectate: false })) }, 5, patchedFrame), null);

// ------------------------------------------------------- the brotli copies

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
assert.equal(brotliName("77.turns.json.gz"), "77.turns.json.br");
assert.equal(brotliName("0123456789ab-77.json.gz"), "0123456789ab-77.json.br");
for (const other of ["77.json.br", "77.json", "notes.txt", "77.bin.gz"]) assert.equal(brotliName(other), null, other);

const bank = fs.mkdtempSync(path.join(os.tmpdir(), "civvis-bank-"));
try {
  const opening = zlib.gzipSync(Buffer.from(text({ state: { seed: 77 }, rules: {}, gene_program: {} })), { level: 9 });
  fs.writeFileSync(path.join(bank, "77.json.gz"), opening);
  fs.writeFileSync(path.join(bank, "77.turns.json.gz"), packed);
  fs.writeFileSync(path.join(bank, "aside.txt"), "no file of the bank");
  const wrote = await writeBrotliCopies(bank);
  assert.deepEqual(fs.readdirSync(bank).sort(),
    ["77.json.br", "77.json.gz", "77.turns.json.br", "77.turns.json.gz", "aside.txt"]);
  assert.ok(fs.readFileSync(path.join(bank, "77.turns.json.br")).equals(copied));
  assert.ok(zlib.brotliDecompressSync(fs.readFileSync(path.join(bank, "77.json.br"))).equals(zlib.gunzipSync(opening)));
  assert.deepEqual(wrote, { files: 2, bytes: copied.length + fs.statSync(path.join(bank, "77.json.br")).size });
  // All of them or none: one file that cannot be copied takes the others'
  // copies with it, the ones an earlier pass wrote included.
  fs.writeFileSync(path.join(bank, "78.json.gz"), "not gzip");
  await assert.rejects(writeBrotliCopies(bank));
  assert.deepEqual(fs.readdirSync(bank).sort(), ["77.json.gz", "77.turns.json.gz", "78.json.gz", "aside.txt"]);
} finally {
  fs.rmSync(bank, { recursive: true, force: true });
}

console.log("opening turns: written, read back by shim.js, and recorded off an engine that plays them the same twice");
console.log("the other pages' worlds: asked for as shim.js asks, and baked off an engine that opens them the same twice");
console.log("the bank's brotli copies: each its file's text, all of them or none");
