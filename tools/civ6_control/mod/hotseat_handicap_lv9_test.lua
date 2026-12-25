-- The scale of cheating past Deity, in the gameplay script: a CIVVIS seat at
-- level 5 or 6 takes the whole Lv 9 or Lv 10 package, and a row Civ VI's own
-- AI plays (`HotseatFiraxisCheatLevels`, `--firaxis-cheat-level`) takes only
-- the steps over the bonuses the game already gives it at its Difficulty.
-- CivvisHotseatHandicap.sql's amounts are HandicapSQLTest's.
local function eq(actual, expected)
	assert(actual == expected, tostring(actual) .. " ~= " .. tostring(expected))
end
local turn = 1;
local start = { GetX = function() return 21 end, GetY = function() return 18 end };
local function seat(isHuman)
	local player = { properties = {}, mods = {}, count = 2 };
	function player:IsHuman() return isHuman end
	function player:GetProperty(key) return self.properties[key] end
	function player:SetProperty(key, value) self.properties[key] = value end
	function player:AttachModifierByID(id) self.mods[#self.mods + 1] = id end
	function player:GetStartingPlot() return start end
	function player:GetCities() return { GetCapitalCity = function() return start end }; end
	function player:GetUnits() return { GetCount = function() return self.count end }; end
	return player;
end
-- Seats 0 and 1 are CIVVIS's (Hot Seat humans); 2 to 5 are Civ VI's own AI.
local difficulties = { [2] = "DIFFICULTY_DEITY", [3] = "DIFFICULTY_DEITY",
	[4] = "DIFFICULTY_EMPEROR", [5] = "DIFFICULTY_PRINCE" };
local function build()
	Players = { [0] = seat(true), seat(true), seat(false), seat(false), seat(false), seat(false),
		seat(true), seat(false) };
end
Game = { GetCurrentGameTurn = function() return turn end };
GameConfiguration = {
	IsHotseat = function() return true end,
	GetStartTurn = function() return 1 end,
	GetStartEra = function() return "START_ERA" end,
};
UnitManager = { InitUnitValidAdjacentHex = function(pid, type)
	eq(type, "UNIT_WARRIOR");
	Players[pid].count = Players[pid].count + 1;
end };
-- The clones the SQL makes: every whole level, and a raise only where it adds
-- something (5 over 4 adds a Builder and no Settler; 6 over 4 adds both; the
-- Gathering Storm profile carries no era boosts).
local function exists(id)
	if id:find("BOOSTS") then return false end
	local base, level = id:match("^CIVVIS_HANDICAP_RAISE_(%d)_TO_(%d)_");
	if base == nil then return id:match("^CIVVIS_HANDICAP_%d_") ~= nil end
	if id:find("BUILDER") then return ({ ["0>5"] = true, ["4>5"] = true, ["4>6"] = true, ["2>6"] = true })[base .. ">" .. level] == true end
	if id:find("SETTLER") then return ({ ["0>5"] = true, ["4>6"] = true, ["2>6"] = true })[base .. ">" .. level] == true end
	return true;
end
local readable = true;
GameInfo = {
	Modifiers = setmetatable({}, { __index = function(_, key) if exists(key) then return true end end }),
	Eras = setmetatable({}, { __index = function() return { EraType = "ERA_ANCIENT" } end }),
	Difficulties = setmetatable({}, { __index = function(_, hash)
		if readable then return { DifficultyType = hash } end
	end, __call = function() return function() end end }),
};
PlayerConfigurations = setmetatable({}, { __index = function(_, pid)
	return { GetHandicapTypeID = function() return difficulties[pid] end };
end });
ExposedMembers = {};
local activate;
GameEvents = { PlayerTurnStarted = { Add = function(fn) activate = fn end } };
local function load(config)
	config.HotseatAgentCheatNewGame = config.HotseatAgentCheatNewGame ~= false;
	CivvisControlConfig = config;
	ExposedMembers.CivvisHandicapReports = {};
	activate = nil;
	dofile("tools/civ6_control/mod/CivvisHotseatHandicap.lua");
end
local function last(pid)
	local found = nil;
	for _, entry in ipairs(ExposedMembers.CivvisHandicapReports) do
		if entry.seat == pid and entry.status ~= "warriors" then found = entry end
	end
	return found;
end

-- CIVVIS seats at Lv 9 and Lv 10: the whole package, five and six Warriors.
build();
load({ HotseatAgentCheatLevels = { ["0"] = 5, ["1"] = 6 } });
activate(0);
activate(1);
eq(#Players[0].mods, 9);
eq(Players[0].mods[1], "CIVVIS_HANDICAP_5_HIGH_DIFFICULTY_SCIENCE_SCALING");
eq(Players[0].mods[9], "CIVVIS_HANDICAP_5_RELIGIOUS_SETTLEMENTS_SETTLER_MODIFIER");
eq(Players[0].count, 2 + 5);
eq(Players[0]:GetProperty("CivvisHandicapLevel"), 5);
eq(Players[1].mods[8], "CIVVIS_HANDICAP_6_FERTILITY_RITES_BUILDER_MODIFIER");
eq(Players[1].count, 2 + 6);
eq(last(1).level, 6);
eq(last(1).base, nil);

-- A level past the top of the scale is nobody's.
build();
load({ HotseatAgentCheatLevels = { ["0"] = 7 } });
activate(0);
eq(#Players[0].mods, 0);
eq(last(0), nil);

-- Civ VI's own AI at Deity raised to Lv 9: one step of each scaling, one
-- Builder, no Settler, one Warrior. To Lv 10: two steps, a Builder and a
-- Settler, two Warriors. An Emperor AI raised to Lv 10 takes the four steps
-- from its own level.
build();
load({ HotseatFiraxisCheatLevels = { ["2"] = 5, ["3"] = 6, ["4"] = 6, ["5"] = 5, ["6"] = 5, ["7"] = 4 } });
for pid = 0, 7 do activate(pid) end
eq(#Players[0].mods, 0);
eq(#Players[2].mods, 8);
eq(Players[2].mods[1], "CIVVIS_HANDICAP_RAISE_4_TO_5_HIGH_DIFFICULTY_SCIENCE_SCALING");
eq(Players[2].mods[7], "CIVVIS_HANDICAP_RAISE_4_TO_5_HIGH_DIFFICULTY_COMBAT_SCALING");
eq(Players[2].mods[8], "CIVVIS_HANDICAP_RAISE_4_TO_5_FERTILITY_RITES_BUILDER_MODIFIER");
eq(Players[2].count, 2 + 1);
eq(Players[2]:GetProperty("CivvisHandicapLevel"), 5);
eq(last(2).status, "applied");
eq(last(2).level, 5);
eq(last(2).base, 4);
eq(last(2).attachments, 8);
eq(#Players[3].mods, 9);
eq(Players[3].mods[9], "CIVVIS_HANDICAP_RAISE_4_TO_6_RELIGIOUS_SETTLEMENTS_SETTLER_MODIFIER");
eq(Players[3].count, 2 + 2);
eq(Players[4].mods[1], "CIVVIS_HANDICAP_RAISE_2_TO_6_HIGH_DIFFICULTY_SCIENCE_SCALING");
eq(Players[4].count, 2 + 4);
eq(last(4).base, 2);
-- A Prince AI has one step of yields of its own, so it takes the raise from 0.
eq(Players[5].mods[1], "CIVVIS_HANDICAP_RAISE_0_TO_5_HIGH_DIFFICULTY_SCIENCE_SCALING");
eq(#Players[5].mods, 9);
eq(Players[5].count, 2 + 5);
eq(last(5).base, 0);
-- A Hot Seat human is not a Firaxis row.
eq(#Players[6].mods, 0);
eq(last(6).status, "refused");
eq(last(6).why, "the row is a Hot Seat human, not Civ VI's own AI");
-- A row can only be raised: a Deity AI already plays at level 4.
difficulties[7] = "DIFFICULTY_DEITY";
build();
load({ HotseatFiraxisCheatLevels = { ["7"] = 4 } });
activate(7);
eq(#Players[7].mods, 0);
eq(last(7).status, "refused");
eq(last(7).why, "its row's Difficulty already gives Civ VI's AI level 4; a Firaxis row can only be raised");

-- A second turn, and a loaded save, add nothing: the level is in the save.
build();
load({ HotseatFiraxisCheatLevels = { ["2"] = 5 } });
activate(2);
turn = 2;
activate(2);
eq(#Players[2].mods, 8);
eq(Players[2].count, 3);
local kept = Players[2];
load({ HotseatFiraxisCheatLevels = { ["2"] = 5 }, HotseatAgentCheatNewGame = false });
Players[2] = kept;
activate(2);
eq(#Players[2].mods, 8);
eq(last(2).status, "carried");
turn = 1;

-- If the game will not say the row's Difficulty, the harness's record of it
-- stands in; with neither, nothing is attached and the reason is said.
readable = false;
build();
load({ HotseatFiraxisCheatLevels = { ["2"] = 6 }, HotseatFiraxisBaseLevel = 4 });
activate(2);
eq(Players[2].mods[1], "CIVVIS_HANDICAP_RAISE_4_TO_6_HIGH_DIFFICULTY_SCIENCE_SCALING");
build();
load({ HotseatFiraxisCheatLevels = { ["2"] = 6 } });
activate(2);
eq(#Players[2].mods, 0);
eq(last(2).why, "the game did not say the row's Difficulty");
print("hotseat_handicap_lv9_test: ok");
