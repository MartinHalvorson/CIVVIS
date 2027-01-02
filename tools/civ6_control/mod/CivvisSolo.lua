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
-- Until the turn is over the seat must stay marked or Civ VI can
-- play it again. End Turn belongs to the local player. The interface
-- can ask for it during a paired change or while holding the seat.
local cfg = CivvisControlConfig or {};
local listed = {};
for _, seat in ipairs(cfg.SoloSeats or {}) do listed[tonumber(seat)] = true; end
local X = ExposedMembers;
-- `ExposedMembers` outlives a game. What the rivals of the last one still had to say, and
-- a turn left open there, are cleared here too and not only once the interface has loaded
-- (CivvisSoloMark.lua, `start`): this script hears the first turn whenever that begins.
X.CivvisSoloAsks, X.CivvisSoloOpen, X.CivvisSoloPerson = nil, nil, nil;
X.CivvisSoloSeats, X.CivvisAiFixRest = nil, nil;
X.CivvisSoloLoading = {};
X.CivvisSoloPlans, X.CivvisSoloApp, X.CivvisSoloWishes = nil, nil, nil;
-- Whether CIVVIS plays seat `pid`: the seats this install was given, or the ones
-- CivvisSoloMark.lua found in a game a person set up.
local function ours(pid)
	local found = X.CivvisSoloSeats;
	if type(found) == "table" then return found[pid] == true; end
	return listed[pid] == true;
end
local function say(kind, text)
	pcall(function()
		Automation.Log("CIVVIS_SOLO " .. kind .. " " .. text .. "\n");
		-- The log holds its last record back until the next one is written.
		Automation.Log("CIVVIS_SOLO .\n");
	end);
end
-- The next CIVVIS seat to move after `pid`: the game goes through the players by id.
-- Ignore a delayed end notification once the next turn is under way.
local active = nil;
local function following(pid, ending)
	if ending and active ~= nil and active ~= pid then return nil; end
	-- The barbarians are 63 and move last. Counted on from there, the search began at 1 and
	-- missed the person in seat 0: rival 1 was marked as the person's turn opened, and the
	-- autosave made then kept it as a second human.
	local from = pid < 63 and pid or -1;
	for step = 1, 62 do
		local id = (from + step) % 63;
		local player = Players[id];
		if player ~= nil and player:IsMajor() and player:IsAlive() then
			return ours(id) and id or nil;
		end
	end
	return nil;
end
-- Civ VI's own AI asks this of every player, and makes no plans where the answer is yes
-- (CivvisSolo.sql). In a game a person set up the seats are found once, as it loads, and
-- the CIVVIS program can be closed at any time after. Civ VI then plays them, and needs
-- its plans to settle and to fight. CivvisAiFixRest lists the computers
-- available for Civ VI while either controller is running.
local missed = {}; -- by seat: its last turn that opened as a computer's, and how many in a row
local function plays(pid)
	if not ours(pid) then return false; end
	if type(X.CivvisSoloSeats) ~= "table" then return true; end
	-- The built-in engine can stop mid-turn. Keep the marked seat out
	-- of Civ VI's second pass until the handoff finishes (CivvisSolo.sql).
	local open = X.CivvisSoloOpen;
	if X.CivvisSoloPlanner and open and open.seat == pid then return true; end
	local rest = X.CivvisAiFixRest;
	if type(rest) ~= "string" then return false; end
	if string.find(rest, "," .. pid .. ",", 1, true) == nil then return true; end
	-- A reserved rival can still open as a computer, for example while a
	-- deal waits for the person. One such turn needs no operations, and an
	-- answer of no holds for twenty: Playtest 12 missed one turn each of
	-- three rivals (t39, t94, t153), and Civ VI made plans of its own beside
	-- the engine's until t59 and t114 (AI_Victories.csv, AI_Operation.csv).
	-- From the second turn in a row the rival is Civ VI's and has its plans,
	-- and at once if the engine failed it twice and leaves it for a while.
	local planner, last = X.CivvisSoloPlanner, missed[pid];
	if planner and planner.rests and planner.rests(pid) then return false; end
	return last ~= nil and last.turns == 1;
end
GameEvents.CivvisSoloPlays.Add(plays);
-- The Dedications a seat wants, for Civ VI to choose as an era begins (CivvisSolo.sql). The
-- interface names them by then, as "2:,COMMEMORATION_A,COMMEMORATION_B," in era 2: the seat's
-- own plan if that is ready, or else the order its agent has (CivvisSoloSeat.lua). Civ VI asks
-- once a turn, now and then in the turn of the rival before or the person's. What it was told
-- first stands until the next era, in a save too: after a yes it holds a no for twenty turns,
-- and the shortest eras last as long.
do
	local WISH, names = "CivvisSoloWish1", nil;
	GameEvents.CivvisSoloWants.Add(function(pid, number)
		if not ours(pid) then return false; end
		if names == nil then
			-- From the strategies, not from all there are: a mod may add Dedications of its own
			-- after CivvisSolo.sql has counted, and every number would mean another one.
			names = {};
			for row in GameInfo.Strategies() do
				names[#names + 1] = string.match(row.StrategyType, "^CIVVIS_ENGINE_SEAT_WANTS_(COMMEMORATION_.+)$");
			end
			table.sort(names);
		end
		local player, new = Players[pid], X.CivvisSoloWishes and X.CivvisSoloWishes[pid];
		local wish, name = player:GetProperty(WISH), names[number % 100];
		local era = type(wish) == "string" and string.match(wish, "^%d+:");
		if new and string.match(new, "^%d+:") ~= era then wish = new; player:SetProperty(WISH, new); end
		if type(wish) ~= "string" or name == nil then return false; end
		return (string.find(wish, "," .. name .. ",", 1, true) ~= nil) == (number < 100);
	end);
end
-- Whose Spies Civ VI moves (CivvisSolo.sql). Not those of a rival of ours, not
-- even while the engine rests: Civ VI holds the answer for twenty turns, and the
-- engine is back after 1, 8 or 27. Once the engine has stopped, nobody else moves them
-- before the next load (`handSpies`).
local handed = {};
GameEvents.CivvisSoloSpares.Add(function(pid) return not ours(pid) or handed[pid] == true; end);
-- A "Manage Spy" that Civ VI has begun lives on in the save: version 18 and older could
-- leave one behind for every turn they missed. It holds its Spies for good, also idle
-- ones. Once our engine moves one, its "Do Operation" asks for the tile of a Spy that is
-- off the map and stops the game (GameCore_XP2.dll, arm64, 0xb04f58; Playtest 12 t155).
-- With no Spy left it gives up. So in a save without our record each Spy is replaced
-- once by a new one on its tile with the same promotions and experience, and one on a
-- journey when it is back. The record: the first turn, and the Spies known to be free.
local SPIES_FREE = "CivvisSoloSpies1";
local JOURNEYS = 40; -- the longest takes 8 turns at Standard speed, 24 at Marathon
local function replaceSpy(player, unit)
	local x, y, old = unit:GetX(), unit:GetY(), unit:GetExperience();
	local points, learned = old:GetExperiencePoints(), {};
	for row in GameInfo.UnitPromotions() do
		if row.PromotionClass == "PROMOTION_CLASS_SPY" and old:HasPromotion(row.Index) then
			learned[#learned + 1] = row.Index;
		end
	end
	if x < 0 then
		local home = player:GetCities():GetCapitalCity();
		x, y = home:GetX(), home:GetY();
	end
	UnitManager.Kill(unit, false);
	local new = UnitManager.InitUnit(player:GetID(), "UNIT_SPY", x, y);
	-- The promotions first: experience stops at the next level.
	pcall(function()
		local own = new:GetExperience();
		for _, index in ipairs(learned) do own:SetPromotion(index); end
		own:ChangeExperience(points - own:GetExperiencePoints());
	end);
	return new:GetID();
end
local function freeSpies(pid)
	local player, turn = Players[pid], Game.GetCurrentGameTurn();
	-- A property nobody has set comes back as no value at all, not nil.
	local record = player:GetProperty(SPIES_FREE);
	local first, known = tostring(record):match("^(-?%d+)|([%d,]*)$");
	first, known = tonumber(first), known or ",";
	if first and turn - first > JOURNEYS then return; end
	local held = {};
	for _, unit in player:GetUnits():Members() do
		local kind = GameInfo.Units[unit:GetType()];
		if kind and kind.UnitType == "UNIT_SPY" and not known:find("," .. unit:GetID() .. ",", 1, true) then
			held[#held + 1] = unit;
		end
	end
	if first and #held == 0 then return; end
	-- Nothing can be left behind in a game that has just begun.
	local fresh = not first and turn <= GameConfiguration.GetStartTurn();
	for _, unit in ipairs(held) do
		local done, id = true, unit:GetID();
		if not fresh then done, id = pcall(replaceSpy, player, unit); end
		if done then known = known .. id .. ","; end
	end
	player:SetProperty(SPIES_FREE, (fresh and turn - JOURNEYS - 1 or first or turn) .. "|" .. known);
end
-- The built-in engine has stopped until the next load (CivvisSoloEmbedded.lua, `stop`): it
-- keeps the list of the computers left to Civ VI for as long as it plays.
local function stopped()
	local seats = X.CivvisSoloSeats;
	return type(X.CivvisSoloPlanner) == "table" and type(seats) == "table" and next(seats) ~= nil
		and X.CivvisAiFixRest == nil;
end
-- From then on Civ VI moves this rival's Spies. In the lab game of 12-31 (t215) it took those
-- on a mission as well, and what crashed Civ VI was an order of our engine's after that.
-- There is none before the next load. So the record goes first, and `freeSpies` then
-- treats this save like one of version 18.
local function handSpies(pid)
	if handed[pid] then return; end
	local player = Players[pid];
	player:SetProperty(SPIES_FREE, "");
	handed[pid] = true;
end
local person = nil;
local function humanSeat()
	if person ~= nil then return person; end
	if type(X.CivvisSoloPerson) == "number" then return X.CivvisSoloPerson; end
	if PlayerManager and PlayerManager.GetWasEverAliveMajors then
		local ok, majors = pcall(PlayerManager.GetWasEverAliveMajors);
		if ok and type(majors) == "table" then
			for _, player in ipairs(majors) do
				local id = player and player:GetID();
				if type(id) == "number" and not ours(id) then
					local okH, isH = pcall(function() return player:IsHuman(); end);
					if okH and isH then return id; end
				end
			end
		end
	end
	return 0;
end
X.CivvisSoloAfter = following;
-- A war between engines has no leader screen. Keep each confirmed surprise
-- inside this game until the defender's first turn, even across the round.
local surprises = {};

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

-- All scripts of the game share one memory, and it is not cleared fast enough for a
-- board per rival and turn: 663 MB at t27 of which 130 were in use, and Civ VI held
-- 21.6 GB at t140 (single-20261224T140811Z, single-20261224T124449Z). Cleared after a
-- rival's turn it stays there. But a clearing reads all of it, also what stays: 0.02 to
-- 0.06 s on a Mac, 0.4 s on a Windows laptop short of memory, which with five rivals was
-- 2 s of every round for 8 MB a rival (hotseat-20261225T211759Z t15-t21). So it waits
-- until there is enough to clear.
--
-- Civ VI counts the bytes in 64 bits, but the script reads the lower 32 of them, with a
-- sign: from 2 GB on the count is negative, and at 4 GB it begins again. By estimate a Huge
-- map with eleven rivals holds that much. So take the difference round that circle.
local initialCount = collectgarbage("count");
local CLEAR_KB, kept = 64 * 1024, initialCount < 0 and initialCount or 0;
local LOAD_KB = 3 * CLEAR_KB;
local started = {};
local function growth()
	return (collectgarbage("count") - kept) % 4194304;
end
-- Nine built-in planners hold 1.3 GB, and all of it is read by a clearing: 0.13 s on a
-- fast Mac, in one draw, once or twice a round (12-31, turns 146 to 149 of Playtest 12).
-- So the draws of the rivals' turns share that work, in bites that grow with what has piled
-- up: a whole clearing is 6 GB of them, about 1 ms for 50 MB. At 25 draws a second the
-- pile outgrew four times the first bite, so they grow up to `PILE_KB`. Only a completed
-- clearing sets a new baseline. Leave the shared collector's settings alone.
-- clear() still looks after every seat. As long as the bites work it waits for 512 MB,
-- which they never let pile up (`PILE_KB`); where a game has none of them, for no more
-- than before.
local PILE_KB, bites = 8 * CLEAR_KB, false;
local function bite(size, grown)
	local whole = collectgarbage("step", size * math.min(8, 1 + math.floor(grown / CLEAR_KB)));
	bites = true;
	if whole then kept = collectgarbage("count"); end
end
local function sweep(minimum)
	local grown = growth();
	if grown > 2097152 then
		-- Re-anchor only after a substantial heap drop (> 64 MiB), not small jitter.
		if grown < 4194304 - CLEAR_KB then kept = collectgarbage("count"); end
		return;
	end
	if grown < (minimum or CLEAR_KB / 4) then return; end
	bite(CLEAR_KB / 4, grown);
end
-- Loading a Huge save can otherwise put a full collection between
-- every other pair of rivals. Start at the same limit as clear() so
-- building an engine below that limit still incurs no extra steps.
local function loadingSweep() sweep(LOAD_KB); end
-- A rival that plans ahead leaves scraps as well: up to 6 MB, without the read of its
-- board. Clear them a bite a draw.
-- A clearing goes over each engine's memory in one go, and over that of the working one
-- twice: 5 ms on a fast Mac, which a person at play would see. So in their turn this
-- waits for much more than nine rivals leave; the rivals' turns clear the rest.
-- `made`: the engines' memory was made just now and swept after. All of it stays.
X.CivvisSoloTidy = function(playing, made)
	if made then kept = collectgarbage("count"); return; end
	local grown = growth();
	if grown > 2097152 then
		if grown < 4194304 - CLEAR_KB then kept = collectgarbage("count"); end
		return;
	end
	if grown < (playing and LOAD_KB or CLEAR_KB / 4) then return; end
	bite(playing and 256 or CLEAR_KB / 8, grown);
end
local function clear(seat)
	local grown = growth();
	-- Each built-in planner keeps its own engine. On a Huge save the
	-- first turn of each seat allocated 73-77 MB and a sweep freed just
	-- 7-12 MB. Batch that one-time growth, still checking after every
	-- seat. A second turn or the companion uses the usual 64 MB limit.
	local first = X.CivvisSoloPlanner and not started[seat];
	started[seat] = true;
	if grown > 2097152 then
		if grown < 4194304 - CLEAR_KB then kept = collectgarbage("count"); end
		return;
	end
	local limit = first and LOAD_KB or CLEAR_KB;
	if X.CivvisSoloPlanner and bites then limit = PILE_KB; end
	if grown < limit then return; end
	collectgarbage("collect");
	kept = collectgarbage("count");
end

-- An engine that has stopped leaves its code and every rival's memory behind, up to 1.3 GB.
-- `clear` comes only after a turn of ours, and Lua by itself waits until as much again has
-- piled up. So all of it goes once, before the next player's turn.
local emptied = false;
local function empty()
	if emptied then return; end
	emptied = true;
	pcall(X.CivvisSoloPlanner.leave);
	collectgarbage("collect");
	kept = collectgarbage("count");
end

-- The seat's turn is over, and only now does its mark come off.
X.CivvisSoloRelease = function(expected)
	local open = X.CivvisSoloOpen;
	if type(open) ~= "table" or (expected ~= nil and expected ~= open) then return; end
	if open.borrowed then PlayerManager.SetLocalPlayerAndObserver(open.person); end
	X.CivvisSoloOpen = nil;
	-- Confirm the interface release in gameplay. A missed or late
	-- deactivation still uses the ordinary release on the next turn.
	if not open.unmarked or Players[open.seat]:IsHuman() then X.CivvisSoloMark(open.seat, false); end
	say("close", "human=" .. tostring(Players[open.seat]:IsHuman()) .. " seat=" .. open.seat .. " turn=" .. open.turn .. " why=" .. tostring(open.close)
		.. " presses=" .. tostring(open.presses or 0) .. (open.quiet == "closed" and " quiet" or ""));
	clear(open.seat);
end

GameEvents.PlayerTurnStarted.Add(function(pid)
	-- A turn that has started can no longer be handed to the engine.
	active = pid;
	local loading = X.CivvisSoloLoading;
	if loading then loading.active, loading.ended = pid, nil; end
	local mine = ours(pid);
	if mine then yields(pid, "started"); end
	local over = stopped();
	if over then empty(); end -- first: `clear` then finds nothing left to do
	X.CivvisSoloRelease();
	local marked = mine and Players[pid]:IsHuman();
	if mine then
		local last, turn = missed[pid], Game.GetCurrentGameTurn();
		missed[pid] = not marked and { turn = turn,
			turns = last and last.turn == turn - 1 and last.turns + 1 or 1 } or nil;
		pcall(over and handSpies or freeSpies, pid);
	end
	local planner = X.CivvisSoloPlanner;
	if type(X.CivvisSoloSeats) == "table" and type(planner) == "table" and planner.turn then
		planner.turn(mine and not marked and pid or nil, Game.GetCurrentGameTurn());
	elseif X.CivvisSoloApp then
		-- A pending deal can leave the app's seat a computer this turn.
		-- Give it its plans, even while we prepare the next rival. Never
		-- re-enable a reservation the heartbeat check has released.
		local app = X.CivvisSoloApp;
		app.rest = mine and not marked and (app.others .. pid .. ",") or app.others;
		if X.CivvisAiFixRest then X.CivvisAiFixRest = app.rest; end
	end
	if marked then
		-- Leave AI fix the same race if the player closes the app. Keep
		-- existing timing and guard state when the goal has not changed.
		local plan = X.CivvisSoloPlans and X.CivvisSoloPlans[pid];
		if plan then
			pcall(function()
				local player = Players[pid];
				local old = player:GetProperty("CivvisRivalsMemory1") or "";
				if old:match("^%a+|(%a+)|%d+|%d+$") ~= plan then
					player:SetProperty("CivvisRivalsMemory1", plan .. "|" .. plan .. "|0|0");
				end
			end);
		end
		X.CivvisSoloOpen = { seat = pid, turn = Game.GetCurrentGameTurn(), person = humanSeat(),
			surprises = surprises[pid], sweep = planner and (started[pid] and sweep or loadingSweep) };
	end
	surprises[pid] = nil;
end);
-- In Clans a camp stays on the map even after somebody enters it.
-- The Spearman has UNITAI_EXPLORE as well as CLASS_ANTI_CAVALRY
-- (Units.xml). Keep that defender in place before the tactical wander
-- pass. Never redirect a field unit, create a replacement or change
-- the tribe's raid. Check the camp afresh after a raid or conversion.
local function holdClanSentry(pid)
	if type(X.CivvisSoloSeats) ~= "table" or not next(X.CivvisSoloSeats)
			or not Players[pid]:IsBarbarian() or GameConfiguration.IsAnyMultiplayer() then return; end
	if not GameInfo.UnitCommands.UNITCOMMAND_TREAT_WITH_CLAN_DISPERSE then return; end
	local camp = GameInfo.Improvements.IMPROVEMENT_BARBARIAN_CAMP;
	if not camp then return; end
	local tribes = Game.GetBarbarianManager and Game.GetBarbarianManager();
	local canQuery = tribes and tribes.GetTribeIndexAtLocation and tribes.GetTribeType;
	for _, unit in Players[pid]:GetUnits():Members() do
		local kind = GameInfo.Units[unit:GetType()];
		if kind and kind.PromotionClass == "PROMOTION_CLASS_ANTI_CAVALRY" and unit:GetMovesRemaining() > 0 then
			local x, y = unit:GetX(), unit:GetY();
			local plot = Map.GetPlot(x, y);
			if plot and plot:GetImprovementType() == camp.Index then
				-- TreatWithTribePopup.lua:27,239. An anti-cavalry unit
				-- can be a raider in a tribe with melee defenders.
				-- On Mac the gameplay script may lack those UI queries.
				-- Only the camp Spearman gets the fallback. An explicit
				-- non-defender or invalid tribe always takes precedence.
				local guard = kind.UnitType == "UNIT_SPEARMAN";
				if canQuery then
					local index = tribes:GetTribeIndexAtLocation(x, y);
					local tribe = index and index >= 0 and GameInfo.BarbarianTribes[tribes:GetTribeType(index)];
					guard = tribe and tribe.DefenderTag == "CLASS_ANTI_CAVALRY";
				end
				if guard then UnitManager.FinishMoves(unit); end
			end
		end
	end
end

GameEvents.PlayerTurnStartComplete.Add(function(pid)
	local mine = ours(pid);
	if not mine then pcall(holdClanSentry, pid); end
	if not mine and Players[pid]:IsHuman() then
		-- The person's own turn lasts as long as they like. The seat after it is
		-- marked when they end it (CivvisSoloMark.lua, endPerson): until then
		-- it answers their deals, and is saved, as the computer player it is.
		person = pid;
		-- And now is when the rivals can say something to them.
		pcall(X.CivvisSoloSpeak, pid);
	elseif not Players[pid]:IsHuman() then
		-- One of Firaxis' own plays its whole turn in this step, and so does a seat of ours
		-- that went unmarked: the ones after it have their engine all the same (seats 4 and
		-- 5 lost theirs behind seat 3, single-20261224T222026Z t136). After a CIVVIS rival's
		-- own turn the mark waits for the end of it (CivvisSoloMark.lua).
		local nextSeat = following(pid);
		if nextSeat ~= nil and X.CivvisSoloMark ~= nil then X.CivvisSoloMark(nextSeat, true); end
	end
	if mine then
		yields(pid, "open");
		say("open", "seat=" .. pid .. " turn=" .. Game.GetCurrentGameTurn()
			.. " human=" .. tostring(Players[pid]:IsHuman()));
	end
end);

-- After a deal, the interface can still be waiting for LocalPlayerTurnEnd
-- when the rival opens (Windows v13, t42). On t80 gameplay heard it first,
-- then PlayerTurnDeactivated with the player's id before the rival started.
-- A rival can be local while ending its borrowed turn. Ignore that end.
local function personEnded(pid)
	local who = person or X.CivvisSoloPerson;
	if pid ~= nil and pid == active and pid == who and X.CivvisSoloAfter == following and X.CivvisSoloEndPerson then
		pcall(X.CivvisSoloEndPerson, pid);
	end
end
if Events and Events.LocalPlayerTurnEnd then
	Events.LocalPlayerTurnEnd.Add(function() personEnded(active); end);
end
if Events and Events.PlayerTurnDeactivated then
	Events.PlayerTurnDeactivated.Add(personEnded);
end

-- PiratesScenario_StartScript.lua:1240 and :1617 hear every fight this way.
GameEvents.OnCombatOccurred.Add(function(attacker, unit, defender, target, _, defenderDistrict)
	if not ours(attacker) then return; end
	local fights = X.CivvisSoloFights;
	if type(fights) ~= "table" then fights = {}; X.CivvisSoloFights = fights; end
	local fight = { player = attacker, unit = unit, victim = defender, target = target,
		turn = Game.GetCurrentGameTurn(), district = defenderDistrict };
	fights[#fights + 1] = fight;
	-- The interface learns of a death later. PiratesScenario_StartScript.lua:1260 knows it
	-- here: `(pDefendingUnit:IsDead() or pDefendingUnit:IsDelayedDeath())`. Capture victim
	-- coordinates too so a melee kill still releases queued ranged shots if UI purges the body.
	pcall(function()
		if type(target) ~= "number" or target < 0 then return; end
		local victim = UnitManager.GetUnit(defender, target);
		if victim ~= nil then
			fight.killed = victim:IsDead() or victim:IsDelayedDeath();
			fight.x, fight.y = victim:GetX(), victim:GetY();
		end
	end);
end);

-- What changes the game itself is done on the game core's own thread. This script is the
-- core's, but whoever calls a function of it runs it, and called by the interface it ran
-- beside a core still busy with the seat's orders: at 9 of 32 End Turns in t129-t135 of
-- single-20261225T010004Z. Two threads then wrote the same lists, and Civ VI stopped twice
-- in five long games (single-20261224T214233Z t131, in its queue of news;
-- single-20261225T001615Z t124, in a player's notifications). So the interface asks for it
-- like for any order, `PlayerOperations.EXECUTE_SCRIPT` (BlackDeathScenario_PopupHandler.lua:28),
-- and the core comes to it once it is done with everything asked before.
--
-- DiplomacyStatement is heard by the interface. Remember the request on
-- the person's own save, once the game core can write player properties.
GameEvents.CivvisSoloHeard.Add(function(pid, order)
	local who = person or X.CivvisSoloPerson;
	if not order or pid ~= who or pid ~= active or GameConfiguration.IsAnyMultiplayer()
			or not ours(order.Target) or order.Turn ~= Game.GetCurrentGameTurn() then return; end
	if not Players[pid].SetProperty then return; end
	if order.Kind == "NEVER" then
		local list = (X.CivvisSoloNever or {})[order.Target];
		if list then Players[pid]:SetProperty("CivvisSoloNever1_" .. order.Target, list); end
		return;
	end
	if order.Kind == "ALLIANCE" then
		local last = (X.CivvisSoloAllied or {})[order.Target];
		local key = "CivvisSoloAllied1_" .. order.Target;
		if last and last.turn == order.Turn then
			Players[pid]:SetProperty(key, last.turn .. "|" .. last.times);
		elseif last == nil then
			Players[pid]:SetProperty(key, "");
		end
		return;
	end
	local last = (X.CivvisSoloWooed or {})[order.Target];
	if last and last.turn == order.Turn then
		Players[pid]:SetProperty("CivvisSoloFriend1_" .. order.Target, last.turn .. "|" .. last.times);
	end
end);

-- A seat declares war, for the reason its agent gave. The shipped scenarios do it this
-- way (AlexanderScenario.lua:33); the agent has asked the game whether it may.
GameEvents.CivvisSoloWar.Add(function(pid, order)
	local war = WarTypes[(string.gsub(order.Statement, "^DECLARE_", ""))];
	local diplomacy = Players[pid]:GetDiplomacy();
	local target = order.Target;
	local surprise = war ~= nil and order.Statement == "DECLARE_SURPRISE_WAR" and ours(pid) and ours(target)
		and diplomacy:IsAtWarWith(target) == false;
	-- In the Siege trial at t53 the bare check said no while Formal War
	-- said yes. Match the arguments in PiratesScenario_StartScript.lua
	-- when it checks at line 780 and declares at line 754.
	if war ~= nil and diplomacy:CanDeclareWarOn(target, war, true) == true then
		diplomacy:DeclareWarOn(target, war, true);
	end
	if surprise and diplomacy:IsAtWarWith(target) == true then
		surprises[target] = surprises[target] or {};
		surprises[target][pid] = true;
	end
end);
-- Two CIVVIS rivals become friends or allies: one engine asked, the other had said it
-- would accept, and the game had offered it (CivvisSoloSeat.lua, `CivvisSolo.pact`).
GameEvents.CivvisSoloPact.Add(function(pid, order)
	if type(order) ~= "table" or order.Target == nil then return; end
	local player = Players[pid];
	local diplomacy = player and player:GetDiplomacy();
	if not diplomacy or not diplomacy:HasMet(order.Target) or diplomacy:IsAtWarWith(order.Target) then return; end
	if order.Alliance == nil then
		pcall(function() diplomacy:SetHasDeclaredFriendship(order.Target, true); end);
	else
		local alliances = GameInfo and GameInfo.Alliances;
		if alliances == nil then
			-- Base Game (RULESET_STANDARD) has no Alliances table; SetHasAllied takes a boolean.
			if order.Alliance == "ALLIANCE" then
				pcall(function() diplomacy:SetHasAllied(order.Target, true); end);
			end
			return;
		end
		local row = alliances[order.Alliance];
		if row == nil or row.Index == nil then return; end
		-- The kind, not a yes: the game's own code reads a number here, and -1 is none.
		pcall(function() diplomacy:SetHasAllied(order.Target, row.Index); end);
	end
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
-- The interface can read back the slot it just wrote before the simulation
-- has seen it. Only the game core can shorten the handoff. This operation
-- never changes the player, spends moves or presses End Turn.
GameEvents.CivvisSoloCheckMark.Add(function(pid, order)
	local open = X.CivvisSoloOpen;
	if type(open) ~= "table" or not order or open.seat ~= pid or open.turn ~= order.Turn
			or open.checkingMark ~= order.Target or not open.checkingMark
			or open.marked ~= order.Target or open.close ~= "agent" then return; end
	local nextSeat = order.Target;
	if Players[pid]:IsTurnActive() and following(pid) == nextSeat
			and not Players[nextSeat]:IsTurnActive() and Players[nextSeat]:IsHuman()
			and PlayerConfigurations[nextSeat]:GetSlotStatus() == SlotStatus.SS_TAKEN then
		open.markConfirmed = true;
	end
end);

-- Asked behind a seat's orders: the game comes to it once it has done them all
-- (`allDone`, CivvisSoloSeat.lua).
GameEvents.CivvisSoloDone.Add(function(pid, order)
	local open = X.CivvisSoloOpen;
	if type(open) == "table" and order and open.seat == pid and open.turn == order.Turn then open.done = order.Id; end
end);

-- What a seat's units need before its turn can end.
local function settle(open)
	for _, unit in Players[open.seat]:GetUnits():Members() do
		-- Recruitment has settled. Save the site on the actual Merchant
		-- in gameplay, so a rejected claim cannot reserve a future hire.
		if open.corporations then
			pcall(function()
				-- Gameplay has GetType and GetIndividual. The interface's
				-- GetUnitType and IsGreatPerson are absent here.
				local info = GameInfo.Units[unit:GetType()];
				if not info or info.UnitType ~= "UNIT_GREAT_MERCHANT" then return; end
				local gp = unit:GetGreatPerson();
				local job = gp and open.corporations[gp:GetIndividual()];
				if job then unit:SetProperty("CivvisCorporation1", job); end
			end);
		end
		-- A unit left with moves would hold the end of turn.
		pcall(function() UnitManager.FinishMoves(unit); end);
	end
end
-- A turn that is to end without a switch of the local player (CivvisSoloMark.lua,
-- `quietly`) needs the same of its units first.
GameEvents.CivvisSoloSettle.Add(function(pid)
	local open = X.CivvisSoloOpen;
	if type(open) ~= "table" or open.seat ~= pid or open.quiet ~= "asked" or not Players[pid]:IsTurnActive() then return; end
	settle(open);
	open.quiet = "settled";
end);

-- Do the game changes here, in the order they were asked for. When the
-- interface sees this seat as local it can issue the actual End Turn.
GameEvents.CivvisSoloPressed.Add(function(pid)
	local open = X.CivvisSoloOpen;
	if type(open) ~= "table" or open.seat ~= pid or open.asked == nil then return; end
	if not Players[pid]:IsTurnActive() then X.CivvisSoloRelease(open); return; end
	-- A session waiting to be shown to the person only needs the core
	-- to process a message. Keep the person local while they answer.
	if open.waking then open.waking, open.asked = nil, nil; return; end
	open.presses = (open.presses or 0) + 1;
	settle(open);
	local ok, err = pcall(function()
		if not open.borrowed then
			PlayerManager.SetLocalPlayerAndObserver(open.seat);
			open.borrowed = true;
			-- The paired return below already restores both in this
			-- operation. Setting the observer separately made Civ VI
			-- publish the map twice (14,130 plot changes instead of
			-- 7,221 after an Earth Satellite on Huge). Only a seat
			-- held across updates needs the separate observer pin
			-- (Debug/Map.ltp:54).
			if not open.paired then PlayerManager.SetLocalObserverTo(open.person); end
		end
		-- What it has to say to another rival (CivvisSoloSeat.lua, `act`).
		local words, missions = open.words or {}, open.missions or {};
		open.words, open.missions = nil, nil;
		for _, send in ipairs(words) do pcall(send); end
		for _, send in ipairs(missions) do pcall(send); end
	end);
	-- Publish both changes together. The interface can end the turn
	-- inside LocalPlayerChanged, while it still sees the right player.
	if open.borrowed and (not ok or open.paired) then
		PlayerManager.SetLocalPlayerAndObserver(open.person);
		open.borrowed = nil;
		-- On Mac this also changed the departing player's slot to a
		-- computer. The core could run its tactics before the interface
		-- received either change. Restore only the still-active seat,
		-- with the usual checks for offers and a running controller.
		if ok and open.paired and X.CivvisSoloOpen == open and Players[pid]:IsTurnActive()
				and PlayerConfigurations[pid]:GetSlotStatus() == SlotStatus.SS_COMPUTER then
			open.reclaimed = X.CivvisSoloMark(pid, true);
		end
	end
	open.prepared, open.asked = ok and 0 or nil, nil;
	if not ok or (open.presses or 1) % 20 == 0 then
		say("held", "human=" .. tostring(Players[open.seat]:IsHuman()) .. " seat=" .. open.seat .. " turn=" .. open.turn .. " presses=" .. tostring(open.presses)
			.. (ok and "" or " error=" .. tostring(err)));
	end
end);
