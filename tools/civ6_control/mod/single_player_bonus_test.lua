-- The AI's bonuses in a Single Player game (`HandicapSinglePlayer`, ai_bonuses.py): our
-- seat takes a level's whole package, a computer player the steps past its own, whoever
-- plays it, and a rival the CIVVIS engine plays although it counts as a person's just then.
local function eq(actual, expected)
	assert(actual == expected, tostring(actual) .. " ~= " .. tostring(expected))
end
local start = { GetX = function() return 21 end, GetY = function() return 18 end };
local function seat(isHuman)
	local player = { properties = {}, mods = {}, count = 2, human = isHuman };
	function player:IsHuman() return self.human end
	function player:GetProperty(key) return self.properties[key] end
	function player:SetProperty(key, value) self.properties[key] = value end
	function player:AttachModifierByID(id) self.mods[#self.mods + 1] = id end
	function player:GetStartingPlot() return start end
	function player:GetCities() return { GetCapitalCity = function() return start end }; end
	function player:GetUnits() return { GetCount = function() return self.count end }; end
	return player;
end
local turn, difficulty = 1, "DIFFICULTY_DEITY";
Game = { GetCurrentGameTurn = function() return turn end };
GameConfiguration = {
	IsHotseat = function() return false end,
	GetStartTurn = function() return 1 end,
	GetStartEra = function() return "START_ERA" end,
};
UnitManager = { InitUnitValidAdjacentHex = function(pid) Players[pid].count = Players[pid].count + 1; end };
GameInfo = {
	-- As the SQL makes them: no Settler at King, and none in the step from Deity to Lv 9.
	Modifiers = setmetatable({}, { __index = function(_, id)
		if id:find("^CIVVIS_HANDICAP_0_") and (id:find("BUILDER") or id:find("SETTLER")) then return nil end
		if id:find("RAISE_4_TO_5") and id:find("SETTLER") then return nil end
		if id:find("BOOSTS") then return nil end
		return id:find("^CIVVIS_HANDICAP_") and true or nil;
	end }),
	Eras = setmetatable({}, { __index = function() return { EraType = "ERA_ANCIENT" } end }),
	Difficulties = setmetatable({}, { __index = function(_, hash) return { DifficultyType = hash } end }),
};
PlayerConfigurations = setmetatable({}, { __index = function()
	return { GetHandicapTypeID = function() return difficulty end };
end });
ExposedMembers = {};
local activate, begin;
GameEvents = { PlayerTurnStarted = { Add = function(fn) activate = fn end } };
LuaEvents = { NewGameInitialized = { Add = function(fn) begin = fn end } };
local function load(config, seats)
	Players = {};
	for pid = 0, 5 do Players[pid] = seats and seats[pid] or seat(pid == 0); end
	CivvisControlConfig = config;
	ExposedMembers.CivvisHandicapReports = {};
	activate, begin = nil, nil;
	dofile("tools/civ6_control/mod/CivvisHotseatHandicap.lua");
end
local function heard(pid, status)
	local found = 0;
	for _, entry in ipairs(ExposedMembers.CivvisHandicapReports) do
		if entry.seat == pid and entry.status == status then found = found + 1 end
	end
	return found;
end

-- Our seat with Deity's bonuses, and two rivals at Lv 9: all of it as the game is made.
load({ HandicapSinglePlayer = true, HotseatAgentCheatNewGame = true, HotseatAgentCheatLevels = { ["0"] = 4 },
	HotseatFiraxisCheatLevels = { ["1"] = 5, ["3"] = 5 }, HotseatFiraxisBaseLevel = 4 });
eq(heard(-1, "loaded"), 1);
begin();
eq(#Players[0].mods, 9);
eq(Players[0].mods[4], "CIVVIS_HANDICAP_4_HIGH_DIFFICULTY_PRODUCTION_SCALING");
eq(Players[0].count, 2 + 4);
eq(Players[0]:GetProperty("CivvisHandicapLevel"), 4);
for _, pid in ipairs({ 1, 3 }) do
	eq(#Players[pid].mods, 8);
	eq(Players[pid].mods[1], "CIVVIS_HANDICAP_RAISE_4_TO_5_HIGH_DIFFICULTY_SCIENCE_SCALING");
	eq(Players[pid].count, 2 + 1);
	eq(Players[pid]:GetProperty("CivvisHandicapLevel"), 5);
end
eq(#Players[2].mods, 0);
-- The turns that follow give nothing twice and say nothing twice.
for _ = 1, 3 do
	for pid = 0, 5 do activate(pid); end
	turn = turn + 1;
end
eq(#Players[0].mods, 9);
eq(Players[1].count, 3);
for _, pid in ipairs({ 0, 1, 3 }) do eq(heard(pid, "applied"), 1); eq(heard(pid, "refused"), 0); end

-- A build that never says a game is new: each seat at its own first turn, a rival too that
-- the engine plays and that is marked as a person's while it does (CivvisSolo.lua).
turn = 1;
load({ HandicapSinglePlayer = true, HotseatAgentCheatNewGame = true, HotseatAgentCheatLevels = {},
	HotseatFiraxisCheatLevels = { ["2"] = 6 }, HotseatFiraxisBaseLevel = 4 });
Players[2].human = true;
activate(2);
eq(#Players[2].mods, 9);
eq(Players[2].count, 2 + 2);
eq(heard(2, "applied"), 1);

-- Prince's AI gets one step of yields and nothing else, so a seat that matches it does.
load({ HandicapSinglePlayer = true, HotseatAgentCheatNewGame = true, HotseatAgentCheatLevels = { ["0"] = 0 } });
begin();
eq(#Players[0].mods, 7);
eq(Players[0].mods[1], "CIVVIS_HANDICAP_0_HIGH_DIFFICULTY_SCIENCE_SCALING");
eq(Players[0].count, 2);
eq(Players[0]:GetProperty("CivvisHandicapLevel"), 0);

-- A save keeps what it has, and one without bonuses is given none.
local kept = seat(true);
kept.properties.CivvisHandicapLevel = 4;
turn = 60;
load({ HandicapSinglePlayer = true, HotseatAgentCheatNewGame = false, HotseatAgentCheatLevels = { ["0"] = 4 } }, { [0] = kept });
activate(0);
eq(#kept.mods, 0);
eq(heard(0, "carried"), 1);
load({ HandicapSinglePlayer = true, HotseatAgentCheatNewGame = false, HotseatAgentCheatLevels = { ["0"] = 4 } });
activate(0);
eq(#Players[0].mods, 0);
eq(heard(0, "refused"), 1);

-- Without the Single Player setting the script still sits out a game that is no Hot Seat one.
load({ HotseatAgentCheatNewGame = true, HotseatAgentCheatLevels = { ["0"] = 4 } });
eq(activate, nil);
print("single_player_bonus_test: ok");
