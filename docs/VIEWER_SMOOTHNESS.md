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
(`render`, "Operator-required complete frame"). At Blitz and slower paces every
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

**Plan.** Each stage goes behind a URL flag, is verified on `/test` with the
harness above, and is promoted only when the complete-frame rule holds:

1. **GPU map bake in a worker (done for what a turn changes, and on by itself on
   a lean page).** `planetGpuMapPaintGround` and its painters
   (`drawPlanetGroundWash`, `drawPlanetSurveyGrid`, `drawPlanetFrontiers`,
   cliffs, roads, rivers, coastlines, fallout) run in a worker
   (`web/assets/ground_bake_worker.js`) with the painters of
   `web/assets/ground_bake_shared.js`. It gets the planet's cells once a world,
   the changed tiles and squares every turn, and gives back a picture of them and
   the keys of the marks. See "The ground is painted in a worker, beside the page".
   - Keeping the frame complete: the turn's `render` waits to present until
     the patches for that turn are back. It holds the previous frame, a pending
     turn is not acknowledged (`paintedQuery`), and the engine waits as it
     already does for a slow paint. So the turn appears whole, a little later,
     instead of freezing the globe while it is painted.
   - These painters reassign the global `cx` and read globals (`state`,
     `PLANET`, colours). They must be made pure over their inputs first. That
     refactor is most of the work.
2. **Mark keys in the same worker (done, the same section):**
   `planetGpuMapMarkKeys` and close-up squares are made in the same round-trip.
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

### The ground's patches, painted on one sheet (2026-12-22)

On a lean page with the processor held to a quarter, the ground's part of a
turn (`planetGpuMapBakeLines`) was 30-34 ms of a 71-78 ms paint, and only 6 of
those were the painting. A turn has about six patches. Each was painted on the
same canvas, resized to it first, so each made a canvas and threw one away
(5.5 ms), and each upload took a picture of that canvas, which is when a
canvas kept in memory is drawn at all (14 ms).

- A turn's patches are now painted side by side on one sheet that keeps its
  size (512 px square, 1 MB, more only for a turn that needs it), and uploaded
  from their places on it. One picture serves them all.
- A patch reached a whole cell past the cells that changed. Their ink does
  not: whole faces painted at each of 512 repaints, in two worlds at three
  sizes, and compared with the repaint before, had 98.6-99.2% of the changed
  pixels within a tenth of a cell of a changed cell. The rest are not ink: they
  lie at every distance up to eleven cells, where nothing changed, and are the
  smoothing below. The reach is now a quarter of a cell.

| processor held to a quarter, alternate turns of one page | the ground, before | now | the whole turn, before | now |
|---|---|---|---|---|
| lean, 1366x768 | 30.4 ms | 10.0 ms | 71.5 ms | 49.0 ms |
| lean, 1920x1080 at 1.25 | 48.1 ms | 15.9 ms | 100.7 ms | 69.1 ms |
| full effects, 1366x768 | 8.5 ms | 3.4 ms | 53.7 ms | 48.8 ms |

The texture was read back every fourth turn and compared with whole faces
painted afresh. It differs from them as it did before, in the softness of
some border edges (a browser smooths a short path and a long one by two
methods): 0.13% of the ink by more than 16 levels of 255, against 0.05%, the
worst pixel by 170 against 168, and no line missing in either.

### A finished world is painted once (2026-12-22)

A paused world stopped being painted again for every poll on 2026-12-05. A
finished one did not: the count to the next game runs, so no two answers were
the same, and under the result card the page painted the globe, the chart and
every panel again as fast as it could ask. Of 87 such paints read field by
field, 86 brought the count and nothing else.

- `heldFinishedWorld` lets such an answer move the count and nothing more. One
  that brings anything else (a pause, Last civ standing, another seat to watch as,
  a tile, a thought) is painted as before.
- The page then waits 200 ms before it asks again, or to the end of the count
  if that is sooner, so the next game opens when it always did.

| the 5 s result, lean, processor held to a quarter | before | now |
|---|---|---|
| whole paints | 94 | 2 |
| time in them | 2,983 ms | 239 ms |
| polls | 96 | 25 |
| frames a second | 38.5 | 56.9 |
| result shown to next game's first paint | 5.22 s | 5.29 s |

Set aside the same day: the four places a turn makes the browser lay the page
out (`turnPlateMaxWidth`, `drawSide`'s scroll position, the tracker's names,
`syncPlayerHudShedColumns`), 9 ms of a 72 ms turn. Answering the first three
from memory moved the layout to the next reader and saved nothing (a median of
72.6 ms a turn before, 74.1 after, alternate turns). It pays only if every read
of a turn comes before its first write.

### A turn draws only what shows (2026-12-22)

With the two changes above in place, three parts of a turn's paint still did
work nobody could see.

- **Borders.** Every edge of a border was a line of its own with two round
  ends, three times over (keyline and two lanes), and the ends were most of
  what the canvas had to fill: 4.5 of the 6.9 ms its patches took to be drawn.
  Edges that meet are now one line (`planetFrontierRuns`). A round join covers
  what two round ends at one point do: of 492,096 inked pixels 0.6% differ by
  more than 16 levels of 255 and 36 by more than 64, all of them edge softness.
- **The minimap.** It drew 3,220 cells one by one. About 490 lie off the
  square, which holds four fifths of the world, and about 1,220 are one colour,
  open sea. The first are left out and the second are laid under the rest at
  one stroke.
  Later the same day the rest stopped being drawn cell by cell: half their
  sides lie between two cells of one colour, so each colour is drawn as the
  outlines of its patches (`planetMiniPatchPath`), and one pass over the
  corners says which cells are on the square. With the browser's drawing
  counted, the minimap takes 8.9 ms of a turn where it took 10.4 (lean) and
  8.8 where it took 9.9 (full effects), processor held to a quarter. 0.004% of
  its pixels differ by more than 16 levels of 255, none by more than 37.
- **Empire names.** Every territory was found again each turn to place them.
  Some border moves on nearly every turn (154 of 159), but one empire's or two,
  so a spectator's page keeps the rest (`planetEmpireLabelSpots`). 182 turns
  gave the same names in the same places.

| processor held to a quarter, alternate turns of one page | the whole turn, before | now |
|---|---|---|
| lean, 1366x768 | 53.3 ms | 49.0 ms |
| lean, 1920x1080 at 1.25 | 74.4 ms | 68.1 ms |
| full effects, 1366x768 | 47.5 ms | 43.6 ms |

Set aside the same day: keeping the minimap's picture from turn to turn. A turn
changes a median of 7 of its cells, but the turning globe moves the chart by
1.3 px a turn and by 4.7 at most, so a kept picture would jump.

### The panels write only what changed (2026-12-22)

The standings and the victory tracker are some 75 KB of markup a turn, 3,000
tags and runs of text, of which a turn changes about 200 and their shape on one
turn in fifty. All of it was read as HTML to find those.

- `hudWriteChanges` compares the markup with the markup before it, as text, and
  writes the differences to the nodes they name. A part with a `data-key` keeps
  its node and follows its key. A change it cannot carry (another shape, a
  menu, a node somebody else replaced) goes to the parsed patch, whole, as
  before: one row in ten, mostly a mark that comes or goes. The panels' own
  patch takes 3.7 ms a turn where it took 8.5.
- The Pause button's label was written again every turn with the words it had,
  and each write had the whole side panel scanned for type to fit. It is
  written when it changes.
- Rows changing places in the victory paths woke the type fitter for the
  tracker, which sizes nothing in them (`hudOutsideTheFitter`).

| processor held to a quarter, alternate turns of one page, type fitting and layout included | before | now |
|---|---|---|
| lean, 1366x768 | 57.1 ms | 46.2 ms |
| lean, another world | 55.3 ms | 47.9 ms |
| lean, 1920x1080 at 1.25 | 80.6 ms | 68.8 ms |
| full effects, 1366x768 | 52.7 ms | 41.9 ms |

Every panel written this way was compared with its markup parsed afresh, on
every turn of two worlds and through sorting, folding, locking a row, opening
its cities and changing the speed. They were the same but for what the page's
own scripts add (a grip's reading, a held row's pin), which is now left alone
where every turn took it off and put it back.

Set aside the same day: putting every layout read of a turn before its first
write. With all of them answered from memory a turn took 45.0 ms where it took
47.6, so that is the most a rewrite of both panels could save.

Alternatives considered and set aside on 2026-11-29:

- Pacing Max speed on slow machines: fewer hitches a second, same hitch.
- Letting the standings or minimap trail the map by a frame on slow machines: breaks the complete-frame rule.
- Letting the 2D ink lag the turning globe: the globe's surface moves 0.8-1.6 device px a frame at the default spin, enough for units to shimmer against the borders.

### The page's code compiles while it downloads (2026-12-22)

A browser compiles a script's functions one at a time, on the page's own
thread, the first time each is called. A visit's first world calls 1,250 of
them, nearly all inside the freeze in which that world is drawn. The first line
of every script the page names is now `//# allFunctionsCalledOnLoad`, put there
by `beta/publish.sh` after the minifier: Chrome (136 and on) then compiles the
whole script on another thread while it comes in. Other browsers read a comment.

| thread, at full speed | before | after |
|---|---|---|
| the page's own | 38 ms | 7 ms |
| the background's (parsing and compiling) | 45 ms | 66 ms |

So the work is about the same in all, and none of it is hidden from a slow
computer: its page thread is spared four times 31 ms and its background thread
is asked for four times 21 while the download is still arriving.

The published scripts from a local copy of `/test`, processor held to a quarter,
the browser closed and opened again between visits, six visits of each in turn:

| | before | after |
|---|---|---|
| longest freeze of the visit | 781 ms | 710 ms |
| all long tasks | 1,574 ms | 1,467 ms |
| first world | 1,448 ms | 1,369 ms |

The first visit and the five after it all gained. Those runs had the line on
the three largest scripts; five visits of each with it on all of them measured
the same, and all of them is the simpler rule. The memory the page's code
takes did not grow by anything these runs could tell. `app_debugger.js`, which
the page writes a tag for only on the pages that run it, is left as it was.

The engine has the same cost and no such line. A first visit compiles 4,700 of
its functions as they are called, 186 ms on the engine's thread at full speed,
most of it before the first world. WebAssembly's hint for it
(`metadata.code.compilation_priority`) is still behind an experiment flag in
Chrome 157.

### The globe's programs are ready before its first world (2026-12-22)

The globe is drawn by two programs. A browser compiles one when it is linked,
and the graphics driver makes the rest of it at the first draw that uses it. On
the 4 GB laptop below, a world opened in a page that had already drawn one
waited 20 to 68 ms for the graphics process after its first frame, and a page's
very first world 180 to 320, once 728: that difference is the driver's part, and the link
is another 180 to 300. The deck already linked both ahead of the globe
("compile while the first world's panels are drawn", `app_setup.js`), but the
panels take less time than they did, and nothing had drawn with them.

The page's first script does both now (`PLANET_GPU_EARLY`, `app_palette.js`),
while `app.js` is still on its way: it makes the globe's own surface, one pixel
large, links the two programs there, asks every 25 ms whether they are done
(`COMPLETION_STATUS_KHR`, which does not wait) and draws once with each.
`createPlanetGpu` takes the surface over. A page with no such surface (opened
in the background, or `?map=canvas`) links from the deck as before, and makes
the first draw as the globe's resources are made, so that the driver works
while the page paints the ground.

The site's own opening world at 1511 x 772, whole globe, with the page's own
surface, hand-over and painters on a bench page, and 130 ms of nothing for the
panels; a new browser each time, old and new in turn:

| the first world's frame, without the panels | before (8 runs) | after (7 runs) |
|---|---|---|
| median | 1,100 ms | 624 ms |
| all | 826 to 1,747 | 591 to 960 |

The early start holds the page for 50 to 157 ms, nearly all of it the making of
the surface, which the first render paid for before; the draw holds it for 5 to
8, and came 350 to 560 after the start. An old boot profile of this laptop has
1.8 s between that script and the globe's first frame. The picture is the same
to the last bit. A whole visit was not measured.

Tried on the way: compiling them in a worker on a surface of its own. The link
was then found in the browser's cache in some runs and not in others (it lets
go of that cache when memory is short), and the driver's part was only kept
while the worker's own programs lived.

## The overlay's programs are ready too (2026-12-22)

A lean page draws flags, badges, trails and the globe's rim with three more
programs, and each held the graphics process at its own first draw, all three
in the one frame that first used them. `PLANET_GPU_EARLY` now makes them as
well, on a lean page only, once the globe's two are done: linked, then drawn
with once each (`planetGpuOverlayFirstDraws`), one at a time, the next only when
a fence says the last is finished. A globe that takes the surface meanwhile goes
on from there, one a frame; until all three are done its canvas paints that ink,
as it did while they compiled.

The wait at the first real use, on the 4 GB laptop, 1511 x 772, a bench page, a
new browser each time:

| | before (5 runs) | after (8 runs) |
|---|---|---|
| flags and badges | 66 to 240 ms | 1 to 5 ms, once 118 |
| trails | 62 to 81 ms | 6 to 15 ms |
| rim | 37 to 57 ms | 11 to 18 ms |

The three draws are done 226 to 410 ms after the programs have linked. The
rectangles have no size, but the viewport they are divided by has to be set:
0 / 0 is a place of the driver's choosing.

## The first standings were built twice (2026-12-25)

The longest a slow page stands still in a whole visit is when it draws its first
world: the map, the minimap and every panel, one after the other, before the
page shows any of it. Two things in and after it were done as they never are
again later.

**The first table was seated without its widths.** What a table of rated players
needs for its names and its ratings is measured on the table itself
(`syncRatedPlayerFloors`). The first one was therefore built with two columns
too many, measured, and built again, on every visit and at each window size
tried (1280 to 1920 pixels wide). The two widths came out the same in each,
137 and 48 pixels, so the first table opens on them (`openRatedPlayerFloors`).
The first is 143 since a version reads `20261224` and not `26-12-24`, in digits
of one width: in the typeface's own the same name took 136 to 144 by its date.
They are still measured, and a table whose names are wider, in another system's
typeface for one, is built again as before.

**The second turn was drawn in one piece.** A slow page draws a turn in two or
three pictures, by what the turn before it cost, and after the first world no
turn had been timed. The first world is now timed like any other new world.

Loaded at the same moment in two browsers, slowed from the start:

| speed | the first world is shown, before / after | sooner in |
|---|---|---|
| 1/4 | 1,674 / 1,619 ms | 12 of 16 |
| 1/8, lean page | 2,593 / 2,439 ms | 8 of 8 |

| speed | longest pause in the two seconds after it | shorter in |
|---|---|---|
| full | 44 / 41 ms | 5 of 6 |
| 1/2 | 77 / 52 ms | 5 of 6 |
| 1/4, eight players | 184 / 115 ms | 6 of 6 |
| 1/8, lean page | 284 / 200 ms | 4 of 4 |

Turns and pictures in those two seconds are as many as before.

*Tried and left out:* the first world without its panels, and those in the next
two pictures. The world came no sooner and the whole page 0.2 s later (1/4
speed), since the browser lays the page out for whichever panel asks first.

*A trap in measuring:* a trace that notes who asked for each layout showed 65 ms
for a style pass over 16 elements. The time was the browser counting the lines
of `app.js` to name the first caller; without the call stacks it is not there.

## Every page stamps its flags (2026-12-22)

A lean page has stamped its unit flags from one sheet of pictures since
2026-12-07. Every other page still painted each flag on every frame: two
outlines, the plate, and an icon out of a small canvas of its own, brought down
from 64 pixels to about ten. A page is only found slow under 40 frames a second,
so a computer that held 45 was never helped.

200 units on a turning globe of 330 px, by the page's own painters and with its
own art, 1280 x 720 at 1.25 pixels to one, on the 4 GB laptop; a bench page, each
arm twice in a run and the runs in both orders:

| arm | graphics ms a frame over an empty page | frames a second | script ms |
|---|---|---|---|
| painted each frame | +24.8 and +20.6 | 28 to 45 | 4.5 to 7.6 |
| stamped, as a page that is not lean now does | +2.5 and +3.7 | 60 | 2.7 to 3.7 |

A lean page's pictures would not do. They are up to a quarter larger than the
flag, and stamped off the pixel grid they dim its outline. So these are made 1.8
times finer, on a ladder of steps of 1.118, with the outline as wide as the
middle of a step wants. How far each way is from the same flags painted at three
or four times the resolution and averaged down (mean difference of 255, then the
share of inked pixels more than 64 away; the lean page's column is from another
run, over three views and not two):

| pixels to one, flag radius | painted | a lean page's | twice as fine, steps of 1.25 | as shipped |
|---|---|---|---|---|
| 1, 6 px | 12.3, 2.6% | 18.2, 2.4% | 10.8, 1.1% | 9.0, 0.7% |
| 1, 9 px | 9.9, 1.5% | 15.7, 1.9% | 8.3, 0.3% | 7.6, 0.3% |
| 1.25, 9 px | 8.4, 1.0% | 12.7, 0.7% | 7.3, 0.1% | 6.1, 0.1% |
| 1.5, 9 px | 7.0, 0.6% | 11.3, 0.3% | 7.6, 0.2% | 5.6, 0.1% |
| 2, 6 px | 6.7, 0.6% | 13.6, 1.9% | 10.8, 3.4% | 5.7, 0.0% |
| 2, 9 px | 5.0, 0.1% | 9.0, 0.3% | 4.7, 0.0% | 4.0, 0.0% |

Twice as fine on the old ladder looked right at one pixel to one and was worse
than painting at two: a picture can then be 2.5 times the flag, and a stamp takes
four pixels of it, so it steps over some. Keep the fineness times the step at
about two.

A picture larger than 128 pixels a side is not made and the flag is painted: a
globe seen that close has few flags on it. The sheet is the lean page's, 512
pixels a side at first and 2,048 at most (16 MB). A whole turn of the bench's
globe, 200 units nearly all of different kinds, grew it to that size and never
filled it. `?fx=full` paints every flag, to compare with. Lean pages are as
they were: the finer pictures take some six times the room.

Not measured: a whole game on the site.

## The smallest flags share a picture (2026-12-31)

With a seventh of an M5 Pro's speed the front page's thread is full, and the units are
nearly half of what a picture of the globe costs there. Two things in it repeated:

* **The page made 110 to 250 pictures of flags a second for some 250 units.** A globe
  that turns takes every unit from the middle to the limb, through each rung of the
  ladder, and each kind of unit had a picture on each rung. A quarter were for flags up
  to 1.6 pixels in radius, where the icon is a pixel or two. Those now show a warrior's
  icon (`UNIT_FLAG_SPECK`), and up to 1.26 the plain plate too (`UNIT_FLAG_DOT`).
* **Each unit's tile was looked up in every picture**, in two maps, by a string made for
  it. It is found once for a turn's list of units (`planetUnitGrounds`).

How far apart two such flags are, root mean square over the flag's pixels, out of 255,
for 137 types and 8 plates in six colours, the worse of a dark ground and a light one:

| radius, screen pixels | another type: median, 95% | another plate: median, most | the same flag 12% larger |
|---|---:|---:|---:|
| 1.00 | 0, 0 | 17, 25 | 26 |
| 1.25 | 0.2, 7 | 24, 34 | 29 |
| 1.56 | 13, 28 | 26, 51 | 31 |
| 1.95 | 34, 57 | 33, 57 | 35 |

A flag is stamped from a picture up to 12% larger than itself (25% on a lean page), so
the last column is a difference the page had already. At turn 120 of game 7, with the
camera held, 63 of 501,924 pixels of the map moved by more than 8 of 255 on a lean page
and 36 on a full one; two runs of the old page differed in none.

Old scripts and new on `/test`, game 7, both at once:

| | before | after |
|---|---:|---:|
| flag pictures made, turns 60 to 140, lean page (5 runs) | 1,083 to 1,231 | 824 to 834 |
| the same, full page (5 runs) | 1,676 to 1,724 | 1,334 to 1,356 |
| one draw of the map at turn 140, 700 in a row, lean page | 0.19 ms | 0.17 ms |
| a seventh of the speed, lean page: script a picture (6 pairs) | 16.5 ms | 15.6 ms |
| the same: pictures a second (more in 6 of 6) | 38.7 | 40.0 |

Turns a second were the same. Two leads that came to nothing: the width that
`turnPlateMaxWidth` reads each turn costs a layout that the next reader pays when it does
not; and a slow page may not draw its panels for some turns only, since every turn gets
its complete picture (`finishTurnPicture`).

## Writes that said nothing new woke the browser (2026-12-24)

A trace names the tasks a browser runs for itself, and one of them was the
dearest thing in a turn that nobody had written: `FormControlDidChange` in
Chrome's form tracker, 11 ms at a quarter speed on most turns. It answers a
script that sets a `<select>`, to a new choice or to the one it held, by reading
every control on the page, and this page has 465. Two pickers were set on every
turn to what they already said: "Watch as" and the map search. Three writers
now look first (`syncViewPlayer`, `syncMapSearchCivilizations` and, for the
debugger, `debugOfferAgents`), and the task is gone.

Two layouts a turn went with it, each of the whole page:

- `button.textContent = "Swap maps"` over the same words is a new text node.
  `setTextIfChanged` was there for this; five more writers use it now.
- The live clock's hundredths change with every painted frame, and printed text
  that changes is laid out from the document down. They have a sealed box of
  their own (`.live-fraction > span`: placed, `contain: layout size style`) over
  an unseen ".00" that keeps their width: 0.54 ms a time became 0.14.

Quarter speed, both pages at once, 6 pairs each, all one way: light effects
86.4 → 79.2 ms of page work a turn and 42.6 → 49.8 pictures a second; full
effects 72.2 → 66.0 ms and 46.0 → 53.0, with 7% more turns a second.

Tried and left: rows of the victory tracker that stay put while their contents
change places (−0.5 ms of 78).

To find the next one: count writes that change nothing (wrap the setters of
`textContent`, `innerHTML` and `HTMLSelectElement.value`, compare, note the
stack), and list a trace's `ThreadControllerImpl::RunTask` by `src_func`.

## A slow computer (2026-12-05)

Operator, 2026-12-05, from a 4 GB Windows on ARM laptop: "help optimize
www.civvis.ai and related pages for slower computers like this one." The
laptop is the measurement: a Snapdragon with eight Kryo cores, 3.7 GB of
memory, Adreno graphics (ANGLE on Direct3D 11), 1920x1200 at 125% (a
1536x960 window at a pixel ratio of 1.25), Edge. Everything above was
measured on Apple silicon, where the page's own thread is what runs out.
Here it is not.

### Where it stands

The head lane (`/test` at `1d942ef`) against the same lane with this
section's changes, each from a fresh profile with the site's files already
on the laptop (see "Measuring on Windows"), the exhibition at Max speed:

| | before | after |
|---|---|---|
| first world on screen, after the page is asked for | 12-15 s | 7.6-7.9 s |
| the longest task of the load | 9.2-11.5 s | 4.3-5.5 s |
| frames per second, playing (turns 20-60) | 6-10 | 16-21 |
| median frame, playing | 50-100 ms | 33-50 ms |
| frames per second, paused and turning | 12-16 | 35 |
| frames per second, paused and still | 37-44 | 58 |
| the page's thread, paused and still | 335 ms/s | 156 ms/s |
| the graphics process, paused and still | 23-37% of a core | 14% |

Those rows are the first sixty turns. Later, when a world has 160 to 200
units on it, the flags' sheet (below) is most of a further doubling in play:
8-12 frames a second with the flags painted and 15-25 with them stamped, at
turns 88-116, with another browser window busy on the same laptop.

It is not smooth yet. What is left is in "What a frame still costs here".

### What was wrong, and what changed

**The page was not the bottleneck and could not see what was.** Playing,
the page's thread was a third idle (`Profiler`: 36% idle, 15% in the
browser's own code) while frames came 6 to 10 a second. A trace showed the
browser's graphics process, which has one thread for all of it, 95-99% busy
(`CrGpuMain`), on two things: executing the 2D canvases' drawing
(`RasterDecoderImpl`: 5 to 19 ms to read a frame's operations and 30 to 45
to draw them, for about 620 operations that cost the page 17 ms to issue), and
composing the page (`FinishPaintRenderPass`, 5.8 passes a frame at 2.8 ms).
Every budget the viewer keeps (`drawCost`, `miniPaintCost`,
`animationPaintInterval`) is the script's own time, so none of them moved.

- **Lean effects** (`html.lean-fx`, `web/index.html`). The passes were the
  panels' `backdrop-filter` blurs (five on the exhibition: the standings,
  the tracker, the two control bars, the build tag) and the grain
  (`body::after`, a `mix-blend-mode` over the whole window at 3.5%), each
  redone on every frame the map under it moves. Paused and turning, the
  graphics process spent 60 ms a frame with them and 31-35 without. The
  head script sets `lean-fx` where `navigator.deviceMemory` is 4 or less,
  where the system asks for less transparency, or where the page measured
  itself slow within the week; `app_setup.js` ("A page that cannot hold its
  frame rate") measures it: two 3 s stretches running with half of their
  frames later than 25 ms, not counting the load's own; since 2026-12-24 also
  four with a fifth of them ("Which computers get the lean page"). `?fx=full` and
  `?fx=lean` decide by hand, and Display Settings, Performance options,
  says which it is and why.
- **The chart on a lean page follows a turning world once a second**
  (`miniTurningPaintInterval`, `app.js`). It followed about four times a
  second, bounded by a twentieth of the *script's* time, and every cell of
  it is a path the graphics process fills again: 26 frames a second for the
  map beside it with the chart following, 33-37 without. A hand on the
  camera still gets it thirty times a second, and every turn still gets its
  own from `render`, so the complete-frame rule is as it was.
- **On a lean page a unit's flag is stamped from one sheet of pictures**
  (`app_setup.js`, under that heading). A flag was its silhouette filled,
  the plate, the silhouette stroked and the icon: four drawings a flag a
  frame, each under the flag's own clip, the largest single layer of the ink
  (the table below). The same painters now paint it once into a place of
  its own on one 2048-pixel sheet, at the next size up a ladder a factor of
  1.25 apart, and it is stamped from there at the flag's radius. In play at
  turns 88-116 with 161-189 units, three alternating pairs: 75-106 ms a
  frame with the painters and 42-51 with the sheet, 8-12 frames a second
  against 15-25; paused with 202 units, 39-51 ms against 28-34 and 19-28
  frames a second against 32-39. At three times the size the two are not
  told apart by eye. A page that is not lean painted its flags as before until
  2026-12-22 ("Every page stamps its flags", below).
  What the cost turned out to be is the *image* drawn, not the path: see
  the three that did not pay, below.
- **A new world was painted twice.** `render` takes the state, then
  `updateBuildMarker` moves the build tag, which refits the map area
  (`refreshMapArea`), which painted the map: before the camera had been
  placed for the world. On a first visit that was a globe 744 px in radius
  instead of 221: six 2048-texel faces and a 3456-texel mark atlas, baked,
  uploaded and thrown away, 4.9 s here. `refreshMapArea` now leaves the
  paint to the `render` that is on its way to it (`renderOwesMapPaint`).
- **A paused page drew its world four times a second.** The shim answered
  the request for the next turn every 150 ms with the turn the page had, and
  `render` drew it whole each time. It is held now, as a socket server holds
  it: for a second, or until the engine is asked for anything that could
  change the answer (`pausedHold`, `beta/shim.js`).
- **The home page's players.** A video tile that had been on screen kept its
  YouTube player for good; with all six started the page was 340 MB larger
  and used a quarter of a processor with every one of them out of sight. On
  a computer with 4 GB or less, or for a visitor saving data, a tile that
  leaves the screen takes its picture back (`beta/landing.html`).

The other pages (Charts/, Tournaments, Battle, Download) were measured and
left: first paint at 1.4-2.7 s from a full cache, 60 frames a second at
rest, 60-140 MB each.

Tests: `beta/lean_page_test.py`, `beta/home_videos_test.py`, and the held
request in `beta/shim_test.py`.

### What a frame still costs here

Lean, paused and turning, at turn 75 (129 units, 43 cities), the graphics
process spent about 36 ms on a frame before the flags were stamped from the
sheet, found by leaving one layer out at a time:

| layer | ms a frame |
|---|---|
| unit flags, as four drawings each (`drawPlanetUnitFlag`); the sheet takes most of this | ~12 |
| movement tails | ~7 |
| city icons | ~3 |
| empire labels | ~1 |
| the rest: the globe itself, the remaining ink, composing the page | ~13 |

With the four layers named there left out, a frame is 13 ms and the globe
turns at 47 frames a second. The ink is what this graphics process cannot
draw sixty times a second, at 50 to 100 µs an operation whatever the
operation is.

Tried on this laptop and left, with what each measured:

- **A lower render resolution** (the Fast preset's own remedy): 24.8 frames
  a second at 480p against 24.1 at native. The cost is per operation, not
  per pixel.
- **The ink canvas drawn by the processor instead** (`willReadFrequently`):
  15-16 frames a second against 13-18, with the page's thread now full
  (940-1000 ms/s) and the graphics process still at 56%.
- **Flags painted in passes by kind** (all fills in one path per colour,
  then the plates, the outlines, the icons): 38, 42 and 38 ms a frame
  against 36, 35 and 49. No gain; the cost is not the changes of state.
- **A cached picture per flag at the flag's own radius**: 34, 31 and 34 ms
  against 33, 38 and 31. A flag's radius follows its cell's as the globe
  turns, so no picture is drawn twice and the page makes some 80 a second
  for good. Hence the ladder of sizes.
- **A canvas of its own for each flag's picture**, on the ladder: paused
  and filled, 26-28 ms a frame against 31-39. But a world in play has 1,000
  kinds of flag by its hundredth turn, each canvas is a texture, and a trace
  in play showed fifteen new ones a second (`OnCreateSharedImage`, 4 ms
  each, and a raster apiece). Hence one sheet.
- **A picture of the counter alone** (silhouette, plate, outline), the icon
  drawn over it as before, so that a picture does not depend on the unit's
  kind: 32, 33, 31 and 32 ms against 31, 33, 29 and 30. Nothing: two images
  a flag cost what two images and two paths did. The paths are not the
  cost; each image drawn under its own clip is.
- **No clip around a lone unit's flag**: 1.4 ms of 26.
- **Ink that lags the ground** (set aside on 2026-11-29 for the shimmer; the
  measurement is here for whoever returns to it): with the ink drawn ten to
  fifteen times a second and the globe turned by WebGL in between, 44-48
  frames a second against 32-35.

Also left: the first frame of a world still waits 2.9 s on the graphics
process (the six faces' drawing, 1.9 s, and the WebGL upload and programs,
0.8 s), and the standings' first fill is 1.3-1.8 s of layout. And memory,
which none of this was about: playing, the graphics process holds 640-690 MB
of its own on the lean page against 700-765 before, and the page's process
390-640 MB against 420-480, on a computer that has 3.7 GB for everything.

### The overlay that takes that ink away never linked (found 2026-12-22)

Since 2026-12-15 a lean page has carried a WebGL overlay that draws the
units' flags, their health bars, the cities, the trails and the rim in a few
instanced calls. No lean page ever used it. Two of its three programs declare
`uDpr` in both stages, the vertex shader's floats were `highp` and the
fragment shader asked for `mediump`, and a program whose stages disagree
about a uniform's precision does not link. The page took that as "no
overlay", said nothing, and painted all of it on the canvas as before. The
unit test passed because its stand-in for WebGL links whatever it is given;
`test_both_stages_of_every_program_give_a_shared_uniform_one_precision` now
reads the shaders themselves.

Measured on this laptop's graphics chip (Adreno, D3D11), on a bare page with
200 units, 55 cities and 150 trails on a turning globe of 340 px, drawn the
canvas's way and the overlay's. Each arm ran twice:

| arm | graphics ms a frame over an empty page | frames a second | script ms |
|---|---|---|---|
| canvas | +20.1 | 32 / 49 | 2.8 / 1.9 |
| overlay | +0.3 | 59 / 60 | 1.2 / 0.9 |
| canvas, 15 new flags a second | +22.3 | 37 / 37 | 2.3 / 2.3 |
| overlay, 15 new flags a second | +0.3 | 60 / 60 | 1.3 / 1.2 |

That is the overlay's share on a bench page, not a whole game's frame rate.

Drawn for the first time, it differed from the canvas in three places, all
put right: a solid rectangle now covers its edge pixels in part (a health
bar's frame is half a pixel wide), the steps of a trail ink the round end
they share once and not twice, and bars are drawn in the same batch as the
flags, so a unit that stands over another covers its bar. Of 610,921 inked
pixels, 1,011 are then more than 16 levels from the canvas's, and none more
than 64.

What is drawn on the page's own canvas is above the overlay. So the wash of
land changing hands now passes over a unit it used to pass under. (No lens
met it then; Political and Government do since they are on the GPU globe.)

### The natural wonders are in the overlay too (2026-12-22)

They were the largest ink left under the units: each wonder a dozen shapes
inside a clip of its own hexes, and all their outlines three strokes round the
whole ball for each weight of line. On a lean page each is now painted once
into a sheet, by the same painters, and stamped below everything else in the
overlay; the outlines go through the program that draws the trails. On the same
laptop, seven wonders of one to four hexes on a turning globe:

| arm | graphics ms a frame over an empty page | frames a second | script ms |
|---|---|---|---|
| canvas | +8.6 | 47 / 60 | 1.8 / 1.6 |
| overlay | +0.7 | 59 / 60 | 1.0 / 0.7 |

A picture is made at the next size up a ladder of steps a quarter apart, so it
is only ever drawn smaller, and a turning globe does not remake it. It is not
clipped to the wonder's hexes: at one to seven hexes, none of the 34 wonders
reaches past its picture, and a test holds that. Of 14,851 inked pixels, 2,247
are more than 16 levels from the canvas's and 31 more than 64 (the worst 100),
at the edges of lines and art; side by side at three times size the two could
not be told apart. If a picture cannot be held, all the wonders and their
outlines are painted on the page as before.

Priced the same day and left alone, each within the noise of an empty page:
40 flags each clipped to a hex of its own (a unit moved aside for a resource
badge), +0.3 ms a frame, and 40 city names stamped from canvases of their own,
+0.35 ms. A small convex clip is not the expensive kind.

### The trails: a fade that costs nothing, and a batch that cost more (2026-12-22)

A full page strokes each trail along a gradient, faint at its oldest point and
full at its newest, so which way the unit walked can be read. A lean page drew
one flat tone, to make fewer strokes. The overlay's line program now takes how
full a step is at each end, so a lean page has the full page's fade back.

A lean page paints its trails on the canvas when the overlay is off (a unit
selected, a search) and on the flat map. It joined every trail of one owner
and age into one path. That is fewer strokes, but such a path's bounds are the
whole globe, and this graphics chip paints a path like that as a mask the size
of its bounds. It is a path a trail now. 150 trails on a turning globe of
340 px, each arm run twice:

| arm | graphics ms a frame over an empty page | frames a second | script ms |
|---|---|---|---|
| lean canvas, a path an owner and age | +15.3 and +20.3 (two sessions) | 42 / 48, 39 / 38 | 1.0 |
| lean canvas, a path a trail | +1.3 | 60 / 60 | 1.0 |
| overlay, with the fade | none measured | 60 / 60 | 1.2 |

Against the full page's own painter, of the pixels 144 trails ink, 305 are
more than 16 levels away in the overlay and 6,979 in the flat tone. What is
left is which of two crossing trails is on top. A trail that ends where it
began is drawn here in one tone, as before; on a full page it is not drawn at
all, because a gradient from a point to itself paints nothing.

The rule, for the next batch: join what is close together, not what is alike.

### Zoomed in, the landmarks were painted again on every frame (2026-12-22)

The ground's bake stops at faces of 2048 pixels. Past that (on a lean page a
globe of about 870 CSS pixels' radius at this laptop's pixel ratio of 1.25, and
nearer 360 on a phone at 3) `planetGpuMapBakeLines` answers "zoomed past the
bake", and the canvas inks every tile on the stage on every frame. Each layer,
priced by itself on a stage of land with the page's own painters, over an
empty page:

| layer | graphics ms a frame |
|---|---|
| survey grid | +1.0 |
| coasts | +2.0 |
| ground wash | +2.3 |
| borders | +8.9 |
| landmarks | +104 |

A landmark is a hill, woods, a mine, a district or a deposit with its name: some
sixty canvas calls each, text among them, inside a clip of its own hex.

**The change** (`web/assets/app_setup.js`, `planetMarkStamper`; lean pages
only): a tile's landmark is painted once onto a sheet and stamped inside the
same clip. The pictures are painted again when the key of the GPU globe's own
marks changes, so a turn paints the few tiles it touched.

| 388 landmarks on a turning stage | graphics ms a frame | frames a second | script ms |
|---|---|---|---|
| painted | 109 | 9 | 34 |
| stamped | 9.8 | 60 | 6.2 |

An empty page is 3 to 6 ms on the same scale. These are the second of two runs
of each arm: in the first, compiling the shaders and painting the pictures
are counted too (466 and 17 ms).

- The sheet is a grid of equal squares. The first version had a shelf for every
  size, as the flags have. Tiles shrink towards the edge of the world, so the
  sizes cut it up, 289 of the landmarks fitted, and the rest were still painted
  on the page: 37 ms a frame.
- When the stage holds more landmarks than the sheet has squares, all of them
  are made a step smaller. A softer mark costs nothing; one painted by hand on
  every frame costs a quarter of a millisecond.
- Under a moving zoom the pictures are stretched or shrunk up to twofold, and
  made sharp in one frame when it stops. That frame costs what every frame did.
- Eight seconds after the last zoomed-in frame the sheet's 16 MB go back.

On the crop compared, a stamped landmark is a little softer, most visibly in the
name of a deposit: 2% of the stage's pixels are more than 16 levels of 255 away,
0.1% more than 64.

This is a bench page with the real painters and made-up tiles, all of them land.
A stage with sea on it has fewer landmarks and gains less. Not measured in a
whole game yet. Next here are the borders; cutting their paths into
neighbourhoods of 256 pixels did not make them cheaper.

### Every landmark's shadow was read back from the graphics processor (2026-12-22)

On a lean page the globe's landmarks are painted onto a canvas kept in memory
(`willReadFrequently`), because they are handed to the graphics processor from
there. A pasture, camp, mine or quarry stands on a soft shadow
(`contactAO`), and the shadow is a sprite 64 pixels wide that was painted once
on a canvas of the ordinary kind, which lives on the graphics processor. Drawn
onto a canvas in memory, it is fetched back every time.

One sheet of 474 landmarks (3,328 pixels square) made on the 4 GB Snapdragon
laptop, on a bench page with the page's own painters: how long the graphics
process was busy afterwards.

| what is painted | before | after |
|---|---|---|
| pastures alone, the first time | 620 ms | 6 ms |
| pastures alone, again | 55 ms | 6 ms |
| farms alone (no shadow) | 7 ms | 13 ms |
| the whole sheet, the first time | 427 to 1,450 ms | 11 ms |
| the whole sheet, again | 176 to 187 ms | 12 ms |

The sheet is made when a world opens and again at each size a zoom stops at.
**The change:** the sprite is kept in memory too (`radialSprite`).

A built wonder's sprite has the same trouble and was left: twelve of them cost
50 ms a sheet, and painting them in memory instead takes the page itself 1.4 s
the first time, for the outline is made of dozens of copies.

The rule: what is drawn onto a canvas in memory must be in memory.

### Zoomed in, the ground stays on the graphics processor (2026-12-22)

The globe's ground is painted once onto six faces and the graphics processor
draws it from there. The faces have 2,048 texels a side at most, which is
enough up to a radius of about 870 CSS pixels at 1.25 pixels to one. Nearer
than that the canvas painted every tile, coast, border, road and landmark again
on every frame. The camera that follows a unit stands nearer than that, so this
is how most of a game is played.

**The change:** past the faces' limit the page keeps only the squares of the
ground that are on the stage, 512 texels each, at the sharpness the zoom asks
for (`planetGpuClose` and what follows it in `app_setup.js`). They are painted
by the painters that paint the faces. A small table tells the ground's shader
where on the sheet each square is.

- A turning globe brings new squares; they take the places of those that left.
  One that is about to come round is painted ahead, one a frame.
- A turn repaints the changed tiles' own patches, and nothing if none changed.
- During a zoom the squares there are serve, stretched. Those of the new size
  are painted beside them, a few a frame, once the camera stops. If there is
  nothing else to show, they are painted at once.
- A stage is given 96 squares at most (48 on a lean page), a megabyte each. A
  screen of 1,080 lines asks for 30 to 40. One that would need more gets
  coarser squares.
- A lean page changes over at faces of 1,024 texels, since six faces of 2,048
  take 100 MB.
- Eight seconds after the last frame that used them, their memory goes back.

A bench page on the 4 GB Snapdragon laptop, with the page's own painters and a
made-up world of 4,000 tiles, at the zoom that follows a unit, in a window of
900 by 700 (each arm run forwards and backwards):

| | the canvas | squares | the bare globe |
|---|---|---|---|
| frames a second | 13 and 16 | 60 and 60 | 60 and 60 |
| graphics process, ms a frame | 78 and 59 | 6.7 and 5.5 | 5.1 and 7.1 |
| the page's script, ms a frame | 35 and 27 | 1.2 and 1.1 | 0.5 and 0.6 |
| graphics process, memory after 4 s | 260 MB | 230 MB | 87 MB |

In a window of 1,536 by 864, squares only (the canvas arm runs this laptop out of
memory there): 60 frames a second standing still, 57 and 60 with a dozen tiles
changing hands every second, 56 and 60 with the globe dragged round, against 60
for the bare globe. Zooming in and out without a stop, in the smaller window: 55
and 60, with no frame left to the canvas.

The picture, compared at three zooms: 0.1 to 0.2% of the stage's pixels are more
than 128 levels of 255 away, 3 to 5% more than 16. Side by side the two cannot
be told apart by eye.

**What it costs.** A world that opens zoomed in paints its squares and its
landmarks before the first frame: 1.2 s of the page here, most of it the
landmarks. Memory dips while they are uploaded, to 150 MB free once on this
laptop in a window of 1,536 by 864. Not measured in a whole game yet.

### Landmarks that look alike share a picture (2026-12-22)

The globe's landmarks (hills, woods, peaks, works, deposits, districts) are
painted onto a sheet that the graphics processor stamps from. Each tile had a
picture of its own. A new world of the site's own has 1,100 tiles with
something on them, and only 72 of those pictures differ.

**The change:** the sheet holds one picture for each mark key, and tiles with
the same key are stamped from the same one (`planetGpuMapMarkDeal`). For that
the key had to lose what no painter shows: where the tile lies, whose it is, its
terrain other than a peak, the turn its fallout ends. A picture that no tile
shows any more is kept until its place is wanted, since fog comes and goes over
the same tiles.

- A worked deposit's name is in its owner's colour, so there the owner is in the
  key.
- A field's size, tilt and crops came off its position without a step. They are
  one of sixteen now.
- When the sheet for the whole world would be over 2,048 pixels a side and only
  the squares on the stage are kept, the sheet holds what is near the stage.

One of the site's own opening worlds on the 4 GB Snapdragon laptop, the sheet
made alone on a bench page with the page's own painters, two or three runs:

| | before | after |
|---|---|---|
| pictures painted when the world opens | 1,100 | 72 |
| the page, for that sheet | 316 to 436 ms | 150 to 371 ms |
| the sheet, zoomed out | 1,248 pixels square | 352 |
| the sheet, zoomed in on a made-up world (900 by 700) | 2,176 pixels square | 1,280 |

Zoomed out much of what is left is the first use of each painter. A late world
has more kinds than a new one: with works, twelve owners, pillage and fog dealt
out at random over the same tiles, 430 pictures served 1,311.

Of those 1,311 every landmark that shares a picture was also painted by itself
and compared: all 881 are the same to the last bit, at 64 and at 128 pixels.

**For whoever adds a painter:** a tile's field that is in
`PLANET_GPU_MARK_UNREAD` must not be read by one, or tiles will show each
other's picture. `beta/globe_patches_test.py` looks for that.

### Every page's globe is drawn by the graphics processor (2026-12-23)

The overlay ("WebGL 2 batched globe overlays", app_setup.js) draws the globe's
wonders, badges, trails, flags, health bars and rim in a few calls, under the
page's own canvas. It ran on lean pages only, and any other page painted all of
that. It runs on every page now, once its programs are made (the first script
makes them, as on a lean page), except where a search or a lens writes on the map
or `?fx=full` asks for the painters. (Where somebody plays, or has a unit selected:
"A player's globe", below.)

All of it by the page's own code and art on a turning globe (200 units, 55 cities,
150 trails, 7 wonders), 1280 x 720 at 1.25 pixels to one, on the 4 GB laptop; a
bench page, the arms in both orders, three runs of two readings each:

| page that is not lean | graphics ms a frame over an empty page | frames a second | script ms |
|---|---|---|---|
| painted (flags and badges stamped on the canvas) | +24.3, +26.1, +26.6 | 26 to 46 | 6.0 to 12.3 |
| **the overlay** | +5.0, +5.5, +6.4 | 60 | 3.0 to 4.8 |
| the overlay, every major city's name showing | +7.2, +7.7 | 60 | 5.0 to 6.2 |

What is left is the flags', most of it painting a new size of one on about every
frame of a turn (a flag's picture is one of a ladder of sizes).

The painters' look was the measure. Mean difference (of 255) from the same thing
painted at three or four times the resolution and averaged down:

| | 1 pixel to one | 1.25 | 2 |
|---|---|---|---|
| wonders, painted / overlay | 8.2 / 7.1 | 6.6 / 5.6 | 4.6 / 4.0 |
| trails | 3.0 / 1.9 | 2.7 / 1.7 | 2.2 / 1.5 |
| health bars | 3.7 / 1.8 | 3.2 / 1.4 | 2.6 / 0.9 |
| badges, flags, rim | the same | the same | the same |

Five things had to be put right for that, and a lean page has them too:

- A small health bar was a plain rectangle; it has the painter's round corners.
- A line's edge was a pixel and a half of ramp, and a line thinner than a pixel
  was inked as if it were one: the light along a wonder's outline. Each pixel now
  has the share of ink the line covers.
- Lines that meet inked their shared end twice, or left a faint seam there.
- **A unit was under the names.** The page's canvas lies over the overlay, so a
  flag left to the overlay came out beneath any city's name or plate it stood on;
  the painters lay the unit over it. Names and plates now say where they are
  (`planetGpuOverlayInked`), and a unit on one is stamped on the page's canvas, with
  the whole of its stack. So is a stack whose bars carry figures.
- **A full sheet was wiped in the middle of a frame.** The overlay stamps when the
  frame's ink is done, so flags queued before the wipe would show, for that frame,
  whatever had taken their places. A sheet the overlay is to stamp from is now
  wiped with the next frame (`planetGpuOverlayHolds`), and a flag or a badge with no
  room is painted meanwhile.

The corners of a wonder's outline are a little brighter than they should be, on a
pixel each (1 to 4% of the outline's pixels are more than 32 of 255 off).

It costs graphics memory: a second copy of each sheet, 24 MB at most on a page that
is not lean. Not measured: a whole game on the site.

### A player's globe (2026-12-23)

The overlay stood aside for anybody playing, and for "Watch as". Two things kept it
out. The line round what is in sight lies under the cities and units, and so does
all that a selected unit is shown (where it may go, whom it may strike). Both were
on the page's canvas, which lies over the overlay.

- The line round what is in sight is drawn in the overlay, as a wonder's outline is.
- A selected unit's tiles stay on the page's canvas and say where they are, as a
  city's name does (`planetGpuOverlayInkedTile`). A unit on one is painted on that
  canvas after it, and so is a city, which then says so for the units on it. Land
  just taken does the same while it glows.
- A natural wonder out of a player's sight is painted through into its picture.

A turning globe with 80 units, 25 cities, 60 trails and a quarter of 3,800 tiles in
sight (a line of 794 steps), by the page's own code, 1280 x 720 at 1.25 on the 4 GB
laptop; a bench page, the arms in both orders:

| | graphics ms a frame over an empty page | frames a second |
|---|---|---|
| painted | +18.7 | 38, 56 |
| **the overlay** | +5.1 | 60 |
| painted, a unit with 37 tiles to go to selected | +21.6 | 31, 56 |
| **the overlay**, the same | +2.8 | 60 |

The page's own time is about the same either way, 8 to 11 ms, most of it this
bench's net of tiles. Mean difference (of 255) from the same painted at four times
the resolution: 2.7 painted and 2.8 in the overlay with nothing selected, 2.7 and
2.7 with. The line round what is in sight is 3.4 and 4.4: its corners are a little
brighter than they should be, on a pixel each. A trail that crosses a selected
unit's tiles is now under their wash and not over it.

It still stands aside for a search, a lens that writes, a nuclear strike, a unit
being read, and while a city's or a route's site is picked. Not measured: a whole
game on the site.

### Every page stamps its cities (2026-12-23)

A city on the globe is a glow, a disc, a skyline, a gate, a pennant and a ring.
A lean page has stamped them from a sheet since 2026-12-14; every other page
painted them on every frame. 55 cities on a turning globe, by the page's own
painter, 1280 x 720 at 1.25 pixels to one, on the 4 GB laptop; a bench page,
each arm twice in a run, four runs, two with the arms in each order (the first
two from before a city-state's badge was painted through, below):

| arm | graphics ms a frame over an empty page | script ms |
|---|---|---|
| painted each frame | +13.2, +12.2, +9.3, +8.4 | 2.2 to 2.6 |
| **stamped** (`cityBadgeStamp`, app_setup.js) | -0.8, +1.2, +1.0, +0.7 | 1.1 to 1.5 |

As with the flags, a lean page's pictures would not do, so these are 1.8 times
finer. How far each way is from the same badges painted at three or four times
the resolution and averaged down (mean difference of 255):

| pixels to one, badge radius | painted | a lean page's | as shipped |
|---|---|---|---|
| 1, 5.5 / 8 / 10.5 px | 3.2 / 3.4 / 3.6 | 7.8 / 9.2 / 9.0 | 3.3 / 2.8 / 2.9 |
| 1.25 | 3.4 / 3.6 / 3.0 | 8.1 / 8.1 / 7.3 | 3.7 / 3.2 / 2.7 |
| 2 | 3.5 / 2.2 / 2.1 | 8.6 / 7.4 / 6.6 | 2.8 / 2.7 / 2.5 |

A city-state's badge is drawn through (.64). The lean sheet held it solid and
faded the stamp, and its skyline came out greyer than a painted one, whose
shapes each let some of the last through. It is now painted through into its
picture, on lean pages as well, and stamped as it is.

The sheet is 1,024 pixels a side (4 MB); forty kinds of the largest badge, at two
pixels to one, stand on it together. The minimap of a page that is not lean
paints its own as before, and `?fx=full` paints all of them. Not measured: a
whole game on the site.

### A nameplate's glow is blurred once (2026-12-22)

On a page that is not lean each major city's plate has a soft glow of its
owner's colour. It was two canvas shadows with a blur of 7, one under the
plate's fill and one under its outline, made again on every frame. A blurred
shadow is about half a millisecond of the graphics process here, and the page's
own clock does not show it.

Sixteen plates, four of them of city-states (which have no glow), by the page's
own painter, 1280 x 720 at 1.25 pixels to one, on the 4 GB laptop; a bench page,
each arm twice in a run, over three runs:

| arm | graphics ms a frame over an empty page |
|---|---|
| blurred each frame | +18.8, +13.5 and +12.9 |
| **stamped (`cityPlateGlow`, app_setup.js)** | +5.4 and +6.0 |
| no glow at all | +4.5 |

The two shadows, and nothing of the plate, are kept on a small canvas and
stamped where they fell. The plate, its lines and its letters are still drawn on
the page, so nothing sharp is ever resampled. Of 165,000 to 820,000 inked pixels
at four zooms and at 1, 1.25 and 2 device pixels to one, ten in all are more than
4 levels of 255 from the page's own, the worst by 24. A glow serves a range of
6% of scale, so a zoom makes one in some thirty frames and not one a frame. A
flat map turned under its camera is still blurred by the page.

The yield icons cast one blurred shadow a group (`drawYieldPlate`) when they were
shown, until "Tile yields are stamped" below. The rule: no `shadowBlur` on the
page's canvas in anything drawn every frame. Not measured: a whole game on the site.

### Measuring on Windows

The rig is on the laptop (`~/tools/civvis-web-perf`, with a README) and not
in the tree; the method:

- **A caching relay** to the real site (the line here is slow and drops):
  each path is fetched once and answered from disk afterwards, and a path
  can be answered from a local file instead, which is the second arm. The
  arm's page is the deployed page with the worktree's `index.html` hunks
  applied; its scripts are the worktree's, unminified.
- **Headless Edge over CDP** with `beta/verify.py`'s own client, at the
  laptop's own size and pixel ratio, `civvis.ai` mapped to the relay
  (`--host-resolver-rules`, and `--unsafely-treat-insecure-origin-as-secure`
  so the page is the secure context it is in production). Headless Edge
  uses the real graphics processor: `SystemInfo.getInfo` says which.
- **Read the graphics process.** `SystemInfo.getProcessInfo` gives each
  process's CPU time; divided by the frames presented it is the cost of a
  frame, which holds still where frames a second do not. A trace with
  `gpu,viz,cc,toplevel` says what `CrGpuMain` is doing, and adding
  `skia.gpu,disabled-by-default-skia.gpu` names the operations (it also
  slows them: read shares, not milliseconds).
- **Pause the game** for a workload that holds still, leave one layer out at
  a time (a top-level `function` of the page can be replaced from the
  console), and alternate the arms. Starting PowerShell to read memory takes
  a core for seconds here; keep it out of a timed stretch.

## The right half of the planet flashed (2026-12-06)

Operator, 2026-12-06, on the same 4 GB Snapdragon laptop (Adreno graphics
through ANGLE on Direct3D 11, Edge): "investigate and fix the flashing issue
on civvis.ai on this machine. right half the planet flashes."

**What it was.** The whole-globe WebGL painter (`drawPlanetGpuMap`) clears
the canvas, draws the ocean's disc, then draws every cell of the ground at
one depth for the whole cell, how far the cell faces the viewer, and lets
the depth test settle the pixel by which neighbouring cells overlap. The
ocean was drawn with the test off, which writes nothing, so the ground was
tested against the cleared depth buffer alone. That graphics processor keeps
a coarse copy of the depth buffer and rejects blocks of pixels against it
before shading them, and the clear did not always reach the copy: a frame
was then tested, eight pixels square at a time, against the frame before
it. On a globe turning west to east every cell of the right half faces the
viewer less than it did a frame ago, so its depth is the greater and it
lost, and the ocean showed through the ground in blocks. The left half's
cells are turning towards the viewer and passed, which is why it was the
right half and never the left. A frame of it lasted one frame. The coarse
copy outliving the clear is the reading that fits what was seen (blocks
eight pixels square, one half only, the half the turn takes away, and gone
once a frame writes its own floor); it was not observed directly.

**How it was found.** A screenshot of the page showed it and scored badly:
the units, labels and the game itself change every frame too. So the ink
canvas was put out of sight, one frame was drawn without the ground (the
backdrop alone), and each of a burst of captured frames was compared with
that picture: a sound frame shows the backdrop in a few hundredths of
either half of the disc (ocean tiles of its own colour) and a torn one
shows it in about half of the right half.

| | frames torn |
|---|---|
| the build of 2026-12-05 (`1d942ef`), in play | 12 of 210 |
| the same, the ocean's pass made to write its depth from the console | 0 of 210 |
| the build of 2026-12-06 (`2ee164a`, a lean page), in play | 24 of 140 |
| the same with the painter as it is now | 0 of 140 |
| civvis.ai itself before the change reached it (`3f46983`), in play | 10 of 70 |
| civvis.ai/test with it (`e99cdaa`), in play | 0 of 140 |

The first four rows, taken through a relay of the site before the change
merged, were scored inside a circle that was not where the globe was. A
capture's pixels are CSS pixels times the device's 1.25 times the clip's
scale, and the circle was placed by the clip's scale alone: it sat up and
to the left of the disc, smaller than it, and never saw the globe's right
edge. A torn frame showed in it all the same, which is why those counts
tell the two painters apart, but the "tenth to a fifth" first written here
was that circle's share and not the globe's. The last two rows are the
deployed site with the circle on the disc: a torn frame shows the backdrop
in 43-53% of the right half and 1-7% of the left, and with the change no
half of any frame showed more than 3.9%, as much on the left as on the
right.

With the ground's test passing always there were none either. Reading the
canvas back with `readPixels` after each frame was tried first and misled
twice over: a strip through the middle counted ocean tiles of the
backdrop's own colour, turning or not, and reading a frame back hides the
fault. On the page that tore 10 of 70 captured frames, one frame in 108
read back with more than a twentieth of the strip missing.

**What changed.** The ocean's pass is drawn with the depth test on and
passing always, so it writes its own far depth (0.999, behind every cell,
whose depth is at most 0.03) over the square the globe stands in, and the
ground is tested against what its own frame wrote. The ocean's shader no
longer discards outside the disc: there it is the black the canvas was
cleared to, and the ground's edge, bled a pixel past the limb, has a floor
under it too. A sound frame is pixel for pixel what it was.
`beta/globe_depth_test.py` holds the order of the painter's commands and
the depths its shaders write.

**The narrow surface painter does not tear.** `drawPlanetGpuSurface` (a
hundred-seat world, and any world under `?map=canvas` once the view is
drawn back to a scale of .30 or less) has the same shape, a clear and then
a tested draw, and no ocean's pass to stand on. In play the Canvas painter
takes most of its frames (with units moving, 17 of 197 were its own), so it
was scored where it draws every frame: `?map=canvas` on civvis.ai/test
(`e99cdaa`), the view at a scale of .28, the game paused and the world's
own spin turning the globe. It drew 697 of 703 frames and none of 70
captures was torn. In a second run the game resumed: 20 of the 70 captures
had no GPU layer showing and were left out, and none of the other 50 was
torn. No half of any frame showed more than 0.1% of the cleared black, so
the painter is left as it is. Why it holds where the other did not was not
looked into; one difference is that it clears only the globe's box on a
turn, by a scissor, where the whole-globe painter clears the canvas. No
hundred-seat world was run here: the commands are the same at any size,
with more triangles.

The capture is `flash.py --ocean` beside the rest of the rig
(`~/tools/civvis-web-perf` on the laptop); `--live` points it at the site
itself, and `surface_spin.js` beside it sets up the narrow painter's run.

## A page that jumped while it loaded (2026-12-06)

The same laptop, the rest of the site ("and related pages"). Every page
`build.json` lists was opened once in one headless Edge, a new profile,
from civvis.ai itself (`3f46983`): when it had loaded, its largest paint,
the long tasks of the load, how busy its main thread stayed over eight
seconds once loaded, and the layout shift score the browser keeps.

| page | loaded, ms | largest paint, ms | long tasks, ms | idle, busy | shift |
|---|---|---|---|---|---|
| Home | 3,428 | 1,992 | 631 | 5% | 0.246 |
| Tournaments | 1,398 | 1,324 | 292 | 4% | 0.198 |
| Civ AI Interpretability | 873 | 564 | 327 | 5% | 0.004 |
| Civ Analytics | 1,726 | 732 | 785 | 5% | 0.004 |
| Win Analytics | 623 | 704 | 134 | 10% | 0 |
| ELO Rankings | 921 | 1,040 | 182 | 4% | 0.253 |
| CIVVIS Performance | 728 | 748 | 282 | 4% | 0 |
| Unreviewed Gen AI Charts | 1,537 | 1,304 | 633 | 3% | 0.082 |
| Project Chronology | 561 | 504 | 66 | 4% | 0.004 |
| Battle CIVVIS AI in Civ 6 | 233 | 472 | 137 | 3% | 0 |
| Download | 281 | 536 | 0 | 3% | 0 |

None of them is heavy there: each holds 57 to 60 frames a second once
loaded and none keeps the thread more than a tenth busy. (Home's load is
the engine, 3.2 MB, fetched ahead for the viewer.) What three of them did
was jump.

**What it was.** Home, Tournaments and ELO Rankings show their parts from
scripts at the foot of the page, one after each slot of figures, and not in
the order the parts stand in: ELO Rankings, the first part of all three, is
drawn by the last script. A fast computer runs them all before it paints.
This one painted between two of them. On Home the first paint came at
1,272 ms, the benchmark's table was shown at 1,486 ms, and at 1,698 ms ELO
Rankings was shown over it and pushed it 789 px down, off the screen. The
score was 0.25 in each of four cold loads of Home; Tournaments (0.20) and
ELO Rankings (0.25) did it in the loads that happened to paint early.

**What changed.** The first paint waits for the last script: `<link
rel="expect" href="#slots-read" blocking="render">` in the head of the
three pages, and an empty `#slots-read` as the last element of each.
Chromium (Edge, Chrome) holds its first paint until the parser has passed
that element; a browser that does not know the link paints as it did.

Measured on the pages as published on /test (`e99cdaa`), each served from
the laptop as it is and with the two lines added, their files cached, the
two opened in turn:

| | loads that shifted | first paint, median ms |
|---|---|---|
| Home, as published | 2 of 11 (0.246, 0.453) | 260 |
| Home, with the link | 0 of 6 | 268 |
| Tournaments, as published | 5 of 11 (0.198) | 296 |
| Tournaments, with the link | 0 of 6 | 332 |
| ELO Rankings, as published | 3 of 11 (0.249) | 228 |
| ELO Rankings, with the link | 0 of 6 | 258 |

The first paints are of the six-load round the link was in; the largest
paint moved by 8 ms or less on Home and ELO Rankings and by 36 ms on
Tournaments.

**What it cost, and what stands now (2026-12-22).** Those paints are of files
the laptop already had. On a line that has to bring the page, waiting for its
last script is waiting for its last byte. Since 2026-12-22 the paint waits for
the introduction alone, and what is under it is laid out with `visibility:
hidden` until the last script has run, so nothing seen can move. The pages as
published on `/test`, compressed, the processor held to a quarter, a
telephone's width:

| 50 KB a second | first paint, before | first paint, now | all of it, before | all of it, now |
|---|---|---|---|---|
| Civ Analytics | 3,396 ms | 416 ms | 3,275 ms | 3,347 ms |
| Unreviewed Gen AI Charts | 2,844 ms | 420 ms | 2,815 ms | 2,831 ms |
| Tournaments | 2,044 ms | 432 ms | 1,957 ms | 1,970 ms |
| Home | 832 ms | 400 ms | 791 ms | 780 ms |

One load each. The ten pages shifted by 0.0002 at most over 30 such pairs, at
50 and 200 KB a second and at a desktop's width.

**Showing a ready page styled it all again (2026-12-24).** A trace of
Tournaments opening on the laptop (the live page, `39986e5`) had a style pass
of 8,066 elements, 175 to 244 ms, after the last script, asked for by none of
them: the hold being let go. `visibility` is inherited, so every element under
a part changes with it, and a class taken off the root whose rule ends in `*`
has the browser look at all of them whatever the rule says. The parts are held
by `opacity: 0` now, which is each part's own, and let go by a class on the
introduction and on `<main>`, which only the parts beside them hang on.

One loaded page, everything under the introduction taken out, put back held
and then shown, again and again with the ways in turn (Edge, 1366 x 720, a game
running in another browser; medians of 6 to 28 rounds, ms of the page's thread
to show the parts):

| | elements | `visibility`, root | `opacity`, root | `opacity`, beside |
|---|---|---|---|---|
| Tournaments | 8,541 | 223 | 133 | 63 |
| Unreviewed Gen AI Charts | 11,969 | 136 | 76 | 26 |
| Civ AI Interpretability | 2,944 | 83 | 74 | 18 |
| Civ Analytics | 4,936 | 83 | 61 | 24 |
| CIVVIS Performance | 3,621 | 44 | 27 | 13 |
| Home | 604 | 32 | 19 | 21 |
| Win Analytics | 1,318 | 26 | 30 | 12 |
| Project Chronology | 984 | 25 | 16 | 10 |

The picture before it, all of the page styled and laid out and not seen, costs
the same in each. What is saved is work, not always time: with the game in the
other browser the pages were seen no sooner by a measure this could settle,
since the first picture was then waiting for the graphics process, 200 to 300
ms after the page was done. For the length of the hold a link nobody can see
yet can be pressed, which `visibility` did not allow.

**And the scroll bar pushed the header.** Checking the change turned up a jump
that was there before it: Home shifted by 0.0053 in 3 loads of 45, header and
introduction 7 px to the left. A first paint of those two alone is of a page
shorter than the window, and the scroll bar that comes with the rest takes 15
px where scroll bars take room, as on Windows. Home sent as far as its
introduction, painted, and then sent whole moved in 8 loads of 8, with the old
hold as with the new one. `scrollbar-gutter: stable` on the root of the ten
pages keeps the room from the start: 0 of 8. `beta/page_jump_test.py` sends
every page in those pieces now.

**Half of Tournaments was rows nobody could see (2026-12-24).** The self-play
section lists 246 tournaments in a box 560 px tall that shows some twenty, a
screen and a half down the page, and built all of them before the page was
shown: 4,700 of its 8,500 elements. It opens on the first 40 now; the others
are built while the page is idle, 40 at a time, and put in together. A filter,
a search or the box scrolled has them there and then, and the counts on the
buttons are of all of them from the start. The page as published, with the
two scripts, in turns, the same laptop with a game running in another browser,
14 loads each, medians:

| | before | now |
|---|---|---|
| long tasks until the page is seen | 388 ms | 238 ms |
| the longest | 205 ms | 95 ms |
| the page is seen | 873 ms | 689 ms |

None of it came back as a long task later. Putting the rest in 40 at a time as
well was worse than before: the table is laid out anew for each lot (layout
363 ms against 191). The columns settle by up to 22 px when the rest arrive,
inside the box; nothing else moves. A find in the page in the first second or
so does not see the later rows.

Civ Analytics had the same trouble in one table: the policy cards, 2,700 of
its 4,900 elements, four screens down. The page is shown without it, and it is
drawn when the page is idle or at the reader's first press, key or scroll. An
address that points into the page has it from the start, or it would push the
part asked for down. Measured the same way, 16 loads each: long tasks until
the page is seen 187 ms to 96, the page seen at 262 ms and not 384.

Unreviewed Gen AI Charts, the largest of these pages (12,000 elements), drew
seventeen of its sections one by one after it was shown, and all the rest
before. The rest were below those seventeen, or above them and still 3,600 px
down, and each asked how wide its plot was while the page was being read: the
browser laid out all there was of it to say, three times. They wait in the
same line now (`rndBelow`), and a press, a link to a section or a reload draws
at once what it did before. The page's games are also unpacked in plain loops,
not with a call for each figure: 58 ms to 12 for 2,730 games, in Node, on a
first run. Civ Analytics unpacks its games with the same lines.

| Unreviewed, 20 and 19 loads in five lots, middle lot | before | after |
| --- | --- | --- |
| long tasks until the page is seen | 497 ms | 268 ms |
| the page is seen | 791 ms | 602 ms |
| long tasks in all | 522 ms | 364 ms |

The game was running in another browser and the lots differ by up to half; the
page was seen sooner in four of the five.

**A timer does not wait for the picture.** The same was done to Civ AI
Interpretability (the rules, 2,250 px down) and CIVVIS Performance (its timing
chart and the small ones, from 1,550 px), and on a quiet computer the two
were seen later than before: 184 ms and not 175, 139 and not 120. What waited
was put on timers when the page had been read, and all of them ran before its
first picture. They are let go after that picture now
(`requestAnimationFrame`, then a timer), on Unreviewed as well. The small
charts of CIVVIS Performance had also asked how wide they were while the whole
record was hidden, each for a pass over the page's styles and an answer of
nought.

| the page is seen, medians of 10 loads in turns, nothing else running | before | on timers | after the picture |
| --- | --- | --- | --- |
| Civ AI Interpretability | 159 ms | | 102 ms |
| CIVVIS Performance | 114 ms | | 98 ms |
| Unreviewed | 335 ms | 289 ms | 214 ms |

**The light at the top was painted down the whole page.** Of the 326 ms in
which Tournaments was seen on a quiet computer, 164 came after it had been
read, and for 50 of those its own thread did nothing: the picture was waiting
for tiles. The three gradients that light the top of every headed page were on
`body`, so each tile of 8,000 px was filled three times over for a light that
has faded at 340, and all of them again at every change of the page's height,
which is what drawing a page is. The light has a box of its own now,
`body::before`, 340 px tall. What is under it is one colour, and the browser
keeps no tile for that.

| medians of 10 loads in turns, a 4 GB Windows on ARM laptop | before | after |
| --- | --- | --- |
| Home, the largest thing on it is painted | 316 ms | 124 ms |
| Charts, the same | 280 ms | 104 ms |
| Tournaments, the same | 392 ms | 268 ms |
| Tournaments, the page is seen | 328 ms | 221 ms |
| Win Analytics, the same | 150 ms | 132 ms |
| work on tiles, one load of Home, of Charts and of Tournaments | 1,552, 1,644 and 1,201 ms | 277, 173 and 196 ms |

That is where the processor fills the tiles, which Edge does on this laptop, in
a window as well (`rasterization: unavailable_off`). With the graphics chip
made to do it, Home's largest thing comes at 124 ms and not 136.
The page looks the same: of the eleven at two widths, 15 of the 22 lights are
the same to the last pixel, and the other seven differ by at most 5 levels of
255, because the old light came out a little differently on a page of another
height. It is now one light on all of them.

Counted over all the browser's processes, opening Unreviewed takes 1.75 s of
processor where it took 6.84, and one scroll down Home paints 170 ms of tiles
and not 907.

**One scroll down Home started six YouTube players.** The videos play by
themselves, each from the moment half of it is on screen, so a scroll that
stopped at none of them started every one, and a computer that says it has
4 GB took four of them away again. A tile now gives its picture up once the
page has stood still for a quarter of a second with it in view; a press plays
at once, as before.

| one scroll from the top of Home to its end and 3 s of rest, medians of 5 in turns | before | after |
| --- | --- | --- |
| players started | 6 | 2 |
| the same, and back up again | 8 | 2 |
| processor time, all the browser's processes | 10.2 s | 5.8 s |
| free memory taken at worst | 294 MB | 179 MB |

What is left is the two that do play. The page's own thread was never the
cost: 100 ms of that scroll, the rest being YouTube's processes, which a trace
of the page alone does not show.

*Tried and left:* `content-visibility: hidden` on the parts, which lays nothing
out until they are shown: the scripts measure the parts they fill, so
Tournaments was laid out more often and not less (277 ms against 179). And
`content-visibility: auto` on Tournaments' sections once shown: painting fell
from 137 to 26 ms, and a section not yet reached is as tall as a guess, so the
scroll bar and a link into the page are wrong until it is.

**Tried first, and worse.** Keeping the parts undisplayed under a class on
the root until a last script took it off stopped the jump on Tournaments
and ELO Rankings (0.005 at most) and made Home's worse: the footer was painted
under the introduction and then thrown off the screen by everything
arriving at once, 0.734 in 3 of 5 loads.

**Not done.** Unreviewed Gen AI Charts shifts by 0.08 for another reason,
a chart that grows from 114 px to 275 px when it is drawn. A browser that
is not Chromium still paints between the scripts. And the three pages were
measured as copies served from the laptop, not yet on the site.

`survey.py` and `shift_ab.py`, beside the rest of the rig
(`~/tools/civvis-web-perf` on the laptop), are the walk and the comparison.

## Text nobody could see was measured four times a second (2026-12-06)

Same laptop, www.civvis.ai (`3f46983`, lean) in play, the deck beside the
map with every section shut, which is how the page opens. A second browser
window was busy on the laptop throughout, so the frame rates below are low
for it; the comparisons are of one page against itself.

A 20 s CPU profile put `fitResponsiveType` at 11% of the page's thread.
A 10 s trace said where it went: 3,034 ms of style recalculation in 769
passes, 1,760 ms of it in 299 passes forced by the fitter reading a box
(`responsiveFitBox`), each marked `DisplayLock` on the content of a
`<details>`. Chromium keeps the body of a shut `<details>` under
`content-visibility: hidden` and holds no layout for it; a script that
asks for a box in there makes it style and lay the body out for the
answer. The fitter asked for every fitted run in the deck, shut or not,
each time anything in the deck was written. And something was, four times
a second: five rows of simulation figures (`updateSimulationStatsDisplay`)
in the performance group of Display Settings, two shut sections deep,
34 to 50 writes of each row in 12 s, each write a fit of the whole deck
at 17 to 27 ms. The research line, the war log and the strategy plan
added one more a turn.

**The change** (`app_setup.js`, "Text in a shut section is fitted when the
section opens"): a run in the body of a shut `<details>` is not a target,
the panel is fitted from nothing in the task that opens a section, and
the figures are not written while a shut section holds them.

The block itself, switched on and off on the one live page in
alternating 12 s windows:

| per second of the page's thread | published | with the change |
|---|---|---|
| in the fitter, ms | 154, 116, 134 | 40, 59, 44 |
| style recalculation, ms | 156, 120, 131 | 21, 54, 51 |
| busy in all, ms | 905, 749, 686 | 523, 514, 637 |

(The first published window is the page's first after loading.) The frame
rate in those windows does not separate the two: 18 and 15 a second
published after the first window, 22, 12 and 17 with the change.

**What opens is what opened before.** With the game paused, every section
of the deck was opened in turn under each, with the groups inside it: 17
fitted runs in 8 sections, each read in the task that opened it, before a
frame, and again once settled. All 34 readings (size and clipping) are the
same.

**Not done.** What is left of the fitter (some 48 ms a second) is the
standings' 122 runs, fitted when a turn changes them. `drawPlayerHud` lays
the page out once more a turn than it must (`mapAreaSize` under
`refitMapAreaToChrome`, 4% of the profile), and the sky's frame is measured
with a forced layout (`observedFrameRect`, 2%). Only Edge was measured.

## A turn's repaint on a 4 GB laptop (2026-12-06)

Same laptop, `/test` at `099bc04` (lean), headless Edge at 1536x864 and a
pixel ratio of 1.25, the page's files served from the laptop. The operator's
own browser had the site open and running the whole time and the laptop was
paging (commit 8.0 to 8.6 GB of 10.8, 30 to 300 MB free), so every time below
is high for it and no two windows are alike. What is compared is counts: how
often a thing happened to the same turns of the same world.

**Where a turn goes.** A 15 s profile of play (some 7 turns, 14 frames a
second): `render` is 24% of the page's thread, about 520 ms a turn, and
`drawPlayerHud` is the largest piece of it (1,387 ms of the 15 s). The page
is laid out 20 times and restyled 30 times for each repaint
(`Performance.getMetrics`, 20 repaints). A trace of five repaints says who
asked:

| forced by | layouts | ms | style passes | ms |
|---|---|---|---|---|
| the type fitter (`responsiveFit`) | 15 | 918 | 15 | 195 |
| the Player and Elo floors (`widestPlayerHudText`) | 8 | 118 | | |
| the victory tracker (`fitVictoryTracker`) | 5 | 104 | | |
| the sky's frame (`observedFrameRect`) | 11 | 98 | 18 | 260 |
| the column bars (`syncPlayerHudColumnGrips`) | 5 | 92 | | |
| the map area (`mapAreaSize`) | 4 | 13 | 5 | 81 |
| all of them | 114 | 1,457 | 151 | 721 |

Every one is a layout of the whole document (root node 2; 1,137 objects, 10
to 75 of them dirty). The fitter's are the dear ones, 61 ms each for 63
dirty objects.

**The change.** The Player and Elo columns are held to their widest content,
"measured when the table changes rather than on every repaint"
(`syncRatedPlayerFloors`). The measurement was remembered under a key that
listed the names and ratings in the table's order, and a re-sorted table was
therefore a changed one. The key lists each column's texts in their own
order.

Published and changed pages, alternating in one browser, read from the first
turn at or past 8 to the first at or past 32 of game 132624161:

| | published | published | published | changed |
|---|---|---|---|---|
| repaints | 28 | 28 | 28 | 28 |
| repaints that measured the floors again | 18 | 18 | 18 | 0 |
| probes of the page (`widestPlayerHudText`) | 36 | 36 | 36 | 0 |

Each of those was a probe span for every name and every rating appended to
the body, a layout to read them, and their removal. Two more windows of the
changed page, taken with the row keys of the next paragraph in it as well,
measured the floors again on 0 repaints of 26 and 0 of 28. The frame rate
of these windows follows the laptop and not the page (3.7, 3.6 and 5.9 a
second published, 14.8 changed in a moment when turns came three times as
fast); the claim here is the count.

**Tried and not kept.** Giving each standings row its seat as a `data-key`,
so that a row follows its seat instead of being rewritten as the seat that
now ranks there, on the reasoning that rewritten names put whole name
columns back through the fitter. The fitter's work did not follow it: 65 and
132 fitted runs a repaint published (at 0.95 and 0.24 turns a second), 130
and 94 keyed (at 0.24 and 0.49), which is the turn rate of each window and
not the page. The slower the turns, the more of the fitter's passes are the
ones that fit everything from nothing.

**Not done.** That is the largest thing left: the fitter fits every run from
nothing a second after each turn and at least every four seconds, two or
three layouts of the whole document each time, and on a computer where a
turn takes three seconds that is every turn. The sky's frame is still
measured by forcing a style pass (`observedFrameRect` under `syncSkyNav`),
and the victory tracker and the column bars each force a layout a turn.

`a8ab.py` (one browser, alternating pages, windows by turn) with
`a8-keys-install.js` and `a8-layoutscope.py`, beside the rest of the rig
(`~/tools/civvis-web-perf` on the laptop), are the comparison and the
counts.

## The engine's biggest function (2026-12-07)

The engine reaches the page as one WebAssembly module (15 MB, 3.3 MB under
brotli). A browser runs each function first in its baseline compiler and
compiles a function again with its optimising compiler once it is hot,
whole, on a background thread. On the 4 GB laptop (Node's V8, the engine's
default world, 2026-12-06) the optimising compiles of the first 142 s of
play took 54 s of a core. One function took 13 s of them and held 213 MB
of compiler memory: the advanced AI's turn (`take_turn_inner`, 331 KB of
WebAssembly). The next were the AI's units (112 KB, 61 MB) and the
observer (137 KB, 61 MB). Until a function is compiled the AI runs it in
the baseline compiler's code.

They were that big because LLVM inlines a private function with one caller
whatever its size (a fixed bonus of 15,000 against an instruction cost of
5), and under LTO nearly every function of the crate is private: every
phase of the AI's turn became part of one function. The bonus is a
constant; every other term of the inline cost is an option.
`beta/publish.sh` now multiplies each of those terms by
`CIVVIS_WASM_INLINE_SCALE` (12) for the engine's wasm build only, so the
ordinary decisions are unchanged and the bonus covers a twelfth of the
code. The native binary is built as before. (Since 2026-12-24 a build
guided by a record of games also opens up fewer calls: "Cold code kept out of
hot functions", below.)

Measured on one GitHub runner, the arms built from one revision and run in
turn (four interleaved rounds, play to turn 120 of the bench world in
Node, pull request #6790):

| inline cost scale | 1 (LLVM's own) | 6 | 12 |
|---|---|---|---|
| module, brotli -q 11 | 3,286,594 B | 3,268,398 B | 3,208,543 B |
| largest function | 330.8 KB | 100.1 KB | 97.8 KB |
| functions over 64 KB | 11 | 1 | 1 |
| largest optimising compile | 148 MB | 28 MB | 28 MB |
| all optimising compiles | 5,632 ms | 3,272 ms | 2,911 ms |
| peak memory of the process | 448 MB | 370 MB | 347 MB |
| first 12 turns | 1,088-1,214 ms | 857-898 ms | 842-862 ms |
| to turn 120, median of 4 | 15,168 ms | 15,479 ms (+2.0%) | 15,186 ms (+0.1%) |
| world hash at turn 120 | 8b69b8922baf83af | the same | the same |

With every function optimised before play (eager tier-up) the three were
within 2.4% of each other: the engine is not slower for being in pieces.
What changes is what a slow computer does in the first minutes: less than
half the optimising work, no compile that holds 150 MB, a quarter off the
first turns, a hundred MB less at the peak, and 78 KB less to download.

`tools/wasm_function_sizes.py` lists a module's largest function bodies
(named from the map `publish.sh --symbols-out` keeps), and `publish.sh`
prints the five largest of each build and warns when one is over 100 KB
(`CIVVIS_WASM_FUNCTION_MAX_KB`; 160 until 2026-12-31).

On 2026-12-31 it warned again. With a fresh record of games ("The engine is
compiled from a record of games", below) the compiler laid a second copy of
`production_value`, and of what that calls down to the cities' yields, into
`advanced_support_production`: 2 KB became 174 KB with one record and 134 KB
with the next, which was under the limit of 160 KB and as bad. `production_value` is now
never made part of a caller (`#[inline(never)]`). In Node, four runs each, the
engine of `c52db6313` with its own record, and with this and a record two hours
older:

| | folded | apart |
|---|---:|---:|
| largest function | 133.6 KB | 68.8 KB |
| largest optimising compile to turn 90 | 106 MB, 0.19 s | 17 MB, 0.04 s |
| peak memory of the process, to turn 90 | 377-387 MB | 264-271 MB |
| the same, to turn 200 | 476-481 MB | 356-363 MB |
| 200 turns | 11.7-12.7 s | 12.1-12.6 s |
| processor time of those | 15.0-15.9 s | 15.2-15.4 s |
| module | 17,726,351 B | 17,450,852 B |

## The engine is compiled from a record of games (2026-12-22)

On a slow computer the engine is what a turn waits for: at a quarter of an M5
Max a late turn is over half a second of it, more than all the page draws.
Its profile is flat (the largest function is 2%), so there is no one thing left
to make faster. What was left is how it is compiled: LLVM decides which calls
to open up in place, and which code to keep small, without knowing what runs.

**The change.** Every two hours `engine-profile-auto-2h` compiles the engine with
a counter on every branch, plays two watched games in it and keeps the record
(`tools/engine_profile.py`). `beta/publish.sh` compiles each lane's engine from
the newest one. A record says how often and never what, so the games are the
same; a function that changed since it was made is compiled as it always was.
With no record, or one another compiler made, the engine is built without.

⚠ Which is what happened on 2026-12-24, when Rust 1.101 came to the publish job: from 14:30 UTC the
same revision's engine was 19.5 MB in place of 13.6, and 4.28 MB in place of 3.66 to download, and
nothing said so. A publish whose compiler has no record now makes the first one itself, before it
builds (`to-test-auto-30`, "A new compiler's first record of a game").

Played in Node to turn 165 of the front page's world, both engines at once so
that the host's load fell on both, three games twice (none of them a game the
record was made of), the middle difference:

| | without | with a record |
|---|---|---|
| the engine's own time | 13.2 to 16.7 s | -7.0% |
| of turns 120 to 165 | | -6.7% |
| processor cycles of everything, the browser's compiling included | | -4.8% |
| module, before `wasm-opt` | 23.7 MB | 20.6 MB |
| same games | | yes, all six |

⚠ And on 2026-12-25, when #10034 split two crates off the engine. The compiler puts what a crate
depends on into the names of its functions, so all 27,000 had another name and the day's record said
nothing about any of them. The same revision built with the record of before and with one made after
the split, 12 pairs of whole games on GitHub's Macs, all the same games: the second takes 15% less
processor time (the middle one; they read from 41% less to 19% more). Records are now kept under the
compiler and `Cargo.lock`, so a publish that finds none for its crates makes one.

### The record covers every crate (2026-12-25)

`cargo rustc -- <flags>` hands its flags to the last crate only. The four crates split off the
engine by then had no counters in the build that counts, and neither the record nor the inline
limits in the one that is published; nor had `serde_json`. They now go to every crate, through
`CARGO_ENCODED_RUSTFLAGS`: 15,932 functions of a record ran, where 13,545 did. With it,
`wasm-opt --low-memory-unused`.

One revision, each engine with a record of its own, the same games in both, instructions counted:

| | turns 1 to 100, 3 worlds | whole games, 2 worlds |
|---|---|---|
| flags to every crate, the engine once compiled | -1.2, -0.3, 0.0% | |
| and `--low-memory-unused` | -0.2, 0.0% more | -1.0, -1.1% |
| a first game, the browser's compiling included | -4.2 to -5.7% | -4.0, -4.1% |

The module goes from 15.4 to 14.8 MB, and from 4.84 to 4.68 MB under brotli.

Link-time optimisation of all the crates as one (`lto = "fat"`) did 0.2 to 1.5% more work with the
flags on the last crate, and 0.0 to 0.8% more with them on every crate.

A module's work can be counted to within 0.2% on a computer that is busy with other things, where
its time cannot be told to within 20%: `node --wasm-sync-tier-up` under `/usr/bin/time -l`
(macOS), one process playing a game three times less one playing it once, halved. The first game of
a process has the compiling in it.

A record that is not fresh still helps. One made of a revision 118 engine
commits newer than the engine compiled from it (three days, 13,000 lines) gave
-5.3% of the engine's time and -2.4% of all cycles, in the same six pairs. But
see "A record is of the day's engine for two hours", below.

What was tried on the way, against the engine without a record:

| | engine's time | all cycles |
|---|---|---|
| LLVM's own settings | -5.1% | +10.2% |
| a hot call opened up to an ordinary call's size | -5.6% | +6.1% |
| and LLVM's weighing of time against code switched off | -1.8% | -2.2% |
| **and the time weighed once, not eight times (kept)** | **-7.0%** | **-4.8%** |

With a record LLVM opens up a hot call whenever eight times the time saved is
worth the code, whatever the size: functions of 220 to 300 KB, which a browser
compiles whole.

Tried and left out:

- A record from the native program (`civvis site-bench`) for the browser's
  engine. Its functions have another shape on a 64-bit computer: 23% of the
  record's weight fitted.
- Short copies done in the engine. The engine copies memory 279,000 times a
  turn, nine in ten of them under 128 bytes, and each is a call out of
  WebAssembly. One function doing the short ones, put in place of every
  `memory.copy` of the finished module: 0.9% in six of six pairs. Not worth a
  step that rewrites the module.
- The browser's threshold for optimising a function, from 13 million down to
  200,000: no difference, so little of the time is spent in unoptimised code.
- The `#[cold]` marks (2026-12-24). 155 functions carry one because a native game on a flat
  map hardly calls them, and some, the globe's distance first, are among the busiest of a
  browser's. Without the marks, and with a record made without them, the engine took 0.2% less
  time in twelve pairs, which is nothing: the record has already said it. With a record made
  while the marks were there it took 3.5% more time and 5.6% more instructions, which is what a
  record costs that does not fit the source.

### A record is of the day's engine for two hours (2027-01-01)

A record goes by the names of functions, and the compiler puts into a method's
name how many `impl` blocks stand above it in its file. One block more, and every
function below it has another name. Of a late turn's time in a browser, this much
was spent in functions that the record of 2026-12-31, 10:27 UTC, knew nothing
about, or knew as they no longer were:

| the engine published at | of a late turn's time |
|---|---|
| 11:12 UTC | 0.6% |
| 12:18 | 10.2% |
| 16:14 | 13.5% |
| 21:12 | 19.5% |
| 23:41 | 22.1% |

`quickest_road`, the busiest function of all, was among them by the evening. Such
a function goes without what a record gives, and without most ordinary inlining
too: `inline_limits` is strict with what a record does not call hot.

One revision, compiled from that record 15 hours later and from one of the same
day's engine. Each turn's quickest play of eight, in Node, all the same games:

| | turns 50 to 109 | turns 110 to the end | first game, turns 1 to 49 |
|---|---|---|---|
| four players, seed 7 | -5.4% | -5.7% | +0.7 s |
| four players, seed 8 | -5.2% | -4.7% | +0.7 s |
| six players, seed 7311001 | -4.3% | -5.2% | +0.6 s |
| six players, seed 7311002 | -3.4% | -2.4% | +0.5 s |

The last column is what a fitting record costs: 4.7% more to download (4.78 MB in
place of 4.57), and more for the browser to optimise in the first minutes. It is
counted here on the game's own thread (`--wasm-sync-tier-up`); a browser does that
work beside the game where it has a core to spare.

So the record is made every two hours, not once a day. It takes ten minutes of a
runner and nothing waits for it.

Left out: a record of the two games to their end (turns 167 and 194), not to turn
165. Late turns were as fast as with the shorter record (-4.6% and -4.5%, the
mean of the four), and the first game's start took 0.2 s longer.

⚠ Pairs of whole games on GitHub's Macs (`wasm-paired-cost`) read from 8% less to
11% more processor time for the same two engines. They prove the same games, and
say nothing about a difference under 10%.

## Cold code kept out of hot functions (2026-12-24)

A browser compiles a hot function again, optimised, and whole: the parts that never
run too. A game to turn 160 had 2,200 functions compiled so, 6.5 MB of WebAssembly
and about a fifth of all the processor time the engine used. On a computer with cores to
spare that work is done beside the game. On a small one it is done instead of it.

**The change.** The record of games (above) says which blocks hardly ever run.
LLVM now moves those into functions of their own (`-hot-cold-split`, in `GUIDED`,
`tools/engine_profile.py`), and opens up fewer calls (`inline_limits`,
`beta/publish.sh`): the hot ones are chosen by the record, and the rest only made
functions larger. Without a record the build is as it was.

One source, built by CI, both engines at once, a game a pair, to turn 160 in Node;
none of the games is one the record was made of, and each pair played the same game:

| six pairs, middle difference | the engine's thread | to turn 40 | all processor time | peak memory | module, brotli |
|---|---|---|---|---|---|
| splitting alone, up to 4 values handed over (LLVM's) | -0.4% | -1.4% | -2.1% | -7% | +0.2% |
| up to 12 | -1.2% | -3.4% | -4.9% | -11% | +1.4% |
| fewer calls opened up (75), no splitting | -0.3% | -4.3% | -7.4% | -10% | -8.2% |
| both, 12 values, 75 | -1.2% | -6.8% | -10.8% | -12% | -6.1% |
| 12 values, 30 | -0.9% | -7.1% | -13.3% | -15% | -10.5% |
| **24 values, 30 (kept)** | **-1.7%** | **-7.8%** | **-14.5%** | **-16%** | **-10.0%** |
| 12 values, 5 | -0.5% | -6.2% | -14.0% | -16% | -14.1% |
| 12 values, 30, inline cost scale 24 | +5.9% | +0.8% | -10.9% | -20% | -14.9% |

(The number after the values is `inline-threshold`; the other limits went down with
it. The first two rows are of a source one commit newer, against its own baseline and
with a quicker brotli.)

| the kept one | the engine's thread | to turn 40 | all processor time |
|---|---|---|---|
| one thread for everything (4 pairs, to turn 120) | -10.4% | -10.2% | -22% |
| this computer's slow cores (3 pairs, to turn 80) | -3.4% | -7.9% | -24% |

On the page at full speed, from opening it: Chrome reaches turn 40 4% sooner (10 of 12
pairs) and WebKit 5% (4 of 4); turn 110 comes 1.6% and 2.5% sooner. The first turn is
6 to 14% sooner in WebKit and within the noise in Chrome. Firefox was not measured.

## The engine says which branches are rare (2026-12-23)

The record of games above guides the compiler that makes the module. The
browser compiles it once more, to machine code, and knew nothing of any of it:
both sides of every branch were laid out in the way of the common one.

**The change.** A module may carry a section that says, for a branch, whether
it is likely taken (`metadata.code.branch_hint`). `tools/engine_hints.mjs`
makes it as the last step of `beta/publish.sh`: it plays one watched game in a
copy of the finished engine that counts every branch both ways, and names those
that go one way at least 19 times in 20, if the game came to them 3,000 times.
That is 32,000 of 387,000 branches. The code is untouched, so the games are the
same, and the same engine always gets the same section.

Measured on the engine `/test` served that day, already compiled from a record:
the engine with and without, each in a worker of its own, both at once on the
same game to turn 170, the middle difference of its pairs:

| | engine's time | pairs |
|---|---|---|
| Chrome 157 | -6.4% (-5.6 to -6.7) | 8 |
| WebKit 27.2 (Safari) | -5.5% (-4.9 to -6.0) | 6 |
| Firefox 162 (to turn 110, an engine without a record) | -0.4% (-0.1 to -0.9) | 4 |

That was with hints from 1,200 times up. In Node, with Chrome's compiler and
all of the arms at once, the 3,000 kept gives -5.7% where those give -6.1%, for
two thirds of the bytes. The first world and the first thirty turns take as
long as they did, and the module 3 ms more to compile in Chrome and 1 in
WebKit.

**What it costs.** 130 KB of 16.7 MB, 68 KB of the 4.0 MB that a first visit
downloads (1.7%), and about 4% more of the difference that a returning one
does. Counting takes 9 s on an M5 Max, beside the pages while they are filled.

What counts as rare, on an engine without a record and with hints counted in two
games to turn 170 (Node, six pairs each):

| the rarer side, at most | 0.5% | 2% | 5% | 10% | 20% | 35% |
|---|---|---|---|---|---|---|
| engine's time | -5.7% | -5.7% | -5.7% | -4.3% | -2.6% | -1.1% |

A branch that goes the other way one time in ten is not rare: the browser moves
that side out of the way, and going there costs more than it saved.

The section names places in the finished file, so it is made after `wasm-opt`
and nothing may rewrite the module behind it. When the tool meets an
instruction it does not know, or Node is missing, the engine is published
without hints and the run carries a warning.

**That warning stood on 21 publishes of 22 up to 2026-12-25,** and the engines
went out without hints. The copy that counts kept its counters at address 0
until the engine had answered a first call, the one that asked it for their
room. That call is counted too: three of its counts landed in the text of the
rules, which then would not parse. Where they land follows the order the
compiler puts the functions in, so one build in some was whole. The counters
now get memory of their own before the engine runs at all. On the engine `/test`
served that morning the hints are worth -4.7% in Node (the middle of twelve
pairs, six worlds to turn 130, the same games).

## A patched engine keeps its compiled code (2026-12-24)

Chrome keeps the code it compiled for the engine and the next visit takes it up: a
tenth of the compiling, and the first turns at full speed. It does so only for a
response out of its own HTTP cache. Tried one by one, three visits each: an engine
from bytes, from a `new Response` around them, and from Cache Storage are compiled
from nothing on every visit.

A returning browser patches the engine it holds (`beta/engine_delta.mjs`)
and runs it from bytes. So after every update the first visit kept nothing, the
second ran the whole engine out of the cache for the first time and compiled all of
it again, and only the third was quick. The front page is updated up to four times a
day.

**The change.** When the whole engine has arrived behind a patched one, the engine's
thread compiles it from the cache too (`keepCode`, `beta/worker.js`). A browser process
has one copy of the code of a module, so that takes 20 ms and compiles nothing again,
and what the running engine has compiled is kept beside the cached one. Only in
browsers made of Chromium: Safari and Firefox would compile it a second time.

The front page and then `/test` three times, in one browser profile, from a copy of
both lanes; the middle of three rounds:

| | first turn | turn 40 | turn 100 | compiling, processor time |
|---|---|---|---|---|
| patched visit | 0.42 → 0.45 s | 1.29 → 1.32 s | 3.39 → 3.29 s | 4.1 → 4.0 s |
| the visit after it | 0.41 → 0.33 s | 1.33 → 1.07 s | 3.37 → 2.95 s | 4.0 → 0.5 s |
| the third | 0.30 → 0.29 s | 1.01 → 0.97 s | 2.84 → 2.54 s | 0.4 → 0.4 s |

That is on eighteen cores, where the compiling is done beside the game. The first
visit after an update still compiles everything: the code belongs to the file, and
the file is new.

## Doctor Strange: a menu written anew has every form read again (2026-12-24)

Doctor Strange was the slowest page of the site: eleven worlds, each a page of its
own in a frame, 21 pictures a second at quarter speed with the thread never idle. A
sixth of that was none of ours: Chrome's autofill. When a menu's choices are written,
or its value set, Chrome reads every control of that page (505 on ours) and sends the
browser some 100 to 150 KB about them, and the browser asks the frames around it, seven
at a time, to read theirs again. Buttons, inputs and the words of a choice do not do
it (tried one by one on a bare page); menus do.

Two menus were written while time ran, and neither could be seen or opened:

- **Create Branch**: each of its choices names the turn, so all were written every
  turn. While it is disabled only its face is written now, the words of the first
  choice.
- **The map search's civilizations**, in filters that are shut: a seat's list is of
  who it has in sight, which changes nearly every turn. It is filled when the filters
  are opened, or while the map is searched by it. This is every page with a seat:
  "Watch as" had 28 readings in 8 seconds, 8 ms each at quarter speed.

In the worlds' pages the picker of whose view is shown is not kept either. The
debugger's own bar and its head to head, both out of sight on this page, are no longer
drawn for each thing a world says (some forty times a second), and the two tables
write what changed into the rows that stand (`patchHudMarkup`).

At quarter speed, seven rounds by turns, the scripts before and after on the live page:

| | before | after |
|---|---|---|
| form readings | 167 ms a second | none |
| pictures a second | 21.5 | 25.4 |
| nine pictures in ten within | 83 ms | 67 ms |
| turns a second, eleven worlds | 2.1 | 2.2 |

What is left is drawing: the worlds' maps are half of the page's script.

## A first map was built as a tree to be written out once (2026-12-22)

A page that holds no map is sent all 3,242 tiles, about 2.3 of the 2.5 MB of
its first document. The engine built each tile as a `serde_json::Value`, a tree
of thirty-one allocated keys, wrote the text from the tree and dropped it. A
module's memory never shrinks, so what those trees took stayed taken for the
whole visit.

**The change** (`src/obs.rs`, `src/wasm.rs`): the browser's `/state` asks for a
whole map as text. Each tile is written straight from its typed document, whose
fields are declared in the tree's order, and the text is put in the document's
place for it. A later turn still sends only the tiles that changed, built as
before. The socket server is unchanged.

Measured in Node, one module with the change switched off and on, a new process
for every visit so each compiles from nothing, as a first visit does:

| | off | on |
|---|---|---|
| first document, median (30 pairs, faster in all 30) | 34.5 ms | 27.0 ms |
| the same again, once compiled | 13.8 ms | 6.6 ms |
| the module's memory after it | 41.4 MB | 33.1 MB |
| the module's memory at turn 60 (4 worlds) | 69.0 MB | 60.2 MB |

The text is the same byte for byte
(`a_marked_frame_builds_exactly_the_tiles_it_sends`), and four worlds
played to turn 60 gave the same documents.

Tried the same day and left out:

- Adding up the starting regions' distance walks as they go (44% of making a
  world, natively): 4 ms of 135 in the browser's build, for ninety lines. Sixty-four
  walks at once with bits was slower than the walks.
- WebAssembly's vector instructions (`+simd128`): 30.1 against 29.5 ms a turn,
  the same worlds. Not worth a browser requirement.

## What the AI was thinking was a tree too (2026-12-23)

A turn's document is 513 KB of text between turns 60 and 150 of a site game,
and the largest part of it is not the map: it is the AI's reasoning, 138 KB,
some 500 lines a turn. Units are 117 KB, cities 105, changed tiles 60.

Each line was copied out of the journal, copied again into a tree of up to
eight allocated keys, written out from that tree and dropped. To find the new
ones, all 6,000 lines the journal keeps were read, though ids only grow.

`Journal::each_since` finds the first new line by halving and shows each to
its reader where it is. `Session::reasoning_text` writes them out as they come,
and `write_document` (`src/obs.rs`) puts that text in the answer where a
placeholder stands, as it does with a first frame's map. The socket still
builds the tree (`reasoning_json`): it adds to the document afterwards, and
`the_reasoning_written_as_text_is_the_same_document` holds the two together.

Engine time 1.6% down (8 of 8 pairs, -0.8 to -2.0), the same games. Sending no
reasoning at all is worth 1.8%, so there is next to nothing left in it.

Not done: leaving the lines out while no panel shows them. It would save the
page nothing it could be seen to save (77.1 against 77.9 ms of work a turn at a
quarter of this computer's speed, 6 pairs), and a panel opened late would have
to ask for all it had missed.

### Half of what a unit said was read by nobody

Two hundred units a turn were 6,800 keys of a tree, 117 KB when written. Half of
that was fourteen fields no page names (`extra_first_promotion`,
`started_turn_in_zoc`, `host_embarked`, ...), nearly always zero: the engine
needs them, and a unit is written whole because a save needs them too. Eleven
fields of a city were the same, 16 KB.

In a frame for the page those fields are left out (`no_page_reads` in
`src/obs.rs`), and the units are written from the units themselves
(`units_text`). A save, the socket's document and every other reader have all of
them. `a_page_is_sent_all_but_what_no_page_reads` compares both documents field by
field and holds the list of what is left out; `beta/unsent_fields_test.py` looks for
each name of it in every script and page under `web/` and `beta/`, and runs for a
change to a page, which the Rust suite does not.

The document went from 513 to 438 KB a turn, and engine time 1.6% down again
(8 of 8 pairs, -1.4 to -1.8), the same games.

### And the other long lists

Cities (90 KB), the tiles that changed (60) and the units' trails (32) were
still trees. `src/obs/listed.rs` has a list that is either: `Listed` takes each
entry's fields by name (`Fields::put`) and keeps them as a tree for whoever
reads or adds to the document, or as text for the page. So a city's fields are
named once, in `live_city`, for both. A patch's tiles are written as the first
map's are (`TileText`), and `hand_over` passes every such text beside the marks.

Engine time 3.7% down (8 of 8 pairs, -2.8 to -4.7), the same games, and the same
document: 367 frames of three games were compared field by field with the old
engine's, watching everybody and then one seat that kept finding land.

What is still a tree is small: players (34 KB), the observed seat (11), events.

## Watching one civilization repainted the ground it could see (2026-12-22)

"Watch as" a civilization ran a slow computer at 9 frames a second. Of a turn
of 110 ms, 46 went to the painted ground: 300 cells a turn against 30 in the
global view, most of them on turns that changed no land at all. Whenever a cell
came into sight or left it, it was painted again with its six neighbours.

The terrain is not in that picture; the graphics processor dims it. In it are
the inks above the terrain, and seven of them fade out of sight: roads, coasts,
cliffs, rivers, ice, volcanic soil and fallout. Each is drawn by one cell with
that cell's own sight.

**The change** (`planetGpuMapDirtyCells`, `web/assets/app.js`):

- Sight repaints a cell only if it carries such an ink
  (`planetGpuMapSightShows`), without its neighbours. A cliff takes the water
  it stands in along (its foot is .3 of a cell out).
- A tile that is found repaints a neighbour only if that one's ink looks across
  to it (`planetGpuMapFoundShows`).
- Two old flaws of a pixel or thirty, seen while comparing: a patch asks .35 of
  a cell round it for ink, not .25, because of that cliff foot; and groups of
  roads, cliffs and rivers are laid in one fixed order, since a patch met them
  in another order than a whole face and put the other cliff on top.

`/test/?game=132624161` served from disk, lean, a quarter of an M5 Max, three
pairs alternating, five seconds after pressing "Watch as":

| | before | after |
|---|---|---|
| cells painted a turn, and the time for it | 305, 46 ms | 62, 21 ms |
| frames a second | 8.8 | 12.2 |
| turns a second | 8.7 | 10.8 |

After 25 turns and more of moving sight the globe differs from a fresh painting
as little as before: edges, 2 of 255 on average.

`beta/globe_patches_test.py` holds which cell each ink takes along, and fails
when an ink that fades is added without telling `planetGpuMapSightShows`.

## Every tile found sent the whole map again (2026-12-22)

"Watch as" was still the slowest view. A turn is sent as the tiles that changed,
but only between two lists of one length, and a civilization finds land on three
turns in four. Each of those sent every tile it knew: 1,400 to 1,900 of them, a
megabyte of the 1.3, for the hundred that had changed. Every tile object was new
to the page then, so all it keeps by tile was worked out again.

**The changes:**

- The engine keeps where each tile of a seat's list stands. When the list before
  is this one with some missing, it sends `tiles_added` (where the new ones go)
  and `tiles_changed` (the new and the changed), and `tiles_known`, how many the
  page must hold (`tiles_added` in `src/obs.rs`, `deliver_browser_tiles` in
  `src/wasm.rs`). The native server still sends such a list whole.
- `adoptTiles` puts the new tiles in their places and keeps the list before with
  gaps there (`tilesBefore`), so whatever compares a tile with the one at its
  index works for a grown list too: painted ground, marks, wonders, minimap,
  the globe's colours, borders.
- What came into sight or left it is worked out once a turn (`sightMoved`) and is
  all the minimap and the globe's colours look at again.
- A mark's fade out of sight is the graphics processor's now. It was painted into
  the mark, so each tile that sight moved over had its mark painted and sent
  again, and the whole sheet made smaller for the distance again. Where the
  canvas stamps the marks (`planetMarkStamper`), it fades them as it stamps.

`/test/?game=132624161` served from disk, lean, a quarter of an M5 Max, four
pairs alternating, after pressing "Watch as":

| | before | after |
|---|---|---|
| tiles sent on a turn that finds land | 1,427 to 1,934 | 60 to 380 |
| frames a second | 11.9 | 14.9 |
| turns a second | 9.8 | 11.4 |
| drawing a turn (profile) | 63 ms | 45 ms |

The global view costs what it did.

**Two things look different.** Marks out of sight are all equally faint: some
(lumber camps, mines, stone) stayed bright, because the shadow under them
(`contactAO`) set the canvas back to full strength. And a sheet of marks is of
one zoom: it is kept while the camera moves, and a mark painted on it meanwhile
took the words and plates of the camera's own zoom. A camera that follows an
empire crosses such a step and comes back, and a few marks were left with the
wrong ones (`marks.scale`).

After 60 turns of patches the page's tiles are the whole list's, and the settled
globe differs from a fresh painting as little as before (edges, 2 of 255 on
average, some twenty comparisons). Compare at one ground radius. Ink is kept while the zoom drifts by 2%, so a fresh
painting has lines of another width and looks like a fault.

## A lens put the globe back on the page's canvas (2026-12-22)

Every map lens stood the whole-globe path down (`planetGpuMapDeclines` said
"lens"), so the page painted each tile's ground, grid, coast, road and landmark
by hand again, on every frame, to lay one flat colour over it. A lens does not
change the ground. Two of the eight numbers a cell sends the graphics processor
were unused (`iMark.zw`): they now carry the lens's colour, packed into one, and
how strongly it is laid, and the ground's shader mixes it in last, over the ink
and the landmarks, where the page laid it. A turn sends only the cells whose
tint is not what it was (`planetLensTints`), and that has to be asked of every
cell: a city that changes faith changes its tiles' colour, and none of the tiles
is a new object.

What a lens writes stays on the page's canvas: a number on a tile, a ring or a
bar at a city, a continent's name. Units and city badges have to come out over
it and the batched overlay's lie under that canvas, so a lens that writes has
them painted by the page (`planetLensWrites`); Political and Government write
nothing and keep the overlay. A natural wonder is on the page's canvas, so its
tint is too. The Settler lens is only outlines, drawn over the same ground. The
Empire lens repaints the ground in two materials and still takes the old path.

Two smaller things went with it. The Power and Loyalty labels were stroked as
text on every frame and are now pictures from the city names' store. The Settler
lens measured every free tile against every city on every turn; the answers are
kept for as long as the cities stand where they do (`settleTooNearCity`).

Lean page at a quarter of this Mac's speed, a game running, frames a second,
two runs each way in alternating order on a busy machine:

| lens | before | after |
|---|---|---|
| Power | 11 | 31 |
| Loyalty | 12 | 30 |
| Tourism | 19 | 36 |
| Appeal | 19 | 31 |
| Religion | 20 | 30 |
| Continent | 22 | 31 |
| Political | 22 | 33 |
| Government | 23 | 31 |
| Settler | 12 | 19 |
| Empire (unchanged) | 16 | 16 |
| no lens | 36 | 39 |

Dragging the globe under the Political lens: 22 to 45. Zooming: 10 to 23.

Checked by drawing the same frame both ways in one script turn, every lens, at
four zooms, lean and full, over the world and as one civilization. The two differ
by less than the plain map drawn both ways does (edges of lines, which the
bake softens). That check caught the one mistake: the first version wrote
Appeal's numbers on the sea, which has an appeal but is not coloured by it.

One thing looks different on purpose. Tourism's colours are measured against the
strongest tile in the world; they were measured against the strongest one on the
side in view, so they shifted as the globe turned.

## In a zoom the globe only moved when a turn did (2026-12-22)

A frame counter counts refreshes, not pictures. On a slow computer at Max speed
a zoom read 16 to 25 frames a second, and every picture of the globe in it was
a turn's: a ready turn was painted on the very next frame, whatever a hand was
doing, and the camera's own pictures were held to half of the time that was
left, which another turn had always taken by then. The zoom moved about ten
times a second. A fast computer was held to every other refresh by the same
half.

**The change** (`web/assets/app.js`, `handOnCamera`):

- While a hand is on the camera (a drag, a wheel, a pinch, a throw still
  gliding, and .15 s after), the camera may paint on every refresh, and a turn
  that is ready waits in `specFrame` until the last one has been paid for twice
  over, .4 s at most. Turns so take a third of the time (a seventh since
  2026-12-25, below). Nobody touching the globe, nothing changes; automatic
  camera moves do not count as a hand.
- A drag asks for its picture and gets one a refresh. It painted on every move
  of the mouse, a third of them never seen, and the minimap with each; the
  minimap now keeps the pace it has in a zoom.
- City names are made again at every whole size. In a zoom that was fifty at
  once, up to 180 ms. A picture now spends about 6 ms on them; the others wear
  the size they have, and a name that has none yet comes a picture or two later.
- The painted ground is not renewed while zooming out (it only gets smaller),
  nor the terrain marks at each new detail: both wait for the camera to stop.

Measured on `/test/?game=132624161` served from disk, counting only refreshes
that show a new picture, old (the section below) and new alternating:

| | before | after |
|---|---|---|
| lean, quarter of an M5 Max: a zoom (3 pairs) | 11 a second, longest gap 244 ms | 25 a second, 105 ms |
| the same: a drag | 32 a second | 45 a second |
| turns a second in the zoom, in the drag | 11, 11 | 6, 10 |
| full effects, full speed: a zoom (2 pairs) | 33 a second | 58 a second |
| turns a second in that zoom | 13 | 12 |

Once the hand is off, the picture on the stage is pixel for pixel a fresh one,
names included (five cameras, lean).

`beta/frame_budget_test.py` (`HandOnTheCamera`) runs the turn loop, the drag and
the names on a clock of its own; `beta/globe_patches_test.py` holds what waits.

### A hand gets six parts of seven (2026-12-25)

On a computer at a quarter of the speed, a third of the time was still too much:
a turn holds the page's thread for 50 to 100 ms, and a zoom that lasts .7 s met four
of them. A turn that is ready now waits until the last one has been paid for **six**
times over, 1 s at most (`HAND_TURN_WAIT`). The turns are not lost, they come later,
and the engine computes no faster than they are taken.

Three more things a zoom waited for:

- **A font for every size of a health bar.** The figures on it were written at the
  size the bar had, so a zoom asked for some 250 fonts that nothing would use again.
  Chrome keeps fifty to a canvas, so the city plates' fonts were thrown out with them
  and made again. The figures now keep to one font of 10 px and the canvas grows them
  (`inOneFont`): 20 to 30 fonts a zoom, and what the bars cost in one fell from 59 to
  12 ms at a quarter of the speed. Drawn both ways at six sizes, one of the 30,240
  values of the largest is off by 39 of 255, and none of the other five by more
  than 6.
- **The first use of a sign.** The browser looks for a font that has a star at the
  first star, one call that cannot be split: 57 to 75 ms at a quarter of the speed,
  in an idle moment, but the globe stood still for it. A worker now asks first
  (`sendForMapLetters`), and what it has found is found for the whole process:

  | first uses at an eighth of the speed, ms | star | hexagon | figures | all eight |
  |---|---|---|---|---|
  | the page alone | 152 | 55 | 17 | 283 |
  | after a worker has asked | 4.5 | 5.7 | 1.6 | 38 |

  Starting the worker holds the page for .4 ms at most. It answers after 30 to 105 ms
  and is let go. The page still asks for each afterwards: where fonts are kept by
  thread, or there is no such worker, that is how they are found, as before.

Measured with both versions side by side at the same moment, a hand zooming and
dragging a running game (before / after). Pairs in which one game had ended were left
out: an ended game leaves the whole computer to the camera, and as turns came faster
before, that version's ended first and its last zoom ran at 60.

| | pictures a second | nine waits in ten under, ms | longest, ms | turns a second |
|---|---|---|---|---|
| globe, zoom, 1/4 speed | 33.6 / 43.0 (more in 12 of 12) | 57 / 40 | 85 / 67 | 5.5 / 2.8 |
| globe, zoom, 1/8 speed | 14.3 / 18.9 (10 of 12) | 143 / 113 | 242 / 167 | 2.7 / 1.7 |
| flat map, zoom, 1/4 speed | 29.8 / 36.7 (12 of 12) | 57 / 47 | 87 / 75 | 5.9 / 3.2 |
| globe, drag, 1/8 speed | 42.3 / 48.9 (6 of 6) | 43 / 36 | 92 / 106 | 3.9 / 1.7 |

A computer at full speed keeps its 60 pictures and its six turns a second.

## A zoom painted the whole globe in one frame (2026-12-22)

The coasts, borders, roads and rivers are painted once into the six faces of a
cube and the graphics processor turns them. A zoom needs them sharper, so about
once a second while the camera moved every face on the stage was painted again
in one frame: 150 to 460 ms on a slow computer. The terrain marks had the same
habit whenever their size changed (60 to 350 ms). And when a zoom outran the
painting, or came back out, the ground was inked cell by cell at twice a
frame's cost.

**The change** (`web/assets/app_setup.js`, `planetGpuMapBakeLines`):

- A face is painted and kept in squares of at most 512 pixels a side. Squares
  that are not on the stage wait until the camera brings them round.
- A sharper ground is made beside the one on show, about 8 ms of squares a
  frame, and takes its place once every square on the stage is painted and the
  turns that passed meanwhile are in it. The marks' sheet is made the same way,
  a row at a time. A sheet begun during a zoom is finished at the size it was
  begun: started again at every size on the way, the first marks of a zoom from
  afar were missing for two seconds.
- While the camera moves the new ground is half as sharp, a quarter of the
  painting. The full one is made as soon as it stops, also on a paused game,
  which used to keep the soft one.
- The ground on show is stretched up to four times and shrunk up to eight
  before the cells are inked one by one (it was two either way).

Zooming in and out twice on `/test/?game=132624161&fx=lean` served from disk,
page thread held to a quarter of an M5 Max, three runs each in the order new,
old, old, new, new, old:

| zooming, playing | before | after |
|---|---|---|
| longest frame (mean of 6 zooms) | 481 ms | 169 ms |
| slowest 5% of frames | 228 ms | 117 ms |
| frames a second | 18 | 25 |
| turns a second | 6.5 | 7.7 |
| page held up, whole run | 9.6 s | 6.9 s |

What is left in the longest frames is a turn landing in the middle of a zoom.
Dragging the globe straight after a zoom stays at 60 frames a second with
squares still waiting.

The picture once the camera has settled is the one a fresh painting gives. Late
in a game, on six cameras: with full effects fewer than one pixel in a thousand
differs, by at most 27 levels of 255; on a lean page about 1% do, by at most 66
and 1 to 3 on average, all of it edge softness along borders.

`beta/globe_patches_test.py` holds it: the squares cover the globe and every
point on the stage is in one that shows, a zoom spends its few milliseconds a
frame, a turn that passes meanwhile is in the new ground, and nothing is left
behind on the graphics processor.

## The page waited for the graphics process to answer (2026-12-08)

Same 4 GB Windows on ARM laptop, Edge, www.civvis.ai through the caching
relay (`/test/`), boot traced with the `gpu` category. The graphics
process does all its work on one thread: this page's WebGL, and the
painting of the page and its canvases (`RasterDecoderImpl::DoEndRasterCHROMIUM`,
150 ms to 1.2 s a task while the world first comes up). A WebGL call that
returns an answer (getError, a link or compile status, readPixels into an
array, a uniform's location before the link is known) sends a command and
waits for that thread to reach it, behind everything queued before it
(`CommandBufferProxyImpl::WaitForGetOffset` in the trace).

The whole-globe painter asked five kinds of question while the world came
up: getError once per new bake (to catch a refused texture), readPixels on
its first frame (to catch a driver that draws nothing), the compile status
of each of its four shaders and the link status of each of its two
programs one after another, and the same for the narrow surface's program
at context creation. In one boot trace of the page as published, the
page's own questions held its thread 2,537 ms: getError 1,020 ms after the
first bake and 699 ms after a later one, readPixels 271 ms, link statuses
449 ms, compile statuses 98 ms.

**The change** (`app.js`, "planetGpuWhenDone"):

- The first frame is read back into a pixel buffer and read from it once a
  fence has signalled. Asking a fence does not wait, and neither does the
  read after it.
- The whole-globe painter asks no getError. A refused texture shows as a
  black disc, like a driver that draws nothing, so the read-back is done
  again on the first frame with a bake or mark sheet larger than any
  before. Out of memory, Chromium loses the context, which the page
  already handles. A getError asked from a timer once a fence after the
  bake had signalled still held the page 1,216 ms: it waits for whatever
  the graphics thread is doing, not only for this page's work.
- Both programs are compiled and linked before either is asked about, and
  a shader's own status only to say why a link failed. The surface's
  program is asked about on the surface's first frame, and its getError
  waits for a fence on WebGL 2. `KHR_parallel_shader_compile` is enabled.
- The GPU canvas is made at the map's size, so its context's first drawing
  buffer is the one it draws into.

| one boot each, same relay | published | changed |
|---|---|---|
| getError asked by the page | 2, 1,719 ms | 0 |
| readPixels | 1, 271 ms | 0 |
| shader compile statuses | 6, 98 ms | 0 |
| program link statuses | 3, 449 ms | 2, 192 ms |
| drawing buffers made (two framebuffer checks each) | 5 | 3 |

Counted from the traces (`trace_stream.py ... grep "=Renderer" CrRendererMain`).
The laptop was paging throughout, so the boot times of those runs follow it;
the claim is the count.

**What is left.** Every drawing buffer the browser makes for the GPU canvas
asks getError itself (`DrawingBuffer`), so each resize of that canvas waits
for the graphics thread: 331 to 947 ms on the resize that follows the HUD's
first change of the map area, in a turn's render after the first. In 30 s of
play (turns 5 to 46) there was none. Making the map area settle before the
globe is first drawn would take those away.

## A turn's globe was painted, wiped and painted again (2026-12-08)

Same 4 GB laptop and relay. A script added before the page's own wrapped
`draw()` and `render()`, and logged every globe paint with the render it
belonged to. `render` painted the map first and the panels after it, and
the standings fit the map area to the rows they hold. When that refit
moved the map area, it wiped the canvas, and `refreshMapArea` painted the
globe and the chart again. That happens on every first visit, and on every
turn on which a civilization is met or falls. A camera reframed for the
standings' new edge painted once more on its own.

The deck and the standings are now laid before the map is painted, while
`render` still owes the paint. Neither a refit nor a reframe paints on
that way through: the canvas is sized and the camera placed first, then
the globe is painted once. It is still one task, so the map, chart,
panels and controls still show the same state in the same frame.

| one boot each, globe paints in a render | published | changed |
|---|---|---|
| first render | 4 (894, 93, 17, 13 ms) | 1 (1,025 ms) |
| second render | 3 (149, 138, 11 ms) | 1 (87 ms) |
| third render | 1 (112 ms) | 1 (254 ms) |

The claim is the count. The laptop was paging, so one paint's length
follows the laptop more than the code.

## Folding the deck painted the map four times (2026-12-23)

The button that hides the command deck took 420 ms to answer at a quarter of
an M5 Max. The click fitted the map to its new width and painted it, moved its
focus and painted it again. Then the standings' size observer found the table
in a wider band, drew it again and fitted and painted the map twice more, all
before the first frame. On the way the page was laid out seven times, about
17 ms each, by reads that came just after a write.

`paintMapOnceAfter` holds the map's paint for the last step of a layout. The
click now gives the table its new band itself, so the observer finds nothing
to do, and the table leaves the fit and the focus to the click, which does
both anyway. The table's width is asked for before the first write, the map
area's size once, and the bars between the columns are placed in the frame's
own layout. And a globe that changes size because the panels moved is shown
with the ground it has until they are still, as in a zoom: 40 ms of painting
ground had been inside the click.

| click to paint, matched pairs | before | after | middle of the pairs |
|---|---|---|---|
| hide, a quarter speed, lean page, 16 pairs | 420, 368 ms | 252, 232 ms | -180, -136 ms, better in 16 |
| show, the same, 16 pairs | 260, 216 ms | 260, 200 ms | none |
| hide, full speed, every effect, 10 pairs | 120, 80 ms | 104, 72 ms | -40, -24 ms, better in 8 |

(Two figures: the first and the second time in one visit.) Showing the deck
never had the extra paints. It did leave the map fitted to the taller table
it had before, 24 px short of the new one's edge at 1366 by 768, until
something else moved. It is fitted to the table on show now. Every other box
of the panels, and the type in them, came to rest the same at four window
sizes. A first visit is neither faster nor slower (8 pairs).

## A turn laid the page out eleven times (2026-12-08)

Same 4 GB laptop and relay, 20 s of `/test/` play traced with
`devtools.timeline` and its stacks. A box read after the page has changed
makes the browser lay the page out before it can answer. Nothing on the
page is a relayout boundary, so every layout started at the document
(one root at depth 1, about 1,300 objects). For each state the page drew,
scripts forced about eleven of them: the text fitter two or three times,
then the standings' column bars, the victory tracker's rail, the sky's
frame, the camera's focus, the deck, the build marker and the minimap's
geometry once each.

Two of those reads had nothing new to learn, and they no longer ask:

- **The sky's frame** read the canvas's box on every call, to place the
  live research box. That box is hidden in the spectator's viewer, and
  `liveControlsBox()` now reads the canvas only once the box shows.
- **The victory tracker** asked its rail for its size, and a path for its
  width, after every turn had patched the standings. The rail is the
  panel's `1fr` row and moves only on a resize. Its box is kept from a
  ResizeObserver, which watches the border box so a scrollbar taken away
  by hidden rows asks for no fit, and the type guard's key uses the rail's
  width and its columns. Rows the fit hides are now hidden before the
  page is next laid out, not after.

| 20 s traced, turns 5-33 | published | changed |
|---|---|---|
| states drawn | 17 | 18 |
| layouts forced by script | 187 (11 a state) | 172 (9.6 a state) |
| forced by the sky's frame | 17 | 0 |
| forced by the tracker's rail | 17 | 0 |

The time is not the claim. A layout skipped here is mostly paid by the
next reader, which lays out the same changed text. Swapping the two
versions of these functions in one page, in alternating blocks of renders
(the first render of each block not counted), gave a median render of
1,331 against 999 ms in one run (15 renders each) and 1,314 against
1,310 ms in a longer one (26 and 25). That difference is within the
laptop's paging noise.

Tried and not kept: `contain: strict` on the standings, the tracker and
the desktop deck made each a relayout boundary, and moved the median render
from 248 to 233 ms, with the mean unchanged (375 and 379 ms). One HUD
figure changed and read back costs 1.4 ms of layout in the standings,
0.9 ms in the tracker and 2 to 15 ms in the deck, so the eleven layouts
are mostly the text each state changes, laid out more than once.

What is left: the text fitter lays out every run whose words changed at
its ceiling, measures it, and then lays it out again at its fitted size
(`responsiveFit` and `responsiveFitBox` were 6% of the page's thread in
a 45 s profile). Measuring the run without a layout, with a canvas's
`measureText` in the element's own font, would remove those, but it has
to reproduce the corrections the fitter's comments record (glyph advances
that round up, tracking that loosens as the type gets smaller, the
ellipsis's fraction of a pixel). The standings' patch is the other large
one: the column bars' read after it pays for the patch's layout, about
100 ms a state while the laptop pages.

## A pixel of standings held up the first world (2026-12-08)

On the 4 GB laptop the boot's longest task was the second paint of the first
world, and most of it was spent in one assignment: `syncPlanetGpuCanvas`
setting the GPU globe's canvas to a new height (7.5 s of a 33 s boot profile
taken while the laptop paged, 1.6 s of another). A WebGL canvas that changes
size makes the page wait until the graphics process has caught up, and at that
moment it is still drawing the first world: the six cube faces and their
upload.

The size changed by one pixel. A script added before the page's own logged
every map-area change and canvas resize of a first visit:

| boot | standings' bottom edge, 1st paint to 2nd | GPU canvas | the resize took |
|---|---|---|---|
| live `/test/` | 229 → 230 px | 1259×598 → 1259×596 | 737 ms |
| through the relay | 228 → 229 px | 1260×544 → 1260×543 | 46 ms |
| through the relay, this change | 228 px, held | 1260×544, kept | no resize |

Two boot profiles show the same call from the same refit (`drawPlayerHud` →
`refitMapAreaToChrome` → `syncMapViewport`), at 1.6 s and 5.1 s.

The turn plate refits a pixel taller on the second paint, and the fitted map
area follows the standings down at once (#6124 holds it only against their
moving back up). Now the standings may grow over the map's top edge by up to
`MAP_AREA_TOP_OVERLAP` (4) px before the map area is refitted
(`app_setup.js`, "A fitted map does not follow every pixel the standings
move"). The standings stand over the map (z-index 7 against 1), and the camera
frames the world against the standings' own box, so the hidden strip is the
dark margin above the world. A growth past 4 px, a new world, a resize or a
hand-set area fits afresh as before. `beta/frame_budget_test.py`
(`FittedMapTop`) runs the rule in node.

## The icons had no font of their own (2026-12-24)

**The browser searched the computer's fonts 46 times to open the page.** The
game page shows some 40 icons that are characters: ◆ ⚔ ▸ ⋮ ◎ ⠿ ⚑. Windows'
interface font has few of them, and for each of the others the browser asks
every font of the list, at that size and weight, and then the system for any
font that would do. It got ▸ and ◆ from Cambria Math, ⓘ from a Japanese font
and the zoom button's wide ＋ from a Chinese one, and had to load each. One
such character costs 5 to 17 ms the first time a page shows it, and the first
of them come before the first picture: a script at the top of the page that
reads one width took 86 and 94 ms, and takes 53 and 63.

The page names the font now: a rule that hands the arrows, signs, shapes and
dingbats to Windows' own Segoe UI Symbol and fetches nothing. The characters a
browser draws in colour (⚡ ⚓ and 58 more) are left out of the rule's range,
so they stay in colour, and so does a ⚙ that is followed by the mark that asks
for it. The zoom button has a plain +. Three searches are left, the only long
one for the emoji font itself.

| medians of 5 warm visits in turns, the engine held back, a 4 GB Windows on ARM laptop | before | after |
| --- | --- | --- |
| work on text | 316 ms | 140 ms |
| first picture | 340 ms | 292 ms |
| page read | 1,430 ms | 1,302 ms |
| long tasks, together | 1,167 ms | 1,049 ms |

Of the page's 2,347 boxes nine differ, all of them an icon's own, by 1.7 px at
most. Of 167 such characters in the
page and its scripts, 40 changed font. A computer without Segoe UI Symbol (a
Mac, a phone) finds nothing under that name and goes on as before.

## The first plain canvas waited for the globe's surface (2026-12-24)

**Clearing an empty canvas took 82 to 118 ms, in 13 visits of 14.** The first
use of an ordinary canvas in a page has the browser open a channel to the
graphics process and wait for its answer (`GpuChannel::CreateCommandBuffer`,
from the page's own thread). The game page's first such canvas was the one the
globe's faces are painted on, right after the globe's own surface was made, and
the graphics process was at that for 110 to 123 ms. The page stood still for
nearly all of it, in the middle of its longest task.

The page's first script uses one pixel of a plain canvas now, before it asks
for the early surface (`PLANET_GPU_EARLY`): the graphics process is idle then
and the channel is open in 2 or 3 ms.

| medians of 9 warm visits in turns, each from another site, the engine held back, a 4 GB Windows on ARM laptop | before | after |
| --- | --- | --- |
| the page's thread waits for the graphics process | 111 ms | 19 ms |
| the first world is seen | 1,517 ms | 1,442 ms |
| page read | 1,328 ms | 1,261 ms |

A first visit in a new browser had that wait in one of three before; in the
others something had opened the channel already, and nothing is won.

Tried on the same page and left, because the first world came no sooner: the
second whole fit of the standings, the map drawn again when a sheet of pictures
arrives, the build marker placed before the world. A CPU profile is no measure
of such a wait: it put it on another function.

## The engine answered questions nobody had (2026-12-25)

**Before turn 2 of a first visit the engine built 3.2 MB nobody read.** The
page's first requests are the pace, the world, the rules and the gene program.
A first visit has the last three already, in its world's file, and the shim put
all four to the engine:

- `/pace` was answered with the whole world (2.3 MB), on every visit, first or
  not. It is the first world an engine builds, so it also waited for the code
  that builds one to be compiled. The shim sends `"state": false` with it now,
  and the engine makes no answer.
- The rules and the gene program (940 KB) are the same all game and asking for
  them leaves nothing behind. The engine is asked only if the file is lost or
  the engine is in before it (`askOpening`).
- The world itself has to be asked for: a turn is sent as what changed since
  the world last given, and an engine that has given none answers the first
  turn with 2.2 MB of map. But the page unpacked that answer to compare its
  seed and turn with the world it had drawn, which only the publish check
  reads. It is left packed, and `?opening=check` compares the two whole.

This branch's engine in Node on the 4 GB laptop, a new process each time, the
two orders of requests in turns:

| medians of 8 | before | after |
| --- | --- | --- |
| from the world being made to turn 2 being begun | 414 ms | 215 ms |
| turn 2 is ready | 2,258 ms | 1,956 ms |
| answers made before it is | 5.8 MB | 2.6 MB |
| the engine's memory after nine turns | 63 MB | 52 MB |

The opening world and the eight turns after it are the same in both, field for
field. The computer was busy with other work, so the times are long and spread
(turn 2: 2,054 to 3,493 ms before, 1,054 to 2,199 after). Unpacking the
world was 21 to 28 ms of the page's thread there. A repeat visit saves the
answer to `/pace` and no more; that was not timed by itself.

Whole first visits in a browser, a new profile each, on one hosted Windows on
ARM runner, eight rounds of the four in turn (every visit in #9946):

| medians, ms from the navigation | first world seen | turn 2 | turn 10 |
| --- | --- | --- | --- |
| front page, four processors, before | 724 | 1,146 | 1,654 |
| after | 750 | 1,060 | 1,580 |
| front page, two processors, before | 1,141 | 1,956 | 3,032 |
| after | 1,202 | 1,787 | 2,936 |

Turn 2 came sooner in every round. The first world did not move by more than
the rounds differ: with two processors, single rounds were from 365 ms sooner
to 385 later.

**The same again on the pages with a world of their own.** They open with
`/new`, and Three Fronts with `/view` behind it. Both were answered with the
whole world; the page read the first for its error alone, after unpacking it,
and the second not at all. They say `"state": false` too, and are answered
with the error. On the same runner turn 2 of Three Fronts came at 896 ms in
place of 918 with four processors, and at 1,398 in place of 1,455 with two.

**What the engine's start is made of, and what does not shorten it.** Making a
world and playing its first turn takes three times as long in an engine whose
code is not compiled yet: 600 against 180 ms, and 550 against 160. A browser
compiles 5,667 of its functions on the way, one by one, on the engine's own
thread. Measured and left:

- A second thread playing a tiny world on the same compiled module, to have
  the code ready: turn 2 no more than 5% sooner. It needs the same functions
  first.
- Handing the engine a saved world in place of a seed: 750 ms against 600.
- Starting the engine once the first world is on the screen: a trade. On a
  hosted Windows on ARM runner the first world came 0.05 s sooner with four
  processors and 0.27 s with two, and every turn after it about 0.1 s later
  (the figures are in #9712).
- A baked world on a repeat visit, as a first visit has: seen 0.12 to 0.3 s
  sooner, but one of the build's 8 worlds in place of a new one. (Since
  2026-12-31 it has a new one, made ahead: "A visit back opens on a world made
  ahead", below.)

## The minimap projected each corner three times (2026-12-08)

In 45 s of play on the 4 GB laptop (a CPU profile of the live `/test/`), the
planet minimap's cell projection (`planetMiniCellScreenPoints`) was 3.6% of
the page's thread, the minimap 6.1% in all, and garbage collection 6.7%. The
minimap is redrawn on every turn and while the camera moves. Its projection
cannot be kept between redraws, because it re-centres on the camera (above).
Every corner of the planet is shared by three cells, and each cell projected
its own corners, so a redraw projected each corner three times. Each time it
made two small arrays, and it made a list of points for each cell.

A redraw now projects each corner once, into typed arrays
(`planetMiniCornerScreen` in `app_setup.js`, "The minimap projects each corner
of the planet once a redraw"), and traces each cell's path from them. The
arithmetic is that of `azimuthalMiniScreenPoint` and
`orthographicMiniScreenPoint`, step for step, so the canvas gets the same
commands with the same numbers.

- In node, on Goldberg planets of 2,562 and 10,242 cells, for 40 chart and
  globe projections each: the same 3.75 million canvas commands, none
  different. A chart redraw of 10,242 cells takes 12-14 ms instead of 23-30,
  and makes 7 MB of garbage instead of 17.
- In the live page (3,242 cells, the chart beside a globe), both versions
  were defined from source and called alternately, 30 redraws each:

| one minimap redraw | median | middle half | mean |
|---|---|---|---|
| before | 25.7 ms | 17.1-41.7 ms | 36.1 ms |
| after | 13.7 ms | 10.5-23.6 ms | 20.1 ms |

- The minimap drawn by both, one after the other, compared byte for byte:
  identical in 61 of 62 comparisons, at seven moments of play in three
  pages, 30 of them with the page's clock held still across both draws.
  One comparison differed in 63 of 202,500 bytes. Its cause is not known:
  the canvas commands are the same (above), and no detonation, the only
  drawing there that reads the clock, was animating in the later checks.

`beta/frame_budget_test.py` (`MinimapCorners`) runs the new functions in
node against the per-corner projections on two planets. It fails if any
coordinate differs, including by a change in the order of rounding.

## The world's own turn was taken for a hand (2026-12-23)

The minimap follows a turning world once a second on a lean page and ten times a
second on any other, and a hand on the camera thirty times. The frame clock told the
two apart by asking whether the camera had moved, and the world's own turn moves it.
So the slower rates never held: a paused world's minimap was drawn 22 times a second,
lean or not, and in 4 s of play it was drawn 99 times for 41 turns.

**The change** (`web/assets/app.js`): `advanceUserCameraMotion` says when the world's
turn was all that moved the camera (`worldTurnsAlone`), and the clock then keeps the
slower rate. A throw, a flight, a zoom and a spring back are still followed at thirty.
Every turn still gets its own minimap: 44 drawn in 4 s of play for 44 turns, and in 4 s
of a paused world 4 on a lean page and 38 on the other.

One held world, both rules by turns every 1.4 s in one page, 7 rounds, on a busy M5 Max:

| paused, turning, a picture | before | after |
|---|---|---|
| lean, graphics process | 3.1 ms | 2.1 ms |
| lean, page's thread at a quarter speed, graphics process | 2.3 ms | 2.1 ms |
| full effects, graphics process | 5.1 ms | 4.7 ms |

In play it depends on how long a turn takes, since a turn draws the minimap anyway.
With the page alone held to a quarter there is no difference (17 turns a second). With
the engine held to a quarter as well (6 to 9 turns a second, 5 pairs) the graphics
process took 3.9 → 3.6 ms a picture on a lean page and 5.5 → 5.1 with full effects, and
the page's thread 98 → 88 and 78 → 76 ms a turn.

### A slower computer is slow at everything

Chrome's own brake (`Emulation.setCPUThrottlingRate`) holds the page's thread and not
the engine's worker, so every "quarter speed" in these notes has a full-speed engine
beside it. To hold both, serve a copy whose worker waits three times as long as each
request took. There the globe is drawn some 58 times a second and the engine sets the
pace of the turns, as the 4 GB laptop showed ("The world turned slower on a slow computer"): the
three pictures of a turn cost 2% of the turns there, not 11%.

macOS's background mode (`taskpolicy -b`) is no such bench: a blank page gets 15
pictures a second in it.

Measured there and left, a first visit: the engine's copies of the rules and the gene
program, which a page with a baked world does not read (25 ms of 2.3 s); the browser's
number and collation tables (20 ms of script); the fonts of the first symbols on the
page (66 ms, but only if not one symbol is left on it; naming the fonts saves 17).

## The turning world made garbage (2026-12-08)

The globe sometimes stopped turning for a moment between turns (operator,
2026-12-08: "there are sometimes pauses in the earths rotation"). On the
4 GB laptop, in 30 s of live `/test/` play traced with V8's collector
events (turns 20-33), the page's thread ran 13 minor and 3 major garbage
collections. Each minor one cleared about 25 MB. Most took 15-50 ms, but
one took 637 ms, one 96 ms and a major one 203 ms, and the globe stood
still for each. A collection comes when the page has made enough garbage,
every 2-3 s at the rate it made it, so less garbage means fewer of them.

A sampling allocation profile of the same play (`HeapProfiler`, garbage
included) counted 502 MB made in 30 s. The minimap made 39% of it, and
#6847 halved that. Of what was left, three quarters was made by the
frames of the turning world, not by its turns: the sky alone a fifth.

- **The sky's turn.** On every frame the world turns, `advanceSkyWorldSpin`
  placed every body the viewer can see, a copy of each (`skyPlacement`),
  to find the few whose own ground is on the canvas and turn them with the
  Earth. Most of the seventy are stars, and a star or the Sun has no ground
  (`skyGroundFade` is 0 without a frequency). Those are now passed over
  before they are placed.
- **The sky's arrangement.** `skyPositions` built a key string from the
  seed and the expedition's target on every call, once for every body
  placed. It now compares the two.
- **The minimap's colours.** Every redraw coloured every cell again, and
  the minimap follows a turning world between turns. A cell's colour is
  its tile's and the seat's, so the colours are kept until the state, the
  tiles, the tiles in sight or the seat change.
- **A lean page's unit flags.** Each flag is stamped from a sheet under a
  key joined from twelve parts (`drawPlanetUnitFlag`, app_setup.js), and
  the key was joined for every flag on every frame. It is now kept beside
  the unit and joined again only when one of its parts changes.

What it measured, on the same laptop:

- Both versions of `skyPositions` and `advanceSkyWorldSpin` were defined
  from source in the live page and alternated call by call for 45 s, with
  allocations sampled. The sky's turn made 2.7 MB where the published code
  made 11.6, and the arrangement's lookups 0.8 MB where they made 3.1. A
  turning frame now places the 16 of the 74 bodies a spectator can see
  that have ground.
- Colouring the minimap's 3,242 cells took 6.9 ms (median of 9 redraws).
  A lean page's minimap follows a turning world once a second and a full
  page's ten times a second; those redraws no longer colour it.
- The globe drew 40 flags a paint (turns 8-35). In the allocation profile
  above, joining their keys made 4.3 MB of the 502. A paint now joins none
  for a flag it has keyed.

`beta/frame_budget_test.py` (`TurningWorldGarbage`) runs `skyPositions`,
`advanceSkyWorldSpin` and the minimap's colouring in node: the same worlds
turn by the same angles with 4 of 6 bodies placed, the arrangement is built
once a seed and target, and the colours are those of a fresh pass after
each change. `beta/lean_page_test.py` counts the joins a turning flag makes.

Tried and not kept: keying each walked route's tiles once instead of on
every frame (`drawPlanetUnitMovementTails`). In the same kind of A/B its
allocation did not move (19.0 MB against 18.5): what the tails make is the
geometry of the cells they cross, projected for them on every frame.

## An open log was built again on every turn (2026-12-22)

With AI Strategy or the event log open, a slow computer watched at 9 to 11
frames a second; with both shut the same page runs at about 38. Each keeps up
to 240 entries in a window that shows two of them. A turn adds a few, and
wrote all of them again: 2,000 elements, half of the page, read from text and
laid out for nothing (65 ms of a 130 ms turn at a quarter of an M5 Max).

**The change:**

- `writeListRows` (`web/assets/app_setup.js`) compares the entries by their
  markup, which holds their id. What is there stays the same element; new ones
  go in above, old ones come off the end. An alarm in the event log also plays
  to its end now instead of starting over with each turn.
- `reasonRow` writes the markup of a strategy entry out once.
- Neither log wakes the text fitter (`hudOutsideTheFitter`): none of its rules
  reaches into them, and it searched the whole side panel each time.
- AI Strategy does not draw the entries out of sight while the list rests at
  its top (`content-visibility`). Once it is scrolled, all have their real
  height, so what is being read holds still. In the event log this gained
  nothing, so it is not there.

`/test/?game=132624161` served from disk, lean, a quarter of an M5 Max, three
pairs, old and new alternating, two seconds and a half after opening:

| | before | after |
|---|---|---|
| AI Strategy open | 9 frames a second, longest 147 ms, 8.6 turns a second | 25, 72 ms, 13.1 |
| event log open | 11 frames a second, longest 203 ms, 6.6 turns a second | 33, 70 ms, 13.5 |

The markup after 40 turns is what a full rebuild writes, and a scrolled list
stands on the same entry at the same pixel as before.

`beta/frame_budget_test.py` (`OpenLogsKeepTheirRows`) runs 300 turns of a log
and counts what is made.

## The clock kept the panels from resting (2026-12-08)

The globe still stopped for a moment between turns (operator, 2026-12-08:
"there are sometimes pauses in the earths rotation"). Each of the text
fitter's passes on the live `/test/` page was logged on the 4 GB laptop
with what caused it. In 70 s there were 62 passes, taking 6.1 s. More
than half of that time went to full passes, which refit a panel from
nothing, and those came every four seconds.

The fitter refits a panel from nothing once its content has been still
for a second, and at least every four seconds while it has not (above,
"A turn's repaint on a 4 GB laptop"). The masthead's live clock changes
its words every second, so the masthead was never still. Every second
the fitter answered the tick with a pass of its own, and every fourth
second that pass was a full one. It ran on the tick, in a task of its
own between turns. A full pass lays the page out two or three times,
with every run at its ceiling, and on this laptop one took 60 ms to
over a second. That was a pause in the globe's turn every four seconds.
The clock's passes also kept the settle timer, which is shared by all
the panels, from ever firing.

**The change.**

- **The clock** (`liveClockTickKeepsShape` in `app_clock.js`). The
  fitter's observer now passes over a tick that keeps the reading's
  shape: a digit wherever there was a digit, like `1:05` after `1:04`.
  The figures are tabular, so such a reading stands exactly as wide.
  A reading that gains a place, like `10:00` after `9:59`, is still a
  change the observer follows. The hundredths were already kept out of
  the fitter's sight the same way, as an attribute (above).
- **The settle wait** (`RESPONSIVE_TYPE_SETTLE_MS`). Without the clock,
  the one-second settle pass fired a second after every turn on this
  laptop, where turns come three to eight seconds apart. That swapped one
  pause for another. The wait is now the full four seconds of the period.
  - When turns come sooner than that, every full pass falls in a turn's
    own task, beside the turn's complete frame, never in a frame between
    two turns.
  - A page that has been still for four seconds still shows the full
    pass's answer.
- **The host readout** (`setMachineLoadRow`, `updateMachineMetricsDisplay`).
  It samples every five seconds and wrote its words again each time,
  even on the published build, where no host answers and the words never
  change. A write of the same words is still a change the observer
  answers. It now writes only words it does not already show.

**Results.** One live page on the laptop, with the published and the
changed scheduling switched every 40 s. Three windows of each, turns 35
to 75, about 45 s a window:

| per window | published | changed |
|---|---|---|
| time in the fitter | 9.3, 4.7, 8.4 s | 1.2, 3.9, 1.5 s |
| passes started by a tick of the clock | 21, 25, 24 | 0, 0, 0 |
| of them full, and the longest | 4, 5, 5; 2.2, 1.1, 1.5 s | none |
| passes started by the host readout | 5, 5, 3 | 0, 0, 0 |
| settle passes, each in a frame of its own | 0, 0, 0 | 0, 2, 1 |
| pauses between turns with a fitter pass in them | 12 or more each | 0, 1, 1 |

A pause between turns is a frame gap over 100 ms with no turn drawn in
it, and the log kept 12 of them a window. An earlier run of the first two
changes without the third gave 2.1, 1.9 and 2.7 s in the fitter, against
5.1, 4.9 and 4.5 s published.

The laptop was paging, so the times vary from window to window, and
turns came at different rates. The counts of passes do not depend on
either. What is left between turns is the settle pass, when turns come
more than four seconds apart. The two changed windows that had one ran a
turn every 7 and 8 s, and the longest settle pass took 1.9 s.

Tried and not kept: passing over the clock alone, with the one-second
settle. In three 44 s windows its fitter took 2.8 to 4.0 s, against 5.0 to
6.1 s published. But four to eight settle passes in each window came in
frames of their own between turns, the longest of them 507 ms, 1,000 ms
and 1,485 ms.

`fit_ab.js` and `fit_ab3.js` in the rig (`~/tools/civvis-web-perf` on the
laptop) are the A/B: one page, the published and changed scheduling
switched every 40 s.

## The world turned slower on a slow computer (2026-12-11)

The turn of the world (36 s a turn at the default speed, 61 px a second at
the middle of a 350 px globe) was stepped by the time since the last frame,
held to the fifty milliseconds every camera motion shares. On a computer
whose frames come later than that, the turn got fifty milliseconds for each
of them and lost the rest: the world turned slower the slower the frames
came, and stood still through a turn's paint.

On the 4 GB laptop, live at Max speed in one window (1528 x 828, DPR 1.25,
lean), 49.7 s of play turned the world by 32.5 s. A frame over 50 ms lost
its excess: 276 of 1,014 frames, 4.1 s to frames of 50-100 ms, 8.8 s to
frames of 100-250 ms and 4.8 s to the 16 over 250 ms, a turn's paint each.

The turn is a clock and not an ease, so it now takes the time the frame
took, up to 250 ms (`worldSpinStep`); the camera's eases keep their fifty.
A tab coming back from the background still turns by one step and no more.
One page, the published step and the new one switched every 20 s
(`spin_ab.js` in the rig):

| 20 s blocks | published | changed |
|---|---|---|
| the world's turn, as a share of the clock | 0.605, 0.609, 0.641 | 0.991, 0.997, 0.960 |
| frames a second | 17.4, 17.2, 19.5 | 22.2, 20.2, 16.1 |
| frames over 250 ms | 3, 8, 11 | 3, 4, 8 |

A computer that holds its frames under 50 ms is stepped exactly as before.
What the ink shows between its own paints is the same on both: the ground
is turned under it by the time since the ink was drawn, as it is on a
computer with fast frames. `beta/frame_budget_test.py` (`WorldSpinPace`)
runs the step in node and holds the camera's own step to fifty.

What that window also showed, for whoever takes the laptop further: at
Max speed the engine, not the page, sets the game's length there. The
engine's thread was busy 99% of the time (1.9 s a round at turn 50-67 and
2.2-5.3 s at turn 106-171, 17 seats), 89% of it in the AI's turn with no
function over 3.4%. The page drew a turn in 0.2-0.4 s. Windows gave the
engine's thread 78% of a processor, at normal priority under a page thread
and a graphics process that are above it; held to the four fast cores at
the higher priority it played 0.36 turns a second against 0.29. The
laptop's four slow cores run the same loop 4 to 8 times slower than its
four fast ones. And the page's own memory is what starves the laptop: with
the game open the graphics process held 760-950 MB and the page's process
395-490 MB, against 149 and 116 MB with a blank page in the same window.

## Lean pages still ran chrome animations every frame (2026-12-14)

On the 4 GB Snapdragon laptop (`win-arm-4gb`, Edge at 1.25 DPR, native
resolution, lean mode), a 4 s Chrome trace of play showed 149 layouts and 238
style recalculations, with `StyleRecalcInvalidationTracking: Animation ::after`
firing on every animation frame (133 times in 132 frames). `document.getAnimations()`
named three continuous or per-turn CSS animations still running on lean pages:

- `#spin[aria-pressed="true"]:not(:disabled) #spin-globe::after` (`spinMeridian`,
  an infinite 36 s transform animation on the 14 px spin button icon) ran on every
  frame even when paused;
- `.turn-gauge` (`transition: --rise .45s ease-out`) ran on every turn whenever
  turns arrived slower than `turns-quick`'s 675 ms threshold, restyling the gauge
  and its scale across 15+ frames per turn;
- `#playerhud .ribbon-stat` (`transition: background .12s ease`) animated leader
  highlights across multiple frames on each turn.

**The change** (`web/index.html`, under `html.lean-fx`): stop the spin button's
meridian animation and blocking-notice pulse (`animation: none`), and step the
turn gauge and standings stat cells (`transition: none`).

Measured on `win-arm-4gb` against `/test/?game=1734432665` (cached locally,
unminified `web/` sources on both arms, default native resolution at 1.25 DPR,
two interleaved pairs `A1, B1, A2, B2`, turns 55-75, 177-180 units, 49-52 cities):

| metric (2 interleaved pairs) | baseline (`A1, A2`) | lean animations off (`B1, B2`) |
|---|---|---|
| active CSS animations (`getAnimations()`) | 6 running | 0 running |
| play `RecalcStyleDuration` (ms/s) | 58.9, 51.5 | 38.9, 36.1 (-32%) |
| play `TaskDuration` (ms/s) | 636.7, 621.0 | 573.8, 581.0 (-8%) |
| play frame rate (fps) | 31.4, 36.5 | 36.0, 38.7 |
| play 95th-percentile frame interval (ms) | 83.4, 66.7 | 66.7, 50.1 |
| play GPU process time per frame (ms) | 33.96, 28.22 | 28.46, 26.18 |
| paused `RecalcStyleDuration` (ms/s) | 13.7, 14.3 | 9.3, 9.6 (-32%) |

`beta/lean_page_test.py` checks all four lean-mode CSS rules and their selector
specificity.

## The first table was styled again for every measurement (2026-12-22)

The standings' columns are as wide as their widest text, so the first table has
to be measured before its widths are known. `syncPlayerHudEloFloor` measured the
handles, wrote their width, measured the ratings, wrote theirs, measured the Elo
changes, wrote theirs, and then read the class's column bias. Each reading after
a write had the browser style the whole table again. The widths can also leave
room for one column fewer than the table was built with, and that was only found
out after the column grips, the turn plate and the map's box had been measured
on a table about to be thrown away.

**The change** (`web/assets/app.js`): everything is measured first and the
widths are written together, and a first table that has to lose a column is
built again as soon as its widths are written.

Measured on `/test/?game=132624161&fx=lean` served from disk, with the page's
thread held to a quarter of an M5 Max, old and new alternating:

| first visit | before | after |
|---|---|---|
| forced passes from the standings' sizing (4 pairs) | 26, 140 ms | 22, 106 ms |
| all style work up to the first turns (4 pairs) | 323 ms | 284 ms |
| layout work up to the first turns (4 pairs) | 569 ms | 571 ms |
| longest freeze, mean (7 pairs) | 670 ms | 639 ms |

The freeze is the noisiest of the four: it was shorter in 5 of the 7 pairs. The
finished page is the same: position, size, text and type size of every element
of the standings, the victory tracker, the map and the minimap matched on turns
1 and 3 to 9 at 1366x768, 1920x1080 and 1100x700.

`beta/standings_rows_test.py` holds the order: no reading follows a write.

## Sizes the standings had already held were measured again (2026-12-23)

The type fitter sets a stale cell to its largest type, lays the page out, sizes
it, lays it out again and looks once more. It did that to about 16 cells a turn,
and hardly any of them needed it:

- The turn counter was fitted on every turn. Its words are "Turn 41/ 250", and
  only a bare number passed for a figure as wide as the last one.
- Two rows that change places hand each other their names, and a figure that
  gains a digit is as wide as its neighbour's. Over a game, 253 fits of 302
  asked only for sizes their columns had already had.
- The victory tracker measured its names again whenever two of them changed
  places on a path: 169 turns of 244.

A cell's size is now kept by what it stands on (`recallHudFit`): its words with
every digit alike, the marks beside them, the classes of its row, and for a
column that is one size, all the cells of that column. It is forgotten when the
panel's size or its tracks move, a floor under one of the columns included, for
that shifts every other column by parts of a pixel.

| a turn in mid-game, quarter speed, lean page, matched pairs | main | now | middle of the pairs |
|---|---|---|---|
| page's work, world 5150 | 83 ms | 78 ms | -7 ms, less in 5 of 6 |
| page's work, world 8 | 109 ms | 94 ms | -4 ms, less in 5 of 6 |
| layouts, both worlds | 5.8 | 4.2 | less in 12 of 12 |
| cells measured | 16 | 4 | |

Checked by fitting the standings from nothing after every seventh fit, at four
window sizes and in six worlds, with rows opened, sorted, locked and watched on
the way: about 33,000 sizes. The one difference is main's too: a watched
civilization's name turns bolder, and its column hears of it on its next change.
Two shortcuts failed that check first. Without the marks and the row's classes
in the key, a name kept the size of another row's room; and the turn plate's
lines share one track, so they are measured together or not at all.

Tried and left out: measuring the first table's floors on a sample, so the
table is not built twice. The longest task of a first visit was 20 ms shorter,
and the first world no sooner (32 pairs). Leaving the unseen stage out of the
fit before the first world saved nothing either: that fit is the side panel's.

## The sky was clipped to the stage every frame (2026-12-22)

A shape on a 2D canvas is cheap when the graphics processor can draw it
itself. A clip with a hole in it, or one path made of squares all over the
stage, it cannot: the browser paints a mask as large as the shape's bounds in
ordinary memory and uploads it, on the graphics process's one thread, on every
frame. The page's own clock sees none of that (the script's part is half a
millisecond either way), so no budget the viewer keeps can notice it.

The sky did both. The stars were four paths of some thirty squares each, inside
a clip of the whole stage less the Earth's disc. The satellites' orbits, late
in a game and at any zoom, were stroked inside the same clip.

- A star is asked whether it is on the disc and filled as a square of its own.
- An orbit is an ellipse about the disc's own centre, so where it crosses the
  edge of the disc is known (`drawSkySatelliteOrbitPath`), and only the arcs
  outside it are stroked.

| graphics process, ms a frame over an empty one (4 GB Snapdragon laptop, 1536x772 at 1.25) | before | now |
|---|---|---|
| stars, the globe drawn back (radius under 96 px) | 16.0 (46-52 frames a second) | 0 (60) |
| six orbits | 3.5 | 0 |

Measured in a bare page holding both versions of the two functions, each run
twice, forwards and then backwards. Of the pixels either version inks, at four
turns of the globe, none differ by more than 46 levels of 255: the softness of
a star's edge, and an orbit cut square where it meets the disc.

The natural wonders' outlines and art are the same kind of ink, on the default
view: about 3.8 ms a frame in the same page with the art approximated. They are
not changed here.

## Closing a shape takes Chrome longer the more shapes the path has (2026-12-24)

A flat map is painted in batches: many hexes in one path, one fill. Each hex was closed with
`closePath`, and Chrome takes longer over that call the more shapes the path already holds. Hexes of
one path, said on a bare page in Chromium 157, in ms:

| hexes in the path | 48 | 100 | 300 | 1,000 | 3,000 |
| --- | --- | --- | --- | --- | --- |
| each one closed | 0.010 | 0.031 | 0.24 | 2.5 | 23.7 |
| left open | 0.003 | 0.003 | 0.012 | 0.02 | 0.14 |

WebKit takes the same for both. A fill closes its shapes by itself, and so does a clip, so the painters
that only fill leave them open now: the paper over unexplored land (up to 600 hexes in one path of a
world in Doctor Strange), the terrain, territory and fog of a flat map, its chart, the globe's territory
and the faces of cliffs, on the page and in the worker that paints the ground. The sheets of sea ice (up
to 746 in one path) are stroked as well: there a line back to the start does it, because their ends and
joins are both round. An outline drawn any other way still closes its shapes. A list of the paths with many
closed shapes takes a minute to make: wrap `closePath` and `beginPath`, count, and keep the callers.

A watched flat world with full effects, 1366x768, turns 30 to 100, both arms at the same moment, medians
of 5 rounds, before / after:

| | 1/4 speed | full speed |
| --- | --- | --- |
| pictures a second | 8.9 / 9.8 (more in 5 of 5) | 49.6 / 54.6 (5 of 5) |
| turns a second | 8.5 / 9.3 (5 of 5) | 21.7 / 21.3 (1 of 5) |
| page's thread, a turn | 118 / 108 ms | 34.6 / 34.3 ms |

In Doctor Strange it is within the noise, or a picture a second. Three of its worlds drawn both ways in
Chromium were the same to the last byte; in WebKit 70 and 79 of 489,000 bytes differed, by up to 22, at
the corners of ice.

## A flat map seen from afar inked every landmark by hand (2026-12-24)

With a whole world in view a tile is 3 to 13 pixels wide. Its hill, mine, badge or district was still
inked as it is on a tile that fills the screen: some sixty canvas calls each, for 600 to 1,800 tiles, on
every turn. In a world of Doctor Strange that was a third of a drawing.

Most of those tiles are alike. The 600 to 940 marked tiles of a large world there are of 170 to 250
kinds, and the 64 commonest kinds cover about four tiles of five (on a watched flat world 94 of a
hundred). So a kind is painted once on a sheet, at 1.75 times the size it is shown, and stamped wherever it stands
(`flatMarkStamper`, `web/assets/app_setup.js`). What makes a kind is the key of the globe's own marks. The
kinds that a drawing finds missing are painted on the sheet before it stamps any, the commonest first. A map
nearer than half a pixel a unit is inked as before, and so is one that is being turned.

A watched flat world with full effects, 1366x768, turns 30 to 100, both arms at the same moment, medians
of 5 rounds, before / after:

| | 1/4 speed | full speed |
| --- | --- | --- |
| pictures a second | 7.5 / 8.4 (more in 5 of 5) | 54.3 / 58.4 (5 of 5) |
| turns a second | 7.3 / 8.1 (5 of 5) | 21.0 / 20.3 (0 of 5) |
| page's thread, a turn | 137 / 124 ms | 34.0 / 31.1 ms |
| graphics process, a turn | 21.4 / 17.4 ms | 20.9 / 16.6 ms |

At full speed more pictures are shown between two turns, and the turns come 3% slower. In WebKit one
drawing of such a world, late in a game, went from 32 to 18 ms. In Doctor Strange the ground of a drawing
is 21 to 25% cheaper (four pairs, at 1/2 and 1/4 speed). At 1/2 speed that is 0.5 to 3.4 more pictures
a second in the busiest twelve seconds (more in all eight windows compared), and at 1/4 speed it does not
show: its worlds change so fast that some eight kinds are new in every drawing.

- At first a turned map was inked whole, and a new kind on the page before it had a picture. But a world of
  Doctor Strange is turned by 60 degrees until its empire has found north, somewhere from turn 30 to 110:
  63 of 77 drawings in four of them. A sheet is of one bearing now, and only a map with another one in each
  drawing is inked (2026-12-25): landmarks there went from 64 to 18 ms a second at 1/4 speed, and the page
  shows 2% more turns (12 rounds). The first drawing after a sheet is dropped went from 76 to 61 ms.
- The picture is the same one, smoothed differently: 0.6 to 3.6% of the pixels of a world differ by more
  than 16 of 255. Enlarged side by side, what shows is that the edge of a wonder is no longer speckled.
- Pictures made at 1.5 to 2 times the size they are shown differ least from the inked map; at once and at
  three times that size from a quarter more to twice as many pixels differ.
- A square is wider than its hex, because the glow round a wonder on a hill fades out 59 units up. The
  first squares ended 45 units from the middle and cut it off; reading the edge of every square in a
  played world showed it.
- The sheet is 0.9 to 4.5 MB at one pixel a point, 16 at most, and goes when a globe takes the map's place.
- What is left in a drawing of Doctor Strange is spread thin: settlements 1.0 ms of 5.9, the fog .8, the
  stamps .8, the names of cities .6.

## A flat world was painted whole for thirty changed tiles (2026-12-24)

A watched flat world mostly has all of itself in view, and its camera drifts. A sheet of its ground
(see "The flat map's ground was painted again on every frame") serves only while the seam of a round
world is out of the view, so here none did: all 3,404 tiles were painted once or twice a turn, for a
median of 34 that looked another way.

Its ground is now one picture of the world, not of the view (`flatChart`, `web/assets/app_setup.js`). A
turn paints boxes of it round what changed, some 6% of its area, and every frame shows it where the
camera is, a second time past the seam. A view wider than the world shows it once, cut along the hexes
farthest from the camera, as before. The towns of a world seen from afar are stamped from pictures too:
3 to 11 houses a city, drawn stroke by stroke in every frame, were some 30% of what lies over the ground.

Watched flat worlds with full effects, both arms at the same moment, medians of 5 rounds (4 for the last
two), before / after:

| | pictures a second | longest wait, ms | turns a second | page's thread, ms a turn |
| --- | --- | --- | --- | --- |
| 74 by 46 tiles, 1/4 speed | 11.4 / 33.8 | 117 / 67 | 10.7 / 11.3 | 94 / 88 |
| the same, 1/2 speed | 23.2 / 58.3 | 67 / 33 | 19.3 / 19.6 | 51 / 48 |
| the same, full speed | 58.3 / 59.9 | 33 / 17 | 24.8 / 25.5 | 28.3 / 21.9 |
| 60 by 38 tiles, 1/4 speed | 30.9 / 39.1 | 58 / 50 | 10.3 / 13.0 | 97 / 76 |
| a phone's view of the first, 1/4 speed | 25.4 / 29.2 | 67 / 67 | 8.5 / 9.7 | 118 / 102 |

On the large world at 1/4 and 1/2 speed most of the time saved goes into the extra pictures, so its turns
come only a little sooner. Globes and Doctor Strange are as they were: their ground does not come this way.

- What a box needs is worked out from the tile's fields: an owner or a mark shows 1.7 hex sides from the
  middle, anything else 2.4. Fields that only lenses and tooltips read (yields, appeal) paint nothing.
- What lies over the ground asks for its tiles and the worked ones. A getter for each was read in every
  frame all the same, because the caller takes the object apart: 2 ms a turn. Both are made once a turn.
- `null` and `0` are not the same owner. The first version took them for one, and the first land of
  player 0 was left without its tint until the next whole painting.
- It is painted whole after 2 turns, then 4, and so on up to 32, for art that was late; at once when a
  drawing is asked for twice in one turn; and when a natural wonder appears or goes.
- Checked in four played worlds, one without a seam, by painting every turn whole beside it (697 turns).
  No pixel was off by more than 65 of 255. More than 24 off were 18 pixels of a tile at most (it has some
  250), and those were the smoothed rim of a line, where a new border met the ring round a natural wonder.
- The picture lies on whole pixels, as a sheet does. Between two pixels it would go soft and sharp again as
  the camera drifts. Units and nameplates over it are where the camera has them, up to half a pixel off.
- Two canvases of the world's size, 2.5 views at most. They go when a globe takes the map's place, or a zoom
  that ends nearer than that.

### A zoom drew the world anew for every picture, in view or not (2026-12-25)

Each frame of a zoom has a scale of its own, and none was worth a picture of the ground, so every frame
painted all of it. A large flat world was zoomed at 10 to 16 pictures a second at 1/4 speed. A zoom is now
shown the picture there is, up to twice as large or as small as it was painted, and turns are painted into
that one meanwhile. When the camera rests it is painted for where it stopped.

What stands on the ground cost still more, four fifths of a frame. Cities, units and the trails behind them
were drawn wherever in the world they were: zoomed in to 0.39 it was 72 nameplates with 34 in view, and 304
units with 176. What has all of its ink past an edge of the map is left out (`flatUnseenTest`,
`flatPathUnseenTest`).

The world of 74 by 46 tiles with full effects, 1366x768, both arms at the same moment, medians of 4 rounds,
before / after:

| | pictures a second | longest wait, ms | what stands on the ground, ms a drawing | page's thread, ms a turn |
| --- | --- | --- | --- | --- |
| four zooms, 1/4 speed | 13.9 / 21.5 (more in 4 of 4) | 160 / 138 | | |
| the same, 1/2 speed | 35.3 / 48.5 (4 of 4) | 79 / 63 | | |
| playing, zoomed in to 0.77, 1/4 speed | 26.5 / 34.0 (4 of 4) | 83 / 67 | 13.3 / 6.3 | 123 / 99 |
| the same, 1/2 speed | 57.5 / 59.8 (4 of 4) | 33 / 33 | 7.0 / 3.4 | 78 / 60 |

- A turn has a drawing of its own, which comes between two frames of a zoom at the scale of the first. It was
  taken for a camera at rest, and the ground painted whole on every turn of a zoom. The zoom itself is asked
  now (`cameraZoom`); a pinch has nothing to ask, so there it is how lately the scale changed.
- A walking unit is left out only if all its way is out of view, and where it has got to is still written down.
- 192 drawings of played worlds, at any zoom and place, were drawn cut and whole at one moment. At first one
  in five differed, by up to 560 pixels, and nothing was missing from any: the outlines of numbers took their
  corners, sharp or round, from whichever city or unit had been drawn before them. Each sets its own now, and
  no pixel differs by more than 8 of 255.

## Between two turns a flat map drew all that stood still (2026-12-25)

A watched flat world is never at rest: it drifts by a pixel or so from picture to picture, and some units
walk. The ground is a picture that moves along, but every city, nameplate and unit was drawn again on top,
in two or three pictures a turn: 14 ms each at an eighth of full speed, though no city and only three units
in five had moved. A lean page now keeps the turn's own picture as it is when all that rests is drawn and nothing that
moves is (`flatStand` in `app_setup.js`). The pictures up to the next turn show that, moved by the pixels the
ground has moved, and the units that walk, strike or flash on top: 7 ms.

Before and after, lean page at 1366 by 768, slowed from the load on, both at the same moment. The processor's
time is of all the browser's processes, so work that only moved to another of them would show:

| | pictures a second | turns a second | processor, ms a turn |
| --- | --- | --- | --- |
| 1/8 speed, 74 by 46 tiles | 17.0 / 19.0 | 5.7 / 6.3 | 267 / 251 (less in 5 of 5) |
| 1/8 speed, another world | 21.0 / 23.1 | 7.6 / 8.2 | 199 / 194 (4 of 5) |
| 1/4 speed | 32.6 / 37.4 | 11.0 / 11.8 | 193 / 186 (5 of 5) |
| 1/2 speed | 59.3 / 59.5 | 18.5 / 18.6 | 154 / 145 (4 of 4) |

- **What it costs to look at.** The rings of land that changes hands and of camps on the alert lie under the
  cities. There are 35 to 50 of them open at most times, and they go on in steps now: with every turn, or
  after 150 ms (`FLAT_STAND_MS`). A walking unit is drawn over one that stands. Pages with every effect are
  as they were.
- **Only the animation loop is shown it**, as with the ground's own pictures: a click, a lens, a switch or a
  new turn is painted from the state. A picked unit or city, sites to pick and a dragged order do without.
- **At most 12 pixels** (`FLAT_STAND_FAR`): the strip that drifts into view has its ground at once and its
  marks with the next turn. A hand moves the map further than that in a picture, and then none is kept.
- **The same picture**: with the clock held still, 9 pictures in 9 moved by whole pixels had at most 2 of a half
  million or so pixels that differed by more than 32 of 255. Moved by a part of a pixel, marks lie up to half of
  one beside where they would.

`beta/flat_stand_test.py` holds that every unit is in a picture once, where the picture lies, and every reason
not to show it.

## The flat map's ground was painted again on every frame (2026-12-22)

A civilization that has not been round its world sees a flat chart, and so does
every game opened in the debugger. The globe's ground has been a picture since
the graphics processor took it over; the chart's was still painted whole on
every frame: the parchment, the terrain, the borders, the rivers, every mark on
the land and the fog, about 40 ms a frame with the units at a quarter of an M5
Max. A unit's walk is ten frames or more, the camera glides for a second after
most turns to keep the empire in view, and a drag is nothing but frames. A slow
computer showed all three at 12 to 25 frames a second.

**The change.** `drawScene` is in two parts: `drawFlatGround`, which answers
only to the state and the camera, and `drawFlatOverGround`, which paints what
moves. In an animation the ground is painted once, on a sheet 64 points wider
than the view on every side, and the frames that follow show the sheet where
the camera has got to (`flatGroundFor`, `web/assets/app_setup.js`). The fog and
the edge of the known world lie over the marks that move, so they are a second
sheet, clear where there is no fog. A frame is then about 10 ms.

- A sheet serves until the camera runs past its edge or has zoomed by a tenth.
  A frame shown through a moved camera is painted again, sharp, once it rests.
- Only the animation loop is shown a sheet painted earlier. Every other `draw`
  paints from the state, so a new turn, a lens, a switch or art that has just
  arrived needs no list of what makes a sheet stale.
- A turn is painted on a sheet for the walk that follows it only if the last
  sheet was used: a watched game that plays faster than it paints has no walks.
- The page is painted whole, as before, where the ground takes under 5 ms, where
  the camera is too quick for a sheet to be used three or four times, where a
  world that comes round has its seam in the view, and where fallout breathes.

The debugger also painted its map twice in every turn: a turn that opens with no
unit to order cleared a selection nobody had made and painted the same map
again. It does not now.

Measured on `/test/?mode=play&game=132624161&fx=lean` served from disk, about
turn 100, with the page's thread held to a quarter of an M5 Max, old and new
alternating (2 pairs):

| | before | after |
|---|---|---|
| dragging the map | 26-27 frames a second | 57-58 |
| zooming with the wheel | 24-25 | 37-40 |
| the second after "1 turn" | 47-49 | 57 |
| its longest frame | 100-117 ms | 67-83 ms |
| "10 turns" | 5.5-5.8 turns a second | 7.3-7.6 |

The pictures were compared with whole paints on turns 31 and 91: at five zooms
with no lens, at one under Settler, Political and Appeal, and at three zooms
with the camera moved or zoomed up to the sheet's limits. A sheet in place
differs from a whole paint by what two whole paints differ by, in the soft edges
of shapes. A moved one lies where it should, to less than a pixel, and a
stretched one is a little soft until the camera rests.

`beta/frame_budget_test.py` counts the paints: none of the ground in ten frames
of a walk or four of a drag, and one for everything else that asks.

## Flags at the globe's edge were cut out by the canvas (2026-12-22)

On a lean page the graphics processor draws the globe's units in one go
(`planetGpuOverlayFlush`), but for a fifth of them. A unit alone on its tile is
cut to the tile where that is narrower than the flag, as tiles are toward the
globe's edge, and only the page's canvas could cut. So 23 flags a frame, each
with its own clip and some with a health bar, were painted there, on every frame
the globe turned: 55 of the 65 drawings left on that canvas between turns.

The shader cuts them now. The corners of the tile go beside the flag
(`planetGpuOverlayCutTo`), and a pixel is inked by how far it is inside the
nearest side, which is what the canvas's own smooth edge comes to: on one frame
drawn both ways some 800 pixels differ, by 32 levels of 256 at most. A flag of
over 10 pixels' radius, a tile of over six corners and a unit on a natural
wonder are still the canvas's.

Lean home page served from disk, the page's thread held to a quarter of an M5
Max, five pairs over the same turns of two games (the middle page before, and
the middle of the five differences):

| | before | saved |
|---|---|---|
| the map, in a frame between turns | 6.1 ms | 0.3 ms |
| the map, in a turn's frame | 19.9 ms | 1.8 ms |
| the graphics process, 6.5 s of play | 609 ms | 61 ms |

The last is what a small laptop waits for. The flags' pictures were also tried
in coarser sizes, 1.6 times apart for 1.25: a third fewer of them, and no gain.

## A flat turn waited for its own nameplates (2026-12-22)

A watched flat world plays a turn in one paint, and that paint is most of the
turn. A profile of it found two costs that draw nothing.

- **The first stamp off a changed sheet waits.** A lean page painted each city's
  pill, population and name once, on one 1,024-pixel sheet for all, and stamped
  them from there. Fifty stamps cost 0.2 ms, but the first one after the sheet
  had changed cost 8-16 ms, whether one city had grown or nine: the sheet is
  held by the graphics processor, and to read it the page waits for the
  processor to catch up. Some city grows nearly every turn. Each shell is now
  painted on a small canvas of its own, which Chrome keeps in memory, and the
  256 made last are kept. One sheet kept in memory (`willReadFrequently`) was
  tried and is no better, for all of it is sent again after a change: 7.6 ms a
  turn, against 11.8 for the old sheet and 2.1 for the small canvases. The unit
  flags keep their sheet, since new flags are rare.
- **A neighbour was looked up by its name.** `nbrTile` built the text "12,7" and
  looked that up, some twenty thousand times a turn, and asked four times over
  whether the world is a globe. It now reads the known tiles by row and column
  (`tilesByCell`). A sheet that folds, or a tile outside the world's own rows and
  columns, is still looked up by key.

Measured on pages served from disk, with the page's thread held to a quarter of
an M5 Max, old and new alternating (3 pairs, the middle one):

| the page's own work in a turn | before | after |
|---|---|---|
| `/test/?players=6&map=continents&shape=flat&game=5150&fx=lean` | 117 ms | 96 ms |
| the debugger's "10 turns", about turn 100 | 76 ms | 68 ms |

Two more were tried and left out. Painting only the ground a turn changed needs
a camera that stands still, and it does not: a watched world turns, and the
debugger fits the map to the empire every turn. Keeping the masthead's width
between turns, to lay the page out once less, saved nothing that could be
measured, because the next question lays it out instead.

`beta/frame_budget_test.py` asks the grid and the key for every neighbour in 32
kinds of world, and `beta/lean_page_test.py` counts the shells painted.

## Ground past the horizon waits for the globe to turn (2026-12-22)

Every turn painted all the ground it had changed, on both sides of the globe.
A third of the tiles a turn changes on the home page are past the horizon, where
nobody sees them; watching as one empire it is between none and two thirds, by
where that empire lies. Such a tile is now owed (`planetGpuMapOwe`). It is
painted when the globe brings it round, three of its own radii before it could
show, and once however many turns changed it. A frame asks whether any is due
(`planetGpuMapOwedDue`), so a globe turned by hand is right with no turn played.

Measured on pages served from disk, with the page's thread held to a quarter of
an M5 Max, old and new alternating (3 pairs, the middle one):

| `/test/?players=6&map=continents&game=77&fx=lean`, "Watch as", turns 110-170 | before | after |
|---|---|---|
| the page's own work in a turn | 81 ms | 69 ms |
| of that, the ground | 26 ms | 14 ms |
| frames per second | 16 | 21 |

The home page gains about half a millisecond a turn, and an empire whose changes
are all in view gains nothing. Were the globe turned right round between two
frames, everything owed at once (150 to 400 tiles) would cost 40-58 ms, about
one turn's frame; a hand turns it over many.

What a patch costs goes by the tiles in it and not by its pixels: about half a
millisecond for each tile changed, at 1,024 texels a face and at 768 alike. So
these were tried or worked out, and left out:

- Ground made again at a smaller size as "Watch as" draws back over a game: a
  third to a half of the pixels, and no faster.
- Lines without rounded joins and ends: 0-15% of a patch, for other lines.
- Finer patches, 32 pixels a side: a quarter fewer pixels.

`beta/globe_patches_test.py` turns a globe of 900 tiles through 400 random turns
and flicks, and asks each time that every tile on this side is as it is now.

## "Watch as" waited for ground nobody had seen yet (2026-12-23)

Of all the controls on the page, each clicked once at quarter speed, "Watch as"
took longest to answer: up to half a second. The click painted everything the
other view would need before it showed anything: the lines on all the ground on
the stage (60 to 190 ms), the pictures of the terrain's marks (70 to 100), and,
zoomed in, every city's name at a new size (160).

- The ground there is now stands in while the other view's is painted beside
  it, as it does in a zoom (`standsIn`, `planetGpuMapBakeLines`). Terrain, sight,
  units, names of empires and the standings are the new view's in the first
  picture; some border lines follow in the next few. Zoomed in, the faces stand
  in for the squares.
- The sheet of marks is no longer thrown away. What a mark is painted from does
  not name the viewer, and 160 of a seat's 180 pictures were there already.
- City names get the allowance they have in a zoom: a few in the first picture,
  twice as many in each one after.
- A turn that comes meanwhile has all of it finished for its own frame. And only
  "Watch as" does this: two people who take turns at one screen are never shown
  each other's lines.

Matched pairs on pages served from disk, `fx=lean`, quarter speed, the game
paused, seven clicks a visit; the longest task after a click:

| | before | after | shorter in |
|---|---|---|---|
| 1366x768, world 8, middle of all | 265 ms | 182 ms | 33 of 35 |
| 1920x1080, world 5150, middle of all | 315 ms | 155 ms | 35 of 35 |
| 1920x1080, the slowest seat | 471 ms | 225 ms | 5 of 5 |

The last line is there 0.2 to 0.7 s after the click, where all of it took 0.1 to
0.5 s before. On a fast computer it is all in the first picture still. The
finished stage was compared with one painted from nothing in 21 views: at most 54
pixels of 1.2 million differ by more than 24 levels, where a border's path is
smoothed as a whole or in parts.

Painting only the quarters of a face that show, to do less of it, was tried
first and was no faster: what a face costs goes by its tiles. A border's cost is
its three strokes; round ends and joins are a tenth of it.

## The swapped chart is drawn by the graphics processor (2026-12-23)

"Swap maps" lays the world out as a sheet and puts the globe in the corner. The
globe's ground has been on the graphics processor for weeks; the sheet's was
painted by the canvas, every tile on every frame: about 50 ms of each at a
quarter of an M5 Max, and the sheet slides a little every turn, so none could be
kept. It is the same ground, so the same faces, squares and marks now serve
both. The ground's program lays a corner down by its angle from the middle of
the sheet, as `planetProject` does (`uSheet`), and whatever asks what is on the
stage asks it of the sheet (`planetGpuSpread`, `web/assets/app_setup.js`).

Measured on lean pages served from disk, six civilizations, the page's thread
held to a quarter of an M5 Max, old and new alternating:

| | before | after |
|---|---|---|
| pictures a second in a game played at full speed, 1366x768 (5 runs of each) | 9-12 | 23-33 |
| dragging the sheet, 1366x768 | 25-30 | 60 |
| dragging the sheet, 1920x1080 | 13 | 60 |
| painting one picture of a drag, 1920x1080, the middle one | 63 ms | 3.5 ms |
| longest task after the click, 1920x1080 | 78-159 ms | none over 50 ms |

- A line is painted for the middle of the sheet. Towards the rim the sheet draws
  it out sideways, by the angle over its sine: twice at the corners of the view
  the button opens on. Where the corners lie more than 2.5 radians round the
  world (`PLANET_GPU_SHEET_REACH`: the sheet drawn back as far as it goes)
  borders there would smear, and the canvas draws the sheet as it did.
- One empire's sheet lies on paper that shows between its tiles and is painted
  under them by the canvas. That one is the canvas's still.
- The pointer finds its tile by walking to it, as on the globe: 0.03 ms where a
  look through every tile took 1.5.

The two drawings were compared in one held world at four zooms and under every
lens: 0.04-0.35% of a page's pixels differ by more than 64 levels, all in the soft
edges of lines and in rivers, which bow as they do on the globe. After 120 turns
under a moving camera the ground differs from one painted from nothing in at most
28 pixels of half a million, on the sheet and back on the globe.

`beta/globe_chart_test.py` holds each question to the canvas's own projection.

## The chart pages wrote every number through a formatter (2026-12-23)

A sweep of the site's other pages at quarter speed, each loaded in a fresh browser and
then scrolled to its end and pressed all over. Nearly all of them showed themselves
within 0.4 s and scrolled at 60 pictures a second. The slowest was Civ Analytics, and
two thirds of its script was one line:

```js
const fmt = (n) => Number(n).toLocaleString("en-US");
```

In the browser that is about 0.05 ms a number at quarter speed, and the first one of a
visit 20 to 35 ms while the language data loads. The page writes 4,384 numbers before it
shows anything. A whole number's digits are grouped by a pattern now, which takes 1 to
3 ms for all of them and writes the same text; anything else still goes to the browser.

| quarter speed, medians of 5 loads | main content shown | longest freeze | numbers |
|---|---|---|---|
| Civ Analytics | 520 → 200 ms | 341 → 69 ms | 4,384 |
| Tournaments | 604 → 280 ms | 168 → 87 ms | 1,747 |
| General | 148 → 64 ms | 107 → under 50 ms | 1,330 |
| Unreviewed charts | 248 → 228 ms | 142 → 117 ms | 1,907 |

Of about 150 buttons, headings and folds pressed on five pages, five took over 50 ms to
answer and one still does: a level on Unreviewed charts' Civs, 126 → 93 ms.

- **Node does not show it.** There the same call takes 0.5 µs against 0.4 for a shared
  `Intl.NumberFormat`. Measure in the browser.
- **The simulator is clear of it.** Over 40 turns of a game nothing there called
  `toLocaleString`.
- Interpretability and Performance write 204 and 248 numbers, 8 to 14 ms, and are left
  as they are.

`beta/pages_draw_test.py` compares the text with the browser's own.

## Without a graphics processor (2026-12-23)

A browser without graphics acceleration (a virtual machine, a remote desktop, a
driver Chrome refuses) is given no WebGL, or one the processor plays. The page
refuses that one, rightly: it took 850 ms of processor time a frame. Such a page
drew the globe on its canvas, some 1,700 tiles filled, washed and stroked again on
every frame, and the globe turns on every frame.

The graphics processor's path needs little of a graphics processor: the ground is
painted once, on the six squares of a cube, and each pixel looks up which tile it is
on, that tile's colour, and the ink over it. So `planetSoftGl` keeps the squares in
memory, handed over by the same calls from the same painting, and `planetSoftFill`
does for each pixel what the ground's shaders do, in whole numbers, two channels at
a time. The minimap's ground was looked up the same way, and is now on every page
("The minimap cost more than the map").

- Toward the globe's edge a pixel covers several texels, and one of them made
  borders a row of dots. There it reads a copy at half or a quarter of the size.
- What the canvas costs goes by tiles, and this by pixels. The home globe always
  shows about 1,670 tiles. "Watch as" shows 200 to 900 on bare parchment, and
  looked up it took 187 ms a turn where the canvas took 158. So a view of fewer
  than 1,000 known tiles was the canvas's still, until the pixels were filled with
  vector instructions ("However few tiles are known", below). One closer than the
  largest square (1,536 texels a side) serves is the canvas's yet.
- On a large screen the looking up is most of what is left: 45 ms a picture at
  2560×1440 on this machine, before any slowing.
- Each unit's flag is kept on a small canvas of its own, since one large sheet is
  slow to copy from without a graphics processor.
- A huge world keeps its own path, and `?map=canvas` still draws everything on the
  canvas, to compare with.

Chrome with `--disable-gpu` on a busy M5 Max, one game from turn 40 to 110 at top
speed, old and new page by turns, the middle of 2 to 4 rounds. "Quarter speed"
slows the page's own thread and not the engine's:

| pictures a second, and page work a turn | before | after |
|---|---|---|
| home globe, 1366×768, quarter speed | 8.9, 113 ms | 13.6, 74 ms |
| home globe, 1920×1080, quarter speed | 3.2, 309 ms | 5.7, 174 ms |
| home globe, 2560×1440, quarter speed | 2.2, 446 ms | 2.9, 350 ms |
| a closer globe, 1366×768, quarter speed | 3.4, 288 ms | 5.6, 177 ms |
| "Swap maps", 1366×768, quarter speed | 7.1, 142 ms | 10.6, 94 ms |
| "Watch as", 1366×768, quarter speed | 9.2, 110 ms | 10.0, 98 ms |
| home globe, 1920×1080, full speed | 20.5, 84 ms | 40.9, 56 ms |
| home globe, 1440×900 at two pixels a point, full effects, full speed | 7.3, 134 ms | 11.9, 88 ms |

The home globe, the swapped chart, a lens, a closer globe and the minimap were
compared by eye in one held world, drawn by the canvas, by this and by a graphics
processor: this one and the graphics processor's look the same.

Tried and left: software WebGL (above); one path for all tiles of a colour; marking
which texels have no ink; working out every eighth pixel and stepping between (a
tenth of the time saved, some pixels wrong); signed instead of unsigned arrays.

`beta/globe_soft_test.py` holds each pixel to the shader's arithmetic done one float
at a time, and the squares to what was handed over.
## Without a graphics processor the pixels are filled with vector instructions (2026-12-24)

Looked up a pixel at a time, the globe still took a quarter of the page's thread
on a computer with no graphics acceleration: 21 ms of an 89 ms picture at a
quarter of the speed. And because one more picture cost over a third of a turn,
`turnTakesTwoPictures` said no there, so the globe moved only as often as a turn
was drawn.

The same loop is now also written with vector instructions (tools/globe_fill.rs,
2.7 KB, built into `PLANET_SOFT_FILL` by tools/globe_fill.py). Four pixels are
placed at once, and a pixel's four channels are blended at once. It reads only
its own memory, so the painted faces are kept there from the start
(`planetSoftRoom`), which grows for a large window and moves to a smaller one
when three quarters of it are empty (138 MB in a window of 2560x1440, and 26 once
that was made 1366x768 again). The loop in JavaScript stays for a browser without these instructions, or with no
more memory to give, and the test holds the two to one picture. On the live
page's own frames at most 102 of 503,736 pixels were apart.

One fill took 1.5 ms instead of 3.3 at 1366x768 and 15.2 instead of 21.9 at
2560x1440. The front page, lean, `--disable-gpu`, medians of three by turns:

| | pictures a second | 19 in 20 waits under | turns a second |
| --- | --- | --- | --- |
| 1366x768, a quarter of the speed | 13.0 to 24.6 | 103 to 51 ms | 11.9 to 8.6 |
| 1366x768, a tenth | 4.9 to 9.0 | 278 to 163 ms | 3.8 to 3.5 |
| 1920x1080, a quarter | 7.2 to 9.6 | 171 to 143 ms | 7.4 to 8.8 |
| 2560x1440, a quarter | 5.0 to 7.1 | 229 to 168 ms | 5.1 to 7.1 |

On the small screen a turn now has two or three pictures, as it has with a
graphics processor, and that is where its turns a second go. On the larger ones
a fill is still over a third of a turn, so all of the gain is there in both.

What did not help the loop in JavaScript: working out every eighth pixel and
stepping between them (3.9 ms against 3.8), and going down the picture in narrow
strips to keep the painted squares at hand (24.4 against 22.2). By stage, at
1920x1080: placing the pixels 1.0 ms, their tiles' colours 0.9, the lines 2.7,
the marks 2.6. At 2560x1440 the six faces are 56 MB, and reading them is most of
what is left; a face of 1024 instead of 1536 there is untried.

### However few tiles are known (2026-12-25)

A view of fewer than 1,000 known tiles was left to the canvas, by a measurement
from the day before the vector instructions. It is what somebody sees who plays,
or watches as one civilization, for the first hundred turns, and what Three Fronts
always opens on: there half of the frames came 33 ms apart, and the front page's
17, on one hosted Windows on ARM runner without graphics.

Both ways by turns, a fresh game for each stretch of 2 seconds, four processors:

| known tiles facing | window | frames a second, painted | looked up | more in |
| --- | --- | --- | --- | --- |
| from turn 4, 200 to 300 | 1366x720 | 27.3 | 35.7 | 10 of 12 pairs |
| from turn 4, under 200, page slowed threefold | 1366x720 | 7.9 | 9.3 | 9 of 9 |
| from turn 30, 200 to 450 | 1366x720 | 33.0 | 34.2 | 7 of 10 |
| from turn 4, 100 to 300 | 1920x1080 | 13.8 | 17.9 | 12 of 12 |
| from turn 30, 100 to 450 | 1920x1080 | 11.3 | 14.2 | 8 of 8 |
| from turn 4, 100 to 200 | 2560x1440 | 10.4 | 15.9 | 11 of 11 |
| from turn 30, 200 to 300 | 2560x1440 | 8.7 | 13.0 | 7 of 7 |

So every such view is looked up now. Two things come before that where few tiles are
known (`planetSoftFew`), for the ground has to be painted first, and all of it at
once was a frame of 100 to 170 ms:

- The page's first pictures are the canvas's, and the ground is begun a frame after
  the stage has been seen (`planetSoftWaits`). Begun at once, the first world of
  Three Fronts was seen 130 to 150 ms later. The front page keeps its way: one
  picture of 1,670 tiles on the canvas costs what the ground does.
- It waits for the engine as well. Begun while that was starting, turn 2 came 193 ms
  later with two processors, and 63 with four.
- The ground is painted beside the canvas, a square or two a frame, and takes over
  when it is there (`beside` in `planetGpuMapBakeLines`). A new game, and "Watch as",
  go the same way.

| first visits to Three Fronts, 9 each, ms | first world seen | turn 2 | turn 5 | turn 10 | frames over 50 ms apart, in all | longest |
| --- | --- | --- | --- | --- | --- | --- |
| four processors, before | 418 | 659 | 914 | 1,117 | 350 | 67 |
| after | 387 | 665 | 921 | 1,108 | 383 | 133 |
| two processors, before | 671 | 989 | 1,294 | 1,684 | 967 | 100 |
| after | 633 | 1,002 | 1,410 | 1,731 | 333 | 100 |

The first world is no later, and with two processors a third of the long waits are
left; there the ground's painting falls in turns 3 to 5. The one long frame is the
one in which the ground takes over: 45 ms of the page's own script, and the first
picture the browser is handed whole. Every run is in #9971.

The vector fill takes 9 to 11 ms a picture here and about 1.2 on the front page. That
is no slow start, as this section first said: the globe of Three Fronts covers 527,000
pixels of that window and the front page's 56,000, and a pixel costs the same 17 to 23
billionths of a second on both, from the second picture on. A small fill at load, to
have the browser compile it earlier, changed nothing.

### The grain over the page (2026-12-25)

Asked layer by layer and style by style what the browser's own thread spends on putting
a frame together (`viz`, headless Edge on the same runner, 1366x720), the front page
answered 10 to 12 ms a frame, and 2.9 without `mix-blend-mode`. There was one: the film
grain, `body::after`, noise at 3.5% in soft light over the whole window. A blend has the
window composed apart and then blended, for every picture of the map.

A standing page was photographed with the grain and without. One pixel in twenty to
twenty-five differed, by one step of 255. The same page photographed twice did not
differ. So it is gone from every page, not from the lean one alone. The launch buttons
and the build tag, which always stand over the map too, have a denser ground instead of
their blur, as the other panels have had since the day before.

By turns inside one game, 4 seconds each, `?fx=full` on both sides:

| page, window | processors | frames a second, before | after | graphics process, share of one processor, before | after |
| --- | --- | --- | --- | --- | --- |
| front page, 1920x1080 | 4 | 21.1 | 38.2 | 79% | 16% |
| front page, 1920x1080 | 2 | 19.1 | 32.5 | 78% | 16% |
| Three Fronts, 1920x1080 | 4 | 30.0 | 37.8 | 41% | 12% |
| Three Fronts, 1920x1080 | 2 | 23.3 | 35.7 | 49% | 12% |
| front page, 1366x720 | 4 | 57.8 | 59.3 | 71% | 18% |
| front page, 1366x720 | 2 | 44.4 | 56.4 | 56% | 17% |
| Three Fronts, 1366x720 | 4 | 51.9 | 56.0 | 45% | 10% |
| Three Fronts, 1366x720 | 2 | 50.0 | 56.5 | 47% | 12% |

(8 stretches each way in the large window, 6 in the small one, where "after" had no blur
anywhere.) That is without a graphics processor. With one the same pass is drawn by it;
how much of a frame that is on a computer that was not on the lean page already has not
been measured. Every run is in #9971.
### Four pixels at a time to the end (2026-12-25)

In a full-HD window the fill was the largest single part of the page's thread, and it
decides how often the globe is drawn: a turning world may use three quarters of the
thread (`MAX_SPINNING_PAINT_SHARE`), so the front page ticked 37 times a second there and
drew its globe 19.

Frames of the published page were copied out and filled by several builds in turn, with
one part of the work left out at a time. Of 13.7 ms, finding where each pixel lies took 2,
its tile about 3, and the blending of lines and marks more than 8. Three groups of four
pixels in four are of one tile, and two in three have no line on them. So four pixels that
one face has are now placed, looked up, blended and written together (`together` in
tools/globe_fill.rs), and a pixel's colour stays in a vector all the way. The sums are the
same: no pixel of any frame differed.

| frame | pixels | before, ms | after |
| --- | --- | --- | --- |
| front page, 1920x1080, turn 8 | 398,620 | 13.0 | 9.7 |
| Three Fronts, 1920x1080, turn 8 | 1,293,252 | 17.4 | 12.7 |
| Three Fronts, 1920x1080, turn 60 | 739,824 | 25.2 | 17.8 |
| Three Fronts, 1366x720, turn 8 | 526,900 | 9.1 | 6.1 |
| front page, 1366x720, turn 8 | 56,292 | 1.05 | 0.95 |

In the page itself, five games each way by turns in a 1920x1080 window, a fill beside
everything else that runs:

| page | processors | a fill, ms, before | after | globe drawn a second, before | after |
| --- | --- | --- | --- | --- | --- |
| front page | 4 | 15.7 | 12.6 | 18.9 | 20.9 |
| front page | 2 | 17.1 | 13.4 | 19.9 | 22.8 |
| Three Fronts | 4 | 27.7 | 19.8 | 16.8 | 17.4 |
| Three Fronts | 2 | 30.2 | 21.2 | 12.6 | 14.9 |

It costs every visitor 2 kilobytes more of a compressed script. Tried and left out: a map
of the blocks of eight by eight texels that are of one tile and bare (no faster), the stage
filled in columns 96 pixels wide so that a row's texels are still at hand for the next (no
faster), and builds for size (10 to 15% slower for 0.2 kilobytes). Every run is in #10062.

## One lookup for a tile's colour and markings (2026-12-31)

The software globe draws opaque ground. Clear three bits in the alpha byte to
say which tiles have a mark, a tint or a dimmed mark. Zero still means unseen.
The four-pixel fill can now read the four colours together and put them straight
on the globe when nothing else shows there. It checks for a shared tile only
where a mark or tint needs one. Both the vector fill and its JavaScript fallback
restore opaque alpha before blending.

On the same six inputs captured on turns 11, 58 and 112 of game 7 at two sizes,
every output byte matched. In V8 the vector fill took 12–19% less time at
1366×768 and 6% less at 1920×1080. Forcing V8 to use only its first compiler
(`--liftoff-only`) cost about 4% on five of the six inputs.

In Chrome with graphics acceleration off, fourfold CPU slowdown and two cores
and 2 GB reported to the page, game 7 played through turn 81 twice each way
on the same engine. Each pair below gives the two runs. Every turn was drawn.

| Window | Median fill before, ms | After, ms | 80 turns before, s | After, s |
| --- | --- | --- | --- | --- |
| 1366×768 | 3.9, 3.9 | 3.0, 3.1 | 5.99, 6.07 | 5.60, 5.64 |
| 1920×1080 | 15.3, 15.7 | 14.6, 14.7 | 10.33, 10.35 | 10.16, 10.13 |

## Safari copies the whole canvas (2026-12-23)

Every measurement above this one was made in Chrome. The first ones in WebKit (27.2,
Playwright's build, headless, on an M5 Max) showed a page twice as busy: a turn cost
the page's thread 28 ms against 12, and one picture in ten took it over 18.

A sample of its processes says why. WebKit keeps a page's canvases in another process.
To hand WebGL any part of one it copies all of it back, and the page waits. A turn does
that about ten times: 4 to 5 patches of ground, 4 to 5 marks. For one patch of 128
pixels, painted and handed over:

| on a canvas of | WebKit, as a canvas | WebKit, read out first | Chrome, as a canvas | Chrome, read out first |
|---|---|---|---|---|
| 512 | 0.95 ms | 0.45 ms | 0.01 ms | 0.04 ms |
| 2,048 | 7.65 ms | 0.45 ms | 0.01 ms | 0.04 ms |
| 128, kept in memory | 0.10 ms | 0.10 ms | 0.02 ms | 0.03 ms |

**The change** (`planetGpuMapHolds`, `planetGpuMapPaintPatches` in `web/assets/app.js`):
in a browser whose `navigator.vendor` is Apple's, which is Safari and every browser on an
iPhone, a patch of ground is read out by itself (`getImageData`) and sent as pixels, and
the canvas the marks are painted on is kept in memory (`willReadFrequently`). Other
browsers keep what they had. In play, turns 30-90, pages by turns, the middle visit:

| WebKit | page's thread a turn | 9 in 10 pictures under | map pictures a second |
|---|---|---|---|
| 1440x900 at two pixels to a point (7 pairs) | 28.5 → 24.8 ms | 18 → 14 ms | 60 → 61 |
| 2560x1440 at two (4 pairs) | 42.0 → 36.3 ms | 30 → 26 ms | 43.7 → 47.8 |
| 390x844 at three, a phone's (4 pairs) | 22.7 → 20.9 ms | 15 → 14 ms | 60 → 61 |
| lean effects (7 rounds) | 17.2 → 17.2 ms | 10 → 10 ms | 60 → 60 |

Both ways were sent to spare textures and read back: 633 patches, 54 million pixels,
none more than one step of 255 apart.

- Chrome with the same change: 11.8 → 17.1 ms a turn. It is not for every browser.
- The ground's canvas kept in memory as well: 4.5 → 5.6 ms a turn in WebKit, whose
  processor then paints it.
- Firefox 162 with lean effects: no difference. Its full effects cannot be judged
  headless, where it draws the whole window in software; a page that slow turns lean by
  itself (28 → 105 pictures a second).
- The rules that fetch a hovered page ahead cost WebKit's page 2.4% of its time, as a
  pattern or as a list of addresses. Left.
- Left in WebKit: painting the panels (10% of the page's thread), styles (10%), layout
  (5%), and eight waits a turn for new flags' pictures (1.1 ms).

To measure there: `pip install playwright`, `playwright install webkit`, a hook on
`requestAnimationFrame` that sums the page's time by picture, and macOS's `sample` on the
`WebContent` process for the names. Its clock ticks in whole milliseconds, so only sums
say anything.

## A panel's edge restyled the page (2026-12-23)

Every button of a playing game was pressed on a page held to quarter speed (172 of
them). Hiding the deck took 260 ms to show, a player's cities 200, folding the turn
box 150. Two things stood behind all of them.

**The next turn cut in.** A press is answered in its own task, and the browser then
draws. But a turn that was ready was drawn first in that same frame, 50 to 60 ms of
it, so the answer waited for a turn nobody had asked for. `specFrame` now leaves the
picture after a press, a click or a key to the answer, and the turn has the one after.
Never two in a row, so a held key cannot keep the turns away.

**A dragged edge waited for turns too.** A hand on the camera has had the thread
since 2026-12-22, with turns taking a third of the time at most. A pressed pointer
that moves anywhere on the page now has the same: a panel's edge, a column's divider,
a slider. And a move of a panel's edge painted the map twice, once for its new box and
once for its new middle; it is painted once.

**One measurement restyled 700 elements.** The script writes where the map and the
panels stand as custom properties on `#maparea`, which holds everything. Custom
properties are inherited, so one write restyled every element in it, whether it read
the property or not: 14 to 22 ms, and one press wrote, measured and wrote again up to
eight times. They are now declared as not inherited (`@property`), and the children of
the five elements whose children read them ask for them (`inherit`). 700 restyled
elements are 36, and a write is 2 ms. The standings' own five are the same: 425 are 8
to 30.

| from the press to the picture that shows it, 1366×768, quarter speed, 6 presses each | before | after |
|---|---|---|
| hide the deck | 260 ms | 192 ms |
| list a player's cities | 204 ms | 108 ms |
| fold the turn box | 148 ms | 88 ms |
| open a dossier | 140 ms | 72 ms |
| swap the maps | 92 ms | 68 ms |
| hide the victory tracker | 72 ms | 36 ms |
| eight buttons, the mean | 127 ms | 79 ms |

| pictures a second while dragging, 3 drags of 2 s each | before | after |
|---|---|---|
| the standings' bottom edge | 8.9 | 14.4 |
| a divider between two columns | 30.7 | 46.4 |
| the victory tracker's edge | 38.0 | 46.1 |
| the command deck's edge | 6.9 | 8.2 |

- In a trace a style pass forced by a measurement is counted inside "Layout", with
  the few boxes that moved beside it: "6 objects, 25 ms" was 700 elements restyled.
  Look at `UpdateLayoutTree`'s `elementCount`.
- Declaring the properties again on the panels, to stop them there, works for some
  and not for others, and not for the same ones each time.
- Every element's box was compared, old page and new at one held turn, in 66
  arrangements (six window sizes; panels hidden, folded and swapped; the map area
  editor; each full screen; a player's own frame): none differs.
- What is left of hiding the deck is fitting its type to the new width, 40 ms, and
  laying the standings out. A dragged deck does that for every picture.

⚠ **Safari has none of this since 2026-12-25: it inherits the properties as before.**
WebKit hands an element that asks the new value, and `getComputedStyle` shows it,
but the element keeps the layout made of the old one. The standings' headings kept
the 24 columns of an empty table over rows of 20, and the minimap stood 29 px too
low. Nobody saw it for two days: the 66 arrangements were compared in Chrome only.
Compare in WebKit too when a style rule changes. On a Mac a `WKWebView` in a small
Swift program is enough: set `scroll-margin-top: inherit` on an element, which
makes WebKit work its style out again, and see whether its box moves. For the
whole page at once: note every element's box, take `body` out of the layout and
put it back (`display: none`, read `offsetWidth`, `display: ""`), and compare.
Chrome moves none of 2,348. That found the turn number too: a grid with `auto`
columns kept the width of the number before, in Safari only, so it is a flex row.

`beta/press_shows_first_test.py` drives the frame loop, and looks every reader of
every such property up in the page: one the rule does not reach fails there.

## One rule that asked the whole page (2026-12-30)

`body:has(X) Y` lets a panel follow something far away on the page. It costs far more
than it looks. Chrome cannot tell what a changed text might have matched, so after
every one it asks each `:has()` above it again, and then restyles whatever any `:has()`
rule of the page reaches under that element. Under `body` that is everything. Two
rules like it had been taken out before, with a test that looked for the words
`body:has(`. On December 29 and 30 two came in as `html.fronts:has(` and
`body.watching-sim:has(`, which are not those words. The second hides one line of the
list of shortcuts, on every page that watches a game.

Both now follow a class that the script sets when the answer changes, and so does a
third on At World's End. The six that only a player's own game had go by an element's
place among its siblings (`#ubar:has(~ #actionpanel.asks)`), as `#livepause` does.

The live pages with and without the change, both at once so that other work on the
computer falls on both, quarter speed, 1366x768, 8 s from turn 60, medians of three:

| | turns a second | pictures a second | 19 in 20 waits under | styles, ms a turn | page's thread, ms a turn |
|---|---|---|---|---|---|
| Three Fronts | 8.1 → 11.1 | 25.3 → 33.6 | 67 → 50 ms | 40.2 → 5.0 | 121 → 89 |
| front page | 8.6 → 8.8 | 41.1 → 50.1 | 50 → 33 ms | 21.7 → 4.8 | 104 → 94 |

A turn of Three Fronts restyled 2,600 elements and now 340. The slowed thread is the
page's alone; the engine ran at full speed.

- **Taking the rule out of a page that is already open changes nothing.** Chrome marks
  the elements a `:has()` looked at once and keeps the mark. Take it out of the text
  before the page loads.
- A trace with `disabled-by-default-devtools.timeline.invalidationTracking` names the
  element: `BODY`, reason `has`, then "Invalidation set invalidates subtree".
- A rule inside `@media` costs nothing on a screen the query does not fit.
- The panels concerned were compared in each state, old page and new, on a phone, a
  short window and a desktop: none differs.

`no_has_selector_is_anchored_on_the_body_or_the_map_area` (`src/server/tests.rs`) now
reads the whole selector before each `:has(`, in the page and in the styles its
scripts carry.

## The rules are read without building the stock rules again (2026-12-31)

A page asks for `/rules` when it opens on a world that was not baked, and again
at each new world the front page goes on to. In the engine's part of a returning
visit's opening that one answer was 32 of 134 ms, and two thirds of it was work
with nothing to show:

* The World Congress's words compare this game's resolutions with the stock
  game's, and to have the stock ones each answer built the whole stock ruleset:
  every data file parsed, every modifier followed. `Parameters::shipped` reads
  the one file, once.
* What a building does in words is looked for under 33 places times six yields.
  Each name was written into memory of its own and held against the table of
  160 sentences before anyone looked whether the building had such an effect.
  Now the effect is looked for first, by a name written over the last one.

Two engines built alike (release, no record of games), by turns, in Node on an
M5 Pro. "First-pass" is `--liftoff-only`: code that runs once at the start of a
visit is never compiled better than that, and is what a visit runs it on.

| request | first-pass, before | after | optimised, before | after |
|---|---:|---:|---:|---:|
| `/rules` | 30.1 ms | 10.3 ms | 18.1 ms | 6.1 ms |
| `/pedia` | 26.4 ms | 12.7 ms | 16.3 ms | 8.3 ms |

Every answer is the same, byte for byte: 220 opening answers, `/rules` and
`/pedia` in each ruleset, and 60 turns of a game with its saved file.

`Parameters::shipped` goes by way of a `serde_json::Value`, as the ruleset
does. Read straight from the text it made the engine 43 KB larger: a second
reader of every type in the file.

What is left of the opening is spread thin: making the world is 73 ms of
first-pass code, of which the globe's lattice is 16, the ruleset 13, the
natural wonders 11 and the painted terrain 9.

## A new border repaints its own tile (2026-12-23)

In a spectated game a turn changes about twelve borders and two roads on the painted
ground, and no land. For a border the tile was painted again together with every
neighbour of its old and new owner, because a neighbour's edge changes too. That edge
lies within the margin every patch has round its tile, so the tile's own patch already
repaints it. On a lean page only the tile that changed hands is painted now
(`planetGpuMapDirtyCells`); roads and changed land take their neighbours as before.

| lean page, quarter speed | before | now |
|---|---|---|
| ground painted a turn, whole globe, worlds 5150 and 77 | .047 and .060 Mpx | .029 and .034 Mpx |
| ground painted a turn at ×3, world 5150 | .51 Mpx | .28 and .35 Mpx |
| map moves a second, whole globe, 5150 (5 pairs) and 77 (9 pairs) | 31.8 and 27.9 | 33.5 and 30.1 |
| map moves a second at ×3, 5150 (5 pairs) and 77 (8 pairs) | 21.8 and 26.8 | 22.9 and 27.3 |

A small gain, 2 to 8%. Four more pairs of world 77 were thrown away because the
machine's load halved half-way through them.

- **The pixels are the same.** The ground of six turns was compared with the same
  ground painted afresh, at ×.35, ×.6, ×.85, ×1, ×1.6 and ×3. As many texels differ as
  before, the soft edges of lines, except at ×.35, where a fifth more do.
- **Full effects keep the neighbours.** There the graphics process paints the canvas,
  and in a patch of 43 by 41 texels the thin light line along a border came out
  fainter than in a large one: 405 texels round one tile at ×.85, in both runs that
  watched it.

`beta/globe_patches_test.py` holds which tiles are painted, on both kinds of page.

## A still page was styled, painted and layered for every picture (2026-12-24)

A paused Doctor Strange kept half of a slow computer's thread busy (quarter
speed), a good part of it in one place: Chrome went over the page's whole list of
layers (`PaintArtifactCompositor::Update`) at every picture, 2.9 ms a time. Three
things nobody saw were behind it.

- **A glow that never ends.** "Click to travel" calls with a ring, and the ring
  was a `box-shadow` that spread. A shadow is not the compositor's to move, so
  each picture was styled, painted and laid in layers again, on the debugger for
  as long as nobody had clicked, and in Doctor Strange, where the button is
  hidden, for good. The ring is now a pill under the button that grows and fades
  (`transform`, `opacity`). The pulse on the notices a player has to answer and
  the glow of Edge of Tomorrow's Jump back were the same, and fade now.
  `beta/strange_rest_test.py` refuses an endless animation of anything else.
- **The page under the split.** The worlds stand over all of the page's own
  world, which was still there: its map, its chart, five panes of blurred glass
  and their scrollers were 35 of the 105 layers. Shown, a split now puts what is
  under it out of sight (`html.dbg-covered`); a layer pass went from 2.9 to 2.0 ms.
- **The clocks of worlds nobody sees.** Each headless world's page asked for a
  frame twice at every picture, 866 a second for seven of them. They now rest a
  quarter of a second between two (`STRANGE_UNSEEN_TICK_MS`). A turn they are
  handed does not wait on these clocks.

The page's thread, milliseconds of processor time a second, before and after by
turns (the climb's fault of the same day, #9172, mended on both sides):

| | before | after |
|---|---|---|
| Doctor Strange paused, quarter speed | 435, 531, 513 | 170, 265, 361 |
| the debugger, still, quarter speed | 99, 131, 144 | 64, 84, 78 |
| Doctor Strange paused, full speed | 133, 133 | 74, 85 |
| the debugger, still, full speed | 31, 33 | 18, 20 |
| single player with notices, still, full speed | 20.6, 20.5 | 14.2, 14.9 |

Whole layer passes in the paused Doctor Strange went from 52 a second to 5-7.

While time runs the thread is full either way: five of six pairs of runs over the
same ninety turns came out lower, by 2 to 16%, one a good deal higher, on a
computer that was busy with other work. No gain is claimed there.

To find the next one: `document.getAnimations()` in every frame lists what is
running, and a trace with the `blink` and `cc` categories shows whether whole
layer passes come at every picture of a page that stands still.

**Measured and left:** locking the unseen worlds' frames altogether
(`content-visibility: hidden`) took 5% more off the paused page, and has the
browser skip work those pages may be waiting on.

## The type fitter measured what it knew (2026-12-25)

Watching at an eighth of full speed, the fitter of the masthead's type took 12.5
ms of a turn, and in 38 turns not one size it measured came out other than it was.
With no fitter at all the page drew 4 to 6 pictures in a hundred more: that is all
there was to win. Why it measured, and what became of it:

| why | now |
|---|---|
| The stopwatch's row was new words every second, and the whole turn plate was measured with it | Its figures are as wide as each other, as the turn count's are: a tick holds |
| A figure was measured for each number of digits and each look of its cell | One alone in its cell fits where a longer one stood at full size (`hudFigureShape`), and the wash behind a column's leader takes no room |
| A column of names knew its last set of cells only, and a mark that came and went had it measured twice | It knows the last 24 sets, and takes one back if that set had the size the column wears now |
| A cell that came to lead its column lost the hairline at its left: a pixel wider inside, so its box had changed and every box was gone over a second time | The parent's width is part of a box only for the rule that measures against it |
| After words of a known size all 140 boxes were read, and the first had the page laid out ahead of the layout its picture needs | Words in a cell move nothing outside it: a turn whose sizes are all known reads nothing |

Three turns in four now measure and read nothing; the fitter takes 4.2 ms of a turn.

| watching, before and after | an eighth of full speed | a quarter |
|---|---|---|
| pictures a second | 21.6, 22.0 (5 of 6 pairs) | 52.3, 53.0 (5 of 6) |
| nine waits in ten under | 66 ms, 59 ms | 30 ms, 29 ms |

As no box is read, a change of the table's own width has to say so:
`noteStandingsWidth`, from the watcher the table had. Its width did not change in
any game looked at. The sizes were checked through 12 games in windows 860 to 1440
pixels wide: every ten turns or so all of them were fitted again from nothing, and
of 18,522 none was another.

## The needle and the clock dirtied every picture of a zoom (2026-12-25)

A zoom towards the pointer turns the globe by a hair in every picture, so that the
place under the pointer stays there. The compass was told of every hair: one style
changed on the page, and the browser styles the page, paints the needle and builds the
page's layers again for that picture. The clock's hundredths did the same in every
other one. They are posted 45 ms apart, which is every third picture of sixty a
second, but at twenty a second it is every one. A trace of zooms at an eighth of the
speed:

| for each picture of a zoom | before | after |
|---|---|---|
| layers built again | .9 times, 2.0 ms | .3 times, .7 ms |
| styles worked out | 1.8 times, 1.3 ms | 1.5 times, .9 ms |
| laid out | 1.0 times, 2.6 ms | .7 times, 1.2 ms |

**The change** (`turnCompassNeedle` in `app_camera.js`, `paintLiveClockWithFrame` in
`app_clock.js`):

- The needle is moved with the picture once it has two degrees to show, a third of a
  pixel at its tip. Less than that is shown within a quarter of a second, so a needle
  at rest stands exactly right.
- The bearing the map was left at went to the browser's storage twice a picture. It
  goes there at the same quarter of a second, and when the page is left.
- The hundredths go with every third picture as well as 45 ms apart. A new second
  still has its own picture.

Three versions side by side, zooming in and out for 8 s without a rest, 5 rounds:

| | before | after | and the last cities and units scaled along (dropped) |
|---|---|---|---|
| 1/8 speed, pictures a second | 39.2 | 41.6 (more in 5 of 5) | 43.3 |
| 1/4 speed | 55.4 | 55.7 (4 of 5) | 56.6 |

Watching without a hand on the map: 23.8 to 24.1 at an eighth of the speed, 54.4 to
55.2 at a quarter (more in 7 of 8).

**Tried and dropped.** Between two full pictures of a zoom, the graphics processor drew
the ground alone, and the last picture's cities, units and names were scaled along with
it. A zoom's picture costs more than a drag's, but most of what it costs more is the
ground and what turns do to the page, so this was worth 4% at an eighth of the speed,
for names that swell and snap back. Letting the type fitter's full passes wait for the
hand was worth nothing.

**Measured and left.** The little globe on the turning-speed button is an animation the
page has to work out for every picture: 1% of one at a quarter of the speed.

## A turn in two pictures (2026-12-23)

On a slow computer the globe turned only when a turn was drawn. A turn held the page
for 50 to 80 ms, and by then the next was ready, so no picture was left for the globe
alone. Counting animation frames hid this: about 30 were presented a second at quarter
speed, and the map had moved in 17 to 20 of them. **Count the pictures in which the map moved.**

A turn is now drawn in two pictures: its map and minimap in one, its panels in the
next, and the globe turns in both. The second is the turn's one complete picture, so
the turn is acknowledged, and the next one asked for, only after it: every turn is still
shown whole (docs/SPECTATOR_DEPLOY.md). It costs one more picture of the globe a turn.

| turning globe, medians of 1 to 3 pairs | map moves, a second | 9 in 10 waits under | turns a second |
|---|---|---|---|
| quarter speed, lean, 1366×768 | 16.7 → 31.4 | 80 → 45 ms | 14.5 → 13.5 |
| quarter speed, full effects, 1080p | 12.4 → 21.3 | 99 → 63 ms | 11.9 → 10.5 |
| quarter speed, a phone's size | 20.2 → 48.5 | 67 → 31 ms | 20.1 → 19.9 |
| quarter speed, "Watch as" | 13.8 → 31.0 | 103 → 58 ms | 13.6 → 15.2 |
| half speed | 31.4 → 60.0 | 45 → 25 ms | 16.4 → 15.8 |
| full speed | 43.0 → 59.8 | 27 → 25 ms | 17.3 → 15.9 |
| quarter speed, no graphics processor | 9.3 → 9.7 | 124 → 124 ms | 9.3 → 9.4 |

The machine was busy and its load moves these by a fifth from run to run. Compare within a row.

- **One picture does** when the last turn took 10 ms or less, and when a moving picture
  costs more than a third of a turn. The second is a page without a graphics processor:
  split, it drew a quarter fewer turns. A new world, a change of view, a finished game,
  a seat in play and the other pages that watch a world are also drawn whole (Three
  Fronts was too, until 2026-12-24: below).
- **The refresh after a whole turn was thrown away.** The globe's clock restarted when
  the turn's painting ended, so the next refresh always came too soon for it. It starts
  at the picture's start now, as `animTick` reads it. This is most of the gain at full speed.
- **The cost of a moving picture began as a guess of 8 ms** and took some 20 pictures to
  come down to the 1 ms it is. The first one timed now takes its place.
- **Nothing is left stale.** Every fourth turn of two whole games was drawn again in one
  picture right after its second, and every element's words, box and style compared:
  nothing differed but the clock that counts seconds.

- **A press is answered as soon as before**: 45 presses at random moments on each page,
  107 → 110 ms (± 9) to fold the turn box, 50 → 53 ms (± 2) to sort the standings. Four
  or five presses a page had said 30% slower once and no slower the next time. Leaving
  the globe still in the picture after a press gained nothing and was dropped.

### Keeping the globe moving at Lightning (2027-01-01)

An 8 ms turn earns another turn 20 ms later at the page's 40% share.
On a 60 Hz screen, starting every wait from the actual paint stretched
every 20 ms to 33. The next wait now starts from the time the turn was due.
After a stall it can use at most 16.7 ms of spare time. A turn also advances
the unattended globe before drawing. The animation callback sees the same
timestamp and leaves that angle alone.

In headless Chrome at 1440×900, seed 7 with six majors, two runs each way
showed turns 1 through 101 in order. Counting changes of longitude at map draws
from turn 10 through 100 gives these means of the two runs.

| Browser | Changes per second | 95th percentile gap | Time for 100 turns |
|---|---:|---:|---:|
| Full speed | 34 → 59 | 46 → 21 ms | 3.31 → 3.14 s |
| 4× CPU throttle | 26 → 32 | 70 → 46 ms | 9.46 → 9.37 s |

Turn time varied between runs. The repeatable gain was in movement between
turns. The throttle simulates a slower browser and the counts measure page
draws, before display compositing. `beta/turn_in_two_pictures_test.py` checks
the 8 ms case, recovery from a stall and the single step of the globe.

### A slow globe shares its paint with the turn (2027-01-01)

At Lightning on the watch page, a turn can already move the globe. When
the last turn took over 10 ms and moving the globe cost at least a third
of that, give this paint the animation's 25% of the page thread as well as
the turn's 40%. Only the globe turning by itself qualifies. A hand on the
camera, a stopped globe and a slower speed keep their own timing.

Over 22 ms, paint the map and minimap first and the panels on the next
refresh. Measure the map then, so a change in its cost can take the page
back to its ordinary rhythm. The panels leave the animation clock running
instead of forcing another expensive paint. The next turn is still asked
for only after the panels finish.

In Chrome without GPU acceleration, game 7 with six majors at 1920×1080
drew every turn through 101. The numbers are means of two runs each, in
opposite orders on the same engine, with two cores and 2 GB reported to the
page. Motion counts changes of longitude from turn 10 through 100. The last
column counts browser tasks of at least 50 ms in that interval.

| Browser | 100 turns | Moves per second | 95th percentile gap | Long tasks |
|---|---:|---:|---:|---:|
| Full speed | 3.53 → 3.32 s | 35.2 → 41.1 | 50 → 34 ms | 0 → 0 |
| 4× CPU throttle | 13.87 → 8.19 s | 11.7 → 12.7 | 135 → 116 ms | 90.5 → 39.5 |

At 1366×768 the globe cost less of a turn. The same comparison gave
2.93 s both ways at full speed and 7.84 → 7.81 s throttled. With touch
emulation at 390×844 and two pixels per point, full speed gave 2.61 → 2.70 s
and about 43 moves per second both ways. At 4× slowdown the same phone
layout gave 7.00 → 4.69 s and 14.9 → 21.7 moves per second. All runs used
the same computer.

### A light globe moves within its share of a refresh (2027-01-01)

Even a light map can move the globe as the turn is drawn. On the watch
page at Lightning, count that move toward animation if it fits in a quarter
of the measured refresh interval. This applies only when the globe is moving
by itself, the turn took over 10 ms and the map cost less than a third of it.
For a 4 ms map and 16 ms of panels, the turn's 40% share pays for the panels
in 40 ms at 60 Hz. At 120 Hz a quarter of a refresh is too short for that
map, so allow 50 ms for the full turn. The hand always gets the full wait.

In Chrome with the GPU on and the CPU slowed fourfold, each run showed
turns 1 through 101 in order with six majors on a Continents globe at Online
speed. The table gives medians of eight runs each way in both orders on
one Mac, changing just `app.js`. Moves count changes of longitude at map draws
from turn 10 through 100. The phone layout used touch, two pixels per point
and a report of two threads and 2 GB. These are browser measurements.

| Window | 100 fresh turns | Moves per second | 95th percentile gap | Main thread busy |
|---|---:|---:|---:|---:|
| 1440×900, game 7 | 5.36 → 5.04 s | 59.3 → 58.1 | 29.4 → 29.5 ms | 86 → 91% |
| 1920×1080, game 11 | 6.30 → 5.96 s | 58.0 → 57.3 | 30.2 → 30.6 ms | 85 → 90% |
| 390×844, game 7 | 3.69 → 3.38 s | 60.0 → 60.0 | 21.4 → 21.2 ms | 69 → 71% |

The page spends more time busy and the globe can lose a move or two a
second. No task of at least 50 ms began between turns 11 and 101 in these runs.
At full speed the engine often sets the pace. Without the GPU a map can
already take more than a quarter of a refresh. Two pairs at full speed and four with software rendering
showed little change at 1440×900 and 1366×768 respectively.

### A heavy one in three (2026-12-23)

With two pictures a turn, a slow computer drew exactly two: a turn was ready again as
soon as its panels were. At quarter speed the map's picture held the page for about 35
ms and the panels' for 33, nearly all of that in the standings. So a turn that costs
more than 22 ms of the page's own work is drawn in three: its map; what stands beside
it (the minimap, the side panel, the victory tracker); then the standings and all else.
Only the third is acknowledged. `TURN_FITS_TWO_MS` holds the limit.

| turning globe, medians of 3 to 6 pairs | map moves, a second | 9 in 10 waits under | turns a second |
|---|---|---|---|
| quarter speed, lean, 1366×768 | 44.8 → 53.6 | 32 → 27 ms | 19.1 → 17.1 |
| quarter speed, full effects, 1080p | 21.6 → 29.6 | 59 → 46 ms | 10.7 → 9.9 |
| a third of full speed, lean | 50.5 → 59.0 | 33 → 25 ms | 20.8 → 19.3 |
| half speed, lean | 54.8 → 57.6 | 27 → 26 ms | 23.0 → 22.6 |
| an eighth of full speed, lean | 20.0 → 26.7 | 60 → 49 ms | 10.0 → 8.9 |

- **A phone's size and full speed keep two pictures or one**: they show 60 a second already.
- **30 ms was tried first** and split too few turns: 55.9 map moves a second at a third
  of full speed, where 22 gives 59.0. The page's own work is not all a picture costs;
  the browser's styles, layout and painting come on top.
- **Nothing is left stale**, as with two: thirty turns of each of two games were drawn
  again at once after their last picture and 70,000 elements a game compared. Only the
  clock that counts seconds differed.
- **A press is answered as soon as before**: 42 presses a page, 72 ms in the middle for
  both, 74 and 78 (± 3) on average.

### Three Fronts as well (2026-12-24)

Three Fronts drew each turn whole, because it added its own panel when `render` came
back. At a tenth of full speed the globe then moved only as often as a turn was drawn.
Its panel is part of `finishTurnPicture` now, so its turns are drawn in two or three
pictures too, and the panel is in the last, the one that is acknowledged.

| Three Fronts, lean, 1366×768, medians of 3 by turns | map moves, a second | 19 in 20 waits under | turns a second |
|---|---|---|---|
| a tenth of full speed | 5.7 → 19.4 | 253 → 101 ms | 5.7 → 6.4 |
| quarter speed | 30.8 → 49.5 | 88 → 45 ms | 12.1 → 14.3 |
| half speed | 57.5 → 58.6 | 38 → 32 ms | 11.0 → 11.2 |

- **The panel tells the same news.** It says what changed since the last frame, so a turn
  it did not read would be lost. One world was played to turn 140 both ways at quarter
  speed: the same 60 lines, and at none of the 138 acknowledged turns was the panel behind.

`beta/turn_in_two_pictures_test.py` drives the page's own frame loop a refresh at a time.

### A view that follows an empire has ground for its own distance (2026-12-24)

"Watch as" and Three Fronts keep the camera on an empire, so it flies from the
first turn to the last. The ground was made again for a new distance only once
the camera stopped. The flight in made it for a radius of 540 (833 with full
effects), the globe then drew back to 290, and there it stayed: every changed
tile painted at three to eight times the area it was shown at, and borders a half
to a third of their width. It could also stay the other way: 256 a face, half as
sharp as it should be, from turn 100 to the end.

A camera that has stayed within a tenth of one distance for a second now counts
as one that keeps it (`planetGpuMapKeepsDistance`). The ground is made for that
distance beside the old one, a few squares a frame, and then left alone until the
distance is a quarter off, so an empire that grows does not have it made again and
again. From turn 70 to 200 of Three Fronts, 1366x768, by turns:

| | before | after |
| --- | --- | --- |
| lean, a quarter of the speed: thousand pixels of ground a turn | 566 | 356 |
| the page's thread, ms a turn (medians of three) | 108.7 | 104.1 |
| 19 in 20 waits for a picture under, ms | 80 | 73 |
| full effects: thousand pixels of ground a turn | 2377 | 876 |
| the graphics process, ms a turn (means of two) | 31 | 26 |
| graphics memory of the six faces and their smaller copies | 134 MB | 34 MB |

The page's thread gains little for that many pixels, because its cost is in the
lines: without the strokes the drawing of a batch took 0.75 ms and with them 2.9
to 4.6. "Watch as" was as fast as before and is better to look at.

Tried for the globe without a graphics processor and left: passing over a line or
a mark whose four texels are empty (45% and 61% of them are, and asking costs as
much as blending); faces of the nearest size instead of 512, 768, 1024 and 1536
(1 ms of 19 at 2560x1440); tiles and lines blended into one picture beforehand
(2.0 to 1.2 ms at 1366x768, but 18.1 to 15.1 at 2560x1440, where the marks are
most of it: some 6 to 14% more pictures for a second set of faces).

## A zoom stalled once, and zoomed in a turn repainted too much (2026-12-23)

A sweep of the views at quarter speed put the zoomed-in ones last, and every zoom had
one picture that took 200 to 450 ms. The stalls had five causes, each a pile of small
work that came due in one picture. `drawPlanetMap` and the uploads were timed by
function for the longest pictures of four zooms (in ×3, out, in ×2, in ×2):

| what the picture was busy with | before | now |
|---|---|---|
| every city's name again at a new size: a picture outlasted the 150 ms a hand is remembered for, so the budget for names was off | 153 ms | 6 ms a picture, the camera itself is asked |
| the first capital's star, district hexagon and building sign: the browser looks for a font that has them | 79 + 25 + 10 ms | looked for 3 s into the visit, each in an idle moment (by a worker since 2026-12-25) |
| the plates of the cities (lean pages) | up to 100 ms | they share the names' budget; the others are stretched |
| the marks' sheet outgrown by two looks: a new one, all 326 looks at once | 248 ms | a few rows a picture beside the old one, as for a new size |
| out of a close-up, the marks that were not near the stage | 160 ms | the sheet stays one of near marks; a moving camera adds 12 looks a picture |

| longest picture of a zoom, quarter speed, medians of 4 | lean | full effects |
|---|---|---|
| in ×3, from the whole globe | 108 → 116 ms (worst 278 → 145) | 154 → 158 ms |
| out | 155 → 178 ms | 92 → 91 ms |
| in ×2 | 209 → 100 ms | 213 → 97 ms |
| in ×2 again, onto the plates | 217 → 96 ms | 186 → 82 ms |

Pictures a second during a zoom did not change (28 to 29). Zooming out is no better:
its longest picture is the ground of the faces, which waited while the squares were up.
After ten seconds close up a thousand tiles are behind, and it takes 200 to 300 ms.

**Standing zoomed in**, a turn painted far more than it changed:

- Two changed spots at opposite corners of a 512-pixel square were one box, which was
  the square. Each spot is a patch of its own now, joined only with those it touches.
- The marks of the whole globe were kept up to date, on or off the stage. Only those
  near the stage are painted once the squares are on, or on their way.
- The marks' sheet was begun at the size for the faces and then again for the squares.

| standing at ×3, quarter speed, lean, medians of 4 | before | now |
|---|---|---|
| map moves, a second | 31.9 | 36.8 |
| 9 in 10 waits under | 54 ms | 45 ms |
| longest wait | 128 ms | 97 ms |
| turns a second | 11.1 | 12.4 |

At ×6, and at ×4 with full effects at 1080p, nothing changed.

- **A paused game is left complete.** Nothing draws it again by itself, so what waits
  asks for another picture (`gpuNeedsSettledPaint`). After eight zooms of a paused game
  on the globe and the flat map, no name, plate or mark was still waiting.
- **Single runs mislead here.** The first zoom looked a fifth slower in two series of 4
  and 5 pairs and was equal (28.6 and 28.4 a second) in 6 more. Compare the totals.
- **Tried and dropped:** one canvas for all of a turn's marks (16.2 → 14.6 ms, noise).
  Bringing the faces up to date 6 to 80 tiles a picture on the way out of a long
  close-up: 247 → 214 ms in 5 pairs that overlap, and nothing with full effects.

`beta/globe_patches_test.py` covers the spots and the sheets, `beta/lean_page_test.py`
the plates and the signs.

## A phone opens on the map (2026-12-22)

Operator, on civvis.ai on a phone: "with limited screen real estate, maybe we
want to sometimes hide some menus?" Upright, the standings and the victory
tracker covered the top 340 of 844 pixels. On its side the deck was open and the
map had a third of the screen. No control in sight was 44 pixels both ways, and
the map was drawn at three pixels to a point.

A phone (`CIVVIS_PHONE`: a coarse pointer, and a screen no more than 500 pixels
the short way) now opens on the map alone, between a strip that says the turn
and who leads and a bar of buttons. The standings, the victory tracker, the
minimap and the deck each rise from the bar, one at a time, and are not built
while they are away. The map is drawn at two pixels to a point, "2x" in
Performance Options, where Native still draws every pixel the screen has. A game
one plays, a framed page and `?display=dedicated` keep their arrangements.

Measured at 390 by 844 and DPR 3 in Chrome on an M5 Pro, old and new at the same
moment from pages served from disk, six windows of 4 s at 2 turns/s (the middle
one, as a share of one core):

| | before | after |
|---|---|---|
| the page's own work | 23.0% | 11.8% |
| the page's process | 62.5% | 48.5% |
| the GPU's process | 32.0% | 18.5% |
| map canvas, pixels | 1.78 million | 1.32 million |

The canvas is smaller though the map has 1.7 times the height it had. At Max
speed both played some 37 turns in 4 s, near 60 frames a second. That is a
phone's size and not a phone: heat, battery and a phone's own GPU are unmeasured.

`beta/phone_page_test.py` opens the page at three phones' sizes and works it by
touch.

## A flag keeps its outline (2026-12-23)

A unit's flag is stamped from a picture of it, painted once on a sheet ("Flags"
in `web/assets/app_setup.js`): on a small computer since 2026-12-07, on every
page since 2026-12-22. On the 4 GB laptop some of those pictures had no
outline. The plate and the icon were right and the coloured line round them was
missing, for as long as the picture was kept, which can be the whole visit.

The page asks for the line every time. The graphics processor loses it when many
pictures are painted on the sheet in one frame. The same 300 pictures were painted
on a fresh sheet again and again, on a bench page, and read back. How many it
loses differs from one load of the page to the next:

| 300 pictures a sheet | sheets with a line missing | pictures without one |
|---|---|---|
| on the sheet, all in one frame, four loads | 87 of 112 | 87 of 33,600 |
| the same, a fifth load and a sixth | 9 of 10, 8 of 10 | 9 and 198 of 3,000 |
| on the sheet, 100 a frame, those two loads | 9 of 10, 10 of 10 | 9 and 236 of 3,000 |
| on the sheet, 40 a frame, those two loads | 9 of 10, 10 of 10 | 9 and 264 of 3,000 |
| on the sheet, 10 a frame, those two loads | 0 of 8 | 0 |
| on a canvas the processor paints, then laid on the sheet, two loads | 0 of 56 | 0 |

The page's own code did it in one load of three on that bench: 43 pictures of
374, all made within four milliseconds. In eight cold starts and six longer runs
it did not. Why the driver drops the line is not known, nor whether other
graphics processors do.

A picture is now painted on a small canvas asked for with `willReadFrequently`,
which the browser has the processor paint, and laid on the sheet from there. That
takes about a third of a millisecond of the page's time instead of a twentieth, and
a zoom or a first frame asks for a hundred at once. So they are made as the time
allows: three milliseconds' worth at a go, then a fifth of the time that passes.
Until its own is made a flag is stamped from the picture it had at the last size,
when that is within a quarter of the size it needs, or painted by the page's
painters. A cold start had most of them after about six frames.

200 units on a turning globe, 1280 by 720 at 1.25, graphics ms a frame over an
empty page:

| | before | after |
|---|---|---|
| ordinary page | +3.1, +5.5 | +4.3, +4.7 |
| small computer | +2.6, +2.8, +3.2, +3.2, +3.4 | +2.8, +3.9, +4.8, +5.0, +9.6 |

So a small computer pays about a millisecond for it, at 60 frames a second in all
but one reading of the ten (35, which the four after it did not repeat). On an
ordinary page the sheet is also whole from the start: growing to it wiped it twice
in the first frame.

`beta/lean_page_test.py` holds that no picture is painted on the sheet, that each
is laid in its own place, how many are made in a frame, and what stands in.

### A picture's art is in memory too (2026-12-23)

As the globe turns its flags change size, and the bench below makes about one new
picture a frame. The canvas a picture is painted on is in memory.
The unit's icon and the plate, each tinted to its owner on a canvas of its own,
were not: the graphics processor had them, and the browser fetched them back for
every picture. Reading one whole flag took 4.8 to 7.4 ms, and painting it 0.2 to
1.7. A plain fill, or the atlas itself (an image, so in memory), took 0.1.

- The tinted icon and the plate are asked for with `willReadFrequently` as well
  (`civ6UnitIconSprite`, `civ6UnitFlagPlate`). The same reading is then 0.2 to
  0.3 ms. Drawn straight on the page, as a flag seen close is, they cost what they
  did: 120 icons are +4.0 and +3.1 ms before, +3.7 and +2.9 after.
- A new picture's pixels go to the overlay's texture as they are
  (`pictureSheetLaid`). They were copied off the sheet, on the graphics
  processor, and all of the sheet was copied again when the next was laid on it.
  Up to 32 go one by one. The sheet still goes whole for more, or for more than
  eight that have to be copied off it (cities and wonders, few and seldom new).

200 units and 55 cities on a turning globe, 1280 by 720 at 1.25, graphics ms a frame
over an empty page, each reading the mean of two turns in a run:

| | before | after |
|---|---|---|
| flags and bars | +5.7, +6.2 | +2.3 |
| the same with the names of cities | +8.3, +6.5 | +3.6, +3.5, +4.5 |
| the same on a small computer | +7.5 | +3.5 |

Standing still the first is +1.4 and the second +2.4 to +4.3. Sending the pixels alone,
with the art left where it was, were worse than before: +9.5 for +6.2. Every arm
ran at 57 frames a second or more, before and after, so this is room for the rest of
the frame, not a rate that changed here.

## Tile yields are stamped (2026-12-23)

With tile yields shown (Y, or the lens menu), every tile in view had its signs
painted again on every frame: a plate for each kind with a blurred shadow of its
own, the icons on it, a ring where the tile is worked, all cut to the tile. On the
4 GB laptop a standard map seen whole, 1,757 tiles, was a slideshow. A turning
globe, 1280 by 720 at 1.25, two passes in opposite orders; graphics is over an
empty page:

| tiles in view | page | before: graphics ms, frames a second, script ms | after |
|---|---|---|---|
| 1,757 | ordinary | +560, 1 to 2, 138 to 171 | +4.9, 60, 11 |
| 1,757 | small computer | +229, 4, 144 to 158 | +4.9, 60, 11 |
| 341 | ordinary | +180, 4 to 8, 25 to 55 | +4.3, 60, 5 |
| 341 | small computer | +37, 21 to 23, 21 to 29 | +3.7, 60, 7 |

The last row's "after" is on the page's own canvas, as it is where the overlay
stands aside; the other three are in the overlay, which runs for anyone watching or
playing. On the page's
canvas the 341 tiles are +4.1 and 60 frames a second, and the 1,757 are +7.5 and
33: there the page's own time, 20 ms, is what is left.

There are only so many different clusters of signs on a map: a kind and how many
of it. Each is painted once at a size, by the page's own painter, and laid on a
sheet, and the tiles stamp it (`tileYieldSheet` in `web/assets/app_setup.js`). So
is a ring of each size. What had to be got right:

- **A clip a tile was four fifths of what was left.** 900 small clips are 31 ms of
  the graphics process. A tile is cut only where its signs would leave it by more
  than a pixel.
- **Made as the time allows**, as flags are, all but the first of each cluster. That
  one is made at the size of the nearest tile and stands in for the others. After
  Y is pressed the first frame takes 35 to 80 ms with the whole map in view, and
  the ones after it 8 to 46 until all are made, about a second.
- **A small sheet was begun again on every frame.** At 1,024 pixels a side the
  zoomed-in pictures did not fit, because a shelf was kept for every height. Heights
  are now rounded, so there are few shelves, and the sheet grows to 2,048 once if it
  must. A zoom from far to near in two seconds holds 52 to 56 frames a second.
- **The rings are as fine as the signs.** Their line is a fifth of a pixel from far
  out. At the page's own fineness they were blurred, and further from the reference
  in every row.

Against the same tiles painted at three times the resolution, the mean difference
of an inked pixel in levels of 255, the painter's and then the stamps':

| globe's radius | at 1 | at 1.25 | at 2 |
|---|---|---|---|
| 430 | 15.5, 8.3 | 12.8, 7.4 | 8.0, 5.8 |
| 700 | 8.8, 8.1 | 8.8, 6.2 | 5.0, 5.1 |
| 1,100 | 9.1, 5.1 | 5.0, 5.3 | 5.2, 3.4 |

(At 2, twice the resolution.) The overlay's picture is the page canvas's to the
level. One ring in some, from far out, is a little uneven round its line.

The sheet takes 4 MB, or 16 once it has grown, twice where the overlay holds a
copy, and is let go when yields are switched off. `?fx=full` paints them as before.
`beta/tile_yield_sheet_test.py` holds all of this but the pixels. Not measured: a
whole game on the site with yields shown.

## Yields asked every tile for its corners (2026-12-23)

With yields shown, or a city's screen open, or the Settler lens, the page goes over
every tile in view on each frame (`planetGpuMapNearCells`). It worked out the six
corners of each, and nearly all were asked for nothing but a middle and an inradius.
Other layers went over the same list and asked for more than they used: to find the
natural wonders every tile in view was put in a map by its name, and the line round
what is in sight looked up every tile's neighbours again on every frame.

- A tile's corners are worked out when something asks for them (`PlanetNearCell`).
  The tiles are sorted as numbers, with no function asked which of two is nearer.
- Only the wonders' own tiles are put in that map.
- The sides along which the line runs are remembered until what is in sight changes
  (`planetSightSides`). Every player's globe has that line, yields or not.
- What a tile shows (its signs, its ring, whether it is in sight) is remembered
  until the state, the worked tiles or the sight changes (`shown` in the yields'
  sheet, app_setup.js). Nothing changes a tile without a new state.

The page's own time on a turning globe, 4 GB laptop, a real opening world of 3,242
tiles with a quarter in sight, the page's own code in Node 24, middle of 240 frames,
three runs each (milliseconds):

| | tiles in view | before | after |
|---|---|---|---|
| the list alone, the whole globe | 1,668 | 5.3, 4.5, 6.0 | 0.7, 0.7, 0.7 |
| with wonders, sight and every inradius | 1,668 | 12.0, 11.7, 8.9 | 3.4, 2.9, 3.5 |
| the same, zoomed in | 579 | 3.1, 4.4, 5.1 | 0.9, 1.3, 1.0 |

The yields' own step, on a bench page in the browser, 1,757 tiles in the overlay: 8.0
ms of script to 5.0, and the same picture to the last figure of the comparison.
Not measured: the two together in a game on the site.

`beta/tiles_in_view_test.py` holds the list to what the canvas's own globe gives,
tile for tile and in its order, and holds what is asked for to what is used.

## A player's frame wrote its corners out as text (2026-12-23)

With no yields shown, which is how most games are played, a turning globe cost a player
three times the script it cost someone watching. Two things a player has were the
difference, and both come from the line round what is in sight.

- Its steps go to the graphics processor, each told whether it starts where another
  ends. That was asked by writing both corners of every step out as text, some 900 of
  them, a quarter of the whole frame. A corner is one number now
  (`planetGpuOverlayQueueEdges`).
- The tiles along that line were found by name, placed, and had six corners worked out
  on every frame, on the stage or not. They are looked up once for as long as the line
  holds (`planetGpuMapOverlayStanding`), placed as the yields' tiles are
  (`planetNearPlacer`), and left out when they are off the stage. A wonder's tiles and
  whatever a selection, a search or a missile asks for are kept wherever they are.
- Yields are not shown from far out, yet with them on the page still went over every
  tile in view there. It does so only from where they are shown.

The page's own map frame, whole, on a turning globe, 4 GB laptop, a real opening world
of 3,242 tiles grown to 55 cities and 200 units with 1,006 tiles in sight, the page's
own code in Node 24 with stand-ins for the canvas and the graphics processor, middle of
300 frames, three runs each, before and after in turn (milliseconds):

| | before | after |
|---|---|---|
| a player, the whole globe | 4.0, 5.4, 4.7 | 3.9, 2.5, 2.5 |
| a player, zoomed in | 5.0, 4.2, 4.1 | 2.0, 1.7, 1.8 |
| the same with a unit selected | 5.5, 7.0, 5.8 | 2.3, 1.6, 2.6 |
| yields on, the whole globe | 7.3, 6.8, 6.9 | 2.7, 2.4, 1.6 |

What is drawn is the same: over 750 frames of nine views, everything sent to the graphics
processor and every stroke on the page's canvas was compared, and the only ones gone
are lines that lay off the stage. Not measured: a browser, or a game on the site.

`beta/tiles_in_view_test.py` holds this shorter list to the canvas's own placing.

## Yields made every layer go over every tile (2026-12-23)

Over the graphics processor's globe the page goes over a few hundred tiles on each
frame, those its own layers need (`planetGpuMapOverlayCells`). With yields shown it went
over every tile in view, some 1,700, and so did the wonders, the line round what is in
sight and the rest. A city's screen did it too, for that city's thirty tiles.

The yields go over the tiles that show some by themselves now (`showing`, in the yields'
sheet, app_setup.js), and the other layers keep the short list. What a tile shows is
still worked out when it comes into view, once a state; one that shows nothing is not
placed again. With a city's screen open only that city's tiles are looked at. A chart, a
lens that needs every tile and `?fx=full` are as they were.

Measured as in the section above, 150 to 200 frames a run, before and after in turn:

| the page's whole map frame, a turning globe on the 4 GB laptop | before | after |
|---|---|---|
| yields on, the whole world, three runs | 10.4, 10.4, 10.3 ms | 6.2, 6.6, 5.0 ms |
| yields on, zoomed in, six runs | 4.5, 3.9, 3.6, 3.4, 3.4, 4.0 ms | 1.9, 3.0, 2.6, 2.7, 2.4, 3.3 ms |
| a city's screen, zoomed in, six runs | 4.0, 3.0, 3.0, 3.5, 2.2, 3.1 ms | 2.5, 1.9, 1.8, 2.0, 3.3, 2.1 ms |

What is drawn is the same: over 100 settled frames of each of six views, everything sent
to the graphics processor and every stroke and stamp on the page's canvas was compared,
and nothing differs but the order. Not measured: a browser, or a game on the site.

## An order was answered with every tile, and the autosave built twice (2026-12-23)

A watched world's turn comes to the page as the tiles that changed. A played one's did
not: every order, a unit's one step or a city's next building, was answered with every
tile the player had ever seen. And each ended turn is followed by an autosave, for which
the engine built the whole game as a tree of values, wrote the text from the tree and
dropped it, on the one thread that has to answer the player's next click.

- The page names the list of tiles it holds (`orderAnswer`, app.js) by the number the
  engine gave it, and is sent the difference when that is the last list the engine sent
  (`state_for_page`, src/wasm.rs). In every other case, and always from the desktop build,
  it is sent every tile as before. Auto-play is answered the same way.
- What is compared is the look at the world after the order and the rivals' turns, never
  one a rival took on the way (`action`, src/routes.rs).
- A save is written straight from the game (`write_save`, src/protocol.rs), here and in
  the desktop build's save files. Numbers the game keeps in 32 bits come out shorter
  (`0.1`, not `0.10000000149011612`) and load as the same number.

The site's own engine, as CI builds it, in Node 24 on the 4 GB laptop, given one player's
orders on three games, this change and the `main` under it (middle of each kind):

| | turn 8 | | turn 58 | | turn 133 | |
|---|---|---|---|---|---|---|
| | before | after | before | after | before | after |
| the autosave | 123 ms | 17 ms | 144 ms | 30 ms | 287 ms | 33 ms |
| an order, in the engine | 6 ms | 8 ms | 19 ms | 18 ms | 55 ms | 40 ms |
| its answer | 46 KB | 24 KB | 193 KB | 65 KB | 1,104 KB | 198 KB |
| reading that answer | 0.8 ms | 0.4 ms | 2.2 ms | 0.9 ms | 10.4 ms | 2.4 ms |
| the engine's memory | 60 MB | 43 MB | 95 MB | 89 MB | 144 MB | 125 MB |

The two engines gave the same state after every one of 146 orders, turns and reads, with
the patches put onto the list held as the page does it, and their last saves hold the same
values. The page has less to do too, since what it keeps by tile is worked out again only
for a tile that is new to it; that was not measured, nor was a game on the site.

Tried and left out: holding the autosave back until the player pauses. At 30 ms there is
too little left to win for a save that could come too late.

`beta/order_answer_test.py` holds the page's half to the engine's.

## A page held on to every turn's list of tiles (2026-12-24)

A turn's list of tiles is made from the one before it and the tiles that
changed, and keeps a link to that one, so that a part of the page can ask what
changed since it last drew (`tilesBefore`). Each list held the one before it in
turn, so all of them, and every tile they had replaced, stayed in memory until
the game was over: 158 lists on turn 155 of the front page's game. A list now
lets go of all but the two before it (`adoptTiles`, app.js). Only the one before
is ever asked for.

| Front page, lean, 1366x768, memory in use after a collection | before | after |
| --- | --- | --- |
| turn 41 | 19.4 MB | 18.9 MB |
| turn 155 | 28.4 MB | 22.4 MB |

A world of Doctor Strange's also described its whole deck (the seats, what can
be read of them, the notes) each time its hidden bar was drawn, some 39 times a
turn, and sent it to nobody: only a locked half of a split sends it. It is made
where it is sent. At a quarter of the speed the hidden bars took 6.6 ms a turn
and take 3.2.

**Tried and dropped: sending the debugger only the tiles that changed.** Every
step of the debugger and every turn of each world of Doctor Strange is answered
with the whole map, where the front page and a played order get a patch. With
patches there too, a turn of Doctor Strange sent 473 KB instead of 1,207, and
every state was the same over 297 operations on three worlds. It was not faster:
240 ms of the page's thread a turn against 245 at a quarter of the speed, 343 ms
of processor time against 349 over the page and its engines (means of three runs
each; a fourth pair, on a busier computer, went the other way), and a click in
the debugger took as long as before (step 248 ms against 250 on turn 125). It
took changes to ten Rust files. The engine's own answer to a step back or forward
did fall in Doctor Strange's world, from about 7 ms to 4, which is what a later
attempt could build on; the code is commit `feffc5de` on pull request #9291.

## A silent sound device ran for the whole visit (2026-12-24)

A page opened its sound device at the first sound and never closed it. An open
device runs its thread some hundreds of times a second, sounding or not: 6 to 7 ms
of processor time a second for one page on a fast computer, for as long as the
tab was there. It is closed now eight seconds after the last sound
(`SOUND_REST_MS`). The press of a button opens it again, so it is open by the
time the click ticks; a sound that comes by itself waits for it, 20 ms here.
The first sound of a visit used to be lost to the opening, and is heard.

Doctor Strange had eleven such devices. Each world rang "your turn" at every
turn it was shown, the seven that are not on the screen too: some 450 chimes in
85 turns, and none of those turns is anybody's to take. The rule for turns an
agent plays was already that they make no sound (`openTurnIfNew`,
`autoplaying`), and the worlds keep it now.

By turns with the page as it was, the same turns of the same game:

| Doctor Strange, time running | before | an unchanged twin | after |
|---|---|---|---|
| turns in 6 s, full speed | 60, 64, 62 | | 67, 69, 67 |
| turns a second, quarter speed, mean of 6 | 11.4 | 11.3 | 12.4 |
| Chrome's sound process, ms a second | 31-33 | | 0 |

A single run at quarter speed lies anywhere from 9 to 14 turns a second, so read
the means: the new page was ahead in five rounds of six.

## A unit's move painted the map twice (2026-12-23)

When the unit a player has just ordered is spent, the page hands the turn to the nearest
unit that waits. It did so after painting the answer: `render` drew the map, the deck and
the unit's bar for a unit that had nothing left to do, and in the same breath the next one
was chosen, the camera sent to it and all three drawn again. The browser could show only
the second. A turn that opened with nothing selected did the same, and a settler's turn
put its lens on after the map, for a third.

Who is ordered next is settled before the paint now (`handTurnOn`, app.js): after the new
state is in hand and the sleepers it woke are awake, with the settler's lens. The camera is
still sent once the panels are laid, because where it aims depends on them. A camera that
cuts instead of flying, for a reader who asked for less motion, and a lens that is put on
leave the paint to `render` when `render` is about to do it (`repaintMap`).

The whole page's script in Node 24 on the 4 GB laptop, with a stand-in document (jsdom),
against the site's own engine, 60 moves a run, two runs each in turn (lower quartile, as
the laptop was busy):

| a unit's move | before | after |
|---|---|---|
| maps painted, turn 51 and 101 | 2.3, 2.0 | 1, 1 |
| the map's script, turn 51 | 27.8, 27.2 ms | 12.5, 12.1 ms |
| the map's script, turn 101 | 10.8, 13.8 ms | 7.5, 11.3 ms |

The first world of a played game is painted once less too.

(Corrected the same evening. This table and a figure of 47,000 canvas calls a paint were
first taken with a stand-in for WebGL that the page turned down, so it drew all of the
ground on the canvas, as it does only where a browser has no WebGL. With one it accepts,
a paint at turn 101 sends some 1,300 calls.)

The same orders were given to the page before and after, with the clock held and the dice
fixed: 118 orders over three games, one of them with less motion asked for. After every
one, and again once it had settled, the document, the unit and city selected, the camera
and where it was bound, the lens and every canvas call of the map and its chart were the
same, but for what remembers the paint nobody saw: where on a shared sheet a landmark's
picture is kept, the step of size it was made at, and which of two empires' names that
touch is the one shown. Not measured: the graphics thread's half, or a game in a browser.

A trap for the next one: a save made by the debugger opens in the Debugger view, where no
unit is ever selected and none of this happens. Set `civvis-debugger-view-v1` to `single`.

`beta/one_picture_test.py` plays the hand-over on the page's own functions.

## The worlds' table was written nine times a turn (2026-12-24)

Doctor Strange shows a turn on every map in one frame, but its table was written
each time a world said something, once a frame. Eleven worlds say their next turn
at eleven moments, so the table was written nine times for a turn, 7-8 ms each at
quarter speed: 158 ms of every second, most of it to put a few more rows a turn
ahead of the count.

It is written once a turn now, when the maps have changed to it and every world
has said its numbers for it (`strangeTurnWhole`). The last world shows the turn
first and says its numbers in the message after, so writing with the change left
that world's row a turn behind; and waiting for the next frame cost a third of the
gain, so it is written as soon as the last numbers are in. What else is said comes
with the next turn or half a second later (`STRANGE_REPORT_MS`); pausing,
following, deleting and a game that ends are written at once, as before. A row is
also of the turn on show (`strangeNumbers`): worlds not on the screen are moved on
early, and six or seven of eleven rows were a turn ahead all the time.

Turns a second over the same turns of the same game, by turns:

| | before | an unchanged twin | after |
|---|---|---|---|
| quarter speed | 3.6, 3.7, 3.3, 3.3, 3.3 | 3.0, 3.4, 3.3, 3.7, 3.2 | 4.0, 4.0, 4.2, 4.3, 4.2 |
| pictures a second there, mean | 29.1 | 28.2 | 33.1 |
| full speed, mean of 8 | 12.0 | | 13.7 |

**A world deleted while time runs could stop time for good.** Found here by
deleting worlds at random moments, and older than this change. The worlds are told
to show a turn a few a frame, and one deleted between two frames threw, so the
worlds after it were never told; and when the deleted world was the one the rest
were waiting for, nothing took the next step. On 44 pages with some 350 deletions
the old page threw on 18 and stood still on 3, the new one on none.

## Units on the road held up the turn that opened (2026-12-23)

A unit sent further than it can walk today is under a standing order, and at the top of
every turn the page walked it on: it asked the engine for the next step (`/route`), gave
the step as an order (`/action`), was answered with the whole world and drew the whole
page, then did it again for the next step, and for the next unit. With eight units on the
road that is 16 to 25 requests and eight to twelve pictures before the player can start.

One `/travel` does it now (src/routes.rs). The engine takes the same steps by the same two
functions, for every unit in the same order, and answers once. The page settles which
journeys are over before it draws, and draws once. Explorers still go one at a time, since
each aims at what the one before uncovered, but in one request each instead of two a step.
A click on a tile out of reach goes the same way.

Node 24 on the 4 GB laptop, the site's own engine, eight units under orders:

| | before | after |
|---|---|---|
| End turn to the last picture, turn 51 (whole page, jsdom) | 1.8 s | 1.2 s |
| End turn to the last picture, turn 101 | 2.9 s | 1.6 s |
| maps painted while they walk | 7 to 12 | 2 |
| the engine's part of the walk, turn 51 | 49 to 198 ms | 13 to 56 ms |
| the engine's part of the walk, turn 101 | 213 to 503 ms | 18 to 55 ms |
| text handed to the page for it, turn 101 | 1.1 to 2.0 MB | 0.16 MB (0.6 the first turn) |

The two times are medians of eight turns, over two runs of each page in turn; the first
turn of a run is left out, as it also warms the script up. They include ending the turn
itself, which this does not touch. Not measured: a game in a browser, or the graphics
thread's part of the pictures that are no longer drawn.

The same turns were played on the page before and after, 24 turns over four games with
three to nine units travelling and exploring. After every turn the saved game, the units,
the orders still standing, the unit selected, the tiles and the page were the same, but for
one thing the old page had wrong: an exploring unit was lent a travel order while it
walked, and its bar, drawn meanwhile, said "Travelling" and offered "Explore" to a unit
that was exploring. What does look different is that the units set off together rather than
one after another.

`beta/travel_test.py` plays the page's half against a stand-in for the engine;
`travellers_walk_as_they_did_a_step_at_a_time` (src/routes/tests.rs) holds the engine's half
to the walk the page used to ask for.

## The panels blurred black for every picture (2026-12-24)

The standings, the tracker and the map controls had a `backdrop-filter` on every page that is
not lean. The browser draws such a blur again for each picture of the map, paused or not. The
map is fitted into the room the panels leave, so on the exhibition the two large ones blurred
the black round it; the controls blurred terrain under a ground 91% opaque.

They have no blur now, on any page. Their ground is 97% opaque instead of 91-93%, so nothing
shows through sharp where a viewer has dragged one over the map. Old and new pictures of one
page differ by at most 5 levels of 255 in the two panels, and by at most 14 in the controls
with terrain close under them.

The graphics process, 1366 x 768, `?fx=full`, medians of six to eight by turns:

| | before | after |
|---|---|---|
| front page paused, the globe turning | 219 ms/s | 154 ms/s |
| Doctor Strange paused | 47 ms/s | 26 ms/s |
| front page running, turns 20 to 90 | 19.6 ms a turn | 16.1 ms a turn |

The build tag keeps its blur: it is small, 74% opaque, and leaving it out saved nothing that
could be measured. Boxes that come and go keep theirs. `beta/lean_page_test.py` holds the
three to no blur and a dense ground.

## A new window size was painted four times (2026-12-24)

One step of dragging the window's edge painted the map and its chart four
times, all but the last unseen: in the `resize` listener, in the refresh a
second listener asked for in the same picture, as the live controls were placed
beside the panels, and in one more refresh that the deck's new width asked for
through its size observer. Now one listener does the whole of it inside
`paintMapOnceAfter` and paints once **before the event is over**: a split's
halves are told their size from inside a picture and are shown in that same
picture, so nothing here may be left to a later frame. The deck's observer asks
for a refresh only when the deck is not the size the page was last laid out
around.

A still world with the debugger bar, 59 window sizes, processor slowed four
times, two rounds by turns:

| a window size | before | after |
|---|---|---|
| map drawn | 4 | 1 |
| scripts | 43-45 ms | 27 ms |
| the page's thread | 140-143 ms | 117-121 ms |

The spare drawings had been hiding two faults:

- The chart kept its remembered size until its own observer spoke, a picture
  too late, and only a later drawing put it right. `resize` forgets the size.
- The live controls were placed before the panels had moved, and at five of
  eight sizes were left over the chart until the next poll. They are placed last.

`resize` runs twice in a size on purpose. Without the first the place in view is
read under the old size, and the map drifts a little with every size.

## A world that changed places was laid out again for one pixel (2026-12-24)

Doctor Strange gives its four boxes out by the table's order, and worlds change
places all through a game. A third of a 1,366-pixel window is 455.33 pixels, and
the boxes were rounded edge by edge: 455, 456 and 455 wide, and the two small
ones 106 and 107 high. So a world that moved to a box of the same kind was told
a new size, laid its page out again and painted its map again, for one pixel.
Boxes of a kind are now one size, as wide as the last column (`strangeGeometry`);
what is left over is a pixel between two boxes.

A world given one of the two large boxes was painted for the old box, again as
its standings came (`strangePaneHuds`), again about the ground the standings had
pushed the camera to, and again for the new box. The picture before the last
showed the wrong ground. It is now painted once, when the browser says the size.

And every world that had found north had stopped framing its ground. The page
turns the map itself then (`syncFoundNorth`), through the function a hand turns
it with (`orbitCamera`), and that marks the map as moved by somebody. Of twelve
boxes looked at in three pauses, eleven stood off their ground, by up to 134
pixels, or zoomed to between 0.58 and 2.1 times the right scale. All twelve now
stand on it exactly.

Measured on the same turns of the same worlds, 12 runs each, against two copies
of the page as it was:

| | before | the same again | after |
|---|---|---|---|
| map paintings a world's turn | 1.26 | 1.26 | 1.06 |
| new sizes a second, full speed | 7.1 | | 1.7 |
| page scripts, processor ms a turn | 35.7 | 37.6 | 33.4 |
| layouts a turn | 14.3 | 14.5 | 12.0 |
| the whole thread, processor ms a turn | 101 | 107 | 105 |

The last row is the honest one: the paintings saved were mostly of small boxes,
and the whole thread's time did not measurably move. This is worth having for
the picture, not for the speed.

### Measured and left: a flat map's ground kept between turns

A turn changes 8 to 26 of a flat map's thousand tiles, so the ground of the last
turn was kept as a picture and only whole-pixel boxes round the changed tiles
painted over (closed unmerged, #9120). It was made exact to about a pixel in
81,000 on early turns: that took a fixed order for border, terrain and territory
colours, each shared side of a hex drawn once, and wiping the boxes first. It
does not pay. On a slow computer more happens between two drawings of a world,
less than half of them could be patched at all, and the boxes were 18% of the
picture but the ink of 80% of the tiles reached into one. A drawing took 17 ms
as before, and Doctor Strange drew 23.5 pictures a second against 23.2.

On a watched flat world, where all of a much larger map is in view, it does: see "A flat world was painted
whole for thirty changed tiles".

## A map was drawn behind the panels that hide it (2026-12-24)

In Doctor Strange's two large boxes a world's standings and its victory tracker stand over its map. Their
ground is 97% solid, and at 1366x768 they cover 88% of that map (57 to 61% at 1440x900 and 1920x1080).
The map was drawn in full behind them, and these are the two worlds drawn most often. A tile, a city or a
unit that lies under a panel with all of its ink is now left out (`flatCoverTest`, `web/assets/app_setup.js`).

One drawing in those two boxes, 1366x768, with every effect, before / after, both arms at the same moment:

| | full speed | 1/2 speed | 1/4 speed |
| --- | --- | --- | --- |
| first box | 10.4 / 7.2 ms | 19.9 / 16.2 ms | 22.1 / 14.5 ms |
| second box | 10.0 / 5.2 ms | 18.2 / 10.9 ms | 29.4 / 21.2 ms |

For the page, three pairs of 14 seconds each: 51.4 / 53.5 pictures a second at 1/2 speed (4% more, and 14 /
10% of them late), 31.8 / 33.7 at 1/4 speed (6% more). Measured before the landmarks were stamped; with
them the two boxes are 20.2 / 10.9 ms a drawing at 1/2 speed. A page with one map gains nothing: its map
ends beside its panels.

- The panels are measured when the browser says that one has another size, and not for each drawing, which
  would lay the page out in the middle of it. That word comes after layout and before paint, so ground a
  panel has just left is drawn before anyone can see that it was missing: 27 of 873 drawings in 16 seconds.
- How far ink reaches was read off played worlds, the seen part of a map drawn cut and whole at one moment.
  A tile's paper reaches 3.2 hex sides from its middle. A nameplate's glow is 7 pixels wide at any zoom, so
  a city has a margin in pixels as well: with one in map units only, plates ended at a panel's edge.
- Those worlds draw each turn on a canvas of their own and show it when all are ready. The first version
  left out ground only on the page's own canvas, and so in one drawing of seventy.
- The colours of the ground and the tints and borders of empires were painted in the order they were first
  met. Tiles lie over each other by a hair, so a tile more or less at an edge of the view moved the line
  between two others. They have an order of their own now, on every flat map.
- What still differs is the seam between two batches of 48 tiles: half of the drawings differ in fewer than
  160 of some 40,000 pixels. With all tiles in one batch it is 11 at most, by 16 of 255 or less.

## The opening card left before the world was drawn (2026-12-25)

The card a first visit opens on (CIVVIS, "Starting a new world") began to fade when the page was handed
its world. The page had still to draw it: a quarter of a second to a whole one of work in these visits.
For that long a visitor saw the page without its world, with an empty map and a menu in the wrong
place, and then everything moved at once. The front page and Three Fronts keep their stage unseen until
their world is in place (`exhibition-boot`) and did not move; the AI Debugger, Doctor Strange, Edge of
Tomorrow, Moneyball and At World's End did.

A card that is up now stays until the page has drawn (`seat-known`), goes with the frame that shows the
world, and fades in 120 ms where it took 400. It waits four seconds at the most, and an engine that
failed drops it at once. A card that is not up yet is not raised for this, so a quick visit sees none.

First visits to the published pages on a `windows-11-arm` runner, as published and with this change by
turns, two each: a laptop at 10 Mbit/s with its processor held to a half, and a phone at 1.6 Mbit/s and
a quarter. "Moved in sight" is the browser's measure of movement (0.1 is a page that needs work),
counted from when the card began to go.

| | an undrawn page in sight | moved in sight | world clear of the card, after its drawing |
|---|---:|---:|---:|
| AI Debugger, laptop | 322 -> 0 ms | .231 -> 0 | 43 -> 137 ms |
| Edge of Tomorrow, laptop | 406 -> 0 ms | .185 -> 0 | 42 -> 145 ms |
| Moneyball, laptop | 262 -> 0 ms | .193 -> 0 | 85 -> 149 ms |
| AI Debugger, phone | 483 -> 0 ms | .380 -> 0 | 37 -> 129 ms |
| Edge of Tomorrow, phone | 550 -> 0 ms | .529 -> 0 | 36 -> 130 ms |
| Moneyball, phone | 496 -> 0 ms | .314 -> 0 | 43 -> 145 ms |

The world is therefore seen whole about a tenth of a second later than it was. The first version waited
two frames and kept the old fade, which cost half a second; it was measured on Doctor Strange and At
World's End too, and nothing moved in sight there either. `beta/shim_test.py` holds the card to this.

## The first world was drawn and then kept out of sight (2026-12-31)

The front page and Three Fronts draw their first world unseen, so that it does not arrive
as a jump, and showed it two frames later. The second turn was ready by then and was drawn
in those two frames, so nobody ever saw the first, and a slow computer held a finished
picture back for a quarter of a second.

The next turn waits for the stage now (`stageHeld`, `specFrame`), and the stage is shown in
the first frame after the world is drawn. The second frame had one thing left to hide. The
site learns the hour of its build from a file that may come after the first world, the build
tag stood down until it had it, and on the second turn the tracker made room for the tag: 28
pixels. The tag stands from the first turn now, and says the hour of the build when it is
known.

Old scripts and new on `/test`, game 7, warm visits by turns, medians of 8 (6 in the last two rows):

| | drawn to in sight, before | after | world in sight sooner in |
|---|---:|---:|---:|
| a seventh of an M5 Pro's speed, lean, 1366x768 | 275 ms | 170 ms | 6 of 8 |
| a quarter, 1366x768 | 144 ms | 72 ms | 8 of 8 |
| half, 1920x1080 | 81 ms | 55 ms | 5 of 8 |
| a quarter, a phone's size | 66 ms | 22 ms | 5 of 6 |
| a quarter, Three Fronts, 1366x768 | 336 ms | 71 ms | 6 of 6 |

The gap was shorter in every pair but the time before it differs by more from visit to visit,
hence the last column. Turn 8 came when it did before or sooner in all rows but the first, where
the runs do not say (3 of 8 sooner, 0.08 s later in the middle). Every panel's box was read in
the five frames after the stage is shown: on the front page the same ones move as before, by 1 to
3 pixels. On Three Fronts the standings lose 13 pixels with the next turn, which was unseen.

Tried and left: one pixel of a canvas that is read back (`willReadFrequently`) used early, as
is done for a plain one ("The first plain canvas waited for the globe's surface"). Its first
use waits 6 ms for the graphics process, 40 at a seventh of the speed, but the first world
came no sooner here, where that process is quick. Also the rule that keeps the stage unseen,
written without its `*`: 614 elements are styled again when it is let go and not 946, 15 ms at a
seventh of the speed, and the world came no sooner for it.

## An opening fitted its text five times (2026-12-31)

The text fitter went over all its text twice before there was a world, once with it, and twice
more in the half second after. Two of the five were owed.

- **Before the page's scripts were all there.** The rule that leaves out the text of shut
  sections stands in `app_setup.js`, and the fitter ran at the end of `app.js`: it had 472
  elements styled and 186 laid out inside sections nobody had opened, and then ran again.
  It waits for that rule now (`responsiveTypeReady`).
- **For a width it had just been fitted at.** The watcher of the standings' width tells of
  it first when the table is new, after the fit, and all 128 texts were fitted again. A fit
  from nothing notes the width it is for (`standingsWidthFitted`).
- **For one pixel of height.** A panel that is as wide as it was, and taller or shorter, has
  its boxes gone over, which is cheap where nothing moved, and only the text whose room is
  another now is measured (`recheckResponsiveType`). A new width still means all of it.

One size was wrong before this and hidden by the extra fits. A column of names has the size its
longest needs. On Three Fronts three of four empires leave the standings with the second turn,
and "Rome" went on at 11 px where it has room for 13, until something else had the table fitted
again. A column that has another number of cells is measured again.

The page thread's own processor time, not the clock's, at an M5 Pro's full speed; game 7, lean,
warm visits by turns:

| | until the first world, before | after | less in | until turn 8, before | after | less in |
|---|---:|---:|---:|---:|---:|---:|
| front page, 1366x768 | 168.7 ms | 163.9 ms | 14 of 14 | 307.4 ms | 295.9 ms | 13 of 14 |
| front page, a phone's size | 196.7 ms | 185.0 ms | 12 of 12 | 334.4 ms | 327.2 ms | 12 of 12 |
| Three Fronts, 1366x768 | 188.3 ms | 178.7 ms | 11 of 12 | 340.0 ms | 329.7 ms | 10 of 12 |

By the clock, with the page thread held back and the machine busy with other work, single visits
differ by 100 ms and more. At a quarter of the speed the world was in sight 54 ms sooner in the
middle of 24 pairs (16 of them sooner) and turn 8 came 47 ms sooner (19 of 24). At a seventh one run
of 14 pairs said 20 ms sooner and 37 later, a second of 16 said 40 and 59 sooner; of the 30 pairs
19 had the world sooner and 20 had turn 8 sooner.

Every size was checked against a fit from nothing: at six moments of an opening and after the
window was made shorter, taller, narrower and wider, on five sizes of window and on Three Fronts,
9,629 texts and none at another size. The same check finds 26 where a new width is passed over on
purpose.

Looked at and left:

- **The 65 ms style pass when `app.js` starts** is not there. A trace that names the script
  behind each pass has the browser work out the lines of a megabyte of script, once, inside the
  first pass it names. Half the stylesheet taken out changed nothing; without the names it is gone.
- **The fonts a Mac searches for the page's symbols.** In a fresh process a warm opening makes
  69 searches, 155 ms at a seventh of the speed. A list that names the fonts makes none and has
  110 ms less layout, but the world came no sooner in six pairs, and 21 to 26 of the site's 126
  symbols change their shape or width. Windows has had its own font named since 2026-12-24.

## Chrome read the shut sections as the page opened (2026-12-31)

A tenth of an opening's work on the page thread was the layout of text and controls nobody could
see, and no script had asked for it. The deck has nine shut sections with 92 controls in them. The browser hides the body of a shut `<details>` (`content-visibility: hidden`) and does
not lay it out, unless something asks about an element inside. Two parts of Chrome ask:

- its form filler, about every control, inside `Document::FinishedParsing` and once more after:
  each section it comes to is styled and laid out for the answer, eight passes in a row, between
  the first world being drawn and being seen;
- its page reader (`AIPageContentAgent`), about all the text, once, half a second or so later:
  1,295 elements styled and 654 boxes laid out in one task, 90 ms at a seventh of an M5 Pro's speed.

A shut section has no body now while the page opens (`display: none`), and both pass it by.
Fifteen seconds after the page has loaded, or with the first Ctrl+F, the sections are `findable`
and hidden as before, so the browser's search still finds words in a shut section. That costs
5 ms for all nine at a seventh of the speed, and Chrome did not come back to read them.

Old and new by turns, game 7, lean, warm visits. The page thread's own processor time at full speed:

| | until the first world, before | after | less in | until turn 8, before | after | less in |
|---|---:|---:|---:|---:|---:|---:|
| front page, 1366x768 | 164.5 ms | 157.9 ms | 10 of 12 | 298.9 ms | 274.9 ms | 12 of 12 |
| front page, a phone's size | 186.3 ms | 173.5 ms | 12 of 12 | 326.9 ms | 300.3 ms | 12 of 12 |
| Three Fronts, 1366x768 | 183.4 ms | 176.1 ms | 12 of 12 | 332.5 ms | 307.3 ms | 12 of 12 |

By the clock, front page, the middle of 16 pairs:

| | world in sight | sooner in | turn 8 | sooner in |
|---|---:|---:|---:|---:|
| a seventh of the speed | 128 ms sooner | 16 of 16 | 208 ms sooner | 16 of 16 |
| a quarter | 58 ms sooner | 14 of 16 | 102 ms sooner | 14 of 16 |

This is Chrome 159 without a window. Which readers a visitor's browser has is up to the browser;
one with neither gains nothing and loses nothing. The deck's 87 boxes are where they were, before
and after the sections are `findable`, at a laptop's and a phone's size, and each section opened
during the opening and after it shows what it did.

To find such work: no script is named for the pass, so `devtools.timeline` alone says nothing.
Trace `blink` and `toplevel` as well and read what the pass stands in.

## The engine's own checks stop it without a message each (2026-12-31)

Rust checks every index, every empty `Option` and every growing list. Each such place in the
engine calls a function that writes the message of a crash, with where in the source it was. No
game comes to one, and a visitor downloads and compiles nearly twenty thousand of the calls.

`tools/engine_checks.mjs` empties eight of the standard library's functions by name before
`wasm-opt` shrinks the module, and wasm-opt puts `unreachable` in place of each call. The engine
stops where it did and plays the same games. The published engine of the day (`178343d36`), as it
was and with this, both with their rare branches marked:

| | before | after |
|---|---:|---:|
| the engine, brotli | 4,716 KB | 4,640 KB |
| its first part, which a first visit waits for | 3,271 KB | 3,215 KB |
| functions | 36,172 | 34,673 |

The engine's instructions in node, compiling included, in both orders; the same file twice differs
by up to 0.5%:

| | seed 7 | seed 8 | seed 9 |
|---|---:|---:|---:|
| to turn 3 | -1.6% | -1.8% | -2.1% |
| to turn 15 | -3.1% | -3.1% | -3.6% |
| to turn 40 | -2.4% | -2.5% | -2.9% |
| to turn 110 | -1.2% | -1.2% | -1.3% |
| to turn 230 | -0.4% | -0.6% | |

So the engine does not play faster. The saving is about 0.7 billion instructions however long the
game is: there is less for the browser to compile, and it compiles at the start of a visit.

What is lost is the wording of these crashes ("index out of bounds: the len is 3 but the index is
5"). The page gives the engine's functions on the way there instead (`stoppedAt`, `beta/worker.js`),
by number; the `functions.map` of the build, in the `civvis-wasm-symbols` artifact of the run that
published it, has their names. A crash with words of its own (`panic!`, `expect`, an `Err`
unwrapped) says them as before.

Weighed and left: every crash without its message, and the places in the source out of the data
too. That is 3.4% of the download and 4 to 5% of the work to turn 15, and no crash of the engine
would say anything. `CIVVIS_ENGINE_CHECKS=0` publishes an engine with every message.

A short game says nothing about a long one: to turn 110 this looked like an engine 1.2% faster.
Take two lengths before saying what a saving is made of.

## The AIs' notes come when their panel is open (2026-12-24)

Every turn's document carried what the AIs had noted since the last one (`ai_reasoning`), for the
AI strategy panel. The panel is folded unless somebody opens it, and the notes had grown from 57 KB
a turn to 173 of the 488 between turns 60 and 140 (250 at the busiest): written by the engine,
copied, parsed, and 6,000 of them kept by the page, every turn.

- **A folded panel asks for none.** `paintedQuery` names the last note the page holds (`&think=`)
  only while the panel is open, and the engine leaves them out of an answer to a page that names
  none, as it always did. Nothing is lost: the engine holds the last 6,000 notes itself, as many as
  the page would.
- **An opened panel reads them at once**, by `GET /reasoning?think=N`: 240 rows 28 ms after the
  press at full speed. A paused or a finished game plays no turn that would bring them. A turn
  already on its way may bring the same notes again; the page takes each once, by its number.
- **The look-ahead asks as the page last did** (`readAhead`, `beta/shim.js`), so opening or
  folding the panel costs it one guess. ⚠ The opening read still says `think=0`: the site finds
  that read's baked answer by it, and without it every visit would wait for its engine.
- **A civilization notes a thing once a turn** (`Journal::note`). One line, "Ostia needs no
  foreign spread", was written for every Missionary and every city, up to 900 times a turn. From
  turn 120 on, 4 notes in 5 were repeats, and the panel reached back 9 turns. It now reaches back
  over 20. The journal is not read by the game, which plays the same.

Both versions at the same moment, each in its own browser, quarter speed, turns 90 to 170 of one
game, 9 rounds: the page's work a turn 3.4% less (89.9 to 86.6 ms, less in 9 of 9) and 1.5% more
turns a second (more in 8 of 9). One after the other the same change could not be told from the
host's own load. Held by `beta/reasoning_panel_test.py`, `beta/shim_test.py` and the journal's tests.

**Looked at and left (the same day):**

- The graphics process holds 450 MB for the page, but 435 for `/performance` too while that is
  being drawn, and 50 when it rests: Chrome's own, on a Mac. The page asks for 22.
- The page's process has 60 MB of system font tables, one copy for each size of text: Mac Chrome.
  A third of the copies went on 2027-01-01 ("On a Mac each weight of text").
- The longest waits on the front page (110 ms at a sixth of the speed) are a game's first and last
  turn, drawn in one picture on purpose (`render`).

## The unknown was looked up by a key in words (2026-12-24)

Under the veil a flat map lays blank chart over the whole frame and known ground over
that, so every drawing asks of every hex in and round the frame whether it is known
(`hiddenMapViewport`: some 2,000 hexes at the opening zoom, 4,400 zoomed out), and then of
all six sides of every known tile, twice, where the edge of the known world runs. Each
question made two positions and a key such as `"12,7"`, and looked the key up. It is asked
again at every step of a drag, in single player, in the debugger and in each world of Doctor
Strange.

`hiddenMapCellAt` and `veilDrawsGroundAt` now read the known tiles by row and column, from
the list `nbrTile` already keeps (`tileCells`, `knowsCell`); round the world a row or a
column is numbered by `mapRow` and `mapColumn`. A world with a tile off its own rectangle is
asked by key as before.

One drawing of the map with the camera moved, at a quarter of this Mac's speed, 1366 x 768,
the median of 24, the same world in both:

| single player, turn 1 | before | after |
|---|---|---|
| as it opens | 4.3 ms | 3.0 ms |
| zoomed out to 45% | 6.2 ms | 3.8 ms |
| zoomed out to 25% | 8.7 ms | 5.0 ms |

The pictures are the same to the last bit at every zoom. In Doctor Strange the question was
14 ms of the 128 that drawing the worlds' maps cost a turn at that speed, and is 3 of 101. `TheTileOverAnEdge` in `beta/frame_budget_test.py` puts more than 100,000
hexes to the old wording and the new in every kind of world, and holds the veil to no key at
all.

## The standings and the tracker were painted on extra sheets (2026-12-24)

A resting page asked the browser's graphics process for 28 sheets and 7 flushes in two
seconds; every turn added about 170 and 180. They came from decoration in the two panels
whose numbers change each turn. Text under an `opacity`, a blurred inner shadow, and a
rounded cut inside a rounded cut cannot be painted in place: each is drawn off the screen
and laid over the panel, again for each change beside it, on the lean page too.

- The meters' inner shadow is gone. It was black on `#030405`, which nobody could see.
- The opening estimate, a flat trend and the city mark are dimmed in their colour, and so is
  their shadow, instead of with `opacity`.
- `#victoryhud` and its tracker section no longer cut what they hold. The rail inside does,
  and nothing in them reaches their round corners.
- A name cell is square until the pointer or the focus is on it: it has no ground to round.

The same change of numbers with the game paused, 1366 x 768, lean page: the tracker's 27
numbers took 53 flushes and take 13 (2.6 ms of the graphics process, now 0.6), the standings'
98 took 29 and take 13 (2.3 ms, now 1.2). Turns 20 to 100 of one game, the same in each, the
median of six:

| graphics process, a turn | before | after |
|---|---|---|
| lean page | 13.7 ms | 10.8 ms |
| full page | 28.6 ms | 24.1 ms |

The page's own thread is as busy as before. Old and new pictures of one paused page, at six
window sizes in Chrome and three in WebKit, differ by at most 11 levels of 255, in the
dimmed figures; a phone's do not differ at all. `PanelsArePaintedInOnePass` in
`beta/frame_budget_test.py` holds the four rules.

Looked for and left: Doctor Strange's faint rows are under an `opacity` as well (88 flushes a
change, 31 without), but five rounds did not show it in the time a turn takes. The turn
gauge and the standings' rows keep their rounded cut, which their colours do reach.

## The minimap cost more than the map (2026-12-23)

The minimap's ground was painted as shapes: the outline of every patch of a colour, some
45 colours, each filled and stroked, again wherever the camera went. The page keeps an eye
on what that costs its own thread and paints it less often when it is dear. It cannot see
what it costs the graphics process, which paints a path that wide as a mask of its own, on
the one thread that also puts the map on the screen.

The commands the page sends for it, written down over 24 frames of a dragged globe (a
player's world at turn 101, 163 pixels a side at 1.25 pixels a point), were given again to
real canvases on the 4 GB laptop's Adreno, on a page with nothing else on it:

| one minimap a frame, by run | before | after |
|---|---|---|
| lean page, the graphics process | +11.3, +13.2, +13.5 ms | +4.8, +3.4, +2.1 ms |
| every effect, the graphics process | +21.7, +19.3 ms | +7.2 ms (one run) |
| lean page, pictures a second | 31 to 60 | 48 to 61 |
| every effect, pictures a second | 28 to 52 | 60 |
| lean page, the page's script | 3.3 to 4.0 ms and more | 5.0 to 8.2 ms |

("And more": the old script's figure is for sending the commands, without working the
shapes out, some 2 ms more in Node. The new one's is all of it.) The wonders' rings were
left out of "after" by mistake; the next section's figures have them. The page paints the
minimap once or twice for an order and once a turn, up to thirty times a second under a
hand on the camera, and ten times a second as the globe turns by itself where the page is
not lean.

The ground is a picture now, worked out by the page (`planetMiniLooked`, app_setup.js),
and the graphics process is handed 204 by 204 pixels. Each pixel is a direction, and a
square map of all directions says which cell lies that way. A pixel is looked up once; only
where the one beside it has another colour, a tenth of them, is it looked up four times
more and given the middle of the four. The outline of what the camera sees, the cities and
the wonders' rings are painted over it as before.

- **It looks the same.** Set side by side at three times the size, the painted and the
  looked-up minimap cannot be told apart but by which way a pixel on an edge went. One look
  a pixel can: coasts are a row of steps.
- **The opening is not slower for it.** The map of directions takes 40 ms the first time on
  the laptop, so it is drawn up in idle moments, 4 ms at a go, and the ground is painted
  until it is there.
- **One way for every page.** A page without a graphics processor had a look-up of its own,
  from the squares of its globe, at two looks for every pixel: 5.4 ms in Node where this is
  1.6. It uses this one.
- A world of more than 20,000 cells is painted still, for many of its cells are smaller than
  a pixel.

Not measured: a real game in a browser, or another graphics processor.

`beta/minimap_look_test.py` holds the map of directions to a search of every cell and each
pixel to the directions worked out afresh, on an uneven world.

### Project two minimap pixels at once (2026-12-25)

The globe minimap has to turn with the camera. Its vector fill in
`tools/globe_fill.rs` projects two adjacent pixels at once, or two of the
four samples on a colour boundary. It uses the same double precision and the
same order of operations as `planetMiniLookPixels`, which still paints on a
browser without vector WebAssembly. A separate instance of the small globe
module keeps the directions, spans and palette across turns, including when
the main globe uses the graphics processor. The rim is blended as before.

In Chrome 159, five batches of 18 views of the 864-cell test world, alternating
which ran first, took 1.93 → 0.93 ms per azimuthal minimap at 163 CSS pixels
and display scale 2 (median batch). At fourfold CPU slowdown that was
8.17 → 3.91 ms. The orthographic view took 1.48 → 0.73 ms and 6.29 → 3.10 ms.
These times cover the ground of the minimap alone. In a 3,242-cell game at
fourfold slowdown the two versions agreed on all 3,875,328 pixels over 128
pictures. `beta/minimap_look_test.py` compares every channel across both
projections, including a change of world and the script fallback.

### The minimap is painted in memory (2026-12-23)

What stands on the minimap was still painted by the graphics process: the cities, shape by
shape where the page is not lean, the camera's outline with its shadow, and the wonders'
rings. The canvas is small, so it is kept in the page's memory now (`willReadFrequently`):
the page paints it, and the graphics process is handed the finished picture. The same
recording as above, every effect on, 19 cities in sight, two runs:

| one minimap a frame | on the graphics processor | in memory |
|---|---|---|
| the ground alone, the graphics process | +1.5, +1.6 ms | -0.5 ms (one run) |
| all of it, the graphics process | +6.1, +3.3 ms | +1.8, -0.3 ms |
| all of it, the page's script | 6.7, 6.2 ms | 7.3, 7.8 ms |

The script's time in memory includes the painting, which a browser leaves until the page
has finished its frame: the bench read a pixel back to have it done at once. (The first
run was without the wonders' rings.) Side by side at three times the size the two cannot
be told apart; 93 of 41,616 pixels differ by more than 32 levels.

- **Everything laid on it is in memory too**, or each laying would wait for the graphics
  processor to hand a picture back: the ground that is kept between redraws, on the globe
  and on the flat map, and a lean page's city badges, which have a sheet of their own
  (`cityMiniBadgeSheet`).
- **A ground that is still painted costs the page more**: 10.5 ms of script where it was
  4.2, and nothing of the graphics process where it was 8.3. That is a world of more than
  20,000 cells, and any world until its map of directions is there.

Not measured: a lean page (the laptop had no memory to spare for it), a real game in a
browser, or another graphics processor.

`beta/minimap_look_test.py` and `beta/city_badge_sheet_test.py` hold the canvas, and all
that is laid on it, to be in memory.

### A slow page never had the map of directions (2026-12-25)

The map of directions was drawn up in idle moments, a slice of 4 ms at a time, or one every
two seconds if there were none. A page an eighth as fast has none while a game runs. After
14 seconds and 102 turns the map was still not there, and each of those minimaps had been
painted, at 25 ms, where a looked-up one takes 11: the computers it was made for were the
ones that did not get it. A slice waits for 50 ms at most now (`PLANET_MINI_LOOK_WAIT_MS`).
All of it takes 33 ms at that speed, which two or three turns with it win back.

Watching, slowed from the load on, before and after:

| | map there after | pictures a second | turns a second |
|---|---|---|---|
| lean page, an eighth of full speed | more than 14 s, 2.0 s | 23.6, 25.7 (5 of 5 pairs) | 7.9, 8.6 |
| every effect, an eighth | more than 8 s, less than 8 s | 21.4, 22.3 (4 of 4) | 7.0, 7.4 |
| lean page, a quarter | 1.5 s, .5 s | | |

With the whole browser on the slow cores no difference was seen in 7 s (7.0 and 7.0).

- **Slow the page before it loads.** The benches here slowed it from turn 20 or 45 on, when
  the map had long been drawn up at full speed. That is a computer nobody has, and it hid this.
- **Tried and taken out: the minimap's ground filled in the lean page's ground worker.** With
  the page alone slowed it drew 5 to 8 pictures in a hundred more. But that leaves the worker
  at full speed. With the whole browser on the slow cores the globe had turned by 2 degrees
  when an answer came. Held to a pixel, six answers of eight were thrown away and the page was
  slower (0 of 5 pairs better); held to six, it was no better than without (3 of 6).

## A flat world's minimap was 3,404 shapes (2026-12-25)

With its ground kept from turn to turn ("A flat world was painted whole for thirty changed tiles"), the
dearest thing left in a large flat world's turn was the smallest on the page: a minimap of 224 by 80 pixels.
Every tile's outline was filled for its ground and again for its owner. The page only writes those shapes
down; they are filled when the finished picture is laid on the minimap, which is why the time showed up
under a `drawImage` of a tiny canvas:

| one minimap, ms | full speed | 1/4 speed |
|---|---|---|
| tiles written down | 1.1 | 4.5 |
| filled, as the picture is laid down | 2.1 | 8.3 |
| all of it, before | 3.4 | 14.2 |
| all of it, now | 0.5 | 2.6 |

The tiles of a flat world stay in place on its minimap, wherever the camera goes. So which tiles a pixel
holds, and how much of each, is worked out once (`flatMiniStage`, app_setup.js), and a turn only mixes their
colours. The large world of 74 by 46 tiles at 1366 by 768, both arms at the same moment, medians of 5 rounds:

| before / after | pictures a second | turns a second | the page's thread, ms a turn |
|---|---|---|---|
| 1/4 speed | 36.4 / 40.8 | 12.1 / 13.6 | 82 / 73 |
| full speed | 59.9 / 60.0 | 30.5 / 31.8 | 17.3 / 14.9 |

- **It looks the same, less a fault.** Tiles filled in batches left faint slanting lines over open sea,
  where one batch met the next; there are none now. One pixel of 17,920 differs by more than 64 of 255.
- **No turn waits for it.** Working it out takes some 10 ms, so eight turns do an eighth each and the tiles
  are painted until it is done.
- **A chart that still grows is painted as it was**: every tile found lays it out anew.

`beta/flat_minimap_look_test.py` holds each pixel to a search of every tile, on turned, fine and broken
charts, and the colours to the turn they belong to.

## The ground is painted in a worker, beside the page (2026-12-24)

A lean page paints the ground a turn changes on the processor, and that was a third of a
turn's work in Three Fronts: 40 ms of 120 at a quarter of the speed. A worker
(`web/assets/ground_bake_worker.js`, with the painters of `web/assets/ground_bake_shared.js`)
does it now, by itself on a lean page. It came in three steps on one day: painting behind
`?worker-bake=1` (#9093), the marks' keys and close-up squares as well (#9339), and the page's
pace, without which it made the page less smooth.

**What it does.** It gets the planet's cells once a world and the changed tiles and squares
every turn. It paints the patches, or up to three close-up squares, on one sheet of 512 x 512,
and makes the keys of the marks from the same tiles. The page gets a picture of the sheet and
gives its patches to the graphics card. The turn waits for them (`workerGroundBakeHold`), is not
acknowledged, and is then drawn whole; the globe turns meanwhile. An answer that comes after
something newer was drawn is dropped, and when the worker fails the page paints that turn itself.

**What held it back.** The first two steps made the average better and the long waits worse
(over 50 ms: 34 to 50 on the globe, 7 to 31 zoomed in). Four causes:

- The page took the 2 ms of handing a turn over for what the turn costs, and drew the whole of
  it in one picture instead of two or three (`turnTakesTwoPictures`). The finished turn had an
  animation frame of its own, too, beside the page's. It goes back to the front of the page's
  queue now (`specPending`), as a turn that has just arrived.
- One picture that also paints ground or marks costs ten times the usual. It moved the page's
  estimate of a picture (`drawCost`) so far that turns were drawn in one lump for twenty turns on
  end. No picture counts for more than twice what is known now (`noteDrawCost`).
- Faces for another zoom were asked of the worker while the page made the same ones, a few
  squares a picture. The page was first six times in seven, and the turn had waited 200 ms for
  nothing. The page alone makes them again.
- The sheet has to be in memory (`willReadFrequently`). From one on the graphics card a browser
  reads the whole picture back for every patch cut from it: 13 to 20 ms for eleven patches at a
  quarter of the speed, and 0.5 from one in memory.

Measured by turns on one build, worker off / on, on the lean page, means of three. The processor
throttle does not reach a worker, so this one painted everything four times over:

| | map pictures a second | 95% of the waits | page's work a turn | turns a second |
| --- | --- | --- | --- | --- |
| Front page, 1/6 speed | 42.3 / 50.8 | 41 / 33 ms | 97 / 94 ms | 7.9 / 7.7 |
| Three Fronts, 1/4 speed | 40.7 / 44.4 | 49 / 35 ms | 73 / 67 ms | 13.4 / 12.2 |

The longest wait is as long as it was (160 ms on the front page): it is something else. With full
effects the graphics card paints the patches and there was nothing to gain, so that page has no
worker. Nor has a computer with two processors, where the engine and the page have one each, or
with 2 GB of memory: it takes 40 MB (497 to 538 in the page's process, at turn 145).
`?worker-bake=1` turns it on in any of them, and `?worker-bake=0` off everywhere. The painters
are fetched after the first turn that could use them; `index.html` does not name them.

**Two things only a comparison of pixels showed:**

- Chrome smooths the edge of a clip on a page's canvas and not on an `OffscreenCanvas`. Volcanic
  soil, the one thing clipped to its cell, had jagged edges. Where the browser does that
  (`clipsHaveHardEdges`; WebKit does not) the cell is painted on a canvas of its own and cut by a
  fill. Before, 502 of 43 million colours were off by more than 40; after, 10 of 60 million.
- A square the globe turns to while the worker paints is painted as it was the turn before. It
  used to count as done. It waits again now (`plan.pending`), and a close-up one is taken off the
  sheet and painted once more (`plan.places`).

`beta/worker_bake_test.py` holds the two sets of painters, and the keys of the marks, to each
other, and the turn to its order. Checked live too, in Chromium: the ground read back from the
graphics card every second or so, on the globe and zoomed in, against one painted afresh, is as
true with the worker as without. Not measured: a real slow computer.

### A turn's ground is asked for as the turn arrives (2026-12-24)

The worker cost a slow computer turns. A turn that arrived waited for the page's next picture
to be handed over, and its answer for the picture after that: a refresh of the screen more a
turn than without a worker. Three Fronts at a quarter of the speed played 17.0 turns a second
on a lean page and 22.6 on one with full effects, which has no worker.

It is handed over as it arrives now (`workerGroundBakeAhead`, called by `specFetch`), so its
ground is as a rule there by the picture that would have asked for it. The order is what it was:
a hand on the map goes first, the turn before stays acknowledged until this one is drawn whole,
and no other is asked for meanwhile. A turn the worker has nothing to do for is remembered
(`declined`), so that it is not planned twice.

Both arms at the same moment, each in a browser of its own, lean, 1366x768, before / after:

| | turns a second | map pictures a second | processor time of the page's process a turn |
| --- | --- | --- | --- |
| Three Fronts, 1/4 speed, turns 20-70 (6 pairs) | 17.0 / 22.5 | 57.6 / 55.9 | 100 / 89 ms |
| Front page, 1/4 speed, turns 30-120 (6 pairs) | 12.4 / 13.1 | 55.5 / 55.2 | 170 / 166 ms |
| Front page, full speed, turns 30-120 (4 pairs) | 15.7 / 15.6 | 60.0 / 60.0 | 108 / 109 ms |

More turns in every pair at a quarter of the speed. The throttle does not reach the worker, so on
a computer that is slow throughout its answer takes longer than here, and the gain is smaller.

**Measured and left: the worker with full effects as well.** With this in, at a quarter and at a
third of the speed: 11% and 2% more pictures, 2% and 3% fewer turns, 3% more processor time, and
40 MB. At half and full speed nothing changed before it. It stays with lean pages.

## Which computers get the lean page (2026-12-24)

**A visit to Doctor Strange made the site lean for a week, on any computer.** A page that measures
itself as slow writes the day down, and the visits of the next week open lean. Doctor Strange gives a
world it does not show a few ticks a second, on purpose, and the watcher in that world's page took them
for the frames of a slow computer. With the page at 60 pictures a second, 7 of its 11 worlds wrote the
mark within 32 to 35 s, and the front page opened after it was lean: no antialiasing, a chart that
follows once a second. A page in a box is not measured now, and neither is Doctor Strange itself, where
lean effects changed nothing: at full, half and quarter speed the pictures a second and the thread's time
were the same with every page lean as with every page full, and the memory (read at full and quarter
speed) was no lower. The mark has a new name
(`civvis-lean-measured`), so the ones already written count for nothing; a computer that is slow is
measured once more, in 9 s.

**A page at 36 to 50 pictures a second stayed as it was.** It took half of the frames being late to go
lean, so at a quarter of the speed the front page held 36-51 in 12 of 13 stretches, for as long as it was
watched, while at 1/4.5 it went lean after 8 s and then held 44-60: the slower computer had the smoother
page. A stretch with
a fifth of its frames late now counts for half of one with half of them late.

| speed | late frames, full page | went lean before | goes lean now |
| --- | --- | --- | --- |
| 1, 1/2 | 0-2% | no | no |
| 1/3, 1/3.5 | 1-34%, few stretches running | no | no |
| 1/4 (two runs) | 2-46%, most over 20% | no | after 14 and 29 s |
| 1/4.5, 1/6 | 53-92% | after 8 s | after 8 s |

What it is worth there, the two pages at the same moment at a quarter of the speed: 46.8 / 54.8 pictures
a second (more in 5 of 5), the same turns. In a run with the computer less busy both were near 60, and
such a page does not go lean. The front page, Three Fronts, the debugger and Edge of Tomorrow at full
speed had 0 to 3% of their frames late.

## The standings faded in every picture of a running game (2026-12-24)

A cell of the standings had a fade of .12 s on its ground, for the pointer that comes over it.
The ground of a cell also changes when the lead of its column does, and in play some column's
lead does nearly every turn. So with ten turns a second a cell or more was fading in every picture
(`document.getAnimations()`: the UNITS column alone in 76 of 100, and ten more of the eleven),
and every picture was styled, painted and layered again for it. Lean pages had been without it since
#7671. Doctor Strange's worlds and Three Fronts had it as well.

The fade runs only while a pointer is over the standings now (`#playerhud:hover .ribbon-stat`).
A lead that changes hands changes its cell at once.

The front page with full effects, 1366x768, turns 30 to 110, both arms at the same moment, medians
of 6 rounds, before / after. At a quarter of the speed an unchanged twin ran beside them and
differed by 1.8% at most (pictures by 1.4%, turns by 0.2%); at full speed there was none:

| | 1/4 speed | full speed |
| --- | --- | --- |
| map pictures a second | 35.6 / 39.5 | 60 / 60 |
| turns a second | 10.1 / 10.6 | 12.5 / 12.4 |
| longest wait | 150 / 75 ms | 17 / 17 ms |
| styling, a second | 103 / 80 ms | 30 / 22 ms |
| page's thread, a turn | 95.8 / 90.2 ms | 24.3 / 22.9 ms |
| graphics process, a turn | 22.1 / 20.1 ms | 26.9 / 23.2 ms |

Three Fronts at a quarter of the speed: 48.3 / 49.7 pictures and 16.1 / 16.6 turns a second, more
in five of five.

## The canvas was asked for its scale for every city and bar (2026-12-24)

A city's badge and a unit's health bar have to know how many device pixels a unit of the canvas
is. `cityBadgeStamp` and `healthFigureLegible` asked it (`getTransform`), once a badge and once a
bar, on every picture. The answer is always `DPR`: the globe and the minimap set that outright at
the start of their paint, and all that comes after is a chart's tilt, which changes heights only,
or a turn. Now they hand it on, and a painter that does not know its scale still asks
(`canvasScale`).

Counted in Node on a lean page watching a game (turns 60 to 90 before, 60 to 72 after):

| `getTransform` calls | before | after |
| --- | --- | --- |
| a turn | 134 | 0 |
| a picture of the globe turned a little | 58 | 0 |

An ask took 1.6 to 2.3 us in Edge on a Snapdragon laptop with 4 GB, so this is about a tenth of
a millisecond a picture. What it leaves behind is the larger part: each answer is an object in
the browser's own heap, 0.9 KB measured with 60,000 of them kept, so about 50 KB a picture.

Not measured: the page's memory with and without it. A bare page asking 40 times a frame was
cleared up at about 7 MB, so this alone does not explain a tab whose browser heap was seen at
233 MB.

## Two digits cost more than the rest of the panels (2026-12-24)

The live clock's hundredths changed with every picture of the map, on every page that is not
lean. A picture of the map alone changes nothing in the document; with two new digits in it the
browser styles, lays out, paints and commits the page once more. The box they stand in was
sealed long ago (`.live-fraction`), so the layout is small. The rest of the pass is not.

Measured on a Snapdragon laptop with 4 GB, in Edge, on the document of a watched game with the
site's own styles, no engine, and a canvas painted on every frame as the globe is. Means of
three runs each (one for ten a second):

| the hundredths change | page's thread, ms a second | page process, CPU ms a second |
| --- | --- | --- |
| never (the canvas alone) | 95 | 203 |
| every frame, 60 a second (before) | 328 | 487 |
| 20 a second (now) | 176 | 338 |
| 10 a second (a lean page, before and now) | 130 | 245 |

The graphics process stayed within its own drift (450 to 600). So the page posts them every
45 ms at the soonest, which is every third frame of sixty, and a new second still comes with its
own frame. On a display of 120 or 144 frames a second it is one frame in six or seven.

**Tried and left out:** a strip of 00 to 99, painted once and slid by the browser's compositor
with no work of the page's (152 ms a second). It is as cheap and shows every frame's digits, but
it has to be kept in step with the seconds, stopped with the clock and put back whenever the
plate is rebuilt, for digits nobody can read. The same strip moved by the page on every frame
saved the painting and not the pass (313).

**Found on the way, with the same recording:** the tooltips and labels, 220 of the 385
attributes a turn writes, cost nothing that could be measured. Nor does sealing the rows or cells
of the standings (`contain: strict`) save any layout.

Not measured: the whole site with and without this, and a computer that is not lean.

## The unknown's drawings and the engine (2026-12-25)

Moneyball, Edge of Tomorrow and Doctor Strange open on a world that was drawn ahead, while the 4 MB
engine that will play it is still on its way. The chart of that world has blank reaches, so its first
drawing asked for the 190 KB of sea monsters and tales that stand on them, and the two shared the line.
They are painted at a fifth of full strength, and on Moneyball the board covers the whole map.

First visits to the published pages through one line that every file shares, with the drawings let
through and with them refused, by turns, two visits each (`windows-11-arm` runner). The line is this
bench's own and sends without priorities; a server that honours them may have lost less.

| | engine there | Moneyball's first figure |
|---|---:|---:|
| Moneyball, phone, 1.6 Mbit/s | 28.2 -> 26.6 s | 29.9 -> 28.3 s |
| Edge of Tomorrow, phone, 1.6 Mbit/s | 28.7 -> 27.3 s | |
| Moneyball, laptop, 5 Mbit/s | 11.0 -> 10.5 s | 12.8 -> 11.6 s |

`hiddenMapMonstersReady` now asks when the engine has answered (`civvis-engine-ready`). A chart whose
engine is already there asks at once, as before, and so does a fast line, where the engine comes first.
The front page never asks: a world watched whole has no blank reaches.

Seen on the way and not changed here: these three pages move their map down once while they load (.25
to .53 in the browser's measure of movement). In Doctor Strange, and in Moneyball on a phone, it
happens under the opening card. In Moneyball on a laptop the card is gone too soon: an empty map and a
bare menu are seen for about a third of a second, then the menu moves down by 295 pixels and the board
comes. Edge of Tomorrow was not looked at.

## The engine in two parts (2026-12-25)

A first visit has its world drawn within a few seconds, and then that world stood still until the last
byte of a 4.1 MB engine was in. Of that engine a world's first hundred turns call seven tenths. So a
lane carries its engine a second time in two parts (`beta/engine_halves.mjs`): the world plays once the
first is in, and the second is fetched behind it. `civvis.wasm` is not changed, and neither is any game.

First visits to `/test` through one line that every file shares, with this page script and engine thread
in place of the published ones, the engine whole and in two parts by turns; the middle of three visits
each (Linux runner, Chrome, its processor held to a quarter for the phone and to half for the laptop):

| the world plays | whole | in two parts |
|---|---:|---:|
| laptop, 10 Mbit/s | 4.8 s | 3.7 s |
| phone, 5 Mbit/s | 8.7 s | 6.8 s |
| phone, 1.6 Mbit/s | 25.7 s | 19.4 s |
| Doctor Strange, phone, 5 Mbit/s | 8.4 s | 6.4 s |

Turn 20 comes sooner by about the same time (on the laptop 6.4 -> 5.3 s). None of the twelve
visits in two parts wanted the second before it was in. The first is 2,889 KB in brotli and the second
1,507 KB, together 6% more than the engine. The three visits after a first one were alike either way.

The site's other pages fetch the engine ahead for a visitor who goes on to the simulator. They went on
fetching it whole, which is no help to a visitor who goes on before it is in: the simulator asks for the
first part. They fetch the two parts now (`ENGINE_PREFETCH`, `beta/cache_bust.py`). From `/test/home/`
on a 5 Mbit/s phone, the real site over a line slowed in the kernel, the middle of three visits:

| the world plays, after the press | the engine whole | nothing ahead | the two parts |
|---|---:|---:|---:|
| pressed 2 s after the fetch began | 7.3 s | 7.0 s | 6.1 s |
| pressed 4 s after | 7.4 s | 7.2 s | 4.3 s |

Three things were weighed:

- What goes first. The functions of the openings' first ten turns alone were 2,372 KB, but a game to turn
  160 then took 2.7 to 4.5% more engine time. With one long game counted too (2,760 KB) it took the same
  time, within 0.5%: three seeds, three rounds, the same games answer for answer. The openings are now
  counted to turn 100, so that a slow line does not outlast them, which is the 2,889 KB above.
- Whom it is for. On eighteen worlds the first part was not made for, sixteen wanted something of the
  second before turn 11. So only a visit that opens on one of the baked worlds starts on it.
- What it costs to publish: 33 s of counting on a four-core runner, and packing the two parts.

### An empty function is not a short one (2026-12-31)

A game on the two parts had come to cost more than the same game on the engine whole, and a first visit
plays all of its game on the parts. The engine published that day (`10742df8c`), to turn 110 in Node,
instructions counted, seeds 7, 8 and 9; play is a process that plays the game three times less one that
plays it once, halved, and the rest is the browser's compiling and the start:

| against the engine whole | play | compiling and the start |
|---|---:|---:|
| the two parts, as published | +4.8, +4.4, +4.1% | +11.8, +12.5, +13.3% |
| what stands in for a function made 50 bytes long | +0.3, +0.3, 0.0% | +1.7, +1.6, +2.3% |

Chrome counts the functions of a module shorter than 50 bytes. At half of them or more it takes the
module for one whose compiler opened up no calls, and opens up ten times as much itself; at a quarter or
less it leaves that be (`BudgetScaleFactor` in V8's `src/wasm/inlining-tree.h`). In the engine they are
23.5%. What stands in for a function that is in the other part was 3 to 20 bytes, and there are 22,000 of
these in the first part: 66%. They are made up to 50 bytes with instructions that do nothing (`TINY`,
`beta/engine_halves.mjs`), which leaves 4.7% in the first part and 19% in the second. To turn 230 (seed 7)
a game with all its compiling was 6.0% over the engine whole and is 1.0%.

- It costs 15 KB more to download in the first part and 13 KB in the second (0.5% and 0.7%), in brotli.
- With Chrome's opening up of calls switched off (`--no-wasm-inlining`) the published parts were 1% over the
  engine whole, in place of 8%. Leaving out the hints about rare branches changed nothing.
- On a computer with processors to spare most of this is done beside the game. By the clock, four games
  here told nothing: the same engine differed by more from one time to the next.
- The count of 2026-12-25 above, "2.7 to 4.5% more engine time" with only ten turns' functions in the first
  part, may have been this and not the functions: a smaller first part has more empty ones. Cut to the
  openings' first 20 turns and the functions the long game calls 3,000 times, 2,824 KB in place of 3,250,
  the parts took what the published ones took, within 0.2% (before this change, three seeds).
- The engine itself has to stay under a quarter as well. It was 25.7% on 2026-12-26.

### Three parts, and the page's own order (2026-12-31)

The first part held what an opening calls in its first hundred turns, and a first visit waits for all of
it. It is now what the first thirty call, and what a long game calls 3,000 times or more. A second part
goes on to turn 100 and a third has the rest. Of the engine of `3f1bcea68`, in brotli:

| | first | second | third | together |
|---|---:|---:|---:|---:|
| two parts | 3,222 KB | 1,721 KB | | 4,944 KB |
| three parts | 2,869 KB | 431 KB | 1,756 KB | 5,057 KB |

The front page of that build served from this Mac over one line that every file shares, this branch's
page script, engine thread and parts against `main`'s by turns; Chrome, its processor held to a quarter
except where it says otherwise. Each number is the middle of the visits:

| the world plays | visits each | two parts | three parts |
|---|---:|---:|---:|
| 10 Mbit/s | 3 | 4.4 s | 4.0 s |
| 5 Mbit/s | 4 | 8.3 s | 7.4 s |
| 5 Mbit/s, processor at a seventh | 1 | 8.3 s | 7.6 s |
| 1.6 Mbit/s | 1 | 22.7 s | 20.7 s |
| 1.6 Mbit/s, processor at full speed | 1 | 23.5 s | 21.3 s |

- A world opens at up to fifty turns a second. On the slowest line it is at turn 30 before the second part
  is in, and waits there: 0.8 s with the processor at a quarter, 2.0 s at full speed. In that last visit
  it was level with the two parts from turn 40 on, and no longer ahead. At 5 and 10 Mbit/s no visit waited.
- That wait is a wait and no more. Before, a world that outran its part stopped the engine, and a new one
  played every turn again when the rest was in. That is still what happens to anything else that is asked
  too soon.
- A game costs what it did. Against the engine whole, to turn 110 and measured as above, play is 0.4, 0.3
  and 0.3% more and compiling and the start 2.4, 2.3 and 2.2%; to turn 230 (seed 7) all of it is 1.4%.
- The parts are 2.3% more to download together than the two were, all of it behind a world that is playing.

The count had asked for the whole world and the rules, where a page that draws its map from a file asks for
the map's marks and the next turn. That mattered once: in the build of `10742df8c` two of the eight openings
wanted a function of 25 bytes that the count had not seen, at turns 3 and 9, on every visit, and stood
still until the second part was in (2.7 s at 5 Mbit/s). With the engine's memory stirred at random 13 of
40 openings did, before turn 100. They were slow paths of the engine's allocator. The next build has none
of these (it opens up more calls), and two things now keep it so: the count asks what the page asks, in
its order, and a function under 50 bytes goes with the first part that calls it (`short`). Stirred again,
eight times for each of the eight worlds, none of 64 stopped on the first part before turn 30, and none of
64 on the first two before turn 100.

### The code that runs, and no more (2026-12-31)

A function that is called is not all run. Taken in the straight stretches that are run from end to end or
not at all (690,178 of them in the engine of `3f1bcea68`), the openings run 28% of its code in their first
thirty turns, and the functions they are in are over half. So the first part is cut inside functions now:
where something was not run stands the one instruction that stops the engine. In brotli:

| | first | second | third | fourth | together |
|---|---:|---:|---:|---:|---:|
| whole functions | 2,869 KB | 431 KB | 1,756 KB | | 5,057 KB |
| the code that runs | 2,078 KB | 1,130 KB | 386 KB | 1,680 KB | 5,275 KB |

Measured as above, on that build's front page over one shared line, by turns; Chrome at full speed except
in the last row. Each number is the middle of the visits, from the press to a world that moves:

| the world plays | visits each | whole functions | the code that runs |
|---|---:|---:|---:|
| 10 Mbit/s | 2 | 4.1 s | 3.3 s |
| 5 Mbit/s | 3 | 8.0 s | 6.1 s |
| 1.6 Mbit/s | 1 | 21.4 s | 16.8 s |
| 5 Mbit/s, processor at a seventh | 2 | 7.6 s | 5.9 s |

- **The second part is an engine, and the game goes over to it.** A function that had lacked something
  would else be reached through a table for the rest of the game, by everything that calls it. Those are
  the busiest: with functions swapped one by one a game to turn 181 was 15% more instructions than on the
  engine whole. The second part is an engine of its own, on the memory, table and variables of the first.
  Instructions in Node, whole games of two openings, against the engine whole:

  | | whole functions | the code that runs | the same, all in from the start |
  |---|---:|---:|---:|
  | to turn 30 | -0.8, -0.9% | -29.2, -28.7% | |
  | to the end (turns 181 and 194) | +1.4, +1.4% | +6.5, +5.7% | +2.1, +2.0% |

  Less to compile makes the start cheaper. Later the browser makes its best code a second time, for the
  part the game went over to, beside the game: the engine's own thread was 3 to 4% busier than on the
  engine whole, with either cut. Going over late costs more, since the first part has its best code by
  then: with a second change of engine at turn 100 the game was 13% more, with one at turn 10 3%.
  Memory is 65 to 71 MB more at the end, most of it that code.
- **The world keeps an even pace.** It opens at up to fifty turns a second, and the second part is larger
  than it was: at 5 Mbit/s the world was at turn 30 in 0.6 s and then stood still for 2 s. `worker.js` knows
  the pace of the line, and spreads the turns the world can still take over the time the next part needs
  (`heldFor`). So it is at turn 30 when it would have been, and moves until then. Past turn 50 it is behind
  what it was, by 1.5 s at turn 80 on 5 Mbit/s: there is more to download, and the turns are spread. A
  computer too slow to run ahead is not held at all.
- **What goes by the memory is all there.** Which code runs depends on the world, the same for every
  visitor, and on the memory, which is not. With only what had been run, 6 of 96 openings in memories
  stirred at random stopped before turn 30. All of them were the allocator (`src/pools.rs`): it is opened
  up in thousands of places, and what each does when a list is empty is run at one visitor's and not at
  the next. That code is known by the address it looks at, and is always kept, with every function that ran
  otherwise in one of three memories. It is 17 KB. Of 480 openings of two builds then none stopped on the
  first part before turn 30, none on the first two before turn 50, and none on three before turn 100.
- **Nothing is downloaded twice.** The later parts are sent as differences from the ones before, in the
  format of the engine's own (`beta/engine_delta.mjs`), lined up by the splitter, which knows where each
  piece is from. The generic tool's difference was 730 KB larger. Putting them together is 10 ms.
- **Pause and speed answer at once.** Until all the parts were in, a press on the clock (pause, speed, whose
  eyes) wanted code no opening runs: its answer is the whole world, which the page asks for at no other time.
  So every one of them stopped the engine and waited for the last part, up to 5 s on 5 Mbit/s, and so it was
  with whole functions. Each opening is now counted with the clock pressed all along, two turns of six
  through one civilization's eyes, and a function a press runs more of than the openings do is not cut. Of 160
  presses, five kinds in the eight openings at turns 4, 14, 22 and 29, none stopped on the first part. It is
  8 KB. What is behind the panels (`/pedia`, `/reasoning`, `/stat-sources` and the like) is in the second.
- Closed: a stretch left out for every 8 bytes rather than 12 (13 KB less in the first part, 15 KB more in
  all), and what a long game calls less often in the second part (12% larger, no quicker).

### A visit back after an update (2026-12-31)

A browser that holds the engine of the build before took the difference to this one, all of it, and then
played: 2.03 MB between two builds of the front page six hours apart, where the first part a stranger plays on
is 2.08 MB. A visit back waited as long as a first one.

- It now takes the difference from the engine it holds to the first part, and plays; then the one from those two
  to the rest, which is one engine on the memory of the first (`comesBack` in `beta/engine_halves.mjs`). The
  splitter knows which of the engine's bytes each part has, and `make` where those lie in the older engine, so the
  two are put together and nothing is searched for: 928 KB and 1,418 KB. Searched for they were 1,049 and 1,545.
- When the world plays, by a real page over one line that everything shares, the older engine in its cache and
  nothing else of the page (two visits each):

  | line, processor | before | now |
  |---|---|---|
  | 5 Mbit/s | 6.0 s | 3.6 s |
  | 10 Mbit/s | 3.3 s | 2.0 s |
  | 5 Mbit/s, 1/7 | 5.8 s | 3.6 s |
  | 50 Mbit/s, 1/7 | 2.1 s | 2.0 s |

  Turn 30 comes no later than before (6.6 s after the visit began for 6.7, at 5 Mbit/s): until the rest is in the
  turns are spread over the wait, as on a first visit.
- The cost: 16% more to download from one front page to the next (2.35 MB for 2.03), and 547 KB for 351 where the
  builds are one publish apart. The visit after the next finds the whole engine in the cache but no compiled code
  beside it, since what ran was another module.
- An engine of five days before is 3.9 MB away and gets no difference; its first part would be 1.68 MB for 2.08.

### Ten turns' code, and then thirty's (2026-12-31)

How much of the engine the openings run by a turn, in brotli: 1,611 KB by turn 5, 1,731 by turn 10, 1,977 by turn
20 and 2,087 by turn 30. That is some 18 KB a turn, 0.03 s of 5 Mbit/s, where a watched turn takes 0.08 s. So
the first part has ten turns' code, and a new second part brings what is wanted by turn 30 while those are
played. (With the first cut to ten turns and nothing between, the world stood at 0.4 s a turn until all of the
next was in.) There are five parts now:

| | first | second | third | fourth | fifth | together |
|---|---:|---:|---:|---:|---:|---:|
| four parts | 2,087 KB | | 1,181 KB | 323 KB | 1,679 KB | 5,269 KB |
| five parts | 1,736 KB | 442 KB | 1,203 KB | 323 KB | 1,680 KB | 5,384 KB |

When the world plays, and turn 30, by a real page over one line that everything shares (two visits each):

| line, processor | plays | turn 10 | turn 30 |
|---|---|---|---|
| 5 Mbit/s | 6.1 -> 5.3 s | 6.9 -> 6.2 s | 8.6 -> 8.9 s |
| 10 Mbit/s | 3.3 -> 2.9 s | 3.7 -> 3.3 s | 4.5 -> 4.7 s |
| 5 Mbit/s, 1/7 | 6.0 -> 5.2 s | 6.8 -> 6.0 s | 8.7 -> 8.4 s |
| 100 Mbit/s | 0.8 -> 0.7 s | 1.1 -> 0.9 s | 1.5 -> 1.6 s |
| 5 Mbit/s, an older engine held | 3.6 -> 3.1 s | 4.4 -> 4.1 s | 6.6 -> 7.0 s |
| 10 Mbit/s, an older engine held | 2.0 -> 1.7 s | 2.4 -> 2.2 s | 3.5 -> 3.8 s |

- A part that has been over is compiled for little: with the second put in the game takes 4% more instructions to
  turn 30 on a fast line, and 11% more where it plays long on it. So the second is only put in if the third is not
  expected within 0.3 s (`SOON` in `beta/worker.js`), and never when all of them are in the browser's cache.
- What stands in for a function that is not there is copied too, where the part before has the same around it: the
  second part is 442 KB for 521.
- 384 openings in memories of another disorder, 96 on each number of parts: none stopped. Of the buttons a visitor
  may press at turns 2 to 9 those that stop are the six that open a list or a page of numbers, as before. With a
  press counted by the first ten turns only, another civilization's eyes stopped one world of eight at turn 8, so
  what a press runs by turn 30 is in both (5 KB).

### A visit back after days (2026-12-31)

The front page has a new engine every six hours and carried differences from two or three: with its gaps, by which
the next build wrote the old engine back out, one from the front page before was 3.7 MB of the 8 there are. So a
visitor who came back after more than half a day waited as long as a stranger.

- The difference from an older engine to the first part grows slowly with its age. The first part is 1,723 KB in
  brotli; from the engines of that day's main branch it was

  | the engine held is from | to the first part | all of this engine |
  |---|---:|---:|
  | 17 hours before | 890 KB | 2,553 KB |
  | 24 hours | 901 KB | 2,591 KB |
  | 48 hours | 1,046 KB | 3,049 KB |
  | 72 hours | 1,095 KB | 3,265 KB |

  So an engine past the budget now has the difference to the first part alone, and the visit goes on with the second
  to the fifth part as a first visit does. That is one file in place of four, and as soon under way.
- The older engines lie in the lane themselves in place of the gaps, twelve of the front page's and four of the test
  lane's. They are 6 MB each and no page asks for them. A file that is the same as before is not uploaded again, and
  the gaps were new with every build.
- When the world plays, by a real page over one line that everything shares, the older engine in its cache and nothing
  else of the page (two visits each, three on the last line):

  | line, processor | engine held | before | now |
  |---|---|---|---|
  | 5 Mbit/s | 48 hours old | 5.3 s | 3.8 s |
  | 10 Mbit/s | 72 hours old | 2.8 s | 2.2 s |
  | 5 Mbit/s, 1/7 | 48 hours old | 5.2 s | 3.8 s |
  | 100 Mbit/s | 48 hours old | 0.70 s | 0.64 s |
  | 100 Mbit/s, 1/7 | 48 hours old | 2.0 s | 2.0 s |

- Afterwards the browser has every part but the first, so that one is fetched for the next visit, 1.7 MB, where after
  a whole difference it is the whole engine, 4.6 MB.

### A world made while its engine comes (2026-12-31)

The first part was in at 506 ms on a 100 Mbit/s line and the world moved at 694. In between the engine made the world
(84 ms) and played its first turn (75), about half of it the browser compiling each function as it was first called.
On a slow computer that is half a second, and all the while the line had been busy the engine's thread had not.

- What makes a world is 815 KB of the 1,723 (0.46 MB of that is the engine's data and
  what stands where a function is not). With the first turn it is 1,332 KB, with two 1,413, with nine 1,604.
- So the first part is in three stages, each an engine on the memory of the one before, sent as the difference from it
  and laid end to end in one file (`staged` in `beta/engine_halves.mjs`, `stagesOf` in `worker.js`): to where a world
  is made, to turn 3, and to turn 10 as before. In brotli they are in at 815, 1,440 and 1,765 KB. As three files they
  were 75 KB more.
- A stage is copied from the one before it and no longer from the first that had it, which took 110 KB off the parts:
  all five are 5,336 KB, where they were 5,331.
- When a world plays, by a real page over one line that everything shares, nothing held (medians of three to seven),
  and when it was at turn 10:

  | line, processor | turn 2, before | now | turn 10, before | now |
  |---|---:|---:|---:|---:|
  | 5 Mbit/s | 5,301 ms | 4,594 ms | 6,140 ms | 6,168 ms |
  | 10 Mbit/s | 2,876 ms | 2,458 ms | 3,243 ms | 3,236 ms |
  | 25 Mbit/s | 1,401 ms | 1,190 ms | 1,667 ms | 1,475 ms |
  | 50 Mbit/s | 930 ms | 851 ms | 1,176 ms | 1,239 ms |
  | 100 Mbit/s | 716 ms | 635 ms | 921 ms | 850 ms |
  | 10 Mbit/s, the page at 1/7 | 2,914 ms | 2,499 ms | 3,801 ms | 3,298 ms |
  | 100 Mbit/s, the page at 1/7 | 2,280 ms | 2,228 ms | 3,295 ms | 3,238 ms |
  | 10 Mbit/s, the whole browser in macOS's background class | 3,789 ms | 3,001 ms | 5,483 ms | 4,991 ms |

  With an engine of 48 hours before in the cache it is 3,280 ms for 3,850 at 5 Mbit/s and 581 for 653 at 100.
- `--cpu` of the page's DevTools slows the page and not the engine's thread. The last line slows both.
- The page is told that the first part is in when a world has a turn to go on to, not when the engine first answers:
  the note stays and the clock stands until then.
- On the first two stages only what an opening's page asks by itself is asked (`OPENS`). A press in that half second
  waits for the third, as it did for the whole of the part. In memories stirred at random none of 288 worlds stopped on
  any of the six parts before the turn it is for.
- The pace of the line is counted without the time the thread was at work, or a fast line looked slow and turns 10 to 50
  were held up to 0.3 s. A stage is passed over where the next is due within 80 ms (`NOW`).
- Closed: telling Chrome which functions to compile ahead (`metadata.code.compilation_priority`). In Chrome 159 it is
  behind a flag and the section did nothing; compiled ahead, the wait from the last byte to the first move was half.
- Closed: a fourth stage to turn 4 (30 KB more by turn 10, and one more engine to compile for).

### A visit back opens on a world made ahead (2026-12-31)

A browser that held the engine showed its world later than one that had never been here: 512 ms against 360. A first
visit draws a world of the bank while its engine starts. A visit back is owed a new world, so it waited for the engine
to start, to make that world and to write it out, 3.5 MB of answers, and then read them.

- Now each visit makes the next one's world. Eight seconds after its own plays, a second engine on a thread of its own
  is asked for the opening of a new seed as the page asks for its own, and the answers go into Cache Storage. The next
  visit draws them at once, and its engine makes the same world and plays it on. That one makes another.
- The second engine is handed the first one's compiled code (`fork: "leave"` with `code`, `fork: "fresh"` with
  `module`, `beta/worker.js`), so nothing is downloaded or compiled again. It is at work for 0.15 to 0.25 s, on a
  slowed computer up to 0.7, and is then let go. No frame of the page took more than 50 ms meanwhile. In the background
  class the longest frame was as long as before, and the frames of those four seconds came 0.2 s later in all.
- The second to the fourth visit of one browser, in ms from the navigation, medians of six to nine:

  | | world drawn, before | now | turn 2, before | now | turn 10, before | now |
  |---|---:|---:|---:|---:|---:|---:|
  | as it is | 530 | 254 | 621 | 577 | 829 | 761 |
  | the page at 1/4 | 1,109 | 967 | 1,239 | 1,142 | 1,806 | 1,702 |
  | the page at 1/7 | 1,799 | 1,785 | 2,071 | 2,047 | 3,072 | 2,998 |
  | the whole browser in macOS's background class | 1,806 | 767 | 2,075 | 1,611 | 5,699 | 5,113 |

- At 1/7 it is the page's own scripts that are waited for, and the engine, which that setting does not slow, has
  answered before them. A world made ahead is drawn all the same (`ahead` in `askOpening`): its file is on this
  computer, and the engine's answer would be as much to read and has still to be written.
- The world drawn is the engine's own. On eight visits with `?opening=check` the engine's whole answer was the same as
  the one kept, every time.
- It is good for one engine and one set of settings. After a new build a visit has a world of the bank as before, and
  after a change of pace one visit waits for its engine.
- On the site it did nothing until the evening of that day. The note holds the settings, and the site's own pace is one of
  them, but `beta/shim.js` runs before the page has said that it is the site's (`CIVVIS_PUBLISHED_SITE`, `web/index.html`).
  So the note never fitted at the start of a visit and always did later. It now holds only what the visitor chose
  (`openingSettings(false)`). `beta/shim_test.py` had the flag set before the shim and passed; it sets it after, as the
  page does, and its banks name the engine pace the site's do.

### What is counted has to be what is asked (2026-12-31)

From 12:05 PT the page asks with every turn for where the units go in the next (`&paths=1`, #13451), and the engine
plays that turn on a copy of the world. The parts were counted without it. So on `/test` a first visit's first turn
wanted code the first part had not got: the engine stopped, waited for all five parts and began again. No check saw it,
for each of them asks as the count does, and it was found by timing the live page against civvis.ai (turn 2 at 1,427 ms
for 877).

- The openings are counted with the request (`aheadOf`, `beta/engine_halves.mjs`), which puts 21 KB more in the first
  part. A page of an older revision is counted as it asks.
- The marks of a map drawn from its file are asked for without it (`withoutPaths`, `beta/shim.js`). That saves the engine
  nothing: it answers with the marks before it comes to the paths (`src/wasm.rs`).
- `OPENS` lets the request through on the first stages. A visitor who has two to five turns shown is that much further
  on in each part (`heldFor`).
- `beta/engine_halves_test.mjs` makes the page's requests by the page's own code (`paintedQuery`) and holds the count
  and `OPENS` against them.
- When a first visit's world is at turn 2, medians of three over one line that everything shares:

  | line | civvis.ai (`b8e54ff98`) | `/test` (`dd5aa8b62`) | with this |
  |---|---:|---:|---:|
  | 10 Mbit/s | 3,140 ms | not in 7 s | 2,446 ms |
  | 100 Mbit/s | 706 ms | 1,425 ms | 669 ms |

### The turn shown ahead is the turn played (2026-12-31)

To show where the units go next, the engine played the next turn on a copy of the world. Then it played that turn again on
the table, so each turn cost two. The first turns hid it, for there the drawing is what takes the time. On a computer
slowed four times, turn 50 came at 24.6 s for 22.2 without the paths (two rounds).

- It is the same game by the same agents, so the copy's turn now goes on the table (`Session::take_turn_ahead`,
  `src/server/watched.rs`): the world, the agents, where the units walked and what the agents thought.
- The copy is the one that plays on and the table gets the copy of it, so what the engine has worked out for the world
  is still there for the next turn.
- The engine's time a turn in ms, three of the front page's worlds, one build (made without the compile record a publish
  has, so slower than the site's):

  | turns | no paths | one turn ahead | two, still played twice |
  |---|---:|---:|---:|
  | 11-30 | 19.4 | 19.0 | 30.3 |
  | 31-60 | 32.5 | 35.8 | 62.3 |
  | 61-100 | 64.9 | 71.2 | 122.5 |
  | 101-150 | 120.7 | 122.9 | 231.8 |

- All 447 answers and the agents' thoughts were the same as without the paths. It costs 3 to 7 MB.
- It is done at Lightning, where a frame is a turn, and for one turn ahead, which is what a page asks unless the visitor
  chose another number. Two to five turns still cost a second turn each time; a copy kept for each would end that too.
- What changes a watched world from outside has to let go of the copy (`Session::trail_parts`), as it always had to for
  going back a turn. It now matters for going on as well: a change that forgets it would be undone at the next turn.

### A visit back takes up compiled code again (2026-12-31)

Chrome keeps the code it compiled for a module only beside a response of its own cache ("A patched engine keeps its
compiled code" above). An engine in parts is put together here, so since the parts came a browser that held them compiled
the engine again at every page it opened, and played its first turns on code not yet optimised.

- When all the parts are in the cache the worker joins them to the whole engine, holds that against the SHA-256 in its
  address and runs it (`joined`, `beta/worker.js`). Once the page is idle the whole file is fetched, as after an update
  (`keepWholeEngine`), and the code goes with it. From the third page on it is there. Only in Chromium: no other browser
  would gain by it (`keepCode`).
- A first visit fetches nothing more (since 2027-01-01 it may: "A first visit leaves the engine's code to the next page"). The second fetches the engine once, 4.6 MB, unless the line is slow or asks to save
  data. That costs it some processor time, about 3 s in the background class.
- The same browser at the same build, in ms from the navigation, medians of three, before and after:

  | | world plays (turn 2) | turn 20 | turn 50 | processor time |
  |---|---:|---:|---:|---:|
  | second visit | 556 → 562 | 1,146 → 1,128 | 2,628 → 2,578 | 21.1 → 21.2 s |
  | third | 623 → 473 | 1,228 → 925 | 2,761 → 2,108 | 20.3 → 18.0 s |
  | fourth | 599 → 431 | 1,183 → 888 | 2,589 → 1,915 | 20.5 → 18.1 s |

- With the whole browser in the background class and its page slowed four times the turns came no sooner, for there the
  drawing is what takes the time (two rounds, and noisy). The third and fourth visits took 10.3 s of processor time for
  12.4.
- Tool: `visits/backs.sh` of the rig, two folders in turn.

### A first visit's engine is compiled on a thread of its own (2026-12-31)

Chrome compiles a WASM function when it is first called, on the thread that calls it. A world's first turn calls 4,608
functions for the first time, and some 90 of its 130 ms are that. Where the game goes over from one part of the engine to
the next it all comes again, for that is another module. So one turn of every first visit, about the tenth, took five times
as long as the one before it: 0.13 s on a fast computer, 0.4 to 0.6 s on one four times slower.

- The code belongs to the module, whichever thread made it. The parts are now downloaded and compiled by a thread of their
  own, and one more calls every function the turns want, once, on an empty memory that cannot grow. Nearly every call ends
  at its first read or write, and the code stays (`poke` and `pokable`, `beta/worker.js`, "code made aside").
- Which functions: those the first part's first stage had not, or had less of, 6,686 of them. They are 90% of the code the
  first turn wants, by size, and 96% of what the changeover does. Calling them takes 0.15 s for one part and 0.23 s for the
  whole engine.
- A part that is in is put to work when its code is made, and at once if the world can go no further without it.
- On a fast line the third part is asked for together with the second, where the second would be passed over.
- Only in Chromium, for the others compile beforehand, and only on a computer that runs more than two threads.
- First visits in swapped pairs, before and after, 100 Mbit/s, medians in ms from the navigation. In brackets the middle of
  the differences and in how many pairs it was sooner:

  | | full speed, 10 pairs | four times slower, 9 pairs |
  |---|---:|---:|
  | turn 2 | 605 → 602 (−3, 5) | 1,437 → 1,348 (−112, 6) |
  | turn 10 | 848 → 842 (−8, 5) | 3,039 → 2,270 (−610, 9) |
  | turn 20 | 1,402 → 1,296 (−121, 9) | 4,769 → 4,291 (−326, 8) |
  | turn 30 | 1,826 → 1,684 (−146, 8) | 6,579 → 6,387 (−321, 7) |
  | turn 50 | 2,900 → 2,684 (−193, 7) | 11,390 → 11,647 (+318, 3) |
  | processor time | +0.6 s of 13.8 | +0.7 s of 12.2 |

- Those were on the engine of `dd5aa8b62`, which played every turn twice ("The turn shown ahead is the turn played"). On
  that of `8197b16cd` the turns are 1.7 times as fast, and four times slower the gain is larger and lasts: turn 10 comes
  0.73 s sooner (10 of 10 pairs), turn 20 and 30 0.53 s (10 and 9), turn 50 0.47 s (9). At full speed, on one world, turns
  20 to 60 come 0.08 to 0.14 s sooner (8 to 11 of 14).
- The page's process on that engine, six visits each: 879 → 832 MB at the peak of the first four seconds, 954 → 986 MB
  after ten. The threads are gone by the third second.
- At 10 Mbit/s it is the line that the turns wait for, and nothing is gained: on one world turn 20 came 0.07 s later
  (seven pairs).
- What was tried and left: two threads that call the functions instead of one (no sooner), and playing the same game ahead
  on another thread to have its code (on a fast line there is no time for it before the tenth turn).
- Each number a function is called with is the first address after that memory. With −1 one function took it for a count and
  went round for 5 s.
- Tools of the rig: `visits/pairs.py`, and `slow/duty`, which stops and starts a whole browser many times a second
  (`SLOW="2.5 4000"` is about four times slower, page and engine alike). macOS's background class is no slow computer: an
  empty page gets 10 pictures a second there.

## The edge kept the larger copy (2026-12-25)

Every script of the site, and every world a first visit is drawn from, lies in the deployment a second
time in brotli at its slowest setting, for browsers that read it. Cloudflare keeps one answer to an
address at each of its places and sends that to whoever asks next. So where the first to ask was
something that reads no brotli (a crawler, a script of ours) every browser after it was sent the larger
file, until the edge let go of it:

| asked for by a browser | as it should be | after one request without brotli |
|---|---:|---:|
| `app.js` | 247 KB | 307 KB (the edge packs it itself) |
| `shim.js` | 15.4 KB | 17.4 KB |
| a first visit's world | 185 KB | 272 KB (the gzip file as it lies) |

At one of its places (MSP) that evening 6 of the 21 files `/test` opens with were kept so, one of the
eight worlds among them, and none of the front page's. The Worker now says of a file that has a brotli
copy and is sent without it that it is its asker's alone to keep (`private`, `beta/_worker.js`). Kept
the other way round there is no loss: from a brotli copy the edge makes what such a request can read.

A measurement can do this too. Ask the live site for a file as a browser does (`Accept-Encoding: br`
among the rest), or with a query of its own.

## A first visit's world in two fifths fewer bytes (2026-12-25)

The file a first visit is drawn from was 185 KB in brotli. Two things in it need not be sent:

- The globe's grid, 55 KB: the corners of each cell by number, and where every corner lies. All of it
  follows from how often the globe is divided and which corners the cells share, and that is 3.5 KB.
  `globeGrid` in `beta/shim.js` works out the rest, to the last digit of the engine's; the bake
  (`withSeams`, `beta/bake_openings.mjs`) runs that very function on every world and leaves a grid
  whole unless every number comes out the same.
- The gene program, 21 KB, which one closed panel shows. The page waited for it before its first
  picture (`boot`, `web/assets/app.js`). It is the engine's to say now, and nothing waits for it.

The file is 111 KB. First visits to `/test` through one line that every file shares, its published
scripts with and without this change by turns (Linux runner, Chrome, the processor held to a quarter,
and for the 10 Mbit/s laptop to half):

| middle of four visits | | world's file in | world drawn | world plays |
|---|---|---:|---:|---:|
| phone, 1.6 Mbit/s | before | 4.16 s | 5.71 s | 18.84 s |
| | after | 3.05 s | 5.32 s | 18.44 s |
| phone, 5 Mbit/s | before | 1.45 s | 2.66 s | 6.55 s |
| | after | 1.12 s | 2.59 s | 6.42 s |
| laptop, 10 Mbit/s | before | 0.77 s | 1.40 s | 3.60 s |
| | after | 0.60 s | 1.34 s | 3.53 s |
| slow laptop, 60 Mbit/s | before | 0.59 s | 1.98 s | 2.00 s |
| | after | 0.49 s | 2.00 s | 2.04 s |

Working the grid out takes 7 to 20 ms of the page's thread there. On a line fast enough that the bytes
cost nothing, the last two rows, the two are the same within what visits differ by. The world is in a
third of a second sooner on a 5 Mbit/s phone and drawn only 70 ms sooner: from there on it is the
processor that is waited for, not the line.

## Stage 3 minimap look-map offload and strict `specFrame` worker-bake lifecycle (2026-12-26)

Builds on `#9339`, `#9364`, and `#9472` inside the single existing `web/assets/ground_bake_worker.js`
isolate (no second worker, no change to `web/assets/app.js`).

**What changed:**
- **Strict `specFrame` commit & `ImageBitmap` lifecycle (`web/assets/app_setup.js`):** Worker replies
  never schedule a competing `requestAnimationFrame`; they re-enter `specFrame`'s existing two/three-picture
  pacing via `specPending`. `workerGroundBakeCancelPending()` now also closes and drops any already-ready
  `ImageBitmap`s in `wb.ready`, `workerGroundBakeOnMessage()` drops any superseded ready bitmaps and
  refuses to clobber a newer `specPending` (closing arriving bitmaps immediately), and
  `workerGroundBakeFail()` preserves any newer `specPending` while resuming main-thread minimap slicing.
- **Stage 3 world-static minimap direction table in the existing ground worker (`buildPlanetMiniLookMap`
  in `ground_bake_shared.js`, `buildMiniLook` in `ground_bake_worker.js`):** Unlike per-frame minimap
  pixel fill (which `#9669` tested and rejected because camera rotation staled in-flight replies), the
  512 × 512 octahedral direction map (`PLANET_MINI_INDEX.look`) depends only on static world topology
  already resident in the worker after `initWorld`. When the worker is active and `PLANET_MINI_INDEX.look`
  is not yet built (typical on slow/throttled pages where idle slicing takes 0.5–2 s), the worker builds
  the exact `Uint16Array(262144)` off-thread right after the first ground-patch turn, transfers its
  `ArrayBuffer` zero-copy back to the main thread (`miniLookReady`), and pauses main-thread idle slices
  while in flight (falling back automatically to `planetMiniLookSoon` if disabled, stale, or failed).

**Headless Chrome A/B (`?game=132624161&fx=lean`, 1366 × 768, macOS Metal WebGL2, 2 alternating pairs per
arm, 8 s measurement window after warmup to turn 4–6; CPU throttling applied from page load):**

| 1× full speed (mean of 2 alternating pairs) | `?worker-bake=0` | `?worker-bake=1` | delta |
|---|---:|---:|---:|
| `TaskDuration` (8 s window) | 2,004.2 ms (14.6 ms/turn) | 1,949.6 ms (13.95 ms/turn) | -2.7% (-4.5%/turn) |
| `ScriptDuration` (8 s window) | 1,395.6 ms | 1,255.8 ms | -10.0% |
| Main-thread ground `lineMs` | 199.7 ms | 19.4 ms | -90.3% |
| Frames `>50 ms` / `>33 ms` | 0.5 / 1.0 | 0.0 / 0.0 | 0 regressions (max 16.8 ms) |
| FPS / turns per s | 59.0 / 17.2 | 59.9 / 17.5 | +0.9 fps / +0.3 t/s |

| 4× CPU throttled (mean of 2 alternating pairs) | `?worker-bake=0` | `?worker-bake=1` | delta |
|---|---:|---:|---:|
| `TaskDuration` (8 s window) | 7,353.7 ms (61.0 ms/turn) | 7,191.2 ms (60.5 ms/turn) | -2.2% (-0.8%/turn) |
| `ScriptDuration` (8 s window) | 5,026.1 ms | 4,563.2 ms | -9.2% |
| Main-thread ground `lineMs` | 714.7 ms | 62.8 ms | -91.2% |
| Frames `>50 ms` / `>33 ms` | 0.0 / 13.5 | 0.0 / 8.5 | 0 `>50 ms` frames; -37% `>33 ms` |
| FPS / turns per s | 54.1 / 15.1 | 56.8 / 14.9 | +2.7 fps |
| `PLANET_MINI_INDEX.look` ready from load | 1,895.6 ms | 1,710.7 ms | -9.8% (-185 ms; worker 1/1 both pairs) |

- **Parity & worker count:** Live `gl.readPixels` 64 × 64 center-crop hash matched (`1ec31dc5`, 4,096
  non-zero bytes) across all 8 runs; Stage 3 `PLANET_MINI_INDEX.look` matched main-thread
  `planetMiniLookMap` bit-for-bit (`0 / 262,144` diffs); CDP `Target.setAutoAttach` confirmed exactly
  `1` `ground_bake_worker.js` isolate; `0` stale drops, `0` fallbacks, `0` page errors.
- **Note:** At 1× on this fast host, `planetMiniLookSoon` finished on idle frames before Turn 2 arrived
  (`miniLookDispatched: 0`); under 4× throttling from page load, Stage 3 offloaded the table on both pairs
  (`miniLookCompleted: 1`), and as in `#9364`/`#9472` Chromium's CPU throttle does not slow the worker
  thread itself. `beta/worker_bake_test.py` tests both `specFrame` alignment / bitmap disposal and Stage 3
  minimap bit-for-bit parity and fallback.

## 2026-12-25 — The standings keep each player's row

On 29 of 40 turns in game 7 a player changed rank, and on 32 of 40 in game
8. A move used to rewrite a row with another player's colours, actions, names
and figures. `alignPlayerHudRows` moves the cards still needed and compares
each with its own previous markup. Cards whose rank stayed put stay in place.
The table uses the old comparison by position when it has focus, when a city
list is open, when only some seats are drawn, or when the seats differ.

The other frequent change is a label. `hudAttributes` now reads from the end
of the last attribute. Anything it cannot read leaves the panel to the HTML
parser before writing anything. On 750 changes of panel markup recorded from
game 7 the two comparisons agreed on every write and fallback. Two separate
Node runs in opposite orders, 13 passes per process including warmup and
checking, counted 18.45 and 18.01 billion instructions before, 14.98 and
15.17 after. This measures the text comparison alone, with no card moves.

Both changes together, on the six-player standings in Chrome with lean
effects. Replay consecutive updates in one page, reading the masthead width
after each patch to include layout. Each pair plays the same turns in both
orders. A separate pass compared the labels, text, order, colours and the
positions and sizes of the cards and figures after each turn.

| page CPU | game | updates per pass | passes each | mean before | mean after |
| --- | ---: | ---: | ---: | ---: | ---: |
| quarter speed | 7 | 40 | 4 | 6.07 ms | 4.68 ms |
| quarter speed | 8 | 40 | 4 | 7.35 ms | 6.28 ms |
| full speed | 7 | 49 | 6 | 1.14 ms | 0.90 ms |

These are times for updating and laying out the masthead. The engine runs
on a separate thread.

## The rivals' turn is ready when the person ends theirs (2026-12-30)

In a played game every rival moves when the person presses Next turn, and the
person waited for all of them while the engine had stood idle until then. The
page now plays that turn ahead. Once nothing is left to order, the engine is
forked (`beta/worker.js`, "forks": a copy of its memory on another thread) and
the fork ends the turn. If the person then ends it with the very request the
fork was given, and has ordered nothing since, the fork's answer is the turn and
the fork is the page's engine from there on. Otherwise the fork is dropped and
the engine, which has not moved, plays the turn as before
(`beta/shim.js`, "the next turn, played ahead").

It reaches a seat played by hand in the Single player view (the AI Debugger with
that switch on, and Edge of Tomorrow), and the Debugger view's Next turn, where
the seat's Civ AI plays as well: there a turn is played ahead once the person has
stepped one. A phone and a computer of 2 GB do without, and until 2027-01-02 so
did one that reports 4 GB or has two cores ("On a computer of 4 GB" and "On two
cores", below).

From pressing the button to the new turn drawn, in headless Chrome on a busy M5
Max, the production engine of `bc1c9f9e19` under this page, a player who settles
every question and then thinks for half a second or more:

| turns | played ahead | `?turnahead=0`, two runs |
|---|---:|---:|
| 9 to 18, seed 21 | 41 ms | 57, 57 ms |
| 91 to 97, seed 7 | 58 ms | 133, 138 ms |
| 21 to 28, seed 21, Debugger view | 31 ms | 61, 49 ms |
| 101 to 107, seed 7, Debugger view | 38 ms | 189, 172 ms |

What is left is the page's own drawing. Asked of the shim alone, with nothing
drawn, the wait at turns 96 to 107 fell from 87 ms to 1 ms.

The turn is the same turn. On three seeds, 31 turns ended on the engine and on a
copy of it gave the same answer and the same saved game, byte for byte. In the
runs above the saved games of the arm that played ahead and of one that did not
are equal in every field. The two runs without it differ from each other only in
what the agent that opened the game for the test remembers of the person's own
seat. Copying the memory kept the engine from other requests for 8 ms at turn
40 and 27 ms at turn 125.
`beta/turn_ahead_test.py` holds the page's half, over a toy engine.

### On a computer of 4 GB (2027-01-02)

It needs this most and did without: at turn 125 the engine held 309 MB, and a
fork is that much again until the turn is over. Since the turns kept of a played
game share their ground ("What a mark holds", `docs/SIM_DEBUGGER.md`) the engine
holds 223 MB at turn 120. Such a computer plays the turn ahead now while the
engine and its fork together stay within the 384 MB the page lets one engine
keep there (`TURN_AHEAD_ROOM`), about a hundred turns of a six-seat game.

From ending the turn to the new one drawn, on a computer as fast as an old
laptop (four slow cores, 4 GB reported), ms, six turns a run:

| turns | the engine plays it then | played ahead | ready after the last order |
|---|---:|---:|---:|
| 20 to 26 | 431, 290 | 189, 153 | 410, 340 |
| 80 to 86 | 430, 513 | 190, 220 | 642, 869 |

Orders took as long with it as without: a unit's move 69 to 112 ms.

**A fork weighed twice what it should.** The engine's memory is copied, sent to
the fork's thread and written into the fork's own. The copy was then left to be
collected, and a thread that waits on a person collects nothing: it lay there as
long as the fork lived, and the fork is the page's engine from then on. It is
given back at once now (`adopt` in `beta/worker.js`, `ArrayBuffer.transfer(0)`,
in browsers from 2024 on). The page's process in a played game with an engine of
181 MB at turn 92:

| MB | as it was | now | nothing played ahead |
|---|---:|---:|---:|
| the turn taken, one engine left | 851 | 677 | 646 |
| the next turn ready beside it | 1,019 | 843 | |

### On two cores (2027-01-02)

While the next turn is played ahead, one core plays it and the other is the
page's, so two are enough. Such computers did without, and wait longest.

Two slow cores of an old laptop, 8 GB reported, 14 turns from turn 50 a game. In
a game either every turn was played ahead or none was, and every turn waited
three seconds before it was ended, so that both had the same rest. Means of a
game, ms:

| | played ahead, each game | not, each game |
|---|---:|---:|
| from ending the turn to the new one drawn | 190, 227, 214 | 443, 656, 451 |
| a unit's move | 84, 105, 100 | 87, 132, 91 |

One game differs from the next by more than the two kinds do in a unit's move: no
cost of it shows there. Games in which the turns without it had waited four
seconds and those with it under one had said that moves took a fifth longer. That
was the rest, which a computer that slows down as it warms has use for.

**A map that is dragged comes first.** The turn and the drag want the same two
cores. With fewer than four, the turn is not begun while a hand is on the map, or
for 150 ms after (`handOnMap` in `web/assets/app.js`, `TURN_AHEAD_GIVES_WAY` in
`beta/shim.js`). Pictures in 0.7 s of dragging, means of four drags:

| the turn gets ready | the turn waits, two runs | it does not |
|---|---:|---:|
| no turn to play | 29, 29 | 34 |
| during the drag | 30, 32 | 24 |
| just before the drag | 28, 24 | 30 |

A drag begun in the half second in which the turn is already being played still
gets fewer pictures, about a seventh fewer over four runs. Without it the same work
falls into the wait for the turn.

## A new world's globe is laid out in less time (2026-12-31)

Before its first turn can be played a world has to be made. In Node, on the engine of
`c52db6313`, what a page asks for a new world takes 264 ms in a fresh engine and 95 once
its code is warm. The globe itself was 17.5 of the one and 8.6 of the other: which tile
touches which, and for every tile a list of all within six steps. Each of its 3,242 tiles
was searched from, though the globe looks the same from 60 sides.

Now 56 tiles are searched from, and the turns that take the globe onto itself
(`crates/civvis-foundation/src/sphere/turns.rs`) carry what was found to the others. All
60 turns are made of two that are walked over the globe, not of 13.

The crate by itself, the site's globe, middle of three:

| | before | after |
|---|---|---|
| a fresh engine, Node | 17.7 ms | 12.3 ms |
| warm code, Node | 9.1 ms | 7.2 ms |
| compiled for the computer itself | 5.1 ms | 3.0 ms |
| the same, 57,762 tiles | 84.7 ms | 65.4 ms |

Every tile's place, outline, neighbours and surroundings, and a sample of the distances,
were the same bit for bit in both, for the round globe and the four-cornered one at 1 to
34, 41, 60 and 76 steps an edge. What is left is mostly writing the lists down, 412,000
entries three times over.

## Safari, measured again (2026-12-31)

A note of 2026-12-12 had Safari's engine play three times slower than Chrome's. It no
longer does. The same opening of the same engine, in macOS 26.6's own `jsc` and in Node
24, two runs each, with the same checksum of the answers:

| | world made | turn 50 | turn 100 |
|---|---|---|---|
| Node | 112 ms | 1.5 s | 4.4 s |
| Safari's `jsc` | 140 ms | 1.5-1.7 s | 3.9-4.1 s |

In a `WKWebView` of 1366x768 at two pixels to a point, `/test` had turn 2 on the page 0.93
s after it was opened on a first visit, turn 10 after 1.3 and turn 50 after 3.0. Visits
after that had turn 2 after 0.80 to 0.93 s, where Chrome, which keeps the code it
compiled, needs about 0.4. Part of it is a new world made by code that runs for the first
time. The rest was waiting, see the next section.

## In Safari the page hands the engine its files (2026-12-31)

Safari passes what a worker fetches through the page's own thread. On a visit back that
thread is drawing the stored world just when the engine's thread reads the engine out of
the cache. So each `fetch` stood still, and then each answer: the engine could run 575 ms
after the page was opened.

- The page now reads those files itself before it has anything to draw, and hands them
  over (`ENGINE_FILES` in `beta/shim.js`, `handed` in `beta/worker.js`): the parts, the
  whole engine, or the older one an update is made from. The engine can run at 180 ms. A
  file the page cannot read the engine's thread asks for as before.
- It runs as one module, joined of its parts, as in Chrome.
- **After an update each visit made the new engine of the old one again.** The new one is
  fetched for the next visit once the page is idle, by `<link rel=prefetch>`. Safari does
  not know that, and says nothing. There the page fetches it itself now, 4.7 MB at low
  priority. Safari does not tell a page that the line asks to save data.

Medians in a `WKWebView` of 1366x768, one browser profile for each series, ms from the
opening of the page, before and after:

| | visits | stored world drawn | turn 2 | turn 10 | turn 20 | turn 50 |
|---|---:|---:|---:|---:|---:|---:|
| back to the same build | 10 and 10 | 330 → 408 | 830 → 612 | 1,203 → 967 | 1,637 → 1,392 | 2,870 → 2,656 |
| second and third after an update | 12 and 14 | 316 → 426 | 791 → 593 | 1,272 → 942 | 1,692 → 1,370 | 2,935 → 2,638 |

The stored picture comes 0.1 s later, for the page and the engine now work at the same
time. An engine that waited for the picture gave back most of what was won: turn 2 at 784
ms. A first visit, and the first one after an update, are as they were. So is Chrome, where
none of this runs. Firefox was not measured. Tools: `safari/timeline` and
`safari/update.sh` of the rig.

## A turn of figures asks the layout nothing after its first write (2027-01-01)

The page gives turns at most 40% of its time (`WATCH_TURN_SHARE`), so while the engine is
ahead, a millisecond saved in drawing a turn brings the next one 2.5 ms sooner. In Safari
a turn cost the page 17 ms, and 4 of them went to questions about the layout, each asked
right after something had been written:

- **Is a font still loading?** Safari styles and lays out the whole page before it answers
  `document.fonts.status`: 2 ms a turn. It is asked until the fonts are in, and again when
  the browser says that more are coming (`pageFontsStatus`).
- **How wide is the panel, and does the map still fit beside it?** Taking only the font
  question away left the next one to pay the same 2 ms. Both are asked before the first
  write now, where the answer costs nothing. Afterwards they are asked again only if the
  drawing changed something that can move a box (`playerHudBoxes`).
- **How wide are the leaders' names?** All of the tracker's names were read again whenever
  one leader passed another, 9 names a turn. A name is read once for an arrangement and a
  figure of its length beside it: 1 a turn.
- **Which rows are shown?** The rows that do not fit were `hidden`. Over a hundred rules
  of the page ask what is hidden, and Safari goes through them at each change: 0.2 ms a
  row, 4 rows a turn. They are marked `data-away` now, which costs nothing.

Visits back in a `WKWebView` of 1366x768, 9 each in turn, medians in ms from the opening
of the page:

| | turn 2 | turn 10 | turn 20 | turn 50 |
|---|---:|---:|---:|---:|
| before | 630 | 1,007 | 1,415 | 2,657 |
| after | 607 | 946 | 1,253 | 2,426 |

In Chrome the same questions are cheaper. With only the page's thread slowed 4 times,
turn 50 of a visit back came after 3.7 s in place of 4.4. With the whole browser slowed
the engine sets the pace, and no difference could be told: 8 times slower, 14 pairs of
first visits to one world side by side, turn 50 came 0.3 s sooner, give or take 0.4, of
19.5. Pictures a second were the same at full speed and 4 times slower.

Whether anything is missed was asked in Chrome after each of 750 drawings, at seven sizes
of the window: everything was measured afresh, and neither the map nor the turn plate had
another place. The tracker's type was half a pixel off once, as it was before.

Tried in Safari and left: the system font costs the first picture 60 ms that another font
would not, but it is the page's look. The plates of the unit flags are measured from a
canvas, 40 ms of waiting for the graphics process right after the first picture. With the
measures in the script the turns came only 12 ms sooner, for the next drawing waits for
the same process.

## A visit back goes on from the engine the last one kept (2027-01-01)

A visit back draws a world that the visit before had a second engine make ("A visit back opens on a world made ahead").
Its own engine then made that same world from its seed before it could play the first turn. Where the browser has no
compiled code for the engine yet, that took 0.1 s on a fast computer and 0.4 s and more on a slow one: as long as the
first turn itself.

- So the second engine's memory is kept too, beside the world: 19 MB in Cache Storage, as it is right after the world
  is made and before its answers are written out, after which it would be 31. The next visit's
  engine is given that memory (`fork: "keep"`, `wakes` and `woken` in `beta/worker.js`) and goes on with turn 2.
- It is kept only where it is of use (`nextEngineWakes` in `beta/shim.js`). Safari keeps no compiled code of an engine,
  so there every visit has one for the next. Chrome has that code from a browser's third visit on, and then makes the
  world again in the time it takes to read its memory; only the first visit keeps one. Firefox starts on the engine's
  parts each time and keeps none. It was not measured.
- From the opening of the page to each turn, in ms, before and after. "4 times slower" is the whole browser; its 7
  pairs of visits were made side by side:

  | | visits | turn 2 | turn 10 | turn 20 | turn 50 |
  |---|---:|---:|---:|---:|---:|
  | Safari, every visit back | 6 and 6 | 572, 486 | 922, 825 | 1,334, 1,201 | 2,470, 2,364 |
  | Chrome, the first visit back | 4 and 4 | 503, 413 | 703, 620 | 901, 842 | 1,671, 1,642 |
  | the same, 4 times slower | 7 and 7 | 2,026, 1,729 | 2,867, 2,614 | 4,037, 3,686 | 8,085, 8,186 |
  | the same, 8 times slower | 2 and 2 | 4,907, 4,154 | 7,036, 6,446 | 10,364, 8,967 | 19,033, 18,208 |

  Within a pair turn 2 came 281 ms sooner, give or take 51, and turn 20 310, give or take 76. At turn 50 the pairs
  differ by more than is gained. On later visits in Chrome there was no difference (33 ms later, give or take 37), which
  is why nothing is kept for them.
- The game is the same. Six visits that went on from a kept memory were held against a new engine with the same seed,
  four of them at the end of the whole game: every part of `/state` that is the engine's own was the same. In Safari
  the waits between two pictures while the memory is kept are what they were.
- A memory that is not there, is not read within a second of the engine's start, or is not a whole number of pages is
  gone without, and the world is made from its seed as before. Its address names the build, so no engine is given the
  memory of another.

In Safari the picture of a visit back had come 0.1 s later since the page hands the engine its files. The cause is the
threads on which Safari compiles the engine's busy functions as soon as it runs. With one such thread
(`JSC_numberOfWasmCompilerThreads`) the picture is back at 310 ms, and turn 2 at 800. A thread that only counts costs
the picture nothing, nor does reading or compiling the files. So picture and first turn compete for the processor there,
and holding the engine back would only move the wait. Having less to do before turn 2 helps both a little: the picture
came at 374 ms in place of 396.

## What an opening does not read comes after its first turns (2027-01-01)

On a line of 20 Mbit/s or less a first visit waits for the engine and for little else. Of the 819 KB that came before a
world could be made, 428 KB was not code but what the engine has in its memory from the start: the rules, and the words
of every panel, notice and city list. Counted on the eight openings, 0.63 MB of its 1.8 is read by turn 10, and that is
142 KB of the 428. (All in brotli.)

- So the first stage has zeros where nothing is read by turn 10 (`unread` in `beta/engine_halves.mjs`, 1,477 pieces of 32
  bytes and more), and those bytes are a fourth stage of the first part, after all its code. It is no engine: a module
  that puts them in the memory and does nothing else, so no code is compiled again for it.
- What is read is counted by an engine that marks each load from that data and each copy out of it (`marking`), on the
  openings in three memories.
- The page asked for the AI's rules with a sentence on each (`/gene-program`) before its world, and they alone were a
  quarter of what was read. They are for a panel, so they wait for the whole first part by themselves (`AFTERWARDS` in
  `beta/worker.js`), and what is asked after them goes on.
- What is in, in KB of the file, where it was three stages and now: a world is made at 819, 516; turn 2 at 1,516, 1,212;
  turns to 10 at 1,824, 1,536; all of the first part at 1,824, 1,850. The whole engine in its parts is 17 KB more, 5,517.
  A browser with an engine of a day or two before waits for 770 KB where it was 827, and 606 where it was 647.
- First visits, each turn in ms from the opening of the page, before and now (Chrome side by side in pairs, Safari in
  turn):

  | line, computer | visits to each | turn 2 | turn 5 | turn 10 | turn 20 |
  |---|---:|---:|---:|---:|---:|
  | 20 Mbit/s, 40 ms | 6 | 1,398, 1,205 | 1,582, 1,416 | 1,782, 1,750 | 2,215, 2,199 |
  | 8 Mbit/s, 80 ms | 6 | 3,152, 2,703 | 3,586, 3,225 | 4,180, 4,114 | 5,090, 5,036 |
  | 20 Mbit/s, the whole browser 4 times slower | 5 | 1,962, 1,808 | 2,408, 2,308 | 2,829, 2,756 | 4,528, 4,201 |
  | 20 Mbit/s, 40 ms, Safari | 4 | 1,518, 1,332 | 1,732, 1,538 | 1,967, 1,788 | 2,443, 2,380 |

  Turn 10 is where a world waits for the second part, which comes when it did.
- Code that is not there stops the engine, and the request is asked again of all of it. Data that is not there stops
  nothing and would give a wrong answer. Three things keep that from happening. Until it is in, only what the openings
  were counted for is asked (`OPENS`), and everything a visitor presses waits, as it did for the whole first part. Each
  of the 24 openings that were counted is played at the publish to turn 10 without it, and its answers must be the
  engine's. And it is taken only from where the engine never writes: every counted game, the long one too, says where it
  changed that memory first, and 16 KB before that is left alone.
- 320 openings in memories stirred at random, 4,160 answers to turn 10 without that data: all the same as the engine's.
  `/rules`, `/pedia` and `/gene-program` once it is in: the same for all eight worlds.
- Closed: the data in the third stage, in front of nothing but behind turn 2. Turn 2 came as soon as now, and turns 4 to
  10 waited for it.

## A world's file that is a little late is waited for (2027-01-01)

A first visit draws one of the build's eight worlds from a file of 120 KB while its engine is on the way. Should the
engine answer first, the page asked it for that world instead. Two of five first visits to `/test` went that way, on a
fast line, and were shown no world until the engine had written one out.

- The file is late where the site's edge does not have it at hand. Of 13 files asked for once on the two lanes, 8 were there
  and took 0.09 to 0.13 s; the other 5 took 0.24 to 0.63 s, and 0.1 s when asked for again. The engine starts sooner
  than it did, so it now gets there in between.
- To write the whole world out takes the engine 0.17 s on a fast computer, and 0.5 s on one 4 times slower. It is also not
  what the openings were counted for: seven of the eight worlds then need code of a later part by turn 10, one of them
  before turn 1, and wait for it.
- So the file has half a second more once the engine has answered (`WORLD_FILE_LATE_MS` in `beta/shim.js`). A file that
  is lost is known to be, and the engine is asked at once, as before.
- First visits at 60 Mbit/s and 20 ms, six to each, with the file held back by so much; the middle one's ms from the
  opening of the page, before and now:

  | file later by | first picture | turn 1 | turn 2 | turn 5 | turn 10 |
  |---|---:|---:|---:|---:|---:|
  | 0 | 200, 208 | 311, 317 | 618, 642 | 718, 742 | 876, 888 |
  | 420 ms | 492, 588 | 1,162, 678 | 1,242, 762 | 1,666, 870 | 1,785, 989 |
  | 500 ms | 503, 682 | 724, 770 | 809, 849 | 948, 970 | 1,684, 1,080 |
  | 1,500 ms | 489, 1,010 | 709, 1,162 | 787, 1,245 | 889, 1,351 | 1,627, 1,448 |
  | 900 ms, the browser 4 times slower | 750, 1,193 | 1,422, 1,594 | 1,745, 2,008 | 2,184, 2,348 | 2,686, 2,863 |

  The last two rows are what the wait costs: a file later than any that was seen. On the slower computer a file 500 ms late
  is there before the engine, and nothing changes.

## The site's edge keeps the engine's parts (2027-01-01)

Cloudflare keeps a file at its edge by the ending of its address. `.js`, `.gz`, `.bin` and pictures are on its list and
`.wasm` is not, so every visit's every part of the engine was a run of the site's Worker, and five of a first visit's
requests counted against its day's 100,000.

- Asked for once in 75 s to 7 minutes, ms to the first byte: the first part 52, 54, 57, 71, 86, and right after 44, 65, 67, 74 and 398; the
  page, which is the Worker's too, 42 to 55 and once 208; a world, which the edge keeps, 30 to 36. The first part's first answer
  a few minutes earlier took 424.
- So the parts are `.bin` (`beta/engine_halves.mjs`). None of them is a module as it lies there. The Worker still
  answers a `.wasm` part, for a lane from before.
- A copy of the Worker that has just started has read neither the lane's `build.json` nor the list of what it holds. It
  read a file and then the list, and for a page its build and then the page. Now it asks for both at once.
- And the first front page it sends is the word to read what that visit asks for next: the scripts, the engine's
  parts and the worlds (`readFirstVisit`). A file that nobody near a data center has asked for since the deploy comes from
  far. `/test`, asked for from one place ten seconds after a publish, each file once and then again, ms to the first byte:

  | file | first | again |
  |---|---:|---:|
  | the page | 179 | 50 |
  | the engine's parts, in order | 374, 343, 206, 230, 324 | 44, 35, 47, 36, 45 |
  | five worlds | 158, 133, 225, 215, 254 | 25 to 27 |

  A first visit waited for that one after the other: the page, its scripts, the world and the engine's first part, its
  second. Once for each lane and each copy of the Worker; a page that is only asked about is not one.

## With few cores the engine's helper starts later (2027-01-01)

The thread that makes the code of the engine's parts ahead ("code made aside", `beta/worker.js`) was measured on
computers with cores to spare. A bench of a slow computer that slows every thread alike has them too. This time all
the processor time of the page's process on a first visit was counted:

| a browser told of 2 cores and 4 GB, at full speed, ms of processor time | to turn 2 | to turn 10 | to turn 20 |
|---|---|---|---|
| Chrome's compilers, and its checks of the engine | 480 | 1,120 | 1,620 |
| the engine itself, and the other workers | 135 | 320 | 510 |
| the page: script, layout, tiles | 350 | 510 | 640 |

Most of the first line is the optimising compiler. In Node an opening played to turn 50 takes the engine 1,500 ms with it
and 1,580 without, and it takes 1,190 ms itself. It pays later in a game. Nothing a page can say holds it back: the
hint for it is still behind a flag in Chrome 159. So on a computer of few cores anything else that makes code early is
in the way.

**The change.** With fewer than eight cores (`FEW`) the helper makes no code of the first part's stages, only that of the
parts after them, and the thread it makes it on starts when there is some. What the last stage wants is still what the
whole engine's code is made for. With eight or more nothing changes, and with two there is no helper, as before.

First visits in pairs, a browser told of its cores and held to them, the new less the old, in ms, mean and its standard
error. Slow is 4 to 5 times slower than an M5 Pro:

| | pairs | turn 1 | turn 2 | turn 10 | turn 20 |
|---|---|---|---|---|---|
| 4 slow cores, a fast line | 12 | -220 ± 71 | -136 ± 73 | -90 ± 99 | -49 ± 114 |
| 4 slow cores, 10 Mbit/s | 9 | -100 ± 127 | -349 ± 52 | -502 ± 117 | -574 ± 66 |
| 4 fast cores, a fast line | 10 | -10 ± 8 | -1 ± 14 | -30 ± 23 | -38 ± 27 |
| 4 fast cores, 10 Mbit/s | 8 | +3 ± 8 | +12 ± 8 | +3 ± 5 | +16 ± 4 |
| 6 fast cores, a fast line | 8 | -2 ± 6 | -2 ± 15 | -81 ± 57 | -102 ± 64 |
| 18 cores, a fast line | 12 | +2 ± 3 | +3 ± 7 | +10 ± 8 | +18 ± 16 |

(The first row and the last are of the code as it is, the others of a trial of the same change.)

- Closed: no helper at all with few cores. With 4 slow ones turn 2 comes 0.42 s sooner and turn 10 0.38 s later.
- Closed: the whole engine instead of its parts for a slow computer on a fast line. With 2 cores turn 2 comes 0.87 s
  later and turn 20 1.6 s sooner; with 4 turn 1 comes 0.3 s sooner, turns 2 to 10 the same, turn 20 0.5 s sooner.
- Closed: a stage passed over where the next is due within 0.8 s and not 0.08, and a part within 3 s and not 0.3:
  nothing at turn 2, and 0.1 s later at turn 10.
- Closed: reading a bank's world from a save in place of making it. The save is 24 KB in brotli, but reading it takes
  as long: 78 ms against 90, and 192 ms of processor time against 212.
- A part that the game has left is compiled no further.

## A first visit leaves the engine's code to the next page (2027-01-01)

Chrome keeps the code it compiled for a module only beside a file of its own cache ("A visit back takes up compiled code
again" above). A first visit plays on the engine's parts, so it left none, and the second page a browser opened compiled
all of it again. On a computer of few slow cores that is most of the wait:

| | second page, turn 2 | turn 10 | turn 20 | third page, turn 2 | turn 10 | turn 20 |
|---|---|---|---|---|---|---|
| 4 slow cores | 3.1 s | 5.1 s | 7.2 s | 2.5 s | 3.9 s | 5.2 s |
| 2 slow cores | 5.1 s | 8.4 s | 12.1 s | 3.8 s | 5.7 s | 8.1 s |

(civvis.ai, means of four browsers told of their cores and held to them, 4 to 5 times slower than an M5 Pro.)

**The change.** Where the line brings the whole engine in time it comes in place of all the parts after the first (`STRAIGHT`
in `beta/worker.js`), or of those after the second (`MEANWHILE`). Between two turns the memory of the engine that runs is
copied into it, 45 MB in 4 ms (50 on a slow computer), and the world goes on from there. It is the very file the next page
opens, so its code is there. It is 4.7 MB as it is sent. The later parts are 3.6, and the second page fetched the whole as
well: a visit of one page takes 1.1 to 1.5 MB more, one of two pages 3.2 to 3.6 less.

- In time means: before the world has played what it can on the parts that are in. That depends on the computer, and how
  long it took to compile the first part's first stage tells it apart: 6 ms on an M5 Pro, 65 with 4 slow cores, 135 with 2.
  The whole engine may take thirty times that, or 0.3 s. By the pace of the first part that is from about 200 Mbit/s on a fast
  computer, 25 with 4 slow cores and 12 with 2. Up to 0.6 s (from about 75) the second part is played on meanwhile.
- Everything else is as it was: on a slower line, for a visitor who saves data, where the first part was in the cache
  and tells nothing of the line, and in Safari and Firefox, which keep no such code. (For a browser that holds an older
  engine see the next section.)
- The engine must be this build's, or it would make nonsense of the memory, and its address answers with the newest build's
  whatever version is asked for. So its SHA-256 is held against its address first. If it is another, or does not come, the
  parts are fetched as before.
- Its code is made ahead as that of the parts is ("code made aside"), but not by calling its functions one by one: with one
  more table it would be another module than the file. The helper thread gets a copy of the world and plays its next turn on
  it, and that is thrown away. Without it the first visit's tenth turn came 76 ± 14 ms later on a fast computer; with it there
  is no difference. Two turns did no better than one.

First visits in pairs, new less old, in ms, mean and its standard error:

| | pairs | turn 10 | turn 20 | turn 30 | turn 50 |
|---|---|---|---|---|---|
| 4 slow cores, a fast line | 16 | +78 ± 94 | -142 ± 136 | -320 ± 181 | -677 ± 246 |
| 4 slow cores, 25 Mbit/s | 10 | -348 ± 210 | +75 ± 237 | -251 ± 367 | -163 ± 473 |
| 2 slow cores, a fast line | 12 | -633 ± 284 | -177 ± 359 | -153 ± 322 | -142 ± 332 |
| 2 slow cores, 25 Mbit/s | 8 | -1,143 ± 458 | -798 ± 325 | -670 ± 323 | -551 ± 414 |
| 18 cores, a fast line | 14 | +8 ± 7 | -12 ± 13 | -24 ± 23 | -48 ± 47 |
| 18 cores, 100 Mbit/s | 14 | +1 ± 11 | -40 ± 17 | +15 ± 26 | +41 ± 45 |

The page after it, medians, before and after:

| | rounds | turn 2 | turn 10 | turn 20 | turn 50 |
|---|---|---|---|---|---|
| 4 slow cores | 5 | 2.70 → 2.17 s | 4.21 → 3.31 s | 5.95 → 4.39 s | 12.5 → 9.4 s |
| 2 slow cores | 4 | 4.54 → 3.66 s | 7.60 → 5.36 s | 11.5 → 7.4 s | 23.0 → 16.8 s |
| 18 cores, 100 Mbit/s | 3 | 0.61 → 0.45 s | 0.84 → 0.65 s | 1.09 → 0.83 s | 1.86 → 1.53 s |

- The same game: the whole `/state` of a page at turns 80 and 151 is, part by part, that of a new engine which plays the same
  seed from its start (`visits/wokengame.py` of the rig).
- Tried first: all the parts as before, joined to the whole engine on the first visit, and the file fetched once more when the
  page is idle. With 4 slow cores it did as well, with 2 it cost the first visit 1.1 ± 0.3 s at turn 20: the joined engine came
  after turn 10, and the code made until then was made for nothing. It fetches 3.5 MB more, too.
- Closed: the whole engine behind the second part on every line. At 20 Mbit/s a fast computer waits for it: turn 20 0.7 s
  later, turn 30 1.3 s. At 50 turn 50 comes 0.2 s later.
- Closed: up to 0.5 s without the second part. At 100 Mbit/s a fast computer's turn 20 comes 0.16 s later.
- Chrome keeps no code for a file a page put in Cache Storage itself, of its own making or as it was fetched: a second visit
  optimised the same 424 functions as one without, against 144 where the file lies in the HTTP cache.

## A visit after an update leaves the engine's code too (2027-01-01)

A browser that was on the site before an update makes the new engine out of the one it holds: small differences, one for
each part. Like a first visit before the section above, it played on the parts and left no code, and as the site is
published several times a day, that is the visit of most who come back. The page after it compiled everything again.

**The change.** Beside the differences for the parts the site has one that makes the whole new engine of the old one
(`ENGINE_DELTAS` in `beta/shim.js`, in use before for other pages). Now it comes in place of those for the later parts, by the
rule of the section above (`renewed` in `beta/worker.js`). It is also less to send: 363 KB, where the later parts' are 496.

- The engine's own file is fetched when the page is idle, as it was before this. Chrome keeps the code beside that file, so
  the worker hands over its code once the file is there.
- A browser whose engine is some days old gets a difference for the first part alone, and then this build's own parts, as
  before. Tried: the whole engine in place of those. None of seven visits with 4 slow cores took it, for by the pace of so
  small a first file it seemed to take seconds.
- The new engine's SHA-256 is held against its address here too. If the difference is another build's (the site was
  published anew since the page was opened), or does not come, the parts are fetched as before.
- Where the first difference was in the browser's cache it tells nothing of the line, and the parts are taken.
- The world goes over to the whole engine as late as it can: when it asks for a turn the first part was not made for, or 2 s
  after the new engine's code is ready (`WARM`). Tried first: as soon as that was ready, which was at the sixth turn. By then the
  browser has optimised the code the world runs on, and another engine begins anew with code made in haste: turns 6 to 10
  took half as long again on a fast computer (83 → 125 ms), and with 4 slow cores turn 10 came 0.76 ± 0.13 s later.

Visits to the build before, then twice to this one, by turns with the page as it was, a fast line. Medians, and in brackets
the new less the old in pairs, mean and its standard error:

| | rounds | turn 2 | turn 10 | turn 20 | turn 30 |
|---|---|---|---|---|---|
| The page after it, 4 slow cores | 7 | 2.88 → 2.19 s (-0.41 ± 0.17) | 4.26 → 3.24 s (-0.74 ± 0.25) | 5.99 → 4.33 s (-1.38 ± 0.39) | 7.96 → 5.67 s (-1.82 ± 0.52) |
| The page after it, 2 slow cores | 6 | 4.64 → 3.99 s (-0.63 ± 0.18) | 7.23 → 5.80 s (-1.38 ± 0.31) | 10.7 → 8.2 s (-2.44 ± 0.52) | 14.5 → 11.2 s (-2.93 ± 0.82) |
| The page after it, 18 cores | 9 | 0.59 → 0.50 s (-0.11 ± 0.02) | 0.95 → 0.83 s (-0.13 ± 0.03) | 1.28 → 1.17 s (-0.17 ± 0.06) | 1.61 → 1.50 s (-0.21 ± 0.08) |
| The visit itself, 4 slow cores | 15 | 3.12 → 3.05 s (-0.13 ± 0.10) | 4.58 → 4.45 s (-0.20 ± 0.11) | 6.95 → 7.0 s (-0.04 ± 0.12) | 9.12 → 9.03 s (-0.14 ± 0.15) |
| The visit itself, 2 slow cores | 12 | 4.96 → 5.01 s (+0.12 ± 0.12) | 9.56 → 9.57 s (+0.12 ± 0.26) | 14.09 → 14.87 s (+0.43 ± 0.34) | 17.97 → 18.84 s (+0.58 ± 0.34) |
| The visit itself, 18 cores | 18 | 0.45 → 0.45 s (-0.01 ± 0.01) | 0.65 → 0.65 s (+0.00 ± 0.02) | 0.93 → 0.95 s (+0.01 ± 0.02) | 1.22 → 1.23 s (+0.01 ± 0.02) |

- With 2 slow cores the visit itself leans later after turn 10. Probably the new engine's code is made anew there with no core
  to spare for it; that was not measured. The page after it gains five times as much.
- The same game: the whole `/state` of an update visit at turns 116 and 172 is, in all its 83 parts, that of a new engine which
  plays the same seed from its start.
- Closed: the second part played on while the whole is waited for. Turn 10 came 85 ± 19 ms later on a fast computer.
- Closed: this late change on first visits too. With 4 slow cores turn 10 came 0.23 ± 0.13 s sooner and turn 30 0.33 ± 0.16 later.
- Closed: three turns played on the copy of the world in place of one. No difference at turns 10 and 20.

## Coming from another page of the site is no slower than coming straight (2027-01-01)

The site's other pages fetch the engine's parts ahead for a visitor who goes on to the simulator (`ENGINE_PREFETCH` in
`beta/cache_bust.py`). With all of them in the browser's cache the simulator joined them to the whole engine before it did
anything, and had it make a world of its own. So a visitor who came from `/home/` waited longer for the first turn than one
who had nothing and came straight:

| civvis.ai/test, over the real line | first turn | turn 2 | turn 10 |
|---|---|---|---|
| 4 slow cores, straight | 2.2-2.6 s | 3.1-3.4 s | 5.0-5.2 s |
| 4 slow cores, from `/home/` | 3.4-4.0 s | 3.9-4.6 s | 5.2-6.2 s |
| 18 cores, straight | 0.40-0.73 s | 0.63-0.86 s | 0.84-1.06 s |
| 18 cores, from `/home/` | 0.62-0.92 s | 0.71-1.00 s | 0.92-1.22 s |

**The change.** Such a visit opens as a first one does: on a world of the build's bank, and on the first part, which comes out
of the cache. Behind it the whole engine is put together of the parts (`near` and `putTogether` in `beta/worker.js`), and the
world goes over to it as late as it can, as on a visit after an update.

- Who it is for: the page that fetches the parts notes that no simulator has been opened with them (`ahead`, read as
  `ENGINE_AHEAD` in `beta/shim.js`), and the first simulator to open takes the note off. So a visitor who comes back still gets
  a world of their own every time, and not one of the bank's.
- If a part has gone from the cache, or the engine put together is not this build's by its SHA-256, the parts are used as on
  a first visit. Firefox keeps no code of an engine for the next page, so there the world plays on the parts throughout.
- A computer that runs two threads at most has none to put the engine together on. There the whole is put together first, and
  the world's picture is the only thing that comes before it.
- Moneyball is as it was: it copies the whole engine before it shows its first figure. So is Safari, which fetches nothing ahead.

From `/home/` to the simulator, by turns with the site as it was, a fast line. Medians, and in brackets the new less the old
in pairs, mean and its standard error:

| | rounds | first turn | turn 2 | turn 10 | turn 20 |
|---|---|---|---|---|---|
| 18 cores | 5 | 0.55 → 0.24 s (-0.30 ± 0.01) | 0.62 → 0.35 s (-0.27 ± 0.01) | 0.81 → 0.53 s (-0.27 ± 0.02) | 1.01 → 0.83 s (-0.19 ± 0.02) |
| 4 slow cores | 7 | 3.78 → 1.83 s (-1.84 ± 0.11) | 4.37 → 2.61 s (-1.58 ± 0.12) | 5.67 → 3.87 s (-1.69 ± 0.16) | 7.43 → 6.47 s (-0.93 ± 0.24) |
| 2 slow cores | 6 | 5.24 → 2.70 s (-2.54 ± 0.16) | 6.12 → 5.42 s (-0.60 ± 0.08) | 8.86 → 8.41 s (-0.20 ± 0.11) | 12.5 → 11.9 s (-0.25 ± 0.33) |

- The simulator's other pages, 4 slow cores, medians of three: the world is there after 1.6 s in place of 2.5 to 2.7 (`/debugger`,
  `/doctor-strange`, `/edge-of-tomorrow`, `/at-worlds-end`), 1.4 in place of 2.5 (`/moneyball`) and 1.6 in place of 3.5
  (`/three-fronts`).
- With 2 slow cores the first part came first in the trial, too: turn 2 after 4.1 s and not 5.4, and turn 20 after 13.5 s and
  not 11.9. The browser makes and optimises the code of two engines then, and the world is 1.1 to 1.5 s behind what it was from
  turn 20 on.
- With 4 slow cores the whole put together first did worse than the first part: turn 2 after 3.3 s and turn 10 after 4.8.
- The page after that visit: 0.05 ± 0.02 s later on a fast computer, 0.10 ± 0.09 at turn 10 with 4 slow cores. What makes a
  world was called in the first part there, and so its code is not among what the browser keeps. A visit of more than 8 s leaves
  the next page a world already made.
- The same game: the whole `/state` of such a visit at turns 144 and 173 is, in all its 83 parts, that of a new engine which plays
  the same seed from its start (but for the countdown to the next game, where the page's had ended).

## And finds the first picture's files there too (2027-01-01)

A visitor who came from another page of the site had the engine in the browser's cache and still waited for what the simulator
draws its first picture with: the 14 scripts its page names (0.47 MB) and the opening world (0.12 MB). The site's other pages
fetch those ahead now as well, before the engine (`ENGINE_PREFETCH` in `beta/cache_bust.py`). Which world it is, is drawn by lot
there as it was in the simulator, and noted for it (`civvis-world-ahead`). The simulator that opens on it takes the note off.

From `/home/` to the simulator at 10 Mbit/s and 40 ms, medians, and in brackets the new less the old in pairs, mean and its
standard error:

| | rounds | first turn | turn 2 | turn 10 |
|---|---|---|---|---|
| 18 cores, 9 s on `/home/` | 8 | 0.72 → 0.27 s (-0.45 ± 0.00) | 0.81 → 0.36 s (-0.45 ± 0.01) | 0.99 → 0.55 s (-0.44 ± 0.01) |
| 18 cores, 2.2 s on `/home/` | 7 | 0.88 → 0.26 s (-0.64 ± 0.02) | 0.96 → 0.36 s (-0.63 ± 0.02) | 1.26 → 0.57 s (-0.69 ± 0.01) |
| 4 slow cores, 8 s on `/home/` | 6 | 2.00 → 1.75 s (-0.28 ± 0.07) | 2.69 → 2.55 s (-0.18 ± 0.12) | 4.07 → 3.93 s (-0.11 ± 0.10) |
| 2 slow cores, 8 s on `/home/` | 5 | 2.63 → 2.52 s (-0.17 ± 0.11) | 5.98 → 6.08 s (+0.10 ± 0.25) | 9.36 → 9.45 s (+0.21 ± 0.33) |

- The first row was measured with all eight worlds of the bank fetched, before the one was drawn by lot. Two rounds with the
  change as it is gave the same.
- With 2 slow cores the computer and not the line is what the visitor waits for, and the differences are within the error.
- It costs a visitor who never goes on to the simulator 0.6 MB, on top of the engine's 5.5. Nothing is fetched on a line that
  asks to save data or calls itself 2G or 3G, as before.
- A browser that has the engine is sent the scripts only. Most builds change one of them and not the engine, and what has not
  changed comes from its cache. It opens on a world of its own, as it did.

## Two slow cores: fewer pictures of a turning world, sooner turns (2027-01-01)

From about turn 20 on the engine is what a slow computer waits for. On one of two cores that are 4 to 5 times slower than an
M5 Pro it has to share them with everything else. Processor time from turn 60 to turn 100 of a first visit, in an M5 Pro's
milliseconds, medians of two: the engine 2,785, the page 1,607, the browser's graphics process with its compositors 2,202, the
compilers 1,145.

A picture of a world that turns by itself costs all of them but the engine and the compilers. The page drew 47 a second there,
and 35 of them reached the screen, one in ten more than 50 ms after the last. Now a lean page on a computer that runs two
threads at most draws such a world at every second refresh of a 60 Hz screen (`WATCH_TWO_THREADS_MS` in `web/assets/app.js`).

| 2 slow cores, one world | as it was | now | difference in pairs |
|---|---|---|---|
| turn 10 (8 openings) | 8.9 s | 8.6 s | -0.3 ± 0.5 s |
| turn 60 (6 games) | 32.3 s | 30.4 s | -2.4 ± 1.8 s |
| turn 80 | 45.2 s | 41.7 s | -3.6 ± 1.8 s |
| turn 100 | 59.3 s | 53.7 s | -5.5 ± 1.9 s |
| pictures on the screen | 35 a second | 28 a second | |

- A hand on the camera, a unit that is followed and a flight get every refresh, as before. So does every computer of more
  threads, and one of two that is quick enough not to be lean.
- With four such cores the screen shows 52 pictures a second, and every second refresh would show 29. Turn 100 would come 2.6 ±
  1.2 s sooner of 36. That is not worth it: the engine has a core to itself there.
- A world that does not turn at all would bring turn 100 sooner by 4.3 ± 1.9 s with two cores and by 3.0 ± 1.0 with four.

## On a Mac each weight of text at each size is one more copy of the font (2027-01-01)

A Mac's interface font is one file that can draw any weight and size, and Chrome makes a copy of it for each pair of the two it
is asked for. A copy takes time to make and about 0.7 MB. The page used seven weights from 400 to 900 (650, 750 and 850 among
them) and had asked for 88 such copies after 8 seconds of a visit, 49 of them for text that was on the screen then.

Fonts with a file for each weight (Segoe UI on Windows, Roboto) have none for 650, 750 or 850 and draw the next one up. So the
page asks for 700, 800 and 900 now, which looks the same there and very little bolder on a Mac. 62 copies are left.

A slow Mac (4 cores, each 4 to 5 times slower than an M5 Pro's), the published page with and without the change by turns,
medians, and in brackets the difference in pairs, mean and its standard error:

| | turn 2 | turn 5 | turn 10 | turn 20 |
|---|---|---|---|---|
| first visit (16 pairs) | 3.12 → 3.08 s (-0.08 ± 0.05) | 3.81 → 3.72 s (-0.08 ± 0.06) | 5.10 → 4.98 s (-0.06 ± 0.06) | 7.50 → 7.40 s (+0.03 ± 0.10) |
| second (15 pairs) | 3.41 → 3.16 s (-0.24 ± 0.07) | 3.92 → 3.67 s (-0.22 ± 0.08) | 4.62 → 4.36 s (-0.24 ± 0.09) | 6.19 → 5.98 s (-0.17 ± 0.13) |
| third (16 pairs) | 2.44 → 2.31 s (-0.16 ± 0.04) | 2.98 → 2.81 s (-0.17 ± 0.04) | 3.69 → 3.46 s (-0.22 ± 0.06) | 5.09 → 4.84 s (-0.29 ± 0.07) |

The first visit's gain is within twice its error. The page's process holds about 20 MB less (three pairs: 11, 14 and 33). In
windows from 500 to 1920 pixels wide no text is cut off that was not before. Windows and Linux gain nothing from this.

Looked at and left:

- Fitted text in steps of half a pixel and not a quarter: 3 MB less, no sooner (8 rounds).
- `font-optical-sizing: none` and `-apple-system` in place of `system-ui`: as many copies.
- A font that is not the system's (Helvetica) makes next to none, and turn 5 of a later visit came 0.48 s sooner with it. It is
  another look.

## The thread that prepared the engine kept its memory (2027-01-01)

In Chrome a first visit brings the engine's parts and makes their code on a thread of its own (`byHand` in `beta/worker.js`).
When all was done that thread closed itself (`self.close()`). In about half of the visits it was still there a minute later:
it ran nothing, and nothing it held was let go. That was the parts as they came and as they were put together, and the copy of
the engine's memory on which a turn of the whole engine had been tried (`rehearse`).

It says that it is done now, and the thread that began it ends it (`terminate()`).

What the page's process held after 12 seconds of a first visit, in MB:

| | as it was | now |
|---|---|---|
| 18 cores (3 visits each) | 955, 928, 953 | 752, 763, 736 |
| said to have 4 cores and 4 GB (3 each) | 893, 896, 710 | 708, 698, 693 |
| buffers of scripts in them, where the thread stayed | 147 to 157 | 17 to 22 |

- After 40 seconds the copy of the memory had gone by itself and the parts had not: 85 to 92 MB of buffers, where there are 5
  to 11 now. In another visit 90 MB were left after 60 seconds.
- It is a matter of moments in Chrome: on civvis.ai the thread stayed in 2 visits of 5, and in none of 2 with 4 slow cores.
  Why it stays was not found.
- A browser that has the engine, a computer of two threads and every browser but Chromium's start no such thread.
- No turn comes sooner or later for it: with 4 slow cores, turn 10 of a first visit at -0.14 ± 0.10 s of 5.1 (12 pairs).

## An order lays the page out once (2027-01-02)

A box that is read after the page has changed makes the browser lay the page out there and then, and once more for the picture.
In a played game that happened for each order and each end of a turn, for heights that were nearly always what they had been:

- the unit panel was written anew and its height read (`drawUbar`), for the rails that stand off it;
- the debugger's bar was measured after every state (`debugDock`);
- at the end of a turn the watcher of both corners read one, wrote it where every panel follows it, and then read the other.

The unit panel's buttons carry signs (⚔ ⬆ ➜ ☾) that none of the page's fonts has. The browser looks for each among the system's
fonts when its button is made, and that was most of a layout of the panel: 1.15 ms with the signs and 0.15 without (this Mac).

Now the unit panel is patched, so that a button that stays is not made again. Its height is read only while none is published: the
watcher (`ResizeObserver`) says the rest before the next picture. The watcher reads both corners before it writes either. The
debugger's bar is measured after the picture, and at once only when it has no place yet or belongs to a split. The words on End turn
are written when they change.

Traced in a game at turn 60 to 64, in ms on this Mac, over 56 orders and 4 ends of a turn on each side:

| | an order, before | now | an end of a turn, before | now |
|---|---|---|---|---|
| layouts, styles and markup that a script waited for | 7.1 | 2.8 | 16.0 | 10.2 |
| and those of the picture itself | 1.2 | 4.3 | 4.1 | 7.2 |
| both | 8.3 | 7.1 | 20.1 | 17.4 |

- From the engine's answer to the end of the page's own work an order took 11 to 12 ms and takes 7 (49 walks, two games each).
  All the page's thread does for an order, the pictures of the walk included, went from 109 ms to 103.
- A walk's picture comes no sooner here: it waits for the screen either way (27 to 29 ms from the order on both sides). A new
  turn's came after 31 and 29 ms, where it took 36 and 40 (half of four ends of a turn, two games each).
- On four slow cores, turns 60 to 68, from the order to its picture: 141, 136 and 128 ms before, 106 and 100 now. An end of a
  turn: 271, 268 and 250 before, 200 and 187 now (each figure is the mean of 101 walks, or 8 ends of a turn, in one game).

## A unit sets off when it is told to (2027-01-02)

A unit told to walk stood still until the engine had answered and the page had drawn the answer: some 130 ms on an old laptop
(four slow cores), and only then did it walk, for 180 to 450 ms more.

The page knows the walk before it is ordered. While the tile is aimed at, the engine is asked for the route, to draw it
(`showRouteAt`), and the route says in which turn each tile is reached. So the walk begins with the order, along this turn's part
of that route (`setOffAtOnce`, `web/assets/app_camera.js`), and the answer finds the unit on its way:

- The engine decides all the same. Only the token on the map moves early: what the unit has left, what it sees and who stands
  where are the answer's.
- An answer that gives the same walk does not begin it again. One with another end (something unseen stood in the way) has the
  unit go on from where it has got to.
- If the order is refused, or nothing comes back, the unit is drawn where it stood (`turnBackEarly`).
- If the answer is late, the unit waits at the end of its walk.
- A unit whose route was not drawn yet waits for the answer, as before. So do attacks, flights and the steps of a world of gates.

Walks of a game at turn 50, each aimed at and then ordered, ms from the order (means of 24 walks in each game, give or take 2 to
5 for the first column and 15 for the second):

| | the unit has left its tile, before | now | it stands on its new one, before | now |
|---|---|---|---|---|
| four slow cores | 76, 47 | 31, 30 | 294, 250 | 239, 248 |
| the page slowed five times, the engine 45 ms later | 101, 95 | 26, 24 | 304, 307 | 242, 226 |
| M5 Pro | 15, 16 | 9, 9 | 226, 227 | 217, 215 |

- The answer itself is drawn no sooner. In one game of each pair on the four slow cores it came later (86 ms for 45), with the
  computer busier: the walk no longer waits for it either way.

## A city opens with one layout (2027-01-02)

Of what a person does between orders, opening a city was the slowest: more than 200 ms on a page slowed five times. Its own
scripts had the page laid out five times for each opening (18 ms of layout on an M5 Pro, and 11 ms of styles), and drew the
panel twice.

- **Where the open map's middle is, is read before the page is changed.** The camera flies there, and it asked for it just after
  the panel had been opened. Nothing that stands round the map moves for the panel. The map is painted by the next frame, which
  comes before the panel is shown anyway: painted at once, it needed the page's styles, and so its layout.
- **A column is written when it says something else** (`writeWhereNew`). Each opening asks the engine what the city sells for
  more than the player has, and drew the whole panel again with the answer. Under "Choose production" that is the same panel. It
  stays as it is now, with the sizes of its names and with the button the keyboard is on.
- **The list says how far it is scrolled**, in its own `scroll` event. It was asked while the panel was being drawn.
- **A panel that was put away is not fitted.** The fitter took the closing of a panel for a change of size: it measured the names
  of a hidden list, and all of them once more when the panel came back. Now a hidden panel is let be, and one that comes back as
  wide as it was is only gone over (`recheckResponsiveType`). This holds for the trees, the empire's screens and the rest as well.

Cities opened one after another, at turn 60 unless it says otherwise (the medians of 16 openings in each game; the second picture after the press):

| | scripts, before | now | the picture, before | now |
|---|---|---|---|---|
| four slow cores, turn 50 | 60, 67 ms | 1, 8 | 230, 220 ms | 101, 120 |
| the page slowed five times | 66, 57 | 6, 6 | 227, 195 | 126, 117 |
| M5 Pro (medians of 10) | 12.5 | 1.3 | 39 | 31 |

`beta/city_opens_once_test.py` holds the order of these steps.

**Looked at and left:**

- A unit picked, the mouse led over the map: the map is painted once for each tile the mouse comes to, and not at all while it
  rests. There is no painting to save.
- A new world takes the engine 20 to 100 ms to make, for 2 to 12 players.
- "Click to travel" calls with a ring until it has been used. At rest that is half of what the page costs: 19 ms a second with it
  and 10 without, on an M5 Pro. It is there to be seen.

## A tree opens at once, and its lines meet its nodes (2027-01-02)

With the technology tree just opened, the browser laid the whole tree out and painted it for every picture of the next 130 ms,
some 10 ms each on an M5 Pro. The tree's nodes had `transition: .12s` and nothing else, which moves everything a node has: also
the size of its text, which the fitter writes just then (`responsiveFit`). The fitter even measured the text at the size it was
moving from, and let one civic's name stand 1.25 pixels too large.

- **A node moves what a pointer moves**: its place and its ground (`transition: transform .12s, background .12s`).
  `beta/tree_lines_test.py` goes through every rule of the page: a transition names what it moves. This was the only one that did
  not.
- **The lines between the nodes are drawn when the nodes stand** (`onceTreeIsLaid`, `web/assets/app_moments.js`). They were drawn
  before the text had its size, and the nodes grew under them: at turn 60 the ends of the lines stood 65 pixels off in the middle
  and 184 at the most in the technology tree, and 74 and 244 in the civics tree, so they led to other nodes than they should.
  A `ResizeObserver` on the nodes calls once they are laid out and before they are shown, and again whenever one comes to another
  size. All ends are 0 pixels off now. Nothing is measured while the tree is being written, which saves a layout as well.

What the browser does for styles, layout and painting for each tree opened and shown for 0.9 s, on an M5 Pro: 93 ms before, 26 now.
On a page slowed five times, two games each: the longest wait between two pictures 70 and 67 ms before, 51 and 52 now, and 24 and
23 pictures in the first half second before, 28 and 28 now.

## The camera's way to the next unit is one picture (2027-01-02)

After an order that leaves nothing for its unit to do, the camera goes to the next one. That takes a second and a half, and each
of its pictures was a whole drawing of the map: 28 ms of script on four slow cores, and as much again in the browser. Such a
computer showed 17 to 28 pictures a second then, on the cores the engine wanted too.

- **The way is painted once** (`flatGlide`, `web/assets/app_setup.js`), on a canvas as much larger than the view as the way is
  long, with every mark and unit that rests. Each picture shows the part the camera has got to, in whole pixels as a sheet does,
  with the units that walk, strike or flash on top. The answer to an order paints it: it knows where the camera will go, and so
  the map is painted once there and not twice.
- **Any other drawing is of the state**, as before. Another state, unit, city, route, lens or window ends the picture, and once
  the camera rests the map is painted again, sharp. Marks that breathe go on in steps of 300 ms meanwhile.
- **A played flat map is drawn at every refresh of the screen** where its pictures are cheap enough. Refreshes come a hair early
  or late, and the early ones were let pass, so that every computer showed 34 pictures a second of 60. A world that turns was
  excused from that; now only a flat world that is watched is not, where the turns want the thread.
- **The canvas is in the page, unseen** (`canvasBesideTheMap`). Letters are smoothed and set as the page's style says, which a
  canvas outside it does not know. The sheets for walks were such canvases, and names changed a little as a walk ended.

A walk ordered by hand at turn 60, seen from the order until the camera rests, map at 16 tiles across (means of 12 to 14 orders):

| | pictures a second | now | the map's script for each order | now | order to answer drawn | now |
|---|---:|---:|---:|---:|---:|---:|
| four slow cores, two games each | 28, 28 | 41, 43 | 218, 220 ms | 103, 112 | 74, 70 ms | 80, 79 |
| two slow cores | 28 | 43 | 212 | 122 | 66 | 81 |
| M5 Pro | 35 | 58 | 89 | 38 | 10 | 13 |

The answer comes a little later, as it paints the whole way, and the picture after it at once. Painted whole at the same place of
the camera, the map differs in the shade of the grid alone: its lines are drawn by the batch, and one that two batches share is
darker, which depends on what is in view (`beta/flat_glide_test.py` holds the rest).

**Left as it was:** a way longer than makes three views, until enough of it is behind; a zoom; a view that takes in the seam of a
round world. The last is how a game stands that was played by itself and not touched since: the camera keeps the whole empire in
view there, and zooms with every order.
