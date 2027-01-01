#!/usr/bin/env python3
"""Exercise the Portals lobby and the renderer's numbering and return targets."""

from pathlib import Path
import re
import shutil
import subprocess
import unittest

ASSETS = Path(__file__).resolve().parents[1] / "web" / "assets"


def function(asset, name):
    source = (ASSETS / asset).read_text(encoding="utf-8")
    return re.search(rf"^function {name}\(.*?^}}", source, re.M | re.S).group()


@unittest.skipUnless(shutil.which("node"), "requires node")
class Portals(unittest.TestCase):
    def test_gate_numbers_and_camera_destinations(self):
        script = "\n".join([
            function("app_setup.js", "syncEarthShape"),
            function("app_camera.js", "portalCell"),
            function("app_camera.js", "portalTrailSegments"),
            "const portalBadges = [];",
            function("app_camera.js", "drawPortalZones"),
        ]) + r"""
const assert = require("node:assert/strict");
const option = value => ({value, disabled:false});
const fields = {
  maptype:{value:"islands"},
  mapshape:{value:"portals", options:["flat", "planet", "portals"].map(option)},
};
const document = {getElementById:id => fields[id]};
const offered = () => fields.mapshape.options.filter(o => !o.disabled).map(o => o.value);
// Portals is a world shape, and the map under it is the player's to choose.
for (const type of ["islands", "earth", "continents"]) {
  fields.maptype.value = type;
  syncEarthShape();
  assert.equal(fields.mapshape.value, "portals");
  assert.deepEqual(offered(), ["flat", "planet", "portals"]);
}
// True Start Earth has one homeland for each civilization, not one zone.
fields.maptype.value = "true_start_earth";
syncEarthShape();
assert.equal(fields.mapshape.value, "planet");
assert.deepEqual(offered(), ["flat", "planet"]);
fields.maptype.value = "continents";
syncEarthShape();
assert.deepEqual(offered(), ["flat", "planet", "portals"]);

const zones = Array.from({length:6}, (_, i) => {
  const x = i%3*32-32, y = i<3 ? -16 : 16;
  return {center:[x,y], radius:13, core:144, gates:[]};
});
for (const [i, zone] of zones.entries()) {
  const [q,r] = zone.center;
  // Each zone's return gate is in a different slot.
  const rim = [[13,0],[10,-13],[-6,-7],[-13,4],[0,13]];
  zone.gates = rim.map(([x,y], j) => ({
    to:(i+j+1)%6+1,
    tiles:Array.from({length:5}, (_,k) => [q+x,r+y+k-2]),
  }));
}
const state = {map:{zones}}, TMAP = new Map(), cam = {scale:1};
const S=5, DPR=1, MAPW=1200, MAPH=800, cameraTiltProjection=()=>1;
const key=p=>p.join(","), hexXY=(q,r)=>[8*(q+r/2),7*r];
const labels = [], cells = [];
const hexPath=(x,y)=>cells.push([x,y]);
const cx = new Proxy({
  measureText:t=>({width:t.length*7}),
  fillText:text=>labels.push(text),
}, {get:(t,k)=>t[k] || (()=>{})});
const hexDistUI=([a,b],[c,d])=>Math.max(Math.abs(a-c),Math.abs(b-d),Math.abs(a+b-c-d));
const walk = [[0,1],[0,2],[40,0],[41,0]];
assert.deepEqual(portalTrailSegments(walk), [walk.slice(0,2), walk.slice(2)]);
assert.deepEqual(portalTrailSegments(walk.slice(1,3)), []);
assert.ok(portalCell(...zones[0].center));
assert.ok(portalCell(...zones[0].gates[0].tiles[2]));
assert.ok(!portalCell(0,0), "the gap between rows has no fog tiles");
drawPortalZones();
assert.equal(cells.length, 6*5*5);
assert.equal(portalBadges.length, 30);
for (const [i, zone] of zones.entries()) {
  assert.equal(labels[i*6], "ZONE "+(i+1));
  zone.gates.forEach(({to}, j) => {
    assert.equal(labels[i*6+j+1], String(to));
    const back = zones[to-1].gates.find(g => g.to === i+1);
    assert.deepEqual(portalBadges[i*5+j].dest, back.tiles[2]);
  });
}
"""
        subprocess.run(["node", "-e", script], check=True)

    def test_a_missile_flies_the_shortest_way_through_the_gates(self):
        """Its legs add up to the engine's own distance (`PortalMap::distance`:
        a walk over every tile, one step through a gate), and each stays on one
        board."""
        script = "\n".join([
            "const SQ3 = Math.sqrt(3), key = pos => pos.join(',');",
            function("app.js", "hexDistUI"),
            function("app_launches.js", "portalFlight"),
        ]) + r"""
const assert = require("node:assert/strict");
const DIRS = [[1,0],[1,-1],[0,-1],[-1,0],[-1,1],[0,1]];
// The engine's layout (`zones` in crates/civvis-world/src/world/portals.rs).
function layout(count, radius) {
  const core = Math.floor(3 * radius * radius / 4), crow = (q, r) => q*q + q*r + r*r, ring = [];
  for (let q = -radius; q <= radius; q++) for (let r = -radius; r <= radius; r++)
    if (crow(q, r) <= core && DIRS.some(([a, b]) => crow(q + a, r + b) > core)) ring.push([q, r]);
  ring.sort(([a, b], [c, d]) => Math.atan2(b * SQ3 / 2, a + b / 2) - Math.atan2(d * SQ3 / 2, c + d / 2));
  const across = Math.ceil(Math.sqrt(count)), pitch = 2 * radius + 6, exits = count - 1;
  const lanes = Math.min(5, Math.floor(ring.length / exits));
  return Array.from({length:count}, (_, zone) => {
    const x = zone % across * pitch + pitch / 2, y = Math.floor(zone / across) * pitch + pitch / 2;
    const center = [x - (y >> 1), y];
    return {center, radius, core, gates:Array.from({length:exits}, (_, i) => {
      const mid = Math.floor((i * ring.length + (exits >> 1)) / exits);
      return {to:(zone + i + 1) % count + 1, tiles:Array.from({length:lanes}, (_, lane) => {
        const [q, r] = ring[(mid + ring.length + lane - (lanes >> 1)) % ring.length];
        return [center[0] + q, center[1] + r];
      })};
    })};
  });
}
let seed = 7, thirds = 0, crossed = 0;
const roll = n => (seed = (seed * 48271) % 2147483647) % n;
for (const [count, radius] of [[2, 9], [3, 8], [6, 13], [12, 11]]) {
  const zones = layout(count, radius), board = new Map(), link = new Map();
  zones.forEach((zone, i) => {
    for (let q = -radius; q <= radius; q++) for (let r = -radius; r <= radius; r++)
      if (q*q + q*r + r*r <= zone.core) { const p = [zone.center[0] + q, zone.center[1] + r]; board.set(key(p), {p, i}); }
    for (const gate of zone.gates) {
      const back = zones[gate.to - 1].gates.find(g => g.to === i + 1);
      gate.tiles.forEach((tile, lane) => link.set(key(tile), back.tiles[lane]));
    }
  });
  const tiles = [...board.values()].map(tile => tile.p);
  for (let trial = 0; trial < 12; trial++) {
    const from = tiles[roll(tiles.length)], far = new Map([[key(from), 0]]), queue = [from];
    for (const p of queue) for (const n of [...DIRS.map(d => [p[0] + d[0], p[1] + d[1]]), link.get(key(p))])
      if (n && board.has(key(n)) && !far.has(key(n))) { far.set(key(n), far.get(key(p)) + 1); queue.push(n); }
    for (let shot = 0; shot < 40; shot++) {
      const to = tiles[roll(tiles.length)], legs = portalFlight(from, to, zones);
      assert.deepEqual([legs[0][0], legs.at(-1)[1]], [from, to]);
      assert.equal(legs.reduce((sum, [a, b]) => sum + hexDistUI(a, b), legs.length - 1), far.get(key(to)));
      for (const [a, b] of legs) assert.equal(board.get(key(a)).i, board.get(key(b)).i, "a leg crosses the gap between boards");
      legs.slice(1).forEach(([out], i) => assert.deepEqual(link.get(key(legs[i][1])), out, "in at one gate and out at another's"));
      crossed += legs.length === 2; thirds += legs.length > 2;
    }
  }
}
assert.ok(crossed > 500 && thirds > 10, crossed + " through one gate, " + thirds + " through more");
"""
        subprocess.run(["node", "-e", script], check=True)

    def test_zooming_out_ends_on_every_zone_and_comes_back_to_it(self):
        script = "\n".join([
            "const S = 36, SQ3 = Math.sqrt(3), COSR = 1, SINR = 0, MAPW = 1200, MAPH = 800;",
            "const DIRS = [[1,0],[1,-1],[0,-1],[-1,0],[-1,1],[0,1]];",
            "const wrapX = x => x, wrapY = y => y, mapProjectionY = () => .8, clampCameraY = y => y;",
            "const mapFocusBounds = () => ({left:0, right:MAPW, top:0, bottom:MAPH}), observedFrameRect = mapFocusBounds;",
            "const mapFocusPoint = () => ({x:MAPW / 2, y:MAPH / 2}), clearCameraInertia = () => {}, draw = () => {}, drawMini = () => {};",
            "const mobiusMainIsStrip = () => false, tetraNetIsOpen = () => false, planetMap = () => false;",
            "const mapVeilPanBounds = () => null;",
            "const REDUCED_MOTION_QUERY = {matches:false}, cam = {x:0, y:0, scale:1}; let cameraFlight = null, cameraZoom = null, cameraFollowManual = null;",
            "const screenToWorld = (x, y) => [cam.x + (x - MAPW / 2) / cam.scale, cam.y + (y - MAPH / 2) / cam.scale / .8];",
            *(function("app_camera.js", name) for name in ("fitFullWorldView", "wholeBoardShot")),
            *(function("app.js", name) for name in ("applyCameraAnchor", "clampCameraX", "zoneSheetXBounds", "zoomAt", "flatScaleClamp", "zoomsOutToEveryZone")),
        ]) + r"""
const assert = require("node:assert/strict");
// Six zones on a seat's own board: it has seen one tile and knows every zone.
const zones = Array.from({length:6}, (_, i) => {
  const x = i % 3 * 30 + 15, y = Math.floor(i / 3) * 36 + 18;
  return {center:[x - (y >> 1), y], radius:15, core:168, gates:[]};
});
let state = {map:{zones, width:90, height:72, tiles:[{pos:zones[0].center}]}};
const opening = fitFullWorldView();
assert.ok(opening.scale < .25, "this board fits above the floor of the other maps");
for (const {center:[q, r], core} of zones) for (let turn = 0; turn < 12; turn++) {
  const reach = S * SQ3 * Math.sqrt(core), angle = turn * Math.PI / 6;
  const x = MAPW / 2 + (S * SQ3 * (q + r / 2) + reach * Math.cos(angle) - cam.x) * cam.scale;
  const y = MAPH / 2 + (S * 1.5 * r + reach * Math.sin(angle) - cam.y) * cam.scale * .8;
  assert.ok(x > 0 && x < MAPW && y > 0 && y < MAPH, "a zone is outside the opening shot");
}
const settle = () => {
  if (cameraFlight) { const {x, y, scale} = cameraFlight; Object.assign(cam, {x, y, scale}); cameraFlight = null; }
  if (cameraZoom) { applyCameraAnchor(cameraZoom.wx, cameraZoom.wy, cameraZoom.sx, cameraZoom.sy, cameraZoom.scale); cameraZoom = null; }
};
// In over a corner, away to one side, and out again with the pointer there.
for (const every of [1, 4]) for (const still of [false, true]) {
  REDUCED_MOTION_QUERY.matches = still;
  for (let i = 0; i < 9; i++) zoomAt(1.35, 40, 40);
  settle(); assert.ok(cam.scale > 1.5); cam.x += 4000;
  for (let i = 0; i < 24; i++) { zoomAt(1 / 1.35, 1100, 60); if (i % every === 0) settle(); }
  settle(); assert.deepEqual(cam, opening); assert.notEqual(cam, opening);
}
// One notch short of it the zones are in the middle already.
zoomAt(1.35, 40, 40); settle(); zoomAt(1 / 1.3, 1100, 60); settle();
assert.ok(cam.scale > opening.scale && Math.abs(cam.x - opening.x) < 3 * S * SQ3, "the zones are off to one side");
// Any other flat map keeps its floor.
REDUCED_MOTION_QUERY.matches = false;
state = {map:{tiles:[{pos:[0, 0]}, {pos:[80, 0]}]}};
for (let i = 0; i < 24; i++) zoomAt(1 / 1.35); settle();
assert.equal(cam.scale, .25);
"""
        subprocess.run(["node", "-e", script], check=True)


if __name__ == "__main__":
    unittest.main()
