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
        nativeAsync = false,
        nativeHold = nil,
        nativeGold = 1,
        nativeGpt = 0,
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
                if action == say.ACCEPTED then h.nativeAccepts[#h.nativeAccepts + 1] = {me, other, newDeal(getWorking(2, me, other).items)} end
            end,
        },
        DiplomacyManager = {
            FindOpenSessionID = function(a, b) return h.sessions[a .. ":" .. b] end,
            RequestSession = function() end,
            CloseSession = function() end,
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
    local function loadQDContext(ctxName, upstream)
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
        setfenv(assert(loadstring(qdSrc, "=QuickDeals.lua")), env)()
        return env
    end

    local function installQuickDeals()
        local auto = loadQDContext("qd_offerautomator", function(qd)
            local m_PlayerId, m_IsFetching, m_IsExchanging, m_IsAccepting, m_IsMTGUpdating = -1, false, false, false, false
            local m_PendingJob, m_Offers = nil, {}
            local m_MyOfferedItems, m_AISellingType, m_AISellingSubType = {}, nil, nil

            function qd.HasJobRunning()
                return m_IsFetching or m_IsExchanging or m_IsAccepting or m_IsMTGUpdating
            end
            local function proceedPending()
                if m_PendingJob then
                    local job = m_PendingJob
                    m_PendingJob = nil
                    if job.type == "FETCH" then luaEvents.QD_StartAIOfferFetch(unpack(job.args))
                    elseif job.type == "EXCHANGE" then luaEvents.QD_StartAIGoldExchange(unpack(job.args))
                    elseif job.type == "ACCEPT" then luaEvents.QD_StartAIOfferAccept(unpack(job.args))
                    elseif job.type == "MTG" then luaEvents.QD_StartMultiTurnGoldUpdate(unpack(job.args)) end
                    return true
                end
                return false
            end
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
            function qd.GetPlayerOfferInDeal(deal, pid, other, isAISelling)
                local goldPid = isAISelling and pid or other
                local offered = qd.GetPlayerOfferedItemsInDeal(deal, isAISelling and other or pid)
                local otg, mtg, nonGold = 0, 0, false
                for item in deal:Items() do
                    if item:GetFromPlayerID() == goldPid then
                        if item:GetType() == kinds.GOLD then
                            if item:GetDuration() == 0 then otg = item:GetAmount() else mtg = item:GetAmount() end
                        else
                            nonGold = true
                        end
                    end
                end
                if otg + mtg * 30 > 0 or nonGold then
                    return {PlayerId = other, OneTimeGold = otg, MultiTurnGold = mtg, Total = otg + mtg * 30,
                        OfferedItems = offered, HasNonGoldItem = nonGold, Equalized = true}
                end
                return nil
            end
            function qd.AddAIOfferedItemsToDeal(deal, other)
                if m_AISellingType == "favor" then
                    local it = deal:AddItemOfType(kinds.FAVOR, other)
                    it:SetAmount(math.min(20, h.favor[other] or 0))
                    it:SetDuration(0)
                elseif m_AISellingType == "wine" then
                    local it = deal:AddItemOfType(kinds.RESOURCES, other)
                    it:SetValueType(WINE)
                    it:SetAmount(1)
                    it:SetDuration(30)
                end
            end
            function qd.AddHumanOfferedItemsToDeal(deal, other)
                for _, item in ipairs(m_MyOfferedItems or {}) do
                    if item.kind == kinds.RESOURCES and item.value == WINE and (h.wine[other] or 0) > 0 then
                        -- Rival already owns Wine.
                    else
                        local it = deal:AddItemOfType(item.kind, m_PlayerId)
                        if item.value then it:SetValueType(item.value) end
                        if item.sub then it:SetSubType(item.sub) end
                        it:SetAmount(item.amount)
                        it:SetDuration(item.turns or 0)
                    end
                end
            end
            function qd.EndAIOfferFetch()
                m_IsFetching = false
                if not proceedPending() then luaEvents.QD_EndAIOfferFetch(m_Offers) end
            end
            function qd.OnStartAIOfferFetch(pid, aiList, offeredItems, aiSellingType, aiSellingSubType)
                if qd.HasJobRunning() then
                    m_PendingJob = {type = "FETCH", args = {pid, aiList, offeredItems, aiSellingType, aiSellingSubType}}
                    return
                end
                m_PlayerId, m_IsFetching = pid, true
                m_MyOfferedItems, m_AISellingType, m_AISellingSubType = offeredItems, aiSellingType, aiSellingSubType
                m_Offers = {}
                local function finishNative()
                    for _, other in ipairs(aiList) do
                        h.probes[#h.probes + 1] = other
                        common.DealManager.ClearWorkingDeal(2, pid, other)
                        local deal = getWorking(2, pid, other)
                        if aiSellingType ~= nil then
                            qd.AddAIOfferedItemsToDeal(deal, other)
                        else
                            qd.AddHumanOfferedItemsToDeal(deal, other)
                        end
                        local payer = aiSellingType ~= nil and pid or other
                        if h.nativeGold > 0 then
                            local g = deal:AddItemOfType(kinds.GOLD, payer)
                            g:SetDuration(0)
                            g:SetAmount(h.nativeGold)
                        end
                        if h.nativeGpt > 0 then
                            local g = deal:AddItemOfType(kinds.GOLD, payer)
                            g:SetDuration(30)
                            g:SetAmount(h.nativeGpt)
                        end
                        local offer = qd.GetPlayerOfferInDeal(deal, pid, other, aiSellingType ~= nil)
                        if offer then m_Offers[#m_Offers + 1] = offer end
                    end
                    qd.EndAIOfferFetch()
                end
                if h.nativeAsync and #aiList > 0 then
                    h.nativeHold = finishNative
                else
                    finishNative()
                end
            end
            function qd.EndAIGoldExchange()
                m_IsExchanging = false
                if not proceedPending() then luaEvents.QD_EndAIGoldExchange(m_Offers) end
            end
            function qd.OnStartAIGoldExchange(pid, aiList, isPlayerOTG)
                if qd.HasJobRunning() then
                    m_PendingJob = {type = "EXCHANGE", args = {pid, aiList, isPlayerOTG}}
                    return
                end
                m_PlayerId, m_IsExchanging, m_Offers = pid, true, {}
                for _, other in ipairs(aiList) do
                    h.probes[#h.probes + 1] = other
                    common.DealManager.ClearWorkingDeal(2, pid, other)
                    local deal = getWorking(2, pid, other)
                    local ai = deal:AddItemOfType(kinds.GOLD, other)
                    local me = deal:AddItemOfType(kinds.GOLD, pid)
                    if isPlayerOTG then
                        ai:SetDuration(30); ai:SetAmount(h.nativeExchangeHuman)
                        me:SetDuration(0); me:SetAmount(h.nativeExchangeAI)
                    else
                        ai:SetDuration(0); ai:SetAmount(h.nativeExchangeAI)
                        me:SetDuration(30); me:SetAmount(h.nativeExchangeHuman)
                    end
                    local offer = qd.GetPlayerOfferInDeal(deal, pid, other, true)
                    if offer then m_Offers[#m_Offers + 1] = offer end
                end
                qd.EndAIGoldExchange()
            end
            function qd.OnStartMultiTurnGoldUpdate(pid, other, delta, ctrl, isPlayerMTG, isGoldExchange, goldRatio)
                if qd.HasJobRunning() then
                    m_PendingJob = {type = "MTG", args = {pid, other, delta, ctrl, isPlayerMTG, isGoldExchange, goldRatio}}
                    return
                end
                h.probes[#h.probes + 1] = other
                luaEvents.QD_EndMultiTurnGoldUpdate({}, ctrl)
            end
            function qd.EndAIOfferAccept()
                m_IsAccepting = false
                if not proceedPending() then luaEvents.QD_EndAIOfferAccept({}) end
            end
            function qd.OnStartAIOfferAccept(pid, other)
                if qd.HasJobRunning() then
                    m_PendingJob = {type = "ACCEPT", args = {pid, other}}
                    return
                end
                m_PlayerId, m_IsAccepting = pid, true
                common.DealManager.SendWorkingDeal(say.ACCEPTED, pid, other)
                qd.EndAIOfferAccept()
            end
            function qd.OnPopupCloseRequested() luaEvents.QDDealPopup_Closed() end
            function qd.OnSurpriseSession()
                m_IsFetching, m_IsExchanging, m_IsAccepting, m_IsMTGUpdating = false, false, false, false
                luaEvents.QDDealPopup_Closed()
            end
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
                    h.detailsOpened[#h.detailsOpened + 1] = other
                    luaEvents.QDDealPopup_CloseRequest()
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
            end)
        end

        local sale = makeTab("qd_popuptab_sale", false)
        local buy = makeTab("qd_popuptab_purchase", false)
        local exch = makeTab("qd_popuptab_exchange", true)
        return auto, sale, buy, exch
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
    h.luaEvents.QD_StartAIOfferFetch(ME, {STOCK, RIVAL, RIVAL2}, {}, "favor")
    -- Native probes touched ONLY STOCK, never CIVVIS rivals.
    assert(#h.probes == 1 and h.probes[1] == STOCK, "must split CIVVIS rivals before native probes")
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
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL}, {}, "wine")
    local spare = byPlayer(buy.rows)[RIVAL]
    assert(spare and spare.Total == 10 and h.dealScreenAccepts(RIVAL), "spare luxury quote: " .. tostring(spare and spare.Total))
    -- Last copy of Wine (RIVAL has only 1 copy) costs far more than a spare copy!
    h.wine[RIVAL] = 1
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL}, {}, "wine")
    local last = byPlayer(buy.rows)[RIVAL]
    assert(last and last.Total > spare.Total * 4 and h.dealScreenAccepts(RIVAL),
        "last copy must cost much more than spare: " .. tostring(last and last.Total))

    -- Purchase MTG arrow: +1 GPT lowers lump Gold and remains fair in DealScreen.
    local beforeLump = last.OneTimeGold
    h.luaEvents.QD_StartMultiTurnGoldUpdate(ME, RIVAL, 1, buy.controls[RIVAL], true, false)
    assert(buy.lastMtgOffer and buy.lastMtgOffer.MultiTurnGold == 1 and buy.lastMtgOffer.OneTimeGold < beforeLump)
    assert(h.dealScreenAccepts(RIVAL), "MTG-adjusted purchase quote agrees with DealScreen")
    -- Clicking Details after MTG update succeeds with the updated quote fingerprint!
    buy.OnShowDealDetails(RIVAL)
    assert(#h.detailsOpened == 1 and h.detailsOpened[1] == RIVAL)

    -- Sale tab: selling Furs to stranger RIVAL respects credit limit (<= 60 lump, rest in GPT);
    -- selling to Friend RIVAL2 pays more lump Gold without credit cap!
    buy.hidden, sale.hidden = true, false
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL, RIVAL2}, {{kind = kinds.RESOURCES, value = FURS, amount = 1, turns = 30}}, nil)
    local saleMap = byPlayer(sale.rows)
    assert(saleMap[RIVAL] and saleMap[RIVAL].OneTimeGold <= 60 and saleMap[RIVAL].MultiTurnGold > 0,
        "stranger limits upfront lump gold and pays rest in GPT")
    assert(saleMap[RIVAL2] and saleMap[RIVAL2].OneTimeGold > 60, "friend has no stranger credit cap")
    assert(h.dealScreenAccepts(RIVAL) and h.dealScreenAccepts(RIVAL2), "sale quotes agree with DealScreen")

    -- Sale MTG arrow: +1 GPT shifts lump -> GPT while staying fair.
    local oldGpt = saleMap[RIVAL].MultiTurnGold
    h.luaEvents.QD_StartMultiTurnGoldUpdate(ME, RIVAL, 1, sale.controls[RIVAL], false, false)
    assert(sale.lastMtgOffer and sale.lastMtgOffer.MultiTurnGold == oldGpt + 1)
    assert(h.dealScreenAccepts(RIVAL), "MTG-adjusted sale quote agrees with DealScreen")

    -- Selling a luxury the rival already owns produces no offer.
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL}, {{kind = kinds.RESOURCES, value = WINE, amount = 1, turns = 30}}, nil)
    assert(#sale.rows == 0, "all-CIVVIS zero-offer search finishes cleanly with empty rows")

    -- Exchange tab: stranger RIVAL caps loan at credit (60); friend RIVAL2 lends up to 300.
    sale.hidden, exch.hidden = true, false
    h.luaEvents.QD_StartAIGoldExchange(ME, {STOCK, RIVAL, RIVAL2}, false)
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
    h.luaEvents.QD_StartMultiTurnGoldUpdate(ME, RIVAL, 1, exch.controls[RIVAL], true, true)
    assert(exch.lastMtgOffer == nil, "refuse to charge more GPT for 0 extra lump gold at credit cap")
    h.luaEvents.QD_StartMultiTurnGoldUpdate(ME, RIVAL, -1, exch.controls[RIVAL], true, true)
    assert(exch.lastMtgOffer and exch.lastMtgOffer.MultiTurnGold == 3 and exch.lastMtgOffer.OfferedItems[1].Amount < 60)
    assert(h.dealScreenAccepts(RIVAL), "lowered exchange quote agrees with DealScreen")

    -- Exchange tab (human gives lump, AI gives GPT).
    h.luaEvents.QD_StartAIGoldExchange(ME, {RIVAL}, true)
    local rev = byPlayer(exch.rows)[RIVAL]
    assert(rev and rev.Civvis and rev.OfferedItems[1].Duration == 30 and rev.OneTimeGold > 0)
    assert(h.dealScreenAccepts(RIVAL), "reverse exchange quote agrees with DealScreen")
end

-- =========================================================================
-- 3. Queued pending job during async native fetch & all-CIVVIS completion.
-- =========================================================================
do
    local h = harness()
    local auto, sale, buy, exch = h.installQuickDeals()
    buy.hidden, h.nativeAsync = false, true
    h.luaEvents.QD_StartAIOfferFetch(ME, {STOCK, RIVAL}, {}, "favor")
    assert(auto.HasJobRunning(), "async native fetch in flight")
    -- Queue a second search (wine) while the first (favor) is still waiting on STOCK.
    h.luaEvents.QD_StartAIOfferFetch(ME, {STOCK, RIVAL}, {}, "wine")
    -- Complete first native fetch -> must skip stale favor quote for RIVAL and start queued wine fetch!
    local first = h.nativeHold
    h.nativeHold = nil
    first()
    assert(h.nativeHold ~= nil, "queued wine fetch started for STOCK")
    -- Complete second native fetch -> final rows contain wine offers for both STOCK and RIVAL.
    local second = h.nativeHold
    h.nativeHold = nil
    second()
    local map = byPlayer(buy.rows)
    assert(map[STOCK] and map[RIVAL] and map[RIVAL].Total == 10, "queued job finished with wine quote")

    -- All-CIVVIS search completes synchronously with zero native probes.
    h.probes = {}
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL, RIVAL2}, {}, "favor")
    assert(#h.probes == 0 and #buy.rows == 2, "all-CIVVIS search completes with zero native probes")

    -- When CIVVIS AI fix API is absent (e.g. Firaxis lineup), Quick Deals is pure native passthrough.
    h.shared.CivvisRivalsQuickDeal = nil
    h.nativeAsync = false
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL}, {}, "favor")
    assert(#h.probes == 1 and h.probes[1] == RIVAL, "inactive CIVVIS leaves Quick Deals stock")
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
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL, RIVAL2}, {}, "favor")
    assert(byPlayer(buy.rows)[RIVAL] ~= nil and byPlayer(buy.rows)[RIVAL2] ~= nil, "a leftover table hides no rival")
    for item in h.drafts[ME .. ":" .. RIVAL]:Items() do
        assert(item:GetType() ~= kinds.RESOURCES and item:GetAmount() ~= 77, "nothing of the old talk is in the new offer")
    end
    buy.hidden, exch.hidden = true, false
    h.drafts[ME .. ":" .. RIVAL] = leftover()
    h.luaEvents.QD_StartAIGoldExchange(ME, {RIVAL}, false)
    assert(byPlayer(exch.rows)[RIVAL] ~= nil, "nor in the Exchange tab")
    buy.hidden, exch.hidden = false, true
    h.drafts[ME .. ":" .. RIVAL] = h.newDeal()

    -- A talk that is open now keeps its table.
    local open = leftover()
    h.drafts[ME .. ":" .. RIVAL], h.sessions[ME .. ":" .. RIVAL] = open, 9
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL, RIVAL2}, {}, "favor")
    assert(byPlayer(buy.rows)[RIVAL] == nil and h.drafts[ME .. ":" .. RIVAL] == open and open:GetItemCount() == 2,
        "the table of an open talk is untouched")
    h.drafts[ME .. ":" .. RIVAL], h.sessions[ME .. ":" .. RIVAL] = h.newDeal(), nil

    -- So does an offer on its way to the trade screen.
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL}, {}, "favor")
    local chosen = h.drafts[ME .. ":" .. RIVAL]
    local count = chosen:GetItemCount()
    assert(h.shared.CivvisRivalsQDState.verifyForDetails(ME, RIVAL) and count > 0)
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL}, {}, "favor")
    assert(byPlayer(buy.rows)[RIVAL] == nil and h.drafts[ME .. ":" .. RIVAL] == chosen and chosen:GetItemCount() == count,
        "an offer being opened is not replaced")
    h.luaEvents.QDDealPopup_CloseRequest()
    h.drafts[ME .. ":" .. RIVAL] = h.newDeal()

    -- (b) Pending deal is never overwritten or cleared.
    h.pending[ME .. ":" .. RIVAL] = true
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL, RIVAL2}, {}, "favor")
    assert(byPlayer(buy.rows)[RIVAL] == nil, "pending deal rival skipped")
    h.pending[ME .. ":" .. RIVAL] = nil

    -- (c) Tampering with a quoted working deal (20 Favor -> 1 Gold, or +1 Iron) blocks Details AND direct Accept!
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL}, {}, "favor")
    local deal = h.drafts[ME .. ":" .. RIVAL]
    deal.items[2]:SetAmount(1)
    buy.OnShowDealDetails(RIVAL)
    h.luaEvents.QD_StartAIOfferAccept(ME, RIVAL)
    assert(#h.detailsOpened == 0 and #h.nativeAccepts == 0, "edited 1-gold deal refused on both Details and Accept")
    -- Also try adding a trivial extra item (1 Iron).
    h.drafts[ME .. ":" .. RIVAL] = h.newDeal()
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL}, {}, "favor")
    local extra = h.drafts[ME .. ":" .. RIVAL]:AddItemOfType(kinds.RESOURCES, ME)
    extra:SetValueType(IRON); extra:SetAmount(1); extra:SetDuration(0)
    buy.OnShowDealDetails(RIVAL)
    h.luaEvents.QD_StartAIOfferAccept(ME, RIVAL)
    assert(#h.detailsOpened == 0 and #h.nativeAccepts == 0, "disguised extra-item edit refused")

    -- (d) Mid-turn state change (rival loses favor or human loses gold) fails live reprice.
    h.drafts[ME .. ":" .. RIVAL] = h.newDeal()
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL}, {}, "favor")
    h.favor[RIVAL] = 5
    buy.OnShowDealDetails(RIVAL)
    h.luaEvents.QD_StartAIOfferAccept(ME, RIVAL)
    assert(#h.detailsOpened == 0 and #h.nativeAccepts == 0, "mid-turn favor drop invalidates quote")
    h.favor[RIVAL] = 40

    -- (e) Turn change invalidates quote.
    h.drafts[ME .. ":" .. RIVAL] = h.newDeal()
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL}, {}, "favor")
    h.turn = h.turn + 1
    buy.OnShowDealDetails(RIVAL)
    h.luaEvents.QD_StartAIOfferAccept(ME, RIVAL)
    assert(#h.detailsOpened == 0 and #h.nativeAccepts == 0, "turn change invalidates stale quote")

    -- (f) Cancellation (QDDealPopup_CloseRequest) invalidates quote & cleans our speculative draft.
    h.drafts[ME .. ":" .. RIVAL] = h.newDeal()
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL}, {}, "favor")
    h.luaEvents.QDDealPopup_CloseRequest()
    assert(h.drafts[ME .. ":" .. RIVAL]:GetItemCount() == 0, "cancel clears our speculative draft")
    buy.OnShowDealDetails(RIVAL)
    h.luaEvents.QD_StartAIOfferAccept(ME, RIVAL)
    assert(#h.detailsOpened == 0 and #h.nativeAccepts == 0, "cancelled quote cannot settle")

    -- (g) Direct QD_StartAIOfferAccept succeeds ONCE on a fresh unedited fair quote, and blocks duplicate clicks.
    h.luaEvents.QD_StartAIOfferFetch(ME, {RIVAL}, {}, "favor")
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

print("workshop_quick_deals_test: ok")
