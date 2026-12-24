-- A computer rival's seat played by CIVVIS in Single Player: the turn is opened
-- for it, its agent is pointed at the seat, and the turn is closed (CivvisSolo.lua,
-- CivvisSoloMark.lua, CivvisSoloSeat.lua), run together here on a small fake game.
--
-- Run: lua5.1 tools/civ6_control/mod/solo_seat_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function read(path)
	local f = assert(io.open(path)); local text = f:read("*a"); f:close(); return text
end
local function run(name, env, before)
	local chunk = assert(loadstring((before and read(here .. "/" .. before) or "") .. read(here .. "/" .. name), name))
	setfenv(chunk, env); chunk()
end
local function event(list) return { Add = function(f) list[#list + 1] = f end } end
local function fire(list, ...) for _, f in ipairs(list) do f(...) end end

-- Six majors, seat 0 the person, seats 1 and 3 ours. `refuse` counts presses the
-- game turns down before it ends a turn; `set` is a person's own game, where nothing
-- acts without the CIVVIS program (`set.age`: its last beat, nil for none).
local function game(refuse, set)
	local g = { slot = {}, human = {}, active = nil, localPlayer = 0, refuse = refuse or 0,
		sent = {}, closed = {}, sessions = {}, finished = 0, log = {}, talks = {}, deals = {} }
	local hooks = { started = {}, complete = {}, fought = {}, activated = {}, deactivated = {}, peek = {}, over = {}, loaded = {} }
	g.hooks = hooks
	local X = {}
	g.X = X
	local Players = {}
	for id = 0, 5 do
		g.slot[id] = id == 0 and 3 or 1
		g.human[id] = id == 0
		Players[id] = {
			GetID = function() return id end,
			IsMajor = function() return true end, IsAlive = function() return true end,
			IsHuman = function() return g.human[id] end,
			IsTurnActive = function() return g.active == id end,
			GetDiplomacy = function() return {
				CanDeclareWarOn = function(_, to) return to ~= 5 end,
				DeclareWarOn = function(_, to, war, all) g.war = id .. ">" .. to .. " " .. war .. " " .. tostring(all) end,
				IsAtWarWith = function(_, to) return g.war ~= nil and g.war:find(id .. ">" .. to, 1, true) == 1 end,
			} end,
			GetUnits = function() return { Members = function() return pairs({ {}, {} }) end } end,
		}
	end
	local shared = {
		ExposedMembers = X, Players = Players,
		CivvisControlConfig = set and { RequireHarness = true, RunTag = "single-t", HarnessRun = "single-t", OrdersDb = "/o.sqlite" }
			or { SoloSeats = { 1, 3 }, SoloTurnSeconds = 45 },
		DB = { Query = function(sql)
			if sql:find("^ATTACH") then return {} end
			return { set and { age = set.age } or nil }
		end },
		Automation = { Log = function(t) g.log[#g.log + 1] = t end, GetTime = function() return g.now or 0 end },
		SlotStatus = { SS_TAKEN = 3, SS_COMPUTER = 1 },
		ActionTypes = { ACTION_ENDTURN = "end" }, InterfaceModeTypes = { SELECTION = "selection" },
		PlayerConfigurations = setmetatable({}, { __index = function(_, id)
			return { SetSlotStatus = function(_, s) g.slot[id] = s end, GetSlotStatus = function() return g.slot[id] end }
		end }),
		WarTypes = { SURPRISE_WAR = "surprise", GOLDEN_AGE_WAR = "golden", WAR_OF_RETRIBUTION = "retribution" },
		Network = { BroadcastPlayerInfo = function(id) g.told = id end },
		PlayerManager = {
			SetLocalPlayerAndObserver = function(id) g.localPlayer = id end,
			GetAliveMajorIDs = function() return { 0, 1, 2, 3, 4, 5 } end,
			GetWasEverAliveMajors = function() return { Players[0], Players[1], Players[2], Players[3], Players[4], Players[5] } end,
		},
		DiplomacyManager = {
			FindOpenSessionID = function(a, b) return g.sessions[a .. ">" .. b] end,
			CloseSession = function(id)
				g.closed[#g.closed + 1] = id
				for k, v in pairs(g.sessions) do if v == id then g.sessions[k] = nil end end
			end,
			RequestSession = function(a, b, kind)
				g.talks[#g.talks + 1] = a .. ">" .. b .. " " .. kind
				g.sessions[a .. ">" .. b] = 90 + b
			end,
			GetKeyName = function(key) return "key " .. key end,
		},
		DealManager = { SendWorkingDeal = function(action, a, b)
			g.deals[#g.deals + 1] = a .. ">" .. b .. " " .. action
		end },
		DealProposalAction = { PROPOSED = "proposed", ADJUSTED = "adjusted", CLOSED = "closed" },
		UnitManager = { FinishMoves = function() g.finished = g.finished + 1 end, GetUnit = function() return nil end },
		Game = { GetCurrentGameTurn = function() return g.turn or 7 end, GetMaxGameTurns = function() return 250 end, GetLocalPlayer = function() return g.localPlayer end,
			GetLocalObserver = function() return g.localPlayer end },
		GameConfiguration = { IsHotseat = function() return false end, IsAnyMultiplayer = function() return false end,
			GetValue = function(key) if key == "CIVVIS_LINEUP" then return set and set.lineup end return "shipped" end },
		UI = { RequestAction = function(action)
			g.sent[#g.sent + 1] = { action = action, as = g.localPlayer }
			if g.refuse > 0 then g.refuse = g.refuse - 1; return end
			if g.localPlayer == g.active then g.over = true end
		end, HasSentTurnComplete = function() return true end, GetInterfaceMode = function() return "move" end },
		GameEvents = { PlayerTurnStarted = event(hooks.started), PlayerTurnStartComplete = event(hooks.complete),
			OnCombatOccurred = event(hooks.fought) },
		Events = { PlayerTurnActivated = event(hooks.activated), PlayerTurnDeactivated = event(hooks.deactivated),
			LocalPlayerTurnEnd = event(hooks.over), LoadGameViewStateDone = event(hooks.loaded), LoadScreenClose = event(hooks.loaded) },
		LuaEvents = { CivvisControlPeek = setmetatable({ Add = function(f) hooks.peek[#hooks.peek + 1] = f end },
			{ __call = function() fire(hooks.peek) end }), CivvisControlPulse = function() end },
	}
	g.shared = shared
	local function context(more) return setmetatable(more or {}, { __index = function(_, k)
		local v = shared[k]; if v == nil then return _G[k] end; return v
	end }) end
	run("CivvisSolo.lua", context())
	run("CivvisSoloMark.lua", context({ ContextPtr = { SetUpdate = function(_, f) g.frame = f end, SetHide = function() end } }), "CivvisSoloLive.lua")
	g.agent = context({ CivvisControlConfig = { SoloSeat = true, HotseatSeat = 1 } })
	run("CivvisSoloSeat.lua", g.agent)
	-- The game opens a turn: as a person's when the seat was marked before it.
	function g.open(id)
		g.active, g.over, g.human[id] = id, nil, g.slot[id] == 3
		fire(hooks.started, id); fire(hooks.complete, id); fire(hooks.activated, id)
	end
	function g.close(id)
		g.active = nil
		-- The person's end of turn reaches the interface before the next turn opens.
		if id == 0 then fire(hooks.over) end
		fire(hooks.deactivated, id)
	end
	-- The person's turn, and seat 1's after it.
	function g.toFirst() g.open(0); g.close(0); g.open(1) end
	return g
end

-- The seat is marked just before its own turn, and only a seat of ours. Through the
-- person's turn it stays the computer player they can trade with and save.
local g = game()
g.open(0)
assert(g.slot[1] == 1 and g.told == nil, "seat 1 is a computer player for all of the person's turn")
g.close(0)
assert(g.slot[1] == 3 and g.told == 1, "seat 1 is marked as the person's turn ends")
g.open(1)
assert(type(g.X.CivvisSoloOpen) == "table" and g.X.CivvisSoloOpen.seat == 1, "its turn is ours")
assert(g.slot[2] == 1, "Firaxis' seat 2 is left alone")

-- The agent sees its own seat, while the person's interface does not.
local a = g.agent
assert(a.Game.GetLocalPlayer() == 1 and a.UI.CanEndTurn() == true)
assert(a.UI.HasSentTurnComplete() == false and a.UI.GetInterfaceMode() == "selection")
assert(a.GameConfiguration.IsHotseat() == true and a.GameConfiguration.GetValue() == "shipped")
assert(g.shared.Game.GetLocalPlayer() == 0, "the person is still the local player")

-- The mark comes off with the first frame, or a deal would stop the game.
g.frame(0.01)
assert(g.slot[1] == 1, "the seat is a computer player again while its turn is open")
assert(g.X.CivvisSoloOpen.close == nil and #g.sent == 0, "and its turn is still being played")

-- End Turn from the agent is pressed as the seat, for one call.
a.UI.RequestAction("end")
assert(#g.sent == 0, "the agent never presses the person's End Turn")
g.frame(0.01)
assert(#g.sent == 1 and g.sent[1].as == 1 and g.localPlayer == 0 and g.finished == 2)
assert(g.over == true)
g.close(1); g.open(2)
assert(g.X.CivvisSoloOpen == nil, "the next player's turn releases the seat")
assert(a.Game.GetLocalPlayer() == 0, "and the agent stands down")
assert(g.slot[3] == 3, "seat 3 is marked during seat 2's turn")

-- A refused End Turn is pressed again. A deal stuck with no session to close is
-- withdrawn, both ways, but never one with the person.
g = game(5); g.toFirst(); g.frame(0.01)
g.agent.UI.RequestAction("end")
for _ = 1, 4 do g.frame(0.5) end
assert(#g.sent == 4 and g.slot[1] == 1 and #g.deals == 0)
g.frame(0.5); g.frame(0.5)
assert(#g.sent == 6 and g.over == true, "pressed until the game takes it")
local freed = "," .. table.concat(g.deals, ",") .. ","
assert(freed:find(",1>3 closed,3>1 closed,", 1, true) and not freed:find("0", 1, true))

-- Two CIVVIS rivals in a row: the second stays a computer player until the first
-- presses End Turn, or a deal between them waits for a person who is not there
-- (single-dev1 t38). Refused, the mark comes off while deals are closed.
g = game(1, { age = 1, lineup = "mixed" }); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
assert(g.slot[2] == 1, "seat 2 can be traded with for all of seat 1's turn")
g.agent.UI.RequestAction("end"); g.frame(0.01)
assert(#g.sent == 1 and g.slot[2] == 3)
g.sessions["1>2"] = 12; g.frame(0.5)
assert(#g.sent == 1 and g.slot[2] == 1, "a deal is open: unmarked, and no press")
for _ = 1, 12 do g.frame(0.5) end
assert(g.over == true and g.slot[2] == 3 and #g.closed == 1)
g.close(1); g.open(2)
assert(g.X.CivvisSoloOpen.seat == 2 and g.slot[1] == 1, "and its turn is ours")

-- What a rival offers the person waits until its turn is played, and its agent
-- hears at once that it went out.
local function offers(g, to)
	local a, heard = g.agent, {}
	a.CivvisTrade = { sessions = { [to] = {} }, close = function(_, other, why) a.CivvisTrade.sessions[other] = nil; heard.closed = why end }
	a.CivvisOnDiplomacyStatement = function(from, to, k)
		heard.kind, heard.session = a.DiplomacyManager.GetKeyName(k.StatementType), k.SessionID
		a.DealManager.SendWorkingDeal("proposed", from, to)
	end
	a.DiplomacyManager.RequestSession(1, to, "MAKE_DEAL")
	for _ = 1, 25 do g.frame(0.02) end
	return heard
end
local person = { age = 1, lineup = "mixed" }
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
local heard = offers(g, 0)
assert(heard.kind == "MAKE_DEAL" and heard.closed == "solo_asked")
assert(#g.talks == 0 and #g.deals == 0 and #g.closed == 0, "nothing reaches the person yet")
g.agent.UI.RequestAction("end"); g.frame(0.01)
assert(#g.talks == 1 and g.talks[1] == "1>0 MAKE_DEAL" and #g.sent == 0, "asked last, unmarked")
g.frame(0.2); assert(#g.deals == 0)
g.frame(0.2); assert(#g.deals == 1 and g.deals[1] == "1>0 proposed", "the deal follows its screen")
for _ = 1, 400 do g.frame(0.5) end
assert(#g.sent == 0 and #g.closed == 0, "nobody hurries the person")
g.sessions = {}; g.frame(0.5); g.frame(0.5)
assert(g.over == true, "and the game goes on when they are done")
-- One offer a turn from everybody, and not every turn from one.
g.close(1); g.open(2); g.turn, g.sent = 9, {}; g.toFirst(); g.frame(0.01); offers(g, 0)
g.agent.UI.RequestAction("end"); g.frame(0.01)
assert(#g.talks == 1 and #g.sent == 1, "too soon after its last: " .. #g.talks .. " " .. #g.sent)
-- A denouncement always goes out.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
g.agent.DiplomacyManager.RequestSession(1, 0, "DENOUNCE")
g.agent.UI.RequestAction("end"); g.frame(0.01)
assert(g.talks[1] == "1>0 DENOUNCE")
-- War is made at once, on the gameplay side, and announced last.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
local ask = g.agent.DiplomacyManager.RequestSession
ask(1, 0, "DECLARE_SURPRISE_WAR")
assert(g.war == "1>0 surprise true" and #g.talks == 0)
g.agent.UI.RequestAction("end"); g.frame(0.01)
assert(g.talks[1] == "1>0 DECLARE_SURPRISE_WAR" and #g.sent == 0)
-- Between rivals: war with its reason, never one the game forbids; no session for what
-- has no effect; and a deal whose opening the agent hears about.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
ask = g.agent.DiplomacyManager.RequestSession
ask(1, 4, "DECLARE_WAR_OF_RETRIBUTION"); assert(g.war == "1>4 retribution true")
ask(1, 4, "DECLARE_GOLDEN_AGE_WAR"); assert(g.war == "1>4 golden true")
ask(1, 5, "DECLARE_SURPRISE_WAR"); assert(g.war == "1>4 golden true", "not on a friend")
ask(1, 4, "DENOUNCE"); ask(1, 4, "DECLARE_FRIEND")
assert(#g.talks == 0 and g.X.CivvisSoloAsks == nil)
heard = offers(g, 4)
assert(g.talks[1] == "1>4 MAKE_DEAL" and g.deals[1] == "1>4 proposed")
assert(heard.kind == "MAKE_DEAL" and heard.session == 94 and heard.closed == "solo_asked")
-- With nobody in the seat its screen closes by itself.
g = game(); g.toFirst(); g.frame(0.01); g.sessions["1>0"] = 40
g.agent.UI.RequestAction("end")
for _ = 1, 14 do g.frame(0.5) end
assert(g.closed[1] == 40 and g.over == true)

-- An abandoned deal is closed first, never in the same frame as End Turn.
g = game(); g.toFirst(); g.frame(0.01)
g.sessions["1>4"] = 44
g.agent.UI.RequestAction("end")
for _ = 1, 40 do
	local before = #g.closed
	g.frame(0.5)
	assert(#g.closed == before or #g.sent == 0, "closing a deal and End Turn never share a frame")
end
assert(#g.closed == 1 and g.closed[1] == 44 and #g.sent > 0)

-- A seat nobody plays is closed for it, so the person's game goes on.
g = game(); g.toFirst(); g.now = 0; g.frame(0.01); g.now = 44; g.frame(0.01)
assert(g.X.CivvisSoloOpen.close == nil)
g.now = 46; g.frame(0.01)
assert(g.X.CivvisSoloOpen.close == "timeout")

-- A fight nobody watches releases its strike.
g = game(); g.toFirst()
local done, killed = nil, nil
g.agent.CivvisFrames = { pendingStrikes = { [9] = { player = 1, unit = 70, turn = 7, x = 3, y = 4 } },
	finishStrike = function(ticket) done = ticket end,
	releaseKilledTarget = function(t, x, y) killed = t .. ":" .. x .. "," .. y end }
fire(g.hooks.fought, 2, 70, 4, 5); fire(g.hooks.fought, 1, 70, 4, 5)
for _ = 1, 5 do g.frame(0.02) end
assert(done == 9 and killed == "7:3,4" and g.agent.CivvisFrames.wakeHeld == true)

-- A game a person set up: every computer player of "Choose AI" is CIVVIS's while its
-- program runs, and the mod's own AI stands down for them.
g = game(0, { age = 1, lineup = "mixed" }); g.slot[4] = 3
fire(g.hooks.loaded)
assert(g.slot[4] == 1, "a mark left in a save comes off")
assert(g.X.CivvisSoloSeats[1] and g.X.CivvisSoloSeats[5] and not g.X.CivvisSoloSeats[0])
assert(g.X.CivvisAiFixOnly == ",")
assert(table.concat(g.log):find('"seats":[1,2,3,4,5],"lineup":"mixed","person":0', 1, true))
g.toFirst(); assert(g.X.CivvisSoloOpen.seat == 1)
g = game(0, { age = 1, lineup = "split" }); fire(g.hooks.loaded)
assert(g.X.CivvisSoloSeats[1] and not g.X.CivvisSoloSeats[2] and g.X.CivvisSoloSeats[3] and g.X.CivvisAiFixOnly == ",2,4,")
g = game(0, { age = 1, lineup = "firaxis" }); fire(g.hooks.loaded); g.open(0); g.close(0)
assert(g.slot[1] == 1, "the original AI's game is left alone")

-- Without the program nothing is marked, whether it was never there, came after the
-- game loaded, or went away: Civ VI and the mod's own AI play on.
for _, age in ipairs({ false, 90 }) do
	local set = { age = age or nil, lineup = "mixed" }
	g = game(0, set); fire(g.hooks.loaded); g.open(0); g.close(0)
	assert(g.slot[1] == 1 and g.X.CivvisAiFixOnly == nil and #g.log == 0)
	set.age, g.now = 1, 100
	g.open(0); g.close(0); assert(g.slot[1] == 1, "its agents were never loaded")
end
local set = { age = 1, lineup = "mixed" }
g = game(0, set); fire(g.hooks.loaded); set.age, g.now = 60, 100
g.open(0); g.close(0); assert(g.slot[1] == 1 and g.X.CivvisAiFixOnly == nil, "the program stopped")
print("solo_seat_test: ok")
