"use strict";
// Dedicated Web Worker for Stage 1 off-main-thread globe ground-patch baking
// (behind `?worker-bake=1`, docs/VIEWER_SMOOTHNESS.md).
//
// Holds cell topology once per world (`initWorld`), applies incremental slim
// tile deltas (`bakePatches`), paints dirty patches onto one reusable
// `OffscreenCanvas` sheet (1 MB steady state at 512x512; shrunk on world end),
// and transfers `ImageBitmap` back to the main thread for `texSubImage2D`.
(function initGroundBakeWorker(scope) {
  let world = null;
  let sheet = null;
  let sheetCtx = null;
  let falloutGlow = null;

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
  }

  function ensureSheet(width, height) {
    if (!sheet) {
      sheet = new OffscreenCanvas(width, height);
      sheetCtx = sheet.getContext("2d");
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
        whole: Boolean(msg.whole),
        bitmaps: [],
        placements: [],
        sheetWidth: 0,
        sheetHeight: 0,
      });
      return;
    }

    const paintEnv = makePaintEnv(msg);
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
        bitmaps,
        placements,
        sheetWidth: size,
        sheetHeight: size,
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
      wholeFace: false,
      bitmapIndex: 0,
    }));
    shrinkOversizedSheet(api.PLANET_GPU_MAP_SHEET);
    scope.postMessage({
      type: "baked",
      worldGen: msg.worldGen,
      bakeSeq: msg.bakeSeq,
      whole: false,
      bitmaps: [bitmap],
      placements,
      sheetWidth: wide,
      sheetHeight: tall,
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
