"use strict";

// A world that is a Möbius strip: a long band with a half twist in it, and
// ground of its own on both sides. Loaded ahead of the renderer, which asks
// these for the band in three dimensions and draws the unrolled sheet as it
// draws any flat map.
//
// "the mobius strip map right now appears transparent. same map front and
// back. this should not be the case. should be 2 sided. also, this map should
// be wider than a normal map because of the mobius strip setup" (operator,
// 2026-12-23). Before that: "The mobius strip should have the vertical section
// 'closest' to the viewer. have the twist at the backside. we should also have
// a 'flip' section that twists the mobius strip inside out to see the
// backside. should be able to flip continuosly to go back and forth"
// (2026-12-06), and "the minimap should be the 3d visualization of the mobius
// strip. players should be able to swap to that if they want" (2026-12-03).
//
// The half twist joins the two sides into one: once round the band is the back
// of it, behind where you began, and twice round is home. So the world is a
// sheet two laps long that wraps east to west like any flat world
// (`Topology::Mobius`; 90×25 for four players, where flat is 60×38), and
// column c has column c + MOBIUS_W / 2 behind it, upside down. The band is
// opaque: of the two tiles at a place, the one facing the viewer is drawn.

// The strip the page is holding: its rows and its columns, both sides, or zero
// when the world is anything else.
let MOBIUS_H = 0, MOBIUS_W = 0;
const MOBIUS_MAIN_STORAGE_KEY = "civvis.mobius.main-strip";
let MOBIUS_MAIN_STRIP = (() => {
  try { return localStorage.getItem(MOBIUS_MAIN_STORAGE_KEY) !== "0"; } catch (_) { return true; }
})();
let MOBIUS_WORLD = null;

function mobiusMap(st) {
  return st?.map?.shape === "mobius";
}
// Called wherever the page takes up a state's tiles.
function mobiusSync(st) {
  const strip = mobiusMap(st);
  MOBIUS_H = strip ? st.map.height : 0;
  MOBIUS_W = strip ? st.map.width : 0;
  const world = strip ? `${st.seed ?? ""}|${MOBIUS_W}x${MOBIUS_H}` : null;
  if (world !== MOBIUS_WORLD) {
    // A new world starts the right way up.
    MOBIUS_WORLD = world;
    mobiusRollStop();
    mobiusZoom = 1;
    mobiusStripPitch = MOBIUS_STRIP_ELEVATION;
    mobiusStripRoll = mobiusRollTarget = 0;
    mobiusStripHits.mini = mobiusStripHits.main = null;
    mobiusMiniAnchor = mobiusMiniLastTick = null;
    mobiusMiniElapsed = 0;
    if (!strip) {
      mobiusStripPools.mini.length = mobiusStripPools.main.length = 0;
      mobiusStripShown.mini.length = mobiusStripShown.main.length = 0;
      mobiusStripGeometry = {tiles:null, w:0, h:0, s:0, count:0, cells:null};
    }
    mobiusSyncFlipControl();
  }
}

// ---------------------------------------------------------- once round it
// One lap of the band in the renderer's map space: one side of the world.
function mobiusLap() { return MOBIUS_W * S * SQ3 / 2; }
function mobiusSouthY() { return S * 1.5 * (MOBIUS_H - 1); }
// The copy of a map x nearest the camera, round both sides.
function mobiusNearX(x) {
  const round = 2 * mobiusLap();
  return x + Math.round((cam.x - x) / round) * round;
}
// The same picture with the camera reading the other side. What is behind a
// place is a lap on and upside down, so a camera moved there on a band rolled
// half a turn sees exactly what it saw.
function mobiusCameraLaps(turns) {
  if (!turns) return;
  cam.x += turns * mobiusLap();
  if (turns & 1) cam.y = mobiusSouthY() - cam.y;
  mobiusStripRoll += turns * Math.PI; mobiusRollTarget += turns * Math.PI;
}
// On the 3D strip, going to a place that is nearer through the band than round
// it: the band turns over on the way. Returns the copy of `x` to go to.
function mobiusFace(x) {
  const away = mobiusNearX(x) - cam.x;
  if (Math.abs(away) > mobiusLap() / 2 + 3 * S) {
    const upright = mobiusRollTarget;
    mobiusCameraLaps(Math.sign(away));
    mobiusRollTo(upright);
  }
  return mobiusNearX(x);
}

// ------------------------------------------------------------- the 3D strip
// The band is a circular ring seen from in front and a little above. Across the
// front and round both sides it stands upright, a wall facing the viewer with
// north at the top and east to the right, so the ground nearest the viewer
// reads as the flat map does. The whole half twist is taken up behind. The map
// slides along it like a belt: on the main map the camera's ground is always
// at the front; in the minimap its footprint moves with the tiles.
//
// Flip shows the back without going round: every slice of the band rolled half
// a turn about the band's own middle line, which puts the band back where it
// was with its other side to the viewer. That side has its own ground, the
// right way up.
// Keep the half-width smaller than the bend radius. Even when Flip lays the
// front flat, its inner edge stays clear of the axis.
const MOBIUS_STRIP_HALF_WIDTH = 0.9;
const MOBIUS_STRIP_ELEVATION = 36 * Math.PI / 180;
let mobiusZoom = 1;  // Relative to the fitted band, independent of flat-map scale.
// The share of each half of the ring, from the front, that stands upright
// before the twist begins.
const MOBIUS_STRIP_UPRIGHT = 0.36;
// Two laps: one side of the world and then the other.
const MOBIUS_MINI_LOOP_MS = 72000;
const MOBIUS_MINI_ROCK = 4 * Math.PI / 180;
const MOBIUS_MINI_PAINT_MS = 1000 / 30;
const MOBIUS_MINI_PAINT_SHARE = 0.08;
// Flip is a spring on the roll, so presses in quick succession run on into
// each other; holding the button turns the band over and over at a steady
// rate until it is let go, when it settles on the next side round.
const MOBIUS_ROLL_SPRING = 7 / 1000;        // per ms
const MOBIUS_ROLL_HELD_RATE = Math.PI / 1100;
const MOBIUS_ROLL_HOLD_MS = 380;
// A drag up or down the main map's strip rolls it: this many pixels of drag
// for a half turn.
const MOBIUS_ROLL_DRAG_PX = 260;
let mobiusStripPitch = MOBIUS_STRIP_ELEVATION;
let mobiusStripRoll = 0, mobiusRollTarget = 0, mobiusRollSpeed = 0;
let mobiusRollFrame = 0, mobiusRollLast = null, mobiusRollHeld = false;
// A pointy hex uses only the half-columns to its left, centre and right.
const MOBIUS_CORNER_COL = [1, 1, 0, -1, -1, 0];
const MOBIUS_CORNER_ROW = [-.5, .5, 1, .5, -.5, -1];
let mobiusStripHits = {mini:null, main:null};
// Every cell as last projected, and those of them that face the viewer.
const mobiusStripPools = {mini:[], main:[]}, mobiusStripShown = {mini:[], main:[]};
let mobiusStripGeometry = {tiles:null, w:0, h:0, s:0, count:0, cells:null};
// The band where nobody has been: blank, and as opaque as the rest of it.
const MOBIUS_BLANK = "#313b46";
let mobiusShadeCache = new Map();
const mobiusExtentCache = new Map();
const MOBIUS_EMPTY_MAP = new Map();
let mobiusStateCache = {state:null, units:null, cities:null, camps:null};
let mobiusMiniFrame = 0, mobiusMiniLastTick = null, mobiusMiniElapsed = 0;
let mobiusMiniAnchor = null, mobiusMiniLastPaint = 0, mobiusMiniPaintCost = 0;

function mobiusMainIsStrip() {
  return !!MOBIUS_H && MOBIUS_MAIN_STRIP;
}
function mobiusShade(color, light) {
  const step = Math.max(0, Math.min(24, Math.round(light * 24)));
  let bucket = mobiusShadeCache.get(color);
  if (!bucket) {
    if (mobiusShadeCache.size > 256) mobiusShadeCache = new Map();
    bucket = new Array(25);
    mobiusShadeCache.set(color, bucket);
  }
  let shaded = bucket[step];
  if (shaded === undefined) {
    shaded = typeof color === "string" && color[0] === "#" && color.length === 7
      ? shade(color, step / 24) : color;
    bucket[step] = shaded;
  }
  return shaded;
}
// Each tile's half-column and row height, kept across turns while the
// strip's tile layout stays the same (refreshes tile references in place).
// Places with no tile yet follow the tiles, as blanks.
function mobiusStripCells(tiles) {
  const g = mobiusStripGeometry;
  const fits = g.cells && g.w === MOBIUS_W && g.h === MOBIUS_H && g.s === S;
  if (fits && g.tiles === tiles) return g.cells;
  if (fits && g.count === tiles.length) {
    let same = true;
    for (let i = 0; i < tiles.length; i++) {
      const t = tiles[i], pos = g.cells[i].pos;
      if (!t || t.pos[0] !== pos[0] || t.pos[1] !== pos[1]) { same = false; break; }
    }
    if (same) {
      for (let i = 0; i < tiles.length; i++) g.cells[i].tile = tiles[i];
      g.tiles = tiles;
      return g.cells;
    }
  }
  const cell = (tile, pos) => ({tile, pos, k:key(pos), col:2 * pos[0] + pos[1], y:1.5 * S * pos[1]});
  const cells = tiles.map(tile => cell(tile, tile.pos));
  if (cells.length < MOBIUS_W * MOBIUS_H) {
    const known = new Set(cells.map(({k}) => k));
    for (let row = 0; row < MOBIUS_H; row++) for (let col = 0; col < MOBIUS_W; col++) {
      const blank = cell(null, [col - Math.floor(row / 2), row]);
      if (!known.has(blank.k)) cells.push(blank);
    }
  }
  mobiusStripGeometry = {tiles, w:MOBIUS_W, h:MOBIUS_H, s:S, count:tiles.length, cells};
  return cells;
}
// How far the band is turned about its own middle line, `round` radians on
// from the front: a quarter turn, upright, across the front and both sides,
// and the half twist all taken up behind. Past half a lap either way it goes
// on a half turn for every lap, which is the other side of the band: a point a
// lap on with its across reversed is the same place, facing the other way.
function mobiusStripTwist(round, roll = mobiusStripRoll) {
  const laps = Math.round(round / (2 * Math.PI));
  const near = round - laps * 2 * Math.PI;
  const share = Math.abs(near) / Math.PI;
  const into = Math.max(0, (share - MOBIUS_STRIP_UPRIGHT) / (1 - MOBIUS_STRIP_UPRIGHT));
  // Steepest at the very back, and nothing at all where the upright part
  // ends, so the band leaves the wall without a crease.
  const lean = (1 - Math.cos(into * Math.PI / 2)) * Math.sign(near);
  return Math.PI / 2 + lean * Math.PI / 2 + laps * Math.PI + roll;
}
// The rows' half span in map space, from the middle row to either long edge.
function mobiusStripHalfSpan() {
  return S * 1.5 * MOBIUS_H / 2;
}
// A point of the band in ring units: across is +1 on the north edge.
function mobiusStripModel(round, across, roll, out) {
  const twist = mobiusStripTwist(round, roll);
  const lean = MOBIUS_STRIP_HALF_WIDTH * across;
  const reach = 1 + lean * Math.cos(twist);
  out[0] = reach * Math.sin(round);
  out[1] = -reach * Math.cos(round);
  out[2] = lean * Math.sin(twist);
  return out;
}
// Extrema lie on the boundary because each transverse line is straight.
// Fit the actual pose, including the twist, instead of leaving the room
// needed for every possible roll empty while the world is turning.
function mobiusStripExtent(pitch) {
  const roll = mobiusStripRoll % Math.PI;
  const keyed = Math.round(pitch * 1e4) + "|" + Math.round(roll * 1e4);
  let extent = mobiusExtentCache.get(keyed);
  if (extent) return extent;
  const sin = Math.sin(pitch), cos = Math.cos(pitch), point = [0, 0, 0];
  let wide = 0, top = -Infinity, bottom = Infinity;
  for (let step = 0; step < 192; step++) {
    mobiusStripModel(2 * Math.PI * step / 96, 1, roll, point);
    const up = point[1] * sin + point[2] * cos;
    wide = Math.max(wide, Math.abs(point[0]));
    top = Math.max(top, up); bottom = Math.min(bottom, up);
  }
  extent = {wide, top, bottom};
  if (mobiusExtentCache.size > 400) mobiusExtentCache.clear();
  mobiusExtentCache.set(keyed, extent);
  return extent;
}
function mobiusStripFrame(width, height, zoom, pitch) {
  const extent = mobiusStripExtent(pitch);
  const sin = Math.sin(pitch), cos = Math.cos(pitch);
  const pad = Math.min(32, .05 * Math.min(width, height));
  const fit = Math.min((width - 2 * pad) / (2 * extent.wide),
                       (height - 2 * pad) / (extent.top - extent.bottom));
  const scale = Math.max(1, fit * zoom);
  const lap = mobiusLap(), middle = mobiusSouthY() / 2, halfSpan = mobiusStripHalfSpan();
  // Equal distances on the sheet have equal scale at the upright front.
  // Ease the extra circumference into the return curve. This is periodic
  // and strictly monotone, so no column can reverse or skip the seam.
  const rate = Math.min(1, MOBIUS_STRIP_HALF_WIDTH * lap / (2 * Math.PI * halfSpan));
  const frame = {cx:width / 2, cy:height / 2, scale, pitch, sin, cos, lap, middle, halfSpan, rate};
  const center = (extent.top + extent.bottom) / 2;
  const focus = Math.min(1, (zoom - 1) / .8);
  const row = Math.max(0, Math.min(2 * middle, cam.y));
  const up = -sin + (middle - row) / halfSpan * MOBIUS_STRIP_HALF_WIDTH *
    Math.cos(pitch - mobiusStripRoll);
  frame.cy += scale * (center + (up - center) * focus);
  return frame;
}
// A map-space point on the band, `phase` radians of it past the front.
function mobiusStripPoint(frame, phase, x, y, out) {
  const round = 2 * Math.PI * x / frame.lap - phase;
  mobiusStripModel(round + (frame.rate - 1) * Math.sin(round),
                   (frame.middle - y) / frame.halfSpan, mobiusStripRoll, out);
  const px = out[0], py = out[1], pz = out[2];
  out[0] = frame.cx + frame.scale * px;
  out[1] = frame.cy - frame.scale * (py * frame.sin + pz * frame.cos);
  out[2] = py * frame.cos - pz * frame.sin;       // further is larger
  return out;
}
// Each half-column is a straight ruling. Project two points on it once,
// then interpolate every tile and shared corner on that line, round both
// sides and one half-column past each end.
const mobiusColumns = [];
function mobiusProjectColumns(frame, phase) {
  const a = [0, 0, 0], b = [0, 0, 0];
  for (let i = 0; i <= 2 * MOBIUS_W + 1; i++) {
    const x = (i - 1) * S * SQ3 / 2;
    mobiusStripPoint(frame, phase, x, 0, a);
    mobiusStripPoint(frame, phase, x, frame.halfSpan, b);
    const c = mobiusColumns[i] ||= {};
    c.x = a[0]; c.y = a[1]; c.z = a[2];
    c.dx = (b[0] - a[0]) / frame.halfSpan;
    c.dy = (b[1] - a[1]) / frame.halfSpan;
    c.dz = (b[2] - a[2]) / frame.halfSpan;
  }
}
// Normal from the projected along/across tangents. Depth is in ring units,
// so put it on the same scale as x and y before taking their cross product.
// `facing` is the cosine toward the viewer: zero edge on, and below it for a
// tile on the side that is turned away, whose place another tile has.
function mobiusProjectCell(cell, entry, scale) {
  const mid = cell.col + 1, c = mobiusColumns[mid], y = cell.y;
  entry.cell = cell;
  entry.x = c.x + c.dx * y; entry.y = c.y + c.dy * y; entry.depth = c.z + c.dz * y;
  const points = entry.points;
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
  for (let i = 0; i < 6; i++) {
    const col = mobiusColumns[mid + MOBIUS_CORNER_COL[i]], row = y + S * MOBIUS_CORNER_ROW[i];
    const px = col.x + col.dx * row, py = col.y + col.dy * row;
    points[2 * i] = px;
    points[2 * i + 1] = py;
    if (px < minX) minX = px;
    if (px > maxX) maxX = px;
    if (py < minY) minY = py;
    if (py > maxY) maxY = py;
  }
  entry.minX = minX; entry.maxX = maxX; entry.minY = minY; entry.maxY = maxY;
  const left = mobiusColumns[mid - 1], right = mobiusColumns[mid + 1];
  const tx = right.x - left.x + (right.dx - left.dx) * y;
  const ty = right.y - left.y + (right.dy - left.dy) * y;
  const tz = (right.z - left.z + (right.dz - left.dz) * y) * scale;
  const nx = ty * c.dz * scale - tz * c.dy, ny = tz * c.dx - tx * c.dz * scale;
  const nz = tx * c.dy - ty * c.dx;
  entry.facing = nz / Math.max(1e-9, Math.hypot(nx, ny, nz));
}
function mobiusStripPhase() {
  return 2 * Math.PI * cam.x / mobiusLap();
}
// An upright symbol must fit inside the projected tile even at a fold.
// Measure the distance to the nearest of the six edge lines.
function mobiusMarkRadius(entry) {
  let radius = Infinity;
  const pts = entry.points;
  for (let i = 0, j = 10; i < 12; j = i, i += 2) {
    const dx = pts[i] - pts[j], dy = pts[i + 1] - pts[j + 1];
    const area = (entry.x - pts[j]) * dy - (entry.y - pts[j + 1]) * dx;
    radius = Math.min(radius, area * area / Math.max(1e-9, dx * dx + dy * dy));
  }
  return Math.sqrt(radius);
}
function mobiusHexPath(context, pts) {
  context.beginPath();
  context.moveTo(pts[0], pts[1]);
  for (let i = 2; i < 12; i += 2) context.lineTo(pts[i], pts[i + 1]);
  context.closePath();
}
function mobiusDrawEdges(context, tile, pts, size) {
  if (isWater(tile)) return;
  for (let i = 0; i < 6; i++) {
    if (!tile.river_edges?.[i] && !tile.cliff_edges?.[i]) continue;
    const neighbor = nbrTile(tile.pos, DIRS[i]);
    if (!neighbor) continue;
    const cliff = isCoastalCliffEdge(tile, neighbor);
    if (!(cliff ? tile.cliff_edges?.[i] : tile.river_edges?.[i])) continue;
    const [a, b] = EDGE_CORNERS[i];
    context.beginPath();
    context.moveTo(pts[2 * a], pts[2 * a + 1]);
    context.lineTo(pts[2 * b], pts[2 * b + 1]);
    context.lineWidth = Math.max(1, size * .11);
    context.strokeStyle = cliff ? "#dac59b" : "#64c2db";
    context.stroke();
  }
}
function mobiusDrawMark(entry, radius, detail) {
  const {tile, k} = entry.cell;
  cx.save();
  cx.translate(entry.x, entry.y);
  const scale = radius / (S * SQ3 / 2);
  cx.scale(scale, scale);
  if (detail && radius >= 12)
    drawPlanetStrategicMark(tile, k, detail.cities, detail.camps, detail.buildings);
  else drawStrategicTerrainMark(tile, 0, 0);
  cx.restore();
}
// Contaminated land in the colours the flat map gives it (app_launches.js), on
// the hex just painted: burnt, glowing, and rimmed where it is big enough.
function mobiusPaintFallout(context, presence, light, size) {
  context.globalAlpha = .55 * presence;
  context.fillStyle = mobiusShade(FALLOUT_CHAR, light); context.fill();
  context.globalAlpha = .62 * presence;
  context.fillStyle = mobiusShade(FALLOUT_ACID, Math.min(1, light + .25)); context.fill();
  if (size >= 5) {
    context.globalAlpha = .8 * presence;
    context.strokeStyle = FALLOUT_RIM; context.lineWidth = Math.min(2, size * .1); context.stroke();
  }
  context.globalAlpha = 1;
}
// Strikes on the band: the film the other maps play, at the places that face
// the viewer with no nearer part of the band in front of them. A missile with
// one end round the back would have to fly through the band, so it is left to
// its blast.
function mobiusDrawBlasts(now) {
  if (!anim.blasts.length) return;
  const mainHits = mobiusStripHits.main;
  if (!mainHits) return;
  const cells = mainHits.byKey || (mainHits.byKey = new Map(mainHits.drawn.map(entry => [entry.cell.k, entry])));
  const shown = pos => {
    const entry = pos && cells.get(key(pos));
    return entry && mobiusStripCellAt("main", entry.x, entry.y) === entry.cell ? entry : null;
  };
  for (const b of anim.blasts) {
    const to = shown(b.pos), e = (now - b.t0) / b.dur;
    b.screen = null; b.screenReach = null;
    if (!to) continue;
    const inradius = Math.max(1, (to.maxX - to.minX + to.maxY - to.minY) / 4.4);
    cx.save();
    if (e < 0) {
      const from = shown(b.from);
      if (from) drawMissileArc({x: from.x, y: from.y}, {x: to.x, y: to.y}, 1 - (b.t0 - now) / b.flight, b.thermo, 1,
                               Math.max(.5, Math.min(1.4, inradius / 8)));
    } else {
      const reach = 2 * inradius * (b.radius + .5);
      b.screen = [to.x * DPR, to.y * DPR]; b.screenReach = reach * DPR;
      drawPlanetStrategicBlast(b, to.x, to.y, reach, e, inradius);
    }
    cx.restore();
  }
  drawNuclearFlash(now);
}
function mobiusFlag(entry, radius, city, slot) {
  const r = radius * (city ? .48 : .75);
  return {x:entry.x + r * slot.x, y:entry.y + r * slot.y + (city ? radius * .36 : 0), r:r * slot.r};
}
// Paint the strip. `into` is "mini" or "main": the cells are kept for a click
// or the pointer to be read against.
function mobiusStripPaint(context, width, height, into, zoom = 1,
                          phase = mobiusStripPhase(), pitch = mobiusStripPitch, focus = null) {
  const frame = mobiusStripFrame(width, height, zoom, pitch);
  if (focus) {
    // The turn of the band brings the tile to the front. Keep the flag
    // itself in the middle, even in a city, a stack or a zoomed-out view.
    const [q, row] = focus.pos, k = key(focus.pos);
    const stack = state.units.filter(u => key(u.pos) === k);
    const city = state.cities.some(c => key(c.pos) === k);
    const entry = {points:[]};
    mobiusProjectColumns(frame, phase);
    mobiusProjectCell({col:2 * q + row, y:1.5 * S * row}, entry, frame.scale);
    const slot = unitStackSlots(stack.length)[stack.indexOf(focus)] || UNIT_STACK_SINGLE_SLOT;
    const flag = mobiusFlag(entry, mobiusMarkRadius(entry), city, slot);
    frame.cx += width / 2 - flag.x;
    frame.cy += height / 2 - flag.y;
  }
  const point = [0, 0, 0];
  // The one edge a strip has, all the way round twice, as a faint line under
  // everything: the shape is there before any of it has been found. It runs
  // just clear of the hexes' tips, which would cut it into dashes.
  context.save();
  context.lineWidth = into === "main" ? 1.4 : 0.8;
  context.strokeStyle = "rgba(255,232,170,.26)";
  context.beginPath();
  for (let step = 0; step <= 192; step++) {
    mobiusStripPoint(frame, phase, 2 * frame.lap * step / 192, frame.middle - frame.halfSpan - S * .12, point);
    step ? context.lineTo(point[0], point[1]) : context.moveTo(point[0], point[1]);
  }
  context.stroke();
  context.restore();

  const visible = typeof tileSight === "function"
    ? tileSight().turnVisible
    : new Set((state.turn_visible || state.visible || []).map(key));
  if (mobiusStateCache.state !== state) {
    const cachedUnits = new Map(), cachedCities = new Map();
    for (const unit of state.units || []) {
      const k = key(unit.pos);
      let list = cachedUnits.get(k);
      if (!list) { list = []; cachedUnits.set(k, list); }
      list.push(unit);
    }
    for (const city of state.cities || []) cachedCities.set(key(city.pos), city);
    mobiusStateCache = {
      state,
      units: cachedUnits,
      cities: cachedCities,
      camps: new Set((state.camps || []).map(key)),
      worked: null,
      buildings: null,
    };
  }
  const units = mapLens === "empire" ? MOBIUS_EMPTY_MAP : mobiusStateCache.units;
  const cities = mobiusStateCache.cities;
  const cells = mobiusStripCells(state.map.tiles), count = cells.length;
  const pool = mobiusStripPools[into], drawn = mobiusStripShown[into];
  while (pool.length < count)
    pool.push({cell:null, points:new Float64Array(12), x:0, y:0, depth:0, facing:0, minX:0, maxX:0, minY:0, maxY:0});
  if (pool.length > count) pool.length = count;
  mobiusProjectColumns(frame, phase);
  drawn.length = 0;
  for (let idx = 0; idx < count; idx++) {
    mobiusProjectCell(cells[idx], pool[idx], frame.scale);
    if (pool[idx].facing > 0) drawn.push(pool[idx]);
  }
  drawn.sort((a, b) => b.depth - a.depth);
  const tint = TERRITORY_TINT_SCALE;
  const main = into === "main", size = frame.scale * MOBIUS_STRIP_HALF_WIDTH * S / frame.halfSpan;
  const lens = main && mapLens, empire = lens === "empire";
  const sites = lens === "settler" ? settlerLensSites() : null;
  const thematic = lens && !empire && !sites ? mapLensContext(state.map.tiles) : null;
  const matches = main && mapSearchMatches();
  const pins = main && !empire && tacks.length ? new Set(tacks.map(key)) : null;
  const worked = main && SHOW_YIELDS
    ? (mobiusStateCache.worked || (mobiusStateCache.worked = planetWorkedTileSet(state.cities)))
    : null;
  const labels = [];
  const detail = main && size >= 12 && !lens ? {
    cities, camps: mobiusStateCache.camps,
    buildings: mobiusStateCache.buildings || (mobiusStateCache.buildings = districtBuildingsByTile()),
  } : null;
  context.save();
  context.lineJoin = "round";
  for (const entry of drawn) {
    const {tile, k} = entry.cell;
    const {x, y, points, facing} = entry;
    if (x < -4 * size || x > width + 4 * size || y < -4 * size || y > height + 4 * size) continue;
    const near = Math.max(0, Math.min(1, (1 - entry.depth) / 2));
    const seen = !tile || visible.has(k);
    const light = (.4 + .36 * facing + .42 * near) * (seen ? 1 : .5);
    mobiusHexPath(context, points);
    if (!tile) {
      context.fillStyle = mobiusShade(MOBIUS_BLANK, light);
      context.fill();
      continue;
    }
    const ground = empire ? (isWater(tile) ? "#173846" : "#687068") : tileGroundColor(tile);
    context.fillStyle = mobiusShade(ground, light);
    context.fill();
    if (tile.owner != null) {
      const minor = ownerIsCityState(tile.owner);
      context.globalAlpha = tint * (empire ? (minor ? .055 : .45)
        : minor ? MAP_CIV_HIERARCHY.minimapCityState : MAP_CIV_HIERARCHY.minimapMajor);
      context.fillStyle = mobiusShade(cityBannerColor(tile.owner), light);
      context.fill();
      context.globalAlpha = 1;
    }
    const fallout = tile.fallout_until && !empire ? falloutStrength(tile) : 0;
    if (fallout) mobiusPaintFallout(context, falloutPresence(fallout), light, size);
    if (main && size >= 5) {
      const style = thematic && lensTileStyle(tile, thematic);
      if (style) {
        context.fillStyle = style.fill; context.globalAlpha = style.alpha;
        context.fill(); context.globalAlpha = 1;
      }
      const highlight = matches.has(k);
      context.strokeStyle = highlight ? "#ffe296" : SHOW_GRID ? "rgba(255,246,222,.35)" : "rgba(3,12,16,.18)";
      context.lineWidth = highlight ? 2 : SHOW_GRID ? 1 : .55;
      context.stroke();
      if (!empire && (tile.river || tile.cliff_edges?.some(Boolean)))
        mobiusDrawEdges(context, tile, points, size);
    }
    const city = cities.get(k), stack = units.get(k), pin = pins?.has(k);
    if (facing < .12) continue;
    const mark = main && !lens && size >= 7 && (detail || tile.feature || tile.hills || tile.terrain === "mountain");
    if (!city && !stack && !mark && !sites && !pin && !worked) continue;
    const radius = mobiusMarkRadius(entry);
    if (main && radius < 1.5) continue;
    if (sites) {
      const site = sites.sites.get(k), scale = Math.max(.62, Math.min(1.15, radius / 12));
      const trace = () => mobiusHexPath(context, points);
      if (site) drawSettlerLensSite(trace, site, sites, scale, [x, y, Math.min(5.2, radius * .4)]);
      else if (!isWater(tile)) outlineSettlerLensTile(trace, SETTLER_LENS_STYLES.blocked, scale);
    }
    if (mark && radius >= 4 && !city && !stack) {
      context.globalAlpha = Math.min(1, (radius - 4) / 2) * (seen ? 1 : .5);
      mobiusDrawMark(entry, radius, detail);
      context.globalAlpha = 1;
    }
    if (city) {
      const minor = ownerIsCityState(city.owner);
      const r = Math.max(1.2, radius * (minor ? .65 : .9));
      const fill = cityBannerColor(city.owner), ink = minor ? pcol2(city.owner) : "#f8edca";
      if (!drawPlanetMiniCityStamp(context, x, y, r, fill, ink, minor, city.is_capital))
        drawCityIcon(context, x, y, r, fill, ink, minor, city.is_capital);
      if (main && radius >= 22 && entry.depth < 0) labels.push({city, x, y, radius, depth: entry.depth});
    }
    const focused = focus && stack?.includes(focus);
    if (stack && seen && (!city || (main && radius >= 12) || focused)) {
      if (main && (radius >= 5 || focused)) {
        const slots = unitStackSlots(stack.length);
        for (let i = 0; i < stack.length; i++) {
          const flag = mobiusFlag(entry, radius, city, slots[i]);
          drawPlanetUnitFlag(stack[i], flag.x, flag.y, flag.r, .8);
          anim.flags?.set(stack[i], flag);
        }
      } else {
        context.fillStyle = pcol(stack[0].owner);
        context.strokeStyle = "rgba(8,12,18,.85)";
        context.lineWidth = .65;
        context.beginPath(); context.arc(x, y, Math.max(.8, radius * .56), 0, 7);
        context.fill(); context.stroke();
      }
    }
    if (pin) {
      context.fillStyle = "#ffd86b"; context.font = "bold 13px serif";
      context.textAlign = "center"; context.fillText("◆", x, y);
    }
    if (worked && radius >= 16 && !tile.district && !tile.wonder) {
      const scale = radius / (S * SQ3 / 2);
      context.save();
      context.translate(x, y); context.scale(scale, scale);
      if (!seen) context.globalAlpha = .5;
      drawTileYields(tile, 0, 0, worked.has(k), scale);
      context.restore();
    }
  }
  context.restore();
  // Spatial screen-space grid bucket so `mobiusStripCellAt` (called 48× per
  // minimap frame by `mobiusStripFootprint` plus every hover/click) checks
  // only the few cells overlapping `(sx, sy)` instead of scanning all ~1,125.
  const cellPx = 16;
  const cols = Math.max(1, Math.ceil(width / cellPx));
  const rows = Math.max(1, Math.ceil(height / cellPx));
  const buckets = new Array(cols * rows);
  for (let idx = 0; idx < drawn.length; idx++) {
    const entry = drawn[idx];
    const c0 = Math.max(0, Math.min(cols - 1, Math.floor(entry.minX / cellPx)));
    const c1 = Math.max(0, Math.min(cols - 1, Math.floor(entry.maxX / cellPx)));
    const r0 = Math.max(0, Math.min(rows - 1, Math.floor(entry.minY / cellPx)));
    const r1 = Math.max(0, Math.min(rows - 1, Math.floor(entry.maxY / cellPx)));
    for (let r = r0; r <= r1; r++) {
      const base = r * cols;
      for (let c = c0; c <= c1; c++) {
        const bi = base + c;
        let list = buckets[bi];
        if (!list) { list = []; buckets[bi] = list; }
        list.push(entry);
      }
    }
  }
  mobiusStripHits[into] = {drawn, width, height, cellPx, cols, rows, buckets, byKey: null};
  for (const {city, x, y, radius, depth} of labels) {
    const pos = mobiusStripHit(into, x, y, depth + 1e-6);
    if (pos && key(pos) === key(city.pos)) drawCityNameplate(city, x, y, radius + 11);
  }
  return frame;
}
// The cell of the strip under a point of the canvas it was last painted on,
// nearest the viewer first. `maxDepth` stops scanning once cells lie behind
// the queried surface (drawn — and each spatial bucket — is sorted
// back-to-front by descending depth).
function mobiusStripCellAt(into, sx, sy, maxDepth = Infinity) {
  const hits = mobiusStripHits[into];
  if (!hits) return null;
  let candidates = hits.drawn;
  if (hits.buckets) {
    if (sx < 0 || sy < 0 || sx >= hits.width || sy >= hits.height) return null;
    const c = Math.min(hits.cols - 1, Math.floor(sx / hits.cellPx));
    const r = Math.min(hits.rows - 1, Math.floor(sy / hits.cellPx));
    candidates = hits.buckets[r * hits.cols + c];
    if (!candidates) return null;
  }
  for (let index = candidates.length - 1; index >= 0; index--) {
    const entry = candidates[index];
    if (entry.depth > maxDepth) break;
    if (sx < entry.minX || sx > entry.maxX || sy < entry.minY || sy > entry.maxY) continue;
    const points = entry.points;
    let inside = false;
    for (let i = 0, j = 5; i < 6; j = i++) {
      const xi = points[i * 2], yi = points[i * 2 + 1];
      const xj = points[j * 2], yj = points[j * 2 + 1];
      if ((yi > sy) !== (yj > sy) && sx < (xj - xi) * (sy - yi) / (yj - yi) + xi)
        inside = !inside;
    }
    if (inside) return entry.cell;
  }
  return null;
}
// The tile there, and nothing where the band is blank.
function mobiusStripHit(into, sx, sy, maxDepth = Infinity) {
  const cell = mobiusStripCellAt(into, sx, sy, maxDepth);
  return cell?.tile ? cell.pos : null;
}
// Where the main map is looking, on the minimap's strip: the frame's own
// boundary, walked densely because a straight screen edge is a curve here.
// Only what is toward the viewer is drawn: the band hides the rest.
function mobiusStripFootprint(frame, phase) {
  const point = [0, 0, 0], east = [0, 0, 0], south = [0, 0, 0];
  const corners = miniViewportScreenCorners().map(([sx, sy]) => screenToWorld(sx, sy));
  const top = frame.middle - frame.halfSpan, bottom = frame.middle + frame.halfSpan;
  const walked = [], seen = [];
  for (let edge = 0; edge < corners.length; edge++) {
    const [ax, ay] = corners[edge], [bx, by] = corners[(edge + 1) % corners.length];
    for (let step = 0; step < 12; step++) {
      const t = step / 12;
      // Less than one side, so a frame wider than that can't lap itself.
      const x = Math.max(cam.x - frame.lap * 0.46, Math.min(cam.x + frame.lap * 0.46, ax + (bx - ax) * t));
      const y = Math.max(top, Math.min(bottom, ay + (by - ay) * t));
      mobiusStripPoint(frame, phase, x, y, point);
      mobiusStripPoint(frame, phase, x + S, y, east);
      mobiusStripPoint(frame, phase, x, y + S, south);
      const facing = (east[0] - point[0]) * (south[1] - point[1]) - (east[1] - point[1]) * (south[0] - point[0]);
      walked.push([point[0], point[1]]);
      // Its own ground is not in front of it: allow the band its curve.
      seen.push(facing > 0 && !mobiusStripCellAt("mini", point[0], point[1], point[2] - .2));
    }
  }
  if (seen.every(Boolean)) { paintMiniViewportFootprint(walked); return; }
  mx2.save();
  mx2.beginPath();
  for (let i = 0; i < walked.length; i++) {
    const next = (i + 1) % walked.length;
    if (!seen[i] || !seen[next]) continue;
    mx2.moveTo(walked[i][0], walked[i][1]); mx2.lineTo(walked[next][0], walked[next][1]);
  }
  mx2.lineCap = "round";
  mx2.strokeStyle = "rgba(8,14,17,.88)"; mx2.lineWidth = 2.4; mx2.stroke();
  mx2.strokeStyle = "#ffe4a2"; mx2.lineWidth = 1.35; mx2.stroke();
  mx2.restore();
}
function mobiusMiniTick(now) {
  mobiusMiniFrame = 0;
  if (!MOBIUS_H || mobiusMainIsStrip() || !state) {
    mobiusMiniAnchor = mobiusMiniLastTick = null;
    mobiusMiniElapsed = 0;
    return;
  }
  mobiusMiniFrame = requestAnimationFrame(mobiusMiniTick);
  // A background tab can skip a long stretch of frames. Don't jump ahead
  // when it returns, or spend paint time on a minimap the player hid.
  const elapsed = mobiusMiniLastTick === null ? 0 : Math.min(100, now - mobiusMiniLastTick);
  mobiusMiniLastTick = now;
  if (document.hidden || !OVERLAY_VISIBILITY.minimap) return;
  if (REDUCED_MOTION_QUERY.matches) {
    if (mobiusMiniAnchor !== null) {
      mobiusMiniAnchor = null;
      mobiusMiniElapsed = 0;
      mobiusDrawMini();
    }
    return;
  }
  // Start at the camera but let the belt run on its own after that. Panning
  // or clicking a tile then moves just the footprint, not the strip itself.
  if (mobiusMiniAnchor === null) mobiusMiniAnchor = mobiusStripPhase();
  mobiusMiniElapsed = (mobiusMiniElapsed + elapsed) % MOBIUS_MINI_LOOP_MS;
  const lean = typeof leanEffects === "function" && leanEffects();
  const wait = Math.max(lean ? 250 : MOBIUS_MINI_PAINT_MS,
                        mobiusMiniPaintCost / (lean ? 0.04 : MOBIUS_MINI_PAINT_SHARE));
  if (now - mobiusMiniLastPaint >= wait) mobiusDrawMini();
}
function mobiusDrawMini() {
  if (!MOBIUS_H || mobiusMainIsStrip() || !state) return false;
  const now = performance.now();
  const motion = REDUCED_MOTION_QUERY.matches ? null : mobiusMiniAnchor;
  const drift = motion === null ? 0 : 4 * Math.PI * mobiusMiniElapsed / MOBIUS_MINI_LOOP_MS;
  const phase = (motion ?? mobiusStripPhase()) + drift;
  const pitch = MOBIUS_STRIP_ELEVATION + MOBIUS_MINI_ROCK * Math.sin(drift / 2);
  const {width, height} = syncMiniCanvas();
  mx2.setTransform(DPR, 0, 0, DPR, 0, 0);
  mx2.fillStyle = "#000"; mx2.fillRect(0, 0, width, height);
  const frame = mobiusStripPaint(mx2, width, height, "mini", 1, phase, pitch);
  mobiusStripFootprint(frame, phase);
  mobiusMiniLastPaint = now;
  mobiusMiniPaintCost = mobiusMiniPaintCost * 0.85 + (performance.now() - now) * 0.15;
  if (!mobiusMiniFrame) mobiusMiniFrame = requestAnimationFrame(mobiusMiniTick);
  return true;
}
// The flat thumbnail tracks the meridian now passing through the front, and
// dims the half of the world that is on the back of the band there.
function mobiusMiniMeridian(layout) {
  const u = cam.x / (S * SQ3), front = u - Math.floor((u + .5) / MOBIUS_W) * MOBIUS_W;
  const across = at => layout.originX + SQ3 * layout.size * at;
  const top = layout.originY - layout.size;
  const bottom = layout.originY + (1.5 * (MOBIUS_H - 1) + 1) * layout.size;
  mx2.save();
  if (!chartIsOpen()) {
    mx2.fillStyle = "rgba(4,8,13,.5)";
    for (const turns of [-1, 0]) {
      const from = Math.max(-.5, front + MOBIUS_W * (turns + .25));
      const to = Math.min(MOBIUS_W, front + MOBIUS_W * (turns + .75));
      if (to > from) mx2.fillRect(across(from), top, across(to) - across(from), bottom - top);
    }
  }
  const x = across(chartUnrolledU(front));
  mx2.beginPath(); mx2.moveTo(x, top); mx2.lineTo(x, bottom);
  mx2.lineWidth = 3; mx2.strokeStyle = "#070f19cc"; mx2.stroke();
  mx2.lineWidth = 1.4; mx2.strokeStyle = "#ffe4a2"; mx2.stroke();
  mx2.restore();
}
// The strip as the main map. The camera's place on the sheet is still what
// says where it is looking; going round the strip any number of times is the
// same place, so it is kept on the sheet.
function mobiusDrawMain() {
  if (!mobiusMainIsStrip() || !state) return false;
  // A flight the short way round may start or end past the end of the sheet;
  // settling it on the way would send it back the long way round.
  if (!cameraFlight && !cameraZoom && mobiusSettleCamera()) drawMini();
  cx.setTransform(1, 0, 0, 1, 0, 0);
  cx.fillStyle = "#0a0e14";
  cx.fillRect(0, 0, cv.width, cv.height);
  cx.setTransform(DPR, 0, 0, DPR, 0, 0);
  const now = performance.now();
  retirePlanetEffects(now);
  mobiusStripPaint(cx, MAPW, MAPH, "main", mobiusZoom, mobiusStripPhase(), mobiusStripPitch, cameraFollowManual);
  mobiusDrawBlasts(now);
  cx.globalAlpha = 1;
  return true;
}
// Bring the camera back onto the sheet, on the side that is toward the viewer
// or being turned there. A drag in progress is carried with it, so the next
// move of the pointer goes on from the same place. True when that was the
// other side from the one the camera was on.
function mobiusSettleCamera(drag = null) {
  const x0 = cam.x, y0 = cam.y, roll0 = mobiusStripRoll, sides = Math.round(mobiusRollTarget / Math.PI);
  mobiusCameraLaps(-sides);
  const round = 2 * mobiusLap();
  cam.x -= Math.floor((cam.x + 0.5 * S * SQ3) / round) * round;
  if (drag) {
    drag.cx += cam.x - x0; drag.cy += cam.y - y0;
    if (drag.mobiusRoll !== undefined) drag.mobiusRoll += mobiusStripRoll - roll0;
  }
  return !!(sides & 1);
}
// A drag across the strip turns it: sideways sends the map round, and up or
// down rolls the band over at fit or pans the rows when zoomed. With Option/Alt held
// up or down tips the ring instead. True when the drag was the strip's to
// take.
function mobiusStripDrag(drag, dx, dy) {
  if (!mobiusMainIsStrip()) return false;
  if (drag.mobiusRoll === undefined) {
    if (!drag.rotate && mobiusZoom === 1) mobiusRollStop();
    drag.mobiusRoll = mobiusStripRoll;
    drag.mobiusPitch = mobiusStripPitch;
  }
  const frame = mobiusStripFrame(MAPW, MAPH, mobiusZoom, mobiusStripPitch);
  // A pixel of drag at the front of the ring is a pixel of the map there.
  cam.x = drag.cx - dx * frame.lap / (2 * Math.PI * frame.scale * frame.rate);
  cam.y = drag.cy;
  if (drag.rotate) {
    mobiusTilt(drag.mobiusPitch + dy * .006);
  } else if (mobiusZoom > 1) {
    const pixels = frame.scale * MOBIUS_STRIP_HALF_WIDTH * frame.cos / frame.halfSpan;
    cam.y = Math.max(0, Math.min(mobiusSouthY(), drag.cy - dy / pixels));
  } else {
    // Down brings the top of the band toward the viewer.
    mobiusStripRoll = mobiusRollTarget = drag.mobiusRoll - dy * Math.PI / MOBIUS_ROLL_DRAG_PX;
  }
  mobiusSettleCamera(drag);
  return true;
}
// Let go of a roll by hand and it settles on whichever side it was nearer.
function mobiusStripDragEnd(drag) {
  if (!drag || drag.mobiusRoll === undefined || drag.rotate || mobiusZoom > 1) return;
  mobiusRollTo(Math.round(mobiusStripRoll / Math.PI) * Math.PI);
}

// Zoom is measured from a fitted ring. Wheel and double-click approach
// the selected hex by the short way round.
function mobiusClampZoom(zoom) { return Math.max(1, Math.min(8, zoom)); }
function mobiusTilt(pitch) { mobiusStripPitch = Math.max(.1, Math.min(1.35, pitch)); }
function mobiusResetView() {
  takeCameraControl();
  mobiusRollStop();
  mobiusStripRoll = mobiusRollTarget = 0;
  mobiusStripPitch = MOBIUS_STRIP_ELEVATION;
  mobiusZoom = 1;
  cam.y = mobiusSouthY() / 2;
  draw(); drawMini();
}
function mobiusZoomAt(f, sx, sy) {
  const pending = cameraZoom?.kind === "mobius" ? cameraZoom : null;
  const base = pending?.scale ?? mobiusZoom;
  const scale = mobiusClampZoom(base * f);
  const pos = sx !== undefined && scale > base && mobiusStripHit("main", sx, sy);
  let x = pending?.x ?? cam.x, y = pending?.y ?? cam.y;
  if (pos) {
    const round = 2 * mobiusLap(), at = S * SQ3 * (pos[0] + pos[1] / 2);
    const target = {x:at + Math.round((x - at) / round) * round, y:S * 1.5 * pos[1]};
    // One trackpad tick should nudge the focus, never fly a whole tile.
    const fraction = 1 - base / scale;
    x += (target.x - x) * fraction;
    y += (target.y - y) * fraction;
  }
  cameraFlight = null;
  cameraZoom = {kind:"mobius", scale, x, y};
  if (REDUCED_MOTION_QUERY.matches) {
    mobiusZoomStep(1);
    draw(); drawMini();
  }
}
function mobiusZoomStep(ease) {
  const {scale} = cameraZoom;
  const {x, y} = cameraFollowManual ? cam : cameraZoom;
  if (Math.abs(scale - mobiusZoom) < .001 && Math.abs(x - cam.x) + Math.abs(y - cam.y) < .35)
    ease = 1;
  mobiusZoom += (scale - mobiusZoom) * ease;
  cam.x += (x - cam.x) * ease; cam.y += (y - cam.y) * ease;
  if (ease === 1) cameraZoom = null;
}

// ------------------------------------------------------------------- the flip
function mobiusRollStop() {
  if (mobiusRollFrame) cancelAnimationFrame(mobiusRollFrame);
  mobiusRollFrame = 0; mobiusRollSpeed = 0; mobiusRollHeld = false;
  mobiusRollTarget = mobiusStripRoll;
}
function mobiusRollPaint() {
  if (!MOBIUS_H || !state) return;
  if (mobiusMainIsStrip()) draw();
  else mobiusDrawMini();
}
function mobiusRollTo(target) {
  mobiusRollTarget = target;
  if (REDUCED_MOTION_QUERY.matches) {
    mobiusStripRoll = target; mobiusRollSpeed = 0;
    mobiusRollPaint();
    return;
  }
  if (!mobiusRollFrame) { mobiusRollLast = null; mobiusRollFrame = requestAnimationFrame(mobiusRollTick); }
}
function mobiusRollTick(now) {
  mobiusRollFrame = 0;
  const dt = mobiusRollLast === null ? 16 : Math.max(1, Math.min(50, now - mobiusRollLast));
  mobiusRollLast = now;
  if (mobiusRollHeld) {
    // Held: on round at a steady rate, the target always the next side ahead.
    mobiusRollSpeed += (MOBIUS_ROLL_HELD_RATE - mobiusRollSpeed) * Math.min(1, dt / 220);
    mobiusStripRoll += mobiusRollSpeed * dt;
    mobiusRollTarget = Math.ceil(mobiusStripRoll / Math.PI + 0.2) * Math.PI;
  } else {
    // A spring just at critical damping: one press is a half turn that has
    // settled in under a second, and a second press runs on from the first.
    const pull = MOBIUS_ROLL_SPRING * MOBIUS_ROLL_SPRING * (mobiusRollTarget - mobiusStripRoll)
      - 2 * MOBIUS_ROLL_SPRING * mobiusRollSpeed;
    mobiusRollSpeed += pull * dt;
    mobiusStripRoll += mobiusRollSpeed * dt;
  }
  const settled = !mobiusRollHeld && Math.abs(mobiusRollTarget - mobiusStripRoll) < 0.002 &&
    Math.abs(mobiusRollSpeed) < 0.0004;
  if (settled) {
    // Whole turns change nothing, so the numbers are kept small.
    const whole = Math.round(mobiusRollTarget / (2 * Math.PI)) * 2 * Math.PI;
    mobiusStripRoll = mobiusRollTarget - whole; mobiusRollTarget = mobiusStripRoll;
    mobiusRollSpeed = 0;
  } else {
    mobiusRollFrame = requestAnimationFrame(mobiusRollTick);
  }
  mobiusRollPaint();
}
// Flip: another half turn the same way round, from the side it is going to.
// On the main map the camera goes to the other side with it. Pressed again it
// rolls on, back to the side it began on.
function mobiusFlip() {
  if (!MOBIUS_H) return false;
  if (mobiusMainIsStrip()) takeCameraControl();
  mobiusRollTo(Math.round(mobiusRollTarget / Math.PI) * Math.PI + Math.PI);
  return true;
}
function mobiusFlipHold(held) {
  if (!MOBIUS_H) return;
  if (held) {
    if (REDUCED_MOTION_QUERY.matches) return;
    if (mobiusMainIsStrip()) takeCameraControl();
    mobiusRollHeld = true;
    if (!mobiusRollFrame) { mobiusRollLast = null; mobiusRollFrame = requestAnimationFrame(mobiusRollTick); }
  } else if (mobiusRollHeld) {
    mobiusRollHeld = false;
    mobiusRollTo(Math.ceil(mobiusStripRoll / Math.PI + 0.2) * Math.PI);
  }
}
let mobiusFlipShown = null;
function mobiusSyncFlipControl() {
  const button = typeof document === "undefined" ? null : document.getElementById("mobiusflip");
  if (!button) return;
  const shown = !!MOBIUS_H;
  if (shown !== mobiusFlipShown) {
    mobiusFlipShown = shown;
    button.hidden = !shown;
    button.disabled = !shown;
  }
}
(() => {
  const button = typeof document === "undefined" ? null : document.getElementById("mobiusflip");
  if (!button) return;
  let holdTimer = 0, heldThisPress = false;
  const release = () => {
    clearTimeout(holdTimer); holdTimer = 0;
    if (mobiusRollHeld) mobiusFlipHold(false);
  };
  button.addEventListener("pointerdown", ev => {
    if (ev.button !== 0) return;
    heldThisPress = false;
    clearTimeout(holdTimer);
    holdTimer = setTimeout(() => {
      holdTimer = 0; heldThisPress = true;
      mobiusFlipHold(true);
    }, MOBIUS_ROLL_HOLD_MS);
  });
  button.addEventListener("pointerup", release);
  button.addEventListener("pointerleave", release);
  button.addEventListener("pointercancel", release);
  button.addEventListener("click", ev => {
    ev.stopPropagation();
    // A press that was held has already turned the band as far as it went.
    if (heldThisPress) { heldThisPress = false; return; }
    mobiusFlip();
  });
})();

function mobiusSwap() {
  if (!MOBIUS_H) return false;
  if (mobiusMainIsStrip()) mobiusSettleCamera();
  MOBIUS_MAIN_STRIP = !MOBIUS_MAIN_STRIP;
  try { localStorage.setItem(MOBIUS_MAIN_STORAGE_KEY, MOBIUS_MAIN_STRIP ? "1" : "0"); } catch (_) {}
  takeCameraControl();
  // Either map opens on the ground the other was looking at, the right way up.
  mobiusRollStop();
  mobiusStripRoll = mobiusRollTarget = 0;
  mobiusSettleCamera();
  if (!MOBIUS_MAIN_STRIP) cam.y = clampCameraY(cam.y);
  syncMapProjectionSwapControl();
  updateSpinButton(); updateCompass(); updateZoomOut();
  draw(); drawMini();
  return true;
}
// The Swap maps button, on a strip. True when this world is one.
function mobiusSyncSwapControl(button) {
  mobiusSyncFlipControl();
  if (!MOBIUS_H) return false;
  button.closest(".minimap-frame")?.classList.add("minimap-can-swap");
  button.hidden = false;
  button.disabled = false;
  button.setAttribute("aria-pressed", String(MOBIUS_MAIN_STRIP));
  const direction = MOBIUS_MAIN_STRIP
    ? "show the flat sheet on the main map and the Möbius strip in the minimap"
    : "show the Möbius strip on the main map and the flat sheet in the minimap";
  button.setAttribute("aria-label", `Swap maps — ${direction}`);
  button.title = `Swap maps — ${direction}`;
  return true;
}
// A click on the minimap's strip goes to the tile under it.
function mobiusMiniClick(x, y) {
  if (!MOBIUS_H || mobiusMainIsStrip()) return false;
  const pos = mobiusStripHit("mini", x, y);
  if (pos) { takeCameraControl(); centerWorld(pos); }
  return true;
}
