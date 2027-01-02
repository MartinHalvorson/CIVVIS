-- Optional bonuses in the game engine itself. A CIVVIS seat stays Human
-- (otherwise we cannot play it), so the stock AI-only trait never covers it.
-- BlackDeathScenario.lua:1204 uses player:AttachModifierByID for city yields;
-- AlexanderScenario.lua:193 and :247 use the native placement and turn APIs.
local cfg = CivvisControlConfig or {};
local levels = cfg.HotseatAgentCheatLevels or {};
-- `--firaxis-cheat-level`: rows Civ VI's own AI plays, raised past the bonuses
-- the game already gives it at its row's Difficulty (a Lv 9 or Lv 10 AI is a
-- Deity AI with one or two more steps). Only the steps over its own are
-- attached: the `RAISE_<its level>_TO_<level>` clones of CivvisHotseatHandicap.sql.
local raised = cfg.HotseatFiraxisCheatLevels or {};
-- The Steam item knows its seats only once the game has its players: "CIVVIS bonuses"
-- on the setup screen names one level, and Choose AI who gets it (rivals/Bonuses.lua).
local function raisedLevels()
	if cfg.HandicapSeats ~= nil then
		local seats = cfg.HandicapSeats();
		if seats ~= nil then raised = seats; end
	end
	return raised;
end
-- `HandicapSinglePlayer`: a Single Player game (`civ6_play.py --cheat-level`,
-- `--rival-cheat-level`). Our seat is the game's one human, and the rivals are
-- computer players the game already pays, so the same two lists say it all. A
-- rival the CIVVIS engine plays counts as a person's while its turn is open
-- (CivvisSolo.lua), so there `IsHuman` does not say whose row it is.
local single = cfg.HandicapSinglePlayer == true;
-- The top of the scale of cheating: 4 is Deity, 5 and 6 are Lv 9 and Lv 10.
local TOP_LEVEL = 6;
local levelKey = "CivvisHandicapLevel";
-- An explicit difficulty keeps Settler through Warlord separate even though
-- none of those three grants AI bonuses. Never put negative steps in the
-- legacy level property used by the app and old saves.
local difficultyKey = "CivvisHandicapDifficulty";
local stockKey = "CivvisHandicapStockLevel";
local pendingKey = "CivvisHandicapOpeningWarriors";
local required = {
	"HIGH_DIFFICULTY_SCIENCE_SCALING", "HIGH_DIFFICULTY_CULTURE_SCALING",
	"HIGH_DIFFICULTY_FAITH_SCALING", "HIGH_DIFFICULTY_PRODUCTION_SCALING",
	"HIGH_DIFFICULTY_GOLD_SCALING", "HIGH_DIFFICULTY_UNIT_XP_SCALING",
	"HIGH_DIFFICULTY_COMBAT_SCALING",
};
local optional = { "HIGH_DIFFICULTY_FREE_TECH_BOOSTS", "HIGH_DIFFICULTY_FREE_CIVIC_BOOSTS" };
-- The extra Settlers and Builders at each level, from 1 (none at 0). The game gives them
-- to its own AI one of each with every city it founds, until it has had them all
-- (`MajorStartingUnits`, `OnDistrictCreated`: at Deity with the first and the second).
-- Until 2026-12-24 a seat was to get them from clones of the pantheons' first-city units,
-- and never did: attached before there is a city, that effect gives nothing (live,
-- solo-20261225T062443Z). They are placed here now (`cityUnits`).
local CITY_UNITS = {
	{ "UNIT_SETTLER", "settlers", { 0, 1, 1, 2, 2, 3 } },
	{ "UNIT_BUILDER", "builders", { 1, 1, 2, 2, 3, 3 } },
};
local citiesKey = "CivvisHandicapCities";
local lastCityKey = "CivvisHandicapLastCity";
local waitingKey = "CivvisHandicapWaitingCities";
local baseKey = "CivvisHandicapBase";
local partialKey = "CivvisHandicapPartial";
-- A property nobody set comes back as no value at all, not nil, and `tonumber()` raises
-- (live 2026-12-24: every city-state's city). The brackets make it one value.
local function number(player, key) return tonumber((player:GetProperty(key))); end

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
	-- The map and the CIVVIS pick can have the same level. Tell the
	-- controller which package this opponent actually got.
	if cfg.HandicapExact and pid > 0 and (status == "applied" or status == "carried") then
		entry.stock = raised[tostring(pid)] == "stock";
	end
	local text = "";
	for _, pair in ipairs(fields or {}) do
		entry[pair[1]] = pair[2];
		text = text .. " " .. pair[1] .. "=" .. tostring(pair[2]);
	end
	-- Both Prince choices report step zero. Read the save receipt, since
	-- the setup choice alone cannot confirm what this opponent received.
	if cfg.HandicapExact and entry.level == 0 and (status == "applied" or status == "carried")
		and number(Players[pid], difficultyKey) == 4 and number(Players[pid], levelKey) == nil then
		entry.fair_prince = true;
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

local openingUnit;

-- `base` is the level the game already gives the seat, nil for a Hot Seat human,
-- which it gives nothing: the whole of `level` is attached. Over a Firaxis row's
-- own level only the steps from there are (0 is Prince, whose AI has one step
-- of yields and experience already).
local function apply(pid, player, level, base, stock, partial, newGame)
	local whole = base == nil;
	local prefix = "CIVVIS_HANDICAP_" .. (whole and tostring(level)
		or ("RAISE_" .. tostring(base) .. "_TO_" .. tostring(level))) .. "_";
	local modifiers = {};
	if stock then prefix = ""; end
	for _, id in ipairs(required) do
		modifiers[#modifiers + 1] = prefix .. id;
	end
	for _, id in ipairs(modifiers) do
		if GameInfo.Modifiers[id] == nil then
			reportOnce(pid, "refused", { { "level", level }, { "why", "missing " .. id } });
			return false;
		end
	end
	for _, id in ipairs(optional) do
		-- The expansions keep the definitions but unlink the two boosts.
		local enabled = stock and "CIVVIS_HANDICAP_0_" .. id or prefix .. id;
		if GameInfo.Modifiers[enabled] ~= nil then modifiers[#modifiers + 1] = prefix .. id; end
	end
	-- The game can accept the first few modifiers and refuse the next.
	-- The turn hook retries after NewGameInitialized. Remember what the
	-- player already has, including across two copies of this script.
	if partial and (partial.prefix ~= prefix or partial.nextId ~= modifiers[partial.next]) then
		reportOnce(pid, "refused", { { "level", level }, { "why", "a different bonus was partly applied" } });
		return false;
	end
	for i = partial and partial.next or 1, #modifiers do
		local id = modifiers[i];
		local ok, result = pcall(function() return player:AttachModifierByID(id); end);
		if not ok then
			-- A thrown call has no receipt. It could already have applied
			-- the effect, so do not guess on a second hook or save load.
			player:SetProperty(partialKey, { uncertain = id });
			error(result);
		elseif result == false then
			if i > 1 then
				player:SetProperty(partialKey, { level = level, prefix = prefix, next = i, nextId = id });
			end
			-- Setup has one more chance on the player's opening turn.
			-- A failure receipt is permanent in the companion and controller.
			if newGame then return false; end
			error("modifier refused: " .. id);
		end
	end
	player:SetProperty(stock and stockKey or levelKey, level);
	if partial then player:SetProperty(partialKey, nil); end
	if (cfg.HandicapExact and not stock) or (single and pid == 0 and cfg.HandicapHumanDifficulty) then
		player:SetProperty(difficultyKey, level + 4);
	end
	-- One extra Warrior a step: the whole level's, or the steps of a raise.
	-- Custom start eras keep their own MajorStartingUnits rows in SQL, so
	-- omit scripted opening/city units when no CIVVIS opening unit exists.
	local hasOpening = openingUnit() ~= nil;
	player:SetProperty(pendingKey, hasOpening and (level - (base or 0)) or 0);
	player:SetProperty(baseKey, base or 0);
	if hasOpening then player:SetProperty(citiesKey, 0); end
	said[pid] = true;
	local fields = { { "level", number(player, levelKey) or level },
		{ "attachments", #modifiers } };
	if not whole then fields[#fields + 1] = { "base", base }; end
	report(pid, "applied", fields);
	return true;
end

-- Exact games recorded the era's unit before removing the AI-only rows.
-- A raise (Lv 9 or 10) still has the original rows. Ancient saves made
-- before these parameters were introduced always used Warriors.
function openingUnit()
	local era = GameInfo.Eras[GameConfiguration.GetStartEra()];
	if era == nil then return nil; end
	if era.EraType == "ERA_ANCIENT" then return "UNIT_WARRIOR"; end
	if cfg.HandicapExact then
		local row = GameInfo.GlobalParameters["CIVVIS_OPENING_" .. era.EraType];
		return row and row.Value;
	end
	if cfg.HandicapSeats and GameInfo.MajorStartingUnits then
		for row in GameInfo.MajorStartingUnits() do
			if row.Era == era.EraType and row.AiOnly and row.NotStartTile
				and row.MinDifficulty == "DIFFICULTY_KING" and row.DifficultyDelta == 1 then
				return row.Unit;
			end
		end
	end
	return nil;
end

-- Resolve the civilization's or leader's replacement for this unit.
local function uniqueUnit(pid, unitType)
	pcall(function()
		local config = PlayerConfigurations ~= nil and PlayerConfigurations[pid] or nil;
		local civ = config ~= nil and config:GetCivilizationTypeName() or nil;
		if type(civ) ~= "string" or civ == "" then return; end
		local traits = {};
		for row in GameInfo.CivilizationTraits() do
			if row.CivilizationType == civ and row.TraitType ~= nil then
				traits[row.TraitType] = true;
			end
		end
		if config.GetLeaderTypeName and GameInfo.LeaderTraits then
			local leader = config:GetLeaderTypeName();
			for row in GameInfo.LeaderTraits() do
				if row.LeaderType == leader and row.TraitType then traits[row.TraitType] = true; end
			end
		end
		for row in GameInfo.UnitReplaces() do
			if row.ReplacesUnitType == unitType and row.CivUniqueUnitType ~= nil then
				local unit = GameInfo.Units[row.CivUniqueUnitType];
				if unit ~= nil and unit.TraitType ~= nil and traits[unit.TraitType] then
					unitType = row.CivUniqueUnitType;
					return;
				end
			end
		end
	end);
	return unitType;
end

local function placeUnit(pid, unitType, x, y, radius)
	return UnitManager.InitUnitValidAdjacentHex(pid, unitType, x, y, radius);
end

local function place(pid, player, opening)
	local pending = number(player, pendingKey) or 0;
	if pending == 0 then return; end
	local anchor = opening and player:GetStartingPlot() or player:GetCities():GetCapitalCity();
	if anchor == nil then
		report(pid, "warriors", { { "added", 0 }, { "pending", pending } });
		return;
	end
	local units = player:GetUnits();
	local unitType = uniqueUnit(pid, openingUnit());
	if not unitType then return; end
	local added = 0;
	for _ = 1, pending do
		local before = units:GetCount();
		-- A placement can raise even after adding the unit. Count it
		-- before deciding what to keep for the next turn.
		pcall(placeUnit, pid, unitType, anchor:GetX(), anchor:GetY(), 3);
		if units:GetCount() <= before then break; end
		added = added + 1;
		player:SetProperty(pendingKey, pending - added);
	end
	report(pid, "warriors", { { "added", added }, { "pending", pending - added } });
end

-- One receipt for the whole grant, even if only one civilian fits at first.
-- Keep the balance with the player, as PiratesScenario_StartScript.lua:147-163
-- keeps a list of treasure maps. Both copies of the script see the same save.
local function reportCivilians(pid, grant, done)
	local totals = done and grant or grant.remaining;
	report(pid, done and "city_units" or "city_pending", { { "city", grant.city },
		{ "settlers", totals.settlers }, { "builders", totals.builders } });
end

local function giveCivilians(pid, player, grant, x, y)
	local left = grant.remaining;
	local units = player:GetUnits();
	for _, row in ipairs(CITY_UNITS) do
		local name = row[2];
		if left[name] == 1 and x ~= nil then
			local before = units:GetCount();
			for radius = 1, 3 do
				-- Preserve an earlier success in this pair even if the
				-- next call fails. Only unpaid units go into the save.
				local ok = pcall(placeUnit, pid, row[1], x, y, radius);
				if units:GetCount() > before then left[name] = 0; break; end
				if not ok then break; end
			end
		end
	end
	local done = left.settlers + left.builders == 0;
	reportCivilians(pid, grant, done);
	grant.turn = Game.GetCurrentGameTurn();
	return done;
end

local function retryCivilians(pid, player, reloaded)
	local waiting = player:GetProperty(waitingKey);
	if waiting == nil then return; end
	local cities = player:GetCities();
	local turn = Game.GetCurrentGameTurn();
	for i = #waiting, 1, -1 do
		local grant = waiting[i];
		if grant.turn ~= turn then
			-- If the city fell, keep the grant with its founder.
			local city = cities:FindID(grant.id) or cities:GetCapitalCity();
			if giveCivilians(pid, player, grant, city and city:GetX(), city and city:GetY()) then
				table.remove(waiting, i);
			end
		elseif reloaded then
			-- Restore the pending report without an extra attempt this turn.
			reportCivilians(pid, grant, false);
		end
	end
	player:SetProperty(waitingKey, #waiting > 0 and waiting or nil);
end

-- `pid` has founded a city: the Settler and the Builder that come with it. A raised
-- computer player has those of its own level from the game, with its first cities, so
-- what it gets here comes with the ones after them.
local function cityUnits(pid, cityId, x, y)
	local player = Players[pid];
	if cfg.HandicapNetwork and player and player:IsHuman() then return; end
	local level = player ~= nil and (number(player, levelKey) or number(player, stockKey)) or 0;
	local cities = level > 0 and number(player, citiesKey) or nil;
	-- nil: a seat without bonuses, or a save from before these were counted.
	if cities == nil then return; end
	local owner = pid;
	pcall(function() owner = player:GetCities():FindID(cityId):GetOriginalOwner(); end);
	if owner ~= pid then return; end
	-- Our control mod and the Steam mod each load this script, and both hear of the city.
	-- Mark the first few origins individually. Interleaved callbacks for
	-- an earlier foundation cannot consume the next city's grant.
	local key = lastCityKey .. "_" .. tostring(cityId);
	if number(player, lastCityKey) == cityId or number(player, key) then return; end
	if cities < 3 then player:SetProperty(key, 1); end
	player:SetProperty(lastCityKey, cityId);
	cities = cities + 1;
	player:SetProperty(citiesKey, cities);
	local base = number(player, baseKey) or 0;
	local grant = { city = cities, id = cityId, remaining = {} };
	for _, row in ipairs(CITY_UNITS) do
		local due = cities > (row[3][base] or 0) and cities <= (row[3][level] or 0);
		grant[row[2]] = due and 1 or 0;
		grant.remaining[row[2]] = grant[row[2]];
	end
	if grant.settlers + grant.builders > 0 and not giveCivilians(pid, player, grant, x, y) then
		local waiting = player:GetProperty(waitingKey) or {};
		waiting[#waiting + 1] = grant;
		player:SetProperty(waitingKey, waiting);
	end
end

-- A seat whose level is "row" (the quick game, `civ6_hotseat.py --quick-game`)
-- gets the bonuses Civ VI gives its own AI at the Difficulty its row is set to:
-- the steps above Prince, as `--agent-cheat-level` counts them, and only in a
-- game whose table the quick game set (`CIVVIS_QUICK_TABLE`). The row's
-- difficulty is the player's own setting (SetupParameters.xml `PlayerDifficulty`,
-- ConfigurationId HANDICAP_TYPE_ID, hashed). Returns the level and the
-- difficulty's name, or nil and why not.
local ROW_LEVELS = { DIFFICULTY_SETTLER = 0, DIFFICULTY_CHIEFTAIN = 0, DIFFICULTY_WARLORD = 0,
	DIFFICULTY_PRINCE = 0, DIFFICULTY_KING = 1, DIFFICULTY_EMPEROR = 2, DIFFICULTY_IMMORTAL = 3,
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
		local lvl = ROW_LEVELS[direct.DifficultyType];
		if lvl ~= nil then return lvl, direct.DifficultyType; end
		return nil, "its row's difficulty " .. direct.DifficultyType .. " is not a standard difficulty", direct;
	end
	for row in GameInfo.Difficulties() do
		if row.Hash == id or (DB and DB.MakeHash and DB.MakeHash(row.DifficultyType) == id) then
			local lvl = ROW_LEVELS[row.DifficultyType];
			if lvl ~= nil then return lvl, row.DifficultyType; end
			return nil, "its row's difficulty " .. tostring(row.DifficultyType) .. " is not a standard difficulty", row;
		end
	end
	return nil, "its row's difficulty " .. tostring(id) .. " is not a known difficulty";
end

-- The level Civ VI already gives its own AI at a Firaxis row's Difficulty, read
-- from the game like a quick game's row (`rowLevel`). If the game will not
-- say, the harness's own record of the row's Difficulty stands in
-- (`HotseatFiraxisBaseLevel`). Returns the level, or nil and why not.
-- Below Prince the game pays its AI nothing, not even Prince's initial yields and XP: `false`,
-- and the seat gets a level's whole package.
local UNPAID = { DIFFICULTY_SETTLER = true, DIFFICULTY_CHIEFTAIN = true, DIFFICULTY_WARLORD = true };
local function stockLevel(pid, allowCustom)
	local level, difficulty, custom = nil, nil, nil;
	pcall(function() level, difficulty, custom = rowLevel(pid); end);
	if level ~= nil then return UNPAID[difficulty] == nil and level; end
	-- When exact opening already detached TRAIT_LEADER_MAJOR_CIV, reattach raw
	-- stock modifiers for custom modded difficulties (e.g. Deity++) rather than
	-- stripping Firaxis opponents to zero bonuses.
	if allowCustom and type(custom) == "table" then
		local idx = tonumber(custom.Index);
		if idx ~= nil and idx < 3 then return false; end
		return idx ~= nil and math.min(TOP_LEVEL, math.max(0, math.floor(idx - 3))) or 4;
	end
	local told = tonumber(cfg.HotseatFiraxisBaseLevel);
	if told ~= nil and told >= 0 and told <= 4 and told % 1 == 0 then return told; end
	return nil, "the game did not say the row's Difficulty";
end

-- `newGame`: called as the game is made, before any turn (Single Player).
local function turnStarted(pid, newGame)
	local wanted = levels[tostring(pid)];
	local firaxis = false;
	if wanted == nil then
		wanted = raisedLevels()[tostring(pid)];
		firaxis = wanted ~= nil;
	end
	if wanted == nil then return; end
	local player = Players[pid];
	if player == nil then return; end
	if cfg.HandicapNetwork and player:IsHuman() then return; end
	local exact = cfg.HandicapExact == true and firaxis;
	local stock = exact and wanted == "stock";
	local level = tonumber(wanted);
	if exact then
		if GlobalParameters == nil or tonumber(GlobalParameters.CIVVIS_EXACT_OPENING) ~= 1 then
			reportOnce(pid, "refused", { { "why", "the game does not have the standard AI starts" } });
			return;
		end
		if stock then
			local why;
			level, why = stockLevel(pid, true);
			if level == false then return; end
			if not level then reportOnce(pid, "refused", { { "why", why } }); return; end
		end
	end
	if wanted == "row" and not firaxis then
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
			-- Prince or below has no package here. (Civ VI's own AI gets one step
			-- of yields and combat XP at Prince and nothing below it.)
			reportOnce(pid, "none", { { "difficulty", difficulty } });
			return;
		end
	end
	-- Level 0 is nothing to a Hot Seat seat. A Single Player seat asked to match
	-- the AI of a Prince game gets what that AI gets, one step of yields and combat XP.
	local humanPick = single and not firaxis and pid == 0 and cfg.HandicapHumanDifficulty ~= nil;
	local lowest = (exact or humanPick) and -3 or ((single and not firaxis) and 0 or 1);
	if level == nil or level < lowest or level > TOP_LEVEL or level % 1 ~= 0 then return; end
	local base = nil;
	if firaxis then
		if player:IsHuman() and not single then
			reportOnce(pid, "refused", { { "level", level },
				{ "why", "the row is a Hot Seat human, not Civ VI's own AI" } });
			return;
		end
	elseif not player:IsHuman() then
		reportOnce(pid, "refused", { { "level", level },
			{ "why", "the row is not a Hot Seat human, so Civ VI's own AI plays it" } });
		return;
	end
	local opening = newGame == true or Game.GetCurrentGameTurn() == GameConfiguration.GetStartTurn();
	local saved = player:GetProperty(stock and stockKey or levelKey);
	-- A low controller choice exists only in the difficulty property.
	-- Read it even if this launch used the older --cheat-level scale.
	if (exact and not stock) or (single and not firaxis and pid == 0) then
		local difficulty = number(player, difficultyKey);
		if difficulty then saved = difficulty - 4; end
	end
	local reloaded = saved ~= nil and not said[pid];
	if saved == nil then
		local partial = player:GetProperty(partialKey);
		if partial and partial.uncertain then
			reportOnce(pid, "refused", { { "level", level }, { "why", "unconfirmed modifier: " .. partial.uncertain } });
			return;
		end
		if partial and partial.level ~= level then
			reportOnce(pid, "refused", { { "level", level }, { "why", "a different bonus was partly applied" } });
			return;
		end
		if not opening or cfg.HotseatAgentCheatNewGame ~= true then
			if cfg.HandicapMatchDifficulty == true and not opening then
				-- Saves created on "Match game difficulty" before exact Prince handling
				-- already hold their saved native modifiers and have no property receipt.
				reportOnce(pid, "carried", { { "level", math.max(0, level) } });
				return;
			end
			reportOnce(pid, "refused", { { "level", level },
				{ "why", "this save has no AI bonuses; they are only given on a new game's first turn" } });
			return;
		end
		-- The Workshop's unassisted Prince has a difficulty receipt but
		-- no paid level. A stock Prince in the very same game still gets
		-- its regular yields, XP and any enabled starting boosts.
		if level < 0 or (exact and not stock and level == 0 and cfg.HandicapFairPrince) then
			player:SetProperty(difficultyKey, level + 4);
			reportOnce(pid, "applied", { { "level", level }, { "attachments", 0 } });
			return;
		end
		if not exact and not openingUnit() then
			reportOnce(pid, "refused", { { "level", level },
				{ "why", "the game has no supported AI opening for this start era" } });
			return;
		end
		if firaxis and not exact then
			local why;
			base, why = stockLevel(pid);
			if base == nil then
				reportOnce(pid, "refused", { { "level", level }, { "why", why } });
				return;
			end
			if base == false then
				base = nil;
			elseif base >= level then
				reportOnce(pid, "refused", { { "level", level }, { "why",
					"its row's Difficulty already gives Civ VI's AI level " .. tostring(base)
					.. "; a Firaxis row can only be raised" } });
				return;
			end
		end
		if not apply(pid, player, level, base, stock, partial, newGame) then return; end
	elseif saved ~= level then
		-- A different request cannot cancel units already owed by the save.
		reportOnce(pid, "kept", { { "saved", tonumber(saved) or -1 }, { "requested", level } });
	else
		-- A loaded save: the bonuses came with it (attached modifiers are saved).
		reportOnce(pid, "carried", { { "level", level } });
	end
	place(pid, player, opening);
	retryCivilians(pid, player, reloaded);
end

-- ★★ NOTHING HERE AT THE TOP LEVEL MAY RAISE. A gameplay script that raises
-- while it loads stops there without a word on this build (no Lua.log), and
-- nothing after it runs: no hook, no report, no bonus. Live 2026-12-08
-- (hotseat-20261208T111728Z, the CIVVIS window's quick game, the first time
-- this script ran in a real game): every row at Deity, the script registered
-- and its SQL loaded (Modding.log), and in eight turns not one report and not
-- one extra unit for any CIVVIS row. This line was
-- `if not GameConfiguration.IsHotseat() then return; end`, a call none of the
-- game's own gameplay scripts makes (only its UI/ scripts do). The installer
-- adds this script to Hot Seat games only (install.py `handicap`), so the
-- check is a probe now, and the script says once that it loaded: a seat that
-- then stays silent is the hook's fault, not the load's.
local hotseat = nil;
pcall(function()
	if GameConfiguration ~= nil and GameConfiguration.IsHotseat ~= nil then
		hotseat = GameConfiguration.IsHotseat();
	end
end);
if hotseat == false and not single then return; end
-- GameEvents belongs to the gameplay context, unlike the UI's Events.
-- Report an unavailable hook rather than letting the script die at load.
if GameEvents == nil or GameEvents.PlayerTurnStarted == nil then
	report(-1, "refused", { { "why", "no gameplay turn hook" } });
	return;
end
local hooked, problem = pcall(function()
	GameEvents.PlayerTurnStarted.Add(function(pid)
		local ok, why = pcall(turnStarted, pid);
		if not ok then report(pid, "failed", { { "why", tostring(why) } }); end
	end);
end);
if not hooked then
	report(-1, "refused", { { "why", "the gameplay turn hook refused: " .. tostring(problem) } });
	return;
end
-- As the shipped scenarios hear of a new city (BlackDeathScenario.lua:56).
if GameEvents.CityBuilt ~= nil then
	pcall(function()
		GameEvents.CityBuilt.Add(function(pid, cityId, x, y)
			local ok, why = pcall(cityUnits, pid, cityId, x, y);
			if not ok then report(pid, "failed", { { "why", tostring(why) } }); end
		end);
	end);
end
-- A new Single Player game: every seat at once, before the first turn, as the shipped
-- scenarios set their players up (AlexanderScenario.lua:250). The turn hook stays for
-- what could not be placed, and for a loaded save.
if single then
	pcall(function()
		LuaEvents.NewGameInitialized.Add(function()
			for _, list in ipairs({ levels, raisedLevels() }) do
				-- Adjacent placement and free boosts can consume random
				-- numbers. Never use Lua hash iteration as the seat order.
				local ordered = {};
				for seat in pairs(list) do ordered[#ordered + 1] = tonumber(seat); end
				table.sort(ordered);
				for _, pid in ipairs(ordered) do
					local ok, why = pcall(turnStarted, pid, true);
					if not ok then report(pid, "failed", { { "why", tostring(why) } }); end
				end
			end
		end);
	end);
end
report(-1, "loaded", {});
