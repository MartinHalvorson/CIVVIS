-- The yield buttons of the built subscriber Lua: Production in a city that makes little,
-- Gold before the treasury runs out. Uses the players and game events of
-- workshop_rivals_test.lua. Run from the repository root under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"),
    "expected the Workshop game fixture before its first match")
file:close()
local world, constant = assert(loadstring(setup .. "\nreturn world, constant"))()
local PRODUCTION, GOLD = 1, 2

-- A match with one city for rival 1, whose money and city the test sets.
local function match()
    local h = world()
    h.env.YieldTypes = {PRODUCTION = PRODUCTION, GOLD = GOLD}
    h.balance, h.income, h.upkeep, h.people, h.makes, h.calls, h.on = 300, 60, 40, 6, 12, 0, {}
    local treasury = {GetGoldBalance = function() return h.balance end, GetGoldYield = function() return h.income end,
        GetTotalMaintenance = function() return h.upkeep end}
    for id = 1, 6 do h.players[id].GetTreasury = constant(treasury) end
    local city = h:addCity(0)
    city.GetPopulation = function() return h.people end
    city.GetYield = function(_, kind) assert(kind == PRODUCTION) return h.makes end
    city.GetCitizens = constant({
        IsYieldFavored = function(_, kind) return h.on[kind] == true end,
        SetFavoredYield = function(_, kind, on) h.calls = h.calls + 1 h.on[kind] = on end,
    })
    function h:at(turn) self.turn = turn self:start(1) return self.on[PRODUCTION] == true, self.on[GOLD] == true end
    return h
end
local function same(what, production, gold, wantProduction, wantGold)
    assert(production == wantProduction and gold == wantGold,
        what .. ": production " .. tostring(production) .. ", gold " .. tostring(gold))
end

-- Production: from the 90th turn at Standard speed, five citizens, and little of it.
local h = match()
local function want(what, turn, production, gold)
    local p, g = h:at(turn)
    same(what, p, g, production, gold)
end
want("too early", 80, false, false)
want("a city that makes little", 91, true, false)
h.makes = 24
want("kept until 25", 92, true, false)
h.makes = 25
want("enough", 93, false, false)
h.makes = 20
want("not again until below 20", 94, false, false)
h.makes, h.people = 12, 4
want("four citizens", 95, false, false)
h.people = 5
want("five citizens", 96, true, false)
local calls = h.calls
want("nothing to change", 97, true, false)
assert(h.calls == calls, "an unchanged button is not pressed again")

-- Gold: when the money in hand would not last eight turns, until there is a reserve.
h.upkeep, h.balance = 80, 160
want("eight turns exactly", 98, true, false)
h.balance = 159
want("less than eight turns", 99, false, true)
h.income, h.balance = 100, 149
want("income again but no reserve", 100, false, true)
h.balance = 150
want("a reserve", 101, true, false)
h.income, h.balance = 70, 0
want("broke", 102, false, true)
h.balance, h.income = 400, 80
want("no income over upkeep yet", 103, false, true)
h.income = 81
want("both", 104, true, false)
h.people, h.balance, h.income = 3, 0, 10
want("a small city keeps what it does", 105, false, false)
assert(h.p.properties.CivvisRivalsSaving1 == 1)

-- The empire remembers across a reload that it saves.
h = match()
h.p.properties.CivvisRivalsSaving1, h.balance = 1, 100
want("saving goes on after a reload", 91, false, true)

-- Earlier than the 60th turn nothing is asked; a faster game counts sooner.
h = match()
h.upkeep, h.balance = 90, 0
want("the opening", 55, false, false)
want("after it", 61, false, true)
h = match()
h.info.GameSpeeds[1].CostMultiplier = 50
want("Online, turn 44", 44, false, false)
want("Online, turn 46", 46, true, false)

-- The city at work on the space race, by the list the interface hands over: Production
-- however much it makes, and not the Gold button. Without a list nothing changes.
h = match()
h.makes = 90
h.p.cities[1].GetID = constant(65536)
local list
h.env.ExposedMembers.CivvisRivalsCities = function() return list end
want("a strong city", 150, false, false)
list = ",655360,165536,"
want("other cities", 151, false, false)
list = ",65536,"
want("the launch city", 152, true, false)
h.upkeep, h.balance = 90, 0
want("and no money", 153, true, false)
list = ","
want("hungry, or done", 154, false, true)
h.income, h.balance = 200, 400
want("all is well", 155, false, false)

-- Never for a person, a city-state or a seat that keeps the original AI.
h = match()
h.turn = 100
h:start(0) h:start(6)
assert(h.calls == 0 and h.p.properties.CivvisRivalsSaving1 == nil)
h = world("firaxis")
h.env.YieldTypes = {PRODUCTION = PRODUCTION, GOLD = GOLD}
h.p.GetTreasury = function() error("the original AI is left alone") end
h.turn = 100 h:start(1)
assert(h.p.properties.CivvisRivalsFault1 == nil)
print("ok: city yield buttons")
