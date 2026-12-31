#!/usr/bin/env node
// The engine in parts, so that a first visit's world plays before all of the
// engine has come.
//
//   node beta/engine_halves.mjs LANE [ENGINE_CACHE]
//
// A first visit draws its world at once and then waits for the engine: 4.6 MB
// that has to arrive to the last byte before it can run, 7 s of a phone's
// 5 Mbit/s. Not all of it is wanted yet.
//
// So a lane carries its engine a second time, as three modules. The first is
// the engine with every function an opening's first `FIRST_TURNS` turns have
// no use for emptied out: it runs by itself, and the world is played on it as
// soon as it is in. The second has what an opening wants from there to turn
// `WATCHED_TURNS`, and the third all that is left; they are fetched behind
// it, one after the other. `worker.js` ("an engine in parts") puts each in
// when it comes, between two requests, and does not ask a watched opening for
// a turn that the parts it has were not made for.
//
// THE ENGINE IS NOT CHANGED, AND NO GAME IS. `civvis.wasm` is what it was,
// and each part has every function of it, by the number it has there: the
// body itself in one part, and in the others a stub that goes to it through a
// table they share (or, for a function that nobody in another part calls,
// nothing). All work on one memory, one stack and one table of the engine's
// own. A world played on the parts is the world the engine plays, answer for
// answer.
//
// Two things follow from every body lying in one part as it lies in the
// engine. A browser that has all the parts has the engine, byte for byte: each
// but the first ends in a note of how they go together (`wholeEngine` in
// worker.js), so its next visit downloads the difference from this build and
// not a whole engine (beta/engine_delta.mjs). And a function that turns out to
// be wanted before its part is in is no wrong answer: it is empty, the engine
// stops there, and worker.js waits for the rest and asks everything again.
//
// Which functions an opening wants is counted: a copy of the engine that
// counts the calls of each function plays the very worlds a first visit is
// given (`OPENING_BANK`, beta/bake_openings.mjs), asked what the page asks in
// the order it asks it, and one game well on its way, so that what a long game
// leans on lies together in the part the browser runs most. Counted on other
// worlds it would not do: of eighteen the first part was not made for, sixteen
// wanted something of the second before turn 11 (2026-12-25). Nor in another
// order: two of the eight then wanted something by turns 3 and 9 (`short`).
//
// Nothing is written unless the parts are good modules, worker.js makes the
// engine of them again byte for byte, and a world played on them gives the
// answers it gave on the engine. On any failure the lane is published with
// the engine whole, as it always was.
//
// A lane may be of an older revision than this script, whose page knows of
// two parts: it is given two, cut at `WATCHED_TURNS`.

import crypto from "node:crypto";
import { once } from "node:events";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath, pathToFileURL } from "node:url";
import { Worker, isMainThread, parentPort, workerData } from "node:worker_threads";
import { Reader, SECTION as HINTS, branches, leb, sections, text } from "../tools/engine_hints.mjs";

export const FOLDER = "assets/engine-halves";
export const PLACEHOLDER = "const ENGINE_HALVES = null;";
/// What the page calls them, in the order they are fetched.
export const PARTS = ["first", "second", "third"];
/// The later parts' own section: how the engine is made of them all.
export const NOTE = "civvis.whole";

/// How far an opening world that is watched can go on the first part. It opens
/// at the engine's own pace, up to fifty turns a second, and the second part
/// comes 0.3 to 2 s after the first (10 to 1.6 Mbit/s).
export const FIRST_TURNS = 30;
/// And on the first two. The third comes one to nine seconds later.
export const WATCHED_TURNS = 100;
/// How many turns the player of one that is played ends at once.
export const PLAYED_TURNS = 3;
/// The game that is counted beside them (tools/engine_hints.mjs, `GAME`).
export const LONG = { seed: 7701, turns: 130 };
/// How many calls in that game make a function one that a long game leans on:
/// those are in the first part. (With all it calls there, that part was 12%
/// larger and the game no quicker, within 0.2%.)
export const BUSY = 3000;

/// Chrome counts the functions of a module that are shorter than this many
/// bytes. Where they are half of it or more it takes the module for one whose
/// compiler opened up no calls, and opens up ten times as much itself; at a
/// quarter or less it leaves that be (`BudgetScaleFactor`, V8's
/// src/wasm/inlining-tree.h). The engine has a quarter. With its empty
/// functions two or three bytes long the first part had two thirds, and a game
/// on it was 4% more work to play and 12% more to compile than on the engine
/// (2026-12-31). So what stands in for a function is this long.
export const TINY = 50;

const CUSTOM = 0, TYPES = 1, IMPORTS = 2, FUNCTIONS = 3, TABLES = 4, MEMORY = 5, GLOBALS = 6, EXPORTS = 7, START = 8,
  ELEMENTS = 9, CODE = 10;
const ENTERED = "__entered";
const MAGIC = Uint8Array.of(0, 0x61, 0x73, 0x6d, 1, 0, 0, 0);

/// A whole number as an instruction's operand holds it: signed.
function signed(value) {
  const out = [];
  for (;;) {
    const byte = value & 127;
    value >>= 7;
    if ((value === 0 && !(byte & 64)) || (value === -1 && byte & 64)) return [...out, byte];
    out.push(byte | 128);
  }
}

/// Parts of a module laid end to end. One at a time: the engine is a hundred
/// thousand of them, more than a call takes arguments.
function joined(parts) {
  const out = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
  let at = 0;
  for (const part of parts) { out.set(part, at); at += part.length; }
  return out;
}

const section = (id, parts) => {
  const body = joined(parts);
  return joined([[id], leb(body.length), body]);
};

/// The value an element segment or a variable begins with, passed over; given
/// back where it is a plain whole number that is not negative.
function constant(reader) {
  const op = reader.byte();
  let value = null;
  if (op === 0x41) {
    value = reader.number();
    if (reader.bytes[reader.at - 1] & 64) value = null;
  } else if (op === 0x42 || op === 0x23) reader.skip();
  else if (op === 0x43) reader.at += 4;
  else if (op === 0x44) reader.at += 8;
  else throw new Error("a first value this does not know");
  if (reader.byte() !== 0x0b) throw new Error("a first value this does not know");
  return value;
}

/// What the parts are made from. Anything the engine has not had until now (an
/// import, a second table, another kind of table entry) stops it here.
export function engineOf(bytes) {
  const all = sections(bytes), one = (id) => all.find((found) => found.id === id);
  if (one(IMPORTS)) throw new Error("the engine imports something");
  const open = (id, what) => {
    if (!one(id)) throw new Error(`the engine has no ${what}`);
    return new Reader(bytes, one(id).from);
  };
  const each = (reader, take) => { for (let left = reader.number(); left; left--) take(); };

  const takes = [], types = [], globals = [], kept = new Set(), segments = [], bodies = [];
  let reader = open(TYPES, "types");
  each(reader, () => {
    if (reader.byte() !== 0x60) throw new Error("a type this does not know");
    const taken = reader.number();
    reader.skip(taken);
    reader.skip(reader.number());
    takes.push(taken);
  });
  reader = open(FUNCTIONS, "functions");
  each(reader, () => types.push(reader.number()));

  reader = open(TABLES, "table");
  if (reader.number() !== 1 || reader.byte() !== 0x70) throw new Error("the engine's tables are not one of functions");
  reader.number();
  const table = reader.number();
  reader = open(MEMORY, "memory");
  if (reader.number() !== 1) throw new Error("the engine has more than one memory");
  if (reader.number() > 1) throw new Error("a memory this does not know");
  const memory = reader.number();

  reader = open(GLOBALS, "variables");
  each(reader, () => {
    globals.push([reader.byte(), reader.byte()]);
    constant(reader);
  });

  // What is called from outside is in the part that runs first.
  let named = null;
  reader = open(EXPORTS, "exports");
  each(reader, () => {
    const name = reader.text(), kind = reader.byte(), which = reader.number();
    if (kind === 0) kept.add(which);
    if (kind === 2) named = name;
  });
  if (named === null) throw new Error("the engine does not export its memory");
  if (one(START)) kept.add(open(START, "start").number());

  reader = open(ELEMENTS, "table entries");
  each(reader, () => {
    if (reader.number() !== 0) throw new Error("a table entry this does not know");
    const at = constant(reader), functions = [];
    if (at === null) throw new Error("a table entry this does not know");
    each(reader, () => functions.push(reader.number()));
    segments.push({ at, functions });
  });

  reader = open(CODE, "code");
  each(reader, () => {
    const from = reader.at, size = reader.number(), start = reader.at;
    reader.at += size;
    bodies.push({ from, start, end: reader.at });
  });
  if (bodies.length !== types.length) throw new Error("the engine's functions and their code differ in number");
  return { bytes, all, takes, types, table, memory, named, globals, kept, segments, bodies };
}

/// Past a function's variables, to its first instruction.
function inside(reader) {
  for (let left = reader.number(); left; left--) reader.skip(2);
  return reader;
}

// ------------------------------------------------------------------ counting

/// The engine with a count of each function's calls, in variables of its own:
/// it must see its usual memory size and get the same addresses when it asks
/// for space.
export function noting(engine) {
  const { bytes, all, bodies, globals } = engine;
  const code = [leb(bodies.length)];
  bodies.forEach(({ start, end }, which) => {
    const begins = inside(new Reader(bytes, start)).at, mine = leb(globals.length + which);
    const note = [0x23, ...mine, 0x41, 1, 0x6a, 0x24, ...mine];          // one more
    code.push(leb(end - start + note.length), bytes.subarray(start, begins), note, bytes.subarray(begins, end));
  });
  const longer = (found, entry) => {
    const old = new Reader(bytes, found.from), entries = old.number();
    return section(found.id, [leb(entries + bodies.length), bytes.subarray(old.at, found.end), ...bodies.map((_, which) => entry(which))]);
  };
  return joined([MAGIC, ...all.filter((found) => found.name !== HINTS).map((found) =>
    found.id === GLOBALS ? longer(found, () => [0x7f, 1, 0x41, 0, 0x0b])
      : found.id === EXPORTS ? longer(found, (which) => [...text(ENTERED + which), 3, ...leb(globals.length + which)])
        : found.id === CODE ? section(CODE, code) : bytes.subarray(found.start, found.end))]);
}

/// How often each function has been called, whenever it is asked.
export function placeNotes(wasm, count) {
  const counts = Array.from({ length: count }, (_, which) => wasm[ENTERED + which]);
  return () => Uint32Array.from(counts, (one) => one.value);
}

// ----------------------------------------------------------------- splitting

const sha256 = (bytes) => crypto.createHash("sha256").update(bytes).digest("hex");

/// Which part each function goes in, from what the worlds that were counted
/// called: all of it (`notes`), and what they had by `FIRST_TURNS` (`soon`).
export function sorted(told, count) {
  const when = new Uint8Array(count).fill(2);
  for (const { long, soon, notes } of told) {
    notes.forEach((calls, which) => {
      if (long ? calls >= BUSY : soon.notes[which]) when[which] = 0;
      else if (calls && !long) when[which] = Math.min(when[which], 1);
    });
  }
  return when;
}

/// A short function goes with the first of the parts that calls it. The engine's
/// allocator takes a block off a list, and where a list is empty a function of
/// 25 bytes cuts a new one: every place that allocates may have one of its
/// own, and which is wanted when depends on all that was asked before, to the
/// length of a visitor's name. In the build of 2026-12-31 11:12 UTC such a one
/// stopped 13 of 40 openings before turn 100, two of the eight on every visit,
/// at turns 3 and 9: they stood still until the second part was in.
export function short(engine, when) {
  const { bytes, bodies, kept } = engine, part = when.slice();
  for (const which of kept) part[which] = 0;
  const calls = bodies.map(({ start, end }) => {
    const found = [];
    branches(inside(new Reader(bytes, start)), end, () => {}, (called) => {
      if (bodies[called].end - bodies[called].start < TINY) found.push(called);
    });
    return found;
  });
  const left = [...part.keys()];
  while (left.length) {
    const which = left.pop();
    for (const called of calls[which]) {
      if (part[called] <= part[which]) continue;
      part[called] = part[which];
      left.push(called);
    }
  }
  return part;
}

/// The parts. `when[i]` says which of them function i goes in, from 0.
export function halved(engine, when) {
  const { bytes, all, takes, types, table, memory, named, globals, kept, segments, bodies } = engine;
  // The names the first part gives what the others share with it say which
  // engine they are parts of: a part of another build's is not taken.
  const mark = sha256(bytes).slice(0, 16);
  const LINKS = `links_${mark}`, TABLE = `table_${mark}`, VARIABLE = (which) => `variable_${which}`;
  const asked = bodies.map((_, which) => kept.has(which) ? 0 : when[which]);
  const used = [...new Set([0, ...asked])].sort((a, b) => a - b), part = asked.map((one) => used.indexOf(one));

  // The functions each part calls and another has. Each has a place in the
  // table the parts share, which every part fills with its own when it starts.
  const calls = used.map(() => new Set());
  bodies.forEach(({ start, end }, which) => {
    branches(inside(new Reader(bytes, start)), end, () => {}, (called) => {
      if (part[called] !== part[which]) calls[part[which]].add(called);
    });
  });
  const links = [...new Set(calls.flatMap((its) => [...its]))].sort((a, b) => part[a] - part[b] || a - b), place = new Map(links.map((which, at) => [which, at]));

  // A function that is in another part: go there with what was given. Made
  // up to `TINY` with instructions that do nothing, which pack small.
  const stub = (which, mine) => {
    const body = [0];
    if (!calls[mine].has(which)) body.push(0x00);              // nobody here calls it
    else {
      for (let at = 0; at < takes[types[which]]; at++) body.push(0x20, ...leb(at));
      body.push(0x41, ...signed(place.get(which)), 0x11, ...leb(types[which]), 1);
    }
    while (body.length < TINY - 1) body.push(0x01);
    body.push(0x0b);
    return [...leb(body.length), ...body];
  };
  const code = (mine) => [leb(bodies.length), ...bodies.map(({ from, end }, which) =>
    part[which] === mine ? bytes.subarray(from, end) : stub(which, mine))];
  // Entries of a table, from `at` on.
  const entries = (which, at, functions) =>
    joined([which ? [2, which] : [0], [0x41], signed(at), [0x0b], which ? [0] : [], leb(functions.length), ...functions.map(leb)]);
  const linked = (mine) => {
    const its = links.filter((which) => part[which] === mine);
    return entries(1, its.length ? place.get(its[0]) : 0, its);
  };

  // The first part is the engine with the emptied functions in place of the
  // real ones, and three of its lists longer at the end.
  const added = [];
  const longer = (found, more) => {
    const old = new Reader(bytes, found.from), had = old.number(), tail = joined(more);
    added.push([found.id, more.length, tail.length]);
    return section(found.id, [leb(had + more.length), bytes.subarray(old.at, found.end), tail]);
  };
  const first = joined([MAGIC, ...all.map((found) =>
    found.id === TABLES ? longer(found, [[0x70, 0, ...leb(links.length)]])
      : found.id === EXPORTS ? longer(found, [
        [...text(LINKS), 1, 1], [...text(TABLE), 1, 0], ...globals.map((_, which) => [...text(VARIABLE(which)), 3, ...leb(which)])])
        : found.id === ELEMENTS ? longer(found, [linked(0)])
          : found.id === CODE ? section(CODE, code(0)) : bytes.subarray(found.start, found.end))]);

  // Each of the others brings what is missing: its own places in the shared
  // table, and its functions in the engine's, over the empty ones there.
  const shared = (name, kind) => [...text("first"), ...text(name), ...kind];
  const imports = [
    shared(named, [2, 0, ...leb(memory)]), shared(TABLE, [1, 0x70, 0, ...leb(table)]),
    shared(LINKS, [1, 0x70, 0, ...leb(links.length)]),
    ...globals.map(([type, changes], which) => shared(VARIABLE(which), [3, type, changes]))];
  const copied = (id) => { const found = all.find((one) => one.id === id); return bytes.subarray(found.start, found.end); };
  const later = (mine) => {
    const filled = [linked(mine)];
    for (const { at, functions } of segments) {
      for (let from = 0; from < functions.length; from++) {
        let to = from;
        while (to < functions.length && part[functions[to]] === mine) to++;
        if (to > from) filled.push(entries(0, at + from, functions.slice(from, to)));
        from = to;
      }
    }
    // Which functions' bodies it has, a bit each, and how much longer the
    // first part's lists are than the engine's.
    const where = new Uint8Array(Math.ceil(bodies.length / 8));
    part.forEach((its, which) => { if (its === mine) where[which >> 3] |= 1 << (which & 7); });
    const rare = lateHints(bytes, all, (which) => part[which] === mine);
    return joined([MAGIC, copied(TYPES), section(IMPORTS, [leb(imports.length), ...imports]), copied(FUNCTIONS),
      section(ELEMENTS, [leb(filled.length), ...filled]), ...(rare ? [rare] : []), section(CODE, code(mine)),
      section(CUSTOM, [text(NOTE), where, leb(added.length), ...added.map((one) => one.flatMap(leb))])]);
  };
  return {
    parts: [first, ...used.slice(1).map((_, at) => later(at + 1))],
    functions: used.map((_, mine) => part.filter((its) => its === mine).length), links: links.length,
  };
}

/// What the engine says of its rare branches (tools/engine_hints.mjs), of a
/// later part's functions only. The first keeps the engine's own section:
/// what it says of a function that is empty there is read by nobody.
function lateHints(bytes, all, has) {
  const found = all.find((one) => one.name === HINTS);
  if (!found) return null;
  const reader = new Reader(bytes, found.from), mine = [];
  reader.text();
  for (let left = reader.number(); left; left--) {
    const from = reader.at, which = reader.number();
    for (let places = reader.number(); places; places--) {
      reader.skip();
      const size = reader.number();
      reader.at += size;
    }
    if (has(which)) mine.push(bytes.subarray(from, reader.at));
  }
  return mine.length ? section(CUSTOM, [text(HINTS), leb(mine.length), ...mine]) : null;
}

/// The parts, running as one engine.
export async function together(first, ...later) {
  const one = (await WebAssembly.instantiate(first, {})).instance.exports;
  for (const part of later) await WebAssembly.instantiate(part, { first: one });
  return one;
}

/// `wholeEngine` of a lane's own worker.js, or null where it has none.
export function workersWhole(source) {
  if (!/\bfunction wholeEngine\(/.test(source)) return null;
  const self = { postMessage() {}, addEventListener() {} };
  const context = vm.createContext({ self, performance, setTimeout, clearTimeout, TextEncoder, TextDecoder, URL, console, WebAssembly });
  vm.runInContext(source, context, { filename: "worker.js" });
  return typeof context.wholeEngine === "function" ? context.wholeEngine : null;
}

// ------------------------------------------------------------------- playing

/// Asks an engine and gives back its answer; `heard` is a hash of all of them.
export function asking(wasm, seed, heard = null) {
  return (method, target, body) => {
    const asked = new TextEncoder().encode(JSON.stringify({ method, path: target, body: body ? JSON.stringify(body) : "", seed }));
    const at = wasm.civvis_alloc(asked.length);
    new Uint8Array(wasm.memory.buffer, at, asked.length).set(asked);
    const answer = wasm.civvis_request(at, asked.length), length = new DataView(wasm.memory.buffer).getUint32(answer, true);
    const bytes = Buffer.from(wasm.memory.buffer.slice(answer + 4, answer + 4 + length));
    wasm.civvis_free(answer, length + 4);
    if (heard) heard.update(bytes);
    const value = JSON.parse(bytes.toString("utf8"));
    if (value?.error) throw new Error(`${method} ${target}: ${value.error}`);
    return value;
  };
}

/// Watches the world an engine has made, turn after turn as the page asks for
/// them, to `turns`, and says each turn to `seen`. `drawn` is the world as a
/// page has it that drew its map from a file, and does not ask for it.
export function watched(ask, turns, sight = "", drawn = null, seen = () => {}) {
  let state = drawn ?? ask("GET", "/state?painted=&viewer=h&think=0&planet=1"), thought = state.ai_reasoning?.cursor ?? 0;
  ask("GET", "/live-pause");
  ask("POST", "/spectator-status", { paused: false });
  seen(state.turn);
  while (!state.finished && state.turn < turns) {
    const have = `${state.seed}:${state.turn}:0:${state.frame_sequence}`;
    const next = ask("GET", `/state?have=${have}${drawn ? "" : `&think=${thought}`}${sight}`);
    if (next.turn === state.turn && next.frame_sequence === state.frame_sequence && !next.finished) {
      throw new Error("the world did not advance");
    }
    thought = next.ai_reasoning?.cursor ?? thought;
    state = next;
    seen(state.turn);
  }
  return state.turn;
}

/// The worlds a first visit opens on, from a lane's own shim.js: each is asked
/// what its page asks, in that order (seen of the seven pages, 2026-12-25, and
/// of the front page again on 2026-12-31), and `turns` is how far it is watched.
export function openingsOf(shim) {
  const found = /const OPENING_BANK\s*=\s*(\{.*\});$/m.exec(shim);
  if (!found) return [];
  const bank = JSON.parse(found[1]), worlds = [];
  const reads = ["/machine-metrics", "/gene-program", "/state?painted=&viewer=h&think=0&planet=1", "/rules"];
  const pace = { ...bank.settings, state: false };
  for (const seed of Object.keys(bank.seeds)) {
    // The map is drawn from its file, so the page asks for its tile marks and
    // goes on from there: neither the whole world nor the rules.
    worlds.push({ page: "", seed: +seed, turns: WATCHED_TURNS, play(ask) {
      ask("GET", "/runtime");
      ask("POST", "/pace", pace);
      ask("GET", "/machine-metrics");
      ask("GET", "/gene-program");
      ask("GET", `/state?painted=&viewer=h&think=0&planet=1&baked=${seed}:1:0:0`);
      return ask("GET", `/state?have=${seed}:1:0:0`);
    } });
  }
  // A page whose file did not come asks for all of it. One world tells what
  // that takes.
  for (const seed of Object.keys(bank.seeds).slice(0, 1)) {
    worlds.push({ page: "", seed: +seed, turns: WATCHED_TURNS, play(ask) {
      ask("GET", "/runtime");
      ask("POST", "/pace", pace);
      for (const read of reads) ask("GET", read);
    } });
  }
  for (const [page, world] of Object.entries(bank.modes ?? {})) {
    const made = JSON.parse(world.preset), seen = Number.isSafeInteger(world.view);
    for (const seed of Object.keys(world.seeds)) {
      worlds.push({ page, seed: +seed, turns: made.spectate === true ? WATCHED_TURNS : 0, play(ask) {
        ask("POST", "/new", { ...made, state: false });
        if (seen) ask("POST", "/view", { player: world.view, state: false });
        ask("POST", "/pace", { between_game_countdown_ms: bank.settings.between_game_countdown_ms, state: false });
        for (const read of reads) ask("GET", read);
        ask("GET", "/runtime");
        if (made.spectate === true) return;
        ask("POST", "/debug", { op: "room", megabytes: 2048 });
        ask("GET", "/live-pause");
        ask("GET", "/policy-effects");
        for (let turn = 0; turn < PLAYED_TURNS; turn++) ask("POST", "/action", { action: { type: "end_turn" } });
      } });
    }
  }
  return worlds;
}

/// The openings, and the world tools/engine_hints.mjs counts.
const worldsOf = (shim) => [...openingsOf(shim), { long: true, seed: LONG.seed, turns: LONG.turns, play(ask) {
  ask("POST", "/new", { seed: LONG.seed, num_players: 6, num_city_states: 9, width: 74, height: 46, map_script: "continents",
    map_topology: "planet", game_speed: "online", max_turns: 250, spectate: true, paused: false, force: true });
  ask("POST", "/pace", { ms: 0, paused: false });
} }];

/// Plays one world on an engine of its own: `modules` is the engine or its
/// parts, `count` how many functions it counts the calls of, if it does, and
/// `most` a turn to stop at. `soon` is how it stood at `FIRST_TURNS`: what it
/// had answered, and which functions it had called.
async function playedOne({ seed, play, turns = 0 }, { modules: [first, ...later], count = 0, most = Infinity }) {
  const wasm = (await WebAssembly.instantiate(first, {})).exports;
  for (const part of later) await WebAssembly.instantiate(part, { first: wasm });
  const notes = count ? placeNotes(wasm, count) : null, heard = crypto.createHash("sha256"), ask = asking(wasm, seed, heard);
  let soon = null;
  const mark = () => { soon ??= { heard: heard.copy().digest("hex"), notes: notes?.() }; };
  const drawn = play(ask);
  const turn = turns ? watched(ask, Math.min(turns, most), "&sight=tiles", drawn, (now) => { if (now >= FIRST_TURNS) mark(); }) : 0;
  mark();
  return { turn, soon, heard: heard.digest("hex"), notes: notes?.() };
}

/// Plays a lane's worlds side by side, a thread to a processor: `jobs` says
/// which (`at`) on what (`playedOne`), and the answers are in its order.
async function sideBySide(shim, jobs) {
  const left = jobs.map((job, place) => ({ job, place })), told = [];
  await Promise.all(Array.from({ length: Math.min(jobs.length, os.availableParallelism(), 4) }, async () => {
    const thread = new Worker(fileURLToPath(import.meta.url), { workerData: { halvesOf: shim } });
    try {
      for (let next; (next = left.shift());) {
        thread.postMessage(next.job);
        [told[next.place]] = await once(thread, "message");
      }
    } finally {
      await thread.terminate();
    }
  }));
  return told;
}
if (!isMainThread && workerData?.halvesOf) {
  const worlds = worldsOf(workerData.halvesOf);
  parentPort.on("message", async (job) => parentPort.postMessage(await playedOne(worlds[job.at], job)));
}

// ----------------------------------------------------------------- publishing

// A promotion and every subsequent publish repeat /test's count on the same
// engine. Keep one digit per function, its part, beside the cached engine.
// The shim includes the opening bank. The two scripts say which requests to
// make and how to count them. A different engine, bank, tool or runtime gets
// a fresh count. Neither the parts nor their playback checks come from here.
function openingCounts(cache, bytes, shim) {
  if (!cache) return null;
  try {
    const source = (url) => sha256(fs.readFileSync(new URL(url, import.meta.url)));
    const key = sha256(JSON.stringify([process.version, process.versions.v8, process.platform, process.arch,
      sha256(bytes), sha256(shim), source(import.meta.url), source("../tools/engine_hints.mjs")]));
    return path.join(cache, `openings-${key}.txt`);
  } catch { return null; }
}

function readCounts(file, count) {
  if (!file) return null;
  try {
    const data = fs.readFileSync(file, "utf8"), bits = data.slice(64);
    if (bits.length !== count || /[^012]/.test(bits) || data.slice(0, 64) !== sha256(path.basename(file) + bits)) return null;
    return Uint8Array.from(bits, Number);
  } catch { return null; }
}

function keepCounts(file, when, say) {
  const tmp = `${file}.${crypto.randomUUID()}`, bits = when.join("");
  try {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(tmp, sha256(path.basename(file) + bits) + bits);
    fs.renameSync(tmp, file);
  } catch (error) {
    try { fs.unlinkSync(tmp); } catch {}
    say(`   could not keep the opening counts (${error.code})`);
  }
}

export async function publish(lane, { say = () => {}, worlds = null, cache = null } = {}) {
  const shimPath = path.join(lane, "shim.js"), shim = fs.readFileSync(shimPath, "utf8"), folder = path.join(lane, FOLDER);
  fs.rmSync(folder, { recursive: true, force: true });
  if (!shim.includes(PLACEHOLDER)) return say("   this revision's shim.js takes its engine whole"), null;
  const whole = workersWhole(fs.readFileSync(path.join(lane, "worker.js"), "utf8"));
  if (!whole) return say("   this revision's worker.js takes its engine whole"), null;
  const bytes = new Uint8Array(fs.readFileSync(path.join(lane, "civvis.wasm"))), engine = engineOf(bytes);
  const played = worlds ?? worldsOf(shim);
  const play = async (jobs) => {
    if (!worlds) return sideBySide(shim, jobs);
    const told = [];
    for (const job of jobs) told.push(await playedOne(worlds[job.at], job));
    return told;
  };
  if (!worlds && played.length < 2) throw new Error("the lane has no opening worlds to count");

  // The page of an older revision takes two parts, and its thread's
  // `wholeEngine` names them both; this one's takes as many as there are.
  const three = whole.length < 2;
  const count = engine.bodies.length, file = worlds ? null : openingCounts(cache, bytes, shim);
  const kept = readCounts(file, count), examples = [0, played.length - 1];
  let when = kept, expected;
  if (kept) {
    say("   reusing opening function counts, replaying the checks against the whole engine");
  } else {
    // The longest first, so that no thread is left with it at the end.
    const modules = [await WebAssembly.compile(noting(engine))];
    const order = played.map((_, at) => at).sort((a, b) => (played[b].turns ?? 0) - (played[a].turns ?? 0) || a - b);
    const told = await play(order.map((at) => ({ at, modules, count })));
    when = sorted(told.map((one, at) => ({ ...one, long: played[order[at]].long })), count);
    expected = examples.map((at) => told[order.indexOf(at)]);
  }

  const { parts, functions, links } = halved(engine, short(engine, three ? when : when.map((part) => Math.max(0, part - 1))));
  if (parts.length < 2 || !parts.every((part) => WebAssembly.validate(part))) throw new Error("a part of the engine is not a valid module");
  if (Buffer.compare(whole(...parts), bytes) !== 0) throw new Error("worker.js does not make the engine of its parts");
  // The first world on the first part alone, as far as a visit plays it there,
  // and on each more part to where that one is for; the last on all of them.
  // A fresh count has already played these on the whole engine. When reusing
  // counts, play the two originals alongside the checks.
  const modules = await Promise.all(parts.map((part) => WebAssembly.compile(part)));
  const turns = parts.length > 2 ? [FIRST_TURNS, WATCHED_TURNS] : [three ? FIRST_TURNS : WATCHED_TURNS];
  const again = [...turns.map((most, at) => ({ at: examples[0], modules: modules.slice(0, at + 1), most })), { at: examples[1], modules }];
  if (kept) {
    const one = [await WebAssembly.compile(bytes)];
    again.push(...examples.map((at) => ({ at, modules: one })));
  }
  const answers = await play(again);
  expected ??= answers.slice(again.length - examples.length);
  again.slice(0, turns.length + 1).forEach(({ at, most }, which) => {
    const { heard, turn } = answers[which], told = expected[examples.indexOf(at)];
    if (heard !== (most === FIRST_TURNS ? told.soon.heard : told.heard)) {
      throw new Error(`the world of seed ${played[at].seed} is another on the engine's parts (turn ${turn})`);
    }
  });

  if (file && !kept) keepCounts(file, when, say);
  fs.mkdirSync(folder, { recursive: true });
  const table = {};
  parts.forEach((part, at) => {
    // By their own bytes: a page that has the first part when the site moves
    // on to the next build can still be sent the others. Cloudflare Pages goes
    // on answering an address a deployment has dropped (beta/_worker.js,
    // `ENGINE`), where the same name would hold the next build's part.
    const version = sha256(part), file = `${version.slice(0, 16)}.wasm`;
    fs.writeFileSync(path.join(folder, file), part);
    table[PARTS[at]] = `${FOLDER}/${file}?v=${version}`;
  });
  table.bytes = parts.map((part) => part.length);
  // How far a watched opening goes on the parts up to each but the last.
  if (three) table.turns = turns;
  fs.writeFileSync(shimPath, shim.replace(PLACEHOLDER, () => `const ENGINE_HALVES = ${JSON.stringify(table)};`));
  const number = (value) => value.toLocaleString("en-US");
  say(`   ${played.length} worlds ${kept ? "from cached counts" : "counted"}: `
    + parts.map((part, at) => `${number(functions[at])} functions ${PARTS[at]} (${number(part.length)} bytes)`).join(", ")
    + `, ${number(links)} called across`);
  return { table, functions, links };
}

if (isMainThread && process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [lane, cache] = process.argv.slice(2);
  if (!lane) { console.error("usage: engine_halves.mjs LANE [ENGINE_CACHE]"); process.exit(2); }
  const began = Date.now();
  publish(lane, { cache, say: (line) => console.log(line) })
    .then((made) => { if (made) console.log(`   in ${((Date.now() - began) / 1000).toFixed(0)} s`); })
    .catch((error) => { console.error(`   ${error.stack || error}`); process.exit(1); });
}
