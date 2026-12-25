#!/usr/bin/env python3
"""The tiles in view of the graphics processor's globe, for what goes over them.

With yields shown, or a city's screen open, the page goes over every tile in view
on each frame (`planetGpuMapNearCells`). It worked out six corners for each of some
1,700 and nearly all of them were asked for nothing but a middle and an inradius
("Yields asked every tile for its corners" in docs/VIEWER_SMOOTHNESS.md). These hold
the list to what the canvas's own globe gives (`planetCells`), and hold what is asked
of it to the few tiles that need it.

Without yields it goes over fewer: the edge of what is in sight, the wonders, and what
a selection, a search or a missile asks for (`planetGpuMapOverlayCells`).
"""
import shutil
import subprocess
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from globe_chart_test import SOURCE, between, function  # noqa: E402

WALK = "\n".join([
    between("app_palette.js", "function planetCellInradiusFromCache(", "\n}\n") + "\n}",
    between("app.js", "class PlanetNearCell {", "function planetGpuMapWonderKeys(").rsplit("// The cells the 2D ink", 1)[0],
    *(function("app.js", name) for name in ("planetCellInradius", "buildPlanetNaturalWonderPlacements", "drawPlanetNaturalWonderPerimeters", "drawPlanetVisibilityPerimeter")),
    between("app.js", "const PLANET_SIGHT =", "// Exact sight is a moving shape"),
    r"""
const isNaturalWonder = feature => feature === "peak" || feature === "reef", PLANET_LANE_TILE = 15.6;
const naturalWonderContinues = (tile, next) => next?.feature === tile.feature;
// Each side's own neighbour, as `linkPlanetCells` has them.
for (const cell of PLANET.cells.values()) cell.nbrs = cell.ids.map((id, side) => { const to = cell.ids[(side + 1) % cell.ids.length];
  for (const other of PLANET.cells.values()) if (other !== cell && other.ids.includes(id) && other.ids.includes(to)) return key(other.pos); return null; });
const tiles = state.map.tiles; for (const tile of tiles) TMAP.set(key(tile.pos), tile);
for (const pos of [[3, 4], [4, 4], [30, 7], [61, 2]]) TMAP.get(key(pos)).feature = pos[0] === 61 ? "reef" : "peak";
const wonderKeys = new Set(tiles.filter(tile => tile.feature).map(tile => key(tile.pos))), planetGpuMapWonderKeys = () => wonderKeys;
const map = {cells: [...PLANET.cells.values()], cellKeys: [...PLANET.cells.keys()]};
let worked = 0; { const corners = planetCellCornerPoints; planetCellCornerPoints = (...a) => { worked++; return corners(...a); }; }
const near = frame => planetGpuMapNearCells(map, camera, 1, frame.centerX, frame.centerY);
"""])

FEW = "\n".join([
    *(function("app.js", name) for name in ("flightOrders", "reachTiles", "planetGpuMapOverlayKeys", "planetGpuMapOverlayStanding", "planetGpuMapOverlayCells")),
    r"""
const PLANET_GPU = {map}, SKY_MARKERS = 40, anim = {blasts: []}; let sel = null, interfaceMode = null, matches = new Set(); const mapSearchMatches = () => matches;
let looked = 0; { const get = TMAP.get.bind(TMAP); TMAP.get = name => { looked++; return get(name); }; }
const few = (frame, visible, spectator = false) => planetGpuMapOverlayCells(camera, 1, frame.centerX, frame.centerY, frame.radius, visible, spectator);
const around = (name, steps) => { const seen = new Set([name]); for (let i = 0; i < steps; i++) for (const at of [...seen]) for (const next of PLANET.cells.get(at).nbrs) if (next) seen.add(next); return seen; };
// What the canvas's own way of placing a tile gives for the same names.
const placed = (frame, names) => [...names].map(name => planetCellEntry(TMAP.get(name), camera, 1, frame.centerX, frame.centerY, planetEdge(camera, 1, frame.centerX, frame.centerY))).filter(Boolean);
const names = cells => cells.map(cell => key(cell.tile.pos)).sort().join(" ");
"""])


@unittest.skipUnless(shutil.which("node"), "needs node to run the viewer")
class TilesInView(unittest.TestCase):
    def check_js(self, body: str) -> None:
        done = subprocess.run(["node", "-"], input=SOURCE + WALK + body, text=True, capture_output=True, encoding="utf-8")
        self.assertEqual(done.returncode, 0, done.stderr[-3000:])

    def test_they_are_the_canvas_s_own_and_in_its_order(self):
        self.check_js(r"""
let kept = 0, left = 0, off = 0;
for (let i = 0; i < 60; i++) {
  const frame = look(120 + chance() * 1500, false), mine = near(frame), slack = Math.max(48, frame.radius * 4 / PLANET.frequency);
  const theirs = planetCells(camera, 1, frame.centerX, frame.centerY).filter(({tile, center: {x, y}}) => {
    const there = x >= -slack && x <= MAPW + slack && y >= -slack && y <= MAPH + slack; if (!there && tile.feature) off++; return there || tile.feature; });
  kept += mine.length; left += map.cells.length - mine.length;
  assert.deepEqual(mine.map(cell => key(cell.tile.pos)), theirs.map(cell => key(cell.tile.pos)));
  mine.forEach((cell, at) => {
    const want = theirs[at];
    assert.equal(cell.cell, want.cell); assert.equal(cell.tile, want.tile);
    for (const k of "xyz") assert.ok(Math.abs(cell.center[k] - want.center[k]) < 1e-9);
    assert.ok(Math.abs(planetCellInradius(cell) - planetCellInradius({points: want.points, center: want.center})) < 1e-6);
    assert.deepEqual(cell.points, want.points);
  });
}
assert.ok(kept > 5000 && left > 5000 && off > 5, `${kept} ${left} ${off}`);
""")

    def test_a_chart_is_the_canvas_s_own(self):
        self.check_js(r"""
const frame = look(300, true);
assert.deepEqual(near(frame), planetCells(camera, 1, frame.centerX, frame.centerY));
""")

    def test_corners_are_worked_out_for_those_that_are_asked_and_once(self):
        self.check_js(r"""
const frame = look(260, false), cells = near(frame);
assert.ok(cells.length > 300);
for (const cell of cells) { planetCellInradius(cell); planetCellInradius(cell); }
assert.equal(worked, 0);
const [first] = cells; assert.equal(first.points, first.points); assert.equal(worked, 1);
// A wonder's outline takes its own tiles' and no others; so does where one goes.
const shown = cells.filter(cell => cell.tile.feature).length; assert.ok(shown > 0);
let drawn = null; const planetGpuOverlayQueueWonderEdges = byWeight => { drawn = [...byWeight.values()].flat().length; return true; };
worked = 0; drawPlanetNaturalWonderPerimeters(cells); assert.ok(worked <= shown && drawn > 0, `${worked} ${drawn}`);
worked = 0; buildPlanetNaturalWonderPlacements(cells); assert.equal(worked, 0);
""")

    def test_a_wonder_s_tiles_are_put_together(self):
        self.check_js(r"""
camera = {longitude: 0, latitude: 0, roll: 0, radius: 260, chart: false, solid: null};
const cells = near({centerX: MAPW / 2, centerY: MAPH / 2}), placed = buildPlanetNaturalWonderPlacements(cells);
const together = [...placed].map(([at, {feature, entries}]) => [at, feature, entries.map(entry => key(entry.tile.pos)).sort().join(" ")]);
const [pair] = together.filter(([, , tiles]) => tiles.includes("3,4"));
assert.deepEqual(pair.slice(1), ["peak", "3,4 4,4"]);
const nearest = ["3,4", "4,4"].map(at => cells.find(cell => key(cell.tile.pos) === at)).sort((a, b) => b.center.z - a.center.z)[0];
assert.equal(pair[0], key(nearest.tile.pos));
assert.ok(together.every(([, feature, tiles]) => tiles.split(" ").every(at => TMAP.get(at).feature === feature)));
""")

    def test_the_line_round_what_is_in_sight_is_remembered_until_that_changes(self):
        self.check_js(r"""
let segments = null, asked = 0;
const planetGpuOverlayQueueEdges = byWeight => { segments = [...byWeight.values()].flat(); return true; };
const sees = names => { const set = new Set(names), has = set.has.bind(set); set.has = name => { asked++; return has(name); }; return set; };
const line = (cells, visible) => { segments = []; drawPlanetVisibilityPerimeter(cells, visible); return segments; };
const facing = ({center: [x, y, z]}) => ({longitude: Math.atan2(y, x), latitude: Math.asin(z)});
const plain = (cells, visible) => { const out = []; for (const {tile, cell, points} of cells) if (visible.has(key(tile.pos))) cell.nbrs.forEach((across, side) => {
  if (across && visible.has(across)) return; const a = points[side], b = points[(side + 1) % points.length]; out.push([a.x, a.y, b.x, b.y]); }); return out; };
const some = sees(["3,4", "4,4", "3,5"]), one = sees(["3,4"]);
camera = {longitude: 0, latitude: 0, roll: 0, radius: 260, chart: false, solid: null};
const at = {centerX: MAPW / 2, centerY: MAPH / 2}; let cells = near(at);
assert.equal(line(cells, some).length, 8); assert.deepEqual(segments, plain(cells, some)); assert.ok(asked > cells.length);
// The globe turns under it: the same sides, where they are now. Only what has come into view is asked for.
const had = new Set(cells.map(cell => cell.cell));
camera = {...camera, longitude: .2}; cells = near(at); const fresh = cells.filter(cell => !had.has(cell.cell)).length; asked = 0; worked = 0;
const turned = line(cells, some).slice(); assert.ok(fresh > 0 && fresh < cells.length / 4); assert.deepEqual([asked, worked], [fresh, 3]);
asked = 0; line(cells, some); assert.equal(asked, 0); assert.deepEqual(turned, plain(cells, some));
// Another view, or the same one grown.
assert.equal(line(cells, one).length, 4); assert.deepEqual(segments, plain(cells, one));
const other = sees(["30,7"]); camera = {...camera, ...facing(PLANET.cells.get("30,7"))}; cells = near(at);
assert.equal(line(cells, other).length, 4); assert.deepEqual(segments, plain(cells, other));   // as many tiles, elsewhere
camera = {...camera, longitude: .2, latitude: 0}; cells = near(at);
one.add("4,4"); assert.equal(line(cells, one).length, 6); assert.deepEqual(segments, plain(cells, one));
assert.equal(line(cells, sees([])).length, 0);
// Where a map ends there is nothing across a side, and the line runs there too.
const edge = PLANET.cells.get("4,4"); edge.nbrs[edge.nbrs.indexOf("3,4")] = null; assert.equal(line(cells, sees(["3,4", "4,4"])).length, 7);
""")

    def test_without_yields_it_is_the_edge_of_sight_on_the_stage_and_every_wonder(self):
        self.check_js(FEW + r"""
let kept = 0, left = 0, off = 0;
for (let i = 0; i < 60; i++) {
  const frame = look(120 + chance() * 1500, false), slack = Math.max(48, frame.radius * 4 / PLANET.frequency);
  const visible = around(map.cellKeys[Math.floor(chance() * map.cells.length)], 2 + i % 5), mine = few(frame, visible);
  const edge = [...visible].filter(name => PLANET.cells.get(name).nbrs.some(next => !next || !visible.has(next)));
  const all = placed(frame, new Set([...wonderKeys, ...edge])), theirs = all.filter(({tile, center: {x, y}}) => {
    const there = x >= -slack && x <= MAPW + slack && y >= -slack && y <= MAPH + slack; if (!there && tile.feature) off++; return there || tile.feature; });
  kept += mine.length; left += all.length - theirs.length;
  assert.equal(names(mine), names(theirs));
  mine.forEach((cell, at) => {
    const want = theirs.find(other => other.tile === cell.tile);
    assert.ok(!at || mine[at - 1].center.z <= cell.center.z); assert.equal(cell.cell, want.cell);
    for (const k of "xyz") assert.ok(Math.abs(cell.center[k] - want.center[k]) < 1e-9);
    assert.ok(Math.abs(planetCellInradius(cell) - planetCellInradius({points: want.points, center: want.center})) < 1e-6);
    assert.deepEqual(cell.points, want.points);
  });
  assert.equal(names(few(frame, visible, true)), names(placed(frame, wonderKeys)));   // nobody's sight: the wonders alone
}
assert.ok(kept > 200 && left > 100 && off > 5, `${kept} ${left} ${off}`);
""")

    def test_what_is_asked_for_is_there_wherever_it_is(self):
        self.check_js(FEW + r"""
camera = {longitude: 0, latitude: 0, roll: 0, radius: 3000, chart: false, solid: null};
const frame = {centerX: MAPW / 2, centerY: MAPH / 2, radius: 3000}, nobody = new Set();
const facing = map.cellKeys.filter(name => PLANET.cells.get(name).center[0] > .1), away = map.cellKeys.find(name => PLANET.cells.get(name).center[0] < -.2);
const [on] = [...facing].sort((a, b) => PLANET.cells.get(b).center[0] - PLANET.cells.get(a).center[0]), wide = facing.filter(name => PLANET.cells.get(name).center[0] < .8 && !wonderKeys.has(name));
const at = name => name.split(",").map(Number), before = names(few(frame, nobody)), [unit, reach, shot, from, hit, found, other] = wide;
const has = () => names(few(frame, nobody)).split(" ").filter(name => !before.split(" ").includes(name)).sort();
assert.deepEqual(has(), []);
sel = {id: 9, pos: at(unit), reachable: [at(reach), at(on), at(away)]};
state.legal_actions = [{unit: 9, type: "ranged", target: at(shot)}, {unit: 8, type: "ranged", target: at(other)}, {unit: 9, type: "move", target: at(other)}];
assert.deepEqual(has(), [unit, reach, on, shot].sort());
sel = null; anim.blasts = [{pos: at(hit), from: at(from)}]; assert.deepEqual(has(), [hit, from].sort());
anim.blasts = []; matches = new Set([found]); assert.deepEqual(has(), [found]);
// Asked for twice, or on the edge of sight too, it is there once; and nothing asked for stays behind.
const sight = new Set([on, found]); matches = new Set([found, on]); sel = {id: 9, pos: at(on)};
const cells = names(few(frame, sight)).split(" "); assert.equal(new Set(cells).size, cells.length); assert.ok(cells.includes(on) && cells.includes(found));
matches = new Set(); sel = null; assert.deepEqual(names(few(frame, sight)).split(" ").filter(name => sight.has(name)), [on]);
""")

    def test_without_yields_a_chart_is_the_canvas_s_own(self):
        self.check_js(FEW + r"""
const visible = around("4,4", 4), edge = [...visible].filter(name => PLANET.cells.get(name).nbrs.some(next => !next || !visible.has(next)));
assert.ok(!wonderKeys.has("12,5") && !visible.has("12,5")); let kept = 0, asked = 0;
for (let i = 0; i < 40; i++) {
  const frame = look(300 + i * 12, true); matches = new Set(i % 2 ? ["12,5", edge[0]] : []);
  const mine = few(frame, visible), theirs = placed(frame, new Set([...wonderKeys, ...edge, ...matches]));
  kept += mine.length; asked += mine.some(cell => key(cell.tile.pos) === "12,5"); assert.deepEqual(mine, theirs.sort((a, b) => a.center.z - b.center.z));
}
assert.ok(kept > 50 && asked > 1, `${kept} ${asked}`);
""")

    def test_its_tiles_are_looked_up_once_until_something_changes(self):
        self.check_js(FEW + r"""
const frame = look(400, false), visible = around("4,4", 3); few(frame, visible); assert.ok(looked > 10);
looked = 0; camera = {...camera, longitude: camera.longitude + .1}; few(frame, visible); assert.equal(looked, 0);
const other = around("30,7", 2); few(frame, other); assert.ok(looked > 5);
// A new state brings new tiles.
camera = {longitude: 0, latitude: 0, roll: 0, radius: 260, chart: false, solid: null}; const at = {centerX: MAPW / 2, centerY: MAPH / 2, radius: 260};
few(at, visible); state = {...state}; const fresh = {...TMAP.get("3,4"), fresh: true}; TMAP.set("3,4", fresh);
assert.equal(few(at, visible).find(cell => key(cell.tile.pos) === "3,4").tile, fresh);
""")


if __name__ == "__main__":
    unittest.main()
