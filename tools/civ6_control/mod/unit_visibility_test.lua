-- Terrain visibility cannot reveal an undetected submarine or spy.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local helper = assert(source:match("(local function visibleUnitAt.-)\nend;"))
local visible, detected = true, true
local visibility = {
    IsVisible = function() return visible end,
    IsUnitVisible = function() return detected end,
}
local errors = 0
local env = { PlayersVisibility = { [0] = visibility }, pcall = pcall,
    CivvisK = {noteError = function() errors = errors + 1 end},
    try = function(fn, fallback)
        local ok, value = pcall(fn)
        if ok then return value end
        return fallback
    end,
}
local chunk = assert(loadstring(helper)); setfenv(chunk, env); chunk()
local unit = { GetX = function() return 2 end, GetY = function() return 3 end }
local seen, x, y = env.CivvisUnitVisible(0, unit)
assert(seen and x == 2 and y == 3)
detected = false
seen, x, y = env.CivvisUnitVisible(0, unit)
assert(not seen and x == nil and y == nil, "visible terrain does not detect a unit")
detected, visible = true, false
assert(not env.CivvisUnitVisible(0, unit), "remembered terrain does not reveal current occupants")
visible, detected = true, 1
assert(not env.CivvisUnitVisible(0, unit), "detection must be explicit")
detected = true
local offMap = {GetX = function() return -1 end, GetY = unit.GetY}
assert(not env.CivvisUnitVisible(0, offMap), "off-map units have no usable position")
visible, visibility.IsUnitVisible = true, nil
assert(not env.CivvisUnitVisible(0, unit), "missing detection evidence fails closed")
assert(errors == 1)
visibility.IsUnitVisible = function() return true end
visibility.IsVisible = function() return 1 end
assert(not env.CivvisUnitVisible(0, unit), "non-boolean sight does not grant detection")
local function section(first, after)
    local start = assert(source:find(first, 1, true))
    return source:sub(start, assert(source:find(after, start, true)) - 1)
end
local roster = section("local function publicEmpireStats(", "local function visibleResourceName(")
local _, consumers = roster:gsub("local seen, ux, uy = CivvisUnitVisible%(pid, unit%);", "")
assert(consumers == 3, "all three foreign roster exports must use detection")

-- A unit can vanish mid-walk. A second coordinate read can also put a
-- detected unit back on a tile where the observer never saw it.
local locations, types = 0, 0
local moving = {
    GetX = function() locations = locations + 1; return locations == 1 and 2 or 9 end,
    GetY = function() return 3 end,
    GetID = function() return 71 end,
}
local spy, unknown = {}, {}
local gone = {GetX = function() error("unit removed") end}
local function armyOf(...)
    local units = {...}
    return { GetUnits = function()
        return { Members = function() return ipairs(units) end }
    end }
end
visibility.IsVisible = function(_, a, b) return a == 2 and b == 3 end
env.CivvisK.guard = function(fn) fn() end
env.CivvisK.unitCombat = function() return 10 end
env.CivvisK.heroStrength = function() return 0 end
env.CivvisK.seenGreatPerson = function() end
env.GameInfo = { Units = { UNIT_WARRIOR = {} } }
env.unitTypeName = function(u)
    types = types + 1
    if u == spy then return "UNIT_SPY" end
    if u == unknown then return "?" end
    return "UNIT_WARRIOR"
end
env.unitProgress = function() return {} end
env.unitBaseType = function(name) return name end
env.unitClass = function() return "military" end
env.CivvisMilitaryFormation = function() return 0 end
env.other = armyOf(spy, unknown, gone, moving)
env.pid = 0
local export = assert(loadstring(section("local theirUnits = {};", "local theirTechs =") ..
    "\nreturn theirUnits"))
setfenv(export, env)
local rows = export()
assert(types == 4 and errors == 2 and locations == 1)
assert(#rows == 1 and rows[1].id == 71 and rows[1].x == 2 and rows[1].y == 3)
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
