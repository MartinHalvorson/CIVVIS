-- Exercise the shipped gameplay script against host-shaped Lua APIs. The
-- SQLite test independently checks each modifier's values and first-city gate.
local function eq(actual, expected)
	assert(actual == expected, tostring(actual) .. " ~= " .. tostring(expected))
end
local turn, hotseat, ocean, era = 1, true, false, "ERA_ANCIENT";
local start = { GetX = function() return 21 end, GetY = function() return 18 end };
local function human(isHuman)
	local player = { properties = {}, mods = {}, count = 2 };
	function player:IsHuman() return isHuman end
	function player:GetProperty(key) return self.properties[key] end
	function player:SetProperty(key, value) self.properties[key] = value end
	function player:AttachModifierByID(id) self.mods[#self.mods + 1] = id end
	function player:GetStartingPlot() return start end
	function player:GetCities()
		return { GetCapitalCity = function() if turn > 1 then return start end end };
	end
	function player:GetUnits() return { GetCount = function() return self.count end }; end
	return player;
end
Players = { [0] = human(true), human(true), human(true), human(false), human(true) };
Game = { GetCurrentGameTurn = function() return turn end };
GameConfiguration = {
	IsHotseat = function() return hotseat end,
	GetStartTurn = function() return 1 end,
	GetStartEra = function() return "START_ERA" end,
};
UnitManager = { InitUnitValidAdjacentHex = function(pid, type, x, y, radius)
	eq(type, "UNIT_WARRIOR"); eq(x, 21); eq(y, 18); eq(radius, 3);
	if not ocean then Players[pid].count = Players[pid].count + 1 end
end };
GameInfo = {
	Modifiers = setmetatable({}, { __index = function(_, key)
		-- The Gathering Storm profile does not carry era boosts.
		if not key:find("BOOSTS") then return true end
	end }),
	Eras = setmetatable({}, { __index = function() return { EraType = era } end }),
};
local activate;
GameEvents = { PlayerTurnStarted = { Add = function(fn) activate = fn end } };
local function load(newGame)
	CivvisControlConfig = { HotseatAgentCheatLevels = { ["1"] = 4, ["2"] = 1, ["3"] = 4, ["4"] = 4 },
		HotseatAgentCheatNewGame = newGame };
	activate = nil;
	dofile("tools/civ6_control/mod/CivvisHotseatHandicap.lua");
end

hotseat = false;
load(true);
eq(activate, nil);
hotseat = true;
local gameplayEvents = GameEvents;
GameEvents = nil;
load(true);
eq(activate, nil);
GameEvents = gameplayEvents;
load(true);
activate(0);
activate(1);
activate(3);
eq(#Players[0].mods, 0);
eq(#Players[3].mods, 0);
eq(#Players[1].mods, 9);
eq(Players[1].mods[9], "CIVVIS_HANDICAP_4_RELIGIOUS_SETTLEMENTS_SETTLER_MODIFIER");
eq(Players[1].count, 6);
eq(Players[1]:GetProperty("CivvisHandicapLevel"), 4);

-- A failed sea placement is postponed, not lost or duplicated after reload.
ocean = true;
activate(2);
eq(#Players[2].mods, 8);
eq(Players[2].count, 2);
eq(Players[2]:GetProperty("CivvisHandicapOpeningWarriors"), 1);

-- A mismatched or older save does not get a new handicap even on turn one.
load(false);
activate(1);
activate(4);
eq(#Players[1].mods, 9);
eq(Players[1].count, 6);
eq(#Players[4].mods, 0);
turn, ocean = 2, false;
activate(2);
activate(2);
eq(Players[2].count, 3);
eq(#Players[2].mods, 8);

load(true);
turn, era = 1, "ERA_MODERN";
activate(4);
eq(#Players[4].mods, 0);
print("hotseat_handicap_test: ok");
