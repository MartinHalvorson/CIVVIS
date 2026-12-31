// The engine in parts, checked in node on an engine made by hand
// (`engine_halves_test.py` runs this; `beta/engine_halves.mjs` has what the
// parts are). worker.js is run as it ships, in a world of its own whose
// `fetch` sends what a check says, when it says.

import assert from "node:assert/strict";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";
import { make } from "./engine_delta.mjs";
import * as tool from "./engine_halves.mjs";
import { Reader, counting, hinted, hints, leb, sections, text } from "../tools/engine_hints.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const WORKER = fs.readFileSync(path.join(HERE, "worker.js"), "utf8");
const sha256 = (bytes) => crypto.createHash("sha256").update(bytes).digest("hex");

// ------------------------------------------------------ an engine made by hand
//
// It counts what it is asked at 512 and answers `{"k":"C","n":<its last digit>}`,
// or `"R"` to a request longer than 100 bytes, by way of functions that
// nothing else calls: one called by its name, and one through the table. A
// request that is stopped on that way has been counted, and has left the
// stack's variable where it was.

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
    0x41, 0xd2, 0x00, 0x10, 4, 0x05, 0x41, 0xc3, 0x00, 0x10, 3, 0x0b,  // rare('R') : common('C')
    ...STACK, 0x41, 16, 0x6a, 0x24, 0]],                               // and back
  common: [1, [
    ...ANSWER, 0x20, 0, 0x3a, 0, 10, ...ANSWER, 0x41, 48, ...COUNT, 0x28, 2, 0, 0x41, 10, 0x70, 0x6a, 0x3a, 0, 17, ...ANSWER]],
  rare: [1, [0x20, 0, 0x41, 1, 0x11, 1, 0]],                           // through the table's place 1
  rarer: [1, [0x20, 0, 0x45, 0x04, 0x40, 0x00, 0x0b, 0x20, 0, 0x10, 3]],  // back to common
  panic: [4, [0x41, 0x80, 0x18]],
  unused: [0, []],
};
const NAMES = Object.keys(FUNCTIONS);
const ENGINE = Uint8Array.from([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0,
  section(1, list([0x60, 0, 0], [0x60, 1, I32, 1, I32], [0x60, 2, I32, I32, 1, I32], [0x60, 2, I32, I32, 0], [0x60, 0, 1, I32])),
  section(3, list(...NAMES.map((name) => FUNCTIONS[name][0]))),
  section(4, list([0x70, 0, 4])),
  section(5, list([0, 1])),
  section(6, list([I32, 1, 0x41, 0x80, 0x80, 0x02, 0x0b], [I32, 0, 0x41, 7, 0x0b])),
  section(7, list([text("memory"), 2, 0], [text("civvis_alloc"), 0, 0], [text("civvis_free"), 0, 1],
    [text("civvis_request"), 0, 2], [text("civvis_last_panic"), 0, 6])),
  section(9, list([0, 0x41, 1, 0x0b, list(5, 3, 7)])),
  section(10, list(...NAMES.map((name) => { const body = [0, ...FUNCTIONS[name][1], 0x0b]; return [leb(body.length), body]; }))),
  section(11, list([0, 0x41, 0x80, 0x10, 0x0b, list(...Buffer.from("\x0f\0\0\0{\"k\":\"?\",\"n\":0}"))])),
].flat(Infinity));
assert.ok(WebAssembly.validate(ENGINE));

const asked = (extra = "") => ({ method: "GET", path: "/n", body: extra, seed: 1 });
const ask = (wasm, extra) => tool.asking(wasm, 1)("GET", "/n", extra ? { extra } : null);
const alone = async (bytes, imports = {}) => (await WebAssembly.instantiate(bytes, imports)).instance.exports;

// ------------------------------------------------------------- what is counted

const engine = tool.engineOf(ENGINE);
const plain = await alone(ENGINE);
const noted = await alone(tool.noting(engine)), notes = tool.placeNotes(noted, engine.bodies.length);
assert.equal(noted.memory.buffer.byteLength, plain.memory.buffer.byteLength, "counting must leave the game's heap where it was");
assert.deepEqual([ask(noted), ask(noted)], [{ k: "C", n: 1 }, { k: "C", n: 2 }], "an engine that takes notes answers as it did");
const wanted = notes();
assert.deepEqual([...wanted], [2, 2, 2, 2, 0, 0, 0, 0], "each call of a function is counted, and of no other");
ask(noted, LONG);
assert.deepEqual([...notes()], [3, 3, 3, 3, 1, 1, 0, 0]);
assert.equal(noted.memory.grow(1), plain.memory.grow(1), "allocations must start on the same page during profiling and play");
assert.deepEqual([...notes()], [3, 3, 3, 3, 1, 1, 0, 0], "growing the heap keeps the notes");
assert.deepEqual([...wanted], [2, 2, 2, 2, 0, 0, 0, 0], "an earlier snapshot stays unchanged");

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
  const readA = tool.placeNotes(a, ids.length), readB = tool.placeNotes(b, ids.length);
  const called = [63, 64, 0, 64, 127, 128, 129];
  for (const i of called) a["f" + i]();
  assert.deepEqual([...readA()], ids.map((i) => called.filter((one) => one === i).length));
  assert.deepEqual([...readB()], ids.map(() => 0));
}

// Which part a function goes in: the first has what an opening calls by the
// turn it can go to on it and what a long game calls all the time, the second
// what openings call later.
assert.deepEqual([...tool.sorted([
  { soon: { notes: [1, 0, 0, 0, 0] }, notes: [9, 1, 0, 0, 0] },
  { soon: { notes: [0, 0, 1, 0, 0] }, notes: [0, 1, 1, 0, 0] },
  { long: true, soon: { notes: [1, 1, 1, 1, 1] }, notes: [0, tool.BUSY - 1, 0, tool.BUSY, 1] }], 5)], [0, 1, 0, 0, 2]);
// A short function goes with the first part that calls it, and what that one
// calls with it. What is called through the table is not seen.
assert.deepEqual([...tool.short(engine, Uint8Array.from([0, 0, 0, 2, 2, 2, 2, 2]))], [0, 0, 0, 0, 0, 2, 0, 2]);
assert.deepEqual([...tool.short({ ...engine, kept: new Set() }, Uint8Array.from([2, 2, 2, 2, 2, 1, 2, 2]))], [2, 2, 2, 1, 2, 1, 2, 2]);

// ---------------------------------------------------------------- the parts

const whole = tool.workersWhole(WORKER);
const [first, second] = tool.halved(engine, wanted.map((calls) => calls ? 0 : 1)).parts;
{
  const { parts, functions, links } = tool.halved(engine, wanted.map((calls) => calls ? 0 : 1));
  assert.ok(parts.every((part) => WebAssembly.validate(part)));
  // What is called from outside stays in the first part, called yet or not.
  assert.deepEqual([parts.length, functions, links], [2, [5, 3], 2]);
  assert.deepEqual(Buffer.from(whole(...parts)), Buffer.from(ENGINE), "the parts are the engine again, byte for byte");
}
// The function a longer request calls by its name is in the second of these,
// and the one that calls through the table in the third.
const three = tool.halved(engine, Uint8Array.from([0, 0, 0, 0, 1, 2, 2, 2]));
assert.deepEqual([three.parts.length, three.functions], [3, [5, 1, 2]]);
assert.ok(three.parts.every((part) => WebAssembly.validate(part)));
assert.deepEqual(Buffer.from(whole(...three.parts)), Buffer.from(ENGINE));
assert.deepEqual(tool.halved(engine, Uint8Array.from([0, 0, 0, 0, 2, 2, 2, 2])).parts, [first, second], "a part nothing is in is none");
// What stands in for a function is long enough for Chrome not to take the part
// for a module nobody made smaller (`TINY`), and does not move the engine's own.
{
  const lengths = (part) => {
    const code = new Reader(part, sections(part).find((one) => one.id === 10).from);
    return Array.from({ length: code.number() }, () => { const size = code.number(); code.at += size; return size; });
  };
  const its = lengths(ENGINE), where = [0, 0, 0, 0, 1, 2, 0, 2];
  three.parts.forEach((part, mine) => assert.deepEqual(lengths(part), its.map((size, which) => where[which] === mine ? size : tool.TINY)));
}
{
  const one = await alone(first);
  assert.deepEqual([ask(one), ask(one)], [{ k: "C", n: 1 }, { k: "C", n: 2 }]);
  assert.throws(() => ask(one, LONG), WebAssembly.RuntimeError);
  assert.throws(() => ask(one, LONG), WebAssembly.RuntimeError);
  for (const parts of [[first, second], three.parts]) {
    const all = await tool.together(...parts);
    assert.deepEqual([ask(all), ask(all, LONG), ask(all), ask(all, LONG)],
      [{ k: "C", n: 1 }, { k: "R", n: 2 }, { k: "C", n: 3 }, { k: "R", n: 4 }]);
  }
  const two = await tool.together(...three.parts.slice(0, 2));
  assert.deepEqual(ask(two), { k: "C", n: 1 });
  assert.throws(() => ask(two, LONG), WebAssembly.RuntimeError);
}
// With what it says of its rare branches: each part has its own functions'.
{
  const { module, where } = counting(ENGINE), counts = where.flatMap((_, at) => [5000 * (at % 2), 5000 * (1 - at % 2)]);
  const said = new Uint8Array(hinted(ENGINE, hints(where, counts))), { parts } = tool.halved(tool.engineOf(said), wanted.map((calls) => calls ? 0 : 1));
  assert.ok(module.length && parts.every((part) => WebAssembly.validate(part)));
  assert.deepEqual(Buffer.from(whole(...parts)), Buffer.from(said));
  const section_ = sections(parts[1]).find((one) => one.name === "metadata.code.branch_hint");
  assert.deepEqual([...parts[1].subarray(section_.from + 1 + 25, section_.from + 1 + 25 + 2)], [1, 5], "one function, the late one");
}
// A part of another build's engine is not taken for this one's.
const other = Uint8Array.from(ENGINE);
other[other.length - 2] = 0x31;
const others = tool.halved(tool.engineOf(other), wanted.map((calls) => calls ? 0 : 1)).parts[1];
await assert.rejects(tool.together(first, others), WebAssembly.LinkError);
// An engine that is not as this knows it is not taken apart.
assert.throws(() => tool.engineOf(Uint8Array.from([...ENGINE.subarray(0, 8), ...section(2, list([text("a"), text("b"), 0, 0])), ...ENGINE.subarray(8)])),
  /imports something/);

// ------------------------------------------------------------------- worker.js

/// worker.js with a page to talk to. `sends[address]` is what is sent for an
/// address: the bytes, a status, or a promise of either.
function thread(sends, cached = {}) {
  const fetched = [], told = [], waiting = new Map();
  const self = {
    location: { href: "https://civvis.test/" }, navigator: {}, crypto: crypto.webcrypto,
    postMessage(message) {
      if (message.loading) told.push(structuredClone(message.loading));
      else { waiting.get(message.id)(message); waiting.delete(message.id); }
    },
  };
  const context = vm.createContext({
    self, performance, setTimeout: (run) => setTimeout(run, 1), clearTimeout, TextEncoder, TextDecoder, URL, WebAssembly, AbortController,
    Blob, DecompressionStream, Uint8Array, DataView, Map, Response, console,
    async fetch(address, options) {
      const name = String(address).split("?")[0], from = options.cache === "only-if-cached" ? cached : sends;
      fetched.push([name, options.cache]);
      const sent = await from[name];
      if (typeof sent === "number" || !sent) return new Response("no", { status: sent || 504 });
      return new Response(sent, { headers: { "Content-Type": "application/wasm" } });
    },
  });
  vm.runInContext(WORKER, context, { filename: "worker.js" });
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
  return { fetched, told, post, say, answer, after };
}
const parts = (more = {}) => ({ parts: ["first.wasm", "second.wasm"], bytes: [first.length, second.length], turns: [30], held: false, ...more });
const later = () => { let done; const promise = new Promise((resolve) => { done = resolve; }); return { promise, done }; };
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

// Both parts in the browser's cache: no start on one of them.
{
  const one = thread({ "first.wasm": first, "second.wasm": second });
  one.say({ engineHalves: parts({ held: true }) });
  assert.deepEqual([await one.answer(LONG), await one.answer()], [{ k: "R", n: 1 }, { k: "C", n: 2 }]);
  assert.ok(!one.told.some((told) => told.wanted));
}

// In three parts, the others come one after the other, and a watched world is
// not asked for a turn that those in hand were not made for. What else is
// asked goes on meanwhile.
{
  const [a, b, c] = three.parts, inThree = { parts: ["a.wasm", "b.wasm", "c.wasm"], bytes: [a, b, c].map((part) => part.length), turns: [3, 5], held: false };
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
    assert.ok(said.length && said.every((told) => told.of === b.length + c.length));
    const last = one.after(5);
    assert.equal(await settled(last), "waiting");
    third.done(c);
    assert.deepEqual([await last, await one.answer(LONG)], [{ k: "C", n: 6 }, { k: "R", n: 7 }], "on the same engine");
    assert.deepEqual([one.told.filter((told) => told.held), wants(one)], [[{ behind: true, attempt: 0, held: true }], [true, false, true, false]]);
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
  for (const [sent, why] of [[404, /could not load CIVVIS \(404\)/], [others, /unknown import|not (an object|a function)|import/i]]) {
    // Asked for something it needs the rest for, before the engine is in.
    const whole = later(), two = thread({ "first.wasm": first, "second.wasm": sent, "engine.wasm": whole.promise });
    two.say({ engineHalves: parts() });
    assert.deepEqual([await two.answer(), await two.answer()], [{ k: "C", n: 1 }, { k: "C", n: 2 }]);
    const long = two.answer(LONG), after = two.answer();
    assert.equal(await settled(long), "waiting");
    assert.match(two.told.find((told) => told.behind && told.failed).failed, why);
    whole.done(ENGINE);
    assert.deepEqual([await long, await after], [{ k: "R", n: 3 }, { k: "C", n: 4 }]);
    assert.ok(two.told.some((told) => told.behind && told.held && told.whole));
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

// ------------------------------------------------------------------- publishing

{
  const lane = fs.mkdtempSync(path.join(os.tmpdir(), "civvis-halves-")), read = (name) => fs.readFileSync(path.join(lane, name));
  const shim = `  const OPENING_BANK = null;\n  ${tool.PLACEHOLDER}\n`;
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
    const sent = [table.first, table.second].map((address) => {
      const [, name, version] = /^(assets\/engine-halves\/[0-9a-f]{16}\.wasm)\?v=([0-9a-f]{64})$/.exec(address), bytes = new Uint8Array(read(name));
      assert.equal(sha256(bytes), version);
      assert.ok(name.includes(version.slice(0, 16)));
      return bytes;
    });
    assert.deepEqual(table.bytes, sent.map((bytes) => bytes.length));
    assert.deepEqual(Buffer.from(whole(...sent)), Buffer.from(ENGINE));
    assert.deepEqual(read("civvis.wasm"), Buffer.from(ENGINE), "the engine itself is as it was");

    // Two publishes of the same opening. Worker threads read the bank just as
    // they do on the site. The small engine answers without advancing a turn.
    const run = async (hit, { seed = 5, bytes = ENGINE, dir = cache } = {}) => {
      const bank = { settings: { ms: 0 }, seeds: { [seed]: "a" } };
      fs.writeFileSync(path.join(lane, "shim.js"), shim.replace("BANK = null", "BANK = " + JSON.stringify(bank)));
      fs.writeFileSync(path.join(lane, "civvis.wasm"), bytes);
      const log = [], result = await tool.publish(lane, { cache: dir, say: (line) => log.push(line) });
      assert.equal(log.some((line) => line.includes("reusing opening function counts")), hit);
      return { result, shim: read("shim.js"), parts: [result.table.first, result.table.second].map((url) => read(url.split("?")[0])) };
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
    // A lane of an older revision, whose page and thread know of two parts.
    assert.deepEqual(cold.result.table.turns, [tool.FIRST_TURNS]);
    const older = WORKER.replace("function wholeEngine(first, ...later) {", "function wholeEngine(first, second) {\n  const later = [second];");
    assert.notEqual(older, WORKER);
    fs.writeFileSync(path.join(lane, "worker.js"), older);
    const two = await run(true);
    assert.deepEqual(Object.keys(two.result.table), ["first", "second", "bytes"]);
    assert.deepEqual(Buffer.from(whole(...two.parts)), Buffer.from(ENGINE));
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
  // The front page draws its map from the file and asks for its marks and the
  // next turn; one whose file did not come asks for the world and the rules.
  const reads = (world) => { const targets = []; world.play((_, target) => targets.push(target)); return targets; };
  assert.deepEqual(reads(worlds[0]).slice(-2), ["/state?painted=&viewer=h&think=0&planet=1&baked=5:1:0:0", "/state?have=5:1:0:0"]);
  assert.ok(!reads(worlds[0]).includes("/rules"));
  assert.deepEqual(reads(worlds[2]).slice(-2), ["/state?painted=&viewer=h&think=0&planet=1", "/rules"]);
  assert.deepEqual(saidOf(worlds[3]).slice(0, 2),
    [["POST /new", { spectate: true, force: true, state: false }], ["POST /view", { player: 3, state: false }]]);
  assert.ok(!saidOf(worlds[3]).some(([what]) => what === "POST /action"));
  assert.equal(saidOf(worlds[4]).filter(([what]) => what === "POST /action").length, tool.PLAYED_TURNS);
}

console.log("the engine's parts: the same answers, before the others have come, while it is waited for and after; and the engine again");
