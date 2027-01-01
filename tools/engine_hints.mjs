#!/usr/bin/env node
// The engine tells the browser which of its branches are rare.
//
//   node tools/engine_hints.mjs ENGINE.wasm OUT.wasm
//
// A browser compiles the engine's hot functions to machine code without
// knowing which side of a branch a game takes, so it lays both out in the way
// of the common one and keeps values in registers for both. A WebAssembly
// module may say: a section of its own (`metadata.code.branch_hint`, the
// standard's "code metadata") holds, for a function, where in it a branch
// stands and whether it is likely taken. Chrome and Safari read it and the
// engine takes them 5 to 6% less time; a browser that does not know it passes
// it over (docs/VIEWER_SMOOTHNESS.md, "The engine says which branches are
// rare").
//
// Which are rare is counted: a copy of the engine with a counter before every
// `if` and `br_if` plays one watched game of the world the site opens on. The
// record the compiler is given (tools/engine_profile.py) cannot say it. That
// one names the compiler's branches, and `wasm-opt` rewrites them afterwards;
// a hint is a place in the finished file, so this comes last.
//
// A HINT CHANGES NO GAME. OUT is ENGINE byte for byte with the one section
// put in before its code, and the section is no part of what the code does.
// The same engine always gets the same hints: the game is a fixed seed, and a
// returning visitor holds the engine by its bytes.
//
// Anything it does not know (an instruction, a kind of import) stops it with
// nothing written, and `beta/publish.sh` publishes the engine without hints.

import {readFileSync, writeFileSync} from 'node:fs';
import {pathToFileURL} from 'node:url';

/// The game that is counted. 7701 is one of the two the compiler's record is
/// made of, and none that the measurements were taken on. One game to turn 130
/// gives what two to turn 165 give, in a third of the time.
export const GAME = {seed: 7701, turns: 130};

/// A branch the game came to fewer times than this is left out: it costs the
/// download four bytes and the engine next to no time.
export const TIMES = 3000;

/// And one that goes the other way more often than this has no rare side.
/// 2% and 5% measured the same; 10% took a quarter off the gain, 35% nearly
/// all of it.
export const RARE = 0.05;

export const SECTION = 'metadata.code.branch_hint';

const CUSTOM = 0, TYPES = 1, IMPORTS = 2, FUNCTIONS = 3, GLOBALS = 6, EXPORTS = 7, CODE = 10;
const COUNTS = '__branch_counts';

export function leb(value) {
  const out = [];
  do {
    const byte = value % 128;
    value = Math.floor(value / 128);
    out.push(value ? byte | 128 : byte);
  } while (value);
  return out;
}

export const text = value => { const bytes = new TextEncoder().encode(value); return [...leb(bytes.length), ...bytes]; };

export class Reader {
  constructor(bytes, at = 0) { this.bytes = bytes; this.at = at; }
  byte() { return this.bytes[this.at++]; }
  number() {
    let value = 0, scale = 1, byte;
    do { byte = this.byte(); value += (byte & 127) * scale; scale *= 128; } while (byte & 128);
    return value;
  }
  /// Any LEB128 number, signed or not, passed over.
  skip(times = 1) { while (times--) while (this.byte() & 128); }
  text() { const size = this.number(), from = this.at; this.at += size; return new TextDecoder().decode(this.bytes.subarray(from, this.at)); }
  limits() { const flags = this.number(); this.skip(flags & 1 ? 2 : 1); }
  /// Where an instruction reads or writes: the alignment (with a bit that says
  /// a memory's number follows) and the offset.
  place() { if (this.number() & 64) this.skip(); this.skip(); }
}

/// The module's sections, each with the bytes of its header.
export function sections(bytes) {
  if (Buffer.from(bytes.subarray(0, 8)).toString('hex') !== '0061736d01000000') throw new Error('not a WebAssembly module');
  const found = [], reader = new Reader(bytes, 8);
  while (reader.at < bytes.length) {
    const start = reader.at, id = reader.byte(), size = reader.number(), from = reader.at;
    reader.at += size;
    if (reader.at > bytes.length) throw new Error('a section runs past the end of the module');
    found.push({id, start, from, end: reader.at, name: id === CUSTOM ? new Reader(bytes, from).text() : ''});
  }
  return found;
}

/// Past one instruction; gives back what it begins with. `called` is told
/// which function a direct call is of.
export function step(reader, called = () => {}) {
  const op = reader.byte();
  if (op === 0x10 || op === 0x12) called(reader.number());                             // calls
  else if (op === 0x02 || op === 0x03 || op === 0x04 || op === 0x0c || op === 0x0d     // block, loop, if, br, br_if
    || (op >= 0x20 && op <= 0x26) || (op >= 0x3f && op <= 0x42)                        // variables, tables, memory's size, whole numbers
    || op === 0xd0 || op === 0xd2) reader.skip();
  else if (op === 0x11 || op === 0x13) reader.skip(2);                                 // indirect calls
  else if (op === 0x0e) reader.skip(reader.number() + 1);                              // br_table
  else if (op === 0x1c) reader.skip(reader.number());                                  // select of a type
  else if (op >= 0x28 && op <= 0x3e) reader.place();                                   // loads and stores
  else if (op === 0x43) reader.at += 4;
  else if (op === 0x44) reader.at += 8;
  else if (op === 0xfc) {
    const which = reader.number();
    if (which === 8 || which === 10 || which === 12 || which === 14) reader.skip(2);
    else if (which > 7 && which <= 17) reader.skip();
    else if (which > 17) throw new Error(`an instruction this does not know: fc ${which}`);
  } else if (op === 0xfd) {
    const which = reader.number();
    if (which <= 11 || which === 92 || which === 93) reader.place();
    else if (which === 12 || which === 13) reader.at += 16;
    else if (which >= 21 && which <= 34) reader.at += 1;
    else if (which >= 84 && which <= 91) { reader.place(); reader.at += 1; }
  } else if (!(op <= 0x01 || op === 0x05 || op === 0x0b || op === 0x0f || op === 0x1a || op === 0x1b
    || (op >= 0x45 && op <= 0xc4) || op === 0xd1)) throw new Error(`an instruction this does not know: ${op.toString(16)}`);
  return op;
}

/// Tells `seen` where each `if` and `br_if` of one body begins, and `called`
/// which function each of its direct calls is of (beta/engine_halves.mjs).
export function branches(reader, end, seen, called) {
  while (reader.at < end) {
    const at = reader.at, op = step(reader, called);
    if (op === 0x04 || op === 0x0d) seen(at);
  }
  if (reader.at !== end) throw new Error('a function runs past its end');
}

/// The engine with a counter before every branch, and where each branch is:
/// `where[i]` is a function's number and how far into it the branch stands, as
/// a hint names them. Counter i is two 32-bit numbers, how often the branch's
/// condition was false and how often true, from the address the module's
/// exported global holds. (The busiest branch of a whole game comes to 0.2
/// thousand million, a twentieth of what 32 bits hold.)
export function counting(bytes) {
  const all = sections(bytes), section = id => all.find(one => one.id === id);
  const parameters = [];
  {
    const reader = new Reader(bytes, section(TYPES).from);
    for (let left = reader.number(); left; left--) {
      if (reader.byte() !== 0x60) throw new Error('a type this does not know');
      const taken = reader.number();
      reader.skip(taken);
      reader.skip(reader.number());
      parameters.push(taken);
    }
  }
  let functions = 0, globals = 0;
  if (section(IMPORTS)) {
    const reader = new Reader(bytes, section(IMPORTS).from);
    for (let left = reader.number(); left; left--) {
      reader.text(); reader.text();
      const kind = reader.byte();
      if (kind === 0) { reader.skip(); functions++; }
      else if (kind === 1) { reader.skip(); reader.limits(); }
      else if (kind === 2) reader.limits();
      else if (kind === 3) { reader.skip(); reader.byte(); globals++; }
      else throw new Error('an import this does not know');
    }
  }
  const types = [];
  {
    const reader = new Reader(bytes, section(FUNCTIONS).from);
    for (let left = reader.number(); left; left--) types.push(reader.number());
  }
  const base = globals + (section(GLOBALS) ? new Reader(bytes, section(GLOBALS).from).number() : 0);

  const where = [], bodies = [];
  const reader = new Reader(bytes, section(CODE).from), count = reader.number();
  for (let which = 0; which < count; which++) {
    const size = reader.number(), start = reader.at, end = start + size;
    const groups = reader.number(), declared = reader.at;
    let locals = parameters[types[which]];
    for (let left = groups; left; left--) { locals += reader.number(); reader.skip(); }
    // Two more variables: the condition, and where its counter is.
    const taken = leb(locals), counter = leb(locals + 1);
    const parts = [leb(groups + 1), bytes.subarray(declared, reader.at), [2, 0x7f]];
    let copied = reader.at;
    branches(reader, end, at => {
      const place = leb(where.length * 8);
      where.push([functions + which, at - start]);
      parts.push(bytes.subarray(copied, at), [
        0x21, ...taken,                                             // the condition, set aside
        0x23, ...leb(base), 0x20, ...taken, 0x45, 0x45, 0x41, 2, 0x74, 0x6a, // the counters + 4 if it is not zero
        0x22, ...counter, 0x20, ...counter, 0x28, 2, ...place,      // the count
        0x41, 1, 0x6a, 0x36, 2, ...place,                           // and one more
        0x20, ...taken]);                                           // the condition, as it was
      copied = at;
    });
    parts.push(bytes.subarray(copied, end));
    bodies.push(leb(parts.reduce((sum, part) => sum + part.length, 0)));
    for (const part of parts) bodies.push(part);
  }

  const out = [bytes.subarray(0, 8)];
  // One at a time: the engine's code is a million parts, more than a call takes arguments.
  const written = (id, parts) => {
    out.push([id, ...leb(parts.reduce((sum, part) => sum + part.length, 0))]);
    for (const part of parts) out.push(part);
  };
  // A section with one entry more; both of these are a number and that many entries.
  const longer = (id, entry) => {
    const old = new Reader(bytes, section(id).from), entries = old.number();
    written(id, [leb(entries + 1), bytes.subarray(old.at, section(id).end), entry]);
  };
  if (!section(GLOBALS) || !section(EXPORTS)) throw new Error('the engine has no globals or no exports');
  for (const one of all) {
    if (one.id === GLOBALS) longer(GLOBALS, [0x7f, 1, 0x41, 0, 0x0b]);
    else if (one.id === EXPORTS) longer(EXPORTS, [...text(COUNTS), 3, ...leb(base)]);
    else if (one.id === CODE) written(CODE, [leb(count)].concat(bodies));
    else out.push(bytes.subarray(one.start, one.end));
  }
  return {module: Buffer.concat(out.map(part => Buffer.from(part))), where};
}

/// The hints: [function, [[offset, likely], ...]], in the order of the module.
export function hints(where, counts, {times = TIMES, rare = RARE} = {}) {
  const by = new Map();
  where.forEach(([which, offset], place) => {
    const no = counts[2 * place], yes = counts[2 * place + 1], came = no + yes;
    if (came < times || Math.min(no, yes) > came * rare) return;
    if (!by.has(which)) by.set(which, []);
    by.get(which).push([offset, yes > no ? 1 : 0]);
  });
  return [...by].sort((a, b) => a[0] - b[0]);
}

/// The engine with the hints in it, in place of any it had.
export function hinted(bytes, found) {
  const body = [...text(SECTION), ...leb(found.length)];
  for (const [which, places] of found) {
    body.push(...leb(which), ...leb(places.length));
    for (const [offset, likely] of places) body.push(...leb(offset), 1, likely);
  }
  const all = sections(bytes).filter(one => one.name !== SECTION), out = [bytes.subarray(0, 8)];
  for (const one of all) {
    // They are read before the code they are about.
    if (one.id === CODE) out.push(Uint8Array.from([CUSTOM, ...leb(body.length)]), Uint8Array.from(body));
    out.push(bytes.subarray(one.start, one.end));
  }
  return Buffer.concat(out);
}

/// Memory of the counters' own, past all the engine has, and the counters put
/// there; gives back where. Before the engine is asked for anything: until they
/// are placed they stand at address 0, on its variables and its rules, and its
/// first call is counted like any other. Asking the engine for the room was that
/// first call. Three of its counts landed in the text of the rules, or none did,
/// by the order the compiler had put the functions in that day.
export function placeCounters(wasm, branchCount) {
  const first = wasm.memory.grow(Math.ceil(branchCount * 8 / 65536)) * 65536;
  wasm[COUNTS].value = first;
  return first;
}

/// Plays the world civvis.ai opens on, as tools/engine_profile_play.mjs does,
/// and gives back what the counters held at the end.
async function played(module, branchCount, {seed, turns}) {
  const {instance} = await WebAssembly.instantiate(module, {});
  const wasm = instance.exports, encoder = new TextEncoder(), decoder = new TextDecoder();
  const first = placeCounters(wasm, branchCount);
  const ask = (method, path, body) => {
    const request = encoder.encode(JSON.stringify({method, path, body: body ? JSON.stringify(body) : '', seed}));
    const at = wasm.civvis_alloc(request.length);
    new Uint8Array(wasm.memory.buffer, at, request.length).set(request);
    const answer = wasm.civvis_request(at, request.length);
    const length = new DataView(wasm.memory.buffer).getUint32(answer, true);
    const value = JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, answer + 4, length)));
    wasm.civvis_free(answer, length + 4);
    if (value.error) throw new Error(value.error);
    return value;
  };
  ask('POST', '/new', {seed, num_players: 6, num_city_states: 9, width: 74, height: 46, map_script: 'continents',
    map_topology: 'planet', game_speed: 'online', max_turns: 250, spectate: true, paused: false, force: true});
  ask('POST', '/pace', {ms: 0, paused: false});
  let state = ask('GET', '/state?painted=&viewer=h&think=0'), thought = state.ai_reasoning?.cursor ?? 0;
  while (!state.finished && state.turn < turns) {
    const have = `${state.seed}:${state.turn}:0:${state.frame_sequence}`;
    const next = ask('GET', `/state?painted=&viewer=h&have=${have}&think=${thought}`);
    if (next.turn === state.turn && next.frame_sequence === state.frame_sequence && !next.finished) throw new Error('the world did not advance');
    thought = next.ai_reasoning?.cursor ?? thought;
    state = next;
  }
  return {turn: state.turn, counts: new Uint32Array(wasm.memory.buffer.slice(first, first + branchCount * 8))};
}

async function main([engine, out]) {
  if (!engine || !out) { console.error('usage: engine_hints.mjs ENGINE.wasm OUT.wasm'); process.exit(2); }
  const began = Date.now(), bytes = readFileSync(engine);
  const {module, where} = counting(bytes);
  const {turn, counts} = await played(module, where.length, GAME);
  const found = hints(where, counts), told = found.reduce((sum, [, places]) => sum + places.length, 0);
  if (!told) throw new Error('the game came to no branch often enough');
  const made = hinted(bytes, found);
  if (!WebAssembly.validate(made)) throw new Error('the engine with hints is not a valid module');
  writeFileSync(out, made);
  console.log(`   seed ${GAME.seed} to turn ${turn}: ${told} of ${where.length} branches have a rare side, in ${found.length} functions; `
    + `${made.length - bytes.length} bytes, ${((Date.now() - began) / 1000).toFixed(0)} s`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv.slice(2)).catch(error => { console.error(`   ${error.stack || error}`); process.exit(1); });
}
