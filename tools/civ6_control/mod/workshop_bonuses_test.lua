-- The Steam item's "CIVVIS bonuses" (rivals/Bonuses.lua in front of CivvisHotseatHandicap.lua,
-- packed by rivals/__init__.py `bonuses`): the level picked on the setup screen goes to the
-- computer players CIVVIS plays and to nobody else.
local function source(path)
	local file = assert(io.open("tools/civ6_control/" .. path, "rb"));
	local text = file:read("*a");
	file:close();
	return text;
end
local script = assert(loadstring(source("rivals/Observe.lua") .. source("rivals/Bonuses.lua")
	.. source("mod/CivvisHotseatHandicap.lua"), "CivvisBonuses.lua"));
local function eq(actual, expected)
	assert(actual == expected, tostring(actual) .. " ~= " .. tostring(expected))
end
local start = { GetX = function() return 21 end, GetY = function() return 18 end };
local setup, difficulty, people;
local function seat(id)
	local player = { properties = {}, mods = {}, count = 2 };
	function player:GetID() return id end
	function player:IsMajor() return true end
	function player:IsAlive() return true end
	function player:IsHuman() return people[id] == true end
	function player:GetProperty(key) if self.properties[key] ~= nil then return self.properties[key] end end
	function player:SetProperty(key, value) self.properties[key] = value end
	function player:AttachModifierByID(modifier) self.mods[#self.mods + 1] = modifier end
	function player:GetStartingPlot() return start end
	function player:GetCities() return { GetCapitalCity = function() return start end }; end
	function player:GetUnits() return { GetCount = function() return self.count end }; end
	return player;
end
local hotseat, turn = false, 1;
Game = { GetCurrentGameTurn = function() return turn end };
GameConfiguration = {
	IsAnyMultiplayer = function() return hotseat end,
	IsHotseat = function() return hotseat end,
	GetValue = function(key) return setup[key] end,
	GetStartTurn = function() return 1 end,
	GetStartEra = function() return "START_ERA" end,
};
UnitManager = { InitUnitValidAdjacentHex = function(pid) Players[pid].count = Players[pid].count + 1; end };
GameInfo = {
	Modifiers = setmetatable({}, { __index = function(_, id) return id:find("^CIVVIS_HANDICAP_") and true or nil end }),
	Eras = setmetatable({}, { __index = function() return { EraType = "ERA_ANCIENT" } end }),
	Difficulties = setmetatable({}, { __index = function(_, hash) return { DifficultyType = hash } end }),
};
PlayerConfigurations = setmetatable({}, { __index = function()
	return { GetHandicapTypeID = function() return difficulty end };
end });
PlayerManager = { GetWasEverAliveMajors = function()
	local list = {};
	for id = 0, 5 do list[#list + 1] = Players[id]; end
	return list;
end };
local activate, begin;
GameEvents = { PlayerTurnStarted = { Add = function(fn) activate = fn end } };
LuaEvents = { NewGameInitialized = { Add = function(fn) begin = fn end } };
-- One new game: who was given what, as "seat:level(first modifier's family)".
local function game(lineup, level, at, humans)
	setup, difficulty = { CIVVIS_LINEUP = lineup, CIVVIS_BONUSES = level }, at or "DIFFICULTY_DEITY";
	people, turn = { [0] = true }, 1;
	for _, id in ipairs(humans or {}) do people[id] = true; end
	Players, ExposedMembers, activate, begin = {}, {}, nil, nil;
	for id = 0, 5 do Players[id] = seat(id); end
	script();
	if begin ~= nil then begin(); end
	for id = 0, 5 do if activate ~= nil then activate(id); end end
	local given = {};
	for id = 0, 5 do
		local got = Players[id]:GetProperty("CivvisHandicapLevel");
		if got ~= nil then
			given[#given + 1] = id .. ":" .. got .. "(" .. Players[id].mods[1]:match("^CIVVIS_HANDICAP_(.-)_HIGH") .. ")";
		end
	end
	return table.concat(given, " ");
end
-- Warriors are the steps past the difficulty's own.
local function warriors(id) return Players[id].count - 2; end

-- Every CIVVIS opponent a step past Deity, as the game is made and only once.
eq(game("mixed", "lv9"), "1:5(RAISE_4_TO_5) 2:5(RAISE_4_TO_5) 3:5(RAISE_4_TO_5) 4:5(RAISE_4_TO_5) 5:5(RAISE_4_TO_5)");
eq(warriors(1), 1);
eq(#Players[1].mods, #Players[5].mods);
eq(warriors(0), 0);
-- Beside Firaxis opponents, only ours; and none in a game that is all Firaxis.
eq(game("split", "lv10"), "1:6(RAISE_4_TO_6) 3:6(RAISE_4_TO_6) 5:6(RAISE_4_TO_6)");
eq(game("firaxis", "lv9"), "");
-- As your difficulty: nothing at all, and no hook.
eq(game("mixed", "difficulty"), "");
eq(activate, nil);
eq(game("mixed", nil), "");
-- A person on Prince against Deity's bonuses. Below Prince the game pays its AI nothing,
-- so there a seat gets the whole package.
eq(game("holy", "lv8", "DIFFICULTY_PRINCE"), "1:4(RAISE_0_TO_4) 2:4(RAISE_0_TO_4) 3:4(RAISE_0_TO_4) 4:4(RAISE_0_TO_4) 5:4(RAISE_0_TO_4)");
eq(warriors(2), 4);
eq(game("split", "lv5", "DIFFICULTY_SETTLER"), "1:1(1) 3:1(1) 5:1(1)");
-- Never lower than the difficulty gives.
eq(game("mixed", "lv6"), "");
-- Hot Seat: the people at the table are counted out first.
hotseat = true;
eq(game("split", "lv9", "DIFFICULTY_DEITY", { 1 }), "2:5(RAISE_4_TO_5) 4:5(RAISE_4_TO_5)");
print("workshop_bonuses_test: ok");
