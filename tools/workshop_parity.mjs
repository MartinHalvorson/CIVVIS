#!/usr/bin/env node
// Check locally supplied, trusted site and Workshop releases, optionally
// including the matching desktop app. A common source checkout
// can't show that the player actually downloaded the matching versions.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {existsSync, mkdtempSync, readFileSync, realpathSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {fileURLToPath, pathToFileURL} from 'node:url';
import {isDeepStrictEqual} from 'node:util';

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

function run(command, args, input = '', timeout = 15000) {
  const proc = spawnSync(command, args, {input, encoding: 'utf8', timeout, windowsHide: true});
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

// Load the actual text pages once per check. Each request uses a fresh
// seat and no board; this exercises the same constructor as the first turn.
const embedded = String.raw`
local path = arg[1] .. "/"
local env = {assert=assert, error=error, math=math, table=table, string=string,
  pairs=pairs, ipairs=ipairs, next=next, type=type, tonumber=tonumber, tostring=tostring,
  select=select, unpack=unpack, setmetatable=setmetatable, getmetatable=getmetatable,
  rawset=rawset, rawget=rawget}
function env.include(name)
  assert(name=="CivvisPlanner" or name:match("^CivvisPlanner%d%d%d%d$"))
  setfenv(assert(loadfile(path..name..".lua")),env)()
end
env.include("CivvisPlanner")
local planner = assert(env.CivvisPlanner)
assert(planner.version == 1)
print(planner.module)
print(planner.shared or '-')
for i=2,#arg do
  local seat = planner.new(0)
  print(seat:decide(arg[i].."\n"))
end
`;

function builtIn(content, roster, hasApp) {
  const loader = join(content, 'CivvisPlanner.lua');
  const info = join(content, 'CivvisRivals.modinfo');
  const version = existsSync(info)
    ? Number(readFileSync(info, 'utf8').match(/<Mod\b[^>]*\bversion=["'](\d+)["']/)?.[1])
    : null;
  assert.ok(version === null || version > 0, 'missing Workshop version');
  if (!existsSync(loader) && hasApp) {
    assert.ok(version === null || version < 13, 'this Workshop version requires a built-in planner');
    return null;
  }
  assert.ok(existsSync(loader), 'no built-in planner in this Workshop release');
  const request = (format, plan) => JSON.stringify({seat: 0, turn: 0, frame: 0, plan, format});
  const requests = [request('roster', 'civvis'), ...roster.map(r => request('genome', 'workshop:' + r.name))];
  const output = run('lua5.1', ['-', content, ...requests], embedded, 120000).stdout.trim().split(/\r?\n/);
  assert.equal(output.length, requests.length + 2, 'incomplete built-in planner replies');
  const module = output.shift();
  assert.match(module, /^[a-f0-9]{64}$/, 'missing planner module ID');
  const shared = output.shift();
  assert.match(shared, /^(?:-|[a-f0-9]{64})$/, 'invalid shared source ID');
  const names = JSON.parse(output.shift());
  assert.deepEqual(names, Object.fromEntries(roster.map(row => [row.name, row.username])),
    'built-in planner roster differs from the site');
  const plans = new Map(roster.map(({name}, i) => [name, JSON.parse(output[i])]));
  // A matched pair of older browser and Workshop planners can both lack
  // #12079. Check the settings the packaged player actually enables.
  if (version >= 15) {
    for (const [name, plan] of plans) {
      const active = [...plan.production_on, ...plan.treatments, ...(plan.only_in_civ6 ?? []), ...plan.forced];
      assert.ok(!active.includes('nuclear-goal-needs-a-launcher'),
        name + ' blocks nuclear projects. Rebuild the planner with #12079.');
    }
  }
  return {module, plans, shared: shared === '-' ? null : shared};
}

// Equal settings can still invoke different tactical code. A published
// module knows its source commit. A local development build may not.
function committedPolicy(commit) {
  const tool = fileURLToPath(new URL('workshop_sources.py', import.meta.url));
  return run('python3', [tool, commit], '', 120000).stdout.trim();
}

export function compareSources(commit, shared, required, fingerprint = committedPolicy) {
  if (!shared || !/^[0-9a-f]{40}$/.test(commit ?? '')) {
    assert.ok(!required, 'release comparison requires a stamped site and packaged strategy source ID');
    return {site_commit: commit ?? null, shared_source_match: null};
  }
  assert.match(shared, /^[0-9a-f]{64}$/, 'invalid shared source ID');
  assert.equal(shared, fingerprint(commit), 'different game or strategy sources at site commit ' + commit);
  return {site_commit: commit, shared_source_match: true};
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
  return compare(content, ask, probe);
}

// Report a change of settings even if the site and the Workshop still
// deal identical seats. A release must stop at the first drift.
function compare(content, ask, probe, status) {
  const sql = readFileSync(join(content, 'CivvisSetup.sql'), 'utf8');
  assert.match(sql, /'CivvisLineups',\s*'site',\s*'Game',\s*'CIVVIS_LINEUP',\s*'BasicGameOptions'/);
  const modes = new Set(['site', 'split', 'strong', 'mixed', 'firaxis']);
  const picker = [...sql.matchAll(/\(\s*'CivvisLineups',\s*'(\w+)',\s*'([^']+)'/g)]
    .map(([, key, label]) => [key, label]).filter(([key]) => !modes.has(key));
  const references = new Set(['stock', 'oldguard', 'wheels']);
  // Nor does the mod offer what the site plays by name only (strategies::BY_NAME_ONLY).
  const roster = ask('/rules').strategies.filter(row => !references.has(row.name) && !row.by_name_only);
  const ids = new Set(roster.map(row => row.name));
  assert.ok(ids.size > 1 && ids.size === roster.length, 'missing or duplicate strategy IDs');
  const labels = roster.map(row => [row.name, row.username]).sort();
  picker.sort();
  if (status) status.picker_match = isDeepStrictEqual(picker, labels);
  assert.deepEqual(picker, labels, 'Choose AI differs from the site');

  // The debugger needs a playable seat, even when asking about a named strategy.
  ask('/new', {spectate: false, force: true, state: false, seed: 781, num_players: 4,
    num_city_states: 3, width: 44, height: 28, map_script: 'continents', paused: true});
  const agents = [], differences = [];
  const planner = builtIn(content, roster, Boolean(probe));
  if (status) {
    status.planner_sha256 = planner.module;
    status.shared_sha256 = planner.shared;
  }
  for (const {name} of roster) {
    const reply = planner ? planner.plans.get(name) : probe(name);
    if (planner && probe) {
      const {revision: appRevision, ...app} = probe(name);
      const {revision: luaRevision, ...mod} = reply;
      assert.deepEqual(mod, app, name + ' built-in and desktop planners differ');
    }
    assert.equal(reply.source, 'strategies::planner_named', name + ' used another planner');
    assert.equal(reply.strategy, name);
    assert.deepEqual(reply.forced, [], name + ' has extra experiment settings');
    const {genes} = ask('/debug', {op: 'genes', of: name, lean: true});
    assert.equal(genes.strategy, name);
    const on = genes.genes.filter(g => g.on).map(g => g.tag).sort();
    assert.ok(on.length && new Set(on).size === on.length && on.every(Boolean), name + ' needs distinct settings');
    assert.equal(on.length, genes.on, name + ' incomplete site reply');
    const actual = [...reply.production_on, ...reply.treatments].sort();
    const enabled = new Set(actual);
    assert.equal(enabled.size, actual.length, name + ' has duplicate settings');
    const site = new Set(on);
    const missing = on.filter(tag => !enabled.has(tag));
    const extra = actual.filter(tag => !site.has(tag));
    if (missing.length || extra.length) differences.push({name, missing, extra});
    agents.push({name, settings: on.length, sha256: digest(on.join('\n') + '\n')});
  }

  if (status) {
    status.settings_match = differences.length === 0;
    status.differences = differences;
    status.agents = agents.length;
  } else {
    assert.deepEqual(differences, [], 'Workshop and site settings differ');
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
  const changed = [];
  for (const [i, [n, seed]] of trials.entries()) {
    const state = ask('/new', {seed, num_players: n, num_city_states: 2, width: 46, height: 32,
      map_script: 'continents', spectate: true, force: true, state: true, paused: true});
    assert.equal(state.seed, seed);
    const seats = state.players.filter(p => !p.is_minor && !p.is_barbarian).map(p => p.ai_agent);
    assert.equal(seats.length, n);
    const hand = hands[i].split(',');
    if (!status) {
      assert.deepEqual(hand, seats, 'Workshop deal differs for ' + n + ' seats on seed ' + seed);
    } else if (!isDeepStrictEqual(hand, seats)) {
      changed.push({seats:n, seed, workshop:hand, site:seats,
        same_opponents:isDeepStrictEqual([...hand].sort(), [...seats].sort())});
    }
  }
  if (status) {
    // Report only a complete set. A failed request leaves the comparison unverified.
    status.deals_match = changed.length === 0;
    status.deals = trials.length;
    status.deal_differences = changed;
  }
  return {agents, planner_sha256: planner?.module, shared_sha256: planner?.shared, deals: trials.length,
    setup_sha256: digest(sql), rivals_sha256: digest(readFileSync(rivals))};
}

// Only the trusted package snapshot from workshop_status.py runs here.
// A legacy item lacks a planner and still needs the site's own revision.
export function rollout(ask, content) {
  const report = {site_commit: ask('/status').commit ?? null, picker_match: null, settings_match: null, deals_match: null};
  if (content) {
    try {
      compare(content, ask, undefined, report);
    } catch (error) {
      report.error = error.message.slice(0, 240);
    }
  }
  return report;
}

// The desktop revision is a launch-time label. Matching settings can
// therefore accompany different orders. Replay the supplied binaries.
export function releaseReplay(strict, binary, content, agents) {
  if (!strict || !binary) return undefined;
  const worker = fileURLToPath(new URL('civ6_embedded_orders.py', import.meta.url));
  const args = [worker, 'replay-packaged', content, binary, ...agents.map(row => row.name)];
  return JSON.parse(run('python3', args, '', 3600000).stdout);
}

function main(paths) {
  if (paths[0] === '--status') {
    assert.ok(paths.length === 2 || paths.length === 3, 'expected site wasm and optional trusted package');
    const bytes = readFileSync(paths[1]);
    const result = rollout(website(bytes), paths[2]);
    console.log(JSON.stringify({...result, wasm_sha256: digest(bytes)}));
    // The caller assesses each field, including any incomplete checks.
    return;
  }
  const strict = paths[0] === '--release';
  if (strict) paths.shift();
  if (![2, 3].includes(paths.length)) {
    console.error('Usage: node tools/workshop_parity.mjs [--release] civvis.wasm [civvis_orders] content');
    process.exit(2);
  }
  const [wasm, ...args] = paths.map(p => resolve(p));
  const content = args.pop(), [binary] = args;
  assert.ok(existsSync(join(content, 'CivvisRivals.modinfo')), 'missing Workshop manifest');
  const mirror = mkdtempSync(join(tmpdir(), 'civvis-parity-'));
  try {
    const bytes = readFileSync(wasm);
    const ask = website(bytes);
    const result = check(content, ask, binary && (name => companion(binary, mirror, name)));
    const sources = compareSources(ask('/status').commit, result.shared_sha256, strict);
    const app_replay = releaseReplay(strict, binary, content, result.agents);
    console.log(JSON.stringify({...result, ...sources, app_replay, wasm_sha256: digest(bytes),
      orders_sha256: binary && digest(readFileSync(binary))}, null, 2));
  } finally {
    rmSync(mirror, {recursive: true, force: true});
  }
}

if (process.argv[1] && pathToFileURL(realpathSync(process.argv[1])).href === import.meta.url) {
  main(process.argv.slice(2));
}
