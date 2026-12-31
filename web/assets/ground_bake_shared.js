"use strict";
// Shared pure ground-patch painters for the globe's cube-map ink layer.
//
// Loaded on both the main thread (`<script src="/assets/ground_bake_shared.js">`)
// and inside `web/assets/ground_bake_worker.js` (`importScripts(...)`).
// Every painter here takes an explicit 2D context `(ctx, entries, env)` and
// mutates no global canvas context (`cx`) or page globals (`state`, `TMAP`,
// `PLANET`, `cam`, `mapLens`, `falloutHeld`).
(function initCivvisGroundBake(root) {
  const S = 36;
  const SQ3 = Math.sqrt(3);
  const YS = 0.92;
  const PLANET_STRATEGIC_INRADIUS = S * SQ3 / 2 * Math.min(1, YS);
  const PLANET_STRATEGIC_DETAIL_SCALE = 0.30;
  const SKY_MARKERS = 58;
  const PLANET_LANE_TILE = 15.6;
  const TILE_OUT_OF_SIGHT = 0.52;
  const COASTLINE_INK = "#0b3049";
  const TERRITORY_TINT_SCALE = 0.5;
  const PLANET_GPU_MAP_SHEET = 512;
  const PLANET_GPU_MAP_INK_REACH = 0.25;
  const PLANET_GPU_MAP_CLIFF_REACH = 0.35;
  const PLANET_GPU_CLOSE_SLOT = 512;
  const PLANET_GPU_CLOSE_GUTTER = 4;
  const PLANET_GPU_CLOSE_PITCH = PLANET_GPU_CLOSE_SLOT - 2 * PLANET_GPU_CLOSE_GUTTER;
  const PLANET_MINI_LOOK_SIDE = 512;
  const PLANET_MINI_LOOK_MOST = 20000;
  const FALLOUT_CHAR = "#0a0f04";
  const FALLOUT_ACID = "#a4f000";
  const FALLOUT_RIM = "#c2ff1f";
  const FALLOUT_EDGE = "#f1ffa6";

  const PLANET_GPU_MARK_UNREAD = new Set([
    "appeal", "yields", "disaster_yields", "tourism",
    "adjacency", "district_yields", "owner_city", "owner_city_name", "continent",
    "coastal_lowland", "river", "river_edges", "cliff_edges", "road",
    "pos", "owner", "planned_district", "terrain", "fallout_until",
  ]);
  const PLANET_GPU_MARK_DISASTERS = new Set(["blizzard", "dust_storm", "tornado", "hurricane"]);
  const ARTIFACT_RESOURCES = new Set(["antiquity_site", "shipwreck"]);
  const DEFAULT_NATURAL_WONDERS = new Set([
    "great_barrier_reef", "crater_lake", "pantanal", "uluru", "yosemite",
    "dead_sea", "mount_everest", "pamukkale", "torres_del_paine",
    "eye_of_the_sahara", "zhangye_danxia", "ha_long_bay", "cliffs_of_dover",
    "giants_causeway", "galapagos_islands", "matterhorn", "kilimanjaro",
    "piopiotahi", "ik_kil", "gobustan", "ubsunur_hollow", "mato_tipila",
    "delicate_arch", "chocolate_hills", "vesuvius", "lake_retba",
    "bermuda_triangle", "eyjafjallajokull", "fountain_of_youth", "lysefjord",
    "paititi", "mount_roraima", "tsingy_de_bemaraha", "sahara_el_beyda",
  ]);
  const DISTRICT_FAMILY = Object.freeze({
    campus: "campus", seowon: "campus", observatory: "campus",
    holy_site: "faith", lavra: "faith",
    encampment: "war", ikanda: "war", thanh: "war",
    commercial_hub: "trade", suguba: "trade",
    harbor: "harbor", royal_navy_dockyard: "harbor", cothon: "harbor",
    theater_square: "culture", acropolis: "culture",
    industrial_zone: "industry", hansa: "industry", oppidum: "industry",
    entertainment_complex: "fun", street_carnival: "fun", hippodrome: "fun",
    copacabana: "fun", water_park: "fun",
    aqueduct: "water", bath: "water", canal: "water", dam: "water",
    neighborhood: "homes", mbanza: "homes",
    aerodrome: "air", spaceport: "air",
    government_plaza: "civic", diplomatic_quarter: "civic",
    preserve: "preserve", city_center: "civic",
  });
  const MARK_FIELDS_CACHE = new WeakMap();
  const MARK_OWN_CACHE = new WeakMap();

  const MAP_CIV_HIERARCHY = Object.freeze({
    flatWashMajorStrategic: 0.15,
    flatWashCityState: 0.025,
    planetWashMajorStrategic: 0.32,
    planetWashCityState: 0.035,
    frontierCityState: 1,
    frontierCityStateScale: 1,
    empireFrontierCityState: 1,
    cityStateMarker: 0.64,
    empireCityStateMarker: 0.28,
    minimapMajor: 0.76,
    minimapCityState: 0.18,
  });

  const DEFAULT_VOLCANO_FEATURES = new Set([
    "volcano", "vesuvius", "kilimanjaro", "eyjafjallajokull",
  ]);

  function key(pos) {
    return pos[0] + "," + pos[1];
  }

  function hash2(q, r) {
    let h = (Math.imul(q, 374761393) + Math.imul(r, 668265263)) | 0;
    h = Math.imul(h ^ (h >>> 13), 1274126177);
    return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
  }

  function isWater(tile) {
    return tile.terrain === "coast" || tile.terrain === "ocean" || tile.terrain === "lake";
  }

  function isVolcano(feature, extraVolcanoes) {
    if (!feature) return false;
    if (DEFAULT_VOLCANO_FEATURES.has(feature)) return true;
    return Boolean(extraVolcanoes && extraVolcanoes.has(feature));
  }

  function hasRoad(tile) {
    return !!tile && tile.road > 0;
  }

  function isCoastalCliffEdge(tile, neighbor) {
    return !!neighbor && isWater(tile) !== isWater(neighbor);
  }

  function isLandCliffEdge(tile, side) {
    return !isWater(tile) && !!(tile && tile.cliff_edges && tile.cliff_edges[side]);
  }

  function falloutStrength(tile, turn, falloutHeld) {
    const remaining = (tile.fallout_until || 0) - (turn || 0);
    if (remaining <= 0 || (falloutHeld && falloutHeld.size && falloutHeld.has(key(tile.pos))))
      return 0;
    return Math.min(1, remaining / 10);
  }

  function falloutPresence(strength) {
    return 0.5 + 0.5 * strength;
  }

  function falloutGlowAt(pos, x, y, inradius) {
    const a = hash2(pos[0] * 53 + 7, pos[1] * 59 + 3);
    const b = hash2(pos[0] * 61 + 1, pos[1] * 67 + 9);
    return [
      x + (a - 0.5) * 0.5 * inradius,
      y + (b - 0.5) * 0.5 * inradius,
      inradius * (0.8 + 0.35 * hash2(pos[0] * 71, pos[1] * 73)),
    ];
  }

  function createFalloutGlow(makeCanvas) {
    const sprite = makeCanvas
      ? makeCanvas(64, 64)
      : (typeof OffscreenCanvas === "function"
          ? new OffscreenCanvas(64, 64)
          : (typeof document !== "undefined" ? Object.assign(document.createElement("canvas"), {width: 64, height: 64}) : null));
    if (!sprite) return null;
    const ink = sprite.getContext("2d");
    const light = ink.createRadialGradient(32, 32, 0, 32, 32, 32);
    light.addColorStop(0, "rgba(250,255,170,.98)");
    light.addColorStop(0.28, "rgba(214,255,40,.7)");
    light.addColorStop(0.68, "rgba(150,240,10,.26)");
    light.addColorStop(1, "rgba(120,220,0,0)");
    ink.fillStyle = light;
    ink.fillRect(0, 0, 64, 64);
    return sprite;
  }

  function strokeFalloutRim(ctx, width) {
    const alpha = ctx.globalAlpha;
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    ctx.strokeStyle = FALLOUT_RIM;
    ctx.globalAlpha = alpha * 0.34;
    ctx.lineWidth = Math.max(2.4, width * 0.34);
    ctx.stroke();
    ctx.strokeStyle = FALLOUT_EDGE;
    ctx.globalAlpha = alpha * 0.95;
    ctx.lineWidth = Math.max(1, width * 0.085);
    ctx.stroke();
    ctx.globalAlpha = alpha;
  }

  function roadProminence(scale) {
    const progress = Math.max(0, Math.min(1, (scale - 0.25) / 0.65));
    const eased = progress * progress * (3 - 2 * progress);
    return 0.16 + 0.84 * eased;
  }

  function planetPath(ctx, points) {
    ctx.beginPath();
    for (let index = 0; index < points.length; index++) {
      const point = points[index];
      if (index) ctx.lineTo(point.x, point.y);
      else ctx.moveTo(point.x, point.y);
    }
    ctx.closePath();
  }

  function appendPlanetPaintPath(ctx, cell, bleed, open) {
    const pad = bleed === undefined ? 0.8 : bleed;
    const {points, center} = cell;
    for (let index = 0; index < points.length; index++) {
      const point = points[index];
      const dx = point.x - center.x;
      const dy = point.y - center.y;
      const distance = Math.hypot(dx, dy) || 1;
      const x = point.x + dx / distance * pad;
      const y = point.y + dy / distance * pad;
      if (index) ctx.lineTo(x, y);
      else ctx.moveTo(x, y);
    }
    if (!open) ctx.closePath();
  }

  function planetCellInradius(cell) {
    if (cell.inradius !== undefined) return cell.inradius;
    if (typeof cell._calc === "function") return cell.inradius = cell._calc();
    const {points, center} = cell;
    let least = Infinity;
    for (let index = 0; index < points.length; index++) {
      const a = points[index], b = points[(index + 1) % points.length];
      const ex = b.x - a.x, ey = b.y - a.y;
      const length = ex * ex + ey * ey;
      if (length < 1e-12) continue;
      const across = (a.x - center.x) * ey - (a.y - center.y) * ex;
      least = Math.min(least, across * across / length);
    }
    const inradius = Math.sqrt(least);
    return cell.inradius = Number.isFinite(inradius) ? inradius : 0;
  }

  function planetStrategicScale(entry) {
    return planetCellInradius(entry) / PLANET_STRATEGIC_INRADIUS;
  }

  function planetStrategicWeight(entry) {
    return Math.max(0.125, Math.round(planetStrategicScale(entry) * 8) / 8);
  }

  function planetStrategicAlpha(entry, visible, spectator) {
    return spectator || (visible && visible.has(key(entry.tile.pos))) ? 1 : TILE_OUT_OF_SIGHT;
  }

  function planetStrategicGroup(groups, entry) {
    const weight = planetStrategicWeight(entry);
    const alpha = planetStrategicAlpha(entry, groups.visible, groups.spectator);
    const groupKey = `${weight}:${alpha}`;
    let group = groups.byWeight.get(groupKey);
    if (!group) {
      group = {weight, alpha, segments: []};
      groups.byWeight.set(groupKey, group);
    }
    return group;
  }

  function planetGroupsInOrder(groups) {
    return [...groups.byWeight.values()].sort((a, b) => a.weight - b.weight || a.alpha - b.alpha);
  }

  function withPlanetStrategicCell(ctx, entry, env, paint) {
    if (planetCellInradius(entry) < 2) return false;
    if (env.cutout) return withPlanetCutOutCell(ctx, entry, env, paint);
    ctx.save();
    planetPath(ctx, entry.points);
    ctx.clip();
    paintPlanetStrategicCell(ctx, entry, env, paint);
    ctx.restore();
    return true;
  }

  function paintPlanetStrategicCell(ctx, entry, env, paint) {
    const scale = planetStrategicScale(entry);
    ctx.globalAlpha *= planetStrategicAlpha(entry, env.visible, env.spectator);
    ctx.translate(entry.center.x, entry.center.y);
    ctx.scale(scale, scale);
    paint(ctx);
  }

  // Chrome smooths the edge of a clip on a page's canvas, and not on an
  // `OffscreenCanvas` (2026-12-24). It does smooth the edge of a fill on both: there
  // the cell is painted on a canvas of its own, `env.cutout`, and cut by a fill.
  function clipsHaveHardEdges(canvas) {
    const ctx = canvas.getContext("2d", {willReadFrequently: true});
    ctx.save();
    ctx.beginPath();
    ctx.moveTo(0, 0);
    ctx.lineTo(8, 3);
    ctx.lineTo(3, 8);
    ctx.closePath();
    ctx.clip();
    ctx.fillRect(0, 0, 8, 8);
    ctx.restore();
    const {data} = ctx.getImageData(0, 0, 8, 8);
    for (let i = 3; i < data.length; i += 4) if (data[i] && data[i] < 255) return false;
    return true;
  }

  function withPlanetCutOutCell(sheet, entry, env, paint) {
    const {a, d, e, f} = sheet.getTransform(), {cutout} = env;
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (const {x, y} of entry.points) {
      x0 = Math.min(x0, x); x1 = Math.max(x1, x);
      y0 = Math.min(y0, y); y1 = Math.max(y1, y);
    }
    x0 = Math.floor(x0 * a + e); y0 = Math.floor(y0 * d + f);
    const wide = Math.ceil(x1 * a + e) - x0, tall = Math.ceil(y1 * d + f) - y0;
    if (cutout.width < wide) cutout.width = wide;
    if (cutout.height < tall) cutout.height = tall;
    const ctx = cutout.getContext("2d", {willReadFrequently: true});
    ctx.clearRect(0, 0, cutout.width, cutout.height);
    ctx.save();
    ctx.setTransform(a, 0, 0, d, e - x0, f - y0);
    ctx.save();
    paintPlanetStrategicCell(ctx, entry, env, paint);
    ctx.restore();
    ctx.globalCompositeOperation = "destination-in";
    ctx.fillStyle = "#000";
    planetPath(ctx, entry.points);
    ctx.fill();
    ctx.restore();
    sheet.save();
    sheet.setTransform(1, 0, 0, 1, 0, 0);
    sheet.drawImage(cutout, 0, 0, wide, tall, x0, y0, wide, tall);
    sheet.restore();
    return true;
  }

  function iceSheetGeometry(corners, centre, linked, share, q, r, detail) {
    const n = corners.length;
    const mix = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    const rnd = (side, salt) =>
      hash2(q * 53 + side * 7 + salt * 131, r * 59 + side * 13 + salt * 17);
    const turn = [];
    for (let side = 0; side < n; side++) {
      const before = (side + n - 1) % n;
      if (linked[before] && linked[side]) turn.push(corners[side]);
      else if (!linked[before] && !linked[side])
        turn.push(mix(corners[side], centre, 0.13 + 0.11 * rnd(side, 1)));
      else
        turn.push(mix(corners[side], corners[linked[before] ? before : (side + 1) % n],
                      0.10 + 0.22 * share[side]));
    }
    const sheet = [], fronts = [], floes = [], cracks = [];
    for (let side = 0; side < n; side++) {
      const next = (side + 1) % n;
      sheet.push(turn[side]);
      if (linked[side]) continue;
      const a = corners[side], b = corners[next];
      let depth = 0.07, ragged = 0.11;
      if (detail && rnd(side, 2) < 0.42) {
        const mid = mix(a, b, 0.5);
        const ex = b[0] - a[0], ey = b[1] - a[1];
        const ix = centre[0] - mid[0], iy = centre[1] - mid[1];
        const inset = 0.17 + 0.03 * rnd(side, 8);
        const along = 0.13 + 0.05 * rnd(side, 9), across = 0.09 + 0.03 * rnd(side, 10);
        const base = mix(a, b, 0.42 + 0.16 * rnd(side, 7));
        const fx = base[0] + ix * inset, fy = base[1] + iy * inset;
        const spin = rnd(side, 11) * 6.283;
        const floe = [];
        for (let i = 0; i < 5; i++) {
          const angle = spin + i * 1.2566 + (rnd(side, 12 + i) - 0.5) * 0.5;
          const reach = 0.78 + 0.3 * rnd(side, 17 + i);
          const u = along * Math.cos(angle) * reach, v = across * Math.sin(angle) * reach;
          floe.push([fx + ex * u + ix * v, fy + ey * u + iy * v]);
        }
        floes.push(floe);
        depth = inset + across + 0.06;
        ragged = 0.05;
      }
      const front = [turn[side]];
      for (const [t, salt] of [[0.36, 3], [0.68, 4]]) {
        const point = mix(mix(a, b, t + (rnd(side, salt) - 0.5) * 0.14), centre,
                          depth + ragged * rnd(side, salt + 2));
        sheet.push(point);
        front.push(point);
      }
      front.push(turn[next]);
      fronts.push(front);
    }
    if (detail) {
      if (rnd(0, 30) < 0.55) {
        const from = Math.floor(rnd(0, 31) * n);
        cracks.push([
          mix(centre, corners[from], 0.2 + 0.25 * rnd(0, 32)),
          mix(centre, corners[(from + 1 + Math.floor(rnd(0, 33) * 2)) % n], 0.03 + 0.1 * rnd(0, 34)),
          mix(centre, corners[(from + Math.ceil(n / 2)) % n], 0.2 + 0.25 * rnd(0, 35)),
        ]);
      }
    }
    return {sheet, fronts, floes, cracks};
  }

  function paintIceSheets(ctx, sheets) {
    if (!sheets.length) return;
    const groups = new Map();
    for (const sheet of sheets) {
      const groupKey = `${sheet.unit}:${sheet.alpha}`;
      let group = groups.get(groupKey);
      if (!group) groups.set(groupKey, group = {unit: sheet.unit, alpha: sheet.alpha, shapes: []});
      group.shapes.push(sheet.shape);
    }
    const trace = (points, close) => {
      ctx.moveTo(points[0][0], points[0][1]);
      for (let i = 1; i < points.length; i++) ctx.lineTo(points[i][0], points[i][1]);
      if (close) ctx.lineTo(points[0][0], points[0][1]);
    };
    ctx.save();
    ctx.lineJoin = "round";
    ctx.lineCap = "round";
    const presence = ctx.globalAlpha;
    ctx.strokeStyle = "#a9d7e6";
    for (const {unit, alpha, shapes} of groups.values()) {
      if (unit < 6) continue;
      ctx.globalAlpha = presence * alpha * 0.42;
      ctx.lineWidth = unit * 0.2;
      ctx.beginPath();
      for (const shape of shapes) {
        for (const front of shape.fronts) trace(front, false);
        for (const floe of shape.floes) trace(floe, true);
      }
      ctx.stroke();
    }
    for (const {unit, alpha, shapes} of groups.values()) {
      ctx.globalAlpha = presence * alpha;
      ctx.beginPath();
      for (const shape of shapes) trace(shape.sheet, true);
      ctx.fillStyle = "#e2f0f4";
      ctx.fill();
      if (!unit) continue;
      ctx.strokeStyle = "#e2f0f4";
      ctx.lineWidth = 0.9;
      ctx.stroke();
      if (unit < 6) continue;
      ctx.beginPath();
      for (const shape of shapes) for (const crack of shape.cracks) trace(crack, false);
      ctx.strokeStyle = "#cbe1e9";
      ctx.lineWidth = Math.max(0.6, unit * 0.03);
      ctx.stroke();
      ctx.beginPath();
      for (const shape of shapes) for (const front of shape.fronts) trace(front, false);
      ctx.strokeStyle = "#7db3c5";
      ctx.lineWidth = Math.max(0.8, unit * 0.05);
      ctx.stroke();
      ctx.beginPath();
      for (const shape of shapes) for (const floe of shape.floes) trace(floe, true);
      ctx.fillStyle = "#edf6f9";
      ctx.fill();
      ctx.lineWidth = Math.max(0.7, unit * 0.04);
      ctx.stroke();
    }
    ctx.restore();
  }

  function getTile(env, tileKey) {
    return env.getTile ? env.getTile(tileKey) : env.tmap.get(tileKey);
  }

  function drawPlanetStrategicVolcanicSoil(ctx, entries, env) {
    const {volcanoFeatures} = env;
    for (const entry of entries) {
      const {tile, cell, points, center} = entry;
      if (tile.feature !== "volcanic_soil" || points.length < 3) continue;
      let sourceSide = -1;
      for (let side = 0; side < points.length; side++) {
        const neighbor = getTile(env, cell.nbrs[side]);
        if (isVolcano(neighbor?.feature, volcanoFeatures)) { sourceSide = side; break; }
      }
      if (sourceSide < 0)
        sourceSide = Math.floor(hash2(tile.pos[0] * 29 + 7, tile.pos[1] * 31 + 11) * points.length);
      const a = points[sourceSide], b = points[(sourceSide + 1) % points.length];
      const sourceX = (a.x + b.x) / 2 - center.x;
      const sourceY = (a.y + b.y) / 2 - center.y;
      withPlanetStrategicCell(ctx, entry, env, ctx => {
        ctx.rotate(Math.atan2(sourceY, sourceX));
        ctx.lineJoin = "round";
        ctx.lineCap = "round";
        ctx.fillStyle = "#2d2926";
        ctx.beginPath();
        ctx.moveTo(S + 2, -S);
        ctx.bezierCurveTo(24, -18, 17, -13, 11, -11);
        ctx.bezierCurveTo(6, -9, 2, -5, 0, 0);
        ctx.bezierCurveTo(3, 5, 7, 9, 12, 10.5);
        ctx.bezierCurveTo(18, 13, 25, 18, S + 2, S);
        ctx.closePath();
        ctx.fill();
        ctx.fillStyle = "#5b3b2d";
        for (const [dx, dy, radius] of [[4, -4, 3], [8, 7, 2.5], [14, -10, 2]]) {
          ctx.beginPath();
          ctx.arc(dx, dy, radius, 0, 7);
          ctx.fill();
        }
        ctx.strokeStyle = "#845039";
        ctx.lineWidth = 1.35;
        ctx.beginPath();
        ctx.moveTo(29, 0);
        ctx.bezierCurveTo(20, -1, 10, 2, 1, 0);
        ctx.moveTo(14, 1);
        ctx.lineTo(8, 6);
        ctx.lineTo(2, 5);
        ctx.moveTo(19, -2);
        ctx.lineTo(12, -7);
        ctx.lineTo(5, -6);
        ctx.stroke();
      });
    }
  }

  function drawPlanetIceSheets(ctx, entries, env) {
    const {visible, spectator} = env;
    const sheets = [];
    for (const entry of entries) {
      const {tile, cell, points, center} = entry;
      if (tile.feature !== "ice" || points.length < 3) continue;
      const inradius = planetCellInradius(entry);
      const corners = points.map(point => [point.x, point.y]);
      const alpha = planetStrategicAlpha(entry, visible, spectator);
      if (inradius < 1.5) {
        sheets.push({shape: {sheet: corners}, unit: 0, alpha});
        continue;
      }
      const linked = [], share = [];
      for (let side = 0; side < points.length; side++) {
        const neighbor = getTile(env, cell.nbrs[side]);
        linked.push(!neighbor || neighbor.feature === "ice");
        const id = cell.ids ? cell.ids[side] : side;
        share.push(hash2(id * 41 + 3, id * 47 + 11));
      }
      sheets.push({
        shape: iceSheetGeometry(corners, [center.x, center.y],
                                linked, share, tile.pos[0], tile.pos[1], inradius >= 6),
        unit: Math.max(1, Math.round(inradius / 3)) * 3,
        alpha,
      });
    }
    paintIceSheets(ctx, sheets);
  }

  function drawPlanetGroundWash(ctx, entries, env, empire) {
    const hierarchy = env.hierarchy || MAP_CIV_HIERARCHY;
    const tintScale = env.territoryTintScale !== undefined ? env.territoryTintScale : TERRITORY_TINT_SCALE;
    const byOwner = new Map();
    for (const cell of entries) {
      const owner = cell.tile.owner;
      if (owner === null || owner === undefined) continue;
      let list = byOwner.get(owner);
      if (!list) byOwner.set(owner, list = []);
      list.push(cell);
    }
    for (const [owner, list] of byOwner) {
      const cs = env.isCityState(owner);
      ctx.globalAlpha = tintScale * (empire
        ? (cs ? 0.055 : 0.45)
        : cs ? hierarchy.planetWashCityState : hierarchy.planetWashMajorStrategic);
      ctx.fillStyle = env.getPlayerColor(owner);
      ctx.beginPath();
      for (const cell of list) appendPlanetPaintPath(ctx, cell, 0.22, true);
      ctx.fill();
    }
    ctx.globalAlpha = 1;
  }

  function drawPlanetSurveyGrid(ctx, entries, scale, widthScale) {
    if (!entries.length) return;
    ctx.strokeStyle = "rgba(214,235,231,.144)";
    const width = Math.max(0.3, Math.min(1, scale * 0.75));
    const seen = new Set();
    const buckets = widthScale ? new Map() : null;
    if (!buckets) {
      ctx.lineWidth = width;
      ctx.beginPath();
    }
    for (const entry of entries) {
      const pts = entry.points, n = pts.length;
      const ids = entry.cell && entry.cell.ids;
      const useIds = ids && ids.length === n;
      let segs = null;
      if (buckets) {
        const w = Math.round(width * widthScale(entry) * 16) / 16;
        segs = buckets.get(w);
        if (!segs) buckets.set(w, segs = []);
      }
      for (let i = 0; i < n; i++) {
        const j = i + 1 < n ? i + 1 : 0;
        if (useIds) {
          const a = ids[i], b = ids[j];
          const edge = a < b ? a * 1048576 + b : b * 1048576 + a;
          if (seen.has(edge)) continue;
          seen.add(edge);
        }
        const p = pts[i], q = pts[j];
        if (segs) segs.push(p.x, p.y, q.x, q.y);
        else { ctx.moveTo(p.x, p.y); ctx.lineTo(q.x, q.y); }
      }
    }
    if (!buckets) { ctx.stroke(); return; }
    for (const [w, segs] of buckets) {
      ctx.lineWidth = w;
      ctx.beginPath();
      for (let i = 0; i < segs.length; i += 4) {
        ctx.moveTo(segs[i], segs[i + 1]);
        ctx.lineTo(segs[i + 2], segs[i + 3]);
      }
      ctx.stroke();
    }
  }

  function drawPlanetStrategicRoads(ctx, entries, env) {
    const prominence = env.roadProminence !== undefined
      ? env.roadProminence
      : roadProminence(env.camScale !== undefined ? env.camScale : env.scale);
    const groups = {byWeight: new Map(), visible: env.visible, spectator: env.spectator};
    for (const entry of entries) {
      const {tile, cell, points, center} = entry;
      if (!hasRoad(tile) || planetCellInradius(entry) < 3) continue;
      let linked = false;
      for (let side = 0; side < points.length; side++) {
        if (!hasRoad(getTile(env, cell.nbrs[side]))) continue;
        const a = points[side], b = points[(side + 1) % points.length];
        planetStrategicGroup(groups, entry).segments.push([
          center.x, center.y, (a.x + b.x) / 2, (a.y + b.y) / 2,
        ]);
        linked = true;
      }
      if (!linked) {
        planetStrategicGroup(groups, entry).segments.push([
          center.x, center.y, center.x, center.y,
        ]);
      }
    }
    if (!groups.byWeight.size) return;
    ctx.save();
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    for (const [width, color, alpha] of [[5.6, "#2b2015", 0.4], [3.0, "#c0a67e", 0.85]]) {
      for (const group of planetGroupsInOrder(groups)) {
        ctx.strokeStyle = color;
        ctx.lineWidth = width * group.weight;
        ctx.globalAlpha = alpha * group.alpha * prominence;
        ctx.beginPath();
        for (const [ax, ay, bx, by] of group.segments) {
          ctx.moveTo(ax, ay);
          ctx.lineTo(bx, by);
        }
        ctx.stroke();
      }
    }
    ctx.restore();
  }

  function drawPlanetCoastlines(ctx, entries, env) {
    const {visible, spectator} = env;
    const ink = env.coastlineInk || COASTLINE_INK;
    const done = new Set(), groups = new Map();
    for (const entry of entries) {
      const {tile, cell, points} = entry;
      if (!cell || isWater(tile)) continue;
      const inradius = planetCellInradius(entry);
      if (!(inradius > PLANET_LANE_TILE / 8)) continue;
      const weight = Math.min(1, Math.round(4 * inradius / PLANET_LANE_TILE) / 4);
      const alpha = planetStrategicAlpha(entry, visible, spectator);
      const groupKey = `${weight}:${alpha}`;
      let group = groups.get(groupKey);
      if (!group) { group = {weight, alpha, segments: []}; groups.set(groupKey, group); }
      for (let side = 0; side < points.length; side++) {
        const across = getTile(env, cell.nbrs[side]);
        if (!across || !isWater(across) || isLandCliffEdge(tile, side)) continue;
        const first = cell.ids[side], second = cell.ids[(side + 1) % cell.ids.length];
        const edgeKey = first < second ? first * 1048576 + second : second * 1048576 + first;
        if (done.has(edgeKey)) continue;
        done.add(edgeKey);
        const a = points[side], b = points[(side + 1) % points.length];
        group.segments.push(a.x, a.y, b.x, b.y);
      }
    }
    if (!groups.size) return;
    ctx.save();
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    for (const group of groups.values()) {
      ctx.strokeStyle = ink;
      ctx.lineWidth = Math.max(0.45, 1.35 * group.weight);
      ctx.globalAlpha = 0.92 * group.alpha;
      ctx.beginPath();
      const segs = group.segments;
      for (let i = 0; i < segs.length; i += 4) {
        ctx.moveTo(segs[i], segs[i + 1]);
        ctx.lineTo(segs[i + 2], segs[i + 3]);
      }
      ctx.stroke();
    }
    ctx.restore();
  }

  function planetFrontierLanes(entries, env) {
    const lanes = new Map();
    for (const entry of entries) {
      const {tile, cell, points, center} = entry;
      const owner = tile.owner;
      if (owner === null || owner === undefined || !cell) continue;
      const sides = points.length;
      const inradius = planetCellInradius(entry);
      if (!(inradius > PLANET_LANE_TILE / 8)) continue;
      const weight = Math.min(1, Math.round(4 * inradius / PLANET_LANE_TILE) / 4);
      for (let i = 0; i < sides; i++) {
        const across = getTile(env, cell.nbrs[i]);
        if (across && across.owner === owner) continue;
        const a = points[i], b = points[(i + 1) % sides];
        let ex = b.x - a.x, ey = b.y - a.y;
        const len = Math.hypot(ex, ey);
        if (len < 1e-6) continue;
        ex /= len;
        ey /= len;
        let nx = -ey, ny = ex;
        if (nx * (center.x - a.x) + ny * (center.y - a.y) < 0) { nx = -nx; ny = -ny; }
        let lane = lanes.get(owner);
        if (!lane) { lane = {corners: new Map(), weights: new Map()}; lanes.set(owner, lane); }
        const edge = {
          ax: a.x, ay: a.y, bx: b.x, by: b.y, ex, ey, nx, ny, len, weight,
          ia: cell.ids[i], ib: cell.ids[(i + 1) % sides],
        };
        const sameWeight = lane.weights.get(weight);
        if (sameWeight) sameWeight.push(edge);
        else lane.weights.set(weight, [edge]);
        for (const id of [edge.ia, edge.ib]) {
          const meeting = lane.corners.get(id);
          if (meeting) meeting.push(edge);
          else lane.corners.set(id, [edge]);
        }
      }
    }
    return lanes;
  }

  function planetLaneEnd(lane, edge, cornerId, px, py, off) {
    const d = off * edge.weight;
    const meeting = lane.corners.get(cornerId);
    const other = meeting && meeting.length === 2
      ? (meeting[0] === edge ? meeting[1] : meeting[0]) : null;
    if (other) {
      const turn = edge.ex * other.ey - edge.ey * other.ex;
      if (Math.abs(turn) > 0.12) {
        const d2 = off * other.weight;
        const p1x = edge.ax + edge.nx * d, p1y = edge.ay + edge.ny * d;
        const p2x = other.ax + other.nx * d2, p2y = other.ay + other.ny * d2;
        const t = ((p2x - p1x) * other.ey - (p2y - p1y) * other.ex) / turn;
        if (Math.abs(t) < 2 * edge.len + 8) return [p1x + edge.ex * t, p1y + edge.ey * t];
      }
    }
    return [px + edge.nx * d, py + edge.ny * d];
  }

  function planetFrontierRuns(lane, edges) {
    const left = new Set(edges), runs = [];
    const meets = (edge, corner) => {
      const meeting = lane.corners.get(corner);
      if (!meeting || meeting.length !== 2) return null;
      const other = meeting[0] === edge ? meeting[1] : meeting[0];
      return left.delete(other) ? other : null;
    };
    for (const edge of edges) {
      if (!left.delete(edge)) continue;
      const ahead = [[edge, false]], behind = [];
      for (let at = edge, corner = edge.ib; (at = meets(at, corner));) {
        const back = at.ib === corner;
        ahead.push([at, back]);
        corner = back ? at.ia : at.ib;
      }
      for (let at = edge, corner = edge.ia; (at = meets(at, corner));) {
        const back = at.ia === corner;
        behind.push([at, back]);
        corner = back ? at.ib : at.ia;
      }
      runs.push(behind.length ? [...behind.reverse(), ...ahead] : ahead);
    }
    return runs;
  }

  function drawPlanetFrontiers(ctx, entries, env, baked) {
    const lanes = planetFrontierLanes(entries, env);
    if (!lanes.size) return;
    const hierarchy = env.hierarchy || MAP_CIV_HIERARCHY;
    const empire = Boolean(env.empireLens);
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    const ordered = baked ? [...lanes].sort(([a], [b]) => a - b) : lanes;
    for (const [owner, lane] of ordered) {
      const [dark, light] = env.getJerseyLanes(owner);
      const cityState = env.isCityState(owner);
      const presence = cityState
        ? (empire ? hierarchy.empireFrontierCityState : hierarchy.frontierCityState)
        : 1;
      const hierarchyScale = cityState ? hierarchy.frontierCityStateScale : 1;
      const passes = empire
        ? [[10.2, 0.86, "#070b0d", 1.5], [4.1, 1, dark, 1.5], [4.1, 1, light, 5.3]]
        : [[7.6, 0.78, "#090d12", 1.5], [2.8, 1, dark, 1.5], [2.8, 1, light, 4.2]];
      const weights = [...lane.weights].map(([weight, edges]) => [weight, planetFrontierRuns(lane, edges)]);
      for (const [w, alpha, color, off] of passes) {
        ctx.strokeStyle = color;
        ctx.globalAlpha = alpha * presence;
        for (const [weight, runs] of weights) {
          ctx.lineWidth = w * weight * hierarchyScale;
          ctx.beginPath();
          for (const run of runs) {
            let x = NaN, y = NaN;
            for (const [edge, back] of run) {
              const a = planetLaneEnd(lane, edge, edge.ia, edge.ax, edge.ay, off * hierarchyScale);
              const b = planetLaneEnd(lane, edge, edge.ib, edge.bx, edge.by, off * hierarchyScale);
              const [from, to] = back ? [b, a] : [a, b];
              if (!(Math.abs(from[0] - x) + Math.abs(from[1] - y) < 0.05))
                ctx.moveTo(from[0], from[1]);
              [x, y] = to;
              ctx.lineTo(x, y);
            }
          }
          ctx.stroke();
        }
      }
    }
    ctx.globalAlpha = 1;
    ctx.lineCap = "butt";
    ctx.lineJoin = "miter";
  }

  function drawCliffEscarpments(ctx, groups) {
    ctx.save();
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    for (const group of groups) {
      const escarpments = group.cliffs;
      if (!escarpments || !escarpments.length) continue;
      const scale = group.weight || 1;
      const alpha = group.alpha !== undefined ? group.alpha : 1;
      const depth = 14.5 * scale;
      const foot = depth * 1.18;

      ctx.fillStyle = "#10242b";
      ctx.globalAlpha = alpha * 0.88;
      ctx.beginPath();
      for (const [ax, ay, bx, by, nx, ny] of escarpments) {
        ctx.moveTo(ax, ay); ctx.lineTo(bx, by);
        ctx.lineTo(bx + nx * foot, by + ny * foot);
        ctx.lineTo(ax + nx * foot, ay + ny * foot);
      }
      ctx.fill();

      ctx.fillStyle = "#68503d";
      ctx.globalAlpha = alpha * 0.98;
      ctx.beginPath();
      for (const [ax, ay, bx, by, nx, ny] of escarpments) {
        ctx.moveTo(ax, ay); ctx.lineTo(bx, by);
        ctx.lineTo(bx + nx * depth, by + ny * depth);
        ctx.lineTo(ax + nx * depth, ay + ny * depth);
      }
      ctx.fill();

      ctx.fillStyle = "#c29a68";
      ctx.globalAlpha = alpha * 0.68;
      ctx.beginPath();
      for (const [ax, ay, bx, by, nx, ny] of escarpments) {
        ctx.moveTo(ax, ay); ctx.lineTo(bx, by);
        ctx.lineTo(bx + nx * depth * 0.38, by + ny * depth * 0.38);
        ctx.lineTo(ax + nx * depth * 0.38, ay + ny * depth * 0.38);
      }
      ctx.fill();

      ctx.fillStyle = "#30231f";
      ctx.globalAlpha = alpha * 0.72;
      ctx.beginPath();
      for (const [ax, ay, bx, by, nx, ny] of escarpments) {
        ctx.moveTo(ax + nx * depth * 0.56, ay + ny * depth * 0.56);
        ctx.lineTo(bx + nx * depth * 0.56, by + ny * depth * 0.56);
        ctx.lineTo(bx + nx * foot, by + ny * foot);
        ctx.lineTo(ax + nx * foot, ay + ny * foot);
      }
      ctx.fill();

      ctx.strokeStyle = "#09191f";
      ctx.lineWidth = Math.max(0.9, 2.65 * scale);
      ctx.globalAlpha = alpha * 0.92;
      ctx.beginPath();
      for (const [ax, ay, bx, by, nx, ny] of escarpments) {
        ctx.moveTo(ax + nx * foot, ay + ny * foot);
        ctx.lineTo(bx + nx * foot, by + ny * foot);
      }
      ctx.stroke();

      ctx.strokeStyle = "#211914";
      ctx.lineWidth = Math.max(0.9, 4.15 * scale);
      ctx.globalAlpha = alpha * 0.94;
      ctx.beginPath();
      for (const [ax, ay, bx, by] of escarpments) {
        ctx.moveTo(ax, ay);
        ctx.lineTo(bx, by);
      }
      ctx.stroke();

      ctx.strokeStyle = "#f2d79c";
      ctx.lineWidth = Math.max(0.7, 2.15 * scale);
      ctx.globalAlpha = alpha;
      ctx.beginPath();
      for (const [ax, ay, bx, by] of escarpments) {
        ctx.moveTo(ax, ay);
        ctx.lineTo(bx, by);
      }
      ctx.stroke();

      for (const [fraction, color, width, opacity] of [
        [0.25, "#efd09a", 1.45, 0.82],
        [0.53, "#3e2d25", 1.65, 0.94],
        [0.79, "#b7855b", 1.25, 0.84],
      ]) {
        ctx.strokeStyle = color;
        ctx.lineWidth = Math.max(0.42, width * scale);
        ctx.globalAlpha = alpha * opacity;
        ctx.beginPath();
        for (const [ax, ay, bx, by, nx, ny] of escarpments) {
          const dx = bx - ax, dy = by - ay;
          const along = dx * 0.035, down = dy * 0.035;
          ctx.moveTo(ax + dx * 0.10 + along + nx * depth * fraction,
                     ay + dy * 0.10 + down + ny * depth * fraction);
          ctx.lineTo(bx - dx * 0.10 + along + nx * depth * fraction,
                     by - dy * 0.10 + down + ny * depth * fraction);
        }
        ctx.stroke();
      }

      ctx.strokeStyle = "#2d211b";
      ctx.lineWidth = Math.max(0.5, 1.25 * scale);
      ctx.globalAlpha = alpha * 0.90;
      ctx.beginPath();
      for (const [ax, ay, bx, by, nx, ny] of escarpments) {
        const dx = bx - ax, dy = by - ay;
        for (const [fraction, bend] of [[0.19, -0.34], [0.50, 0.24], [0.81, -0.27]]) {
          const px = ax + dx * fraction, py = ay + dy * fraction;
          const midX = px + nx * depth * 0.46 + dx * bend * scale / 6;
          const midY = py + ny * depth * 0.46 + dy * bend * scale / 6;
          ctx.moveTo(px + nx * depth * 0.10, py + ny * depth * 0.10);
          ctx.lineTo(midX, midY);
          ctx.lineTo(px + nx * depth * 0.82 + dx * bend * scale / 4,
                     py + ny * depth * 0.82 + dy * bend * scale / 4);
          ctx.moveTo(midX, midY);
          ctx.lineTo(midX + nx * depth * 0.16 - dy * bend * scale / 8,
                     midY + ny * depth * 0.16 + dx * bend * scale / 8);
        }
      }
      ctx.stroke();
    }
    ctx.restore();
  }

  function drawPlanetStrategicCliffs(ctx, entries, env) {
    const done = new Set();
    const groups = {byWeight: new Map(), visible: env.visible, spectator: env.spectator};
    for (const entry of entries) {
      const {tile, cell, points, center} = entry;
      if (planetCellInradius(entry) < 3 || !tile.cliff_edges || !tile.cliff_edges.some(Boolean)) continue;
      for (let side = 0; side < points.length; side++) {
        if (!tile.cliff_edges[side]) continue;
        const neighbor = getTile(env, cell.nbrs[side]);
        if (!isCoastalCliffEdge(tile, neighbor) || isWater(tile)) continue;
        const first = cell.ids[side], second = cell.ids[(side + 1) % cell.ids.length];
        const edgeKey = first < second ? first * 1048576 + second : second * 1048576 + first;
        if (done.has(edgeKey)) continue;
        done.add(edgeKey);
        const a = points[side], b = points[(side + 1) % points.length];
        const dx = b.x - a.x, dy = b.y - a.y, length = Math.hypot(dx, dy) || 1;
        let nx = -dy / length, ny = dx / length;
        const mx = (a.x + b.x) / 2, my = (a.y + b.y) / 2;
        if ((center.x - mx) * nx + (center.y - my) * ny > 0) { nx = -nx; ny = -ny; }
        const group = planetStrategicGroup(groups, entry);
        group.cliffs ||= [];
        group.cliffs.push([a.x, a.y, b.x, b.y, nx, ny]);
      }
    }
    drawCliffEscarpments(ctx, planetGroupsInOrder(groups));
  }

  function drawPlanetStrategicRivers(ctx, entries, env) {
    const done = new Set();
    const groups = {byWeight: new Map(), visible: env.visible, spectator: env.spectator};
    for (const entry of entries) {
      const {tile, cell, points, center} = entry;
      if (planetCellInradius(entry) < 3 || !tile.river_edges || !tile.river_edges.some(Boolean)) continue;
      for (let side = 0; side < points.length; side++) {
        if (!tile.river_edges[side]) continue;
        const neighbor = getTile(env, cell.nbrs[side]);
        if (!neighbor || isWater(tile) || isWater(neighbor)) continue;
        const first = cell.ids[side], second = cell.ids[(side + 1) % cell.ids.length];
        const edgeKey = first < second ? first * 1048576 + second : second * 1048576 + first;
        if (done.has(edgeKey)) continue;
        done.add(edgeKey);
        const a = points[side], b = points[(side + 1) % points.length];
        const dx = b.x - a.x, dy = b.y - a.y, length = Math.hypot(dx, dy) || 1;
        let nx = -dy / length, ny = dx / length;
        const mx = (a.x + b.x) / 2, my = (a.y + b.y) / 2;
        if ((center.x - mx) * nx + (center.y - my) * ny < 0) { nx = -nx; ny = -ny; }
        const bend = (hash2(first * 41 + second * 7, first * 47 + second * 11) - 0.5) * length * 0.45;
        planetStrategicGroup(groups, entry).segments.push(
          a.x, a.y, mx + nx * bend, my + ny * bend, b.x, b.y
        );
      }
    }
    if (!groups.byWeight.size) return;
    ctx.save();
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    for (const [color, width, alpha] of [
      ["#173f58", 7.2, 0.72], ["#429bca", 4.6, 0.98], ["#c3eff8", 1.15, 0.58],
    ]) {
      for (const group of planetGroupsInOrder(groups)) {
        ctx.strokeStyle = color;
        ctx.lineWidth = width * group.weight;
        ctx.globalAlpha = alpha * group.alpha;
        ctx.beginPath();
        const segs = group.segments;
        for (let i = 0; i < segs.length; i += 6) {
          ctx.moveTo(segs[i], segs[i + 1]);
          ctx.quadraticCurveTo(segs[i + 2], segs[i + 3], segs[i + 4], segs[i + 5]);
        }
        ctx.stroke();
      }
    }
    ctx.restore();
  }

  function drawPlanetFallout(ctx, entries, env) {
    const {visible, spectator, turn, falloutHeld} = env;
    let glow = null;
    for (const entry of entries) {
      const strength = falloutStrength(entry.tile, turn, falloutHeld);
      if (!strength) continue;
      glow ||= env.getFalloutGlow ? env.getFalloutGlow() : createFalloutGlow(env.makeCanvas);
      const presence = planetStrategicAlpha(entry, visible, spectator) * falloutPresence(strength);
      const {points, center, cell} = entry;
      const inradius = planetCellInradius(entry);
      ctx.save();
      planetPath(ctx, points);
      ctx.fillStyle = FALLOUT_CHAR;
      ctx.globalAlpha = 0.82 * presence;
      ctx.fill();
      ctx.fillStyle = FALLOUT_ACID;
      ctx.globalAlpha = 0.17 * presence;
      ctx.fill();
      ctx.globalAlpha = 0.9 * presence;
      const [gx, gy, r] = falloutGlowAt(entry.tile.pos, center.x, center.y, inradius);
      if (glow) ctx.drawImage(glow, gx - r, gy - r, 2 * r, 2 * r);
      ctx.beginPath();
      for (let side = 0; cell && side < points.length; side++) {
        const across = getTile(env, cell.nbrs[side]);
        if (across && falloutStrength(across, turn, falloutHeld)) continue;
        const a = points[side], b = points[(side + 1) % points.length];
        ctx.moveTo(center.x + (a.x - center.x) * 0.93, center.y + (a.y - center.y) * 0.93);
        ctx.lineTo(center.x + (b.x - center.x) * 0.93, center.y + (b.y - center.y) * 0.93);
      }
      ctx.globalAlpha = presence;
      strokeFalloutRim(ctx, inradius);
      ctx.restore();
    }
  }

  function paintGround(ctx, entries, env) {
    const {scale, radius} = env;
    if (scale > PLANET_STRATEGIC_DETAIL_SCALE)
      drawPlanetStrategicVolcanicSoil(ctx, entries, env);
    drawPlanetIceSheets(ctx, entries, env);
    drawPlanetGroundWash(ctx, entries, env, false);
    if (radius >= SKY_MARKERS)
      drawPlanetSurveyGrid(ctx, entries, scale, entry => entry.magnification);
    drawPlanetStrategicRoads(ctx, entries, env);
    if (radius >= SKY_MARKERS) {
      drawPlanetCoastlines(ctx, entries, env);
      drawPlanetFrontiers(ctx, entries, env, true);
    }
    if (scale > PLANET_STRATEGIC_DETAIL_SCALE) {
      drawPlanetStrategicCliffs(ctx, entries, env);
      drawPlanetStrategicRivers(ctx, entries, env);
    }
    drawPlanetFallout(ctx, entries, env);
  }

  function planetGpuMapFaceCoords(face, x, y, z) {
    switch (face) {
      case 0: return [x, -z, -y];
      case 1: return [-x, z, -y];
      case 2: return [y, x, z];
      case 3: return [-y, x, -z];
      case 4: return [z, x, -y];
      default: return [-z, -x, -y];
    }
  }

  function buildFaceGeometry(world, face, radius) {
    const corners = world.corners;
    const projected = [];
    const project = (x, y, z) => {
      const [major, s, t] = planetGpuMapFaceCoords(face, x, y, z);
      return {x: radius * Math.atan2(s, major), y: radius * Math.atan2(t, major), z: 1};
    };
    const cornerOf = id => projected[id] || (projected[id] = project(corners[3 * id], corners[3 * id + 1], corners[3 * id + 2]));
    const entries = [], byIndex = new Map();
    let reach = 0;
    for (const index of world.faceCells[face]) {
      const cell = world.cells[index];
      const points = cell.ids.map(cornerOf);
      const center = project(cell.center[0], cell.center[1], cell.center[2]);
      let area = 0;
      const box = [Infinity, Infinity, -Infinity, -Infinity];
      for (let k = 0; k < points.length; k++) {
        const a = points[k], b = points[(k + 1) % points.length];
        area += a.x * b.y - b.x * a.y;
        box[0] = Math.min(box[0], a.x); box[1] = Math.min(box[1], a.y);
        box[2] = Math.max(box[2], a.x); box[3] = Math.max(box[3], a.y);
      }
      reach = Math.max(reach, box[2] - box[0], box[3] - box[1]);
      const magnification = Math.sqrt(Math.abs(area) / 2 /
        Math.max(1e-12, world.trueArea[index] * radius * radius));
      const entry = {
        index, cell, points, center, magnification, box, tile: null,
        inradius: world.trueInradius[index] * radius,
      };
      entries.push(entry);
      byIndex.set(index, entry);
    }
    return {entries, byIndex, reach};
  }

  function selectFaceEntries(geometry, cellKeys, tmap, box) {
    const out = [];
    for (const entry of geometry.entries) {
      if (box && (entry.box[2] < box[0] || entry.box[0] > box[2] ||
                  entry.box[3] < box[1] || entry.box[1] > box[3])) continue;
      const tile = tmap.get(cellKeys[entry.index]);
      if (!tile) continue;
      entry.tile = tile;
      out.push(entry);
    }
    return out;
  }

  function withGaps(list, places) {
    const out = new Array(list.length + places.length);
    for (let at = 0, from = 0, gap = 0; at < out.length; at++) {
      if (places[gap] === at) { gap++; out[at] = undefined; } else out[at] = list[from++];
    }
    return out;
  }

  function isNaturalWonder(feature, extraNaturalWonders) {
    if (!feature) return false;
    if (DEFAULT_NATURAL_WONDERS.has(feature)) return true;
    return Boolean(extraNaturalWonders && extraNaturalWonders.has(feature));
  }

  function farmLot(tile) {
    const pos = tile.pos;
    return Math.floor(hash2(pos[0] * 23 + 3, pos[1] * 29 + 11) * 4) * 4 +
      Math.floor(hash2(pos[0] * 37 + 7, pos[1] * 13 + 5) * 4);
  }

  function resourceIsImproved(tile) {
    const m = tile && (tile.mark || tile);
    return Boolean(m && m.resource && m.improvement && m.improvement !== "barbarian_camp");
  }

  function resourceMarkerVisible(tile, showResourceBadges, showArtifactSites) {
    const m = tile && (tile.mark || tile);
    return Boolean(showResourceBadges && m && m.resource &&
      (showArtifactSites || !ARTIFACT_RESOURCES.has(m.resource)));
  }

  function hillSeatsLow(tile, tileKey, cityTiles) {
    const m = tile && (tile.mark || tile);
    return Boolean(m && m.hills &&
      (m.district || m.wonder || (cityTiles && cityTiles.has(tileKey))));
  }

  function markFeature(tile) {
    return tile && tile.feature && tile.feature !== "ice";
  }

  function districtIconPositions(value) {
    if (!Array.isArray(value)) return [];
    if (value.length === 2 && value.every(Number.isFinite)) return [value];
    return value.filter(pos => Array.isArray(pos) && pos.length === 2 && pos.every(Number.isFinite));
  }

  function districtIconFamily(district) {
    return DISTRICT_FAMILY[district] || district || "civic";
  }

  function buildDistrictBuildings(cities, buildingSpecs) {
    const byTile = new Map();
    if (!Array.isArray(cities) || !cities.length) return byTile;
    for (let ci = 0; ci < cities.length; ci++) {
      const city = cities[ci];
      if (!city) continue;
      const sites = [];
      const districts = city.districts;
      if (districts) {
        for (const [district, encoded] of Object.entries(districts)) {
          for (const pos of districtIconPositions(encoded)) sites.push({district, pos});
        }
      }
      if (!sites.length || !city.buildings || !city.buildings.length) continue;
      const pillaged = new Set(city.pillaged_buildings || []);
      for (let bi = 0; bi < city.buildings.length; bi++) {
        const id = city.buildings[bi];
        const district = buildingSpecs && buildingSpecs[id] ? buildingSpecs[id].district : null;
        if (!district || district === "city_center") continue;
        const family = districtIconFamily(district);
        const site = sites.find(candidate => districtIconFamily(candidate.district) === family);
        if (!site) continue;
        const tileKey = key(site.pos);
        let entries = byTile.get(tileKey);
        if (!entries) byTile.set(tileKey, entries = []);
        entries.push({id, pillaged: pillaged.has(id)});
      }
    }
    for (const entries of byTile.values()) {
      entries.sort((a, b) =>
        ((buildingSpecs && buildingSpecs[a.id] && buildingSpecs[a.id].cost) || 0) -
        ((buildingSpecs && buildingSpecs[b.id] && buildingSpecs[b.id].cost) || 0) ||
        a.id.localeCompare(b.id));
    }
    return byTile;
  }

  function sameBuildingList(a, b) {
    if (a === b) return true;
    if (!a || !b || a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) {
      if (a[i].id !== b[i].id || Boolean(a[i].pillaged) !== Boolean(b[i].pillaged)) return false;
    }
    return true;
  }

  function sameEdgeFlags(a, b) {
    if (a === b) return true;
    if (!a || !b) return (!a || !a.length) && (!b || !b.length);
    if (a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
    return true;
  }

  // Returns true only if a field read by ground painters or mark-key builders
  // differs between `tile` and `old`, filtering out yields/appeal-only churn.
  function tileGroundOrMarkChanged(tile, old) {
    if (tile === old) return false;
    if (!tile || !old) return true;
    if (tile.pos[0] !== old.pos[0] || tile.pos[1] !== old.pos[1] ||
        tile.terrain !== old.terrain || tile.feature !== old.feature ||
        tile.owner !== old.owner || (tile.road || 0) !== (old.road || 0) ||
        (tile.fallout_until || 0) !== (old.fallout_until || 0) ||
        !sameEdgeFlags(tile.river_edges, old.river_edges) ||
        !sameEdgeFlags(tile.cliff_edges, old.cliff_edges)) return true;
    for (const name in tile) {
      if (PLANET_GPU_MARK_UNREAD.has(name)) continue;
      if (tile[name] !== old[name]) return true;
    }
    for (const name in old) {
      if (PLANET_GPU_MARK_UNREAD.has(name)) continue;
      if (!(name in tile)) return true;
    }
    return false;
  }

  // Carry the 8 ground-patch fields plus all mark-relevant own properties in
  // original key order so worker `markFields(slim)` matches main-thread
  // `planetGpuMapMarkFields(tile)` byte-for-byte without shipping heavy unread
  // fields (`yields`, `adjacency`, `district_yields`, `planned_district`, ...).
  function slimTile(tile) {
    if (!tile) return null;
    const mark = {};
    for (const name in tile) {
      if (!PLANET_GPU_MARK_UNREAD.has(name)) mark[name] = tile[name];
    }
    return {
      pos: tile.pos,
      terrain: tile.terrain,
      feature: tile.feature ?? null,
      owner: tile.owner ?? null,
      road: tile.road || 0,
      river_edges: tile.river_edges || null,
      cliff_edges: tile.cliff_edges || null,
      fallout_until: tile.fallout_until || 0,
      mark,
    };
  }

  function markFields(tile) {
    let cached = MARK_FIELDS_CACHE.get(tile);
    if (cached !== undefined) return cached;
    const m = tile.mark || tile;
    const pairs = [
      tile.terrain === "mountain",
      m.improvement === "farm" ? farmLot(tile) : 0,
      resourceIsImproved(tile) ? tile.owner : 0,
    ];
    if (tile.mark) {
      for (const name in tile.mark) pairs.push([name, tile.mark[name]]);
    } else {
      for (const name in tile) {
        if (!PLANET_GPU_MARK_UNREAD.has(name)) pairs.push([name, tile[name]]);
      }
    }
    cached = JSON.stringify(pairs);
    MARK_FIELDS_CACHE.set(tile, cached);
    return cached;
  }

  function serializeHeldKey(falloutHeld) {
    if (!falloutHeld || !falloutHeld.size) return "";
    if (falloutHeld.size === 1) {
      for (const k of falloutHeld) return k;
    }
    return [...falloutHeld].sort().join("|");
  }

  // Pure equivalent of `planetGpuMapMarkKeys` (web/assets/app.js), supporting
  // incremental diffing and delta output for worker round-trips.
  function computeMarkKeys(tiles, env, prevState) {
    const campSet = new Set();
    const cityTiles = new Set();
    const disasters = new Map();
    const camps = (env && env.camps) || [];
    for (let i = 0; i < camps.length; i++) campSet.add(key(camps[i]));
    const cities = (env && env.cities) || [];
    for (let i = 0; i < cities.length; i++) {
      if (cities[i] && cities[i].pos) cityTiles.add(key(cities[i].pos));
    }
    const districtBuildings = buildDistrictBuildings(cities, env && env.buildingSpecs);
    const activeDisasters = (env && env.activeDisasters) || [];
    for (let i = 0; i < activeDisasters.length; i++) {
      const event = activeDisasters[i];
      if (!event || !PLANET_GPU_MARK_DISASTERS.has(event.kind)) continue;
      const list = event.tiles || [];
      for (let j = 0; j < list.length; j++) {
        const k = key(list[j]);
        if (!disasters.has(k)) disasters.set(k, event.kind);
      }
    }
    const turn = (env && env.turn) || 0;
    const falloutHeld = (env && env.falloutHeld) || null;
    const heldKey = serializeHeldKey(falloutHeld);
    const showResourceBadges = Boolean(env && env.showResourceBadges);
    const showArtifactSites = Boolean(env && env.showArtifactSites);
    const extraNaturalWonders = (env && env.extraNaturalWonders) || null;
    const needWanted = !(env && env.needWanted === false);

    const buildEntry = (tile, idx) => {
      if (!tile) return null;
      const m = tile.mark || tile;
      let own = MARK_OWN_CACHE.get(tile);
      if (!own) {
        own = {
          tileKey: key(tile.pos),
          wonder: isNaturalWonder(tile.feature, extraNaturalWonders),
          marked: Boolean(
            tile.terrain === "mountain" || markFeature(tile) || m.hills ||
            m.improvement || m.resource || m.district || m.wonder ||
            m.storm || m.drought || m.flooded || m.submerged ||
            tile.fallout_until > 0
          ),
        };
        MARK_OWN_CACHE.set(tile, own);
      } else if (extraNaturalWonders && extraNaturalWonders.size && !own.wonder &&
                 extraNaturalWonders.has(tile.feature)) {
        own = {...own, wonder: true};
        MARK_OWN_CACHE.set(tile, own);
      }
      if (own.wonder) return null;
      const tileKey = own.tileKey;
      const camp = campSet.size > 0 && campSet.has(tileKey);
      const disaster = disasters.size ? disasters.get(tileKey) || "" : "";
      if (!own.marked && !camp && !disaster) return null;
      const resource = resourceMarkerVisible(tile, showResourceBadges, showArtifactSites);
      const fallout = tile.fallout_until > turn && !(falloutHeld && falloutHeld.has(tileKey));
      if (!(tile.terrain === "mountain" || markFeature(tile) || m.hills ||
            m.improvement || camp || resource || m.district || m.wonder ||
            m.storm || m.drought || m.flooded || m.submerged || fallout || disaster)) {
        return null;
      }
      const buildings = m.district ? JSON.stringify(districtBuildings.get(tileKey) || null) : "";
      const markKey = `${markFields(tile)}|${camp ? 1 : 0}${resource ? 1 : 0}` +
        `${hillSeatsLow(tile, tileKey, cityTiles) ? 1 : 0}${fallout ? 1 : 0}|${disaster}|${buildings}`;
      return {index: idx, tile, tileKey, markKey};
    };

    const decLook = (lookCounts, mk) => {
      const n = (lookCounts.get(mk) || 0) - 1;
      if (n <= 0) lookCounts.delete(mk);
      else lookCounts.set(mk, n);
    };
    const incLook = (lookCounts, mk) => {
      lookCounts.set(mk, (lookCounts.get(mk) || 0) + 1);
    };

    const changedIndices = env && Array.isArray(env.changedIndices) ? env.changedIndices : null;
    const added = env && Array.isArray(env.added) && env.added.length ? env.added : null;
    const canIncremental = Boolean(
      prevState && prevState.byIndex && prevState.indexByKey && prevState.lookCounts &&
      changedIndices &&
      (added ? prevState.byIndex.length + added.length === tiles.length
             : prevState.byIndex.length === tiles.length)
    );

    if (canIncremental) {
      const byIndex = added ? withGaps(prevState.byIndex, added) : prevState.byIndex;
      const indexByKey = prevState.indexByKey;
      const lookCounts = prevState.lookCounts;
      let falloutIndices = prevState.falloutIndices;
      const falloutAdded = [];
      const falloutRemoved = [];
      if (added) {
        falloutIndices = new Set();
        for (let i = 0; i < tiles.length; i++) {
          const t = tiles[i];
          if (t && t.fallout_until > 0) falloutIndices.add(i);
          if (i >= added[0]) {
            if (byIndex[i]) byIndex[i].index = i;
            if (t) indexByKey.set(MARK_OWN_CACHE.get(t)?.tileKey || key(t.pos), i);
          }
        }
      }
      const dirty = new Set(changedIndices);
      const markKeyDirty = k => {
        const idx = indexByKey.get(k);
        if (idx !== undefined) dirty.add(idx);
      };
      const prevCamps = prevState.context.campSet;
      for (const k of campSet) if (!prevCamps.has(k)) markKeyDirty(k);
      for (const k of prevCamps) if (!campSet.has(k)) markKeyDirty(k);
      const prevCities = prevState.context.cityTiles;
      for (const k of cityTiles) if (!prevCities.has(k)) markKeyDirty(k);
      for (const k of prevCities) if (!cityTiles.has(k)) markKeyDirty(k);
      const prevDisasters = prevState.disasters;
      for (const [k, v] of disasters) if (prevDisasters.get(k) !== v) markKeyDirty(k);
      for (const k of prevDisasters.keys()) if (!disasters.has(k)) markKeyDirty(k);
      const prevBuildings = prevState.context.districtBuildings;
      for (const [k, v] of districtBuildings) if (!sameBuildingList(prevBuildings.get(k), v)) markKeyDirty(k);
      for (const k of prevBuildings.keys()) if (!districtBuildings.has(k)) markKeyDirty(k);
      if (turn !== prevState.turn || heldKey !== prevState.heldKey) {
        for (const idx of falloutIndices) dirty.add(idx);
      }

      const changes = [];
      for (const idx of dirty) {
        const tile = tiles[idx];
        if (!tile) continue;
        if (tile.fallout_until > 0) {
          if (!falloutIndices.has(idx)) { falloutIndices.add(idx); falloutAdded.push(idx); }
        } else if (falloutIndices.delete(idx)) {
          falloutRemoved.push(idx);
        }
        const prevItem = byIndex[idx] || null;
        const nextItem = buildEntry(tile, idx);
        const nextKey = nextItem ? nextItem.tileKey : (MARK_OWN_CACHE.get(tile)?.tileKey || key(tile.pos));
        if (prevItem && prevItem.tileKey !== nextKey && indexByKey.get(prevItem.tileKey) === idx) {
          indexByKey.delete(prevItem.tileKey);
        }
        indexByKey.set(nextKey, idx);
        if (prevItem) decLook(lookCounts, prevItem.markKey);
        if (nextItem) incLook(lookCounts, nextItem.markKey);
        if (prevItem !== nextItem && (
          !prevItem || !nextItem ||
          prevItem.tileKey !== nextItem.tileKey ||
          prevItem.markKey !== nextItem.markKey
        )) {
          changes.push([idx, nextKey, nextItem ? nextItem.markKey : null]);
        }
        byIndex[idx] = nextItem;
      }

      let wanted = null;
      if (needWanted || added) {
        wanted = [];
        for (let i = 0; i < byIndex.length; i++) if (byIndex[i]) wanted.push(byIndex[i]);
      }
      return {
        wanted,
        changes,
        incremental: !added,
        context: {campSet, cityTiles, districtBuildings},
        disasters,
        byIndex,
        indexByKey,
        falloutIndices,
        falloutAdded,
        falloutRemoved,
        lookCounts,
        looks: lookCounts.size,
        turn,
        heldKey,
      };
    }

    const byIndex = new Array(tiles.length);
    const indexByKey = new Map();
    const falloutIndices = new Set();
    const lookCounts = new Map();
    const wanted = [];
    for (let i = 0; i < tiles.length; i++) {
      const tile = tiles[i];
      const item = buildEntry(tile, i);
      const tileKey = item ? item.tileKey : (tile ? (MARK_OWN_CACHE.get(tile)?.tileKey || key(tile.pos)) : "");
      if (tileKey) indexByKey.set(tileKey, i);
      if (tile && tile.fallout_until > 0) falloutIndices.add(i);
      byIndex[i] = item;
      if (item) {
        wanted.push(item);
        incLook(lookCounts, item.markKey);
      }
    }
    return {
      wanted,
      changes: null,
      incremental: false,
      context: {campSet, cityTiles, districtBuildings},
      disasters,
      byIndex,
      indexByKey,
      falloutIndices,
      falloutAdded: null,
      falloutRemoved: null,
      lookCounts,
      looks: lookCounts.size,
      turn,
      heldKey,
    };
  }

  function layoutPatchSheet(patches, minSize) {
    let wide = minSize || PLANET_GPU_MAP_SHEET;
    let x = 0, y = 0, shelf = 0;
    const packed = patches.map((patch, idx) => ({
      ...patch,
      patchIndex: patch.patchIndex !== undefined ? patch.patchIndex : idx,
      width: patch.rect.x1 - patch.rect.x0,
      height: patch.rect.y1 - patch.rect.y0,
    }));
    for (const patch of packed) wide = Math.max(wide, patch.width);
    packed.sort((a, b) => b.height - a.height);
    for (const patch of packed) {
      if (x + patch.width > wide) { x = 0; y += shelf; shelf = 0; }
      patch.x = x;
      patch.y = y;
      x += patch.width;
      shelf = Math.max(shelf, patch.height);
    }
    const tall = Math.max(minSize || PLANET_GPU_MAP_SHEET, y + shelf);
    return {wide, tall, packed};
  }

  function paintPatchSheet(ctx, packed, size, k, env, getGeometry, cellKeys, tmap, sheetWidth, sheetHeight) {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalAlpha = 1;
    ctx.clearRect(0, 0, sheetWidth, sheetHeight);
    for (const patch of packed) {
      const geometry = getGeometry(patch.face);
      const {rect, x, y, width, height} = patch;
      const pad = geometry.reach * PLANET_GPU_MAP_CLIFF_REACH;
      const entries = selectFaceEntries(geometry, cellKeys, tmap, [
        (rect.x0 - size / 2) / k - pad, (rect.y0 - size / 2) / k - pad,
        (rect.x1 - size / 2) / k + pad, (rect.y1 - size / 2) / k + pad,
      ]);
      ctx.save();
      ctx.beginPath();
      ctx.rect(x, y, width, height);
      ctx.clip();
      ctx.setTransform(k, 0, 0, k, size / 2 - rect.x0 + x, size / 2 - rect.y0 + y);
      paintGround(ctx, entries, env);
      ctx.restore();
    }
  }

  // Stage 3 pure globe minimap octahedral direction lookup table.
  // Produces the bit-for-bit identical Uint16Array(side * side) cell-index map
  // as main-thread `planetMiniLookMap` (web/assets/app_setup.js), using the
  // static spherical cell topology (`cells`, `corners`, `cellKeys`) already
  // resident in `ground_bake_worker.js` after `initWorld`.
  function buildPlanetMiniLookMap(cells, corners, cellKeys, side) {
    const dim = side || PLANET_MINI_LOOK_SIDE;
    const half = dim / 2;
    const count = cells.length;
    const map = new Uint16Array(dim * dim);
    if (!count || count > PLANET_MINI_LOOK_MOST) return map;

    const at = new Map();
    const first = new Int32Array(count + 1);
    for (let i = 0; i < count; i++) {
      at.set(cellKeys[i], i);
      first[i + 1] = first[i] + cells[i].ids.length;
    }
    const edgeCount = first[count];
    const across = new Int32Array(edgeCount);
    const inward = new Float64Array(3 * edgeCount);
    for (let i = 0; i < count; i++) {
      const cell = cells[i];
      const ids = cell.ids;
      const nbrs = cell.nbrs;
      const center = cell.center;
      const n = ids.length;
      const base = first[i];
      for (let s = 0; s < n; s++) {
        across[base + s] = at.has(nbrs[s]) ? at.get(nbrs[s]) : -1;
        const aId = ids[s] * 3;
        const bId = ids[(s + 1) % n] * 3;
        const ax = corners[aId], ay = corners[aId + 1], az = corners[aId + 2];
        const bx = corners[bId], by = corners[bId + 1], bz = corners[bId + 2];
        const nx = ay * bz - az * by;
        const ny = az * bx - ax * bz;
        const nz = ax * by - ay * bx;
        const sign = (nx * center[0] + ny * center[1] + nz * center[2]) >= 0 ? 1 : -1;
        const off = 3 * (base + s);
        inward[off] = sign * nx;
        inward[off + 1] = sign * ny;
        inward[off + 2] = sign * nz;
      }
    }

    const wayOf = (column, row) => {
      const x = (2 * column + 1) / dim - 1;
      const y = (2 * row + 1) / dim - 1;
      const z = 1 - Math.abs(x) - Math.abs(y);
      return z < 0
        ? [(1 - Math.abs(y)) * (x < 0 ? -1 : 1), (1 - Math.abs(x)) * (y < 0 ? -1 : 1), z]
        : [x, y, z];
    };
    const within = (edge, x, y, z) =>
      inward[3 * edge] * x + inward[3 * edge + 1] * y + inward[3 * edge + 2] * z;
    const cellAt = (cell, x, y, z) => {
      for (let steps = 0; steps < dim; steps++) {
        let beyond = 0, next = -1;
        for (let edge = first[cell]; edge < first[cell + 1]; edge++) {
          const inside = within(edge, x, y, z);
          if (inside < beyond && across[edge] >= 0) { beyond = inside; next = across[edge]; }
        }
        if (next < 0) return cell;
        cell = next;
      }
      const long = Math.hypot(x, y, z) || 1;
      const px = x / long, py = y / long, pz = z / long;
      let best = 0, bestDot = -Infinity;
      for (let c = 0; c < count; c++) {
        let inside = true;
        for (let edge = first[c]; edge < first[c + 1]; edge++) {
          if (within(edge, px, py, pz) < -1e-7) { inside = false; break; }
        }
        if (inside) return c;
        const center = cells[c].center;
        const d = px * center[0] + py * center[1] + pz * center[2];
        if (d > bestDot) { bestDot = d; best = c; }
      }
      return best;
    };

    for (let row = 0, rowCell = 0; row < dim; row++) {
      const near = Math.min(row, dim - 1 - row);
      const startWay = wayOf(0, row);
      let cell = rowCell = cellAt(rowCell, startWay[0], startWay[1], startWay[2]);
      const segments = [[0, half - near], [half - near, half], [half, half + near], [half + near, dim]];
      for (let seg = 0; seg < segments.length; seg++) {
        const from = segments[seg][0], to = segments[seg][1];
        if (from >= to) continue;
        const w0 = wayOf(from, row), w1 = wayOf(to - 1, row);
        const many = Math.max(1, to - 1 - from);
        const sx = (w1[0] - w0[0]) / many;
        const sy = (w1[1] - w0[1]) / many;
        const sz = (w1[2] - w0[2]) / many;
        for (let column = from; column < to;) {
          const step = column - from;
          const x = w0[0] + step * sx;
          const y = w0[1] + step * sy;
          const z = w0[2] + step * sz;
          cell = cellAt(cell, x, y, z);
          let ahead = to - column;
          for (let edge = first[cell]; edge < first[cell + 1]; edge++) {
            const slope = within(edge, sx, sy, sz);
            if (slope < 0)
              ahead = Math.min(ahead, 1 + Math.max(0, Math.floor(within(edge, x, y, z) / -slope)));
          }
          map.fill(cell, row * dim + column, row * dim + column + ahead);
          column += ahead;
        }
      }
    }
    return map;
  }

  const api = Object.freeze({
    S, SQ3, YS, PLANET_STRATEGIC_INRADIUS, PLANET_STRATEGIC_DETAIL_SCALE,
    SKY_MARKERS, PLANET_LANE_TILE, TILE_OUT_OF_SIGHT, COASTLINE_INK,
    TERRITORY_TINT_SCALE, MAP_CIV_HIERARCHY, DEFAULT_VOLCANO_FEATURES,
    PLANET_GPU_MAP_SHEET, PLANET_GPU_MAP_INK_REACH, PLANET_GPU_MAP_CLIFF_REACH,
    PLANET_GPU_CLOSE_SLOT, PLANET_GPU_CLOSE_GUTTER, PLANET_GPU_CLOSE_PITCH,
    PLANET_MINI_LOOK_SIDE, PLANET_MINI_LOOK_MOST,
    FALLOUT_CHAR, FALLOUT_ACID, FALLOUT_RIM, FALLOUT_EDGE,
    PLANET_GPU_MARK_UNREAD, PLANET_GPU_MARK_DISASTERS, ARTIFACT_RESOURCES,
    DEFAULT_NATURAL_WONDERS, DISTRICT_FAMILY,
    key, hash2, withGaps, isWater, isVolcano, isNaturalWonder, hasRoad,
    isCoastalCliffEdge, isLandCliffEdge, clipsHaveHardEdges,
    falloutStrength, falloutPresence, falloutGlowAt, createFalloutGlow, strokeFalloutRim,
    roadProminence, planetPath, appendPlanetPaintPath, planetCellInradius,
    planetStrategicScale, planetStrategicWeight, planetStrategicAlpha,
    planetGroupsInOrder, iceSheetGeometry, paintIceSheets,
    planetFrontierLanes, planetLaneEnd, planetFrontierRuns, drawCliffEscarpments,
    drawPlanetStrategicVolcanicSoil, drawPlanetIceSheets, drawPlanetGroundWash,
    drawPlanetSurveyGrid, drawPlanetStrategicRoads, drawPlanetCoastlines,
    drawPlanetFrontiers, drawPlanetStrategicCliffs, drawPlanetStrategicRivers,
    drawPlanetFallout, paintGround,
    planetGpuMapFaceCoords, buildFaceGeometry, selectFaceEntries,
    farmLot, resourceIsImproved, resourceMarkerVisible, hillSeatsLow, markFeature,
    districtIconPositions, districtIconFamily, buildDistrictBuildings, sameBuildingList,
    slimTile, markFields, computeMarkKeys, layoutPatchSheet, paintPatchSheet,
    buildPlanetMiniLookMap,
    sameEdgeFlags, tileGroundOrMarkChanged,
  });

  root.CIVVIS_GROUND_BAKE = api;
  if (typeof module === "object" && module && module.exports) module.exports = api;
})(typeof globalThis !== "undefined" ? globalThis : self);
