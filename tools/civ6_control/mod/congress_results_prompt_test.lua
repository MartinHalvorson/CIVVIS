-- The World Congress results notice is read, and a chosen belief does not wait
-- for its prompt to be the first in line.
--
-- `single-20261224T165033Z` seat 1: the notice stood first on every turn from
-- t52, two Apostles' beliefs were never sent, and the religion got its next
-- belief at t88 instead of t71. This runs the actual functions from
-- CivvisControlAgent.lua.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local f = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = f:read("*a"); f:close()
local names = assert(source:match("(local function blockerName%(id%).-\nend)\n"), "blockerName moved")
local helpers = assert(source:match(
	"(local function dismissBlocker%(pid, blocker%).-)\nlocal turnsPlayed = 0;"), "dismissBlocker moved")
local answer = assert(source:match(
	"(local function answerBlocker.-)%s+%-%- A CIVVIS pass is a complete decision for the mirrored state"),
	"answerBlocker's religion branches moved")
-- The pass that ends the turn reads the notice first, then sends the belief.
assert(source:find("blocker = CivvisSeeCongressResults%(pid, turn, blocker%);%s+"
	.. "CivvisSendChosenBelief%(player, pid, turn%);"), "the end-of-turn pass no longer calls them")

local RESULTS, UNITS, BELIEF = -138271579, 11, 12
local queue, sent, emitted, sticky = {}, {}, {}, false
local env = setmetatable({
	CivvisK={attempt=function(fn) return (pcall(fn)) end, guard=function(fn) pcall(fn) end},
	try=function(fn, fallback) local ok, value=pcall(fn); if ok then return value end; return fallback end,
	emit=function(kind, payload) emitted[#emitted+1]={kind=kind, payload=payload} end,
	currentBlocker=function() return queue[1] end,
	EndTurnBlockingTypes={ENDTURN_BLOCKING_UNITS=UNITS, ENDTURN_BLOCKING_BELIEF=BELIEF},
	PlayerOperations={PARAM_BELIEF_TYPE="belief", PARAM_INSERT_MODE="insert", VALUE_EXCLUSIVE=1,
		ADD_BELIEF="add_belief", WORLD_CONGRESS_LOOKED_AT_AVAILABLE="looked_at"},
	UI={RequestPlayerOperation=function(pid, op, params) sent[#sent+1]={pid=pid, op=op, params=params} end},
	NotificationManager={
		FindEndTurnBlocking=function(blocker, pid)
			for _, b in ipairs(queue) do
				if b==blocker then return {GetPlayerID=function() return pid end, GetID=function() return b end} end
			end
		end,
		Dismiss=function(_, id)
			if sticky then return end
			for i, b in ipairs(queue) do if b==id then table.remove(queue, i); return end end
		end,
	},
}, {__index=_G})
local chunk = assert(loadstring("local blockerNames;\n" .. names .. "\n" .. answer .. "\nend\n" .. helpers
	.. "\nreturn blockerName"))
setfenv(chunk, env)
local blockerName = chunk()

-- The number Civ reports is the results notice; listed prompts keep their names.
assert(blockerName(RESULTS)=="ENDTURN_BLOCKING_WORLD_CONGRESS_RESULTS")
assert(blockerName(UNITS)=="ENDTURN_BLOCKING_UNITS" and blockerName(77)=="77")

-- Another prompt first, or none: nothing is asked of the game.
assert(env.CivvisSeeCongressResults(1, 60, UNITS)==UNITS and env.CivvisSeeCongressResults(1, 60, nil)==nil)
assert(#sent==0 and #emitted==0)

-- The notice first: looked at for this seat, dismissed, and the next one stands first.
queue = {RESULTS, UNITS, BELIEF}
assert(env.CivvisSeeCongressResults(1, 60, queue[1])==UNITS)
assert(#sent==1 and sent[1].op=="looked_at" and sent[1].pid==1 and #queue==2)
assert(#emitted==1 and emitted[1].kind=="congress_results_seen" and emitted[1].payload.dismissed==true)
assert(emitted[1].payload.next=="ENDTURN_BLOCKING_UNITS")

-- A notice that will not go is tried three times a turn, reported once, and tried again next turn.
queue, sent, emitted, sticky = {RESULTS}, {}, {}, true
for _ = 1, 6 do assert(env.CivvisSeeCongressResults(1, 61, queue[1])==RESULTS) end
assert(#sent==3 and #emitted==1)
env.CivvisSeeCongressResults(1, 62, queue[1])
assert(#sent==4 and #emitted==2)
sticky = false

-- No belief chosen, or its prompt not open yet: nothing is sent.
queue, sent = {UNITS}, {}
assert(env.CivvisSendChosenBelief({}, 1, 63)==nil and #sent==0)
env.pendingReligionChoice = {mode="evangelize", belief_hash=201, add_requested=false}
assert(env.CivvisSendChosenBelief({}, 1, 63)==nil and #sent==0)

-- The prompt is open behind the units': the chosen belief goes out, once.
queue = {UNITS, BELIEF}
assert(env.CivvisSendChosenBelief({}, 1, 63)=="evangelize_belief")
assert(#sent==1 and sent[1].op=="add_belief" and sent[1].params.belief==201 and sent[1].params.insert==1)
assert(env.CivvisSendChosenBelief({}, 1, 63)==nil and #sent==1)

-- A religion being founded keeps its own path.
env.pendingReligionChoice = {mode="found", belief_hash=201}
assert(env.CivvisSendChosenBelief({}, 1, 63)==nil and #sent==1)

print("congress_results_prompt_test: ok")
