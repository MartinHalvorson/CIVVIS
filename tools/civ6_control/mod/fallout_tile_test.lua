-- A contaminated plot crosses once, with the turn its fallout is gone, and
-- crosses again when it is clean. Fog keeps the last reading.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(arg[1] or (here .. "/CivvisControlAgent.lua"), "r"))
local source = file:read("*a"); file:close()
local code = assert(source:match("(CivvisTiles = .-)\n%-%- ★★★★★ CHANNEL PROBE"))

local left, visible, broken, reads, events = {}, {}, false, 0, {}
local function plotAt(x, y)
	return setmetatable({
		GetX = function() return x end, GetY = function() return y end,
		GetIndex = function() return y * 3 + x end,
		IsWater = function() return false end, IsLake = function() return false end,
		IsRoutePillaged = function() return false end, IsNationalPark = function() return false end,
		IsImprovementPillaged = function() return false end,
	}, { __index = function() return function() return -1 end end })
end
local plots = { plotAt(0, 0), plotAt(1, 0), plotAt(2, 0) }
local env = setmetatable({
	cfg = { ExportState = true, TileYields = false },
	try = function(f, fallback) local ok, v = pcall(f); if ok then return v end; return fallback end,
	Map = { GetGridSize = function() return 3, 1 end, GetPlot = function(x) return plots[x + 1] end },
	Game = { GetFalloutManager = function()
		return { GetFalloutTurnsRemaining = function(_, index)
			reads = reads + 1
			if broken then error("no such method") end
			return left[index] or 0
		end }
	end },
	CityManager = { GetDistrictAt = function() return nil end },
	Cities = { GetPlotPurchaseCity = function() return nil end },
	PlayersVisibility = { [0] = { IsVisible = function(_, x) return visible[x] ~= false end } },
	GameInfo = { Terrains = {}, Features = {}, Improvements = {}, Routes = {}, Districts = {}, Buildings = {} },
	TerrainManager = {
		GetCoastalLowlandType = function() return -1 end,
		IsFlooded = function() return false end, IsSubmerged = function() return false end,
	},
	plotRevealed = function() return true end,
	visibleResourceName = function() return nil end,
	riverMask = function() return 0 end,
	typeName = function() return nil end,
	emit = function(kind, row) if kind == "tiles" then events[#events + 1] = row end end,
}, { __index = _G })
local chunk = assert(loadstring(code)); setfenv(chunk, env); chunk()
local function sweep(turn)
	events = {}
	local count = env.CivvisTiles.sweep({}, 0, turn, 1)
	local sent = {}
	for _, row in ipairs(events) do for _, p in ipairs(row.plots) do sent[p.x] = p end end
	return count, sent
end

local _, sent = sweep(180)
assert(sent[1] and sent[1].fo == nil, "clean ground says nothing")
left[1] = 10
local count
count, sent = sweep(181)
assert(count == 1 and sent[1].fo == 191, "the plot that was hit, and the turn it is clean")
left[1] = 9
assert(sweep(182) == 0, "the same fallout is not sent every turn")
visible[1] = false; left[1] = 0
count, sent = sweep(183)
assert(sent[1] == nil or sent[1].fo == 191, "fog keeps the last reading")
visible[1] = true
count, sent = sweep(184)
assert(count == 1 and sent[1].fo == nil, "cleared by a Builder")
left[1] = 20; sweep(185); visible[1] = false; sweep(186)
count, sent = sweep(205)
assert(count == 1 and sent[1].fo == nil, "out of sight, its time still runs out")
visible[1] = true; left[1] = 5; sweep(206); broken = true
count, sent = sweep(207)
assert(count == 0, "a failed read changes nothing")
print("fallout on tiles: " .. reads .. " reads, all checks passed")
