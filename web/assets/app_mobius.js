"use strict";

// A world that is a Möbius strip: a flat world walled north and south whose
// east side is its own west side, turned over. Sail east off the map and you
// arrive in the west, upside down. Loaded ahead of the renderer, which asks
// these for the few things a strip does differently and draws everything else
// as it draws any flat map.
//
// "for mobius strip, we can have a flat world but going up past the 'north
// pole' introduces the character to the bottom of the opposite side of the
// world map ... for say the top 4 and bottom 4 rows, these can be a copy of
// each other. so a unit can appear twice on the map. this is all the same
// unit. but just helps visualize. the map should autoscroll correctly"
// (operator, 2026-12-03). And: "the minimap should be the 3d visualization of
// the mobius strip. players should be able to swap to that if they want".
//
// Then (operator, 2026-12-06): "The mobius strip should have the vertical
// section 'closest' to the viewer. have the twist at the backside. we should
// also have a 'flip' section that twists the mobius strip inside out to see
// the backside. should be able to flip continuosly to go back and forth", and
// "should be roughly the same dimensions as a 4P flat world. map a tad wider
// and a tad less tall to make the strip shape work if needed". So the strip
// closes the way a flat world wraps, east to west, on a sheet a little wider
// and shorter than the flat map (66×35 for four, where flat is 60×38).
//
// What is different on a strip:
//   - a position past the east or west edge is a tile of the sheet, mirrored
//     north for south (`mobiusFold`). `key` reads every position through
//     that, so anything that asks "which tile is this" gets the tile.
//   - the sheet is drawn with four more columns east of it and four west:
//     the far end's columns as they are met across the seam
//     (`mobiusSheetTiles`). A unit or a city standing in them is drawn in
//     both places (`mobiusWithGhosts`), and it is one unit.
//   - a unit that sails over the seam sails into those columns and is at the
//     same moment sailing out of them at the far end (`mobiusUnitView`); the
//     camera that follows it cuts to the far end rather than flying the
//     width of the world (`mobiusCameraCut`), and so does a camera panned
//     over the seam (`mobiusPanCut`).
//   - the minimap is the strip itself, in three dimensions: a band standing
//     upright across the front, with its half twist taken up behind, and the
//     ground gliding round it. "Swap maps" puts the strip on the main map and
//     the flat sheet in the minimap. "Flip" rolls the band over about its own
//     middle until the side that was facing away faces the viewer.

// How many columns of the far end are drawn past each side of the sheet.
const MOBIUS_GHOST_COLS = 4;
// The strip the page is holding: its rows and columns, or zero when the world
// is anything else. Read by `key` on every call, so they are plain numbers.
let MOBIUS_H = 0, MOBIUS_W = 0;
// A ghost tile's own direction `d`, in the renderer's DIRS order (east,
// north-east, north-west, west, south-west, south-east), is the real tile's
// direction MOBIUS_EDGE_MIRROR[d]: north for south.
const MOBIUS_EDGE_MIRROR = [0, 5, 4, 3, 2, 1];
const MOBIUS_MAIN_STORAGE_KEY = "civvis.mobius.main-strip";
let MOBIUS_MAIN_STRIP = (() => {
  try { return localStorage.getItem(MOBIUS_MAIN_STORAGE_KEY) === "1"; } catch (_) { return false; }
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
    mobiusStripRoll = mobiusRollTarget = mobiusRollSpeed = 0;
    if (!strip) {
      mobiusStripHits.mini = mobiusStripHits.main = null;
      mobiusStripPools.mini.length = mobiusStripPools.main.length = 0;
      mobiusStripGeometry = {tiles:null, w:0, h:0, s:0, cells:null};
      mobiusGhostCache = {tiles:null, sheet:null};
    }
    mobiusSyncFlipControl();
  }
}

// ------------------------------------------------------------------ topology
function mobiusColumn(p) {
  return p[0] + Math.floor(p[1] / 2);
}
// Whether a position is east or west of the sheet: on the unrolled strip,
// and a tile only once it has been read back.
function mobiusOffSheet(p) {
  const col = p[0] + Math.floor(p[1] / 2);
  return col < 0 || col >= MOBIUS_W;
}
// A position anywhere on the unrolled strip, read back onto the sheet.
function mobiusFold(p) {
  if (!MOBIUS_W) return p;
  const col = p[0] + Math.floor(p[1] / 2);
  if (col >= 0 && col < MOBIUS_W) return p;
  const turns = Math.floor(col / MOBIUS_W);
  const row = turns & 1 ? MOBIUS_H - 1 - p[1] : p[1];
  return [col - turns * MOBIUS_W - Math.floor(row / 2), row];
}
function mobiusKey(p) {
  const q = mobiusFold(p);
  return q[0] + "," + q[1];
}
// The copy of a position `turns` sheets further east (west when negative):
// every other copy is a mirror image.
function mobiusImage(p, turns) {
  if (!turns) return p;
  const col = p[0] + Math.floor(p[1] / 2) + turns * MOBIUS_W;
  const row = turns & 1 ? MOBIUS_H - 1 - p[1] : p[1];
  return [col - Math.floor(row / 2), row];
}
// The same in the renderer's map space. The mirror is about the sheet's
// middle row; an odd number of rows keeps every row the kind it was.
function mobiusPeriod() { return MOBIUS_W * S * SQ3; }
function mobiusMirrorY() { return S * 1.5 * (MOBIUS_H - 1); }
function mobiusGlide(point, turns) {
  if (!turns) return point;
  return {x:point.x + turns * mobiusPeriod(),
          y:(turns & 1) ? mobiusMirrorY() - point.y : point.y, lift:point.lift || 0};
}
function mobiusDist(a, b) {
  const plain = (p, q) => {
    const dq = p[0] - q[0], dr = p[1] - q[1];
    return Math.max(Math.abs(dq), Math.abs(dr), Math.abs(dq + dr));
  };
  return Math.min(plain(a, b), plain(a, mobiusImage(b, 1)), plain(a, mobiusImage(b, -1)));
}
// Whether a cell of the unrolled strip is drawn at all: the sheet and the
// ghost columns past each side.
function mobiusCellIsDrawn(p) {
  const col = p[0] + Math.floor(p[1] / 2);
  return col >= -MOBIUS_GHOST_COLS && col < MOBIUS_W + MOBIUS_GHOST_COLS;
}
// Where the seam runs on the flat sheet, between the last column and the
// first one met after it. Odd rows sit half a hex east of even ones, so the
// line is drawn between the two.
function mobiusSeamX(east) {
  return S * SQ3 * (east ? MOBIUS_W - 0.25 : -0.25);
}

// ------------------------------------------------------------- ghost columns
let mobiusGhostCache = {tiles:null, sheet:null};
function mobiusGhostTile(tile, turns) {
  const ghost = Object.assign({}, tile);
  ghost.pos = mobiusImage(tile.pos, turns);
  ghost.mobiusGhost = turns;
  if (Array.isArray(tile.river_edges))
    ghost.river_edges = MOBIUS_EDGE_MIRROR.map(d => tile.river_edges[d]);
  if (Array.isArray(tile.cliff_edges))
    ghost.cliff_edges = MOBIUS_EDGE_MIRROR.map(d => tile.cliff_edges[d]);
  return ghost;
}
// Which way a thing on the sheet is seen again past a side of it: the west
// columns east of the east edge, the east columns west of the west edge, the
// rest nowhere.
function mobiusGhostTurn(pos) {
  const col = pos[0] + Math.floor(pos[1] / 2);
  if (col < MOBIUS_GHOST_COLS) return 1;
  if (col >= MOBIUS_W - MOBIUS_GHOST_COLS) return -1;
  return 0;
}
// The tiles the flat map draws: the sheet, then the ghost columns.
function mobiusSheetTiles(tiles) {
  if (!MOBIUS_H) return tiles;
  if (mobiusGhostCache.tiles === tiles) return mobiusGhostCache.sheet;
  const sheet = tiles.slice();
  for (const tile of tiles) {
    const turns = mobiusGhostTurn(tile.pos);
    if (turns) sheet.push(mobiusGhostTile(tile, turns));
  }
  mobiusGhostCache = {tiles, sheet};
  return sheet;
}
// Units or cities, and after them a second copy of each one that stands in
// the columns that are drawn twice. The copy is the thing itself with another
// position: everything else about it is read through.
function mobiusWithGhosts(things) {
  if (!MOBIUS_H) return things;
  const out = things.slice();
  for (const thing of things) {
    const turns = mobiusGhostTurn(thing.pos);
    if (!turns) continue;
    const ghost = Object.create(thing);
    ghost.pos = mobiusImage(thing.pos, turns);
    ghost.mobiusGhost = turns;
    out.push(ghost);
  }
  return out;
}

// The ghost columns are the map, drawn again, and without a mark nobody could
// tell where the sheet ends: a veil over each band, a dashed line on the seam
// and a few words say that what is past the line is the far end's columns
// upside down, and that anything standing there is standing here too.
function mobiusVeilSeams() {
  if (!MOBIUS_H || mobiusMainIsStrip() || !state) return;
  const scale = DPR * cam.scale;
  const view = (x, y) => mapPointToView({x, y, lift:0});
  const top = -S, bottom = mobiusMirrorY() + S;
  const deep = (MOBIUS_GHOST_COLS + 0.5) * S * SQ3;
  cx.save();
  cx.setTransform(scale, 0, 0, scale * cameraTiltProjection(), DPR * MAPW / 2, DPR * MAPH / 2);
  for (const [seam, far, words, turn] of [
    [mobiusSeamX(false), mobiusSeamX(false) - deep,
     "ACROSS THE SEAM · the east end again, upside down", -1],
    [mobiusSeamX(true), mobiusSeamX(true) + deep,
     "ACROSS THE SEAM · the west end again, upside down", 1]]) {
    const [ax, ay] = view(seam, top), [bx, by] = view(seam, bottom);
    const [cx2, cy2] = view(far, bottom), [dx, dy] = view(far, top);
    cx.beginPath();
    cx.moveTo(ax, ay); cx.lineTo(bx, by); cx.lineTo(cx2, cy2); cx.lineTo(dx, dy); cx.closePath();
    cx.fillStyle = "rgba(5,9,15,.34)";
    cx.fill();
    cx.beginPath(); cx.moveTo(ax, ay); cx.lineTo(bx, by);
    cx.setLineDash([9 / cam.scale, 6 / cam.scale]);
    cx.lineWidth = 2.2 / cam.scale;
    cx.strokeStyle = "rgba(8,12,18,.8)"; cx.stroke();
    cx.lineWidth = 1.2 / cam.scale;
    cx.strokeStyle = "rgba(255,226,150,.92)"; cx.stroke();
    cx.setLineDash([]);
    if (cam.scale < 0.42 || Math.abs(SINR) > 0.02) continue;
    // Inside the band, just past the line, level with the middle of the
    // stage, reading along the seam.
    const focus = mapFocusPoint();
    const along = Math.max(top + S * 8, Math.min(bottom - S * 8, screenToWorld(focus.x, focus.y)[1]));
    const [tx, ty] = view(seam + (far - seam) * 0.2, along);
    cx.save();
    cx.translate(tx, ty);
    cx.rotate(turn * Math.PI / 2);
    cx.font = `600 ${11 / cam.scale}px system-ui, sans-serif`;
    cx.textAlign = "center"; cx.textBaseline = "middle";
    cx.lineWidth = 3 / cam.scale; cx.strokeStyle = "rgba(6,10,16,.85)";
    cx.strokeText(words, 0, 0);
    cx.fillStyle = "rgba(255,232,170,.95)";
    cx.fillText(words, 0, 0);
    cx.restore();
  }
  cx.restore();
}

// ------------------------------------------------------------ units in motion
// A map point for a tile. Chained from a nearby point, the copy of the tile
// nearest that point: a route over the seam is then drawn straight on into
// the ghost columns instead of back across the width of the world. `turn`
// says which copy it was.
function mobiusUnitMapPoint(p, nearX, nearY, lift) {
  const x = S * SQ3 * (p[0] + p[1] / 2), y = S * 1.5 * p[1];
  if (nearX === null || nearX === undefined) return {x, y, lift, turn:0};
  let best = null;
  for (let turn = -2; turn <= 2; turn++) {
    const copy = mobiusGlide({x, y}, turn);
    const dx = copy.x - nearX, dy = copy.y - (nearY ?? copy.y);
    const far = dx * dx + dy * dy;
    if (!best || far < best.far - 1e-6 || (Math.abs(far - best.far) <= 1e-6 && turn === 0))
      best = {x:copy.x, y:copy.y, lift, turn, far};
  }
  return {x:best.x, y:best.y, lift, turn:best.turn};
}
// How this copy of a moving unit is put on the view. The tween ends on copy
// `mv.turn` of the unit's tile, so the unit itself (copy 0) and its ghost
// (copy `mobiusGhost`) are that tween slid along the strip. Null while a
// ghost is still out past the columns that are drawn.
function mobiusUnitView(unit, mv, now) {
  const turns = (unit.mobiusGhost || 0) - (mv.turn || 0);
  if (!turns) return mapPointToView;
  if (unit.mobiusGhost) {
    const at = sampleUnitMove(mv, now);
    const col = (at.x + turns * mobiusPeriod()) / (S * SQ3);
    if (col < -MOBIUS_GHOST_COLS - 1 || col > MOBIUS_W + MOBIUS_GHOST_COLS) return null;
  }
  return point => mapPointToView(mobiusGlide(point, turns));
}

// -------------------------------------------------------------------- camera
// The camera taken `turns` laps round the strip: the same ground, met again
// after going round, which is upside down. On the 3D strip that is the band
// rolled half a turn, so it is rolled with it and the picture holds still.
function mobiusCameraLaps(turns) {
  if (!turns) return;
  cam.x += turns * mobiusPeriod();
  if (!(turns & 1)) return;
  cam.y = mobiusMirrorY() - cam.y;
  if (mobiusMainIsStrip()) {
    const roll = Math.sign(turns) * Math.PI;
    mobiusStripRoll += roll; mobiusRollTarget += roll;
    mobiusSyncFlipControl();
  }
}
// Going to a tile that is nearer over the seam than across the sheet: put the
// camera where it already is on the far side, so the flight is the short one
// it looks like. The view turns over as it does, which is the strip.
function mobiusCameraCut(pos) {
  if (!MOBIUS_H || !Array.isArray(pos)) return;
  const period = mobiusPeriod(), x = S * SQ3 * (pos[0] + pos[1] / 2);
  const direct = Math.abs(x - cam.x), margin = 3 * S;
  let turns = 0;
  if (Math.abs(x + period - cam.x) < direct - margin) turns = 1;
  else if (Math.abs(x - period - cam.x) < direct - margin) turns = -1;
  if (!turns) return;
  mobiusCameraLaps(-turns);
  if (!mobiusMainIsStrip()) cam.y = clampCameraY(cam.y);
}
// A camera following a unit goes with it into the ghost columns, and when the
// unit is then at the far end of the sheet the camera is too: the same view,
// turned over, and not a flight the width of the world.
function mobiusFollowCut(subject) {
  if (!MOBIUS_H || !subject) return;
  mobiusCameraLaps(Math.round((subject.x - cam.x) / mobiusPeriod()));
}
// A camera panned over the seam on the flat sheet goes on from the far end:
// once the middle of the frame is half the ghost columns past the line, the
// view cuts to the same ground on the sheet, turned over. A drag in progress
// is moved with it, so the ground under the pointer keeps following it.
function mobiusPanCut(drag = null) {
  if (!MOBIUS_H || mobiusMainIsStrip()) return false;
  const reach = MOBIUS_GHOST_COLS / 2 * S * SQ3;
  let turns = 0;
  if (cam.x < mobiusSeamX(false) - reach) turns = 1;
  else if (cam.x > mobiusSeamX(true) + reach) turns = -1;
  if (!turns) return false;
  const x0 = cam.x, y0 = cam.y;
  mobiusCameraLaps(turns);
  if (drag) {
    const dx = cam.x - x0, dy = cam.y - y0;
    drag.cx += dx; drag.cy += dy;
    if (Number.isFinite(drag.lastX)) drag.lastX += dx;
    if (Number.isFinite(drag.lastY)) drag.lastY += dy;
  }
  return true;
}
// The subjects of an automatic frame, each as the copy nearest the first: an
// empire with ground either side of the seam is framed across it.
function mobiusUnwrapPoints(points) {
  if (points.length < 2) return points;
  const anchor = points[0];
  return points.map(point => {
    let best = point, bestFar = Infinity;
    for (const turns of [0, -1, 1]) {
      const copy = mobiusGlide(point, turns);
      const far = Math.hypot(copy.x - anchor.x, copy.y - anchor.y);
      if (far < bestFar - 1e-6) { best = {...point, x:copy.x, y:copy.y}; bestFar = far; }
    }
    return best;
  });
}

// ------------------------------------------------------------- the 3D strip
// The band is an oval ring seen from in front and a little above. Across the
// front and round both sides it stands upright, a wall facing the viewer with
// north at the top and east to the right, so the ground nearest the viewer
// reads as the flat map does. The whole half twist is taken up behind. The map
// slides along it like a belt: on the main map the camera's ground is always
// at the front; in the minimap its footprint moves with the tiles.
//
// A strip has one side. Going once round it comes back on the face that was
// facing away, and that is what Flip shows without going round: every slice
// of the band rolled half a turn about the band's own middle line, which puts
// the band back where it was with its other face to the viewer. The ground at
// the front is then upside down and seen from behind, as it is after a lap.
const MOBIUS_STRIP_HALF_WIDTH = 0.58;       // of the ring's depth
const MOBIUS_STRIP_STRETCH = 1.5;           // the ring's width over its depth
const MOBIUS_STRIP_ELEVATION = 30 * Math.PI / 180;
// The share of each half of the ring, from the front, that stands upright
// before the twist begins.
const MOBIUS_STRIP_UPRIGHT = 0.36;
// One lap brings the ground back upside down. Only two laps bring it home.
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
const MOBIUS_HEX_COS = Float64Array.from({length: 6}, (_, i) => Math.cos(Math.PI / 180 * (60 * i - 30)));
const MOBIUS_HEX_SIN = Float64Array.from({length: 6}, (_, i) => Math.sin(Math.PI / 180 * (60 * i - 30)));
let mobiusStripHits = {mini:null, main:null};
const mobiusStripPools = {mini:[], main:[]};
let mobiusStripGeometry = {tiles:null, w:0, h:0, s:0, cells:null};
let mobiusShadeCache = new Map();
let mobiusExtentCache = new Map();
let mobiusMiniFrame = 0, mobiusMiniLastTick = null, mobiusMiniElapsed = 0;
let mobiusMiniAnchor = null, mobiusMiniLastPaint = 0, mobiusMiniPaintCost = 0;

function mobiusMainIsStrip() {
  return !!MOBIUS_H && MOBIUS_MAIN_STRIP;
}
function mobiusShade(color, light) {
  const step = Math.round(light * 24);
  const name = color + "|" + step;
  let shaded = mobiusShadeCache.get(name);
  if (!shaded) {
    if (mobiusShadeCache.size > 4000) mobiusShadeCache = new Map();
    shaded = typeof color === "string" && color[0] === "#" && color.length === 7
      ? shade(color, step / 24) : color;
    mobiusShadeCache.set(name, shaded);
  }
  return shaded;
}
// Each tile's centre and corners in map space, kept across turns while the
// strip's tile layout stays the same (refreshes tile references in place).
function mobiusStripCells(tiles) {
  const g = mobiusStripGeometry;
  if (g.tiles === tiles && g.w === MOBIUS_W && g.h === MOBIUS_H && g.s === S) return g.cells;
  if (g.cells && g.cells.length === tiles.length && g.w === MOBIUS_W && g.h === MOBIUS_H && g.s === S) {
    let same = true;
    for (let i = 0; i < tiles.length; i++) {
      const t = tiles[i], c = g.cells[i];
      if (!t || t.pos[0] !== c.p0 || t.pos[1] !== c.p1) { same = false; break; }
    }
    if (same) {
      for (let i = 0; i < tiles.length; i++) g.cells[i].tile = tiles[i];
      g.tiles = tiles;
      return g.cells;
    }
  }
  const cells = new Array(tiles.length), rad = S * 1.04;
  for (let idx = 0; idx < tiles.length; idx++) {
    const tile = tiles[idx], p0 = tile.pos[0], p1 = tile.pos[1];
    const x = S * SQ3 * (p0 + p1 / 2), y = S * 1.5 * p1;
    const corners = new Float64Array(12);
    for (let i = 0; i < 6; i++) {
      corners[i * 2] = x + rad * MOBIUS_HEX_COS[i];
      corners[i * 2 + 1] = y + rad * MOBIUS_HEX_SIN[i];
    }
    cells[idx] = {tile, p0, p1, k:key(tile.pos), x, y, corners};
  }
  mobiusStripGeometry = {tiles, w:MOBIUS_W, h:MOBIUS_H, s:S, cells};
  return cells;
}
// How far the band is turned about its own middle line, `round` radians on
// from the front: a quarter turn, upright, across the front and both sides,
// and the half twist all taken up behind. Past half a lap either way it goes
// on a half turn for every lap, which is the band met again from its other
// side: a point a lap on with its across reversed is the same point.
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
  const bearing = round - Math.PI / 2;
  const twist = mobiusStripTwist(round, roll);
  const lean = MOBIUS_STRIP_HALF_WIDTH * across;
  const reach = 1 + lean * Math.cos(twist);
  out[0] = MOBIUS_STRIP_STRETCH * reach * Math.cos(bearing);
  out[1] = reach * Math.sin(bearing);   // toward the back is positive
  out[2] = lean * Math.sin(twist);      // up is positive
  return out;
}
// How far the band reaches on the screen, in ring units, at this pitch and
// rolled any way at all, so a flip turns over inside the frame it began in.
function mobiusStripExtent(pitch) {
  const keyed = Math.round(pitch * 200);
  let extent = mobiusExtentCache.get(keyed);
  if (extent) return extent;
  const sin = Math.sin(pitch), cos = Math.cos(pitch), point = [0, 0, 0];
  let wide = 0, top = -Infinity, bottom = Infinity;
  for (let roll = 0; roll < Math.PI - 1e-9; roll += Math.PI / 6)
    for (let step = 0; step < 96; step++) {
      const round = 2 * Math.PI * step / 96 - Math.PI;
      for (const across of [-1, 1]) {
        mobiusStripModel(round, across, roll, point);
        const up = point[1] * sin + point[2] * cos;
        wide = Math.max(wide, Math.abs(point[0]));
        top = Math.max(top, up); bottom = Math.min(bottom, up);
      }
    }
  extent = {wide, top, bottom};
  if (mobiusExtentCache.size > 400) mobiusExtentCache = new Map();
  mobiusExtentCache.set(keyed, extent);
  return extent;
}
// The picture's frame for a canvas of this size: where the ring's centre goes
// and how many pixels its depth radius is.
function mobiusStripFrame(width, height, zoom, pitch) {
  const extent = mobiusStripExtent(pitch);
  const sin = Math.sin(pitch), cos = Math.cos(pitch);
  const fit = Math.min((width - 8) / (2 * extent.wide), (height - 8) / (extent.top - extent.bottom));
  const scale = Math.max(1, fit * zoom);
  let cy = height / 2 + scale * (extent.top + extent.bottom) / 2;
  // Zoomed in, the picture is held on the front of the ring, which is where
  // the camera's own ground is.
  if (zoom > 1) {
    const front = cy + scale * sin - height / 2;
    cy -= front * Math.min(1, (1 - 1 / zoom) * 1.15);
  }
  return {cx:width / 2, cy, scale, pitch, sin, cos,
          period:mobiusPeriod(), mirrorHalf:mobiusMirrorY() / 2, halfSpan:mobiusStripHalfSpan()};
}
// A map-space point on the band. `turns` is how many times round the point's
// own tile was brought to get it into the half-lap either side of the front.
function mobiusStripPoint(frame, phase, x, y, turns, out) {
  const period = frame.period || mobiusPeriod();
  const mirrorHalf = frame.mirrorHalf !== undefined ? frame.mirrorHalf : mobiusMirrorY() / 2;
  const halfSpan = frame.halfSpan || mobiusStripHalfSpan();
  let across = (mirrorHalf - y) / halfSpan;
  if (turns & 1) across = -across;
  const round = 2 * Math.PI * x / period - phase - 2 * Math.PI * turns;
  mobiusStripModel(round, across, mobiusStripRoll, out);
  const px = out[0], py = out[1], pz = out[2];
  out[0] = frame.cx + frame.scale * px;
  out[1] = frame.cy - frame.scale * (py * frame.sin + pz * frame.cos);
  out[2] = py * frame.cos - pz * frame.sin;       // further is larger
  return out;
}
function mobiusStripTurns(phase, x) {
  return Math.round((2 * Math.PI * x / mobiusPeriod() - phase) / (2 * Math.PI));
}
// How squarely the band faces the viewer where the map is `round` radians on
// from the front, whichever of its faces that is.
function mobiusStripLight(frame, round) {
  const bearing = round - Math.PI / 2, twist = mobiusStripTwist(round);
  // Along the band, and across it, in ring units.
  const tx = -MOBIUS_STRIP_STRETCH * Math.sin(bearing), ty = Math.cos(bearing);
  const ax = MOBIUS_STRIP_STRETCH * Math.cos(twist) * Math.cos(bearing);
  const ay = Math.cos(twist) * Math.sin(bearing), az = Math.sin(twist);
  const nx = ty * az, ny = -tx * az, nz = tx * ay - ty * ax;
  const facing = Math.abs(-ny * frame.cos + nz * frame.sin) / Math.max(1e-9, Math.hypot(nx, ny, nz));
  return 0.56 + 0.44 * facing;
}
function mobiusStripPhase() {
  return 2 * Math.PI * cam.x / mobiusPeriod();
}
// Which face of the band is toward the viewer at the front: 0 the one the
// map is read from, 1 the other, seen through from behind.
function mobiusStripFace(roll = mobiusRollTarget) {
  return Math.round(roll / Math.PI) & 1;
}
// Paint the strip. `into` is "mini" or "main": the cells are kept for a click
// or the pointer to be read against.
function mobiusStripPaint(context, width, height, into, zoom = 1,
                          phase = mobiusStripPhase(), pitch = mobiusStripPitch) {
  const frame = mobiusStripFrame(width, height, zoom, pitch);
  const point = [0, 0, 0];
  // The one edge a strip has, all the way round twice, as a faint line under
  // everything: the shape is there before any of it has been found.
  context.save();
  context.lineWidth = into === "main" ? 1.4 : 0.8;
  context.strokeStyle = "rgba(255,232,170,.26)";
  context.beginPath();
  const edge = mobiusMirrorY() / 2 - mobiusStripHalfSpan();
  const period = mobiusPeriod(), frontX = phase * period / (2 * Math.PI);
  for (let step = 0; step <= 192; step++) {
    const x = frontX + period * (2 * step / 192 - 1);
    mobiusStripPoint(frame, phase, x, edge, mobiusStripTurns(phase, x), point);
    step ? context.lineTo(point[0], point[1]) : context.moveTo(point[0], point[1]);
  }
  context.stroke();
  context.restore();

  const visible = typeof tileSight === "function"
    ? tileSight().turnVisible
    : new Set((state.turn_visible || state.visible || []).map(key));
  const units = new Map(), cities = new Map();
  if (typeof mapLens === "undefined" || mapLens !== "empire")
    for (const unit of state.units || []) units.set(key(unit.pos), unit);
  for (const city of state.cities || []) cities.set(key(city.pos), city);
  const cells = mobiusStripCells(state.map.tiles), count = cells.length;
  const drawn = mobiusStripPools[into] || [];
  while (drawn.length < count)
    drawn.push({cell:null, points:new Float64Array(12), x:0, y:0, depth:0, round:0});
  if (drawn.length > count) drawn.length = count;
  const invPeriod = 2 * Math.PI / period;
  for (let idx = 0; idx < count; idx++) {
    const cell = cells[idx], entry = drawn[idx], points = entry.points;
    const turns = Math.round((cell.x * invPeriod - phase) / (2 * Math.PI));
    for (let i = 0; i < 6; i++) {
      mobiusStripPoint(frame, phase, cell.corners[i * 2], cell.corners[i * 2 + 1], turns, point);
      points[i * 2] = point[0]; points[i * 2 + 1] = point[1];
    }
    mobiusStripPoint(frame, phase, cell.x, cell.y, turns, point);
    entry.cell = cell; entry.x = point[0]; entry.y = point[1]; entry.depth = point[2];
    entry.round = cell.x * invPeriod - phase - 2 * Math.PI * turns;
  }
  drawn.sort((a, b) => b.depth - a.depth);
  const tint = TERRITORY_TINT_SCALE;
  const dot = Math.max(1.1, frame.scale * MOBIUS_STRIP_HALF_WIDTH / Math.max(1, MOBIUS_H) * 0.9);
  for (const entry of drawn) {
    const tile = entry.cell.tile, k = entry.cell.k;
    const light = mobiusStripLight(frame, entry.round) * (visible.has(k) ? 1 : 0.5);
    context.beginPath();
    context.moveTo(entry.points[0], entry.points[1]);
    for (let i = 1; i < 6; i++) context.lineTo(entry.points[i * 2], entry.points[i * 2 + 1]);
    context.closePath();
    context.fillStyle = mobiusShade(tileGroundColor(tile), light);
    context.fill();
    if (tile.owner !== null && tile.owner !== undefined) {
      context.globalAlpha = tint * (ownerIsCityState(tile.owner)
        ? MAP_CIV_HIERARCHY.minimapCityState : MAP_CIV_HIERARCHY.minimapMajor);
      context.fillStyle = cityBannerColor(tile.owner);
      context.fill();
      context.globalAlpha = 1;
    }
    const city = cities.get(k), unit = units.get(k);
    if (city) {
      const size = dot * (ownerIsCityState(city.owner) ? 1.25 : 1.9);
      context.fillStyle = cityBannerColor(city.owner);
      context.strokeStyle = ownerIsCityState(city.owner) ? "#0b0e13" : "#f8edca";
      context.lineWidth = Math.max(0.6, size * 0.28);
      context.beginPath(); context.rect(entry.x - size, entry.y - size, size * 2, size * 2);
      context.fill(); context.stroke();
    } else if (unit) {
      context.fillStyle = pcol(unit.owner);
      context.strokeStyle = "rgba(8,12,18,.85)";
      context.lineWidth = Math.max(0.5, dot * 0.3);
      context.beginPath(); context.arc(entry.x, entry.y, dot, 0, 7);
      context.fill(); context.stroke();
    }
  }
  mobiusStripHits[into] = {drawn, width, height};
  return frame;
}
// The tile of the strip under a point of the canvas it was last painted on,
// nearest the viewer first.
function mobiusStripHit(into, sx, sy) {
  const hits = mobiusStripHits[into];
  if (!hits) return null;
  for (let index = hits.drawn.length - 1; index >= 0; index--) {
    const points = hits.drawn[index].points;
    let inside = false;
    for (let i = 0, j = 5; i < 6; j = i++) {
      const xi = points[i * 2], yi = points[i * 2 + 1];
      const xj = points[j * 2], yj = points[j * 2 + 1];
      if ((yi > sy) !== (yj > sy) && sx < (xj - xi) * (sy - yi) / (yj - yi) + xi)
        inside = !inside;
    }
    if (inside) return hits.drawn[index].cell.tile.pos;
  }
  return null;
}
// Where the main map is looking, on the minimap's strip: the frame's own
// boundary, walked densely because a straight screen edge is a curve here.
function mobiusStripFootprint(frame, phase) {
  const point = [0, 0, 0];
  const corners = miniViewportScreenCorners().map(([sx, sy]) => screenToWorld(sx, sy));
  const period = mobiusPeriod();
  const top = mobiusMirrorY() / 2 - mobiusStripHalfSpan(), bottom = mobiusMirrorY() - top;
  const walked = [];
  for (let edge = 0; edge < corners.length; edge++) {
    const [ax, ay] = corners[edge], [bx, by] = corners[(edge + 1) % corners.length];
    for (let step = 0; step < 12; step++) {
      const t = step / 12;
      // Less than a whole lap around the camera, so a frame wider than the
      // world can't lap itself.
      const x = Math.max(cam.x - period * 0.46, Math.min(cam.x + period * 0.46, ax + (bx - ax) * t));
      const y = Math.max(top, Math.min(bottom, ay + (by - ay) * t));
      mobiusStripPoint(frame, phase, x, y, 0, point);
      walked.push([point[0], point[1]]);
    }
  }
  paintMiniViewportFootprint(walked);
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
function mobiusMainZoom() {
  return Math.max(0.6, Math.min(3.2, cam.scale)) / 0.9;
}
// The strip as the main map. The camera's place on the sheet is still what
// says where it is looking; going round the strip any number of times is the
// same place, so it is kept on the sheet.
function mobiusDrawMain() {
  if (!mobiusMainIsStrip() || !state) return false;
  // A flight that was cut to the short way over the seam starts past the
  // edge of the sheet and ends on it; settling it first would send it back
  // the long way round.
  if (!cameraFlight) mobiusSettleCamera();
  cx.setTransform(1, 0, 0, 1, 0, 0);
  cx.fillStyle = "#0a0e14";
  cx.fillRect(0, 0, cv.width, cv.height);
  cx.setTransform(DPR, 0, 0, DPR, 0, 0);
  mobiusStripPaint(cx, MAPW, MAPH, "main", mobiusMainZoom());
  // Which side of the band is toward the viewer, while it is not turning.
  if (!mobiusRollFrame && !mobiusRollHeld) {
    const words = mobiusStripFace() ? "OTHER SIDE · seen through from behind" : "FIRST SIDE";
    cx.font = "700 11px system-ui, sans-serif";
    cx.textAlign = "center"; cx.textBaseline = "alphabetic";
    cx.lineWidth = 3; cx.strokeStyle = "rgba(6,10,16,.85)";
    cx.strokeText(words, MAPW / 2, MAPH - 14);
    cx.fillStyle = "rgba(255,232,170,.78)";
    cx.fillText(words, MAPW / 2, MAPH - 14);
  }
  cx.globalAlpha = 1;
  return true;
}
// Bring the camera back onto the sheet. A drag in progress is carried with
// it, so the next move of the pointer goes on from the same place.
function mobiusSettleCamera(drag = null) {
  const turns = Math.floor((cam.x + 0.5 * S * SQ3) / mobiusPeriod());
  if (!turns) return;
  const x0 = cam.x, y0 = cam.y, roll0 = mobiusStripRoll;
  mobiusCameraLaps(-turns);
  if (drag) {
    drag.cx += cam.x - x0; drag.cy += cam.y - y0;
    if (drag.mobiusRoll !== undefined) drag.mobiusRoll += mobiusStripRoll - roll0;
  }
}
// A drag across the strip turns it: sideways sends the map round, and up or
// down rolls the band over, the way Flip does, by hand. With Option/Alt held
// up or down tips the ring instead. True when the drag was the strip's to
// take.
function mobiusStripDrag(drag, dx, dy) {
  if (!mobiusMainIsStrip()) return false;
  if (drag.mobiusRoll === undefined) {
    drag.mobiusRoll = mobiusStripRoll;
    drag.mobiusPitch = mobiusStripPitch;
    mobiusRollStop();
  }
  const frame = mobiusStripFrame(MAPW, MAPH, mobiusMainZoom(), mobiusStripPitch);
  // A pixel of drag at the front of the ring is a pixel of the map there.
  cam.x = drag.cx - dx / Math.max(1, frame.scale * MOBIUS_STRIP_STRETCH) * mobiusPeriod() / (2 * Math.PI);
  cam.y = drag.cy;
  mobiusSettleCamera(drag);
  if (drag.rotate) {
    mobiusStripPitch = Math.max(0.3, Math.min(1.45, drag.mobiusPitch + dy * 0.006));
  } else {
    // Down brings the top of the band toward the viewer.
    mobiusStripRoll = mobiusRollTarget = drag.mobiusRoll - dy * Math.PI / MOBIUS_ROLL_DRAG_PX;
  }
  mobiusSyncFlipControl();
  return true;
}
// Let go of a roll by hand and it settles on whichever side it was nearer.
function mobiusStripDragEnd(drag) {
  if (!drag || drag.mobiusRoll === undefined || drag.rotate) return;
  mobiusRollTo(Math.round(mobiusStripRoll / Math.PI) * Math.PI);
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
  mobiusSyncFlipControl();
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
  mobiusSyncFlipControl();
  mobiusRollPaint();
}
// Flip: another half turn the same way round, from the side it is going to.
// Pressed again it rolls on, back to the side it began on.
function mobiusFlip() {
  if (!MOBIUS_H) return false;
  mobiusRollTo(Math.round(mobiusRollTarget / Math.PI) * Math.PI + Math.PI);
  return true;
}
function mobiusFlipHold(held) {
  if (!MOBIUS_H) return;
  if (held) {
    if (REDUCED_MOTION_QUERY.matches) return;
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
  if (!shown) return;
  const other = !!mobiusStripFace();
  if (button.getAttribute("aria-pressed") === String(other)) return;
  button.setAttribute("aria-pressed", String(other));
  const words = other
    ? "Flip back — roll the Möbius strip over again, to the side it began on"
    : "Flip — roll the Möbius strip inside out, to see its other side";
  button.setAttribute("aria-label", `${words}; hold to keep it turning`);
  button.title = `${words} · hold to keep it turning`;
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
  MOBIUS_MAIN_STRIP = !MOBIUS_MAIN_STRIP;
  try { localStorage.setItem(MOBIUS_MAIN_STORAGE_KEY, MOBIUS_MAIN_STRIP ? "1" : "0"); } catch (_) {}
  takeCameraControl(true);
  mobiusSettleCamera();
  if (!MOBIUS_MAIN_STRIP) cam.y = clampCameraY(cam.y);
  syncMapProjectionSwapControl();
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
