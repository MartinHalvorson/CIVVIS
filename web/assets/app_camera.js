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
function animatedUnitMapPoint(unit, now = performance.now()) {
  const movement = anim.moves.get(unit.id);
  return movement ? sampleUnitMove(movement, now) : unitMapPoint(unit.pos);
}
function stopCameraFollow() {
  cameraFollowUnitId = null; cameraFollowManual = false;
}
function startCameraFollow(unitId) {
  const unit = state?.units?.find(candidate => candidate.id === unitId);
  if (!unit) return false;
  cameraFlight = null; cameraZoom = null; clearCameraInertia();
  cameraFollowUnitId = unit.id; cameraFollowManual = true;
  cameraFollowScale = Math.max(cam.scale, 1.12);
  cameraFollowMotionLast = performance.now();
  return true;
}
function advanceCameraFollow(now = performance.now()) {
  if (!cameraFollowManual || cameraFollowUnitId === null || dragState) return false;
  const unit = state?.units?.find(candidate => candidate.id === cameraFollowUnitId);
  if (!unit) { stopCameraFollow(); return false; }
  const subject = animatedUnitMapPoint(unit, now);
  const gx = mobiusMainIsStrip() ? mobiusFace(subject.x) : subject.x, gy = subject.y;
  const dt = Math.max(1, Math.min(80, now - cameraFollowMotionLast));
  cameraFollowMotionLast = now;
  const ease = 1 - Math.pow(.025, dt / 1000);
  const dx = gx - cam.x, dy = gy - cam.y;
  cam.x += dx * ease; cam.y += dy * ease;
  cam.scale += (cameraFollowScale - cam.scale) * ease;
  return Math.abs(dx) + Math.abs(dy) > .35 || Math.abs(cameraFollowScale - cam.scale) > .001;
}

// Automatic composition for the flat map and globe: whole-world views, the
// Pangaea overview, and the watched civilization's territory or war front.
// The renderer owns the camera and its manual inputs.

// ---- The needle and the remembered bearing follow a moving map from a distance
//
// A picture in which only the map has moved costs the browser the map. One style
// changed on the page beside it, and the page is styled, painted and put into
// layers again for that picture. A zoom towards the pointer turns the globe by a
// hair in every picture, and so the needle did that to nearly all of them
// (docs/VIEWER_SMOOTHNESS.md, 2026-12-25). It is moved by the picture when it has
// a turn to show: two degrees are a third of a pixel at its tip. Less than that is
// shown when a quarter of a second has gone by, and the bearing is stored then
// too, which was done twice a picture.
const NEEDLE_STEP = Math.PI / 90, BEARING_SETTLES_MS = 250;
let needleShown = null, bearingOwed = null, bearingTimer = 0;
function turnCompassNeedle(r) {
  if (!compassNeedle || r === needleShown) return;
  if (needleShown !== null && Math.abs(r - needleShown) < NEEDLE_STEP) {
    bearingTimer ||= setTimeout(settleBearing, BEARING_SETTLES_MS);
    return;
  }
  needleShown = r;
  compassNeedle.style.transform = `rotate(${r}rad)`;
}
// Stored against the world it belongs to. A remembered bearing is the one
// you left this map at, not one inherited from the last map you watched.
function rememberCameraBearing(r) {
  bearingOwed = {r, world:HOME_ROT_WORLD};
  bearingTimer ||= setTimeout(settleBearing, BEARING_SETTLES_MS);
}
function settleBearing() {
  clearTimeout(bearingTimer); bearingTimer = 0;
  if (compassNeedle && needleShown !== null && needleShown !== cam.rot) {
    needleShown = cam.rot;
    compassNeedle.style.transform = `rotate(${cam.rot}rad)`;
  }
  const owed = bearingOwed;
  if (!owed) return;
  bearingOwed = null;
  try {
    localStorage.setItem("civvis-rot", String(owed.r));
    if (owed.world !== null) localStorage.setItem("civvis-rot-world", String(owed.world));
  } catch (_) {}
}
addEventListener("pagehide", settleBearing);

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
  setRot(restingRot());
  return fitFullWorldView(false);
}
function fitFullWorldView(preservePresentation = false) {
  if (preservePresentation) {
    cameraFlight = null; cameraZoom = null; clearCameraInertia(); stopCameraFollow();
    setRot(restingRot(), false);
  }
  if (!state?.map?.tiles?.length) return;

  if (planetMap()) {
    fitPlanetView();
    return;
  }

  // Fit in the frame the map is actually seen in (single pass, zero temp arrays).
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
  for (const tile of state.map.tiles) {
    const cx = wrapX(S * SQ3 * (tile.pos[0] + tile.pos[1] / 2));
    const cy = wrapY(S * 1.5 * tile.pos[1]);
    const rx = COSR * cx - SINR * cy, ry = SINR * cx + COSR * cy;
    if (rx < minX) minX = rx; if (rx > maxX) maxX = rx;
    if (ry < minY) minY = ry; if (ry > maxY) maxY = ry;
  }
  const halfWidth = S * SQ3 / 2, halfHeight = S;
  minX -= halfWidth; maxX += halfWidth;
  minY -= halfHeight; maxY += halfHeight;
  const frame = state.map.zones ? mapFocusBounds() : observedFrameRect();
  const padding = Math.min(32, (frame.right - frame.left) * .06,
                           (frame.bottom - frame.top) * .08);
  const usableWidth = Math.max(1, frame.right - frame.left - padding * 2);
  const usableHeight = Math.max(1, frame.bottom - frame.top - padding * 2);
  const scale = Math.min(3.2, usableWidth / (maxX - minX),
                         usableHeight / ((maxY - minY) * mapProjectionY()));
  const {x:desiredX, y:desiredY} = mapFocusPoint();

  cameraFlight = null; cameraZoom = null; clearCameraInertia();
  cam.scale = Math.max(.01, scale);
  // The composition offset is a screen measurement, so it is taken off along
  // the camera's own axes before the centre is carried back into world space.
  const focusX = (minX + maxX) / 2 - (desiredX - MAPW / 2) / cam.scale;
  const focusY = (minY + maxY) / 2 -
    (desiredY - MAPH / 2) / (cam.scale * mapProjectionY());
  cam.x = COSR * focusX + SINR * focusY;
  cam.y = clampCameraY(-SINR * focusX + COSR * focusY, cam.scale);
  return {x:cam.x, y:cam.y, scale:cam.scale};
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
    if (x*x + x*y + y*y <= (zone.radius - 1)**2) return true;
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
