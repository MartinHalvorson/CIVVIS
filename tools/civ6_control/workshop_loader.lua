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
-- LoadSaveMenu_Shared.lua:242. Use the shape of the local save path only
-- to avoid asking SQLite for the other system's file. On an unknown host
-- keep trying both paths, as before.
function CivvisStatic.native(path)
	local ok, save = pcall(function()
		return UI.GetSaveLocationPath(SaveLocations.LOCAL_STORAGE, SaveTypes.SINGLE_PLAYER,
			SaveLocationOptions.NO_OPTIONS, true);
	end);
	if ok and type(save) == "string" then
		if save:match("^%a:[/\\]") then return not path:match("^/[^/]"); end
		if save:match("^/[^/]") then return not path:match("^%a:/"); end
	end
	return true;
end
-- UI contexts share a connection. DB.Query can return the same empty
-- table for a failed ATTACH as for a successful one. Only a list with
-- main and no alias proves the name is free.
function CivvisStatic.channel(alias)
	local ok, rows = pcall(function() return DB.Query("PRAGMA database_list"); end);
	if not ok or type(rows) ~= "table" then return nil; end
	local channel = nil;
	for _, row in ipairs(rows) do
		if string.lower(tostring(row.name)) == alias then return (string.gsub(tostring(row.file or ""), "\\", "/")); end
		if row.name == "main" then channel = false; end
	end
	return channel;
end
-- Temporary connections for settings and the Single Player heartbeat.
-- Only the caller that proved it acquired the name may use or detach it.
-- false is an observed miss; nil means busy, mismatched or unknown.
function CivvisStatic.attach(path, alias)
	if CivvisStatic.channel(alias) ~= false then return nil; end
	pcall(function() DB.Query("ATTACH DATABASE '" .. path .. "' AS " .. alias); end);
	local file = CivvisStatic.channel(alias);
	if not file then return file; end
	if file == path or (path:match("^%a:/") and file:lower() == path:lower()) then return true; end
	return nil;
end
-- Share only a failed open, never settings or an empty seat. The companion
-- writes before the game loads. Forget misses at the end of this load and
-- time them out too, in case the load was cancelled.
function CivvisStatic.misses()
	local ok, now = pcall(function() return tonumber(Automation.GetTime()); end);
	if not ok or not now or not ExposedMembers then return nil; end
	local missing = ExposedMembers.CivvisMissingSettings;
	if not missing then
		missing = {};
		ExposedMembers.CivvisMissingSettings = missing;
		pcall(function()
			Events.LoadScreenClose.Add(function() ExposedMembers.CivvisMissingSettings = nil; end);
		end);
	end
	return missing, now;
end
-- This script's rows from one candidate file, or nil when it holds none.
function CivvisStatic.read(path, seat)
	local safe = string.gsub(tostring(path or ""), "['\\]", "");
	if safe == "" or not CivvisStatic.native(safe) then return nil; end
	local missing, now = CivvisStatic.misses();
	local last = missing and missing[safe];
	if last and now >= last and now - last < 5 then return nil; end
	local attached = CivvisStatic.attach(safe, "civvisboot");
	if attached == false and missing then missing[safe] = now; end
	if not attached then return nil; end
	local rows = nil;
	pcall(function()
		local tables = DB.Query("SELECT name FROM civvisboot.sqlite_master WHERE type='table' AND name='config'");
		if type(tables) ~= "table" or not tables[1] then return; end
		rows = DB.Query("SELECT key, sub, subkind, kind, value FROM civvisboot.config"
			.. " WHERE seat = " .. tostring(seat) .. " ORDER BY key, ord");
	end);
	pcall(function() DB.Query("DETACH DATABASE civvisboot"); end);
	if type(rows) == "table" then return rows; end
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
