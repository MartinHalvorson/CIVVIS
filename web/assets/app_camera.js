"use strict";

// The unit flag and the camera following it sample the same walk.
// All positions are projected from the current view on each frame.

// A caller passing a nearby point is chaining a path together and wants each
// leg drawn beside the last across either seam; everyone else wants the copy
// the map itself drew nearest the camera.
function unitMapPoint(p, nearX = null, nearY = null) {
  const t = TMAP.get(key(p));
  const x = wrapX(S * SQ3 * (p[0] + p[1] / 2), nearX);
  const y = wrapY(S * 1.5 * p[1], nearY);
  return {x, y, lift:t ? elev(t) : 0};
}
function mapPointToView(point) {
  const wx = point.x - cam.x, wy = point.y - cam.y;
  return [COSR * wx - SINR * wy,
          (SINR * wx + COSR * wy) * YS - (point.lift || 0)];
}
function worldXY(p) {
  return mapPointToView(unitMapPoint(p));
}
function sampleUnitMove(mv, now = performance.now()) {
  const e = Math.min(1, Math.max(0, (now - mv.t0) / mv.dur));
  const ee = easeIO(e);
  const legFloat = Math.min(mv.steps - 1e-9, ee * mv.steps);
  const leg = Math.floor(legFloat), local = legFloat - leg;
  const from = mv.mapPoints[leg], to = mv.mapPoints[leg + 1];
  const arc = !leg && mv.fromArc ? mv.fromArc + (1 - mv.fromArc) * local : local;
  return {
    e, leg, local, arc, hop:Math.sin(arc * Math.PI) * 2.4,
    clearance: movingResourceClearance(mv, ee),
    x:from.x + (to.x - from.x) * local,
    y:from.y + (to.y - from.y) * local,
    lift:from.lift + (to.lift - from.lift) * local,
    headingX:to.x - from.x, headingY:to.y - from.y,
  };
}
// The globe projects each tile again as the camera turns. If a second
// order interrupts a step, keep the fraction of each tile at the join,
// so the next frame can project that same point in the new view.
function interruptedWalkOrigin(move, sample) {
  if (!sample || sample.e >= 1) return null;
  const weights = new Map(!sample.leg && move.fromCells ||
                          [[key(move.positions[sample.leg]), 1]]);
  for (const [id, weight] of weights) {
    const left = weight * (1 - sample.local);
    if (left < 1e-6) weights.delete(id);
    else weights.set(id, left);
  }
  const next = key(move.positions[sample.leg + 1]);
  weights.set(next, (weights.get(next) || 0) + sample.local);
  return weights;
}
// The walk along these tiles, on from where `cur`, one still under way, has got to.
function walkAlong(unitId, positions, now, cur) {
  const current = cur ? sampleUnitMove(cur, now) : null;
  let nearX = current?.x ?? cam.x, nearY = current?.y ?? cam.y;
  const mapPoints = positions.map(pos => {
    const point = unitMapPoint(pos, nearX, nearY);
    nearX = point.x; nearY = point.y;
    return point;
  });
  if (current) mapPoints[0] = {x:current.x, y:current.y, lift:current.lift};
  const start = mapPoints[0], end = mapPoints[mapPoints.length - 1];
  const steps = Math.max(1, mapPoints.length - 1);
  // A second step can arrive while the first is still in flight.
  return {mapX:start.x, mapY:start.y, mapLift:start.lift,
          mapPoints, steps, positions, fromClearance:current?.clearance,
          fromArc:current && current.e < 1 ? current.arc : 0,
          fromCells:interruptedWalkOrigin(cur, current),
          t0: now, dur: unitMoveDuration(unitId, steps), turn: end.turn || 0};
}
// ---- A unit sets off when it is told to
//
// The engine's answer to an order takes a tenth of a second and more on an old
// laptop, and drawing it as long again. The page knows already where the unit can
// get to this turn, and by which tiles: the engine has said so for the line drawn
// while the order was being aimed (`routePreview`). So the walk begins with the
// order, and the answer finds the unit on its way. The engine decides all the
// same: where its answer is another walk the unit goes on from where it is
// (`animateDiff`), and where it is none the unit turns back (`turnBackEarly`).
function setOffAtOnce(unitId, to) {
  if (mapLens === "empire" || state?.map?.zones) return;
  const unit = state?.units?.find(candidate => candidate.id === unitId);
  if (!unit || anim.moves.has(unit.id)) return;
  const positions = routeThisTurn(unit, to);
  if (!positions) return;
  const walk = walkAlong(unit.id, positions, performance.now(), null);
  walk.early = true;
  anim.moves.set(unit.id, walk);
}
// The tiles this turn's walk to there crosses, where the page knows them: a step
// of the route says in which turn it is taken, this one being 0.
function routeThisTurn(unit, to) {
  const aimed = routePreview?.unit === unit.id && routePreview.from === key(unit.pos) ? routePreview.path : [];
  const end = aimed[aimed.length - 1];
  if (!end || end[0] !== to[0] || end[1] !== to[1]) return null;
  const now = aimed.filter(step => !step[2]);
  return now.length ? [unit.pos, ...now.map(([q, r]) => [q, r])] : null;
}
// It was refused, or nobody answered: the unit stands where it stood.
function turnBackEarly(unitId) {
  if (!anim.moves.get(unitId)?.early) return;
  anim.moves.delete(unitId);
  gpuNeedsSettledPaint = true;
}
function animatedUnitMapPoint(unit, now = performance.now()) {
  const movement = anim.moves.get(unit.id);
  return movement ? sampleUnitMove(movement, now) : unitMapPoint(unit.pos);
}
// A press belongs to the flag on the last picture. A walker may already have
// a different destination in the next observation. On a stack the nearest
// flag wins, and pressing the tile between flags still cycles the stack.
const unitFlagHits = new Map();
function flagAt(sx, sy) {
  let picked = null, best = Infinity;
  for (const [unit, hit] of unitFlagHits) {
    let x = hit.x, y = hit.y, r = hit.r;
    if (hit.flat) {
      // The flat renderer can slide a cached picture under the walkers.
      const dx = hit.cx - cam.x, dy = hit.cy - cam.y;
      x = MAPW / 2 + (x + COSR * dx - SINR * dy) * cam.scale;
      y = MAPH / 2 + (y + (SINR * dx + COSR * dy) * YS) * cam.scale * cameraTiltProjection();
      r *= cam.scale;
    }
    const d = Math.hypot(x - sx, y - sy);
    if (d <= Math.max(4, r) && d <= best) { best = d; picked = unit; }
  }
  return picked;
}
function stopCameraFollow() {
  if (!cameraFollowManual) return;
  cameraFollowManual = null;
  if (cameraZoom?.kind === "focus") cameraZoom = null;
  document.getElementById("unit-focus").hidden = true;
}
function syncCameraFollow(unit) {
  if (!unit) { stopCameraFollow(); return; }
  cameraFollowManual = unit;
  const badge = document.getElementById("unit-focus");
  const label = civName(unit.owner) + " · " + titleCase(unit.type);
  const name = document.getElementById("unit-focus-name");
  if (name.textContent !== label) name.textContent = label;
  const color = pcol(unit.owner);
  if (badge.style.getPropertyValue("--jersey") !== color) badge.style.setProperty("--jersey", color);
  if (badge.hidden) badge.hidden = false;
}
function startCameraFollow(unit) {
  const entering = !cameraFollowManual;
  takeCameraControl();
  if (tetraNetIsOpen()) TETRA_NET.zoom = Math.max(2, TETRA_NET.zoom);
  else if (mobiusMainIsStrip()) mobiusZoom = Math.max(2, mobiusZoom);
  else {
    if (planetMap()) skyReturnHome();
    if (entering) cam.scale = Math.max(cam.scale, 1.12);
  }
  syncCameraFollow(unit);
  // Road traders have a flag and a route but no unit to ask /intel about.
  if (typeof unit.id === "number") readUnitIntel(unit.pos, "move", true, unit);
  else if (clearUnitIntel()) modeline();
  repaintMap();
}
function exitUnitFocus() {
  stopCameraFollow();
  if (clearUnitIntel()) modeline();
  repaintMap();
}

// Turn steps and asynchronous repaints can draw without an animation tick.
// Compose at paint time and give the flag exactly the same sample time.
function advanceCameraFollow() {
  const unit = cameraFollowManual;
  return !!unit && (anim.moves.has(unit.id) || anim.slotMoves.has(unit.id));
}
function frameFollowedUnit(unit, now) {
  if (tetraNetIsOpen()) {
    const marker = tetraNetLayout().tiles.get(key(unit.pos))?.marker;
    if (marker) {
      const {x, y, scale} = tetraNetFrame();
      const step = scale / Math.max(1, PLANET.frequency);
      const offset = strategicUnitStackPlacement(strategicUnitStackSlots(state.units), unit, Math.max(3, step * .4));
      TETRA_NET.x = marker[0] + (x + offset.x - MAPW / 2) / scale;
      TETRA_NET.y = marker[1] + (y + offset.y - MAPH / 2) / scale;
    }
    return;
  }
  if (mobiusMainIsStrip()) {
    const p = unitMapPoint(unit.pos);
    cam.x = mobiusFace(p.x); cam.y = p.y;
    return;
  }
  const slots = strategicUnitStackSlots(mapUnits(), now);
  const tile = TMAP.get(key(unit.pos));
  if (planetMap()) {
    const cell = PLANET?.cells.get(key(unit.pos));
    if (!cell || !tile) return;
    // A cell is a direction on the sphere. Blend the same legs (including
    // interrupted ones) as planetUnitWalk, even across a seam or a pole.
    const move = anim.moves.get(unit.id);
    const sample = move && sampleUnitMove(move, now);
    const weights = move && interruptedWalkOrigin(move, sample);
    let point = cell.center;
    if (weights) {
      point = [0, 0, 0];
      for (const [id, weight] of weights) {
        const from = PLANET.cells.get(id)?.center || cell.center;
        for (let i = 0; i < 3; i++) point[i] += from[i] * weight;
      }
    }
    const [sx, sy] = planetStageCenter();
    skyLean({id:"earth", point, sx, sy}, 1);
    const geometry = planetCellEntry(tile, planetCamera(), cam.scale, sx, sy);
    if (!geometry) return;
    const radius = planetCellInradius(geometry);
    const offset = strategicResourceUnitPlacement(tile,
      strategicUnitStackPlacement(slots, unit, radius), radius, sample);
    if (offset.x || offset.y || sample)
      skyLean({id:"earth", point, sx:sx - offset.x,
               sy:sy - (offset.y - (sample?.hop || 0)) * planetGroundProjection()}, 1);
    return;
  }
  const p = animatedUnitMapPoint(unit, now);
  const radius = flatStrategicUnitInradius();
  const offset = strategicResourceUnitPlacement(tile,
    strategicUnitStackPlacement(slots, unit, radius), radius, p);
  // Undo the same rotation and dimetric projection as mapPointToView.
  const dy = (offset.y - p.lift - (p.hop || 0)) / YS;
  cam.x = p.x + COSR * offset.x + SINR * dy;
  cam.y = p.y - SINR * offset.x + COSR * dy;
}

// Four short arcs leave the glyph and its health bar unobstructed.
function drawUnitFocus(unit) {
  const hit = unitFlagHits.get(unit);
  if (!hit) return;
  const r = Math.max(10, hit.r * (hit.flat ? cam.scale : 1) + 4);
  cx.save();
  cx.setTransform(DPR, 0, 0, DPR, 0, 0);
  cx.translate(MAPW / 2, MAPH / 2);
  cx.lineCap = "round";
  cx.beginPath();
  for (let i = 0; i < 4; i++) {
    const angle = (i + .5) * Math.PI / 2, arc = Math.min(.35, 6 / r);
    cx.moveTo(r * Math.cos(angle - arc), r * Math.sin(angle - arc));
    cx.arc(0, 0, r, angle - arc, angle + arc);
  }
  cx.strokeStyle = "#15140ede"; cx.lineWidth = 3.5; cx.stroke();
  cx.strokeStyle = "#ffdf87"; cx.lineWidth = 1.8; cx.stroke();
  cx.restore();
}

// Automatic composition for the flat map and globe: whole-world views, the
// Pangaea overview, and the watched civilization's territory or war front.
// The renderer owns the camera and its manual inputs.

// ---- The compass needle follows a moving map from a distance
//
// A picture in which only the map has moved costs the browser the map. One style
// changed on the page beside it, and the page is styled, painted and put into
// layers again for that picture. A zoom towards the pointer turns the globe by a
// hair in every picture, and so the needle did that to nearly all of them
// (docs/VIEWER_SMOOTHNESS.md, 2026-12-25). It is moved by the picture when it has
// a turn to show: two degrees are a third of a pixel at its tip. Less than that is
// shown when a quarter of a second has gone by.
const NEEDLE_STEP = Math.PI / 90, BEARING_SETTLES_MS = 250;
let needleShown = null, bearingTimer = 0;
function turnCompassNeedle(r) {
  if (!compassNeedle || r === needleShown) return;
  if (needleShown !== null && Math.abs(r - needleShown) < NEEDLE_STEP) {
    bearingTimer ||= setTimeout(settleBearing, BEARING_SETTLES_MS);
    return;
  }
  needleShown = r;
  compassNeedle.style.transform = `rotate(${r}rad)`;
}
function settleBearing() {
  clearTimeout(bearingTimer); bearingTimer = 0;
  if (compassNeedle && needleShown !== null && needleShown !== cam.rot) {
    needleShown = cam.rot;
    compassNeedle.style.transform = `rotate(${cam.rot}rad)`;
  }
}

const EMPIRE_RECON_UNITS = new Set(["scout", "skirmisher", "ranger", "spec_ops"]);
const EMPIRE_STRATEGIC_UNITS = new Set(["settler", "aircraft_carrier"]);

// The dedicated display is filmed beside Civilization VI, and there the
// watched seat's whole empire is the whole map. It stays close on where that
// civilization is acting instead, like the Civ VI camera beside it
// (CivvisControlMapView.lua). Heat comes from each observation: our wounded
// units, our units in contact with an enemy, enemy cities we stand beside (the
// more so as their walls fall), our cities with an enemy at the gate. Plus
// what changed since the last one: tiles our units arrived on (live unit ids
// are not stable from turn to turn, so arrivals are counted per tile) and
// cities that became ours. Changes halve in weight every turn. The frame is
// the neighbourhood of the hottest area's hottest tile. It moves on only when
// another area is clearly hotter and far enough away to be a different place,
// at most once per hold: one front at a time, not a camera chasing each unit.
// The frame matches the native Civ VI view held zoomed out (CivvisControlMapView FOCUS_ZOOM 0.80).
const ACTIVE_AREA = {radius:3, frame:8, reaimTiles:4, reaimMargin:1.25, holdMs:4000, memoryTurns:4};
let activeAreaTrack = null;
function activeAreaTally(st, player) {
  const units = new Map(), cities = new Map();
  for (const unit of st.units || []) {
    if (unit.owner !== player || !unit.pos) continue;
    const k = key(unit.pos), prior = units.get(k);
    units.set(k, {pos:unit.pos, w:(prior?.w || 0) + (militaryUnit(unit) ? .5 : .25)});
  }
  for (const city of st.cities || [])
    if (city.owner === player && city.pos) cities.set(key(city.pos), city.pos);
  return {units, cities};
}
function activeAreaRemember(track, st, player) {
  const turn = Number(st.turn) || 0;
  const tally = activeAreaTally(st, player);
  const add = (pos, weight) => {
    const k = key(pos), old = track.memory.get(k);
    const kept = old ? old.w * .5 ** Math.max(0, turn - old.turn) : 0;
    track.memory.set(k, {pos, w:kept + weight, turn});
  };
  if (track.tally) {
    for (const [k, here] of tally.units) {
      const gained = here.w - (track.tally.units.get(k)?.w || 0);
      if (gained > 0) add(here.pos, gained);
    }
    for (const [k, pos] of tally.cities) if (!track.tally.cities.has(k)) add(pos, 8);
  }
  track.tally = tally;
  for (const [k, spot] of track.memory)
    if (turn - spot.turn > ACTIVE_AREA.memoryTurns || spot.turn > turn) track.memory.delete(k);
}
function cameraWarEnemies(st, player, ignoreBarbarians = false) {
  return new Set((st.players || []).filter(other =>
    other.id !== player && other.alive !== false && other.at_war_with_me &&
    (!ignoreBarbarians || !other.is_barbarian)).map(other => other.id));
}
function activeAreaSpots(track, st, player, enemies = cameraWarEnemies(st, player)) {
  const turn = Number(st.turn) || 0;
  const ours = (st.units || []).filter(unit => unit.owner === player && militaryUnit(unit));
  const hostile = (st.units || []).filter(unit => enemies.has(unit.owner) && militaryUnit(unit));
  // An ordinary activity shot includes domestic movement and city founding.
  // A war shot only counts visible contact with that civilization's enemies.
  const spots = track ? [...track.memory.values()].map(spot =>
    ({pos:spot.pos, heat:spot.w * .5 ** Math.max(0, turn - spot.turn)})) : [];
  for (const unit of ours) {
    const inContact = hostile.some(enemy => whexDist(enemy.pos, unit.pos) <= 2);
    if (!track && !inContact) continue;
    const hp = Number.isFinite(Number(unit.hp)) ? Number(unit.hp) : 100;
    const heat = Math.max(0, 100 - hp) / 100 * 3 + (inContact ? 1 : 0);
    if (heat > 0) spots.push({pos:unit.pos, heat});
  }
  for (const city of st.cities || []) {
    const hpLost = Math.max(0, 1 - (Number(city.hp) || 0) / 200);
    const wallLost = Number(city.wall_max) > 0
      ? Math.max(0, 1 - (Number(city.wall_hp) || 0) / Number(city.wall_max)) : 0;
    if (enemies.has(city.owner) && ours.some(unit => whexDist(unit.pos, city.pos) <= 3))
      spots.push({pos:city.pos, heat:4 + 4 * wallLost + 4 * hpLost});
    else if (city.owner === player && hostile.some(enemy => whexDist(enemy.pos, city.pos) <= 3))
      spots.push({pos:city.pos, heat:4 + 4 * hpLost});
  }
  return spots;
}
function hottestCameraArea(spots) {
  const areaHeat = pos => spots.reduce((sum, spot) =>
    whexDist(spot.pos, pos) <= ACTIVE_AREA.radius ? sum + spot.heat : sum, 0);
  let best = null, bestHeat = 0, bestOwn = 0;
  for (const spot of spots) {
    const heat = areaHeat(spot.pos);
    if (heat > bestHeat || (heat === bestHeat && spot.heat > bestOwn))
      [best, bestHeat, bestOwn] = [spot, heat, spot.heat];
  }
  return {best, bestHeat, areaHeat};
}
function activeAreaCenter(st, player, now = performance.now()) {
  let track = activeAreaTrack;
  if (!track || track.seed !== st.seed || track.player !== player || st.turn < track.turn)
    track = activeAreaTrack = {seed:st.seed, player, turn:st.turn, center:null,
                               aimedAt:-Infinity, memory:new Map(), tally:null, seen:new WeakSet()};
  if (!track.seen.has(st)) { activeAreaRemember(track, st, player); track.seen.add(st); }
  track.turn = st.turn;
  if (track.center && now - track.aimedAt < ACTIVE_AREA.holdMs) return track.center;
  const {best, bestHeat, areaHeat} = hottestCameraArea(activeAreaSpots(track, st, player));
  if (!best) {
    if (!track.center) track.center = statePlayerAnchor(st, player)?.pos || null;
    return track.center;
  }
  if (track.center && (whexDist(best.pos, track.center) < ACTIVE_AREA.reaimTiles ||
                       bestHeat < areaHeat(track.center) * ACTIVE_AREA.reaimMargin))
    return track.center;
  track.center = best.pos; track.aimedAt = now;
  return track.center;
}
function activeAreaSubjects(st, player, now = performance.now()) {
  const center = activeAreaCenter(st, player, now);
  if (!center) return [];
  return (st.map?.tiles || []).filter(tile => whexDist(tile.pos, center) <= ACTIVE_AREA.frame);
}

// The watched civilization's war front takes priority on any display. A
// declaration by itself does not move the camera. Separate the wartime track
// from the dedicated display's general activity so a settler or an old war
// cannot hold the view away from a new battle.
let warCameraTrack = null;
function warCameraSubjects(st, player, now = performance.now()) {
  const enemies = cameraWarEnemies(st, player, true);
  if (!enemies.size) { warCameraTrack = null; return []; }
  const opponents = [...enemies].sort((a, b) => a - b).join(",");
  let track = warCameraTrack;
  if (!track || track.seed !== st.seed || track.player !== player ||
      track.opponents !== opponents || st.turn < track.turn)
    track = warCameraTrack = {seed:st.seed, player, opponents, center:null, aimedAt:-Infinity};
  track.turn = st.turn;

  const {best, bestHeat, areaHeat} = hottestCameraArea(activeAreaSpots(null, st, player, enemies));
  if (!best) {
    track.center = null;
    return [];
  }
  // Hold one battle steady while the fronts trade places, but move on at
  // once when the previous front no longer has any observed contact.
  const oldHeat = track.center ? areaHeat(track.center) : 0;
  if (!oldHeat || (now - track.aimedAt >= ACTIVE_AREA.holdMs &&
      whexDist(best.pos, track.center) >= ACTIVE_AREA.reaimTiles &&
      bestHeat >= oldHeat * ACTIVE_AREA.reaimMargin)) {
    track.center = best.pos;
    track.aimedAt = now;
  }
  return (st.map?.tiles || []).filter(tile => whexDist(tile.pos, track.center) <= ACTIVE_AREA.frame);
}

// Borders and cities are the empire's durable shape. A remote unit expands
// that shape only when it carries strategic weight or belongs to meaningful
// action: an escorted/formed/promoted force, a group, or an active war front.
// This deliberately lets a lone scout (and an isolated routine unit) leave the
// composition for a while instead of turning every exploration move into a
// map-wide zoom-out.
function watchedEmpireSubjects(player) {
  if (!state || !Number.isInteger(player)) return [];
  if (watchedEmpireSubjectsCache.state === state &&
      watchedEmpireSubjectsCache.player === player)
    return watchedEmpireSubjectsCache.subjects;
  const front = warCameraSubjects(state, player);
  if (front.length) {
    watchedEmpireSubjectsCache = {state, player, subjects:front, focus:warCameraTrack.center};
    return front;
  }
  if (DEDICATED_DISPLAY) {
    const active = activeAreaSubjects(state, player);
    if (active.length) {
      watchedEmpireSubjectsCache = {state, player, subjects:active};
      return active;
    }
  }
  const cities = state.cities.filter(city => city.owner === player);
  const territory = state.map.tiles.filter(tile => tile.owner === player);
  const units = state.units.filter(unit => unit.owner === player);
  const owned = territory.map(tile => tile.pos);
  const wars = (state.wars || []).filter(war =>
    (war.ended === null || war.ended === undefined) &&
    (war.aggressor === player || war.defender === player));
  const enemies = new Set(wars.map(war =>
    war.aggressor === player ? war.defender : war.aggressor));
  const hostileSubjects = [
    ...state.cities.filter(city => enemies.has(city.owner)),
    ...state.units.filter(unit => enemies.has(unit.owner) && militaryUnit(unit)),
  ];
  const nearEmpire = unit =>
    (typeof TMAP !== "undefined" && TMAP.get(key(unit.pos))?.owner === player) ||
    cities.some(city => whexDist(city.pos, unit.pos) <= 5) ||
    owned.some(pos => whexDist(pos, unit.pos) <= 2);
  const grouped = unit => units.some(other => other.id !== unit.id &&
    whexDist(other.pos, unit.pos) <= 3);
  const atWarFront = unit => enemies.size > 0 &&
    hostileSubjects.some(enemy => whexDist(enemy.pos, unit.pos) <= 6);
  const turn = Number(state.turn) || 0;
  const importantUnits = units.filter(unit => {
    const importantByRole = EMPIRE_STRATEGIC_UNITS.has(unit.type) ||
      Number(unit.formation) > 0 || Number(unit.level) >= 3 ||
      unit.linked_to !== null && unit.linked_to !== undefined;
    const important = importantByRole || nearEmpire(unit) || grouped(unit) || atWarFront(unit);
    if (important) watchedEmpireUnitUntil.set(unit.id, turn + 3);
    return important || (watchedEmpireUnitUntil.get(unit.id) || -1) >= turn;
  });
  const liveIds = new Set(units.map(unit => unit.id));
  for (const id of watchedEmpireUnitUntil.keys()) {
    if (!liveIds.has(id) || (watchedEmpireUnitUntil.get(id) || -1) < turn)
      watchedEmpireUnitUntil.delete(id);
  }
  // A unit remains framed for three turns after it stops qualifying. Armies
  // can spread out briefly without producing an immediate zoom snap, while a
  // scout that was never meaningful never enters the frame in the first place.
  const subjects = [...territory, ...cities, ...importantUnits];
  const anchor = playerAnchor(player);
  const result = subjects.length ? subjects : anchor ? [anchor] : [];
  watchedEmpireSubjectsCache = {state, player, subjects:result};
  return result;
}

// ------------------------------------------------ how close a whole world is
// The whole planet and its atmosphere in the picture, and only just (operator,
// 2026-12-22: "the whole planet (+ atmosphere) should be in view but just
// barely. this makes action on the planet a bit more visible").
//
// The globe is drawn about the middle of the map area (`planetStageCenter`),
// so what it has room for is the distance from there to the nearest edge
// nothing stands on. It used to be fitted into `observedFrameRect`, which
// keeps nominal strips for a masthead, a rail, a minimap and a dock that a
// fitted map area already stops short of: the ball filled 84% of the height
// of the map in a 1440x900 window and 55% in a 1024x768 one.
//
// The atmosphere is painted out to this many of the world's own radii: the
// rim in `drawPlanetMap` and `PLANET_GPU_OVERLAY_RIM_FS`.
const PLANET_ATMOSPHERE_REACH = 1.05;
// The last answer given. A camera standing at exactly this zoom is showing
// the whole world, and nothing else has to remember that it is.
let planetWholeShot = null;
function planetWholeScale() {
  const [x, y] = planetStageCenter();
  const stage = Math.min(x, y, MAPW - x, MAPH - y);
  const open = mapFocusBounds();
  const clear = Math.min(x - open.left, open.right - x, y - open.top, open.bottom - y);
  // A map area set by hand can put the panels over the middle of itself. No
  // zoom clears those, so they never cost the world more than half its size.
  const reach = Math.max(1, clear, stage / 2);
  return planetWholeShot = planetScaleClamp(
    reach / PLANET_ATMOSPHERE_REACH / (WW() / (2 * Math.PI)));
}
// A shot this close has no margin to lose, so it follows the map area: the
// panels settle around a world after it has been framed, a window is resized,
// a panel is shut. Only the zoom is taken again, so a turning world does not
// lose its place, and only for a camera still on the whole-world shot: one the
// viewer has zoomed, or one on its way somewhere, is left where it is.
function keepWholePlanetInView() {
  if (planetWholeShot === null || !planetMap() || tetraNetIsOpen()) return;
  if (cam.scale !== planetWholeShot || cameraFlight || cameraZoom) return;
  const before = cam.scale;
  cam.scale = planetWholeScale();
  // The panels moved, not a hand. The painted ground serves until they are
  // still, as it does through a zoom: a new one is not made inside a click.
  if (cam.scale !== before && typeof PLANET_GPU !== "undefined" && PLANET_GPU?.map)
    PLANET_GPU.map.cameraMovedAt = performance.now();
}

// Moving to a simpler display mode is also an explicit return to the atlas:
// cancel close-up tracking, put north back at the top, and fit one complete
// copy of the world inside the unobstructed map stage. Deriving the bounds from
// the tiles keeps this correct for both cylindrical and bounded scripts.
function fitPlanetView() {
  cameraFlight = null; cameraZoom = null; clearCameraInertia();
  // Framing the world means framing *this* world, so the camera comes back in
  // from wherever in the system it had wandered to.
  skyReturnHome();
  // Fitting one whole world in the stage is fitting an object in it, so on a
  // world nobody has proved round this lands on the chart's own stop instead —
  // "the whole world" is not a shot that exists yet.
  cam.scale = planetWholeScale();
  cam.y = S * 1.5 * (state.map.height - 1) / 2;
  // Half a world fits in the shot, so which half is the whole question. The
  // middle of the sheet is the answer only for a globe that cannot say yet
  // where anybody lives; `ensurePlanetGeometry` asks again when it can.
  planetFacingOwed = planetMap() && !planetReady();
  cam.x = planetOpeningColumn() ?? S * SQ3 * state.map.width / 2;
}

// ------------------------------------------------ the face a world opens on
// A globe in the stage shows half a world, and it used to open on whichever
// half lay under the middle of the sheet. A watched game can be over in less
// than one turn of the world, so one that opened on its ocean played most of
// itself on the far side (operator, 2026-12-22: "sometimes it starts viewing
// ocean and misses most of the game").
//
// So the whole-world shot faces the land most of the watched civilizations
// live on, at the bearing that puts the most of their ground squarely in
// front of the viewer. A world that is about to turn opens east of that
// bearing instead (operator, the same day: "starting viewing the right side
// of the major landmass might work well as the planet spins"): the ground
// travels west to east, so what is centred at the start is the first thing
// carried away, while a landmass met from its eastern side is carried across
// the whole stage.
//
// How far east was chosen on sixteen six-player Continents games recorded on
// the published build (2026-12-22, eight and a half seconds a game, a quarter
// turn of the world) and replayed under each opening. The share of the
// civilizations' ground facing the viewer, each civilization counted once,
// over a whole game and over its first three seconds: 0.26 and 0.21 from the
// middle of the sheet, 0.30 and 0.37 faced squarely, 0.34 and 0.38 opened as
// far east as their ground reaches, which is the rule here, where the best
// any opening could do was 0.36 and 0.40. Half of them live on the far side
// of such a world whichever way it is turned.
//
// Only the longitude is chosen. The camera stays on the equator, where the
// turn shows both hemispheres alike for the rest of the game.
const PLANET_OPENING_BEARINGS = 180;                   // every two degrees
const PLANET_OPENING_LEAD_MIN = Math.PI / 12;          // fifteen degrees
const PLANET_OPENING_LEAD_MAX = Math.PI / 4;           // forty-five
let planetFacingOwed = false;
// The civilizations' own ground: every city of each one being watched, and
// where a civilization that has founded nothing yet is standing.
function planetOpeningSubjects() {
  const subjects = [];
  for (const id of observedPlayerIds()) {
    const cities = state.cities.filter(city => city.owner === id);
    if (cities.length) subjects.push(...cities);
    else {
      const anchor = playerAnchor(id);
      if (anchor) subjects.push({pos:anchor.pos, owner:id});
    }
  }
  return subjects;
}
// The subjects standing on the landmass most of the civilizations live on:
// the most civilizations first, then the most of their ground, then the most
// land. Only the land somebody stands on is walked. Subjects with no land
// under any of them (a people still at sea) are all there is to face.
function planetOpeningLandmass(subjects) {
  const land = new Set();
  for (const tile of state.map.tiles)
    if (tile && tile.terrain && tile.terrain !== "unknown" && !isWater(tile)) land.add(key(tile.pos));
  const home = new Map(), masses = [];
  for (const subject of subjects) {
    const start = key(subject.pos);
    if (!land.has(start)) continue;
    let mass = home.get(start);
    if (!mass) {
      mass = {tiles:0, civs:new Set(), subjects:[]};
      masses.push(mass);
      home.set(start, mass);
      const stack = [start];
      while (stack.length) {
        mass.tiles++;
        for (const next of PLANET.cells.get(stack.pop())?.nbrs || [])
          if (land.has(next) && !home.has(next)) { home.set(next, mass); stack.push(next); }
      }
    }
    mass.civs.add(subject.owner);
    mass.subjects.push(subject);
  }
  let best = null;
  for (const mass of masses) {
    const order = best && (mass.civs.size - best.civs.size ||
      mass.subjects.length - best.subjects.length || mass.tiles - best.tiles);
    if (!best || order > 0) best = mass;
  }
  return best ? best.subjects : subjects;
}
// The camera column a whole-world shot opens on, or null where there is
// nothing to choose between: no geometry yet, nobody to face, or a camera
// looking straight down the pole, which the turn carries nothing across.
function planetOpeningColumn() {
  if (!planetReady()) return null;
  const centers = planetOpeningLandmass(planetOpeningSubjects())
    .map(subject => PLANET.cells.get(key(subject.pos))?.center).filter(Boolean);
  if (!centers.length) return null;
  // The point of the globe that faces the viewer with the camera on longitude
  // zero. The pitch and the roll ride round the pole with the camera, so the
  // point facing the viewer from any other longitude is this one turned about
  // the pole by it.
  const [x0, y0, z0] = planetTiltBasis(planetViewBasis({...planetCameraBase(), longitude:0})).out;
  if (Math.hypot(x0, y0) < 1e-6) return null;
  const facingFrom = longitude => {
    const cos = Math.cos(longitude), sin = Math.sin(longitude);
    return [cos * x0 - sin * y0, sin * x0 + cos * y0, z0];
  };
  // Ground square to the viewer counts in full and ground near the limb for
  // little, twice over: it is both foreshortened and about to leave. Ground
  // behind the world counts for nothing.
  let facing = 0, most = -1;
  for (let step = 0; step < PLANET_OPENING_BEARINGS; step++) {
    const longitude = 2 * Math.PI * step / PLANET_OPENING_BEARINGS - Math.PI;
    const out = facingFrom(longitude);
    let seen = 0;
    for (const center of centers) {
      const toward = dot3(out, center);
      if (toward > 0) seen += toward * toward;
    }
    if (seen > most) { most = seen; facing = longitude; }
  }
  // A world that holds still opens on that bearing. One that is going to turn
  // opens east of it by as far east as their ground reaches, which puts the
  // easternmost of it in the middle of the picture. That reach is measured
  // across the picture, so ground near a pole (which hardly moves) asks for
  // nothing. Never less than fifteen degrees, so even one city is still
  // arriving, and never more than forty-five, so the bearing itself is in
  // plain view.
  let lead = 0;
  if (WORLD_SPIN && spinAvailable()) {
    const out = facingFrom(facing), reach = Math.hypot(out[0], out[1]);
    let east = 0;
    for (const center of centers)
      if (dot3(out, center) > 0)
        east = Math.max(east, (out[0] * center[1] - out[1] * center[0]) / reach);
    lead = Math.min(PLANET_OPENING_LEAD_MAX,
                    Math.max(PLANET_OPENING_LEAD_MIN, Math.asin(Math.min(1, east))));
  }
  return (facing + lead + Math.PI) / (2 * Math.PI) * WW();
}

function setFullWorldView() {
  takeCameraControl();
  setRot(0);
  return fitFullWorldView(false);
}
function fitFullWorldView(preservePresentation = false) {
  if (preservePresentation) {
    cameraFlight = null; cameraZoom = null; clearCameraInertia(); stopCameraFollow();
    setRot(0);
  }
  if (!state?.map?.tiles?.length) return;

  if (planetMap()) {
    fitPlanetView();
    return;
  }

  cameraFlight = null; cameraZoom = null; clearCameraInertia();
  const shot = wholeBoardShot();
  Object.assign(cam, shot);
  return shot;
}
// The camera that has all of a flat board in the frame.
function wholeBoardShot() {
  // Fit in the frame the map is actually seen in (single pass, zero temp arrays).
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
  const take = (q, r, reach = 0) => {
    const cx = wrapX(S * SQ3 * (q + r / 2)), cy = wrapY(S * 1.5 * r);
    const rx = COSR * cx - SINR * cy, ry = SINR * cx + COSR * cy;
    if (rx - reach < minX) minX = rx - reach; if (rx + reach > maxX) maxX = rx + reach;
    if (ry - reach < minY) minY = ry - reach; if (ry + reach > maxY) maxY = ry + reach;
  };
  // The zones of Portals are public, like its gates: all of them, whatever
  // part of them a seat has seen.
  if (state.map.zones) {
    for (const {center:[q, r], core} of state.map.zones) take(q, r, S * SQ3 * Math.sqrt(core));
  } else for (const tile of state.map.tiles) take(tile.pos[0], tile.pos[1]);
  const halfWidth = S * SQ3 / 2, halfHeight = S;
  minX -= halfWidth; maxX += halfWidth;
  minY -= halfHeight; maxY += halfHeight;
  const frame = state.map.zones ? mapFocusBounds() : observedFrameRect();
  const padding = Math.min(32, (frame.right - frame.left) * .06,
                           (frame.bottom - frame.top) * .08);
  const usableWidth = Math.max(1, frame.right - frame.left - padding * 2);
  const usableHeight = Math.max(1, frame.bottom - frame.top - padding * 2);
  const scale = Math.max(.01, Math.min(3.2, usableWidth / (maxX - minX),
                                       usableHeight / ((maxY - minY) * mapProjectionY())));
  const {x:desiredX, y:desiredY} = mapFocusPoint();

  // The composition offset is a screen measurement, so it is taken off along
  // the camera's own axes before the centre is carried back into world space.
  const focusX = (minX + maxX) / 2 - (desiredX - MAPW / 2) / scale;
  const focusY = (minY + maxY) / 2 -
    (desiredY - MAPH / 2) / (scale * mapProjectionY());
  return {x:COSR * focusX + SINR * focusY,
          y:clampCameraY(-SINR * focusX + COSR * focusY, scale), scale};
}

// Reserve enough room to fit the initial subjects around the visible widgets.
// This rectangle controls scale only; mapFocusPoint controls the composition,
// so a corner minimap cannot pull the world's focal point away from center.
function observedFrameRect() {
  const width = Math.max(1, MAPW), height = Math.max(1, MAPH);
  const narrow = width <= 720;
  const victoryVisible = mapOverlayVisible("victory");
  const topHudVisible = mapOverlayVisible("players") || victoryVisible;
  const minimapVisible = mapOverlayVisible("minimap");
  const controlsVisible = mapOverlayVisible("controls");
  if (!topHudVisible && !minimapVisible && !controlsVisible)
    return {left:0, right:width, top:0, bottom:height};
  // The victory rail stands the full height of the right edge, and the world
  // map now sits in the lower left with the controls beneath it.
  let left = narrow || !minimapVisible ? (narrow ? 28 : 40) : 244;
  let right = width - (narrow || !victoryVisible ? 28 : 300);
  let top = topHudVisible
    ? (narrow
      ? Math.min(height * .4, Math.max(222, height * .29))
      : Math.min(height * .32, 148))
    : 28;
  let bottom = height - (minimapVisible
    ? (narrow ? 218 : 72)
    : (controlsVisible ? 72 : 28));
  // The map area has already stood clear of some of these widgets. Ground it
  // gave up is reservation the framing must not pay for a second time, or a
  // fitted viewer opens on a world twice as small as the one it can show.
  left = Math.max(0, left - mapAreaInsets.left);
  right = Math.min(width, right + mapAreaInsets.right);
  top = Math.max(0, top - mapAreaInsets.top);
  bottom = Math.min(height, bottom + mapAreaInsets.bottom);
  // The live research box is in none of those reservations; the frame stops
  // short of it the same way the camera's focus does.
  ({left, right, top, bottom} = openBesideBox({left, right, top, bottom}, liveControlsBox()));
  // Extremely small embedded viewers cannot honor every overlay reservation.
  // Retain a useful stage around the center rather than returning an inverted
  // rectangle and throwing the subjects off-screen.
  if (right - left < 180) { left = 24; right = width - 24; }
  if (bottom - top < 160) {
    top = Math.max(48, height * .24);
    bottom = Math.min(height - 48, height * .76);
  }
  return {left, right, top, bottom};
}

// A wrapped axis has no privileged edge. Cut it at the largest empty interval,
// producing the shortest rectangle that contains the observed anchors instead
// of sometimes fitting almost two copies of the world.
function unwrapPointAxis(points, coordinate, period, wraps) {
  if (!wraps || points.length < 2) return points;
  const values = points.map((point, index) => ({
    value:((point[coordinate] % period) + period) % period, index,
  })).sort((a, b) => a.value - b.value);
  let gapIndex = values.length - 1;
  let largestGap = values[0].value + period - values[values.length - 1].value;
  for (let index = 0; index < values.length - 1; index++) {
    const gap = values[index + 1].value - values[index].value;
    if (gap > largestGap) { largestGap = gap; gapIndex = index; }
  }
  const start = values[(gapIndex + 1) % values.length].value;
  return points.map(point => {
    const copy = {...point};
    copy[coordinate] = ((point[coordinate] % period) + period) % period;
    if (copy[coordinate] < start) copy[coordinate] += period;
    return copy;
  });
}
function unwrapObservedPoints(anchors) {
  let points = anchors.map(anchor => ({
    x:S * SQ3 * (anchor.pos[0] + anchor.pos[1] / 2),
    y:S * 1.5 * anchor.pos[1],
  }));
  points = unwrapPointAxis(points, "x", WW(), mapWrapsX());
  return unwrapPointAxis(points, "y", WH(), mapWrapsY());
}
// Where subjects sit in the coordinates the camera itself is written in. A
// round world keeps its own mapping from tile to camera point — the one every
// go-to-this-tile path already uses — so framing an empire on a globe is the
// same measurement as framing one on a flat sheet.
function observedCameraPoints(anchors) {
  if (!planetMap()) return unwrapObservedPoints(anchors);
  const points = anchors
    .map(anchor => planetCameraTargetFor(anchor.pos))
    .filter(Boolean)
    .map(([x, y]) => ({x, y}));
  return unwrapPointAxis(points, "x", WW(), true);
}
// The stage an automatic frame has to work with, inset so its subjects do not
// end up against the HUD's own edges.
function observedStageFit() {
  const frame = observedFrameRect();
  const padding = Math.min(72, (frame.right - frame.left) * .12,
                           (frame.bottom - frame.top) * .16);
  return {
    width:Math.max(90, frame.right - frame.left - padding * 2),
    height:Math.max(90, frame.bottom - frame.top - padding * 2),
  };
}

// Fit symmetrically about the chosen focus. A Pangaea coast can curl
// around a sea, so snap the centroid to the nearest land tile, accounting
// for the projection. Outlying land still counts in the zoom calculation.
function cameraSubjectBounds(points, centerOnLand, projection, focus) {
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
  let sumX = 0, sumY = 0;
  for (const point of points) {
    minX = Math.min(minX, point.x); maxX = Math.max(maxX, point.x);
    minY = Math.min(minY, point.y); maxY = Math.max(maxY, point.y);
    sumX += point.x; sumY += point.y;
  }
  let x = (minX + maxX) / 2, y = (minY + maxY) / 2;
  let paddingX = 0, paddingY = 0;
  if (focus) {
    ({x, y} = focus);
  } else if (centerOnLand) {
    const cx = sumX / points.length, cy = sumY / points.length;
    let best = Infinity;
    for (const point of points) {
      const distance = (point.x - cx) ** 2 + ((point.y - cy) * projection) ** 2;
      if (distance < best) { best = distance; x = point.x; y = point.y; }
    }
    paddingX = S * SQ3;
    paddingY = S * 2;
  }
  return {x, y, width:2 * Math.max(x - minX, maxX - x) + paddingX,
          height:2 * Math.max(y - minY, maxY - y) + paddingY};
}

function observedViewGoal(anchors, oneEmpire = Number.isInteger(state?.view_player),
                          centerOnLand = false, focus = null) {
  if (!anchors.length) {
    const fallback = mainLandmassAnchor();
    if (!fallback) return null;
    anchors = [fallback];
  }
  const maximum = oneEmpire ? 1.12 : .82;
  const focusIndex = focus ? anchors.findIndex(tile => key(tile.pos) === key(focus)) : -1;
  if (planetMap()) return observedPlanetViewGoal(anchors, maximum, centerOnLand, focusIndex);
  const points = unwrapObservedPoints(anchors);
  const projected = points.map(point => ({
    x:COSR * point.x - SINR * point.y,
    y:SINR * point.x + COSR * point.y,
  }));
  const projection = mapProjectionY();
  const {x, y, width, height} = cameraSubjectBounds(projected, centerOnLand, projection, projected[focusIndex]);
  const {width:usableWidth, height:usableHeight} = observedStageFit();
  const spanX = width, spanY = height * projection;
  const fitX = spanX > 0 ? usableWidth / spanX : Infinity;
  const fitY = spanY > 0 ? usableHeight / spanY : Infinity;
  const scale = Math.max(centerOnLand ? .01 : .2, Math.min(maximum, fitX, fitY));
  const {x:desiredX, y:desiredY} = mapFocusPoint();
  const desiredViewX = (desiredX - MAPW / 2) / scale;
  const desiredViewY = (desiredY - MAPH / 2) / (scale * mapProjectionY());
  const cameraViewX = x - desiredViewX;
  const cameraViewY = y - desiredViewY;
  const cameraY = -SINR * cameraViewX + COSR * cameraViewY;

  return {
    x:COSR * cameraViewX + SINR * cameraViewY,
    // A continent or battle close to a polar edge still belongs in the
    // centre. The normal polar clamp would move them to the edge of the shot.
    y:centerOnLand || focusIndex >= 0 ? cameraY : clampCameraY(cameraY, scale),
    scale,
    keepFocus:centerOnLand || focusIndex >= 0,
  };
}

// The same frame on a round world. A globe is drawn about the stage's own
// centre and turns under the bearing rather than sliding beneath it, so there
// is no composition offset to take off along the camera's axes: the subjects'
// midpoint is the camera point, and the zoom answers to the globe's own stops.
function observedPlanetViewGoal(anchors, maximum, centerOnLand, focusIndex) {
  const points = observedCameraPoints(anchors);
  if (!points.length) return null;
  const projection = mapProjectionY();
  const {x, y, width, height} = cameraSubjectBounds(points, centerOnLand, projection,
    points.length === anchors.length ? points[focusIndex] : null);
  const {width:usableWidth, height:usableHeight} = observedStageFit();
  const spanX = width, spanY = height * projection;
  const fitX = spanX > 0 ? usableWidth / spanX : Infinity;
  const fitY = spanY > 0 ? usableHeight / spanY : Infinity;
  // An empire's span is measured across the unrolled sheet, so one with a
  // scout on the far side of the world asks for a fit wider than the world is.
  // The whole globe is the widest shot there is: past it the camera is leaving
  // for the system, which is never what framing somebody's empire meant.
  const wholeWorld = planetWholeScale();
  const scale = planetScaleClamp(Math.max(wholeWorld, Math.min(maximum, fitX, fitY)));
  return {
    x,
    y:clampCameraY(y, scale),
    scale,
  };
}

function isPangaeaOverview(st) {
  return st?.spectate && st.map?.script === "pangaea" && !Number.isInteger(st.view_player);
}
function setObservedPlayersView(smooth = false) {
  // Whatever frame was owed, this is it; only `fitPlanetView` can owe another.
  planetFacingOwed = false;
  const watched = Number.isInteger(state?.view_player);
  // Framing the whole of a round world is the right shot only when the whole
  // of it is being watched. A seat has seen the ground it walked and nothing
  // else, so opening on the globe put a new single-player game on a stage with
  // none of that seat's own ground anywhere on it — a blank map on turn one.
  if (state?.map?.zones && !watched) return fitFullWorldView();
  const landmass = isPangaeaOverview(state) ? mainLandmassTiles() : [];
  if (planetMap() && !watched && !landmass.length) { fitPlanetView(); return; }
  const anchors = landmass.length ? landmass : watched
    ? watchedEmpireSubjects(state.view_player) : observedPlayerAnchors();
  // A tile is on the world, so framing one is also coming back from the system.
  if (planetMap()) skyReturnHome();
  const goal = observedViewGoal(anchors, watched, landmass.length > 0,
    watched ? watchedEmpireSubjectsCache.focus : null);
  // A globe whose geometry has not arrived yet cannot place a tile at all.
  // Hold the whole-world shot until it can, and reframe from
  // `ensurePlanetGeometry` once the cells are in.
  if (!goal && planetMap()) { fitPlanetView(); return; }
  if (!goal) return;
  cameraZoom = null; clearCameraInertia();
  if (smooth && !REDUCED_MOTION_QUERY.matches) {
    const target = cameraFlight || cam;
    goal.x = wrapX(goal.x, target.x);
    goal.y = wrapY(goal.y, target.y);
    if (Math.abs(target.x - goal.x) + Math.abs(target.y - goal.y) > S * .2 ||
        Math.abs(target.scale - goal.scale) > .006)
      cameraFlight = goal;
    return;
  }
  cameraFlight = null;
  cam.x = goal.x; cam.y = goal.y; cam.scale = goal.scale;
}
let mainLandmassCache = null;
function mainLandmassTiles() {
  if (!state) return [];
  const globe = planetMap();
  if (globe && !planetReady()) return [];
  const tiles = state.map.tiles, planet = globe ? PLANET : null;
  const width = state.map.width || 0, height = state.map.height || 0;
  const isLand = t => !!(t && t.terrain && t.terrain !== "unknown" && !isWater(t));
  const cached = mainLandmassCache;
  if (cached && cached.planet === planet && cached.globe === globe &&
      cached.width === width && cached.height === height && cached.len === tiles.length) {
    let topologySame = true;
    const {pos, landMask} = cached;
    for (let i = 0; i < tiles.length; i++) {
      const t = tiles[i];
      if (!t || t.pos[0] !== pos[i * 2] || t.pos[1] !== pos[i * 2 + 1] ||
          (isLand(t) ? 1 : 0) !== landMask[i]) {
        topologySame = false; break;
      }
    }
    if (topologySame) {
      const out = new Array(cached.mainIdx.length);
      for (let k = 0; k < cached.mainIdx.length; k++) out[k] = tiles[cached.mainIdx[k]];
      return out;
    }
  }
  const land = new Map(), idxByKey = new Map();
  const pos = new Int32Array(tiles.length * 2), landMask = new Uint8Array(tiles.length);
  for (let i = 0; i < tiles.length; i++) {
    const t = tiles[i];
    if (!t) continue;
    pos[i * 2] = t.pos[0]; pos[i * 2 + 1] = t.pos[1];
    if (!isLand(t)) continue;
    landMask[i] = 1;
    const k = key(t.pos);
    land.set(k, t);
    idxByKey.set(k, i);
  }
  const seen = new Set();
  let main = [], mainIdx = [];
  for (const [start] of land) {
    if (seen.has(start)) continue;
    const stack = [start], component = [], compIdx = [];
    seen.add(start);
    while (stack.length) {
      const ck = stack.pop(), cur = land.get(ck);
      component.push(cur);
      compIdx.push(idxByKey.get(ck));
      const neighborKeys = globe ? PLANET.cells.get(ck)?.nbrs || [] :
        DIRS.map(d => key(worldCanonPos([cur.pos[0] + d[0], cur.pos[1] + d[1]])));
      for (const k of neighborKeys) {
        if (land.has(k) && !seen.has(k)) { seen.add(k); stack.push(k); }
      }
    }
    if (component.length > main.length) { main = component; mainIdx = compIdx; }
  }
  mainLandmassCache = {planet, globe, width, height, len: tiles.length, pos, landMask, mainIdx: Int32Array.from(mainIdx)};
  return main;
}
function mainLandmassAnchor() {
  const main = mainLandmassTiles();
  if (!main.length) return observedPlayerAnchors()[0] || null;

  // Circular longitude keeps a continent crossing the map seam together.
  // Prefer the centroid of major-civilization activity on that continent: it
  // is the part a human wants to see at the start of a match.  Fall back to the
  // geometric landmass centroid before anybody has spawned there.
  const mainKeys = new Set(main.map(tile => key(tile.pos)));
  const majorOwners = new Set(state.players
    .filter(player => !player.is_minor && !player.is_barbarian && player.alive)
    .map(player => player.id));
  const activity = [
    ...state.cities.filter(city => majorOwners.has(city.owner)),
    ...state.units.filter(unit => majorOwners.has(unit.owner)),
  ].filter(item => mainKeys.has(key(item.pos)));
  const samples = activity.length ? activity : main;
  const width = state.map.width;
  let sin = 0, cos = 0, row = 0;
  for (const sample of samples) {
    const col = sample.pos[0] + (sample.pos[1] - (sample.pos[1] & 1)) / 2;
    const angle = 2 * Math.PI * (((col % width) + width) % width) / width;
    sin += Math.sin(angle); cos += Math.cos(angle);
    row += sample.pos[1];
  }
  const centerCol = ((Math.atan2(sin, cos) / (2 * Math.PI) * width) + width) % width;
  const centerRow = row / samples.length;
  return main.reduce((best, tile) => {
    const col = ((tile.pos[0] + (tile.pos[1] - (tile.pos[1] & 1)) / 2) % width + width) % width;
    const dx0 = Math.abs(col - centerCol), dx = Math.min(dx0, width - dx0);
    const score = dx * dx + (tile.pos[1] - centerRow) ** 2;
    return !best || score < best.score ? { tile, score } : best;
  }, null).tile;
}

function portalTrailSegments(path) {
  const segments = [];
  let first = 0;
  for (let i = 1; i <= path.length; i++) {
    if (i < path.length && hexDistUI(path[i - 1], path[i]) <= 1) continue;
    if (i - first >= 2) segments.push(path.slice(first, i));
    first = i;
  }
  return segments;
}

// Gates are public geometry, like a map edge. Terrain and units still come
// only from the player's own chart. Leave the gaps between disks empty.
function portalCell(q, r) {
  for (const zone of state.map.zones) {
    const x = q - zone.center[0], y = r - zone.center[1];
    if (Math.max(Math.abs(x), Math.abs(y), Math.abs(x+y)) > zone.radius) continue;
    if (x*x + x*y + y*y <= zone.core) return true;
    return zone.gates.some(gate => gate.tiles.some(([a, b]) => a === q && b === r));
  }
  return false;
}

// Paint the full threshold on the ground. Keep the numbers upright and
// outside the playable tiles, even when zoomed out to the whole board.
const portalBadges = [];
function drawPortalZones() {
  portalBadges.length = 0;
  const zones = state.map.zones;
  const pitch = cameraTiltProjection();
  function screen(pos) {
    const [x, y] = hexXY(...pos);
    return [MAPW / 2 + x * cam.scale, MAPH / 2 + y * cam.scale * pitch];
  }
  const tileSize = S * cam.scale;
  const badge = Math.min(14, Math.max(8, tileSize * 1.55));
  cx.save();
  cx.lineJoin = "round";
  for (const zone of zones) {
    for (const gate of zone.gates) {
      for (const pos of gate.tiles) {
        const [x, y] = hexXY(...pos);
        const tile = TMAP.get(key(pos));
        hexPath(x, y - (tile ? elev(tile) : 0), S * .92);
        cx.fillStyle = "rgba(30,223,224,.2)"; cx.fill();
        cx.lineWidth = Math.max(2.6 / cam.scale, S * .16);
        cx.strokeStyle = "#082c3c"; cx.stroke();
        cx.lineWidth = Math.max(1.2 / cam.scale, S * .085);
        cx.strokeStyle = "#6ef9f2"; cx.stroke();
      }
    }
  }
  cx.setTransform(DPR, 0, 0, DPR, 0, 0);
  cx.textAlign = "center"; cx.textBaseline = "middle";
  zones.forEach((zone, index) => {
    const [x, y] = screen(zone.center);
    const span = zone.radius * tileSize;
    if (x < -2*span - 40 || x > MAPW + 2*span + 40 ||
        y < -2*span - 40 || y > MAPH + 2*span + 40) return;
    const [q, r] = zone.center;
    const [left, top] = screen([q - zone.radius / 2, r - zone.radius]);
    const title = span > 54 ? "ZONE " + (index + 1) : String(index + 1);
    cx.font = "700 " + Math.round(badge * 1.23) + "px system-ui, sans-serif";
    const w = cx.measureText(title).width + 14;
    cx.beginPath();
    cx.roundRect(left - 3, top - badge, w, badge * 2, 5);
    cx.fillStyle = "#101b28"; cx.fill();
    cx.lineWidth = 1.3; cx.strokeStyle = "#e6ba6a"; cx.stroke();
    cx.fillStyle = "#ffdf9e"; cx.fillText(title, left - 3 + w / 2, top);
    for (const gate of zone.gates) {
      const lane = Math.floor(gate.tiles.length / 2);
      const [gx, gy] = screen(gate.tiles[lane]);
      const dx = gx - x, dy = gy - y;
      const out = (tileSize + badge + 3) / Math.max(1, Math.hypot(dx, dy));
      const bx = gx + dx * out, by = gy + dy * out;
      if (bx < -badge || bx > MAPW + badge || by < -badge || by > MAPH + badge) continue;
      const back = zones[gate.to - 1].gates.find(g => g.to === index + 1);
      portalBadges.push({x:bx, y:by, radius:badge, dest:back.tiles[lane]});
      cx.beginPath(); cx.moveTo(gx, gy); cx.lineTo(bx, by);
      cx.strokeStyle = "#70f7ee"; cx.lineWidth = 1.6; cx.stroke();
      cx.beginPath(); cx.arc(bx, by, badge, 0, 2 * Math.PI);
      cx.fillStyle = "#073440"; cx.fill(); cx.stroke();
      cx.fillStyle = "#eeffff";
      cx.fillText(String(gate.to), bx, by, badge * 1.6);
    }
  });
  cx.restore();
}

// ------------------------------------------------ what a zoom is aiming at
//
// Putting the cursor near a world and scrolling in has to be the whole of the
// gesture. It very nearly was not: the anchor held the raw point of *space*
// under the pointer, and out in the system a world is a handful of pixels
// across — on the whole-system shot the Moon is a four-pixel dot with the Earth
// a fourteen-pixel one ninety pixels away — so the pointer had to land inside a
// four-pixel disc or the zoom walked off between the worlds instead. Measured
// on a 1250x1000 stage: twelve pixels wide of the Moon's centre and sixteen
// wheel steps ended three thousand pixels from it with *nothing at all* on the
// stage, and aiming at empty sky ran away from every world for ever. Nobody can
// aim that well and nobody should have to.
//
// So a pointer names a world, not a pixel. Every world claims a halo about
// itself and the strongest claim takes the pointer, which answers the empty-sky
// case in the same breath: the roughly nearest world takes it, and a zoom
// always arrives somewhere.
function skyDrawnRadius(body, radius = planetEarthRadius()) {
  return Math.max(body.floor || 0, body.size * radius);
}
function skyStageSpan() {
  const frame = observedFrameRect();
  return Math.max(160, Math.min(frame.right - frame.left, frame.bottom - frame.top));
}
function skyBodyScreen(body, radius, pan = SKY_PAN) {
  const [stageX, stageY] = planetStageCenter();
  const [px, py] = skyBodyPos(body);
  return [stageX + (px - pan.x) * radius, stageY + (py - pan.y) * radius];
}
function skyPointerWorld(sx, sy, radius = planetEarthRadius(), pan = SKY_PAN) {
  // Wide enough that the gaps between the worlds on the system shot are all
  // claimed by one of them, so there is no dead sky to fall into, and equal for
  // every world so the tie between two of them falls where they part company.
  const halo = Math.max(64, skyStageSpan() * .12);
  let best = null;
  for (const body of skyKnownWorlds()) {
    const [bx, by] = skyBodyScreen(body, radius, pan);
    const pointerY = body.id === "earth" ? planetGroundInputY(sy, by) : sy;
    const claim = Math.hypot(bx - sx, by - pointerY) /
      (skyDrawnRadius(body, radius) + halo);
    if (!best || claim < best.claim) best = {body, claim};
  }
  return best ? best.body : SKY_EARTH;
}
// The named arrivals are controls as well as scenery.  Unlike `skyPointerWorld`
// this is deliberately a real hit test: its broad halos make wheel zooming
// forgiving, but a click in empty sky must not unexpectedly launch a flight.
// The extra margin keeps a coin-sized world practical to select without making
// neighbouring bodies indistinguishable.
function skyArrivalHit(sx, sy, radius = planetEarthRadius(), pan = SKY_PAN) {
  if (!planetMap() || !knowsGlobe() || planetMainUsesChart()) return null;
  const margin = Math.max(8, Math.min(22, skyStageSpan() * .025));
  let best = null;
  for (const stop of skyWorldStops()) {
    const {body} = stop;
    // While Earth fills the frame, canvas clicks still belong to its playable
    // tiles. Once it is a sky object, it joins the other arrival targets.
    if (body.id === "earth") {
      if (radius >= SKY_SURFACE) continue;
    } else if (body.separation * radius <= 2.5) {
      // Match the point where the renderer lets a body emerge from its parent.
      continue;
    }
    const [x, y] = skyBodyScreen(body, radius, pan);
    const reach = skyDrawnRadius(body, radius) + margin;
    const claim = Math.hypot(x - sx, y - sy) / Math.max(1, reach);
    if (claim <= 1 && (!best || claim < best.claim)) best = {stop, claim};
  }
  return best?.stop || null;
}
// How much of the pointer's authority a world takes for itself. A marble is a
// destination — a pointer on it means *go there*, and there is no ground on a
// four-pixel disc to mean anything else — while a world that fills the stage is
// a place, where the pointer means that spot on it and holding the spot still
// is the whole of a zoom. In between the authority is handed back gradually, so
// an approach to the Earth turns into steering for the coast you are aiming at
// without a line to cross.
function skyWorldGrab(drawn) {
  return skyAlone() ? 0 : Math.max(0, Math.min(1, (.55 - 2 * drawn / skyStageSpan()) / .37));
}
// The angle from the point facing the viewer to the ground under the pointer, or
// null if the pointer is not on that world at all — out in the black beside a
// marble, or inside the last one-and-a-half per cent before a limb, where the
// ground is foreshortened so hard that inverting it is meaningless. Anywhere
// else on the disc counts, including well out towards the edge: a globe that
// nearly fills the stage is being pointed at, and an earlier .92 cut-off here
// left exactly that case — 420 px out on a 440 px disc — with no lean at all.
// A chart lays the angle down as a length instead, and honestly reaches out to
// its own limit.
function skySurfaceAngle(reach, drawn, chart) {
  const across = reach / Math.max(1, drawn);
  if (chart) return across < Math.PI ? across : null;
  return across <= .985 ? Math.asin(across) : null;
}
// The basis a world is being seen through. Only the Earth's is steered by the
// camera proper, because it is the only board with game tiles under it; every
// other tiled body keeps its own scenic face between visits.
function skyWorldBasis(body) {
  return planetViewBasis(body.id === "earth" ? planetCamera() : skyBodyCamera(body.id));
}
// Which point of a world's surface is under the pointer, as a direction in
// space. Straight inversion of `planetProject`: screen x is the component along
// `right` and screen y the negated component along `up`, both times the spread.
function skySurfacePoint(body, sx, sy, radius, pan = SKY_PAN) {
  const basis = skyWorldBasis(body);
  const drawn = skyDrawnRadius(body, radius);
  const [bx, by] = skyBodyScreen(body, radius, pan);
  const ox = sx - bx;
  const oy = (body.id === "earth" ? planetGroundInputY(sy, by) : sy) - by;
  const reach = Math.hypot(ox, oy);
  const angle = skySurfaceAngle(reach, drawn, body.id === "earth" && !knowsGlobe());
  if (angle === null) return null;
  if (!(reach > 1e-6)) return basis.out.slice();
  const alongX = ox / reach, alongY = oy / reach;
  const cos = Math.cos(angle), sin = Math.sin(angle);
  return [0, 1, 2].map(index => basis.out[index] * cos +
    (basis.right[index] * alongX - basis.up[index] * alongY) * sin);
}
// Everything a zoom needs to know about where it was aimed: the world, how much
// of the aim is about travelling to it rather than about looking at part of it,
// and the ground under the pointer if there is any.
function skyZoomAim(sx, sy, radius = planetEarthRadius(), pan = SKY_PAN) {
  const body = skyPointerWorld(sx, sy, radius, pan);
  const grab = skyWorldGrab(skyDrawnRadius(body, radius));
  // Only the world with tiles on it is leaned into. The others stop when they
  // fill the frame, so there is no zoom left to spend on choosing a face of
  // one — that is what dragging them is for.
  const point = grab < 1 && body.id === "earth"
    ? skySurfacePoint(body, sx, sy, radius, pan) : null;
  return {id:body.id, grab, sx, sy, point};
}
// Leaning in — the half of a zoom that is not travel.
//
// On a flat map a wheel zoom holds the world point under the pointer exactly
// still, which is what makes it feel like leaning towards the board. On a globe
// the same gesture went through the sky pan alone and recovered **three per
// cent** of that: measured from scale .6, a tile aimed at 420 px off centre
// finished 1763 px away where no anchoring at all would have cost 1820. The
// place you pointed at left the screen.
//
// So the world turns instead, by the one rotation of its own basis every other
// way of moving it goes through, until the ground that was under the pointer is
// back under the pointer. Being a rotation it works over a pole and needs no
// case for one; being re-measured each frame it lands exactly however the eased
// scale and pan get there. Returns the angle still owed, in radians.
function skyLean(lean, ease) {
  const body = skyBody(lean.id);
  // Only the world with tiles on it is steered here, so a debt this cannot pay
  // must never be reported as owed: the eased zoom waits for the lean to land
  // before it calls itself finished.
  if (!body || !lean.point || body.id !== "earth") return 0;
  const radius = planetEarthRadius();
  const basis = skyWorldBasis(body);
  const [bx, by] = skyBodyScreen(body, radius);
  const ox = lean.sx - bx;
  const oy = planetGroundInputY(lean.sy, by) - by;
  const reach = Math.hypot(ox, oy);
  const angle = skySurfaceAngle(reach, skyDrawnRadius(body, radius),
                                body.id === "earth" && !knowsGlobe());
  // Zoomed far enough in that the pointer is past the limb of the world it is
  // standing on, there is no direction left to ask for. Hold what we have.
  if (angle === null) return 0;
  let want;
  if (reach > 1e-6) {
    const alongX = ox / reach, alongY = oy / reach;
    const cos = Math.cos(angle), sin = Math.sin(angle);
    want = [0, 1, 2].map(index => basis.out[index] * cos +
      (basis.right[index] * alongX - basis.up[index] * alongY) * sin);
  } else want = basis.out.slice();
  const axis = cross3(lean.point, want);
  const length = Math.hypot(axis[0], axis[1], axis[2]);
  const owed = Math.atan2(length, dot3(lean.point, want));
  if (!(length > 1e-9) || !(owed > 1e-9)) return 0;
  // The globe turns one way to send the ground the other: rotating the basis by
  // the inverse of the rotation that would carry the point to where it belongs
  // is what leaves the point sitting there.
  applyPlanetBasis(planetSpin(basis, axis.map(value => value / length), -owed * ease));
  return owed;
}

// A drag out here means whatever the camera is looking at. Over a world it
// turns that world — the same gesture that turns the Earth, done on the Moon or
// on Mars — and out in the space view, where no world fills the stage, it moves
// the camera through the system instead. The Earth is the one case this hands
// back: it is steered through `cam.x` and `cam.y` because units stand on it.
function skyDragApply(drag, dx, dy, now = performance.now()) {
  if (!planetMap()) return false;
  // Decide what was grabbed once. Without this capture, a space pan that
  // crossed a large world changed into a globe turn halfway through the same
  // gesture, while a world dragged off centre abruptly changed back to a pan.
  if (!drag.skyMode) {
    const focus = skyFocusBody();
    if (focus) {
      const view = skyView(focus.body.id);
      drag.skyMode = {kind:focus.body.id === "earth" ? "earth" : "turn",
                      bodyId:focus.body.id, drawn:focus.drawn,
                      longitude:view.longitude, latitude:view.latitude,
                      lastLongitude:view.longitude, lastLatitude:view.latitude,
                      vlongitude:0, vlatitude:0};
    } else {
      drag.skyMode = {kind:"pan", x:SKY_PAN.x, y:SKY_PAN.y,
                      lastX:SKY_PAN.x, lastY:SKY_PAN.y, vx:0, vy:0};
    }
  }
  const mode = drag.skyMode;
  if (mode.kind === "earth") return false;
  const dt = Math.max(1, now - (drag.lastT || now - 16));
  if (mode.kind === "turn") {
    const view = skyView(mode.bodyId);
    // A pixel at the middle of a ball of this size is one over its radius in
    // radians, so the ground keeps up with the pointer instead of sliding.
    const turn = 1 / Math.max(12, mode.drawn);
    view.longitude = mode.longitude - dx * turn;
    view.latitude = Math.max(-1.45, Math.min(1.45, mode.latitude + dy * turn));
    const dl = Math.atan2(Math.sin(view.longitude - mode.lastLongitude),
                          Math.cos(view.longitude - mode.lastLongitude)) / dt;
    const da = (view.latitude - mode.lastLatitude) / dt;
    mode.vlongitude = mode.vlongitude * .55 + dl * .45;
    mode.vlatitude = mode.vlatitude * .55 + da * .45;
    mode.lastLongitude = view.longitude; mode.lastLatitude = view.latitude;
    drag.skyMotion = {kind:"turn", bodyId:mode.bodyId,
                      vlongitude:mode.vlongitude, vlatitude:mode.vlatitude};
    drag.lastT = now;
    return true;
  }
  const radius = Math.max(.001, planetEarthRadius());
  SKY_PAN = {x:mode.x - dx / radius, y:mode.y - dy / radius};
  const vx = (SKY_PAN.x - mode.lastX) / dt, vy = (SKY_PAN.y - mode.lastY) / dt;
  mode.vx = mode.vx * .55 + vx * .45;
  mode.vy = mode.vy * .55 + vy * .45;
  mode.lastX = SKY_PAN.x; mode.lastY = SKY_PAN.y;
  drag.skyMotion = {kind:"pan", vx:mode.vx, vy:mode.vy};
  drag.lastT = now;
  return true;
}
// Every HUD widget the sky has to stay clear of, measured where it actually
// is. Neither existing answer survives this: `observedFrameRect` reserves a
// nominal strip narrower than the rail really is, and `mapFocusBounds` reads
// the world map as a lower-left corner widget and gives up on the whole width
// once it is docked in the rail instead. The widgets are draggable and
// resizable, so the only durable answer is their boxes.
function skyWidgetBoxes() {
  // Sky positions are canvas coordinates, so the widgets have to be measured
  // against the canvas rather than the map area it is inset into.
  const viewRect = cv.getBoundingClientRect();
  const boxes = [];
  for (const name of Object.keys(HUD_WIDGETS)) {
    const box = mapWidgetBox(name, viewRect);
    if (box) boxes.push(box);
  }
  // The sky's own way about is the second row of the map-control dock while it
  // is up, and it is the one widget out here that is *about* the bodies — a
  // caption sliding under the button that flies to it is the worst place of
  // all to lose one.
  const nav = skyNavBox(viewRect);
  if (nav) boxes.push(nav);
  return boxes;
}
// The shot that holds the whole system: every body inside the stage at once.
// It is a rectangle problem, not a ray one — the camera can be anywhere out
// here now, so the answer is the bounding box of the arrangement fitted to the
// frame, which also says where the camera has to be standing to see it. That
// makes it a property of the window rather than a number: a wider screen holds
// the same system with a bigger Earth in it.
//
// The arrangement is only the part of it this civilization has any business
// seeing. Before anyone puts something above the air, the exoplanet is not out
// there to be framed, and sizing the shot to it would pull the camera fifty
// Earth radii out to hold a body that is never drawn.
function skySystemFrame() {
  // What the far end of the zoom is a picture *of* is the outermost thing this
  // civilization has any business knowing about, and that is a rung, not a
  // bounding box over the bodies. A box over the bodies was right when there
  // were three of them in a row; now the outermost known object at the middle
  // rung is a star fifty light-years away, so a box would make Pluto's orbit
  // one three-hundred-thousandth of the stop and there would be no shot of the
  // solar system anywhere on the way out. Each rung ends on the horizon that
  // rung's instruments actually reach.
  return skyFrameFor(skyOutermostFrame());
}
// Any such shot, framed. Taken out of the function above so that the named
// stops on the sky's own control bar are the same arithmetic as the stop the
// zoom already has, rather than a second opinion that could drift from it.
function skyFrameFor(box) {
  const inside = skyFramedBox();
  return {
    x:box.x, y:box.y,
    radius:Math.min(inside.width / (2 * box.reach), inside.height / (2 * box.reach)),
  };
}
// The stage with the framing margin already taken off it.
function skyFramedBox() {
  const frame = observedFrameRect();
  const padding = Math.min(44, (frame.right - frame.left) * .07,
                           (frame.bottom - frame.top) * .09);
  return {width:Math.max(80, frame.right - frame.left - padding * 2),
          height:Math.max(80, frame.bottom - frame.top - padding * 2)};
}
// And the inverse: the reach that frames to exactly `width` across the stage.
//
// This exists so that the far stop can be *written* as the number the bar prints
// beside it. A shot's reach is a radius inside the padded box, and the bar's
// readout is the width of the whole unpadded stage, so the two differ by the
// padding and by a factor of two — a stop written as a reach of twenty
// light-years printed **45.7 ly** underneath itself, which is a view arguing
// with its own caption. Written this way the stop is one number and the caption
// is the same number.
function skyReachForStageWidth(width) {
  const inside = skyFramedBox();
  return width * Math.min(inside.width, inside.height) / (2 * skyStageSpan());
}
// The horizon of each rung, centred where that picture wants to be centred.
//
//   eye     Saturn's orbit. The naked eye's solar system ends exactly there —
//           Saturn is the last of the five wanderers, and everything past it
//           needed a lens. Centred on the Sun, because at this scale home is
//           one of six dots going round it.
//   glass   the neighbourhood the telescope put distances on: twenty
//           light-years of it across the stage, centred on the Sun because the
//           Sun is the middle of it by construction.
//   space   the voyage — the Sun and the world the expedition is aimed at,
//           centred on the middle of the trip, in the same twenty.
function skyOutermostFrame() {
  if (skyAlone()) return skyAloneFrame();
  if (seesDestination()) return skyVoyageFrame();
  const [ex, ey] = skyBodyPos(SKY_SUN);
  if (knowsNeighbourhood()) return {x:ex, y:ey, reach:skyStopReach()};
  const saturn = SKY_SYSTEM.find(body => body.id === "saturn");
  return {x:ex, y:ey, reach:(saturn ? saturn.orbitRadius : 10 * AU) * 1.16};
}
// The trip, framed: the Sun near the middle, the road out towards the
// destination, and the stars it crosses. **This is the view the race is watched
// from** — the expedition leaves home and crawls outward across the rest of the
// game, and this is the one shot that holds where it started, where it is going
// and everything it has to cross.
//
// **The reach is the stop** — this shot decides where the camera leans, never
// how far it pulls back. A stop that quietly opened to hold whatever the
// expedition happened to be aimed at would not be a stop, and the truncation is
// the whole point.
//
// How much of a trip that holds is the projection's business, not luck. The sky
// is drawn in the plane of the galaxy with a star's height out of it kept
// separately, so what is across the page is `ly * cos(b)`: LHS 1140 is 48.9
// light-years away and seventy-one degrees off the plane, which is fifteen and a
// half across. On the widest trips the far end runs off the frame, the Sun and
// the road stay on it, and the `Exoplanet` button flies the rest.
function skyVoyageFrame() {
  const [sx, sy] = skyBodyPos(SKY_SUN);
  const reach = skyStopReach();
  if (!seesDestination()) return {x:sx, y:sy, reach};
  const [ex, ey] = skyBodyPos(skyExoBody());
  const dx = (ex - sx) * SKY_VOYAGE_ALONG, dy = (ey - sy) * SKY_VOYAGE_ALONG;
  // The cap is measured against the *stage*, not against `reach`, because those
  // are different lengths — and it is four fifths of the half-stage rather than
  // all of it, so the Sun lands inside the frame rather than exactly on its edge.
  const room = SKY_STOP_LY * LIGHT_YEAR * .4;
  const lean = Math.min(1, room / Math.max(1e-9, Math.hypot(dx, dy)));
  return {x:sx + dx * lean, y:sy + dy * lean, reach};
}
// How far along the trip that shot is centred, and it is a third rather than a
// half because the two ends are not worth the same amount of frame.
//
// This is the view the race is watched from. The expedition leaves the Sun and
// crawls outward over the rest of the game, so what is being tracked spends
// almost all of its life in the near end of the route — and the far end is a
// world that is not going anywhere. Centring on the midpoint spent half the
// stage on the empty side of a dot. A third along leaves the Sun the better
// placed of the two, with the road ahead of it opened up.
const SKY_VOYAGE_ALONG = 1 / 3;
// **How far out the sky goes, written as the width of the stage** — which is the
// number the bar prints under it and the number this is meant to be read as.
// Everything else out here is a radius; this one is not, on purpose, because a
// stop nobody can read off the screen is a stop nobody can reason about.
//
// It is a truncation and not a measurement: the roster of stars runs out past
// fifty light-years, and the galaxy past that is four thousand times further
// again. Twenty across is where the pictures stop being about anything — wide
// enough that the whole solar system is a speck and the trip is drawn over real
// stars, near enough that every notch of the zoom below it is somewhere to go.
const SKY_STOP_LY = 20;
function skyStopReach() {
  return skyReachForStageWidth(SKY_STOP_LY * LIGHT_YEAR);
}
// The shell that is actually drawn, at half the stop, so it comes out spanning
// the stage rather than hanging somewhere off the edge of it.
const SKY_BUBBLE_LY = SKY_STOP_LY / 2;
// An azimuthal chart has one honest copy of the ground from its centre through
// every bearing to the antipode. The area inside any rectangular crop is the
// integral of those bearing-by-bearing spherical caps. Keeping this arithmetic
// shared by the main chart and the minimap makes "80% of the world" one fact,
// independent of whether the crop is square or the viewer's wider map area.
const AZIMUTHAL_WORLD_SHARE = 0.8;
function azimuthalRectWorldShare(radius, left, right, top, bottom, samples = 96) {
  let sum = 0;
  for (let index = 0; index < samples; index++) {
    const bearing = (index + .5) / samples * Math.PI * 2;
    const cos = Math.cos(bearing), sin = Math.sin(bearing);
    const horizontal = (cos >= 0 ? right : left) / Math.max(1e-12, Math.abs(cos));
    const vertical = (sin >= 0 ? bottom : top) / Math.max(1e-12, Math.abs(sin));
    const reach = Math.min(Math.PI, Math.min(horizontal, vertical) / radius);
    sum += (1 - Math.cos(reach)) / 2;
  }
  return sum / samples;
}
function planetStageReach(centerX, centerY) {
  let corner = 0;
  for (const x of [0, MAPW])
    for (const y of [0, MAPH])
      corner = Math.max(corner, Math.hypot(x - centerX, y - centerY));
  return corner;
}
let PLANET_CHART_FLOOR_CACHE = null;
function planetChartFloor(centerX, centerY) {
  const left = Math.max(1, centerX), right = Math.max(1, MAPW - centerX);
  const top = Math.max(1, centerY), bottom = Math.max(1, MAPH - centerY);
  const cached = PLANET_CHART_FLOOR_CACHE;
  if (cached && cached.left === left && cached.right === right &&
      cached.top === top && cached.bottom === bottom) return cached.radius;

  // At the low end every bearing reaches the antipode; at the high end the
  // visible cap is tiny. Bisect the radius between them until this viewport's
  // rectangle contains the requested share of the sphere. On a 16:9 stage the
  // last slivers of the corners lie past the antipode and stay empty instead
  // of duplicating ground, while the real map itself covers about four fifths
  // of the world.
  let low = Math.min(left, right, top, bottom) / Math.PI;
  let high = Math.max(left, right, top, bottom) * 8;
  for (let index = 0; index < 42; index++) {
    const radius = (low + high) / 2;
    const share = azimuthalRectWorldShare(radius, left, right, top, bottom, 192);
    if (share > AZIMUTHAL_WORLD_SHARE) low = radius; else high = radius;
  }
  const radius = (low + high) / 2;
  PLANET_CHART_FLOOR_CACHE = {left, right, top, bottom, radius};
  return radius;
}
// At the start of a game that chart is mostly blank paper around a handful of
// tiles, and pulling all the way back to it shows nothing but the paper. So
// until the world is proved round, the zoom out is held to the known ground
// plus this many tiles of unexplored room on the shorter side of the stage. The
// cap is the spherical cap the explored tiles would cover, the same reckoning
// the corner chart's frame uses (`knownGlobeFrameShare`), so it widens as the
// civilization explores and gives way to the chart's own limit once the known
// ground has earned it.
const PLANET_KNOWN_CHART_CONTEXT_TILES = 8;
function planetKnownChartFloor(centerX, centerY) {
  const tiles = state?.map?.tiles;
  if (knowsGlobe() || !tiles?.length) return 0;
  const share = Math.min(.5,
    tiles.length / Math.max(1, state.map.width * state.map.height));
  const knownTiles = Math.acos(1 - 2 * share) * state.map.width / (2 * Math.PI);
  const half = Math.max(1, Math.min(centerX, MAPW - centerX, centerY, MAPH - centerY));
  return half / ((knownTiles + PLANET_KNOWN_CHART_CONTEXT_TILES) * S * SQ3);
}
// Zooming out stops where that picture is complete. Before the world is known
// to be round there is no system to complete and no body to hold; after Swap
// maps the viewer has deliberately chosen that same chart. In either case the
// chart's own limit is the stop instead.
function planetMinScale() {
  const unit = Math.max(1, WW() / (2 * Math.PI));
  if (planetMainUsesChart()) {
    const [centerX, centerY] = planetStageCenter();
    return Math.max(planetChartFloor(centerX, centerY) / unit,
                    planetKnownChartFloor(centerX, centerY));
  }
  return Math.min(skyAlone() ? 1 : .08, skySystemFrame().radius / unit);
}
// The world the camera is heading for, by the same reckoning the buttons aim
// by: nearest, with a large world counting as nearer than a pebble beside it.
//
// At true scale "nearest" has to be measured against the *picture*, not against
// a constant. Dividing by `size + 2` made a body two Earth radii wide worth a
// two-radius head start, which was the right allowance in a system eighty
// radii across and is nothing at all in one four hundred million times that:
// standing over the Earth, Alpha Centauri came out nearer than the Moon by
// eleven decimal places of tie-break noise. The allowance is a fixed slice of
// what is on the stage instead, so it means the same thing at every scale.
function skyNearestWorld(pan = SKY_PAN, radius = planetEarthRadius()) {
  const slack = Math.max(1e-9, skyStageSpan() * .25 / Math.max(1e-12, radius));
  let best = null;
  for (const body of skyKnownWorlds()) {
    const [px, py] = skyBodyPos(body);
    const away = Math.hypot(px - pan.x, py - pan.y) / (body.size + slack);
    if (!best || away < best.away) best = {away, body};
  }
  return best ? best.body : SKY_EARTH;
}
// Zooming in stops differently depending on which world it is. Earth is a
// place and the zoom runs right down to the tile, because there is a city on
// it. The others are things to look at: nothing lives under a Martian hexagon,
// so the zoom stops with that world filling the frame rather than carrying on
// until the camera is inside one ocean tile of somebody else's planet.
//
// It is the world being *flown to* that sets the stop, which is not always the
// one nearest the camera: from the whole-system shot the nearest world by this
// reckoning is Mars, so before this took an argument every zoom in that picture
// — including one aimed squarely at the Earth — carried Mars's ceiling until the
// camera had drifted far enough along the chain to change its mind.
function planetMaxScale(pan = SKY_PAN, body = skyNearestWorld(pan)) {
  if (body.id === "earth") return 3.2;
  // Past the flat map's own ceiling where it has to be: the Moon is a quarter
  // of the Earth, so filling the frame with it costs four times the Earth's
  // closest zoom, and stopping at 3.2 would leave the one body nobody can miss
  // permanently the smallest thing on screen.
  //
  // The old ceiling of 6 was set when the smallest thing out here was a quarter
  // of an Earth. Ceres is a hundredth, and a hundredth of an Earth at a zoom of
  // 6 is a disc the width of a word — so the cap has to be a long way above
  // whatever the largest body needs, and the per-body stop is what actually
  // holds. It is a cap against arithmetic going wrong, not a design.
  const stage = Math.max(160, Math.min(MAPW, MAPH));
  return Math.min(400, stage * .58 / body.size / Math.max(1, WW() / (2 * Math.PI)));
}
// Every path that sets a globe's zoom goes through here, so a world nobody has
// proved round cannot be zoomed out of by any other route: an opening fit, a
// flight to a city, a pinch, or a director's shot.
function planetScaleClamp(scale) {
  return planetScaleClampAt(scale, SKY_PAN);
}
function planetScaleClampAt(scale, pan, body = skyNearestWorld(pan)) {
  return Math.max(planetMinScale(), Math.min(planetMaxScale(pan, body), scale));
}

// ------------------------------------------------------------ the pace of a zoom
//
// A notch of the wheel cannot mean one fixed ratio out here. On the flat board
// the whole zoom is a factor of thirteen and fifteen notches cross all of it;
// above a globe the same zoom runs from a hexagon underfoot to twenty
// light-years of sky, which is eleven orders of magnitude, and at the flat
// board's ratio that is **eighty-four notches** from the ground to the stop.
// Nobody scrolls eighty-four times. The far half of everything out there could
// be flown to by a caption and reached by nothing else.
//
// So a notch is a fixed fraction of the ladder in front of it instead. The step
// is taken in log scale — the one place a zoom is linear — and divided by the
// height of the ladder this rung actually has, so the empty part of it costs
// about three flat-board sweeps whether it stops at Saturn's orbit or twenty
// light-years out. A people who have only proved their world round get
// a short ladder and the notch they always had; a people with an instrument
// above the air get about the same number of notches over a span a hundred
// million times longer.
//
// Measured on a 1600x1000 stage, from a tile's own ceiling down to the far stop
// with the pan held over home:
//
//   rung    span of the ladder   at a fixed ratio   here
//   chart          1.4                   5            5
//   eye           14.2                  48           32
//   glass         25.0                  84           35
//   space         25.0                  84           35
//
// Which is the property that was wanted. The journey is the same length in the
// hand at every rung; only how far it goes changes — and truncating the sky did
// not change it either. With the galaxy still in it the same measurement gave
// `space` a span of 33.9 and 113 notches at a fixed ratio, and the same **36**
// here: the gearing had already absorbed the galaxy, which is exactly why
// dropping it cost the hand nothing and bought back seven thousand times less
// empty sky to cross.
const SKY_ZOOM_SWEEPS = 3;
// One sweep of the flat board's zoom, in log scale: the `.25` floor and `3.2`
// ceiling `zoomAt` clamps a board to. That is the unit the sky's ladder is
// measured in, so the notch a hand already knows keeps its meaning and only the
// distance it covers changes.
const FLAT_ZOOM_LADDER = Math.log(3.2 / .25);
// The whole climb this rung offers, from the far stop up to the ground. The top
// is the Earth's own ceiling and not the nearest world's: every other body
// stops when it fills the frame, and pacing the ladder off whichever pebble the
// camera happens to be beside would change the gearing under the hand every
// time the subject changed.
function skyZoomLadder() {
  return Math.log(planetMaxScale(SKY_PAN, SKY_EARTH) /
                  Math.max(1e-18, planetMinScale()));
}
// The gearing above is for crossing the sky, and crossing it is *all* it is
// for. Four places out there are somewhere anyone is actually going: home, the
// Moon, Mars, and the world the expedition is aimed at — the three destinations
// of the space programme and the one board they are launched from. Arriving at
// one of them is the part of the journey worth having, and a ladder geared for
// fourteen orders of magnitude crosses the whole of the Moon's approach in three
// presses of the zoom button — which is how a zoom flies past the one thing it
// was aimed at. It takes nine now, and the Earth's own approach fifteen.
//
// Home is in this list for the same reason as the other three and for one more:
// standing on the board, the arrival is complete, so the gearing is fully handed
// back and a zoom over the map is exactly the zoom it has always been. Every
// notch this change makes longer is a notch out in the dark.
// These are the named navigation stops: they are places the space programme
// explicitly reaches, so and only so they receive map-control buttons.
const SKY_ARRIVALS = ["earth", "moon", "mars", "exo"];
// Every catalogued body with a frequency has a tiled visual surface: rocky
// planets, dwarf planets, moons, and the cloud decks of the gas giants. Keep
// all of them on the same slow final approach as the named destinations, while
// leaving the navigation bar intentionally reserved for the actual game
// arrivals. Ceres is therefore a real mapped surface, not just an asteroid dot.
const SKY_SURFACE_WORLDS = [
  "mercury", "venus", "moon", "mars", "ceres",
  "jupiter", "io", "europa", "ganymede", "callisto",
  "saturn", "titan", "uranus", "neptune", "pluto",
];
const SKY_ZOOMABLE_WORLDS = [...SKY_ARRIVALS, ...SKY_SURFACE_WORLDS];
// Those four, and the destination's own star with them, because out there the
// stop belongs to the star. LHS 1140 is twelve times its own planet and sits at
// the same point in the catalogue, so `planetMaxScale` answers with the star's
// ceiling and the zoom ends while the planet is still a bead. That is the stop
// this approach really has, so it is the one the last sixty-fourfold has to be
// measured against: keyed to the planet alone the arrival never got past 0.46,
// and a zoom aimed at the one place the whole expedition is about ran out at
// full gearing before it stopped.
function skyArrivalBodies(st = state) {
  const known = new Set(skyKnownWorlds(st).map(body => body.id));
  const ids = [...SKY_ZOOMABLE_WORLDS];
  const star = skyTarget(st)?.star;
  if (star) ids.push(star.id);
  const out = [];
  for (const id of ids) {
    if (!known.has(id)) continue;
    const body = skyBody(id);
    if (body) out.push(body);
  }
  return out;
}
// The span of an approach: from a body a sixty-fourth of the stage across to one
// filling it. It is the same span for every body, because how near a world looks
// is a ratio and not a distance — and it has to be wide, because on a geared
// ladder a narrow one is crossed in a single notch before the gearing has any
// chance to come off.
const SKY_ARRIVAL_SPAN = Math.log(64);
// How far into an arrival the camera is — 0 nowhere near it, 1 standing over it.
// Two things have to hold at once, and the second is the one that is easy to
// forget: a world's drawn size is a property of the zoom alone, so at a tile's
// zoom over the Atlantic the Moon is nominally four stages wide, and a size test
// by itself would call that an arrival at the Moon.
function skyArrival(body, radius, pan) {
  const span = skyStageSpan();
  const drawn = skyDrawnRadius(body, radius);
  const along = 1 + Math.log(2 * drawn / span) / SKY_ARRIVAL_SPAN;
  if (!(along > 0)) return 0;
  const size = along >= 1 ? 1 : .5 - .5 * Math.cos(Math.PI * along);
  const [px, py] = skyBodyPos(body);
  const away = Math.hypot(px - pan.x, py - pan.y) * radius;
  return size * Math.max(0, 1 - away / (span * .6 + drawn));
}
// How slow an arrival is, then, is not a number anyone has to choose: it is the
// pace this zoom always had. The gearing is handed back in proportion to how far
// into the arrival the camera is, so standing over a destination one notch means
// exactly what one notch means on the flat board, and nothing in the sky is ever
// slower than it was before there was a ladder at all.
function skyZoomPace(scale = cam.scale, pan = SKY_PAN) {
  const pace = skyZoomLadder() / (SKY_ZOOM_SWEEPS * FLAT_ZOOM_LADDER);
  if (!(pace > 1)) return 1;
  const radius = planetEarthRadius(scale);
  let arrival = 0;
  for (const body of skyArrivalBodies())
    arrival = Math.max(arrival, skyArrival(body, radius, pan));
  return pace / (1 + (pace - 1) * Math.max(0, Math.min(1, arrival)));
}
// Every zoom that arrives as a step of intent — the wheel, the corner buttons,
// the keys, a double click — is geared here, against where the camera is going
// rather than where it has got to, so a second notch on top of a running one
// measures the same ladder the first did. A pinch is not here: its scale comes
// from the spread of the fingers and is absolute, so it is geared at its own
// site against the spread it started from.
function skyZoomStep(f) {
  if (tetraNetIsOpen()) return f;
  if (!planetMap()) return f;
  const pending = cameraZoom?.kind === "planet" ? cameraZoom : null;
  return Math.pow(f, skyZoomPace(pending?.scale || cam.scale,
                                 pending?.pan || SKY_PAN));
}
// How much of a hand's own spread a pinch is allowed to be geared by. A hand
// opens by a factor of five, and five to the fourth is already most of the
// solar system; past that a gesture stops being a zoom and becomes a teleport
// that cannot be steered back.
const SKY_PINCH_PACE = 4;
