# Viewer smoothness on civvis.ai

Operator, 2026-11-28: "get www.civvis.ai running very smooth and fast. low load
times. smooth, consistent performance. clean and fast." This note records where
the published viewer stands, what made it so, how it was measured, and the plan
for the one shortfall left: a hitch per turn on slow hardware. The operator's
call on that, 2026-11-29: stop here and keep the plan for later.

## Where it stands

Production `www.civvis.ai`, build `81450a4f5`, headless Chrome with the Metal
GPU on an M4 MacBook Air, 1440×900, the exhibition at its default Max speed:

| | 2026-11-28, before | 2026-11-29, after |
|---|---|---|
| frames per second | 44.6 | 59.2 (59.7 on a return visit) |
| 99th-percentile frame interval | 67 ms | 16.8 ms |
| frames over 50 ms in 40 s | 29 | 1, during the load |
| first world drawn | 1.06 s | 0.63 s (0.49 s on a return visit) |
| first contentful paint | 0.44 s | 0.35 s |
| layout shift (CLS, max 5 s window) | 0.095-0.147 | 0.012 (0.007 in the first 2.5 s) |

A slower laptop, emulated by running the tab on the M4's efficiency cores (see
"Measuring"), at DPR 2:

| | before | after |
|---|---|---|
| page main-thread task time | ~690 ms/s | ~465 ms/s |
| 99th-percentile frame interval | ~83 ms | 50-67 ms |
| frames over 50 ms in 15-18 s | ~27-32 | 7 late in a game, ~27 in the busiest mid-game stretch |

Between turns such a machine holds 16.7 ms frames. What is left is **one 50-80
ms frame per turn**, the turn's own paint (below).

## What changed, and why

Each PR's body has its measurements; the rules live in
`web/assets/app_setup.js` under `// ---- ` headings, and
`beta/frame_budget_test.py` runs each of them in node as it ships.

- **#6124: the GPU process was the bottleneck.** A Chrome trace showed
  `CrGpuMain` 74% busy while the page's thread was ~45%. Knocking out one draw
  layer at a time found it: `cx.shadowBlur = 7` around every major city's
  `drawCityIcon` on the globe, about 200 Gaussian blurs a frame. The glow is now
  one cached sprite per owner and size (`drawCityIconGlow`). The same PR:
  - stops stroking health figures smaller than 6 device pixels (they were 0.3-2.7 px smudges);
  - keeps `observedFrameRect` for up to 250 ms (it forced a layout every frame);
  - gives the fitted map area's top edge 24 px of slack within a world (the standings' wobble resized both canvases);
  - restarts the chart's clock with the turn's paint.
- **#6139: the exhibition's first load stopped jumping.** The stage is laid out
  but unseen until its first world is drawn and settled (`exhibition-boot` /
  `stage-settled`). The deck's Pause / Restart row is reserved unseen. The text
  fitter skips rules anchored to other panels. The standings' identity bias is
  read once per band.
- **#6144: two per-frame costs on slow laptops.**
  - Movement tails made ~200 `createLinearGradient`s a frame. Making them, not drawing with them, was the cost. Each route is now stroked in its own similarity frame, so one gradient per colour serves every route.
  - The turn gauge's `--rise` transition restyled the gauge every frame at Max speed, where the glide never finishes. It steps while turns come faster than the glide (`html.turns-quick`).
- **#6147: the masthead's reflow after first paint.** `#headlinks` was un-hidden
  at `DOMContentLoaded`, and the deck's `data-type-size` band was set only by
  the fitter's ResizeObserver. Both are now set by inline scripts as the markup
  is parsed. Two per-turn lookups reuse what the frame already has.
- **#6151: the victory tracker hopped.** The planner priced Score on alternate
  turns, and an unpriced road yields to every priced one. A road's last priced
  estimate now holds for three turns (`victoryRoadTurns`).

Looked at and left alone, with the reason:

- the GPU map bake is incremental and cheap per frame (one whole re-bake in 20 s; per-turn patches ~0.2 ms on an M4);
- the minimap re-centres on the camera, so its projection cannot be cached;
- the column grips draw the standings' visible seams and must stay placed;
- `render`'s `TMAP` line is pinned by `src/server/tests.rs`.

## Measuring

The harness lived on the Mac it was built on (`~/civvis-proxy-runs/smooth/`,
README there). It is not in the tree; the method is what matters:

- **A/B without building the engine.** A small local proxy serves
  `https://civvis.ai/test/` unchanged except `/test/assets/*.js` (and, for HTML
  changes, the deployed page with the change's hunks applied). Both arms are
  minified exactly as `beta/publish.sh` does, and the baseline is byte-identical
  to the deployed `/test/assets/app.js`. Pin the world with `?game=132624161`
  (a baked opening: about turn 60 to 135) and alternate the arms: sibling
  sessions load this Mac, so absolute numbers drift.
- **What to read.** Use `Performance.getMetrics` deltas (TaskDuration,
  ScriptDuration, LayoutDuration, RecalcStyleDuration) as ms per s. Read
  per-process CPU from `ps` (the GPU process is where #6124's problem lived),
  rAF intervals, and long tasks. Use `Profiler` CPU profiles and Chrome traces
  with `devtools.timeline.stack` and `invalidationTracking` for forced layouts.
- **A slow laptop.** `Emulation.setCPUThrottlingRate` throttles the page but
  not its workers ("only supported for pages, not workers"), so the engine
  keeps the M4's speed and a 4× "slow page" gets 4× too many turns. Instead run
  `taskpolicy -b -p <pid>` on the tab's renderer processes: page and engine both
  move to the efficiency cores, as on an older machine. Pausing the game
  (`--pause`) isolates the per-frame cost from the per-turn cost.
- **Knock-outs** find what a cost is: replace one draw function with a no-op on
  arm B after warm-up and read the GPU process's CPU and the page's task time.
- **Layout shift** comes from `PerformanceObserver('layout-shift')` with its
  sources. To see the published-site masthead (shown only on civvis.ai and
  pages.dev hosts) on the local proxy, start Chrome with
  `--host-resolver-rules="MAP civvis.ai 127.0.0.1"` and open
  `http://civvis.ai:<port>/test/`.

## The per-turn hitch on slow hardware, and the plan

A turn's paint is one `render(st)` inside one animation frame: it writes the
map, the GPU textures, the standings, the minimap and the deck. The operator's
rule: every turn gets a complete frame with all of them showing that turn
(`render`, "Martin-required complete frame"). At Blitz and slower paces every
seat's move is such a frame (`advance_one_frame` in `src/wasm.rs`).

On the efficiency cores, late in a game, that paint is ~80 ms. The work is
flat; no single piece is over 7%. The largest parts:

| part | ms per turn |
|---|---|
| the map draw | ~31 |
| ...of which the GPU map update | ~23 |
| ......repainting dirty cells into the cube faces (`planetGpuMapPaintGround`) | ~11 |
| ......mark keys and atlas (`planetGpuMapMarks`) | ~7 |
| the standings (`drawPlayerHud`: markup patch, column grips, tracker fit) | ~17 |
| the minimap | ~10 |
| `animateDiff` | ~6 |
| the deck | ~4 |

Trimming pieces cannot take an 80 ms paint under a 16.7 ms frame. Doing that
means taking the painting off the main thread.

**Plan (not started).** Each stage goes behind a URL flag, is verified on
`/test` with the harness above, and is promoted only when the complete-frame
rule holds:

1. **GPU map bake in a worker.** `planetGpuMapPaintGround` and its painters
   (`drawPlanetGroundWash`, `drawPlanetSurveyGrid`, `drawPlanetFrontiers`,
   cliffs, roads, rivers, coastlines, fallout) run against
   `OffscreenCanvas` face and patch canvases in a dedicated worker. They get the
   turn's tiles (the delta `adoptTiles` already has) and the planet's cell
   geometry once per world, and send back `ImageBitmap` patches. The main thread
   uploads them with `texSubImage2D`.
   - Keeping the frame complete: the turn's `render` waits to present until
     the patches for that turn are back. It holds the previous frame, a pending
     turn is not acknowledged (`paintedQuery`), and the engine waits as it
     already does for a slow paint. So the turn appears whole, a little later,
     instead of freezing the globe while it is painted.
   - These painters reassign the global `cx` and read globals (`state`,
     `PLANET`, colours). They must be made pure over their inputs first. That
     refactor is most of the work.
2. **Mark keys in the same worker** (`planetGpuMapMarkKeys`): a pure function
   of the tiles and the view.
3. **The standings and the minimap.** The minimap can draw into an
   `OffscreenCanvas` in the worker the same way. The standings are DOM and stay
   on the main thread. Their cost (~17 ms on the efficiency cores) is mostly the
   markup patch and three forced layouts, and is the next target after 1-2.
4. **The 2D overlay** (units, cities, labels, tails) is per frame, not per turn.
   On the efficiency cores it is ~10 ms a frame and fits a frame. It moves last,
   if at all: it reads the camera every frame, so it would need the camera
   mirrored into the worker.

Memory (standing rule since 2026-11-23: size for an 8 GB laptop): the worker
holds a second copy of the cube faces (6 × faceSize² × 4 bytes; 6 MB at 512,
24 MB at 1024) plus the tiles. Budget it, and release it when a world ends.

Alternatives considered and set aside on 2026-11-29:

- Pacing Max speed on slow machines: fewer hitches a second, same hitch.
- Letting the standings or minimap trail the map by a frame on slow machines: breaks the complete-frame rule.
- Letting the 2D ink lag the turning globe: the globe's surface moves 0.8-1.6 device px a frame at the default spin, enough for units to shimmer against the borders.
