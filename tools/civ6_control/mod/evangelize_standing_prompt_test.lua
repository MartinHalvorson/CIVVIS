-- An Apostle refused while ENDTURN_BLOCKING_BELIEF stands answers that prompt.
--
-- `civvis-t12-20261213T035308Z`: an evangelize that never landed left the
-- belief selection open, the host started no further evangelize, and 200
-- `cannot_evangelize_BELIEF_MOSQUE` refusals over 68 turns kept the religion
-- without a worship belief. This exercises the actual EVANGELIZE_BELIEF order
-- block and the actual blocker answer from CivvisControlAgent.lua.
CivvisK = CivvisK or { guard = function(fn) pcall(fn) end, attempt = function(fn) return (pcall(fn)) end }
local here = arg[0]:match("(.*)/[^/]*$") or "."
local f = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = f:read("*a"); f:close()
local block = assert(source:match(
	'(local beliefName = string%.match%(tostring%(verb%), "%^EVANGELIZE_BELIEF:%(%.%+%)%$"%);.-return true, "EVANGELIZE_BELIEF:" %.%. resolved;\n\t\tend)'),
	"the EVANGELIZE_BELIEF order block moved")
local blocker = assert(source:match(
	"(local function answerBlocker.-)%s+%-%- A CIVVIS pass is a complete decision for the mirrored state"),
	"answerBlocker's religion branches moved")

local mosque = {Index=11, Hash=201, BeliefType="BELIEF_MOSQUE"}
local calls, emitted, started, taken, standing = {}, {}, false, false, nil
local api = {GetReligionTypeCreated=function() return 3 end}
local player = {GetReligion=function() return api end}
local env = setmetatable({
	player=player, pid=0, unit={}, subject=5242881, turn=100, verb="EVANGELIZE_BELIEF:BELIEF_MOSQUE",
	try=function(fn, fallback) local ok, value=pcall(fn); if ok then return value end; return fallback end,
	Game={GetReligion=function() return {IsInSomeReligion=function() return taken end} end},
	GameInfo={Beliefs={}},
	resolveType=function(_, name) if name=="BELIEF_MOSQUE" then return mosque, name end end,
	OP={UNITOPERATION_EVANGELIZE_BELIEF=301},
	operate=function(_, hash) calls[#calls+1]={operate=hash}; return started end,
	CivvisPromptStands=function(_, name) return standing=="belief" and name=="ENDTURN_BLOCKING_BELIEF" end,
	blockerName=function(id) if id=="belief" then return "ENDTURN_BLOCKING_BELIEF" end; return tostring(id) end,
	emit=function(kind, payload) emitted[#emitted+1]={kind=kind, payload=payload} end,
	PlayerOperations={PARAM_BELIEF_TYPE="belief", PARAM_INSERT_MODE="insert", VALUE_EXCLUSIVE=1, ADD_BELIEF="add_belief"},
	UI={RequestPlayerOperation=function(_, op, params) calls[#calls+1]={op=op, params=params} end},
}, {__index=_G})
local function compile(text) local fn=assert(loadstring(text)); setfenv(fn, env); return fn end
local order = compile(block)
local answer = compile(blocker .. "\nend\nreturn answerBlocker")()

-- No standing prompt: a refused operation is still refused, and nothing is held.
local ok, why = order()
assert(not ok and why=="cannot_evangelize_BELIEF_MOSQUE", tostring(why))
assert(env.pendingReligionChoice==nil and #emitted==0)

-- The prompt stands: the choice is held for it and said so.
calls, standing = {}, "belief"
ok, why = order()
assert(ok and why=="EVANGELIZE_BELIEF:BELIEF_MOSQUE", tostring(why))
local pending = assert(env.pendingReligionChoice, "the standing prompt holds the choice")
assert(pending.mode=="evangelize" and pending.belief=="BELIEF_MOSQUE" and pending.belief_hash==201)
assert(pending.unit==5242881 and pending.turn==100 and pending.add_requested==false)
assert(#emitted==1 and emitted[1].kind=="evangelize_standing_prompt")
assert(emitted[1].payload.belief=="BELIEF_MOSQUE" and emitted[1].payload.unit==5242881)

-- The blocker answer supplies exactly that belief, once.
assert(answer(player, 0, "belief", 100, false)=="evangelize_belief")
local add = calls[#calls]
assert(add.op=="add_belief" and add.params.belief==201 and add.params.insert==1)
assert(pending.add_requested==true)
local count = #calls
assert(answer(player, 0, "belief", 100, false)=="civvis_complete" and #calls==count)

-- A second Apostle that turn waits on the held choice.
ok, why = order()
assert(not ok and why=="religion_choice_pending")

-- A taken belief is refused before the prompt is read.
env.pendingReligionChoice, emitted, taken = nil, {}, true
ok, why = order()
assert(not ok and why=="taken_BELIEF_MOSQUE" and env.pendingReligionChoice==nil and #emitted==0)

-- A started operation keeps its own path: no standing-prompt note.
taken, standing, started = false, nil, true
ok, why = order()
assert(ok and why=="EVANGELIZE_BELIEF:BELIEF_MOSQUE" and #emitted==0)
assert(env.pendingReligionChoice and env.pendingReligionChoice.add_requested==false)

print("evangelize_standing_prompt_test: ok")
