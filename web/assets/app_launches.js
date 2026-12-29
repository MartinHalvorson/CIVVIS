"use strict";
// What goes up: the rockets every launch is drawn with, the laser stations a
// civilization sends up to hurry its expedition, and the nuclear missiles, with
// what they do where they come down and the ground they leave. Carved out of
// app.js.
//
// ⚠ THIS SCRIPT IS LOADED BEFORE app.js, for the reason app_palette.js gives
// at length: every script the page loads shares one global scope, and a name
// moved EARLIER can never be read before its declaration has run, where one
// moved later can. Nothing here runs at load. The constants are plain numbers,
// and every function below is called by app.js once a world is on screen, so
// the renderer's own helpers they lean on (`cx`, `pcol`, `anim`,
// `planetProject`, `activeSkyLaunches`, `SKY_LAUNCH_FLIGHTS` and the rest)
// exist by the time they are needed.

// ------------------------------------------------ how fast a launch is played
// A launch is a wall-clock event, and its film was cut for a game followed a
// turn at a time: about three seconds up and nearly three more to come down.
// A world watched at Max plays a whole game in about ten seconds, so a Moon
// landing took most of the space race it was the first step of (operator,
// 2026-12-22: "lets make the rocket launch animations faster on faster game
// speeds. maybe up to 4x the current speed at max speed"). It was four times at
// Max for an afternoon and is half that now (operator, the same day: "cut the
// new speed in half for rocket launches on max speed"). The paces below Max came
// down in step, or a capped world would launch faster than Max does.
//
// So a launch is played at a rate set by the pace the world is watched at: the
// film's own at one turn a second and slower, rising with the turns a second
// (1.2 at two, 1.5 at five, 1.7 at ten) to twice at Max. A seat somebody is
// playing and a live Civilization VI game go at a person's pace whatever the
// control reads, and keep the film's own.
//
// The rate is settled as the rocket leaves and rides on its record, so a pace
// changed mid-flight neither jumps a rocket along its route nor leaves a
// landing out of step with the flight that brought it in.
const SKY_LAUNCH_TOP_RATE = 2;
function skyLaunchRate(st = state) {
  if (!st?.spectate || livePause.available) return 1;
  const pace = Number(st.pace);
  if (!Number.isFinite(pace)) return 1;
  if (pace <= 0) return SKY_LAUNCH_TOP_RATE;
  // Two thirds of the way to Max at ten turns a second, and no further under a cap.
  const share = Math.max(0, Math.min(1, Math.log10(1000 / pace))) * 2 / 3;
  return 1 + (SKY_LAUNCH_TOP_RATE - 1) * share;
}
// How long a stretch of a launch's film takes on the clock at that launch's rate.
function skyLaunchMs(launch, ms) {
  return ms / (launch?.rate || 1);
}

// All launch views use one silhouette vocabulary. Apollo 11's Saturn V is a
// long, staged white stack; Mars uses the compact stainless Starship outline;
// the exoplanet ship is that same outline at exactly twice the scale — still
// unmistakably a rocket, just monumental. Widening it faster than lengthening
// it (an earlier 4x width) squashed the aspect ratio to ~1.5:1 and read as an
// egg with fins. `plume` scales the engine flame with the hull, so the doubled
// ship is not pushed by a normal-size flame. Keeping the dimensions here makes
// the doubling exact in both projections rather than two hand-tuned
// approximations.
function skyRocketGeometry(rocket, size) {
  // Low orbit needs far less rocket than the Moon does: the satellite rides the
  // short, slim R-7 that carried Sputnik.
  if (rocket === "orbital") return {
    family:"orbital", length:size * 3, halfWidth:size * .42, plume:.75,
  };
  const starshipLength = size * 3.4;
  const starshipHalfWidth = size * .55;
  if (rocket === "starship_xl") return {
    family:"starship", length:starshipLength * 2,
    halfWidth:starshipHalfWidth * 2, plume:2,
  };
  if (rocket === "starship") return {
    family:"starship", length:starshipLength, halfWidth:starshipHalfWidth,
    plume:1,
  };
  return {family:"saturn_v", length:size * 4.7, halfWidth:size * .52, plume:1};
}

// Draw in a local frame whose +x axis is the flight direction. `pixel` is one
// screen pixel in the caller's coordinate system: one on the globe, inverse
// zoom on the flat board. The return value lets labels and culling respect the
// very different silhouettes without duplicating their dimensions.
function drawMissionRocket(rocket, player, size, now, pixel = 1, alpha = 1, thrust = 1) {
  const shape = skyRocketGeometry(rocket, size);
  const nose = shape.length / 2, tail = -shape.length / 2;
  const colour = pcol(player.id), dark = pcol2(player.id);
  const flame = size * (shape.plume || 1);
  const flicker = thrust * flame * (1.8 + .32 * Math.sin(now / 75 + player.id));
  const flameHalf = Math.max(flame * .42, shape.halfWidth * .32);

  cx.save();
  // A warm, transparent plume ties the diagrammatic craft to the rest of the
  // game's effects without turning any of the silhouettes into clip art.
  if (thrust > 0) {
    const plume = cx.createLinearGradient(tail - flicker, 0, tail + flame * .3, 0);
    plume.addColorStop(0, "rgba(255,173,69,0)");
    plume.addColorStop(.62, "rgba(255,176,70,.68)");
    plume.addColorStop(1, "rgba(255,244,191,.94)");
    cx.globalAlpha = alpha * .92; cx.fillStyle = plume;
    cx.beginPath(); cx.moveTo(tail + flame * .18, 0);
    cx.lineTo(tail - flicker, -flameHalf);
    cx.lineTo(tail - flicker * .82, flameHalf); cx.closePath(); cx.fill();
  }

  cx.globalAlpha = alpha;
  cx.strokeStyle = "#071018"; cx.lineWidth = Math.max(.8 * pixel, size * .11);
  if (shape.family === "orbital") {
    // The R-7: strap-on boosters flaring out around the base of a slim core,
    // and the jersey band just under the payload it is carrying.
    cx.fillStyle = "#c3ccd0";
    for (const side of [-1, 1]) {
      cx.beginPath();
      cx.moveTo(tail + shape.length * .52, side * shape.halfWidth * .72);
      cx.lineTo(tail, side * shape.halfWidth * 1.95);
      cx.lineTo(tail, side * shape.halfWidth * .8);
      cx.closePath(); cx.fill(); cx.stroke();
    }
    cx.fillStyle = "#edf1eb";
    cx.beginPath(); cx.moveTo(nose, 0);
    cx.lineTo(nose - shape.length * .2, -shape.halfWidth * .66);
    cx.lineTo(nose - shape.length * .48, -shape.halfWidth * .74);
    cx.lineTo(tail, -shape.halfWidth);
    cx.lineTo(tail, shape.halfWidth);
    cx.lineTo(nose - shape.length * .48, shape.halfWidth * .74);
    cx.lineTo(nose - shape.length * .2, shape.halfWidth * .66);
    cx.closePath(); cx.fill(); cx.stroke();
    cx.fillStyle = colour;
    cx.fillRect(nose - shape.length * .46, -shape.halfWidth * .74,
                shape.length * .1, shape.halfWidth * 1.48);
  } else if (shape.family === "saturn_v") {
    // Apollo 11's Saturn V: command-module point, narrow staged cylinder,
    // alternating roll bands, and the fins around the first-stage engines.
    cx.fillStyle = "#edf1eb";
    cx.beginPath(); cx.moveTo(nose, 0);
    cx.lineTo(nose - shape.length * .14, -shape.halfWidth * .68);
    cx.lineTo(tail + shape.length * .08, -shape.halfWidth);
    cx.lineTo(tail, -shape.halfWidth * .72);
    cx.lineTo(tail, shape.halfWidth * .72);
    cx.lineTo(tail + shape.length * .08, shape.halfWidth);
    cx.lineTo(nose - shape.length * .14, shape.halfWidth * .68);
    cx.closePath(); cx.fill(); cx.stroke();
    cx.fillStyle = "#111820";
    for (const band of [.18, .43, .68])
      cx.fillRect(tail + shape.length * band, -shape.halfWidth,
                  shape.length * .075, shape.halfWidth * 2);
    cx.fillStyle = colour;
    cx.fillRect(tail + shape.length * .76, -shape.halfWidth * .7,
                shape.length * .045, shape.halfWidth * 1.4);
    cx.strokeStyle = "#58616a"; cx.lineWidth = Math.max(.55 * pixel, size * .055);
    for (const seam of [.34, .61]) {
      const x = tail + shape.length * seam;
      cx.beginPath(); cx.moveTo(x, -shape.halfWidth); cx.lineTo(x, shape.halfWidth); cx.stroke();
    }
    cx.fillStyle = dark;
    cx.beginPath(); cx.moveTo(tail + shape.length * .12, -shape.halfWidth * .75);
    cx.lineTo(tail - shape.length * .055, -shape.halfWidth * 1.75);
    cx.lineTo(tail + shape.length * .035, -.05 * pixel); cx.closePath(); cx.fill();
    cx.beginPath(); cx.moveTo(tail + shape.length * .12, shape.halfWidth * .75);
    cx.lineTo(tail - shape.length * .055, shape.halfWidth * 1.75);
    cx.lineTo(tail + shape.length * .035, .05 * pixel); cx.closePath(); cx.fill();
  } else {
    // Starship: a stainless tapered hull, dark heat-shield belly, forward
    // flaps and broad aft fins. The XL craft uses precisely the same drawing;
    // only skyRocketGeometry doubles every dimension.
    const steel = cx.createLinearGradient(0, -shape.halfWidth, 0, shape.halfWidth);
    steel.addColorStop(0, "#f2f5f3"); steel.addColorStop(.48, "#aeb9bd");
    steel.addColorStop(1, "#65737a");
    cx.fillStyle = steel;
    cx.beginPath(); cx.moveTo(nose, 0);
    cx.quadraticCurveTo(nose - shape.length * .12, -shape.halfWidth,
                        nose - shape.length * .25, -shape.halfWidth);
    cx.lineTo(tail + shape.length * .08, -shape.halfWidth);
    cx.lineTo(tail, -shape.halfWidth * .58);
    cx.lineTo(tail, shape.halfWidth * .58);
    cx.lineTo(tail + shape.length * .08, shape.halfWidth);
    cx.lineTo(nose - shape.length * .25, shape.halfWidth);
    cx.quadraticCurveTo(nose - shape.length * .12, shape.halfWidth, nose, 0);
    cx.closePath(); cx.fill(); cx.stroke();
    cx.globalAlpha = alpha * .58; cx.fillStyle = "#172129";
    cx.beginPath(); cx.moveTo(tail + shape.length * .08, 0);
    cx.lineTo(nose - shape.length * .2, 0);
    cx.quadraticCurveTo(nose - shape.length * .1, shape.halfWidth * .42, nose, 0);
    cx.lineTo(nose - shape.length * .25, shape.halfWidth);
    cx.lineTo(tail + shape.length * .08, shape.halfWidth); cx.closePath(); cx.fill();
    cx.globalAlpha = alpha; cx.fillStyle = dark;
    const front = nose - shape.length * .28, rear = tail + shape.length * .13;
    cx.beginPath(); cx.moveTo(front, -shape.halfWidth * .72);
    cx.lineTo(front - shape.length * .13, -shape.halfWidth * 1.72);
    cx.lineTo(front + shape.length * .04, -shape.halfWidth * .92); cx.closePath(); cx.fill();
    cx.beginPath(); cx.moveTo(rear, -shape.halfWidth * .72);
    cx.lineTo(tail - shape.length * .06, -shape.halfWidth * 1.62);
    cx.lineTo(rear + shape.length * .1, -shape.halfWidth * .9); cx.closePath(); cx.fill();
    cx.beginPath(); cx.moveTo(rear, shape.halfWidth * .72);
    cx.lineTo(tail - shape.length * .06, shape.halfWidth * 1.62);
    cx.lineTo(rear + shape.length * .1, shape.halfWidth * .9); cx.closePath(); cx.fill();
    cx.fillStyle = colour;
    cx.fillRect(tail + shape.length * .48, -shape.halfWidth,
                shape.length * .055, shape.halfWidth * 2);
    cx.fillStyle = "#1b313e";
    const windows = rocket === "starship_xl" ? 5 : 3;
    for (let index = 0; index < windows; index++) {
      const x = nose - shape.length * (.2 + index * .035);
      cx.beginPath(); cx.arc(x, -shape.halfWidth * .38,
        Math.max(.5 * pixel, shape.halfWidth * .07), 0, 7); cx.fill();
    }
  }
  cx.restore();
  return shape;
}

// Laser stations. Every one a civilization launches to hurry its expedition is
// a craft of its own, on its own orbit, sent up from the Spaceport that built
// it. They are told apart by the order they went up in, and each borrows the
// satellite's whole apparatus (its orbit, its climb, the handover from rocket
// to craft) under an id no civilization has.
const SKY_LASER_SEAT = 4096, SKY_LASER_MOST = 24;
// Stations fly half a ring out from their civilization's satellite, so the two
// are never drawn on top of each other where their orbits cross.
const SKY_LASER_RING = .5;
// Stations finished in one frame go up one after another, this far apart, and
// no more than `SKY_LASER_VOLLEY` of them: the rest are simply up there.
const SKY_LASER_STAGGER = 900, SKY_LASER_VOLLEY = 3;
function skyLaserStations(player) {
  return Math.max(0, Math.min(SKY_LASER_MOST, Math.floor(+player?.laser_stations || 0)));
}
function skyLaserOrbiter(playerId, station) {
  return {id:playerId + SKY_LASER_SEAT * station};
}
// Whose orbit a launch is flying to: the civilization's own for its satellite,
// the station's for a laser station.
function skyOrbiter(launch, player) {
  return launch.mission === "laser" ? skyLaserOrbiter(player.id, launch.station) : player;
}
// Which Spaceports sent up the stations a frame added, one pad for each. The
// frame before still has the project at the head of the queue of every city
// that was running it, and the ones that finished are the ones that have since
// dropped it or started their production over. Stations are built side by
// side, so one frame can finish several, each from its own pad. A station
// nobody was seen building leaves from a Spaceport of the empire that has not
// launched in this frame, and only an empire with no Spaceport to be seen
// gets no pad at all.
function skyLaserOrigins(prev, next, pid, count) {
  const {project} = SKY_LAUNCH_FLIGHTS.laser;
  const owned = st => (st?.cities || []).filter(city => city.owner === pid);
  const after = new Map(owned(next).map(city => [city.id, city]));
  const running = city => (city?.queue || [])[0]?.project === project;
  const finished = city => !running(after.get(city.id)) ||
    (+after.get(city.id).production || 0) < (+city.production || 0);
  const ran = owned(prev).filter(running);
  const pads = [...ran.filter(finished), ...ran.filter(city => !finished(city))]
    .map(city => citySpaceportPos(after.get(city.id) || city)).filter(Boolean);
  const addPad = pos => {
    if (pos && !pads.some(pad => pad[0] === pos[0] && pad[1] === pos[1])) pads.push(pos);
  };
  for (const city of owned(next)) addPad(citySpaceportPos(city));
  if (pads.length < count) {
    for (const tile of next.map?.tiles || []) {
      if (tile.owner !== pid || !tile.district) continue;
      if (tile.district === "spaceport" || RULES?.districts?.[tile.district]?.replaces === "spaceport") {
        addPad(tile.pos);
        if (pads.length >= count) break;
      }
    }
  }
  return Array.from({length:count}, (_, index) => pads.length ? pads[index % pads.length] : null);
}
// A rocket for every laser station the count went up by, each from its own
// Spaceport. A count this frame did not move launches nothing, which is also
// what a page opened on a game already under way sees: the stations are
// standing in their orbits and no rocket is owed for them.
function queueSkyLaserLaunches(prev, next, player, old, now) {
  const stations = skyLaserStations(player), had = skyLaserStations(old);
  if (stations <= had) return;
  const flight = SKY_LAUNCH_FLIGHTS.laser;
  const fresh = Math.min(SKY_LASER_VOLLEY, stations - had);
  const pads = skyLaserOrigins(prev, next, player.id, fresh);
  const rate = skyLaunchRate(next);
  for (let index = 0; index < fresh; index++) {
    const station = stations - fresh + index + 1;
    // Repeated snapshots of one transition must not restart the flight.
    if (anim.skyLaunches.some(launch => launch.playerId === player.id &&
        launch.mission === "laser" && launch.station === station)) continue;
    const origin = pads[index] || statePlayerAnchor(next, player.id)?.pos;
    const t0 = now + index * SKY_LASER_STAGGER / rate;
    anim.skyLaunches.push({
      playerId:player.id, player:{id:player.id}, mission:"laser", station, t0, rate,
      duration:flight.duration / rate, endsAt:t0 + flight.duration / rate,
      originPos:Array.isArray(origin) ? [...origin] : null, crew:[],
    });
  }
}
// How much of one station is out of its rocket, as `skyCraftDeployed` says it
// for a satellite. A civilization may have several in flight at once, so the
// station is named as well as its owner.
let skyLaserFrameLaunches = null;
function skyLaserDeployed(playerId, station, now) {
  const launches = skyLaserFrameLaunches || activeSkyLaunches(now);
  if (!launches.length) return 1;
  const launch = launches.find(candidate => candidate.playerId === playerId &&
    candidate.mission === "laser" && candidate.station === station);
  return launch ? skyLaunchHandover(launch, now) : 1;
}

// A laser station has to read as something other than a satellite at three
// pixels: a diamond in the jersey with a lit lens in the middle of it, where a
// satellite is a bar with wings. The lens breathes, each station out of step
// with the next, because it is the one craft up there that is doing something.
function drawSkyLaserStation(x, y, size, player, station, alpha, now, outline = 0) {
  const reach = size * 1.3;
  cx.beginPath();
  cx.moveTo(x, y - reach); cx.lineTo(x + reach, y);
  cx.lineTo(x, y + reach); cx.lineTo(x - reach, y);
  cx.closePath();
  cx.globalAlpha = alpha;
  cx.fillStyle = pcol(player.id); cx.fill();
  if (outline) { cx.strokeStyle = "#07100f"; cx.lineWidth = outline; cx.stroke(); }
  cx.globalAlpha = alpha * (.62 + .38 * Math.sin(now / 420 + station * 2.4));
  cx.fillStyle = "#fff6dc";
  cx.beginPath(); cx.arc(x, y, Math.max(.7 * (outline || 1), reach * .38), 0, 7); cx.fill();
}

// Every laser station on the globe, on the orbit its own launch flew. They get
// no track: a ring apiece would bury the ones that say whose satellite is whose.
function drawSkyLaserStations(crew, view, radius, centerX, centerY, size, shown, now) {
  skyLaserFrameLaunches = activeSkyLaunches(now);
  try {
    for (const player of crew) {
      const ring = skyOrbitSlot(crew, player) + SKY_LASER_RING;
      for (let station = 1, count = skyLaserStations(player); station <= count; station++) {
        const deployed = skyLaserDeployed(player.id, station, now);
        if (!deployed) continue;
        const basis = skySatelliteOrbit(skyLaserOrbiter(player.id, station), ring, radius);
        const at = planetProject(skySatelliteSite(basis, skySatelliteAngle(basis, now)),
                                 view, radius, centerX, centerY);
        if (at.z < 0 && Math.hypot(at.x - centerX, at.y - centerY) < radius) continue;
        drawSkyLaserStation(at.x, at.y, size, player, station, shown * deployed, now);
      }
    }
  } finally {
    skyLaserFrameLaunches = null;
  }
}
// The same stations over a flat board: each above its own point on the ground,
// on a drop line like the satellite's, without the wake and the horizon that
// mark the satellite out.
function drawFlatLaserStations(crew, shown, pixel, lift, halfW, halfH, now) {
  skyLaserFrameLaunches = activeSkyLaunches(now);
  try {
    for (const player of crew) {
      const colour = pcol(player.id);
      for (let station = 1, count = skyLaserStations(player); station <= count; station++) {
        const deployed = skyLaserDeployed(player.id, station, now);
        if (!deployed) continue;
        const orbit = skyOrbit(skyLaserOrbiter(player.id, station));
        const here = flatSkyProject(...flatSatelliteGround(orbit, flatSatelliteTheta(orbit, now)));
        if (Math.abs(here.x) > halfW || Math.abs(here.y) > halfH) continue;
        cx.setLineDash([]);
        cx.beginPath(); cx.moveTo(here.x, here.y); cx.lineTo(here.x, here.y - lift);
        cx.globalAlpha = shown * deployed * .2;
        cx.strokeStyle = "#07100f"; cx.lineWidth = 2.4 * pixel; cx.stroke();
        cx.globalAlpha = shown * deployed * .4;
        cx.strokeStyle = colour; cx.lineWidth = .9 * pixel; cx.stroke();
        drawSkyLaserStation(here.x, here.y - lift, 3.4 * pixel, player, station,
                            shown * deployed, now, .9 * pixel);
      }
    }
  } finally {
    skyLaserFrameLaunches = null;
  }
}

// ------------------------------------------------------------- a world alone
//
// A rolled world has no Moon, no Mars and no other star's planet to be flown to
// (`skyHasSolarSystem`, in app_palette.js), so its whole sky is two things: the
// craft its civilizations keep in orbit about it, and whatever is leaving it
// now. `drawPlanetSky` hands such a world to this painter and returns, and what
// it returns past is the neighbourhood, the orbits, the belt, some eighty
// bodies and their names, none of which is then placed.
function drawAloneSky(camera, radius, centerX, centerY) {
  const crews = skyCrews(), now = performance.now();
  drawSkySatellites(crews.satellite, camera, radius, centerX, centerY, 1, now);
  drawSkyLaunches(crews, null, camera, radius, centerX, centerY, now);
}
// Where a Moon, Mars or exoplanet rocket is bound when the world it leaves
// stands alone: nowhere on any stage. The project is still built and its rocket
// still goes, so the mission planner is handed this for a destination and plans
// what it plans whenever a destination is out of the picture: the climb off the
// Spaceport and out of the frame or, from a world too small to show its cities,
// a departure on this bearing, up and to the right.
const SKY_AWAY = {away:true, x:1e7, y:-1e7, r:1};

// ------------------------------------------------------------ nuclear strikes
// A strike is a wall-clock event the way a launch is, and is played at the same
// rate for the pace the world is watched at (`skyLaunchRate`). All of it is
// played: the missile leaves, crosses, comes down and burns out (operator,
// 2026-12-23: "fix the high speed nuclear strikes. they don't really seem to
// look normal. simialr to rocket animations, the full strike should happen,
// albeit at higher speeds at a higher game speeds"). Until then no more than
// four could be on the map and a fifth took the oldest off it. A nuclear war at
// Max fires sixteen a second, so of 378 strikes not one was seen whole and 371
// were gone before they landed.
//
// The film's own length: the blast, and the delivery ahead of it. The ledger
// names the launch platform and where it fired from, so the picture can show
// the arc instead of a city detonating out of nowhere. Flight rides the same
// record: its t0 is the *arrival*, so every blast painter stays oblivious to
// the missile phase. A strike should arrive like a strike, and the blast is the
// part worth three seconds, not the commute.
const BLAST_MS = 3000;
const MISSILE_FLIGHT_MS = 824;
// About twice what the busiest war has in the air and burning at Max.
const BLASTS_AT_ONCE = 64;
// Start a detonation for every strike that appeared between these two frames.
//
// Read from the strike ledger rather than from the board, because the board
// cannot answer the questions the picture needs: a halved city and a ring of
// fallout do not say which tile was ground zero, how wide the blast was, or
// whether it was a nuclear or a thermonuclear device.
//
// "New" means new *relative to the previous frame*, which is the only rule that
// gets both cases right. A first-visit test on the id set instead would have
// treated the first detonation of a game as history and shown nothing, since a
// game's opening strike is always the one that finds the set empty; and this
// runs from `animateDiff`, which does nothing without a previous frame, so a
// reloaded tab adopts the whole ledger silently rather than re-enacting a
// nuclear war it missed.
function detonate(prev, next) {
  const strikes = Array.isArray(next.nuclear_strikes) ? next.nuclear_strikes : [];
  if (!strikes.length) return;
  const before = new Set();
  if (Array.isArray(prev.nuclear_strikes)) for (const s of prev.nuclear_strikes) before.add(s.id);
  // Played at the pace of the world, as a rocket's launch is, and settled as it
  // leaves. The ground these devices reach is not hot until they come down.
  const rate = skyLaunchRate(next);
  let ground = null;
  settleBlasts();
  for (const strike of strikes) {
    if (before.has(strike.id)) continue;
    // The engine keeps a bounded tail of strikes, so a state that jumps several
    // turns can introduce an id that is already history.
    if ((next.turn - strike.turn) > 2) { seenBlasts.add(strike.id); continue; }
    if (seenBlasts.has(strike.id)) continue;
    seenBlasts.add(strike.id);
    // No room for another. The new one is left out, for one that has left is
    // always seen to its end.
    if (anim.blasts.length >= BLASTS_AT_ONCE) continue;
    const flight = SHOW_ROCKET_ANIMATIONS && !REDUCED_MOTION_QUERY.matches &&
      Array.isArray(strike.launched_from) ? MISSILE_FLIGHT_MS / rate : 0;
    anim.blasts.push({
      pos: strike.target,
      from: flight ? strike.launched_from : null,
      legs: flight && next.map?.zones ? portalFlight(strike.launched_from, strike.target, next.map.zones) : null,
      platform: strike.platform || "city",
      flight,
      t0: performance.now() + flight,
      dur: BLAST_MS / rate,
      ground: flight ? ground ||= newFallout(prev, next) : null,
      thermo: !!strike.thermonuclear,
      radius: Math.max(1, strike.blast_radius || 1),
      attacker: strike.attacker,
      kicked: false,
      seeded: false,
    });
  }
  settleBlasts();
}
// A missile's way across Portals, as legs of [from, to]: in at a gate, out at
// its twin. It is the shortest way there is, which is how the engine measures
// a strike's range (`PortalMap::distance`), so it can run through a third zone.
function portalFlight(from, to, zones) {
  const zoneOf = pos => zones.findIndex(zone => hexDistUI(zone.center, pos) <= zone.radius);
  // Of ways equally long, the straightest.
  const span = (a, b) => hexDistUI(a, b) +
    Math.hypot(a[0] - b[0] + (a[1] - b[1]) / 2, (a[1] - b[1]) * SQ3 / 2) / 1000;
  const home = zoneOf(from), goal = zoneOf(to);
  let best = {far: home === goal ? span(from, to) : Infinity, legs: [[from, to]]};
  let front = home < 0 || goal < 0 ? [] : [{zone: home, at: from, far: 0, legs: []}];
  const reached = new Map();
  while (front.length) {
    const next = new Map();
    for (const here of front) for (const gate of zones[here.zone].gates) {
      const back = zones[gate.to - 1].gates.find(other => other.to === here.zone + 1);
      gate.tiles.forEach((tile, lane) => {
        const at = back.tiles[lane], k = key(at), far = here.far + span(here.at, tile) + 1;
        if (far >= best.far || far >= (reached.get(k) ?? Infinity)) return;
        reached.set(k, far);
        const step = {zone: gate.to - 1, at, far, legs: [...here.legs, [here.at, tile]]};
        next.set(k, step);
        const whole = far + span(at, to);
        if (step.zone === goal && whole < best.far) best = {far: whole, legs: [...step.legs, [at, to]]};
      });
    }
    front = [...next.values()];
  }
  return best.legs;
}
// The ground a missile still in the air is about to foul. The board that brings
// a strike has its fallout already, and land that glowed before the missile
// came down told the story backwards. The set is replaced and never changed, so
// a picture of the ground can tell by it whether it is out of date.
let falloutHeld = new Set();
function newFallout(prev, next) {
  const hot = st => (st.map?.tiles || []).filter(t => t.fallout_until > st.turn).map(t => key(t.pos));
  const before = new Set(hot(prev));
  return hot(next).filter(k => !before.has(k));
}
// Before every picture: films that have ended go, whichever map is on the
// screen, and the ground a missile has just reached shows it.
function settleBlasts(now = performance.now()) {
  for (let i = anim.blasts.length - 1; i >= 0; i--)
    if (now - anim.blasts[i].t0 >= anim.blasts[i].dur) anim.blasts.splice(i, 1);
  const held = new Set();
  for (const b of anim.blasts) if (b.ground && now < b.t0) for (const k of b.ground) held.add(k);
  if (held.size !== falloutHeld.size || [...held].some(k => !falloutHeld.has(k))) falloutHeld = held;
}

// ------------------------------------------------------- nuclear detonation
//
// A command-map detonation shows how far the blast reached.
//
// Fallout, the scorched ring and the halved city are the engine's business and
// outlive this animation; everything here is the event.
function blastGeometry(b, e) {
  const [x, y] = worldXY(b.pos);
  // The radius the engine actually irradiated, in world units, plus a little:
  // the wave is the edge of the damage, not a decoration sized by eye.
  const reach = S * SQ3 * (b.radius + 0.5);
  const ee = 1 - (1 - e) * (1 - e);
  return { x, y, reach, ee };
}
// The explosion itself, shared by both projections. The hatched disk and the
// wave fronts are the *diagram* of the blast; this is the blast: a fireball
// that bursts out of ground zero to the edge of the tiles the device actually
// hit — `reach` is the damage radius, so covering it is reporting, not
// decoration — then cools from white heart through orange to soot and burns
// out, leaving the diagram to finish the three seconds. `squashY` is the flat
// board's dimetric squash (1 on the globe, whose tilt lives in the
// transform); `seed` keeps simultaneous strikes from roiling in unison.
function drawBlastFireball(x, y, reach, e, squashY, seed) {
  if (e >= 0.88) return;
  // The burst is over in the first fifth — a shockwave is not a slow bloom —
  // and the front roils unevenly so it reads as fire, not a surveyed circle.
  const grow = Math.min(1, e / 0.2);
  const swell = 1 - (1 - grow) * (1 - grow) * (1 - grow);
  const roil = 1 + 0.05 * Math.sin(e * 21 + seed) + 0.04 * Math.sin(e * 34 + seed * 2.7);
  const r = reach * (0.12 + 0.85 * swell) * roil;
  // Cooling walks every colour stop inward while the whole ball fades, so the
  // centre dims last, the way the heat actually leaves.
  const cool = Math.max(0, Math.min(1, (e - 0.2) / 0.68));
  const fade = e < 0.55 ? 1 : Math.max(0, 1 - (e - 0.55) / 0.33);
  cx.save();
  // Scale the frame, not the path: a circular gradient clipped by a squashed
  // ellipse would cut its own rim off at the top and bottom.
  cx.translate(x, y); cx.scale(1, squashY);
  const ball = cx.createRadialGradient(0, 0, 0, 0, 0, r);
  ball.addColorStop(0, `rgba(255,${244 - Math.round(cool * 90)},${214 - Math.round(cool * 150)},${(0.96 * fade).toFixed(3)})`);
  ball.addColorStop(0.35 + cool * 0.25, `rgba(255,${170 - Math.round(cool * 60)},60,${(0.8 * fade).toFixed(3)})`);
  ball.addColorStop(0.8, `rgba(${200 - Math.round(cool * 90)},${70 - Math.round(cool * 30)},30,${(0.55 * fade).toFixed(3)})`);
  ball.addColorStop(1, "rgba(40,20,12,0)");
  cx.globalAlpha = 1;
  cx.fillStyle = ball;
  cx.beginPath(); cx.arc(0, 0, r, 0, 7); cx.fill();
  cx.restore();
}
function drawNuclearBlasts(now) {
  for (let i = anim.blasts.length - 1; i >= 0; i--) {
    const b = anim.blasts[i];
    const e = (now - b.t0) / b.dur;
    if (e < 0) continue;
    if (e >= 1) { anim.blasts.splice(i, 1); continue; }
    const { x, y, reach, ee } = blastGeometry(b, e);
    // Remember where this landed on the glass. The screen-space bloom has to
    // sit on the fireball, and reading it off the live transform is exact —
    // recomputing it from `cam` would silently duplicate draw()'s arithmetic,
    // shake included.
    if (cx.getTransform) {
      const m = cx.getTransform();
      b.screen = [m.a * x + m.c * y + m.e, m.b * x + m.d * y + m.f];
      b.screenScale = m.a;
    }
    if (!b.kicked) b.kicked = true;
    cx.save();
    drawStrategicBlast(b, x, y, reach, e, ee);
    cx.restore();
  }
}
function drawStrategicBlast(b, x, y, reach, e, ee) {
  const fade = 1 - e;
  // The disk the device denied, hatched rather than filled so the terrain and
  // the borders under it stay readable.
  cx.globalAlpha = 0.55 * fade + 0.12;
  cx.strokeStyle = "#ff8b3d";
  cx.lineWidth = 1.6;
  cx.beginPath();
  cx.ellipse(x, y, reach, reach * YS, 0, 0, 7);
  cx.stroke();
  cx.save();
  cx.beginPath(); cx.ellipse(x, y, reach, reach * YS, 0, 0, 7); cx.clip();
  cx.globalAlpha = 0.34 * fade + 0.1;
  cx.beginPath();
  for (let h = -reach; h <= reach; h += 7) {
    cx.moveTo(x + h - reach, y - reach * YS);
    cx.lineTo(x + h + reach, y + reach * YS);
  }
  cx.stroke();
  cx.restore();
  // Two hard wave fronts. A diagram wants edges, not gradients.
  for (const [delay, alpha] of [[0, 1], [0.12, 0.6]]) {
    const re = (e - delay) / (0.6 - delay);
    if (re <= 0 || re >= 1) continue;
    const rr = reach * (0.1 + (1 - (1 - re) * (1 - re)) * 1.8);
    cx.globalAlpha = alpha * (1 - re);
    cx.strokeStyle = "#ffd35e";
    cx.lineWidth = 3.2 * (1 - re) + 1;
    cx.beginPath(); cx.ellipse(x, y, rr, rr * YS, 0, 0, 7); cx.stroke();
  }
  // The explosion, grown out to the edge of the damage. It replaces the old
  // ground-zero pip: the fireball's white heart marks the tile, and its rim
  // says how far the engine actually reached.
  drawBlastFireball(x, y, reach, e, YS, x * 0.013 + y * 0.007);
  // The symbol, rising clear of the disk and holding for most of the animation:
  // on a flat map this is what says "nuclear" rather than "a big battle". It
  // starts above the city nameplate rather than climbing through it — struck
  // cities are exactly the tiles that have one.
  const lift = 52 + ee * 34;
  cx.globalAlpha = e < 0.75 ? 1 : Math.max(0, (1 - e) / 0.25);
  cx.font = `bold ${Math.round(18 + reach * 0.2)}px sans-serif`;
  cx.textAlign = "center";
  cx.lineWidth = 4;
  cx.strokeStyle = "#170d05";
  cx.strokeText("\u2622", x, y - lift);
  cx.fillStyle = b.thermo ? "#ff7a4a" : "#ffcf5a";
  cx.fillText("\u2622", x, y - lift);
  cx.globalAlpha = 1;
}
// Screen space, and last of all: a bloom sitting on the fireball and only a few
// blast radii across. It stops there on purpose. A device used to bleach the
// whole frame for its opening moments as well, which in a game watched for hours
// is a flash grenade every time anyone fires one, and a full-frame tint flattens
// the map instead of making the blast stand out of it.
function drawNuclearFlash(now) {
  if (!anim.blasts.length) return;
  const scale = 0.25;
  cx.save();
  cx.setTransform(1, 0, 0, 1, 0, 0);
  for (const b of anim.blasts) {
    const e = (now - b.t0) / b.dur;
    if (e < 0 || e >= 0.62 || !b.screen) continue;
    const [sx, sy] = b.screen;
    const strength = (1 - e / 0.62) * (b.thermo ? 1 : 0.82);
    const reach = b.screenReach != null ? b.screenReach
      : (b.screenScale || 1) * S * SQ3 * (b.radius + 0.5);
    const r = Math.max(60, reach * (1.6 + (1 - strength) * 1.2));
    const glow = cx.createRadialGradient(sx, sy, 0, sx, sy, r);
    glow.addColorStop(0, `rgba(255,226,168,${(0.5 * strength * scale).toFixed(3)})`);
    glow.addColorStop(0.45, `rgba(255,152,58,${(0.24 * strength * scale).toFixed(3)})`);
    glow.addColorStop(1, "rgba(255,120,40,0)");
    cx.globalAlpha = 1;
    cx.fillStyle = glow;
    cx.fillRect(sx - r, sy - r, r * 2, r * 2);
  }
  cx.restore();
  cx.globalAlpha = 1;
}

// ------------------------------------------------------------------ fallout
// How contaminated a tile still is, normalized to a fission crater's whole
// ten-turn life. A fusion crater simply spends its first ten turns saturated.
// Zero once the recovery turn arrives, which is what lets the ground heal on
// screen the moment the engine says it has, and zero until the missile lands.
function falloutStrength(t, turn = state?.turn || 0) {
  const remaining = (t.fallout_until || 0) - turn;
  if (remaining <= 0 || falloutHeld.size && falloutHeld.has(key(t.pos))) return 0;
  return Math.min(1, remaining / 10);
}
// What contaminated ground looks like (operator, 2026-12-23: "we can maybe make
// radioactive land appear more radioactive visually"): burnt black, lit from
// inside by an acid glow, with a hot rim round the whole of the zone. It was a
// dark olive wash, which on grass is a slightly darker field of grass. The land
// is under everything that stands on it, and the sign is over it
// (`drawFalloutSign`).
const FALLOUT_CHAR = "#0a0f04", FALLOUT_ACID = "#a4f000", FALLOUT_RIM = "#c2ff1f", FALLOUT_EDGE = "#f1ffa6";
// Old fallout is fainter, and never so faint it could be taken for clean land.
function falloutPresence(strength) { return .5 + .5 * strength; }
// One soft light, made once and stamped on every tile that needs it.
let falloutGlowSprite = null;
function falloutGlow() {
  if (falloutGlowSprite) return falloutGlowSprite;
  const sprite = document.createElement("canvas"); sprite.width = sprite.height = 64;
  const ink = sprite.getContext("2d"), light = ink.createRadialGradient(32, 32, 0, 32, 32, 32);
  light.addColorStop(0, "rgba(250,255,170,.98)"); light.addColorStop(.28, "rgba(214,255,40,.7)");
  light.addColorStop(.68, "rgba(150,240,10,.26)"); light.addColorStop(1, "rgba(120,220,0,0)");
  ink.fillStyle = light; ink.fillRect(0, 0, 64, 64);
  return falloutGlowSprite = sprite;
}
// Where a tile's light sits and how big it is, by the tile: a zone lit dead
// centre in every hex is a tray of lamps.
function falloutGlowAt(pos, x, y, inradius) {
  const a = hash2(pos[0] * 53 + 7, pos[1] * 59 + 3), b = hash2(pos[0] * 61 + 1, pos[1] * 67 + 9);
  return [x + (a - .5) * .5 * inradius, y + (b - .5) * .5 * inradius, inradius * (.8 + .35 * hash2(pos[0] * 71, pos[1] * 73))];
}
function strokeFalloutRim(width) {
  const alpha = cx.globalAlpha;
  cx.lineCap = "round"; cx.lineJoin = "round";
  cx.strokeStyle = FALLOUT_RIM; cx.globalAlpha = alpha * .34; cx.lineWidth = Math.max(2.4, width * .34); cx.stroke();
  cx.strokeStyle = FALLOUT_EDGE; cx.globalAlpha = alpha * .95; cx.lineWidth = Math.max(1, width * .085); cx.stroke();
  cx.globalAlpha = alpha;
}
// Bucketed by strength so the fills stay a handful of calls, and chunked
// because a canvas fill is superlinear in the subpaths of one path.
function drawFlatFallout(tiles, now) {
  const buckets = new Map();
  for (const t of tiles) {
    const strength = falloutStrength(t);
    if (!strength) continue;
    const bucket = Math.min(3, Math.floor(strength * 3.999));
    let group = buckets.get(bucket);
    if (!group) { group = []; buckets.set(bucket, group); }
    group.push(t);
  }
  if (!buckets.size) return;
  // A slow breath, sampled per frame rather than animated on its own: the
  // exhibition repaints every turn anyway, and contaminated ground that
  // shimmers on its own schedule would keep the animation pump awake for
  // twenty turns.
  const breathe = 0.86 + 0.14 * Math.sin(now / 640), glow = falloutGlow(), inradius = S * SQ3 / 2;
  cx.save();
  for (const [bucket, group] of buckets) {
    const presence = falloutPresence((bucket + 1) / 4);
    for (let start = 0; start < group.length; start += 48) {
      const part = group.slice(start, start + 48).map(t => {
        const [x, y0] = hexXY(t.pos[0], t.pos[1]);
        return [t, x, y0 - elev(t)];
      });
      cx.beginPath();
      for (const [, x, y] of part) appendHexPath(x, y, S - 0.2);
      cx.fillStyle = FALLOUT_CHAR; cx.globalAlpha = 0.82 * presence; cx.fill();
      cx.fillStyle = FALLOUT_ACID; cx.globalAlpha = 0.17 * presence; cx.fill();
      cx.globalAlpha = 0.9 * presence * breathe;
      for (const [t, x, y] of part) {
        const [gx, gy, r] = falloutGlowAt(t.pos, x, y, inradius);
        cx.drawImage(glow, gx - r, gy - r * YS, 2 * r, 2 * r * YS);
      }
      cx.beginPath();
      for (const [t, x, y] of part) for (let side = 0; side < 6; side++) {
        const across = nbrTile(t.pos, DIRS[side]);
        if (across && falloutStrength(across)) continue;
        const [ax, ay] = corner(x, y, S * .93, EDGE_CORNERS[side][0]), [bx, by] = corner(x, y, S * .93, EDGE_CORNERS[side][1]);
        cx.moveTo(ax, ay); cx.lineTo(bx, by);
      }
      cx.globalAlpha = presence * breathe;
      strokeFalloutRim(inradius);
    }
  }
  cx.restore();
}
// The same land on the globe, faded by the same fog term the other strategic
// marks use so a remembered crater reads as memory.
function drawPlanetFallout(cells, visible, spectator) {
  let glow = null;
  for (const entry of cells) {
    const strength = falloutStrength(entry.tile);
    if (!strength) continue;
    glow ||= falloutGlow();
    const presence = planetStrategicAlpha(entry, visible, spectator) * falloutPresence(strength);
    const {points, center, cell} = entry, inradius = planetCellInradius(entry);
    cx.save();
    planetPath(cx, points);
    cx.fillStyle = FALLOUT_CHAR; cx.globalAlpha = 0.82 * presence; cx.fill();
    cx.fillStyle = FALLOUT_ACID; cx.globalAlpha = 0.17 * presence; cx.fill();
    cx.globalAlpha = 0.9 * presence;
    const [gx, gy, r] = falloutGlowAt(entry.tile.pos, center.x, center.y, inradius);
    cx.drawImage(glow, gx - r, gy - r, 2 * r, 2 * r);
    cx.beginPath();
    for (let side = 0; cell && side < points.length; side++) {
      const across = TMAP.get(cell.nbrs[side]);
      if (across && falloutStrength(across)) continue;
      const a = points[side], b = points[(side + 1) % points.length];
      cx.moveTo(center.x + (a.x - center.x) * .93, center.y + (a.y - center.y) * .93);
      cx.lineTo(center.x + (b.x - center.x) * .93, center.y + (b.y - center.y) * .93);
    }
    cx.globalAlpha = presence;
    strokeFalloutRim(inradius);
    cx.restore();
  }
}
// The radiation sign over a contaminated tile: black blades on yellow, in the
// hex's top corner, clear of whatever stands in the middle of it. Drawn last,
// for under a mine or a district nobody saw it.
function drawFalloutSign(t, x, y) {
  if (!falloutStrength(t)) return;
  const r = S * .2;
  cx.save();
  cx.translate(x, y - S * .64);
  cx.fillStyle = "#ffd91f"; cx.strokeStyle = "#141a05"; cx.lineWidth = r * .24;
  cx.beginPath(); cx.arc(0, 0, r, 0, 7); cx.fill(); cx.stroke();
  cx.fillStyle = "#141a05";
  cx.beginPath();
  for (let blade = 0; blade < 3; blade++) {
    const at = -Math.PI / 2 + Math.PI / 3 + blade * 2 * Math.PI / 3;
    cx.moveTo(0, 0); cx.arc(0, 0, r * .8, at - Math.PI / 6, at + Math.PI / 6); cx.closePath();
  }
  cx.fill();
  cx.fillStyle = "#ffd91f"; cx.beginPath(); cx.arc(0, 0, r * .27, 0, 7); cx.fill();
  cx.fillStyle = "#141a05"; cx.beginPath(); cx.arc(0, 0, r * .15, 0, 7); cx.fill();
  cx.restore();
}
// Every contaminated tile there is, for the corner charts: kept for the turn.
let falloutKept = {tiles: null, turn: -1, held: null, list: []};
function falloutTiles() {
  const tiles = state.map.tiles, turn = state.turn;
  if (falloutKept.tiles !== tiles || falloutKept.turn !== turn || falloutKept.held !== falloutHeld)
    falloutKept = {tiles, turn, held: falloutHeld, list: tiles.filter(t => t.fallout_until && falloutStrength(t))};
  return falloutKept.list;
}
// On a corner chart a tile is a pixel or two, so its fallout is a bright one.
// `at` puts a tile on the chart, or says it is not on it.
function drawMiniFallout(at, size) {
  const tiles = falloutTiles();
  if (!tiles.length) return;
  mx2.save();
  mx2.fillStyle = "#d2ff1f"; mx2.globalAlpha = .9;
  mx2.beginPath();
  for (const t of tiles) {
    const point = at(t.pos);
    if (point) { mx2.moveTo(point[0] + size, point[1]); mx2.arc(point[0], point[1], size, 0, 7); }
  }
  mx2.fill();
  mx2.restore();
}

// ----------------------------------------------------------- missile flight
// One arc vocabulary for both projections. `squashY` is the flat board's
// dimetric squash (1 on the globe, whose tilt lives in the transform), and
// `px` scales the strokes so a delivery over a coin-sized globe is not drawn
// with the flat board's line weights. One leg of a flight through portals comes
// with its own `ease`, the `glow` its exhaust has left, whether the missile has
// `gone` on from it, and the colour of the `ring` it leaves from.
function drawMissileArc(start, end, progress, thermo, squashY, px,
                        {ease = easeIO, glow: left = 1, gone = false, ring: ringColor = "#ffd35e"} = {}) {
  const bend = thermo ? 1.5 : 1.2;
  const at = skyLaunchPoint(start, end, progress, bend, ease);
  const ahead = skyLaunchPoint(start, end, Math.min(1, progress + 0.01), bend, ease);
  cx.save();
  cx.lineCap = "round";
  // The travelled exhaust: a wide soft halo under a hot core, brightest just
  // behind the warhead. A missile over a busy board has to read at survey
  // zoom — one thin warm line does not.
  const steps = Math.max(1, Math.ceil(progress * 22));
  for (const [halo, width, gain] of [[true, 7, 0.22], [false, 2.4, 0.85]]) {
    cx.strokeStyle = halo ? "#ff7a35" : thermo ? "#ffb168" : "#ffd35e";
    let prev = null;
    for (let step = 0; step <= steps; step++) {
      const point = skyLaunchPoint(start, end, progress * step / steps, bend, ease);
      if (prev) {
        const along = step / steps;
        cx.globalAlpha = (gain * along * along + 0.03) * left;
        cx.lineWidth = (width * (0.5 + 0.5 * along)) * px;
        cx.beginPath(); cx.moveTo(prev.x, prev.y); cx.lineTo(point.x, point.y);
        cx.stroke();
      }
      prev = point;
    }
  }
  if (gone) { cx.restore(); cx.globalAlpha = 1; return; }
  // The launch announces itself: a ring widening off the platform for the
  // first beats of the flight.
  if (progress < 0.3) {
    cx.globalAlpha = (1 - progress / 0.3) * 0.7;
    cx.strokeStyle = ringColor;
    cx.lineWidth = 1.8 * px;
    const ring = (8 + progress * 52) * px;
    cx.beginPath();
    cx.ellipse(start.x, start.y, ring, ring * squashY, 0, 0, 7);
    cx.stroke();
  }
  // The warhead itself: a hot glow around a sliver pointed along the flight.
  const glow = cx.createRadialGradient(at.x, at.y, 0, at.x, at.y, 11 * px);
  glow.addColorStop(0, "rgba(255,240,205,0.9)");
  glow.addColorStop(0.4, "rgba(255,170,80,0.45)");
  glow.addColorStop(1, "rgba(255,140,50,0)");
  cx.globalAlpha = 1;
  cx.fillStyle = glow;
  cx.beginPath(); cx.arc(at.x, at.y, 11 * px, 0, 7); cx.fill();
  cx.translate(at.x, at.y);
  cx.rotate(Math.atan2(ahead.y - at.y, ahead.x - at.x));
  cx.fillStyle = "#fff3d8";
  cx.beginPath();
  cx.moveTo(6.5 * px, 0); cx.lineTo(-4.5 * px, -2.6 * px);
  cx.lineTo(-2.8 * px, 0); cx.lineTo(-4.5 * px, 2.6 * px);
  cx.closePath(); cx.fill();
  cx.restore();
  cx.globalAlpha = 1;
}
// Hold a screen weight as the camera pulls back: a delivery is exactly the
// event a survey zoom is watching for. Portals pulls back past .25, and there
// a missile stays as heavy on the screen as it is at .25.
function missileWeight() {
  return Math.max(1, Math.min(2.5, 1 / cam.scale), .625 / cam.scale);
}
// The flat board's delivery pass: every stocked blast whose arrival is still
// ahead is a missile in the air. The origin is drawn beside the target's
// nearest copy so an arc never spans the long way around a seam.
function drawMissileStrikes(now) {
  for (const b of anim.blasts) {
    if (!b.from || !b.flight || now >= b.t0) continue;
    const progress = Math.max(0, 1 - (b.t0 - now) / b.flight);
    if (b.legs?.length > 1) { drawMissileLegs(b, progress); continue; }
    const impact = unitMapPoint(b.pos);
    const origin = unitMapPoint(b.from, impact.x, impact.y);
    const [sx, sy] = mapPointToView(origin);
    const [ex, ey] = mapPointToView(impact);
    drawMissileArc({x: sx, y: sy}, {x: ex, y: ey}, progress, b.thermo, YS, missileWeight());
  }
}
// A flight through portals: one speed over all its legs, each drawn on its own
// board, with nothing across the gap between them. The exhaust on a board the
// missile has left dies away, and it comes out of a gate in the gate's colour.
function drawMissileLegs(b, progress) {
  const px = missileWeight();
  const legs = b.legs.map(ends => {
    const [start, end] = ends.map(pos => {
      const [x, y] = mapPointToView(unitMapPoint(pos));
      return {x, y};
    });
    return {start, end, span: Math.hypot(end.x - start.x, end.y - start.y)};
  });
  const whole = legs.reduce((sum, leg) => sum + leg.span, 0), flown = easeIO(progress) * whole;
  let before = 0;
  legs.forEach(({start, end, span}, index) => {
    const after = before + span, gone = index < legs.length - 1 && flown >= after;
    if (flown >= before) drawMissileArc(start, end, gone ? 1 : (flown - before) / (span || 1), b.thermo, YS, px, {
      ease: along => along, gone, glow: gone ? 1 - (flown - after) / (whole - after || 1) : 1,
      ring: index ? "#6ef9f2" : undefined,
    });
    before = after;
  });
}

// --------------------------------------------------- detonation, globe view
// The same film on the globe. Everything here draws inside the
// planet's ground transform so the rings ride the tilt with their tile; the
// screen-space flash is shared with the flat board and reads `b.screen` the
// same way. This painter also owns record expiry on planet worlds, where
// drawNuclearBlasts never runs.
function drawPlanetBlasts(cells, now, onSheet) {
  if (!anim.blasts.length) return;
  const floor = onSheet ?? 0.02;
  const cellByPos = new Map(cells.map(cell => [key(cell.tile.pos), cell]));
  for (let i = anim.blasts.length - 1; i >= 0; i--) {
    const b = anim.blasts[i];
    const e = (now - b.t0) / b.dur;
    if (e >= 1) { anim.blasts.splice(i, 1); continue; }
    const cell = cellByPos.get(key(b.pos));
    const facing = cell && cell.center.z >= floor;
    if (e < 0) {
      // Still in the air. Both ends have to face the camera: an arc with one
      // foot behind the horizon would cut straight through the planet.
      const origin = b.from && cellByPos.get(key(b.from));
      if (!facing || !origin || origin.center.z < floor) continue;
      const px = Math.max(0.5, Math.min(1.4, planetCellInradius(cell) / 8));
      drawMissileArc(origin.center, cell.center, 1 - (b.t0 - now) / b.flight,
                     b.thermo, 1, px);
      continue;
    }
    if (!facing) { b.screen = null; b.screenReach = null; continue; }
    const reach = 2 * planetCellInradius(cell) * (b.radius + 0.5);
    if (cx.getTransform) {
      const m = cx.getTransform();
      b.screen = [m.a * cell.center.x + m.c * cell.center.y + m.e,
                  m.b * cell.center.x + m.d * cell.center.y + m.f];
      b.screenReach = Math.hypot(m.a, m.b) * reach;
    }
    if (!b.kicked) b.kicked = true;
    cx.save();
    drawPlanetStrategicBlast(b, cell.center.x, cell.center.y, reach, e,
                             planetCellInradius(cell));
    cx.restore();
  }
}
function drawPlanetStrategicBlast(b, x, y, reach, e, inradius) {
  const fade = 1 - e;
  const ee = 1 - (1 - e) * (1 - e);
  // The denied disk, hatched like the flat board's so the ground stays
  // readable under it. Circles, not ellipses: the tilt is the transform's.
  cx.globalAlpha = 0.5 * fade + 0.12;
  cx.strokeStyle = "#ff8b3d";
  cx.lineWidth = 1.4;
  cx.beginPath(); cx.arc(x, y, reach, 0, 7); cx.stroke();
  cx.save();
  cx.beginPath(); cx.arc(x, y, reach, 0, 7); cx.clip();
  cx.globalAlpha = 0.3 * fade + 0.08;
  cx.beginPath();
  for (let h = -reach; h <= reach; h += 6) {
    cx.moveTo(x + h - reach, y - reach);
    cx.lineTo(x + h + reach, y + reach);
  }
  cx.stroke();
  cx.restore();
  for (const [delay, alpha] of [[0, 1], [0.12, 0.6]]) {
    const re = (e - delay) / (0.6 - delay);
    if (re <= 0 || re >= 1) continue;
    const rr = reach * (0.1 + (1 - (1 - re) * (1 - re)) * 1.8);
    cx.globalAlpha = alpha * (1 - re);
    cx.strokeStyle = "#ffd35e";
    cx.lineWidth = 3.2 * (1 - re) + 1;
    cx.beginPath(); cx.arc(x, y, rr, 0, 7); cx.stroke();
  }
  // The explosion; the tilt lives in the transform, so no squash here.
  drawBlastFireball(x, y, reach, e, 1, x * 0.013 + y * 0.007);
  // The symbol, sized to the cell rather than the flat board's fixed type.
  const lift = inradius * (2.2 + ee * 1.4);
  cx.globalAlpha = e < 0.75 ? 1 : Math.max(0, (1 - e) / 0.25);
  cx.font = `bold ${Math.round(Math.max(11, inradius * 1.7))}px sans-serif`;
  cx.textAlign = "center";
  cx.lineWidth = 3;
  cx.strokeStyle = "#170d05";
  cx.strokeText("☢", x, y - lift);
  cx.fillStyle = b.thermo ? "#ff7a4a" : "#ffcf5a";
  cx.fillText("☢", x, y - lift);
  cx.globalAlpha = 1;
}
