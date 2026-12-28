-- Whether the CIVVIS program is running beside a Single Player game a person set
-- up (`RequireHarness`): a `harness` row whose `beat` is fresh, read as the agents
-- read it (CivvisControlAgent.lua, CivvisHarness), at most every 3 s. The installer
-- puts this in front of the script that opens the rivals' turns and of each seat's.
CivvisSoloBeat = { ok = false };
-- The first apps with named opponents predate competition tactics.
-- All apps that support the option also understand the shared deal.
-- Its flag lives in the turn script's settings, not the seat's. A
-- per-lane Congress table is newer still and saves a second read.
function CivvisSoloBeat.supportsDeal(set)
	if set.SoloSharedDeal == true or set.SoloCongressLanes then return true; end
	if not set.HotseatSeat or not CivvisStatic or not CivvisStatic.from then return false; end
	local run, shared;
	for _, row in ipairs(CivvisStatic.read(CivvisStatic.from, -1) or {}) do
		if row.key == "HarnessRun" then run = row.value; end
		if row.key == "SoloSharedDeal" then shared = CivvisStatic.scalar(row.kind, row.value); end
	end
	return shared == true and run == set.HarnessRun;
end
function CivvisSoloLive()
	local set = CivvisControlConfig or {};
	if set.RequireHarness ~= true then return true; end
	-- Leave a new playbook to the mod when an older app would play Mixed.
	if GameConfiguration and (not set.SoloRoster or not set.SoloNamed) then
		local mode = GameConfiguration.GetValue("CIVVIS_LINEUP");
		if not set.SoloNamed and mode == "site" then return false; end
		if not set.SoloRoster and (mode == "forward" or mode == "foundry") then return false; end
	end
	local beat = CivvisSoloBeat;
	if beat.hasPlanner and set.SoloNamed and GameConfiguration then
		local extra = GameConfiguration.GetValue("CIVVIS_LIVE_RULES");
		if extra == true or extra == 1 then
			if beat.shared == nil then beat.shared = beat.supportsDeal(set); end
			if not beat.shared then return false; end
		end
	end
	local told, now = pcall(function() return tonumber(Automation.GetTime()); end);
	now = told and now or nil;
	if now and beat.at and now >= beat.at and now - beat.at < 3 then return beat.ok; end
	beat.at, beat.ok = now, false;
	local path = string.gsub(tostring(set.OrdersDb or ""), "['\\]", "");
	local run = string.gsub(tostring(set.HarnessRun or ""), "['\\]", "");
	if path == "" or run == "" then return false; end
	-- The last app's settings can outlive the app. Never reserve the
	-- agents' shared `civvis` alias just to find out if it is running.
	-- A stale alias meant the control seat in a new game was reading
	-- another game's ready table forever (parity-stock8-20261225T073846Z).
	-- The Workshop loader sets RequireHarness and verifies temporary
	-- attachments. A failed ATTACH can look like a successful empty query.
	if type(CivvisStatic) ~= "table" or type(CivvisStatic.attach) ~= "function" then return false; end
	if not CivvisStatic.attach(path, "civvisping") then return false; end
	local ok, rows = pcall(function()
		return DB.Query("SELECT CAST(strftime('%s','now') AS INTEGER) - beat AS age"
			.. " FROM civvisping.harness WHERE run = '" .. run .. "'");
	end);
	pcall(function() DB.Query("DETACH DATABASE civvisping"); end);
	if ok and type(rows) == "table" then
		for _, row in ipairs(rows) do
			local age = tonumber(row.age);
			if age ~= nil and age >= -5 and age <= (tonumber(set.HarnessFreshSeconds) or 20) then beat.ok = true; end
		end
	end
	return beat.ok;
end
-- The lineup picked for this game. The tutorial, the scenarios and the rulesets of other mods
-- have rules the planner does not know, and opponents made for them: there it is Civ VI's own
-- AI, whatever a save says. Observe.lua asks the same for the Workshop's priorities.
function CivvisSoloLineup()
	local rules = GameConfiguration.GetValue("RULESET");
	if rules == nil or rules == "RULESET_STANDARD" or rules == "RULESET_EXPANSION_1" or rules == "RULESET_EXPANSION_2" then
		return GameConfiguration.GetValue("CIVVIS_LINEUP");
	end
	return "firaxis";
end
-- Whether the game has a full player at this seat, as StagingRoom.lua:1071-1072 asks it.
-- A standard game has six of the twelve seats, and an agent copy for one of the others
-- would only listen. A game that cannot say yet gets the copy: it does nothing by itself.
function CivvisSoloSeated(seat)
	-- Check the real game here. Once loaded, the Single Player adapter tells
	-- the agent it is in Hot Seat, even when the app was left open by mistake.
	if GameConfiguration.IsAnyMultiplayer() or CivvisSoloLineup() == "firaxis" then
		return false;
	end
	local told, there = pcall(function()
		local config = PlayerConfigurations[seat];
		return config ~= nil and config:IsParticipant()
			and config:GetCivilizationLevelTypeID() == CivilizationLevelTypes.CIVILIZATION_LEVEL_FULL_CIV;
	end);
	return not told or there;
end
