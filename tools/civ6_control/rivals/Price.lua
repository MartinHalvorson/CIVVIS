local Price = {}
do
-- What a deal is worth to one rival, in Gold now, from its own position: the Lua twin of src/trade_decider/value.rs, which
-- says why every number is what it is. Change both together: workshop_trade_price_test.lua holds them to the same prices.
local DEAL_TURNS, CITIES_PER_LUXURY, WORK_TURNS = 30, 4, 60
local never = -math.huge

-- Gold a point of each yield is worth. A point of Production is half of what the city screen asks for one.
local function weights(lane)
    local w = {food = 1, production = 2, science = 1.5, culture = 1.5, faith = 0.75, tourism = 0.25}
    if lane == "science" then w.science = 2.25
    elseif lane == "culture" then w.culture, w.tourism = 2.25, 3
    elseif lane == "religion" then w.faith = 1.125
    elseif lane == "domination" then w.production = 3 end
    return w
end

-- What a surplus or a lack of Amenities does to a city, in percent of growth, percent of the other yields, and loyalty.
local function mood(score)
    if score <= -7 then return -100, -40, -6 end
    if score <= -5 then return -100, -30, -6 end
    if score <= -3 then return -30, -20, -6 end
    if score <= -1 then return -15, -10, -3 end
    if score <= 2 then return 0, 0, 0 end
    if score <= 4 then return 10, 10, 3 end
    return 20, 20, 6
end

-- Culture, Faith and Tourism of a Great Work.
local works = {
    GREATWORKOBJECT_WRITING = {2, 0, 2}, GREATWORKOBJECT_SCULPTURE = {3, 0, 2}, GREATWORKOBJECT_PORTRAIT = {3, 0, 2},
    GREATWORKOBJECT_LANDSCAPE = {3, 0, 2}, GREATWORKOBJECT_RELIGIOUS = {3, 0, 2}, GREATWORKOBJECT_ARTIFACT = {3, 0, 3},
    GREATWORKOBJECT_MUSIC = {4, 0, 4}, GREATWORKOBJECT_RELIC = {0, 4, 8},
}

-- The strategic resources the armies of an era use.
local function eraNeeds(era)
    if era <= 1 then return {"RESOURCE_HORSES", "RESOURCE_IRON"} end
    if era <= 3 then return {"RESOURCE_HORSES", "RESOURCE_IRON", "RESOURCE_NITER"} end
    if era == 4 then return {"RESOURCE_HORSES", "RESOURCE_NITER", "RESOURCE_COAL"} end
    if era <= 6 then return {"RESOURCE_COAL", "RESOURCE_OIL", "RESOURCE_ALUMINUM"} end
    return {"RESOURCE_OIL", "RESOURCE_ALUMINUM", "RESOURCE_URANIUM"}
end

-- The discount of a turn, by the game speed's cost in percent, and what one Gold a turn is worth now.
local function annuity(p, turns)
    local sum, worth = 0, 1
    for _ = 1, turns do
        worth = worth / (1 + p.rate)
        sum = sum + worth
    end
    return sum
end

local function needed(pop) return math.floor((math.max(pop, 0) + 1) / 2) end

-- A city's Gold over a deal's turns with `change` Amenities more than it has. It grows meanwhile, up to its Housing.
local function horizon(p, city, change)
    local now, sum, worth = needed(city.pop), 0, 1
    for turn = 1, DEAL_TURNS do
        worth = worth / (1 + p.rate)
        local pop = city.pop
        if city.turns >= 1 and city.surplus > 0 then pop = math.min(pop + math.floor(turn / city.turns), city.cap) end
        local growth, yields, loyalty = mood(city.score - (needed(pop) - now) + change)
        sum = sum + worth * (yields / 100 * city.base + growth / 100 * math.max(city.surplus, 0) * p.weights.food
            + (city.falling and loyalty or 0))
    end
    return sum
end

-- What the empire gains from `gained` more kinds of luxuries and `lost` fewer. A kind reaches four cities, those that lose or
-- gain the most, and the next kind is priced after it.
local function luxuryKinds(p, gained, lost)
    local change, left, memo = {}, {}, {}
    local function at(i, by)
        local key = i * 1000 + by
        memo[key] = memo[key] or horizon(p, p.cities[i], by)
        return memo[key]
    end
    for i, city in ipairs(p.cities) do change[i], left[i] = 0, city.luxury end
    local function move(by)
        local order = {}
        for i in ipairs(p.cities) do
            if by > 0 or not left[i] or left[i] > 0 then
                order[#order+1] = {i, by * (at(i, change[i] + by) - at(i, change[i]))}
            end
        end
        -- The most gained first, and of losses the largest loss first.
        table.sort(order, function(a, b)
            if a[2] ~= b[2] then return a[2] > b[2] end
            return a[1] < b[1]
        end)
        for n = 1, math.min(CITIES_PER_LUXURY, #order) do
            local i = order[n][1]
            change[i] = change[i] + by
            if by < 0 and left[i] then left[i] = left[i] - 1 end
        end
    end
    for _ = 1, lost do move(-1) end
    for _ = 1, gained do move(1) end
    local sum = 0
    for i in ipairs(p.cities) do sum = sum + at(i, change[i]) - at(i, 0) end
    return sum
end

local function luxuries(p, changes)
    local gained, lost, spares = 0, 0, 0
    for name, change in pairs(changes) do
        if change ~= 0 then
            local held = p.luxuries[name] or 0
            local after = held + change
            if after < 0 then return never end
            if held == 0 and after > 0 then gained = gained + 1 end
            if held > 0 and after == 0 then lost = lost + 1 end
            if change < 0 then spares = spares - change - (after > 0 and 0 or 1) end
        end
    end
    return luxuryKinds(p, gained, lost) - spares * 5
end

-- Outside Gathering Storm a deal lends a copy. The first is worth all that the seat needs, the second half of it, the rest 1 Gold.
local function copies(held, need, change)
    local after = held + change
    if after < -1e-9 then return never end
    local function useful(n) return need * 8 * (math.min(n, 1) + math.max(math.min(n - 1, 1), 0) * 0.5) end
    local function idle(n) return math.max(n - (need > 0 and 2 or 0), 0) end
    return (useful(after) - useful(held)) * (change < 0 and 1.25 or 1) + idle(after) - idle(held)
end

-- What the seat needs over the deal's turns is worth 8 Gold a unit, the rest 1. Nothing fits above the cap.
local function strategic(p, name, change)
    local stock, need = math.max(p.stock[name] or 0, 0), math.max(p.needs[name] or 0, 0)
    if p.copies then return copies(stock, need, change) end
    local coming = math.max(p.accrual[name] or 0, 0) * DEAL_TURNS
    if change > 0 then
        local usable = math.min(change, math.max(p.cap - stock, 0))
        local fill = math.min(usable, math.max(need - stock - coming, 0))
        return fill * 8 + (usable - fill)
    end
    local given = -change
    if given > stock + 1e-9 then return never end
    local spare = math.max(stock - math.max(need - coming, 0), 0)
    local free = math.min(given, math.max(stock + coming - need - p.cap, 0), spare)
    local idle = math.min(given - free, spare - free)
    return -(idle + (given - free - idle) * 10)
end

local function greatWorks(p, object, change)
    local pays = works[object]
    local stream = pays and (pays[1] * p.weights.culture + pays[2] * p.weights.faith + pays[3] * p.weights.tourism)
        * annuity(p, math.min(p.turnsLeft, WORK_TURNS)) or 0
    if change > 0 then return math.min(change, math.max(p.room[object] or 0, 0)) * stream end
    local held = p.works[object] or 0
    if -change > held then return never end
    return change * stream * (-change >= held and 1.1 or 0.9)
end

-- Their army against ours, from 0 to 3.
local function threat(p, partner)
    return math.max(0, math.min(3, partner.military / math.max(p.military, 1)))
end

-- A position from what the game shows of the seat itself. `cities` have pop, housing, amenities, needed, luxury (nil when
-- unknown), turns to the next citizen, surplus of Food, the other yields, percent (the yields' share for the mood) and loyalty.
function Price.position(seen)
    local p = {}
    for key, value in pairs(seen) do p[key] = value end
    p.rate = 1.5 / math.max(seen.speed or 100, 1)
    p.weights = weights(seen.lane)
    p.cities, p.needs = {}, {}
    for i, city in ipairs(seen.cities) do
        local yields = 0
        for name, amount in pairs(city.yields) do yields = yields + amount * (name == "gold" and 1 or p.weights[name]) end
        p.cities[i] = {pop = city.pop, cap = math.max(city.pop, math.floor(city.housing)),
            score = math.floor(city.amenities - city.needed + 0.5), luxury = city.luxury, turns = city.turns,
            surplus = city.surplus, base = math.max(yields / math.max(1 + city.percent / 100, 0.1), 0), falling = city.loyalty < 0}
    end
    for _, name in ipairs(eraNeeds(seen.era)) do p.needs[name] = seen.lane == "domination" and 20 or 5 end
    for name, burnt in pairs(seen.fuel or {}) do p.needs[name] = (p.needs[name] or 0) + burnt * DEAL_TURNS end
    return p
end

-- Whether Gold can be put on an item. A city, a captive, an alliance, a war or a Corporation's Product has no price here.
function Price.has(item)
    local kind = item.type
    return kind == "GOLD" or kind == "FAVOR" or (kind == "GREATWORK" and works[item.object] ~= nil) or (kind == "AGREEMENT" and item.name == "OPEN_BORDERS")
        or (kind == "RESOURCE" and (item.class == "luxury" or item.class == "strategic"))
end

-- The items of one side that have a price, and the number of those that have none.
function Price.priced(items)
    local list = {}
    for _, item in ipairs(items) do if Price.has(item) then list[#list+1] = item end end
    return list, #items - #list
end

-- What `get` is worth to the seat less what `give` costs it. `never` when it does not have what it is asked for.
function Price.net(p, give, get, partner)
    local total, gold, income, favor = 0, 0, 0, 0
    local kinds, stocks, art = {}, {}, {}
    for side, items in ipairs({get, give}) do
        local sign = side == 1 and 1 or -1
        for _, item in ipairs(items) do
            local kind, amount = item.type, item.amount or 0
            if amount < 0 then return never end
            if kind == "GOLD" and (item.duration or 0) > 0 then income = income + sign * amount
            elseif kind == "GOLD" then gold = gold + sign * amount
            elseif kind == "FAVOR" then favor = favor + sign * amount
            elseif kind == "RESOURCE" and item.class == "luxury" then
                kinds[item.name] = (kinds[item.name] or 0) + sign * math.max(amount, 1)
            elseif kind == "RESOURCE" then stocks[item.name] = (stocks[item.name] or 0) + sign * amount
            elseif kind == "GREATWORK" then art[item.object or ""] = (art[item.object or ""] or 0) + sign
            elseif sign > 0 then
                total = total + (28 + 0.35 * math.min(p.tourism, 80)) * ((p.lane == "culture" or p.lane == "domination") and 1.5 or 1)
            else
                total = total - 9 - 8 * threat(p, partner)
            end
        end
    end
    if -gold > math.floor(p.gold) or -income > math.max(math.floor(p.income), 0) or -favor > math.floor(p.favor) then return never end
    total = total + gold + income * annuity(p, DEAL_TURNS) + favor * (p.lane == "diplomacy" and 11 or 5.5) + luxuries(p, kinds)
    for name, change in pairs(stocks) do if change ~= 0 then total = total + strategic(p, name, change) end end
    for object, change in pairs(art) do if change ~= 0 then total = total + greatWorks(p, object, change) end end
    return total
end

-- The least a deal has to bring: 5 Gold, or a twentieth of what changes hands.
function Price.margin(p, give, get, partner)
    local moved = math.max(math.abs(Price.net(p, {}, get, partner)), math.abs(Price.net(p, give, {}, partner)))
    return moved < math.huge and math.max(5, 0.05 * moved) or 5
end

-- What a declaration of war takes back: everything that is paid or lent by the turn.
local function lasting(items)
    local list = {}
    for _, item in ipairs(items) do
        if (item.duration or 0) <= 0 then list[#list+1] = item end
    end
    return list
end

-- What the seat would have lent: the worth of what it gives for good, less what it gets for good.
local function lent(p, give, get, partner)
    return -Price.net(p, lasting(give), {}, partner) - Price.net(p, {}, lasting(get), partner)
end

-- `p.credit` is the most it lends, and nil when it need not ask. A person who sells a luxury for all the Gold a rival has and
-- declares war the turn after keeps both.
function Price.fair(p, give, get, partner)
    if #give == 0 then return Price.net(p, give, get, partner) >= 0 end
    return Price.net(p, give, get, partner) >= Price.margin(p, give, get, partner)
        and (not p.credit or lent(p, give, get, partner) <= p.credit)
end

local function fives(gold) return math.max(math.ceil(gold / 5), 1) * 5 end

local function isGold(item, timed) return item.type == "GOLD" and ((item.duration or 0) > 0) == timed end

local function goldIn(items, timed)
    local sum = 0
    for _, item in ipairs(items) do if isGold(item, timed) then sum = sum + item.amount end end
    return sum
end

-- The items with `change` more Gold, at once or a turn, on the Gold that is there already. An item of nothing is left out.
local function withGold(items, change, timed)
    local list, open = {}, true
    for _, item in ipairs(items) do
        if open and isGold(item, timed) then
            open = false
            if item.amount + change > 0 then
                local other = {}
                for key, value in pairs(item) do other[key] = value end
                other.amount = item.amount + change
                list[#list+1] = other
            end
        else
            list[#list+1] = item
        end
    end
    if open and change > 0 then list[#list+1] = {type = "GOLD", amount = change, duration = timed and DEAL_TURNS or 0} end
    return list
end

local function onlyGold(give, get)
    for _, items in ipairs({give, get}) do
        for _, item in ipairs(items) do if item.type ~= "GOLD" then return false end end
    end
    return true
end

-- The terms the seat would take instead, or nil: the deal with other Gold in it, or else without one of its items. It gives
-- less Gold first, and asks for more when it has none left to take back. What it may not lend it pays by the turn.
-- `holds` is the Gold the other side has and earns a turn. Gold for Gold is a loan or a gift, never a trade.
function Price.counter(p, give, get, partner, holds)
    local factor = math.max(annuity(p, DEAL_TURNS), 1)
    local function settle(ours, theirs)
        if #ours == 0 or onlyGold(ours, theirs) then return end
        local over = p.credit and lent(p, ours, theirs, partner) - p.credit or 0
        if over > 0 and over < math.huge then
            local less = math.min(fives(over), goldIn(ours, false))
            local turnly = math.min(math.floor(less / factor), math.max(math.floor(p.income), 0) - goldIn(ours, true))
            ours = withGold(withGold(ours, -less, false), math.max(turnly, 0), true)
            over = lent(p, ours, theirs, partner) - p.credit
            if over > 0 then
                local more = fives(over)
                theirs = withGold(withGold(theirs, more, false), -math.min(math.floor(more / factor), goldIn(theirs, true)), true)
            end
        end
        -- Twice, because the least gain grows with the deal.
        for _ = 1, 2 do
            local short = Price.margin(p, ours, theirs, partner) - Price.net(p, ours, theirs, partner)
            if short == math.huge then return end
            local function lessTurnly(round)
                local turnly = short > 0 and math.min(round(short / factor), goldIn(ours, true)) or 0
                ours, short = withGold(ours, -turnly, true), short - turnly * factor
            end
            lessTurnly(math.floor)
            if short > 0 then
                local lump = math.min(fives(short), goldIn(ours, false))
                ours, short = withGold(ours, -lump, false), short - lump
            end
            lessTurnly(math.ceil)
            if short > 0 then
                local lump, turnly = fives(short), 0
                if goldIn(theirs, false) + lump > holds.gold then
                    lump, turnly = 0, math.ceil(short / factor)
                    if goldIn(theirs, true) + turnly > holds.income then
                        lump = math.max(math.floor((holds.gold - goldIn(theirs, false)) / 5), 0) * 5
                        turnly = math.ceil((short - lump) / factor)
                    end
                end
                theirs = withGold(withGold(theirs, lump, false), turnly, true)
            end
        end
        if #ours > 0 and not onlyGold(ours, theirs) and goldIn(theirs, false) <= holds.gold and goldIn(theirs, true) <= math.max(holds.income, 0)
            and Price.fair(p, ours, theirs, partner) then return {give = ours, get = theirs} end
    end
    local best, least = settle(give, get), nil
    for i = 1, best and 0 or #give do
        local rest = {}
        for n, item in ipairs(give) do if n ~= i then rest[#rest+1] = item end end
        local terms = settle(rest, get)
        local net = terms and Price.net(p, terms.give, terms.get, partner)
        if net and (not least or net < least) then best, least = terms, net end
    end
    return best
end
end
