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
	function player:GetProperty(key) if self.properties[key] ~= nil then return self.properties[key] end end
	function player:SetProperty(key, value) self.properties[key] = value end
	function player:AttachModifierByID(id) self.mods[#self.mods + 1] = id end
	function player:GetStartingPlot() return start end
	function player:GetCities()
		return { GetCapitalCity = function() return start end,
			FindID = function(_, id) return { GetOriginalOwner = function() return self.founder or self.id end,
				GetX = start.GetX, GetY = start.GetY } end };
	end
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
local placed = {};
UnitManager = { InitUnitValidAdjacentHex = function(pid, unit)
	Players[pid].count = Players[pid].count + 1;
	placed[#placed + 1] = pid .. ":" .. unit:gsub("UNIT_", "");
end };
GameInfo = {
	Modifiers = setmetatable({}, { __index = function(_, id)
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
local activate, begin, built;
GameEvents = { PlayerTurnStarted = { Add = function(fn) activate = fn end },
	CityBuilt = { Add = function(fn) built = fn end } };
LuaEvents = { NewGameInitialized = { Add = function(fn) begin = fn end } };
local function load(config, seats)
	Players = {};
	for pid = 0, 5 do Players[pid] = seats and seats[pid] or seat(pid == 0); Players[pid].id = pid; end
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
eq(#Players[0].mods, 7);
eq(Players[0].mods[4], "CIVVIS_HANDICAP_4_HIGH_DIFFICULTY_PRODUCTION_SCALING");
eq(Players[0].count, 2 + 4);
eq(Players[0]:GetProperty("CivvisHandicapLevel"), 4);
for _, pid in ipairs({ 1, 3 }) do
	eq(#Players[pid].mods, 7);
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
eq(#Players[0].mods, 7);
eq(Players[1].count, 3);
for _, pid in ipairs({ 0, 1, 3 }) do eq(heard(pid, "applied"), 1); eq(heard(pid, "refused"), 0); end

-- Each city founded brings one Settler and one Builder, as Civ VI's own AI gets them, until
-- the level's number is reached. What a raised rival gets here comes after its own.
local function founds(pid, cities)
	placed = {};
	-- Twice each: two mods load the script, and one city is still one city.
	for id = 1, cities do built(pid, id, 21, 18); built(pid, id, 21, 18); end
	return table.concat(placed, " ");
end
eq(founds(0, 5), "0:SETTLER 0:BUILDER 0:SETTLER 0:BUILDER");
eq(heard(0, "city_units"), 2);
eq(founds(1, 5), "1:BUILDER");
eq(Players[1]:GetProperty("CivvisHandicapCities"), 5);
eq(founds(2, 3), "");
-- Nor does a seat without bonuses, a city-state's among them, bring any or fail.
eq(founds(5, 1), "");
eq(heard(5, "failed"), 0);
-- A city taken from somebody is no city founded.
Players[3].founder = 4;
eq(founds(3, 3), "");
Players[3].founder = nil;
eq(founds(3, 3), "3:BUILDER");

-- A build that never says a game is new: each seat at its own first turn, a rival too that
-- the engine plays and that is marked as a person's while it does (CivvisSolo.lua).
turn = 1;
load({ HandicapSinglePlayer = true, HotseatAgentCheatNewGame = true, HotseatAgentCheatLevels = {},
	HotseatFiraxisCheatLevels = { ["2"] = 6 }, HotseatFiraxisBaseLevel = 4 });
Players[2].human = true;
activate(2);
eq(#Players[2].mods, 7);
eq(Players[2].count, 2 + 2);
eq(heard(2, "applied"), 1);

-- Prince's AI gets one step of yields and nothing else, so a seat that matches it does.
load({ HandicapSinglePlayer = true, HotseatAgentCheatNewGame = true, HotseatAgentCheatLevels = { ["0"] = 0 } });
begin();
eq(#Players[0].mods, 7);
eq(Players[0].mods[1], "CIVVIS_HANDICAP_0_HIGH_DIFFICULTY_SCIENCE_SCALING");
eq(Players[0].count, 2);
eq(Players[0]:GetProperty("CivvisHandicapLevel"), 0);

-- The controller's first Builder is blocked. Reload with no surviving
-- cities, then find land again. Only the overdue Builder should arrive.
local cfg = { HandicapSinglePlayer = true, HotseatAgentCheatNewGame = true,
	HotseatAgentCheatLevels = { ["0"] = 1 } };
load(cfg);
begin();
local original = UnitManager.InitUnitValidAdjacentHex;
UnitManager.InitUnitValidAdjacentHex = function() end
eq(founds(0, 1), "");
eq(heard(0, "city_pending"), 1);
eq(heard(0, "city_units"), 0);
local founder, capital = Players[0], nil;
function founder:GetCities()
	return { FindID = function() end, GetCapitalCity = function() return capital end };
end
turn, cfg.HotseatAgentCheatNewGame = 2, false;
UnitManager.InitUnitValidAdjacentHex = original;
load(cfg, { [0] = founder });
activate(0);
eq(heard(0, "carried"), 1);
eq(heard(0, "city_pending"), 1);
eq(#placed, 0);
turn, capital = 3, start;
activate(0);
activate(0);
eq(heard(0, "city_units"), 1);
eq(heard(0, "failed"), 0);
eq(table.concat(placed, " "), "0:BUILDER");

-- A placement can throw before or after Civ VI changes the unit count.
-- In a new game and on reload, only the unpaid part is still due.
for _, after in ipairs({ false, true }) do
	local game = { HandicapSinglePlayer = true, HotseatAgentCheatNewGame = true,
		HotseatAgentCheatLevels = { ["0"] = 4 } };
	turn, placed = 1, {};
	load(game);
	local function interrupt(kind)
		UnitManager.InitUnitValidAdjacentHex = function(pid, unit, ...)
			if unit ~= kind or after then original(pid, unit, ...); end
			if unit == kind then error("placement interrupted"); end
		end
	end
	interrupt("UNIT_WARRIOR");
	begin();
	local p = Players[0];
	eq(p:GetProperty("CivvisHandicapOpeningWarriors"), 6 - p.count);
	UnitManager.InitUnitValidAdjacentHex = original;
	activate(0);
	eq(p.count, 6);
	interrupt("UNIT_BUILDER");
	founds(0, 1);
	eq(heard(0, after and "city_units" or "city_pending"), 1);
	UnitManager.InitUnitValidAdjacentHex = original;
	game.HotseatAgentCheatNewGame = false;
	-- A same-turn reload must remember the debt without another attempt.
	load(game, { [0] = p });
	activate(0);
	activate(0);
	eq(heard(0, "city_pending"), after and 0 or 1);
	eq(p.count, after and 8 or 7);
	turn = 2;
	load(game, { [0] = p });
	activate(0);
	activate(0);
	built(0, 1, 21, 18);
	eq(table.concat(placed, " "), "0:SETTLER 0:BUILDER");
	eq(p.count, 8);
	eq(p:GetProperty("CivvisHandicapWaitingCities"), nil);
end

-- The app and controller remember any failure in the session. A refusal
-- during setup is provisional until the first turn hook tries again.
for _, failure in ipairs({ "once", "always", "throws" }) do
	turn = 1;
	load({ HandicapSinglePlayer = true, HotseatAgentCheatNewGame = true,
		HotseatAgentCheatLevels = { ["0"] = 4 } });
	local p = Players[0];
	local attach, attempts = p.AttachModifierByID, 0;
	function p:AttachModifierByID(id)
		attempts = attempts + 1;
		if #self.mods == 3 then
			if failure == "throws" then error("interrupted"); end
			if failure == "always" or attempts == 4 then return false; end
		end
		attach(self, id);
	end
	begin();
	eq(#p.mods, 3);
	eq(heard(0, "applied"), 0);
	eq(heard(0, "failed"), failure == "throws" and 1 or 0);
	activate(0);
	eq(heard(0, "failed"), failure == "once" and 0 or 1);
	eq(heard(0, "applied"), failure == "once" and 1 or 0);
	eq(#p.mods, failure == "once" and 7 or 3);
	eq(p.count, failure == "once" and 6 or 2);
end

-- A no-bonus choice cannot validate a partial higher grant.
turn = 1;
local partial = seat(true);
partial.properties.CivvisHandicapPartial = { level = 4, next = 2 };
load({ HandicapSinglePlayer = true, HandicapHumanDifficulty = 1,
	HotseatAgentCheatNewGame = true, HotseatAgentCheatLevels = { ["0"] = -3 } }, { [0] = partial });
begin();
eq(heard(0, "refused"), 1);
eq(partial:GetProperty("CivvisHandicapDifficulty"), nil);

-- A save keeps what it has, and one without bonuses is given none.
local kept = seat(true);
kept.properties.CivvisHandicapLevel = 4;
turn = 60;
load({ HandicapSinglePlayer = true, HotseatAgentCheatNewGame = false, HotseatAgentCheatLevels = { ["0"] = 4 } }, { [0] = kept });
activate(0);
eq(#kept.mods, 0);
eq(heard(0, "carried"), 1);

-- With no capital a Warrior is still due. Even a request for Settler
-- cannot erase the saved Deity grant or repeat its modifiers.
local site;
function kept:GetCities() return { GetCapitalCity = function() return site end }; end
kept.properties.CivvisHandicapOpeningWarriors = 1;
load({ HandicapSinglePlayer = true, HotseatAgentCheatNewGame = false,
	HandicapHumanDifficulty = 1, HotseatAgentCheatLevels = { ["0"] = -3 } }, { [0] = kept });
activate(0);
eq(heard(0, "kept"), 1);
eq(heard(0, "warriors"), 1);
local reports = ExposedMembers.CivvisHandicapReports;
eq(reports[#reports].pending, 1);
eq(reports[#reports].added, 0);
turn, site = turn + 1, start;
activate(0);
activate(0);
eq(reports[#reports].pending, 0);
eq(reports[#reports].added, 1);
eq(kept.count, 3);
eq(#kept.mods, 0);
eq(kept.properties.CivvisHandicapLevel, 4);
-- Warlord has no step property. A legacy command must still recognize it.
local low = seat(true);
low.properties.CivvisHandicapDifficulty = 3;
load({ HandicapSinglePlayer = true, HotseatAgentCheatNewGame = false,
	HotseatAgentCheatLevels = { ["0"] = 4 } }, { [0] = low });
activate(0);
activate(0);
eq(heard(0, "kept"), 1);
eq(heard(0, "refused"), 0);
eq(ExposedMembers.CivvisHandicapReports[2].saved, -1);
eq(low.properties.CivvisHandicapLevel, nil);
eq(#low.mods, 0);
load({ HandicapSinglePlayer = true, HotseatAgentCheatNewGame = false, HotseatAgentCheatLevels = { ["0"] = 4 } });
activate(0);
eq(#Players[0].mods, 0);
eq(heard(0, "refused"), 1);

-- Identical bonuses in a split game still identify each opponent.
turn, difficulty = 1, "DIFFICULTY_DEITY";
GlobalParameters = { CIVVIS_EXACT_OPENING = 1 };
GameInfo.Modifiers = setmetatable({}, { __index = function() return true end });
local split = { HandicapSinglePlayer = true, HandicapExact = true, HotseatAgentCheatNewGame = true,
	HotseatFiraxisCheatLevels = { ["1"] = 4, ["2"] = "stock" } };
load(split);
begin();
for _, status in ipairs({ "applied", "carried" }) do
	if status == "carried" then
		turn, split.HotseatAgentCheatNewGame = 2, false;
		load(split, Players);
		activate(1);
		activate(2);
	end
	eq(heard(1, status), 1);
	eq(heard(2, status), 1);
	for _, entry in ipairs(ExposedMembers.CivvisHandicapReports) do
		if entry.status == status then
			eq(entry.level, 4);
			eq(entry.stock, entry.seat == 2);
		end
	end
end

-- Without the Single Player setting the script still sits out a game that is no Hot Seat one.
load({ HotseatAgentCheatNewGame = true, HotseatAgentCheatLevels = { ["0"] = 4 } });
eq(activate, nil);
print("single_player_bonus_test: ok");
