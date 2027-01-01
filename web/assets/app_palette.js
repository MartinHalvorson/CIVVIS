// The map's palette, its pure tile predicates and the sky's catalogue, carved
// out of app.js.
//
// ⚠⚠ THIS SCRIPT IS LOADED **BEFORE** app.js AND THAT DIRECTION IS THE WHOLE
// SAFETY ARGUMENT. Every script the page loads shares one global scope, and
// `const`/`let` have a temporal dead zone: a name read before its declaration
// runs throws, and a top-level throw in one script leaves every later `const`
// in that script uninitialised. app.js's own header records the near-miss —
// calling `initAdvancedSettings` during load "throws, and the crash cascades:
// `RULES` never leaves its TDZ, so app_setup.js's own load-time
// `syncSetupMode()` dies too and the page never registers as a viewer".
//
// Moving definitions EARLIER cannot create that. Moving them later can. So a
// carve out of app.js belongs in a script ahead of it. Image callbacks can
// fire while app.js is still downloading, so they mark their atlas ready but
// only request a redraw once the renderer has declared its game state.
//
// `tools/test_web_assets.py` holds the rest of the contract — that the page,
// the binary's `include_str!`, and the serving route all name the same scripts,
// and that no `const` is declared at the top level of two of them, which is a
// SyntaxError that kills the page rather than a shadowed variable.

// Every script of the page has run. It is declared here, in the first of
// them, and app.js's boot() waits for it. boot() is called from the foot of
// app.js, before the files that load after it (app_setup.js, app_moments.js,
// app_frontdoor.js, app_debugger.js), and past its first await it calls into
// them: `syncTeams`, for one, is app_setup.js's. That was safe only while
// those files ran before the engine's first answer, and on a site that
// serves them as files of their own nothing promises it. On 2026-11-24 the
// engine answered /rules first, boot threw "syncTeams is not defined", and
// the publish check, which lets no page throw, failed a promotion to the
// front page on it. A visitor would have seen "Boot failed · retry 1" and a
// world two seconds late.
//
// The page's scripts are ordinary parser-run ones, so the document leaves
// "loading" right after the last of them has run. DOMContentLoaded is later:
// it also waits for every deferred and module script, and civvis.ai's edge
// injects one, Cloudflare's analytics beacon, from a second origin. Waiting
// for it held the first world back behind a third party's handshake (2.9 s
// once in 3 cold loads on 2026-11-26). A boot begun after that (a retry, a
// reconnect) waits for nothing.
const pageScriptsRan = document.readyState === "loading"
  ? new Promise(resolve => document.addEventListener("readystatechange", resolve, {once: true}))
  : Promise.resolve();

const S = 36, SQ3 = Math.sqrt(3);
// adoptTiles shares unchanged tile objects between snapshots. Compare the
// actual arrays we are drawing: the patch on the wire can be relative to
// an intermediate snapshot the viewer received but never drew.
function sameTilePosition(a, b) {
  return a.pos[0] === b.pos[0] && a.pos[1] === b.pos[1];
}

// A seat's list of tiles grows as it explores, and the engine sends only what
// is new and what changed (`tiles_added`, where the new ones stand). `list`
// with a gap at each of those places is as long as the new list and lined up
// with it.
function withGaps(list, places) {
  const out = new Array(list.length + places.length);
  for (let at = 0, from = 0, gap = 0; at < out.length; at++) {
    if (places[gap] === at) { gap++; out[at] = undefined; } else out[at] = list[from++];
  }
  return out;
}

// The tiles of `held` in the order of `tiles`, when `tiles` is `held` patched,
// or null. A tile found since is undefined there. Only `_changedIndices` differ.
function tilesBefore(held, tiles) {
  return held && tiles && held === tiles._prevTiles && Array.isArray(tiles._changedIndices)
    ? tiles._before || held : null;
}

// The tiles that came into sight or left it. Every part of the page that keeps
// something by tile asks this of the same two turns.
let SIGHT_MOVED = null;
function sightMoved(before, after) {
  if (SIGHT_MOVED?.before === before && SIGHT_MOVED.after === after) return SIGHT_MOVED.keys;
  const keys = [];
  if (before !== after) {
    for (const tileKey of after) if (!before?.has(tileKey)) keys.push(tileKey);
    for (const tileKey of before || []) if (!after.has(tileKey)) keys.push(tileKey);
  }
  SIGHT_MOVED = {before, after, keys};
  return keys;
}

function nextTileIndex(index, before, tiles) {
  if (before && before.length === tiles.length && index.size === tiles.length) {
    if (before === tiles._prevTiles && Array.isArray(tiles._changedIndices)) {
      for (const i of tiles._changedIndices) {
        const tile = tiles[i], old = before[i];
        if (tile === old) continue;
        if (!sameTilePosition(tile, old)) return fullTileIndex(tiles);
        index.set(key(tile.pos), tile);
      }
      return index;
    }
    for (let i = 0; i < tiles.length; i++) {
      const tile = tiles[i], old = before[i];
      if (tile === old) continue;
      // A different roster of known tiles may have the same length.
      if (!sameTilePosition(tile, old)) return fullTileIndex(tiles);
      index.set(key(tile.pos), tile);
    }
    return index;
  }
  return fullTileIndex(tiles);
}

function fullTileIndex(tiles) {
  const index = new Map();
  for (const tile of tiles) index.set(key(tile.pos), tile);
  return index;
}

// The same tiles by row and column. A tile outside the world's own rows and
// columns has no cell: those are looked up by key.
function tilesByCell() {
  const tiles = indexedTiles, map = state?.map, grid = {tiles, map, width: map?.width, height: map?.height, cells: null};
  if (!tiles || !map || !(grid.width > 0 && grid.height > 0)) return grid;
  const cells = new Array(grid.width * grid.height).fill(undefined);
  for (const tile of tiles) {
    const row = tile.pos[1], col = tile.pos[0] + Math.floor(row / 2);
    if (!(row >= 0 && row < grid.height && col >= 0 && col < grid.width)) return grid;
    cells[row * grid.width + col] = tile;
  }
  grid.cells = cells;
  return grid;
}

function territoryChanges(before, tiles, now) {
  const seized = [];
  const lined = tilesBefore(before, tiles);
  if (lined) {
    let aligned = true;
    for (const i of tiles._changedIndices) {
      const tile = tiles[i], old = lined[i];
      if (tile === old || !old) continue; // Unchanged, or newly surveyed.
      if (!sameTilePosition(tile, old)) { aligned = false; break; }
      if (old.owner === tile.owner) continue;
      const owner = tile.owner ?? old.owner;
      if (owner != null) seized.push({pos:tile.pos, owner, t0:now});
    }
    if (aligned) return seized;
    seized.length = 0;
  }
  let byPosition = null;
  for (let i = 0; i < tiles.length; i++) {
    const tile = tiles[i];
    let old = before[i];
    if (tile === old) continue;
    if (!old || !sameTilePosition(tile, old)) {
      byPosition ||= fullTileIndex(before);
      old = byPosition.get(key(tile.pos));
      if (!old) continue; // Newly surveyed, not seized.
    }
    if (old.owner === tile.owner) continue;
    const owner = tile.owner ?? old.owner;
    if (owner != null) seized.push({pos:tile.pos, owner, t0:now});
  }
  return seized;
}

// Mountain ground is deliberately much darker than workable land: its broad,
// grey-brown mass reads as a near-impassable wall before the peak symbol does.
// Volcanoes keep the same terrain language, but sink another step toward fresh
// basalt so the lava can carry the only hot light in the tile.
const MOUNTAIN_TILE_COLOR = "#49453e";
const VOLCANO_TILE_COLOR = "#292421";
const TERRAIN = { grassland:"#81a761", plains:"#b8ab64", desert:"#e3c68e",
                  tundra:"#9eaa9b", snow:"#ecece4", coast:"#286f88",
                  ocean:"#183e62", mountain:MOUNTAIN_TILE_COLOR, lake:"#359990" };
const COASTLINE_INK = "#0b3049";
function tileGroundColor(tile, fallback = "#333") {
  return tile.feature === "volcano"
    ? VOLCANO_TILE_COLOR
    : (TERRAIN[tile.terrain] || fallback);
}
const isWater = tile => tile.terrain === "coast" || tile.terrain === "ocean" ||
  tile.terrain === "lake";
// Cliffs live on a shared shore edge.  State from an old save may carry a
// stale edge bit after terrain changes, so every renderer checks the terrain
// as well as the serialized mask before drawing it.
const isCoastalCliffEdge = (tile, neighbor) =>
  !!neighbor && isWater(tile) !== isWater(neighbor);
// The map stores a cliff bit on both tiles, but all coastline marks are
// collected from the land side.  Keeping this test land-sided means the flat
// six-direction board and the globe's pentagonal cells agree without having
// to infer a reciprocal direction for every projected edge.
const isLandCliffEdge = (tile, side) =>
  !isWater(tile) && !!tile?.cliff_edges?.[side];
// Every natural wonder names the compact strategic silhouette and colors used
// to keep it recognizable on the command map.
const NATURAL_WONDER_ART = {
  great_barrier_reef:{form:"reef",     tint:"#2f9fae"},
  crater_lake:       {form:"basin",    tint:"#2f7fa6", rim:"#6d6455"},
  pantanal:          {form:"wetland",  tint:"#4f8f6a"},
  uluru:             {form:"monolith", tint:"#b85e35"},
  yosemite:          {form:"cliffs",   tint:"#8b8780"},
  dead_sea:          {form:"basin",    tint:"#4d90a1", rim:"#ddd6bd"},
  mount_everest:     {form:"peak",     tint:"#77726a", snow:.52},
  pamukkale:         {form:"terrace",  tint:"#e6ece4"},
  torres_del_paine:  {form:"towers",   tint:"#8e8880", cap:"#e7ecef", count:3},
  eye_of_the_sahara: {form:"rings",    tint:"#bb9660"},
  zhangye_danxia:    {form:"bands",    tint:"#b4533c",
                      palette:["#b4533c", "#d9924a", "#e6c06a", "#9a5f6d"]},
  ha_long_bay:       {form:"islets",   tint:"#2b8296", rim:"#5e6f52"},
  cliffs_of_dover:   {form:"seawall",  tint:"#eff0ea"},
  giants_causeway:   {form:"columns",  tint:"#4c5551"},
  galapagos_islands: {form:"islets",   tint:"#1f7f95", rim:"#6b5f4e", cones:true},
  matterhorn:        {form:"peak",     tint:"#6f6a63", snow:.46, horn:true},
  kilimanjaro:       {form:"peak",     tint:"#6b6152", snow:.7,  broad:true},
  piopiotahi:        {form:"seawall",  tint:"#5d6b52", water:"#1f5468", inlet:true},
  ik_kil:            {form:"basin",    tint:"#1f6f7a", rim:"#5f6c48", narrow:true},
  gobustan:          {form:"bands",    tint:"#8d8272",
                      palette:["#8d8272", "#a2957f", "#6f6759"]},
  ubsunur_hollow:    {form:"wetland",  tint:"#7d8a5a"},
  mato_tipila:       {form:"towers",   tint:"#9c7550", count:1, fluted:true},
  delicate_arch:     {form:"arch",     tint:"#b9713f"},
  chocolate_hills:   {form:"domes",    tint:"#8a6a44",
                      palette:["#8a6a44", "#9c7a4e", "#7a5c3b"]},
  vesuvius:          {form:"volcano",  tint:"#5c5148"},
  lake_retba:        {form:"basin",    tint:"#d4708f", rim:"#c3b291"},
  bermuda_triangle:  {form:"vortex",   tint:"#123f5c"},
  eyjafjallajokull:  {form:"volcano",  tint:"#5f5a55", ice:true},
  fountain_of_youth: {form:"basin",    tint:"#63c6c0", rim:"#8d8a6e",
                      narrow:true, aura:"#c8fff4"},
  lysefjord:         {form:"seawall",  tint:"#77736a", water:"#27596c", inlet:true},
  paititi:           {form:"ruins",    tint:"#b0a077"},
  mount_roraima:     {form:"towers",   tint:"#6d6455", cap:"#5c7248", count:2},
  tsingy_de_bemaraha:{form:"towers",   tint:"#a9a08c", count:5, fluted:true},
  sahara_el_beyda:   {form:"domes",    tint:"#eee7d5",
                      palette:["#eee7d5", "#f5f1e3", "#ded4bc"]},
};
// A feature is a Natural Wonder if the roster above says so, or — for anything
// a later ruleset adds — if the served rules say so. The art table is checked
// first because it is available on the very first frame, before /rules lands.
function isNaturalWonder(feature) {
  if (!feature) return false;
  if (NATURAL_WONDER_ART[feature]) return true;
  return !!(RULES && RULES.features && RULES.features[feature]
            && RULES.features[feature].natural_wonder);
}
// Gathering Storm's `Features_XP2.Volcano` flag rides four features, not one:
// the generic cone plus Vesuvius, Kilimanjaro and Eyjafjallajokull. Ash
// therefore has four possible sources, and soil a volcanic Natural Wonder threw
// has to read as coming from that wonder. The roster is checked first for the
// same reason the wonder art table is: it is available on the very first frame,
// before /rules lands.
const VOLCANO_FEATURES = new Set([
  "volcano", "vesuvius", "kilimanjaro", "eyjafjallajokull",
]);
function isVolcano(feature) {
  if (!feature) return false;
  if (VOLCANO_FEATURES.has(feature)) return true;
  return !!(RULES && RULES.features && RULES.features[feature]
            && RULES.features[feature].volcano);
}
// Route state belongs to tiles, not to cities. This is also the condition the
// game uses for a road movement discount: each side of the step must carry a
// route before the edge is connected.
function hasRoad(tile) {
  return !!tile && tile.road > 0;
}

// The ground painters distinguish water from land. Terrain colours and
// upright marks (forests, resources, etc.) have their own GPU updates. The
// only features the lines layer sees are ice, soil and the volcano a soil
// patch faces. Road tiers likewise share the same stroke.
function planetGpuMapGroundFeature(feature) {
  if (feature === "ice" || feature === "volcanic_soil") return feature;
  return isVolcano(feature) ? "volcano" : "";
}

function sameEdgeFlags(a, b) {
  if (a === b) return true;
  if (!a || !b) return (!a || !a.length) && (!b || !b.length);
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
  return true;
}

function planetGpuMapTerrainChanged(tile, old) {
  return isWater(tile) !== isWater(old) ||
    (tile.feature !== old.feature &&
     planetGpuMapGroundFeature(tile.feature) !== planetGpuMapGroundFeature(old.feature)) ||
    !sameEdgeFlags(tile.river_edges, old.river_edges) ||
    !sameEdgeFlags(tile.cliff_edges, old.cliff_edges) ||
    tile.fallout_until !== old.fallout_until;
}

// A footprint continues only through the same named Natural Wonder. This is
// deliberately stricter than "another wonder": two different landmarks that
// happen to touch still keep the line that distinguishes them, while every
// shared edge inside Great Barrier Reef, Pantanal, and the other multi-tile
// wonders disappears.
function naturalWonderContinues(tile, neighbor) {
  return !!(tile && neighbor && isNaturalWonder(tile.feature)
            && neighbor.feature === tile.feature);
}
// The blank reaches of a player's chart are an illustrated object, not a dark
// mask. Thirty period-map sea and land tales share one transparent atlas cell
// apiece and are always painted *under* known ground, so decoration can never
// disclose a hidden coast, biome or resource. Baba Yaga, the headless horseman,
// a sleeping giant, a dragon hoard, a beanstalk castle and woodland fairies
// keep the marginalia from making every unknown place another ocean story.
const HIDDEN_MAP_MONSTER_ATLAS = new Image();
let HIDDEN_MAP_MONSTER_ATLAS_READY = false;
HIDDEN_MAP_MONSTER_ATLAS.onload = () => {
  HIDDEN_MAP_MONSTER_ATLAS_READY = true; if (typeof state !== "undefined" && state) draw();
};
// Fetched the first time a chart asks for it: 881 KB that nobody watching the AI
// game ever sees, since a known world has no blank reaches to illustrate. A chart
// drawn ahead of its engine leaves the line to the engine and asks once that has
// answered (docs/VIEWER_SMOOTHNESS.md, "The unknown's drawings and the engine").
function hiddenMapMonstersReady() {
  if (!HIDDEN_MAP_MONSTER_ATLAS_READY && !HIDDEN_MAP_MONSTER_ATLAS.getAttribute("src")) {
    if (engineLoading()) window.addEventListener("civvis-engine-ready", hiddenMapMonstersReady, {once: true});
    else HIDDEN_MAP_MONSTER_ATLAS.src = "/assets/hidden-map-monsters.png";
  }
  return HIDDEN_MAP_MONSTER_ATLAS_READY;
}
const HIDDEN_MAP_MONSTER_CELL = 256, HIDDEN_MAP_MONSTER_COLUMNS = 6,
      HIDDEN_MAP_MONSTER_VARIANTS = 30;
// These are quiet map notes rather than full marginal scenes. The enlarged
// scale and reach keep the drawings legible, while the 20%-tighter, variable
// keep-out envelope adds a few more tales without forming a grid or clusters.
const HIDDEN_MAP_TALE_SCALE = 1.7,
      HIDDEN_MAP_TALE_SPACING_SCALE = .8,
      HIDDEN_MAP_TALE_SIZE_MIN = 10.6 * HIDDEN_MAP_TALE_SCALE,
      HIDDEN_MAP_TALE_SIZE_RANGE = 2.1 * HIDDEN_MAP_TALE_SCALE,
      HIDDEN_MAP_TALE_REACH = S * 9 * HIDDEN_MAP_TALE_SCALE,
      HIDDEN_MAP_TALE_CANDIDATE_RATE = .01,
      HIDDEN_MAP_TALE_MIN_SEPARATION = 17,
      HIDDEN_MAP_TALE_SEPARATION_RANGE = 10;
const PARCH = "#c7b58a", PARCH_LIGHT = "#dfcea2",
      PARCH_GRID = "#8a795533", PARCH_INK = "#6d5c3a";
// The same parchment laid over a ball: the four stops of the planet's lit-from-
// the-upper-left radial wash (at 0, .52, .88 and 1), so ground nobody has seen
// is one sheet of paper whether a world is drawn as a chart or as a globe.
const PARCH_SPHERE = [PARCH_LIGHT, PARCH, "#aa9364", "#77623f"];
const FEATURE_LABEL = {
  forest:"Woods", jungle:"Rainforest", marsh:"Marsh", oasis:"Oasis",
  floodplains:"Desert Floodplains", grassland_floodplains:"Grassland Floodplains",
  plains_floodplains:"Plains Floodplains", reef:"Reef",
  geothermal_fissure:"Geothermal Fissure", ice:"Sea Ice", volcano:"Volcano",
  volcanic_soil:"Volcanic Soil", impact_zone:"Impact Zone",
  burning_forest:"Burning Woods", burnt_forest:"Burnt Woods",
  burning_jungle:"Burning Rainforest", burnt_jungle:"Burnt Rainforest",
  // Every Natural Wonder, under the name Civilization VI gives it. The tile
  // panel used to fall back to the raw id for twenty-six of them, so the map
  // called Tsingy de Bemaraha "tsingy_de_bemaraha".
  great_barrier_reef:"Great Barrier Reef", crater_lake:"Crater Lake",
  pantanal:"Pantanal", uluru:"Uluru", yosemite:"Yosemite",
  dead_sea:"Dead Sea", mount_everest:"Mount Everest", pamukkale:"Pamukkale",
  torres_del_paine:"Torres del Paine", eye_of_the_sahara:"Eye of the Sahara",
  zhangye_danxia:"Zhangye Danxia", ha_long_bay:"Hạ Long Bay",
  cliffs_of_dover:"Cliffs of Dover", giants_causeway:"Giant's Causeway",
  galapagos_islands:"Galápagos Islands", matterhorn:"Matterhorn",
  kilimanjaro:"Mount Kilimanjaro", piopiotahi:"Piopiotahi", ik_kil:"Ik-Kil",
  gobustan:"Gobustan", ubsunur_hollow:"Ubsunur Hollow",
  mato_tipila:"Mato Tipila", delicate_arch:"Delicate Arch",
  chocolate_hills:"Chocolate Hills", vesuvius:"Mount Vesuvius",
  lake_retba:"Lake Retba", bermuda_triangle:"Bermuda Triangle",
  eyjafjallajokull:"Eyjafjallajökull", fountain_of_youth:"Fountain of Youth",
  lysefjord:"Lysefjord", paititi:"Païtiti", mount_roraima:"Mount Roraima",
  tsingy_de_bemaraha:"Tsingy de Bemaraha", sahara_el_beyda:"Sahara el Beyda"
};
// Every resource has a code-native pictogram. These names describe what grows,
// grazes or lies in the ground — not the modern product somebody eventually
// makes from it. Mercury is cinnabar crystals rather than a thermometer; niter
// is a pale mineral bloom rather than dynamite; wine begins as grapes, and
// cocoa as a pod. The renderer below gives related resources a shared visual
// grammar while the per-resource descriptor keeps the whole catalogue audited.
const RESOURCE_PICTOGRAM = {
  wheat:"grain", cattle:"cattle", sheep:"sheep", stone:"stone", deer:"antler",
  fish:"fish", bananas:"bananas", copper:"copper_ore", crabs:"crab",
  maize:"maize", rice:"rice",
  horses:"horse", iron:"iron_ore", niter:"niter_crystal", coal:"coal",
  oil:"oil_seep", aluminum:"bauxite", uranium:"uraninite",
  silk:"cocoon", wine:"grapes", salt:"salt_crystal", amber:"amber",
  citrus:"citrus", cocoa:"cocoa_pod", coffee:"coffee_branch",
  cosmetics:"pigment_flower", cotton:"cotton", diamonds:"diamond",
  dyes:"dye_flower", furs:"pelt", gypsum:"gypsum_crystal", honey:"honeycomb",
  incense:"resin_branch", ivory:"tusks", jade:"jade_stone", jeans:"indigo_cloth",
  marble:"marble_block", mercury:"cinnabar", olives:"olive_branch",
  pearls:"pearl_shell", perfume:"lavender", silver:"silver_ore",
  spices:"spice_pods", sugar:"sugar_cane", tea:"tea_branch",
  tobacco:"tobacco_leaf", toys:"wooden_top", truffles:"truffles",
  turtles:"turtle", whales:"whale", antiquity_site:"amphora",
  shipwreck:"wreck"
};
// Every deposit uses the screen-relative bottom corner. The world can open at
// an unknown bearing or turn under the camera, but the resource annotation
// remains in the same easy-to-scan place inside its tile.
// A resource is terrain information, not the tile's main actor.  Keep the
// symbol materially distinct but compact enough to sit in the far lower seat,
// clear of the command token that can occupy the centre above it.  Disc, rim,
// survey dot and pictogram share this one scale so the mark remains coherent.

// ------------------------------------------------------- the sky's catalogue
//
// The three tables the sky is built from, as published figures and nothing
// else: no function is called here and nothing here is read at load except by
// app.js, which turns each row into a body (`skyMakeBody`, `skyMakeStar`). They
// are here rather than beside that code because they are data, and because the
// renderer is the script that has to stay small enough to work in.
//
// ---------------------------------------------------------------- the system
//
// `km` is the body's own radius, `au` its semi-major axis about the Sun and
// `moonKm` its semi-major axis about its parent, in kilometres; `period` is its
// year in ours. `floor` is the smallest it is ever drawn — at true scale a
// planet is a fraction of a pixel across the moment its whole orbit is in
// frame, and a solar system of nothing is not a picture of a solar system.
// `frequency` is that world's own tiling: the same hexagons-and-twelve-
// pentagons construction the Earth has, coarser on a smaller world so a tile is
// about the same size on screen whichever one you are standing over.
//
// `skyResources` is a survey annotation, not a ruleset deposit: it reuses an
// existing Civilization resource pictogram to say what has actually been found
// on a body, without creating a yield, stockpile, action, or gameplay hook.
// That keeps the sky truthful in both Future Era modes while leaving any future
// off-world economy to the Modified Future Era's own design.
//
// `earthTiles` marks a world whose tiling follows the Earth's: see
// `skyFrequency`. Its catalogue `frequency` is then only the answer for a map
// with no globe to measure against. `deposits` is what such a world is seeded
// with each game, as how common each resource is on a piece of its ground
// against the same piece of the Earth's land: see `skyDepositCounts`.
const SKY_SYSTEM_SPECS = [
  {id:"sun", name:"The Sun", km:695700, au:0, period:0, rung:"eye", floor:3.4,
   tint:"#fff2c0", dark:"#e07d10", light:true},

  // Mercury's enormous core is predominantly iron. Its surface is sulfur-rich
  // too, but sulfur is not a Civilization resource, so the honest available
  // marker is iron rather than the planet's misleadingly namesake resource.
  {id:"mercury", name:"Mercury", km:2439.7, au:0.38710, period:0.24085,
   rung:"eye", floor:2.2, tint:"#a49a90", dark:"#2b2723", frequency:8,  seed:2617,
   skyResources:["iron"]},
  {id:"venus",   name:"Venus",   km:6051.8, au:0.72333, period:0.61520,
   rung:"eye", floor:2.4, tint:"#e8dcb0", dark:"#4d4126", frequency:10, seed:3121},
  {id:"earth",   name:"Earth",   km:6371,   au:1.00000, period:1.00000,
   rung:"eye", floor:2.4, tint:"#5aa0d8", dark:"#123048"},
  {id:"moon",    name:"The Moon", km:1737.4, moonKm:384400, parent:"earth",
   period:0.074803, rung:"eye", floor:2.0, tint:"#c3c6cb", dark:"#31333a",
   frequency:9, seed:1721, earthTiles:true,
   deposits:{stone:1, aluminum:1.7, uranium:.6}},
  {id:"mars",    name:"Mars",    km:3389.5, au:1.52371, period:1.88082,
   rung:"eye", floor:2.2, tint:"#c8683c", dark:"#3d1d13", frequency:11, seed:4409,
   earthTiles:true,
   deposits:{stone:1, aluminum:.6, uranium:.25, copper:5, salt:.2, mercury:.2}},

  // Dawn found sodium-carbonate salt crusts left by brine in Occator crater.
  {id:"ceres",   name:"Ceres",   km:473,    au:2.76750, period:4.6011,
   rung:"glass", floor:1.6, tint:"#8c8378", dark:"#2a2622", frequency:6, seed:5501,
   skyResources:["salt"]},

  {id:"jupiter", name:"Jupiter", km:69911,  au:5.20440, period:11.862,
   rung:"eye", floor:3.0, tint:"#d8bd94", dark:"#5a4127", frequency:13, seed:6113,
   giant:true},
  {id:"io",       name:"Io",       km:1821.6, moonKm:421700,  parent:"jupiter",
   period:0.0048450, rung:"glass", floor:1.4, tint:"#e2d08a", dark:"#4a3a12",
   frequency:7, seed:6217},
  {id:"europa",   name:"Europa",   km:1560.8, moonKm:671034,  parent:"jupiter",
   period:0.0097225, rung:"glass", floor:1.4, tint:"#ddd4c4", dark:"#4a4438",
   frequency:7, seed:6301},
  {id:"ganymede", name:"Ganymede", km:2634.1, moonKm:1070412, parent:"jupiter",
   period:0.0195900, rung:"glass", floor:1.5, tint:"#9d9384", dark:"#332f28",
   frequency:8, seed:6373},
  // Galileo's bulk model is ice mixed with rock that includes iron and iron
  // sulfide. Iron is the matching resource already in the Civ catalogue.
  {id:"callisto", name:"Callisto", km:2410.3, moonKm:1882709, parent:"jupiter",
   period:0.0456890, rung:"glass", floor:1.5, tint:"#7c7264", dark:"#2a251f",
   frequency:8, seed:6449, skyResources:["iron"]},

  {id:"saturn",  name:"Saturn",  km:58232,  au:9.58260, period:29.457,
   rung:"eye", floor:3.0, tint:"#e6d3a4", dark:"#5e4d2c", frequency:13, seed:7219,
   giant:true, rings:[1.24, 2.27]},
  // Cassini measured methane and ethane seas: hydrocarbons, represented by
  // the existing oil resource rather than inventing a Titan-only one.
  {id:"titan",    name:"Titan",    km:2574.7, moonKm:1221870, parent:"saturn",
   period:0.0436880, rung:"glass", floor:1.5, tint:"#d9a05a", dark:"#4a3418",
   frequency:8, seed:7307, skyResources:["oil"]},

  {id:"uranus",  name:"Uranus",  km:25362,  au:19.2184, period:84.021,
   rung:"glass", floor:2.4, tint:"#b6e3e6", dark:"#1f5761", frequency:12, seed:8291,
   giant:true, rings:[1.64, 2.00]},
  {id:"neptune", name:"Neptune", km:24622,  au:30.0700, period:164.79,
   rung:"glass", floor:2.4, tint:"#7ba4dd", dark:"#1b3161", frequency:12, seed:9377,
   giant:true},
  {id:"pluto",   name:"Pluto",   km:1188.3, au:39.4820, period:247.94,
   rung:"glass", floor:1.4, tint:"#cbb9a4", dark:"#40372e", frequency:6, seed:1031},
];

// ------------------------------------------------------- the neighbourhood
//
// Every star within about fifty light-years that anybody has a name for, at its
// real distance and in its real direction. `l` and `b` are galactic longitude
// and latitude in degrees and `ly` is the distance: `l` = 0 points at the
// galactic centre, `b` = 0 is the plane of the disc. That is the frame these
// distances are published in, so storing them this way is storing what was
// measured rather than a projection of it.
//
// The roster runs out past the twenty light-years the zoom now stops at, and it
// has to: a destination is a planet *around one of these stars*, and the
// expedition can be aimed at a world forty light-years away. What the stop
// truncates is how far out the camera goes on its own, not what is out there.
//
// `mag` is absolute visual magnitude, used only to decide how brightly a star
// is drawn, and `km` is its radius where it is known. The list is dominated by
// red dwarfs because the real neighbourhood is: of the sixty-odd systems
// inside 16 light-years, over three quarters are M dwarfs and exactly four —
// Sirius, Procyon, Altair and Alpha Centauri A — are brighter than the Sun.
const SKY_STAR_SPECS = [
  {id:"alpha_cen",  name:"Alpha Centauri",   ly:4.37,  l:315.73, b:-0.68,  type:"G2V",  km:854000},
  {id:"barnard",    name:"Barnard's Star",   ly:5.96,  l:31.01,  b:14.06,  type:"M4V",  km:135000},
  {id:"wolf359",    name:"Wolf 359",         ly:7.86,  l:244.09, b:56.11,  type:"M6V",  km:112000},
  {id:"lalande",    name:"Lalande 21185",    ly:8.31,  l:185.14, b:65.39,  type:"M2V",  km:274000},
  {id:"sirius",     name:"Sirius",           ly:8.60,  l:227.23, b:-8.89,  type:"A1V",  km:1191000},
  {id:"luyten726",  name:"Luyten 726-8",     ly:8.73,  l:175.46, b:-75.65, type:"M5V",  km:98000},
  {id:"ross154",    name:"Ross 154",         ly:9.70,  l:11.30,  b:-10.28, type:"M3V",  km:167000},
  {id:"ross248",    name:"Ross 248",         ly:10.30, l:110.00, b:-16.90, type:"M5V",  km:112000},
  {id:"eps_eri",    name:"Epsilon Eridani",  ly:10.48, l:195.84, b:-48.05, type:"K2V",  km:512000},
  {id:"lac9352",    name:"Lacaille 9352",    ly:10.72, l:8.36,   b:-66.01, type:"M1V",  km:328000},
  {id:"ross128",    name:"Ross 128",         ly:11.01, l:270.06, b:59.63,  type:"M4V",  km:141000},
  {id:"ez_aqr",     name:"EZ Aquarii",       ly:11.10, l:47.13,  b:-57.05, type:"M5V",  km:97000},
  {id:"61_cyg",     name:"61 Cygni",         ly:11.40, l:82.31,  b:-5.82,  type:"K5V",  km:466000},
  {id:"procyon",    name:"Procyon",          ly:11.46, l:213.70, b:13.02,  type:"F5IV", km:1440000},
  {id:"struve2398", name:"Struve 2398",      ly:11.53, l:89.29,  b:24.22,  type:"M3V",  km:246000},
  {id:"groom34",    name:"Groombridge 34",   ly:11.62, l:116.66, b:-18.44, type:"M1V",  km:265000},
  {id:"dx_cnc",     name:"DX Cancri",        ly:11.68, l:201.24, b:32.42,  type:"M6V",  km:80000},
  {id:"eps_ind",    name:"Epsilon Indi",     ly:11.87, l:336.19, b:-48.04, type:"K5V",  km:494000},
  {id:"tau_ceti",   name:"Tau Ceti",         ly:11.91, l:173.11, b:-73.44, type:"G8V",  km:552000},
  {id:"gj1061",     name:"GJ 1061",          ly:12.04, l:251.87, b:-34.55, type:"M5V",  km:110000},
  {id:"yz_cet",     name:"YZ Ceti",          ly:12.13, l:170.03, b:-72.06, type:"M4V",  km:117000},
  {id:"luyten",     name:"Luyten's Star",    ly:12.35, l:212.30, b:9.60,   type:"M3V",  km:203000},
  {id:"teegarden",  name:"Teegarden's Star", ly:12.50, l:160.26, b:-16.99, type:"M7V",  km:87000},
  {id:"kapteyn",    name:"Kapteyn's Star",   ly:12.83, l:250.53, b:-36.05, type:"M1V",  km:203000},
  {id:"lac8760",    name:"Lacaille 8760",    ly:12.95, l:5.11,   b:-40.96, type:"M0V",  km:344000},
  {id:"kruger60",   name:"Kruger 60",        ly:13.08, l:109.61, b:7.42,   type:"M3V",  km:174000},
  {id:"ross614",    name:"Ross 614",         ly:13.35, l:212.93, b:-6.37,  type:"M4V",  km:157000},
  {id:"wolf1061",   name:"Wolf 1061",        ly:14.05, l:4.20,   b:13.85,  type:"M3V",  km:212000},
  {id:"van_maanen", name:"Van Maanen's Star",ly:14.07, l:121.90, b:-57.42, type:"DZ",   km:9000},
  {id:"gliese1",    name:"Gliese 1",         ly:14.22, l:315.05, b:-75.94, type:"M2V",  km:265000},
  {id:"tz_ari",     name:"TZ Arietis",       ly:14.60, l:161.16, b:-33.63, type:"M4V",  km:100000},
  {id:"gj1245",     name:"GJ 1245",          ly:14.81, l:71.85,  b:16.60,  type:"M5V",  km:97000},
  {id:"gliese687",  name:"Gliese 687",       ly:14.79, l:98.03,  b:31.20,  type:"M3V",  km:346000},
  {id:"gliese674",  name:"Gliese 674",       ly:14.84, l:337.06, b:-11.65, type:"M3V",  km:246000},
  {id:"gliese876",  name:"Gliese 876",       ly:15.24, l:52.86,  b:-59.58, type:"M4V",  km:250000},
  {id:"groom1618",  name:"Groombridge 1618", ly:15.85, l:175.42, b:43.15,  type:"K7V",  km:430000},
  {id:"gliese832",  name:"Gliese 832",       ly:16.20, l:353.09, b:-42.10, type:"M2V",  km:340000},
  {id:"40_eri",     name:"40 Eridani",       ly:16.33, l:200.79, b:-38.06, type:"K1V",  km:562000},
  {id:"70_oph",     name:"70 Ophiuchi",      ly:16.59, l:29.83,  b:11.35,  type:"K0V",  km:601000},
  {id:"altair",     name:"Altair",           ly:16.73, l:47.74,  b:-8.91,  type:"A7V",  km:1300000},
  {id:"sigma_dra",  name:"Sigma Draconis",   ly:18.80, l:88.60,  b:29.94,  type:"K0V",  km:539000},
  {id:"eta_cas",    name:"Eta Cassiopeiae",  ly:19.32, l:122.53, b:-5.11,  type:"F9V",  km:695000},
  {id:"36_oph",     name:"36 Ophiuchi",      ly:19.50, l:358.32, b:6.87,   type:"K2V",  km:483000},
  {id:"82_eri",     name:"82 Eridani",       ly:19.71, l:234.62, b:-52.02, type:"G8V",  km:640000},
  {id:"delta_pav",  name:"Delta Pavonis",    ly:19.92, l:329.32, b:-25.94, type:"G8IV", km:820000},
  {id:"gliese581",  name:"Gliese 581",       ly:20.42, l:354.40, b:34.00,  type:"M3V",  km:200000},
  {id:"hd219134",   name:"HD 219134",        ly:21.34, l:109.71, b:-14.29, type:"K3V",  km:539000},
  {id:"gliese667",  name:"Gliese 667",       ly:23.62, l:0.06,   b:11.31,  type:"K3V",  km:528000},
  {id:"vega",       name:"Vega",             ly:25.04, l:67.45,  b:19.24,  type:"A0V",  km:1930000},
  {id:"fomalhaut",  name:"Fomalhaut",        ly:25.13, l:20.49,  b:-64.90, type:"A3V",  km:1240000},
  {id:"chi1_ori",   name:"Chi-1 Orionis",    ly:28.26, l:188.53, b:2.10,   type:"G0V",  km:695000},
  {id:"gliese12",   name:"Gliese 12",        ly:39.70, l:79.99,  b:-31.30, type:"M4V",  km:170000},
  {id:"trappist1",  name:"TRAPPIST-1",       ly:40.66, l:69.50,  b:-47.14, type:"M8V",  km:83000},
  {id:"55_cnc",     name:"55 Cancri",        ly:41.06, l:196.40, b:31.60,  type:"K0V",  km:659000},
  {id:"ups_and",    name:"Upsilon Andromedae",ly:44.00,l:132.00, b:-19.00, type:"F8V",  km:1090000},
  {id:"lhs1140",    name:"LHS 1140",         ly:48.93, l:175.10, b:-71.30, type:"M4.5V",km:127000},
  {id:"tau_boo",    name:"Tau Bootis",       ly:51.00, l:358.30, b:73.90,  type:"F7V",  km:986000},
];

// ------------------------------------------------------------ the destination
//
// The expedition is going to a real place. These are the worlds inside fifty
// light-years that are actually argued about as targets — the temperate ones,
// around the stars named above — with the distance the trip really is and the
// thing that is really wrong with each of them.
//
// `radius` is the planet's own radius in Earths, `hz` is a plain grade for how
// habitable it is thought to be, and `note` is the catch. There is a genuine
// trade-off in this list and it is the trade-off the field actually has: the
// nearest worlds are around flare stars and tidally locked, and the calmest
// star with a temperate planet is nearly five times further away.
const SKY_TARGET_SPECS = [
  {id:"proxima_b",  name:"Proxima Centauri b", star:"alpha_cen", ly:4.24,  radius:1.03,
   hz:"marginal", tint:"#b08a6a", dark:"#3a2a1e", frequency:11, seed:4241,
   note:"Earth-mass, in the temperate band, and one stellar flare from bare rock."},
  {id:"tau_ceti_e", name:"Tau Ceti e",         star:"tau_ceti",  ly:11.91, radius:1.81,
   hz:"marginal", tint:"#c9a06a", dark:"#3d2c18", frequency:12, seed:1191,
   note:"A quiet Sun-like star, but the inner edge of the band and a debris disc."},
  {id:"gj273_b",    name:"Luyten's Star b",    star:"luyten",    ly:12.35, radius:1.51,
   hz:"good",     tint:"#7fae8e", dark:"#20402f", frequency:12, seed:1235,
   note:"A super-Earth in the band around one of the calmer red dwarfs."},
  {id:"teegarden_b",name:"Teegarden's Star b", star:"teegarden", ly:12.50, radius:1.04,
   hz:"good",     tint:"#8fb083", dark:"#26402a", frequency:11, seed:1250,
   note:"The best Earth-similarity score on the list, around a very old, very quiet star."},
  {id:"wolf1061_c", name:"Wolf 1061 c",        star:"wolf1061",  ly:14.05, radius:1.66,
   hz:"marginal", tint:"#b6a072", dark:"#39301c", frequency:12, seed:1405,
   note:"In the band, probably tidally locked, probably a thick atmosphere."},
  {id:"hd20794_d",  name:"82 Eridani d",       star:"82_eri",    ly:19.71, radius:1.55,
   hz:"good",     tint:"#79a691", dark:"#1f3d33", frequency:12, seed:1971,
   note:"A Sun-like star with a temperate super-Earth, confirmed only in 2025."},
  {id:"gj667_cc",   name:"Gliese 667 Cc",      star:"gliese667", ly:23.62, radius:1.54,
   hz:"good",     tint:"#84ab7e", dark:"#243d26", frequency:12, seed:2362,
   note:"A super-Earth in the band of a triple system: three suns in its sky."},
  {id:"gliese12_b", name:"Gliese 12 b",        star:"gliese12",  ly:39.70, radius:0.96,
   hz:"marginal", tint:"#c2a98a", dark:"#3b3226", frequency:11, seed:3970,
   note:"Earth-sized and temperate, and it may have no atmosphere left at all."},
  {id:"trappist1_e",name:"TRAPPIST-1 e",       star:"trappist1", ly:40.66, radius:0.92,
   hz:"good",     tint:"#6fa2a8", dark:"#1d3b41", frequency:11, seed:4066,
   note:"One of seven, three of them temperate: a whole system to settle, not a world."},
  {id:"lhs1140_b",  name:"LHS 1140 b",         star:"lhs1140",   ly:48.93, radius:1.73,
   hz:"best",     tint:"#4f9fb0", dark:"#123a45", frequency:14, seed:4893,
   note:"The strongest candidate anywhere: a temperate super-Earth that may be an ocean."},
];

// ---------------------------------------------------------- whose sky this is
//
// Everything above is the real Sun's own system and the real stars round it:
// that Moon is the Earth's and that Mars is the one sixty million kilometres
// from it. So it stands over a map that *is* the Earth, and over no other. A
// rolled world (Continents, Pangaea, a mirror planet, a tetrahedron) is not
// the third planet of that system and is not handed it. Its sky holds what its
// own civilizations have put up there and nothing else, which is also every
// body, orbit, star and tiling in this catalogue that the client then never
// places, tiles or draws. The map script decides, as the server reports it
// (`map.script`); `tools/test_web_assets.py` holds this list to the scripts
// `MapScript::is_fixed_geography` names in `src/setup.rs`.
const SKY_SOLAR_SYSTEM_SCRIPTS = new Set(["earth", "true_start_earth"]);
function skyHasSolarSystem(st = state) {
  return !st || SKY_SOLAR_SYSTEM_SCRIPTS.has(st.map?.script);
}
// A world alone: known to be round, with nothing else out there to look at.
// Three things follow from there being nowhere else to go, and each is asked
// here rather than argued again where it is used. The way about the sky stays
// down (`skyNavAvailable`). A pointer on the world always means that spot on it
// and never *go there*, so a zoom leans in and does not travel (`skyWorldGrab`).
// And the world is what the camera is looking at however small it is drawn, so
// a drag turns it at every zoom where on the real Earth, below `SKY_SURFACE`, a
// drag moves the camera off through the system (`skyFocusBody`).
function skyAlone(st = state) { return skyRung(st) === "alone"; }
function skyIsPlace(body, drawn) {
  return drawn >= SKY_SURFACE || (body.id === "earth" && skyAlone());
}
// How far back from a world alone the camera goes, as the radius it is drawn at
// there. This is the coin: a little over `SKY_MARKERS`, so cities and armies are
// still marked on it at the stop, and about the floor every globe had before
// there was a sky to cross. The stars are fully up by here (`skyDepth`), so the
// far end of the zoom is the whole world, its satellites and the dark.
const SKY_ALONE_STOP = 64;
// The radius at which the sky is fully open (`skyDepth`): a marble among
// others under the real sky, and its own far stop for a world alone.
function skyOpenRadius() { return skyAlone() ? SKY_ALONE_STOP : 26; }
// That stop as a shot, in the form every other shot out here takes: centred on
// home, reaching far enough that the world is drawn `SKY_ALONE_STOP` across the
// half. On a stage too small for that it still leaves the world a fifth of the
// frame clear either side.
function skyAloneFrame() {
  const inside = skyFramedBox();
  return {x:0, y:0, reach:Math.max(1.25,
    Math.min(inside.width, inside.height) / (2 * SKY_ALONE_STOP))};
}

// ── Colour arithmetic ──────────────────────────────────────────────────────
// Every pure function of a colour the renderer has: nothing below reads the
// game, the canvas or the page, which is what lets it stand ahead of app.js.
// Carved out when the standings row's wash arrived, because app.js stood 42
// lines under the ceiling tools/test_web_assets.py holds it to.

// sRGB-weighted lightness. Only ever used to sort a pair of jersey colours, so
// the gamma-correct version would not change an answer.
function lightness(hex) {
  if (typeof hex !== "string" || hex[0] !== "#" || hex.length !== 7) return 0.5;
  const cache = lightness._c || (lightness._c = new Map());
  let hit = cache.get(hex);
  if (hit !== undefined) return hit;
  const n = parseInt(hex.slice(1), 16);
  hit = (0.2126 * ((n >> 16) & 255) + 0.7152 * ((n >> 8) & 255)
         + 0.0722 * (n & 255)) / 255;
  if (cache.size > 256) cache.clear();
  cache.set(hex, hit);
  return hit;
}

function shade(hex, f) {
  const cache = shade._c || (shade._c = new Map());
  const k = hex + "|" + f;
  let hit = cache.get(k);
  if (hit !== undefined) return hit;
  const n = parseInt(hex.slice(1), 16);
  let r = (n >> 16) & 255, g = (n >> 8) & 255, b = n & 255;
  r = Math.min(255, Math.max(0, Math.round(r * f)));
  g = Math.min(255, Math.max(0, Math.round(g * f)));
  b = Math.min(255, Math.max(0, Math.round(b * f)));
  hit = "rgb(" + r + "," + g + "," + b + ")";
  if (cache.size > 512) cache.clear();
  cache.set(k, hit);
  return hit;
}

// Compact color helpers for strategic map symbols.
function rgbOf(col) {
  const cache = rgbOf._c || (rgbOf._c = new Map());
  let hit = cache.get(col);
  if (hit !== undefined) return hit;
  if (col[0] === "#") {
    const n = parseInt(col.slice(1), 16);
    hit = col.length >= 7
      ? [(n >> 16) & 255, (n >> 8) & 255, n & 255]
      : [((n >> 8) & 15) * 17, ((n >> 4) & 15) * 17, (n & 15) * 17];
  } else {
    const m = col.match(/[\d.]+/g) || ["0", "0", "0"];
    hit = [+m[0], +m[1], +m[2]];
  }
  if (cache.size > 512) cache.clear();
  cache.set(col, hit);
  return hit;
}
const clamp255 = v => v < 0 ? 0 : v > 255 ? 255 : Math.round(v);
// Value with hue: f > 1 walks the colour into sunlight, f < 1 into skylight.
function tone(col, f, a) {
  const cache = tone._c || (tone._c = new Map());
  const k = a === undefined ? `${col}|${f}` : `${col}|${f}|${a}`;
  let hit = cache.get(k);
  if (hit !== undefined) return hit;
  const [r, g, b] = rgbOf(col);
  const warm = Math.max(0, f - 1), cool = Math.max(0, 1 - f);
  const r2 = clamp255(r * f + warm * 54 - cool * 12);
  const g2 = clamp255(g * f + warm * 40 + cool * 3);
  const b2 = clamp255(b * f + warm * 9 + cool * 34);
  hit = a === undefined ? `rgb(${r2},${g2},${b2})` : `rgba(${r2},${g2},${b2},${a})`;
  if (cache.size > 512) cache.clear();
  cache.set(k, hit);
  return hit;
}
function litBase(col) {
  const cache = litBase._c || (litBase._c = new Map());
  let hit = cache.get(col);
  if (hit !== undefined) return hit;
  const [r, g, b] = rgbOf(col);
  const lum = (r * .3 + g * .59 + b * .11) / 255;
  if (lum >= .3) hit = col;
  else {
    const t = Math.min(.62, (.3 - lum) * 2.4);
    hit = `rgb(${clamp255(r + (96 - r) * t)},${clamp255(g + (104 - g) * t)},${clamp255(b + (116 - b) * t)})`;
  }
  if (cache.size > 256) cache.clear();
  cache.set(col, hit);
  return hit;
}
function clothMat(col) { return col; }
function metalMat(col) { return col; }
function matteMat(col) { return col; }
function ballMat(col) { return col; }
// A rim is skylight grazing an edge, not a brighter version of the object. Its
// first form was `tone(col, 1.75)`, which on a purple tunic is hot magenta —
// every figure wore a neon outline, which is precisely the opposite of what a
// rim is for. Mix the material toward the colour of the sky instead.
function skyRim(col) {
  const cache = skyRim._c || (skyRim._c = new Map());
  let hit = cache.get(col);
  if (hit !== undefined) return hit;
  const [r, g, b] = rgbOf(litBase(col));
  const t = .56;
  hit = `rgb(${clamp255(r + (208 - r) * t)},${clamp255(g + (226 - g) * t)},${clamp255(b + (248 - b) * t)})`;
  if (cache.size > 256) cache.clear();
  cache.set(col, hit);
  return hit;
}

// Positive amounts mix a district color toward white, negative toward black.
// Symbols and building marks share the same ink. The darkest districts
// use the light end of the range.
function districtShade(color, amount) {
  const cache = districtShade._c || (districtShade._c = new Map());
  const k = `${color}|${amount}`;
  let hit = cache.get(k);
  if (hit !== undefined) return hit;
  const [r, g, b] = rgbOf(color);
  const target = amount < 0 ? 0 : 255, weight = Math.abs(amount), keep = 1 - weight;
  hit = `rgb(${Math.round(r * keep + target * weight)},${Math.round(g * keep + target * weight)},${Math.round(b * keep + target * weight)})`;
  if (cache.size > 512) cache.clear();
  cache.set(k, hit);
  return hit;
}

// A colour at an alpha. `shade` returns an opaque `rgb()` and the tables above
// hold hex, and both get faded out here, so this takes either. Handing a hex
// parser an `rgb(...)` string silently yields NaN and a fill of nothing, which
// is a blank ring rather than an error.
function skyAlpha(colour, a) {
  const cache = skyAlpha._c || (skyAlpha._c = new Map());
  const k = `${colour}|${a}`;
  let hit = cache.get(k);
  if (hit !== undefined) return hit;
  if (colour[0] === "#") {
    const n = parseInt(colour.slice(1), 16);
    hit = `rgba(${(n >> 16) & 255},${(n >> 8) & 255},${n & 255},${a})`;
  } else {
    const parts = colour.match(/-?\d+(\.\d+)?/g) || [0, 0, 0];
    hit = `rgba(${parts[0]},${parts[1]},${parts[2]},${a})`;
  }
  if (cache.size > 512) cache.clear();
  cache.set(k, hit);
  return hit;
}

// ── The standings row's colours ─────────────────────────────────────────────
// A standings row wears its civilization's colour from edge to edge, so the
// eye can follow one empire while the table re-sorts under it. The same row
// carries a dozen figures that are each coloured by what they count, and a
// figure in its own hue only reads on a dark ground: pink tourism on Scythia's
// orange, or gold on Portugal's white, is a smear. So the row has two grounds.
// The identity cells stand on the jersey itself, in one ink; everything after
// them stands on the jersey's WASH — the same hue taken down to a deep shade.
//
// The wash is made in OKLab, where lightness means what the eye sees: a plain
// mix with black leaves yellow three times as bright as blue. Lightness is
// squeezed into a narrow dark band rather than pinned to one value, so the
// three reds of the palette (#e57574, #ca1415, #780001) stay three shades, and
// the band's top is where the dimmest text a row holds still clears 4.5:1.
const HUD_ROW_WASH_FLOOR = .23, HUD_ROW_WASH_SPAN = .12, HUD_ROW_WASH_CHROMA = .62;
const srgbLinear = v => (v /= 255) <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4;
const srgbByte = v => Math.round(255 * (v <= .0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - .055));
const hudRowWashes = new Map();
function hudRowWash(col) {
  const known = hudRowWashes.get(col);
  if (known) return known;
  const [r, g, b] = rgbOf(col).map(srgbLinear);
  const l = Math.cbrt(.4122214708 * r + .5363325363 * g + .0514459929 * b);
  const m = Math.cbrt(.2119034982 * r + .6806995451 * g + .1073969566 * b);
  const s = Math.cbrt(.0883024619 * r + .2817188376 * g + .6299787005 * b);
  const light = HUD_ROW_WASH_FLOOR
    + HUD_ROW_WASH_SPAN * (.2104542553 * l + .793617785 * m - .0040720468 * s);
  const a = 1.9779984951 * l - 2.428592205 * m + .4505937099 * s;
  const bee = .0259040371 * l + .7827717662 * m - .808675766 * s;
  // A deep yellow or aqua cannot be as vivid as a deep blue: give up chroma,
  // never hue or lightness, until the shade is one a screen can show.
  let out = [0, 0, 0];
  for (let keep = HUD_ROW_WASH_CHROMA, tries = 0; tries < 40; keep *= .94, tries++) {
    const l3 = (light + .3963377774 * a * keep + .2158037573 * bee * keep) ** 3;
    const m3 = (light - .1055613458 * a * keep - .0638541728 * bee * keep) ** 3;
    const s3 = (light - .0894841775 * a * keep - 1.291485548 * bee * keep) ** 3;
    out = [4.0767416621 * l3 - 3.3077115913 * m3 + .2309699292 * s3,
           -1.2684380046 * l3 + 2.6097574011 * m3 - .3413193965 * s3,
           -.0041960863 * l3 - .7034186147 * m3 + 1.707614701 * s3];
    if (out.every(v => v >= -1e-4 && v <= 1 + 1e-4)) break;
  }
  const wash = "#" + out.map(v => srgbByte(Math.min(1, Math.max(0, v)))
    .toString(16).padStart(2, "0")).join("");
  hudRowWashes.set(col, wash);
  return wash;
}
// WCAG contrast between two colours, 1 (none) to 21 (black on white).
function contrastRatio(one, other) {
  const [a, b] = [one, other].map(col => {
    const [r, g, bl] = rgbOf(col).map(srgbLinear);
    return .2126 * r + .7152 * g + .0722 * bl;
  });
  return (Math.max(a, b) + .05) / (Math.min(a, b) + .05);
}

// ── The leaders of the player HUD's columns ───────────────────────────────
// Each column from Elo rightward marks its highest value (operator
// 2026-11-26: "for each from elo right or so in player hud, lets highlight
// the highest value in the col. to give a quick sense of the rough eladers
// in each col nonzero ties can all highlight. zero ties can have no
// highlight"). These are the figures among the identity facts; the stat
// columns past them (Cities to Score) always took part. Plan, Closest
// victory and Age are words or a road, not amounts, so they have no highest.
const PLAYER_HUD_LEADER_FACTS = ["elo", "elo_delta", "win_start", "win_delta", "win"];
// The highest value of each column over the rows given, which `valueOf(row)`
// lists as [column, value] pairs. A column whose highest is zero, or that
// no row has a value in, has no entry, so none of its cells is marked.
function playerHudColumnHighs(rows, valueOf) {
  const highs = new Map();
  for (const row of rows) for (const [key, value] of valueOf(row))
    if (Number.isFinite(value) && !(highs.get(key) >= value)) highs.set(key, value);
  for (const [key, value] of highs) if (value === 0) highs.delete(key);
  return highs;
}

// ---------------------------------------------------------------- sea ice
// Carved out of app.js on 2026-12-08, when that script reached the
// 40,000-line mark `tools/test_web_assets.py` keeps. Nothing here runs at
// load: the renderer calls these from its ground passes, by which time every
// name they read (`cx`, `cam`, `S`, `TMAP`, `hash2`, `corner`, `hexXY`) is
// declared. Each function is strict, as the script it came from is.
//
// Sea ice is ground, not an icon. Each tile carries one sheet that runs right
// up to the shared edge wherever the tile across it is ice too, so a field of
// ice is one field, and draws back into a ragged front, with the odd floe
// adrift in the gap, wherever open water or a coast begins.
//
// `corners` go round the cell. `linked[side]` says the tile across the side
// from corners[side] to corners[side + 1] is ice (or is not on the chart, so
// the cap runs off the edge of the world instead of stopping short of it).
// `share[side]` is a number in [0, 1) that every cell meeting at corners[side]
// works out alike: two sheets leave their shared edge at the same point.
function iceSheetGeometry(corners, centre, linked, share, q, r, detail) {
  "use strict";
  const n = corners.length;
  const mix = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
  const rnd = (side, salt) =>
    hash2(q * 53 + side * 7 + salt * 131, r * 59 + side * 13 + salt * 17);
  // Where the outline passes each corner.
  const turn = [];
  for (let side = 0; side < n; side++) {
    const before = (side + n - 1) % n;
    if (linked[before] && linked[side]) turn.push(corners[side]);
    else if (!linked[before] && !linked[side])
      turn.push(mix(corners[side], centre, .13 + .11 * rnd(side, 1)));
    else
      turn.push(mix(corners[side], corners[linked[before] ? before : (side + 1) % n],
                    .10 + .22 * share[side]));
  }
  const sheet = [], fronts = [], floes = [], cracks = [];
  for (let side = 0; side < n; side++) {
    const next = (side + 1) % n;
    sheet.push(turn[side]);
    if (linked[side]) continue;
    const a = corners[side], b = corners[next];
    let depth = .07, ragged = .11;
    if (detail && rnd(side, 2) < .42) {
      // A piece that has come away from this front. It keeps inside its own
      // tile: the one across the edge may be land.
      const mid = mix(a, b, .5);
      const ex = b[0] - a[0], ey = b[1] - a[1];
      const ix = centre[0] - mid[0], iy = centre[1] - mid[1];
      const inset = .17 + .03 * rnd(side, 8);
      const along = .13 + .05 * rnd(side, 9), across = .09 + .03 * rnd(side, 10);
      const base = mix(a, b, .42 + .16 * rnd(side, 7));
      const fx = base[0] + ix * inset, fy = base[1] + iy * inset;
      const spin = rnd(side, 11) * 6.283;
      const floe = [];
      for (let i = 0; i < 5; i++) {
        const angle = spin + i * 1.2566 + (rnd(side, 12 + i) - .5) * .5;
        const reach = .78 + .3 * rnd(side, 17 + i);
        const u = along * Math.cos(angle) * reach, v = across * Math.sin(angle) * reach;
        floe.push([fx + ex * u + ix * v, fy + ey * u + iy * v]);
      }
      floes.push(floe);
      depth = inset + across + .06; ragged = .05;
    }
    const front = [turn[side]];
    for (const [t, salt] of [[.36, 3], [.68, 4]]) {
      const point = mix(mix(a, b, t + (rnd(side, salt) - .5) * .14), centre,
                        depth + ragged * rnd(side, salt + 2));
      sheet.push(point); front.push(point);
    }
    front.push(turn[next]);
    fronts.push(front);
  }
  if (detail) {
    // On some tiles a pressure crack: across the middle with one slight
    // kink, well inside the sheet whatever its front does.
    if (rnd(0, 30) < .55) {
      const from = Math.floor(rnd(0, 31) * n);
      cracks.push([
        mix(centre, corners[from], .2 + .25 * rnd(0, 32)),
        mix(centre, corners[(from + 1 + Math.floor(rnd(0, 33) * 2)) % n], .03 + .1 * rnd(0, 34)),
        mix(centre, corners[(from + Math.ceil(n / 2)) % n], .2 + .25 * rnd(0, 35)),
      ]);
    }
  }
  return {sheet, fronts, floes, cracks};
}

// Paints sheets of `{shape, unit, alpha}`: `unit` is the cell's inradius, which
// every line weight follows, and `alpha` its presence under fog. Sheets of one
// size and presence go down as one path, and every shelf goes down before any
// sheet, so no tile's ice is washed by its neighbour's water line.
function paintIceSheets(sheets) {
  "use strict";
  if (!sheets.length) return;
  const groups = new Map();
  for (const sheet of sheets) {
    const groupKey = `${sheet.unit}:${sheet.alpha}`;
    let group = groups.get(groupKey);
    if (!group) groups.set(groupKey, group = {unit:sheet.unit, alpha:sheet.alpha, shapes:[]});
    group.shapes.push(sheet.shape);
  }
  // Closed by a line back to its start: with round ends and joins that inks what
  // `closePath` does, which takes longer the more shapes a path has (`appendHexPath`).
  const trace = (points, close) => {
    cx.moveTo(points[0][0], points[0][1]);
    for (let i = 1; i < points.length; i++) cx.lineTo(points[i][0], points[i][1]);
    if (close) cx.lineTo(points[0][0], points[0][1]);
  };
  cx.save();
  cx.lineJoin = "round"; cx.lineCap = "round";
  const presence = cx.globalAlpha;
  // The shelf under the water line, round every front and floe.
  cx.strokeStyle = "#a9d7e6";
  for (const {unit, alpha, shapes} of groups.values()) {
    if (unit < 6) continue;
    cx.globalAlpha = presence * alpha * .42;
    cx.lineWidth = unit * .2;
    cx.beginPath();
    for (const shape of shapes) {
      for (const front of shape.fronts) trace(front, false);
      for (const floe of shape.floes) trace(floe, true);
    }
    cx.stroke();
  }
  for (const {unit, alpha, shapes} of groups.values()) {
    cx.globalAlpha = presence * alpha;
    cx.beginPath();
    for (const shape of shapes) trace(shape.sheet, true);
    cx.fillStyle = "#e2f0f4"; cx.fill();
    if (!unit) continue;  // A tiny projected cell takes only the fill.
    // Half a pixel over each shared edge: two sheets close without a hairline
    // of sea between them.
    cx.strokeStyle = "#e2f0f4"; cx.lineWidth = .9; cx.stroke();
    if (unit < 6) continue;
    cx.beginPath();
    for (const shape of shapes) for (const crack of shape.cracks) trace(crack, false);
    cx.strokeStyle = "#cbe1e9"; cx.lineWidth = Math.max(.6, unit * .03); cx.stroke();
    cx.beginPath();
    for (const shape of shapes) for (const front of shape.fronts) trace(front, false);
    cx.strokeStyle = "#7db3c5"; cx.lineWidth = Math.max(.8, unit * .05); cx.stroke();
    cx.beginPath();
    for (const shape of shapes) for (const floe of shape.floes) trace(floe, true);
    cx.fillStyle = "#edf6f9"; cx.fill();
    cx.lineWidth = Math.max(.7, unit * .04); cx.stroke();
  }
  cx.restore();
}

const FLAT_ICE_SHEET_CACHE = new WeakMap();
function drawFlatIceSheets(tiles) {
  "use strict";
  const sheets = [];
  const unit = S * SQ3 / 2;
  const detail = cam.scale * S >= 9;
  for (const t of tiles) {
    if (t.feature !== "ice") continue;
    const [x, y0] = hexXY(t.pos[0], t.pos[1]);
    const y = y0 - elev(t);
    let mask = 0;
    const linked = [], around = new Array(6);
    for (let side = 0; side < 6; side++) {
      // Side `side` runs from corner `side` to the next; DIRS goes round the
      // other way (EDGE_CORNERS).
      const d = DIRS[(6 - side) % 6];
      const at = canonPos([t.pos[0] + d[0], t.pos[1] + d[1]]);
      around[side] = at;
      const neighbor = TMAP.get(key(at));
      linked.push(!neighbor || neighbor.feature === "ice");
      if (linked[side]) mask |= 1 << side;
    }
    const cached = FLAT_ICE_SHEET_CACHE.get(t);
    if (cached && cached.mask === mask && cached.detail === detail &&
        cached.x === x && cached.y === y) {
      sheets.push({shape:cached.shape, unit, alpha:1});
      continue;
    }
    const corners = new Array(6), share = new Array(6);
    for (let side = 0; side < 6; side++) {
      corners[side] = corner(x, y, S, side);
      const a = around[(side + 5) % 6], b = around[side];
      share[side] = hash2(t.pos[0] + a[0] + b[0], t.pos[1] + a[1] + b[1]);
    }
    const shape = iceSheetGeometry(corners, [x, y], linked, share,
                                   t.pos[0], t.pos[1], detail);
    FLAT_ICE_SHEET_CACHE.set(t, {mask, detail, x, y, shape});
    sheets.push({shape, unit, alpha:1});
  }
  paintIceSheets(sheets);
}

// ── The globe's programs, ready before its first world ─────────────────────
//
// The whole globe is drawn by two programs (`drawPlanetGpuMap`, app.js). The
// browser compiles a program when it is linked, and the graphics driver makes
// the rest of it at the first draw that uses it. On a 4 GB laptop that was
// 180 to 300 ms and then 160 to 270 more, and the first world's frame waited
// for both (docs/VIEWER_SMOOTHNESS.md, "The globe's programs are ready before
// its first world"). This is the first script the page runs and app.js, two
// megabytes of it, is still on its way: so the globe's own graphics surface is
// made here, both programs are linked on it and each draws one pixel nobody
// sees. `createPlanetGpu` takes the surface over with all of that done.
// The whole known globe's ground is drawn on the GPU (`drawPlanetGpuMap`)
// wherever a real graphics processor answers. `?map=canvas` keeps the Canvas
// painter, for a comparison or for a machine that draws the other one wrong.
const PLANET_GPU_MAP = (() => {
  try { return new URLSearchParams(location.search).get("map") !== "canvas"; }
  catch (_) { return true; }
})();
function planetGpuContextOptions(antialias) {
  return {
    alpha: false, antialias, depth: true, stencil: false,
    preserveDrawingBuffer: false, desynchronized: false,
    powerPreference: "high-performance", failIfMajorPerformanceCaveat: true,
  };
}

const PLANET_GPU_MAP_GROUND_VS = `#version 300 es
precision highp float;
in vec2 aTemplate;
in vec3 iCenter;
in vec3 iC0;
in vec3 iC1;
in vec3 iC2;
in vec3 iC3;
in vec3 iC4;
in vec3 iC5;
in vec4 iGround;
in vec4 iMark;
uniform vec3 uOut;
uniform vec3 uRight;
uniform vec3 uUp;
uniform vec2 uCenter;
uniform vec2 uViewport;
uniform float uRadius;
uniform float uRadiusCss;
uniform float uBleed;
uniform float uMarksOn;
uniform float uMarkTexels;
uniform float uMarkSlot;
uniform float uMarkInradius;
uniform float uSheet;
uniform float uBehind;
out vec3 vPosition;
flat out vec3 vGround;
out vec2 vMarkUv;
flat out vec3 vMarkSlot;
flat out vec4 vLens;
// Canvas screen axes in sphere units: x right, y down. On a chart the angle
// from the middle of the sheet is laid down as a length, as planetProject does.
vec2 screenOf(vec3 p) {
  vec2 at = vec2(dot(p, uRight), -dot(p, uUp));
  float away = length(at);
  return uSheet > .5 && away > 1e-5 ? at * (atan(away, dot(p, uOut)) / away) : at;
}
void main() {
  vec3 corners[6] = vec3[6](iC0, iC1, iC2, iC3, iC4, iC5);
  int side = int(aTemplate.x + .5);
  int which = int(aTemplate.y + .5);
  vec3 p = which == 0 ? iCenter : corners[which == 1 ? side : (side + 1) % 6];
  vGround = vec3(0.);
  vMarkUv = vec2(0.);
  vMarkSlot = vec3(0.);
  // A lens tints the finished tile: its colour in one number, then how strongly.
  vLens = vec4(floor(vec3(iMark.z / 65536., mod(iMark.z, 65536.) / 256., mod(iMark.z, 256.))) / 255., iMark.w);
  float facing = dot(iCenter, uOut);
  // planetCells drops a cell whose centre has turned this far away.
  if (iGround.a < -.5 || facing <= uBehind) {
    vPosition = p;
    gl_Position = vec4(0., 0., 2., 1.);
    return;
  }
  vec2 here = screenOf(p);
  vec2 centre = screenOf(iCenter);
  // A corner behind the horizon is pushed out to the limb, as
  // planetCellGeometry pushes it, and sampled there.
  if (uSheet < .5 && which != 0 && dot(p, uOut) < 0.) {
    here /= max(length(here), 1e-9);
    p = uRight * here.x - uUp * here.y;
  }
  vec2 pixel = uCenter + vec2(here.x, -here.y) * uRadius;
  // The Canvas fills each cell .8px proud of its outline, far cells first, so
  // a nearer cell overlaps its neighbour: grow the corners the same way and
  // let depth be the cell centre's, not the facet's. The projection is
  // linear, so the sampled point grows about the centre by the same factor.
  vec2 centrePixel = uCenter + vec2(centre.x, -centre.y) * uRadius;
  if (which != 0) {
    vec2 out2 = pixel - centrePixel;
    float span = max(length(out2), 1e-6);
    float grow = (span + uBleed) / span;
    pixel = centrePixel + out2 * grow;
    p = iCenter + (p - iCenter) * grow;
  }
  vPosition = p;
  // This vertex's offset from the cell centre in Canvas pixels, y down.
  vec2 offset = (pixel - centrePixel) * vec2(1., -1.) * (uRadiusCss / uRadius);
  gl_Position = vec4(pixel / uViewport * 2. - 1., -facing * .999, 1.);
  vGround = iGround.rgb * (iGround.a > .5 ? (uSheet > .5 ? 1. : .70 + .34 * max(0., facing)) : .30);
  if (uMarksOn < .5 || iMark.x < 0.) return;
  // planetCellInradius over the projected face, corners behind the horizon
  // pushed out to the limb as planetCellGeometry pushes them.
  vec2 ring[6];
  for (int k = 0; k < 6; k++) {
    vec2 q = screenOf(corners[k]);
    if (uSheet < .5 && dot(corners[k], uOut) < 0.) q /= max(length(q), 1e-9);
    ring[k] = q;
  }
  float inradius = 1e9;
  for (int k = 0; k < 6; k++) {
    vec2 a = ring[k];
    vec2 e = ring[(k + 1) % 6] - a;
    float span = length(e);
    if (span * uRadiusCss < 1e-6) continue;
    inradius = min(inradius, abs((a.x - centre.x) * e.y - (a.y - centre.y) * e.x) / span);
  }
  inradius *= uRadiusCss;
  if (inradius < 2. || inradius > 1e8) return;
  float scale = inradius / uMarkInradius;
  vMarkUv = iMark.xy + .5 * uMarkSlot + offset / scale * uMarkTexels;
  // Out of sight a mark is as faint as planetStrategicAlpha makes one there.
  vMarkSlot = vec3(iMark.xy, iGround.a > .5 ? 1. : .52);
}`;

// The squares of a zoomed-in ground: so many texels a side on their sheet, of
// which so many round the edge repeat what lies past it, for the filter.
const PLANET_GPU_CLOSE_SLOT = 512, PLANET_GPU_CLOSE_GUTTER = 4, PLANET_GPU_CLOSE_PITCH = PLANET_GPU_CLOSE_SLOT - 2 * PLANET_GPU_CLOSE_GUTTER;
const PLANET_GPU_MAP_GROUND_FS = `#version 300 es
precision highp float;
const float CLOSE_SLOT = ${PLANET_GPU_CLOSE_SLOT}., CLOSE_GUTTER = ${PLANET_GPU_CLOSE_GUTTER}., CLOSE_PITCH = ${PLANET_GPU_CLOSE_PITCH}.;
in vec3 vPosition;
flat in vec3 vGround;
in vec2 vMarkUv;
flat in vec3 vMarkSlot;
flat in vec4 vLens;
uniform vec3 uOut;
uniform float uSheet;
uniform samplerCube uLines;
uniform sampler2D uMarks;
uniform float uMarkSlot;
uniform float uMarkAtlas;
uniform float uInk;
uniform float uClose;
uniform float uCloseSide;
uniform vec2 uCloseSheet;
uniform sampler2D uClosePlaces;
uniform sampler2D uCloseInk;
out vec4 fragColor;
// The bake stores each face equi-angularly: its texel for a direction sits at
// 4/pi * atan of that direction's ordinary cube-map coordinate.
vec3 equiangular(vec3 d) {
  vec3 a = abs(d);
  const float k = 1.2732395447351628;
  if (a.x >= a.y && a.x >= a.z)
    return vec3(d.x, a.x * k * atan(d.y / a.x), a.x * k * atan(d.z / a.x));
  if (a.y >= a.z)
    return vec3(a.y * k * atan(d.x / a.y), d.y, a.y * k * atan(d.z / a.y));
  return vec3(a.z * k * atan(d.x / a.z), a.z * k * atan(d.y / a.z), d.z);
}
// Zoomed in, only the squares on the stage are kept, on one sheet, and
// uClosePlaces says where on it each is ("Zoomed in, only the squares on the
// stage are kept", app_setup.js). The faces are planetGpuMapFaceCoords's.
vec4 closeInk(vec3 n) {
  vec3 a = abs(n), m;
  float face;
  if (a.x >= a.y && a.x >= a.z) { face = n.x > 0. ? 0. : 1.; m = n.x > 0. ? vec3(n.x, -n.z, -n.y) : vec3(-n.x, n.z, -n.y); }
  else if (a.y >= a.z) { face = n.y > 0. ? 2. : 3.; m = n.y > 0. ? vec3(n.y, n.x, n.z) : vec3(-n.y, n.x, -n.z); }
  else { face = n.z > 0. ? 4. : 5.; m = n.z > 0. ? vec3(n.z, n.x, -n.y) : vec3(-n.z, -n.x, -n.y); }
  float texels = max(length(dFdx(n)), length(dFdy(n))) * uCloseSide * CLOSE_PITCH * .6366197723675814;
  vec2 at = (atan(m.yz / m.x) * .6366197723675814 + .5) * uCloseSide;
  vec2 square = clamp(floor(at), vec2(0.), vec2(uCloseSide - 1.));
  vec4 place = texelFetch(uClosePlaces, ivec2(int(square.x + face * uCloseSide), int(square.y)), 0);
  if (place.a < .5) return vec4(0.);
  vec2 texel = floor(place.xy * 255. + .5) * CLOSE_SLOT + CLOSE_GUTTER + (at - square) * CLOSE_PITCH;
  return textureLod(uCloseInk, texel / uCloseSheet, clamp(log2(max(texels, 1e-6)) - 1., 0., 2.));
}
void main() {
  vec3 n = normalize(vPosition);
  if (uSheet < .5 && dot(n, uOut) < -.002) discard;
  vec3 colour = vGround;
  if (uInk > .5) {
    vec4 ink = uClose > .5 ? closeInk(n) : texture(uLines, equiangular(n), -1.);
    colour = colour * (1. - ink.a) + ink.rgb;
  }
  vec2 markUv = vMarkUv / uMarkAtlas;
  vec2 markDx = dFdx(markUv) * .5, markDy = dFdy(markUv) * .5;
  if (vMarkSlot.z > 0.) {
    vec2 inside = vMarkUv - vMarkSlot.xy;
    if (inside.x >= 1. && inside.y >= 1. && inside.x <= uMarkSlot - 1. && inside.y <= uMarkSlot - 1.) {
      vec4 mark = textureGrad(uMarks, markUv, markDx, markDy) * vMarkSlot.z;
      colour = colour * (1. - mark.a) + mark.rgb;
    }
  }
  fragColor = vec4(mix(colour, vLens.rgb, vLens.a), 1.);
}`;

const PLANET_GPU_MAP_OCEAN_VS = `#version 300 es
precision highp float;
in vec2 aCorner;
uniform vec2 uCenter;
uniform vec2 uViewport;
uniform float uRadius;
void main() {
  vec2 pixel = uCenter + aCorner * (uRadius + 2.);
  gl_Position = vec4(pixel / uViewport * 2. - 1., .999, 1.);
}`;

// The Canvas ocean is createRadialGradient(centre - (.32r, .36r), .05r,
// centre, r): this is that two-circle gradient, solved per pixel.
const PLANET_GPU_MAP_OCEAN_FS = `#version 300 es
precision highp float;
uniform vec2 uCenter;
uniform float uRadius;
uniform vec3 uStops[4];
out vec4 fragColor;
void main() {
  vec2 v = vec2(gl_FragCoord.x - uCenter.x, uCenter.y - gl_FragCoord.y);
  float r = uRadius;
  // Not discarded outside the disc: there it is the black the canvas was
  // cleared to, and its depth is the floor under the ground's bled edge too.
  float coverage = clamp(r - length(v) + .5, 0., 1.);
  vec2 c0 = vec2(-.32, -.36) * r;
  float r0 = .05 * r;
  vec2 d = -c0;
  float dr = r - r0;
  vec2 q = v - c0;
  float a = dot(d, d) - dr * dr;
  float b = dot(q, d) + r0 * dr;
  float c = dot(q, q) - r0 * r0;
  float t = clamp((b - sqrt(max(0., b * b - a * c))) / a, 0., 1.);
  vec3 colour = t < .52 ? mix(uStops[0], uStops[1], t / .52)
    : t < .88 ? mix(uStops[1], uStops[2], (t - .52) / .36)
    : mix(uStops[2], uStops[3], (t - .88) / .12);
  fragColor = vec4(colour * coverage, 1.);
}`;

const PLANET_GPU_MAP_GROUND_ATTRIBUTES = ["aTemplate", "iCenter", "iC0", "iC1", "iC2", "iC3",
  "iC4", "iC5", "iGround", "iMark"];

function planetGpuMapCompile(gl, type, source) {
  const shader = gl.createShader(type);
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  return shader;
}

// Both programs are compiled and linked before either is asked about: each
// question waits for the graphics process (`planetGpuWhenDone`), and asked
// after every shader the page waited six times in a row. A shader's own
// status is asked only to say why a link failed.
function planetGpuMapLink(gl, vertexSource, fragmentSource, attributes) {
  const vertex = planetGpuMapCompile(gl, gl.VERTEX_SHADER, vertexSource);
  const fragment = planetGpuMapCompile(gl, gl.FRAGMENT_SHADER, fragmentSource);
  const program = gl.createProgram();
  gl.attachShader(program, vertex);
  gl.attachShader(program, fragment);
  attributes.forEach((name, index) => gl.bindAttribLocation(program, index, name));
  gl.linkProgram(program);
  return {program, vertex, fragment};
}

// How the buffers feed the two programs. A driver can make a program again for
// another layout, so the early draw and the globe's own share these.
function planetGpuMapGroundArray(gl, template, cells, changing) {
  const array = gl.createVertexArray();
  gl.bindVertexArray(array);
  gl.bindBuffer(gl.ARRAY_BUFFER, template);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);
  gl.bindBuffer(gl.ARRAY_BUFFER, cells);
  for (let index = 0; index < 7; index++) {
    gl.enableVertexAttribArray(1 + index);
    gl.vertexAttribPointer(1 + index, 3, gl.FLOAT, false, 84, 12 * index);
    gl.vertexAttribDivisor(1 + index, 1);
  }
  gl.bindBuffer(gl.ARRAY_BUFFER, changing);
  for (let index = 0; index < 2; index++) {
    gl.enableVertexAttribArray(8 + index);
    gl.vertexAttribPointer(8 + index, 4, gl.FLOAT, false, 32, 16 * index);
    gl.vertexAttribDivisor(8 + index, 1);
  }
  gl.bindVertexArray(null);
  return array;
}
function planetGpuMapOceanArray(gl, corners) {
  const array = gl.createVertexArray();
  gl.bindVertexArray(array);
  gl.bindBuffer(gl.ARRAY_BUFFER, corners);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);
  gl.bindVertexArray(null);
  return array;
}

// Both programs drawn with once, as the globe draws with them, from a buffer
// of zeros into one pixel. Whatever is drawn next clears it.
function planetGpuMapDrawOnce(gl, ground, ocean) {
  const zeros = gl.createBuffer(), cube = gl.createTexture(), flat = gl.createTexture(), texel = new Uint8Array(4);
  gl.bindBuffer(gl.ARRAY_BUFFER, zeros);
  gl.bufferData(gl.ARRAY_BUFFER, 256, gl.STATIC_DRAW);
  const groundArray = planetGpuMapGroundArray(gl, zeros, zeros, zeros), oceanArray = planetGpuMapOceanArray(gl, zeros);
  for (const unit of [3, 2, 1]) { gl.activeTexture(gl.TEXTURE0 + unit); gl.bindTexture(gl.TEXTURE_2D, flat); }
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, texel);
  gl.activeTexture(gl.TEXTURE0);
  gl.bindTexture(gl.TEXTURE_CUBE_MAP, cube);
  for (let face = 0; face < 6; face++)
    gl.texImage2D(gl.TEXTURE_CUBE_MAP_POSITIVE_X + face, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, texel);
  gl.viewport(0, 0, 1, 1);
  gl.disable(gl.SCISSOR_TEST);
  gl.disable(gl.BLEND);
  gl.depthMask(true);
  gl.enable(gl.DEPTH_TEST);
  gl.useProgram(ocean);
  gl.bindVertexArray(oceanArray);
  gl.depthFunc(gl.ALWAYS);
  gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  gl.useProgram(ground);
  gl.bindVertexArray(groundArray);
  gl.depthFunc(gl.LEQUAL);
  ["uLines", "uMarks", "uClosePlaces", "uCloseInk"].forEach((name, unit) => gl.uniform1i(gl.getUniformLocation(ground, name), unit));
  gl.drawArraysInstanced(gl.TRIANGLES, 0, 18, 1);
  gl.bindVertexArray(null);
  gl.deleteVertexArray(groundArray); gl.deleteVertexArray(oceanArray); gl.deleteBuffer(zeros); gl.deleteTexture(cube); gl.deleteTexture(flat);
  gl.flush();                                               // now, not when the page next has more to say
}

// The overlay's three programs: pictures and bars, trails, and the rim (what is
// drawn with them is in app_setup.js, "WebGL 2 batched globe overlays"). They
// are linked and drawn with once like the two above, and have what a frame
// needs only then: until it has, the page's own canvas paints that ink.
//
// A uniform both stages of a program declare has to have one precision in both
// or the program does not link, and a vertex shader's floats are `highp` unless
// it says otherwise. These fragment shaders asked for `mediump` until
// 2026-12-22, so from the day they were written no browser linked them and
// every lean page painted all of this on its canvas. `highp` is also what they
// need: at 16 bits a distance across the globe is good to a pixel.
const PLANET_GPU_OVERLAY_QUAD_VS = `#version 300 es
layout(location=0) in vec2 aCorner;
layout(location=1) in vec4 aRect;
layout(location=2) in vec4 aUv;
layout(location=3) in vec4 aColor;
// The tile this is cut to, two corners each: all the same where it is not cut,
// as they are for a batch that has none (quadVao leaves them unread).
layout(location=4) in vec4 aCutA;
layout(location=5) in vec4 aCutB;
layout(location=6) in vec4 aCutC;
uniform vec2 uViewport;
uniform float uMapH;
uniform float uDpr;
out vec2 vUv;
out vec4 vColor;
out vec2 vAt;
flat out vec4 vBox;
flat out float vTextured;
flat out float vCut;
flat out vec4 vCutA;
flat out vec4 vCutB;
flat out vec4 vCutC;
flat out vec2 vRound;
void main() {
  vRound = aUv.xy * uDpr;                                  // a solid one's: its corners, and its line's width
  vCut = aCutA != aCutB ? 1.0 : 0.0;
  vCutA = aCutA * uDpr; vCutB = aCutB * uDpr; vCutC = aCutC * uDpr;
  vTextured = aUv.z >= 0.0 ? 1.0 : 0.0;
  // A solid rectangle reaches a pixel further, for the edges it covers in part.
  vec2 spare = vec2(vTextured > 0.5 ? 0.0 : 1.0 / uDpr);
  vec2 css = mix(aRect.xy - spare, aRect.xy + aRect.zw + spare, aCorner);
  vec2 px = vec2(css.x * uDpr, (uMapH - css.y) * uDpr);
  gl_Position = vec4((px / uViewport) * 2.0 - 1.0, 0.0, 1.0);
  vAt = css * uDpr;
  vBox = vec4(aRect.xy, aRect.xy + aRect.zw) * uDpr;
  vUv = mix(aUv.xy, aUv.zw, aCorner);
  vColor = aColor;
}`;
const PLANET_GPU_OVERLAY_QUAD_FS = `#version 300 es
precision highp float;
uniform sampler2D uSheet;
in vec2 vUv;
in vec4 vColor;
in vec2 vAt;
flat in vec4 vBox;
flat in float vTextured;
flat in float vCut;
flat in vec4 vCutA;
flat in vec4 vCutB;
flat in vec4 vCutC;
flat in vec2 vRound;
out vec4 fragColor;
// How much of this pixel a rectangle with corners of radius r is on: a health
// bar's frame is half a pixel wide.
float covered(vec4 box, float r) {
  vec2 on = clamp(min(vAt + 0.5, box.zw) - max(vAt - 0.5, box.xy), 0.0, 1.0);
  vec2 past = abs(vAt - (box.xy + box.zw) * 0.5) - (box.zw - box.xy) * 0.5 + r;
  float corner = past.x > 0.0 && past.y > 0.0 ? clamp(0.5 + r - length(past), 0.0, 1.0) : 1.0;
  return min(on.x * on.y, corner);
}
// How far inside the side from a to b this pixel is. A side of no length is a
// corner given twice, by a tile that has five.
float inside(vec2 a, vec2 b) {
  vec2 side = b - a, to = vAt - a;
  float along = length(side);
  return along > 0.001 ? (side.x * to.y - side.y * to.x) / along : 1e6;
}
void main() {
  if (vTextured > 0.5) {
    fragColor = texture(uSheet, vUv) * vColor.a;
  } else {
    float a = covered(vBox, vRound.x), line = vRound.y;
    if (line > 0.0) a -= covered(vBox + vec4(line, line, -line, -line), max(0.0, vRound.x - line));
    a *= vColor.a;
    fragColor = vec4(vColor.rgb * a, a);
  }
  if (vCut > 0.5)
    fragColor *= clamp(0.5 + min(
      min(min(inside(vCutA.xy, vCutA.zw), inside(vCutA.zw, vCutB.xy)), inside(vCutB.xy, vCutB.zw)),
      min(min(inside(vCutB.zw, vCutC.xy), inside(vCutC.xy, vCutC.zw)), inside(vCutC.zw, vCutA.xy))), 0.0, 1.0);
}`;
// A trail runs from the first of these to the second (`trailRamp`'s own "66" and
// "e6"), so which way the unit walked can be read off it. The line program is
// told the second as the line's alpha and the ramp as parts of it.
const TRAIL_FADE_FULL = 0xe6 / 255, TRAIL_FADE_FROM = 0x66 / 0xe6;
const PLANET_GPU_OVERLAY_TAIL_VS = `#version 300 es
layout(location=0) in vec2 aCorner;
layout(location=1) in vec4 aSeg;
layout(location=2) in vec4 aColor;
layout(location=3) in vec3 aLine;
uniform vec2 uViewport;
uniform float uMapH;
uniform float uDpr;
out vec2 vLocal;
out vec4 vColor;
flat out float vLen;
flat out float vHalfW;
flat out float vJoined;
flat out vec2 vFade;
void main() {
  float aWidth = aLine.x;
  vFade = aLine.yz;
  vec2 a = aSeg.xy;
  vec2 b = aSeg.zw;
  vec2 d = b - a;
  float len = length(d);
  vec2 dir = len > 1e-4 ? d / len : vec2(1.0, 0.0);
  vec2 perp = vec2(-dir.y, dir.x);
  // Less than nothing for a step that goes on from the one before it.
  vJoined = aWidth < 0.0 ? 1.0 : 0.0;
  float halfW = abs(aWidth) * 0.5;
  float pad = halfW + 1.5 / max(1.0, uDpr);
  float along = mix(-pad, len + pad, aCorner.x);
  float across = mix(-pad, pad, aCorner.y);
  vec2 css = a + dir * along + perp * across;
  vec2 px = vec2(css.x * uDpr, (uMapH - css.y) * uDpr);
  gl_Position = vec4((px / uViewport) * 2.0 - 1.0, 0.0, 1.0);
  vLocal = vec2(along, across);
  vColor = aColor;
  vLen = len;
  vHalfW = halfW;
}`;
const PLANET_GPU_OVERLAY_TAIL_FS = `#version 300 es
precision highp float;
uniform float uDpr;
in vec2 vLocal;
in vec4 vColor;
flat in float vLen;
flat in float vHalfW;
flat in float vJoined;
flat in vec2 vFade;
out vec4 fragColor;
// How much of a pixel this far from the middle of the line is on it. The light
// along a wonder's outline is half a pixel wide where the globe is small.
float covered(float away) {
  float at = away * uDpr, half_ = vHalfW * uDpr;
  return clamp(min(at + 0.5, half_) - max(at - 0.5, -half_), 0.0, 1.0);
}
void main() {
  float dx = vLocal.x - clamp(vLocal.x, 0.0, vLen);
  float cov = covered(length(vec2(dx, vLocal.y)));
  // As a canvas gradient does it: a straight ramp, held past its two ends.
  float fade = clamp(mix(vFade.x, vFade.y, vLocal.x / max(vLen, 1e-4)), ${TRAIL_FADE_FROM.toFixed(4)}, 1.0);
  // The step before this one inks the round end they share. A trail is drawn
  // through, so inked twice it is a bead at every turn. What this one adds
  // where that end covers a pixel in part makes the two come out as one line's
  // ink, whichever is drawn first.
  if (vJoined > 0.5) {
    float inked = covered(length(vLocal));
    cov *= (1.0 - inked) / max(1e-3, 1.0 - vColor.a * fade * inked);
  }
  if (cov <= 0.001) discard;
  float a = vColor.a * fade * cov;
  fragColor = vec4(vColor.rgb * a, a);
}`;
const PLANET_GPU_OVERLAY_RIM_VS = `#version 300 es
layout(location=0) in vec2 aCorner;
uniform vec4 uBounds;
uniform vec2 uViewport;
uniform float uMapH;
uniform float uDpr;
out vec2 vCss;
void main() {
  vec2 css = mix(uBounds.xy, uBounds.zw, aCorner);
  vec2 px = vec2(css.x * uDpr, (uMapH - css.y) * uDpr);
  gl_Position = vec4((px / uViewport) * 2.0 - 1.0, 0.0, 1.0);
  vCss = css;
}`;
const PLANET_GPU_OVERLAY_RIM_FS = `#version 300 es
precision highp float;
uniform vec2 uCenter;
uniform float uRadius;
uniform float uDpr;
in vec2 vCss;
out vec4 fragColor;
void main() {
  float dist = length(vCss - uCenter);
  float rInner = uRadius * 0.91;
  float rClip = uRadius * 1.05;
  float aa = 0.75 / max(1.0, uDpr);
  if (dist < rInner - aa || dist > rClip + aa) discard;
  float rGrad = uRadius * 1.04;
  float t = clamp((dist - rInner) / max(1e-4, rGrad - rInner), 0.0, 1.0);
  vec4 rim = vec4(0.0);
  if (dist >= rInner - aa && dist <= rClip + aa) {
    vec4 c0 = vec4(110.0/255.0, 201.0/255.0, 1.0, 0.0);
    vec4 c1 = vec4(110.0/255.0, 201.0/255.0, 1.0, 0.06);
    vec4 c2 = vec4(133.0/255.0, 216.0/255.0, 1.0, 0.42);
    vec4 c3 = vec4(133.0/255.0, 216.0/255.0, 1.0, 0.0);
    if (t < 0.70) rim = mix(c0, c1, t / 0.70);
    else if (t < 0.92) rim = mix(c1, c2, (t - 0.70) / 0.22);
    else rim = mix(c2, c3, (t - 0.92) / 0.08);
    float innerEdge = smoothstep(rInner - aa, rInner + aa, dist);
    float outerEdge = 1.0 - smoothstep(rClip - aa, rClip + aa, dist);
    rim.a *= innerEdge * outerEdge;
  }
  vec4 rimPre = vec4(rim.rgb * rim.a, rim.a);
  float lw = clamp(uRadius * 0.06, 0.5, 1.4);
  float sCov = 1.0 - smoothstep(lw * 0.5 - aa, lw * 0.5 + aa, abs(dist - uRadius));
  float sA = 0.48 * sCov;
  vec4 strokePre = vec4(vec3(196.0/255.0, 235.0/255.0, 1.0) * sA, sA);
  vec4 outColor = strokePre + rimPre * (1.0 - strokePre.a);
  if (outColor.a <= 0.0005) discard;
  fragColor = outColor;
}`;

function planetGpuOverlayLinkProgram(gl, vsSrc, fsSrc) {
  const vs = gl.createShader(gl.VERTEX_SHADER);
  const fs = gl.createShader(gl.FRAGMENT_SHADER);
  const program = gl.createProgram();
  gl.shaderSource(vs, vsSrc); gl.compileShader(vs);
  gl.shaderSource(fs, fsSrc); gl.compileShader(fs);
  gl.attachShader(program, vs); gl.attachShader(program, fs);
  gl.linkProgram(program);
  return {program, vs, fs};
}
function planetGpuOverlayFinishProgram(gl, linked, uniforms) {
  const ok = gl.getProgramParameter(linked.program, gl.LINK_STATUS);
  gl.deleteShader(linked.vs);
  gl.deleteShader(linked.fs);
  if (!ok) { gl.deleteProgram(linked.program); return null; }
  const at = {};
  for (const name of uniforms) at[name] = gl.getUniformLocation(linked.program, name);
  return {program: linked.program, at};
}
function planetGpuOverlayMakeTexture(gl) {
  const tex = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4));
  gl.bindTexture(gl.TEXTURE_2D, null);
  return {tex, serial: -1, wiped: -1, side: 0, ready: false};
}
// Each program's first draw, on which the graphics process waits for the driver
// (above): 66 to 240 ms, 62 to 81 and 37 to 57 on a 4 GB laptop. One is asked
// for at a time and none before the last is done, so that what waits behind
// them waits for one at most. They draw rectangles of no size: it may be on a
// finished frame. Answers with the overlay once all three have drawn.
function planetGpuOverlayFirstDraws(gl, ov) {
  if (ov.drawn) {
    if (gl.getSyncParameter(ov.drawn, gl.SYNC_STATUS) !== gl.SIGNALED) return null;
    gl.deleteSync(ov.drawn); ov.drawn = null;
  }
  const name = ov.undrawn.shift();
  if (!name) { ov.state = "ready"; return ov; }
  gl.disable(gl.SCISSOR_TEST);
  gl.disable(gl.DEPTH_TEST);
  gl.enable(gl.BLEND);
  gl.blendFuncSeparate(gl.ONE, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  gl.useProgram(ov[name].program);
  gl.uniform2f(ov[name].at.uViewport, 1, 1);                // it is divided by; every other size is still nothing
  gl.bindVertexArray(ov[name + "Vao"]);
  gl.activeTexture(gl.TEXTURE0);
  gl.bindTexture(gl.TEXTURE_2D, ov.unitTex.tex);
  if (name === "rim") gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  else {
    gl.bindBuffer(gl.ARRAY_BUFFER, ov[name + "Buf"]);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(12), gl.STREAM_DRAW);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, 1);
  }
  gl.bindVertexArray(null);
  gl.bindTexture(gl.TEXTURE_2D, null);
  gl.disable(gl.BLEND);
  ov.drawn = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
  gl.flush();
  return null;
}
function planetGpuOverlayResources(gpu) {
  if (!gpu || gpu.lost || !gpu.gl) return null;
  const gl = gpu.gl;
  if (typeof WebGL2RenderingContext !== "undefined" && !(gl instanceof WebGL2RenderingContext)) return null;
  if (typeof gl.drawArraysInstanced !== "function" || typeof gl.createVertexArray !== "function") return null;
  let ov = gpu.overlay;
  if (ov) {
    if (ov.state === "ready") return ov;
    if (ov.state === "failed") return null;
    if (ov.state === "drawing") return planetGpuOverlayFirstDraws(gl, ov);
    if (ov.khr) {
      const done = ov.khr.COMPLETION_STATUS_KHR;
      if (!gl.getProgramParameter(ov.pending.quad.program, done) ||
          !gl.getProgramParameter(ov.pending.tail.program, done) ||
          !gl.getProgramParameter(ov.pending.rim.program, done))
        return null;
    }
    const quad = planetGpuOverlayFinishProgram(gl, ov.pending.quad, ["uViewport", "uMapH", "uDpr", "uSheet"]);
    const tail = planetGpuOverlayFinishProgram(gl, ov.pending.tail, ["uViewport", "uMapH", "uDpr"]);
    const rim = planetGpuOverlayFinishProgram(gl, ov.pending.rim, ["uBounds", "uViewport", "uMapH", "uDpr", "uCenter", "uRadius"]);
    ov.pending = null;
    if (!quad || !tail || !rim) {
      if (quad) gl.deleteProgram(quad.program);
      if (tail) gl.deleteProgram(tail.program);
      if (rim) gl.deleteProgram(rim.program);
      ov.state = "failed";
      return null;
    }
    const cornerBuf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, cornerBuf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
    const quadBuf = gl.createBuffer(), cutBuf = gl.createBuffer();
    const quadArray = cut => {
      const vao = gl.createVertexArray();
      gl.bindVertexArray(vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, cornerBuf);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);
      const fours = (buffer, first) => {
        gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
        for (let i = 0; i < 3; i++) {
          gl.enableVertexAttribArray(first + i); gl.vertexAttribPointer(first + i, 4, gl.FLOAT, false, 48, i * 16); gl.vertexAttribDivisor(first + i, 1);
        }
      };
      fours(quadBuf, 1);
      if (cut) fours(cutBuf, 4);
      return vao;
    };
    const quadVao = quadArray(false), cutVao = quadArray(true);
    const tailBuf = gl.createBuffer();
    const tailVao = gl.createVertexArray();
    gl.bindVertexArray(tailVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, cornerBuf);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);
    gl.bindBuffer(gl.ARRAY_BUFFER, tailBuf);
    gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 4, gl.FLOAT, false, 44, 0); gl.vertexAttribDivisor(1, 1);
    gl.enableVertexAttribArray(2); gl.vertexAttribPointer(2, 4, gl.FLOAT, false, 44, 16); gl.vertexAttribDivisor(2, 1);
    gl.enableVertexAttribArray(3); gl.vertexAttribPointer(3, 3, gl.FLOAT, false, 44, 32); gl.vertexAttribDivisor(3, 1);
    const rimVao = gl.createVertexArray();
    gl.bindVertexArray(rimVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, cornerBuf);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);
    gl.bindVertexArray(null);
    Object.assign(ov, {
      state: "drawing", undrawn: ["quad", "tail", "rim"], drawn: null, quad, tail, rim, cornerBuf, quadBuf, quadVao, cutBuf, cutVao, tailBuf, tailVao, rimVao,
      cityTex: planetGpuOverlayMakeTexture(gl),
      unitTex: planetGpuOverlayMakeTexture(gl),
      wonderTex: planetGpuOverlayMakeTexture(gl),
      yieldTex: planetGpuOverlayMakeTexture(gl),
      scratch: null, scratchCtx: null,
    });
    return planetGpuOverlayFirstDraws(gl, ov);
  }
  let khr = null;
  try { khr = gl.getExtension("KHR_parallel_shader_compile"); } catch (_) {}
  gpu.overlay = {
    state: "linking", khr,
    pending: {
      quad: planetGpuOverlayLinkProgram(gl, PLANET_GPU_OVERLAY_QUAD_VS, PLANET_GPU_OVERLAY_QUAD_FS),
      tail: planetGpuOverlayLinkProgram(gl, PLANET_GPU_OVERLAY_TAIL_VS, PLANET_GPU_OVERLAY_TAIL_FS),
      rim: planetGpuOverlayLinkProgram(gl, PLANET_GPU_OVERLAY_RIM_VS, PLANET_GPU_OVERLAY_RIM_FS),
    },
  };
  return null;
}
// The early surface: null where there is to be none, and then the globe makes
// its own as it always did. `ask` draws once both programs have linked, which
// it finds out without waiting, and then sees to the overlay's three, a step
// each time it is called, unless the page was asked to paint (`?fx=full`). A page that never shows a globe gives
// the surface back after `PLANET_GPU_EARLY_KEPT_MS`.
const PLANET_GPU_EARLY_KEPT_MS = 120000;
const PLANET_GPU_EARLY = (() => {
  try {
    if (!PLANET_GPU_MAP || typeof document === "undefined" || document.hidden || typeof WebGL2RenderingContext === "undefined") return null;
    // The first use of an ordinary canvas has the browser open a channel to the
    // graphics process and wait until that one answers. The first such canvas
    // was the one the globe's faces are painted on, 0.1 s of waiting on a 4 GB
    // laptop while that process made the globe's surface. It is idle here.
    const first = document.createElement("canvas");
    first.width = first.height = 1;
    first.getContext("2d")?.setTransform(1, 0, 0, 1, 0, 0);
    const lean = window.CIVVIS_LEAN_FX, antialias = !(lean && lean !== "full"); // `leanEffects`, before app.js
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 1;
    const gl = canvas.getContext("webgl2", planetGpuContextOptions(antialias));
    if (!gl) return null;
    const parallel = gl.getExtension("KHR_parallel_shader_compile"), early = {canvas, gl, antialias, links:new Map(), drawn:false, overlay:null};
    for (const [vertex, fragment, attributes] of [
      [PLANET_GPU_MAP_GROUND_VS, PLANET_GPU_MAP_GROUND_FS, PLANET_GPU_MAP_GROUND_ATTRIBUTES],
      [PLANET_GPU_MAP_OCEAN_VS, PLANET_GPU_MAP_OCEAN_FS, ["aCorner"]]])
      early.links.set(vertex, {fragment, attributes:attributes.join(), linked:planetGpuMapLink(gl, vertex, fragment, attributes)});
    const [ground, ocean] = [...early.links.values()].map(held => held.linked.program);
    // Until the globe takes the surface: it sees to the rest by itself.
    const waiting = () => early.links.size === 2 && !gl.isContextLost() &&
      (!early.drawn || (lean !== "full" && !/ready|failed/.test(early.overlay?.state)));
    early.ask = () => {
      if (!parallel || !waiting()) return;
      if (early.drawn) { planetGpuOverlayResources(early); return; }
      if (![ground, ocean].every(program => gl.getProgramParameter(program, parallel.COMPLETION_STATUS_KHR))) return;
      early.drawn = true;
      if ([ground, ocean].every(program => gl.getProgramParameter(program, gl.LINK_STATUS))) planetGpuMapDrawOnce(gl, ground, ocean);
    };
    const poll = () => { if (!early.canvas) return; early.ask(); if (waiting()) setTimeout(poll, 25); };
    if (parallel) setTimeout(poll, 25);
    setTimeout(() => { if (early.canvas) planetGpuEarlyDrop(early); }, PLANET_GPU_EARLY_KEPT_MS);
    return early;
  } catch (_) { return null; }
})();
function planetGpuEarlyDrop(early) {
  early.canvas = null;
  early.links.clear();
  early.gl.getExtension("WEBGL_lose_context")?.loseContext();
}
// The early surface's canvas, once, if it is of the kind the globe asks for.
function planetGpuEarlyCanvas(antialias) {
  const early = PLANET_GPU_EARLY, canvas = early?.canvas;
  if (!canvas) return null;
  if (early.antialias !== antialias || early.gl.isContextLost()) { planetGpuEarlyDrop(early); return null; }
  early.canvas = null;
  return canvas;
}

// Frame-stamped shared corner projection cache for `planetCellGeometry` and
// `planetCellInradiusFromCache`. Every corner on the globe is shared by three
// cells; caching projected (x, y, z) per corner ID in flat typed arrays cuts
// `planetProject` calls ~3x, avoids per-corner temporary allocations, and lets
// unit/city loops compute exact inradii without allocating corner point arrays.
const PLANET_CORNER_CACHE = {
  planet:null, lat:NaN, lon:NaN, roll:NaN, rad:NaN, chart:false,
  scale:NaN, cx:NaN, cy:NaN, stamp:0, x:null, y:null, z:null, s:null,
};
const PLANET_CORNER_PT = [0, 0, 0];
function ensurePlanetCornerCache(camera, scale, centerX, centerY) {
  "use strict";
  const c = PLANET_CORNER_CACHE, corners = PLANET.corners, chart = !!camera.chart;
  if (c.planet !== PLANET || c.lat !== camera.latitude || c.lon !== camera.longitude ||
      c.roll !== camera.roll || c.rad !== camera.radius || c.chart !== chart ||
      c.scale !== scale || c.cx !== centerX || c.cy !== centerY) {
    c.planet = PLANET; c.lat = camera.latitude; c.lon = camera.longitude;
    c.roll = camera.roll; c.rad = camera.radius; c.chart = chart;
    c.scale = scale; c.cx = centerX; c.cy = centerY;
    c.stamp = (c.stamp + 1) | 0;
    const count = (corners.length / 3) | 0;
    if (!c.s || c.s.length < count) {
      c.x = new Float64Array(count); c.y = new Float64Array(count);
      c.z = new Float64Array(count); c.s = new Uint32Array(count);
      c.stamp = 1;
    } else if (c.stamp <= 0) {
      c.s.fill(0); c.stamp = 1;
    }
  }
  return c;
}
function projectPlanetCornerCached(corners, id, trig, chart, radius, centerX, centerY, cxA, cyA, czA, csA, stamp) {
  "use strict";
  const base = 3 * id, px = corners[base], py = corners[base + 1], pz = corners[base + 2];
  const along = trig.cosLon * px + trig.sinLon * py;
  const east = -trig.sinLon * px + trig.cosLon * py;
  const north = -trig.sinLat * along + trig.cosLat * pz;
  const toward = trig.cosLat * along + trig.sinLat * pz;
  let spread = radius;
  if (chart) {
    const away = Math.hypot(east, north);
    if (away > 1e-9) spread = radius * Math.atan2(away, toward) / away;
  }
  let sx = centerX + (east * trig.cosRoll + north * trig.sinRoll) * spread;
  let sy = centerY - (north * trig.cosRoll - east * trig.sinRoll) * spread;
  if (!chart && toward < 0) {
    const dx = sx - centerX, dy = sy - centerY;
    const length = Math.hypot(dx, dy) || 1;
    sx = centerX + dx * radius / length;
    sy = centerY + dy * radius / length;
  }
  cxA[id] = sx; cyA[id] = sy; czA[id] = toward; csA[id] = stamp;
}
function planetCellCornerPoints(cell, camera, scale, centerX, centerY, radius) {
  "use strict";
  const c = ensurePlanetCornerCache(camera, scale, centerX, centerY);
  const stamp = c.stamp, cxA = c.x, cyA = c.y, czA = c.z, csA = c.s;
  const corners = PLANET.corners, chart = !!camera.chart;
  const ids = cell.ids, n = ids.length, points = new Array(n), pt = PLANET_CORNER_PT;
  const useInline = typeof planetProjectTrig === "function" && !camera.solid;
  let trig = null;
  for (let i = 0; i < n; i++) {
    const id = ids[i];
    if (csA[id] === stamp) {
      points[i] = {x:cxA[id], y:cyA[id], z:czA[id]};
      continue;
    }
    if (useInline) {
      if (!trig) trig = planetProjectTrig(camera);
      projectPlanetCornerCached(corners, id, trig, chart, radius, centerX, centerY, cxA, cyA, czA, csA, stamp);
      points[i] = {x:cxA[id], y:cyA[id], z:czA[id]};
      continue;
    }
    pt[0] = corners[3 * id]; pt[1] = corners[3 * id + 1]; pt[2] = corners[3 * id + 2];
    const point = planetProject(pt, camera, scale, centerX, centerY);
    if (!chart && point.z < 0) {
      const dx = point.x - centerX, dy = point.y - centerY;
      const length = Math.hypot(dx, dy) || 1;
      point.x = centerX + dx * radius / length;
      point.y = centerY + dy * radius / length;
    }
    cxA[id] = point.x; cyA[id] = point.y; czA[id] = point.z; csA[id] = stamp;
    points[i] = point;
  }
  return points;
}
function planetCellInradiusFromCache(cell, center, camera, scale, centerX, centerY, radius) {
  "use strict";
  const c = ensurePlanetCornerCache(camera, scale, centerX, centerY);
  const stamp = c.stamp, cxA = c.x, cyA = c.y, czA = c.z, csA = c.s;
  const corners = PLANET.corners, chart = !!camera.chart;
  const ids = cell.ids, n = ids.length, pt = PLANET_CORNER_PT;
  const useInline = typeof planetProjectTrig === "function" && !camera.solid;
  let trig = null;
  for (let i = 0; i < n; i++) {
    const id = ids[i];
    if (csA[id] === stamp) continue;
    if (useInline) {
      if (!trig) trig = planetProjectTrig(camera);
      projectPlanetCornerCached(corners, id, trig, chart, radius, centerX, centerY, cxA, cyA, czA, csA, stamp);
      continue;
    }
    pt[0] = corners[3 * id]; pt[1] = corners[3 * id + 1]; pt[2] = corners[3 * id + 2];
    const point = planetProject(pt, camera, scale, centerX, centerY);
    if (!chart && point.z < 0) {
      const dx = point.x - centerX, dy = point.y - centerY;
      const length = Math.hypot(dx, dy) || 1;
      point.x = centerX + dx * radius / length;
      point.y = centerY + dy * radius / length;
    }
    cxA[id] = point.x; cyA[id] = point.y; czA[id] = point.z; csA[id] = stamp;
  }
  const mx = center.x, my = center.y;
  let least = Infinity;
  for (let i = 0; i < n; i++) {
    const idA = ids[i], idB = ids[(i + 1) % n];
    const ax = cxA[idA], ay = cyA[idA];
    const ex = cxA[idB] - ax, ey = cyA[idB] - ay;
    const length = ex * ex + ey * ey;
    if (length < 1e-12) continue;
    const across = (ax - mx) * ey - (ay - my) * ex;
    least = Math.min(least, across * across / length);
  }
  const inradius = Math.sqrt(least);
  return Number.isFinite(inradius) ? inradius : 0;
}

// Safari before 16 (an iPhone 6s or 7 stays on 15) and Firefox before 112 draw
// no rounded rectangle, and each plate that asked for one stopped its frame.
// The map's scripts load after this one, so they find it here
// (beta/old_browsers_test.py).
for (const kind of [globalThis.CanvasRenderingContext2D, globalThis.Path2D]) {
  if (!kind || kind.prototype.roundRect) continue;
  kind.prototype.roundRect = function (x, y, w, h, radii = 0) {
    const [a, b = a, c = a, d = b] = [radii].flat();
    const fit = Math.min(1, w / (a + b || 1), w / (c + d || 1), h / (a + d || 1), h / (b + c || 1));
    this.moveTo(x + a * fit, y);
    this.arcTo(x + w, y, x + w, y + h, b * fit);
    this.arcTo(x + w, y + h, x, y + h, c * fit);
    this.arcTo(x, y + h, x, y, d * fit);
    this.arcTo(x, y, x + w, y, a * fit);
    this.closePath();
  };
}
