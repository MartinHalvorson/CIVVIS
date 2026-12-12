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
readAhead(answer,"4",false);
assert.equal(queryValue(request,"sight"),null);
frame(1,{tiles:[tile(0)]});
const query=paintedQuery();
assert.equal(queryValue(query,"sight"),"tiles");
assert.ok(takeAhead(query));
readAhead(answer,"4",true);
assert.equal(queryValue(request,"sight"),"tiles");
assert.ok(takeAhead(query));
readAhead(answer,"4",true);
assert.equal(takeAhead(query.replace("&sight=tiles","")),null);
assert.equal(report.aheadHits,2);
assert.equal(report.aheadMisses,1);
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

    def test_one_index_precedes_both_animation_and_search(self):
        self.assertLess(RENDER.index(SYNC), RENDER.index("animateDiff("))
        self.assertLess(RENDER.index(SYNC), RENDER.index("syncMapSearchCivilizations(st)"))
        self.assertEqual(APP.count("TMAP = nextTileIndex("), 1)
        self.assertIn("territoryChanges(prev.map.tiles, next.map.tiles, now)", APP)


if __name__ == "__main__":
    unittest.main()
