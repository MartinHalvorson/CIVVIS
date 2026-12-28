-- A native city reads building ownership once and uses that roster for its
-- ordinary building, pillage and Great Work exports, including leader slots
-- and hidden occupancy on buildings that do not normally have any.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local f = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = f:read("*a")
f:close()
local a = assert(source:find("-- BEGIN own city building and Great Work reads", 1, true))
local b = assert(source:find("-- END own city building and Great Work reads", a, true))
local try = assert(source:match("local function try%(fn, fallback%)\n.-\nend"))
local failures = {}
CivvisK = { noteError = function(_, message) failures[#failures + 1] = message; end,
	-- A seat counts its turns from the start of the game: 70 is where this one began.
	turnHere = function(turn) return turn and turn - 69; end }
local workStart = assert(source:find("-- BEGIN own city works from roster", b, true))
local workEnd = assert(source:find("-- END own city works from roster", workStart, true))
local workBody = source:sub(workStart, workEnd - 1)
local loaded = assert(loadstring(try .. "\n" .. source:sub(a, b - 1)
	.. "\nreturn function(blds, ownedBuildingRows)\n" .. workBody
	.. "\nreturn greatWorks, greatWorkTurns\nend"))
local readWorks = loaded()
local function check(label, actual, expected)
	assert(actual == expected, label .. ": " .. tostring(actual) .. " != " .. tostring(expected))
end

local catalog = {
	{ Index = 1, BuildingType = "BUILDING_MARKET" },
	{ Index = 2, BuildingType = "BUILDING_LIBRARY" },
	{ Index = 3, BuildingType = "BUILDING_APADANA" },
	{ Index = 4, BuildingType = "BUILDING_AMPHITHEATER" },
	{ Index = 5, BuildingType = "BUILDING_GRANARY" },
};
local ownership = { true, true, true, false };
local ownershipCalls, scans, queriedSlots = { 0, 0, 0, 0, 0 }, 0, {};
GameInfo = {
	Buildings = function()
		scans = scans + 1;
		local index = 0;
		return function() index = index + 1; return catalog[index]; end;
	end,
	GreatWorks = {
		[80] = { GreatWorkType = "GREATWORK_OVID_1", GreatWorkObjectType = "GREATWORKOBJECT_WRITING", EraType = "ERA_CLASSICAL" },
		[81] = { GreatWorkType = "GREATWORK_RELIC_1", GreatWorkObjectType = "GREATWORKOBJECT_RELIC", EraType = "ERA_ANCIENT" },
	}
};
Game = { GetGreatWorkDataFromIndex = function(i)
	if i == 17 then return { CreatorName = "Ovid" }; end
	error("no creator data");
end };
local blds = {
	HasBuilding = function(_, i)
		ownershipCalls[i] = ownershipCalls[i] + 1;
		if i == 5 then error("ownership unavailable"); end
		return ownership[i];
	end,
	IsPillaged = function(_, i) return i == 2; end,
	GetNumGreatWorkSlots = function(_, i)
		queriedSlots[#queriedSlots + 1] = i;
		return (i == 1 or i == 3) and 2 or 0;
	end,
	GetGreatWorkInSlot = function(_, i, slot)
		if i == 1 and slot == 0 then return 17; end
		if i == 3 and slot == 1 then return 18; end
		return -1;
	end,
	GetGreatWorkTypeFromIndex = function(_, i) return 80 + (i - 17); end,
	GetTurnFromIndex = function(_, i) if i == 17 then return 75; end end,
};

local built, damaged, rows = CivvisK.readOwnedBuildingRoster(blds)
check("known building order", table.concat(built, ","), "BUILDING_MARKET,BUILDING_LIBRARY,BUILDING_APADANA")
check("pillaged Library", table.concat(damaged), "BUILDING_LIBRARY")
local works, turns = readWorks(blds, rows)
check("one catalog sweep", scans, 1)
for i, calls in ipairs(ownershipCalls) do check("one ownership read for " .. i, calls, 1); end
check("slot reads use just the owned buildings", table.concat(queriedSlots, ","), "1,2,3")
check("two works", #works, 2)
check("leader-granted Market slot", works[1].building, "BUILDING_MARKET")
check("Writing identity", works[1].type, "GREATWORK_OVID_1")
check("the work index, not the database row", works[1].instance, 17)
check("Writing slot", works[1].slot, 0)
check("creator", works[1].creator, "Ovid")
check("Wonder slot", works[2].building, "BUILDING_APADANA")
check("Relic identity", works[2].object, "GREATWORKOBJECT_RELIC")
check("missing creator data preserves the instance", works[2].instance, 18)
check("Wonder slot order", works[2].slot, 1)
check("unknown creator", works[2].creator, "")
check("creation turn", turns.GREATWORK_OVID_1, 6)
check("unknown creation turn", turns.GREATWORK_RELIC_1, nil)
check("guarded failures still reported", #failures, 2)

local unknown, unknownPillage, unknownRows = CivvisK.readOwnedBuildingRoster(nil)
check("legacy unknown buildings shape", #unknown, 0)
check("unknown pillage", unknownPillage, nil)
check("unknown roster", unknownRows, nil)
local unknownWorks, unknownTurns = readWorks(nil, unknownRows)
check("unknown works", unknownWorks, nil)
check("unknown turns", unknownTurns, nil)

ownership = {};
local empty, emptyPillage, emptyRows = CivvisK.readOwnedBuildingRoster(blds)
local emptyWorks, emptyTurns = readWorks(blds, emptyRows)
check("observed empty buildings", #empty, 0)
check("observed empty pillage", #emptyPillage, 0)
check("observed empty works", #emptyWorks, 0)
check("no creation turn map serialized as list", emptyTurns, nil)

local export = assert(source:find("local function exportState", b, true))
local rosterCall = assert(source:find("CivvisK.readOwnedBuildingRoster(blds)", export, true))
check("roster carried from the city pass", rosterCall < workStart, true)
