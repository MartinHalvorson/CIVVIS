#!/usr/bin/env python3
"""Replay tile patches through the viewer's map index and territory effects."""
from pathlib import Path
import shutil
import subprocess
import unittest

ASSETS = Path(__file__).resolve().parents[1] / "web" / "assets"
APP = (ASSETS / "app.js").read_text(encoding="utf-8")
PALETTE = (ASSETS / "app_palette.js").read_text(encoding="utf-8")
SHIM = (Path(__file__).resolve().parent / "shim.js").read_text(encoding="utf-8")


def between(source, start, end):
    i = source.index(start)
    return source[i:source.index(end, i)]


INDEX = between(PALETTE, "function sameTilePosition(", "// Mountain ground")
ADOPT = between(APP, "let tileStore = null;", "// Operator-requested simulation")
RENDER = APP[APP.index("function render(st,"):]
SYNC = between(RENDER, "  mobiusSync(st);", "  if (!viewChanged) {")
COMMON = """
const assert = require("node:assert/strict");
let accesses=0, world;
function key(pos) { accesses++; return pos.join(","); }
function mobiusSync(st) { world = st.seed; }
const paintedFrame=null, gameFinished=()=>false;
let state=null, TMAP=new Map(), indexedTiles=null;
const tile=(i,owner=null)=>({pos:[i,0],owner});
const frame=(turn,data,seed=1,view_player=null)=>adoptTiles({seed,turn,view_player,map:data});
""" + INDEX + ADOPT + """
function draw(st) {
  const rewound=false;  // the turn buttons' own picture (`TURN_SEEK`)
  const newWorld=!state || st.seed!==state.seed || st.turn<state.turn;
  const viewChanged=!!state && !newWorld && st.view_player!==state.view_player;
  accesses=0;
""" + SYNC + """
  const cost=accesses;
  state=st;
  assert.equal(world,st.seed);
  assert.deepEqual([...TMAP.values()],st.map.tiles);
  for(const t of st.map.tiles) assert.equal(TMAP.get(key(t.pos)),t);
  return cost;
}
"""


@unittest.skipUnless(shutil.which("node"), "needs node to exercise viewer scripts")
class TileIndex(unittest.TestCase):
    def check_js(self, body):
        subprocess.run(["node", "-"], input=COMMON + body, text=True, check=True)

    def test_full_sight_uses_the_current_frame_even_after_a_change_of_view(self):
        self.check_js("""
const initial=frame(1,{tiles:[tile(4),tile(7)],sight_from_tiles:true});
assert.deepEqual(initial.visible,[[4,0],[7,0]]);
assert.deepEqual(initial.turn_visible,initial.visible);
const fog=adoptTiles({seed:1,turn:2,view_player:0,visible:[[2,0]],turn_visible:[[7,0]],
                      map:{tiles_changed:[[0,tile(2)]]}});
assert.deepEqual(fog.visible,[[2,0]]);
assert.deepEqual(fog.turn_visible,[[7,0]]);
const last=frame(3,{tiles_changed:[[1,tile(9)]],sight_from_tiles:true});
assert.deepEqual(last.visible,[[2,0],[9,0]]);
assert.deepEqual(last.turn_visible,last.visible);
assert.equal(last.map.sight_from_tiles,undefined);
last.visible[0][0]=99;
assert.deepEqual(last.turn_visible,[[2,0],[9,0]]);
assert.deepEqual(fog.map.tiles[0].pos,[2,0]);
assert.deepEqual(initial.visible,[[4,0],[7,0]]);
""")

    def test_viewer_negotiates_sight_on_held_turns_and_read_ahead_respects_it(self):
        query = between(APP, "function paintedQuery()", "// One published boundary")
        ahead = between(SHIM, "const READ_AHEAD_MISS_LIMIT", "function keepsReadAhead(")
        self.check_js(query + """
const SPEC=true, VIEWER_ID="test", reasoningLog={cursor:4};
const READ_AHEAD=true, paused=false, report={aheadMisses:0,aheadHits:0};
let request;
function ask(method,path) { request=path; return Promise.resolve({}); }
""" + ahead + """
const answer={seed:1,turn:1,frame_sequence:0,ai_reasoning:{cursor:4},spectate:true,pace:0};
assert.equal(queryValue(paintedQuery(),"sight"),null);
readAhead(answer,"4",false,"1");
assert.equal(queryValue(request,"sight"),null);
frame(1,{tiles:[tile(0)]});
const query=paintedQuery();
assert.equal(queryValue(query,"sight"),"tiles");
assert.ok(takeAhead(query));
readAhead(answer,"4",true,"1");
assert.equal(queryValue(request,"sight"),"tiles");
assert.ok(takeAhead(query));
readAhead(answer,"4",true,"1");
assert.equal(takeAhead(query.replace("&sight=tiles","")),null);
assert.equal(report.aheadHits,2);
assert.equal(report.aheadMisses,1);
readAhead(answer,"4",true,"1");
assert.equal(queryValue(request, "paths"), "1");
UNIT_FUTURE_TURNS=3;
assert.equal(takeAhead(paintedQuery()), null, "the requested future changed");
""")

    def test_patch_relative_to_a_received_but_unpainted_turn(self):
        self.check_js("""
const initial=Array.from({length:500}, (_,i)=>tile(i));
const first=frame(1,{tiles:initial});
draw(first);
const index=TMAP;
frame(2,{tiles_changed:[[0,tile(0,0)]]}); // held, not painted
const last=frame(3,{tiles_changed:[[3,tile(3,2)]]});
assert.equal(draw(last),2);
assert.equal(index,TMAP);
assert.equal(first.map.tiles[0].owner,null);
assert.deepEqual(territoryChanges(first.map.tiles,last.map.tiles,10),[
  {pos:[0,0],owner:0,t0:10},{pos:[3,0],owner:2,t0:10}
]);
assert.equal(draw(frame(4,{tiles_changed:[]})),0);
""")

    def test_equal_count_does_not_mean_equal_positions_or_an_unchanged_view(self):
        self.check_js("""
const before=[tile(0,1),tile(1,2),tile(2,0),tile(3,0)];
draw(frame(1,{tiles:before}));
let index=TMAP;
const after=[tile(0,0),tile(3),tile(1,2),tile(4,1)];
draw(frame(2,{tiles:after}));
assert.notEqual(TMAP,index);
assert.deepEqual(territoryChanges(before,after,2),[
  {pos:[0,0],owner:0,t0:2},{pos:[3,0],owner:0,t0:2}
]);
assert.equal(TMAP.has("2,0"),false);
for(const st of [frame(3,{tiles:after},1,0),frame(1,{tiles:after},2,0),
                 frame(2,{tiles:after.slice(1)},2,0),frame(3,{tiles:after},2,0)]) {
  index=TMAP;
  draw(st);
  assert.notEqual(TMAP,index);
}
""")

    def test_partial_views_and_ownership_match_a_fresh_positional_join(self):
        self.check_js("""
let seed=7;
function rand() {seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed/2**32;}
let before=Array.from({length:64},(_,i)=>tile(i));
draw(frame(1,{tiles:before}));
for(let turn=2;turn<202;turn++) {
  const after=before.map(t=>rand()<.2 ? tile(t.pos[0],rand()<.5?null:turn%4) : t);
  if(turn%5===0)after.reverse();
  if(turn%7===0)after.splice(5,1);
  if(turn%8===0)after.splice(3,0,tile(turn+100,0));
  const expected=[];
  for(const t of after) {
    const old=before.find(o=>o.pos[0]===t.pos[0]);
    if(!old || old.owner===t.owner)continue;
    const owner=t.owner??old.owner;
    if(owner!=null)expected.push({pos:t.pos,owner,t0:turn});
  }
  assert.deepEqual(territoryChanges(before,after,turn),expected);
  draw(frame(turn,{tiles:after}));
  before=after;
}
""")

    def test_a_list_that_grew_is_the_old_one_with_the_new_tiles_in_their_places(self):
        self.check_js("""
let seed=11;
function rand() {seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed/2**32;}
// The engine's list: every known tile in the order of its position.
let known=new Map(Array.from({length:40},(_,i)=>[i*5,tile(i*5)]));
const list=()=>[...known.values()].sort((a,b)=>a.pos[0]-b.pos[0]);
let before=list();
draw(frame(1,{tiles:before.slice()},1,0));
for(let turn=2;turn<120;turn++) {
  const held=state.map.tiles, had=new Set(known.keys());
  for(const [at,t] of [...known]) if(rand()<.05) known.set(at,tile(at,rand()<.5?null:turn%4));
  if(turn%3) for(let k=0;k<1+turn%5;k++) { const at=Math.floor(rand()*230); if(!known.has(at)) known.set(at,tile(at,rand()<.3?2:null)); }
  const now=list(), added=[], changed=[];
  now.forEach((t,i)=>{ if(!had.has(t.pos[0])) added.push(i); if(!had.has(t.pos[0])||before.indexOf(t)<0) changed.push([i,t]); });
  const map=added.length ? {tiles_known:before.length,tiles_added:added,tiles_changed:changed} : {tiles_changed:changed};
  const st=frame(turn,map,1,0), tiles=st.map.tiles;
  assert.deepEqual(tiles,now);
  tiles.forEach((t,i)=>assert.equal(t,now[i])); // an unchanged tile is the same object
  const lined=tilesBefore(held,tiles);
  assert.equal(lined.length,tiles.length);
  lined.forEach((t,i)=>{
    if(added.includes(i)) assert.equal(t,undefined);
    else { assert.equal(t.pos[0],tiles[i].pos[0]); if(t!==tiles[i]) assert.ok(tiles._changedIndices.includes(i)); }
  });
  assert.equal(held.length,before.length); // what was drawn keeps its own list
  assert.deepEqual(territoryChanges(held,tiles,turn),territoryChanges(before,now,turn));
  assert.equal(tilesBefore(before.slice(),tiles),null);
  draw(st);
  before=now;
}
assert.throws(()=>frame(120,{tiles_known:before.length-1,tiles_added:[0],tiles_changed:[[0,tile(-1)]]}),/not holding/);
""")

    def test_sight_that_moved_is_what_came_and_what_went(self):
        self.check_js("""
const a=new Set(["1","2","3"]), b=new Set(["2","3","4"]);
assert.deepEqual(sightMoved(a,b),["4","1"]);
assert.equal(sightMoved(a,b),sightMoved(a,b)); // worked out once a turn
assert.deepEqual(sightMoved(b,a),["1","4"]);
assert.deepEqual(sightMoved(a,a),[]);
assert.deepEqual(sightMoved(undefined,b),["2","3","4"]);
""")

    def test_one_index_precedes_both_animation_and_search(self):
        self.assertLess(RENDER.index(SYNC), RENDER.index("animateDiff("))
        self.assertLess(RENDER.index(SYNC), RENDER.index("syncMapSearchCivilizations(st)"))
        self.assertEqual(APP.count("TMAP = nextTileIndex("), 1)
        self.assertIn("territoryChanges(prev.map.tiles, next.map.tiles, now)", APP)

    def test_lazy_sight_from_tiles_skips_allocation_for_tile_sight_and_materializes_on_read(self):
        sight_fn = between(APP, "let tileSightState = null", "// The close strategic map")
        setup_src = (ASSETS / "app_setup.js").read_text(encoding="utf-8")
        known_wrap = between(setup_src, "{\n  const known = mapSearchKnownCivilizations;", "hudFogHeldOpen = function")
        self.check_js(sight_fn + """
let mapSearchKnownCivilizations = () => { throw new Error("should use fast wrapper"); };
""" + known_wrap + """
const st = frame(1, {tiles: [tile(4, 0), tile(7, 1)], sight_from_tiles: true});
st.players = [{id: 0, civ: "Rome"}, {id: 1, civ: "Mali"}];
st.cities = []; st.units = [{pos: [4, 0], owner: 0}];
assert.equal(typeof Object.getOwnPropertyDescriptor(st, "visible").get, "function");
assert.equal(typeof Object.getOwnPropertyDescriptor(st, "turn_visible").get, "function");
draw(st);
const sight = tileSight();
assert.equal(sight.visible, TMAP);
assert.equal(sight.turnVisible, TMAP);
assert.deepEqual(mapSearchKnownCivilizations(st).map(p => p.civ), ["Rome", "Mali"]);
// Neither tileSight nor mapSearchKnownCivilizations materialized the lazy arrays.
assert.equal(typeof Object.getOwnPropertyDescriptor(st, "visible").get, "function");
assert.equal(typeof Object.getOwnPropertyDescriptor(st, "turn_visible").get, "function");
// Reading st.visible materializes independently while turn_visible stays untouched.
assert.deepEqual(st.visible, [[4, 0], [7, 0]]);
assert.equal(Object.getOwnPropertyDescriptor(st, "visible").get, undefined);
assert.equal(typeof Object.getOwnPropertyDescriptor(st, "turn_visible").get, "function");
// Overwriting st.visible clears _sightFromTiles so tileSight builds an explicit Set.
const st2 = frame(2, {tiles_changed: [], sight_from_tiles: true});
st2.visible = [[4, 0]];
assert.equal(st2._sightFromTiles, false);
draw(st2);
const sight2 = tileSight();
assert.notEqual(sight2.visible, TMAP);
assert.equal(sight2.visible.size, 1);
assert.equal(sight2.visible.has("4,0"), true);
""")

    def test_shim_skips_json_parse_for_discarded_opening_and_dropped_read_ahead(self):
        answered_src = between(SHIM, "  const answered = (event) => {", "  if (worker) {")
        ahead_src = between(SHIM, "  const READ_AHEAD_MISS_LIMIT", "  function keepsReadAhead(")
        opening_src = between(SHIM, "  function askOpening(method, target, body) {", "  async function installedSuccessorBuild()")
        self.check_js("""
const UTF8_ENCODER = new TextEncoder(), UTF8_DECODER = new TextDecoder();
const pending = new Map(), meters = new Map();
let nextId = 1, parseCount = 0;
const realParse = JSON.parse;
JSON.parse = (...args) => { parseCount++; return realParse(...args); };
const worker = { posted: [], postMessage(m) { this.posted.push(m); } };
const report = { aheadMisses: 0, aheadHits: 0, fullMapFrames: 0, fullMapTiles: 0, fullMapBytes: 0,
  patchFrames: 0, patchTiles: 0, patchBytes: 0 };
const READ_AHEAD = true, paused = false, OPENING_SEED = 7;
let OPENING_CHECK_WHOLE = false;
const finishLoadingOnceDrawn = () => {}, engineNoteSoon = () => {};
function ask(method, path, body, raw = false) {
  return new Promise((resolve, reject) => {
    const id = nextId++;
    pending.set(id, { resolve, reject, path, raw });
    worker.postMessage({ id, method, path, body: body || "" });
  });
}
""" + answered_src + ahead_src + """
let baked = { read: null, left: new Set(["state", "rules"]) };
const waited = [], sleep = async (ms) => { waited.push(ms); };
function bakedAnswerFor(method, target) {
  if (target === "/rules" && baked.left.delete("rules")) return "rules";
  if (target.startsWith("/state?") && baked.left.delete("state")) return "state";
  return null;
}
""" + between(SHIM, "  let engineHeard;", "  // The engine's answer or the baked one") + opening_src + """
(async () => {
  // 1. Baked /rules is the answer -> the engine is never asked for them.
  const world = { seed: 7, turn: 1, frame_sequence: 0, spectate: true, map: { tiles: [{}, {}, {}] } };
  baked.read = Promise.resolve({ rules: { baked: true }, state: world });
  assert.deepEqual(await askOpening("GET", "/rules", ""), { baked: true });
  assert.equal(worker.posted.length, 0);

  // 2. A previous file still gets an unread whole map.
  const own = (text) => { const id = worker.posted.pop().id, raw = pending.get(id).raw;
    answered({ target: worker, data: { id, ok: true, answer: UTF8_ENCODER.encode(text) } }); return raw; };
  assert.equal((await askOpening("GET", "/state?planet=1", "")).seed, 7);
  const beforeStateReply = parseCount, text = JSON.stringify(world);
  assert.equal(own(text), true);
  await Promise.resolve();
  assert.equal(parseCount, beforeStateReply);
  assert.equal("checked" in report.opening, false);
  assert.deepEqual([report.fullMapFrames, report.fullMapTiles, report.fullMapBytes], [1, 3, text.length]);

  // The page has drawn the whole map. Only ask the engine to remember its tiles.
  for (const [view, watch, marks] of [[null, true, true], [0, true, false], [null, false, false]]) {
    baked.view = view;
    baked.left.add("state");
    baked.read = Promise.resolve({state:{...world, spectate:watch}, state_bytes:999});
    const before = report.fullMapBytes;
    await askOpening("GET", "/state?planet=1", "");
    assert.equal(worker.posted.at(-1).path, "/state?planet=1" + (marks ? "&baked=7:1:0:0" : ""));
    assert.equal(own(marks ? "null" : text), true);
    await Promise.resolve();
    assert.equal(report.fullMapBytes - before, marks ? 999 : text.length);
  }
  baked.read = Promise.resolve({state:world, state_bytes:999});

  // The publish check's visit holds the two against each other, whole.
  for (const [answer, differed] of [[text, false], [text.replace("{}", "[]"), true]]) {
    OPENING_CHECK_WHOLE = true;
    baked.left.add("state");
    await askOpening("GET", "/state?planet=1", "");
    assert.equal(worker.posted.at(-1).path, "/state?planet=1");
    assert.equal(own(answer), false);
    await Promise.resolve();
    assert.deepEqual([report.opening.checked, report.opening.differed], [true, differed]);
  }

  // A file that was lost, or that the engine has overtaken, leaves the engine the rules.
  for (const [read, came] of [[Promise.resolve(null), false], [new Promise(() => {}), true]]) {
    baked.read = read;
    baked.left.add("rules");
    if (came) engineHeard();
    const rules = askOpening("GET", "/rules", "");
    await new Promise((done) => setTimeout(done));
    assert.equal(own('{"own":"rules"}'), false);
    assert.deepEqual(await rules, { own: "rules" });
  }
  assert.ok(waited.includes(WORLD_FILE_LATE_MS), "the file has a little longer than the engine");

  // 3. Dropped in-flight readAhead marks pending raw -> skips JSON.parse and report.patchFrames.
  const ans = { seed: 7, turn: 1, frame_sequence: 0, ai_reasoning: { cursor: 2 }, spectate: true, pace: 0 };
  readAhead(ans, "2", true);
  const aheadReq = worker.posted.pop();
  dropAhead(false);
  assert.equal(pending.get(aheadReq.id).raw, true);
  const beforeAheadReply = parseCount;
  answered({ target: worker, data: { id: aheadReq.id, ok: true, answer: UTF8_ENCODER.encode('{"map":{"tiles_changed":[[0,{}]]}}') } });
  assert.equal(parseCount, beforeAheadReply);
  assert.equal(report.patchFrames, 0);
})().catch(e => { console.error(e); process.exit(1); });
""")


if __name__ == "__main__":
    unittest.main()
