-- Exercise the native tick's guard before the first blocker mutation.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"));
local source = file:read("*a"); file:close()
local first = assert(source:find("-- A deal can own End Turn", 1, true))
local last = assert(source:find("congressBallotPending = name", first, true))
local pump, initialHold, failRead, releaseOnPump, parks = 0, true, false, false, 0
local env = {
    cfg = {CivvisDecides=true},
    UNIT_BLOCKERS = {ENDTURN_BLOCKING_UNITS=true},
    try = function(fn, fallback) local ok,v=pcall(fn); if ok then return v end; return fallback end,
    CivvisTrade = {
        answerOrphanSessions=function(turn)
            assert(turn==215); pump=pump+1
            if releaseOnPump then initialHold=false end
        end,
        holdsEndTurn=function(turn)
            assert(turn==215)
            if failRead then error("unavailable native reading") end
            return initialHold
        end,
    },
    park=function() parks=parks+1 end,
}
local guard = assert(loadstring("return function(turn, name)\n" ..
    source:sub(first, last-1) .. "\npark()\nend"))
setfenv(guard, env)
local tick = guard()
for _=1,311 do tick(215, "ENDTURN_BLOCKING_UNITS") end
assert(pump==311 and parks==0, "replies still pump without rescanning the units")
releaseOnPump=true
tick(215, "ENDTURN_BLOCKING_UNITS")
assert(pump==312 and parks==1, "the first handler after release performs the repair")

releaseOnPump=false; initialHold=true
tick(215, "ENDTURN_BLOCKING_RESEARCH")
assert(pump==312 and parks==2, "another blocker is not gated")
env.cfg.CivvisDecides=false
tick(215, "ENDTURN_BLOCKING_UNITS")
assert(pump==312 and parks==3, "the legacy controller is unchanged")

env.cfg.CivvisDecides=true; failRead=true
tick(215, "ENDTURN_BLOCKING_UNITS")
assert(pump==313 and parks==4, "unavailable native state cannot suppress recovery")
print("unit-blocker repairs wait for native deal replies and resume on release")
