-- Exercise the chooser readback with the shipped GameInfo iterator shape.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local helper = assert(source:match("%-%- BEGIN pantheon choice menu(.-)%-%- END pantheon choice menu"))
assert(source:find("taken_pantheons = CivvisReligionState.takenPantheons(pantheon)", 1, true))
local function row(i, name, class)
    return {Index=i, Hash=i+500, BeliefType="BELIEF_"..name,
        BeliefClassType=class or "BELIEF_CLASS_PANTHEON"}
end
local rows = {
    row(1, "RELIGIOUS_SETTLEMENTS"), row(2, "TITHE", "BELIEF_CLASS_FOUNDER"),
    row(3, "DIVINE_SPARK"), row(4, "FERTILITY_RITES"), row(5, "GOD_OF_THE_SEA")
}
local engine = {}
local reads = 0
local env = setmetatable({
    CivvisReligionState = {},
    Game = {GetReligion = function() reads=reads+1; return engine end},
    GameInfo = {Beliefs = function()
        local index = 0
        return function() index=index+1; return rows[index] end
    end},
    try = function(fn) local ok, value=pcall(fn); if ok then return value end end,
}, {__index=_G})
local fn = assert(loadstring(helper)); setfenv(fn, env); fn()
local read = env.CivvisReligionState.takenPantheons
assert(read("BELIEF_DIVINE_SPARK") == nil and reads == 0)
assert(read(nil) == nil) -- no API
engine.IsInSomePantheon = function(_, i)
    if i == 5 then error("unavailable") end
    return i == 1 or i == 2
end
engine.IsInSomeReligion = function(_, i) return i == 4 end
local taken = read(nil)
assert(#taken == 2)
assert(taken[1] == "BELIEF_FERTILITY_RITES" and taken[2] == "BELIEF_RELIGIOUS_SETTLEMENTS")
engine.IsInSomeReligion = nil
taken = read(nil)
assert(#taken == 1 and taken[1] == "BELIEF_RELIGIOUS_SETTLEMENTS")
engine.IsInSomePantheon = function() return false end
assert(read(nil) == nil)
print("ok: pantheon chooser availability")
