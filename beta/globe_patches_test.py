#!/usr/bin/env python3
"""Exercise the globe's per-turn WebGL updates with the shipping painters.

A face holds a square of the globe. A road in one corner and a border at
the other should cost two patches, and each patch must include the ink
that reaches past the changed cells. Run the actual invalidation and upload
loop in Node with a recording WebGL context.
"""
import json
from pathlib import Path
import re
import shutil
import subprocess
import unittest

ASSETS = Path(__file__).resolve().parents[1] / "web" / "assets"
APP = (ASSETS / "app.js").read_text(encoding="utf-8")
PALETTE = (ASSETS / "app_palette.js").read_text(encoding="utf-8")
SETUP = (ASSETS / "app_setup.js").read_text(encoding="utf-8")
LAUNCHES = (ASSETS / "app_launches.js").read_text(encoding="utf-8")


def between(source, start, end):
    begin = source.index(start)
    return source[begin:source.index(end, begin)]


SOURCE = """
const assert = require('node:assert/strict');
const key = pos => pos.join(',');
let state, TMAP, RULES, falloutHeld = new Set();
""" + between(PALETTE, "function sameTilePosition(", "// Mountain ground") + between(
    PALETTE, "const isWater =", "// Cliffs live") + between(
    PALETTE, "const VOLCANO_FEATURES =", "// A footprint continues"
) + between(
    LAUNCHES, "function falloutStrength(", "// What contaminated ground looks like"
) + between(
    APP, "function planetGpuMapFaceCoords(", "function planetGpuMapFaceGeometry("
) + between(
    APP, "function planetGpuMapDirtyCells(", "// --- marks"
) + between(
    SETUP, "// ---- The globe's painted ground, a square at a time", "// \u2500\u2500 deferred cross-file init"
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
let lean = false; const leanEffects = () => lean;
function dirty(changes, expected, options={}) {
  const first = {...base[0], ...options.old};
  const old = [first, ...base.slice(1)];
  const tiles = options.tiles ?? [changes ? {...first, ...changes} : first, ...base.slice(1)];
  const [was, now] = options.sight ?? ["1,0", "2,0"];
  const bake = {tiles:options.found ? base.slice(1) : old, turn:30, held:options.held ?? falloutHeld, visible:new Set([was])};
  map.soft = options.soft; lean = Boolean(options.lean);
  state = {map:{tiles}, turn:31};
  TMAP = new Map(tiles.map(t => [key(t.pos),t]));
  const frame = {spectator:!options.fog, visible:new Set([now])};
  assert.deepEqual([...planetGpuMapDirtyCells(map, bake, frame)].sort(), expected);
  // The same turn as a patch of the list before (`adoptTiles`), grown or not.
  const added = options.found ? [0] : undefined, before = added ? withGaps(bake.tiles, added) : bake.tiles;
  const patch = tiles.slice(), changed = [];
  patch.forEach((t, i) => { if (t !== before[i]) changed.push(i); });
  Object.defineProperties(patch, {_prevTiles:{value:bake.tiles}, _changedIndices:{value:changed}, _before:{value:before}, _added:{value:added}});
  state = {map:{tiles:patch}, turn:31};
  map.falloutIndices = undefined;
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
// A page that paints its ground itself: a new border is in the margin of the tile
// that changed hands; the roads round it and everything else are as they were.
for (const own of [{lean:true}, {soft:{}}]) {
  dirty({owner:1}, [0], own);
  dirty({owner:null}, [0], own);
  dirty({owner:1, road:2}, [0,4], own);
  dirty({road:1}, [0,4], own);
  dirty({terrain:"coast"}, all, own);
  dirty(null, [0,4], {...own, found:true, old:{owner:null, road:1}});
}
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
// A missile in the air: its ground is clean until it lands, and is painted then with nothing else changed.
falloutHeld = new Set(["0,0"]); dirty({fallout_until:42}, all, {held:new Set()}); dirty(null, [], {old:{fallout_until:42}});
{ const inTheAir = falloutHeld; falloutHeld = new Set(); dirty(null, all, {old:{fallout_until:42}, held:inTheAir}); }
// In and out of sight only the inks of the cell itself fade; plain land and open sea keep their picture.
dirty(null, [], {fog:true});
dirty(null, [4], {fog:true, sight:["4,0", "2,0"]});
for (const ink of [{road:1}, {feature:"ice"}, {feature:"volcanic_soil"}, {fallout_until:42}, {river_edges:[false,true]}])
  for (const sight of [["0,0", "2,0"], ["2,0", "0,0"]]) dirty(null, [0], {fog:true, sight, old:ink});
for (const old of [{feature:"forest"}, {river_edges:[false,false], cliff_edges:[]}, {terrain:"coast"}, {owner:1}])
  dirty(null, [], {fog:true, sight:["0,0", "9,9"], old});
dirty(null, [1,3], {fog:true, sight:["1,0", "3,0"], old:{terrain:"coast"}});   // the coast is the land's ink
base[1].cliff_edges = [false,true]; dirty(null, [1,2], {fog:true, sight:["1,0", "9,9"]}); delete base[1].cliff_edges;   // a cliff stands in the water beyond it
// A tile found: itself, and of those round it what looks across to it.
dirty(null, [0,1], {found:true});
dirty(null, [0], {found:true, old:{owner:null}});
dirty(null, [0,4], {found:true, old:{owner:null, road:1}});
dirty(null, all, {found:true, old:{owner:null, terrain:"coast"}});
base[3].river_edges = [true]; dirty(null, [0,3], {found:true, old:{owner:null}}); delete base[3].river_edges;
base[3].terrain = "coast"; dirty(null, [0,1,2,4], {found:true, old:{owner:null, terrain:"coast"}}); base[3].terrain = "grass";
base[2].feature = "ice"; dirty(null, [0,2], {found:true, old:{owner:null}}); dirty(null, [0], {found:true, old:{owner:null, feature:"ice"}});
base[2].feature = "volcanic_soil"; dirty(null, [0,2], {found:true, old:{owner:null, feature:"volcano"}}); dirty(null, [0], {found:true, old:{owner:null}});
delete base[2].feature;
dirty(null, all, {tiles:base.slice(1)});
dirty(null, all, {tiles:base.slice().reverse()});
""")

    def test_every_ink_that_fades_out_of_sight_is_one_the_repaint_knows(self):
        # `planetGpuMapSightShows` names them. A new one belongs there too, or it keeps its old shade on the globe.
        def body(script, name):
            start = script.index(f"function {name}(")
            return script[start:script.index("\n}\n", start)]
        ground = body(APP, "planetGpuMapPaintGround")
        self.assertEqual(sorted(re.findall(r"(\w+)\(entries, visible, spectator\)", ground)), [
            "drawPlanetCoastlines", "drawPlanetFallout", "drawPlanetIceSheets", "drawPlanetStrategicCliffs",
            "drawPlanetStrategicRivers", "drawPlanetStrategicRoads", "drawPlanetStrategicVolcanicSoil"])
        self.assertEqual(ground.count("visible"), 8)

    def test_a_patch_lays_overlapping_ink_in_the_order_a_whole_face_does(self):
        self.check_js("""
const groups = order => ({byWeight:new Map(order.map(([weight, alpha]) => [`${weight}:${alpha}`, {weight, alpha}]))});
const some = [[1,.52],[.5,1],[1,1],[.5,.52]], want = JSON.stringify(planetGroupsInOrder(groups(some)));
assert.equal(want, JSON.stringify([[.5,.52],[.5,1],[1,.52],[1,1]].map(([weight, alpha]) => ({weight, alpha}))));
assert.equal(JSON.stringify(planetGroupsInOrder(groups(some.slice().reverse()))), want);
""")
        for name in ("drawPlanetStrategicRoads", "drawPlanetStrategicCliffs", "drawPlanetStrategicRivers"):
            start = APP.index(f"function {name}(")
            self.assertIn("planetGroupsInOrder(groups)", APP[start:APP.index("\n}\n", start)])

    def test_patches_cover_the_padded_cells_once_even_across_a_face_edge(self):
        self.check_js("""
function rects(boxes, reach=1) {
  const byIndex = new Map(boxes.map((box,i) => [i,{box}]));
  return planetGpuMapDirtyRects({reach,byIndex}, new Set([...byIndex.keys(),999]), 100, 2);
}
const a = [-28,-28,-21,-21], b = [21,21,28,28];
assert.deepEqual(rects([a,b]), [
  {x0:0,y0:0,x1:9,y1:9}, {x0:91,y0:91,x1:100,y1:100}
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
// Eight spots are eight patches, a ninth makes it one whole paint.
const spot = i => [-24 + i % 3 * 16, -24 + Math.floor(i / 3) * 16, -22 + i % 3 * 16, -22 + Math.floor(i / 3) * 16];
assert.equal(rects(Array.from({length: 8}, (_, i) => spot(i)), .1).length, 8); assert.deepEqual(rects(Array.from({length: 9}, (_, i) => spot(i)), .1), [null]);
""")

    def test_frontiers_overlap_in_the_same_order_in_patches_and_full_faces(self):
        self.check_js(between(
            APP, "function planetGpuMapPaintGround(", "function planetGpuMapFaceSize("
        ) + between(APP, "function drawPlanetFrontiers(", "// The globe has pentagons") + """
const cx={}, mapLens="terrain", SKY_MARKERS=1, PLANET_STRATEGIC_DETAIL_SCALE=.3;
const noop=()=>{}, drawPlanetGroundWash=noop, drawPlanetSurveyGrid=noop, drawPlanetIceSheets=noop,
  drawPlanetStrategicRoads=noop, drawPlanetCoastlines=noop, drawPlanetFallout=noop;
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
  texSubImage2D(face,l,x,y,w,h,format,type,c){
    assert.equal(c,map.patchCanvas); uploads.push([face,x,y,w,h]);
  },
  generateMipmap(){uploads.push("mip")}};
const context={setTransform(){},clearRect(){},save(){},restore(){},beginPath(){},rect(){},clip(){}};
const map={maxCube:100, lines:1, faceCanvas:{}, patchCanvas:{width:1,height:1},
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

    def test_a_turns_patches_share_one_sheet_and_one_picture_of_it(self):
        self.check_js("""
const DPR=1, PLANET_STRATEGIC_DETAIL_SCALE=.3, SKY_MARKERS=10,
      PLANET_GPU_MAP_SETTLE_MS=100, PLANET_GPU_MAP_REBAKE_DRIFT=.1;
let cameraZoom, cameraFlight, touchGesture, cx={};
const main=cx, PLANET_GPU_MAP_STATS={faceBakes:0,fullBakes:0,bakeMs:0,lineMs:0};
const SIZE=1024, planetGpuMapFaceSize=()=>SIZE;
const log=[], skip={11:0, 12:0};
let resizes=0, clip=null, transform=null;
const sheet=(w=1,h=1)=>({get width(){return w}, set width(v){w=v; resizes++}, get height(){return h}, set height(v){h=v}});
const gl={TEXTURE_CUBE_MAP_POSITIVE_X:20, UNPACK_SKIP_PIXELS:11, UNPACK_SKIP_ROWS:12,
  bindTexture(){}, pixelStorei(p,v){skip[p]=v}, texImage2D(){}, generateMipmap(){},
  texSubImage2D(face,l,x,y,...rest){
    const c=rest.at(-1);
    if (map.readOut) {                                // pixels bring their own size
      assert.equal(rest.length, 3); assert.deepEqual([skip[11],skip[12]], [0,0]);
      log.push({upload:true, face, x, y, w:c.width, h:c.height, sx:c.sx, sy:c.sy}); return;
    }
    assert.equal(c, map.patchCanvas); const [w,h]=rest;
    log.push({upload:true, face, x, y, w, h, sx:skip[11], sy:skip[12]});
  }};
const context={clearRect(){log.push({clear:true})}, getImageData(sx,sy,width,height){ assert.ok(map.readOut); return {sx,sy,width,height}; }, save(){}, restore(){clip=null}, beginPath(){},
  setTransform(a,b,c,d,e,f){transform=[a,e,f]}, rect(x,y,w,h){clip=[x,y,w,h]}, clip(){clip.on=true}};
const map={maxCube:SIZE, lines:1, faceCanvas:{}, patchCanvas:sheet(), faceContext:context, patchContext:context};
// Nine cells of 40 x 60 on two faces, far enough apart to be nine patches.
const spots=[[-400,-400],[0,-400],[400,-400],[-400,0],[0,0],[400,0]], cells=[];
for (const face of [0, 3]) for (const at of spots) cells.push({face, at});
map.cells=cells.map(()=>({nbrs:[]})); map.cellIndex=new Map(cells.map((c,i)=>[`${i},0`,i]));
function planetGpuMapFaceGeometry(m,bake,face) {
  return {reach:60, byIndex:new Map(cells.flatMap((c,i)=>c.face!==face?[]:
    [[i,{box:[c.at[0]-20,c.at[1]-30,c.at[0]+20,c.at[1]+30]}]]))};
}
const planetGpuMapFaceEntries=(m,g,box)=>box;
function planetGpuMapPaintGround(box) {
  if (!box) return;                                   // a whole face
  assert.equal(cx, context); assert.ok(clip.on);
  log.push({paint:true, clip:[...clip], box, transform});
}
const world=turn=>{state={seed:7, turn, map:{tiles:cells.map((c,i)=>({pos:[i,0], owner:turn}))}};
  TMAP=new Map(state.map.tiles.map(t=>[key(t.pos),t]));};
const frame={radius:2*SIZE/Math.PI, scale:1, spectator:true};
world(1); planetGpuMapBakeLines(gl,map,frame); log.length=0; resizes=0;
world(2); planetGpuMapBakeLines(gl,map,frame);
assert.equal(cx, main);
const paints=log.filter(o=>o.paint), ups=log.filter(o=>o.upload);
assert.equal(ups.length, cells.length); assert.equal(paints.length, cells.length);
// One wipe, every patch painted, and only then the uploads: one picture of the sheet serves them all.
assert.equal(log.filter(o=>o.clear).length, 1);
assert.ok(log.findLastIndex(o=>o.paint) < log.findIndex(o=>o.upload));
for (const [i,u] of ups.entries()) {
  // A quarter of a cell round each changed cell, no more.
  assert.deepEqual([u.w,u.h], [70,90]);
  const p=paints.find(o=>o.clip[0]===u.sx && o.clip[1]===u.sy);
  assert.deepEqual(p.clip.slice(2,4), [u.w,u.h]);
  // The painter's origin puts the patch's own corner at its place on the sheet.
  assert.deepEqual(p.transform, [1, SIZE/2-u.x+u.sx, SIZE/2-u.y+u.sy]);
  assert.ok(u.sx+u.w <= map.patchCanvas.width && u.sy+u.h <= map.patchCanvas.height);
  for (const v of ups.slice(i+1))
    assert.ok(u.sx+u.w<=v.sx || v.sx+v.w<=u.sx || u.sy+u.h<=v.sy || v.sy+v.h<=u.sy, "patches overlap on the sheet");
}
assert.deepEqual(new Set(ups.map(u=>u.face)), new Set([20,23]));
assert.deepEqual([skip[11],skip[12]], [0,0]);         // nobody else's upload starts part way in
assert.equal(resizes, 1);
// The next turn uses the same canvas.
world(3); planetGpuMapBakeLines(gl,map,frame);
assert.equal(resizes, 1);
// Safari is sent each patch's own pixels, and they land where the canvas's did.
log.length=0; map.readOut=true; world(4); planetGpuMapBakeLines(gl,map,frame);
assert.deepEqual(log.filter(o=>o.upload), ups);
assert.ok(log.findLastIndex(o=>o.paint) < log.findIndex(o=>o.upload));
""")

    def test_only_safari_is_sent_pixels_read_out_of_the_canvas(self):
        """Safari and every browser on an iPhone copy the whole canvas to hand WebGL a corner of it."""
        self.check_js(between(APP, "function planetGpuMapHolds(made) {", "// Each axis's face") + """
const contexts=[], leanEffects=()=>lean; let lean=false;
const document={createElement:()=>({getContext:(kind,options)=>contexts.push(Boolean(options?.willReadFrequently))})};
const kept=(vendor, soft)=>{
  Object.defineProperty(globalThis, "navigator", {value:vendor===null ? undefined : {vendor}, configurable:true});
  contexts.length=0; const map=planetGpuMapHolds({soft}); return [map.readOut, ...contexts];
};
// Whether patches are read out, and which canvases are kept in memory: faces, patches, marks.
assert.deepEqual(kept("Apple Computer, Inc."), [true, false, false, true]);
for (const vendor of ["Google Inc.", "", undefined, null]) assert.deepEqual(kept(vendor), [false, false, false, false]);
// The globe without a graphics processor reads its canvases itself, from memory.
assert.deepEqual(kept("Apple Computer, Inc.", {}), [false, true, true, true]);
lean=true;
assert.deepEqual(kept("Apple Computer, Inc."), [true, true, true, true]);
assert.deepEqual(kept("Google Inc."), [false, true, true, true]);
""")

    def test_mark_atlas_streams_without_full_atlas_canvas(self):
        marks_src = between(APP, "// --- marks", "// The stage as the camera has it now")
        self.check_js(marks_src + """
// Sixty tiles of which no two look alike.
const DPR=1, PLANET_STRATEGIC_DETAIL_SCALE=.3, PLANET_STRATEGIC_INRADIUS=10,
      PLANET_GPU_MAP_MARK_HALF=1.2, PLANET_GPU_MAP_MARK_QUALITY=1,
      PLANET_GPU_MAP_SETTLE_MS=100,
      RES_BADGE_DETAIL_SCALE=1, RES_WORD_LABEL_SCALE=2, WORLD_WONDER_LABEL_SCALE=2,
      SHOW_RESOURCES=true, RESOURCE_DISPLAY="all", SHOW_ARTIFACT_SITES=false,
      PLANET_FLOODPLAIN_FEATURES=new Set(["floodplains"]);
let cam={scale:1,rot:0}, cameraZoom=null, dragState=null, touchGesture=null, cameraFlight=null, cx={};
let planetGpuMapTexture=null, gpuNeedsSettledPaint=false;
const main=cx, PLANET_GPU_MAP_STATS={markPaints:0,bakeMs:0,markMs:0};
const FINE=()=>false, shouldDrawResourceBadges=()=>true,
      districtBuildingsByTile=()=>new Map(), isNaturalWonder=()=>false,
      resourceMarkerVisible=()=>false, resourceIsImproved=()=>false, hash2=()=>0, planetStrategicAlpha=()=>1, hillSeatsLow=()=>false,
      drawFloodplainPoolCluster=()=>{};
const painted=[];
function drawPlanetStrategicMark(t, tileKey) { assert.equal(cx, context); painted.push(tileKey); }
const ops=[], pixelStores=[];
let peakMarkPixels=0;
const gl={TEXTURE_2D:3553, RGBA:6408, UNSIGNED_BYTE:5121, TEXTURE_MIN_FILTER:10241,
  LINEAR_MIPMAP_LINEAR:9987, UNPACK_PREMULTIPLY_ALPHA_WEBGL:37441, UNPACK_FLIP_Y_WEBGL:37440,
  UNPACK_SKIP_PIXELS:3316, UNPACK_SKIP_ROWS:3315,
  bindTexture(){}, texParameteri(){},
  pixelStorei(p,v){ pixelStores.push([p,v]); },
  texImage2D(t,l,ifmt,w,h,b,fmt,ty,data){ ops.push(["alloc",w,h,data]); },
  texSubImage2D(t,l,x,y,fmt,ty,c){
    peakMarkPixels=Math.max(peakMarkPixels, c.width*c.height);
    ops.push(["sub",x,y,c.width,c.height]);
  },
  generateMipmap(){ ops.push(["mip"]); }};
const context={setTransform(){}, clearRect(){}, save(){}, restore(){}, beginPath(){}, rect(){},
               clip(){}, translate(){}, scale(){}, globalAlpha:1};
const tiles=Array.from({length:60}, (_,i)=>({pos:[i,0], terrain:"grass", hills:true, wonder:"w"+i, appeal:i, yields:[1,0]}));
const map={maxTexture:2048, inradiusMax:.1, marks:1, markCanvas:{width:1,height:1}, markContext:context,
  cells:tiles.map(()=>({center:[0,0,1]})), cellIndex:new Map(tiles.map((t,i)=>[key(t.pos),i]))};
state={seed:1, turn:5, camps:[], cities:[], active_disasters:[], map:{tiles}};
const frame={radius:100, scale:1, spectator:true, visible:new Set()};

// Unread fields must not change the mark field hash.
const a=planetGpuMapMarkFields({pos:[0,0], terrain:"grass", hills:true, appeal:1, yields:[2], road:1});
const b=planetGpuMapMarkFields({pos:[0,0], terrain:"grass", hills:true, appeal:9, yields:[9], road:3});
assert.equal(a, b);

// 1. Fresh bake (>48 marks): null texImage2D + row-strip uploads + canvas shrunk to 1x1.
assert.equal(planetGpuMapMarks(gl, map, frame), "");
assert.equal(cx, main);
const marks=map.marks_, size=marks.slot, cols=marks.atlas/size;
assert.equal(painted.length, 60);
assert.deepEqual(ops[0], ["alloc", marks.atlas, marks.atlas, null]);
const rowSubs=ops.filter(o=>o[0]==="sub");
assert.ok(rowSubs.length >= 2 && rowSubs.every(o=>o[1]===0 && o[3]===marks.atlas && o[4]===size));
assert.ok(peakMarkPixels === marks.atlas * size && peakMarkPixels < marks.atlas * marks.atlas);
assert.equal(map.markCanvas.width, 1);
assert.equal(map.markCanvas.height, 1);
assert.ok(!pixelStores.some(([p])=>p===gl.UNPACK_SKIP_PIXELS || p===gl.UNPACK_SKIP_ROWS));
assert.deepEqual(ops.at(-1), ["mip"]);

// 2. Incremental turn: 2 dirty marks + 10 unread changes -> only 2 single-cell uploads, 1x1 after.
ops.length=0; painted.length=0; peakMarkPixels=0;
state={...state, turn:6, map:{tiles:tiles.map((t,i)=>
  i<2 ? {...t, improvement:"farm"} : (i<12 ? {...t, appeal:t.appeal+10, road:2} : t))}};
assert.equal(planetGpuMapMarks(gl, map, frame), "");
assert.equal(painted.length, 2);
assert.equal(ops.filter(o=>o[0]==="alloc").length, 0);
const cellSubs=ops.filter(o=>o[0]==="sub");
assert.equal(cellSubs.length, 2);
for (const [k, s] of [["0,0", marks.slotOf.get("0,0")], ["1,0", marks.slotOf.get("1,0")]]) {
  assert.ok(cellSubs.some(o=>o[1]===(s%cols)*size && o[2]===Math.floor(s/cols)*size && o[3]===size && o[4]===size), k);
}
assert.equal(peakMarkPixels, size * size);
assert.equal(map.markCanvas.width, 1);
assert.equal(map.markCanvas.height, 1);
assert.deepEqual(ops.at(-1), ["mip"]);

// 3. Another size: a sheet of its own, a row at a time, and the marks there serve until it is whole.
let made=0; const dropped=[];
planetGpuMapTexture=()=>"sheet"+(++made); gl.deleteTexture=t=>dropped.push(t);
let clock=performance.now()+1000; performance.now=()=>clock;
const paintMark=planetGpuMapPaintMark; planetGpuMapPaintMark=(...a)=>{ clock+=1; paintMark(...a); };
const before=map.marks_, bigger={...frame, radius:1333}; ops.length=0; painted.length=0;
assert.equal(planetGpuMapMarks(gl, map, bigger), "");
assert.equal(map.marks_, before); assert.ok(map.marksAhead.asked===before.asked*2);
assert.ok(painted.length>0 && painted.length<60); assert.ok(gpuNeedsSettledPaint);
// A mark that changes while the new sheet is made is right in the sheet on show, and in the new one.
state={...state, turn:7, map:{tiles:state.map.tiles.map((t,i)=>i===0 ? {...t, improvement:"mine"} : t)}};
for (let i=0; i<20 && map.marksAhead; i++) assert.equal(planetGpuMapMarks(gl, map, bigger), "");
assert.equal(map.marksAhead, null); assert.equal(map.marks, "sheet1"); assert.deepEqual(dropped, [1]);
assert.equal(map.marks_.asked, before.asked*2); assert.equal(map.marks_.slotOf.size, 60); assert.ok(map.marks_.serial>before.serial);
assert.equal(map.marks_.keyOf.get("0,0"), map.markKeys.wanted.find(item=>item.tileKey==="0,0").markKey);
assert.equal(map.marks_.state, state);
painted.length=0; planetGpuMapMarks(gl, map, bigger); assert.deepEqual(painted, []);
// Zoomed back out before a sheet is done: it is dropped, and its texture with it.
planetGpuMapMarks(gl, map, {...frame, radius:2700}); assert.ok(map.marksAhead);
planetGpuMapMarks(gl, map, {...frame, radius:10, scale:.1}); assert.equal(map.marksAhead, null); assert.deepEqual(dropped, [1, "sheet2"]);

// Another detail on the way waits for the camera to stop; the marks there serve.
cameraZoom={}; cam.scale=.5; painted.length=0; planetGpuMapMarks(gl, map, bigger);
assert.equal(map.marksAhead, null); assert.deepEqual(painted, []);
cameraZoom=null; clock+=1000; planetGpuMapMarks(gl, map, bigger); assert.ok(map.marksAhead);
for (let i=0; i<20 && map.marksAhead; i++) planetGpuMapMarks(gl, map, bigger);
assert.ok(map.marks_.signature.includes("|000")); planetGpuMapDropMarksAhead(gl, map);
// A camera that follows an empire crosses a step and comes back before it stops. A mark
// that changes meanwhile is painted as the sheet is, or the sheet kept would be mixed.
const drawMark=drawPlanetStrategicMark, zooms=[]; drawPlanetStrategicMark=(...a)=>{ zooms.push(cam.scale); drawMark(...a); };
const turnOf=improvement=>{ state={...state, turn:state.turn+.1, map:{tiles:state.map.tiles.map((t,i)=>i===1 ? {...t, improvement} : t)}}; };
cameraZoom={}; cam.scale=1.4; turnOf("camp"); planetGpuMapMarks(gl, map, bigger);
assert.deepEqual(zooms, [.5]); assert.equal(cam.scale, 1.4); assert.equal(map.marks_.scale, .5);
drawPlanetStrategicMark=drawMark; cameraZoom=null; clock+=1000; cam.scale=1;

// A zoom through size after size from afar, no marks yet: the sheet begun is the one that is shown.
const held=map.marks_; map.marks_=null; cameraZoom={}; painted.length=0;
let zoomed=1300, frames=0; do { assert.equal(planetGpuMapMarks(gl, map, {...frame, radius:zoomed}), ""); zoomed*=1.5; frames++; } while (map.marksAhead);
assert.equal(painted.length, 60); assert.ok(frames>1 && frames<6, frames); assert.equal(map.marks_.asked, 32);
cameraZoom=null; clock+=1000; map.marks_=held;

// 4. A jump to quite other tiles: no mark is placed past the end of the sheet.
const sheet=map.marks_;
state={...state, turn:8, map:{tiles:state.map.tiles.map(t=>({pos:[t.pos[0]+100,0], terrain:"grass", hills:true, wonder:"x"+t.wonder}))}};
map.cellIndex=new Map(state.map.tiles.map((t,i)=>[key(t.pos),i]));
planetGpuMapMarks(gl, map, bigger); assert.equal(map.marks_, sheet); assert.equal(sheet.slotOf.size, 60);
assert.ok([...sheet.slotOf.values()].every(slot=>slot<sheet.capacity)); assert.equal(new Set(sheet.slotOf.values()).size, 60);
""")

    def test_tiles_that_look_alike_share_one_picture(self):
        marks_src = between(APP, "// --- marks", "// The stage as the camera has it now")
        self.check_js(marks_src + """
const DPR=1, PLANET_STRATEGIC_DETAIL_SCALE=.3, PLANET_STRATEGIC_INRADIUS=10, PLANET_GPU_MAP_MARK_HALF=1.2, PLANET_GPU_MAP_MARK_QUALITY=1, PLANET_GPU_MAP_SETTLE_MS=100,
      RES_BADGE_DETAIL_SCALE=1, RES_WORD_LABEL_SCALE=2, WORLD_WONDER_LABEL_SCALE=2, SHOW_RESOURCES=true, RESOURCE_DISPLAY="all", SHOW_ARTIFACT_SITES=false, PLANET_FLOODPLAIN_FEATURES=new Set();
let cam={scale:1,rot:0}, cameraZoom=null, dragState=null, touchGesture=null, cameraFlight=null, cx={}, gpuNeedsSettledPaint=false;
const PLANET_GPU_MAP_STATS={markPaints:0,bakeMs:0,markMs:0}, FINE=()=>false, shouldDrawResourceBadges=()=>true, districtBuildingsByTile=()=>new Map(), isNaturalWonder=()=>false,
      resourceMarkerVisible=t=>!!t.resource, resourceIsImproved=t=>!!(t.resource&&t.improvement), hillSeatsLow=()=>false, drawFloodplainPoolCluster=()=>{},
      planetStrategicAlpha=({tile},visible,spectator)=>spectator||visible.has(key(tile.pos)) ? 1 : .5;
const hash2=(q,r)=>{ const h=Math.sin(q*12.9+r*78.2)*43758.5; return h-Math.floor(h); };
const DIRS=[], S=1;
// What stands at each place of the sheet, as the painter was told it.
const sheet=new Map(); let painted=[], now=null;
function drawPlanetStrategicMark(t, tileKey, cities, camps) { painted.push(tileKey); now=[t.terrain==="mountain", t.hills, t.feature, t.improvement, t.improvement==="farm" ? farmLot(t) : 0, t.resource, t.resource&&t.improvement ? t.owner : 0, camps.has(tileKey), cx.globalAlpha].join(); }
const gl={bindTexture(){}, texParameteri(){}, pixelStorei(){}, generateMipmap(){}, deleteTexture(){}, texImage2D(t,l,f,w,h){ if (w>1) sheet.clear(); }, texSubImage2D(t,l,x,y,f,u,c){ if (row) for (const [at, what] of row) sheet.set((x+at)+","+y, what); row=null; }};
let row=null; const context={setTransform(){}, clearRect(){}, save(){}, beginPath(){}, rect(){}, clip(){}, scale(){}, globalAlpha:1, translate(x){ this.x=x; }, restore(){ (row??=[]).push([this.x-(map.marksAhead??map.marks_).slot/2, now]); }};
const kinds=[{hills:true}, {feature:"forest"}, {terrain:"mountain"}, {hills:true, improvement:"mine"}, {improvement:"farm"}, {resource:"wheat"}, {resource:"iron", improvement:"mine"}];
const tiles=Array.from({length:420}, (_,i)=>({pos:[i%30, Math.floor(i/30)], terrain:i%2 ? "plains" : "grass", owner:i%3, fallout_until:0, planned_district:i%5 ? null : "campus", ...kinds[i%7]}));
const map={maxTexture:4096, inradiusMax:.1, marks:1, markCanvas:{width:1,height:1}, markContext:context, cells:tiles.map(t=>({center:[t.pos[0]/30, 0, 1]})), cellIndex:new Map(tiles.map((t,i)=>[key(t.pos),i]))};
state={seed:1, turn:5, camps:[], cities:[], active_disasters:[], map:{tiles}};
let frame={radius:600, scale:1, spectator:true, visible:new Set()};
const draw=()=>{ painted=[]; assert.equal(planetGpuMapMarks(gl, map, frame), ""); return painted.length; };
// Whatever happened, every tile shows a picture of what stands on it now, and the counts are right.
function whole() {
  const {marks_:m, markKeys:{context:c, wanted}} = map, cols=m.atlas/m.slot, uses=new Map(); let checked=0;
  for (const item of wanted) { if (!m.slotOf.has(item.tileKey)) { assert.ok(m.stage); continue; } const slot=m.slotOf.get(item.tileKey), t=item.tile; assert.ok(slot<m.capacity);
    cx={globalAlpha:1}; const keep=painted; drawPlanetStrategicMark(t, item.tileKey, c.cityTiles, c.campSet); painted=keep; painted.pop();
    assert.equal(sheet.get(slot%cols*m.slot+","+Math.floor(slot/cols)*m.slot), now, item.tileKey); uses.set(item.markKey, (uses.get(item.markKey)||0)+1); checked++; }
  for (const [markKey, look] of m.looks) assert.equal(look.uses, uses.get(markKey)||0); assert.ok(m.looks.size<=m.capacity); assert.equal(m.slotOf.size, checked); return checked;
}
// 420 tiles: five plain kinds, a farm in at most sixteen ways, an iron mine in each owner's colour.
const first=draw(), lots=new Set(tiles.filter(t=>t.improvement==="farm").map(farmLot)).size;
assert.equal(first, 5+lots+3); assert.ok(lots>8 && lots<=16); assert.equal(whole(), 420);
assert.ok(map.marks_.atlas <= map.marks_.slot*Math.ceil(Math.sqrt(first*1.3+16)));

// A turn that brings nothing new to look at paints nothing, but the tile shows its new picture.
const turn=change=>{ state={...state, turn:state.turn+1, map:{tiles:state.map.tiles.map(change)}}; }, serial=map.marks_.serial;
turn((t,i)=>i===0 ? {...t, improvement:"mine"} : t); assert.equal(draw(), 0); assert.equal(whole(), 420); assert.ok(map.marks_.serial>serial, "the instances are told");
assert.equal(map.marks_.slotOf.get("0,0"), map.marks_.slotOf.get("3,0"));
turn((t,i)=>i===1 ? {...t, feature:"jungle"} : i===2 ? {...t, terrain:"grass", hills:true, owner:2} : {...t, owner:t.resource&&t.improvement ? t.owner : 2}); assert.equal(draw(), 1); whole();
const still=map.marks_.serial; turn(t=>({...t, planned_district:"harbor", appeal:4})); assert.equal(draw(), 0); assert.equal(map.marks_.serial, still);

// Fog that comes and goes over the same tiles, as a scout walks: the shader makes a mark faint, so a picture serves in sight and out of it.
const fog=hidden=>{ frame={...frame, spectator:false, visible:new Set(tiles.filter((t,i)=>!hidden(i)).map(t=>key(t.pos)))}; const n=draw(); assert.equal(whole(), 420); return n; };
fog(()=>false); // a seat's own sheet
for (const hidden of [i=>i<40, i=>i>=40&&i<80, i=>i%2, ()=>true]) assert.equal(fog(hidden), 0, "sight painted a mark");

// Looks come and go for two hundred turns: places are handed on, never doubly, never past the end.
let made=0; const planetGpuMapTexture=()=>++made;
frame={...frame, spectator:true}; draw(); const sheets=new Set(); let handedOn=0;
for (let i=0; i<200; i++) { turn((t,k)=>k%20===i%20 ? {...t, feature:"f"+(i+k%3), terrain:"grass"} : t); const n=draw(), m=map.marks_; whole(); sheets.add(m); if (m.next===m.capacity) handedOn+=n;
  assert.ok(m.atlas<=2*m.slot*Math.sqrt(map.markKeys.looks*1.3+16)+m.slot); }
assert.ok(handedOn>50 && sheets.size<8, `${handedOn} places handed on, ${sheets.size} sheets`);
// Another size, made beside this one a row at a time: each look once there too, and every tile finds its own.
const looksNow=map.markKeys.looks; gl.texImage2D=(t,l,f,w)=>{ if (w>1) sheet.clear(); };
const was=map.marks_; frame={...frame, radius:1200}; let laid=0, steps=0; do { laid+=draw(); steps++; } while (map.marks_===was && steps<99);
assert.equal(laid, looksNow); assert.equal(map.marks_.asked, was.asked*2); assert.equal(whole(), 420);
// A peak and a flat tile with the same on them are not alike.
turn((t,i)=>i===20 || i===21 ? {pos:t.pos, terrain:i===20 ? "mountain" : "grass", hills:true} : t); draw(); whole(); assert.notEqual(map.marks_.slotOf.get("20,0"), map.marks_.slotOf.get("21,0"));
// Another camp, a tile that loses all it had: both show.
state={...state, turn:state.turn+1, camps:[[4,1]], map:{tiles:state.map.tiles.map((t,i)=>i===9 ? {pos:t.pos, terrain:"grass"} : t)}}; draw(); assert.equal(whole(), 419);

// Zoomed in, with the ground in squares or its squares on their way, only the marks near the stage are painted.
const planetGpuMapStage=f=>({at:f.at}), planetGpuMapOnStage=(stage, center)=>Math.abs(center[0]-stage.at)<.1, planetGpuMapStageHolds=(stage, f)=>Math.abs(stage.at-f.at)<.05;
const shows=(i, at)=>Math.abs(tiles[i].pos[0]/30-at)<.1, near=at=>tiles.filter((t,i)=>shows(i, at) && i!==9).length, settle=()=>{ let n=0; do n+=draw(); while (map.marksAhead); return n; };
turn((t,i)=>i===9 ? t : {pos:t.pos, terrain:"grass", hills:true, feature:"k"+i%200});   // two hundred looks
map.closeAhead={}; frame={...frame, at:.3, radius:625}; const early=settle(), zoomedIn=map.marks_;
assert.ok(zoomedIn.stage && early>20 && early<=near(.3) && early<200, early); assert.equal(whole(), near(.3)); assert.ok(zoomedIn.capacity>map.markKeys.looks && map.markKeys.looks>=200, "but there is room for all of them");
map.closeAhead=null; map.closeOn=true; assert.equal(draw(), 0, "the squares are there: it is the sheet they want"); assert.equal(map.marks_, zoomedIn);
// A mark that changes out of sight waits; the globe turns, and it is painted as it comes near, on the same sheet.
const hid=tiles.findIndex((t,i)=>t.pos[0]===27), seen=tiles.findIndex((t,i)=>t.pos[0]===8);
turn((t,i)=>i===hid || i===seen ? {...t, feature:"new"+i} : t); assert.equal(draw(), 1); assert.equal(whole(), near(.3));
frame={...frame, at:.33}; assert.equal(draw(), 0, "not for every step"); let brought=0;
for (let at=.33; at<=.9; at+=.03) { frame={...frame, at}; brought+=draw(); whole(); } assert.ok(map.marks_.slotOf.has(key(tiles[hid].pos))); assert.equal(map.marks_, zoomedIn);
for (let at=.9; at>=.3; at-=.03) { frame={...frame, at}; brought+=draw(); whole(); } assert.ok(brought<=200, `${brought}: a picture is painted once`);
// Drawn back out it stays a sheet of the marks near the stage, so the others do not come all at once; the next sheet has every mark again.
map.closeOn=false; frame={...frame, at:.5}; assert.ok(settle()<200); assert.equal(map.marks_, zoomedIn); assert.equal(whole(), near(.5));
frame={...frame, radius:1250}; settle(); assert.notEqual(map.marks_, zoomedIn); assert.equal(whole(), 419); assert.equal(map.marks_.stage, null);

// More looks than the sheet has places: a larger one is made beside it, and the one there shows what it can.
let clock=5000; performance.now=()=>clock; const paintMark=planetGpuMapPaintMark; planetGpuMapPaintMark=(...a)=>{ clock+=1; paintMark(...a); };
gl.texImage2D=()=>{};                                   // two sheets at once: what is painted is counted, not looked at
turn((t,i)=>({pos:t.pos, terrain:"grass", hills:true, feature:"p"+i%60})); settle(); clock+=1000;
const little=map.marks_; turn((t,i)=>({...t, feature:"p"+i%60, resource:i%7 ? null : "r"+i})); while (map.markKeys.looks<=little.capacity) { turn((t,i)=>({...t, wonder:"q"+i})); draw(); if (map.marks_===little && !map.marksAhead) continue; break; }
assert.equal(map.marks_, little, "it serves until the other is whole"); assert.ok(map.marksAhead && map.marksAhead.capacity>map.markKeys.looks && map.marksAhead.asked===little.asked);
assert.equal(little.looks.size, little.capacity, "at rest it shows all it has room for"); assert.ok([...little.slotOf.values()].every(slot=>slot<little.capacity)); assert.equal(little.state, null, "and the next picture looks again");
let pictures=1, most=0; do { most=Math.max(most, draw()); pictures++; } while (map.marksAhead && pictures<99);
assert.ok(pictures>5 && most<110, `${pictures} pictures, ${most} at most in one`); assert.notEqual(map.marks_, little); assert.equal(map.marks_.slotOf.size, 420); assert.equal(map.marks_.state, state);

// A camera on its way: a picture paints a dozen new marks, the others follow, and at rest they are all there at once.
turn((t,i)=>i<50 ? {...t, wonder:"new"+i} : t); cameraZoom={}; gpuNeedsSettledPaint=false; const sheetNow=map.marks_;
assert.equal(draw(), 12); assert.ok(gpuNeedsSettledPaint); assert.equal(sheetNow.slotOf.size, 420-38); assert.equal(draw(), 12);
cameraZoom=null; clock+=1000; assert.equal(draw(), 26); assert.equal(map.marks_, sheetNow); assert.equal(sheetNow.slotOf.size, 420); assert.equal(draw(), 0);
""")

    def test_a_landmarks_painter_reads_no_field_its_key_leaves_out(self):
        """Tiles with one mark key share a picture, so what a painter reads must be in the key."""
        unread = set(re.findall(r'"(\w+)"', between(APP, "const PLANET_GPU_MARK_UNREAD = new Set([", "]);")))
        self.assertTrue({"pos", "owner", "terrain", "fallout_until"} <= unread)
        sources = [(ASSETS / name).read_text(encoding="utf-8") for name in ("app.js", "app_setup.js", "app_palette.js", "app_launches.js")]
        bodies = {m[1]: m[0] for source in sources for m in re.finditer(r"^function (\w+)\(.*?^}$", source, re.M | re.S)}
        reached, pending = set(), ["planetGpuMapPaintMark"]
        while pending:
            name = pending.pop()
            if name in reached or name not in bodies: continue
            reached.add(name)
            pending += re.findall(r"\b(\w+)\(", re.sub(r"//.*", "", bodies[name]))
        self.assertTrue({"drawImprovement", "drawDistrict", "drawResourceWordBadge", "drawFeatureEffects", "drawFalloutSign"} <= reached)
        reads = {(name, field) for name in reached for field in re.findall(r"\b(?:t|tile)\??\.(\w+)", re.sub(r"//.*", "", bodies[name])) if field in unread}
        # Each of these is in the key in another form: the peak, the disaster over
        # the tile, whether its fallout lasts, and the colours of a worked deposit.
        self.assertEqual(reads, {("drawPlanetStrategicMark", "terrain"), ("drawStrategicTerrainMark", "terrain"), ("drawFeatureEffects", "pos"),
                                 ("falloutStrength", "fallout_until"), ("falloutStrength", "pos"), ("resourceLabelInk", "owner")})
        self.assertIn("if (!resourceIsImproved(t)) return", bodies["resourceLabelInk"])
        self.assertEqual({name for name in reached if re.search(r"\bfarmLot\(", bodies[name])} - {"farmLot"}, {"drawImprovement"})

    def test_a_landmarks_shadow_is_never_fetched_from_the_graphics_processor(self):
        self.check_js("const SHADE_SPRITES = {};" + between(APP, "function shadeSprite(", "function wonderFace(") +
                      between(APP, "function radialSprite(", "// Status marks keep their on-screen size") + """
// Two kinds of canvas, as a browser has them; drawing the one onto the other waits for the graphics processor.
let fetched=0, drawn=0;
const surface=memory=>({memory, createRadialGradient:()=>({addColorStop(){}}), fillRect(){},
  drawImage(source){ drawn++; if (memory && !source.context.memory) fetched++; }});
globalThis.document={createElement:()=>{const c={getContext:(kind,options)=>c.context ||= surface(Boolean(options?.willReadFrequently))}; return c;}};
let cx=surface(true);
for (let i=0;i<40;i++) contactAO(i, 0, 9, 4);
assert.equal(drawn, 40); assert.equal(fetched, 0);
""")

    def test_lean_face_size_uses_half_octave_steps_and_idle_marks_shrink_to_1x1(self):
        face_fn = between(APP, "function planetGpuMapFaceSize(", "// A changed coast")
        marks_src = between(APP, "// --- marks", "// The stage as the camera has it now")
        self.check_js(face_fn + marks_src + """
let lean = true, nowMs = 1000;
const leanEffects = () => lean;
const performance = { now: () => nowMs };
const DPR = 1, PLANET_GPU_MAP_FACE_QUALITY = 1, PLANET_STRATEGIC_DETAIL_SCALE = .3;
const rFor = wanted => wanted * 2 / Math.PI;
// Lean half-octave sizing avoids the 1024 -> 2048 (+96 MiB) jump across the upper half of each octave.
assert.equal(planetGpuMapFaceSize(rFor(200)), 256);
assert.equal(planetGpuMapFaceSize(rFor(300)), 384);
assert.equal(planetGpuMapFaceSize(rFor(450)), 512);
assert.equal(planetGpuMapFaceSize(rFor(650)), 768);
assert.equal(planetGpuMapFaceSize(rFor(1100)), 1536);
assert.equal(planetGpuMapFaceSize(rFor(1536)), 1536);
assert.equal(planetGpuMapFaceSize(rFor(1600)), 2048);
lean = false;
assert.equal(planetGpuMapFaceSize(rFor(300)), 512);
assert.equal(planetGpuMapFaceSize(rFor(1100)), 2048);

// Zoomed out below PLANET_STRATEGIC_DETAIL_SCALE releases stale markKeys immediately and shrinks idle marks after 8s on lean.
lean = true;
const shrunk = [];
const gl = { TEXTURE_2D: 3553, RGBA: 6408, UNSIGNED_BYTE: 5121, TEXTURE_MIN_FILTER: 10241, LINEAR: 9729,
  bindTexture() {},
  texImage2D(t, l, ifmt, w, h) { shrunk.push(["tex", w, h]); },
  texParameteri(t, p, v) { shrunk.push(["param", p, v]); } };
const oldState = { seed: 1, turn: 1 };
state = { seed: 1, turn: 2 };
const map = { marks: 7, marks_: { atlas: 2048, slot: 64 }, markKeys: { state: oldState, wanted: [1, 2] } };
const outFrame = { scale: 0.2, radius: 100, spectator: true, visible: new Set() };
assert.equal(planetGpuMapMarks(gl, map, outFrame), "");
assert.equal(map.markKeys, null); // stale markKeys dropped immediately
assert.ok(map.marks_ !== null);   // marks texture kept during initial 8s grace window
assert.equal(shrunk.length, 0);
nowMs = 5000;
planetGpuMapMarks(gl, map, outFrame);
assert.ok(map.marks_ !== null);   // 4s idle: still kept
nowMs = 9500;
planetGpuMapMarks(gl, map, outFrame);
assert.equal(map.marks_, null);   // >=8s idle on lean: shrunk to 1x1 and released
assert.deepEqual(shrunk, [["tex", 1, 1], ["param", 10241, 9729]]);
""")

    def test_lean_visible_face_first_baking_defers_offscreen_faces_and_wakes_on_rotation(self):
        self.check_js("""
const leanEffects = () => true;
const MAPW = 1000, MAPH = 700, DPR = 1, PLANET_STRATEGIC_DETAIL_SCALE = .3, SKY_MARKERS = 10,
      PLANET_GPU_MAP_SETTLE_MS = 100, PLANET_GPU_MAP_REBAKE_DRIFT = .1;
let cameraZoom = null, cameraFlight = null, touchGesture = null, cx = {};
const main = cx, uploads = [], paintedFaces = [], geoFaces = [];
const PLANET_GPU_MAP_STATS = {faceBakes: 0, fullBakes: 0, bakeMs: 0, lineMs: 0};
const planetGpuMapFaceSize = () => 128;
const gl = { TEXTURE_CUBE_MAP_POSITIVE_X: 10, RGBA: 6408, UNSIGNED_BYTE: 5121,
  bindTexture() {}, pixelStorei() {},
  texImage2D(face, l, ifmt, a, b, c, d, e, pixels) {
    uploads.push(arguments.length === 9 ? ["null", face, a, b, pixels] : ["paint", face]);
  },
  texSubImage2D(face, l, x, y) { uploads.push(["sub", face, x, y]); },
  generateMipmap() { uploads.push(["mip"]); } };
const context = { setTransform() {}, clearRect() {}, save() {}, restore() {}, beginPath() {}, rect() {}, clip() {} };
const map = { maxCube: 256, lines: 1, faceCanvas: {width: 1, height: 1}, patchCanvas: {width: 1, height: 1},
  faceContext: context, patchContext: context, cells: [{nbrs: []}, {nbrs: []}],
  cellIndex: new Map([["0,0", 0], ["1,0", 1]]) };
function planetGpuMapFaceGeometry(m, b, face) {
  geoFaces.push(face);
  const byIndex = new Map(face === 0 ? [[0, {box: [-5, -5, 5, 5]}]] : face === 1 ? [[1, {box: [-5, -5, 5, 5]}]] : []);
  return {byIndex, reach: 1};
}
function planetGpuMapFaceEntries(m, g, box) { return box || "all"; }
function planetGpuMapPaintGround() { assert.equal(cx, context); paintedFaces.push(geoFaces.at(-1)); }
state = { seed: 7, turn: 1, map: { tiles: [{pos: [0, 0]}, {pos: [1, 0]}] } };
const frame = { radius: 1800, scale: 1, spectator: true, centerX: 500, centerY: 350, basis: {out: [1, 0, 0]} };

// 1. Zoomed in on +X (face 0): only face 0 paints; faces 1-5 get null allocs with zero geometry/Skia work.
planetGpuMapBakeLines(gl, map, frame);
assert.equal(cx, main);
assert.deepEqual(paintedFaces, [0]);
assert.deepEqual(geoFaces, [0]);
assert.deepEqual([...map.bake.pending].map(square => square.face), [1, 2, 3, 4, 5]);
assert.deepEqual(uploads.splice(0), [
  ["paint", 10], ["null", 11, 128, 128, null], ["null", 12, 128, 128, null],
  ["null", 13, 128, 128, null], ["null", 14, 128, 128, null], ["null", 15, 128, 128, null], ["mip"]
]);
assert.equal(map.faceCanvas.width, 1);

// 2. Steady frame looking at +X: no uploads, no geometry.
planetGpuMapBakeLines(gl, map, frame);
assert.deepEqual(uploads, []);

// 3. Next turn mutates only tile 1 (on pending off-screen face 1): skipped completely!
state.turn = 2;
state.map.tiles = [state.map.tiles[0], {pos: [1, 0], owner: 2}];
planetGpuMapBakeLines(gl, map, frame);
assert.deepEqual(uploads, []);
assert.deepEqual(paintedFaces, [0]);

// 4. Camera rotates to -X (face 1): face 1 wakes, paints whole from latest state, shrinks faceCanvas, mipmaps.
const rotated = { ...frame, basis: {out: [-1, 0, 0]} };
planetGpuMapBakeLines(gl, map, rotated);
assert.deepEqual(paintedFaces, [0, 1]);
assert.equal([...map.bake.pending].some(square => square.face === 1), false);
assert.deepEqual(uploads.splice(0), [["sub", 11, 0, 0], ["mip"]]);
assert.equal(map.faceCanvas.width, 1);
""")

    def test_squares_tile_the_globe_and_only_those_on_the_stage_show(self):
        self.check_js("""
const MAPW = 1000, MAPH = 700;
for (const [size, side] of [[256, 1], [512, 1], [768, 2], [1024, 2], [2048, 4]]) {
  const squares = planetGpuMapSquares(size);
  assert.equal(squares.length, 6 * side * side);
  assert.equal(squares.reduce((area, square) => {
    const {x0, y0, x1, y1} = planetGpuMapSquareRect(square, size);
    assert.ok(x1 - x0 <= 512 && y1 - y0 <= 512);
    return area + (x1 - x0) * (y1 - y0);
  }, 0), 6 * size * size);
}
// Every point of the globe that is on the stage lies in a square that shows.
const squares = planetGpuMapSquares(2048), n = 4;
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const unit = v => v.map(x => x / Math.hypot(...v));
for (const radius of [200, 500, 900, 3000]) for (const out of [[1, 0, 0], unit([1, 1, 1]), unit([-2, 1, .3]), unit([0, -1, 5])]) {
  const right = unit(Math.abs(out[2]) < .9 ? [-out[1], out[0], 0] : [0, -out[2], out[1]]);
  const up = [out[1] * right[2] - out[2] * right[1], out[2] * right[0] - out[0] * right[2], out[0] * right[1] - out[1] * right[0]];
  const frame = {radius, centerX: 420, centerY: 350, basis: {out}};
  const shown = new Set(squares.filter(square => planetGpuMapSquareShows(square, frame)));
  if (radius >= 900) assert.ok(shown.size < squares.length / 2, `${radius}: ${shown.size}`);
  for (let i = 0; i < 4000; i++) {
    const z = 1 - (2 * i + 1) / 4000, ring = Math.sqrt(1 - z * z), turn = i * 2.399963;
    const point = [ring * Math.cos(turn), ring * Math.sin(turn), z];
    if (dot(point, out) <= 0) continue;
    const x = frame.centerX + radius * dot(point, right), y = frame.centerY - radius * dot(point, up);
    if (x < 0 || y < 0 || x > MAPW || y > MAPH) continue;
    let face = 0, major = -Infinity, at;
    for (let f = 0; f < 6; f++) { const c = planetGpuMapFaceCoords(f, ...point); if (c[0] > major) { major = c[0]; face = f; at = c; } }
    const place = v => Math.min(n - 1, Math.floor((Math.atan2(v, major) / (Math.PI / 2) + .5) * n));
    assert.ok(shown.has(squares[(face * n + place(at[2])) * n + place(at[1])]), `radius ${radius}, face ${face}`);
  }
}
""")

    # The six faces on a stage of 1000 by 700, each square `cost` ms to paint.
    FACES = """
let clock = 0;
const performance = {now: () => clock};
const setTimeout = (later, ms) => { asked = {later, ms}; return 1; }, clearTimeout = () => { asked = null; };
let asked = null, gpuNeedsSettledPaint = false;
const MAPW = 1000, MAPH = 700, DPR = 1, PLANET_STRATEGIC_DETAIL_SCALE = .3, SKY_MARKERS = 10,
      PLANET_GPU_MAP_SETTLE_MS = 600, PLANET_GPU_MAP_REBAKE_DRIFT = .02, PLANET_GPU_MAP_MOVING_DRIFT = .25,
      PLANET_GPU_MAP_MOVING_REBAKE_MS = 300, PLANET_GPU_MAP_FACE_QUALITY = 1.2, PLANET_GPU_CLOSE_PITCH = 504, PLANET_GPU_CLOSE_SLOT = 512;
let cameraZoom = null, cameraFlight = null, touchGesture = null, cx = {};
const main = cx, PLANET_GPU_MAP_STATS = {faceBakes: 0, fullBakes: 0, bakeMs: 0, lineMs: 0};
const planetGpuMapFaceSize = radius => radius < 500 ? 512 : radius < 1500 ? 1024 : 4096;
const live = new Set([1]); let made = 1, bound = 0, mips = 0; const uploads = [];
const planetGpuMapTexture = () => { live.add(++made); return bound = made; };
const gl = {TEXTURE_CUBE_MAP_POSITIVE_X: 10, bindTexture(target, texture) { assert.ok(live.has(texture)); bound = texture; },
  pixelStorei() {}, texImage2D() {}, deleteTexture(texture) { assert.ok(live.delete(texture)); }, generateMipmap() { mips++; },
  texSubImage2D(face, l, x, y, w, h) { uploads.push([bound, face - 10, x, y, w, h]); }};
const context = {setTransform() {}, clearRect() {}, save() {}, restore() {}, beginPath() {}, rect() {}, clip() {}};
// No room for squares of ground (`maxClose`): this is about the faces.
const map = {maxCube: 2048, maxClose: 0, lines: 1, faceCanvas: {width: 1, height: 1}, patchCanvas: {width: 1, height: 1},
  faceContext: context, patchContext: context, cells: [{nbrs: []}], cellIndex: new Map([["0,0", 0]])};
const planetGpuMapFaceGeometry = (m, bake, face) => ({byIndex: new Map(face === 0 ? [[0, {box: [-3, -3, -1, -1]}]] : []), reach: 1});
const planetGpuMapFaceEntries = (m, g, box) => box || "all";
let cost = 0; function planetGpuMapPaintGround() { assert.equal(cx, context); clock += cost; }
const frameAt = radius => ({radius, scale: radius / 500, spectator: true, centerX: 500, centerY: 350, basis: {out: [1, 0, 0]}});
const draw = radius => { gpuNeedsSettledPaint = false; const answer = planetGpuMapBakeLines(gl, map, frameAt(radius)); assert.equal(cx, main); return answer; };
state = {seed: 7, turn: 1, map: {tiles: [{pos: [0, 0]}]}};
TMAP = new Map();
"""

    def test_a_zoom_paints_a_sharper_ground_a_few_squares_at_a_time_and_then_swaps_it_in(self):
        self.check_js(self.FACES + """
// The first ground is painted whole.
assert.equal(draw(400), ""); assert.equal(map.bake.faceSize, 512); assert.equal(PLANET_GPU_MAP_STATS.fullBakes, 1);
const first = map.bake;

// A zoom under way: the old ground serves, and squares cost no more than their time.
clock = 1000; cost = 5; cameraZoom = {}; uploads.length = 0; mips = 0;
assert.equal(draw(800), "");
assert.equal(map.bake, first); assert.equal(map.ahead.faceSize, 512, "half as sharp while the camera moves");
assert.equal(uploads.length, 2); assert.ok(uploads.every(([texture]) => texture === map.ahead.texture)); assert.equal(mips, 0);
assert.ok(gpuNeedsSettledPaint);

// A turn passes meanwhile: the ground on show gets it at once, the one being made when it takes over.
state = {...state, turn: 2, map: {tiles: [{pos: [0, 0], owner: 3}]}};
assert.equal(draw(800), "");
assert.ok(uploads.some(([texture, face, x, y, w]) => texture === 1 && face === 0 && w < 20));
for (let i = 0; i < 6 && map.ahead; i++) assert.equal(draw(800), "");
assert.equal(map.ahead, null); assert.notEqual(map.bake, first); assert.equal(map.bake.radius, 800);
assert.equal(map.bake.turn, 2); assert.equal(map.bake.tiles, state.map.tiles);
assert.deepEqual([...live], [map.lines]);
assert.ok(uploads.some(([texture, face, x, y, w]) => texture === map.lines && face === 0 && w < 20), "the turn's change is in it");
assert.equal(asked?.ms, 620, "the sharp ground is asked for once the camera has stopped");

// Stopped: as sharp as the camera asks, only what is on the stage; the rest waits for the camera to turn.
cameraZoom = null; clock += 1000; uploads.length = 0;
for (let i = 0; i < 20 && (i === 0 || map.ahead); i++) assert.equal(draw(800), "");
assert.equal(map.bake.faceSize, 1024); assert.equal(asked, null); assert.equal(gpuNeedsSettledPaint, false);
const waiting = map.bake.pending.size; assert.ok(waiting > 0);
uploads.length = 0; assert.equal(draw(800), ""); assert.deepEqual(uploads, []);
planetGpuMapBakeLines(gl, map, {...frameAt(800), basis: {out: [-1, 0, 0]}});
assert.ok(uploads.length > 0 && map.bake.pending.size < waiting);

// Zooming out, the ground on show only gets smaller: nothing is painted until the camera stops.
cameraZoom = {}; clock += 1000; uploads.length = 0;
for (const radius of [700, 500, 300, 250]) { clock += 400; assert.equal(draw(radius), ""); assert.equal(map.ahead, null); }
assert.deepEqual(uploads, []); assert.equal(asked?.ms, 620);

// Zoomed so far that the ground on show would be a smear: the cells are inked one by one meanwhile.
cameraZoom = {}; clock += 1000;
assert.equal(draw(3000), "");
assert.equal(draw(9000), "zooming");
// Another world is never shown on this one's ground.
cameraZoom = null; clock += 1000; state = {...state, seed: 8};
assert.equal(draw(800), ""); assert.equal(map.ahead, null); assert.equal(map.bake.pending.size, 0);
assert.deepEqual([...live], [map.lines]);
""")

    def test_a_camera_that_follows_an_empire_gets_the_ground_for_the_distance_it_keeps(self):
        self.check_js(self.FACES + """
// It flies from the first turn to the last, a frame every 50 ms. `ground` is what its map stands on by the end.
const fly = (radius, ms) => { for (const until = clock + ms; clock < until; clock += 50) { assert.equal(draw(typeof radius === "function" ? radius() : radius), ""); assert.ok(live.size <= 2); } };
const ground = () => [map.bake.radius, map.bake.faceSize, map.ahead].join();
draw(800); assert.equal(ground(), "800,1024,"); cameraFlight = {}; cost = 5; clock = 5000;

// It draws back. While it does, the ground there is serves; a second at one distance, and it is painted for that.
fly(800, 2000); uploads.length = 0; let r = 800; fly(() => Math.max(450, r *= .93), 600); assert.equal(ground(), "800,1024,"); assert.deepEqual(uploads, []);
fly(450, 600); assert.equal(ground(), "800,1024,"); fly(450, 1200); assert.equal(ground(), "450,512,"); assert.deepEqual([...live], [map.lines]);
assert.equal(asked, null, "nothing is left to do once it stops"); const bakes = PLANET_GPU_MAP_STATS.fullBakes;

// It breathes in and out over the edge between two sizes of face: the larger is made once, and serves both.
let step = 0; fly(() => 500 + 40 * Math.sin(step++ / 9), 20000); assert.equal(map.bake.faceSize, 1024); assert.equal(PLANET_GPU_MAP_STATS.fullBakes, bakes + 1); assert.equal(map.ahead, null);
assert.equal(asked?.ms, 620, "the ground for where it stops is asked for");

// Nearer: half as sharp on the way, and as sharp as under a camera that stands once it is there.
fly(900, 400); assert.equal(map.bake.faceSize, 512); assert.equal(map.bake.radius, 900); fly(900, 2000); assert.equal(ground(), "900,1024,");

// It stops: painted for just there.
fly(880, 1500); assert.equal(ground(), "900,1024,"); cameraFlight = null; clock += 1000; fly(880, 600); assert.equal(ground(), "880,1024,"); assert.equal(asked, null);
""")

    def test_watch_as_is_shown_on_the_ground_there_is_until_its_own_is_painted(self):
        self.check_js(self.FACES + """
let viewChanging = false;
const wholes = () => PLANET_GPU_MAP_STATS.fullBakes;
// `spectatePlayer`: the view changes and is drawn, and frames follow.
const watch = (player, radius = 400) => { viewChanging = true; state = {...state, view_player: player, map: {tiles: [{pos: [0, 0], owner: player}]}};
  uploads.length = 0; assert.equal(draw(radius), ""); viewChanging = false; };
draw(400); const spectators = map.bake; cost = 15; clock = 1000;

// The click is answered with two squares painted, not all that show, and none on the ground on show.
watch(2); assert.equal(map.bake, spectators); assert.equal(uploads.length, 2);
assert.ok(uploads.every(([texture]) => texture === map.ahead.texture)); assert.ok(gpuNeedsSettledPaint, "another frame is asked for");
assert.equal(map.ahead.ground, "7|1|true|2");
let frames = 1; for (; map.ahead; frames++) assert.equal(draw(400), "");
assert.equal(map.bake.ground, "7|1|true|2"); assert.equal(map.bake.tiles, state.map.tiles); assert.equal(map.bake.faceSize, 512);
assert.ok(frames > 1 && frames < 5, frames); assert.deepEqual([...live], [map.lines]);
uploads.length = 0; draw(400); assert.deepEqual(uploads, []); assert.equal(gpuNeedsSettledPaint, false);

// On a fast computer it is all there in the first frame.
cost = 1; watch(3); assert.equal(map.ahead, null); assert.equal(map.bake.ground, "7|1|true|3"); cost = 15;

// A turn that comes meanwhile is shown whole: its frame paints all that is left.
watch(null); assert.ok(map.ahead); state = {...state, turn: state.turn + 1};
assert.equal(draw(400), ""); assert.equal(map.ahead, null); assert.equal(map.bake.ground, "7|1|true|"); assert.equal(map.bake.turn, state.turn);

// Changed one's mind: the view gone back to has had its ground all along.
const mine = map.bake; watch(4); assert.ok(map.ahead); watch(null); assert.equal(map.ahead, null); assert.equal(map.bake, mine);
assert.deepEqual([...live], [map.lines]);

// Two people at one screen: the next is never shown the last one's lines.
const before = wholes(); state = {...state, view_player: 5}; uploads.length = 0;
assert.equal(draw(400), ""); assert.equal(map.ahead, null); assert.equal(map.bake.ground, "7|1|true|5"); assert.equal(wholes(), before + 1); assert.deepEqual(uploads, []);
// Nor is a smear, or the ground of another world.
watch(6, 1700 / 4 - 1); for (let i = 0; i < 9 && map.ahead; i++) draw(424);
state = {...state, seed: 9}; watch(1); assert.equal(map.ahead, null); assert.equal(map.bake.world, "9|1");
""")

    def test_with_few_tiles_and_no_graphics_processor_the_canvas_goes_on_until_the_ground_is_painted(self):
        self.check_js(self.FACES + """
let viewChanging = false;
map.soft = {}; cost = 5;
// Frames until this ground serves: each is the canvas's, paints two squares and asks for the next.
const until = (ground, radius = 400) => { let frames = 0;
  do { uploads.length = 0; assert.equal(draw(radius), "first squares"); assert.ok(gpuNeedsSettledPaint); assert.ok(uploads.length > 0 && uploads.length <= 2, uploads.length); frames++;
       state = {...state, turn: state.turn + 1}; } while (map.bake?.ground !== ground && frames < 99);   // a turn a frame does not hurry it
  uploads.length = 0; assert.equal(draw(radius), ""); assert.deepEqual(uploads, []); assert.equal(map.bake.turn, state.turn); assert.equal(map.ahead, null); assert.deepEqual([...live], [map.lines]);
  return frames; };
// A page's first world, one seen by somebody else, and another world.
assert.equal(until("7|1|true|"), 3); assert.equal(PLANET_GPU_MAP_STATS.fullBakes, 1);
state = {...state, view_player: 2}; assert.equal(until("7|1|true|2"), 3);
state = {...state, seed: 8}; assert.equal(until("8|1|true|2"), 3);
// Under a camera that comes nearer all the while it is painted all the same, half as sharp.
state = {...state, seed: 9}; cameraZoom = {}; let radius = 600, frames = 0;
while (map.bake.world !== "9|1" && frames++ < 99) { clock += 16; assert.equal(draw(radius *= 1.01), "first squares"); }
assert.ok(frames < 9); assert.equal(map.bake.faceSize, 512); assert.equal(draw(radius), ""); cameraZoom = null;
// Where many are known the canvas is no quicker: the ground is painted at once.
clock += 9000; state = {...state, seed: 10, map: {tiles: Array(PLANET_SOFT_FEW).fill({pos: [0, 0]})}}; assert.equal(draw(400), ""); assert.equal(map.bake.world, "10|1");
""")

    def test_another_view_keeps_the_pictures_of_the_marks(self):
        marks = between(APP, "function planetGpuMapMarks(gl, map, frame)", "\n}\n")
        about = marks[marks.index("const about ="):marks.index("let signature =")]
        # What the sheet is made for does not name the viewer; the list of the marks does.
        self.assertIn('shouldDrawResourceBadges()].join("|"), seenBy = `${about}|${frame.spectator}|${state.view_player ?? ""}`;', about)
        self.assertEqual(marks.count("keys.about !== seenBy"), 1)
        self.assertIn("about:seenBy,", marks)
        # The first marks of a view whose ground is on its way come with it.
        self.assertIn(": map.ahead || moving) {", marks)

    # A globe of 900 tiles, and a painter that keeps what each was last painted from.
    WAITING = """
let clock = 0, gpuNeedsSettledPaint = false, cameraZoom = null, cameraFlight = null, touchGesture = null, cx = {};
const performance = {now: () => clock}, setTimeout = () => 1, clearTimeout = () => {};
const MAPW = 1000, MAPH = 700, DPR = 1, PLANET_STRATEGIC_DETAIL_SCALE = .3, SKY_MARKERS = 10,
      PLANET_GPU_MAP_SETTLE_MS = 600, PLANET_GPU_MAP_REBAKE_DRIFT = .02, PLANET_GPU_MAP_MOVING_DRIFT = .25,
      PLANET_GPU_MAP_MOVING_REBAKE_MS = 300, PLANET_GPU_MAP_FACE_QUALITY = 1.2, PLANET_GPU_CLOSE_PITCH = 504, PLANET_GPU_CLOSE_SLOT = 512;
const PLANET_GPU_MAP_STATS = {faceBakes: 0, fullBakes: 0, bakeMs: 0, lineMs: 0};
const planetGpuMapFaceSize = radius => radius < 220 ? 256 : radius < 450 ? 512 : 1024;
const planetGpuMapTexture = () => 1;
const gl = {bindTexture() {}, pixelStorei() {}, texImage2D() {}, texSubImage2D() {}, deleteTexture() {}, generateMipmap() {}};
const context = {setTransform() {}, clearRect() {}, save() {}, restore() {}, beginPath() {}, rect() {}, clip() {}};
const N = 900, places = Array.from({length: N}, (_, i) => {
  const z = 1 - (2 * i + 1) / N, r = Math.sqrt(1 - z * z), a = i * 2.399963229728653;
  return [r * Math.cos(a), r * Math.sin(a), z];
});
const map = {maxCube: 2048, maxClose: 0, lines: 1, faceCanvas: {width: 1, height: 1}, patchCanvas: {width: 1, height: 1},
  faceContext: context, patchContext: context, cells: places.map(center => ({nbrs: [], center})),
  cellIndex: new Map(places.map((_, i) => [i + ",0", i]))};
const planetGpuMapFaceGeometry = (m, bake, face) => {
  const byIndex = new Map(), R = bake.radius;
  places.forEach((p, i) => {
    const [major, x, y] = planetGpuMapFaceCoords(face, ...p); if (major <= 0) return;
    const u = Math.atan2(x, major) * R, v = Math.atan2(y, major) * R, half = Math.PI / 4 * R;
    if (Math.abs(u) <= half && Math.abs(v) <= half) byIndex.set(i, {index: i, box: [u - 3, v - 3, u + 3, v + 3]});
  });
  return {byIndex, reach: 1};
};
const planetGpuMapFaceEntries = (m, geometry, box) => [...geometry.byIndex.values()].filter(({box: b}) =>
  !box || (b[2] >= box[0] && b[0] <= box[2] && b[3] >= box[1] && b[1] <= box[3]));
const ground = new Map(); let paintings = 0;
function planetGpuMapPaintGround(entries) { paintings++; for (const {index} of entries) ground.set(index, state.map.tiles[index].owner); }
const tiles = () => places.map((_, i) => ({pos: [i, 0], owner: null}));
const change = (...indices) => {
  const next = state.map.tiles.slice();
  for (const i of indices) next[i] = {...next[i], owner: state.turn + 1};
  state = {...state, turn: state.turn + 1, map: {tiles: next}}; TMAP = new Map(next.map(t => [key(t.pos), t]));
};
state = {seed: 7, turn: 1, map: {tiles: tiles()}}; TMAP = new Map(state.map.tiles.map(t => [key(t.pos), t]));
const look = (degrees, radius = 300) => {
  const a = degrees * Math.PI / 180, out = [Math.cos(a), Math.sin(a), 0];
  const answer = planetGpuMapBakeLines(gl, map, {radius, scale: radius / 500, spectator: true, centerX: 500, centerY: 350,
    basis: {out, right: [-out[1], out[0], 0], up: [0, 0, 1]}});
  assert.equal(answer, "");
  return out;
};
const facing = (i, out) => places[i][0] * out[0] + places[i][1] * out[1] + places[i][2] * out[2];
// Every tile on this side of the globe is painted as it is now.
const trueToView = (out, why) => places.forEach((_, i) => {
  if (facing(i, out) > -.06) assert.equal(ground.get(i), state.map.tiles[i].owner, `${why}: tile ${i}`);
});
const nearest = degrees => { const a = degrees * Math.PI / 180, to = [Math.cos(a), Math.sin(a), 0];
  return places.reduce((best, _, i) => facing(i, to) > facing(best, to) ? i : best, 0); };
"""

    def test_ground_past_the_horizon_waits_until_the_globe_brings_it_round(self):
        self.check_js(self.WAITING + """
look(0); assert.equal(ground.size, N);
// Three turns change the far side: nothing is painted, however long it is looked at.
const far = nearest(180); paintings = 0;
for (let turn = 0; turn < 3; turn++) { change(far); trueToView(look(0), "far"); }
look(0); assert.equal(paintings, 0); assert.equal(ground.get(far), null); assert.deepEqual([...map.bake.owed], [far]);
// A change in view is painted at once, and does not take the far one with it.
const near = nearest(10); change(near); trueToView(look(0), "near");
assert.ok(paintings > 0); assert.ok(map.bake.owed.has(far));
// The globe turns: it is painted once, before it shows, with no turn played.
paintings = 0; let at = null;
for (let degrees = 0; degrees <= 180; degrees += 2) {
  const out = look(degrees); trueToView(out, `turned ${degrees}`);
  if (at === null && paintings) at = facing(far, out);
}
assert.equal(paintings, 1); assert.ok(at < -.1, `painted at ${at}`); assert.equal(map.bake.owed.size, 0);

// Any turns and any turning of the globe, a slow one or a flick: what shows is true.
let seed = 11; const random = () => (seed = seed * 16807 % 2147483647) / 2147483647;
for (let step = 0, degrees = 180; step < 400; step++) {
  if (random() < .7) change(...Array.from({length: 1 + Math.floor(random() * 12)}, () => Math.floor(random() * N)));
  degrees += random() < .1 ? random() * 360 : random() * 12;
  trueToView(look(degrees), `step ${step}`);
}
// Another world owes nothing of this one's.
change(nearest(0)); state = {...state, seed: 8}; look(180); assert.equal(map.bake.owed, undefined);
""")

    def test_zoomed_in_only_the_squares_on_the_stage_are_kept_and_the_shader_finds_them(self):
        look = between(PALETTE, "vec4 closeInk(vec3 n) {", "float texels = ")
        faces = re.sub(r"vec3\(([^()]*)\)", r"[\1]", look[look.index("  if (a.x"):])
        self.check_js(between(PALETTE, "const PLANET_GPU_CLOSE_SLOT =", "const PLANET_GPU_MAP_GROUND_FS") + """
let clock = 0, asked = null, gpuNeedsSettledPaint = false, cameraZoom = null, cameraFlight = null, touchGesture = null, cx = {}, lean = false;
const performance = {now: () => clock}, setTimeout = (later, ms) => { asked = {later, ms}; return 1; }, clearTimeout = () => { asked = null; };
let MAPW = 1500, MAPH = 800, DPR = 1.25; const PLANET_STRATEGIC_DETAIL_SCALE = .3, SKY_MARKERS = 10, PLANET_GPU_MAP_SETTLE_MS = 600, PLANET_GPU_MAP_REBAKE_DRIFT = .02,
      PLANET_GPU_MAP_MOVING_DRIFT = .25, PLANET_GPU_MAP_MOVING_REBAKE_MS = 300, PLANET_GPU_MAP_FACE_QUALITY = 1.2, leanEffects = () => lean;
const main = cx, PLANET_GPU_MAP_STATS = {faceBakes: 0, fullBakes: 0, bakeMs: 0, lineMs: 0};
const planetGpuMapFaceSize = radius => 2 ** Math.ceil(Math.log2(radius * 2.36));
// What a texel of each texture was last painted from: the face, and where on it.
const live = new Map(); let made = 0, bound = null, mips = 0, skip = {}, uploads = [];
const texture = () => { live.set(++made, new Map()); return made; }, planetGpuMapTexture = () => bound = texture();
const gl = {TEXTURE_2D: 1, TEXTURE_CUBE_MAP: 2, TEXTURE_CUBE_MAP_POSITIVE_X: 10, UNPACK_SKIP_PIXELS: 20, UNPACK_SKIP_ROWS: 21,
  createTexture: texture, bindTexture(target, t) { assert.ok(live.has(t)); bound = t; }, deleteTexture(t) { assert.ok(live.delete(t)); }, texParameteri() {},
  texStorage2D(target, levels, format, w, h) { live.get(bound).size2 = [w, h]; }, texImage2D() {}, generateMipmap() { mips++; }, pixelStorei(name, value) { skip[name] = value; },
  texSubImage2D(target, level, x, y, w, h, f, t, source) {
    if (source instanceof Uint8Array) { live.get(bound).table = source.slice(); return; }
    const patch = transforms.find(one => one.x === skip[20] && one.y === skip[21]); uploads.push({texture: bound, target, x, y, w, h, ...patch});
    if (target === 1) { const [W, H] = live.get(bound).size2; assert.ok(x >= 0 && y >= 0 && x + w <= W && y + h <= H, "past the sheet"); live.get(bound).set([x >> 9, y >> 9].join(), {face: patch.face, x0: patch.x0 - (x & 511), y0: patch.y0 - (y & 511)}); }
  }};
let box = null, transforms = [], face0 = 0, cost = 0;
const context = {setTransform(a, b, c, d, e, f) { if (a !== 1) { const size = a * Math.PI * painter.radius / 2; transforms.push({face: face0, x: box[0], y: box[1], x0: Math.round(size / 2 + box[0] - e), y0: Math.round(size / 2 + box[1] - f)}); } },
  clearRect() { transforms = []; }, save() {}, restore() {}, beginPath() {}, rect(...r) { box = r; }, clip() {}};
let painter = null;
const map = {maxCube: 2048, maxClose: 8192, planet: {}, faceCanvas: {width: 1, height: 1}, patchCanvas: {width: 1, height: 1}, faceContext: context, patchContext: context, cells: [{nbrs: []}, {nbrs: []}], cellIndex: new Map([["0,0", 0], ["9,9", 1]])};
map.lines = texture();
let tileBox = null, farBox = null;
const planetGpuMapFaceGeometry = (m, bake, face) => { painter = bake; return {face, reach: 18, byIndex: new Map(face === 0 ? [[0, {box: tileBox}], [1, {box: farBox}]].filter(([, {box}]) => box) : [])}; };
const planetGpuMapFaceEntries = (m, geometry) => { face0 = geometry.face; return []; };
function planetGpuMapPaintGround() { assert.equal(cx, context); clock += cost; }
const frameAt = (radius, lon = .3, lat = .4) => { const out = [Math.cos(lat) * Math.cos(lon), Math.cos(lat) * Math.sin(lon), Math.sin(lat)], right = [-Math.sin(lon), Math.cos(lon), 0];
  return {radius, scale: radius / 900, spectator: true, centerX: MAPW / 2, centerY: MAPH / 2, basis: {out, right, up: [-Math.sin(lat) * Math.cos(lon), -Math.sin(lat) * Math.sin(lon), Math.cos(lat)]}}; };
const draw = frame => { gpuNeedsSettledPaint = false; uploads = []; const answer = planetGpuMapBakeLines(gl, map, frame); assert.equal(cx, main); return answer; };
// The shader's own choice of face, in its own words.
const chosen = n => { const a = {x: Math.abs(n.x), y: Math.abs(n.y), z: Math.abs(n.z)}; let face, m; """ + faces + """ return [face, m]; };
// Every point of the stage finds its square, and its square holds that point.
function whole(frame) {
  const {close} = map, {basis} = frame, table = live.get(close.where).table, sheet = live.get(close.ink); let asked = 0;
  for (let px = 0; px <= MAPW; px += 23) for (let py = 0; py <= MAPH; py += 19) {
    const u = (px - frame.centerX) / frame.radius, v = (frame.centerY - py) / frame.radius, w2 = 1 - u * u - v * v; if (w2 < 0) continue;
    const p = [0, 1, 2].map(i => basis.right[i] * u + basis.up[i] * v + basis.out[i] * Math.sqrt(w2)), [face, m] = chosen({x: p[0], y: p[1], z: p[2]});
    planetGpuMapFaceCoords(face, ...p).forEach((value, i) => assert.ok(Math.abs(value - m[i]) < 1e-12)); assert.ok(m[0] >= Math.max(...p.map(Math.abs)) - 1e-12);
    const at = [m[1], m[2]].map(value => (Math.atan(value / m[0]) * 2 / Math.PI + .5) * close.side), square = at.map(value => Math.min(close.side - 1, Math.floor(value)));
    const entry = ((square[1] * close.side * 6) + face * close.side + square[0]) * 4; assert.equal(table[entry + 3], 255, "a hole in the ground");
    const held = sheet.get([table[entry], table[entry + 1]].join()); assert.equal(held.face, face);
    // The texel the shader reads was painted from this very point of the face.
    [0, 1].forEach(i => assert.equal(held[i ? "y0" : "x0"] + PLANET_GPU_CLOSE_GUTTER + (at[i] - square[i]) * PLANET_GPU_CLOSE_PITCH, square[i] * PLANET_GPU_CLOSE_PITCH + (at[i] - square[i]) * PLANET_GPU_CLOSE_PITCH));
    asked++;
  }
  assert.ok(asked > 1000);
}
state = {seed: 7, turn: 1, map: {tiles: [{pos: [0, 0]}]}}; TMAP = new Map();
const CLOSE = 1100;

// A world opened zoomed in: every square on the stage at once, no faces, nothing left to the canvas.
assert.equal(draw(frameAt(CLOSE)), ""); assert.equal(map.closeOn, true); assert.equal(map.bake, undefined); whole(frameAt(CLOSE));
assert.ok(uploads.length < 40 && uploads.every(one => one.w === 512 && one.h === 512)); const slots = map.close.columns * map.close.rows; assert.ok(slots >= uploads.length && slots <= 64);
while (uploads.length) draw(frameAt(CLOSE));                                                   // then those about to come round, one a frame
assert.equal(draw(frameAt(CLOSE)), ""); assert.deepEqual(uploads, []);

// The globe turns right round: the squares that come take the places of those that went.
const sheet = map.close.ink, textures = live.size;
for (let lon = .3; lon < 6.6; lon += .03) { const frame = frameAt(CLOSE, lon, .4 * Math.cos(lon)); assert.equal(draw(frame), ""); assert.ok(map.close.places.size <= slots); if (Math.round(lon * 100) % 5 === 0) whole(frame); }
assert.equal(map.close.ink, sheet); assert.equal(live.size, textures);

// A turn paints the changed tile's own patch, in every square its ink reaches, and nothing else.
// Here it stands where four squares meet, so each has its own copy of it.
const home = frameAt(CLOSE, 0, 0), corner = (2 * PLANET_GPU_CLOSE_PITCH - map.close.faceSize / 2) * Math.PI * CLOSE / 2 / map.close.faceSize; tileBox = [corner - 9, corner - 9, corner + 9, corner + 9];
draw(home); while (uploads.length) draw(home);
state = {...state, turn: 2, map: {tiles: [{pos: [0, 0], owner: 3}]}}; draw(home);
assert.equal(uploads.length, 4); assert.ok(uploads.every(one => one.w < 60 && one.h < 60 && one.face === 0)); mips = 0;
state = {...state, turn: 3}; draw(home); assert.deepEqual(uploads, []); assert.equal(mips, 0, "a turn that changes nothing costs nothing");
// Two tiles at opposite corners of one square are two small patches, not the square between them; side by side they are one.
{ const at = (a, b) => { const k = Math.PI * CLOSE / 2 / map.close.faceSize, x = (PLANET_GPU_CLOSE_PITCH + a - map.close.faceSize / 2) * k, y = (PLANET_GPU_CLOSE_PITCH + b - map.close.faceSize / 2) * k; return [x - 9, y - 9, x + 9, y + 9]; };
  const kept = tileBox, turn = owner => { state = {...state, map: {tiles: [{pos: [0, 0], owner}, {pos: [9, 9], owner}]}}; draw(home); };
  tileBox = at(90, 90); farBox = at(410, 400); turn(5); assert.equal(uploads.length, 2); assert.ok(uploads.every(one => one.w < 60 && one.h < 60)); const [one, two] = uploads; assert.ok(Math.abs(one.x0 - two.x0) > 300 && Math.abs(one.y0 - two.y0) > 300);
  farBox = at(110, 90); turn(6); assert.equal(uploads.length, 1); assert.ok(uploads[0].w > one.w + 15 && uploads[0].w < one.w + 25 && uploads[0].h < 60, [one.w, uploads[0].w, uploads[0].h].join());
  tileBox = kept; farBox = null; turn(3); whole(home); }
// A square that is kept but has left the stage is let go when its tile changes, and painted afresh when it comes round.
const its = planetGpuMapSquares(map.close.side * 512).filter(one => one.face === 0 && (one.a === 1 || one.a === 2) && (one.b === 1 || one.b === 2)); let lon = 0, hidden = [];
while (lon < 3 && !hidden.length) { lon += .02; draw(frameAt(CLOSE, lon, 0)); hidden = its.filter(one => map.close.places.has(one) && !planetGpuCloseShows(one, frameAt(CLOSE, lon, 0))); }
assert.ok(hidden.length); state = {...state, turn: 4, map: {tiles: [{pos: [0, 0], owner: 4}]}}; draw(frameAt(CLOSE, lon, 0)); assert.ok(hidden.every(one => !map.close.places.has(one) || uploads.some(u => u.w === 512 && u.face === 0)));
draw(home); assert.ok(uploads.filter(one => one.w === 512 && one.face === 0).length >= hidden.length); whole(home);

// A zoom: what there is serves, stretched, and the sharp one is made beside it a few squares a frame.
const before = map.close; cameraZoom = {}; clock += 1000; assert.equal(draw(frameAt(1500)), ""); assert.equal(map.close, before); assert.equal(map.closeAhead ?? null, null); assert.equal(asked.ms, 620);
cameraZoom = null; clock += 1000; cost = 5; let frames = 0;
do { assert.equal(draw(frameAt(1500)), ""); assert.equal(map.closeOn, true); assert.ok(map.close !== before || uploads.length <= 2); frames++; } while (map.close === before && frames < 99);
assert.ok(frames > 5 && frames < 40); assert.equal(map.closeAhead, null); assert.equal(live.has(before.ink), false); assert.equal(map.close.radius, 1500); whole(frameAt(1500));
// However near the camera comes, the sheet is no larger.
for (const radius of [2200, 3600]) { clock += 1000; for (let i = 0; i < 60 && map.close.radius !== radius; i++) draw(frameAt(radius)); cost = 0; draw(frameAt(radius)); whole(frameAt(radius)); assert.ok(map.close.columns * map.close.rows <= slots); }

// In one long gesture, in and out and in: not one frame is left to the canvas, and no picture is made for every step of the way.
cost = 1; cameraZoom = {}; const bakesBefore = PLANET_GPU_MAP_STATS.fullBakes, steps = [];
for (let r = 1000; r < 9000; r *= 1.04) steps.push(r); for (let r = 9000; r > 1000; r /= 1.06) steps.push(r); for (let r = 1000; r < 5000; r *= 1.1) steps.push(r);
for (const r of steps) { clock += 16; assert.equal(draw(frameAt(r)), "", `inked by the canvas at ${r}`); assert.ok(live.size <= 5); }
assert.ok(PLANET_GPU_MAP_STATS.fullBakes - bakesBefore < 14);
// Drawing back alone: each sheet made on the way is for a wider view than the one that asked for it.
cameraZoom = null; clock += 1000; for (let i = 0; i < 60 && map.close.radius !== 9000; i++) draw(frameAt(9000)); cameraZoom = {}; let before2 = PLANET_GPU_MAP_STATS.fullBakes; map.bake = null;
for (let r = 9000; r > 1000; r /= 1.03) { clock += 16; assert.equal(draw(frameAt(r)), ""); } const sheets = PLANET_GPU_MAP_STATS.fullBakes - before2; assert.ok(sheets > 0 && sheets <= 3, `${sheets} sheets to draw back once`);
// One gesture from the whole globe to a single city: the faces, stretched, then the squares.
cameraZoom = null; clock += 9000; draw(frameAt(400)); clock += 9000; draw(frameAt(400)); assert.equal(map.close, null); assert.ok(map.bake); cameraZoom = {};
for (let r = 400; r < 6000; r *= 1.2) { clock += 16; assert.equal(draw(frameAt(r)), "", `inked by the canvas at ${r}`); } assert.equal(map.closeOn, true);
cameraZoom = null; clock += 1000; for (let i = 0; i < 60 && map.close.radius !== 5000; i++) draw(frameAt(5000)); whole(frameAt(5000)); cost = 0;

// Out again: the faces serve, and eight seconds later the squares' memory goes back.
clock += 1000; draw(frameAt(500)); assert.equal(map.closeOn, false); assert.ok(map.close); clock += 9000; draw(frameAt(500)); assert.equal(map.close, null); assert.equal(live.size, 1);
// From there in, the faces serve until the squares are there.
clock += 1000; cost = 9; assert.equal(draw(frameAt(CLOSE)), ""); assert.equal(map.closeOn, false); for (let i = 0; i < 40 && !map.closeOn; i++) assert.equal(draw(frameAt(CLOSE)), ""); assert.equal(map.closeOn, true); whole(frameAt(CLOSE));
// A lean page goes over sooner: it is the one short of memory.
lean = true; for (let i = 0; i < 40 && map.close?.radius !== 600; i++) { clock += 1000; draw(frameAt(600)); } assert.equal(map.closeOn, true); whole(frameAt(600)); lean = false;
// A screen of many more pixels gets coarser squares, not a sheet without end.
[MAPW, MAPH, DPR] = [2560, 1300, 2]; for (const [thin, most] of [[false, 96], [true, 48]]) { lean = thin; state = {...state, seed: state.seed + 10}; map.bake = null; clock += 1000; assert.equal(draw(frameAt(CLOSE)), ""); assert.equal(map.closeOn, true);
  const shown = planetGpuMapSquares(map.close.side * 512).filter(one => planetGpuCloseShows(one, frameAt(CLOSE))).length; assert.ok(shown <= most && shown > most / 3 && map.close.side < planetGpuCloseSide(CLOSE)); assert.ok(map.close.columns * map.close.rows < most * 1.6); whole(frameAt(CLOSE)); }
lean = false; [MAPW, MAPH, DPR] = [1500, 800, 1.25];
// Another world is not shown on this one's ground, and a sheet the browser cannot give leaves the tiles to the canvas.
state = {...state, seed: 8}; clock += 1000; map.bake = null; map.maxClose = 256; assert.equal(draw(frameAt(CLOSE)), "zoomed past the bake"); assert.equal(map.closeOn, false); assert.equal(map.close, null);

// "Watch as", zoomed in: the other view's faces stand in, stretched, while its squares are painted a few a frame,
// though the camera is still gliding; they are all there for the next turn's frame.
let viewChanging = false; cameraZoom = null; clock += 9000; cost = 0; map.maxClose = 8192; map.close = map.closeAhead = null; map.bake = null; map.lines = texture(); state = {...state, seed: 12, view_player: null};
const watch = (player, frame) => { viewChanging = true; state = {...state, view_player: player, map: {tiles: [{pos: [0, 0], owner: player}]}}; const answer = draw(frame); viewChanging = false; return answer; };
draw(frameAt(600)); assert.equal(map.closeOn, false); cost = 10;
assert.equal(watch(1, frameAt(CLOSE)), ""); assert.equal(map.closeOn, false); assert.ok(uploads.length === 3 && uploads.every(one => one.texture === map.closeAhead.ink)); assert.ok(gpuNeedsSettledPaint);
cameraFlight = {}; let pictures = 1; for (; map.closeAhead && pictures < 40; pictures++) assert.equal(draw(frameAt(CLOSE)), "");
assert.ok(pictures > 2 && pictures < 12, pictures); assert.equal(map.closeOn, true); assert.equal(map.close.ground, "12|1.25|true|1"); whole(frameAt(CLOSE)); cameraFlight = null; clock += 1000;
draw(frameAt(600)); assert.equal(map.bake.ground, "12|1.25|true|1");
assert.equal(watch(2, frameAt(CLOSE)), ""); assert.ok(map.closeAhead); state = {...state, turn: state.turn + 1}; assert.equal(draw(frameAt(CLOSE)), ""); assert.equal(map.closeOn, true); assert.equal(map.closeAhead, null); whole(frameAt(CLOSE));
// Between two people at one screen every square is painted at once.
clock += 9000; draw(frameAt(600)); state = {...state, view_player: 3}; assert.equal(draw(frameAt(CLOSE)), ""); assert.equal(map.closeOn, true); assert.equal(map.close.ground, "12|1.25|true|3"); whole(frameAt(CLOSE));
""")

    def test_both_stages_of_every_program_give_a_shared_uniform_one_precision(self):
        # The rule of the language that kept the lean globe's overlay from ever
        # linking: the stand-in for WebGL below links whatever it is given.
        source = "".join((ASSETS / name).read_text(encoding="utf-8") for name in ("app_palette.js", "app.js", "app_setup.js"))
        shaders = dict(re.findall(r"const (\w+_[VF]S) = `(.*?)`", source, re.S))
        kind = lambda type_: "int" if re.match(r"u?int|[iu]vec", type_) else "float"

        def precisions(text, defaults):
            defaults = {**defaults, **{type_: how for how, type_ in re.findall(r"precision (\w+) (float|int);", text)}}
            return {name: how or defaults[kind(type_)] for how, type_, name in
                    re.findall(r"uniform (?:(highp|mediump|lowp) )?(\w+) (\w+)", text) if "sampler" not in type_}

        pairs = [name[:-3] for name in shaders if name.endswith("_VS") and name[:-3] + "_FS" in shaders]
        self.assertGreaterEqual(len(pairs), 5)
        shared = 0
        for name in pairs:
            vertex = precisions(shaders[name + "_VS"], {"float": "highp", "int": "highp"})
            fragment = precisions(shaders[name + "_FS"], {"float": None, "int": "mediump"})
            for uniform in vertex.keys() & fragment.keys():
                shared += 1
                self.assertEqual(vertex[uniform], fragment[uniform], f"{name}: {uniform}")
        self.assertGreaterEqual(shared, 2)

    def test_webgl_globe_overlay_batching_and_incremental_sheet_sync(self):
        setup = (ASSETS / "app_setup.js").read_text(encoding="utf-8")
        overlay_src = between(
            (ASSETS / "app_palette.js").read_text(encoding="utf-8"),
            "// The overlay's three programs:",
            "// The early surface: null where",
        ) + between(
            setup,
            "// ---- WebGL 2 batched globe overlays on lean pages",
            "// ---- A page that cannot hold its frame rate",
        )
        self.check_js(between(setup, "const ROUTE_INK =", "function flatRouteScale(") + overlay_src + """
let fine = 1, sel = null, mapSearchQuery = "", mapSearchCivId = null, sitePick = null, mapLens = null, lensWrites = false;
const HEALTH_FIGURE_MIN_DEVICE_PX = 6, unitFlagFineness = () => fine;
const planetLensWrites = () => lensWrites;
const unitIntelLayers = () => [];
const routePreviewNow = () => null;
const anim = { blasts: [] };
state = { arena_flags: [] };
const MAPW = 1000, MAPH = 700, DPR = 1.25, PICTURE_SHEET_DIRTY = 32;
let khrDone = false, linkChecks = 0, depthMaskCalls = 0, caughtUp = false, fences = 0;
const draws = [], uploads = [], pixelStores = [], sent = [];
const scratchCanvases = [];
const document = {
  createElement(tag) {
    const c = { width: 0, height: 0, draws: [],
      getContext() { return { clearRect() {}, drawImage(...a) { c.draws.push(a); } }; } };
    scratchCanvases.push(c);
    return c;
  }
};
const gl = {
  VERTEX_SHADER: 1, FRAGMENT_SHADER: 2, LINK_STATUS: 3, ARRAY_BUFFER: 4, STATIC_DRAW: 5,
  STREAM_DRAW: 6, FLOAT: 7, TEXTURE_2D: 8, TEXTURE0: 9, RGBA: 10, UNSIGNED_BYTE: 11,
  LINEAR: 12, CLAMP_TO_EDGE: 13, TEXTURE_MIN_FILTER: 14, TEXTURE_MAG_FILTER: 15,
  TEXTURE_WRAP_S: 16, TEXTURE_WRAP_T: 17, SCISSOR_TEST: 18, DEPTH_TEST: 19, BLEND: 20,
  ONE: 21, ONE_MINUS_SRC_ALPHA: 22, TRIANGLE_STRIP: 23,
  UNPACK_PREMULTIPLY_ALPHA_WEBGL: 24, UNPACK_FLIP_Y_WEBGL: 25,
  UNPACK_SKIP_PIXELS: 26, UNPACK_SKIP_ROWS: 27,
  getExtension(name) { return name === "KHR_parallel_shader_compile" ? { COMPLETION_STATUS_KHR: 99 } : null; },
  createShader() { return {}; }, shaderSource() {}, compileShader() {}, deleteShader() {},
  createProgram() { return {}; }, attachShader() {}, linkProgram() {}, deleteProgram() {},
  getProgramParameter(p, pname) {
    if (pname === 99) return khrDone;
    if (pname === 3) { linkChecks++; return true; }
    return true;
  },
  getUniformLocation(p, name) { return name; },
  createBuffer() { return {}; }, bindBuffer() {}, bufferData(t, data) { sent.push(Array.from(data)); },
  createVertexArray() { return {}; }, bindVertexArray() {},
  enableVertexAttribArray() {}, vertexAttribPointer() {}, vertexAttribDivisor() {},
  createTexture() { return { id: uploads.length + 1 }; }, bindTexture() {}, texParameteri() {},
  activeTexture() {}, useProgram() {}, viewport() {},
  disable() {}, enable() {}, blendFuncSeparate() {},
  depthMask() { depthMaskCalls++; },
  uniform1f() {}, uniform1i() {}, uniform2f() {}, uniform4f() {},
  pixelStorei(p, v) { pixelStores.push([p, v]); },
  texImage2D(t, l, ifmt, a, b, c) {
    if (arguments.length === 9) uploads.push(["seed", a, b]);
    else uploads.push(["full", c.width, c.height]);
  },
  texSubImage2D(t, l, x, y, fmt, type, src) { uploads.push(["sub", x, y, src.width, src.height]); },
  drawArraysInstanced(mode, first, count, instances) { draws.push(["inst", count, instances]); },
  drawArrays(mode, first, count) { draws.push(["arr", count]); },
  SYNC_STATUS: 31, SIGNALED: 32, SYNC_GPU_COMMANDS_COMPLETE: 33, flush() {},
  fenceSync() { return { fence: ++fences }; }, deleteSync() { fences--; },
  getSyncParameter(fence, pname) { assert.equal(pname, 31); return caughtUp ? 32 : 0; },
};
const gpu = { gl, lost: false, width: 1250, height: 875 };

// 1. Async KHR_parallel_shader_compile: frame 1 links without blocking, frame 2 waits while incomplete.
assert.equal(planetGpuOverlayBegin(gpu), false);
assert.equal(linkChecks, 0);
assert.equal(planetGpuOverlayBegin(gpu), false);
assert.equal(linkChecks, 0);

// 2. Programs linked: 1x1 seed textures created, batch all 5 overlay layers into 4 draw calls.
khrDone = true;
// Under a lens that writes on the page's canvas, the units have to be on it too.
mapLens = "loyalty"; lensWrites = true; assert.equal(planetGpuOverlayBegin(gpu), false);
mapLens = null; lensWrites = false;
// Each program draws once first, one a frame at most and none before the graphics process is done with the last.
for (let i = 0; i < 4; i++) assert.equal(planetGpuOverlayBegin(gpu), false);
assert.deepEqual(draws, [["inst", 4, 1]]);
caughtUp = true;
assert.equal(planetGpuOverlayBegin(gpu), false); assert.deepEqual(draws, [["inst", 4, 1], ["inst", 4, 1]]);
assert.equal(planetGpuOverlayBegin(gpu), false); assert.deepEqual(draws.splice(0), [["inst", 4, 1], ["inst", 4, 1], ["arr", 4]]);
mapLens = "political"; assert.equal(planetGpuOverlayBegin(gpu), true); mapLens = null;
assert.equal(planetGpuOverlayBegin(gpu), true);
assert.equal(linkChecks, 3); assert.equal(fences, 0); assert.deepEqual(draws, []);
assert.deepEqual(uploads.splice(0), [["seed", 1, 1], ["seed", 1, 1], ["seed", 1, 1], ["seed", 1, 1]]);

const citySheet = { canvas: { width: 512, height: 512 }, side: 512, wiped: 0, serial: 1, dirty: [{ x: 0, y: 0, w: 48, h: 48 }] };
const unitSheet = { canvas: { width: 512, height: 512 }, side: 512, wiped: 0, serial: 1, dirty: [{ x: 0, y: 0, w: 32, h: 32 }] };
assert.equal(planetGpuOverlayQueueCityBadge(citySheet, { x: 0, y: 0, side: 48 }, 100, 100, 24, 24, 1), true);
assert.equal(planetGpuOverlayQueueCityBadge(citySheet, { x: 0, y: 0, side: 48 }, 200, 120, 16, 16, 0.78), true);
planetGpuOverlayQueueTail([10, 20, 30, 40, 30, 40, 50, 60], "#ffffff", "#ff0000", 0.5, [false, true], [0, .5, .5, 1]);
assert.equal(planetGpuOverlayQueueUnitFlag(unitSheet, { x: 0, y: 0, side: 32 }, 150, 150, 20, 20), true);
assert.equal(planetGpuOverlayQueueUnitFlag(unitSheet, { x: 0, y: 0, side: 32 }, 180, 150, 20, 20), true);
// Pause for a unit on a natural wonder, or cut by the canvas: must decline while paused, resume after.
planetGpuOverlayPause(true);
assert.equal(planetGpuOverlayActive(), false);
assert.equal(planetGpuOverlayQueueUnitFlag(unitSheet, { x: 0, y: 0, side: 32 }, 190, 150, 20, 20), false);
planetGpuOverlayPause(false);
assert.equal(planetGpuOverlayQueueUnitFlag(unitSheet, { x: 0, y: 0, side: 32 }, 210, 150, 20, 20), true);
// 1 normal HP bar (2 rects) + 1 low-HP pulsing bar (2 rects + its outline) = 5 solid rects.
planetGpuOverlayQueueHealth(150, 160, 16, 3, 1, 0.65, "#4fd45c", 0);
planetGpuOverlayQueueHealth(180, 160, 16, 3, 1, 0.05, "#f04f3f", 0.5);
assert.equal(planetGpuOverlayQueueRim(500, 350, 280), true);

sent.length = 0;
planetGpuOverlayFlush();
assert.equal(depthMaskCalls, 0);
// A step that goes on from the one before it says so, and does not ink their shared end twice.
const near = (got, want) => assert.ok(got.length === want.length && got.every((v, i) => Math.abs(v - want[i]) < 1e-6), `${got}`);
near(sent[1].filter((_, i) => i % 11 === 8), [3.4, -3.4, 2, -2]);
// It is as full at its two ends as the canvas's gradient makes it, "66" and "e6".
const ends = sent[1].filter((_, i) => i % 11 > 8);
for (const [pass, alpha] of [.5, .625].entries()) {
  const full = sent[1][pass * 22 + 7];
  [0x66, (0x66 + 0xe6) / 2, (0x66 + 0xe6) / 2, 0xe6].forEach((want, i) =>
    assert.ok(Math.abs(full * ends[pass * 4 + i] - alpha * want / 255) < 1e-6));
}
// Flags and bars go in the order they were painted: textured (0) flags, then solid (-1) bars.
assert.deepEqual(sent[2].filter((_, i) => i % 12 === 6).map(u => u < 0 ? "bar" : "flag"),
  ["flag", "flag", "flag", "bar", "bar", "bar", "bar", "bar"]);
// Each with the painter's round corners, or as round as so short a bar can be, and the last a line alone.
near(sent[2].filter((_, i) => i >= 36 && (i % 12 === 4 || i % 12 === 5)), [1.65, 0, 1.35, 0, 1.65, 0, .4, 0, 2.15, 1]);
assert.deepEqual(draws.splice(0), [
  ["inst", 4, 2], // 2 city badges
  ["inst", 4, 4], // 2 tail segs x (trim + fill)
  ["inst", 4, 8], // 3 unit flags and 5 health bar rects, in one ordered batch
  ["arr", 4],     // 1 atmosphere rim quad
]);
assert.deepEqual(uploads.splice(0), [["full", 512, 512], ["full", 512, 512]]);
assert.equal(citySheet.dirty.length, 0);
assert.equal(unitSheet.dirty.length, 0);
assert.ok(!pixelStores.some(([p]) => p === gl.UNPACK_SKIP_PIXELS || p === gl.UNPACK_SKIP_ROWS));

// 3. Steady spinning frame: zero texture uploads!
assert.equal(planetGpuOverlayBegin(gpu), true);
assert.equal(planetGpuOverlayQueueCityBadge(citySheet, { x: 0, y: 0, side: 48 }, 105, 100, 24, 24, 1), true);
assert.equal(planetGpuOverlayQueueUnitFlag(unitSheet, { x: 0, y: 0, side: 32 }, 155, 150, 20, 20), true);
planetGpuOverlayFlush();
assert.deepEqual(uploads.splice(0), []);
assert.deepEqual(draws.splice(0), [["inst", 4, 1], ["inst", 4, 1]]);

// 4. One new unit flag painted on next turn -> single 32x32 dirty-rect texSubImage2D, scratch shrinks to 1x1.
unitSheet.serial++;
unitSheet.dirty.push({ x: 32, y: 0, w: 32, h: 32 });
assert.equal(planetGpuOverlayBegin(gpu), true);
assert.equal(planetGpuOverlayQueueUnitFlag(unitSheet, { x: 32, y: 0, side: 32 }, 220, 150, 20, 20), true);
planetGpuOverlayFlush();
assert.deepEqual(uploads.splice(0), [["sub", 32, 0, 32, 32]]);
assert.equal(scratchCanvases[0].width, 1);
assert.equal(scratchCanvases[0].height, 1);

// 5. A square that brings its pixels is sent as it is, with nothing copied off the sheet for it.
const next = (...rects) => {
  unitSheet.serial++; unitSheet.dirty.push(...rects);
  scratchCanvases[0].draws.length = 0;
  assert.equal(planetGpuOverlayBegin(gpu), true);
  planetGpuOverlayQueueUnitFlag(unitSheet, { x: 0, y: 0, side: 32 }, 150, 150, 20, 20);
  planetGpuOverlayFlush();
  assert.equal(unitSheet.dirty.length, 0);
  return [uploads.splice(0), scratchCanvases[0].draws.length];
};
const square = (i, side = 32) => ({ x: 32 * i, y: 64, w: side, h: side }), pixels = side => ({ width: side, height: side });
assert.deepEqual(next({ ...square(1), pixels: pixels(32) }), [[["sub", 32, 64, 32, 32]], 0]);
assert.deepEqual(next({ ...square(1), pixels: pixels(32) }, square(2), { ...square(3), pixels: pixels(32) }),
  [[["sub", 32, 64, 32, 32], ["sub", 64, 64, 32, 32], ["sub", 96, 64, 32, 32]], 1]);
// Thirty-two of them go one by one; so do eight that have to be copied. More, and the sheet goes whole.
const many = (n, brings) => Array.from({ length: n }, (_, i) => ({ ...square(i % 8), pixels: brings ? pixels(32) : null }));
assert.deepEqual([next(...many(32, true))[0].length, next(...many(8, false))[0].length], [32, 8]);
assert.deepEqual([next(...many(33, true)), next(...many(9, false)), next(...many(9, false), ...many(9, true))],
  Array(3).fill([[["full", 512, 512]], 0]));

// A unit that stands over another covers its bar too, and bars alone need no sheet of flags.
sent.length = 0;
assert.equal(planetGpuOverlayBegin(gpu), true);
planetGpuOverlayQueueUnitFlag(unitSheet, { x: 0, y: 0, side: 32 }, 150, 150, 20, 20);
planetGpuOverlayQueueHealth(150, 160, 16, 3, 1, 0.65, "#4fd45c", 0);
planetGpuOverlayQueueUnitFlag(unitSheet, { x: 0, y: 0, side: 32 }, 158, 150, 20, 20);
planetGpuOverlayFlush();
assert.deepEqual(sent[0].filter((_, i) => i % 12 === 6).map(u => u < 0 ? "bar" : "flag"), ["flag", "bar", "bar", "flag"]);
draws.length = 0;
assert.equal(planetGpuOverlayBegin(gpu), true);
planetGpuOverlayQueueHealth(150, 160, 16, 3, 1, 0.65, "#4fd45c", 0);
planetGpuOverlayFlush();
assert.deepEqual(draws.splice(0), [["inst", 4, 2]]);

// A flag wider than its tile is cut to it, with its bar, in its place among the others. The corners
// go beside the flags', clockwise on the page however the tile lists them; the uncut have none.
const tile = (n, turn) => Array.from({length: n}, (_, i) => ({x: 300 + 9 * Math.cos(turn * i * 2 * Math.PI / n), y: 200 + 14 * Math.sin(turn * i * 2 * Math.PI / n)}));
for (const [corners, turn] of [[6, 1], [6, -1], [5, 1], [5, -1], [4, -1]]) {
  // What the last frame left must not cut this one's.
  planetGpuOverlayState.cut.data.fill(7);
  sent.length = 0; draws.length = 0;
  assert.equal(planetGpuOverlayBegin(gpu), true);
  planetGpuOverlayQueueUnitFlag(unitSheet, { x: 0, y: 0, side: 32 }, 150, 150, 20, 20);
  assert.equal(planetGpuOverlayCutTo(tile(corners, turn), 8), true);
  planetGpuOverlayQueueUnitFlag(unitSheet, { x: 0, y: 0, side: 32 }, 290, 190, 20, 20);
  planetGpuOverlayQueueHealth(300, 200, 16, 3, 1, 0.65, "#4fd45c", 0);
  assert.equal(planetGpuOverlayCutTo(null), false);
  planetGpuOverlayQueueUnitFlag(unitSheet, { x: 0, y: 0, side: 32 }, 158, 150, 20, 20);
  planetGpuOverlayFlush();
  assert.deepEqual(draws.splice(0), [["inst", 4, 5]]);
  const [cuts, flags] = sent, cutOf = i => cuts.slice(i * 12, i * 12 + 12);
  assert.equal(cuts.length, 60); assert.equal(flags.length, 60);
  for (const i of [0, 4]) assert.ok(cutOf(i).every(v => v === 0), `${i} is not cut`);
  for (const i of [1, 2, 3]) {
    const c = cutOf(i), points = Array.from({length: 6}, (_, k) => [c[k * 2], c[k * 2 + 1]]);
    assert.equal(new Set(points.map(String)).size, corners);
    let sides = 0;
    points.forEach(([ax, ay], k) => {
      const [bx, by] = points[(k + 1) % 6], along = Math.hypot(bx - ax, by - ay);
      if (along < .001) return;
      sides++; assert.ok(((bx - ax) * (200 - ay) - (by - ay) * (300 - ax)) / along > 6, "the middle is inside every side");
    });
    assert.equal(sides, corners);
  }
}
// None is cut: nothing is said about it. What cannot be cut here is left to the page's canvas.
sent.length = 0;
assert.equal(planetGpuOverlayBegin(gpu), true);
assert.equal(planetGpuOverlayCutTo(tile(7, 1), 8), false);
assert.equal(planetGpuOverlayCutTo(tile(6, 1), 10.5), false);
planetGpuOverlayPause(true); assert.equal(planetGpuOverlayCutTo(tile(6, 1), 8), false); planetGpuOverlayPause(false);
planetGpuOverlayQueueUnitFlag(unitSheet, { x: 0, y: 0, side: 32 }, 150, 150, 20, 20);
planetGpuOverlayFlush();
assert.deepEqual(sent.map(a => a.length), [12]);
draws.length = 0;

// The natural wonders lie under everything else, each lane of their outlines over the last.
const wonderSheet = { canvas: { width: 512, height: 512 }, side: 512, wiped: 0, serial: 1, dirty: [] };
const lanes = [["#201707", 6, .5], ["#d7a928", 4, 1]], edges = new Map([[.5, [[1, 2, 3, 4], [3, 4, 5, 6]]], [1, [[7, 8, 9, 10]]]]);
uploads.length = 0;
assert.equal(planetGpuOverlayBegin(gpu), true);
planetGpuOverlayQueueUnitFlag(unitSheet, { x: 0, y: 0, side: 32 }, 150, 150, 20, 20);
planetGpuOverlayQueueCityBadge(citySheet, { x: 0, y: 0, side: 48 }, 100, 100, 24, 24, 1);
planetGpuOverlayQueueTail([10, 20, 30, 40], "#ffffff", "#ff0000", 0.5, [false], [0, 1]);
planetGpuOverlayQueueWonder(wonderSheet, { x: 0, y: 0, side: 64 }, 40, 50, 32, 32);
assert.equal(planetGpuOverlayQueueWonderEdges(edges, lanes), true);
sent.length = 0;
planetGpuOverlayFlush();
assert.deepEqual(sent.map(a => [a[0], a[1]]), [[40, 50], [1, 2], [100, 100], [10, 20], [150, 150]]);
assert.deepEqual(draws.splice(0), [["inst", 4, 1], ["inst", 4, 6], ["inst", 4, 1], ["inst", 4, 2], ["inst", 4, 1]]);
// A step that starts where another of its lane ends leaves their shared end to that one.
assert.deepEqual(sent[1].filter((_, i) => i % 11 === 8), [3, -3, 6, 2, -2, 4]);
near(sent[1].filter((_, i) => i % 11 === 7), [.5, .5, .5, 1, 1, 1]);
assert.ok(sent[1].filter((_, i) => i % 11 > 8).every(fade => fade === 1)); // and an outline does not fade
// Which is so for the very same corner only: not its mirror, nor one a hair away.
const near2 = [[-10.25, 3.1, 20.7, -4.2], [20.7, -4.2, 3.1, 20.7], [20.7, 3.1, 1, 1], [-4.2, 20.7, 2, 2], [20.7000001, -4.2, 3, 3], [20.7, -4.1999999, 4, 4], [4, 4, -10.25, 3.1], [1300.5, 700.25, 0, 5], [0, 5, 6, 0]];
const goes = near2.map(([x, y]) => near2.some(([, , bx, by]) => bx === x && by === y));
assert.equal(planetGpuOverlayBegin(gpu), true); assert.equal(planetGpuOverlayQueueEdges(new Map([[1, near2]]), [["#ffffff", 2, 1]]), true);
const was = sent.splice(0), drew = draws.splice(0); planetGpuOverlayFlush();
assert.deepEqual([...sent[0]].filter((_, i) => i % 11 === 8).map(width => width < 0), goes);
assert.equal(goes.filter(Boolean).length, 4);
sent.splice(0, sent.length, ...was); draws.splice(0, draws.length, ...drew);
assert.deepEqual(uploads.splice(0), [["full", 512, 512]]);
// A wonder painted on the page's own canvas is over all of this, so its outline has to go there too.
assert.equal(planetGpuOverlayBegin(gpu), true);
planetGpuOverlayState.wonderOnPage = true;
assert.equal(planetGpuOverlayQueueWonderEdges(edges, lanes), false);
planetGpuOverlayFlush();
assert.deepEqual(draws.splice(0), []);
// The line round what a player has in sight is not a wonder's.
assert.equal(planetGpuOverlayBegin(gpu), true);
planetGpuOverlayState.wonderOnPage = true;
assert.equal(planetGpuOverlayQueueEdges(edges, lanes), true);
planetGpuOverlayFlush();
assert.deepEqual(draws.splice(0), [["inst", 4, 6]]);
assert.equal(planetGpuOverlayBegin(gpu), true);
assert.equal(planetGpuOverlayState.wonderOnPage, false);
planetGpuOverlayFlush();

// What the page's canvas has of names and plates on this frame, a unit there is over.
assert.equal(planetGpuOverlayBegin(gpu), true);
planetGpuOverlayInked(100, 50, 60, 12); planetGpuOverlayInked(300, 50, 10, 10);
for (const [x, y, r, on] of [[130, 56, 1, true], [130, 80, 9, false], [130, 70, 9, true], [130, 45, 6, true], [130, 40, 9, false],
                             [92, 56, 9, true], [90, 56, 9, false], [168, 56, 9, true], [170, 56, 9, false], [305, 55, 1, true]])
  assert.equal(planetGpuOverlayOnInk(x, y, r), on, `${x} ${y} ${r}`);
planetGpuOverlayPause(true); planetGpuOverlayInked(500, 500, 9, 9); planetGpuOverlayPause(false);
assert.equal(planetGpuOverlayOnInk(505, 505, 1), false);
// Only among the first of them, and a whole tile with the line along its border.
assert.equal(planetGpuOverlayOnInk(305, 55, 1, 4), false); assert.equal(planetGpuOverlayOnInk(305, 55, 1, 8), true);
planetGpuOverlayInkedTile([{x: 710, y: 600}, {x: 720, y: 606}, {x: 720, y: 618}, {x: 710, y: 624}, {x: 700, y: 618}, {x: 700, y: 606}]);
assert.deepEqual(planetGpuOverlayState.ink.slice(-4), [698, 598, 722, 626]);
planetGpuOverlayFlush(); planetGpuOverlayInked(500, 500, 9, 9);                 // no overlay: nobody asks
assert.equal(planetGpuOverlayBegin(gpu), true); assert.equal(planetGpuOverlayOnInk(130, 56, 1), false); planetGpuOverlayFlush();

// 5. A page that is not lean has it as well, and one that plays, with a unit selected too; one asked to paint has not.
fine = 1.8; assert.equal(planetGpuOverlayBegin(gpu), true); planetGpuOverlayFlush();
sel = { id: 1 }; assert.equal(planetGpuOverlayBegin(gpu), true); planetGpuOverlayFlush(); sel = null;
fine = 0; assert.equal(planetGpuOverlayBegin(gpu), false);
// Color parser handles 8-digit hex alpha accurately.
const c = planetGpuOverlayColor("#10151dd8");
assert.ok(Math.abs(c[0] - 16 / 255) < 1e-6 && Math.abs(c[3] - 216 / 255) < 1e-6);
""")

    def test_a_trail_in_the_overlay_fades_as_the_full_pages_does(self):
        # The full page strokes each stretch in sight along a gradient from its
        # first point to its last. The overlay is handed the same stretches.
        setup = (ASSETS / "app_setup.js").read_text(encoding="utf-8")
        at = setup.index("// ---- Active movement tails resolve their planet cells once per turn")
        section = setup[at:setup.index("\n// ---- ", at + 10)]
        self.check_js("""
const MAPW = 1000, MAPH = 700, UNIT_TAIL_TURNS = 6, planetGroundProjection = () => 1, leanEffects = () => true;
const pcol = o => "#ff000" + o, pcol2 = o => "#00ff0" + o, cx = {};
const planetProject = null, solidCellGeometry = null, planetChartAntipodeFloor = null;
const queued = [], planetGpuOverlayActive = () => true;
const planetGpuOverlayQueueTail = (segs, trim, color, alpha, joined, along) =>
  queued.push({segs: [...segs], trim, color, alpha, joined: [...joined], along: along.map(v => Math.round(v * 1e6) / 1e6)});
const spots = {a: [100, 100, 1], b: [200, 100, 1], c: [200, 200, 1], d: [300, 200, 1], back: [0, 0, -1], out: [-300, 100, 1], far: [-200, 100, 1]};
const PLANET = {cells: new Map(Object.entries(spots).map(([name, [x, y, z]]) => [name, {x, y, z}]))};
TMAP = new Map(Object.keys(spots).map(name => [name, {}]));
const cellByKey = {centerOf: cell => cell};
let drawPlanetUnitMovementTails = () => { throw new Error("fell back"); };
""" + section + """
const trail = (owner, turn, ...names) => ({owner, turn, path: names.map(name => [name])});
const draw = (...trails) => { queued.length = 0; state = {turn: 20, unit_move_trails: trails}; drawPlanetUnitMovementTails(cellByKey, null, 1); return queued; };
// Down the line from its first point to its last, whatever way the steps between them turn.
const [bent] = draw(trail(1, 20, "a", "b", "c", "d"));
// Straight legs meet the rounded corners 10 px before and after each turn.
assert.deepEqual(bent.segs.slice(0, 4), [100,100,190,100]);
assert.deepEqual(bent.segs.slice(20, 24), [200,110,200,190]);
assert.deepEqual(bent.segs.slice(-4), [210,200,300,200]);
assert.deepEqual(bent.along.slice(0, 2), [0, .36]);
assert.deepEqual(bent.along.slice(-2), [.64, 1]);
assert.equal(bent.joined[0], false);
assert.ok(bent.joined.slice(1).every(Boolean));
assert.deepEqual([bent.trim, bent.color, bent.alpha], ["#00ff01", "#ff0001", .75]);
// Two stretches either side of the horizon are two ramps, and so are two trails of one owner and age.
const [split] = draw(trail(1, 20, "a", "b", "back", "c", "d"));
assert.deepEqual([split.along, split.joined], [[0, 1, 0, 1], [false, false]]);
const [pair] = draw(trail(1, 20, "a", "b"), trail(1, 20, "c", "d"));
assert.deepEqual([pair.along, pair.joined], [[0, 1, 0, 1], [false, false]]);
// A step off the stage is left out, and the rest are where they were on the ramp.
const [cut] = draw(trail(1, 20, "out", "far", "a", "b"));
assert.deepEqual([cut.segs, cut.along, cut.joined], [[-200,100,100,100, 100,100,200,100], [.2, .8, .8, 1], [false, true]]);
// A trail that ends where it began has no line to fade along: one tone, and never NaN.
const [loop] = draw(trail(1, 20, "a", "b", "a"));
assert.deepEqual(loop.along, [.75, .75, .75, .75]);
// Older is fainter, too old is gone, and one point is not a trail.
assert.ok(Math.abs(draw(trail(1, 16, "a", "b"))[0].alpha - .375) < 1e-9);
assert.equal(draw(trail(1, 13, "a", "b"), trail(1, 20, "a", "back")).length, 0);
// The dash starts at the real destination and continues around a bend.
// Clipping off the destination leaves the same dashes without the arrow.
const UNIT_FUTURE_TURNS = 1;
function preview(...names) {
  queued.length = 0;
  state = {turn: 20, current: 0, unit_future_paths: [trail(1, 20, ...names)]};
  drawPlanetUnitMovementTails(cellByKey, null, 1);
  return queued[0];
}
const dashed = preview("a", "b", "c");
assert.deepEqual(dashed.segs.slice(0, 12), [200,200,203.6,195.4, 200,200,196.4,195.4, 200,200,200,194]);
assert.deepEqual(dashed.segs.slice(12, 16), [200,187,200,181]);
assert.ok(dashed.along[0] < dashed.along.at(-1));
const clipped = preview("a", "b", "c", "back");
assert.deepEqual(clipped.segs, dashed.segs.slice(8));
assert.equal(clipped.joined[0], false);
assert.ok(clipped.joined.some(Boolean));
for (let i = 1; i < clipped.joined.length; i++) {
  if (clipped.joined[i]) assert.deepEqual(clipped.segs.slice(i*4-2, i*4), clipped.segs.slice(i*4, i*4+2));
}
""")

    def test_zoomed_in_a_landmark_is_painted_once_and_stamped_on_every_frame_after(self):
        terrain = between(APP, "function drawPlanetStrategicTerrain(", "\n}\n")
        self.assertIn("planetMarkStamper(cells, visible, spectator)", terrain)
        self.assertIn("if (stamp) { stamp(entry, tileKey); continue; }", terrain)
        marks_src = between(APP, "// --- marks", "// The stage as the camera has it now")
        stamps_src = between(SETUP, "// ---- Zoomed in, a lean page stamps", "// ---- Active movement tails")
        self.check_js(marks_src + """
const DPR=1, PLANET_STRATEGIC_INRADIUS=31, PLANET_GPU_MAP_MARK_HALF=36, PLANET_GPU={map:{}},
      RES_BADGE_DETAIL_SCALE=1, RES_WORD_LABEL_SCALE=2, WORLD_WONDER_LABEL_SCALE=2,
      SHOW_RESOURCES=true, RESOURCE_DISPLAY="all", SHOW_ARTIFACT_SITES=false;
let cam={scale:1.2,rot:0}, dragState=null, touchGesture=null, cameraFlight=null, cameraZoom=null, lean=true, cx=null, timers=[], clock=1000;
performance.now=()=>clock;
globalThis.setTimeout=(f,ms)=>(timers.push([f,ms]), timers.length);
const PLANET_GPU_MAP_SETTLE_MS=100, leanEffects=()=>lean, FINE=()=>true, shouldDrawResourceBadges=()=>true,
      districtBuildingsByTile=()=>new Map(), isNaturalWonder=()=>false, resourceMarkerVisible=()=>false, resourceIsImproved=()=>false, hash2=()=>0,
      planetStrategicAlpha=(e,visible,spectator)=>spectator || visible.has(key(e.tile.pos)) ? 1 : .52, hillSeatsLow=()=>false, planetCellInradius=e=>e.inradius,
      planetStrategicScale=e=>e.inradius/PLANET_STRATEGIC_INRADIUS, planetPath=(c,points)=>c.path(points);
// What reaches the page, and what reaches the sheet.
const log=[];
const surface=name=>({globalAlpha:1, held:[], path(p){this.points=p;}, save(){this.held.push(this.globalAlpha);}, restore(){this.globalAlpha=this.held.pop();}, beginPath(){}, rect(...r){this.box=r;}, clip(){},
  clearRect(){}, setTransform(a,b,c,d,e,f){this.at=[a,e,f];}, drawImage(...a){log.push({stamp:a.slice(1), from:a[0], inside:this.points, on:name, alpha:this.globalAlpha});}});
const page=surface("page"), sheets=[];
globalThis.document={createElement:()=>{const c={getContext:()=>c.context, context:surface("sheet")}; sheets.push(c); return c;}};
cx=page;
function drawPlanetStrategicMark(t, tileKey) { assert.notEqual(cx, page); log.push({paint:tileKey, at:cx.at, box:cx.box}); assert.equal(cx.globalAlpha, 1); }
""" + stamps_src + """
let tiles=Array.from({length:900}, (_,i)=>({pos:[i,0], terrain:"grass", hills:i%3>0}));
const world=()=>{state={seed:1, turn:(state?.turn||0)+1, camps:[], cities:[], active_disasters:[], map:{tiles}};};
state=null; world();
const VISIBLE=new Set();
// A frame of the globe over tiles `from` to `to`, each `inradius` across.
function draw(from, to, inradius=40) {
  log.length=0; clock+=16;
  const cells=[]; for (let i=from;i<to;i++) cells.push({tile:tiles[i], inradius, center:{x:i*10,y:50}, points:["hex", i]});
  const stamp=planetMarkStamper(cells, VISIBLE, true);
  for (const c of cells) stamp(c, key(c.tile.pos));
  assert.equal(cx, page);
  const stamps=log.filter(o=>o.stamp), paints=log.filter(o=>o.paint);
  // Bare ground gets nothing; every landmark its own hex, from the sheet, in its own place.
  assert.deepEqual(stamps.map(o=>o.inside[1]), cells.filter(c=>c.tile.hills).map(c=>c.tile.pos[0]));
  for (const o of stamps) { assert.equal(o.on, "page"); assert.equal(o.from, markSheet.canvas); }
  assert.equal(new Set(stamps.map(o=>o.stamp[0]+","+o.stamp[1])).size, stamps.length);
  for (const {stamp:[x,y,w,h]} of stamps) assert.ok(x>=0 && y>=0 && w===h && x+w<=MARK_SHEET_SIDE && y+h<=MARK_SHEET_SIDE);
  // All the painting comes before any stamp, or the browser copies the sheet.
  if (paints.length) assert.ok(log.findLastIndex(o=>o.paint) < log.findIndex(o=>o.stamp));
  return {stamps, paints:paints.map(o=>o.paint), all:paints};
}
const full=draw(0, 300); assert.equal(markSheet.step, 1);
assert.equal(full.paints.length, 200);
// The picture's middle is the painter's origin, and lands on the tile's middle at the tile's own size.
for (const [i,o] of full.stamps.entries()) {
  const [x,y,w,,dx,dy,dw]=o.stamp, {at:[k,e,f]}=full.all[i], tile=o.inside[1];
  assert.deepEqual([e,f], [x+w/2, y+w/2]);
  assert.ok(Math.abs(dx+dw/2-tile*10)<1e-9 && Math.abs(dy+dw/2-50)<1e-9);
  assert.ok(Math.abs(dw/w*k-40/31)<1e-9 && dw>=2*PLANET_GPU_MAP_MARK_HALF*40/31);
}
assert.deepEqual(draw(0, 300).paints, []);
// A turn paints what changed on the map, and not what no painter reads.
tiles=tiles.map((t,i)=>i===4 ? {...t, improvement:"farm"} : i<40 ? {...t, appeal:9, yields:[3]} : t); world();
assert.deepEqual(draw(0, 300).paints, [key([4,0])]);
// The globe turns: the tiles that come take the squares of those that went, on the same sheet.
for (let from=30; from<=600; from+=30) assert.equal(draw(from, from+300).paints.length, 20);
assert.equal(markSheet.begun, 1); assert.equal(sheets.length, 1);
// More landmarks than there is room for at this size: smaller pictures, one for each still.
draw(0, 900); assert.equal(markSheet.begun, 2); assert.ok(markSheet.capacity >= 600 && markSheet.step === 0);
assert.deepEqual(draw(0, 900).paints, []);
// A zoom stretches what there is, and is painted sharp when it stops.
draw(0, 90, 31); const begun=markSheet.begun; cameraZoom={};
for (const r of [36, 42, 50]) assert.deepEqual(draw(0, 90, r).paints, []);
cameraZoom=null; clock+=200; assert.equal(draw(0, 90, 50).paints.length, 60); assert.equal(markSheet.begun, begun+1);
assert.deepEqual(draw(0, 90, 50).paints, []);
// Towards the edge of the world a tile shrinks, and its picture is made again before it sparkles.
assert.deepEqual(draw(0, 90, 49).paints, []);
const cells=[{tile:tiles[1], inradius:50, center:{x:0,y:0}, points:["hex",1]}, {tile:tiles[2], inradius:12, center:{x:0,y:0}, points:["hex",2]}];
log.length=0; planetMarkStamper(cells, VISIBLE, true); assert.deepEqual(log.filter(o=>o.paint).map(o=>o.paint), [key([2,0])]);
// A sliver is left bare, as it always was.
log.length=0; const sliver={tile:tiles[1], inradius:1.5, center:{x:0,y:0}, points:["hex",1]};
planetMarkStamper([sliver], VISIBLE, true)(sliver, key([1,0])); assert.equal(log.length, 0);
// Out of sight for eight seconds, the sheet's memory goes back; the next look makes another.
const canvas=markSheet.canvas; assert.equal(canvas.width, 2048);
timers.pop()[0](); assert.equal(markSheet.canvas, canvas);
clock+=9000; timers.pop()[0](); assert.equal(canvas.width, 1); assert.equal(markSheet.canvas, null);
assert.equal(draw(0, 300).paints.length, 200); assert.equal(sheets.length, 2);
// A seat's view: what is out of sight is faint, and sight that moves paints nothing.
const near=Array.from({length:60}, (_,i)=>({tile:tiles[i], inradius:40, center:{x:i*10,y:50}, points:["hex", i]}));
for (const [turn, edge] of [30, 20, 45].entries()) { log.length=0; const sight=new Set(near.slice(0, edge).map(c=>key(c.tile.pos))), stamp=planetMarkStamper(near, sight, false);
  for (const c of near) stamp(c, key(c.tile.pos));
  assert.equal(log.filter(o=>o.paint).length, turn ? 0 : 40);
  for (const o of log) if (o.stamp) assert.equal(o.alpha, o.inside[1]<edge ? 1 : .52); assert.equal(page.globalAlpha, 1); }
// Full effects: painted on the page, as ever.
lean=false; assert.equal(planetMarkStamper(cells, VISIBLE, true), null);
""")

    def test_a_wonder_is_painted_once_and_stamped_on_every_frame_after(self):
        setup = (ASSETS / "app_setup.js").read_text(encoding="utf-8")
        sheet = (between(setup, "const PICTURE_SHEET_DIRTY", "// Whether a full sheet has to wait") +
                 between(setup, "const CITY_BADGE_SHEET_SIDE", "function cityBadgeStamp("))
        pictures = between(setup, "const WONDER_PICTURE_STEP", "// ---- Tile yields are stamped from a sheet")
        self.check_js("""
const S = 36, DPR = 1.25, UNIT_FLAG_FULL_STEP = 1.118; let LITF = 1, active = true, mapLens = null, fine = 1;
const unitFlagFineness = () => fine;
const NATURAL_WONDER_ART = {peak: {}, reef: {}};
const page = {name: "page"}; let cx = page;
const context = () => new Proxy({}, {get: (t, k) => t[k] ?? (() => {}), set: (t, k, v) => (t[k] = v, true)});
const document = {createElement: () => ({width: 0, height: 0, getContext: context})};
const painted = [], onPage = [], queued = [];
const paintNaturalWonder = (feature, x, y, entries) => { assert.notEqual(cx, page); painted.push(`${feature} ${entries.length}` + (cx.globalAlpha === 1 ? "" : ` at ${cx.globalAlpha}`)); return true; };
const planetGpuOverlayState = {wonderOnPage: false}, planetGpuOverlayActive = () => active;
const planetGpuOverlayQueueWonder = (sheet, picture, x, y, w, h) => queued.push([x + w / 2, y + h / 2, w, `${picture.x} ${picture.y}`]);
const planetStrategicScale = entry => entry.scale, planetStrategicAlpha = (entry, visible, spectator) => spectator === false && !visible.has(entry) ? .5 : 1;
const buildPlanetNaturalWonderPlacements = cells => new Map(cells.map((placement, i) => [i, placement]));
let drawPlanetNaturalWonders = cells => { onPage.push(cells.length); };
""" + sheet + pictures + """
const at = (x, y, scale) => ({center: {x, y}, scale});
const world = scale => [{feature: "peak", entries: [at(100, 200, scale)]}, {feature: "reef", entries: [at(300, 80, scale), at(320, 100, scale)]}];
// Painted once each, in the middle of their hexes, and the page's own canvas is given back.
drawPlanetNaturalWonders(world(.30));
assert.deepEqual(painted, ["peak 1", "reef 2"]);
assert.deepEqual(queued.map(([x, y]) => [Math.round(x), Math.round(y)]), [[100, 200], [310, 90]]);
assert.equal(cx, page);
// A turning globe changes their size a little on every frame: the picture is kept, the stamp follows.
const serial = wonderPictureSheet.serial, wide = queued[0][2];
for (let i = 0; i < 50; i++) drawPlanetNaturalWonders(world(.30 + i * .0005));
assert.equal(painted.length, 2);
assert.equal(wonderPictureSheet.serial, serial);
assert.ok(Math.abs(queued.at(-2)[2] / wide - .3245 / .30) < 1e-9);
// A picture is never stretched, and never more than one step too fine.
for (let scale = .22; scale < 1.4; scale *= 1.03) {
  const {side, half} = wonderPicture("peak", [0], scale), stretch = (side / 2 / half) / (scale * DPR);
  assert.ok(stretch >= .999 && stretch <= WONDER_PICTURE_STEP * 1.001, `${scale}: ${stretch}`);
}
// No overlay, a wonder with no art, or one no sheet can hold: all of them on the page, and it says so.
assert.deepEqual(onPage, []);
active = false; queued.length = 0; drawPlanetNaturalWonders(world(.3)); active = true;
assert.deepEqual([onPage.splice(0), queued.length, planetGpuOverlayState.wonderOnPage], [[2], 0, false]);
drawPlanetNaturalWonders([...world(.3), {feature: "unknown", entries: [at(5, 5, .3)]}]);
assert.deepEqual([onPage.splice(0), queued.length, planetGpuOverlayState.wonderOnPage], [[3], 0, true]);
planetGpuOverlayState.wonderOnPage = false;
// A lens lays its colour over a wonder, on the page: so the wonder is painted there, under it.
mapLens = "political"; drawPlanetNaturalWonders(world(.3)); mapLens = null;
assert.deepEqual([onPage.splice(0), queued.length, planetGpuOverlayState.wonderOnPage], [[2], 0, true]);
planetGpuOverlayState.wonderOnPage = false;
drawPlanetNaturalWonders(world(40));
assert.deepEqual([onPage.splice(0), queued.length, planetGpuOverlayState.wonderOnPage], [[2], 0, true]);
// More than the sheet holds at once: tried once, then painted on the page until something else is asked for.
planetGpuOverlayState.wonderOnPage = false;
const many = scale => Array.from({length: 9}, (_, i) => ({feature: i % 2 ? "peak" : "reef", entries: Array(i + 1).fill(at(100, 200, scale))}));
painted.length = 0; drawPlanetNaturalWonders(many(2.4)); const tried = painted.length, wiped = wonderPictureSheet.wiped; assert.ok(tried > 0);
for (let i = 0; i < 20; i++) drawPlanetNaturalWonders(many(2.4));
assert.deepEqual([painted.length, wonderPictureSheet.wiped, onPage.splice(0), queued.length], [tried, wiped, Array(21).fill([...many(1)].length), 0]);
drawPlanetNaturalWonders(world(.3)); assert.deepEqual([queued.length, onPage.length], [2, 0]);
// A page that is not lean: finer by as much as its flags, on closer steps, and a larger sheet of its own.
Object.assign(wonderPictureSheet, {canvas: null, context: null, below: 0}); wonderPictureSheet.places.clear(); wonderPictureSheet.shelves.clear();
fine = 1.8;
for (let scale = .22; scale < 1.4; scale *= 1.03) {
  const {side, half} = wonderPicture("peak", [0], scale), stretch = (side / 2 / half) / (scale * DPR);
  assert.ok(stretch >= 1.8 * .999 && stretch <= 1.8 * 1.118 * 1.001, `${scale}: ${stretch}`);
}
assert.deepEqual([wonderPictureSheet.side, wonderPictureSheet.canvas.width, wonderPictureSheet.canvas.height], [1024, 1024, 1024]);
// One found slow while it runs goes on with the sheet it has.
fine = 1; assert.ok(wonderPicture("reef", [0], .3)); assert.equal(wonderPictureSheet.side, 1024);
// A player's own: out of sight it is painted through, by as much of it as is; in sight it is anybody's.
const mine = world(.3); drawPlanetNaturalWonders(mine); painted.length = queued.length = 0;
const look = seen => { drawPlanetNaturalWonders(mine, new Set(seen), false); return painted.splice(0); };
assert.deepEqual(look(mine.flatMap(w => w.entries)), []);
assert.deepEqual(look([...mine[0].entries, mine[1].entries[0]]), ["reef 2 at 0.75"]);
assert.deepEqual(look([]), ["peak 1 at 0.5", "reef 2 at 0.5"]); assert.deepEqual(look([]), []);
assert.equal(queued.length, 8); assert.notEqual(queued.at(-1)[3], queued[1][3]);
""")

    def test_no_wonders_art_reaches_past_its_picture(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        palette = (ASSETS / "app_palette.js").read_text(encoding="utf-8")
        setup = (ASSETS / "app_setup.js").read_text(encoding="utf-8")
        whole = lambda source, name: between(source, f"\nfunction {name}(", "\n}\n") + "\n}\n"
        sizes = "\n".join(re.findall(r"^const STRATEGIC_(?:VOLCANO|MOUNTAIN)\w*\s*=[^;]*;", app + "\n" + palette, re.M))
        painters = between(app, "const WONDER_PAINTER = {", "function paintNaturalWonder(")
        names = ["wonderFace", "wonderShadow", "wonderWater", "tri", "drawMinimalVolcanoCaldera"]
        if "function paintReefShelf(" not in painters:
            names.append("paintReefShelf")
        script = f"""
const S = 36, SQ3 = Math.sqrt(3), DEFAULT_YS = 1, YS = 1; let LITF = 1;
{sizes}
{between(palette, "const NATURAL_WONDER_ART = {", chr(10) + "};")}}};
{between(palette, "function shade(", "function clothMat(")}
{"".join(whole(app, name) for name in names)}{painters}{whole(app, "paintNaturalWonder")}{whole(setup, "wonderPictureReach")}
""" + """
// A canvas that only remembers how far from the middle it was inked.
let m, stack, most, points; const at = (x, y, pad = 0) => { most = Math.max(most, Math.abs(m[0]*x + m[2]*y + m[4]) + pad * Math.hypot(m[0], m[1]), Math.abs(m[1]*x + m[3]*y + m[5]) + pad * Math.hypot(m[0], m[1])); };
const by = (a,b,c,d,e,f) => { m = [m[0]*a+m[2]*b, m[1]*a+m[3]*b, m[0]*c+m[2]*d, m[1]*c+m[3]*d, m[0]*e+m[2]*f+m[4], m[1]*e+m[3]*f+m[5]]; };
const gradient = () => ({addColorStop() {}}), to = (...pairs) => points.push(...pairs);
const cx = {lineWidth: 1, globalAlpha: 1, save() { stack.push(m); }, restore() { m = stack.pop(); },
  translate(x, y) { by(1,0,0,1,x,y); }, scale(x, y) { by(x,0,0,y,0,0); }, rotate(a) { by(Math.cos(a), Math.sin(a), -Math.sin(a), Math.cos(a), 0, 0); },
  beginPath() { points = []; }, closePath() {}, clip() {}, moveTo(x, y) { to([x, y]); }, lineTo(x, y) { to([x, y]); },
  quadraticCurveTo(a, b, x, y) { to([a, b], [x, y]); }, bezierCurveTo(a, b, c, d, x, y) { to([a, b], [c, d], [x, y]); },
  ellipse(x, y, rx, ry) { to([x-rx, y-ry], [x+rx, y+ry]); }, arc(x, y, r) { to([x-r, y-r], [x+r, y+r]); }, rect(x, y, w, h) { to([x, y], [x+w, y+h]); },
  fill() { for (const [x, y] of points) at(x, y); }, stroke() { for (const [x, y] of points) at(x, y, this.lineWidth / 2); },
  fillRect(x, y, w, h) { at(x, y); at(x+w, y+h); }, createLinearGradient: gradient, createRadialGradient: gradient};
let seen = 0; const past = [];
for (LITF of [1, -1]) for (const feature of Object.keys(NATURAL_WONDER_ART)) for (let hexes = 1; hexes <= 7; hexes++) {
  m = [1,0,0,1,0,0]; stack = []; most = 0; points = [];
  if (!paintNaturalWonder(feature, 0, 0, Array(hexes)) || !(most > 5)) throw new Error("not painted: " + feature);
  seen++; if (most > wonderPictureReach(hexes)) past.push(`${feature} on ${hexes}: ${most}`);
}
console.log(JSON.stringify({seen, past}));
"""
        out = subprocess.run(["node", "-"], input=script, check=True, capture_output=True, text=True, encoding="utf-8").stdout
        found = json.loads(out)
        self.assertGreaterEqual(found["seen"], 30 * 14)
        self.assertEqual(found["past"], [])

    def test_a_lens_tints_the_ground_the_globe_already_has(self):
        lens = between(SETUP, "// ---- A lens on this globe", "// ---- Tile yields are stamped from a sheet")
        whole = lambda name: between(APP, f"function {name}(", "\n}\n") + "\n}\n"
        rgb = "const rgbOf = hex => [1, 3, 5].map(at => parseInt(hex.slice(at, at + 2), 16));\n"
        self.check_js(rgb + "".join(map(whole, (
            "planetGpuMapDeclines", "planetGpuMapInstances", "mapLensContext", "drawThematicLensPlanet"))) + lens + """
const PLANET_STRATEGIC_DETAIL_SCALE = .3, PLANET_GPU_RGB_HEX = new Map(), MAPW = 800, MAPH = 600, MOBIUS_H = 0;
const PLANET_GPU_MAP = true, planetReady = () => true, knowsGlobe = () => true, planetIsHuge = () => false;
const mapWrapsX = () => false, mapWrapsY = () => false, planetMap = () => false; let measured = 0;
const whexDist = (a, b) => { measured++; return Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]); };
const tileGroundColor = () => "#336633", planetCamera = () => ({radius: 100}), cam = {scale: 1};
const dot3 = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const planetViewBasis = () => ({right: [1, 0, 0], up: [0, 1, 0], out: [0, 0, 1]});
const districtLensDistrict = () => null, planetCellInradiusFromCache = () => 9, planetCellInradius = () => 9;
const drawPlanetLensGroupLabels = () => {}, drawLoyaltyLensPlanet = () => {}, drawPowerLensPlanet = () => {};
const drawReligiousPressureRing = (x, y, city) => rings.push(city.id);
const planetCellEntry = tile => ({tile, center: {x: 1, y: 1, z: .9}});
const planetPaintPath = (c, cell) => { cx.at = key(cell.tile.pos); };
const fills = [], said = [], rings = [], cx = {globalAlpha: 1, fill() { fills.push([this.at, this.fillStyle]); }};
const drawCityStrokedText = (c, text) => said.push(text);
// The lens: a city's faith on its tiles, a number on a tile of land, and nothing at all on the sea.
let mapLens = null;
const lensTileStyle = (tile, context) => mapLens === "religion"
  ? (context.cities.get(tile.owner_city) ? {fill: context.cities.get(tile.owner_city).religion, alpha: .68} : null)
  : tile.terrain === "coast" ? null : {fill: "#8040ff", alpha: .72};
const lensTileValue = tile => mapLens === "appeal" ? String(tile.appeal) : "";
const tiles = [{pos: [0, 0], terrain: "grass", owner_city: 7, appeal: 3}, {pos: [1, 0], terrain: "coast", appeal: 5},
               {pos: [2, 0], terrain: "grass", feature: "peak", owner_city: 7, appeal: 1}];
const NATURAL_WONDER_ART = {peak: {}}, isNaturalWonder = feature => feature === "peak";
TMAP = new Map(tiles.map(tile => [key(tile.pos), tile]));
const cells = tiles.map((tile, i) => ({center: [i / 10, 0, 1]}));
const map = {cells, cellKeys: tiles.map(tile => key(tile.pos)), dynamicBuffer: {}, marks_: null, instances: null, inradiusMax: .1};
const PLANET_GPU = {map, canvas: {}}, PLANET = {};
let PLANET_HIT_FRAME = {camera: planetCamera(), scale: 1, centerX: 400, centerY: 300}, sent = [];
const gl = {bindBuffer() {}, bufferData(target, data) { sent.push(["all"]); }, bufferSubData(target, at, data) { sent.push([at / 32, data.length / 8]); }};
const world = religion => ({turn: 1, seed: 1, map: {tiles, width: 9, height: 9}, cities: [{id: 7, pos: [0, 0], religion}]});
const frame = lens => ({scale: 1, visible: null, spectator: true, lens});
const tint = i => [...map.instances.data.slice(i * 8 + 6, i * 8 + 8)];
const near = (got, colour, alpha) => { assert.equal(got[0], colour); assert.ok(Math.abs(got[1] - alpha) < 1e-6); };
state = world("#102030"); RULES = {};
// Only the Empire lens, which repaints the ground, still turns the globe away.
for (mapLens of [null, "political", "settler", "appeal"]) assert.equal(planetGpuMapDeclines({}), "");
mapLens = "empire"; assert.equal(planetGpuMapDeclines({}), "lens"); assert.equal(planetLensTinted(), "");
mapLens = "settler"; assert.equal(planetLensTinted(), "");
mapLens = null; planetGpuMapInstances(gl, map, frame(planetLensTinted()));
assert.deepEqual([sent.splice(0), tint(0)], [[["all"]], [0, 0]]);
// Switched on over the same turn: the tinted tile is sent, not the sea, nor the wonder the page tints.
mapLens = "religion"; planetGpuMapInstances(gl, map, frame(planetLensTinted()));
near(tint(0), 0x102030, .68); assert.deepEqual([sent.splice(0), tint(1), tint(2)], [[[0, 1]], [0, 0], [0, 0]]);
planetGpuMapInstances(gl, map, frame(planetLensTinted())); assert.deepEqual(sent, []);
// The city turns to another faith and not one of its tiles is a new object.
state = world("#ffeedd"); planetGpuMapInstances(gl, map, frame(planetLensTinted()));
near(tint(0), 0xffeedd, .68); assert.deepEqual(sent.splice(0), [[0, 1]]);
// The page: only the wonder is filled over the globe's tint, and the ring finds its city off the frame.
drawThematicLensPlanet([{tile: tiles[2], center: {x: 0, y: 0, z: 1}}], "baked");
assert.deepEqual([fills.splice(0), rings.splice(0)], [[["2,0", "#ffeedd"]], [7]]);
// Zoomed in, or with no such globe, every tile is.
for (const mode of ["near", false]) {
  drawThematicLensPlanet(tiles.map(tile => ({tile, center: {x: 0, y: 0, z: 1}})), mode);
  assert.deepEqual([fills.splice(0).length, rings.splice(0)], [2, [7]]);
}
// The sea has an appeal of its own and is not coloured by it: it says no number, on either path.
mapLens = "appeal"; drawThematicLensPlanet([], "baked"); assert.deepEqual(said.splice(0), ["3", "1"]);
drawThematicLensPlanet(tiles.map(tile => ({tile, center: {x: 0, y: 0, z: 1}})), false); assert.deepEqual(said.splice(0), ["3", "1"]);
// Units go back to the page's canvas only for a lens that writes on it.
assert.ok(planetLensWrites(map)); cam.scale = .5; assert.ok(!planetLensWrites(map));
mapLens = "loyalty"; assert.ok(planetLensWrites(map)); mapLens = "political"; assert.ok(!planetLensWrites(map));
mapLens = null; assert.ok(!planetLensWrites(map)); planetGpuMapInstances(gl, map, frame(planetLensTinted()));
assert.deepEqual([sent.splice(0), tint(0)], [[[0, 1]], [0, 0]]);
// How near a city is, is asked once for as long as the cities stand where they do.
assert.deepEqual([[3, 0], [4, 0]].map(settleTooNearCity), [true, false]); const asked = measured;
state = world("#000000"); assert.deepEqual([[3, 0], [4, 0]].map(settleTooNearCity), [true, false]); assert.equal(measured, asked);
state = {...world("#000000"), cities: [{id: 7, pos: [0, 0]}, {id: 8, pos: [6, 0]}]};
assert.deepEqual([[3, 0], [4, 0]].map(settleTooNearCity), [true, true]);
""")


if __name__ == "__main__":
    unittest.main()
