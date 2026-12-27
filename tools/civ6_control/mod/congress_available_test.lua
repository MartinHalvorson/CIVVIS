-- Offline regression for `wc_available`: the special sessions this seat could
-- call, read from the list the shipped "Available Proposals" tab shows. The
-- record is read-only, and one line per change of that list. This loads the
-- actual agent and drives `CivvisCongressAvailable` against a recorded host.
--
-- Run: lua5.1 tools/civ6_control/mod/congress_available_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end

setmetatable(_G, { __index = function(_, key)
	if key == "CivvisCongressAvailable" then return rawget(_G, key) end
	return stub()
end })

local logs = {}
Automation = { Log = function(line) logs[#logs + 1] = line end }
UI = { DataError = function() end }
CivvisControlConfig = { Play = true, VictoryLane = "diplomatic" }

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))
local read = rawget(_G, "CivvisCongressAvailable")
assert(type(read) == "function", "CivvisControlAgent.lua did not export CivvisCongressAvailable")

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", name, tostring(got)))
	end
end

local PID = 0
local requests = 0
UI.RequestPlayerOperation = function() requests = requests + 1 end
PlayerOperations = {
	WORLD_CONGRESS_DISCUSSION_SELECTION = 11,
	PARAM_OTHER_PLAYER = 24, PARAM_DISCUSSION_TYPE = 25,
}
Players = { [PID] = { GetFavor = function() return 81 end } }
GameInfo = { ProposalBlockers = {
	[7] = { ProposalBlockerType = "WC_PROPOSAL_BLOCKER_CONGRESS_LOCKOUT" } } }

local open = nil
Game = { GetWorldCongress = function()
	return { GetEmergencies = function(_, pid)
		check("asks for our own list", pid, PID)
		return open
	end }
end }

local function lines()
	local found = {}
	for _, line in ipairs(logs) do
		if line:find('"wc_available"', 1, true) then found[#found + 1] = line end
	end
	return found
end
local function has(line, text)
	return line ~= nil and line:find(text, 1, true) ~= nil
end

-- 1. Nothing on offer, in each shape the host has for it: no line.
for _, empty in ipairs({ false, {}, { Proposals = {} },
		{ Proposals = { [3] = { ProposalsOfType = {}, FavorCost = 30 } } } }) do
	open = empty or nil
	read(PID, 40)
end
check("an empty list is not logged", #lines(), 0)

-- 2. Our own Aid Request, and an Emergency against the rival who took a city.
local aid = { TypeName = "WC_EMERGENCY_REQUEST_AID", Type = 421, Target = PID }
open = { Proposals = {
	[3] = { ProposalsOfType = { aid }, FavorCost = 30 },
	[4] = { ProposalsOfType = { { TypeName = "WC_EMERGENCY_MILITARY", Target = 4 } }, FavorCost = 30 },
} }
check("opening price", read(PID, 121), 30)
check("a new list is logged once", #lines(), 1)
local line = lines()[1]
check("the turn", has(line, '"turn":121'), true)
check("the aid request", has(line, '"WC_EMERGENCY_REQUEST_AID"'), true)
check("the emergency", has(line, '"WC_EMERGENCY_MILITARY"'), true)
check("what it costs", has(line, '"cost":30'), true)
check("what we hold", has(line, '"favor":81'), true)
check("the one about us says so", has(line, '"ours":true'), true)
check("the other does not", has(line, '"ours":false'), true)

-- 3. The same list on the next turn is silent; a lockout is a change.
check("an unchanged offer is still available", read(PID, 122), 30)
check("no change, no line", #lines(), 1)
aid.Disabled, aid.ProposalBlockerType = true, 7
check("a lockout removes the price", read(PID, 123), nil)
check("a lockout is logged", #lines(), 2)
check("by name", has(lines()[2], '"WC_PROPOSAL_BLOCKER_CONGRESS_LOCKOUT"'), true)

-- 4. The list closing is logged too, once.
open = { Proposals = {} }
read(PID, 124)
read(PID, 125)
check("the close is logged once", #lines(), 3)
check("with its turn", has(lines()[3], '"turn":124'), true)

-- 4b. The host marks a proposal nothing blocks with -1, which is no row of the
-- table. That is no blocker, as on the shipped tab, and not an error: before
-- this it raised on every read (civvis-20261223T170821Z t61, 10 times by t70).
aid.Disabled, aid.ProposalBlockerType = false, -1
open = { Proposals = { [3] = { ProposalsOfType = { aid }, FavorCost = 30 } } }
check("minus one is no blocker", read(PID, 126), 30)
check("an unblocked proposal is logged", #lines(), 4)
check("with no blocker", has(lines()[4], '"blocker"'), false)
local errors = 0
for _, line in ipairs(logs) do
	if line:find('"agent_error"', 1, true) then errors = errors + 1 end
end
check("and raises nothing", errors, 0)

-- 5. Reading the list cannot spend Favor.
check("no operation was sent", requests, 0)

-- 6. The per-turn export calls it behind a guard, before the outcome read.
do
	local handle = assert(io.open(here .. "/CivvisControlAgent.lua", "r"))
	local source = handle:read("*a")
	handle:close()
	local callAt = source:find("and try(function() return CivvisCongressAvailable(pid, turn); end, nil) or nil", 1, true)
	local outcomeAt = source:find('emit("wc_outcome"', 1, true)
	check("the export calls it", callAt ~= nil, true)
	check("before the outcome", callAt ~= nil and outcomeAt ~= nil and callAt < outcomeAt, true)
end

-- 7. The menu, account and turn may have changed since the planner read them.
local applyOrder = assert(rawget(_G, "CivvisApplyOrder"))
local function request(pid, turn, verb)
	return applyOrder(Players[pid], pid, { kind = "request_aid", verb = verb }, turn)
end
local verb = aid.TypeName
local turn, favor = 126, 30
Game.GetCurrentGameTurn = function() return turn end
Players[PID].GetFavor = function() return favor end
local captured = {}
UI.RequestPlayerOperation = function(pid, op, data)
	requests = requests + 1
	captured = {pid, op, data}
end
check("observer cannot act", request(PID, turn, verb), false)
CivvisControlConfig.CivvisDecides = true
PlayerOperations.PARAM_DISCUSSION_TYPE = nil
check("no discussion parameter means no offer", read(PID, turn), nil)
check("no discussion parameter means no submission", request(PID, turn, verb), false)
PlayerOperations.PARAM_DISCUSSION_TYPE = 25
aid.Type = -1
check("unknown host discussion", read(PID, turn), nil)
aid.Type = verb
check("literal discussion type", read(PID, turn), 30)
aid.Type = 421
CivvisControlConfig.Play = false
check("no order in read-only mode", read(PID, turn), nil)
CivvisControlConfig.Play = true
check("late order", request(PID, turn - 1, verb), false)
check("hostile emergency", request(PID, turn, "WC_EMERGENCY_MILITARY"), false)
aid.Target = 2
check("another player's emergency", request(PID, turn, verb), false)
aid.Target = PID
aid.TypeName = "WC_EMERGENCY_MILITARY"
check("same target but no aid", request(PID, turn, verb), false)
aid.TypeName = verb
aid.Disabled = true
check("disabled since reading", request(PID, turn, verb), false)
aid.Disabled, aid.ProposalBlockerType = false, 7
check("blocked since reading", request(PID, turn, verb), false)
aid.ProposalBlockerType = -1
open.Proposals[3].FavorCost = 31
check("different price", request(PID, turn, verb), false)
open.Proposals[3].FavorCost = 30
favor = 29
check("spent elsewhere", request(PID, turn, verb), false)
favor = 30
check("none sent", requests, 0)
check("request at exact price", request(PID, turn, verb), true)
check("requesting player", captured[1], PID)
check("selection operation", captured[2], 11)
check("target is ourselves", captured[3][24], PID)
check("host discussion id", captured[3][25], 421)
check("same order suppressed", request(PID, turn, verb), false)
check("offer suppressed on same turn", read(PID, turn), nil)
check("only one submission", requests, 1)
turn = turn + 1
UI.RequestPlayerOperation = function() return false end
local ok, reason = request(PID, turn, verb)
check("explicit refusal", ok, false)
check("submission failure reported", reason, "request_aid_refused")

if failures > 0 then
	print(string.format("%d FAILED", failures))
	os.exit(1)
end
print("all congress available checks passed")
