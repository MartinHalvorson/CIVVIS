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


if __name__ == "__main__":
    unittest.main()
