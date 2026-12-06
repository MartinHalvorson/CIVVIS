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

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";
import { difference, firstTurns, patchReader, recording } from "./bake_openings.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const patchedFrame = patchReader(fs.readFileSync(path.join(here, "shim.js"), "utf8"));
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

console.log("opening turns: written, read back by shim.js, and recorded off an engine that plays them the same twice");
