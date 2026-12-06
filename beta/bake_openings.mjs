#!/usr/bin/env node
// The first world a visit draws, played ahead of time.
//
// On a first visit the engine is ~3.2 MB of the ~4 MB the browser fetches,
// and nothing could be drawn until it had arrived, compiled and answered:
// the page sat on its loading card for the length of the download. Yet the
// answers the page needs for its first frame are fixed by the build and the
// world's seed — the engine imports nothing and is deterministic per seed —
// so this script asks the lane's own `civvis.wasm` for them now, for a small
// bank of seeds, exactly as the page would. `shim.js` picks one of these
// seeds for a first visit, draws its world from the baked answers while the
// engine downloads, and hands over to the engine, which has been asked the
// very same requests in the very same order, the moment it is ready.
//
// What is baked, per seed, is one gzip file of three answers:
//   state         GET /state?painted=&viewer=…&think=0&planet=1 (the opening read;
//                 the viewer id does not change the answer)
//   rules         GET /rules (the Future Era tree and the seat strategy vary by world)
//   gene_program  GET /gene-program
// asked after the requests the page makes before them (`/runtime`, the shim's
// opening `/pace`, `/machine-metrics`), so the engine is in the state it will
// be in for the visitor. The only settings the opening `/pace` carries are
// the pace and the finale hold; the answer is baked at the published site's
// defaults, and the shim uses the bank only when the visit would send those.
//
// And the world's first turns, the same way. A drawn world stood still until
// the engine arrived, which on a slow line is most of a first visit (3 s to
// the picture and 12 s to its first turn through 3 Mbit/s, 2026-12-06). The
// watching loop asks for each frame by naming the one it holds and the last
// thought it holds (`GET /state?have=…&think=…`), the engine answers the same
// whatever else it is asked in between and whoever asks, and so a second
// file a seed holds the answers to the first of those requests, each as what
// changed since the one before. `shim.js` hands them to the page in the
// engine's place, at a pace that has the last one shown as the engine comes
// level, while the engine — asked every one of them all the same — plays
// them again on arrival and takes over. Two things are proved here, per
// seed, before a recording is written: that the lane's own `shim.js` reads
// every frame back exactly (its `patchedFrame`, run from its source), and
// that a second engine asked the same frames with the page's other requests
// mixed in answers every one the same, byte for byte.
//
// And one world for each of the simulator's other pages (the AI Debugger,
// Doctor Strange, Edge of Tomorrow and the rest), which open on worlds of
// their own by posting one `/new` request before anything else. That
// request is read out of the lane's own `shim.js` (`modeWorld`, run from its
// source, for every page in its `SIMULATOR_PAGES`), the engine is asked it
// and then the same opening reads, and a second engine asked them in the
// order a page that does not wait asks them has to give the same bytes.
// Pages that post the same request share a file. Most are played by the
// visitor, and a world that waits for its player's move has no turns to
// record. The watched one, CIVVIS: Three Fronts, shows its world as its
// first civilization sees it (`modeEyes` in `shim.js`), and until
// 2026-12-06 asked the engine for that view once its first frame was in:
// its world stood still, seen from above, until the engine arrived. Its
// world is baked as that civilization sees it, the engines here being told
// whose eyes straight after the request that makes the world, which is
// where `shim.js` tells the visitor's, and its first turns are recorded as
// the stock world's are, held to the same two proofs.
//
// usage: node bake_openings.mjs <lane dir> <salt> [count] [turns]
//
// The lane is changed in place: `assets/openings/<seed>.json.gz`,
// `<seed>.turns.json.gz`, `<request>-<seed>.json.gz` and, for a watched
// page, `<request>-<seed>.turns.json.gz` are written, and the
// `OPENING_BANK = null` placeholder in `shim.js` becomes the bank (seeds,
// and the content hash each file is asked for by). A lane whose shim has no
// placeholder — a pinned revision from before this — is left alone, and one
// whose shim reads no recorded turns, or says nothing of its pages' worlds,
// is given none.
// Gzip rather than brotli because the file is decoded by the page itself
// (`DecompressionStream`, which reads no brotli: Chrome 157, 2026-12-06), so
// it reads the same from any static host: Cloudflare, the desktop app's local
// server, the publish check's.
//
// And beside each file its text again in brotli (`<name>.json.br` beside
// `<name>.json.gz`), which is what the site sends a browser that asks for
// the gzip file and reads brotli (`beta/_worker.js`): the browser decodes it
// on the way in and the shim, which has always read such a file as gzip or as
// its text, is handed the text. Gzip sees 32 KB back and a world's file is
// 2.5 MB of text, a recording 1 MB: in brotli a world is 140 KB where it is
// 190 KB in gzip, and its first 32 turns 68 KB where they are 145 KB
// (2026-12-06). Those are the bytes a first visit's world waits for and the
// bytes its engine waits behind.

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import zlib from "node:zlib";

// ------------------------------------------------------- the first turns

const text = (value) => JSON.stringify(value);
const isTree = (value) => value !== null && typeof value === "object";

// What turns `a` into `b`, in the form `patchedFrame` reads, or `undefined`
// when they are the same. Whatever is no longer to say whole than as what
// changed in it is said whole.
export function difference(a, b) {
  if (!isTree(a) || !isTree(b) || Array.isArray(a) !== Array.isArray(b)) {
    return a === b ? undefined : { $: b };
  }
  const node = Array.isArray(a) ? arrayDifference(a, b) : objectDifference(a, b);
  return node !== undefined && text({ $: b }).length <= text(node).length ? { $: b } : node;
}

function objectDifference(a, b) {
  const node = { k: {} };
  let any = false;
  for (const key of Object.keys(b)) {
    if (!Object.hasOwn(a, key)) {
      node.k[key] = { $: b[key] };
      any = true;
      continue;
    }
    const inner = difference(a[key], b[key]);
    if (inner !== undefined) {
      node.k[key] = inner;
      any = true;
    }
  }
  const gone = Object.keys(a).filter((key) => !Object.hasOwn(b, key));
  if (gone.length) {
    node.d = gone;
    any = true;
  }
  // The reader keeps the old keys in their order and puts the new ones
  // after. An object whose keys came out in another order is sent whole,
  // which is also all that has changed in one whose keys only moved.
  const kept = Object.keys(a).filter((key) => Object.hasOwn(b, key));
  const made = Object.keys(Object.fromEntries(
    [...kept, ...Object.keys(b).filter((key) => !Object.hasOwn(a, key))].map((key) => [key, 0])));
  const wanted = Object.keys(b);
  if (!made.every((key, at) => key === wanted[at])) return { $: b };
  return any ? node : undefined;
}

// An array either place by place — right for one whose members change where
// they stand, as units do — or as runs of the old array and values of its
// own, right for one that drops members from its front and takes new ones at
// its end, as the movement trails do. Whichever is smaller.
function arrayDifference(a, b) {
  const was = a.map(text);
  const now = b.map(text);
  if (was.length === now.length && was.every((value, at) => value === now[at])) return undefined;
  const placed = { n: b.length, c: {} };
  for (let at = 0; at < b.length; at++) {
    if (at >= a.length) placed.c[at] = { $: b[at] };
    else if (was[at] !== now[at]) placed.c[at] = difference(a[at], b[at]);
  }
  const starts = new Map();
  was.forEach((value, at) => {
    const list = starts.get(value);
    if (!list) starts.set(value, [at]);
    else if (list.length < 8) list.push(at);
  });
  const runs = [];
  let next = 0; // where a run of the old array would carry on from
  for (let at = 0; at < b.length;) {
    let best = null;
    for (const start of [next, ...(starts.get(now[at]) || [])]) {
      let length = 0;
      while (at + length < b.length && start + length < a.length && was[start + length] === now[at + length]) length++;
      if (length && (!best || length > best[1])) best = [start, length];
    }
    if (best) {
      runs.push(best);
      at += best[1];
      next = best[0] + best[1];
      continue;
    }
    const last = runs[runs.length - 1];
    if (last && !Array.isArray(last)) last.$.push(b[at]);
    else runs.push({ $: [b[at]] });
    at++;
  }
  const spliced = { s: runs };
  return text(spliced).length < text(placed).length ? spliced : placed;
}

// The page's first turns of one world: the request the watching loop makes
// for each frame, and the engine's answer. `mixed` asks what else the page
// asks while it watches, in between, as it does at times of its own choosing.
export function firstTurns(ask, seed, state, turns, mixed) {
  const frames = [];
  for (let turn = 0; turn < turns; turn++) {
    if (state.spectate !== true || state.pace !== 0 || state.paused === true || state.finished === true ||
        (state.winner !== undefined && state.winner !== null)) break;
    const cursor = state.ai_reasoning ? state.ai_reasoning.cursor : null;
    if (![state.seed, state.turn, state.frame_sequence, cursor].every(Number.isSafeInteger)) break;
    const have = `${state.seed}:${state.turn}:0:${state.frame_sequence}`;
    const think = String(cursor);
    const bytes = ask("GET", `/state?have=${have}&think=${think}`, "", seed);
    if (mixed) {
      if (turn === 0) {
        ask("GET", "/rules", "", seed);
        ask("GET", "/live-pause", "", seed);
      }
      if (turn % 3 === 0) ask("POST", "/spectator-status", JSON.stringify({ paused: false }), seed);
      if (turn % 4 === 1) ask("GET", "/machine-metrics", "", seed);
    }
    state = JSON.parse(bytes.toString("utf8"));
    if (!state || typeof state !== "object" || state.error) {
      throw new Error(`seed ${seed}: the engine's answer for the frame after ${have} is not a world`);
    }
    frames.push({ have, think, bytes, state });
  }
  return frames;
}

// One seed's recording as the file `shim.js` reads: the first frame whole,
// each one after as what changed. `others` is the same frames from a second
// engine, asked among the page's other requests and by another viewer: it
// must have answered every one the same. `patchedFrame` is the lane's own
// reader. `null` when there is nothing to record.
export function recording(seed, frames, others, patchedFrame) {
  if (!frames.length) return null;
  if (others.length !== frames.length || others.some((other, at) => !other.bytes.equals(frames[at].bytes))) {
    throw new Error(`seed ${seed}: the engine did not play the same first turns twice`);
  }
  const entries = [];
  let last = null;
  for (const { have, think, state } of frames) {
    let entry = { have, think, frame: state };
    if (last !== null) {
      const patch = difference(last, state) || { k: {} };
      if (text(patchedFrame(last, patch)) === text(state)) entry = { have, think, patch };
    }
    entries.push(entry);
    last = state;
  }
  // And the whole of it, read back as the page will read it.
  const read = JSON.parse(text({ frames: entries })).frames;
  let shown = null;
  read.forEach((entry, at) => {
    shown = entry.patch ? patchedFrame(shown, entry.patch) : entry.frame;
    if (text(shown) !== text(frames[at].state)) {
      throw new Error(`seed ${seed}: recorded frame ${at + 1} does not read back as the engine's`);
    }
  });
  return zlib.gzipSync(Buffer.from(text({ frames: entries })), { level: 9 });
}

// A lane's own reader of a recorded frame, from the source of its `shim.js`,
// or `null` for a shim that reads none.
export function patchReader(shim) {
  const found = /\/\/ <opening-turns-patch>\n([\s\S]*?)\/\/ <\/opening-turns-patch>/.exec(shim);
  return found ? new Function(`${found[1]}\nreturn patchedFrame;`)() : null;
}

// ------------------------------------------------------- the other pages

// The `/new` request each simulator page of this shim posts when its link
// names nothing of its own, as the text it posts: `{<mode>: <request>}`.
// Empty for a shim that does not say (`// <mode-worlds>`), and a mode that
// asks for nothing but the stock world is left out.
export function modeRequests(shim) {
  const worlds = /\/\/ <mode-worlds>\n([\s\S]*?)\/\/ <\/mode-worlds>/.exec(shim);
  const pages = /^  const SIMULATOR_PAGES = (\{.*\});$/m.exec(shim);
  if (!worlds || !pages) return {};
  const modeWorld = new Function(`${worlds[1]}\nreturn modeWorld;`)();
  const requests = {};
  for (const mode of new Set(Object.values(new Function(`return ${pages[1]};`)()))) {
    const world = modeWorld(mode);
    // As `OPENING_PRESET` in shim.js ends it.
    if (Object.keys(world).length) requests[mode] = JSON.stringify({ ...world, force: true });
  }
  return requests;
}

// The simulator pages of this shim that watch their world as its first
// civilization sees it (`modeEyes`, beside `modeWorld`). None for a shim
// that does not say: its pages ask for the view themselves, and it reads no
// recording of a page's own world.
export function modesWithEyes(shim) {
  const worlds = /\/\/ <mode-worlds>\n([\s\S]*?)\/\/ <\/mode-worlds>/.exec(shim);
  const pages = /^  const SIMULATOR_PAGES = (\{.*\});$/m.exec(shim);
  if (!worlds || !pages) return [];
  const eyes = new Function(`${worlds[1]}\nreturn typeof modeEyes === "function" ? modeEyes : null;`)();
  if (!eyes) return [];
  return [...new Set(Object.values(new Function(`return ${pages[1]};`)()))].filter((mode) => eyes(mode) === true);
}

// The opening answers of the world one such request makes, as the engine's
// own bytes: `{state, rules, gene_program}`. `ask` and `again` are two
// engines that have been asked nothing. The first is asked as a page that
// waits for its world asks; the second as one drawing from the bank does,
// which waits for nothing and so has its other reads in between.
//
// `eyes` is a page that watches as its first civilization sees: both
// engines are told whose eyes straight after the world is asked for, the
// answers are the world seen so, and `view` in what is returned is that
// civilization's id. It is the first major civilization of the world, which
// is the one the page picks (`frontsRead` in web/assets/app_debugger.js).
export function modeOpening(ask, again, seed, request, settings, eyes = false) {
  const made = JSON.parse(ask("POST", "/new", request, seed).toString("utf8"));
  if (!made || typeof made !== "object" || made.error) {
    throw new Error(`the engine did not make the world ${request} asks for (${made && made.error})`);
  }
  let view = null;
  if (eyes) {
    const first = (Array.isArray(made.players) ? made.players : [])
      .find((player) => !player.is_minor && !player.is_barbarian && !player.is_free_city);
    if (!first || !Number.isSafeInteger(first.id)) {
      throw new Error(`the world ${request} asks for has no civilization to watch through`);
    }
    view = first.id;
    const seen = JSON.parse(ask("POST", "/view", JSON.stringify({ player: view }), seed).toString("utf8"));
    if (!seen || typeof seen !== "object" || seen.error) {
      throw new Error(`the engine did not show the world ${request} asks for through a civilization's eyes (${seen && seen.error})`);
    }
  }
  ask("GET", "/runtime", "", seed);
  ask("POST", "/pace", JSON.stringify(settings), seed);
  ask("GET", "/machine-metrics", "", seed);
  const opening = {
    gene_program: ask("GET", "/gene-program", "", seed),
    state: ask("GET", "/state?painted=&viewer=baked&think=0&planet=1", "", seed),
    rules: ask("GET", "/rules", "", seed),
  };
  again("POST", "/new", request, seed);
  if (eyes) again("POST", "/view", JSON.stringify({ player: view }), seed);
  again("POST", "/pace", JSON.stringify(settings), seed);
  again("GET", "/machine-metrics", "", seed);
  const second = {
    gene_program: again("GET", "/gene-program", "", seed),
    state: again("GET", "/state?painted=&viewer=again&think=0&planet=1", "", seed),
    rules: again("GET", "/rules", "", seed),
  };
  for (const name of Object.keys(opening)) {
    const parsed = JSON.parse(opening[name].toString("utf8"));
    if (!parsed || typeof parsed !== "object" || parsed.error) {
      throw new Error(`the engine's ${name} answer for ${request} is not a world`);
    }
    if (!opening[name].equals(second[name])) {
      throw new Error(`the engine did not open the world ${request} asks for the same way twice (${name})`);
    }
  }
  const world = JSON.parse(opening.state.toString("utf8"));
  if (world.seed !== seed) {
    throw new Error(`the world ${request} asks for is not the seed's`);
  }
  if (!eyes) return opening;
  if (world.view_player !== view) {
    throw new Error(`the world ${request} asks for is not seen through its first civilization's eyes`);
  }
  return { ...opening, view };
}

// A watched page's first turns as the file `shim.js` reads, from the two
// engines that opened its world (`modeOpening`): the first asked each frame
// as the watching loop asks, the second among the page's other requests and
// by another viewer. `null` when there is nothing to record.
export function modeTurns(ask, again, seed, opening, turns, patchedFrame) {
  const state = JSON.parse(opening.state.toString("utf8"));
  return recording(
    seed, firstTurns(ask, seed, state, turns, false), firstTurns(again, seed, state, turns, true), patchedFrame);
}

// One gzip file of a world's opening answers, as `shim.js` reads it.
function packedOpening(opening) {
  return zlib.gzipSync(Buffer.concat([
    Buffer.from('{"state":'), opening.state, Buffer.from(',"rules":'), opening.rules,
    Buffer.from(',"gene_program":'), opening.gene_program, Buffer.from("}"),
  ]), { level: 9 });
}

// ------------------------------------------------------- the brotli copies

const brotli = promisify(zlib.brotliCompress);

// The text of one of the bank's gzip files, in brotli at its slowest setting
// and widest window, as publish.sh writes the engine's and the scripts'
// copies. It is read back here: what the site sends in a file's place has to
// be that file's text, byte for byte.
export async function brotliCopy(gzipped) {
  const said = zlib.gunzipSync(gzipped);
  const copy = await brotli(said, { params: {
    [zlib.constants.BROTLI_PARAM_QUALITY]: zlib.constants.BROTLI_MAX_QUALITY,
    [zlib.constants.BROTLI_PARAM_LGWIN]: 24,
    [zlib.constants.BROTLI_PARAM_SIZE_HINT]: said.length,
  } });
  if (!zlib.brotliDecompressSync(copy).equals(said)) throw new Error("a brotli copy does not read back as its file");
  return copy;
}

// The name of a bank file's brotli copy, or `null` for a file that has none.
export function brotliName(name) {
  return name.endsWith(".json.gz") ? `${name.slice(0, -".gz".length)}.br` : null;
}

// A brotli copy beside every file of the bank in `folder`: how many, and
// their bytes. A folder that cannot have them all is left with none. The
// compressing runs off this thread, every file at once.
export async function writeBrotliCopies(folder) {
  const names = fs.readdirSync(folder).filter((name) => brotliName(name) !== null).sort();
  try {
    const copies = await Promise.all(names.map((name) => brotliCopy(fs.readFileSync(path.join(folder, name)))));
    names.forEach((name, at) => fs.writeFileSync(path.join(folder, brotliName(name)), copies[at]));
    return { files: names.length, bytes: copies.reduce((sum, copy) => sum + copy.length, 0) };
  } catch (error) {
    for (const name of names) fs.rmSync(path.join(folder, brotliName(name)), { force: true });
    throw error;
  }
}

// ------------------------------------------------------- the command line

async function main() {
  const [lane, salt, countArg, turnsArg] = process.argv.slice(2);
  if (!lane || !salt) {
    console.error("usage: node bake_openings.mjs <lane dir> <salt> [count] [turns]");
    process.exit(2);
  }
  const count = Math.max(1, Math.min(32, Number(countArg || 8) || 8));
  // How many of a world's first turns are recorded. Thirty-two are about
  // 200 KB a seed and what a 3 Mbit/s line needs to stay in motion until its
  // engine is in; each turn after costs more than the one before (60 are
  // 680 KB), and the engine has every recorded turn to play again.
  const turnCount = Math.max(0, Math.min(120, Number(turnsArg ?? 32) || 0));
  const shimPath = path.join(lane, "shim.js");
  const wasmPath = path.join(lane, "civvis.wasm");
  const PLACEHOLDER = "const OPENING_BANK = null;";

  const shim = fs.readFileSync(shimPath, "utf8");
  if (!shim.includes(PLACEHOLDER)) {
    console.log("   this revision's shim takes no baked openings; none written");
    return;
  }
  // The opening settings the published site sends when the visitor has chosen
  // none. Read from the shim itself so the two cannot drift apart.
  const constant = (name) => {
    const found = new RegExp(`const ${name} = (\\d+);`).exec(shim);
    if (!found) throw new Error(`shim.js no longer defines ${name}`);
    return Number(found[1]);
  };
  const settings = {
    ms: constant("PUBLISHED_SITE_PACE_MS"),
    between_game_countdown_ms: constant("DEFAULT_FINALE_MS"),
  };

  const patchedFrame = patchReader(shim);

  const module = await WebAssembly.compile(fs.readFileSync(wasmPath));

  async function engine() {
    const exports = (await WebAssembly.instantiate(module, {})).exports;
    return (method, target, body, seed) => {
      const asked = new TextEncoder().encode(JSON.stringify({ method, path: target, body: body || "", seed }));
      const at = exports.civvis_alloc(asked.length);
      new Uint8Array(exports.memory.buffer, at, asked.length).set(asked);
      const answer = exports.civvis_request(at, asked.length);
      const length = new DataView(exports.memory.buffer).getUint32(answer, true);
      const bytes = Buffer.from(exports.memory.buffer.slice(answer + 4, answer + 4 + length));
      exports.civvis_free(answer, 4 + length);
      return bytes;
    };
  }

  // The bank's seeds come from the build, so every build shows new worlds and
  // rebuilding one revision bakes the same ones.
  function seedFor(index) {
    const digest = crypto.createHash("sha256").update(`${salt}:opening:${index}`).digest();
    return (digest.readUInt32LE(0) % 0xffffffff) + 1;
  }

  const folder = path.join(lane, "assets", "openings");
  fs.rmSync(folder, { recursive: true, force: true });
  fs.mkdirSync(folder, { recursive: true });
  const seeds = {};
  let turns = {};
  let largest = 0;
  let largestTurns = 0;
  let recordTurns = turnCount > 0 && patchedFrame !== null;
  const began = Date.now();
  for (let index = 0; index < count; index++) {
    const seed = seedFor(index);
    if (Object.hasOwn(seeds, seed)) continue;
    const ask = await engine();
    ask("GET", "/runtime", "", seed);
    ask("POST", "/pace", JSON.stringify(settings), seed);
    ask("GET", "/machine-metrics", "", seed);
    const geneProgram = ask("GET", "/gene-program", "", seed);
    const state = ask("GET", "/state?painted=&viewer=baked&think=0&planet=1", "", seed);
    const rules = ask("GET", "/rules", "", seed);
    // The first turns cost only a head start, as the openings do, so a seed
    // that cannot be recorded leaves the build without recordings, said aloud,
    // and not without its openings.
    if (recordTurns) {
      try {
        // A second engine, asked the same frames among the page's other
        // requests and by another viewer.
        const again = await engine();
        again("GET", "/runtime", "", seed);
        again("POST", "/pace", JSON.stringify(settings), seed);
        again("GET", "/machine-metrics", "", seed);
        again("GET", "/gene-program", "", seed);
        const reopened = JSON.parse(again("GET", "/state?painted=&viewer=again&think=0&planet=1", "", seed).toString("utf8"));
        const packedTurns = recording(
          seed,
          firstTurns(ask, seed, JSON.parse(state.toString("utf8")), turnCount, false),
          firstTurns(again, seed, reopened, turnCount, true),
          patchedFrame);
        if (packedTurns) {
          fs.writeFileSync(path.join(folder, `${seed}.turns.json.gz`), packedTurns);
          turns[seed] = crypto.createHash("sha256").update(packedTurns).digest("hex").slice(0, 16);
          largestTurns = Math.max(largestTurns, packedTurns.length);
        }
      } catch (error) {
        console.log(`::warning::the opening turns could not be recorded (${error.message}); a first visit's world waits for the engine to move`);
        recordTurns = false;
        for (const recorded of Object.keys(turns)) fs.rmSync(path.join(folder, `${recorded}.turns.json.gz`), { force: true });
        turns = {};
      }
    }
    for (const [name, bytes] of [["state", state], ["rules", rules], ["gene_program", geneProgram]]) {
      const parsed = JSON.parse(bytes.toString("utf8"));
      if (!parsed || typeof parsed !== "object" || parsed.error) {
        throw new Error(`seed ${seed}: the engine's ${name} answer is not a world (${bytes.toString("utf8").slice(0, 120)})`);
      }
    }
    const packed = packedOpening({ state, rules, gene_program: geneProgram });
    fs.writeFileSync(path.join(folder, `${seed}.json.gz`), packed);
    seeds[seed] = crypto.createHash("sha256").update(packed).digest("hex").slice(0, 16);
    largest = Math.max(largest, packed.length);
  }

  // The pace the engine keeps when the shim names none — what a visit off the
  // published site, which sends only the finale hold, opens at.
  const fresh = await engine();
  const firstSeed = Number(Object.keys(seeds)[0]);
  fresh("GET", "/runtime", "", firstSeed);
  const enginePace = JSON.parse(fresh("GET", "/state?painted=&viewer=baked&think=0&planet=1", "", firstSeed).toString("utf8")).pace;
  if (typeof enginePace !== "number") throw new Error("the engine's state no longer says its pace");

  // The other pages' worlds: one seed a request, drawn from the build as the
  // bank's are. They cost only a head start too, so a request the engine
  // will not make the same way twice leaves the build without them, said
  // aloud, and not without its openings.
  //
  // A world seen through a civilization's eyes is another file than the
  // same request's seen from above, and has a recording beside it. Its
  // turns cost only a head start as well: one that cannot be recorded
  // leaves the page its world, drawn and waiting for the engine to move.
  let modes = {};
  let modeBytes = 0;
  let modeTurnBytes = 0;
  const written = {};
  try {
    const watching = turnCount > 0 && patchedFrame !== null ? modesWithEyes(shim) : [];
    for (const [mode, request] of Object.entries(modeRequests(shim))) {
      const eyes = watching.includes(mode);
      const world = eyes ? `${request} through its first civilization's eyes` : request;
      if (!Object.hasOwn(written, world)) {
        const named = crypto.createHash("sha256").update(world).digest("hex").slice(0, 12);
        const digest = crypto.createHash("sha256").update(`${salt}:page:${world}`).digest();
        const seed = (digest.readUInt32LE(0) % 0xffffffff) + 1;
        const ask = await engine();
        const again = await engine();
        const opening = modeOpening(
          ask, again, seed, request, { between_game_countdown_ms: settings.between_game_countdown_ms }, eyes);
        const packed = packedOpening(opening);
        fs.writeFileSync(path.join(folder, `${named}-${seed}.json.gz`), packed);
        modeBytes += packed.length;
        written[world] = {
          preset: request,
          at: `${named}-`,
          seeds: { [seed]: crypto.createHash("sha256").update(packed).digest("hex").slice(0, 16) },
        };
        if (eyes) {
          written[world].view = opening.view;
          try {
            const packedTurns = modeTurns(ask, again, seed, opening, turnCount, patchedFrame);
            if (packedTurns) {
              fs.writeFileSync(path.join(folder, `${named}-${seed}.turns.json.gz`), packedTurns);
              written[world].turns = { [seed]: crypto.createHash("sha256").update(packedTurns).digest("hex").slice(0, 16) };
              modeTurnBytes += packedTurns.length;
            } else {
              console.log(`::warning::the ${mode} page's world plays no turns by itself at the pace it opens at; it waits for the engine to move`);
            }
          } catch (error) {
            console.log(`::warning::the ${mode} page's first turns could not be recorded (${error.message}); its world waits for the engine to move`);
            fs.rmSync(path.join(folder, `${named}-${seed}.turns.json.gz`), { force: true });
            delete written[world].turns;
          }
        }
      }
      modes[mode] = written[world];
    }
  } catch (error) {
    console.log(`::warning::the simulator pages' own worlds could not be baked (${error.message}); they wait for the engine`);
    for (const world of Object.values(written)) {
      for (const seed of Object.keys(world.seeds)) {
        fs.rmSync(path.join(folder, `${world.at}${seed}.json.gz`), { force: true });
        fs.rmSync(path.join(folder, `${world.at}${seed}.turns.json.gz`), { force: true });
      }
    }
    modes = {};
    modeBytes = 0;
    modeTurnBytes = 0;
  }

  // What the site sends in each file's place to a browser that reads brotli.
  let copies = null;
  const copying = Date.now();
  try {
    copies = await writeBrotliCopies(folder);
  } catch (error) {
    console.log(`::warning::the bank has no brotli copies (${error.message}); its files go out in gzip`);
  }

  const bank = { settings, engine_pace: enginePace, seeds };
  if (Object.keys(turns).length) bank.turns = turns;
  if (Object.keys(modes).length) bank.modes = modes;
  fs.writeFileSync(shimPath, shim.replace(PLACEHOLDER, `const OPENING_BANK = ${JSON.stringify(bank)};`));
  console.log(`   ${Object.keys(seeds).length} openings baked in ${((Date.now() - began) / 1000).toFixed(1)} s, ` +
    `largest ${largest.toLocaleString("en-US")} bytes` +
    (Object.keys(turns).length
      ? `; the first ${turnCount} turns of ${Object.keys(turns).length}, largest ${largestTurns.toLocaleString("en-US")} bytes`
      : "") +
    (Object.keys(modes).length
      ? `; the worlds of ${Object.keys(modes).length} other pages, ${modeBytes.toLocaleString("en-US")} bytes in all` +
        (modeTurnBytes ? `, and the first turns of the watched one, ${modeTurnBytes.toLocaleString("en-US")} bytes` : "")
      : "") +
    (copies
      ? `; ${copies.files} brotli copies in ${((Date.now() - copying) / 1000).toFixed(1)} s, ${copies.bytes.toLocaleString("en-US")} bytes in all`
      : ""));
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) await main();
