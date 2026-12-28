-- One unattended seat, one UI context, and a real event ledger. A pending
-- diplomacy session can outlive the last request to finish a turn.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local turn, seat, now = 39, 0, 2
local hidden, queued, other, active, popup, fading = true, false, nil, false, false, false
local asked, ended, closes, nextID, held = nil, nil, 0, 456, nil
local logs = {}
Game = {
	GetLocalPlayer = function() return seat end,
	GetCurrentGameTurn = function() return turn end,
	GetCurrentTurnSegment = function() return 1 end,
}
PlayerManager = { GetAliveMajorIDs = function() return { 0, 1 } end }
DiplomacyManager = {
	HasQueuedSession = function() return queued end,
	FindOpenSessionID = function() return other end,
	IsSessionIDOpen = function() return active end,
}
ContextPtr = {
	GetID = function() return "DiplomacyActionView" end,
	IsHidden = function() return hidden end,
	SetUpdate = function() end,
}
Controls = { BlackFadeAnim = { IsStopped = function() return not fading end } }
m_PopupDialog = { IsOpen = function() return popup end }
include = function() end
ExposedMembers = {}
Automation = { Log = function(line) logs[#logs+1] = line end }
Events = { DiplomacySessionClosed = { Add = function(fn) ended = fn end } }
LuaEvents = {
	CivvisDealSession = { Add = function() end },
	CivvisLabCheckView = setmetatable({ Add = function(fn) asked = fn end },
		{ __call = function(_, ...) return asked(...) end }),
}
UI = {
	GetElapsedTime = function() return now end,
	ReferenceCurrentEvent = function() nextID = nextID + 1 return nextID end,
	ReleaseEventID = function(id) assert(id == held) end,
}
function Close()
	closes = closes + 1
	UI.ReleaseEventID(held)
end

local function loadScreen(opted, hotseat, driven)
	CivvisControlConfig = { LabSeatHandoff = opted, Hotseat = hotseat, CivvisDecides = driven, DialogueSeconds = 2 }
	assert(loadfile(here .. "/CivvisControlAutoClose.lua"))()
end
loadScreen(false, false, true)
loadScreen(true, true, true)
loadScreen(true, false, false)
assert(not asked and not ended, "the check is exclusive to a native lab seat")
loadScreen(true, false, true)
assert(asked and ended)
held = UI.ReferenceCurrentEvent()
local ledger = ExposedMembers.CivvisEventLocks
local function request() asked(held, turn) end
local function heldOpen()
	assert(ledger.count == 1 and ledger.held[held] and closes == 0)
end
asked(held, turn-1)
asked(held+1, turn)
hidden = false; request(); hidden = true
ExposedMembers.CivvisOperatorHold = true; request(); ExposedMembers.CivvisOperatorHold = false
popup = true; request(); popup = false
fading = true; request(); fading = false
queued = true; request(); queued = false
other = 0; request(); other = nil
ledger.overflow = 1; request(); ledger.overflow = 0
ledger.count = 2; request(); ledger.count = 1
local lock = ledger.held[held]
lock.ctx = "Other"; request(); lock.ctx = "DiplomacyActionView"
lock.turn = 38; request(); lock.turn = turn
local lookup = DiplomacyManager.FindOpenSessionID
DiplomacyManager.FindOpenSessionID = function() error("lookup unavailable") end
request()
DiplomacyManager.FindOpenSessionID = lookup
heldOpen()
local function pending()
	ms_ActiveSessionID, active = 7, true
	request()
	active = false
end
pending(); ended(6); heldOpen()
seat = 1; ended(7); seat = 0
pending(); turn = 40; ended(7); turn = 39
pending(); hidden = false; ended(7); hidden = true
pending(); other = 8; ended(7); other = nil
pending(); lock.at = lock.at + 1; ended(7)
pending(); active = true; ended(7); active = false
heldOpen()
pending()
ended(7)
ended(7)
assert(ledger.count == 0 and closes == 1, "one completed session releases its own view once")
assert(logs[#logs]:find('"released":true', 1, true))

-- Exercise the sending side against the same listener. The normal stub UI
-- table is local to this agent and shares only the test ledger and events.
local stub = {}
setmetatable(stub, { __index = function() return stub end, __call = function() return stub end })
local viewEnded = ended
local agent = setmetatable({}, { __index = function(_, k) return _G[k] or stub end })
agent._G = agent
agent.print = function() end
agent.CivvisQueue = nil
agent.CivvisControlConfig = { CivvisDecides = true, RunTag = "private" }
agent.GameInfo = stub
local code = assert(loadfile(here .. "/CivvisControlAgent.lua"))
setfenv(code, agent)()
local queue = assert(rawget(agent, "CivvisQueue"))
held = UI.ReferenceCurrentEvent()
ms_ActiveSessionID = nil
assert(not queue.waitForLabView(turn))
agent.CivvisControlConfig.LabSeatHandoff = true
assert(queue.waitForLabView(turn) and queue.endTurnRetryTurn == turn)
now = now + 0.5
assert(queue.waitForLabView(turn) and closes == 1)
now = now + 0.2
assert(queue.waitForLabView(turn))
assert(ledger.count == 0 and closes == 2 and not queue.waitForLabView(turn))
held = UI.ReferenceCurrentEvent()
for _ = 1, 80 do assert(queue.waitForLabView(turn)) end
assert(not queue.waitForLabView(turn) and closes == 2, "a frozen clock cannot delay End Turn indefinitely")

-- A project finished as an accepted trade closed on turn 164. The
-- shorter-lived popup may be holding a second reference at End Turn.
local project = held + 1
ledger.held[project] = { ctx = "ProjectBuiltPopup", turn = turn }
ledger.count = 2
queue.labView = nil
assert(queue.waitForLabView(turn), "wait for the project popup before ending the turn")
now = now + 0.7
assert(queue.waitForLabView(turn) and closes == 2 and ledger.count == 2)
ledger.held[project] = nil
ledger.count = 1
assert(queue.waitForLabView(turn) and closes == 3 and ledger.count == 0,
	"only the owner of the final reference can close its own view")
assert(not queue.waitForLabView(turn))

-- A mixed ledger, a stale popup or two leaders do not identify this case.
held = UI.ReferenceCurrentEvent()
for _,extra in ipairs({
	{ ctx = "ProjectBuiltPopup", turn = turn - 1 },
	{ ctx = "DiplomacyActionView", turn = turn },
	{ ctx = "Other", turn = turn },
}) do
	ledger.count, ledger.held[held + 1] = 2, extra
	assert(not queue.waitForLabView(turn) and closes == 3)
end
ledger.held[held + 1] = { ctx = "ProjectBuiltPopup", turn = turn }
assert(queue.waitForLabView(turn))
now = now + 1.4
assert(not queue.waitForLabView(turn) and closes == 3 and ledger.count == 2,
	"a project popup cannot extend the bounded wait")
-- A second view took a reference after the last request, 0.19 seconds
-- before LocalPlayerTurnEnd on turn 70. There is no further End Turn poll.
local function ending()
	queue.endTurnWait = { turn = turn, first = now - 0.19, last = now - 0.19, requests = 1, forced = 0 }
	queue.endTurnRetryTurn = nil
	queue.onLocalTurnEnd()
	assert(queue.endTurnRetryTurn == nil, "a completed turn must stay closed")
end
ending()
assert(ledger.count == 2 and closes == 3, "do not close over the project popup")
ledger.held[held + 1] = nil
ledger.count = 1
queue.labView = nil
agent.CivvisControlConfig.LabSeatHandoff = false
ending()
agent.CivvisControlConfig.LabSeatHandoff = true
hidden = false
ending()
hidden = true
ExposedMembers.CivvisSoloOpen = { borrowed = true }
ending()
ExposedMembers.CivvisSoloOpen = nil
assert(closes == 3 and ledger.count == 1, "do not touch a person, a visible screen or a borrowed seat")
ending()
assert(closes == 4 and ledger.count == 0, "a late hidden view keeps the rival from opening its turn")
held = UI.ReferenceCurrentEvent()
queue.onLocalTurnEnd()
assert(closes == 4 and ledger.count == 1, "duplicate notification did not open a new handoff")
ms_ActiveSessionID, active = 7, true
ending()
assert(closes == 4 and ledger.count == 1)
active = false
viewEnded(7)
assert(closes == 5 and ledger.count == 0, "an active reply must finish first")
print("native lab diplomacy handoff passed")
