-- Exercise CIVVIS AI fix's Quick Deals integration (QuickDeals.lua + Deals.lua + Price.lua)
-- alongside the standard deal screen (DealScreen.lua) under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local function text(name)
    local file = assert(io.open(here .. "/" .. name))
    local all = file:read("*a")
    file:close()
    return all
end

local setup = assert(text("workshop_rivals_test.lua"):match("^(.-)\nlocal h = world%(%)"))
local _, report = assert(loadstring(setup .. "\nreturn script, report"))()
local reads = assert(report:match("(local function read%(.-\nend\n)"))
local dealsPart = assert(report:match("(local Price = {}\ndo\n.-\nfunction answerDeal%(.-\nend\nend\n)"))
local screenSrc = text("../rivals/DealScreen.lua")
local qdSrc = text("../rivals/QuickDeals.lua")

local ME, RIVAL, RIVAL2, STOCK = 0, 2, 3, 4
local say = {PENDING = 0, PROPOSED = 1, ACCEPTED = 2, REJECTED = 3, ADJUSTED = 4, INSPECT = 5, EQUALIZE = 6, EQUALIZE_FAILED = 7, DEMANDED = 8}
local kinds = {GOLD = 11, RESOURCES = 12, AGREEMENTS = 13, GREATWORK = 14, CITIES = 15, CAPTIVE = 16, FAVOR = 17}
local pacts = {OPEN_BORDERS = 21, JOINT_WAR = 22}
local validation = {VALID = 0, INVALID = 1}
local WINE, FURS, IRON = 1, 2, 3

local function constant(v) return function() return v end end

local function callbacks()
    local list = {}
    return setmetatable({
        list = list,
        Add = function(fn) list[#list + 1] = fn end,
        Remove = function(fn)
            for i = #list, 1, -1 do
                if list[i] == fn then table.remove(list, i) end
            end
        end,
    }, {
        __call = function(_, ...)
            local copy = {}
            for i, fn in ipairs(list) do copy[i] = fn end
            for _, fn in ipairs(copy) do fn(...) end
        end,
    })
end

local function harness()
    local h = {
        turn = 40,
        ends = 251,
        state = {[RIVAL] = 1, [RIVAL2] = 2, [STOCK] = 1},
        gold = {[ME] = 250, [RIVAL] = 300, [RIVAL2] = 300, [STOCK] = 300},
        income = {[ME] = 20, [RIVAL] = 20, [RIVAL2] = 20, [STOCK] = 20},
        favor = {[ME] = 30, [RIVAL] = 40, [RIVAL2] = 40, [STOCK] = 40},
        wine = {[ME] = 0, [RIVAL] = 2, [RIVAL2] = 2, [STOCK] = 2},
        furs = {[ME] = 2, [RIVAL] = 0, [RIVAL2] = 0, [STOCK] = 0},
        war = {},
        pending = {},
        sessions = {},
        drafts = {},
        incoming = {},
        probes = {},
        nativeAccepts = {},
        detailsOpened = {},
        -- Civ VI answers later, in the order it was asked. `slow`: only when a test says so.
        slow = false,
        mail = {},
        sent = {},
        -- What Civ VI's AI asks for or offers for a one-sided deal, nil when it has no terms; and whether it takes a whole one.
        civTerms = function() return 1, 0 end,
        civTakes = constant(true),
        nativeExchangeAI = 210,
        nativeExchangeHuman = 10,
        lane = {[RIVAL] = "jack", [RIVAL2] = "swing"},
        memory = {[RIVAL] = "jack|moonshot|12|0", [RIVAL2] = "swing|swing|12|0"},
    }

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
            function item:SetValueType(v) self.value = v end
            function item:SetSubType(v) self.sub = v end
            function item:SetDuration(v) self.turns = v end
            function item:SetAmount(v)
                assert(v > 0 and v == math.floor(v), "invalid deal amount " .. tostring(v))
                self.amount = v
            end
            function item:GetMaxAmount()
                if self.kind == kinds.GOLD then
                    if self.turns > 0 then return math.max(0, h.income[self.giver] or 0) end
                    return math.max(0, h.gold[self.giver] or 0)
                elseif self.kind == kinds.FAVOR then
                    return h.favor[self.giver] or 0
                elseif self.kind == kinds.RESOURCES then
                    if self.value == WINE then return h.wine[self.giver] or 0 end
                    if self.value == FURS then return h.furs[self.giver] or 0 end
                    return 20
                end
                return 1
            end
            function item:IsValid() return true end
            self.items[#self.items + 1] = item
            return item
        end
        function deal:FindItemByID(id)
            for _, item in ipairs(self.items) do if item.id == id then return item end end
        end
        function deal:RemoveItemByID(id)
            for i, item in ipairs(self.items) do
                if item.id == id then return table.remove(self.items, i) end
            end
        end
        function deal:Items()
            local i = 0
            return function() i = i + 1; return self.items[i] end
        end
        function deal:GetItemCount(fromPid)
            if not fromPid then return #self.items end
            local n = 0
            for _, item in ipairs(self.items) do if item.giver == fromPid then n = n + 1 end end
            return n
        end
        function deal:Validate()
            if self.wrong then return validation.INVALID end
            for _, item in ipairs(self.items) do
                if item.kind == kinds.GOLD and (item.amount <= 0 or item.amount > item:GetMaxAmount()) then
                    return validation.INVALID
                end
                if item.kind == kinds.FAVOR and (item.amount <= 0 or item.amount > item:GetMaxAmount()) then
                    return validation.INVALID
                end
            end
            return validation.VALID
        end
        function deal:IsValid() return self:Validate() == validation.VALID end
        for _, one in ipairs(from or {}) do
            local item = deal:AddItemOfType(one.kind or one[2], one.giver or one[1])
            item.amount = one.amount or one[3] or 0
            item.turns = one.turns or one[4] or 0
            item.value = one.value or one[5]
            item.sub = one.sub or one[5]
        end
        return deal
    end
    h.newDeal = newDeal

    local function rows(list)
        for i, row in ipairs(list) do row.Index = i end
        return setmetatable(list, {__call = function()
            local i = 0
            return function() i = i + 1; return list[i] end
        end})
    end

    local hall = {
        HasBuilding = function(_, i) return i == 31 end,
        GetNumGreatWorkSlots = constant(2),
        GetGreatWorkInSlot = function(_, _, slot) return slot == 0 and 900 or -1 end,
        GetGreatWorkTypeFromIndex = function(_, work) return work == 900 and 2 or -1 end,
        GetGreatWorkSlotType = constant(5),
    }
    local function city(pop, amenities)
        return {
            GetPopulation = constant(pop),
            GetYield = function(_, kind) return ({10, 6, 8, 5, 2})[kind] end,
            GetBuildings = constant(hall),
            GetCulturalIdentity = constant({GetLoyaltyPerTurn = constant(3)}),
            GetGrowth = constant({
                GetHousing = constant(pop + 3),
                GetAmenities = constant(amenities),
                GetAmenitiesNeeded = constant(math.ceil(pop / 2)),
                GetAmenitiesFromLuxuries = constant(1),
                GetTurnsUntilGrowth = constant(6),
                GetFoodSurplus = constant(3),
                GetHappinessNonFoodYieldModifier = constant(0),
            }),
        }
    end
    local cities = {city(7, 4), city(5, 2), city(4, 2)}

    local function player(id)
        return {
            GetID = constant(id),
            IsAlive = constant(true),
            IsMajor = constant(true),
            IsHuman = constant(id == ME),
            GetFavor = function() return h.favor[id] or 0 end,
            GetTreasury = constant({
                GetGoldBalance = function() return h.gold[id] or 0 end,
                GetGoldYield = function() return (h.income[id] or 0) + 5 end,
                GetTotalMaintenance = constant(5),
            }),
            GetStats = constant({GetMilitaryStrength = constant(200), GetTourism = constant(5)}),
            GetDiplomacy = constant({
                HasMet = constant(true),
                IsAtWarWith = function(_, other) return h.war[id .. ":" .. other] == true or h.war[other .. ":" .. id] == true end,
            }),
            GetResources = constant({
                GetResourceAmount = function(_, i)
                    if i == WINE then return h.wine[id] or 0 end
                    if i == FURS then return h.furs[id] or 0 end
                    if i == IRON then return 30 end
                    return 0
                end,
                GetResourceStockpileCap = constant(50),
                GetResourceAccumulationPerTurn = constant(2),
            }),
            GetDiplomaticAI = constant({GetDiplomaticStateIndex = function() return h.state[id] or 1 end}),
            GetCities = constant({Members = function() return ipairs(cities) end}),
            GetProperty = function(_, key)
                if key == "CivvisRivalsMemory1" then return h.memory[id] or "" end
                return ""
            end,
        }
    end

    local shared = {CivvisRivalsAgent = function(id) return h.lane[id] end}
    local luaEvents = setmetatable({}, {__index = function(t, k) local e = callbacks(); t[k] = e; return e end})
    local events = setmetatable({}, {__index = function(t, k) local e = callbacks(); t[k] = e; return e end})

    local function getWorking(dir, me, other)
        local key = me .. ":" .. other
        if dir == 1 then
            h.incoming[key] = h.incoming[key] or newDeal()
            return h.incoming[key]
        end
        h.drafts[key] = h.drafts[key] or newDeal()
        return h.drafts[key]
    end

    local common = {
        ExposedMembers = shared,
        LuaEvents = luaEvents,
        Events = events,
        Players = {[ME] = player(ME), [RIVAL] = player(RIVAL), [RIVAL2] = player(RIVAL2), [STOCK] = player(STOCK)},
        inLineup = function(_, id) return id == RIVAL or id == RIVAL2 end,
        eligible = function(_, id) return id == RIVAL or id == RIVAL2 end,
        Game = {
            GetLocalPlayer = constant(ME),
            GetCurrentGameTurn = function() return h.turn end,
            GetGameEndTurn = function() return h.ends end,
            GetEras = constant({GetCurrentEra = constant(2)}),
        },
        GameConfiguration = {GetGameSpeedType = constant(1), GetMaxTurns = constant(500)},
        YieldTypes = {PRODUCTION = 1, GOLD = 2, SCIENCE = 3, CULTURE = 4, FAITH = 5},
        DealProposalAction = say,
        DealItemTypes = kinds,
        DealAgreementTypes = pacts,
        DealDirection = {INCOMING = 1, OUTGOING = 2},
        DealValidationResult = validation,
        Mouse = {eLClick = 1, eRClick = 2},
        Locale = {Lookup = function(k) return k end},
        GameInfo = {
            GameSpeeds = {{CostMultiplier = 50}},
            DiplomaticStates = {{StateType = "DIPLO_STATE_NEUTRAL"}, {StateType = "DIPLO_STATE_DECLARED_FRIEND"}, {StateType = "DIPLO_STATE_ALLIED"}},
            Resources = rows({
                {ResourceType = "RESOURCE_WINE", ResourceClassType = "RESOURCECLASS_LUXURY"},
                {ResourceType = "RESOURCE_FURS", ResourceClassType = "RESOURCECLASS_LUXURY"},
                {ResourceType = "RESOURCE_IRON", ResourceClassType = "RESOURCECLASS_STRATEGIC"},
            }),
            GreatWorks = {{GreatWorkObjectType = "GREATWORKOBJECT_PRODUCT"}, {GreatWorkObjectType = "GREATWORKOBJECT_WRITING"}},
            Building_GreatWorks = rows({{BuildingType = "BUILDING_AMPHITHEATER"}}),
            Buildings = {BUILDING_AMPHITHEATER = {Index = 31}},
            GreatWorkSlotTypes = {[5] = {GreatWorkSlotType = "GREATWORKSLOT_WRITING"}},
            GreatWork_ValidSubTypes = rows({{GreatWorkSlotType = "GREATWORKSLOT_WRITING", GreatWorkObjectType = "GREATWORKOBJECT_WRITING"}}),
        },
        DealManager = {
            HasPendingDeal = function(a, b) return h.pending[a .. ":" .. b] == true end,
            GetWorkingDeal = getWorking,
            ClearWorkingDeal = function(dir, a, b)
                if dir == 1 then h.incoming[a .. ":" .. b] = newDeal()
                else h.drafts[a .. ":" .. b] = newDeal() end
            end,
            CopyIncomingToOutgoingWorkingDeal = function(a, b)
                h.drafts[a .. ":" .. b] = newDeal(getWorking(1, a, b).items)
            end,
            AreWorkingDealsEqual = constant(true),
            SendWorkingDeal = function(action, me, other)
                local deal = newDeal(getWorking(2, me, other).items)
                if action == say.ACCEPTED then
                    h.nativeAccepts[#h.nativeAccepts + 1] = {me, other, deal}
                    return
                end
                h.sent[#h.sent + 1] = (action == say.INSPECT and "inspect " or "equalize ") .. other
                local session = assert(h.sessions[me .. ":" .. other], "a deal goes out in a talk")
                h.mail[#h.mail + 1] = function()
                    local answer = say.REJECTED
                    if action == say.EQUALIZE then
                        local payer = deal:GetItemCount(other) > 0 and me or other
                        local lump, gpt = h.civTerms(other, deal)
                        answer = lump and say.ADJUSTED or say.EQUALIZE_FAILED
                        for turns, amount in pairs({[0] = lump or 0, [30] = gpt or 0}) do
                            if amount > 0 then
                                local g = deal:AddItemOfType(kinds.GOLD, payer)
                                g:SetDuration(turns)
                                g:SetAmount(amount)
                            end
                        end
                    elseif deal:GetItemCount(me) > 0 and deal:GetItemCount(other) > 0 then
                        local yes = h.civTakes(other, deal)
                        answer = yes == true and say.ACCEPTED or yes or say.REJECTED
                    end
                    h.incoming[me .. ":" .. other] = deal
                    events.DiplomacyStatement(other, me, {RespondingToDealAction = action, DealAction = answer, SessionID = session})
                end
            end,
        },
        DiplomacyManager = {
            FindOpenSessionID = function(a, b) return h.sessions[a .. ":" .. b] end,
            RequestSession = function(me, other)
                serial = serial + 1
                local session = serial
                h.sessions[me .. ":" .. other] = session
                h.mail[#h.mail + 1] = function()
                    events.DiplomacyStatement(other, me, {RespondingToDealAction = 0, DealAction = 0, SessionID = session})
                end
            end,
            CloseSession = function(session)
                local function close()
                    for pair, id in pairs(h.sessions) do if id == session then h.sessions[pair] = nil end end
                end
                if h.lateClose then h.lateClose[#h.lateClose + 1] = close else close() end
            end,
        },
    }

    -- Load real Price.lua + Deals.lua into report context.
    local reportEnv = setmetatable({}, {__index = function(_, k) return common[k] ~= nil and common[k] or _G[k] end})
    local answer, qdApi = setfenv(assert(loadstring(reads .. dealsPart .. "return answerDeal, quickDeal", "=Deals.lua")), reportEnv)()
    shared.CivvisRivalsDeal = answer
    shared.CivvisRivalsQuickDeal = qdApi

    -- Helper to check how standard DealScreen.lua judges the exact outgoing deal currently on the table.
    local function dealScreenAccepts(other)
        local key = ME .. ":" .. other
        h.incoming[key] = newDeal(getWorking(2, ME, other).items)
        local verdict = answer(other, ME, say.ACCEPTED, nil)
        return verdict == nil or verdict == say.ACCEPTED or verdict == say.ADJUSTED
    end
    h.dealScreenAccepts = dealScreenAccepts

    -- Build a faithful Quick Deals context loader using the real QuickDeals.lua wrapper.
    -- `foreign`: another mod has put its own file in this window's place, which includes Quick Deals' and not ours.
    local function loadQDContext(ctxName, upstream, foreign)
        local env = setmetatable({}, {__index = function(_, k) return common[k] ~= nil and common[k] or _G[k] end})
        env.ContextPtr = {
            GetID = constant(ctxName),
            IsHidden = function() return env.hidden == true end,
            SetShutdown = function(_, fn) env.shutdown = fn end,
        }
        env.include = function(path)
            assert(path == ctxName .. ".lua")
            upstream(env)
        end
        if foreign then upstream(env) else setfenv(assert(loadstring(qdSrc, "=QuickDeals.lua")), env)() end
        return env
    end

    local function installQuickDeals(foreign)
        -- qd_dealpopup.lua:202, the first window Quick Deals creates: it closes, then asks for the trade screen.
        luaEvents.QD_RequestDealScreen = callbacks()
        luaEvents.QD_RequestDealScreen.Add(function(other)
            luaEvents.QDDealPopup_CloseRequest()
            h.detailsOpened[#h.detailsOpened + 1] = other
        end)
        local auto = loadQDContext("qd_offerautomator", function(qd)
            -- Step for step as qd_offerautomator.lua goes: one talk with each rival, and a word from Civ VI's AI at each step.
            local me, running, waiting, pending, offers = -1, nil, nil, nil, {}
            local list, at, mine, selling, isPlayerOTG, control, update
            local starts = {FETCH = "QD_StartAIOfferFetch", EXCHANGE = "QD_StartAIGoldExchange", ACCEPT = "QD_StartAIOfferAccept",
                MTG = "QD_StartMultiTurnGoldUpdate"}
            local manager, talks = common.DealManager, common.DiplomacyManager

            function qd.HasJobRunning() return running ~= nil end
            local function start(kind, pid, ...)
                if running then
                    pending = {kind, {pid, ...}}
                    return false
                end
                me, running, offers = pid, kind, {}
                return true
            end
            local function finish(event, ...)
                running = nil
                local job = pending
                pending = nil
                if job then luaEvents[starts[job[1]]](unpack(job[2])) else luaEvents[event](...) end
            end
            local function talk(other, begin)
                local open = talks.FindOpenSessionID(me, other)
                if open then return begin(open) end
                talks.RequestSession(me, other, "MAKE_DEAL")
                waiting = {other, 0}
            end
            local function send(action, other)
                manager.SendWorkingDeal(action, me, other)
                waiting = {other, action}
            end
            local function on(other) return getWorking(2, me, other) end

            function qd.GetPlayerOfferedItemsInDeal(deal, pid)
                local items = {}
                for item in deal:Items() do
                    if item:GetFromPlayerID() == pid then
                        items[#items + 1] = {
                            Id = item:GetType() == kinds.AGREEMENTS and item:GetSubType() or item:GetValueType(),
                            Type = item:GetType(),
                            Amount = item:GetType() == kinds.AGREEMENTS and 1 or item:GetAmount(),
                            Duration = item:GetDuration(),
                        }
                    end
                end
                return items
            end
            function qd.GetPlayerGoldInDeal(deal, pid)
                local gold = {OneTimeGold = 0, MultiTurnGold = 0, HasNonGoldItem = false,
                    MaxOneTimeGold = math.max(0, h.gold[pid] or 0), MaxMultiTurnGold = math.max(0, h.income[pid] or 0)}
                for item in deal:Items() do
                    if item:GetFromPlayerID() == pid then
                        if item:GetType() ~= kinds.GOLD then gold.HasNonGoldItem = true
                        elseif item:GetDuration() == 0 then gold.OneTimeGold = item:GetAmount()
                        else gold.MultiTurnGold = item:GetAmount() end
                    end
                end
                return gold
            end
            function qd.UpdatePlayerGoldInDeal(deal, pid, lumpChange, turnChange)
                for turns, change in pairs({[0] = lumpChange, [30] = turnChange}) do
                    local gold
                    for item in deal:Items() do
                        if item:GetFromPlayerID() == pid and item:GetType() == kinds.GOLD and item:GetDuration() == turns then gold = item end
                    end
                    local amount = (gold and gold:GetAmount() or 0) + change
                    if amount > 0 then
                        if not gold then
                            gold = deal:AddItemOfType(kinds.GOLD, pid)
                            gold:SetDuration(turns)
                        end
                        gold:SetAmount(amount)
                    elseif gold then
                        deal:RemoveItemByID(gold:GetID())
                    end
                end
            end
            function qd.GetPlayerOfferInDeal(deal, pid, other, isAISelling)
                local gold = qd.GetPlayerGoldInDeal(deal, isAISelling and pid or other)
                local total = gold.OneTimeGold + gold.MultiTurnGold * 30
                if total > 0 or gold.HasNonGoldItem then
                    return {PlayerId = other, OneTimeGold = gold.OneTimeGold, MultiTurnGold = gold.MultiTurnGold, Total = total,
                        OfferedItems = qd.GetPlayerOfferedItemsInDeal(deal, isAISelling and other or pid),
                        HasNonGoldItem = gold.HasNonGoldItem, Equalized = true}
                end
                return nil
            end
            function qd.AddAIOfferedItemsToDeal(deal, other)
                local favor = selling == "favor"
                local it = deal:AddItemOfType(favor and kinds.FAVOR or kinds.RESOURCES, other)
                if not favor then it:SetValueType(WINE) end
                it:SetAmount(favor and math.min(20, h.favor[other] or 0) or 1)
                it:SetDuration(favor and 0 or 30)
            end
            function qd.AddHumanOfferedItemsToDeal(deal, other)
                for _, item in ipairs(mine or {}) do
                    -- A luxury the rival has already is not offered to it.
                    if not (item.kind == kinds.RESOURCES and item.value == WINE and (h.wine[other] or 0) > 0) then
                        local it = deal:AddItemOfType(item.kind, me)
                        if item.value then it:SetValueType(item.value) end
                        if item.sub then it:SetSubType(item.sub) end
                        it:SetAmount(item.amount)
                        it:SetDuration(item.turns or 0)
                    end
                end
            end
            function qd.SendDealForInspection(deal, other, session)
                if deal:Validate() == validation.VALID then send(say.INSPECT, other)
                elseif running == "FETCH" then qd.ContinueToNextAIOfferFetch(other, session)
                elseif running == "MTG" then
                    talks.CloseSession(session)
                    qd.EndMultiTurnGoldUpdate()
                end
            end

            function qd.EndAIOfferFetch() finish("QD_EndAIOfferFetch", offers) end
            function qd.ContinueToNextAIOfferFetch(other, session)
                table.insert(offers, qd.GetPlayerOfferInDeal(on(other), me, other, selling ~= nil))
                talks.CloseSession(session)
                at = at + 1
                qd.ContinueAIOfferFetch()
            end
            function qd.ContinueAIOfferFetch(last, answer, session)
                local other = list[at]
                if not other then return qd.EndAIOfferFetch() end
                if last == nil then
                    manager.ClearWorkingDeal(2, me, other)
                    h.probes[#h.probes + 1] = other
                    talk(other, function(open) qd.ContinueAIOfferFetch(0, 0, open) end)
                elseif last == 0 then
                    if selling ~= nil then qd.AddAIOfferedItemsToDeal(on(other), other) else qd.AddHumanOfferedItemsToDeal(on(other), other) end
                    qd.SendDealForInspection(on(other), other, session)
                elseif last == say.INSPECT then
                    local ours, theirs = on(other):GetItemCount(me), on(other):GetItemCount(other)
                    if ours == 0 and theirs == 0 then qd.ContinueToNextAIOfferFetch(other, session)
                    elseif ours == 0 or theirs == 0 then send(say.EQUALIZE, other)
                    elseif answer == say.ACCEPTED then qd.ContinueToNextAIOfferFetch(other, session)
                    elseif answer == say.REJECTED then
                        talks.CloseSession(session)
                        at = at + 1
                        qd.ContinueAIOfferFetch()
                    end
                elseif last == say.EQUALIZE then
                    if answer == say.EQUALIZE_FAILED and selling == nil then
                        qd.UpdatePlayerGoldInDeal(on(other), other, h.gold[other], h.income[other])
                        qd.SendDealForInspection(on(other), other, session)
                    else
                        manager.CopyIncomingToOutgoingWorkingDeal(me, other)
                        qd.ContinueToNextAIOfferFetch(other, session)
                    end
                end
            end
            function qd.OnStartAIOfferFetch(pid, aiList, items, sellingType, subType)
                if not start("FETCH", pid, aiList, items, sellingType, subType) then return end
                list, at, mine, selling = aiList, 1, items, sellingType
                qd.ContinueAIOfferFetch()
            end

            function qd.EndAIGoldExchange() finish("QD_EndAIGoldExchange", offers) end
            function qd.ContinueToNextAIGoldExchange(other, session)
                local offer = qd.GetPlayerOfferInDeal(on(other), me, other, true)
                if offer and #offer.OfferedItems > 0 then offers[#offers + 1] = offer end
                talks.CloseSession(session)
                at = at + 1
                qd.ContinueAIGoldExchange()
            end
            -- Quick Deals asks for less Gold a turn until Civ VI's AI refuses, or for more until it agrees.
            function qd.ContinueAIGoldExchange(last, answer, session)
                local other = list[at]
                if not other then return qd.EndAIGoldExchange() end
                if last == nil then
                    manager.ClearWorkingDeal(2, me, other)
                    h.probes[#h.probes + 1] = other
                    talk(other, function(open) qd.ContinueAIGoldExchange(0, 0, open) end)
                elseif last == 0 then
                    local lender, payer = isPlayerOTG and me or other, isPlayerOTG and other or me
                    qd.UpdatePlayerGoldInDeal(on(other), lender, h.nativeExchangeAI, 0)
                    qd.UpdatePlayerGoldInDeal(on(other), payer, 0, h.nativeExchangeHuman)
                    update = nil
                    qd.SendDealForInspection(on(other), other, session)
                elseif isPlayerOTG or answer == say.REJECTED and update == -1 then
                    if update then qd.UpdatePlayerGoldInDeal(on(other), me, 0, 1) end
                    qd.ContinueToNextAIGoldExchange(other, session)
                else
                    local turnly = qd.GetPlayerGoldInDeal(on(other), me).MultiTurnGold
                    if answer == say.ACCEPTED and (update == 1 or turnly == 1) then return qd.ContinueToNextAIGoldExchange(other, session) end
                    update = answer == say.ACCEPTED and -1 or 1
                    if turnly + update > h.income[me] then
                        talks.CloseSession(session)
                        at = at + 1
                        return qd.ContinueAIGoldExchange()
                    end
                    qd.UpdatePlayerGoldInDeal(on(other), me, 0, update)
                    qd.SendDealForInspection(on(other), other, session)
                end
            end
            function qd.OnStartAIGoldExchange(pid, aiList, otg)
                if not start("EXCHANGE", pid, aiList, otg) then return end
                list, at, isPlayerOTG = aiList, 1, otg
                qd.ContinueAIGoldExchange()
            end

            function qd.EndMultiTurnGoldUpdate() finish("QD_EndMultiTurnGoldUpdate", offers, control) end
            function qd.ContinueMultiTurnGoldUpdate(other, last, answer, session)
                if last == nil then
                    h.probes[#h.probes + 1] = other
                    talk(other, function(open) qd.ContinueMultiTurnGoldUpdate(0, 0, open) end)
                    return
                end
                local turnly, lump, sign = me, other, 1
                if not update.isPlayerMTG then turnly, lump = other, me end
                if not update.isGoldExchange then lump, sign = turnly, -1 end
                if last == 0 then
                    update.old = newDeal(on(other).items)
                    qd.UpdatePlayerGoldInDeal(on(other), turnly, 0, update.delta)
                    qd.UpdatePlayerGoldInDeal(on(other), lump, sign * 20 * update.delta, 0)
                    qd.SendDealForInspection(on(other), other, session)
                else
                    if answer ~= say.ACCEPTED then h.drafts[me .. ":" .. other] = update.old end
                    offers[1] = qd.GetPlayerOfferInDeal(on(other), me, other, update.isPlayerMTG or update.isGoldExchange)
                    talks.CloseSession(session)
                    qd.EndMultiTurnGoldUpdate()
                end
            end
            function qd.OnStartMultiTurnGoldUpdate(pid, other, delta, ctrl, isPlayerMTG, isGoldExchange, ratio)
                if not start("MTG", pid, other, delta, ctrl, isPlayerMTG, isGoldExchange, ratio) then return end
                control, update = ctrl, {delta = delta, isPlayerMTG = isPlayerMTG, isGoldExchange = isGoldExchange}
                qd.ContinueMultiTurnGoldUpdate(other)
            end

            function qd.EndAIOfferAccept() finish("QD_EndAIOfferAccept", {}) end
            function qd.OnStartAIOfferAccept(pid, other)
                if not start("ACCEPT", pid, other) then return end
                manager.SendWorkingDeal(say.ACCEPTED, pid, other)
                qd.EndAIOfferAccept()
            end

            -- Closing the window ends every talk (qd_offerautomator.lua:969).
            local function closed()
                for pair, session in pairs(h.sessions) do
                    if pair:match("^" .. common.Game.GetLocalPlayer() .. ":") then talks.CloseSession(session) end
                end
                luaEvents.QDDealPopup_Closed()
            end
            function qd.OnDiplomacyStatement(from, to, word)
                if to ~= me or not running or not waiting or waiting[1] ~= from or waiting[2] ~= word.RespondingToDealAction then return end
                waiting = nil
                if qd.closing then
                    running, qd.closing = nil, nil
                    closed()
                elseif running == "FETCH" then qd.ContinueAIOfferFetch(word.RespondingToDealAction, word.DealAction, word.SessionID)
                elseif running == "EXCHANGE" then qd.ContinueAIGoldExchange(word.RespondingToDealAction, word.DealAction, word.SessionID)
                elseif running == "MTG" then qd.ContinueMultiTurnGoldUpdate(from, word.RespondingToDealAction, word.DealAction, word.SessionID) end
            end
            function qd.OnPopupCloseRequested()
                if waiting then qd.closing = true else closed() end
            end
            function qd.OnSurpriseSession()
                running, waiting = nil, nil
                luaEvents.QDDealPopup_Closed()
            end
            events.DiplomacyStatement.Add(qd.OnDiplomacyStatement)
            luaEvents.QD_StartAIOfferFetch.Add(qd.OnStartAIOfferFetch)
            luaEvents.QD_StartAIGoldExchange.Add(qd.OnStartAIGoldExchange)
            luaEvents.QD_StartMultiTurnGoldUpdate.Add(qd.OnStartMultiTurnGoldUpdate)
            luaEvents.QD_StartAIOfferAccept.Add(qd.OnStartAIOfferAccept)
            luaEvents.QDDealPopup_CloseRequest.Add(qd.OnPopupCloseRequested)
            luaEvents.QD_OnSurpriseSession.Add(qd.OnSurpriseSession)
        end)

        local function makeButton()
            local b = {hidden = false, text = "LOC_DIPLOMACY_DEAL_ACCEPT_DEAL"}
            function b:SetHide(v) self.hidden = v end
            function b:LocalizeAndSetText(t) self.text = t end
            function b:SetText(t) self.text = t end
            function b:RegisterCallback(_, fn) self.cb = fn end
            return b
        end

        local function makeTab(ctxName, isExchange)
            return loadQDContext(ctxName, function(qd)
                qd.hidden = true
                qd.rows = nil
                qd.controls = {}
                function qd.PopulateAIOffer(offer, ctrl)
                    if not ctrl then return end
                    if not isExchange then
                        ctrl.AcceptDeal:SetHide(false)
                        ctrl.DealDetails:SetHide(true)
                        ctrl.AcceptDeal:RegisterCallback(1, function() qd.OnAcceptDeal(offer.PlayerId) end)
                        ctrl.DealDetails:RegisterCallback(1, function() qd.OnShowDealDetails(offer.PlayerId) end)
                    else
                        ctrl.AcceptDeal:SetHide(false)
                        ctrl.AcceptDeal:RegisterCallback(1, function() qd.OnAcceptDeal(offer.PlayerId) end)
                    end
                end
                function qd.OnShowDealDetails(other)
                    luaEvents.QD_RequestDealScreen(other)
                end
                function qd.OnAcceptDeal(other)
                    luaEvents.QD_StartAIOfferAccept(ME, other)
                end
                local function onOffers(offers)
                    if not qd.hidden then
                        qd.rows = offers
                        qd.controls = {}
                        for _, offer in ipairs(offers) do
                            local ctrl = isExchange and {AcceptDeal = makeButton()}
                                or {AcceptDeal = makeButton(), DealDetails = makeButton()}
                            qd.PopulateAIOffer(offer, ctrl)
                            qd.controls[offer.PlayerId] = ctrl
                        end
                    end
                end
                if isExchange then
                    qd.OnEndAIGoldExchange = onOffers
                    luaEvents.QD_EndAIGoldExchange.Add(qd.OnEndAIGoldExchange)
                else
                    qd.OnEndAIOfferFetch = onOffers
                    luaEvents.QD_EndAIOfferFetch.Add(qd.OnEndAIOfferFetch)
                end
                function qd.OnEndMultiTurnGoldUpdate(offers, ctrl)
                    if not qd.hidden and #offers > 0 then
                        qd.lastMtgOffer = offers[1]
                        qd.PopulateAIOffer(offers[1], ctrl)
                    end
                end
                luaEvents.QD_EndMultiTurnGoldUpdate.Add(qd.OnEndMultiTurnGoldUpdate)
                function qd.OnShowTab() end
                luaEvents.QD_PopupShowTab.Add(qd.OnShowTab)
            end, foreign)
        end

        local sale = makeTab("qd_popuptab_sale", false)
        local buy = makeTab("qd_popuptab_purchase", false)
        local exch = makeTab("qd_popuptab_exchange", true)
        return auto, sale, buy, exch
    end

    -- Civ VI's answers come in, until nothing is left to answer.
    function h.answers()
        local n = 0
        while #h.mail > 0 do
            n = n + 1
            assert(n < 200, "it goes on and on")
            table.remove(h.mail, 1)()
        end
    end
    for name, event in pairs({fetch = "QD_StartAIOfferFetch", exchange = "QD_StartAIGoldExchange", arrow = "QD_StartMultiTurnGoldUpdate"}) do
        h[name] = function(...)
            luaEvents[event](ME, ...)
            if not h.slow then h.answers() end
        end
    end
    h.installQuickDeals = installQuickDeals
    h.shared = shared
    h.luaEvents = luaEvents
    h.events = events
    h.common = common
    return h
end

local function byPlayer(rows)
    local map = {}
    for _, r in ipairs(rows or {}) do map[r.PlayerId] = r end
    return map
end

-- =========================================================================
-- 1. Buying 20 Favor for 1 Gold is refused in both interfaces (and mixed search splits rivals).
-- =========================================================================
do
    local h = harness()
    local auto, sale, buy, exch = h.installQuickDeals()
    buy.hidden = false
    h.fetch({STOCK, RIVAL, RIVAL2}, {}, "favor")
    -- Civ VI's AI would let 20 Favor go for 1 Gold. Our rivals would not, and put their own terms to it.
    assert(table.concat(h.sent, ", ") == "inspect 4, equalize 4, inspect 2, equalize 2, inspect 2, inspect 3, equalize 3, inspect 3",
        table.concat(h.sent, ", "))
    local map = byPlayer(buy.rows)
    assert(map[STOCK] and map[STOCK].Total == 1 and not map[STOCK].Civvis, "stock rival keeps native behavior")
    -- RIVAL (non-diplomacy) quotes 120 Gold (exact match with DealScreen); RIVAL2 (swing/diplomacy) quotes 235 Gold!
    assert(map[RIVAL] and map[RIVAL].Civvis and map[RIVAL].Total == 120, "got " .. tostring(map[RIVAL] and map[RIVAL].Total))
    assert(map[RIVAL2] and map[RIVAL2].Civvis and map[RIVAL2].Total == 235, "got " .. tostring(map[RIVAL2] and map[RIVAL2].Total))
    assert(h.dealScreenAccepts(RIVAL), "Quick Deals purchase quote agrees with DealScreen")
    assert(h.dealScreenAccepts(RIVAL2), "diplomacy-lane Quick Deals quote agrees with DealScreen")
    -- Managed rows route through Details; stock rows keep AcceptDeal.
    assert(buy.controls[RIVAL].AcceptDeal.hidden and not buy.controls[RIVAL].DealDetails.hidden)
    assert(not buy.controls[STOCK].AcceptDeal.hidden and buy.controls[STOCK].DealDetails.hidden)

    -- Clicking Details on RIVAL opens the deal screen and preserves RIVAL's draft while clearing RIVAL2's speculative draft.
    buy.OnAcceptDeal(RIVAL)
    assert(#h.detailsOpened == 1 and h.detailsOpened[1] == RIVAL and #h.nativeAccepts == 0)
    assert(h.drafts[ME .. ":" .. RIVAL]:GetItemCount() == 2, "keep reviewed rival's draft for DiplomacyDealView")
    assert(h.drafts[ME .. ":" .. RIVAL2]:GetItemCount() == 0, "clear unchosen speculative CIVVIS drafts on close")

    -- Duplicate click on Details is blocked.
    buy.OnShowDealDetails(RIVAL)
    assert(#h.detailsOpened == 1, "duplicate Details click blocked")
    -- Stock rival still accepts directly.
    buy.OnAcceptDeal(STOCK)
    assert(#h.nativeAccepts == 1 and h.nativeAccepts[1][2] == STOCK)
end

-- =========================================================================
-- 2. Luxury spare vs last copy, Sale credit limit, Exchange tab, and MTG arrows agree with DealScreen.
-- =========================================================================
do
    local h = harness()
    local auto, sale, buy, exch = h.installQuickDeals()
    buy.hidden = false
    -- Spare Wine (RIVAL has 2 copies) costs 10 Gold.
    h.fetch({RIVAL}, {}, "wine")
    local spare = byPlayer(buy.rows)[RIVAL]
    assert(spare and spare.Total == 10 and h.dealScreenAccepts(RIVAL), "spare luxury quote: " .. tostring(spare and spare.Total))
    -- Last copy of Wine (RIVAL has only 1 copy) costs far more than a spare copy!
    h.wine[RIVAL] = 1
    h.fetch({RIVAL}, {}, "wine")
    local last = byPlayer(buy.rows)[RIVAL]
    assert(last and last.Total > spare.Total * 4 and h.dealScreenAccepts(RIVAL),
        "last copy must cost much more than spare: " .. tostring(last and last.Total))

    -- Purchase MTG arrow: +1 GPT lowers lump Gold and remains fair in DealScreen.
    local beforeLump = last.OneTimeGold
    h.arrow(RIVAL, 1, buy.controls[RIVAL], true, false)
    assert(buy.lastMtgOffer and buy.lastMtgOffer.MultiTurnGold == 1 and buy.lastMtgOffer.OneTimeGold < beforeLump)
    assert(h.dealScreenAccepts(RIVAL), "MTG-adjusted purchase quote agrees with DealScreen")
    -- Clicking Details after MTG update succeeds with the updated quote fingerprint!
    buy.OnShowDealDetails(RIVAL)
    assert(#h.detailsOpened == 1 and h.detailsOpened[1] == RIVAL)

    -- Sale tab: selling Furs to stranger RIVAL respects credit limit (<= 60 lump, rest in GPT);
    -- selling to Friend RIVAL2 pays more lump Gold without credit cap!
    -- Civ VI's AI would pay all they have, so both name their own terms.
    h.civTerms = function() return 300, 20 end
    buy.hidden, sale.hidden = true, false
    h.fetch({RIVAL, RIVAL2}, {{kind = kinds.RESOURCES, value = FURS, amount = 1, turns = 30}}, nil)
    local saleMap = byPlayer(sale.rows)
    assert(saleMap[RIVAL] and saleMap[RIVAL].OneTimeGold <= 60 and saleMap[RIVAL].MultiTurnGold > 0,
        "stranger limits upfront lump gold and pays rest in GPT")
    assert(saleMap[RIVAL2] and saleMap[RIVAL2].OneTimeGold > 60, "friend has no stranger credit cap")
    assert(h.dealScreenAccepts(RIVAL) and h.dealScreenAccepts(RIVAL2), "sale quotes agree with DealScreen")

    -- Sale MTG arrow: +1 GPT shifts lump -> GPT while staying fair.
    local oldGpt = saleMap[RIVAL].MultiTurnGold
    h.arrow(RIVAL, 1, sale.controls[RIVAL], false, false)
    assert(sale.lastMtgOffer and sale.lastMtgOffer.MultiTurnGold == oldGpt + 1)
    assert(h.dealScreenAccepts(RIVAL), "MTG-adjusted sale quote agrees with DealScreen")

    -- Selling a luxury the rival already owns produces no offer.
    h.fetch({RIVAL}, {{kind = kinds.RESOURCES, value = WINE, amount = 1, turns = 30}}, nil)
    assert(#sale.rows == 0, "all-CIVVIS zero-offer search finishes cleanly with empty rows")

    -- Exchange tab: stranger RIVAL caps loan at credit (60); friend RIVAL2 lends up to 300.
    sale.hidden, exch.hidden = true, false
    h.exchange({STOCK, RIVAL, RIVAL2}, false)
    local exMap = byPlayer(exch.rows)
    assert(exMap[STOCK] and not exMap[STOCK].Civvis)
    assert(exMap[RIVAL] and exMap[RIVAL].Civvis and exMap[RIVAL].OfferedItems[1].Amount == 60 and exMap[RIVAL].MultiTurnGold == 4)
    assert(exMap[RIVAL2] and exMap[RIVAL2].Civvis and exMap[RIVAL2].OfferedItems[1].Amount == 300 and exMap[RIVAL2].MultiTurnGold == 17)
    assert(h.dealScreenAccepts(RIVAL) and h.dealScreenAccepts(RIVAL2), "exchange quotes agree with DealScreen")
    -- Exchange button text uses Details for CIVVIS and restores Accept Deal when pooled row is reused for stock rival!
    assert(exch.controls[RIVAL].AcceptDeal.text == "LOC_DIPLO_CHOICE_VIEW_DEAL")
    assert(exch.controls[STOCK].AcceptDeal.text == "LOC_DIPLOMACY_DEAL_ACCEPT_DEAL")
    local pooled = exch.controls[RIVAL]
    exch.PopulateAIOffer(exMap[STOCK], pooled)
    assert(pooled.AcceptDeal.text == "LOC_DIPLOMACY_DEAL_ACCEPT_DEAL", "pooled row restores stock button label")

    -- Exchange MTG arrow on credit-capped stranger: cannot worsen deal by raising GPT past cap, CAN lower GPT!
    exch.lastMtgOffer = nil
    h.arrow(RIVAL, 1, exch.controls[RIVAL], true, true)
    assert(exch.lastMtgOffer == nil, "refuse to charge more GPT for 0 extra lump gold at credit cap")
    h.arrow(RIVAL, -1, exch.controls[RIVAL], true, true)
    assert(exch.lastMtgOffer and exch.lastMtgOffer.MultiTurnGold == 3 and exch.lastMtgOffer.OfferedItems[1].Amount < 60)
    assert(h.dealScreenAccepts(RIVAL), "lowered exchange quote agrees with DealScreen")

    -- Exchange tab (human gives lump, AI gives GPT).
    h.exchange({RIVAL}, true)
    local rev = byPlayer(exch.rows)[RIVAL]
    assert(rev and rev.Civvis and rev.OfferedItems[1].Duration == 30 and rev.OneTimeGold > 0)
    assert(h.dealScreenAccepts(RIVAL), "reverse exchange quote agrees with DealScreen")
end

-- =========================================================================
-- 3. A search queued behind another, all-CIVVIS searches, and a game without our AI.
-- =========================================================================
do
    local h = harness()
    local auto, sale, buy, exch = h.installQuickDeals()
    buy.hidden, h.slow = false, true
    h.fetch({STOCK, RIVAL}, {}, "favor")
    assert(auto.HasJobRunning() and buy.rows == nil, "the first search waits for Civ VI")
    h.fetch({STOCK, RIVAL}, {}, "wine")
    h.answers()
    local map = byPlayer(buy.rows)
    assert(#buy.rows == 2 and map[STOCK] and map[RIVAL].Total == 10 and not auto.HasJobRunning(), "only the second search is shown")
    h.slow = false

    h.fetch({RIVAL, RIVAL2}, {}, "favor")
    assert(#buy.rows == 2, "a search with nobody but CIVVIS rivals finishes")
    h.fetch({}, {}, "favor")
    assert(#buy.rows == 0, "and one with nobody at all")

    -- The next search begins before Civ VI has closed the last talk.
    h.lateClose = {}
    h.fetch({RIVAL}, {}, "favor")
    h.fetch({RIVAL}, {}, "wine")
    assert(byPlayer(buy.rows)[RIVAL].Total == 10, "a talk that is only closing hides no rival")
    buy.OnShowDealDetails(RIVAL)
    assert(#h.detailsOpened == 1, "nor does it hold up Details")

    -- When CIVVIS AI fix API is absent (e.g. Firaxis lineup), Quick Deals is pure native passthrough.
    h = harness()
    auto, sale, buy, exch = h.installQuickDeals()
    buy.hidden = false
    h.shared.CivvisRivalsQuickDeal = nil
    h.fetch({RIVAL}, {}, "favor")
    assert(byPlayer(buy.rows)[RIVAL].Total == 1 and not buy.rows[1].Civvis, "inactive CIVVIS leaves Quick Deals stock")
end

-- =========================================================================
-- 4. Edits, cancellations, duplicate clicks, turn changes, mid-turn state changes,
--    pending offers, unrelated drafts, and save/reload cannot settle stale quotes.
-- =========================================================================
do
    local h = harness()
    local auto, sale, buy, exch = h.installQuickDeals()
    buy.hidden = false

    -- (a) What an earlier talk left on the table does not hide the rival. Civ VI's own
    -- trade button and Quick Deals clear it before the next talk as well.
    local function leftover()
        return h.newDeal({{RIVAL, kinds.RESOURCES, 1, 30, WINE}, {ME, kinds.GOLD, 77, 0}})
    end
    h.drafts[ME .. ":" .. RIVAL] = leftover()
    h.fetch({RIVAL, RIVAL2}, {}, "favor")
    assert(byPlayer(buy.rows)[RIVAL] ~= nil and byPlayer(buy.rows)[RIVAL2] ~= nil, "a leftover table hides no rival")
    for item in h.drafts[ME .. ":" .. RIVAL]:Items() do
        assert(item:GetType() ~= kinds.RESOURCES and item:GetAmount() ~= 77, "nothing of the old talk is in the new offer")
    end
    buy.hidden, exch.hidden = true, false
    h.drafts[ME .. ":" .. RIVAL] = leftover()
    h.exchange({RIVAL}, false)
    assert(byPlayer(exch.rows)[RIVAL] ~= nil, "nor in the Exchange tab")
    buy.hidden, exch.hidden = false, true
    h.drafts[ME .. ":" .. RIVAL] = h.newDeal()

    -- A talk that is open now keeps its table.
    local open = leftover()
    h.drafts[ME .. ":" .. RIVAL], h.sessions[ME .. ":" .. RIVAL] = open, 9
    h.fetch({RIVAL, RIVAL2}, {}, "favor")
    assert(byPlayer(buy.rows)[RIVAL] == nil and h.drafts[ME .. ":" .. RIVAL] == open and open:GetItemCount() == 2,
        "the table of an open talk is untouched")
    h.drafts[ME .. ":" .. RIVAL], h.sessions[ME .. ":" .. RIVAL] = h.newDeal(), nil

    -- So does an offer on its way to the trade screen.
    h.fetch({RIVAL}, {}, "favor")
    local chosen = h.drafts[ME .. ":" .. RIVAL]
    local count = chosen:GetItemCount()
    assert(h.shared.CivvisRivalsQDState.verifyForDetails(ME, RIVAL) and count > 0)
    h.fetch({RIVAL}, {}, "favor")
    assert(byPlayer(buy.rows)[RIVAL] == nil and h.drafts[ME .. ":" .. RIVAL] == chosen and chosen:GetItemCount() == count,
        "an offer being opened is not replaced")
    h.luaEvents.QDDealPopup_CloseRequest()
    h.drafts[ME .. ":" .. RIVAL] = h.newDeal()

    -- (b) Pending deal is never overwritten or cleared.
    h.pending[ME .. ":" .. RIVAL] = true
    h.fetch({RIVAL, RIVAL2}, {}, "favor")
    assert(byPlayer(buy.rows)[RIVAL] == nil, "pending deal rival skipped")
    h.pending[ME .. ":" .. RIVAL] = nil

    -- (c) Tampering with a quoted working deal (20 Favor -> 1 Gold, or +1 Iron) blocks Details AND direct Accept!
    h.fetch({RIVAL}, {}, "favor")
    local deal = h.drafts[ME .. ":" .. RIVAL]
    deal.items[2]:SetAmount(1)
    buy.OnShowDealDetails(RIVAL)
    h.luaEvents.QD_StartAIOfferAccept(ME, RIVAL)
    assert(#h.detailsOpened == 0 and #h.nativeAccepts == 0, "edited 1-gold deal refused on both Details and Accept")
    -- Also try adding a trivial extra item (1 Iron).
    h.drafts[ME .. ":" .. RIVAL] = h.newDeal()
    h.fetch({RIVAL}, {}, "favor")
    local extra = h.drafts[ME .. ":" .. RIVAL]:AddItemOfType(kinds.RESOURCES, ME)
    extra:SetValueType(IRON); extra:SetAmount(1); extra:SetDuration(0)
    buy.OnShowDealDetails(RIVAL)
    h.luaEvents.QD_StartAIOfferAccept(ME, RIVAL)
    assert(#h.detailsOpened == 0 and #h.nativeAccepts == 0, "disguised extra-item edit refused")

    -- (d) Mid-turn state change (rival loses favor or human loses gold) fails live reprice.
    h.drafts[ME .. ":" .. RIVAL] = h.newDeal()
    h.fetch({RIVAL}, {}, "favor")
    h.favor[RIVAL] = 5
    buy.OnShowDealDetails(RIVAL)
    h.luaEvents.QD_StartAIOfferAccept(ME, RIVAL)
    assert(#h.detailsOpened == 0 and #h.nativeAccepts == 0, "mid-turn favor drop invalidates quote")
    h.favor[RIVAL] = 40

    -- (e) Turn change invalidates quote.
    h.drafts[ME .. ":" .. RIVAL] = h.newDeal()
    h.fetch({RIVAL}, {}, "favor")
    h.turn = h.turn + 1
    buy.OnShowDealDetails(RIVAL)
    h.luaEvents.QD_StartAIOfferAccept(ME, RIVAL)
    assert(#h.detailsOpened == 0 and #h.nativeAccepts == 0, "turn change invalidates stale quote")

    -- (f) Cancellation (QDDealPopup_CloseRequest) invalidates quote & cleans our speculative draft.
    h.drafts[ME .. ":" .. RIVAL] = h.newDeal()
    h.fetch({RIVAL}, {}, "favor")
    h.luaEvents.QDDealPopup_CloseRequest()
    assert(h.drafts[ME .. ":" .. RIVAL]:GetItemCount() == 0, "cancel clears our speculative draft")
    buy.OnShowDealDetails(RIVAL)
    h.luaEvents.QD_StartAIOfferAccept(ME, RIVAL)
    assert(#h.detailsOpened == 0 and #h.nativeAccepts == 0, "cancelled quote cannot settle")

    -- (g) Direct QD_StartAIOfferAccept succeeds ONCE on a fresh unedited fair quote, and blocks duplicate clicks.
    h.fetch({RIVAL}, {}, "favor")
    h.luaEvents.QD_StartAIOfferAccept(ME, RIVAL)
    h.luaEvents.QD_StartAIOfferAccept(ME, RIVAL)
    assert(#h.nativeAccepts == 1 and h.nativeAccepts[1][2] == RIVAL, "direct accept settles once and blocks duplicate")

    -- (h) Save/reload: fresh Quick Deals contexts cannot settle a leftover working deal.
    h.drafts[ME .. ":" .. RIVAL] = h.newDeal({{RIVAL, kinds.FAVOR, 20, 0}, {ME, kinds.GOLD, 1, 0}})
    local _, _, buy2, _ = h.installQuickDeals()
    buy2.hidden = false
    buy2.OnShowDealDetails(RIVAL)
    h.luaEvents.QD_StartAIOfferAccept(ME, RIVAL)
    assert(#h.detailsOpened == 0 and #h.nativeAccepts == 1, "reloaded contexts cannot settle stale working deal")
    assert(not h.dealScreenAccepts(RIVAL), "reloaded DealScreen also refuses stale 1-gold deal")
end

-- =========================================================================
-- 5. Civ VI's AI has a say in every row, as on the trade screen: what it refuses is not listed.
-- =========================================================================
do
    local h = harness()
    local auto, sale, buy, exch = h.installQuickDeals()
    local furs = {{kind = kinds.RESOURCES, value = FURS, amount = 1, turns = 30}}
    local function gold(deal)
        local sum = 0
        for item in deal:Items() do if item:GetType() == kinds.GOLD then sum = sum + item:GetAmount() * (item:GetDuration() > 0 and 30 or 1) end end
        return sum
    end
    buy.hidden = false

    -- The rival would let a spare Wine go for 10 Gold. Civ VI's AI wants 90 for it, and that is the offer.
    h.civTerms = function() return 90, 0 end
    h.civTakes = function(_, deal) return gold(deal) >= 90 end
    h.fetch({RIVAL}, {}, "wine")
    assert(byPlayer(buy.rows)[RIVAL].Total == 90 and #h.sent == 2, "Civ VI's terms stand when they are worth it")
    buy.OnShowDealDetails(RIVAL)
    assert(#h.detailsOpened == 1)

    -- It has no terms, and refuses the rival's 10 Gold as well: no offer, and nothing is left on the table.
    h.sent, h.civTerms = {}, constant(nil)
    h.fetch({RIVAL, STOCK}, {}, "wine")
    assert(#buy.rows == 0 and table.concat(h.sent, ", ") == "inspect 2, equalize 2, inspect 2, inspect 4, equalize 4", table.concat(h.sent, ", "))
    assert(h.drafts[ME .. ":" .. RIVAL]:GetItemCount() == 0, "a refused offer is cleared")
    buy.OnShowDealDetails(RIVAL)
    h.luaEvents.QD_StartAIOfferAccept(ME, RIVAL)
    assert(#h.detailsOpened == 1 and #h.nativeAccepts == 0, "and cannot be opened or settled")

    -- An answer that is neither yes nor no does not leave the search hanging.
    h.civTakes = constant(say.ADJUSTED)
    h.fetch({RIVAL}, {}, "wine")
    assert(#buy.rows == 0 and not auto.HasJobRunning(), "the search ends")

    -- Sale. Civ VI's AI pays 400 for Furs that are worth less to the rival, or no more than 20.
    buy.hidden, sale.hidden = true, false
    h.civTerms, h.civTakes = function() return 300, 20 end, constant(true)
    h.fetch({RIVAL}, furs)
    local paid = byPlayer(sale.rows)[RIVAL]
    assert(paid.Total < 900 and h.dealScreenAccepts(RIVAL), "the rival does not overpay: " .. paid.Total)
    h.civTerms, h.civTakes = function() return 20, 0 end, function(_, deal) return gold(deal) <= 20 end
    h.fetch({RIVAL}, furs)
    assert(byPlayer(sale.rows)[RIVAL].Total == 20)
    h.civTerms = constant(nil)
    h.fetch({RIVAL}, furs)
    assert(#sale.rows == 0, "it wants no Furs")

    -- Exchange. Civ VI's AI lends at four times what it gives, and the rival no more than 60: the row is both.
    sale.hidden, exch.hidden = true, false
    local function rate(deal)
        local lent, back = 0, 0
        for item in deal:Items() do
            if item:GetDuration() == 0 then lent = lent + item:GetAmount() else back = back + item:GetAmount() * 30 end
        end
        return back / math.max(lent, 1)
    end
    h.civTakes = function(_, deal) return rate(deal) >= 4 end
    h.exchange({RIVAL, STOCK}, false)
    local loan = byPlayer(exch.rows)[RIVAL]
    assert(#exch.rows == 1 and loan.Civvis and loan.OfferedItems[1].Amount == 60 and loan.MultiTurnGold == 8, "Civ VI's rate on what the rival lends")
    -- Its arrows: the rival's own price is no good to Civ VI's AI, whose terms are fine with the rival.
    h.arrow(RIVAL, -1, exch.controls[RIVAL], true, true)
    local less = exch.lastMtgOffer
    assert(less and less.Civvis and less.MultiTurnGold == 7 and less.OfferedItems[1].Amount == 40, "both agree to less")
    -- Neither agrees to more: the row keeps its terms, and they can still be opened.
    h.civTakes = constant(false)
    exch.lastMtgOffer = nil
    h.arrow(RIVAL, 1, exch.controls[RIVAL], true, true)
    local kept = exch.lastMtgOffer
    assert((kept == nil or kept.MultiTurnGold == 7 and kept.OfferedItems[1].Amount == 40) and not auto.HasJobRunning())
    exch.OnAcceptDeal(RIVAL)
    assert(#h.detailsOpened == 2)
    h.luaEvents.QDDealPopup_CloseRequest()
    -- What Civ VI's AI would now give on the arrows is not worth it to the rival: its own price goes to the row instead.
    h.civTakes = constant(true)
    h.exchange({RIVAL}, false)
    assert(byPlayer(exch.rows)[RIVAL].MultiTurnGold == 4)
    h.arrow(RIVAL, -1, exch.controls[RIVAL], true, true)
    assert(exch.lastMtgOffer.MultiTurnGold == 3 and h.dealScreenAccepts(RIVAL))
    -- And nothing is listed that Civ VI's AI refuses at any rate.
    h.civTakes = constant(false)
    h.exchange({RIVAL, STOCK}, false)
    assert(#exch.rows == 0 and not auto.HasJobRunning())

    -- Civ VI's AI offers 20 for the Furs and then refuses that itself on the trade screen: what was agreed stands, once.
    exch.hidden, sale.hidden = true, false
    h.civTerms, h.civTakes = function() return 20, 0 end, constant(false)
    h.fetch({RIVAL}, furs)
    assert(byPlayer(sale.rows)[RIVAL].Total == 20)
    local agreed = h.shared.CivvisRivalsQDState.hasAgreed
    local pair = ME .. ":" .. RIVAL
    h.incoming[pair] = h.newDeal(h.drafts[pair].items)
    assert(not agreed(ME, RIVAL), "a row nobody has opened says nothing")
    sale.OnShowDealDetails(RIVAL)
    assert(agreed(ME, RIVAL) and not agreed(ME, RIVAL2))
    -- Even when C++ DealManager rejects on the second ask and leaves INCOMING empty,
    -- OUTGOING still carries the exact agreed terms.
    h.incoming[pair] = h.newDeal()
    assert(agreed(ME, RIVAL), "empty INCOMING on double-ask REJECTED falls back to agreed OUTGOING")
    h.drafts[pair].items[2]:SetAmount(21)
    assert(not agreed(ME, RIVAL), "edited OUTGOING invalidates agreement")
    h.drafts[pair].items[2]:SetAmount(20)
    h.incoming[pair] = h.newDeal(h.drafts[pair].items)
    h.incoming[pair].items[2]:SetAmount(21)
    assert(not agreed(ME, RIVAL), "nor about other terms")
    h.incoming[pair].items[2]:SetAmount(20)
    h.turn = h.turn + 1
    assert(not agreed(ME, RIVAL), "nor on another turn")
    h.turn = h.turn - 1
    h.events.DiplomacyDealEnacted(STOCK, ME)
    assert(agreed(ME, RIVAL))
    h.events.DiplomacyDealEnacted(ME, RIVAL)
    assert(not agreed(ME, RIVAL), "nor once the deal is made")

    -- The window is closed while Civ VI thinks: the answer opens and lists nothing.
    h = harness()
    auto, sale, buy, exch = h.installQuickDeals()
    buy.hidden, h.slow = false, true
    h.fetch({RIVAL}, {}, "wine")
    h.luaEvents.QDDealPopup_CloseRequest()
    h.answers()
    assert(buy.rows == nil and not auto.HasJobRunning())
    buy.OnShowDealDetails(RIVAL)
    assert(#h.detailsOpened == 0)
    -- The turn ends meanwhile.
    h.fetch({RIVAL}, {}, "wine")
    h.turn = h.turn + 1
    h.answers()
    assert(#buy.rows == 0, "terms of the last turn are not shown")
end

-- =========================================================================
-- 6. Another mod's panels in place of Quick Deals' three, as the accessibility mod Civ VI Access brings them. Ours are not
--    loaded then, and every row, arrow and button still goes by what the rival has agreed to.
-- =========================================================================
do
    local h = harness()
    local auto, sale, buy, exch = h.installQuickDeals(true)
    local agreed = h.shared.CivvisRivalsQDState.hasAgreed
    local function draft(other) return h.drafts[ME .. ":" .. other] end
    buy.hidden = false
    h.fetch({STOCK, RIVAL, RIVAL2}, {}, "favor")
    local map = byPlayer(buy.rows)
    assert(map[STOCK].Total == 1 and map[RIVAL].Total == 120 and map[RIVAL2].Total == 235, "each rival's own price is listed")

    -- An arrow: the row shows the new terms, which are those on the table.
    h.fetch({RIVAL}, {}, "wine")
    local before = buy.rows[1]
    h.arrow(RIVAL, 1, buy.controls[RIVAL], true, false)
    local now = buy.lastMtgOffer
    assert(now and now.PlayerId == RIVAL and now.MultiTurnGold == before.MultiTurnGold + 1 and now.OneTimeGold < before.OneTimeGold,
        "the row follows the arrow")
    local gold = auto.GetPlayerGoldInDeal(draft(RIVAL), ME)
    assert(gold.MultiTurnGold == now.MultiTurnGold and gold.OneTimeGold == now.OneTimeGold, "the row shows what is on the table")

    -- "View deal": the trade screen opens with these terms, on which both have agreed, and no other draft is left behind.
    h.fetch({STOCK, RIVAL, RIVAL2}, {}, "wine")
    buy.OnShowDealDetails(RIVAL)
    assert(#h.detailsOpened == 1 and draft(RIVAL):GetItemCount() == 2, "the agreed terms are on the trade screen")
    assert(draft(RIVAL2):GetItemCount() == 0, "the draft of the rival that was not chosen is cleared")
    h.incoming[ME .. ":" .. RIVAL] = draft(RIVAL)
    assert(agreed(ME, RIVAL) and not agreed(ME, RIVAL2))
    h.turn = h.turn + 1
    assert(not agreed(ME, RIVAL), "not on another turn")
    h.turn = h.turn - 1

    -- Accept, in the panel itself: once, and only what the rival has agreed to.
    h.fetch({RIVAL}, {}, "wine")
    buy.OnAcceptDeal(RIVAL)
    assert(#h.nativeAccepts == 1 and h.nativeAccepts[1][2] == RIVAL)
    buy.OnAcceptDeal(RIVAL)
    assert(#h.nativeAccepts == 1, "a second press settles nothing")

    -- The window is closed and nothing chosen: a trade screen opened later starts empty.
    h.fetch({RIVAL, RIVAL2}, {}, "wine")
    h.luaEvents.QDDealPopup_CloseRequest()
    h.events.LocalPlayerTurnEnd()
    assert(draft(RIVAL):GetItemCount() == 0 and draft(RIVAL2):GetItemCount() == 0)

    -- Gold for Gold: neither side agrees to more, so the row is told its old terms, which can still be accepted.
    buy.hidden, exch.hidden = true, false
    h.exchange({RIVAL}, false)
    local loan = exch.rows[1]
    h.civTakes = constant(false)
    h.arrow(RIVAL, 1, exch.controls[RIVAL], true, true)
    local kept = exch.lastMtgOffer
    assert(kept and kept.MultiTurnGold == loan.MultiTurnGold and kept.OfferedItems[1].Amount == loan.OfferedItems[1].Amount, "the row keeps its terms")
    assert(not auto.HasJobRunning())
    h.civTakes = constant(true)
    exch.OnAcceptDeal(RIVAL)
    assert(#h.nativeAccepts == 2)
end

-- A save loaded from inside the game: LuaEvents may live on, and a second search would answer there.
-- Quick Deals' own listeners are its own affair.
do
    local h = harness()
    local contexts = {h.installQuickDeals()}
    local function left()
        local n = 0
        for _, event in pairs(h.luaEvents) do
            for _, fn in ipairs(event.list) do
                if debug.getinfo(fn, "S").source == "=QuickDeals.lua" then n = n + 1 end
            end
        end
        return n
    end
    assert(left() > 8, "no listeners to take off")
    for _, context in ipairs(contexts) do context.shutdown() end
    assert(left() == 0, left() .. " listeners outlast the game")
    assert(h.shared.CivvisRivalsQDState == nil and h.shared.CivvisRivalsQDGoods == nil)
end

print("workshop_quick_deals_test: ok")
