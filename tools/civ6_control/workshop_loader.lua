-- Put at the top of each script of the Workshop build (tools/civ6_control/workshop.py).
--
-- A Workshop item cannot change once a player has it, so it cannot carry a game's
-- settings the way a DLC install does (`install.py` writes them at the top of each
-- script for each run). This reads them instead, once, when the script loads: the
-- CIVVIS window writes them to a small database at a fixed path before the game
-- starts (`workshop.publish`), one set per seat, and this ATTACHes it, reads this
-- script's set and DETACHes it. What the scripts then see is the same
-- `CivvisControlConfig` table the DLC install bakes in.
--
-- Whatever it reads, a script of this build plays only while a harness is live
-- (`RequireHarness`), and a seat's script only on its own seat (`HotseatSeat`, set
-- here by the build, not read). With nothing to read -- no window ever ran, or the
-- file is gone -- there is no `HarnessRun`, so every script stays as quiet as the
-- person-facing install with its harness stopped: Civ VI as shipped.
--
-- No top-level `local` here: in front of the agent each one would cost a register
-- of its main chunk, which Civ VI refuses past 200 (register_budget_test.lua).
CivvisStatic = CivvisStatic or {};
function CivvisStatic.scalar(kind, text)
	if kind == "b" then return text == "true"; end
	if kind == "n" then return tonumber(text); end
	if kind == "s" then return text; end
	return nil;
end
-- This script's rows from one candidate file, or nil when it holds none.
function CivvisStatic.read(path, seat)
	local safe = string.gsub(tostring(path or ""), "['\\]", "");
	if safe == "" then return nil; end
	if not pcall(function() DB.Query("ATTACH DATABASE '" .. safe .. "' AS civvisboot"); end) then
		return nil;
	end
	local rows = nil;
	pcall(function()
		rows = DB.Query("SELECT key, sub, subkind, kind, value FROM civvisboot.config"
			.. " WHERE seat = " .. tostring(seat) .. " ORDER BY key, ord");
	end);
	pcall(function() DB.Query("DETACH DATABASE civvisboot"); end);
	return rows;
end
function CivvisStatic.load()
	local cfg = {};
	local seat = tonumber(CivvisStatic.seat);
	for _, path in ipairs(CivvisStatic.paths or {}) do
		local rows = CivvisStatic.read(path, seat or -1);
		local any = false;
		for _, row in ipairs(rows or {}) do
			any = true;
			local key, sub = row.key, row.sub;
			if type(key) == "string" then
				if row.kind == "t" then
					if type(cfg[key]) ~= "table" then cfg[key] = {}; end
				elseif sub == nil or sub == "" then
					cfg[key] = CivvisStatic.scalar(row.kind, row.value);
				else
					if type(cfg[key]) ~= "table" then cfg[key] = {}; end
					if row.subkind == "i" then sub = tonumber(sub); end
					if sub ~= nil then cfg[key][sub] = CivvisStatic.scalar(row.kind, row.value); end
				end
			end
		end
		if any then
			CivvisStatic.from = path;
			break;
		end
	end
	-- Never read: what keeps this build quiet unless its harness is live, and
	-- each seat's copy on its own seat.
	cfg.RequireHarness = true;
	cfg.HotseatSeat = seat;
	CivvisStatic.keys = 0;
	for _ in pairs(cfg) do CivvisStatic.keys = CivvisStatic.keys + 1; end
	return cfg;
end
CivvisControlConfig = CivvisStatic.load();
