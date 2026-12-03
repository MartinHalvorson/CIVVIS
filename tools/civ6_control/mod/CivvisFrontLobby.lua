-- ===========================================================================
-- CIVVIS front lobby. `tools/civ6_control/install.py` appends this file to a
-- copy of this install's own MainMenu.lua (the person-facing install only,
-- `civ6_hotseat.py --manual-lobby`), with `CivvisFrontLobbyConfig` set just
-- above it. Everything above that line is the shipped script, unchanged.
--
-- What it does, once, for the player who has just pressed Play in CIVVIS:
--   * the first time the main menu shows, it presses Multiplayer > Hot Seat
--     for them (the shipped `OnHotSeat`), so the game opens on the Hot Seat
--     setup page;
--   * when they confirm the settings, every row the game filled with its own
--     AI among `Seats` becomes a hot seat Human named for its agent (`Names`,
--     "CIVVIS HolyRoller"; plain CIVVIS without one), which is what
--     the player had to do by hand, row by row. A row can still be switched
--     back to AI, or closed, before Start Game.
--
-- ★ IT ACTS ONLY ON A LAUNCH THAT FOLLOWS THE INSTALL. The mod is removed when
-- CIVVIS stops, but a crash can leave it behind, and the person plays other
-- games with this install. `ArmedAt` is the Unix second the install was
-- written; later than `WindowSeconds` after it, or with no clock to ask, the
-- menu is the shipped menu and nothing here runs again.
-- Nothing in here may raise: an error at load would take the main menu with it.
(function()
	local cfg = {};
	if type(CivvisFrontLobbyConfig) == "table" then cfg = CivvisFrontLobbyConfig; end
	local armed = nil;	-- decided at the first show
	-- ★ `Automation.Log` IS THE ONLY WAY OUT. This build writes no Lua.log
	-- (live 2026-12-02: the page opened and five rows were seated, and no line
	-- of this reached a file), and the game holds its latest Automation record
	-- in memory until the next one is logged: the second record releases the
	-- first, and the newline ends it (see `CivvisControlAgent.lua`, emit).
	local function say(text)
		local line = "CIVVIS_FRONT_LOBBY " .. text;
		pcall(function() print(line); end);
		pcall(function()
			Automation.Log(line .. "\n");
			Automation.Log("CIVVIS_FRONT_LOBBY .\n");
		end);
	end
	local function fresh()
		local at, window = tonumber(cfg.ArmedAt), tonumber(cfg.WindowSeconds);
		if at == nil or window == nil then return false; end
		local ok, now = pcall(function() return os.time(); end);
		if not ok or type(now) ~= "number" then return false; end
		local age = now - at;
		return age >= -120 and age <= window;
	end
	local function seat()
		if armed ~= true then return; end
		local ok, told = pcall(function()
			if GameConfiguration.IsHotseat() ~= true then return "not a hot seat game"; end
			local mine, seen = {}, {};
			for _, id in ipairs(cfg.Seats or {}) do
				local config = PlayerConfigurations[id];
				local status = config ~= nil and config:GetSlotStatus() or nil;
				seen[#seen + 1] = tostring(id) .. ":" .. tostring(status);
				if status ~= nil and status == SlotStatus.SS_COMPUTER then
					mine[#mine + 1] = id;
				end
			end
			for n, id in ipairs(mine) do
				local config = PlayerConfigurations[id];
				config:SetSlotStatus(SlotStatus.SS_TAKEN);
				config:SetMajorCiv();
				local named = type(cfg.Names) == "table" and cfg.Names[id] or nil;
				if type(named) ~= "string" or named == "" then
					named = #mine == 1 and "CIVVIS" or ("CIVVIS " .. n);
				end
				config:SetHotseatName(named);
				Network.BroadcastPlayerInfo(id);
			end
			return "seated=" .. #mine .. " rows " .. table.concat(seen, ",");
		end);
		say("seats ok=" .. tostring(ok) .. " " .. tostring(told));
	end
	local ok, problem = pcall(function()
		if type(OnShow) ~= "function" or type(OnHotSeat) ~= "function" then
			error("this MainMenu.lua has no OnShow or OnHotSeat");
		end
		local stockShow, stockHotSeat = OnShow, OnHotSeat;
		ContextPtr:SetShowHandler(function()
			stockShow();
			if armed ~= nil then return; end
			armed = fresh();
			if not armed then
				say("first show: not a launch CIVVIS started, left alone");
				return;
			end
			local done, why = pcall(stockHotSeat);
			say("page ok=" .. tostring(done) .. " " .. tostring(why));
		end);
		LuaEvents.JoiningRoom_ShowStagingRoom.Add(seat);
	end);
	-- `armed=` names the install that wrote this: Automation.log can still hold
	-- the last session's lines when the window starts reading it.
	say("loaded ok=" .. tostring(ok) .. " fresh=" .. tostring(fresh())
		.. " armed=" .. tostring(cfg.ArmedAt) .. " " .. tostring(problem));
end)();
