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
  };
}

// A cell of the main view, as `planetCellGeometry` hands one back.
function solidCellGeometry(cell, camera, scale, centerX, centerY, behind) {
  const {facing, bare, out} = solidView(camera);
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
  const center = planetProject(cell.at, bare, scale, centerX, centerY);
  center.z = toward;
  const points = cell.flat.map((p, i) => {
    const hidden = cell.fold && facing[cell.faces[i]] <= 0;
    const point = planetProject(hidden ? cell.fold[i] : p, bare, scale, centerX, centerY);
    point.z = toward;
    return point;
  });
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
