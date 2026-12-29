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
local surveyStart = assert(source:find("CivvisGreatWorks = {", b, true))
local surveyEnd = assert(source:find("-- ----", surveyStart, true))
local loaded = assert(loadstring(try .. "\n" .. source:sub(a, b - 1)
	.. "\n" .. source:sub(surveyStart, surveyEnd - 1)
	.. "\nreturn function(blds, ownedBuildingRows, gwSurvey, workPlots)\n" .. workBody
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

local built, damaged, rows, complete = CivvisK.readOwnedBuildingRoster(blds)
check("an unreadable building could have slots", complete, false)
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
local rosterCall = assert(source:find("CivvisK.readOwnedBuildingRoster(blds, cityCatalog)", export, true))
check("roster carried from the city pass", rosterCall < workStart, true)

do
	local definitions, visited = {}, {}
	local scansBefore, errorsBefore = scans, #failures
	local broken = {
		HasBuilding = function(_, i)
			visited[#visited + 1] = i
			if i == 2 or i == 3 then error("unreadable") end
			return i == 1 or i == 5
		end,
		IsPillaged = function(_, i)
			if i == 1 then error("pillage unknown") end
			return true
		end,
	}
	local names, pillaged, held, known = CivvisK.readOwnedBuildingRoster(broken, definitions)
	check("advance past consecutive failures", table.concat(visited), "12345")
	check("partial roster", table.concat(names, ","), "BUILDING_MARKET,BUILDING_GRANARY")
	check("later pillage", table.concat(pillaged), "BUILDING_GRANARY")
	check("later slot source", held[2], catalog[5])
	check("unknown ownership prevents a vacancy count", known, false)
	check("individual error reports", #failures - errorsBefore, 3)
	local other = {
		HasBuilding = function(_, i) return i == 2 end,
		IsPillaged = function() return false end,
	}
	local otherNames, _, _, otherKnown = CivvisK.readOwnedBuildingRoster(other, definitions)
	check("one catalog for two cities", scans - scansBefore, 1)
	check("independent city", table.concat(otherNames), "BUILDING_LIBRARY")
	check("independent completeness", otherKnown, true)
	CivvisK.readOwnedBuildingRoster(other, {})
	check("read the catalog anew next export", scans - scansBefore, 2)
end

-- A landscape filled a slot in Sparda between two looks on turn 141.
-- Count the occupied and available slots from one reading each time.
local function one(row)
	return function()
		local nextRow = row
		row = nil
		return nextRow
	end
end
GameInfo.GreatWork_ValidSubTypes = function()
	return one({GreatWorkSlotType = "ART", GreatWorkObjectType = "LANDSCAPE"})
end
GameInfo.GreatWorkSlotTypes = {[0] = {GreatWorkSlotType = "ART"}}
GameInfo.DistrictReplaces = function()
	return one({CivUniqueDistrictType = "ACROPOLIS", ReplacesDistrictType = "THEATER"})
end
GameInfo.GreatWorks[82] = {GreatWorkType = "GREATWORK_BEHZAD_1", GreatWorkObjectType = "LANDSCAPE"}
local artist = {LANDSCAPE = true}
local player, museum = {}, {Index = 6, BuildingType = "BUILDING_MUSEUM_ART", PrereqDistrict = "THEATER"}
local occupied, reads = -1, 0
local displays = {
	GetNumGreatWorkSlots = function(_, i) return i == 6 and 3 or 1 end,
	GetGreatWorkInSlot = function(_, i, slot)
		reads = reads + 1
		if i == 6 and slot == 0 then return 17 end
		if i == 6 and slot == 1 then return occupied end
		return -1
	end,
	GetGreatWorkSlotType = function() return 0 end,
	GetGreatWorkTypeFromIndex = function() return 82 end,
	GetTurnFromIndex = function() return nil end,
}
local gw = CivvisGreatWorks
local function board()
	local survey, plots = gw.beginSurvey(), {}
	gw.locate(survey, plots, 15, "ACROPOLIS")
	gw.locate(survey, plots, 18, "DISTRICT_WONDER", 3)
	gw.locate(survey, plots, 19, "DISTRICT_WONDER")
	assert(survey.district_plots[15] and survey.district_plots[18] and not survey.district_plots[19])
	local seen = readWorks(displays, {museum, catalog[3]}, survey, plots)
	local saved = gw.remember(player, 141, survey)
	assert(gw.survey(player, 141) == saved)
	local count, open = gw.matches(saved, artist)
	if open then assert(open[15] and open[18] and not open[19]) end
	return #seen, count
end
local count, vacancies = board()
assert(count == 1 and vacancies == 3 and reads == 4)
occupied = 0
count, vacancies = board()
assert(count == 2 and vacancies == 2 and reads == 8)
-- A transfer can still ask for another reading before the next board.
local function visit(who, callback)
	if who == player then callback({GetBuildings = function() return displays end}) end
end
eachCity = visit
Map = {GetCityPlots = function() return {GetPurchasedPlots = function() return {} end} end}
displays.HasBuilding = function(_, i) return i == 3 end
check("a fresh request visits the city", gw.matches(gw.survey(player, 141, true), artist), 1)
check("another seat cannot reuse the first one's slots", gw.matches(gw.survey({}, 141), artist), 0)
displays.HasBuilding = function() error("missing roster") end
check("missing ownership cannot prove a full collection", gw.survey(player, 141, true), nil)
displays.GetGreatWorkInSlot = function() error("unavailable") end
count, vacancies = board()
assert(count == 0 and vacancies == nil, "a failed read cannot establish free space")
assert(source:find("gwSurvey = CivvisGreatWorks.beginSurvey()", export, true) < rosterCall)
assert(source:find("gwSurvey = CivvisGreatWorks.remember(player, turn, gwSurvey)", workEnd, true))
