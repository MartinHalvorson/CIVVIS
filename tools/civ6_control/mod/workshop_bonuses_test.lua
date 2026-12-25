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
	-- No value at all, not nil, for a setting the game was not begun with, as Civ VI does.
	GetValue = function(key) if setup[key] ~= nil then return setup[key] end end,
	GetStartTurn = function() return 1 end,
	GetStartEra = function() return "START_ERA" end,
};
UnitManager = { InitUnitValidAdjacentHex = function(pid) Players[pid].count = Players[pid].count + 1; end };
GlobalParameters = { CIVVIS_EXACT_OPENING = 1 };
GameInfo = {
	Modifiers = setmetatable({}, { __index = function(_, id) return (id:find("^CIVVIS_HANDICAP_") or id:find("^HIGH_DIFFICULTY_")) and true or nil end }),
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
local activate, begin, built;
GameEvents = { PlayerTurnStarted = { Add = function(fn) activate = fn end },
	CityBuilt = { Add = function(fn) built = fn end } };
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
-- Match game difficulty: nothing at all, and no hook.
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
-- Exact choices can be higher or lower than the table. A split lineup
-- restores the original Firaxis effects only to the other computer rows.
hotseat = false;
for n = 1, 8 do
	game("split", "ai" .. n);
	for id = 1, 5 do
		local p = Players[id];
		if id % 2 == 1 then
			eq(p:GetProperty("CivvisHandicapDifficulty"), n);
			eq(p:GetProperty("CivvisHandicapLevel"), n >= 4 and n - 4 or nil);
			eq(p:GetProperty("CivvisHandicapStockLevel"), nil);
			eq(#p.mods, n >= 4 and 9 or 0);
			eq(warriors(id), math.max(n - 4, 0));
		else
			eq(p:GetProperty("CivvisHandicapDifficulty"), nil);
			eq(p:GetProperty("CivvisHandicapLevel"), nil);
			eq(p:GetProperty("CivvisHandicapStockLevel"), 4);
			eq(#p.mods, 9);
			eq(p.mods[1], "HIGH_DIFFICULTY_SCIENCE_SCALING");
			eq(warriors(id), 4);
		end
	end
	eq(#Players[0].mods, 0);
	-- Reload with one of our seats still temporarily human. Never cache
	-- a different split during that transition, or pay a second time.
	turn, people[1] = 4, true;
	script();
	activate(2);
	people[1] = false;
	for id = 0, 5 do activate(id); end
	eq(#Players[1].mods, n >= 4 and 9 or 0);
	eq(#Players[2].mods, 9);
	eq(warriors(1), math.max(n - 4, 0));
	eq(warriors(2), 4);
end
-- A crowded capital has room only two hexes away. Retry both civilians,
-- then leave the next foundation its own share and ignore the earlier one.
game("split", "ai8", "DIFFICULTY_PRINCE");
local original = UnitManager.InitUnitValidAdjacentHex;
UnitManager.InitUnitValidAdjacentHex = function(id, kind, x, y, radius)
	if radius >= 2 then original(id) end
end
local count = Players[1].count;
built(1, 11, 21, 18);
eq(Players[1].count, count + 2);
built(1, 12, 24, 21);
built(1, 11, 21, 18);
eq(Players[1].count, count + 4);
eq(Players[1]:GetProperty("CivvisHandicapCities"), 2);
UnitManager.InitUnitValidAdjacentHex = original;

-- The first city fits only the Settler. The second fits neither. Two
-- scripts, a reload and another city cannot duplicate either grant.
game("split", "ai8", "DIFFICULTY_PRINCE");
local p, calls, grants = Players[1], 0, {};
local function waiting() return p:GetProperty("CivvisHandicapWaitingCities") end
local function origin(x)
	return { GetX=function() return x end, GetY=function() return 18 end,
		GetOriginalOwner=function() return 1 end };
end
function p:GetCities()
	return { FindID=function(_, id) if id == 11 then return origin(21) end end,
		GetCapitalCity=function() return origin(30) end };
end
UnitManager.InitUnitValidAdjacentHex = function(id, kind, x, y, radius)
	calls = calls + 1;
	if turn == 1 and (kind == "UNIT_BUILDER" or x ~= 21) then return; end
	if turn == 2 and x == 30 then return; end
	grants[#grants + 1] = x .. ":" .. kind;
	original(id);
end
local first, onTurn = built, activate;
built(1, 11, 21, 18);
built(1, 12, 24, 19);
eq(#waiting(), 2);
eq(#grants, 1);
eq(calls, 10);
turn = 2;
script();
activate(1);
onTurn(1);
first(1, 11, 21, 18);
built(1, 12, 24, 19);
eq(#waiting(), 1);
eq(calls, 17); -- one Builder placed, the other pair waits until next turn
turn = 3;
onTurn(1);
activate(1);
eq(waiting(), nil);
eq(p:GetProperty("CivvisHandicapCities"), 2);
eq(table.concat(grants, " "), "21:UNIT_SETTLER 21:UNIT_BUILDER 30:UNIT_SETTLER 30:UNIT_BUILDER");
local complete, delayed = 0, 0;
for _, event in ipairs(ExposedMembers.CivvisHandicapReports) do
	if event.status == "city_units" then
		complete = complete + 1;
		eq(event.settlers, 1);
		eq(event.builders, 1);
	elseif event.status == "city_pending" then
		delayed = delayed + 1;
		eq(event.settlers, event.city - 1);
		eq(event.builders, 1);
	end
end
eq(complete, 2);
eq(delayed, 3);
UnitManager.InitUnitValidAdjacentHex = original;
game("split", "ai8", "DIFFICULTY_SETTLER");
eq(warriors(1), 4);
eq(#Players[2].mods, 0);
hotseat = true;
game("split", "ai5", "DIFFICULTY_PRINCE", { 1 });
eq(#Players[1].mods, 0);
eq(warriors(2), 1);
eq(Players[3]:GetProperty("CivvisHandicapStockLevel"), 0);
-- With an incompatible opening the SQL keeps the game's own start.
GlobalParameters.CIVVIS_EXACT_OPENING = nil;
eq(game("mixed", "ai8", "DIFFICULTY_PRINCE"), "");
eq(warriors(1), 0);
print("workshop_bonuses_test: ok");
