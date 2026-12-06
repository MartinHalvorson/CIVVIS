-- Run the mod's actual World Rankings export helper under Lua 5.1.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local f = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = f:read("*a"); f:close()
-- Also compile the full chunk, which must stay inside Lua 5.1's local limit.
assert(loadstring(source))
local section = assert(source:match("(%-%- BEGIN public Culture victory targets.-)%-%- END public Culture victory targets"))
local env = setmetatable({
    try = function(fn, fallback)
        local ok, value = pcall(fn)
        if ok then return value end
        return fallback
    end,
}, { __index = _G })
assert(setfenv(assert(loadstring(section)), env))()
local helper = env.CivvisCultureRanks.targets

local reads = 0
local function major(team, stay)
    return {
        GetTeam = function() return team end,
        GetCulture = function() return {
            GetStaycationers = function()
                reads = reads + 1
                if stay == false then error("no host quote") end
                return stay
            end
        } end,
    }
end

-- 41 is uncontacted; only use its aggregate. Our stronger teammate is not
-- an opposing bar. Ignore 60, since it is not in the living-major roster.
local players = { [0]=major(0, 90), [3]=major(1, 200), [17]=major(0, 250),
                  [41]=major(2, 211), [60]=major(3, 800) }
local result = assert(helper({0,3,17,41}, players))
assert(reads == 4)
assert(result.required[0] == 212 and result.required[17] == 212)
assert(result.required[3] == 251 and result.required[41] == 251)
assert(result.domestic[3] == 200 and result.domestic[60] == nil)

-- A tied highest bar remains available against both tied leaders.
players[41] = major(2, 250)
result = assert(helper({41,17,0,3}, players))
assert(result.required[41] == 251 and result.required[17] == 251)
assert(helper({0}, players).required[0] == 1)
assert(helper({0,17}, players).required[17] == 1)
players[41] = major(2, 0)
assert(helper({0,41}, players).required[0] == 1)
players[41] = major(2, -1)
assert(helper({0,41}, players) == nil)
players[41] = major(2, false)
assert(helper({0,41}, players) == nil)
assert(helper({}, players) == nil)
print("public Culture victory targets passed under Lua 5.1")
