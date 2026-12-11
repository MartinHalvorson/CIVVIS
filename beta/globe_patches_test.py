#!/usr/bin/env python3
"""Exercise the globe's per-turn WebGL updates with the shipping painters.

A face holds a square of the globe. A road in one corner and a border at
the other should cost two patches, and each patch must include the ink
that reaches past the changed cells. Run the actual invalidation and upload
loop in Node with a recording WebGL context.
"""
from pathlib import Path
import shutil
import subprocess
import unittest

ASSETS = Path(__file__).resolve().parents[1] / "web" / "assets"
APP = (ASSETS / "app.js").read_text(encoding="utf-8")
PALETTE = (ASSETS / "app_palette.js").read_text(encoding="utf-8")


def between(source, start, end):
    begin = source.index(start)
    return source[begin:source.index(end, begin)]


SOURCE = """
const assert = require('node:assert/strict');
const key = pos => pos.join(',');
let state, TMAP, RULES;
""" + between(PALETTE, "const isWater =", "// Cliffs live") + between(
    PALETTE, "const VOLCANO_FEATURES =", "// A footprint continues"
) + between(
    APP, "function falloutStrength(", "// The ☢ glyph"
) + between(
    APP, "function planetGpuMapDirtyCells(", "// --- marks"
)


@unittest.skipUnless(shutil.which("node"), "needs node to run the viewer")
class GlobePatches(unittest.TestCase):
    def check_js(self, body):
        subprocess.run(["node", "-"], input=SOURCE + body, text=True, check=True)

    def test_only_ground_ink_and_its_dependants_change(self):
        self.check_js("""
const base = [0,1,2,3,4].map(i => ({pos:[i,0], terrain:"grass", owner:null, road:0}));
base[0].owner = base[1].owner = 0;
base[2].owner = 1;
base[3].owner = 2;
base[4].road = 2;
const cells = base.map(t => ({nbrs:base.filter(n=>n!==t).map(n=>key(n.pos))}));
const map = {cells, cellIndex:new Map(base.map((t,i) => [key(t.pos),i]))};
function dirty(changes, expected, options={}) {
  const first = {...base[0], ...options.old};
  const old = [first, ...base.slice(1)];
  const tiles = options.tiles ?? [changes ? {...first, ...changes} : first, ...base.slice(1)];
  const bake = {tiles:old, turn:30, visible:new Set(["1,0"])};
  state = {map:{tiles}, turn:31};
  TMAP = new Map(tiles.map(t => [key(t.pos),t]));
  const frame = {spectator:!options.fog, visible:new Set(["2,0"])};
  assert.deepEqual([...planetGpuMapDirtyCells(map, bake, frame)].sort(), expected);
}
const all = [0,1,2,3,4];
dirty(null, []);
dirty({yields:[], terrain:"desert", feature:"forest"}, []);
dirty({road:3}, [], {old:{road:1}});
dirty({owner:1}, [0,1,2]);
dirty({owner:null}, [0,1]);
dirty({road:1}, [0,4]);
dirty({owner:1, road:2}, [0,1,2,4]);
dirty({road:0}, [0,4], {old:{road:1}});
for (const feature of ["ice", "volcanic_soil", "volcano", "vesuvius"]) {
  dirty({feature}, all);
  dirty({feature:null}, all, {old:{feature}});
}
dirty({terrain:"coast"}, all);
dirty({river_edges:[false,true]}, all);
dirty({cliff_edges:[true]}, all);
dirty(null, all, {old:{fallout_until:31}});
dirty({yields:[]}, all, {old:{fallout_until:35}});
dirty(null, [], {old:{fallout_until:42}});
dirty(null, all, {fog:true});
dirty(null, all, {tiles:base.slice(1)});
dirty(null, all, {tiles:base.slice().reverse()});
""")

    def test_patches_cover_the_padded_cells_once_even_across_a_face_edge(self):
        self.check_js("""
function rects(boxes, reach=1) {
  const byIndex = new Map(boxes.map((box,i) => [i,{box}]));
  return planetGpuMapDirtyRects({reach,byIndex}, new Set([...byIndex.keys(),999]), 100, 2);
}
const a = [-28,-28,-21,-21], b = [21,21,28,28];
assert.deepEqual(rects([a,b]), [
  {x0:0,y0:0,x1:10,y1:10}, {x0:90,y0:90,x1:100,y1:100}
]);
assert.deepEqual(rects([[26,26,28,28]]), []);
assert.deepEqual(rects([[-20,-20,20,20]]), [null]);
// The third rectangle and the second together enclose the first.
assert.deepEqual(rects([[0,0,1,1],[-3,1,-2,4],[-3,3,1,4]],.5),
                 [{x0:43,y0:49,x1:53,y1:59}]);
let seed = 7;
function coord() { seed = (Math.imul(seed,1664525)+1013904223)>>>0; return seed/2**32*60-30; }
for (let count=1; count<=30; count++) {
  const boxes = Array.from({length:count}, () => {
    const x=coord(), y=coord(); return [x,y,x+1.7,y+2.1];
  });
  const patches=rects(boxes);
  if (patches[0]===null) { assert.equal(patches.length,1); continue; }
  for (const [i,r] of patches.entries()) {
    assert.ok(0<=r.x0 && r.x0<r.x1 && r.x1<=100 && 0<=r.y0 && r.y0<r.y1 && r.y1<=100);
    for (const q of patches.slice(i+1))
      assert.ok(q.x1<=r.x0 || r.x1<=q.x0 || q.y1<=r.y0 || r.y1<=q.y0);
  }
  for (const box of boxes) {
    const [r]=rects([box]);
    if (r) assert.ok(patches.some(p=>p.x0<=r.x0 && p.y0<=r.y0 && p.x1>=r.x1 && p.y1>=r.y1));
  }
}
""")

    def test_frontiers_overlap_in_the_same_order_in_patches_and_full_faces(self):
        self.check_js(between(
            APP, "function planetGpuMapPaintGround(", "function planetGpuMapFaceSize("
        ) + between(APP, "function drawPlanetFrontiers(", "// The globe has pentagons") + """
const cx={}, mapLens="terrain", SKY_MARKERS=1, PLANET_STRATEGIC_DETAIL_SCALE=.3;
const noop=()=>{}, drawPlanetGroundWash=noop, drawPlanetSurveyGrid=noop,
  drawPlanetStrategicRoads=noop, drawPlanetCoastlines=noop;
const order=[];
function planetFrontierLanes(cells) {
  return new Map(cells.map(owner=>[owner,{weights:new Map()}]));
}
function ownerIsCityState(){ return false; }
function jerseyLanes(owner){ order.push(owner); return ["dark","light"]; }
function paint(owners) {
  planetGpuMapPaintGround(owners, {scale:.2, radius:2, spectator:true});
  return order.splice(0);
}
const face=paint([10,0,2,10,0]);
const patch=paint([2,10,0]);
assert.deepEqual(patch, face);
assert.deepEqual(paint([10,2]), face.filter(id=>id!==0));
""")

    def test_the_real_upload_loop_submits_all_patches_before_one_mipmap(self):
        self.check_js("""
const DPR=1, PLANET_STRATEGIC_DETAIL_SCALE=.3, SKY_MARKERS=10,
      PLANET_GPU_MAP_SETTLE_MS=100, PLANET_GPU_MAP_REBAKE_DRIFT=.1;
let cameraZoom, cameraFlight, touchGesture, cx={};
const main=cx, uploads=[], PLANET_GPU_MAP_STATS={faceBakes:0,fullBakes:0,bakeMs:0,lineMs:0};
const planetGpuMapFaceSize=()=>100;
const gl={TEXTURE_CUBE_MAP_POSITIVE_X:10, bindTexture(){}, pixelStorei(){},
  texImage2D(face){uploads.push(face)},
  texSubImage2D(face,l,x,y,format,type,c){uploads.push([face,x,y,c.width,c.height])},
  generateMipmap(){uploads.push("mip")}};
const context={setTransform(){},clearRect(){},save(){},restore(){}};
const map={maxCube:100, lines:1, faceCanvas:{}, patchCanvas:{},
  faceContext:context, patchContext:context, cells:[{nbrs:[]},{nbrs:[]}],
  cellIndex:new Map([["0,0",0],["1,0",1]])};
function planetGpuMapFaceGeometry(map,bake,face) {
  const byIndex = new Map(face===2 ? [[0,{box:[-41,-41,-39,-39]}],
                                     [1,{box:[39,39,41,41]}]] : []);
  return {byIndex,reach:1};
}
function planetGpuMapFaceEntries(map,g,box) {return box;}
function planetGpuMapPaintGround(box) {assert.equal(cx,context);}
state={seed:7,turn:1,map:{tiles:[{pos:[0,0]},{pos:[1,0]}]}};
const frame={radius:200/Math.PI,scale:1,spectator:true};
const paint=()=>{planetGpuMapBakeLines(gl,map,frame); assert.equal(cx,main);};
paint();
assert.deepEqual(uploads.splice(0),[10,11,12,13,14,15,"mip"]);
state.turn++;
state.map.tiles=state.map.tiles.map(t=>({...t,owner:1}));
paint();
assert.deepEqual(uploads.splice(0),[[12,8,8,4,4],[12,88,88,4,4],"mip"]);
assert.equal(PLANET_GPU_MAP_STATS.faceBakes,7);
paint();
state.turn++;
state.map.tiles=state.map.tiles.map(t=>({...t,appeal:1}));
paint();
assert.deepEqual(uploads,[]);
""")


if __name__ == "__main__":
    unittest.main()
