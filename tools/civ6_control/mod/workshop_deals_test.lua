-- What a CIVVIS rival says to a person's trade (Deals.lua), and how the game's trade screen is told (DealScreen.lua). The
-- prices themselves are in workshop_trade_price_test.lua. Run from the repository root under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local function text(name)
    local file = assert(io.open(here .. "/" .. name))
    local all = file:read("*a")
    file:close()
    return all
end
local setup = assert(text("workshop_rivals_test.lua"):match("^(.-)\nlocal h = world%(%)"), "expected the Workshop game fixture before its first match")
local _, report = assert(loadstring(setup .. "\nreturn script, report"))()
local reads = assert(report:match("(local function read%(.-\nend\n)"))
local part = assert(report:match("(local Price = {}\ndo\n.-\nfunction answerDeal%(.-\nend\nend\n)"))
local screen = text("../rivals/DealScreen.lua")
local loader = text("../rivals/DealLoader.lua")

local ME, RIVAL, OTHER = 0, 3, 4
local say = {PENDING = 0, PROPOSED = 1, ACCEPTED = 2, REJECTED = 3, ADJUSTED = 4, INSPECT = 5, EQUALIZE = 6, EQUALIZE_FAILED = 7, DEMANDED = 8}
local kinds = {GOLD = 11, RESOURCES = 12, AGREEMENTS = 13, GREATWORK = 14, CITIES = 15, CAPTIVE = 16, FAVOR = 17}
local pacts = {OPEN_BORDERS = 21, JOINT_WAR = 22}
local WINE, FURS, IRON = 1, 2, 3
local function constant(value) return function() return value end end
local function name(list, value) for key, one in pairs(list) do if one == value then return key end end end

local serial = 0
local function newDeal(from)
    local deal = {items = {}}
    function deal:AddItemOfType(kind, giver)
        serial = serial + 1
        local item = {id = serial, kind = kind, giver = giver, amount = 0, turns = 0}
        function item:GetID() return self.id end
        function item:GetType() return self.kind end
        function item:GetFromPlayerID() return self.giver end
        function item:GetAmount() return self.amount end
        function item:GetDuration() return self.turns end
        function item:GetValueType() return self.value end
        function item:GetSubType() return self.sub end
        function item:SetDuration(value) self.turns = value end
        function item:SetAmount(value)
            assert(value > 0 and value == math.floor(value), "an amount the game would refuse")
            self.amount = value
        end
        self.items[#self.items+1] = item
        return item
    end
    function deal:FindItemByID(id) for _, item in ipairs(self.items) do if item.id == id then return item end end end
    function deal:RemoveItemByID(id) for i, item in ipairs(self.items) do if item.id == id then return table.remove(self.items, i) end end end
    function deal:Items()
        local i = 0
        return function() i = i + 1 return self.items[i] end
    end
    function deal:Validate() end
    function deal:IsValid() return not self.wrong end
    -- "I give 1 gold, they give 20 favor", and "/t" behind what lasts.
    function deal:text()
        local list = {}
        for i, item in ipairs(self.items) do
            list[i] = (item.giver == ME and "I give " or "they give ") .. item.amount .. " " .. name(kinds, item.kind):lower() .. (item.turns > 0 and "/t" or "")
        end
        table.sort(list)
        return table.concat(list, ", ")
    end
    for _, one in ipairs(from or {}) do
        local item = deal:AddItemOfType(one.kind or one[2], one.giver or one[1])
        item.amount, item.turns, item.value, item.sub = one.amount or one[3] or 0, one.turns or one[4] or 0, one.value or one[5], one.sub or one[5]
    end
    return deal
end

-- One table with a rival of ours (3), and one of the game's own AI (4).
local function table_(late, copies)
    -- `told`: Civ VI tells each answer "twice", as an event and in the leader's words; or "once"; or both "inside" the call.
    local h = {turn = 40, ends = 251, state = 1, gold = 300, war = false, sent = {}, waiting = {}, told = "twice", printed = 0, memory = "jack|moonshot|12|0", ours = true, copies = copies}
    local function rows(list)
        for i, row in ipairs(list) do row.Index = i end
        return setmetatable(list, {__call = function()
            local i = 0
            return function() i = i + 1 return list[i] end
        end})
    end
    -- An Amphitheater with one book and room for another.
    local hall = {HasBuilding = function(_, i) return i == 31 end, GetNumGreatWorkSlots = constant(2), GetGreatWorkInSlot = function(_, _, slot) return slot == 0 and 900 or -1 end,
        GetGreatWorkTypeFromIndex = function(_, work) return work == 900 and 2 or -1 end, GetGreatWorkSlotType = constant(5)}
    local function city(pop, amenities)
        return {GetPopulation = constant(pop), GetYield = function(_, kind) return ({10, 6, 8, 5, 2})[kind] end, GetBuildings = constant(hall),
            GetCulturalIdentity = constant({GetLoyaltyPerTurn = constant(3)}), GetGrowth = constant({GetHousing = constant(pop + 3), GetAmenities = constant(amenities),
                GetAmenitiesNeeded = constant(math.ceil(pop / 2)), GetAmenitiesFromLuxuries = constant(1), GetTurnsUntilGrowth = constant(6),
                GetFoodSurplus = constant(3), GetHappinessNonFoodYieldModifier = constant(0)})}
    end
    local cities = {city(7, 4), city(5, 2), city(4, 2)}
    local function player(id)
        return {GetFavor = constant(40), GetTreasury = constant({GetGoldBalance = function() return id == ME and 250 or h.gold end, GetGoldYield = constant(25), GetTotalMaintenance = constant(5)}),
            GetStats = constant({GetMilitaryStrength = constant(200), GetTourism = constant(5)}), GetDiplomacy = constant({IsAtWarWith = function() return h.war end}),
            -- Without Gathering Storm a resource is a number of copies, and the two other calls do not exist.
            GetResources = constant(h.copies and {GetResourceAmount = function(_, i) return i == WINE and 2 or i == IRON and h.copies[id] or 0 end}
                or {GetResourceAmount = function(_, i) return i == WINE and 2 or i == IRON and 30 or 0 end, GetResourceStockpileCap = constant(50),
                GetResourceAccumulationPerTurn = constant(2)}),
            GetDiplomaticAI = constant({GetDiplomaticStateIndex = function() return h.state end}), GetCities = constant({Members = function() return ipairs(cities) end}),
            GetProperty = function(_, key) return key == "CivvisRivalsMemory1" and h.memory or "tourist|tourist|1|0" end}
    end
    local incoming, outgoing = newDeal(), newDeal()
    local shared = {CivvisRivalsAgent = constant("jack")}
    local env = setmetatable({ExposedMembers = shared, Players = {[ME] = player(ME), [RIVAL] = player(RIVAL), [OTHER] = player(OTHER)},
        inLineup = function(_, id) return id == RIVAL end, eligible = function(_, id) return h.ours and id == RIVAL end,
        Game = {GetLocalPlayer = constant(ME), GetCurrentGameTurn = function() return h.turn end,
            GetGameEndTurn = function() return h.ends end, GetEras = constant({GetCurrentEra = constant(2)})},
        GameConfiguration = {GetGameSpeedType = constant(1), GetMaxTurns = constant(500)}, YieldTypes = {PRODUCTION = 1, GOLD = 2, SCIENCE = 3, CULTURE = 4, FAITH = 5},
        DealProposalAction = say, DealItemTypes = kinds, DealAgreementTypes = pacts, DealDirection = {INCOMING = 1, OUTGOING = 2},
        GameInfo = {GameSpeeds = {{CostMultiplier = 50}}, DiplomaticStates = {{StateType = "DIPLO_STATE_NEUTRAL"}, {StateType = "DIPLO_STATE_DECLARED_FRIEND"}, {StateType = "DIPLO_STATE_ALLIED"}},
            Resources = rows({{ResourceType = "RESOURCE_WINE", ResourceClassType = "RESOURCECLASS_LUXURY"}, {ResourceType = "RESOURCE_FURS", ResourceClassType = "RESOURCECLASS_LUXURY"},
                {ResourceType = "RESOURCE_IRON", ResourceClassType = "RESOURCECLASS_STRATEGIC"}}),
            GreatWorks = {{GreatWorkObjectType = "GREATWORKOBJECT_PRODUCT"}, {GreatWorkObjectType = "GREATWORKOBJECT_WRITING"}},
            Building_GreatWorks = rows({{BuildingType = "BUILDING_AMPHITHEATER"}}), Buildings = {BUILDING_AMPHITHEATER = {Index = 31}},
            GreatWorkSlotTypes = {[5] = {GreatWorkSlotType = "GREATWORKSLOT_WRITING"}},
            GreatWork_ValidSubTypes = rows({{GreatWorkSlotType = "GREATWORKSLOT_WRITING", GreatWorkObjectType = "GREATWORKOBJECT_WRITING"}})},
        DealManager = {HasPendingDeal = function() return h.pending or false end,
            GetWorkingDeal = function(direction, me, other)
                assert(me == ME and other == h.with)
                return direction == 1 and incoming or outgoing
            end,
            CopyIncomingToOutgoingWorkingDeal = function() outgoing = newDeal(incoming.items) outgoing.wrong = h.wrong end,
            SendWorkingDeal = function(action, me, other)
                assert(me == ME and other == h.with)
                h.sent[#h.sent+1] = name(say, action)
                h.waiting[#h.waiting+1] = {action, newDeal(outgoing.items)}
                if h.told == "inside" then h:answer() end
            end}}, {__index = _G})
    env._G = env
    local answer = setfenv(assert(loadstring(reads .. part .. "return answerDeal", "=Deals.lua")), env)()
    shared.CivvisRivalsDeal = answer

    -- The trade screen, as far as our file touches it (DiplomacyDealView.lua:144-167, 2805-2837 in Gathering Storm).
    local listeners = {}
    env.Events = {DiplomacyIncomingDeal = {Add = function(fn) listeners[#listeners+1] = fn end, Remove = function(fn)
        for i = #listeners, 1, -1 do if listeners[i] == fn then table.remove(listeners, i) end end
    end}}
    env.ms_bIsDemand, env.print = false, function() h.printed = h.printed + 1 end
    function env.SetLeaderDialog(words) h.words = words end
    function env.OnDiplomacyIncomingDeal(from, _, action)
        assert(from == h.with)
        env.DealManager.CopyIncomingToOutgoingWorkingDeal()
        h.shown, h.words = action, "the game's own"
    end
    function env.ProposeWorkingDeal(auto) env.DealManager.SendWorkingDeal(auto and say.INSPECT or say.PROPOSED, ME, h.with) end
    function env.RequestEqualizeWorkingDeal() env.DealManager.SendWorkingDeal(say.EQUALIZE, ME, h.with) end
    function env.OnConfirmSetDealItemUnacceptable() env.DealManager.SendWorkingDeal(say.INSPECT, ME, h.with) end
    env.Events.DiplomacyIncomingDeal.Add(env.OnDiplomacyIncomingDeal)
    -- The screen's own last line takes ours in. Better Deal Window has that line switched off, and then only the loader does.
    local loaded = {}
    env.Events.LoadGameViewStateDone = {Add = function() error("this event never reaches a mod's screen (GROUNDING.md)") end}
    env.Events.LoadScreenClose = {Add = function(fn) loaded[#loaded+1] = fn end}
    env.ContextPtr = {GetID = constant("DiplomacyDealView"), IsHidden = constant(false)}
    function env.include(file)
        assert(file == "DiplomacyDealView_CivvisRivals")
        setfenv(assert(loadstring(screen, "=DealScreen.lua")), env)()
    end
    for _ = 1, 2 do setfenv(assert(loadstring(loader, "=DealLoader.lua")), env)() end
    assert(#loaded == 1, "the loader waits once, however often the screen's helpers take it in")
    local shipped = env.OnDiplomacyIncomingDeal
    if not late then env.include("DiplomacyDealView_CivvisRivals") end
    assert((env.OnDiplomacyIncomingDeal == shipped) == (late or false))
    local once = env.OnDiplomacyIncomingDeal
    loaded[1]()
    assert(env.OnDiplomacyIncomingDeal ~= shipped and (late or env.OnDiplomacyIncomingDeal == once), "ours goes in, and only once")
    assert(#listeners == 1 and listeners[1] == env.OnDiplomacyIncomingDeal, "the game tells ours instead of its own, not both")

    -- Civ VI takes everything, and asks for or offers nothing better, until a test says otherwise.
    function h.game(action) return action == say.EQUALIZE and say.EQUALIZE_FAILED or say.ACCEPTED end
    function h:answer()
        local one = table.remove(self.waiting, 1)
        local action = self.game(one[1], one[2])
        incoming = one[2]
        for _, fn in ipairs(listeners) do fn(self.with, ME, action) end
        if self.told ~= "once" then env.OnDiplomacyIncomingDeal(self.with, ME, action) end
    end
    -- The deal the person has on the table, and what the screen says to it.
    function h:offer(items, with)
        self.with, self.sent, self.waiting, self.shown, self.words = with or RIVAL, {}, {}, nil, nil
        outgoing = newDeal(items)
        env.ProposeWorkingDeal(true)
        return self:result()
    end
    function h:terms()
        env.RequestEqualizeWorkingDeal()
        return self:result()
    end
    function h:change(kind, amount, turns)
        local item = outgoing:AddItemOfType(kind, ME)
        item.amount, item.turns = amount, turns or 0
        env.ProposeWorkingDeal(true)
    end
    function h:result()
        for _ = 1, 9 do if #self.waiting > 0 then self:answer() end end
        assert(#self.waiting == 0, "it goes on and on: " .. table.concat(self.sent, " "))
        return (name(say, self.shown) or "nothing") .. (self.words == "the game's own" and "" or " " .. tostring(self.words)) .. ": " .. outgoing:text()
    end
    h.env, h.shared, h.ask = env, shared, answer
    return h
end
local function same(is, want) if is ~= want then error("got '" .. is .. "', want '" .. want .. "'", 2) end end
local G, F, R, A, W, C = kinds.GOLD, kinds.FAVOR, kinds.RESOURCES, kinds.AGREEMENTS, kinds.GREATWORK, kinds.CITIES

for n = 0, 5 do
    local h = table_(n > 2)
    h.told = ({"twice", "once", "inside"})[n % 3 + 1]
    -- Civ VI's AI lets 20 Favor go for one Gold. The rival does not, and names its price when it is asked.
    same(h:offer({{RIVAL, F, 20}, {ME, G, 1}}), "REJECTED LOC_DIPLO_DEAL_UNFAIR: I give 1 gold, they give 20 favor")
    same(h:terms(), "ADJUSTED: I give 116 gold, they give 20 favor")
    same(table.concat(h.sent, " "), "INSPECT EQUALIZE INSPECT")
    same(h:offer({{RIVAL, F, 20}, {ME, G, 116}}), "ACCEPTED: I give 116 gold, they give 20 favor")
    -- Civ VI has terms of its own, and they are too low.
    h.game = function(action, deal)
        if action ~= say.EQUALIZE then return say.ACCEPTED end
        deal:AddItemOfType(G, ME):SetAmount(10)
        return say.ADJUSTED
    end
    h:offer({{RIVAL, F, 20}})
    same(h:terms(), "ADJUSTED: I give 120 gold, they give 20 favor")
    -- They are good enough: they stand.
    h.game = function(action, deal)
        if action ~= say.EQUALIZE then return say.ACCEPTED end
        deal:AddItemOfType(G, ME):SetAmount(200)
        return say.ADJUSTED
    end
    h:offer({{RIVAL, F, 20}})
    same(h:terms(), "ADJUSTED: I give 200 gold, they give 20 favor")
    same(table.concat(h.sent, " "), "INSPECT EQUALIZE")
    -- Civ VI refuses the rival's price as well.
    h.game = function(action, deal)
        if action == say.EQUALIZE then return say.EQUALIZE_FAILED end
        return deal:text():find("I give 1 gold", 1, true) and say.ACCEPTED or say.REJECTED
    end
    h:offer({{RIVAL, F, 20}, {ME, G, 1}})
    same(h:terms(), "EQUALIZE_FAILED: I give 116 gold, they give 20 favor")
    same(table.concat(h.sent, " "), "INSPECT EQUALIZE INSPECT")
    -- Asked once more, the rival answers anew.
    h.game = function(action, deal)
        if action ~= say.EQUALIZE then return say.ACCEPTED end
        for _, item in ipairs(deal.items) do if item.kind == G then item.amount = 60 end end
        return say.ADJUSTED
    end
    same(h:terms(), "ADJUSTED: I give 120 gold, they give 20 favor")
    -- Civ VI answers the rival's price with a lower one: no.
    h.game = function(action, deal)
        if action == say.EQUALIZE then return say.EQUALIZE_FAILED end
        if deal:text():find("I give 1 gold", 1, true) then return say.ACCEPTED end
        for _, item in ipairs(deal.items) do if item.kind == G then item.amount = 90 end end
        return say.ADJUSTED
    end
    h:offer({{RIVAL, F, 20}, {ME, G, 1}})
    same(h:terms(), "EQUALIZE_FAILED: I give 90 gold, they give 20 favor")
    same(table.concat(h.sent, " "), "INSPECT EQUALIZE INSPECT")
end

local h = table_()
-- Civ VI may even go back to the deal the rival has just turned down.
h.game = function(action, deal)
    if action == say.EQUALIZE then return say.EQUALIZE_FAILED end
    for _, item in ipairs(deal.items) do if item.kind == G then item.amount = 1 end end
    return say.ADJUSTED
end
h:offer({{RIVAL, F, 20}, {ME, G, 1}})
same(h:terms(), "EQUALIZE_FAILED: I give 1 gold, they give 20 favor")
-- Its own word stands when the rival has named no terms.
function h.game() return say.ACCEPTED end
h:offer({{RIVAL, F, 20}, {ME, G, 200}})
same(h:terms(), "ACCEPTED: I give 200 gold, they give 20 favor")
function h.game(action) return action == say.EQUALIZE and say.EQUALIZE_FAILED or say.ACCEPTED end
-- A deal that is worth it stands as Civ VI answered it. Its last copy of a luxury costs more than a spare one.
same(h:offer({{RIVAL, R, 1, 30, WINE}, {ME, G, 3, 30}}), "ACCEPTED: I give 3 gold/t, they give 1 resources/t")
same(h:offer({{RIVAL, R, 2, 30, WINE}, {ME, G, 3, 30}}), "REJECTED LOC_DIPLO_DEAL_UNFAIR: I give 3 gold/t, they give 2 resources/t")
same(h:offer({{RIVAL, A, 0, 30, pacts.OPEN_BORDERS}, {ME, A, 0, 30, pacts.OPEN_BORDERS}}), "ACCEPTED: I give 0 agreements/t, they give 0 agreements/t")
-- A gift is taken.
same(h:offer({{ME, R, 1, 30, FURS}}), "ACCEPTED: I give 1 resources/t")
same(h:terms(), "EQUALIZE_FAILED: I give 1 resources/t")
-- What a war would take back is a loan. A stranger gets a small one, a friend any that pays.
same(h:offer({{RIVAL, G, 300}, {ME, G, 20, 30}}), "REJECTED LOC_DIPLO_DEAL_UNFAIR: I give 20 gold/t, they give 300 gold")
same(h:terms(), "EQUALIZE_FAILED: I give 20 gold/t, they give 300 gold")
same(h:offer({{RIVAL, G, 60}, {ME, G, 5, 30}}), "ACCEPTED: I give 5 gold/t, they give 60 gold")
h.gold = 100
same(h:offer({{RIVAL, G, 50}, {ME, G, 5, 30}}), "ACCEPTED: I give 5 gold/t, they give 50 gold")
h.gold = 300
for _, state in ipairs({2, 3}) do
    h.state = state
    same(h:offer({{RIVAL, G, 300}, {ME, G, 20, 30}}), "ACCEPTED: I give 20 gold/t, they give 300 gold")
end
h.state = 1
-- For a luxury it pays by the turn what it would not lend.
same(h:offer({{RIVAL, G, 200}, {ME, R, 1, 30, FURS}}), "REJECTED LOC_DIPLO_DEAL_UNFAIR: I give 1 resources/t, they give 200 gold")
same(h:terms(), "ADJUSTED: I give 1 resources/t, they give 5 gold/t, they give 50 gold")
-- It leaves out what it no longer has to pay.
h.state = 2
h:offer({{RIVAL, F, 29}, {RIVAL, G, 20}, {ME, R, 1, 30, FURS}})
same(h:terms(), "ADJUSTED: I give 1 resources/t, I give 10 gold, they give 29 favor")
h.state = 1
-- A war has no price in Gold, but not every sum comes with it.
same(h:offer({{RIVAL, A, 0, 0, pacts.JOINT_WAR}, {ME, A, 0, 0, pacts.JOINT_WAR}}), "ACCEPTED: I give 0 agreements, they give 0 agreements")
assert(h:offer({{RIVAL, A, 0, 0, pacts.JOINT_WAR}, {RIVAL, G, 290}, {ME, A, 0, 0, pacts.JOINT_WAR}}):match("^REJECTED LOC_DIPLO_DEAL_UNFAIR"))
assert(h:terms():match("^EQUALIZE_FAILED"), "and it has no terms for it")
-- Disguising 20 Favor for 1 Gold with a trivial extra item or a pact is still refused.
assert(h:offer({{RIVAL, F, 20}, {RIVAL, A, 0, 0, pacts.JOINT_WAR}, {ME, G, 1}, {ME, A, 0, 0, pacts.JOINT_WAR}}):match("^REJECTED LOC_DIPLO_DEAL_UNFAIR"))
assert(h:offer({{RIVAL, F, 20}, {RIVAL, A, 0, 0, pacts.JOINT_WAR}, {ME, G, 116}, {ME, A, 0, 0, pacts.JOINT_WAR}}):match("^ACCEPTED"))
assert(h:offer({{RIVAL, F, 20}, {ME, G, 1}, {ME, W, 0, 0, 1}}):match("^REJECTED LOC_DIPLO_DEAL_UNFAIR"))
assert(h:offer({{RIVAL, F, 20}, {ME, G, 1}, {ME, kinds.CAPTIVE, 0, 0, 1}}):match("^REJECTED LOC_DIPLO_DEAL_UNFAIR"))
assert(h:offer({{RIVAL, F, 20}, {ME, G, 1}, {ME, R, 1, 0, IRON}}):match("^REJECTED LOC_DIPLO_DEAL_UNFAIR"))
assert(h:offer({{RIVAL, F, 20}, {ME, G, 1}, {ME, A, 0, 30, pacts.OPEN_BORDERS}}):match("^REJECTED LOC_DIPLO_DEAL_UNFAIR"))
-- Without Gathering Storm a deal lends a copy of Iron, and the rival has none: 30 turns of it are worth 40 Gold, not 8.
do
    local base = table_(nil, {[ME] = 1, [RIVAL] = 0})
    assert(base:offer({{RIVAL, G, 30}, {ME, R, 1, 30, IRON}}):match("^ACCEPTED"), "30 Gold for its first copy")
    assert(base:offer({{RIVAL, G, 60}, {ME, R, 1, 30, IRON}}):match("^REJECTED LOC_DIPLO_DEAL_UNFAIR"), "60 Gold are too much")
    -- Its only copy is not for sale at the price of one unit, a third one is.
    local only = table_(nil, {[ME] = 0, [RIVAL] = 1})
    assert(only:offer({{RIVAL, R, 1, 30, IRON}, {ME, G, 20}}):match("^REJECTED LOC_DIPLO_DEAL_UNFAIR"), "its only copy for 20 Gold")
    assert(only:offer({{RIVAL, R, 1, 30, IRON}, {ME, G, 60}}):match("^ACCEPTED"), "its only copy for 60 Gold")
    local many = table_(nil, {[ME] = 0, [RIVAL] = 3})
    assert(many:offer({{RIVAL, R, 1, 30, IRON}, {ME, G, 20}}):match("^ACCEPTED"), "a spare copy for 20 Gold")
end
-- A pact does not bypass the stranger loan limit either.
assert(h:offer({{RIVAL, A, 0, 0, pacts.JOINT_WAR}, {RIVAL, G, 300}, {ME, A, 0, 0, pacts.JOINT_WAR}, {ME, G, 20, 30}}):match("^REJECTED LOC_DIPLO_DEAL_UNFAIR"))
-- Nor has a city. Civ VI's AI decides, once the rival gets anything for its own.
assert(h:offer({{RIVAL, G, 290}, {ME, C, 0, 0, 7}}):match("^ACCEPTED"))
assert(h:offer({{RIVAL, C, 0, 0, 7}, {ME, G, 1}}):match("^REJECTED"))
assert(h:offer({{RIVAL, C, 0, 0, 7}, {ME, G, 9}}):match("^ACCEPTED"))
-- A Corporation's Product neither.
assert(h:offer({{RIVAL, W, 0, 0, 1}, {ME, G, 1}}):match("^REJECTED"))
assert(h:offer({{RIVAL, W, 0, 0, 1}, {ME, G, 9}}):match("^ACCEPTED"))
-- And when the rival is the one to get a Product or its captured Spy, Civ VI's AI decides as well. It was refused at any sum.
local S = kinds.CAPTIVE
for _, mine in ipairs({{ME, W, 0, 0, 1}, {ME, S, 0, 0, 1}}) do
    for _, deal in ipairs({{{RIVAL, G, 1}}, {{RIVAL, G, 200}}, {{RIVAL, G, 5, 30}}, {{RIVAL, S, 0, 0, 2}}, {{RIVAL, W, 0, 0, 1}}, {{RIVAL, C, 0, 0, 7}}}) do
        deal[#deal+1] = mine
        assert(h:offer(deal):match("^ACCEPTED"), "the game's word stands")
        h:offer(deal)
        local ours = h:terms()
        h.ours = false
        h:offer(deal)
        same(ours, h:terms())
        h.ours = true
    end
    -- With goods of ours that have a price the deal has to be fair, and a stranger still borrows no more than it may.
    for _, goods in ipairs({{RIVAL, F, 20}, {RIVAL, R, 1, 30, FURS}, {RIVAL, R, 10, 0, IRON}, {RIVAL, W, 0, 0, 2}, {RIVAL, A, 0, 30, pacts.OPEN_BORDERS}}) do
        assert(h:offer({goods, mine, {ME, G, 1}}):match("^REJECTED LOC_DIPLO_DEAL_UNFAIR"), "no cover for underpriced goods")
    end
    assert(h:offer({{RIVAL, G, 300}, mine, {ME, G, 20, 30}}):match("^REJECTED LOC_DIPLO_DEAL_UNFAIR"), "nor for a loan")
end

-- A Great Work costs most on the way to a Culture victory. The mod remembers the plan of a rival it plays itself.
local book = {{RIVAL, W, 0, 0, 2}, {ME, G, 1}}
h:offer(book)
same(h:terms(), "ADJUSTED: I give 96 gold, they give 0 greatwork")
book[2][3] = 96
assert(h:offer(book):match("^ACCEPTED"))
h.memory = "jack|tourist|12|0"
assert(h:offer(book):match("^REJECTED"))
h.ours = false
assert(h:offer(book):match("^ACCEPTED"), "another program plays this rival and keeps its plan to itself")
h.ours, h.memory = true, "jack|moonshot|12|0"
-- It pays by the turn to the end of the game, which is not the 500 of the setup screen's box:
-- turn 250 at Online, and 457 for a game that began in the Information era.
local function price(turn, ends)
    h.turn, h.ends, book[2][3] = turn, ends, 1
    h:offer(book)
    return tonumber(h:terms():match("I give (%d+) gold,"))
end
assert(price(250, 251) < price(240, 251) and price(240, 251) < 60, price(250, 251) .. " " .. price(240, 251))
same(price(220, 458), 96)
same(price(300, 0), 96)
h.turn, h.ends, book[2][3] = 40, 251, 96
-- The terms begin with what Civ VI's AI put on the table.
h.game = function(action, deal)
    if action ~= say.EQUALIZE then return say.ACCEPTED end
    local item = deal:AddItemOfType(R, ME)
    item.value, item.amount, item.turns = FURS, 1, 30
    return say.ADJUSTED
end
h.gold = 3000
h:offer({{RIVAL, F, 20}, {RIVAL, G, 200}})
assert(h:terms():match("I give 1 resources/t"), h:terms())
h.gold = 300
-- Nothing is sent while the last deal is under way, or when the game would not take the rival's terms.
function h.game(action) return action == say.EQUALIZE and say.EQUALIZE_FAILED or say.ACCEPTED end
h:offer({{RIVAL, F, 20}, {ME, G, 1}})
h.pending = true
same(h:terms(), "EQUALIZE_FAILED: I give 1 gold, they give 20 favor")
h.pending, h.wrong = false, true
assert(h:terms():match("^EQUALIZE_FAILED"))
same(table.concat(h.sent, " "), "INSPECT EQUALIZE EQUALIZE")
h.wrong = false

-- What Civ VI's AI refuses stays refused, whatever the price.
h.game = function(action) return action == say.EQUALIZE and say.EQUALIZE_FAILED or say.REJECTED end
same(h:offer({{RIVAL, F, 20}, {ME, G, 240}}), "REJECTED: I give 240 gold, they give 20 favor")
same(h:terms(), "EQUALIZE_FAILED: I give 240 gold, they give 20 favor")
same(table.concat(h.sent, " "), "INSPECT EQUALIZE")
-- So does a deal the rival turned down before for its own price.
same(h:offer({{RIVAL, F, 20}, {ME, G, 1}}), "REJECTED: I give 1 gold, they give 20 favor")
same(h:terms(), "EQUALIZE_FAILED: I give 1 gold, they give 20 favor")
same(table.concat(h.sent, " "), "INSPECT EQUALIZE")

-- The person changes the deal while the rival's own terms are out: the last word is on the person's deal.
h = table_()
h:offer({{RIVAL, F, 20}, {ME, G, 1}})
h.env.RequestEqualizeWorkingDeal()
h:answer()
h:change(G, 9, 30)
same(h:result(), "ACCEPTED: I give 116 gold, I give 9 gold/t, they give 20 favor")

-- Quick Deals asks the same rival behind the closed screen, after the person has asked here what it would take.
h = table_()
h:offer({{RIVAL, F, 20}, {ME, G, 1}})
h.env.ContextPtr = {IsHidden = function() return true end}
h.env.RequestEqualizeWorkingDeal()
h:answer()
same(table.concat(h.sent, " "), "INSPECT EQUALIZE")

-- A row of Quick Deals that both have agreed to opens here. Civ VI's AI may refuse it now; the rival's own price still counts.
h = table_()
function h.game() return say.REJECTED end
h.shared.CivvisRivalsQDState = {hasAgreed = function(me, other) return me == ME and other == RIVAL and h.agreed end}
same(h:offer({{RIVAL, G, 20}, {ME, R, 1, 30, FURS}}), "REJECTED: I give 1 resources/t, they give 20 gold")
h.agreed = true
same(h:offer({{RIVAL, G, 20}, {ME, R, 1, 30, FURS}}), "ADJUSTED: I give 1 resources/t, they give 20 gold")
same(h:offer({{RIVAL, F, 20}, {ME, G, 1}}), "REJECTED LOC_DIPLO_DEAL_UNFAIR: I give 1 gold, they give 20 favor")

-- "Stop Asking" sends INSPECT directly: clear equalize state so the reinspection is weighed fresh.
h = table_()
h:offer({{RIVAL, F, 20}, {ME, G, 1}})
same(h:terms(), "ADJUSTED: I give 116 gold, they give 20 favor")
h.env.DealManager.GetWorkingDeal(2, ME, RIVAL).items[2]:SetAmount(1)
h.env.OnConfirmSetDealItemUnacceptable()
same(h:result(), "REJECTED LOC_DIPLO_DEAL_UNFAIR: I give 1 gold, they give 20 favor")

-- A peace, a rival of the game's own AI, a demand, and a game without our AI: the game's answer stands.
local cheap = {{RIVAL, F, 20}, {ME, G, 1}}
h.war = true
assert(h:offer(cheap):match("^ACCEPTED"))
h.war = false
assert(h:offer({{OTHER, F, 20}, {ME, G, 1}}, OTHER):match("^ACCEPTED"))
h.with = RIVAL
assert(h.ask(RIVAL, OTHER, say.ACCEPTED) == nil, "a deal with another person at this computer")
h.env.ms_bIsDemand = true
assert(h:offer(cheap):match("^ACCEPTED"))
h.env.ms_bIsDemand = false
assert(h:offer(cheap):match("^REJECTED"))
local ours = h.shared.CivvisRivalsDeal
h.shared.CivvisRivalsDeal = nil
assert(h:offer(cheap):match("^ACCEPTED"))
-- A fault of ours is told in the log and costs nobody a deal.
h.shared.CivvisRivalsDeal = function() error("broken") end
assert(h.printed == 0 and h:offer(cheap):match("^ACCEPTED") and h.printed == 2)
h.shared.CivvisRivalsDeal = ours

-- A trade screen that another mod has replaced may lack what ours needs. Then nothing is touched.
local bare = setmetatable({ExposedMembers = {}, Events = {}}, {__index = _G})
bare.ContextPtr = {GetID = constant("TopPanel")}
setfenv(assert(loadstring(loader, "=DealLoader.lua")), bare)()
setfenv(assert(loadstring(screen, "=DealScreen.lua")), bare)()
assert(rawget(bare, "ProposeWorkingDeal") == nil and rawget(bare, "OnDiplomacyIncomingDeal") == nil)
