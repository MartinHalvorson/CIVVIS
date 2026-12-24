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
		Game = Game, Events = Events, UI = UI, GameConfiguration = GameConfiguration,
		DiplomacyManager = DiplomacyManager, DealManager = DealManager } };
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
	-- Diplomacy. The game tells only the person's interface about a session
	-- (`DiplomacyStatement`), so this seat never heard its own open: none of 52 offers
	-- between rivals was ever sent (single-dev1, single-dev2). The agent is told here.
	--
	-- With another rival: a deal is settled at once, by the rules between computer
	-- players. A declaration of war through a session changes nothing (single-dev2
	-- t109), so it is made on the gameplay side. A denouncement, a friendship and a
	-- mission change nothing either and have no other way in; Civ VI goes on doing
	-- those for its computer players by itself.
	--
	-- With the person: a leader's screen ends the turn of the rival behind it, so what
	-- this seat has to say waits until its turn is played (`speak`, CivvisSoloMark.lua)
	-- and the agent is told at once that it went out. War is made first, for the attack
	-- comes with it, and announced last.
	CivvisSolo.ASK, CivvisSolo.asking = "CIVVIS_SOLO_ASK", {};
	function CivvisSolo.toPerson(from, to)
		return from == CivvisSolo.seat and to == CivvisSolo.shipped.Game.GetLocalPlayer();
	end
	DiplomacyManager = CivvisSolo.over(DiplomacyManager, {
		RequestSession = function(from, to, kind, ...)
			if from ~= CivvisSolo.seat or not CivvisSolo.open() then
				return CivvisSolo.shipped.DiplomacyManager.RequestSession(from, to, kind, ...);
			end
			local person = CivvisSolo.toPerson(from, to);
			if string.find(tostring(kind), "^DECLARE_.*WAR") ~= nil then
				if ExposedMembers.CivvisSoloWar(from, to, kind) and person then CivvisSolo.say(to, { kind = kind }); end
			elseif kind == "MAKE_DEAL" then
				CivvisSolo.asking[to] = { kind = kind, person = person, beats = 0 };
				if not person then CivvisSolo.shipped.DiplomacyManager.RequestSession(from, to, kind, ...); end
			elseif person then
				CivvisSolo.say(to, { kind = kind });
			end
		end,
		CloseSession = function(session)
			if session == CivvisSolo.ASK then return; end
			return CivvisSolo.shipped.DiplomacyManager.CloseSession(session);
		end,
		GetKeyName = function(key)
			if key == CivvisSolo.ASK then return "MAKE_DEAL"; end
			return CivvisSolo.shipped.DiplomacyManager.GetKeyName(key);
		end,
	});
	DealManager = CivvisSolo.over(DealManager, {
		SendWorkingDeal = function(action, from, to)
			local ask = from == CivvisSolo.seat and CivvisSolo.asking[to] or nil;
			if ask ~= nil then ask.sent = ask.beats; end
			if ask == nil or not ask.person then
				return CivvisSolo.shipped.DealManager.SendWorkingDeal(action, from, to);
			end
			if action == DealProposalAction.PROPOSED or action == DealProposalAction.ADJUSTED then
				CivvisSolo.say(to, ask);
			end
		end,
	});
	function CivvisSolo.say(to, ask)
		local asks = ExposedMembers.CivvisSoloAsks;
		if type(asks) ~= "table" then asks = {}; ExposedMembers.CivvisSoloAsks = asks; end
		local mine = asks[CivvisSolo.seat] or {};
		asks[CivvisSolo.seat] = mine;
		-- An offer waits behind anything else.
		table.insert(mine, ask.kind == "MAKE_DEAL" and #mine + 1 or 1,
			{ kind = ask.kind, turn = ExposedMembers.CivvisSoloOpen.turn });
	end
	-- Tell the agent what the game does not: its session is open, and once its offer
	-- is out and had a moment to be answered, over.
	function CivvisSolo.answer()
		for to, ask in pairs(CivvisSolo.asking) do
			ask.beats = ask.beats + 1;
			local session = CivvisSolo.ASK;
			if not ask.person then session = CivvisSolo.shipped.DiplomacyManager.FindOpenSessionID(CivvisSolo.seat, to); end
			if ask.told ~= true and session ~= nil then
				ask.told = true;
				pcall(CivvisOnDiplomacyStatement, CivvisSolo.seat, to, { SessionID = session, StatementType = CivvisSolo.ASK });
			end
			if ask.beats > 100 or (ask.sent ~= nil and ask.beats - ask.sent > (ask.person and 0 or 15)) then
				CivvisSolo.asking[to] = nil;
				if CivvisTrade.sessions[to] ~= nil then
					CivvisTrade.close(CivvisSolo.seat, to, "solo_asked");
				end
			end
		end
	end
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
		if not CivvisSolo.open() then CivvisSolo.asking = {}; return; end
		CivvisSolo.answer();
		if CivvisFrames == nil then return; end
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
