#!/usr/bin/env node
// The engine in two parts, so that a first visit's world plays before all of
// the engine has come.
//
//   node beta/engine_halves.mjs LANE [ENGINE_CACHE]
//
// A first visit draws its world at once and then waits for the engine: 4.1 MB
// that has to arrive to the last byte before it can run, 7 s of a phone's
// 5 Mbit/s. Not all of it is wanted yet: the functions an opening world calls
// in its first hundred turns are seven tenths of what is downloaded.
//
// So a lane carries its engine a second time, as two modules. The first is
// the engine with every function an opening has no use for emptied out: it
// runs by itself, and the world is played on it as soon as it is in. The
// second has those functions and is fetched behind it. `worker.js` ("an
// engine in two parts") puts it in when it comes, between two requests.
//
// THE ENGINE IS NOT CHANGED, AND NO GAME IS. `civvis.wasm` is what it was,
// and each part has every function of it, by the number it has there: the
// body itself in one part, and in the other a stub that goes to it through a
// table the two share (or, for a function that part never calls, nothing).
// Both work on one memory, one stack and one table of the engine's own. A
// world played on the parts is the world the engine plays, answer for answer.
//
// Two things follow from every body lying in one part as it lies in the
// engine. A browser that has both parts has the engine, byte for byte: the
// second ends in a note of how they go together (`wholeEngine` in worker.js),
// so its next visit downloads the difference from this build and not a whole
// engine (beta/engine_delta.mjs). And a function that turns out to be wanted
// before the second part is in is no wrong answer: it is empty, the engine
// stops there, and worker.js waits for the second part and asks everything
// again.
//
// Which functions an opening wants is counted: a copy of the engine that
// notes each function it enters plays the very worlds a first visit is given
// (`OPENING_BANK`, beta/bake_openings.mjs), further than a visit gets before
// the second part is in, and one game well on its way, so that what a long
// game leans on lies together in the part the browser runs most. Counted on
// other worlds it would not do: of eighteen the first part was not made for,
// sixteen wanted something of the second before turn 11 (2026-12-25).
//
// Nothing is written unless both parts are good modules, worker.js makes the
// engine of them again byte for byte, and a world played on them gives the
// answers it gave on the engine. On any failure the lane is published with
// the engine whole, as it always was.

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
/// The second part's own section: how the engine is made of the two.
export const NOTE = "civvis.whole";

/// How far an opening world that is watched is played for the count. It opens
/// at the engine's own pace, ten turns a second and more, and the second part
/// comes one to eight seconds after the first (10 to 1.6 Mbit/s).
export const WATCHED_TURNS = 100;
/// How many turns the player of one that is played ends at once.
export const PLAYED_TURNS = 3;
/// The game that is counted beside them (tools/engine_hints.mjs, `GAME`).
export const LONG = { seed: 7701, turns: 130 };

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

/// Keep one bit per function in the counting module's own globals.
/// In particular, the engine must see its usual memory size and get
/// the same addresses when it asks for space.
export function noting(engine) {
  const { bytes, all, bodies, globals } = engine;
  const code = [leb(bodies.length)];
  bodies.forEach(({ start, end }, which) => {
    const begins = inside(new Reader(bytes, start)).at;
    const word = leb(globals.length + (which >> 5));
    // global.set(word, i32.or(global.get(word), mask))
    const note = [0x23, ...word, 0x41, ...signed(1 << (which & 31)), 0x72, 0x24, ...word];
    code.push(leb(end - start + note.length), bytes.subarray(start, begins), note, bytes.subarray(begins, end));
  });
  const words = Math.ceil(bodies.length / 32);
  const longer = (found, entry) => {
    const old = new Reader(bytes, found.from), entries = old.number();
    const extra = Array.from({ length: words }, (_, i) => entry(i));
    return section(found.id, [leb(entries + words), bytes.subarray(old.at, found.end), ...extra]);
  };
  return joined([MAGIC, ...all.filter((found) => found.name !== HINTS).map((found) =>
    found.id === GLOBALS ? longer(found, () => [0x7f, 1, 0x41, 0, 0x0b])
      : found.id === EXPORTS ? longer(found, (i) => [...text(ENTERED + i), 3, ...leb(globals.length + i)])
        : found.id === CODE ? section(CODE, code) : bytes.subarray(found.start, found.end))]);
}

export function placeNotes(wasm, count) {
  return () => {
    const flags = new Uint8Array(count);
    for (let i = 0; i < count; i += 32) {
      const word = wasm[ENTERED + (i >> 5)].value;
      for (let j = 0; j < 32 && i + j < count; j++) flags[i + j] = (word >>> j) & 1;
    }
    return flags;
  };
}


// ----------------------------------------------------------------- splitting

const sha256 = (bytes) => crypto.createHash("sha256").update(bytes).digest("hex");

/// The two parts. `early[i]` says that function i is wanted in the first.
export function halved(engine, wanted) {
  const { bytes, all, takes, types, table, memory, named, globals, kept, segments, bodies } = engine;
  // The names the first part gives what the second shares with it say which
  // engine they are parts of: a part of another build's is not taken.
  const mark = sha256(bytes).slice(0, 16);
  const LINKS = `links_${mark}`, TABLE = `table_${mark}`, VARIABLE = (which) => `variable_${which}`;
  const early = bodies.map((_, which) => Boolean(wanted[which]) || kept.has(which));

  // The functions one part calls and the other has, each with a place in the
  // table the parts share: the first part fills the places of its own when it
  // starts, and the second those of its own when it does.
  const crossed = new Set();
  bodies.forEach(({ start, end }, which) => {
    branches(inside(new Reader(bytes, start)), end, () => {}, (called) => {
      if (early[called] !== early[which]) crossed.add(called);
    });
  });
  const links = [...crossed].sort((a, b) => early[b] - early[a] || a - b), place = new Map(links.map((which, at) => [which, at]));
  const firsts = links.filter((which) => early[which]).length;

  // A function that is in the other part: go there with what was given. Made
  // up to `TINY` with instructions that do nothing, which pack small.
  const stub = (which) => {
    const body = [0];
    if (!place.has(which)) body.push(0x00);                    // nobody here calls it
    else {
      for (let at = 0; at < takes[types[which]]; at++) body.push(0x20, ...leb(at));
      body.push(0x41, ...signed(place.get(which)), 0x11, ...leb(types[which]), 1);
    }
    while (body.length < TINY - 1) body.push(0x01);
    body.push(0x0b);
    return [...leb(body.length), ...body];
  };
  const code = (mine) => [leb(bodies.length), ...bodies.map(({ from, end }, which) =>
    early[which] === mine ? bytes.subarray(from, end) : stub(which))];
  // Entries of a table, from `at` on.
  const entries = (which, at, functions) =>
    joined([which ? [2, which] : [0], [0x41], signed(at), [0x0b], which ? [0] : [], leb(functions.length), ...functions.map(leb)]);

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
        : found.id === ELEMENTS ? longer(found, [entries(1, 0, links.slice(0, firsts))])
          : found.id === CODE ? section(CODE, code(true)) : bytes.subarray(found.start, found.end))]);

  // The second brings what is missing: its own places in the shared table, and
  // its functions in the engine's, over the empty ones that stand there.
  const shared = (name, kind) => [...text("first"), ...text(name), ...kind];
  const imports = [
    shared(named, [2, 0, ...leb(memory)]), shared(TABLE, [1, 0x70, 0, ...leb(table)]),
    shared(LINKS, [1, 0x70, 0, ...leb(links.length)]),
    ...globals.map(([type, changes], which) => shared(VARIABLE(which), [3, type, changes]))];
  const filled = [entries(1, firsts, links.slice(firsts))];
  for (const { at, functions } of segments) {
    for (let from = 0; from < functions.length; from++) {
      let to = from;
      while (to < functions.length && !early[functions[to]]) to++;
      if (to > from) filled.push(entries(0, at + from, functions.slice(from, to)));
      from = to;
    }
  }
  const copied = (id) => { const found = all.find((one) => one.id === id); return bytes.subarray(found.start, found.end); };
  // Which part has a function's body, a bit each, and how much longer the
  // first part's lists are than the engine's.
  const where = new Uint8Array(Math.ceil(bodies.length / 8));
  early.forEach((here, which) => { if (!here) where[which >> 3] |= 1 << (which & 7); });
  const rare = lateHints(bytes, all, early);
  const second = joined([MAGIC, copied(TYPES), section(IMPORTS, [leb(imports.length), ...imports]), copied(FUNCTIONS),
    section(ELEMENTS, [leb(filled.length), ...filled]), ...(rare ? [rare] : []), section(CODE, code(false)),
    section(CUSTOM, [text(NOTE), where, leb(added.length), ...added.map((one) => one.flatMap(leb))])]);
  const early_ = early.filter(Boolean).length;
  return { first, second, early: early_, late: bodies.length - early_, links: links.length };
}

/// What the engine says of its rare branches (tools/engine_hints.mjs), of the
/// second part's functions only. The first keeps the engine's own section:
/// what it says of a function that is empty there is read by nobody.
function lateHints(bytes, all, early) {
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
    if (!early[which]) mine.push(bytes.subarray(from, reader.at));
  }
  return mine.length ? section(CUSTOM, [text(HINTS), leb(mine.length), ...mine]) : null;
}

/// The parts, running as one engine.
export async function together(first, second) {
  const one = (await WebAssembly.instantiate(first, {})).instance.exports;
  await WebAssembly.instantiate(second, { first: one });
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
/// them, to `turns`.
export function watched(ask, turns, sight = "") {
  let state = ask("GET", "/state?painted=&viewer=h&think=0&planet=1"), thought = state.ai_reasoning?.cursor ?? 0;
  ask("GET", "/live-pause");
  ask("POST", "/spectator-status", { paused: false });
  while (!state.finished && state.turn < turns) {
    const have = `${state.seed}:${state.turn}:0:${state.frame_sequence}`;
    const next = ask("GET", `/state?have=${have}&think=${thought}${sight}`);
    if (next.turn === state.turn && next.frame_sequence === state.frame_sequence && !next.finished) {
      throw new Error("the world did not advance");
    }
    thought = next.ai_reasoning?.cursor ?? thought;
    state = next;
  }
  return state.turn;
}

/// The worlds a first visit opens on, from a lane's own shim.js: each is asked
/// what its page asks, in that order (seen of the seven pages, 2026-12-25),
/// and `turns` is how far it is watched.
export function openingsOf(shim) {
  const found = /const OPENING_BANK\s*=\s*(\{.*\});$/m.exec(shim);
  if (!found) return [];
  const bank = JSON.parse(found[1]), worlds = [];
  const reads = ["/machine-metrics", "/gene-program", "/state?painted=&viewer=h&think=0&planet=1", "/rules"];
  for (const seed of Object.keys(bank.seeds)) {
    worlds.push({ page: "", seed: +seed, turns: WATCHED_TURNS, play(ask) {
      ask("GET", "/runtime");
      ask("POST", "/pace", { ...bank.settings, state: false });
      // A visitor who drew the map from its file asks for its tile marks.
      // The first part needs this path as well as the full opening below.
      ask("GET", `/state?painted=&viewer=h&think=0&planet=1&baked=${seed}:1:0:0`);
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
const worldsOf = (shim) => [...openingsOf(shim), { seed: LONG.seed, turns: LONG.turns, play(ask) {
  ask("POST", "/new", { seed: LONG.seed, num_players: 6, num_city_states: 9, width: 74, height: 46, map_script: "continents",
    map_topology: "planet", game_speed: "online", max_turns: 250, spectate: true, paused: false, force: true });
  ask("POST", "/pace", { ms: 0, paused: false });
} }];

/// Plays one world on an engine of its own: `modules` is the engine or its
/// parts, and `count` how many functions it takes notes of, if it does.
async function playedOne({ seed, play, turns = 0 }, { modules: [first, second], count = 0 }) {
  const wasm = (await WebAssembly.instantiate(first, {})).exports;
  if (second) await WebAssembly.instantiate(second, { first: wasm });
  const notes = count ? placeNotes(wasm, count) : null, heard = crypto.createHash("sha256"), ask = asking(wasm, seed, heard);
  play(ask);
  const turn = turns ? watched(ask, turns, "&sight=tiles") : 0;
  return { turn, heard: heard.digest("hex"), notes: notes ? notes() : null };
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
// engine. Keep one 0 or 1 per function beside the cached engine.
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
    if (bits.length !== count || /[^01]/.test(bits) || data.slice(0, 64) !== sha256(path.basename(file) + bits)) return null;
    return Uint8Array.from(bits, Number);
  } catch { return null; }
}

function keepCounts(file, wanted, say) {
  const tmp = `${file}.${crypto.randomUUID()}`, bits = wanted.join("");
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

  const count = engine.bodies.length, file = worlds ? null : openingCounts(cache, bytes, shim);
  const kept = readCounts(file, count), wanted = kept ?? new Uint8Array(count);
  const examples = [0, played.length - 1];
  let expected;
  if (kept) {
    say("   reusing opening function counts, replaying both checks against the whole engine");
  } else {
    // The longest first, so that no thread is left with it at the end.
    const modules = [await WebAssembly.compile(noting(engine))];
    const order = played.map((_, at) => at).sort((a, b) => (played[b].turns ?? 0) - (played[a].turns ?? 0) || a - b);
    const told = await play(order.map((at) => ({ at, modules, count })));
    for (const { notes } of told) notes.forEach((entered, which) => { if (entered) wanted[which] = 1; });
    expected = examples.map((at) => told[order.indexOf(at)]);
  }

  const { first, second, early, late, links } = halved(engine, wanted);
  if (!WebAssembly.validate(first) || !WebAssembly.validate(second)) throw new Error("a part of the engine is not a valid module");
  if (Buffer.compare(whole(first, second), bytes) !== 0) throw new Error("worker.js does not make the engine of its two parts");
  // The first world on the first part alone, as a visit plays it, and the last
  // on both. A fresh count has already played these on the whole engine.
  // When reusing counts, play the two originals alongside the two checks.
  const [alone, behind] = await Promise.all([first, second].map((part) => WebAssembly.compile(part)));
  const again = [{ at: examples[0], modules: [alone] }, { at: examples[1], modules: [alone, behind] }];
  if (kept) {
    const modules = [await WebAssembly.compile(bytes)];
    again.push(...examples.map((at) => ({ at, modules })));
  }
  const answers = await play(again);
  expected ??= answers.slice(examples.length);
  examples.forEach((at, which) => {
    const { heard, turn } = answers[which];
    if (heard !== expected[which].heard) {
      throw new Error(`the world of seed ${played[at].seed} is another on the engine's parts (turn ${turn})`);
    }
  });

  if (file && !kept) keepCounts(file, wanted, say);
  fs.mkdirSync(folder, { recursive: true });
  const parts = {};
  for (const [name, part] of Object.entries({ first, second })) {
    // By their own bytes: a page that has the first part when the site moves
    // on to the next build can still be sent the second. Cloudflare Pages goes
    // on answering an address a deployment has dropped (beta/_worker.js,
    // `ENGINE`), where the same name would hold the next build's part.
    const version = sha256(part), file = `${version.slice(0, 16)}.wasm`;
    fs.writeFileSync(path.join(folder, file), part);
    parts[name] = `${FOLDER}/${file}?v=${version}`;
  }
  const table = { ...parts, bytes: [first.length, second.length] };
  fs.writeFileSync(shimPath, shim.replace(PLACEHOLDER, () => `const ENGINE_HALVES = ${JSON.stringify(table)};`));
  say(`   ${played.length} worlds ${kept ? "from cached counts" : "counted"}: ${early.toLocaleString("en-US")} functions first (${first.length.toLocaleString("en-US")} bytes), `
    + `${late.toLocaleString("en-US")} behind them (${second.length.toLocaleString("en-US")} bytes), ${links.toLocaleString("en-US")} called across`);
  return { table, early, late, links };
}

if (isMainThread && process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [lane, cache] = process.argv.slice(2);
  if (!lane) { console.error("usage: engine_halves.mjs LANE [ENGINE_CACHE]"); process.exit(2); }
  const began = Date.now();
  publish(lane, { cache, say: (line) => console.log(line) })
    .then((made) => { if (made) console.log(`   in ${((Date.now() - began) / 1000).toFixed(0)} s`); })
    .catch((error) => { console.error(`   ${error.stack || error}`); process.exit(1); });
}
