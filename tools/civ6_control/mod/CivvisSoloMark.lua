-- The interface half of CivvisSolo.lua: only this side can write the slot table
-- and press End Turn, and it watches for a turn nobody closes.
local cfg = CivvisControlConfig or {};
local X = ExposedMembers;
local function clock()
	local ok, now = pcall(function() return Automation.GetTime(); end);
	return ok and tonumber(now) or 0;
end
-- In a game a person set up, the seats left to the mod's own AI: all of them while
-- the CIVVIS program is away, and those CIVVIS has no agent for while it is here.
-- (rivals/Observe.lua, `inTest`, reads it.)
local rest = nil;
local function standIn()
	if rest == nil then return; end
	if CivvisSoloLive() then X.CivvisAiFixOnly = rest; else X.CivvisAiFixOnly = nil; end
end
X.CivvisSoloMark = function(pid, human)
	standIn();
	if human and not CivvisSoloLive() then return; end
	PlayerConfigurations[pid]:SetSlotStatus(human and SlotStatus.SS_TAKEN or SlotStatus.SS_COMPUTER);
	Network.BroadcastPlayerInfo(pid);
end
X.CivvisSoloEndTurn = function()
	UI.RequestAction(ActionTypes.ACTION_ENDTURN, { REASON = "UserForced" });
end
-- Whether a deal or a talk with another player is open.
function CivvisSoloDeals(open)
	for _, other in ipairs(PlayerManager.GetAliveMajorIDs()) do
		if other ~= open.seat and DiplomacyManager.FindOpenSessionID(open.seat, other) ~= nil then return true; end
	end
	return false;
end
-- An open deal holds the end of a turn. The seat's agent finishes its own; one
-- it leaves behind is closed here. The person's is theirs (`talking`).
--
-- Never in the same breath as End Turn: the next rival's turn then began while the
-- session was still closing, and the game core stopped (solo-20261224T053607Z t13).
local function closeDeals(open)
	local closed = false;
	if (open.waits or 0) < 4 and CivvisSoloDeals(open) then
		-- Its own agent first: a deal takes a moment to be answered.
		open.waits = (open.waits or 0) + 1;
		return true;
	end
	for _, other in ipairs(PlayerManager.GetAliveMajorIDs()) do
		if other ~= open.seat and other ~= Game.GetLocalPlayer() then
			local session = DiplomacyManager.FindOpenSessionID(open.seat, other);
			if session ~= nil then DiplomacyManager.CloseSession(session); closed = true; end
		end
	end
	return closed;
end
-- A deal can also wait with no session to close ("Adding to pending" and nothing
-- after it). Closing the deal itself, both ways, set such a turn free at once
-- (single-dev1 t38).
local function withdraw(a, b)
	pcall(DealManager.SendWorkingDeal, DealProposalAction.CLOSED, a, b);
	pcall(DealManager.SendWorkingDeal, DealProposalAction.CLOSED, b, a);
end
local function withdrawAll(open)
	for _, other in ipairs(PlayerManager.GetAliveMajorIDs()) do
		if other ~= open.seat and other ~= Game.GetLocalPlayer() then withdraw(open.seat, other); end
	end
end

-- The person is in a leader's screen: that rival's session, or nil. Everybody
-- waits for them, as in any game of Civ VI. With nobody in the seat (a game between
-- the rivals only) it is closed after a while.
local talked = 0;
local function talking()
	local me = Game.GetLocalPlayer();
	for _, other in ipairs(PlayerManager.GetAliveMajorIDs()) do
		if other ~= me then
			local session = DiplomacyManager.FindOpenSessionID(other, me);
			if session ~= nil then return session, other; end
		end
	end
	return nil;
end
local function waitForPerson(dt)
	local session, other = talking();
	if session == nil then talked = 0; return false; end
	talked = talked + dt;
	if cfg.RequireHarness ~= true and talked > (tonumber(cfg.SoloTalkSeconds) or 5) then
		talked = 0;
		DiplomacyManager.CloseSession(session);
		withdraw(other, Game.GetLocalPlayer());
	end
	return true;
end

-- What a rival has to say to the person, said when its turn is played: a leader's
-- screen ends the turn of the computer player behind it (single-dev1 t45). One
-- offer a turn from all the rivals together, and each lets some turns pass before
-- its next, or five of them would be at the door every turn. A war or a
-- denouncement is no question and is never held back.
local offered, offers = nil, {};
local asked = nil;
local function speak(open)
	local list = X.CivvisSoloAsks ~= nil and X.CivvisSoloAsks[open.seat] or nil;
	if type(list) ~= "table" then return false; end
	while #list > 0 do
		local ask = table.remove(list, 1);
		local offer = ask.kind == "MAKE_DEAL" or ask.kind == "DECLARE_FRIEND";
		local last = offers[open.seat];
		if ask.turn == open.turn and not (offer and (offered == open.turn
				or (last ~= nil and open.turn - last < (tonumber(cfg.SoloOfferTurns) or 6)))) then
			if offer then offered = open.turn; offers[open.seat] = open.turn; end
			asked = { seat = open.seat, kind = ask.kind, wait = 0 };
			DiplomacyManager.RequestSession(open.seat, Game.GetLocalPlayer(), ask.kind);
			return true;
		end
	end
	return false;
end
-- The deal itself follows once its screen is up.
local function propose(dt)
	if asked == nil then return; end
	asked.wait = asked.wait + dt;
	if asked.wait < 0.3 then return; end
	local deal = asked;
	asked = nil;
	if deal.kind == "MAKE_DEAL" then
		pcall(DealManager.SendWorkingDeal, DealProposalAction.PROPOSED, deal.seat, Game.GetLocalPlayer());
	end
end

-- The game loads a mod's contexts hidden (InGame.lua:347), and a hidden context
-- gets no frames. This one draws nothing, so showing it costs nothing, and its
-- frames are the clock an open turn needs: the core publishes almost nothing
-- while it waits, and the agent acts on what is published.
local since, seat, peeked, pulsed, pressed = nil, nil, 0, 0, 0;
ContextPtr:SetUpdate(function(dt)
	propose(dt);
	local open = X.CivvisSoloOpen;
	if type(open) ~= "table" then since, seat = nil, nil; return; end
	-- The mark has done its work once the turn is open, and it comes off for the
	-- rest of the turn. A deal between two computer players is settled at once; one
	-- with a seat marked as a person's waits for an answer from an interface nobody
	-- sits at, and stops the game (solo-20261224T054306Z t17, 20261224T055026Z t23).
	if open.unmarked ~= true then
		open.unmarked = true;
		X.CivvisSoloMark(open.seat, false);
	end
	if open.close ~= nil and asked == nil and not waitForPerson(dt) then
		pressed = pressed + dt;
		if open.presses == nil or pressed >= 0.5 then
			pressed = 0;
			if open.marked ~= nil then
				-- Refused: the next seat's mark comes off, or a deal with it stays stuck.
				X.CivvisSoloMark(open.marked, false);
				open.marked = nil;
			end
			local ok, closed = pcall(closeDeals, open);
			if (ok and closed) then
				pressed = -0.5;
			elseif not speak(open) then
				if (open.presses or 0) >= 4 and open.presses % 4 == 0 then withdrawAll(open); end
				X.CivvisSoloPress();
			end
		end
	end
	peeked, pulsed = peeked + dt, pulsed + dt;
	if peeked >= 0.02 then
		peeked = 0;
		pcall(function() LuaEvents.CivvisControlPeek(); end);
	end
	if pulsed >= 0.5 then
		pulsed = 0;
		pcall(function() LuaEvents.CivvisControlPulse("TopPanel"); end);
	end
	-- A seat whose controller stopped (no engine, an error) must not hold the
	-- person's game: past the limit its turn is closed for it.
	if seat ~= open.seat then since, seat = clock(), open.seat; return; end
	if open.close == nil and clock() - since > (tonumber(cfg.SoloTurnSeconds) or 45) then
		X.CivvisSoloClose(open.seat, "timeout");
	end
end);
-- The person has ended their turn and the next player's has not begun: the last
-- moment the next seat can be marked (measured, solo-20261224T062024Z t37).
Events.LocalPlayerTurnEnd.Add(function()
	if X.CivvisSoloOpen ~= nil or X.CivvisSoloAfter == nil then return; end
	local nextSeat = X.CivvisSoloAfter(Game.GetLocalPlayer());
	if nextSeat ~= nil then X.CivvisSoloMark(nextSeat, true); end
end);

-- The computer players of a game a person set up, read from the game itself.
-- "Choose AI" (rivals/CivvisSetup.sql) says which of them CIVVIS plays, as it
-- does for the mod's own AI (rivals/Observe.lua, `civvisSeat`).
local function rivals()
	local me, order = Game.GetLocalPlayer(), {};
	for _, player in ipairs(PlayerManager.GetWasEverAliveMajors()) do
		local id = player:GetID();
		if id ~= me then
			order[#order + 1] = id;
			if PlayerConfigurations[id]:GetSlotStatus() == SlotStatus.SS_TAKEN then
				-- Cut off with its mark still on: nobody sits at this seat.
				X.CivvisSoloMark(id, false);
			end
		end
	end
	table.sort(order);
	local lineup = GameConfiguration.GetValue("CIVVIS_LINEUP");
	local found, list, others = {}, {}, ",";
	for i, id in ipairs(order) do
		if lineup ~= "firaxis" and (lineup ~= "split" or i % 2 == 1) and id <= (tonumber(cfg.SoloMaxSeat) or 11) then
			found[id] = true;
			list[#list + 1] = id;
		else
			others = others .. id .. ",";
		end
	end
	return found, list, others, lineup;
end
-- One line for the CIVVIS program: which seats it is to play in this game.
local function announce(list, lineup)
	pcall(function()
		Automation.Log(string.format('CIVVISJSON {"ctx":"solo","kind":"solo_game","run":"%s","turn":%d,"seats":[%s],'
			.. '"lineup":"%s","person":%d,"max_turns":%d}\n', tostring(cfg.RunTag), Game.GetCurrentGameTurn(),
			table.concat(list, ","), tostring(lineup or ""), Game.GetLocalPlayer(), Game.GetMaxGameTurns() or 0));
		Automation.Log("CIVVIS_SOLO .\n");
	end);
end
local shown = false;
local function show()
	ContextPtr:SetHide(false);
	if cfg.RequireHarness ~= true or shown then return; end
	shown = true;
	X.CivvisSoloSeats, X.CivvisAiFixOnly = {}, nil;
	if GameConfiguration.IsAnyMultiplayer() then return; end
	local found, list, others, lineup = rivals();
	-- The seats' agents load only beside the program (CivvisSoloAgent{seat}.lua). It
	-- was not there when this game loaded, so no seat has one: Civ VI and the mod's
	-- own AI play them all until the game is loaded again.
	if not CivvisSoloLive() then return; end
	X.CivvisSoloSeats, rest = found, others;
	standIn();
	announce(list, lineup);
end
Events.LoadGameViewStateDone.Add(show);
Events.LoadScreenClose.Add(show);
