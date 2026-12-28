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
local agent = setmetatable({}, { __index = function(_, k) return _G[k] or stub end })
agent._G = agent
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
print("native lab diplomacy handoff passed")
