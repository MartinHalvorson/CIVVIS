-- Optional bonuses in the game engine itself. A CIVVIS seat stays Human
-- (otherwise we cannot play it), so the stock AI-only trait never covers it.
-- BlackDeathScenario.lua:1204 uses player:AttachModifierByID for city yields;
-- AlexanderScenario.lua:193 and :247 use the native placement and turn APIs.
local cfg = CivvisControlConfig or {};
local levels = cfg.HotseatAgentCheatLevels or {};
local levelKey = "CivvisHandicapLevel";
local pendingKey = "CivvisHandicapOpeningWarriors";
local required = {
	"HIGH_DIFFICULTY_SCIENCE_SCALING", "HIGH_DIFFICULTY_CULTURE_SCALING",
	"HIGH_DIFFICULTY_FAITH_SCALING", "HIGH_DIFFICULTY_PRODUCTION_SCALING",
	"HIGH_DIFFICULTY_GOLD_SCALING", "HIGH_DIFFICULTY_UNIT_XP_SCALING",
	"HIGH_DIFFICULTY_COMBAT_SCALING", "FERTILITY_RITES_BUILDER_MODIFIER",
};
local optional = { "HIGH_DIFFICULTY_FREE_TECH_BOOSTS", "HIGH_DIFFICULTY_FREE_CIVIC_BOOSTS" };

-- What this script did, read back by the harness (`hotseat_handicap`). A
-- gameplay script's `print` reaches no file on this build (no Lua.log) and its
-- Automation may be missing, so each entry also goes into ExposedMembers, the
-- table the UI contexts share with this side (CivvisHotseatObserver.lua does
-- the same); the hand-over screen's context passes every new entry on as an
-- event (CivvisControlAutoClose.lua, `CivvisHotseatScreen.relayHandicap`).
-- `fields` is a list of {name, value} pairs so the printed line keeps its order.
-- One entry per seat and load for the statuses that would otherwise repeat on
-- every turn (`said`): applied, carried, kept, refused.
local said = {};
local function report(pid, status, fields)
	local entry = { seat = pid, status = status };
	local text = "";
	for _, pair in ipairs(fields or {}) do
		entry[pair[1]] = pair[2];
		text = text .. " " .. pair[1] .. "=" .. tostring(pair[2]);
	end
	local line = "CIVVIS_HOTSEAT_HANDICAP seat=" .. tostring(pid) .. " " .. status .. text;
	print(line);
	pcall(function()
		Automation.Log(line .. "\n");
		Automation.Log("CIVVIS_HOTSEAT_HANDICAP .\n");
	end);
	pcall(function()
		local shared = ExposedMembers.CivvisHandicapReports;
		if type(shared) ~= "table" then
			shared = {};
			ExposedMembers.CivvisHandicapReports = shared;
		end
		shared[#shared + 1] = entry;
	end);
end
local function reportOnce(pid, status, fields)
	if said[pid] then return; end
	said[pid] = true;
	report(pid, status, fields);
end

local function apply(pid, player, level)
	local prefix = "CIVVIS_HANDICAP_" .. tostring(level) .. "_";
	local modifiers = {};
	for _, id in ipairs(required) do modifiers[#modifiers + 1] = prefix .. id; end
	if level >= 2 then modifiers[#modifiers + 1] = prefix .. "RELIGIOUS_SETTLEMENTS_SETTLER_MODIFIER"; end
	for _, id in ipairs(modifiers) do
		if GameInfo.Modifiers[id] == nil then
			reportOnce(pid, "refused", { { "level", level }, { "why", "missing " .. id } });
			return false;
		end
	end
	for _, id in ipairs(optional) do
		if GameInfo.Modifiers[prefix .. id] ~= nil then modifiers[#modifiers + 1] = prefix .. id; end
	end
	-- The stamp is in the save, not a local flag or a run tag. Never reattach
	-- permanent grants on reload (including on a turn-one save).
	player:SetProperty(levelKey, level);
	for _, id in ipairs(modifiers) do
		if player:AttachModifierByID(id) == false then
			error("modifier refused: " .. id);
		end
	end
	player:SetProperty(pendingKey, level);
	said[pid] = true;
	report(pid, "applied", { { "level", tonumber(player:GetProperty(levelKey)) or level },
		{ "attachments", #modifiers } });
	return true;
end

local function place(pid, player, opening)
	local pending = tonumber(player:GetProperty(pendingKey)) or 0;
	if pending == 0 then return; end
	local anchor = opening and player:GetStartingPlot() or player:GetCities():GetCapitalCity();
	if anchor == nil then return; end
	local units = player:GetUnits();
	local added = 0;
	for _ = 1, pending do
		local before = units:GetCount();
		UnitManager.InitUnitValidAdjacentHex(pid, "UNIT_WARRIOR", anchor:GetX(), anchor:GetY(), 3);
		if units:GetCount() <= before then break; end
		added = added + 1;
		player:SetProperty(pendingKey, pending - added);
	end
	report(pid, "warriors", { { "added", added }, { "pending", pending - added } });
end

-- A seat whose level is "row" (the quick game, `civ6_hotseat.py --quick-game`)
-- gets the bonuses Civ VI gives its own AI at the Difficulty its row is set to:
-- the steps above Prince, as `--agent-cheat-level` counts them, and only in a
-- game whose table the quick game set (`CIVVIS_QUICK_TABLE`). The row's
-- difficulty is the player's own setting (SetupParameters.xml `PlayerDifficulty`,
-- ConfigurationId HANDICAP_TYPE_ID, hashed). Returns the level and the
-- difficulty's name, or nil and why not.
local ROW_LEVELS = { DIFFICULTY_KING = 1, DIFFICULTY_EMPEROR = 2, DIFFICULTY_IMMORTAL = 3,
	DIFFICULTY_DEITY = 4 };
local function rowLevel(pid)
	local config = PlayerConfigurations ~= nil and PlayerConfigurations[pid] or nil;
	if config == nil then return nil, "no player configuration"; end
	local id = config:GetHandicapTypeID();
	-- By hash first, as the HUD's lobby record reads it (CivvisControlHeartbeat.lua
	-- `CivvisLobby.typeOf`), then by each row's name.
	local direct = nil;
	pcall(function() direct = GameInfo.Difficulties[id]; end);
	if type(direct) == "table" and type(direct.DifficultyType) == "string" then
		return ROW_LEVELS[direct.DifficultyType] or 0, direct.DifficultyType;
	end
	for row in GameInfo.Difficulties() do
		if row.Hash == id or DB.MakeHash(row.DifficultyType) == id then
			return ROW_LEVELS[row.DifficultyType] or 0, row.DifficultyType;
		end
	end
	return nil, "its row's difficulty " .. tostring(id) .. " is not a known difficulty";
end

local function turnStarted(pid)
	local wanted = levels[tostring(pid)];
	if wanted == nil then return; end
	local player = Players[pid];
	if player == nil then return; end
	local level = tonumber(wanted);
	if wanted == "row" then
		-- Only in a game the quick game set up (CivvisFrontLobby.lua stamps it):
		-- a player who set the table up by hand chose every Difficulty for
		-- themselves, and no bonus follows it unasked.
		if GameConfiguration.GetValue("CIVVIS_QUICK_TABLE") == nil then
			reportOnce(pid, "none", { { "why", "the game was set up by hand, not by the quick game" } });
			return;
		end
		local difficulty;
		level, difficulty = rowLevel(pid);
		if level == nil then
			reportOnce(pid, "refused", { { "why", difficulty } });
			return;
		end
		if level == 0 then
			-- Prince or below: Civ VI's own AI gets no bonus there either.
			reportOnce(pid, "none", { { "difficulty", difficulty } });
			return;
		end
	end
	if level == nil or level < 1 or level > 4 or level % 1 ~= 0 then return; end
	if not player:IsHuman() then
		reportOnce(pid, "refused", { { "level", level },
			{ "why", "the row is not a Hot Seat human, so Civ VI's own AI plays it" } });
		return;
	end
	local opening = Game.GetCurrentGameTurn() == GameConfiguration.GetStartTurn();
	local saved = player:GetProperty(levelKey);
	if saved == nil then
		if not opening or cfg.HotseatAgentCheatNewGame ~= true then
			reportOnce(pid, "refused", { { "level", level },
				{ "why", "this save has no AI bonuses; they are only given on a new game's first turn" } });
			return;
		end
		local era = GameInfo.Eras[GameConfiguration.GetStartEra()];
		if era == nil or era.EraType ~= "ERA_ANCIENT" then
			reportOnce(pid, "refused", { { "level", level },
				{ "why", "the AI bonuses currently need an Ancient Era start" } });
			return;
		end
		if not apply(pid, player, level) then return; end
	elseif saved ~= level then
		reportOnce(pid, "kept", { { "saved", tonumber(saved) or -1 }, { "requested", level } });
		return;
	else
		-- A loaded save: the bonuses came with it (attached modifiers are saved).
		reportOnce(pid, "carried", { { "level", level } });
	end
	place(pid, player, opening);
end

if not GameConfiguration.IsHotseat() then return; end
-- GameEvents belongs to the gameplay context, unlike the UI's Events.
-- Report an unavailable hook rather than letting the script die at load.
if GameEvents == nil or GameEvents.PlayerTurnStarted == nil then
	report(-1, "refused", { { "why", "no gameplay turn hook" } });
	return;
end
GameEvents.PlayerTurnStarted.Add(function(pid)
	local ok, problem = pcall(turnStarted, pid);
	if not ok then report(pid, "failed", { { "why", tostring(problem) } }); end
end);
