-- Xi'an worked a 1/1 Plains tile on turns 7 and 8 and got 2/2 on turn 9
-- with Animal Husbandry. None of the existing plot scalars changed.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local section = assert(source:match("(local function visibleResourceName.-)\n%-%- ★★★★★ CHANNEL PROBE"))
local function collection(rows)
  return setmetatable(rows, { __call = function(self)
    local index = 0
    return function() index = index + 1; return self[index] end
  end })
end
local horses, site, pasture = "RESOURCE_HORSES", "RESOURCE_ANTIQUITY_SITE", "IMPROVEMENT_PASTURE"
local db = {
  Resources = collection({
    { ResourceType = horses, Hash = 70, PrereqTech = "TECH_ANIMAL_HUSBANDRY" },
    { ResourceType = site, Hash = 71, PrereqCivic = "CIVIC_NATURAL_HISTORY" },
    { ResourceType = "RESOURCE_WHEAT", Hash = 72 },
    { ResourceType = "RESOURCE_OIL", Hash = 73, PrereqTech = "TECH_REFINING" },
  }),
  Technologies = {
    TECH_ANIMAL_HUSBANDRY = { Index = 0 }, TECH_STIRRUPS = { Index = 1 },
    TECH_REPLACEABLE_PARTS = { Index = 2 }, TECH_ROBOTICS = { Index = 3 },
    TECH_REFINING = { Index = 5 },
  },
  Civics = { CIVIC_NATURAL_HISTORY = { Index = 4 } },
  Improvements = { [pasture] = { Index = 8 } },
  Improvement_BonusYieldChanges = collection({
    { ImprovementType = pasture, PrereqTech = "TECH_STIRRUPS" },
    { ImprovementType = pasture, PrereqTech = "TECH_REPLACEABLE_PARTS" },
    { ImprovementType = pasture, PrereqTech = "TECH_ROBOTICS" },
  }),
}
-- The game shows no Oil until Refining or James Young.
local learned, blocked, failed = {}, { [73] = true }, {}
local player = {
  GetTechs = function() return { HasTech = function(_, id)
    if failed[id] then error("temporarily unreadable") end
    return learned[id]
  end } end,
  GetCulture = function() return { HasCivic = function(_, id) return learned[id] end } end,
  GetResources = function() return { IsResourceVisible = function(_, hash) return not blocked[hash] end } end,
}
local ground = {
  { resource = 1, food = 1, production = 1 },
  { resource = 1, food = 2, production = 0, owner = -1 },
  { resource = 1, fog = true }, { resource = 1, dark = true },
  { resource = 3 }, { resource = 2 }, { improvement = 8, owner = 1 },
  { improvement = 8, pillaged = true }, { improvement = 8, fog = true },
}
local reads, yieldReads, plots, rows = {}, 0, {}, {}
for i, tile in ipairs(ground) do
  reads[i] = 0
  plots[i] = setmetatable({
    GetX = function() return i - 1 end, GetY = function() return 0 end,
    GetOwner = function() return tile.owner or 0 end,
    GetImprovementType = function() return tile.improvement or -1 end,
    IsImprovementPillaged = function() return tile.pillaged end,
    IsWater = function() return false end,
    GetResourceType = function() reads[i] = reads[i] + 1; return tile.resource or -1 end,
    GetYield = function(_, kind)
      yieldReads = yieldReads + 1
      if kind == 1 then return tile.food or 2 end
      if kind == 2 then return tile.production or 0 end
      return 0
    end,
  }, { __index = function() return function() return -1 end end })
end
local cfg = { ExportState = true, TileExportEvery = 4 }
local env = setmetatable({
  cfg = cfg, GameInfo = db, YieldTypes = { FOOD=1, PRODUCTION=2, GOLD=3, SCIENCE=4, CULTURE=5, FAITH=6 },
  try = function(fn, fallback) local ok, v = pcall(fn); if ok then return v end; return fallback end,
  Map = { GetGridSize = function() return #plots, 1 end, GetPlot = function(x) return plots[x + 1] end },
  PlayersVisibility = { [0] = { IsVisible = function(_, x) return not ground[x + 1].fog end } },
  plotRevealed = function(_, x) return not ground[x + 1].dark end,
  riverMask = function() return 0 end,
  typeName = function(group, _, id)
    if group == "Terrains" then return "TERRAIN_PLAINS" end
    if group == "Improvements" and id == 8 then return pasture end
  end,
  emit = function(kind, row)
    if kind == "tiles" then for _, plot in ipairs(row.plots) do rows[plot.x + 1] = plot end end
  end,
}, { __index = _G })
local chunk = assert(loadstring(section .. "\nreturn exportTiles"))
setfenv(chunk, env)
local export = chunk()
local function sweep(turn, frame)
  rows, yieldReads = {}, 0
  return export(player, 0, turn, frame, frame ~= nil)
end
sweep(8)
assert(not rows[1].r and rows[1].yl[1] == 1 and rows[1].yl[2] == 1 and not rows[4])
assert(sweep(8, 1) == 0 and reads[1] == 1 and yieldReads == 0)
learned[0], ground[1].food, ground[1].production = true, 2, 2
ground[2].food, ground[2].production = 3, 1
assert(sweep(9) == 2, "both visible Horses must arrive on the turn of the discovery")
assert(rows[1].r == horses and rows[1].yl[1] == 2 and rows[1].yl[2] == 2)
assert(rows[2].r == horses and rows[2].yl[1] == 3 and rows[2].yl[2] == 1)
assert(reads[1] == 2 and reads[3] == 1 and reads[4] == 0 and yieldReads == 12,
  "read each new resource once, skip fog, and read yields only on emitted plots")
assert(sweep(9, 1) == 0 and reads[1] == 2 and yieldReads == 0)
ground[3].fog = false
assert(sweep(9, 2) == 1 and rows[3].r == horses, "ordinary sight changes still work")
ground[1].improvement, ground[1].production = 8, 3
assert(sweep(10) == 1 and rows[1].im == pasture)
local wheatReads = reads[5]
for id, yields in ipairs({ {3,3}, {3,4}, {4,4} }) do
  learned[id], ground[1].food, ground[1].production = true, yields[1], yields[2]
  if id == 1 then
    failed[id] = true
    assert(sweep(10, 1) == 0, "a failed tech read must not pretend to have Stirrups")
    failed[id] = nil
  end
  assert(sweep(10, id + 1) == 1 and rows[1].r == horses and rows[1].yl[1] == yields[1]
    and rows[1].yl[2] == yields[2] and yieldReads == 6 and reads[5] == wheatReads,
    "only an owned, visible, intact Pasture needs refreshing")
end
learned[4], blocked[71] = true, true
assert(sweep(11) == 0, "the native visibility gate still applies")
blocked[71] = nil
assert(sweep(11, 1) == 1 and rows[6].r == site, "civic unlocks follow the same path")
sweep(12)
assert(rows[1].r == horses and rows[6].r == site and sweep(13) == 0)
ground[5].resource = 4
sweep(16)
assert(rows[5] and not rows[5].r, "Oil stays hidden before Refining")
blocked[73] = nil
assert(sweep(17) == 1 and rows[5].r == "RESOURCE_OIL" and not learned[5],
  "James Young shows Oil without Refining, on the next look")
ground[5].resource = 3
cfg.TileYields, db.Improvement_BonusYieldChanges, learned = false, nil, {}
export = chunk()
sweep(1)
learned[0], cfg.TileDelta = true, false
assert(sweep(2) == 0 and not next(rows))
cfg.TileDelta = true
assert(sweep(3) == 3 and rows[1].r == horses and not rows[1].yl and yieldReads == 0)
print("resource discovery and Pasture yields reached the first eligible frame")
