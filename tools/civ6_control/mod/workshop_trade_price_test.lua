-- What a rival's price is for a person's trade (Price.lua): the same as the engine's, and the terms it asks for instead.
-- Run from the repository root under Lua 5.1. After a change to src/trade_decider/value.rs make the same one in Price.lua,
-- then run this with --write. The Rust test `the_workshop_mod_prices_a_deal_the_same` holds the numbers to value.rs.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local function text(name)
    local file = assert(io.open(here .. "/" .. name))
    local all = file:read("*a")
    file:close()
    return all
end
local Price = assert(loadstring(text("../rivals/Price.lua") .. "\nreturn Price", "=Price.lua"))()

local function decode(source)
    local at, value = 1, nil
    local function mark() at = source:find("%S", at) return source:sub(at, at) end
    local function list(close, one)
        local out = {}
        at = at + 1
        while mark() ~= close do
            if source:sub(at, at) == "," then at = at + 1 end
            one(out)
        end
        at = at + 1
        return out
    end
    function value()
        local first = mark()
        if first == "{" then
            return list("}", function(out)
                local key = value()
                assert(mark() == ":")
                at = at + 1
                out[key] = value()
            end)
        elseif first == "[" then
            return list("]", function(out) out[#out+1] = value() end)
        elseif first == '"' then
            local word
            word, at = source:match('^"([^"\\]*)"()', at)
            return assert(word, "a text with an escape")
        end
        local word
        word, at = source:match("^([%w%.%+%-]+)()", at)
        if word == "null" or word == "true" or word == "false" then return word == "true" end
        return assert(tonumber(word), word)
    end
    return value()
end

-- What the game shows a rival of itself, from a recorded board.
local speeds = {GAMESPEED_ONLINE = 50, GAMESPEED_QUICK = 67, GAMESPEED_STANDARD = 100, GAMESPEED_EPIC = 150, GAMESPEED_MARATHON = 300}
local function position(case)
    local board = case.board
    local last = board.seat.max_turns
    local seen = {lane = case.lane or nil, speed = speeds[board.seat.speed], era = board.world_era, turnsLeft = last and last - board.turn or 100,
        gold = board.gold, income = board.gold_per_turn, favor = board.favor, military = board.military, tourism = board.tourism_per_turn,
        luxuries = board.luxury_counts, stock = board.strategic_resources, accrual = board.strategic_resource_income, cap = case.strategic_cap,
        copies = board.seat.ruleset == "RULESET_STANDARD" or board.seat.ruleset == "RULESET_EXPANSION_1",
        works = {}, room = case.great_work_room, fuel = case.fuel, cities = {}}
    for i, city in ipairs(board.cities) do
        seen.cities[i] = {pop = city.pop, housing = city.housing, amenities = city.amenities, needed = city.amenities_needed, luxury = city.amenities_luxuries,
            turns = city.growth_turns, surplus = city.food_surplus, percent = city.happiness_yield_mult, loyalty = city.loyalty_per_turn, yields = city.yields}
        for _, work in ipairs(city.great_works or {}) do seen.works[work.object] = (seen.works[work.object] or 0) + 1 end
    end
    return Price.position(seen)
end

local path = "../../../data/fixtures/trade_price/cases.jsonl"
local lines, deals, never = {}, 0, 0
for line in text(path):gmatch("[^\n]+") do
    local case, prices = decode(line), {}
    local p = position(case)
    for i, deal in ipairs(case.deals) do
        local net, margin = Price.net(p, deal.give, deal.get, case.partner), Price.margin(p, deal.give, deal.get, case.partner)
        local known = case.prices[i]
        if arg[1] ~= "--write" then
            local where = "board " .. #lines + 1 .. ", deal " .. i .. ": "
            assert(known, where .. "no price in the file, run with --write")
            assert(net == -math.huge and not known[1] or known[1] and math.abs(net - known[1]) < 0.001, where .. "is worth " .. net .. ", the file says " .. tostring(known[1]))
            assert(math.abs(margin - known[2]) < 0.001, where .. "needs " .. margin .. ", the file says " .. known[2])
        end
        prices[i] = ("[%s,%.4f]"):format(net == -math.huge and "null" or ("%.4f"):format(net), margin)
        deals, never = deals + 1, never + (net == -math.huge and 1 or 0)
    end
    lines[#lines+1] = line:gsub('"prices":%[.*%]}$', '"prices":[' .. table.concat(prices, ",") .. "]}")
end
if arg[1] == "--write" then
    local file = assert(io.open(here .. "/" .. path, "w"))
    file:write(table.concat(lines, "\n"), "\n")
    file:close()
end
assert(#lines == 14 and deals == 196 and never > 10 and never < 60, "boards, deals and refusals: " .. #lines .. ", " .. deals .. ", " .. never)
