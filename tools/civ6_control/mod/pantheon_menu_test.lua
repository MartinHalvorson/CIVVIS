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

-- The order itself: only what the chooser lists is asked for. What a mod moved or
-- deleted joins the taken ones on the next board, with the rest of its new class.
local order = assert(source:match('\n(\tif kind == "pantheon" then\n.-\n\tend)\n'))
rows[3].BeliefClassType = "BELIEF_CLASS_CP_DISABLED"                 -- Divine Spark, moved by a mod
rows[#rows+1] = row(6, "DESERT_FOLKLORE", "BELIEF_CLASS_CP_DISABLED") -- with this one
table.remove(rows, 4)                                                -- Fertility Rites, deleted by one
rows[#rows+1] = row(7, "SEA_WITH_WINE", "BELIEF_CLASS_CP_COMBO")     -- a mod's own, never asked for
local byName = {}
for _, it in ipairs(rows) do byName[it.BeliefType] = it end
local mine, asked = -1, {}
engine.IsInSomePantheon = function(_, i) return i == 1 end
env.kind, env.pid = "pantheon", 2
env.player = {GetReligion = function() return {GetPantheon = function() return mine end} end}
env.GameInfo.Beliefs = setmetatable(byName, {__call = env.GameInfo.Beliefs})
env.resolveType = function(known, name) return known[name], known[name] and name or "unknown" end
env.PlayerOperations = {PARAM_BELIEF_TYPE = "belief", FOUND_PANTHEON = "found"}
env.UI = {RequestPlayerOperation = function(pid, what, params)
    assert(pid == 2 and what == "found"); asked[#asked+1] = params.belief
end}
env.CivvisK = {attempt = function(run) return (pcall(run)) end}
env.try = function(run, default) local ok, value=pcall(run); if ok then return value end; return default end
local function ask(name)
    env.verb = name
    local chunk = assert(loadstring(order)); setfenv(chunk, env)
    return chunk()
end
local function refused(name, board)
    local ok, said = ask(name)
    assert(ok == false and said == "taken_" .. name and #asked == 0, name .. ": " .. tostring(said))
    assert(table.concat(read(nil) or {}, " "):gsub("BELIEF_", "") == board, table.concat(read(nil) or {}, " "))
end
refused("BELIEF_RELIGIOUS_SETTLEMENTS", "RELIGIOUS_SETTLEMENTS") -- a rival's, as in any game
refused("BELIEF_DIVINE_SPARK", "DESERT_FOLKLORE DIVINE_SPARK RELIGIOUS_SETTLEMENTS")
refused("BELIEF_FERTILITY_RITES", "DESERT_FOLKLORE DIVINE_SPARK FERTILITY_RITES RELIGIOUS_SETTLEMENTS")
-- A belief of a religion is no pantheon either. Its class stays: a mod has not moved that.
refused("BELIEF_TITHE", "DESERT_FOLKLORE DIVINE_SPARK FERTILITY_RITES RELIGIOUS_SETTLEMENTS TITHE")
local ok, said = ask("BELIEF_GOD_OF_THE_SEA")
assert(ok == true and said == "BELIEF_GOD_OF_THE_SEA" and #asked == 1 and asked[1] == 505)
mine = 505
ok, said = ask("BELIEF_GOD_OF_THE_SEA")
assert(ok == false and said == "pantheon_already_founded" and #asked == 1)
print("ok: pantheon chooser availability")
