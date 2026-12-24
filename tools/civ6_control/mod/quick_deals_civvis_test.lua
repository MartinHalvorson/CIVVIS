-- Exercise the installed-context wrapper against Quick Deals' fetch and
-- callback contract. Each Lua UI has its own globals and shares ExposedMembers.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function callbacks()
	local listeners = {}
	return setmetatable({
		Add = function(f) listeners[f] = true end,
		Remove = function(f) listeners[f] = nil end,
	}, { __call = function(_, ...) for f in pairs(listeners) do f(...) end end })
end
local events = setmetatable({}, { __index = function(t, k)
	local event = callbacks(); t[k] = event; return event
end })
local engineEvents = setmetatable({}, { __index = function(t, k)
	local event = callbacks(); t[k] = event; return event
end })
local shared, drafts, pending, enactedDeals = {}, {}, {}, {}
local turn, current, live = 10, 0, true
local syncEnactEvent = false
local caps = { [0] = 500, [1] = 500, [2] = 500 }
local war = {}
local players = {}
for id = 0, 5 do
	players[id] = {
		GetID = function() return id end,
		IsAlive = function() return id ~= 5 end,
		IsMajor = function() return true end,
		IsHuman = function() return id ~= 1 end,
		GetDiplomacy = function() return {
			HasMet = function(_, other) return other ~= 4 end,
			IsAtWarWith = function(_, other) return war[other] == true end,
		} end,
	}
end

local function draft()
	local d = { items = {} }
	function d:Items()
		local i = 0
		return function() i = i + 1; return self.items[i] end
	end
	function d:GetItemCount() return #self.items end
	function d:Validate()
		for item in self:Items() do
			if item.amount <= 0 or item.amount > item:GetMaxAmount() then return 0 end
		end
		return 1
	end
	function d:IsValid() return self:Validate() == 1 end
	function d:AddItemOfType(kind, owner)
		local item = { kind = kind, owner = owner, amount = 0, duration = 0 }
		function item:GetType() return self.kind end
		function item:GetFromPlayerID() return self.owner end
		function item:GetAmount() return self.amount end
		function item:GetDuration() return self.duration end
		function item:GetValueType() return self.value or 1 end
		function item:GetSubType() return self.subtype or 1 end
		function item:GetID() return self end
		function item:SetDuration(dur) self.duration = dur end
		function item:SetAmount(n) self.amount = n end
		function item:GetMaxAmount()
			if self.kind == "favor" then return 40 end
			if self.kind == "resources" or self.kind == "agreements" then return 1 end
			if self.duration > 0 then return math.floor((caps[self.owner] or 0) / 30) end
			return caps[self.owner] or 0
		end
		self.items[#self.items + 1] = item
		return item
	end
	function d:RemoveItemByID(id)
		for i, item in ipairs(self.items) do
			if item == id then table.remove(self.items, i); return end
		end
	end
	return d
end
local function working(_, pid, other)
	local k = pid .. ":" .. other
	drafts[k] = drafts[k] or draft()
	return drafts[k]
end
local gameplayDealManager = {
	HasPendingDeal = function(a, b) return pending[a .. ":" .. b] == true end,
	GetWorkingDeal = working,
	ClearWorkingDeal = function(_, a, b) drafts[a .. ":" .. b] = nil end,
	EnactWorkingDeal = function(a, b)
		local k = a .. ":" .. b
		local d = drafts[k]
		if d == nil or d:Validate() ~= 1 then return 0 end
		drafts[k] = nil
		enactedDeals[#enactedDeals + 1] = { pid = a, other = b, deal = d }
		if syncEnactEvent then engineEvents.DiplomacyDealEnacted(a, b) end
		return 1
	end,
}
local uiDealManager = {
	HasPendingDeal = gameplayDealManager.HasPendingDeal,
	GetWorkingDeal = gameplayDealManager.GetWorkingDeal,
	ClearWorkingDeal = gameplayDealManager.ClearWorkingDeal,
}
local common = {
	CivvisControlConfig = { Hotseat = true, HotseatSeats = { 2, 4, 5 }, HotseatHumanSeats = { 0, 3 },
		HotseatStubSeats = {}, RequireHarness = true, RunTag = "test", HarnessRun = "test-db" },
	GameConfiguration = { IsHotseat = function() return true end },
	Game = { GetLocalPlayer = function() return current end, GetCurrentGameTurn = function() return turn end,
		GetEras = function() return { GetCurrentEra = function() return 0 end } end },
	ExposedMembers = shared, LuaEvents = events, Events = engineEvents, Players = players,
	Mouse = { eLClick = "lclick" },
	DealDirection = { OUTGOING = "out" },
	DealValidationResult = { VALID = 1 },
	DealItemTypes = { FAVOR = "favor", GOLD = "gold", RESOURCES = "resources", AGREEMENTS = "agreements" },
	DealAgreementTypes = { OPEN_BORDERS = 7 },
	DealManager = uiDealManager,
	DiplomacyManager = { FindOpenSessionID = function() return nil end },
	GameInfo = { Resources = { { ResourceClassType = "RESOURCECLASS_LUXURY" } } },
}
shared.CivvisQuickDealsLive = function(run) return live and run == "test-db" end

-- Load GameplayScript enactor in its own environment (note: no DiplomacyManager,
-- matching the real GameplayScript Lua sandbox).
local gameplayEnv = setmetatable({}, { __index = function(_, k)
	if k == "DealManager" then return gameplayDealManager end
	if k == "DiplomacyManager" or k == "Controls" or k == "ContextPtr" then return nil end
	if common[k] ~= nil then return common[k] end
	return _G[k]
end })
gameplayEnv.print = function() end
gameplayEnv.include = function(path)
	assert(path == "CivvisQuickDealsTerms")
	setfenv(assert(loadfile(here .. "/CivvisQuickDealsTerms.lua")), gameplayEnv)()
end
setfenv(assert(loadfile(here .. "/CivvisQuickDealsEnact.lua")), gameplayEnv)()
assert(type(shared.CivvisQuickDealsEnact) == "function", "enactor must expose CivvisQuickDealsEnact")

local function context(name, upstream)
	local env = setmetatable({}, { __index = function(_, k)
		if common[k] ~= nil then return common[k] end
		return _G[k]
	end })
	env.ContextPtr = { GetID = function() return name end, IsHidden = function() return env.hidden or false end }
	env.include = function(path)
		if path == "CivvisQuickDealsTerms" then
			setfenv(assert(loadfile(here .. "/CivvisQuickDealsTerms.lua")), env)()
		else
			assert(path == name .. ".lua")
			upstream(env)
		end
	end
	setfenv(assert(loadfile(here .. "/CivvisQuickDeals.lua")), env)()
	return env
end

local function append(d, kind, owner, amount, duration)
	local item = d:AddItemOfType(kind, owner)
	item:SetDuration(duration or 0)
	item:SetAmount(amount)
end
local nativeGold, nativeDuration, probes = 1, 0, {}
local nativeAccepts, nativeMtgUpdates, pendingJobCalls = {}, {}, 0
local auto = context("qd_offerautomator", function(qd)
	local bought, offered, rows
	qd.HasJobRunning = function() return false end
	qd.ProceedPendingJob = function() pendingJobCalls = pendingJobCalls + 1; return false end
	qd.GetPlayerOfferedItemsInDeal = function(d, owner)
		local items = {}
		for item in d:Items() do
			if item.owner == owner then
				items[#items + 1] = { Type = item.kind, Id = item:GetValueType(), Amount = item.amount }
			end
		end
		return items
	end
	qd.GetPlayerOfferInDeal = function(d, pid, other, asking)
		local owner, payer = asking and other or pid, asking and pid or other
		local gold, gpt = 0, 0
		for item in d:Items() do
			if item.kind == "gold" and item.owner == payer then
				if item.duration > 0 then gpt = item.amount else gold = item.amount end
			end
		end
		return { PlayerId = other, OneTimeGold = gold, MultiTurnGold = gpt, Total = gold + 30 * gpt,
			OfferedItems = qd.GetPlayerOfferedItemsInDeal(d, owner), Equalized = true }
	end
	qd.AddAIOfferedItemsToDeal = function(d, other) append(d, bought, other, bought == "favor" and 20 or 1) end
	qd.AddHumanOfferedItemsToDeal = function(d) append(d, offered, current, offered == "favor" and 20 or 1) end
	qd.EndAIOfferFetch = function() events.QD_EndAIOfferFetch(rows) end
	qd.OnStartAIOfferFetch = function(pid, rivals, items, saleType)
		bought, offered, rows, probes = saleType, items.item, {}, rivals
		for _, other in ipairs(rivals) do
			local d = draft()
			drafts[pid .. ":" .. other] = d
			if bought then qd.AddAIOfferedItemsToDeal(d, other); else qd.AddHumanOfferedItemsToDeal(d, other); end
			append(d, "gold", bought and pid or other, nativeGold, nativeDuration)
			rows[#rows + 1] = qd.GetPlayerOfferInDeal(d, pid, other, bought ~= nil)
		end
		qd.EndAIOfferFetch()
	end
	qd.OnStartAIOfferAccept = function(pid, other)
		nativeAccepts[#nativeAccepts + 1] = { pid = pid, other = other }
	end
	qd.OnStartMultiTurnGoldUpdate = function(pid, other, delta)
		nativeMtgUpdates[#nativeMtgUpdates + 1] = { pid = pid, other = other, delta = delta }
	end
	events.QD_StartAIOfferFetch.Add(qd.OnStartAIOfferFetch)
	events.QD_StartAIOfferAccept.Add(qd.OnStartAIOfferAccept)
	events.QD_StartMultiTurnGoldUpdate.Add(qd.OnStartMultiTurnGoldUpdate)
end)
local function makeBtn()
	local b = { hidden = false, disabled = false, tip = nil, cb = {} }
	function b:SetHide(v) self.hidden = v end
	function b:SetDisabled(v) self.disabled = v end
	function b:SetToolTipString(s) self.tip = s end
	function b:RegisterCallback(ev, fn) self.cb[ev] = fn end
	return b
end
local function makeControls()
	return {
		AcceptDeal = makeBtn(),
		DealDetails = makeBtn(),
		IncreaseMTG = makeBtn(),
		DecreaseMTG = makeBtn(),
		OneTimeGold = { SelectButton = makeBtn() },
		MultiTurnGold = { SelectButton = makeBtn() },
	}
end
local function tab(qd)
	qd.GetAIPlayersToCheck = function() return { 1 } end
	qd.PopulateAIOffer = function(offer, controls)
		controls.DealDetails:SetHide(true)
		controls.AcceptDeal:SetHide(false)
		controls.AcceptDeal:RegisterCallback("lclick", function() qd.OnAcceptDeal(offer.PlayerId) end)
	end
	qd.OnEndAIOfferFetch = function(offers) if not qd.hidden then qd.rows = offers end end
	qd.OnEndAIOfferAccept = function(offeredItems)
		if not qd.hidden then
			qd.endAccepted = offeredItems
			if qd.refetchOnAccept then qd.refetchOnAccept() end
		end
	end
	qd.OnShowDealDetails = function(id) qd.details = id end
	qd.OnAcceptDeal = function(id) qd.accepted = id end
	events.QD_EndAIOfferFetch.Add(qd.OnEndAIOfferFetch)
	events.QD_EndAIOfferAccept.Add(qd.OnEndAIOfferAccept)
end
local buy = context("qd_popuptab_purchase", tab)
local sell = context("qd_popuptab_sale", tab)
local function fetch(tab, otherTab, buyType, sellItem)
	tab.hidden, otherTab.hidden = false, true
	local list = tab.GetAIPlayersToCheck(players[0])
	events.QD_StartAIOfferFetch(0, list, { item = sellItem or "favor" }, buyType)
	return tab.rows
end

-- Met/live CIVVIS appears; Firaxis' 20-for-1 never appears or executes.
local offers = fetch(buy, sell, "favor")
assert(#probes == 1 and probes[1] == 1, "no speculative native calls against CIVVIS/humans")
assert(#offers == 1 and offers[1].Civvis and offers[1].PlayerId == 2)
assert(offers[1].Total == 42 and offers[1].OfferedItems[1].Amount == 20)
buy.OnAcceptDeal(1)
buy.OnShowDealDetails(1)
assert(buy.accepted == nil and buy.details == nil)

-- With the gameplay enactor live, CIVVIS rows show AcceptDeal (not DealDetails)
-- while keeping MTG conversion disabled.
local controls = makeControls()
buy.PopulateAIOffer(offers[1], controls)
assert(controls.AcceptDeal.hidden == false, "CIVVIS offer shows Accept button")
assert(controls.DealDetails.hidden == true, "CIVVIS offer hides DealDetails button")
assert(controls.IncreaseMTG.disabled and controls.DecreaseMTG.disabled)
assert(controls.OneTimeGold.SelectButton.disabled and controls.MultiTurnGold.SelectButton.disabled)

-- MTG updates never reach native diplomacy for CIVVIS seats, while native AI keeps working.
events.QD_StartMultiTurnGoldUpdate(0, 2, 1)
assert(#nativeMtgUpdates == 0, "MTG update blocked for CIVVIS seat")
events.QD_StartMultiTurnGoldUpdate(0, 1, 1)
assert(#nativeMtgUpdates == 1 and nativeMtgUpdates[1].other == 1, "native AI MTG update still works")

-- Leader-icon Deal Details still records provenance and opens the ordinary deal screen.
buy.OnShowDealDetails(2)
local deal = working("out", 0, 2)
local terms = auto.CivvisQuickDealsTerms
assert(buy.details == 2 and terms.reviewed("test-db", 0, 2, turn + 1, deal))
assert(not terms.reviewed("test-db", 0, 2, turn + 2, deal))
assert(not terms.reviewed("not-this-game", 0, 2, turn, deal))
deal.items[2]:SetAmount(1)
assert(not terms.reviewed("test-db", 0, 2, turn, deal))
buy.details = nil
buy.OnShowDealDetails(2)
assert(buy.details == nil, "edited stale row cannot be booked")
buy.OnAcceptDeal(2)
assert(#enactedDeals == 0, "edited stale row cannot be enacted")
assert(#fetch(buy, sell, "favor") == 0 and working("out", 0, 2) == deal,
	"refresh preserves a person's edited draft")

-- Clicking Accept on a CIVVIS Purchase offer enacts immediately, clears the
-- working deal + stale review token, holds HasJobRunning until DiplomacyDealEnacted,
-- and refreshes Quick Deals on DiplomacyDealEnacted.
drafts["0:2"] = nil
nativeGold, nativeDuration = 2, 30
offers = fetch(buy, sell, "favor")
assert(#offers == 2 and offers[1].Total == 60 and offers[2].Total == 56,
	"compare real installments and price CIVVIS close to the native quote")
buy.endAccepted = nil
controls = makeControls()
buy.PopulateAIOffer(offers[2], controls)
controls.AcceptDeal.cb["lclick"]()
assert(#enactedDeals == 1 and enactedDeals[1].pid == 0 and enactedDeals[1].other == 2,
	"CIVVIS Purchase offer enacted immediately")
assert(#nativeAccepts == 0, "never calls native AI accept path for CIVVIS")
assert(drafts["0:2"] == nil, "EnactWorkingDeal cleared the working deal")
assert(shared.CivvisQuickDealsReviews["0:2"] == nil, "stale review token cleared on instant accept")
assert(auto.HasJobRunning() == true, "waits for DiplomacyDealEnacted before UI cache refresh")
assert(buy.endAccepted == nil, "UI refresh waits until DiplomacyDealEnacted fires")
-- Double-click during the brief wait is ignored.
controls.AcceptDeal.cb["lclick"]()
assert(#enactedDeals == 1, "double-click during pending enact is ignored")
engineEvents.DiplomacyDealEnacted(0, 2)
assert(auto.HasJobRunning() == false, "pending enact cleared on DiplomacyDealEnacted")
assert(buy.endAccepted ~= nil, "QD_EndAIOfferAccept fired once DiplomacyDealEnacted arrived")

-- Synchronous DiplomacyDealEnacted delivery (which re-fetches immediately inside
-- OnEndAIOfferAccept) preserves the newly fetched CIVVIS row so back-to-back
-- accepts work cleanly.
syncEnactEvent = true
buy.refetchOnAccept = function() fetch(buy, sell, "favor") end
offers = fetch(buy, sell, "favor")
assert(#offers == 2 and offers[2].Civvis)
buy.OnAcceptDeal(2)
assert(#enactedDeals == 2, "first sync accept enacted")
buy.OnAcceptDeal(2)
assert(#enactedDeals == 3, "back-to-back accept after sync refetch works")
buy.refetchOnAccept = nil
syncEnactEvent = false

-- Fallback completion via GameCoreEventPublishComplete if DiplomacyDealEnacted is absent.
offers = fetch(sell, buy, nil, "favor")
assert(#offers == 2 and offers[2].OfferedItems[1].Type == "favor" and offers[2].Total == 50,
	"CIVVIS also bids when the person sells")
sell.endAccepted = nil
sell.OnAcceptDeal(2)
assert(#enactedDeals == 4, "CIVVIS Sale offer enacted immediately")
assert(auto.HasJobRunning() == true)
engineEvents.GameCoreEventPublishComplete()
assert(auto.HasJobRunning() == true, "waits 2 publish ticks before fallback")
engineEvents.GameCoreEventPublishComplete()
assert(auto.HasJobRunning() == false, "fallback completes after 2 publish ticks")
assert(sell.endAccepted ~= nil and #sell.endAccepted == 1 and sell.endAccepted[1].Type == "favor"
	and sell.endAccepted[1].Amount == 20, "Sale tab receives player-offered items snapshotted pre-enact")

-- Native AI accept path stays untouched.
offers = fetch(buy, sell, "favor")
buy.OnAcceptDeal(1)
assert(buy.accepted == 1, "normal native path remains")

-- Unsolicited QD_StartAIOfferAccept for a CIVVIS seat without a UI ticket is blocked.
events.QD_StartAIOfferAccept(0, 2)
assert(#enactedDeals == 4 and #nativeAccepts == 0, "unsolicited CIVVIS accept does nothing")

-- GameplayScript enactor independently rejects Favor floor violation, pending deals,
-- war, inactive harness, and Firaxis AI seats.
local badDeal = draft()
append(badDeal, "favor", 2, 20, 0)
append(badDeal, "gold", 0, 1, 0)
drafts["0:2"] = badDeal
local ok, why = shared.CivvisQuickDealsEnact(0, 2, terms.key(badDeal))
assert(not ok and why == "favor_floor", "enactor enforces Favor floor independently")
drafts["0:2"] = nil

offers = fetch(buy, sell, "favor")
local goodKey = terms.key(working("out", 0, 2))
pending["0:2"] = true
ok, why = shared.CivvisQuickDealsEnact(0, 2, goodKey)
assert(not ok and why == "pending_deal", "enactor blocks pending deal")
assert(#fetch(buy, sell, "favor") == 1, "ordinary pending proposal is not overwritten")
pending["0:2"] = nil

caps[2] = 1
nativeGold, nativeDuration = 1, 0
assert(#fetch(sell, buy, nil) == 0, "no firesale from a buyer who cannot pay")
war[2] = true
assert(#buy.GetAIPlayersToCheck(players[0]) == 1)
ok, why = shared.CivvisQuickDealsEnact(0, 2, goodKey)
assert(not ok and why == "ineligible", "enactor blocks war")
war[2], turn = false, turn + 1
caps[2], nativeGold = 500, 60
offers = fetch(buy, sell, "resources")
assert(#offers == 2 and offers[2].Civvis and offers[2].Total == 61
	and offers[2].OfferedItems[1].Type == "resources", "also compare the same luxury")
turn = turn + 1
buy.details = nil
buy.OnShowDealDetails(2)
assert(buy.details == nil, "stale quote cannot open a new turn's deal")
buy.OnAcceptDeal(2)
assert(#enactedDeals == 4, "stale quote cannot enact on a new turn")

-- Without the gameplay enactor, UI gracefully falls back to Deal Details.
offers = fetch(buy, sell, "resources")
local savedEnactor = shared.CivvisQuickDealsEnact
shared.CivvisQuickDealsEnact = nil
controls = makeControls()
buy.PopulateAIOffer(offers[2], controls)
assert(controls.AcceptDeal.hidden == true and controls.DealDetails.hidden == false,
	"fallback hides AcceptDeal and shows DealDetails when enactor is absent")
buy.details = nil
buy.OnAcceptDeal(2)
assert(buy.details == 2 and #enactedDeals == 4, "fallback OnAcceptDeal opens Deal Details")
shared.CivvisQuickDealsEnact = savedEnactor

live = false
assert(#fetch(buy, sell, "favor") == 1, "inactive harness leaves Quick Deals stock")
ok, why = shared.CivvisQuickDealsEnact(0, 2, goodKey)
assert(not ok and why == "inactive", "enactor refuses inactive harness")

-- In a mixed game (`--front-seats`), a Firaxis AI seat in HotseatSeats reports
-- IsHuman() == false and stays on Quick Deals' native AI path.
live = true
players[2].IsHuman = function() return false end
offers = fetch(buy, sell, "favor")
assert(#probes == 1 and probes[1] == 1)
assert(#offers == 1 and not offers[1].Civvis and offers[1].PlayerId == 1,
	"Firaxis AI seat in HotseatSeats is not treated as CIVVIS human")
ok, why = shared.CivvisQuickDealsEnact(0, 2, goodKey)
assert(not ok and why == "not_civvis", "enactor refuses Firaxis AI seat")
players[2].IsHuman = function() return true end
print("quick_deals_civvis_test: ok")
