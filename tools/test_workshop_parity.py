"""Local release checks with synthetic website and companion replies."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


class WorkshopParityTests(unittest.TestCase):
    def compare(self, body):
        with tempfile.TemporaryDirectory(prefix="test release ") as directory:
            root = Path(directory)
            (root / "CivvisSetup.sql").write_text("""
                ('CivvisLineups', 'site', 'Game', 'CIVVIS_LINEUP', 'BasicGameOptions', 45),
                ('CivvisLineups', 'site', 'CIVVIS - civvis.ai lineup', 'Ranked', 0),
                ('CivvisLineups', 'left', 'Left', 'First', 1),
                ('CivvisLineups', 'right', 'Right', 'Second', 2);
            """, encoding="utf-8")
            (root / "CivvisRivals.lua").write_text("""
                local siteRanks = {'left','right'}
                local function siteTable(config, slots)
                    local dealt, rows = siteRanks, {}
                    if config.seed == 4294967295 then dealt = {'right','left'} end
                    return dealt, table.concat(rows, ",")
                end
                error('the gameplay script should never run')
            """, encoding="utf-8")
            source = """
import assert from 'node:assert/strict';
import {writeFileSync} from 'node:fs';
import {check, compareSources} from './workshop_parity.mjs';
const folder = process.argv[1];
const roster = [{name:'left',username:'Left'},{name:'right',username:'Right'},{name:'stock',username:'Stock'}];
function ask(path, arg) {
  if (path === '/rules') return {strategies:roster};
  if (path === '/debug') {
    const genes = [{tag:'off',on:false},{tag:arg.of,on:true},{tag:'common',on:true}];
    return {genes:{strategy:arg.of, on:2, genes}};
  }
  assert.equal(path, '/new');
  if (!arg.spectate) return {};
  const ids = arg.seed === 4294967295 ? ['right','left'] : ['left','right'];
  return {seed:arg.seed, players:[{is_minor:true},...ids.map(ai_agent=>({ai_agent})),{is_barbarian:true}]};
}
const worker = strategy => ({strategy,forced:[],source:'strategies::planner_named',
                             treatments:[strategy],production_on:['common']});
""" + body
            result = subprocess.run(["node", "--input-type=module", "-e", source, str(root)],
                                    cwd=Path(__file__).resolve().parent, capture_output=True, text=True, timeout=30)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_omitted_strategy_and_fallback_worker(self):
        self.compare("""
assert.throws(() => check(folder, ask, name => ({...worker(name),source:'stock'})), /another planner/);
assert.throws(() => check(folder, ask, name => ({...worker(name),forced:['extra']})), /experiment/);
roster.push({name:'future', username:'Next'});
assert.throws(() => check(folder, ask, worker), /Choose AI/);
roster[roster.length - 1].by_name_only = true;
// The seating check after the picker needs Lua 5.1, which not every machine has.
let refusal = '';
try { check(folder, ask, worker); } catch (error) { refusal = error.message; }
assert.doesNotMatch(refusal, /Choose AI/);
""")

    def test_equal_settings_are_insufficient_and_a_release_needs_a_stamped_site(self):
        self.compare("""
const first = '4a'.repeat(20), shared = 'a9'.repeat(32);
const same = compareSources(first, shared, true, revision => {
  assert.equal(revision, first);
  return shared;
});
assert.deepEqual(same, {site_commit: first, shared_source_match:true});
for (const strict of [false, true]) {
  assert.throws(() => compareSources(first, shared, strict, () => 'b2'.repeat(32)), /different game or strategy/);
}
for (const [commit, id] of [['unknown',shared],[undefined,shared],[first,null],['HEAD',shared]]) {
  assert.throws(() => compareSources(commit, id, true), /requires a stamped site/);
  assert.equal(compareSources(commit, id, false).shared_source_match, null);
}
""")

    def test_equal_counts_cannot_hide_changed_settings(self):
        self.compare("""
assert.throws(() => check(folder, ask, name => ({...worker(name), treatments:['off']})), /settings differ/);
assert.throws(() => check(folder, ask, name => ({...worker(name), treatments:['common']})), /duplicate settings/);
""")

    def test_a_missing_builtin_cannot_silently_pass_on_desktop_receipts(self):
        self.compare("""
assert.throws(() => check(folder, ask), /no built-in planner/);
writeFileSync(folder + '/CivvisRivals.modinfo', '<Mod id="standalone" version="13"/>');
assert.throws(() => check(folder, ask, worker), /requires a built-in planner/);
""")

    @unittest.skipUnless(shutil.which("lua5.1"), "requires the release machine's Lua 5.1")
    def test_verify_standalone_and_detect_a_different_packaged_planner(self):
        self.compare(r"""
const image = '7a'.repeat(32);
function make(left) {
  const answer = {
    roster: JSON.stringify({left:'Left', right:'Right'}),
    left: JSON.stringify(left), right: JSON.stringify(worker('right'))
  };
  writeFileSync(folder + '/CivvisPlanner.lua', `
    include('CivvisPlanner0000')
    CivvisPlanner={version=1,module='${image}',shared='${"3a".repeat(32)}',new=function() return {decide=decide} end}
  `);
  writeFileSync(folder + '/CivvisPlanner0000.lua', `
    function decide(self, input)
      if input:find('roster',1,true) then return [=[${answer.roster}]=] end
      if input:find('workshop:left',1,true) then return [=[${answer.left}]=] end
      if input:find('workshop:right',1,true) then return [=[${answer.right}]=] end
    end
  `);
}
make({...worker('left'), revision:'mod'});
const result = check(folder, ask);
assert.equal(result.planner_sha256, image);
assert.equal(result.shared_sha256, '3a'.repeat(32));
assert.equal(check(folder, ask, k => ({...worker(k),revision:'app'})).planner_sha256, image);
make({...worker('left'), treatments:['off']});
assert.throws(() => check(folder, ask), /settings differ/);
assert.throws(() => check(folder, ask, worker), /built-in and desktop planners differ/);

// A v14 planner and its matching browser can agree on the obsolete veto.
// A v15 manifest on top of those same pages must fail release checks.
const veto = 'nuclear-goal-needs-a-launcher';
const oldSite = (path, arg) => {
  const response = ask(path, arg);
  if (path === '/debug' && arg.of === 'left') response.genes.genes[1].tag = veto;
  return response;
};
const manifest = version => writeFileSync(folder + '/CivvisRivals.modinfo', '<Mod version="' + version + '"/>');
make({...worker('left'), treatments:[veto]});
manifest(14);
assert.equal(check(folder, oldSite).agents.length, 2);
manifest(15);
assert.throws(() => check(folder, oldSite), /left.*nuclear projects/);
make({...worker('left'), only_in_civ6:[veto]});
assert.throws(() => check(folder, ask), /left.*nuclear projects/);
make({...worker('left'), ledger_withheld:[veto]});
assert.equal(check(folder, ask).agents.length, 2);
""")

    @unittest.skipUnless(shutil.which("lua5.1"), "requires the release machine's Lua 5.1")
    def test_local_deal_and_unsigned_seed(self):
        self.compare("""
const result = check(folder, ask, worker);
assert.equal(result.deals, 3);
assert.deepEqual(result.agents.map(a => [a.name,a.settings]), [['left',2],['right',2]]);
const other = (path, arg) => {
  const data = ask(path,arg);
  if (arg?.seed === 4294967295) data.players.reverse();
  return data;
};
assert.throws(() => check(folder, other, worker), /deal differs for 2 seats on seed 4294967295/);
""")

    @unittest.skipUnless(os.name != "nt" and shutil.which("lua5.1"), "requires Lua 5.1 and an executable script")
    def test_release_replays_the_supplied_pair_even_when_their_genomes_match(self):
        self.compare(r"""
import {releaseReplay} from './workshop_parity.mjs';
const app = folder + '/test companion';
// Let both stubs agree even when all of their attacks disappear.
function writePair(battles, leftX = 5) {
writeFileSync(app, `#!/usr/bin/env python3
import json, pathlib, sys
shots = json.loads('${JSON.stringify(battles)}')
plan = sys.argv[sys.argv.index('--workshop-agent')+1]
path = pathlib.Path(sys.argv[sys.argv.index('--mirror')+1]) / 'events.jsonl'
print(json.dumps({'strategy': plan}), file=sys.stderr, flush=True)
for turn in sys.stdin:
    board = json.loads(path.read_bytes().splitlines()[-1])
    frame = board.get('frame', 0)
    stale = plan == 'right' and frame and pathlib.Path(__file__).with_suffix('.old').exists()
    order = dict(kind='produce', subject=196610, verb='UNIT_SCOUT' if stale else 'UNIT_BUILDER', x=None, y=None)
    move = dict(kind='unit', subject=0, verb='MOVE_TO', x=${leftX} if plan == 'left' and frame else 5, y=6)
    rows = [order, move]
    if not frame:
        rows.extend(dict(zip(('kind','subject','verb','x','y'), r)) for r in shots.get(str(board['turn']), []))
    print(json.dumps(dict(turn=board['turn'], decision=dict(frame=frame), orders=rows)), flush=True)
`, {mode: 0o700});
writeFileSync(folder + '/CivvisPlanner.lua', String.raw`
local shots = {
${Object.entries(battles).map(([turn, rows]) =>
  `  [${turn}] = ${JSON.stringify(rows.map(r => r.join('\t') + '\n').join(''))},`).join('\n')}
}
local function decide(self, message)
    local head = message:match("^[^\n]+")
    if head:find('"format":"roster"', 1, true) then return '{"left":"Left","right":"Right"}' end
    local plan = head:match('"plan":"workshop:(%w+)"')
    if head:find('"format":"genome"', 1, true) then return '{"strategy":"'..plan..'"}' end
    local turn, frame = head:match('"turn":(%d+)'), head:match('"frame":(%d+)')
    local extra = frame == "0" and shots[tonumber(turn)]
    local x = plan == "left" and frame ~= "0" and ${leftX} or 5
    return turn.."\t"..frame..(extra and "\t5" or "\t2")..
           "\nproduce\t196610\tUNIT_BUILDER\t\t\nunit\t0\tMOVE_TO\t"..x.."\t6\n"..(extra or "")
end
CivvisPlanner = {new=function() return {memory={size=1}, decide=decide} end}
`);
}
const agents = roster.slice(0, 2);
writePair({});
assert.throws(() => releaseReplay(true, app, folder, agents), /missed bombardment, melee assault/);
const attacks = {
  101: [['city_strike',65536,null,50,30], ['unit',3145750,'MOVE_TO',47,27], ['unit',3145750,'RANGE_ATTACK',46,28]],
  185: [['unit',11534359,'RANGE_ATTACK',17,13], ['unit',8126498,'MOVE_TO',16,13], ['unit',8126498,'ATTACK',17,13]]
};
writePair(attacks);
assert.throws(() => releaseReplay(true, app, folder, agents), /identical orders/);
// A destination chosen only on replans distinguishes the two strategies.
writePair(attacks, 4);
const replay = releaseReplay(true, app, folder, agents);
import {readdirSync} from 'node:fs';
const fixtures = readdirSync('../tests/fixtures/differential')
  .filter(name => name.startsWith('live_mirror') && name.endsWith('events.jsonl')).sort();
assert.ok(fixtures.length);
assert.deepEqual(Object.keys(replay).sort(), fixtures);
for (const fixture of fixtures) {
  assert.deepEqual(Object.keys(replay[fixture]).sort(), ['workshop:left','workshop:right']);
  for (const row of Object.values(replay[fixture])) {
    const attack = row.battle_actions ? 3 : 0;
    assert.ok(row.replans && row.orders === 2 * row.frames + attack);
    assert.equal(row.by_kind.produce, row.frames);
    assert.equal(row.by_kind.unit + (row.by_kind.city_strike ?? 0), row.frames + attack);
  }
}
assert.throws(() => releaseReplay(true, app, folder, agents.slice(0, 1)), /every deployed strategy/);
writeFileSync(app + '.old', '');
assert.throws(() => releaseReplay(true, app, folder, agents), /order mismatch.*workshop:right.*UNIT_SCOUT.*UNIT_BUILDER/);
assert.equal(releaseReplay(false, app, folder, agents), undefined);
assert.equal(releaseReplay(true, undefined, folder, agents), undefined);
""")
