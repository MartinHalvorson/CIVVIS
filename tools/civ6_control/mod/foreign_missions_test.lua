-- Hotseat: rivals' delegations and embassies are let in
-- (`CivvisTrade.missionHolds`, called by `CivvisQueue.requestEndTurn`).
--
-- Pinned here: a note announcing a delegation or an embassy is opened by the
-- shipped panel's own call, one at a time, each note once; a deal's note is
-- left to the `deals` board; nothing is opened while a session of ours or any
-- other is open; the end turn is held until the visit's session closes; a
-- screen that does not answer is answered with the shipped "accept", and one
-- that still does not close is closed; the hold always ends; the net for
-- orphaned sessions leaves an open visit alone; and a single-player game, a
-- Single Player rival, a stand-in and `OpenForeignMissions = false` do none of it.
--
-- Run: lua5.1 tools/civ6_control/mod/foreign_missions_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
setmetatable(_G, { __index = function(_, key)
	if key == "CivvisTrade" or key == "CivvisApplyOrder" or key == "CivvisOnDiplomacyStatement" then
		return rawget(_G, key)
	end
	return stub()
end })

CivvisControlConfig = { Hotseat = true, HotseatSeat = 3, HotseatSeats = { 2, 3, 5 },
	CivvisDecides = true }

local events = {}
local realPrint = print
print = function(line)
	if type(line) == "string" and line:find('"kind":"foreign_mission"', 1, true) then
		events[#events + 1] = line
	end
end

local turn = 70
Game = { GetLocalPlayer = function() return 3 end, GetCurrentGameTurn = function() return turn end }
local stands = { delegation = {}, embassy = {} }
Players = setmetatable({}, { __index = function(_, id)
	return {
		IsHuman = function() return id == 2 or id == 3 or id == 5 end,
		IsMajor = function() return true end,
		GetDiplomacy = function()
			return {
				HasDelegationAt = function(_, at) return at == 3 and stands.delegation[id] == true end,
				HasEmbassyAt = function(_, at) return at == 3 and stands.embassy[id] == true end,
			}
		end,
	}
end })
PlayerManager = { GetAliveMajorIDs = function() return { 0, 1, 2, 3, 4, 5 } end }
Locale = { Lookup = function(tag)
	if tag == "LOC_DIPLOMACY_EMBASSY_NOTIFICATION_MESSAGE_INITIAL" then return "Embassy Requested" end
	return tag
end }

local log, open, queued = {}, {}, false
local function said(entry) log[#log + 1] = entry end
local function logged(entry)
	local n = 0
	for _, row in ipairs(log) do if row == entry then n = n + 1 end end
	return n
end
DealManager = { HasPendingDeal = function() return false end, SendWorkingDeal = function() said("refused") end }
DiplomacyManager = {
	GetKeyName = function(v) return v end,
	HasQueuedSession = function() return queued end,
	FindOpenSessionID = function(_, other)
		for id, with in pairs(open) do if with == other then return id end end
		return nil
	end,
	IsSessionIDOpen = function(id) return open[id] ~= nil end,
	GetSessionInfo = function(id) return { FromPlayer = open[id] } end,
	AddResponse = function(id, pid, answer) said("answer:" .. id .. ":" .. pid .. ":" .. answer) end,
	CloseSession = function(id) said("close:" .. id); open[id] = nil end,
}

-- A note: what the shipped panel reads of one, and what activating it does.
local notes = {}
local TAG = { DIPLOMATIC_DELEGATION = "LOC_DIPLOMACY_SEND_DELEGATION_NOTIFICATION_MESSAGE_INITIAL",
	RESIDENT_EMBASSY = "Embassy Requested", MAKE_DEAL = "LOC_DIPLOMACY_MAKE_DEAL_NOTIFICATION_MESSAGE_INITIAL" }
local function add(id, kind, from, session)
	notes[id] = {
		GetTypeName = function() return "NOTIFICATION_DIPLOMACY_SESSION" end,
		GetMessage = function() return TAG[kind] end,
		Activate = function(_, byPlayer)
			said("activate:" .. id .. ":" .. tostring(byPlayer))
			if session == "throws" then error("no such note") end
			if session == nil then return end
			open[session] = from
			CivvisOnDiplomacyStatement(from, 3, { SessionID = session, StatementType = kind,
				Initiator = from, FromPlayer = from })
		end,
	}
end
NotificationTypes = { DIPLOMACY_SESSION = 91 }
NotificationManager = {
	GetList = function() local ids = {}; for id in pairs(notes) do ids[#ids + 1] = id end; return ids end,
	Find = function(_, id) return notes[id] end,
	FindType = function() return nil end,
}

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))
local trade, cfg = rawget(_G, "CivvisTrade"), CivvisControlConfig
local clock = 100
CivvisClock.now = function() return clock end

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		realPrint(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		realPrint(string.format("ok   %s = %s", name, tostring(got)))
	end
end
local function last(key)
	local line = events[#events] or ""
	return line:match('"' .. key .. '":"([^"]*)"') or line:match('"' .. key .. '":([^,}]*)')
end
local function fresh(t)
	turn, log, open, events, notes, queued = t, {}, {}, {}, {}, false
	trade.sessions = {}
	clock = clock + 100
end

-- Nothing waiting.
fresh(70)
check("no note, no hold", trade.missionHolds(70), false)

-- A delegation: opened, held, accepted by the screen, let go.
add(11, "DIPLOMATIC_DELEGATION", 0, 501)
check("the note is opened and the turn held", trade.missionHolds(70), true)
check("by the shipped panel's call", logged("activate:11:true"), 1)
check("the record says what it opened", last("mission"), "DIPLOMATIC_DELEGATION")
clock = clock + 1
check("held while the screen answers", trade.missionHolds(70), true)
check("opened once", logged("activate:11:true"), 1)
stands.delegation[0], open[501] = true, nil
check("let go once its session closes", trade.missionHolds(70), false)
check("closed", last("how"), "closed")
check("the rival is named", last("from"), "0")
check("and its mission stands", last("stands"), "true")
check("the agent added no answer of its own", logged("answer:501:3:POSITIVE"), 0)
check("the same note is not opened again", trade.missionHolds(70), false)
check("still once", logged("activate:11:true"), 1)

-- An embassy whose message comes as its text; a deal's note is left alone.
fresh(71)
add(12, "MAKE_DEAL", 4, 502)
add(13, "RESIDENT_EMBASSY", 1, 503)
add(14, "DIPLOMATIC_DELEGATION", 4, 504)
check("one at a time", trade.missionHolds(71), true)
check("the newest first", logged("activate:14:true"), 1)
check("only it", logged("activate:13:true"), 0)
open[504] = nil
check("then the next", trade.missionHolds(71), true)
check("the embassy", logged("activate:13:true"), 1)
open[503] = nil
check("and the turn may end", trade.missionHolds(71), false)
check("the deal was not opened", logged("activate:12:true"), 0)

-- A screen that never answers: our answer, then the close, then no more.
fresh(72)
stands.embassy = {}
add(15, "RESIDENT_EMBASSY", 1, 505)
check("held", trade.missionHolds(72), true)
clock = clock + 3.9
check("the screen has its time", trade.missionHolds(72), true)
check("no answer yet", logged("answer:505:3:POSITIVE"), 0)
clock = clock + 0.2
check("still held", trade.missionHolds(72), true)
check("answered as the shipped button does", logged("answer:505:3:POSITIVE"), 1)
clock = clock + 1
trade.missionHolds(72)
check("answered once", logged("answer:505:3:POSITIVE"), 1)
clock = clock + 2
check("the hold ends", trade.missionHolds(72), false)
check("with the session closed", logged("close:505"), 1)
check("and says so", last("how"), "limit")

-- A note that opens nothing, and one that cannot be opened.
fresh(73)
add(16, "DIPLOMATIC_DELEGATION", 4, nil)
check("held for its session", trade.missionHolds(73), true)
clock = clock + 2.1
check("let go when none comes", trade.missionHolds(73), false)
check("never opened", last("how"), "never_opened")
fresh(74)
add(17, "DIPLOMATIC_DELEGATION", 4, "throws")
check("a refused activation holds nothing", trade.missionHolds(74), false)
check("and is recorded", last("activated"), "false")

-- Never beside a session of ours, one the engine has open, or a queued one.
fresh(75)
add(18, "DIPLOMATIC_DELEGATION", 4, 508)
trade.sessions = { [1] = { turn = 75 } }
check("our own session first", trade.missionHolds(75), false)
trade.sessions = {}
open[900] = 1
check("any open session first", trade.missionHolds(75), false)
open[900], queued = nil, true
check("a queued one first", trade.missionHolds(75), false)
check("nothing opened", logged("activate:18:true"), 0)
queued = false
check("then the visit", trade.missionHolds(75), true)

-- The turn is over under an open visit: forgotten, not carried on.
turn = 76
check("a new turn does not wait for it", trade.missionPending(76), false)
check("recorded", last("how"), "clock_or_turn")

-- The net for orphaned sessions leaves an open visit alone.
fresh(77)
add(19, "DIPLOMATIC_DELEGATION", 4, 509)
trade.missionHolds(77)
CivvisQueue.endTurnWait = { turn = 77, first = clock - 60, requests = 9 }
trade.answerOrphanSessions(77)
check("the open visit is not refused", logged("refused"), 0)
check("nor closed", logged("close:509"), 0)

-- At most four a turn.
fresh(78)
for i = 1, 6 do add(20 + i, "DIPLOMATIC_DELEGATION", 4, 600 + i) end
for _ = 1, 12 do trade.missionHolds(78); for i = 1, 6 do open[600 + i] = nil end end
local n = 0
for i = 1, 6 do n = n + logged("activate:" .. (20 + i) .. ":true") end
check("four a turn", n, 4)

-- Switched off, a stand-in, and a single-player game.
fresh(79)
add(31, "DIPLOMATIC_DELEGATION", 4, 701)
cfg.OpenForeignMissions = false
check("switched off", trade.missionHolds(79), false)
cfg.OpenForeignMissions = nil
cfg.CivvisDecides = false
check("a stand-in", trade.missionHolds(79), false)
cfg.CivvisDecides, cfg.Hotseat = true, nil
check("a single-player game", trade.missionHolds(79), false)
cfg.Hotseat, cfg.SoloSeat = true, true
check("a Single Player rival", trade.missionHolds(79), false)
cfg.SoloSeat = nil
check("nothing opened", logged("activate:31:true"), 0)

-- The end turn itself waits for the visit.
UI.HasSentTurnComplete = function() return false end
check("the end turn waits", CivvisQueue.requestEndTurn(79), false)
check("while the visit is open", logged("activate:31:true"), 1)

-- Series 6 Game 3 lost Civ VI 0.12 s after a delegation was let in 0.27 s behind a
-- walk (2026-12-31, t104). A visit waits until the core rests, for two seconds at
-- most, and a note left standing is opened the next turn.
UI = setmetatable({}, { __index = function() return function() return false end end })
UI.IsGameCoreBusy, UI.IsProcessingMessages = function() return false end, function() return false end
for _, why in ipairs({ "IsGameCoreBusy", "IsProcessingMessages" }) do
	fresh(80); add(40, "DIPLOMATIC_DELEGATION", 0, 900)
	local idle = UI[why]
	UI[why] = function() return true end
	check(why .. ": the turn waits", trade.missionHolds(80), true)
	clock = clock + 1
	check(why .. ": and still", trade.missionHolds(80), true)
	check(why .. ": nothing opened", logged("activate:40:true"), 0)
	UI[why] = function() return false end
	check(why .. ": at rest it is let in", trade.missionHolds(80), true)
	check(why .. ": once", logged("activate:40:true"), 1)
	open = {}; trade.missionHolds(80)
	UI[why] = idle
	trade.mission.tried = {}; trade.mission.turn = nil; trade.mission.busyTurn = nil
end
fresh(81); add(41, "DIPLOMATIC_DELEGATION", 0, 901)
UI.IsGameCoreBusy = function() return true end
trade.missionHolds(81); clock = clock + trade.OPEN_WAIT_SECONDS + 0.01
check("a core that never rests: the turn may end", trade.missionHolds(81), false)
check("with the note untouched", logged("activate:41:true"), 0)
turn = 82
for _ = 1, trade.OPEN_MISSION_ASKS do trade.missionHolds(82) end
check("nor for ever when the clock stands", trade.missionHolds(82), false)
UI.IsGameCoreBusy = function() return false end
turn = 83
check("the next turn lets it in", trade.missionHolds(83), true)
check("the same note", logged("activate:41:true"), 1)
open = {}; trade.missionHolds(83)
fresh(84); add(42, "DIPLOMATIC_DELEGATION", 0, 902); CivvisQueue.unitOrderAt = clock
check("behind a walk: the turn waits", trade.missionHolds(84), true)
check("and nothing is opened", logged("activate:42:true"), 0)
clock = clock + 0.2
trade.missionHolds(84)
check("0.2 s behind it: let in", logged("activate:42:true"), 1)

if failures > 0 then error(failures .. " failed") end
realPrint("all passed")
