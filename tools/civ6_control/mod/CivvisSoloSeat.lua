-- >>> CivvisSoloSeat: put in front of an agent copy that plays a COMPUTER
-- rival's seat in a Single Player game (install.py, `SoloSeats`).
-- Ships in one file with CivvisControlAgent.lua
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
	-- The agent refuses and closes a session that held its turn for ten seconds. Here that
	-- is a person reading an offer (single-20261224T091016Z t30 took one off their screen),
	-- and what else is left open CivvisSoloMark.lua sees to.
	CivvisControlConfig.OrphanSessionSeconds = math.huge;
	-- While loading, this rival receives no ticks. Its first activated
	-- turn can publish the board immediately. Survey the seat on that
	-- same call so the first decision has the ruleset and player id.
	CivvisControlConfig.StartAfterTicks = CivvisControlConfig.StartAfterTicks or 1;
	CivvisSolo = { seat = tonumber(CivvisControlConfig.HotseatSeat), shipped = {
		Game = Game, Events = Events, LuaEvents = LuaEvents, UI = UI, GameConfiguration = GameConfiguration,
		DiplomacyManager = DiplomacyManager, DealManager = DealManager } };
	-- Restore the shared defaults on every assignment. Culture and Religion
	-- can have different experimental lists even though they use one switch.
	do
		local cfg = CivvisControlConfig;
		local science, other = cfg.ScienceCongressRacer, cfg.LaneCongressRacer;
		function CivvisSolo.congress(extra)
			local lanes, lane = cfg.SoloCongressLanes, cfg.VictoryLane;
			if type(lanes) ~= "table" then return; end
			local race = (extra == true or extra == 1) and lanes[lane] == true;
			cfg.ScienceCongressRacer = (race and lane == "science") or science;
			cfg.LaneCongressRacer = (race and (lane == "culture" or lane == "religious")) or other;
		end
	end
	-- The gameplay side reserves the seat on PlayerTurnStarted. The interface
	-- can still be on the previous turn. On two openings a tick in this gap
	-- spent the entire first turn on refused orders, including the Settler's.
	function CivvisSolo.reserved()
		local open = ExposedMembers.CivvisSoloOpen;
		return type(open) == "table" and open.seat == CivvisSolo.seat;
	end
	-- Wait for the same activation the shipped UnitPanel hears (UnitPanel.lua:4251).
	-- Keep checking the core as well. It can move on before deactivation arrives.
	function CivvisSolo.open()
		return CivvisSolo.played == true and CivvisSolo.reserved()
			and (not CivvisSolo.channel or CivvisSolo.channel.live());
	end
	-- Whose seat this copy answers for: its own while its turn is open, and
	-- while it hears that turn end (the news arrives after the close).
	-- And while it reads its coming board early (`look`, below), which only reads.
	function CivvisSolo.mine()
		return CivvisSolo.ending == true or CivvisSolo.looking == true or CivvisSolo.open();
	end
	-- A table that answers with the shipped one's functions, but for `ours`.
	function CivvisSolo.over(shipped, ours)
		return setmetatable(ours, { __index = function(_, key) return shipped[key]; end });
	end
	-- A game that starts in a later era does not begin at turn 1: at Online speed one of
	-- the Information era opens on turn 208, and its 250 turns count from there. The engine
	-- counts from 1, and so does this copy of the agent (`TopPanel.lua:390` takes the start
	-- off as well). `counted` is for a turn that the game itself names. What CivvisSolo
	-- keeps for the other scripts stays in the game's own turns.
	function CivvisSolo.counted(turn)
		local known, start = pcall(CivvisSolo.shipped.GameConfiguration.GetStartTurn);
		start = known and tonumber(start) or 1;
		if start <= 1 or type(turn) ~= "number" or turn < 0 then return turn; end
		return math.max(0, turn - start + 1);
	end
	Game = CivvisSolo.over(Game, {
		GetCurrentGameTurn = function()
			return CivvisSolo.counted(CivvisSolo.coming or CivvisSolo.shipped.Game.GetCurrentGameTurn());
		end,
		GetLocalPlayer = function()
			if CivvisSolo.mine() then return CivvisSolo.seat; end
			-- CivvisSeat.mine admits the matching local player. The person's
			-- slot can have an agent copy too, but never a turn for that copy.
			local pid = CivvisSolo.shipped.Game.GetLocalPlayer();
			if pid == CivvisSolo.seat then return -1; end
			return pid;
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
				-- Units parked now only keep the game core busy, so they still look ready and
				-- are parked again at the next look: 756 requests and 12 s for one turn of a
				-- religious rival (Windows, 2026-12-30, t115). So park no more from here on.
				if CivvisSolo.open() and ExposedMembers.CivvisSoloClose(CivvisSolo.seat, "agent") and CivvisQueue then
					CivvisQueue.handedOverTurn = Game.GetCurrentGameTurn();
				end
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
		-- A board read ahead is read, and nothing else (`look`, below).
		RequestPlayerOperation = function(...)
			if CivvisSolo.looking then error("an order while reading ahead"); end
			return CivvisSolo.shipped.UI.RequestPlayerOperation(...);
		end,
		-- The person's own camera, sound and selection are not this seat's.
		LookAtPlot = function() end, LookAtPlotScreenPosition = function() end,
		SelectUnit = function() end, SelectCity = function() end,
		DeselectAllUnits = function() end, DeselectAll = function() end,
		PlaySound = function() end,
	});
	-- Diplomacy. The game tells only the person's interface about a session
	-- (`DiplomacyStatement`), so this seat never heard its own open: none of 52 offers
	-- between rivals was ever sent (single-dev1, single-dev2). And a session opened in
	-- its turn ends that turn. So the agent only says what it wants here, hears at once
	-- that it went out, and CivvisSoloMark.lua does it.
	--
	-- A deal with another CIVVIS rival waits in `CivvisSoloMail` ("from:to") for that
	-- rival's own engine, which takes it, refuses it or answers with another on its
	-- turn, as between two seats of a Hot Seat game. Civ VI's own answer for a computer
	-- player is not asked: a script cannot tell its yes from its no, and an ACCEPTED
	-- sent after a no still makes the deal (AI_REFUSE_DEAL, then DiplomacyDealEnacted,
	-- solo-20261224T075119Z t19). For the same reason nothing is offered to a rival
	-- Civ VI plays.
	--
	-- A war declared through a session changes nothing (single-dev2 t109), so it is made
	-- on the gameplay side, and announced to the person last. A denouncement is no more
	-- than words in a session either, so it is made with `SendAction`, whose twin
	-- `TestAction` DeclareWarPopup.lua:111 calls (single-20261224T095021Z t28 and t29).
	-- A friendship between two CIVVIS rivals is made on the gameplay side too (`pact`); the
	-- person answers theirs on the leader's screen.
	CivvisSolo.ASK, CivvisSolo.asking = "CIVVIS_SOLO_ASK", {};
	ExposedMembers.CivvisSoloMail = ExposedMembers.CivvisSoloMail or {};
	function CivvisSolo.person()
		local open = ExposedMembers.CivvisSoloOpen;
		return type(open) == "table" and open.person or CivvisSolo.shipped.Game.GetLocalPlayer();
	end
	function CivvisSolo.fellow(other)
		-- The app installs a copy for every possible seat. A split game
		-- gives only some of them to the engine.
		local found = ExposedMembers.CivvisSoloSeats;
		if type(found) == "table" and not found[other] then return false; end
		for _, seat in ipairs(CivvisControlConfig.HotseatSeats or {}) do
			if tonumber(seat) == other then return other ~= CivvisSolo.seat; end
		end
		return false;
	end
	-- The offer from one rival to another that waits for its answer. One left three
	-- turns (its engine stopped, or either is gone) is off the table.
	function CivvisSolo.mail(from, to)
		local mail = ExposedMembers.CivvisSoloMail;
		local offer = mail[from .. ":" .. to];
		local age = offer and CivvisSolo.shipped.Game.GetCurrentGameTurn() - offer.turn;
		if age and (age < 0 or age > 3) then
			mail[from .. ":" .. to], offer = nil, nil;
		end
		return offer;
	end
	-- An offer from the mail, read like the game's own deal.
	function CivvisSolo.deal(offer)
		local quiet = { __index = function() return function() return nil; end; end };
		local items = {};
		for i, term in ipairs(offer.items) do
			items[i] = setmetatable({ GetFromPlayerID = function() return term.from; end,
				GetType = function() return term.kind; end, GetSubType = function() return term.sub; end,
				GetValueType = function() return term.value; end, GetAmount = function() return term.amount; end,
				IsLocked = function() return term.locked; end,
				GetParameterValue = function(_, name) if name == "WarType" then return term.war_type; end end,
				GetDuration = function() return term.duration; end }, quiet);
		end
		return setmetatable({ GetItemCount = function() return #items; end,
			Items = function()
				local i = 0;
				return function() i = i + 1; return items[i]; end;
			end }, quiet);
	end
	-- Only what the shipped screen would let a person choose
	-- (DiplomacyStatementSupport.lua:167).
	function CivvisSolo.act(to, kind, choice)
		if DiplomacyActionTypes == nil or DiplomacyActionTypes[kind] == nil then return false; end
		local valid, why = Players[CivvisSolo.seat]:GetDiplomacy():IsDiplomaticActionValid(choice, to, true);
		if valid ~= true then
			-- The game's own reasons, for our log (DiplomacyStatementSupport.lua:176 shows a person them).
			pcall(function()
				local said = {};
				for _, text in ipairs(why and why.FailureReasons or {}) do said[#said + 1] = Locale.Lookup(text); end
				Automation.Log(string.format("CIVVIS_SOLO no %s seat=%d to=%d turn=%d: %s\n", kind, CivvisSolo.seat, to,
					CivvisSolo.shipped.Game.GetCurrentGameTurn(), table.concat(said, " / ")));
			end);
			return false;
		end
		local function send()
			CivvisSolo.shipped.DiplomacyManager.SendAction(CivvisSolo.seat, to, DiplomacyActionTypes[kind], {});
		end
		-- Civ VI carries it out only when the local player is one of the two: none of 24
		-- denouncements between rivals took effect (single-20261224T140811Z). To be that
		-- player for a moment in its turn ends the turn there and then, so it goes out
		-- with End Turn, when the seat is the local player anyway (`CivvisSoloPressed`).
		local open = ExposedMembers.CivvisSoloOpen;
		if to == CivvisSolo.person() or type(open) ~= "table" then
			send();
		else
			-- A Delegation or an Embassy for another rival never arrived this way: 30 sent in
			-- three rounds of a Huge game, none there a turn later, and the same ones sent
			-- again. They go along when the seat is made local anyway, but do not ask for it.
			local box = kind == "DENOUNCE" and "words" or "missions";
			open[box] = open[box] or {};
			open[box][#open[box] + 1] = send;
		end
		return true;
	end
	-- A friendship or an alliance with another CIVVIS rival. Each engine says once a turn
	-- whose friendship it would accept, by the judgement that answers one in our own game
	-- (order `pact_welcome`), so what another asks for is settled at once. A
	-- DECLARE_FRIEND sent with `SendAction`, as a denouncement is, leaves its date and no
	-- friendship (single-20261225T012721Z t44: the two were at war at t51), so the
	-- gameplay side makes it (CivvisSolo.lua, `CivvisSoloPact`).
	--
	-- An alliance needs a friendship first, and an engine asks for one every twelve turns
	-- only: what it asked for follows as soon as the game allows it.
	CivvisSolo.courting = {};
	function CivvisSolo.welcome(list)
		local word = { turn = CivvisSolo.shipped.Game.GetCurrentGameTurn(), from = {} };
		for id in string.gmatch(tostring(list), "%d+") do word.from[tonumber(id)] = true; end
		local words = ExposedMembers.CivvisSoloWelcome or {};
		ExposedMembers.CivvisSoloWelcome = words;
		words[CivvisSolo.seat] = word;
	end
	function CivvisSolo.pact(to, alliance)
		local turn = CivvisSolo.shipped.Game.GetCurrentGameTurn();
		local word = (ExposedMembers.CivvisSoloWelcome or {})[to];
		if word == nil or math.abs(turn - word.turn) > 2 or not word.from[CivvisSolo.seat] then
			return false, "pact_not_welcome";
		end
		local function ask(kind)
			local action = kind or "DECLARE_FRIENDSHIP";
			local present = (not GameInfo or not GameInfo.DiplomaticActions
					or GameInfo.DiplomaticActions["DIPLOACTION_" .. action] ~= nil)
				and (kind == nil or not GameInfo or not GameInfo.Alliances
					or GameInfo.Alliances[kind] ~= nil);
			local allowed = false;
			if present then
				pcall(function()
					if Players[CivvisSolo.seat]:GetDiplomacy():IsDiplomaticActionValid("DIPLOACTION_" .. action, to, true) ~= true then
						return;
					end
					allowed = true;
				end);
			end
			if not allowed then
				return false;
			end
			UI.RequestPlayerOperation(CivvisSolo.seat, PlayerOperations.EXECUTE_SCRIPT,
				{ OnStart = "CivvisSoloPact", Target = to, Alliance = kind });
			return true;
		end
		if alliance ~= nil and ask(alliance) then
			CivvisSolo.courting[to] = nil;
			return true, "alliance_made";
		end
		if alliance ~= nil and (CivvisSolo.courting[to] or {}).alliance ~= alliance then
			CivvisSolo.courting[to] = { alliance = alliance, turn = turn };
		end
		if ask() then return true, "friendship_made"; end
		return false, "pact_not_offered";
	end
	function CivvisSolo.court()
		local turn = CivvisSolo.shipped.Game.GetCurrentGameTurn();
		for to, wish in pairs(CivvisSolo.courting) do
			if turn - wish.turn > 12 or turn < wish.turn then
				CivvisSolo.courting[to] = nil;
			elseif turn > wish.turn then
				CivvisSolo.pact(to, wish.alliance);
			end
		end
	end
	-- A friendship offered to the person, on the leader's screen. A no is an answer: after
	-- the first question fifteen turns pass, after the second thirty, and so on. Only one
	-- that came up on their screen counts (CivvisSoloMark.lua, `wooed`): of all the
	-- rivals together one asks a turn, and the others ask again.
	function CivvisSolo.befriend(to)
		local turn = CivvisSolo.shipped.Game.GetCurrentGameTurn();
		local diplomacy = Players[CivvisSolo.seat]:GetDiplomacy();
		local wooed = ExposedMembers.CivvisSoloWooed or {};
		local last = wooed[CivvisSolo.seat];
		-- Saying yes clears this leader's refusal count. Keep the date
		-- so another leader still waits before asking.
		if last ~= nil and (diplomacy:GetDeclaredFriendshipTurn(to) or -1) >= last.turn then
			last.times = 0;
		end
		if last ~= nil and turn >= last.turn and turn - last.turn < 15 * last.times then
			return false, "friendship_cooldown";
		end
		-- The planner estimates whether the other leader will say yes. When
		-- asking a person, use OUR opinion of them and the game's contact
		-- date (DiplomacyRibbon.lua), including after a save is loaded.
		local ok, ready = pcall(function()
			local met = diplomacy:GetMetTurn(to);
			local speed = GameInfo.GameSpeeds and GameConfiguration.GetGameSpeedType
				and GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()];
			local wait = math.max(5, math.ceil(8 * (speed and speed.CostMultiplier or 100) / 100));
			if not met or met < 0 or turn - met < wait or diplomacy:IsAtWarWith(to) then return false; end
			local ai = Players[CivvisSolo.seat]:GetDiplomaticAI();
			local state = GameInfo.DiplomaticStates[ai:GetDiplomaticStateIndex(to)];
			return state and state.StateType == "DIPLO_STATE_FRIENDLY";
		end);
		if not ok or not ready then return false, "friendship_not_ready"; end
		-- Space out different leaders too. Only a request the person
		-- actually heard starts this clock (CivvisSoloMark.lua).
		for seat, heard in pairs(wooed) do
			if seat ~= CivvisSolo.seat and turn >= heard.turn and turn - heard.turn < 5 then
				return false, "friendship_cooldown";
			end
		end
		if GameInfo and GameInfo.DiplomaticActions
				and GameInfo.DiplomaticActions["DIPLOACTION_DECLARE_FRIENDSHIP"] == nil then
			return false, "friendship_not_offered";
		end
		local allowed = false;
		pcall(function()
			if diplomacy:IsDiplomaticActionValid("DIPLOACTION_DECLARE_FRIENDSHIP", to, true) ~= true then
				return;
			end
			allowed = true;
		end);
		if not allowed then
			return false, "friendship_not_offered";
		end
		for _, ask in ipairs((ExposedMembers.CivvisSoloAsks or {})[CivvisSolo.seat] or {}) do
			if ask.kind == "DECLARE_FRIEND" and ask.turn == turn then return false, "friendship_cooldown"; end
		end
		CivvisSolo.say(to, "DECLARE_FRIEND");
		return true, "friendship_asked";
	end
	function CivvisSolo.isAllianceDeal(items)
		local alliance = DealAgreementTypes and DealAgreementTypes.ALLIANCE;
		if alliance == nil or type(items) ~= "table" then return false; end
		for _, term in ipairs(items) do
			if term.kind == DealItemTypes.AGREEMENTS and term.sub == alliance then return true; end
		end
		return false;
	end
	-- Polite escalating backoff (15 / 30 / 45 turns) for Alliance proposals to the
	-- person, mirroring `befriend`. Resets once an alliance is actually enacted.
	function CivvisSolo.allyReady(to)
		local turn = CivvisSolo.shipped.Game.GetCurrentGameTurn();
		local allied = ExposedMembers.CivvisSoloAllied or {};
		local last = allied[CivvisSolo.seat];
		if last ~= nil and turn >= last.turn and turn - last.turn < 15 * last.times then
			return false;
		end
		for _, ask in ipairs((ExposedMembers.CivvisSoloAsks or {})[CivvisSolo.seat] or {}) do
			if ask.kind == "MAKE_DEAL" and ask.to == to and ask.turn == turn
					and CivvisSolo.isAllianceDeal(ask.items) then
				return false;
			end
		end
		return true;
	end
	-- An abandoned MAKE_DEAL can leave an apparent gift when the
	-- person next opens this leader's trade screen. Only discard our
	-- own unsent draft, and only while the exact terms still match.
	function CivvisSolo.dropAsk(to)
		local ask = CivvisSolo.asking[to];
		CivvisSolo.asking[to] = nil;
		if not ask or ask.sent or not ask.draft then return; end
		pcall(function()
			local from, deals = CivvisSolo.seat, CivvisSolo.shipped.DealManager;
			if deals.HasPendingDeal(from, to) ~= false or deals.HasPendingDeal(to, from) ~= false
					or CivvisSolo.shipped.DiplomacyManager.FindOpenSessionID(from, to) ~= nil then return; end
			if ExposedMembers.CivvisSoloTerms(from, to, ask.draft) then
				deals.ClearWorkingDeal(DealDirection.OUTGOING, from, to);
			end
		end);
	end
	DiplomacyManager = CivvisSolo.over(DiplomacyManager, {
		RequestSession = function(from, to, kind, ...)
			if from ~= CivvisSolo.seat or not CivvisSolo.open() then
				return CivvisSolo.shipped.DiplomacyManager.RequestSession(from, to, kind, ...);
			end
			local war = string.find(tostring(kind), "^DECLARE_.*WAR") ~= nil;
			if kind == "DENOUNCE" and not CivvisSolo.act(to, kind, "DIPLOACTION_DENOUNCE") then return; end
			if kind == "DIPLOMATIC_DELEGATION" and to ~= CivvisSolo.person() and CivvisSolo.fellow(to) then
				CivvisSolo.act(to, "SET_DELEGATION", "DIPLOACTION_DIPLOMATIC_DELEGATION");
				return;
			end
			if kind == "RESIDENT_EMBASSY" and to ~= CivvisSolo.person() and CivvisSolo.fellow(to) then
				CivvisSolo.act(to, "SET_EMBASSY", "DIPLOACTION_RESIDENT_EMBASSY");
				return;
			end
			if kind == "DECLARE_FRIEND" and to == CivvisSolo.person() then CivvisSolo.befriend(to); return; end
			if kind == "DECLARE_FRIEND" and CivvisSolo.fellow(to) then CivvisSolo.pact(to); return; end
			if kind == "MAKE_DEAL" then
				-- Answered at once: the agent has one session at a time, and turned down
				-- its own second deal of a turn while it waited for this one.
				local ask = { beats = 0 };
				if to == CivvisSolo.person() then ask.draft = ExposedMembers.CivvisSoloTerms(from, to); end
				CivvisSolo.asking[to] = ask;
				CivvisSolo.answer();
			else
				-- Behind the orders already asked for (CivvisSolo.lua, `CivvisSoloWar`).
				if war then
					UI.RequestPlayerOperation(from, PlayerOperations.EXECUTE_SCRIPT,
						{ OnStart = "CivvisSoloWar", Target = to, Statement = kind });
				end
				if to == CivvisSolo.person() then CivvisSolo.say(to, kind); end
			end
		end,
		CloseSession = function(session)
			if session == CivvisSolo.ASK then
				-- Closed with nothing sent: the offer it was to answer can no longer be made
				-- (its Gold is spent), so it comes off the table.
				for to, ask in pairs(CivvisSolo.asking) do
					if ask.beats > 0 and not ask.sent then
						CivvisSolo.dropAsk(to);
						ExposedMembers.CivvisSoloMail[to .. ":" .. CivvisSolo.seat] = nil;
					end
				end
				return;
			end
			return CivvisSolo.shipped.DiplomacyManager.CloseSession(session);
		end,
		GetKeyName = function(key)
			if key == CivvisSolo.ASK then return "MAKE_DEAL"; end
			return CivvisSolo.shipped.DiplomacyManager.GetKeyName(key);
		end,
	});
	-- Whether `to` is the active recipient of an Aid Request emergency that this
	-- seat is competing in (`GetEmergencyInfoTable`, as in CivvisControlAgent.lua).
	function CivvisSolo.aidTarget(to)
		local ok, matched = pcall(function()
			local manager = CivvisSolo.shipped.Game.GetEmergencyManager
				and CivvisSolo.shipped.Game.GetEmergencyManager();
			if not manager then return false; end
			for _, crisis in ipairs(manager:GetEmergencyInfoTable(CivvisSolo.seat) or {}) do
				local row = GameInfo and GameInfo.EmergencyAlliances
					and GameInfo.EmergencyAlliances[crisis.EmergencyType];
				local kind = (row and row.EmergencyType) or tostring(crisis.EmergencyType or "");
				if (kind == "EMERGENCY_SEND_AID" or kind == "EMERGENCY_SEND_MILITARY_AID")
						and tonumber(crisis.TargetID) == to
						and (crisis.HasBegun == true or crisis.HasBegun == nil)
						and (tonumber(crisis.TurnsLeft) or 0) >= 0 then
					for _, mid in ipairs(crisis.MemberIDs or {}) do
						if tonumber(mid) == CivvisSolo.seat then return true; end
					end
				end
			end
			return false;
		end);
		return ok and matched == true;
	end
	function CivvisSolo.isPeaceDeal(items)
		local peace = DealAgreementTypes and DealAgreementTypes.MAKE_PEACE;
		if peace == nil or type(items) ~= "table" then return false; end
		for _, term in ipairs(items) do
			if term.kind == DealItemTypes.AGREEMENTS and term.sub == peace then return true; end
		end
		return false;
	end
	DealManager = CivvisSolo.over(DealManager, {
		HasPendingDeal = function(from, to)
			if from == CivvisSolo.person() or to == CivvisSolo.person() then
				return CivvisSolo.shipped.DealManager.HasPendingDeal(from, to);
			end
			return CivvisSolo.mail(from, to) ~= nil;
		end,
		GetWorkingDeal = function(direction, from, to)
			local offer = direction == DealDirection.OUTGOING and to == CivvisSolo.seat and CivvisSolo.mail(from, to);
			if offer then return CivvisSolo.deal(offer); end
			return CivvisSolo.shipped.DealManager.GetWorkingDeal(direction, from, to);
		end,
		SendWorkingDeal = function(action, from, to)
			if from ~= CivvisSolo.seat then return; end
			local ask = CivvisSolo.asking[to];
			local P = DealProposalAction;
			if ask and ask.draft and action == P.CLOSED then CivvisSolo.dropAsk(to); end
			if ask ~= nil then ask.sent = true; end
			local offers = action == P.PROPOSED or action == P.ADJUSTED;
			if to == CivvisSolo.person() then
				if offers then CivvisSolo.say(to, "MAKE_DEAL"); end
				return;
			end
			if not CivvisSolo.fellow(to) then return; end
			local mail, out, back = ExposedMembers.CivvisSoloMail, from .. ":" .. to, to .. ":" .. from;
			if action == P.CLOSED then mail[out] = nil; end
			if action == P.ACCEPTED then
				local offer = CivvisSolo.mail(to, from);
				if offer and offer.items then CivvisSolo.say(to, "ACCEPTED", offer.items); end
			end
			if action == P.ACCEPTED or action == P.REJECTED or action == P.REJECTED_PERMANENT or offers then
				mail[back] = nil;
			end
			local items = offers and ExposedMembers.CivvisSoloTerms(from, to) or {};
			-- Gold for nothing warms a leader Civ VI plays; another engine it only pays,
			-- except for lump-Gold Aid Request gifts during an active emergency.
			local gift, lumpGold = #items > 0, #items > 0;
			for _, term in ipairs(items) do
				local money = term.kind == DealItemTypes.GOLD or term.kind == DealItemTypes.FAVOR;
				gift = gift and money and term.from == from;
				lumpGold = lumpGold and term.kind == DealItemTypes.GOLD
					and term.from == from and (term.duration or 0) == 0 and (term.amount or 0) > 0;
			end
			if offers and (not gift or (lumpGold and CivvisSolo.aidTarget(to))) then
				mail[out] = { turn = CivvisSolo.shipped.Game.GetCurrentGameTurn(), items = items };
			end
		end,
	});
	-- A rejected or deferred quote must not leave free goods on the
	-- working table when the person next opens the leader screen.
	function CivvisSolo.humanOffer(to, items)
		if CivvisSolo.isPeaceDeal(items) or CivvisSolo.isAllianceDeal(items) then return true; end
		local aid = #items > 0;
		for _, term in ipairs(items) do
			local positive = (tonumber(term.amount) or 0) > 0;
			if term.from == to then
				-- A quantity clamped to zero buys nothing. Agreements,
				-- cities and Great Works do not need an amount.
				local counted = term.kind == DealItemTypes.GOLD or term.kind == DealItemTypes.FAVOR
					or term.kind == DealItemTypes.RESOURCES;
				if not counted or positive then return true; end
				aid = false;
			else
				aid = aid and term.kind == DealItemTypes.GOLD and (term.duration or 0) == 0 and positive;
			end
		end
		return aid and CivvisSolo.aidTarget(to);
	end
	function CivvisSolo.say(to, kind, agreed)
		local deal = kind == "MAKE_DEAL" or kind == "ACCEPTED";
		local items = deal and ExposedMembers.CivvisSoloTerms(CivvisSolo.seat, to, agreed) or nil;
		if kind == "MAKE_DEAL" and to == CivvisSolo.person() then
			-- Delivery rebuilds the validated copy next turn, never this draft.
			CivvisSolo.shipped.DealManager.ClearWorkingDeal(DealDirection.OUTGOING, CivvisSolo.seat, to);
			if not items or not CivvisSolo.humanOffer(to, items) then return; end
		end
		if deal and not items then return; end
		local asks = ExposedMembers.CivvisSoloAsks;
		if type(asks) ~= "table" then asks = {}; ExposedMembers.CivvisSoloAsks = asks; end
		local mine = asks[CivvisSolo.seat] or {};
		asks[CivvisSolo.seat] = mine;
		-- An ordinary trade offer waits behind wars, denouncements and peace offers.
		local back = deal and not (kind == "MAKE_DEAL" and CivvisSolo.isPeaceDeal(items));
		table.insert(mine, back and #mine + 1 or 1, { to = to, kind = kind,
			turn = ExposedMembers.CivvisSoloOpen.turn, items = items });
	end
	-- Answer the agent in the game's place: its session is open, and once it has said
	-- its piece, over.
	function CivvisSolo.answer()
		for to, ask in pairs(CivvisSolo.asking) do
			ask.beats = ask.beats + 1;
			if ask.beats == 1 then
				pcall(CivvisOnDiplomacyStatement, CivvisSolo.seat, to, { SessionID = CivvisSolo.ASK, StatementType = CivvisSolo.ASK });
			end
			if ask.sent or ask.beats > 100 then
				CivvisSolo.dropAsk(to);
				if CivvisTrade.sessions[to] ~= nil then CivvisTrade.close(CivvisSolo.seat, to, "solo_asked"); end
			end
		end
	end
-- BEGIN only for the built-in engine: the desktop app's scripts go without (install.py)
	-- In a late turn a unit that stays where it is gets no request. The end of the turn
	-- uses up what moves all of them have left at once (`settle` in CivvisSolo.lua),
	-- whether they were told to skip it or not. From turn 110 on each of nine rivals sent
	-- 17 such requests a turn, a quarter of all, not counting repeats (2026-12-30), and
	-- the game takes 55 to 117 a second, on a slow computer too. FORTIFY still goes out:
	-- it is worth Strength.
	--
	-- Every request costs 10 to 14 ms of the person's wait, 50 on a slow processor. A
	-- quarter of all were `UNITCOMMAND_CANCEL`, for a unit with a walk still to go (turns
	-- 145 to 149, nine rivals, 2026-12-31: 871 of 3,432). Any operation asked for takes
	-- that walk's place by itself: without the cancels 459 of 462 such units moved as
	-- told, of those with no walk left 543 of 550.
	--
	-- A walk that nothing takes the place of stays as well. Civ VI's own AI plans one
	-- anew each turn for the units it believes it commands, so a cancel lasted one turn:
	-- 38 to 41 went out a round once idle soldiers rested. The walk cannot happen. Civ VI
	-- takes it up as a turn ends, and by then `settle` (CivvisSolo.lua) has used up the
	-- moves of every unit, whichever way the turn ends.
	if CivvisControlConfig.SoloEmbedded == true then
		local shipped, idle = UnitManager, {};
		local left, leftOn, clans = {}, nil, nil;
		for _, name in ipairs({ "SKIP_TURN", "ALERT", "SLEEP" }) do
			pcall(function() idle[GameInfo.UnitOperations["UNITOPERATION_" .. name].Hash] = true; end);
		end
		UnitManager = setmetatable({
			RequestOperation = function(unit, operation, ...)
				local late = CivvisFrames and CivvisFrames.GROUND_LOOKS_TO;
				if late and idle[operation] and Game.GetCurrentGameTurn() >= late then return; end
				if next(left) ~= nil then pcall(function() left[unit:GetID()] = nil; end); end
				CivvisSolo.askedAt = CivvisSolo.beats;
				return shipped.RequestOperation(unit, operation, ...);
			end,
			RequestCommand = function(...)
				CivvisSolo.askedAt = CivvisSolo.beats;
				return shipped.RequestCommand(...);
			end,
		}, { __index = shipped });
		-- Whether this unit's old walk needs no cancel (`cancelQueuedPaths`). One that
		-- the game is carrying out does, and so does every one where a clan can be hired
		-- or sent away: that command goes to the unit before any order.
		function CivvisSolo.leavesPath(id, underway, named)
			if clans == nil then
				local ok, row = pcall(function() return GameInfo.UnitCommands["UNITCOMMAND_TREAT_WITH_CLAN_DISPERSE"]; end);
				clans = not ok or row ~= nil;
			end
			if underway or clans then return false; end
			if not named then
				local turn = Game.GetCurrentGameTurn();
				if leftOn ~= turn then left, leftOn = {}, turn; end
				left[id] = true;
			end
			return true;
		end
		-- The planner's board shows such a walk as cancelled, as it was before.
		function CivvisSolo.leftPath(id) return left[id] == true; end
	end
	-- What the agent's readers ask of a seat that the planner inside the game plays.
	do
		-- A board read ahead of its turn (`look`, below) can stop after every `rest` units or
		-- cities. One that is gone by the time its turn comes is left out.
		function CivvisSolo.eachSlowly(player, list, fn, rest)
			local ids = {};
			CivvisK.guard(function()
				for _, thing in player[list](player):Members() do ids[#ids + 1] = thing:GetID(); end
			end);
			for i, id in ipairs(ids) do
				CivvisK.guard(function()
					local thing = player[list](player):FindID(id);
					if thing ~= nil then fn(thing); end
				end);
				if i % rest == 0 then CivvisK.breathe(); end
			end
		end
		-- How many units and cities this seat has that its last board did not. `note` writes
		-- them down as a board goes out.
		local roster = {};
		function CivvisSolo.newcomers(player, note)
			local now, more = {}, 0;
			for _, list in ipairs({ "GetUnits", "GetCities" }) do
				pcall(function()
					for _, thing in player[list](player):Members() do
						local ok, id = pcall(thing.GetID, thing);
						if ok then
							now[list .. id] = true;
							if not roster[list .. id] then more = more + 1; end
						end
					end
				end);
			end
			if note then roster = now; end
			return more;
		end
		-- Only a Trader that can leave needs the route offers of this very moment.
		-- Without one they only help to decide what to build, and those of a look up to two
		-- turns old (`survey`) serve as well: in 14 recorded games not one of 5,337 answers
		-- changed. A city of ours more or less asks again. Every one of the `active` routes
		-- has its Trader on the map: one more stands idle.
		function CivvisSolo.offers(player, turn, cities, active)
			local kept = CivvisSolo.survey;
			local age = kept and turn and turn - kept.turn;
			if not age or age < 0 or age > 2 or kept.cities ~= cities then return; end
			local traders = 0;
			local ok = pcall(function()
				for _, unit in player:GetUnits():Members() do
					local row = GameInfo.Units[unit:GetType()];
					if row.MakeTradeRoute == true or row.MakeTradeRoute == 1 then traders = traders + 1; end
				end
			end);
			if ok and traders <= active then return kept.survey; end
		end
		-- ★★ NINE RIVALS READ THE SAME GROUND. Each of them asked Civ VI some fifteen
		-- things about every plot it has explored, on every board: about 7,000 plots at
		-- turn 88 of a Large game. All but its own sight is the same for everybody. So
		-- the first rival to come by a plot in a round reads it for all of them. A rival
		-- with that plot in the fog, then as now, asks for its sight alone, and goes on
		-- when nobody has seen a change since its own last board.
		--
		-- What a rival sees, what it owns and what counts down in the fog is read in
		-- full as before. What changes in the fog later in the round reaches it in the
		-- next one: a person would not know of it at all.
		--
		-- `stamp` is the round a plot was last read in, `ver` goes up when what was
		-- read differs from `sig`. Single Player only: a round there is one game turn.
		-- Every agent copy starts it afresh as it loads, before anybody's first turn.
		-- `settled` is what each seat holds: the version of every foggy plot it has sent. A
		-- new ground counts its versions from the start again.
		local settled = {};
		-- For one sweep of the map by `pid`, or nil: `sent(key, x, y)`, whether this seat
		-- holds a plot in the fog as it is, and `note(key, lay, plot)` for one it read and
		-- sends. A `full` sweep sends everything. `field` and `flag` spell out what was read.
		function CivvisSolo.sharedGround(width, height, pid, full, field, flag)
			if CivvisControlConfig.SharedGround == false or type(ExposedMembers) ~= "table" then return nil; end
			local ok, round = pcall(function() return CivvisSolo.shipped.Game.GetCurrentGameTurn(); end);
			if not ok or type(round) ~= "number" then return nil; end
			local ground = ExposedMembers.CivvisSoloGround;
			-- An earlier turn is an earlier save.
			if type(ground) ~= "table" or ground.width ~= width or ground.height ~= height or round < ground.round then
				ground = { width = width, height = height, round = round, stamp = {}, ver = {}, sig = {} };
				ExposedMembers.CivvisSoloGround = ground;
			end
			ground.round = round;
			local own = settled[pid];
			if own == nil or own.ground ~= ground then own = { ground = ground }; settled[pid] = own; end
			local seen, sight = pcall(function() return PlayersVisibility[pid]; end);
			local ver, stamp, sig = ground.ver, ground.stamp, ground.sig;
			-- A failed read says no.
			local function foggy(x, y) return seen and sight:IsVisible(x, y) == false; end
			local function sent(key, x, y)
				local held = own[key];
				if not held then return false; end
				if not full and held == ver[key] and stamp[key] == round then
					local asked, hidden = pcall(foggy, x, y);
					if asked and hidden then return true; end
				end
				own[key] = nil;
				return false;
			end
			-- What everybody reads alike on a plot, in sight or not, added to `lay`. A
			-- district's damage and its parent are each seat's own last sighting. The seat
			-- holds the version it read unless it has to read the plot again next time.
			local function note(key, lay, plot)
				if plot.improvement ~= -1 or plot.district ~= -1 or plot.wonder ~= -1
					or plot.route ~= -1 or plot.routePillaged or plot.park then
					lay = lay .. field[plot.improvement] .. field[plot.route] .. field[plot.district] .. field[plot.wonder]
						.. ":" .. (flag[plot.complete] or "?") .. (plot.routePillaged and "1" or "0")
						.. (plot.park and "1" or "0") .. (plot.improvement ~= -1 and plot.pillaged and "1" or "0");
				end
				if sig[key] ~= lay then sig[key], ver[key] = lay, (ver[key] or 0) + 1; end
				stamp[key] = round;
				own[key] = not plot.visible and plot.owner ~= pid and not plot.fallout and ver[key] or nil;
			end
			return sent, note;
		end
		if type(ExposedMembers) == "table" then ExposedMembers.CivvisSoloGround = nil; end
	end
	-- ★ THE FIRST LOOK OF ITS NEXT TURN, WHILE THE PERSON STILL PLAYS. The engine side
	-- and why: `foresight` in CivvisSoloEmbedded.lua. This is what the seat itself does
	-- for it: it reads its coming board a few milliseconds a draw (`look`), and when its
	-- turn opens it says whether the plan made on that board still stands (`foresaw`).
	--
	-- What broke a plan in 1,200 simulated tables of six, where seats that planned ahead
	-- won and scored as often as the others: a war begun or ended, a unit or a city of
	-- its own gone, moved or badly hurt, an enemy near them that came, left, moved or was
	-- hurt. What was finished, learned, met or offered in between breaks nothing. The
	-- early board still shows it under way, so the plan leaves it alone, and `news` has
	-- the seat look again once the orders are out. In a late turn not all of it is worth
	-- another look (`patient`), and of the enemies only the person's break a plan then, by a move: on
	-- 1,440 simulated maps seats whose plans no enemy near them broke won 1.9 +/- 1.0 points
	-- more often and scored 0.2 +/- 0.5% more. In late rounds with nine rivals one or two such
	-- plans were made again while the person waited, and as many while others moved.
	do
		local NEAR, HURT, REACH = 4, 10, 8;
		local reading, plan, checking = nil, nil, nil;
		-- `pause`, if given, can end the draw before each of them. None of the game's own
		-- lists and units is kept over that: a unit can be gone by the next draw.
		local function each(player, list, visit, pause)
			local held = player[list](player);
			if held == nil then return; end
			if not pause then
				for _, thing in held:Members() do visit(thing); end
				return;
			end
			local ids = {};
			for _, thing in held:Members() do ids[#ids + 1] = thing:GetID(); end
			held = nil;
			for _, id in ipairs(ids) do
				pause();
				local thing = player[list](player):FindID(id);
				if thing ~= nil then visit(thing); end
			end
		end
		-- Ends the draw once `read.limit` seconds are used, or after 32 things without a clock.
		local function paced(read)
			return function()
				local now = CivvisK.wallSeconds();
				if now and read.slice then
					if now - read.slice < read.limit then return; end
				else
					read.things = (read.things or 0) + 1;
					if read.things % 32 ~= 0 then return; end
				end
				coroutine.yield();
			end
		end
		-- What a plan rests on, as this seat sees it. An error here means no plan.
		local function ground(player, pid, pause)
			local g = { own = {}, cities = {}, wars = {}, foes = {}, crises = {} };
			each(player, "GetUnits", function(unit)
				local row = GameInfo.Units[unit:GetUnitType()];
				local kind = row and row.UnitType or "?";
				-- A Trader walks its route by itself, and a Spy its mission.
				local errand = kind == "UNIT_SPY" or (row and (row.MakeTradeRoute == true or row.MakeTradeRoute == 1));
				g.own[unit:GetID()] = { kind = kind, x = unit:GetX(), y = unit:GetY(), hurt = unit:GetDamage(), errand = errand };
			end, pause);
			each(player, "GetCities", function(city)
				local x, y = city:GetX(), city:GetY();
				local center = CityManager.GetDistrictAt(Map.GetPlot(x, y));
				local hurt = center and (center:GetDamage(DefenseTypes.DISTRICT_GARRISON) or 0)
					+ (center:GetDamage(DefenseTypes.DISTRICT_OUTER) or 0) or 0;
				g.cities[city:GetID()] = { x = x, y = y, hurt = hurt };
			end, pause);
			for id = 0, 63 do
				local other = id ~= pid and Players[id];
				if other and other:IsAlive() and (other:IsBarbarian() or player:GetDiplomacy():IsAtWarWith(id)) then
					g.wars[id] = true;
					each(other, "GetUnits", function(unit)
						local seen, x, y = CivvisUnitVisible(pid, unit);
						if seen then g.foes[id .. ":" .. unit:GetID()] = { x = x, y = y, hurt = unit:GetDamage() }; end
					end, pause);
				end
			end
			-- A special session of the World Congress starts one between two turns.
			pcall(function()
				for _, crisis in ipairs(CivvisSolo.shipped.Game.GetEmergencyManager():GetEmergencyInfoTable(pid) or {}) do
					if crisis.HasBegun ~= false and (tonumber(crisis.TurnsLeft) or 0) >= 0 then
						g.crises[tostring(crisis.EmergencyType) .. ":" .. tostring(crisis.TargetID)] = true;
					end
				end
			end);
			return g;
		end
		-- Whether one of `foes` is within `far` tiles of a unit or a city of this seat.
		local function close(g, foes, far)
			for _, list in ipairs({ g.own, g.cities }) do
				for _, mine in pairs(list) do
					for _, foe in pairs(foes) do
						if Map.GetPlotDistance(mine.x, mine.y, foe.x, foe.y) <= far then return true; end
					end
				end
			end
			return false;
		end
		-- From this turn on a later look has to be worth its time: a board to read and a plan
		-- to wait for. In a real game with nine rivals (2026-12-30) nine late turns of ten had
		-- one, for a tenth of the orders. Simulated on 720 maps, seats that looked again only
		-- where no technology, civic or build was under way won 0.7 +/- 1.4 points more often
		-- and scored 0.1 +/- 0.7% more than with the looks they had before. Turns and not eras:
		-- a unit walks as far in one at every speed.
		local function patient(turn) return turn >= (CivvisFrames.GROUND_LOOKS_TO or math.huge); end
		CivvisSolo.patient = patient;
		-- Why a plan made on `was` for `turn` does not stand on `now`, or nil.
		local function broken(was, now, turn)
			for id in pairs(was.wars) do if not now.wars[id] then return "peace"; end end
			for id in pairs(now.wars) do if not was.wars[id] then return "war"; end end
			for id in pairs(now.crises) do if not was.crises[id] then return "emergency"; end end
			for id, unit in pairs(was.own) do
				local is = now.own[id];
				if not unit.errand then
					if not is or is.kind ~= unit.kind or is.x ~= unit.x or is.y ~= unit.y then return "units"; end
					if is.hurt > unit.hurt + HURT then return "hurt"; end
				end
			end
			for id, city in pairs(was.cities) do
				if not now.cities[id] or now.cities[id].hurt > city.hurt + HURT then return "cities"; end
			end
			for id in pairs(now.cities) do if not was.cities[id] then return "cities"; end end
			local moved = {};
			-- The person has played when a rival's turn opens: a unit of theirs that was hurt
			-- since then was hurt by another rival, and that is no move of theirs.
			local late = patient(turn);
			local person = late and "^" .. tostring(CivvisSolo.person()) .. ":" or "";
			local function compare(one, other)
				for id, foe in pairs(one) do
					local is = other[id];
					if (not is or is.x ~= foe.x or is.y ~= foe.y or (not late and is.hurt ~= foe.hurt)) and string.find(id, person) then
						moved[#moved + 1] = foe;
					end
				end
			end
			compare(was.foes, now.foes);
			compare(now.foes, was.foes);
			return close(now, moved, NEAR) and "enemies" or nil;
		end
		-- The plots that an enemy has left since `was`. An attack on one would be a walk.
		local function left(was, now)
			local at, stands = {}, {};
			for _, foe in pairs(now.foes) do stands[foe.x .. "," .. foe.y] = true; end
			for _, foe in pairs(was.foes) do
				local plot = foe.x .. "," .. foe.y;
				if not stands[plot] then at[plot] = true; end
			end
			return at;
		end
		-- What waits for a word of this seat. Each on its own: a rule set can lack any.
		local ASKED = {
			research = function(player) return player:GetTechs():GetResearchingTech(); end,
			civic = function(player) return player:GetCulture():GetProgressingCivic(); end,
			production = function(player)
				local at = {};
				each(player, "GetCities", function(city)
					at[#at + 1] = city:GetID() .. "=" .. tostring(city:GetBuildQueue():GetCurrentProductionTypeHash());
				end);
				table.sort(at);
				return table.concat(at, ",");
			end,
			units = function(player)
				local at = {};
				each(player, "GetUnits", function(unit) at[#at + 1] = unit:GetID(); end);
				table.sort(at);
				return table.concat(at, ",");
			end,
			envoys = function(player) return player:GetInfluence():GetTokensToGive(); end,
			titles = function(player) return player:GetGovernors():GetGovernorPoints(); end,
			beliefs = function(player) return player:GetReligion():GetNumBeliefsEarned(); end,
			pantheon = function(player) return player:GetReligion():CanCreatePantheon(); end,
			era = function() return Game.GetEras():GetCurrentEra(); end,
			dedication = function(_, pid) return Game.GetEras():GetPlayerNumAllowedCommemorations(pid); end,
			people = function(_, pid)
				local people, at = Game.GetGreatPeople(), {};
				for _, entry in ipairs(people:GetTimeline()) do
					if entry.Claimant == nil and people:CanRecruitPerson(pid, entry.Individual) then at[#at + 1] = entry.Individual; end
				end
				table.sort(at);
				return table.concat(at, ",");
			end,
			met = function(player, pid)
				local diplomacy, n = player:GetDiplomacy(), 0;
				for id = 0, 63 do
					if id ~= pid and Players[id] and Players[id]:IsAlive() and diplomacy:HasMet(id) then n = n + 1; end
				end
				return n;
			end,
			offers = function(_, pid)
				local at, person = {}, CivvisSolo.person();
				if CivvisSolo.shipped.DealManager.HasPendingDeal(person, pid) == true then at[1] = "person"; end
				for key, offer in pairs(ExposedMembers.CivvisSoloMail or {}) do
					if string.match(key, ":(%d+)$") == tostring(pid) then at[#at + 1] = key .. "@" .. tostring(offer.turn); end
				end
				table.sort(at);
				return table.concat(at, ",");
			end,
		};
		local function asked(player, pid)
			local at = {};
			for key, read in pairs(ASKED) do
				local ok, value = pcall(read, player, pid);
				at[key] = ok and tostring(value) or "?";
			end
			return at;
		end
		-- Whether the civic or the technology under way is done when the turn opens. The game
		-- keeps what the last one left over and adds it a turn later. No script can read how
		-- much that is, but the game's own count of turns knows it (CivicsTree.lua:1278,
		-- TechTree.lua:1106): right for all 35 that were finished on turns 146 to 149 of a
		-- game with nine rivals, where progress and yield alone missed 11. `reckoned` is that
		-- sum, for a game that gives no count.
		local function due(tree, reckoned)
			local ok, left = pcall(function() return tree:GetTurnsLeft(); end);
			if ok and type(left) == "number" and left >= 0 then return left <= 1; end
			return reckoned;
		end
		-- What each city is building with a turn or less to go, and as `research` the
		-- technology that is done by then. The planner takes all of it for
		-- finished and chooses what comes next (`foresee` in session/ahead.rs). Below 0 the
		-- game sees no end to a build (CityPanel.lua:388), and neither does the planner.
		--
		-- `civic`: whether the civic is done by then. The plan does not take it
		-- for finished: seats that did, and chose its policy cards, scored 1.5 +/- 0.6% less on
		-- 1,351 simulated maps. In a late turn the planner says beside the plan what would
		-- come next (`what_comes_next` in session/ahead.rs, `premature`).
		local function finishing(player)
			local at = {};
			each(player, "GetCities", function(city)
				local queue = city:GetBuildQueue();
				local builds, left = queue:GetCurrentProductionTypeHash(), queue:GetTurnsLeft();
				if builds ~= 0 and type(left) == "number" and left >= 0 and left <= 1 then at[city:GetID()] = builds; end
			end);
			pcall(function()
				local techs = player:GetTechs();
				local studied = techs:GetResearchingTech();
				if studied >= 0 and due(techs, techs:GetResearchCost(studied) - techs:GetResearchProgress(studied) <= techs:GetScienceYield()) then
					at.research = studied;
				end
			end);
			pcall(function()
				local culture = player:GetCulture();
				local studied = culture:GetProgressingCivic();
				at.civic = studied >= 0
					and due(culture, culture:GetCultureCost(studied) - culture:GetCulturalProgress(studied) <= culture:GetCultureYield());
			end);
			return at;
		end
		-- What was new when the turn opened and cannot do without another look then. A
		-- Governor title: unspent, it ends the turn by the switch (CivvisSoloMark.lua,
		-- `governed`), which costs more than the look. An offer of the person's: they wait for
		-- a word. Another rival's stands for three turns (`mail`), and the plan for the next
		-- one answers it. With nine rivals half of the late looks came of those alone.
		-- Beliefs and the like come a few times in a game. A city without a build that nobody
		-- foresaw stands idle. All else has its orders a turn later, and a plan that leaves
		-- the seat without a technology or a civic asks for itself (`leftOpen`). So does a
		-- civic that was finished: the game lets the seat change its cards on that turn.
		local NOW = { titles = true, beliefs = true, pantheon = true, dedication = true };
		local function waits(player, early, key, value)
			if key == "offers" then
				return not string.find(value, "person", 1, true) or string.find(early.asked.offers, "person", 1, true) ~= nil;
			end
			if key ~= "production" then return not NOW[key]; end
			local idle = false;
			each(player, "GetCities", function(city)
				if city:GetBuildQueue():GetCurrentProductionTypeHash() == 0 and not early.finishing[city:GetID()] then idle = true; end
			end);
			return not idle;
		end
		-- An order planned before the turn for a city, or for a next technology, on the
		-- word that what is under way there would be done by now. It is not. Or a blow at an
		-- enemy who has left, where no city or district stands either.
		--
		-- `then_research`, `then_civic` and the like come beside the plan, for the case that
		-- the technology or the civic is done by now. They become plain orders if it is.
		-- A Governor title spent that way needs no look of its own.
		--
		-- Or for a Hero whom the agent leads this turn, or a soldier it has just sent at a
		-- clan's camp: the board shows either with no moves left, but the plan was made
		-- before that, on a full turn's moves.
		function CivvisSolo.premature(row)
			if row.kind == "unit" then
				local unit, clans = tonumber(row.subject), CivvisK.clans;
				if unit and (CivvisK.heroes.led[unit] or clans.cleared[unit] and clans.turn == Game.GetCurrentGameTurn()) then
					return true;
				end
			end
			local waiting = CivvisSolo.unfinished;
			if waiting == nil then return false; end
			local kind = string.match(row.kind, "^then_(.+)$");
			if kind then
				local player = Players[CivvisSolo.seat];
				local ok, current = pcall(ASKED[kind == "research" and kind or "civic"], player);
				if not ok or type(current) ~= "number" or current >= 0 then return true; end
				row.kind = kind;
				if string.find(kind, "^governor") and type(CivvisFrames.titles) == "number" then
					CivvisFrames.titles = CivvisFrames.titles + 1;
					if CivvisFrames.news == "titles" and not CivvisSolo.wide and CivvisFrames.titles >= ASKED.titles(player) then
						CivvisFrames.news = nil;
					end
				end
				return false;
			end
			if row.kind == "unit" then
				if row.verb ~= "ATTACK" and row.verb ~= "CAPTURE" then return false; end
				local x, y = tonumber(row.x), tonumber(row.y);
				return x ~= nil and y ~= nil and CivvisSolo.vacated[x .. "," .. y] == true
					and CityManager.GetDistrictAt(Map.GetPlot(x, y)) == nil;
			end
			return row.kind == "produce" and waiting[tonumber(row.subject)]
				or row.kind == "research" and waiting.research or false;
		end
		-- What the orders of a plan made ahead leave open: `research` or `civic` where none is
		-- under way and none of them begins one, and in an early turn an order that the game
		-- refused. (A city without a build has a look of its own, `CivvisFrames.repairProduction`.)
		-- `by`: the refusals of each kind.
		function CivvisSolo.leftOpen(player, rows, refused, turn, by)
			if refused > 0 and not patient(turn) then return "refused"; end
			for _, key in ipairs({ "research", "civic" }) do
				local ok, current = pcall(ASKED[key], player);
				local begun = not ok or type(current) ~= "number" or current >= 0;
				for _, row in ipairs(rows) do begun = begun or row.kind == key and not (by and by[key]); end
				if not begun then return key; end
			end
		end
		-- Whether a city of this seat's has no build, as one that it just took. What cannot
		-- be read here is no reason to do less, below as well.
		local function idles(player)
			local ok, idle = pcall(function()
				local idle = false;
				each(player, "GetCities", function(city)
					idle = idle or city:GetBuildQueue():GetCurrentProductionTypeHash() == 0;
				end);
				return idle;
			end);
			return not ok or idle;
		end
		-- Whether something of this seat's stands open: that, or no technology or civic
		-- under way.
		function CivvisSolo.standsOpen(player)
			local ok, open = pcall(function()
				return player:GetTechs():GetResearchingTech() < 0 or player:GetCulture():GetProgressingCivic() < 0;
			end);
			return not ok or open or idles(player);
		end
		-- Whether the late look that is due for `reason` has only this to settle: the next
		-- technology or civic, the cards that a civic lets a seat change, a Governor title.
		-- The planner then leaves all else as it is (`decision/learned.rs`), in a fraction of
		-- the time. Asked once for each look.
		local LEARNED = { research = true, civic = true, titles = true };
		function CivvisSolo.onlyLearned(player, turn, reason)
			local wide = CivvisSolo.wide;
			CivvisSolo.wide = nil;
			return patient(turn) and not wide and (reason == "news" or reason == "strike" or reason == "title")
				and not idles(player);
		end
		-- A plan made ahead often spends the Governor title of the civic that is done as the
		-- turn opens. In a late turn such a title is no news: in six games with nine rivals
		-- 7 of 7 looks at one gave no order, 0.8 s each on a quick Mac. What else is new, a
		-- civic still to choose and a title still to spend keep their look.
		function CivvisSolo.titlesSpent(player, turn)
			if CivvisFrames.news ~= "titles" and not CivvisFrames.titled or not patient(turn) then return; end
			local ok, left = pcall(function()
				local governors = player:GetGovernors();
				return governors:GetGovernorPoints() - CivvisK.titlesSpent(turn, governors:GetGovernorPointsSpent());
			end);
			if not ok or left > 0 then return; end
			CivvisFrames.titled = nil;
			if CivvisFrames.news == "titles" and not CivvisSolo.wide and not CivvisSolo.standsOpen(player) then
				CivvisFrames.news = nil;
			end
		end
		local function news(key)
			CivvisSolo.news = key;
			if not LEARNED[key] then CivvisSolo.wide = true; end
		end
		-- After an attack in a late turn: nil asks for the look that every attack has had,
		-- "wait" is for one that has not landed yet, "over" needs none.
		function CivvisSolo.afterStrike(player, pid, turn)
			if not patient(turn) then return nil; end
			if not CivvisFrames.strikesSettled(turn)
					or (CivvisFrames.pendingSpend and not CivvisFrames.spendingSettled(pid)) then return "wait"; end
			return not CivvisSolo.standsOpen(player) and "over" or nil;
		end
		-- A rival's first turns are short, and a plan made half a round early cost rivals half
		-- a turn on the way to their second city, which they did not make up.
		--
		-- So a young rival keeps such a plan only where nothing at all is new when its turn
		-- opens (`fresh`), and has none made where something is sure to be (`expects`). In 20
		-- recorded seats (532 turns, 2027-01-01) a third of these turns are so quiet, and half
		-- of those up to turn 20. Of the plans for them 170 of 180 gave the same orders as the
		-- rival's own turn did. Of those for the other turns 80 of 352 did.
		local function young(player, turn)
			local cities = 0;
			each(player, "GetCities", function() cities = cities + 1; end);
			return cities < 4 and turn < 1.2 * CivvisK.speedMultiplier();
		end
		-- Whether a build, a civic or a citizen is due when the turn opens. A technology is
		-- not among them: the planner takes it for finished and chooses the next.
		local function expects(player, coming)
			for what in pairs(coming) do
				if type(what) == "number" or (what == "civic" and coming.civic) then return true; end
			end
			local grows = false;
			each(player, "GetCities", function(city)
				local ok, left = pcall(function() return city:GetGrowth():GetTurnsUntilGrowth(); end);
				if ok and type(left) == "number" and left >= 0 and left <= 1 then grows = true; end
			end);
			return grows;
		end
		-- The citizens of each city and the boosts of this seat: what can be new to a young
		-- rival beside what `broken` and `ASKED` see.
		local function tally(player)
			local at = {};
			each(player, "GetCities", function(city) at[#at + 1] = city:GetID() .. "=" .. tostring(city:GetPopulation()); end);
			table.sort(at);
			for list, tree in pairs({ Technologies = player:GetTechs(), Civics = player:GetCulture() }) do
				local boosts = 0;
				pcall(function()
					for row in GameInfo[list]() do
						if tree:HasBoostBeenTriggered(row.Index) then boosts = boosts + 1; end
					end
				end);
				at[#at + 1] = list .. "=" .. boosts;
			end
			table.sort(at);
			return table.concat(at, ",");
		end
		-- Whether anything is new to a young rival since `early`, but for a technology that
		-- the plan took for finished and that is.
		local function fresh(player, pid, early)
			if tally(player) ~= early.tally then return true; end
			local due = early.finishing.research;
			for key, value in pairs(asked(player, pid)) do
				local same = early.asked[key] == value;
				if key == "research" and due ~= nil then same = value ~= tostring(due); end
				if not same then return true; end
			end
			return false;
		end
		-- ★ A REHEARSAL. What an engine learns once, the rules and the map, makes its first
		-- answer take five times as long as the next: 2.7 s against 0.6 for the whole first
		-- turn on an efficiency core of this Mac, with everybody waiting for one rival after
		-- another (four recorded games, 2027-01-01). So an engine that has answered nothing
		-- yet plans a young rival's turn while the person plays, and that of any rival in a
		-- game's first turns. That plan is always taken back: the rival answers on its true
		-- board, to the byte as it would have, and only sooner. From the second turn on it
		-- would save nothing.
		--
		-- Two answers: whether this is such an engine, and whether any plan of its is one.
		local function unasked()
			local channel = CivvisSolo.channel;
			if channel == nil or channel.unasked == nil then return false, false; end
			return channel.unasked();
		end
		-- One more stretch of the early read, of `limit` seconds. Its thread is its own:
		-- the agent's other parts never see a read of theirs in it.
		local function stretch(read)
			local outer = CivvisTiles.reading;
			CivvisTiles.reading, CivvisSolo.looking, CivvisSolo.coming = read, true, read.open.turn;
			read.slice = CivvisK.wallSeconds();
			local ok, why = coroutine.resume(read.thread);
			CivvisTiles.reading, CivvisSolo.looking, CivvisSolo.coming = outer, nil, nil;
			if not ok then CivvisK.noteError(why, "look ahead"); end
			return ok and coroutine.status(read.thread) == "suspended";
		end
		-- A city's food focus on its way back (`CivvisTiles.settledOrders`).
		function CivvisSolo.lettingGo()
			for _, phase in pairs(CivvisCitizenGrowth.managed) do
				if phase == "releasing" or phase == "recovering" then return true; end
			end
			return false;
		end
		-- Called by the scheduler: true for more to come, "done" when the board is with
		-- the engine, false when there is none this turn. `round` is the game's turn that
		-- it is for: the next one while the city-states play. Not if the World Congress
		-- meets in between: what it passes, no plan made before would know. And not with an
		-- enemy or barbarians in reach, who move first: in simulated late turns half of
		-- such plans were broken, of the others one in seven, as in the person's turn.
		-- `playing`: the person is. Only then is a rehearsal begun, or a young rival's plan.
		-- Beside the few orders of another young rival it would not be done, and would have to
		-- be finished first.
		local function meets()
			local ok, left = pcall(function() return Game.GetWorldCongress():GetMeetingStatus().TurnsLeft; end);
			return ok and type(left) == "number" and left <= 1;
		end
		function CivvisSolo.look(limit, round, playing)
			if reading == nil then
				local pid = CivvisSolo.seat;
				local now = CivvisSolo.shipped.Game.GetCurrentGameTurn();
				round = round or now;
				local player, turn = Players[pid], CivvisSolo.counted(round);
				plan = nil;
				-- An answer of the game's to an earlier order is still on its way.
				if CivvisFrames == nil or CivvisTiles.publish == nil or not CivvisTiles.settledOrders()
						or (round > now and meets()) then return false; end
				local cold, rehearsal = unasked();
				local small = young(player, turn);
				rehearsal = rehearsal or (cold and small);
				if (rehearsal or small) and not playing then return false; end
				local read = { open = { seat = pid, turn = round }, turn = turn, ahead = true };
				read.pause = function()
					local now = CivvisK.wallSeconds();
					if not now or not read.slice or now - read.slice >= read.limit then coroutine.yield(); end
				end;
				read.thread = coroutine.create(function()
					CivvisK.arrive();
					read.pause();
					local early = { turn = turn, ground = ground(player, pid, paced(read)), rehearsal = rehearsal };
					if round > now and close(early.ground, early.ground.foes, REACH) then return; end
					early.asked, early.finishing = asked(player, pid), finishing(player);
					if small and not rehearsal then
						if expects(player, early.finishing) then return; end
						early.tally = tally(player);
					end
					read.research = early.finishing.research ~= nil;
					if patient(turn) then read.civic = early.finishing.civic; end
					read.pause();
					CivvisTiles.publish(player, pid, turn, read);
					if not read.late then plan = early; end
				end);
				reading = read;
			end
			reading.limit = limit;
			if stretch(reading) then return true; end
			reading = nil;
			return plan ~= nil and "done";
		end
		-- Whether the plan for the coming turn is broken already. Called by the scheduler
		-- while another rival's orders are carried out (`renew`), and with a `limit` of so
		-- many seconds a draw while the person plays (`recheck`): "more" until it is known.
		-- What changes in between is seen by the next check, or by `foresaw`.
		function CivvisSolo.stale(limit)
			local early, pid = plan, CivvisSolo.seat;
			if early == nil or early.rehearsal or reading ~= nil then checking = nil; return false; end
			if not limit or not checking or checking.plan ~= early then
				local read = { plan = early };
				read.thread = coroutine.create(function()
					return broken(early.ground, ground(Players[pid], pid, limit and paced(read)), early.turn);
				end);
				checking = read;
			end
			local read = checking;
			read.limit, read.slice = limit, limit and CivvisK.wallSeconds();
			CivvisSolo.looking = true;
			local ok, why = coroutine.resume(read.thread);
			CivvisSolo.looking = nil;
			if ok and coroutine.status(read.thread) == "suspended" then return "more"; end
			checking = nil;
			if not ok then CivvisK.noteError(why, "look at a plan"); end
			return ok and why ~= nil;
		end
		-- This seat's turn has opened (`beginTurn`, in the thread that reads its board).
		-- True when a plan made ahead stands and is this turn's first answer.
		function CivvisSolo.foresaw(player, pid, turn)
			CivvisSolo.news, CivvisSolo.wide, CivvisSolo.unfinished, CivvisSolo.vacated = nil, nil, {}, {};
			local channel = CivvisSolo.channel;
			if reading ~= nil then
				-- Half of the ground is noted as sent. Send the other half too; the rest
				-- of that board is not worth finishing.
				local read = reading;
				reading, plan, read.late = nil, nil, true;
				read.limit = 0.016;
				while not read.mapped and stretch(read) do coroutine.yield(); end
			end
			local ahead = channel and channel.foreseen and channel.foreseen(turn);
			if ahead == nil then return false; end
			local early, why = plan, "old";
			plan = nil;
			if early ~= nil and early.rehearsal then
				why = "rehearsal";
			elseif ahead and early ~= nil and early.turn == turn then
				local ok, reason = pcall(function()
					local now = ground(player, pid);
					CivvisSolo.vacated = left(early.ground, now);
					return broken(early.ground, now, turn) or (early.tally ~= nil and fresh(player, pid, early) and "new" or nil);
				end);
				why = reason;
				if not ok then why = "error"; CivvisK.noteError(reason, "look ahead"); end
			end
			channel.settle(turn, why == nil, why);
			if why == nil then
				local now = asked(player, pid);
				local calm = patient(turn);
				for key, value in pairs(now) do
					-- All that can be new to a young rival here is what its plan has foreseen.
					if early.tally == nil and early.asked[key] ~= value then
						local ok, later = pcall(waits, player, early, key, value);
						if not (calm and ok and later) then news(key); end
					end
				end
				-- A technology or a city still at it after all keeps on: no order from this plan
				-- (`premature`), and in a late turn that is all.
				local function unfinished(key)
					CivvisSolo.unfinished[key] = true;
					if not calm then news("unfinished"); end
				end
				if early.finishing.research ~= nil and now.research == tostring(early.finishing.research) then unfinished("research"); end
				pcall(each, player, "GetCities", function(city)
					local id = city:GetID();
					if early.finishing[id] and city:GetBuildQueue():GetCurrentProductionTypeHash() == early.finishing[id] then unfinished(id); end
				end);
				-- A surprise attack is told on the board of the turn itself.
				if next(ExposedMembers.CivvisSoloOpen.surprises or {}) then news("surprise"); end
				return true;
			end
			while channel.busy() do coroutine.yield(); end
			return false;
		end
	end
	-- "Opponent animations: fast" speeds Civ VI's clock up while one plays (CivvisSoloMark.lua,
	-- `hurry`). A wait here is in real seconds all the same.
	if CivvisClock ~= nil then
		local now = CivvisClock.now;
		function CivvisClock.now()
			local rate, ui = ExposedMembers.CivvisSoloRate, CivvisClock.raw();
			if rate == nil or ui == nil then return now(); end
			return ui / rate.scale + rate.offset;
		end
	end
	-- ★ WHAT CIV VI HAS DONE IS READ AS SOON AS IT SHOWS.
	--
	-- A unit's plot changes here when the game plays back its events, and none of 307 ends
	-- of a playback came inside a fight that the person was watching (turns 145 to 149,
	-- 2026-12-31). The next fifth peek came 0.04 to 0.1 s later: 1.6 to 2.5 s a round.
	--
	-- `allDone`: some walks never happen, as the one of a unit whose neighbour did not make
	-- room, and held their rival for 1.4 to 2 s. An idle core says nothing: of 83 units
	-- short of their plot at such a moment 67 still moved, for the game carries out one
	-- request a draw. So one more request goes out behind the others and does nothing.
	-- Once it has come up, and for ten peeks nothing moved, all is done. Without an answer
	-- the queue's own limits stand.
	do
		local shown, fighting, stirred, asked, count, round = false, false, 0, nil, 0, nil;
		local events = CivvisSolo.shipped.Events;
		local function hear(name, f)
			pcall(function() events[name].Add(function() if CivvisSolo.played then f(); end end); end);
		end
		local function stir() stirred = CivvisSolo.beats; end
		hear("UnitMoved", stir);
		hear("CombatVisBegin", function() fighting = true; stir(); end);
		hear("CombatVisEnd", function() fighting = false; stir(); end);
		hear("GameCoreEventPlaybackComplete", function() shown = true; stir(); end);
		-- True once for each time. Every peek of this seat's turn asks.
		function CivvisSolo.playedBack()
			local was, open = shown, ExposedMembers.CivvisSoloOpen;
			shown = false;
			-- A fight whose end never came is not this turn's.
			if round ~= open.turn then round, fighting, asked = open.turn, false, nil; end
			return was;
		end
		function CivvisSolo.allDone()
			local now, last = CivvisSolo.beats, math.max(CivvisQueue.orderBeat or 0, CivvisSolo.askedAt or 0);
			local open = ExposedMembers.CivvisSoloOpen;
			if fighting or now - last < 10 or now - stirred < 5
					or UI.IsGameCoreBusy() or UI.IsProcessingMessages() then return false; end
			if asked == nil or asked.beat <= last then
				count = count + 1;
				asked = { beat = now, id = count };
				UI.RequestPlayerOperation(CivvisSolo.seat, PlayerOperations.EXECUTE_SCRIPT,
					{ OnStart = "CivvisSoloDone", Turn = open.turn, Id = count });
				return false;
			end
			if open.done ~= asked.id then return false; end
			asked.back = asked.back or now;
			return now - asked.back >= 10 and now - stirred >= 10;
		end
	end
	-- ★ DRAMATIC AGES: A GOLDEN AGE PAYS THROUGH ITS CARDS ALONE. The mode takes the
	-- dedications away and offers golden cards for the Wildcard slots instead
	-- (Byzantium_Gaul_DramaticAges_MODE.xml). The planner has no word for them, so its
	-- deck filled every slot: three rivals held none in 25 turns of Golden Age
	-- (b20-modes, t61-t85).
	--
	-- So one Wildcard slot goes to a golden card while one is on offer. The board counts
	-- that slot out (`beside`), and the planner picks its best cards for the rest.
	-- Neither side then takes the other's card out again. Without the mode every deck
	-- goes out as the planner wrote it.
	do
		-- How often the card `wanted` was asked for and did not come. After two requests
		-- they are left alone until the next Golden Age: one card that the game refuses
		-- could hold up the whole deck it goes out with.
		local golden = { tries = 0 };
		CivvisSolo.golden = golden;
		-- Some pay nothing without one of these districts, and Sakdina only while a
		-- project runs. They may fill an empty slot (`fillPolicies`), but do not take
		-- the place of a working card.
		local needs = {
			POLICY_FREE_ENQUIRY = { "DISTRICT_CAMPUS", "DISTRICT_COMMERCIAL_HUB", "DISTRICT_HARBOR" },
			POLICY_HEARTBEAT_OF_STEAM = { "DISTRICT_CAMPUS" },
			POLICY_SKY_AND_STARS = { "DISTRICT_SPACEPORT", "DISTRICT_AERODROME" },
			POLICY_EXODUS_OF_THE_EVANGELISTS = { "DISTRICT_HOLY_SITE" },
			POLICY_SAKDINA = {},
		};
		local function pays(player, name)
			if needs[name] == nil then return true; end
			for _, district in player:GetDistricts():Members() do
				local kind = district:IsComplete() and GameInfo.Districts[district:GetType()].DistrictType;
				for _, base in ipairs(needs[name]) do
					if kind and (kind == base or CivvisK.replacesDistrict(kind, base)) then return true; end
				end
			end
			return false;
		end
		local function kindOf(name) return tostring(CivvisPolicy.slotType(name)); end
		-- The golden cards this seat holds, or else the one to take, whose name is then in
		-- `wanted`. And the host's slots by kind, and how each card is held: 0 for these
		-- golden ones, 1 in a slot of its own kind, 2 in a Wildcard slot.
		local function read(player, culture)
			golden.wanted = nil;
			local order = CivvisPolicy.goldenOrder();
			if order == nil then return {}; end
			local cards, room, held = {}, { SLOT_WILDCARD = 0 }, {};
			local function offered(card)
				local more = card and GameInfo.Policies_XP1[card.PolicyType];
				return more and (more.RequiresGoldenAge == true or more.RequiresGoldenAge == 1)
					and CivvisPolicy.isAvailable(culture, card.Hash) == true;
			end
			for i = 0, culture:GetNumPolicySlots() - 1 do
				local index = culture:GetSlotPolicy(i);
				local kind = kindOf(GameInfo.GovernmentSlots[culture:GetSlotType(i)].GovernmentSlotType);
				local card = index >= 0 and GameInfo.Policies[index];
				room[kind], held[index] = (room[kind] or 0) + 1, kind == "SLOT_WILDCARD" and 2 or 1;
				if offered(card) then cards[#cards + 1], held[index], golden.tries = card, 0, 0; end
			end
			if #cards > 0 or room.SLOT_WILDCARD == 0 then return cards, room, held; end
			local any = false;
			for _, name in ipairs(order) do
				local card = GameInfo.Policies[name];
				if offered(card) then
					any = true;
					if golden.tries < 2 and pays(player, name) then
						golden.wanted, held[card.Index] = name, 0;
						return { card }, room, held;
					end
				end
			end
			if not any then golden.tries = 0; end
			return {};
		end
		-- Whatever fails here, the planner's deck and board go on without it.
		local function safely(player, culture)
			local ok, cards, room, held = pcall(read, player, culture);
			if ok then return cards, room, held; end
			golden.wanted = nil;
			return {};
		end
		function golden.wants(player, culture)
			safely(player, culture);
			return golden.wanted;
		end
		-- The planner's deck with the golden card in it. That one is seated first, then the
		-- cards now in a slot of their own kind, those in a Wildcard slot, and the new ones.
		-- What is left over stands back: the seat does without it today. The planner sees
		-- what it holds and can trade it at the next free change. A deck that does not fit
		-- without the golden card either (it was for another government) goes on as it is,
		-- to be refused.
		function golden.deck(player, culture, desired, names)
			local cards, room, held = safely(player, culture);
			if #cards == 0 then return desired, names; end
			local deck, list, left = {}, {}, 0;
			for rank = 0, 3 do
				for _, card in ipairs(rank == 0 and cards or desired) do
					if (held[card.Index] or 3) == rank then
						local kind = kindOf(card.GovernmentSlotType);
						if (room[kind] or 0) == 0 then kind = "SLOT_WILDCARD"; end
						if room[kind] > 0 then
							room[kind] = room[kind] - 1;
							deck[#deck + 1], list[#list + 1] = card, card.PolicyType;
						else
							left = left + 1;
						end
					end
				end
			end
			if left > #cards then golden.wanted = nil; return desired, names; end
			table.sort(list);
			return deck, list;
		end
		-- The slots the planner has to fill.
		function golden.beside(player, culture, details)
			local cards, _, held = safely(player, culture);
			if #cards == 0 then return details; end
			local rest = {};
			for _, slot in ipairs(details) do
				if held[culture:GetSlotPolicy(slot.slot)] ~= 0 then rest[#rest + 1] = slot; end
			end
			return rest;
		end
	end
-- END only for the built-in engine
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
	-- A save can be loaded from inside a game. Should LuaEvents outlast that, one listener
	-- there holds this whole agent, and would hear the next game as well. So each is noted,
	-- and goes as the context does (solo.py).
	CivvisSolo.heard = {};
	LuaEvents = setmetatable({}, { __index = function(known, key)
		local event = CivvisSolo.shipped.LuaEvents[key];
		if event == nil then return; end
		known[key] = setmetatable({ Remove = event.Remove, Add = function(f)
			event.Add(f);
			CivvisSolo.heard[#CivvisSolo.heard + 1] = { event, f };
		end }, { __call = function(_, ...) return event(...); end });
		return known[key];
	end });
	function CivvisSolo.leave()
		for _, h in ipairs(CivvisSolo.heard) do pcall(h[1].Remove, h[2]); end
		CivvisSolo.heard = {};
	end
	-- What this seat dedicates a new era to unless its plan is ready in time
	-- (CivvisSoloEmbedded.lua, `ahead`). Civ VI then takes it (CivvisSolo.sql).
	if CivvisSolo.shipped.Events.GameEraChanged then
		CivvisSolo.shipped.Events.GameEraChanged.Add(function()
			local X, seat = ExposedMembers, CivvisSolo.seat;
			if type(X.CivvisSoloSeats) ~= "table" or X.CivvisSoloSeats[seat] ~= true then return; end
			pcall(function()
				X.CivvisSoloWishes = X.CivvisSoloWishes or {};
				X.CivvisSoloWishes[seat] = CivvisK.dedicationWish(seat);
			end);
		end);
	end
	CivvisSolo.shipped.Events.PlayerTurnActivated.Add(function(pid)
		if pid ~= CivvisSolo.seat or not CivvisSolo.reserved() then return; end
		if CivvisSolo.readNamedLane then
			local ok, lane = pcall(ExposedMembers.CivvisRivalsAppLane, pid);
			if ok and lane then CivvisControlConfig.VictoryLane = lane; end
			CivvisSolo.congress(ok and lane and GameConfiguration.GetValue("CIVVIS_LIVE_RULES"));
		end
		CivvisSolo.played = true;
		-- Once the person accepts an alliance, clear any prior refusal backoff so
		-- renewal after the alliance expires starts fresh.
		pcall(function()
			local allied = ExposedMembers.CivvisSoloAllied;
			if type(allied) == "table" and allied[CivvisSolo.seat] ~= nil
					and (tonumber(Players[CivvisSolo.seat]:GetDiplomacy():GetAllianceType(CivvisSolo.person())) or -1) >= 0 then
				allied[CivvisSolo.seat] = nil;
			end
		end);
		pcall(CivvisSolo.court);
		for _, f in ipairs(CivvisSolo.begin) do pcall(f); end
	end);
	CivvisSolo.shipped.Events.PlayerTurnDeactivated.Add(function(pid)
		-- The game reports every seat, including Firaxis rivals in a split game.
		if pid ~= CivvisSolo.seat or not CivvisSolo.played then return; end
		CivvisSolo.played, CivvisSolo.ending = false, true;
		for _, f in ipairs(CivvisSolo.done) do pcall(f); end
		for to in pairs(CivvisSolo.asking) do CivvisSolo.dropAsk(to); end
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
		if not CivvisSolo.open() then
			for to in pairs(CivvisSolo.asking) do CivvisSolo.dropAsk(to); end
			return;
		end
		CivvisSolo.answer();
		if CivvisFrames == nil then return; end
		CivvisSolo.beats = CivvisSolo.beats + 1;
		local shown = CivvisSolo.playedBack ~= nil and CivvisSolo.playedBack();
		CivvisSolo.between = nil;
		if CivvisQueue ~= nil then CivvisQueue.early = nil; end
		if CivvisSolo.beats % 5 ~= 0 then
			-- An early look at the queue (`carriedOut`) is between two ticks as well.
			local carried = CivvisQueue.carriedOut();
			-- The turn can open: its units have their moves back. At the end of a turn each
			-- unit's moves are used up (CivvisSolo.lua, `settle`), so the first tick of the
			-- next one finds them all short.
			local opens = CivvisControlConfig.SoloEmbedded == true and CivvisBoard.movesAreBack() == true;
			if not carried and not opens and not (shown and CivvisQueue.awaitsGame()) then return; end
			CivvisSolo.between = not carried or CivvisQueue.early or nil;
		end
		local fights = ExposedMembers.CivvisSoloFights;
		if type(fights) == "table" then
			ExposedMembers.CivvisSoloFights = nil;
			for _, fight in ipairs(fights) do pcall(CivvisSolo.fought, fight); end
		end
		CivvisFrames.wakeHeld = true;
	end);
	function CivvisSolo.fought(fight)
		local turn = CivvisSolo.counted(fight.turn);
		local first, struck = nil, nil;
		for ticket, shot in pairs(CivvisFrames.pendingStrikes or {}) do
			-- A late fight must not release this turn's shot. A field
			-- volley names one defender, a city blow one district.
			local group = shot.group;
			if shot.player == fight.player and shot.unit == fight.unit and shot.turn == turn
					and (not group or (group.owner == fight.victim and group.id == fight.target))
					and (shot.city_blow_at == nil or (shot.city_owner == fight.victim
						and shot.city_district ~= nil and shot.city_district == fight.district))
					and (first == nil or ticket < first) then
				first, struck = ticket, shot;
			end
		end
		if struck ~= nil then CivvisFrames.finishStrike(first); end
		-- District / city-center bombardments pass target = -1 (NO_UNIT) and defenderDistrict >= 0;
		-- settle only the firing ticket and never release other pending shots on that plot.
		if type(fight.target) ~= "number" or fight.target < 0
				or (type(fight.district) == "number" and fight.district >= 0)
				or (struck ~= nil and struck.city_blow_at ~= nil) then return; end
		-- Nobody else's shot at the plot of a killed unit is fired any more. Two Archers at
		-- one barbarian held their rival for 4 s (Windows, 2026-12-30, turn 109): the core
		-- knew it was dead, but here it still stood with 21 health. A melee unit has no
		-- shot of its own, so for its kill the plot is the one where the body still stands
		-- (or the coordinates captured in gameplay if UI already purged it).
		local body = UnitManager.GetUnit(fight.victim, fight.target);
		if body == nil or fight.killed == true then
			local at = struck
				or (fight.x ~= nil and fight.y ~= nil and { x = fight.x, y = fight.y })
				or (body ~= nil and { x = body:GetX(), y = body:GetY() });
			if at then CivvisFrames.releaseKilledTarget(turn, at.x, at.y); end
		end
	end
end
-- <<< CivvisSoloSeat
