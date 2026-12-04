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

local function report(pid, text)
	local line = "CIVVIS_HOTSEAT_HANDICAP seat=" .. tostring(pid) .. " " .. text;
	print(line);
	pcall(function()
		Automation.Log(line .. "\n");
		Automation.Log("CIVVIS_HOTSEAT_HANDICAP .\n");
	end);
end

local function apply(pid, player, level)
	local prefix = "CIVVIS_HANDICAP_" .. tostring(level) .. "_";
	local modifiers = {};
	for _, id in ipairs(required) do modifiers[#modifiers + 1] = prefix .. id; end
	if level >= 2 then modifiers[#modifiers + 1] = prefix .. "RELIGIOUS_SETTLEMENTS_SETTLER_MODIFIER"; end
	for _, id in ipairs(modifiers) do
		if GameInfo.Modifiers[id] == nil then
			report(pid, "not applied: missing " .. id);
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
	report(pid, "level=" .. tostring(player:GetProperty(levelKey)) .. " attachments=" .. #modifiers);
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
	report(pid, "warriors_added=" .. added .. " pending=" .. (pending - added));
end

local function turnStarted(pid)
	local level = tonumber(levels[tostring(pid)]);
	if level == nil or level < 1 or level > 4 or level % 1 ~= 0 then return; end
	local player = Players[pid];
	if player == nil or not player:IsHuman() then return; end
	local opening = Game.GetCurrentGameTurn() == GameConfiguration.GetStartTurn();
	local saved = player:GetProperty(levelKey);
	if saved == nil then
		if not opening or cfg.HotseatAgentCheatNewGame ~= true then return; end
		local era = GameInfo.Eras[GameConfiguration.GetStartEra()];
		if era == nil or era.EraType ~= "ERA_ANCIENT" then
			report(pid, "not applied: the AI bonus currently requires an Ancient Era start");
			return;
		end
		if not apply(pid, player, level) then return; end
	elseif saved ~= level then
		report(pid, "not changed: saved level=" .. tostring(saved) .. " requested=" .. tostring(level));
		return;
	end
	place(pid, player, opening);
end

if not GameConfiguration.IsHotseat() then return; end
-- GameEvents belongs to the gameplay context, unlike the UI's Events.
-- Report an unavailable hook rather than letting the script die at load.
if GameEvents == nil or GameEvents.PlayerTurnStarted == nil then
	report("all", "not applied: no gameplay turn hook");
	return;
end
GameEvents.PlayerTurnStarted.Add(function(pid)
	local ok, problem = pcall(turnStarted, pid);
	if not ok then report(pid, "failed: " .. tostring(problem)); end
end);
