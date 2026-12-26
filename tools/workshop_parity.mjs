#!/usr/bin/env node
// Check three locally supplied release artifacts. A common source checkout
// can't show that the player actually downloaded the matching versions.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {mkdtempSync, readFileSync, realpathSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {pathToFileURL} from 'node:url';

const digest = bytes => createHash('sha256').update(bytes).digest('hex');

function website(bytes) {
  const module = new WebAssembly.Module(bytes);
  assert.equal(WebAssembly.Module.imports(module).length, 0, 'unexpected browser module imports');
  const engine = new WebAssembly.Instance(module, {}).exports;
  return (path, body) => {
    const data = Buffer.from(JSON.stringify({path, method: body ? 'POST' : 'GET',
      body: body ? JSON.stringify(body) : '', seed: body?.seed ?? 1}));
    const ptr = engine.civvis_alloc(data.length);
    new Uint8Array(engine.memory.buffer, ptr, data.length).set(data);
    const answer = engine.civvis_request(ptr, data.length);
    const size = new DataView(engine.memory.buffer).getUint32(answer, true);
    const text = Buffer.from(engine.memory.buffer, answer + 4, size).toString('utf8');
    engine.civvis_free(answer, size + 4);
    const result = JSON.parse(text);
    if (result.error) throw new Error(path + ' ' + result.error);
    return result;
  };
}

function run(command, args, input = '') {
  const proc = spawnSync(command, args, {input, encoding: 'utf8', timeout: 15000, windowsHide: true});
  if (proc.error) throw proc.error;
  if (proc.status !== 0) throw new Error(command + ' failed. ' + proc.stderr.slice(-600));
  return proc;
}

function companion(binary, mirror, name) {
  const {stderr} = run(binary, ['--serve', '--mirror', mirror, '--workshop-agent', name]);
  const receipts = stderr.split(/\r?\n/).filter(line => line.startsWith('{'))
    .map(line => JSON.parse(line)).filter(r => r.kind === 'genome');
  assert.equal(receipts.length, 1, name + ' needs one planner receipt');
  return receipts[0];
}

// Run only the shipped assignment functions. Anchor on the deal's own
// declaration and return, without loading the gameplay event handlers.
const lua = String.raw`
local f = assert(io.open(arg[1]))
local text = f:read("*a")
f:close()
local code = assert(text:match('(local siteRanks = .-return dealt, table.concat%(rows, ","%)%s+end)'))
local chunk = assert(loadstring(code.."\nreturn siteTable, siteRanks"))
setfenv(chunk, {math=math,table=table,string=string,ipairs=ipairs,type=type,tonumber=tonumber})
local deal, ranks = chunk()
local enabled = {}
for _, name in ipairs(ranks) do enabled[name] = true end
for i=2,#arg do
    local n,seed = arg[i]:match("^(%d+),(%d+)$")
    local slots = {}
    for seat=1,tonumber(n) do slots[seat] = seat end
    local hand = deal({seed=tonumber(seed), enabled=enabled}, slots, function() return false end)
    print(table.concat(hand, ","))
end
`;

export function check(content, ask, probe) {
  const sql = readFileSync(join(content, 'CivvisSetup.sql'), 'utf8');
  assert.match(sql, /'CivvisLineups',\s*'site',\s*'Game',\s*'CIVVIS_LINEUP',\s*'BasicGameOptions'/);
  const modes = new Set(['site', 'split', 'strong', 'mixed', 'firaxis']);
  const picker = [...sql.matchAll(/\(\s*'CivvisLineups',\s*'(\w+)',\s*'([^']+)'/g)]
    .map(([, key, label]) => [key, label]).filter(([key]) => !modes.has(key));
  const references = new Set(['stock', 'oldguard', 'wheels']);
  const roster = ask('/rules').strategies.filter(row => !references.has(row.name));
  const ids = new Set(roster.map(row => row.name));
  assert.ok(ids.size > 1 && ids.size === roster.length, 'missing or duplicate strategy IDs');
  assert.deepEqual(picker.sort(), roster.map(row => [row.name, row.username]).sort(), 'Choose AI differs from the site');

  // The debugger needs a playable seat, even when asking about a named strategy.
  ask('/new', {spectate: false, force: true, state: false, seed: 781, num_players: 4,
    num_city_states: 3, width: 44, height: 28, map_script: 'continents', paused: true});
  const agents = [];
  for (const {name} of roster) {
    const reply = probe(name);
    assert.equal(reply.source, 'strategies::planner_named', name + ' used another planner');
    assert.equal(reply.strategy, name);
    assert.deepEqual(reply.forced, [], name + ' has extra experiment settings');
    const {genes} = ask('/debug', {op: 'genes', of: name, lean: true});
    assert.equal(genes.strategy, name);
    const on = genes.genes.filter(g => g.on).map(g => g.tag).sort();
    assert.ok(on.length && new Set(on).size === on.length && on.every(Boolean), name + ' needs distinct settings');
    assert.equal(on.length, genes.on, name + ' incomplete site reply');
    const actual = [...reply.production_on, ...reply.treatments].sort();
    const native = new Set(actual);
    assert.equal(native.size, actual.length, name + ' has duplicate settings');
    const site = new Set(on);
    const missing = on.filter(tag => !native.has(tag));
    const extra = actual.filter(tag => !site.has(tag));
    assert.deepEqual({missing, extra}, {missing: [], extra: []}, name + ' settings differ');
    agents.push({name, settings: on.length, sha256: digest(on.join('\n') + '\n')});
  }

  // ForwardSettle currently plays JackOfAllTrades. The next seats on
  // the website include calibration opponents, intentionally absent here.
  const distinct = roster.filter(row => row.name !== 'forward').length;
  const trials = [];
  for (let n = 2; n <= distinct; n++) {
    for (const seed of [1, 2147483648, 4294967295]) trials.push([n, seed]);
  }
  assert.ok(trials.length, 'no deals to compare');
  const rivals = join(content, 'CivvisRivals.lua');
  const hands = run('lua5.1', ['-', rivals, ...trials.map(pair => pair.join(','))], lua).stdout.trim().split(/\r?\n/);
  assert.equal(hands.length, trials.length, 'missing Workshop deals');
  for (const [i, [n, seed]] of trials.entries()) {
    const state = ask('/new', {seed, num_players: n, num_city_states: 2, width: 46, height: 32,
      map_script: 'continents', spectate: true, force: true, state: true, paused: true});
    assert.equal(state.seed, seed);
    const seats = state.players.filter(p => !p.is_minor && !p.is_barbarian).map(p => p.ai_agent);
    assert.equal(seats.length, n);
    assert.deepEqual(hands[i].split(','), seats, 'Workshop deal differs for ' + n + ' seats on seed ' + seed);
  }
  return {agents, deals: trials.length, setup_sha256: digest(sql), rivals_sha256: digest(readFileSync(rivals))};
}

if (process.argv[1] && pathToFileURL(realpathSync(process.argv[1])).href === import.meta.url) {
  if (process.argv.length !== 5) {
    console.error('Usage: node tools/workshop_parity.mjs civvis.wasm civvis_orders content');
    process.exit(2);
  }
  const [wasm, binary, content] = process.argv.slice(2).map(p => resolve(p));
  const mirror = mkdtempSync(join(tmpdir(), 'civvis-parity-'));
  try {
    const bytes = readFileSync(wasm);
    const result = check(content, website(bytes), name => companion(binary, mirror, name));
    console.log(JSON.stringify({...result, wasm_sha256: digest(bytes), orders_sha256: digest(readFileSync(binary))}, null, 2));
  } finally {
    rmSync(mirror, {recursive: true, force: true});
  }
}
