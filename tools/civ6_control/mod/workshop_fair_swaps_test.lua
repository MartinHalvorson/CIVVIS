-- What two rivals that CIVVIS plays pay each other for a luxury: a price fair to both (Swaps.lua, with fairTerms of Deals.lua
-- and the rivals' own prices of Price.lua). Run from the repository root under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"), "expected the Workshop game fixture before its first match")
file:close()
local _, report = assert(loadstring(setup .. "\nreturn script, report"))()
local reads = assert(report:match("(local function read%(.-\nend\n)"))
local swaps = assert(report:match("(local swapLuxuries, fairTerms\ndo\n.-\nfunction swapLuxuries%(id%).-\nend\nend\n)"))
local deals = assert(report:match("(local Price = {}\ndo\n.-\nfunction answerDeal%(.-\nend\nend\n)"))
local function constant(value) return function() return value end end
local SILK, DYES, WINE = 1, 2, 3
local names = {"RESOURCE_SILK", "RESOURCE_DYES", "RESOURCE_WINE"}
local RESOURCES, GOLD = "resources", "gold"

local function rows(list)
    for i, row in ipairs(list) do row.Index = i end
    return setmetatable(list, {__call = function()
        local i = 0
        return function() i = i + 1 return list[i] end
    end})
end

-- `seats[id]`: `has`, how many copies of each luxury; `spare`, Amenities over what each of its four cities needs; `gold`, `income`.
local function table_(seats, more)
    local h = {turn = 50, sent = {}, read = 0, firaxis = {}}
    for key, value in pairs(more or {}) do h[key] = value end
    local players = {}
    for id, seat in ipairs(seats) do
        local cities = {}
        for i = 1, 4 do
            cities[i] = {GetPopulation = constant(8), GetYield = function(_, kind) return ({12, 9, 14, 7, 2})[kind] end,
                GetBuildings = constant({HasBuilding = constant(false)}), GetCulturalIdentity = constant({GetLoyaltyPerTurn = constant(3)}),
                GetGrowth = constant({GetHousing = constant(8), GetAmenities = function() return 4 + seat.spare end, GetAmenitiesNeeded = constant(4),
                    GetAmenitiesFromLuxuries = constant(1), GetTurnsUntilGrowth = constant(0), GetFoodSurplus = constant(0),
                    GetHappinessNonFoodYieldModifier = constant(0)})}
        end
        players[id] = {GetID = constant(id), IsHuman = constant(false), GetFavor = constant(0),
            GetResources = constant({GetResourceAmount = function(_, i) return seat.has[i] or 0 end}),
            GetDiplomacy = constant({HasMet = constant(true), IsAtWarWith = constant(false)}),
            GetStats = constant({GetMilitaryStrength = constant(100), GetTourism = constant(5)}),
            GetTreasury = constant({GetGoldBalance = constant(seat.gold or 300), GetGoldYield = constant(seat.income or 60), GetTotalMaintenance = constant(0)}),
            GetCities = constant({Members = function() h.read = h.read + 1 return ipairs(cities) end}), GetProperty = constant("jack|swing|1|0")}
    end
    local deal
    local env = setmetatable({Players = players, eligible = function(_, id) return true end, inLineup = constant(true), ExposedMembers = {},
        GameInfo = {GameSpeeds = {{CostMultiplier = 50}}, Resources = rows({{ResourceClassType = "RESOURCECLASS_LUXURY", ResourceType = names[1]},
            {ResourceClassType = "RESOURCECLASS_LUXURY", ResourceType = names[2]}, {ResourceClassType = "RESOURCECLASS_LUXURY", ResourceType = names[3]}}),
            Building_GreatWorks = rows({}), GreatWork_ValidSubTypes = rows({}), Buildings = {}},
        GameConfiguration = {GetGameSpeedType = constant(1)}, YieldTypes = {PRODUCTION = 1, GOLD = 2, SCIENCE = 3, CULTURE = 4, FAITH = 5},
        Game = {GetCurrentGameTurn = function() return h.turn end, GetGameEndTurn = constant(250)}, PlayerManager = {GetAliveMajors = constant(players)},
        DealItemTypes = {RESOURCES = RESOURCES, GOLD = GOLD}, DealDirection = {OUTGOING = 1}, DealProposalAction = {PROPOSED = 1},
        DealManager = {
            GetPossibleDealItems = function(from)
                local list = {}
                for i, amount in pairs(seats[from].has) do list[#list+1] = {ForType = i, MaxAmount = amount, IsValid = true} end
                return list
            end,
            ClearWorkingDeal = function() deal = nil end,
            GetWorkingDeal = function(_, from, to)
                deal = deal or {from = from, to = to, items = {}, AddItemOfType = function(self, kind, giver)
                    local item = {kind = kind, giver = giver}
                    function item:SetValueType(value) self.value = value end
                    function item:SetAmount(value) assert(value > 0 and value == math.floor(value)) self.amount = value end
                    function item:SetDuration(value) self.turns = value end
                    self.items[#self.items+1] = item
                    return item
                end, IsValid = constant(true)}
                return deal
            end,
            SendWorkingDeal = function() h.sent[#h.sent+1] = deal end}}, {__index = _G})
    env.eligible = function(player) return not h.firaxis[player:GetID()] end
    local ask, terms, price = setfenv(assert(loadstring(reads .. swaps .. deals .. "return swapLuxuries, fairTerms, Price", "=report")), env)()
    h.terms, h.price = terms, price
    -- The offers of one turn as text: "silk + 2 gold for dyes".
    function h:ask(id)
        self.sent = {}
        ask(id or 1)
        local list = {}
        for i, one in ipairs(self.sent) do
            local give, get = {}, {}
            for _, item in ipairs(one.items) do
                local text = item.kind == GOLD and item.amount .. " gold" or names[item.value]:sub(10):lower()
                assert(item.turns == 30)
                if item.giver == (id or 1) then give[#give+1] = text else get[#get+1] = text end
            end
            list[i] = table.concat(give, " + ") .. " for " .. table.concat(get, " + ")
        end
        return table.concat(list, ", ")
    end
    function h:pays() return tonumber(self:ask():match("^(%d+) gold for dyes$")) end
    return h
end

-- One of ours wants for Amenities: it pays about half of what the dyes do for it, and the other one's spare copy costs that little.
local short = table_({{has = {}, spare = -1}, {has = {[DYES] = 2}, spare = 1}})
local fair, most = short.terms(1, 2, DYES)
assert(fair >= 3 and most > fair, "a price above the two Gold it used to open with: " .. fair)
assert(short:pays() == fair, "the fair price at once, not the least the other might take")
-- Refused, it goes up by two Gold a turn, and never past three quarters of the gain.
local last
for _ = 1, 12 do
    short.turn = short.turn + 1
    local price = short:pays()
    if not price then break end
    assert(price <= most and (not last or price == last + 2))
    last = price
end
assert(last and not short:pays(), "it gives up in the end")

-- The price goes by need: an empire in unrest pays more, one that is happy has no use for the dyes and does not buy.
local worse = table_({{has = {}, spare = -3}, {has = {[DYES] = 2}, spare = 1}})
local fine = table_({{has = {}, spare = 9}, {has = {[DYES] = 2}, spare = 1}})
assert(worse:pays() >= fair, "in unrest: " .. tostring(worse:pays()) .. " against " .. fair)
assert(fine:ask() == "", "no city would be happier for it")

-- Both sides of a fair price gain the same, to the rounding of a Gold a turn.
local function gains(h, give, get, turnly)
    local function copies(list)
        local items = {}
        for _, index in ipairs(list) do items[#items+1] = {type = "RESOURCE", class = "luxury", name = names[index], amount = 1, duration = 30} end
        return items
    end
    local gold = {type = "GOLD", amount = turnly, duration = 30}
    local function place(seat)
        return h.price.position({speed = 50, lane = "diplomacy", era = 0, turnsLeft = 200, gold = 300, income = 60, favor = 0, military = 100, tourism = 5,
            luxuries = seat.luxuries, stock = {}, accrual = {}, fuel = {}, works = {}, room = {}, cap = 50, cities = seat.cities})
    end
    local function cities(spare)
        local list = {}
        for i = 1, 4 do
            list[i] = {pop = 8, housing = 8, amenities = 4 + spare, needed = 4, luxury = 1, turns = 0, surplus = 0, percent = 0, loyalty = 3,
                yields = {production = 12, gold = 9, science = 14, culture = 7, faith = 2}}
        end
        return list
    end
    local ours = place({luxuries = {RESOURCE_SILK = #give > 0 and 2 or 0}, cities = cities(h.mine)})
    local theirs = place({luxuries = {RESOURCE_DYES = 2}, cities = cities(h.others)})
    local a, b = copies(give), copies(get)
    if turnly > 0 then a[#a+1] = gold end
    return h.price.net(ours, a, b, theirs), h.price.net(theirs, b, a, ours)
end
short.mine, short.others = -1, 1
local we, they = gains(short, {}, {DYES}, fair)
assert(we > 5 and they > 5 and math.abs(we - they) <= 20, "we gain " .. we .. ", they " .. they)

-- A swap that brings one of them more is evened out with Gold; between equals it is one for one.
local even = table_({{has = {[SILK] = 2}, spare = -1}, {has = {[DYES] = 2}, spare = -1}})
assert(even:ask() == "silk for dyes")
local lopsided = table_({{has = {[SILK] = 2}, spare = -1}, {has = {[DYES] = 2}, spare = 9}})
local extra = tonumber(lopsided:ask():match("^silk %+ (%d+) gold for dyes$"))
assert(extra and extra > 0, "the other one has no use for silk: " .. lopsided:ask())
lopsided.mine, lopsided.others = -1, 9
we, they = gains(lopsided, {SILK}, {DYES}, extra)
assert(we > 5 and they > 5, "we gain " .. we .. ", they " .. they)
-- A swap that would do nothing for us is not made.
assert(table_({{has = {[SILK] = 2}, spare = 9}, {has = {[DYES] = 2}, spare = -1}}):ask() == "")

-- What it cannot pay a turn it does not offer.
assert(table_({{has = {}, spare = -1, income = 21}, {has = {[DYES] = 2}, spare = 1}}):ask() == "")
-- A rival that Civ VI plays names no price: two Gold first, as before.
assert(table_({{has = {}, spare = -1}, {has = {[DYES] = 2}, spare = 1}}, {firaxis = {[2] = true}}):ask() == "2 gold for dyes")
-- Each position is read once a turn, however many deals look at it.
local busy = table_({{has = {[SILK] = 3, [WINE] = 3}, spare = -1}, {has = {[DYES] = 2}, spare = 1}, {has = {[DYES] = 2}, spare = 1}})
busy:ask(1) busy:ask(2) busy:ask(3)
assert(busy.read <= 3, "read " .. busy.read .. " times")
print("workshop_fair_swaps_test: ok")
