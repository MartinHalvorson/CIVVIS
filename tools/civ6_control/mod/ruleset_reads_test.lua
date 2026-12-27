-- An unavailable expansion feature is an unknown reading. Failures inside
-- a present accessor must still reach the normal agent_error census.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end

CivvisControlConfig = { Play = true }
Automation = { Log = function() end }
setmetatable(_G, { __index = function() return stub() end })
assert(loadfile(here .. "/CivvisControlAgent.lua"))()
setmetatable(_G, nil)

local failures = {}
function CivvisK.noteError(message, where)
	failures[#failures + 1] = { message, where }
end
local function readAge() return Game.GetEras():HasGoldenAge(0) end
local player = { GetStats = function() return {} end }
local plot = {}
local function noFlood()
	assert(CivvisTiles.floodState(plot, "IsFlooded") == nil)
end

-- Strategic stockpiles were added by Gathering Storm. Both earlier
-- rulesets expose a resources object without the stockpile accessor.
local resources = {}
player.GetResources = function() return resources end
CivvisGreatWorks.survey = function() return nil end
GameInfo = { Resources = function()
	local row = { ResourceType = "RESOURCE_IRON", ResourceClassType = "RESOURCECLASS_STRATEGIC" }
	return function() local item = row; row = nil; return item end
end }
local function ironCap()
	local board = {}
	CivvisTrade.seatRoom(player, 1, board)
	return (board.strategic_caps or {}).RESOURCE_IRON
end

-- Standard Rules.
Game, TerrainManager = {}, nil
assert(CivvisK.readEra(readAge, -1) == -1)
assert(CivvisLedger.momentCensus(0) == nil)
assert(CivvisK.diplomaticPoints(player) == nil)
assert(CivvisCityPower({}) == nil)
assert(CivvisMenus.resource_cost({}, 2, 0) == nil)
assert(CivvisMenus.upgrade_resource_cost({}) == nil)
CivvisCongressAvailable(0, 1)
noFlood()
assert(ironCap() == nil)

-- Rise and Fall has ages but no coastal flooding.
Game.GetEras = function() return { HasGoldenAge = function() return false end } end
assert(CivvisK.readEra(readAge, -1) == false)
TerrainManager = {}
noFlood()
assert(ironCap() == nil)
assert(#failures == 0, "an absent expansion triggered a guarded failure")

-- Gathering Storm. A genuine zero or false must survive the read.
player.GetStats = function() return { GetDiplomaticVictoryPoints = function() return 0 end } end
assert(CivvisK.diplomaticPoints(player) == 0)
TerrainManager.IsFlooded = function(p) assert(p == plot) return false end
assert(CivvisTiles.floodState(plot, "IsFlooded") == false)
resources.GetResourceStockpileCap = function(self, kind)
	assert(self == resources and kind == "RESOURCE_IRON")
	return 0
end
assert(ironCap() == 0)
assert(#failures == 0)
TerrainManager.IsFlooded = function() error("bad plot") end
noFlood()
assert(#failures == 1 and failures[1][1]:find("bad plot", 1, true) and failures[1][2] == "try")
resources.GetResourceStockpileCap = function() error("bad stockpile") end
assert(ironCap() == nil)
assert(#failures == 2 and failures[2][1]:find("bad stockpile", 1, true) and failures[2][2] == "try")
print("ruleset reads passed")
