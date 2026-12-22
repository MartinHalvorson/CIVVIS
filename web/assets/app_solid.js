"use strict";

// A world that is a solid with flat faces, not a ball: the tetrahedron, and
// whatever shapes follow it. Loaded ahead of the renderer, which asks these
// for the few things a solid does differently and draws everything else as it
// draws a globe.
//
// The lattice arrives exactly as a globe's does: every corner a direction
// from the centre of the world (`decodePlanet`). A solid adds its faces, as
// outward unit normals, and how far a face is from the centre when its
// corners are one unit away. That is enough to put any direction back on the
// surface (`solidPoint`), so nothing else about the page has to know: the
// minimap, a chart and anything that only wants directions keep the round
// lattice, and the main view flattens it.
//
// What is different on a solid:
//   - a face is seen or it is not. A globe hides a tile as it turns past the
//     limb; a solid hides a whole face at once, when the face turns its back
//     (`solidView`). A tile's `center.z`, which everything downstream reads
//     as "how squarely does this face me", is its face's answer.
//   - a tile on an edge is folded over it. When one of its two faces is
//     hidden, the half on that face is pulled up onto the edge, so the tile
//     ends at the silhouette instead of folding back over its neighbours.
//   - the silhouette is a polygon (`solidLimbPath`).

// What the page has to know about a solid before its geometry arrives: how
// many columns of the storage rectangle one step of frequency is (a globe's
// is five), and how much larger than a globe of the same rectangle it is
// drawn, so its tiles come out the size a globe's do. A globe of `5n` columns
// has an edge of `1 / sin 72°` radii across `n` tiles; a tetrahedron of `2n`
// has one of `sqrt(8/3)`.
const SOLID_SHAPES = {
  tetrahedron:{columns:2, zoom:(5 / Math.sin(72 * Math.PI / 180)) / (2 * Math.sqrt(8 / 3))},
};
function solidShape(st) {
  return SOLID_SHAPES[st?.map?.shape] || null;
}

// The solid a geometry message describes, or null for a globe.
function solidDecode(raw) {
  if (!raw || !Array.isArray(raw.faces) || raw.faces.length < 4) return null;
  const unit = v => { const l = Math.hypot(v[0], v[1], v[2]) || 1; return [v[0] / l, v[1] / l, v[2] / l]; };
  return {
    id:String(raw.solid || "solid"),
    normals:raw.faces.map(unit),
    vertices:(raw.vertices || []).map(unit),
    inradius:Number(raw.inradius) || 1,
  };
}

// A decoded lattice with its solid on it, placed: what `PLANET` holds. A
// globe's comes back as it was, with no solid.
function solidPlanet(planet, raw) {
  planet.solid = solidDecode(raw);
  if (planet.solid) solidPlace(planet, planet.solid);
  return planet;
}

// Which face a direction leaves the solid through.
function solidFaceOf(solid, p) {
  let best = 0, most = -Infinity;
  for (let face = 0; face < solid.normals.length; face++) {
    const n = solid.normals[face], d = n[0] * p[0] + n[1] * p[1] + n[2] * p[2];
    if (d > most) { most = d; best = face; }
  }
  return best;
}

// The point of the surface in a direction. Anything at or under one unit from
// the centre is a direction, and lands on the surface; anything higher is in
// the sky, and keeps its height above it.
function solidPoint(solid, p) {
  const r = Math.hypot(p[0], p[1], p[2]);
  if (!(r > 0)) return p;
  let most = -Infinity;
  for (const n of solid.normals) most = Math.max(most, n[0] * p[0] + n[1] * p[1] + n[2] * p[2]);
  if (!(most > 0)) return p;
  const surface = solid.inradius * r / most;
  const k = (r > 1.001 ? surface + r - 1 : surface) / r;
  return [p[0] * k, p[1] * k, p[2] * k];
}

// Give every cell of a decoded lattice its place on the solid:
//   at      where it stands, on the surface
//   flat    its corners there
//   faces   the face each corner is on
//   face    the one face it lies on, or -1 when it is on more than one
//   normal  which way it looks
//   fold    for a tile folded over an edge, where each corner goes when its
//           own face is hidden: straight up onto the edge
function solidPlace(planet, solid) {
  const corner = id => [planet.corners[3 * id], planet.corners[3 * id + 1], planet.corners[3 * id + 2]];
  const mean = points => {
    const out = [0, 0, 0];
    for (const p of points) { out[0] += p[0]; out[1] += p[1]; out[2] += p[2]; }
    return out.map(v => v / points.length);
  };
  for (const cell of planet.cells.values()) {
    const round = cell.ids.map(corner);
    cell.flat = round.map(p => solidPoint(solid, p));
    cell.faces = round.map(p => solidFaceOf(solid, p));
    const distinct = [...new Set(cell.faces)];
    const sum = [0, 0, 0];
    for (const face of distinct) for (let i = 0; i < 3; i++) sum[i] += solid.normals[face][i];
    const length = Math.hypot(sum[0], sum[1], sum[2]) || 1;
    cell.normal = sum.map(v => v / length);
    cell.at = mean(cell.flat);
    cell.face = distinct.length === 1 ? distinct[0] : -1;
    cell.fold = null;
    const sides = cell.ids.length;
    if (distinct.length !== 2 || sides % 2) continue;
    // The fold crosses the two sides whose ends are on different faces. A
    // corner's partner is the one it would meet if the tile were shut along
    // the fold, and the edge is under the middle of the two.
    const cut = cell.faces.findIndex((face, i) => face !== cell.faces[(i + 1) % sides]);
    cell.fold = cell.flat.map((p, i) => {
      const partner = ((2 * cut + 1 - i) % sides + sides) % sides;
      const q = cell.flat[partner];
      return solidPoint(solid, [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2, (p[2] + q[2]) / 2]);
    });
    cell.at = mean(cell.fold);
  }
}

// What is worked out once for a camera and kept on it: how squarely each face
// looks at it (one is face on, zero is edge on, and under zero the face has
// turned away), and the same camera without its solid, for projecting points
// that are already on the surface. A camera copied from another and then
// turned carries the other's answers with it, so they are kept with the view
// they were worked out for.
function solidView(camera) {
  const kept = camera.solidView;
  if (kept && kept.latitude === camera.latitude && kept.longitude === camera.longitude &&
      kept.roll === camera.roll && kept.radius === camera.radius && kept.solid === camera.solid) return kept;
  const out = planetViewBasis(camera).out;
  return camera.solidView = {
    latitude:camera.latitude, longitude:camera.longitude, roll:camera.roll, radius:camera.radius,
    solid:camera.solid, out,
    facing:camera.solid.normals.map(n => n[0] * out[0] + n[1] * out[1] + n[2] * out[2]),
    bare:{...camera, solid:null, solidView:null},
    projScale:NaN, projX0:NaN, projY0:NaN, projStamp:0, px:null, py:null, ps:null,
  };
}

// A cell of the main view, as `planetCellGeometry` hands one back.
function solidCellGeometry(cell, camera, scale, centerX, centerY, behind) {
  const view = solidView(camera), {facing, bare, out} = view;
  let toward = -Infinity;
  if (cell.fold) for (const face of cell.faces) toward = Math.max(toward, facing[face]);
  else if (cell.face >= 0) toward = facing[cell.face];
  else {
    // The cut corner of the solid, which looks out between its faces.
    const n = cell.normal;
    toward = n[0] * out[0] + n[1] * out[1] + n[2] * out[2];
  }
  // A face edge on is a line. A globe keeps a tile a little past the limb,
  // because some of it is still this side; a face turned away has nothing
  // this side.
  if (!(toward > Math.max(behind, .004))) return null;
  if (view.projScale !== scale || view.projX0 !== centerX || view.projY0 !== centerY) {
    view.projScale = scale; view.projX0 = centerX; view.projY0 = centerY;
    view.projStamp = (view.projStamp + 1) | 0;
    if (view.projStamp <= 0) { view.projStamp = 1; if (view.ps) view.ps.fill(0); }
  }
  const stamp = view.projStamp, ids = cell.ids;
  const center = planetProject(cell.at, bare, scale, centerX, centerY);
  center.z = toward;
  const points = new Array(cell.flat.length);
  for (let i = 0; i < cell.flat.length; i++) {
    const hidden = cell.fold && facing[cell.faces[i]] <= 0;
    if (!hidden && ids && ids[i] >= 0) {
      const id = ids[i];
      if (!view.ps || id >= view.ps.length) {
        const cap = Math.max(id + 1, view.ps ? view.ps.length * 2 : 256);
        const npx = new Float64Array(cap), npy = new Float64Array(cap), nps = new Uint32Array(cap);
        if (view.ps) { npx.set(view.px); npy.set(view.py); nps.set(view.ps); }
        view.px = npx; view.py = npy; view.ps = nps;
      }
      if (view.ps[id] === stamp) {
        points[i] = {x:view.px[id], y:view.py[id], z:toward};
      } else {
        const point = planetProject(cell.flat[i], bare, scale, centerX, centerY);
        view.px[id] = point.x; view.py[id] = point.y; view.ps[id] = stamp;
        point.z = toward;
        points[i] = point;
      }
    } else {
      const point = planetProject(hidden ? cell.fold[i] : cell.flat[i], bare, scale, centerX, centerY);
      point.z = toward;
      points[i] = point;
    }
  }
  return {cell, points, center};
}

// The silhouette, as the corners of a convex polygon in screen order.
function solidLimb(camera, scale, centerX, centerY, grow = 1) {
  const {bare} = solidView(camera);
  const points = camera.solid.vertices
    .map(v => planetProject(v, bare, scale * grow, centerX, centerY))
    .sort((a, b) => a.x - b.x || a.y - b.y);
  const turn = (o, a, b) => (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
  const half = list => {
    const hull = [];
    for (const p of list) {
      while (hull.length >= 2 && turn(hull[hull.length - 2], hull[hull.length - 1], p) <= 0) hull.pop();
      hull.push(p);
    }
    hull.pop();
    return hull;
  };
  return [...half(points), ...half([...points].reverse())];
}

// Lay the silhouette down as a path: what `arc(centerX, centerY, radius)` is
// to a globe.
function solidLimbPath(context, camera, scale, centerX, centerY, grow = 1) {
  const limb = solidLimb(camera, scale, centerX, centerY, grow);
  limb.forEach((p, i) => i ? context.lineTo(p.x, p.y) : context.moveTo(p.x, p.y));
  context.closePath();
}

// The edges this side of the solid, drawn over the ground: the crease between
// two faces that are both in view, and the silhouette. Without them two faces
// lit nearly alike read as one flat sheet.
function drawSolidEdges(context, camera, scale, centerX, centerY) {
  const solid = camera.solid, {facing, bare} = solidView(camera);
  const on = (vertex, face) => {
    const n = solid.normals[face];
    return n[0] * vertex[0] + n[1] * vertex[1] + n[2] * vertex[2] > solid.inradius - 1e-6;
  };
  const radius = camera.radius * scale;
  context.save();
  context.lineCap = "round";
  for (let a = 0; a < solid.vertices.length; a++) for (let b = a + 1; b < solid.vertices.length; b++) {
    const faces = [];
    for (let face = 0; face < solid.normals.length; face++)
      if (on(solid.vertices[a], face) && on(solid.vertices[b], face)) faces.push(face);
    if (faces.length !== 2) continue;
    const seen = faces.filter(face => facing[face] > 0).length;
    if (!seen) continue;
    const from = planetProject(solid.vertices[a], bare, scale, centerX, centerY);
    const to = planetProject(solid.vertices[b], bare, scale, centerX, centerY);
    context.beginPath(); context.moveTo(from.x, from.y); context.lineTo(to.x, to.y);
    context.strokeStyle = seen === 2 ? "rgba(8,14,24,.5)" : "rgba(196,235,255,.55)";
    context.lineWidth = Math.max(.6, Math.min(seen === 2 ? 2.2 : 1.4, radius * .006));
    context.stroke();
  }
  context.restore();
}

// The tetrahedron's net is an alternate main view, not a different board.
// Its three hinges are the edges of the viewed seat's home face. Seams on
// the opposite side are cut, so an edge tile can have two clickable pieces.
const TETRA_NET_HEIGHT = Math.sqrt(3) / 2;
const TETRA_NET = {open:false, world:null, seat:null, planet:null, face:0,
                   zoom:1, x:0, y:TETRA_NET_HEIGHT / 3, hits:[]};
const TETRA_NET_CACHE = new WeakMap();

function tetrahedronMap(st = state) {
  return st?.map?.shape === "tetrahedron";
}
function tetraNetIsOpen() {
  return TETRA_NET.open && tetrahedronMap();
}
function tetraNetFit() {
  TETRA_NET.zoom = 1;
  TETRA_NET.x = 0;
  TETRA_NET.y = TETRA_NET_HEIGHT / 3;
}

// Each corner on the net carries its actual vertex id. Reflect the centre's
// missing corner in the shared edge to place the new apex of an outer face.
function tetraNetFaces(solid, home) {
  const vertices = solid.vertices;
  const onFace = solid.normals.map(normal => vertices.flatMap((v, id) =>
    Math.abs(dot3(v, normal) - solid.inradius) < 1e-6 ? [id] : []));
  const [top, ...sides] = [...onFace[home]].sort((a, b) => vertices[b][2] - vertices[a][2] || a - b);
  const delta = (a, b) => a.map((value, axis) => value - b[axis]);
  const [left, right] = dot3(cross3(delta(vertices[sides[0]], vertices[top]),
                                      delta(vertices[sides[1]], vertices[top])), solid.normals[home]) > 0
    ? sides : sides.reverse();
  const middle = new Map([[top, [0, -2 * TETRA_NET_HEIGHT / 3]],
                          [left, [-.5, TETRA_NET_HEIGHT / 3]],
                          [right, [.5, TETRA_NET_HEIGHT / 3]]]);
  return onFace.map((ids, face) => {
    const shared = ids.filter(id => middle.has(id));
    const points = ids.map(id => {
      if (face === home || middle.has(id)) return middle.get(id);
      const lost = middle.get([...middle.keys()].find(corner => !ids.includes(corner)));
      return lost.map((value, axis) => middle.get(shared[0])[axis] + middle.get(shared[1])[axis] - value);
    });
    const [a, b, c] = ids.map(id => vertices[id]);
    const ab = delta(b, a), ac = delta(c, a);
    const bb = dot3(ab, ab), bc = dot3(ab, ac), cc = dot3(ac, ac), area = bb * cc - bc * bc;
    const [p, q, r] = points;
    const normal = solid.normals[face];
    const project = direction => {
      const k = solid.inradius / dot3(direction, normal);
      const offset = direction.map((value, axis) => value * k - a[axis]);
      const u = dot3(offset, ab), v = dot3(offset, ac);
      const wb = (u * cc - v * bc) / area, wc = (v * bb - u * bc) / area;
      return p.map((value, axis) => value + wb * (q[axis] - value) + wc * (r[axis] - value));
    };
    return {ids, points, project};
  });
}

// The bisecting planes between face normals pass through the origin. Clip
// the rays before projection, so both copies of a cut share the exact same
// endpoints as their neighbours on their own faces, even at a corner.
function tetraNetClip(points, normals, face) {
  const epsilon = 1e-9;
  for (let other = 0; other < normals.length && points.length; other++) {
    if (other === face) continue;
    const distance = p => dot3(p, normals[face]) - dot3(p, normals[other]);
    const clipped = [];
    let from = points.at(-1), a = distance(from);
    for (const to of points) {
      const b = distance(to);
      if ((a < -epsilon && b > epsilon) || (a > epsilon && b < -epsilon)) {
        const t = a / (a - b);
        clipped.push(from.map((value, axis) => value + t * (to[axis] - value)));
      }
      if (b >= -epsilon) clipped.push(to);
      from = to; a = b;
    }
    points = clipped;
  }
  return points;
}

function tetraNetGeometry(planet, home) {
  const cached = TETRA_NET_CACHE.get(planet);
  if (cached?.home === home) return cached;
  const solid = planet.solid, faces = tetraNetFaces(solid, home), tiles = new Map();
  for (const [key, cell] of planet.cells) {
    const directions = cell.ids.map(id => Array.from(planet.corners.subarray(3 * id, 3 * id + 3)));
    const pieces = [];
    for (const [face, panel] of faces.entries()) {
      if (cell.face >= 0 && cell.face !== face) continue;
      const clipped = cell.face === face ? directions : tetraNetClip(directions, solid.normals, face);
      if (clipped.length < 3) continue;
      const points = clipped.map(panel.project);
      const area = points.reduce((sum, [x, y], i) => {
        const [nx, ny] = points[(i + 1) % points.length];
        return sum + x * ny - y * nx;
      }, 0);
      if (Math.abs(area) > 1e-12) pieces.push({face, points});
    }
    const face = solidFaceOf(solid, cell.center);
    const marker = pieces.find(piece => piece.face === face) || pieces[0];
    if (marker) tiles.set(key, {pieces, markerFace:marker.face,
                                marker:faces[marker.face].project(cell.center)});
  }
  const layout = {home, faces, tiles};
  TETRA_NET_CACHE.set(planet, layout);
  return layout;
}

function tetraNetLayout() {
  const seat = eventViewPlayer(state) ?? observedPlayerIds()[0] ?? null;
  if (TETRA_NET.world !== state.seed || TETRA_NET.seat !== seat || TETRA_NET.planet !== PLANET) {
    const anchor = playerAnchor(seat);
    const cell = anchor && PLANET.cells.get(key(anchor.pos));
    TETRA_NET.face = solidFaceOf(PLANET.solid, cell?.center || planetViewBasis(planetCamera()).out);
    TETRA_NET.world = state.seed; TETRA_NET.seat = seat; TETRA_NET.planet = PLANET;
    tetraNetFit();
  }
  return tetraNetGeometry(PLANET, TETRA_NET.face);
}
function tetraNetFrame() {
  const {left, right, top, bottom} = mapFocusBounds();
  const padding = Math.min(32, (right - left) * .06, (bottom - top) * .06);
  const base = Math.max(1, Math.min((right - left - 2 * padding) / 2,
                                  (bottom - top - 2 * padding) / (2 * TETRA_NET_HEIGHT)));
  return {x:(left + right) / 2, y:(top + bottom) / 2, base, scale:base * TETRA_NET.zoom};
}
function tetraNetScreen([x, y], frame) {
  return {x:frame.x + (x - TETRA_NET.x) * frame.scale,
          y:frame.y + (y - TETRA_NET.y) * frame.scale};
}
function tetraNetZoomTo(want, x, y, fromX = x, fromY = y) {
  const frame = tetraNetFrame();
  const zoom = Math.max(1, Math.min(6, want));
  if (zoom === 1) { tetraNetFit(); return; }
  TETRA_NET.zoom = zoom;
  const scale = frame.base * zoom;
  TETRA_NET.x += ((fromX ?? frame.x) - frame.x) / frame.scale - ((x ?? frame.x) - frame.x) / scale;
  TETRA_NET.y += ((fromY ?? frame.y) - frame.y) / frame.scale - ((y ?? frame.y) - frame.y) / scale;
  tetraNetClampPan();
}
function tetraNetClampPan() {
  TETRA_NET.x = Math.max(-1, Math.min(1, TETRA_NET.x));
  TETRA_NET.y = Math.max(-2 * TETRA_NET_HEIGHT / 3, Math.min(4 * TETRA_NET_HEIGHT / 3, TETRA_NET.y));
}
function tetraNetDrag(gesture, dx, dy) {
  if (!tetraNetIsOpen()) return false;
  if (TETRA_NET.zoom <= 1) return true;
  gesture.netStart ??= [TETRA_NET.x, TETRA_NET.y];
  const {scale} = tetraNetFrame();
  TETRA_NET.x = gesture.netStart[0] - dx / scale;
  TETRA_NET.y = gesture.netStart[1] - dy / scale;
  tetraNetClampPan();
  return true;
}
function tetraNetCenterOn(pos) {
  if (!tetraNetIsOpen() || !planetReady()) return false;
  const old = TETRA_NET_CACHE.get(PLANET);
  const world = TETRA_NET.world, seat = TETRA_NET.seat;
  const layout = tetraNetLayout(), marker = layout.tiles.get(key(pos))?.marker;
  // The automatic focus on a newly watched seat starts at the full net.
  if (old === layout && world === TETRA_NET.world && seat === TETRA_NET.seat && marker) {
    TETRA_NET.zoom = Math.max(TETRA_NET.zoom, 2);
    [TETRA_NET.x, TETRA_NET.y] = marker;
  }
  draw(); drawMini();
  return true;
}

function tetraNetHit(x, y) {
  for (let i = TETRA_NET.hits.length - 1; i >= 0; i--) {
    const hit = TETRA_NET.hits[i];
    if (pointInsidePlanetCell(x, y, hit.points)) return hit.pos;
  }
  return null;
}

function drawTetraNet() {
  const layout = tetraNetLayout(), frame = tetraNetFrame();
  const mapPoint = point => tetraNetScreen(point, frame);
  const {turnVisible} = tileSight(), spectator = !Number.isInteger(state.view_player);
  const targets = new Map((sel?.reachable || []).map(pos => [key(pos), "#74d7ff"]));
  for (const action of sel ? state.legal_actions || [] : [])
    if (action.unit === sel.id && ["attack", "ranged", "theological_attack"].includes(action.type))
      targets.set(key(action.target), "#ff685e");
  const faces = layout.faces.map(face => face.points.map(mapPoint));
  const markers = new Map(), hits = [], glyphs = [];
  const step = frame.scale / Math.max(1, PLANET.frequency);
  TETRA_NET.hits = hits;
  planetGpuHide();
  cx.setTransform(DPR, 0, 0, DPR, 0, 0);
  cx.fillStyle = "#090f14"; cx.fillRect(0, 0, MAPW, MAPH);
  // Clip each face's bleeding ground to its own triangle, so neither an
  // antialias crack at a hinge nor a stray stroke beyond a cut is visible.
  for (const points of faces) {
    planetPath(cx, points);
    cx.fillStyle = spectator ? "#142538" : "#262b2e"; cx.fill();
  }
  const entries = faces.map(() => []);
  for (const tile of state.map.tiles) {
    const k = key(tile.pos), geometry = layout.tiles.get(k);
    if (!geometry) continue;
    const center = mapPoint(geometry.marker);
    markers.set(k, center);
    let color;
    for (const piece of geometry.pieces) {
      const points = piece.points.map(mapPoint);
      if (points.every(p => p.x < 0) || points.every(p => p.x > MAPW) ||
          points.every(p => p.y < 0) || points.every(p => p.y > MAPH)) continue;
      color ??= `rgb(${planetMiniCellColor(tile, turnVisible, spectator).map(Math.round).join(",")})`;
      entries[piece.face].push({points, color, pos:tile.pos, target:targets.get(k)});
      if (step >= 18 && piece.face === geometry.markerFace) glyphs.push({tile, points, center});
    }
  }
  for (const [face, polygons] of entries.entries()) {
    cx.save(); planetPath(cx, faces[face]); cx.clip();
    cx.lineJoin = "round";
    // Group disjoint cells by colour so each face issues ~15-40 batched paths
    // instead of thousands of per-tile fill/stroke pairs.
    const byColor = new Map(), targeted = [];
    for (const polygon of polygons) {
      let group = byColor.get(polygon.color);
      if (!group) { group = []; byColor.set(polygon.color, group); }
      group.push(polygon.points);
      if (polygon.target) targeted.push(polygon);
      hits.push(polygon);
    }
    cx.lineWidth = 1;
    for (const [color, group] of byColor) {
      cx.beginPath();
      for (const pts of group) {
        if (!pts.length) continue;
        cx.moveTo(pts[0].x, pts[0].y);
        for (let i = 1; i < pts.length; i++) cx.lineTo(pts[i].x, pts[i].y);
        cx.closePath();
      }
      cx.fillStyle = cx.strokeStyle = color;
      cx.fill(); cx.stroke();
    }
    for (const polygon of targeted) {
      planetPath(cx, polygon.points);
      cx.strokeStyle = polygon.target; cx.lineWidth = 1.4; cx.stroke();
    }
    cx.restore();
  }
  for (const [face, points] of faces.entries()) {
    if (face === layout.home) continue;
    planetPath(cx, points); cx.strokeStyle = "#859ca9"; cx.lineWidth = .8; cx.stroke();
  }
  planetPath(cx, faces[layout.home]); cx.strokeStyle = "#ead084"; cx.lineWidth = 1.6; cx.stroke();
  if (glyphs.length) {
    const cities = new Set(state.cities.map(city => key(city.pos)));
    const camps = new Set((state.camps || []).map(key));
    const buildings = districtBuildingsByTile();
    for (const entry of glyphs) withPlanetStrategicCell(entry, turnVisible, spectator, () =>
      drawPlanetStrategicMark(entry.tile, key(entry.tile.pos), cities, camps, buildings));
  }
  for (const city of state.cities) {
    const point = markers.get(key(city.pos));
    if (!point) continue;
    const cityState = ownerIsCityState(city.owner);
    const r = Math.max(3, Math.min(cityState ? 6 : 10, step * .42));
    const color = cityBannerColor(city.owner);
    drawCityIcon(cx, point.x, point.y, r, color, cityState ? "#10151d" : pcol2(city.owner),
                 cityState, Boolean(city.is_capital));
    if (city.is_capital || step >= 21) {
      cx.font = `750 ${step >= 21 ? 12 : 10}px system-ui, sans-serif`;
      cx.textAlign = "center"; cx.fillStyle = "#fff4d4"; cx.strokeStyle = "#091016"; cx.lineWidth = 3;
      cx.strokeText(city.name, point.x, point.y - r - 4);
      cx.fillText(city.name, point.x, point.y - r - 4);
    }
  }
  const units = mapLens === "empire" ? [] : state.units;
  const stacks = strategicUnitStackSlots(units);
  for (const unit of units) {
    const point = markers.get(key(unit.pos));
    if (!point) continue;
    const outline = sel?.id === unit.id ? 2 : 1;
    const offset = strategicUnitStackPlacement(stacks, unit, Math.max(3, step * .4), outline);
    drawPlanetUnitFlag(unit, point.x + offset.x, point.y + offset.y, offset.r, outline);
  }
  retirePlanetEffects(performance.now());
  cx.setTransform(1, 0, 0, 1, 0, 0);
  return true;
}

function tetraNetSwap() {
  if (!tetrahedronMap()) return false;
  takeCameraControl();
  TETRA_NET.open = !TETRA_NET.open;
  TETRA_NET.hits = [];
  tetraNetFit();
  syncMapProjectionSwapControl(); updateZoomOut(); updateSpinButton();
  draw(); drawMini();
  return true;
}
function tetraNetSyncSwapControl(button) {
  if (!tetrahedronMap()) {
    if (TETRA_NET.planet) {
      TETRA_NET.planet = null;
      TETRA_NET.hits = [];
    }
    TETRA_NET.open = false;
    return false;
  }
  const open = tetraNetIsOpen();
  button.closest(".minimap-frame")?.classList.add("minimap-can-swap");
  button.hidden = false;
  button.disabled = false;
  button.textContent = open ? "Fold map" : "Unfold map";
  button.title = open ? "Return to the regular map view" : "Unfold the tetrahedron around your civilization";
  button.setAttribute("aria-label", button.title);
  button.setAttribute("aria-pressed", String(open));
  return true;
}

// Cliff escarpment rendering (extracted from app.js to stay under 40k lines).
function drawCliffEscarpments(groups) {
  cx.save(); cx.lineCap = "round"; cx.lineJoin = "round";
  for (const group of groups) {
    const escarpments = group.cliffs;
    if (!escarpments?.length) continue;
    const scale = group.weight || 1;
    const alpha = group.alpha ?? 1;

    // A cliff needs to read as a landform at the same glance as a mountain or
    // a river. The former face was only a quarter of a hex in depth, which
    // made it look like an ordinary coastline shadow at the strategic zoom.
    // This broader, high-contrast escarpment has a visible crest, wall, and
    // waterline while still leaving most of the neighboring sea tile open.
    const depth = 14.5 * scale;
    const foot = depth * 1.18;

    // Start with a cool silhouette under the rock. It is deliberately wider
    // than the face: that thin seawater-side lip is what separates relief
    // from an outline when a cliff meets deep blue water.
    cx.fillStyle = "#10242b"; cx.globalAlpha = alpha * .88;
    cx.beginPath();
    for (const [ax, ay, bx, by, nx, ny] of escarpments) {
      cx.moveTo(ax, ay); cx.lineTo(bx, by);
      cx.lineTo(bx + nx * foot, by + ny * foot);
      cx.lineTo(ax + nx * foot, ay + ny * foot);
      cx.closePath();
    }
    cx.fill();

    // The face has a sunward upper plane and a cooler lower cut. Keeping these
    // as nested polygons is cheaper than per-edge gradients and remains crisp
    // on the globe where projected cells are not axis-aligned.
    cx.fillStyle = "#68503d"; cx.globalAlpha = alpha * .98;
    cx.beginPath();
    for (const [ax, ay, bx, by, nx, ny] of escarpments) {
      cx.moveTo(ax, ay); cx.lineTo(bx, by);
      cx.lineTo(bx + nx * depth, by + ny * depth);
      cx.lineTo(ax + nx * depth, ay + ny * depth);
      cx.closePath();
    }
    cx.fill();

    cx.fillStyle = "#c29a68"; cx.globalAlpha = alpha * .68;
    cx.beginPath();
    for (const [ax, ay, bx, by, nx, ny] of escarpments) {
      cx.moveTo(ax, ay); cx.lineTo(bx, by);
      cx.lineTo(bx + nx * depth * .38, by + ny * depth * .38);
      cx.lineTo(ax + nx * depth * .38, ay + ny * depth * .38);
      cx.closePath();
    }
    cx.fill();

    cx.fillStyle = "#30231f"; cx.globalAlpha = alpha * .72;
    cx.beginPath();
    for (const [ax, ay, bx, by, nx, ny] of escarpments) {
      cx.moveTo(ax + nx * depth * .56, ay + ny * depth * .56);
      cx.lineTo(bx + nx * depth * .56, by + ny * depth * .56);
      cx.lineTo(bx + nx * foot, by + ny * foot);
      cx.lineTo(ax + nx * foot, ay + ny * foot);
      cx.closePath();
    }
    cx.fill();

    // The waterline anchors the foot; a second dark stroke just under the
    // crest makes the top lip read as a ledge instead of a painted border.
    cx.strokeStyle = "#09191f"; cx.lineWidth = Math.max(.9, 2.65 * scale);
    cx.globalAlpha = alpha * .92; cx.beginPath();
    for (const [ax, ay, bx, by, nx, ny] of escarpments) {
      cx.moveTo(ax + nx * foot, ay + ny * foot);
      cx.lineTo(bx + nx * foot, by + ny * foot);
    }
    cx.stroke();
    // An outlined pale crest is the shorthand that makes the mark legible as
    // a cliff rather than a generic brown shore. It stays on the land/water
    // seam, so it cannot be mistaken for an improvement inside either tile.
    cx.strokeStyle = "#211914"; cx.lineWidth = Math.max(.9, 4.15 * scale);
    cx.globalAlpha = alpha * .94; cx.beginPath();
    for (const [ax, ay, bx, by] of escarpments) {
      cx.moveTo(ax, ay); cx.lineTo(bx, by);
    }
    cx.stroke();
    cx.strokeStyle = "#f2d79c"; cx.lineWidth = Math.max(.7, 2.15 * scale);
    cx.globalAlpha = alpha; cx.beginPath();
    for (const [ax, ay, bx, by] of escarpments) {
      cx.moveTo(ax, ay); cx.lineTo(bx, by);
    }
    cx.stroke();

    // Broken horizontal shelves give the broader face a geological texture.
    // The gaps and unequal lengths keep a continuous run from becoming a
    // fence, but their contrast remains large enough to survive survey zoom.
    for (const [fraction, color, width, opacity] of [
      [.25, "#efd09a", 1.45, .82],
      [.53, "#3e2d25", 1.65, .94],
      [.79, "#b7855b", 1.25, .84],
    ]) {
      cx.strokeStyle = color; cx.lineWidth = Math.max(.42, width * scale);
      cx.globalAlpha = alpha * opacity; cx.beginPath();
      for (const [ax, ay, bx, by, nx, ny] of escarpments) {
        const dx = bx - ax, dy = by - ay;
        const along = dx * .035, down = dy * .035;
        cx.moveTo(ax + dx * .10 + along + nx * depth * fraction,
                  ay + dy * .10 + down + ny * depth * fraction);
        cx.lineTo(bx - dx * .10 + along + nx * depth * fraction,
                  by - dy * .10 + down + ny * depth * fraction);
      }
      cx.stroke();
    }

    // Three bold fractures give the symbol its vertical drop. They stay inside
    // the face, where they clarify a cliff without becoming another shoreline
    // or leaking into the neighboring water tile.
    cx.strokeStyle = "#2d211b"; cx.lineWidth = Math.max(.5, 1.25 * scale);
    cx.globalAlpha = alpha * .90; cx.beginPath();
    for (const [ax, ay, bx, by, nx, ny] of escarpments) {
      const dx = bx - ax, dy = by - ay;
      for (const [fraction, bend] of [[.19, -.34], [.50, .24], [.81, -.27]]) {
        const px = ax + dx * fraction, py = ay + dy * fraction;
        const midX = px + nx * depth * .46 + dx * bend * scale / 6;
        const midY = py + ny * depth * .46 + dy * bend * scale / 6;
        cx.moveTo(px + nx * depth * .10, py + ny * depth * .10);
        cx.lineTo(midX, midY);
        cx.lineTo(px + nx * depth * .82 + dx * bend * scale / 4,
                  py + ny * depth * .82 + dy * bend * scale / 4);
        cx.moveTo(midX, midY);
        cx.lineTo(midX + nx * depth * .16 - dy * bend * scale / 8,
                  midY + ny * depth * .16 + dx * bend * scale / 8);
      }
    }
    cx.stroke();
  }
  cx.restore();
}
