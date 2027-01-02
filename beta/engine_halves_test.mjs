// The engine in parts, checked in node on an engine made by hand
// (`engine_halves_test.py` runs this; `beta/engine_halves.mjs` has what the
// parts are). worker.js is run as it ships, in a world of its own whose
// `fetch` sends what a check says, when it says.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import vm from "node:vm";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";
import * as differences from "./engine_delta.mjs";
import { STARTS, make, stretches } from "./engine_delta.mjs";
import * as tool from "./engine_halves.mjs";
import { Reader, counting, hinted, hints, leb, sections, text } from "../tools/engine_hints.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const WORKER = fs.readFileSync(path.join(HERE, "worker.js"), "utf8");
const sha256 = (bytes) => crypto.createHash("sha256").update(bytes).digest("hex");

// ------------------------------------------------------ an engine made by hand
//
// It counts what it is asked at 512 and answers `{"k":"C","n":<its last digit>}`,
// or `"R"` to a request longer than 100 bytes, by way of functions that
// nothing else calls: one called by its name, and one through the table. What
// leads there is long enough to be worth leaving out. A request that is stopped
// on that way has been counted, and has left the stack's variable where it was.

const LONG = "x".repeat(80);
const I32 = 0x7f, section = (id, ...body) => [id, ...leb(body.flat(Infinity).length), ...body.flat(Infinity)];
const list = (...items) => [leb(items.length), ...items];
const COUNT = [0x41, 0x80, 0x04], STACK = [0x23, 0], ANSWER = [0x41, 0x80, 0x10];
const FUNCTIONS = {
  alloc: [1, [0x41, 0x80, 0x08]],
  free: [3, []],
  request: [2, [
    ...COUNT, ...COUNT, 0x28, 2, 0, 0x41, 1, 0x6a, 0x36, 2, 0,         // one more
    ...STACK, 0x41, 16, 0x6b, 0x24, 0,                                 // room on the stack
    0x20, 1, 0x41, 0xe4, 0x00, 0x4a, 0x04, I32,                        // longer than 100?
    ...Array(tool.WORTH).fill(1), 0x41, 0xd2, 0x00, 0x10, 4, 0x05,     // rare('R')
    0x41, 0xc3, 0x00, 0x10, 3, 0x0b,                                   // : common('C')
    ...STACK, 0x41, 16, 0x6a, 0x24, 0]],                               // and back
  common: [1, [
    ...ANSWER, 0x20, 0, 0x3a, 0, 10, ...ANSWER, 0x41, 48, ...COUNT, 0x28, 2, 0, 0x41, 10, 0x70, 0x6a, 0x3a, 0, 17, ...ANSWER]],
  rare: [1, [0x20, 0, 0x41, 1, 0x11, 1, 0]],                           // through the table's place 1
  rarer: [1, [0x20, 0, 0x45, 0x04, 0x40, 0x00, 0x0b, 0x20, 0, 0x10, 3]],  // back to common
  panic: [4, [0x41, 0x80, 0x18]],
  unused: [0, []],
};
const engineWith = (functions, ...data) => Uint8Array.from([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0,
  section(1, list([0x60, 0, 0], [0x60, 1, I32, 1, I32], [0x60, 2, I32, I32, 1, I32], [0x60, 2, I32, I32, 0], [0x60, 0, 1, I32])),
  section(3, list(...Object.values(functions).map(([type]) => type))),
  section(4, list([0x70, 0, 4])),
  section(5, list([0, 1])),
  section(6, list([I32, 1, 0x41, 0x80, 0x80, 0x02, 0x0b], [I32, 0, 0x41, 7, 0x0b])),
  section(7, list([text("memory"), 2, 0], [text("civvis_alloc"), 0, 0], [text("civvis_free"), 0, 1],
    [text("civvis_request"), 0, 2], [text("civvis_last_panic"), 0, 6])),
  section(9, list([0, 0x41, 1, 0x0b, list(5, 3, 7)])),
  section(10, list(...Object.values(functions).map(([, does]) => { const body = [0, ...does, 0x0b]; return [leb(body.length), body]; }))),
  section(11, list(...(data.length ? data : [[[0x80, 0x10], TEMPLATE]]).map(([at, held]) => [0, 0x41, at, 0x0b, list(...held)]))),
].flat(Infinity));
const TEMPLATE = Buffer.from("\x0f\0\0\0{\"k\":\"?\",\"n\":0}");
const ENGINE = engineWith(FUNCTIONS);
assert.ok(WebAssembly.validate(ENGINE));

const asked = (extra = "") => ({ method: "GET", path: "/n", body: extra, seed: 1 });
const ask = (wasm, extra) => tool.asking(wasm, 1)("GET", "/n", extra ? { extra } : null);
const alone = async (bytes, imports = {}) => (await WebAssembly.instantiate(bytes, imports)).instance.exports;

// ------------------------------------------------------------- what is counted

const engine = tool.engineOf(ENGINE);
const plain = await alone(ENGINE);
const noted = await alone(tool.noting(engine)), notes = tool.placeNotes(noted, engine.first);
assert.equal(noted.memory.buffer.byteLength, plain.memory.buffer.byteLength, "counting must leave the game's heap where it was");
assert.deepEqual([ask(noted), ask(noted)], [{ k: "C", n: 1 }, { k: "C", n: 2 }], "an engine that takes notes answers as it did");
const wanted = notes(), of = (which, { ran }) => [...ran.subarray(engine.first[which], engine.first[which + 1])];
assert.deepEqual([...wanted.calls], [2, 2, 2, 2, 0, 0, 0, 0], "each call of a function is counted, and of no other");
// The request's four straight stretches: to the question, either answer, and on.
assert.deepEqual([of(2, wanted), of(3, wanted), of(5, wanted)], [[1, 0, 1, 1], [1], [0, 0, 0]], "and what was run of it");
ask(noted, LONG);
assert.deepEqual([...notes().calls], [3, 3, 3, 3, 1, 1, 0, 0]);
assert.deepEqual([of(2, notes()), of(5, notes())], [[1, 1, 1, 1], [1, 0, 1]]);
assert.equal(noted.memory.grow(1), plain.memory.grow(1), "allocations must start on the same page during profiling and play");
assert.deepEqual([...notes().calls], [3, 3, 3, 3, 1, 1, 0, 0], "growing the heap keeps the notes");
assert.deepEqual([[...wanted.calls], of(2, wanted)], [[2, 2, 2, 2, 0, 0, 0, 0], [1, 0, 1, 1]], "an earlier snapshot stays unchanged");

// More functions than one byte of a number tells apart. This engine's single
// memory cannot grow, and separate instances have separate notes.
{
  const ids = Array.from({ length: 130 }, (_, i) => i);
  const many = tool.engineOf(Uint8Array.from([...ENGINE.subarray(0, 8),
    section(1, list([0x60, 0, 0])),
    section(3, list(...ids.map(() => 0))),
    section(4, list([0x70, 0, 0])),
    section(5, list([1, 1, 1])),
    section(6, list([I32, 1, 0x41, 0, 0x0b])),
    section(7, list([text("memory"), 2, 0], ...ids.map((i) => [text("f" + i), 0, leb(i)]))),
    section(9, list()),
    section(10, list(...ids.map(() => [2, 0, 0x0b]))),
  ].flat(Infinity)));
  const bytes = tool.noting(many), a = await alone(bytes), b = await alone(bytes);
  const readA = tool.placeNotes(a, many.first), readB = tool.placeNotes(b, many.first);
  const called = [63, 64, 0, 64, 127, 128, 129];
  for (const i of called) a["f" + i]();
  assert.deepEqual([...readA().calls], ids.map((i) => called.filter((one) => one === i).length));
  assert.deepEqual([...readA().ran], ids.map((i) => called.includes(i) ? 1 : 0));
  assert.deepEqual([...readB().calls, ...readB().ran], ids.flatMap(() => [0, 0]));
}

// By which of the limits a stretch is wanted: on the stages before the last by
// the front page's worlds only, on what comes then by any, and for a panel by
// none that a part is cut for. A long game says only what it calls all the time, the same
// world in two memories which functions go by the memory, and a press on the
// clock which it runs more of than the openings.
{
  const { STAGES, CUT, LIMITS } = tool, none = LIMITS.length, at = { first: [0, 2, 4, 6], begins: Array(6) };
  assert.deepEqual([STAGES, CUT, none], [3, 4, 6]);
  // What a world had run by each limit: `since[i]` is from which one on the stretch is.
  const world = (since, more = {}) => ({ again: 1, marks: LIMITS.map((_, limit) => ({ ran: Uint8Array.from(since, (from) => from <= limit ? 1 : 0) })), ...more }), no = none;
  const { level, busy, restless } = tool.sorted([
    world([0, 1, 2, 3, 4, no], { again: 5 }), world([no, 0, no, no, no, no], { again: 6 }),
    world([no, no, 0, 0, no, no], { again: null }), world([no, no, no, no, 0, no], { pressed: "panels" }),
    { again: null, long: true, marks: [...LIMITS.slice(1).map(() => ({})), { calls: Uint32Array.of(tool.BUSY - 1, tool.BUSY, 0) }] },
  ], at);
  assert.deepEqual([[...level], [...busy], [...restless]], [[0, 0, 2, 2, 4, 6], [0, 1, 0], [4, 4, 4]]);
  const twice = tool.sorted([world([0, no, 0, 1, 0, no], { again: 7 }), world([0, 0, 0, 0, 0, 0], { again: 8 }), world([0, no, 0, 2, 3, no], { again: 7 })], at);
  assert.deepEqual([...twice.restless], [4, 1, 0], "by the limits a part is cut for, and the same world only");
  // What the clock runs is asked of no stage but the last.
  const pressed = tool.sorted([world([0, 0, 0, no, 1, no], { again: undefined, pressed: "clock" }), world([0, 0, 1, no, no, no], { again: null })], at);
  assert.deepEqual([[...pressed.level], [...pressed.restless]], [[2, 2, 2, 6, 2, 6], [4, 2, 2]]);
}
// A short function goes with the first part that calls it, and what that one
// calls with it. What is called through the table is not seen.
assert.deepEqual([...tool.short(engine, Uint8Array.from([0, 0, 0, 2, 2, 2, 2, 2]))], [0, 0, 0, 0, 0, 2, 0, 2]);
assert.deepEqual([...tool.short({ ...engine, kept: new Set() }, Uint8Array.from([2, 2, 2, 2, 2, 1, 2, 2]))], [2, 2, 2, 1, 2, 1, 2, 2]);

// What the first part has: what was run, all of what is called from outside
// and of what goes by the memory, and a short function with the place that
// calls it.
const level = Uint8Array.from(wanted.ran, (yes) => yes ? 0 : tool.LIMITS.length);
{
  const has = (functions, more = [], at = level) => { const its = tool.early(functions, at, more); return [...functions.first.slice(0, -1)].map((_, which) => [...its.subarray(functions.first[which], functions.first[which + 1])].join("")); };
  assert.equal(tool.listsOf(engine), null);
  assert.deepEqual(has(engine), ["1", "1", "1111", "1", "1", "000", "1", "0"]);
  const inner = { ...engine, kept: new Set(), exported: new Map() };
  assert.deepEqual(has(inner), ["1", "1", "1011", "1", "0", "000", "0", "0"]);
  assert.deepEqual(has(inner, [2, 2, 2, 2, 2, 0, 2, 1]), ["1", "1", "1011", "1", "0", "111", "0", "0"]);
  // And another that is cut: what is wanted by its own limit, and by the first.
  const by = level.map((one, at) => at === engine.first[4] ? 1 : at === engine.first[5] ? 2 : one);
  assert.deepEqual([0, 1].map((limit) => [4, 5, 7].map((which) => tool.early(inner, by, [2, 2, 2, 2, 2, 2, 2, 1], limit)[inner.first[which]])), [[0, 0, 0], [1, 0, 1]]);

  // An allocator: `free` puts a block on the list for its size, and `take` has
  // one from there, as opened up in it. If there is none, one is cut from the
  // slab in hand if that has room, and else asked for.
  const LISTS = [0x80, 0x20], AFTER = [0x84, 0x24], blank = (size) => Array(size).fill(1);
  const take = (list, slab, between) => [...blank(60), 0x02, 0x40, 0x41, 0, 0x28, 2, ...list, 0x0d, 0,          // block: one there? out of it
    ...between, 0x41, 0, 0x28, 2, ...slab, 0x04, 0x40, ...blank(20), 0x05, ...blank(20), 0x10, 6, 0x1a, 0x0b, 0x0b,  // room in hand? cut : ask
    0x41, 0, 0x04, 0x40, ...blank(20), 0x0b];                                                                   // and something of its own
  const giving = [0x20, 0, 0x20, 0, 0x28, 2, ...LISTS, 0x36, 2, 0, 0x20, 0, 0x20, 0, 0x36, 2, ...LISTS];
  const allocates = (between = [], list = LISTS, slab = AFTER) => tool.engineOf(engineWith({ ...FUNCTIONS, free: [3, giving], unused: [0, take(list, slab, between)] }));
  // As long as the lists are in civvis-runtime's pools.rs, which this goes by.
  const pools = fs.readFileSync(path.join(HERE, "../crates/civvis-runtime/src/pools.rs"), "utf8");
  assert.match(pools, /const STEP: usize = 16;/);
  assert.match(pools, /const BROWSER_POOLS: usize = 2048 \/ STEP;/);
  assert.match(fs.readFileSync(path.join(HERE, "../src/lib.rs"), "utf8"), /const POOLS: usize = if IN_LUA \{ LUA_POOLS \} else \{ BROWSER_POOLS \};/);
  assert.match(pools, /struct Lists<const POOLS: usize> \{[^}]*free: \[\*mut u8; POOLS\],[^}]*next: \*mut u8,\s*left: usize,\s*\}/);
  const one = allocates(), run = (functions, more = 0) => {
    // The block was on its list: nothing behind that was run, nor what follows.
    const at = Uint8Array.from({ length: functions.begins.length }, () => tool.LIMITS.length), from = functions.first[7];
    for (const which of [0, 1, 2, 3, 6]) at.fill(0, functions.first[which], functions.first[which + 1]);
    at[from] = at[from + 5 + more] = at[from + 7 + more] = 0;
    return has({ ...functions, kept: new Set() }, [], at)[7];
  };
  assert.ok(WebAssembly.validate(one.bytes));
  assert.equal(tool.listsOf(one), 0x1000);
  assert.equal(run(one), "11111101", "all that is done when a list is empty, and no more");
  assert.equal(run(allocates([0x41, 0, 0x0d, 0]), 1), "111111101", "so where something is asked before the slab in hand is looked at");
  assert.equal(run(allocates([], [0x80, 0x40], [0x84, 0x44])), "10000101", "a place that looks elsewhere is not the allocator's");
}

// ---------------------------------------------------------------- the parts

const whole = tool.workersWhole(WORKER), stagesOf = (sent) => [...vm.runInNewContext(`${/function stagesOf[^]*?\n}\n/.exec(WORKER)[0]}; stagesOf`)(new Uint8Array(sent))], has = tool.early({ ...engine, kept: new Set([0, 1, 6]) }, level);
const lengths = (part) => {
  const code = new Reader(part, sections(part).find((one) => one.id === 10).from);
  return Array.from({ length: code.number() }, () => { const size = code.number(); code.at += size; return size; });
};
const its = lengths(ENGINE);
// The first part and the engine; with the late ones in a third; and with
// another between that is cut, but has more.
const both = tool.halved(engine, new Uint8Array(8), [has]), three = tool.halved(engine, Uint8Array.from([0, 0, 0, 0, 0, 1, 1, 1]), [has]);
const more_ = has.map((yes, at) => yes || (at >= engine.first[2] && at < engine.first[3]) || at >= engine.first[7] ? 1 : 0);
const four = tool.halved(engine, Uint8Array.from([0, 0, 0, 0, 0, 1, 1, 1]), [has, more_]);
const [first, second] = both.files;
{
  assert.deepEqual([both.parts.length, both.functions, both.shortened], [2, [5, 8], 1]);
  // What is called from outside stays in the part that is an engine, called yet or not.
  assert.deepEqual([three.parts.length, three.functions, three.links], [3, [5, 6, 2], 1]);
  assert.deepEqual([four.parts.length, four.functions, four.links], [4, [5, 6, 6, 2], 1]);
  assert.deepEqual([0, 2, 3].map((at) => Buffer.from(four.parts[at])), three.parts.map((part) => Buffer.from(part)), "the others are as they were");
  for (const { parts, files } of [both, three, four]) {
    assert.ok(parts.every((part) => WebAssembly.validate(part)));
    assert.deepEqual(Buffer.from(whole(...files)), Buffer.from(ENGINE), "the parts are the engine again, byte for byte");
    assert.deepEqual(files.map((file) => Buffer.from(file.subarray(0, 4)).toString()), ["\0asm", ...files.slice(1).map(() => "CVD1")]);
    assert.deepEqual(Buffer.from(files[0]), Buffer.from(parts[0]));
  }
  // What stands in for a function is long enough for Chrome not to take the part
  // for a module nobody made smaller (`TINY`), and does not move the engine's own.
  const NO = tool.TINY;
  assert.deepEqual(three.parts.map(lengths), [[its[0], its[1], its[2] - (tool.WORTH + 5) + 1, its[3], NO, NO, its[6], NO],
    [...its.slice(0, 5), NO, its[6], NO], [NO, NO, NO, NO, NO, its[5], NO, its[7]]]);
  assert.deepEqual(lengths(four.parts[1]), [its[0], its[1], its[2], its[3], NO, NO, its[6], its[7]]);
  // What stands in for one is the same in both, and is not sent again.
  const said = (file) => { const reader = new Reader(file, 4); return Array.from({ length: 8 }, () => reader.number()); };
  assert.ok(said(four.files[1])[6] < its[2] + its[7] + 150, "no more of its own bytes than what it has more, and its lists");
}
// Whole functions only, as a page of an older revision takes them.
const older = tool.halved(engine, wanted.calls.map((calls) => calls ? 0 : 1)), olderThree = tool.halved(engine, Uint8Array.from([0, 0, 0, 0, 1, 2, 2, 2]));
{
  assert.deepEqual([older.parts.length, older.functions, older.links], [2, [5, 3], 2]);
  assert.deepEqual([olderThree.parts.length, olderThree.functions], [3, [5, 1, 2]]);
  for (const { parts, files } of [older, olderThree]) {
    assert.ok(parts === files && parts.every((part) => WebAssembly.validate(part)));
    assert.deepEqual(Buffer.from(whole(...parts)), Buffer.from(ENGINE));
  }
  assert.deepEqual(tool.halved(engine, Uint8Array.from([0, 0, 0, 0, 2, 2, 2, 2])).parts, older.parts, "a part nothing is in is none");
  const where = [0, 0, 0, 0, 1, 2, 0, 2];
  olderThree.parts.forEach((part, mine) => assert.deepEqual(lengths(part), its.map((size, which) => where[which] === mine ? size : tool.TINY)));
}
for (const { parts } of [both, three, four, older, olderThree]) {
  const one = await alone(parts[0]);
  assert.deepEqual([ask(one), ask(one)], [{ k: "C", n: 1 }, { k: "C", n: 2 }]);
  assert.throws(() => ask(one, LONG), WebAssembly.RuntimeError);
  assert.throws(() => ask(one, LONG), WebAssembly.RuntimeError);
  const all = await tool.together(...parts);
  assert.deepEqual([ask(all), ask(all, LONG), ask(all), ask(all, LONG)],
    [{ k: "C", n: 1 }, { k: "R", n: 2 }, { k: "C", n: 3 }, { k: "R", n: 4 }]);
  if (parts.length < 3) continue;
  const two = await tool.together(...parts.slice(0, 2));
  assert.deepEqual(ask(two), { k: "C", n: 1 });
  assert.throws(() => ask(two, LONG), WebAssembly.RuntimeError);
}
// The second is an engine on the memory of the first: it goes on from there.
{
  const one = await alone(three.parts[0]);
  assert.deepEqual(ask(one), { k: "C", n: 1 });
  const { exports } = await WebAssembly.instantiate(await WebAssembly.compile(three.parts[1]), { first: one });
  assert.ok(exports.memory === one.memory);
  assert.deepEqual([ask(exports), ask(one), ask(exports)], [{ k: "C", n: 2 }, { k: "C", n: 3 }, { k: "C", n: 4 }]);
  await WebAssembly.instantiate(await WebAssembly.compile(three.parts[2]), { first: exports });
  assert.deepEqual(ask(exports, LONG), { k: "R", n: 5 });
  // So is one that is cut, and the next goes on from that one as from the first.
  const start = await alone(four.parts[0]), over = async (part, first) => (await WebAssembly.instantiate(part, { first })).instance.exports;
  const cut = await over(four.parts[1], start), then = await over(four.parts[2], cut);
  assert.deepEqual([ask(start), ask(cut), ask(then), ask(start)], [1, 2, 3, 4].map((n) => ({ k: "C", n })));
  await over(four.parts[3], then);
  assert.deepEqual(ask(then, LONG), { k: "R", n: 5 });
}
// With what it says of its rare branches: one that is cut says nothing, the
// first with whole functions all of it, and each other what is of its own functions.
{
  const { module, where } = counting(ENGINE), counts = where.flatMap((_, at) => [5000 * (at % 2), 5000 * (1 - at % 2)]);
  const said = new Uint8Array(hinted(ENGINE, hints(where, counts))), late = Uint8Array.from([0, 0, 0, 0, 0, 1, 1, 1]), itself = tool.engineOf(said);
  const hint = (part) => { const found = sections(part).find((one) => one.name === "metadata.code.branch_hint"); return found && [...part.subarray(found.from + 1 + 25, found.end)]; };
  assert.ok(module.length);
  for (const { parts, files } of [tool.halved(itself, late, [has, more_]), tool.halved(itself, late, [has]), tool.halved(itself, late)]) {
    assert.ok(parts.every((part) => WebAssembly.validate(part)));
    assert.deepEqual(Buffer.from(whole(...files)), Buffer.from(said));
    assert.deepEqual(hint(parts.at(-1)).slice(0, 2), [1, 5], "one function, the late one");
    assert.deepEqual(parts.slice(0, -1).map(hint), [...Array(parts.length - 2), hint(said)]);
  }
}
// A part of another build's engine is not taken for this one's.
const other = Uint8Array.from(ENGINE);
other[other.length - 2] = 0x31;
const { parts: othersParts, files: othersFiles } = tool.halved(tool.engineOf(other), new Uint8Array(8), [has]), others = othersFiles[1];
await assert.rejects(tool.together(first, othersParts[1]), WebAssembly.LinkError);
await assert.rejects(tool.together(older.parts[0], tool.halved(tool.engineOf(other), wanted.calls.map((calls) => calls ? 0 : 1)).parts[1]), WebAssembly.LinkError);
// An engine that is not as this knows it is not taken apart.
assert.throws(() => tool.engineOf(Uint8Array.from([...ENGINE.subarray(0, 8), ...section(2, list([text("a"), text("b"), 0, 0])), ...ENGINE.subarray(8)])),
  /imports something/);

// ------------------------------------------------------------------- worker.js

/// worker.js with a page to talk to. `sends[address]` is what is sent for an
/// address: the bytes, a status, or a promise of either.
/// (By a clock that runs `fast` times as fast a line is that much slower.)
/// Every check is made twice, the second time in a browser where the parts are
/// brought and their code made on threads of their own (`ASIDE`): `threads` are
/// those it started, and `above` is the one that started this one. `slow` keeps
/// the word that the code is made. `clock` is another than that one, and `lay`
/// says that the first part was in the browser's cache.
const ASIDE = process.argv.includes("--aside"), COMPILES_LATE = { userAgentData: {}, hardwareConcurrency: 8 };
function thread(sends, cached = {}, fast = 1, navigator = ASIDE ? COMPILES_LATE : {}, { above = null, slow = null, WorkerToo = Worker => Worker, caches = null, clock = () => performance.now() * fast, lay = false, warm = (run) => setTimeout(run, 1) } = {}) {
  const fetched = above ? above.fetched : [], told = [], waiting = new Map(), made = above ? above.made : [], threads = above ? above.threads : [], codes = above ? above.codes : [], grown = new Map();
  const counted = Object.create(WebAssembly, { compile: { value: (bytes) => { made.push(grown.get(bytes) || bytes.length); return WebAssembly.compile(bytes); } } });
  const self = {
    location: { href: "https://civvis.test/" }, navigator, crypto: crypto.webcrypto,
    postMessage(message) {
      if (above) above.hears(message);
      else if (message.loading) told.push(structuredClone(message.loading));
      else { waiting.get(message.id)(message); waiting.delete(message.id); }
    },
    // (No `close`: a thread that closes itself may stay, with all it holds, until the
    // page goes. It says that it is done, and the one that began it ends it.)
  };
  class Worker {
    constructor(href) {
      assert.equal(href, self.location.href);
      const its = { does: null, ended: false };
      threads.push(its);
      this.its = its;
      const hears = async (data) => {
        // (A module goes to another thread as it is, and nothing that runs does.)
        structuredClone({ ...data, one: { ...data.one, module: null } });
        if (slow && data.poked && its.does === "poke") await slow;
        // Nothing is heard of it after it was ended.
        setTimeout(() => { if (!its.ended) this.onmessage({ data }); });
      };
      this.thread = thread(sends, cached, fast, navigator, { slow, clock, lay, above: { fetched, made, threads, codes, hears } });
    }
    postMessage(data) {
      this.its.does = Object.keys(data)[0];
      setTimeout(() => this.thread.say(data));
    }
    terminate() { this.its.ended = true; }
  }
  const context = vm.createContext({
    self, performance: { now: clock, timeOrigin: 0, getEntriesByName: (address) => /^https:\/\/civvis\.test\/(first\.wasm|to-first)$/.test(address) ? [{ transferSize: 9 }, { transferSize: lay ? 0 : 9 }] : [] }, setTimeout: (run, ms) => ms === 5000 ? setTimeout(run, 2000).unref() : ms === 2000 ? warm(run) : setTimeout(run, 1), clearTimeout, Worker: WorkerToo(Worker), TextEncoder, TextDecoder, URL, WebAssembly: counted, AbortController,
    Blob, DecompressionStream, Uint8Array, DataView, Map, Response, console, caches,
    async fetch(address, options) {
      const name = String(address).split("?")[0], from = options.cache === "only-if-cached" ? cached : sends;
      fetched.push([name, options.cache]);
      const sent = await from[name];
      if (typeof sent === "number" || !sent) return new Response("no", { status: sent || 504 });
      return new Response(sent, { headers: { "Content-Type": "application/wasm" } });
    },
  });
  vm.runInContext(WORKER, context, { filename: "worker.js" });
  // (One more table, which its code is made by: it counts as the part it is.)
  const { pokable } = context;
  context.pokable = (part, start, only) => {
    const code = pokable(part, start, only);
    codes.push([part.length, only && [...only], [...code.wants]]);
    grown.set(code.bytes, part.length);
    return code;
  };
  let ids = 0;
  const post = (message) => new Promise((done) => {
    waiting.set(++ids, done);
    self.onmessage({ data: { id: ids, wasmUrl: "engine.wasm", ...message } });
  });
  const say = (message) => self.onmessage({ data: message });
  const answer = async (extra, path_ = "/n") => {
    const got = await post({ ...asked(extra), path: path_ });
    return got.ok ? JSON.parse(Buffer.from(got.answer).toString("utf8")) : got.error;
  };
  // A watched world, asked for the turn after this one.
  const after = (turn) => answer("", `/state?have=1:${turn}:0:0`);
  return { fetched, told, made, threads, codes, context, post, say, answer, after };
}
const parts = (more = {}) => ({ parts: ["first.wasm", "second.wasm"], bytes: [first.length, second.length], turns: [30], held: false, ...more });
const later = () => { let done; const promise = new Promise((resolve) => { done = resolve; }); return { promise, done }; };
/// Until the page is told that all of it is in, which another thread says a
/// moment after the last of it was put to work.
const allIn = async (one) => { while (!one.told.some((told) => told.held)) await new Promise((done) => setTimeout(done, 5)); };
const settled = async (promise, ms = 60) => Promise.race([promise, new Promise((done) => setTimeout(done, ms, "waiting"))]);

// The engine plays before its second part has come, and is whole once it has.
{
  const rest = later(), one = thread({ "first.wasm": first, "second.wasm": rest.promise });
  one.say({ engineHalves: parts() });
  assert.deepEqual([await one.answer(), await one.answer()], [{ k: "C", n: 1 }, { k: "C", n: 2 }]);
  assert.deepEqual(one.fetched, [["first.wasm", "default"], ["second.wasm", "default"]], "and the whole engine is not asked for");
  assert.ok(one.told.some((told) => told.done && !told.held && !told.behind) && !one.told.some((told) => told.held));
  rest.done(second);
  while (!one.told.some((told) => told.held)) await new Promise((done) => setTimeout(done, 5));
  assert.deepEqual(one.told.at(-1), { behind: true, attempt: 0, held: true });
  assert.ok(!one.told.some((told) => told.wanted), "nothing waited for it");
  assert.deepEqual([await one.answer(LONG), await one.answer()], [{ k: "R", n: 3 }, { k: "C", n: 4 }], "on the same engine");
}

// A request that needs the second part waits for it, and what is asked after
// that one waits behind it; then each is answered as the whole engine would
// have, though the first engine was stopped with the count one too far.
{
  const rest = later(), one = thread({ "first.wasm": first, "second.wasm": rest.promise });
  one.say({ engineHalves: parts() });
  const all = [one.answer(), one.answer(LONG), one.answer(), one.answer(LONG)];
  assert.deepEqual(await all[0], { k: "C", n: 1 });
  assert.equal(await settled(Promise.race(all.slice(1))), "waiting");
  const more = one.answer();
  assert.ok(one.told.some((told) => told.behind && told.wanted), "the page is told that something waits");
  assert.equal(await settled(more), "waiting");
  rest.done(second);
  assert.deepEqual(await Promise.all([...all, more]), [
    { k: "C", n: 1 }, { k: "R", n: 2 }, { k: "C", n: 3 }, { k: "R", n: 4 }, { k: "C", n: 5 }]);
}

// A copy of the engine is a copy of all of it, as it was when it was asked for.
{
  const rest = later(), one = thread({ "first.wasm": first, "second.wasm": rest.promise });
  one.say({ engineHalves: parts() });
  await one.answer();
  const left = one.post({ fork: "leave" }), after = one.answer();
  assert.equal(await settled(left), "waiting");
  rest.done(second);
  const { ok, answer: { module, memory } } = await left;
  assert.ok(ok);
  assert.deepEqual(await after, { k: "C", n: 2 });
  const copy = thread({});
  assert.ok((await copy.post({ fork: "adopt", module, memory })).ok);
  assert.deepEqual([await copy.answer(LONG), await copy.answer()], [{ k: "R", n: 2 }, { k: "C", n: 3 }]);
  assert.deepEqual(copy.fetched, []);
}

// Its memory, for the engine of the next visit (`shim.js`, "the next visit's
// world"): that one goes on from there, and not from what came after it.
{
  const files = new Map(), looks = [], full = { reason: null };
  const caches = { open: async (name) => ({
    async put(url, file) { if (full.reason) throw new Error(full.reason); files.set(`${name} ${url}`, Promise.resolve(await file.arrayBuffer())); },
    async match(url) { looks.push(url); const file = files.get(`${name} ${url}`); return file && { arrayBuffer: () => file }; },
  }) };
  const keeps = { fork: "keep", cache: "worlds", as: "7.memory" }, kept = { kept: "7.memory", cache: "worlds", within: 1000 };
  const woken = (one) => one.told.filter((told) => told.woken).length;
  // Kept by an engine that came in its parts, and taken up by a whole one.
  for (const from of [{ "engine.wasm": ENGINE }, { "first.wasm": first, "second.wasm": second }]) {
    files.clear();
    const maker = thread(from, {}, 1, undefined, { caches });
    if (from["first.wasm"]) { maker.say({ engineHalves: parts() }); await maker.answer(); await allIn(maker); } else await maker.answer();
    await maker.answer(LONG);
    const keeping = maker.post(keeps), after = maker.answer();
    assert.deepEqual([(await keeping).ok, await after, files.size], [true, { k: "C", n: 3 }, 1]);
    const next = thread({ "engine.wasm": ENGINE }, {}, 1, undefined, { caches });
    next.say(kept);
    assert.deepEqual([await next.answer(), await next.answer(LONG), woken(next)], [{ k: "C", n: 3 }, { k: "R", n: 4 }, 1]);
  }
  // In Safari the page brings it.
  const safari = thread({ "engine.wasm": ENGINE }, {}, 1, {}, { caches }), looked = looks.length, memory = await files.get("worlds 7.memory");
  safari.say({ engineFiles: ["7.memory"] });
  safari.say(kept);
  safari.say({ engineFile: "7.memory", bytes: memory.slice(0) });
  assert.deepEqual([await safari.answer(), woken(safari), looks.length], [{ k: "C", n: 3 }, 1, looked]);
  // There is none, or it is not read in time, or no memory of an engine: this
  // one begins at the beginning, and looks no more.
  for (const [what, file] of [["none"], ["late", new Promise(() => {})], ["lost", { then: (_, no) => no(new Error("gone")) }], ["short", new ArrayBuffer(0)], ["cut", memory.slice(0, -1)]]) {
    files.clear();
    if (file) files.set("worlds 7.memory", file);
    const one = thread({ "engine.wasm": ENGINE }, {}, 1, undefined, { caches });
    one.say(kept);
    assert.deepEqual([await one.answer(), await one.answer(), woken(one)], [{ k: "C", n: 1 }, { k: "C", n: 2 }, 0], what);
  }
  // An engine that starts on its first part has a world of its own to make.
  files.set("worlds 7.memory", memory);
  const begun = thread({ "first.wasm": first, "second.wasm": second }, {}, 1, undefined, { caches });
  begun.say({ engineHalves: parts() });
  begun.say(kept);
  assert.deepEqual([await begun.answer(), woken(begun)], [{ k: "C", n: 1 }, 0]);
  // No room for it: the page is told, and the engine goes on.
  full.reason = "no room";
  const crowded = thread({ "engine.wasm": ENGINE }, {}, 1, undefined, { caches });
  await crowded.answer();
  const refused = await crowded.post(keeps);
  assert.deepEqual([refused.ok, refused.error, await crowded.answer()], [false, "no room", { k: "C", n: 2 }]);
}

// Its code alone, for another engine from the beginning (`shim.js`, "the next
// visit's world"): none while the rest is on its way, and nothing waits for it.
{
  const rest = later(), one = thread({ "first.wasm": first, "second.wasm": rest.promise });
  one.say({ engineHalves: parts() });
  await one.answer();
  const code = () => one.post({ fork: "leave", idle: true, code: true });
  assert.deepEqual([(await code()).answer, (await one.answer()).n], [null, 2]);
  rest.done(second);
  while (!one.told.some((told) => told.held)) await new Promise((done) => setTimeout(done, 5));
  const { ok, answer } = await code(), other = thread({});
  assert.deepEqual([ok, Object.keys(answer)], [true, ["module"]], "and none of its memory");
  const made = other.post({ fork: "fresh", module: answer.module }), asked = other.answer(LONG);
  assert.ok((await made).ok);
  assert.deepEqual([await asked, await other.answer(), await one.answer()], [{ k: "R", n: 1 }, { k: "C", n: 2 }, { k: "C", n: 3 }]);
  assert.deepEqual([other.fetched, other.made], [[], []], "nothing is downloaded or compiled for it");
}

// Both parts in the browser's cache: no start on one of them.
{
  const one = thread({ "first.wasm": first, "second.wasm": second });
  one.say({ engineHalves: parts({ held: true }) });
  assert.deepEqual([await one.answer(LONG), await one.answer()], [{ k: "R", n: 1 }, { k: "C", n: 2 }]);
  assert.ok(!one.told.some((told) => told.wanted));
}

// In three parts, the others come one after the other, and a watched world is
// not asked for a turn that those in hand were not made for. What else is
// asked goes on meanwhile. (By the sizes said here the later ones are as good
// as in when the first is, so that no turn before that is held for them.)
{
  const [a, b, c] = three.files, inThree = { parts: ["a.wasm", "b.wasm", "c.wasm"], bytes: [1e9, 2, 3], turns: [3, 5], held: false };
  const wants = (one) => one.told.filter((told) => told.wanted !== undefined).map((told) => told.wanted);
  {
    const second_ = later(), third = later(), one = thread({ "a.wasm": a, "b.wasm": second_.promise, "c.wasm": third.promise });
    one.say({ engineHalves: inThree });
    assert.deepEqual([await one.after(1), await one.after(2)], [{ k: "C", n: 1 }, { k: "C", n: 2 }]);
    const next = one.after(3);
    assert.equal(await settled(next), "waiting");
    assert.deepEqual([await one.answer(), wants(one)], [{ k: "C", n: 3 }, [true]]);
    assert.deepEqual(one.fetched.map(([name]) => name), ["a.wasm", "b.wasm"], "one after the other");
    await settled(new Promise(() => {}), 300);                 // how much is in is said four times a second
    second_.done(b);
    assert.deepEqual([await next, await one.after(4), wants(one)], [{ k: "C", n: 4 }, { k: "C", n: 5 }, [true, false]]);
    assert.ok(!one.told.some((told) => told.held));
    // And of the two that come behind together.
    const said = one.told.filter((told) => told.behind && told.of);
    assert.ok(said.length && said.every((told) => told.of === 5));
    const last = one.after(5);
    assert.equal(await settled(last), "waiting");
    third.done(c);
    assert.deepEqual([await last, await one.answer(LONG)], [{ k: "C", n: 6 }, { k: "R", n: 7 }], "on the same engine");
    await allIn(one);
    assert.deepEqual([one.told.filter((told) => told.held), wants(one)], [[{ behind: true, attempt: 0, held: true }], [true, false, true, false]]);
  }
  // The turns before that are spread over the time the next part will take, by
  // the pace of the first, and nobody is told that anything waits. When it is
  // in they wait for the one after it, and for nothing once all are.
  {
    const first_ = later(), second_ = later(), third = later(), one = thread({ "a.wasm": first_.promise, "b.wasm": second_.promise, "c.wasm": third.promise });
    one.say({ engineHalves: { ...inThree, bytes: [a.length, 2 * a.length, 1], turns: [5, 9] } });
    setTimeout(first_.done, 120, a);
    assert.deepEqual(await one.after(1), { k: "C", n: 1 }, "the first at once");
    if (ASIDE) await settled(new Promise(() => {}), 5);        // how long the next will be is told right after it
    const began = performance.now(), took = [];
    for (const turn of [2, 3]) { await one.after(turn); took.push(performance.now() - began); }
    // Twice the first's size is 240 ms and more, for the three turns from 2 on:
    // a third of that, and then half of what is left.
    assert.ok(took[0] >= 50 && took[1] >= 100, `the world ran ahead: ${took}`);
    assert.deepEqual([await one.answer(), wants(one)], [{ k: "C", n: 4 }, []]);
    const next = one.after(4);
    assert.equal(await settled(next, 10), "waiting");
    second_.done(b);
    assert.deepEqual([await next, await one.after(5), await one.after(6), wants(one)], [{ k: "C", n: 5 }, { k: "C", n: 6 }, { k: "C", n: 7 }, []]);
    third.done(c);
    while (!one.told.some((told) => told.held)) await new Promise((done) => setTimeout(done, 5));
    assert.deepEqual([await one.after(9), await one.answer(LONG), wants(one)], [{ k: "C", n: 8 }, { k: "R", n: 9 }, []]);
  }
  // Something else wants the third, and then the watched world the second.
  {
    const second_ = later(), third = later(), one = thread({ "a.wasm": a, "b.wasm": second_.promise, "c.wasm": third.promise });
    one.say({ engineHalves: inThree });
    assert.deepEqual(await one.answer(), { k: "C", n: 1 });
    const watched = one.after(3), long = one.answer(LONG);
    second_.done(b);
    assert.equal(await settled(Promise.race([watched, long])), "waiting");
    third.done(c);
    assert.deepEqual([await long, await watched], [{ k: "R", n: 2 }, { k: "C", n: 3 }]);
  }
  // The third is gone: the watched world goes on when the whole engine is in,
  // and, if that is not to be had either, on what there is.
  for (const [engine_, then] of [[ENGINE, { k: "R", n: 4 }], [404, /could not load CIVVIS \(404\)/]]) {
    const instead = later(), one = thread({ "a.wasm": a, "b.wasm": b, "c.wasm": 404, "engine.wasm": instead.promise });
    one.say({ engineHalves: inThree });
    assert.deepEqual([await one.after(1), await one.after(3)], [{ k: "C", n: 1 }, { k: "C", n: 2 }]);
    const next = one.after(5);
    assert.equal(await settled(next), "waiting");
    instead.done(engine_);
    assert.deepEqual(await next, { k: "C", n: 3 });
    const long = await one.answer(LONG);
    if (then instanceof RegExp) assert.match(long, then);
    else assert.deepEqual(long, then);
  }
  // All three in the browser's cache, and the next build's engine made of them.
  const held = thread({ "a.wasm": a, "b.wasm": b, "c.wasm": c });
  held.say({ engineHalves: { ...inThree, held: true } });
  assert.deepEqual([await held.after(9), await held.answer(LONG), wants(held)], [{ k: "C", n: 1 }, { k: "R", n: 2 }, []]);
  const next = Uint8Array.from(ENGINE);
  next[next.length - 2] = 0x33;
  const one = thread({ "delta.bin": make(ENGINE, next) }, { "a.wasm": a, "b.wasm": b, "c.wasm": c });
  one.say({ engineFrom: { held: inThree.parts, delta: "delta.bin" } });
  assert.ok((await one.post({ ...asked(), wasmUrl: `engine.wasm?v=${sha256(next)}` })).ok);
  assert.deepEqual(one.told.at(-1), { attempt: 0, done: true, patched: true });
  // And of the parts a build of an older revision had, which were all modules.
  for (const { parts: before } of [older, olderThree]) {
    const names = before.map((_, at) => `old${at}.wasm`), two = thread({ "delta.bin": make(ENGINE, next) }, Object.fromEntries(before.map((part, at) => [names[at], part])));
    two.say({ engineFrom: { held: names, delta: "delta.bin" } });
    assert.ok((await two.post({ ...asked(), wasmUrl: `engine.wasm?v=${sha256(next)}` })).ok);
    assert.deepEqual(two.told.at(-1), { attempt: 0, done: true, patched: true });
  }
}

// A second part that is cut takes a watched world a little further, and the
// next takes its place. Where that is in at once anyway the game goes straight
// to it, and so it does with all of them in the browser's cache.
{
  const names = ["a", "b", "c", "d"], sizes = [four.parts[1], four.parts[2], four.parts[3]].map((part) => part.length);
  const wants = (one) => one.told.filter((told) => told.wanted !== undefined).map((told) => told.wanted);
  const inFour = (bytes, more = {}) => ({ engineHalves: { parts: names, bytes, turns: [3, 5, 7], cut: 2, held: false, ...more } });
  const ended = async (one) => { while (!one.told.some((told) => told.held)) await new Promise((done) => setTimeout(done, 5)); };
  // (The first takes 50 ms and more, and the third eight times that, or nothing.)
  for (const [soon, bytes] of [[false, [1e6, 1, 8e6, 1]], [true, [1e9, 1, 1, 1]]]) {
    const [a, b, c, d] = [later(), later(), later(), later()], one = thread({ a: a.promise, b: b.promise, c: c.promise, d: d.promise });
    one.say(inFour(bytes));
    setTimeout(a.done, 50, four.files[0]);
    assert.deepEqual([await one.after(1), await one.after(2)], [{ k: "C", n: 1 }, { k: "C", n: 2 }]);
    b.done(four.files[1]);
    const next = one.after(3);
    if (soon) assert.equal(await settled(next), "waiting", "the one that is as good as here is waited for");
    else assert.deepEqual(await next, { k: "C", n: 3 });
    const last = soon ? null : one.after(5);
    if (last) assert.equal(await settled(last), "waiting", "a turn that the second was not made for");
    c.done(four.files[2]);
    assert.deepEqual([await (last ?? next), await one.after(6)], [4, 5].map((n) => ({ k: "C", n: soon ? n - 1 : n })));
    const third = one.after(7);
    assert.equal(await settled(third), "waiting", "nor the third for this one");
    d.done(four.files[3]);
    await ended(one);
    assert.deepEqual([(await third).k, (await one.answer(LONG)).k], ["C", "R"]);
    assert.deepEqual(one.made.slice(1), soon ? sizes.slice(1) : sizes);
    // A copy is made without the second.
    const { answer: { module, memory } } = await one.post({ fork: "leave" }), copy = thread({});
    assert.equal(module.length, 3);
    assert.ok((await copy.post({ fork: "adopt", module, memory })).ok);
    assert.equal((await copy.answer(LONG)).k, "R");
  }
  const held = thread(Object.fromEntries(names.map((name, at) => [name, four.files[at]])));
  held.say(inFour([1e6, 1, 8e6, 1], { held: true }));
  assert.deepEqual([await held.after(9), await held.answer(LONG), wants(held), held.made.slice(1)], [{ k: "C", n: 1 }, { k: "R", n: 2 }, [], sizes.slice(1)]);
  // The third is gone, and the second was not put in: the whole engine.
  const gone = thread({ a: four.files[0], b: four.files[1], c: 404, "engine.wasm": ENGINE });
  gone.say(inFour([1e9, 1, 1, 1]));
  assert.deepEqual([await gone.after(1), await gone.after(3), await gone.answer(LONG)], [{ k: "C", n: 1 }, { k: "C", n: 2 }, { k: "R", n: 3 }]);
}

// The first part in stages: a file that is of use before all of it is in. A
// world is made on the first, takes its first turns on the second, and what a
// page does not ask by itself waits for the last, as does all that is asked
// after it.
{
  const more = has.map((yes, at) => yes || at === engine.first[7] ? 1 : 0), staged_ = tool.halved(engine, Uint8Array.from([0, 0, 0, 0, 0, 1, 1, 1]), [has, more, more_, more_]);
  const [a, b, c, ...rest] = staged_.files, file = tool.staged([a, b, c]), front = file.length - a.length - b.length - c.length, sizes = staged_.parts.map((part) => part.length);
  assert.deepEqual([stagesOf(file).map((stage) => Buffer.from(stage)), stagesOf(a)], [[a, b, c].map((stage) => Buffer.from(stage)), [new Uint8Array(a)]]);
  assert.deepEqual(Buffer.from(whole(file, ...rest)), Buffer.from(ENGINE), "and the engine again of the files as they lie there");
  const names = ["first.wasm", "second.wasm", "third.wasm", "fourth.wasm"], others = Object.fromEntries(rest.map((sent, at) => [names[at + 1], sent]));
  const said = (more = {}) => ({ engineHalves: { parts: names, bytes: [[a, b, c].map((one) => one.length), ...rest.map((one) => one.length)], turns: [1, 3, 10, 30, 50], cut: 4, opens: true, held: false, ...more } });
  // A file that comes when it is told to, as far as it is told to.
  const line = (bytes = file) => {
    let give, at = 0;
    const stream = new ReadableStream({ start(controller) { give = controller; } });
    const to = (end) => { if (end > at) give.enqueue(bytes.slice(at, at = end)); if (end === bytes.length) give.close(); };
    return { stream, to, breaks: () => give.error(new Error("the line broke")) };
  };
  const done = (one) => one.told.filter((told) => told.done).length, wants = (one) => one.told.filter((told) => told.wanted !== undefined).map((told) => told.wanted);
  const made = async (one) => { while (!one.told.some((told) => told.held)) await new Promise((next) => setTimeout(next, 5)); };
  {
    const sent = line(), late = later(), one = thread({ ...others, "first.wasm": sent.stream, "second.wasm": late.promise }, {}, 1000);
    one.say(said());
    const world = one.answer("", "/runtime"), first_ = one.after(1);
    sent.to(front + a.length - 1);
    assert.equal(await settled(world), "waiting", "not before the first stage is all in");
    sent.to(front + a.length);
    assert.deepEqual([await world, await settled(first_), done(one), wants(one)], [{ k: "C", n: 1 }, "waiting", 0, []]);
    sent.to(front + a.length + b.length);
    assert.deepEqual([await first_, await one.after(2), done(one)], [{ k: "C", n: 2 }, { k: "C", n: 3 }, 1], "the page is told once a world has a turn to go on to");
    const third = one.after(3);
    assert.deepEqual([await settled(third), wants(one)], ["waiting", [true]]);
    // Something is pressed, and what is asked after it stays behind it.
    const pressed = one.answer(), next = one.answer("", "/runtime");
    assert.equal(await settled(Promise.race([pressed, next])), "waiting");
    sent.to(file.length);
    assert.deepEqual([await third, await pressed, await next], [4, 5, 6].map((n) => ({ k: "C", n })), "in the order it was asked");
    assert.deepEqual([await one.after(9), wants(one), done(one)], [{ k: "C", n: 7 }, [true, true, true, false, false, false], 1]);
    late.done(rest[0]);
    await made(one);
    assert.deepEqual([await one.answer(LONG), one.fetched.map(([name]) => name)], [{ k: "R", n: 8 }, names]);
    assert.deepEqual(one.made.slice(0, 3), sizes.slice(0, 3), "each is put to work on a slow line");
    // What is said of the file once the world plays is said of all that is to come.
    const after = one.told.slice(one.told.findIndex((told) => told.done) + 1).filter((told) => told.bytes);
    assert.ok(after.every((told) => told.behind && told.of === b.length + c.length + rest.reduce((sum, part) => sum + part.length, 0)));
  }
  // A computer of few cores has the code of no stage made aside, only of the parts after
  // them, and no thread for it before there is some: for the whole engine it is that
  // which the one before it was found to want, or the last stage (that is looked at,
  // and not made).
  if (ASIDE) for (const [cores, fast, looked, pokes] of [[8, 1e5, 3, 3], [4, 1e5, 2, 2], [7, 1e5, 2, 2], [8, 1, 2, 2], [4, 1, 2, 1]]) {
    const one = thread({ ...others, "first.wasm": file }, {}, fast, { ...COMPILES_LATE, hardwareConcurrency: cores });
    one.say(said());
    assert.deepEqual([await one.answer("", "/runtime"), await one.after(1)], [{ k: "C", n: 1 }, { k: "C", n: 2 }]);
    await made(one);
    const does = (what) => one.threads.filter((its) => its.does === what).length, [[, , found], [size, only]] = one.codes.slice(-2);
    assert.deepEqual([one.codes.length, does("hand"), does("poke"), one.threads.length], [looked, 1, pokes, 1 + pokes], `${cores} cores, ${fast}`);
    assert.ok(found.length);
    assert.deepEqual([size, only, await one.answer(LONG)], [sizes[4], found, { k: "R", n: 3 }]);
  }
  // Where the line brings the whole engine in time, that comes in place of the later
  // parts, or of all but the second, and the world goes on in it from where it was.
  // The code made from there on is that of the file the next page opens.
  {
    const chromium = ASIDE ? COMPILES_LATE : { userAgentData: {} }, url = `engine.wasm?v=${sha256(ENGINE)}`, [second] = names.slice(1), others_ = { ...others, "engine.wasm": ENGINE };
    const go = async (one, path = "/n", extra = "") => {
      const got = await one.post({ ...asked(extra), path, wasmUrl: url });
      return got.ok ? JSON.parse(Buffer.from(got.answer).toString("utf8")) : got.error;
    };
    const held_ = (one) => one.told.find((told) => told.held);
    // The first part comes in `took` ms. (This engine counts to nine.)
    const visit = async (took, { sends = others_, navigator = chromium, more = {}, lay = false, warm, cached = {} } = {}) => {
      let at = 0;
      const sent = line(), one = thread({ ...sends, "first.wasm": sent.stream }, { "engine.wasm": ENGINE, ...cached }, 1, navigator, { clock: () => at, lay, warm });
      one.say(said({ whole: ENGINE.length, ...more }));
      const world = go(one, "/runtime");
      sent.to(front + a.length);
      assert.deepEqual(await world, { k: "C", n: 1 });
      at = took;
      sent.to(file.length);
      assert.deepEqual(await go(one, "/state?have=1:1:0:0"), { k: "C", n: 2 });
      return one;
    };
    // It plays until all of the engine is there.
    const plays_ = async (one) => {
      for (let n = 3; !held_(one); n++) {
        assert.deepEqual(await go(one, "/state?have=1:2:0:0"), { k: "C", n: n % 10 });
        await new Promise((next) => setTimeout(next, 1));
      }
    };
    const names_ = (one) => one.fetched.filter(([, cache]) => cache === "default").map(([name]) => name).sort();
    for (const [took, asks] of [[100, ["first.wasm", "engine.wasm"]], [200, ["first.wasm", "engine.wasm", second]]]) {
      let waited = 0;
      const one = await visit(took, { warm: (run) => { waited++; setTimeout(run, 1); } });
      // (The thread that makes its code waits for a turn to do it with.)
      await plays_(one);
      assert.equal(waited, 0, "once its code is made the world goes over to it");
      assert.deepEqual([names_(one), held_(one)], [asks.sort(), { behind: true, attempt: 0, held: true, whole: true }]);
      const { n } = await go(one);
      assert.deepEqual([await go(one, "/n", LONG), await go(one)], [{ k: "R", n: (n + 1) % 10 }, { k: "C", n: (n + 2) % 10 }], "nothing is left out of it, and no turn is lost");
      const { answer } = await one.post({ fork: "leave" }), copy = thread({});
      assert.ok(answer.module instanceof WebAssembly.Module, "one module, as the file is");
      assert.ok((await copy.post({ fork: "adopt", ...answer })).ok);
      assert.deepEqual(await copy.answer(LONG), { k: "R", n: (n + 3) % 10 });
      await settled(new Promise(() => {}), 30);
      assert.deepEqual(one.told.at(-1), { codeKept: true });
      if (ASIDE) assert.deepEqual([one.threads.every(({ ended }) => ended), one.threads[0].does], [true, "rehearse"], "it was done beside the world, and no thread stays");
    }
    // A world that stands still asks for no turn, and has it all the same; so has
    // one that wants something at once.
    const still = await visit(100);
    await made(still);
    assert.deepEqual([await go(still), await go(still, "/n", LONG)], [{ k: "C", n: 3 }, { k: "R", n: 4 }]);
    const wants_ = await visit(100);
    assert.deepEqual([await go(wants_, "/n", LONG), await go(wants_)], [{ k: "R", n: 3 }, { k: "C", n: 4 }]);
    assert.equal(held_(wants_).whole, true);
    // All of the parts are in the browser's cache (another page of the site fetched them):
    // it starts on the first all the same, and the whole is put together of them behind the
    // world. No file of it is there yet. Without one of them, or in a browser that keeps no
    // such code, the parts come as they do.
    const near_ = { ...others, "first.wasm": file }, { [second]: _, ...fewer } = near_;
    for (const [cached, navigator, asks] of [[near_, chromium, ["first.wasm"]], [fewer, chromium, names], [near_, {}, names]]) {
      let waited = 0;
      const one = await visit(0, { navigator, cached, lay: true, more: { near: true }, warm: (run) => { waited++; setTimeout(run, 1); } }), whole = asks.length === 1;
      await plays_(one);
      assert.deepEqual([names_(one), held_(one)], [[...asks].sort(), { behind: true, attempt: 0, held: true, ...(whole && { joined: true }) }]);
      assert.equal(waited, whole && ASIDE ? 1 : 0, "the world plays on where it is as long as it can");
      assert.equal((await go(one, "/n", LONG)).k, "R");
      assert.equal((await one.post({ fork: "leave", code: true })).answer.module instanceof WebAssembly.Module, whole);
      one.say({ engineHeld: url });
      await settled(new Promise(() => {}), 30);
      assert.equal(Boolean(one.told.at(-1).codeKept), whole, "its code goes with the file once that is there");
    }
    // Everywhere else the parts come, as they did: on a slower line, in a browser that
    // keeps no such code or is to save data, from a build that says nothing of it,
    // where the first part was in the cache and tells nothing of the line, and where the
    // address has another build's engine by now, or none.
    const another = { ...others, "engine.wasm": other }, none = { ...others, "engine.wasm": 404 };
    for (const [took, how, asks] of [[300, {}, names], [100, { navigator: {} }, names], [100, { navigator: { ...chromium, connection: { saveData: true } } }, names], [100, { more: { whole: undefined } }, names], [100, { lay: true }, names],
      [100, { sends: another }, [...names, "engine.wasm"]], [200, { sends: none }, [...names, "engine.wasm"]]]) {
      const one = await visit(took, how);
      await plays_(one);
      assert.deepEqual([names_(one), held_(one)], [[...asks].sort(), { behind: true, attempt: 0, held: true }], `${took} ${Object.keys(how)}`);
      assert.equal((await go(one, "/n", LONG)).k, "R");
      assert.ok(!one.told.some((told) => told.codeKept));
    }
  }
  // What a page asks by itself, and nothing else, is asked of the first stage.
  // (In less than 100 bytes, or this engine wants the rest for it.)
  for (const [asks, goes] of [[[["GET", "/runtime"], ["POST", "/pace", '{"ms":0,"state":false}'], ["GET", "/machine-metrics"], ["GET", "/live-pause"],
    ["GET", "/state?painted=&viewer=&think=0&planet=1&baked=7"], ["POST", "/spectator-status", '{"paused":false}']], true],
    ...[["POST", "/pace", '{"paused":true}'], ["POST", "/view", '{"player":1}'], ["GET", "/rules"], ["GET", "/state?planet=1"], ["POST", "/spectator-status", '{"paused":true}'],
      ["GET", "/state?painted=&viewer=&think=0&planet=1"], ["GET", "/gene-program"]].map((one) => [[one], false])]) {
    const sent = line(), one = thread({ ...others, "first.wasm": sent.stream });
    one.say(said());
    sent.to(front + a.length);
    const all = Promise.all(asks.map(([method, path_, body]) => one.post({ method, path: path_, body, seed: 1 })));
    assert.equal(await settled(all) !== "waiting", goes, JSON.stringify(asks[0]));
    sent.to(file.length);
    assert.ok((await all).every((got) => got.ok));
  }
  // What the page asks early and has no use for yet waits by itself: what is
  // asked after it goes on, and nobody is told that something waits.
  {
    const sent = line(), one = thread({ ...others, "first.wasm": sent.stream }, {}, 1000);
    one.say(said());
    const genes = one.answer("", "/gene-program"), world = one.answer("", "/runtime");
    sent.to(front + a.length);
    assert.deepEqual([await world, await settled(genes)], [{ k: "C", n: 1 }, "waiting"]);
    sent.to(front + a.length + b.length);
    assert.deepEqual([await one.after(1), await settled(genes), wants(one)], [{ k: "C", n: 2 }, "waiting", []]);
    sent.to(file.length);
    assert.deepEqual(await genes, { k: "C", n: 3 });
  }
  // On another page of the site all of it waits for the last stage, and none
  // but that is put to work. So it is where the last is as good as in.
  for (const [more_of, at, fast] of [[{ opens: false }, front + a.length + b.length, 1000], [{}, front - 1, 1]]) {
    const sent = line(), one = thread({ ...others, "first.wasm": sent.stream }, {}, fast);
    one.say(said(more_of));
    sent.to(at);
    const world = one.answer("", "/runtime"), first_ = one.after(1);
    assert.deepEqual([await settled(world), done(one)], ["waiting", 0]);
    sent.to(file.length);
    assert.deepEqual([await world, await first_, done(one), wants(one)], [{ k: "C", n: 1 }, { k: "C", n: 2 }, 1, []]);
    await made(one);
    assert.deepEqual(one.made.slice(0, 2), [sizes[0], sizes[2]]);
    assert.deepEqual(await one.answer(LONG), { k: "R", n: 3 });
  }
  // The line breaks between two stages: the file is asked for again, and the
  // world that was made on the first goes on.
  {
    const sent = line(), again = line(), one = thread({ ...others, get "first.wasm"() { return this.tries++ ? again.stream : sent.stream; }, tries: 0 });
    one.say(said());
    sent.to(front + a.length);
    assert.deepEqual(await one.answer("", "/runtime"), { k: "C", n: 1 });
    const first_ = one.after(1);
    sent.breaks();
    again.to(front + a.length);
    assert.equal(await settled(first_), "waiting");
    again.to(file.length);
    assert.deepEqual([await first_, done(one)], [{ k: "C", n: 2 }, 1]);
    assert.deepEqual(one.fetched.slice(0, 2), [["first.wasm", "default"], ["first.wasm", "reload"]]);
    await made(one);
    assert.deepEqual(await one.answer(LONG), { k: "R", n: 3 });
  }
  // Or it is not to be had any more, or what comes is no engine's: the whole
  // one comes in its place, and is asked all that the first stage was.
  for (const broken of [null, Uint8Array.from(file, (byte, at) => at === front + a.length ? 0 : byte)]) {
    const sent = line(broken ?? file), engine_ = later(), one = thread({ ...others, get "first.wasm"() { return this.tries++ ? 404 : sent.stream; }, tries: 0, "engine.wasm": engine_.promise });
    one.say(said());
    sent.to(front + a.length);
    assert.deepEqual(await one.answer("", "/runtime"), { k: "C", n: 1 });
    const first_ = one.after(1);
    if (broken) sent.to(file.length); else sent.breaks();
    assert.deepEqual([await settled(first_), done(one)], ["waiting", 0]);
    engine_.done(ENGINE);
    assert.deepEqual([await first_, await one.answer(LONG), done(one)], [{ k: "C", n: 2 }, { k: "R", n: 3 }, 1]);
    assert.ok(one.told.some((told) => told.whole && told.held));
  }
  // All of it in the browser's cache, and the next build's engine made of it.
  const held = thread({ ...others, "first.wasm": file });
  held.say(said({ held: true, opens: false }));
  assert.deepEqual([await held.after(9), await held.answer(LONG), wants(held), done(held)], [{ k: "C", n: 1 }, { k: "R", n: 2 }, [], 1]);
  // A browser that can keep compiled code runs the whole engine, joined of them
  // and held against its address: that is the one the code can be kept for, once
  // it lies in the cache under that address. Nothing is asked of the network.
  const chromium = { userAgentData: {} }, url = `engine.wasm?v=${sha256(ENGINE)}`;
  const go = async (one, extra) => JSON.parse(Buffer.from((await one.post({ ...asked(extra), path: "/n", wasmUrl: url })).answer).toString("utf8"));
  {
    const cached = { ...others, "first.wasm": file }, joins = thread({}, cached, 1, chromium);
    joins.say(said({ held: true, opens: false }));
    assert.deepEqual([await go(joins), await go(joins, LONG)], [{ k: "C", n: 1 }, { k: "R", n: 2 }]);
    assert.deepEqual(joins.told, [{ attempt: 0, done: true, joined: true }]);
    assert.ok(joins.fetched.every(([name, cache]) => cache === "only-if-cached" && name !== "engine.wasm"), String(joins.fetched));
    cached["engine.wasm"] = ENGINE;
    joins.say({ engineHeld: url });
    await settled(new Promise(() => {}), 30);
    assert.deepEqual(joins.told.at(-1), { codeKept: true });
    assert.deepEqual(await go(joins), { k: "C", n: 3 }, "the same engine goes on");
  }
  // In Safari the page reads what the cache holds and hands it over: joined as
  // well, and this thread asks for nothing. What the page could not read, or has
  // not in time, it asks for itself.
  {
    const cached = { ...others, "first.wasm": file }, hands = (one, files, bring) => {
      one.say({ engineFiles: Object.keys(files) });
      for (const [engineFile, bytes] of Object.entries(files)) if (bring(engineFile)) one.say({ engineFile, bytes: bytes && Uint8Array.from(bytes).buffer });
    };
    for (const [bring, gone, asks] of [[() => true, [], []], [() => true, ["first.wasm"], ["first.wasm"]], [(name) => name !== names[2], [], [names[2]]]]) {
      const safari = thread({}, cached, 1, {});
      safari.say(said({ held: true, opens: false }));
      hands(safari, Object.fromEntries(names.map((name) => [name, gone.includes(name) ? null : cached[name]])), bring);
      assert.deepEqual([await go(safari), await go(safari, LONG)], [{ k: "C", n: 1 }, { k: "R", n: 2 }]);
      assert.deepEqual([safari.told, safari.fetched], [[{ attempt: 0, done: true, joined: true }], asks.map((name) => [name, "only-if-cached"])]);
    }
    // The engine as it is, where that lies there; and another build's under its
    // address is not run.
    const whole = thread({}, {}, 1, {});
    hands(whole, { [url]: ENGINE }, () => true);
    assert.deepEqual([await go(whole), await go(whole, LONG), whole.told, whole.fetched], [{ k: "C", n: 1 }, { k: "R", n: 2 }, [{ attempt: 0, done: true, held: true }], []]);
    const wrong = thread({ "engine.wasm": ENGINE }, {}, 1, {});
    hands(wrong, { [url]: other }, () => true);
    assert.deepEqual([await go(wrong), wrong.fetched.map(([name]) => name)], [{ k: "C", n: 1 }, ["engine.wasm"]]);
    // An older engine, which this one is made of.
    const older = thread({ "delta.bin": make(other, ENGINE) }, {}, 1, {});
    older.say({ engineFrom: { held: "elder.wasm", delta: "delta.bin" } });
    hands(older, { "elder.wasm": other }, () => true);
    assert.deepEqual([await go(older), older.told.at(-1), older.fetched.map(([name]) => name)], [{ k: "C", n: 1 }, { attempt: 0, done: true, patched: true }, ["delta.bin"]]);
  }
  // One of them gone from the cache, or another build's there: they are taken as
  // they come, and there is no one engine to keep code for.
  const [a_, b_, c_, ...rest_] = tool.halved(tool.engineOf(other), Uint8Array.from([0, 0, 0, 0, 0, 1, 1, 1]), [has, more, more_, more_]).files;
  const anothers = { "first.wasm": tool.staged([a_, b_, c_]), ...Object.fromEntries(rest_.map((sent, at) => [names[at + 1], sent])) };
  for (const cached of [{ ...others }, anothers]) {
    const comes = thread({ ...others, "first.wasm": file }, cached, 1, chromium);
    comes.say(said({ held: true, opens: false }));
    assert.deepEqual([await go(comes), await go(comes, LONG)], [{ k: "C", n: 1 }, { k: "R", n: 2 }]);
    assert.deepEqual([comes.told.at(-1), comes.told.some((told) => told.joined)], [{ behind: true, attempt: 0, held: true }, false]);
    cached["engine.wasm"] = ENGINE;
    comes.say({ engineHeld: url });
    await settled(new Promise(() => {}), 30);
    assert.ok(!comes.told.some((told) => told.codeKept));
  }
  const next = Uint8Array.from(ENGINE);
  next[next.length - 2] = 0x33;
  const one = thread({ "delta.bin": make(ENGINE, next) }, { ...others, "first.wasm": file });
  one.say({ engineFrom: { held: names, delta: "delta.bin" } });
  assert.ok((await one.post({ ...asked(), wasmUrl: `engine.wasm?v=${sha256(next)}` })).ok);
  assert.deepEqual(one.told.at(-1), { attempt: 0, done: true, patched: true });
  // From an older engine: each stage made of it and those before, and from there
  // the parts a first visit takes.
  const elder_ = engineWith({ ...FUNCTIONS, unused: [0, Array(40).fill(1)] }), back_ = tool.comesBack(engine, Buffer.concat([has, more, more_, more_]));
  const from = back_.from(elder_, stretches(make(elder_, ENGINE))).slice(0, 3), toFirst_ = tool.staged(from), zip = (bytes) => new Uint8Array(zlib.gzipSync(bytes));
  assert.deepEqual(back_.turns, tool.LIMITS.slice(0, 4));
  const start = (more = {}) => said({ start: { ...said().engineHalves, parts: ["to-first", ...names.slice(1)], bytes: [from.map((one) => one.length), ...rest.map((one) => one.length)],
    versions: back_.parts.slice(0, 3).map(sha256), first: true, from: "elder.wasm", ...more } });
  for (const pack of [(bytes) => bytes, zip]) {
    const packed = pack(toFirst_), sent = line(packed), two = thread({ ...others, "to-first": sent.stream }, { "elder.wasm": elder_ });
    two.say(start());
    const world = two.answer("", "/runtime"), first_ = two.after(1);
    sent.to(pack === zip ? packed.length - 1 : front + from[0].length);
    if (pack === zip) assert.equal(await settled(world), "waiting", "one that is packed can only be read when it is all in");
    else assert.deepEqual([await world, await settled(first_)], [{ k: "C", n: 1 }, "waiting"]);
    sent.to(packed.length);
    assert.deepEqual([await world, await first_], [{ k: "C", n: 1 }, { k: "C", n: 2 }]);
    await made(two);
    assert.deepEqual([await two.answer(LONG), two.told.at(-1)], [{ k: "R", n: 3 }, { behind: true, attempt: 0, held: true, patched: true }]);
    assert.ok(!two.told.some((told) => told.unpatched));
  }
  // The second stage it makes is not this build's: the whole engine.
  const wrong = thread({ ...others, "to-first": toFirst_, "engine.wasm": ENGINE }, { "elder.wasm": elder_ });
  wrong.say(start({ versions: [sha256(back_.parts[0]), "00", "00"] }));
  assert.deepEqual([await wrong.after(1), await wrong.answer(LONG)], [{ k: "C", n: 1 }, { k: "R", n: 2 }]);
  assert.ok(wrong.told.some((told) => told.whole && told.held));
}

// Of the engine's data, what no opening reads on the first part's code comes
// after that code. This engine has its letters there, the one for a long request
// among words that nothing else reads, and copies some of them elsewhere.
{
  const AT = 8192, words = Buffer.from(`C, and what follows is read by nobody at first. Eight of them are copied; ${"these are not read, ".repeat(6)}R is for a long request, and here it ends.`);
  const ANSWERS = 40960, far = [0x80, 0xc0, 0x02], letter = (at) => [0x41, 0, 0x2d, 0, ...leb(AT + at)], R = words.indexOf("R is"), EIGHT = words.indexOf("Eight"), EMPTY = 20480;
  const moved = (body) => { const text_ = body.join(), to = text_.replaceAll(ANSWER.join(), [0x41, ...far].join()); return to.split(",").map(Number); };
  const talks = { ...FUNCTIONS, common: [1, moved(FUNCTIONS.common[1])], request: [2, [
    ...COUNT, ...COUNT, 0x28, 2, 0, 0x41, 1, 0x6a, 0x36, 2, 0,
    0x41, 0xd8, 0x04, 0x41, ...leb(AT + EIGHT), 0x41, 8, 0xfc, 10, 0, 0,             // copy(600, eight of the words)
    0x20, 1, 0x41, 0xe4, 0x00, 0x4a, 0x04, I32,
    ...Array(tool.WORTH).fill(1), ...letter(R), 0x10, 4, 0x05, ...letter(0), 0x10, 3, 0x0b]] };
  // (An address is a signed number: 8192 takes three bytes.)
  const low = (at) => [at & 127 | 128, at >> 7 & 127 | 128, at >> 14];
  const bytes = engineWith({ ...talks, request: [2, talks.request[1].join().replace([0x41, ...leb(AT + EIGHT)].join(), [0x41, ...low(AT + EIGHT)].join()).split(",").map(Number)] },
    [low(AT), words], [low(EMPTY), Buffer.alloc(50)], [far, TEMPLATE]);
  assert.ok(WebAssembly.validate(bytes));
  const its = tool.engineOf(bytes), { base, image } = tool.dataOf(its), counts = await alone(tool.noting(its)), notes_ = tool.placeNotes(counts, its.first);
  assert.deepEqual([base, image.length, Buffer.from(image.subarray(0, words.length))], [AT, ANSWERS + TEMPLATE.length - AT, words]);
  assert.deepEqual([ask(counts), ask(counts)], [{ k: "C", n: 1 }, { k: "C", n: 2 }]);
  const marks = await alone(tool.marking(its)), read = tool.placeMarks(marks, its, image.length);
  assert.deepEqual([ask(marks), ask(marks)], [{ k: "C", n: 1 }, { k: "C", n: 2 }], "an engine that says what it reads answers as it did");
  const seen = read(), places = [...seen.keys()].filter((at) => seen[at]);
  assert.deepEqual(places.filter((at) => at < words.length), [0, ...Array.from({ length: 8 }, (_, at) => EIGHT + at)], "one letter, and eight that were copied");
  assert.equal(ask(marks, LONG).k, "R");
  assert.deepEqual([read()[R], seen[R]], [1, 0]);
  // (What is read may end where the data does, or begin there.)
  assert.equal(tool.marking(tool.engineOf(Uint8Array.from([...bytes.subarray(0, 8), ...sections(bytes).filter((one) => one.id !== 11).flatMap((one) => [...bytes.subarray(one.start, one.end)])]))), null);
  // In the module: from after the letter to the eight, and from there to the end
  // of the words. Not the zeros, and nothing near what the engine writes.
  const found = tool.unread(its, seen, ANSWERS + 10), from = Buffer.from(bytes).indexOf(words);
  assert.deepEqual(found, [[from + 1, from + EIGHT], [from + EIGHT + 8, from + words.length]]);
  assert.deepEqual(tool.unread(its, seen, AT + tool.CLEAR + 40), [[from + 1, from + 40]]);
  assert.deepEqual(tool.unread(its, seen, AT + tool.CLEAR), []);
  assert.deepEqual(tool.unread(its, seen.map((_, at) => at % tool.PIECE === 0 ? 1 : 0), ANSWERS + 10), [], "a piece is worth its address");

  const level_ = Uint8Array.from(notes_().ran, (yes) => yes ? 0 : tool.LIMITS.length), has_ = tool.early(its, level_);
  const made = tool.halved(its, Uint8Array.from([0, 0, 0, 0, 0, 1, 1, 1]), [has_, has_, has_, has_], found), { parts: parts_, files } = made;
  assert.ok(parts_.every((part) => WebAssembly.validate(part)));
  assert.deepEqual([parts_.length, made.functions[tool.STAGES], parts_[tool.STAGES].length < 300], [7, 0, true]);
  assert.deepEqual(Buffer.from(whole(...files)), Buffer.from(bytes), "and the engine again, byte for byte");
  assert.deepEqual(Buffer.from(whole(tool.staged(files.slice(0, 4)), ...files.slice(4))), Buffer.from(bytes));
  const holds = (wasm) => Buffer.from(new Uint8Array(wasm.memory.buffer, AT, words.length)).toString();
  const some = await tool.together(...parts_.slice(0, 3)), all = await tool.together(...parts_.slice(0, 4)), skips = await tool.together(parts_[0], ...parts_.slice(5));
  assert.equal(holds(some), words.toString().replace(/[^]/g, (one, at) => at && (at < EIGHT || at >= EIGHT + 8) ? "\0" : one));
  assert.deepEqual([ask(some), ask(all)], [{ k: "C", n: 1 }, { k: "C", n: 1 }]);
  assert.deepEqual([holds(all), holds(skips), ask(skips, LONG).k], [words.toString(), words.toString(), "R"], "nor is it missed where the parts that are cut are left out");

  // On the page: a turn does not wait for it, and all that is not asked by itself does.
  const names = ["first.wasm", "second.wasm", "third.wasm", "fourth.wasm"], stages = files.slice(0, 4), file = tool.staged(stages), ends = stages.map((_, at) => file.length - stages.slice(at + 1).reduce((sum, one) => sum + one.length, 0));
  const others_ = Object.fromEntries(files.slice(4).map((sent, at) => [names[at + 1], sent])), sizes = parts_.map((part) => part.length);
  const said = (more = {}) => ({ engineHalves: { parts: names, bytes: [stages.map((one) => one.length), ...files.slice(4).map((one) => one.length)], turns: [1, 3, 10, 10, 30, 50], cut: 5, opens: true, held: false, ...more } });
  const comes = (bytes_ = file) => { let give, at = 0; return { stream: new ReadableStream({ start(one) { give = one; } }), to(end) { give.enqueue(bytes_.slice(at, at = end)); if (end === bytes_.length) give.close(); } }; };
  const ended = async (one) => { while (!one.told.some((told) => told.held)) await new Promise((next) => setTimeout(next, 5)); };
  {
    const sent = comes(), late = later(), one = thread({ ...others_, "first.wasm": sent.stream, "second.wasm": late.promise }, {}, 1e5);
    one.say(said());
    const world = one.answer("", "/runtime");
    sent.to(ends[0]);
    assert.deepEqual(await world, { k: "C", n: 1 });
    sent.to(ends[1]);
    assert.deepEqual(await one.after(1), { k: "C", n: 2 });
    sent.to(ends[2]);
    assert.deepEqual(await one.after(9), { k: "C", n: 3 });
    const pressed = one.answer(), next = one.after(9);
    assert.equal(await settled(Promise.race([pressed, next])), "waiting");
    sent.to(file.length);
    assert.deepEqual([await pressed, await next], [{ k: "C", n: 4 }, { k: "C", n: 5 }]);
    const further = one.after(10);
    assert.equal(await settled(further), "waiting", "it brings a world no further");
    late.done(files[4]);
    assert.deepEqual(await further, { k: "C", n: 6 });
    await ended(one);
    assert.deepEqual([await one.answer(LONG), one.made.slice(0, 4)], [{ k: "R", n: 7 }, sizes.slice(0, 4)]);
    // A copy, and another engine of the same code, have it as well.
    const { answer: { module } } = await one.post({ fork: "leave", code: true });
    assert.equal(holds(await tool.together(...module)), words.toString());
  }
  // The last of its code is never passed over for it, however soon it comes.
  for (const [more_of, fast] of [[{ opens: false }, 1000], [{}, 1]]) {
    const one = thread({ ...others_, "first.wasm": file }, {}, fast);
    one.say(said(more_of));
    assert.deepEqual([await one.answer("", "/runtime"), await one.after(1)], [{ k: "C", n: 1 }, { k: "C", n: 2 }]);
    await ended(one);
    assert.deepEqual([one.made.slice(0, 3), await one.answer(LONG)], [[sizes[0], sizes[2], sizes[3]], { k: "R", n: 3 }]);
  }
  // Where there are few cores (below) it is not the last stage that has code.
  if (ASIDE) {
    const one = thread({ ...others_, "first.wasm": file }, {}, 1, { ...COMPILES_LATE, hardwareConcurrency: 4 });
    one.say(said());
    assert.deepEqual([await one.answer("", "/runtime"), await one.after(1)], [{ k: "C", n: 1 }, { k: "C", n: 2 }]);
    await ended(one);
    assert.deepEqual([one.codes.map(([size]) => size), await one.answer(LONG)], [[sizes[2], sizes[5]], { k: "R", n: 3 }]);
  }
  const held = thread({ ...others_, "first.wasm": file });
  held.say(said({ held: true, opens: false }));
  assert.deepEqual([await held.after(9), await held.answer(LONG)], [{ k: "C", n: 1 }, { k: "R", n: 2 }]);
  // From an older engine, each of them made of it.
  const elder_ = engineWith({ ...talks, unused: [0, Array(40).fill(1)] }, [low(AT), Buffer.from(words.toString().replace("nobody", "no one"))], [far, TEMPLATE]);
  const back_ = tool.comesBack(its, Buffer.concat([has_, has_, has_, has_]), Uint32Array.from(found.flat())), starts = back_.from(elder_, stretches(make(elder_, bytes)));
  assert.deepEqual([back_.turns, back_.stages, back_.parts.slice(0, 5).map(sha256)], [[...tool.LIMITS.slice(0, 3), tool.LIMITS[2], tool.LIMITS[3]], 4, parts_.slice(0, 5).map(sha256)]);
  const sent = { parts: ["a", "b", "c"], bytes: [starts.slice(0, 4).map((one) => one.length), ...starts.slice(4).map((one) => one.length)], turns: back_.turns, cut: back_.turns.length, versions: back_.parts.map(sha256), from: "elder.wasm" };
  const two = thread({ a: tool.staged(starts.slice(0, 4)), b: starts[4], c: starts[5] }, { "elder.wasm": elder_ });
  two.say(said({ start: { ...sent, held: false } }));
  assert.deepEqual([await two.after(1), await two.answer(LONG)], [{ k: "C", n: 1 }, { k: "R", n: 2 }]);
  await ended(two);
  assert.ok(two.told.at(-1).patched);

  // A lane with such an engine: what is left out is counted on the openings, kept
  // with the counts, and left for engine_delta.mjs.
  const lane = fs.mkdtempSync(path.join(os.tmpdir(), "civvis-later-"));
  try {
    const bank = { settings: { ms: 0 }, seeds: { 5: "a" } }, cache = path.join(lane, "counts"), runs = [];
    fs.writeFileSync(path.join(lane, "civvis.wasm"), bytes);
    for (const [worker, want] of [[WORKER, 4], [WORKER, 4], [WORKER.replace("function dataIn(", "function none(").replaceAll("dataIn(", "none("), 3]]) {
      fs.writeFileSync(path.join(lane, "worker.js"), worker);
      fs.writeFileSync(path.join(lane, "shim.js"), `  const OPENING_BANK = ${JSON.stringify(bank)};\n  const named = (table) => [table.first, table.fifth];\n  ${tool.PLACEHOLDER}\n  ${STARTS}\n`);
      const { table } = await tool.publish(lane, { cache }), left = path.join(lane, tool.FOLDER, tool.LATER);
      assert.deepEqual([table.bytes[0].length, table.cut, table.turns.length, fs.existsSync(left)], [want, want + 1, want + 2, want === 4]);
      if (want === 4) runs.push([table, [...new Uint32Array(new Uint8Array(fs.readFileSync(left)).buffer)]]);
    }
    assert.deepEqual(runs[0], runs[1]);
    assert.deepEqual(runs[0][1], found.flat());
  } finally { fs.rmSync(lane, { recursive: true, force: true }); }
}

// A second part that breaks on its way is asked for again. For one that is
// gone, or is another build's, the whole engine comes, and is asked all the
// first part was; so it is for a first part that is gone.
{
  let tries = 0;
  const one = thread({ "first.wasm": first, get "second.wasm"() { return tries++ ? second : 503; } });
  one.say({ engineHalves: parts() });
  assert.deepEqual(await one.answer(LONG), { k: "R", n: 1 });
  assert.deepEqual(one.told.filter((told) => told.retrying).map(({ behind, attempt, why }) => [behind, attempt, why]),
    [[true, 0, "could not load CIVVIS (503)"]]);
  for (const [sent, why] of [[404, /could not load CIVVIS \(404\)/], [others, /import|CompileError|difference/i]]) {
    // Asked for something it needs the rest for, before the engine is in.
    const whole = later(), two = thread({ "first.wasm": first, "second.wasm": sent, "engine.wasm": whole.promise });
    two.say({ engineHalves: parts() });
    assert.deepEqual([await two.answer(), await two.answer()], [{ k: "C", n: 1 }, { k: "C", n: 2 }]);
    const long = two.answer(LONG), after = two.answer();
    assert.equal(await settled(long), "waiting");
    whole.done(ENGINE);
    assert.deepEqual([await long, await after], [{ k: "R", n: 3 }, { k: "C", n: 4 }]);
    assert.match(two.told.find((told) => told.behind && told.held && told.whole).why, why);
    // Asked for nothing of the kind: it takes over by itself, where that one was.
    const late = later(), three = thread({ "first.wasm": first, "second.wasm": sent, "engine.wasm": late.promise });
    three.say({ engineHalves: parts() });
    assert.deepEqual(await three.answer(), { k: "C", n: 1 });
    late.done(ENGINE);
    while (!three.told.some((told) => told.whole)) await new Promise((next) => setTimeout(next, 5));
    assert.deepEqual([await three.answer(), await three.answer(LONG)], [{ k: "C", n: 2 }, { k: "R", n: 3 }]);
    assert.ok(!three.told.some((told) => told.wanted));
    // The browser said it held both.
    const four = thread({ "first.wasm": first, "second.wasm": sent, "engine.wasm": ENGINE });
    four.say({ engineHalves: parts({ held: true }) });
    assert.deepEqual([await four.answer(LONG), await four.answer()], [{ k: "R", n: 1 }, { k: "C", n: 2 }]);
  }
  const five = thread({ "first.wasm": 404, "engine.wasm": ENGINE });
  five.say({ engineHalves: parts() });
  assert.deepEqual([await five.answer(LONG), await five.answer()], [{ k: "R", n: 1 }, { k: "C", n: 2 }]);
  assert.deepEqual(five.told.at(-1), { attempt: 0, done: true, held: true });
  // None of it is to be had.
  const six = thread({ "first.wasm": first, "second.wasm": 404, "engine.wasm": 404 });
  six.say({ engineHalves: parts() });
  assert.deepEqual(await six.answer(), { k: "C", n: 1 });
  assert.match(await six.answer(LONG), /could not load CIVVIS \(404\)/);
}

// The next build's engine is made of the parts of this one's a browser holds.
{
  const next = Uint8Array.from(ENGINE);
  next[next.length - 2] = 0x32;
  const cached = { "first.wasm": first, "second.wasm": second }, one = thread({ "delta.bin": make(ENGINE, next) }, cached);
  one.say({ engineFrom: { held: ["first.wasm", "second.wasm"], delta: "delta.bin" } });
  const got = await one.post({ ...asked(), wasmUrl: `engine.wasm?v=${sha256(next)}` });
  assert.ok(got.ok, got.error);
  assert.deepEqual(one.told.at(-1), { attempt: 0, done: true, patched: true });
  assert.ok(!one.fetched.some(([name]) => name === "engine.wasm"));
}

// A browser that holds an older engine, whole or in parts, plays on this one's
// first part made of it, and goes on with the next that is cut, and with all
// the rest in one.
const elder = engineWith({ ...FUNCTIONS, unused: [0, Array(40).fill(1)], common: [1, [...FUNCTIONS.common[1].slice(0, -3), 0x01, ...ANSWER]] });
const back = tool.comesBack(engine, Buffer.concat([has, more_])), lies = stretches(make(elder, ENGINE)), toEach = back.from(elder, lies), [toFirst, toSecond, toThird] = toEach;
{
  const apply = (before, sent) => vm.runInNewContext(`${/function applyEngineDelta[^]*?\n}\n/.exec(WORKER)[0]}; applyEngineDelta`)(before, sent);
  assert.deepEqual(Buffer.from(back.parts[0]), Buffer.from(first), "the first part is the one a first visit has");
  assert.deepEqual(Buffer.from(back.parts[1]), Buffer.from(four.parts[1]), "and so is the second");
  toEach.forEach((sent, at) => {
    assert.deepEqual(Buffer.from(apply(Buffer.concat([elder, ...back.parts.slice(0, at)]), sent)), Buffer.from(back.parts[at]));
    assert.ok(sent.length < back.parts[at].length);
  });
  assert.deepEqual(Buffer.from(whole(...back.parts)), Buffer.from(ENGINE), "they are the engine");
  assert.deepEqual([back.turns, tool.comesBack(engine, has).turns], [tool.LIMITS.slice(2, 4), tool.LIMITS.slice(3, 4)]);

  const start = (more = {}) => ({ parts: ["to-first", "to-second", "to-third"], bytes: toEach.map((sent) => sent.length), turns: [10, 30], cut: 2, held: false,
    versions: back.parts.map(sha256), from: "elder.wasm", ...more });
  const zip = (bytes) => new Uint8Array(zlib.gzipSync(bytes));
  const olderEngine = tool.engineOf(elder), elders = tool.halved(olderEngine, new Uint8Array(8), [new Uint8Array(olderEngine.begins.length).fill(1)]).files;
  for (const [held, more, pack] of [[{ "elder.wasm": elder }, {}, (one) => one], [{ a: elders[0], b: elders[1] }, { from: ["a", "b"] }, zip]]) {
    const rest = later(), one = thread({ "to-first": pack(toFirst), "to-second": rest.promise, "to-third": pack(toThird) }, held);
    one.say({ engineFrom: { held: more.from ?? "elder.wasm", delta: "whole.bin" } });
    one.say({ engineHalves: parts({ start: start(more) }) });
    assert.deepEqual([await one.answer(), await one.after(9)], [{ k: "C", n: 1 }, { k: "C", n: 2 }]);
    const next = one.after(10);
    assert.equal(await settled(next), "waiting", "a turn the first part was not made for");
    rest.done(pack(toSecond));
    assert.deepEqual([await next, await one.answer(LONG)], [{ k: "C", n: 3 }, { k: "R", n: 4 }]);
    await allIn(one);
    assert.deepEqual(one.told.filter((told) => told.held), [{ behind: true, attempt: 0, held: true, patched: true }]);
    assert.deepEqual(one.fetched.filter(([, cache]) => cache === "default").map(([name]) => name), ["to-first", "to-second", "to-third"]);
    // A copy of it plays on.
    const { answer: { module, memory } } = await one.post({ fork: "leave" }), copy = thread({});
    assert.ok((await copy.post({ fork: "adopt", module, memory })).ok);
    assert.deepEqual(await copy.answer(LONG), { k: "R", n: 5 });
  }
  // In a browser that keeps its code for the next page the whole engine is made of the
  // older one in place of the later ones, if the line brings what it takes in time. Its
  // file the page fetches afterwards.
  const url = `engine.wasm?v=${sha256(ENGINE)}`, chromium = ASIDE ? COMPILES_LATE : { userAgentData: {} };
  const plays_ = async (one) => {
    let n = 0;
    const go = async (extra = "") => JSON.parse(Buffer.from((await one.post({ ...asked(extra), path: "/state?have=1:2:0:0", wasmUrl: url })).answer).toString("utf8"));
    do {
      assert.deepEqual(await go(), { k: "C", n: n = (n + 1) % 10 });
      await new Promise((next) => setTimeout(next, 1));
    } while (!one.told.some((told) => told.held));
    assert.deepEqual([await go(LONG), await go()], [{ k: "R", n: (n + 1) % 10 }, { k: "C", n: (n + 2) % 10 }]);
    return (await one.post({ fork: "leave", code: true })).answer.module;
  };
  const delta = make(elder, ENGINE), each = ["to-first", "to-second", "to-third"];
  for (const [navigator, asks, more, took = 0] of [[chromium, ["to-first", "delta.bin"], {}], [chromium, ["to-first", "delta.bin", "to-second"], {}, 200], [chromium, each, {}, 400], [{}, each, {}],
    [{ ...chromium, connection: { saveData: true } }, each, {}], [chromium, each, { delta: undefined }], [chromium, each, { lay: true }],
    [chromium, [...each, "delta.bin"], { sends: 404 }], [chromium, [...each, "delta.bin"], { sends: make(elder, other) }]]) {
    let at = 0;
    const { sends = delta, lay, ...says } = more, held = { "elder.wasm": elder }, whole = !each.every((name) => asks.includes(name)), first = later();
    const one = thread({ "to-first": first.promise, "to-second": toSecond, "to-third": toThird, "delta.bin": sends }, held, 1, navigator, { clock: () => at, lay });
    one.say({ engineHalves: parts({ start: start({ delta: "delta.bin", ...says }) }) });
    const playing = plays_(one);
    await settled(playing, 10);
    at = took;
    first.done(toFirst);
    const module = await playing;
    assert.equal(module instanceof WebAssembly.Module, whole, "one module, as the file is");
    assert.deepEqual(one.told.filter((told) => told.held), [{ behind: true, attempt: 0, held: true, patched: true }], "the page knows that its file is still to come");
    assert.deepEqual(one.fetched.filter(([, cache]) => cache === "default").map(([name]) => name).sort(), [...asks].sort(), `${took} ${Object.keys(more)}`);
    if (!whole) continue;
    held["engine.wasm"] = ENGINE;
    one.say({ engineHeld: url });
    await settled(new Promise(() => {}), 30);
    assert.deepEqual(one.told.at(-1), { codeKept: true });
  }
  // Its code is made before the world needs it, and the world plays on where it is for as
  // long as it can, or for a while.
  for (const far of ASIDE ? [true, false] : []) {
    const waits = [], one = thread({ "to-first": toFirst, "delta.bin": delta }, { "elder.wasm": elder }, 1, chromium, { clock: () => 0, warm: (run) => waits.push(run) });
    const go = async (extra = "", turn = 2) => JSON.parse(Buffer.from((await one.post({ ...asked(extra), path: `/state?have=1:${turn}:0:0`, wasmUrl: url })).answer).toString("utf8"));
    one.say({ engineHalves: parts({ start: start({ delta: "delta.bin" }) }) });
    let n = 0;
    for (let more = 3, most = 200; more && most--; more -= waits.length) {
      assert.deepEqual(await go(), { k: "C", n: n = (n + 1) % 10 });
      await new Promise((next) => setTimeout(next, 5));
    }
    assert.deepEqual([waits.length, one.told.some((told) => told.held)], [1, false], "it is ready, and waits");
    if (far) assert.deepEqual(await go("", 10), { k: "C", n: n = (n + 1) % 10 }, "a turn the first part was not made for");
    else waits[0]();
    await settled(new Promise(() => {}), 30);
    assert.deepEqual([one.told.some((told) => told.held), await go(LONG)], [true, { k: "R", n: (n + 1) % 10 }]);
  }
  // The difference to the first part alone, and from there the parts a first
  // visit takes, each the difference from those before it and not from the older
  // engine: as they come it plays on, and has all that the engine has.
  const names = ["second.wasm", "third.wasm", "fourth.wasm"], sizes = four.files.slice(1).map((sent) => sent.length);
  const alone = (more = {}) => start({ parts: ["to-first", ...names], bytes: [toFirst.length, ...sizes], turns: [10, 30, 50], versions: [sha256(back.parts[0])], ...more });
  const ordinary = Object.fromEntries(names.map((name, at) => [name, four.files[at + 1]]));
  for (const [held, more, pack] of [[{ "elder.wasm": elder }, {}, (one) => one], [{ a: elders[0], b: elders[1] }, { from: ["a", "b"] }, zip]]) {
    const rest = later(), one = thread({ ...ordinary, "to-first": pack(toFirst), "second.wasm": rest.promise }, held);
    one.say({ engineHalves: parts({ start: alone(more) }) });
    assert.deepEqual([await one.answer(), await one.after(9)], [{ k: "C", n: 1 }, { k: "C", n: 2 }]);
    const next = one.after(10);
    assert.equal(await settled(next), "waiting", "a turn the first part was not made for");
    rest.done(four.files[1]);
    assert.deepEqual([await next, await one.answer(LONG)], [{ k: "C", n: 3 }, { k: "R", n: 4 }]);
    await allIn(one);
    assert.deepEqual(one.told.filter((told) => told.held || told.unpatched), [{ behind: true, attempt: 0, held: true, patched: true }]);
    assert.deepEqual(one.fetched.filter(([, cache]) => cache === "default").map(([name]) => name), ["to-first", ...names]);
  }
  // It is not the first part, or the older engine is gone: a first visit's own.
  for (const [held, more] of [[{}, {}], [{ "elder.wasm": elder }, { versions: ["00"] }]]) {
    const one = thread({ ...ordinary, "to-first": toFirst, "first.wasm": first }, held);
    one.say({ engineHalves: { ...parts({ start: alone(more) }), parts: ["first.wasm", ...names], bytes: [first.length, ...sizes], turns: [10, 30, 50], cut: 2 } });
    assert.deepEqual([await one.answer(), await one.answer(LONG)], [{ k: "C", n: 1 }, { k: "R", n: 2 }]);
    assert.ok(one.told.some((told) => told.unpatched) && !one.told.some((told) => told.patched));
  }
  // The older engine is in the cache no more, or the difference is another's:
  // the parts a first visit takes. A later one is: the whole engine.
  for (const [sends, held, more] of [[{}, {}, {}], [{ "to-first": 404 }, null, {}], [{ "to-first": toSecond }, null, {}],
    [{}, null, { versions: ["00", "00", "00"] }]]) {
    const one = thread({ "to-first": toFirst, "to-second": toSecond, "to-third": toThird, "first.wasm": first, "second.wasm": second, ...sends }, held ?? { "elder.wasm": elder });
    one.say({ engineHalves: parts({ start: start(more) }) });
    assert.deepEqual([await one.answer(), await one.answer(LONG)], [{ k: "C", n: 1 }, { k: "R", n: 2 }]);
    await allIn(one);
    assert.ok(one.told.some((told) => told.unpatched) && !one.told.some((told) => told.patched));
    assert.deepEqual(one.told.filter((told) => told.held), [{ behind: true, attempt: 0, held: true }]);
  }
  for (const [sent, versions] of [[404, start().versions], [toSecond, [start().versions[0], "00", start().versions[2]]]]) {
    const one = thread({ "to-first": toFirst, "to-second": sent, "to-third": toThird, "engine.wasm": ENGINE }, { "elder.wasm": elder });
    one.say({ engineHalves: parts({ start: start({ versions }) }) });
    assert.deepEqual([await one.answer(), await one.answer(LONG)], [{ k: "C", n: 1 }, { k: "R", n: 2 }]);
    assert.ok(one.told.some((told) => told.behind && told.whole && told.held));
  }
}

// The parts brought and their code made on threads of their own ("code made
// aside"). All that is above is checked so as well, by `--aside`.
if (ASIDE) {
  const [a, b, c, d] = four.files, sends = { "a.wasm": a, "b.wasm": b, "c.wasm": c, "d.wasm": d }, names = Object.keys(sends);
  const said = (more = {}) => ({ engineHalves: { parts: names, bytes: [a.length, b.length, 1e9, 1e9], turns: [3, 5, 7], cut: 2, held: false, ...more } });
  const does = (one) => one.threads.map((its) => its.does), wants = (one) => one.told.filter((told) => told.wanted !== undefined).map((told) => told.wanted);
  // One that is in is put to work when its code is made, and the world goes on
  // meanwhile; or when it can go no further without, and then nobody is told
  // that anything waits. (`slow` keeps the word that it is made.)
  for (const at_last of [false, true]) {
    const slow = later(), third = later(), one = thread({ ...sends, "c.wasm": third.promise }, {}, 1, COMPILES_LATE, { slow: slow.promise });
    one.say(said());
    assert.deepEqual([await one.after(1), await settled(new Promise(() => {})), await one.after(2)], [{ k: "C", n: 1 }, "waiting", { k: "C", n: 2 }]);
    const before = vm.runInContext("behind.turns[0]", one.context);
    if (!at_last) {
      slow.done();
      await settled(new Promise(() => {}), 30);
    }
    assert.deepEqual([before, vm.runInContext("behind.turns[0]", one.context)], [3, at_last ? 3 : 5], "the part is put to work once its code is made");
    third.done(c);
    assert.deepEqual([await one.after(4), wants(one)], [{ k: "C", n: 3 }, []]);
    slow.done();
    await allIn(one);
    assert.deepEqual([await one.answer(LONG), await one.after(9)], [{ k: "R", n: 4 }, { k: "C", n: 5 }]);
    assert.deepEqual([does(one), one.fetched.map(([name]) => name)], [["hand", "poke", "poke"], names], "one brings them, and one makes the code of each that is an engine");
    const [[, , of_b]] = one.codes;
    assert.deepEqual(one.codes, [[four.parts[1].length, null, of_b], [four.parts[2].length, of_b, of_b]], "the whole engine has what the one before it was found to want");
  }
  // (Nor is it the next that lets it go: that is still to come.)
  {
    const slow = later(), third = later(), one = thread({ ...sends, "c.wasm": third.promise }, {}, 1, COMPILES_LATE, { slow: slow.promise });
    one.say(said({ cut: 1, bytes: [a.length, b.length, 1, 1] }));
    assert.deepEqual([await one.after(1), await settled(new Promise(() => {})), await one.after(4), wants(one)], [{ k: "C", n: 1 }, "waiting", { k: "C", n: 2 }, []]);
    slow.done();
    third.done(c);
    await allIn(one);
  }
  // A request that needs all of it waits for the code of none of them, and no
  // more does a copy or an engine from the beginning.
  {
    const slow = later(), one = thread(sends, {}, 1, COMPILES_LATE, { slow: slow.promise });
    one.say(said());
    assert.deepEqual([await one.answer(), await one.answer(LONG), await one.answer()], [{ k: "C", n: 1 }, { k: "R", n: 2 }, { k: "C", n: 3 }]);
    for (const fork of ["leave", "fresh"]) {
      const other = thread(sends, {}, 1, COMPILES_LATE, { slow: slow.promise });
      other.say(said());
      assert.deepEqual(await other.answer(), { k: "C", n: 1 });
      assert.equal((await other.post({ fork })).ok, true, fork);
    }
    slow.done();
  }
  // The next is asked for with one that will be passed over, and only then.
  for (const [bytes, together] of [[[1e9, 2, 3, 4], true], [[a.length, b.length, 1e9, 4], false]]) {
    const second_ = later(), one = thread({ ...sends, "b.wasm": second_.promise });
    one.say(said({ bytes, turns: [30, 30, 30] }));
    await one.answer();
    await settled(new Promise(() => {}), 30);
    assert.deepEqual(one.fetched.map(([name]) => name), names.slice(0, together ? 3 : 2));
    second_.done(b);
    await allIn(one);
    assert.deepEqual([one.fetched.map(([name]) => name), await one.answer(LONG)], [names, { k: "R", n: 2 }], "and each once");
  }
  // No such thread in a browser that compiles all of it beforehand, on a
  // computer that runs no more than two, or where there is none to be had. One
  // that stops before a world plays leaves it to the engine's, and one that
  // stops later to the whole engine.
  const none = () => class { constructor() { throw new Error("no thread"); } };
  const stops = (after) => (Worker) => class extends Worker {
    constructor(href) { super(href); setTimeout(() => { if (this.its.does !== "hand") return; this.terminate(); this.onerror({ message: "it stopped" }); }, after); }
  };
  for (const [navigator, WorkerToo] of [[{}], [{ hardwareConcurrency: 8 }], [{ userAgentData: {}, hardwareConcurrency: 2 }], [{ userAgentData: {} }], [COMPILES_LATE, none], [COMPILES_LATE, stops(0)]]) {
    const one = thread(sends, {}, 1, navigator, WorkerToo ? { WorkerToo } : {});
    one.say(said());
    assert.deepEqual([await one.answer(), await one.answer(LONG)], [{ k: "C", n: 1 }, { k: "R", n: 2 }]);
    await allIn(one);
    assert.deepEqual([does(one).filter((what) => what === "hand").length, one.told.some((told) => told.whole)], [WorkerToo && WorkerToo !== none ? 1 : 0, false]);
  }
  {
    const one = thread({ ...sends, "b.wasm": later().promise, "engine.wasm": ENGINE }, {}, 1, COMPILES_LATE, { WorkerToo: stops(60) });
    one.say(said());
    assert.deepEqual([await one.answer(), await one.answer(LONG), await one.answer()], [{ k: "C", n: 1 }, { k: "R", n: 2 }, { k: "C", n: 3 }]);
    assert.match(one.told.find((told) => told.whole).why, /it stopped/);
  }
  // What is called: each function the first had not or had less of, the longest
  // first, or those it is told; on a memory that is empty and stays as small as
  // it is, which every number it is given lies beyond.
  const heard = [], { context } = thread({}, {}, 1, {}, { above: { hears: (data) => heard.push(data), codes: [] } }), [start, next, whole_] = four.parts, body = (part, which) => lengths(part)[which];
  const bodyOf = (part, which) => {
    const code = new Reader(part, sections(part).find((one) => one.id === 10).from);
    code.number();
    for (; ; which--) { const size = code.number(); if (!which) return part.subarray(code.at, code.at + size); code.at += size; }
  };
  assert.equal(four.parts.length, 4);
  const changed = [...lengths(start).keys()].filter((which) => !Buffer.from(bodyOf(start, which)).equals(Buffer.from(bodyOf(next, which)))), { wants: found, bytes, first: of_first } = context.pokable(next, start, null), takes = [...of_first];
  assert.ok(changed.length > 1 && changed.length < lengths(start).length, String(changed));
  assert.deepEqual([...found], changed);
  assert.ok(WebAssembly.validate(bytes));
  assert.deepEqual(takes.map(({ kind }) => kind).sort(), WebAssembly.Module.imports(new WebAssembly.Module(next)).map(({ kind }) => kind).sort());
  for (const [part, only, count] of [[next, null, changed.length], [whole_, [...found], changed.length], [whole_, [changed[0]], 1]]) {
    const code = context.pokable(part, start, only), runs = await alone(start), { pokes, ...others_ } = await alone(code.bytes, { first: runs }), plain_ = await alone(part, { first: runs });
    assert.equal(pokes.length, count);
    assert.deepEqual(Object.keys(others_), Object.keys(plain_), "nothing else is another");
    const order = Array.from({ length: count }, (_, at) => body(part, Number(pokes.get(at).name)));
    assert.deepEqual(order, [...order].sort((one, other) => other - one));
  }
  {
    const seen = [], called = [], given = [];
    context.WebAssembly = Object.create(WebAssembly, { instantiate: { value: async (module, { first: has_ }) => {
      seen.push(has_);
      const { exports } = await WebAssembly.instantiate(module, { first: has_ });
      return { exports: { pokes: { length: exports.pokes.length, get: (at) => (...numbers) => { called.push(at); given.push(...numbers); return exports.pokes.get(at)(...numbers); } } } };
    } } });
    await context.poke({ module: new WebAssembly.Module(bytes), first: of_first });
    const memory = Object.values(seen[0]).find((one) => one instanceof WebAssembly.Memory), end = memory.buffer.byteLength;
    assert.deepEqual(heard.map(({ poked }) => poked), [true]);
    assert.deepEqual(called, changed.map((_, at) => at), "each once, whatever becomes of the one before it");
    assert.ok(given.length && given.every((one) => one === String(end)));
    assert.throws(() => memory.grow(1), RangeError);
    assert.deepEqual(Object.values(seen[0]).filter((one) => one instanceof WebAssembly.Global).map((one) => Number(one.value) <= 0), takes.filter(({ kind }) => kind === "global").map(() => true), "its stack is at 0, or below");
  }
}

// ------------------------------------------------------------------- publishing

{
  const lane = fs.mkdtempSync(path.join(os.tmpdir(), "civvis-halves-")), read = (name) => fs.readFileSync(path.join(lane, name));
  const shim = `  const OPENING_BANK = null;\n  const named = (table) => [table.first, table.fifth];\n  ${tool.PLACEHOLDER}\n`;
  try {
    fs.writeFileSync(path.join(lane, "civvis.wasm"), ENGINE);
    fs.writeFileSync(path.join(lane, "worker.js"), WORKER);
    // This engine has no worlds to play: it is asked, and has no turns to go on to.
    const world = { seed: 1, play: (ask_) => ask_("GET", "/n") };
    fs.writeFileSync(path.join(lane, "shim.js"), shim);
    const cache = path.join(lane, "counts");
    const made = await tool.publish(lane, { cache, worlds: [world, { ...world, seed: 2 }] });
    assert.ok(!fs.existsSync(cache), "caller-supplied worlds never share a lane's counts");
    const table = JSON.parse(/const ENGINE_HALVES = (.*);$/m.exec(read("shim.js").toString("utf8"))[1]);
    assert.deepEqual(table, made.table);
    assert.deepEqual([Object.keys(table), table.turns, table.cut], [["first", "second", "third", "fourth", "bytes", "turns", "cut", "whole"], tool.LIMITS.slice(0, 5), 4]);
    const sent = [table.first, table.second, table.third, table.fourth].map((address) => {
      const [, name, version] = /^(assets\/engine-halves\/[0-9a-f]{16}\.bin)\?v=([0-9a-f]{64})$/.exec(address), bytes = new Uint8Array(read(name));
      assert.equal(sha256(bytes), version);
      assert.ok(name.includes(version.slice(0, 16)));
      return bytes;
    });
    const inOne = stagesOf(sent[0]);
    assert.deepEqual([inOne.length, table.bytes], [tool.STAGES, [inOne.map((stage) => stage.length), ...sent.slice(1).map((bytes) => bytes.length)]]);
    assert.deepEqual(Buffer.from(whole(...sent)), Buffer.from(ENGINE));
    assert.deepEqual(read("civvis.wasm"), Buffer.from(ENGINE), "the engine itself is as it was");
    // What the parts that are cut have is left for engine_delta.mjs, on a page
    // that knows what that makes of it.
    const left = path.join(lane, tool.FOLDER, tool.STRETCHES);
    assert.ok(!fs.existsSync(left));
    fs.writeFileSync(path.join(lane, "shim.js"), `${shim}  ${STARTS}\n`);
    await tool.publish(lane, { worlds: [world, { ...world, seed: 2 }] });
    const starts_ = tool.comesBack(engine, new Uint8Array(fs.readFileSync(left)));
    assert.deepEqual([starts_.parts.length, Buffer.from(starts_.parts[0])], [5, Buffer.from(inOne[0])]);
    // That step, against a site that serves the older engine: the lane has the
    // three differences beside the whole one, the first of them in stages, and
    // nothing left over.
    const server = http.createServer((request, response) => {
      response.writeHead(200, { "Content-Type": request.url === "/civvis.wasm" ? "application/wasm" : "text/html" });
      response.end(request.url === "/civvis.wasm" ? elder : "<!doctype html>");
    });
    await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
    try {
      const site = new URL(`http://127.0.0.1:${server.address().port}/`), ready = read("shim.js").toString("utf8") + `  ${differences.PLACEHOLDER}\n`;
      const kept = fs.readFileSync(left);
      for (const [ceiling, page, starts] of [[Infinity, ready, 1], [Infinity, ready.replace(STARTS, ""), 0], [Infinity, ready, null], [100, ready, 0]]) {
        if (starts === null) fs.rmSync(left, { force: true }); else fs.writeFileSync(left, kept);
        fs.writeFileSync(path.join(lane, "shim.js"), page);
        const said = [];
        await differences.publish(lane, site, { ceiling, say: (line) => said.push(line) });
        assert.ok(!fs.existsSync(left), "nothing is left for the site");
        const shim_ = read("shim.js").toString("utf8"), told = /const ENGINE_STARTS = (.*);/.exec(shim_);
        const files = fs.existsSync(path.join(lane, differences.FOLDER)) ? fs.readdirSync(path.join(lane, differences.FOLDER)) : [], id = sha256(elder).slice(0, 16);
        assert.equal(files.filter((name) => /\.(?:first|second|third)\.bin\.gz$/.test(name)).length, starts ? 3 : 0, said.join("\n"));
        if (!starts) { assert.ok(!told || told[1] === "null", said.join("\n")); continue; }
        const table = JSON.parse(told[1]), { parts: names, bytes } = table.from[sha256(elder)];
        assert.deepEqual([table.turns, table.versions, Object.keys(table.from)], [tool.LIMITS.slice(0, 4), starts_.parts.map(sha256), [sha256(elder)]]);
        assert.equal(table.cut, 4);
        const packed = names.map((address, at) => {
          const [, name, version] = /^assets\/engine-deltas\/(.*)\?v=([0-9a-f]{16})$/.exec(address), file = fs.readFileSync(path.join(lane, differences.FOLDER, name));
          assert.deepEqual([name, sha256(file).slice(0, 16)], [`${id}.${["first", "second", "third"][at]}.bin.gz`, version]);
          return file;
        });
        const [ours, ...others_] = packed.map((file) => new Uint8Array(zlib.gunzipSync(file)));
        assert.deepEqual([stagesOf(ours), ...others_].map((file) => Array.isArray(file) ? file.map((stage) => stage.length) : file.length), bytes);
        assert.ok(shim_.includes(sha256(elder)) && /ENGINE_DELTAS = \{"/.test(shim_), "beside the whole difference");
        // A page is given them, and plays.
        const one = thread(Object.fromEntries(names.map((name, at) => [name.split("?")[0], packed[at]])), { "elder.wasm": elder });
        one.say({ engineHalves: parts({ start: { parts: names, bytes, turns: table.turns, cut: table.cut, versions: table.versions, held: false, from: "elder.wasm" } }) });
        assert.deepEqual([await one.answer(), await one.answer(LONG)], [{ k: "C", n: 1 }, { k: "R", n: 2 }]);
        assert.ok(one.told.some((told_) => told_.patched) && !one.told.some((told_) => told_.unpatched));
      }
      // With no room for the whole difference it has the one to the first part
      // alone, on a page that knows of such, and is kept for the next build.
      for (const [page, has_] of [[`${ready}  ${differences.FIRSTS}\n`, true], [ready, false]]) {
        fs.writeFileSync(left, kept);
        fs.writeFileSync(path.join(lane, "shim.js"), page);
        const made = await differences.publish(lane, site, { ceiling: Infinity, budget: 0 }), id = sha256(elder).slice(0, 16);
        const files = fs.readdirSync(path.join(lane, differences.FOLDER)).filter((name) => !name.endsWith(".br")).sort();
        assert.deepEqual(files, [`${id}.engine.gz`, ...has_ ? [`${id}.first.bin.gz`] : [], "index.json"]);
        assert.deepEqual([made.deltas, made.starts, made.history[""]], [{}, {}, [sha256(elder)]]);
        const told = /const ENGINE_FIRSTS = (.*);/.exec(read("shim.js").toString("utf8"));
        assert.ok(!read("shim.js").includes("ENGINE_STARTS = {"));
        if (!has_) { assert.equal(told, null); continue; }
        const packed = fs.readFileSync(path.join(lane, differences.FOLDER, `${id}.first.bin.gz`)), sent = zlib.gunzipSync(packed);
        assert.deepEqual(JSON.parse(told[1]), { versions: starts_.parts.slice(0, tool.STAGES).map(sha256), from: { [id]: [sha256(packed).slice(0, 16), stagesOf(sent).map((stage) => stage.length)] } });
      }
      // One no smaller than the first part itself is not worth a file.
      fs.writeFileSync(left, kept);
      fs.writeFileSync(path.join(lane, "shim.js"), `${ready}  ${differences.FIRSTS}\n`);
      assert.deepEqual((await differences.publish(lane, site, { ceiling: 100, budget: 0 })).firsts, {});
      assert.ok(read("shim.js").includes("const ENGINE_FIRSTS = null;"));
    } finally { server.close(); }

    // Two publishes of the same opening. Worker threads read the bank just as
    // they do on the site. The small engine answers without advancing a turn.
    let shim_of = shim;
    const run = async (hit, { seed = 5, bytes = ENGINE, dir = cache } = {}) => {
      const bank = { settings: { ms: 0 }, seeds: { [seed]: "a" } };
      fs.writeFileSync(path.join(lane, "shim.js"), shim_of.replace("BANK = null", "BANK = " + JSON.stringify(bank)));
      fs.writeFileSync(path.join(lane, "civvis.wasm"), bytes);
      const log = [], result = await tool.publish(lane, { cache: dir, say: (line) => log.push(line) });
      assert.equal(log.some((line) => line.includes("reusing opening counts")), hit);
      return { result, shim: read("shim.js"), parts: tool.PARTS.filter((part) => result.table[part]).map((part) => new Uint8Array(read(result.table[part].split("?")[0]))) };
    };
    const cold = await run(false);
    assert.deepEqual(await run(true), cold);
    const [entry] = fs.readdirSync(cache), file = path.join(cache, entry), good = fs.readFileSync(file);
    const changed = Buffer.from(good);
    changed[changed.length - 1] ^= 1;
    fs.writeFileSync(file, changed);
    assert.deepEqual(await run(false), cold, "a flipped bit is a miss");
    assert.deepEqual(fs.readFileSync(file), good);
    await run(false, { seed: 6 });
    await run(false, { bytes: other });
    assert.equal(fs.readdirSync(cache).length, 3);
    assert.deepEqual(await run(false, { dir: file }), cold, "unwritable storage still publishes");
    assert.deepEqual([cold.result.table.turns, Object.keys(cold.result.table)], [tool.LIMITS.slice(0, 5), ["first", "second", "third", "fourth", "bytes", "turns", "cut", "whole"]]);
    // A thread that knows of no stages has the first part in one: what an
    // opening runs by the third of the limits.
    fs.writeFileSync(path.join(lane, "worker.js"), WORKER.replace("sent.flatMap(stagesOf)", "sent").replace("function stagesOf(", "function none("));
    const five = await run(true);
    assert.deepEqual([five.result.table.turns, five.result.table.bytes.map(Number.isInteger), five.result.table.cut], [tool.LIMITS.slice(2, 5), [true, true, true, true], 2]);
    assert.ok(WebAssembly.validate(five.parts[0]));
    assert.deepEqual(Buffer.from(whole(...five.parts)), Buffer.from(ENGINE));
    // And a page that knows of no fifth part has one that is cut, to the
    // fourth of the limits, as it was before there were two.
    const knows = shim, run_ = async (page) => { shim_of = page; const made = await run(false); shim_of = knows; return made; };
    const one = await run_(shim.replace("table.fifth", "table.fourth"));
    assert.deepEqual([one.result.table.turns, Object.keys(one.result.table)], [tool.LIMITS.slice(3, 5), ["first", "second", "third", "bytes", "turns"]]);
    assert.deepEqual(Buffer.from(whole(...one.parts)), Buffer.from(ENGINE));
    // A lane of an older revision, whose thread takes whole functions only:
    // in three parts, or in two whose page knows of no turns.
    const now = /function wholeEngine\(\.\.\.sent\) \{[^]*?const \[first, \.\.\.later\] = modules;/;
    assert.match(WORKER, now);
    for (const [takes, keys] of [["function wholeEngine(first, ...later) {", ["first", "second", "bytes", "turns"]],
      ["function wholeEngine(first, second) {\n  const later = [second];", ["first", "second", "bytes"]]]) {
      fs.writeFileSync(path.join(lane, "worker.js"), WORKER.replace(now, takes));
      const before = await run(true);
      assert.deepEqual(Object.keys(before.result.table), keys);
      assert.deepEqual(before.result.table.turns, keys[3] && [tool.LIMITS[3]]);
      assert.ok(before.parts.every((part) => WebAssembly.validate(part)));
      assert.deepEqual(Buffer.from(whole(...before.parts)), Buffer.from(ENGINE));
    }
    fs.writeFileSync(path.join(lane, "worker.js"), "function wholeEngine() { return new Uint8Array(); }");
    await assert.rejects(run(true), /worker.js does not make the engine/, "a hit still checks the worker");
    fs.writeFileSync(path.join(lane, "worker.js"), WORKER);
    // A lane whose page or thread knows nothing of parts has none.
    fs.writeFileSync(path.join(lane, "shim.js"), "nothing of parts\n");
    assert.equal(await tool.publish(lane, { worlds: [world] }), null);
    assert.ok(!fs.existsSync(path.join(lane, tool.FOLDER)));
  } finally {
    fs.rmSync(lane, { recursive: true, force: true });
  }
}
// The worlds that are counted are the bank's: each page's, asked as that page
// asks, watched where that page watches and played a little where it plays.
{
  const preset = (spectate) => JSON.stringify({ spectate, force: true });
  const bank = { settings: { ms: 0, between_game_countdown_ms: 5000 }, engine_pace: 0, seeds: { 5: "a", 6: "b" },
    modes: { fronts: { preset: preset(true), at: "c-", seeds: { 9: "d" }, view: 3 }, play: { preset: preset(false), at: "e-", seeds: { 4: "f" } } } };
  const worlds = tool.openingsOf(`  const OPENING_BANK = ${JSON.stringify(bank)};\n`), turns = tool.WATCHED_TURNS;
  assert.deepEqual(worlds.map(({ page, seed, turns: watched }) => [page, seed, watched]),
    [["", 5, turns], ["", 6, turns], ["", 5, turns], ["fronts", 9, turns], ["play", 4, 0]]);
  const saidOf = (world) => { const said = []; world.play((method, target, body) => said.push([`${method} ${target.split("?")[0]}`, body])); return said; };
  // The front page draws its map from the file, asks for its marks and goes on
  // from the turn the file has; one whose file did not come asks for the world
  // and the rules.
  const reads = (world) => { const targets = []; world.play((_, target) => targets.push(target)); return targets; };
  assert.deepEqual(reads(worlds[0]).slice(-2), ["/gene-program", "/state?painted=&viewer=h&think=0&planet=1&baked=5:1:0:0"]);
  const went = [], ask_ = (method, target) => { went.push(target); return { seed: 5, turn: 2 + went.filter((one) => one.startsWith("/state?have")).length - 1, frame_sequence: 7 }; };
  assert.equal(tool.watched(ask_, 1, "&sight=tiles", worlds[0].play(() => 0)), 1);
  assert.deepEqual(went.splice(0), ["/live-pause", "/spectator-status"], "a world is made, and asked for no turn");
  assert.equal(tool.watched(ask_, 3, "&sight=tiles", worlds[0].play(() => 0)), 3);
  assert.deepEqual(went.slice(2), ["/state?have=5:1:0:0", "/state?have=5:2:0:7&sight=tiles"]);
  // A page that asks for the units' next turns has the engine play ahead with
  // every turn it asks for, and its opening's marks without (`withoutPaths`).
  for (const [said, marks] of [["`&paths=${paths}` withoutPaths", ""], ["`&paths=${paths}`", "&paths=1"]]) {
    const ahead = tool.openingsOf(`  const OPENING_BANK = ${JSON.stringify(bank)};\n${said}`);
    assert.ok(ahead.every((world) => world.ahead === "&paths=1") && worlds.every((world) => world.ahead === ""));
    assert.equal(reads(ahead[0]).at(-1), `/state?painted=&viewer=h&think=0${marks}&planet=1&baked=5:1:0:0`);
    assert.deepEqual(reads(ahead[2]).slice(-2), ["/state?painted=&viewer=h&think=0&paths=1&planet=1", "/rules"]);
    went.length = 0;
    tool.watched(ask_, 3, "&sight=tiles", ahead[0].play(() => 0), () => {}, ahead[0].ahead);
    assert.deepEqual(went.slice(2), ["/state?have=5:1:0:0&paths=1", "/state?have=5:2:0:7&sight=tiles&paths=1"]);
  }
  // What is counted is what the page asks, by its own code: on 2026-12-31 it had
  // begun to ask for the units' next turns, the engine's first part had none of
  // the code for that, and every first visit stopped at its first turn until the
  // whole engine was in. And what it asks is let through on the first stages.
  {
    const app = fs.readFileSync(new URL("../web/assets/app.js", import.meta.url), "utf8"), shim = fs.readFileSync(new URL("shim.js", import.meta.url), "utf8");
    const only = (text, what) => { const all = [...text.matchAll(what)]; assert.equal(all.length, 1, String(what)); return all[0][1]; };
    const query = new Function("SPEC", "tileStore", "paintedFrame", "VIEWER_ID", "reasoningIsRead", "reasoningLog", "UNIT_FUTURE_TURNS",
      `${only(app, /^(function paintedQuery\(\) \{[\s\S]*?^\})/gm)} return paintedQuery();`);
    const asked = "/state" + query(true, null, null, "h", () => false, { cursor: 0 }, only(app, /^let UNIT_FUTURE_TURNS = (\d+);/gm)) + only(app, /openingRead = fetchJSON\("\/state" \+ paintedQuery\(\) \+ "([^"]*)"\)/g);
    const marks = new Function("target", "world", `const withoutPaths = ${only(shim, /const withoutPaths = (.*);/g)}; return ${only(shim, /const path = marks \? (.*) : target;/g)};`);
    const next = new Function("have", "think", "sight", "preview", `return ${only(shim, /answer: ask\("GET", (`\/state\?have=.*`), ""\) \};/g)};`);
    const ahead = /&paths=\d+/.exec(asked)?.[0] ?? "", page = tool.openingsOf(`  const OPENING_BANK = ${JSON.stringify(bank)};\n${shim}\n${tool.WAITS}`);
    assert.ok(tool.workersWhole(WORKER).waits && tool.workersWhole(WORKER).data);
    assert.deepEqual([page[0].late, page[2].late, worlds[0].late], [["GET", "/gene-program"], undefined, null]);
    const opens = new Function(`return ${only(WORKER, /^const OPENS = (new RegExp\([\s\S]*?\));$/gm)};`)();
    assert.ok(!reads(page[0]).includes("/gene-program") && !opens.test("GET /gene-program "));
    const said = [];
    page[0].play((method, target, body) => said.push([method, target, body]));
    went.length = 0;
    tool.watched(ask_, 3, "&sight=tiles", page[0].play(() => 0), () => {}, page[0].ahead);
    assert.deepEqual([said.at(-1)[1], ...went.slice(2)], [marks(asked, { seed: 5 }), next("5:1:0:0", null, "", ahead), next("5:2:0:7", null, "&sight=tiles", ahead)]);
    assert.ok(reads(page[2]).includes(asked), asked);
    const all = [...said, ...went.map((target) => [target === "/spectator-status" ? "POST" : "GET", target, target === "/spectator-status" ? { paused: false } : undefined])];
    assert.deepEqual(all.filter(([method, target, body]) => !opens.test(`${method} ${target} ${body ? JSON.stringify(body) : ""}`)), []);
    assert.ok(!opens.test("GET /state?have=5:1:0:0&paths=3 ") && !opens.test("GET /state?planet=1 "));
    // With more turns played ahead of each, a part is over that much sooner.
    const held = new Function("OPENS", "behind", "path", `${only(WORKER, /^(function heldFor\(method, path, body\) \{[\s\S]*?^\})/gm)} return heldFor("GET", path);`);
    const waits = (turn, ahead) => held(opens, { turns: [10], due: () => 0, gone: 0 }, `/state?have=5:${turn}:0:9&sight=tiles${ahead}`);
    assert.deepEqual([[9, ""], [9, "&paths=0"], [9, "&paths=1"], [9, "&paths=2"], [7, "&paths=3"], [8, "&paths=3"], [6, "&paths=5"], [5, "&paths=5"]].map((one) => waits(...one)),
      [0, 0, 0, Infinity, 0, Infinity, Infinity, 0]);
  }
  assert.ok(!reads(worlds[0]).includes("/rules"));
  assert.deepEqual(reads(worlds[2]).slice(-2), ["/state?painted=&viewer=h&think=0&planet=1", "/rules"]);
  assert.deepEqual(saidOf(worlds[3]).slice(0, 2),
    [["POST /new", { spectate: true, force: true, state: false }], ["POST /view", { player: 3, state: false }]]);
  assert.ok(!saidOf(worlds[3]).some(([what]) => what === "POST /action"));
  assert.equal(saidOf(worlds[4]).filter(([what]) => what === "POST /action").length, tool.PLAYED_TURNS);
}

console.log("the engine's parts: the same answers, before the others have come, while they are waited for and after; and the engine again");

// And all of it again in a browser where the parts are brought aside.
// (Ended after a minute, or one that waits for ever would outlive this.)
if (!ASIDE) process.exitCode = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--aside"], { stdio: "inherit", timeout: 60000 }).status ?? 1;
