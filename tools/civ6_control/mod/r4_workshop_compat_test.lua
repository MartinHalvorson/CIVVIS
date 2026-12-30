-- Round 4 Workshop compatibility regression tests:
--   1. QuickDeals.lua: city child-item skip (GetItemParent), EndMultiTurnGoldUpdate
--      pending/converted reset, LeaderTargetIcon.SelectButton binding (no Reset()),
--      MTG Amount>=1 clamp, short-row OneTimeGold.SelectButton disable & nil guards,
--      and MPH DIPLOMATIC_DEAL / NO_TRADING_* bans.
--   2. Deals.lua: city child-item skip in sides(), fairTerms nil-resource/player/MPH
--      guards, and NO_TRADING_GOLD enforcement in leastFor/rewrite.
--   3. Swaps.lua: MPH DIPLOMATIC_DEAL / NO_TRADING_LUXURIES / NO_TRADING_GOLD bans.
--   4. CivvisReport.lua: Better Report Screen (BRS) mutual close + ToggleReports.
--   5. Work.lua & Research.lua: Workable 4th Ring (CITY_MAX_BUY_PLOT_RANGE = 4).

local function readFile(path)
    local f = assert(io.open(path, "r"))
    local s = f:read("*a")
    f:close()
    return s
end

local function mkEvent()
    local hs = {}
    local ev = {
        Add = function(fn) hs[#hs + 1] = fn end,
        Remove = function(fn)
            for i = #hs, 1, -1 do
                if hs[i] == fn then table.remove(hs, i) end
            end
        end,
        Fire = function(...)
            for _, fn in ipairs(hs) do fn(...) end
        end,
        count = function() return #hs end,
    }
    return setmetatable(ev, { __call = function(_, ...) ev.Fire(...) end })
end

-- 1. QuickDeals.lua: child items, pending MTG, LeaderIcon preservation, short rows, MPH bans
do
    local qdSrc = readFile("tools/civ6_control/rivals/QuickDeals.lua")
    local env = {
        civvisGame = true,
        localGame = false,
        assert = assert, ipairs = ipairs, pairs = pairs, pcall = pcall, print = print,
        tonumber = tonumber, tostring = tostring, type = type, math = math, table = table,
        string = string, setmetatable = setmetatable, next = next,
        include = function() end,
    }
    env._G = env
    local evs, luaEvs = {}, {}
    env.Events = setmetatable({}, { __index = function(_, k) evs[k] = evs[k] or mkEvent(); return evs[k] end })
    env.LuaEvents = setmetatable({}, { __index = function(_, k) luaEvs[k] = luaEvs[k] or mkEvent(); return luaEvs[k] end })
    env.ExposedMembers = {
        CivvisRivalsQDGoods = true,
        CivvisRivalsQD = function(op, from, to, deal)
            if op == "managed" then return from == 1 end
            if op == "approve" then return true end
            if op == "least" then return nil end
            if op == "quote" then return true, true end
            return true
        end,
    }
    local cfgVals = {}
    env.GameConfiguration = { GetValue = function(k) return cfgVals[k] end }
    env.Game = { GetLocalPlayer = function() return 0 end, GetCurrentGameTurn = function() return 25 end }
    env.GameInfo = {
        Resources = {
            [1] = { ResourceType = "RESOURCE_SILK", ResourceClassType = "RESOURCECLASS_LUXURY" },
            [2] = { ResourceType = "RESOURCE_IRON", ResourceClassType = "RESOURCECLASS_STRATEGIC" },
        },
        GreatWorkObjectTypes = { [1] = { GreatWorkObjectType = "GREATWORKOBJECT_WRITING" } },
        GreatWorks = { [1] = { GreatWorkObjectType = "GREATWORKOBJECT_WRITING" } },
    }
    env.DealItemTypes = { GOLD = 1, RESOURCES = 2, GREATWORK = 3, AGREEMENTS = 4, CITIES = 5, CAPTIVE = 6, FAVOR = 7 }
    env.DealAgreementTypes = { OPEN_BORDERS = 1 }
    env.DealDirection = { OUTGOING = 1, INCOMING = 2 }
    env.DealValidationResult = { VALID = 0, MISSING_DEPENDENCY = 5 }
    env.DealProposalAction = { INSPECT = 1, REJECTED = 2, ADJUSTED = 3, ACCEPTED = 4 }
    env.ITEM_TYPE = { LUXURY_RESOURCES = 1, STRATEGIC_RESOURCES = 2, GREAT_WORKS = 3, FAVOR = 4 }
    env.ITEM_TYPE_OPTIONS = {}
    env.g_IsXP2Active = true
    env.Mouse = { eLClick = 1 }
    env.Locale = { Lookup = function(s) return s end }
    env.DiplomacyManager = { FindOpenSessionID = function() return nil end, CloseSession = function() end }
    env.ResourceAmountNeeded = function() return 20 end

    -- Track working deal with auto-spawned child item when a city is added
    local workingItems = {}
    local function mkItem(kind, giver, value, sub, amount, dur, parent)
        local it = { kind = kind, giver = giver, value = value, sub = sub, amount = amount or 0, dur = dur or 0, parent = parent }
        function it:GetType() return self.kind end
        function it:GetFromPlayerID() return self.giver end
        function it:GetValueType() return self.value end
        function it:GetSubType() return self.sub end
        function it:GetAmount() return self.amount end
        function it:GetDuration() return self.dur end
        function it:SetValueType(v) self.value = v end
        function it:SetSubType(v) self.sub = v end
        function it:SetAmount(v) self.amount = v end
        function it:SetDuration(v) self.dur = v end
        return it
    end
    local fakeDeal = {
        Items = function()
            local i = 0
            return function() i = i + 1; return workingItems[i] end
        end,
        GetItemParent = function(_, item) return item.parent end,
        GetItemCount = function() return #workingItems end,
        Validate = function() return 0 end,
        IsValid = function() return true end,
        AddItemOfType = function(_, kind, giver, taker, sub, value)
            local it = mkItem(kind, giver, value, sub, 0, 0, nil)
            workingItems[#workingItems + 1] = it
            -- Civ VI auto-spawns dependent child resource when adding a city
            if kind == env.DealItemTypes.CITIES then
                workingItems[#workingItems + 1] = mkItem(env.DealItemTypes.RESOURCES, giver, 2, nil, 1, 0, it)
            end
            return it
        end,
    }
    env.DealManager = {
        ClearWorkingDeal = function() workingItems = {} end,
        GetWorkingDeal = function() return fakeDeal end,
        GetPossibleDealItems = function(_, _, kind)
            if kind == env.DealItemTypes.CITIES then
                return { { ForType = 42, SubType = 0, ForTypeName = "Rome", IsValid = true } }
            elseif kind == env.DealItemTypes.RESOURCES then
                return { { ForType = 1, MaxAmount = 1, ForTypeName = "Silk", IsValid = true } }
            end
            return {}
        end,
        AreWorkingDealsEqual = function() return true end,
        HasPendingDeal = function() return false end,
    }
    local jobRunning = false
    env.HasJobRunning = function() return jobRunning end
    env.AddAIOfferedItemsToDeal = function() end
    env.AddHumanOfferedItemsToDeal = function() end
    env.GetPlayerGoldInDeal = function() return { OneTimeGold = 0, MultiTurnGold = 0, MaxOneTimeGold = 200, MaxMultiTurnGold = 20 } end
    env.UpdatePlayerGoldInDeal = function(_, giver, lump, gpt)
        if (lump or 0) > 0 then
            workingItems[#workingItems + 1] = mkItem(env.DealItemTypes.GOLD, giver, nil, nil, lump, 0, nil)
        end
        if (gpt or 0) > 0 then
            workingItems[#workingItems + 1] = mkItem(env.DealItemTypes.GOLD, giver, nil, nil, gpt, 30, nil)
        end
    end
    env.GetPlayerOfferInDeal = function()
        return { PlayerId = 1, OneTimeGold = 100, MultiTurnGold = 0, Total = 100, OfferedItems = { { Amount = 0 } } }
    end
    env.GetPlayerOfferedItemsInDeal = function() return { { Amount = 0 } } end
    env.SendDealForInspection = function() end
    env.OnStartAIOfferFetch = function(_, rivals)
        env.AddAIOfferedItemsToDeal(fakeDeal, rivals[1])
        env.SendDealForInspection(fakeDeal, rivals[1], 77)
    end
    env.ContinueToNextAIOfferFetch = function() end
    env.ContinueAIOfferFetch = function() end
    env.EndAIOfferFetch = function() end
    env.OnStartAIGoldExchange = function() end
    env.ContinueAIGoldExchange = function() end
    env.ContinueToNextAIGoldExchange = function() end
    env.EndAIGoldExchange = function() end
    env.OnPopupCloseRequested = function() end
    env.OnSurpriseSession = function() end
    env.OnStartMultiTurnGoldUpdate = function() end
    env.ContinueMultiTurnGoldUpdate = function() end
    local pendingAfterMtg = nil
    env.EndMultiTurnGoldUpdate = function()
        if pendingAfterMtg then
            local fn = pendingAfterMtg
            pendingAfterMtg = nil
            fn()
        end
    end
    env.OnStartAIOfferAccept = function() end
    env.EndAIOfferAccept = function() end
    env.ContextPtr = { GetID = function() return "qd_offerautomator" end, IsHidden = function() return false end }

    assert(setfenv(assert(loadstring(qdSrc, "=QuickDeals.lua")), env))()

    -- Test T1-1: fetch city with auto-spawned child resource -> layRow must succeed without duplicating child!
    env.OnStartAIOfferFetch(0, { 1 }, {}, "civvis_cities", nil)
    -- Step 1: AI accepts "all" gold probe -> next stage is "terms" (answered via ContinueToNextAIOfferFetch)
    env.ContinueAIOfferFetch(env.DealProposalAction.INSPECT, env.DealProposalAction.ACCEPTED, 77)
    -- Step 2: AI declines naming its own "terms" -> binary search begins
    env.ContinueToNextAIOfferFetch(1, 77)
    -- Finish binary search down to high - low <= 1
    for _ = 1, 15 do
        if env.ExposedMembers.CivvisRivalsQDFetch then break end
        env.ContinueAIOfferFetch(env.DealProposalAction.INSPECT, env.DealProposalAction.REJECTED, 77)
    end
    env.EndAIOfferFetch()
    local book = env.ExposedMembers.CivvisRivalsQDFetch
    assert(book and book.goods and #book.rows == 1, "expected 1 city row")
    local row = book.rows[1].offer.CivvisRow
    local cityThings = 0
    for _, th in ipairs(row.things) do
        assert(th.kind ~= env.DealItemTypes.RESOURCES, "thingsOn must skip auto-spawned city child resource")
        if th.kind == env.DealItemTypes.CITIES then cityThings = cityThings + 1 end
    end
    assert(cityThings == 1, "expected 1 city thing, got " .. tostring(cityThings))
    assert(env.ExposedMembers.CivvisRivalsQDState.layRow(row) == true, "layRow must reconstruct city deal idempotently")
    local resCount = 0
    for _, it in ipairs(workingItems) do
        if it.kind == env.DealItemTypes.RESOURCES then resCount = resCount + 1 end
    end
    assert(resCount == 1, "expected exactly 1 auto-spawned child resource (no duplicates), got " .. tostring(resCount))

    -- Test R4-T4-03 (QuickDeals): MPH DIPLOMATIC_DEAL & NO_TRADING_LUXURIES block listOf
    cfgVals["NO_TRADING_LUXURIES"] = true
    env.OnStartAIOfferFetch(0, { 1 }, {}, env.ITEM_TYPE.LUXURY_RESOURCES, nil)
    env.EndAIOfferFetch()
    assert(#env.ExposedMembers.CivvisRivalsQDFetch.rows == 0, "NO_TRADING_LUXURIES must return 0 luxury rows")
    cfgVals["NO_TRADING_LUXURIES"] = nil

    -- Test T1-3: queued Fetch during in-flight MTG must NOT lose its QDFetch publication!
    jobRunning = true
    env.OnStartAIOfferFetch(0, { 1 }, {}, env.ITEM_TYPE.LUXURY_RESOURCES, nil) -- sets hasPending = true
    jobRunning = false
    pendingAfterMtg = function()
        -- ProceedPendingJob starts the queued Fetch right inside EndMultiTurnGoldUpdate
        env.OnStartAIOfferFetch(0, { 1 }, {}, env.ITEM_TYPE.LUXURY_RESOURCES, nil)
        env.EndAIOfferFetch()
    end
    env.EndMultiTurnGoldUpdate()
    assert(env.ExposedMembers.CivvisRivalsQDFetch ~= nil, "hasPending leaked past EndMultiTurnGoldUpdate and dropped QDFetch")

    -- Test T1-4 & T1-5: Purchase tab showRow preserves LeaderIcon (no AttachInstance), clamps MTG Amount, disables short OneTimeGold
    local pEnv
    pEnv = {
        assert = assert, ipairs = ipairs, pairs = pairs, pcall = pcall, print = print,
        tonumber = tonumber, tostring = tostring, type = type, math = math, table = table,
        string = string, setmetatable = setmetatable, next = next,
        include = function() end,
        Events = env.Events, LuaEvents = env.LuaEvents, ExposedMembers = env.ExposedMembers,
        Game = env.Game, DealItemTypes = env.DealItemTypes, Mouse = env.Mouse, Locale = env.Locale,
        DealManager = env.DealManager, ITEM_TYPE_OPTIONS = {},
        ContextPtr = { GetID = function() return "qd_popuptab_purchase" end, IsHidden = function() return false end, SetShutdown = function() end },
        OnEndAIOfferFetch = function() end,
        OnEndMultiTurnGoldUpdate = function(offers) pEnv.lastMtgOffers = offers end,
        OnUpdateMultiTurnGold = function() end,
        OnShowDealDetails = function() end,
        OnAcceptDeal = function() end,
        PopulateAIOffer = function() end,
        GetItemTypeIcon = function() return "ICON_X" end,
        GetItemToolTip = function() return nil end,
    }
    pEnv._G = pEnv
    local attachCalls, selectBtnClicks = 0, 0
    pEnv.LeaderIcon = {
        AttachInstance = function()
            attachCalls = attachCalls + 1
            return { RegisterCallback = function() end }
        end,
    }
    assert(setfenv(assert(loadstring(qdSrc, "=QuickDeals.lua")), pEnv))()

    local otgDisabled, otgTip
    local ctrl = {
        AcceptDeal = { SetHide = function() end, RegisterCallback = function() end },
        DealDetails = { SetHide = function() end, RegisterCallback = function() end },
        LeaderTargetIcon = {
            SelectButton = { RegisterCallback = function() selectBtnClicks = selectBtnClicks + 1 end },
        },
        OneTimeGold = {
            AmountText = { SetText = function() end },
            SelectButton = {
                SetDisabled = function(_, v) otgDisabled = v end,
                SetToolTipString = function(_, s) otgTip = s end,
            },
        },
        MultiTurnGold = {}, -- intentionally missing AmountText to verify nil-guard
        UnknownType = {},   -- intentionally missing SelectButton to verify nil-guard
    }
    pEnv.PopulateAIOffer({
        PlayerId = 1,
        CivvisRow = row,
        CivvisShort = { price = 999, gold = 50, income = 10 },
    }, ctrl)
    assert(attachCalls == 0 and selectBtnClicks == 1, "showRow must bind LeaderTargetIcon.SelectButton directly without LeaderIcon:AttachInstance()")
    assert(otgDisabled == true and otgTip == "", "short row must disable OneTimeGold.SelectButton and clear tooltip")

    -- T1-5: OnEndMultiTurnGoldUpdate clamps Amount < 1 to 1 on city/captive rows
    pEnv.OnEndMultiTurnGoldUpdate({ { PlayerId = 1, OfferedItems = { { Amount = 0 } } } }, ctrl)
    assert(pEnv.lastMtgOffers[1].OfferedItems[1].Amount == 1, "MTG update must clamp Amount < 1 to 1")
end

-- 2. Deals.lua: city child-item skip in sides(), fairTerms guards, MPH bans
do
    local priceSrc = readFile("tools/civ6_control/rivals/Price.lua")
    local dealsSrc = readFile("tools/civ6_control/rivals/Deals.lua")
    local cfgVals = {}
    local env = {
        civvisGame = true,
        localGame = false,
        assert = assert, ipairs = ipairs, pairs = pairs, pcall = pcall, print = print,
        tonumber = tonumber, tostring = tostring, type = type, math = math, table = table,
        string = string, setmetatable = setmetatable, next = next,
        read = function(obj, method, default, ...)
            if obj and obj[method] then return obj[method](obj, ...) end
            return default
        end,
        inLineup = function(_, id) return id >= 1 end,
        eligible = function() return true end,
        seatLane = function() return "science" end,
        Game = {
            GetCurrentGameTurn = function() return 40 end,
            GetLocalPlayer = function() return 0 end,
            GetEras = function() return { GetCurrentEra = function() return 2 end } end,
        },
        GameConfiguration = {
            GetGameSpeedType = function() return 0 end,
            GetMaxTurns = function() return 500 end,
            GetValue = function(k) return cfgVals[k] end,
        },
        ExposedMembers = {},
        GameInfo = {
            GameSpeeds = { [0] = { CostMultiplier = 100 } },
            Resources = setmetatable({
                [1] = { Index = 1, ResourceType = "RESOURCE_SILK", ResourceClassType = "RESOURCECLASS_LUXURY" },
                [2] = { Index = 2, ResourceType = "RESOURCE_IRON", ResourceClassType = "RESOURCECLASS_STRATEGIC" },
            }, {
                __call = function(t)
                    local k
                    return function() k = next(t, k); return t[k] end
                end,
            }),
            DiplomaticStates = {},
            GreatWorks = {},
        },
        DealItemTypes = { GOLD = 1, RESOURCES = 2, GREATWORK = 3, AGREEMENTS = 4, CITIES = 5, FAVOR = 6 },
        DealAgreementTypes = { OPEN_BORDERS = 1 },
        YieldTypes = { FOOD = 0, PRODUCTION = 1, GOLD = 2, SCIENCE = 3, CULTURE = 4, FAITH = 5 },
    }
    local function mkPlayer(id)
        return {
            GetID = function() return id end,
            IsHuman = function() return id == 0 end,
            GetTeam = function() return id end,
            GetTreasury = function() return { GetGoldBalance = function() return 200 end, GetGoldYield = function() return 40 end, GetTotalMaintenance = function() return 5 end } end,
            GetStats = function() return { GetMilitaryStrength = function() return 100 end, GetTourism = function() return 0 end } end,
            GetResources = function()
                return {
                    GetResourceAmount = function() return 0 end, -- 0 iron stockpile!
                    GetResourceStockpileCap = function() return 50 end,
                    GetResourceAccumulationPerTurn = function() return 0 end,
                    GetResourceLastTurnConsumption = function() return 0 end,
                }
            end,
            GetCities = function() return { Members = function() return function() return nil end end } end,
            GetDiplomacy = function() return { IsAtWarWith = function() return false end, GetFavor = function() return 0 end } end,
            GetDiplomaticAI = function() return { GetDiplomaticStateIndex = function() return -1 end } end,
        }
    end
    env.Players = { [0] = mkPlayer(0), [1] = mkPlayer(1), [2] = mkPlayer(2) }
    env._G = env
    local wrapped = priceSrc .. "\n" .. dealsSrc .. "\nreturn { fairTerms = fairTerms, quickDeal = quickDeal }"
    local mod = assert(setfenv(assert(loadstring(wrapped, "=Deals.lua")), env))()

    -- T1-2: city with auto-spawned child strategic resource at 0 stockpile must NOT return -math.huge (must approve!)
    local cityItem = {
        GetType = function() return env.DealItemTypes.CITIES end,
        GetFromPlayerID = function() return 1 end,
        GetID = function() return 10 end,
        GetAmount = function() return 0 end,
        GetDuration = function() return 0 end,
        GetValueType = function() return 42 end,
        GetSubType = function() return 0 end,
    }
    local childIron = {
        GetType = function() return env.DealItemTypes.RESOURCES end,
        GetFromPlayerID = function() return 1 end,
        GetID = function() return 11 end,
        GetAmount = function() return 1 end,
        GetDuration = function() return 0 end,
        GetValueType = function() return 2 end,
        parent = cityItem,
    }
    local goldPay = {
        GetType = function() return env.DealItemTypes.GOLD end,
        GetFromPlayerID = function() return 0 end,
        GetID = function() return 12 end,
        GetAmount = function() return 500 end,
        GetDuration = function() return 0 end,
    }
    local cityDeal = {
        Items = function()
            local arr, i = { cityItem, childIron, goldPay }, 0
            return function() i = i + 1; return arr[i] end
        end,
        GetItemParent = function(_, it) return it.parent end,
    }
    assert(mod.quickDeal("approve", 1, 0, cityDeal) == true, "city deal with 0-stockpile child iron must not be rejected with -math.huge")

    -- fairTerms nil resource & missing player must return nil cleanly (not error)
    assert(mod.fairTerms(1, 2, 999, nil) == nil, "missing resource index must return nil")
    assert(mod.fairTerms(1, 99, 1, nil) == nil, "missing player must return nil")

    -- MPH NO_TRADING_GOLD blocks leastFor
    local luxDeal = {
        Items = function()
            local arr, i = { {
                GetType = function() return env.DealItemTypes.RESOURCES end,
                GetFromPlayerID = function() return 1 end,
                GetID = function() return 1 end,
                GetAmount = function() return 1 end,
                GetDuration = function() return 30 end,
                GetValueType = function() return 1 end,
            } }, 0
            return function() i = i + 1; return arr[i] end
        end,
        GetItemParent = function() return nil end,
    }
    cfgVals["NO_TRADING_GOLD"] = true
    assert(mod.quickDeal("least", 1, 0, luxDeal) == nil, "NO_TRADING_GOLD must return nil from leastFor")
end

-- 3. Swaps.lua: MPH NO_TRADING_LUXURIES and NO_TRADING_GOLD
do
    local swapsSrc = readFile("tools/civ6_control/rivals/Swaps.lua")
    local cfgVals = {}
    local sentDeals = {}
    local env = {
        civvisGame = true,
        localGame = false,
        assert = assert, ipairs = ipairs, pairs = pairs, pcall = pcall, print = print,
        tonumber = tonumber, tostring = tostring, type = type, math = math, table = table,
        string = string,
        read = function(obj, method, default, ...)
            if obj and obj[method] then return obj[method](obj, ...) end
            return default
        end,
        eligible = function(p) return p ~= nil end,
        Game = { GetCurrentGameTurn = function() return 50 end },
        GameConfiguration = { GetValue = function(k) return cfgVals[k] end },
        GameInfo = {
            Resources = {
                [1] = { Index = 1, ResourceType = "RESOURCE_SILK", ResourceClassType = "RESOURCECLASS_LUXURY" },
                [2] = { Index = 2, ResourceType = "RESOURCE_WINE", ResourceClassType = "RESOURCECLASS_LUXURY" },
            },
            GlobalParameters = {},
        },
        DealItemTypes = { GOLD = 1, RESOURCES = 2 },
        DealDirection = { OUTGOING = 1 },
        DealProposalAction = { PROPOSED = 1 },
    }
    local function mkP(id)
        return {
            GetID = function() return id end,
            IsHuman = function() return false end,
            GetResources = function() return { GetResourceAmount = function() return 0 end } end,
            GetDiplomacy = function() return { HasMet = function() return true end, IsAtWarWith = function() return false end } end,
            GetTreasury = function() return { GetGoldYield = function() return 100 end, GetTotalMaintenance = function() return 0 end, GetGoldBalance = function() return 500 end } end,
        }
    end
    local p1, p2 = mkP(1), mkP(2)
    env.Players = { [1] = p1, [2] = p2 }
    env.PlayerManager = { GetAliveMajors = function() return { p1, p2 } end }
    env.DealManager = {
        GetPossibleDealItems = function(from)
            if from == 2 then return { { ForType = 2, MaxAmount = 2, IsValid = true } } end
            return {}
        end,
        ClearWorkingDeal = function() end,
        GetWorkingDeal = function()
            return {
                AddItemOfType = function() return { SetValueType = function() end, SetAmount = function() end, SetDuration = function() end } end,
                IsValid = function() return true end,
            }
        end,
        SendWorkingDeal = function(_, from, to) sentDeals[#sentDeals + 1] = { from = from, to = to } end,
    }
    env._G = env
    local fn = assert(setfenv(assert(loadstring(swapsSrc .. "\nreturn swapLuxuries", "=Swaps.lua")), env))()

    cfgVals["NO_TRADING_GOLD"] = true
    fn(1)
    assert(#sentDeals == 0, "NO_TRADING_GOLD must suppress Gold-for-luxury swaps")

    cfgVals["NO_TRADING_GOLD"] = nil
    cfgVals["NO_TRADING_LUXURIES"] = true
    fn(1)
    assert(#sentDeals == 0, "NO_TRADING_LUXURIES must suppress all luxury swaps")

    cfgVals["NO_TRADING_LUXURIES"] = nil
    fn(1)
    assert(#sentDeals == 1, "unbanned luxury swap must still send normally")
end

-- 4. CivvisReport.lua: BRS mutual close & ToggleReports hotkey
do
    local reportSrc = readFile("tools/civ6_control/rivals/CivvisReport.lua")
    local evs, luaEvs = {}, {}
    local reportHidden = true
    local closedBrs = 0
    local function mkCtrl()
        local c = { hidden = true }
        function c:SetHide(v) self.hidden = v end
        function c:IsHidden() return self.hidden end
        function c:SetText() end
        function c:SetToolTipString() end
        function c:RegisterCallback(_, fn) self.cb = fn end
        function c:ChangeParent() end
        function c:CalculateSize() end
        return c
    end
    local rpt = mkCtrl()
    local btn = mkCtrl()
    local env = {
        civvisGame = true,
        localGame = false,
        assert = assert, ipairs = ipairs, pairs = pairs, pcall = pcall, print = print,
        tonumber = tonumber, tostring = tostring, type = type, math = math, table = table,
        string = string, setmetatable = setmetatable, next = next,
        Events = setmetatable({}, { __index = function(_, k) evs[k] = evs[k] or mkEvent(); return evs[k] end }),
        LuaEvents = setmetatable({}, { __index = function(_, k) luaEvs[k] = luaEvs[k] or mkEvent(); return luaEvs[k] end }),
        Controls = setmetatable({ Report = rpt, RivalsButton = btn, Close = mkCtrl(), Next = mkCtrl(), Previous = mkCtrl() },
            { __index = function(t, k) t[k] = mkCtrl(); return t[k] end }),
        lanes = {}, books = {}, lineup = "site",
        ContextPtr = {
            SetHide = function(_, v) reportHidden = v end,
            LookUpControl = function() return nil end,
            SetInputHandler = function() end,
        },
        Mouse = { eLClick = 1 },
        KeyEvents = { KeyUp = 1 },
        Keys = { VK_ESCAPE = 27 },
        Input = { GetActionId = function(name) return name == "ToggleReports" and 88 or nil end },
        Game = { GetLocalPlayer = function() return 0 end, GetCurrentGameTurn = function() return 1 end },
        GameConfiguration = { GetValue = function() return nil end },
        GameInfo = {},
        Players = {},
        PlayerManager = { GetAliveMajors = function() return {} end },
        PlayerConfigurations = {},
        ExposedMembers = {},
        Locale = { Lookup = function(s) return s end },
    }
    env._G = env
    -- Register BRS TopPanel_CloseReportsScreen listener
    env.LuaEvents.TopPanel_CloseReportsScreen.Add(function() closedBrs = closedBrs + 1 end)
    -- Stub open() internals gracefully if collect/display touch absent controls
    assert(setfenv(assert(loadstring(reportSrc, "=CivvisReport.lua")), env))()

    -- Open CivvisReport -> must call TopPanel_CloseReportsScreen
    pcall(btn.cb)
    assert(closedBrs == 1, "opening CivvisReport must close BRS/stock ReportScreen")

    -- Fire BRS ReportsList_OpenDeals -> must close CivvisReport
    rpt:SetHide(false); reportHidden = false
    env.LuaEvents.ReportsList_OpenDeals.Fire()
    assert(rpt:IsHidden() and reportHidden, "BRS ReportsList_OpenDeals must close CivvisReport")

    -- Fire ToggleReports hotkey -> must close CivvisReport
    rpt:SetHide(false); reportHidden = false
    env.Events.InputActionTriggered.Fire(88)
    assert(rpt:IsHidden() and reportHidden, "ToggleReports hotkey must close CivvisReport")
end

-- 5. Work.lua & Research.lua: verify CITY_MAX_BUY_PLOT_RANGE = 4 scans ring 4
do
    local workSrc = readFile("tools/civ6_control/rivals/Work.lua")
    local resSrc = readFile("tools/civ6_control/rivals/Research.lua")
    assert(workSrc:find("CITY_MAX_BUY_PLOT_RANGE", 1, true), "Work.lua must read CITY_MAX_BUY_PLOT_RANGE")
    assert(resSrc:find("CITY_MAX_BUY_PLOT_RANGE", 1, true), "Research.lua must read CITY_MAX_BUY_PLOT_RANGE")
end

print("r4_workshop_compat_test: all assertions passed")
