"""Local release checks with synthetic website and companion replies."""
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
