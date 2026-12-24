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
-- QUICK GAME (`Quick`, `civ6_hotseat.py --quick-game`): the player presses
-- nothing in the game. The same file is then also appended to this install's
-- HostGame.lua and StagingRoom.lua (`Role` "setup" and "room"; none: "menu"),
-- each in its own Lua state, and they pass the game along by `LuaEvents`:
--   menu   opens the page and says "confirm";
--   setup  a second after its page shows, sets `Table` on it (below), applies
--          `Table.Players` when crowded (raising `MaxMajorPlayers` and
--          participating player count), leaves the page up for `HOLD` seconds
--          so the settings can be read, presses Confirm Settings (the shipped
--          `OnConfirmClick`) and says "confirmed";
--   menu   ensures `Table.Players` slots are open, seats the rows, and sets
--          each row's Difficulty to `Table.SeatDifficulties[id]` or `Table`'s;
--          if every one of `Seats` was seated, says "start";
--   room   once Start Game is enabled, sets row 0's Leader when `Table.Leader`
--          asks for one (`StagingRoom.lua:1813-1819, 2796-2802`;
--          `PlayerSetupLogic.lua:57-90`), leaves the rows up for `HOLD`
--          seconds and presses it (the shipped `OnReadyButton`).
--
-- THE TABLE (`Table`, quick game only): the game our single-player ladder
-- plays, not Civ VI's own Hot Seat defaults (civ6_hotseat.py `QUICK_TABLE`
-- says where each value comes from). On the setup page, each of `Map`,
-- `MapSize`, `StartPosition` and `GameSpeeds` is chosen the way the page's
-- own pulldown chooses it (`SetupParameters:SetParameterValue`, Base/Assets/
-- UI/Scripts/SetupParameters.lua:488, which writes the configuration and
-- refreshes the page), and with `ModesOff` every game mode is switched off
-- (they persist from whatever game was last set up on this install). `Difficulty` is a
-- per-player setting in a multiplayer game (SetupParameters.xml
-- `PlayerDifficulty`, ConfigurationGroup Player, HANDICAP_TYPE_ID, hashed),
-- so it is written to every row in the staging room, as that parameter's own
-- write does (SetupParameters.lua:639), and the game configuration value
-- `CIVVIS_QUICK_TABLE` says the table is the quick game's (a CIVVIS row's AI
-- bonuses follow its Difficulty only in such a game). A value the page does
-- not offer is left as it is and said; nothing here stops the chain.
-- Each press is made only if a person could make it (the button is there and
-- enabled), once, and only in the chain this launch began: a page the player
-- opens by hand later is theirs. A player who presses a key on the screen
-- while a press is waiting is not raced: the chain ends there (seen live on
-- the setup page, 2026-12-04). A click is NOT such a sign in practice: both
-- pages are a ShellBGBox, which consumes the mouse, so their input handler
-- only hears a mouse button from outside the page's column.
-- Whatever is not done is said, and the window shows that step to the player.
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
	local role = type(cfg.Role) == "string" and cfg.Role or "menu";
	local quick = cfg.Quick == true;
	local confirmed, asked = false, false;	-- menu: the chain so far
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
	-- One word down the chain, to the other two scripts' copies of this file.
	local function pass(word)
		pcall(function() LuaEvents.CivvisFrontLobby_Quick(word, cfg.ArmedAt); end);
	end
	local tbl = (quick and type(cfg.Table) == "table") and cfg.Table or nil;
	-- The setup page: one parameter set to `want` the way its pulldown sets it.
	-- What happened, as "<id>=<word>": kept (it already was), set, or why not.
	-- A domain's values come from a column with no declared type
	-- (SetupParameters.sql, `DomainValues.Value`): the start position's 2 may
	-- be read as the number or as the text "2".
	local function same(a, b)
		return a == b or (a ~= nil and b ~= nil and tostring(a) == tostring(b));
	end
	local function choose(parameters, pid, want)
		local p = parameters.Parameters and parameters.Parameters[pid] or nil;
		if p == nil then return pid .. "=absent"; end
		local now = type(p.Value) == "table" and p.Value.Value or p.Value;
		if same(now, want) then return pid .. "=kept"; end
		for _, v in ipairs(p.Values or {}) do
			if type(v) == "table" and same(v.Value, want) then
				parameters:SetParameterValue(p, v);
				local got = type(p.Value) == "table" and p.Value.Value or p.Value;
				return pid .. (same(got, want) and "=set" or ("=refused:" .. tostring(got)));
			end
		end
		return pid .. "=not-offered:" .. tostring(now);
	end
	-- Every game mode off: the page's own mode switches first (Random first, as
	-- the others are hidden while it is on), then any mode value the page did
	-- not list (a mode of content that is not loaded keeps its value too).
	local function modesOff(parameters)
		local switched, ids = 0, {};
		local order = {};
		for _, p in pairs(parameters.Parameters or {}) do
			if type(p) == "table" and type(p.ConfigurationId) == "string"
					and p.ConfigurationId:sub(1, 9) == "GAMEMODE_" then
				if p.ConfigurationId == "GAMEMODE_RANDOM" then
					table.insert(order, 1, p);
				else
					order[#order + 1] = p;
				end
			end
		end
		for _, p in ipairs(order) do
			ids[p.ConfigurationId] = true;
			if p.Value == true or p.Value == 1 then
				parameters:SetParameterValue(p, false);
				switched = switched + 1;
			end
		end
		local raw = 0;
		for _, id in ipairs(type(cfg.Modes) == "table" and cfg.Modes or {}) do
			if not ids[id] then
				local value = GameConfiguration.GetValue(id);
				if value == true or value == 1 then
					GameConfiguration.SetValue(id, false);
					raw = raw + 1;
				end
			end
		end
		if raw > 0 and type(GameSetup_RefreshParameters) == "function" then
			GameSetup_RefreshParameters();
		end
		return "modes=off(" .. switched .. "+" .. raw .. ")";
	end
	-- Raise MaxMajorPlayers when needed and set participating major player count
	-- (Base/Assets/UI/FrontEnd/GameSetupLogic.lua:812,819,825;
	-- Base/Assets/UI/FrontEnd/AdvancedSetup.lua:1383-1386;
	-- Base/Assets/UI/FrontEnd/Multiplayer/StagingRoom.lua:832-839).
	local function applyPlayers(wantPlayers)
		if type(wantPlayers) ~= "number" or wantPlayers < 2 then return nil; end
		if MapConfiguration ~= nil and type(MapConfiguration.SetMaxMajorPlayers) == "function" then
			local curMax = type(MapConfiguration.GetMaxMajorPlayers) == "function"
				and tonumber(MapConfiguration.GetMaxMajorPlayers()) or 0;
			if curMax == nil or curMax < wantPlayers then
				MapConfiguration.SetMaxMajorPlayers(wantPlayers);
			end
		end
		local hidden = 0;
		if GameConfiguration ~= nil and type(GameConfiguration.GetHiddenPlayerCount) == "function" then
			hidden = tonumber(GameConfiguration.GetHiddenPlayerCount()) or 0;
		end
		if GameConfiguration ~= nil and type(GameConfiguration.SetParticipatingPlayerCount) == "function" then
			GameConfiguration.SetParticipatingPlayerCount(wantPlayers + hidden);
		end
		if PlayerConfigurations ~= nil and SlotStatus ~= nil then
			for id = 1, wantPlayers - 1 do
				local config = PlayerConfigurations[id];
				if config ~= nil then
					local status = config:GetSlotStatus();
					if status == SlotStatus.SS_CLOSED or status == SlotStatus.SS_OPEN then
						config:SetSlotStatus(SlotStatus.SS_COMPUTER);
						if type(config.SetMajorCiv) == "function" then config:SetMajorCiv(); end
						if Network ~= nil and type(Network.BroadcastPlayerInfo) == "function" then
							Network.BroadcastPlayerInfo(id);
						end
					end
				end
			end
		end
		if GameConfiguration ~= nil and type(GameConfiguration.SetValue) == "function" then
			GameConfiguration.SetValue("CIVVIS_QUICK_PLAYERS", wantPlayers);
		end
		return "Players=" .. tostring(wantPlayers);
	end
	-- The setup page: `Table` set before Confirm Settings. Never raises.
	local function setTable()
		if tbl == nil then return; end
		local ok, told = pcall(function()
			-- The setup page's own parameters (GameSetupLogic.lua builds them as
			-- the global `g_GameParameters`): probed, as another build may not.
			if type(g_GameParameters) ~= "table"
					or type(g_GameParameters.SetParameterValue) ~= "function" then
				return "no setup parameters on this page";
			end
			local parameters = g_GameParameters;
			local parts = {};
			-- The start position after the map: Hot Seat offers it under its own
			-- default (Balanced), single player under Standard.
			for _, pair in ipairs({ { "Map", tbl.Map }, { "MapSize", tbl.MapSize },
					{ "StartPosition", tbl.StartPosition }, { "GameSpeeds", tbl.GameSpeed } }) do
				if pair[2] ~= nil then
					local done, word = pcall(choose, parameters, pair[1], pair[2]);
					parts[#parts + 1] = done and word or (pair[1] .. "=failed:" .. tostring(word));
				end
			end
			if tbl.ModesOff == true then
				local done, word = pcall(modesOff, parameters);
				parts[#parts + 1] = done and word or ("modes=failed:" .. tostring(word));
			end
			if type(tbl.Players) == "number" and tbl.Players >= 2 then
				local done, word = pcall(applyPlayers, tbl.Players);
				parts[#parts + 1] = done and word or ("Players=failed:" .. tostring(word));
			end
			pcall(function() Network.BroadcastGameConfig(); end);
			return table.concat(parts, " ");
		end);
		say("table ok=" .. tostring(ok) .. " " .. tostring(told));
	end
	-- Difficulties below Prince grant Human slots combat (+1..+3), XP (+15..+45%)
	-- and loyalty (+7) bonuses (Base/Assets/Gameplay/Data/Leaders.xml:1468-1481,
	-- 3565-3586, 5950-5955; DLC/Expansion2/Data/Expansion1_Leaders.xml:203-206,
	-- 771-774). Keep CIVVIS Human rows (SS_TAKEN, id ~= 0) at DIFFICULTY_PRINCE
	-- on low-difficulty tables so CIVVIS never receives low-difficulty cheats.
	local LOW_DIFFICULTIES = {
		DIFFICULTY_SETTLER = true,
		DIFFICULTY_CHIEFTAIN = true,
		DIFFICULTY_WARLORD = true,
	};
	-- The staging room: every row the game will play at `Table.SeatDifficulties[id]`
	-- or `Table`'s Difficulty (with CIVVIS Human rows clamped to at least Prince).
	-- Never raises.
	local function setDifficulty()
		if tbl == nil or type(tbl.Difficulty) ~= "string" then return; end
		local ok, told = pcall(function()
			local hash = DB.MakeHash(tbl.Difficulty);
			local seatDiffs = type(tbl.SeatDifficulties) == "table" and tbl.SeatDifficulties or nil;
			local ids, seen = {}, {};
			for _, id in ipairs(GameConfiguration.GetParticipatingPlayerIDs() or {}) do
				if not seen[id] then
					ids[#ids + 1] = id;
					seen[id] = true;
				end
			end
			if type(tbl.Players) == "number" and tbl.Players >= 2 then
				for id = 0, tbl.Players - 1 do
					if not seen[id] then
						ids[#ids + 1] = id;
						seen[id] = true;
					end
				end
			end
			local rows = {};
			for _, id in ipairs(ids) do
				local config = PlayerConfigurations[id];
				local status = config ~= nil and config:GetSlotStatus() or nil;
				if status == SlotStatus.SS_TAKEN or status == SlotStatus.SS_COMPUTER then
					local override = seatDiffs ~= nil and (seatDiffs[id] or seatDiffs[tostring(id)]) or nil;
					local diffName = type(override) == "string" and override or tbl.Difficulty;
					if LOW_DIFFICULTIES[diffName] and status == SlotStatus.SS_TAKEN and id ~= 0 then
						diffName = "DIFFICULTY_PRINCE";
					end
					local rowHash = (diffName == tbl.Difficulty) and hash or DB.MakeHash(diffName);
					config:SetValue("HANDICAP_TYPE_ID", rowHash);
					Network.BroadcastPlayerInfo(id);
					rows[#rows + 1] = (type(override) == "string") and (tostring(id) .. "=" .. diffName) or tostring(id);
				end
			end
			-- The game's own record that its table is the quick game's. A game
			-- configuration value is saved with the game, as `CIVVIS_SETUP` is.
			GameConfiguration.SetValue("CIVVIS_QUICK_TABLE", tbl.Difficulty);
			pcall(function() Network.BroadcastGameConfig(); end);
			return tbl.Difficulty .. " rows " .. table.concat(rows, ",");
		end);
		say("difficulty ok=" .. tostring(ok) .. " " .. tostring(told));
	end
	-- The staging room: row 0's leader, when `Table.Leader` asks for one
	-- (StagingRoom.lua:1813-1819, 2796-2802; PlayerSetupLogic.lua:57-90, 1316-1324).
	-- Never raises.
	local function setLeader()
		if tbl == nil or type(tbl.Leader) ~= "string" or tbl.Leader == "" then return; end
		local ok, told = pcall(function()
			if type(GetPlayerParameters) ~= "function" then
				return "no player parameters in this room";
			end
			local parameters = GetPlayerParameters(0);
			if parameters == nil and type(CreatePlayerParameters) == "function" then
				parameters = CreatePlayerParameters(0);
			end
			if type(parameters) ~= "table"
					or type(parameters.SetParameterValue) ~= "function" then
				return "no row-0 parameters in this room";
			end
			local word = choose(parameters, "PlayerLeader", tbl.Leader);
			local color = parameters.Parameters and parameters.Parameters["PlayerColorAlternate"] or nil;
			if word == "PlayerLeader=set" and color ~= nil then
				pcall(function() parameters:SetParameterValue(color, 0); end);
			end
			return word;
		end);
		say("leader ok=" .. tostring(ok) .. " " .. tostring(told));
	end
	local function seat()
		if armed ~= true then return; end
		local all = false;
		local ok, told = pcall(function()
			if GameConfiguration.IsHotseat() ~= true then return "not a hot seat game"; end
			-- Saved Hot Seat games (HostGame.lua:446 IsSavedGame, StagingRoom.lua:1622
			-- GAMESTATE_PREGAME) already carry their own human/AI seat assignments:
			-- never turn a saved game's Firaxis AI rows into CIVVIS humans.
			local saved = false;
			pcall(function()
				if type(GameConfiguration.IsSavedGame) == "function"
						and GameConfiguration.IsSavedGame() == true then
					saved = true;
				end
			end);
			if not saved then
				pcall(function()
					if type(GameConfiguration.GetGameState) == "function"
							and type(GameStateTypes) == "table"
							and GameStateTypes.GAMESTATE_PREGAME ~= nil then
						local state = GameConfiguration.GetGameState();
						if state ~= nil and state ~= GameStateTypes.GAMESTATE_PREGAME then
							saved = true;
						end
					end
				end);
			end
			if saved then return "saved game, left alone"; end
			if quick and confirmed and tbl ~= nil
					and type(tbl.Players) == "number" and tbl.Players >= 2 then
				pcall(applyPlayers, tbl.Players);
			end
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
			all = #mine > 0 and #mine == #(cfg.Seats or {});
			return "seated=" .. #mine .. " rows " .. table.concat(seen, ",");
		end);
		say("seats ok=" .. tostring(ok) .. " " .. tostring(told));
		if not quick or asked then return; end
		if not confirmed then return; end	-- the player confirmed: Start Game is theirs
		asked = true;
		-- The rows' Difficulty is the table's only when the table is ours: the
		-- chain confirmed the settings (a player who confirmed chose their own).
		setDifficulty();
		if ok and all then
			pass("start");
		else
			say("start declined: not every CIVVIS row could be seated");
		end
	end
	-- How long each setup screen stays up, as it will be played, before it is
	-- pressed on: long enough for a person to read it. The settings used to be
	-- made in the frame of the press, so what was on the page while it could be
	-- read was Civ VI's own defaults.
	local HOLD = 2.5;
	-- What one frame may count for towards it: a frame that took seconds (a
	-- slow computer, still loading) drew the screen once, not for seconds.
	local HOLD_FRAME = 0.5;
	-- Quick game, in the setup page's and the staging room's own scripts: press
	-- `press` (a shipped handler) once `button` can be pressed, `after` seconds
	-- of the screen being up at the earliest, giving up `within` seconds on.
	-- `prepare` (never raises) runs once the press is certain, and the screen
	-- then stays up for `HOLD` before it is made.
	local function presser(word, button, press, after, within, prepare)
		local waiting, shown, held = false, 0, nil;
		local function stop()
			waiting = false;
			pcall(function() ContextPtr:ClearUpdate(); end);
		end
		local function tick(delta)
			if not waiting then return; end
			local step = type(delta) == "number" and delta > 0 and delta or 0.05;
			shown = shown + step;
			if held ~= nil then held = held + (step < HOLD_FRAME and step or HOLD_FRAME); end
			if shown < after then return; end
			local ok, can = pcall(function()
				if GameConfiguration.IsHotseat() ~= true then return "not a hot seat game"; end
				local control = Controls[button];
				if control == nil or control:IsHidden() or control:IsDisabled() then return false; end
				return true;
			end);
			if ok and can == false and shown < within + (held ~= nil and HOLD or 0) then return; end
			if not ok or can ~= true then
				stop();
				say(word .. " declined: " .. tostring(can == false and "the button is not available" or can));
				pass("yours");
				return;
			end
			if held == nil then
				held = 0;
				if prepare ~= nil then prepare(); end
				return;
			end
			if held < HOLD then return; end
			stop();
			if word == "confirm" then pass("confirmed"); end
			local done, why = pcall(press);
			say(word .. " ok=" .. tostring(done) .. " " .. tostring(why));
			if not done then pass("yours"); end
		end
		return function()
			if waiting then return; end
			waiting, shown, held = true, 0, nil;
			local set = pcall(function() ContextPtr:SetUpdate(tick); end);
			if not set then
				waiting = false;
				say(word .. " declined: no update handler");
				pass("yours");
			end
		end, function()
			-- The player is at this screen: it is theirs from here.
			if not waiting then return; end
			stop();
			say(word .. " declined: the player is at the screen");
			pass("yours");
		end
	end
	-- Whether an input message is a person pressing something (not the mouse
	-- moving over the window, which a game that has just come forward sees).
	local function pressed(kind)
		for _, family in ipairs({ { KeyEvents, { "KeyDown", "KeyUp" } },
				{ MouseEvents, { "LButtonDown", "LButtonUp", "RButtonDown", "RButtonUp",
					"MButtonDown", "MButtonUp", "LButtonDoubleClick", "PointerDown", "PointerUp" } } }) do
			if type(family[1]) == "table" then
				for _, name in ipairs(family[2]) do
					if kind ~= nil and family[1][name] == kind then return true; end
				end
			end
		end
		return false;
	end
	local ok, problem = pcall(function()
		if role == "setup" or role == "room" then
			-- Nothing but the quick game lives in these two scripts.
			if not quick then return; end
			local stock = nil;
			if role == "setup" and type(OnConfirmClick) == "function" then stock = OnConfirmClick; end
			if role == "room" and type(OnReadyButton) == "function" then stock = OnReadyButton; end
			if type(OnShow) ~= "function" or stock == nil then
				error("this script has no OnShow or no handler to press");
			end
			-- GameSetupLogic.lua:74-75,747-784 calls MapSize_ValueNeedsChanging during
			-- StagingRoom OnShow/OnGameConfigChanged (RealizeGameSetup -> FullRefresh)
			-- and resets MaxMajorPlayers and ParticipatingPlayerCount back to MapSizes.xml's
			-- stock MaxPlayers/DefaultPlayers (6/4 for Tiny) if MaxMajorPlayers was raised
			-- for a crowded table (e.g. 7 players on Tiny). Keep our crowded count intact
			-- only while this quick launch stamped CIVVIS_QUICK_PLAYERS on this MapSize.
			if tbl ~= nil and type(tbl.Players) == "number" and tbl.Players >= 2
					and type(MapSize_ValueNeedsChanging) == "function" then
				local stockNeeds = MapSize_ValueNeedsChanging;
				MapSize_ValueNeedsChanging = function(p)
					local wantPlayers = tbl.Players;
					local okKeep, keep = pcall(function()
						if not fresh() or GameConfiguration.IsHotseat() ~= true then return false; end
						if GameConfiguration.GetValue("CIVVIS_QUICK_PLAYERS") ~= wantPlayers then return false; end
						if p == nil or type(p.Value) ~= "table" or not same(p.Value.Value, tbl.MapSize) then return false; end
						if MapConfiguration == nil or type(MapConfiguration.GetMaxMajorPlayers) ~= "function" then return false; end
						return (tonumber(MapConfiguration.GetMaxMajorPlayers()) or 0) >= wantPlayers;
					end);
					if okKeep and keep == true then return false; end
					return stockNeeds(p);
				end;
			end
			local begin, touched;
			if role == "setup" then
				begin, touched = presser("confirm", "ConfirmButton", stock, 1.0, 8.0, setTable);
			else
				begin, touched = presser("start", "ReadyButton", stock, 1.5, 12.0, setLeader);
			end
			-- The shipped input handler, registered as each script registers
			-- its own (install.py holds them to these two shapes): the setup
			-- page's takes the message, the staging room's a struct.
			if type(OnInputHandler) == "function" then
				local stockInput = OnInputHandler;
				if role == "setup" then
					ContextPtr:SetInputHandler(function(message, a, b)
						pcall(function() if pressed(message) then touched(); end end);
						return stockInput(message, a, b);
					end);
				else
					ContextPtr:SetInputHandler(function(input)
						pcall(function() if pressed(input:GetMessageType()) then touched(); end end);
						return stockInput(input);
					end, true);
				end
			end
			local due, stockShow = false, OnShow;
			-- The word comes before or after this screen is up: wait from
			-- whichever is later. `ContextPtr:IsHidden` is asked, not remembered.
			local function go()
				local hidden = true;
				pcall(function() hidden = ContextPtr:IsHidden(); end);
				if due and not hidden and fresh() then
					due = false;
					if role == "room" and tbl ~= nil
							and type(tbl.Players) == "number" and tbl.Players >= 2 then
						pcall(function()
							if MapConfiguration ~= nil
									and type(MapConfiguration.GetMaxMajorPlayers) == "function"
									and type(OnMapMaxMajorPlayersChanged) == "function" then
								OnMapMaxMajorPlayersChanged(MapConfiguration.GetMaxMajorPlayers());
							end
						end);
					end
					begin();
				end
			end
			LuaEvents.CivvisFrontLobby_Quick.Add(function(word, at)
				if at ~= cfg.ArmedAt then return; end
				if word == (role == "setup" and "confirm" or "start") then
					due = true;
					go();
				elseif word == "yours" then
					due = false;
				end
			end);
			ContextPtr:SetShowHandler(function()
				stockShow();
				go();
			end);
			-- HostGame.lua:460/:782 registers OnHide on SetHideHandler. Leaving the
			-- setup page (Load Game / Back) while a quick-game press is waiting must
			-- cancel the timer so returning to the page never ambushes the player.
			local stockHide = type(OnHide) == "function" and OnHide or nil;
			pcall(function()
				ContextPtr:SetHideHandler(function(isHide, isInit)
					if isHide ~= false then
						due = false;
						pcall(touched);
					end
					if stockHide ~= nil then return stockHide(isHide, isInit); end
				end);
			end);
			return;
		end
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
			if quick then pass("confirm"); end
			local done, why = pcall(stockHotSeat);
			say("page ok=" .. tostring(done) .. " " .. tostring(why));
			if quick and not done then pass("yours"); end
		end);
		LuaEvents.JoiningRoom_ShowStagingRoom.Add(seat);
		if quick then
			LuaEvents.CivvisFrontLobby_Quick.Add(function(word, at)
				if at ~= cfg.ArmedAt then return; end
				if word == "confirmed" then confirmed = true; end
				if word == "yours" then confirmed = false; end
			end);
		end
	end);
	-- `armed=` names the install that wrote this: Automation.log can still hold
	-- the last session's lines when the window starts reading it.
	say("loaded ok=" .. tostring(ok) .. " fresh=" .. tostring(fresh())
		.. " armed=" .. tostring(cfg.ArmedAt) .. " " .. tostring(problem)
		.. (role ~= "menu" and (" role=" .. role) or "") .. (quick and " quick" or "")
		.. (tbl ~= nil and " table" or ""));
end)();
