-- Exercise the shipped gameplay script against host-shaped Lua APIs. The
-- SQLite test independently checks each modifier's values.
local function eq(actual, expected)
	assert(actual == expected, tostring(actual) .. " ~= " .. tostring(expected))
end
local turn, hotseat, ocean, era = 1, true, false, "ERA_ANCIENT";
local start = { GetX = function() return 21 end, GetY = function() return 18 end };
local function human(isHuman)
	local player = { properties = {}, mods = {}, count = 2 };
	function player:IsHuman() return isHuman end
	function player:GetProperty(key) if self.properties[key] ~= nil then return self.properties[key] end end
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
eq(#Players[1].mods, 7);
eq(Players[1].mods[7], "CIVVIS_HANDICAP_4_HIGH_DIFFICULTY_COMBAT_SCALING");
eq(Players[1].count, 6);
eq(Players[1]:GetProperty("CivvisHandicapLevel"), 4);

-- A failed sea placement is postponed, not lost or duplicated after reload.
ocean = true;
activate(2);
eq(#Players[2].mods, 7);
eq(Players[2].count, 2);
eq(Players[2]:GetProperty("CivvisHandicapOpeningWarriors"), 1);

-- A mismatched or older save does not get a new handicap even on turn one.
load(false);
activate(1);
activate(4);
eq(#Players[1].mods, 7);
eq(Players[1].count, 6);
eq(#Players[4].mods, 0);
turn, ocean = 2, false;
activate(2);
activate(2);
eq(Players[2].count, 3);
eq(#Players[2].mods, 7);

load(true);
turn, era = 1, "ERA_MODERN";
activate(4);
eq(#Players[4].mods, 0);
-- "row" (the quick game): each seat gets the bonuses of the Difficulty its row
-- is set to, as Civ VI's own AI would; Prince and below get none, and say so.
local function hash(name) return #name * 7919 + name:byte(-1) end
DB = { MakeHash = hash };
local DIFFICULTIES = { "DIFFICULTY_SETTLER", "DIFFICULTY_PRINCE", "DIFFICULTY_KING",
	"DIFFICULTY_IMMORTAL", "DIFFICULTY_DEITY" };
GameInfo.Difficulties = function()
	local i = 0;
	return function()
		i = i + 1;
		if DIFFICULTIES[i] then return { DifficultyType = DIFFICULTIES[i] } end
	end
end
local rows = { [1] = "DIFFICULTY_DEITY", [2] = "DIFFICULTY_PRINCE", [3] = "DIFFICULTY_IMMORTAL",
	[4] = "DIFFICULTY_DEITY", [5] = "DIFFICULTY_KING" };
PlayerConfigurations = setmetatable({}, { __index = function(_, pid)
	if rows[pid] == nil then return nil end
	return { GetHandicapTypeID = function() return rows[pid] == "unknown" and -1 or hash(rows[pid]) end };
end });
ExposedMembers = {};
Players = { [0] = human(true), human(true), human(true), human(true), human(false), human(true) };
rows[5] = "unknown";
turn, era, ocean = 1, "ERA_ANCIENT", false;
CivvisControlConfig = { HotseatAgentCheatLevels = { ["1"] = "row", ["2"] = "row", ["3"] = "row",
	["4"] = "row", ["5"] = "row" }, HotseatAgentCheatNewGame = true };
-- A game set up by hand (no `CIVVIS_QUICK_TABLE`): no bonus follows a row's
-- Difficulty, and each seat says so once.
local configured = {};
GameConfiguration.GetValue = function(key) return configured[key] end;
activate = nil;
dofile("tools/civ6_control/mod/CivvisHotseatHandicap.lua");
activate(1);
activate(1);
eq(#Players[1].mods, 0);
-- The script says once that it loaded (seat -1), then each seat its own word.
eq(#ExposedMembers.CivvisHandicapReports, 2);
eq(ExposedMembers.CivvisHandicapReports[1].seat, -1);
eq(ExposedMembers.CivvisHandicapReports[1].status, "loaded");
eq(ExposedMembers.CivvisHandicapReports[2].status, "none");
assert(ExposedMembers.CivvisHandicapReports[2].why:find("set up by hand"));
ExposedMembers = {};
configured.CIVVIS_QUICK_TABLE = "DIFFICULTY_DEITY";
activate = nil;
dofile("tools/civ6_control/mod/CivvisHotseatHandicap.lua");
for pid = 0, 5 do activate(pid) end
eq(#Players[0].mods, 0);
eq(#Players[1].mods, 7);
eq(Players[1]:GetProperty("CivvisHandicapLevel"), 4);
eq(Players[1].mods[1], "CIVVIS_HANDICAP_4_HIGH_DIFFICULTY_SCIENCE_SCALING");
eq(#Players[2].mods, 0);
eq(Players[2]:GetProperty("CivvisHandicapLevel"), nil);
eq(#Players[3].mods, 7);
eq(Players[3]:GetProperty("CivvisHandicapLevel"), 3);
eq(#Players[4].mods, 0);
eq(#Players[5].mods, 0);
local said = {};
for _, entry in ipairs(ExposedMembers.CivvisHandicapReports) do
	said[entry.seat] = said[entry.seat] or {};
	said[entry.seat][#said[entry.seat] + 1] = entry;
end
eq(said[0], nil);
eq(said[1][1].status, "applied");
eq(said[2][1].status, "none");
eq(said[2][1].difficulty, "DIFFICULTY_PRINCE");
eq(#said[2], 1);
eq(said[3][1].level, 3);
eq(said[4][1].status, "refused");
eq(said[4][1].level, 4);
eq(said[5][1].status, "refused");
assert(said[5][1].why:find("not a known difficulty"));
-- Reloaded, the row's own level is the saved one: carried, never re-granted.
activate = nil;
dofile("tools/civ6_control/mod/CivvisHotseatHandicap.lua");
turn = 2;
activate(1);
activate(2);
eq(#Players[1].mods, 7);
eq(#Players[2].mods, 0);
eq(ExposedMembers.CivvisHandicapReports[#ExposedMembers.CivvisHandicapReports - 1].status, "carried");
eq(ExposedMembers.CivvisHandicapReports[#ExposedMembers.CivvisHandicapReports].status, "none");

-- ★ The gameplay context, as the live quick game of 2026-12-08 found it: a
-- GameConfiguration with no IsHotseat (only the game's UI scripts call it).
-- Calling it at the top level killed the script at load, silently; now the
-- script hooks the turn, says it loaded, and gives the bonuses.
local function fresh()
	ExposedMembers = {};
	Players = { [0] = human(true), human(true) };
	turn, era, ocean = 1, "ERA_ANCIENT", false;
	CivvisControlConfig = { HotseatAgentCheatLevels = { ["1"] = 4 }, HotseatAgentCheatNewGame = true };
	activate = nil;
end
local uiOnly = GameConfiguration.IsHotseat;
GameConfiguration.IsHotseat = nil;
fresh();
dofile("tools/civ6_control/mod/CivvisHotseatHandicap.lua");
assert(activate ~= nil, "without IsHotseat the turn is still hooked");
eq(ExposedMembers.CivvisHandicapReports[1].status, "loaded");
activate(1);
eq(#Players[1].mods, 7);
eq(ExposedMembers.CivvisHandicapReports[2].status, "applied");
-- One that raises is a probe too.
GameConfiguration.IsHotseat = function() error("not in this context") end;
fresh();
dofile("tools/civ6_control/mod/CivvisHotseatHandicap.lua");
assert(activate ~= nil, "an IsHotseat that raises still leaves the turn hooked");
-- A hook that will not take the function: said, and the script still loads.
GameConfiguration.IsHotseat = uiOnly;
local hook = GameEvents;
GameEvents = { PlayerTurnStarted = { Add = function() error("no") end } };
fresh();
dofile("tools/civ6_control/mod/CivvisHotseatHandicap.lua");
eq(ExposedMembers.CivvisHandicapReports[1].status, "refused");
assert(ExposedMembers.CivvisHandicapReports[1].why:find("turn hook refused"));
eq(#ExposedMembers.CivvisHandicapReports, 1);
GameEvents = hook;
-- Not a Hot Seat game, where the game can say so: nothing at all.
hotseat = false;
fresh();
dofile("tools/civ6_control/mod/CivvisHotseatHandicap.lua");
eq(activate, nil);
eq(ExposedMembers.CivvisHandicapReports, nil);
hotseat = true;

-- Unique Warrior replacement (e.g. Aztec Eagle Warrior), Base/R&F missing
-- pantheon unit modifiers, and failed AttachModifierByID not poisoning the save.
do
	fresh();
	local spawned = {};
	local origInit = UnitManager.InitUnitValidAdjacentHex;
	UnitManager.InitUnitValidAdjacentHex = function(pid, unitType, x, y, r)
		spawned[#spawned + 1] = unitType;
		Players[pid].count = Players[pid].count + 1;
	end;
	local origMods = GameInfo.Modifiers;
	GameInfo.Modifiers = setmetatable({}, { __index = function(_, key)
		if key:find("BOOSTS") or key:find("FERTILITY_RITES") or key:find("RELIGIOUS_SETTLEMENTS") then
			return nil;
		end
		return true;
	end });
	GameInfo.CivilizationTraits = function()
		local done = false;
		return function()
			if not done then done = true; return { CivilizationType = "CIVILIZATION_AZTEC", TraitType = "TRAIT_AZTEC_UU" }; end
		end;
	end;
	GameInfo.UnitReplaces = function()
		local done = false;
		return function()
			if not done then done = true; return { ReplacesUnitType = "UNIT_WARRIOR", CivUniqueUnitType = "UNIT_AZTEC_EAGLE_WARRIOR" }; end
		end;
	end;
	GameInfo.Units = { UNIT_AZTEC_EAGLE_WARRIOR = { TraitType = "TRAIT_AZTEC_UU" } };
	PlayerConfigurations = setmetatable({}, { __index = function(_, pid)
		return { GetCivilizationTypeName = function() return pid == 1 and "CIVILIZATION_AZTEC" or "CIVILIZATION_ROME" end };
	end });
	dofile("tools/civ6_control/mod/CivvisHotseatHandicap.lua");
	activate(1);
	eq(#Players[1].mods, 7);
	eq(#spawned, 4);
	eq(spawned[1], "UNIT_AZTEC_EAGLE_WARRIOR");
	-- Failed attachment must not stamp CivvisHandicapLevel.
	Players[1] = human(true);
	Players[1].AttachModifierByID = function() return false; end;
	dofile("tools/civ6_control/mod/CivvisHotseatHandicap.lua");
	activate(1);
	eq(Players[1]:GetProperty("CivvisHandicapLevel"), nil);
	-- A refusal in the middle of a package leaves earlier attachments
	-- on the player. The next turn hook must not grant them twice.
	for _, failure in ipairs({ "refused", "before", "after" }) do
		local p = human(true);
		Players[1] = p;
		local attach = p.AttachModifierByID;
		function p:AttachModifierByID(id)
			if #self.mods == 3 then
				if failure == "refused" then return false; end
				if failure == "after" then attach(self, id); end
				error("interrupted");
			end
			attach(self, id);
		end
		activate(1);
		eq(#p.mods, failure == "after" and 4 or 3);
		eq(p:GetProperty("CivvisHandicapLevel"), nil);
		eq(p.count, 2);
		p.AttachModifierByID = attach;
		-- The first three are Deity effects. Never mix them with a
		-- different package if another script asks before the retry.
		CivvisControlConfig.HotseatAgentCheatLevels["1"] = 2;
		dofile("tools/civ6_control/mod/CivvisHotseatHandicap.lua");
		activate(1);
		eq(#p.mods, failure == "after" and 4 or 3);
		eq(p:GetProperty("CivvisHandicapLevel"), nil);
		load(true);
		activate(1);
		activate(1);
		local seen = {};
		for _, id in ipairs(p.mods) do assert(not seen[id], id); seen[id] = true; end
		if failure == "refused" then
			eq(#p.mods, 7);
			eq(p:GetProperty("CivvisHandicapLevel"), 4);
			eq(p:GetProperty("CivvisHandicapPartial"), nil);
			eq(p.count, 6);
		else
			-- There is no way to tell which side of the attachment threw.
			eq(#p.mods, failure == "after" and 4 or 3);
			eq(p:GetProperty("CivvisHandicapLevel"), nil);
			eq(p.count, 2);
		end
	end
	UnitManager.InitUnitValidAdjacentHex = origInit;
	GameInfo.Modifiers = origMods;
end
-- Modded non-standard difficulties (e.g. Deity++) are refused instead of
-- being silently misclassified as Prince (level 0).
do
	ExposedMembers = {};
	Players = { [0] = human(true), human(true) };
	PlayerConfigurations = { [1] = { GetHandicapTypeID = function() return 999; end } };
	local origDiffs = GameInfo.Difficulties;
	local custom = { { DifficultyType = "DIFFICULTY_DEITY_PLUS", Hash = 999 } };
	GameInfo.Difficulties = setmetatable({ [999] = custom[1] }, {
		__call = function() local i = 0; return function() i = i + 1; return custom[i]; end; end,
	});
	CivvisControlConfig = { HotseatAgentCheatLevels = { ["1"] = "row" }, HotseatAgentCheatNewGame = true };
	turn, era = 1, "ERA_ANCIENT";
	activate = nil;
	dofile("tools/civ6_control/mod/CivvisHotseatHandicap.lua");
	activate(1);
	eq(#Players[1].mods, 0);
	local last = ExposedMembers.CivvisHandicapReports[#ExposedMembers.CivvisHandicapReports];
	eq(last.seat, 1);
	eq(last.status, "refused");
	assert(last.why:find("not a standard difficulty"), tostring(last.why));
	GameInfo.Difficulties = origDiffs;
end
print("hotseat_handicap_test: ok");
