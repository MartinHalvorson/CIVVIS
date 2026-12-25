-- In Hot Seat a World Congress ballot is cast before the seat's turn may end.
-- Civ VI hands a seat its second, voting turn about 30 ms before it raises the
-- vote's end-turn prompt. A tick in between found nothing to answer and ended the
-- turn: 36 ballots of 680 were lost so, SwingVote's at turn 162 of
-- rhai5-ffa-20261224T213307Z with some 640 Favor in the bank among them.
--
-- Run: lua5.1 tools/civ6_control/mod/hotseat_congress_ballot_test.lua
do
	-- See congress_submission_test.lua: lupa's Lua 5.1.5 needs a collection first.
	local setupvalue = debug.setupvalue
	debug.setupvalue = function(...)
		collectgarbage("collect")
		return setupvalue(...)
	end
end
local here = arg[0]:match("(.*)/[^/]*$") or "."
local failures = 0
local function check(name, got, want)
	if got == want then print("ok   " .. name); return end
	failures = failures + 1
	print(string.format("FAIL %s: got %s, want %s", name, tostring(got), tostring(want)))
end

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
setmetatable(_G, { __index = function() return stub() end })
CivvisControlConfig = { Play = true, CivvisDecides = false }
Events, LuaEvents = stub(), stub()
Automation = { Log = function() end }
local host = { turn = 162, segment = "TURNSEG_PLAYERS", now = 100, active = true,
	blocker = nil, ended = 0 }
Game = {
	GetLocalPlayer = function() return 0 end,
	GetCurrentGameTurn = function() return host.turn end,
	GetCurrentTurnSegment = function() return host.segment end,
	GetWorldCongress = function() return nil end,
}
DB = { MakeHash = function(name) return #name * 1000 + name:byte(-1) end }
Players = { [0] = {
	IsTurnActive = function() return host.active end,
	GetFavor = function() return 640 end,
} }
EndTurnBlockingTypes = { NO_ENDTURN_BLOCKING = 0 }
ActionTypes = { ACTION_ENDTURN = "end" }
UI = setmetatable({
	HasSentTurnComplete = function() return false end,
	RequestAction = function(what) if what == "end" then host.ended = host.ended + 1 end end,
}, { __index = function() return stub() end })
assert(loadfile(here .. "/CivvisControlAgent.lua"))()

local function upvalue(fn, key, ...)
	for i = 1, 100 do
		local name, value = debug.getupvalue(fn, i)
		if name == nil then break end
		if name == key then
			if select("#", ...) > 0 then debug.setupvalue(fn, i, (...)) end
			return value
		end
	end
	error("missing upvalue " .. key)
end
local tick = upvalue(CivvisQueue.onUiPulse, "tick")
local cfg = upvalue(tick, "cfg")
local tally = upvalue(CivvisQueue.congressOwed, "envoyTally")
cfg.CivvisDecides, cfg.Hotseat, cfg.SoftBlockerForfeitAttempts = true, true, 1
CivvisClock.now = function() return host.now end
-- What else can hold an end of turn is tested elsewhere.
CivvisTrade.answerOrphanSessions = function() end
CivvisTrade.holdsEndTurn = function() return false end
CivvisQueue.settleReturned = function() return false end
CivvisQueue.unitsSettling = function() return false end
CivvisQueue.noteEndTurnRequest = function() end
CivvisPolicy.settleDeck = function() return false end
CivvisCitizenGrowth = { pending = function() return false end }
CivvisProductionFocus = { settleEndTurn = function() return false end }
CivvisFrames.repairProduction = function() return false end
CivvisFrames.awaitProduction = function() return false end
CivvisBoard.mirrorHold = function() return false end
upvalue(tick, "settleTurn", function() return true end)
upvalue(tick, "currentBlocker", function() return host.blocker end)
upvalue(tick, "blockerName", function() return "ENDTURN_BLOCKING_WORLD_CONGRESS_SESSION" end)
upvalue(tick, "answerBlocker", function() return "civvis_complete" end)
CivvisSeeCongressResults = function(_, _, blocker) return blocker end
CivvisSendChosenBelief = function() end
local votes, errors = {}, {}
upvalue(tick, "emit", function(kind, data)
	if kind == "wc_vote" and data.source ~= "stage1" then votes[#votes + 1] = data.source end
	if kind == "error" then errors[#errors + 1] = tostring(data.error) end
end)

-- The seat's own turn is over; Congress then hands it the voting turn.
local function handback(turn, segment)
	host.turn, host.segment, host.blocker, host.ended, votes = turn, "TURNSEG_PLAYERS", nil, 0, {}
	upvalue(tick, "lastTurnSeen", turn)
	upvalue(tick, "softSeen", {})
	upvalue(CivvisQueue.congressOwed, "softSeen", upvalue(tick, "softSeen"))
	tally.ballot_turn = nil
	host.segment = DB.MakeHash("TURNSEG_PLAYERS")
	CivvisQueue.onLocalTurnEnd()
	host.segment = DB.MakeHash(segment)
	host.now = host.now + 10
	tick()
end

for _, segment in ipairs({ "TURNSEG_WORLDCONGRESS_1", "TURNSEG_WORLDCONGRESS_2" }) do
	local turn = segment:sub(-1) == "1" and 162 or 174
	handback(turn, segment)
	check(segment .. ": the turn does not end before the prompt", host.ended, 0)
	check("... and nothing is voted yet", #votes, 0)

	-- The prompt goes up and the blocker's own ladder votes.
	host.blocker, host.now = 77, host.now + 0.03
	for _ = 1, 4 do tick(); host.now = host.now + 0.3 end
	check("... the prompt gets its ballot", votes[1], "blocker")
	check("... one", #votes, 1)
	check("... and then the turn ends", host.ended > 0, true)

	-- No prompt ever: the seat votes on its own after the wait, once, and goes on.
	handback(turn + 20, segment)
	host.now = host.now + 2.9
	tick()
	check("... without a prompt it waits three seconds", host.ended + #votes, 0)
	host.now = host.now + 0.2
	tick()
	check("... then votes itself", votes[1], "handback")
	check("... and the turn ends", host.ended, 1)
	host.now = host.now + 1
	tick()
	check("... with one ballot", #votes, 1)
end

-- A popup that has already cast leaves nothing to wait for.
handback(222, "TURNSEG_WORLDCONGRESS_1")
tally.ballot_turn = 222
host.now = host.now + 0.5
tick()
check("a ballot already in lets the turn end", host.ended, 1)

-- Every other end of turn goes out as before.
host.turn = 223
CivvisQueue.congressHandoffTurn = nil
check("an ordinary turn owes no ballot", CivvisQueue.congressOwed(223), false)
CivvisQueue.congressHandoffTurn, cfg.Hotseat = 223, false
check("nor does a solo game, whose popup votes", CivvisQueue.congressOwed(223), false)
check("no errors: " .. table.concat(errors, "; "), #errors, 0)

if failures > 0 then os.exit(1) end
print("hotseat_congress_ballot_test: all passed")
