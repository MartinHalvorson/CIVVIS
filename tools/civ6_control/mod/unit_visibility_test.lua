-- Terrain visibility cannot reveal an undetected submarine or spy.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local helper = assert(source:match("(CivvisUnitVisible = function.-\nend;)"))
local visible, detected = true, true
local visibility = {
    IsVisible = function() return visible end,
    IsUnitVisible = function() return detected end,
}
local env = { PlayersVisibility = { [0] = visibility },
    try = function(fn, fallback)
        local ok, value = pcall(fn)
        if ok then return value end
        return fallback
    end,
}
local chunk = assert(loadstring(helper)); setfenv(chunk, env); chunk()
local unit = { GetX = function() return 2 end, GetY = function() return 3 end }
assert(env.CivvisUnitVisible(0, unit))
detected = false
assert(not env.CivvisUnitVisible(0, unit), "visible terrain does not detect a unit")
detected, visible = true, false
assert(not env.CivvisUnitVisible(0, unit), "remembered terrain does not reveal current occupants")
visible, visibility.IsUnitVisible = true, nil
assert(not env.CivvisUnitVisible(0, unit), "missing detection evidence fails closed")
visibility.IsUnitVisible = function() return true end
visibility.IsVisible = function() return 1 end
assert(not env.CivvisUnitVisible(0, unit), "non-boolean sight does not grant detection")
local function section(first, after)
    local start = assert(source:find(first, 1, true))
    return source:sub(start, assert(source:find(after, start, true)) - 1)
end
local roster = section("local function publicEmpireStats(", "local function visibleResourceName(")
local _, consumers = roster:gsub("CivvisUnitVisible%(pid, unit%)", "")
assert(consumers == 3, "all three foreign roster exports must use detection")
-- The city build override also depends on how close a visible enemy is.
local threat = assert(source:match("(local function cityWarThreat%(.-\n\tend)"))
local army = {}
local city = { GetX = function() return 1 end, GetY = function() return 3 end }
local owner = { GetDiplomacy = function()
    return { IsAtWarWith = function(_, other) return other == 4 end }
end }
env.ipairs = ipairs
env.PlayerManager = {GetAliveMajorIDs = function() return {2,4} end}
env.Players = {[4] = {GetUnits = function()
    return {Members = function() return ipairs(army) end}
end}}
env.CivvisK = {guard = function(fn) fn() end}
env.cityDefence = function() return nil, 0, 200, 0, 0 end
env.plotDistance = function(x, y, a, b) return math.abs(x-a) + math.abs(y-b) end
env.PlayersVisibility[0] = {IsVisible = function() return true end, IsUnitVisible = function() return true end}
env.PlayersVisibility[2] = visibility
visibility.IsVisible = function() return visible end
visibility.IsUnitVisible = function() return detected end
local loadThreat = assert(loadstring(threat .. "\nreturn cityWarThreat"))
setfenv(loadThreat, env)
local cityWarThreat = loadThreat()
local function nearest()
    local war, distance = cityWarThreat(owner, 2, city)
    assert(war, "the war is known even when the attacker is hidden")
    return distance
end
assert(nearest() == nil)
army[1] = unit
visible, detected = true, false
assert(nearest() == nil, "the person sees a unit but the city owner cannot detect it")
visible, detected = false, true
assert(nearest() == nil, "under fog")
visible = true
assert(nearest() == 1, "visible to the city owner")
visibility.IsUnitVisible = function() error("no detector") end
assert(nearest() == nil, "failed detector")
print("foreign unit visibility: passed")
