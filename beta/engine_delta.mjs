#!/usr/bin/env node
// A returning visit's engine: the difference from the engine its browser holds.
//
// The engine changes with nearly every build, and its address changes with
// it (cache_bust.py), so a browser that had downloaded one build's engine
// downloaded the next build's whole: 3.3 MB over the wire, about 9 s at
// 3 Mbit/s, for a file that is the one it already holds with a few functions
// changed and the numbers of the rest moved along. This writes, for each
// engine the site served lately, what turns it into this build's: 0.4 to
// 1.7 MB in brotli (2026-12-24, engines one publish to a day apart; it was
// 200-250 KB on 2026-12-05). `worker.js` (`applyEngineDelta`) reads the old
// engine out of the browser's cache, applies the difference, checks the
// result is this build's engine byte for byte, and runs it.
//
// The format (`CVD1`) is bsdiff's idea with the parts kept apart. The new
// file is a run of steps; each step is some bytes of its own (`extra`) and
// then a stretch of the old file with a difference added to every byte
// (`add`). Where the two files agree the difference is zero, and almost all
// of it is: it is written as runs, (zeros, changed bytes), with the changed
// bytes in a stream of their own. All numbers are unsigned LEB128.
//
//   "CVD1" new_size old_size steps ctrl_len runs_len data_len extra_len gaps_len
//   ctrl   per step: extra bytes, add bytes, where in the old file the add
//          starts, as a signed distance from where the last one ended
//   runs   (zeros, changed) pairs over all the adds laid end to end
//   data   the changed differences
//   extra  the new file's own bytes
//   gaps   the old file's bytes that no add reads
//
// A browser has the old engine and no use for `gaps`, so the file it takes
// has none (`split`): between the front page's engine and the test lane's of
// 2026-12-23 they were 0.96 of the 2.70 MB a visit would have downloaded.
//
// A build has only the site to learn the old engines from, so a lane carries
// them too, each packed in a file of its own (`<id>.engine.gz`, 6 MB) that no
// page asks for. Until 2026-12-31 it had the gaps of each difference in their
// place, with which the old engine can be written back out of the new one
// (`invert`). Those were new files with every build, and with the differences
// they left room for two or three engines, half a day of the front page. An
// engine's own file is the same in every build, so it is uploaded once.
//
// Part of what is sent is only calls and data addresses that moved. Moving
// them in the old engine first, by a map sent along, was measured on
// 2026-12-24: 0.49 -> 0.16 MB between builds one publish apart, but 1.05 ->
// 0.69 and 1.72 -> 1.36 MB between builds hours to a day apart, which is what
// a visitor of the front page has. It takes a parser of WebAssembly in the
// browser, and was not worth that.
//
// A whole difference is as much to wait for as the first part a visit that
// holds nothing plays on (beta/engine_halves.mjs): 2 MB of either from one
// build of the front page to the next. So a lane that has its engine in parts
// has some more for each of the older engines: what turns that engine into this
// one's first part, on which the world plays, then into each other that is cut
// to a world's first turns, and last into the engine that goes on from there.
// Together they are a sixth more than the whole difference, which stays what a
// page takes that opens on no baked world. The first part is in stages, one file
// of several, and so is the difference to it: one to each, end to end.
//
// An engine of some days ago has only the first of those, 0.9 to 1.1 MB where
// the first part is 1.7 (2026-12-31, engines 17 to 72 hours old), and a page
// goes on from it with the parts a first visit takes. It is as soon under way,
// and the lane has one file for it in place of four.
//
// usage: node beta/engine_delta.mjs <lane> [site]
//
// <lane> is a lane as publish.sh has assembled it, before cache_bust.py;
// [site] is the published site to learn the old engines from
// (`CIVVIS_SITE`, default https://civvis.ai/). The differences go to
// `<lane>/assets/engine-deltas/`, with an `index.json` for the next build,
// and the `ENGINE_DELTAS = null` placeholder in `shim.js` becomes the table
// of them (`ENGINE_STARTS` and `ENGINE_FIRSTS` those of the ones in parts). Nothing is written unless every difference was applied by the
// lane's own `worker.js` here and gave back this engine.

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { promisify } from "node:util";
import vm from "node:vm";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";
import { FOLDER as IN_PARTS, LATER, PARTS, STAGES, STRETCHES, comesBack, engineOf, staged } from "./engine_halves.mjs";

export const MAGIC = "CVD1";
export const FOLDER = "assets/engine-deltas";
export const PLACEHOLDER = "const ENGINE_DELTAS = null;";
export const STARTS = "const ENGINE_STARTS = null;";
export const FIRSTS = "const ENGINE_FIRSTS = null;";

// ------------------------------------------------------------------- bytes

export class Bytes {
  constructor(room) { this.bytes = new Uint8Array(Math.max(16, room)); this.length = 0; }
  push(value) {
    if (this.length === this.bytes.length) {
      const grown = new Uint8Array(this.length * 2);
      grown.set(this.bytes);
      this.bytes = grown;
    }
    this.bytes[this.length++] = value;
  }
  varint(value) {
    while (value >= 0x80) { this.push((value & 0x7f) | 0x80); value = Math.floor(value / 128); }
    this.push(value);
  }
  append(part) {
    const need = this.length + part.length;
    if (need > this.bytes.length) {
      let cap = this.bytes.length;
      while (cap < need) cap *= 2;
      const grown = new Uint8Array(cap);
      grown.set(this.bytes.subarray(0, this.length));
      this.bytes = grown;
    }
    this.bytes.set(part, this.length);
    this.length = need;
  }
  done() { return this.bytes.subarray(0, this.length); }
}

/// A difference's parts, as views of it.
function parts(delta) {
  for (let at = 0; at < MAGIC.length; at++) {
    if (delta[at] !== MAGIC.charCodeAt(at)) throw new Error("not an engine difference");
  }
  let at = MAGIC.length;
  const varint = () => {
    let value = 0, scale = 1;
    for (;;) {
      const byte = delta[at++];
      value += (byte & 0x7f) * scale;
      if (byte < 0x80) return value;
      scale *= 128;
    }
  };
  const [newSize, oldSize, steps, ctrlLen, runsLen, dataLen, extraLen, gapsLen] =
    Array.from({ length: 8 }, varint);
  const cut = (length) => { const part = delta.subarray(at, at + length); at += length; return part; };
  const found = {
    newSize, oldSize, steps,
    ctrl: cut(ctrlLen), runs: cut(runsLen), data: cut(dataLen), extra: cut(extraLen), gaps: cut(gapsLen),
  };
  if (at !== delta.length) throw new Error("an engine difference of the wrong length");
  return found;
}

function reader(bytes) {
  let at = 0;
  return {
    varint() {
      let value = 0, scale = 1;
      for (;;) {
        const byte = bytes[at++];
        value += (byte & 0x7f) * scale;
        if (byte < 0x80) return value;
        scale *= 128;
      }
    },
    done: () => at >= bytes.length,
  };
}

/// The stretches of `[0, size)` that none of `spans` covers, in order.
function uncovered(spans, size) {
  const sorted = spans.slice().sort((a, b) => a[0] - b[0]);
  const open = [];
  let reached = 0;
  for (const [from, to] of sorted) {
    if (from > reached) open.push([reached, from]);
    if (to > reached) reached = to;
  }
  if (reached < size) open.push([reached, size]);
  return open;
}

// -------------------------------------------------------------------- make

const HASH_BITS = 22;
const STRIDE = 4;
const NEARBY = 8;
const ANCHOR = 8;
// For a distant match found through the index, the seek costs more
// than the bytes it saves unless the stretch runs this long.
const SEEK_WORTH = 12;
// A stretch goes on through bytes that differ while most of what follows
// still agrees: an engine's code after an inserted function is the same code
// with its function numbers moved along.
const AHEAD = 32;
const AGREE = 16;

function hashAt(bytes, at) {
  const low = bytes[at] | (bytes[at + 1] << 8) | (bytes[at + 2] << 16) | (bytes[at + 3] << 24);
  const high = bytes[at + 4] | (bytes[at + 5] << 8) | (bytes[at + 6] << 16) | (bytes[at + 7] << 24);
  return (Math.imul(low, 0x9e3779b1) ^ Math.imul((high + 0x7f4a7c15) | 0, 0x85ebca77)) >>> (32 - HASH_BITS);
}

function anchored(a, i, b, j) {
  for (let at = 0; at < ANCHOR; at++) if (a[i + at] !== b[j + at]) return false;
  return true;
}

// Reused across sequential `make()` calls so publishing multiple engine deltas
// does not re-allocate 32 MB of zeroed Int32Arrays per delta.
let hashFirst = null;
let hashLast = null;

/// What turns `old` into `neu`. The same two files always give the same bytes.
export function make(old, neu) {
  // Index every fourth start. A match can begin on any byte in the new
  // file. Once an indexed part is found, the walk back over pending bytes
  // below recovers its unindexed beginning.
  if (!hashFirst) {
    hashFirst = new Int32Array(1 << HASH_BITS);
    hashLast = new Int32Array(1 << HASH_BITS);
  }
  const first = hashFirst.fill(-1);
  const last = hashLast.fill(-1);
  for (let at = old.length - ANCHOR; at >= 0; at -= STRIDE) {
    const hash = hashAt(old, at);
    first[hash] = at;
    if (last[hash] < 0) last[hash] = at;
  }

  const ctrl = new Bytes(1 << 12), runs = new Bytes(1 << 16), data = new Bytes(1 << 16);
  const extra = new Bytes(1 << 12);
  const spans = [];
  let steps = 0, zeros = 0, changed = 0, lastEnd = 0;
  const step = (extraFrom, extraTo, from, start, length) => {
    ctrl.varint(extraTo - extraFrom);
    ctrl.varint(length);
    const seek = from - lastEnd;
    ctrl.varint(seek < 0 ? -seek * 2 - 1 : seek * 2);
    for (let at = extraFrom; at < extraTo; at++) extra.push(neu[at]);
    for (let at = 0; at < length; at++) {
      const difference = (neu[start + at] - old[from + at]) & 255;
      if (difference === 0) {
        if (changed > 0) { runs.varint(zeros); runs.varint(changed); zeros = 0; changed = 0; }
        zeros += 1;
      } else {
        changed += 1;
        data.push(difference);
      }
    }
    if (length > 0) spans.push([from, from + length]);
    lastEnd = from + length;
    steps += 1;
  };

  const end = neu.length;
  let at = 0, pending = 0, expected = 0;
  while (at < end) {
    let match = -1;
    if (at + ANCHOR <= end) {
      // A changed instruction can add or remove a few bytes and leave
      // the next stretch intact. Look near the expected position first.
      if (expected >= 0 && expected + ANCHOR <= old.length && anchored(neu, at, old, expected)) {
        match = expected;
      } else {
        const next = neu[at];
        for (let shift = 1; shift <= NEARBY; shift++) {
          const left = expected - shift, right = expected + shift;
          if (left >= 0 && left + ANCHOR <= old.length && old[left] === next && anchored(neu, at, old, left)) {
            match = left;
            break;
          }
          if (right + ANCHOR <= old.length && old[right] === next && anchored(neu, at, old, right)) {
            match = right;
            break;
          }
        }
      }
      if (match < 0) {
        const hash = hashAt(neu, at);
        const a = first[hash], b = last[hash];
        // Of the two, the one nearer to where the last stretch left off.
        let near = -1;
        if (a >= 0 && anchored(neu, at, old, a)) near = a;
        if (b >= 0 && b !== a && anchored(neu, at, old, b) &&
            (near < 0 || Math.abs(b - expected) < Math.abs(near - expected))) near = b;
        if (near >= 0) {
          let run = ANCHOR;
          while (run < SEEK_WORTH && at + run < end && near + run < old.length &&
                 neu[at + run] === old[near + run]) run++;
          if (run >= SEEK_WORTH) match = near;
        }
      }
    }
    if (match < 0) { at++; expected++; continue; }
    // Back over the bytes waiting to be written as the new file's own.
    let back = 0;
    while (back < at - pending && match - back > 0 && neu[at - back - 1] === old[match - back - 1]) back++;
    const start = at - back, from = match - back;
    let length = back + ANCHOR;
    for (;;) {
      while (start + length < end && from + length < old.length &&
             neu[start + length] === old[from + length]) length++;
      if (start + length >= end || from + length >= old.length) break;
      const span = Math.min(AHEAD, end - start - length, old.length - from - length);
      let agree = 0;
      for (let ahead = 1; ahead < span; ahead++) {
        if (neu[start + length + ahead] === old[from + length + ahead]) agree++;
      }
      if (span < 4 || agree < AGREE * (span - 1) / (AHEAD - 1)) break;
      length++;
    }
    // A stretch ends on bytes that agree.
    while (length > 0 && neu[start + length - 1] !== old[from + length - 1]) length--;
    step(pending, start, from, start, length);
    at = start + length;
    pending = at;
    expected = from + length;
  }
  if (pending < end) step(pending, end, lastEnd, end, 0);
  if (zeros > 0 || changed > 0) { runs.varint(zeros); runs.varint(changed); }

  const gaps = new Bytes(1 << 12);
  for (const [from, to] of uncovered(spans, old.length)) gaps.append(old.subarray(from, to));

  return written(neu.length, old.length, steps, [ctrl, runs, data, extra, gaps].map((part) => part.done()));
}

/// The file of a difference, from its steps and the five streams they read.
export function written(newSize, oldSize, steps, streams) {
  const out = new Bytes(64 + streams.reduce((sum, stream) => sum + stream.length, 0));
  for (const letter of MAGIC) out.push(letter.charCodeAt(0));
  for (const number of [newSize, oldSize, steps, ...streams.map((stream) => stream.length)]) out.varint(number);
  for (const stream of streams) out.append(stream);
  return out.done();
}

/// A difference as a browser takes it, and what only `invert` needs of it.
export function split(delta) {
  const { newSize, oldSize, steps, ctrl, runs, data, extra, gaps } = parts(delta);
  return { forward: written(newSize, oldSize, steps, [ctrl, runs, data, extra, gaps.subarray(0, 0)]), gaps };
}

/// Where the new file's bytes lie in the old: `[from, to, where]` for each
/// stretch the difference makes of one of the old file's, in order.
export function stretches(delta) {
  const { steps, ctrl } = parts(delta), control = reader(ctrl), found = [];
  let to = 0, from = 0;
  for (let n = 0; n < steps; n++) {
    const extraBytes = control.varint(), length = control.varint(), seek = control.varint();
    from += seek % 2 ? -((seek + 1) / 2) : seek / 2;
    to += extraBytes;
    if (length > 0) found.push([to, to + length, from]);
    to += length;
    from += length;
  }
  return found;
}

// ------------------------------------------------------------------ invert

/// The old file, from the new one and what turned the old into it, `gaps`
/// given apart if `split` took them out.
export function invert(neu, delta, apart = null) {
  const { newSize, oldSize, steps, ctrl, runs, data, gaps: within } = parts(delta);
  const gaps = apart ?? within;
  if (neu.length !== newSize) throw new Error("that difference does not end at this engine");
  const old = new Uint8Array(oldSize);
  const control = reader(ctrl), run = reader(runs);
  const spans = [];
  let out = 0, from = 0, zeros = 0, changed = 0, dataAt = 0;
  for (let n = 0; n < steps; n++) {
    const extraBytes = control.varint(), length = control.varint(), seek = control.varint();
    from += seek % 2 ? -((seek + 1) / 2) : seek / 2;
    out += extraBytes;
    if (from < 0 || from + length > oldSize || out + length > newSize) {
      throw new Error("an engine difference that reads outside its engines");
    }
    old.set(neu.subarray(out, out + length), from);
    for (let left = length, at = from; left > 0;) {
      if (zeros === 0 && changed === 0) { zeros = run.varint(); changed = run.varint(); }
      if (zeros > 0) {
        const skip = Math.min(zeros, left);
        zeros -= skip; at += skip; left -= skip;
        continue;
      }
      const count = Math.min(changed, left);
      for (let t = 0; t < count; t++) old[at + t] -= data[dataAt + t];
      changed -= count; at += count; left -= count; dataAt += count;
    }
    if (length > 0) spans.push([from, from + length]);
    out += length;
    from += length;
  }
  let gapAt = 0;
  for (const [start, stop] of uncovered(spans, oldSize)) {
    old.set(gaps.subarray(gapAt, gapAt + (stop - start)), start);
    gapAt += stop - start;
  }
  if (out !== newSize || gapAt !== gaps.length) throw new Error("an engine difference that does not fill its engine");
  return old;
}

// ------------------------------------------------------------- the worker's

/// `applyEngineDelta` as a lane's own `worker.js` has it, or null if that
/// revision has none. A difference is published only once the code that
/// will read it has read it here.
export function workersApply(workerSource) {
  if (!/\bfunction applyEngineDelta\(/.test(workerSource)) return null;
  const self = { postMessage() {}, addEventListener() {} };
  const context = vm.createContext({
    self, performance, setTimeout, clearTimeout, TextEncoder, TextDecoder, URL, console, WebAssembly,
  });
  vm.runInContext(workerSource, context, { filename: "worker.js" });
  return typeof context.applyEngineDelta === "function" ? context.applyEngineDelta : null;
}

// ----------------------------------------------------------------- publish

const brotliCompress = promisify(zlib.brotliCompress);
/// A file of the site's as what it holds, however it was sent.
const unzipped = (bytes) => bytes[0] === 0x1f && bytes[1] === 0x8b ? new Uint8Array(zlib.gunzipSync(bytes)) : bytes;
const sha256 = (bytes) => crypto.createHash("sha256").update(bytes).digest("hex");
const isEngine = (bytes) => bytes.length > 8 && bytes[0] === 0 && bytes[1] === 0x61 && bytes[2] === 0x73 && bytes[3] === 0x6d;
const isVersion = (text) => typeof text === "string" && /^[0-9a-f]{64}$/.test(text);

// The site's two lanes, as the addresses under it. A browser's engine came
// from one of them, and one browser visits both, so every build carries
// differences from the engines of both.
const LANES = ["", "test/"];
// How many of a lane's engines are kept, the newest: three days of the front
// page, which has a new one every six hours, and some hours of the test lane.
const KEEP = { "": 12, "test/": 4 };

async function fetched(url) {
  for (let attempt = 0; ; attempt++) {
    try {
      const response = await fetch(url, { signal: AbortSignal.timeout(90000), cache: "no-store" });
      if (!response.ok) return null;
      return new Uint8Array(await response.arrayBuffer());
    } catch (error) {
      if (attempt >= 2) throw new Error(`${url}: ${error.message}`);
      await new Promise((resolve) => setTimeout(resolve, 2000 * (attempt + 1)));
    }
  }
}

/// What one lane of the site serves now: its engine, and the differences
/// that end at it. A site from before this has neither file where it is
/// looked for, and answers with its front page.
async function live(site, lane) {
  const engine = await fetched(new URL(`${lane}civvis.wasm`, site));
  if (!engine || !isEngine(engine)) return null;
  const version = sha256(engine);
  let index = null;
  try {
    const bytes = await fetched(new URL(`${lane}${FOLDER}/index.json`, site));
    index = bytes ? JSON.parse(Buffer.from(bytes).toString("utf8")) : null;
  } catch (_) {
    index = null;
  }
  if (!index || index.format !== MAGIC || index.engine !== version ||
      typeof index.deltas !== "object" || index.deltas === null) index = null;
  return { lane, engine, version, index };
}

/// The engines of a lane, newest first: what it serves now, then what the
/// site last wrote down as that lane's past.
function past(lane, lanes, keep) {
  const versions = [];
  const own = lanes.find((found) => found.lane === lane);
  if (own) versions.push(own.version);
  for (const found of [own, ...lanes]) {
    const told = found?.index?.history?.[lane];
    for (const version of Array.isArray(told) ? told : []) {
      if (isVersion(version) && !versions.includes(version)) versions.push(version);
    }
  }
  return versions.slice(0, keep);
}

export async function publish(lanePath, site, options = {}) {
  const keep = (lane) => options.keep ?? KEEP[lane];
  const budget = options.budget ?? 8 * 1048576;
  const ceiling = options.ceiling ?? null;
  const say = options.say ?? (() => {});
  const shimPath = path.join(lanePath, "shim.js");
  const shim = fs.readFileSync(shimPath, "utf8");
  const folder = path.join(lanePath, FOLDER);
  fs.rmSync(folder, { recursive: true, force: true });
  if (!shim.includes(PLACEHOLDER)) {
    say("this revision's shim.js takes no engine differences");
    return null;
  }
  const apply = workersApply(fs.readFileSync(path.join(lanePath, "worker.js"), "utf8"));
  if (!apply) {
    say("this revision's worker.js applies no engine differences");
    return null;
  }
  const engine = new Uint8Array(fs.readFileSync(path.join(lanePath, "civvis.wasm")));
  const version = sha256(engine);
  // What the first part has, if the lane has its engine in parts and a page
  // that knows what to do with a difference to it.
  const kept = path.join(lanePath, IN_PARTS, STRETCHES), later = path.join(lanePath, IN_PARTS, LATER);
  const start = fs.existsSync(kept) && shim.includes(STARTS)
    ? comesBack(engineOf(engine), new Uint8Array(fs.readFileSync(kept)),
      fs.existsSync(later) ? new Uint32Array(new Uint8Array(fs.readFileSync(later)).buffer) : []) : null;
  for (const file of [kept, later]) fs.rmSync(file, { force: true });
  // Its first part may be in stages, which make one file of differences too.
  const stages = start ? start.stages : 1;

  const lanes = (await Promise.all(LANES.map((lane) => live(site, lane)))).filter(Boolean);
  // An old engine's bytes: the live engine itself, or its own file, or the
  // live engine with one of its differences run backwards. The site sends a difference in
  // gzip, or, to what reads brotli, as its own bytes packed on the way
  // (`DELTA` in `_worker.js`), and `fetch` reads brotli. From 2026-12-22 to
  // the 23rd every one was unzipped here, those that came as themselves
  // failed with nothing said, and the older engines went out of the past for
  // good: the front page carried no difference in most builds, and a visit
  // back to it downloaded 4 MB. So a failure is a warning on the run.
  const rebuilt = new Map(), asSent = new Map();
  const bytesOf = async (wanted) => {
    if (rebuilt.has(wanted)) return rebuilt.get(wanted);
    let bytes = null;
    for (const found of lanes) {
      if (found.version === wanted) { bytes = found.engine; break; }
      const itself = found.index?.engines?.[wanted], entry = found.index?.deltas?.[wanted];
      const named = (file, kind) => file && typeof file.file === "string" && new RegExp(`^[0-9a-f]+\\.${kind}\\.gz$`).test(file.file);
      if (!named(itself, "engine") && !named(entry, "bin")) continue;
      try {
        const sent = async ({ file, v }) => {
          const packed = await fetched(new URL(`${found.lane}${FOLDER}/${file}?v=${v}`, site));
          if (!packed) throw new Error("the site does not have it");
          return packed;
        };
        const taken = async (file) => unzipped(await sent(file));
        if (named(itself, "engine")) {
          const packed = await sent(itself), old = unzipped(packed);
          if (sha256(old) !== wanted) throw new Error("it is another engine");
          // The same file again: nothing to pack, and nothing to upload.
          if (packed !== old) asSent.set(wanted, packed);
          bytes = old;
          break;
        }
        // From a build before 2026-12-31's evening, which had no such file.
        // One published before 2026-12-24 has its gaps within.
        const apart = entry.gaps && /^[0-9a-f]+\.gaps\.gz$/.test(entry.gaps.file) ? taken(entry.gaps) : null;
        const [delta, gaps] = await Promise.all([taken(entry), apart]);
        const old = invert(found.engine, delta, gaps);
        if (sha256(old) !== wanted) throw new Error("it gives back another engine");
        bytes = old;
        break;
      } catch (error) {
        // The other lane may still have it.
        say(`::warning title=An engine difference could not be read back::${wanted.slice(0, 16)} from /${found.lane}: ${error.message}. ` +
          "A browser that holds that engine downloads this one whole, from this build on (beta/engine_delta.mjs).");
      }
    }
    rebuilt.set(wanted, bytes);
    return bytes;
  };

  // Newest of each lane first, a lane at a time by turns, so that what the
  // budget leaves out is the oldest of both.
  const history = Object.fromEntries(LANES.map((lane) => [lane, past(lane, lanes, keep(lane))]));
  const wanted = [];
  for (let depth = 0; depth < Math.max(...LANES.map(keep)); depth++) {
    for (const lane of LANES) {
      const from = history[lane][depth];
      if (from && from !== version && !wanted.includes(from)) wanted.push(from);
    }
  }

  const gzipAsync = promisify(zlib.gzip);
  // A difference is worth a file while it is at most half of what it saves:
  // the engine, packed as it is. Skip compressing the whole engine when there
  // are no historical engines to diff against.
  const most = wanted.length === 0 ? 0 : (ceiling ?? zlib.gzipSync(engine, { level: 6 }).length / 2);

  // Prefetch historical engines concurrently so network latency overlaps
  // instead of waiting serially per previous build.
  const fetchedOlds = await Promise.all(wanted.map((from) => bytesOf(from)));

  const deltas = {};
  const starts = {};
  const firsts = {};
  const engines = {};
  const copies = [];
  let spent = 0;
  // A brotli copy of a difference's own bytes, beside its `.bin.gz`, when it is
  // smaller; `_worker.js` serves it to browsers that accept brotli and
  // `worker.js` accepts raw CVD1 bytes directly without gunzipping. Seconds of
  // one core each, so they are packed at the same time.
  const brotliBeside = async (delta, name, packed) => {
    const brotli = await brotliCompress(delta, {
      params: {
        [zlib.constants.BROTLI_PARAM_QUALITY]: 11,
        [zlib.constants.BROTLI_PARAM_LGWIN]: 24,
        [zlib.constants.BROTLI_PARAM_SIZE_HINT]: delta.length,
      },
    });
    const smaller = brotli.length < packed.length;
    if (smaller) fs.writeFileSync(path.join(folder, `${name}.bin.br`), brotli);
    return `${packed.length.toLocaleString("en-US")} bytes` + (smaller ? ` (${brotli.length.toLocaleString("en-US")} brotli)` : "");
  };
  // A start is worth its files while it is clearly less than the first part as
  // it is, which a visit takes that holds nothing.
  const mostToFirst = start ? (ceiling ?? zlib.gzipSync(start.parts[Math.min(stages, STAGES) - 1], { level: 6 }).length * 0.9) : 0;
  const startFrom = async (from, old, lies, whole) => {
    const made = start.from(old, lies).slice(0, whole ? undefined : stages);
    let held = old;
    made.forEach((delta, at) => {
      if (Buffer.compare(apply(held, delta), start.parts[at]) !== 0) {
        throw new Error(`worker.js does not make this engine's parts from ${from.slice(0, 16)} and their differences`);
      }
      held = Buffer.concat([held, start.parts[at]]);
    });
    const files = stages > 1 ? [staged(made.slice(0, stages)), ...made.slice(stages)] : made;
    const bytes = files.map((file, at) => at || stages === 1 ? file.length : made.slice(0, stages).map((delta) => delta.length));
    const sent = await Promise.all(files.map((delta) => gzipAsync(delta, { level: 9 })));
    if (sent[0].length > mostToFirst) return;
    fs.mkdirSync(folder, { recursive: true });
    const names = files.map((_, at) => `${from.slice(0, 16)}.${PARTS[at]}`);
    names.forEach((name, at) => fs.writeFileSync(path.join(folder, `${name}.bin.gz`), sent[at]));
    const versions = sent.map((packed) => sha256(packed).slice(0, 16));
    if (whole) {
      starts[from] = {
        parts: names.map((name, at) => `${FOLDER}/${name}.bin.gz?v=${versions[at]}`),
        bytes,
      };
    } else firsts[from.slice(0, 16)] = [versions[0], bytes[0]];
    copies.push(Promise.all(files.map((delta, at) => brotliBeside(delta, names[at], sent[at])))
      .then((said) => `   ${from.slice(0, 16)}, ${whole ? "in parts" : "the first part alone"}: ${said.join(", then ")}`));
  };
  for (let idx = 0; idx < wanted.length; idx++) {
    const from = wanted[idx];
    const old = fetchedOlds[idx];
    if (!old) { say(`   ${from.slice(0, 16)}: its engine could not be had from the site`); continue; }
    const made = make(old, engine), { forward: delta } = split(made);
    if (sha256(apply(old, delta)) !== version) {
      throw new Error(`worker.js does not make this engine from ${from.slice(0, 16)} and its difference`);
    }
    const [packed, itself] = await Promise.all([
      gzipAsync(delta, { level: 9 }),
      asSent.get(from) ?? gzipAsync(old, { level: 9 }),
    ]);
    fs.mkdirSync(folder, { recursive: true });
    const engineFile = `${from.slice(0, 16)}.engine.gz`;
    fs.writeFileSync(path.join(folder, engineFile), itself);
    engines[from] = { file: engineFile, v: sha256(itself).slice(0, 16) };
    // Past the budget, the older engines go without the whole difference.
    const whole = packed.length <= most && spent + packed.length <= budget;
    if (whole) {
      spent += packed.length;
      const file = `${from.slice(0, 16)}.bin.gz`;
      fs.writeFileSync(path.join(folder, file), packed);
      deltas[from] = { file, v: sha256(packed).slice(0, 16), bytes: packed.length };
      copies.push(brotliBeside(delta, from.slice(0, 16), packed).then((said) => `   ${from.slice(0, 16)}: ${said}`));
    } else say(`   ${from.slice(0, 16)}: ${packed.length.toLocaleString("en-US")} bytes, left out`);
    if (start && (whole || shim.includes(FIRSTS))) {
      await startFrom(from, old, stretches(made), whole).catch((error) =>
        say(`::warning title=A visit back waits for more than it need::${from.slice(0, 16)}: ${error.message}`));
    }
  }
  for (const line of await Promise.all(copies)) say(line);

  // An engine the next build could not have is no longer part of the past.
  for (const lane of LANES) {
    history[lane] = history[lane].filter((from) => from === version || Object.hasOwn(engines, from));
  }
  if (!Object.keys(deltas).length) {
    say("no engine the site serves differs from this one: no differences to carry");
  }
  fs.mkdirSync(folder, { recursive: true });
  fs.writeFileSync(path.join(folder, "index.json"),
    JSON.stringify({ format: MAGIC, engine: version, deltas, engines, history }, null, 1) + "\n");
  const table = Object.fromEntries(Object.entries(deltas)
    .map(([from, entry]) => [from, `${FOLDER}/${entry.file}?v=${entry.v}`]));
  const begun = Object.keys(starts).length
    ? JSON.stringify({ turns: start.turns, cut: start.turns.length, versions: start.parts.map(sha256), from: starts }) : "null";
  fs.writeFileSync(shimPath, shim.replace(PLACEHOLDER, () => `const ENGINE_DELTAS = ${JSON.stringify(table)};`)
    .replace(STARTS, () => `const ENGINE_STARTS = ${begun};`)
    .replace(FIRSTS, () => `const ENGINE_FIRSTS = ${Object.keys(firsts).length
      ? JSON.stringify({ ...(stages > 1 ? { versions: start.parts.slice(0, stages).map(sha256) } : { version: sha256(start.parts[0]) }), from: firsts }) : "null"};`));
  return { version, deltas, starts, firsts, engines, history, bytes: spent };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [lanePath, siteArg] = process.argv.slice(2);
  if (!lanePath) {
    console.error("usage: engine_delta.mjs <lane> [site]");
    process.exit(2);
  }
  const site = new URL(siteArg || process.env.CIVVIS_SITE || "https://civvis.ai/");
  const began = Date.now();
  const made = await publish(lanePath, site, { say: (line) => console.log(line) });
  if (made) {
    const count = Object.keys(made.deltas).length;
    console.log(`   ${count} engine difference${count === 1 ? "" : "s"}, ` +
      `${made.bytes.toLocaleString("en-US")} bytes in all, in ${((Date.now() - began) / 1000).toFixed(1)} s`);
  }
}
