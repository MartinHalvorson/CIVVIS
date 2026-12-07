// Play the engine's default opening world to a turn and report time, memory and a hash of the world.
//
//   node [v8 flags] bench.mjs civvis.wasm TURN [seats-per-request]
//
// Prints one JSON line: {turn, requests, instantiate_ms, play_ms, max_rss_mb, engine_mb, hash, split}
// `split` is the play time to each tenth of the way, so a run that tiers up late shows where.
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";

const [file, turnArg, countArg] = process.argv.slice(2);
const target = Number(turnArg || 30);
const count = Number(countArg || 8);
const t0 = performance.now();
// Compiled synchronously: with eager compilation (--no-wasm-lazy-compilation) an awaited
// instantiate leaves nothing holding Node's event loop open, and the process exits silently.
const instance = new WebAssembly.Instance(new WebAssembly.Module(readFileSync(file)), {});
const engine = instance.exports;
const instantiateMs = performance.now() - t0;

function take(ptr) {
  const length = new DataView(engine.memory.buffer).getUint32(ptr, true);
  const bytes = new Uint8Array(engine.memory.buffer.slice(ptr + 4, ptr + 4 + length));
  engine.civvis_free(ptr, 4 + length);
  return new TextDecoder().decode(bytes);
}

function request(method, path, body) {
  const encoded = new TextEncoder().encode(JSON.stringify({ method, path, body: body || "", seed: 1 }));
  const inPtr = engine.civvis_alloc(encoded.length);
  new Uint8Array(engine.memory.buffer, inPtr, encoded.length).set(encoded);
  return take(engine.civvis_request(inPtr, encoded.length));
}

const started = performance.now();
let turn = 0;
let requests = 0;
let answer = "";
const split = [];
while (turn < target) {
  answer = request("POST", "/step", JSON.stringify({ count }));
  requests += 1;
  const state = JSON.parse(answer);
  if (state.error) throw new Error(`engine: ${state.error}`);
  const before = turn;
  turn = Number(state.turn || 0);
  for (let tenth = split.length + 1; tenth <= 10 && turn >= (target * tenth) / 10; tenth += 1) {
    split.push(Math.round(performance.now() - started));
  }
  if (requests > 200000 || (requests > 50 && turn === 0)) throw new Error("the world is not advancing");
  void before;
}
const playMs = performance.now() - started;
const world = request("GET", "/state", "");
console.log(JSON.stringify({
  turn,
  requests,
  instantiate_ms: Math.round(instantiateMs),
  play_ms: Math.round(playMs),
  max_rss_mb: Math.round(process.resourceUsage().maxRSS / 1024),
  engine_mb: Math.round(engine.memory.buffer.byteLength / 1048576),
  hash: createHash("sha256").update(world).digest("hex").slice(0, 16),
  split,
}));
