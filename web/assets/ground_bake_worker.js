"use strict";
// Dedicated Web Worker for Stage 1 off-main-thread globe ground-patch baking
// (behind `?worker-bake=1`, docs/VIEWER_SMOOTHNESS.md).
//
// Holds cell topology once per world (`initWorld`), applies incremental slim
// tile deltas (`bakePatches`), paints dirty patches onto one reusable
// `OffscreenCanvas` sheet (1 MB steady state at 512x512; shrunk on world end),
// and hands the page their pixels, ready for `texSubImage2D`. Not a picture of
// the sheet: a browser converts the whole of one for every patch cut from it.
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
    const tiles = msg.tiles || [];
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
      tmap,
      volcanoFeatures: new Set(msg.volcanoFeatures || []),
      geomRadius: NaN,
      faceGeoms: [],
    };
    shrinkOversizedSheet(api.PLANET_GPU_MAP_SHEET);
    scope.postMessage({type: "worldReady", worldGen: msg.worldGen});
  }

  function handleResetWorld(msg) {
    world = null;
    releaseCanvas();
    scope.postMessage({type: "worldReset", worldGen: msg.worldGen, memoryReleased: true});
  }

  function handleBakePatches(msg) {
    const api = shared();
    if (!world || world.worldGen !== msg.worldGen) {
      scope.postMessage({type: "stale", worldGen: msg.worldGen, bakeSeq: msg.bakeSeq});
      return;
    }
    if (Array.isArray(msg.fullTiles)) {
      world.tmap.clear();
      for (let i = 0; i < msg.fullTiles.length; i++) {
        const tile = msg.fullTiles[i];
        if (tile && tile.pos) world.tmap.set(api.key(tile.pos), tile);
      }
    } else if (Array.isArray(msg.tileDelta)) {
      for (let i = 0; i < msg.tileDelta.length; i++) {
        const [tileKey, tile] = msg.tileDelta[i];
        if (tile) world.tmap.set(tileKey, tile);
        else world.tmap.delete(tileKey);
      }
    }

    const patches = msg.patches || [];
    if (!patches.length) {
      scope.postMessage({
        type: "baked",
        worldGen: msg.worldGen,
        bakeSeq: msg.bakeSeq,
        placements: [],
        pixels: new Uint8Array(0),
        wide: 0,
      });
      return;
    }

    const paintEnv = makePaintEnv(msg);
    const size = msg.size;
    const k = msg.k;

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
    const {data} = sheetCtx.getImageData(0, 0, wide, tall), pixels = new Uint8Array(data.buffer);
    // A texture's colours are multiplied by how opaque they are.
    for (let i = 3; i < pixels.length; i += 4) {
      const alpha = pixels[i];
      if (alpha === 255) continue;
      for (let c = i - 3; c < i; c++) pixels[c] = (pixels[c] * alpha + 127) / 255;
    }
    const placements = packed.map(({face, rect, x, y, width, height}) => ({face, rect, x, y, width, height}));
    shrinkOversizedSheet(api.PLANET_GPU_MAP_SHEET);
    scope.postMessage({type: "baked", worldGen: msg.worldGen, bakeSeq: msg.bakeSeq, placements, pixels, wide}, [pixels.buffer]);
  }

  scope.onmessage = function onWorkerMessage(event) {
    const msg = event && event.data;
    if (!msg || typeof msg.type !== "string") return;
    try {
      switch (msg.type) {
        case "init": handleInit(msg); break;
        case "initWorld": handleInitWorld(msg); break;
        case "bakePatches": handleBakePatches(msg); break;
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
