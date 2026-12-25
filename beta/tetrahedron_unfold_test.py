#!/usr/bin/env python3
"""Drive the shipped tetrahedron net and the minimap's projection control."""
from __future__ import annotations

import pathlib
import re
import shutil
import subprocess
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
APP = (ROOT / "web/assets/app.js").read_text(encoding="utf-8")
SOLID = (ROOT / "web/assets/app_solid.js").read_text(encoding="utf-8")


def function(name: str) -> str:
    return re.search(rf"^function {name}\(.*?^}}", APP, re.M | re.S).group()


PAGE_CODE = "\n".join(function(name) for name in (
    "pointInsidePlanetCell", "pixelToHex", "mapProjectionsCanSwap", "mapProjectionsSwapped",
    "planetMainUsesChart", "syncMapProjectionSwapControl", "eventViewPlayer", "statePlayerAnchor",
    "playerAnchor", "observedPlayerIds", "drawPlanetUnitFlag", "flightOrders", "reachTiles",
))
CLICK = re.search(r'^document\.getElementById\("swapmaps"\)\?\.addEventListener\("click",.*?\);$',
                  APP, re.M | re.S).group()
STAND_IN = r"""
const assert = require('node:assert/strict');
const dot3 = (a, b) => a.reduce((s, v, i) => s + v*b[i], 0);
const cross3 = (a, b) => [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]];
const unit = p => p.map(v => v / Math.hypot(...p));
const mix = (a, b, t) => a.map((v, i) => v*(1-t) + b[i]*t);
const avg = points => points[0].map((_, i) => points.reduce((s, p) => s+p[i], 0) / points.length);
const key = p => p.join(',');
const corners = [[1, 1, 1], [-1, -1, 1], [-1, 1, -1], [1, -1, -1]].map(unit);
const normals = corners.map(v => v.map(x => -x));
const raw = {solid:'tetrahedron', vertices:corners, faces:normals, inradius:1/3};
const solid = solidDecode(raw);
const width = 700, height = 560;
let MAPW = width, MAPH = height, DPR = 1, mapLens = '', sel = null, interfaceMode = null;
let state, PLANET, globeSwapCount = 0, mobiusSwapCount = 0, miniDraws = 0, didDrawNet = false;
let MAP_PROJECTIONS_SWAPPED = false;
const button = {attrs:{}, addEventListener(_, fn) {this.click = fn},
  setAttribute(k, v) {this.attrs[k] = v}, closest() {return {classList:{add(){}, toggle(){}}}}};
const document = {getElementById() {return button}};
const planetReady = () => Boolean(PLANET);
const planetMap = () => ['planet', 'tetrahedron'].includes(state.map.shape);
const knowsGlobe = () => state.knows;
const mobiusSyncSwapControl = () => state.map.shape === 'mobius';
const mobiusSwap = () => state.map.shape === 'mobius' && ++mobiusSwapCount;
const setMapProjectionsSwapped = flag => {MAP_PROJECTIONS_SWAPPED = flag; globeSwapCount++};
const takeCameraControl = () => {};
const updateZoomOut = () => {};
const updateSpinButton = () => {};
const planetCamera = () => ({});
const planetViewBasis = () => ({out:normals[0]});
const draw = () => {didDrawNet = tetraNetIsOpen() && drawTetraNet()};
const drawMini = () => {miniDraws++};
const mapFocusBounds = () => ({left:0, top:0, right:MAPW, bottom:MAPH});
const cx = new Proxy({}, {get(target, k) {return target[k] || (() => {})}});
const planetPath = () => {};
const planetGpuHide = () => {};
const sightings = [];
const planetMiniCellColor = (tile, visible, spectator) => {
  sightings.push([key(tile.pos), spectator || visible.has(key(tile.pos))]);
  return [30, 60, 90];
};
const tileSight = () => ({turnVisible:new Set(state.visible.map(key))});
const ownerIsCityState = () => false;
const cityBannerColor = () => '#ff0';
const pcol2 = cityBannerColor;
const cityDraws = [];
const drawCityIcon = (_, x, y) => {cityDraws.push([x, y])};
const strategicUnitStackSlots = () => new Map();
const strategicUnitStackPlacement = () => ({x:0, y:0, r:3});
const civ6UnitFlagStyle = () => 'civilian';
const pcol = () => '#835fbe';
const unitTokenInk = () => '#171522';
const strategicUnitGlyphSeat = (x, y, r) => ({x, y, size:r / 2});
const flagDraws = [], glyphDraws = [];
const drawStrategicUnitCounter = (...args) => flagDraws.push(args);
const drawUnitPictogram = (...args) => glyphDraws.push(args);
const retirePlanetEffects = () => {};

const faceVertices = id => corners.filter((_, index) => index !== id);
function faceTile(id) {
  const face = faceVertices(id), center = avg(face);
  return face.map(vertex => unit(mix(center, vertex, .25)));
}
function edgeTile(a, b) {
  const shared = corners.filter((_, index) => index !== a && index !== b);
  const middle = mix(...shared, .5);
  return [mix(...shared, .4), mix(middle, corners[b], .08),
          mix(...shared, .6), mix(middle, corners[a], .08)].map(unit);
}
function world() {
  const rings = [...normals.map((_, index) => faceTile(index)), edgeTile(0, 1), edgeTile(1, 2)];
  const directions = [], cells = new Map();
  rings.forEach((points, id) => {
    const pos = [id, 0], ids = points.map(p => {directions.push(p); return directions.length - 1});
    cells.set(key(pos), {pos, ids, center:unit(avg(points))});
  });
  PLANET = solidPlanet({frequency:18, corners:new Float64Array(directions.flat()), cells}, raw);
  const tiles = rings.map((_, id) => ({pos:[id, 0]}));
  state = {seed:11, spectate:true, view_player:0, knows:false, map:{shape:'tetrahedron', tiles},
    visible:[[0, 0]], cities:normals.map((_, id) => ({owner:id, is_capital:true, pos:[id, 0], name:'Seat '+id})),
    players:normals.map((_, id) => ({id, alive:true})), units:[]};
}
const close = (a, b) => assert.ok(Math.hypot(...a.map((v, i) => v - b[i])) < 1e-7, `${a} != ${b}`);
"""


@unittest.skipUnless(shutil.which("node"), "needs Node to execute the viewer's JavaScript")
class TetrahedronNet(unittest.TestCase):
    def run_js(self, test: str):
        result = subprocess.run(["node", "-"], input="\n".join((
            "'use strict';", SOLID, STAND_IN, PAGE_CODE, CLICK, test,
        )), text=True, capture_output=True, timeout=20)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_faces_keep_the_real_hinges_for_each_viewer(self):
        self.run_js(r"""
for (let home = 0; home < 4; home++) {
  const faces = tetraNetFaces(solid, home);
  const centers = faces.map((face, i) => face.project(normals[i]));
  close(centers[home], [0, 0]);
  // One neighbour across each edge, rather than three arbitrary panels.
  const bearings = centers.filter((_, i) => i !== home).map(([x, y]) => Math.sign(x) + ',' + Math.sign(y));
  assert.ok(bearings.includes('-1,-1') && bearings.includes('1,-1'));
  assert.ok(centers.some(([x,y]) => Math.abs(x) < 1e-8 && y > .5));
  for (let face = 0; face < 4; face++) {
    const panel = faces[face];
    for (let i = 0; i < 3; i++) {
      close(panel.project(corners[panel.ids[i]]), panel.points[i]);
      const j = (i + 1) % 3;
      assert.ok(Math.abs(Math.hypot(panel.points[i][0] - panel.points[j][0],
                                    panel.points[i][1] - panel.points[j][1]) - 1) < 1e-8);
    }
    if (face === home) continue;
    const hinge = panel.ids.filter(id => faces[home].ids.includes(id));
    assert.equal(hinge.length, 2);
    for (const id of hinge) close(panel.project(corners[id]), faces[home].project(corners[id]));
  }
}
""")

    def test_unfold_and_fold_drive_the_actual_tile_picker(self):
        self.run_js(r"""
world();
state.units = [{pos:[0, 0], owner:0, type:'settler', id:11},
               {pos:[10, 0], owner:1, type:'warrior', id:12}];
sel = state.units[0];
syncMapProjectionSwapControl();
assert.equal(button.textContent, 'Unfold map');
assert.equal(button.hidden, false);
button.click();
assert.equal(button.textContent, 'Fold map');
assert.equal(button.attrs['aria-pressed'], 'true');
assert.equal(planetMainUsesChart(), true);
assert.equal(didDrawNet, true);
assert.equal(miniDraws, 1);
assert.deepEqual(sightings.slice(0,4), [['0,0', true], ['1,0', false], ['2,0', false], ['3,0', false]]);
const layout = tetraNetLayout(), frame = tetraNetFrame();
assert.equal(layout.home, 0);
assert.equal(cityDraws.length, 4);
for (const [k, tile] of layout.tiles) {
  if (k === '4,0' || k === '5,0') assert.equal(tile.pieces.length, 2);
  for (const piece of tile.pieces) {
    const p = tetraNetScreen(avg(piece.points), frame);
    assert.equal(key(pixelToHex(p.x, p.y)), k);
  }
}
const cut = layout.tiles.get('5,0').pieces.map(piece => avg(piece.points));
assert.ok(Math.hypot(cut[0][0] - cut[1][0], cut[0][1] - cut[1][1]) > .6);
assert.equal(pixelToHex(0, MAPH - 1), null);
const home = tetraNetScreen(layout.tiles.get('0,0').marker, frame);
assert.deepEqual(flagDraws, [[home.x, home.y, 3, 'civilian', '#835fbe', '#fff2a8', 2]]);
assert.deepEqual(glyphDraws, [['settler', home.x, home.y, 1.5, '#171522']]);
tetraNetZoomTo(2, home.x, home.y);
close(Object.values(tetraNetScreen(layout.tiles.get('0,0').marker, tetraNetFrame())), Object.values(home));
tetraNetDrag({}, 35, 15);
assert.notEqual(TETRA_NET.x, 0);
state.view_player = 2;
draw();
assert.equal(tetraNetLayout().home, 2);
assert.equal(TETRA_NET.zoom, 1);
button.click();
assert.equal(tetraNetIsOpen(), false);
assert.equal(button.textContent, 'Unfold map');
assert.equal(button.attrs['aria-pressed'], 'false');
assert.equal(TETRA_NET.hits.length, 0);
state.map.shape = 'planet'; state.knows = true;
syncMapProjectionSwapControl();
assert.equal(button.textContent, 'Swap maps');
button.click();
assert.equal(globeSwapCount, 1);
state.map.shape = 'mobius';
button.click();
assert.equal(mobiusSwapCount, 1);
""")


if __name__ == "__main__":
    unittest.main()
