-- A spent site is a native resource change even when all other plot fields match.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local section = assert(source:match("(CivvisTiles = .-)\n%-%- ★★★★★ CHANNEL PROBE"))
local names = { "RESOURCE_ANTIQUITY_SITE", "RESOURCE_SHIPWRECK", "RESOURCE_WHEAT" }
local resources, counts, seen, revealed, unreadable = { 1, 2, 3 }, { 0, 0, 0 },
  { true, true, true }, { true, true, true }, {}
local rows, plots = {}, {}
for i = 1, 3 do
  plots[i] = setmetatable({
    GetX = function() return i - 1 end, GetY = function() return 0 end,
    GetOwner = function() return 0 end,
    GetImprovementType = function() return -1 end,
    GetDistrictType = function() return -1 end,
    GetAppeal = function() return 2 end,
    IsWater = function() return i == 2 end,
    GetResourceType = function()
      counts[i] = counts[i] + 1
      if unreadable[i] then error("no native resource reading") end
      return resources[i]
    end,
  }, { __index = function() return function() return -1 end end })
end
local env = setmetatable({
  cfg = { ExportState = true, TileYields = false },
  try = function(fn, fallback) local ok, value = pcall(fn); if ok then return value end; return fallback end,
  Map = { GetGridSize = function() return 3, 1 end, GetPlot = function(x) return plots[x + 1] end },
  PlayersVisibility = { [0] = { IsVisible = function(_, x) return seen[x + 1] end } },
  plotRevealed = function(_, x) return revealed[x + 1] end,
  visibleResourceName = function(_, plot) return names[plot:GetResourceType()] end,
  riverMask = function() return 0 end,
  typeName = function(group) if group == "Terrains" then return "TERRAIN_GRASS" end end,
  emit = function(kind, row)
    if kind == "tiles" then for _, plot in ipairs(row.plots) do rows[plot.x + 1] = plot end end
  end,
}, { __index = _G })
local chunk = assert(loadstring(section .. "\nreturn exportTiles"))
setfenv(chunk, env)
local full = chunk()
local function sweep(turn, frame)
  rows = {}
  return env.CivvisTiles.sweep({}, 0, turn, frame or 0)
end
assert(sweep(144) == 3 and rows[1].r == names[1] and rows[2].r == names[2] and rows[3].r == names[3])
assert(sweep(145) == 0 and counts[1] == 2 and counts[2] == 2 and counts[3] == 1,
  "unchanged ground stays quiet and ordinary resources get no polling")
resources[1] = -1
assert(sweep(145, 1) == 1 and rows[1].r == nil and rows[1].vis and rows[1].o == 0,
  "land dig alone sends the normal played plot without its resource in the next frame")
local landReads = counts[1]
assert(sweep(146) == 0 and counts[1] == landReads,
  "retired sites stop both exporting and probing")
seen[2] = false
resources[2] = -1
local waterReads = counts[2]
assert(sweep(146, 1) == 1 and rows[2].r == names[2] and not rows[2].vis and counts[2] == waterReads,
  "going out of sight does not discover a spent shipwreck")
rows = {}
full({}, 0, 150)
assert(rows[2].r == names[2] and counts[2] == waterReads, "full sweeps respect the same fog hold")
revealed[2] = false
assert(sweep(151) == 0 and counts[2] == waterReads, "never query a plot this seat cannot see")
revealed[2], seen[2], unreadable[2] = true, true, true
assert(sweep(152) == 1 and rows[2].r == names[2], "a failed native read is not an empty site")
unreadable[2] = false
assert(sweep(152, 1) == 1 and rows[2].r == nil and rows[2].w,
  "the first authoritative visible read clears the shipwreck")
assert(sweep(153) == 0, "without any sites, the delta is quiet again")
print("archaeology tile delta: land, shipwreck, fog, failed-read and unchanged-ground checks passed")
