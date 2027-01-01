-- The Purchase tab of Quick Deals with CIVVIS AI fix (QuickDeals.lua): every good a rival can sell has a row of its own, at the
-- least Gold for which the rival and Civ VI's AI both let it go, or as out of reach. Run from the repository root under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local file = assert(io.open(here .. "/workshop_quick_deals_test.lua"))
local source = file:read("*a")
file:close()
-- The two games, Quick Deals and Civ VI, are those of the other test.
local setup = assert(source:match("^(.-)\n%-%- =+\n%-%- 1%. "), "the harness of workshop_quick_deals_test.lua")
local harness, say, kinds, pacts, ME, RIVAL, STOCK, WINE, FURS, IRON = assert(loadstring(
    setup .. "\nreturn harness, say, kinds, pacts, ME, RIVAL, STOCK, WINE, FURS, IRON", "=harness"))()

local ITEM_TYPE = {LUXURY_RESOURCES = 1, STRATEGIC_RESOURCES = 2, GREAT_WORKS = 3, FAVOR = 4}

-- A game in which the trade screen lists what each rival holds, and Quick Deals knows its own kinds of goods.
local function game()
    local h = harness()
    -- What each rival can put on the trade screen: rows of kind, value, sub-type, the most, and whether it is greyed out.
    h.holds = {[RIVAL] = {}, [STOCK] = {}}
    local common = h.common
    common.DealManager.GetPossibleDealItems = function(from, to, kind)
        assert(to == ME)
        local list = {}
        for _, one in ipairs(h.holds[from] or {}) do
            if one.kind == kind then
                list[#list + 1] = {ForType = one.value, SubType = one.sub, ForTypeDescriptionID = one.sub, ForTypeName = one.name,
                    MaxAmount = one.most or 1, Duration = one.turns or 30, IsValid = not one.greyed, ValidationResult = one.greyed and 9 or 0}
            end
        end
        return list
    end
    common.DealManager.AreWorkingDealsEqual = function(a, b)
        local function text(deal)
            local rows = {}
            for item in deal:Items() do
                rows[#rows + 1] = table.concat({item.giver, item.kind, item.amount, item.turns, item.value or "", item.sub or ""}, ":")
            end
            table.sort(rows)
            return table.concat(rows, ";")
        end
        return text(common.DealManager.GetWorkingDeal(1, a, b)) == text(common.DealManager.GetWorkingDeal(2, a, b))
    end
    common.ITEM_TYPE = ITEM_TYPE
    common.g_IsXP2Active = true
    common.DIPLOMATIC_FAVOR_INDEX, common.DIPLOMATIC_FAVOR_THRESHOLD = 1, 20
    common.ITEM_TYPE_OPTIONS = {{"LUXURIES", 1}, {"STRATEGICS", 2}, {"WORKS", 3}, {"FAVOR", 4}}
    common.GameInfo.GreatWorkObjectTypes = {[1] = {GreatWorkObjectType = "GREATWORKOBJECT_WRITING"}}
    common.GetItemTypeIcon = function() return "ICON" end
    common.GetItemToolTip = function() return nil end
    h.room = 50
    common.ResourceAmountNeeded = function(_, _, limitToCap)
        assert(limitToCap == true)
        return h.room
    end
    return h
end

-- The controls of one line, as the panel's XML has them, and the clicks a person makes on them.
local function line()
    local function control()
        local c = {hidden = false, on = {}}
        function c:SetHide(v) self.hidden = v end
        function c:SetDisabled(v) self.disabled = v end
        function c:SetText(v) self.text = v end
        function c:SetToolTipString(v) self.tip = v end
        function c:RegisterCallback(button, fn) self.on[button] = fn end
        return c
    end
    local gold = {AmountText = control(), SelectButton = control()}
    return {AcceptDeal = control(), DealDetails = control(), IncreaseMTG = control(), DecreaseMTG = control(), OneTimeGold = gold,
        MultiTurnGold = {AmountText = control()}, UnknownType = {SelectButton = control()}, ExtraIndicator = control()}
end

-- Opens Quick Deals and chooses a kind of goods. The rows come in the order in which they are shown.
local function open(h)
    -- The tab's own way to the arrows (qd_popuptab_purchase.lua:211).
    h.common.OnUpdateMultiTurnGold = function(other, delta, controls)
        h.luaEvents.QD_StartMultiTurnGoldUpdate(ME, other, delta, controls, true)
        if not h.slow then h.answers() end
    end
    local auto, sale, buy = h.installQuickDeals()
    buy.hidden = false
    h.auto, h.buy = auto, buy
    function h.look(kind, subtype)
        h.sent = {}
        h.fetch(h.rivals or {RIVAL, STOCK}, {}, kind, subtype)
        h.lines = {}
        for i, offer in ipairs(buy.rows or {}) do
            h.lines[i] = line()
            buy.PopulateAIOffer(offer, h.lines[i])
        end
        return buy.rows
    end
    return h
end

local function total(deal)
    local sum = 0
    for item in deal:Items() do
        if item:GetType() == kinds.GOLD then sum = sum + item:GetAmount() * (item:GetDuration() > 0 and 30 or 1) end
    end
    return sum
end

local function good(offer) return offer.OfferedItems[1] end
local function click(control) assert(not control.hidden, "a hidden button"); control.on[1]() end

-- =========================================================================
-- 1. Every luxury has its own row: the spare one, the last copy, and one the person has already. The price is the least one.
-- =========================================================================
do
    local h = open(game())
    h.wine[ME], h.furs[RIVAL], h.gold[ME] = 1, 1, 5000
    h.holds[RIVAL] = {{kind = kinds.RESOURCES, value = WINE, most = 2}, {kind = kinds.RESOURCES, value = FURS, most = 1},
        {kind = kinds.RESOURCES, value = IRON, most = 20}}
    local rows = h.look(ITEM_TYPE.LUXURY_RESOURCES)
    assert(#rows == 2 and good(rows[1]).Id == WINE and good(rows[2]).Id == FURS, "each luxury, and no Iron")
    assert(rows[1].Civvis and rows[1].Total == 10 and rows[2].Total > 40, "a spare copy is cheap and the last one is not: " .. rows[2].Total)
    -- One question each: Civ VI's AI took the rival's own price at once.
    assert(table.concat(h.sent, ", ") == "inspect 2, inspect 2", table.concat(h.sent, ", "))

    -- Not a coin less: the rival itself turns that down on the trade screen.
    for i, offer in ipairs(rows) do
        local row = offer.CivvisRow
        assert(h.shared.CivvisRivalsQDState.layRow(row))
        assert(h.dealScreenAccepts(RIVAL), "the trade screen takes row " .. i)
        for item in h.drafts[ME .. ":" .. RIVAL]:Items() do
            if item:GetType() == kinds.GOLD then item:SetAmount(item:GetAmount() - 1) end
        end
        assert(not h.dealScreenAccepts(RIVAL), "and not for a coin less, row " .. i)
        h.drafts[ME .. ":" .. RIVAL] = h.newDeal()
    end

    -- "View deal" on the first row opens the first good, though the second was asked about last.
    click(h.lines[1].DealDetails)
    assert(#h.detailsOpened == 1 and h.detailsOpened[1] == RIVAL)
    local deal = h.drafts[ME .. ":" .. RIVAL]
    assert(deal:GetItemCount() == 2 and deal.items[1]:GetValueType() == WINE and total(deal) == 10, "with its own price")
    h.incoming[ME .. ":" .. RIVAL] = deal
    assert(h.shared.CivvisRivalsQDState.hasAgreed(ME, RIVAL), "and the terms both have agreed to stand there")
end

-- =========================================================================
-- 2. A price beyond the person's Gold is shown all the same, with what is missing. Its good alone goes to the trade screen.
-- =========================================================================
do
    local h = open(game())
    h.wine[RIVAL], h.gold[ME], h.income[ME] = 1, 12, 0
    h.holds[RIVAL] = {{kind = kinds.RESOURCES, value = WINE, most = 1}}
    local rows = h.look(ITEM_TYPE.LUXURY_RESOURCES)
    assert(#rows == 1 and #h.sent == 0, "the rival's own price needs no question")
    local price = rows[1].OneTimeGold
    assert(price > 40 and rows[1].Total == price and rows[1].CivvisShort.price == price and not rows[1].HasNonGoldItem)
    local l = h.lines[1]
    assert(l.OneTimeGold.AmountText.text:find(price, 1, true) and l.OneTimeGold.AmountText.text:find("Civ6Red", 1, true))
    assert(not l.ExtraIndicator.hidden and l.ExtraIndicator.tip:find("LOC_DEAL_GOLD_NOT_ENOUGH_IN_TREASURY", 1, true)
        and l.ExtraIndicator.tip:find("12 ", 1, true) and l.ExtraIndicator.tip:find(price .. " ", 1, true), l.ExtraIndicator.tip)
    assert(l.AcceptDeal.hidden and l.IncreaseMTG.disabled and l.DecreaseMTG.disabled)
    click(l.DealDetails)
    local deal = h.drafts[ME .. ":" .. RIVAL]
    assert(#h.detailsOpened == 1 and deal:GetItemCount() == 1 and deal.items[1]:GetValueType() == WINE)

    -- The same person with an income pays the rest by the turn.
    h = open(game())
    h.wine[RIVAL], h.gold[ME], h.income[ME] = 1, 12, 50
    h.holds[RIVAL] = {{kind = kinds.RESOURCES, value = WINE, most = 1}}
    rows = h.look(ITEM_TYPE.LUXURY_RESOURCES)
    assert(rows[1].OneTimeGold == 12 and rows[1].MultiTurnGold > 0 and not rows[1].CivvisShort)
    assert(h.shared.CivvisRivalsQDState.layRow(rows[1].CivvisRow) and h.dealScreenAccepts(RIVAL))
end

-- =========================================================================
-- 3. Civ VI's AI wants more than the rival, names no terms, or refuses everything the person has.
-- =========================================================================
do
    local h = open(game())
    h.rivals, h.gold[ME], h.income[ME] = {RIVAL}, 900, 40
    h.holds[RIVAL] = {{kind = kinds.RESOURCES, value = WINE, most = 2}}
    -- It names its terms when it is asked.
    h.civTakes = function(_, deal) return total(deal) >= 137 end
    h.civTerms = function() return 137, 0 end
    local rows = h.look(ITEM_TYPE.LUXURY_RESOURCES)
    assert(#rows == 1 and rows[1].Total == 137 and table.concat(h.sent, ", ") == "inspect 2, inspect 2, equalize 2", table.concat(h.sent, ", "))
    -- It has none, though it would sell: the least it takes is found by asking.
    h.civTerms = function() return nil end
    rows = h.look(ITEM_TYPE.LUXURY_RESOURCES)
    assert(#rows == 1 and rows[1].OneTimeGold == 137 and rows[1].MultiTurnGold == 0 and #h.sent <= 14, #h.sent)
    -- Beyond the purse the rest is paid by the turn.
    h.gold[ME] = 100
    rows = h.look(ITEM_TYPE.LUXURY_RESOURCES)
    assert(rows[1].OneTimeGold == 100 and rows[1].MultiTurnGold == 2, rows[1].MultiTurnGold)
    -- All the Gold there is does not do. The row says so and gives no price it does not know.
    h.civTakes = function() return false end
    rows = h.look(ITEM_TYPE.LUXURY_RESOURCES)
    assert(#rows == 1 and rows[1].CivvisShort and rows[1].CivvisShort.price == nil and rows[1].Total == math.huge)
    local l = h.lines[1]
    assert(l.OneTimeGold.AmountText.text:find(">100", 1, true) and l.MultiTurnGold.AmountText.text:find(">40", 1, true))
    assert(l.UnknownType.SelectButton.hidden and not l.DealDetails.hidden)
    -- An answer that is neither yes nor no is a no, and the search ends.
    h.civTakes = function() return say.ADJUSTED end
    rows = h.look(ITEM_TYPE.LUXURY_RESOURCES)
    assert(#rows == 1 and rows[1].CivvisShort and not h.auto.HasJobRunning())
    assert(h.drafts[ME .. ":" .. RIVAL]:GetItemCount() == 0, "nothing is left on the table")
end

-- =========================================================================
-- 4. A rival that Civ VI's AI plays: each good by itself, too. With one good, Quick Deals' own button settles it at a click.
-- =========================================================================
do
    local h = open(game())
    h.rivals, h.gold[ME] = {STOCK}, 500
    h.holds[STOCK] = {{kind = kinds.RESOURCES, value = WINE, most = 1}}
    h.civTerms = function() return 33, 0 end
    local rows = h.look(ITEM_TYPE.LUXURY_RESOURCES)
    assert(#rows == 1 and rows[1].Total == 33 and not rows[1].Civvis and table.concat(h.sent, ", ") == "inspect 4, equalize 4")
    assert(not h.lines[1].AcceptDeal.hidden and h.lines[1].DealDetails.hidden)
    click(h.lines[1].AcceptDeal)
    assert(#h.nativeAccepts == 1 and total(h.nativeAccepts[1][3]) == 33)

    -- With two, each opens on the trade screen with its own terms: Civ VI's AI has the other one in mind.
    h.holds[STOCK][2] = {kind = kinds.RESOURCES, value = FURS, most = 3}
    h.civTerms = function(_, deal) return deal.items[1]:GetValueType() == WINE and 33 or 44, 0 end
    rows = h.look(ITEM_TYPE.LUXURY_RESOURCES)
    assert(#rows == 2 and rows[1].Total == 33 and rows[2].Total == 44)
    assert(h.lines[1].AcceptDeal.hidden and h.lines[2].AcceptDeal.hidden)
    click(h.lines[1].DealDetails)
    local deal = h.drafts[ME .. ":" .. STOCK]
    assert(#h.detailsOpened == 1 and deal.items[1]:GetValueType() == WINE and total(deal) == 33)
    -- An answer that comes too late speaks of another good, and names no price for this one.
    h.civTerms = function(_, asked)
        if asked.items[1]:GetValueType() == FURS then asked.items[1]:SetValueType(WINE) end
        return 33, 0
    end
    h.civTakes = function() return false end
    rows = h.look(ITEM_TYPE.LUXURY_RESOURCES)
    assert(#rows == 2 and rows[1].Total == 33 and good(rows[2]).Id == FURS and rows[2].CivvisShort)
end

-- =========================================================================
-- 5. The other kinds: a stockpile in a small lot and as a whole, Favor, each Great Work, Open Borders, cities and captured Spies.
-- =========================================================================
do
    local h = open(game())
    h.rivals, h.gold[ME] = {RIVAL}, 9000
    h.holds[RIVAL] = {
        {kind = kinds.RESOURCES, value = IRON, most = 30}, {kind = kinds.FAVOR, most = 7},
        {kind = kinds.GREATWORK, value = 900, sub = 2}, {kind = kinds.GREATWORK, value = 901, sub = 2}, {kind = kinds.GREATWORK, value = 902, sub = 1},
        {kind = kinds.AGREEMENTS, sub = pacts.OPEN_BORDERS, turns = 20}, {kind = kinds.AGREEMENTS, sub = pacts.JOINT_WAR, turns = 20},
        {kind = kinds.CITIES, value = 65536, sub = 0, name = "LOC_CITY_NAME_AACHEN", greyed = true},
        {kind = kinds.CITIES, value = 131073, sub = 0, name = "LOC_CITY_NAME_TRIER"},
        {kind = kinds.CAPTIVE, value = 5, name = "LOC_SPY_NAME"},
    }
    local rows = h.look(ITEM_TYPE.STRATEGIC_RESOURCES, IRON)
    assert(#rows == 2 and good(rows[1]).Amount == 10 and good(rows[2]).Amount == 30 and rows[1].Total <= rows[2].Total)
    -- No more than there is room for, and nothing when the stockpile is full.
    h.room = 14
    rows = h.look(ITEM_TYPE.STRATEGIC_RESOURCES, IRON)
    assert(good(rows[2]).Amount == 14)
    h.room = 0
    assert(#h.look(ITEM_TYPE.STRATEGIC_RESOURCES, IRON) == 0)
    -- Favor below the 20 Quick Deals asks for. 7 x 5.5 = 38.5 and 5 more, to the coin.
    rows = h.look(ITEM_TYPE.FAVOR)
    assert(#rows == 1 and good(rows[1]).Amount == 7 and rows[1].Total == 44, rows[1] and rows[1].Total)
    rows = h.look(ITEM_TYPE.GREAT_WORKS, 1)
    assert(#rows == 2 and good(rows[1]).Id == 900 and good(rows[2]).Id == 901, "each Writing, and no Product")
    rows = h.look("civvis_borders")
    assert(#rows == 1 and good(rows[1]).Id == pacts.OPEN_BORDERS and good(rows[1]).Duration == 20 and rows[1].Total < 60)
    -- A city has no price of the rival's own. Civ VI's AI names one here, and the capital is greyed out on the trade screen.
    h.civTerms = function() return 2100, 0 end
    h.civTakes = function(_, deal) return total(deal) >= 2100 end
    rows = h.look("civvis_cities")
    assert(#rows == 1 and good(rows[1]).Name == "LOC_CITY_NAME_TRIER" and rows[1].Total == 2100)
    assert(h.buy.GetItemTypeIcon(good(rows[1])) == "ICON_BUILDINGS" and h.buy.GetItemToolTip(good(rows[1])) == "LOC_CITY_NAME_TRIER")
    -- Refused for everything the person has: one question, and no price is claimed.
    h.gold[ME], h.income[ME] = 2000, 3
    rows = h.look("civvis_cities")
    assert(#rows == 1 and rows[1].CivvisShort and not rows[1].CivvisShort.price and #h.sent == 1)
    -- With enough of an income it is for sale: all that the person holds, and the rest by the turn.
    h.income[ME] = 20
    rows = h.look("civvis_cities")
    assert(#rows == 1 and rows[1].OneTimeGold == 2000 and rows[1].MultiTurnGold == 4)
    h.gold[ME] = 9000
    rows = h.look("civvis_captives")
    assert(#rows == 1 and good(rows[1]).Name == "LOC_SPY_NAME" and h.buy.GetItemTypeIcon(good(rows[1])) == "ICON_UNIT_SPY")
    -- The three kinds are in the list of the tab once, after Quick Deals' own.
    local names = {}
    for i, option in ipairs(h.common.ITEM_TYPE_OPTIONS) do names[i] = option[1] end
    assert(table.concat(names, " ") == "LUXURIES STRATEGICS WORKS FAVOR LOC_DIPLOACTION_OPEN_BORDERS_NAME LOC_REPORTS_CITIES "
        .. "LOC_ESPIONAGEOVERVIEW_CAPTURED_SPIES_HEADER", table.concat(names, " "))
end

-- =========================================================================
-- 6. The arrows change the row they belong to, and a row of yesterday or of another search opens nothing.
-- =========================================================================
do
    local h = open(game())
    h.rivals, h.wine[RIVAL], h.furs[RIVAL], h.gold[ME], h.income[ME] = {RIVAL}, 1, 1, 5000, 60
    h.holds[RIVAL] = {{kind = kinds.RESOURCES, value = WINE, most = 1}, {kind = kinds.RESOURCES, value = FURS, most = 1}}
    local rows = h.look(ITEM_TYPE.LUXURY_RESOURCES)
    local first, second = rows[1], rows[2]
    h.buy.OnUpdateMultiTurnGold(RIVAL, 1, h.lines[1])
    local now = h.buy.lastMtgOffer
    assert(now and now.MultiTurnGold == 1 and now.OneTimeGold < first.OneTimeGold and good(now).Id == WINE, "the arrow of the first row")
    click(h.lines[1].DealDetails)
    local deal = h.drafts[ME .. ":" .. RIVAL]
    assert(#h.detailsOpened == 1 and deal.items[1]:GetValueType() == WINE and total(deal) == now.OneTimeGold + 30)

    -- Even if an upstream UI updates gold text in-place without re-running PopulateAIOffer,
    -- clicking DealDetails still opens the updated post-arrow row rather than the pre-arrow closure.
    local savedPopulate = h.buy.PopulateAIOffer
    rows = h.look(ITEM_TYPE.LUXURY_RESOURCES)
    h.buy.PopulateAIOffer = function() end
    h.buy.OnUpdateMultiTurnGold(RIVAL, 1, h.lines[1])
    h.buy.PopulateAIOffer = savedPopulate
    local inplace = h.buy.lastMtgOffer
    assert(inplace and inplace.MultiTurnGold == 1)
    click(h.lines[1].DealDetails)
    assert(#h.detailsOpened == 2 and total(h.drafts[ME .. ":" .. RIVAL]) == inplace.OneTimeGold + 30,
        "in-place arrow update opens converted terms without needing PopulateAIOffer rebind")

    -- And when an arrow conversion is vetoed, the row keeps its quote and can still open DealDetails cleanly.
    rows = h.look(ITEM_TYPE.LUXURY_RESOURCES)
    local preVetoTotal = rows[1].OneTimeGold + rows[1].MultiTurnGold * 30
    h.civTakes = function() return false end
    h.buy.lastMtgOffer = nil
    h.buy.OnUpdateMultiTurnGold(RIVAL, 1, h.lines[1])
    assert(h.buy.lastMtgOffer == nil
        or (h.buy.lastMtgOffer.Civvis
            and h.buy.lastMtgOffer.OneTimeGold + h.buy.lastMtgOffer.MultiTurnGold * 30 == preVetoTotal),
        "vetoed arrow click never alters the agreed price")
    h.civTakes = function() return true end
    click(h.lines[1].DealDetails)
    assert(#h.detailsOpened == 3 and total(h.drafts[ME .. ":" .. RIVAL]) == preVetoTotal,
        "vetoed arrow click preserves restored row quote for DealDetails")
    h.detailsOpened = {RIVAL}

    rows = h.look(ITEM_TYPE.LUXURY_RESOURCES)
    h.turn = h.turn + 1
    click(h.lines[2].DealDetails)
    assert(#h.detailsOpened == 1, "the terms of the last turn open nothing")
    h.turn = h.turn - 1
    -- The window is closed while Civ VI thinks: the search ends, and lists nothing.
    h.slow, h.buy.rows = true, nil
    h.fetch({RIVAL}, {}, ITEM_TYPE.LUXURY_RESOURCES)
    h.luaEvents.QDDealPopup_CloseRequest()
    h.answers()
    assert(h.buy.rows == nil and not h.auto.HasJobRunning())
    -- The turn ends meanwhile.
    h.fetch({RIVAL, STOCK}, {}, ITEM_TYPE.LUXURY_RESOURCES)
    h.events.LocalPlayerTurnEnd()
    h.turn = h.turn + 1
    h.answers()
    assert(not h.auto.HasJobRunning())
    h.slow = false

    -- The rival has sold its Wine to somebody else since: the price no longer holds, and nothing opens.
    rows = h.look(ITEM_TYPE.LUXURY_RESOURCES)
    h.wine[RIVAL] = 0
    click(h.lines[1].DealDetails)
    assert(#h.detailsOpened == 1)
end

-- =========================================================================
-- 7. Without our Purchase tab, or without what it needs of the game, a search goes as before: one row a rival.
-- =========================================================================
do
    local h = game()
    h.holds[RIVAL] = {{kind = kinds.RESOURCES, value = WINE, most = 2}, {kind = kinds.RESOURCES, value = FURS, most = 1}}
    local auto, sale, buy = h.installQuickDeals(true)
    buy.hidden = false
    h.fetch({RIVAL}, {}, ITEM_TYPE.LUXURY_RESOURCES)
    assert(#buy.rows == 1 and buy.rows[1].CivvisRow == nil)
    assert(#h.common.ITEM_TYPE_OPTIONS == 4)
    -- And our tab takes its word back when it goes.
    h = open(game())
    assert(h.shared.CivvisRivalsQDGoods == true)
    h.buy.shutdown()
    assert(h.shared.CivvisRivalsQDGoods == nil)
end

print("workshop_quick_deals_goods_test: ok")
