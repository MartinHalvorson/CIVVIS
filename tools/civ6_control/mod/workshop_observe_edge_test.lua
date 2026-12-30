-- A rival looks at two rings around each of its cities (`homeFront` in rivals/Observe.lua). On a map
-- that does not wrap, some of those tiles do not exist. Every city position on a small flat map is
-- played with an enemy on every tile: the look must not fail, must see an enemy next to the city, and
-- must never ask Civ VI about a tile that is not there.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/../rivals/Observe.lua")); local source = file:read("*a"); file:close()
local code = assert(source:match("(local rangedClasses = {.-\nlocal function homeFront.-\nend\n)"), "homeFront not found")

local WIDE, HIGH = 8, 7
local plots = {}
local function at(x, y) return plots[y * WIDE + x] end
local function plot(x, y) return {GetX = function() return x end, GetY = function() return y end} end
for y = 0, HIGH - 1 do for x = 0, WIDE - 1 do plots[y * WIDE + x] = plot(x, y) end end
-- Civ VI's directions: north-east, east, south-east, south-west, west, north-west. Odd rows stand half a tile to the right.
local function neighbour(x, y, dir)
    local odd = y % 2
    local dx = ({[0] = odd, 1, odd, odd - 1, -1, odd - 1})[dir]
    local dy = ({[0] = 1, 0, -1, -1, 0, 1})[dir]
    local nx, ny = x + dx, y + dy
    if nx < 0 or ny < 0 or nx >= WIDE or ny >= HIGH then return nil end
    return at(nx, ny)
end

local asked, foe
local env = setmetatable({
    Map = {GetAdjacentPlot = neighbour, GetPlot = at},
    Units = {GetUnitsInPlot = function(where) return where == foe and {{GetOwner = function() return 2 end}} or {} end},
    PlayersVisibility = {[1] = {
        IsVisible = function(_, x, y)
            assert(type(x) == "number" and type(y) == "number" and at(x, y), "asked about a tile that is not there")
            asked = asked + 1
            return true
        end,
        IsUnitVisible = function() return true end,
    }},
    Players = {[2] = {IsMajor = function() return true end}},
    read = function(object, name, fallback)
        local call = object[name]
        if call then return call(object) end
        return fallback
    end,
    unitInfo = function() return {Domain = "DOMAIN_LAND", PromotionClass = "PROMOTION_CLASS_MELEE", Combat = 20, RangedCombat = 0} end,
}, {__index = _G})
local homeFront = setfenv(assert(loadstring(code .. "\nreturn homeFront")), env)()

local function look(cx, cy, enemy)
    asked, foe = 0, enemy
    local city = {GetX = function() return cx end, GetY = function() return cy end}
    local seen = {atWar = true}
    homeFront(seen, {
        GetID = function() return 1 end,
        GetDiplomacy = function() return {IsAtWarWith = function() return true end} end,
        GetCities = function() return {Members = function() return ipairs({city}) end} end,
    })
    return seen
end

local games = 0
for cy = 0, HIGH - 1 do
    for cx = 0, WIDE - 1 do
        assert(look(cx, cy, nil).nearby == 0, "nobody is there")
        for dir = 0, 5 do
            local next_to = neighbour(cx, cy, dir)
            if next_to then
                local seen = look(cx, cy, next_to)
                assert(seen.nearby == 1 and seen.enemyNear == 1, "an enemy beside the city at " .. cx .. "," .. cy)
                games = games + 1
            end
        end
    end
end
print("workshop_observe_edge_test: " .. games .. " enemies beside a city seen, none asked about off the map")
