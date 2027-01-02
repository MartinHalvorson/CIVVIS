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
// So a lane carries its engine a second time, in five parts, in the order a
// visit comes to need them:
//
//   the first   what the openings run in their first ten turns, and no more.
//               The engine's code is taken in the straight stretches that are
//               run from their first instruction to their last or not at all,
//               and that is 22% of them (2026-12-31). It runs by itself.
//               It is of use before all of it is in, for it comes in four
//               stages, one after the other in the one file (`staged`): on the
//               first, 0.5 MB of its 1.8 to download, a world is made and no
//               turn played; on the second it takes its first two turns; the
//               third is all of its code; and the fourth is no code, but what
//               the engine has in its memory from the start and no opening has
//               read by then (`unread`). That is two thirds of it: what the
//               panels say, and the names of what a young world has not.
//   the second  the engine again, on the memory, the table and the variables
//               of the first, with what the openings run by turn 30: a line
//               brings the code of a turn sooner than a watched world plays
//               it, so the world need not wait for all of that. The game goes
//               over to it, or straight to the third where that comes at once.
//   the third   the same again: every function an opening calls in some more
//               turns or a long game calls much (`BUSY`), with all it has. The
//               game goes over to it when it comes, and never goes back. It is
//               early for that: a browser makes its best code of what has run
//               for a while, and does it again for another module.
//   the fourth  the functions an opening calls after that.
//   the fifth   the functions that are left.
//
// They are fetched one after the other. `worker.js` ("an engine in parts")
// puts each in when it comes, between two requests, and does not ask a watched
// opening for a turn that the parts it has were not made for (`LIMITS`).
//
// THE ENGINE IS NOT CHANGED, AND NO GAME IS. `civvis.wasm` is what it was.
// Each part is a module of its own that has every function of the engine by
// the number it has there. From the second on the body itself is in one, and in
// the others a stub that goes to it through a table they share (or, for a
// function that nobody there calls, nothing). A world played on the parts is
// the world the engine plays, answer for answer.
//
// Where something was left out stands the instruction that stops the engine.
// So what turns out to be wanted before its part is in is no wrong answer:
// worker.js waits for the rest and asks everything again. Data that is not
// there stops nothing. So until it is, worker.js asks nothing but what was
// counted, in the worlds that were counted, and each of those is played here
// without it and has to come out the same.
//
// The later parts are sent as what they have that the ones before them had not
// (the format of beta/engine_delta.mjs), so that nothing is downloaded twice.
// A browser that has all the parts has the engine, byte for byte: each but the
// first ends in a note of how they go together (`wholeEngine` in worker.js),
// so its next visit downloads the difference from this build and not a whole
// engine.
//
// What an opening wants is counted: a copy of the engine that notes each
// function's calls and each stretch it runs plays the very worlds a first
// visit is given (`OPENING_BANK`, beta/bake_openings.mjs), asked what the page
// asks in the order it asks it. Counted on other worlds it would not do: of
// eighteen the first part was not made for, sixteen wanted something of the
// others before turn 11 (2026-12-25). Nor in another order: two of the eight
// then wanted something by turns 3 and 9 (`short`). So each is played again
// with the engine's memory in disorder, and again with the clock pressed all
// along, which is what a visitor presses first; some with everything else that
// may be pressed. One game well on its way is played beside them, so that what
// a long game leans on lies together.
//
// Which code runs depends on the world, which is the same for every visitor,
// and on the memory, which is not: a list of free blocks is empty here and has
// one there. So a part that is cut has all of whatever could go either way by that
// (`early`). With only what had been run, 6 of 96 openings in memories of
// another disorder stopped before turn 30, and with this none.
//
// Nothing is written unless the parts are good modules, worker.js makes the
// engine of them again byte for byte, and a world played on them gives the
// answers it gave on the engine. On any failure the lane is published with
// the engine whole, as it always was.
//
// A lane may be of an older revision than this script. Its page is given what
// it knows: the first part in one (until the evening of 2026-12-31), four
// parts, the first cut to thirty turns (that morning), or whole
// functions in three or in two, the first of them with what an opening calls by
// turn 30 or 100.

import crypto from "node:crypto";
import { once } from "node:events";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath, pathToFileURL } from "node:url";
import { Worker, isMainThread, parentPort, workerData } from "node:worker_threads";
import { Bytes, STARTS, written } from "./engine_delta.mjs";
import { Reader, SECTION as HINTS, leb, sections, step, text } from "../tools/engine_hints.mjs";

export const FOLDER = "assets/engine-halves";
export const PLACEHOLDER = "const ENGINE_HALVES = null;";
/// What the page calls them, in the order they are fetched.
export const PARTS = ["first", "second", "third", "fourth", "fifth"];
/// Which stretches the parts that are cut have, a byte each: left beside the parts for
/// engine_delta.mjs, which takes it away (`comesBack`).
export const STRETCHES = "stretches";
/// What of the engine's data comes later (`unread`), two 32-bit numbers a piece: left
/// there for it as well.
export const LATER = "later";
/// The later parts' own section: how the engine is made of them all.
export const NOTE = "civvis.whole";
/// What the first part begins with where it is in stages (`staged`).
export const STAGED = "CVS1";

/// How far an opening world that is watched can go on each of the first part's
/// stages, on all of that part, and with the second, the third and the fourth.
/// It opens at the engine's own pace, up to fifty turns a second, and the second
/// part comes 0.3 to 2 s after the first (10 to 1.6 Mbit/s), the third 1 to 6 s
/// after that.
export const LIMITS = [1, 3, 10, 30, 50, 100];
/// How many of the limits the first part has a stage for: an engine each, laid
/// end to end in the one file (`staged`), and the data that comes later after them.
export const STAGES = 3;
/// How many of the limits have an engine of their own that is cut to what is
/// wanted by then (`early`). The next one has whole functions, for good.
export const CUT = STAGES + 1;
export const WATCHED_TURNS = LIMITS.at(-1);
/// How many turns the player of one that is played ends at once.
export const PLAYED_TURNS = 3;
/// The game that is counted beside them (tools/engine_hints.mjs, `GAME`).
export const LONG = { seed: 7701, turns: 130 };
/// How many calls in that game make a function one that a long game leans on:
/// those are in the second part. (With all it calls there, that part was 12%
/// larger and the game no quicker, within 0.2%.)
export const BUSY = 3000;
/// How many bytes a stretch has to have to be worth leaving out, or copying.
export const WORTH = 12;
/// And how many a piece of the engine's data, which is sent with its address.
export const PIECE = 32;
/// How far below the first byte of that data a game was seen to change (`unread`)
/// nothing is left out: what else may change lies there.
export const CLEAR = 16384;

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
  ELEMENTS = 9, CODE = 10, DATA = 11;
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
  const out = new Uint8Array(lengthOf(parts));
  let at = 0;
  for (const part of parts) { out.set(part, at); at += part.length; }
  return out;
}

/// How long the allocator's lists are in memory (crates/civvis-runtime/src/pools.rs, `Lists`): the
/// address of a block for each of 128 sizes, and the two of the slab in hand,
/// which the compiler may lay before them.
const LISTS = 128 * 4, SLAB = 2 * 4;

const lengthOf = (parts) => parts.reduce((sum, part) => sum + part.length, 0);

/// A section, as the parts it is laid out of.
const section = (id, parts) => [[id, ...leb(lengthOf(parts))], ...parts];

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

  const takes = [], types = [], globals = [], exported = new Map(), segments = [], bodies = [];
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
    if (kind === 0) exported.set(name, which);
    if (kind === 2) named = name;
  });
  if (named === null) throw new Error("the engine does not export its memory");
  const kept = new Set(exported.values());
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

  // What its memory holds from the start, a piece at a time: where in memory,
  // and where in the module. One that is not laid out so, in order, is not cut.
  let data = [];
  if (one(DATA)) {
    reader = open(DATA);
    each(reader, () => {
      if (data && reader.number() !== 0) data = null;
      if (!data) return;
      const at = constant(reader), size = reader.number(), last = data.at(-1);
      if (at === null || (last && at < last.at + last.size)) data = null;
      else data.push({ at, from: reader.at, size });
      reader.at += size;
    });
  }
  return { bytes, all, takes, types, table, memory, named, globals, exported, kept, segments, bodies, data: data ?? [], ...stretched(bytes, bodies) };
}

/// Past a function's variables, to its first instruction.
function inside(reader) {
  for (let left = reader.number(); left; left--) reader.skip(2);
  return reader;
}

const BLOCK = 0x02, LOOP = 0x03, IF = 0x04, ELSE = 0x05, END = 0x0b, BR_IF = 0x0d;
/// What a straight stretch of code ends with. All of it is run or none.
const ends = (op) => op === IF || op === ELSE || op === END || op === BR_IF;

/// Where the straight stretches of the engine's code begin (`begins`), and
/// which of them is the first of each function (`first`, and one more).
function stretched(bytes, bodies) {
  const first = new Uint32Array(bodies.length + 1), begins = [];
  bodies.forEach(({ start, end }, which) => {
    const reader = inside(new Reader(bytes, start));
    first[which] = begins.length;
    begins.push(reader.at);
    while (reader.at < end) if (ends(step(reader)) && reader.at < end) begins.push(reader.at);
    if (reader.at !== end) throw new Error("a function runs past its end");
  });
  first[bodies.length] = begins.length;
  return { first, begins };
}

// ------------------------------------------------------------------ counting

/// The engine with a count of each function's calls and a bit for each of its
/// stretches, in variables of its own: it must see its usual memory size and
/// get the same addresses when it asks for space.
export function noting(engine) {
  const { bytes, all, bodies, globals, first, begins } = engine;
  const calls = globals.length, bits = calls + bodies.length, words = Math.ceil(begins.length / 32);
  const code = [leb(bodies.length)];
  bodies.forEach(({ start, end }, which) => {
    const mine = leb(calls + which), body = [bytes.subarray(start, begins[first[which]]), [0x23, ...mine, 0x41, 1, 0x6a, 0x24, ...mine]];
    for (let at = first[which]; at < first[which + 1]; at++) {
      const word = leb(bits + (at >> 5)), next = at + 1 < first[which + 1] ? begins[at + 1] : end;
      // That the first of them was run is in the count.
      if (at > first[which]) body.push([0x23, ...word, 0x41, ...signed(1 << (at & 31)), 0x72, 0x24, ...word]);
      body.push(bytes.subarray(begins[at], next));
    }
    code.push(leb(lengthOf(body)));
    for (const part of body) code.push(part);
  });
  const more = Array.from({ length: bodies.length + words }, (_, at) => at);
  const longer = (found, entry) => {
    const old = new Reader(bytes, found.from), entries = old.number();
    return section(found.id, [leb(entries + more.length), bytes.subarray(old.at, found.end), ...more.map(entry)]);
  };
  return joined([MAGIC, ...all.filter((found) => found.name !== HINTS).flatMap((found) =>
    found.id === GLOBALS ? longer(found, () => [0x7f, 1, 0x41, 0, 0x0b])
      : found.id === EXPORTS ? longer(found, (at) => [...text(ENTERED + at), 3, ...leb(calls + at)])
        : found.id === CODE ? section(CODE, code) : [bytes.subarray(found.start, found.end)])]);
}

/// How often each function has been called and which stretches have been run,
/// whenever it is asked. `first` is the engine's.
export function placeNotes(wasm, first) {
  const functions = first.length - 1, stretches = first[functions];
  const variables = (from, count) => Array.from({ length: count }, (_, at) => wasm[ENTERED + (from + at)]);
  const counts = variables(0, functions), words = variables(functions, Math.ceil(stretches / 32));
  return () => {
    const calls = Uint32Array.from(counts, (one) => one.value), ran = new Uint8Array(stretches);
    words.forEach((one, word) => {
      for (let bits = one.value, at = word * 32; bits; bits >>>= 1, at++) if (bits & 1) ran[at] = 1;
    });
    calls.forEach((count, which) => { if (count) ran[first[which]] = 1; });
    return { calls, ran };
  };
}

/// The engine's data as it lies in memory, from `base` on.
export function dataOf({ bytes, data }) {
  if (!data.length) return { base: 0, image: new Uint8Array(0) };
  const base = data[0].at, last = data.at(-1), image = new Uint8Array(last.at + last.size - base);
  for (const { at, from, size } of data) image.set(bytes.subarray(from, from + size), at - base);
  return { base, image };
}

/// How many bytes each of the instructions from 0x28 on reads.
const READS = [4, 8, 4, 8, 1, 1, 2, 2, 1, 1, 2, 2, 4, 4];

/// The engine with a byte for each of its data's that says if it was read, by an
/// instruction or as part of a block that was copied. They lie in the memory it
/// is given first (`placeMarks`). Null for an engine that reads in ways this does not
/// know, or has no data.
export function marking(engine) {
  const { bytes, all, takes, types, memory, bodies, first, begins, data } = engine, { base, image } = dataOf(engine);
  if (!data.length) return null;
  const marks = memory * 65536, MARK = bodies.length, COPY = MARK + 1, code = [leb(bodies.length + 2)];
  let known = true;
  bodies.forEach(({ start, end }, which) => {
    const reader = new Reader(bytes, begins[first[which]]), body = [];
    let from = start;
    while (reader.at < end) {
      const at = reader.at, op = step(reader), width = READS[op - 0x28], its = new Reader(bytes, at + 1);
      if (width) {
        if (its.number() & 64) known = false;
        body.push(bytes.subarray(from, at), [0x41, ...signed(its.number() | 0), 0x41, width, 0x10, ...leb(MARK)]);
        from = at;
      } else if (op === 0xfc) {
        const what = its.number();
        if (what === 10) {
          body.push(bytes.subarray(from, at), [0x10, ...leb(COPY)]);
          from = reader.at;
        } else if (what === 8) known = false;
      } else if (op === 0xfd) {
        const what = its.number();
        if (what <= 10 || (what >= 84 && what <= 87) || what === 92 || what === 93) known = false;
      }
    }
    body.push(bytes.subarray(from, end));
    code.push(leb(lengthOf(body)), ...body);
  });
  if (!known) return null;
  // Within the data, by how far from where it begins: if (at < its size) mark.
  const within = (size) => [0x41, ...signed(base), 0x6b, 0x22, 3, 0x41, ...signed(image.length), 0x49, 0x04, 0x40,
    0x20, 3, 0x41, ...signed(marks), 0x6a, 0x41, 1, ...size, 0xfc, 11, 0, 0x0b];
  // No further than the data goes: the lesser of the size and what is left.
  const left = [0x41, ...signed(image.length), 0x20, 3, 0x6b], lesser = [0x20, 2, ...left, 0x20, 2, ...left, 0x49, 0x1b];
  // (address, offset, width) -> address, and (to, from, size) as the instruction takes them.
  const mark = [1, 1, 0x7f, 0x20, 0, 0x20, 1, 0x6a, ...within([0x20, 2]), 0x20, 0, 0x0b];
  const copy = [1, 1, 0x7f, 0x20, 1, ...within(lesser), 0x20, 0, 0x20, 1, 0x20, 2, 0xfc, 10, 0, 0, 0x0b];
  for (const body of [mark, copy]) code.push([...leb(body.length), ...body]);
  const longer = (found, more) => {
    const old = new Reader(bytes, found.from), had = old.number();
    return section(found.id, [leb(had + 2), bytes.subarray(old.at, found.end), more]);
  };
  return joined([MAGIC, ...all.filter((found) => found.name !== HINTS).flatMap((found) =>
    found.id === TYPES ? longer(found, [0x60, 3, 0x7f, 0x7f, 0x7f, 1, 0x7f, 0x60, 3, 0x7f, 0x7f, 0x7f, 0])
      : found.id === FUNCTIONS ? longer(found, [...leb(takes.length), ...leb(takes.length + 1)])
        : found.id === CODE ? section(CODE, code) : [bytes.subarray(found.start, found.end)])]);
}

/// Gives that engine the memory its marks lie in, before it asks for any, and says
/// which of its data has been read whenever it is asked.
export function placeMarks(wasm, { memory }, size) {
  // (And a little more: the last byte may be the first of eight.)
  if (wasm.memory.grow(Math.ceil((size + 8) / 65536)) !== memory) throw new Error("the engine's memory is not as large as it says");
  return () => new Uint8Array(wasm.memory.buffer.slice(memory * 65536, memory * 65536 + size));
}

/// What of the engine's data may come after all the code of the first part, as the
/// stretches of the module's bytes it is in: what no opening `read` on that code (a
/// byte each, in any of the memories it was counted in), and no game ever changes.
/// The engine writes at the end of its data only, from `changed` on.
///
/// To read what is not there is no fault that stops an engine, as it is to run what
/// is not. So nothing is asked before it is in but what was counted (`OPENS` in
/// worker.js), of the worlds that were counted.
export function unread({ bytes, data }, read, changed) {
  const found = [], until = changed - CLEAR, base = data.length ? data[0].at : 0;
  for (const { at, from, size } of data) {
    for (let begins = 0; begins < size;) {
      let ends = begins, some = false;
      while (ends < size && at + ends < until && !read[at + ends - base]) some = bytes[from + ends++] !== 0 || some;
      // (Nothing but zeros are as well there.)
      if (some && ends - begins >= PIECE) found.push([from + begins, from + ends]);
      begins = ends + 1;
    }
  }
  return found;
}

// ----------------------------------------------------------------- splitting

const sha256 = (bytes) => crypto.createHash("sha256").update(bytes).digest("hex");

/// By which of the limits each stretch is wanted, one more where by none, from
/// what the worlds that were counted had run at each. What only the panels want
/// is for none of the parts that are cut. Of the functions, which a long game
/// leans on (`busy`), and from which limit on one is not to be cut
/// (`restless`): when it had run otherwise by then in one memory than in
/// another, the world being the same; and from the first on when a press on the
/// clock had run more of it than the openings do, since in the next world, or
/// at an earlier turn, it may run more of it yet. (By each limit's own turns,
/// one of eight worlds stopped at turn 8 for another civilization's eyes.)
export function sorted(told, { first, begins }) {
  const functions = first.length - 1, level = new Uint8Array(begins.length).fill(LIMITS.length);
  const busy = new Uint8Array(functions), restless = new Uint8Array(functions).fill(CUT), once = new Map();
  const presses = [], ten = STAGES - 1, unpressed = Array.from({ length: CUT }, () => new Uint8Array(begins.length));
  // By each limit a part is cut for: which functions had run a stretch that
  // the `other` had not, and, unless only `more` counts, the other way.
  const compare = (marks, other, more) => {
    for (let limit = 0; limit < CUT; limit++) {
      const { ran } = marks[limit], than = other[limit];
      for (let which = 0; which < functions; which++) {
        for (let at = first[which]; at < first[which + 1] && restless[which] > (more ? ten : limit); at++) {
          if (ran[at] !== than[at] && (ran[at] || !more)) restless[which] = more ? ten : limit;
        }
      }
    }
  };
  for (const { long, pressed, again = null, marks } of told) {
    if (long) {
      marks.at(-1).calls.forEach((calls, which) => { if (calls >= BUSY) busy[which] = 1; });
      continue;
    }
    marks.forEach(({ ran }, limit) => {
      // On the stages before the last worker.js asks only what a watched
      // opening asks by itself (`OPENS`).
      const by = pressed === "panels" ? Math.max(CUT, limit) : again === null ? Math.max(ten, limit) : limit;
      ran.forEach((yes, at) => { if (yes && level[at] > by) level[at] = by; });
    });
    if (pressed === "clock") presses.push(marks);
    else if (!pressed) unpressed.forEach((its, limit) => marks[limit].ran.forEach((yes, at) => { if (yes) its[at] = 1; }));
    if (again === null) continue;
    const other = once.get(again);
    if (other) compare(marks, other); else once.set(again, marks.slice(0, CUT).map(({ ran }) => ran));
  }
  for (const marks of presses) compare(marks, unpressed, true);
  return { level, busy, restless };
}

/// A short function goes with the first of the parts that calls it. The engine's
/// allocator takes a block off a list, and where a list is empty a function of
/// 25 bytes cuts a new one: every place that allocates may have one of its
/// own, and which is wanted when depends on all that was asked before, to the
/// length of a visitor's name. In the build of 2026-12-31 11:12 UTC such a one
/// stopped 13 of 40 openings before turn 100, two of the eight on every visit,
/// at turns 3 and 9: they stood still until the second part was in.
export function short(engine, when) {
  const { bytes, bodies, kept } = engine, part = Uint8Array.from(when);
  for (const which of kept) part[which] = 0;
  const calls = bodies.map(({ start, end }) => {
    const found = [], reader = inside(new Reader(bytes, start));
    while (reader.at < end) step(reader, (called) => { if (bodies[called].end - bodies[called].start < TINY) found.push(called); });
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

/// The functions one of the engine's calls by name.
function calledBy({ bytes, bodies, first, begins }, which) {
  const found = new Set(), reader = new Reader(bytes, begins[first[which]]);
  while (reader.at < bodies[which].end) step(reader, (called) => found.add(called));
  return found;
}

/// The address an instruction has written in it, if it is one that may: where
/// it reads or writes, or a whole number.
function addressIn(bytes, at) {
  const reader = new Reader(bytes, at), op = reader.byte();
  if (op === 0x41) return reader.number();
  if (op < 0x28 || op > 0x3e) return 0;
  if (reader.number() & 64) reader.skip();
  return reader.number();
}

/// Where in memory the engine's allocator keeps its lists of free blocks, or
/// null for an engine that has none. Giving back a block is a read and a write
/// of the first on the list for its size, so the function that does it has the
/// lists' address in it both ways, and no other.
export function listsOf(engine) {
  const { bytes, bodies, first, begins, exported } = engine, free = exported.get("civvis_free");
  if (free === undefined) return null;
  const both = new Set();
  for (const which of [free, ...calledBy(engine, free)]) {
    const read = new Set(), reader = new Reader(bytes, begins[first[which]]);
    while (reader.at < bodies[which].end) {
      const at = reader.at, op = step(reader), address = op === 0x28 || op === 0x36 ? addressIn(bytes, at) : 0;
      if (address < 1024) continue;
      if (op === 0x28) read.add(address);
      else if (read.has(address)) both.add(address);
    }
  }
  return both.size === 1 ? [...both][0] : null;
}

/// What a part has that is cut to what is wanted by a limit, a yes or no for
/// each stretch: that, all of what is called from outside, and whatever is
/// short with the first that calls it.
///
/// And what a memory unlike those that were counted may want: the allocator,
/// all of each function that ran otherwise in another memory, and, wherever a
/// block is taken off a list, what is done if that is empty. The compiler has
/// opened up the allocator in thousands of places, and each is empty at other
/// times than the next.
export function early(engine, level, restless = [], limit = 0) {
  const { bytes, bodies, kept, exported, first, begins } = engine, has = Uint8Array.from(level, (one) => one <= limit ? 1 : 0);
  const whole = (which) => has.fill(1, first[which], first[which + 1]), little = ({ start, end }) => end - start < TINY;
  const lists = listsOf(engine), theirs = new Uint8Array(begins.length), calls = [];
  bodies.forEach((body, which) => {
    if (kept.has(which) || restless[which] <= limit || (has[first[which]] && little(body))) whole(which);
    const reader = new Reader(bytes, begins[first[which]]);
    let at = first[which];
    while (reader.at < body.end) {
      const place = lists === null ? -1 : addressIn(bytes, reader.at) - (lists - SLAB);
      if (place >= 0 && place < SLAB + LISTS + SLAB) theirs[at] = 1;
      if (ends(step(reader, (called) => { if (little(bodies[called])) calls.push([at, called]); }))) at++;
    }
  });
  const allocator = new Set(["civvis_alloc", "civvis_free"].filter((name) => exported.has(name)).map((name) => exported.get(name)));
  for (const which of allocator) {
    whole(which);
    // Not what it calls when it gives up, which nothing has run.
    for (const called of calledBy(engine, which)) if (level[first[called]] < LIMITS.length) allocator.add(called);
  }
  // It begins where the lists are looked at, or right after.
  bodies.forEach((_, which) => {
    if (has[first[which]]) for (const { since, till } of gaps(engine, has, which)) if (theirs[since] || theirs[since - 1]) has.fill(1, since, till);
  });
  for (let again = true; again;) {
    again = false;
    for (const [at, called] of calls) if (has[at] && !has[first[called]]) { whole(called); again = true; }
  }
  return has;
}

/// What a function has not in a part that is cut: from where to where (`from`,
/// `to`), and which stretches that is (`since`, `till`). From a stretch that is
/// not there, everything to the end of its block is not.
function gaps({ bytes, bodies, first, begins }, has, which) {
  const found = [], { end } = bodies[which], reader = new Reader(bytes, begins[first[which]]);
  let at = first[which], depth = 0, dead = -1, from = 0, since = 0;
  const begin = () => { if (!has[at] && dead < 0) { dead = depth; from = reader.at; since = at; } };
  begin();
  while (reader.at < end) {
    const here = reader.at, op = step(reader);
    if (op === BLOCK || op === LOOP || op === IF) depth++;
    if (op === ELSE || op === END) {
      if (dead === depth) {
        found.push({ from, to: here, since, till: at + 1 });
        dead = -1;
      }
      if (op === END) depth--;
    }
    if (ends(op) && reader.at < end) { at++; begin(); }
  }
  return found;
}

/// The parts. `when[i]` says which of those with whole functions has function
/// i, from 0 (`short`). With `cuts` they come after a first one that has only
/// that much of the engine (`early`), or after one for each of them; without,
/// they are what a page of an older revision takes. `later` is what of the
/// engine's data comes after the last of its stages (`unread`): the first has zeros
/// there. `files` are the parts as they are sent.
export function halved(engine, when, cuts = [], later = []) {
  const { bytes, all, takes, types, table, memory, named, globals, kept, segments, bodies, first, data } = engine;
  // The names the parts give what they share say which engine they are parts
  // of: a part of another build's is not taken.
  const mark = sha256(bytes).slice(0, 16);
  const LINKS = `links_${mark}`, TABLE = `table_${mark}`, VARIABLE = (which) => `variable_${which}`;
  const asked = bodies.map((_, which) => kept.has(which) ? 0 : when[which]);
  const used = [...new Set([0, ...asked])].sort((a, b) => a - b), part = asked.map((one) => used.indexOf(one));

  // The functions each part calls and another has. Each has a place in the
  // table the parts share, which every part fills with its own when it starts.
  const calls = used.map(() => new Set());
  bodies.forEach(({ start, end }, which) => {
    const reader = inside(new Reader(bytes, start));
    while (reader.at < end) step(reader, (called) => { if (part[called] !== part[which]) calls[part[which]].add(called); });
  });
  const links = [...new Set(calls.flatMap((its) => [...its]))].sort((a, b) => part[a] - part[b] || a - b), place = new Map(links.map((which, at) => [which, at]));

  // What stands where a function is not. Made up to `TINY` with instructions
  // that do nothing, which pack small.
  const long = (body) => {
    while (body.length < TINY - 1) body.push(0x01);
    body.push(0x0b);
    return [...leb(body.length), ...body];
  };
  const nothing = Uint8Array.from(long([0, 0x00])), NONE = Uint8Array.of(0x00);
  // A function that is in another part: go there with what was given.
  const stub = (which, mine) => {
    if (!calls[mine].has(which)) return nothing;               // nobody here calls it
    const body = [0];
    for (let at = 0; at < takes[types[which]]; at++) body.push(0x20, ...leb(at));
    body.push(0x41, ...signed(place.get(which)), 0x11, ...leb(types[which]), 1);
    return long(body);
  };
  const code = (mine) => section(CODE, [leb(bodies.length), ...bodies.map(({ from, end }, which) =>
    part[which] === mine ? bytes.subarray(from, end) : stub(which, mine))]);
  // Entries of a table, from `at` on.
  const entries = (which, at, functions) =>
    joined([which ? [2, which] : [0], [0x41], signed(at), [0x0b], which ? [0] : [], leb(functions.length), ...functions.map(leb)]);
  const linked = (mine) => {
    const its = links.filter((which) => part[which] === mine);
    return entries(1, its.length ? place.get(its[0]) : 0, its);
  };

  const added = [], find = (id) => all.find((one) => one.id === id), rare = all.find((one) => one.name === HINTS);
  const as = (found) => bytes.subarray(found.start, found.end), longer = (found, more, note = true) => {
    const old = new Reader(bytes, found.from), had = old.number(), tail = joined(more);
    if (note) added.push([found.id, more.length, tail.length]);
    return section(found.id, [leb(had + more.length), bytes.subarray(old.at, found.end), tail]);
  };
  const theTable = [...text(TABLE), 1, 0], theVariables = globals.map((_, which) => [...text(VARIABLE(which)), 3, ...leb(which)]);
  const shared = (name, kind) => [...text("first"), ...text(name), ...kind];
  const taken = (...more) => {
    const imports = [shared(named, [2, 0, ...leb(memory)]), shared(TABLE, [1, 0x70, 0, ...leb(table)]), ...more,
      ...globals.map(([type, changes], which) => shared(VARIABLE(which), [3, type, changes]))];
    return section(IMPORTS, [leb(imports.length), ...imports]);
  };
  const noted = (mine) => {
    // Which functions' bodies it has, a bit each, and how much longer the
    // first part's lists are than the engine's.
    const where = new Uint8Array(Math.ceil(bodies.length / 8));
    part.forEach((its, which) => { if (its === mine) where[which >> 3] |= 1 << (which & 7); });
    return section(CUSTOM, [text(NOTE), where, leb(added.length), ...added.map((one) => one.flatMap(leb))]);
  };

  // The engine's data without what comes later, and that by itself.
  const lacking = (found) => {
    const out = [];
    let from = found.start;
    for (const [begins, ends] of later) {
      out.push(bytes.subarray(from, begins), new Uint8Array(ends - begins));
      from = ends;
    }
    return [...out, bytes.subarray(from, found.end)];
  };
  const brings = () => {
    if (!later.length) return [];
    let which = 0;
    return section(DATA, [leb(later.length), ...later.flatMap(([begins, ends]) => {
      while (data[which].from + data[which].size <= begins) which++;
      const { at, from } = data[which];
      return [[0, 0x41, ...signed(at + begins - from), 0x0b, ...leb(ends - begins)], bytes.subarray(begins, ends)];
    })]);
  };

  const modules = [];
  let shortened = 0;
  if (cuts.length) {
    // A part that is cut is the engine with what it lacks left out. Of its rare
    // branches it says nothing: that would be 30 KB, and it is soon over.
    const cut = (has) => section(CODE, [leb(bodies.length), ...bodies.flatMap(({ from, start, end }, which) => {
      if (!has[first[which]]) return [nothing];
      const out = gaps(engine, has, which).filter(({ from, to }) => to - from >= WORTH), body = [];
      if (!out.length) return [bytes.subarray(from, end)];
      shortened++;
      let kept_ = start;
      for (const { from: leaves, to } of out) {
        body.push(bytes.subarray(kept_, leaves), NONE);
        kept_ = to;
      }
      body.push(bytes.subarray(kept_, end));
      return [leb(lengthOf(body)), ...body];
    })]);
    modules.push([MAGIC, ...all.filter((found) => found !== rare).flatMap((found) =>
      found.id === EXPORTS ? longer(found, [theTable, ...theVariables]) : found.id === CODE ? cut(cuts[0])
        : found.id === DATA ? lacking(found) : [as(found)])]);
    // Another that is cut is the engine on what the first has: it fills the
    // table with its own functions, and leaves the memory as it is.
    for (const has of cuts.slice(1)) {
      modules.push([MAGIC, as(find(TYPES)), ...taken(), as(find(FUNCTIONS)), ...longer(find(EXPORTS), [theTable, ...theVariables], false),
        as(find(ELEMENTS)), ...cut(has), ...noted(-1)]);
      // What the first had not of the engine's data is no engine: the game goes on
      // from the one it is on, and nothing has to be compiled for it.
      if (modules.length === STAGES && later.length) modules.push([MAGIC, ...section(IMPORTS, [leb(1), shared(named, [2, 0, ...leb(memory)])]), ...brings()]);
    }
    // And so is the first of those with whole functions. It has that data as
    // well, for an engine that is made without the ones that are cut.
    modules.push([MAGIC, as(find(TYPES)), ...taken(), as(find(FUNCTIONS)), ...section(TABLES, [leb(1), [0x70, 0, ...leb(links.length)]]),
      ...longer(find(EXPORTS), [[...text(LINKS), 1, 1], theTable, ...theVariables], false), ...longer(find(ELEMENTS), [linked(0)], false),
      ...(rare ? [as(rare)] : []), ...code(0), ...brings(), ...noted(0)]);
  } else {
    // The first part is the engine with the emptied functions in place of the
    // real ones, and three of its lists longer at the end.
    modules.push([MAGIC, ...all.flatMap((found) =>
      found.id === TABLES ? longer(found, [[0x70, 0, ...leb(links.length)]])
        : found.id === EXPORTS ? longer(found, [[...text(LINKS), 1, 1], theTable, ...theVariables])
          : found.id === ELEMENTS ? longer(found, [linked(0)])
            : found.id === CODE ? code(0) : [as(found)])]);
  }

  // Each of the others brings what is missing: its own places in the shared
  // table, and its functions in the engine's, over the empty ones there.
  for (let mine = 1; mine < used.length; mine++) {
    const filled = [linked(mine)];
    for (const { at, functions } of segments) {
      for (let from = 0; from < functions.length; from++) {
        let to = from;
        while (to < functions.length && part[functions[to]] === mine) to++;
        if (to > from) filled.push(entries(0, at + from, functions.slice(from, to)));
        from = to;
      }
    }
    modules.push([MAGIC, as(find(TYPES)), ...taken(shared(LINKS, [1, 0x70, 0, ...leb(links.length)])), as(find(FUNCTIONS)),
      ...section(ELEMENTS, [leb(filled.length), ...filled]), ...(rare ? hintsOf(bytes, rare, (which) => part[which] === mine) : []),
      ...code(mine), ...noted(mine)]);
  }
  const parts = modules.map(joined), count = (its) => bodies.filter((_, which) => its(which)).length, begun = cuts.map((has) => count((which) => has[first[which]]));
  if (later.length) begun.splice(STAGES, 0, 0);
  return {
    modules, parts, files: cuts.length ? sent(bytes, modules, parts) : parts, used, links: links.length, shortened,
    functions: [...begun, ...used.map((_, mine) => count((which) => part[which] === mine))],
  };
}

/// What the engine says of its rare branches (tools/engine_hints.mjs), of a
/// later part's functions only. One keeps the engine's own section: what it
/// says of a function that is empty there is read by nobody.
function hintsOf(bytes, found, has) {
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
  return mine.length ? section(CUSTOM, [text(HINTS), leb(mine.length), ...mine]) : [];
}

/// The parts as they are sent: the first as it is, and each of the others as
/// the difference from the ones before it, laid end to end. What they have of
/// the engine's own bytes says where to find it there, so nothing is searched
/// for: `make` (beta/engine_delta.mjs), which has to, left 0.7 MB more to send.
function sent(bytes, modules, parts) {
  let known = [], held = new Uint8Array(0);
  return modules.map((module, mine) => {
    const file = mine ? difference(bytes, module, known, held) : parts[0];
    known = knownWith(bytes, module, known, held.length);
    held = joined([held, parts[mine]]);
    return file;
  });
}

/// Several files in one, each of use as soon as it is in: in front how many
/// there are, and of how many bytes (`stagesOf` in worker.js).
export function staged(files) {
  const front = Buffer.alloc(STAGED.length + 1 + 4 * files.length, STAGED);
  front[STAGED.length] = files.length;
  files.forEach(({ length }, at) => front.writeUInt32LE(length, STAGED.length + 1 + 4 * at));
  return joined([front, ...files]);
}

/// What is `known` of the engine's bytes (`eachOf`) once a module that begins
/// at `held` is there too. What it has is copied from it, and not from one
/// before it that has that as well: what lies together in the next lies together
/// in the last, and takes fewer steps to say (110 KB of the parts, 2026-12-31).
function knownWith(bytes, module, known, held) {
  const fresh = [], before = [];
  for (const piece of module) {
    const from = piece.byteOffset - bytes.byteOffset;
    if (piece.buffer === bytes.buffer && piece.length) fresh.push([from, from + piece.length, held]);
    held += piece.length;
  }
  fresh.sort((a, b) => a[0] - b[0]);
  for (const [from, to, at] of known) {
    eachOf(fresh, from, to - from, (begins, size, there) => { if (there < 0) before.push([begins, begins + size, at + begins - from]); });
  }
  return [...before, ...fresh].sort((a, b) => a[0] - b[0]);
}

/// For a browser that holds an older engine: the parts that are cut, and the
/// engine on what the first has, all of it in one, and from an older engine
/// what makes each of it and of those before. `stretches` is what the publisher
/// left of the cuts (`STRETCHES`), and `lies` says where the new engine's bytes
/// lie in the old (`stretches` in engine_delta.mjs), so nothing is searched for
/// here either: with `make` the two there were then were an eighth larger
/// (2026-12-31).
export function comesBack(engine, stretches, pieces = []) {
  const { bytes, begins } = engine, cuts = [];
  for (let from = 0; from < stretches.length; from += begins.length) cuts.push(stretches.subarray(from, from + begins.length));
  const later = Array.from({ length: pieces.length / 2 }, (_, which) => [...pieces.slice(2 * which, 2 * which + 2)]);
  const { modules, parts } = halved(engine, engine.bodies.map(() => 0), cuts, later);
  // How far a watched opening goes on them: a page that has one cut knows that
  // of the second limit (`publish`).
  const turns = LIMITS.slice(CUT - cuts.length, CUT);
  if (later.length) turns.splice(STAGES, 0, LIMITS[STAGES - 1]);
  return { parts, turns, stages: cuts.length === CUT ? STAGES + (later.length ? 1 : 0) : 1, from: (old, lies) => {
    let known = [], held = old;
    return modules.map((module, mine) => {
      const made = difference(bytes, module, known, held, { old, lies });
      known = knownWith(bytes, module, known, held.length);
      held = joined([held, parts[mine]]);
      return made;
    });
  } };
}

/// The engine's bytes from `from` on, in turn those that are `known` and those
/// that are not: where they begin, how many, and where they are held (or -1).
function eachOf(known, from, size, take) {
  let low = 0, high = known.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (known[middle][1] <= from) low = middle + 1; else high = middle;
  }
  for (const end = from + size; from < end; low++) {
    const [begins, stops, at] = known[low] ?? [end, end, -1];
    if (begins > from) take(from, Math.min(begins, end) - from, -1);
    const start = Math.max(begins, from), stop = Math.min(stops, end);
    if (stop > start) take(start, stop - start, at + start - begins);
    from = Math.max(from, Math.min(begins, end), stop);
  }
}

/// A module as the difference from the `held` bytes that are there before it:
/// what is `known` of the engine's is copied as it is, and what is not may lie
/// nearly so in an older engine, which those bytes then begin with. What is not
/// the engine's (what stands where a function is not, most of all) is copied
/// where the same lies on either side of such a stretch.
function difference(bytes, module, known, held, { old = null, lies = [] } = {}) {
  const ctrl = new Bytes(1 << 16), runs = new Bytes(1 << 10), data = new Bytes(16), extra = new Bytes(1 << 16);
  let steps = 0, given = 0, from = 0, length = 0, end = 0, zeros = 0, changed = 0;
  const step_ = () => {
    ctrl.varint(given);
    ctrl.varint(length);
    ctrl.varint(from < end ? (end - from) * 2 - 1 : (from - end) * 2);
    end = from + length;
    given = length = 0;
    from = end;
    steps++;
  };
  const give = (piece) => {
    if (length && from + length + piece.length <= held.length && piece.every((byte, along) => byte === held[from + length + along])) {
      length += piece.length;
      return alike(piece.length);
    }
    if (length) step_();
    extra.append(piece);
    given += piece.length;
  };
  const alike = (count) => {
    if (changed) { runs.varint(zeros); runs.varint(changed); zeros = changed = 0; }
    zeros += count;
  };
  const goesOn = (at) => length && at === from + length;
  const copy = (its, size, at, exact) => {
    if (!goesOn(at)) {
      if (at < 0 || size < WORTH) return give(bytes.subarray(its, its + size));
      if (length) step_();
      from = at;
      while (given && from && extra.bytes[extra.length - 1] === held[from - 1]) {
        extra.length--;
        given--;
        from--;
        length++;
        alike(1);
      }
    }
    length += size;
    if (exact) return alike(size);
    for (let along = 0; along < size; along++) {
      const other = (bytes[its + along] - old[at + along]) & 255;
      if (other) { changed++; data.push(other); } else alike(1);
    }
  };
  for (const piece of module) {
    if (piece.buffer !== bytes.buffer) { give(piece); continue; }
    eachOf(known, piece.byteOffset - bytes.byteOffset, piece.length, (its, size, at) => {
      if (at >= 0 || !old) copy(its, size, at, true);
      else eachOf(lies, its, size, (mine, count, where) => copy(mine, count, where, false));
    });
  }
  if (given || length) step_();
  if (zeros || changed) { runs.varint(zeros); runs.varint(changed); }
  return written(lengthOf(module), held.length, steps, [ctrl.done(), runs.done(), data.done(), extra.done(), new Uint8Array(0)]);
}

/// The parts, running as one engine: from the second on, where that is one by
/// itself. `parts` are compiled or not.
export async function together(...parts) {
  let engine = {};
  for (const part of parts) {
    const made = await WebAssembly.instantiate(part, { first: engine }), { exports } = made.instance ?? made;
    if (exports.civvis_request) engine = exports;
  }
  return engine;
}

/// `wholeEngine` of a lane's own worker.js, or null where it has none.
/// How many parts it names says of which revision it is: two (2026-12-25),
/// one and the others (2026-12-31), or none by itself, the parts as sent. And
/// whether it knows of stages, of data that comes with the last of them, and of
/// what is not asked before that is in (`AFTERWARDS`).
export function workersWhole(source) {
  if (!/\bfunction wholeEngine\(/.test(source)) return null;
  const self = { postMessage() {}, addEventListener() {} };
  const context = vm.createContext({ self, performance, setTimeout, clearTimeout, TextEncoder, TextDecoder, URL, console, WebAssembly });
  vm.runInContext(source, context, { filename: "worker.js" });
  if (typeof context.wholeEngine !== "function") return null;
  return Object.assign(context.wholeEngine, { stages: typeof context.stagesOf === "function",
    data: typeof context.dataIn === "function", waits: source.includes("const AFTERWARDS = ") });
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
/// page has it that drew its map from a file, and does not ask for it. `ahead`
/// is what a page asks with every turn to be told where the units go next
/// (`aheadOf`).
export function watched(ask, turns, sight = "", drawn = null, seen = () => {}, ahead = "") {
  let state = drawn ?? ask("GET", "/state?painted=&viewer=h&think=0&planet=1"), thought = state.ai_reasoning?.cursor ?? 0;
  ask("GET", "/live-pause");
  ask("POST", "/spectator-status", { paused: false });
  seen(state.turn);
  while (!state.finished && state.turn < turns) {
    const have = `${state.seed}:${state.turn}:0:${state.frame_sequence}`;
    const next = ask("GET", `/state?have=${have}${drawn ? "" : `&think=${thought}`}${state === drawn ? "" : sight}${ahead}`);
    if (next.turn === state.turn && next.frame_sequence === state.frame_sequence && !next.finished) {
      throw new Error("the world did not advance");
    }
    thought = next.ai_reasoning?.cursor ?? thought;
    state = next;
    seen(state.turn);
  }
  return state.turn;
}

/// What a page asks with every turn it watches for the units' next one
/// (`UNIT_FUTURE_TURNS` in web/assets/app.js, one turn unless the visitor chose
/// another): the engine plays that far ahead on a copy of the world, so the first
/// answer has run what the turn after it will. Nothing for a page of a revision
/// that does not ask, and its shim says which that is.
const aheadOf = (shim) => shim.includes("&paths=") ? "&paths=1" : "";

/// Said of a lane's page whose thread keeps the gene program back until the first
/// part is all in (worker.js, `AFTERWARDS`), which its shim.js does not say.
export const WAITS = "// The gene program waits for the whole of the first part.";

/// The worlds a first visit opens on, from a lane's own shim.js: each is asked
/// what its page asks, in that order (seen of the seven pages, 2026-12-25, and
/// of the front page again on 2026-12-31), and `turns` is how far it is watched.
export function openingsOf(shim) {
  const found = /const OPENING_BANK\s*=\s*(\{.*\});$/m.exec(shim);
  if (!found) return [];
  const bank = JSON.parse(found[1]), worlds = [], ahead = aheadOf(shim);
  const reads = ["/machine-metrics", "/gene-program", `/state?painted=&viewer=h&think=0${ahead}&planet=1`, "/rules"];
  // The marks of a map that is drawn from its file are asked for by themselves
  // (`askOpening`). A shim of 2026-12-31 had the next turn played for them too.
  const marks = shim.includes("withoutPaths") ? "" : ahead;
  const pace = { ...bank.settings, state: false }, late = shim.includes(WAITS) ? ["GET", "/gene-program"] : null;
  for (const seed of Object.keys(bank.seeds)) {
    // The map is drawn from its file, so the page asks for its tile marks and
    // goes on from there, as the file has the world: neither the whole of it
    // nor the rules.
    worlds.push({ page: "", ahead, again: +seed, seed: +seed, turns: WATCHED_TURNS, late, play(ask) {
      ask("GET", "/runtime");
      ask("POST", "/pace", pace);
      ask("GET", "/machine-metrics");
      if (!late) ask("GET", "/gene-program");
      ask("GET", `/state?painted=&viewer=h&think=0${marks}&planet=1&baked=${seed}:1:0:0`);
      return { seed: +seed, turn: 1, frame_sequence: 0 };
    } });
  }
  // A page whose file did not come asks for all of it. One world tells what
  // that takes.
  for (const seed of Object.keys(bank.seeds).slice(0, 1)) {
    worlds.push({ page: "", ahead, whole: true, seed: +seed, turns: WATCHED_TURNS, play(ask) {
      ask("GET", "/runtime");
      ask("POST", "/pace", pace);
      for (const read of reads) ask("GET", read);
    } });
  }
  for (const [page, world] of Object.entries(bank.modes ?? {})) {
    const made = JSON.parse(world.preset), seen = Number.isSafeInteger(world.view);
    for (const seed of Object.keys(world.seeds)) {
      worlds.push({ page, ahead, seed: +seed, turns: made.spectate === true ? WATCHED_TURNS : 0, play(ask) {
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

/// What a visitor presses first in a world that is watched, as the page asks it
/// (`setPace` in web/assets/app.js, `setViewPlayer` in app_setup.js): the clock,
/// and through whose eyes. The answer is the whole world, as it is then.
const CLOCK = [["POST", "/pace", { paused: true }], ["POST", "/pace", { paused: false }], ["POST", "/pace", { ms: 500 }], ["POST", "/pace", { ms: 0 }],
  ["POST", "/pace", { always_play_on: true }]];
const EYES = [["POST", "/view", { player: 1 }], ["GET", "/state?planet=1"]], EVERYONES = [["POST", "/view", { player: null }]];
/// And what else may be pressed or pointed at (app.js, app_standings.js).
const PANELS = [["GET", "/live-pause"], ["GET", "/runtime"], ["GET", "/machine-metrics"],
  ["GET", "/stat-sources?player=0"], ["GET", "/stat-sources?player=1&city=0"], ["GET", "/reasoning?think=0"],
  ["GET", "/map-search-buildings"], ["GET", "/policy-effects"], ["GET", "/pedia"], ["GET", "/rules"], ["GET", "/state?planet=1"]];
/// What is asked at a turn of a world where they are pressed all along: two
/// turns of every six are watched through one civilization's eyes.
const pressedAt = (pressed, turn) => pressed === "panels" ? (turn % 6 === 3 ? PANELS : [])
  : turn % 6 === 3 ? [...CLOCK, ...EYES] : turn % 6 === 5 ? EVERYONES : [];

/// The openings, the front page's in three memories and with the clock pressed,
/// some of them with everything else pressed, and the world
/// tools/engine_hints.mjs counts.
const worldsOf = (shim) => [...openingsOf(shim).flatMap((world) => world.again === undefined ? [world]
  : [world, { ...world, stirred: 1, turns: LIMITS[CUT - 1] }, { ...world, stirred: 2, turns: LIMITS[CUT - 1] }, { ...world, again: undefined, stirred: 1, pressed: "clock" }]),
  ...openingsOf(shim).filter((world) => world.again !== undefined).slice(0, 3).map((world) => ({ ...world, again: undefined, stirred: 1, pressed: "panels" })), { long: true, ahead: aheadOf(shim), seed: LONG.seed, turns: LONG.turns, play(ask) {
  ask("POST", "/new", { seed: LONG.seed, num_players: 6, num_city_states: 9, width: 74, height: 46, map_script: "continents",
    map_topology: "planet", game_speed: "online", max_turns: 250, spectate: true, paused: false, force: true });
  ask("POST", "/pace", { ms: 0, paused: false });
} }];

/// Plays one world on an engine of its own: `modules` is the engine or its
/// parts, `first` the engine's where it takes notes (`placeNotes`), and `most`
/// a turn to stop at. `marks` is how it stood at each of the limits: what it
/// had answered, and what it had run. With the engine's `data` (`dataOf`), from
/// which address on the world has changed it; and with where it is `marked` what
/// was read of it (`placeMarks`). Where the first part is `staged`, not all in,
/// what is asked after that is not; its answer is `after`.
async function playedOne({ seed, play, turns = 0, long, ahead, again = null, stirred = 0, pressed, late = null }, { modules, first = null, most = Infinity, data = null, marked = null, staged: waits = false }) {
  const wasm = await together(...modules), read = marked && placeMarks(wasm, ...marked), notes = first ? placeNotes(wasm, first) : null, heard = crypto.createHash("sha256"), after = crypto.createHash("sha256"), plain = asking(wasm, seed, heard), marks = [];
  // Before every request the engine is asked for room that is never given
  // back, more or less of it: no two visitors' memories are alike.
  let random = (seed + stirred * 7919) % 65521;
  const stir = () => {
    random = (random * 75 + 74) % 65537;
    wasm.civvis_alloc(1 + random % 2048);
  };
  const ask = !stirred ? plain : (...asked) => { stir(); return plain(...asked); };
  for (let blocks = stirred ? 20 : 0; blocks; blocks--) stir();
  const mark = () => marks.push({ heard: heard.copy().digest("hex"), ...(notes && !long ? { ran: notes().ran } : {}) });
  const drawn = play(ask);
  let turn = 0;
  if (turns) {
    turn = watched(ask, Math.min(turns, most), "&sight=tiles", drawn, (now) => {
      for (const asked of pressed ? pressedAt(pressed, now) : []) {
        // That there is no such city yet is an answer too.
        try { ask(...asked); } catch (error) { if (error instanceof WebAssembly.RuntimeError) throw error; }
      }
      while (marks.length < LIMITS.length && now >= LIMITS[marks.length]) mark();
      // It is asked when the first part is all in, which is after these turns.
      if (late && !waits && now >= LIMITS[STAGES - 2]) {
        asking(wasm, seed, after)(...late);
        late = null;
      }
    }, ahead);
  }
  while (marks.length < LIMITS.length) mark();
  if (notes && long) marks.at(-1).calls = notes().calls;
  const told = { turn, long, pressed, again, marks, heard: heard.digest("hex"), ...(!waits && { after: after.digest("hex") }) };
  if (read) told.read = read();
  if (data) {
    const now = new Uint8Array(wasm.memory.buffer, data.base, data.image.length), at = data.image.findIndex((byte, place) => byte !== now[place]);
    told.changed = data.base + (at < 0 ? data.image.length : at);
  }
  return told;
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
// engine. Keep a digit for each stretch, by which limit it is wanted, and two
// for each function, if a long game leans on it and if it goes by the memory,
// and where the data lies that comes later, beside the cached engine.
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

function readCounts(file, { first, begins }) {
  if (!file) return null;
  try {
    const data = fs.readFileSync(file, "utf8"), all = data.slice(64), functions = first.length - 1;
    if (data.slice(0, 64) !== sha256(path.basename(file) + all)) return null;
    const digits = all.slice(0, begins.length + 2 * functions), places = all.slice(digits.length), later = places ? JSON.parse(places) : [], [level, busy, restless] = [[0, begins.length], [begins.length, functions], [begins.length + functions, functions]]
      .map(([from, count]) => Uint8Array.from(digits.slice(from, from + count), Number));
    if (digits.length !== begins.length + 2 * functions || /\D/.test(digits)
        || level.some((one) => one > LIMITS.length) || busy.some((one) => one > 1) || restless.some((one) => one > CUT)) return null;
    return { level, busy, restless, later };
  } catch { return null; }
}

function keepCounts(file, { level, busy, restless, later }, say) {
  const tmp = `${file}.${crypto.randomUUID()}`, digits = level.join("") + busy.join("") + restless.join("") + (later.length ? JSON.stringify(later) : "");
  try {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(tmp, sha256(path.basename(file) + digits) + digits);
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
  // What its page asks, and when.
  const asks = whole.waits ? `${shim}\n${WAITS}\n` : shim, played = worlds ?? worldsOf(asks);
  const play = async (jobs) => {
    if (!worlds) return sideBySide(asks, jobs);
    const told = [];
    for (const job of jobs) told.push(await playedOne(worlds[job.at], job));
    return told;
  };
  if (!worlds && played.length < 2) throw new Error("the lane has no opening worlds to count");

  const file = worlds ? null : openingCounts(cache, bytes, asks + (whole.data ? "data" : "")), kept = readCounts(file, engine), examples = [0, played.length - 1];
  let wanted = kept, expected, without = [];
  if (kept) {
    say("   reusing opening counts, replaying the checks against the whole engine");
  } else {
    // The longest first, so that no thread is left with it at the end.
    const modules = [await WebAssembly.compile(noting(engine))];
    const order = played.map((_, at) => at).sort((a, b) => (played[b].turns ?? 0) - (played[a].turns ?? 0) || a - b);
    const data = dataOf(engine), told = await play(order.map((at) => ({ at, modules, first: engine.first, data })));
    wanted = { ...sorted(told, engine), later: [] };
    expected = examples.map((at) => told[order.indexOf(at)]);
    // What they read on all of the first part's code, in each of the memories.
    const marks = whole.stages && whole.data ? marking(engine) : null, reads = order.filter((at) => Number.isSafeInteger(played[at].again));
    if (marks && reads.length) {
      const on = [await WebAssembly.compile(marks)], read = new Uint8Array(data.image.length);
      for (const one of await play(reads.map((at) => ({ at, modules: on, marked: [{ memory: engine.memory }, read.length], most: LIMITS[STAGES - 1], staged: true })))) {
        one.read.forEach((yes, at) => { if (yes) read[at] = 1; });
      }
      wanted.later = unread(engine, read, Math.min(...told.map((one) => one.changed)));
      if (wanted.later.length) without = reads.map((at) => ({ at, heard: told[order.indexOf(at)].marks[STAGES - 1].heard }));
    }
  }

  // How many parts the thread's `wholeEngine` names tells the page's revision:
  // two, one and the others, or none by itself. Which part of those with whole
  // functions has what is wanted by each limit, and by none:
  // And one that knows of no fifth part has one that is cut, to the second of
  // the limits. One that takes the first in stages has a function for that.
  const { level, busy, restless, later } = wanted, revision = whole.length || (whole.stages ? 4 : shim.includes("table.fifth") ? 0 : 3);
  const has = [[0, 0, 0, 0, 0, 1, 2], [0, 0, 0, 0, 1, 1, 2], [0, 0, 0, 0, 0, 0, 1], [0, 0, 0, 0, 0, 1, 2], [0, 0, 0, 0, 0, 1, 2]][revision];
  const when = short(engine, engine.bodies.map((_, which) => busy[which] ? 0 : has[level[engine.first[which]]]));
  const cuts = [[2, 3], [], [], [3], [0, 1, 2, 3]][revision].map((limit) => early(engine, level, restless, limit));
  const { parts, files: apart, functions, shortened, links } = halved(engine, when, cuts, later);
  const stages = revision === 4 ? STAGES + (later.length ? 1 : 0) : 1, files = stages > 1 ? [staged(apart.slice(0, stages)), ...apart.slice(stages)] : apart;
  if (cuts.length && listsOf(engine) === null) say("   ::warning::the allocator's lists were not found in the engine (crates/civvis-runtime/src/pools.rs); an opening may wait for its second part");
  if (parts.length < 2 || !parts.every((part) => WebAssembly.validate(part))) throw new Error("a part of the engine is not a valid module");
  if (Buffer.compare(whole(...files), bytes) !== 0) throw new Error("worker.js does not make the engine of its parts");
  // The first world on the first part alone, as far as a visit plays it there,
  // and on each more part to where that one is for; the last on all of them.
  // A fresh count has already played these on the whole engine. When reusing
  // counts, play the two originals alongside the checks.
  const modules = await Promise.all(parts.map((part) => WebAssembly.compile(part)));
  const goes = [[2, 3, 4, 5], [3, 5], [5], [3, 4, 5], [0, 1, 2, 3, 4, 5]][revision];
  if (later.length) goes.splice(STAGES, 0, STAGES - 1);
  goes.length = Math.min(goes.length, parts.length - 1);
  const again = [...goes.map((limit, at) => ({ at: examples[0], modules: modules.slice(0, at + 1), most: LIMITS[limit], staged: at + 1 < stages })), { at: examples[1], modules }];
  if (kept) {
    const one = [await WebAssembly.compile(bytes)];
    again.push(...examples.map((at) => ({ at, modules: one })));
  }
  // And each that read the engine's data again without what it did not read. (To
  // miss some of it stops nothing.) With counts that are reused this was done.
  const missing = await play(without.map(({ at }) => ({ at, modules: modules.slice(0, STAGES), most: LIMITS[STAGES - 1], staged: true })));
  missing.forEach(({ marks }, which) => {
    const { at, heard } = without[which];
    if (marks[STAGES - 1].heard !== heard) throw new Error(`the world of seed ${played[at].seed} is another without the data that comes later`);
  });
  const answers = await play(again);
  expected ??= answers.slice(again.length - examples.length);
  [...goes, null].forEach((limit, which) => {
    const { at } = again[which], { heard, after, turn } = answers[which], told = expected[examples.indexOf(at)];
    if (heard !== (limit === null ? told.heard : told.marks[limit].heard) || (after && turn >= LIMITS[STAGES - 2] && after !== told.after)) {
      throw new Error(`the world of seed ${played[at].seed} is another on the engine's parts (turn ${turn})`);
    }
  });

  if (file && !kept) keepCounts(file, wanted, say);
  fs.mkdirSync(folder, { recursive: true });
  const table = {};
  files.forEach((part, at) => {
    // By their own bytes: a page that has the first part when the site moves
    // on to the next build can still be sent the others. Cloudflare Pages goes
    // on answering an address a deployment has dropped (beta/_worker.js,
    // `ENGINE`), where the same name would hold the next build's part. None of
    // them is a module as it lies there, and by this ending Cloudflare's edge
    // keeps them, as it does not a `.wasm` (beta/_worker.js, `PRECOMPRESSED`).
    const version = sha256(part), file = `${version.slice(0, 16)}.bin`;
    fs.writeFileSync(path.join(folder, file), part);
    table[PARTS[at]] = `${FOLDER}/${file}?v=${version}`;
  });
  if (cuts.length && shim.includes(STARTS)) {
    fs.writeFileSync(path.join(folder, STRETCHES), Buffer.concat(cuts));
    if (later.length) fs.writeFileSync(path.join(folder, LATER), Uint32Array.from(later.flat()));
  }
  table.bytes = files.map((part) => part.length);
  if (stages > 1) table.bytes[0] = apart.slice(0, stages).map((stage) => stage.length);
  // How far a watched opening goes on the parts up to each but the last.
  if (whole.length < 2) table.turns = goes.map((limit) => LIMITS[limit]);
  // And how many are soon over, if the thread asks (`inHalves`).
  if (cuts.length > 1) {
    table.cut = cuts.length + (later.length ? 1 : 0);
    // How long the engine itself is, which may come in place of the later ones.
    table.whole = bytes.length;
  }
  fs.writeFileSync(shimPath, shim.replace(PLACEHOLDER, () => `const ENGINE_HALVES = ${JSON.stringify(table)};`));
  const number = (value) => value.toLocaleString("en-US");
  say(`   ${played.length} worlds ${kept ? "from cached counts" : "counted"}: `
    + apart.map((part, at) => `${functions[at] ? `${number(functions[at])} functions` : "data"} ${PARTS[Math.max(0, at + 1 - stages)]} (${number(part.length)} bytes)`).join(", ")
    + `, ${number(links)} called across${shortened ? `, ${number(shortened)} shortened` : ""}`
    + (later.length ? `, ${number(later.reduce((sum, [from, to]) => sum + to - from, 0))} bytes of data later, in ${number(later.length)} pieces` : ""));
  return { table, functions, shortened, links };
}

if (isMainThread && process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [lane, cache] = process.argv.slice(2);
  if (!lane) { console.error("usage: engine_halves.mjs LANE [ENGINE_CACHE]"); process.exit(2); }
  const began = Date.now();
  publish(lane, { cache, say: (line) => console.log(line) })
    .then((made) => { if (made) console.log(`   in ${((Date.now() - began) / 1000).toFixed(0)} s`); })
    .catch((error) => { console.error(`   ${error.stack || error}`); process.exit(1); });
}
