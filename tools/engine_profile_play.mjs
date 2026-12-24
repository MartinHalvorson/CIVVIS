#!/usr/bin/env node
// engine_profile_play.mjs ENGINE.wasm SEED TURNS OUT
//
// Plays the world civvis.ai opens on (six majors and nine city-states on a
// Continents globe, watched, every turn's document read) in an engine that
// counts what it runs, and writes the counts it holds afterwards. Started by
// tools/engine_profile.py, which reads the file: one line of six addresses,
// then the counters, the functions they belong to, and the names.
import {readFileSync, writeFileSync} from 'node:fs';

const [, , engine, seedText, turnsText, out] = process.argv;
const seed = Number(seedText), turns = Number(turnsText);
const {instance} = await WebAssembly.instantiate(readFileSync(engine), {});
const wasm = instance.exports, encoder = new TextEncoder(), decoder = new TextDecoder();

function ask(method, path, body) {
  const request = encoder.encode(JSON.stringify({method, path, body: body ? JSON.stringify(body) : '', seed}));
  const at = wasm.civvis_alloc(request.length);
  new Uint8Array(wasm.memory.buffer, at, request.length).set(request);
  const answer = wasm.civvis_request(at, request.length);
  const length = new DataView(wasm.memory.buffer).getUint32(answer, true);
  const value = JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, answer + 4, length)));
  wasm.civvis_free(answer, length + 4);
  if (value.error) throw new Error(value.error);
  return value;
}

ask('POST', '/new', {seed, num_players: 6, num_city_states: 9, width: 74, height: 46, map_script: 'continents',
  map_topology: 'planet', game_speed: 'online', max_turns: 250, spectate: true, paused: false, force: true});
ask('POST', '/pace', {ms: 0, paused: false});
let state = ask('GET', '/state?painted=&viewer=h&think=0'), thought = state.ai_reasoning?.cursor ?? 0;
while (!state.finished && state.turn < turns) {
  const held = `${state.seed}:${state.turn}:0:${state.frame_sequence}`;
  const next = ask('GET', `/state?painted=&viewer=h&have=${held}&think=${thought}`);
  if (next.turn === state.turn && next.frame_sequence === state.frame_sequence && !next.finished) throw new Error('the world did not advance');
  thought = next.ai_reasoning?.cursor ?? thought;
  state = next;
}

const at = [0, 1, 2, 3, 4, 5].map(which => wasm.civvis_counts(which) >>> 0);
const memory = Buffer.from(wasm.memory.buffer);
writeFileSync(out, Buffer.concat([Buffer.from(JSON.stringify(at) + '\n'),
  memory.subarray(at[0], at[1]), memory.subarray(at[2], at[3]), memory.subarray(at[4], at[5])]));
console.log(`seed ${seed}: played to turn ${state.turn}`);
