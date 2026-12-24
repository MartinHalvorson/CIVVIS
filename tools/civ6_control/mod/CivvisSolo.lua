-- Hand each CIVVIS rival its turn in a Single Player game, and close it.
--
-- Measured in the game, 2026-12-23 (PR 9061): a computer player's turn opens and
-- shuts inside one step of the game core, and an interface request for one of
-- its units is only read after that, when it is refused. A seat marked "human"
-- in the slot table BEFORE its turn begins is a different matter: Firaxis' AI
-- leaves it alone and the turn stays open, and every request the shipped
-- interface can make works for it, attacks included. Marking it once its own
-- turn has begun is too late, and the mark needs the broadcast to stick.
--
-- The mark comes off again as soon as the turn is open: the turn stays open, the
-- orders still land, and deals settle at once as between computer players.
--
-- Closing it: the end-turn action belongs to the local player, so the seat is
-- the local player for the length of one call, with the person's seat put back
-- before the interface has drawn anything.
local cfg = CivvisControlConfig or {};
local seats = {};
for _, seat in ipairs(cfg.SoloSeats or {}) do seats[tonumber(seat)] = true; end
local X = ExposedMembers;
local function say(kind, text)
	pcall(function()
		Automation.Log("CIVVIS_SOLO " .. kind .. " " .. text .. "\n");
		-- The log holds its last record back until the next one is written.
		Automation.Log("CIVVIS_SOLO .\n");
	end);
end
-- The next CIVVIS seat to move after `pid`: the game goes through the players by id.
local function following(pid)
	for id = pid + 1, 62 do
		local player = Players[id];
		if player ~= nil and player:IsMajor() and player:IsAlive() then
			return seats[id] and id or nil;
		end
	end
	return nil;
end
-- The person whose Single Player game this is, for the moment after a close.
local person = nil;

-- `SoloDiag`: what a seat earns while it counts as a person and while it
-- counts as a computer player, whose difficulty bonuses ask which it is.
local function yields(pid, when)
	if cfg.SoloDiag ~= true then return; end
	pcall(function()
		local player, made = Players[pid], {};
		for _, city in player:GetCities():Members() do
			for i = 0, 5 do made[i] = (made[i] or 0) + city:GetYield(i); end
		end
		say("yields", string.format("seat=%d turn=%d when=%s human=%s science=%.2f culture=%.2f "
			.. "food=%.1f production=%.1f gold=%.1f faith=%.1f", pid, Game.GetCurrentGameTurn(), when,
			tostring(player:IsHuman()), player:GetTechs():GetScienceYield(),
			player:GetCulture():GetCultureYield(), made[0] or 0, made[1] or 0, made[2] or 0, made[5] or 0));
	end);
end

-- The seat's turn is over. Its mark came off when the turn opened
-- (CivvisSoloMark.lua) and may be back on after refused presses, so it is taken
-- off again here.
X.CivvisSoloRelease = function()
	local open = X.CivvisSoloOpen;
	if type(open) ~= "table" then return; end
	X.CivvisSoloOpen = nil;
	X.CivvisSoloMark(open.seat, false);
	say("close", "human=" .. tostring(Players[open.seat]:IsHuman()) .. " seat=" .. open.seat .. " turn=" .. open.turn .. " why=" .. tostring(open.close)
		.. " presses=" .. tostring(open.presses or 0));
end

GameEvents.PlayerTurnStarted.Add(function(pid)
	if seats[pid] then yields(pid, "started"); end
	X.CivvisSoloRelease();
	if seats[pid] and Players[pid]:IsHuman() then
		X.CivvisSoloOpen = { seat = pid, turn = Game.GetCurrentGameTurn() };
	end
end);
GameEvents.PlayerTurnStartComplete.Add(function(pid)
	if person == nil and not seats[pid] and Players[pid]:IsHuman() then person = pid; end
	for seat in pairs(seats) do
		if seat ~= pid and Players[seat]:IsAlive() then yields(seat, "during" .. pid); end
	end
	local nextSeat = following(pid);
	if nextSeat ~= nil and X.CivvisSoloMark ~= nil then X.CivvisSoloMark(nextSeat, true); end
	if seats[pid] then
		yields(pid, "open");
		say("open", "seat=" .. pid .. " turn=" .. Game.GetCurrentGameTurn()
			.. " human=" .. tostring(Players[pid]:IsHuman()));
	end
end);

-- PiratesScenario_StartScript.lua:1240 and :1617 hear every fight this way.
GameEvents.OnCombatOccurred.Add(function(attacker, unit, defender, target)
	if not seats[attacker] then return; end
	local fights = X.CivvisSoloFights;
	if type(fights) ~= "table" then fights = {}; X.CivvisSoloFights = fights; end
	fights[#fights + 1] = { player = attacker, unit = unit, victim = defender, target = target };
end);

-- The seat's turn is played (its agent's End Turn, or the watchdog). The game may
-- refuse the end for now: a unit is still walking, or a deal is open (seat 3
-- waited behind a 40 Gold gift, solo-20261224T052124Z t12). So the seat stays
-- open, its agent goes on answering, and the frame clock presses again
-- (CivvisSoloMark.lua) until the game shows the turn over.
X.CivvisSoloClose = function(pid, why)
	local open = X.CivvisSoloOpen;
	if type(open) ~= "table" or open.seat ~= pid then return false; end
	open.close = open.close or why;
	return true;
end
-- Press End Turn for the seat: as the local player for the length of one call.
X.CivvisSoloPress = function()
	local open = X.CivvisSoloOpen;
	if type(open) ~= "table" then return; end
	if not Players[open.seat]:IsTurnActive() then X.CivvisSoloRelease(); return; end
	open.presses = (open.presses or 0) + 1;
	-- Refused as a computer player's turn: ask again as a person's.
	if open.presses == 4 then X.CivvisSoloMark(open.seat, true); end
	for _, unit in Players[open.seat]:GetUnits():Members() do
		-- A unit left with moves would hold the end of turn.
		pcall(function() UnitManager.FinishMoves(unit); end);
	end
	local ok, err = pcall(function()
		PlayerManager.SetLocalPlayerAndObserver(open.seat);
		X.CivvisSoloEndTurn();
	end);
	PlayerManager.SetLocalPlayerAndObserver(person or 0);
	if not ok or open.presses % 20 == 0 then
		say("held", "human=" .. tostring(Players[open.seat]:IsHuman()) .. " seat=" .. open.seat .. " turn=" .. open.turn .. " presses=" .. open.presses
			.. (ok and "" or " error=" .. tostring(err)));
	end
end
