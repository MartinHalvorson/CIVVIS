"use strict";

// A world that is a Möbius strip: a sheet walled east and west whose north
// edge is its own south edge, turned over. Walk off the top and you arrive at
// the bottom of the opposite side. Loaded ahead of the renderer, which asks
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
// What is different on a strip:
//   - a position past the top or bottom row is a tile of the sheet, mirrored
//     east for west (`mobiusFold`). `key` reads every position through that,
//     so anything that asks "which tile is this" gets the tile.
//   - the sheet is drawn with four more rows above it and four below: the far
//     end's rows as they are met across the seam (`mobiusSheetTiles`). A unit
//     or a city standing in them is drawn in both places
//     (`mobiusWithGhosts`), and it is one unit.
//   - a unit that walks over the seam walks into those rows and is at the
//     same moment walking out of them at the far end (`mobiusUnitView`); the
//     camera that follows it cuts to the far end rather than flying the
//     length of the world (`mobiusCameraCut`).
//   - the minimap is the strip itself, in three dimensions, with the ground
//     gliding round its half twist. "Swap maps" puts the strip on the main
//     map and the flat sheet in the minimap.

// How many rows of the far end are drawn past each end of the sheet.
const MOBIUS_GHOST_ROWS = 4;
// The strip the page is holding: its rows and columns, or zero when the world
// is anything else. Read by `key` on every call, so they are plain numbers.
let MOBIUS_H = 0, MOBIUS_W = 0;
// A ghost tile's own direction `d`, in the renderer's DIRS order, is the real
// tile's direction MOBIUS_EDGE_MIRROR[d]: east for west.
const MOBIUS_EDGE_MIRROR = [3, 2, 1, 0, 5, 4];
const MOBIUS_MAIN_STORAGE_KEY = "civvis.mobius.main-strip";
let MOBIUS_MAIN_STRIP = (() => {
  try { return localStorage.getItem(MOBIUS_MAIN_STORAGE_KEY) === "1"; } catch (_) { return false; }
})();

function mobiusMap(st) {
  return st?.map?.shape === "mobius";
}
// Called wherever the page takes up a state's tiles.
function mobiusSync(st) {
  const strip = mobiusMap(st);
  MOBIUS_H = strip ? st.map.height : 0;
  MOBIUS_W = strip ? st.map.width : 0;
}

// ------------------------------------------------------------------ topology
// A position anywhere on the unrolled strip, read back onto the sheet.
function mobiusFold(p) {
  const row = p[1];
  if (!MOBIUS_H || (row >= 0 && row < MOBIUS_H)) return p;
  const turns = Math.floor(row / MOBIUS_H), onSheet = row - turns * MOBIUS_H;
  let col = p[0] + Math.floor(row / 2);
  if (turns & 1) col = MOBIUS_W - 1 - col;
  return [col - Math.floor(onSheet / 2), onSheet];
}
function mobiusKey(p) {
  const q = mobiusFold(p);
  return q[0] + "," + q[1];
}
// The copy of a position `turns` sheets further south (north when negative):
// every other copy is a mirror image.
function mobiusImage(p, turns) {
  if (!turns) return p;
  const row = p[1] + turns * MOBIUS_H;
  let col = p[0] + Math.floor(p[1] / 2);
  if (turns & 1) col = MOBIUS_W - 1 - col;
  return [col - Math.floor(row / 2), row];
}
// The same in the renderer's map space. The mirror is about the line the
// sheet's own middle is on: odd rows sit half a hex east of even ones.
function mobiusPeriod() { return MOBIUS_H * 1.5 * S; }
function mobiusMirrorX() { return S * SQ3 * (MOBIUS_W - 0.5); }
function mobiusGlide(point, turns) {
  if (!turns) return point;
  return {x:(turns & 1) ? mobiusMirrorX() - point.x : point.x,
          y:point.y + turns * mobiusPeriod(), lift:point.lift || 0};
}
function mobiusDist(a, b) {
  const plain = (p, q) => {
    const dq = p[0] - q[0], dr = p[1] - q[1];
    return Math.max(Math.abs(dq), Math.abs(dr), Math.abs(dq + dr));
  };
  return Math.min(plain(a, b), plain(a, mobiusImage(b, 1)), plain(a, mobiusImage(b, -1)));
}
// Whether a row of the unrolled strip is drawn at all: the sheet and the
// ghost rows past each end.
function mobiusRowIsDrawn(row) {
  return row >= -MOBIUS_GHOST_ROWS && row < MOBIUS_H + MOBIUS_GHOST_ROWS;
}

// ---------------------------------------------------------------- ghost rows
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
// Which way a thing on the sheet is seen again past an end of it: the top
// rows below the bottom, the bottom rows above the top, the rest nowhere.
function mobiusGhostTurn(pos) {
  if (pos[1] < MOBIUS_GHOST_ROWS) return 1;
  if (pos[1] >= MOBIUS_H - MOBIUS_GHOST_ROWS) return -1;
  return 0;
}
// The tiles the flat map draws: the sheet, then the ghost rows.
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
// the rows that are drawn twice. The copy is the thing itself with another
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

// The ghost rows are the map, drawn again, and without a mark nobody could
// tell where the sheet ends: a veil over each band, a dashed line on the seam
// and a few words say that what is past the line is the far end's rows turned
// over, and that anything standing there is standing here too.
function mobiusVeilSeams() {
  if (!MOBIUS_H || mobiusMainIsStrip() || !state) return;
  const scale = DPR * cam.scale;
  const view = (x, y) => mapPointToView({x, y, lift:0});
  const left = -S * SQ3, right = mobiusMirrorX() + S * SQ3;
  const last = (MOBIUS_H - 1) * 1.5 * S, deep = MOBIUS_GHOST_ROWS * 1.5 * S + 0.6 * S;
  cx.save();
  cx.setTransform(scale, 0, 0, scale * cameraTiltProjection(), DPR * MAPW / 2, DPR * MAPH / 2);
  for (const [seam, far, words] of [
    [-0.75 * S, -0.75 * S - deep, "ACROSS THE SEAM \u00b7 the bottom rows again, turned over"],
    [last + 0.75 * S, last + 0.75 * S + deep, "ACROSS THE SEAM \u00b7 the top rows again, turned over"]]) {
    const [ax, ay] = view(left, seam), [bx, by] = view(right, seam);
    const [cx2, cy2] = view(right, far), [dx, dy] = view(left, far);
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
    // Inside the band, just past the line, under the middle of the stage.
    const focus = mapFocusPoint();
    const over = Math.max(left + S * 6, Math.min(right - S * 6, screenToWorld(focus.x, focus.y)[0]));
    const [tx, ty] = view(over, seam + (far - seam) * 0.16);
    cx.font = `600 ${11 / cam.scale}px system-ui, sans-serif`;
    cx.textAlign = "center"; cx.textBaseline = "middle";
    cx.lineWidth = 3 / cam.scale; cx.strokeStyle = "rgba(6,10,16,.85)";
    cx.strokeText(words, tx, ty);
    cx.fillStyle = "rgba(255,232,170,.95)";
    cx.fillText(words, tx, ty);
  }
  cx.restore();
}

// ------------------------------------------------------------ units in motion
// A map point for a tile. Chained from a nearby point, the copy of the tile
// nearest that point: a route over the seam is then drawn straight on into
// the ghost rows instead of back down the length of the world. `turn` says
// which copy it was.
function mobiusUnitMapPoint(p, nearX, nearY, lift) {
  const x = S * SQ3 * (p[0] + p[1] / 2), y = S * 1.5 * p[1];
  if (nearY === null || nearY === undefined) return {x, y, lift, turn:0};
  let best = null;
  for (let turn = -2; turn <= 2; turn++) {
    const copy = mobiusGlide({x, y}, turn);
    const dx = copy.x - (nearX ?? copy.x), dy = copy.y - nearY;
    const far = dx * dx + dy * dy;
    if (!best || far < best.far - 1e-6 || (Math.abs(far - best.far) <= 1e-6 && turn === 0))
      best = {x:copy.x, y:copy.y, lift, turn, far};
  }
  return {x:best.x, y:best.y, lift, turn:best.turn};
}
// How this copy of a moving unit is put on the view. The tween ends on copy
// `mv.turn` of the unit's tile, so the unit itself (copy 0) and its ghost
// (copy `mobiusGhost`) are that tween slid along the strip. Null while a
// ghost is still out past the rows that are drawn.
function mobiusUnitView(unit, mv, now) {
  const turns = (unit.mobiusGhost || 0) - (mv.turn || 0);
  if (!turns) return mapPointToView;
  if (unit.mobiusGhost) {
    const at = sampleUnitMove(mv, now);
    const row = (at.y + turns * mobiusPeriod()) / (1.5 * S);
    if (row < -MOBIUS_GHOST_ROWS - 1 || row > MOBIUS_H + MOBIUS_GHOST_ROWS) return null;
  }
  return point => mapPointToView(mobiusGlide(point, turns));
}

// -------------------------------------------------------------------- camera
// How far past each end of the sheet the camera may look.
function mobiusGhostSpan() {
  return MOBIUS_H ? MOBIUS_GHOST_ROWS * 1.5 * S : 0;
}
// Going to a tile that is nearer over the seam than down the sheet: put the
// camera where it already is on the far side, so the flight is the short one
// it looks like. The view turns over as it does, which is the strip.
function mobiusCameraCut(pos) {
  if (!MOBIUS_H || !Array.isArray(pos)) return;
  const period = mobiusPeriod(), y = S * 1.5 * pos[1];
  const direct = Math.abs(y - cam.y), margin = 3 * S;
  let turns = 0;
  if (Math.abs(y + period - cam.y) < direct - margin) turns = 1;
  else if (Math.abs(y - period - cam.y) < direct - margin) turns = -1;
  if (!turns) return;
  cam.x = mobiusMirrorX() - cam.x;
  cam.y -= turns * period;
  if (!mobiusMainIsStrip()) cam.y = clampCameraY(cam.y);
}
// A camera following a unit goes with it into the ghost rows, and when the
// unit is then at the far end of the sheet the camera is too: the same view,
// turned over, and not a flight the length of the world.
function mobiusFollowCut(subject) {
  if (!MOBIUS_H || !subject) return;
  const turns = Math.round((subject.y - cam.y) / mobiusPeriod());
  if (!turns) return;
  cam.y += turns * mobiusPeriod();
  if (turns & 1) cam.x = mobiusMirrorX() - cam.x;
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
// The band is a ring seen from above and in front, with its half twist taken
// up evenly all the way round. The map slides along it like a belt. On the
// main map the camera is always at the front; in the minimap its footprint
// moves with the tiles. At the back the map is seen from underneath: a strip
// has one side.
const MOBIUS_STRIP_HALF_WIDTH = 0.5;        // of the ring's radius
const MOBIUS_STRIP_ELEVATION = 50 * Math.PI / 180;
// One lap reverses the across-strip coordinate. Only two laps bring it home.
const MOBIUS_MINI_LOOP_MS = 72000;
const MOBIUS_MINI_ROCK = 4 * Math.PI / 180;
const MOBIUS_MINI_PAINT_MS = 1000 / 30;
const MOBIUS_MINI_PAINT_SHARE = 0.08;
let mobiusStripPitch = MOBIUS_STRIP_ELEVATION;
let mobiusStripHits = {mini:null, main:null};
let mobiusStripGeometry = {tiles:null, cells:null};
let mobiusShadeCache = new Map();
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
// Each tile's centre and corners in map space, kept until the tiles change.
function mobiusStripCells(tiles) {
  if (mobiusStripGeometry.tiles === tiles) return mobiusStripGeometry.cells;
  const cells = [];
  for (const tile of tiles) {
    const x = S * SQ3 * (tile.pos[0] + tile.pos[1] / 2), y = S * 1.5 * tile.pos[1];
    const corners = new Float64Array(12);
    for (let i = 0; i < 6; i++) {
      const angle = Math.PI / 180 * (60 * i - 30);
      corners[i * 2] = x + S * 1.04 * Math.cos(angle);
      corners[i * 2 + 1] = y + S * 1.04 * Math.sin(angle);
    }
    cells.push({tile, x, y, corners});
  }
  mobiusStripGeometry = {tiles, cells};
  return cells;
}
// The picture's frame for a canvas of this size: where the ring's centre goes
// and how many pixels its radius is.
function mobiusStripFrame(width, height, zoom, pitch) {
  const reach = 1 + MOBIUS_STRIP_HALF_WIDTH;
  const tall = reach * Math.sin(pitch) + MOBIUS_STRIP_HALF_WIDTH * Math.cos(pitch);
  const fit = Math.min((width - 8) / (2 * reach), (height - 8) / (2 * tall));
  const scale = Math.max(1, fit * zoom);
  // Zoomed in, the picture is held on the front of the ring, which is where
  // the camera's own ground is.
  const front = Math.sin(pitch) * scale;
  const slide = zoom > 1 ? Math.min(front, front * (1 - 1 / zoom) * 1.15) : 0;
  return {cx:width / 2, cy:height / 2 - slide, scale, pitch,
          sin:Math.sin(pitch), cos:Math.cos(pitch)};
}
// A map-space point on the band. `turns` is how many times round the point's
// own tile was brought to get it into the half-turn either side of the front.
function mobiusStripPoint(frame, phase, x, y, turns, out) {
  const period = mobiusPeriod();
  const halfWidth = S * SQ3 * (MOBIUS_W + 0.5) / 2;
  let across = (x - mobiusMirrorX() / 2) / halfWidth;
  if (turns & 1) across = -across;
  const round = 2 * Math.PI * y / period - phase - 2 * Math.PI * turns;
  // North is to the right of the front and east is toward the viewer, which
  // is the sheet turned a quarter and not mirrored.
  const bearing = -Math.PI / 2 - round;
  const twist = MOBIUS_STRIP_ELEVATION - Math.PI / 2 + round / 2;
  const reach = 1 + MOBIUS_STRIP_HALF_WIDTH * across * Math.cos(twist);
  const px = reach * Math.cos(bearing), py = reach * Math.sin(bearing);
  const pz = MOBIUS_STRIP_HALF_WIDTH * across * Math.sin(twist);
  out[0] = frame.cx + frame.scale * px;
  out[1] = frame.cy - frame.scale * (py * frame.sin + pz * frame.cos);
  out[2] = py * frame.cos - pz * frame.sin;       // further is larger
  return out;
}
function mobiusStripTurns(phase, y) {
  return Math.round((2 * Math.PI * y / mobiusPeriod() - phase) / (2 * Math.PI));
}
// How squarely the band faces the viewer where the map is `round` radians on
// from the front.
function mobiusStripLight(frame, round) {
  const twist = MOBIUS_STRIP_ELEVATION - Math.PI / 2 + round / 2;
  const bearing = -Math.PI / 2 - round;
  // The band's normal, against the line of sight.
  const ny = -Math.sin(twist) * Math.sin(bearing), nz = Math.cos(twist);
  const facing = Math.abs(-ny * frame.cos + nz * frame.sin);
  return 0.56 + 0.44 * facing;
}
function mobiusStripPhase() {
  return 2 * Math.PI * cam.y / mobiusPeriod();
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
  const edge = S * SQ3 * (MOBIUS_W + 0.5) / 2;
  const period = mobiusPeriod(), frontY = phase * period / (2 * Math.PI);
  for (let step = 0; step <= 192; step++) {
    const y = frontY + period * (2 * step / 192 - 1);
    mobiusStripPoint(frame, phase, mobiusMirrorX() / 2 + edge, y, 0, point);
    step ? context.lineTo(point[0], point[1]) : context.moveTo(point[0], point[1]);
  }
  context.stroke();
  context.restore();

  const visible = new Set((state.turn_visible || state.visible || []).map(key));
  const units = new Map(), cities = new Map();
  if (typeof mapLens === "undefined" || mapLens !== "empire")
    for (const unit of state.units || []) units.set(key(unit.pos), unit);
  for (const city of state.cities || []) cities.set(key(city.pos), city);
  const drawn = [];
  for (const cell of mobiusStripCells(state.map.tiles)) {
    const turns = mobiusStripTurns(phase, cell.y);
    const points = new Float64Array(12);
    for (let i = 0; i < 6; i++) {
      mobiusStripPoint(frame, phase, cell.corners[i * 2], cell.corners[i * 2 + 1], turns, point);
      points[i * 2] = point[0]; points[i * 2 + 1] = point[1];
    }
    mobiusStripPoint(frame, phase, cell.x, cell.y, turns, point);
    const round = 2 * Math.PI * cell.y / mobiusPeriod() - phase - 2 * Math.PI * turns;
    drawn.push({cell, points, x:point[0], y:point[1], depth:point[2], round});
  }
  drawn.sort((a, b) => b.depth - a.depth);
  const tint = TERRITORY_TINT_SCALE;
  const dot = Math.max(1.1, frame.scale * Math.PI / Math.max(1, MOBIUS_H) * 0.42);
  for (const entry of drawn) {
    const tile = entry.cell.tile, k = key(tile.pos);
    const light = mobiusStripLight(frame, entry.round) * (visible.has(k) ? 1 : 0.5);
    const path = () => {
      context.beginPath();
      context.moveTo(entry.points[0], entry.points[1]);
      for (let i = 1; i < 6; i++) context.lineTo(entry.points[i * 2], entry.points[i * 2 + 1]);
      context.closePath();
    };
    path();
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
  const period = mobiusPeriod(), reach = S * SQ3 * (MOBIUS_W + 0.5) / 2;
  const middle = mobiusMirrorX() / 2;
  const walked = [];
  for (let edge = 0; edge < corners.length; edge++) {
    const [ax, ay] = corners[edge], [bx, by] = corners[(edge + 1) % corners.length];
    for (let step = 0; step < 12; step++) {
      const t = step / 12;
      const x = Math.max(middle - reach, Math.min(middle + reach, ax + (bx - ax) * t));
      // Less than a whole lap around the camera, so a frame taller than the
      // world can't lap itself.
      const y = Math.max(cam.y - period * 0.46, Math.min(cam.y + period * 0.46, ay + (by - ay) * t));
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
  const wait = Math.max(MOBIUS_MINI_PAINT_MS, mobiusMiniPaintCost / MOBIUS_MINI_PAINT_SHARE);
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
// The strip as the main map. The camera's place on the sheet is still what
// says where it is looking; going round the strip any number of times is the
// same place, so it is kept on the sheet.
function mobiusDrawMain() {
  if (!mobiusMainIsStrip() || !state) return false;
  mobiusSettleCamera();
  cx.setTransform(1, 0, 0, 1, 0, 0);
  cx.fillStyle = "#0a0e14";
  cx.fillRect(0, 0, cv.width, cv.height);
  cx.setTransform(DPR, 0, 0, DPR, 0, 0);
  mobiusStripPaint(cx, MAPW, MAPH, "main", Math.max(0.6, Math.min(3.2, cam.scale)) / 0.9);
  cx.globalAlpha = 1;
  return true;
}
function mobiusSettleCamera() {
  const period = mobiusPeriod();
  const turns = Math.floor((cam.y + 0.75 * S) / period);
  if (!turns) return;
  cam.y -= turns * period;
  if (turns & 1) cam.x = mobiusMirrorX() - cam.x;
}
// A drag across the strip turns it: sideways sends the map round, and up or
// down tips the ring. True when the drag was the strip's to take.
function mobiusStripDrag(drag, dx, dy) {
  if (!mobiusMainIsStrip()) return false;
  if (drag.mobiusPitch === undefined) drag.mobiusPitch = mobiusStripPitch;
  const frame = mobiusStripFrame(MAPW, MAPH, Math.max(0.6, Math.min(3.2, cam.scale)) / 0.9,
                                 mobiusStripPitch);
  // A pixel of drag at the front of the ring is a pixel of the map there.
  cam.x = drag.cx;
  cam.y = drag.cy + dx / Math.max(1, frame.scale) * mobiusPeriod() / (2 * Math.PI);
  mobiusStripPitch = Math.max(0.3, Math.min(1.45, drag.mobiusPitch + dy * 0.006));
  return true;
}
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
