"use strict";
// Paints the globe's ground beside the page (docs/VIEWER_SMOOTHNESS.md, "The
// ground is painted in a worker, beside the page").
//
// Holds cell topology once per world (`initWorld`), applies incremental slim
// tile deltas (`bakePatches`), computes incremental dirty `planetGpuMapMarkKeys`
// in the same round-trip, paints dirty ground patches, whole cube faces, or
// close-up squares onto one reusable `OffscreenCanvas` sheet (1 MB steady state
// at 512x512; shrunk right after transfer and on world end), and transfers
// `ImageBitmap` back to the main thread for `texSubImage2D` / `texImage2D`.
(function initGroundBakeWorker(scope) {
  let world = null;
  let sheet = null;
  let sheetCtx = null;
  let falloutGlow = null;
  let cutout;   // see `clipsHaveHardEdges`; undefined until the first cell that is clipped

  function shared() {
    const api = scope.CIVVIS_GROUND_BAKE;
    if (!api) throw new Error("ground_bake_shared.js not loaded in worker");
    return api;
  }

  function releaseCanvas() {
    if (sheet) {
      sheet.width = 1;
      sheet.height = 1;
    }
    sheet = null;
    sheetCtx = null;
    falloutGlow = null;
    cutout = undefined;
  }

  function ensureSheet(width, height) {
    if (!sheet) {
      sheet = new OffscreenCanvas(width, height);
      // Keep the patch sheet CPU-backed so Skia paints on the worker's own
      // thread (no GPU-process IPC contention) and main-thread `texSubImage2D`
      // with `UNPACK_SKIP_PIXELS`/`UNPACK_SKIP_ROWS` uploads directly without a
      // Chromium ANGLE GPU-to-CPU readback per patch (measured 17-19x faster
      // `lineMs` in headless Chrome on macOS Metal).
      sheetCtx = sheet.getContext("2d", {willReadFrequently: true});
      if (!sheetCtx) throw new Error("OffscreenCanvas 2D context unavailable");
      return;
    }
    if (sheet.width < width || sheet.height < height) {
      sheet.width = Math.max(sheet.width, width);
      sheet.height = Math.max(sheet.height, height);
    }
  }

  function shrinkOversizedSheet(limit) {
    if (!sheet) return;
    if (sheet.width > limit || sheet.height > limit) {
      sheet.width = limit;
      sheet.height = limit;
    }
  }

  function getFaceGeometry(face, radius) {
    if (world.geomRadius !== radius) {
      world.geomRadius = radius;
      world.faceGeoms = [];
    }
    if (!world.faceGeoms[face])
      world.faceGeoms[face] = shared().buildFaceGeometry(world, face, radius);
    return world.faceGeoms[face];
  }

  function sameSets(a, b) {
    if (a === b) return true;
    if (!a || !b || a.size !== b.size) return false;
    for (const v of a) if (!b.has(v)) return false;
    return true;
  }

  function sameScalarMaps(a, b) {
    if (a === b) return true;
    if (!a || !b || a.size !== b.size) return false;
    for (const [k, v] of a) if (b.get(k) !== v) return false;
    return true;
  }

  function sameBuildingMaps(api, a, b) {
    if (a === b) return true;
    if (!a || !b || a.size !== b.size) return false;
    for (const [k, v] of a) if (!api.sameBuildingList(b.get(k), v)) return false;
    return true;
  }

  function makePaintEnv(msg) {
    const api = shared();
    const env = msg.env || {};
    const palette = msg.palette || {};
    const visible = env.spectator ? null : new Set(env.visible || []);
    const held = env.falloutHeld && env.falloutHeld.length ? new Set(env.falloutHeld) : null;
    return {
      tmap: world.tmap,
      visible,
      spectator: Boolean(env.spectator),
      scale: env.scale,
      radius: env.radius,
      turn: env.turn || 0,
      empireLens: Boolean(env.empireLens),
      roadProminence: env.roadProminence,
      volcanoFeatures: world.volcanoFeatures,
      falloutHeld: held,
      getPlayerColor(owner) {
        return palette[owner] ? palette[owner].col : "#888888";
      },
      getJerseyLanes(owner) {
        return palette[owner] ? palette[owner].lanes : ["#444444", "#cccccc"];
      },
      isCityState(owner) {
        return Boolean(palette[owner] && palette[owner].cs);
      },
      getFalloutGlow() {
        if (!falloutGlow) falloutGlow = api.createFalloutGlow((w, h) => new OffscreenCanvas(w, h));
        return falloutGlow;
      },
      // null where a clip will do
      get cutout() {
        if (cutout === undefined) {
          cutout = new OffscreenCanvas(8, 8);
          if (!api.clipsHaveHardEdges(cutout)) cutout = null;
        }
        return cutout;
      },
    };
  }

  function computeWorkerMarkPayload(api, msg, paintEnv, changedIndices, hadFullTiles) {
    const req = msg.markRequest;
    if (!req) return null;
    const prev = (
      world.markState &&
      !hadFullTiles &&
      req.incremental &&
      world.markState.about === req.about &&
      world.markState.rulesVersion === world.rulesVersion &&
      world.markState.markEpoch === req.prevMarkEpoch &&
      changedIndices !== null
    ) ? world.markState : null;
    const next = api.computeMarkKeys(world.tiles, {
      camps: req.camps || [],
      cities: req.cities || [],
      activeDisasters: req.activeDisasters || [],
      turn: paintEnv.turn,
      falloutHeld: paintEnv.falloutHeld,
      showResourceBadges: Boolean(req.showResourceBadges),
      showArtifactSites: Boolean(req.showArtifactSites),
      buildingSpecs: world.buildingSpecs,
      extraNaturalWonders: world.naturalWonderFeatures,
      changedIndices: prev ? changedIndices : null,
      added: prev ? (msg.tilesAdded || null) : null,
      needWanted: !(prev && !(msg.tilesAdded && msg.tilesAdded.length)),
    }, prev);
    const markEpoch = ++world.markEpoch;
    next.about = req.about;
    next.rulesVersion = world.rulesVersion;
    next.markEpoch = markEpoch;
    world.markState = next;

    if (next.incremental && prev) {
      const campsSame = sameSets(prev.context.campSet, next.context.campSet);
      const citiesSame = sameSets(prev.context.cityTiles, next.context.cityTiles);
      const disastersSame = sameScalarMaps(prev.disasters, next.disasters);
      const buildingsSame = sameBuildingMaps(api, prev.context.districtBuildings, next.context.districtBuildings);
      return {
        mode: "delta",
        markEpoch,
        prevMarkEpoch: req.prevMarkEpoch,
        about: req.about,
        looks: next.looks,
        changes: next.changes,
        falloutAdded: next.falloutAdded,
        falloutRemoved: next.falloutRemoved,
        campKeys: campsSame ? null : [...next.context.campSet],
        cityKeys: citiesSame ? null : [...next.context.cityTiles],
        disasterEntries: disastersSame ? null : [...next.disasters],
        districtBuildingEntries: buildingsSame ? null : [...next.context.districtBuildings],
      };
    }

    return {
      mode: "full",
      markEpoch,
      prevMarkEpoch: 0,
      about: req.about,
      looks: next.looks,
      entries: next.wanted.map(item => [item.index, item.tileKey, item.markKey]),
      falloutIndices: [...next.falloutIndices],
      campKeys: [...next.context.campSet],
      cityKeys: [...next.context.cityTiles],
      disasterEntries: [...next.disasters],
      districtBuildingEntries: [...next.context.districtBuildings],
    };
  }

  function handleInit(msg) {
    if (!scope.CIVVIS_GROUND_BAKE && msg.sharedUrl) {
      if (typeof scope.importScripts !== "function")
        throw new Error("importScripts unavailable in worker");
      scope.importScripts(msg.sharedUrl);
    }
    shared();
    scope.postMessage({type: "ready"});
  }

  function handleInitWorld(msg) {
    const api = shared();
    const tmap = new Map();
    const tiles = Array.isArray(msg.tiles) ? msg.tiles.slice() : [];
    for (let i = 0; i < tiles.length; i++) {
      const tile = tiles[i];
      if (tile && tile.pos) tmap.set(api.key(tile.pos), tile);
    }
    world = {
      worldGen: msg.worldGen,
      seed: msg.seed,
      cells: msg.cells || [],
      corners: msg.corners instanceof Float64Array ? msg.corners : new Float64Array(msg.corners || []),
      cellKeys: msg.cellKeys || [],
      trueArea: msg.trueArea instanceof Float64Array ? msg.trueArea : new Float64Array(msg.trueArea || []),
      trueInradius: msg.trueInradius instanceof Float64Array ? msg.trueInradius : new Float64Array(msg.trueInradius || []),
      faceCells: msg.faceCells || [[], [], [], [], [], []],
      tiles,
      tmap,
      volcanoFeatures: new Set(msg.volcanoFeatures || []),
      naturalWonderFeatures: new Set(msg.naturalWonderFeatures || []),
      buildingSpecs: msg.buildingSpecs || null,
      rulesVersion: msg.rulesVersion || 0,
      geomRadius: NaN,
      faceGeoms: [],
      markState: null,
      markEpoch: 0,
    };
    shrinkOversizedSheet(api.PLANET_GPU_MAP_SHEET);
    scope.postMessage({type: "worldReady", worldGen: msg.worldGen});
  }

  function handleResetWorld(msg) {
    world = null;
    releaseCanvas();
    scope.postMessage({type: "worldReset", worldGen: msg.worldGen, memoryReleased: true});
  }

  function handleBuildMiniLook(msg) {
    const api = shared();
    if (!world || world.worldGen !== msg.worldGen ||
        !world.cells.length || world.cells.length > api.PLANET_MINI_LOOK_MOST) {
      scope.postMessage({type: "miniLookStale", worldGen: msg.worldGen});
      return;
    }
    const side = msg.side || api.PLANET_MINI_LOOK_SIDE;
    const look = api.buildPlanetMiniLookMap(world.cells, world.corners, world.cellKeys, side);
    scope.postMessage({
      type: "miniLookReady",
      worldGen: msg.worldGen,
      seed: world.seed,
      cellCount: world.cells.length,
      side,
      look,
    }, [look.buffer]);
  }

  function handleBakePatches(msg) {
    const api = shared();
    if (!world || world.worldGen !== msg.worldGen) {
      scope.postMessage({type: "stale", worldGen: msg.worldGen, bakeSeq: msg.bakeSeq});
      return;
    }
    if (msg.rulesUpdate) {
      world.volcanoFeatures = new Set(msg.rulesUpdate.volcanoFeatures || []);
      world.naturalWonderFeatures = new Set(msg.rulesUpdate.naturalWonderFeatures || []);
      world.buildingSpecs = msg.rulesUpdate.buildingSpecs || null;
      world.rulesVersion = msg.rulesUpdate.rulesVersion || (world.rulesVersion + 1);
      world.markState = null;
    }

    let hadFullTiles = false;
    let changedIndices = null;
    if (Array.isArray(msg.fullTiles)) {
      hadFullTiles = true;
      world.tiles = msg.fullTiles.slice();
      world.tmap.clear();
      for (let i = 0; i < world.tiles.length; i++) {
        const tile = world.tiles[i];
        if (tile && tile.pos) world.tmap.set(api.key(tile.pos), tile);
      }
      world.markState = null;
    } else if (Array.isArray(msg.tileDelta)) {
      if (Array.isArray(msg.tilesAdded) && msg.tilesAdded.length) {
        world.tiles = api.withGaps(world.tiles, msg.tilesAdded);
      }
      let indexed = true;
      const dirty = [];
      for (let i = 0; i < msg.tileDelta.length; i++) {
        const entry = msg.tileDelta[i];
        if (entry.length === 2) {
          indexed = false;
          const [tileKey, tile] = entry;
          if (tile) world.tmap.set(tileKey, tile);
          else world.tmap.delete(tileKey);
          continue;
        }
        const [idx, tileKey, tile, oldKey] = entry;
        if (oldKey && oldKey !== tileKey) world.tmap.delete(oldKey);
        world.tiles[idx] = tile;
        if (tile && tileKey) world.tmap.set(tileKey, tile);
        else if (tileKey) world.tmap.delete(tileKey);
        dirty.push(idx);
      }
      if (indexed) changedIndices = dirty;
      else world.markState = null;
    } else {
      changedIndices = [];
    }

    const paintEnv = makePaintEnv(msg);
    const markResult = computeWorkerMarkPayload(api, msg, paintEnv, changedIndices, hadFullTiles);
    const patches = msg.patches || [];
    const mode = msg.mode || (msg.whole ? "whole" : "patches");

    if (!patches.length) {
      scope.postMessage({
        type: "baked",
        worldGen: msg.worldGen,
        bakeSeq: msg.bakeSeq,
        whole: Boolean(msg.whole),
        mode,
        bitmaps: [],
        placements: [],
        sheetWidth: 0,
        sheetHeight: 0,
        markResult,
      });
      return;
    }

    const size = msg.size;
    const k = msg.k;

    if (msg.whole) {
      const bitmaps = [];
      const placements = [];
      for (let i = 0; i < patches.length; i++) {
        const patch = patches[i];
        ensureSheet(size, size);
        if (sheet.width !== size || sheet.height !== size) {
          sheet.width = size;
          sheet.height = size;
        }
        sheetCtx.setTransform(1, 0, 0, 1, 0, 0);
        sheetCtx.globalAlpha = 1;
        sheetCtx.clearRect(0, 0, size, size);
        sheetCtx.save();
        sheetCtx.setTransform(k, 0, 0, k, size / 2, size / 2);
        const geometry = getFaceGeometry(patch.face, paintEnv.radius);
        const entries = api.selectFaceEntries(geometry, world.cellKeys, world.tmap, null);
        api.paintGround(sheetCtx, entries, paintEnv);
        sheetCtx.restore();
        const bitmap = sheet.transferToImageBitmap();
        placements.push({
          face: patch.face,
          wholeFace: true,
          x: 0,
          y: 0,
          width: size,
          height: size,
          rect: {x0: 0, y0: 0, x1: size, y1: size},
          patchIndex: patch.patchIndex !== undefined ? patch.patchIndex : i,
          bitmapIndex: bitmaps.length,
        });
        bitmaps.push(bitmap);
      }
      shrinkOversizedSheet(api.PLANET_GPU_MAP_SHEET);
      scope.postMessage({
        type: "baked",
        worldGen: msg.worldGen,
        bakeSeq: msg.bakeSeq,
        whole: true,
        mode,
        bitmaps,
        placements,
        sheetWidth: size,
        sheetHeight: size,
        markResult,
      }, bitmaps);
      return;
    }

    const {wide, tall, packed} = api.layoutPatchSheet(patches, api.PLANET_GPU_MAP_SHEET);
    ensureSheet(wide, tall);
    api.paintPatchSheet(
      sheetCtx,
      packed,
      size,
      k,
      paintEnv,
      face => getFaceGeometry(face, paintEnv.radius),
      world.cellKeys,
      world.tmap,
      sheet.width,
      sheet.height
    );
    const bitmap = sheet.transferToImageBitmap();
    const placements = packed.map(p => ({
      face: p.face,
      rect: p.rect,
      x: p.x,
      y: p.y,
      width: p.width,
      height: p.height,
      at: p.at || null,
      patchIndex: p.patchIndex,
      wholeFace: false,
      bitmapIndex: 0,
    }));
    shrinkOversizedSheet(api.PLANET_GPU_MAP_SHEET);
    scope.postMessage({
      type: "baked",
      worldGen: msg.worldGen,
      bakeSeq: msg.bakeSeq,
      whole: false,
      mode,
      bitmaps: [bitmap],
      placements,
      sheetWidth: wide,
      sheetHeight: tall,
      markResult,
    }, [bitmap]);
  }

  scope.onmessage = function onWorkerMessage(event) {
    const msg = event && event.data;
    if (!msg || typeof msg.type !== "string") return;
    try {
      switch (msg.type) {
        case "init": handleInit(msg); break;
        case "initWorld": handleInitWorld(msg); break;
        case "bakePatches": handleBakePatches(msg); break;
        case "buildMiniLook": handleBuildMiniLook(msg); break;
        case "resetWorld": handleResetWorld(msg); break;
        case "dispose":
          world = null;
          releaseCanvas();
          if (typeof scope.close === "function") scope.close();
          break;
        default:
          break;
      }
    } catch (err) {
      scope.postMessage({
        type: "error",
        worldGen: msg.worldGen,
        bakeSeq: msg.bakeSeq,
        message: err && err.message ? String(err.message) : String(err),
      });
    }
  };
})(self);
