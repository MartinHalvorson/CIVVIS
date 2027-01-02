-- The Steam item's "CIVVIS bonuses" (rivals/Bonuses.lua in front of CivvisHotseatHandicap.lua,
-- packed by rivals/__init__.py `bonuses`): the level picked on the setup screen goes to the
-- computer players CIVVIS plays and to nobody else.
local function source(path)
	local file = assert(io.open("tools/civ6_control/" .. path, "rb"));
	local text = file:read("*a");
	file:close();
	return text;
end
local release = ...; -- verify --play supplies the built script and the selected ruleset's actual rows
local script = assert(loadstring(release and release.script or source("rivals/Observe.lua") .. source("rivals/Bonuses.lua")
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
local hotseat, turn, mode = false, 1;
Game = { GetCurrentGameTurn = function() return turn end, GetProperty = function() end };
GameConfiguration = {
	IsAnyMultiplayer = function() return hotseat or mode ~= nil end,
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
	setup, difficulty = { GAME_MODE = mode, CIVVIS_LINEUP = lineup, CIVVIS_BONUSES = level }, at or "DIFFICULTY_DEITY";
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

-- Check the shipped SQL and Lua together. The regular tests below can
-- also run without the game, using stand-ins for the modifier definitions.
if release then
	GameInfo.Modifiers, GameInfo.GlobalParameters = release.mods, release.params;
	GameConfiguration.IsHotseat = nil; -- gameplay has only GAME_MODE
	UnitManager.InitUnitValidAdjacentHex = function(pid, unit)
		local p = Players[pid];
		p[unit], p.count = (p[unit] or 0) + 1, p.count + 1;
	end;
	local checks = 0;
	for _, era in ipairs(release.eras) do
		GameInfo.Eras.START_ERA = { EraType = era };
		local military = release.params["CIVVIS_OPENING_" .. era].Value;
		for _, tableMode in ipairs({false, 208129763, 20463770}) do
			mode = tableMode or nil;
			for _, key in ipairs(release.levels) do
				local n = key == "fair4" and 4 or tonumber(key:sub(3));
				game("split", key, "DIFFICULTY_DEITY", mode and {2} or {});
				for id = 0, 5 do built(id, 1, 21, 18); end
				-- Reload after the first foundation. Neither a repeated
				-- event nor the turn hook should grant those units again.
				turn = 4;
				script();
				local order = 0;
				for id = 0, 5 do
					local p = Players[id];
					activate(id);
					for city = 1, 3 do built(id, city, 21, 18); end
					if people[id] then
						eq(next(p.properties), nil);
						eq(#p.mods + warriors(id), 0);
					else
						order = order + 1;
						local stock = order % 2 == 0;
						local steps = stock and 4 or math.max(0, n - 4);
						local paid = stock or (key ~= "fair4" and n >= 4);
						eq(p.properties.CivvisHandicapDifficulty, not stock and n or nil);
						eq(p.properties.CivvisHandicapLevel, not stock and paid and steps or nil);
						eq(p.properties.CivvisHandicapStockLevel, stock and 4 or nil);
						eq(#p.mods, paid and release.effects or 0);
						local prefix = stock and "HIGH_DIFFICULTY_" or "CIVVIS_HANDICAP_" .. steps .. "_HIGH_DIFFICULTY_";
						for _, name in ipairs(p.mods) do eq(name:sub(1, #prefix), prefix); end
						eq(p[military] or 0, steps);
						eq(p.UNIT_BUILDER or 0, math.floor((steps + 1)/2));
						eq(p.UNIT_SETTLER or 0, math.floor(steps/2));
						eq(warriors(id), 2*steps);
					end
				end
				checks = checks + 1;
			end
		end
	end
	return checks;
end

-- Every CIVVIS opponent a step past Deity, as the game is made and only once.
eq(game("mixed", "lv9"), "1:5(RAISE_4_TO_5) 2:5(RAISE_4_TO_5) 3:5(RAISE_4_TO_5) 4:5(RAISE_4_TO_5) 5:5(RAISE_4_TO_5)");
eq(warriors(1), 1);
eq(#Players[1].mods, #Players[5].mods);
eq(warriors(0), 0);
-- Beside Firaxis opponents, only ours; and none in a game that is all Firaxis.
eq(game("split", "lv10"), "1:6(RAISE_4_TO_6) 3:6(RAISE_4_TO_6) 5:6(RAISE_4_TO_6)");
eq(game("firaxis", "lv9"), "");
-- Match game difficulty: zero AI bonuses up through Lv 4 (Prince) for CIVVIS
-- seats while keeping stock Firaxis seats intact and matching King through Deity.
eq(game("mixed", "difficulty", "DIFFICULTY_PRINCE"), "");
for id = 1, 5 do
	eq(Players[id]:GetProperty("CivvisHandicapDifficulty"), 4);
	eq(Players[id]:GetProperty("CivvisHandicapLevel"), nil);
	eq(#Players[id].mods, 0);
	eq(warriors(id), 0);
end
eq(game("split", "difficulty", "DIFFICULTY_PRINCE"), "");
for _, id in ipairs({1, 3, 5}) do
	eq(Players[id]:GetProperty("CivvisHandicapDifficulty"), 4);
	eq(#Players[id].mods, 0);
end
for _, id in ipairs({2, 4}) do
	eq(Players[id]:GetProperty("CivvisHandicapStockLevel"), 0);
	eq(#Players[id].mods, 9);
end
eq(game("mixed", "difficulty", "DIFFICULTY_KING"), "1:1(1) 2:1(1) 3:1(1) 4:1(1) 5:1(1)");
eq(game("mixed", "difficulty", "DIFFICULTY_DEITY"), "1:4(4) 2:4(4) 3:4(4) 4:4(4) 5:4(4)");
-- Pre-existing save on "Match game difficulty" without property receipts carries cleanly.
do
	setup, difficulty = { CIVVIS_LINEUP = "mixed", CIVVIS_BONUSES = "difficulty" }, "DIFFICULTY_PRINCE";
	people, turn = { [0] = true }, 4;
	Players, ExposedMembers, activate, begin = {}, {}, nil, nil;
	for id = 0, 5 do Players[id] = seat(id); end
	script();
	for id = 0, 5 do activate(id); end
	for _, event in ipairs(ExposedMembers.CivvisHandicapReports or {}) do
		assert(event.status ~= "refused");
	end
end
eq(game("mixed", nil), "");
eq(activate, nil);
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
-- Unassisted Prince must suppress the game's own bonuses even on Deity.
-- Reopening before the turn advances must not pay the stock Prince step.
for _, native in ipairs({"DIFFICULTY_PRINCE", "DIFFICULTY_DEITY"}) do
	eq(game("split", "fair4", native), "");
	script();
	begin();
	for id = 0, 5 do
		activate(id);
		built(id, 11, 21, 18);
		local p = Players[id];
		if id == 0 then
			eq(next(p.properties), nil);
		elseif id % 2 == 1 then
			eq(p:GetProperty("CivvisHandicapDifficulty"), 4);
			eq(p:GetProperty("CivvisHandicapLevel"), nil);
			eq(p:GetProperty("CivvisHandicapStockLevel"), nil);
			eq(#p.mods, 0);
			eq(warriors(id), 0);
		else
			eq(p:GetProperty("CivvisHandicapStockLevel"), native == "DIFFICULTY_PRINCE" and 0 or 4);
			eq(#p.mods, 9);
			eq(p.mods[1], "HIGH_DIFFICULTY_SCIENCE_SCALING");
		end
	end
	local count = 0;
	for _, event in ipairs(ExposedMembers.CivvisHandicapReports) do
		if event.status == "applied" or event.status == "carried" then
			eq(event.fair_prince == true, event.seat % 2 == 1);
			if event.fair_prince then count = count + 1; end
		end
	end
	eq(count, 6);
end
game("split", "ai4", "DIFFICULTY_DEITY");
for _, event in ipairs(ExposedMembers.CivvisHandicapReports) do eq(event.fair_prince, nil); end
-- The host can be in any slot. Difficulty belongs to the original
-- Computer rows only. A person taking a seat gets no new city grants.
for _, network in ipairs({1161765858, 20463770, -413661464, 3881305832, 285185446}) do
	mode = network;
	for n = 1, 8 do
		game("split", n == 4 and "fair4" or "ai" .. n, "DIFFICULTY_PRINCE", { 2, 3 });
		for _, id in ipairs({0, 2, 3}) do
			eq(next(Players[id].properties), nil);
			eq(#Players[id].mods, 0);
		end
		for _, id in ipairs({1, 5}) do
			eq(Players[id]:GetProperty("CivvisHandicapDifficulty"), n);
			eq(#Players[id].mods, n >= 5 and 9 or 0);
			eq(warriors(id), math.max(0, n - 4));
		end
		eq(Players[4]:GetProperty("CivvisHandicapStockLevel"), 0);
	end
	people[1] = true;
	built(1, 11, 21, 18);
	eq(warriors(1), 4);
end
-- A disconnected person who looks like a computer at reload receives
-- neither an original package nor an override. Keep all four original
-- computers in the same order even with a gap in the lineup.
mode = 20463770;
Game.GetProperty = function(_, key) if key == "CivvisRivalsComputers1" then return "1,3,4,5" end end;
game("split", "ai8");
eq(next(Players[2].properties), nil);
eq(#Players[2].mods, 0);
eq(warriors(1), 4);
eq(warriors(4), 4);
eq(Players[3]:GetProperty("CivvisHandicapStockLevel"), 4);
eq(Players[5]:GetProperty("CivvisHandicapStockLevel"), 4);
Game.GetProperty = function() end;
mode = nil;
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
-- A later start uses the military unit in that ruleset and era.
do
	local init, kinds = UnitManager.InitUnitValidAdjacentHex, {};
	UnitManager.InitUnitValidAdjacentHex = function(pid, kind)
		kinds[pid] = kind;
		init(pid);
	end;
	GameInfo.Eras.START_ERA = { EraType = "ERA_INDUSTRIAL" };
	GameInfo.GlobalParameters = { CIVVIS_OPENING_ERA_INDUSTRIAL = { Value = "UNIT_PIKE_AND_SHOT" } };
	game("split", "ai8", "DIFFICULTY_KING");
	eq(kinds[1], "UNIT_PIKE_AND_SHOT");
	eq(kinds[2], "UNIT_PIKE_AND_SHOT");
	eq(warriors(1), 4);
	eq(warriors(2), 1);
	game("split", "fair4", "DIFFICULTY_DEITY");
	eq(warriors(1), 0);
	eq(warriors(2), 4);
	GameInfo.MajorStartingUnits = function()
		local nextRow = true;
		return function()
			if nextRow then
				nextRow = false;
				return { Era = "ERA_INDUSTRIAL", Unit = "UNIT_PIKEMAN", AiOnly = true, NotStartTile = true,
					MinDifficulty = "DIFFICULTY_KING", DifficultyDelta = 1 };
			end
		end
	end;
	game("mixed", "lv9", "DIFFICULTY_DEITY");
	eq(kinds[1], "UNIT_PIKEMAN");
	eq(warriors(1), 1);
	GameInfo.Eras.START_ERA = nil;
	UnitManager.InitUnitValidAdjacentHex = init;
end
-- With an incompatible opening the SQL keeps the game's own start.
GlobalParameters.CIVVIS_EXACT_OPENING = nil;
eq(game("mixed", "ai8", "DIFFICULTY_PRINCE"), "");
eq(warriors(1), 0);
print("workshop_bonuses_test: ok");
