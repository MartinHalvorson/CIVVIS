-- >>> CivvisSoloSeat: put in front of an agent copy that plays a COMPUTER
-- rival's seat in a Single Player game (install.py, `SoloSeats`).
--
-- The agent was written for the local player: `Game.GetLocalPlayer()` says
-- whose turn it plays, `LocalPlayerTurnBegin` starts it and `ACTION_ENDTURN`
-- closes it. A rival's seat is none of those in Single Player. While its turn
-- is open as a human one (CivvisSolo.lua marks it), the game takes interface
-- requests for it like anybody's, so only those three things are re-pointed
-- here and the agent itself is untouched.
--
-- Bare globals on purpose: a UI context's globals are its own, and the agent's
-- main chunk has no register to spare (register_budget_test.lua).
if CivvisControlConfig ~= nil and CivvisControlConfig.SoloSeat == true then
	CivvisSolo = { seat = tonumber(CivvisControlConfig.HotseatSeat), shipped = {
		Game = Game, Events = Events, UI = UI, GameConfiguration = GameConfiguration } };
	-- Its turn is open for us: the gameplay side says so, on the core's clock
	-- (the interface's own copy of `IsTurnActive` runs behind it).
	function CivvisSolo.open()
		local open = ExposedMembers.CivvisSoloOpen;
		return type(open) == "table" and open.seat == CivvisSolo.seat;
	end
	-- Whose seat this copy answers for: its own while its turn is open, and
	-- while it hears that turn end (the news arrives after the close).
	function CivvisSolo.mine() return CivvisSolo.ending == true or CivvisSolo.open(); end
	-- A table that answers with the shipped one's functions, but for `ours`.
	function CivvisSolo.over(shipped, ours)
		return setmetatable(ours, { __index = function(_, key) return shipped[key]; end });
	end
	Game = CivvisSolo.over(Game, {
		GetLocalPlayer = function()
			if CivvisSolo.mine() then return CivvisSolo.seat; end
			return CivvisSolo.shipped.Game.GetLocalPlayer();
		end,
		GetLocalObserver = function()
			if CivvisSolo.mine() then return CivvisSolo.seat; end
			return CivvisSolo.shipped.Game.GetLocalObserver();
		end,
	});
	GameConfiguration = CivvisSolo.over(GameConfiguration, {
		IsHotseat = function() return true; end,
	});
	UI = CivvisSolo.over(UI, {
		RequestAction = function(action, parameters)
			if action == ActionTypes.ACTION_ENDTURN then
				if CivvisSolo.open() then ExposedMembers.CivvisSoloClose(CivvisSolo.seat, "agent"); end
				return;
			end
			return CivvisSolo.shipped.UI.RequestAction(action, parameters);
		end,
		CanEndTurn = function() return CivvisSolo.open(); end,
		-- The person's own: they have sent THEIR turn, and it reads true through
		-- the rivals' turns at times (solo-20261224T050347Z t18: a seat waited
		-- 45 s to be allowed to end). The mode is their cursor's.
		HasSentTurnComplete = function() return false; end,
		GetInterfaceMode = function() return InterfaceModeTypes.SELECTION; end,
		SetInterfaceMode = function() end,
		-- The person's own camera, sound and selection are not this seat's.
		LookAtPlot = function() end, LookAtPlotScreenPosition = function() end,
		SelectUnit = function() end, SelectCity = function() end,
		DeselectAllUnits = function() end, DeselectAll = function() end,
		PlaySound = function() end,
	});
	-- The turn's beginning and end, as this seat sees them.
	CivvisSolo.begin, CivvisSolo.done = {}, {};
	function CivvisSolo.hook(list) return { Add = function(f) list[#list + 1] = f; end, Remove = function() end }; end
	CivvisSolo.events = {
		LocalPlayerTurnBegin = CivvisSolo.hook(CivvisSolo.begin),
		LocalPlayerTurnEnd = CivvisSolo.hook(CivvisSolo.done),
		LocalPlayerChanged = CivvisSolo.hook({}),
	};
	Events = setmetatable({}, { __index = function(_, key)
		return CivvisSolo.events[key] or CivvisSolo.shipped.Events[key];
	end });
	CivvisSolo.shipped.Events.PlayerTurnActivated.Add(function(pid)
		if pid ~= CivvisSolo.seat or not CivvisSolo.open() then return; end
		for _, f in ipairs(CivvisSolo.begin) do pcall(f); end
	end);
	CivvisSolo.shipped.Events.PlayerTurnDeactivated.Add(function(pid)
		if pid ~= CivvisSolo.seat then return; end
		CivvisSolo.ending = true;
		for _, f in ipairs(CivvisSolo.done) do pcall(f); end
		CivvisSolo.ending = false;
	end);
	-- The frame clock (CivvisSoloMark.lua) while this seat's turn is open. The core
	-- publishes almost nothing then, and the agent moves on when it is ticked:
	-- `wakeHeld` is its own request for a tick at the next peek.
	--
	-- A fight the person cannot see is never drawn, so its `CombatVisEnd` never
	-- comes and every shot held the turn for the whole grace (18 s a strike,
	-- solo-20261224T052741Z t17-t19). The gameplay side says which fights are over.
	CivvisSolo.beats = 0;
	LuaEvents.CivvisControlPeek.Add(function()
		if not CivvisSolo.open() or CivvisFrames == nil then return; end
		CivvisSolo.beats = CivvisSolo.beats + 1;
		if CivvisSolo.beats % 5 ~= 0 then return; end
		local fights = ExposedMembers.CivvisSoloFights;
		if type(fights) == "table" then
			ExposedMembers.CivvisSoloFights = nil;
			for _, fight in ipairs(fights) do pcall(CivvisSolo.fought, fight); end
		end
		CivvisFrames.wakeHeld = true;
	end);
	function CivvisSolo.fought(fight)
		if fight.player ~= CivvisSolo.seat then return; end
		local first, struck = nil, nil;
		for ticket, shot in pairs(CivvisFrames.pendingStrikes or {}) do
			if shot.player == fight.player and shot.unit == fight.unit
					and (first == nil or ticket < first) then
				first, struck = ticket, shot;
			end
		end
		if struck == nil then return; end
		CivvisFrames.finishStrike(first);
		if fight.target ~= nil and UnitManager.GetUnit(fight.victim, fight.target) == nil then
			CivvisFrames.releaseKilledTarget(struck.turn, struck.x, struck.y);
		end
	end
end
-- <<< CivvisSoloSeat
