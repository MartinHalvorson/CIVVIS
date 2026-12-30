-- What a rival offers another rival for a luxury (Swaps.lua), and that a person is never asked. No price of the rivals' own is
-- loaded here, as for a rival that Civ VI plays: workshop_fair_swaps_test.lua has the ones CIVVIS plays.
-- Run from the repository root under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"), "expected the Workshop game fixture before its first match")
file:close()
local script, report = assert(loadstring(setup .. "\nreturn script, report"))()
local reads = assert(report:match("(local function read%(.-\nend\n)"))
local swaps = assert(report:match("(local swapLuxuries, fairTerms\ndo\n.-\nfunction swapLuxuries%(id%).-\nend\nend\n)"))
local function constant(value) return function() return value end end
local SILK, DYES, WINE, IRON = 1, 2, 3, 4
local RESOURCES, GOLD = "resources", "gold"
local resources = {{ResourceClassType = "RESOURCECLASS_LUXURY"}, {ResourceClassType = "RESOURCECLASS_LUXURY"}, {ResourceClassType = "RESOURCECLASS_LUXURY"}, {ResourceClassType = "RESOURCECLASS_STRATEGIC"}}
for i, row in ipairs(resources) do row.Index = i end

-- Seat 1 asks. `has[id]`: how many of each resource a player can trade; `income`, `war`, `unmet`, `people` by seat.
local function table_(more)
    local h = {turn = 50, has = {{}, {}, {}}, income = 40, war = {}, unmet = {}, people = {}, sent = {}, refuse = false}
    for name, value in pairs(more or {}) do h[name] = value end
    local players = {}
    for id = 1, #h.has do
        players[id] = {GetID = constant(id), IsHuman = function() return h.people[id] == true end,
            GetResources = constant({GetResourceAmount = function(_, i) return h.has[id][i] or 0 end}),
            GetDiplomacy = constant({HasMet = function(_, other) return not h.unmet[other] end, IsAtWarWith = function(_, other) return h.war[other] == true end}),
            GetTreasury = constant({GetGoldBalance = function() return h.balance end, GetGoldYield = function() return h.income + 10 end, GetTotalMaintenance = constant(10)})}
    end
    local deal
    local env = setmetatable({Players = players, eligible = function(player) return not player:IsHuman() end, GameInfo = {Resources = resources, GlobalParameters = h.parameters},
        Game = {GetCurrentGameTurn = function() return h.turn end}, PlayerManager = {GetAliveMajors = constant(players)},
        DealItemTypes = {RESOURCES = RESOURCES, GOLD = GOLD}, DealDirection = {OUTGOING = 1}, DealProposalAction = {PROPOSED = 1},
        DealManager = {
            GetPossibleDealItems = function(from, to, kind)
                assert(kind == RESOURCES and from ~= to)
                local list = {}
                for i, amount in pairs(h.has[from]) do list[#list+1] = {ForType = i, MaxAmount = amount, IsValid = true} end
                return list
            end,
            ClearWorkingDeal = function() deal = nil end,
            GetWorkingDeal = function(_, from, to)
                deal = deal or {from = from, to = to, items = {}, AddItemOfType = function(self, kind, giver)
                    local item = {kind = kind, giver = giver}
                    function item:SetValueType(value) self.value = value end
                    function item:SetAmount(value) self.amount = value end
                    function item:GetAmount() return h.clipped and self.amount - 1 or self.amount end
                    function item:GetDuration() return h.ignored and 30 or self.turns end
                    function item:GetMaxAmount() assert(self.turns == 0) return h.cap or 1000 end
                    function item:SetDuration(value) self.turns = value end
                    self.items[#self.items+1] = item
                    return item
                end, IsValid = function() return not h.invalid end}
                return deal
            end,
            SendWorkingDeal = function(_, from, to) assert(deal.from == from and deal.to == to) h.sent[#h.sent+1] = deal end}}, {__index = _G})
    local ask = setfenv(assert(loadstring(reads .. swaps .. "return swapLuxuries", "=Swaps.lua")), env)()
    -- The offers of one turn as text: "2: silk 1 for dyes 1".
    function h:ask(id)
        self.sent = {}
        ask(id or 1)
        local list = {}
        for i, one in ipairs(self.sent) do
            local mine, theirs = one.items[1], one.items[2]
            assert(#one.items == 2 and mine.giver == (id or 1) and theirs.giver == one.to and theirs.turns == 30)
            assert(mine.turns == (h.cash and mine.kind == GOLD and 0 or 30))
            list[i] = one.to .. ": " .. (mine.kind == GOLD and "gold" or mine.value) .. " " .. mine.amount .. " for " .. theirs.value .. " " .. theirs.amount
        end
        return table.concat(list, ", ")
    end
    return h
end

-- A spare luxury for a spare luxury.
local h = table_({has = {{[SILK] = 3}, {[DYES] = 2}}})
assert(h:ask() == "2: 1 1 for 2 1")
-- Refused: not asked again for ten turns, and Gold is offered instead.
h.turn = 51
assert(h:ask() == "2: gold 2 for 2 1")
h.turn = 60
assert(h:ask() == "2: 1 1 for 2 1", "ten turns later")
-- Neither gives its last copy, nor takes what it has, nor anything but a luxury.
assert(table_({has = {{[SILK] = 1}, {[DYES] = 1}}}):ask() == "")
assert(table_({has = {{[SILK] = 2, [DYES] = 1}, {[DYES] = 3}}}):ask() == "")
assert(table_({has = {{[SILK] = 2}, {[IRON] = 9}}}):ask() == "")
assert(table_({has = {{[SILK] = 2}, {[SILK] = 1, [DYES] = 2}}}):ask() == "2: gold 2 for 2 1", "the other one has silk already")
-- Gold a turn: two, then two more after every refusal, up to eight, and only what it can spare.
h = table_({has = {{}, {[DYES] = 2}}})
for i, price in ipairs({2, 4, 6, 8}) do assert(h:ask() == "2: gold " .. price .. " for 2 1") h.turn = h.turn + 1 end
assert(h:ask() == "", "not more than eight")
h.turn = h.turn + 12
assert(h:ask() == "2: gold 2 for 2 1", "from the start again")
assert(table_({has = {{}, {[DYES] = 2}}, income = 21}):ask() == "")
assert(table_({has = {{}, {[DYES] = 2}}, income = 22}):ask() == "2: gold 2 for 2 1")
-- One offer to a rival a turn, and no copy promised twice.
assert(table_({has = {{[SILK] = 2}, {[DYES] = 2}, {[WINE] = 2}}}):ask() == "2: 1 1 for 2 1, 3: gold 2 for 3 1")
assert(table_({has = {{[SILK] = 3}, {[DYES] = 2}, {[DYES] = 2}}}):ask() == "2: 1 1 for 2 1", "one kind of luxury is enough once")
-- Never a person, an enemy or somebody it has not met. A person's own seat sends nothing.
assert(table_({has = {{[SILK] = 3}, {[DYES] = 2}}, people = {[2] = true}}):ask() == "")
assert(table_({has = {{[SILK] = 3}, {[DYES] = 2}}, war = {[2] = true}}):ask() == "")
assert(table_({has = {{[SILK] = 3}, {[DYES] = 2}}, unmet = {[2] = true}}):ask() == "")
assert(table_({has = {{[SILK] = 3}, {[DYES] = 2}}, people = {true}}):ask() == "")
assert(table_({has = {{[SILK] = 3}, {[DYES] = 2}}, invalid = true}):ask() == "", "the game says the offer is not possible")
-- The private lobby marks both the monitored and immediate-only games.
-- Preserve the 30-turn resource side and never promise the same cash twice.
local function private(settings)
    settings.parameters = {CIVVIS_CPL_UNASSISTED = {Value = "1"}}
    settings.cash = true
    settings.has = settings.has or {{}, {[DYES] = 2}}
    return table_(settings)
end
h = private({balance = 300})
for _, total in ipairs({60, 120, 180, 240}) do
    assert(h:ask() == "2: gold " .. total .. " for 2 1")
    h.turn = h.turn + 1
end
assert(h:ask() == "")
assert(private({balance = 120}):ask() == "2: gold 60 for 2 1")
assert(private({balance = 119}):ask() == "")
assert(private({}):ask() == "", "no treasury reading")
assert(private({balance = 400, income = 21}):ask() == "")
assert(private({balance = 400, cap = 59}):ask() == "")
assert(private({balance = 400, ignored = true}):ask() == "")
assert(private({balance = 400, clipped = true}):ask() == "")
assert(private({balance = 400, invalid = true}):ask() == "")
assert(private({balance = 170, has = {{}, {[DYES] = 2}, {[WINE] = 2}}}):ask() == "2: gold 60 for 2 1")
assert(private({balance = 180, has = {{}, {[DYES] = 2}, {[WINE] = 2}}}):ask() == "2: gold 60 for 2 1, 3: gold 60 for 3 1")
assert(private({balance = 0, has = {{[SILK] = 2}, {[DYES] = 2}}}):ask() == "2: 1 1 for 2 1")
assert(table_({has = {{}, {[DYES] = 2}}, parameters = {CIVVIS_CPL_UNASSISTED = {Value = "0"}}}):ask()
    == "2: gold 2 for 2 1")
print("workshop_swaps_test: ok")
